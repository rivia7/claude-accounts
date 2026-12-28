// 账号风控、多账号关联与 30 天封号墓碑（宿主的 status.rs 放上来的 risk_settings、risk 和每个官方账号的 risk；
// 远程启动 LAUNCHED 的 risk_confirm / risk_blocked；远程管理 MANAGE 的 risk_set / risk_unmute / risk_ban / risk_unban）。
// 邮箱、原始 IP、网段、仓库完整路径与内部账号键都不会放到手机端：账号用按配对派生的 16 位十六进制编号，墓碑与仓库用脱敏短摘要
import Foundation

/// 那台电脑上启动前风控拦截的策略设置（宿主的 `risk_settings`，同 PROTOCOL 2.2 的 `config.risk`）：
/// 远程管理的菜单与「账号风控」页里改它（ManageOp.riskWatch、riskIntercept、riskSafeguard、riskKnob、riskDefault）
public struct HostRiskSettings: Equatable, Sendable {
    /// 哪种工具的官方账号查：一种工具一个开关，照界面上列工具的先后
    public static let watchKeys = ["claude", "codex", "agy"]
    /// 认得的几项整数窗口，照界面上列的先后：同仓切号冷却（分钟）、跨国跳变拦截（分钟）、死号活跃仓库替身隔离期（小时）
    public static let knobKeys = ["cooldown", "travel", "quarantine"]
    /// 整数窗口允许发送的上限（电脑那头还会按每一项自己的 max 校验）
    public static let knobMax = 10_000

    public struct BoolItem: Equatable, Sendable {
        public let value: Bool
        public let defaultValue: Bool

        public init(value: Bool, defaultValue: Bool) {
            self.value = value
            self.defaultValue = defaultValue
        }

        init?(json: Any?) {
            guard let d = json as? [String: Any], let v = jsonBool(d["value"]), let def = jsonBool(d["default"]) else { return nil }
            self.init(value: v, defaultValue: def)
        }
    }

    public struct IntItem: Equatable, Sendable {
        public let value: Int
        public let defaultValue: Int
        public let max: Int
        public let choices: [Int]

        static let choicesMax = 64

        public init(value: Int, defaultValue: Int, max: Int, choices: [Int]) {
            self.value = value
            self.defaultValue = defaultValue
            self.max = max
            self.choices = choices
        }

        init?(json: Any?) {
            guard let d = json as? [String: Any], let v = jsonInt(d["value"]), let def = jsonInt(d["default"]) else { return nil }
            let hi = Swift.min(Swift.max(jsonInt(d["max"]) ?? Swift.max(v, def), 0), HostRiskSettings.knobMax)
            let picks = (d["choices"] as? [Any] ?? []).prefix(Self.choicesMax).compactMap { jsonInt($0) }.filter { (0...hi).contains($0) }
            self.init(value: Swift.min(Swift.max(v, 0), hi), defaultValue: Swift.min(Swift.max(def, 0), hi), max: hi,
                      choices: Array(Set(picks)).sorted())
        }

        public func options(current: Int) -> [Int] { Array(Set(choices + [current])).sorted() }
    }

    /// 启动前检不检查、有风险先问（默认不检查；4.1.24 及以前的 cca 默认检查）。评分不看它，三项间隔只在它开着时用
    public let intercept: BoolItem
    public let items: [String: IntItem]
    /// 哪种工具的官方账号查（键是工具；默认只有 Claude）。4.1.20 及以前的 cca 没有这几项：空的，三种都查、没有开关
    public let watch: [String: BoolItem]
    /// Claude 账号触发 SafeGuard 以后提不提醒（默认提醒；和检测、启动前的检查无关）。旧版的 cca 没有这一项：nil，也不给开关
    public let safeguard: BoolItem?

    public var shown: [String] { Self.knobKeys.filter { items[$0] != nil } }

    /// 有开关的工具
    public var watchable: [String] { Self.watchKeys.filter { watch[$0] != nil } }

    /// 这种工具的账号查不查：关着的不打分、不标，启动前也不问（开着的问不问看 `intercept`）
    public func watches(_ tool: String) -> Bool { watch[tool]?.value ?? true }

    public var isCustom: Bool {
        intercept.value != intercept.defaultValue || items.values.contains { $0.value != $0.defaultValue }
            || watch.values.contains { $0.value != $0.defaultValue } || safeguard.map { $0.value != $0.defaultValue } == true
    }

    public init(intercept: BoolItem, items: [String: IntItem], watch: [String: BoolItem] = [:], safeguard: BoolItem? = nil) {
        self.intercept = intercept
        self.items = items
        self.watch = watch
        self.safeguard = safeguard
    }

    init?(json: Any?) {
        guard let d = json as? [String: Any], let ic = BoolItem(json: d["intercept"]) else { return nil }
        var items: [String: IntItem] = [:]
        for k in Self.knobKeys {
            if let item = IntItem(json: d[k]) { items[k] = item }
        }
        var watch: [String: BoolItem] = [:]
        for k in Self.watchKeys {
            if let item = BoolItem(json: d[k]) { watch[k] = item }
        }
        self.init(intercept: ic, items: items, watch: watch, safeguard: BoolItem(json: d["safeguard"]))
    }
}

/// 单个官方账号的风控评估（宿主的 `accounts[].risk`，status.rs 的 `acct_risk_of`；第三方 API 账号与旧版宿主为 nil）
public struct AccountRisk: Equatable, Sendable {
    public enum Level: String, Equatable, Sendable {
        case low, medium, high
    }

    /// 会话或用量查询捕获到的结构化疑似封禁特征（确认后立下 30 天墓碑，误报可消除）
    public struct Suspect: Equatable, Sendable {
        public let code: String
        public let detail: String
        public let atEpoch: Double?

        public init(code: String, detail: String, atEpoch: Double? = nil) {
            self.code = code
            self.detail = detail
            self.atEpoch = atEpoch
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any] else { return nil }
            let code = Texts0.nonEmpty(clean(j["code"], 32)) ?? "suspect_ban"
            let detail = Texts0.nonEmpty(clean(j["detail"], 160)) ?? "官方返回了账号被停用的报错"
            self.init(code: code, detail: detail, atEpoch: finiteNumber(j["at"]))
        }
    }

    /// 单项风险加分因子与整改建议
    public struct Factor: Equatable, Sendable, Identifiable {
        public let code: String
        public let category: String
        public let points: Int
        public let hard: Bool
        public let title: String
        public let advice: String

        public var id: String { "\(code):\(title)" }

        public init(code: String, category: String, points: Int, hard: Bool = false, title: String, advice: String) {
            self.code = code
            self.category = category
            self.points = points
            self.hard = hard
            self.title = title
            self.advice = advice
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any] else { return nil }
            let title = clean(j["title"], 180)
            guard !title.isEmpty else { return nil }
            self.init(code: Texts0.nonEmpty(clean(j["code"], 32)) ?? "risk",
                      category: clean(j["cat"], 16),
                      points: min(max(roundedInt(j["pts"]) ?? 0, 0), 100),
                      hard: jsonBool(j["hard"]) == true,
                      title: title,
                      advice: clean(j["advice"], 180))
        }
    }

    /// 同工具下有关联边的其他官方账号摘要
    public struct Linked: Equatable, Sendable, Identifiable {
        public let name: String
        public let pct: Int
        public let high: Bool
        public let summary: String

        public var id: String { "\(name):\(pct)" }

        public init(name: String, pct: Int, high: Bool? = nil, summary: String) {
            self.name = name
            self.pct = pct
            self.high = high ?? (pct >= 70)
            self.summary = summary
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let name = Texts0.nonEmpty(clean(j["name"], 48)) else { return nil }
            let pct = min(max(roundedInt(j["pct"]) ?? 0, 0), 100)
            self.init(name: name, pct: pct, high: jsonBool(j["high"]) ?? (pct >= 70), summary: clean(j["summary"], 160))
        }
    }

    static let factorsMax = 8
    static let linkedMax = 5

    public let score: Int
    public let level: Level
    public let banned: Bool
    public let hardConflict: Bool
    public let highCluster: Bool
    public let maxLinkPct: Int
    /// 总览高信噪比短标签（仅高风险、已封禁、疑似封禁或高关联簇时非空；低/中风险为空串）
    public let glance: String
    public let suspect: Suspect?
    public let factors: [Factor]
    public let linked: [Linked]

    public init(score: Int, level: Level, banned: Bool = false, hardConflict: Bool = false, highCluster: Bool = false,
                maxLinkPct: Int = 0, glance: String = "", suspect: Suspect? = nil, factors: [Factor] = [], linked: [Linked] = []) {
        self.score = min(max(score, 0), 100)
        self.level = level
        self.banned = banned
        self.hardConflict = hardConflict
        self.highCluster = highCluster
        self.maxLinkPct = min(max(maxLinkPct, 0), 100)
        self.glance = glance
        self.suspect = suspect
        self.factors = factors
        self.linked = linked
    }

    init?(json: Any?) {
        guard let j = json as? [String: Any], let lv = (j["level"] as? String).flatMap(Level.init(rawValue:)) else { return nil }
        let score = min(max(roundedInt(j["score"]) ?? 0, 0), 100)
        let factors = (j["factors"] as? [Any] ?? []).prefix(Self.factorsMax).compactMap(Factor.init(json:))
        let linked = (j["linked"] as? [Any] ?? []).prefix(Self.linkedMax).compactMap(Linked.init(json:))
        self.init(score: score,
                  level: lv,
                  banned: jsonBool(j["banned"]) == true,
                  hardConflict: jsonBool(j["hard"]) == true,
                  highCluster: jsonBool(j["cluster"]) == true,
                  maxLinkPct: min(max(roundedInt(j["max_link"]) ?? 0, 0), 100),
                  glance: clean(j["glance"], 64),
                  suspect: Suspect(json: j["suspect"]),
                  factors: factors,
                  linked: linked)
    }

    /// 是否需要显著警示（总览卡片展示短标签、阻断 `useFirst` 推荐、账号页顶部提醒）
    public var needsWarning: Bool { banned || suspect != nil || level == .high || highCluster }
}

/// 那台电脑按工具分域的多账号关联图谱、30 天封号墓碑与已豁免切号提醒仓库（宿主的 `risk`，status.rs 的 `host_risk_of`）
public struct HostRisk: Equatable, Sendable {
    public struct EdgeReason: Equatable, Sendable, Identifiable {
        public let code: String
        public let pct: Int
        public let text: String

        public var id: String { "\(code):\(text)" }

        public init(code: String, pct: Int, text: String) {
            self.code = code
            self.pct = pct
            self.text = text
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any] else { return nil }
            let text = clean(j["text"], 160)
            guard !text.isEmpty else { return nil }
            self.init(code: Texts0.nonEmpty(clean(j["code"], 32)) ?? "link",
                      pct: min(max(roundedInt(j["pct"]) ?? 0, 0), 100),
                      text: text)
        }
    }

    public struct Edge: Equatable, Sendable, Identifiable {
        public let a: String
        public let b: String
        public let aName: String
        public let bName: String
        public let pct: Int
        public let high: Bool
        public let reasons: [EdgeReason]

        public var id: String { "\(a)<->\(b)" }

        public init(a: String, b: String, aName: String, bName: String, pct: Int, high: Bool? = nil, reasons: [EdgeReason] = []) {
            self.a = a
            self.b = b
            self.aName = aName
            self.bName = bName
            self.pct = pct
            self.high = high ?? (pct >= 70)
            self.reasons = reasons
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let a = j["a"] as? String, lowerHex(a, 16),
                  let b = j["b"] as? String, lowerHex(b, 16), a != b
            else { return nil }
            let pct = min(max(roundedInt(j["pct"]) ?? 0, 0), 100)
            let reasons = (j["reasons"] as? [Any] ?? []).prefix(5).compactMap(EdgeReason.init(json:))
            self.init(a: a, b: b,
                      aName: Texts0.nonEmpty(clean(j["a_name"], 64)) ?? a,
                      bName: Texts0.nonEmpty(clean(j["b_name"], 64)) ?? b,
                      pct: pct,
                      high: jsonBool(j["high"]) ?? (pct >= 70),
                      reasons: reasons)
        }
    }

    public struct Cluster: Equatable, Sendable, Identifiable {
        public let ids: [String]
        public let names: [String]

        public var id: String { ids.joined(separator: "+") }

        public init(ids: [String], names: [String]) {
            self.ids = ids
            self.names = names
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let rawIDs = j["ids"] as? [Any] else { return nil }
            var seen = Set<String>()
            var ids: [String] = []
            for x in rawIDs.prefix(HostStatus.maxAccounts) {
                if let id = x as? String, lowerHex(id, 16), seen.insert(id).inserted { ids.append(id) }
            }
            guard ids.count >= 2 else { return nil }
            let rawNames = (j["names"] as? [Any] ?? []).prefix(ids.count).map { clean($0, 64) }
            let names = ids.enumerated().map { i, id in
                i < rawNames.count ? (Texts0.nonEmpty(rawNames[i]) ?? String(id.prefix(8))) : String(id.prefix(8))
            }
            self.init(ids: ids, names: names)
        }
    }

    public struct Tombstone: Equatable, Sendable, Identifiable {
        public let id: String
        public let hint: String
        public let by: String
        public let exitsCount: Int
        public let reposCount: Int
        public let bannedEpoch: Double?
        public let expiresEpoch: Double?

        public var shortID: String { String(id.prefix(8)) }

        public init(id: String, hint: String, by: String = "", exitsCount: Int = 0, reposCount: Int = 0,
                    bannedEpoch: Double? = nil, expiresEpoch: Double? = nil) {
            self.id = id
            self.hint = hint
            self.by = by
            self.exitsCount = max(exitsCount, 0)
            self.reposCount = max(reposCount, 0)
            self.bannedEpoch = bannedEpoch
            self.expiresEpoch = expiresEpoch
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let rawID = (j["id"] as? String)?.lowercased(), HostRisk.tombIDOK(rawID) else { return nil }
            self.init(id: rawID,
                      hint: Texts0.nonEmpty(clean(j["hint"], 48)) ?? "已封号的账号",
                      by: clean(j["by"], 48),
                      exitsCount: max(roundedInt(j["exits"]) ?? 0, 0),
                      reposCount: max(roundedInt(j["repos"]) ?? 0, 0),
                      bannedEpoch: finiteNumber(j["banned"]),
                      expiresEpoch: finiteNumber(j["expires"]))
        }
    }

    public struct MutedRepo: Equatable, Sendable, Identifiable {
        public let repo: String
        public let label: String
        public let atEpoch: Double?

        public var id: String { repo }

        public init(repo: String, label: String, atEpoch: Double? = nil) {
            self.repo = repo
            self.label = label
            self.atEpoch = atEpoch
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let rawRepo = (j["repo"] as? String)?.lowercased(),
                  rawRepo != "all", HostRisk.repoOK(rawRepo)
            else { return nil }
            self.init(repo: rawRepo,
                      label: Texts0.nonEmpty(clean(j["label"], 64)) ?? "项目 #\(String(rawRepo.prefix(8)))",
                      atEpoch: finiteNumber(j["at"]))
        }
    }

    public struct ToolReport: Equatable, Sendable {
        public let customItems: Int
        public let edges: [Edge]
        public let clusters: [Cluster]
        public let tombstones: [Tombstone]
        public let mutedRepos: [MutedRepo]

        public init(customItems: Int = 0, edges: [Edge] = [], clusters: [Cluster] = [], tombstones: [Tombstone] = [],
                    mutedRepos: [MutedRepo] = []) {
            self.customItems = max(customItems, 0)
            self.edges = edges
            self.clusters = clusters
            self.tombstones = tombstones
            self.mutedRepos = mutedRepos
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any] else { return nil }
            let edges = (j["edges"] as? [Any] ?? []).prefix(16).compactMap(Edge.init(json:))
            let clusters = (j["clusters"] as? [Any] ?? []).prefix(8).compactMap(Cluster.init(json:))
            let tombs = (j["tombstones"] as? [Any] ?? []).prefix(16).compactMap(Tombstone.init(json:))
            let muted = (j["muted"] as? [Any] ?? []).prefix(16).compactMap(MutedRepo.init(json:))
            self.init(customItems: max(roundedInt(j["custom"]) ?? 0, 0),
                      edges: edges,
                      clusters: clusters,
                      tombstones: tombs,
                      mutedRepos: muted)
        }
    }

    /// 墓碑编号：4～32 位小写十六进制（MANAGE 的 risk_unban 也照它验）
    public static func tombIDOK(_ s: String) -> Bool {
        (4...32).contains(s.utf8.count) && s.utf8.allSatisfy { (0x30...0x39).contains($0) || (0x61...0x66).contains($0) }
    }

    /// 仓库摘要或 `"all"`（MANAGE 的 risk_unmute 照它验）：`"all"` 或 4～16 位小写十六进制
    public static func repoOK(_ s: String) -> Bool {
        if s == "all" { return true }
        return (4...16).contains(s.utf8.count) && s.utf8.allSatisfy { (0x30...0x39).contains($0) || (0x61...0x66).contains($0) }
    }

    public let tools: [String: ToolReport]

    public var highClusters: Int { tools.values.reduce(0) { $0 + $1.clusters.count } }
    public var activeTombstones: Int { tools.values.reduce(0) { $0 + $1.tombstones.count } }

    public init(tools: [String: ToolReport]) {
        self.tools = tools
    }

    init?(json: Any?) {
        guard let j = json as? [String: Any], let rawTools = j["tools"] as? [String: Any] else { return nil }
        var out: [String: ToolReport] = [:]
        for t in LaunchTemplate.tools {
            if let rep = ToolReport(json: rawTools[t]) { out[t] = rep }
        }
        self.init(tools: out)
    }
}
