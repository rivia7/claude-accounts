import CcaRemoteKit
import GameController
import SwiftTerm
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// 这个文件是 App 里唯一 import SwiftTerm 的地方（它有自己的 Color、Terminal 等名字，别的文件不用知道）。
// SwiftTerm 的来历和怎么编见 ios/Vendor/SwiftTerm-iOS/README.md（大部分源码和 Mac App 共用 macos/Vendor/SwiftTerm）。

/// 终端画在哪：SwiftTerm 的 iOS 视图，加上它和 TerminalSession 之间的线。软键盘上面那一排换成 App 自己的（KeyBar：三个工具常用的键、
/// 「快捷键」菜单；SwiftTerm 自带的那一排的 F1–F10、触摸模式、换键盘几个键用不上，还容易点错）；「一直显示按键条」开着时（默认）
/// 这一排不贴在键盘上，放在终端下面（keysPinned、pinnedBar：收起键盘以后也在）。
/// 跟着 TerminalSession 活着（放在它的 `surface` 里）。终端里的内容只在 SwiftTerm 的缓冲区里（内存），不写文件、不进日志。
///
/// 内容来自别的机器，不让它动这台手机：图形协议（Kitty、sixel）编 SwiftTerm 的时候就去掉了（和 Mac App 同一个脚本：
/// macos/tools/swiftterm-parser.sh），这里再关掉 iTerm2 的内联图片和文件（OSC 1337）、不说自己支持 sixel；链接只开 http / https；
/// 剪贴板只在 App 在前台、用户正看着这块终端时才写，不给读；不响铃。和 Mac App 的 TerminalSurface 是同一套规矩
@MainActor
final class TerminalSurface {
    /// 放进界面的那一层：能缩放、拖动，终端在它里面
    let box: TerminalBox
    let view: SizedTerminalView
    private weak var session: TerminalSession?
    private let bridge = TerminalBridge()
    /// 拖进终端的图片（ImageDrop）
    private let drop = ImageDrop()
    private var reported: (cols: Int, rows: Int)?
    private var sizing: DispatchWorkItem?
    private var frames = SyncFrames()
    private var holdWatched = 0
    /// 软键盘上面那一排（只看的没有：不弹键盘）：「一直显示按键条」关着时贴在键盘上（inputAccessoryView）
    private var keyBar: KeyBar?
    /// 同样的一排，放在页面里的那一条（「一直显示按键条」开着时用它：KeyBarHost；用到了才建）
    private var pinned: KeyBar?
    private let tool: String
    /// 「一直显示按键条」（AppModel.keysPinned，TerminalHost 照它设）：开着时那一排在页面里（pinnedBar），键盘上不再贴一条；
    /// 关着时和以前一样贴在键盘上、跟着键盘出来和收起
    var keysPinned = false {
        didSet {
            guard keysPinned != oldValue else { return }
            view.inputAccessoryView = keysPinned ? nil : keyBar
            if view.isFirstResponder { view.reloadInputViews() }
        }
    }
    #if DEBUG
    /// TestDriver 用：终端照多大排了（`shown 列 行`）、报给会话的这台手机的窗口大小（`natural 列 行`）
    static var sizeSpy: ((String) -> Void)?
    #endif

    static func of(_ s: TerminalSession) -> TerminalSurface {
        if let t = s.surface as? TerminalSurface { return t }
        let t = TerminalSurface(s)
        s.surface = t
        return t
    }

    /// 终端底色：始终是黑的（会话多半是在深色的终端里启动的，里面的程序照那个底色选的颜色）
    static let background = UIColor(red: 0, green: 0, blue: 0, alpha: 1)
    private static let foreground = UIColor(red: 0.88, green: 0.88, blue: 0.9, alpha: 1)
    /// 终端留多少行回滚（SwiftTerm 默认 500）：普通屏幕的会话（远程启动的、电脑上 cca remote inline on 以后启动的）输出都留在回滚里，
    /// 手指往回拖看的就是它（会话照电脑的宽度排时一行两百来列，5000 行十几兆）。Mac App 的终端是 10000 行
    static let scrollback = 5000
    /// 终端的字：等宽的系统字体，iPad 上大一点（新会话照它算多大：TerminalGrid）
    static let font = UIFont.monospacedSystemFont(ofSize: UIDevice.current.userInterfaceIdiom == .pad ? 14 : 12, weight: .regular)

    private init(_ s: TerminalSession) {
        session = s
        tool = s.session.info.tool
        view = SizedTerminalView(frame: CGRect(x: 0, y: 0, width: 320, height: 480), font: Self.font)
        view.changeScrollback(Self.scrollback)
        box = TerminalBox(terminal: view)
        view.readOnly = s.readOnly
        view.tool = tool
        view.keyboardAppearance = .dark
        view.overrideUserInterfaceStyle = .dark
        view.nativeBackgroundColor = Self.background
        view.nativeForegroundColor = Self.foreground
        view.installColors(SwiftTerm.Color.terminalAppColors)   // 16 色用它默认的那一套（和 Mac App 一样）
        let engine = view.getTerminal()
        engine.options.enableSixelReported = false
        engine.registerOscHandler(code: 1337) { _ in }
        // 会话里的程序自己写的通知：OSC 777 的 notify（标题;正文）、OSC 9（只有一段字：iTerm2 的写法；数字开头的是进度条，不算）。
        // 宿主转来的 NOTIFY 帧 CcaRemoteKit 解好了交给 TerminalSession；两样都经 Notifier 弹（和 Mac App 的 TerminalSurface 一样认这两种）
        engine.registerOscHandler(code: 777) { [weak self] data in
            guard let text = String(bytes: data, encoding: .utf8) else { return }
            let parts = text.components(separatedBy: ";")
            guard parts.count >= 3, parts[0] == "notify" else { return }
            MainActor.assumeIsolated { self?.notified(title: parts[1], body: parts[2...].joined(separator: ";")) }
        }
        engine.registerOscHandler(code: 9) { [weak self] data in
            guard let text = String(bytes: data, encoding: .utf8), let first = text.first, !first.isNumber else { return }
            MainActor.assumeIsolated { self?.notified(title: "", body: text) }
        }
        view.terminalDelegate = bridge
        bridge.surface = self
        if !s.readOnly {
            let bar = makeBar(alone: false)
            view.inputAccessoryView = bar
            keyBar = bar
        }
        view.onKey = { [weak self] k in self?.sendKey(k) }
        view.onTyping = { [weak s] on in
            if s?.typing != on { s?.typing = on }
        }
        // 贴图片（docs/dev/remote.md「贴图片」，和 Mac App 一样）：剪贴板里只有图片时「粘贴」、⌘V 贴的是图片；拖进来的一张图片也贴。
        // 经会话的通道送给宿主，宿主存下来、把路径敲给里面的程序。会话收图片（SessionInfo.canImage）、能操作、接着时才贴
        view.pasteImage = { [weak self] in
            guard let s = self?.session, s.canPasteImage, let data = Self.clipboardImage() else { return false }
            s.pasteImage(Bytes(data))
            return true
        }
        if !s.readOnly {
            drop.accepts = { [weak self] in self?.session?.canPasteImage == true }
            drop.onImage = { [weak self] data in self?.session?.pasteImage(Bytes(data)) }
            view.addInteraction(UIDropInteraction(delegate: drop))
        }
        box.onLayout = { [weak self] in self?.measure() }
        s.sink = { [weak self] b, at in self?.received(b, at: at) }
        s.sizeSink = { [weak box] c, r in box?.hostSized(cols: c, rows: r) }
        if let h = s.hostSize { box.hostSized(cols: h.cols, rows: h.rows) }
    }

    /// 会话的输出（at：回放换了一段，这一段是会话照多大写的）：同步输出的一帧攒齐了再交给 SwiftTerm（见 SyncFrames，和 Mac App 一样），
    /// 开始了一直没结束的过一会儿照原样交；回放换段时上一段攒着的先交
    private func received(_ b: Bytes, at: (cols: Int, rows: Int)?) {
        if let at {
            show(frames.flush())
            view.past(cols: at.cols, rows: at.rows)
        }
        show(frames.take(b))
        guard frames.holding, frames.holds != holdWatched else { return }
        holdWatched = frames.holds
        let hold = frames.holds
        DispatchQueue.main.asyncAfter(deadline: .now() + SyncFrames.timeout) { [weak self] in
            guard let self, self.frames.holding, self.frames.holds == hold else { return }
            self.show(self.frames.flush())
        }
    }

    private func show(_ bytes: [UInt8]) {
        guard !bytes.isEmpty else { return }
        view.feed(byteArray: bytes[...])
    }

    /// 一条按键条（贴在键盘上的、放在页面里的各一条）：按了什么照会话里的程序现在要的写法发；Ctrl 是粘的，两条一起亮、一起灭
    private func makeBar(alone: Bool) -> KeyBar {
        let bar = KeyBar(tool: tool, alone: alone)
        bar.onPress = { [weak self] k in self?.sendKey(k) }
        bar.onCtrl = { [weak self] on in self?.latch(on) }
        // SwiftTerm 用掉了粘着的 Ctrl（软键盘上打了一个字）：那一排的 Ctrl 跟着灭（通知中心不留着 bar，它没了自己就不调了）
        NotificationCenter.default.addObserver(bar, selector: #selector(KeyBar.ctrlUsed), name: .terminalViewControlModifierReset, object: view)
        return bar
    }

    /// 点了 Ctrl（亮、灭）：下一个在键盘上打的字带不带 Ctrl（SwiftTerm 的 controlModifier），两条按键条跟着
    private func latch(_ on: Bool) {
        view.controlModifier = on
        keyBar?.ctrl = on
        pinned?.ctrl = on
    }

    /// 放在页面里的那一条按键条（KeyBarHost；只看的没有）
    var pinnedBar: KeyBar? {
        guard !view.readOnly else { return nil }
        if let pinned { return pinned }
        let bar = makeBar(alone: true)
        bar.ctrl = view.controlModifier
        pinned = bar
        return bar
    }

    /// 这块地方的大小定了：告诉 TerminalSession 照平常的字号放得下几列几行（头一次就是接入）。键盘弹出、收起、转屏时一路在变，
    /// 等停一下再说。新的宿主接上时、这台手机上打了字时照它排（电脑上打了字就照电脑排）；会话多大它另外说（TerminalBox.hostSized）
    private func measure() {
        guard box.window != nil, box.natural() != nil else { return }
        sizing?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self, let s = self.session, let n = self.box.natural() else { return }
            if let r = self.reported, r.cols == n.cols, r.rows == n.rows { return }
            self.reported = n
            #if DEBUG
            Self.sizeSpy?("natural \(n.cols) \(n.rows)")
            #endif
            s.sized(cols: n.cols, rows: n.rows)
        }
        sizing = work
        DispatchQueue.main.asyncAfter(deadline: .now() + (reported == nil ? 0.05 : 0.15), execute: work)
    }

    /// 这台手机的窗口大小（重新接入时用）
    var size: (cols: Int, rows: Int) {
        box.natural() ?? (80, 24)
    }

    func focus() {
        guard !view.readOnly, view.window != nil, !view.isFirstResponder else { return }
        _ = view.becomeFirstResponder()
    }

    /// App 自己接键盘（一出来、iPad 分栏里换到这一格）：只有 iPhone 一打开就弹。iPad 上（整个屏幕的分栏，分屏、侧拉、台前调度里也是）没接实体键盘、
    /// 键盘也没在别的终端上弹着时不接，点了终端才弹（键盘和上面那一排要盖住一大片：分栏里连左边的会话列表一起，小窗里是窗口的一大半）；
    /// 接着实体键盘时软键盘不出来，照旧接（打的字一打开就进终端）。Android 的平板、展开的折叠屏、分屏、自由窗口一样（TermView.takeKeyboard）
    func autoFocus() {
        guard view.window != nil else { return }
        if UIDevice.current.userInterfaceIdiom == .pad, GCKeyboard.coalesced == nil, SizedTerminalView.holder?.isFirstResponder != true { return }
        focus()
    }

    func hideKeyboard() {
        _ = view.resignFirstResponder()
    }

    // MARK: SwiftTerm 的回调（经 TerminalBridge）

    /// 打的字（软键盘、那一排粘的 Ctrl 加一个字、接着键盘时的实体键盘）送给会话；按键送不到程序时的 Ctrl+C 是关掉这个终端
    fileprivate func typed(_ data: ArraySlice<UInt8>) {
        guard let s = session else { return }
        view.sentOut()
        if !s.keysReach, KeyEncoder.isCtrlC(Array(data)) {
            s.onCtrlC?()
            return
        }
        s.send(Array(data))
    }

    /// 按了一个键（软键盘上面那一排、「快捷键」菜单、实体键盘上 App 换掉的那两个）：照会话里的程序现在要的写法编（kitty 键盘协议
    /// 开没开、方向键用不用 SS3：SwiftTerm 的终端记着），经 SwiftTerm 发出去（和键盘上打的一样：滚到最下面，算这台手机上打了字）
    func sendKey(_ k: TermKey) {
        guard !view.readOnly else { return }
        view.send(KeyEncoder.bytes(k, view.keyMode))
    }

    /// 只开 http / https 的链接（内容来自另一台机器，不能让它在这台手机上打开别的 App）
    fileprivate func open(_ link: String) {
        guard let url = URL(string: link), let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              url.host?.isEmpty == false else { return }
        UIApplication.shared.open(url)
    }

    fileprivate func notified(title: String, body: String) {
        session?.noted(title: title, body: body)
    }

    #if DEBUG
    /// TestDriver 用（见 SizedTerminalView.testDrag）
    func testDrag(rows: Int) -> Bool {
        view.testDrag(rows: rows)
    }

    /// TestDriver 用：点按键条（现在用着的那一条：贴在键盘上的，「一直显示按键条」开着时是页面里的）的这个键、「快捷键」菜单里的
    /// 这一项（KeyBar.testTap、testShortcut）
    func testTap(_ name: String) -> Bool {
        (keysPinned ? pinnedBar : keyBar)?.testTap(name) ?? false
    }

    func testShortcut(_ title: String) -> Bool {
        (keysPinned ? pinnedBar : keyBar)?.testShortcut(title) ?? false
    }

    /// TestDriver 用：会话里的程序开了 kitty 键盘协议
    var testKitty: Bool {
        view.keyMode.kitty != 0
    }
    #endif

    /// 剪贴板里的图片（只在用户点了「粘贴」、按了 ⌘V 时读）：剪贴板里有字的不算（照旧贴字）；PNG、JPEG、GIF、WebP 原样取，别的格式
    /// （HEIC 这类）转成 PNG。和 Mac App 的 TerminalSurface.clipboardImage 一样
    static func clipboardImage() -> Data? {
        let pb = UIPasteboard.general
        guard pb.hasImages, !pb.hasStrings else { return nil }
        for type in [UTType.png, .jpeg, .gif, .webP] {
            if let d = pb.data(forPasteboardType: type.identifier), ImagePaste.format(Bytes(d)) != nil { return d }
        }
        return pb.image?.pngData()
    }

    /// 会话里的程序要往剪贴板放东西（OSC 52）：只在 App 在前台、键盘焦点在这块终端上时放（不然那台机器上的任何输出都能在背后
    /// 把这台手机的剪贴板换掉）。只看的（别人共享来的都是）不放。读剪贴板不给
    fileprivate func copied(_ content: Data) {
        guard !view.readOnly, UIApplication.shared.applicationState == .active, view.isFirstResponder else { return }
        guard !content.isEmpty, content.count <= 1 << 20, let s = String(data: content, encoding: .utf8) else { return }
        UIPasteboard.general.string = s
    }
}

/// 终端外面的一层（UIScrollView）：终端照会话的大小排——宿主说的（`hostSized`；旧的宿主不说，照这块地方排）。会话比这块地方宽时
/// （电脑上最后打的字：会话照电脑的窗口排）缩小到正好放得下宽度，双指捏着放大（最大到平常的字号）、双指拖着看；手机上打了字，
/// 会话照这台手机排，正好放得下，不缩放。一个手指的还是终端自己的（上下拖是滚动、长按选字、点一下弹键盘）
final class TerminalBox: UIScrollView, UIScrollViewDelegate {
    let terminal: SizedTerminalView
    /// 这块地方的大小变了（报给会话的窗口大小跟着变）
    var onLayout: (() -> Void)?
    /// 宿主说的会话的大小；nil：没说（旧的宿主），照这块地方排
    private var host: (cols: Int, rows: Int)?
    /// 终端现在排成的
    private var shown: (cols: Int, rows: Int)?
    private var laidOut = CGSize.zero
    /// 终端画得最细的那一层不超过这么多像素：特别大的会话放大到平常的字号时，一层也不会占掉几十兆内存
    static let pixelsMax: CGFloat = 8_000_000

    init(terminal: SizedTerminalView) {
        self.terminal = terminal
        super.init(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        delegate = self
        backgroundColor = TerminalSurface.background
        contentInsetAdjustmentBehavior = .never
        indicatorStyle = .white
        bounces = false
        bouncesZoom = true
        delaysContentTouches = false
        panGestureRecognizer.minimumNumberOfTouches = 2   // 一个手指的是终端自己的
        terminal.panGestureRecognizer.maximumNumberOfTouches = 1   // 两个手指的是这一层的
        addSubview(terminal)
    }

    required init?(coder: NSCoder) {
        fatalError("不从 storyboard 建")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.size != laidOut else { return }   // 拖着、缩放着的时候也一直来：只管大小变了的
        laidOut = bounds.size
        arrange()
        onLayout?()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil {
            arrange()
            onLayout?()
        }
    }

    /// 一格多大（点）：SwiftTerm 照字体算的
    private var cell: CGSize? {
        let t = terminal.getTerminal()
        let f = terminal.getOptimalFrameSize()
        guard t.cols > 0, t.rows > 0, f.width > 0, f.height > 0 else { return nil }
        return CGSize(width: f.width / CGFloat(t.cols), height: f.height / CGFloat(t.rows))
    }

    /// 这块地方照平常的字号放得下几列几行：报给宿主的这台手机的窗口大小
    func natural() -> (cols: Int, rows: Int)? {
        guard let cell, bounds.width >= 1, bounds.height >= 1 else { return nil }
        let c = Int(bounds.width / cell.width), r = Int(bounds.height / cell.height)
        return c >= 2 && r >= 2 ? (c, r) : nil
    }

    /// 宿主说了会话现在的大小
    func hostSized(cols: Int, rows: Int) {
        host = (cols, rows)
        arrange()
    }

    /// 终端照会话的大小排，马上排好（之后到的输出是照这个大小画的）；比这块地方宽就缩小到正好放得下宽度。会话的大小变了才重新定
    /// 缩放、看最下面那一截（Claude Code 这些等你输入的地方在最下面）；只是这块地方变了（键盘、转屏）的留着现在的缩放
    private func arrange() {
        guard let cell, bounds.width >= 1, bounds.height >= 1, let want = host ?? natural() else { return }
        // 多给半个点：SwiftTerm 拿这块的大小除以一格的大小再取整，算出来正好是 want，不会差一
        let size = CGSize(width: CGFloat(want.cols) * cell.width + 0.5, height: CGFloat(want.rows) * cell.height + 0.5)
        let changed = shown.map { $0.cols != want.cols || $0.rows != want.rows } ?? true
        if changed {
            zoomScale = 1
            terminal.frame = CGRect(origin: .zero, size: size)
            contentSize = size
            terminal.layoutIfNeeded()
            shown = want
            #if DEBUG
            TerminalSurface.sizeSpy?("shown \(want.cols) \(want.rows)")
            #endif
        }
        let fit = min(1, bounds.width / size.width)
        minimumZoomScale = min(fit, bounds.height / size.height)
        maximumZoomScale = 1
        if changed {
            zoomScale = fit
            contentOffset = CGPoint(x: 0, y: max(0, contentSize.height - bounds.height))
        } else if zoomScale < minimumZoomScale {
            zoomScale = minimumZoomScale
        }
        sharpen()
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? {
        terminal
    }

    func scrollViewDidEndZooming(_ scrollView: UIScrollView, with view: UIView?, atScale scale: CGFloat) {
        sharpen()
    }

    /// 终端画得多细：正好是屏幕上的像素（缩小了的不用画那么细：省内存、画得快），一层最多 `pixelsMax` 个像素
    private func sharpen() {
        let screen = traitCollection.displayScale > 0 ? traitCollection.displayScale : 2
        let s = terminal.bounds.size
        let cap = (Self.pixelsMax / max(1, s.width * s.height)).squareRoot()
        let want = max(1, min(screen, screen * zoomScale, cap))
        guard abs(terminal.contentScaleFactor - want) > 0.01 else { return }
        terminal.contentScaleFactor = want
        terminal.setNeedsDisplay()
    }
}

/// SwiftTerm 的终端视图，多管几件事：只看的不弹键盘；手指上下拖动是滚动；实体键盘的 ⇧⏎、⌘. 换掉（KeyEncoder.hardware）。
///
/// 滚动照 Mac 上 SwiftTerm 的 scrollWheel 分三种（`scrollTarget`）：会话开着鼠标上报时（Claude Code 的全屏界面：备用屏幕，
/// 往回翻由它自己做）发滚轮；备用屏幕、没开鼠标上报（less、man 这类）发方向键；别的时候是 SwiftTerm 自己的回滚（UIScrollView），
/// 除非手指按着的是屏幕上自己滚的一块（`panel`：/btw、评审的窗口、Codex 翻着看的几屏）：替手指发它认的方向键、滚轮。
/// 除了 SwiftTerm 自己的回滚都是程序自己翻页，翻了几行要等画面传回来才知道：发的节奏（不让 Claude Code 加速）、跟着手指走的画面
/// （拿传回来的几帧拼成一条，盖在会挪的那几行上，一秒 120 帧地挪）、松手后的惯性见下面「拖动」和 docs/dev/ios.md「滚动」。SwiftTerm
/// 自己在会话开鼠标上报时装一个把拖动当成按住鼠标拖的手势（电脑上拖着选字的那种），手机上就滚不动了：不要它（`mouseModeChanged` 不调 super）
final class SizedTerminalView: TerminalView {
    var readOnly = false
    /// 会话里是哪个工具（SessionInfo.tool）：认屏幕上自己滚的一块用
    var tool = ""
    /// 「粘贴」（长按的菜单）、⌘V：剪贴板里只有图片、会话收图片时交给它（TerminalSurface：贴图片），回 true 是贴了图片；不然照旧贴字
    var pasteImage: (() -> Bool)?

    override func paste(_ sender: Any?) {
        if pasteImage?() == true { return }
        super.paste(sender)
    }

    /// SwiftTerm 的光标是一个子视图（CaretView）：程序藏起光标时拿掉、显示时加回，光标挪了就改它的位置（Claude Code、Codex 每画一帧都先藏后显示）。
    /// 子视图照默认把位置换成自动布局的约束，一加一拿、一挪都改约束，SwiftUI 放终端的那一层看到了就重新量终端、把整页重新排版。光标的位置都是
    /// SwiftTerm 自己算好设的，用不着约束（和 Mac App 的同一处一样）。换 SwiftTerm 的版本时看这个类名还对不对
    override func didAddSubview(_ subview: UIView) {
        super.didAddSubview(subview)
        if subview.translatesAutoresizingMaskIntoConstraints, String(describing: type(of: subview)) == "CaretView" {
            subview.translatesAutoresizingMaskIntoConstraints = false
        }
    }

    /// 回放的一段是会话照 cols×rows 时写的（宿主的 PAST，Attachment.onPast）：先把终端的行列改成这么大再画，回滚里的历史照写的时候那样
    /// 折行；最后一段是会话现在的大小（和 TerminalBox 排的一样），改回去时 SwiftTerm 照现在的宽度重新折行。只改终端的行列：这一层的大小、
    /// 缩放不动；也不用 SwiftTerm 的 resize(cols:rows:)，它接着软复位，回放里设好的模式会丢掉
    func past(cols: Int, rows: Int) {
        let t = getTerminal()
        if t.cols != cols || t.rows != rows {
            t.resize(cols: cols, rows: rows)
        }
    }

    enum ScrollTarget { case native, wheel, arrows }

    /// 松手后的惯性每毫秒剩下多少：和 UIScrollView 的 .normal 一样（画面照拼出来的那一条滑，不再一格一格地蹦）
    static let deceleration = 0.998
    /// 松手时手指每秒走不到这么多点的不滑
    static let flingMin: CGFloat = 150
    /// 惯性慢到每秒这么多点以下就停
    static let glideEnd = 30.0
    /// 手指每秒走不到这么多行、按着不动这么久（秒）算停住了（那头退到手指最近的那一行）
    static let holdSpeed = 0.5
    static let holdAfter = 0.12
    /// 松手以后盖到什么时候：那头这么久（秒，或者 6 个来回）没照着发的翻就不等了，一共最多 settleCap 秒（往回退得多、来回长时
    /// 一直在翻就接着等；那头一直在动——停在最下面时一直有新的输出——也不一直盖着）
    static let settleMax = 1.5
    static let settleCap = 4.0

    private var wheelPan: UIPanGestureRecognizer?
    private let gate = WheelGate()
    /// 这一次拖动（按下到停稳，含松手后的惯性）
    private var roll: Roll?
    /// 上一次认出来的会挪的那一块（屏幕上的行）、那时终端多大、拖的是哪一块（nil 是整个屏幕）、一格翻几行：下一次一按下就能盖上，不用等
    /// 头一帧传回来
    private var known: (region: Range<Int>, cols: Int, rows: Int, panel: ScreenPanel?, step: Int)?
    /// 手指按在哪一格、那时终端多大：拖的是哪一块照它认（拖着的时候手指早就不在那儿了）
    private var grabbed: (row: Int, col: Int, cols: Int, rows: Int)?
    /// 上一次估出来的来回要多久、程序是不是照着翻（同一个会话里差不多）
    private var rttSeen = 0.15
    private var leadSeen = false
    /// 一次发几格滚轮时攒在一起一次写出去：SwiftTerm 一格写一次，分开写的几格到了 Claude Code 那里可能算成隔得很近的几下，加速
    private var gathered: [UInt8]?
    /// 正在发这一次拖动自己的滚轮、方向键；SwiftTerm 正在替程序发（回答查询）：都不是这边的人在打字（sentOut）
    private var pushing = false
    private var engineSending = false

    override class var layerClass: AnyClass {
        TapLayer.self
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil {
            installWheel()
            onTyping?(isFirstResponder)
        } else {
            endRoll()
            onTyping?(false)   // 不在窗口里了：键盘不在它上面了
        }
    }

    override var canBecomeFirstResponder: Bool {
        !readOnly
    }

    /// 接了键盘（点了它、App 让它接）时说一声：iPad 分栏里这一格算正在用的（AppModel.focus）
    var onFocus: (() -> Void)?
    /// 最近接了键盘的那个终端：它还接着时键盘正弹着，App 自己接键盘时照样接过来（TerminalSurface.autoFocus）
    static weak var holder: SizedTerminalView?

    /// 接着键盘（第一响应者：软键盘弹着，或者接着实体键盘）、不接了：页面里的那一条按键条照它露出、收起回车（TerminalSession.typing）
    var onTyping: ((Bool) -> Void)?

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok {
            Self.holder = self
            onFocus?()
            onTyping?(true)
        }
        return ok
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { onTyping?(false) }
        return ok
    }

    /// 会话里的程序现在要的键盘写法（SwiftTerm 的终端记着）
    var keyMode: KeyMode {
        let t = getTerminal()
        return KeyMode(kitty: t.keyboardEnhancementFlags.rawValue, appCursor: t.applicationCursor)
    }

    /// 实体键盘上 App 换掉的键交给谁（TerminalSurface.sendKey）；别的键照 SwiftTerm 的
    var onKey: ((TermKey) -> Void)?
    /// 换掉了的那几下：取消时不交给 SwiftTerm。松开（pressesEnded）SwiftTerm 没开放出来，照样到它那里：它只在程序要所有键都报
    /// （kitty 的 8）时报一个没按下过的松开，三个工具都不要这一项
    private var taken = Set<UIPress>()

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var rest = presses
        // 输入法正在拼字（markedTextRange）时照 SwiftTerm 的：回车是选字
        if let onKey, markedTextRange == nil {
            let mode = keyMode
            for p in presses {
                guard let key = p.key, let k = Self.hardware(key, mode) else { continue }
                onKey(k)
                taken.insert(p)
                rest.remove(p)
            }
        }
        if !rest.isEmpty { super.pressesBegan(rest, with: event) }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let rest = presses.subtracting(taken)
        taken.subtract(presses)
        if !rest.isEmpty { super.pressesCancelled(rest, with: event) }
    }

    /// 实体键盘的这一下换成什么（只看回车和句号这两个键；nil 是不换）
    private static func hardware(_ key: UIKey, _ mode: KeyMode) -> TermKey? {
        let base: TermKey.Base
        switch key.keyCode {
        case .keyboardReturnOrEnter, .keypadEnter: base = .enter
        default:
            guard key.charactersIgnoringModifiers == "." else { return nil }
            base = .char(".")
        }
        let f = key.modifierFlags
        var mods: TermKey.Mods = []
        if f.contains(.shift) { mods.insert(.shift) }
        if f.contains(.alternate) { mods.insert(.alt) }
        if f.contains(.control) { mods.insert(.ctrl) }
        return KeyEncoder.hardware(base, mods, command: f.contains(.command), mode)
    }

    override func mouseModeChanged(source: Terminal) {
        // 不调 super（见上）。会话关了鼠标上报：发滚轮的这一次拖动到此为止
        if source.mouseMode == .off, roll?.target == .wheel { endRoll() }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        // 手指按下：惯性停住（和列表一样）。没拖起来就松开的，停在最近的一行
        if let r = roll, r.gliding {
            r.gliding = false
            r.speed = 0
            r.touching = true
            r.held = true
        }
        super.touchesBegan(touches, with: event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesEnded(touches, with: event)
        letGo()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesCancelled(touches, with: event)
        letGo()
    }

    /// 按住停了惯性、没拖起来就松开了（拖起来了的是手势收尾）
    private func letGo() {
        guard let r = roll, r.held, wheelPan?.state != .began, wheelPan?.state != .changed else { return }
        r.held = false
        r.touching = false
        settle(r, now: CACurrentMediaTime())
    }

    /// 现在上下拖是什么（手指按着的是屏幕上自己滚的一块时另算：panel）
    var scrollTarget: ScrollTarget {
        let t = getTerminal()
        if readOnly { return .native }   // 只看：发不了键，滚轮、方向键都送不过去
        if allowMouseReporting && t.mouseMode != .off { return .wheel }
        if t.isCurrentBufferAlternate && t.alternateScrollMode && !selectionActive { return .arrows }
        return .native
    }

    /// 手指按在这一格时拖的是屏幕上自己滚的哪一块（ScreenPanel；nil：不是，照 scrollTarget）。rows：屏幕上每一行的字。普通屏幕上停在
    /// 最新那一屏、没选着字时才认；备用屏幕上没开鼠标上报的本来就发方向键
    private func panel(_ rows: [String], at g: (row: Int, col: Int, cols: Int, rows: Int)) -> ScreenPanel? {
        let t = getTerminal(), target = scrollTarget, mouse = target == .wheel
        guard !readOnly, !rows.isEmpty, mouse || target == .native && !t.isCurrentBufferAlternate && !selectionActive && (!canScroll || scrollPosition >= 1)
        else { return nil }
        let bar = ScreenPanel.wantsBar(tool: tool, mouse: mouse, first: rows[0])
            ? ScreenPanel.Bar.find(rows: t.rows, cols: t.cols) { t.getCharacter(col: $1, row: $0) } : nil
        return ScreenPanel.find(tool: tool, rows: rows, cols: t.cols, mouse: mouse, bar: bar, row: g.row, col: g.col)
    }

    /// 记下手指按在哪一格（point 在视图里）
    private func grab(at point: CGPoint) {
        let t = getTerminal()
        guard let s = spot(point, in: nil) else { return }
        grabbed = (s.row, s.col, t.cols, t.rows)
    }

    /// 拖起来了：归不归这边（会话要滚轮、方向键，或者手指按着的是屏幕上自己滚的一块；不归的是 SwiftTerm 自己的回滚）。按在哪一格记下来
    fileprivate func grabs(_ pan: UIPanGestureRecognizer) -> Bool {
        let p = pan.location(in: self), d = pan.translation(in: self)
        grab(at: CGPoint(x: p.x - d.x, y: p.y - d.y))
        if roll != nil || scrollTarget != .native { return true }
        return grabbed.map { panel(screenRows(), at: $0) != nil } ?? false
    }

    private func installWheel() {
        guard wheelPan == nil else { return }
        let g = UIPanGestureRecognizer(target: self, action: #selector(panned(_:)))
        g.maximumNumberOfTouches = 1
        gate.view = self
        g.delegate = gate
        addGestureRecognizer(g)
        panGestureRecognizer.require(toFail: g)   // SwiftTerm 自己的回滚：等它不接手了再动
        wheelPan = g
    }

    // MARK: 拖动（docs/dev/ios.md「滚动」）
    //
    // 会话里的程序自己翻页时，手指拖到哪（finger，行）由 WheelPacer 定什么时候发几格；SwiftTerm 每画好一帧，TapLayer 把画好的图
    // 交过来，ScreenWatch 认出整块挪了几行，图拼进 ScrollVeil（盖在会挪的那几行上），ScrollFollow 定那一层每一帧摆在哪；
    // 一秒 120 次（CADisplayLink；主线程跟不上时降到 60，DragPace）。松手后照惯性滑，停在手指（惯性）停下的那一行（那头翻过了的退回来），
    // 盖着的撤掉

    @objc private func panned(_ g: UIPanGestureRecognizer) {
        switch g.state {
        case .began, .changed:
            if g.state == .began {
                guard let r = roll ?? startRoll() else { return }
                r.touching = true
                r.held = false
                r.gliding = false
                r.released = false
                r.pacer.resume()
            }
            // 拖着的时候这一次拖动停了（会话改了大小：手机上按方向键翻 less 算打字，会话改成照手机排；程序换了）：照新的画面接着拖
            guard let r = roll ?? startRoll() else { return }
            let dy = g.translation(in: self).y
            g.setTranslation(.zero, in: self)
            r.finger += Double(dy / r.cell.height)
            r.point = g.location(in: self)
        case .ended:
            guard let r = roll else { return }
            r.touching = false
            let v = g.velocity(in: self).y
            if abs(v) > Self.flingMin {
                r.gliding = true
                r.speed = Double(v / r.cell.height)
            } else {
                settle(r, now: CACurrentMediaTime())
            }
        default:
            guard let r = roll else { return }
            r.touching = false
            settle(r, now: CACurrentMediaTime())
        }
    }

    /// 按下（拖起来）的那一刻：照现在屏幕上的这一帧算起
    private func startRoll() -> Roll? {
        let target = scrollTarget
        let t = getTerminal()
        guard window != nil, let cell = exactCell() else { return nil }
        // 拖着的时候会话改了大小：原来按的那一格不作数了，照手指现在在哪
        if grabbed.map({ $0.cols != t.cols || $0.rows != t.rows }) ?? true, let g = wheelPan { grab(at: g.location(in: self)) }
        guard let grabbed else { return nil }
        let panel = panel(screenRows(), at: grabbed)
        guard target != .native || panel != nil else { return nil }
        let means = panel?.means ?? (target == .wheel ? .mouse : .keys)
        let before = known.flatMap { $0.cols == t.cols && $0.rows == t.rows && ($0.panel?.same(as: panel) ?? (panel == nil)) ? $0 : nil }
        let r = Roll(target: target, panel: panel, means: means, grab: grabbed, known: before?.region, cell: cell,
                     pacer: WheelPacer(means: means, panel: panel, screen: t.rows, rtt: rttSeen, leading: leadSeen, step: before?.step ?? 1),
                     drag: DragPace.shared.begin(now: CACurrentMediaTime()))
        roll = r
        (layer as? TapLayer)?.onDraw = { [weak self] image in self?.drew(image) }
        // 现在屏幕上的这一帧：马上画一遍拿到图（上一次认出过会挪的那一块的，这就盖上）
        layer.setNeedsDisplay()
        layer.displayIfNeeded()
        r.last = CACurrentMediaTime()
        absorb(r, now: r.last)
        let link = CADisplayLink(target: self, selector: #selector(tick(_:)))
        DragPace.apply(r.drag.rate, to: link)
        link.add(to: .main, forMode: .common)
        r.link = link
        return r
    }

    /// 松手了（惯性也停了）：停在哪一行由 WheelPacer 定，画面用弹簧过去
    private func settle(_ r: Roll, now: CFTimeInterval) {
        guard !r.released else { return }
        r.released = true
        r.gliding = false
        r.speed = 0
        r.stoppedAt = now
        r.finger = Double(r.pacer.rest(target: r.finger))
        r.follow.jump(r.finger)
        #if DEBUG
        r.rested = Int(r.finger)
        #endif
    }

    @objc private func tick(_ link: CADisplayLink) {
        guard let r = roll else {
            link.invalidate()
            return
        }
        let now = link.timestamp
        let gap = now - r.last
        // 主线程跟不上屏幕最高的那一档（漏帧漏得密，或者分栏里别的一格刚降了）：当场降到稳定的 60
        if DragPace.shared.frame(&r.drag, now: now, gap: gap, interval: link.targetTimestamp - link.timestamp) { DragPace.apply(.steady, to: link) }
        let dt = min(max(gap, 0), 0.05)
        r.last = now
        // 程序不翻了（关了鼠标上报、离开了备用屏幕）、终端换了大小：到此为止，露出底下 SwiftTerm 画的
        let t = getTerminal()
        guard window != nil, scrollTarget == r.target, t.cols == r.cols, t.rows == r.rows else {
            endRoll()
            return
        }
        absorb(r, now: now)
        // 拖的那一块没了、换了地方（关了、里面来了新的字长高了）：到此为止，手指还按着的照新的画面重新认
        if r.watch?.gone(now: now) == true {
            endRoll()
            return
        }
        #if DEBUG
        swiping(r, now: now)
        #endif
        if r.gliding {
            r.finger += r.speed * dt
            r.speed *= pow(Self.deceleration, dt * 1000)
            if abs(r.speed) * Double(r.cell.height) < Self.glideEnd { settle(r, now: now) }
        } else if r.touching, dt > 0 {
            // 手指的速度：照这一帧走了多少平滑一下（手势报的速度在手指停住时不更新）
            let inst = (r.finger - r.seen) / dt
            r.speed += (inst - r.speed) * (1 - exp(-dt / 0.05))
            if abs(r.speed) >= Self.holdSpeed { r.movedAt = now }
        }
        r.seen = r.finger
        if !r.released { r.follow.follow(r.finger) }
        // 拖的那一块这一帧里不在：先不发（方向键会发到输入框里）
        let n = r.watch?.missing == true ? 0 : r.released ? r.pacer.toward(now: now)
            : r.pacer.due(target: r.finger, velocity: r.speed, now: now, hold: r.touching && now - r.movedAt > Self.holdAfter)
        if n != 0 { push(n, r) }
        _ = r.pacer.expire(now: now)
        // 松手以后 goal 改了（到顶翻不动了、那头自己挪了）：照 goal 停（多要了的、加速翻过了头的由 toward 退回手指停下的那一行）
        if r.released, let g = r.pacer.goal, Double(g) != r.finger {
            r.finger = Double(g)
            r.follow.jump(r.finger)
        }
        // 还在路上的那几行：画面先照手指走过去（没到的空着，到了补上）
        r.follow.expect(r.pacer.expected(now: now))
        if let b = r.veil?.bounds { r.follow.bound(lo: b.lo, hi: b.hi) }
        r.follow.step(dt)
        r.veil?.show(r.follow.position, origin: rowOrigin(r.cell), width: bounds.width)
        r.track(finger: r.finger)
        #if DEBUG
        if let b = r.veil?.bounds {
            r.shown += 1
            r.stretch = max(r.stretch, r.follow.position - b.hi, b.lo - r.follow.position)
        }
        #endif
        if r.released {
            let done = r.pacer.arrived(now: now) && (r.veil == nil || r.follow.settled)
            let quiet = now - max(r.stoppedAt, r.pacer.answeredAt)
            if done || quiet > max(Self.settleMax, 6 * r.pacer.rtt) || now - r.stoppedAt > Self.settleCap { endRoll() }
        }
    }

    /// 刚画好的一帧（TapLayer 交过来的；在 SwiftTerm 画的那一刻读每一行的字，和图对得上）
    private func drew(_ image: CGImage?) {
        guard let r = roll else { return }
        let ms = (layer as? TapLayer)?.drawMs ?? 0
        r.drawn = (image, image == nil ? nil : looking(r), ms)
        r.drag.drew(ms)
    }

    /// 屏幕现在的样子：每一行的字（拖的是只占一边的窗口：它那几列的）、拖的那一块还在不在、第 0 行离视图最上面多远
    private func looking(_ r: Roll) -> Look {
        let all = screenRows(), p = r.panel == nil ? nil : panel(all, at: r.grab)
        return Look(rows: p?.cols.map { screenRows($0) } ?? all, panel: p, top: rowOrigin(r.cell).y - bounds.origin.y)
    }

    /// 处理刚画好的那一帧：认出挪了几行，拼进盖着的那一层
    private func absorb(_ r: Roll, now: CFTimeInterval) {
        guard let d = r.drawn else { return }
        r.drawn = nil
        // 画它、处理它一共多久（FramePacer 看够不够快、统计里的「拼一帧最长」）
        let began = CACurrentMediaTime()
        defer { r.drag.event(draw: d.ms, absorb: (CACurrentMediaTime() - began) * 1000) }
        var image = d.image, look = d.look
        if image == nil {
            // 拿不到 SwiftTerm 画好的那一张（图层给的不是位图）：自己照现在的样子再画一张
            image = renderNow()
            look = looking(r)
            #if DEBUG
            r.rendered += 1
            #endif
        }
        guard let image, let look else { return }
        #if DEBUG
        r.frames += 1
        #endif
        let scale = layer.contentsScale
        guard var w = r.watch else {
            let w = ScreenWatch(rows: look.rows, region: r.known, panel: r.panel)
            r.watch = w
            r.base = (image, look.top)
            if let region = w.region { cover(r, image, scale: scale, region: region, top: look.top) }
            return
        }
        let seen = w.see(look.rows, panel: look.panel, at: now)
        r.watch = w
        // 画面动了，可认不出挪了几行（还没盖上的时候）：WheelPacer 不当那头没照着翻
        if w.stirred, r.veil == nil { r.pacer.stirred() }
        switch seen {
        case .moved(let s):
            let before = r.pacer.confirmed
            r.pacer.moved(s.k, now: now)
            r.pacer.fit(s.region)
            if let v = r.veil {
                v.land(image, scale: scale, region: s.region, at: r.pacer.confirmed, top: look.top)
            } else if !r.lost, let base = r.base {
                // 头一次认出会挪的那一块：上一帧、这一帧拼起来盖上，画面先摆在那头已经翻到的地方（屏幕上正是这一帧），再赶上手指；
                // 那头翻过了手指（多要的、加速多翻的）：手指从那头翻到的地方算起，画面不往回退
                cover(r, base.image, scale: scale, region: s.region, at: before, top: base.top)
                r.veil?.land(image, scale: scale, region: s.region, at: r.pacer.confirmed, top: look.top)
                if let b = r.veil?.bounds { r.follow.bound(lo: b.lo, hi: b.hi) }
                if !r.released {
                    let ahead = r.pacer.ahead(of: r.finger)
                    r.finger += ahead
                    r.seen += ahead
                    r.follow.follow(r.finger)
                }
                r.follow.hold(Double(r.pacer.confirmed))
            }
            r.base = (image, look.top)
        case .same:
            // 原地冒出来、不跟着挪的那几行（ScreenWatch 去掉了）露出底下 SwiftTerm 画的
            if let v = r.veil { v.land(image, scale: scale, region: w.region ?? v.region, at: r.pacer.confirmed, top: look.top) }
            r.base = (image, look.top)
        case .unsure:
            break
        case .lost:
            // 整屏换了：不盖了，这一次拖动照旧发滚轮、方向键（挪了几行看不出来：发了的都当翻到了）
            r.lost = true
            r.base = nil
            r.pacer.lost()
            uncover(r)
        }
    }

    /// 盖上：从这一帧起拼（只占一边的窗口只盖它那几列）
    private func cover(_ r: Roll, _ image: CGImage, scale: CGFloat, region: Range<Int>, at: Int = 0, top: CGFloat) {
        let span = r.panel?.cols.map { CGFloat($0.lowerBound) * r.cell.width..<CGFloat($0.upperBound) * r.cell.width }
        let v = ScrollVeil(cell: r.cell.height, keep: ScrollTape.keep(rows: r.rows), background: nativeBackgroundColor.cgColor, span: span)
        v.land(image, scale: scale, region: region, at: at, top: top)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.addSublayer(v.layer)
        CATransaction.commit()
        r.veil = v
        if let b = v.bounds { r.follow.bound(lo: b.lo, hi: b.hi) }
        v.show(r.follow.position, origin: rowOrigin(r.cell), width: bounds.width)
    }

    private func uncover(_ r: Roll) {
        guard let v = r.veil else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        v.layer.removeFromSuperlayer()
        CATransaction.commit()
        r.veil = nil
    }

    /// 这一次拖动到此为止（停稳了、程序不翻了、视图不在了）：撤掉盖着的，记下认出来的那一块、估出来的来回
    private func endRoll() {
        guard let r = roll else { return }
        roll = nil
        r.link?.invalidate()   // CADisplayLink 留着 self：停的时候一定放掉
        r.link = nil
        (layer as? TapLayer)?.onDraw = nil
        uncover(r)
        if let region = r.watch?.region { known = (region, r.cols, r.rows, r.panel, r.pacer.step) }
        rttSeen = r.pacer.rtt
        leadSeen = r.pacer.leading
        DragPace.shared.end(r.drag, behind: r.behind, rttMs: r.pacer.rtt * 1000)
        #if DEBUG
        rolled = "\(r.pacer.confirmed) frames \(r.frames) rendered \(r.rendered) veil \(r.shown) " + r.metrics
        if let s = swipe {
            swipe = nil
            s.done(rolled ?? "")
        }
        #endif
    }

    /// 往会话里发了字节（TerminalSurface.typed）：是这边的人打字、粘贴时（不是这一次拖动自己发的滚轮、方向键，不是 SwiftTerm 替程序
    /// 回答的查询），这一次拖动到此为止：打的也许是关掉那一块的 Esc，接着发的方向键就进了输入框。和 Mac 上一样
    func sentOut() {
        guard roll != nil, !pushing, !engineSending else { return }
        endRoll()
    }

    /// 发 n 格（往回看是正）：滚轮在手指那一格，方向键照程序要的写法；一次写出去
    private func push(_ n: Int, _ r: Roll) {
        pushing = true
        defer { pushing = false }
        if r.means == .mouse {
            sendWheel(n, at: r.point, in: r.panel)
        } else {
            send(data: ScreenPanel.bytes(n, r.means, app: getTerminal().applicationCursor)[...])
        }
    }

    /// 视图里的这一点在屏幕上的哪一格、离第 0 行第 0 列多少点（UIScrollView 的坐标带着滚过的距离，减掉）。panel：拖的是这一块，手指拖出了
    /// 它的收回到它里面（Claude Code 按位置认滚的是哪一块）
    private func spot(_ point: CGPoint, in panel: ScreenPanel?) -> (row: Int, col: Int, x: CGFloat, y: CGFloat)? {
        guard let cell = exactCell() else { return nil }
        let t = getTerminal(), o = rowOrigin(cell)
        let x = max(0, min(point.x - o.x, CGFloat(t.cols) * cell.width - 1))
        let y = max(0, min(point.y - o.y, CGFloat(t.rows) * cell.height - 1))
        let col = min(t.cols - 1, Int(x / cell.width)), row = min(t.rows - 1, Int(y / cell.height))
        guard let c = panel?.inside(row: row, col: col), c.row != row || c.col != col else { return (row, col, x, y) }
        return (c.row, c.col, (CGFloat(c.col) + 0.5) * cell.width, (CGFloat(c.row) + 0.5) * cell.height)
    }

    /// 屏幕的第 0 行第 0 列在视图里的哪儿（对齐到像素）：滚过的距离。普通屏幕上有回滚时 UIScrollView 停的地方和行对不齐（TerminalBox
    /// 多给的那半个点；手指停在离最下面半行以内的，SwiftTerm 也算停在最下面）
    private func rowOrigin(_ cell: CGSize) -> CGPoint {
        let s = max(1, layer.contentsScale), y = CGFloat(getTerminal().getTopVisibleRow()) * cell.height - bounds.origin.y
        return CGPoint(x: bounds.origin.x, y: bounds.origin.y + (y * s).rounded() / s)
    }

    /// n 格滚轮（往上是正）：手指在哪一格
    private func sendWheel(_ n: Int, at point: CGPoint, in panel: ScreenPanel?) {
        guard n != 0, let at = spot(point, in: panel) else { return }
        let t = getTerminal()
        let scale = window?.contentScaleFactor ?? 1
        let flags = t.encodeButton(button: n > 0 ? 4 : 5, release: false, shift: false, meta: false, control: false)
        gathered = []
        for _ in 0..<abs(n) {
            t.sendEvent(buttonFlags: flags, x: at.col, y: at.row, pixelX: Int(at.x * scale), pixelY: Int(at.y * scale))
        }
        let bytes = gathered ?? []
        gathered = nil
        if !bytes.isEmpty { super.send(source: t, data: bytes[...]) }
    }

    override func send(source: Terminal, data: ArraySlice<UInt8>) {
        if gathered != nil {
            gathered?.append(contentsOf: data)
            return
        }
        engineSending = true
        defer { engineSending = false }
        super.send(source: source, data: data)
    }

    /// 一格多大（点）：和 SwiftTerm 画的一样（行在第「行号 × 行高」点上）
    private func exactCell() -> CGSize? {
        let t = getTerminal(), f = getOptimalFrameSize()
        guard t.cols > 0, t.rows > 0, f.width > 0, f.height > 0 else { return nil }
        return CGSize(width: f.width / CGFloat(t.cols), height: f.height / CGFloat(t.rows))
    }

    /// 屏幕上每一行的字（行尾的空白去掉；cols：只要这几列的）
    private func screenRows(_ cols: Range<Int>? = nil) -> [String] {
        let t = getTerminal()
        return (0..<t.rows).map {
            guard let line = t.getLine(row: $0) else { return "" }
            return ScreenPanel.plain(line.translateToString(trimRight: true, startCol: cols?.lowerBound ?? 0, endCol: cols?.upperBound ?? -1,
                                                            skipNullCellsFollowingWide: true))
        }
    }

    /// 照现在的样子画一张（和 SwiftTerm 画进图层的一样：同样的缩放、滚过的距离）
    private func renderNow() -> CGImage? {
        let s = layer.contentsScale
        let w = Int((bounds.width * s).rounded(.up)), h = Int((bounds.height * s).rounded(.up))
        let info = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        guard w > 0, h > 0, let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                                               space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info) else { return nil }
        ctx.translateBy(x: 0, y: CGFloat(h))
        ctx.scaleBy(x: s, y: -s)
        ctx.translateBy(x: -bounds.origin.x, y: -bounds.origin.y)
        UIGraphicsPushContext(ctx)
        draw(bounds)
        UIGraphicsPopContext()
        return ctx.makeImage()
    }

    #if DEBUG
    /// 上一次拖动的结果（TestDriver 用）：那头翻了几行、处理了几帧、其中自己画的几帧、盖着的那一层摆了几次，后面是 Roll.metrics
    private(set) var rolled: String?
    /// testSwipe 当成的那一下手指：拖多少行、几秒拖完、松手时每秒还走几行，从什么时候起、已经拖了几行；松手的那一刻、停稳了告诉谁
    fileprivate var swipe: (rows: Double, seconds: Double, fling: Double, start: CFTimeInterval, moved: Double, halfway: () -> Void, done: (String) -> Void)?

    /// testSwipe：手指照时间匀速往下拖，拖完松手。和手势一样每一帧加上这一帧拖的（头一次盖上时手指会被挪到那头翻到的地方）
    private func swiping(_ r: Roll, now: CFTimeInterval) {
        guard var s = swipe, r.touching else { return }
        let p = min(1, (now - s.start) / s.seconds)
        r.finger += s.rows * p - s.moved
        s.moved = s.rows * p
        swipe = s
        r.point = CGPoint(x: bounds.midX, y: bounds.midY)
        guard p >= 1 else { return }
        r.touching = false
        r.seen = r.finger
        if s.fling != 0 {
            r.gliding = true
            r.speed = s.fling
        } else {
            settle(r, now: now)
        }
        s.halfway()
    }
    #endif
}

#if DEBUG
extension SizedTerminalView {
    /// TestDriver 用：屏幕上每一行的字
    func testRows() -> [String] {
        screenRows()
    }

    /// TestDriver 用：终端现在多大
    func testSize() -> (cols: Int, rows: Int) {
        (getTerminal().cols, getTerminal().rows)
    }

    /// TestDriver 用：会话开着鼠标上报时，当成手指往下拖了 rows 行（一次发 rows 格往上的滚轮）；没开是 false
    func testDrag(rows: Int) -> Bool {
        guard scrollTarget == .wheel else { return false }
        sendWheel(rows, at: CGPoint(x: bounds.midX, y: bounds.midY), in: nil)
        return true
    }

    /// TestDriver 用：当成手指在当中往下拖 rows 行（seconds 秒匀速拖完；负的是往上拖），松手时每秒还走 fling 行；拖动的那一路
    /// 和手势的一样。halfway：松手的那一刻（盖着的那一层正在挪）。停稳了交出 rolled
    func testSwipe(rows: Double, seconds: Double, fling: Double, halfway: @escaping () -> Void, done: @escaping (String) -> Void) {
        grab(at: CGPoint(x: bounds.midX, y: bounds.midY))
        guard roll == nil, let r = startRoll() else {
            done("no")
            return
        }
        r.point = CGPoint(x: bounds.midX, y: bounds.midY)
        swipe = (rows, max(seconds, 0.01), fling, CACurrentMediaTime(), 0, halfway, done)
    }
}
#endif

/// 自己的拖动手势什么时候接手：上下拖（左右拖的不管），会话要滚轮、方向键，或者手指按着的是屏幕上自己滚的一块
private final class WheelGate: NSObject, UIGestureRecognizerDelegate {
    weak var view: SizedTerminalView?

    func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
        guard let view, let pan = g as? UIPanGestureRecognizer else { return false }
        let v = pan.velocity(in: view)
        return abs(v.y) > abs(v.x) && view.grabs(pan)
    }
}

/// 一帧画好时屏幕的样子（SizedTerminalView.looking）
private struct Look {
    /// 每一行的字（拖的是只占一边的窗口：它那几列的）
    let rows: [String]
    /// 拖的那一块这一帧里认出来的样子（nil：不在了，或者拖的是整个屏幕）
    let panel: ScreenPanel?
    /// 屏幕的第 0 行离视图最上面多远（点）
    let top: CGFloat
}

/// 一次拖动：按下到停稳（含松手后的惯性）。行数往下拖、往回看是正，按下时屏幕上的那一帧算 0
private final class Roll {
    let target: SizedTerminalView.ScrollTarget
    /// 拖的是屏幕上自己滚的哪一块（nil 是整个屏幕）；拿什么滚；手指按在哪一格、那时终端多大
    let panel: ScreenPanel?
    let means: ScreenPanel.Means
    let grab: (row: Int, col: Int, cols: Int, rows: Int)
    /// 上一次拖它时认出来的会挪的那几行：一按下就盖上
    let known: Range<Int>?
    var cols: Int { grab.cols }
    var rows: Int { grab.rows }
    /// 一格多大（点）
    let cell: CGSize
    var pacer: WheelPacer
    var follow = ScrollFollow()
    /// 认过的上一帧（按下时那一帧画好以后才有）
    var watch: ScreenWatch?
    /// 盖着的那一层：认出会挪的那一块以后才有；整屏换了（lost）就不盖了
    var veil: ScrollVeil?
    var lost = false
    /// 认过的上一帧的图、第 0 行在图上多低的地方：还没盖上时，认出会挪的那一块以后它是拼出来的那一条的头一截
    var base: (image: CGImage, top: CGFloat)?
    /// 手指（惯性）到哪了、每秒走几行；上一帧时手指在哪、最近一次在动是什么时候
    var finger = 0.0
    var speed = 0.0
    var seen = 0.0
    var movedAt: CFTimeInterval = 0
    var touching = true
    /// 手指按住了惯性，还没拖起来
    var held = false
    var gliding = false
    /// 松手了（惯性也停了：停在哪一行是 pacer.goal）、什么时候
    var released = false
    var stoppedAt: CFTimeInterval = 0
    /// 滚轮报在哪（手指在哪）
    var point = CGPoint.zero
    var last: CFTimeInterval = 0
    /// SwiftTerm 刚画好的一帧（下一次 tick 里处理）：图（拿不到是 nil）、那时屏幕的样子、画它花了几毫秒
    var drawn: (image: CGImage?, look: Look?, ms: Double)?
    var link: CADisplayLink?
    /// 这一次拖动走了几帧、卡了几次，SwiftTerm 画一帧、处理一帧最长各几毫秒（DragPace 照它换档，拖完交给 DragPace.end）
    var drag: FramePacer.Drag
    /// 统计（DragPace.end；调试版的 metrics 也用）：手指带着走的几帧、其中没跟上的，手指按着时画面往回退得最多的几行
    var follows = 0
    var behind = 0
    var back = 0.0
    /// track 上一帧的手指、画面，手指往哪走，往那边最远到过哪
    private var tracked: (finger: Double, shown: Double, heading: Double, peak: Double)?
    #if DEBUG
    var frames = 0
    var rendered = 0
    var shown = 0
    var stretch = 0.0
    var rested: Int?
    #endif

    init(target: SizedTerminalView.ScrollTarget, panel: ScreenPanel?, means: ScreenPanel.Means, grab: (row: Int, col: Int, cols: Int, rows: Int),
         known: Range<Int>?, cell: CGSize, pacer: WheelPacer, drag: FramePacer.Drag) {
        self.target = target
        self.panel = panel
        self.means = means
        self.grab = grab
        self.known = known
        self.cell = cell
        self.pacer = pacer
        self.drag = drag
    }

    /// 这一帧盖着的那一层摆好了（手指或惯性在 finger）：手指带着走时离手指半行以上的算没跟上（拉过头的几行 tick 里另算）；
    /// 手指往一个方向走以来画面最远到过哪、又往回退了几行（back：手指按着、惯性带着时画面不该自己往回退）
    func track(finger: Double) {
        guard veil != nil, !released else { return }
        follows += 1
        if abs(follow.position - finger) > 0.5 { behind += 1 }
        let p = follow.position
        var t = tracked ?? (finger, p, 0, p)
        let turn = finger > t.finger + 1e-9 ? 1.0 : finger < t.finger - 1e-9 ? -1.0 : t.heading
        if turn != t.heading {
            t.heading = turn
            t.peak = t.shown
        }
        t.peak = t.heading > 0 ? max(t.peak, p) : min(t.peak, p)
        let d = (t.peak - p) * t.heading
        if d > back { back = d }
        t.finger = finger
        t.shown = p
        tracked = t
    }

    #if DEBUG
    /// rolled 后面那一截（两个 App 一样）：拉过头最多几行（还没拼上、空着的也算），手指带着走的几帧里没跟上的几帧，松手停在哪一行
    /// （rest），拖起来 0.25 秒以后两帧之间隔了一帧半以上的次数（主线程卡住了），SwiftTerm 画一帧、处理一帧最长各几毫秒，
    /// 估出来的来回（毫秒），手指带着走时画面往回退得最多的几行
    var metrics: String {
        String(format: "stretch %.2f follow %d behind %d rest %d hitch %d draw %.1f absorb %.1f rtt %.0f back %.2f",
               stretch, follows, behind, rested ?? 0, drag.hitches, drag.drawMs, drag.absorbMs, pacer.rtt * 1000, back)
    }
    #endif
}

/// 终端视图的图层：SwiftTerm 画完一帧时把画好的那一张交给 onDraw（只在拖动时接上，见 ScrollVeil）。拿不到图（图层给的不是位图）
/// 交 nil
private final class TapLayer: CALayer {
    var onDraw: ((CGImage?) -> Void)?
    /// 刚才 SwiftTerm 画那一帧花了几毫秒（拖动时的统计、FramePacer）
    private(set) var drawMs = 0.0

    override func draw(in ctx: CGContext) {
        let began = CACurrentMediaTime()
        super.draw(in: ctx)
        drawMs = (CACurrentMediaTime() - began) * 1000
        if let onDraw { onDraw(ctx.makeImage()) }
    }
}

/// SwiftTerm 的回调（都在主线程上）
private final class TerminalBridge: TerminalViewDelegate {
    weak var surface: TerminalSurface?

    func send(source: TerminalView, data: ArraySlice<UInt8>) {
        MainActor.assumeIsolated { surface?.typed(data) }
    }

    // 会话里的程序设的终端标题不显示：终端上面那一行写的是会话的内容简介（TerminalSession.topic，三种工具一样）
    func setTerminalTitle(source: TerminalView, title: String) {}

    func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {
        MainActor.assumeIsolated { surface?.open(link) }
    }

    func clipboardCopy(source: TerminalView, content: Data) {
        MainActor.assumeIsolated { surface?.copied(content) }
    }

    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func scrolled(source: TerminalView, position: Double) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
    func bell(source: TerminalView) {}
    func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
    func clipboardRead(source: TerminalView) -> Data? { nil }
}

/// 放进 SwiftUI：视图是 TerminalSession 自己留着的那一个
struct TerminalHost: UIViewRepresentable {
    let session: TerminalSession
    /// 一出来就接键盘（不是只看的话）：整页的终端总是；iPad 分栏里只有正在用的那一格。iPad 上没接实体键盘时不弹（TerminalSurface.autoFocus）
    var autofocus = true
    /// 「一直显示按键条」（AppModel.keysPinned）：开着时键盘上不贴那一排（它在终端下面：PinnedKeys）
    var keysPinned = false
    /// 接了键盘（点了它）时告诉谁：iPad 分栏里那一格算正在用的
    var onFocus: (() -> Void)?

    func makeUIView(context: Context) -> UIView {
        let s = TerminalSurface.of(session)
        s.view.onFocus = onFocus
        s.keysPinned = keysPinned
        if autofocus { DispatchQueue.main.async { s.autoFocus() } }
        return s.box
    }

    func updateUIView(_ view: UIView, context: Context) {
        let s = TerminalSurface.of(session)
        s.view.onFocus = onFocus
        s.keysPinned = keysPinned
    }
}

/// 按键条放进 SwiftUI（「一直显示按键条」开着时终端下面的那一条：PinnedKeys）：视图是 TerminalSurface 留着的那一个。
/// enter：软键盘没弹着、也没接着实体键盘（没有回车键可按）时露出 ⏎
struct KeyBarHost: UIViewRepresentable {
    let session: TerminalSession
    var enter = false

    func makeUIView(context: Context) -> UIView {
        guard let bar = TerminalSurface.of(session).pinnedBar else { return UIView() }
        bar.enter = enter
        return bar
    }

    func updateUIView(_ view: UIView, context: Context) {
        (view as? KeyBar)?.enter = enter
    }
}

extension TerminalSession {
    var terminalSize: (cols: Int, rows: Int) {
        (surface as? TerminalSurface)?.size ?? (80, 24)
    }

    /// 显示着它的那一格接键盘（App 自己接的：iPad 分栏里换到它、放进去；iPad 上没接实体键盘时不弹，见 TerminalSurface.autoFocus）
    func showKeyboard() {
        (surface as? TerminalSurface)?.autoFocus()
    }

    func hideKeyboard() {
        (surface as? TerminalSurface)?.hideKeyboard()
    }

    /// 发一个键（终端菜单里的「快捷键」）：和键盘上面那一排的键一样编（TerminalSurface.sendKey）
    func sendKey(_ k: TermKey) {
        (surface as? TerminalSurface)?.sendKey(k)
    }
}

/// 拖进终端的一张图片（从「照片」「文件」、别的 App 里拖来的；iPad 上常用）：会话收图片、能操作、接着时才接住（accepts），
/// PNG、JPEG、GIF、WebP 原样取，别的格式（HEIC 这类）转成 PNG，交给 onImage（贴图片）。和 Mac App 把图片文件拖进终端一样
@MainActor
final class ImageDrop: NSObject, UIDropInteractionDelegate {
    var accepts: () -> Bool = { false }
    var onImage: (Data) -> Void = { _ in }
    private static let raw: [UTType] = [.png, .jpeg, .gif, .webP]

    func dropInteraction(_ interaction: UIDropInteraction, canHandle session: UIDropSession) -> Bool {
        session.items.count == 1 && session.hasItemsConforming(toTypeIdentifiers: [UTType.image.identifier]) && accepts()
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidUpdate session: UIDropSession) -> UIDropProposal {
        UIDropProposal(operation: accepts() ? .copy : .cancel)
    }

    func dropInteraction(_ interaction: UIDropInteraction, performDrop session: UIDropSession) {
        guard let item = session.items.first?.itemProvider else { return }
        let deliver: (Data?) -> Void = { [weak self] data in
            guard let data else { return }
            DispatchQueue.main.async { self?.onImage(data) }
        }
        if let type = Self.raw.first(where: { item.hasItemConformingToTypeIdentifier($0.identifier) }) {
            item.loadDataRepresentation(forTypeIdentifier: type.identifier) { data, _ in deliver(data) }
        } else if item.canLoadObject(ofClass: UIImage.self) {
            item.loadObject(ofClass: UIImage.self) { obj, _ in deliver((obj as? UIImage)?.pngData()) }
        }
    }
}
