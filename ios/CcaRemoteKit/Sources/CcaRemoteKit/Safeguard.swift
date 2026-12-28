// 每个 Claude 账号触发 SafeGuard 的次数、按次数退避的提醒（宿主的 status.rs 放上来的 safeguard 和 accounts[].sg；Mac App 的是 PROTOCOL 2.2 的
// safeguard），和触发时推来的那条通知（Push.swift 解开）。数字、建议停多久都是电脑上的 cca 算好的，手机不重算，只比时间。docs/dev/risk.md「SafeGuard」
import Foundation

/// 今天、这一周（周一起）、这个月、数得到的全部各几次
public struct SafeguardCounts: Equatable, Sendable {
    public var today: Int
    public var week: Int
    public var month: Int
    public var total: Int

    public init(today: Int = 0, week: Int = 0, month: Int = 0, total: Int = 0) {
        self.today = today
        self.week = week
        self.month = month
        self.total = total
    }
}

/// 一个 Claude 账号触发过几次、现在建议停到什么时候（宿主的 `accounts[].sg`，status.rs 的 `guard_of`；第三方 API 账号也有）。
/// 没触发过的、ChatGPT 和 Gemini 的账号、旧版的宿主不给：nil
public struct AccountSafeguard: Equatable, Sendable {
    /// 一类几次：text 是给人看的说法（不认得的类别是官方的原名），code 空的是没写类别
    public struct Kind: Equatable, Sendable, Identifiable {
        public let code: String
        public let text: String
        public let count: Int

        public var id: String { code }

        public init(code: String, text: String, count: Int) {
            self.code = code
            self.text = text
            self.count = count
        }

        init?(json: Any?) {
            guard let j = json as? [Any], j.count == 3, let n = roundedInt(j[2]), n > 0 else { return nil }
            let code = clean(j[0], 40)
            self.init(code: code, text: Texts0.nonEmpty(clean(j[1], 40)) ?? code, count: n)
        }
    }

    static let kindsMax = 6

    /// 那台电脑封它的时候的（过了零点还没有新的状态时用 `HostSafeguard.counts`）
    public let counts: SafeguardCounts
    public let lastEpoch: Double?
    /// 各类几次（多的在前，没写类别的在最后）
    public let kinds: [Kind]
    /// 建议停到什么时候（过没过照现在的时间看：`pausedUntil`）；没有、那台电脑关着提醒的是 nil
    public let untilEpoch: Double?
    /// 建议停多久、再触发一次建议停多久（分钟）
    public let minutes: Int
    public let nextMinutes: Int

    init?(json: Any?) {
        guard let j = json as? [String: Any], let total = roundedInt(j["t"]), total > 0 else { return nil }
        let n = { (k: String) in max(roundedInt(j[k]) ?? 0, 0) }
        counts = SafeguardCounts(today: n("d"), week: n("w"), month: n("m"), total: total)
        lastEpoch = finiteNumber(j["last"])
        kinds = (j["k"] as? [Any] ?? []).prefix(Self.kindsMax).compactMap(Kind.init(json:))
        untilEpoch = finiteNumber(j["until"])
        minutes = n("mins")
        nextMinutes = n("next")
    }

    /// 建议停到什么时候；没有、过了的是 nil
    public func pausedUntil(now: Double) -> Double? { untilEpoch.flatMap { $0 > now ? $0 : nil } }
}

/// 整机的（宿主的 `safeguard`）：数着没有、提不提醒、从什么时候起，今天、这一周、这个月到什么时候。旧版的宿主不给：nil（没有「SafeGuard」那一样）
public struct HostSafeguard: Equatable, Sendable {
    /// 数着没有：那台电脑的折合金额关着时会话记录没人读，数不了（以前数到的照样有）
    public let on: Bool
    /// 触发以后提不提醒（`risk_settings` 的 safeguard；远程管理能改：ManageOp.riskSafeguard）
    public let warn: Bool
    /// 从什么时候起的会话记录都看过；还没统计过是 nil
    public let sinceEpoch: Double?
    public let dayEndsEpoch: Double?
    public let weekEndsEpoch: Double?
    public let monthEndsEpoch: Double?
    /// 认不出是哪个账号的一共几次
    public let unattributed: Int

    init?(json: Any?) {
        guard let j = json as? [String: Any], let on = jsonBool(j["on"]) else { return nil }
        self.on = on
        warn = jsonBool(j["warn"]) == true
        sinceEpoch = finiteNumber(j["since"])
        let ends = j["ends"] as? [Any] ?? []
        let end = { (i: Int) in i < ends.count ? finiteNumber(ends[i]) : nil }
        dayEndsEpoch = end(0)
        weekEndsEpoch = end(1)
        monthEndsEpoch = end(2)
        unattributed = max(roundedInt(j["none"]) ?? 0, 0)
    }

    /// 照现在的时间显示的次数：今天、这一周、这个月已经过了的是 0（电脑睡着时放着的还是以前的）
    public func counts(_ c: SafeguardCounts, now: Double) -> SafeguardCounts {
        let open = { (ends: Double?) in ends.map { now < $0 } ?? true }
        return SafeguardCounts(today: open(dayEndsEpoch) ? c.today : 0, week: open(weekEndsEpoch) ? c.week : 0,
                               month: open(monthEndsEpoch) ? c.month : 0, total: c.total)
    }
}

/// 触发 SafeGuard 的通知（宿主的 status.rs 的 `slow_note` 推的）：哪个账号、今天第几次、建议停到什么时候
public struct SafeguardNote: Equatable, Sendable {
    /// 哪个账号（AccountStatus.id）
    public let account: String
    /// 会话的说明里的账号摘要（没有是空的）
    public let aid: String
    public let tool: String
    public let name: String
    /// 今天第几次；零点以前触发的是 0
    public let today: Int
    public let untilEpoch: Double

    init?(json: Any?) {
        guard let j = json as? [String: Any], let a = j["account"] as? String, lowerHex(a, 16), let until = finiteNumber(j["until_epoch"]) else { return nil }
        account = a
        aid = (j["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
        tool = clean(j["tool"], 16)
        name = clean(j["name"], 64)
        today = max(roundedInt(j["today"]) ?? 0, 0)
        untilEpoch = until
    }
}

/// SafeGuard 的几句话（App 和通知扩展用同一份；说法照 Mac App 的 Texts.safeguard…）
public enum SafeguardText {
    /// 「建议停到 16:00」（明天的写「明天 09:30」）
    public static func pause(until: Double, now: Double, calendar: Calendar = .current) -> String {
        "建议停到 " + UsageText.backTime(epoch: until, now: now, calendar: calendar)
    }

    /// 通知弹出来的标题、正文（时间照这台手机的时区写）：「触发了 SafeGuard」「今天第 2 次，建议停到 16:00 再用」；送到时已经过了的不说停到几点
    public static func note(_ n: SafeguardNote, now: Double, calendar: Calendar = .current) -> (title: String, body: String) {
        let nth = n.today > 0 ? "今天第 \(n.today) 次" : ""
        let stop = n.untilEpoch > now ? pause(until: n.untilEpoch, now: now, calendar: calendar) + " 再用" : ""
        let body = [nth, stop].filter { !$0.isEmpty }.joined(separator: "，")
        return ("触发了 SafeGuard", body.isEmpty ? "别把同样的内容再发一遍" : body)
    }

    /// 副标题里机器名后面的那一段：「工作 · Claude」
    public static func who(_ n: SafeguardNote) -> String {
        [Texts0.nonEmpty(n.name), Texts0.nonEmpty(UsageText.product(n.tool))].compactMap { $0 }.joined(separator: " · ")
    }
}
