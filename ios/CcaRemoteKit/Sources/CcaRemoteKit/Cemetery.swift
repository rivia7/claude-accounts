// 那台电脑上的 Claude 墓碑（宿主的 cemetery，status.rs 的 host_cemetery_of；Mac App 的是 PROTOCOL 2.2 的 state.cemetery）：Claude 账号用了多久、哪些被封了。
// 数字都是电脑上算好的，手机不重算；没有邮箱、账号表的键：账号是按配对算的 16 位编号，金额是美分
import Foundation

public struct HostCemetery: Equatable, Sendable {
    /// 「已封号」那个列表怎么排
    public enum SortOrder: String, CaseIterable, Sendable {
        case recent
        case shortest
        case longest
        case cents
    }

    /// 「分组对比」按什么分：套餐、来源
    public enum Axis: String, CaseIterable, Sendable {
        case plan
        case source
    }

    /// 人能标的一项（ManageOp.riskMark）
    public enum MarkItem: String, CaseIterable, Sendable {
        case plan
        case source
        /// 是哪个 Team 给的：电脑上的 cca 说不准的那些才能选（TombItem.team）；手机上只能选配对的那个，别的 Team 到电脑上选
        case team

        /// 能标成什么（宿主的 ops.rs 认的）
        public var choices: [String] {
            switch self {
            case .plan: return ["pro", "max", "ultra"]
            case .source: return ["own", "bought"]
            case .team: return [TeamPick.this.rawValue]
            }
        }
    }

    /// 电脑上的 cca 说不准是哪个 Team 给的，人选了没有
    public enum TeamPick: String, Sendable {
        /// 选了这个配对的 Team
        case this
        /// 还不知道：封号记录、套餐和来源只留在那台电脑上
        case unknown
    }

    /// 没标过的那一组（plan_group、source 是空的也算）
    public static let unmarked = "unknown"

    /// 存活率掉的一级：有账号用到这么久的时候被封，从那以后还剩百分之几
    public struct Drop: Equatable, Sendable {
        public let secs: Double
        public let pct: Double

        public init(secs: Double, pct: Double) {
            self.secs = secs
            self.pct = pct
        }

        init?(json: Any?) {
            guard let j = json as? [Any], j.count == 2, let secs = finiteNumber(j[0]), let pct = finiteNumber(j[1]), secs >= 0, (0.0...100.0).contains(pct) else { return nil }
            self.init(secs: secs, pct: pct)
        }
    }

    /// 几个账号合起来的统计：全部的，或者按套餐、按来源分出来的一组
    public struct Stats: Equatable, Sendable {
        /// 那台电脑上的个数；列表里可能少几个（别的 Team 的账号这个配对看不到，太多的只放前面几个）
        public let totalAccounts: Int
        public let activeAccounts: Int
        public let bannedAccounts: Int
        /// 已移出或删除的：不算封号
        public let retiredAccounts: Int
        /// 已封号里说不出用了多久的（没有使用记录）：下面几项都没算它们
        public let unknownAccounts: Int
        /// 48 小时内被封的几个、占已封号的百分之几
        public let earlyAccounts: Int
        public let earlyPct: Double?
        public let survival48hPct: Double?
        public let survival7dPct: Double?
        public let survival14dPct: Double?
        public let survival30dPct: Double?
        /// 整条存活率曲线（照先后；级数太多时电脑去掉了掉得最少的几级）；旧版的电脑没有，是空的
        public let curve: [Drop]
        /// 被封前用了多久
        public let medianLifespanSecs: Int?
        public let shortestLifespanSecs: Int?
        public let longestLifespanSecs: Int?
        /// 封号前的折合金额（已封号的加起来，美分）；折合金额关着是 nil
        public let bannedCents: Int?
        public let bannedAverageCents: Int?
        public let bannedRequests: Int?

        /// 用满 48 小时、7 天、14 天、30 天的存活率
        public var rates: [Double?] { [survival48hPct, survival7dPct, survival14dPct, survival30dPct] }

        init(json j: [String: Any]) {
            let n = { (k: String) in max(roundedInt(j[k]) ?? 0, 0) }
            let pct = { (k: String) in finiteNumber(j[k]).flatMap { (0.0...100.0).contains($0) ? $0 : nil } }
            let some = { (k: String) in roundedInt(j[k]).flatMap { $0 >= 0 ? $0 : nil } }
            totalAccounts = n("total")
            activeAccounts = n("active_n")
            bannedAccounts = n("banned_n")
            retiredAccounts = n("retired_n")
            unknownAccounts = n("unknown_n")
            earlyAccounts = n("early_n")
            earlyPct = pct("early_pct")
            survival48hPct = pct("s48h")
            survival7dPct = pct("s7d")
            survival14dPct = pct("s14d")
            survival30dPct = pct("s30d")
            curve = (j["curve"] as? [Any] ?? []).prefix(HostCemetery.curveMax).compactMap(Drop.init(json:))
            medianLifespanSecs = some("median")
            shortestLifespanSecs = some("shortest")
            longestLifespanSecs = some("longest")
            bannedCents = some("cents")
            bannedAverageCents = some("avg_cents")
            bannedRequests = some("reqs")
        }
    }

    /// 按套餐（plans）、按来源（sources）分出来的一组
    public struct Group: Equatable, Sendable, Identifiable {
        public let id: String
        public let label: String
        public let stats: Stats

        init?(json: Any?) {
            guard let j = json as? [String: Any], let id = Texts0.nonEmpty(clean(j["id"], 16)) else { return nil }
            self.id = id
            label = Texts0.nonEmpty(clean(j["label"], 24)) ?? id
            stats = Stats(json: j)
        }
    }

    /// 「账号用了多久」的一段
    public struct Bucket: Equatable, Sendable, Identifiable {
        public let id: String
        public let label: String
        public let banned: Int
        public let active: Int

        public var total: Int { banned + active }

        public init(id: String, label: String, banned: Int, active: Int) {
            self.id = id
            self.label = label
            self.banned = max(banned, 0)
            self.active = max(active, 0)
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let id = Texts0.nonEmpty(clean(j["id"], 24)) else { return nil }
            self.init(id: id, label: Texts0.nonEmpty(clean(j["label"], 32)) ?? id,
                      banned: roundedInt(j["banned"]) ?? 0, active: roundedInt(j["active"]) ?? 0)
        }
    }

    /// 在用的一个账号
    public struct ActiveAccount: Equatable, Sendable, Identifiable {
        /// 账号的编号（和账号列表里的一样：点了去它的账号页）
        public let id: String
        public let name: String
        public let plan: String
        public let planTier: String
        /// 套餐是人标的（官方的账号信息里看不出来）
        public let planMarked: Bool
        /// 算在哪一组：pro | max | ultra | other | unknown；own | bought | unknown
        public let planGroup: String
        public let source: String
        public let node: String
        /// 第一次用它的时间；没有使用记录是 nil。用了多久照它和现在的时间算
        public let bornEpoch: Double?
        /// 用了还不到 48 小时
        public let under48h: Bool
        /// 折合金额（美分）、请求数：没有用量记录、折合金额关着是 0
        public let cents: Int
        public let requests: Int

        /// 能标套餐的：官方的账号信息里看不出来的
        public var planMarkable: Bool { planMarked || planGroup == HostCemetery.unmarked }

        public init(id: String, name: String, plan: String = "", planTier: String = "", planMarked: Bool = false, planGroup: String = HostCemetery.unmarked,
                    source: String = HostCemetery.unmarked, node: String = "", bornEpoch: Double? = nil, under48h: Bool = false, cents: Int = 0, requests: Int = 0) {
            self.id = id
            self.name = name
            self.plan = plan
            self.planTier = planTier
            self.planMarked = planMarked
            self.planGroup = planGroup
            self.source = source
            self.node = node
            self.bornEpoch = bornEpoch
            self.under48h = under48h
            self.cents = max(cents, 0)
            self.requests = max(requests, 0)
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
            self.init(id: id, name: Texts0.nonEmpty(clean(j["name"], 48)) ?? "Claude 账号",
                      plan: clean(j["plan"], 24), planTier: clean(j["plan_tier"], 16), planMarked: jsonBool(j["plan_marked"]) == true,
                      planGroup: groupID(j["plan_group"]), source: groupID(j["source"]), node: clean(j["node"], 48),
                      bornEpoch: finiteNumber(j["born"]), under48h: jsonBool(j["early"]) == true,
                      cents: roundedInt(j["cents"]) ?? 0, requests: roundedInt(j["reqs"]) ?? 0)
        }
    }

    /// 不在用了的一个账号：已封号的（tombs）、已移出或删除的（retired）
    public struct TombItem: Equatable, Sendable, Identifiable {
        public let id: String
        /// 封号记录的编号：在那台电脑上标记的才有（远程管理的 `risk_unban` 只撤得掉这种）
        public let tombstoneID: String?
        /// banned | parked（移出了账号列表，登录信息还留着）| removed（从账号列表删掉了）
        public let status: String
        public let reason: String
        public let name: String
        public let plan: String
        public let planTier: String
        public let planMarked: Bool
        public let planGroup: String
        public let source: String
        public let node: String
        public let bornEpoch: Double?
        /// 用到什么时候；没有使用记录的，封了的是标记的时间，别的是 nil
        public let endEpoch: Double?
        /// 用了多久；没有使用记录是 nil
        public let lifespanSecs: Int?
        /// 用了不到 48 小时
        public let under48h: Bool
        public let cents: Int
        public let requests: Int
        /// 封号还不到 30 天：它用过的出口，别的账号还不能用（移出、删除以后才标记的不算）
        public let protected: Bool
        /// 是哪个 Team 给的能由人选的才有；电脑上的 cca 自己知道的、旧版的电脑是 nil
        public let team: TeamPick?

        public init(id: String, tombstoneID: String? = nil, status: String = "removed", reason: String = "", name: String,
                    plan: String = "", planTier: String = "", planMarked: Bool = false, planGroup: String = HostCemetery.unmarked,
                    source: String = HostCemetery.unmarked, node: String = "", bornEpoch: Double? = nil, endEpoch: Double? = nil,
                    lifespanSecs: Int? = nil, under48h: Bool = false, cents: Int = 0, requests: Int = 0, protected: Bool = false, team: TeamPick? = nil) {
            self.id = id
            self.tombstoneID = tombstoneID
            self.status = status
            self.reason = reason
            self.name = name
            self.plan = plan
            self.planTier = planTier
            self.planMarked = planMarked
            self.planGroup = planGroup
            self.source = source
            self.node = node
            self.bornEpoch = bornEpoch
            self.endEpoch = endEpoch
            self.lifespanSecs = lifespanSecs.map { max($0, 0) }
            self.under48h = under48h
            self.cents = max(cents, 0)
            self.requests = max(requests, 0)
            self.protected = protected
            self.team = team
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
            self.init(id: id, tombstoneID: (j["tomb_id"] as? String).flatMap { HostRisk.tombIDOK($0) ? $0 : nil },
                      status: Texts0.nonEmpty(clean(j["status"], 16)) ?? "removed", reason: clean(j["reason"], 120),
                      name: Texts0.nonEmpty(clean(j["name"], 48)) ?? "Claude 账号",
                      plan: clean(j["plan"], 24), planTier: clean(j["plan_tier"], 16), planMarked: jsonBool(j["plan_marked"]) == true,
                      planGroup: groupID(j["plan_group"]), source: groupID(j["source"]), node: clean(j["node"], 64),
                      bornEpoch: finiteNumber(j["born"]), endEpoch: finiteNumber(j["end"]), lifespanSecs: roundedInt(j["life"]),
                      under48h: jsonBool(j["early"]) == true, cents: roundedInt(j["cents"]) ?? 0, requests: roundedInt(j["reqs"]) ?? 0,
                      protected: jsonBool(j["protected"]) == true, team: (j["team"] as? String).flatMap(TeamPick.init(rawValue:)))
        }
    }

    static let bucketsMax = 8
    static let groupsMax = 8
    static let curveMax = 64
    static let itemsMax = 48

    /// 全部账号的统计
    public private(set) var stats: Stats
    public let buckets: [Bucket]
    /// 按套餐：Pro、Max、Ultra 一直有，「其他套餐」「没标记」有账号才有；旧版的电脑没有这两样，是空的
    public let plans: [Group]
    /// 按来源：自养、外采一直有，「没标记」有账号才有
    public let sources: [Group]
    public private(set) var active: [ActiveAccount]
    public private(set) var tombs: [TombItem]
    public private(set) var retired: [TombItem]

    init?(json: Any?) {
        guard let j = json as? [String: Any] else { return nil }
        stats = Stats(json: j)
        guard stats.totalAccounts > 0 else { return nil }
        let list = { (k: String, most: Int) in (j[k] as? [Any] ?? []).prefix(most) }
        var seen = Set<String>()
        let fresh = { (id: String) in seen.insert(id).inserted }
        buckets = list("buckets", Self.bucketsMax).compactMap(Bucket.init(json:))
        plans = list("plans", Self.groupsMax).compactMap(Group.init(json:))
        sources = list("sources", Self.groupsMax).compactMap(Group.init(json:))
        active = list("active", Self.itemsMax).compactMap(ActiveAccount.init(json:)).filter { fresh($0.id) }
        tombs = list("tombs", Self.itemsMax).compactMap(TombItem.init(json:)).filter { fresh($0.id) }
        retired = list("retired", Self.itemsMax).compactMap(TombItem.init(json:)).filter { fresh($0.id) }
    }

    /// 已封号的里有几个还不知道来自哪个 Team
    public var teamless: Int { tombs.filter { $0.team == .unknown }.count }

    /// 能分组对比、能标套餐和来源：旧版的电脑没有
    public var grouped: Bool { !plans.isEmpty && !sources.isEmpty }

    public func groups(_ axis: Axis) -> [Group] { axis == .plan ? plans : sources }

    /// 只留一组的账号：统计、三个列表一起换
    public func only(_ g: Group, by axis: Axis) -> HostCemetery {
        var out = self
        out.stats = g.stats
        out.active = active.filter { (axis == .plan ? $0.planGroup : $0.source) == g.id }
        let mine = { (t: TombItem) in (axis == .plan ? t.planGroup : t.source) == g.id }
        out.tombs = tombs.filter(mine)
        out.retired = retired.filter(mine)
        return out
    }

    /// 已封号的照选的先后排：说不出用了多久的排在按时长的最后，一样的照最近封号的在前（和 Mac App 一样）
    public func sortedTombs(by order: SortOrder) -> [TombItem] {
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
            case .cents:
                if a.cents != b.cents { return a.cents > b.cents }
            }
            return recent(a, b)
        }
    }
}

/// 一个账号算在哪一组（plan_group、source）：没有的（没标过、旧版的电脑）是没标记
private func groupID(_ x: Any?) -> String { Texts0.nonEmpty(clean(x, 16)) ?? HostCemetery.unmarked }
