import Foundation

// 多账号协作（PROTOCOL 9.1 的 `swarm`、`turn`，9.6 的 `cca swarm list|board|route --json`）：几个账号一起做一件事，开协作的会话当领队，用开协作时
// 圈定的账号开队员。App 只显示 cca 给的：哪些会话是一次协作、队员这一轮怎么样了、这台 Mac 上有哪些协作、每次协作的看板、判别器的偏好表；
// 不读 ~/.cca/swarm（看板文件只盯着它变没变），不自己判断状态、不自己判别。

/// 协作里的角色（9.1 `swarm.role`）：领队（开协作的那个会话）、队员（领队开的、没有终端的会话）。
struct SwarmRole: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let lead = SwarmRole(rawValue: "lead")
    static let worker = SwarmRole(rawValue: "worker")
    static let allKnown: [SwarmRole] = [.lead, .worker]
}

/// 队员这一轮怎么样了（9.1 `turn.state`）：刚起来、在干活、做完了（等领队看）、在等你（等用户接进去确认）、出错停下了（`limit` 是额度用完）、
/// 程序退出了。9.6 的 `workers[].state` 另有 `stopped`（被结束了）、`gone`（会话没了）。认不出的当在干活（`shown`）。
struct SwarmTurnState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let starting = SwarmTurnState(rawValue: "starting")
    static let working = SwarmTurnState(rawValue: "working")
    static let done = SwarmTurnState(rawValue: "done")
    static let ask = SwarmTurnState(rawValue: "ask")
    static let failed = SwarmTurnState(rawValue: "failed")
    static let ended = SwarmTurnState(rawValue: "ended")
    static let stopped = SwarmTurnState(rawValue: "stopped")
    static let gone = SwarmTurnState(rawValue: "gone")
    static let allKnown: [SwarmTurnState] = [.starting, .working, .done, .ask, .failed, .ended, .stopped, .gone]

    /// 界面照它说话：认不出的当在干活
    var shown: SwarmTurnState { isKnown ? self : .working }
    /// 队员已经不干活了（程序退出了、被结束了、会话没了）
    var isOver: Bool { [.ended, .stopped, .gone].contains(shown) }
}

/// 会话在哪一次协作里（9.1 的 `swarm`）。编号不是 16 个十六进制字符的解不出来：这个会话当不在协作里。
struct RemoteSwarmTag: Decodable, Sendable, Equatable {
    /// 协作的编号（16 个十六进制字符）：`cca swarm stop|clean` 的参数
    var id: String
    var role: SwarmRole
    /// 队员的名字（小写字母、数字和 -，最多 24 个；领队的是 nil）
    var name: String?

    /// 队员的名字最多几个字（cca 的 `SwarmTag::name_ok`）
    static let nameMax = 24

    var isLead: Bool { role == .lead }
    var short: String { String(id.prefix(8)) }

    enum CodingKeys: String, CodingKey { case id, role, name }

    init(id: String, role: SwarmRole, name: String? = nil) {
        self.id = id
        self.role = role
        self.name = name
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.string(.id), RemoteSwarmTag.idOK(id) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "swarm without a 16-hex id"))
        }
        self.id = id
        role = c.lossy(SwarmRole.self, .role) ?? SwarmRole(rawValue: "")
        name = role == .lead ? nil : nonEmpty(c.string(.name).map { Texts.plainLine($0, max: RemoteSwarmTag.nameMax) })
    }

    /// 协作的编号：16 个十六进制字符
    static func idOK(_ s: String) -> Bool { s.count == 16 && s.allSatisfy(\.isHexDigit) }
}

/// 队员这一轮（9.1 的 `turn`，只有队员有）。
struct RemoteTurn: Decodable, Sendable, Equatable {
    var state: SwarmTurnState
    /// 变成这样的时间
    var atEpoch: Double?
    /// 额度用完了（只在 `failed` 时算）
    var limit: Bool
    /// 里面的程序的退出码（`ended` 时才有）
    var code: Int?

    enum CodingKeys: String, CodingKey {
        case state, limit, code
        case atEpoch = "at_epoch"
    }

    init(state: SwarmTurnState, atEpoch: Double? = nil, limit: Bool = false, code: Int? = nil) {
        self.state = state
        self.atEpoch = atEpoch
        self.limit = limit && state == .failed
        self.code = code
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = c.lossy(SwarmTurnState.self, .state) ?? SwarmTurnState(rawValue: "")
        atEpoch = c.double(.atEpoch)
        limit = c.bool(.limit) == true && state == .failed
        code = state == .ended ? c.int(.code) : nil
    }
}

/// `cca swarm list --json`（PROTOCOL 9.6）：这台 Mac 上的协作，照开的先后（结束了的、还没清的也在）。
struct SwarmsDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "swarms"

    var version: Int?
    var kind: String?
    var generatedEpoch: Double?
    var swarms: [SwarmEntry]

    enum CodingKeys: String, CodingKey {
        case version, kind, swarms
        case generatedEpoch = "generated_epoch"
    }

    init(swarms: [SwarmEntry]) {
        version = 1
        kind = "swarms"
        self.swarms = swarms
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        generatedEpoch = c.double(.generatedEpoch)
        swarms = c.lossyArray(SwarmEntry.self, .swarms) ?? []
    }

    func swarm(_ id: String) -> SwarmEntry? { swarms.first { $0.id == id } }
}

/// 一次协作（9.6 的 `swarms[]`）。
struct SwarmEntry: Decodable, Sendable, Equatable, Identifiable {
    var id: String
    /// 开协作的文件夹
    var dir: String
    /// 它所在的 git 仓库的顶层；不在仓库里是 nil
    var repo: String?
    /// 还在进行（领队还开着）
    var active: Bool
    /// 同时最多几个队员
    var max: Int
    var sinceEpoch: Double?
    var leadTool: ToolID?
    /// 领队的账号（这台 Mac 上的叫法）
    var leadAccount: String
    var workers: [SwarmWorker]
    /// 看板最新一条的编号（0 是还没有）
    var board: Int
    /// 看板文件：App 盯着它（CcaWatcher 的 `swarm`），变了再要 `swarm board --json`；不读它
    var boardFile: String?

    var short: String { String(id.prefix(8)) }
    /// 还在的队员（程序没退出、没被结束）
    var liveWorkers: [SwarmWorker] { workers.filter { !$0.state.isOver } }

    enum CodingKeys: String, CodingKey {
        case id, dir, repo, active, max, lead, workers, board
        case sinceEpoch = "since_epoch"
        case boardFile = "board_file"
    }

    private struct Lead: Decodable {
        var tool: ToolID?
        var account: String?
        enum CodingKeys: String, CodingKey { case tool, account }
        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            tool = c.lossy(ToolID.self, .tool)
            account = c.string(.account)
        }
    }

    init(id: String, dir: String, repo: String?, active: Bool, max: Int, sinceEpoch: Double?, leadTool: ToolID?, leadAccount: String,
         workers: [SwarmWorker], board: Int = 0, boardFile: String? = nil) {
        self.id = id
        self.dir = dir
        self.repo = repo
        self.active = active
        self.max = max
        self.sinceEpoch = sinceEpoch
        self.leadTool = leadTool
        self.leadAccount = leadAccount
        self.workers = workers
        self.board = Swift.max(board, 0)
        self.boardFile = boardFile
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.string(.id), RemoteSwarmTag.idOK(id) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "swarm without a 16-hex id"))
        }
        self.id = id
        dir = c.string(.dir) ?? ""
        repo = nonEmpty(c.string(.repo))
        active = c.bool(.active) ?? false
        max = Swift.max(c.int(.max) ?? 0, 0)
        sinceEpoch = c.double(.sinceEpoch)
        let lead = c.lossy(Lead.self, .lead)
        leadTool = lead?.tool
        leadAccount = lead?.account ?? ""
        workers = c.lossyArray(SwarmWorker.self, .workers) ?? []
        board = Swift.max(c.int(.board) ?? 0, 0)
        boardFile = nonEmpty(c.string(.boardFile)).flatMap { $0.hasPrefix("/") ? $0 : nil }
    }
}

/// 一个队员（9.6 的 `workers[]`）。
struct SwarmWorker: Decodable, Sendable, Equatable, Identifiable {
    /// 队员的名字（一次协作里不重名）
    var name: String
    var tool: ToolID?
    /// 哪个账号（这台 Mac 上的叫法）
    var account: String
    var state: SwarmTurnState
    /// 额度用完了（只在 `failed` 时算）
    var limit: Bool
    /// 它的会话的 id（9.1 的 `sessions[].id`）
    var sid: String
    /// 它的分支；不在 git 仓库里的协作是 nil
    var branch: String?
    /// 它改文件的文件夹（worktree）
    var dir: String
    var sinceEpoch: Double?
    /// 领队给它的模型（nil 是照那个工具自己的默认）
    var model: String?
    /// 判别器给这件活归的类（nil：旧的记录）
    var kind: SwarmKind?

    var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name, tool, account, state, limit, sid, branch, dir, model, kind
        case sinceEpoch = "since_epoch"
    }

    init(name: String, tool: ToolID?, account: String, state: SwarmTurnState, limit: Bool = false, sid: String, branch: String?, dir: String,
         sinceEpoch: Double? = nil, model: String? = nil, kind: SwarmKind? = nil) {
        self.name = name
        self.tool = tool
        self.account = account
        self.state = state
        self.limit = limit && state == .failed
        self.sid = sid
        self.branch = branch
        self.dir = dir
        self.sinceEpoch = sinceEpoch
        self.model = model
        self.kind = kind
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let name = nonEmpty(c.string(.name)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "swarm worker without a name"))
        }
        self.name = Texts.plainLine(name, max: RemoteSwarmTag.nameMax)
        tool = c.lossy(ToolID.self, .tool)
        account = c.string(.account) ?? ""
        state = c.lossy(SwarmTurnState.self, .state) ?? SwarmTurnState(rawValue: "")
        limit = c.bool(.limit) == true && state == .failed
        sid = c.string(.sid) ?? ""
        branch = nonEmpty(c.string(.branch))
        dir = c.string(.dir) ?? ""
        sinceEpoch = c.double(.sinceEpoch)
        model = nonEmpty(c.string(.model).map { Texts.plainLine($0, max: SwarmBoardEntry.modelMax) })
        kind = nonEmpty(c.string(.kind)).map(SwarmKind.init(rawValue:))
    }
}

/// 判别器给活归的类（PROTOCOL 9.6「判别器」、`workers[].kind`）：改代码跑测试、只读代码、纯文字、要联网查、看图、推理。界面上只显示认得的
/// （说法是 cca 给的 `text`）。
struct SwarmKind: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let code = SwarmKind(rawValue: "code")
    static let review = SwarmKind(rawValue: "review")
    static let text = SwarmKind(rawValue: "text")
    static let research = SwarmKind(rawValue: "research")
    static let vision = SwarmKind(rawValue: "vision")
    static let reason = SwarmKind(rawValue: "reason")
    static let allKnown: [SwarmKind] = [.code, .review, .text, .research, .vision, .reason]
}

/// 看板上的一条是什么（9.6 的 `entries[].kind`）：领队派的活、队员这一轮停下时 cca 贴的结果、判别器的结论、成员自己贴的。认不出的当贴的（`shown`）。
struct SwarmBoardKind: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let task = SwarmBoardKind(rawValue: "task")
    static let result = SwarmBoardKind(rawValue: "result")
    static let route = SwarmBoardKind(rawValue: "route")
    static let post = SwarmBoardKind(rawValue: "post")
    static let allKnown: [SwarmBoardKind] = [.task, .result, .route, .post]

    /// 界面照它说话：认不出的当贴的
    var shown: SwarmBoardKind { isKnown ? self : .post }
}

/// `cca swarm board <协作> --json`（PROTOCOL 9.6）：一次协作的看板，照编号的先后（最多 200 条：多了给最新的，`more` 是没给的条数）。
struct SwarmBoardDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "swarm_board"

    var version: Int?
    var kind: String?
    var id: String
    /// 最新一条的编号（0 是还没有）
    var latest: Int
    /// 更早的、没给的有几条
    var more: Int
    var entries: [SwarmBoardEntry]

    enum CodingKeys: String, CodingKey { case version, kind, id, latest, more, entries }

    init(id: String, latest: Int, more: Int = 0, entries: [SwarmBoardEntry]) {
        version = 1
        kind = "swarm_board"
        self.id = id
        self.latest = latest
        self.more = more
        self.entries = entries
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        id = c.string(.id) ?? ""
        entries = (c.lossyArray(SwarmBoardEntry.self, .entries) ?? []).sorted { $0.n < $1.n }
        latest = Swift.max(c.int(.latest) ?? 0, entries.last?.n ?? 0)
        more = Swift.max(c.int(.more) ?? 0, 0)
    }
}

/// `cca swarm board <协作> --entry <N> --json`：一条和它的全文（`entry.fullText`）。
struct SwarmBoardEntryDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "swarm_board_entry"

    var version: Int?
    var kind: String?
    var id: String
    var entry: SwarmBoardEntry?

    enum CodingKeys: String, CodingKey { case version, kind, id, entry }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        id = c.string(.id) ?? ""
        entry = c.lossy(SwarmBoardEntry.self, .entry)
    }
}

/// 看板上的一条（9.6 的 `entries[]`）。字里只有成员的名字、程序名和模型名，没有账号、邮箱。
struct SwarmBoardEntry: Decodable, Sendable, Equatable, Identifiable {
    /// 编号（从 1 起）
    var n: Int
    var atEpoch: Double?
    /// 谁贴的：`lead` 或者队员的名字
    var by: String
    /// 贴的那个会话的工具、模型（不知道是 nil）
    var tool: ToolID?
    var model: String?
    var kind: SwarmBoardKind
    /// 给谁（nil 是大家）：`lead` 或者队员的名字
    var to: String?
    /// 一行，最多 200 个字
    var text: String
    /// 另存了全文（`--entry` 要）
    var full: Bool
    /// 给人看的叫法：领队是 `lead`，队员是名字加程序名、模型
    var who: String
    /// 全文（只有 `--entry` 的那一份有）
    var fullText: String?

    /// 领队在看板上的名字
    static let lead = "lead"
    /// 一行最多几个字、全文最多显示几个字（cca 存的最多 64 KB）、模型名最多几个字
    static let textMax = 200, fullMax = 65536, modelMax = 64

    var id: Int { n }
    var byLead: Bool { by == SwarmBoardEntry.lead }

    enum CodingKeys: String, CodingKey {
        case n, by, tool, model, kind, to, text, full, who
        case atEpoch = "at_epoch"
        case fullText = "full_text"
    }

    init(n: Int, atEpoch: Double? = nil, by: String, tool: ToolID? = nil, model: String? = nil, kind: SwarmBoardKind, to: String? = nil,
         text: String, full: Bool = false, who: String? = nil, fullText: String? = nil) {
        self.n = n
        self.atEpoch = atEpoch
        self.by = by
        self.tool = tool
        self.model = model
        self.kind = kind
        self.to = to
        self.text = text
        self.full = full
        self.who = who ?? by
        self.fullText = fullText
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let n = c.int(.n), n >= 1 else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "board entry without a number"))
        }
        self.n = n
        atEpoch = c.double(.atEpoch)
        by = Texts.plainLine(c.string(.by) ?? "", max: RemoteSwarmTag.nameMax)
        tool = c.lossy(ToolID.self, .tool).flatMap { $0.rawValue.isEmpty ? nil : $0 }
        model = nonEmpty(c.string(.model).map { Texts.plainLine($0, max: SwarmBoardEntry.modelMax) })
        kind = c.lossy(SwarmBoardKind.self, .kind) ?? SwarmBoardKind(rawValue: "")
        to = nonEmpty(c.string(.to).map { Texts.plainLine($0, max: RemoteSwarmTag.nameMax) })
        text = Texts.plainLine(c.string(.text) ?? "", max: SwarmBoardEntry.textMax)
        full = c.bool(.full) == true
        who = nonEmpty(c.string(.who).map { Texts.plainLine($0, max: 80) }) ?? by
        fullText = c.string(.fullText).map { String($0.prefix(SwarmBoardEntry.fullMax)) }
    }
}

/// `cca swarm route --show --json`（PROTOCOL 9.6「判别器」）：偏好表。每一类按先后列模型（空的是不排先后），`choices` 是能选的模型。
struct SwarmRouteDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "swarm_route"

    var version: Int?
    var kind: String?
    /// 用的是用户改过的那一份（false：cca 默认的）
    var custom: Bool
    /// cca 默认的那一份哪天定的
    var defaultSince: String?
    /// config.json 里设了外部判别器（只能在终端里设）
    var judge: Bool
    var kinds: [SwarmRouteKind]
    var choices: [SwarmRouteChoice]

    enum CodingKeys: String, CodingKey {
        case version, kind, custom, judge, kinds, choices
        case defaultSince = "default_since"
    }

    init(custom: Bool, defaultSince: String?, judge: Bool, kinds: [SwarmRouteKind], choices: [SwarmRouteChoice]) {
        version = 1
        kind = "swarm_route"
        self.custom = custom
        self.defaultSince = defaultSince
        self.judge = judge
        self.kinds = kinds
        self.choices = choices
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        custom = c.bool(.custom) == true
        defaultSince = nonEmpty(c.string(.defaultSince))
        judge = c.bool(.judge) == true
        kinds = c.lossyArray(SwarmRouteKind.self, .kinds) ?? []
        choices = c.lossyArray(SwarmRouteChoice.self, .choices) ?? []
    }

    /// 界面上列的：认得的类（照 cca 给的先后）
    var shownKinds: [SwarmRouteKind] { kinds.filter(\.kind.isKnown) }
    func kind(_ k: SwarmKind) -> SwarmRouteKind? { kinds.first { $0.kind == k } }
}

/// 偏好表的一类（9.6 的 `kinds[]`）。
struct SwarmRouteKind: Decodable, Sendable, Equatable, Identifiable {
    var kind: SwarmKind
    /// 给人看的说法（cca 给的）
    var text: String
    /// 先后列的模型；空的是不排先后
    var models: [SwarmRouteChoice]

    var id: String { kind.rawValue }

    enum CodingKeys: String, CodingKey { case kind, text, models }

    init(kind: SwarmKind, text: String, models: [SwarmRouteChoice]) {
        self.kind = kind
        self.text = text
        self.models = models
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = c.lossy(SwarmKind.self, .kind) ?? SwarmKind(rawValue: "")
        text = Texts.plainLine(c.string(.text) ?? "", max: 40)
        models = c.lossyArray(SwarmRouteChoice.self, .models) ?? []
    }
}

/// 一个模型（9.6 的 `models[]`、`choices[]`）：哪种工具的哪个模型，`label` 原样显示（「Claude Code · Opus」）。
struct SwarmRouteChoice: Decodable, Sendable, Hashable, Identifiable {
    var tool: ToolID
    var model: String
    var label: String

    /// `swarm route --set` 里的写法：`工具:模型`
    var spec: String { "\(tool.rawValue):\(model)" }
    var id: String { spec }

    /// 一类最多排几个（和手机的 MANAGE `swarm_route` 一样）
    static let max = 8

    enum CodingKeys: String, CodingKey { case tool, model, label }

    init(tool: ToolID, model: String, label: String) {
        self.tool = tool
        self.model = model
        self.label = label
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let tool = nonEmpty(c.string(.tool)), let model = nonEmpty(c.string(.model)), SwarmRouteChoice.modelOK(model) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "route model without a tool or a model"))
        }
        self.tool = ToolID(rawValue: tool)
        self.model = model
        label = nonEmpty(c.string(.label).map { Texts.plainLine($0, max: 64) }) ?? model
    }

    /// 模型名能不能交给 cca（和 cca 的 `template::model_ok` 一样：最多 64 个字，前后没有空白、不以 `-` 开头，没有控制字符；`--set` 拿逗号分开几个，
    /// 带逗号的也不行）
    static func modelOK(_ m: String) -> Bool {
        let u = m.unicodeScalars
        guard let f = u.first, let l = u.last, u.count <= 64, f != "-", !f.properties.isWhitespace, !l.properties.isWhitespace else { return false }
        return !u.contains { $0 == "," || $0.properties.generalCategory == .control || $0.properties.generalCategory == .format }
    }
}
