// 两头之间的加密通道（这一头总是接入方）：握手、记录。格式照 server/README.md「远程会话的中转 → 握手、记录」。
import Foundation

public enum ChannelError: Error, Equatable {
    case length, auth, pad, tooLong
}

final class Channel {
    static let version: UInt8 = 1
    static let recordMax = 16384

    private let ka: Mac
    private let pid: Bytes
    private let sid: Bytes
    private let fps: Bytes
    private var nv = Bytes()
    private var sendSeq: UInt64 = 0
    private var recvSeq: UInt64 = 0
    private var out: SealKeys?
    private var inn: SealKeys?

    /// p：配对的密钥；fpH、fpV：配对时记下的宿主（电脑）、自己的指纹
    init?(p: Bytes, pid: String, sid: String, fpH: String, fpV: String) {
        guard let pidB = Bytes.unhex(pid), pidB.count == 16, let sidB = Bytes.unhex(sid), sidB.count == 16 else { return nil }
        ka = Mac(key: hmac(p, Bytes(utf8: "cca-remote/v1/auth")))
        self.pid = pidB
        self.sid = sidB
        fps = Bytes(utf8: fpH + "\0" + fpV + "\0")
    }

    /// 接入方 → 宿主（52 个字节）。nv：测试给定的随机数
    func hello(nv: Bytes? = nil) -> Bytes {
        self.nv = nv ?? random(32)
        return Bytes(utf8: "CR") + [1, Self.version] + self.nv + pid
    }

    /// 宿主回的 68 个字节 → 该发的确认（35 个字节）；宿主的证明不对是 nil（之后什么都不该再发）
    func confirm(_ reply: Bytes) -> Bytes? {
        guard reply.count == 68, reply[0] == 0x43, reply[1] == 0x52, reply[2] == 2, reply[3] == Self.version else { return nil }
        let nh = Bytes(reply[4..<36])
        let tagH = Bytes(reply[36...])
        let ctx = [Self.version] + pid + sid + nv + nh + fps
        guard same(tagH, ka.mac(Bytes(utf8: "host\0"), ctx)) else { return nil }
        let tagV = ka.mac(Bytes(utf8: "viewer\0"), ctx, tagH)
        let ks = Mac(key: ka.mac(Bytes(utf8: "session\0"), ctx, tagH, tagV))
        let key = { (name: String) in Mac(key: ks.mac(Bytes(utf8: name))) }
        out = SealKeys(enc: key("v2h-enc"), mac: key("v2h-mac"))
        inn = SealKeys(enc: key("h2v-enc"), mac: key("h2v-mac"))
        return Bytes(utf8: "CR") + [3] + tagV
    }

    /// 一条记录：序号(8) 密文长度(2) 密文 认证(16)。明文是 长度(2) 内容 零补齐到 32 的整数倍
    func seal(_ data: Bytes) throws -> Bytes {
        guard let out, data.count <= Self.recordMax else { throw ChannelError.tooLong }
        var pt = u16be(data.count) + data
        pt += Bytes(repeating: 0, count: (32 - pt.count % 32) % 32)
        let seq = u64be(sendSeq)
        sendSeq += 1
        xorStream(out.enc, seq, &pt)
        let head = seq + u16be(pt.count)
        return head + pt + out.mac.mac(head, pt).prefix(16)
    }

    /// buf 开头的一条记录 → (内容, 用掉的字节数)；还不够一条是 nil；长度、序号、认证、补齐不对抛错（该断开）
    func open(_ buf: ArraySlice<UInt8>) throws -> (data: Bytes, used: Int)? {
        guard let inn else { throw ChannelError.auth }
        guard buf.count >= 10 else { return nil }
        let s = buf.startIndex
        let n = Int(buf[s + 8]) << 8 | Int(buf[s + 9])
        if n > Self.recordMax + 2 + 31 || n % 32 != 0 || n == 0 { throw ChannelError.length }
        guard buf.count >= 26 + n else { return nil }
        let head = Bytes(buf[s..<s + 10])
        var ct = Bytes(buf[s + 10..<s + 10 + n])
        guard same(head.prefix(8), u64be(recvSeq)), same(buf[s + 10 + n..<s + 26 + n], inn.mac.mac(head, ct).prefix(16)) else {
            throw ChannelError.auth
        }
        recvSeq += 1
        xorStream(inn.enc, Bytes(head.prefix(8)), &ct)
        let size = Int(ct[0]) << 8 | Int(ct[1])
        guard size <= n - 2, ct[(2 + size)...].allSatisfy({ $0 == 0 }) else { throw ChannelError.pad }
        return (Bytes(ct[2..<2 + size]), 26 + n)
    }
}

// MARK: - 帧（记录里装的，和 cca 在一台机器上用的同一套：cli/src/cmd/remote/local.rs）

enum Frame {
    static let hello: UInt8 = 0x01, input: UInt8 = 0x02, resize: UInt8 = 0x03, detach: UInt8 = 0x04
    static let output: UInt8 = 0x12, exit: UInt8 = 0x13, notify: UInt8 = 0x16
    /// 会话现在的大小（列数、行数，和 `size` 一样）：新的宿主只给 HELLO 里说了能缩放的，接上时说一次（在回放前面），变了再说
    static let sessionSize: UInt8 = 0x17
    /// 远程启动（Launch.swift）：接入方 → 启动器，要起哪个模板（握手以后的头一帧，不发 HELLO）；启动器 → 接入方，起没起成（回完就断开）
    static let launch: UInt8 = 0x09, launched: UInt8 = 0x18
    /// 远程管理（Manage.swift）：接入方 → 启动器，要那台机器做哪一样（握手以后的头一帧，不发 HELLO）；启动器 → 接入方，做没做成（回完就断开）
    static let manage: UInt8 = 0x0a, managed: UInt8 = 0x19
    /// 结束会话（接入方 → 宿主，没有内容）：只在说明里说了这台手机结束得了的会话上发（SessionInfo.canEnd：能操作的配对，远程启动的、终端里起的都算）；
    /// 宿主那头的转接进程只替这样的转。结束了和会话自己退出一样：宿主发 exit、关上
    static let end: UInt8 = 0x07
    /// 改别名（接入方 → 宿主，内容是别名的 UTF-8，空的是去掉；不用先 HELLO：`RemoteClient.rename` 握手以后头一帧就是它）、改好了（宿主 →
    /// 接入方，内容是现在的别名，宿主清理过）。只在说明里说了改得了的会话上发（SessionInfo.canRename：能操作的配对、cca 3.9.5 起的宿主）
    static let rename: UInt8 = 0x0c, renamed: UInt8 = 0x1d
    /// 贴图片（接入方 → 宿主，`总长(4) 偏移(4) 数据`，大端，HELLO 以后；一张图拆成几帧，每帧的数据最多 `imageChunk`）、贴上了没有
    /// （宿主 → 接入方，一个字节，`ImagePaste.reply`）。只在说明里说了收图片的会话上发（SessionInfo.canImage）
    static let image: UInt8 = 0x0d, pasted: UInt8 = 0x1c
    /// 会话的内容简介（宿主 → 接入方，UTF-8，宿主清理过；空的是没有）：新的宿主在 HELLO 以后说一次（在回放前面），变了再说
    /// （cli/src/cmd/remote/local.rs 的 `TOPIC`）。终端上面那一行照它写（`SessionInfo.topicText` 再整理一遍）；旧的宿主不说
    static let topic: UInt8 = 0x1b
    /// 并行评审有等着定交不交给会话里的模型的意见（宿主 → 接入方，JSON：`Review`；空的是没有了）：新的宿主在 HELLO 以后有就说一次（在 TOPIC 后面、
    /// 回放前面），变了再说；只看的也收得到（看得到终端，按钮只给能操作的）。只有 Codex、Antigravity 的会话有（cli/src/cmd/remote/local.rs 的 `REVIEW`）
    static let review: UInt8 = 0x22
    /// 定交不交（接入方 → 宿主，JSON `{"send":交不交,"ids":[意见的编号…]}`：`ReviewDecision.payload`；不用先 HELLO，宿主那头的转接进程只替能操作的
    /// 配对转）、定下了没有（宿主 → 说的那一处，一个字节：`ReviewDecision.reply`）。local.rs 的 `REVIEW_SET`、`REVIEWED`
    static let reviewSet: UInt8 = 0x10, reviewed: UInt8 = 0x23
    /// 一张图片最多多大、一帧最多带多少（辅助程序的 IMAGE_MAX、IMAGE_CHUNK）
    static let imageMax = 10 << 20, imageChunk = 256 << 10
    /// HELLO 的标志：只看；能缩放（会话和这块屏幕不一样大时缩小了画、拖着看：新的宿主一接上、这台手机打了字时照它排，别处打了字
    /// 照别处排，会话多大经 `sessionSize` 告诉它。旧的宿主不认，照旧算进去；3.7.4～3.7.6 开的会话等它打了字才照它排）
    static let readOnly: UInt8 = 1, zoom: UInt8 = 4
    /// HELLO 的标志：回放要按写的时候的大小一段一段给（`past`；cli/src/cmd/remote/local.rs 的 `FLAG_SIZED`）。旧的宿主不认，照旧给一整段 output
    static let sized: UInt8 = 8
    /// 回放的一段（宿主 → 接入方，`列(2) 行(2) 输出`）：这一段是会话照这个大小时写的。只给 HELLO 里说了 `sized` 的，代替回放的那一个
    /// output，按先后一段接一段，最后一段是会话现在的大小（local.rs 的 `PAST`）
    static let past: UInt8 = 0x1f
    /// RESIZE 的第 5 个字节（可以没有）里的一位：照这一处排——全屏显示时会话照这块屏幕（iPad 上是这一格）的大小排，比电脑上的终端大也照它。
    /// 只在这台手机是最后打字的那一处时算（一说要就算它打了字），别处打了字照旧；旧的宿主只看前 4 个字节（cli/src/cmd/remote/local.rs 的 `FILL`）
    static let fill: UInt8 = 1
    static let max = 1 << 20

    static func make(_ kind: UInt8, _ payload: Bytes) -> Bytes {
        [kind] + u32be(payload.count) + payload
    }

    static func size(_ cols: Int, _ rows: Int) -> Bytes {
        u16be(cols) + u16be(rows)
    }

    static func validSize(_ cols: Int, _ rows: Int) -> Bool {
        (2...1000).contains(cols) && (2...1000).contains(rows)
    }

    /// past 帧的内容：写的时候会话多大（不在范围里的是 nil，这一段照旧画）和这一段输出；不到 4 个字节的不认
    static func pastPart(_ p: Bytes) -> (size: (cols: Int, rows: Int)?, bytes: Bytes)? {
        guard p.count >= 4 else { return nil }
        let c = Int(p[0]) << 8 | Int(p[1]), r = Int(p[2]) << 8 | Int(p[3])
        return (validSize(c, r) ? (c, r) : nil, Bytes(p[4...]))
    }
}

/// 开场白（中转那一头）：CCA-RELAY/1 view <票据> <cn> <证明>，和服务器该回的那一行
func relayLine(tid: String, tkey: Bytes, cn: String? = nil) -> (line: String, expect: String) {
    let cn = cn ?? random(8).hex
    let k = Mac(key: tkey)
    return ("CCA-RELAY/1 view \(tid) \(cn) \(k.mac(Bytes(utf8: "cview" + tid + cn)).b64url)\n",
            "CCA-RELAY/1 OK \(k.mac(Bytes(utf8: "s" + tid + cn)).b64url)")
}
