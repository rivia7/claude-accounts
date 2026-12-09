import Foundation

// 多账号协作（PROTOCOL 9.1 的 `swarm`、`turn`，9.6 的 `cca swarm list --json`）：几个账号一起做一件事，开协作的会话当领队，用开协作时圈定的
// 账号开队员。App 只显示 cca 给的：哪些会话是一次协作、队员这一轮怎么样了、这台 Mac 上有哪些协作；不读 ~/.cca/swarm，不自己判断状态。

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

    var short: String { String(id.prefix(8)) }
    /// 还在的队员（程序没退出、没被结束）
    var liveWorkers: [SwarmWorker] { workers.filter { !$0.state.isOver } }

    enum CodingKeys: String, CodingKey {
        case id, dir, repo, active, max, lead, workers
        case sinceEpoch = "since_epoch"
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
         workers: [SwarmWorker]) {
        self.id = id
        self.dir = dir
        self.repo = repo
        self.active = active
        self.max = max
        self.sinceEpoch = sinceEpoch
        self.leadTool = leadTool
        self.leadAccount = leadAccount
        self.workers = workers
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

    var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name, tool, account, state, limit, sid, branch, dir
        case sinceEpoch = "since_epoch"
    }

    init(name: String, tool: ToolID?, account: String, state: SwarmTurnState, limit: Bool = false, sid: String, branch: String?, dir: String,
         sinceEpoch: Double? = nil) {
        self.name = name
        self.tool = tool
        self.account = account
        self.state = state
        self.limit = limit && state == .failed
        self.sid = sid
        self.branch = branch
        self.dir = dir
        self.sinceEpoch = sinceEpoch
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
    }
}
