// 多账号协作的看板和判别器的偏好表（docs/dev/swarm.md「共享看板和判别器」）：手机经远程管理要（MANAGE 的 swarm_board、swarm_route，
// server/README.md「启动器」），那台电脑的启动器自己答、不起 cca。看板只能看（领队派的活、队员每一轮的结果、判别器的建议、成员之间说的话）；
// 偏好表能改（那台电脑上的 ~/.cca/swarm-route.json，和 Mac App「协作」一节的「判别器…」一样，cca swarm route --set|--reset）。
// 字段和 macos/PROTOCOL.md 9.6 的 swarm board --json、swarm route --show --json 一样，和辅助程序的 ops.rs（swarm_reply）是一对
import Foundation

/// 看板上的一条（PROTOCOL 9.6 的 entries[]）
public struct BoardEntry: Equatable, Sendable, Identifiable {
    /// 派活（领队给队员的）、结果（队员这一轮做完的，cca 自动贴）、建议（判别器的）、留言（成员之间说的）；认不出的当留言
    public enum Kind: String, Sendable, CaseIterable {
        case task, result, route, post
    }

    /// 编号（这次协作里从 1 起，越新越大）
    public let n: Int
    /// 贴的时间（Unix 时间，秒；不是数、不在 0～1e11 里的是 0）
    public let at: Double
    /// 谁贴的：领队是 lead，队员是它的名字
    public let by: String
    /// 贴的成员用的工具（claude、codex、agy；判别器的是空的）、模型（cca 记下的原名；不知道是空的）
    public let tool: String
    public let model: String
    public let kind: Kind
    /// 给谁的：lead、队员的名字；给大家的是空的
    public let to: String
    /// 那一行（最多 textMax 个字，没有换行）
    public let text: String
    /// 另存了全文（队员这一轮的整段回复这类）：要的时候经 RemoteClient.swarm 的 entry 要（fullText）
    public let full: Bool
    /// cca 给的叫法：领队是 lead，队员是「名字（程序名 · 模型）」
    public let who: String
    /// 全文（只在要这一条的回话里有；可能有换行，最多 fullMax 个字）
    public let fullText: String?

    public var id: Int { n }
    /// 领队在看板上的名字
    public static let lead = "lead"
    /// 一行最多几个字（辅助程序 board.rs 的 TEXT_MAX）
    public static let textMax = 200
    /// 全文最多几个字节（辅助程序 board.rs 的 FULL_MAX；这里按字数截，不会更长）
    public static let fullMax = 65536

    public var byLead: Bool { by == Self.lead }

    public init(n: Int, at: Double, by: String, tool: String = "", model: String = "", kind: Kind, to: String = "", text: String,
                full: Bool = false, who: String = "", fullText: String? = nil) {
        self.n = n
        self.at = at
        self.by = by
        self.tool = tool
        self.model = model
        self.kind = kind
        self.to = to
        self.text = text
        self.full = full
        self.who = who.isEmpty ? by : who
        self.fullText = fullText
    }

    /// 回话里的一条；withText：要的是这一条的全文（full_text）。编号不是正整数的不认
    init?(json x: Any?, withText: Bool = false) {
        guard let d = x as? [String: Any], let n = jsonInt(d["n"]), n >= 1 else { return nil }
        let by = clean(d["by"], 24)
        self.init(n: n, at: finiteNumber(d["at_epoch"]).flatMap { (0...1e11).contains($0) ? $0 : nil } ?? 0, by: by,
                  tool: clean(d["tool"], 16), model: clean(d["model"], 64), kind: Kind(rawValue: d["kind"] as? String ?? "") ?? .post,
                  to: clean(d["to"], 24), text: clean(d["text"], Self.textMax), full: jsonBool(d["full"]) == true,
                  who: clean(d["who"], 120), fullText: withText ? cleanLines(d["full_text"], Self.fullMax) : nil)
    }
}

/// 看板（回话里的 board：最新的最多 60 条，照编号从小到大）
public struct SwarmBoard: Equatable, Sendable {
    /// 最新一条的编号（没有是 0）
    public let latest: Int
    /// 更早的、这次没给的有几条
    public let more: Int
    public let entries: [BoardEntry]

    public init(latest: Int, more: Int, entries: [BoardEntry]) {
        self.entries = entries.sorted { $0.n < $1.n }
        self.latest = max(latest, self.entries.last?.n ?? 0)
        self.more = max(more, 0)
    }

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let list = d["entries"] as? [Any] else { return nil }
        var seen = Set<Int>()
        let entries = list.prefix(200).compactMap { BoardEntry(json: $0) }.filter { seen.insert($0.n).inserted }
        self.init(latest: jsonInt(d["latest"]) ?? 0, more: jsonInt(d["more"]) ?? 0, entries: entries)
    }
}

/// 判别器的偏好表（回话里的 route，同 PROTOCOL 9.6 的 swarm route --show --json）：每一类活先后列着哪几个工具的哪个模型
public struct SwarmRoute: Equatable, Sendable {
    /// 是那台电脑上改过的（不是就是 cca 默认的）
    public let custom: Bool
    /// cca 默认的那一份是哪天定的（YYYY-MM-DD；没给是 nil）
    public let defaultSince: String?
    /// 还设了外部判别器（config.json 的 swarm_judge：只能在电脑的终端里改）
    public let judge: Bool
    /// 几类活（认得的，照 kindIDs 的先后）
    public let kinds: [SwarmRouteKind]
    /// 能选的模型（三种工具各自的）
    public let choices: [SwarmRouteChoice]

    /// 认得的几类（辅助程序 route.rs 的 KINDS）
    public static let kindIDs = ["code", "review", "text", "research", "vision", "reason"]
    /// 一类最多列几个模型（ops.rs 的 ROUTE_MODELS_MAX）
    public static let modelsMax = 8

    public init(custom: Bool, defaultSince: String?, judge: Bool, kinds: [SwarmRouteKind], choices: [SwarmRouteChoice]) {
        self.custom = custom
        self.defaultSince = defaultSince
        self.judge = judge
        self.kinds = Self.kindIDs.compactMap { k in kinds.first { $0.kind == k } }
        self.choices = choices
    }

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let ks = d["kinds"] as? [Any] else { return nil }
        let since = clean(d["default_since"], 10)
        let dated = since.count == 10 && since.unicodeScalars.allSatisfy { ("0"..."9").contains($0) || $0 == "-" }
        self.init(custom: jsonBool(d["custom"]) == true, defaultSince: dated ? since : nil, judge: jsonBool(d["judge"]) == true,
                  kinds: ks.prefix(16).compactMap { SwarmRouteKind(json: $0) }, choices: SwarmRouteChoice.list(d["choices"], max: 64))
    }

    public func kind(_ id: String) -> SwarmRouteKind? { kinds.first { $0.kind == id } }

    /// 改偏好表时发的一个「工具:模型」能不能发（SwarmRouteChoice.spec 那样）
    static func specOK(_ s: String) -> Bool {
        guard let i = s.firstIndex(of: ":") else { return false }
        return SwarmRouteChoice(tool: String(s[..<i]), model: String(s[s.index(after: i)...])) != nil
    }
}

/// 偏好表里的一类
public struct SwarmRouteKind: Equatable, Sendable, Identifiable {
    /// code、review、text、research、vision、reason
    public let kind: String
    /// 那台电脑上的 cca 给的说法（「改代码、跑测试」这样的）
    public let text: String
    /// 先后列的模型（空的是不排先后）
    public let models: [SwarmRouteChoice]

    public var id: String { kind }

    public init(kind: String, text: String, models: [SwarmRouteChoice]) {
        self.kind = kind
        self.text = text.isEmpty ? kind : text
        self.models = models
    }

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let k = d["kind"] as? String, SwarmRoute.kindIDs.contains(k) else { return nil }
        self.init(kind: k, text: clean(d["text"], 40), models: SwarmRouteChoice.list(d["models"], max: SwarmRoute.modelsMax))
    }
}

/// 一个工具的一个模型（偏好表里列的、能选的）
public struct SwarmRouteChoice: Equatable, Hashable, Sendable, Identifiable {
    /// claude、codex、agy
    public let tool: String
    /// 模型名（cca 认的写法）
    public let model: String
    /// 给人看的「程序名 · 模型名」
    public let label: String

    /// 改偏好表时发的「工具:模型」
    public var spec: String { tool + ":" + model }
    public var id: String { spec }

    public init?(tool: String, model: String, label: String = "") {
        guard LaunchTemplate.tools.contains(tool), Self.modelOK(model) else { return nil }
        self.tool = tool
        self.model = model
        self.label = label.isEmpty ? model : label
    }

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let t = d["tool"] as? String, let m = d["model"] as? String else { return nil }
        self.init(tool: t, model: m, label: clean(d["label"], 64))
    }

    /// 一串，去掉重复的、认不出的，最多 max 个
    static func list(_ x: Any?, max: Int) -> [SwarmRouteChoice] {
        var seen = Set<String>()
        return Array((x as? [Any] ?? []).compactMap { SwarmRouteChoice(json: $0) }.filter { seen.insert($0.spec).inserted }.prefix(max))
    }

    /// 模型名能不能发（和 cca 的 template::model_ok 一样，再加上不带逗号：cca 拿逗号分开几个）：1～64 个字，两头没有空白，不以 - 开头，
    /// 没有控制字符、看不见的字符（辅助程序 far.rs 的 clean 去掉的那些：软连字符、零宽的、改变文字方向的、BOM、标签字符）
    public static func modelOK(_ m: String) -> Bool {
        let u = m.unicodeScalars
        guard let f = u.first, let l = u.last, u.count <= 64, f != "-", !f.properties.isWhitespace, !l.properties.isWhitespace else { return false }
        return !u.contains { u in
            let v = u.value
            return u == "," || v <= 0x1F || (0x7F...0x9F).contains(v) || v == 0xAD || v == 0x61C || (0x200B...0x200F).contains(v)
                || (0x2028...0x202E).contains(v) || (0x2060...0x2069).contains(v) || v == 0xFEFF || (0xE0000...0xE007F).contains(v)
        }
    }
}

/// 判别器的偏好表要怎么样（ManageOp.swarmRoute）
public enum SwarmRouteChange: Equatable, Sendable {
    /// 只看
    case show
    /// 改一类的先后：kind 是 SwarmRoute.kindIDs 里的一个，models 是「工具:模型」（SwarmRouteChoice.spec，0～8 个、不重复；空的是不排先后）
    case set(kind: String, models: [String])
    /// 回到 cca 默认的
    case reset
}

/// 要看板、偏好表的回话（RemoteClient.swarm）
public enum SwarmReply: Equatable, Sendable {
    /// 看板（要的是最新的那些）
    case board(SwarmBoard)
    /// 一条和它的全文（要的是这一条）
    case entry(BoardEntry)
    /// 偏好表（看、改完的那一份）
    case route(SwarmRoute)
    /// 那台电脑说不做：原因码（no_swarm、no_entry、bad_route、denied、rate、bad……）、那台电脑写的原因
    case refused(code: String, text: String)
    /// 没等到回话（同 ManageResult.failed）
    case failed(RemoteFailure)

    /// MANAGED 帧的内容：`{"v":1,"ok":true,"board":{…}}`、`{"v":1,"ok":true,"entry":{…}}`、`{"v":1,"ok":true,"route":{…}}`、
    /// `{"v":1,"ok":false,"code":…,"text":…}`；样子不对是 nil
    public static func parse(_ payload: Bytes) -> SwarmReply? {
        guard let j = parsed(payload), jsonInt(j["v"]) == 1, let ok = jsonBool(j["ok"]) else { return nil }
        guard ok else {
            guard let code = j["code"] as? String, codeWord(code) else { return nil }
            return .refused(code: code, text: clean(j["text"], 200))
        }
        if let b = SwarmBoard(json: j["board"]) { return .board(b) }
        if let e = BoardEntry(json: j["entry"], withText: true) { return .entry(e) }
        if let r = SwarmRoute(json: j["route"]) { return .route(r) }
        return nil
    }
}

extension SwarmReply: LauncherReply {}

/// 对方写的、能有几行的文字（看板一条的全文）：和 clean 一样去掉控制字符、双向控制字符，只留下换行（\r\n、\r 当 \n）和 tab；按字数截，去掉两头的空白
func cleanLines(_ s: Any?, _ max: Int) -> String {
    guard let s = s as? String else { return "" }
    let kept = s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").unicodeScalars.filter { u in
        let v = u.value
        if v == 0x0A || v == 0x09 { return true }
        return !(v <= 0x1F || (0x7F...0x9F).contains(v) || v == 0x200E || v == 0x200F || (0x202A...0x202E).contains(v)
            || (0x2066...0x2069).contains(v))
    }
    var out = String.UnicodeScalarView()
    out.append(contentsOf: kept.prefix(max))
    return String(out).trimmingCharacters(in: .whitespacesAndNewlines)
}
