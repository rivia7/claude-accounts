import Foundation

/// 单账号风险等级（`account.risk.level`，PROTOCOL 2.2）。
struct RiskLevel: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let low = RiskLevel(rawValue: "low")
    static let medium = RiskLevel(rawValue: "medium")
    static let high = RiskLevel(rawValue: "high")
    static let allKnown: [RiskLevel] = [.low, .medium, .high]
}

/// 启动前风控策略设置（PROTOCOL 2.2 的 `config.risk`；`cca risk set`）。
struct RiskSettings: Decodable, Sendable, Equatable {
    enum KnobKey: String, CodingKey, CaseIterable, Sendable {
        /// 同仓库短时切号冷却窗口（分钟）
        case cooldown
        /// 跨国出口跳变拦截窗口（分钟）
        case travel
        /// 死号近期活跃仓库替身隔离期（小时）
        case quarantine
    }

    struct BoolItem: Decodable, Sendable, Equatable {
        var value: Bool
        var defaultValue: Bool

        enum CodingKeys: String, CodingKey {
            case value
            case defaultValue = "default"
        }

        init(value: Bool, defaultValue: Bool) {
            self.value = value
            self.defaultValue = defaultValue
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let v = c.bool(.value), let d = c.bool(.defaultValue) else {
                throw DecodingError.dataCorruptedError(forKey: .value, in: c, debugDescription: "缺 value / default")
            }
            value = v
            defaultValue = d
        }
    }

    struct IntItem: Decodable, Sendable, Equatable {
        var value: Int
        var defaultValue: Int
        var max: Int
        var choices: [Int]

        enum CodingKeys: String, CodingKey {
            case value, max, choices
            case defaultValue = "default"
        }

        init(value: Int, defaultValue: Int, max: Int, choices: [Int]) {
            self.value = value
            self.defaultValue = defaultValue
            self.max = max
            self.choices = choices
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let v = c.int(.value), let d = c.int(.defaultValue) else {
                throw DecodingError.dataCorruptedError(forKey: .value, in: c, debugDescription: "缺 value / default")
            }
            let hi = Swift.max(c.int(.max) ?? Swift.max(v, d), 0)
            max = hi
            value = Swift.min(Swift.max(v, 0), hi)
            defaultValue = Swift.min(Swift.max(d, 0), hi)
            choices = Array(Set((c.lossyArray(Int.self, .choices) ?? []).filter { (0...hi).contains($0) })).sorted()
        }

        func options(current: Int) -> [Int] { Array(Set(choices + [current])).sorted() }
    }

    /// 启动前检不检查、有风险先问（默认不检查；4.1.24 及以前的 cca 默认检查）。评分不看它，三项间隔只在它开着时用
    var intercept: BoolItem
    var knobs: [KnobKey: IntItem]
    /// 哪种工具的官方账号查（`claude`、`codex`、`agy` 三项，新加的；默认只有 Claude）。旧版 cca 没有这几项：空的，三种都查、没有开关
    var watch: [ToolID: BoolItem]
    /// Claude 账号触发 SafeGuard 以后提不提醒（默认提醒；和检测、启动前的检查无关）。旧版 cca 没有：nil
    var safeguard: BoolItem?

    var knobKeys: [KnobKey] { KnobKey.allCases.filter { knobs[$0] != nil } }

    /// 这种工具的账号查不查：关着的不打分、不标，启动前也不问（开着的问不问看 `intercept`）
    func watches(_ tool: ToolID) -> Bool { watch[tool]?.value ?? true }

    enum CodingKeys: String, CodingKey {
        case intercept, cooldown, travel, quarantine, claude, codex, agy, safeguard
    }

    init(intercept: BoolItem, knobs: [KnobKey: IntItem], watch: [ToolID: BoolItem] = [:], safeguard: BoolItem? = nil) {
        self.intercept = intercept
        self.knobs = knobs
        self.watch = watch
        self.safeguard = safeguard
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let ic = c.lossy(BoolItem.self, .intercept) else {
            throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "缺 intercept"))
        }
        intercept = ic
        var items: [KnobKey: IntItem] = [:]
        if let v = c.lossy(IntItem.self, .cooldown) { items[.cooldown] = v }
        if let v = c.lossy(IntItem.self, .travel) { items[.travel] = v }
        if let v = c.lossy(IntItem.self, .quarantine) { items[.quarantine] = v }
        knobs = items
        var tools: [ToolID: BoolItem] = [:]
        for (t, k) in [(ToolID.claude, CodingKeys.claude), (.codex, .codex), (.agy, .agy)] { tools[t] = c.lossy(BoolItem.self, k) }
        watch = tools
        safeguard = c.lossy(BoolItem.self, .safeguard)
    }
}

/// 单个官方账号的风控评估（`tools[].accounts[].risk`，PROTOCOL 2.2；第三方 API 账号与旧版 cca 为 nil）。
struct AccountRisk: Decodable, Sendable, Equatable {
    struct SuspectBan: Decodable, Sendable, Equatable {
        var code: String
        var detail: String
        var atEpoch: Double?

        enum CodingKeys: String, CodingKey {
            case code, detail
            case atEpoch = "at_epoch"
        }

        init(code: String, detail: String, atEpoch: Double? = nil) {
            self.code = code
            self.detail = detail
            self.atEpoch = atEpoch
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            code = c.string(.code) ?? "suspect_ban"
            detail = c.string(.detail) ?? "官方返回了账号被停用的报错"
            atEpoch = c.double(.atEpoch)
        }
    }

    struct Factor: Decodable, Sendable, Equatable, Identifiable {
        var code: String
        var category: String
        var points: Int
        var hard: Bool
        var title: String
        var advice: String

        var id: String { "\(code):\(title)" }

        enum CodingKeys: String, CodingKey { case code, category, points, hard, title, advice }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            code = c.string(.code) ?? "risk"
            category = c.string(.category) ?? ""
            points = c.int(.points) ?? 0
            hard = c.bool(.hard) ?? false
            title = c.string(.title) ?? ""
            advice = c.string(.advice) ?? ""
        }
    }

    struct LinkedAccount: Decodable, Sendable, Equatable, Identifiable {
        var key: String
        var name: String
        var pct: Int
        var high: Bool
        var summary: String

        var id: String { key }

        enum CodingKeys: String, CodingKey { case key, name, pct, high, summary }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let key = nonEmpty(c.string(.key)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "缺关联账号 key"))
            }
            self.key = key
            name = nonEmpty(c.string(.name)) ?? key
            pct = c.int(.pct) ?? 0
            high = c.bool(.high) ?? (pct >= 70)
            summary = c.string(.summary) ?? ""
        }
    }

    var score: Int
    var level: RiskLevel
    var banned: Bool
    var suspect: SuspectBan?
    var hardConflict: Bool
    var highCluster: Bool
    var maxLinkPct: Int
    /// 总览高信噪比短标签（仅高风险、已封禁、疑似封禁或高关联簇时非空；低/中风险为空串）
    var glance: String
    var factors: [Factor]
    var linked: [LinkedAccount]

    enum CodingKeys: String, CodingKey {
        case score, level, banned, suspect, glance, factors, linked
        case hardConflict = "hard_conflict"
        case highCluster = "high_cluster"
        case maxLinkPct = "max_link_pct"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        score = Swift.min(Swift.max(c.int(.score) ?? 0, 0), 100)
        level = c.lossy(RiskLevel.self, .level) ?? (score >= 70 ? .high : score >= 30 ? .medium : .low)
        banned = c.bool(.banned) ?? false
        suspect = c.lossy(SuspectBan.self, .suspect)
        hardConflict = c.bool(.hardConflict) ?? false
        highCluster = c.bool(.highCluster) ?? false
        maxLinkPct = Swift.min(Swift.max(c.int(.maxLinkPct) ?? 0, 0), 100)
        glance = c.string(.glance) ?? ""
        factors = c.lossyArray(Factor.self, .factors) ?? []
        linked = c.lossyArray(LinkedAccount.self, .linked) ?? []
    }

    /// 是否需要显著警示（总览卡片展示短标签、阻断 `useFirst` 推荐、账号页顶部提醒）
    var needsWarning: Bool { banned || suspect != nil || level == .high || highCluster }
}

/// 整机风控与多账号关联总览（`_gui state` 顶层的 `risk`，PROTOCOL 2.2）。
struct StateRisk: Decodable, Sendable, Equatable {
    struct EdgeReason: Decodable, Sendable, Equatable, Identifiable {
        var code: String
        var pct: Int
        var text: String

        var id: String { "\(code):\(text)" }

        enum CodingKeys: String, CodingKey { case code, pct, text }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            code = c.string(.code) ?? "link"
            pct = c.int(.pct) ?? 0
            text = c.string(.text) ?? ""
        }
    }

    struct Edge: Decodable, Sendable, Equatable, Identifiable {
        var aKey: String
        var bKey: String
        var aName: String
        var bName: String
        var pct: Int
        var high: Bool
        var reasons: [EdgeReason]

        var id: String { "\(aKey)<->\(bKey)" }

        enum CodingKeys: String, CodingKey {
            case a, b, pct, high, reasons
            case aName = "a_name"
            case bName = "b_name"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let ak = nonEmpty(c.string(.a)), let bk = nonEmpty(c.string(.b)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "关联边缺账号"))
            }
            aKey = ak
            bKey = bk
            aName = nonEmpty(c.string(.aName)) ?? ak
            bName = nonEmpty(c.string(.bName)) ?? bk
            pct = c.int(.pct) ?? 0
            high = c.bool(.high) ?? (pct >= 70)
            reasons = c.lossyArray(EdgeReason.self, .reasons) ?? []
        }
    }

    struct Cluster: Decodable, Sendable, Equatable, Identifiable {
        var keys: [String]
        var names: [String]

        var id: String { keys.joined(separator: "+") }

        enum CodingKeys: String, CodingKey { case keys, names }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            keys = c.lossyArray(String.self, .keys) ?? []
            names = c.lossyArray(String.self, .names) ?? keys
            guard !keys.isEmpty else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "空关联簇"))
            }
        }
    }

    struct Tombstone: Decodable, Sendable, Equatable, Identifiable {
        var id: String
        var hint: String
        var by: String
        var bannedEpoch: Double
        var expiresEpoch: Double
        var nodes: [String]
        var exitsCount: Int
        var reposCount: Int

        var shortID: String { String(id.prefix(8)) }

        enum CodingKeys: String, CodingKey {
            case id, hint, by, nodes
            case bannedEpoch = "banned_epoch"
            case expiresEpoch = "expires_epoch"
            case exitsCount = "exits_count"
            case reposCount = "repos_count"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let id = nonEmpty(c.string(.id)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "墓碑缺 id"))
            }
            self.id = id
            hint = nonEmpty(c.string(.hint)) ?? "已封号的账号"
            by = c.string(.by) ?? ""
            bannedEpoch = c.double(.bannedEpoch) ?? 0
            expiresEpoch = c.double(.expiresEpoch) ?? (bannedEpoch + 30 * 86400)
            nodes = c.lossyArray(String.self, .nodes) ?? []
            exitsCount = c.int(.exitsCount) ?? 0
            reposCount = c.int(.reposCount) ?? 0
        }
    }

    struct MutedRepo: Decodable, Sendable, Equatable, Identifiable {
        var repo: String
        var label: String
        var atEpoch: Double

        var id: String { repo }

        enum CodingKeys: String, CodingKey {
            case repo, label
            case atEpoch = "at_epoch"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let r = nonEmpty(c.string(.repo)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "缺 repo 摘要"))
            }
            repo = r
            label = nonEmpty(c.string(.label)) ?? "项目 #\(String(r.prefix(8)))"
            atEpoch = c.double(.atEpoch) ?? 0
        }
    }

    struct ToolReport: Decodable, Sendable, Equatable {
        var customItems: Int
        var edges: [Edge]
        var clusters: [Cluster]
        var tombstones: [Tombstone]
        var mutedRepos: [MutedRepo]

        enum CodingKeys: String, CodingKey {
            case edges, clusters, tombstones
            case customItems = "custom_items"
            case mutedRepos = "muted_repos"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            customItems = c.int(.customItems) ?? 0
            edges = c.lossyArray(Edge.self, .edges) ?? []
            clusters = c.lossyArray(Cluster.self, .clusters) ?? []
            tombstones = c.lossyArray(Tombstone.self, .tombstones) ?? []
            mutedRepos = c.lossyArray(MutedRepo.self, .mutedRepos) ?? []
        }
    }

    var highAccounts: Int
    var highClusters: Int
    var activeTombstones: Int
    var tools: [ToolID: ToolReport]

    enum CodingKeys: String, CodingKey {
        case tools
        case highAccounts = "high_accounts"
        case highClusters = "high_clusters"
        case activeTombstones = "active_tombstones"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        highAccounts = Swift.max(c.int(.highAccounts) ?? 0, 0)
        highClusters = Swift.max(c.int(.highClusters) ?? 0, 0)
        activeTombstones = Swift.max(c.int(.activeTombstones) ?? 0, 0)
        var t: [ToolID: ToolReport] = [:]
        for (k, v) in c.lossyDictionary(ToolReport.self, .tools) ?? [:] {
            let id = ToolID(rawValue: k)
            if id.isKnown { t[id] = v }
        }
        tools = t
    }
}
