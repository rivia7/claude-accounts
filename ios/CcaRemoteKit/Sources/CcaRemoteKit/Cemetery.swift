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
        public let node: String
        /// 第一次用它的时间；没有使用记录是 nil。用了多久照它和现在的时间算
        public let bornEpoch: Double?
        /// 用了还不到 48 小时
        public let under48h: Bool
        /// 折合金额（美分）、请求数：没有用量记录、折合金额关着是 0
        public let cents: Int
        public let requests: Int

        public init(id: String, name: String, plan: String = "", planTier: String = "", node: String = "",
                    bornEpoch: Double? = nil, under48h: Bool = false, cents: Int = 0, requests: Int = 0) {
            self.id = id
            self.name = name
            self.plan = plan
            self.planTier = planTier
            self.node = node
            self.bornEpoch = bornEpoch
            self.under48h = under48h
            self.cents = max(cents, 0)
            self.requests = max(requests, 0)
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
            self.init(id: id, name: Texts0.nonEmpty(clean(j["name"], 48)) ?? "Claude 账号",
                      plan: clean(j["plan"], 24), planTier: clean(j["plan_tier"], 16), node: clean(j["node"], 48),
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

        public init(id: String, tombstoneID: String? = nil, status: String = "removed", reason: String = "", name: String,
                    plan: String = "", planTier: String = "", node: String = "", bornEpoch: Double? = nil, endEpoch: Double? = nil,
                    lifespanSecs: Int? = nil, under48h: Bool = false, cents: Int = 0, requests: Int = 0, protected: Bool = false) {
            self.id = id
            self.tombstoneID = tombstoneID
            self.status = status
            self.reason = reason
            self.name = name
            self.plan = plan
            self.planTier = planTier
            self.node = node
            self.bornEpoch = bornEpoch
            self.endEpoch = endEpoch
            self.lifespanSecs = lifespanSecs.map { max($0, 0) }
            self.under48h = under48h
            self.cents = max(cents, 0)
            self.requests = max(requests, 0)
            self.protected = protected
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
            self.init(id: id, tombstoneID: (j["tomb_id"] as? String).flatMap { HostRisk.tombIDOK($0) ? $0 : nil },
                      status: Texts0.nonEmpty(clean(j["status"], 16)) ?? "removed", reason: clean(j["reason"], 120),
                      name: Texts0.nonEmpty(clean(j["name"], 48)) ?? "Claude 账号",
                      plan: clean(j["plan"], 24), planTier: clean(j["plan_tier"], 16), node: clean(j["node"], 64),
                      bornEpoch: finiteNumber(j["born"]), endEpoch: finiteNumber(j["end"]), lifespanSecs: roundedInt(j["life"]),
                      under48h: jsonBool(j["early"]) == true, cents: roundedInt(j["cents"]) ?? 0, requests: roundedInt(j["reqs"]) ?? 0,
                      protected: jsonBool(j["protected"]) == true)
        }
    }

    static let bucketsMax = 8
    static let itemsMax = 48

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
    /// 被封前用了多久
    public let medianLifespanSecs: Int?
    public let shortestLifespanSecs: Int?
    public let longestLifespanSecs: Int?
    /// 封号前的折合金额（已封号的加起来，美分）；折合金额关着是 nil
    public let bannedCents: Int?
    public let bannedAverageCents: Int?
    public let bannedRequests: Int?
    public let buckets: [Bucket]
    public let active: [ActiveAccount]
    public let tombs: [TombItem]
    public let retired: [TombItem]

    init?(json: Any?) {
        guard let j = json as? [String: Any] else { return nil }
        let n = { (k: String) in max(roundedInt(j[k]) ?? 0, 0) }
        guard n("total") > 0 else { return nil }
        let pct = { (k: String) in finiteNumber(j[k]).flatMap { (0.0...100.0).contains($0) ? $0 : nil } }
        let some = { (k: String) in roundedInt(j[k]).flatMap { $0 >= 0 ? $0 : nil } }
        let list = { (k: String) in (j[k] as? [Any] ?? []).prefix(Self.itemsMax) }
        var seen = Set<String>()
        let fresh = { (id: String) in seen.insert(id).inserted }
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
        medianLifespanSecs = some("median")
        shortestLifespanSecs = some("shortest")
        longestLifespanSecs = some("longest")
        bannedCents = some("cents")
        bannedAverageCents = some("avg_cents")
        bannedRequests = some("reqs")
        buckets = (j["buckets"] as? [Any] ?? []).prefix(Self.bucketsMax).compactMap(Bucket.init(json:))
        active = list("active").compactMap(ActiveAccount.init(json:)).filter { fresh($0.id) }
        tombs = list("tombs").compactMap(TombItem.init(json:)).filter { fresh($0.id) }
        retired = list("retired").compactMap(TombItem.init(json:)).filter { fresh($0.id) }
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
