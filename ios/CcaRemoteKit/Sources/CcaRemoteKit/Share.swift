// 会话共享（server/README.md「会话共享」「启动器」），两头都在这里：
// 一、别人只把一个会话共享给这台手机：打开 cca-remote://share 的链接（PairInvite.share）来的，只能看，只有那一个会话，到点就没有了。记在配对表里
//    （Peer.share），却不算配对的电脑：RemoteClient.peers 里没有它，在 shares 里；没有账号的状态、启动器、推送
// 二、把配对的电脑上的一个会话共享给别人：经远程管理请那台电脑做（ManageOp 的 shareList、share、shareLink、unshare，要那台电脑让这台手机管理、
//    会话的说明里有 share），回话是 ShareReply。和辅助程序的 ops.rs（share_reply、share_done）、share.rs（Given::row、phone_doc）是一对
import Foundation

/// 配对表里的这一项不是配对，是别人只共享给这台手机的一个会话
public struct PeerShare: Codable, Hashable, Sendable {
    /// 哪个会话（32 个小写的十六进制字符）
    public let sid: String
    /// 到什么时候（Unix 时间，秒，照这台手机的钟）
    public let until: Double

    public init(sid: String, until: Double) {
        self.sid = sid
        self.until = until
    }

    /// 链接最多能给多久（辅助程序 share.rs 的 LINK_MAX：1 天）：对方说得更久的照它
    static let ttlMax = 86400.0
}

/// 共享多久（cca remote share --for 的值，挑几个常用的，和 Mac App 的 RemoteShareLife 一样；最长多久由电脑守着：链接 1 天，Team 里的设备 7 天）
public enum ShareLife: String, CaseIterable, Sendable {
    /// 到会话结束（只给 Team 里的设备）
    case end
    case halfHour = "30m"
    case hour = "1h"
    case workday = "8h"
    case day = "1d"
    case week = "7d"

    /// 给 Team 里的设备能选的、给 Team 外面的链接能选的
    public static let team: [ShareLife] = [.end, .hour, .workday, .day, .week]
    public static let link: [ShareLife] = [.halfHour, .hour, .workday, .day]
}

/// 一个会话现在共享给了谁的一项：Team 里的一台设备，或者一个给 Team 外面的链接
public struct SessionShare: Identifiable, Hashable, Sendable {
    /// 共享的编号（32 个小写的十六进制字符）：停止共享用它
    public let id: String
    /// 经链接给 Team 外面的（不是就是 Team 里的设备）
    public let outside: Bool
    /// 给人看的名字：Team 里那台设备的；链接的是打开它的那台设备自己说的，还没人打开时是空的
    public let name: String
    /// 能操作（不是就是只能看；给 Team 外面的总是只能看）
    public let control: Bool
    /// 链接还没人打开
    public let waiting: Bool
    /// 到什么时候：链接还没人打开时是它什么时候作废；到会话结束的是 nil
    public let until: Double?
    /// 正接着这个会话
    public let watching: Bool
    /// Team 里那台设备的编号（ShareMember.id）；链接的是 nil
    public let member: String?

    /// 设备的名字最多显示几个字（服务器记的最长 64）
    public static let nameMax = 64

    public init(id: String, outside: Bool, name: String, control: Bool = false, waiting: Bool = false, until: Double? = nil, watching: Bool = false,
                member: String? = nil) {
        self.id = id
        self.outside = outside
        self.name = name
        self.control = control && !outside
        self.waiting = waiting && outside
        self.until = until
        self.watching = watching
        self.member = outside ? nil : member
    }

    /// 电脑说的那一项；没有编号的不要。不是 team 的（认不出来的也算）都当外面的：只能看
    init?(json x: Any?) {
        guard let d = x as? [String: Any], let id = d["id"] as? String, lowerHex(id, 32) else { return nil }
        self.init(id: id, outside: d["kind"] as? String != "team", name: clean(d["name"], Self.nameMax), control: d["access"] as? String == "control",
                  waiting: d["state"] as? String == "waiting", until: epochOf(d["until_epoch"]), watching: jsonBool(d["watching"]) == true,
                  member: (d["member"] as? String).flatMap { lowerHex($0, 16) ? $0 : nil })
    }

    static func list(_ x: Any?) -> [SessionShare]? { (x as? [Any]).map { $0.compactMap { SessionShare(json: $0) } } }
}

/// Team 里能共享给的一台设备（没有那台电脑自己）
public struct ShareMember: Identifiable, Hashable, Sendable {
    /// 设备的编号（16 个小写的十六进制字符）
    public let id: String
    public let name: String
    /// 多少秒以前连过 Team 的服务器；还没来过是 nil
    public let seenAge: Double?

    public init(id: String, name: String, seenAge: Double? = nil) {
        self.id = id
        self.name = name
        self.seenAge = seenAge
    }

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let id = d["id"] as? String, lowerHex(id, 16) else { return nil }
        let n = clean(d["name"], SessionShare.nameMax)
        self.init(id: id, name: n.isEmpty ? id : n, seenAge: jsonNumber(d["seen_age"]).flatMap { $0.isFinite ? max($0, 0) : nil })
    }
}

/// 一个会话的共享（share_list 的回话）
public struct SessionSharing: Equatable, Sendable {
    /// 会话走哪个 Team 的服务器（给人看的名字）
    public let team: String?
    /// 能共享给 Team 里的哪几台（最近来过的在前）；电脑没问到服务器是 nil，原因在 error 里
    public let members: [ShareMember]?
    /// 还有几台没列出来（设备太多：在电脑上共享给它们）
    public let more: Int
    public let shares: [SessionShare]
    public let error: String?

    public init(team: String?, members: [ShareMember]?, more: Int = 0, shares: [SessionShare], error: String? = nil) {
        self.team = team
        self.members = members
        self.more = max(more, 0)
        self.shares = shares
        self.error = error
    }

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let shares = SessionShare.list(d["shares"]) else { return nil }
        let word = { (k: String, max: Int) -> String? in
            let s = clean(d[k], max)
            return s.isEmpty ? nil : s
        }
        self.init(team: word("team", 64), members: (d["members"] as? [Any])?.compactMap { ShareMember(json: $0) }, more: jsonInt(d["more"]) ?? 0,
                  shares: shares, error: word("error", 200))
    }
}

/// 开好的一个链接：给 Team 外面的人，只能一台设备打开一次。只在内存里，只给人复制、画成二维码
public struct SharedLink: Equatable, Sendable {
    /// 共享的编号（SessionShare.id）：有人打开以后那一项不再是 waiting
    public let id: String
    public let url: String
    /// 这时候以前没人打开就作废
    public let until: Double?

    public init(id: String, url: String, until: Double?) {
        self.id = id
        self.url = url
        self.until = until
    }

    /// 电脑回的那几样；不是共享链接的（样子不对、解不开）不要
    init?(json d: [String: Any]) {
        guard let id = d["id"] as? String, lowerHex(id, 32), let url = d["link"] as? String, PairInvite(url)?.share == true else { return nil }
        self.init(id: id, url: url, until: epochOf(d["until"]))
    }
}

/// 共享的几样的回话（RemoteClient.sharing）
public enum ShareReply: Equatable, Sendable {
    /// 共享给了谁、能共享给谁（shareList）
    case list(SessionSharing)
    /// 做完了：电脑上的 cca 说的那句、现在共享给了谁（会话已经不在了是 nil）、开好的链接（只有 shareLink 有）
    case done(text: String, shares: [SessionShare]?, link: SharedLink?)
    /// 那台电脑开始做了，一时没做完：过一会儿再看共享给了谁
    case pending
    /// 要先同意（remote_share：让对方操作、给 Team 外面的链接）：那台电脑上的 cca 问的几句，同意了带着 granted 再请一次
    case consent(title: String, question: String, detail: String)
    /// 那台电脑说不做：原因码（no_session、no_share、denied、rate、running、bad、failed……）、那台电脑写的原因
    case refused(code: String, text: String)
    /// 没等到回话（同 ManageResult.failed）
    case failed(RemoteFailure)

    /// MANAGED 帧的内容：share_list 的 `{"v":1,"ok":true,"share":{…}}`，别的 `{"v":1,"ok":true,"text":…,"shares":[…]}`（share_link 另有 `link`、`id`、
    /// `until`），没做的和 ManageResult.parse 一样；样子不对是 nil
    public static func parse(_ payload: Bytes) -> ShareReply? {
        guard let j = parsed(payload), let r = ManageResult.parse(payload) else { return nil }
        switch r {
        case .done(let text):
            if j["share"] != nil { return SessionSharing(json: j["share"]).map { .list($0) } }
            if j["link"] != nil {
                guard let link = SharedLink(json: j) else { return nil }
                return .done(text: text, shares: SessionShare.list(j["shares"]), link: link)
            }
            return .done(text: text, shares: SessionShare.list(j["shares"]), link: nil)
        case .pending: return .pending
        case .consent(let item, let title, let question, let detail, _):
            return item == "remote_share" ? .consent(title: title, question: question, detail: detail) : .refused(code: "host_consent", text: "")
        case .refused(let code, let text): return .refused(code: code, text: text)
        case .failed(let f): return .failed(f)
        }
    }
}

extension ShareReply: LauncherReply {}

/// 一个 Unix 时间（秒）：不是数、不在 0～1e11 里的是 nil
func epochOf(_ x: Any?) -> Double? {
    jsonNumber(x).flatMap { $0.isFinite && $0 > 0 && $0 < 1e11 ? $0 : nil }
}
