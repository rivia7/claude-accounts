import Foundation

// MARK: 脚本化的 transport / prompter

final class ScriptedTransport: Transport, @unchecked Sendable {
    typealias Handler = @Sendable (CcaRequest, Int) -> CcaResponse
    private let handler: Handler
    private let delay: TimeInterval
    private let lock = NSLock()
    private var _requests: [CcaRequest] = []
    private var _detached: [CcaRequest] = []
    private var _log: [(label: String, start: Double, end: Double)] = []

    var isFixture: Bool { false }

    init(delay: TimeInterval = 0, handler: @escaping Handler) {
        self.delay = delay
        self.handler = handler
    }

    var requests: [CcaRequest] { lock.lock(); defer { lock.unlock() }; return _requests }
    var detached: [CcaRequest] { lock.lock(); defer { lock.unlock() }; return _detached }
    var log: [(label: String, start: Double, end: Double)] { lock.lock(); defer { lock.unlock() }; return _log }

    func send(_ request: CcaRequest, onEvent: (@Sendable (CcaEvent) -> Void)?) async throws -> CcaResponse {
        let i = lock.withLock { () -> Int in
            _requests.append(request)
            return _requests.count - 1
        }
        let start = Date().timeIntervalSince1970
        let resp = handler(request, i)
        for e in resp.events { onEvent?(e) }
        if delay > 0 { try? await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000)) }
        let end = Date().timeIntervalSince1970
        lock.withLock { _log.append((request.arguments.joined(separator: " "), start, end)) }
        return resp
    }

    func spawnDetached(_ request: CcaRequest) throws {
        lock.lock()
        _detached.append(request)
        lock.unlock()
    }

    /// 内置代理的内核：记下每次启动，给一个假的进程句柄（测试自己报退出）
    private var _coreHandles: [FakeCoreHandle] = []
    private var _coreExits: [@Sendable (Int32) -> Void] = []
    var coreHandles: [FakeCoreHandle] { lock.withLock { _coreHandles } }
    var coreExits: [@Sendable (Int32) -> Void] { lock.withLock { _coreExits } }
    var coreStarts: Int { coreHandles.count }

    func startCore(logPath: String, onExit: @escaping @Sendable (Int32) -> Void) throws -> CoreHandle {
        let h = FakeCoreHandle()
        lock.withLock {
            _coreHandles.append(h)
            _coreExits.append(onExit)
        }
        return h
    }

    /// 界面里的终端：记下每次启动，给一个假的句柄（测试自己喂输出、报退出）
    private var _terminals: [FakeTerminal] = []
    var terminals: [FakeTerminal] { lock.withLock { _terminals } }

    func startTerminal(_ arguments: [String], cols: Int, rows: Int, onEvent: @escaping @Sendable (PtyEvent) -> Void) throws -> TerminalHandle {
        let h = FakeTerminal(arguments: arguments, cols: cols, rows: rows, onEvent: onEvent)
        lock.withLock { _terminals.append(h) }
        return h
    }

    /// 提问会话：按顺序给出准备好的会话，没有了就和不支持一样
    var sessions: [ScriptedSession] = []
    private var _started: [[String]] = []
    var started: [[String]] { lock.withLock { _started } }

    func startSession(_ arguments: [String]) throws -> CcaSession {
        try lock.withLock {
            _started.append(arguments)
            guard !sessions.isEmpty else { throw SessionUnsupported() }
            return sessions.removeFirst()
        }
    }
}

/// 测试里会换的一段文字（线程安全）。
final class TextBox: @unchecked Sendable {
    private let lock = NSLock()
    private var _value: String
    init(_ v: String) { _value = v }
    var value: String { lock.withLock { _value } }
    func set(_ v: String) { lock.withLock { _value = v } }
}

final class ScriptedPrompter: Prompter, @unchecked Sendable {
    private let lock = NSLock()
    private var answers: [Bool]
    /// 同意的办法不止一种的：依次选第几种，nil 是不同意
    private var picks: [Int?]
    private var _asked: [ConsentEvent] = []

    init(_ answers: [Bool], picks: [Int?] = []) {
        self.answers = answers
        self.picks = picks
    }

    func choose(_ consent: ConsentEvent) async -> String? {
        lock.withLock {
            _asked.append(consent)
            guard !picks.isEmpty, let at = picks.removeFirst() else { return nil }
            return consent.choices[at].grant
        }
    }

    var asked: [ConsentEvent] { lock.lock(); defer { lock.unlock() }; return _asked }

    func confirm(_ consent: ConsentEvent) async -> Bool {
        lock.withLock {
            _asked.append(consent)
            return answers.isEmpty ? false : answers.removeFirst()
        }
    }
}

final class EventSink: @unchecked Sendable {
    private let lock = NSLock()
    private var _events: [CcaEvent] = []
    var events: [CcaEvent] { lock.lock(); defer { lock.unlock() }; return _events }
    func add(_ e: CcaEvent) { lock.lock(); _events.append(e); lock.unlock() }
}

func consentEvent(_ item: String, _ scope: String, yes: Bool = true) -> CcaEvent {
    .consent(ConsentEvent(item: ConsentItem(rawValue: item), scope: scope, grant: scope.isEmpty ? item : "\(item):\(scope)",
                          title: "需要同意 \(item)", question: "继续吗？", detail: "", severity: .warn, defaultYes: yes))
}

func response(_ code: Int32, _ events: [CcaEvent] = [], stdout: String = "", stderr: String = "") -> CcaResponse {
    CcaResponse(exitCode: code, stdout: Data(stdout.utf8), stderr: Data(stderr.utf8), events: events)
}

let tinyUsage = #"{"version":1,"kind":"usage","generated_at":"2026-11-07T09:00:00Z","generated_epoch":1794042000.0,"accounts":[{"account":"a","key":"a@example.com","source":"none","error":"x","error_code":"port"}],"skipped_api_accounts":[]}"#
let tinyHello = #"{"version":1,"kind":"hello","api":1,"cca_version":"9.9.9","installed":true,"home":"/nonexistent/.cca","tools":{"claude":{"enabled":true,"bin":null},"codex":{"enabled":false,"bin":null}},"gui":{"app":"/Users/me/Applications/cca.app","app_version":null,"staged_version":null}}"#
/// tinyHello 加上提问会话和表单（流程能在 App 里问）
let tinyHelloForms = tinyHello.replacingOccurrences(of: #""api":1"#, with: #""api":1,"prompt":1,"forms":1"#)

/// state_nocodex.json 换上这一份 `config.policy`（nil 写成 null）：看 App 对 3.6.0 以前的 cca 给的几种样子（开着、在等维护者……）
/// 是不是照样不管（3.6.0 起总是关着的那一份，App 不读）
func stateWithPolicy(_ policy: [String: Any]?) -> String {
    var root = (try? JSONSerialization.jsonObject(with: fixture("state_nocodex.json") ?? Data())) as? [String: Any] ?? [:]
    var config = root["config"] as? [String: Any] ?? [:]
    config["policy"] = policy ?? NSNull()
    root["config"] = config
    return String(decoding: (try? JSONSerialization.data(withJSONObject: root)) ?? Data(), as: UTF8.self)
}

final class TriggerSink: @unchecked Sendable {
    private let lock = NSLock()
    private var _items: [CcaWatcher.Trigger] = []
    var items: [CcaWatcher.Trigger] { lock.lock(); defer { lock.unlock() }; return _items }
    func add(_ t: CcaWatcher.Trigger) { lock.lock(); _items.append(t); lock.unlock() }
}

// MARK: AppModel（用演示数据和脚本化的 transport）

@MainActor final class HookLog {
    var opened: [URL] = []
    /// 打开时用的终端（bundle id），和 opened 一一对应。
    var terminals: [String] = []
    /// openInTerminal 回调的结果（模拟终端打不开）。
    var openSucceeds = true
    /// 半自动：打开过的终端（bundle id）。
    var activated: [String] = []
    /// “选文件夹”面板要返回的结果。
    var pickedDirectory: String?
    /// 保存面板、打开面板要返回的结果（nil 是取消）；保存面板先填的文件名、打开面板弹了几次
    var savePath: String?
    var openPath: String?
    var saveNames: [String] = []
    var openAsked = 0
    var installed: [TerminalApp] = [.system]
    var conditions = SystemConditions()
    var urls: [URL] = []
    var copied: [String] = []
    /// 经 copySecret 复制的密文（API key）：不能出现在 copied、提示、读屏里
    var copiedSecrets: [String] = []
    var shown = 0
    var terminated = 0
    var announced: [String] = []
    /// 在 iOS 设备上登录的窗口要做的事
    var phone: [PhoneLoginSignal] = []
}

@MainActor func makeHooks(_ log: HookLog, _ prompter: Prompter) -> AppHooks {
    var h = AppHooks(prompter: prompter,
             openInTerminal: { url, app, done in log.opened.append(url); log.terminals.append(app.id); done(log.openSucceeds) },
             openTerminalApp: { app, done in log.activated.append(app.id); done(log.openSucceeds) },
             systemConditions: { log.conditions },
             installedTerminals: { log.installed }, chooseDirectory: { _ in log.pickedDirectory },
             chooseSaveFile: { log.saveNames.append($0); return log.savePath }, chooseOpenFile: { log.openAsked += 1; return log.openPath },
             openURL: { log.urls.append($0) },
             copy: { log.copied.append($0) }, copySecret: { log.copiedSecrets.append($0) },
             showMainWindow: { log.shown += 1 }, terminate: { log.terminated += 1 },
             announce: { log.announced.append($0) })
    h.chooseBrowserSaveFile = { log.saveNames.append($0); return log.savePath }
    h.chooseBrowserOpenFile = { log.openAsked += 1; return log.openPath }
    h.phoneLogin = { log.phone.append($0) }
    return h
}

/// 演示数据的 transport（不等待，事件立刻交出）；env 可以换文件（CCA_GUI_FIXTURE_APP 之类）。
func fixtureTransport(_ env: [String: String] = [:]) -> FixtureTransport {
    FixtureTransport(directory: fixtureDir, environment: env, stepDelay: 0)
}

/// 测试用的 AppModel：内存里的设置、记录用的 hooks，不找 cca、不碰 UserDefaults。
@MainActor func makeModel(_ transport: Transport, log: HookLog? = nil, prompter: Prompter = ScriptedPrompter([]),
                          appVersion: String = "0.0.0-test", prefs: MemoryPrefs = MemoryPrefs(), scheduler: Scheduler? = nil) -> AppModel {
    AppModel(environment: [:], home: tmpRoot.path, appVersion: appVersion, defaults: prefs,
             hooks: makeHooks(log ?? HookLog(), prompter), transport: transport, scheduler: scheduler)
}

@MainActor func waitUntil(_ timeout: Double = 5, _ cond: () -> Bool) async -> Bool {
    let deadline = Date().addingTimeInterval(timeout)
    while Date() < deadline {
        if cond() { return true }
        try? await Task.sleep(nanoseconds: 20_000_000)
    }
    return cond()
}

// MARK: 提问会话（PROTOCOL 4.6）

final class ScriptedSession: CcaSession, @unchecked Sendable {
    let updates: AsyncStream<SessionUpdate>
    private let continuation: AsyncStream<SessionUpdate>.Continuation
    private let lock = NSLock()
    private var _answers: [[String]] = []
    private var _closed = 0
    private var _stopped = 0

    init() {
        var c: AsyncStream<SessionUpdate>.Continuation!
        updates = AsyncStream(bufferingPolicy: .unbounded) { c = $0 }
        continuation = c
    }

    var answers: [[String]] { lock.withLock { _answers } }
    var closed: Int { lock.withLock { _closed } }
    var stopped: Int { lock.withLock { _stopped } }

    func feed(_ e: CcaEvent) { continuation.yield(.event(e)) }

    func finish(_ code: Int32, stderr: String = "") {
        continuation.yield(.finished(CcaResponse(exitCode: code, stdout: Data(), stderr: Data(stderr.utf8), events: [])))
        continuation.finish()
    }

    func answer(_ lines: [String]) { lock.withLock { _answers.append(lines) } }
    func closeAnswers() { lock.withLock { _closed += 1 } }
    func stop() { lock.withLock { _stopped += 1 } }
}

