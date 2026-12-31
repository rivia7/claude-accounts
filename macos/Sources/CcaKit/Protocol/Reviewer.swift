import Foundation

/// 并行评审请哪个账号、用什么模型（PROTOCOL 2.2 的 `config.reviewer`、`config.reviewers` 的一份；`cca [codex|agy] reviewer`）：一种工具的会话每做完
/// 一轮，请另一种工具的这个账号在旁边看一遍（Claude Code 的会话请 ChatGPT、Gemini，Codex 的请 Claude、Gemini，Antigravity 的请 Claude、ChatGPT）。
/// 关着时几项都是 nil
struct ReviewerSetting: Decodable, Sendable, Equatable {
    /// 哪种工具的账号；关着是 nil（cca 写 null）
    var tool: ToolID?
    /// 账号的 `id`（账号目录名）：改别名不变
    var id: String?
    /// 账号表的键、显示的名字；选的账号不在账号表里了时是 nil
    var key: String?
    var name: String?
    /// 现在用的模型、思考强度、快速模式
    var knobs: ReviewerKnobs
    /// 没另外设过时用的
    var usual: ReviewerKnobs
    /// 能换成哪些；关着、旧版 cca 没有时是 nil（设置里不给这几项）。第三方 API 账号的 `models` 是空的（不知道它有哪些）
    var choices: RemoteTemplateChoices?

    enum CodingKeys: String, CodingKey {
        case tool, id, key, name, choices
        case usual = "default"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        tool = c.string(.tool).flatMap { $0.isEmpty ? nil : ToolID(rawValue: $0) }
        id = c.string(.id)
        key = c.string(.key)
        name = c.string(.name)
        knobs = (try? ReviewerKnobs(from: decoder)) ?? ReviewerKnobs()
        usual = c.lossy(ReviewerKnobs.self, .usual) ?? ReviewerKnobs()
        choices = c.lossy(RemoteTemplateChoices.self, .choices)
    }

    /// 设置里现在选着的那一项
    var choice: ReviewerChoice {
        guard let tool, let id, !id.isEmpty else { return .off }
        return .account(tool, id: id)
    }

    /// 「模型」的选项：cca 给的几个，现在用的不在里面时（在终端里设的别的）也列上
    var models: [String] {
        var out = choices?.models ?? []
        for m in [knobs.model, usual.model].compactMap({ $0 }) where !out.contains(m) { out.append(m) }
        return out
    }
}

/// 评审用的模型、思考强度、快速模式。model、effort 是 nil：照账号自己的设置（第三方 API 账号没另外设过的）
struct ReviewerKnobs: Decodable, Sendable, Equatable {
    var model: String?
    var effort: String?
    var fast = false

    enum CodingKeys: String, CodingKey { case model, effort, fast }

    init(model: String? = nil, effort: String? = nil, fast: Bool = false) {
        self.model = model
        self.effort = effort
        self.fast = fast
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        model = nonEmpty(c.string(.model))
        effort = nonEmpty(c.string(.effort))
        fast = c.bool(.fast) ?? false
    }

    /// 换了这一项以后的；改回默认的照 usual
    func with(_ k: ReviewerKnob, usual: ReviewerKnobs) -> ReviewerKnobs {
        var out = self
        switch k {
        case .model(let m): out.model = m ?? usual.model
        case .effort(let e): out.effort = e ?? usual.effort
        case .fast(let f): out.fast = f ?? usual.fast
        }
        return out
    }
}

/// 换一项（`cca reviewer --model …` 这些）；nil 是改回默认的
enum ReviewerKnob: Hashable, Sendable {
    case model(String?)
    case effort(String?)
    case fast(Bool?)

    /// `cca reviewer` 后面的。不带账号：关着的时候 cca 不收，不会顺带打开
    var arguments: [String] {
        switch self {
        case .model(let m): return ["--model", m ?? "default"]
        case .effort(let e): return ["--effort", e ?? "default"]
        case .fast(let f): return ["--fast", f.map { $0 ? "on" : "off" } ?? "default"]
        }
    }
}

/// 设置里「评审账号」的一个选项
enum ReviewerChoice: Hashable, Sendable {
    case off
    /// 哪种工具的哪个账号（账号的 `id`）
    case account(ToolID, id: String)

    /// `cca reviewer` 后面那个参数
    var argument: String {
        switch self {
        case .off: return "off"
        case .account(let t, let id): return "\(t.rawValue):\(id)"
        }
    }
}

// MARK: - 评过的会话（reviews）

/// 一次评审的结果（`reviews[].by[].rounds[].result`、`cost_sessions[].reviewed.last`）
struct ReviewResult: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ok = ReviewResult(rawValue: "ok")
    /// 有确凿的问题
    static let found = ReviewResult(rawValue: "found")
    /// 只有待核实的
    static let suspect = ReviewResult(rawValue: "suspect")
    /// 没评成
    static let failed = ReviewResult(rawValue: "failed")
    static let allKnown: [ReviewResult] = [.ok, .found, .suspect, .failed]
}

/// `reviews[]`（PROTOCOL 2.2）：并行评审评过的一个会话（三种工具的都有），和请过的评审。「会话与评审」页的「评审导图」
struct ReviewedSession: Decodable, Sendable, Equatable, Identifiable {
    /// 哪种工具的会话（4.1.6 起；旧版 cca 没有这一项：都是 Claude Code 的）
    var tool: ToolID
    /// 会话 id：Claude Code 的会话 id、Codex 的 thread id、Antigravity 的对话 id
    var session: String
    /// 内容简介；还没有标题的是 nil
    var topic: String?
    var cwd: String?
    /// 会话用的账号在 `tool` 的账号表里的键；不在账号表里了是 nil，`name` 是那时的名字
    var account: String?
    var name: String?
    /// 最后一次评审
    var atEpoch: Double
    /// 请过的评审，一个对话一项，先请的在前
    var by: [ReviewTalk]
    /// 续接它时用哪个账号；续接不了的是 nil（旧版 cca 没有这一项）
    var resume: SessionResume?

    /// 和会话用量里的编号一样（CostSession.id）：`工具:会话 id`
    var id: String { tool.rawValue + ":" + session }

    enum CodingKeys: String, CodingKey {
        case tool, session, topic, cwd, account, name, by, resume
        case atEpoch = "at_epoch"
    }

    /// 没有会话编号、时间的，一个评审都没有的：这一项不要
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let tool = nonEmpty(c.string(.tool)).map(ToolID.init(rawValue:)) ?? .claude
        guard let s = nonEmpty(c.string(.session)), let at = c.double(.atEpoch), let by = c.lossyArray(ReviewTalk.self, .by), !by.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "review without session/at_epoch/by"))
        }
        self.tool = tool
        session = s
        topic = nonEmpty(c.string(.topic))
        cwd = nonEmpty(c.string(.cwd))
        account = nonEmpty(c.string(.account))
        name = nonEmpty(c.string(.name))
        atEpoch = at
        self.by = by
        resume = c.lossy(SessionResume.self, .resume)
    }
}

/// `reviews[].by[]`：评审的一个对话（换了账号、对话太长换一个新的，各是一项）
struct ReviewTalk: Decodable, Sendable, Equatable {
    var tool: ToolID
    /// 账号在这个工具的账号表里的键；不在了是 nil，`name` 是那时的名字
    var account: String?
    var name: String?
    /// 对话的编号（会话用量里的会话是它）；没开成对话的是 nil
    var session: String?
    var model: String?
    var effort: String?
    var fast: Bool
    /// 一共评了几次、几次有问题；`rounds` 只有最后的几次，先评的在前
    var count: Int
    var found: Int
    var rounds: [ReviewRound]

    enum CodingKeys: String, CodingKey { case tool, account, name, session, model, effort, fast, count, found, rounds }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let tool = c.lossy(ToolID.self, .tool) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "review talk without tool"))
        }
        self.tool = tool
        account = nonEmpty(c.string(.account))
        name = nonEmpty(c.string(.name))
        session = nonEmpty(c.string(.session))
        model = nonEmpty(c.string(.model))
        effort = nonEmpty(c.string(.effort))
        fast = c.bool(.fast) ?? false
        rounds = c.lossyArray(ReviewRound.self, .rounds) ?? []
        count = max(c.int(.count) ?? 0, rounds.count)
        found = min(max(c.int(.found) ?? 0, 0), count)
    }

    /// 会话用量里的编号（CostSession.id）
    var sessionID: String? { session.map { tool.rawValue + ":" + $0 } }
}

/// `reviews[].by[].rounds[]`：一次
struct ReviewRound: Decodable, Sendable, Equatable {
    /// 什么时候评完的、用了多久（秒）
    var atEpoch: Double
    var secs: Double
    var result: ReviewResult
    /// 确凿的几条、待核实的几条
    var confirmed: Int
    var suspects: Int

    enum CodingKeys: String, CodingKey {
        case secs, result, confirmed, suspects
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let at = c.double(.atEpoch), let r = c.lossy(ReviewResult.self, .result) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "review round without at_epoch/result"))
        }
        atEpoch = at
        result = r
        secs = max(c.double(.secs) ?? 0, 0)
        confirmed = max(c.int(.confirmed) ?? 0, 0)
        suspects = max(c.int(.suspects) ?? 0, 0)
    }
}

/// `cost_sessions[].reviewed`：这个会话请别的账号评过几次、几次有问题、最后一次怎样（4.1.6 起三种工具的会话都可能有）
struct CostSessionReviewed: Decodable, Sendable, Equatable {
    var count: Int
    var found: Int
    var last: ReviewResult
    var atEpoch: Double?

    enum CodingKeys: String, CodingKey {
        case count, found, last
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let n = c.int(.count), n > 0, let last = c.lossy(ReviewResult.self, .last) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "reviewed without count/last"))
        }
        count = n
        found = min(max(c.int(.found) ?? 0, 0), n)
        self.last = last
        atEpoch = c.double(.atEpoch)
    }
}

/// `cost_sessions[].review_of`：这是评审自己的对话，评的是哪个会话
struct CostSessionReviewOf: Decodable, Sendable, Equatable {
    /// 被评审的会话是哪种工具的（4.1.6 起；旧版 cca 没有这一项：Claude Code 的）
    var tool: ToolID
    var session: String
    var topic: String?

    /// 被评审的那个会话在会话用量、导图里的编号（CostSession.id、ReviewedSession.id）
    var id: String { tool.rawValue + ":" + session }

    enum CodingKeys: String, CodingKey { case tool, session, topic }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let s = nonEmpty(c.string(.session)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "review_of without session"))
        }
        tool = nonEmpty(c.string(.tool)).map(ToolID.init(rawValue:)) ?? .claude
        session = s
        topic = nonEmpty(c.string(.topic))
    }
}
