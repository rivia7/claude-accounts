import Foundation

/// 官方账号的会话限制（PROTOCOL 2.2 的 `config.session_limits`，cca 4.0.22 起；`cca session-limits`）：三种工具的官方账号启动会话时照它限制，
/// 第三方 API 账号不限。每一项现在的、默认的、能设的最大的、设置里给选的几档；数都是整数，0 是不限（`gap` 是不用隔）
struct SessionLimitsSetting: Decodable, Sendable, Equatable {
    /// 认得的几项，先后是设置里列的先后（和 cca 的 `KNOBS` 一样）；cca 以后加的、App 不认得的不显示
    enum Key: String, CodingKey, CaseIterable, Sendable {
        /// 单账号同时运行的会话最多几个
        case max
        /// 同一账号两次启动至少隔几秒
        case gap
        /// 单账号 `window` 秒内最多启动几个
        case acct
        /// 所有官方账号 `window` 秒（短的那个）内最多启动几个
        case burst
        /// 所有官方账号 `window` 秒（长的那个）内最多启动几个
        case global
    }

    struct Item: Decodable, Sendable, Equatable {
        var value: Int
        var defaultValue: Int
        /// 能设的最大的（最小是 0）
        var max: Int
        /// 设置里给选的（从小到大，都在 0...max 里）
        var choices: [Int]
        /// 按时间窗口算的那几项：窗口多长（秒）；别的是 nil
        var window: Int?

        enum CodingKeys: String, CodingKey {
            case value, max, choices, window
            case defaultValue = "default"
        }

        init(value: Int, defaultValue: Int, max: Int, choices: [Int], window: Int? = nil) {
            self.value = value
            self.defaultValue = defaultValue
            self.max = max
            self.choices = choices
            self.window = window
        }

        /// 现在的、默认的不像样（缺、不是整数）时整项不要；超出范围的照范围收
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
            window = c.int(.window).flatMap { $0 > 0 ? $0 : nil }
        }

        /// 设置里给选的：cca 给的，加上现在的（在终端里改成了别的数时）
        func options(current: Int) -> [Int] { Array(Set(choices + [current])).sorted() }
    }

    /// cca 给了的几项（坏掉的那一项不要，别的照样用）
    var items: [Key: Item]

    /// 给了的几项，照 `Key` 的先后
    var keys: [Key] { Key.allCases.filter { items[$0] != nil } }

    init(items: [Key: Item]) {
        self.items = items
    }

    /// 一项都没有的不要（当作旧版 cca：设置里不给这一节）
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        var items: [Key: Item] = [:]
        for k in Key.allCases {
            if let i = c.lossy(Item.self, k) { items[k] = i }
        }
        guard !items.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "没有认得的项"))
        }
        self.items = items
    }
}
