import Foundation

// 多账号协作在「远程会话」页（PROTOCOL 9.1、9.6）：可以接入的会话里同一次协作的放在一起（领队在前，队员挂在下面）；「协作」一节列这台 Mac 上的协作
// （`cca swarm list --json`）；「开协作…」的弹层（SwarmDraft）填好了交给终端（`cca [codex] swarm @领队 --allow … --max N`）。

/// 最近一次查到的这台 Mac 上的协作（只在内存里）
struct SwarmsSnapshot: Equatable, Sendable {
    var doc: SwarmsDoc?
    /// 最近一次没查成的原因；查成了是 nil（上次查到的照样显示）
    var error: String?
}

/// 「可以接入的会话」里一台机器的一行：一个会话，或者一次协作（领队在前，队员挂在下面）。
enum RemoteRow: Identifiable, Equatable {
    case session(RemoteSession)
    case swarm(RemoteSwarmGroup)

    var id: String {
        switch self {
        case .session(let s): return s.id
        case .swarm(let g): return "swarm:" + g.id
        }
    }

    /// 一台机器的会话（已经照拖出来的先后排好）分成行：同一次协作的放在一起，排在领队的位置（领队不在列表里时：第一个队员的位置）；
    /// 队员之间照原来的先后。不在协作里的照旧一个一行
    static func rows(_ sessions: [RemoteSession]) -> [RemoteRow] {
        var groups: [String: RemoteSwarmGroup] = [:]
        for s in sessions {
            if let tag = s.swarm { groups[tag.id, default: RemoteSwarmGroup(id: tag.id)].add(s) }
        }
        var out: [RemoteRow] = []
        for s in sessions {
            guard let tag = s.swarm, let g = groups[tag.id] else {
                out.append(.session(s))
                continue
            }
            if s.id == (g.lead ?? g.workers.first)?.id { out.append(.swarm(g)) }
        }
        return out
    }

    /// 能拖着排的那几个（不在协作里的会话、协作的领队：领队带着它的队员一起挪；队员不单独挪）
    static func movable(_ rows: [RemoteRow]) -> [RemoteSession] {
        rows.compactMap { row in
            switch row {
            case .session(let s): return s
            case .swarm(let g): return g.lead
            }
        }
    }
}

/// 一次协作在「可以接入的会话」里的那一块：领队（它不在远程会话里时没有）和队员。
struct RemoteSwarmGroup: Equatable, Identifiable {
    /// 协作的编号
    let id: String
    var lead: RemoteSession?
    var workers: [RemoteSession] = []

    var short: String { String(id.prefix(8)) }
    /// 这台 Mac 上的协作（能结束整个协作：`cca swarm stop` 只在开协作的机器上）
    var isLocal: Bool { (lead ?? workers.first)?.isLocal ?? false }

    mutating func add(_ s: RemoteSession) {
        if s.swarm?.isLead == true, lead == nil {
            lead = s
        } else {
            workers.append(s)
        }
    }

    /// 队员里这一轮是这个样子的有几个
    func count(_ state: SwarmTurnState) -> Int { workers.filter { ($0.turn?.state ?? .working).shown == state }.count }
}

/// 「开协作…」弹层里填的东西（这套工具链里 @State 用不了：放在被观察的对象里）。填好了交给终端：cca 在终端里说明这次协作、问同意，
/// 同意了领队在那个终端里开始（领队是交互会话，要一个终端）。
@MainActor @Observable
final class SwarmDraft: Identifiable {
    nonisolated let id = UUID()
    /// 领队用哪种工具（Claude Code、Codex；Antigravity 当不了领队）
    var leadTool: ToolID
    /// 领队的账号（账号表的键）
    var leadKey: String?
    /// 在哪个文件夹里开（绝对路径）；还没选是空的
    var dir: String
    /// 圈给队员用的账号：「工具:账号的编号」（state 里账号的 `id`）
    var allow: Set<String> = []
    /// 同时最多几个队员
    var max: Int
    /// 领队的会话打开并行评审（要 `AppModel.sessionReviewer`）：每次打开弹层都是关着的，不记
    var review = false

    /// 默认、最多几个队员（cca 的 `MAX_DEFAULT`、`MAX_LIMIT`）
    static let maxDefault = 4
    static let maxLimit = 8

    init(leadTool: ToolID, leadKey: String?, dir: String, max: Int = SwarmDraft.maxDefault) {
        self.leadTool = leadTool
        self.leadKey = leadKey
        self.dir = dir
        self.max = max
    }

    /// 圈定的一个账号在 `--allow` 里的写法
    static func spec(_ a: Account) -> String? { a.accountID.map { "\(a.tool.rawValue):\($0)" } }

    func isAllowed(_ a: Account) -> Bool { SwarmDraft.spec(a).map { allow.contains($0) } ?? false }

    func setAllowed(_ a: Account, _ on: Bool) {
        guard let s = SwarmDraft.spec(a) else { return }
        if on { allow.insert(s) } else { allow.remove(s) }
    }

    /// 是不是领队自己的账号（不能当队员）
    func isLead(_ a: Account) -> Bool { a.tool == leadTool && a.key == leadKey }

    /// 换了领队：领队自己的账号不再圈给队员
    func pickLead(_ a: Account?) {
        leadTool = a?.tool ?? leadTool
        leadKey = a?.key
        if let s = a.flatMap(SwarmDraft.spec) { allow.remove(s) }
    }

    /// 给 cca 的 `--allow`：照工具、账号的编号排好（同样的几个账号每次一样，cca 算同意的范围不看先后）
    var allowList: [String] { allow.sorted() }

    /// 领队、文件夹选好了，至少圈了一个账号，上限在 1 到 8 之间
    var canStart: Bool { leadKey != nil && !dir.isEmpty && !allow.isEmpty && (1...SwarmDraft.maxLimit).contains(max) }
}

extension SwarmDraft: Equatable {
    nonisolated static func == (a: SwarmDraft, b: SwarmDraft) -> Bool { a === b }
}

/// 「看板」弹层看的那一次协作（PROTOCOL 9.6 的 `swarm board`；这套工具链里 @State 用不了：放在被观察的对象里）。只读：人在 App 里只看、不贴，
/// 要说的跟领队说。开着的时候看板文件变了（CcaWatcher 的 swarm）再要一次。
@MainActor @Observable
final class SwarmBoardModel: Identifiable {
    nonisolated let id = UUID()
    /// 协作的编号
    let swarm: String
    /// 开协作的文件夹（标题里写；不知道是 nil）
    var dir: String?
    var doc: SwarmBoardDoc?
    /// 最近一次没查成的原因（上次查到的照样显示）
    var error: String?
    var loading = false
    /// 查着的时候看板又变了：查完再查一次
    var again = false
    /// 展开了全文的：编号 → 全文
    var opened: [Int: String] = [:]
    /// 正在要全文的
    var fetching: Set<Int> = []
    /// 全文没要到的原因
    var fullErrors: [Int: String] = [:]

    init(swarm: String, dir: String?) {
        self.swarm = swarm
        self.dir = dir
    }

    var short: String { String(swarm.prefix(8)) }
}

extension SwarmBoardModel: Equatable {
    nonisolated static func == (a: SwarmBoardModel, b: SwarmBoardModel) -> Bool { a === b }
}

/// 「判别器…」弹层（PROTOCOL 9.6 的 `swarm route --show|--set|--reset`）：偏好表，一次改一类（改成的先后在 picked 里，保存了才交给 cca）。
@MainActor @Observable
final class SwarmRouteDraft: Identifiable {
    nonisolated let id = UUID()
    var doc: SwarmRouteDoc?
    /// 最近一次没查成、没改成的原因
    var error: String?
    var loading = false
    /// 正在交给 cca（保存、回到默认）
    var saving = false
    /// 正在改的那一类（nil 是没在改）
    var editing: SwarmKind?
    /// 改成的先后
    var picked: [SwarmRouteChoice] = []

    init() {}

    /// 开始改一类：照现在的先后
    func edit(_ k: SwarmRouteKind) {
        editing = k.kind
        picked = k.models
        error = nil
    }

    func cancel() {
        editing = nil
        picked = []
    }

    /// 还能加的（这一类没排上的；照 cca 给的先后）
    var addable: [SwarmRouteChoice] { (doc?.choices ?? []).filter { !picked.contains($0) } }
    var canAdd: Bool { picked.count < SwarmRouteChoice.max && !addable.isEmpty }

    func add(_ c: SwarmRouteChoice) {
        guard canAdd, !picked.contains(c) else { return }
        picked.append(c)
    }

    func remove(_ c: SwarmRouteChoice) { picked.removeAll { $0 == c } }

    /// 往前（by < 0）、往后挪一格
    func move(_ c: SwarmRouteChoice, by d: Int) {
        guard let i = picked.firstIndex(of: c) else { return }
        let j = i + d
        guard picked.indices.contains(j) else { return }
        picked.swapAt(i, j)
    }

    /// 和现在的不一样（才能保存）
    var changed: Bool {
        guard let k = editing, let now = doc?.kind(k) else { return false }
        return now.models != picked
    }

    /// 给 cca 的 `--set` 后面那几个
    var specs: [String] { picked.map(\.spec) }
}

extension SwarmRouteDraft: Equatable {
    nonisolated static func == (a: SwarmRouteDraft, b: SwarmRouteDraft) -> Bool { a === b }
}
