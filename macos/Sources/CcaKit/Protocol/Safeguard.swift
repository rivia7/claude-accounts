import Foundation

/// 触发 SafeGuard 的次数：今天、这一周（周一起）、这个月、数得到的全部（PROTOCOL 2.2 的 `safeguard`）。
struct SafeguardCounts: Decodable, Sendable, Equatable {
    var today: Int
    var week: Int
    var month: Int
    var total: Int

    enum CodingKeys: String, CodingKey { case today, week, month, total }

    init(today: Int = 0, week: Int = 0, month: Int = 0, total: Int = 0) {
        self.today = today
        self.week = week
        self.month = month
        self.total = total
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let t = c.int(.total) else {
            throw DecodingError.dataCorruptedError(forKey: .total, in: c, debugDescription: "缺 total")
        }
        total = max(t, 0)
        today = max(c.int(.today) ?? 0, 0)
        week = max(c.int(.week) ?? 0, 0)
        month = max(c.int(.month) ?? 0, 0)
    }
}

/// 一个 Claude 账号触发 SafeGuard 的次数、按次数退避的提醒（`tools[].accounts[].safeguard`，PROTOCOL 2.2）：都是 cca 算好的，App 只比时间。
/// 第三方 API 账号也有；ChatGPT、Gemini 的账号和旧版 cca 没有（nil）。
struct AccountSafeguard: Decodable, Sendable, Equatable {
    /// 一类几次：`text` 是给人看的说法（不认得的类别是官方的原名）
    struct Kind: Decodable, Sendable, Equatable, Identifiable {
        var code: String
        var text: String
        var count: Int

        var id: String { code }

        enum CodingKeys: String, CodingKey { case code, text, count }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let n = c.int(.count), n > 0 else {
                throw DecodingError.dataCorruptedError(forKey: .count, in: c, debugDescription: "缺 count")
            }
            count = n
            code = c.string(.code) ?? ""
            text = nonEmpty(c.string(.text)) ?? code
        }
    }

    /// 建议停到什么时候、停多久（分钟）
    struct Pause: Decodable, Sendable, Equatable {
        var minutes: Int
        var untilEpoch: Double

        enum CodingKeys: String, CodingKey {
            case minutes
            case untilEpoch = "until_epoch"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let t = c.double(.untilEpoch) else {
                throw DecodingError.dataCorruptedError(forKey: .untilEpoch, in: c, debugDescription: "缺 until_epoch")
            }
            untilEpoch = t
            minutes = max(c.int(.minutes) ?? 0, 0)
        }
    }

    /// cca 算这一份时的（过了零点还没重读状态时用 `StateSafeguard.counts`）
    var counts: SafeguardCounts
    var lastEpoch: Double?
    var kinds: [Kind]
    var level: Int
    var pause: Pause?
    /// 再触发一次建议停多久（分钟）
    var nextMinutes: Int
    /// 最近一次该弹通知的是哪一次触发
    var alertEpoch: Double?

    enum CodingKeys: String, CodingKey {
        case kinds, level, pause
        case lastEpoch = "last_epoch"
        case nextMinutes = "next_minutes"
        case alertEpoch = "alert_epoch"
    }

    init(from decoder: Decoder) throws {
        counts = try SafeguardCounts(from: decoder)
        let c = try decoder.container(keyedBy: CodingKeys.self)
        lastEpoch = c.double(.lastEpoch)
        kinds = c.lossyArray(Kind.self, .kinds) ?? []
        level = max(c.int(.level) ?? 0, 0)
        pause = c.lossy(Pause.self, .pause)
        nextMinutes = max(c.int(.nextMinutes) ?? 0, 0)
        alertEpoch = c.double(.alertEpoch)
    }

    /// 建议停到什么时候；没有、过了的是 nil
    func pausedUntil(now: Double) -> Double? { pause.flatMap { $0.untilEpoch > now ? $0.untilEpoch : nil } }
}

/// 整机的（`_gui state` 顶层的 `safeguard`，PROTOCOL 2.2）：数着没有、提不提醒、从什么时候起，和今天、这一周、这个月到什么时候。
struct StateSafeguard: Decodable, Sendable, Equatable {
    /// 数着没有：折合金额关着时没人读会话记录，数不了（以前数到的照样有）
    var on: Bool
    /// 触发以后提不提醒（`config.risk.safeguard`）
    var warn: Bool
    /// 从什么时候起的会话记录都看过；还没统计过是 nil
    var sinceEpoch: Double?
    var dayEndsEpoch: Double?
    var weekEndsEpoch: Double?
    var monthEndsEpoch: Double?
    /// 认不出是哪个账号的
    var unattributed: SafeguardCounts

    enum CodingKeys: String, CodingKey {
        case on, warn, unattributed
        case sinceEpoch = "since_epoch"
        case dayEndsEpoch = "day_ends_epoch"
        case weekEndsEpoch = "week_ends_epoch"
        case monthEndsEpoch = "month_ends_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let o = c.bool(.on) else {
            throw DecodingError.dataCorruptedError(forKey: .on, in: c, debugDescription: "缺 on")
        }
        on = o
        warn = c.bool(.warn) ?? false
        sinceEpoch = c.double(.sinceEpoch)
        dayEndsEpoch = c.double(.dayEndsEpoch)
        weekEndsEpoch = c.double(.weekEndsEpoch)
        monthEndsEpoch = c.double(.monthEndsEpoch)
        unattributed = c.lossy(SafeguardCounts.self, .unattributed) ?? SafeguardCounts()
    }

    /// 照现在的时间显示的次数：今天、这一周、这个月已经过了的是 0（没有别的变化时状态不会重读）
    func counts(_ c: SafeguardCounts, now: Double) -> SafeguardCounts {
        let open = { (ends: Double?) in ends.map { now < $0 } ?? true }
        return SafeguardCounts(today: open(dayEndsEpoch) ? c.today : 0, week: open(weekEndsEpoch) ? c.week : 0,
                               month: open(monthEndsEpoch) ? c.month : 0, total: c.total)
    }
}
