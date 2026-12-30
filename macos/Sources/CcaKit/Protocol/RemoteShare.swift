import Foundation

// 会话共享（PROTOCOL 9.7，要 `hello.remote_share`）：把这台 Mac 上的一个会话给 Team 里的别的设备（只能看，或者能操作），或者经一个链接给 Team 外面的人
// （只能看）。给了谁、到什么时候、能做什么都是 cca 定的、会话的宿主守着的，这里只读出来显示。

/// 会话现在共享给了谁（9.1 的 `sessions[].shares[]`、9.7 的 `shares[]`）：Team 里的一台设备，或者一个给 Team 外面的链接。
struct RemoteShare: Decodable, Sendable, Equatable, Identifiable {
    /// 共享的编号（32 个十六进制字符）：`cca remote unshare` 的参数
    var id: String
    var kind: RemoteShareKind
    /// 给人看的名字：Team 里那台设备的；链接的是打开它的那台设备自己说的，还没人打开时是空的
    var name: String
    var access: RemoteAccess
    /// `waiting`：链接还没人打开；`ok`：给到了
    var state: RemoteShareState
    var sinceEpoch: Double?
    /// 到什么时候：链接还没人打开时是它什么时候作废；到会话结束的是 nil
    var untilEpoch: Double?
    /// 正接着这个会话
    var watching: Bool
    /// Team 里那台设备的编号（`RemoteShareMember.id`）；链接的是 nil
    var member: String?

    enum CodingKeys: String, CodingKey {
        case id, kind, name, access, state, watching, member
        case sinceEpoch = "since_epoch"
        case untilEpoch = "until_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = nonEmpty(c.string(.id)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "remote share without id"))
        }
        self.id = id
        kind = c.lossy(RemoteShareKind.self, .kind) ?? RemoteShareKind(rawValue: "")
        name = Texts.plainLine(c.string(.name) ?? "", max: RemoteShare.nameMax)
        // 给 Team 外面的只能看（宿主守着，cca 也只会给 view）；缺了的往保守的方向取
        access = kind == .team ? c.lossy(RemoteAccess.self, .access) ?? .view : .view
        state = c.lossy(RemoteShareState.self, .state) ?? .ok
        sinceEpoch = c.double(.sinceEpoch)
        untilEpoch = c.double(.untilEpoch)
        watching = c.bool(.watching) ?? false
        member = nonEmpty(c.string(.member))
    }

    /// 设备的名字最多显示几个字（服务器记的最长 64）
    static let nameMax = 64

    /// 链接还没人打开
    var waiting: Bool { state == .waiting }
}

/// `kind`：`team` 给 Team 里的一台设备，`link` 经链接给 Team 外面的（只能看）。
struct RemoteShareKind: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let team = RemoteShareKind(rawValue: "team")
    static let link = RemoteShareKind(rawValue: "link")
    static let allKnown: [RemoteShareKind] = [.team, .link]
}

/// `shares[].state`：`waiting` 链接还没人打开；`ok` 给到了。
struct RemoteShareState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let waiting = RemoteShareState(rawValue: "waiting")
    static let ok = RemoteShareState(rawValue: "ok")
    static let allKnown: [RemoteShareState] = [.waiting, .ok]
}

/// 别人共享给这台 Mac 的会话（9.1 的 `sessions[].shared`）
struct RemoteShared: Decodable, Sendable, Equatable {
    /// 共享的编号：`cca remote unshare` 用它是「不再显示」
    var id: String
    var kind: RemoteShareKind
    /// 到什么时候；到会话结束的是 nil
    var untilEpoch: Double?

    enum CodingKeys: String, CodingKey {
        case id, kind
        case untilEpoch = "until_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = nonEmpty(c.string(.id)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "shared session without id"))
        }
        self.id = id
        kind = c.lossy(RemoteShareKind.self, .kind) ?? RemoteShareKind(rawValue: "")   // 不是 team 的都当外面来的：只能看（RemoteSession.access）
        untilEpoch = c.double(.untilEpoch)
    }
}

/// Team 里能共享给的一台设备（`remote share <会话的 id> --json` 的 `members[]`；没有这台 Mac 自己）
struct RemoteShareMember: Decodable, Sendable, Equatable, Identifiable {
    /// 设备的编号（16 个十六进制字符）：`cca remote share` 后面写给谁用它
    var id: String
    var name: String
    /// 多少秒以前连过 Team 的服务器；还没来过是 nil
    var seenAge: Double?

    enum CodingKeys: String, CodingKey {
        case id, name
        case seenAge = "seen_age"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = nonEmpty(c.string(.id)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "share member without id"))
        }
        self.id = id
        name = nonEmpty(Texts.plainLine(c.string(.name) ?? "", max: RemoteShare.nameMax)) ?? id
        seenAge = c.double(.seenAge).map { max($0, 0) }
    }
}

/// `cca remote share <会话的 id> --json`（PROTOCOL 9.7）：能共享给 Team 里的哪几台、现在共享给了谁。没问到服务器不算失败：`members` 是 nil、原因在 `error` 里。
struct RemoteShareDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "remote_share"

    var version: Int?
    var kind: String?
    /// 哪个会话（完整的编号）
    var session: String
    /// 会话走哪个 Team 的服务器（给人看的名字）
    var teamName: String?
    /// 最近来过的在前
    var members: [RemoteShareMember]?
    var shares: [RemoteShare]
    var error: String?

    enum CodingKeys: String, CodingKey {
        case version, kind, session, members, shares, error
        case teamName = "team_name"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        session = c.string(.session) ?? ""
        teamName = nonEmpty(c.string(.teamName))
        members = c.lossyArray(RemoteShareMember.self, .members)
        shares = c.lossyArray(RemoteShare.self, .shares) ?? []
        error = nonEmpty(c.string(.error))
    }
}

/// `cca remote share <会话的 id> --link --for <多久> --json`（PROTOCOL 9.7）：给 Team 外面的链接。里面有一次性的配对码：只在内存里、只给人复制和画成二维码，
/// 不写进日志、不放进命令行。
struct RemoteShareLinkDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "remote_share_link"
    static let scheme = "cca-remote://share?"

    var version: Int?
    var kind: String?
    var session: String
    /// 共享的编号（`RemoteShare.id`）：有人打开以后那一行的 `state` 变成 `ok`
    var id: String
    var url: String
    /// 这时候以前没人打开就作废
    var expiresEpoch: Double?
    /// 打开以后能看多少秒
    var seconds: Double?

    enum CodingKeys: String, CodingKey {
        case version, kind, session, id, url, seconds
        case expiresEpoch = "expires_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        session = c.string(.session) ?? ""
        guard let id = nonEmpty(c.string(.id)), let url = c.string(.url), url.hasPrefix(Self.scheme) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "share link without id or url"))
        }
        self.id = id
        self.url = url
        expiresEpoch = c.double(.expiresEpoch)
        seconds = c.double(.seconds)
    }
}
