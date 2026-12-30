// 接入一个会话：一条连接从开场白、握手到收发（Link），断了照辅助程序的办法重新接上（Attachment）。
// 常量和 cli/src/cmd/remote/attach.rs、server/web/core.js 的同名常量一样。
import Foundation

/// 一处接入：一条 TCP 连接进数据端口（局域网直连的是直接连到宿主，Lan.swift）。事件在 queue 上出来。关掉的原因是一个词：
/// detached（自己断开的）、ended（会话结束了）、lost（连接断了）、unreachable（连不上数据端口）、refused（宿主不认这个配对）、
/// version、auth（对面证明不了它有密钥：什么都没发给它）、nohost（那台机器这会儿没连着服务器）、busy、ticket、error；
/// 进启动器的（远程启动，Launch.swift；远程管理，Manage.swift）收到回话以后是 launched、managed
final class Link: @unchecked Sendable {
    struct Events {
        /// 握完手了：把这条连接交出去，这一下起就能送东西（RemoteClient.link 要晚一点才返回它：局域网直连是握完手才返回的）
        var open: (_ link: Link) -> Void = { _ in }
        var output: (Bytes) -> Void = { _ in }
        /// 会话现在的大小（列数、行数）
        var size: (Int, Int) -> Void = { _, _ in }
        /// 回放的一段（Frame.past：写的时候会话多大，范围外的是 nil；这一段输出）
        var past: ((cols: Int, rows: Int)?, Bytes) -> Void = { _, _ in }
        var exit: (Int32) -> Void = { _ in }
        var note: (Note) -> Void = { _ in }
        /// 宿主说的会话的内容简介（TOPIC 帧的内容，还没整理）
        var topic: (Bytes) -> Void = { _ in }
        /// 启动器的回话（LAUNCHED 帧的内容；只在进启动器的连接上）
        var launched: (Bytes) -> Void = { _ in }
        /// 启动器的回话（MANAGED 帧的内容；只在进启动器的连接上）
        var managed: (Bytes) -> Void = { _ in }
        /// 宿主说图片贴上了没有（PASTED 的那个字节，ImagePaste.reply）
        var pasted: (UInt8) -> Void = { _ in }
        /// 宿主说别名改好了（RENAMED 的内容：现在的别名）
        var renamed: (Bytes) -> Void = { _ in }
        /// 并行评审等着定交不交的意见（REVIEW 的内容，还没解：空的是没有了）
        var review: (Bytes) -> Void = { _ in }
        /// 定交不交的回话（REVIEWED 的那个字节，ReviewDecision.reply）
        var reviewed: (UInt8) -> Void = { _ in }
        var close: (String) -> Void = { _ in }
    }

    private enum Phase { case line, reply, open }

    /// 经服务器中转（票据：先说开场白那一行，服务器回了 OK 再握手），还是直接连宿主（局域网直连：没有开场白，连上就握手）
    enum Route {
        case relay(tid: String, tkey: Bytes)
        case direct
    }

    /// 数据端口的一个地址：服务器自己的（端口是票据里说的），或者一个入口（它只有一个端口，接口和数据都走它）。
    /// url：记先后时叫它什么（Route.swift；直接连宿主的不记，空着）
    struct Target: Equatable, Sendable {
        let host: String
        let port: UInt16
        var url = ""
    }

    /// 后面还有别的地址时，一个地址最多连这么久（秒）就换下一个；换地址再试最多到这时候（票据 30 秒内有效，后面还有握手）。
    /// 和 cca 的 dial_one、DIAL_BUDGET 一样
    static let dialWait = 6.0
    static let dialBudget = 12.0

    private let queue: DispatchQueue
    /// 服务器有别的地址（入口）时照这个先后一个个试：连不上的、对面不是中转的（入口说它连不上服务器）换下一个——票据这时还没用掉；
    /// 中转回了话（不让进、宿主不在）、等不到回话的就是结果
    private let targets: [Target]
    private let route: Route
    /// 正在试第几个地址、从什么时候开始连的（单调时钟）、连不上的那几个
    private var at = 0
    private var began = 0.0
    private var missed = [String]()
    /// 现在这个地址连上了（开场白发出去了）
    private var ready = false
    /// 现在这个地址连了多久：到 dialWait 还没连上就换下一个
    private var knock: DispatchSourceTimer?
    /// 走哪个地址有结果了：告诉记先后的那一份（good：通了的那个；failed：连不上的那几个）。只说一次
    private var routed: ((_ good: String?, _ failed: [String]) -> Void)?
    private var stream: TCPStream
    private let channel: Channel
    private var line: String
    private var expect: String
    private var events: Events
    private var phase = Phase.line
    private var buf = Bytes()
    private var plain = Bytes()
    private var done = false
    private var cols: Int
    private var rows: Int
    /// 要会话照这块屏幕排（全屏：RESIZE 带上 `Frame.fill`）；还没接上时说的，HELLO 以后接着说
    private var fill = false
    private let readOnly: Bool
    /// 握手以后的头一帧：nil 是 HELLO（接入会话）；进启动器时是 LAUNCH（Launch.swift：不发 HELLO、不用心跳，等它回话）
    private let first: Bytes?
    private var timer: DispatchSourceTimer?
    private var beat: DispatchSourceTimer?
    /// 最后一次听到对面（秒，单调时钟）
    private(set) var heard = monotonic()
    /// 心跳上一次轮到的时候（单调时钟）：隔了好久才轮到的那一下是 App 挂起过
    private var beatAt = 0.0
    /// 直接连着宿主（局域网直连），不经服务器中转
    let direct: Bool

    convenience init(host: String, port: UInt16, route: Route, channel: Channel, cols: Int, rows: Int, readOnly: Bool, first: Bytes? = nil,
                     queue: DispatchQueue, events: Events) {
        self.init(targets: [Target(host: host, port: port)], route: route, channel: channel, cols: cols, rows: rows, readOnly: readOnly,
                  first: first, queue: queue, events: events)
    }

    init(targets: [Target], route: Route, channel: Channel, cols: Int, rows: Int, readOnly: Bool, first: Bytes? = nil,
         queue: DispatchQueue, events: Events, routed: ((_ good: String?, _ failed: [String]) -> Void)? = nil) {
        self.queue = queue
        self.targets = targets.isEmpty ? [Target(host: "", port: 1)] : targets
        self.route = route
        self.routed = routed
        self.channel = channel
        self.events = events
        self.cols = cols
        self.rows = rows
        self.readOnly = readOnly
        self.first = first
        switch route {
        case let .relay(tid, tkey):
            (line, expect) = relayLine(tid: tid, tkey: tkey)
            direct = false
        case .direct:
            (line, expect) = ("", "")
            direct = true
            phase = .reply
        }
        stream = TCPStream(host: self.targets[0].host, port: self.targets[0].port, queue: queue, local: direct)
    }

    func start() {
        queue.async { [self] in
            began = monotonic()
            dial()
            // 等宿主那头连上来（服务器最多等它 10 秒）、握手：太久就算了。直接连的只等 Lan.wait（没成的照旧经服务器）
            timer = after(direct ? Lan.wait : 25) { [weak self] in
                guard let self else { return }
                // 连上了、等不到回话（在等宿主连上来）：这条路是通的；还没连上的算连不上
                if self.phase == .line { self.settle(self.ready) }
                self.finish(self.phase == .line ? "nohost" : "lost")
            }
        }
    }

    /// 连现在这个地址（在 queue 上）
    private func dial() {
        let s = stream
        ready = false
        s.onReady = { [weak self] in
            guard let self, self.stream === s else { return }
            self.ready = true
            self.knock?.cancel()
            self.knock = nil
            // 直接连的连上就说 hello（握手）；经中转的先说开场白，服务器回了 OK 再说
            s.send(self.direct ? self.channel.hello() : Bytes(utf8: self.line))
        }
        s.onData = { [weak self] b in
            guard let self, self.stream === s else { return }
            self.guarded { try self.feed(b) }
        }
        s.onClose = { [weak self] in
            guard let self, self.stream === s else { return }
            // 还没等到服务器回话就断了（连不上、入口转不到服务器）：票据还没用掉，换下一个地址
            if self.phase == .line, self.next() { return }
            if self.phase == .line { self.settle(false) }
            self.finish(self.phase == .line ? "unreachable" : "lost")
        }
        s.start()
        if at + 1 < targets.count {
            knock = after(Self.dialWait) { [weak self] in
                guard let self, self.stream === s, !self.ready, self.phase == .line else { return }
                _ = self.next()
            }
        }
    }

    /// 现在这个地址没通：换下一个再试（在 queue 上）。没有下一个了、试得太久了是 false
    private func next() -> Bool {
        guard !done, !direct, phase == .line, at + 1 < targets.count, monotonic() - began <= Self.dialBudget,
              case let .relay(tid, tkey) = route
        else { return false }
        missed.append(targets[at].url)
        knock?.cancel()
        knock = nil
        let old = stream
        old.onReady = nil
        old.onData = nil
        old.onClose = nil
        old.close()
        at += 1
        buf = Bytes()
        // 开场白重新算（里面有随机数）：和 cca 一样，每个地址说一句新的
        (line, expect) = relayLine(tid: tid, tkey: tkey)
        stream = TCPStream(host: targets[at].host, port: targets[at].port, queue: queue, local: false)
        dial()
        return true
    }

    /// 走哪个地址有结果了（在 queue 上，只说一次）：ok 是现在这个地址通了（中转回了话），不然它也算连不上的
    private func settle(_ ok: Bool) {
        guard let f = routed else { return }
        routed = nil
        guard targets.count > 1 else { return }
        f(ok ? targets[at].url : nil, ok ? missed : missed + [targets[at].url])
    }

    private func after(_ secs: Double, repeating: Double? = nil, _ f: @escaping () -> Void) -> DispatchSourceTimer {
        let t = DispatchSource.makeTimerSource(queue: queue)
        if let repeating {
            t.schedule(deadline: .now() + secs, repeating: repeating, leeway: .seconds(1))
        } else {
            t.schedule(deadline: .now() + secs, leeway: .milliseconds(200))
        }
        t.setEventHandler(handler: f)
        t.resume()
        return t
    }

    private struct Failed: Error {
        let why: String
    }

    private func guarded(_ f: () throws -> Void) {
        do {
            try f()
        } catch let e as Failed {
            finish(e.why)
        } catch {
            finish("error")
        }
    }

    private func feed(_ data: Bytes) throws {
        guard !done else { return }
        heard = monotonic()
        buf += data
        if phase == .line {
            guard let nl = buf.firstIndex(of: 10) else {
                if buf.count > 200 {
                    // 不是中转说的话：这个地址没到中转
                    if next() { return }
                    settle(false)
                    throw Failed(why: "error")
                }
                return
            }
            let got = String(decoding: buf[..<nl], as: UTF8.self).trimmingCharacters(in: .whitespaces)
            buf.removeFirst(nl + 1)
            guard got == expect else {
                if got.hasPrefix("CCA-RELAY/1 ERR ") {
                    // 中转回了话（不让进、宿主不在）：这条路是通的，这就是结果。它只会说这几个词；别的不原样往外传
                    settle(true)
                    let words = ["ticket": "ticket", "bad": "ticket", "nohost": "nohost", "taken": "ticket", "sessions": "busy", "slow": "ticket"]
                    throw Failed(why: words[String(got.dropFirst(16))] ?? "error")
                }
                // 入口说的（CCA-ENTRY/1 ERR …：它连不上服务器、服务器不认它）、别的程序：没到中转，票据还没用掉——换下一个地址
                if next() { return }
                settle(false)
                throw Failed(why: "error")
            }
            settle(true)
            phase = .reply
            stream.send(channel.hello())
        }
        if phase == .reply {
            // 宿主不认这个配对、版本不一样：回 4 个字节 "CR" 7F 原因 就断开
            if buf.count >= 4, buf[2] == 0x7F { throw Failed(why: buf[3] == 4 ? "version" : "refused") }
            guard buf.count >= 68 else { return }
            guard let confirm = channel.confirm(Bytes(buf.prefix(68))) else { throw Failed(why: "auth") }
            buf.removeFirst(68)
            stream.send(confirm)
            phase = .open
            timer?.cancel()
            timer = nil
            if let first {
                // 进的是启动器：头一帧说要起哪个，一会儿就回话（等多久由调用方定）
                try write(first)
            } else {
                try write(Frame.make(Frame.hello, [1, (readOnly ? Frame.readOnly : 0) | Frame.zoom | Frame.sized] + Frame.size(cols, rows)))
                if fill { try write(Frame.make(Frame.resize, Frame.size(cols, rows) + [Frame.fill])) }
                // 两头每 20 秒说一声（空的记录），60 秒没听到对面就算断了。隔了 30 秒以上才轮到的这一下：App 挂起过（切到后台、锁屏），
                // 挂起时内核替它收着的还没交上来，这一下只说一声、不算账（回到前台时 Attachment.nudge 另外看）
                beatAt = monotonic()
                beat = after(20, repeating: 20) { [weak self] in
                    guard let self else { return }
                    let now = monotonic(), late = now - self.beatAt > 30
                    self.beatAt = now
                    if !late, now - self.heard > 60 {
                        self.finish("lost")
                    } else {
                        self.guarded { try self.stream.send(self.channel.seal([])) }
                    }
                }
            }
            events.open(self)
        }
        if phase == .open {
            try records()
        }
    }

    private func records() throws {
        var at = 0
        while let rec = try channel.open(buf[at...]) {
            at += rec.used
            plain += rec.data
        }
        buf.removeFirst(at)
        while !done, plain.count >= 5 {
            let n = readU32(plain[1..<5])
            if n > Frame.max { throw Failed(why: "error") }
            guard plain.count >= 5 + n else { break }
            let kind = plain[0]
            let payload = Bytes(plain[5..<5 + n])
            plain.removeFirst(5 + n)
            if kind == Frame.output {
                events.output(payload)
            } else if kind == Frame.exit {
                let code = payload.count >= 4 ? Int32(bitPattern: UInt32(readU32(payload[0..<4]))) : 0
                events.exit(code)
                finish("ended")
            } else if kind == Frame.notify {
                // 会话推来的通知：解不开、什么字都没有的不算
                if let n = Note.parse(payload) { events.note(n) }
            } else if kind == Frame.topic {
                // 会话的内容简介（空的是没有）：接上时说一次，变了再说
                events.topic(payload)
            } else if kind == Frame.past, let part = Frame.pastPart(payload) {
                events.past(part.size, part.bytes)
            } else if kind == Frame.sessionSize, payload.count >= 4 {
                // 会话现在的大小：不在范围里的不理
                let c = Int(payload[0]) << 8 | Int(payload[1]), r = Int(payload[2]) << 8 | Int(payload[3])
                if Frame.validSize(c, r) { events.size(c, r) }
            } else if kind == Frame.launched, first != nil {
                // 启动器的回话：它回完就断开，这一头也收了
                events.launched(payload)
                finish("launched")
            } else if kind == Frame.managed, first != nil {
                events.managed(payload)
                finish("managed")
            } else if kind == Frame.pasted, let code = payload.first {
                events.pasted(code)
            } else if kind == Frame.renamed {
                // 改别名（RemoteClient.rename：头一帧就是 RENAME）的回话：回完这一头就收了
                events.renamed(payload)
                if first != nil { finish("renamed") }
            } else if kind == Frame.review, first == nil {
                // 并行评审等着定的意见（空的是没有了）：接上时有就说一次，变了再说
                events.review(payload)
            } else if kind == Frame.reviewed, first == nil, let code = payload.first {
                events.reviewed(code)
            }
            // 别的帧（宿主那头已经滤掉了）不理
        }
    }

    /// 帧的字节切成记录发出去
    private func write(_ bytes: Bytes) throws {
        guard phase == .open, !done else { return }
        var at = 0
        while at < bytes.count {
            let end = Swift.min(at + Channel.recordMax, bytes.count)
            stream.send(try channel.seal(Bytes(bytes[at..<end])))
            at = end
        }
    }

    func input(_ data: Bytes) {
        queue.async { [self] in
            guard !readOnly, !data.isEmpty else { return }
            guarded {
                var at = 0
                while at < data.count {
                    let end = Swift.min(at + 8192, data.count)
                    try write(Frame.make(Frame.input, Bytes(data[at..<end])))
                    at = end
                }
            }
        }
    }

    /// 贴一张图片（原样的字节）：拆成 IMAGE 帧（每帧的数据最多 Frame.imageChunk）发出去。只在接进了会话、能操作的连接上（HELLO 以后：
    /// 还没接上的不发，调用方先看 Attachment 的状态）
    func image(_ data: Bytes) {
        queue.async { [self] in
            guard !readOnly, first == nil, !data.isEmpty, data.count <= Frame.imageMax else { return }
            guarded {
                var at = 0
                while at < data.count {
                    let end = Swift.min(at + Frame.imageChunk, data.count)
                    try write(Frame.make(Frame.image, u32be(data.count) + u32be(at) + Bytes(data[at..<end])))
                    at = end
                }
            }
        }
    }

    /// 窗口大小变了、全屏了没有（fill：照这块屏幕排；不要的不带第 5 个字节，和旧版一样）
    func resize(_ cols: Int, _ rows: Int, fill: Bool) {
        queue.async { [self] in
            guard Frame.validSize(cols, rows), cols != self.cols || rows != self.rows || fill != self.fill else { return }
            self.cols = cols
            self.rows = rows
            self.fill = fill
            guarded { try write(Frame.make(Frame.resize, Frame.size(cols, rows) + (fill ? [Frame.fill] : []))) }
        }
    }

    /// 自己断开（会话接着运行）
    func detach() {
        queue.async { [self] in
            guarded { try write(Frame.make(Frame.detach, [])) }
            finish("detached")
        }
    }

    /// 请宿主结束会话（END）。连接留着：宿主结束了它会发 exit，和会话自己退出一样收场
    func end() {
        queue.async { [self] in
            guard !readOnly else { return }
            guarded { try write(Frame.make(Frame.end, [])) }
        }
    }

    /// 定并行评审等着的意见交不交、让评审从头开始（REVIEW_SET，内容是 ReviewDecision.payload、ReviewDecision.anew）：只在接进了会话、能操作的连接上。
    /// 宿主回 REVIEWED（events.reviewed）
    func reviewSet(_ payload: Bytes) {
        queue.async { [self] in
            guard !readOnly, first == nil else { return }
            guarded { try write(Frame.make(Frame.reviewSet, payload)) }
        }
    }

    /// 当成连接断了（外面看出来的：App 挂起过，好一阵没听到对面）
    func lost(_ why: String = "lost") {
        queue.async { self.finish(why) }
    }

    /// 回到前台（Attachment.nudge）：马上说一声（宿主 60 秒没听到这一头就断开）。回：多久没听到对面了（秒）
    func wake() -> Double {
        queue.sync {
            if !done, phase == .open, first == nil { guarded { try stream.send(channel.seal([])) } }
            return monotonic() - heard
        }
    }

    /// 多久没听到对面了（秒）
    func quiet() -> Double {
        queue.sync { monotonic() - heard }
    }

    /// 在 queue 上调
    func finish(_ why: String) {
        guard !done else { return }
        done = true
        timer?.cancel()
        beat?.cancel()
        knock?.cancel()
        // 还没有结果就收了（自己断开、调用方不等了）：连不上的那几个照样记下
        if let f = routed, !missed.isEmpty { f(nil, missed) }
        routed = nil
        stream.onClose = nil
        // 刚交给连接的（DETACH）先发出去再断：关得太快对面收不到
        let s = stream
        queue.asyncAfter(deadline: .now() + 0.2) { s.close() }
        let close = events.close
        events = Events()
        close(why)
    }
}

/// 秒，单调时钟，睡眠的时间也算（CLOCK_MONOTONIC；DispatchTime 的 uptime 不算）：手机锁屏睡过一阵回来，「多久没听到对面」「试了多久」
/// 照真过去的时间算——不然睡了十分钟还以为刚听到过对面，连接早断了也要再等一分钟才看出来
func monotonic() -> Double {
    Double(clock_gettime_nsec_np(CLOCK_MONOTONIC)) / 1e9
}

/// 一个会话在这台设备上的接入：断了（网络断了、App 被切到后台、服务器重启）照辅助程序的办法重新接上。
/// 事件在主线程上出来。
public final class Attachment: @unchecked Sendable {
    public enum State: Equatable, Sendable {
        case connecting, open, retrying
        /// 不再接了。原因是 Link 的那几个词，再加 gone（会话不在了）、unpaired（配对没了）、unshared（别人共享来的会话，对方不再共享了）、
        /// gave_up（一直没接上）
        case closed(String)
    }

    static let retryGap: [Double] = [1, 2, 4, 8, 15]   // 秒；之后一直 15
    static let retryFor = 300.0                        // 一共试这么久
    static let missingFor = 45.0                       // 服务器说没有这个会话：多半是结束了，再等这么久就不等了
    static let flapsMax = 5                            // 接上不到 10 秒又断，连着这么多次就不再试
    static let freshFor = 45.0                         // 刚远程启动的会话：还没接上过时，服务器说没有它不算结束，这么久里接着问
    static let freshGap = 1.5                          // 那时隔多久问一次
    static let quietFor = 25.0                         // 回到前台时这么久没听到对面（宿主没事时 20 秒说一声）：可能挂起时断了
    static let wakeGrace = 3.0                         // 那就再等这么久（挂起时内核收着的这会儿才交上来），还没听到才算断了

    public let peer: Peer
    public let sid: String
    public let readOnly: Bool
    /// 刚远程启动的会话（Launch.swift）：它那头的转接进程可能还没在服务器上登记，头 45 秒里服务器说没有这个会话时隔 1.5 秒再问，
    /// 状态照旧是正在接入。接上过一次以后和别的会话一样
    public let fresh: Bool
    /// 连一次：经服务器，或者局域网直连（RemoteClient.link）。KitTests 换成自己的，不联网
    private let dial: (_ cols: Int, _ rows: Int, _ events: Link.Events) async throws -> Link
    private let queue = DispatchQueue(label: "cca.remote.attachment")
    private var cols: Int
    private var rows: Int
    /// 照这块屏幕排（`fill`）：重新接上的连接也照它说
    private var filling = false
    private var link: Link?
    private var attempt = 0
    private var flaps = 0
    private var tries = 0
    private var openedAt = 0.0
    private var startedAt = 0.0
    private var everOpen = false
    private var since: Double?
    private var missing: Double?
    private var timer: DispatchWorkItem?
    private var stateNow = State.connecting
    /// 这一次接上的连接直接连着宿主（局域网直连）
    private var directNow = false

    /// 会话推来的通知限流（几次重新接上算一处，和辅助程序的接入端一样）
    private var notes = NoteBudget()

    /// 终端的字节、状态、退出码、会话推来的通知（主线程上）
    public var onOutput: (Bytes) -> Void = { _ in }
    /// 会话现在的大小（列数、行数；主线程上，和终端的字节一样按到的先后）：新的宿主接上时说一次、变了再说。旧的宿主不说——
    /// 它照旧把这台手机的窗口算进会话的大小，会话不会比这块屏幕大
    public var onSize: (Int, Int) -> Void = { _, _ in }
    /// 回放的一段（主线程上，和终端的字节一样按到的先后）：新的宿主接入时把最近的输出按写的时候会话多大一段一段给（Frame.past），
    /// 最后一段是会话现在的大小。终端照这一段的大小排好再画，回滚里的历史就和写的时候一样折行。没设的（ccaguest）当成终端的字节交给
    /// onOutput；旧的宿主照旧给一整段
    public var onPast: ((Int, Int, Bytes) -> Void)?
    public var onState: (State) -> Void = { _ in }
    public var onExit: (Int32) -> Void = { _ in }
    public var onNote: (Note) -> Void = { _ in }
    /// 会话的内容简介（主线程上；整理过，空的是没有）：新的宿主每次接上时说一次（在回放前面），变了再说。旧的宿主不说——
    /// 照会话的说明里的 `SessionInfo.topic`
    public var onTopic: (String) -> Void = { _ in }
    /// 宿主说贴来的图片贴上了没有（pasteImage 送出去的一张一个回话；旧版的宿主不回）
    public var onPasted: (ImagePaste) -> Void = { _ in }
    /// 并行评审（主线程上；nil 是没开、没有了）：有等着定交不交给会话里的模型的意见（Review.pending）、开着评审（Review.by）时，新的宿主每次接上时
    /// 说一次（在回放前面），变了再说；只看的也收得到（按钮只给能操作的）。等着定的只有 Codex、Antigravity 的会话有；旧的宿主只说等着定的
    public var onReview: (Review?) -> Void = { _ in }
    /// 送出去还没回话的定交不交、评审从头开始（decideReview、restartReview）：App 一次只送一个（几个一起等着时宿主谁先定下先回谁，不保证先后），
    /// 回话交给最早的那一个；连接换了的、等了 ReviewDecision.wait 的算 off
    private var reviewAsks: [(n: Int, done: (ReviewDecision) -> Void)] = []
    private var reviewSeq = 0
    /// 测试、查问题用（App 的 TestDriver，-test-watch）：断开的原因（`drop lost`：连接断了或者 60 秒没听到对面；`drop quiet`：
    /// 回到前台时 nudge 看出来的）、回到前台时多久没听到对面了（`wake 秒数`；等了 wakeGrace 再看的 `grace 秒数`）。在 queue 上调
    nonisolated(unsafe) public static var spy: ((String) -> Void)?

    public convenience init(client: RemoteClient, peer: Peer, sid: String, cols: Int, rows: Int, readOnly: Bool, fresh: Bool = false) {
        self.init(peer: peer, sid: sid, cols: cols, rows: rows, readOnly: readOnly, fresh: fresh) { cols, rows, events in
            try await client.link(peer, sid: sid, cols: cols, rows: rows, readOnly: readOnly,
                                  queue: DispatchQueue(label: "cca.remote.link"), events: events)
        }
    }

    init(peer: Peer, sid: String, cols: Int, rows: Int, readOnly: Bool, fresh: Bool = false,
         dial: @escaping (_ cols: Int, _ rows: Int, _ events: Link.Events) async throws -> Link) {
        self.dial = dial
        self.peer = peer
        self.sid = sid
        self.cols = cols
        self.rows = rows
        // 别人只共享给这台手机看的会话：总是只看
        self.readOnly = readOnly || peer.share != nil
        self.fresh = fresh
    }

    /// 开始接（回调都设好以后调一次）
    public func start() {
        queue.async {
            self.startedAt = monotonic()
            self.connect(retrying: false)
        }
    }

    public var state: State {
        queue.sync { stateNow }
    }

    /// 接着、直接连着宿主（局域网直连，Lan.swift：和那台电脑在同一个局域网里），不经服务器中转。状态变成 open 时已经定了
    public var direct: Bool {
        queue.sync { stateNow == .open && directNow }
    }

    private func set(_ s: State) {
        stateNow = s
        DispatchQueue.main.async { self.onState(s) }
    }

    private func connect(retrying: Bool) {
        attempt += 1
        let me = attempt
        let events = Link.Events(
            open: { [weak self] l in self?.queue.async { self?.opened(me, l) } },
            output: { [weak self] b in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    DispatchQueue.main.async { self.onOutput(b) }
                }
            },
            size: { [weak self] c, r in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    DispatchQueue.main.async { self.onSize(c, r) }
                }
            },
            past: { [weak self] at, b in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    DispatchQueue.main.async {
                        if let at, let past = self.onPast { past(at.cols, at.rows, b) } else { self.onOutput(b) }
                    }
                }
            },
            exit: { [weak self] code in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    DispatchQueue.main.async { self.onExit(code) }
                }
            },
            note: { [weak self] n in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me, self.notes.take() else { return }
                    DispatchQueue.main.async { self.onNote(n) }
                }
            },
            topic: { [weak self] b in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    let t = SessionInfo.topicText(b)
                    DispatchQueue.main.async { self.onTopic(t) }
                }
            },
            pasted: { [weak self] code in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    DispatchQueue.main.async { self.onPasted(ImagePaste.reply(code)) }
                }
            },
            review: { [weak self] b in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    let r = Review.parse(b)
                    DispatchQueue.main.async { self.onReview(r) }
                }
            },
            reviewed: { [weak self] code in
                guard let self else { return }
                self.queue.async {
                    guard self.attempt == me else { return }
                    self.answerReview(ReviewDecision.reply(code))
                }
            },
            close: { [weak self] why in self?.queue.async { self?.closed(me, why) } })
        let (cols, rows) = (self.cols, self.rows)
        Task {
            do {
                let l = try await dial(cols, rows, events)
                queue.async {
                    if self.attempt != me {
                        l.detach()
                    } else {
                        self.link = l
                        l.resize(self.cols, self.rows, fill: self.filling)   // 连的这一阵改了大小、全屏了的
                    }
                }
            } catch {
                let code = (error as? RemoteFailure)?.code ?? "error"
                queue.async { self.failed(me, code, retrying: retrying) }
            }
        }
    }

    private func failed(_ me: Int, _ code: String, retrying: Bool) {
        guard attempt == me else { return }
        if code == "no_session", fresh, !everOpen, monotonic() - startedAt < Self.freshFor {
            // 刚起的会话还没在服务器上登记：过一会儿再问（不算断了重新接）
            let w = DispatchWorkItem { [weak self] in
                guard let self, self.attempt == me else { return }
                self.connect(retrying: retrying)
            }
            timer = w
            queue.asyncAfter(deadline: .now() + Self.freshGap, execute: w)
            return
        }
        if code == "no_session" {
            // 第一次就没有：会话不在了。重新接的时候：多半是结束了，也可能是那头正在重连，留一阵
            if !retrying { return stop("gone") }
            missing = missing ?? monotonic()
            if monotonic() - (missing ?? 0) > Self.missingFor { return stop("gone") }
            return later()
        }
        if code == "unshared" { return stop(code) }
        if code == "denied" || code == "unknown_device" { return stop("unpaired") }
        if !retrying, !["unreachable", "rate", "busy"].contains(code) { return stop(code) }
        missing = nil
        later()
    }

    /// 握完手了。这时就把连接记下（connect 等 dial 回来才记，那要晚一点，机器忙时更晚）：不然已经说接上了、手里还没有连接，
    /// 中间敲的键、贴的图、结束会话都送不出去
    private func opened(_ me: Int, _ l: Link) {
        guard attempt == me else { return }
        link = l
        directNow = l.direct
        everOpen = true
        openedAt = monotonic()
        since = nil
        missing = nil
        set(.open)
    }

    private func closed(_ me: Int, _ why: String) {
        guard attempt == me else { return }
        Self.spy?("drop " + why)
        link = nil
        dropReviewAsks()
        if ["detached", "ended", "refused", "version", "auth"].contains(why) { return stop(why) }
        if stateNow == .open {
            flaps = monotonic() - openedAt < 10 ? flaps + 1 : 0
            if flaps >= Self.flapsMax { return stop("gave_up") }
            tries = flaps   // 刚接上就断的：间隔从长一点的起步，别一秒一次地问服务器
        }
        later()
    }

    private func later() {
        since = since ?? monotonic()
        if monotonic() - (since ?? 0) > Self.retryFor { return stop("gave_up") }
        let gap = Self.retryGap[Swift.min(tries, Self.retryGap.count - 1)]
        tries += 1
        set(.retrying)
        let me = attempt
        let w = DispatchWorkItem { [weak self] in
            guard let self, self.attempt == me else { return }
            self.connect(retrying: true)
        }
        timer = w
        queue.asyncAfter(deadline: .now() + gap, execute: w)
    }

    private func stop(_ why: String) {
        attempt += 1
        timer?.cancel()
        dropReviewAsks()
        set(.closed(why))
    }

    /// App 回到前台、显示它的终端时（App 调）：
    /// - 接着的：马上说一声（宿主 60 秒没听到这一头就断开）。好一阵没听到对面了（手机把 App 挂起过：切到后台、锁屏）先等几秒——挂起时
    ///   内核替它收着的这会儿才交上来；还是什么都没听到才当成连接断了，和真的断了一样重新接（不等 60 秒的那次检查）
    /// - 断着、正在等下一次的：马上再试；在后台挂起时试了多久、试了几次都不算（不然挂了五分钟回来，头一次没接上就算放弃了）
    /// - 一直没接上、放弃了的（gave_up）：从头再试，像点了「重新接入」
    public func nudge() {
        queue.async {
            switch self.stateNow {
            case .open:
                guard let l = self.link else { return }
                let q = l.wake()
                Self.spy?(String(format: "wake %.1f", q))
                guard q > Self.quietFor else { return }
                self.queue.asyncAfter(deadline: .now() + Self.wakeGrace) {
                    let q2 = l.quiet()
                    Self.spy?(String(format: "grace %.1f", q2))
                    guard self.link === l, self.stateNow == .open, q2 > Self.quietFor else { return }
                    l.lost("quiet")   // 它的 close 回来走 closed：和真的断了一样重新接（原因另是一个词，spy 分得出是这里断的）
                }
            case .retrying:
                self.timer?.cancel()
                self.forgetTries()
                self.connect(retrying: true)
            case .closed("gave_up"):
                self.timer?.cancel()
                self.forgetTries()
                self.set(.retrying)
                self.connect(retrying: true)
            default:
                break
            }
        }
    }

    /// 重新接了多久、几次、刚接上就断了几次都从头算（回到前台时：在后台挂起的那一阵不算）
    private func forgetTries() {
        since = nil
        tries = 0
        flaps = 0
    }

    /// 敲的键、粘贴的字。回：送出去了没有（断着、还没接上时不送，也不攒着等接上——迟到的按键比丢了的更糟）
    @discardableResult
    public func input(_ data: Bytes) -> Bool {
        queue.sync {
            guard stateNow == .open, let link else { return false }
            link.input(data)
            return true
        }
    }

    public func resize(cols: Int, rows: Int) {
        queue.async {
            guard Frame.validSize(cols, rows) else { return }
            self.cols = cols
            self.rows = rows
            self.link?.resize(cols, rows, fill: self.filling)
        }
    }

    /// 全屏显示：会话照这块屏幕的大小排（on），不管电脑上的终端画不画得下；false 照旧（这台手机打字时照它和别处都画得下的排）。
    /// 宿主只在这台手机是最后打字的那一处时照它排，一说要就算它打了字。只看的说了也不算（宿主不理）
    public func fill(_ on: Bool) {
        queue.async {
            self.filling = on
            self.link?.resize(self.cols, self.rows, fill: on)
        }
    }

    /// 贴一张图片（PNG、JPEG、GIF、WebP 的原样字节，最大 10 MB）：经会话的通道送给宿主，宿主存进那台电脑的 ~/.cca/remote/paste/、把路径
    /// 当成粘贴敲给会话里的程序（Claude Code、Codex、Antigravity 照它贴上这张图），贴没贴上经 onPasted 回来。只给说明里说了收图片的会话
    /// （SessionInfo.canImage）。回：nil 是送出去了；不然是没送的原因（不是图片、太大、断着或者还没接上、只看）
    public func pasteImage(_ data: Bytes) -> ImagePaste? {
        if readOnly { return .tool }
        if let bad = ImagePaste.check(data) { return bad }
        return queue.sync {
            guard stateNow == .open, let link else { return .offline }
            link.image(data)
            return nil
        }
    }

    /// 结束会话：只给说明里说了结束得了的（SessionInfo.canEnd：能操作的配对，远程启动的、终端里起的都算；别的宿主不理）。回：送出去了没有
    /// （断着、还没接上、只看时不送）。宿主结束了它以后和会话自己退出一样：onExit，状态是 closed("ended")
    @discardableResult
    public func end() -> Bool {
        queue.sync {
            guard stateNow == .open, !readOnly, let link else { return false }
            link.end()
            return true
        }
    }

    /// 定并行评审等着的意见交不交给会话里的模型（REVIEW_SET）：send 是交，ids 是定的哪几条（显示着的那几条：Review.ids）。只给能操作的、接着的
    /// （宿主那头的转接进程只替能操作的配对转）。done 在主线程上回结果：宿主回的（定下了、那几条已经不在等了、评审没开着），等了 ReviewDecision.wait
    /// 秒没回话、等着时断了的是 off；断着、还没接上、只看的马上回 offline（没送出去）
    public func decideReview(send: Bool, ids: [Int], done: @escaping (ReviewDecision) -> Void) {
        reviewAsk(ReviewDecision.payload(send: send, ids: ids), done: done)
    }

    /// 同上，等到结果再回
    public func decideReview(send: Bool, ids: [Int]) async -> ReviewDecision {
        await withCheckedContinuation { c in
            decideReview(send: send, ids: ids) { c.resume(returning: $0) }
        }
    }

    /// 让这个会话的评审从头开始（REVIEW_SET 的 ReviewDecision.anew，三种工具的会话都行）：评审的那个对话不接着了，下一轮起一个新的。
    /// 和 decideReview 一样只给能操作的、接着的，宿主回 ok（交给接收进程了）、off（没开评审、没有回应、旧版的宿主）
    public func restartReview(done: @escaping (ReviewDecision) -> Void) {
        reviewAsk(ReviewDecision.anew, done: done)
    }

    /// 同上，等到结果再回
    public func restartReview() async -> ReviewDecision {
        await withCheckedContinuation { c in
            restartReview { c.resume(returning: $0) }
        }
    }

    /// 送一个 REVIEW_SET，等宿主回 REVIEWED（decideReview、restartReview）
    private func reviewAsk(_ payload: Bytes, done: @escaping (ReviewDecision) -> Void) {
        queue.async {
            guard !self.readOnly, self.stateNow == .open, let link = self.link else {
                DispatchQueue.main.async { done(.offline) }
                return
            }
            self.reviewSeq += 1
            let n = self.reviewSeq
            self.reviewAsks.append((n, done))
            link.reviewSet(payload)
            // 等着回话的这一阵留着这个对象（最多 wait 秒）
            self.queue.asyncAfter(deadline: .now() + ReviewDecision.wait) { [self] in
                guard let i = self.reviewAsks.firstIndex(where: { $0.n == n }) else { return }
                let ask = self.reviewAsks.remove(at: i)
                DispatchQueue.main.async { ask.done(.off) }
            }
        }
    }

    /// 宿主回了 REVIEWED：交给最早送出去的那一个（在 queue 上调）
    private func answerReview(_ d: ReviewDecision) {
        guard !reviewAsks.isEmpty else { return }
        let ask = reviewAsks.removeFirst()
        DispatchQueue.main.async { ask.done(d) }
    }

    /// 连接没了：还没回话的都算 off（新的连接上宿主不会替旧的回；在 queue 上调）
    private func dropReviewAsks() {
        let asks = reviewAsks
        reviewAsks = []
        guard !asks.isEmpty else { return }
        DispatchQueue.main.async { asks.forEach { $0.done(.off) } }
    }

    /// 自己断开（会话接着运行）
    public func detach() {
        queue.async {
            if case .closed = self.stateNow { return }
            let l = self.link
            self.link = nil
            self.attempt += 1
            self.timer?.cancel()
            l?.detach()
            self.dropReviewAsks()
            self.set(.closed("detached"))
        }
    }
}

/// 贴图片（Attachment.pasteImage）：这一头送没送出去、宿主贴没贴上（PASTED 的那个字节：辅助程序 local.rs 的 PASTE_OK…PASTE_SAVE）
public enum ImagePaste: String, Equatable, Sendable {
    /// 宿主贴上了：存下来、把路径当成粘贴敲给了会话里的程序
    case pasted
    /// 太大（最大 Frame.imageMax：10 MB）
    case big
    /// 不是 PNG、JPEG、GIF、WebP
    case kind
    /// 会话里的程序不收图片，或者这个会话贴不了（只看的）
    case tool
    /// 那台电脑上存不下（别的没贴上的原因也算这一种）
    case save
    /// 断着、还没接上：没送出去
    case offline

    /// 一张图片最多多大（字节）
    public static let max = Frame.imageMax

    /// 宿主回的那个字节
    static func reply(_ b: UInt8) -> ImagePaste {
        switch b {
        case 0: return .pasted
        case 1: return .big
        case 2: return .kind
        case 3: return .tool
        default: return .save
        }
    }

    /// 图片的格式（照开头的几个字节认，和辅助程序的 image_kind 一样）：png、jpg、gif、webp；别的是 nil
    public static func format(_ data: Bytes) -> String? {
        let b = Array(data.prefix(12))
        if b.starts(with: [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) { return "png" }
        if b.starts(with: [0xff, 0xd8, 0xff]) { return "jpg" }
        if b.starts(with: Array("GIF87a".utf8)) || b.starts(with: Array("GIF89a".utf8)) { return "gif" }
        if b.count >= 12, b[0..<4].elementsEqual("RIFF".utf8), b[8..<12].elementsEqual("WEBP".utf8) { return "webp" }
        return nil
    }

    /// 送之前这一头先看一遍：太大、不是认得的图片的不送（nil 是能送）
    public static func check(_ data: Bytes) -> ImagePaste? {
        if data.count > max { return .big }
        return format(data) == nil ? .kind : nil
    }
}

/// 给会话起别名的结果（RemoteClient.rename）
public enum RenameResult: Equatable, Sendable {
    /// 改好了：宿主清理过的别名（空的是去掉了）
    case done(alias: String)
    /// 没等到回话：RemoteFailure 的原因（另有 timeout：旧版的宿主不回、会话刚结束；cancelled、bad_ask）
    case failed(RemoteFailure)

    /// 从要票据算起最多等多久（秒）：比辅助程序 remote-rename 说了以后等的 15 秒长
    static let timeout = 25.0

    /// RENAMED 的内容（现在的别名，UTF-8）：照说明里的别名那样整理
    static func parse(_ payload: Bytes) -> RenameResult? {
        let text = String(decoding: payload, as: UTF8.self).split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return .done(alias: clean(text, SessionInfo.aliasMax))
    }
}

extension RenameResult: LauncherReply {}
