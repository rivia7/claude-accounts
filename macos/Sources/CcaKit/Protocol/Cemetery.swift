import Foundation

/// 不在用了的账号是哪一种（`state.cemetery` 的 `tombs[].status`、`retired[].status`，PROTOCOL 2.2）。
struct TombStatus: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 标记过已封号
    static let banned = TombStatus(rawValue: "banned")
    /// 移出了账号列表，登录信息还留着
    static let parked = TombStatus(rawValue: "parked")
    /// 从账号列表删掉了
    static let removed = TombStatus(rawValue: "removed")
    static let allKnown: [TombStatus] = [.banned, .parked, .removed]
}

/// 按套餐分的一组（`plan_group`、`by_plan[].id`）。
struct CemeteryPlan: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let pro = CemeteryPlan(rawValue: "pro")
    static let max = CemeteryPlan(rawValue: "max")
    static let ultra = CemeteryPlan(rawValue: "ultra")
    /// 别的套餐（Free、Team……）：只有官方的账号信息里会有，人标不出来
    static let other = CemeteryPlan(rawValue: "other")
    /// 说不出是什么套餐，也没标过
    static let unknown = CemeteryPlan(rawValue: "unknown")
    static let allKnown: [CemeteryPlan] = [.pro, .max, .ultra, .other, .unknown]
    /// 能标的三种
    static let choices: [CemeteryPlan] = [.pro, .max, .ultra]
}

/// 账号是哪来的（`source`、`by_source[].id`）：只能由人标。
struct CemeterySource: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 自养
    static let own = CemeterySource(rawValue: "own")
    /// 外采
    static let bought = CemeterySource(rawValue: "bought")
    /// 没标过
    static let unknown = CemeterySource(rawValue: "unknown")
    static let allKnown: [CemeterySource] = [.own, .bought, .unknown]
    /// 能标的两种
    static let choices: [CemeterySource] = [.own, .bought]
}

/// 「分组对比」按什么分。
enum CemeteryAxis: String, CaseIterable, Sendable {
    case plan
    case source
}

/// 能标的一项（`cca risk mark` 的 `plan`、`source`、`team`）。
enum CemeteryMarkItem: String, CaseIterable, Sendable {
    case plan
    case source
    /// 是哪个 Team 给的：cca 说不准的那些账号才能选（`TombItem.teamMarkable`）
    case team
}

/// 标哪个账号的哪一项（`cca risk mark`）：who 是账号表的键、邮箱或者封号记录的编号。
struct CemeteryMark: Hashable, Sendable {
    let who: String
    let item: CemeteryMarkItem
}

/// 「已封号」那个列表怎么排（界面上切换）。
enum CemeterySortOrder: String, CaseIterable, Sendable {
    case recent
    case shortest
    case longest
    case usd
}

/// 几个账号合起来的统计：全部的（`cemetery` 顶层的那几项），或者按套餐、按来源分出来的一组。都是 cca 算好的，这边不重算。
struct CemeteryStats: Decodable, Sendable, Equatable {
    /// 存活率掉的一级：有账号用到这么久的时候被封，从那以后还剩百分之几
    struct Drop: Decodable, Sendable, Equatable {
        var secs: Double
        var pct: Double
    }

    var totalAccounts: Int
    var activeAccounts: Int
    var bannedAccounts: Int
    /// 已移出或删除的：不算封号
    var retiredAccounts: Int
    /// 已封号里说不出用了多久的（没有使用记录）：下面几项都没算它们
    var unknownAccounts: Int
    /// 48 小时内被封的几个、占已封号的百分之几
    var earlyAccounts: Int
    var earlyPct: Double?
    var survival48hPct: Double?
    var survival7dPct: Double?
    var survival14dPct: Double?
    var survival30dPct: Double?
    /// 整条存活率曲线（照先后）；旧版 cca 没有，是空的
    var curve: [Drop]
    /// 被封前用了多久
    var medianLifespanSecs: Int?
    var shortestLifespanSecs: Int?
    var longestLifespanSecs: Int?
    /// 封号前的折合金额（已封号的加起来）；折合金额关着是 nil
    var bannedUSD: Double?
    var bannedAverageUSD: Double?
    var bannedRequests: Int?

    /// 用满 48 小时、7 天、14 天、30 天的存活率
    var rates: [Double?] { [survival48hPct, survival7dPct, survival14dPct, survival30dPct] }

    enum CodingKeys: String, CodingKey {
        case curve
        case totalAccounts = "total_accounts"
        case activeAccounts = "active_accounts"
        case bannedAccounts = "banned_accounts"
        case retiredAccounts = "retired_accounts"
        case unknownAccounts = "unknown_accounts"
        case earlyAccounts = "early_accounts"
        case earlyPct = "early_pct"
        case survival48hPct = "survival_48h_pct"
        case survival7dPct = "survival_7d_pct"
        case survival14dPct = "survival_14d_pct"
        case survival30dPct = "survival_30d_pct"
        case medianLifespanSecs = "median_lifespan_secs"
        case shortestLifespanSecs = "shortest_lifespan_secs"
        case longestLifespanSecs = "longest_lifespan_secs"
        case bannedUSD = "banned_usd"
        case bannedAverageUSD = "banned_average_usd"
        case bannedRequests = "banned_requests"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        totalAccounts = Swift.max(c.int(.totalAccounts) ?? 0, 0)
        activeAccounts = Swift.max(c.int(.activeAccounts) ?? 0, 0)
        bannedAccounts = Swift.max(c.int(.bannedAccounts) ?? 0, 0)
        retiredAccounts = Swift.max(c.int(.retiredAccounts) ?? 0, 0)
        unknownAccounts = Swift.max(c.int(.unknownAccounts) ?? 0, 0)
        earlyAccounts = Swift.max(c.int(.earlyAccounts) ?? 0, 0)
        earlyPct = c.double(.earlyPct)
        survival48hPct = c.double(.survival48hPct)
        survival7dPct = c.double(.survival7dPct)
        survival14dPct = c.double(.survival14dPct)
        survival30dPct = c.double(.survival30dPct)
        curve = c.lossyArray(Drop.self, .curve) ?? []
        medianLifespanSecs = c.int(.medianLifespanSecs)
        shortestLifespanSecs = c.int(.shortestLifespanSecs)
        longestLifespanSecs = c.int(.longestLifespanSecs)
        bannedUSD = c.double(.bannedUSD)
        bannedAverageUSD = c.double(.bannedAverageUSD)
        bannedRequests = c.int(.bannedRequests)
    }
}

/// Claude 墓碑（`_gui state` 顶层的 `cemetery`，PROTOCOL 2.2）：Claude 账号用了多久、哪些被封了。各项统计是 cca 算好的，这边不重算。
struct StateCemetery: Decodable, Sendable, Equatable {
    /// 按套餐（`by_plan`）、按来源（`by_source`）分出来的一组：和全部的一样的那几项统计
    struct Group: Decodable, Sendable, Equatable, Identifiable {
        var id: String
        var label: String
        var stats: CemeteryStats

        enum CodingKeys: String, CodingKey { case id, label }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let id = nonEmpty(c.string(.id)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "cemetery group 缺 id"))
            }
            self.id = id
            label = nonEmpty(c.string(.label)) ?? id
            stats = try CemeteryStats(from: decoder)
        }
    }

    /// 这台设备和它的别的设备同步着的一个 Team
    struct Team: Decodable, Sendable, Equatable, Identifiable {
        var id: String
        var name: String

        enum CodingKeys: String, CodingKey { case id, name }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let id = nonEmpty(c.string(.id)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "cemetery team 缺 id"))
            }
            self.id = id
            name = nonEmpty(c.string(.name)) ?? id
        }
    }

    /// 「账号用了多久」的一段
    struct Bucket: Decodable, Sendable, Equatable, Identifiable {
        var id: String
        var label: String
        var banned: Int
        var active: Int

        var total: Int { banned + active }

        enum CodingKeys: String, CodingKey { case id, label, banned, active }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let id = nonEmpty(c.string(.id)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "cemetery bucket 缺 id"))
            }
            self.id = id
            label = nonEmpty(c.string(.label)) ?? id
            banned = Swift.max(c.int(.banned) ?? 0, 0)
            active = Swift.max(c.int(.active) ?? 0, 0)
        }
    }

    /// 在用的一个账号
    struct ActiveAccount: Decodable, Sendable, Equatable, Identifiable {
        var key: String
        var name: String
        var email: String
        var plan: String
        var planTier: PlanTier
        /// 套餐是人标的（官方的账号信息里看不出来）
        var planMarked: Bool
        var planGroup: CemeteryPlan
        var source: CemeterySource
        var node: String
        /// 第一次用它的时间；没有使用记录是 nil（`ageSecs` 也是）
        var bornEpoch: Double?
        /// 用了多久
        var ageSecs: Int?
        /// 用了还不到 48 小时
        var under48h: Bool
        /// 折合金额（美元）；折合金额关着是 nil（`requests` 也是）
        var usd: Double?
        var requests: Int?

        var id: String { key }
        /// 能标套餐的（`cca risk mark`）：官方的账号信息里看不出来的
        var planMarkable: Bool { planMarked || planGroup == .unknown }

        enum CodingKeys: String, CodingKey {
            case key, name, email, plan, node, usd, requests, source
            case planTier = "plan_tier"
            case planMarked = "plan_marked"
            case planGroup = "plan_group"
            case bornEpoch = "born_epoch"
            case ageSecs = "age_secs"
            case under48h = "under_48h"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let key = nonEmpty(c.string(.key)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "cemetery active 缺 key"))
            }
            self.key = key
            name = nonEmpty(c.string(.name)) ?? key
            email = c.string(.email) ?? ""
            plan = c.string(.plan) ?? ""
            planTier = c.lossy(PlanTier.self, .planTier) ?? .unknown
            planMarked = c.bool(.planMarked) ?? false
            planGroup = c.lossy(CemeteryPlan.self, .planGroup) ?? .unknown
            source = c.lossy(CemeterySource.self, .source) ?? .unknown
            node = c.string(.node) ?? ""
            bornEpoch = c.double(.bornEpoch)
            ageSecs = c.int(.ageSecs).map { Swift.max($0, 0) }
            under48h = c.bool(.under48h) ?? false
            usd = c.double(.usd).map { Swift.max($0, 0) }
            requests = c.int(.requests).map { Swift.max($0, 0) }
        }
    }

    /// 不在用了的一个账号：已封号的（`tombs`）、已移出或删除的（`retired`）
    struct TombItem: Decodable, Sendable, Equatable, Identifiable {
        var id: String
        /// 还在账号列表里的是它的键
        var key: String?
        /// 哪个 Team 给过它（编号）：封号记录、套餐和来源同步给它的设备；不知道的是 nil
        var team: String?
        /// cca 说不准是哪个 Team 给的，能由人选（选过的也是）
        var teamMarkable: Bool
        /// 封号记录的编号：在这台设备上标记的才有（只有它在这里撤得掉）
        var tombstoneID: String?
        var status: TombStatus
        var reason: String
        var name: String
        var email: String
        var plan: String
        var planTier: PlanTier
        /// 套餐是人标的
        var planMarked: Bool
        var planGroup: CemeteryPlan
        var source: CemeterySource
        var nodes: [String]
        var bornEpoch: Double?
        /// 用到什么时候；没有使用记录的是标记封号的时间，移出、删除的是 nil
        var endEpoch: Double?
        /// 用了多久；没有使用记录是 nil（`bornEpoch` 也是）
        var lifespanSecs: Int?
        /// 用了不到 48 小时
        var under48h: Bool
        var usd: Double?
        var requests: Int?
        /// 封号还不到 30 天：它用过的出口，别的账号还不能用（移出、删除以后才标记的不算）
        var protected: Bool

        /// 能补标记为已封号（`cca risk banned 邮箱`）：已移出或删除的
        var markable: Bool { status != .banned && !email.isEmpty }
        /// 标套餐、来源（`cca risk mark`）时说的是哪个账号：账号表的键、邮箱，认不出是哪个账号的写封号记录的编号
        var who: String { key ?? (email.isEmpty ? id : email) }

        enum CodingKeys: String, CodingKey {
            case id, key, team, status, reason, name, email, plan, nodes, usd, requests, protected, source
            case teamMarkable = "team_markable"
            case tombstoneID = "tombstone_id"
            case planTier = "plan_tier"
            case planMarked = "plan_marked"
            case planGroup = "plan_group"
            case bornEpoch = "born_epoch"
            case endEpoch = "end_epoch"
            case lifespanSecs = "lifespan_secs"
            case under48h = "under_48h"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let id = nonEmpty(c.string(.id)) else {
                throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "cemetery tomb 缺 id"))
            }
            self.id = id
            key = nonEmpty(c.string(.key))
            team = nonEmpty(c.string(.team))
            teamMarkable = c.bool(.teamMarkable) ?? false
            tombstoneID = nonEmpty(c.string(.tombstoneID))
            status = c.lossy(TombStatus.self, .status) ?? .removed
            reason = c.string(.reason) ?? ""
            name = nonEmpty(c.string(.name)) ?? id
            email = c.string(.email) ?? ""
            plan = c.string(.plan) ?? ""
            planTier = c.lossy(PlanTier.self, .planTier) ?? .unknown
            planMarked = c.bool(.planMarked) ?? false
            planGroup = c.lossy(CemeteryPlan.self, .planGroup) ?? .unknown
            source = c.lossy(CemeterySource.self, .source) ?? .unknown
            nodes = c.lossyArray(String.self, .nodes) ?? []
            bornEpoch = c.double(.bornEpoch)
            endEpoch = c.double(.endEpoch)
            lifespanSecs = c.int(.lifespanSecs).map { Swift.max($0, 0) }
            under48h = c.bool(.under48h) ?? false
            usd = c.double(.usd).map { Swift.max($0, 0) }
            requests = c.int(.requests).map { Swift.max($0, 0) }
            protected = c.bool(.protected) ?? false
        }
    }

    /// 全部账号的统计
    var stats: CemeteryStats
    var buckets: [Bucket]
    /// 按套餐：Pro、Max、Ultra 一直有，「其他套餐」「没标记」有账号才有；旧版 cca 没有这两样，是空的
    var byPlan: [Group]
    /// 按来源：自养、外采一直有，「没标记」有账号才有
    var bySource: [Group]
    var active: [ActiveAccount]
    var tombs: [TombItem]
    var retired: [TombItem]
    /// 和这台设备同步着的 Team，照加入的先后：`teamMarkable` 的账号从里面选；旧版 cca 没有，是空的
    var teams: [Team]

    enum CodingKeys: String, CodingKey {
        case buckets, active, tombs, retired, teams
        case byPlan = "by_plan"
        case bySource = "by_source"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        stats = try CemeteryStats(from: decoder)
        buckets = c.lossyArray(Bucket.self, .buckets) ?? []
        byPlan = c.lossyArray(Group.self, .byPlan) ?? []
        bySource = c.lossyArray(Group.self, .bySource) ?? []
        active = c.lossyArray(ActiveAccount.self, .active) ?? []
        tombs = c.lossyArray(TombItem.self, .tombs) ?? []
        retired = c.lossyArray(TombItem.self, .retired) ?? []
        teams = c.lossyArray(Team.self, .teams) ?? []
    }

    /// 能选属于哪个 Team 的账号，选的是哪个；没选的、选的那个这台设备已经不在里面了的是 nil
    func pickedTeam(_ t: TombItem) -> Team? { t.teamMarkable ? teams.first { $0.id == t.team } : nil }

    /// 已封号的里还有几个不知道来自哪个 Team：封号记录和标记只留在这台设备上
    var teamless: Int { teams.isEmpty ? 0 : tombs.filter { $0.teamMarkable && pickedTeam($0) == nil }.count }

    /// 能分组对比、能标套餐和来源（`cca risk mark`）：旧版 cca 没有
    var grouped: Bool { !byPlan.isEmpty && !bySource.isEmpty }

    func groups(_ axis: CemeteryAxis) -> [Group] { axis == .plan ? byPlan : bySource }

    /// 只留一组的账号：统计、三个列表一起换。`buckets` 还是全部的（只有不能分组的旧版 cca 才用它）
    func only(_ g: Group, by axis: CemeteryAxis) -> StateCemetery {
        var out = self
        out.stats = g.stats
        out.active = active.filter { (axis == .plan ? $0.planGroup.rawValue : $0.source.rawValue) == g.id }
        let mine = { (t: TombItem) in (axis == .plan ? t.planGroup.rawValue : t.source.rawValue) == g.id }
        out.tombs = tombs.filter(mine)
        out.retired = retired.filter(mine)
        return out
    }

    /// 已封号的照选的先后排：说不出用了多久的排在按时长的最后，一样的照最近封号的在前
    func sortedTombs(by order: CemeterySortOrder) -> [TombItem] {
        func recent(_ a: TombItem, _ b: TombItem) -> Bool {
            let (x, y) = (a.endEpoch ?? 0, b.endEpoch ?? 0)
            return x != y ? x > y : a.id < b.id
        }
        return tombs.sorted { a, b in
            switch order {
            case .recent:
                break
            case .shortest:
                let (x, y) = (a.lifespanSecs ?? .max, b.lifespanSecs ?? .max)
                if x != y { return x < y }
            case .longest:
                let (x, y) = (a.lifespanSecs ?? -1, b.lifespanSecs ?? -1)
                if x != y { return x > y }
            case .usd:
                let (x, y) = (a.usd ?? 0, b.usd ?? 0)
                if x != y { return x > y }
            }
            return recent(a, b)
        }
    }
}
