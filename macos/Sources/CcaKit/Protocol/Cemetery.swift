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

/// 「已封号」那个列表怎么排（界面上切换）。
enum CemeterySortOrder: String, CaseIterable, Sendable {
    case recent
    case shortest
    case longest
    case usd
}

/// Claude 墓碑（`_gui state` 顶层的 `cemetery`，PROTOCOL 2.2）：Claude 账号用了多久、哪些被封了。各项统计是 cca 算好的，这边不重算。
struct StateCemetery: Decodable, Sendable, Equatable {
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

        enum CodingKeys: String, CodingKey {
            case key, name, email, plan, node, usd, requests
            case planTier = "plan_tier"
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
        /// 封号记录的编号：在这台设备上标记的才有（只有它在这里撤得掉）
        var tombstoneID: String?
        var status: TombStatus
        var reason: String
        var name: String
        var email: String
        var plan: String
        var planTier: PlanTier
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

        enum CodingKeys: String, CodingKey {
            case id, key, status, reason, name, email, plan, nodes, usd, requests, protected
            case tombstoneID = "tombstone_id"
            case planTier = "plan_tier"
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
            tombstoneID = nonEmpty(c.string(.tombstoneID))
            status = c.lossy(TombStatus.self, .status) ?? .removed
            reason = c.string(.reason) ?? ""
            name = nonEmpty(c.string(.name)) ?? id
            email = c.string(.email) ?? ""
            plan = c.string(.plan) ?? ""
            planTier = c.lossy(PlanTier.self, .planTier) ?? .unknown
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
    /// 被封前用了多久
    var medianLifespanSecs: Int?
    var shortestLifespanSecs: Int?
    var longestLifespanSecs: Int?
    /// 封号前的折合金额（已封号的加起来）；折合金额关着是 nil
    var bannedUSD: Double?
    var bannedAverageUSD: Double?
    var bannedRequests: Int?
    var buckets: [Bucket]
    var active: [ActiveAccount]
    var tombs: [TombItem]
    var retired: [TombItem]

    enum CodingKeys: String, CodingKey {
        case buckets, active, tombs, retired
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
        medianLifespanSecs = c.int(.medianLifespanSecs)
        shortestLifespanSecs = c.int(.shortestLifespanSecs)
        longestLifespanSecs = c.int(.longestLifespanSecs)
        bannedUSD = c.double(.bannedUSD)
        bannedAverageUSD = c.double(.bannedAverageUSD)
        bannedRequests = c.int(.bannedRequests)
        buckets = c.lossyArray(Bucket.self, .buckets) ?? []
        active = c.lossyArray(ActiveAccount.self, .active) ?? []
        tombs = c.lossyArray(TombItem.self, .tombs) ?? []
        retired = c.lossyArray(TombItem.self, .retired) ?? []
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
