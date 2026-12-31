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
    private var frames = SyncFrames()
    private var holdWatched = 0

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
        view.changeScrollback(Self.scrollback)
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
        view.canSend = { [weak terminal] in terminal?.canPaste ?? false }
        view.tool = terminal.session.tool?.rawValue ?? ""
        view.followMouseMode()
        terminal.sink = { [weak self] data in self?.received(data) }
    }

    /// 会话的输出：同步输出的一帧攒齐了再交给 SwiftTerm（见 SyncFrames），开始了一直没结束的过一会儿照原样交
    private func received(_ data: Data) {
        show(frames.take(data))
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
        view.followMouseMode()
    }

    /// 终端留多少行回滚（SwiftTerm 默认 500）：普通屏幕的会话（远程启动的、cca remote inline on 以后启动的）输出都留在回滚里，
    /// 触控板往回翻看的就是它。iPhone 上是 5000 行
    static let scrollback = 10000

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
        view.sentOut()
        terminal?.write(data)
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
/// ⇧⏎ 在程序没开 kitty 键盘协议时是换行（watchKeys）；触控板上下滑时画面跟着手指走（下面「触控板上下滑」）。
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
        endRoll()   // 点在看着的那一行上：跟着手指走的先停下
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

    /// SwiftUI 每排一次版（窗口里别处变了也排）都把同样的大小再设一遍，SwiftTerm 收到就把整个终端重画（4K 屏上一次 7–11 毫秒）：
    /// 大小没变就到此为止
    override func setFrameSize(_ newSize: NSSize) {
        guard newSize != frame.size else { return }
        endRoll(keep: true)   // 终端要重新排：跟着手指走的到此为止
        super.setFrameSize(newSize)
        onLayout?()
    }

    /// SwiftTerm 的光标是一个子视图（CaretView）：程序藏起光标时拿掉、显示时加回，光标挪了就改它的位置（Claude Code、Codex 每画一帧都先藏后显示）。
    /// 子视图照默认把位置换成自动布局的约束，一加一拿、一挪都改约束；SwiftUI 放终端的那一层看到约束变了，就重新量终端、整个窗口重新排版
    /// （一秒几十次，还连着上面的整屏重画）。光标的位置都是 SwiftTerm 自己算好设的，用不着约束。换 SwiftTerm 的版本时看这个类名还对不对
    override func didAddSubview(_ subview: NSView) {
        super.didAddSubview(subview)
        if subview.translatesAutoresizingMaskIntoConstraints, String(describing: type(of: subview)) == "CaretView" {
            subview.translatesAutoresizingMaskIntoConstraints = false
        }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        watchScroll()
        if window != nil {
            layer?.contentsScale = window?.backingScaleFactor ?? 2
            registerDrops()
            onLayout?()
        } else {
            endRoll()
        }
    }

    // MARK: 触控板上下滑（docs/dev/remote.md「Mac 上用触控板滚动」）
    //
    // 触控板、妙控鼠标上下滑：画面跟着手指走（照屏幕的刷新率，高刷屏上一秒一百多帧；主线程跟不上时降到 60，DragPace），松手后照系统给的
    // 惯性滑，到头了拉过头再弹回，
    // 停在整行上。和 iPhone 上手指拖动是同一套（ScrollVeil、Scroll.swift 两边共用），分三种（scrollTarget，照 SwiftTerm 的 scrollWheel 分）：
    // 会话开着鼠标上报时（Claude Code 的全屏界面）发滚轮，备用屏幕、没开鼠标上报（less、man）发方向键——这两种是程序自己翻页：WheelPacer
    // 定什么时候发几格（Claude Code 隔得近的滚轮会加速），SwiftTerm 每画好一帧 TapLayer 交过来，ScreenWatch 认出整块挪了几行，图拼进
    // ScrollVeil 盖在会挪的那几行上，ScrollFollow 定它每一帧摆在哪；别的时候是 SwiftTerm 自己的回滚：它只会一行一行地翻，就让它翻到要的
    // 那几行画出来拼进 ScrollVeil（LocalFill），停下时翻到停的那一行、撤掉盖着的。手指的几个阶段、什么时候算松手见 TrackpadSwipe。
    // 指针在屏幕上自己滚的一块上时（panel：普通屏幕上的 /btw、评审的窗口、Codex 翻着看的几屏）滑的是它，不是回滚：替手指发它认的方向键、
    // 滚轮，别的和程序自己翻页的一样。鼠标的滚轮照 SwiftTerm 的（一格几行）；在那几块上也替它发（notch）

    enum ScrollTarget { case native, wheel, arrows }

    /// 手指每秒走不到这么多行、按着不动这么久（秒）算停住了（那头退到手指最近的那一行）
    static let holdSpeed = 0.5
    static let holdAfter = 0.12
    /// 松手以后盖到什么时候：那头这么久（秒，或者 6 个来回）没照着发的翻就不等了，一共最多 settleCap 秒（往回退得多、来回长时
    /// 一直在翻就接着等；那头一直在动——停在最下面时一直有新的输出——也不一直盖着）
    static let settleMax = 1.5
    static let settleCap = 4.0

    /// 能往会话里发滚轮、方向键（在运行、不是只看的：RemoteTerminal.canPaste）；不能的照本地的回滚翻
    var canSend: () -> Bool = { false }
    /// 会话里是哪个工具（RemoteSession.tool）：认屏幕上自己滚的一块用
    var tool = ""
    /// 鼠标的滚轮在评审的窗口上攒着的几行（往回看是正），正隔开着发（payOwed）
    private var owed = 0
    private var paying = false
    /// 鼠标的滚轮上一次替那几块发时终端多大、什么时候（notch）
    private var notched: (cols: Int, rows: Int, at: CFTimeInterval)?
    /// 这一次滑动（开始拖到停稳，含惯性）
    private var roll: Roll?
    /// 手指这一次拖的是普通屏幕上自己滚的一块：它中途停了（会话照这边改排了、那一块关了）的话，剩下的那一段只接着认那一块，不改去翻回滚
    /// （画面照新的大小画好以前认不出来，翻上去了的更认不出来）
    private var onPanel = false
    /// 上一次认出来的会挪的那一块（屏幕上的行）、那时终端多大、滑的是哪一块（nil 是整个屏幕）、一格翻几行：下一次一开始就能盖上，
    /// 不用等头一帧传回来
    private var known: (region: Range<Int>, cols: Int, rows: Int, panel: ScreenPanel?, step: Int)?
    /// 上一次估出来的来回要多久、程序是不是照着翻（同一个会话里差不多）
    private var rttSeen = 0.15
    private var leadSeen = false
    /// 一次发几格滚轮时攒在一起一次写出去：SwiftTerm 一格写一次，分开写的几格到了 Claude Code 那里可能算成隔得很近的几下，加速
    private var gathered: [UInt8]?
    /// 正在发这一次滑动自己的滚轮、方向键；SwiftTerm 正在替程序发（回答查询、报鼠标）：都不是这边的人在打字（sentOut）
    private var pushing = false
    private var engineSending = false

    /// 自己的图层：SwiftTerm 画好的每一帧拿得到（TapLayer）。和 SwiftTerm 在 Big Sur 以后设的一样用 8 位的格式（只重画变了的那一块，
    /// 交出来的还是整帧）
    override func makeBackingLayer() -> CALayer {
        let l = TapLayer()
        l.contentsFormat = .RGBA8Uint
        return l
    }

    /// 自己给的图层 AppKit 默认不重画（.never）：照视图平常的来
    override var layerContentsRedrawPolicy: NSView.LayerContentsRedrawPolicy {
        get { .duringViewResize }
        set {}
    }

    /// 自己给的图层 AppKit 不管画多细：跟着窗口所在的屏幕
    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        layer?.contentsScale = window?.backingScaleFactor ?? 2
    }

    /// 拦在 SwiftTerm 前面的本地事件监听（它的 scrollWheel 不让重写）：落在这个终端上的滚动先给 trackpadScroll，它不要的照常往下传。
    /// 和 AppKit 一样，一次手势的事件都归开始时手指在的那个视图：新的一下（手指刚放上、开始拖，鼠标的滚轮）照落在哪，在这个终端上开始的
    /// 那一次接着收（手指挪出了终端也收，含惯性），在别处开始的划到这里也不抢
    private var scrollMonitor: Any?
    private var gestureHere = false

    private func watchScroll() {
        if let scrollMonitor { NSEvent.removeMonitor(scrollMonitor) }
        gestureHere = false
        scrollMonitor = window == nil ? nil : NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] e in
            guard let self, e.window === self.window else { return e }
            if !e.phase.isDisjoint(with: [.mayBegin, .began]) || e.phase.isEmpty && e.momentumPhase.isEmpty {
                let hit = window?.contentView?.hitTest(e.locationInWindow)
                gestureHere = hit.map { $0 === self || $0.isDescendant(of: self) } ?? false
            }
            guard gestureHere else { return e }
            return trackpadScroll(e) ? nil : e
        }
    }

    /// 一个滚动事件（本地的事件监听交过来的；调试版的 ScrollCheck 直接调）。true 是这边处理了，false 照常交给 SwiftTerm
    @discardableResult
    func trackpadScroll(_ event: NSEvent) -> Bool {
        // 鼠标的滚轮（一格一格的，不带手势的阶段）：照 SwiftTerm 的，在屏幕上自己滚的一块上时替它发；正跟着手指走的先停下
        guard event.hasPreciseScrollingDeltas, !event.phase.isEmpty || !event.momentumPhase.isEmpty else {
            endRoll()
            return notch(event)
        }
        guard let step = Self.step(event) else { return true }
        let now = CACurrentMediaTime()
        var current = roll
        if current == nil {
            // 开始拖、拖着时才起头。抬起、惯性、按住是上一次的（它停了：程序换了、终端改了大小、打了字）剩下的：不跟，也不交给 SwiftTerm
            // （不然一下子翻好几行、给程序发一串滚轮）；左右滑的不管（SwiftTerm 也不管）
            switch step {
            case .begin: onPanel = false
            case .move: break
            default: return true
            }
            guard abs(event.scrollingDeltaY) > abs(event.scrollingDeltaX) else { return true }
            current = startRoll(event)
            if current == nil { return onPanel }
        }
        guard let r = current else { return true }
        r.mods = event.modifierFlags
        r.point = topLeftPoint(event)
        switch r.swipe.apply(step, cell: Double(r.cell.height), now: now) {
        case .settle: settle(r, now: now)
        case .hold: r.speed = 0
        case .resume: r.pacer.resume()
        case .none: break
        }
        return true
    }

    /// 鼠标的滚轮在屏幕上自己滚的一块上（普通屏幕上的 /btw、评审的窗口）：替它发，翻几行和 SwiftTerm 翻回滚的一样多。false：不是那几块，
    /// 照 SwiftTerm 的（会话开着鼠标上报的它自己发滚轮）
    private func notch(_ e: NSEvent) -> Bool {
        let point = topLeftPoint(e), up = e.scrollingDeltaY > 0, lines = max(1, Int(abs(e.scrollingDeltaY).rounded()))
        guard e.scrollingDeltaY != 0 else { return false }
        let t = getTerminal(), now = CACurrentMediaTime()
        guard let p = nativePanel(at: point) else {
            // 上一下让会话照这边改排了，照新的大小画好以前认不出来（最多等 1 秒）：先不改去翻回滚（触控板的是 onPanel）
            return notched.map { ($0.cols != t.cols || $0.rows != t.rows) && now - $0.at < 1 } ?? false
        }
        notched = (t.cols, t.rows, now)
        if p.means == .strides {
            owed += up ? lines : -lines
            if !paying { payOwed(at: point) }
            return true
        }
        // 一下方向键翻几行：拖过它的照那时学出来的，没拖过的当 Claude Code 的 /btw 是 3 行，别的 1 行
        let step = known.flatMap { p.same(as: $0.panel) ? $0.step : nil } ?? (p.means == .shifted ? 3 : 1)
        let n = p.burst(max(1, lines / step))
        push(up ? n : -n, p.means, in: p, at: point, mods: [])
        return true
    }

    /// 普通屏幕上指针在这儿时，滚轮翻的是屏幕上自己滚的哪一块
    private func nativePanel(at point: CGPoint) -> ScreenPanel? {
        guard scrollTarget() == .native, let at = spot(point, in: nil) else { return nil }
        return panel(screenRows(), target: .native, at: (at.row, at.col))
    }

    /// 评审的窗口（strides）：几下一起读到的一下都不算，滚轮攒着的几行（owed）隔 WheelPacer.gap 秒发一下，发完为止
    private func payOwed(at point: CGPoint) {
        paying = owed != 0
        guard paying, let p = nativePanel(at: point), p.means == .strides else {
            owed = 0
            paying = false
            return
        }
        let most = p.burst(ScreenPanel.stride), n = max(-most, min(most, owed))
        owed -= n
        push(n, p.means, in: p, at: point, mods: [])
        DispatchQueue.main.asyncAfter(deadline: .now() + WheelPacer.gap) { [weak self] in self?.payOwed(at: point) }
    }

    /// 滚动事件的阶段换成 TrackpadSwipe 的一步（手指的、惯性的；手指搁着没动的不算）
    private static func step(_ e: NSEvent) -> TrackpadSwipe.Step? {
        let d = Double(e.scrollingDeltaY)
        let m = e.momentumPhase
        if !m.isEmpty {
            if m.contains(.began) { return .glideBegin(d) }
            if m.contains(.changed) { return .glide(d) }
            if m.contains(.ended) || m.contains(.cancelled) { return .glideEnd }
            return nil
        }
        let p = e.phase
        if p.contains(.mayBegin) { return .touch }
        if p.contains(.began) { return .begin(d) }
        if p.contains(.changed) { return .move(d) }
        if p.contains(.ended) { return .lift(d) }
        if p.contains(.cancelled) { return .cancel }
        return nil
    }

    /// 事件在终端里的位置，从左上角算（点）；不是这个窗口的事件（调试版合成的）算在正中
    private func topLeftPoint(_ e: NSEvent) -> CGPoint {
        guard e.window != nil, e.window === window else { return CGPoint(x: bounds.midX, y: bounds.midY) }
        let p = convert(e.locationInWindow, from: nil)
        return CGPoint(x: p.x, y: bounds.height - p.y)
    }

    /// 现在上下滑是什么（照 SwiftTerm 的 scrollWheel 分）。shift：按着 Shift、程序没要 Shift 的鼠标（这一下不报给程序，SwiftTerm 的习惯）
    func scrollTarget(shift: Bool = false) -> ScrollTarget {
        let t = getTerminal()
        guard canSend() else { return .native }   // 只看的、没在运行的：发不了键
        if allowMouseReporting && !shift && t.mouseMode != .off { return .wheel }
        if t.isCurrentBufferAlternate && t.alternateScrollMode { return .arrows }
        return .native
    }

    /// 指针在这一格时滑的是屏幕上自己滚的哪一块（ScreenPanel；nil：不是，照 scrollTarget）。rows：屏幕上每一行的字。普通屏幕上停在
    /// 最新那一屏、没选着字时才认；备用屏幕上没开鼠标上报的本来就发方向键
    private func panel(_ rows: [String], target: ScrollTarget, at g: (row: Int, col: Int)) -> ScreenPanel? {
        let t = getTerminal(), mouse = target == .wheel
        guard canSend(), !rows.isEmpty,
              mouse || target == .native && !t.isCurrentBufferAlternate && !selectionActive && (!canScroll || scrollPosition >= 1) else { return nil }
        let bar = ScreenPanel.wantsBar(tool: tool, mouse: mouse, first: rows[0])
            ? ScreenPanel.Bar.find(rows: t.rows, cols: t.cols) { t.getCharacter(col: $1, row: $0) } : nil
        return ScreenPanel.find(tool: tool, rows: rows, cols: t.cols, mouse: mouse, bar: bar, row: g.row, col: g.col)
    }

    /// 开始拖的那一刻：照现在屏幕上的这一帧算起
    private func startRoll(_ event: NSEvent) -> Roll? {
        let shift = event.modifierFlags.contains(.shift) && !getTerminal().mouseShiftCapture
        let target = scrollTarget(shift: shift)
        let t = getTerminal()
        guard window != nil, let cell = exactCell(), let at = spot(topLeftPoint(event), in: nil) else { return nil }
        let grab = (row: at.row, col: at.col, cols: t.cols, rows: t.rows)
        let panel = panel(screenRows(), target: target, at: (at.row, at.col))
        if onPanel, target == .native, panel == nil { return nil }
        onPanel = target == .native && panel != nil
        let means = panel?.means ?? (target == .wheel ? .mouse : .keys)
        let before = known.flatMap { $0.cols == t.cols && $0.rows == t.rows && ($0.panel?.same(as: panel) ?? (panel == nil)) ? $0 : nil }
        let r = Roll(target: target, shift: shift, panel: panel, means: means, grab: grab, known: before?.region, cell: cell,
                     pacer: WheelPacer(means: means, panel: panel, screen: t.rows, rtt: rttSeen, leading: leadSeen, step: before?.step ?? 1),
                     drag: DragPace.shared.begin(now: CACurrentMediaTime()))
        if r.local { r.anchor = t.buffer.totalLinesTrimmed + t.buffer.yDisp }
        roll = r
        (layer as? TapLayer)?.onDraw = { [weak self] image in self?.drew(image) }
        // 现在屏幕上的这一帧：马上画一遍拿到图（本地的回滚、上一次认出过会挪的那一块的，这就盖上）
        needsDisplay = true
        displayIfNeeded()
        r.last = CACurrentMediaTime()
        r.movedAt = r.last
        absorb(r, now: r.last)
        let link = displayLink(target: self, selector: #selector(tick(_:)))
        DragPace.apply(r.drag.rate, to: link)
        link.add(to: .main, forMode: .common)
        r.link = link
        return r
    }

    /// 松手停下了（惯性也停了）：停在哪一行（程序自己翻页的由 WheelPacer 定，本地的回滚是手指最近的那一行），画面用弹簧过去
    private func settle(_ r: Roll, now: CFTimeInterval) {
        r.speed = 0
        r.stoppedAt = now
        if r.local {
            let b = localBounds(r)
            r.swipe.finger = Double(min(max(Int(r.swipe.finger.rounded()), b.lo), b.hi))
        } else {
            r.swipe.finger = Double(r.pacer.rest(target: r.swipe.finger))
            #if DEBUG
            r.rested = Int(r.swipe.finger)
            #endif
        }
        r.follow.jump(r.swipe.finger)
    }

    @objc private func tick(_ link: CADisplayLink) {
        guard let r = roll else {
            link.invalidate()
            return
        }
        let now = link.timestamp
        let gap = now - r.last
        // 主线程跟不上屏幕最高的那一档（漏帧漏得密，或者别的窗口里刚降了）：当场降到稳定的 60
        if DragPace.shared.frame(&r.drag, now: now, gap: gap, interval: link.targetTimestamp - link.timestamp) { DragPace.apply(.steady, to: link) }
        let dt = min(max(gap, 0), 0.05)
        r.last = now
        // 程序不翻了（关了鼠标上报、离开了备用屏幕）、换了一种、终端换了大小：到此为止，露出底下 SwiftTerm 画的
        let t = getTerminal()
        guard window != nil, scrollTarget(shift: r.shift) == r.target, t.cols == r.cols, t.rows == r.rows else {
            endRoll()
            return
        }
        if r.swipe.tick(now: now) == .settle { settle(r, now: now) }
        absorb(r, now: now)
        // 滑的那一块没了、换了地方（关了、里面来了新的字长高了）：到此为止，手指还在拖的照新的画面重新认（只认那一块：onPanel）
        if r.watch?.gone(now: now) == true {
            endRoll()
            return
        }
        if !r.swipe.released, dt > 0 {
            // 手指（惯性）的速度：照这一帧走了多少平滑一下
            let inst = (r.swipe.finger - r.seen) / dt
            r.speed += (inst - r.speed) * (1 - exp(-dt / 0.05))
            if abs(r.speed) >= Self.holdSpeed { r.movedAt = now }
        }
        r.seen = r.swipe.finger
        if !r.swipe.released { r.follow.follow(r.swipe.finger) }
        if r.local {
            let b = localBounds(r)
            r.follow.bound(lo: Double(b.lo), hi: Double(b.hi))
            r.follow.step(dt)
            fill(r, bounds: b)
            #if DEBUG
            r.stretch = max(r.stretch, r.follow.position - Double(b.hi), Double(b.lo) - r.follow.position)
            #endif
        } else {
            // 滑的那一块这一帧里不在：先不发（方向键会发到输入框里）
            let n = r.watch?.missing == true ? 0 : r.swipe.released ? r.pacer.toward(now: now)
                : r.pacer.due(target: r.swipe.finger, velocity: r.speed, now: now, hold: r.swipe.touching && now - r.movedAt > Self.holdAfter)
            if n != 0 { push(n, r.means, in: r.panel, at: r.point, mods: r.mods) }
            _ = r.pacer.expire(now: now)
            // 松手以后 goal 改了（到顶翻不动了、那头自己挪了）：照 goal 停（多要了的、加速翻过了头的由 toward 退回手指停下的那一行）
            if r.swipe.released, let g = r.pacer.goal, Double(g) != r.swipe.finger {
                r.swipe.finger = Double(g)
                r.follow.jump(r.swipe.finger)
            }
            // 还在路上的那几行：画面先照手指走过去（没到的空着，到了补上）
            r.follow.expect(r.pacer.expected(now: now))
            if let b = r.veil?.bounds { r.follow.bound(lo: b.lo, hi: b.hi) }
            r.follow.step(dt)
            #if DEBUG
            if let b = r.veil?.bounds { r.stretch = max(r.stretch, r.follow.position - b.hi, b.lo - r.follow.position) }
            #endif
        }
        r.veil?.show(r.follow.position, origin: .zero, width: CGFloat(r.cols) * r.cell.width)
        r.track(finger: r.swipe.finger)
        #if DEBUG
        if r.veil != nil { r.shown += 1 }
        #endif
        guard r.swipe.released else { return }
        let done = r.local ? r.follow.settled : r.pacer.arrived(now: now) && (r.veil == nil || r.follow.settled)
        let quiet = now - max(r.stoppedAt, r.pacer.answeredAt)
        if done || quiet > max(Self.settleMax, 6 * r.pacer.rtt) || now - r.stoppedAt > Self.settleCap { endRoll() }
    }

    /// 刚画好的一帧（TapLayer 交过来的；在 SwiftTerm 画的那一刻读每一行的字、本地的回滚翻到了哪，和图对得上）
    private func drew(_ image: CGImage?) {
        guard let r = roll else { return }
        let ms = (layer as? TapLayer)?.drawMs ?? 0
        r.drawn = (image, image == nil || r.local ? nil : looking(r), r.local ? localAt(r) : 0, ms)
        r.drag.drew(ms)
    }

    /// 屏幕现在的样子：每一行的字（滑的是只占一边的窗口：它那几列的）、滑的那一块还在不在
    private func looking(_ r: Roll) -> (rows: [String], panel: ScreenPanel?) {
        let all = screenRows(), p = r.panel == nil ? nil : panel(all, target: r.target, at: (r.grab.row, r.grab.col))
        return (p?.cols.map { screenRows($0) } ?? all, p)
    }

    /// 处理刚画好的那一帧：本地的回滚照翻到的那一行拼进去；程序自己翻页的认出挪了几行再拼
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
            if !r.local { look = looking(r) }
            #if DEBUG
            r.rendered += 1
            #endif
        }
        guard let image else { return }
        #if DEBUG
        r.frames += 1
        #endif
        let scale = layer?.contentsScale ?? 2
        if r.local {
            if let v = r.veil {
                v.land(image, scale: scale, region: 0..<r.rows, at: d.at)
            } else {
                cover(r, image, scale: scale, region: 0..<r.rows, at: d.at)
            }
            return
        }
        guard let look else { return }
        guard var w = r.watch else {
            let w = ScreenWatch(rows: look.rows, region: r.known, panel: r.panel)
            r.watch = w
            r.base = image
            if let region = w.region { cover(r, image, scale: scale, region: region) }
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
                v.land(image, scale: scale, region: s.region, at: r.pacer.confirmed)
            } else if !r.lost, let base = r.base {
                // 头一次认出会挪的那一块：上一帧、这一帧拼起来盖上，画面先摆在那头已经翻到的地方（屏幕上正是这一帧），再赶上手指；
                // 那头翻过了手指（多要的、加速多翻的）：手指从那头翻到的地方算起，画面不往回退
                cover(r, base, scale: scale, region: s.region, at: before)
                r.veil?.land(image, scale: scale, region: s.region, at: r.pacer.confirmed)
                if let b = r.veil?.bounds { r.follow.bound(lo: b.lo, hi: b.hi) }
                if !r.swipe.released {
                    let ahead = r.pacer.ahead(of: r.swipe.finger)
                    r.swipe.finger += ahead
                    r.seen += ahead
                    r.follow.follow(r.swipe.finger)
                }
                r.follow.hold(Double(r.pacer.confirmed))
            }
            r.base = image
        case .same:
            // 原地冒出来、不跟着挪的那几行（ScreenWatch 去掉了）露出底下 SwiftTerm 画的
            if let v = r.veil { v.land(image, scale: scale, region: w.region ?? v.region, at: r.pacer.confirmed) }
            r.base = image
        case .unsure:
            break
        case .lost:
            // 整屏换了：不盖了，这一次滑动照旧发滚轮、方向键（挪了几行看不出来：发了的都当翻到了）
            r.lost = true
            r.base = nil
            r.pacer.lost()
            uncover(r)
        }
    }

    /// 盖上：从这一帧起拼（只占一边的窗口只盖它那几列）。ScrollVeil 照「第几行 × 行高」从上往下摆（和 iOS 一样）：放进一层翻转了坐标的
    /// 图层里，叠在终端上
    private func cover(_ r: Roll, _ image: CGImage, scale: CGFloat, region: Range<Int>, at: Int = 0) {
        guard let host = layer else { return }
        let span = r.panel?.cols.map { CGFloat($0.lowerBound) * r.cell.width..<CGFloat($0.upperBound) * r.cell.width }
        let v = ScrollVeil(cell: r.cell.height, keep: ScrollTape.keep(rows: r.rows), background: nativeBackgroundColor.cgColor, span: span)
        v.land(image, scale: scale, region: region, at: at)
        let holder = CALayer()
        holder.isGeometryFlipped = true
        holder.masksToBounds = true
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        holder.frame = bounds
        holder.addSublayer(v.layer)
        host.addSublayer(holder)
        CATransaction.commit()
        r.veil = v
        r.holder = holder
        if !r.local, let b = v.bounds { r.follow.bound(lo: b.lo, hi: b.hi) }
        v.show(r.follow.position, origin: .zero, width: CGFloat(r.cols) * r.cell.width)
    }

    private func uncover(_ r: Roll) {
        guard let holder = r.holder else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        holder.removeFromSuperlayer()
        CATransaction.commit()
        r.veil = nil
        r.holder = nil
    }

    /// 这一次滑动到此为止（停稳了、程序不翻了、视图不在了、点了、打了字、改了大小）：撤掉盖着的，记下认出来的那一块、估出来的来回。
    /// 本地的回滚先翻到看着的那一行（停稳了的就是停的那一行，和盖着的那一层一模一样：同一次提交，看不出换过）；keep 的不动
    /// （打字时 SwiftTerm 已经滚到最下面，改了大小的要重新排）
    private func endRoll(keep: Bool = false) {
        guard let r = roll else { return }
        roll = nil
        r.link?.invalidate()   // displayLink 留着 self：停的时候一定放掉
        r.link = nil
        (layer as? TapLayer)?.onDraw = nil
        if r.local, !keep, window != nil {
            let b = localBounds(r)
            let p = min(max(Int((r.swipe.released ? r.swipe.finger : r.follow.position).rounded()), b.lo), b.hi)
            let row = r.anchor - getTerminal().buffer.totalLinesTrimmed - p
            if row != getTerminal().buffer.yDisp { scrollTo(row: row) }
            displayIfNeeded()
        }
        uncover(r)
        if !r.local {
            if let region = r.watch?.region { known = (region, r.cols, r.rows, r.panel, r.pacer.step) }
            rttSeen = r.pacer.rtt
            leadSeen = r.pacer.leading
        }
        DragPace.shared.end(r.drag, behind: r.behind, rttMs: r.local ? nil : r.pacer.rtt * 1000)
        #if DEBUG
        let moved = r.local ? localAt(r) : r.pacer.confirmed
        rolled = "\(moved) frames \(r.frames) rendered \(r.rendered) veil \(r.shown) draws \(r.drawsAsked) " + r.metrics
        #endif
    }

    /// 往会话里发了字节（TerminalSurface.typed）：是这边的人打字、粘贴时（不是这一次滑动自己发的滚轮、方向键，不是 SwiftTerm 替程序
    /// 回答的查询、报的鼠标），这一次滑动到此为止：SwiftTerm 打字时滚到最下面，程序也照按键重画
    func sentOut() {
        guard roll != nil, !pushing, !engineSending else { return }
        endRoll(keep: true)
    }

    /// 发 n 格（往回看是正）：滚轮在手指那一格（带着按着的 ⌥、⌃，和 SwiftTerm 的一样；滑出了那一块的还报在它里面），方向键照程序要的写法；
    /// 一次写出去
    private func push(_ n: Int, _ means: ScreenPanel.Means, in panel: ScreenPanel?, at point: CGPoint, mods: NSEvent.ModifierFlags) {
        pushing = true
        defer { pushing = false }
        if means == .mouse {
            sendWheel(n, at: point, in: panel, mods: mods)
        } else {
            send(data: ScreenPanel.bytes(n, means, app: getTerminal().applicationCursor)[...])
        }
    }

    /// 从左上角算的这一点在屏幕上的哪一格、离左上角多少点。panel：滑的是这一块，手指滑出了它的收回到它里面（Claude Code 按位置认滚的是哪一块）
    private func spot(_ point: CGPoint, in panel: ScreenPanel?) -> (row: Int, col: Int, x: CGFloat, y: CGFloat)? {
        guard let cell = exactCell() else { return nil }
        let t = getTerminal()
        let x = max(0, min(point.x, CGFloat(t.cols) * cell.width - 1))
        let y = max(0, min(point.y, CGFloat(t.rows) * cell.height - 1))
        let col = min(t.cols - 1, Int(x / cell.width)), row = min(t.rows - 1, Int(y / cell.height))
        guard let c = panel?.inside(row: row, col: col), c.row != row || c.col != col else { return (row, col, x, y) }
        return (c.row, c.col, (CGFloat(c.col) + 0.5) * cell.width, (CGFloat(c.row) + 0.5) * cell.height)
    }

    /// n 格滚轮（往上是正）：手指在哪一格。point 从左上角算
    private func sendWheel(_ n: Int, at point: CGPoint, in panel: ScreenPanel?, mods: NSEvent.ModifierFlags) {
        guard n != 0, let at = spot(point, in: panel) else { return }
        let t = getTerminal()
        let flags = t.encodeButton(button: n > 0 ? 4 : 5, release: false, shift: mods.contains(.shift), meta: mods.contains(.option),
                                   control: mods.contains(.control))
        gathered = []
        for _ in 0..<abs(n) {
            t.sendEvent(buttonFlags: flags, x: at.col, y: at.row, pixelX: Int(at.x), pixelY: Int(at.y))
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

    // 本地的回滚（SwiftTerm 自己的）：P 是往回翻了几行，开始那一刻是 0（anchor：那时屏幕最上面那一行在缓冲区里是第几行，算上挤掉的；
    // 缓冲区满了以后来了新的输出、挤掉最早的一行时 SwiftTerm 把 yDisp 减一，加起来不变）

    /// 本地的回滚现在翻到了第几行
    private func localAt(_ r: Roll) -> Int {
        let b = getTerminal().buffer
        return r.anchor - (b.totalLinesTrimmed + b.yDisp)
    }

    /// 本地的回滚能翻到哪：lo 是最新那一屏（最下面），hi 是最早那一屏
    private func localBounds(_ r: Roll) -> (lo: Int, hi: Int) {
        let t = getTerminal()
        let top = r.anchor - t.buffer.totalLinesTrimmed
        return (top - max(0, lineCount() - t.rows), top)
    }

    /// 缓冲区里一共几行（SwiftTerm 没开放：照 bufferLine 找到头）
    private func lineCount() -> Int {
        let t = getTerminal()
        guard t.bufferLine(atRow: 0) != nil else { return 0 }
        var have = 0, none = 1
        while t.bufferLine(atRow: none) != nil {
            have = none
            none *= 2
        }
        while none - have > 1 {
            let m = (have + none) / 2
            if t.bufferLine(atRow: m) != nil { have = m } else { none = m }
        }
        return have + 1
    }

    /// 本地的回滚：盖着的那一层摆到现在的位置还缺的几行，让 SwiftTerm 翻过去画出来（LocalFill；一帧里最多画两次）。拼好的那一段从
    /// ScrollVeil 能摆到哪倒推（整屏都在挪：屏幕上的第 r 行露出的是第 r - 位置 行）
    private func fill(_ r: Roll, bounds b: (lo: Int, hi: Int)) {
        let heading = r.swipe.released ? 0 : r.speed > Self.holdSpeed ? 1 : r.speed < -Self.holdSpeed ? -1 : 0
        for _ in 0..<2 {
            let covered = r.veil?.bounds.map { Int((-$0.hi).rounded())..<(r.rows - Int($0.lo.rounded())) }
            guard let at = LocalFill.next(position: r.follow.position, heading: heading, covered: covered, lo: b.lo, hi: b.hi, rows: r.rows)
            else { return }
            let row = r.anchor - getTerminal().buffer.totalLinesTrimmed - at
            if row != getTerminal().buffer.yDisp { scrollTo(row: row) }
            needsDisplay = true
            displayIfNeeded()
            absorb(r, now: CACurrentMediaTime())
            #if DEBUG
            r.drawsAsked += 1
            #endif
        }
    }

    /// 一格多大（点）：和 SwiftTerm 画的一样（行从上往下在「行号 × 行高」点上）。它给的最合适的大小里带着右边滚动条的宽（显示着的话）
    private func exactCell() -> CGSize? {
        let t = getTerminal(), f = getOptimalFrameSize()
        let bar = subviews.lazy.compactMap { $0 as? NSScroller }.first
        let reserved = bar.map { $0.isHidden ? 0 : NSScroller.scrollerWidth(for: .regular, scrollerStyle: $0.scrollerStyle) } ?? 0
        guard t.cols > 0, t.rows > 0, f.width - reserved > 0, f.height > 0 else { return nil }
        return CGSize(width: (f.width - reserved) / CGFloat(t.cols), height: f.height / CGFloat(t.rows))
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

    /// 照现在的样子画一张（和 SwiftTerm 画进图层的一样：同样的缩放，最上面一行在图的最上面）
    private func renderNow() -> CGImage? {
        let s = layer?.contentsScale ?? 2
        let w = Int((bounds.width * s).rounded(.up)), h = Int((bounds.height * s).rounded(.up))
        let info = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        guard w > 0, h > 0, let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                                               space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info) else { return nil }
        ctx.scaleBy(x: s, y: s)
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
        draw(bounds)
        NSGraphicsContext.restoreGraphicsState()
        return ctx.makeImage()
    }

    #if DEBUG
    /// 上一次滑动的结果（ScrollCheck 用）：那头翻了几行（本地的回滚：停在第几行）、处理了几帧、其中自己画的几帧、盖着的那一层摆了几次、
    /// 本地的回滚让 SwiftTerm 翻过去画了几次，后面是 Roll.metrics
    private(set) var rolled: String?
    /// 正在跟着手指走
    var rolling: Bool { roll != nil }
    /// 盖着的那一层现在摆在哪（行）：截图挑一个停在两行之间的时候
    var rollPosition: Double? { roll?.veil == nil ? nil : roll?.follow.position }
    /// 屏幕上每一行的字、一行多高（点）
    var testRows: [String] { screenRows() }
    var testCell: CGFloat { exactCell()?.height ?? 0 }
    /// 本地的回滚：屏幕最上面那一行在缓冲区里是第几行，翻到最新时是第几行
    var testScroll: (top: Int, bottom: Int) {
        let t = getTerminal()
        return (t.buffer.yDisp, max(0, lineCount() - t.rows))
    }
    #endif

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

/// 触控板上下滑的一次：开始拖到停稳（含惯性）。行数往回看是正，开始时屏幕上的那一帧算 0
private final class Roll {
    let target: SizedTerminalView.ScrollTarget
    /// 开始时按着 Shift、程序没要 Shift 的鼠标（不报给程序）
    let shift: Bool
    /// 滑的是屏幕上自己滚的哪一块（nil 是整个屏幕）；拿什么滚；开始时指针在哪一格、那时终端多大
    let panel: ScreenPanel?
    let means: ScreenPanel.Means
    let grab: (row: Int, col: Int, cols: Int, rows: Int)
    /// 上一次滑它时认出来的会挪的那几行：一开始就盖上
    let known: Range<Int>?
    var cols: Int { grab.cols }
    var rows: Int { grab.rows }
    /// 本地的回滚（SwiftTerm 自己的）；不是的是程序自己翻页
    var local: Bool { target == .native && panel == nil }
    /// 一格多大（点）
    let cell: CGSize
    var pacer: WheelPacer
    var follow = ScrollFollow()
    var swipe = TrackpadSwipe()
    /// 认过的上一帧（程序自己翻页的）
    var watch: ScreenWatch?
    /// 盖着的那一层、放它的那一层（翻转了坐标）：程序自己翻页的认出会挪的那一块以后才有，整屏换了（lost）就不盖了
    var veil: ScrollVeil?
    var holder: CALayer?
    var lost = false
    /// 认过的上一帧的图：还没盖上时，认出会挪的那一块以后它是拼出来的那一条的头一截
    var base: CGImage?
    /// 手指（惯性）每秒走几行；上一帧时手指在哪；最近一次在动、停下是什么时候
    var speed = 0.0
    var seen = 0.0
    var movedAt: CFTimeInterval = 0
    var stoppedAt: CFTimeInterval = 0
    /// 滚轮报在哪（手指在哪：从左上角算的点）、按着哪几个键
    var point = CGPoint.zero
    var mods: NSEvent.ModifierFlags = []
    var last: CFTimeInterval = 0
    /// 本地的回滚：开始时屏幕最上面那一行在缓冲区里是第几行（算上挤掉的）
    var anchor = 0
    /// SwiftTerm 刚画好的一帧（下一次 tick 里处理）：图（拿不到是 nil）、那时屏幕的样子（looking；本地的回滚不看）、本地的回滚翻到了哪、
    /// 画它花了几毫秒
    var drawn: (image: CGImage?, look: (rows: [String], panel: ScreenPanel?)?, at: Int, ms: Double)?
    var link: CADisplayLink?
    /// 这一次滑动走了几帧、卡了几次，SwiftTerm 画一帧、处理一帧最长各几毫秒（DragPace 照它换档，滑完交给 DragPace.end）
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
    var drawsAsked = 0
    var stretch = 0.0
    var rested: Int?
    #endif

    init(target: SizedTerminalView.ScrollTarget, shift: Bool, panel: ScreenPanel?, means: ScreenPanel.Means,
         grab: (row: Int, col: Int, cols: Int, rows: Int), known: Range<Int>?, cell: CGSize, pacer: WheelPacer, drag: FramePacer.Drag) {
        self.target = target
        self.shift = shift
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
        guard veil != nil, !swipe.released else { return }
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

/// 终端视图的图层（makeBackingLayer）：SwiftTerm 画完一帧时把画好的那一张交给 onDraw（只在上下滑时接上，见 ScrollVeil）。拿不到图
/// （图层给的不是位图）交 nil
private final class TapLayer: CALayer {
    var onDraw: ((CGImage?) -> Void)?
    /// 刚才 SwiftTerm 画那一帧花了几毫秒（上下滑时的统计、FramePacer）
    private(set) var drawMs = 0.0

    override func draw(in ctx: CGContext) {
        let began = CACurrentMediaTime()
        super.draw(in: ctx)
        drawMs = (CACurrentMediaTime() - began) * 1000
        if let onDraw { onDraw(ctx.makeImage()) }
    }
}

/// SwiftTerm 的回调。它的协议不带隔离、回调都在主线程上（喂数据、按键都在主线程），所以单独一个不带隔离的类，进来就回到主线程的身份。
private final class TerminalBridge: TerminalViewDelegate {
    weak var surface: TerminalSurface?

    func send(source: TerminalView, data: ArraySlice<UInt8>) {
        let d = Data(data)
        MainActor.assumeIsolated { surface?.typed(d) }
    }

    // 会话里的程序设的终端标题不显示：终端上面那一行写的是会话的内容简介（AppModel.remotePlace，三种工具一样）
    func setTerminalTitle(source: TerminalView, title: String) {}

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
