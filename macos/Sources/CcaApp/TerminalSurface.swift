import AppKit
import SwiftTerm
import UniformTypeIdentifiers

// 这个文件是 App 里唯一 import SwiftTerm 的地方（它有自己的 Color、Terminal 等名字，别的文件不用知道）。
// SwiftTerm 的来历、怎么编、怎么更新见 macos/Vendor/SwiftTerm/README.md。

/// 界面里的终端画在哪：SwiftTerm 的视图，加上它和 RemoteTerminal 之间的线（字节进出、大小、标题、链接、剪贴板）。
/// 跟着 RemoteTerminal 活着（放在它的 `surface` 里）：换到别的页再回来，画面还在。
/// 终端里的内容只在 SwiftTerm 的缓冲区里（内存），这里不写文件、不进日志。
///
/// 内容来自别的机器，不让它动这台 Mac：图形协议（Kitty、sixel）在编 SwiftTerm 的时候就去掉了（macos/build.sh），这里再关掉 iTerm2 的
/// 内联图片和文件（OSC 1337）、不说自己支持 sixel；链接只开 http / https；剪贴板只在用户正看着这块终端时才写、不给读；不响铃。
/// 用户自己的操作照终端的习惯来（PROTOCOL 9.3）：用鼠标选中的字马上放进剪贴板（选中即复制），右键粘贴（只看的、没在运行的不粘）。
/// 剪贴板里是图片（截图、拷的图片、在访达里拷的一个图片文件）时 ⌘V、右键粘贴贴的是图片，拖进来的一个图片文件也是（`RemoteTerminal.pasteImage`：
/// 会话里的程序收到一个图片文件的路径，当成贴进来的图片）；拖进来的别的文件照「终端」的习惯敲进它们的路径。
@MainActor
final class TerminalSurface {
    let view: SizedTerminalView
    /// 给不认识 SwiftTerm 的文件用
    var nsView: NSView { view }
    private weak var terminal: RemoteTerminal?
    private let bridge = TerminalBridge()
    private let openURL: (URL) -> Void
    private let copy: (String) -> Void
    /// 没贴成图片时说一声（App 的提示条）
    private let warn: (String) -> Void
    /// 关掉这个终端（Ctrl+C，按键送不到会话里的程序时：AppModel.closeRemoteTerminal）
    private let close: (RemoteTerminal) -> Void
    private var reported: (cols: Int, rows: Int)?
    private var sizing: DispatchWorkItem?

    /// 这个终端的画面：有就用原来的，没有就建一个
    static func of(_ terminal: RemoteTerminal, openURL: @escaping (URL) -> Void, copy: @escaping (String) -> Void,
                   warn: @escaping (String) -> Void, close: @escaping (RemoteTerminal) -> Void) -> TerminalSurface {
        if let s = terminal.surface as? TerminalSurface { return s }
        let s = TerminalSurface(terminal, openURL: openURL, copy: copy, warn: warn, close: close)
        terminal.surface = s
        return s
    }

    private init(_ terminal: RemoteTerminal, openURL: @escaping (URL) -> Void, copy: @escaping (String) -> Void, warn: @escaping (String) -> Void,
                 close: @escaping (RemoteTerminal) -> Void) {
        self.terminal = terminal
        self.openURL = openURL
        self.copy = copy
        self.warn = warn
        self.close = close
        view = SizedTerminalView(frame: .zero, font: NSFont.monospacedSystemFont(ofSize: 12, weight: .regular))
        view.optionAsMetaKey = true
        view.bellStyle = .none
        let engine = view.getTerminal()
        engine.options.enableSixelReported = false
        engine.registerOscHandler(code: 1337) { _ in }   // iTerm2 的内联图片、传文件：不要
        // 通知：OSC 777 的 notify（标题;正文：接入端把别的机器推来的写成它）、OSC 9（只有一段字：iTerm2 的写法；数字开头的是进度条，不算）
        engine.registerOscHandler(code: 777) { [weak self] data in
            guard let text = String(bytes: data, encoding: .utf8) else { return }
            let parts = text.components(separatedBy: ";")
            guard parts.count >= 3, parts[0] == "notify" else { return }
            self?.notified(title: parts[1], body: parts[2...].joined(separator: ";"))
        }
        engine.registerOscHandler(code: 9) { [weak self] data in
            guard let text = String(bytes: data, encoding: .utf8), let first = text.first, !first.isNumber else { return }
            self?.notified(title: "", body: text)
        }
        view.terminalDelegate = bridge
        bridge.surface = self
        SizedTerminalView.watchKeys()   // 实体键盘的 ⇧⏎（见它）
        view.onLayout = { [weak self] in self?.measure() }
        // 这块视图固定成深色外观：滚动条、光标这些跟着外观走的也照黑底来，App 是浅色时也一样
        view.appearance = NSAppearance(named: .darkAqua)
        view.nativeBackgroundColor = TerminalSurface.background
        view.nativeForegroundColor = TerminalSurface.foreground
        view.installColors(Color.terminalAppColors)   // 16 色用它默认的那一套，和系统终端一样
        view.onSelect = { [weak self] text in self?.selected(text) }
        view.canPaste = { [weak terminal] in terminal?.canPaste ?? false }
        view.canPasteImage = { [weak terminal] in terminal?.canPasteImage ?? false }
        view.onImage = { [weak self] data in self?.pasted(image: data) }
        view.onCtrlC = { [weak self] in self?.ctrlC() ?? false }
        view.followMouseMode()
        terminal.sink = { [weak view] data in
            view?.feed(byteArray: [UInt8](data)[...])
            view?.followMouseMode()
        }
    }

    /// 终端底色：始终是黑的，不跟 App 的浅色、深色（视图外面那一圈留白用同一个颜色）。会话多半是在深色的终端里启动的，
    /// 里面的程序照那个底色选的颜色，接到白底上有的字认不出来
    static let background = NSColor(srgbRed: 0, green: 0, blue: 0, alpha: 1)

    private static let foreground = NSColor(srgbRed: 0.88, green: 0.88, blue: 0.9, alpha: 1)

    /// 视图的大小定了（在窗口里、不是零）：告诉 RemoteTerminal 现在是几列几行。头一次就是起进程；拖窗口时一路在变，等停一下再说
    private func measure() {
        guard view.window != nil, view.frame.width > 1, view.frame.height > 1 else { return }
        sizing?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self, let t = self.terminal else { return }
            // 头一次（进程还没起）视图已经不在窗口里了也照量好的大小起：刚接入就换到了别的终端时，不然它一直等着、没接上
            guard self.view.window != nil || self.reported == nil else { return }
            let term = self.view.getTerminal()
            let cols = term.cols, rows = term.rows
            guard cols >= 2, rows >= 1 else { return }
            if let r = self.reported, r.cols == cols, r.rows == rows { return }
            self.reported = (cols, rows)
            t.resize(cols: cols, rows: rows)
        }
        sizing = work
        DispatchQueue.main.asyncAfter(deadline: .now() + (reported == nil ? 0.05 : 0.12), execute: work)
    }

    func focus() {
        guard let w = view.window, w.firstResponder !== view else { return }
        w.makeFirstResponder(view)
    }

    // MARK: SwiftTerm 的回调（经 TerminalBridge）

    fileprivate func typed(_ data: Data) {
        terminal?.write(data)
    }

    fileprivate func titled(_ title: String) {
        terminal?.title = Texts.plainLine(title, max: 120)   // 对方写的：控制字符、改文字方向的先去掉
    }

    /// 终端里的链接（会话里的程序写的，或者认出来的网址）：只开 http / https。别的协议、看着像本机路径的都不开——
    /// 内容来自另一台机器，不能让它在这台 Mac 上打开文件或者别的 App。
    fileprivate func open(_ link: String) {
        guard let url = URL(string: link), let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              url.host?.isEmpty == false else { return }
        openURL(url)
    }

    /// 会话里的程序要往剪贴板放东西（OSC 52，Claude Code 的「复制」用它）：只在用户正看着这块终端时放——窗口在最前面、键盘焦点在
    /// 终端上。换到别的页、别的 App 时不放：不然那台机器上的任何输出都能在背后把这台 Mac 的剪贴板换掉（换成一条等着被粘贴的命令）。
    /// 几处接着时宿主只给主的那一处；读剪贴板不给（默认）。
    fileprivate func copied(_ content: Data) {
        guard let w = view.window, w.isKeyWindow, w.firstResponder === view, NSApp.isActive else { return }
        guard !content.isEmpty, content.count <= 1 << 20, let s = String(data: content, encoding: .utf8) else { return }
        copy(s)
    }

    /// 会话推来一条通知：只认别的机器上的会话（这台 Mac 上的，那边的钩子、终端自己会弹），用户正看着这块终端时不弹
    /// （窗口在最前面、键盘焦点在终端上）。弹出来、点它回到这个终端见 RemoteNotifier
    fileprivate func notified(title: String, body: String) {
        guard let t = terminal, !t.session.isLocal else { return }
        if let w = view.window, w.isKeyWindow, w.firstResponder === view, NSApp.isActive { return }
        RemoteNotifier.post(title: title, body: body, from: t)
    }

    /// 用户用鼠标选中了字：马上放进剪贴板（选中即复制）。是这边的人自己选的，不像 OSC 52 那样要看焦点
    fileprivate func selected(_ text: String) {
        copy(text)
    }

    /// 这边的人贴了一张图片（⌘V、右键粘贴、拖进来的）：交给 RemoteTerminal，没贴成的说一声
    fileprivate func pasted(image: Data) {
        if let why = terminal?.pasteImage(image) { warn("没贴上图片：" + why) }
    }

    /// 在这个终端里按了 Ctrl+C（PROTOCOL 9.3「Ctrl+C」）：按键送不到会话里的程序时（还没起、结束了、只看的）关掉这个终端，true；
    /// 能操作、在运行的照常交给 SwiftTerm 送给接入端（false），记下按过：接入端在重连的那一阵认它退出（退出码 70）时 AppModel 关掉终端
    fileprivate func ctrlC() -> Bool {
        guard let t = terminal else { return false }
        guard t.ctrlCCloses else {
            t.pressedCtrlC()
            return false
        }
        close(t)
        return true
    }
}

/// SwiftTerm 的终端视图，多做几件事：大小变了报一声；选中即复制、右键粘贴；会话里的程序不要鼠标时，选区不被它的输出冲掉；
/// ⇧⏎ 在程序没开 kitty 键盘协议时是换行（watchKeys）。
final class SizedTerminalView: TerminalView {
    var onLayout: (() -> Void)?
    /// 用鼠标选好了字（拖、双击选词、三击选行、Shift 点击扩展）：松开时交出去放进剪贴板
    var onSelect: ((String) -> Void)?
    /// 右键粘贴现在行不行（只看的、没在运行的不行）
    var canPaste: () -> Bool = { false }
    /// 按了 Ctrl+C（watchKeys 看到的）：true 是处理掉了（关掉了终端），不再交给 SwiftTerm
    var onCtrlC: () -> Bool = { false }
    /// 会话里的程序开着鼠标模式（要点击、拖动、滚轮）
    private var programWantsMouse = false
    /// 正在这台 Mac 上选字（按下到松开）
    private var selecting = false

    /// 会话里的程序开关了鼠标模式（每次喂完输出看一眼）：要鼠标时照常把点击、拖动、滚轮报给它；不要时不让 SwiftTerm 报——它报鼠标时
    /// 每来一次输出都清掉选区（Claude Code 一直在重画），字选不住、⌘C 也一直灰着
    func followMouseMode() {
        programWantsMouse = getTerminal().mouseMode != .off
        if !selecting { allowMouseReporting = programWantsMouse }
    }

    /// 程序不要鼠标时拖着就是选字；要鼠标时按住 Option（iTerm2 的习惯）或 Shift 拖才是在这台 Mac 上选字，选的这一下不报给它
    override func mouseDown(with event: NSEvent) {
        selecting = !programWantsMouse || !event.modifierFlags.isDisjoint(with: [.option, .shift])
        allowMouseReporting = !selecting
        super.mouseDown(with: event)
    }

    override func mouseUp(with event: NSEvent) {
        super.mouseUp(with: event)
        if selecting, let text = getSelection(), !text.isEmpty { onSelect?(text) }
        selecting = false
        allowMouseReporting = programWantsMouse
    }

    /// 右键直接粘贴（PuTTY、Xshell 的习惯）：和 ⌘V 一样经 SwiftTerm 的 paste，程序开着括号粘贴模式时带上标记（Claude Code 不会把
    /// 多行当成几次回车）。只看的、没在运行的终端什么都不做，也不弹菜单
    override func rightMouseDown(with event: NSEvent) {
        guard canPaste() else { return }
        window?.makeFirstResponder(self)
        paste(self)
    }

    /// 能贴图片（`RemoteTerminal.canPasteImage`）
    var canPasteImage: () -> Bool = { false }
    /// 贴了一张图片（PNG、JPEG、GIF、WebP 的字节）
    var onImage: ((Data) -> Void)?

    /// ⌘V、右键粘贴：剪贴板里是图片（`clipboardImage`）、这个终端能贴图片时贴图片，别的照 SwiftTerm 的贴字
    override func paste(_ sender: Any) {
        if canPasteImage(), let image = SizedTerminalView.clipboardImage(NSPasteboard.general) {
            onImage?(image)
            return
        }
        super.paste(sender)
    }

    /// 剪贴板里的图片：在访达里拷的一个图片文件读它的内容；没有字、只有图片数据的（截图、在别的 App 里拷的图片）取 PNG。
    /// 有字的（连带一张图的网页、文稿，拷了几个文件时的文件名）照旧贴字：nil
    static func clipboardImage(_ pb: NSPasteboard) -> Data? {
        let files = pb.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        if !files.isEmpty { return files.count == 1 ? imageFile(files[0]) : nil }
        if pb.string(forType: .string) != nil { return nil }
        if let png = pb.data(forType: .png), RemoteTerminal.imageKind(png) != nil { return png }
        if let tiff = pb.data(forType: .tiff) { return pngOf(tiff) }
        return nil
    }

    /// 一个图片文件的内容：PNG、JPEG、GIF、WebP 原样，别的图片（HEIC、TIFF……）转成 PNG；不是图片、读不了、大得离谱的是 nil
    static func imageFile(_ url: URL) -> Data? {
        guard let v = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey, .contentTypeKey]), v.isRegularFile == true,
              let size = v.fileSize, size > 0, size <= 4 * RemoteTerminal.imageMax, v.contentType?.conforms(to: .image) == true,
              let data = try? Data(contentsOf: url) else { return nil }
        return RemoteTerminal.imageKind(data) != nil ? data : pngOf(data)
    }

    private static func pngOf(_ data: Data) -> Data? {
        NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:])
    }

    // MARK: 拖进来的文件

    /// 摆进窗口时登记收文件（拖进来的）
    private func registerDrops() {
        if !registeredDraggedTypes.contains(.fileURL) { registerForDraggedTypes([.fileURL]) }
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { dropOperation(sender) }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { dropOperation(sender) }

    private func dropOperation(_ sender: NSDraggingInfo) -> NSDragOperation {
        canPaste() && !SizedTerminalView.files(sender.draggingPasteboard).isEmpty ? .copy : []
    }

    /// 拖进来一个图片文件、能贴图片：贴图片；别的照「终端」的习惯，把文件的路径（空格这些用 \ 转义，几个之间空一格）当成粘贴敲进去
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let files = SizedTerminalView.files(sender.draggingPasteboard)
        guard canPaste(), !files.isEmpty else { return false }
        window?.makeFirstResponder(self)
        if files.count == 1, canPasteImage(), let image = SizedTerminalView.imageFile(files[0]) {
            onImage?(image)
            return true
        }
        let text = files.map { SizedTerminalView.shellEscaped($0.path) }.joined(separator: " ") + " "
        var bytes = [UInt8](text.utf8)
        if getTerminal().bracketedPasteMode { bytes = [0x1b, 0x5b, 0x32, 0x30, 0x30, 0x7e] + bytes + [0x1b, 0x5b, 0x32, 0x30, 0x31, 0x7e] }
        send(data: bytes[...])
        return true
    }

    private static func files(_ pb: NSPasteboard) -> [URL] {
        pb.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    }

    /// 路径照「终端」拖进文件时的写法：shell 里有特殊意思的字前面加 \
    static func shellEscaped(_ path: String) -> String {
        let special = Set(" \t\\'\"()[]{}&;|<>*?$#!`~=,")
        return path.map { special.contains($0) ? "\\\($0)" : String($0) }.joined()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        onLayout?()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil {
            registerDrops()
            onLayout?()
        }
    }

    /// ⇧⏎：会话里的程序没开 kitty 键盘协议时，SwiftTerm 照传统的写法发 CR（Claude Code、Codex、Antigravity 都当成发出去），换成换行
    /// （LF，和 Ctrl+J 一样，三个工具默认都认）；开了的照协议报 Shift+回车（三个工具都认作换行），不换。输入法正在拼字时照 SwiftTerm 的。
    /// 和 iPhone、iPad 上的一样（docs/dev/ios.md「按键」）。SwiftTerm 的 keyDown 是 public 不是 open，子类换不了，所以在 App 把按键交给
    /// 窗口之前看一眼：本地的事件监视，整个 App 一个，第一个终端建好时装上；只管键盘焦点在终端上的。
    /// Ctrl+C 也在这里先看一眼（`onCtrlC`）：按键送不到会话里的程序时是关掉这个终端
    static func watchKeys() {
        guard keyWatch == nil else { return }
        keyWatch = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            MainActor.assumeIsolated { SizedTerminalView.screened(event) } ? nil : event
        }
    }

    private static var keyWatch: Any?

    /// 这一下由键盘焦点所在的终端换掉了（已经发出去、关掉了终端，不再交给 SwiftTerm）
    static func screened(_ event: NSEvent) -> Bool {
        guard let v = event.window?.firstResponder as? SizedTerminalView, !v.hasMarkedText() else { return false }
        let mods = event.modifierFlags.intersection([.shift, .control, .option, .command])
        if mods == .control, event.charactersIgnoringModifiers?.lowercased() == "c" {
            return v.onCtrlC()
        }
        guard event.keyCode == 36 || event.keyCode == 76,   // 回车、小键盘的 Enter（kVK_Return、kVK_ANSI_KeypadEnter）
              mods == .shift, v.getTerminal().keyboardEnhancementFlags.isEmpty else { return false }
        v.selectNone()   // 和打字一样：选区不留着；send 滚到最下面，经 TerminalBridge 写给会话（只看的由接入端不理）
        v.send(data: [0x0a][...])
        return true
    }
}

/// SwiftTerm 的回调。它的协议不带隔离、回调都在主线程上（喂数据、按键都在主线程），所以单独一个不带隔离的类，进来就回到主线程的身份。
private final class TerminalBridge: TerminalViewDelegate {
    weak var surface: TerminalSurface?

    func send(source: TerminalView, data: ArraySlice<UInt8>) {
        let d = Data(data)
        MainActor.assumeIsolated { surface?.typed(d) }
    }

    func setTerminalTitle(source: TerminalView, title: String) {
        MainActor.assumeIsolated { surface?.titled(title) }
    }

    func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {
        MainActor.assumeIsolated { surface?.open(link) }
    }

    func clipboardCopy(source: TerminalView, content: Data) {
        MainActor.assumeIsolated { surface?.copied(content) }
    }

    // 大小由 SizedTerminalView 报（头一次排版出来正好是默认的 80×25 时 SwiftTerm 不会调这个）
    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func scrolled(source: TerminalView, position: Double) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
    func bell(source: TerminalView) {}
    func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
    func clipboardRead(source: TerminalView) -> Data? { nil }
}
