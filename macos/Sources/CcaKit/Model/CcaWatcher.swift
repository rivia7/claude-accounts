import CoreServices
import Foundation

/// 看着 `hello.home`（~/.cca）的变化，只当作“该重新跑一次 `_gui state` / `_gui hello`”的信号：从不读那些文件。
/// 收：accounts.json、codex.json、agy.json、config.json、*/usage.json、*/health.json、accounts/*/cli-<数字>.json（命令行会话的登记）、
/// accounts/*/fingerprint.json、fingerprint.lock（模型检测的结论、这台设备上正在检测 / 排着队）、fingerprint/claims.json（别的设备正在检测哪些账号）、
/// accounts/*/browser.json（账号的浏览器：自动同步在后台存了、没存成）、
/// cost/ 里的 local.json、session-usage.json（会话用量：每个会话各花了多少）、safeguard.json（触发 SafeGuard 的次数）和各个 Team 的 team.<编号>.remote.json、team.<编号>.sync.json
/// （折合金额，cost/ 里别的文件不算）、
/// presence/team.<编号>.status.json（设备统计报没报上去）、review/log/<会话>.json（并行评审评完一次）（→ state），accounts/*/live/cli-<数字>.json（会话这次花了多少：→ live，
/// 也是读 state，但限着频率，见 liveChanged），
/// core/config.yaml（→ core：内置代理的配置，看不见时也要马上读 state，见 AppModel），bin/cca（→ hello），
/// swarm/<协作的编号>/board.jsonl（→ swarm：多账号协作的看板，不读 state，开着的「看板」再要一次，见 AppModel），
/// remote/share/shares.json（→ share：会话共享给了谁，不读 state，「远程会话」页看得见时再查一次列表），
/// remote/schedule/tasks.json、remote/schedule/runs/<运行的编号>.json（→ schedule：定时任务到点开始了、做完了，不读 state，「定时任务」看得见时再要一次列表）。
/// 不收：chrome/、desktop/ 下面的一切（浏览器和桌面 App 的资料目录一直在写）；3.6.0 以前维护者的映射、经维护者的服务器同步的那几份
/// （policy/policy.json，不带 team.<编号>. 的 presence/status.json、cost/remote.json、cost/sync.json：3.6.0 的 cca 删掉了，不再写）。
/// 500 毫秒内的多次变化合并成一次（hello > core > state）。看不见时只记下“脏了”（由 AppModel 处理）。
final class CcaWatcher: @unchecked Sendable {
    enum Trigger: Sendable, Equatable {
        case state
        case hello
        /// 内置代理的配置变了（cca 刚切到内置代理、要内核、关掉了）：和 state 一样重新读，但看不见时也读
        case core
        /// 会话这次花了多少变了（`accounts/*/live/cli-<数字>.json`，PROTOCOL 1；会话里金额每变一分改写一次）：也是重新读 state，但最少隔
        /// liveInterval，不和别的合并（交给 handler 的是 state）
        case live
        /// 多账号协作的看板变了（`swarm/<编号>/board.jsonl`，PROTOCOL 1、9.6）：不读 state，开着的「看板」再要一次；不和别的合并
        case swarm
        /// 会话共享给了谁变了（`remote/share/shares.json`，PROTOCOL 1、9.7：有人打开了链接、到期了、在终端里改了）：不读 state；不和别的合并
        case share
        /// 定时任务变了（`remote/schedule/tasks.json`、`remote/schedule/runs/<编号>.json`，PROTOCOL 1、9.8：到点开始了、做完了、在终端里改了）：不读 state；
        /// 不和别的合并
        case schedule

        /// 不读 state 的几样：各自另外交一次
        var isAside: Bool { self == .swarm || self == .share || self == .schedule }

        /// 合并时留哪个：hello 最大（它之后会接着读 state），core 次之
        var rank: Int {
            switch self {
            case .live, .swarm, .share, .schedule: return -1
            case .state: return 0
            case .core: return 1
            case .hello: return 2
            }
        }
    }

    private static let statePaths: Set<String> = [
        "accounts.json", "codex.json", "agy.json", "config.json",
        // 模型检测：别的设备正在检测哪些账号（PROTOCOL 2.2 的 fingerprint_busy）；~/.cca/fingerprint 下别的（参考数据、排的队）不算
        "fingerprint/claims.json",
        "kernels/cca-chromium/current.json", "kernels/cca-chromium/version.json",
    ]
    /// `cost/` 下面的：这台设备的统计（别的设备经各个 Team 的服务器同步来的、同步的状态见 `teamFile`）
    private static let costPaths: Set<String> = ["local.json", "session-usage.json", "safeguard.json"]

    /// 一个变化的路径该触发什么（纯函数，测试用）。homes 是 ~/.cca 的几种写法（原样、解析过链接的）。
    static func classify(path: String, homes: [String]) -> Trigger? {
        for home in homes {
            if let rel = relative(path, to: home) { return classify(relative: rel) }
        }
        return nil
    }

    static func classify(relative rel: String) -> Trigger? {
        let comps = rel.split(separator: "/", omittingEmptySubsequences: true).map(String.init)
        guard !comps.isEmpty else { return nil }
        if comps.contains("chrome") || comps.contains("desktop") { return nil }
        let clean = comps.joined(separator: "/")
        if clean == "bin/cca" { return .hello }
        if clean == "core/config.yaml" { return .core }
        // 多账号协作的看板：swarm/<16 个十六进制字符的编号>/board.jsonl（看板目录里的全文、各成员看到哪了不算）
        if comps.count == 3, comps[0] == "swarm", comps[2] == "board.jsonl", comps[1].count == 16,
           comps[1].allSatisfy({ "0123456789abcdef".contains($0) }) {
            return .swarm
        }
        if clean == "remote/share/shares.json" { return .share }
        // 定时任务：任务和每一次运行的记录（remote/schedule/ 里的锁、正在起的标记、临时文件不算）
        if comps.starts(with: ["remote", "schedule"]) {
            if comps.count == 3 { return comps[2] == "tasks.json" ? .schedule : nil }
            return comps.count == 4 && comps[2] == "runs" && comps[3].hasSuffix(".json") && ScheduleRun.idOK(String(comps[3].dropLast(5))) ? .schedule : nil
        }
        if statePaths.contains(clean) { return .state }
        // 设备统计报给各个 Team 的服务器的状态 presence/team.<编号>.status.json、Team 里别的设备查到、同步过来的额度 presence/team.<编号>.usage.json
        if comps.count == 2, comps[0] == "presence" { return teamFile(comps[1], ["status.json", "usage.json"]) ? .state : nil }
        // 并行评审评过哪些会话（PROTOCOL 1）：评完一次改写一次；review/ 下面别的（评审的对话、临时文件）不算
        if comps[0] == "review" { return comps.count == 3 && comps[1] == "log" && comps[2].hasSuffix(".json") ? .state : nil }
        // 折合金额（PROTOCOL 1）：只认这几个文件，cost/ 里别的（统计用的中间文件、临时文件）不算
        if comps[0] == "cost" { return comps.count == 2 && (costPaths.contains(comps[1]) || teamFile(comps[1], ["remote.json", "sync.json"])) ? .state : nil }
        // 账号风控、「Claude 墓碑」（PROTOCOL 1）：这台设备的记录和标记、别的设备经 Team 同步来的。sync.json 每同步一次都改写，state 不读它
        if comps[0] == "risk" { return comps.count == 2 && (comps[1] == "local.json" || teamFile(comps[1], ["remote.json"])) ? .state : nil }
        if comps.count >= 2, let last = comps.last, last == "usage.json" || last == "health.json" { return .state }
        // 会话这次花了多少：accounts/<账号目录>/live/cli-<进程号>.json（限着频率读，见 liveChanged）；临时文件、live 这个目录本身不算
        if comps.count >= 4, comps[comps.count - 4] == "accounts", comps[comps.count - 2] == "live", let last = comps.last, isSessionMark(last) {
            return .live
        }
        // 模型检测：账号目录里的 fingerprint.json（结论）、fingerprint.lock（这台设备上正在检测、排着队：PROTOCOL 2.2 的 fingerprint_busy）
        // 和账号浏览器的记录 browser.json（后台的自动同步改它，PROTOCOL 2.2 的 browser.sync）
        if comps.count >= 3, comps[comps.count - 3] == "accounts", let last = comps.last, ["fingerprint.json", "fingerprint.lock", "browser.json"].contains(last) {
            return .state
        }
        // 命令行会话的登记：accounts/<账号目录>/cli-<进程号>.json（Codex、Antigravity 的在 codex/accounts/、agy/accounts/ 下）；临时文件不算
        if comps.count >= 3, comps[comps.count - 3] == "accounts", let last = comps.last, isSessionMark(last) { return .state }
        return nil
    }

    /// 经某个 Team 的服务器同步的那一份：`team.<32 位十六进制的编号>.<base>`（base 是其中之一；`team.<编号>.lock` 这类不算）
    private static func teamFile(_ name: String, _ bases: [String]) -> Bool {
        let parts = name.split(separator: ".", maxSplits: 2, omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0] == "team", parts[1].count == 32, parts[1].allSatisfy({ "0123456789abcdef".contains($0) }) else { return false }
        return bases.contains(String(parts[2]))
    }

    /// `cli-<数字>.json`
    private static func isSessionMark(_ name: String) -> Bool {
        guard name.hasPrefix("cli-"), name.hasSuffix(".json") else { return false }
        let digits = name.dropFirst(4).dropLast(5)
        return !digits.isEmpty && digits.allSatisfy(\.isASCII) && digits.allSatisfy(\.isNumber)
    }

    static func relative(_ path: String, to home: String) -> String? {
        var h = home
        while h.count > 1 && h.hasSuffix("/") { h.removeLast() }
        guard path.hasPrefix(h + "/") else { return nil }
        return String(path.dropFirst(h.count + 1))
    }

    let home: String
    private let homes: [String]
    private let debounce: TimeInterval
    private let latency: CFTimeInterval
    private let handler: @Sendable (Trigger) -> Void
    private let queue = DispatchQueue(label: "local.cca.app.watcher")
    private let lock = NSLock()
    private var stream: FSEventStreamRef?
    private var pending: Trigger?
    private var fire: DispatchWorkItem?
    /// 会话花了多少变了以后读 state 最少隔多久（秒）、约好了的那一次、上一次是什么时候（开机以来的秒数）
    private let liveInterval: TimeInterval
    private var liveFire: DispatchWorkItem?
    /// 看板、共享变了以后各约好的那一次
    private var asideFire: [Trigger: DispatchWorkItem] = [:]
    private var liveLast: TimeInterval = -.infinity

    init(home: String, debounce: TimeInterval = 0.5, latency: CFTimeInterval = 0.2, liveInterval: TimeInterval = 20,
         handler: @escaping @Sendable (Trigger) -> Void) {
        self.home = home
        self.liveInterval = liveInterval
        let resolved = URL(fileURLWithPath: home).resolvingSymlinksInPath().path
        homes = resolved == home ? [home] : [home, resolved]
        self.debounce = debounce
        self.latency = latency
        self.handler = handler
    }

    deinit {
        stop()
    }

    func start() {
        guard stream == nil else { return }
        var ctx = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(),
                                       retain: nil, release: nil, copyDescription: nil)
        let callback: FSEventStreamCallback = { _, info, count, paths, _, _ in
            guard let info else { return }
            let me = Unmanaged<CcaWatcher>.fromOpaque(info).takeUnretainedValue()
            let list = Unmanaged<CFArray>.fromOpaque(paths).takeUnretainedValue() as NSArray
            var out: [String] = []
            out.reserveCapacity(count)
            for p in list { if let s = p as? String { out.append(s) } }
            me.received(out)
        }
        let flags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagUseCFTypes
                                             | kFSEventStreamCreateFlagNoDefer)
        guard let s = FSEventStreamCreate(kCFAllocatorDefault, callback, &ctx, homes as CFArray,
                                          FSEventStreamEventId(kFSEventStreamEventIdSinceNow), latency, flags) else { return }
        FSEventStreamSetDispatchQueue(s, queue)
        if FSEventStreamStart(s) {
            stream = s
        } else {
            FSEventStreamInvalidate(s)
            FSEventStreamRelease(s)
        }
    }

    func stop() {
        lock.lock()
        let s = stream
        stream = nil
        fire?.cancel()
        fire = nil
        pending = nil
        liveFire?.cancel()
        liveFire = nil
        for (_, f) in asideFire { f.cancel() }
        asideFire = [:]
        lock.unlock()
        guard let s else { return }
        FSEventStreamStop(s)
        FSEventStreamInvalidate(s)
        FSEventStreamRelease(s)
    }

    /// FSEvents 的回调（在 queue 上）。
    private func received(_ paths: [String]) {
        var t: Trigger? = nil
        var live = false
        var aside = Set<Trigger>()
        for p in paths {
            guard let x = CcaWatcher.classify(path: p, homes: homes) else { continue }
            if x == .live { live = true } else if x.isAside { aside.insert(x) } else if x.rank > (t?.rank ?? -1) { t = x }
        }
        if live { liveChanged() }
        for x in aside { asideChanged(x) }
        guard let t else { return }
        let handler = self.handler
        lock.lock()
        if t.rank > (pending?.rank ?? -1) { pending = t }
        fire?.cancel()
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.lock.lock()
            let p = self.pending
            self.pending = nil
            self.fire = nil
            self.lock.unlock()
            if let p { handler(p) }
        }
        fire = item
        lock.unlock()
        queue.asyncAfter(deadline: .now() + debounce, execute: item)
    }

    /// 看板、共享、定时任务变了：合并 debounce 里的几次，交一次 swarm / share / schedule（看板贴得快时一秒好几条）
    private func asideChanged(_ t: Trigger) {
        lock.lock()
        defer { lock.unlock() }
        guard asideFire[t] == nil else { return }
        let handler = self.handler
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.lock.lock()
            self.asideFire[t] = nil
            self.lock.unlock()
            handler(t)
        }
        asideFire[t] = item
        queue.asyncAfter(deadline: .now() + debounce, execute: item)
    }

    /// 会话这次花了多少变了：重新读 state，但离上一次因为它读的最少隔 liveInterval（会话里每次回复都可能改它）。已经约好了一次的
    /// 不另约：到时候读到的就是最新的，最后一次变了以后总会读一次
    private func liveChanged() {
        lock.lock()
        defer { lock.unlock() }
        guard liveFire == nil else { return }
        let wait = max(debounce, liveLast + liveInterval - ProcessInfo.processInfo.systemUptime)
        let handler = self.handler
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.lock.lock()
            self.liveFire = nil
            self.liveLast = ProcessInfo.processInfo.systemUptime
            self.lock.unlock()
            handler(.state)
        }
        liveFire = item
        queue.asyncAfter(deadline: .now() + wait, execute: item)
    }
}
