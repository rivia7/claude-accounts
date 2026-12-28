// 实际模型：每次请求选的模型，和服务器报的、实际回答的模型是否一致（宿主的 status.rs 放上来的 accounts[].act，和整机的 act：那台电脑上
// 无法识别账号的那一份；Mac App 的是 PROTOCOL 2.2 的 actual_models）。读的是 Antigravity 自己的会话库，结论是电脑上的 cca 判的，手机只照着说、
// 上色，不重算。docs/dev/cost.md「实际模型」
import Foundation

/// 近多少天的请求实际是哪些模型回答的（宿主的 `act`，status.rs 的 `act_of`）：一个 Gemini 账号的，或者那台电脑上无法识别账号的那一份
/// （Antigravity App 里的、直接运行 agy 的）。没有请求记录的、别的工具的账号、旧版的宿主不给：nil
public struct ActualModels: Equatable, Sendable {
    /// 一种：来源、选的模型、实际模型都一样的请求合成一行
    public struct Row: Equatable, Sendable, Identifiable {
        /// 结论码：same（一致）、variant（变体：名称比选的模型多出几段）、other（不一致）；认不出的（更新的 cca 加的）照 other 说
        public let verdict: String
        /// 来源：cli（命令行）、app（Antigravity App）；认不出的照原样写
        public let source: String
        /// 选的模型（界面上的叫法，Gemini Carbon (High)）；一致的那几行没有（几种写法、几档并成了一行）
        public let asked: String?
        /// 服务器报的模型名
        public let actual: String
        public let requests: Int
        /// 头一次、最近一次（所在的小时）
        public let firstEpoch: Double?
        public let lastEpoch: Double?

        public var id: String { "\(source)|\(asked ?? "")|\(actual)" }

        public init(verdict: String, source: String = "cli", asked: String? = nil, actual: String, requests: Int, firstEpoch: Double? = nil,
                    lastEpoch: Double? = nil) {
            self.verdict = verdict
            self.source = source
            self.asked = asked
            self.actual = actual
            self.requests = requests
            self.firstEpoch = firstEpoch
            self.lastEpoch = lastEpoch
        }

        /// `[结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]`（以后的 cca 可能在后面再加）：没有实际模型的、结论码不像样（不是小写字母和
        /// 下划线）的不要；没写来源的算命令行
        init?(json: Any?) {
            guard let j = json as? [Any], j.count >= 5 else { return nil }
            let verdict = clean(j[0], 8), actual = clean(j[3], 64)
            guard !actual.isEmpty, !verdict.isEmpty, verdict.unicodeScalars.allSatisfy({ ("a"..."z").contains($0) || $0 == "_" }) else { return nil }
            let at = { (i: Int) in i < j.count ? finiteNumber(j[i]) : nil }
            self.init(verdict: verdict, source: Texts0.nonEmpty(clean(j[1], 8)) ?? "cli", asked: Texts0.nonEmpty(clean(j[2], 48)), actual: actual,
                      requests: max(roundedInt(j[4]) ?? 0, 0), firstEpoch: at(5), lastEpoch: at(6))
        }

        /// 认得的结论码
        public static let verdicts: Set<String> = ["same", "variant", "other"]
        /// 照着说的结论码：认不出的当 other（不一致）
        public var shownVerdict: String { Self.verdicts.contains(verdict) ? verdict : "other" }
    }

    /// 最多认几行（status.rs 的 ACT_ROWS）
    static let rowsMax = 8

    /// 近多少天的
    public let days: Int
    /// 一共几次请求、其中几次与选的模型不一致（变体也算）
    public let requests: Int
    public let differs: Int
    /// 不一致的在前，再是变体（最近的在前）、一致的（多的在前）：照电脑给的先后
    public let rows: [Row]
    /// 没放上来的还有几种
    public let more: Int

    public init(days: Int = 30, requests: Int, differs: Int = 0, rows: [Row], more: Int = 0) {
        self.days = days
        self.requests = requests
        self.differs = differs
        self.rows = rows
        self.more = more
    }

    /// 一行都认不出时是 nil（同没有记录）；没写一共几次的照各行的加起来，不一致的不会比一共的多
    init?(json: Any?) {
        guard let j = json as? [String: Any] else { return nil }
        var seen = Set<String>()
        let rows = (j["rows"] as? [Any] ?? []).prefix(Self.rowsMax).compactMap(Row.init(json:)).filter { seen.insert($0.id).inserted }
        guard !rows.isEmpty else { return nil }
        let requests = max(roundedInt(j["n"]) ?? rows.reduce(0) { $0 + $1.requests }, 0)
        self.init(days: max(roundedInt(j["days"]) ?? 30, 1), requests: requests, differs: min(max(roundedInt(j["d"]) ?? 0, 0), requests), rows: rows,
                  more: max(roundedInt(j["more"]) ?? 0, 0))
    }

    /// 有不是命令行里的请求（Antigravity App 里的）：每一行都写来源
    public var showsSource: Bool { rows.contains { $0.source != "cli" } }
}
