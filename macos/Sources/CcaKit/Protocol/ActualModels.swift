import Foundation

/// 实际回答的是不是选的模型（PROTOCOL 2.2 的 `actual_models.rows[].verdict`）。结论由 cca 判，App 只照着说、上色
struct ActualVerdict: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 就是选的模型
    static let same = ActualVerdict(rawValue: "same")
    /// 选的模型的变体：名字比选的多出几段（多半是灰度、试验中的版本）
    static let variant = ActualVerdict(rawValue: "variant")
    /// 不是选的模型（别的系列、别的版本、别的思考的档）
    static let other = ActualVerdict(rawValue: "other")
    static let allKnown: [ActualVerdict] = [.same, .variant, .other]

    /// 界面上照哪个说：cca 以后多出的别的结论当不一致
    var shown: ActualVerdict { isKnown ? self : .other }
}

/// 请求是从哪来的（`rows[].source`）：agy 命令行、Antigravity App
struct ActualSource: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let cli = ActualSource(rawValue: "cli")
    static let app = ActualSource(rawValue: "app")
    static let allKnown: [ActualSource] = [.cli, .app]
}

/// 实际模型（PROTOCOL 2.2 的 `tools[].accounts[].actual_models`、顶层 `actual_models.unattributed`）：近 `days` 天每次请求选的模型，和服务器报的、
/// 实际回答的模型是否一致。读的是 Antigravity 自己的会话库，只有 Gemini 的官方账号有（`features.actual_models`）；折合金额关着、
/// 近 30 天没有请求、旧版 cca 为 nil。
struct ActualModels: Decodable, Sendable, Equatable {
    /// 一种：一致的那几行不分选的是哪种写法、哪一档（`asked` 是 nil）
    struct Row: Decodable, Sendable, Equatable, Identifiable {
        var source: ActualSource
        var asked: String?
        var actual: String
        var verdict: ActualVerdict
        var requests: Int
        /// 头一次、最近一次所在的小时
        var firstEpoch: Double?
        var lastEpoch: Double?

        var id: String { "\(source.rawValue)|\(asked ?? "")|\(actual)" }

        enum CodingKeys: String, CodingKey {
            case source, asked, actual, verdict, requests
            case firstEpoch = "first_epoch"
            case lastEpoch = "last_epoch"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let name = nonEmpty(c.string(.actual)) else {
                throw DecodingError.dataCorruptedError(forKey: .actual, in: c, debugDescription: "缺 actual")
            }
            actual = name
            source = c.lossy(ActualSource.self, .source) ?? .cli
            asked = nonEmpty(c.string(.asked))
            verdict = c.lossy(ActualVerdict.self, .verdict) ?? .other
            requests = max(c.int(.requests) ?? 0, 0)
            firstEpoch = c.double(.firstEpoch)
            lastEpoch = c.double(.lastEpoch)
        }
    }

    /// 看的是近几天的
    var days: Int
    /// 一共几次请求、其中几次与选的模型不一致（变体也算）
    var requests: Int
    var differs: Int
    /// 不一致的在前（最近的在前），一致的在后（次数多的在前）
    var rows: [Row]
    /// 没列出的还有几种
    var more: Int

    enum CodingKeys: String, CodingKey { case days, requests, differs, rows, more }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        rows = c.lossyArray(Row.self, .rows) ?? []
        days = max(c.int(.days) ?? 30, 1)
        requests = max(c.int(.requests) ?? rows.reduce(0) { $0 + $1.requests }, 0)
        differs = min(max(c.int(.differs) ?? 0, 0), requests)
        more = max(c.int(.more) ?? 0, 0)
    }

    /// 有没有不是命令行里的请求（App 里的）：有时每一行都写来源
    var showsSource: Bool { rows.contains { $0.source != .cli } }
}

/// `_gui state` 顶层的 `actual_models`（PROTOCOL 2.2）：无法识别账号的那一份（Antigravity App 里的请求、直接运行 agy 的请求：各 Gemini
/// 账号共用同一份会话库）。折合金额用不了、没启用 Antigravity、旧版 cca 整个为 nil
struct StateActualModels: Decodable, Sendable, Equatable {
    var days: Int
    var unattributed: ActualModels?

    enum CodingKeys: String, CodingKey { case days, unattributed }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        days = max(c.int(.days) ?? 30, 1)
        unattributed = c.lossy(ActualModels.self, .unattributed).flatMap { $0.rows.isEmpty ? nil : $0 }
    }
}
