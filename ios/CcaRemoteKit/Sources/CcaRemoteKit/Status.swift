// 电脑上账号的状态（手机上的「总览」「用量统计」「折合金额」「共享与同步」几页）：宿主（cli/src/cmd/remote/status.rs）把那台电脑上各个账号的
// 状态（登录、套餐、用量、每周用量、折合金额、在不在用）和这个配对所在的 Team（Cost.swift）封给这个配对，放到配对所在的服务器上（status_put）；这里查会话列表时一起拿（relay_list 的 have / status，Client.swift）。
// 格式见 docs/dev/remote.md「手机上的账号」。密文和会话的说明一样（标签 cca-remote-status，密钥 HMAC(P, "cca-remote/v1/status")），
// 和 crypto.rs 的 status_seal、tests/kit/spec.rs 的 status_seal 是同一套。用量的几样和 Mac App 的 Protocol/Usage.swift 同名、同样的规矩
import Compression
import Foundation

/// JSON 里的 true / false（数不算：JSONSerialization 把它们也给成 NSNumber）
func jsonBool(_ x: Any?) -> Bool? {
    guard let n = x as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() else { return nil }
    return n.boolValue
}

/// 有限的数（null、不是数的是 nil）
func finiteNumber(_ x: Any?) -> Double? {
    jsonNumber(x).flatMap { $0.isFinite ? $0 : nil }
}

/// 四舍五入成整数（cca 给的百分比、次数；不是数是 nil）
func roundedInt(_ x: Any?) -> Int? {
    finiteNumber(x).flatMap { abs($0) < 1e15 ? Int($0.rounded()) : nil }
}

/// n 个小写的十六进制字符
func lowerHex(_ s: String, _ n: Int) -> Bool {
    s.utf8.count == n && s.utf8.allSatisfy { (0x30...0x39).contains($0) || (0x61...0x66).contains($0) }
}

/// 一个用量窗口（5 小时、本周、分模型的、Antigravity 的一个额度）：用了百分之几、什么时候重置、过没过重置时间（cca 算好的 reset）
public struct UsageWindow: Sendable, Equatable {
    public let utilization: Double?
    public let resetsEpoch: Double?
    public let reset: Bool

    public init(utilization: Double?, resetsEpoch: Double? = nil, reset: Bool = false) {
        self.utilization = utilization
        self.resetsEpoch = resetsEpoch
        self.reset = reset
    }

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        self.init(utilization: finiteNumber(j["utilization"]), resetsEpoch: finiteNumber(j["resets_epoch"]), reset: jsonBool(j["reset"]) ?? false)
    }

    /// 显示时算不算已经重置：cca 算好的 reset，或者重置时间已经过了（放上来的那一份可能是半小时以前的）
    public func isReset(now: Double) -> Bool {
        if reset { return true }
        if let at = resetsEpoch { return at <= now }
        return false
    }
}

/// 判断额度用完的两个窗口；Antigravity 的额度认出是哪一个的（cca 认的 slot）
public enum QuotaSlot: String, Sendable, CaseIterable {
    case fiveHour = "five_hour"
    case sevenDay = "seven_day"
}

/// 按模型的每周额度（Claude 的 Fable、Codex 另外计的）：占本周总额度多少是 cca 认出来的
public struct ModelWindow: Sendable, Equatable {
    public let name: String
    public let window: UsageWindow
    /// 最多能用本周总额度的百分之几（Fable 是 50）；cca 认不出时是 nil
    public let allowancePercentOfWeekly: Double?
    /// 已经用掉本周总额度的百分之几
    public let usedPercentOfWeekly: Double?

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let w = UsageWindow(json: j) else { return nil }
        name = clean(j["name"], 32)
        window = w
        allowancePercentOfWeekly = finiteNumber(j["allowance_percent_of_weekly"])
        usedPercentOfWeekly = finiteNumber(j["used_percent_of_weekly"])
    }
}

/// 本周额度快重置了、还剩不少，建议先用这个账号（cca 给的 use_first；规则由 cca 定，这里只拿现在的时间和区间比）
public struct UseFirst: Sendable, Equatable {
    /// 本周还剩百分之几
    public let leftPercent: Int
    public let fromEpoch: Double
    /// 本周的重置时间
    public let untilEpoch: Double

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let left = roundedInt(j["left_percent"]), let from = finiteNumber(j["from_epoch"]),
              let until = finiteNumber(j["until_epoch"]), from < until
        else { return nil }
        leftPercent = left
        fromEpoch = from
        untilEpoch = until
    }

    public func isActive(now: Double) -> Bool { fromEpoch <= now && now < untilEpoch }
}

/// Codex 还能重置几次额度，最早的那次什么时候过期（cca 算好的）
public struct ResetCredits: Sendable, Equatable {
    public let availableCount: Int?
    public let nextExpiresEpoch: Double?

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        availableCount = roundedInt(j["availableCount"]).map { max($0, 0) }
        nextExpiresEpoch = finiteNumber(j["next_expires_epoch"])
    }
}

/// Antigravity 的一个额度
public struct QuotaBucket: Sendable, Equatable {
    public let used: UsageWindow
    /// 认出的窗口（5 小时、本周）；认不出是 nil
    public let slot: QuotaSlot?
    /// agy 停用了这个额度：不显示百分比
    public let disabled: Bool
    /// 没有百分比时 agy 可能给还剩几次
    public let remainingAmount: Int?

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let w = UsageWindow(json: j) else { return nil }
        used = w
        slot = (j["slot"] as? String).flatMap(QuotaSlot.init(rawValue:))
        disabled = jsonBool(j["disabled"]) ?? false
        remainingAmount = jsonInt(j["remaining_amount"])
    }
}

/// Antigravity 的一组额度（一般是一类模型），各有 5 小时、本周的额度
public struct QuotaGroup: Sendable, Equatable {
    public let name: String
    public let buckets: [QuotaBucket]

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        name = clean(j["name"], 64)
        buckets = (j["buckets"] as? [Any] ?? []).prefix(16).compactMap { QuotaBucket(json: $0) }
    }

    /// 界面上的组名（和 Mac App 的 QuotaGroup.displayName 一样）：agy 给的是英文，“… models”写成“… 模型”、“ and ”写成顿号；
    /// 没有名字是“额度”
    public var displayName: String { Self.displayName(name) }

    /// 组名的译法（额度的组、每周用量的组 `GroupWeeks` 共用）
    public static func displayName(_ name: String) -> String {
        var n = name.trimmingCharacters(in: .whitespaces)
        guard !n.isEmpty else { return "额度" }
        for suffix in [" models", " model"] where n.lowercased().hasSuffix(suffix) {
            n = String(n.dropLast(suffix.count)) + " 模型"
            break
        }
        return n.replacingOccurrences(of: " and ", with: "、", options: .caseInsensitive)
    }
}

/// 一个账号的用量（PROTOCOL 3.1 的用量条目里手机要的那几项）
public struct AccountUsage: Sendable, Equatable {
    /// live（刚查的）、cache（缓存的）、none（没有）
    public let source: String
    public let fetchedEpoch: Double?
    /// 数据过时了
    public let stale: Bool
    /// 这次没查成的原因码（auth 是登录失效）
    public let errorCode: String?
    /// 同一个 Team 里别的设备查到、同步到那台电脑的：是哪台设备（PROTOCOL 3.1 的 by；那台电脑上没登录的账号也有）；那台电脑自己查的、
    /// 旧版的宿主不给是 nil
    public let by: String?
    public let fiveHour: UsageWindow?
    public let sevenDay: UsageWindow?
    public let modelScoped: [ModelWindow]
    public let useFirst: UseFirst?
    public let resetCredits: ResetCredits?
    /// Antigravity 的几组额度（别的工具是空的）
    public let quotaGroups: [QuotaGroup]
    /// Claude Code 登录时记下的套餐过时了（升降级以后要重新登录才会更新）：记下的那个（「Pro」）；没过时、旧版的宿主不给是 nil
    public let outdatedLoginPlan: String?

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        source = Texts0.nonEmpty(clean(j["source"], 16)) ?? "none"
        fetchedEpoch = finiteNumber(j["fetched_epoch"])
        stale = jsonBool(j["stale"]) ?? false
        errorCode = Texts0.nonEmpty(clean(j["error_code"], 32))
        by = Texts0.nonEmpty(clean(j["by"], 48))
        fiveHour = UsageWindow(json: j["five_hour"])
        sevenDay = UsageWindow(json: j["seven_day"])
        modelScoped = (j["model_scoped"] as? [Any] ?? []).prefix(8).compactMap { ModelWindow(json: $0) }
        useFirst = UseFirst(json: j["use_first"])
        resetCredits = ResetCredits(json: j["reset_credits"])
        quotaGroups = (j["quota_groups"] as? [Any] ?? []).prefix(8).compactMap { QuotaGroup(json: $0) }
        outdatedLoginPlan = Texts0.nonEmpty(clean(j["outdated_login_plan"], 32))
    }

    /// 刚查到的（10 分钟以内；别的设备刚查到的也算）
    public func isFresh(now: Double) -> Bool {
        (source == "live" || by != nil) && fetchedEpoch.map { now - $0 < 600 } ?? false
    }
    /// 数据旧了（过时了，或者这次没查到、用的是那台电脑上的缓存）：用灰色画
    public var isOld: Bool { stale || (source == "cache" && errorCode != nil && by == nil) }
    /// 有 5 小时、本周的用量可以显示
    public var hasData: Bool { source != "none" && (fiveHour != nil || sevenDay != nil) }
    /// 这个账号没有 5 小时的限制（Claude 的 Ultra、ChatGPT 的 Pro 500 这类：有本周的、没有 5 小时的）
    public var noFiveHourLimit: Bool { source != "none" && fiveHour == nil && sevenDay != nil }
    /// 有 Antigravity 的额度可以显示
    public var hasQuota: Bool { source != "none" && !quotaGroups.isEmpty }

    /// 各组里这个窗口的额度（停用的、没有百分比的不算），带着组名
    public func quotaBuckets(_ slot: QuotaSlot) -> [(group: String, bucket: QuotaBucket)] {
        quotaGroups.flatMap { g in
            g.buckets.filter { $0.slot == slot && !$0.disabled && $0.used.utilization != nil }.map { (g.displayName, $0) }
        }
    }

    /// 这个窗口用得最多的那个（过了重置时间的算最少）：小条显示它
    public func quotaMost(_ slot: QuotaSlot, now: Double) -> (window: UsageWindow, group: String)? {
        let all = quotaBuckets(slot)
        func used(_ b: QuotaBucket) -> Double { b.used.isReset(now: now) ? -1 : b.used.utilization ?? 0 }
        guard let top = all.max(by: { used($0.bucket) < used($1.bucket) }) else { return nil }
        return (top.bucket.used, top.group)
    }

    /// 这个窗口用得最少的那个（过了重置时间的算 0；一样多时先重置的那个）：它也用完了，这个窗口才算用完
    public func quotaLeast(_ slot: QuotaSlot, now: Double) -> UsageWindow? {
        let all = quotaBuckets(slot).map(\.bucket.used)
        func used(_ w: UsageWindow) -> Double { w.isReset(now: now) ? 0 : w.utilization ?? 0 }
        return all.min { a, b in
            used(a) != used(b) ? used(a) < used(b) : (a.resetsEpoch ?? .infinity) < (b.resetsEpoch ?? .infinity)
        }
    }

    /// 判断额度紧不紧的两个窗口（5 小时、本周）：Claude、Codex 是 fiveHour、sevenDay；Antigravity 是各组里用得最少的那个
    public func pressureWindows(now: Double) -> [(slot: QuotaSlot, window: UsageWindow?)] {
        hasQuota ? QuotaSlot.allCases.map { ($0, quotaLeast($0, now: now)) } : [(.fiveHour, fiveHour), (.sevenDay, sevenDay)]
    }
}

/// 一周（cca 记下的每周用量）
public struct UsageWeek: Sendable, Equatable, Identifiable {
    public let startEpoch: Double
    public let endEpoch: Double
    /// 用到这一周额度的百分之几：中间重置过的把重置前的加上，可能超过 100
    public let usedPercent: Double
    /// 中间重置过几次
    public let resets: Int
    /// 还没过完的这一周
    public let current: Bool
    /// 结束前一天里没查到过：实际可能更多
    public let partial: Bool

    public var id: Double { endEpoch }

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let start = finiteNumber(j["start_epoch"]), let end = finiteNumber(j["end_epoch"]),
              let used = finiteNumber(j["used_percent"]), start < end
        else { return nil }
        startEpoch = start
        endEpoch = end
        usedPercent = max(used, 0)
        resets = max(roundedInt(j["resets"]) ?? 0, 0)
        current = jsonBool(j["current"]) ?? false
        partial = jsonBool(j["partial"]) ?? false
    }
}

/// 过完的几周的统计（cca 算好的）
public struct UsageWeeksSummary: Sendable, Equatable {
    public var weeks = 0
    public var averagePercent: Int?
    public var maxed = 0
    public var underHalf = 0

    init() {}

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        weeks = max(roundedInt(j["weeks"]) ?? 0, 0)
        averagePercent = roundedInt(j["average_percent"])
        maxed = max(roundedInt(j["maxed"]) ?? 0, 0)
        underHalf = max(roundedInt(j["under_half"]) ?? 0, 0)
    }
}

/// 最近几周每周用到这一周额度的百分之几（cca 每次查用量时记下的）
public struct UsageWeeks: Sendable, Equatable {
    /// 从什么时候开始记的（最早一次记下的时间）
    public let sinceEpoch: Double?
    /// 按时间排好，最后一项可能是还没过完的这一周
    public let weeks: [UsageWeek]
    public let summary: UsageWeeksSummary

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        sinceEpoch = finiteNumber(j["since_epoch"])
        weeks = (j["weeks"] as? [Any] ?? []).prefix(60).compactMap { UsageWeek(json: $0) }.sorted { $0.endEpoch < $1.endEpoch }
        summary = UsageWeeksSummary(json: j["summary"]) ?? UsageWeeksSummary()
    }
}

/// Antigravity 一组额度的每周用量（宿主的 `weeks_groups`，取自 PROTOCOL 2.2 的 `usage_weeks_groups`）：agy 的额度分几组，各有各的
/// 本周额度和重置时间，电脑上的 cca 每组各记一份
public struct GroupWeeks: Sendable, Equatable, Identifiable {
    /// 认这一组的（本周额度那个桶的 id）
    public let id: String
    /// agy 给的组名（英文；界面上用 displayName）
    public let name: String
    public let weeks: UsageWeeks

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let w = UsageWeeks(json: j) else { return nil }
        id = clean(j["id"], 64)
        guard !id.isEmpty else { return nil }
        name = clean(j["name"], 64)
        weeks = w
    }

    /// 界面上的组名（Gemini 模型、Claude、GPT 模型：和额度的组一样的译法）
    public var displayName: String { QuotaGroup.displayName(name) }
}

/// 那台电脑上的一个账号
public struct AccountStatus: Sendable, Equatable, Identifiable {
    /// 这个配对里认这个账号的编号（16 个十六进制字符，宿主按配对算的：换了别名也不变，别的配对、服务器看不出是哪个账号）
    public let id: String
    /// 会话的说明里的同一个账号摘要（SessionInfo.aid）：照它把会话放到账号下面；那台电脑不在 Team 里时是空的
    public let aid: String
    /// claude、codex、agy
    public let tool: String
    /// 别名（没起别名的是邮箱 @ 前面那一截：不给邮箱）
    public let name: String
    /// oauth（官方账号）、api（第三方 API）
    public let kind: String
    /// logged_in、logged_out、email_mismatch、api……（PROTOCOL 2.2 的 login）
    public let login: String
    public let plan: String
    /// 套餐档位：entry、standard、advanced、premium（不知道是空的）
    public let tier: String
    /// 在用：那台电脑上桌面 App 开着、命令行里有会话
    public let busy: Bool
    /// 头像的颜色（#RRGGBB）和上面的字（启动器的那一个）
    public let color: String?
    public let badge: String
    public let usage: AccountUsage?
    /// 那台电脑上没登录它，额度照样看得到：同一个 Team 里别的设备查到的会同步过来（宿主的 usage_sync；登录着的、不经 Team 同步的、旧版的
    /// 宿主是 false）
    public let usageSynced: Bool
    public let weeks: UsageWeeks?
    /// Antigravity 各组的每周用量（别的工具、还没有记录、那台电脑上的 cca 还不给、账号太多没带时是 nil）
    public let weeksGroups: [GroupWeeks]?
    /// 在用什么（busy 时才有，旧版的宿主不给）：桌面 App 开着、命令行里几个会话、最早那个从什么时候开始的
    public let appOpen: Bool
    public let cliSessions: Int
    public let cliSince: Double?
    /// 命令行里这几个会话这次合计花了多少（美分；Claude Code 的状态栏记下的，PROTOCOL 2.2 的 cli.usd）：没在用、还没回复过、状态栏里不显示
    /// 本次金额、旧版的宿主不给时是 nil
    public let usdCents: Int?
    /// 只有其中几个会话记下了时是几个（别的会话还没回复过、是旧版 cca 起的）；都记下了、没有记下的是 0（Mac App 的 cliUSDSessions）
    public let usdSessions: Int
    /// 其中放在远程会话里运行的各花了多少：会话的编号 → 美分（PROTOCOL 2.2 的 cli.hosted，status.rs 的 row_of 的 ss）。远程会话那一行照它写
    /// 「本次 $x」（Mac App 的 remoteUSD）；没在用、还没记下、旧版的宿主不给是空的
    public let sessionCents: [String: Int]
    /// 折合金额（那台电脑上的 cca 关了折合金额、还没有记录、账号太多没带时是 nil）
    public let cost: AccountCost?
    /// 最近一次的出口检测（旧版的宿主不给是 nil）
    public let net: AccountNet?
    /// 为什么用不了（PROTOCOL 2.2 的 can_why）：桌面 App（app_missing 是没装）、在终端里打开（tool_missing 是没装命令）；能用、旧版的宿主不给是 nil
    public let whyApp: String?
    public let whyCLI: String?
    /// 第三方 API 账号用的模型（官方账号、没写模型的是 nil）
    public let model: String?
    /// 哪个 Team 给的（Team 的名字）：这台设备自己的账号、旧版的宿主不给是 nil
    public let team: String?
    /// 端口池的实况里这个账号的端口有问题（Mac App 的 Diagnosis）：closed 连不上、drift 路由器给它选错了节点。没问题、那台电脑的界面 App
    /// 没开着（没查）、旧版的宿主不给是 nil
    public let port: String?
    /// 「恢复默认别名」能改回哪几个 Team 给的别名（照加入 Team 的先后；ManageOp.teamAlias 带上其中一个的 id）。那台电脑让这台手机远程管理时
    /// 才给（cca 3.8.6 起）；没有 Team 给它别名、旧版的宿主是空的
    public let teamAliases: [AccountTeamAlias]
    /// 时区跟出口开没开（cca tz；ManageOp.exitTz 开关它）：那台电脑让这台手机远程管理、这个账号能切换时（Mac 上的官方账号）才给；
    /// 不给是 nil（不显示这个开关）
    public let exitTz: Bool?
    /// 它的浏览器、App 的时区或者语言和出口对不上（宿主的 tz_diff，cca 4.1.0 起；写在「时区跟出口」的开关下面）：和 tz 一起给；对得上、说不准、
    /// 没测过出口、旧版的宿主是 nil
    public let exitDiff: AccountExitDiff?
    /// Team 不再给了、那台电脑本来就有、还没定删除还是保留（cca 3.9.6 起；ManageOp.teamDropped 照它请电脑做）：那台电脑让这台手机远程管理时
    /// 才给；别的账号、旧版的宿主是 nil
    public let dropped: AccountDropped?
    /// 上次模型检测的结论（cca fingerprint，查「降智」；status.rs 的 fp_of）：哪台手机都给；没检测过、旧版的宿主是 nil
    public let fingerprint: AccountFingerprint?
    /// 能请那台电脑检测模型（ManageOp.fingerprint）：那台电脑让这台手机远程管理、这个账号能检测（装了工具）时才给；旧版的宿主不给
    public let fingerprintCan: Bool
    /// 为什么不能在那台电脑上检测模型（宿主的 fp_why，哪台手机都给，cca 4.0.25 起）："admin"：Team 给的账号，那台电脑是那个 Team 的成员，
    /// 只在管理员设备上检测；没有、旧版的宿主是 nil
    public let fingerprintWhy: String?
    /// 正在检测这个账号（宿主的 fpb：那台电脑上的，或者登录了这个账号的别的设备）：没在检测、旧版的宿主是 nil
    public let fingerprintBusy: AccountFingerprintBusy?
    /// 账号浏览器的资料（宿主的 browser，status.rs 的 browser_of，cca 4.0.27 起；ManageOp.browserBackup / browserRestore 照它请）：
    /// 那台电脑让这台手机远程管理、这个账号能备份（Mac 上的官方账号）时才给；不给是 nil（不显示这一节）
    public let browser: AccountBrowser?
    /// 官方账号的风控评分、疑似封禁提示与关联账号摘要（宿主的 risk，status.rs 的 acct_risk_of；第三方 API 账号与旧版宿主为 nil）
    public let risk: AccountRisk?
    /// 触发过几次 SafeGuard、建议停到什么时候（宿主的 sg，Safeguard.swift；没触发过的、别的工具的账号、旧版的宿主是 nil）
    public let safeguard: AccountSafeguard?
    /// 近 30 天这个账号的请求实际是哪些模型回答的（宿主的 act，ActualModels.swift；没有请求记录的、别的工具的账号、旧版的宿主是 nil）
    public let actualModels: ActualModels?

    /// 最多认几个会话的金额（status.rs 的 SS_MAX）
    static let sessionsMax = 20

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
        self.id = id
        aid = (j["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
        tool = clean(j["tool"], 16)
        name = clean(j["name"], 64)
        kind = clean(j["kind"], 16)
        login = clean(j["login"], 32)
        plan = clean(j["plan"], 32)
        tier = clean(j["tier"], 32)
        busy = jsonBool(j["busy"]) ?? false
        color = (j["color"] as? String).flatMap { c in
            c.utf8.count == 7 && c.hasPrefix("#") && c.utf8.dropFirst().allSatisfy { isxdigit(Int32($0)) != 0 } ? c : nil
        }
        badge = clean(j["badge"], 8)
        usage = AccountUsage(json: j["usage"])
        usageSynced = jsonBool(j["usage_sync"]) ?? false
        weeks = UsageWeeks(json: j["weeks"])
        weeksGroups = (j["weeks_groups"] as? [Any]).map { $0.prefix(8).compactMap { GroupWeeks(json: $0) } }.flatMap { $0.isEmpty ? nil : $0 }
        appOpen = jsonBool(j["app"]) ?? false
        cliSessions = min(max(roundedInt(j["cli"]) ?? 0, 0), 999)
        cliSince = finiteNumber(j["since"])
        usdCents = cliSessions > 0 ? roundedInt(j["usd"]).flatMap { $0 >= 0 ? $0 : nil } : nil
        let usdN = roundedInt(j["usd_n"]) ?? 0
        usdSessions = usdCents != nil && usdN > 0 && usdN < cliSessions ? usdN : 0
        sessionCents = cliSessions > 0 ? (j["ss"] as? [String: Any] ?? [:]).prefix(Self.sessionsMax).reduce(into: [:]) { out, kv in
            if lowerHex(kv.key, 32), let c = roundedInt(kv.value), c >= 0 { out[kv.key] = c }
        } : [:]
        cost = AccountCost(json: j["cost"])
        net = AccountNet(json: j["net"])
        let why = j["why"] as? [String: Any]
        whyApp = Texts0.nonEmpty(clean(why?["app"], 24))
        whyCLI = Texts0.nonEmpty(clean(why?["cli"], 24))
        model = Texts0.nonEmpty(clean(j["model"], 64))
        team = Texts0.nonEmpty(clean(j["team"], 64))
        let p = clean(j["port"], 8)
        port = ["closed", "drift"].contains(p) ? p : nil
        var teams = Set<String>()
        teamAliases = (j["team_aliases"] as? [Any] ?? []).prefix(AccountTeamAlias.max).compactMap { AccountTeamAlias(json: $0) }
            .filter { teams.insert($0.id).inserted }
        exitTz = jsonBool(j["tz"])
        exitDiff = exitTz == nil ? nil : AccountExitDiff(json: j["tz_diff"])
        dropped = AccountDropped(json: j["dropped"])
        fingerprint = AccountFingerprint(json: j["fp"])
        fingerprintCan = jsonBool(j["fp_can"]) ?? false
        fingerprintWhy = Texts0.nonEmpty(clean(j["fp_why"], 16))
        fingerprintBusy = AccountFingerprintBusy(json: j["fpb"])
        browser = AccountBrowser(json: j["browser"])
        risk = AccountRisk(json: j["risk"])
        safeguard = AccountSafeguard(json: j["sg"])
        actualModels = ActualModels(json: j["act"])
    }

    /// Team 给的账号、那台电脑是那个 Team 的成员：只在 Team 的管理员设备上检测（fp_why 是 admin）
    public var fingerprintAdminOnly: Bool { fingerprintWhy == "admin" }

    /// 第三方 API 账号（没有订阅的用量）
    public var isAPI: Bool { kind == "api" || login == "api" }

    /// 登录着、有用量、不是登录失效：才看额度用没用完
    private var counts: Bool {
        guard login == "logged_in", let u = usage else { return false }
        return u.source != "none" && u.errorCode != "auth"
    }

    /// 挡住这个账号的额度窗口（5 小时在前，带着重置时间）。和 cca 的 status.rs 的 `exhausted`（推「额度用完了」照它）、Mac App 的
    /// Diagnosis.quotaPressure 里用完的那一半是同一个规则：登录着、有用量、不是登录失效；5 小时、本周两个窗口（Antigravity 是各组里这个
    /// 窗口用得最少的那个：一组用完了别的组的模型照样能用），四舍五入以后到了 100%、还没到重置时间（数据旧不旧不看）。模型级的窗口不算
    public func exhausted(now: Double) -> [(slot: QuotaSlot, resetsEpoch: Double?)] {
        guard counts, let u = usage else { return [] }
        return u.pressureWindows(now: now).compactMap { slot, w in
            guard let w, let p = w.utilization, !w.isReset(now: now), p.rounded() >= 100 else { return nil }
            return (slot, w.resetsEpoch)
        }
    }

    /// 用完了的里面最晚重置的那个（不知道什么时候重置的算最晚）：「额度用完了，16:00 恢复」照它（Mac App 的 `blocking`）
    public func blocking(now: Double) -> (slot: QuotaSlot, resetsEpoch: Double?)? {
        exhausted(now: now).max { ($0.resetsEpoch ?? .infinity) < ($1.resetsEpoch ?? .infinity) }
    }

    /// 快用完了（90% 以上、还没用完，数据是新的）：Mac App 的小标记 nearLimit
    public func nearLimit(now: Double) -> Bool {
        guard counts, let u = usage, !u.stale, exhausted(now: now).isEmpty else { return false }
        return u.pressureWindows(now: now).contains { _, w in
            guard let w, let p = w.utilization, !w.isReset(now: now) else { return false }
            return p >= 90
        }
    }

    /// 5 小时的额度快用完了（90% 以上，不看数据新旧）：这时候不建议先用它（Mac App 的 Diagnosis.fiveHourPressed）
    public func fiveHourPressed(now: Double) -> Bool {
        guard let u = usage, let w = u.pressureWindows(now: now).first(where: { $0.slot == .fiveHour })?.window,
              let p = w.utilization, !w.isReset(now: now)
        else { return false }
        return p >= 90
    }
}

/// 账号的 `team_aliases` 里的一项（辅助程序 status.rs 的 doc_for）：「恢复默认别名」能改回的、一个 Team 给的别名
public struct AccountTeamAlias: Sendable, Equatable, Identifiable {
    /// 一个账号最多认这么多个
    static let max = 8

    /// 按配对算的 Team 的编号（16 个十六进制字符：别的配对、服务器看不出是哪个 Team）
    public let id: String
    /// Team 的名字
    public let name: String
    public let alias: String
    /// 和那台电脑上账号表里现在的别名一样（「现在用的就是它」）
    public let same: Bool
    /// 那个 Team 的管理员锁定了别名（选了它以后在那台电脑上改不了别名）
    public let locked: Bool

    public init(id: String, name: String, alias: String, same: Bool = false, locked: Bool = false) {
        self.id = id
        self.name = name
        self.alias = alias
        self.same = same
        self.locked = locked
    }

    /// 编号不对、没有别名的不要；没写名字的是「Team」
    init?(json x: Any?) {
        guard let j = x as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
        let alias = clean(j["alias"], 64)
        guard !alias.isEmpty else { return nil }
        self.init(id: id, name: Texts0.nonEmpty(clean(j["name"], 64)) ?? "Team", alias: alias, same: jsonBool(j["same"]) ?? false,
                  locked: jsonBool(j["locked"]) ?? false)
    }
}

/// 账号的 `tz_diff`（辅助程序 status.rs 的 doc_for）：打开它的浏览器、App 会报给网站的时区或者语言，和出口所在地对不上
public struct AccountExitDiff: Sendable, Equatable {
    /// 给人看的那句话（哪里对不上、打开以前会不会问：电脑上的 cca 写的）
    public let text: String
    /// 在那台电脑上选过「以后不再问」了
    public let muted: Bool

    public init(text: String, muted: Bool = false) {
        self.text = text
        self.muted = muted
    }

    /// 没有话的不要；muted 是 true 才算不再问
    init?(json x: Any?) {
        guard let j = x as? [String: Any], let t = Texts0.nonEmpty(clean(j["t"], 200)) else { return nil }
        self.init(text: t, muted: jsonBool(j["muted"]) == true)
    }
}

/// 账号的 `dropped`（辅助程序 status.rs 的 doc_for）：Team 不再给了、那台电脑本来就有、还没定删除还是保留
public struct AccountDropped: Sendable, Equatable {
    /// 按配对算的 Team 的编号（16 个十六进制字符）
    public let id: String
    /// Team 的名字（那台电脑读不出来时没有：nil）
    public let name: String?
    /// 那台电脑上的 cca 能删除（`del`，cca 3.9.18 起：ManageOp.teamDropped 的 delete）；旧版的只能保留、移出账号列表
    public let canDelete: Bool

    public init(id: String, name: String? = nil, canDelete: Bool = false) {
        self.id = id
        self.name = name
        self.canDelete = canDelete
    }

    /// 编号不对的不要；del 是 true 才算能删除
    init?(json x: Any?) {
        guard let j = x as? [String: Any], let id = j["id"] as? String, lowerHex(id, 16) else { return nil }
        self.init(id: id, name: Texts0.nonEmpty(clean(j["name"], 64)), canDelete: jsonBool(j["del"]) == true)
    }
}

/// 账号的 `browser`（辅助程序 status.rs 的 browser_of，取自 PROTOCOL 2.2 账号的 browser；cca 4.0.27 起）：这个账号专属的 Chrome 一直用的
/// 那一份资料（编号、建的时候、从哪台 Mac 导入的）、网站看到的是什么样的电脑、和 Team 定的一样不一样、还差哪一步，和那台电脑上的几份备份。
/// Mac App 账号页「浏览器」一节的那几样
public struct AccountBrowser: Sendable, Equatable {
    /// 从别的 Mac 导入的那一份（`from`）：导出它的设备、什么时候导出的、什么时候导入的
    public struct Origin: Sendable, Equatable {
        public let device: String?
        public let madeEpoch: Double?
        public let atEpoch: Double?

        public init(device: String? = nil, madeEpoch: Double? = nil, atEpoch: Double? = nil) {
            self.device = device
            self.madeEpoch = madeEpoch
            self.atEpoch = atEpoch
        }
    }

    /// 那台电脑上的一份备份（`backups[]`）
    public struct Backup: Sendable, Equatable, Identifiable {
        /// 备份的编号（`20261216-121459`，同一秒的第二份加 `-2`）：恢复时交给那台电脑（ManageOp.browserRestore）
        public let id: String
        public let atEpoch: Double
        /// 大小（字节，缓存不算）
        public let size: Int64
        /// 为什么备份的：nil 是手动备份；restore、import 是恢复、导入以前自动备份的（别的词当作自动备份）
        public let auto: String?

        public init(id: String, atEpoch: Double, size: Int64, auto: String? = nil) {
            self.id = id
            self.atEpoch = atEpoch
            self.size = size
            self.auto = auto
        }
    }

    /// 指定机型和系统时从哪儿改起（`pick`）
    public struct Pick: Sendable, Equatable {
        /// 现在的机型（HostMacs.Model.id；用那台电脑的真实硬件的是 HostMacs.hostID）、macOS 的版本；还没定下来、认不出的是 nil
        public let model: String?
        public let os: String?
        /// 改的是 Team 给它定的那一份：拿到这个账号的每台 Mac 下次打开时都换上；否则只改那台电脑的
        public let team: Bool

        public init(model: String? = nil, os: String? = nil, team: Bool = false) {
            self.model = model
            self.os = os
            self.team = team
        }
    }

    /// 用哪一版内核（`ker`）
    public struct Kernel: Sendable, Equatable {
        /// 下次打开用的版本
        public let version: String
        /// 跟着自动更新；关了的停在 version
        public let auto: Bool
        /// 停在旧版的：那台电脑上更新的是哪一版；别的是 nil
        public let newer: String?

        public init(version: String, auto: Bool, newer: String? = nil) {
            self.version = version
            self.auto = auto
            self.newer = newer
        }
    }

    /// 和 Team 的云端自动同步（`sync`）：用完以后存上去，打开前换上别的设备存的新一份
    public struct Sync: Sendable, Equatable {
        public let on: Bool
        /// 上次为什么没存上（那台电脑上的 cca 写好的，清理过）；存上了、还没存过的是 nil
        public let why: String?

        public init(on: Bool, why: String? = nil) {
            self.on = on
            self.why = why
        }
    }

    /// 这份资料的编号（16 个十六进制字符）：还没经 cca 打开过这个账号的浏览器是 nil
    public let id: String?
    /// 按账号固定的硬件档位摘要（如 `"Apple M4"`）
    public let chip: String?
    /// 还差哪一步才打得开这个账号的浏览器（`need`，cca 4.1.0 起）：kernel（安装）、slot（给这个账号启用）；service（激活浏览器服务）只有 4.1.0 的几个测试版有；
    /// 都好了、旧版的宿主是 nil。在电脑上做（cca browser setup）
    public let need: String?
    /// 没启用独立浏览器，用的是那台电脑上的 Google Chrome（`chrome`，cca 4.1.0 起）：没有固定的机型，`hw` 是它的名字
    public let chrome: Bool
    /// 网站看到的是什么样的电脑（`hw`：机型 · 芯片 · macOS 的版本，cca 4.1.0 起，版本 4.1.1 起）；还没打开过、Team 定了的是 Team 定的那一份
    public let hardware: String?
    /// hardware 是那台电脑自己的真实硬件（`real`，cca 4.1.6 起：过验证，网站看到的和那台电脑上的 Chrome 一样）；指定了机型的、旧版的宿主是 false。
    /// 这时 hardware 是「真实硬件」；旧版的宿主写得不一样（4.1.15 及以前带着芯片和系统，4.1.16 写着「过验证」），App 不看它（Texts.browserComputer）
    public let real: Bool
    /// 和 Team 给这个账号定的配置对得怎样（`cfg`）：synced、first（还没打开过，第一次打开时用 Team 定的）、pending（Team 换了新的一版，下次打开时
    /// 换上）、differs（用着自己的，能改用 Team 的：ManageOp.browserConfig）；Team 没定、旧版的宿主是 nil
    public let config: String?
    /// Team 定到第几版（`rev`）、定的是什么样的电脑（`hwt`：和正在用的不一样时才有）
    public let revision: Int?
    public let teamHardware: String?
    /// 那台电脑自己原来的配置还留着，能换回去（`own`）
    public let ownKept: Bool
    /// 能给它指定机型和系统（`pick`，cca 4.1.0 起：ManageOp.browserPick，能选的在 HostStatus.macs）：现在是哪一个；不能的、旧版的宿主是 nil
    public let pick: Pick?
    /// 用哪一版 CCA-Chromium、跟不跟着自动更新（`ker`，cca 4.1.0 起：ManageOp.browserKernel）；用 Google Chrome 的、旧版的宿主是 nil
    public let kernel: Kernel?
    /// 和云端自动同步（`sync`，cca 4.1.1 起：ManageOp.browserSync）；存不了云端的（用 Google Chrome、套餐里没有云端备份）、旧版的宿主是 nil
    public let sync: Sync?
    /// 那台电脑给它备份（「全部备份」，cca 4.1.2 起）：Team 给的、那台电脑不是建 Team 的设备的是 false（`owner`），它只同步；旧版的宿主不给是 true
    public let backsUp: Bool
    /// 建的时候（Unix 秒）、在哪台设备上建的
    public let createdEpoch: Double?
    public let cloudEpoch: Double?
    public let device: String?
    public let from: Origin?
    /// 资料目录里有东西（打开过、导入过）：没有时「备份」灰着（电脑也会说 browser_empty）
    public let used: Bool
    /// 每个账号留几份备份
    public let keep: Int
    /// 最新的在前
    public let backups: [Backup]

    /// 最多认几份备份（status.rs 的 BROWSER_BACKUPS）
    static let backupsMax = 8

    public init(id: String? = nil, chip: String? = nil, need: String? = nil, chrome: Bool = false, hardware: String? = nil, real: Bool = false, config: String? = nil, revision: Int? = nil,
                teamHardware: String? = nil, ownKept: Bool = false, pick: Pick? = nil, kernel: Kernel? = nil, sync: Sync? = nil, backsUp: Bool = true,
                createdEpoch: Double? = nil, cloudEpoch: Double? = nil, device: String? = nil, from: Origin? = nil, used: Bool = false, keep: Int = 5,
                backups: [Backup] = []) {
        self.id = id
        self.chip = chip
        self.need = need
        self.chrome = chrome
        self.hardware = hardware
        self.real = real
        self.config = config
        self.revision = revision
        self.teamHardware = teamHardware
        self.ownKept = ownKept
        self.pick = pick
        self.kernel = kernel
        self.sync = sync
        self.backsUp = backsUp
        self.createdEpoch = createdEpoch
        self.cloudEpoch = cloudEpoch
        self.device = device
        self.from = from
        self.used = used
        self.keep = keep
        self.backups = backups
    }

    /// 备份的编号是不是 cca 的样子（辅助程序 browser.rs 的 stamp_ok）：`YYYYmmdd-HHMMSS`，后面可以有 `-` 和 1～3 位数字
    public static func stampOK(_ s: String) -> Bool {
        let u = Array(s.utf8)
        guard u.count == 15 || (u.count >= 17 && u.count <= 19 && u[15] == UInt8(ascii: "-")) else { return false }
        let digit = { (c: UInt8) in c >= UInt8(ascii: "0") && c <= UInt8(ascii: "9") }
        return u[8] == UInt8(ascii: "-") && u[..<15].enumerated().allSatisfy { $0.offset == 8 || digit($0.element) }
            && u.dropFirst(16).allSatisfy(digit)
    }

    /// 编号不对的不要（不是对象是 nil）；备份的编号不是 cca 的样子的不要，照时间最新的在前、最多 backupsMax 份
    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        let id = (j["id"] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
        let from = (j["from"] as? [String: Any]).map {
            Origin(device: Texts0.nonEmpty(clean($0["dev"], 64)), madeEpoch: finiteNumber($0["made"]), atEpoch: finiteNumber($0["at"]))
        }
        let backups = (j["backups"] as? [Any] ?? []).compactMap { b -> Backup? in
            guard let b = b as? [String: Any], let id = b["id"] as? String, Self.stampOK(id), let at = finiteNumber(b["at"]) else { return nil }
            let auto = Texts0.nonEmpty(clean(b["auto"], 16))
            return Backup(id: id, atEpoch: at, size: Int64(max(roundedInt(b["size"]) ?? 0, 0)), auto: auto)
        }
        let pick = (j["pick"] as? [String: Any]).map { p in
            Pick(model: (p["m"] as? String).flatMap { HostMacs.modelOK($0) ? $0 : nil }, os: (p["os"] as? String).flatMap { HostMacs.systemOK($0) ? $0 : nil },
                 team: jsonBool(p["team"]) ?? false)
        }
        let kernel = (j["ker"] as? [String: Any]).flatMap { k in
            Texts0.nonEmpty(clean(k["v"], 48)).map { Kernel(version: $0, auto: jsonBool(k["auto"]) ?? true, newer: Texts0.nonEmpty(clean(k["new"], 48))) }
        }
        let sync = (j["sync"] as? [String: Any]).flatMap { s in jsonBool(s["on"]).map { Sync(on: $0, why: Texts0.nonEmpty(clean(s["why"], 200))) } }
        self.init(id: id, chip: Texts0.nonEmpty(clean(j["chip"], 48)), need: Texts0.nonEmpty(clean(j["need"], 16)), chrome: jsonBool(j["chrome"]) ?? false,
                  hardware: Texts0.nonEmpty(clean(j["hw"], 100)), real: jsonBool(j["real"]) ?? false, config: Texts0.nonEmpty(clean(j["cfg"], 16)),
                  revision: roundedInt(j["rev"]).flatMap { $0 > 0 ? $0 : nil }, teamHardware: Texts0.nonEmpty(clean(j["hwt"], 100)),
                  ownKept: jsonBool(j["own"]) ?? false, pick: pick, kernel: kernel, sync: sync, backsUp: jsonBool(j["owner"]) ?? true,
                  createdEpoch: finiteNumber(j["made"]), cloudEpoch: finiteNumber(j["cloud"]),
                  device: Texts0.nonEmpty(clean(j["dev"], 64)), from: from,
                  used: jsonBool(j["used"]) ?? false, keep: min(max(roundedInt(j["keep"]) ?? 5, 1), 99),
                  backups: Array(backups.sorted { $0.atEpoch > $1.atEpoch }.prefix(Self.backupsMax)))
    }
}

/// 能给账号的浏览器指定的机型和系统（宿主的 `browser_macs`，辅助程序 browser/config.rs 的 catalog_doc；cca 4.1.0 起）：这个配对里有账号的 browser 带着
/// pick 时才给，哪个账号都是这一份
public struct HostMacs: Sendable, Equatable {
    /// 一款 Mac
    public struct Model: Sendable, Equatable, Identifiable {
        /// cca 的编号（`apple-m4-mbp14`）：请那台电脑换时交给它（ManageOp.browserPick）
        public let id: String
        /// 「MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU」
        public let name: String
        /// 它最早装得上 systems 的第几个（从 0 数）
        public let from: Int

        public init(id: String, name: String, from: Int) {
            self.id = id
            self.name = name
            self.from = from
        }
    }

    public let models: [Model]
    /// macOS 的版本，旧的在前
    public let systems: [String]
    /// 能选用那台电脑的真实硬件（过验证，`host`，cca 4.1.6 起）：它给人看的那一行（`Apple M4 · 10 核 · macOS 26.7.4`）；读不出那台的硬件、旧版的宿主是 nil。
    /// 选它的机型是 hostID，不带系统（系统就是每台电脑自己的）
    public let host: String?

    /// 用真实硬件的机型的编号（ManageOp.browserPick、AccountBrowser.Pick.model）
    public static let hostID = "host"

    /// 最多认几款、几个版本
    static let modelsMax = 64, systemsMax = 96

    public init(models: [Model], systems: [String], host: String? = nil) {
        self.models = models
        self.systems = systems
        self.host = host
    }

    /// 机型的编号是不是 cca 的样子：小写字母或数字开头，只有小写字母、数字、「-」，最多 64 个字符
    public static func modelOK(_ s: String) -> Bool {
        let u = Array(s.utf8)
        let word = { (c: UInt8) in (c >= UInt8(ascii: "a") && c <= UInt8(ascii: "z")) || (c >= UInt8(ascii: "0") && c <= UInt8(ascii: "9")) }
        return u.first.map(word) == true && u.count <= 64 && u.allSatisfy { word($0) || $0 == UInt8(ascii: "-") }
    }

    /// macOS 的版本是不是那个样子：数字开头，只有数字和「.」，最多 16 个字符
    public static func systemOK(_ s: String) -> Bool {
        let u = Array(s.utf8)
        let digit = { (c: UInt8) in c >= UInt8(ascii: "0") && c <= UInt8(ascii: "9") }
        return u.first.map(digit) == true && u.count <= 16 && u.allSatisfy { digit($0) || $0 == UInt8(ascii: ".") }
    }

    /// 样子不对的、重复的、一个系统都装不上的机型不要；系统认到头一个样子不对的为止（机型的 from 是照先后数的）；一款都没有是 nil
    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        let systems = Array((j["systems"] as? [Any] ?? []).prefix(Self.systemsMax).map { $0 as? String ?? "" }.prefix(while: Self.systemOK))
        var seen = Set<String>()
        let models = (j["models"] as? [Any] ?? []).prefix(Self.modelsMax).compactMap { m -> Model? in
            guard let m = m as? [String: Any], let id = m["id"] as? String, Self.modelOK(id), let name = Texts0.nonEmpty(clean(m["name"], 80)),
                  let from = jsonInt(m["from"]), systems.indices.contains(from), seen.insert(id).inserted
            else { return nil }
            return Model(id: id, name: name, from: from)
        }
        guard !models.isEmpty else { return nil }
        self.init(models: models, systems: systems, host: Texts0.nonEmpty(clean(j["host"], 100)))
    }

    /// 这一款装得上的系统，新的在前（没有这一款、真实硬件是空的）
    public func systems(for model: String?) -> [String] {
        models.first { $0.id == model }.map { m in Array(systems[m.from...].reversed()) } ?? []
    }

    /// 换成这一款时选哪个系统：现在的装得上就还是它，不然是这一款装得上的最新一版（和电脑上的 cca 一样）
    public func system(for model: String?, now: String?) -> String? {
        let all = systems(for: model)
        return now.flatMap { all.contains($0) ? $0 : nil } ?? all.first
    }
}

/// 账号上次模型检测的结论（宿主的 `fp`，status.rs 的 fp_of，取自 PROTOCOL 2.2 账号的 fingerprint、3.6）：旗舰、次旗舰各一项，什么时候检测的。
/// 结论是 cca 判断的，手机只照着说、上色（Mac App 的「模型检测」一节）
public struct AccountFingerprint: Sendable, Equatable {
    /// 一个系列
    public struct Model: Sendable, Equatable, Identifiable {
        /// 系列（fable、opus、astra、sol、carbon、neon）和叫法（Fable）
        public let series: String
        public let label: String
        /// 结论码：ok、downgraded、mismatch、other_vendor（3.9.19 及以前的 cca 记下的，现在也算疑似降智）、unavailable、limit、login、unscorable、
        /// not_model、failed（PROTOCOL 3.6）；认不出的（更新的 cca 加的）照 failed 说
        public let verdict: String
        /// 几道题答出来了、问了几道
        public let valid: Int
        public let asked: Int
        /// 回复像哪个系列、多大把握（0～1）、参考库里最像的模型的名字：比出来的时候才有
        public let like: String?
        public let confidence: Double?
        public let top: String?
        /// 只供参考（有效回复不到三份、没有概率、把握不大）：只在说明里注明，颜色照结论
        public let tentative: Bool
        /// cca 的说明（额度用完、换了模型、等了多久没答完……；清理过）
        public let note: String?
        /// 回答像要的模型的比例（0～1，到 0.01）和下结论用的阈值（百分之几：那台电脑上这种工具现在的，比例不到它算疑似降智）：比出来的才有，
        /// 旧的结论（3.9.19 及以前别的设备检测的）、旧版的宿主没有
        public let share: Double?
        public let threshold: Int?

        public var id: String { series }

        public init(series: String, label: String, verdict: String, valid: Int, asked: Int, like: String? = nil, confidence: Double? = nil,
                    top: String? = nil, tentative: Bool = false, note: String? = nil, share: Double? = nil, threshold: Int? = nil) {
            self.series = series
            self.label = label.isEmpty ? series.capitalized : label
            self.verdict = verdict
            self.valid = valid
            self.asked = asked
            self.like = like
            self.confidence = confidence
            self.top = top
            self.tentative = tentative
            self.note = note
            self.share = share
            self.threshold = threshold
        }

        /// 结论码不像样（不是小写字母和下划线）、没有系列的不要
        init?(json x: Any?) {
            guard let j = x as? [String: Any] else { return nil }
            let series = clean(j["series"], 16), verdict = clean(j["verdict"], 24)
            guard !series.isEmpty, !verdict.isEmpty, verdict.unicodeScalars.allSatisfy({ ("a"..."z").contains($0) || $0 == "_" }) else { return nil }
            let count = { (k: String) in min(max(roundedInt(j[k]) ?? 0, 0), 99) }
            self.init(series: series, label: clean(j["label"], 16), verdict: verdict, valid: count("valid"), asked: count("asked"),
                      like: Texts0.nonEmpty(clean(j["like"], 32)), confidence: finiteNumber(j["confidence"]).flatMap { (0...1).contains($0) ? $0 : nil },
                      top: Texts0.nonEmpty(clean(j["top"], 48)), tentative: jsonBool(j["tentative"]) ?? false, note: Texts0.nonEmpty(clean(j["note"], 120)),
                      share: finiteNumber(j["share"]).flatMap { (0...1).contains($0) ? $0 : nil },
                      threshold: roundedInt(j["threshold"]).flatMap { ManageOp.thresholdRange.contains($0) ? $0 : nil })
        }

        /// 回答像要的模型的比例是百分之几（四舍五入，同电脑上的 cca、Mac App）：没有比例时是 nil
        public var sharePercent: Int? { share.map { Int(($0 * 100).rounded()) } }

        /// 认得的结论码（PROTOCOL 3.6）
        public static let verdicts: Set<String> = ["ok", "downgraded", "mismatch", "other_vendor", "unavailable", "limit", "login", "unscorable",
                                                   "not_model", "failed"]
        /// 照着说的结论码：认不出的当 failed（没检测成）
        public var shownVerdict: String { Self.verdicts.contains(verdict) ? verdict : "failed" }
        /// 比出来了（像什么、把握、比例才有意义）：正常、疑似降智、和要的不一样（other_vendor 是旧的疑似降智）
        public var compared: Bool { ["ok", "downgraded", "mismatch", "other_vendor"].contains(shownVerdict) }
        /// 要提醒的：疑似降智（other_vendor 是旧的疑似降智）
        public var alarming: Bool { ["downgraded", "other_vendor"].contains(shownVerdict) }
    }

    /// 最多认几个系列（status.rs 的 FP_MODELS）
    static let modelsMax = 4

    public let models: [Model]
    /// 什么时候检测的（旧的结果可能没有）
    public let checkedEpoch: Double?
    /// 用的参考数据是哪天的（2026-11-20：lm-detector 发布的那一份）
    public let dataDate: String?
    /// 在哪台设备上检测的（登录了这个账号的设备经 Team 共用一份结论；旧的结论、旧版的宿主是 nil）
    public let by: String?
    /// 是自动检测的（每天 6 点、18 点以后各一次）
    public let auto: Bool
    /// 主动检测要等到这个时候（电脑上的 cca 给的：上次检测以后 2 小时；能检测了、旧版的宿主是 nil。手机不自己算间隔）
    public let nextEpoch: Double?

    public init(models: [Model], checkedEpoch: Double? = nil, dataDate: String? = nil, by: String? = nil, auto: Bool = false, nextEpoch: Double? = nil) {
        self.models = models
        self.checkedEpoch = checkedEpoch
        self.dataDate = dataDate
        self.by = by
        self.auto = auto
        self.nextEpoch = nextEpoch
    }

    /// 一个系列都认不出时是 nil（同没检测过）
    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        var seen = Set<String>()
        let models = (j["models"] as? [Any] ?? []).prefix(Self.modelsMax).compactMap { Model(json: $0) }.filter { seen.insert($0.series).inserted }
        guard !models.isEmpty else { return nil }
        let day = clean(j["data"], 10)
        let digits = { (s: Substring) in !s.isEmpty && s.unicodeScalars.allSatisfy { ("0"..."9").contains($0) } }
        let parts = day.split(separator: "-", omittingEmptySubsequences: false)
        let dateOK = day.count == 10 && parts.count == 3 && parts.map(\.count) == [4, 2, 2] && parts.allSatisfy(digits)
        self.init(models: models, checkedEpoch: finiteNumber(j["at"]), dataDate: dateOK ? day : nil, by: Texts0.nonEmpty(clean(j["by"], 48)),
                  auto: jsonBool(j["auto"]) ?? false, nextEpoch: finiteNumber(j["next"]))
    }

    /// 有要提醒的（疑似降智）
    public var alarming: Bool { models.contains(where: \.alarming) }
}

/// 正在检测这个账号（宿主的 `fpb`，status.rs 取自 PROTOCOL 2.2 账号的 fingerprint_busy）：哪台设备在检测、什么时候开始的、是不是就是那台电脑、
/// 是不是还在排队
public struct AccountFingerprintBusy: Sendable, Equatable {
    /// 哪台设备（cca 给的名字；可能是空的）
    public let by: String
    public let since: Double?
    /// 就是放上来这份状态的那台电脑
    public let here: Bool
    /// 还在排队：那台电脑上一次只检测一个账号，前面有在检测的（旧版的宿主不给是 false）
    public let queued: Bool
    /// 排到了那台电脑、在等同一个 Team 里别的设备检测完（Team 里一次只有一台设备检测，cca 4.0.25 起）：等的是哪台；没在等、旧版的宿主是 nil
    public let waitBy: String?

    public init(by: String, since: Double? = nil, here: Bool = false, queued: Bool = false, waitBy: String? = nil) {
        self.by = by
        self.since = since
        self.here = here
        self.queued = queued
        self.waitBy = waitBy
    }

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        let queued = jsonBool(j["queued"]) ?? false
        self.init(by: clean(j["by"], 48), since: finiteNumber(j["since"]), here: jsonBool(j["here"]) ?? false, queued: queued,
                  waitBy: queued ? Texts0.nonEmpty(clean(j["wait_by"], 48)) : nil)
    }
}

/// 一台电脑放上来的那一份
public struct HostStatus: Sendable, Equatable {
    /// 账号最多认这么多个（宿主那边放不下的也不会更多：服务器只收 40 KB）
    public static let maxAccounts = 64

    /// 那台电脑叫什么（它自己的主机名）
    public let machine: String
    /// 照账号表的先后（三个工具的）
    public let accounts: [AccountStatus]
    /// 太多了、没放下的还有几个
    public let more: Int
    /// 那台电脑现在不让这台手机接入（改过）：没有账号
    public let off: Bool
    /// 账号太多、放不下，没带每周用量（各个账号的 weeks 都是 nil）
    public let weeksLeftOut: Bool
    /// 那台电脑的折合金额那几样（价格表的日期、上次统计的时间……）：cca 关了折合金额、旧版的宿主不给时是 nil
    public let cost: HostCost?
    /// 账号太多、放不下，没带折合金额（各个账号的 cost 都是 nil）
    public let costLeftOut: Bool
    /// 这个配对所在的 Team（那台电脑上这个 Team 的状态）；旧版的宿主不给是 nil
    public let team: HostTeam?
    /// 那台电脑上 cca 的版本（旧版的宿主不给是 nil）
    public let ccaVersion: String?
    /// 那台电脑上的 cca 有新版本时是哪个（Mac App 页顶的「cca 有新版本 X」：照那台电脑最近一次检查更新查到的）；没有、旧版的宿主不给是 nil
    public let update: String?
    /// 那台电脑的「远程会话」开关（之后在终端里启动的会话放不放进会话宿主、接不接得上）；旧版的宿主不给是 nil
    public let remoteOn: Bool?
    /// 那台电脑上在终端里启动的会话也用普通屏幕（config.json 的 remote_inline，cca remote inline on；远程启动的会话总是用）：远程管理的菜单里
    /// 开关它；旧版的宿主不给是 nil（不放这一项）
    public let inlineOn: Bool?
    /// 那台电脑的局域网直连（config.json 的 remote_lan，cca remote lan on|off，默认开）：远程管理的菜单里开关它；旧版的宿主不给是 nil（不放这一项）
    public let lanOn: Bool?
    /// 这台手机在那台电脑上能做什么：control（看和操作）、view（只看）；旧版的宿主不给是 nil
    public let allow: String?
    /// 那台电脑让这台手机管理它（远程管理：在手机上让它马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度，Manage.swift）；
    /// 没让、旧版的宿主不给是 false
    public let manage: Bool
    /// 「状态栏里显示本次金额」的开关（那台电脑的 config.json 的 cost_line，PROTOCOL 2.2 的 config.cost_line）：远程管理的菜单里开关它；
    /// 旧版的宿主不给是 nil（不放这一项）
    public let costLine: Bool?
    /// 那台电脑上 Codex 的自动审查按哪个模型的价格折算（PROTOCOL 2.2 的 config.cost_review）：远程管理的菜单里换它；旧版的宿主不给是 nil
    /// （不放这一项）
    public let costReview: HostCostReview?
    /// 那台电脑上模型检测的阈值（PROTOCOL 2.2 的 config.fingerprint_threshold）：账号页「模型检测」一节照它说，远程管理的菜单里改它；
    /// 旧版的宿主不给是 nil（不放这一项）
    public let fpThreshold: HostFpThreshold?
    /// 那台电脑上官方账号的会话限制（PROTOCOL 2.2 的 config.session_limits，cca 4.0.22 起）：远程管理的菜单里改它；旧版的宿主不给是 nil
    /// （不放这一项）
    public let sessionLimits: HostSessionLimits?
    /// 那台电脑的并行评审请哪个账号（PROTOCOL 2.2 的 config.reviewer）：远程管理的菜单里换它；旧版的宿主不给是 nil（不放这一项）
    public let reviewer: HostReviewer?
    /// 评审用的模型、思考强度、快速模式，能换成哪些（Review.swift）：评审账号这台手机看得到时才有；旧版的宿主不给是 nil（菜单里只能换账号）
    public let reviewerKnobs: HostReviewerKnobs?
    /// 三种工具的会话各请谁评审（宿主的 reviewers，新版的 cca 才有；照 claude、codex、agy 的先后）：远程管理的菜单里一种工具一块，MANAGE 的 reviewer
    /// 带上是哪种工具的会话（`t`）。旧版的宿主不给是空的：只有 reviewer（Claude Code 的会话的），菜单照旧
    public let reviewers: [HostToolReviewer]
    /// 那台电脑上的 cca 能让手机续接以前的会话（宿主的 resume_launch）；旧版的宿主不给是 false：手机上什么都不说
    public let resumeLaunch: Bool
    /// 这台手机能续接那台电脑上的会话（宿主的 resume）：会话、评审导图里带着 HostResume。能操作那台电脑的手机都能；4.2.6、4.2.7 的 cca 要在
    /// 电脑上另外打开
    public let canResume: Bool
    /// 选好的只管由谁评审，启动时打开了并行评审的会话才评审（宿主的 review_launch，cca 4.1.28 起：LaunchAsk 的 review）；旧版的宿主不给是
    /// false：选了以后，新启动的会话都评审。App 里的说法照它分
    public let reviewPerSession: Bool
    /// 那台电脑上并行评审评过的会话（宿主的 reviews_doc：最多 10 个，最后评审的在前）：「评审导图」。没评过、旧版的宿主没给、太长没放
    /// （reviewsLeftOut）时是空的；折合金额关着也有
    public let reviews: [HostReview]
    /// 太长、放不下，没带评过的会话（宿主给的 `"reviews": false`）
    public let reviewsLeftOut: Bool
    /// 能给账号的浏览器指定的机型和系统（宿主的 browser_macs，cca 4.1.0 起）：有账号能指定时才有
    public let macs: HostMacs?
    /// 那台电脑能一次备份所有账号的浏览器、一起开关自动同步（宿主的 browser_all，cca 4.1.1 起：ManageOp.browserBackupAll、browserSync）：有账号带着 browser
    /// 时才有，App 照它给「所有账号的浏览器」那一页；旧版的宿主不给是 false
    public let browserAll: Bool
    /// 那台电脑能「全部同步」（宿主的 browser_now，cca 4.1.2 起：ManageOp.browserSyncNow），「全部备份」只备份它管的账号（AccountBrowser.backsUp）；
    /// 旧版的宿主不给是 false：只有「全部备份并同步」
    public let browserNow: Bool
    /// 那台电脑能只同步一个账号的浏览器（宿主的 browser_now_one，cca 4.1.12 起：带着账号的 ManageOp.browserSyncNow）：有它才给「立即同步」
    public let browserNowOne: Bool
    /// 这个配对所在的 Team 的代理中转（宿主的 relay，同 PROTOCOL 2.2 的 config.relay）：那台电脑用得着的每一边一项（Relay.swift）；Team 没定中转、
    /// 旧版的宿主不给是空的
    public let relays: [HostRelay]
    /// 那台电脑上的 cca 能开多账号协作（看板、判别器的偏好表经远程管理要，Board.swift）：1 起是能；旧版的宿主不给是 0（远程管理的菜单里不放「判别器…」）
    public let swarm: Int
    /// 那台电脑上的 cca 有定时任务（宿主的 schedule，cca 4.2.9 起）：经远程管理看、加、改（Schedule.swift）；旧版的宿主不给是 false（不放「定时任务」）
    public let hasSchedule: Bool
    /// 那台电脑上启动前风控拦截的策略设置（宿主的 risk_settings，同 PROTOCOL 2.2 的 config.risk）；旧版宿主为 nil
    public let riskSettings: HostRiskSettings?
    /// 那台电脑按工具分域的多账号关联边、关联簇、30 天封号墓碑与豁免仓库（宿主的 risk，status.rs 的 host_risk_of）；旧版宿主为 nil
    public let risk: HostRisk?
    /// 那台电脑上的 Claude 墓碑（宿主的 cemetery，status.rs 的 host_cemetery_of）；旧版宿主、没有 Claude 账号时为 nil
    public let cemetery: HostCemetery?
    /// 触发 SafeGuard 的次数：那台电脑整机的那几样（宿主的 safeguard，各账号的在 AccountStatus.safeguard）；旧版的宿主是 nil
    public let safeguard: HostSafeguard?
    /// 那台电脑上无法识别账号的请求实际是哪些模型回答的（宿主的 act：Antigravity App 里的、直接运行 agy 的，各 Gemini 账号的页上是同一份；
    /// 各账号的在 AccountStatus.actualModels）；没有这样的请求、旧版的宿主是 nil
    public let actualModels: ActualModels?
    /// 那台电脑上 cca 报的问题（Mac App 页顶的提示条：文件读不了、账号表校验不过、共享设置有问题）
    public let problems: [HostProblem]
    /// 那台电脑封它的时间（那台电脑的钟）
    public let at: Double
    /// 查到时它在服务器上放了多久（服务器的钟，秒）
    public internal(set) var age: Double
    /// 这台手机什么时候拿到的（秒）
    public internal(set) var received: Double

    /// 演示数据、测试用：照放上来的那份 JSON 读；不是 v1 的是 nil
    public init?(json j: [String: Any], age: Double, received: Double) {
        guard jsonInt(j["v"]) == 1 else { return nil }
        machine = clean(j["machine"], 48)
        off = jsonBool(j["off"]) ?? false
        weeksLeftOut = jsonBool(j["weeks"]) == false
        cost = HostCost(json: j["cost"])
        costLeftOut = jsonBool(j["cost"]) == false
        team = HostTeam(json: j["team"])
        ccaVersion = Texts0.nonEmpty(clean(j["cca"], 32))
        update = Texts0.nonEmpty(clean(j["update"], 32))
        remoteOn = jsonBool(j["remote"])
        inlineOn = jsonBool(j["inline"])
        lanOn = jsonBool(j["lan"])
        allow = Texts0.nonEmpty(clean(j["allow"], 16))
        manage = jsonBool(j["manage"]) == true
        costLine = jsonBool(j["cost_line"])
        costReview = HostCostReview(json: j["cost_review"])
        fpThreshold = HostFpThreshold(json: j["fp_threshold"])
        sessionLimits = HostSessionLimits(json: j["session_limits"])
        reviewer = HostReviewer(json: j["reviewer"])
        reviewerKnobs = reviewer?.accountID == nil ? nil : HostReviewerKnobs(json: j["reviewer"])
        reviewers = HostToolReviewer.list(json: j["reviewers"])
        resumeLaunch = (jsonInt(j["resume_launch"]) ?? 0) > 0
        canResume = jsonBool(j["resume"]) == true
        reviewPerSession = (jsonInt(j["review_launch"]) ?? 0) > 0
        reviews = HostReview.list(json: j["reviews"])
        reviewsLeftOut = jsonBool(j["reviews"]) == false
        macs = HostMacs(json: j["browser_macs"])
        browserAll = jsonBool(j["browser_all"]) == true
        browserNow = jsonBool(j["browser_now"]) == true
        browserNowOne = jsonBool(j["browser_now_one"]) == true
        relays = HostRelay.list(json: j["relay"])
        swarm = max(jsonInt(j["swarm"]) ?? 0, 0)
        hasSchedule = (jsonInt(j["schedule"]) ?? 0) > 0
        riskSettings = HostRiskSettings(json: j["risk_settings"])
        risk = HostRisk(json: j["risk"])
        cemetery = HostCemetery(json: j["cemetery"])
        safeguard = HostSafeguard(json: j["safeguard"])
        actualModels = ActualModels(json: j["act"])
        problems = (j["problems"] as? [Any] ?? []).prefix(8).compactMap { HostProblem(json: $0) }
        var seen = Set<String>()
        accounts = (j["accounts"] as? [Any] ?? []).prefix(Self.maxAccounts).compactMap { AccountStatus(json: $0) }.filter { seen.insert($0.id).inserted }
        more = max(jsonInt(j["more"]) ?? 0, 0)
        at = finiteNumber(j["at"]) ?? 0
        self.age = max(age, 0)
        self.received = received
    }

    /// 放到服务器上的时间（照这台手机的钟：拿到的时间减去在服务器上放了多久）
    public var putAt: Double { received - age }
}

/// 那台电脑上模型检测的阈值（宿主的 fp_threshold，同 PROTOCOL 2.2 的 config.fingerprint_threshold）：回答像要的模型的比例不到它算疑似降智，
/// 每种工具一个（默认 60%）。改了以后已有的结果也照新的阈值说（电脑上的 cca 重新下结论，下一轮账号的状态里就是）。远程管理的菜单里改它
/// （ManageOp.fpThreshold）
public struct HostFpThreshold: Equatable, Sendable {
    /// 默认的（百分之几）
    public let defaultValue: Int
    /// 能选的（百分之几，从小到大，都在 ManageOp.thresholdRange 里）
    public let choices: [Int]
    /// 各工具现在的（工具名 → 百分之几；没给的照默认）
    public let tools: [String: Int]

    /// 最多认几个选项
    static let choicesMax = 99

    public init(defaultValue: Int, choices: [Int], tools: [String: Int]) {
        self.defaultValue = defaultValue
        self.choices = choices
        self.tools = tools
    }

    /// 不在 1～99 的、重复的选项不要；默认的不像样时照 60
    init?(json: Any?) {
        guard let d = json as? [String: Any] else { return nil }
        let range = ManageOp.thresholdRange
        let ok = { (n: Int?) in n.flatMap { range.contains($0) ? $0 : nil } }
        let picks = (d["choices"] as? [Any] ?? []).prefix(Self.choicesMax).compactMap { ok(roundedInt($0)) }
        let now = d["tools"] as? [String: Any] ?? [:]
        var tools: [String: Int] = [:]
        for t in LaunchTemplate.tools {
            if let v = ok(roundedInt(now[t])) { tools[t] = v }
        }
        self.init(defaultValue: ok(roundedInt(d["default"])) ?? 60, choices: Array(Set(picks)).sorted(), tools: tools)
    }

    /// 这种工具现在的阈值
    public func percent(_ tool: String) -> Int { tools[tool] ?? defaultValue }

    /// 菜单里给选的：电脑给的，加上现在的（在电脑上改成了别的数时）
    public func options(current: Int) -> [Int] { Array(Set(choices + [current])).sorted() }
}

/// 那台电脑上官方账号的会话限制（宿主的 session_limits，同 PROTOCOL 2.2 的 config.session_limits）：官方账号启动会话时照它限制（第三方 API 账号不限）。
/// Claude 的账号一组（名字带 claude_ 的）、ChatGPT 和 Gemini 的账号一组，各算各的；4.1.18 及以前的 cca 只有不带 claude_ 的，三种账号一起用。
/// 每一项现在的、默认的、能设的最大的、给选的几档，0 是不限（gap 是不用隔）。远程管理的菜单里改它（ManageOp.sessionLimit）
public struct HostSessionLimits: Equatable, Sendable {
    /// 限制的是什么，先后是菜单里列的先后：单账号同时运行几个、同一账号两次启动隔几秒、单账号 window 秒内启动几个、
    /// 这一组的所有账号 window 秒（短的、长的）内启动几个
    private static let whats = ["max", "gap", "acct", "burst", "global"]
    private static let claude = "claude_"
    /// 认得的几项，先后是菜单里列的先后（和电脑上 cca 的 KNOBS、Mac App 的设置一样）
    public static let keys = whats.map { claude + $0 } + whats

    /// 一项限制的是什么（Claude 的去掉前面的 claude_）
    public static func what(_ key: String) -> String { key.hasPrefix(claude) ? String(key.dropFirst(claude.count)) : key }

    /// 管哪种账号的：Claude 的，ChatGPT 和 Gemini 的，三种一起的（4.1.18 及以前的 cca）
    public enum Who: Sendable { case claude, others, all }

    /// 菜单里的一组：管哪种账号的、给了的几项
    public struct Group: Equatable, Sendable {
        public let who: Who
        public let keys: [String]

        public init(who: Who, keys: [String]) {
            self.who = who
            self.keys = keys
        }
    }

    public struct Item: Equatable, Sendable {
        public let value: Int
        public let defaultValue: Int
        /// 能设的最大的（最小是 0；不超过 ManageOp.sessionLimitRange）
        public let max: Int
        /// 能选的（从小到大，都在 0...max 里）
        public let choices: [Int]
        /// 按时间窗口算的那几项：窗口多长（秒，1 秒到一天）；别的是 nil
        public let window: Int?

        /// 最多认几个选项
        static let choicesMax = 64

        public init(value: Int, defaultValue: Int, max: Int, choices: [Int], window: Int? = nil) {
            self.value = value
            self.defaultValue = defaultValue
            self.max = max
            self.choices = choices
            self.window = window
        }

        /// 现在的、默认的不是整数时整项不要；超出范围的照范围收，不在范围里的、重复的选项不要
        init?(json: Any?) {
            guard let d = json as? [String: Any], let v = jsonInt(d["value"]), let def = jsonInt(d["default"]) else { return nil }
            let hi = Swift.min(Swift.max(jsonInt(d["max"]) ?? Swift.max(v, def), 0), ManageOp.sessionLimitRange.upperBound)
            let picks = (d["choices"] as? [Any] ?? []).prefix(Self.choicesMax).compactMap { jsonInt($0) }.filter { (0...hi).contains($0) }
            self.init(value: Swift.min(Swift.max(v, 0), hi), defaultValue: Swift.min(Swift.max(def, 0), hi), max: hi,
                      choices: Array(Set(picks)).sorted(), window: jsonInt(d["window"]).flatMap { (1...86_400).contains($0) ? $0 : nil })
        }

        /// 菜单里给选的：电脑给的，加上现在的（在电脑上改成了别的数时）
        public func options(current: Int) -> [Int] { Array(Set(choices + [current])).sorted() }
    }

    /// 电脑给了的、认得的几项（坏掉的那一项不要）
    public let items: [String: Item]

    /// 给了的几项，照 keys 的先后
    public var shown: [String] { Self.keys.filter { items[$0] != nil } }

    /// 菜单里分的组，Claude 的在前；没有 claude_ 开头的（4.1.18 及以前的 cca）是一组
    public var groups: [Group] {
        let claude = shown.filter { $0.hasPrefix(Self.claude) }, rest = shown.filter { !$0.hasPrefix(Self.claude) }
        guard !claude.isEmpty else { return [Group(who: .all, keys: rest)] }
        return [Group(who: .claude, keys: claude), Group(who: .others, keys: rest)].filter { !$0.keys.isEmpty }
    }

    public init(items: [String: Item]) {
        self.items = items
    }

    /// 不是对象的、一项都认不出的是 nil（旧版的宿主不给：菜单里没有这一项）
    init?(json: Any?) {
        guard let d = json as? [String: Any] else { return nil }
        var items: [String: Item] = [:]
        for k in Self.keys {
            if let i = Item(json: d[k]) { items[k] = i }
        }
        guard !items.isEmpty else { return nil }
        self.init(items: items)
    }
}

/// 那台电脑的并行评审请哪个账号（宿主的 reviewer，status.rs 的 reviewer_of，同 PROTOCOL 2.2 的 config.reviewer；三种工具的会话各一个的是 reviewers，
/// HostToolReviewer）：那种工具的会话每做完一轮，请另一种工具的那个账号在旁边看一遍。远程管理的菜单里换它（ManageOp.reviewer）
public enum HostReviewer: Equatable, Sendable {
    /// 关着
    case off
    /// 这台手机看得到的账号：哪种工具、账号的编号（AccountStatus.id）
    case account(tool: String, id: String)
    /// 这台手机看不到的账号（别的 Team 给的、那台电脑自己的）：只说有这回事
    case hidden(tool: String)
    /// 选的账号不在那台电脑的账号表里了
    case gone(tool: String)

    /// reviewing：被评审的是哪种工具的会话（宿主的 reviewer 是 Claude Code 的会话的）。不是对象的、没说开没开的、开着却说不出是哪种工具的、
    /// 说的工具当不了这种会话的评审的是 nil（菜单里不放这一项）；编号不像样的当看不到
    init?(json: Any?, reviewing: String = "claude") {
        guard let d = json as? [String: Any], let on = jsonBool(d["on"]) else { return nil }
        guard on else {
            self = .off
            return
        }
        guard let tool = d["tool"] as? String, Self.tools(reviewing: reviewing).contains(tool) else { return nil }
        if jsonBool(d["gone"]) == true {
            self = .gone(tool: tool)
        } else if let id = d["id"] as? String, lowerHex(id, 16) {
            self = .account(tool: tool, id: id)
        } else {
            self = .hidden(tool: tool)
        }
    }

    /// 能当 Claude Code 的会话的评审的工具（tools(reviewing: "claude")）
    public static let tools: [String] = ["codex", "agy"]

    /// 会话被评审的工具，照 cca 的 TOOLS 的先后（远程管理的菜单一种一块）
    public static let reviewed = ["claude", "codex", "agy"]

    /// 能当这种工具的会话的评审的：另外两种（辅助程序 review.rs 的 reviewer_tool）；认不出的工具是空的
    public static func tools(reviewing: String) -> [String] {
        reviewed.contains(reviewing) ? reviewed.filter { $0 != reviewing } : []
    }

    /// 选着的那个账号的编号：关着、看不到、不在了的是 nil
    public var accountID: String? {
        if case .account(_, let id) = self { return id }
        return nil
    }
}

/// 一种工具的会话请谁评审（宿主的 reviewers 里的一项，新版的 cca 才有：`{"claude": …, "codex": …, "agy": …}`，每一项和 reviewer 一个样子）：远程管理的菜单里
/// 一种工具一块。旧版的宿主只给 reviewer（Claude Code 的会话的那一块：HostStatus.reviewerBlocks）
public struct HostToolReviewer: Equatable, Sendable, Identifiable {
    /// 被评审的是哪种工具的会话：claude、codex、agy
    public let tool: String
    public let reviewer: HostReviewer
    /// 评审用的模型、思考强度、快速模式，能换成哪些：评审账号这台手机看得到、宿主给了 choices 时才有
    public let knobs: HostReviewerKnobs?

    public var id: String { tool }

    public init(tool: String, reviewer: HostReviewer, knobs: HostReviewerKnobs? = nil) {
        self.tool = tool
        self.reviewer = reviewer
        self.knobs = reviewer.accountID == nil ? nil : knobs
    }

    /// 宿主的 reviewers：照 HostReviewer.reviewed 的先后，认不出的工具、坏的那一项不放；不是对象的是空的
    static func list(json: Any?) -> [HostToolReviewer] {
        guard let d = json as? [String: Any] else { return [] }
        return HostReviewer.reviewed.compactMap { tool in
            HostReviewer(json: d[tool], reviewing: tool).map { HostToolReviewer(tool: tool, reviewer: $0, knobs: HostReviewerKnobs(json: d[tool])) }
        }
    }
}

extension HostStatus {
    /// 远程管理的菜单里「并行评审」的几块：新的宿主给了 reviewers 的是三种工具的会话各一块（MANAGE 的 reviewer 带 `t`）；旧版的只有 reviewer，
    /// 是 Claude Code 的会话那一块（不带 `t`，和以前一样）；都没有是空的（菜单里不放这一项）
    public var reviewerBlocks: [HostToolReviewer] {
        if !reviewers.isEmpty { return reviewers }
        return reviewer.map { [HostToolReviewer(tool: "claude", reviewer: $0, knobs: reviewerKnobs)] } ?? []
    }
}

/// 那台电脑上 Codex 的自动审查按哪个模型的价格折算（宿主的 cost_review，同 PROTOCOL 2.2 的 config.cost_review）：自动审查用的模型官方没有
/// 公开价格，那台电脑上的 cca 按这里的模型估算。远程管理的菜单里换它（ManageOp.costReview）
public struct HostCostReview: Equatable, Sendable {
    /// 能选的一项：模型名（发回去的那个）、好读的名字（那台电脑上的 cca 给的，没给时是模型名）
    public struct Choice: Equatable, Sendable, Identifiable {
        public let id: String
        public let name: String
    }

    /// 自动审查用的模型（会话记录里的模型名：按模型那一块里认它）
    public let model: String
    /// 现在按哪个模型的价格折算
    public let pricedAs: String
    /// 默认按哪个
    public let defaultModel: String
    /// 能选的，照那台电脑上 cca 价格表的先后（现在按的那个一定在里面）
    public let choices: [Choice]

    /// 最多认几项
    static let choicesMax = 32

    init?(json: Any?) {
        guard let d = json as? [String: Any] else { return nil }
        let model = clean(d["model"], 48), now = clean(d["as"], 48), def = clean(d["default"], 48)
        guard ManageOp.modelOK(model), ManageOp.modelOK(now) else { return nil }
        self.model = model
        pricedAs = now
        defaultModel = ManageOp.modelOK(def) ? def : now
        var seen = Set<String>()
        var list = (d["choices"] as? [Any] ?? []).prefix(Self.choicesMax).compactMap { x -> Choice? in
            guard let c = x as? [String: Any] else { return nil }
            let id = clean(c["id"], 48)
            guard ManageOp.modelOK(id), seen.insert(id).inserted else { return nil }
            return Choice(id: id, name: Texts0.nonEmpty(clean(c["name"], 48)) ?? id)
        }
        if !seen.contains(now) { list.append(Choice(id: now, name: now)) }
        choices = list
    }
}

/// 一个账号最近一次的出口检测（宿主的 `net`，取自 PROTOCOL 3.3 的 health：不带出口 IP、运营商、节点、说明）：结果、为什么没成、不可用的地区、纯净度、
/// DNS / WebRTC 的泄露检测、过时了没有、是不是现在的节点测的、是不是启动时测的。从没测过时宿主放的是 `{}`（checked 是 false）
public struct AccountNet: Sendable, Equatable {
    /// 测过没有
    public let checked: Bool
    /// ok、low_purity、restricted、no_exit、no_score、port_closed、api_ok、api_unreachable（PROTOCOL 3.3 的 result）
    public let result: String
    /// 出口在不可用的地区时是哪里
    public let region: String?
    /// 纯净度（0～100）和检测网站给的说法（「极度纯净」）；没有评分是 nil
    public let trust: Int?
    public let trustLabel: String?
    /// ok、leak、failed；WebRTC 另有 note（看到的地址和出口不同、但不是中国大陆的：只作提醒）；没测是 nil
    public let dns: String?
    public let webrtc: String?
    /// 超过 6 小时了
    public let stale: Bool
    /// 测的时候用的节点和账号现在的一样（换了节点就是旧结果）
    public let applies: Bool
    public let checkedEpoch: Double?
    /// 启动账号时测的（不然是在电脑上点了检测）
    public let atLaunch: Bool
    /// 拿不到出口 IP、接口连不上时的原因（cca 的一句话，没有句号，不带地址）；别的结果、旧版的宿主是 nil
    public let why: String?

    public init(result: String, region: String? = nil, trust: Int? = nil, trustLabel: String? = nil, dns: String? = nil, webrtc: String? = nil,
                stale: Bool = false, applies: Bool = true, checkedEpoch: Double? = nil, atLaunch: Bool = false, why: String? = nil) {
        self.result = result
        checked = !result.isEmpty
        self.region = region
        self.trust = trust
        self.trustLabel = trustLabel
        self.dns = dns
        self.webrtc = webrtc
        self.stale = stale
        self.applies = applies
        self.checkedEpoch = checkedEpoch
        self.atLaunch = atLaunch
        self.why = why
    }

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        self.init(result: clean(j["result"], 24), region: Texts0.nonEmpty(clean(j["region"], 32)),
                  trust: roundedInt(j["trust"]).map { min(max($0, 0), 100) }, trustLabel: Texts0.nonEmpty(clean(j["trust_label"], 16)),
                  dns: Texts0.nonEmpty(clean(j["dns"], 16)), webrtc: Texts0.nonEmpty(clean(j["webrtc"], 16)), stale: jsonBool(j["stale"]) ?? false,
                  applies: jsonBool(j["applies"]) ?? true, checkedEpoch: finiteNumber(j["at"]), atLaunch: clean(j["source"], 8) == "launch",
                  why: Texts0.nonEmpty(clean(j["why"], 64)))
    }

    /// 算数的那一份：测过、是现在的节点测的、没过时（Mac App 的 Diagnosis 只看这样的），不然是 nil
    public var current: AccountNet? { checked && applies && !stale ? self : nil }
    /// 出口有问题（Diagnosis.exitBad）：不可用的地区、拿不到出口 IP、端口无法连接、接口无法连接
    public var exitBad: Bool { ["restricted", "no_exit", "port_closed", "api_unreachable"].contains(result) }
    /// DNS 或 WebRTC 有泄露风险（WebRTC 的 note 只作提醒，不算；Mac App 的 hasLeak）
    public var hasLeak: Bool { dns == "leak" || webrtc == "leak" }
}

/// 那台电脑上 cca 报的一个问题（宿主的 `problems`，Mac App 页顶的提示条）：原因码、哪个工具、共享设置里的哪几项（来源和配置键，不带值）。
/// 不带说明（里面有路径、账号表的键）
public struct HostProblem: Sendable, Equatable {
    /// config_unreadable、table_unreadable、account_unreadable（文件读不了，PROTOCOL 2.2 的 errors）、table_invalid（账号表校验不过：启动账号会失败）、
    /// settings_problems（共享设置里有会盖掉账号代理、接口或凭证的项）；3.8.0 起还有 usage_consent、usage_failed（界面 App 后台刷新这个工具的
    /// 用量要同意、没查成）、core_down（内置代理停了）；3.8.13 起还有 update_token（私有版收不到更新：GitHub 不认存着的令牌、还没有令牌）。
    /// 先后照 Mac App 页顶的
    public let code: String
    /// claude、codex、agy；不是哪个工具的（config.json 读不了）是 nil
    public let tool: String?
    /// 共享设置里的那几项（settings.json:ANTHROPIC_BASE_URL 这样的）
    public let items: [String]

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        code = clean(j["code"], 32)
        guard !code.isEmpty else { return nil }
        tool = Texts0.nonEmpty(clean(j["tool"], 16))
        items = (j["items"] as? [Any] ?? []).prefix(6).map { clean($0, 64) }.filter { !$0.isEmpty }
    }
}

/// P 派生的“账号的状态”的密钥
func statusKeys(_ p: Bytes) -> SealKeys {
    SealKeys(from: Mac(key: hmac(p, Bytes(utf8: "cca-remote/v1/status"))))
}

/// 解开一份：认证带着配对编号（别的配对的、别的密钥封的、会话的说明、通知都解不开）；不是 v1 的、样子不对的是 nil
func statusOpen(_ keys: SealKeys, pid: String, _ blob: Any?, age: Double, received: Double) -> HostStatus? {
    guard let pt = unseal("cca-remote-status", keys, [pid], blob), let raw = statusPlain(pt), let j = parsed(raw) else { return nil }
    return HostStatus(json: j, age: age, received: received)
}

/// 解开的明文（server/README.md「账号的状态」）：3.8.0 起是用 zlib（RFC 1950）压过的 JSON，以前的 cca 放的是没压过的（第一个字节是 `{`）；
/// 后面补的空格不管。解出来最多 limit 个字节，再长的、坏了的是 nil
func statusPlain(_ pt: Bytes, limit: Int = 4 << 20) -> Bytes? {
    guard let first = pt.first else { return nil }
    if first == UInt8(ascii: "{") { return pt }
    // zlib 的头：deflate（CM 是 8）、窗口不大于 32K、两个字节合起来是 31 的倍数、没有预设的字典
    guard pt.count > 2, first & 0x0f == 8, first >> 4 <= 7, (Int(first) << 8 | Int(pt[1])) % 31 == 0, pt[1] & 0x20 == 0 else { return nil }
    let body = Bytes(pt[2...])
    // compression_decode_buffer 解的是 raw deflate：解到最后一块结束就停，后面的校验和、补的空格不管。缓冲区写满了说明可能没解完：
    // 加大了再解一遍，到 limit 还满着就是太长
    var size = min(max(body.count * 8, 64 << 10), limit + 1)
    while true {
        var out = Bytes(repeating: 0, count: size)
        let n = body.withUnsafeBufferPointer { src in
            out.withUnsafeMutableBufferPointer { dst in
                compression_decode_buffer(dst.baseAddress!, dst.count, src.baseAddress!, src.count, nil, COMPRESSION_ZLIB)
            }
        }
        guard n > 0 else { return nil }
        if n < size { return Array(out[..<n]) }
        guard size <= limit else { return nil }
        size = min(size * 4, limit + 1)
    }
}

/// 额度的通知（宿主的 status.rs 推的，Push.swift 解开）：哪个账号的哪个窗口用完了、恢复了
public struct UsageNote: Sendable, Equatable {
    public enum Event: String, Sendable {
        case usedUp = "used_up"
        case back
    }

    public let event: Event
    /// 哪个账号（AccountStatus.id）
    public let account: String
    /// 会话的说明里的账号摘要（没有是空的）
    public let aid: String
    public let tool: String
    public let name: String
    public let slot: QuotaSlot
    /// 什么时候重置（恢复的那一条是恢复的时间）；不知道是 nil
    public let resetsEpoch: Double?

    init?(json j: [String: Any]) {
        guard let e = (j["event"] as? String).flatMap(Event.init(rawValue:)), let a = j["account"] as? String, lowerHex(a, 16),
              let s = (j["window"] as? String).flatMap(QuotaSlot.init(rawValue:))
        else { return nil }
        event = e
        account = a
        aid = (j["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
        tool = clean(j["tool"], 16)
        name = clean(j["name"], 64)
        slot = s
        resetsEpoch = finiteNumber(j["resets_epoch"])
    }
}

/// 额度的几句话（App 和通知扩展用同一份；说法照 Mac App 的 Texts：backTime、backAt、resetText）
public enum UsageText {
    static let weekdays = ["日", "一", "二", "三", "四", "五", "六"]

    /// “09:00”
    public static func clock(_ epoch: Double, calendar: Calendar = .current) -> String {
        let c = calendar.dateComponents([.hour, .minute], from: Date(timeIntervalSince1970: epoch))
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    /// “周二 09:00”
    public static func weekdayTime(_ epoch: Double, calendar: Calendar = .current) -> String {
        let c = calendar.dateComponents([.weekday], from: Date(timeIntervalSince1970: epoch))
        return "周" + weekdays[((c.weekday ?? 1) - 1 + 7) % 7] + " " + clock(epoch, calendar: calendar)
    }

    /// 额度用完的账号几点恢复：今天的“16:00”，明天的“明天 09:00”，再远“周二 16:00”；today 写在今天的时间前面
    public static func backTime(epoch: Double, now: Double, calendar: Calendar = .current, today: String = "") -> String {
        let d = Date(timeIntervalSince1970: epoch), n = Date(timeIntervalSince1970: now)
        if calendar.isDate(d, inSameDayAs: n) { return today + clock(epoch, calendar: calendar) }
        if let t = calendar.date(byAdding: .day, value: 1, to: n), calendar.isDate(d, inSameDayAs: t) {
            return "明天 " + clock(epoch, calendar: calendar)
        }
        return weekdayTime(epoch, calendar: calendar)
    }

    /// “16:00 恢复”；时间已经过了是“马上恢复”（等那台电脑下一次查到新的用量）
    public static func backAt(epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        epoch <= now ? "马上恢复" : backTime(epoch: epoch, now: now, calendar: calendar) + " 恢复"
    }

    /// 窗口的叫法
    public static func window(_ s: QuotaSlot) -> String {
        s == .fiveHour ? "5 小时" : "本周"
    }

    /// 账号是哪个工具的（和 Mac 的 Texts.product、status.rs 写的 label 一样：Claude、ChatGPT、Gemini）
    public static func product(_ tool: String) -> String {
        switch tool {
        case "claude": return "Claude"
        case "codex": return "ChatGPT"
        case "agy": return "Gemini"
        default: return tool
        }
    }

    /// 额度的通知弹出来的标题、正文（时间照这台手机的时区写）：「额度用完了」「5 小时的额度用完了，16:00 恢复」；
    /// 「额度恢复了」「本周的额度恢复了，可以接着用了」
    public static func note(_ u: UsageNote, now: Double, calendar: Calendar = .current) -> (title: String, body: String) {
        let w = window(u.slot)
        switch u.event {
        case .usedUp:
            let at = u.resetsEpoch.flatMap { $0 > now ? "，" + backTime(epoch: $0, now: now, calendar: calendar) + " 恢复" : nil } ?? ""
            return ("额度用完了", "\(w)的额度用完了" + at)
        case .back:
            return ("额度恢复了", "\(w)的额度恢复了，可以接着用了")
        }
    }

    /// 副标题里机器名后面的那一段：「工作 · Claude」
    public static func who(_ u: UsageNote) -> String {
        [Texts0.nonEmpty(u.name), Texts0.nonEmpty(product(u.tool))].compactMap { $0 }.joined(separator: " · ")
    }
}

/// 这里自己用的小工具（App 里的 Texts 另有一份）
enum Texts0 {
    static func nonEmpty(_ s: String?) -> String? {
        guard let s, !s.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        return s
    }
}
