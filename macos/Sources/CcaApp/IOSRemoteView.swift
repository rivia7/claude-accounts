import AppKit
import AVFoundation
import Observation
import SwiftUI

/// 流程页上的手机画面：比流程的一页活得长（换页时画面不断），照 `FlowModel.picture` 连上、换掉、关掉。
@MainActor @Observable
final class IOSPicture {
    private(set) var session: IOSRemoteSession?

    /// 换成 p：地址没变的接着用（只换名字、能不能操作），没有了就断开。
    func show(_ p: ScreenEvent?, handsOn: Bool) {
        if session == nil || session?.wsURLString != p?.ws {
            session?.close()
            session = p?.ws.map { IOSRemoteSession(wsURLString: $0, webURLString: p?.web) }
            session?.connect()
        }
        if let name = nonEmpty(p?.label) { session?.label = name }
        if session?.handsOn != handsOn { session?.handsOn = handsOn }
    }
}

/// 在 iOS 设备上登录的整个过程里，连到 cca 在本机开的一次性桥（`swipt-remote.1`，PROTOCOL 4.15）：看手机的画面；轮到人验证时也能点按、输入。
/// 画面断了自己重新连（手机换网络、桥换了上游时会断），一直到 `close()`。
@MainActor @Observable
final class IOSRemoteSession {
    enum Phase: Equatable {
        case connecting
        case live
        case ended(String)
    }

    let wsURLString: String
    let webURLString: String?
    /// 手机的名字（设备解析程序说了更准的会换）；空的是还不知道，用手机自己报的
    var label = ""
    /// 轮到人操作（`FlowModel.handsOn`）：不是的时候什么都不发，只能看。cca 那头也拦着，这里不发是免得白点
    var handsOn = false {
        didSet { if !handsOn { typing = false } }
    }
    private(set) var phase: Phase = .connecting
    private(set) var hello: IOSRemoteHello?
    private(set) var showing = false
    private(set) var turns = 0
    private(set) var notice: String?
    var typing = false
    var draft = ""

    @ObservationIgnored let displayLayer = AVSampleBufferDisplayLayer()
    @ObservationIgnored private var task: URLSessionWebSocketTask?
    @ObservationIgnored private var pipeline: IOSVideoPipeline?
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var noticeTask: Task<Void, Never>?
    @ObservationIgnored private var retry: Task<Void, Never>?
    /// 接连几次没连上：隔得越来越久（控机在别处时，连一次就是一次 SSH）
    @ObservationIgnored private var misses = 0

    init(wsURLString: String, webURLString: String?) {
        self.wsURLString = wsURLString
        self.webURLString = webURLString
        displayLayer.videoGravity = .resize
        displayLayer.backgroundColor = NSColor.black.cgColor
    }

    var isLive: Bool { phase == .live }
    /// 现在点按、输入会到手机上
    var canTouch: Bool { handsOn && isLive }
    var name: String { nonEmpty(label) ?? hello?.name ?? "" }

    func connect() {
        disconnect()
        let currentGen = generation
        phase = .connecting
        showing = false
        guard let url = URL(string: wsURLString) else {
            phase = .ended("手机画面的地址不对。")
            return
        }
        var request = URLRequest(url: url)
        request.setValue(IOSRemoteProtocol.name, forHTTPHeaderField: "Sec-WebSocket-Protocol")
        let wsTask = URLSession.shared.webSocketTask(with: request)
        wsTask.maximumMessageSize = 32 << 20
        let pipe = IOSVideoPipeline(renderer: displayLayer.sampleBufferRenderer) { [weak self] event in
            Task { @MainActor in self?.handle(event, generation: currentGen) }
        }
        task = wsTask
        pipeline = pipe
        wsTask.resume()
        Task.detached { [weak self] in
            while true {
                let message: URLSessionWebSocketTask.Message
                do {
                    message = try await wsTask.receive()
                } catch {
                    await self?.ended(task: wsTask, error: error, generation: currentGen)
                    return
                }
                switch message {
                case .data(let data):
                    pipe.feed(data)
                case .string(let text):
                    await self?.received(text, generation: currentGen)
                @unknown default:
                    break
                }
            }
        }
    }

    /// 不看了：断开，不再重新连。
    func close() {
        disconnect()
        draft = ""
    }

    private func disconnect() {
        generation += 1
        retry?.cancel()
        retry = nil
        task?.cancel(with: .normalClosure, reason: nil)
        task = nil
        pipeline?.stop()
        pipeline = nil
        noticeTask?.cancel()
        noticeTask = nil
        notice = nil
    }

    /// 这一条断了：说明原因，过一会儿自己重新连（2、4、8 秒……最多隔 15 秒）
    private func drop(_ why: String) {
        disconnect()
        showing = false
        phase = .ended(why)
        misses += 1
        let wait = min(15, 1 << min(misses, 4)), mine = generation
        retry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(wait))
            guard !Task.isCancelled, let self, self.generation == mine else { return }
            self.connect()
        }
    }

    func send(_ input: IOSRemoteInput) {
        guard let task, phase == .live, handsOn || input == .keyframe else { return }
        task.send(.string(input.message)) { _ in }
    }

    func sendDraft() {
        guard canTouch else { return }
        if draft.isEmpty {
            send(.key("return"))
        } else {
            let text = draft
            draft = ""
            send(.text(text))
        }
    }

    private func handle(_ event: IOSVideoPipeline.Event, generation: Int) {
        guard generation == self.generation else { return }
        switch event {
        case .firstFrame:
            showing = true
            misses = 0
        case .turns(let value):
            turns = value
        case .needKeyframe:
            send(.keyframe)
        }
    }

    private func received(_ text: String, generation: Int) {
        guard generation == self.generation else { return }
        let data = Data(text.utf8)
        guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return }
        switch object["type"] as? String {
        case "hello":
            guard let decoded = try? JSONDecoder().decode(IOSRemoteHello.self, from: data) else {
                drop("看不懂手机给的屏幕参数（控机的 swipt-server 版本太旧或者太新）")
                return
            }
            hello = decoded
            phase = .live
        case "error":
            showNotice(Self.failureMessage(object))
        default:
            break
        }
    }

    private static func failureMessage(_ reply: [String: Any]) -> String {
        let failure = reply["failure"] as? [String: Any]
        let message = failure?["message"] as? String ?? failure?["error"] as? String ?? "设备没有执行。"
        let action: String
        switch reply["input"] as? String {
        case "touch": action = "触控"
        case "button": action = "按键"
        case "key": action = "按键组合"
        case "text": action = "输入文字"
        case "unlock": action = "解锁"
        case "keyframe": action = "刷新画面"
        default: action = "操作"
        }
        return "\(action)失败：\(message)"
    }

    private func ended(task: URLSessionWebSocketTask, error: any Error, generation: Int) {
        guard generation == self.generation else { return }
        if let response = task.response as? HTTPURLResponse, response.statusCode != 101 {
            switch response.statusCode {
            case 401, 403: drop("控机上的 Device Hub 不认令牌")
            case 404: drop("控机上的 Device Hub 里没有这台手机")
            case 502: drop("控机上的 Device Hub 没有应答")
            case 503: drop("手机现在给不了画面")
            default: drop("画面连不上（HTTP \(response.statusCode)）")
            }
            return
        }
        let reason = task.closeReason.map { String(decoding: $0, as: UTF8.self) } ?? ""
        drop(reason.isEmpty ? "画面断开了" : "画面断开了：\(reason)")
    }

    private func showNotice(_ message: String) {
        notice = message
        noticeTask?.cancel()
        noticeTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            self?.notice = nil
        }
    }
}

/// 在 AppKit `NSView` 中承载 `AVSampleBufferDisplayLayer`，把鼠标点击/拖拽转换为归一化正立屏幕坐标，并支持键盘直接输入与 ⌘V 粘贴。
final class IOSRemoteScreenNSView: NSView {
    var videoSize = CGSize(width: 750, height: 1334) {
        didSet { if videoSize != oldValue { needsLayout = true } }
    }

    var turns = 0 {
        didSet { if turns != oldValue { needsLayout = true } }
    }

    var onInput: ((IOSRemoteInput) -> Void)?
    /// 轮到人操作：不是的时候点它没有反应，也不抢键盘
    var canTouch = false {
        didSet {
            guard canTouch != oldValue else { return }
            if !canTouch {
                dragging = false
                if window?.firstResponder === self { window?.makeFirstResponder(nil) }
            }
            window?.invalidateCursorRects(for: self)
        }
    }

    private let displayLayer: AVSampleBufferDisplayLayer
    private var screenRect = CGRect.zero
    private var dragging = false

    init(displayLayer: AVSampleBufferDisplayLayer) {
        self.displayLayer = displayLayer
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = NSColor.black.cgColor
        layer?.addSublayer(displayLayer)
        setAccessibilityElement(true)
        setAccessibilityLabel("iOS 设备实时屏幕")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override var acceptsFirstResponder: Bool { canTouch }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { canTouch }

    override func resetCursorRects() {
        if canTouch { addCursorRect(screenRect, cursor: .pointingHand) }
    }

    override func layout() {
        super.layout()
        guard videoSize.width > 0, videoSize.height > 0, bounds.width > 0, bounds.height > 0 else { return }
        let upright = turns % 2 == 0 ? videoSize : CGSize(width: videoSize.height, height: videoSize.width)
        let scale = min(bounds.width / upright.width, bounds.height / upright.height)
        let shown = CGSize(width: upright.width * scale, height: upright.height * scale)
        screenRect = CGRect(
            x: bounds.midX - shown.width / 2,
            y: bounds.midY - shown.height / 2,
            width: shown.width,
            height: shown.height
        )
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        displayLayer.setAffineTransform(.identity)
        displayLayer.bounds = CGRect(x: 0, y: 0, width: videoSize.width * scale, height: videoSize.height * scale)
        displayLayer.position = CGPoint(x: screenRect.midX, y: screenRect.midY)
        // AppKit 默认 y 轴向上，顺时针旋转 90° × turns 对应负角度
        displayLayer.setAffineTransform(CGAffineTransform(rotationAngle: -CGFloat(turns) * .pi / 2))
        CATransaction.commit()
        window?.invalidateCursorRects(for: self)
    }

    private func normalizedPoint(for event: NSEvent) -> IOSRemotePoint? {
        guard screenRect.width > 0, screenRect.height > 0 else { return nil }
        let pt = convert(event.locationInWindow, from: nil)
        let nx = min(max((pt.x - screenRect.minX) / screenRect.width, 0), 1)
        // AppKit y=screenRect.maxY 是屏幕顶端（对应 iOS y=0），y=screenRect.minY 是屏幕底端（对应 iOS y=1）
        let ny = min(max((screenRect.maxY - pt.y) / screenRect.height, 0), 1)
        return IOSRemotePoint(x: Double(nx), y: Double(ny))
    }

    override func mouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        guard canTouch, screenRect.contains(pt), let norm = normalizedPoint(for: event) else { return }
        window?.makeFirstResponder(self)
        dragging = true
        onInput?(.touch([norm]))
    }

    override func mouseDragged(with event: NSEvent) {
        guard dragging, let norm = normalizedPoint(for: event) else { return }
        onInput?(.touch([norm]))
    }

    override func mouseUp(with event: NSEvent) {
        guard dragging else { return }
        if let norm = normalizedPoint(for: event) {
            onInput?(.touch([norm]))
        }
        dragging = false
        onInput?(.touch([]))
    }

    override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if mods.contains(.command) {
            if event.charactersIgnoringModifiers?.lowercased() == "v",
               let pasted = NSPasteboard.general.string(forType: .string), !pasted.isEmpty {
                onInput?(.text(pasted))
                return
            }
            super.keyDown(with: event)
            return
        }
        switch event.keyCode {
        case 51:
            onInput?(.key("backspace"))
        case 36, 76:
            onInput?(.key("return"))
        case 48:
            onInput?(.key("tab"))
        case 53:
            super.keyDown(with: event)
        default:
            if let chars = event.characters, !chars.isEmpty,
               chars.unicodeScalars.allSatisfy({ (0x20...0x7E).contains($0.value) }) {
                onInput?(.text(chars))
            } else {
                super.keyDown(with: event)
            }
        }
    }
}

private struct IOSRemoteScreenRepresentable: NSViewRepresentable {
    let session: IOSRemoteSession

    func makeNSView(context: Context) -> IOSRemoteScreenNSView {
        let view = IOSRemoteScreenNSView(displayLayer: session.displayLayer)
        view.onInput = { [weak session] input in session?.send(input) }
        return view
    }

    func updateNSView(_ view: IOSRemoteScreenNSView, context: Context) {
        if let video = session.hello?.video, video.width > 0, video.height > 0 {
            view.videoSize = CGSize(width: video.width, height: video.height)
        }
        view.turns = session.turns
        view.canTouch = session.canTouch
    }
}

/// 手机的硬件按键：按住不放时发 `down: true`、松开时发 `down: false`。
private struct IOSHoldButton: View {
    let title: String
    let onChange: (Bool) -> Void
    @Environment(\.isEnabled) private var isEnabled
    private let pressed = State(initialValue: false)
    @GestureState private var touching = false

    init(_ title: String, onChange: @escaping (Bool) -> Void) {
        self.title = title
        self.onChange = onChange
    }

    var body: some View {
        Text(title)
            .font(.caption.weight(.medium))
            .foregroundStyle(isEnabled ? .primary : .tertiary)
            .padding(.horizontal, 9)
            .padding(.vertical, 5)
            .background(
                Capsule(style: .continuous)
                    .fill(pressed.wrappedValue ? Color.accentColor.opacity(0.28) : Color.primary.opacity(0.08))
            )
            .contentShape(Capsule(style: .continuous))
            .gesture(
                DragGesture(minimumDistance: 0)
                    .updating($touching) { _, state, _ in state = true }
                    .onChanged { _ in
                        guard isEnabled, !pressed.wrappedValue else { return }
                        pressed.wrappedValue = true
                        onChange(true)
                    }
                    .onEnded { _ in release() }
            )
            .onChange(of: touching) { _, active in
                if !active { release() }
            }
            .accessibilityElement()
            .accessibilityLabel(title)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction {
                onChange(true)
                onChange(false)
            }
    }

    private func release() {
        guard pressed.wrappedValue else { return }
        pressed.wrappedValue = false
        onChange(false)
    }
}

/// 流程页左边的手机（在 iOS 设备上登录时）：实时画面，下面一行写是哪台、现在谁在操作。轮到人验证时另有一排按键和文字输入，画面里也能直接
/// 点按、敲键盘。
struct IOSRemoteBox: View {
    @Bindable var session: IOSRemoteSession
    /// 照 iPhone SE 的屏幕定的（750 × 1334），别的比例左右留黑边
    static let width: CGFloat = 244
    private static let height: CGFloat = 434

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            ZStack {
                Color.black
                IOSRemoteScreenRepresentable(session: session)
                overlay
            }
            .overlay(alignment: .top) {
                if let notice = session.notice {
                    Text(notice)
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.white)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(Color.black.opacity(0.75)))
                        .padding(8)
                }
            }
            .frame(width: Self.width, height: Self.height)
            .clipShape(RoundedRectangle(cornerRadius: Radius.medium, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: Radius.medium, style: .continuous)
                    .strokeBorder(session.canTouch ? Color.orange : Color.primary.opacity(0.14), lineWidth: session.canTouch ? 2 : 0.5)
            )
            caption
            if session.handsOn { controls }
        }
        .frame(width: Self.width)
    }

    private var caption: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            VStack(alignment: .leading, spacing: 1) {
                Text(nonEmpty(session.name) ?? "手机的实时画面").font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                Text(session.handsOn ? "轮到你了：在画面里点按、输入" : "cca 正在操作，只能看")
                    .font(.caption)
                    .foregroundStyle(session.handsOn ? AnyShapeStyle(.orange) : AnyShapeStyle(.secondary))
            }
            Spacer(minLength: 4)
            Group {
                Button { session.send(.keyframe) } label: { Image(systemName: "arrow.clockwise") }
                    .help("画面花了、不动了时刷新一下")
                    .accessibilityLabel("刷新画面")
                    .disabled(!session.isLive)
                if let url = session.webURLString.flatMap(URL.init(string:)) {
                    Button { NSWorkspace.shared.open(url) } label: { Image(systemName: "arrow.up.right") }
                        .help("在浏览器里打开这个画面，窗口可以拉大（只有这台 Mac 打得开，登录完就关了）")
                        .accessibilityLabel("在浏览器里打开")
                }
            }
            .buttonStyle(.borderless)
        }
    }

    private var controls: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                IOSHoldButton("主屏幕") { session.send(.button("home", down: $0)) }
                IOSHoldButton("电源") { session.send(.button("power", down: $0)) }
                IOSHoldButton("解锁") { if $0 { session.send(.unlock) } }
                Spacer(minLength: 0)
                Button { session.typing.toggle() } label: { Image(systemName: "keyboard") }
                    .buttonStyle(.borderless)
                    .help("输入文字：中文和长的在这里写好再发过去；英文、数字点一下画面直接敲")
                    .accessibilityLabel("输入文字")
            }
            if session.typing {
                HStack(spacing: 6) {
                    TextField("写好后按回车发到手机", text: $session.draft)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit { session.sendDraft() }
                    Button { session.send(.key("backspace")) } label: { Image(systemName: "delete.left") }
                        .buttonStyle(.borderless)
                        .help("在手机上删掉一个字")
                        .accessibilityLabel("退格")
                }
                .controlSize(.small)
            }
        }
        .disabled(!session.canTouch)
    }

    @ViewBuilder
    private var overlay: some View {
        switch session.phase {
        case .connecting:
            VStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("正在连接手机的画面…").font(.caption).foregroundStyle(.white.opacity(0.85))
            }
            .environment(\.colorScheme, .dark)
        case .live:
            if !session.showing {
                ProgressView().controlSize(.small).environment(\.colorScheme, .dark)
            }
        case .ended(let why):
            VStack(spacing: 8) {
                Text(why).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                Text("正在重新连接…登录不受影响").foregroundStyle(.white.opacity(0.7))
            }
            .font(.caption)
            .foregroundStyle(.white.opacity(0.9))
            .padding(14)
            .frame(maxWidth: Self.width - 24)
            .background(RoundedRectangle(cornerRadius: Radius.inner, style: .continuous).fill(Color.black.opacity(0.72)))
        }
    }
}
