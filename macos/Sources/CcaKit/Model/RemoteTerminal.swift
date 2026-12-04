import Foundation
import Observation

/// 界面里开着的一个终端（PROTOCOL 9.3）：接在一个会话上的 `cca remote attach`，跑在 App 开的伪终端上。
/// 这里只管进程和字节的进出；怎么画是界面那一层的事（它把 `sink` 接上，按键经 `write` 送回来）。
/// 终端里的内容只在内存里：还没有视图接上来时最多攒几兆，多的丢掉最早的。
@MainActor @Observable
final class RemoteTerminal: Identifiable {
    enum Status: Equatable {
        /// 还没起：等界面量好终端的大小
        case waiting
        case running
        /// 进程退出了（退出码见 PROTOCOL 9.3）
        case ended(Int32)
        /// 没起来
        case failed(String)
    }

    /// 怎么起进程：AppModel 给（`CcaClient.startTerminal`），测试里换成假的
    typealias Starter = @MainActor (_ arguments: [String], _ cols: Int, _ rows: Int,
                                    _ onEvent: @escaping @Sendable (PtyEvent) -> Void) throws -> TerminalHandle

    nonisolated let id = UUID()
    let session: RemoteSession
    /// 只看不操作（`-r`）：用户选的，或者那台机器只让看
    let readOnly: Bool
    /// 起它的 cca 认得「照这个终端排」（接入时的 `hello.remote_fill`；之后 cca 换了版本，跑着的接入端还是原来那一个）
    let fills: Bool
    /// 起它的 cca 认得 App 贴来的图片（接入时的 `hello.remote_image`）
    let images: Bool
    private(set) var status: Status = .waiting
    /// 会话里的程序给终端设的标题
    var title = ""
    /// 是这边要断开的（点了「断开」、关了窗口、退出 App），不是会话自己结束、连接自己断的
    private(set) var closedByUser = false
    /// 界面那一层放它画终端的东西：终端开着就留着，换到别的页再回来画面还在
    @ObservationIgnored var surface: AnyObject?

    @ObservationIgnored private let starter: Starter
    @ObservationIgnored private var handle: TerminalHandle?
    @ObservationIgnored private var pending: [Data] = []
    @ObservationIgnored private var pendingBytes = 0
    /// 要会话照这个终端排（`fill`），和已经告诉接入端的
    @ObservationIgnored private var fillWanted = false
    @ObservationIgnored private var fillSent = false
    /// 进程退出（断开了、会话结束了）时告诉 AppModel：重新查一次会话列表。没起来的不算
    @ObservationIgnored var onEnd: (@MainActor (RemoteTerminal) -> Void)?
    /// 画这块终端的视图：接上来时先把攒着的交给它
    @ObservationIgnored var sink: ((Data) -> Void)? {
        didSet {
            guard let sink else { return }
            let held = pending
            pending = []
            pendingBytes = 0
            for d in held { sink(d) }
        }
    }

    static let pendingLimit = 4 * 1024 * 1024

    init(session: RemoteSession, readOnly: Bool, fills: Bool = false, images: Bool = false, starter: @escaping Starter) {
        self.session = session
        self.readOnly = readOnly
        self.fills = fills
        self.images = images
        self.starter = starter
    }

    /// `cca` 后面的参数
    var arguments: [String] { ["remote", "attach"] + (readOnly ? ["-r"] : []) + [session.id] }

    var isRunning: Bool { status == .running }
    /// 界面里的终端能不能右键粘贴（PROTOCOL 9.3）：在运行、不是只看的（只看的 cca 也会丢掉输入，这里干脆不发）
    var canPaste: Bool { isRunning && !readOnly }
    /// 能贴图片（⌘V、右键粘贴时剪贴板里是图片，拖进来的图片文件）：能粘贴、cca 认得、会话的宿主收图片（`can_image`：里面的程序认图片、
    /// 那台机器让这台 Mac 操作）
    var canPasteImage: Bool { canPaste && images && session.canImage }
    var hasEnded: Bool {
        switch status {
        case .ended, .failed: return true
        case .waiting, .running: return false
        }
    }

    /// 在这个终端里按 Ctrl+C 是关掉它（PROTOCOL 9.3「Ctrl+C」）：按键送不到会话里的程序时——还没起、结束了、没起来、只看的。
    /// 能操作、在运行的照常送给接入端（Claude Code 靠它清空输入、连按两次退出，Codex 靠它中断）；重新接上的那一阵接入端自己认，
    /// 退出码 70（`quitByCtrlC`）
    var ctrlCCloses: Bool { readOnly || status != .running }

    /// 能操作、在运行时这个终端里最后一次按 Ctrl+C 的时候（送给了接入端）
    @ObservationIgnored private var ctrlCAt: Date?

    /// 能操作、在运行时按了 Ctrl+C（照常送给接入端）：记下来，接入端随后退出码 70 时认得出是这一下（`quitByCtrlC`）
    func pressedCtrlC(at now: Date = Date()) {
        ctrlCAt = now
    }

    /// 接入端说按键送不到程序时按了 Ctrl+C 退出了（退出码 70）、这边刚在这个终端里按过 Ctrl+C：AppModel 照它关掉这个终端。
    /// 接入端在重连的那一阵最晚半分钟才看到按键（问服务器、连、握手是阻塞着做的），所以算一分钟；会话里的程序自己用 70 退出的不算（没按过）
    func quitByCtrlC(now: Date = Date()) -> Bool {
        guard status == .ended(70), let at = ctrlCAt else { return false }
        return now.timeIntervalSince(at) < RemoteTerminal.ctrlCWindow
    }

    nonisolated static let ctrlCWindow: TimeInterval = 60

    /// 界面量好终端的大小以后起进程（只起一次；之后大小变了走 `resize`）。
    func begin(cols: Int, rows: Int) {
        guard status == .waiting else { return }
        do {
            // 这个回调拿着 self 不放（不是 weak）：AppModel 把这个终端换掉、关掉以后进程还要一小会儿才退出，那时还得有人收它的退出、
            // 告诉 AppModel 再查一次列表。进程退出、读的线程结束，回调跟着放掉，不会一直留着
            handle = try starter(arguments, cols, rows) { [self] event in
                // 在读伪终端的线程上：等主线程处理完这一块再读下一块（终端画不过来时，那边自然被压住）
                if Thread.isMainThread {
                    MainActor.assumeIsolated { self.receive(event) }
                } else {
                    DispatchQueue.main.sync {
                        MainActor.assumeIsolated { self.receive(event) }
                    }
                }
            }
            status = .running
        } catch {
            status = .failed(String(describing: error))
        }
    }

    private func receive(_ event: PtyEvent) {
        switch event {
        case .output(let data):
            if let sink {
                sink(data)
            } else {
                pending.append(data)
                pendingBytes += data.count
                while pendingBytes > RemoteTerminal.pendingLimit, pending.count > 1 {
                    pendingBytes -= pending.removeFirst().count
                }
            }
            sendFill()   // 还没说成的（接入端那时还没开原始模式）：它有输出了再看
        case .exited(let code):
            handle = nil
            status = .ended(code)
            onEnd?(self)
        }
    }

    /// 按键、鼠标、终端对查询的回答：原样写给伪终端。
    func write(_ data: Data) {
        handle?.write(data)
    }

    func resize(cols: Int, rows: Int) {
        if status == .waiting {
            begin(cols: cols, rows: rows)
        } else {
            handle?.resize(cols: cols, rows: rows)
        }
    }

    /// 会话照这个终端的大小排（全屏显示着它，AppModel 定），不管别处画不画得下；false 照旧取各处都画得下的（PROTOCOL 9.3「全屏」）。
    /// 往伪终端里写一句 `ESC _ cca;fill=1 ESC \`（0 是不要），接入端认下、不送给会话。只在 cca 认得（`fills`）、能操作的终端上说；
    /// 接入端开了原始模式才写（之前是 bash、还在连，写进去的会回显在终端上），没开的等它有输出时再看
    func fill(_ on: Bool) {
        fillWanted = on && fills && !readOnly
        sendFill()
    }

    private func sendFill() {
        guard status == .running, fillWanted != fillSent, let handle, handle.inputIsRaw else { return }
        handle.write(Data((fillWanted ? "\u{1b}_cca;fill=1\u{1b}\\" : "\u{1b}_cca;fill=0\u{1b}\\").utf8))
        fillSent = fillWanted
    }

    /// 断开：接入端退出，会话在那边照常运行。
    func close() {
        guard !hasEnded else { return }
        closedByUser = true
        if status == .waiting {
            status = .ended(0)
            onEnd?(self)
        }
        handle?.close()
    }
}

extension RemoteTerminal {
    /// 贴图片时交给接入端的文件放在哪：临时目录下的 cca-paste/（接入端只认这个名字的目录里、自己的普通文件，读了就删）
    nonisolated static func pasteDirectory() -> URL {
        FileManager.default.temporaryDirectory.appendingPathComponent("cca-paste", isDirectory: true)
    }

    /// 最大多大（cca 的 `IMAGE_MAX`：10 MB）
    nonisolated static let imageMax = 10 * 1024 * 1024

    /// 图片的格式（照开头的几个字节认，和 cca 的 `image_kind` 一样）：PNG、JPEG、GIF、WebP，别的不认
    nonisolated static func imageKind(_ data: Data) -> String? {
        let b = [UInt8](data.prefix(12))
        if b.starts(with: [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) { return "png" }
        if b.starts(with: [0xff, 0xd8, 0xff]) { return "jpg" }
        if b.starts(with: Array("GIF87a".utf8)) || b.starts(with: Array("GIF89a".utf8)) { return "gif" }
        if b.count >= 12, b[0..<4].elementsEqual("RIFF".utf8), b[8..<12].elementsEqual("WEBP".utf8) { return "webp" }
        return nil
    }

    /// 贴一张图片（PNG、JPEG、GIF、WebP 的原样字节，PROTOCOL 9.3「贴图片」）：写进 `pasteDirectory()`（目录只有自己能进、文件只有自己能读），
    /// 往伪终端里写一句 `ESC _ cca;image=路径 ESC \`，接入端读了、删掉，发给会话的宿主，宿主存下来、把路径敲给里面的程序。
    /// 返回没贴成的原因（贴不了、格式不认、太大、写不了文件）；nil 是交出去了（宿主那头没贴上的，接入端在终端里弹一条说原因）
    func pasteImage(_ data: Data) -> String? {
        guard canPasteImage, let handle, handle.inputIsRaw else { return "这个终端现在贴不了图片" }
        guard let ext = RemoteTerminal.imageKind(data) else { return "只能贴 PNG、JPEG、GIF、WebP 的图片" }
        guard data.count <= RemoteTerminal.imageMax else { return "图片太大了（最大 10 MB）" }
        let fm = FileManager.default
        let dir = RemoteTerminal.pasteDirectory()
        do {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: dir.path)
        } catch {
            return "存不下这张图片"
        }
        // 接入端没来得及读的（它刚好退出了）：十分钟以前的删掉
        let stale = Date(timeIntervalSinceNow: -600)
        for f in (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.contentModificationDateKey])) ?? [] {
            if let at = (try? f.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate, at < stale {
                try? fm.removeItem(at: f)
            }
        }
        let file = dir.appendingPathComponent(UUID().uuidString + "." + ext)
        guard fm.createFile(atPath: file.path, contents: data, attributes: [.posixPermissions: 0o600]) else { return "存不下这张图片" }
        handle.write(Data("\u{1b}_cca;image=\(file.path)\u{1b}\\".utf8))
        return nil
    }
}
