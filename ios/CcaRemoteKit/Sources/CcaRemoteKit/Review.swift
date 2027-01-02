import Foundation

// 并行评审（docs/dev/review.md）放在账号的状态里的：请的那个账号用什么模型评审（宿主的 `reviewer` 里，status.rs 的 reviewer_of），评审过的会话、
// 各自请过谁、结果怎样（宿主的 `reviews`，reviews_doc）。格式见 docs/dev/remote.md「手机上的账号」。「会话与评审」页和远程管理的菜单用它；
// 请的是哪个账号在 Status.swift 的 HostReviewer、HostToolReviewer。
// 会话里等着定交不交的意见（REVIEW、REVIEW_SET、REVIEWED 帧，会话的说明里的 `review`）：Review、ReviewDecision

/// 并行评审（宿主的 REVIEW 帧、会话的说明里的 `review`；辅助程序 local.rs 的 `Review`）：等着定交不交给会话里的模型的意见——交给谁（会话里的模型：
/// ChatGPT、Gemini）、一共几条、前几条（编号、头一行），和谁在评（`by`：开着评审就有，给「评审从头开始」）。
/// JSON `{"to":"ChatGPT","n":2,"items":[{"id":3,"text":"…"}],"by":"Claude"}`。等着定的意见只有 Codex、Antigravity 的会话有（Claude Code 的在它的终端里问，
/// `n` 总是 0）；旧版的宿主不说 `by`，没有等着定的时候什么都不说
public struct Review: Sendable, Equatable {
    public struct Item: Sendable, Equatable, Identifiable {
        /// 意见的编号（定交不交时说的是哪几条：ReviewDecision.payload）
        public let id: Int
        /// 这条意见的头一行（一行、最多 textMax 个字）
        public let text: String

        public init(id: Int, text: String) {
            self.id = id
            self.text = text
        }
    }

    /// 交给谁：会话里的模型（ChatGPT、Gemini；一行、最多 toMax 个字）
    public let to: String
    /// 一共几条（不比 items 少，最多 nMax）
    public let n: Int
    /// 前几条（最多 itemsMax 条）
    public let items: [Item]
    /// 谁在评（ChatGPT、Gemini、Claude；一行、最多 toMax 个字）：开着评审的会话才有；nil 是旧版的宿主没说（只说等着定的）
    public let by: String?

    /// 最多几条、每条最多几个字（辅助程序的 REVIEW_ITEMS、REVIEW_TEXT_MAX）；交给谁最多几个字、一共几条最多写多少
    public static let itemsMax = 4
    public static let textMax = 100
    static let toMax = 16
    static let nMax = 999

    /// 照宿主的规矩清理（和 local.rs 的 Review::from_dict 一样）：编号是负的不要，只要前 itemsMax 条，每条一行最多 textMax 个字，一共几条
    /// 不比给的少，谁在评一行最多 toMax 个字；交给谁是空的、一条都没有又没说谁在评的是 nil（没有等着的、没开评审）
    public init?(to: String, n: Int, items: [Item], by: String? = nil) {
        let to = Self.line(to, Self.toMax)
        let items = items.prefix(Self.itemsMax).filter { $0.id >= 0 }.map { Item(id: $0.id, text: Self.line($0.text, Self.textMax)) }
        let n = max(min(max(n, 0), Self.nMax), items.count)
        let by = by.map { Self.line($0, Self.toMax) }.flatMap { $0.isEmpty ? nil : $0 }
        guard n > 0 || by != nil, !to.isEmpty else { return nil }
        self.to = to
        self.n = n
        self.items = items
        self.by = by
    }

    /// 有等着定交不交的意见（「交给 …」「不交」那一排）；n 是 0 的只是说开着评审（给「评审从头开始」）
    public var pending: Bool { n > 0 }

    /// 说明里的、帧里的那个对象：不是对象、没有 to 的是 nil；items 里不是对象的、编号不是整数或是负的、没有 text 的那一条不要（只看前 itemsMax 项）
    init?(json: Any?) {
        guard let d = json as? [String: Any], let to = d["to"] as? String else { return nil }
        let items = (d["items"] as? [Any] ?? []).prefix(Self.itemsMax).compactMap { x -> Item? in
            guard let it = x as? [String: Any], let id = jsonInt(it["id"]), id >= 0, let text = it["text"] as? String else { return nil }
            return Item(id: id, text: text)
        }
        self.init(to: to, n: jsonInt(d["n"]) ?? 0, items: items, by: d["by"] as? String)
    }

    /// REVIEW 帧的内容（JSON）；空的、解不开的是 nil（没有等着的了）
    static func parse(_ payload: Bytes) -> Review? {
        guard !payload.isEmpty, let j = try? JSONSerialization.jsonObject(with: Data(payload)) else { return nil }
        return Review(json: j)
    }

    /// 显示着的那几条的编号（定交不交时说的就是它们）
    public var ids: [Int] { items.map(\.id) }

    /// 换行、几个空白并成一个空格，去掉控制字符，最多 max 个字（local.rs 的 one_line）
    static func line(_ s: String, _ max: Int) -> String {
        clean(s.split(whereSeparator: \.isWhitespace).joined(separator: " "), max)
    }
}

/// 定交不交的结果（宿主回的 REVIEWED，Attachment.decideReview；评审从头开始也照它回：Attachment.restartReview）
public enum ReviewDecision: String, Sendable, Equatable {
    /// 定下了（评审从头开始：交给接收进程了，下一轮起一个新的对话）
    case ok
    /// 说的那几条已经不在等了（别处定过了，或者评审换了一轮）
    case stale
    /// 这个会话的并行评审没开着、接收进程没有回应（等了 wait 秒没回话的也算）
    case off
    /// 没送出去：断着、还没接上、只看的
    case offline

    /// 送出去以后最多等多久（秒）：没回话的当 off（宿主等接收进程 3 秒）
    public static let wait = 15.0

    /// REVIEWED 的那个字节（local.rs 的 REVIEW_OK…REVIEW_OFF）；认不出的当 off
    static func reply(_ b: UInt8) -> ReviewDecision {
        switch b {
        case 0: return .ok
        case 1: return .stale
        default: return .off
        }
    }

    /// REVIEW_SET 的内容：`{"send":交不交,"ids":[编号…]}`（编号去掉负的、重复的，最多 64 个；空的是现在等着的全部）
    static func payload(send: Bool, ids: [Int]) -> Bytes {
        var seen = Set<Int>()
        let ids = ids.filter { $0 >= 0 && seen.insert($0).inserted }.prefix(64)
        return Bytes(utf8: "{\"send\":\(send),\"ids\":[" + ids.map(String.init).joined(separator: ",") + "]}")
    }

    /// REVIEW_SET 的内容：评审从头开始（不带 send：不认它的宿主读不出来，回 off，不会当成「不交」）
    static let anew = Bytes(utf8: "{\"anew\":true}")
}

/// 一次评审的结果（宿主的 outcome_of 给的一个字母；Mac App 的 ReviewResult）
public enum ReviewResult: String, Sendable, Equatable, CaseIterable {
    /// 没问题
    case ok = "o"
    /// 有确凿的问题
    case found = "f"
    /// 只有待核实的
    case suspect = "s"
    /// 没评成
    case failed = "x"

    /// 认不出的是 nil（以后的 cca 加了别的结果：那一次不画）
    init?(json x: Any?) {
        guard let s = x as? String else { return nil }
        self.init(rawValue: s)
    }
}

/// 会话用量的一项里「评审」那一样（宿主的 sess_review：`[评了几次, 几次有问题, 最后一次的结果]`）：这个会话请别的账号评过几次
public struct SessionReviewed: Sendable, Equatable {
    public let count: Int
    public let found: Int
    public let last: ReviewResult

    public init(count: Int, found: Int, last: ReviewResult) {
        self.count = max(count, 1)
        self.found = min(max(found, 0), self.count)
        self.last = last
    }

    /// 不是三样的、一次都没评的、结果认不出的不要
    init?(json x: Any?) {
        guard let l = x as? [Any], l.count >= 3, let n = roundedInt(l[0]), n > 0, let last = ReviewResult(json: l[2]) else { return nil }
        self.init(count: n, found: costCount(l[1]), last: last)
    }
}

/// 一次评审（宿主给的一项：`[时间, 结果, 确凿几条, 待核实几条]`）
public struct HostReviewRound: Sendable, Equatable {
    /// 什么时候评完的（那台电脑的钟）
    public let atEpoch: Double
    public let result: ReviewResult
    public let confirmed: Int
    public let suspects: Int

    public init(atEpoch: Double, result: ReviewResult, confirmed: Int = 0, suspects: Int = 0) {
        self.atEpoch = atEpoch
        self.result = result
        self.confirmed = max(confirmed, 0)
        self.suspects = max(suspects, 0)
    }

    init?(json x: Any?) {
        guard let l = x as? [Any], l.count >= 4, let at = finiteNumber(l[0]), let r = ReviewResult(json: l[1]) else { return nil }
        self.init(atEpoch: at, result: r, confirmed: costCount(l[2]), suspects: costCount(l[3]))
    }
}

/// 请过的一个评审：一个对话一项（换了账号、对话太长换一个新的，各是一项）。宿主给的是 `[工具, 账号编号, 名字, 模型, 思考强度, 快速模式 1|0,
/// 评了几次, 几次有问题, [[时间, 结果, 确凿几条, 待核实几条]…]]`
public struct HostReviewTalk: Sendable, Equatable {
    /// 评审用的工具：claude、codex、agy（被评审的会话以外的那两种）
    public let tool: String
    /// 账号在这个配对里的编号（AccountStatus.id）；不在那台电脑的账号表里了的（name 是那时的名字）、别的 Team 的（两样都没有）是 nil
    public let account: String?
    public let name: String?
    /// 用的模型、思考强度；没记下的是 nil
    public let model: String?
    public let effort: String?
    public let fast: Bool
    /// 一共评了几次、几次有问题；rounds 只有最后的几次，先评的在前
    public let count: Int
    public let found: Int
    public let rounds: [HostReviewRound]

    /// 最多认几次（宿主的 REVIEWS_PHONE_ROUNDS 还有富余）
    static let roundsMax = 32

    public init(tool: String, account: String?, name: String? = nil, model: String? = nil, effort: String? = nil, fast: Bool = false,
                count: Int, found: Int, rounds: [HostReviewRound]) {
        self.tool = tool
        self.account = account
        self.name = name
        self.model = model
        self.effort = effort
        self.fast = fast
        self.count = max(count, rounds.count)
        self.found = min(max(found, 0), self.count)
        self.rounds = rounds
    }

    /// 不是九样的、没有工具的不要；rounds 里坏的不要
    init?(json x: Any?) {
        guard let l = x as? [Any], l.count >= 9 else { return nil }
        let tool = clean(l[0], 16)
        guard !tool.isEmpty else { return nil }
        let account = (l[1] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
        self.init(tool: tool, account: account, name: Texts0.nonEmpty(clean(l[2], 64)), model: Texts0.nonEmpty(clean(l[3], 64)),
                  effort: Texts0.nonEmpty(clean(l[4], 16)), fast: roundedInt(l[5]) == 1, count: costCount(l[6]), found: costCount(l[7]),
                  rounds: (l[8] as? [Any] ?? []).suffix(Self.roundsMax).compactMap(HostReviewRound.init(json:)))
    }
}

/// 那台电脑上评审过的一个会话（宿主的 reviews_doc 给的一项：`[账号编号, 名字, 内容简介, 目录, 最后评审的时间, [评审…], 工具, 续接]`，取自
/// `_gui state` 的 reviews，PROTOCOL 2.2；工具只有 Codex、Antigravity 的会话写，新版的 cca 才写）：「评审导图」里的一棵。会话的 id 不放上来（同 HostSession）
public struct HostReview: Sendable, Equatable, Identifiable {
    /// 被评审的会话是哪种工具的：claude、codex、agy（宿主给的第 7 样；没写的是 claude：旧版的宿主只评 Claude Code 的会话）
    public let tool: String
    /// 会话用的账号（这种工具的）在这个配对里的编号（AccountStatus.id）；不在那台电脑的账号表里了的是 nil（name 是那时的名字）
    public let account: String?
    public let name: String?
    /// 内容简介（会话的标题）；还没有标题的是 nil
    public let topic: String?
    /// 工作目录（宿主把主目录写成了 ~）；没记下的是 nil
    public let dir: String?
    /// 最后一次评审
    public let atEpoch: Double
    /// 请过的评审，先请的在前；太多时只有最后的几个
    public let by: [HostReviewTalk]
    /// 怎么续接这个会话（同 HostSession.resume）
    public let resume: HostResume?
    /// 在那台电脑给的列表里第几个（最后评审的在前）
    public let index: Int

    public var id: Int { index }

    /// 最多认几项、一项最多认几个评审（宿主的 REVIEWS_PHONE、REVIEWS_PHONE_TALKS 还有富余）
    static let scanMax = 50
    static let talksMax = 12

    public init(account: String?, name: String? = nil, topic: String?, dir: String?, atEpoch: Double, by: [HostReviewTalk], index: Int,
                tool: String = "claude", resume: HostResume? = nil) {
        self.tool = tool
        self.account = account
        self.name = name
        self.topic = topic
        self.dir = dir
        self.atEpoch = atEpoch
        self.by = by
        self.resume = resume
        self.index = index
    }

    /// 不是六样的、没有时间的、一个评审都没有的不要；第 7 样（工具）不是字的、空的当 claude
    init?(json x: Any?, index: Int) {
        guard let l = x as? [Any], l.count >= 6, let at = finiteNumber(l[4]) else { return nil }
        let by = (l[5] as? [Any] ?? []).suffix(Self.talksMax).compactMap(HostReviewTalk.init(json:))
        guard !by.isEmpty else { return nil }
        let tool = l.count > 6 ? Texts0.nonEmpty(clean(l[6], 16)) : nil
        self.init(account: (l[0] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }, name: Texts0.nonEmpty(clean(l[1], 64)),
                  topic: Texts0.nonEmpty(clean(l[2], HostSession.topicMax)), dir: Texts0.nonEmpty(clean(l[3], 256)), atEpoch: at, by: by, index: index,
                  tool: tool ?? "claude", resume: l.count > 7 ? HostResume(json: l[7]) : nil)
    }

    /// 宿主给的那一串；不是数组的是空的
    static func list(json x: Any?) -> [HostReview] {
        (x as? [Any] ?? []).prefix(scanMax).enumerated().compactMap { i, x in HostReview(json: x, index: i) }
    }
}

/// 评审用的模型、思考强度、快速模式。model、effort 是 nil：照账号自己的设置（第三方 API 账号没另外设过的）（Mac App 的 ReviewerKnobs）
public struct ReviewerKnobs: Sendable, Equatable {
    public var model: String?
    public var effort: String?
    public var fast: Bool

    public init(model: String? = nil, effort: String? = nil, fast: Bool = false) {
        self.model = model
        self.effort = effort
        self.fast = fast
    }

    /// 不能发的名字当没有（发回去那台电脑也不认）
    init(json d: [String: Any]?) {
        model = Texts0.nonEmpty(clean(d?["model"], 64)).flatMap { ReviewerKnob.modelOK($0) ? $0 : nil }
        effort = Texts0.nonEmpty(clean(d?["effort"], 16)).flatMap { ReviewerKnob.effortOK($0) ? $0 : nil }
        fast = jsonBool(d?["fast"]) ?? false
    }
}

/// 那台电脑上评审用什么模型、能换成哪些（宿主的 reviewer 里的 model、effort、fast、default、choices，同 PROTOCOL 2.2 的 config.reviewer）：评审账号这台
/// 手机看得到时才有；旧版的宿主不给，菜单里就只能换账号
public struct HostReviewerKnobs: Sendable, Equatable {
    /// 现在用的
    public let now: ReviewerKnobs
    /// 没另外设过时用的
    public let usual: ReviewerKnobs
    /// 能选的模型；第三方 API 账号的是空的（不知道它有哪些）
    public let models: [String]
    /// 能选的思考强度
    public let efforts: [String]
    /// 这种工具有没有快速模式（Antigravity 没有）
    public let hasFast: Bool

    /// 最多认几个选项
    static let choicesMax = 64

    public init(now: ReviewerKnobs, usual: ReviewerKnobs, models: [String], efforts: [String], hasFast: Bool) {
        self.now = now
        self.usual = usual
        // 现在用的、默认的不在里面时（在电脑的终端里设的别的）也列上
        self.models = models + [now.model, usual.model].compactMap { $0 }.reduce(into: []) { out, m in
            if !models.contains(m), !out.contains(m) { out.append(m) }
        }
        self.efforts = efforts
        self.hasFast = hasFast
    }

    /// json 是整个 reviewer 那一项；没有 choices 的（旧版的宿主、看不到的账号）是 nil
    init?(json: Any?) {
        guard let d = json as? [String: Any], jsonBool(d["on"]) == true, let c = d["choices"] as? [String: Any] else { return nil }
        let list = { (k: String, max: Int, ok: (String) -> Bool) -> [String] in
            var seen = Set<String>()
            return (c[k] as? [Any] ?? []).prefix(Self.choicesMax).map { clean($0, max) }.filter { ok($0) && seen.insert($0).inserted }
        }
        self.init(now: ReviewerKnobs(json: d), usual: ReviewerKnobs(json: d["default"] as? [String: Any]),
                  models: list("models", 64, ReviewerKnob.modelOK), efforts: list("efforts", 16, ReviewerKnob.effortOK),
                  hasFast: jsonBool(c["fast"]) ?? false)
    }
}

/// 换一项（ManageOp.reviewerKnob；cca reviewer --model …、--effort …、--fast …）；nil 是改回默认的（Mac App 的 ReviewerKnob）
public enum ReviewerKnob: Sendable, Equatable {
    case model(String?)
    case effort(String?)
    case fast(Bool?)

    /// 改回默认的写法
    static let usual = "default"

    /// MANAGE 里的那一项（`,"m":"…"`）；名字发不了的是 nil
    var field: String? {
        switch self {
        case .model(let m):
            guard m.map(Self.modelOK) != false else { return nil }
            return ",\"m\":" + LaunchAsk.quoted(m ?? Self.usual)
        case .effort(let e):
            guard e.map(Self.effortOK) != false else { return nil }
            return ",\"e\":" + LaunchAsk.quoted(e ?? Self.usual)
        case .fast(let f):
            return ",\"f\":" + (f.map { $0 ? "true" : "false" } ?? LaunchAsk.quoted(Self.usual))
        }
    }

    /// 模型名能不能发（辅助程序 review.rs 的 model_ok）：1～64 个字，没有空白，不以 - 开头，没有控制字符、看不见的字符（far.rs 的 clean 去掉的那些：
    /// 软连字符、零宽的、改变文字方向的、BOM、标签字符）
    public static func modelOK(_ m: String) -> Bool {
        let u = m.unicodeScalars
        guard (1...64).contains(u.count), u.first != "-" else { return false }
        return !u.contains { u in
            let v = u.value
            return u.properties.isWhitespace || v <= 0x1F || (0x7F...0x9F).contains(v) || v == 0xAD || v == 0x61C || (0x200B...0x200F).contains(v)
                || (0x2028...0x202E).contains(v) || (0x2060...0x2069).contains(v) || v == 0xFEFF || (0xE0000...0xE007F).contains(v)
        }
    }

    /// 思考强度能不能发：小写字母、数字，1～16 个（那台电脑还会照工具有的那几档查一遍）
    public static func effortOK(_ e: String) -> Bool {
        let u = e.unicodeScalars
        return (1...16).contains(u.count) && u.allSatisfy { ("a"..."z").contains($0) || ("0"..."9").contains($0) }
    }
}
