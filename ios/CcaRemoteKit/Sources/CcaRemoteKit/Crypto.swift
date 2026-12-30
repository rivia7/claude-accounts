// 配对、会话的说明用到的密码学。格式照 server/README.md「远程会话的中转」，和 cca 的辅助程序（cli/src/cmd/remote/crypto.rs）、
// tests/kit/spec.rs 是同一套：几份实现要能互相配对、握手、收发。只用 HMAC-SHA256（CryptoKit）和 PBKDF2（CommonCrypto）；打开共享的链接时
// 另掺一把只用一次的 X25519（CryptoKit，LinkKey）。
import CommonCrypto
import CryptoKit
import Foundation

/// 一把 HMAC-SHA256 的密钥：初始化好的状态留着，每次复制一份接着算（加密记录要一块块地出密钥流）
public struct Mac {
    private let base: HMAC<SHA256>

    init(key: Bytes) {
        base = HMAC<SHA256>(key: SymmetricKey(data: key))
    }

    func mac(_ parts: Bytes...) -> Bytes {
        var h = base
        for p in parts {
            h.update(data: p)
        }
        return Bytes(h.finalize())
    }
}

func hmac(_ key: Bytes, _ msg: Bytes) -> Bytes {
    Mac(key: key).mac(msg)
}

func sha256(_ b: Bytes) -> Bytes {
    Bytes(SHA256.hash(data: b))
}

/// 加密和认证各一把
struct SealKeys {
    let enc: Mac
    let mac: Mac

    init(enc: Mac, mac: Mac) {
        self.enc = enc
        self.mac = mac
    }

    /// 从一把密钥派生：HMAC(k, "enc")、HMAC(k, "mac")
    init(from k: Mac) {
        enc = Mac(key: k.mac(Bytes(utf8: "enc")))
        mac = Mac(key: k.mac(Bytes(utf8: "mac")))
    }
}

/// 密钥流：HMAC(enc, nonce + 8 字节大端的块号)，一块 32 个字节，和 data 异或（原地改）
func xorStream(_ enc: Mac, _ nonce: Bytes, _ data: inout Bytes) {
    var at = 0
    var i: UInt64 = 0
    while at < data.count {
        let ks = enc.mac(nonce, u64be(i))
        let n = Swift.min(32, data.count - at)
        for j in 0..<n {
            data[at + j] ^= ks[j]
        }
        at += 32
        i += 1
    }
}

// MARK: - 封好的一份（{n, c, t}：配对时交换的、会话的说明）

private func sealTag(_ label: String, _ mac: Mac, _ ad: [String], _ n: Bytes, _ c: Bytes) -> Bytes {
    mac.mac(Bytes(utf8: ([label] + ad).map { $0 + "\0" }.joined()), n, c)
}

func seal(_ label: String, _ keys: SealKeys, _ ad: [String], _ pt: Bytes, nonce: Bytes? = nil) -> [String: String] {
    let n = nonce ?? random(16)
    var c = pt
    xorStream(keys.enc, n, &c)
    return ["n": n.b64, "c": c.b64, "t": sealTag(label, keys.mac, ad, n, c).b64]
}

/// 认证过的明文；认证不过、样子不对是 nil
func unseal(_ label: String, _ keys: SealKeys, _ ad: [String], _ blob: Any?) -> Bytes? {
    guard let blob = blob as? [String: Any], let ns = blob["n"] as? String, let cs = blob["c"] as? String, let ts = blob["t"] as? String,
          let n = Bytes.unb64(ns), var c = Bytes.unb64(cs), let t = Bytes.unb64(ts), n.count == 16,
          same(t, sealTag(label, keys.mac, ad, n, c))
    else { return nil }
    xorStream(keys.enc, n, &c)
    return c
}

/// JSON，用空格补齐到 256 的整数倍（密文的长短不透露名字有多长）
func padded(_ obj: [String: Any]) -> Bytes {
    var pt = Bytes((try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys])) ?? Data("{}".utf8))
    pt += Bytes(repeating: 0x20, count: (256 - pt.count % 256) % 256)
    return pt
}

func parsed(_ pt: Bytes) -> [String: Any]? {
    (try? JSONSerialization.jsonObject(with: Data(pt))) as? [String: Any]
}

/// JSON 里的一个数（true / false 不算：JSONSerialization 把它们也给成 NSNumber）
func jsonNumber(_ x: Any?) -> Double? {
    guard let n = x as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() else { return nil }
    return n.doubleValue
}

/// JSON 里的一个整数
func jsonInt(_ x: Any?) -> Int? {
    guard let d = jsonNumber(x), d.rounded() == d, abs(d) < 1e15 else { return nil }
    return Int(d)
}

// MARK: - 配对码

private let b32 = Array("0123456789ABCDEFGHJKMNPQRSTVWXYZ".utf8)   // Crockford base32

/// 输入的配对码（大小写、横线、空格随意；I L 当 1、O 当 0）→ 10 个字节；不对是 nil
public func codeBytes(_ input: String) -> Bytes? {
    var digits = [UInt8]()
    for ch in input.uppercased().unicodeScalars {
        switch ch {
        case "-", " ", "\t", "\n", "\r": continue
        case "I", "L": digits.append(1)
        case "O": digits.append(0)
        default:
            guard ch.isASCII, let v = b32.firstIndex(of: UInt8(ch.value)) else { return nil }
            digits.append(UInt8(v))
        }
    }
    guard digits.count == 16 else { return nil }
    var out = Bytes()
    var acc: UInt32 = 0
    var bits = 0
    for d in digits {
        acc = acc << 5 | UInt32(d)
        bits += 5
        if bits >= 8 {
            bits -= 8
            out.append(UInt8(truncatingIfNeeded: acc >> UInt32(bits)))
            acc &= (1 << UInt32(bits)) - 1
        }
    }
    return out
}

/// 10 个字节 → XXXX-XXXX-XXXX-XXXX
public func codeText(_ c: Bytes) -> String {
    var out = [UInt8]()
    var acc: UInt32 = 0
    var bits = 0
    for b in c {
        acc = acc << 8 | UInt32(b)
        bits += 8
        while bits >= 5 {
            bits -= 5
            out.append(b32[Int(acc >> UInt32(bits) & 31)])
            acc &= (1 << UInt32(bits)) - 1
        }
    }
    var s = ""
    for (i, ch) in out.enumerated() {
        if i > 0, i % 4 == 0 { s += "-" }
        s += String(UnicodeScalar(ch))
    }
    return s
}

// MARK: - 配对

struct PairKeys {
    let kc: Mac
    let keys: SealKeys
    let rid: String
}

/// PBKDF2-HMAC-SHA256
func pbkdf2(_ password: Bytes, salt: Bytes, rounds: UInt32, length: Int) -> Bytes {
    var out = Bytes(repeating: 0, count: length)
    let rc = password.withUnsafeBufferPointer { pw in
        CCKeyDerivationPBKDF(CCPBKDFAlgorithm(kCCPBKDF2), pw.baseAddress.map { UnsafeRawPointer($0).assumingMemoryBound(to: CChar.self) },
                             pw.count, salt, salt.count, CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA256), rounds, &out, length)
    }
    precondition(rc == kCCSuccess, "PBKDF2")
    return out
}

/// 配对码 → {kc, keys, rid}。配对码只有 80 位，所以这一步故意算得慢（PBKDF2 65536 轮）：别在主线程上调
func pairKeys(_ code: Bytes) -> PairKeys {
    let kc = Mac(key: pbkdf2(code, salt: Bytes(utf8: "cca-remote/v1/pair"), rounds: 65536, length: 32))
    return PairKeys(kc: kc, keys: SealKeys(from: kc), rid: String(kc.mac(Bytes(utf8: "rid")).hex.prefix(32)))
}

/// 配对时放到服务器上的那一份。role："a" 显示配对码的 / "b" 输入的。x：打开共享的链接时多放的那一把一次性公钥（LinkKey.pub）
func pairMsg(_ keys: SealKeys, rid: String, role: String, fp: String, nonce: Bytes, name: String, x: Bytes? = nil) -> [String: String] {
    var doc: [String: Any] = ["v": 1, "fp": fp, "n": nonce.hex, "name": name]
    if let x { doc["x"] = x.hex }
    return seal("cca-remote-pair", keys, [rid, role], padded(doc))
}

struct PairOpened {
    let fp: String
    let n: Bytes
    let name: String
    /// 是共享一个会话的（宿主在里面多写一项 share）：给看哪一个会话、看多少秒。普通的配对没有
    var share: ShareOffer?
}

/// 共享的链接里宿主说的：给看哪一个会话、从配成时算起看多少秒，和它那一把一次性公钥（LinkKey 拿它算密钥）
struct ShareOffer: Equatable {
    let sid: String
    let ttl: Double
    let x: Bytes

    init?(json s: Any?, x: Any?) {
        guard let d = s as? [String: Any], let sid = d["sid"] as? String, lowerHex(sid, 32), let ttl = jsonInt(d["ttl"]), ttl > 0,
              let x = (x as? String).flatMap(Bytes.unhex), x.count == 32
        else { return nil }
        self.sid = sid
        self.ttl = Double(ttl)
        self.x = x
    }
}

/// 打开共享的链接时这台手机出的一把只用这一次的 X25519 密钥：和宿主的那一把算出来的掺进密钥里。链接是经聊天软件发来的，原文日后给别人看到了，
/// 光凭它（连同服务器上的密文）也算不出这一次的密钥
struct LinkKey {
    private let key = Curve25519.KeyAgreement.PrivateKey()

    var pub: Bytes { Bytes(key.publicKey.rawRepresentation) }

    /// p0：照配对算出来的（pairSecret）；host：宿主的那一把公钥，不像样（长短不对、算出来全是零）是 nil。回这一次的密钥 P 和它的编号
    func secret(_ p0: Bytes, host: Bytes) -> (p: Bytes, pid: String)? {
        guard let theirs = try? Curve25519.KeyAgreement.PublicKey(rawRepresentation: host),
              let z = (try? key.sharedSecretFromKeyAgreement(with: theirs))?.withUnsafeBytes({ Bytes($0) }), z.contains(where: { $0 != 0 })
        else { return nil }
        let p = Mac(key: p0).mac(Bytes(utf8: "cca-remote/v1/share-dh\0"), z, host, pub)
        return (p, pairID(p))
    }
}

func pairOpen(_ keys: SealKeys, rid: String, role: String, _ blob: Any?) -> PairOpened? {
    guard let pt = unseal("cca-remote-pair", keys, [rid, role], blob), let j = parsed(pt), jsonInt(j["v"]) == 1, let fp = j["fp"] as? String, let ns = j["n"] as? String, let n = Bytes.unhex(ns), n.count == 32
    else { return nil }
    var share: ShareOffer?
    if let s = j["share"] {
        // 写着 share、样子又不对的（没带那一把一次性公钥的也是）：不猜它是配对还是共享，当解不开
        guard let offer = ShareOffer(json: s, x: j["x"]) else { return nil }
        share = offer
    }
    return PairOpened(fp: fp, n: n, name: j["name"] as? String ?? "", share: share)
}

/// 两台设备之间的密钥 P 和它的编号（服务器只知道编号）。a 是显示配对码的那台
func pairSecret(_ kc: Mac, na: Bytes, nb: Bytes, fpa: String, fpb: String) -> (p: Bytes, pid: String) {
    let p = kc.mac(Bytes(utf8: "secret\0"), na, nb, Bytes(utf8: fpa + "\0" + fpb + "\0"))
    return (p, pairID(p))
}

/// 一把密钥 P 的编号
private func pairID(_ p: Bytes) -> String {
    String(hmac(p, Bytes(utf8: "cca-remote/v1/pid")).hex.prefix(32))
}

/// 对方写的、服务器转交的文字，显示之前：去掉控制字符、双向控制字符，限制长度（按 Unicode 码位数），去掉两头的空白
public func clean(_ s: Any?, _ max: Int) -> String {
    guard let s = s as? String else { return "" }
    let kept = s.unicodeScalars.filter { u in
        let v = u.value
        return !(v <= 0x1F || (0x7F...0x9F).contains(v) || v == 0x200E || v == 0x200F || (0x202A...0x202E).contains(v)
            || (0x2066...0x2069).contains(v))
    }
    var out = String.UnicodeScalarView()
    out.append(contentsOf: kept.prefix(max))
    return String(out).trimmingCharacters(in: .whitespacesAndNewlines)
}

/// 会话的说明（宿主封给这个配对的）
public struct SessionInfo: Sendable, Equatable {
    public let machine: String
    public let tool: String
    public let name: String
    public let cwd: String
    public let since: Double
    /// 只看（宿主那边定的）
    public let viewOnly: Bool
    /// 会话用的是哪个账号（账号摘要，和账号的状态里的 AccountStatus.aid 一样：「账号」页照它把会话放到账号下面）；
    /// 那台电脑不在 Team 里、旧版的宿主没给是空的
    public let aid: String
    /// 这台手机结束得了它（宿主说的 end：能操作的配对，远程启动的、终端里起的会话都算；4.0.17 及以前的宿主只给远程启动的，更旧的不说）
    public let canEnd: Bool
    /// 会话的内容简介：会话的标题（Claude Code、Codex 给会话起的、/rename 改的，Antigravity 的会话标题；宿主记着，变了再报一次说明）。
    /// 一行、最多 topicMax 个字；还没有、旧版的宿主不给是空的
    public let topic: String
    /// 内容简介最多几个字（辅助程序的 TOPIC_MAX）
    public static let topicMax = 80
    /// 宿主说的内容简介（TOPIC 帧的内容，UTF-8）照说明里的 `topic` 那样整理：换行、几个空白并成一个空格，去掉控制字符，最多 topicMax 个字
    public static func topicText(_ payload: Bytes) -> String {
        clean(String(decoding: payload, as: UTF8.self).split(whereSeparator: \.isWhitespace).joined(separator: " "), topicMax)
    }
    /// 会话的别名（在电脑上 cca remote rename、Mac App 和这台手机上改的，宿主记着，变了再报一次说明）：一行、最多 aliasMax 个字；没起过、
    /// 旧版的宿主不给是空的。列表、终端的标题先写它
    public let alias: String
    /// 这台手机改得了它的别名（宿主说的 rename：能操作的配对、cca 3.9.5 起的宿主）
    public let canRename: Bool
    /// 这台手机贴得了图片（宿主说的 image：能操作的配对、会话里的程序收图片——Claude Code、Codex、Antigravity 都收，cca 3.9.5 起的宿主）
    public let canImage: Bool
    /// 这个会话共享得了（宿主说的 share：能操作的配对、能共享会话的那一版 cca 起的宿主）：给 Team 里的设备，或者给 Team 外面的人一个只能看的链接。共享经远程管理
    /// 请那台电脑做（ManageOp.share……），要它让这台手机管理
    public let canShare: Bool
    /// 现在共享着几个（宿主说的 shared：给了 Team 里的几台、开着几个链接）
    public let shared: Int
    /// 别名最多几个字（辅助程序的 ALIAS_MAX）
    public static let aliasMax = 40
    /// 宿主在局域网里的地址（`a.b.c.d:端口`，照说明里的先后，最多 lanMax 个）：这台手机和它在同一个网段里时，接入先直接连过去（局域网直连，
    /// Lan.swift）。那台电脑关了局域网直连、开着防火墙、不在局域网里，旧版的宿主不给，都是空的
    public let lan: [String]
    /// 说明里最多几个地址（辅助程序 lan.rs 的 MAX_ADDRS）
    public static let lanMax = 4
    /// 在哪一次多账号协作里（说明里的 swarm）：领队，还是哪个队员。列表照它把队员放到领队下面；不在协作里、旧版的宿主不给是 nil
    public let swarm: SwarmTag?
    /// 协作的队员这一轮怎么样了（说明里的 turn，只有队员有）：旧版的宿主不给、状态认不出是 nil（当在干活）
    public let turn: SwarmTurn?
    /// 并行评审有等着定交不交给会话里的模型的意见（说明里的 review：只给能操作的配对，只有 Codex、Antigravity 的会话有；Review.swift）：会话列表里
    /// 说一句。没有、只让看的、旧版的宿主不给是 nil；接着的终端照宿主说的 REVIEW 帧（Attachment.onReview）
    public let review: Review?

    public init(machine: String, tool: String, name: String, cwd: String, since: Double, viewOnly: Bool, aid: String = "", canEnd: Bool = false,
                topic: String = "", alias: String = "", canRename: Bool = false, canImage: Bool = false, lan: [String] = [],
                swarm: SwarmTag? = nil, turn: SwarmTurn? = nil, review: Review? = nil, canShare: Bool = false, shared: Int = 0) {
        self.machine = machine
        self.tool = tool
        self.name = name
        self.cwd = cwd
        self.since = since
        self.viewOnly = viewOnly
        self.aid = aid
        self.canEnd = canEnd && !viewOnly
        self.topic = topic
        self.alias = alias
        self.canRename = canRename && !viewOnly
        self.canImage = canImage && !viewOnly
        self.canShare = canShare && !viewOnly
        self.shared = viewOnly ? 0 : max(shared, 0)
        self.lan = Array(lan.filter { Lan.parse($0) != nil }.prefix(Self.lanMax))
        self.swarm = swarm
        self.turn = turn
        self.review = viewOnly ? nil : review
    }

    /// 别人只共享给这台手机看的那个会话的说明：是哪个程序、哪台机器、别名、什么时候起的，别的都不要（宿主本来就不写，也不认）
    var watched: SessionInfo {
        SessionInfo(machine: machine, tool: tool, name: "", cwd: "", since: since, viewOnly: true, alias: alias)
    }
}

/// 会话在哪一次多账号协作里（说明里的 swarm：`{"id":协作的编号,"role":"lead"|"worker","name":队员的名字,"board":看板的编号}`，名字只有队员有，
/// 看板的编号只有领队有）。编号不是
/// 16 个小写的十六进制字符、队员的名字样子不对、role 认不出的不认：这个会话当不在协作里（和辅助程序 local.rs 的 SwarmTag::from_dict 一样）
public struct SwarmTag: Sendable, Equatable {
    /// 协作的编号：同一次协作的领队、队员一样
    public let id: String
    /// 是队员（不是就是领队）
    public let worker: Bool
    /// 队员的名字（1～nameMax 个小写字母、数字、-，不以 - 开头；它的分支名、文件夹名里也用它）；领队的是空的
    public let name: String
    /// 领队的：这次协作的看板最新一条的编号（说明里的 board，正整数；还没有、队员的、旧版的宿主不给是 0）。变了再经远程管理要看板
    /// （ManageOp.swarmBoard）
    public let board: Int
    /// 队员的名字最多几个字（辅助程序的 SwarmTag::name_ok）
    public static let nameMax = 24

    public init?(id: String, worker: Bool, name: String = "", board: Int = 0) {
        guard lowerHex(id, 16) else { return nil }
        if worker {
            let b = Array(name.utf8)
            guard (1...Self.nameMax).contains(b.count), b[0] != 0x2D,
                  b.allSatisfy({ (0x61...0x7A).contains($0) || (0x30...0x39).contains($0) || $0 == 0x2D }) else { return nil }
        }
        self.id = id
        self.worker = worker
        self.name = worker ? name : ""
        self.board = worker ? 0 : max(board, 0)
    }

    /// 说明里的那一项
    init?(json j: Any?) {
        guard let d = j as? [String: Any], let id = d["id"] as? String else { return nil }
        switch d["role"] as? String {
        case "lead": self.init(id: id, worker: false, board: jsonInt(d["board"]) ?? 0)
        case "worker": self.init(id: id, worker: true, name: d["name"] as? String ?? "")
        default: return nil
        }
    }
}

/// 协作的队员这一轮怎么样了（说明里的 turn：`{"state":…,"at":Unix 时间,"limit":true,"code":退出码}`，limit、code 只在有的时候写）。
/// 状态认不出的不认（和辅助程序 local.rs 的 Turn::from_dict 一样）
public struct SwarmTurn: Sendable, Equatable {
    public enum State: String, Sendable, CaseIterable {
        /// 刚起来（还没交过话）、在干活、做完了、在等用户（确认、回答）、出错停下了（额度用完、登录失效……）、程序已经退出了
        case starting, working, done, ask, failed, ended
    }
    public let state: State
    /// 什么时候变成这样的（Unix 时间，秒）；不是数、不在 0～1e11 里的是 0
    public let at: Double
    /// failed：是额度用完了（只认 true）
    public let limit: Bool
    /// ended：程序的退出码
    public let code: Int?

    public init(state: State, at: Double = 0, limit: Bool = false, code: Int? = nil) {
        self.state = state
        self.at = at
        self.limit = limit
        self.code = code
    }

    /// 说明里的那一项
    init?(json j: Any?) {
        guard let d = j as? [String: Any], let state = (d["state"] as? String).flatMap(State.init(rawValue:)) else { return nil }
        let at = jsonNumber(d["at"]).flatMap { $0.isFinite && $0 > 0 && $0 < 1e11 ? $0 : nil } ?? 0
        self.init(state: state, at: at, limit: jsonBool(d["limit"]) == true, code: jsonInt(d["code"]))
    }
}

/// P 派生的“会话的说明”的密钥
func dirKeys(_ p: Bytes) -> SealKeys {
    SealKeys(from: Mac(key: hmac(p, Bytes(utf8: "cca-remote/v1/dir"))))
}

func dirOpen(_ keys: SealKeys, pid: String, sid: String, _ blob: Any?) -> SessionInfo? {
    guard let pt = unseal("cca-remote-dir", keys, [pid, sid], blob), let j = parsed(pt) else { return nil }
    return dirInfo(j)
}

/// 解开的说明（JSON）读成 SessionInfo：不是 v1 的是 nil
func dirInfo(_ j: [String: Any]) -> SessionInfo? {
    guard jsonInt(j["v"]) == 1 else { return nil }
    let since = jsonNumber(j["since"]).flatMap { $0.isFinite ? $0 : nil } ?? 0
    let aid = (j["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
    // 内容简介、别名：换行、几个空白并成一个空格（宿主那边也这样做过；别的宿主送来的照样整理）
    let line = { (v: Any?) in (v as? String).map { $0.split(whereSeparator: \.isWhitespace).joined(separator: " ") } }
    let topic = line(j["topic"])
    return SessionInfo(machine: clean(j["machine"], 48), tool: clean(j["tool"], 16), name: clean(j["name"], 48), cwd: clean(j["cwd"], 200),
                       since: since, viewOnly: j["access"] as? String == "view", aid: aid, canEnd: jsonBool(j["end"]) == true,
                       topic: clean(topic, SessionInfo.topicMax), alias: clean(line(j["alias"]), SessionInfo.aliasMax),
                       canRename: jsonBool(j["rename"]) == true, canImage: jsonBool(j["image"]) == true,
                       lan: (j["lan"] as? [Any] ?? []).compactMap { $0 as? String },
                       swarm: SwarmTag(json: j["swarm"]), turn: SwarmTurn(json: j["turn"]), review: Review(json: j["review"]),
                       canShare: jsonBool(j["share"]) == true, shared: jsonInt(j["shared"]) ?? 0)
}
