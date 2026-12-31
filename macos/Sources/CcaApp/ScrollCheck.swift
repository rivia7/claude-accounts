#if DEBUG
import AppKit

/// 调试版的触控板上下滑端到端（docs/dev/remote.md「Mac 上用触控板滚动」）：
/// `CCA_GUI_FIXTURES=… CCA_GUI_SCROLL_CHECK=目录 CCA_GUI_SCROLL_CLIENT=cca-test 的路径`（要演示数据：App 不碰这台 Mac 上的 cca）。
/// 在本机的伪终端上起假的客户端（`cca-test fake-client`，tests/tool/fake_client.rs），接上真的 RemoteTerminal、TerminalSurface，照触控板的样子
/// 合成滚动事件（手指放上去、拖、抬起，接着系统给的惯性）交给 SizedTerminalView.trackpadScroll（本地的事件监听交过来的也走这一路），停稳了核对：
/// - 本地的回滚还没有行时往回拖：拉过头再弹回，停在 0
/// - `scroll 200`（像 Claude Code 的全屏界面那样收滚轮）：拖 12 行带惯性，App 认出来的翻了几行和那头翻到的一样；一次写过去的不超过 8 格、头一次
///   不超过 3 格，两次之间隔开 50 毫秒左右；盖着的那一层用的是 SwiftTerm 画好的那几帧（rendered 0）。截 wheel-1.png（松手的那一刻）、wheel-2.png
///   （停稳以后）
/// - `scroll 200 lag=80`（同上，画面晚 80 毫秒传回来，像隔着网络）：认出过会挪的那一块，一放上去就盖上；拖 24 行带惯性，盖着的那一层
///   一直跟着手指（手指带着走的几帧里没跟上的不到 5%：没拼上的几行先空着），停在手指（惯性）停下的那一行，那头也翻到那儿
/// - `scroll +9 keys`（像 less 那样收方向键）：甩到顶停在第 9 行，甩回最下面
/// - `flood` 以后的本地回滚：拖 30 行带惯性，屏幕最上面那一行正好往回翻了那么多行，要的那几行是 SwiftTerm 画的（draws），没另外画；截 native-1、-2；
///   再甩回最下面、拉过头，停在最下面
/// - `scroll 80 btw`、`scroll 80 pane lag=80`（像 Claude Code 在普通屏幕上的 /btw、评审的窗口）：滑的是那一块，不是上面那两万行的回滚；停在哪、
///   盖没盖和上面几项一样看，那头翻到的一样（btw 停在 3 的倍数上）；鼠标的滚轮在它上面连着来三下、各 3 行，那头翻 9 行
/// - 鼠标的滚轮（不带手势的阶段）照旧交给 SwiftTerm
/// 结果一项一行（`ok …` / `FAIL …`）写进 目录/scroll.txt，也打在标准输出上；都过了退出码 0，不然 1。正式版没有这些
@MainActor
enum ScrollCheck {
    static var directory: URL? {
        let env = ProcessInfo.processInfo.environment
        guard let dir = env["CCA_GUI_SCROLL_CHECK"], !dir.isEmpty, !(env["CCA_GUI_FIXTURES"] ?? "").isEmpty else { return nil }
        return URL(fileURLWithPath: dir)
    }

    private static var lines: [String] = []
    private static var failed = false

    private static func note(_ ok: Bool, _ what: String) {
        let line = (ok ? "ok " : "FAIL ") + what
        lines.append(line)
        print(line)
        if !ok { failed = true }
    }

    static func run(into dir: URL) async {
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        NSApp.setActivationPolicy(.accessory)
        // 窗口在别的窗口后面：别让系统当它没人看、把定时器和刷新放慢
        let activity = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .latencyCritical], reason: "scroll check")
        defer { ProcessInfo.processInfo.endActivity(activity) }
        guard let client = ProcessInfo.processInfo.environment["CCA_GUI_SCROLL_CLIENT"], FileManager.default.isExecutableFile(atPath: client) else {
            note(false, "client 没有 CCA_GUI_SCROLL_CLIENT")
            return finish(dir)
        }
        try? await Task.sleep(nanoseconds: 1_500_000_000)
        for w in NSApp.windows where w.isVisible { w.orderBack(nil) }   // 主窗口放到别的窗口后面，不抢焦点（和截图模式一样）
        let out = Output()
        let writes = Writes()
        let json = #"{"id":"5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c","where":"local","tool":"claude","name":"scroll","state":"ok","access":"control"}"#
        guard let session = try? JSONDecoder().decode(RemoteSession.self, from: Data(json.utf8)) else {
            note(false, "session")
            return finish(dir)
        }
        let script = dir.appendingPathComponent("client").path
        let terminal = RemoteTerminal(session: session, readOnly: false) { _, cols, rows, onEvent in
            let spec = ProcessSpec(executable: client, arguments: ["fake-client", script],
                                   environment: ["PATH": "/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "en_US.UTF-8"], timeout: nil)
            let pty = try PtyProcess(spec: spec, cols: cols, rows: rows) { e in
                if case .output(let d) = e { out.append(d) }
                onEvent(e)
            }
            return Recorded(pty, writes)
        }
        let surface = TerminalSurface.of(terminal, openURL: { _ in }, copy: { _ in }, warn: { _ in }, close: { _ in })
        let v = surface.view
        let window = NSWindow(contentRect: NSRect(x: 160, y: 160, width: 720, height: 480), styleMask: [.titled], backing: .buffered, defer: false)
        window.title = "scroll check"
        window.isReleasedWhenClosed = false
        let box = NSView(frame: NSRect(x: 0, y: 0, width: 720, height: 480))
        v.frame = box.bounds
        v.autoresizingMask = [.width, .height]
        box.addSubview(v)
        window.contentView = box
        window.orderBack(nil)
        guard await until(10, { out.text.contains("<ready") }) else {
            note(false, "client 没起来 \(terminal.status)")
            return finish(dir)
        }
        try? await Task.sleep(nanoseconds: 300_000_000)
        func send(_ s: String) { terminal.write(Data(s.utf8)) }

        // 本地的回滚还没有行：往回拖，拉过头再弹回
        if let r = await swipe(v, rows: 6, seconds: 0.3, fling: 0) {
            note(num(r) == 0 && num(r, "stretch") > 0.3 && num(r, "veil") > 0 && num(r, "rendered") == 0, "native-empty \(r)")
        } else {
            note(false, "native-empty 没停下")
        }

        // 程序自己翻页、收滚轮
        send("scroll 200\r")
        if await until(10, { v.testRows.first?.contains("scroll ready 200") == true && v.scrollTarget() == .wheel }) {
            try? await Task.sleep(nanoseconds: 300_000_000)
            let from = writes.count
            var shot: Task<Void, Never>?
            if let r = await swipe(v, rows: 12, seconds: 0.4, fling: 40, lifted: {
                shot = Task { await Snapshot.capture(window, to: dir.appendingPathComponent("wheel-1.png")) }
            }) {
                await shot?.value
                await Snapshot.capture(window, to: dir.appendingPathComponent("wheel-2.png"))
                let n = Int(num(r))
                let bursts = writes.since(from).compactMap { w -> (Double, Int)? in
                    let k = w.data.split(separator: 0x1b).filter { $0.starts(with: Array("[<6".utf8)) }.count
                    return k > 0 ? (w.at, k) : nil
                }
                let gaps = zip(bursts.dropFirst(), bursts).map { $0.0 - $1.0 }
                let most = bursts.map(\.1).max() ?? 0, first = bursts.first?.1 ?? 0, gap = gaps.min() ?? 1
                note(n >= 12 && num(r, "veil") > 0 && num(r, "rendered") == 0 && num(r, "back") <= 0.25 && most <= 8 && first <= 3 && gap >= 0.045,
                     "wheel \(r) bursts \(bursts.count) most \(most) first \(first) gap " + String(format: "%.3f", gap))
                let mark = out.count
                send("q")
                note(await until(5, { out.text(since: mark).contains("<scrolled \(n)>") }), "wheel-far <scrolled \(n)>")
            } else {
                note(false, "wheel 没停下")
            }
        } else {
            note(false, "wheel not-ready \(v.scrollTarget()) [\(v.testRows.first ?? "")]")
        }

        // 同样收滚轮、画面晚 80 毫秒传回来（像隔着网络）：拖着的时候一直跟着手指，松手停在手指停下的那一行
        try? await Task.sleep(nanoseconds: 300_000_000)
        send("scroll 200 lag=80\r")
        if await until(10, { v.testRows.first?.contains("scroll ready 200 lag=80") == true && v.scrollTarget() == .wheel }) {
            try? await Task.sleep(nanoseconds: 300_000_000)
            if let r = await swipe(v, rows: 24, seconds: 0.8, fling: 30) {
                let n = Int(num(r))
                note(n >= 24 && num(r, "veil") > 0 && num(r, "rendered") == 0 && num(r, "behind") * 20 <= num(r, "follow")
                     && num(r, "back") <= 0.25 && Int(num(r, "rest")) == n, "lagged \(r)")
                let mark = out.count
                send("q")
                note(await until(5, { out.text(since: mark).contains("<scrolled \(n)>") }), "lagged-far <scrolled \(n)>")
            } else {
                note(false, "lagged 没停下")
            }
        } else {
            note(false, "lagged not-ready \(v.scrollTarget()) [\(v.testRows.first ?? "")]")
        }

        // 程序自己翻页、收方向键（像 less）：甩到顶、甩回最下面
        try? await Task.sleep(nanoseconds: 300_000_000)
        send("scroll +9 keys\r")
        if await until(10, { v.testRows.first?.contains("scroll ready +9") == true && v.scrollTarget() == .arrows }) {
            try? await Task.sleep(nanoseconds: 300_000_000)
            let top = await swipe(v, rows: 12, seconds: 0.3, fling: 60)
            note(top.map { num($0) == 9 } ?? false, "arrows-top \(top ?? "没停下")")
            let bottom = await swipe(v, rows: -20, seconds: 0.3, fling: -60)
            note(bottom.map { num($0) == -9 } ?? false, "arrows-bottom \(bottom ?? "没停下")")
            let mark = out.count
            send("q")
            note(await until(5, { out.text(since: mark).contains("<scrolled 0>") }), "arrows-far <scrolled 0>")
        } else {
            note(false, "arrows not-ready \(v.scrollTarget()) [\(v.testRows.first ?? "")]")
        }

        // 本地的回滚（SwiftTerm 自己的）
        try? await Task.sleep(nanoseconds: 300_000_000)
        let mark = out.count
        send("flood\r")
        if await until(10, { out.text(since: mark).contains("<flooded>") }) {
            try? await Task.sleep(nanoseconds: 500_000_000)
            let before = v.testScroll
            let first = v.testRows.first ?? ""
            let n0 = Int(first.split(separator: " ").dropFirst().first ?? "") ?? -1
            var shot: Task<Void, Never>?
            if v.scrollTarget() == .native, before.top == before.bottom, n0 > 1000, let r = await swipe(v, rows: 30, seconds: 0.5, fling: 30, lifted: {
                shot = Task { await Snapshot.capture(window, to: dir.appendingPathComponent("native-1.png")) }
            }) {
                await shot?.value
                await Snapshot.capture(window, to: dir.appendingPathComponent("native-2.png"))
                let p = Int(num(r))
                let now = v.testScroll
                let want = String(format: "line %06d of the flood", n0 - p)
                let seen = v.testRows.first ?? ""
                note(p > 30 && now.top == before.top - p && seen == want && num(r, "draws") > 0 && num(r, "rendered") == 0 && num(r, "veil") > 0,
                     "native \(r) top \(now.top)/\(now.bottom) [\(seen)]")
                // 甩回最下面、拉过头：停在最下面
                if let back = await swipe(v, rows: -Double(p + 8), seconds: 0.4, fling: -30) {
                    let end = v.testScroll
                    note(Int(num(back)) == -p && end.top == end.bottom && num(back, "stretch") > 0.3, "native-back \(back) top \(end.top)/\(end.bottom)")
                } else {
                    note(false, "native-back 没停下")
                }
            } else {
                note(false, "native not-ready \(v.scrollTarget()) \(before) [\(first)]")
            }
        } else {
            note(false, "native 没等到 <flooded>")
        }

        // 普通屏幕上自己滚的一块（像 Claude Code 的 /btw、评审的窗口）：滑的是它，回滚不动；鼠标的滚轮也翻它（评审的窗口几下一起读到的都不算，
        // 隔开了发）
        for (mode, tag, step) in [("80 btw", "btw", 3), ("80 pane lag=80", "pane", 1)] {
            try? await Task.sleep(nanoseconds: 300_000_000)
            send("scroll \(mode)\r")
            guard await until(10, { v.testRows.first?.contains("scroll ready \(mode)") == true && v.scrollTarget() == .native }) else {
                note(false, "\(tag) not-ready \(v.scrollTarget()) [\(v.testRows.first ?? "")]")
                continue
            }
            try? await Task.sleep(nanoseconds: 300_000_000)
            let before = v.testScroll
            guard let r = await swipe(v, rows: 12, seconds: 0.5, fling: 30) else {
                note(false, "\(tag) 没停下")
                continue
            }
            let n = Int(num(r)), now = v.testScroll
            note(n >= 12 && n % step == 0 && Int(num(r, "rest")) == n && num(r, "veil") > 0 && num(r, "rendered") == 0 && num(r, "back") <= 0.25
                 && before.top == before.bottom && now.top == now.bottom && now.bottom == before.bottom, "\(tag) \(r) top \(now.top)/\(now.bottom)")
            var took = true
            for _ in 0..<3 { took = event(3, phase: 0, momentum: 0, continuous: false).map { v.trackpadScroll($0) } ?? false && took }
            try? await Task.sleep(nanoseconds: 300_000_000)
            let mark = out.count
            send("q")
            let agrees = await until(5, { out.text(since: mark).contains("<scrolled \(n + 9)>") })
            note(took && agrees, "\(tag)-far <scrolled \(n)> 加滚轮的 9 行")
        }

        // 鼠标的滚轮照旧交给 SwiftTerm
        if let e = event(3, phase: 0, momentum: 0, continuous: false) {
            note(!v.trackpadScroll(e) && !v.rolling, "mouse-wheel 交给 SwiftTerm")
        }
        send("exit 0\r")
        _ = await until(5, { terminal.hasEnded })
        finish(dir)
    }

    private static func finish(_ dir: URL) {
        try? (lines.joined(separator: "\n") + "\n").write(to: dir.appendingPathComponent("scroll.txt"), atomically: true, encoding: .utf8)
        exit(failed || lines.isEmpty ? 1 : 0)
    }

    /// rolled 里 word 后面的数（word 是空的：头一个数）
    private static func num(_ s: String, _ word: String = "") -> Double {
        let w = s.split(separator: " ").map(String.init)
        if word.isEmpty { return w.first.flatMap(Double.init) ?? .nan }
        guard let i = w.firstIndex(of: word), i + 1 < w.count else { return .nan }
        return Double(w[i + 1]) ?? .nan
    }

    /// 等到 ok（每 50 毫秒看一次），最多等 seconds 秒
    private static func until(_ seconds: Double, _ ok: () -> Bool) async -> Bool {
        let end = Date().addingTimeInterval(seconds)
        while Date() < end {
            if ok() { return true }
            try? await Task.sleep(nanoseconds: 50_000_000)
        }
        return ok()
    }

    /// 合成一次触控板上下滑交给 v（每秒 120 个事件，和触控板报的差不多）：手指放上去，seconds 秒里匀速拖 rows 行（往回看是正），抬起；
    /// fling 不是 0 时接着系统的惯性（开始时每秒 fling 行，照 0.33 秒的时间常数慢下来，慢到每秒一行停）。lifted：抬起的那一刻。
    /// 停稳了交回 rolled（10 秒还没停稳是 nil）
    private static func swipe(_ v: SizedTerminalView, rows: Double, seconds: Double, fling: Double, lifted: () -> Void = {}) async -> String? {
        let cell = Double(v.testCell)
        guard cell > 0 else { return nil }
        let dt = 1.0 / 120
        var sent = 0.0, want = 0.0
        func post(phase: Int64, momentum: Int64) {
            let d = (want - sent).rounded()
            sent += d
            if let e = event(d, phase: phase, momentum: momentum) { v.trackpadScroll(e) }
        }
        func wait() async { try? await Task.sleep(nanoseconds: UInt64(dt * 1e9)) }
        post(phase: 128, momentum: 0)   // 手指放上去（mayBegin）
        await wait()
        post(phase: 1, momentum: 0)   // 开始拖
        let steps = max(1, Int((seconds / dt).rounded()))
        for i in 1...steps {
            await wait()
            want = rows * cell * Double(i) / Double(steps)
            post(phase: 2, momentum: 0)
        }
        await wait()
        post(phase: 4, momentum: 0)   // 抬起
        lifted()
        if fling != 0 {
            var speed = fling * cell
            var first = true
            while abs(speed) > cell {
                await wait()
                want += speed * dt
                post(phase: 0, momentum: first ? 1 : 2)
                first = false
                speed *= exp(-dt / 0.33)
            }
            await wait()
            post(phase: 0, momentum: 3)
        }
        guard await until(10, { !v.rolling }) else { return nil }
        return v.rolled
    }

    /// 一个滚动事件（point：这一下走了几点，往回看是正）。continuous：触控板的（带手势的阶段）；false 是鼠标的滚轮（point 是格数）
    private static func event(_ point: Double, phase: Int64, momentum: Int64, continuous: Bool = true) -> NSEvent? {
        let d = Int32(point.rounded())
        guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: continuous ? .pixel : .line, wheelCount: 1, wheel1: d, wheel2: 0, wheel3: 0) else { return nil }
        if continuous {
            cg.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: phase)
            cg.setIntegerValueField(.scrollWheelEventMomentumPhase, value: momentum)
            cg.setDoubleValueField(.scrollWheelEventPointDeltaAxis1, value: Double(d))
            cg.setDoubleValueField(.scrollWheelEventFixedPtDeltaAxis1, value: Double(d))
        }
        return NSEvent(cgEvent: cg)
    }
}

/// 假的客户端的输出（读伪终端的线程上收）
private final class Output: @unchecked Sendable {
    private let lock = NSLock()
    private var data = Data()

    func append(_ d: Data) { lock.withLock { data.append(d) } }
    var count: Int { lock.withLock { data.count } }
    var text: String { text(since: 0) }
    func text(since mark: Int) -> String { lock.withLock { String(decoding: data.suffix(from: min(mark, data.count)), as: UTF8.self) } }
}

/// 往伪终端里写的每一次（什么时候、写了什么）：看滚轮几格一次、隔开多久
private final class Writes: @unchecked Sendable {
    private let lock = NSLock()
    private var all: [(at: Double, data: Data)] = []

    func add(_ d: Data) { lock.withLock { all.append((CACurrentMediaTime(), d)) } }
    var count: Int { lock.withLock { all.count } }
    func since(_ i: Int) -> [(at: Double, data: Data)] { lock.withLock { Array(all.suffix(from: min(i, all.count))) } }
}

/// 记下写了什么，别的照原样交给伪终端
private final class Recorded: TerminalHandle, @unchecked Sendable {
    private let inner: TerminalHandle
    private let writes: Writes

    init(_ inner: TerminalHandle, _ writes: Writes) {
        self.inner = inner
        self.writes = writes
    }

    func write(_ data: Data) {
        writes.add(data)
        inner.write(data)
    }

    func resize(cols: Int, rows: Int) { inner.resize(cols: cols, rows: rows) }
    var inputIsRaw: Bool { inner.inputIsRaw }
    func close() { inner.close() }
}
#endif
