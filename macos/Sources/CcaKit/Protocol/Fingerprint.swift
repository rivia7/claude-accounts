import Foundation

// 模型检测（查「降智」，PROTOCOL 3.6）：`cca [codex|agy] fingerprint KEY --json` 的文档，和 `_gui state` 里账号的 `fingerprint`（2.2，上次的结论）。
// 结论由 cca 判断（照 lm-detector 的参考库），App 只照着说、上色，不重算。

/// 一个系列的结论（`verdict`）。不认识的当 `failed`（PROTOCOL 3.6）。
struct FingerprintVerdict: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 像要的那个系列（系列里的版本不细分）
    static let ok = FingerprintVerdict(rawValue: "ok")
    /// 疑似降智：回答像要的模型的比例不到阈值（像同一家更低的系列、认不出系列的旧型号、别家的模型）
    static let downgraded = FingerprintVerdict(rawValue: "downgraded")
    /// 比例不到阈值、最像的是同一家更高的系列：和要的不一样，不算降智
    static let mismatch = FingerprintVerdict(rawValue: "mismatch")
    /// 像别家的模型：3.9.19 及以前的 cca 记下的结论（现在算疑似降智，说法一样）
    static let otherVendor = FingerprintVerdict(rawValue: "other_vendor")
    /// 账号用不了这个模型（工具报错，或者改用了别的模型）
    static let unavailable = FingerprintVerdict(rawValue: "unavailable")
    /// 额度用完了
    static let limit = FingerprintVerdict(rawValue: "limit")
    /// 没登录
    static let login = FingerprintVerdict(rawValue: "login")
    /// 有效回复不够、回复前用了工具、回复是空的
    static let unscorable = FingerprintVerdict(rawValue: "unscorable")
    /// 回复里的数不像模型直接写的
    static let notModel = FingerprintVerdict(rawValue: "not_model")
    /// 别的：超时、出错
    static let failed = FingerprintVerdict(rawValue: "failed")
    static let allKnown: [FingerprintVerdict] = [.ok, .downgraded, .mismatch, .otherVendor, .unavailable, .limit, .login, .unscorable, .notModel, .failed]

    /// 回复比出了像什么（这几种才有 `like`、`confidence`、`top`、`share`、`threshold`）
    var compared: Bool { [.ok, .downgraded, .mismatch, .otherVendor].contains(self) }
    /// 要提醒的（总览、账号页标成红色的）：疑似降智（旧的「像别家的模型」也是）
    var alarming: Bool { self == .downgraded || self == .otherVendor }
}

/// 参考库里最像的那一个模型（`top`）
struct FingerprintTop: Decodable, Sendable, Equatable {
    var id: String
    var name: String
    /// 它自己的概率（0～1；没有概率时 nil：参考数据的校准和检测器对不上）
    var p: Double?

    enum CodingKeys: String, CodingKey { case id, name, p }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.string(.id) ?? ""
        name = c.string(.name) ?? ""
        p = c.double(.p)
    }
}

/// 一个系列这一次的结论（`models[]`，旗舰在前）
struct FingerprintModel: Decodable, Sendable, Equatable, Identifiable {
    /// cca 的系列名（`fable`、`astra`、`carbon`……）
    var series: String
    /// 给人看的写法（Fable）
    var label: String
    /// 让工具用的模型；工具的模型表里没有这个系列时 nil
    var request: String?
    /// 工具记下的实际用的模型（没记是 nil）
    var served: String?
    /// 问了几道（原定 3 道，没问出检测器用得上的回复的补问，最多 5 道）、其中几道的回复检测器用上了（一组最多三份）
    var asked: Int
    var valid: Int
    var verdict: FingerprintVerdict
    /// 只供参考（有效回复不到三份、没有概率、最像的那一组不到 40%、用上了去掉行首标号才读得出来的回复）：只在说明里注明，颜色照结论
    var tentative: Bool
    /// 回答像要的模型的比例（0～1，cca 3.9.20 起）：不到阈值就不正常。参考数据的校准对不上时、更早的 cca 记下的结论（4.0.0 及以前别的设备
    /// 记下的有效回复不到三份的也是）没有：nil（不显示比例）
    var share: Double?
    /// 下结论用的阈值（百分之几，cca 3.9.20 起）：照那台电脑现在的设置（`config.fingerprint_threshold`），改了设置马上照新的说
    var threshold: Int?
    /// 结论说的那一组的概率（0～1）：正常的是要的那一组（就是比例），别的是除了要的最像的那一组
    var confidence: Double?
    /// 回复像什么：系列名、旧型号、别家
    var like: String?
    var top: FingerprintTop?
    /// cca 的说明，原样显示
    var note: String?

    var id: String { series.isEmpty ? label : series }

    enum CodingKeys: String, CodingKey { case series, label, request, served, asked, valid, verdict, tentative, share, threshold, confidence, like, top, note }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        series = c.string(.series) ?? ""
        label = c.string(.label) ?? series.capitalized
        request = c.string(.request)
        served = c.string(.served)
        asked = c.int(.asked) ?? 0
        valid = c.int(.valid) ?? 0
        verdict = c.lossy(FingerprintVerdict.self, .verdict) ?? .failed
        tentative = c.bool(.tentative) ?? false
        share = c.double(.share).flatMap { (0...1).contains($0) ? $0 : nil }
        threshold = c.int(.threshold).flatMap { (1...99).contains($0) ? $0 : nil }
        confidence = c.double(.confidence).flatMap { (0...1).contains($0) ? $0 : nil }
        like = nonEmpty(c.string(.like))
        top = c.lossy(FingerprintTop.self, .top)
        note = nonEmpty(c.string(.note))
    }

    /// 不认识的结论码当 failed（PROTOCOL 3.6）
    var shownVerdict: FingerprintVerdict { verdict.isKnown ? verdict : .failed }

    /// 比例的百分数：和 cca 一样四舍五入（显示 60% 的不会被说成不到 60%）
    var sharePercent: Int? { share.map { Int(($0 * 100).rounded()) } }
}

/// 一次检测的结论（2.2 账号的 `fingerprint`、3.6 的 `result` / `last`）
struct FingerprintResult: Decodable, Sendable, Equatable {
    var checkedEpoch: Double?
    /// 参考库的日期（ISO 8601）
    var dataBuiltAt: String?
    var models: [FingerprintModel]
    /// 在哪台设备上检测的（只在 2.2 里：登录了这个账号的设备经 Team 共用一份结论。旧的结论、旧版 cca 是 nil）
    var by: String?
    /// 是自动检测的（每天 6 点、18 点以后各一次）
    var auto: Bool
    /// 主动检测要等到这个时候（上次检测以后 2 小时；已经能检测了是 nil。App 不自己算间隔）
    var nextEpoch: Double?

    enum CodingKeys: String, CodingKey {
        case checkedEpoch = "checked_epoch"
        case dataBuiltAt = "data_built_at"
        case models, by, auto
        case nextEpoch = "next_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        checkedEpoch = c.double(.checkedEpoch)
        dataBuiltAt = c.string(.dataBuiltAt)
        models = c.lossyArray(FingerprintModel.self, .models) ?? []
        by = nonEmpty(c.string(.by))
        auto = c.bool(.auto) ?? false
        nextEpoch = c.double(.nextEpoch)
    }

    /// 有没有要提醒的系列（疑似降智、疑似换了别家的模型）
    var alarming: Bool { models.contains { $0.shownVerdict.alarming } }

    /// 比出了结论的系列（正常、疑似降智、和要的不一样）：总览里放的是它们。没比出来的（账号用不了这个模型、额度用完了、没登录、
    /// 判断不了、没检测成）是检测那一刻的事，只在账号页的「模型检测」里说（终端里 `cca list` 的那一格一样：report.rs 的 glance）
    var concluded: [FingerprintModel] { models.filter { $0.shownVerdict.compared } }
}

/// 正在检测这个账号（2.2 账号的 `fingerprint_busy`；旧版 cca 没有）：这台电脑上的（终端里、自动检测的）或者登录了这个账号的别的设备
struct FingerprintBusy: Decodable, Sendable, Equatable {
    /// 哪台设备在检测（cca 给的名字）
    var by: String
    /// 什么时候开始的
    var since: Double?
    /// 在这台电脑上
    var here: Bool
    /// 还在排队（这台电脑上一次只检测一个账号，cca 3.9.20 起）：since 是开始排队的时间
    var queued: Bool
    /// 排到了这台电脑、在等同一个 Team 里别的设备检测完（Team 里一次只有一台设备检测，cca 4.0.25 起）：等的是哪台；没在等是 nil
    var waitBy: String?

    enum CodingKeys: String, CodingKey {
        case by, since, here, queued
        case waitBy = "wait_by"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        by = c.string(.by) ?? ""
        since = c.double(.since)
        here = c.bool(.here) ?? false
        queued = here && (c.bool(.queued) ?? false)
        waitBy = queued ? c.string(.waitBy).flatMap { $0.isEmpty ? nil : $0 } : nil
    }
}

/// 模型检测的阈值（PROTOCOL 2.2 的 `config.fingerprint_threshold`，cca 3.9.20 起）：回答像要的模型的比例不到多少算疑似降智，每种工具一个。
/// 旧版 cca 没有：nil，设置里不给这一节
struct FingerprintThresholdSetting: Decodable, Sendable, Equatable {
    /// 默认的（60）
    var defaultValue: Int
    var min: Int
    var max: Int
    /// 设置里给选的（百分之几，从小到大）
    var choices: [Int]
    /// 各工具现在的（cca 的工具名 → 百分之几）
    var tools: [String: Int]

    enum CodingKeys: String, CodingKey {
        case defaultValue = "default"
        case min, max, choices, tools
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let lo = c.int(.min) ?? 1, hi = c.int(.max) ?? 99
        min = lo
        max = Swift.max(lo, hi)
        defaultValue = c.int(.defaultValue).map { Swift.min(Swift.max($0, lo), hi) } ?? 60
        choices = Array(Set((c.lossyArray(Int.self, .choices) ?? []).filter { (lo...Swift.max(lo, hi)).contains($0) })).sorted()
        tools = (try? c.decode([String: Int].self, forKey: .tools)) ?? [:]
    }

    /// 这种工具现在的阈值
    func percent(_ t: ToolID) -> Int { tools[t.rawValue] ?? defaultValue }

    /// 设置里给选的：cca 给的，加上现在的（在终端里改成了别的数时）
    func options(current: Int) -> [Int] { Array(Set(choices + [current])).sorted() }
}

/// 没检测的原因（3.6 的 `skipped`）
struct FingerprintSkip: Decodable, Sendable, Equatable {
    /// login | mismatch | route | port | region | trace | apikey | prepare | error | recent（2 小时内检测过）| done（这半天自动检测过）|
    /// busy（正在别处检测）（App 只照 `text` 说）
    var why: String
    var msg: String?
    /// 给人看的那句话
    var text: String?

    enum CodingKeys: String, CodingKey { case why, msg, text }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        why = c.string(.why) ?? "error"
        msg = c.string(.msg)
        text = nonEmpty(c.string(.text))
    }
}

/// 一个账号这一次（3.6 的 `accounts[]`）
struct FingerprintAccount: Decodable, Sendable, Equatable {
    var key: String
    var label: String?
    var skipped: FingerprintSkip?
    var result: FingerprintResult?
    /// 跳过时上次的结论（没检测过是 nil）
    var last: FingerprintResult?

    enum CodingKeys: String, CodingKey { case key, label, skipped, result, last }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let key = c.string(.key), !key.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "fingerprint account without key"))
        }
        self.key = key
        label = c.string(.label)
        skipped = c.lossy(FingerprintSkip.self, .skipped)
        result = c.lossy(FingerprintResult.self, .result)
        last = c.lossy(FingerprintResult.self, .last)
    }
}

/// 这次用的参考数据（3.6 的 `data`；都没检测、还没有参考数据时是 null）
struct FingerprintData: Decodable, Sendable, Equatable {
    var builtAt: String?
    var sha256: String?
    /// 参考库收录了几个模型
    var models: Int?

    enum CodingKeys: String, CodingKey {
        case builtAt = "built_at"
        case sha256, models
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        builtAt = c.string(.builtAt)
        sha256 = c.string(.sha256)
        models = c.int(.models)
    }
}

/// `cca [codex|agy] fingerprint [账号…] --json`（PROTOCOL 3.6）。退出码 1（一个都没检测成）时照样有这份文档。
struct FingerprintDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "fingerprint"

    var version: Int?
    var kind: String?
    var tool: ToolID?
    var generatedEpoch: Double?
    var data: FingerprintData?
    var accounts: [FingerprintAccount]

    enum CodingKeys: String, CodingKey {
        case version, kind, tool
        case generatedEpoch = "generated_epoch"
        case data, accounts
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        tool = c.lossy(ToolID.self, .tool)
        generatedEpoch = c.double(.generatedEpoch)
        data = c.lossy(FingerprintData.self, .data)
        accounts = c.lossyArray(FingerprintAccount.self, .accounts) ?? []
    }
}
