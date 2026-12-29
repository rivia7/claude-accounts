import Foundation
import Observation

/// 填到一半的密文：不放进被观察的状态，交给 cca 后马上清掉；打印出来也看不到内容。
final class SecretDrafts: CustomStringConvertible, CustomDebugStringConvertible {
    private var values: [String: String] = [:]

    subscript(id: String) -> String {
        get { values[id] ?? "" }
        set { values[id] = newValue }
    }

    func removeAll() { values.removeAll() }

    var description: String { "<密文>" }
    var debugDescription: String { "<密文>" }
}

/// 一条在 App 里问完的流程（提问会话，PROTOCOL 4.6）：cca 问一页，这里显示一页，答案交回去；问什么、怎么校验、下一步是什么都由 cca 决定。
@MainActor @Observable
final class FlowModel: Identifiable {
    enum Phase: Equatable {
        /// 等 cca（刚开始、答完一页之后）。
        case working
        case asking(AskEvent)
        /// 做完了，但有要提醒的（例如账号加好了，路由器没同步成）。
        case warned(message: String, warnings: [String])
        case failed(Failure)
    }

    enum End: Equatable {
        /// 退出码 0。没有 result 事件表示用户选了不做（比如删除时答“否”）。
        case success(ResultEvent?)
        case cancelled
        /// 这一步要在终端里做（App 弹终端交接）。
        case terminal(TerminalEvent)
    }

    nonisolated let id = UUID()
    let handoff: Handoff
    private(set) var phase: Phase = .working {
        didSet { if phase != oldValue { onMove?(self, oldValue) } }
    }
    /// cca 最新的一行输出（等待时显示）。
    private(set) var output = ""
    /// 在 iOS 设备上登录时手机的实时画面（`screen` 事件）：开着的，或者这次看不了的（带原因）；没有、结束了是 nil。
    private(set) var screen: ScreenEvent?
    /// 看到过手机的画面：现在没有的，是已经结束了
    private(set) var hadPicture = false
    /// 开始等 cca 的时间（等太久时给“停止”按钮）。
    private(set) var workingSince = Date()
    /// 当前这一页的草稿（字段 id → 值），密文不在这里。
    var draft: [String: String] = [:]
    private(set) var filledSecrets: Set<String> = []

    @ObservationIgnored private let secrets = SecretDrafts()
    @ObservationIgnored private let session: CcaSession
    @ObservationIgnored private let onEnd: @MainActor (FlowModel, End) -> Void
    /// 换了一步（现在的在 `phase` 里，给的是换之前的）：在 iOS 设备上登录的据此叫人（AppModel.phoneLoginMoved）
    @ObservationIgnored private let onMove: (@MainActor (FlowModel, Phase) -> Void)?
    /// cca 说做完了什么（“做完了，要提醒”的页面关掉时，App 据此选中新账号）。
    @ObservationIgnored private(set) var result: ResultEvent?
    @ObservationIgnored private var fails: [FailEvent] = []
    @ObservationIgnored private var terminal: TerminalEvent?
    @ObservationIgnored private var cancelled = false

    /// 现在给人看的手机画面。
    var picture: ScreenEvent? { screen?.ws == nil ? nil : screen }

    /// 轮到人在画面里点按、输入（cca 停下来等人验证）；别的时候只能看：cca 那边也拦着（PROTOCOL 4.15）。照 cca 说的（`screen` 事件的 `hands`）：
    /// 画面可能在问的时候才开好。交了答案马上就不是了，不等 cca 再说一声。
    var handsOn: Bool {
        guard case .asking = phase, let p = picture else { return false }
        return p.hands
    }

    /// cca 还在跑：问着、等着，或者停的时候在收尾。做完了要提醒、没做成的只剩那一页话
    var isRunning: Bool {
        switch phase {
        case .working, .asking: return true
        case .warned, .failed: return false
        }
    }

    init(handoff: Handoff, session: CcaSession, onMove: (@MainActor (FlowModel, Phase) -> Void)? = nil,
         onEnd: @escaping @MainActor (FlowModel, End) -> Void) {
        self.handoff = handoff
        self.session = session
        self.onMove = onMove
        self.onEnd = onEnd
        let updates = session.updates
        Task { [self] in
            for await u in updates { handle(u) }
        }
    }

    private func handle(_ u: SessionUpdate) {
        switch u {
        case .event(.ask(let e)):
            if cancelled { return }
            guard e.isDisplayable else {
                // 这个版本的 App 显示不了：不能漏掉问题，取消这次，退回终端（失败页上有按钮）
                session.closeAnswers()
                unreadable = true
                return
            }
            begin(e)
        case .event(.result(let r)): result = r
        case .event(.fail(let f)): fails.append(f)
        case .event(.terminal(let t)): terminal = t
        case .event(.screen(let s)):
            screen = s.ws == nil && s.why == nil ? nil : s
            if s.ws != nil { hadPicture = true }
        case .event: break
        case .output(let line): output = line
        case .finished(let resp): finished(resp)
        }
    }

    @ObservationIgnored private var unreadable = false

    private func begin(_ e: AskEvent) {
        // 还没交答案时 cca 自己换了同一题的一页（边等边干活的页：cca 等着别处的结果时只换了说明）：用户已经改了的选择留着，
        // 在新的一页上还能选的才算。交了答案之后再来的同一题是 cca 重问（带着原因和它给的值），照 cca 的来
        var kept: [String: String] = [:]
        if case .asking(let prev) = phase, prev.q == e.q { kept = draft }
        var d: [String: String] = [:]
        for f in e.fields where f.kind != .secret && f.kind != .confirm && f.kind != .code {
            if let v = kept[f.id], FlowModel.fits(v, f) {
                d[f.id] = v
            } else {
                d[f.id] = f.value.isEmpty ? f.defaultValue : f.value
            }
        }
        draft = d
        secrets.removeAll()
        filledSecrets = []
        phase = .asking(e)
    }

    private func finished(_ resp: CcaResponse) {
        screen = nil
        if cancelled, resp.exitCode != 0 || !handoff.onPhone {
            if handoff.onPhone { onEnd(self, .cancelled) }   // 收完尾了；别的流程取消的时候就算完了
            return
        }
        // 在 iOS 设备上登录的，停的那一下正好登录完了：照做完了算
        if resp.exitCode == 0 {
            if fails.isEmpty {
                onEnd(self, .success(result))
            } else {
                phase = .warned(message: nonEmpty(result?.message) ?? "已完成", warnings: fails.map(\.message))
            }
            return
        }
        if !unreadable, let t = terminal {
            onEnd(self, .terminal(t))
            return
        }
        if !unreadable, fails.last?.code == .cancelled {
            onEnd(self, .cancelled)
            return
        }
        let message = unreadable ? "当前版本的 App 无法显示这一步，可以在终端中完成，或更新 App。"
            : nonEmpty(fails.last?.message) ?? "cca 没有完成（退出码 \(resp.exitCode)）"
        phase = .failed(Failure(reason: .command, code: unreadable ? nil : fails.last?.code, message: message,
                                stderrTail: resp.stderrText.lastLines(12), exitCode: resp.exitCode, tool: nil, key: nil))
    }

    // MARK: 答题

    func secret(_ id: String) -> String { secrets[id] }

    func setSecret(_ id: String, _ value: String) {
        secrets[id] = value
        if value.isEmpty { filledSecrets.remove(id) } else { filledSecrets.insert(id) }
    }

    /// 多选题选中了哪些（答案是空格隔开的 value）。
    func selected(_ id: String) -> Set<String> {
        Set((draft[id] ?? "").split(separator: " ").map(String.init))
    }

    func toggle(_ id: String, _ value: String) {
        var s = selected(id)
        if s.contains(value) { s.remove(value) } else { s.insert(value) }
        draft[id] = s.sorted { (Int($0) ?? 0) < (Int($1) ?? 0) }.joined(separator: " ")
    }

    /// 只拦空着的必填项，别的判断都交给 cca。
    var canSubmit: Bool {
        guard case .asking(let e) = phase, !e.displayOnly else { return false }
        return e.fields.allSatisfy { f in
            switch f.kind {
            case .secret: return f.optional || filledSecrets.contains(f.id)
            case .multi: return selected(f.id).count >= max(f.min ?? 1, f.optional ? 0 : 1)
            case .confirm, .code: return true
            default: return f.optional || !(draft[f.id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            }
        }
    }

    func submit() {
        guard canSubmit, case .asking(let e) = phase else { return }
        send(e, e.fields.filter { $0.kind != .code }.map { f in f.kind == .secret ? secrets[f.id] : draft[f.id] ?? "" })
    }

    /// 回答“是 / 否”的一页。
    func confirm(_ yes: Bool) {
        guard case .asking(let e) = phase, e.confirmField != nil else { return }
        send(e, [yes ? "y" : "n"])
    }

    private func send(_ e: AskEvent, _ values: [String]) {
        let lines = zip(e.fields.filter { $0.kind != .code }, values).map { f, v in "\(e.seq) \(f.id) \(FlowModel.oneLine(v, f.kind))" }
        session.answer(lines)
        secrets.removeAll()
        filledSecrets = []
        draft = [:]
        workingSince = Date()
        phase = .working
    }

    /// 草稿里的值在这个字段上还能用吗（选择题、多选题的值都要是它的选项）。
    nonisolated static func fits(_ value: String, _ f: PromptField) -> Bool {
        let values = Set(f.options.map(\.value))
        switch f.kind {
        case .choice: return value.isEmpty || values.contains(value)
        case .multi: return value.split(separator: " ").allSatisfy { values.contains(String($0)) }
        default: return true
        }
    }

    /// 答案是一行一个字段：换行不能混进去。文字去掉前后的空白，密文原样（中间的换行去掉）。
    nonisolated static func oneLine(_ value: String, _ kind: PromptKind) -> String {
        let s = value.replacingOccurrences(of: "\r", with: "").replacingOccurrences(of: "\n", with: kind == .secret ? "" : " ")
        return kind == .secret ? s : s.trimmingCharacters(in: .whitespaces)
    }

    /// 用户取消（问题挂着的时候）：关掉答案管道，cca 自己退出，什么都不再问。在 iOS 设备上登录的等 cca 退出了才算完（`stopping`）
    func cancel() {
        guard !cancelled else { return }
        cancelled = true
        session.closeAnswers()
        secrets.removeAll()
        guard handoff.onPhone else {
            onEnd(self, .cancelled)
            return
        }
        filledSecrets = []
        draft = [:]
        workingSince = Date()
        stopping = true
        phase = .working
    }

    /// 按了「停止」，在等 cca 收尾：在 iOS 设备上登录的要先给手机锁屏（ProcessTransport.startSession）
    private(set) var stopping = false

    /// 步骤卡住了：停掉进程（结果按失败显示）。在 iOS 设备上登录的随时能停，是用户自己要停的，停好了就是取消了，不算没做成
    func stop() {
        guard !stopping else { return }
        stopping = true
        if handoff.onPhone { cancelled = true }
        session.stop()
    }
}

extension FlowModel: Equatable {
    nonisolated static func == (a: FlowModel, b: FlowModel) -> Bool { a === b }
}
