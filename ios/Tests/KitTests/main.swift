// CcaRemoteKit 的对照测试：tests/ios_kit.rs 用 tests/kit/spec.rs（照 server/README.md 独立写的那一份）出数据，
// 这里逐项核对；这一份算出来的（封的配对消息、发的记录、签名）写到输出文件里，再由 Rust 那头核对。
// 用法：kit-tests 输入.json 输出.json。和 CcaRemoteKit 的源码编在同一个模块里（要用到 internal 的函数）
import Foundation

var failed = 0
var passed = 0

func check(_ ok: Bool, _ what: String) {
    if ok {
        passed += 1
    } else {
        failed += 1
        print("FAIL \(what)")
    }
}

/// 收一条记录的结果：short（还不够一条）、throws（该断开）、内容的十六进制
func opened(_ ch: Channel, _ b: Bytes) -> String {
    do {
        guard let r = try ch.open(b[...]) else { return "short" }
        return r.data.hex
    } catch {
        return "throws"
    }
}

func hx(_ x: Any?) -> Bytes {
    Bytes.unhex(x as? String ?? "") ?? []
}

// ---- 测试里的小服务器（请求、数据端口换地址的那几项用） ----

/// 在 127.0.0.1 上绑一个随便挑的端口：回 (套接字, 端口)
func boundSocket(listening: Bool) -> (fd: Int32, port: UInt16) {
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    var addr = sockaddr_in()
    addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    addr.sin_family = sa_family_t(AF_INET)
    addr.sin_addr.s_addr = inet_addr("127.0.0.1")
    var len = socklen_t(MemoryLayout<sockaddr_in>.size)
    _ = withUnsafeMutablePointer(to: &addr) { p in
        p.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa -> Int32 in
            _ = bind(fd, sa, len)
            if listening { _ = listen(fd, 16) }
            return getsockname(fd, sa, &len)
        }
    }
    return (fd, UInt16(bigEndian: addr.sin_port))
}

/// 一个没人听的端口（连它马上就是连不上）
func closedPort() -> UInt16 {
    let s = boundSocket(listening: false)
    close(s.fd)
    return s.port
}

/// 在 127.0.0.1 上听一个随便挑的端口，每进来一条连接就在另一条线上交给 serve（读、写、关都是它的事）
final class MiniServer: @unchecked Sendable {
    let port: UInt16
    private let lock = NSLock()
    private var n = 0

    init(_ serve: @escaping @Sendable (Int32) -> Void) {
        let s = boundSocket(listening: true)
        port = s.port
        Thread.detachNewThread { [weak self] in
            while true {
                let c = accept(s.fd, nil, nil)
                if c < 0 { break }
                var one: Int32 = 1
                setsockopt(c, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
                self?.count()
                Thread.detachNewThread { serve(c) }
            }
        }
    }

    private func count() {
        lock.lock()
        n += 1
        lock.unlock()
    }

    /// 进来过几条连接
    var hits: Int {
        lock.lock()
        defer { lock.unlock() }
        return n
    }
}

/// 一条连接上读到换行为止的一行（不带换行）；对面关了、太长了就是读到的那些
func sockLine(_ fd: Int32) -> String {
    var out = Bytes()
    var b: UInt8 = 0
    while out.count < 4096, read(fd, &b, 1) == 1, b != 10 { out.append(b) }
    return String(decoding: out, as: UTF8.self)
}

/// 读完一个 HTTP 请求（头，加上 Content-Length 那么长的内容）
func sockRequest(_ fd: Int32) {
    var head = Bytes()
    var b: UInt8 = 0
    while head.count < 65536, !head.suffix(4).elementsEqual([13, 10, 13, 10]), read(fd, &b, 1) == 1 { head.append(b) }
    let lines = String(decoding: head, as: UTF8.self).lowercased().components(separatedBy: "\r\n")
    var left = lines.first { $0.hasPrefix("content-length:") }.flatMap { Int($0.dropFirst(15).trimmingCharacters(in: .whitespaces)) } ?? 0
    var buf = [UInt8](repeating: 0, count: 4096)
    while left > 0 {
        let n = read(fd, &buf, min(left, buf.count))
        if n <= 0 { break }
        left -= n
    }
}

func sockSay(_ fd: Int32, _ text: String) {
    let b = Bytes(utf8: text)
    _ = b.withUnsafeBytes { write(fd, $0.baseAddress, b.count) }
}

/// 回一个 200，内容是这段 JSON
func sockHTTP(_ fd: Int32, _ json: String) {
    sockSay(fd, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: \(json.utf8.count)\r\nConnection: close\r\n\r\n" + json)
}

/// 像数据端口那样：读开场白、记下来，回 reply 给的那一行，过一会儿断开
func relayish(_ fd: Int32, _ heard: Lines, _ reply: (String) -> String) {
    let line = sockLine(fd)
    heard.add(line)
    sockSay(fd, reply(line))
    usleep(400_000)
    close(fd)
}

/// 开场白里的随机数（CCA-RELAY/1 view 票据 随机数 证明）
func relayNonce(_ line: String) -> String {
    line.split(separator: " ").dropFirst(3).first.map(String.init) ?? ""
}

/// 只在内存里的配对表和密钥
final class MemStore: RemoteStore {
    private var secrets = [String: Bytes]()
    private var peers: Data?

    func secret(_ key: String) -> Bytes? { secrets[key] }
    func setSecret(_ key: String, _ value: Bytes?) throws { secrets[key] = value }
    func peersData() -> Data? { peers }
    func setPeersData(_ data: Data) throws { peers = data }
}

/// 几条线一起往里放的一个值
final class Held<T>: @unchecked Sendable {
    private let lock = NSLock()
    private var v: T?

    func set(_ x: T) {
        lock.lock()
        v = x
        lock.unlock()
    }

    var value: T? {
        lock.lock()
        defer { lock.unlock() }
        return v
    }
}

/// 几条线一起往里加的几行
final class Lines: @unchecked Sendable {
    private let lock = NSLock()
    private var l = [String]()

    func add(_ s: String) {
        lock.lock()
        l.append(s)
        lock.unlock()
    }

    var all: [String] {
        lock.lock()
        defer { lock.unlock() }
        return l
    }
}

/// 等一个异步的结果（另起一个任务，这条线等着；一分钟没等到是 nil）
func awaited<T: Sendable>(_ f: @escaping @Sendable () async -> T) -> T? {
    let got = Held<T>(), done = DispatchSemaphore(value: 0)
    Task.detached {
        got.set(await f())
        done.signal()
    }
    _ = done.wait(timeout: .now() + 60)
    return got.value
}

let args = CommandLine.arguments
guard args.count == 3, let raw = FileManager.default.contents(atPath: args[1]),
      let v = (try? JSONSerialization.jsonObject(with: raw)) as? [String: Any]
else {
    print("用法：kit-tests 输入.json 输出.json")
    exit(64)
}
var out = [String: Any]()

// 配对码
for c in v["codes"] as? [[String: Any]] ?? [] {
    let b = hx(c["hex"])
    let text = c["text"] as? String ?? ""
    check(codeText(b) == text, "codeText \(text)")
    check(codeBytes(text) == b, "codeBytes \(text)")
    check(codeBytes(text.lowercased().replacingOccurrences(of: "-", with: " ")) == b, "codeBytes 小写、空格 \(text)")
    check(pairKeys(b).rid == c["rid"] as? String, "rid \(text)")
}
check(codeBytes("IL0O-0000-0000-0000") == codeBytes("1100-0000-0000-0000"), "I L 当 1、O 当 0")
for bad in v["bad_codes"] as? [String] ?? [] {
    check(codeBytes(bad) == nil, "不认 \(bad)")
}

// 配对：电脑（a）那一份 kit::spec 封的，这边解开；这边（b）封一份给 kit::spec 解；两边算出同一把 P
if let p = v["pair"] as? [String: Any] {
    let k = pairKeys(hx(p["code"]))
    let rid = k.rid
    let opened = pairOpen(k.keys, rid: rid, role: "a", p["msg_a"])
    check(opened?.fp == p["fp_a"] as? String && opened?.n == hx(p["n_a"]) && opened?.name == p["name_a"] as? String, "解开电脑那一份")
    check(pairOpen(k.keys, rid: rid, role: "b", p["msg_a"]) == nil, "角色不对解不开")
    check(pairOpen(pairKeys(hx(p["other_code"])).keys, rid: rid, role: "a", p["msg_a"]) == nil, "配对码不对解不开")
    let s = pairSecret(k.kc, na: hx(p["n_a"]), nb: hx(p["nb"]), fpa: p["fp_a"] as? String ?? "", fpb: p["fp_b"] as? String ?? "")
    check(s.p == hx(p["p"]) && s.pid == p["pid"] as? String, "P 和配对编号")
    out["msg_b"] = pairMsg(k.keys, rid: rid, role: "b", fp: p["fp_b"] as? String ?? "", nonce: hx(p["nb"]), name: "我的 iPhone")
    // 共享一个会话的：宿主在里面多写两项，share（给看哪个会话、看多少秒）和一把只用这一次的公钥 x
    let want = p["share"] as? [String: Any] ?? [:]
    let lent = pairOpen(k.keys, rid: rid, role: "a", p["msg_share"])
    check(lent?.fp == p["fp_a"] as? String && lent?.share?.sid == want["sid"] as? String && lent?.share?.ttl == jsonNumber(want["ttl"])
          && lent?.share?.x == hx(p["x_a"]) && opened != nil && opened?.share == nil,
          "共享一个会话的：读得出给看哪个会话、看多久、一次性的公钥；普通的配对没有这几项")
    let odd = p["share_odd"] as? [Any] ?? []
    check(odd.count == 10 && odd.allSatisfy { pairOpen(k.keys, rid: rid, role: "a", $0) == nil },
          "写着 share、样子又不对的：不猜它是配对还是共享，当解不开")
    // 这边放的那一份也带一把，两边算出同一把 P（kit::spec 拿它自己的私钥算一遍）；公钥不像样的不算
    let once = LinkKey()
    let link = once.secret(s.p, host: lent?.share?.x ?? [])
    let bad: [Bytes] = [[], Bytes(repeating: 1, count: 31), Bytes(repeating: 0, count: 32)]
    check(link != nil && link?.p != s.p && link?.pid != s.pid && LinkKey().pub != once.pub && bad.allSatisfy { once.secret(s.p, host: $0) == nil },
          "共享的链接：密钥里掺着一次性的 X25519，不像样的公钥不算")
    let mine = pairMsg(k.keys, rid: rid, role: "b", fp: p["fp_b"] as? String ?? "", nonce: hx(p["nb"]), name: "我的 iPhone", x: once.pub)
    out["link"] = ["msg": mine, "p": link?.p.hex ?? "", "pid": link?.pid ?? ""] as [String: Any]
}

// 会话的说明
if let d = v["dir"] as? [String: Any] {
    let keys = dirKeys(hx(d["p"]))
    let pid = d["pid"] as? String ?? "", sid = d["sid"] as? String ?? ""
    let info = dirOpen(keys, pid: pid, sid: sid, d["blob"])
    let w = d["want"] as? [String: Any] ?? [:]
    check(info?.machine == w["machine"] as? String && info?.tool == w["tool"] as? String && info?.name == w["name"] as? String
          && info?.cwd == w["cwd"] as? String && info?.since == jsonNumber(w["since"]) && info?.viewOnly == (w["view"] as? Bool),
          "会话的说明：\(String(describing: info))")
    check(dirOpen(keys, pid: pid, sid: String(sid.reversed()), d["blob"]) == nil, "会话编号不对解不开")
    check(dirOpen(keys, pid: pid, sid: sid, d["forged"]) == nil, "别的密钥封的不认")
    let control = dirOpen(keys, pid: pid, sid: sid, d["control"])
    check(control?.viewOnly == false && control?.since == 0, "没写 access 是能操作；since 不是数是 0")
    check(info?.topic == w["topic"] as? String && control?.topic == "",
          "会话的内容简介：换行、几个空白并成一个空格，看不见的字符去掉，最多 80 个字；没有是空的：\(String(describing: info?.topic))")
    check(dirOpen(keys, pid: pid, sid: sid, d["ends"])?.canEnd == true && info?.canEnd == false && control?.canEnd == false,
          "说明里 end 是 true（能操作的配对：远程启动的、终端里起的会话都算）才结束得了")
    check(["ends_view", "ends_odd", "ends_one"].allSatisfy { dirOpen(keys, pid: pid, sid: sid, d[$0])?.canEnd == false },
          "只让看的、end 不是 true 的：结束不了")
    check(info?.alias == w["alias"] as? String && control?.alias == "",
          "会话的别名：和内容简介一样清理，最多 40 个字；没有是空的：\(String(describing: info?.alias))")
    let tools = dirOpen(keys, pid: pid, sid: sid, d["tools"]), odd = dirOpen(keys, pid: pid, sid: sid, d["tools_odd"])
    check(tools?.canRename == true && tools?.canImage == true && info?.canRename == false && info?.canImage == false
          && control?.canRename == false && control?.canImage == false && odd?.canRename == false && odd?.canImage == false,
          "说明里 rename、image 是 true（能操作的配对）才改得了名、贴得了图片；只让看的写了也不算，不是 true 的不算")
    // 会话共享（Share.swift）：共享得了、现在共享着几个（只给能操作的配对）；别人只共享给这台手机看的，说明里只留那几样
    let lend = dirOpen(keys, pid: pid, sid: sid, d["share"]), lendView = dirOpen(keys, pid: pid, sid: sid, d["share_view"])
    let lendOdd = dirOpen(keys, pid: pid, sid: sid, d["share_odd"])
    check(lend?.canShare == true && lend?.shared == 3 && lendView?.canShare == false && lendView?.shared == 0 && lendOdd?.canShare == false
          && lendOdd?.shared == 0 && control?.canShare == false && control?.shared == 0,
          "说明里 share 是 true（能操作的配对）才共享得了，shared 是现在共享着几个；只让看的写了也不算，不是 true 的、负数不算")
    check(lend?.canEnd == true && lend?.lan.count == 1 && lend?.watched == SessionInfo(machine: "box", tool: "claude", name: "", cwd: "",
                                                                                     since: 1763800000.5, viewOnly: true, alias: "部署"),
          "别人只共享给这台手机看的：只留程序、机器、别名、什么时候起的，总是只看：\(String(describing: lend?.watched))")
    let lanWant = w["lan"] as? [String] ?? []
    check(lanWant.count == 4 && dirOpen(keys, pid: pid, sid: sid, d["lan"])?.lan == lanWant && info?.lan == [],
          "宿主在局域网里的地址：IPv4 的 IP:端口，样子不对的、端口是 0 的不要，最多 4 个（和辅助程序 far.rs 的 lan_of 一样）；没有是空的")
    // 多账号协作（说明里的 swarm、turn；和辅助程序 local.rs 的 SwarmTag::from_dict、Turn::from_dict 一样）
    let swarmCases = d["swarm"] as? [[String: Any]] ?? []
    let swarmWrong = swarmCases.filter { c in
        let got = dirOpen(keys, pid: pid, sid: sid, c["blob"])
        let w = c["want"] as? [String: Any] ?? [:]
        let ws = (w["swarm"] as? [String: Any]).flatMap {
            SwarmTag(id: $0["id"] as? String ?? "", worker: jsonBool($0["worker"]) == true, name: $0["name"] as? String ?? "",
                     board: jsonInt($0["board"]) ?? 0)
        }
        let wt = (w["turn"] as? [String: Any]).flatMap { t in
            (t["state"] as? String).flatMap(SwarmTurn.State.init(rawValue:)).map {
                SwarmTurn(state: $0, at: jsonNumber(t["at"]) ?? 0, limit: jsonBool(t["limit"]) == true, code: jsonInt(t["code"]))
            }
        }
        return got == nil || got?.swarm != ws || got?.turn != wt
    }
    check(swarmCases.count > 10 && swarmWrong.isEmpty && info?.swarm == nil && info?.turn == nil,
          "多账号协作（说明里的 swarm、turn）：领队、队员和名字、这一轮怎么样了；编号、名字、role、状态样子不对的当没有，at、limit、code 不对的当没写：\(swarmWrong.count) 个不对")
}

// 局域网直连（Lan.swift，和辅助程序 lan.rs 的 near 一样）：说明里的地址的样子、和这台手机的网卡在不在同一个网段
check(Lan.parse("192.0.2.20:52011").map { [$0.ip, UInt32($0.port)] } == [0xC000_0214, 52011], "地址和端口")
check(["192.0.2.20", "192.0.2.20:0", "192.0.2.20:65536", "192.0.02.20:5", "192.0.2:5", "a.b.c.d:5", "192.0.2.20:+5", " 192.0.2.20:5",
       "192.0.2.256:5", ":5", "[::1]:3"].allSatisfy { Lan.parse($0) == nil },
      "样子不对的地址不认")
let mine = [Lan.Iface(name: "en0", addr: 0xC000_0205, mask: 0xFFFF_FF00), Lan.Iface(name: "lo0", addr: 0x7F00_0001, mask: 0xFF00_0000),
            Lan.Iface(name: "en1", addr: 0xC633_6407, mask: 0)]
check(Lan.near(0xC000_0214, mine) && Lan.near(0x7F00_0001, mine) && !Lan.near(0xC000_0314, mine) && !Lan.near(0xC633_6409, mine),
      "同一个网段：照网卡的掩码比；掩码是 0 的网卡不算")
check(Lan.candidates(["198.51.100.9:9", "192.0.2.20:52011", "bad", "127.0.0.1:7"], mine: mine).map { "\($0.host):\($0.port)" }
      == ["192.0.2.20:52011", "127.0.0.1:7"], "先试哪几个：同一个网段里的，照说明里的先后")
let here = Lan.ifaces()
check(here.contains { $0.name.hasPrefix("lo") && $0.addr == 0x7F00_0001 && $0.mask == 0xFF00_0000 }, "这台机器的网卡里有本机的 127.0.0.1/8：\(here)")
check(here.allSatisfy { ["en", "bridge", "lo"].contains(where: $0.name.hasPrefix) }, "VPN、蜂窝这些网卡不算：\(here)")

// 改名、贴图片的帧（和辅助程序 local.rs 的 RENAME、RENAMED、IMAGE、PASTED 一样）；RENAMED 的内容照别名清理；贴图片这一头先看格式、大小
check(Frame.rename == 0x0c && Frame.renamed == 0x1d && Frame.image == 0x0d && Frame.pasted == 0x1c, "改名、贴图片的帧的类型")
check(Frame.imageMax == 10 << 20 && Frame.imageChunk == 256 << 10 && ImagePaste.max == Frame.imageMax, "一张图片最大 10 MB，一帧最多 256 KB")
check(RenameResult.parse(Bytes(utf8: " 修\t登录\u{7} ")) == .done(alias: "修 登录") && RenameResult.parse([]) == .done(alias: ""),
      "RENAMED：现在的别名（清理过），空的是去掉了")
check(Frame.topic == 0x1b && SessionInfo.topicText(Bytes(utf8: " 修\n登录\u{202e}\t超时\u{7} ")) == "修 登录 超时"
      && SessionInfo.topicText(Bytes(utf8: String(repeating: "长", count: 100))).count == SessionInfo.topicMax && SessionInfo.topicText([]) == "",
      "TOPIC：会话现在的内容简介（照说明里的 topic 清理、最多 80 个字），空的是没有")
check(ImagePaste.format([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0]) == "png" && ImagePaste.format([0xff, 0xd8, 0xff, 0xe0]) == "jpg"
      && ImagePaste.format(Bytes(utf8: "GIF89a…")) == "gif" && ImagePaste.format(Bytes(utf8: "RIFF\0\0\0\0WEBPVP8 ")) == "webp"
      && ImagePaste.format(Bytes(utf8: "just text")) == nil && ImagePaste.format(Bytes(utf8: "RIFF\0\0\0\0WAVE")) == nil,
      "图片的格式照开头的几个字节认（和辅助程序的 image_kind 一样）")
check(ImagePaste.check(Bytes(utf8: "GIF87a")) == nil && ImagePaste.check(Bytes(utf8: "text")) == .kind
      && ImagePaste.check([0xff, 0xd8, 0xff] + Bytes(repeating: 0, count: Frame.imageMax)) == .big, "送之前先看：不是图片、太大的不送")
check((0...5).map { ImagePaste.reply(UInt8($0)) } == [.pasted, .big, .kind, .tool, .save, .save], "PASTED 的那个字节")

// 并行评审等着定交不交的意见（和辅助程序 local.rs 的 REVIEW、REVIEW_SET、REVIEWED、Review::from_dict 一样）
check(Frame.review == 0x22 && Frame.reviewSet == 0x10 && Frame.reviewed == 0x23 && Review.itemsMax == 4 && Review.textMax == 100,
      "并行评审的帧的类型，最多几条、每条最多几个字")
let rj = { (s: String) in Review.parse(Bytes(utf8: s)) }
let r1 = rj(#"{"to":"ChatGPT","n":2,"items":[{"id":3,"text":" 改了\n登录\u0007 的\t超时 "},{"id":5,"text":"第二条"}]}"#)
check(r1 == Review(to: "ChatGPT", n: 2, items: [.init(id: 3, text: "改了 登录 的 超时"), .init(id: 5, text: "第二条")]) && r1?.ids == [3, 5],
      "REVIEW：交给谁、一共几条、前几条（每条一行：换行、几个空白并成一个空格，看不见的字符去掉）：\(String(describing: r1))")
check(rj(#"{"to":"Gemini","n":1,"items":[{"id":-1,"text":"负的"},{"text":"没有编号"},{"id":"4","text":"编号是字"},{"id":2.5,"text":"不是整数"},{"id":6,"text":"第五项"}]}"#)
        == Review(to: "Gemini", n: 1, items: [])
      && rj(#"{"to":"Gemini","n":3,"items":[{"id":7},"x",{"id":8,"text":5},{"id":9,"text":"留下"}]}"#)?.items == [.init(id: 9, text: "留下")],
      "REVIEW：编号是负的、不是整数的、没有编号的，没有字的、不是对象的那一条不要；只看前 4 项")
check(rj(#"{"to":"ChatGPT","n":1,"items":[{"id":1,"text":"a"},{"id":2,"text":"b"}]}"#)?.n == 2 && rj(#"{"to":"ChatGPT","n":5000}"#)?.n == 999
      && rj(#"{"to":"ChatGPT","items":[{"id":1,"text":"a"}]}"#)?.n == 1 && rj(#"{"to":"ChatGPT","n":-4,"items":[{"id":1,"text":"a"}]}"#)?.n == 1
      && rj(#"{"to":"ChatGPT","n":"3"}"#) == nil,
      "REVIEW：一共几条不比给的少、最多 999；不是整数的当 0")
check(rj(#"{"to":"ChatGPT","n":0,"items":[]}"#) == nil && rj(#"{"to":" \t ","n":3}"#) == nil && rj(#"{"n":3,"items":[{"id":1,"text":"a"}]}"#) == nil
      && rj(#"{"to":5,"n":3}"#) == nil && Review.parse([]) == nil && rj("[1]") == nil && rj("x") == nil && rj("null") == nil,
      "REVIEW：空的、交给谁是空的或者不是字、一条都没有的、不是对象的是没有等着的")
let rlong = rj("{\"to\":\"ChatGPT ChatGPT ChatGPT\",\"n\":1,\"items\":[{\"id\":1,\"text\":\"\(String(repeating: "长", count: 150))\"}]}")
check(rlong?.to == "ChatGPT ChatGPT" && rlong?.items.first?.text.unicodeScalars.count == Review.textMax
      && Review(to: "ChatGPT", n: 0, items: [.init(id: 1, text: "a"), .init(id: -2, text: "b")])?.items == [.init(id: 1, text: "a")],
      "REVIEW：交给谁最多 16 个字、每条最多 100 个字：\(String(describing: rlong?.to))")
let rby = rj(#"{"to":"Claude","n":0,"items":[],"by":" Gemini\n"}"#)
check(rby == Review(to: "Claude", n: 0, items: [], by: "Gemini") && rby?.pending == false && rby?.by == "Gemini"
      && rj(#"{"to":"ChatGPT","n":2}"#)?.by == nil && rj(#"{"to":"ChatGPT","n":2}"#)?.pending == true
      && rj(#"{"to":"ChatGPT","n":0,"by":" "}"#) == nil && rj(#"{"to":"ChatGPT","n":0,"by":5}"#) == nil && rj(#"{"n":0,"by":"Gemini"}"#) == nil,
      "REVIEW：开着评审、没有等着定的（n 是 0）说谁在评（by，一行）；旧版的宿主不说 by；by 是空的、不是字的当没说：\(String(describing: rby))")
check((0...3).map { ReviewDecision.reply(UInt8($0)) } == [.ok, .stale, .off, .off] && ReviewDecision.wait == 15, "REVIEWED 的那个字节；最多等 15 秒")
check(String(decoding: ReviewDecision.payload(send: true, ids: [3, 4, 3, -1]), as: UTF8.self) == #"{"send":true,"ids":[3,4]}"#
      && String(decoding: ReviewDecision.payload(send: false, ids: []), as: UTF8.self) == #"{"send":false,"ids":[]}"#,
      "REVIEW_SET：交不交、定的是哪几条（负的、重复的不要；空的是现在等着的全部）")
check(String(decoding: ReviewDecision.anew, as: UTF8.self) == #"{"anew":true}"#, "REVIEW_SET：评审从头开始只说 anew（不带 send）")
// 会话的说明里的 review（far.rs 的 dir_doc：只给能操作的配对）
let dirReview: [String: Any] = ["v": 1, "machine": "m", "tool": "codex", "name": "个人", "cwd": "~/notes", "since": 1,
                                "review": ["to": "ChatGPT", "n": 2, "items": [["id": 3, "text": "改登录"]]]]
check(dirInfo(dirReview)?.review == Review(to: "ChatGPT", n: 2, items: [.init(id: 3, text: "改登录")])
      && dirInfo(dirReview.merging(["access": "view"]) { $1 })?.review == nil
      && dirInfo(dirReview.merging(["review": ["to": "ChatGPT", "n": 0]]) { $1 })?.review == nil
      && dirInfo(dirReview.merging(["review": ["to": "Claude", "n": 0, "by": "ChatGPT"]]) { $1 })?.review == Review(to: "Claude", n: 0, items: [], by: "ChatGPT")
      && dirInfo(dirReview.merging(["review": "x"]) { $1 })?.review == nil && dirInfo(["v": 1])?.review == nil
      && dirInfo(dirReview.merging(["v": 2]) { $1 }) == nil
      && SessionInfo(machine: "m", tool: "codex", name: "n", cwd: "~", since: 0, viewOnly: true, review: Review(to: "ChatGPT", n: 1, items: [])).review == nil,
      "会话的说明里等着定的意见、谁在评：只让看的写了也不算，没有等着的又没说谁在评的、样子不对的当没有")

// 握手和记录：kit::spec 扮演宿主
if let c = v["chan"] as? [String: Any], let ch = Channel(p: hx(c["p"]), pid: c["pid"] as? String ?? "", sid: c["sid"] as? String ?? "",
                                                           fpH: c["fph"] as? String ?? "", fpV: c["fpv"] as? String ?? "") {
    check(ch.hello(nv: hx(c["nv"])) == hx(c["hello"]), "hello")
    var bad = hx(c["reply"])
    bad[40] ^= 1
    let probe = Channel(p: hx(c["p"]), pid: c["pid"] as? String ?? "", sid: c["sid"] as? String ?? "", fpH: c["fph"] as? String ?? "",
                        fpV: c["fpv"] as? String ?? "")!
    _ = probe.hello(nv: hx(c["nv"]))
    check(probe.confirm(bad) == nil, "宿主的证明不对：不回确认")
    check(ch.confirm(hx(c["reply"])) == hx(c["confirm"]), "确认")
    var buf = Bytes()
    for r in c["records"] as? [String] ?? [] {
        buf += hx(r)
    }
    var at = 0
    var got = [Int]()
    var allOK = true
    do {
        while let rec = try ch.open(buf[at...]) {
            at += rec.used
            got.append(rec.data.count)
            allOK = allOK && rec.data == (0..<rec.data.count).map { UInt8(truncatingIfNeeded: $0 * 7) }
        }
    } catch {
        allOK = false
    }
    let lens = (c["lens"] as? [Int]) ?? []
    check(got == lens && allOK && at == buf.count, "收宿主的记录 \(got)")
    // 一半的一条：还不够
    let short = Bytes(hx(c["tail"]).prefix(20))
    check(opened(ch, short) == "short", "不够一条")
    var tampered = hx(c["tail"])
    tampered[12] ^= 1
    check(opened(ch, tampered) == "throws", "改过的记录：断开")
    let first = hx((c["records"] as? [String])?.first)
    check(opened(ch, first) == "throws", "重放的（序号不对）：断开")
    check(opened(ch, hx(c["tail"])) == "09", "接着的那一条照收")
    out["records"] = lens.map { n in (try? ch.seal((0..<n).map { UInt8(truncatingIfNeeded: $0 * 7) }))?.hex ?? "" }
    check((try? ch.seal(Bytes(repeating: 0, count: 16385))) == nil, "超长的不封")
}

// 接上了、送得出去是同一下：连接说接上了，过一会儿才交回来（局域网直连总是这样，机器忙时隔得更久），这中间敲的键、贴的图、结束会话照样送
if let c = v["chan"] as? [String: Any], let server = ServerRef(url: "https://example.com", pins: []),
   let ch = Channel(p: hx(c["p"]), pid: c["pid"] as? String ?? "", sid: c["sid"] as? String ?? "", fpH: c["fph"] as? String ?? "",
                    fpV: c["fpv"] as? String ?? "") {
    let back = DispatchSemaphore(value: 0)   // 下面试完了才交回来
    let att = Attachment(peer: Peer(pid: "", fp: "", name: "", at: 0, server: server, team: nil), sid: "", cols: 80, rows: 24,
                         readOnly: false) { cols, rows, events in
        let l = Link(host: "127.0.0.1", port: 9, route: .direct, channel: ch, cols: cols, rows: rows, readOnly: false,
                     queue: DispatchQueue(label: "kit-tests.link"), events: events)
        events.open(l)
        await withCheckedContinuation { go in DispatchQueue.global().async { back.wait(); go.resume() } }
        return l
    }
    att.start()
    let until = monotonic() + 10
    while att.state != .open, monotonic() < until { usleep(500) }
    check(att.state == .open && att.direct && att.input([13]) && att.pasteImage(Bytes(utf8: "GIF87a")) == nil && att.end(),
          "说接上了，这时敲的键、贴的图、结束会话就送得出去")
    back.signal()
    att.detach()
    check(att.state == .closed("detached") && !att.input([13]) && !att.end(), "断开了：不送")
}

// 开场白
if let r = v["relay"] as? [String: Any] {
    let l = relayLine(tid: r["tid"] as? String ?? "", tkey: hx(r["tkey"]), cn: r["cn"] as? String)
    check(l.line == r["line"] as? String && l.expect + "\n" == r["expect"] as? String, "开场白")
}

// 帧
check(Frame.make(Frame.hello, [1, 0] + Frame.size(80, 24)) == [1, 0, 0, 0, 6, 1, 0, 0, 80, 0, 24], "HELLO 帧")
check(Frame.validSize(2, 1000) && !Frame.validSize(1, 24) && !Frame.validSize(80, 1001), "窗口大小的范围")
check(Frame.sized == 8 && Frame.past == 0x1f, "回放分段：HELLO 的标志 8、PAST 帧 0x1f（local.rs 的 FLAG_SIZED、PAST）")
let part = Frame.pastPart([0, 160, 0, 48] + Bytes("ab".utf8))
check(part?.size?.cols == 160 && part?.size?.rows == 48 && part?.bytes == Bytes("ab".utf8), "回放的一段：大小和输出")
check(Frame.pastPart([0, 1, 0, 24, 7])?.size == nil && Frame.pastPart([0, 1, 0, 24, 7])?.bytes == [7] && Frame.pastPart([0, 80, 0]) == nil,
      "回放的一段：大小不在范围里的照旧画，不到 4 个字节的不认")

// 证书的公钥指纹（和 openssl 算的一样）
for s in v["spki"] as? [[String: Any]] ?? [] {
    check(pinOf(certificate: hx(s["der"])) == s["pin"] as? String, "公钥指纹 \(s["what"] ?? "")")
}
check(pinOf(certificate: [0x30, 0x03, 0x02, 0x01, 0x01]) == nil, "不是证书")

// 二维码里的链接
for l in v["links"] as? [[String: Any]] ?? [] {
    let inv = PairInvite(l["link"] as? String ?? "")
    check(inv?.server.url == l["url"] as? String && inv?.server.pins == l["pins"] as? [String] && inv.map { codeText($0.code) } == l["code"] as? String
          && inv?.machine == l["name"] as? String && inv?.team == l["team"] as? String && inv?.entries == (l["entries"] as? [String] ?? [])
          && inv?.share == l["share"] as? Bool,
          "链接 \(l["link"] ?? "")")
}
for bad in v["bad_links"] as? [String] ?? [] {
    check(PairInvite(bad) == nil, "不认的链接 \(bad)")
}

// 文字的清理
check(clean("a\u{1b}[31mb\u{202e}c\u{7f}", 48) == "a[31mbc", "去掉控制字符")
check(clean("  一二三四五  ", 5) == "一二三", "先按码位限长、再去掉两头的空白（和 core.js 的 clean 一样）")
check(clean(42, 10) == "", "不是字符串")

// 会话推来的通知（NOTIFY 帧里的 JSON）：和辅助程序的 Note::parse 一样（attach.rs 的 notes_become_terminal_notifications 用的同一条）
let note = Note.parse(Bytes(utf8: #"{"title": "a\u001b]52;c;x\u0007b", "subtitle": "\u202eevil", "body": "line1\nline2"}"#))
check(note == Note(title: "a]52;c;xb", subtitle: "evil", body: "line1line2"), "通知：控制字符、双向控制字符去掉")
check(Note.parse(Bytes(utf8: #"{"title": " ", "subtitle": "只有副标题", "body": 3}"#)) == nil, "通知：没有标题也没有正文的不算")
check(Note.parse(Bytes(utf8: "做完了")) == nil && Note.parse(Bytes(utf8: #"["做完了"]"#)) == nil, "通知：不是 JSON 对象")
check(Note.parse(Bytes(utf8: #"{"body": "\#(String(repeating: "字", count: 300))"}"#))?.body.count == 240, "通知：正文最多 240 个字")
check(Note.parse(Bytes(utf8: #"{"title": "做完了", "id": "0123456789abcdef"}"#))?.id == "0123456789abcdef", "通知：带着编号")
check(Note.parse(Bytes(utf8: #"{"title": "做完了", "id": "0123456789ABCDEF"}"#))?.id == "", "通知：编号不是那个样子的当没有")
var budget = NoteBudget(now: 100)
check((0..<6).map { _ in budget.take(now: 100) } == [true, true, true, true, true, false], "通知的限流：一下子最多 5 条")
check(budget.take(now: 103) && !budget.take(now: 103), "通知的限流：之后每 3 秒一条")

// 推送的通知：kit::spec 封的（和辅助程序的 note_seal 一样），这边拿通知密钥解（像通知扩展那样每一把都试）
if let nt = v["note"] as? [String: Any] {
    let p = hx(nt["p"]), pid = nt["pid"] as? String ?? ""
    let key = NoteKey(pid: pid, p: p, name: "box\u{202e}")
    check(key.raw == hx(nt["key"]), "通知密钥：HMAC(P, cca-remote/v1/note)")
    let stranger = NoteKey(pid: nt["other_pid"] as? String ?? "", p: hx(nt["other_p"]), name: "别的")
    let w = nt["want"] as? [String: Any] ?? [:]
    let n = openPushed(["aps": ["mutable-content": 1], "n": nt["blob"] ?? NSNull()], keys: [stranger, key])
    check(n?.pid == pid && n?.machine == "box\u{202e}" && n?.id == w["id"] as? String && n?.sid == w["sid"] as? String
          && n?.at == jsonNumber(w["at"]) && n?.title == w["title"] as? String && n?.subtitle == w["subtitle"] as? String
          && n?.body == w["body"] as? String, "解开推送的通知：\(String(describing: n))")
    let card = n.flatMap { NoteCard($0) }
    check(card == NoteCard(title: w["title"] as? String ?? "", body: w["body"] as? String ?? "", machine: "box", what: w["subtitle"] as? String ?? "")
          && card?.subtitle == "来自「box」 · \(w["subtitle"] as? String ?? "")", "弹出来的字：\(String(describing: card))")
    check(openPushed(["n": nt["blob"] ?? NSNull()], keys: [stranger]) == nil, "别的配对的密钥解不开")
    check(openPushed(["n": nt["blob"] ?? NSNull()], keys: [NoteKey(pid: nt["other_pid"] as? String ?? "", raw: key.raw, name: "")]) == nil,
          "配对编号不对解不开")
    for bad in ["forged", "no_id", "bad_id", "bad_sid", "empty", "v2", "dir"] {
        check(openPushed(["n": nt[bad] ?? NSNull()], keys: [key]) == nil, "不认：\(bad)")
    }
    check(openPushed(["aps": [:] as [String: Any]], keys: [key]) == nil && openPushed(["n": "x"], keys: [key]) == nil, "推送里没有封好的那一份")
}
check(NoteCard(title: "", body: "", machine: "m", what: "w") == nil, "弹出来的字：标题、正文都是空的不弹")
check(NoteCard(title: "", body: "改好了", machine: "", what: "")?.title == "远程会话"
      && NoteCard(title: "", body: "改好了", machine: "", what: "")?.subtitle == "来自「另一台机器」", "弹出来的字：没写标题、不知道哪台机器")
check(NoteCard(title: "Claude Code 做完了", body: "", machine: "", what: "")?.sound == .done
      && NoteCard(title: "Codex 在等你", body: "改好了", machine: "", what: "")?.sound == .ask
      && NoteCard(title: "", body: "改好了", machine: "", what: "")?.sound == .ask
      && NoteCard(title: "做完了", body: "", machine: "", what: "", sound: .ask)?.sound == .ask && NoteSound.done.file == "done.caf",
      "提示音：标题以「做完了」结尾的响 done，别的响 ask")
check(plainLine("a\u{1b}b\u{2028}c\u{202e}d  ", max: 4) == "ab c", "plainLine：控制字符、看不见的排版字符去掉，截短")

// 账号的状态：kit::spec 封的（和辅助程序的 status_seal 一样），这边解开、读成模型；额度用完的规则和辅助程序 status.rs 的 exhausted 一样
if let st = v["status"] as? [String: Any] {
    let p = hx(st["p"]), pid = st["pid"] as? String ?? "", now = jsonNumber(st["now"]) ?? 0
    let w = st["want"] as? [String: Any] ?? [:]
    check(hmac(p, Bytes(utf8: "cca-remote/v1/status")) == hx(st["key"]), "账号的状态的密钥：HMAC(P, cca-remote/v1/status)")
    let s = statusOpen(statusKeys(p), pid: pid, st["blob"], age: 12, received: now)
    check(s?.machine == w["machine"] as? String && s?.more == jsonInt(w["more"]) && s?.at == jsonNumber(w["at"]) && s?.off == false
          && s?.age == 12 && s?.putAt == now - 12, "账号的状态：\(String(describing: s?.machine)) \(String(describing: s?.more))")
    check(s?.accounts.map(\.name) == w["names"] as? [String], "账号（编号不对的不要）：\(s?.accounts.map(\.name) ?? [])")
    let used = w["exhausted"] as? [String: Any] ?? [:]
    for a in s?.accounts ?? [] {
        let got = a.exhausted(now: now)
        let want = used[a.id] as? [[Any]] ?? []
        check(got.count == want.count && zip(got, want).allSatisfy { $0.slot.rawValue == $1[0] as? String && $0.resetsEpoch == jsonNumber($1[1]) },
              "额度用完：\(a.name) \(got)")
    }
    check(s?.accounts.filter { $0.nearLimit(now: now) }.map(\.name) == w["near"] as? [String], "快用完了（数据旧的不算）")
    if let a = s?.accounts.first, let f = w["first"] as? [String: Any] {
        check(a.aid == f["aid"] as? String && a.color == f["color"] as? String && a.badge == f["badge"] as? String && a.plan == f["plan"] as? String
              && a.tier == f["tier"] as? String && a.busy && a.kind == "oauth" && a.tool == "claude", "第一个账号：\(a)")
        check(a.usage?.fiveHour == UsageWindow(utilization: 100, resetsEpoch: jsonNumber(f["five_resets"]), reset: false)
              && a.usage?.sevenDay?.utilization == 41 && a.usage?.modelScoped.first?.name == "Fable"
              && a.usage?.modelScoped.first?.allowancePercentOfWeekly == 50 && a.usage?.source == "live",
              "第一个账号的用量：\(String(describing: a.usage))")
        check(a.weeks?.weeks.count == 2 && a.weeks?.weeks.last?.current == true && a.weeks?.weeks.first?.usedPercent == 63
              && a.weeks?.summary.averagePercent == 63 && a.weeks?.summary.weeks == 1, "每周用量按时间排好：\(String(describing: a.weeks))")
    }
    let gem = s?.accounts.first { $0.tool == "agy" }
    check(gem?.usage?.quotaGroups.map(\.displayName) == w["groups"] as? [String] && gem?.usage?.hasQuota == true
          && gem?.usage?.quotaMost(.fiveHour, now: now)?.group == "Gemini 模型", "Antigravity 的几组：\(gem?.usage?.quotaGroups.map(\.displayName) ?? [])")
    check(gem?.weeksGroups?.map(\.displayName) == w["group_weeks"] as? [String] && gem?.weeksGroups?.map(\.id) == ["gemini-weekly", "3p-weekly"]
          && gem?.weeksGroups?.first?.weeks.weeks.first?.usedPercent == 52 && gem?.weeksGroups?.first?.weeks.weeks.first?.current == true
          && gem?.weeksGroups?.last?.weeks.weeks.isEmpty == true && s?.accounts.first?.weeksGroups == nil,
          "Antigravity 每组的每周用量（没有 id 的不要，别的工具没有）：\(String(describing: gem?.weeksGroups))")
    // 在用什么、折合金额（status.rs 的 row_of、cost_of）：按周、按天的起止照最后一项结束的时间和各项的小时数首尾相接推出来
    let wc = w["cost"] as? [String: Any] ?? [:]
    let we = jsonNumber(wc["week_end"]) ?? 0, de = jsonNumber(wc["day_end"]) ?? 0
    let first = s?.accounts.first
    check(first?.appOpen == true && first?.cliSessions == 2 && first?.cliSince == jsonNumber(wc["cli_since"]), "在用什么：\(String(describing: first))")
    check(first?.usdCents == 342 && first?.usdSessions == 1 && s?.costLine == true,
          "本次金额（分）、两个会话里一个记下了，状态栏金额的开关：\(String(describing: first?.usdCents)) \(String(describing: s?.costLine))")
    // 触发 SafeGuard 的次数（Safeguard.swift；status.rs 的 guard_of、host_of 的 safeguard）
    let sg = first?.safeguard, hg = s?.safeguard, past = s?.accounts.first { $0.name == "carol" }?.safeguard
    check(sg?.counts == SafeguardCounts(today: 2, week: 3, month: 5, total: 12) && sg?.lastEpoch == now - 300 && sg?.minutes == 30 && sg?.nextMinutes == 60
          && sg?.kinds == [.init(code: "cyber", text: "网络安全", count: 9), .init(code: "zz_new", text: "zz_new", count: 2), .init(code: "", text: "没写类别", count: 1)]
          && sg?.pausedUntil(now: now) == now + 1500 && sg?.pausedUntil(now: now + 1500) == nil
          && past?.counts == SafeguardCounts(total: 4) && past?.kinds == [] && past?.lastEpoch == nil && past?.pausedUntil(now: now) == nil
          && s?.accounts.first { $0.name == "bob" }?.safeguard == nil && s?.accounts.first { $0.name == "dave" }?.safeguard == nil,
          "触发 SafeGuard 的次数（一共 0 次、没给的没有；负数照 0；不认得的类别没有说法时用编号，不是一类几次的不要；建议停的时候过了就没有）：\(String(describing: sg))")
    check(hg?.on == true && hg?.warn == false && hg?.sinceEpoch == now - 2592000 && hg?.unattributed == 2
          && hg?.counts(sg!.counts, now: now) == sg?.counts && hg?.counts(sg!.counts, now: now + 3600) == SafeguardCounts(week: 3, month: 5, total: 12)
          && hg?.counts(sg!.counts, now: now + 172800) == SafeguardCounts(month: 5, total: 12)
          && HostSafeguard(json: ["warn": true]) == nil && HostSafeguard(json: "x") == nil && HostSafeguard(json: nil) == nil
          && HostSafeguard(json: ["on": false])?.warn == false && HostSafeguard(json: ["on": false])?.sinceEpoch == nil,
          "触发 SafeGuard 的次数：今天、这一周过了的是 0，没说这个月到什么时候的照原样；没说数着没有的、旧版的宿主没有：\(String(describing: hg))")
    // 实际模型（ActualModels.swift；status.rs 的 act_of、host_of 的 act）：Gemini 账号的那一份，和整机里无法识别账号的那一份
    let act = gem?.actualModels, rest = s?.actualModels
    check(act?.days == 30 && act?.requests == 1840 && act?.differs == 49 && act?.more == 2
          && act?.rows.map(\.verdict) == ["other", "variant", "zz_new", "same"] && act?.rows.map(\.shownVerdict) == ["other", "variant", "other", "same"]
          && act?.rows.first == ActualModels.Row(verdict: "other", asked: "Gemini Neon (High)", actual: "gemini-4-carbon", requests: 12,
                                                 firstEpoch: now - 7200, lastEpoch: now - 3600)
          && act?.rows[1].asked == "Gemini Carbon (High)" && act?.rows[1].requests == 37 && act?.rows[2].firstEpoch == nil && act?.rows[2].lastEpoch == now
          && act?.rows.last == ActualModels.Row(verdict: "same", actual: "gemini-4-neon", requests: 1790) && act?.showsSource == false
          && first?.actualModels == nil,
          "实际模型（结论码不像样的、没有实际模型的、重复的不要；认不出的结论照不一致说；一致的没有选的模型；别的账号没有）：\(String(describing: act))")
    check(rest?.requests == 3 && rest?.differs == 3 && rest?.days == 1 && rest?.more == 0 && rest?.rows.map(\.source) == ["app", "cli", "ide"]
          && rest?.showsSource == true && rest?.rows.map(\.id) == ["app|Gemini Carbon (High)|gemini-4-carbon-ultra-b", "cli||gemini-4-neon", "ide||gemini-4-neon"]
          && ActualModels(json: ["n": 5, "rows": [Any]()]) == nil && ActualModels(json: "x") == nil && ActualModels(json: nil) == nil
          && ActualModels(json: ["rows": [["same", "", "", "m", 4] as [Any]]]) == ActualModels(requests: 4, rows: [.init(verdict: "same", actual: "m", requests: 4)]),
          "无法识别账号的实际模型（不一致的不比一共的多；没写来源的算命令行；一行都认不出的、旧版的宿主没有；没写一共几次的照各行加起来）：\(String(describing: rest))")
    let rv = s?.costReview
    check(rv?.model == "codex-auto-review" && rv?.pricedAs == "gpt-6-astra" && rv?.defaultModel == "gpt-6-luna"
          && rv?.choices.map(\.id) == ["gpt-6.2-astra", "gpt-6-luna", "gpt-6-astra"] && rv?.choices.first?.name == "GPT-6.2 Astra"
          && rv?.choices[1].name == "gpt-6-luna" && rv.map { Texts0.nonEmpty($0.choices[2].name) } == "gpt-6-astra",
          "自动审查的等效模型（不像模型名的、重复的不要；没写名字的用模型名；现在按的那个不在能选的里面时补上）：\(String(describing: rv))")
    let ft = s?.fpThreshold
    check(ft?.defaultValue == 60 && ft?.choices == [30, 60, 70, 95] && ft?.tools == ["claude": 70] && ft?.percent("claude") == 70
          && ft?.percent("codex") == 60 && ft?.options(current: 72) == [30, 60, 70, 72, 95] && ft?.options(current: 60) == ft?.choices,
          "模型检测的阈值（不在 1～99 的、重复的、不是数的不要，四舍五入；不认得的工具、样子不对的照默认）：\(String(describing: ft))")
    check(HostFpThreshold(json: ["default": 0, "choices": "x"])?.defaultValue == 60 && HostFpThreshold(json: ["default": 0])?.choices == []
          && HostFpThreshold(json: "x") == nil && HostFpThreshold(json: nil) == nil,
          "模型检测的阈值：默认的不像样时照 60；不是对象的不认（旧版的宿主不给：菜单里没有这一项）")
    let sl = s?.sessionLimits
    check(sl?.shown == ["claude_max", "max", "gap", "acct"] && sl?.groups == [.init(who: .claude, keys: ["claude_max"]), .init(who: .others, keys: ["max", "gap", "acct"])]
          && sl?.items["claude_max"] == HostSessionLimits.Item(value: 3, defaultValue: 5, max: 99, choices: [0, 3, 5])
          && sl?.items["max"] == HostSessionLimits.Item(value: 5, defaultValue: 10, max: 99, choices: [0, 5, 10])
          && sl?.items["gap"] == HostSessionLimits.Item(value: 3, defaultValue: 3, max: 60, choices: [0, 3])
          && sl?.items["acct"] == HostSessionLimits.Item(value: 99, defaultValue: 3, max: 99, choices: [3], window: 60)
          && sl?.items["acct"]?.options(current: 7) == [3, 7] && sl?.items["max"]?.options(current: 5) == [0, 5, 10],
          "会话限制（认得的几项照先后，Claude 的一组在前；现在的、默认的不是整数的整项不要，超出范围的照范围收，不在范围里的、重复的、不是整数的选项不要，不认得的项不要）：\(String(describing: sl))")
    check(HostSessionLimits(json: "x") == nil && HostSessionLimits(json: [String: Any]()) == nil && HostSessionLimits(json: ["later": ["value": 1, "default": 1]]) == nil
          && HostSessionLimits(json: ["max": ["value": 5, "default": 10, "max": 5000]])?.items["max"]?.max == 999
          && HostSessionLimits(json: ["max": ["value": 5, "default": 10]])?.groups == [.init(who: .all, keys: ["max"])]
          && HostSessionLimits(json: ["claude_gap": ["value": 5, "default": 5]])?.groups == [.init(who: .claude, keys: ["claude_gap"])]
          && ["claude_burst", "burst"].map(HostSessionLimits.what) == ["burst", "burst"]
          && HostSessionLimits(json: ["gap": ["value": -2, "default": 3, "max": 60, "window": 0]])?.items["gap"] == HostSessionLimits.Item(value: 0, defaultValue: 3, max: 60, choices: []),
          "会话限制：不是对象的、一项都认不出的不认（旧版的宿主不给：菜单里没有这一项）；没有 claude_ 开头的（4.1.18 及以前的 cca）是一组；最大的不超过 999，负数照 0，窗口不是正数的不要")
    check(s?.reviewer == .account(tool: "codex", id: "0011223344556677") && s?.reviewer?.accountID == "0011223344556677",
          "并行评审请哪个账号：\(String(describing: s?.reviewer))")
    check(HostReviewer(json: ["on": false]) == .off && HostReviewer(json: ["on": true, "tool": "agy", "hidden": true]) == .hidden(tool: "agy")
          && HostReviewer(json: ["on": true, "tool": "codex", "gone": true]) == .gone(tool: "codex") && HostReviewer.off.accountID == nil
          && HostReviewer(json: ["on": true, "tool": "codex", "id": "x"]) == .hidden(tool: "codex")
          && HostReviewer(json: ["on": true, "tool": "claude", "id": "0011223344556677"]) == nil && HostReviewer(json: ["on": true]) == nil
          && HostReviewer(json: [String: Any]()) == nil && HostReviewer(json: "x") == nil && HostReviewer(json: nil) == nil,
          "并行评审：关着、看不到的账号、不在了的账号各说各的，编号不像样的当看不到；说不出是哪种工具的、不是对象的不认（旧版的宿主不给：菜单里没有这一项）")
    // 评审用的模型、思考强度、快速模式（reviewer 里的 choices）：发不了的名字、重复的、不是字符串的不要；旧版的宿主（没有 choices）、看不到的账号没有
    let knobs = s?.reviewerKnobs
    check(knobs == HostReviewerKnobs(now: ReviewerKnobs(model: "gpt-6.3-astra", effort: "high", fast: true),
                                     usual: ReviewerKnobs(model: "gpt-6.3-astra", effort: "xhigh", fast: true),
                                     models: ["gpt-6.3-astra", "gpt-6.2-sol"], efforts: ["low", "high", "xhigh"], hasFast: true),
          "评审用的模型：\(String(describing: knobs))")
    let reviewer = { (more: [String: Any]) in
        HostStatus(json: ["v": 1, "reviewer": ["on": true, "tool": "codex", "id": "0011223344556677"].merging(more) { $1 }], age: 0, received: now)?.reviewerKnobs
    }
    check(reviewer([:]) == nil && reviewer(["hidden": true, "id": "x", "choices": [String: Any]()]) == nil
          && reviewer(["model": "my-model", "choices": ["efforts": ["high"]]])
            == HostReviewerKnobs(now: ReviewerKnobs(model: "my-model"), usual: ReviewerKnobs(), models: ["my-model"], efforts: ["high"], hasFast: false)
          && reviewer(["model": NSNull(), "effort": NSNull(), "choices": ["models": [Any](), "efforts": ["high"]]])?.models == [],
          "评审用的模型：旧版的宿主、看不到的账号没有；现在用的不在能选的里面时也列上；第三方 API 账号没另外设过的是 nil（照账号自己的设置）")
    // 评过的会话（reviews_doc）
    let wantReviews = [
        HostReview(account: String(repeating: "a", count: 16), topic: "改登录", dir: "~/work/app", atEpoch: now - 60, by: [
            HostReviewTalk(tool: "codex", account: String(repeating: "b", count: 16), model: "gpt-6.3-astra", effort: "xhigh", fast: true, count: 9, found: 2,
                           rounds: [HostReviewRound(atEpoch: now - 900, result: .ok),
                                    HostReviewRound(atEpoch: now - 60, result: .found, confirmed: 2, suspects: 1)]),
            HostReviewTalk(tool: "agy", account: nil, name: "旧账号", count: 1, found: 1, rounds: [HostReviewRound(atEpoch: now - 3000, result: .failed)]),
        ], index: 0, resume: HostResume(id: String(repeating: "7", count: 16))),
        HostReview(account: nil, name: "以前的", topic: nil, dir: nil, atEpoch: now - 7000,
                   by: [HostReviewTalk(tool: "codex", account: nil, model: "m", effort: "high", count: 1, found: 0, rounds: [])], index: 1),
    ]
    check(s?.reviews == wantReviews && s?.reviewsLeftOut == false, "评过的会话：\(String(describing: s?.reviews))")
    let noReviews = { (x: Any) in HostStatus(json: ["v": 1, "reviews": x], age: 0, received: now) }
    check(noReviews(false)?.reviewsLeftOut == true && noReviews(false)?.reviews == [] && noReviews("x")?.reviews == [] && noReviews("x")?.reviewsLeftOut == false
          && HostStatus(json: ["v": 1], age: 0, received: now)?.reviews == [],
          "评过的会话：太长没放（false）的说一声；旧版的宿主不给、不是数组的是空的")
    let rl = s?.relays ?? []
    check(rl.map(\.id) == ["router", "local"] && rl.first?.use == "9e6c92" && rl.first?.current?.name == "SG-CF" && rl.first?.waiting == true
          && rl.first?.hops == [HostRelay.Hop(id: "2890d7", name: "HK-A"),
                                HostRelay.Hop(id: "9e6c92", name: "SG-CF", cf: true, ips: 5, at: now - 3600, tested: true)]
          && rl.first?.nodes == ["US-A", "US-B"] && rl.first?.count == 5 && rl.last?.use == HostRelay.direct && rl.last?.current == nil
          && rl.last?.hops == [HostRelay.Hop(id: "2890d7", name: "2890d7")] && rl.last?.nodes == [] && rl.last?.count == 0 && rl.last?.waiting == false
          && rl.first?.away == ["US-C", "US-D"] && rl.first?.awayCount == 4 && rl.first?.awayBy == "备用组" && rl.first?.allAway == false
          && rl.last?.away == ["US-E"] && rl.last?.awayCount == 1 && rl.last?.awayBy == nil && rl.last?.allAway == true,
          "代理中转（认不出是哪一边的、重复的一边不要；代号不像样的、重复的中转不要，没写名字的用代号，不走 Cloudflare 的没有优选 IP；用的不在里面时当网络直连；经别的 Team 的中转连的节点另列）：\(rl)")
    let lone = HostRelay(json: ["w": "router", "relays": [["id": "2890d7"]], "away_by": "备用组"])
    check(HostRelay(json: "x") == nil && HostRelay(json: ["w": "router", "relays": [Any]()]) == nil && HostRelay.list(json: nil).isEmpty
          && HostRelay.list(json: "x").isEmpty && lone?.away == [] && lone?.awayCount == 0 && lone?.awayBy == nil && lone?.allAway == false,
          "代理中转：不是对象的、一个中转都没有的不认（Team 没定中转、旧版的宿主不给：没有这一块）；没有经别的 Team 的节点时不说经谁的")
    if let c = first?.cost {
        check(c.weeks.map(\.cents) == [0, 1250, 4800, 483] && c.weeks.map(\.partial) == [true, true, false, false]
              && c.weeks.map(\.current) == [false, false, false, true] && c.weeks.last?.endEpoch == we && c.weeks[2].startEpoch == we - 288 * 3600
              && c.weeks[2].endEpoch == we - 168 * 3600 && c.weeks[0].startEpoch == we - 624 * 3600, "按周的几项（有一项是 120 小时）：\(c.weeks)")
        check(c.days.map(\.cents) == [120, 0, 377] && c.days.first?.startEpoch == de - 72 * 3600 && c.days.last?.current == true
              && !c.days.contains(where: \.partial), "按天的几项：\(c.days)")
        check(c.weeksTotal == 6533 && c.daysTotal == 497 && c.averageWeek == 4800 && c.averageDay == nil && c.averageWeeks == 1 && c.averageDays == 0
              && c.cacheHitWeeks == 0.973 && c.cacheHitDays == nil && c.current(days: false) == 483 && c.current(days: true) == 377,
              "合计、平均、缓存命中：\(c)")
        check(c.sync == "error" && c.missing == 2 && c.missingNames == ["mini", "air"], "同步的状态、没算进来的设备（名字清理过，空的不要）")
        check(c.weeks.map(\.requests) == [1, 2, 3, 4] && c.weeks.map(\.unpricedRequests) == [0, 0, 1, 0] && c.days.map(\.requests) == [0, 5, 6]
              && c.days.map(\.date) == ["2026-10-30", "2026-10-31", "2026-11-01"] && c.weeks.allSatisfy({ $0.date == nil }),
              "每一项的请求数（从后往前对齐）、按天的日期（照今天往前数）：\(c.days)")
        let big = CostTokens(input: 120334, output: 802112, cacheRead: 210334112, cacheWrite: 4011223)
        check(c.weeks.map(\.tokens) == [nil, CostTokens(input: 10, output: 20, cacheRead: 30, cacheWrite: 40), nil, big]
              && c.days.map(\.tokens) == [CostTokens(input: 5, output: 6, cacheRead: 7, cacheWrite: 8), nil, nil] && big.total == 215_267_781,
              "每一项的 token（从后往前对齐；不是四个数的不要）：\(c.weeks.map(\.tokens)) \(c.days.map(\.tokens))")
        check(CostTokens(json: [-3, 1.6, 2, 0]) == CostTokens(input: 0, output: 2, cacheRead: 2, cacheWrite: 0) && CostTokens(json: [1, 2, 3]) == nil
              && CostTokens(json: [1, 2, 3, "x"] as [Any]) == nil && CostTokens(json: [1e16, 0, 0, 0]) == nil, "四样 token：负的算 0、四舍五入，太大、不是数的不要")
        check(c.hitBaseWeeks == CostHitBase(read: 973, input: 1000) && c.hitBaseDays == nil && c.hitBase(days: false)?.ratio == 0.973
              && c.unpricedModels == ["codex-auto-review"] && c.unpricedRequests == 1, "token 的底数、没有公开价格的模型")
        let m0 = c.models?.first, m2 = c.models?.last
        check(c.models?.map(\.name) == ["claude-opus-5-5", nil, "claude-haiku-5-6"] && c.models?.map(\.pricedAs) == [nil, nil, "claude-haiku-5-5"]
              && m0?.weeks == CostModelRange(cents: 5000, requests: 30, cacheHit: 0.97, hitBase: CostHitBase(read: 97, input: 100),
                                             tokens: CostTokens(input: 20, output: 5, cacheRead: 80, cacheWrite: 1))
              && m0?.days == CostModelRange(cents: 400, requests: 4, cacheHit: 0.5, hitBase: CostHitBase(read: 1, input: 2),
                                            tokens: CostTokens(input: 1, output: 2, cacheRead: 3, cacheWrite: 4))
              && c.models?[1].weeks == CostModelRange(cents: 1533) && m2?.weeks.allUnpriced == true && m2?.days.isEmpty == true
              && m2?.weeks.tokens == nil,
              "按模型的（以前的 cca 给的三样也认）：\(String(describing: c.models))")
        check(c.devices.map(\.name) == ["studio-mac", "office-imac"] && c.devices.map(\.me) == [true, false] && c.devices.map(\.stale) == [false, true]
              && c.devices.first?.syncedEpoch == now - 60 && c.devices.last?.syncedEpoch == nil && c.devices.map(\.key) == ["0123456789abcdef", ""],
              "按设备的（少几项的不要，名字清理过，编号不对的不要）：\(c.devices)")
        let dd = c.devices.first?.detail
        check(dd?.weeks.map(\.cents) == [0, 0, 1250, 3750] && dd?.weeks.map(\.startEpoch) == c.weeks.map(\.startEpoch) && dd?.days.map(\.cents) == [0, 0, 400]
              && dd?.days.map(\.date) == c.days.map(\.date) && dd?.weeksTotal == 5000 && dd?.averageWeek == 3750 && dd?.cacheHitWeeks == 0.9
              && dd?.hitBaseWeeks == nil && dd?.models?.first?.weeks.requests == 20 && dd?.weeks.allSatisfy({ $0.requests == 0 && $0.tokens == nil }) == true
              && dd?.models?.first?.weeks.tokens == CostTokens(input: 10, output: 2, cacheRead: 90, cacheWrite: 0)
              && dd?.models?.first?.weeks.hitBase == CostHitBase(read: 90, input: 100) && dd?.models?.first?.days.tokens == nil
              && c.devices.last?.detail == nil, "一台设备上的那一份（起止照账号的，金额从后往前对齐；按模型的带 token）：\(String(describing: dd))")
        check(c.scoped(nil) == c && c.scoped("0123456789abcdef") == dd && c.scoped("ffffffffffffffff") == nil && c.used(by: "0123456789abcdef")
              && !c.used(by: ""), "看一台设备")
    } else {
        check(false, "第一个账号带着折合金额")
    }
    let bob = s?.accounts.first { $0.name == "bob" }
    check(bob != nil && bob?.cost == nil && bob?.appOpen == false && bob?.cliSessions == 0 && bob?.cliSince == nil, "没有折合金额、没在用的账号")
    check(bob?.usdCents == nil && bob?.usdSessions == 0, "没在用的不认 usd：\(String(describing: bob?.usdCents))")
    check(first?.sessionCents == [String(repeating: "ab", count: 16): 125] && bob?.sessionCents.isEmpty == true,
          "远程会话各花了多少（分；编号不像、负的不要）：\(String(describing: first?.sessionCents))")
    // 出口检测、为什么用不了、第三方 API 的模型、哪个 Team 给的、套餐过时（status.rs 的 net_of、why_of、row_of、usage_of）：清理过的样子，
    // App 照它算的那几样（AccountMood 用的：算数的那一份、出口有问题、可能泄露）
    let wm = st["want_more"] as? [String: Any] ?? [:]
    let an = first?.net
    check(an == AccountNet(result: "restricted", region: wm["region"] as? String, trust: 40, trustLabel: "可疑", dns: "leak", webrtc: "note",
                           checkedEpoch: now - 101, atLaunch: true, why: wm["why"] as? String)
          && an?.why != nil && an?.current != nil && an?.exitBad == true && an?.hasLeak == true, "出口检测：\(String(describing: an))")
    // 「恢复默认别名」能改回哪几个 Team 给的别名（status.rs 的 doc_for）：编号不对、没有别名的、重复的不要，名字清理过，没写名字的是「Team」
    let wantTA = [AccountTeamAlias(id: "1234567890abcdef", name: "示例 Team", alias: "alice", same: true),
                  AccountTeamAlias(id: "fedcba0987654321", name: "设计组", alias: "设计-1", locked: true),
                  AccountTeamAlias(id: "0f0f0f0f0f0f0f0f", name: "Team", alias: "没名字")]
    check(first?.teamAliases == wantTA && bob?.teamAliases == [], "team_aliases：\(String(describing: first?.teamAliases))")
    check(first?.whyApp == "app_missing" && first?.whyCLI == "tool_missing" && first?.team == wm["team"] as? String
          && first?.usage?.outdatedLoginPlan == wm["outdated"] as? String && first?.model == nil, "为什么用不了、Team、套餐过时：\(String(describing: first))")
    check(bob?.net == AccountNet(result: "") && bob?.net?.checked == false && bob?.net?.current == nil && bob?.model == wm["model"] as? String
          && bob?.team == nil && bob?.whyApp == nil && bob?.whyCLI == nil, "从没测过出口（{}）、第三方 API 的模型：\(String(describing: bob?.net))")
    let carol = s?.accounts.first { $0.name == "carol" }
    check(first?.port == "closed" && bob?.port == nil && carol?.port == nil, "端口池的实况：只认 closed、drift（\(String(describing: first?.port))）")
    // 同一个 Team 里别的设备查到、同步来的额度（usage_of 的 by、row_of 的 usage_sync）：那台设备的名字清理过，那台电脑上没登录的账号也有；刚查到的不算旧
    check(carol?.usage?.by == "mini" && carol?.usageSynced == true && carol?.usage?.isFresh(now: now) == true && carol?.usage?.isOld == false
          && first?.usage?.by == nil && first?.usageSynced == false && first?.usage?.isFresh(now: now) == true
          && first?.usage?.isFresh(now: now + 600) == false, "别的设备查到的额度：\(String(describing: carol?.usage))")
    check(carol?.net?.checked == true && carol?.net?.stale == true && carol?.net?.applies == false && carol?.net?.current == nil
          && carol?.net?.trust == 100 && carol?.net?.exitBad == false, "过时的、换了节点测的不算数（纯净度到 100 为止）：\(String(describing: carol?.net))")
    check(s?.accounts.first { $0.name == "dave" }?.net == nil, "旧版的宿主不给 net")
    // 那台电脑：cca 的版本、「远程会话」的开关、这台手机能不能操作、页顶的提示（host_of）
    let probs = s?.problems ?? []
    check(s?.inlineOn == true && s?.lanOn == false && s?.reviewPerSession == true,
          "那台电脑的普通屏幕、局域网直连开关，并行评审启动时才打开：\(String(describing: s?.inlineOn)) \(String(describing: s?.lanOn)) \(String(describing: s?.reviewPerSession))")
    let old = HostStatus(json: ["v": 1], age: 0, received: now)
    check(s?.resumeLaunch == true && s?.canResume == true && s?.hasSchedule == true
          && old?.resumeLaunch == false && old?.canResume == false && old?.hasSchedule == false,
          "那台电脑能让手机续接会话、让这台手机续接，有定时任务；旧版的宿主不给")
    check(s?.ccaVersion == wm["cca"] as? String && s?.update == wm["update"] as? String && s?.remoteOn == true && s?.allow == "view"
          && probs.map(\.code) == ["table_invalid", "settings_problems", "usage_consent", "core_down", "update_token"]
          && probs.map(\.tool) == ["claude", "codex", "codex", nil, nil] && probs.first?.items == [] && probs.dropFirst().first?.items == wm["items"] as? [String],
          "那台电脑那几样：\(String(describing: s?.ccaVersion)) \(String(describing: s?.update)) \(probs)")
    // 那台电脑的折合金额那几样（cost_meta）、这个配对所在的 Team（team_of）；放不下时不带的
    check(s?.cost?.pricesDate == "2026-11-01" && s?.cost?.updatedEpoch == now - 240 && s?.cost?.unattributed == 312 && s?.cost?.brief == true
          && s?.cost?.scanning == false && s?.costLeftOut == false && s?.weeksLeftOut == false, "折合金额那几样：\(String(describing: s?.cost))")
    let orphan = s?.cost?.orphan
    check(s?.cost?.me == "fedcba9876543210" && s?.cost?.orphanName == "studio-mac" && orphan?.weeks.map(\.cents) == [0, 0, 0, 312]
          && orphan?.days.map(\.cents) == [0, 12, 300] && orphan?.days.last?.date == "2026-11-01" && orphan?.averageDay == 6
          && orphan?.devices.isEmpty == true, "这台电脑的编号、它自己认不出账号的用量：\(String(describing: s?.cost))")
    // 不在账号表里的账号（removed_doc，3.9.8 起）：没有工具、没有按周按天的不要；aid 不像的当没有，没有 n 的算一个。3.9.11 起的 others：
    // 只有别的设备用过的那个没有 cost；编号不像的、没有按周按天的、编号重复的不要，名字清理过；没有 aid 的不认 others；cost、others 都没有的不要
    let rm = s?.cost?.removed ?? []
    check(rm.map(\.tool) == ["claude", "claude", "codex"] && rm.map(\.accounts) == [1, 2, 1]
          && rm.map(\.aid) == [String(repeating: "c9", count: 16), String(repeating: "d8", count: 16), ""]
          && rm.first?.cost?.weeks.map(\.cents) == [0, 0, 0, 312] && rm.first?.cost?.hitBaseWeeks == CostHitBase(read: 10, input: 20)
          && rm.map { $0.cost == nil } == [false, true, false] && rm.first?.others == [] && rm.last?.others == [],
          "不在列表里的账号：\(rm)")
    let shares = rm.dropFirst().first?.others ?? []
    check(shares.map(\.key) == ["0123456789abcdef", "2123456789abcdef"] && shares.map(\.name) == ["old-air", "lab"] && shares.map(\.stale) == [true, false]
          && shares.first?.cost.weeks.map(\.cents) == [0, 0, 0, 312] && shares.allSatisfy { $0.cost.devices.isEmpty },
          "不在列表里的账号在别的设备上的：\(shares)")
    // 一台电脑上的几份加在一起（「不在列表里的账号」那一行）：各项从后往前一一对应相加，合计、平均相加（算不出来的还是 nil），缓存命中率照
    // 读缓存的、输入的 token 先加起来再算；只有一份就是它，没有是 nil
    if let a = rm.first?.cost, let b = rm.last?.cost {
        let c = AccountCost.combined([a, b])
        check(c?.weeks.map(\.cents) == [0, 0, 0, 624] && c?.days.map(\.cents) == [0, 24, 600] && c?.weeksTotal == 624 && c?.averageDay == 12
              && c?.averageWeek == nil && c?.hitBaseWeeks == CostHitBase(read: 20, input: 40) && c?.cacheHitWeeks == 0.5
              && c?.weeks.last?.endEpoch == a.weeks.last?.endEpoch && c?.devices.isEmpty == true
              && AccountCost.combined([a]) == a && AccountCost.combined([]) == nil, "几份加在一起：\(String(describing: c))")
    } else {
        check(false, "不在列表里的账号：没读出来")
    }
    // 这台电脑的会话用量（sessions_doc）：坏的不要；账号编号不像的当作认不出，目录清理过，开始晚于最后的当作同一刻，负的金额是 0，
    // token 不是四个数的不要，没有记号、认不出的记号是 0；模型只看前 3 项、不像样的不要（"bad"、["x", 1]），名字清理过；补上的、没算钱的
    // 不是数、负的是 0。太长时最先去掉（"sessions": false：手机说一声，不说成没有会话）。内容简介清理过；评审过的带几次、几次有问题、最后一次的结果，
    // 评审自己的对话带它评的那个会话的内容简介；不像样的不要
    let wantSessions = [
        HostSession(tool: "claude", account: String(repeating: "a", count: 16), dir: "~/work/app", firstEpoch: now - 7200, lastEpoch: now - 60,
                    cents: 1243, requests: 186, tokens: CostTokens(input: 41230, output: 98211, cacheRead: 8233190, cacheWrite: 412003), mark: 1,
                    gapCents: 41, unpricedRequests: 2,
                    models: [HostSessionModel(name: "claude-sonnet-5-6", cents: 900, requests: 20, pricedAs: "claude-sonnet-5-5")],
                    topic: "改登录", reviewed: SessionReviewed(count: 9, found: 2, last: .found),
                    resume: HostResume(id: String(repeating: "5", count: 16), account: String(repeating: "a", count: 16)), index: 0),
        HostSession(tool: "codex", account: nil, dir: nil, firstEpoch: now - 90000, lastEpoch: now - 86400, cents: 185, requests: 40,
                    tokens: CostTokens(input: 30000, output: 12000, cacheRead: 50000, cacheWrite: 0), reviewOf: "改登录", index: 1),
        HostSession(tool: "agy", account: nil, dir: nil, firstEpoch: now - 100, lastEpoch: now - 100, cents: 0, requests: 2, tokens: nil, mark: 2,
                    resume: HostResume(id: String(repeating: "6", count: 16)), index: 5),
        HostSession(tool: "claude", account: nil, dir: "~/y", firstEpoch: now - 300, lastEpoch: now - 200, cents: 7, requests: 1,
                    tokens: CostTokens(input: 0, output: 0, cacheRead: 0, cacheWrite: 0), index: 6),
    ]
    let gotSessions = s?.cost?.sessions ?? []
    check(gotSessions == wantSessions && s?.cost?.sessionsLeftOut == false
          && gotSessions.map(\.estimated) == [true, false, false, false] && gotSessions.map(\.allUnpriced) == [false, false, true, false],
          "会话用量：\(gotSessions)")
    check(HostResume(json: [String(repeating: "5", count: 16)] as [Any]) == HostResume(id: String(repeating: "5", count: 16))
          && HostResume(json: ["5555", String(repeating: "a", count: 16)]) == nil && HostResume(json: [] as [Any]) == nil && HostResume(json: "x") == nil,
          "怎么续接一个会话：没说账号的是要先选一个，编号不像的、不是数组的不能续接")
    // 会话里的一个模型：没写名字的（""）照样要，请求都没算钱的是 allUnpriced；名字不是字符串、不到四样的不要
    let unpricedModel = HostSessionModel(json: ["", 0, 2, 2, NSNull()] as [Any])
    check(unpricedModel == HostSessionModel(name: "", cents: 0, requests: 2, unpricedRequests: 2) && unpricedModel?.allUnpriced == true
          && HostSessionModel(json: [1, 0, 2, 2] as [Any]) == nil && HostSessionModel(json: ["m", 0, 2] as [Any]) == nil
          && HostSessionModel(json: ["m", 3, 2, 2] as [Any])?.allUnpriced == false,
          "会话里的模型：\(String(describing: unpricedModel))")
    // 每种工具各算各的（宿主的 SESS_PHONE）：用得多的工具不把别的挤掉，编号还是在那台电脑给的列表里第几个
    let manyRows: [Any] = (0..<25).map { i -> Any in ["agy", NSNull(), NSNull(), now - 200 - Double(i), now - 100 - Double(i), 1, 1, [0, 0, 0, 0]] as [Any] }
        + [["claude", NSNull(), "~/a", now - 9000, now - 8000, 3, 2, [1, 1, 0, 0]] as [Any]]
    let many = HostCost(json: ["prices_date": "2026-11-01", "sessions": manyRows] as [String: Any])?.sessions ?? []
    check(many.filter { $0.tool == "agy" }.count == HostCost.recentMax && many.last?.tool == "claude" && many.last?.index == 25 && many.count == 21,
          "每种工具最多 \(HostCost.recentMax) 个：\(many.map(\.tool))")
    let nosess = statusOpen(statusKeys(p), pid: pid, st["nosess"], age: 0, received: now)
    check(nosess != nil && nosess?.cost?.sessions == [] && nosess?.cost?.sessionsLeftOut == true && nosess?.cost?.pricesDate == "2026-11-01"
          && nosess?.cost?.sessionsByUSD == nil && nosess?.cost?.sessionsByUSDLeftOut == false,
          "太长时不带会话用量：\(String(describing: nosess?.cost?.sessionsLeftOut))")
    // 按金额挑的那一份（sessions_by_usd）：同样的一项、同样的规矩，编号是在这一份里第几个；以前的宿主没给是 nil；太长时比最后使用的那一份先去掉
    // （"sessions_by_usd": false）
    let wantByUSD = [
        HostSession(tool: "claude", account: String(repeating: "b", count: 16), dir: "~/old", firstEpoch: now - 9 * 86400 - 600, lastEpoch: now - 9 * 86400,
                    cents: 4200, requests: 300, tokens: CostTokens(input: 1, output: 2, cacheRead: 3, cacheWrite: 4), index: 0),
        HostSession(tool: "claude", account: String(repeating: "a", count: 16), dir: "~/work/app", firstEpoch: now - 7200, lastEpoch: now - 60,
                    cents: 1243, requests: 186, tokens: CostTokens(input: 41230, output: 98211, cacheRead: 8233190, cacheWrite: 412003), mark: 1,
                    gapCents: 41, unpricedRequests: 2,
                    models: [HostSessionModel(name: "claude-sonnet-5-6", cents: 900, requests: 20, pricedAs: "claude-sonnet-5-5")],
                    index: 1),
        HostSession(tool: "codex", account: nil, dir: nil, firstEpoch: now - 90000, lastEpoch: now - 86400, cents: 185, requests: 40,
                    tokens: CostTokens(input: 30000, output: 12000, cacheRead: 50000, cacheWrite: 0), index: 3),
    ]
    check(s?.cost?.sessionsByUSD == wantByUSD && s?.cost?.sessionsByUSDLeftOut == false, "按金额的会话：\(String(describing: s?.cost?.sessionsByUSD))")
    let nousd = statusOpen(statusKeys(p), pid: pid, st["nousd"], age: 0, received: now)
    check(nousd != nil && nousd?.cost?.sessions == wantSessions && nousd?.cost?.sessionsByUSD == nil && nousd?.cost?.sessionsByUSDLeftOut == true,
          "太长时先不带按金额的那一份：\(String(describing: nousd?.cost?.sessionsByUSDLeftOut))")
    let oldHost = HostCost(json: ["prices_date": "2026-11-01", "sessions": manyRows] as [String: Any])
    let usdMany = HostCost(json: ["prices_date": "2026-11-01", "sessions": [] as [Any], "sessions_by_usd": manyRows] as [String: Any])?.sessionsByUSD
    check(oldHost?.sessionsByUSD == nil && oldHost?.sessionsByUSDLeftOut == false
          && usdMany?.filter { $0.tool == "agy" }.count == HostCost.recentMax && usdMany?.last?.index == 25,
          "以前的宿主没给按金额的：nil；按金额的也是每种工具最多 \(HostCost.recentMax) 个")
    // 以前的 cca 放的没压过的照样认；解出来超过 4 MiB 的不要
    let plain = statusOpen(statusKeys(p), pid: pid, st["plain"], age: 0, received: now)
    check(plain != nil && plain?.accounts.map(\.name) == s?.accounts.map(\.name) && plain?.cost == s?.cost, "没压过的：\(String(describing: plain?.machine))")
    check(statusOpen(statusKeys(p), pid: pid, st["bomb"], age: 0, received: now) == nil, "解出来太长的不要")
    let team = s?.team
    check(team?.name == "示例 Team" && team?.isAdmin == true && team?.isOwner == false && team?.state == "error" && team?.error == "连不上服务器"
          && team?.seq == 12 && team?.accounts == 3 && team?.device == "studio-mac" && team?.host == "team.example.com:18445"
          && team?.joinedEpoch == now - 86400 && team?.update == "服务器不认 status_put"
          && team?.entries == ["entry.example.com:18445", "192.0.2.20:443"] && team?.via == "192.0.2.20:443", "Team：\(String(describing: team))")
    let lean = statusOpen(statusKeys(p), pid: pid, st["lean"], age: 0, received: now)
    check(lean != nil && lean?.cost == nil && lean?.costLeftOut == true && lean?.weeksLeftOut == true && lean?.team == nil,
          "放不下时不带折合金额、每周用量：\(String(describing: lean?.costLeftOut))")
    check(lean?.ccaVersion == wm["cca"] as? String && lean?.update == wm["update"] as? String && lean?.remoteOn == true && lean?.allow == "view"
          && lean?.problems.count == 5 && lean?.costLine == true && lean?.costReview != nil && lean?.costReview == s?.costReview
          && lean?.fpThreshold != nil && lean?.fpThreshold == s?.fpThreshold && lean?.sessionLimits != nil && lean?.sessionLimits == s?.sessionLimits
          && lean?.reviewer != nil && lean?.reviewer == s?.reviewer
          && lean?.relays.count == 2 && lean?.relays == s?.relays && lean?.safeguard != nil && lean?.safeguard == s?.safeguard,
          "放不下时那台电脑那几样照样带着")
    check(statusOpen(statusKeys(p), pid: st["other_pid"] as? String ?? "", st["blob"], age: 0, received: now) == nil, "配对编号不对解不开")
    for bad in ["forged", "dir", "note", "v2"] {
        check(statusOpen(statusKeys(p), pid: pid, st[bad], age: 0, received: now) == nil, "账号的状态不认：\(bad)")
    }
}

// 额度的通知：kit::spec 封的（和辅助程序的 usage_note 一样，kind 是 usage）；字在这里照窗口、重置时间写（时间用 UTC）
if let un = v["usage"] as? [String: Any] {
    let p = hx(un["p"]), pid = un["pid"] as? String ?? "", now = jsonNumber(un["now"]) ?? 0
    let key = NoteKey(pid: pid, p: p, name: "Mac mini")
    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let want = un["want"] as? [String: Any] ?? [:]
    for k in ["used", "used_tomorrow", "back"] {
        let n = openPushed(["n": un[k] ?? NSNull()], keys: [key])
        let card = n.flatMap { NoteCard($0, now: now, calendar: utc) }
        check(n?.sid == "" && n?.usage != nil && card.map { [$0.title, $0.subtitle, $0.body] } == want[k] as? [String],
              "额度的通知 \(k)：\(String(describing: card))")
        check(card?.sound == (k == "back" ? NoteSound.done : NoteSound.ask), "额度的通知 \(k) 的提示音：\(String(describing: card?.sound))")
    }
    let u = openPushed(["n": un["used"] ?? NSNull()], keys: [key])?.usage
    check(u?.event == .usedUp && u?.account == un["account"] as? String && u?.aid == un["aid"] as? String && u?.slot == .fiveHour
          && u?.tool == "claude" && u?.name == "alice" && u?.resetsEpoch == jsonNumber(un["resets"]), "额度的通知：\(String(describing: u))")
    check(openPushed(["n": un["back"] ?? NSNull()], keys: [key])?.usage?.event == .back, "恢复的那一条")
    for bad in ["bad_window", "other_kind", "bad_account", "no_event"] {
        check(openPushed(["n": un[bad] ?? NSNull()], keys: [key]) == nil, "额度的通知不认：\(bad)")
    }
}

// 触发 SafeGuard 的通知：kit::spec 封的（和辅助程序的 slow_note 一样：没有 kind，会话编号是假的）；字在这里照次数、建议停到什么时候写（时间用 UTC）
if let gn = v["safeguard"] as? [String: Any] {
    let p = hx(gn["p"]), pid = gn["pid"] as? String ?? "", now = jsonNumber(gn["now"]) ?? 0
    let key = NoteKey(pid: pid, p: p, name: "Mac mini")
    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let want = gn["want"] as? [String: Any] ?? [:]
    for k in ["note", "tomorrow", "late", "bare"] {
        let n = openPushed(["n": gn[k] ?? NSNull()], keys: [key])
        let card = n.flatMap { NoteCard($0, now: now, calendar: utc) }
        check(n?.sid == "" && n?.usage == nil && n?.account == gn["account"] as? String && card?.sound == .ask
              && card.map { [$0.title, $0.subtitle, $0.body] } == want[k] as? [String], "触发 SafeGuard 的通知 \(k)：\(String(describing: card))")
    }
    let g = openPushed(["n": gn["note"] ?? NSNull()], keys: [key])?.safeguard
    check(g?.account == gn["account"] as? String && g?.aid == gn["aid"] as? String && g?.tool == "claude" && g?.name == "alice" && g?.today == 2
          && g?.untilEpoch == jsonNumber(gn["until"]) && openPushed(["n": gn["bare"] ?? NSNull()], keys: [key])?.safeguard?.aid == "",
          "触发 SafeGuard 的通知：\(String(describing: g))")
    for bad in ["bad_account", "no_until"] {
        let n = openPushed(["n": gn[bad] ?? NSNull()], keys: [key])
        check(n?.safeguard == nil && n?.account == nil && n.flatMap { NoteCard($0, now: now, calendar: utc) }?.body == "宿主写的",
              "说不清是哪个账号、停到什么时候的，照宿主写的字弹：\(bad)")
    }
}

// 远程启动：启动器的说明（kit::spec 封的，和辅助程序的 launch_seal 一样），这边解开、清理；LAUNCH 帧这边出（Rust 那头核对），
// LAUNCHED 的回话这边读
if let ln = v["launch"] as? [String: Any] {
    let p = hx(ln["p"]), pid = ln["pid"] as? String ?? "", sid = ln["sid"] as? String ?? ""
    let keys = launchKeys(p)
    let info = launchOpen(keys, pid: pid, sid: sid, ln["blob"])
    let w = ln["want"] as? [String: Any] ?? [:]
    let wt = w["t"] as? [[String: Any]] ?? []
    check(info != nil && info?.machine == w["machine"] as? String && info?.more == jsonInt(w["more"]) && info?.templates.count == wt.count,
          "启动器的说明：\(String(describing: info?.machine)) \(String(describing: info?.more)) \(info?.templates.count ?? -1) 个模板")
    for (t, x) in zip(info?.templates ?? [], wt) {
        check(t.id == x["i"] as? String && t.digest == x["h"] as? String && t.name == x["n"] as? String && t.tool == x["k"] as? String
              && t.account == x["a"] as? String && t.aid == (x["aid"] as? String ?? "") && t.dir == x["d"] as? String
              && t.args == x["x"] as? String && t.line == jsonBool(x["l"]), "模板：\(t)")
        check(t.model == (x["mo"] as? String ?? "") && t.effort == (x["ef"] as? String ?? "") && t.fast == jsonBool(x["fa"])
              && t.pick == jsonBool(x["p"]),
              "模板另外设的模型、思考强度、快速模式（清理过；没设的是空的、nil），要不要选项目：\(t.model) \(t.effort) \(String(describing: t.fast)) \(t.pick)")
    }
    let swarmWant = wt.map { x -> LaunchSwarm? in
        guard let s = x["sw"] as? [String: Any] else { return nil }
        return LaunchSwarm(max: jsonInt(s["m"]) ?? 0, accounts: (s["a"] as? [[String: Any]] ?? []).map {
            LaunchSwarm.Account(tool: $0["k"] as? String ?? "", name: $0["n"] as? String ?? "")
        })
    }
    check(info?.templates.map(\.swarm) == swarmWant && swarmWant.contains { $0 != nil },
          "带着协作的模板（sw）：最多几个队员、队员能用的账号（不认识的工具、没名字的不要，名字清理过）；样子不对的当普通的模板")
    // 能挑的账号（3.7.10 起）：编号、工具不对的、重复的丢掉，名字清理过
    let wa = w["accounts"] as? [[String: Any]] ?? []
    check(info?.accounts?.count == wa.count, "能挑的账号：\(info?.accounts?.count ?? -1) 个")
    for (a, x) in zip(info?.accounts ?? [], wa) {
        check(a.id == x["i"] as? String && a.tool == x["k"] as? String && a.name == x["n"] as? String && a.aid == (x["aid"] as? String ?? ""),
              "能挑的账号：\(a)")
    }
    if let t0 = info?.templates.first {
        check(info?.accounts(for: t0)?.map(\.id) == wa.filter { $0["k"] as? String == t0.tool }.map { $0["i"] as? String ?? "" },
              "按模板的工具挑账号")
    }
    // 能打开并行评审的工具（rv，4.1.28 起）：不认识的工具、自己评自己的不要
    check(info?.reviews == (w["rv"] as? [String: String] ?? [:]) && info?.templates.map { info?.reviewer(for: $0) } == ["codex", nil],
          "能打开并行评审的工具：\(String(describing: info?.reviews))")
    if let old = ln["old_blob"] {
        let o = launchOpen(keys, pid: pid, sid: sid, old)
        check(o != nil && o?.accounts == nil && o.flatMap { i in i.templates.first.flatMap { i.accounts(for: $0) } } == nil && o?.reviews == nil,
              "旧版的 cca 的说明：没有 accounts（模板用它自己的账号，不用挑）、rv（打不开并行评审）")
    }
    check(launchOpen(keys, pid: pid, sid: sid, ln["forged"]) == nil, "启动器的说明：别的密钥封的不认")
    check(launchOpen(keys, pid: pid, sid: sid, ln["dir"]) == nil, "启动器的说明：会话的说明不是它")
    check(dirOpen(dirKeys(p), pid: pid, sid: sid, ln["blob"]) == nil, "启动器的说明不是会话的说明（旧的 App 当它不存在）")
    check(launchOpen(keys, pid: pid, sid: ln["other_sid"] as? String ?? "", ln["blob"]) == nil, "启动器的说明：编号不对解不开")
    if let a = ln["ask"] as? [String: Any] {
        let id = a["t"] as? String ?? "", h = a["h"] as? String ?? "", c = jsonInt(a["c"]) ?? 0, r = jsonInt(a["r"]) ?? 0
        out["launch_frame"] = LaunchAsk.frame(id: id, digest: h, cols: c, rows: r, line: a["l"] as? String, account: a["a"] as? String)?.hex ?? ""
        out["launch_frame_plain"] = LaunchAsk.frame(id: id, digest: h, cols: c, rows: r)?.hex ?? ""
        out["launch_frame_review"] = LaunchAsk.frame(id: id, digest: h, cols: c, rows: r, account: a["a"] as? String, review: true)?.hex ?? ""
        out["launch_frame_dir"] = LaunchAsk.frame(id: id, digest: h, cols: c, rows: r, account: a["a"] as? String, dir: a["d"] as? String,
                                                  review: true)?.hex ?? ""
        out["projects_frame"] = LaunchAsk.projects.hex
        let old = a["s"] as? String ?? ""
        out["resume_frame"] = LaunchAsk.frame(session: old, cols: c, rows: r, account: a["a"] as? String, review: true)?.hex ?? ""
        out["resume_frame_plain"] = LaunchAsk.frame(session: old, cols: c, rows: r)?.hex ?? ""
        for bad in ln["bad_lines"] as? [String] ?? [] {
            check(LaunchAsk.frame(id: id, digest: h, cols: c, rows: r, line: bad) == nil, "开场白不能发：\(bad.debugDescription.prefix(40))")
        }
        for bad in ln["bad_dirs"] as? [String] ?? [] {
            check(LaunchAsk.frame(id: id, digest: h, cols: c, rows: r, dir: bad) == nil, "选的文件夹不能发：\(bad.debugDescription.prefix(40))")
        }
    }
    for row in ln["launched"] as? [[String: Any]] ?? [] {
        let payload = hx(row["payload_hex"])
        var want: LaunchResult?
        if let x = row["want"] as? [String: Any] {
            want = jsonBool(x["ok"]) == true ? .launched(sid: x["sid"] as? String ?? "")
                : .refused(code: x["code"] as? String ?? "", text: x["text"] as? String ?? "")
        }
        let got = LaunchResult.parse(payload)
        check(got == want, "LAUNCHED \(String(decoding: payload, as: UTF8.self).prefix(80))：\(String(describing: got))")
    }
    // 问能选哪些项目的回话（Projects.swift）
    for row in ln["projects"] as? [[String: Any]] ?? [] {
        let payload = hx(row["payload_hex"])
        var want: ProjectsResult?
        if let x = row["want"] as? [String: Any] {
            want = jsonBool(x["ok"]) == true
                ? .listed(LaunchProjects(roots: x["roots"] as? [String] ?? [], dirs: x["dirs"] as? [String] ?? [], recent: jsonInt(x["recent"]) ?? -1,
                                         more: jsonInt(x["more"]) ?? -1, partial: jsonBool(x["part"]) == true))
                : .refused(code: x["code"] as? String ?? "", text: x["text"] as? String ?? "")
        }
        let got = ProjectsResult.parse(payload)
        check(got == want, "能选的项目 \(String(decoding: payload, as: UTF8.self).prefix(80))：\(String(describing: got))")
    }
}
// LAUNCH 帧（不靠输入的几条）：键的先后、转义、范围，和辅助程序 launch.rs 的 Ask::parse 认的一样
let askOK = LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24)
check(askOK.map { String(decoding: $0, as: UTF8.self) } == #"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}"#, "LAUNCH 的内容")
check(LaunchAsk.frame(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24) == askOK.map { [Frame.launch] + u32be($0.count) + $0 }
      && Frame.launch == 0x09 && Frame.launched == 0x18, "LAUNCH 帧")
check(LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 20, rows: 300, line: #"看 "a\b" 好"#)
        .map { String(decoding: $0, as: UTF8.self) } == #"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":20,"r":300,"l":"看 \"a\\b\" 好"}"#,
      "LAUNCH 的开场白：引号、反斜杠转义，非 ASCII 原样")
check([(19, 24), (501, 24), (80, 4), (80, 301)].allSatisfy { LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: $0.0, rows: $0.1) == nil },
      "LAUNCH：大小不在范围里不发")
check(LaunchAsk.payload(id: "0123ABCD", digest: "0123456789abcdef", cols: 80, rows: 24) == nil
      && LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcde", cols: 80, rows: 24) == nil, "LAUNCH：编号、摘要不对不发")
check(LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24, line: "好", account: "89abcdef01234567")
        .map { String(decoding: $0, as: UTF8.self) } == #"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"好","a":"89abcdef01234567"}"#
      && LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24, account: "89abcdef01234567")
        .map { String(decoding: $0, as: UTF8.self) } == #"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"89abcdef01234567"}"#,
      "LAUNCH 的账号：a 放在最后（开场白后面）")
check(LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24, account: "89abcdef01234567", review: true,
                        grant: "risk_conflict:claude:a1b2c3d4").map { String(decoding: $0, as: UTF8.self) }
        == #"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"89abcdef01234567","rv":true,"g":"risk_conflict:claude:a1b2c3d4"}"#,
      "LAUNCH 打开并行评审：rv 放在账号后面、风控授权前面")
let projectsAsk = Bytes(utf8: #"{"v":1,"dirs":true}"#)
check(LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24, line: "好", account: "89abcdef01234567",
                        dir: #"~/网站 "a\b""#, review: true).map { String(decoding: $0, as: UTF8.self) }
        == #"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"好","a":"89abcdef01234567","d":"~/网站 \"a\\b\"","rv":true}"#
      && LaunchAsk.projects == [Frame.launch] + u32be(projectsAsk.count) + projectsAsk,
      "LAUNCH 选的项目：d 放在账号后面、rv 前面；问能选哪些的那一帧")
let longDir = { (c: String, n: Int) -> String in "~/" + String(repeating: c, count: n) }
check(["~", longDir("x", 1022), longDir("字", 340)].allSatisfy(LaunchAsk.dirOK)
      && !["", longDir("x", 1023), longDir("字", 341), "~/a\nb"].contains(where: LaunchAsk.dirOK), "选的文件夹：1024 个字节以内、没有控制字符")
let places = LaunchProjects(roots: ["~/Projects", "~", "~/Projects/big"],
                            dirs: ["~/srv/api", "~/Projects/Site", "~/Projects", "~/Projects/blog", "~/Projects/big/x", "~/notes", "/data/x"], recent: 2)
check(places.groups() == [.init(root: nil, dirs: ["~/srv/api", "~/Projects/Site"]), .init(root: "~/Projects", dirs: ["~/Projects", "~/Projects/blog"]),
                          .init(root: "~", dirs: ["~/notes"]), .init(root: "~/Projects/big", dirs: ["~/Projects/big/x"]), .init(root: "", dirs: ["/data/x"])],
      "能选的项目分组：最近用过的在前，再照授权目录的先后，在几个里面的算最里面那个的：\(places.groups())")
check(places.groups(filter: " site ").map(\.dirs) == [["~/Projects/Site"]] && places.groups(filter: "PROJECTS").map(\.root) == [nil, "~/Projects", "~/Projects/big"]
      && places.groups(filter: "没有").isEmpty, "按名字找项目：不分大小写，两头的空白不算")
check(["89ABCDEF01234567", "89abcdef0123456", "89abcdef012345678", "", "zzzzzzzzzzzzzzzz"].allSatisfy {
    LaunchAsk.payload(id: "0123abcd", digest: "0123456789abcdef", cols: 80, rows: 24, account: $0) == nil
}, "LAUNCH：账号的编号不是 16 个小写的十六进制字符不发")
check(LaunchAsk.payload(session: "89abcdef01234567", cols: 80, rows: 24).map { String(decoding: $0, as: UTF8.self) }
        == #"{"v":1,"s":"89abcdef01234567","c":80,"r":24}"#
      && LaunchAsk.payload(session: "89abcdef01234567", cols: 80, rows: 24, account: "0123456789abcdef", review: true,
                           grant: "risk_conflict:claude:a1b2c3d4").map { String(decoding: $0, as: UTF8.self) }
        == #"{"v":1,"s":"89abcdef01234567","c":80,"r":24,"a":"0123456789abcdef","rv":true,"g":"risk_conflict:claude:a1b2c3d4"}"#,
      "LAUNCH 续接以前的会话：s 换下 t、h，后面几样的先后一样")
check(LaunchAsk.payload(session: "0123abcd", cols: 80, rows: 24) == nil && LaunchAsk.payload(session: "89ABCDEF01234567", cols: 80, rows: 24) == nil
      && LaunchAsk.payload(session: "89abcdef01234567", cols: 19, rows: 24) == nil
      && LaunchAsk.payload(session: "89abcdef01234567", cols: 80, rows: 24, account: "0123abcd") == nil
      && LaunchAsk.payload(session: "89abcdef01234567", cols: 80, rows: 24, grant: "x") == nil,
      "LAUNCH 续接以前的会话：编号、大小、账号、授权不像样的不发")
check(LaunchAsk.lineOK(String(repeating: "字", count: 500)) && !LaunchAsk.lineOK(String(repeating: "字", count: 501)) && !LaunchAsk.lineOK("")
      && !LaunchAsk.lineOK(" \u{3000}") && !LaunchAsk.lineOK("a\u{7f}") && !LaunchAsk.lineOK("a\u{85}b") && LaunchAsk.lineOK("a\u{2028}b"),
      "开场白：500 个字以内、不是空白、没有控制字符")
check(LaunchAsk.clamp(cols: 9999, rows: 1) == (500, 5) && LaunchAsk.clamp(cols: 3, rows: 900) == (20, 300), "新会话的大小夹到范围里")
let newSid = String(repeating: "ab", count: 16)
check(LaunchResult.parse(Bytes(utf8: #"{"v":1,"ok":true,"sid":"\#(newSid)"}"#)) == .launched(sid: newSid)
      && LaunchResult.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"no_dir","text":" 文件夹\u001b没了 "}"#)) == .refused(code: "no_dir", text: "文件夹没了")
      && LaunchResult.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"spawn"}"#)) == .refused(code: "spawn", text: ""),
      "LAUNCHED：起来了、没起（原因清理过）")
for bad in [#"{"v":2,"ok":true,"sid":"\#(newSid)"}"#, #"{"v":1,"ok":1,"sid":"\#(newSid)"}"#, #"{"v":1,"ok":true,"sid":"\#(newSid.uppercased())"}"#,
            #"{"v":1,"ok":false,"code":"No-Dir"}"#, #"{"v":1,"ok":false,"code":"no_dir\n"}"#, #"{"v":1,"ok":false}"#, #"["ok"]"#, "起来了"] {
    check(LaunchResult.parse(Bytes(utf8: bad)) == nil, "LAUNCHED 不认：\(bad)")
}

// 远程管理（Manage.swift）：只让远程管理的那一份说明（kit::spec 封的：launch 是 false、m）、两样都让的；MANAGE 帧这边出（键的先后、
// 转义、范围，和辅助程序 ops.rs 的 Op::parse 认的一样；真的启动器认不认在 tests/ios_kit.rs 的 a_phone_manages_the_host），MANAGED 这边读
if let ln = v["launch"] as? [String: Any] {
    let p = hx(ln["p"]), pid = ln["pid"] as? String ?? "", sid = ln["sid"] as? String ?? ""
    let keys = launchKeys(p)
    let full = launchOpen(keys, pid: pid, sid: sid, ln["blob"])
    check(full?.canLaunch == true && full?.canManage == false, "能远程启动、没让远程管理的说明：能起会话、不能管理")
    let m = launchOpen(keys, pid: pid, sid: sid, ln["manage_blob"])
    let manageOnly = m?.canLaunch == false && m?.canManage == true
    check(manageOnly && m?.templates.isEmpty == true && m?.accounts?.isEmpty == true, "只让远程管理的说明：不能起会话、能管理")
    let both = launchOpen(keys, pid: pid, sid: sid, ln["both_blob"])
    check(both?.canLaunch == true && both?.canManage == true && both?.templates.count == 1, "两样都让的说明")
    let rs = launchOpen(keys, pid: pid, sid: sid, ln["resume_blob"])
    check(rs?.canResume == true && rs?.canLaunch == false && rs?.canManage == false && rs?.reviews == nil
          && full?.canResume == false && m?.canResume == false, "只让续接会话的说明：不能起会话、不能管理；没说的不能续接")
}
let macc = "0011223344556677", macc2 = "8899aabbccddeeff"
func mp(_ op: ManageOp) -> String? { op.payload.map { String(decoding: $0, as: UTF8.self) } }
check(mp(.usage(tool: nil, account: nil)) == #"{"v":1,"op":"usage"}"#, "MANAGE：查用量（不说哪个）")
check(mp(.usage(tool: "codex", account: macc)) == #"{"v":1,"op":"usage","k":"codex","a":"0011223344556677"}"#, "MANAGE：查一个账号的用量")
check(mp(.cost) == #"{"v":1,"op":"cost"}"# && mp(.remote(on: false)) == #"{"v":1,"op":"remote","on":false}"#
      && mp(.remote(on: true)) == #"{"v":1,"op":"remote","on":true}"#
      && mp(.costLine(on: true)) == #"{"v":1,"op":"cost_line","on":true}"# && mp(.costLine(on: false)) == #"{"v":1,"op":"cost_line","on":false}"#
      && mp(.inline(on: true)) == #"{"v":1,"op":"inline","on":true}"# && mp(.lan(on: false)) == #"{"v":1,"op":"lan","on":false}"#,
      "MANAGE：统计折合金额、开关远程会话、开关状态栏里的本次金额、普通屏幕、局域网直连")
check(mp(.costReview(model: "gpt-6.2-astra")) == #"{"v":1,"op":"cost_review","m":"gpt-6.2-astra"}"#
      && mp(.costReview(model: "GPT-6")) == nil && mp(.costReview(model: "")) == nil && mp(.costReview(model: "a\"b")) == nil
      && mp(.costReview(model: "-x")) == nil && mp(.costReview(model: String(repeating: "a", count: 49))) == nil,
      "MANAGE：换自动审查的等效模型（不像模型名的不发）")
check(mp(.rename(account: macc, alias: " 主力 \"a\\b\"\u{3000}")) == #"{"v":1,"op":"rename","a":"0011223344556677","n":"主力 \"a\\b\""}"#,
      "MANAGE：改别名（去掉首尾的空白、转义）")
check(mp(.rename(account: macc, alias: "  ")) == #"{"v":1,"op":"rename","a":"0011223344556677","n":""}"#, "MANAGE：空的别名是去掉别名")
check(mp(.teamAlias(account: macc, team: macc2)) == #"{"v":1,"op":"team_alias","a":"0011223344556677","t":"8899aabbccddeeff"}"#,
      "MANAGE：恢复默认别名（改回哪个 Team 给的）")
check(mp(.teamAliasAll(team: nil, scope: nil)) == #"{"v":1,"op":"team_alias_all"}"#
      && mp(.teamAliasAll(team: macc2, scope: nil)) == #"{"v":1,"op":"team_alias_all","t":"8899aabbccddeeff"}"#
      && mp(.teamAliasAll(team: macc2, scope: macc)) == #"{"v":1,"op":"team_alias_all","t":"8899aabbccddeeff","s":"0011223344556677"}"#,
      "MANAGE：一起恢复默认别名（优先哪个 Team、同意了的那张单子）")
check(mp(.reorder(tool: "claude", order: [macc2, macc])) == #"{"v":1,"op":"reorder","k":"claude","o":["8899aabbccddeeff","0011223344556677"]}"#,
      "MANAGE：排序")
check(mp(.reset(account: macc, granted: false)) == #"{"v":1,"op":"reset","a":"0011223344556677"}"#
      && mp(.reset(account: macc, granted: true)) == #"{"v":1,"op":"reset","a":"0011223344556677","g":"reset_credit"}"#,
      "MANAGE：重置额度（同意了带 g）")
check(ManageOp.cost.frame == ManageOp.cost.payload.map { [Frame.manage] + u32be($0.count) + $0 }, "MANAGE 帧")
check(Frame.manage == 0x0a && Frame.managed == 0x19, "MANAGE、MANAGED 的类型")
let badOps: [ManageOp] = [
    .usage(tool: "vim", account: nil), .usage(tool: nil, account: "ABCDEF0123456789"), .rename(account: macc, alias: "-x"),
    .rename(account: macc, alias: "a\nb"), .rename(account: macc, alias: String(repeating: "长", count: 65)), .rename(account: "0011", alias: "x"),
    .reorder(tool: "claude", order: []), .reorder(tool: "claude", order: [macc, macc]), .reorder(tool: "vim", order: [macc]),
    .reorder(tool: "claude", order: Array(repeating: macc, count: 65)), .reset(account: "x", granted: true),
    .teamAlias(account: macc, team: "8899AABBCCDDEEFF"), .teamAlias(account: "x", team: macc2),
    .teamAliasAll(team: "x", scope: nil), .teamAliasAll(team: nil, scope: "alias_reset"),
]
for (i, op) in badOps.enumerated() {
    check(op.payload == nil, "MANAGE：工具、编号、别名、个数不对的不发（第 \(i) 个）")
}
// 时区跟出口：开关的 MANAGE（cca tz 账号 on|off），账号的状态里的 tz（status.rs 的 doc_for：只给能远程管理的手机、能切换的账号）
check(mp(.exitTz(account: macc, on: true)) == #"{"v":1,"op":"exit_tz","a":"0011223344556677","on":true}"#
      && mp(.exitTz(account: macc, on: false)) == #"{"v":1,"op":"exit_tz","a":"0011223344556677","on":false}"#
      && mp(.exitTz(account: "8899AABBCCDDEEFF", on: true)) == nil && mp(.exitTz(account: "x", on: false)) == nil,
      "MANAGE：开关时区跟出口（编号不对的不发）")
do {
    let row = { (tz: Any?) -> AccountStatus? in
        var j: [String: Any] = ["id": macc, "tool": "claude", "name": "a"]
        if let tz { j["tz"] = tz }
        return AccountStatus(json: j)
    }
    check(row(true)?.exitTz == true && row(false)?.exitTz == false && row(nil)?.exitTz == nil
          && row(1)?.exitTz == nil && row("on")?.exitTz == nil && row(NSNull())?.exitTz == nil,
          "账号的 tz：true / false 才认，没有、不是布尔的是 nil（不显示开关）")
    let diff = { (d: Any?, tz: Any?) -> AccountExitDiff? in
        var j: [String: Any] = ["id": macc, "tool": "claude", "name": "a", "tz_diff": d ?? NSNull()]
        if let tz { j["tz"] = tz }
        return AccountStatus(json: j)?.exitDiff
    }
    let said = "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上"
    check(diff(["t": said], false) == AccountExitDiff(text: said) && diff(["t": said, "muted": true], true) == AccountExitDiff(text: said, muted: true)
          && diff(["t": said, "muted": 1], false)?.muted == false && diff(["t": ""], false) == nil && diff(said, false) == nil
          && diff(nil, false) == nil && diff(["t": said], nil) == nil,
          "账号的 tz_diff：有话的才认，muted 是 true 才算不再问；没有开关的不要")
}
// Team 不再给、还没定删除还是保留：MANAGE（cca team dropped delete|keep|park），账号的状态里的 dropped（status.rs 的 doc_for：只给能远程管理的手机）
check(mp(.teamDropped(account: macc, choice: .delete(granted: false))) == #"{"v":1,"op":"team_rm","a":"0011223344556677"}"#
      && mp(.teamDropped(account: macc, choice: .delete(granted: true))) == #"{"v":1,"op":"team_rm","a":"0011223344556677","g":"dropped_delete"}"#
      && mp(.teamDropped(account: macc, choice: .keep)) == #"{"v":1,"op":"team_keep","a":"0011223344556677"}"#
      && mp(.teamDropped(account: macc, choice: .park)) == #"{"v":1,"op":"team_park","a":"0011223344556677"}"#
      && mp(.teamDropped(account: "8899AABBCCDDEEFF", choice: .delete(granted: true))) == nil && mp(.teamDropped(account: "x", choice: .keep)) == nil,
      "MANAGE：Team 不再给的账号删除（同意了带 g）、保留、移出账号列表（编号不对的不发）")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"consent","item":"dropped_delete","title":"删除账号","question":"删除 Claude 账号 a？","detail":"会退出登录"}"#))
      == .consent(item: "dropped_delete", title: "删除账号", question: "删除 Claude 账号 a？", detail: "会退出登录", scope: ""),
      "MANAGED：删除要先同意（dropped_delete）：照电脑上的 cca 问的那几句")
do {
    let row = { (d: Any?) -> AccountStatus? in
        var j: [String: Any] = ["id": macc, "tool": "claude", "name": "a"]
        if let d { j["dropped"] = d }
        return AccountStatus(json: j)
    }
    check(row(["id": "1234567890abcdef", "name": " 书房\u{7}组 "])?.dropped == AccountDropped(id: "1234567890abcdef", name: "书房组")
          && row(["id": "1234567890abcdef"])?.dropped == AccountDropped(id: "1234567890abcdef")
          && row(["id": "1234567890abcdef", "del": true])?.dropped == AccountDropped(id: "1234567890abcdef", canDelete: true)
          && row(["id": "1234567890abcdef", "del": 1])?.dropped?.canDelete == false && row(["id": "1234567890abcdef", "del": "true"])?.dropped?.canDelete == false
          && row(["id": "1234567890ABCDEF"])?.dropped == nil && row(["name": "x"])?.dropped == nil && row(true)?.dropped == nil
          && row(nil)?.dropped == nil,
          "账号的 dropped：编号对的才认（名字清理过，没有名字是 nil；del 是 true 才算能删除）；没有、样子不对的是 nil")
}
// 账号浏览器的资料：MANAGE（cca browser backup|restore），账号的状态里的 browser（status.rs 的 browser_of：只给能远程管理的手机、能备份的账号）
check(mp(.browserBackup(account: macc)) == #"{"v":1,"op":"browser_backup","a":"0011223344556677"}"#
      && mp(.browserRestore(account: macc, backup: "20261216-121459", granted: false))
        == #"{"v":1,"op":"browser_restore","a":"0011223344556677","b":"20261216-121459"}"#
      && mp(.browserRestore(account: macc, backup: "20261216-121459-2", granted: true))
        == #"{"v":1,"op":"browser_restore","a":"0011223344556677","b":"20261216-121459-2","g":"browser_restore"}"#
      && mp(.browserBackup(account: "8899AABBCCDDEEFF")) == nil && mp(.browserRestore(account: "x", backup: "20261216-121459", granted: false)) == nil
      && mp(.browserRestore(account: macc, backup: "latest", granted: false)) == nil
      && mp(.browserRestore(account: macc, backup: "20261216-121459-1234", granted: false)) == nil
      && mp(.browserRestore(account: macc, backup: "2026121a-121459", granted: false)) == nil
      && mp(.browserRestore(account: macc, backup: "20261216-121459-", granted: false)) == nil
      && mp(.browserRestore(account: macc, backup: "20261216:121459", granted: false)) == nil,
      "MANAGE：备份、恢复浏览器的资料（同意了带 g；编号、备份的编号不对的不发）")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"consent","item":"browser_restore","title":"恢复 a 的浏览器资料","question":"用 2026-12-16 12:14 的这份手动备份（554 B）换掉 a 现在的浏览器资料吗？","detail":"现在的先自动备份一份"}"#))
      == .consent(item: "browser_restore", title: "恢复 a 的浏览器资料", question: "用 2026-12-16 12:14 的这份手动备份（554 B）换掉 a 现在的浏览器资料吗？",
                  detail: "现在的先自动备份一份", scope: ""),
      "MANAGED：恢复浏览器的资料要先同意（browser_restore）：照电脑上的 cca 问的那几句")
check(mp(.browserConfig(account: macc, team: true, granted: false)) == #"{"v":1,"op":"browser_config","a":"0011223344556677","b":"team"}"#
      && mp(.browserConfig(account: macc, team: false, granted: true)) == #"{"v":1,"op":"browser_config","a":"0011223344556677","b":"own","g":"browser_config"}"#
      && mp(.browserConfig(account: "x", team: true, granted: false)) == nil,
      "MANAGE：浏览器改用 Team 定的配置、换回电脑自己的（同意了带 g；编号不对的不发）")
check(mp(.browserPick(account: macc, model: "apple-m4-mbp14", os: "27.3.0", granted: false))
        == #"{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"apple-m4-mbp14","os":"27.3.0"}"#
      && mp(.browserPick(account: macc, model: "apple-m4-mbp14", os: "27.3.0", granted: true))
        == #"{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"apple-m4-mbp14","os":"27.3.0","g":"browser_config"}"#
      && mp(.browserPick(account: "x", model: "apple-m4-mbp14", os: "27.3.0", granted: false)) == nil
      && mp(.browserPick(account: macc, model: "Apple M4", os: "27.3.0", granted: false)) == nil && mp(.browserPick(account: macc, model: "-m4", os: "27.3.0", granted: false)) == nil
      && mp(.browserPick(account: macc, model: "", os: "27.3.0", granted: false)) == nil && mp(.browserPick(account: macc, model: "apple-m4-mbp14", os: "最新的", granted: false)) == nil
      && mp(.browserPick(account: macc, model: "apple-m4-mbp14", os: "", granted: false)) == nil
      && mp(.browserPick(account: macc, model: "apple-m4-mbp14", os: "26.123456789.1234", granted: false)) == nil
      && mp(.browserPick(account: macc, model: "host", os: "", granted: false)) == #"{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"host"}"#
      && mp(.browserPick(account: macc, model: "host", os: "", granted: true)) == #"{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"host","g":"browser_config"}"#
      && mp(.browserPick(account: macc, model: "host", os: "27.3.0", granted: false)) == nil,
      "MANAGE：给浏览器指定机型和系统（同意了带 g；编号、机型、系统的样子不对的不发；用那台电脑的真实硬件 host 的不带系统）")
check(mp(.browserKernel(account: macc, on: true)) == #"{"v":1,"op":"browser_kernel","a":"0011223344556677","on":true}"#
      && mp(.browserKernel(account: macc, on: false)) == #"{"v":1,"op":"browser_kernel","a":"0011223344556677","on":false}"#
      && mp(.browserKernel(account: "x", on: false)) == nil,
      "MANAGE：浏览器跟不跟着自动更新内核（编号不对的不发）")
check(mp(.browserSync(account: macc, on: false)) == #"{"v":1,"op":"browser_sync","a":"0011223344556677","on":false}"#
      && mp(.browserSync(account: nil, on: true)) == #"{"v":1,"op":"browser_sync","on":true}"#
      && mp(.browserSync(account: "x", on: true)) == nil && mp(.browserSync(account: "", on: true)) == nil
      && mp(.browserBackupAll) == #"{"v":1,"op":"browser_backup_all"}"# && mp(.browserSyncNow(account: nil)) == #"{"v":1,"op":"browser_sync_now"}"#
      && mp(.browserSyncNow(account: macc)) == #"{"v":1,"op":"browser_sync_now","a":"0011223344556677"}"#
      && mp(.browserSyncNow(account: "x")) == nil && mp(.browserSyncNow(account: "")) == nil,
      "MANAGE：浏览器和云端自动同步、现在就同步（一个账号的，或者看得到的一起；编号不对的不发）、一键备份")
do {
    let row = { (b: Any?) -> AccountStatus? in
        var j: [String: Any] = ["id": macc, "tool": "claude", "name": "a"]
        if let b { j["browser"] = b }
        return AccountStatus(json: j)
    }
    let full: [String: Any] = [
        "id": "9f2c41d07ab35e68", "chip": " Apple M4\u{7} ", "made": 1794041000, "dev": " mini\u{7} ", "used": true, "keep": 5,
        "from": ["dev": "mac-air", "made": 1793900000, "at": 1794000000],
        "backups": [["id": "20261216-121459", "at": 1794100499, "size": 1014784], ["id": "20261217-090000", "at": 1794171600, "size": 2048, "auto": "restore"],
                    ["id": "../x", "at": 1794200000, "size": 1], ["id": "20261216-121459-2", "size": 1]],
    ]
    let want = AccountBrowser(id: "9f2c41d07ab35e68", chip: "Apple M4", createdEpoch: 1794041000, device: "mini",
                              from: .init(device: "mac-air", madeEpoch: 1793900000, atEpoch: 1794000000), used: true, keep: 5,
                              backups: [.init(id: "20261217-090000", atEpoch: 1794171600, size: 2048, auto: "restore"),
                                        .init(id: "20261216-121459", atEpoch: 1794100499, size: 1014784)])
    check(row(full)?.browser == want && row(["keep": 5, "backups": [Any]()])?.browser == AccountBrowser()
          && row(["id": "9F2C41D07AB35E68"])?.browser?.id == nil && row(nil)?.browser == nil && row(true)?.browser == nil,
          "账号的 browser：编号对的才认（设备名清理过），备份的编号不是 cca 的样子、没有时间的不要，最新的在前；没有、不是对象的是 nil")
    let cfg: [String: Any] = ["keep": 5, "backups": [Any](), "need": "slot", "hw": " MacBook Air 13\" · Apple M3\u{7} ", "cfg": "differs", "rev": 2,
                              "hwt": "MacBook Pro 14\" · Apple M4 Pro", "own": true]
    check(row(cfg)?.browser == AccountBrowser(need: "slot", hardware: "MacBook Air 13\" · Apple M3", config: "differs", revision: 2,
                                              teamHardware: "MacBook Pro 14\" · Apple M4 Pro", ownKept: true)
          && row(["rev": 0, "own": "yes", "need": 3, "hw": "", "chrome": 1, "real": 1])?.browser == AccountBrowser()
          && row(["chrome": true, "hw": "Google Chrome"])?.browser == AccountBrowser(chrome: true, hardware: "Google Chrome")
          && row(["hw": "真实硬件", "real": true])?.browser == AccountBrowser(hardware: "真实硬件", real: true),
          "账号的 browser：还差哪一步、网站看到的是什么样的电脑（是不是那台电脑的真实硬件）、和 Team 定的对得怎样、用的是不是电脑上的 Google Chrome（清理过；样子不对的当没有）")
    check(row(["pick": ["m": "apple-m3-air13", "os": "15.6.1", "team": true], "ker": ["v": " 159.0.8154.108-cca.2\u{7}", "auto": false, "new": "159.0.8154.108-cca.3"]])?.browser
            == AccountBrowser(pick: .init(model: "apple-m3-air13", os: "15.6.1", team: true),
                              kernel: .init(version: "159.0.8154.108-cca.2", auto: false, newer: "159.0.8154.108-cca.3"))
          && row(["pick": [String: Any](), "ker": ["v": "1.0"]])?.browser == AccountBrowser(pick: .init(), kernel: .init(version: "1.0", auto: true))
          && row(["pick": ["m": "Apple M3", "os": "Sonoma", "team": 1], "ker": ["auto": false]])?.browser == AccountBrowser(pick: .init())
          && row(["pick": true, "ker": "1.0"])?.browser == AccountBrowser(),
          "账号的 browser：能指定机型和系统的现在是哪一个、改的是不是 Team 定的，用哪一版内核、跟不跟着自动更新（没写跟不跟着的算跟着；样子不对的当没有）")
    check(row(["sync": ["on": true, "why": " 连不上…\u{7}"]])?.browser == AccountBrowser(sync: .init(on: true, why: "连不上…"))
          && row(["sync": ["on": false, "why": ""]])?.browser == AccountBrowser(sync: .init(on: false))
          && row(["sync": ["on": 1]])?.browser == AccountBrowser() && row(["sync": ["why": "x"]])?.browser == AccountBrowser() && row(["sync": true])?.browser == AccountBrowser()
          && row(["owner": false])?.browser == AccountBrowser(backsUp: false) && row(["owner": true])?.browser == AccountBrowser() && row(["owner": 0])?.browser == AccountBrowser(),
          "账号的 browser：和云端自动同步开没开、上次为什么没存上（清理过；没说开没开的、样子不对的当没有），电脑给不给它备份（owner：没说、样子不对的算给）")
}
do {
    let status = { (m: Any?) -> HostStatus? in
        var j: [String: Any] = ["v": 1, "machine": "m", "accounts": [Any](), "at": 1]
        if let m { j["browser_macs"] = m }
        return HostStatus(json: j, age: 0, received: 1)
    }
    let m = status(["models": [["id": "apple-m4-mbp14", "name": " MacBook Pro 14\" · Apple M4\u{7} ", "from": 0], ["id": "apple-m6-mini", "name": "Mac mini · Apple M6", "from": 2],
                               ["id": "apple-m6-mini", "name": "重复的", "from": 0], ["id": "Apple M9", "name": "编号不对", "from": 0], ["id": "x", "name": "", "from": 0],
                               ["id": "y", "name": "装不上", "from": 3], ["id": "z", "name": "没说从哪个起"]],
                    "systems": ["15.2.0", "26.4.1", "27.0.0", "Tahoe", "28.0.0"], "host": " Apple M4 · 10 核 · macOS 26.7.4\u{7} "])?.macs
    check(m == HostMacs(models: [.init(id: "apple-m4-mbp14", name: "MacBook Pro 14\" · Apple M4", from: 0), .init(id: "apple-m6-mini", name: "Mac mini · Apple M6", from: 2)],
                        systems: ["15.2.0", "26.4.1", "27.0.0"], host: "Apple M4 · 10 核 · macOS 26.7.4")
          && status(nil)?.macs == nil && status(["models": [Any](), "systems": ["15.2.0"]])?.macs == nil && status(["models": [["id": "a", "name": "a", "from": 0]]])?.macs == nil
          && status(["models": [["id": "a", "name": "a", "from": 0]], "systems": ["15.2.0"], "host": ""])?.macs?.host == nil,
          "能指定的机型和系统（browser_macs）：样子不对的、重复的、一个系统都装不上的机型不要，系统认到头一个样子不对的为止；一款都没有、旧版的宿主是 nil；"
            + "能选那台电脑的真实硬件的带着它给人看的那一行（清理过，空的、旧版的宿主是 nil）")
    let all = { (x: Any?) -> Bool? in
        var j: [String: Any] = ["v": 1, "machine": "m", "accounts": [Any](), "at": 1]
        if let x { j["browser_all"] = x }
        return HostStatus(json: j, age: 0, received: 1)?.browserAll
    }
    let syncNow = { (x: Any?) -> Bool? in
        var j: [String: Any] = ["v": 1, "machine": "m", "accounts": [Any](), "at": 1]
        if let x { j["browser_now"] = x }
        return HostStatus(json: j, age: 0, received: 1)?.browserNow
    }
    let syncOne = { (x: Any?) -> Bool? in
        var j: [String: Any] = ["v": 1, "machine": "m", "accounts": [Any](), "at": 1, "browser_now": true]
        if let x { j["browser_now_one"] = x }
        return HostStatus(json: j, age: 0, received: 1)?.browserNowOne
    }
    check(all(true) == true && all(false) == false && all(1) == false && all(nil) == false
          && syncNow(true) == true && syncNow(false) == false && syncNow(1) == false && syncNow(nil) == false
          && syncOne(true) == true && syncOne(false) == false && syncOne(1) == false && syncOne(nil) == false,
          "那台电脑能一键备份、一起开关自动同步（browser_all），备份、同步分开（browser_now），能只同步一个账号（browser_now_one）：旧版的宿主不给是 false")
    check(m?.systems(for: "apple-m4-mbp14") == ["27.0.0", "26.4.1", "15.2.0"] && m?.systems(for: "apple-m6-mini") == ["27.0.0"] && m?.systems(for: "x") == []
          && m?.systems(for: nil) == [] && m?.system(for: "apple-m4-mbp14", now: "26.4.1") == "26.4.1" && m?.system(for: "apple-m6-mini", now: "26.4.1") == "27.0.0"
          && m?.system(for: "apple-m4-mbp14", now: nil) == "27.0.0" && m?.system(for: "apple-m4-mbp14", now: "14.0.0") == "27.0.0"
          && m?.system(for: "x", now: "26.4.1") == nil && m?.systems(for: HostMacs.hostID) == [] && m?.system(for: HostMacs.hostID, now: "26.4.1") == nil,
          "一款装得上的系统新的在前；换机型时现在的系统装得上就还是它，不然是这一款装得上的最新一版；真实硬件不选系统")
}
do {
    let team = { (p: Any?) -> HostTeam? in
        var j: [String: Any] = ["name": "T", "role": "member", "state": "ok"]
        if let p { j["plan"] = p }
        return HostTeam(json: j)
    }
    let p = team(["id": "max", "label": " Max\u{7}", "tier": "advanced", "used": 12, "max": 200, "exp": 1825578000, "expired": true,
                  "then": " Pro\u{7}"])?.plan
    check(p?.id == "max" && p?.label == "Max" && p?.tier == "advanced" && p?.used == 12 && p?.max == 200 && p?.expiresEpoch == 1825578000
          && p?.expired == true && p?.paid == true && p?.laterLabel == "Pro"
          && team(["id": "free", "used": -1])?.plan.map { [$0.label, "\($0.used)", "\($0.paid)", $0.laterLabel ?? "-"] } == ["Free", "0", "false", "-"]
          && team(["label": "Pro"])?.plan == nil && team(nil)?.plan == nil && team("pro")?.plan == nil,
          "Team 的 plan（浏览器服务是哪一档）：没有名字的照编号写，数不能是负的；没有编号、不是对象的是 nil")
}
// 模型检测：MANAGE（cca fingerprint 账号），账号的状态里的 fp（结论，哪台手机都给）、fp_can（status.rs 的 doc_for：只给能远程管理的手机）
check(mp(.fingerprint(account: macc)) == #"{"v":1,"op":"fingerprint","a":"0011223344556677"}"#
      && mp(.fingerprint(account: "8899AABBCCDDEEFF")) == nil && mp(.fingerprint(account: "x")) == nil,
      "MANAGE：检测模型（编号不对的不发）")
check(mp(.fpThreshold(tool: "claude", percent: 70)) == #"{"v":1,"op":"fp_threshold","k":"claude","p":70}"#
      && mp(.fpThreshold(tool: "agy", percent: 1)) == #"{"v":1,"op":"fp_threshold","k":"agy","p":1}"#
      && mp(.fpThreshold(tool: "codex", percent: 99)) == #"{"v":1,"op":"fp_threshold","k":"codex","p":99}"#
      && mp(.fpThreshold(tool: "codex", percent: 0)) == nil && mp(.fpThreshold(tool: "codex", percent: 100)) == nil
      && mp(.fpThreshold(tool: "gemini", percent: 60)) == nil,
      "MANAGE：改模型检测的阈值（工具不认得、不在 1～99 的不发）")
check(mp(.sessionLimit(key: "max", value: 5)) == #"{"v":1,"op":"session_limit","i":"max","x":5}"#
      && mp(.sessionLimit(key: "claude_max", value: 3)) == #"{"v":1,"op":"session_limit","i":"claude_max","x":3}"#
      && mp(.sessionLimit(key: "global", value: 0)) == #"{"v":1,"op":"session_limit","i":"global","x":0}"#
      && mp(.sessionLimit(key: "global", value: 999)) == #"{"v":1,"op":"session_limit","i":"global","x":999}"#
      && mp(.sessionLimit(key: "max", value: -1)) == nil && mp(.sessionLimit(key: "max", value: 1000)) == nil
      && mp(.sessionLimit(key: "smooth", value: 1)) == nil && mp(.sessionLimit(key: "", value: 1)) == nil && mp(.sessionLimit(key: "claude_", value: 1)) == nil,
      "MANAGE：改会话限制（不认得的项、不在 0～999 的不发）")
check(mp(.reviewer(account: macc)) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677"}"#
      && mp(.reviewer(account: nil)) == #"{"v":1,"op":"reviewer","on":false}"# && mp(.reviewer(account: "")) == nil && mp(.reviewer(account: "x")) == nil,
      "MANAGE：换并行评审的账号、关掉（编号不对的不发，不当成关掉）")
check(mp(.reviewerKnob(account: macc, .model("gpt-6.2-sol"))) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","m":"gpt-6.2-sol"}"#
      && mp(.reviewerKnob(account: macc, .effort(nil))) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","e":"default"}"#
      && mp(.reviewerKnob(account: macc, .fast(false))) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","f":false}"#
      && mp(.reviewerKnob(account: macc, .fast(nil))) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","f":"default"}"#
      && mp(.reviewerKnob(account: "x", .fast(true))) == nil && mp(.reviewerKnob(account: macc, .model("--json"))) == nil
      && mp(.reviewerKnob(account: macc, .model("a b"))) == nil && mp(.reviewerKnob(account: macc, .effort("HIGH"))) == nil,
      "MANAGE：换评审的模型、思考强度、快速模式（编号不对、名字发不了的不发）")
// 三种工具的会话各请谁评审（宿主的 reviewers，status.rs 的 reviewer_of；MANAGE 的 reviewer 带 `t`：ops.rs 的 Op::parse）
check(mp(.reviewer(account: macc, tool: "codex")) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","t":"codex"}"#
      && mp(.reviewer(account: nil, tool: "agy")) == #"{"v":1,"op":"reviewer","on":false,"t":"agy"}"#
      && mp(.reviewer(account: macc, tool: "claude")) == mp(.reviewer(account: macc)) && mp(.reviewer(account: nil, tool: "claude")) == mp(.reviewer(account: nil))
      && mp(.reviewer(account: macc, tool: "gemini")) == nil && mp(.reviewer(account: nil, tool: "")) == nil
      && mp(.reviewerKnob(account: macc, .model("opus"), tool: "agy")) == #"{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","t":"agy","m":"opus"}"#
      && mp(.reviewerKnob(account: macc, .fast(true), tool: "x")) == nil,
      "MANAGE：哪种工具的会话（Claude Code 的不写 t，和以前一样；认不得的不发）")
check(HostReviewer.tools == HostReviewer.tools(reviewing: "claude") && HostReviewer.tools(reviewing: "codex") == ["claude", "agy"]
      && HostReviewer.tools(reviewing: "agy") == ["claude", "codex"] && HostReviewer.tools(reviewing: "gemini") == []
      && HostReviewer(json: ["on": true, "tool": "claude", "id": macc], reviewing: "codex") == .account(tool: "claude", id: macc)
      && HostReviewer(json: ["on": true, "tool": "agy", "gone": true], reviewing: "codex") == .gone(tool: "agy")
      && HostReviewer(json: ["on": true, "tool": "codex", "id": macc], reviewing: "codex") == nil
      && HostReviewer(json: ["on": true, "tool": "agy", "id": macc], reviewing: "agy") == nil,
      "能当评审的是另外两种工具：评不了自己这一种的会话")
let rnow = 1_800_000_000.0
let rvs = HostStatus(json: ["v": 1, "reviewer": ["on": true, "tool": "codex", "id": macc],
                            "reviewers": ["agy": ["on": true, "tool": "claude", "id": macc2, "model": "opus",
                                                  "choices": ["models": ["opus", "sonnet"], "efforts": ["high"], "fast": true]],
                                          "claude": ["on": true, "tool": "codex", "id": macc], "codex": ["on": false], "gemini": ["on": false]]],
                     age: 0, received: rnow)
check(rvs?.reviewers.map(\.tool) == ["claude", "codex", "agy"] && rvs?.reviewers.first?.reviewer == .account(tool: "codex", id: macc)
      && rvs?.reviewers[1].reviewer == .off && rvs?.reviewers[2].reviewer == .account(tool: "claude", id: macc2)
      && rvs?.reviewers[2].knobs?.models == ["opus", "sonnet"] && rvs?.reviewers[2].knobs?.now.model == "opus" && rvs?.reviewers.first?.knobs == nil
      && rvs?.reviewerBlocks == rvs?.reviewers && rvs?.reviewer == .account(tool: "codex", id: macc),
      "三种工具的会话各请谁：照 claude、codex、agy 的先后，认不得的工具不要：\(String(describing: rvs?.reviewers))")
let rvsOdd = HostStatus(json: ["v": 1, "reviewers": ["codex": ["on": true, "tool": "codex", "id": macc], "agy": "x", "claude": ["on": true]]],
                        age: 0, received: rnow)
let rvsOld = HostStatus(json: ["v": 1, "reviewer": ["on": true, "tool": "agy", "hidden": true]], age: 0, received: rnow)
check(rvsOdd?.reviewers == [] && rvsOdd?.reviewerBlocks == [] && HostStatus(json: ["v": 1, "reviewers": "x"], age: 0, received: rnow)?.reviewers == []
      && rvsOld?.reviewers == [] && rvsOld?.reviewerBlocks == [HostToolReviewer(tool: "claude", reviewer: .hidden(tool: "agy"))]
      && rvsOld?.reviewPerSession == false
      && HostStatus(json: ["v": 1], age: 0, received: rnow)?.reviewerBlocks == []
      && HostToolReviewer(tool: "codex", reviewer: .hidden(tool: "agy"), knobs: rvs?.reviewers[2].knobs).knobs == nil,
      "三种工具的会话各请谁：评自己这一种的、坏的那一项不要；旧版的宿主只有 Claude Code 的会话那一块；看不到的账号没有模型")
let toolReviews = HostReview.list(json: [
    [String(repeating: "c", count: 16), NSNull(), "修登录", "~/w", rnow - 5, [["claude", macc2, NSNull(), "opus", "high", 0, 1, 0, [[rnow - 5, "o", 0, 0]]]], "codex"],
    [NSNull(), "旧的", NSNull(), NSNull(), rnow - 9, [["codex", NSNull(), NSNull(), NSNull(), NSNull(), 0, 1, 0, [Any]()]], 7],
    [NSNull(), "空的", NSNull(), NSNull(), rnow - 9, [["agy", NSNull(), NSNull(), NSNull(), NSNull(), 0, 1, 0, [Any]()]], " "],
    [NSNull(), "以前的", NSNull(), NSNull(), rnow - 9, [["agy", NSNull(), NSNull(), NSNull(), NSNull(), 0, 1, 0, [Any]()]]],
] as [Any])
check(toolReviews.map(\.tool) == ["codex", "claude", "claude", "claude"] && toolReviews.first?.by.first?.tool == "claude"
      && toolReviews.first?.by.first?.account == macc2 && toolReviews.first?.account == String(repeating: "c", count: 16),
      "评过的会话是哪种工具的（第 7 样；不是字、空的、没写的是 Claude Code 的），评审可以是 Claude：\(toolReviews.map(\.tool))")
// 代理中转（Relay.swift；辅助程序 ops.rs 的 Op::Relay）
check(mp(.relayUse(place: .router, relay: "9e6c92")) == #"{"v":1,"op":"relay","w":"router","n":"9e6c92"}"#
      && mp(.relayUse(place: .local, relay: HostRelay.direct)) == #"{"v":1,"op":"relay","w":"local","n":"direct"}"#
      && mp(.relayPrefer(place: .local)) == #"{"v":1,"op":"relay_prefer","w":"local"}"#
      && mp(.relaySpeed(place: .local, relay: "9e6c92")) == #"{"v":1,"op":"relay_speed","w":"local","n":"9e6c92"}"#
      && mp(.relayIPs(place: .router, relay: "9e6c92", ips: ["192.0.2.1", "2001:db8::1"]))
        == #"{"v":1,"op":"relay_ip","w":"router","n":"9e6c92","ips":["192.0.2.1","2001:db8::1"]}"#
      && mp(.relayIPs(place: .router, relay: "9e6c92", ips: [])) == #"{"v":1,"op":"relay_ip","w":"router","n":"9e6c92","ips":[]}"#
      && mp(.relayTest(place: .router)) == #"{"v":1,"op":"relay_test","w":"router"}"#
      && mp(.relayUse(place: .router, relay: "SG-CF")) == nil && mp(.relayUse(place: .router, relay: "9E6C92")) == nil
      && mp(.relaySpeed(place: .router, relay: HostRelay.direct)) == nil && mp(.relayIPs(place: .router, relay: "x", ips: [])) == nil
      && mp(.relayIPs(place: .router, relay: "9e6c92", ips: ["relay.example.com"])) == nil
      && mp(.relayIPs(place: .router, relay: "9e6c92", ips: (1...11).map { "192.0.2.\($0)" })) == nil,
      "MANAGE：代理中转（换、优先用这个 Team 的、测速、填优选 IP、测延迟；代号不对的、不是 IP 地址的、多于 10 个的不发）")
check(ManageWait.timeout(.relaySpeed(place: .local, relay: "9e6c92")) == 90 && ManageWait.timeout(.relayTest(place: .local)) == 90
      && ManageWait.timeout(.relayUse(place: .local, relay: "9e6c92")) == 30 && ManageWait.timeout(.cost) == 30,
      "测速、测延迟多等一会儿：没测成的原因、测出来的延迟只在回话里")
// 不是 IP 地址的例子都用写文档的地址段（和 Android 的 KitTests 一样：那边的源码里不能有像真实地址的四段数字），组播的没有写文档用的，拼出来
check(HostRelay.ips("192.0.2.1 192.0.2.2，2001:db8::1、192.0.2.1\n") == ["192.0.2.1", "192.0.2.2", "2001:db8::1"] && HostRelay.ips(" ") == []
      && HostRelay.ips("::1;192.0.2.9") == ["::1", "192.0.2.9"] && HostRelay.ips("1:2:3:4:5:6:7:8") == ["1:2:3:4:5:6:7:8"]
      && ["192.0.2", "192.0.2.1.5", "192.0.2.01", "192.0.2.256", "192.0.2.x", "example.com", "0.0.0.0", [224, 0, 0, 1].map { String($0) }.joined(separator: "."),
          "1:2", ":::", "1::2::3", "12345::", "::", "ff02::1", "fe80::1%en0", "1:2:3:4:5:6:7:8:9", "1::2:3:4:5:6:7:8", "192.0.2.1 x"].allSatisfy { HostRelay.ips($0) == nil }
      && HostRelay.ips((1...10).map { "192.0.2.\($0)" }.joined(separator: ","))?.count == 10
      && HostRelay.ips((1...11).map { "192.0.2.\($0)" }.joined(separator: ",")) == nil,
      "优选 IP 的写法（空格、逗号、顿号隔开，重复的只留一个；有一个不是 IP 地址、多于 10 个时不认）")
// 多账号协作的看板、判别器的偏好表（Board.swift；辅助程序 ops.rs 的 Op::parse、swarm_reply）
let swid = "0123456789abcdef"
check(mp(.swarmBoard(swarm: swid, since: nil, entry: nil)) == #"{"v":1,"op":"swarm_board","w":"0123456789abcdef"}"#
      && mp(.swarmBoard(swarm: swid, since: 12, entry: nil)) == #"{"v":1,"op":"swarm_board","w":"0123456789abcdef","f":12}"#
      && mp(.swarmBoard(swarm: swid, since: 0, entry: 3)) == #"{"v":1,"op":"swarm_board","w":"0123456789abcdef","f":0,"e":3}"#
      && mp(.swarmBoard(swarm: swid, since: -1, entry: nil)) == nil && mp(.swarmBoard(swarm: swid, since: nil, entry: 0)) == nil
      && mp(.swarmBoard(swarm: "0123456789ABCDEF", since: nil, entry: nil)) == nil && mp(.swarmBoard(swarm: "x", since: nil, entry: nil)) == nil,
      "MANAGE：要看板（协作的编号不对、since 小于 0、entry 不是正数的不发）")
check(mp(.swarmRoute(.show)) == #"{"v":1,"op":"swarm_route"}"#
      && mp(.swarmRoute(.set(kind: "code", models: ["claude:fable", "agy:gemini-4-carbon"])))
        == #"{"v":1,"op":"swarm_route","c":"code","ms":["claude:fable","agy:gemini-4-carbon"]}"#
      && mp(.swarmRoute(.set(kind: "review", models: []))) == #"{"v":1,"op":"swarm_route","c":"review","ms":[]}"#
      && mp(.swarmRoute(.reset)) == #"{"v":1,"op":"swarm_route","r":true}"#
      && mp(.swarmRoute(.set(kind: "poetry", models: []))) == nil
      && mp(.swarmRoute(.set(kind: "code", models: ["claude:fable", "claude:fable"]))) == nil
      && mp(.swarmRoute(.set(kind: "code", models: (1...9).map { "codex:m\($0)" }))) == nil
      && mp(.swarmRoute(.set(kind: "code", models: ["gemini:x"]))) == nil && mp(.swarmRoute(.set(kind: "code", models: ["claude:-x"]))) == nil
      && mp(.swarmRoute(.set(kind: "code", models: ["claude:a,b"]))) == nil && mp(.swarmRoute(.set(kind: "code", models: ["fable"]))) == nil,
      "MANAGE：判别器的偏好表（看、改一类、回到默认的；类不认得、模型重复、多于 8 个、工具不认得、模型名用不了的不发）")
let boardReply = #"{"v":1,"ok":true,"board":{"version":1,"kind":"swarm_board","id":"0123456789abcdef","latest":7,"more":2,"entries":["#
    + #"{"n":3,"at_epoch":1794000300.5,"by":"w1","tool":"codex","model":"gpt-6.2-sol","kind":"result","to":"","text":" 做完了\u0007 ","full":true,"#
    + #""who":"w1（Codex · gpt-6.2-sol）","full_text":"全文"},"#
    + #"{"n":2,"at_epoch":1e12,"by":"lead","tool":"claude","model":"","kind":"task","to":"w1","text":"派活","full":"yes","who":""},"#
    + #"{"n":2,"at_epoch":5,"by":"dup","kind":"post","text":"重复的编号"},{"n":0,"by":"lead","kind":"post","text":"编号不对"},"#
    + #"{"n":4,"at_epoch":"x","by":"lead","kind":"weird","text":"认不出的种类当留言"}]}}"#
check(SwarmReply.parse(Bytes(utf8: boardReply)) == .board(SwarmBoard(latest: 7, more: 2, entries: [
          BoardEntry(n: 2, at: 0, by: "lead", tool: "claude", kind: .task, to: "w1", text: "派活"),
          BoardEntry(n: 3, at: 1794000300.5, by: "w1", tool: "codex", model: "gpt-6.2-sol", kind: .result, text: "做完了", full: true,
                     who: "w1（Codex · gpt-6.2-sol）"),
          BoardEntry(n: 4, at: 0, by: "lead", kind: .post, text: "认不出的种类当留言"),
      ])),
      "MANAGED：看板（照编号排；编号不是正整数、重复的不要，时间不在 0～1e11 里是 0，认不出的种类当留言，字清理过，看板里不带全文）")
let entryReply = #"{"v":1,"ok":true,"entry":{"n":3,"at_epoch":1794000300.5,"by":"w1","tool":"codex","model":"gpt-6.2-sol","kind":"result","#
    + #""to":"","text":"做完了","full":true,"who":"w1（Codex · gpt-6.2-sol）","full_text":"  摘要\r\n\r\n- a\u0007.rs\r- b\u202e.rs\t(改)\n  "}}"#
check(SwarmReply.parse(Bytes(utf8: entryReply)) == .entry(BoardEntry(n: 3, at: 1794000300.5, by: "w1", tool: "codex", model: "gpt-6.2-sol", kind: .result,
                                                                     text: "做完了", full: true, who: "w1（Codex · gpt-6.2-sol）",
                                                                     fullText: "摘要\n\n- a.rs\n- b.rs\t(改)"))
      && cleanLines("x", 0) == "" && cleanLines(5, 10) == "" && cleanLines("一二三四", 2) == "一二",
      "MANAGED：一条的全文（换行、tab 留着，\\r\\n、\\r 当换行，控制字符、双向控制字符去掉，按字数截、两头的空白去掉）")
let routeReply = #"{"v":1,"ok":true,"route":{"version":1,"kind":"swarm_route","custom":true,"default_since":"2026-12-10","judge":false,"kinds":["#
    + #"{"kind":"text","text":"纯文字","models":[{"tool":"agy","model":"gemini-4-carbon","label":"Antigravity · Gemini 4 Carbon"}]},"#
    + #"{"kind":"code","text":"改代码","models":[{"tool":"claude","model":"fable","label":"Claude Code · Fable"},"#
    + #"{"tool":"claude","model":"fable","label":"重复"},{"tool":"gemini","model":"x"},{"tool":"codex","model":"-x"}]},"#
    + #"{"kind":"poetry","text":"x","models":[]}],"#
    + #""choices":[{"tool":"claude","model":"fable","label":"Claude Code · Fable"},{"tool":"agy","model":"gemini-4-carbon","label":""}]}}"#
let fable = SwarmRouteChoice(tool: "claude", model: "fable", label: "Claude Code · Fable")!
let odd = SwarmReply.parse(Bytes(utf8: #"{"v":1,"ok":true,"route":{"default_since":"2026-1-10","judge":true,"kinds":[{"kind":"vision"}],"choices":5}}"#))
check(SwarmReply.parse(Bytes(utf8: routeReply)) == .route(SwarmRoute(custom: true, defaultSince: "2026-12-10", judge: false, kinds: [
          SwarmRouteKind(kind: "code", text: "改代码", models: [fable]),
          SwarmRouteKind(kind: "text", text: "纯文字", models: [SwarmRouteChoice(tool: "agy", model: "gemini-4-carbon", label: "Antigravity · Gemini 4 Carbon")!]),
      ], choices: [fable, SwarmRouteChoice(tool: "agy", model: "gemini-4-carbon")!]))
      && odd == .route(SwarmRoute(custom: false, defaultSince: nil, judge: true, kinds: [SwarmRouteKind(kind: "vision", text: "vision", models: [])],
                                  choices: []))
      && SwarmRouteChoice(tool: "agy", model: "gemini-4-carbon")?.label == "gemini-4-carbon",
      "MANAGED：偏好表（类照认得的先后、不认得的不要；模型重复、工具不认得、名字用不了的不要；日期样子不对的不认；没给说法的照原名）")
check(SwarmReply.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"no_swarm","text":" 没有\u001b这次协作 "}"#)) == .refused(code: "no_swarm", text: "没有这次协作")
      && SwarmReply.parse(Bytes(utf8: #"{"v":1,"ok":true}"#)) == nil && SwarmReply.parse(Bytes(utf8: #"{"v":2,"ok":true,"board":{"entries":[]}}"#)) == nil
      && SwarmReply.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"No Swarm"}"#)) == nil
      && SwarmReply.parse(Bytes(utf8: #"{"v":1,"ok":true,"board":{"latest":3}}"#)) == nil
      && SwarmReply.parse(Bytes(utf8: #"{"v":1,"ok":true,"board":{"entries":[],"latest":-4,"more":-1}}"#)) == .board(SwarmBoard(latest: 0, more: 0, entries: [])),
      "MANAGED：看板、偏好表没做（原因清理过）；样子不对的、什么都没给的不认")
check(SwarmRouteChoice.modelOK("gpt-6.2-sol") && SwarmRouteChoice.modelOK("claude-opus-5-5") && SwarmRouteChoice.modelOK(String(repeating: "a", count: 64))
      && SwarmRouteChoice.modelOK("模型") && !SwarmRouteChoice.modelOK("") && !SwarmRouteChoice.modelOK(String(repeating: "a", count: 65))
      && !SwarmRouteChoice.modelOK("-x") && !SwarmRouteChoice.modelOK(" x") && !SwarmRouteChoice.modelOK("x\u{3000}") && !SwarmRouteChoice.modelOK("a,b")
      && !SwarmRouteChoice.modelOK("a\u{7}") && !SwarmRouteChoice.modelOK("a\u{202e}b") && !SwarmRouteChoice.modelOK("a\u{ad}b")
      && !SwarmRouteChoice.modelOK("\u{feff}a") && !SwarmRouteChoice.modelOK("a\u{200b}")
      && SwarmRoute.specOK("codex:gpt-6.2-sol") && SwarmRoute.specOK("agy:a:b") && !SwarmRoute.specOK("fable") && !SwarmRoute.specOK("gemini:x")
      && !SwarmRoute.specOK("claude:"),
      "偏好表里的模型名：1～64 个字，两头没有空白，不以 - 开头，没有逗号、控制字符、双向控制字符；「工具:模型」的工具要认得")
do {
    let host = { (x: Any?) -> Int? in
        var j: [String: Any] = ["v": 1, "machine": "m"]
        if let x { j["swarm"] = x }
        return HostStatus(json: j, age: 0, received: 0)?.swarm
    }
    check(host(1) == 1 && host(2) == 2 && host(-2) == 0 && host("1") == 0 && host(1.5) == 0 && host(nil) == 0,
          "账号的状态里的 swarm（那台电脑上的 cca 能开多账号协作）：不小于 0 的整数，别的、旧版的宿主不给是 0")
}
do {
    let row = { (fp: Any?, can: Any?) -> AccountStatus? in
        var j: [String: Any] = ["id": macc, "tool": "claude", "name": "a"]
        if let fp { j["fp"] = fp }
        if let can { j["fp_can"] = can }
        return AccountStatus(json: j)
    }
    let good: [String: Any] = ["at": 1794000100, "data": "2026-11-20", "models": [
        ["series": "fable", "label": "Fable", "verdict": "ok", "valid": 3, "asked": 3, "like": "Fable", "confidence": 0.99, "top": "Claude Fable 5.2",
         "share": 0.99, "threshold": 60],
        ["series": "opus", "label": "Opus", "verdict": "downgraded", "valid": 3, "asked": 3, "like": "Sonnet", "confidence": 0.86, "tentative": true,
         "share": 0.125, "threshold": 70.4],
        ["series": "neo", "label": "\u{7}Neo ", "verdict": "zz_future", "valid": 500, "asked": -2, "note": " 新的\u{1b}结论 ", "share": 1.5, "threshold": 0],
        ["series": "bad", "verdict": "Not OK"], ["verdict": "ok"], ["series": "fable", "verdict": "ok"],
    ]]
    let f = row(good, true)?.fingerprint
    check(f?.models.map(\.series) == ["fable", "opus", "neo"] && f?.checkedEpoch == 1794000100 && f?.dataDate == "2026-11-20"
          && f?.models[0] == AccountFingerprint.Model(series: "fable", label: "Fable", verdict: "ok", valid: 3, asked: 3, like: "Fable", confidence: 0.99,
                                                       top: "Claude Fable 5.2", share: 0.99, threshold: 60)
          && f?.models[1].tentative == true && f?.alarming == true,
          "账号的 fp：每个系列的结论、像什么、把握、最像的模型；结论码不像样、没有系列、重复的系列不认")
    let neo = f?.models[2]
    check(neo?.label == "Neo" && neo?.verdict == "zz_future" && neo?.shownVerdict == "failed" && neo?.compared == false && neo?.alarming == false
          && neo?.valid == 99 && neo?.asked == 0 && neo?.note == "新的结论",
          "账号的 fp：认不出的结论照没检测成说（不提醒），个数夹在 0～99，字清理过")
    let lacking = row(["models": [["series": "fable", "label": "Fable", "verdict": "unavailable", "valid": 0, "asked": 0,
                                   "note": "Pro 套餐不含 Fable（要另外付费），不检测", "not_in_plan": "Pro"]]], nil)?.fingerprint?.models.first
    check(lacking?.shownVerdict == "unavailable" && lacking?.asked == 0 && lacking?.compared == false && lacking?.alarming == false
          && lacking?.note == "Pro 套餐不含 Fable（要另外付费），不检测",
          "账号的 fp：套餐不含、没有问的系列（not_in_plan）照账号用不了这个模型说，说明照 cca 的，不提醒")
    check(f?.models.map(\.sharePercent) == [99, 13, nil] && f?.models.map(\.threshold) == [60, 70, nil] && f?.models[1].share == 0.125
          && row(["models": [["series": "fable", "verdict": "ok", "share": "x", "threshold": 100]]], nil)?.fingerprint?.models.first.map { [$0.share == nil, $0.threshold == nil] } == [true, true],
          "账号的 fp：回答像要的模型的比例（0～1，百分之几四舍五入）、阈值（1～99，四舍五入）；不在范围里、不是数的照没有（旧版的宿主不给）")
    check(row(["models": []], nil)?.fingerprint == nil && row(["models": [["series": "x", "verdict": "BAD"]]], nil)?.fingerprint == nil
          && row(true, nil)?.fingerprint == nil && row(nil, nil)?.fingerprint == nil
          && row(["models": [["series": "fable", "verdict": "ok"]], "data": "2026-1-20", "at": "x"], nil)?.fingerprint?.dataDate == nil,
          "账号的 fp：一个系列都认不出、样子不对的是 nil（同没检测过）；参考数据的日期样子不对的不认")
    check(row(nil, true)?.fingerprintCan == true && row(nil, nil)?.fingerprintCan == false && row(nil, 1)?.fingerprintCan == false,
          "账号的 fp_can：true 才认（能请电脑检测模型）")
    let shared = row(["at": 1794000100, "by": " mini\u{7} ", "auto": true, "next": 1794007300, "models": [["series": "fable", "verdict": "ok"]]], nil)?.fingerprint
    check(shared?.by == "mini" && shared?.auto == true && shared?.nextEpoch == 1794007300
          && f?.by == nil && f?.auto == false && f?.nextEpoch == nil
          && row(["by": "", "auto": "yes", "next": "x", "models": [["series": "fable", "verdict": "ok"]]], nil)?.fingerprint.map { [$0.by == nil, !$0.auto, $0.nextEpoch == nil] } == [true, true, true],
          "账号的 fp：在哪台设备上检测的（清理过）、自动检测的、几点以后可以再检测；没有、样子不对的照没有")
    var busy: [String: Any] = ["id": macc, "tool": "claude", "name": "a"]
    busy["fpb"] = ["by": "air", "since": 1794000000, "here": true]
    check(AccountStatus(json: busy)?.fingerprintBusy == AccountFingerprintBusy(by: "air", since: 1794000000, here: true)
          && row(nil, nil)?.fingerprintBusy == nil,
          "账号的 fpb：正在检测（哪台设备、什么时候开始的、是不是就是那台电脑）；没有是 nil")
    busy["fpb"] = ["by": "mini", "since": 1794000000, "here": true, "queued": true]
    let queued = AccountStatus(json: busy)?.fingerprintBusy
    busy["fpb"] = ["by": "mini", "queued": "yes"]
    check(queued?.queued == true && queued?.here == true && AccountStatus(json: busy)?.fingerprintBusy?.queued == false,
          "账号的 fpb：还在排队（那台电脑上一次只检测一个账号）；不是 true 的照没在排队")
    busy["fpb"] = ["by": "mini", "since": 1794000000, "here": true, "queued": true, "wait_by": " air\u{7} "]
    let waitingFor = AccountStatus(json: busy)?.fingerprintBusy
    busy["fpb"] = ["by": "mini", "here": true, "wait_by": "air"]
    check(waitingFor?.waitBy == "air" && AccountStatus(json: busy)?.fingerprintBusy?.waitBy == nil,
          "账号的 fpb：排到了那台电脑、在等同一个 Team 里别的设备检测完（wait_by，清理过）；没在排队的不认")
    var why: [String: Any] = ["id": macc, "tool": "claude", "name": "a", "fp_why": "admin"]
    let adminOnly = AccountStatus(json: why)
    why["fp_why"] = 1
    check(adminOnly?.fingerprintWhy == "admin" && adminOnly?.fingerprintAdminOnly == true
          && AccountStatus(json: why)?.fingerprintWhy == nil && row(nil, nil)?.fingerprintAdminOnly == false,
          "账号的 fp_why：admin 是 Team 给的账号、那台电脑是那个 Team 的成员（只在管理员设备上检测）；没有、不是字的照没有")
}
check(ManageOp.aliasOK(String(repeating: "长", count: 64)) && ManageOp.aliasOK("") && !ManageOp.aliasOK("a\u{7f}"), "别名：64 个字以内、没有控制字符")
check(ManageOp.trimmed("\u{3000} x \n") == "x", "别名：去掉首尾的空白")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":true}"#)) == .done(text: ""), "MANAGED：做了")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":true,"text":" 2 个账号的别名改回了 Team 给的\u0007 "}"#)) == .done(text: "2 个账号的别名改回了 Team 给的"),
      "MANAGED：做了，带着 cca 说的那句（清理过）")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":true,"pending":true}"#)) == .pending, "MANAGED：开始做了")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"alias_locked","text":" 别名\u001b是 Team 定的 "}"#))
        == .refused(code: "alias_locked", text: "别名是 Team 定的"), "MANAGED：没做（原因清理过）")
let consentReply = #"{"v":1,"ok":false,"code":"consent","item":"reset_credit","title":"重置 bob 的额度","question":"现在用掉一次重置机会吗？","detail":"还剩 2 次","text":"x"}"#
check(ManageResult.parse(Bytes(utf8: consentReply)) == .consent(item: "reset_credit", title: "重置 bob 的额度", question: "现在用掉一次重置机会吗？", detail: "还剩 2 次",
                                                               scope: ""),
      "MANAGED：要先同意")
let aliasAsk = #"{"v":1,"ok":false,"code":"consent","item":"alias_reset","title":"恢复默认别名","question":"把这 1 个账号的别名改回 Team 给的？","detail":"要改的：…","s":"0123456789abcdef"}"#
check(ManageResult.parse(Bytes(utf8: aliasAsk)) == .consent(item: "alias_reset", title: "恢复默认别名", question: "把这 1 个账号的别名改回 Team 给的？",
                                                            detail: "要改的：…", scope: "0123456789abcdef"),
      "MANAGED：一起恢复默认别名要先同意（带着那张单子的编号）")
check(ManageResult.parse(Bytes(utf8: aliasAsk.replacingOccurrences(of: "0123456789abcdef", with: "0123456789ABCDEF")))
        == .consent(item: "alias_reset", title: "恢复默认别名", question: "把这 1 个账号的别名改回 Team 给的？", detail: "要改的：…", scope: ""),
      "MANAGED：单子的编号样子不对的不要")
check(ManageResult.parse(Bytes(utf8: #"{"v":1,"ok":false,"code":"consent","text":"x"}"#)) == .refused(code: "consent", text: "x"),
      "MANAGED：要同意却没说同意什么的当作没做")
for bad in [#"{"v":2,"ok":true}"#, #"{"v":1,"ok":"yes"}"#, #"{"v":1,"ok":false}"#, #"{"v":1,"ok":false,"code":"Bad"}"#, "做了"] {
    check(ManageResult.parse(Bytes(utf8: bad)) == nil, "MANAGED 不认：\(bad)")
}

// 签名：Rust 那头拿 ssh-keygen -Y verify 核对
if let s = v["sign"] as? [String: Any], let id = Identity(raw: hx(s["raw"])) {
    out["sign"] = ["pub": id.pub, "fp": id.fp, "sig": id.sign(hx(s["data"]))]
}

let data = try JSONSerialization.data(withJSONObject: out, options: [.sortedKeys])
FileManager.default.createFile(atPath: args[2], contents: data)
// 会话的先后（SessionOrder，App 的「远程会话」页拖动排的）：记着的在前、照记着的先后，没记着的接在后面、照原来的先后；排过的一组写在
// 最前面；最多记 limit 个（多了的从最后去掉）。和 Mac App 的 RemoteOrder 同一个规矩（macos/Tests/ContractTests/RemoteOrderTests.swift）
do {
    var o = SessionOrder(ids: ["c", "a", "", "c", "b"])
    check(o.ids == ["c", "a", "b"], "会话的先后：去掉重复的、空的")
    check(o.sorted(["d", "b", "e", "a"], id: { $0 }) == ["a", "b", "d", "e"], "会话的先后：记着的照记着的先后，没记着的接在后面")
    check(SessionOrder().sorted(["d", "b", "e"], id: { $0 }) == ["d", "b", "e"], "会话的先后：没排过的照原样")
    o.record(["b", "a"])
    check(o.ids == ["b", "a", "c"] && o.sorted(["a", "c", "b"], id: { $0 }) == ["b", "a", "c"], "会话的先后：排过的一组写在最前面")
    var big = SessionOrder(ids: (0..<500).map { String($0) })
    check(big.ids.count == SessionOrder.limit && big.ids.last == String(SessionOrder.limit - 1), "会话的先后：最多记 \(SessionOrder.limit) 个")
    big.record(["x"])
    check(big.ids.count == SessionOrder.limit && big.ids.first == "x" && big.ids.last == String(SessionOrder.limit - 2),
          "会话的先后：多了的从最后去掉")
    // 多账号协作：同一次的放在一起，排在领队的位置（领队不在：第一个队员的位置），队员照原来的先后接在领队后面
    let (sa, sb) = (String(repeating: "a", count: 16), String(repeating: "b", count: 16))
    let tags: [String: SwarmTag] = ["L": SwarmTag(id: sa, worker: false)!, "w1": SwarmTag(id: sa, worker: true, name: "w1")!,
                                    "w2": SwarmTag(id: sa, worker: true, name: "w2")!, "v": SwarmTag(id: sb, worker: true, name: "v")!]
    check(SessionOrder.swarmed(["w1", "x", "L", "v", "w2", "y"], swarm: { tags[$0] }) == ["x", "L", "w1", "w2", "v", "y"]
          && SessionOrder.swarmed(["x", "y"], swarm: { tags[$0] }) == ["x", "y"],
          "会话的先后：同一次协作的放在一起，领队在前、队员照原来的先后接在后面；领队不在时排在第一个队员的位置")
}

// 按键（Keys.swift）：手机键盘上那一排、「快捷键」菜单发的字节照 SwiftTerm 的 KittyKeyboardEncoder 编（实体键盘的键走它）。
// 传统的写法、开了 kitty 键盘协议的几种标志各举几个；和 SwiftTerm 逐个对照过（docs/dev/ios.md「按键」）
do {
    func k(_ key: TermKey, _ m: KeyMode = .legacy) -> String { String(decoding: KeyEncoder.bytes(key, m), as: UTF8.self) }
    let kitty = KeyMode(kitty: 1), codex = KeyMode(kitty: 1 | 2 | 4), every = KeyMode(kitty: 8), everyText = KeyMode(kitty: 8 | 16)
    let up = TermKey(.up), shiftUp = TermKey(.up, .shift)
    check(k(.esc) == "\u{1b}" && k(.esc, kitty) == "\u{1b}[27u" && k(TermKey(.escape, .alt), kitty) == "\u{1b}[27;3u", "按键：Esc")
    check(k(.shiftTab) == "\u{1b}[Z" && k(.shiftTab, kitty) == "\u{1b}[9;2u" && k(.shiftTab, codex) == "\u{1b}[9;2u", "按键：Shift+Tab")
    check(k(.tab) == "\t" && k(.tab, kitty) == "\t" && k(.tab, every) == "\u{1b}[9u", "按键：Tab（所有键都用转义序列时才是 CSI u）")
    check(k(.newline) == "\n" && k(.newline, kitty) == "\u{1b}[106;5u", "按键：换行是 Ctrl+J（传统的写法是 LF）")
    check(k(TermKey(.enter)) == "\r" && k(TermKey(.enter, .shift)) == "\r" && k(TermKey(.enter, .shift), kitty) == "\u{1b}[13;2u"
          && k(TermKey(.enter, .alt)) == "\u{1b}\r", "按键：回车（传统的写法 Shift+回车还是 CR）")
    check(k(.ctrl("o")) == "\u{0f}" && k(.ctrl("O")) == "\u{0f}" && k(.ctrl("o"), kitty) == "\u{1b}[111;5u", "按键：Ctrl+O")
    check(k(.ctrl("_")) == "\u{1f}" && k(.ctrl("/")) == "\u{1f}" && k(.ctrl("?")) == "\u{7f}" && k(.ctrl(" ")) == "\0" && k(.ctrl("[")) == "\u{1b}",
          "按键：Ctrl 加符号（SwiftTerm 的那张表）")
    check(k(.alt("p")) == "\u{1b}p" && k(.alt("p"), kitty) == "\u{1b}[112;3u" && k(.alt(","), codex) == "\u{1b}[44;3u", "按键：Alt+字")
    check(k(TermKey(.char("b"), [.ctrl, .shift])) == "\u{1b}[98;6u", "按键：Ctrl+Shift+字传统的写法表示不了，用 CSI u")
    check(k(up) == "\u{1b}[A" && k(up, KeyMode(appCursor: true)) == "\u{1b}OA" && k(up, KeyMode(kitty: 1, appCursor: true)) == "\u{1b}[A"
          && k(up, KeyMode(kitty: 2, appCursor: true)) == "\u{1b}OA", "按键：方向键（DECCKM 用 SS3，要消除歧义时总是 CSI）")
    check(k(shiftUp) == "\u{1b}[1;2A" && k(shiftUp, kitty) == "\u{1b}[1;2A" && k(TermKey(.left, .ctrl)) == "\u{1b}[1;5D",
          "按键：方向键加修饰键")
    check(k(TermKey(.backspace)) == "\u{7f}" && k(TermKey(.backspace, .ctrl)) == "\u{08}" && k(TermKey(.backspace), every) == "\u{1b}[127u",
          "按键：退格")
    check(k(TermKey(.char("?"))) == "?" && k(TermKey(.char("?")), kitty) == "?" && k(TermKey(.char("?")), every) == "\u{1b}[63u"
          && k(TermKey(.char("?")), everyText) == "\u{1b}[63;;63u" && k(.ctrl("o"), everyText) == "\u{1b}[111;5u", "按键：字（带不带上字）")
    check(k(.esc, KeyMode(kitty: 2)) == "\u{1b}" && k(.ctrl("o"), KeyMode(kitty: 2)) == "\u{0f}", "按键：开了 kitty 却没要消除歧义的照传统的写法")
    check(KeyEncoder.hardware(.enter, .shift, command: false, .legacy) == .newline && KeyEncoder.hardware(.enter, .shift, command: false, kitty) == nil
          && KeyEncoder.hardware(.enter, [], command: false, .legacy) == nil && KeyEncoder.hardware(.enter, [.shift, .alt], command: false, .legacy) == nil
          && KeyEncoder.hardware(.enter, .shift, command: true, .legacy) == nil, "实体键盘：传统的写法里 ⇧⏎ 换成换行，开了 kitty 的照协议")
    check(KeyEncoder.hardware(.char("."), [], command: true, .legacy) == .esc && KeyEncoder.hardware(.char("."), [], command: true, kitty) == .esc
          && KeyEncoder.hardware(.char("."), [], command: false, .legacy) == nil && KeyEncoder.hardware(.char("."), .shift, command: true, .legacy) == nil
          && KeyEncoder.hardware(.char(","), [], command: true, .legacy) == nil, "实体键盘：⌘. 是 Esc")
    // Ctrl+C（按键送不到程序时 App 照它关掉终端）：编出来的几种写法都认，和 cca remote attach 的 keys.rs 一样
    let ctrlCs: [Bytes] = [KeyEncoder.bytes(.ctrl("c"), .legacy), KeyEncoder.bytes(.ctrl("C"), .legacy), KeyEncoder.bytes(.ctrl("c"), kitty),
                           KeyEncoder.bytes(.ctrl("c"), codex), KeyEncoder.bytes(.ctrl("c"), everyText),
                           Bytes("\u{1b}[99;5:1u".utf8), Bytes("\u{1b}[99;69u".utf8), Bytes("\u{1b}[27;5;99~".utf8)]
    check(ctrlCs.allSatisfy(KeyEncoder.isCtrlC), "Ctrl+C：传统的、kitty 的几种、modifyOtherKeys 的都认 " + ctrlCs.map { String(decoding: $0, as: UTF8.self) }.description)
    let notCtrlCs: [Bytes] = [Bytes("c".utf8), Bytes("\u{1b}[99;5:3u".utf8), Bytes("\u{1b}[99;6u".utf8), Bytes("\u{1b}[99;3u".utf8),
                              Bytes("\u{1b}[100;5u".utf8), Bytes("\u{1b}[99u".utf8), [0x03, 0x03], KeyEncoder.bytes(.ctrl("d"), .legacy),
                              KeyEncoder.bytes(TermKey(.char("c"), [.ctrl, .shift]), .legacy), Bytes("\u{1b}[27;5;100~".utf8)]
    check(!notCtrlCs.contains(where: KeyEncoder.isCtrlC), "Ctrl+C：松开的、Ctrl+Shift+C、Alt+C、别的键、两下连在一起的都不算")
    check(TermKey.shiftTab.label == "Shift+Tab" && TermKey.newline.label == "Ctrl+J" && TermKey.alt("p").label == "Alt+P"
          && shiftUp.label == "Shift+↑" && TermKey.esc.label == "Esc" && TermKey(.char("?")).label == "?", "按键：写出来的样子")
    // 「快捷键」菜单：三个工具都先是切换模式、中断、换行；一个工具里不重复；不放会退出、挂起程序的键（Ctrl+C、Ctrl+D、Ctrl+Z）
    for tool in ["claude", "codex", "agy", "未来的工具"] {
        let items = Shortcuts.groups(for: tool).flatMap(\.items)
        check(items.prefix(3).map(\.key) == [.shiftTab, .esc, .newline], "快捷键 \(tool)：先是切换模式、中断、换行")
        check(Set(items.map(\.title)).count == items.count && Set(items.map(\.key)).count == items.count, "快捷键 \(tool)：不重复")
        check(!items.contains { [TermKey.ctrl("c"), .ctrl("d"), .ctrl("z")].contains($0.key) }, "快捷键 \(tool)：不放 Ctrl+C、Ctrl+D、Ctrl+Z")
        check(Shortcuts.groups(for: tool).allSatisfy { !$0.items.isEmpty } && Shortcuts.groups(for: tool).dropFirst().allSatisfy { $0.title != nil },
              "快捷键 \(tool)：每组有东西，第一组以外有标题")
    }
    check(Shortcuts.groups(for: "claude").flatMap(\.items).contains(Shortcut("展开详情", .ctrl("o"))), "快捷键 claude：Ctrl+O 展开详情")
    check(Shortcuts.groups(for: "codex").flatMap(\.items).contains(Shortcut("完整记录", .ctrl("t"))), "快捷键 codex：Ctrl+T 完整记录")
    check(Shortcuts.groups(for: "agy").flatMap(\.items).contains(Shortcut("展开工具详情", .ctrl("o"))), "快捷键 agy：Ctrl+O 展开工具详情")
    check(Shortcuts.groups(for: "").flatMap(\.items).count == 3, "快捷键：认不出的工具只有三个都认的那几个")
}

// 一台电脑经几个 Team 配对时放上来几份（HostCost.perMachine）：这台电脑自己的那几样（认不出账号的、不在列表里的账号……）一台电脑只认
// 一份——me 一样的算一台，照给的先后取头一份有它的；以前的 cca 没给 me 的认不出，一份算一台；没有折合金额的不要
do {
    func host(_ me: String?, _ cents: Int) -> HostCost? {
        var j: [String: Any] = ["prices_date": "2026-11-01", "unattributed": cents]
        if let me { j["me"] = me }
        return HostCost(json: j)
    }
    let a = "0123456789abcdef", b = "fedcba9876543210"
    let hosts: [(String, HostCost?)] = [("a1", host(a, 0)), ("a2", host(a, 312)), ("b1", host(b, 5)), ("a3", host(a, 312)), ("x1", host(nil, 7)),
                                        ("x2", host("不像编号", 7)), ("n", nil)]
    let picked = HostCost.perMachine(hosts, cost: { $0.1 }, has: { $0.unattributed > 0 }).map(\.0)
    check(picked == ["a2", "b1", "x1", "x2"], "一台电脑经几个 Team 配对：同一台只认头一份有它的，没给 me 的一份算一台：\(picked)")
}

// 手指拖动终端时的平滑滚动（Scroll.swift，docs/dev/ios.md「滚动」）：照 Claude Code 2.1.336 全屏界面的样子造的几帧（40 行：
// 往回翻时第 0 行是那一问、第 34 行是「Jump to bottom」，35–39 行是输入框那一截）
do {
    func screen(_ first: Int, header: Bool = true, pill: Bool = true) -> [String] {
        var rows: [String] = []
        for r in 0..<35 {
            if r == 0 && header {
                rows.append("❯ LONG list please")
            } else if r == 34 && pill {
                rows.append("                Jump to bottom (click) ↓")
            } else {
                let n = first + r
                rows.append(n % 7 == 3 ? "" : "  - line \(n) \(["alpha", "bravo", "charlie"][n % 3])")
            }
        }
        return rows + ["                                   ◐ medium · /effort", String(repeating: "─", count: 55), "❯", String(repeating: "─", count: 55),
                       "  ⏵⏵ auto mode on (shift+tab to cycle)"]
    }
    let s0 = screen(100)
    check(ScreenShift.find(old: s0, new: screen(97)) == ScreenShift(k: 3, top: 1, bottom: 34), "滚动：往回翻 3 行，挪的是第 1..<34 行（那一问、Jump to bottom 不动）")
    check(ScreenShift.find(old: s0, new: screen(105)) == ScreenShift(k: -5, top: 1, bottom: 34), "滚动：往新的翻 5 行")
    check(ScreenShift.find(old: screen(100, header: false, pill: false), new: screen(97, header: false, pill: false)) == ScreenShift(k: 3, top: 0, bottom: 35),
          "滚动：停在最下面时挪的是第 0..<35 行")
    check(ScreenShift.find(old: s0, new: s0) == nil, "滚动：没挪")
    var changed = s0
    changed[10] = "  - something else"
    check(ScreenShift.find(old: s0, new: changed) == nil, "滚动：原地改了一行不算挪")
    let same = Array(repeating: "│ same │", count: 30) + ["fixed"]
    check(ScreenShift.find(old: same, new: same) == nil, "滚动：几行一模一样的看不出挪没挪")
    check(ScreenShift.find(old: s0, new: screen(71)) == ScreenShift(k: 29, top: 1, bottom: 34), "滚动：一下挪 29 行，对得上的有字的还有 3 行")
    check(ScreenShift.find(old: s0, new: screen(70)) == nil, "滚动：对得上的有字的不到 3 行认不出来")

    // 一帧分两次画：先画了上面一半（挪了）、下面还没动。不拿它当上一帧，下一帧（画完了）照没画的那一帧比
    var w = ScreenWatch(rows: s0, region: 1..<34)
    var half = screen(97)
    for r in 18..<34 { half[r] = s0[r] }
    check(w.see(half) == .unsure, "滚动：画了一半的一帧认不出来")
    check(w.see(screen(97)) == .moved(ScreenShift(k: 3, top: 1, bottom: 34)) && w.rows == screen(97), "滚动：画完了照上一帧认")
    var header = screen(97)
    header[0] = "❯ another question"
    check(w.see(header) == .same, "滚动：只有那一问换了是没挪")
    let other = (0..<40).map { "other screen \($0)" }
    check(w.see(other) == .unsure && w.see(other) == .unsure && w.see(other) == .lost, "滚动：接连三帧认不出来是整屏换了")
    var fresh = ScreenWatch(rows: screen(100, header: false, pill: false))
    check(fresh.see(screen(97, header: false, pill: true)) == .moved(ScreenShift(k: 3, top: 0, bottom: 34)) && fresh.region == 0..<34,
          "滚动：头一次认出来的那一块")
    // 从最底下往回翻：头一帧整块（0..<35）都挪了，下一帧原地在第 0 行冒出那一问、第 34 行冒出 Jump to bottom：这两行不跟着挪
    var bottom = ScreenWatch(rows: screen(100, header: false, pill: false))
    check(bottom.see(screen(97, header: false, pill: false)) == .moved(ScreenShift(k: 3, top: 0, bottom: 35)) && bottom.region == 0..<35,
          "滚动：从最底下往回翻的头一下整块都挪")
    check(bottom.see(screen(97)) == .same && bottom.region == 1..<34, "滚动：原地冒出来的那一问、Jump to bottom 从挪动的那一块里去掉：\(String(describing: bottom.region))")
    check(bottom.see(screen(94)) == .moved(ScreenShift(k: 3, top: 1, bottom: 34)) && bottom.region == 1..<34, "滚动：去掉以后接着认")
    var inPlace = ScreenWatch(rows: screen(100, header: false, pill: false))
    _ = inPlace.see(screen(97, header: false, pill: false))
    var edits = screen(97)
    edits[17] = "  - changed in place"
    check(inPlace.see(edits) == .same && inPlace.region == 0..<35, "滚动：中间也有原地变了的，最上面、最下面那几行照旧算挪动的那一块")
    var lower = screen(97, header: false, pill: false)
    lower[33] = "  ✻ Thinking…"
    lower[34] = "  more"
    _ = inPlace.see(screen(97, header: false, pill: false))
    check(inPlace.see(lower) == .same && inPlace.region == 0..<33, "滚动：只有最下面两行原地变了，去掉这两行")
    var small = ScreenWatch(rows: s0)
    var corner = s0
    for r in 2..<12 { corner[r] = s0[r - 1] }
    corner[1] = "new"
    check(small.see(corner) != .moved(ScreenShift(k: 1, top: 1, bottom: 12)), "滚动：头一次只挪了一小块（不到四成）不算")

    // 节奏：手指每秒 20 行往回拖一秒、按着不动，那头 0.1 秒以后照着翻（一格一行）
    var p = WheelPacer()
    var sent: [(t: Double, n: Int)] = [], arrive: [(t: Double, n: Int)] = []
    var t = 0.0
    var okBurst = true, okGap = true, lastT = -1.0
    while t < 1.6 {
        let target = min(t, 1.0) * 20
        for a in arrive where a.t <= t { p.moved(a.n, now: t) }
        arrive.removeAll { $0.t <= t }
        let v = t < 1.0 ? 20.0 : 0
        let n = p.due(target: target, velocity: v, now: t, hold: t >= 1.12)
        if n != 0 {
            okBurst = okBurst && abs(n) <= 3
            okGap = okGap && (lastT < 0 || t - lastT >= WheelPacer.gap - 1e-9)
            lastT = t
            sent.append((t, n))
            arrive.append((t + 0.1, n))
        }
        _ = p.expire(now: t)
        t += 1.0 / 120
    }
    check(okBurst && okGap, "滚动的节奏：一次最多 3 格、隔开 50 毫秒以上")
    check(p.confirmed == p.asked && p.confirmed == 20, "滚动的节奏：手指到 20 行按着，那头停在 20 行（提前多要的退回来）：\(p.confirmed)")
    check(abs(p.rtt - 0.1) < 0.03, "滚动的节奏：估出来的来回 \(p.rtt)")
    check(p.rest(target: 20) == 20 && p.arrived(now: t), "滚动的节奏：松手停在手指那一行")
    // 松手时还没要够：要到手指最近的那一行；发过去的翻过了头（加速了）退回来；那头自己挪了（来了新的输出）照那头的；翻不动了停在原地
    var q = WheelPacer()
    _ = q.due(target: 2, velocity: 10, now: 0)
    q.moved(2, now: 0.1)
    check(q.rest(target: 4.4) == 4 && !q.arrived(now: 0.1) && q.toward(now: 0.1) == 2 && q.toward(now: 0.12) == 0, "滚动的节奏：松手以后要够")
    q.moved(3, now: 0.2)
    check(q.goal == 4 && !q.arrived(now: 0.2) && q.toward(now: 0.2) == -1, "滚动的节奏：加速翻过了头，退回手指停下的那一行")
    q.moved(-1, now: 0.3)
    check(q.confirmed == 4 && !q.arrived(now: 0.3) && q.arrived(now: 0.5), "滚动的节奏：退回来了（最后发的那一下也该传回来了才算停稳）")
    q.moved(-2, now: 1)
    check(q.goal == 2 && q.arrived(now: 1), "滚动的节奏：松手以后那头自己挪了：停在那头停下的地方")
    var stuck = WheelPacer()
    _ = stuck.due(target: 3, velocity: 10, now: 0)
    stuck.rest(target: 3)
    check(stuck.expire(now: 1) && stuck.goal == 0 && stuck.arrived(now: 1), "滚动的节奏：翻不动了停在原地")
    // 翻不动的那一头：再往那边发的不指望、松手停在那头停下的地方；那头往那边翻了就接着指望
    stuck.resume()
    _ = stuck.due(target: 4, velocity: 10, now: 1)
    check(stuck.pending && stuck.expected(now: 1) == nil && stuck.rest(target: 4) == 0, "滚动的节奏：翻不动的那一头不指望")
    stuck.resume()
    stuck.moved(1, now: 1.05)
    check(stuck.expected(now: 1.05) == stuck.asked, "滚动的节奏：那头又往那边翻了，接着指望")
    // 手指按着不动：提前多要了的退回来；往前发的还没见到时先不往回要（两头的混在一起，传回来的一帧分不清是哪一下的）
    var hold = WheelPacer(leading: true)
    _ = hold.due(target: 1, velocity: 6, now: 0)
    check(hold.asked == 3 && hold.due(target: 1.2, velocity: 0, now: 0.06, hold: true) == 0, "滚动的节奏：往前发的还没见到，先不往回要")
    hold.moved(hold.asked, now: 0.1)
    let back = hold.due(target: 1.2, velocity: 0, now: 0.2, hold: true)
    check(hold.asked == 1 && back == -2, "滚动的节奏：按着不动退到手指最近的那一行：\(back)")
    // 提前多要：画面传回来时手指已经又走了一个多来回，拼出来的那一条要比手指先到（程序翻过一次以后；最多 reach 行）
    var lead = WheelPacer(rtt: 0.1, reach: WheelPacer.reach(rows: 40))
    check(lead.reach == 30 && WheelPacer.reach(rows: 10) == 12 && ScrollTape.keep(rows: 10) == 16 && ScrollTape.keep(rows: 40) == 40,
          "滚动的节奏：最多多要拼出来的那一条两头各留的四分之三")
    check(lead.lead(for: 30) == 0, "滚动的节奏：程序还没翻过不多要")
    lead.leading = true
    check(abs(lead.lead(for: 30) - (30 * (1.5 * 0.1 + 0.1) + 2)) < 1e-9 && lead.lead(for: 500) == 30, "滚动的节奏：照手指的速度和来回多要：\(lead.lead(for: 30))")
    let first = lead.due(target: 0.5, velocity: 30, now: 0)
    check(first == 3, "滚动的节奏：那头还没传回来过，一次最多 3 格：\(first)")
    lead.moved(3, now: 0.1)
    let second = lead.due(target: 3.5, velocity: 30, now: 0.1)
    check(second == 8, "滚动的节奏：落后多了一次 8 格：\(second)")
    // 在路上的：画面先往那儿走；1.5 个来回加 0.1 秒还没传回来的不指望
    var way = WheelPacer(rtt: 0.1, leading: true)
    _ = way.due(target: 0.5, velocity: 6, now: 0)
    check(way.asked == 3 && way.expected(now: 0.2) == 3, "滚动的节奏：在路上的那几下到了，那头翻到第 3 行")
    check(way.pending && way.expected(now: 0.26) == nil, "滚动的节奏：早该传回来的不指望")
    way.moved(3, now: 0.3)
    check(way.expected(now: 0.3) == nil, "滚动的节奏：都到了")
    // 松手以后往回退时那头吞了一格（停了一会儿以后的头一格）：传回来的少了、那头又静下来了，马上照见到的再要（等太久了再要，
    // 再要的头一格又是停了一会儿以后的）。被吞了的也许只是晚到（网络卡了）：停稳前等它，到了照那头自己挪的算、多翻的退回来
    for late in [false, true] {
        var quiet = WheelPacer(rtt: 0.1)
        quiet.moved(5, now: 0)
        quiet.rest(target: 3)
        let back = quiet.toward(now: 0)
        quiet.moved(-1, now: 0.1)
        check(back == -2 && quiet.toward(now: 0.15) == 0 && quiet.toward(now: 0.25) == -1 && quiet.asked == 3, "滚动的节奏：传回来的少了，静下来了马上再要")
        quiet.moved(-1, now: 0.35)
        check(quiet.confirmed == 3 && !quiet.arrived(now: 0.45), "滚动的节奏：被吞了的也许还在路上，先不算停稳")
        if late {
            quiet.moved(-1, now: 0.5)
            check(quiet.goal == 3 && quiet.toward(now: 0.5) == 1, "滚动的节奏：被吞了的晚到了，不当那头自己挪的，多翻的退回来")
            quiet.moved(1, now: 0.6)
            check(quiet.confirmed == 3 && quiet.arrived(now: 0.85), "滚动的节奏：晚到的退回来了")
        } else {
            check(!quiet.expire(now: 0.8) && !quiet.arrived(now: 0.8) && !quiet.expire(now: 0.9) && quiet.arrived(now: 0.9), "滚动的节奏：那头一直没再挪，不等了")
        }
    }
    // 再要的那一下整个被吞了（一下也没传回来）：等太久了再要一次，还不动停在那头停下的地方
    var deaf = WheelPacer(rtt: 0.1)
    deaf.moved(5, now: 0)
    deaf.rest(target: 3)
    _ = deaf.toward(now: 0)
    deaf.moved(-1, now: 0.1)
    check(deaf.toward(now: 0.25) == -1 && !deaf.expire(now: 0.7) && deaf.expire(now: 0.8) && deaf.goal == 3 && deaf.toward(now: 0.8) == -1,
          "滚动的节奏：再要的也没动静，等太久了再要一次")
    check(deaf.expire(now: 1.35) && deaf.goal == 4 && deaf.arrived(now: 1.35), "滚动的节奏：还不动，停在那头停下的地方")
    // 往前发的有一格被吞了（拖动开始的那一下）：松手要往回退时它一直没见到，传回来过以后那头静下来了就不等它，往回退
    var lost = WheelPacer(rtt: 0.1)
    _ = lost.due(target: 3, velocity: 10, now: 0)
    lost.moved(2, now: 0.1)
    lost.rest(target: 1)
    check(lost.toward(now: 0.15) == 0 && lost.toward(now: 0.25) == -1 && lost.asked == 1, "滚动的节奏：往前发的有一格一直没见到，不等它，往回退")
    // 要停的那一行那头没到过（到顶了）：传回来的少了先再要一次，还不动等太久了就停在那头停下的地方
    var edge = WheelPacer(rtt: 0.1)
    _ = edge.due(target: 3, velocity: 10, now: 0)
    edge.moved(2, now: 0.1)
    edge.rest(target: 3)
    check(edge.toward(now: 0.25) == 1 && !edge.expire(now: 0.7) && edge.expire(now: 0.8) && edge.goal == 2 && edge.arrived(now: 0.8),
          "滚动的节奏：要停的那一行那头没到过，停在那头停下的地方")
    // 往回退：一个来回里能发几次就发几次（每次最多 3 格、隔开 50 毫秒），来回长、退得多也退得快
    var pipe = WheelPacer(rtt: 0.29)
    pipe.moved(30, now: 0)
    pipe.rest(target: 0)
    var piped: [(t: Double, n: Int)] = []
    t = 0
    while t < 0.6 {
        let n = pipe.toward(now: t)
        if n != 0 { piped.append((t, n)) }
        t += 1.0 / 120
    }
    check(piped.count == 6 && piped.allSatisfy { $0.n == -3 } && zip(piped, piped.dropFirst()).allSatisfy { $1.t - $0.t >= WheelPacer.gap - 1e-9 },
          "滚动的节奏：来回 0.29 秒，一个来回里往回发 6 次：\(piped.map(\.n))")
    // 松手以后发过去的那一下挪得多、分两帧画：后一帧也是照着发的翻的（刚发过），不当那头自己挪的，接着退回手指停下的那一行
    var tail = WheelPacer(rtt: 0.1)
    tail.moved(13, now: 0)
    tail.rest(target: 10)
    _ = tail.toward(now: 1)
    tail.moved(-3, now: 1.1)
    tail.moved(-1, now: 1.12)
    check(tail.goal == 10 && !tail.arrived(now: 1.15) && tail.toward(now: 1.15) == 1, "滚动的节奏：刚发过的那一下又挪了一帧，不当那头自己挪的")
    // 那头翻不动（到顶了）：发了没见到的不越攒越多，等一会儿当它停在那儿
    for leading in [false, true] {
        var top = WheelPacer(leading: leading)
        var most = 0
        t = 0
        while t < 2 {
            _ = top.due(target: t * 30, velocity: 30, now: t)
            most = max(most, top.asked - top.confirmed)
            _ = top.expire(now: t)
            t += 1.0 / 120
        }
        let cap = Int((top.lead(for: 30) + 30 * top.rtt * 1.5).rounded(.up)) + 2 * top.burst
        check(most <= cap, "滚动的节奏：到顶了发出去没见到的有数（\(leading ? "多要" : "不多要")）：\(most) / \(cap)")
        check(top.expire(now: 10) || !top.pending, "滚动的节奏：等太久当它停在那儿")
        check(top.asked == top.confirmed && top.confirmed == 0, "滚动的节奏：到顶了停在原地")
    }
    // 加速了（一格翻了两行）：照那头的
    var fast = WheelPacer()
    _ = fast.due(target: 2, velocity: 10, now: 0)
    fast.moved(5, now: 0.1)
    check(fast.asked == 5 && fast.confirmed == 5 && !fast.pending, "滚动的节奏：翻得比要的多照那头的")
    // 那头自己挪的（停在最下面时来了新的输出）：要了的还在后面
    var own = WheelPacer()
    _ = own.due(target: 3, velocity: 10, now: 0)
    own.moved(-1, now: 0.05)
    check(own.asked == 2 && own.confirmed == -1, "滚动的节奏：那头自己往上挪了一行")
    check(own.due(target: 1, velocity: -10, now: 0.04) == 0, "滚动的节奏：50 毫秒以内不再发")
    check(own.due(target: 1, velocity: -10, now: 0.05) == -1 && own.asked == 1, "滚动的节奏：手指往回走，往回要")

    // 拼出来的那一条：第一帧（第 1..<34 行，翻到 0）、往回翻 3 行、再翻 3 行，最下面挪出去的几行留着
    var tape = ScrollTape(keep: 40)
    let a = tape.land(region: 1..<34, at: 0)
    check(a.current.lines == 1..<34 && a.kept.isEmpty && a.dropped.isEmpty, "拼起来：第一帧")
    let b = tape.land(region: 1..<34, at: 3)
    check(b.current.lines == -2..<31 && b.kept.map(\.lines) == [31..<34] && b.kept[0].at == 0 && b.dropped == [a.current.id], "拼起来：挪出去的 3 行留着")
    let c = tape.land(region: 1..<34, at: 6)
    check(c.current.lines == -5..<28 && c.kept.map(\.lines) == [28..<31] && tape.covered == -5..<34, "拼起来：连着的一段 \(String(describing: tape.covered))")
    // 原地改了（同一个位置又一帧）：换掉最近的那一截，以前的不动
    let d = tape.land(region: 1..<34, at: 6)
    check(d.kept.isEmpty && d.dropped == [c.current.id] && tape.covered == -5..<34, "拼起来：原地又一帧")
    // 停在最下面时挪的是 0..<35，往回翻以后是 1..<34：盖在上面的那一行（Jump to bottom）不留
    var tape2 = ScrollTape(keep: 40)
    _ = tape2.land(region: 0..<35, at: 0)
    let e = tape2.land(region: 1..<34, at: 3)
    check(e.kept.map(\.lines) == [31..<34], "拼起来：只留两帧都在挪的那几行：\(e.kept.map(\.lines))")
    // 往回拖、又往新的拖：拼出来的那一条两头都有，离得远的不留
    var tape3 = ScrollTape(keep: 10)
    _ = tape3.land(region: 1..<34, at: 0)
    for at in stride(from: 3, through: 30, by: 3) { _ = tape3.land(region: 1..<34, at: at) }
    check(tape3.covered == -29..<16, "拼起来：一头只留 keep 行左右（碰到边的那一截整个留着）：\(String(describing: tape3.covered))")
    _ = tape3.land(region: 1..<34, at: 25)
    check(tape3.covered == -29..<16 && tape3.pieces.last?.lines == -24..<9, "拼起来：往回拖用得上以前的：\(String(describing: tape3.covered))")

    // 跟着手指：拼出来的那一条够的地方一点不差；到头了只再走一小段；新的几行到了、松手停在整行上用弹簧过去，不跳
    var f = ScrollFollow()
    f.bound(lo: 0, hi: 3)
    f.follow(2.4)
    check(f.position == 2.4, "跟着手指：够的地方一点不差")
    f.follow(10)
    check(f.position > 3 && f.position < 3 + ScrollFollow.stretch, "跟着手指：到头了只再走一小段：\(f.position)")
    let before = f.position
    f.bound(lo: 0, hi: 12)
    check(abs(f.position - before) < 1e-9, "跟着手指：拼出来的长了，画面不跳")
    var path: [Double] = []
    for _ in 0..<60 {
        f.step(1.0 / 120)
        path.append(f.position)
    }
    check(abs(f.position - 10) < 0.01 && zip(path, path.dropFirst()).allSatisfy { $0.1 >= $0.0 - 1e-9 } && path.allSatisfy { $0 <= 10 + 1e-6 },
          "跟着手指：0.5 秒以内赶上，一路往前、不冲过头：\(f.position)")
    f.jump(11)
    check(abs(f.position - 10) < 0.01, "跟着手指：松手停在整行上，画面不跳")
    for _ in 0..<60 { f.step(1.0 / 120) }
    check(f.settled && abs(f.position - 11) < 0.002, "跟着手指：停稳在整行上：\(f.position)")
    f.jump(14)
    for _ in 0..<120 { f.step(1.0 / 120) }
    check(!f.settled && f.position < 12 + ScrollFollow.stretch, "跟着手指：要停的那一行还没拼出来：停不稳，只拉过头一点")
    // 还有几行在路上：先跟着手指走过去（没到的几行空着），过了那儿才拉过头；到了画面不跳；不指望了弹回拉过头的地方
    var g = ScrollFollow()
    g.bound(lo: 0, hi: 3)
    g.expect(8)
    g.follow(6.5)
    check(g.position == 6.5 && !g.settled, "跟着手指：在路上的那几行先走过去")
    g.follow(10)
    check(g.position > 8 && g.position < 8 + ScrollFollow.stretch, "跟着手指：过了在路上的那几行才拉过头：\(g.position)")
    g.follow(6.5)
    g.bound(lo: 0, hi: 8)
    g.expect(nil)
    check(g.position == 6.5, "跟着手指：到了，画面不跳")
    var h = ScrollFollow()
    h.bound(lo: 0, hi: 3)
    h.expect(-6)
    h.follow(-4)
    check(h.position == -4, "跟着手指：往新的那头也一样")
    h.expect(nil)
    for _ in 0..<60 { h.step(1.0 / 120) }
    check(h.position == -4 && !h.settled, "跟着手指：不指望了，画面留在走到的地方，不自己往回退：\(h.position)")
    h.follow(-7)
    check(abs(h.position + 4 + ScrollFollow.pull(3)) < 1e-9, "跟着手指：不指望了，再往外从走到的地方算拉过头：\(h.position)")
    h.follow(-2)
    check(h.position == -2, "跟着手指：不指望了，手指往回带画面跟着回来")
    h.follow(1)
    h.follow(-4)
    check(abs(h.position + ScrollFollow.pull(4)) < 1e-9, "跟着手指：手指退回拼出来的那一条里以后，空着的那一截不留了：\(h.position)")
    // 指望的少了（往回要了、过了时候的不算了）：画面走过去的那一截也留着；拼出来的赶上来了就不要了
    var k = ScrollFollow()
    k.bound(lo: 0, hi: 3)
    k.expect(12)
    k.follow(10)
    k.expect(9)
    for _ in 0..<60 { k.step(1.0 / 120) }
    check(k.position == 10, "跟着手指：指望的少了，画面留在走到的地方：\(k.position)")
    k.bound(lo: 0, hi: 11)
    k.expect(nil)
    k.follow(14)
    check(abs(k.position - 11 - ScrollFollow.pull(3)) < 1e-9, "跟着手指：拼出来的赶上来了，从那一条的头算拉过头：\(k.position)")
    // 头一次盖上：那头翻过了手指多少（往手指走的方向），没翻过是 0
    var ah = WheelPacer(rtt: 0.1)
    _ = ah.due(target: 1, velocity: 10, now: 0)
    ah.moved(3, now: 0.1)
    check(ah.ahead(of: 1) == 2 && ah.ahead(of: 4) == 0, "头一次盖上：那头翻过了手指 2 行；没翻到手指的是 0")

    // 拖动时每秒走几帧（FramePacer）：屏幕最高；1 秒里漏了 3 帧（拖起来头 0.25 秒的不算）当场降到稳定的 60，这次 App 运行里记着；
    // 降了以后连着 3 次干净的拖动试回去，试了又漏的下回要 6 次；处理得慢的连着 24 次一帧没漏也试一次；60、100 的屏没得降；固定的两档
    // 照选的；每一次拖动的几个数各是各的（两格同时拖）
    let fastFrame = 1.0 / 120, lateGap = 0.02
    func cleanDrag(_ p: inout FramePacer, at t: Double, busy: Double = 3) -> FramePacer.Rate {
        var d = p.begin(now: t)
        for i in 1...4 {
            d.event(draw: busy, absorb: 0)
            _ = p.frame(&d, now: t + 0.3 + Double(i) * 0.1, gap: 1.0 / 60, interval: 1.0 / 60)
        }
        _ = p.end(d, behind: 0, rttMs: nil)
        return p.rate
    }
    // 照屏幕最高拖（t 拖起来）、在 times 这几刻各卡了一下：每一帧 frame 交回来的
    func lateDrag(_ p: inout FramePacer, at t: Double, _ times: [Double]) -> [Bool] {
        var d = p.begin(now: t)
        let r = times.map { p.frame(&d, now: $0, gap: lateGap, interval: fastFrame) }
        _ = p.end(d, behind: 0, rttMs: nil)
        return r
    }
    var fp = FramePacer()
    check(fp.rate == .fast, "拖动的帧率：先照屏幕最高")
    check(!FramePacer.missed(gap: 0.012, interval: fastFrame) && FramePacer.missed(gap: 0.013, interval: fastFrame) && !FramePacer.missed(gap: 1, interval: 0),
          "拖动的帧率：两帧之间隔了一帧半以上才算漏了一帧")
    var fd = fp.begin(now: 0)
    let early = [0.1, 0.15, 0.2].map { fp.frame(&fd, now: $0, gap: lateGap, interval: fastFrame) }
    let sparse = [0.5, 1.6, 2.7].map { fp.frame(&fd, now: $0, gap: lateGap, interval: fastFrame) }
    check(!early.contains(true) && !sparse.contains(true) && fp.rate == .fast && fd.hitches == 3,
          "拖动的帧率：拖起来头 0.25 秒漏的不算（统计里也不算），漏得稀（1 秒里不到 3 帧）不降")
    let dense = [4.0, 4.3, 4.6].map { fp.frame(&fd, now: $0, gap: lateGap, interval: fastFrame) }
    check(dense == [false, false, true] && fp.rate == .steady && fd.rate == .steady, "拖动的帧率：1 秒里漏了 3 帧当场降到稳定的 60")
    check(fp.end(fd, behind: 0, rttMs: nil).rate == .steady && fp.rate == .steady, "拖动的帧率：降下来的那一次拖完了照旧是 60")
    let ups = (0..<3).map { cleanDrag(&fp, at: 10 + Double($0) * 10) }
    check(ups == [.steady, .steady, .fast], "拖动的帧率：降了以后连着 3 次一帧没漏、每帧处理得够快，试回屏幕最高")
    var slow = FramePacer()
    _ = lateDrag(&slow, at: 0, [1.0, 1.2, 1.4])
    let slowUps = [cleanDrag(&slow, at: 10), cleanDrag(&slow, at: 20, busy: 7), cleanDrag(&slow, at: 30), cleanDrag(&slow, at: 40)]
    check(slowUps == [.steady, .steady, .steady, .steady] && cleanDrag(&slow, at: 50) == .fast, "拖动的帧率：处理一帧太慢（7 毫秒）的那一次不算，重新数")
    var idle = FramePacer()
    _ = lateDrag(&idle, at: 0, [1.0, 1.2, 1.4])
    let idleUps = [cleanDrag(&idle, at: 10), cleanDrag(&idle, at: 20)]
    let untouched = idle.begin(now: 30)
    _ = idle.end(untouched, behind: 0, rttMs: nil)
    let neutral = idle.rate
    check(idleUps == [.steady, .steady] && neutral == .steady && cleanDrag(&idle, at: 40) == .fast,
          "拖动的帧率：没处理过几帧的那一次（那头没翻）不算数，也不重新数")
    let again = lateDrag(&fp, at: 100, [100.5, 100.7, 100.9])
    let six = (0..<6).map { cleanDrag(&fp, at: 200 + Double($0) * 10) }
    check(again == [false, false, true] && six == Array(repeating: .steady, count: 5) + [.fast], "拖动的帧率：试回去又漏了，降回 60，下回要连着 6 次")
    var shy = fp.begin(now: 300)
    for i in 1...4 { _ = fp.frame(&shy, now: 300.3 + Double(i) * 0.01, gap: fastFrame, interval: fastFrame) }
    _ = fp.end(shy, behind: 0, rttMs: nil)
    _ = lateDrag(&fp, at: 310, [310.5, 310.6, 310.7])
    let twelve = (0..<12).map { cleanDrag(&fp, at: 400 + Double($0) * 10) }
    check(twelve == Array(repeating: .steady, count: 11) + [.fast], "拖动的帧率：试回去的那一次没处理过几帧（那头没翻）不算试成，又漏了照样翻倍（12 次）")
    var good = fp.begin(now: 600)
    for i in 1...4 {
        good.event(draw: 3, absorb: 0)
        _ = fp.frame(&good, now: 600.3 + Double(i) * 0.01, gap: fastFrame, interval: fastFrame)
    }
    _ = fp.end(good, behind: 0, rttMs: nil)
    _ = lateDrag(&fp, at: 610, [610.5, 610.6, 610.7])
    let three = (0..<3).map { cleanDrag(&fp, at: 700 + Double($0) * 10) }
    check(three == [.steady, .steady, .fast], "拖动的帧率：试回去成了，以后再降下来照旧要 3 次")
    // 处理一帧一直慢（大窗口的 Mac 上整屏画一帧五毫秒以上）：不算干净的，可一帧没漏的连着 24 次也试一次，不会一直是 60（漏了的重新数）
    var big = FramePacer()
    _ = lateDrag(&big, at: 0, [1.0, 1.2, 1.4])
    let heavy12 = (0..<12).map { cleanDrag(&big, at: 10 + Double($0) * 10, busy: 9) }
    var missed60 = big.begin(now: 200)
    for i in 1...4 {
        missed60.event(draw: 9, absorb: 0)
        _ = big.frame(&missed60, now: 200.3 + Double(i) * 0.1, gap: i == 2 ? 0.04 : 1.0 / 60, interval: 1.0 / 60)
    }
    _ = big.end(missed60, behind: 0, rttMs: nil)
    let heavy24 = (0..<24).map { cleanDrag(&big, at: 300 + Double($0) * 10, busy: 9) }
    check(heavy12 == Array(repeating: .steady, count: 12) && missed60.hitches == 1 && heavy24 == Array(repeating: .steady, count: 23) + [.fast],
          "拖动的帧率：处理一帧一直慢（大窗口的 Mac）的不算干净，可一帧没漏的连着 24 次也试一次（漏了的重新数）")
    var sixty = FramePacer(), hundred = FramePacer()
    var s6 = sixty.begin(now: 0), h1 = hundred.begin(now: 0)
    let s60 = [1.0, 1.1, 1.2, 1.3].map { sixty.frame(&s6, now: $0, gap: 0.04, interval: 1.0 / 60) }
    let h100 = [1.0, 1.1, 1.2, 1.3].map { hundred.frame(&h1, now: $0, gap: 0.02, interval: 0.01) }
    check(!s60.contains(true) && sixty.rate == .fast && !h100.contains(true) && hundred.rate == .fast && h1.hitches == 4,
          "拖动的帧率：屏幕本来就是 60、100 的没得降（100 的降下来是 50），卡了照样数")
    var fixed = FramePacer()
    fixed.choice = .fast
    var pinned = fixed.begin(now: 0)
    let f120 = [1.0, 1.1, 1.2, 1.3].map { fixed.frame(&pinned, now: $0, gap: lateGap, interval: fastFrame) }
    let fixedFast = !f120.contains(true) && fixed.end(pinned, behind: 0, rttMs: nil).rate == .fast && fixed.rate == .fast
    fixed.choice = .steady
    check(fixedFast && fixed.rate == .steady && fixed.learned == .fast, "拖动的帧率：固定的两档照选的，不自己换")
    // 一次拖动的几个数：头一帧离按下 0.05 秒（按下时当场画、拼了一张），往后每秒 120 帧，中间卡了一下
    var sp = FramePacer()
    var sd = sp.begin(now: 0)
    sd.drew(4.2)
    sd.drew(6.5)
    sd.event(draw: 4.2, absorb: 1.1)
    sd.event(draw: 6.5, absorb: 0.4)
    for k in 1...121 { _ = sp.frame(&sd, now: Double(k) / 120, gap: k == 1 ? 0.05 : k == 61 ? lateGap : fastFrame, interval: fastFrame) }
    let ss = sp.end(sd, behind: 2, rttMs: 80)
    check(ss == DragStats(fps: 120, choice: .auto, rate: .fast, hitches: 1, behind: 2, drawMs: 6.5, absorbMs: 1.1, rttMs: 80) && sp.rate == .fast,
          "拖动的帧率：一次拖动的几个数在这一次里数：头 0.25 秒卡的不算，画一帧、拼一帧各取最长，平均每秒几帧照头一帧到最后一帧：\(ss.text)")
    // 两格同时拖（iPad、平板的分栏）：几时换档共用，几个数各是各的
    var two = FramePacer()
    var paneA = two.begin(now: 0)
    let aFirst = [1.0, 1.2].map { two.frame(&paneA, now: $0, gap: lateGap, interval: fastFrame) }
    var paneB = two.begin(now: 1.25)
    let aThird = two.frame(&paneA, now: 1.4, gap: lateGap, interval: fastFrame)
    let bFollows = two.frame(&paneB, now: 1.41, gap: fastFrame, interval: fastFrame)
    check(aFirst == [false, false] && aThird && bFollows && paneB.rate == .steady && paneA.hitches == 3 && paneB.hitches == 0 && paneB.ticks == 1,
          "拖动的帧率：两格同时拖各数各的，一格拖起来不清掉另一格数着的；一格降了另一格下一帧跟着降")
    _ = two.end(paneA, behind: 0, rttMs: nil)
    _ = two.end(paneB, behind: 0, rttMs: nil)
    let twoUps = (0..<2).map { cleanDrag(&two, at: 10 + Double($0) * 10) }
    var paneC = two.begin(now: 40), paneD = two.begin(now: 40.05)
    for i in 1...4 {
        paneC.event(draw: 3, absorb: 0)
        paneD.event(draw: 3, absorb: 0)
        _ = two.frame(&paneC, now: 40.3 + Double(i) * 0.1, gap: 1.0 / 60, interval: 1.0 / 60)
        _ = two.frame(&paneD, now: 40.35 + Double(i) * 0.1, gap: 1.0 / 60, interval: 1.0 / 60)
    }
    _ = two.end(paneC, behind: 0, rttMs: nil)
    let probed = two.rate
    let stillSixty = two.end(paneD, behind: 0, rttMs: nil).rate
    let failed = lateDrag(&two, at: 50, [50.5, 50.6, 50.7])
    let sixAgain = (0..<6).map { cleanDrag(&two, at: 60 + Double($0) * 10) }
    check(twoUps == [.steady, .steady] && probed == .fast && stillSixty == .steady && failed == [false, false, true]
          && sixAgain == Array(repeating: .steady, count: 5) + [.fast], "拖动的帧率：试回去时另一格还在照 60 拖，它拖完不算试成（这一次又漏了照样翻倍）")
    let auto120 = FramePacer.stride(.fast, refresh: 120)
    let strides = [120.0, 119.6, 144, 165, 180, 240, 100, 90, 60].map { FramePacer.stride(.steady, refresh: $0) }
    check(auto120 == 1 && strides == [2, 2, 2, 2, 3, 4, 1, 1, 1],
          "拖动的帧率：稳定的 60 不低于每秒 58 帧：120、144、165 的屏两帧走一帧，180 的三帧，240 的四帧，100、90、60 的不降")
    // 上一次拖动的几个数（「显示拖动统计」）：几个 App 一样的说法
    let ds = DragStats(fps: 112, choice: .auto, rate: .fast, hitches: 3, behind: 2, drawMs: 9.43, absorbMs: 2.06, rttMs: 81.6)
    check(ds.title == "上一次拖动：平均每秒 112 帧"
          && ds.detail == "自动 · 卡了 3 次 · 没跟上手指 2 帧 · 画一帧最长 9.4 毫秒 · 拼一帧最长 2.1 毫秒 · 来回 82 毫秒"
          && ds.text == ds.title + " · " + ds.detail
          && ds.lines == ["自动 · 卡了 3 次 · 没跟上手指 2 帧", "画一帧最长 9.4 毫秒 · 拼一帧最长 2.1 毫秒", "来回 82 毫秒"], "拖动统计：说法：\(ds.text)")
    var down = ds, fixed60 = ds, top = ds
    down.rate = .steady
    down.rttMs = nil
    fixed60.choice = .steady
    top.choice = .fast
    check(down.detail.hasPrefix("自动，降到了 60 · ") && !down.detail.contains("来回") && fixed60.detail.hasPrefix("固定 60 · ")
          && top.detail.hasPrefix("屏幕最高 · "), "拖动统计：降下来的、本地的回滚（没有来回）、固定的两档")
    check(DragStats.fps(ticks: 121, seconds: 1.0) == 120 && DragStats.fps(ticks: 1, seconds: 0.5) == 0 && DragStats.fps(ticks: 30, seconds: 0.5) == 58
          && DragStats.noneYet == "还没有拖动过", "拖动统计：平均每秒几帧")

    // 隔着网络拖：假的那一头 0.08 秒来回（忽长忽短；也试来回长的、中间卡一下的、时不时晚到一阵的），像 Codex（一格一行），或者像
    // Claude Code（一次多于 3 格、隔得近的加速，停了一会儿以后的头一格有时被吞，一次挪得多的分两帧画）；拼、跟、松手、到什么时候撤掉照
    // App 的做法（每一帧的先后，头一次认出会挪的那一块才盖上，holdSpeed、holdAfter、settleMax、settleCap 这几个数照 App 抄的）。手指带着
    // 走的每一帧盖着的那一层都跟着手指走（这一帧走的和手指走的差不到一半），手指按着、惯性带着时不往回退，撤掉以后在路上的都到了，
    // 那头停在手指停下的那一行；到顶了空着的有数、停在顶上。panel：拖的是屏幕上的一块（ScreenPanel）；收方向键的一格翻 key 行（step：
    // 上一次记下的），分几帧翻完（实测 Claude Code 2.1.358 的 /btw：一次收到 6 下，18 行分 13、4、1 三帧；3 下的 9 行分 6、3），到了头
    // 只翻得了一截；一下几行写在修饰里的（strides）照写的翻，几下前后脚到、一起读到的一下都不翻
    struct Lcg {
        var s: UInt64
        mutating func unit() -> Double {
            s = s &* 6364136223846793005 &+ 1442695040888963407
            return Double(s >> 11) / Double(1 << 53)
        }
    }
    func drag(claude: Bool, plan: [(dur: Double, v: Double)], fling: Double = 0, top: Int = 400, rtt: Double = 0.08,
              stall: (at: Double, dur: Double)? = nil, spikes: Double = 0, known: Bool = true, hz: Double = 120,
              panel: ScreenPanel? = nil, key: Int = 1, step: Int = 1, seed: UInt64)
        -> (bad: Int, moving: Int, blank: Double, rest: Int, final: Int, ended: Bool, back: Double, jump: Int) {
        var rng = Lcg(s: seed &* 7919 &+ 17)
        // 每一帧多长：App 照屏幕最高（120）走，主线程跟不上时降到 60（FramePacer）
        let region = panel.map { 1..<($0.rows.count - 1) } ?? 1..<34, dt = 1.0 / hz
        let arrows = panel?.means == .keys || panel?.means == .shifted, strides = panel?.means == .strides
        var pacer = WheelPacer(means: panel?.means ?? .mouse, panel: panel, screen: 40, rtt: 0.1, leading: true, step: step)
        var follow = ScrollFollow(), tape = ScrollTape(keep: ScrollTape.keep(rows: 40))
        var writes: [(at: Double, n: Int)] = [], frames: [(at: Double, at2: Int)] = []
        var remote = 0, seen = 0, lastUp = 0.0, lastDown = 0.0, lastWrite = -10.0
        // 收方向键的：收到了还没翻的几行、下一帧什么时候翻；传回来的一帧（几帧攒在一起的）里挪得最多的几行
        var pending = 0, turn = 0.0, jump = 0
        // spikes：这么多的一次晚到 0.15–0.35 秒（Wi-Fi 时不时卡一下、那头画一帧慢）
        func oneWay() -> Double {
            let d = rtt / 2 * (1 + 0.3 * (rng.unit() * 2 - 1))
            return spikes > 0 && rng.unit() < spikes ? d + 0.15 + 0.2 * rng.unit() : d
        }
        // 卡住的那一段里该到的（上下行都是）卡完了才到
        func late(_ t: Double) -> Double { stall.map { t >= $0.at && t < $0.at + $0.dur ? $0.at + $0.dur : t } ?? t }
        // 到了的几下那头翻（像 Claude Code 的照它的样子多翻、少翻），画好的一帧（挪得多的分两帧）传回来
        func deliver(until t: Double) {
            while arrows {
                if let w = writes.first, w.at <= t, pending == 0 || w.at <= turn {
                    writes.removeFirst()
                    if pending == 0 { turn = max(turn, w.at + 0.003) }
                    pending += w.n * key
                } else if pending != 0, turn <= t {
                    let n = min(abs(pending), max(4, abs(pending) * 3 / 4)) * pending.signum(), before = remote
                    pending -= n
                    remote = max(0, min(top, remote + n))
                    lastDown = max(lastDown, late(turn + oneWay()))
                    turn += 0.016
                    if remote != before { frames.append((lastDown, remote)) }
                } else {
                    return
                }
            }
            while strides, let w = writes.first, w.at <= t {
                let same = writes.prefix { $0.at - w.at < 0.002 }.count
                writes.removeFirst(same)
                let to = max(0, min(top, remote + w.n))
                guard same == 1, to != remote else { continue }
                jump = max(jump, abs(to - remote))
                remote = to
                lastDown = max(lastDown, late(w.at + 0.016 + oneWay()))
                frames.append((lastDown, remote))
            }
            while let w = writes.first, w.at <= t {
                writes.removeFirst()
                var lines = abs(w.n)
                if claude {
                    let gap = w.at - lastWrite
                    if lines > 3 { lines += Int((Double(lines - 3) * 0.6).rounded()) }
                    if gap < 0.04 { lines = Int((Double(lines) * 1.5).rounded()) }
                    if gap >= 0.3, rng.unit() < 0.5 { lines -= 1 }
                }
                lastWrite = w.at
                let before = remote
                remote = max(0, min(top, remote + (w.n > 0 ? lines : -lines)))
                guard remote != before else { continue }
                let parts = claude && abs(remote - before) > 5 ? 2 : 1
                for part in 1...parts {
                    lastDown = max(lastDown, late(w.at + 0.003 * Double(part) + oneWay()))
                    frames.append((lastDown, part == parts ? remote : before + (remote - before) / 2))
                }
            }
        }
        func bounds() -> (lo: Double, hi: Double)? {
            guard let c = tape.covered else { return nil }
            return (Double(region.upperBound - c.upperBound), Double(region.lowerBound - c.lowerBound))
        }
        let total = plan.reduce(0) { $0 + $1.dur }
        func speed(at t: Double) -> Double {
            var start = 0.0, prev = 0.0
            for s in plan {
                if t < start + s.dur { return t - start < 0.04 ? prev + (s.v - prev) * (t - start) / 0.04 : s.v }
                start += s.dur
                prev = s.v
            }
            return 0
        }
        // 认出过会挪的那一块的一按下就盖上；没认出过的等头一次认出来再盖（App 的 known）
        var covered = known
        if known {
            _ = tape.land(region: region, at: 0)
            if let b = bounds() { follow.bound(lo: b.lo, hi: b.hi) }
        }
        var finger = 0.0, v = 0.0, seenFinger = 0.0, movedAt = 0.0, now = 0.0, stoppedAt = 0.0
        var touching = true, gliding = false, released = false, prevFinger = 0.0, prevPos = 0.0
        var bad = 0, moving = 0, blank = 0.0, rest = 0, ended = false
        // 往回退：手指（惯性）往一个方向走以来盖着的那一层最远到过哪（peak），之后往反方向回来了多少
        var heading = 0.0, peak = 0.0, back = 0.0
        func settle() {
            released = true
            gliding = false
            v = 0
            stoppedAt = now
            finger = Double(pacer.rest(target: finger))
            rest = Int(finger)
            follow.jump(finger)
        }
        while now < total + 6 {
            now += dt
            deliver(until: now)
            // 画好的一帧下一次才认（SwiftTerm 照每秒 60 帧合并着画）
            var latest: Int?
            while let fr = frames.first, fr.at <= now - 1.0 / 60 {
                frames.removeFirst()
                latest = fr.at2
            }
            if let at = latest, at != seen {
                let before = pacer.confirmed
                pacer.moved(at - seen, now: now)
                pacer.fit(region)
                jump = max(jump, abs(at - seen))
                seen = at
                if covered {
                    _ = tape.land(region: region, at: pacer.confirmed)
                } else {
                    covered = true
                    _ = tape.land(region: region, at: before)
                    _ = tape.land(region: region, at: pacer.confirmed)
                    if let b = bounds() { follow.bound(lo: b.lo, hi: b.hi) }
                    if !released {
                        let ahead = pacer.ahead(of: finger)
                        finger += ahead
                        seenFinger += ahead
                        follow.follow(finger)
                    }
                    follow.hold(Double(pacer.confirmed))
                    peak = follow.position
                    heading = Double(pacer.heading)
                }
            }
            if touching {
                if now >= total {
                    touching = false
                    if fling != 0 {
                        gliding = true
                        v = fling
                    } else {
                        settle()
                    }
                } else {
                    finger += speed(at: now) * dt
                    v += ((finger - seenFinger) / dt - v) * (1 - exp(-dt / 0.05))
                    if abs(v) >= 0.5 { movedAt = now }
                }
            } else if gliding {
                finger += v * dt
                v *= pow(0.998, dt * 1000)
                if abs(v) * 14 < 30 { settle() }
            }
            seenFinger = finger
            if !released { follow.follow(finger) }
            let n = released ? pacer.toward(now: now) : pacer.due(target: finger, velocity: v, now: now, hold: touching && now - movedAt > 0.12)
            if n != 0 {
                lastUp = max(lastUp, late(now + oneWay()))
                writes.append((lastUp, n))
            }
            _ = pacer.expire(now: now)
            if released, let goal = pacer.goal, Double(goal) != finger {
                finger = Double(goal)
                follow.jump(finger)
            }
            follow.expect(pacer.expected(now: now))
            if let b = bounds() { follow.bound(lo: b.lo, hi: b.hi) }
            follow.step(dt)
            if !released, covered {
                if let b = bounds() { blank = max(blank, follow.position - b.hi, b.lo - follow.position) }
                if abs(finger - prevFinger) >= 0.02 {
                    moving += 1
                    let ratio = (follow.position - prevPos) / (finger - prevFinger)
                    if !(ratio >= 0.5 && ratio <= 1.5) { bad += 1 }
                }
                let turn = finger > prevFinger + 1e-9 ? 1.0 : finger < prevFinger - 1e-9 ? -1.0 : heading
                if turn != heading {
                    heading = turn
                    peak = prevPos
                }
                peak = heading > 0 ? max(peak, follow.position) : min(peak, follow.position)
                back = max(back, (peak - follow.position) * heading)
            }
            prevFinger = finger
            prevPos = follow.position
            // 停稳了，或者那头这么久没照着发的翻、一共盖了这么久：撤掉（App 的 settleMax、settleCap）
            if released {
                ended = pacer.arrived(now: now) && follow.settled
                if ended || now - max(stoppedAt, pacer.answeredAt) > max(1.5, 6 * pacer.rtt) || now - stoppedAt > 4 { break }
            }
        }
        // 撤掉以后还在路上的照样到：那头最后停在哪
        deliver(until: .infinity)
        if arrows { rest = pacer.goal ?? rest }   // 到了头、一格翻几行的停不住的那一行：照最后定下来的
        return (bad, moving, blank, rest, remote, ended, back, jump)
    }
    let plans: [(name: String, plan: [(dur: Double, v: Double)], fling: Double)] = [
        ("慢慢拖", [(1.5, 12)], 0), ("拖了甩出去", [(1.0, 30)], 30), ("忽快忽慢", [(0.6, 10), (0.5, 35), (0.4, 5), (0.6, 25)], 0),
        ("拖过去又拖回来", [(0.8, 20), (0.8, -20)], 0),
    ]
    for claude in [false, true] {
        for plan in plans {
            var bad = 0, moving = 0, off = 0, ended = true
            for seed in UInt64(1)...6 {
                let r = drag(claude: claude, plan: plan.plan, fling: plan.fling, seed: seed)
                bad += r.bad
                moving += r.moving
                off = max(off, abs(r.final - r.rest))
                ended = ended && r.ended
            }
            let who = claude ? "像 Claude Code" : "像 Codex"
            check(moving > 0 && bad * 100 <= moving, "隔着网络拖（\(who)，\(plan.name)）：跟着手指走：没跟上的 \(bad) / \(moving) 帧")
            check(ended && off <= (claude ? 1 : 0), "隔着网络拖（\(who)，\(plan.name)）：松手以后那头停在手指停下的那一行（差 \(off)）、停稳了")
        }
        var blank = 0.0, stops: Set<Int> = []
        for seed in UInt64(1)...6 {
            let r = drag(claude: claude, plan: [(1.0, 30)], top: 10, seed: seed)
            blank = max(blank, r.blank)
            stops.insert(r.rest)
            stops.insert(r.final)
        }
        check(blank <= 6 && stops == [10], "隔着网络拖（\(claude ? "像 Claude Code" : "像 Codex")）到顶：空着的最多 \(blank) 行，停在顶上：\(stops.sorted())")
        // 松手后 0.1 秒起网络卡了 0.25 秒（上下行都晚到）、来回 0.3 秒时快拖急停：晚到的不当被吞了再要一遍，往回退得多也退得完
        var off = 0
        for seed in UInt64(1)...6 {
            let s = drag(claude: claude, plan: [(1.0, 30)], stall: (1.1, 0.25), seed: seed)
            let far = drag(claude: claude, plan: [(0.8, 50)], rtt: 0.3, seed: seed)
            off = max(off, abs(s.final - s.rest), abs(far.final - far.rest))
        }
        check(off <= (claude ? 1 : 0), "隔着网络拖（\(claude ? "像 Claude Code" : "像 Codex")）：网络卡了一下、来回长，撤掉以后那头也停在手指停下的那一行（差 \(off)）")
        // 手指按着、惯性带着时盖着的那一层不往回退（2026-12-05 真机上 Claude Code 里按着时画面自己往最新的那头退几行）：时不时晚到一阵的
        // （在路上的不指望了）、来回长的、拖了按住的、到顶了按住的、甩出去的；没认出过会挪的那一块的（头一次盖上时那头已经翻过了手指）。
        // 不晚到的那几种松手以后也照旧停准、没认出过的照旧跟得上
        let backs: [(name: String, plan: [(dur: Double, v: Double)], fling: Double, top: Int, rtt: Double, spikes: Double, known: Bool)] = [
            ("晚到一阵", [(1.0, 40)], 0, 400, 0.08, 0.1, true),
            ("晚到一阵、拖了按住", [(0.5, 30), (0.8, 0)], 0, 400, 0.08, 0.1, true),
            ("晚到一阵、甩出去", [(1.0, 30)], 30, 400, 0.08, 0.1, true),
            ("来回 0.3 秒", [(0.8, 50)], 0, 400, 0.3, 0, true),
            ("到顶按住", [(0.5, 30), (1.0, 0)], 0, 10, 0.08, 0, true),
            ("头一次盖上、慢慢拖", [(1.2, 8)], 0, 400, 0.08, 0, false),
            ("头一次盖上、越拖越快", [(0.2, 4), (0.3, 15), (0.6, 30)], 0, 400, 0.08, 0, false),
            ("头一次盖上、拖了按住", [(0.3, 10), (0.8, 0)], 0, 400, 0.08, 0, false),
            ("头一次盖上、晚到一阵", [(1.0, 20)], 0, 400, 0.08, 0.1, false),
        ]
        for b in backs {
            let who = "\(claude ? "像 Claude Code" : "像 Codex")，\(b.name)"
            var back = 0.0, off = 0, bad = 0, moving = 0
            for seed in UInt64(1)...6 {
                let r = drag(claude: claude, plan: b.plan, fling: b.fling, top: b.top, rtt: b.rtt, spikes: b.spikes, known: b.known, seed: seed)
                back = max(back, r.back)
                off = max(off, abs(r.final - r.rest))
                bad += r.bad
                moving += r.moving
            }
            check(back <= 0.25, "隔着网络拖（\(who)）：手指按着、惯性带着时画面不往回退（最多退 \(back) 行）")
            if b.spikes == 0 {
                check(off <= (claude ? 1 : 0), "隔着网络拖（\(who)）：松手以后那头停在手指停下的那一行（差 \(off)）")
            }
            if b.spikes == 0, !b.known {
                check(bad * 100 <= moving, "隔着网络拖（\(who)）：盖上以后跟着手指走：没跟上的 \(bad) / \(moving) 帧")
            }
        }
        // 主线程跟不上、降到每秒 60 帧时（FramePacer）：照样跟着手指走，松手以后那头停在手指停下的那一行
        for plan in plans {
            var bad = 0, moving = 0, off = 0, ended = true
            for seed in UInt64(1)...6 {
                let r = drag(claude: claude, plan: plan.plan, fling: plan.fling, hz: 60, seed: seed)
                bad += r.bad
                moving += r.moving
                off = max(off, abs(r.final - r.rest))
                ended = ended && r.ended
            }
            let tag = "\(claude ? "像 Claude Code" : "像 Codex")，\(plan.name)，每秒 60 帧"
            check(moving > 0 && bad * 100 <= moving, "隔着网络拖（\(tag)）：跟着手指走：没跟上的 \(bad) / \(moving) 帧")
            check(ended && off <= (claude ? 1 : 0), "隔着网络拖（\(tag)）：松手以后那头停在手指停下的那一行（差 \(off)）、停稳了")
        }
    }
    // 拖屏幕上自己滚的一块（ScreenPanel，照真的几屏的大小）：Claude Code 的 /btw 一下方向键翻 3 行（上一次记下了的、头一次要学的），
    // Antigravity、Codex 的一下一行，评审的窗口一下几行写在键里（全屏界面里收滚轮）。照样跟着手指走、不往回退，松手停在停得住的、离手指
    // 最近的那一行；到了头停在头上
    let blocks: [(name: String, panel: ScreenPanel, key: Int, step: Int)] = [
        ("/btw", ScreenPanel(means: .shifted, rows: 7..<38), 3, 3), ("/btw 头一次", ScreenPanel(means: .shifted, rows: 7..<38), 3, 1),
        ("/btw 手机上", ScreenPanel(means: .shifted, rows: 6..<21), 3, 3), ("agy 的 /btw", ScreenPanel(means: .keys, rows: 3..<34, above: 60), 1, 1),
        ("Codex 的记录", ScreenPanel(means: .keys, rows: 1..<40), 1, 1), ("评审", ScreenPanel(means: .strides, rows: 5..<26, above: 60), 1, 1),
        ("评审 手机上", ScreenPanel(means: .strides, rows: 4..<12, above: 60), 1, 1), ("评审 全屏", ScreenPanel(means: .mouse, rows: 22..<30, above: 60), 1, 1),
    ]
    for b in blocks {
        let wheel = b.panel.means == .mouse
        var bad = 0, moving = 0, off = 0, back = 0.0, far = 0.0, ended = true
        for plan in plans {
            for seed in UInt64(1)...3 {
                let r = drag(claude: wheel, plan: plan.plan, fling: plan.fling, panel: b.panel, key: b.key, step: b.step, seed: seed)
                bad += r.bad
                moving += r.moving
                off = max(off, abs(r.final - r.rest))
                back = max(back, r.back)
                ended = ended && r.ended
                // 松手停在离手指最近的、停得住的那一行（一格 3 行的差不到一格半）：和一格一行时停的比
                if plan.fling == 0, !wheel {
                    let one = drag(claude: false, plan: plan.plan, panel: b.panel, key: 1, step: 1, seed: seed)
                    far = max(far, abs(Double(r.rest - one.rest)))
                }
            }
        }
        check(moving > 0 && bad * 20 <= moving && back <= 0.25, "拖屏幕上的一块（\(b.name)）：跟着手指走（没跟上的 \(bad) / \(moving) 帧）、不往回退（\(back) 行）")
        check(ended && off <= (wheel ? 1 : 0) && far <= 2, "拖屏幕上的一块（\(b.name)）：松手停在离手指最近的、停得住的那一行（差 \(off)，离手指 \(far) 行）")
        var stops: Set<Int> = [], slow = 0.0, miss = 0
        for seed in UInt64(1)...3 {
            stops.insert(drag(claude: wheel, plan: [(1.0, 30)], top: 10, panel: b.panel, key: b.key, step: b.step, seed: seed).final)
            for (rtt, spikes) in [(0.3, 0.0), (0.08, 0.1)] {
                let r = drag(claude: wheel, plan: [(0.6, 10), (0.5, 35), (0.4, 5), (0.6, 25)], rtt: rtt, spikes: spikes, panel: b.panel, key: b.key, step: b.step, seed: seed)
                slow = max(slow, r.back)
                miss = max(miss, abs(r.final - r.rest))
            }
        }
        check(stops == [10], "拖屏幕上的一块（\(b.name)）：到顶停在顶上：\(stops.sorted())")
        check(slow <= 0.25 && miss <= (wheel ? 1 : 0), "拖屏幕上的一块（\(b.name)）：来回长、时不时晚到一阵：不往回退（\(slow) 行），停准（差 \(miss)）")
    }
}

// 屏幕上自己滚的一块（ScreenPanel）：照真的几屏造（Claude Code 2.1.358、Codex 0.180.0、Antigravity CLI 1.6.6）。认错了方向键会发到输入框里，
// 像又不是的都要认不出来
do {
    let rule = String(repeating: "─", count: 44)
    let prompt = ["", rule, "❯", rule, "  ⏵⏵ auto mode on · ← for agents", "                        ◐ medium · /effort", ""]
    func find(_ tool: String, _ rows: [String], cols: Int = 44, mouse: Bool = false, bar: ScreenPanel.Bar? = nil, _ row: Int, _ col: Int = 5) -> ScreenPanel? {
        ScreenPanel.find(tool: tool, rows: rows, cols: cols, mouse: mouse, bar: bar, row: row, col: col)
    }

    // Claude Code 的 /btw（44×24，问的话长、提示折成两行）：从第 first 条露起
    func aside(_ first: Int) -> [String] {
        ["", "❯ /btw what is the list, and why is this", "  question so long that it certainly has to", "  wrap on a narrow phone screen?", "",
         "  /btw what is the list, and why is this qu…", ""] + (0..<13).map { "    - SIDE line \(first + $0) of 80" }
            + ["", "  ↑/↓ to scroll · c to copy · f to fork ·", "  esc to close", ""]
    }
    let btw = ScreenPanel(means: .shifted, rows: 6..<21)
    check([5, 6, 12, 20, 22, 23].allSatisfy { find("claude", aside(1), $0) == btw } && find("claude", aside(1), 3) == nil && find("claude", aside(1), 0) == nil,
          "自己滚的一块：Claude Code 的 /btw 收带 ⇧ 的方向键，按在它上面那几行对话上的不是")
    let short = Array(aside(1)[4..<20]) + ["  ↑/↓ to scroll · c to copy · f to fork · esc to close", ""]
    check(find("claude", short, 8) == ScreenPanel(means: .shifted, rows: 2..<16), "自己滚的一块：提示只有一行的 /btw")
    check(find("claude", Array(aside(1).dropLast()) + prompt, 12) == nil && find("claude", aside(1).map { $0.replacingOccurrences(of: "esc to ", with: "or ") }, 12) == nil,
          "自己滚的一块：对话里写着那句提示、下面还有输入框的不是；没说 esc 的不是")
    let line = String(repeating: "▔", count: 44)
    let full = ["❯ hello", "", "⏺ ok, done.", "", line] + aside(1)[5...]
    check(find("claude", full, mouse: true, 10) == ScreenPanel(means: .mouse, rows: 6..<21) && find("claude", full, mouse: true, 2) == ScreenPanel(means: .mouse, rows: 0..<4)
          && find("claude", full.map { $0 == line ? "" : $0 }, mouse: true, 10) == nil,
          "自己滚的一块：全屏界面里的 /btw 收滚轮，线上面的是对话；没有那条线的照整个屏幕")
    check(find("codex", aside(1), 12) == nil && find("", aside(1), 12) == nil && find("claude", aside(1), 24) == nil && find("claude", [], 0) == nil,
          "自己滚的一块：别的工具不照 Claude Code 的认；屏幕外面的不是")

    // 评审的窗口（44×24）：上面还有 up 行，里面露着 6 行
    func framed(_ inner: [String], close: String = "✕") -> [String] {
        ["╭" + String(repeating: "─", count: 40) + close + "─╮"] + inner.map { "│ " + $0 + String(repeating: " ", count: 40 - $0.count) + " │" }
            + ["╰" + String(repeating: "─", count: 42) + "╯"]
    }
    func review(_ up: Int, of all: Int = 60, close: String = "✕", title: String = "↑↓ 翻看 · Esc 关上 · gpt") -> [String] {
        let down = all - up - 6
        let more = [up > 0 ? "↑ \(up) more" : "", down > 0 ? "↓ \(down) more" : ""].filter { !$0.isEmpty }.joined(separator: " · ")
        return ["⏺ ok, done.", "", ""] + framed([title, ""] + (0..<6).map { "- finding \(up + $0)" } + [more, "", "ask: ..."], close: close)
            + [""] + prompt
    }
    func window(_ up: Int?) -> ScreenPanel { ScreenPanel(means: .strides, rows: 4..<12, above: up) }
    check([3, 4, 8, 12, 14, 15].allSatisfy { find("claude", review(20), $0) == window(20) } && [1, 2, 16, 18].allSatisfy { find("claude", review(20), $0) == nil },
          "自己滚的一块：评审的窗口收写着几行的键，按在框外面的不是")
    check(find("claude", review(0), 8) == window(0) && find("claude", review(54), 8) == window(54) && find("claude", review(20, of: 1300), 8) == window(20)
          && find("claude", review(1234, of: 2000).map { $0.replacingOccurrences(of: "↑ 1234", with: "↑ 1,234") }, 8) == window(1234),
          "自己滚的一块：窗口里写着上面还有几行（到头的只写一半）")
    let still = review(20).map { ScreenPanel.isMore($0) ? "│" + String(repeating: " ", count: 42) + "│" : $0 }
    check(find("claude", still, 8) == nil && find("claude", review(20, close: "─"), 8) == nil && find("claude", review(20, title: "Esc 关上 · gpt"), 8) == nil
          && find("claude", still, mouse: true, 8) == ScreenPanel(means: .mouse, rows: 4..<15),
          "自己滚的一块：没写还有几行的（装得下）、不是窗口的框（没有 ✕）、标题不是「↑↓ 翻看」开头的（别的 mod 的窗口、旧版 cca 的）在普通屏幕上不是")
    check(find("claude", review(20), mouse: true, 8) == ScreenPanel(means: .mouse, rows: 4..<12, above: 20)
          && find("claude", review(20), mouse: true, 1) == ScreenPanel(means: .mouse, rows: 0..<3) && find("claude", review(20), mouse: true, 18) == nil,
          "自己滚的一块：全屏界面里窗口上面的是对话，下面的照整个屏幕")
    check(ScreenPanel.isMore("│ ↑ 45 more · ↓ 19 more │") && ScreenPanel.isMore("↓ 1,204 more") && !ScreenPanel.isMore("│ and 45 more │") && !ScreenPanel.isMore("│ ↑ more │")
          && !ScreenPanel.isMore("↑ 1 more · ↓ 2 more · 3") && !ScreenPanel.isMore(""), "自己滚的一块：哪一行写着还有几行")

    // 停靠在右边的（100 列，竖线在第 60 列、一直到第 34 行）：左边是对话（里面有张顶到第 0 行的表格），底下是输入框
    let docked = (0..<40).map { r -> String in
        guard r < 35 else { return r == 35 || r == 37 ? String(repeating: "─", count: 100) : r == 36 ? "❯" : "" }
        let left = r < 12 ? "│ a \(r)" + String(repeating: " ", count: 20 - "\(r)".count) + "│ b │" : "talk \(r)"
        let right = r == 0 ? String(repeating: " ", count: 38) + "✕" : r == 31 ? "↑ 54 more" : r == 33 ? "ask: ..." : "- finding \(r)"
        return left + String(repeating: " ", count: 60 - left.count) + "│" + right
    }
    let cells = docked.map { [Character]($0) }
    let bar = ScreenPanel.Bar.find(rows: 40, cols: 100) { $1 < cells[$0].count ? cells[$0][$1] : nil }
    check(bar == ScreenPanel.Bar(col: 60, rows: 35) && ScreenPanel.Bar.find(rows: 40, cols: 100) { r, c in r < 7 && c == 60 ? "│" : nil } == nil
          && ScreenPanel.wantsBar(tool: "claude", mouse: true, first: docked[0]) && !ScreenPanel.wantsBar(tool: "claude", mouse: false, first: docked[0])
          && !ScreenPanel.wantsBar(tool: "codex", mouse: true, first: docked[0]) && !ScreenPanel.wantsBar(tool: "claude", mouse: true, first: docked[1]),
          "自己滚的一块：停靠着的窗口的竖线是最右边那一条，不到 8 行的不算；没有 ✕ 的不找")
    check(find("claude", docked, cols: 100, mouse: true, bar: bar, 10, 80) == ScreenPanel(means: .mouse, rows: 0..<35, cols: 61..<100, above: 54)
          && find("claude", docked, cols: 100, mouse: true, bar: bar, 10, 20) == ScreenPanel(means: .mouse, rows: 0..<35, cols: 0..<60)
          && find("claude", docked, cols: 100, mouse: true, bar: bar, 36, 20) == nil && find("claude", docked, cols: 100, mouse: true, 10, 80) == nil,
          "自己滚的一块：停靠着的窗口、它左边的对话各看各的几列")

    // Antigravity 的 /btw（展开了的，44×24）
    func agy(_ first: Int, _ hint: String? = nil) -> [String] {
        ["  /work", "", " ┃ /btw what is the list", " ┃"] + (0..<14).map { " ┃   • SIDE line \(first + $0) of 80" }
            + (hint.map { [$0] } ?? [" ┃ ↑/↓ to scroll (\(first)-\(first + 13) of 80) — Tab to", " ┃ collapse · Enter/Esc to dismiss"]) + [rule, ">", rule, "? for shortcuts"]
    }
    check([2, 3, 10, 18, 19].allSatisfy { find("agy", agy(52), $0) == ScreenPanel(means: .keys, rows: 2..<18, above: 51) } && [0, 1, 20, 21].allSatisfy { find("agy", agy(52), $0) == nil },
          "自己滚的一块：Antigravity 展开了的 /btw 收方向键")
    check(find("agy", agy(1, " ┃ ... (truncated) — Tab to expand · Enter/Esc to dismiss"), 10) == nil && find("agy", agy(52).map { $0 == rule ? "" : $0 }, 10) == nil
          && find("agy", agy(52), mouse: true, 10) == nil && find("claude", agy(52), 10) == nil,
          "自己滚的一块：没展开的、下面不是输入框的、开着鼠标上报的不是")

    // Codex 翻着看的几屏
    let pager = ["/ T R A N S C R I P T / / / / / / / / / / / /", "› hello"] + (0..<19).map { "  • line \($0)" } + ["⌃space select", " ↑/↓ to scroll · pgup/pgdn to page", " q close"]
    check(find("codex", pager, 0) == ScreenPanel(means: .keys, rows: 1..<24) && find("codex", ["/ D I F F / / / / /"] + pager[1...], 23) == ScreenPanel(means: .keys, rows: 1..<24)
          && find("codex", pager, mouse: true, 5) == nil && find("claude", pager, 5) == nil && find("codex", Array(pager[1...]), 5) == nil
          && find("codex", ["/ d i f f / / / / /"] + pager[1...], 5) == nil && find("codex", ["/ A / B /"] + pager[1...], 5) == nil,
          "自己滚的一块：Codex 的记录、/diff 收方向键，对话不是")

    check(ScreenPanel.plain("a\0b\0 \0") == "a b" && ScreenPanel.plain("\0\0") == "" && ScreenPanel.plain("  对话 ") == "  对话", "自己滚的一块：没写过的格子当空格，行尾的空白去掉")
    let side = ScreenPanel(means: .mouse, rows: 0..<35, cols: 61..<100, above: 54)
    check(side.inside(row: 40, col: 5) == (34, 61) && side.inside(row: 3, col: 120) == (3, 99) && btw.inside(row: 2, col: 200) == (6, 200) && btw.inside(row: 9, col: 3) == (9, 3),
          "自己滚的一块：手指拖出去了的滚轮也报在它里面")
    func bytes(_ n: Int, _ means: ScreenPanel.Means, app: Bool = false) -> String { String(decoding: ScreenPanel.bytes(n, means, app: app), as: UTF8.self) }
    check(bytes(2, .keys) == "\u{1b}[A\u{1b}[A" && bytes(-1, .keys, app: true) == "\u{1b}OB" && bytes(1, .shifted, app: true) == "\u{1b}[1;2A" && bytes(-2, .shifted) == "\u{1b}[1;2B\u{1b}[1;2B"
          && bytes(0, .keys) == "" && bytes(3, .mouse) == "", "自己滚的一块：方向键怎么写")
    check((1...7).allSatisfy { bytes($0, .strides) == "\u{1b}[1;\($0 + 1)A" && bytes(-$0, .strides) == "\u{1b}[1;\($0 + 1)B" }
          && (8...14).allSatisfy { bytes($0, .strides) == "\u{1b}[18;\($0 - 6)~" && bytes(-$0, .strides) == "\u{1b}[19;\($0 - 6)~" }
          && bytes(20, .strides, app: true) == "\u{1b}[18;8~" && bytes(0, .strides) == "", "自己滚的一块：一下几行写在修饰里，1～7 行方向键、8～14 行 F7、F8")
    check(window(3).same(as: window(40)) && !window(3).same(as: btw) && !window(3).same(as: nil)
          && btw.cap == 10 && window(3).cap == 6 && window(nil).cap == 3 && btw.burst(6) == 6 && window(3).burst(14) == 6
          && ScreenPanel(means: .mouse, rows: 4..<12, above: 3).burst(8) == 4, "自己滚的一块：还是不是那一块、一次最多几格")

    // 只看那一块的几行（ScreenWatch）：说的都是屏幕上的行
    var w = ScreenWatch(rows: aside(40), panel: btw)
    check(w.rows.count == 15 && w.region == nil && w.see(aside(37), panel: btw, at: 1) == .moved(ScreenShift(k: 3, top: 7, bottom: 20)) && w.region == 7..<20
          && ScreenWatch(rows: aside(40), region: 7..<20, panel: btw).region == 7..<20 && ScreenWatch(rows: aside(40), region: 2..<20, panel: btw).region == nil,
          "只看一块：/btw 往回翻 3 行，挪的是屏幕上的第 7..<20 行")
    check(w.see(aside(37), panel: nil, at: 2) == .unsure && w.missing && !w.gone(now: 2.1) && w.see(aside(34), panel: btw, at: 2.15) == .moved(ScreenShift(k: 3, top: 7, bottom: 20))
          && !w.missing && !w.gone(now: 9), "只看一块：有一帧不在（画了一半）先不发，回来了接着认")
    _ = w.see(aside(34), panel: nil, at: 3)
    _ = w.see(aside(34), panel: nil, at: 3.1)
    check(w.missing && !w.gone(now: 3.19) && w.gone(now: 3.21), "只看一块：不见了 0.2 秒：没了")
    var moved = ScreenWatch(rows: aside(40), panel: btw)
    _ = moved.see(aside(40), panel: ScreenPanel(means: .shifted, rows: 4..<21), at: 1)
    check(moved.missing && moved.gone(now: 1), "只看一块：换了地方（长高了）马上算没了")

    // 窗口里只露 6 行：它自己写着上面还有几行，一下挪得再多也认得出；只写了数、别的还没画完的不算
    func seen(_ from: Int, _ to: [String], _ up: Int?) -> (ScreenWatch.Seen, Bool) {
        var w = ScreenWatch(rows: review(from), panel: window(up == nil ? nil : from))
        let s = w.see(to, panel: window(up), at: 1)
        return (s, w.stirred)
    }
    check(seen(40, review(39), 39).0 == .moved(ScreenShift(k: 1, top: 6, bottom: 12)) && seen(40, review(35), 35).0 == .moved(ScreenShift(k: 5, top: 6, bottom: 12))
          && seen(20, review(29), 29).0 == .moved(ScreenShift(k: -9, top: 6, bottom: 12)), "只看一块：照窗口自己写的数认：1 行、5 行（只剩一行对得上）、9 行（一行都不剩）")
    let half = seen(40, review(40), 35), blind = seen(40, review(35), nil)
    check(half.0 == .unsure && !half.1 && blind.0 == .unsure && blind.1, "只看一块：数变了、画面还没动的等下一帧；没写数的一下挪 5 行认不出来，只知道动了")

    // 一格翻几行照传回来的学（WheelPacer）：先发一格看看，见到了再接着发；次数、没见到的几行都不超过这一块装得下的
    func pacer(_ means: ScreenPanel.Means, _ panel: ScreenPanel?) -> WheelPacer { WheelPacer(means: means, panel: panel, screen: 24, rtt: 0.1, leading: true) }
    var k = pacer(.shifted, btw)
    let whole = pacer(.keys, nil), tall = pacer(.strides, ScreenPanel(means: .strides, rows: 4..<25, above: 3)), full24 = pacer(.mouse, ScreenPanel(means: .mouse, rows: 4..<12, above: 3))
    check(k.burst == 6 && k.rush == 7 && k.cap == 10 && k.learns && k.step == 1 && whole.rush == 12 && !whole.learns && pacer(.strides, window(3)).burst == 6
          && tall.burst == 14 && tall.rush == 14 && !tall.learns && full24.burst == 3 && full24.rush == 4 && !full24.learns,
          "一格几行：只有收方向键的一块要学；一次最多几格照那一块多高")
    let one = k.due(target: 10, velocity: 40, now: 1), none = k.due(target: 12, velocity: 40, now: 1.06)
    k.moved(3, now: 1.1)
    let some = k.due(target: 13, velocity: 40, now: 1.12)
    check(one == 1 && none == 0 && k.step == 3 && k.confirmed == 3 && some == 2 && k.asked == 9, "一格几行：头一格一共翻了 3 行，接着一次发 2 格（不到 7 行）：\(one) \(none) \(some)")
    k.moved(6, now: 1.2)
    check(k.rest(target: 16.4) == 15 && k.rest(target: 16.6) == 18 && k.toward(now: 1.3) == 2, "一格几行：松手停在停得住的、离手指最近的那一行")
    k.moved(1, now: 1.4)   // 到头了，两格只翻了一行
    _ = k.expire(now: 2.2)
    check(k.goal == 10 && k.confirmed == 10 && !k.pending && k.toward(now: 2.3) == 0 && k.arrived(now: 2.9), "一格几行：到了头停在那头停下的地方")

    // 画面动了、可认不出挪了几行：手指走几行就发几格，不当没翻一遍一遍再要
    var b = pacer(.shifted, btw)
    var sent = 0
    for i in 0..<240 {
        let t = 1 + Double(i) / 60, f = min(20, Double(i) / 3)
        let n = b.due(target: f, velocity: f < 20 ? 20 : 0, now: t, hold: f >= 20 && t > 2.2)
        sent += n
        if n != 0 || i % 7 == 3 { b.stirred() }
        _ = b.expire(now: t)
    }
    check(b.blind && sent > 5 && sent <= 24, "认不出挪了几行：手指走 20 行一共发 \(sent) 格，按着不动不再发")

    // 一下几行写在键里的（评审的窗口）：一次只一下在路上，传回来（或者该传回来的时候过了）才有下一下；只翻了一截的是碰到了头，剩下的不等
    var s = pacer(.strides, ScreenPanel(means: .strides, rows: 4..<25, above: 60))
    let first = s.due(target: 6, velocity: 30, now: 1), held = s.due(target: 12, velocity: 30, now: 1.2)
    s.moved(first, now: 1.21)
    let next = s.due(target: 14, velocity: 30, now: 1.22), lost = s.due(target: 20, velocity: 30, now: 1.6)
    check(first > 6 && first <= 14 && held == 0 && next > 0 && lost > 0 && s.confirmed == first && s.asked == first + next + lost, "一次只一下在路上：\(first) \(held) \(next) \(lost)")
    var e = pacer(.strides, ScreenPanel(means: .strides, rows: 4..<25, above: 2))
    let asked = e.due(target: 6, velocity: 30, now: 1)
    e.moved(2, now: 1.1)
    check(asked > 2 && !e.pending && e.expected(now: 1.1) == nil && e.rest(target: 9) == 2 && e.due(target: 1, velocity: -30, now: 1.12) < 0, "只翻了一截：到头了，马上往回翻得动")
}

// 账号风控、多账号关联与 30 天封号防连坐墓碑（Risk.swift、Manage.swift、Launch.swift、Status.swift）
do {
    let mp = { (op: ManageOp) -> String? in op.payload.map { String(decoding: $0, as: UTF8.self) } }
    check(mp(.riskIntercept(on: true)) == #"{"v":1,"op":"risk_set","i":"intercept","on":true}"#
          && mp(.riskIntercept(on: false)) == #"{"v":1,"op":"risk_set","i":"intercept","on":false}"#
          && mp(.riskWatch(tool: "codex", on: true)) == #"{"v":1,"op":"risk_set","i":"codex","on":true}"#
          && mp(.riskWatch(tool: "claude", on: false)) == #"{"v":1,"op":"risk_set","i":"claude","on":false}"#
          && mp(.riskWatch(tool: "vim", on: true)) == nil
          && mp(.riskSafeguard(on: true)) == #"{"v":1,"op":"risk_set","i":"safeguard","on":true}"#
          && mp(.riskSafeguard(on: false)) == #"{"v":1,"op":"risk_set","i":"safeguard","on":false}"#
          && mp(.riskKnob(key: "cooldown", value: 5)) == #"{"v":1,"op":"risk_set","i":"cooldown","x":5}"#
          && mp(.riskKnob(key: "quarantine", value: 0)) == #"{"v":1,"op":"risk_set","i":"quarantine","x":0}"#
          && mp(.riskKnob(key: "unknown", value: 5)) == nil
          && mp(.riskKnob(key: "travel", value: -1)) == nil
          && mp(.riskKnob(key: "travel", value: 10_001)) == nil
          && mp(.riskDefault) == #"{"v":1,"op":"risk_set","i":"default"}"#
          && mp(.riskUnmute(tool: nil, repo: nil)) == #"{"v":1,"op":"risk_unmute"}"#
          && mp(.riskUnmute(tool: "claude", repo: "all")) == #"{"v":1,"op":"risk_unmute","k":"claude","n":"all"}"#
          && mp(.riskUnmute(tool: "codex", repo: "9f8e7d6c5b4a3210")) == #"{"v":1,"op":"risk_unmute","k":"codex","n":"9f8e7d6c5b4a3210"}"#
          && mp(.riskUnmute(tool: "vim", repo: nil)) == nil
          && mp(.riskUnmute(tool: "claude", repo: "BAD")) == nil
          && mp(.riskBan(account: macc)) == #"{"v":1,"op":"risk_ban","a":"0011223344556677"}"#
          && mp(.riskBan(account: "x")) == nil
          && mp(.riskUnbanAccount(account: macc)) == #"{"v":1,"op":"risk_unban","a":"0011223344556677"}"#
          && mp(.riskUnbanAccount(account: "x")) == nil
          && mp(.riskUnbanTomb(tool: "agy", tomb: "c0ffee12")) == #"{"v":1,"op":"risk_unban","k":"agy","n":"c0ffee12"}"#
          && mp(.riskUnbanTomb(tool: "agy", tomb: "xyz")) == nil,
          "MANAGE：风控拦截设置、恢复切号提醒、标记封号与撤销墓碑")
    check(mp(.riskMark(account: macc, item: .plan, value: "ultra")) == #"{"v":1,"op":"risk_mark","a":"0011223344556677","i":"plan","m":"ultra"}"#
          && mp(.riskMark(account: macc, item: .source, value: "bought")) == #"{"v":1,"op":"risk_mark","a":"0011223344556677","i":"source","m":"bought"}"#
          && mp(.riskMark(account: macc, item: .source, value: "")) == #"{"v":1,"op":"risk_mark","a":"0011223344556677","i":"source","m":"default"}"#
          && mp(.riskMark(account: macc, item: .team, value: "this")) == #"{"v":1,"op":"risk_mark","a":"0011223344556677","i":"team","m":"this"}"#
          && mp(.riskMark(account: macc, item: .team, value: "")) == #"{"v":1,"op":"risk_mark","a":"0011223344556677","i":"team","m":"default"}"#
          && mp(.riskMark(account: macc, item: .plan, value: "own")) == nil && mp(.riskMark(account: macc, item: .plan, value: "default")) == nil
          && mp(.riskMark(account: macc, item: .team, value: "unknown")) == nil && mp(.riskMark(account: "x", item: .plan, value: "pro")) == nil,
          "MANAGE：标记 Claude 账号的套餐、来源、是不是这个 Team 给的")

    let lp = { (g: String?) -> String? in
        LaunchAsk.payload(id: "01234567", digest: "0123456789abcdef", cols: 80, rows: 24, grant: g).map { String(decoding: $0, as: UTF8.self) }
    }
    let confirmJSON = #"{"v":1,"ok":false,"code":"risk_confirm","text":"命中高危冲突","risk":{"scope":"risk_exit_collision:claude","default":"no","title":"出口撞车","text":"共用同一节点","how":"建议换节点","choices":[{"grant":"risk_conflict:once","label":"这次照样启动"},{"grant":"bad","label":"无效"}]}}"#
    let badConfirmJSON = #"{"v":1,"ok":false,"code":"risk_confirm","text":"缺选项","risk":{"title":"出口撞车","choices":[]}}"#
    check(LaunchAsk.grantOK("risk_conflict:claude:a1b2c3d4") && !LaunchAsk.grantOK("other") && !LaunchAsk.grantOK("risk_conflict bad")
          && lp("risk_conflict:once") == #"{"v":1,"t":"01234567","h":"0123456789abcdef","c":80,"r":24,"g":"risk_conflict:once"}"#
          && lp("bad") == nil
          && LaunchResult.parse(Bytes(utf8: confirmJSON)) == .riskConfirm(LaunchRiskPrompt(
              scope: "risk_exit_collision:claude", defaultPick: "no", title: "出口撞车", text: "共用同一节点", how: "建议换节点",
              choices: [.init(grant: "risk_conflict:once", label: "这次照样启动")]))
          && LaunchResult.parse(Bytes(utf8: badConfirmJSON)) == .refused(code: "risk_confirm", text: "缺选项"),
          "LAUNCH / LAUNCHED：风控一次性授权与 risk_confirm 确认单")

    let rsHost = HostStatus(json: [
        "v": 1, "machine": "m",
        "risk_settings": [
            "intercept": ["value": true, "default": true],
            "cooldown": ["value": 10, "default": 5, "max": 1440, "choices": [0, 5, 10, 30, 9999]],
            "travel": ["value": 60, "default": 60, "max": 1440, "choices": [0, 30, 60]],
            "quarantine": ["value": 48, "default": 48, "max": 720, "choices": [0, 24, 48]],
        ],
    ], age: 0, received: 0)?.riskSettings
    check(rsHost?.intercept == .init(value: true, defaultValue: true)
          && rsHost?.shown == ["cooldown", "travel", "quarantine"]
          && rsHost?.isCustom == true
          && rsHost?.items["cooldown"]?.options(current: 12) == [0, 5, 10, 12, 30]
          && HostStatus(json: ["v": 1, "machine": "m", "risk_settings": ["cooldown": ["value": 5, "default": 5]]], age: 0, received: 0)?.riskSettings == nil,
          "HostStatus.riskSettings：启动前风控拦截策略")
    // 哪种工具查：新版的 cca 一种工具一项（默认只有 Claude）；旧版的没有，三种都查、没有开关
    let on = ["value": true, "default": true], off = ["value": false, "default": false]
    let rsWatch = HostRiskSettings(json: ["intercept": on, "claude": on, "codex": off, "agy": ["value": true, "default": false], "vim": on])
    check(rsWatch?.watchable == ["claude", "codex", "agy"] && rsWatch?.watches("claude") == true && rsWatch?.watches("codex") == false
          && rsWatch?.watches("agy") == true && rsWatch?.isCustom == true
          && HostRiskSettings(json: ["intercept": on, "claude": on, "codex": off, "agy": off])?.isCustom == false
          && rsHost?.watchable == [] && rsHost?.watches("codex") == true,
          "HostRiskSettings.watch：哪种工具的账号查")
    // 触发 SafeGuard 以后提不提醒：旧版的没有这一项、没有开关
    check(HostRiskSettings(json: ["intercept": off, "safeguard": on])?.safeguard == .init(value: true, defaultValue: true)
          && HostRiskSettings(json: ["intercept": off, "safeguard": on])?.isCustom == false
          && HostRiskSettings(json: ["intercept": off, "safeguard": ["value": false, "default": true]])?.isCustom == true
          && rsWatch?.safeguard == nil && HostRiskSettings(json: ["intercept": off, "safeguard": "x"])?.safeguard == nil,
          "HostRiskSettings.safeguard：触发 SafeGuard 以后提不提醒")

    let ar = AccountStatus(json: [
        "id": macc, "tool": "claude", "name": "a",
        "risk": [
            "score": 85, "level": "high", "banned": false, "hard": true, "cluster": true, "max_link": 78,
            "glance": "疑似封禁 · 85分",
            "suspect": ["code": "oauth_hold", "detail": "OAuthAccountOnHoldError", "at": 1794000100.0],
            "factors": [["code": "exit_collision", "cat": "env", "pts": 45, "hard": true, "title": "同工具共用出口", "advice": "更换独立节点"]],
            "linked": [["name": "备用", "pct": 78, "high": true, "summary": "共用静态出口"]],
        ],
    ])?.risk
    check(ar?.score == 85 && ar?.level == .high && ar?.banned == false && ar?.hardConflict == true && ar?.highCluster == true
          && ar?.maxLinkPct == 78 && ar?.glance == "疑似封禁 · 85分" && ar?.needsWarning == true
          && ar?.suspect == .init(code: "oauth_hold", detail: "OAuthAccountOnHoldError", atEpoch: 1794000100.0)
          && ar?.factors == [.init(code: "exit_collision", category: "env", points: 45, hard: true, title: "同工具共用出口", advice: "更换独立节点")]
          && ar?.linked == [.init(name: "备用", pct: 78, high: true, summary: "共用静态出口")]
          && AccountStatus(json: ["id": macc, "tool": "claude", "name": "a", "risk": ["score": 10, "level": "weird"]])?.risk == nil,
          "AccountStatus.risk：单号风控评估与疑似封禁特征")

    let hr = HostStatus(json: [
        "v": 1, "machine": "m",
        "risk": [
            "tools": [
                "claude": [
                    "custom": 2,
                    "edges": [
                        ["a": macc, "b": macc2, "a_name": "主力", "b_name": "备用", "pct": 78, "high": true,
                         "reasons": [["code": "same_exit", "pct": 78, "text": "共用同一出口节点"]]],
                        ["a": macc, "b": macc, "pct": 50],
                    ],
                    "clusters": [
                        ["ids": [macc, macc2, macc], "names": ["主力", "备用"]],
                        ["ids": [macc], "names": ["单号"]],
                    ],
                    "tombstones": [
                        ["id": "C0FFEE1234567890", "hint": "死号A", "by": "mini", "exits": 2, "repos": 1, "banned": 1794000000.0, "expires": 1796592000.0],
                        ["id": "bad", "hint": "坏编号"],
                    ],
                    "muted": [
                        ["repo": "9F8E7D6C5B4A3210", "label": "docs", "at": 1794000200.0],
                        ["repo": "all", "label": "全部"],
                    ],
                ],
                "vim": ["custom": 1],
            ],
        ],
    ], age: 0, received: 0)?.risk
    check(hr?.highClusters == 1 && hr?.activeTombstones == 1 && hr?.tools["vim"] == nil
          && hr?.tools["claude"]?.customItems == 2
          && hr?.tools["claude"]?.edges.count == 1 && hr?.tools["claude"]?.edges.first?.pct == 78
          && hr?.tools["claude"]?.clusters == [.init(ids: [macc, macc2], names: ["主力", "备用"])]
          && hr?.tools["claude"]?.tombstones.first?.id == "c0ffee1234567890" && hr?.tools["claude"]?.tombstones.first?.shortID == "c0ffee12"
          && hr?.tools["claude"]?.mutedRepos == [.init(repo: "9f8e7d6c5b4a3210", label: "docs", atEpoch: 1794000200.0)]
          && HostRisk.tombIDOK("c0ffee12") && !HostRisk.tombIDOK("c0f") && HostRisk.repoOK("all") && !HostRisk.repoOK("ALL"),
          "HostStatus.risk：多账号关联图谱、30 天封号墓碑与已豁免仓库")

    let cm = HostStatus(json: [
        "v": 1, "machine": "m",
        "cemetery": [
            "total": 6, "active_n": 2, "banned_n": 3, "retired_n": 1, "unknown_n": 1,
            "early_n": 1, "early_pct": 50.0, "s48h": 75.0, "s7d": 75.0, "s14d": 50.0, "s30d": NSNull(),
            "median": 450000, "shortest": 36000, "longest": 864000, "cents": 176320, "avg_cents": 88160, "reqs": 8530,
            "buckets": [["id": "under_48h", "label": "48 小时内", "banned": 1, "active": 1]],
            "curve": [[36000, 75.0], [864000, 50.0], [900000], ["x", 40.0], [950000, 140.0]],
            "plans": [
                ["id": "pro", "label": "Pro", "total": 1, "retired_n": 1, "s48h": 100.0],
                ["id": "max", "label": "Max", "total": 1, "banned_n": 1, "s48h": 100.0, "s7d": 100.0, "s14d": 0.0, "curve": [[864000, 0.0]], "median": 864000, "cents": 112040],
                ["id": "ultra", "label": "Ultra", "total": 2, "active_n": 1, "banned_n": 1, "early_n": 1, "early_pct": 100.0, "s48h": 50.0, "curve": [[36000, 50.0]]],
                ["label": "没有编号"], ["id": "unknown", "label": "没标记", "total": 2, "active_n": 1, "banned_n": 1, "unknown_n": 1],
            ],
            "sources": [["id": "own", "label": "自养", "total": 2], ["id": "bought", "label": "外采", "total": 1], ["id": "unknown", "label": "没标记", "total": 3]],
            "active": [
                ["id": macc, "name": "工作", "plan": "Ultra", "plan_tier": "premium", "plan_group": "ultra", "source": "own", "node": "US-B", "born": 1790000000.0,
                 "cents": 138536, "reqs": 6304],
                ["id": macc2, "name": "备用", "plan": "", "plan_tier": "", "node": "", "early": true],
                ["id": "不是编号", "name": "无效"],
            ],
            "tombs": [
                ["id": "c0ffee1234567890", "tomb_id": "deadbeef", "status": "banned", "reason": "官方提示账号已停用",
                 "name": "主力二号", "plan": "Ultra", "plan_tier": "premium", "plan_group": "ultra", "plan_marked": true, "source": "bought", "node": "US-Burn",
                 "born": 1793900000.0, "end": 1793936000.0, "life": 36000, "early": true, "cents": 64280, "reqs": 3120, "protected": true],
                ["id": "1122334455667788", "status": "banned", "reason": "在「mini」上标记", "name": "书房-1", "plan": "Max", "plan_tier": "advanced", "plan_group": "max",
                 "node": "US-B", "born": 1792400000.0, "end": 1793264000.0, "life": 864000, "cents": 112040, "reqs": 5410],
                ["id": "2233445566778899", "status": "banned", "reason": "", "name": "w***", "plan": "", "plan_tier": "", "node": "", "end": 1793800000.0, "team": "unknown"],
                ["id": "bad@email", "name": "无效"],
            ],
            "retired": [
                ["id": "3344556677889900", "status": "parked", "reason": "已移出账号列表，登录信息还留着", "name": "书房-2", "plan": "Pro",
                 "plan_tier": "standard", "plan_group": "pro", "source": "own", "node": "US-C", "born": 1793000000.0, "end": 1793500000.0, "life": 500000, "cents": 990, "reqs": 12,
                 "team": "this"],
                ["id": "4455667788990011", "status": "removed", "name": "书房-3", "team": "以后的写法"],
            ],
        ],
    ], age: 0, received: 0)?.cemetery
    let cs = cm?.stats
    check(cs?.totalAccounts == 6 && cs?.activeAccounts == 2 && cs?.bannedAccounts == 3 && cs?.retiredAccounts == 1 && cs?.unknownAccounts == 1
          && cs?.earlyAccounts == 1 && cs?.earlyPct == 50.0 && cs?.survival14dPct == 50.0 && cs?.survival30dPct == nil
          && cs?.medianLifespanSecs == 450000 && cs?.bannedCents == 176320 && cs?.bannedAverageCents == 88160 && cs?.bannedRequests == 8530
          && cm?.buckets == [.init(id: "under_48h", label: "48 小时内", banned: 1, active: 1)]
          && cm?.active.map(\.id) == [macc, macc2] && cm?.active.first?.bornEpoch == 1790000000.0 && cm?.active.first?.under48h == false
          && cm?.active.last?.bornEpoch == nil && cm?.active.last?.under48h == true && cm?.active.last?.requests == 0
          && cm?.tombs.first?.tombstoneID == "deadbeef" && cm?.tombs.first?.protected == true && cm?.tombs.first?.lifespanSecs == 36000
          && cm?.tombs.last?.lifespanSecs == nil && cm?.tombs.last?.tombstoneID == nil && cm?.tombs.last?.protected == false
          && cm?.retired.map(\.status) == ["parked", "removed"]
          && cm?.sortedTombs(by: .recent).map(\.name) == ["主力二号", "w***", "书房-1"]
          && cm?.sortedTombs(by: .shortest).map(\.name) == ["主力二号", "书房-1", "w***"]
          && cm?.sortedTombs(by: .longest).map(\.name) == ["书房-1", "主力二号", "w***"]
          && cm?.sortedTombs(by: .cents).map(\.name) == ["书房-1", "主力二号", "w***"]
          && HostStatus(json: ["v": 1, "machine": "m", "cemetery": ["total": 0, "active_n": 0]], age: 0, received: 0)?.cemetery == nil,
          "HostStatus.cemetery：Claude 墓碑：三个列表、说不出用了多久的、几种先后")
    let group = { (axis: HostCemetery.Axis, id: String) in cm?.groups(axis).first { $0.id == id }.flatMap { cm?.only($0, by: axis) } }
    let old = HostStatus(json: ["v": 1, "machine": "m", "cemetery": ["total": 1, "active_n": 1, "active": [["id": macc, "name": "工作", "plan": "Max"]]]], age: 0, received: 0)?.cemetery
    check(cs?.curve == [.init(secs: 36000, pct: 75.0), .init(secs: 864000, pct: 50.0)] && cs?.rates == [75.0, 75.0, 50.0, nil] && cm?.grouped == true
          && cm?.plans.map(\.label) == ["Pro", "Max", "Ultra", "没标记"] && cm?.sources.map(\.id) == ["own", "bought", "unknown"]
          && cm?.plans[1].stats.survival14dPct == 0.0 && cm?.plans[1].stats.survival30dPct == nil && cm?.plans[1].stats.curve == [.init(secs: 864000, pct: 0.0)]
          && cm?.active.map(\.planGroup) == ["ultra", "unknown"] && cm?.active.map(\.source) == ["own", "unknown"] && cm?.active.map(\.planMarkable) == [false, true]
          && cm?.tombs.map(\.planMarked) == [true, false, false] && cm?.tombs.map(\.source) == ["bought", "unknown", "unknown"]
          && group(.plan, "ultra")?.active.map(\.name) == ["工作"] && group(.plan, "ultra")?.tombs.map(\.name) == ["主力二号"] && group(.plan, "ultra")?.retired.isEmpty == true
          && group(.plan, "ultra")?.stats.bannedAccounts == 1 && group(.source, "own")?.retired.map(\.name) == ["书房-2"] && group(.source, "unknown")?.tombs.count == 2
          && old?.grouped == false && old?.stats.curve.isEmpty == true && old?.active.first?.planGroup == "unknown",
          "HostStatus.cemetery：存活率的曲线、按套餐和按来源分的几组、人标的套餐和来源")
    check(cm?.tombs.map(\.team) == [nil, nil, .unknown] && cm?.retired.map(\.team) == [.this, nil] && cm?.teamless == 1 && old?.teamless == 0
          && HostCemetery.MarkItem.allCases.map(\.choices) == [["pro", "max", "ultra"], ["own", "bought"], ["this"]],
          "HostStatus.cemetery：不知道来自哪个 Team 的")
}

// ---- 入口（Route.swift）：服务器有几个地址时的先后和记性。和 cca 的 cli/src/cmd/team/route.rs 的测试是同一组数 ----
do {
    let A = "https://a.example.com:18443", B = "https://b.example.com:18445", C = "https://192.0.2.10:18445"
    let all = [A, B, C]
    let rec = { (url: String, down: [(String, Int, Int)]) in
        RouteRec(url: url, at: 5, down: Dictionary(uniqueKeysWithValues: down.map { ($0.0, RouteRec.Down(n: $0.1, at: $0.2)) }))
    }
    let hp = Routes.hostPort("https://[2001:db8::1]:443/")
    let odd = ["", "b.example.com", "b.example.com:0", "b.example.com:65536", "b.example.com:123456", "b example.com:1", "-b.example.com:1",
               "b.example.com-:1", "[::1:443", "[zz::1]:443", "https://b.example.com:1", "b.example.com:1/", "例.example.com:1",
               String(repeating: "a", count: 76) + ":1234"]
    let many = (0...Routes.altMax).map { "192.0.2.\($0):18445" }
    check(Routes.entryURL("b.example.com:18445") == B && Routes.entryURL("[2001:db8::1]:443") == "https://[2001:db8::1]:443"
          && Routes.entryURL("192.0.2.10:00443") == "https://192.0.2.10:443" && odd.allSatisfy { Routes.entryURL($0) == nil }
          && Routes.hostPort(B)?.host == "b.example.com" && Routes.hostPort(B)?.port == 18445 && hp?.host == "2001:db8::1" && hp?.port == 443
          && Routes.hostPort("https://b.example.com") == nil && Routes.hostPort("https://b.example.com:0") == nil
          && Routes.hostPort("http://b.example.com:18445") == nil && Routes.entryText(B + "/") == "b.example.com:18445"
          && [1, 2, 3, 6, 7, 60].map(Routes.rest) == [1800, 3600, 7200, 57600, 86400, 86400]
          && Routes.entryURLs(["b.example.com:18445", "a.example.com:18443", "nope", "b.example.com:18445", "192.0.2.10:18445"], primary: A) == [B, C]
          && Routes.entryURLs(many, primary: A).count == Routes.altMax,
          "入口的地址：主机:端口 的样子（和 cca 认的一样）、歇多久、重复的和服务器自己的不要、最多 8 个")
    // 机器 1 连不上服务器 A、连得上入口 B：先试 A（没通）、B 通了；以后先走 B，A 歇够了再试一次，还不通就歇得更久
    let fresh = RouteRec()
    let r1 = Routes.settled(all, fresh, good: B, failed: [A], now: 100)
    let r2 = r1.flatMap { Routes.settled(all, $0, good: B, failed: [A], now: 1900) }
    let r3 = r2.flatMap { Routes.settled(all, $0, good: A, failed: [], now: 6000) }
    check(Routes.order(all, fresh, now: 100) == all && r1 == RouteRec(url: B, at: 100, down: [A: .init(n: 1, at: 100)])
          && r1.map { Routes.order(all, $0, now: 200) } == [B, C, A] && r1.flatMap { Routes.settled(all, $0, good: B, failed: [], now: 200) } == nil
          && r1.map { Routes.order(all, $0, now: 100 + 1799) } == [B, C, A] && r1.map { Routes.order(all, $0, now: 100 + 1800) } == [A, B, C]
          && r2 == RouteRec(url: B, at: 100, down: [A: .init(n: 2, at: 1900)])
          && r2.map { Routes.order(all, $0, now: 1900 + 3599) } == [B, C, A] && r2.map { Routes.order(all, $0, now: 1900 + 3600) } == [A, B, C]
          && r3 == RouteRec(url: A, at: 6000) && r3.map { Routes.order(all, $0, now: 6001) } == all,
          "先后跟着通的那个走：连不上的歇 30 分钟、再不通加倍，歇够了先试服务器自己的地址，它通了就回到直连")
    // 一个都不通（断网）：全试一遍，各记一次；还歇着时再试不重复记；网好了上次通的那个先
    let r = rec(B, [(A, 3, 1000)])
    let off = Routes.settled(all, r, good: nil, failed: [B, C, A], now: 1100)
    check(Routes.order(all, r, now: 1100) == [B, C, A] && off == rec(B, [(A, 3, 1000), (B, 1, 1100), (C, 1, 1100)])
          && off.map { Routes.order(all, $0, now: 1200) } == [B, A, C]
          && off.flatMap { Routes.settled(all, $0, good: nil, failed: [B, A, C], now: 1200) } == nil
          && off.flatMap { Routes.settled(all, $0, good: B, failed: [], now: 1300) } == rec(B, [(A, 3, 1000), (C, 1, 1100)])
          && off.map { Routes.order(all, $0, now: 10) } == [A, B, C],
          "一个都不通：各记一次，还歇着时再试不重复记，都歇着时上次通的先；钟被往回拨了的不算歇着")
    // 地址换了（管理员去掉了一个入口、服务器搬了）：不在名单里的记录清掉，上次通的不在了就照名单的先后
    let old = rec(B, [(A, 1, 100), (C, 2, 100)])
    let o2 = Routes.settled([A, C], old, good: C, failed: [], now: 200)
    check(Routes.order([A, C], old, now: 200) == [A, C] && o2 == RouteRec(url: C, at: 200, down: [A: .init(n: 1, at: 100)])
          && o2.flatMap { Routes.settled([A, C], $0, good: B, failed: [B], now: 300) } == nil && o2.map { Routes.order([], $0, now: 300) } == [],
          "地址换了：不在名单里的记录清掉、通了没通都不记，上次通的不在了照名单的先后")
    // 存着的那一份：入口和两条路各记各的；坏了的当没记过
    var net = ServerNet()
    net.alt = [B, C]
    net.api = RouteRec(url: B, at: 100, down: [A: .init(n: 1, at: 100)])
    net.relay = RouteRec(url: C, at: 7)
    let stored = #"{"v":1,"alt":["https://b.example.com:18445","http://x.example.com:1","https://b.example.com:18445",7,"https://c.example.com"],"#
        + #""api":{"url":"u","at":"x","down":{"a":{"n":0,"at":1},"b":{"n":2,"at":9},"c":7}},"relay":[]}"#
    let read = ServerNet(data: Bytes(utf8: stored))
    check(ServerNet(data: net.data) == net && !net.isEmpty && ServerNet(data: nil).isEmpty && ServerNet(data: Bytes(utf8: "{")).isEmpty
          && ServerNet(data: Bytes(utf8: #"{"v":2,"alt":["https://b.example.com:18445"]}"#)).isEmpty
          && read.alt == [B] && read.api == RouteRec(url: "u", at: 0, down: ["b": .init(n: 2, at: 9)]) && read.relay == RouteRec(),
          "存着的入口和先后：写出去读回来一样；坏了的、别的版本的当没记过，样子不对的地址、记录不要")
}
// Team 的 entries、via（status.rs 的 team_of）
do {
    let team = { (e: Any?, via: Any?) -> HostTeam? in
        var j: [String: Any] = ["name": "T", "role": "member", "state": "ok"]
        if let e { j["entries"] = e }
        if let via { j["via"] = via }
        return HostTeam(json: j)
    }
    let t = team(["a.example.com:18445", " a.example.com:18445 ", "b.example.com:1\u{7}", 5, ""] as [Any], "b.example.com:1")
    check(t?.entries == ["a.example.com:18445", "b.example.com:1"] && t?.via == "b.example.com:1"
          && team(["a.example.com:18445"], "c.example.com:1")?.via == nil
          && team([Any](), "a.example.com:1").map { $0.entries == [] && $0.via == nil } == true
          && team(nil, "a.example.com:18445").map { $0.entries == nil && $0.via == nil } == true && team("a.example.com:1", nil)?.entries == nil
          && team((1...12).map { "192.0.2.\($0):18445" }, nil)?.entries?.count == 8,
          "Team 的 entries、via：清理过、不重复、最多 8 个；via 不在入口里的不算；没有 entries（用不了入口、旧版的宿主）是 nil")
}

// ---- 请求换地址（Requester.post，和 cca 的 hub_curl 一个规矩）：只有确实没发出去的才换下一个地址 ----
signal(SIGPIPE, SIG_IGN)
if let server = ServerRef(url: "https://127.0.0.1:9", pins: []), let me = Identity(raw: Identity.generate()) {
    let ok = MiniServer { fd in
        sockRequest(fd)
        sockHTTP(fd, #"{"ok":true,"who":"ok"}"#)
        close(fd)
    }
    // 收下了请求、过一阵才回话（服务器替 pair_get 等着的时候就是这样）
    let slow = MiniServer { fd in
        sockRequest(fd)
        usleep(1_500_000)
        sockHTTP(fd, #"{"ok":true,"who":"slow"}"#)
        close(fd)
    }
    // 收下了请求、不回话就断了
    let drop = MiniServer { fd in
        sockRequest(fd)
        close(fd)
    }
    // 接了不说话：TLS 的握手完不成
    let stall = MiniServer { fd in
        usleep(4_000_000)
        close(fd)
    }
    let settledTo = Held<(String?, [String])>()
    let run = { (order: [String]) -> (said: String, secs: Double) in
        let req = Requester(server: server, identity: me, book: Requester.Book(order: { order }, settle: { settledTo.set(($0, $1)) }))
        req.connectWait = 0.5
        req.plain = true
        let began = monotonic()
        let said = awaited { () -> String in
            do {
                return "who " + ((try await req.post("ping", [:]))["who"] as? String ?? "")
            } catch {
                return "fail " + ((error as? RemoteFailure)?.code ?? "error")
            }
        }
        return (said ?? "timeout", monotonic() - began)
    }
    let at = { (scheme: String, port: UInt16) in "\(scheme)://127.0.0.1:\(port)" }
    let dead = at("https", closedPort()), hung = at("https", stall.port), good = at("http", ok.port)
    let r1 = run([dead, hung, good])
    check(r1.said == "who ok" && r1.secs < 3.5 && ok.hits == 1 && settledTo.value.map { $0.0 == good && $0.1 == [dead, hung] } == true,
          "请求换地址：连不上的、握手完不成的（连接的那一段等到点就换）不算发出去了，换下一个；通了的、没通的都记下：\(r1) \(String(describing: settledTo.value))")
    let late = at("http", slow.port)
    let r2 = run([late, good])
    check(r2.said == "who slow" && r2.secs > 1.2 && ok.hits == 1 && slow.hits == 1 && settledTo.value.map { $0.0 == late && $0.1.isEmpty } == true,
          "请求发出去了、回话来得慢：等它，不换地址重发（连接的那一段到点了也不叫停）：\(r2) \(String(describing: settledTo.value))")
    let r3 = run([at("http", drop.port), good])
    check(r3.said == "fail unreachable" && ok.hits == 1 && settledTo.value.map { $0.0 == nil && $0.1.isEmpty } == true,
          "请求发出去了、没等到回话：说不准服务器收没收到，不换地址重发：\(r3) \(String(describing: settledTo.value))")
}

// ---- 数据端口换地址（Link，和 cca 的 dial 一个规矩）：没到中转的换下一个，中转回了话就是结果 ----
if let c = v["chan"] as? [String: Any] {
    let chan = {
        Channel(p: hx(c["p"]), pid: c["pid"] as? String ?? "", sid: c["sid"] as? String ?? "", fpH: c["fph"] as? String ?? "",
                fpV: c["fpv"] as? String ?? "")
    }
    let tid = String(repeating: "0123456789abcdef", count: 2), tkey = Bytes(repeating: 7, count: 32)
    let heard = Lines()   // 各个地址听到的开场白
    let good = MiniServer { fd in relayish(fd, heard) { relayLine(tid: tid, tkey: tkey, cn: relayNonce($0)).expect + "\n" } }
    let entryish = MiniServer { fd in relayish(fd, heard) { _ in "CCA-ENTRY/1 ERR unknown\n" } }
    let hangup = MiniServer { fd in close(fd) }
    let nohost = MiniServer { fd in relayish(fd, heard) { _ in "CCA-RELAY/1 ERR nohost\n" } }
    let t = { (port: UInt16, url: String) in Link.Target(host: "127.0.0.1", port: port, url: url) }
    if let ch = chan() {
        let routedTo = Held<(String?, [String])>()
        let l = Link(targets: [t(closedPort(), "u0"), t(entryish.port, "u1"), t(hangup.port, "u2"), t(good.port, "u3")],
                     route: .relay(tid: tid, tkey: tkey), channel: ch, cols: 80, rows: 24, readOnly: false,
                     queue: DispatchQueue(label: "kit-tests.dial"), events: Link.Events()) { routedTo.set(($0, $1)) }
        l.start()
        let until = monotonic() + 15
        while routedTo.value == nil, monotonic() < until { usleep(2000) }
        let nonces = heard.all.map(relayNonce)
        check(routedTo.value.map { $0.0 == "u3" && $0.1 == ["u0", "u1", "u2"] } == true && nonces.count == 2 && Set(nonces).count == 2
              && good.hits == 1,
              "数据端口换地址：连不上的、对面是入口说转不了的、接了就断的换下一个（每个地址一句新的开场白），中转回了 OK 的就是它：\(String(describing: routedTo.value)) \(nonces)")
        l.detach()
    }
    if let ch = chan() {
        let routedTo = Held<(String?, [String])>(), closed = Held<String>()
        var ev = Link.Events()
        ev.close = { closed.set($0) }
        let l = Link(targets: [t(nohost.port, "u0"), t(good.port, "u1")], route: .relay(tid: tid, tkey: tkey), channel: ch, cols: 80, rows: 24,
                     readOnly: false, queue: DispatchQueue(label: "kit-tests.dial2"), events: ev) { routedTo.set(($0, $1)) }
        l.start()
        let until = monotonic() + 15
        while closed.value == nil, monotonic() < until { usleep(2000) }
        check(closed.value == "nohost" && routedTo.value.map { $0.0 == "u0" && $0.1.isEmpty } == true && good.hits == 1,
              "中转回了话（宿主这会儿不在）就是结果：不换地址再试，这条路记成通的：\(String(describing: closed.value)) \(String(describing: routedTo.value))")
    }
}

// ---- 会话共享（Share.swift）：MANAGE 的四样（和辅助程序 ops.rs 的 Op::parse 认的一样）、MANAGED 的回话（share_reply、share_done），
// 配对表里别人共享来的那几项 ----
do {
    let s1 = String(repeating: "ab", count: 16), s2 = String(repeating: "cd", count: 16)
    check(mp(.shareList(session: s1)) == #"{"v":1,"op":"share_list","sid":"\#(s1)"}"# && mp(.unshare(id: s2)) == #"{"v":1,"op":"unshare","id":"\#(s2)"}"#,
          "MANAGE：看会话共享给了谁、停止一个共享")
    check(mp(.share(session: s1, to: [macc, macc2], control: false, life: .end, granted: false))
            == #"{"v":1,"op":"share","sid":"\#(s1)","to":["\#(macc)","\#(macc2)"],"on":false,"for":"end"}"#
          && mp(.share(session: s1, to: [macc], control: true, life: .week, granted: true))
            == #"{"v":1,"op":"share","sid":"\#(s1)","to":["\#(macc)"],"on":true,"for":"7d","g":"remote_share"}"#,
          "MANAGE：共享给 Team 里的设备（给谁、能不能操作、多久都写着；同意了带 g）")
    check(mp(.shareLink(session: s1, life: .halfHour, granted: false)) == #"{"v":1,"op":"share_link","sid":"\#(s1)","for":"30m"}"#
          && mp(.shareLink(session: s1, life: .day, granted: true)) == #"{"v":1,"op":"share_link","sid":"\#(s1)","for":"1d","g":"remote_share"}"#,
          "MANAGE：给 Team 外面的人一个链接（同意了带 g）")
    let nine = (0..<9).map { "000000000000000\($0)" }
    let bad: [ManageOp] = [
        .shareList(session: "abababab"), .shareList(session: s1.uppercased()), .unshare(id: macc), .shareLink(session: "x", life: .hour, granted: false),
        .shareLink(session: s1, life: .end, granted: true), .shareLink(session: s1, life: .week, granted: true),
        .share(session: s1, to: [], control: false, life: .end, granted: false), .share(session: s1, to: nine, control: false, life: .end, granted: false),
        .share(session: s1, to: [macc, macc], control: false, life: .end, granted: false),
        .share(session: s1, to: ["home-mini"], control: false, life: .end, granted: false),
        .share(session: s1, to: [macc], control: false, life: .halfHour, granted: false), .share(session: "x", to: [macc], control: true, life: .end, granted: true),
    ]
    check(bad.allSatisfy { $0.payload == nil } && mp(.share(session: s1, to: Array(nine.prefix(8)), control: false, life: .end, granted: false)) != nil,
          "MANAGE：会话、设备、共享的编号样子不对的，一台都没说、重复、超过 8 台的，链接到会话结束、超过一天的都不发")
    check(ManageWait.timeout(.share(session: s1, to: [macc], control: false, life: .end, granted: false)) == 90
          && ManageWait.timeout(.shareLink(session: s1, life: .hour, granted: false)) == 90 && ManageWait.timeout(.shareList(session: s1)) == 30
          && ManageWait.timeout(.unshare(id: s1)) == 30, "共享要问 Team 的服务器：多等一会儿")

    let given: [String: Any] = ["id": s2, "kind": "team", "name": "home-mini", "access": "control", "state": "ok", "since_epoch": 1794000000,
                                "until_epoch": NSNull(), "watching": true, "member": macc]
    let open: [String: Any] = ["id": s1, "kind": "link", "name": "", "access": "view", "state": "waiting", "since_epoch": 1794000000,
                               "until_epoch": 1794000600, "watching": false]
    let mine = SessionShare(id: s2, outside: false, name: "home-mini", control: true, watching: true, member: macc)
    let link = SessionShare(id: s1, outside: true, name: "", waiting: true, until: 1794000600)
    let read = { (j: [String: Any]) in ShareReply.parse(Bytes(try! JSONSerialization.data(withJSONObject: j.merging(["v": 1]) { $1 }))) }
    let said = { (j: [String: Any]) in read(j.merging(["ok": true]) { $1 }) }
    let row = { (id: String, name: String, seen: Any) -> [String: Any] in ["id": id, "name": name, "seen_age": seen] }
    check(said(["share": ["team": "Team A", "members": [row(macc, "home-mini", 12.5), row(macc2, " \u{7}", NSNull()), row("X", "编号不对的", 1)], "more": 2,
                          "shares": [given, open, ["id": "x"]], "error": NSNull()] as [String: Any]])
            == .list(SessionSharing(team: "Team A", members: [ShareMember(id: macc, name: "home-mini", seenAge: 12.5), ShareMember(id: macc2, name: macc2)],
                                    more: 2, shares: [mine, link])),
          "MANAGED：能共享给谁、现在共享给了谁（编号不对的不要，没有名字的拿编号当名字）")
    check(said(["share": ["team": NSNull(), "members": NSNull(), "more": 0, "shares": [Any](), "error": " 服务器要\u{1b}更新 "] as [String: Any]])
            == .list(SessionSharing(team: nil, members: nil, shares: [], error: "服务器要更新"))
          && said(["share": ["team": "Team A", "members": [Any]()] as [String: Any]]) == nil && said(["share": 5]) == nil,
          "MANAGED：没问到能共享给谁（原因清理过）；没说共享给了谁的不认")
    let odd = SessionShare(json: ["id": s1, "kind": "guest", "name": "a\u{202e}b", "access": "control", "state": "ok", "until_epoch": -5, "member": macc] as [String: Any])
    check(odd == SessionShare(id: s1, outside: true, name: "ab") && odd?.control == false && SessionShare(id: s1, outside: true, name: "", control: true).control == false,
          "共享的一项：不说是 Team 里的都当外面的，外面的写着能操作也只能看")
    check(said(["text": " 已经共享给「home-mini」（能操作）\u{7}", "shares": [given]]) == .done(text: "已经共享给「home-mini」（能操作）", shares: [mine], link: nil)
          && said(["text": "已经停止共享"]) == .done(text: "已经停止共享", shares: nil, link: nil) && said(["pending": true]) == .pending,
          "MANAGED：共享好了、停了（会话已经不在了的没有 shares）、一时没做完")
    let links = v["links"] as? [[String: Any]] ?? []
    let linked = { (share: Bool) in links.first { $0["share"] as? Bool == share }.flatMap { $0["link"] as? String } ?? "" }
    let url = linked(true)
    check(said(["text": "共享链接好了", "link": url, "id": s1, "until": 1794000600, "shares": [open]])
            == .done(text: "共享链接好了", shares: [link], link: SharedLink(id: s1, url: url, until: 1794000600))
          && !linked(false).isEmpty && said(["text": "", "link": linked(false), "id": s1, "shares": [Any]()]) == nil
          && said(["text": "", "link": "https://example.com/", "id": s1, "shares": [Any]()]) == nil && said(["text": "", "link": url, "shares": [Any]()]) == nil,
          "MANAGED：开好的链接；不是共享链接的（配对的、别的网址）、没有编号的不认")
    let long = String(repeating: "长", count: 700)
    let ask = { (item: String) in
        read(["ok": false, "code": "consent", "item": item, "title": "共享给 Team 外面的人", "question": "给一个只能看的链接吗？", "detail": long, "text": "要先同意"])
    }
    check(ask("remote_share") == .consent(title: "共享给 Team 外面的人", question: "给一个只能看的链接吗？", detail: String(long.prefix(600)))
          && ask("remote_pair") == .refused(code: "host_consent", text: ""), "MANAGED：要先同意的（说明最多 600 个字）；问的不是共享的不替它同意")
    check(read(["ok": false, "code": "no_share", "text": "这个共享已经没有了：刷新一下"]) == .refused(code: "no_share", text: "这个共享已经没有了：刷新一下")
          && ShareReply.parse(Bytes(utf8: "好了")) == nil, "MANAGED：没做的原因；样子不对的不认")

    // 配对表：别人共享来的那几项和配对的分开，到点了的不算；没有 share 的旧文件照样读
    let store = MemStore(), now = Date().timeIntervalSince1970
    let server = ServerRef(url: "https://192.0.2.10:18443", pins: [])!, other = ServerRef(url: "https://192.0.2.11:18443", pins: [])!
    let old = #"[{"pid":"\#(s1)","fp":"SHA256:a","name":"box","at":1794000000.5,"server":{"url":"https://192.0.2.10:18443","pins":[]}}]"#
    try? store.setPeersData(Data(old.utf8))
    let client = RemoteClient(store: store, deviceName: "x")
    let box = Peer(pid: s1, fp: "SHA256:a", name: "box", at: 1794000000.5, server: server, team: nil)
    check(client.peers() == [box] && client.shares().isEmpty, "以前的配对表（没有 share）照样读：都是配对的")
    let lent = Peer(pid: s2, fp: "SHA256:b", name: "build-mac", at: now, server: other, team: "Team A", share: PeerShare(sid: s1, until: now + 600))
    let over = Peer(pid: macc + macc, fp: "SHA256:b", name: "build-mac", at: now, server: other, team: "Team A", share: PeerShare(sid: s2, until: now - 1))
    try? store.setPeersData(try! JSONEncoder().encode([lent, box, over]))
    try? store.setSecret("p " + s1, Bytes(repeating: 1, count: 32))
    try? store.setSecret("p " + s2, Bytes(repeating: 2, count: 32))
    check(client.peers() == [box] && client.shares() == [lent] && client.servers() == [server] && client.noteKeys().map(\.pid) == [s1],
          "别人共享来的会话不算配对的机器（不登记推送、不拿它的通知密钥）；到点了的不算")
    let att = Attachment(client: client, peer: lent, sid: s1, cols: 80, rows: 24, readOnly: false)
    let done = DispatchSemaphore(value: 0), why = Held<String>()
    Task {
        do {
            _ = try await client.link(lent, sid: s2, cols: 80, rows: 24, readOnly: false, queue: DispatchQueue(label: "kit-tests.share"), events: Link.Events())
        } catch { why.set((error as? RemoteFailure)?.code ?? "?") }
        done.signal()
    }
    _ = done.wait(timeout: .now() + 10)
    check(att.readOnly && why.value == "no_session", "别人共享来的：总是只看，只接得了那一个会话（别的不去问服务器）")
}

// ---- 定时任务（Schedule.swift）：MANAGE 的 schedule_…（和辅助程序 schedule/phone.rs 的 Ask::parse 认的一样）、MANAGED 的回话 ----
schedule: do {
    let task = "0a1b2c3d", run = "0123456789abcdef", tpl = "00000001"
    let ask = { (a: ScheduleAsk) in mp(.schedule(a)) }
    check(ask(.list(have: nil)) == #"{"v":1,"op":"schedule_list"}"# && ask(.list(have: run)) == #"{"v":1,"op":"schedule_list","h":"\#(run)"}"#
          && ask(.log(run: run)) == #"{"v":1,"op":"schedule_log","id":"\#(run)"}"# && ask(.pick(template: tpl)) == #"{"v":1,"op":"schedule_pick","t":"\#(tpl)"}"#,
          "MANAGE：看有哪些定时任务、一次运行的全部、会用哪个账号")
    check(ask(.turn(task: task, on: true)) == #"{"v":1,"op":"schedule_on","id":"\#(task)"}"#
          && ask(.turn(task: task, on: false)) == #"{"v":1,"op":"schedule_off","id":"\#(task)"}"#
          && ask(.remove(task: task)) == #"{"v":1,"op":"schedule_rm","id":"\#(task)"}"# && ask(.run(task: task)) == #"{"v":1,"op":"schedule_run","id":"\#(task)"}"#,
          "MANAGE：打开、关掉、删掉、现在就跑")
    check(ask(.merge(run: run)) == #"{"v":1,"op":"schedule_merge","id":"\#(run)"}"#
          && ask(.drop(run: run, granted: false)) == #"{"v":1,"op":"schedule_drop","id":"\#(run)"}"#
          && ask(.drop(run: run, granted: true)) == #"{"v":1,"op":"schedule_drop","id":"\#(run)","g":"schedule_drop"}"#,
          "MANAGE：合并、不要那些改动（同意了带 g）")
    check(ask(.add(ScheduleChange(template: tpl, preset: "prompt-audit"))) == #"{"v":1,"op":"schedule_add","t":"\#(tpl)","p":"prompt-audit"}"#,
          "MANAGE：照现成的任务加一个")
    let whole = ScheduleChange(template: tpl, name: " 整理 ", prompt: " /simplify\n说\"清楚\"\t\\ ", dir: "~/w",
                               when: ScheduleWhen(days: [1, 3], times: ["03:10", "12:00"], weeks: 2), account: "", branch: false)
    check(ask(.add(whole))
            == #"{"v":1,"op":"schedule_add","t":"\#(tpl)","n":"整理","l":"/simplify\n说\"清楚\"\t\\","d":"~/w","days":[1,3],"at":["03:10","12:00"],"w":2,"a":"auto","br":false}"#,
          "MANAGE：自己写的加一个（首尾的空白去掉，换行、tab 写成两个字符的）")
    check(ask(.edit(task: task, ScheduleChange(account: macc, branch: true)))
            == #"{"v":1,"op":"schedule_edit","id":"\#(task)","a":"\#(macc)","br":true}"#, "MANAGE：改一个，只写改了的")
    let late = { (w: ScheduleWhen) in ScheduleAsk.edit(task: task, ScheduleChange(when: w)) }
    let bad: [ScheduleAsk] = [
        .list(have: "x"), .log(run: task), .pick(template: "claude"), .turn(task: run, on: true), .remove(task: ""), .merge(run: task),
        .add(ScheduleChange(preset: "simplify")), .add(ScheduleChange(template: tpl)), .add(ScheduleChange(template: tpl, prompt: "x")),
        .add(ScheduleChange(template: tpl, preset: "Simplify!")), .edit(task: task, ScheduleChange()),
        .edit(task: task, ScheduleChange(preset: "simplify")), .edit(task: task, ScheduleChange(name: " ")),
        .edit(task: task, ScheduleChange(name: String(repeating: "长", count: 41))), .edit(task: task, ScheduleChange(prompt: "a\u{1b}b")),
        .edit(task: task, ScheduleChange(dir: "")), .edit(task: task, ScheduleChange(account: "甲")),
        late(ScheduleWhen(days: [], times: ["03:00"])), late(ScheduleWhen(days: [8], times: ["03:00"])), late(ScheduleWhen(days: [1, 1], times: ["03:00"])),
        late(ScheduleWhen(days: [1], times: [])), late(ScheduleWhen(days: [1], times: ["3:00"])), late(ScheduleWhen(days: [1], times: ["24:00"])),
        late(ScheduleWhen(days: [1], times: ["03:60"])), late(ScheduleWhen(days: [1], times: ["03:00"], weeks: 5)),
    ]
    check(bad.allSatisfy { ManageOp.schedule($0).payload == nil }, "MANAGE：编号、时间、名字、话样子不对的，没说照哪个模板、做什么的，什么都没改的都不发")
    // 最长的一句话（4000 个字、12000 个字节）加上最长的路径也发得出去；再长一点的不发
    let wide = String(repeating: "😀", count: 2666) + String(repeating: "\n", count: 1333) + "x"
    let far = "/" + String(repeating: "a", count: 1023)
    check(ScheduleChange.promptOK(wide) && (ask(.add(ScheduleChange(template: tpl, name: String(repeating: "长", count: 40), prompt: wide, dir: far))) ?? "").utf8.count > 14000
          && !ScheduleChange.promptOK(String(repeating: "字", count: 4001)) && !ScheduleChange.promptOK(String(repeating: "😀", count: 3001)) && !ScheduleChange.promptOK(" \n"),
          "MANAGE：最长的一句话也放得下")
    check(ManageWait.timeout(.schedule(.pick(template: tpl))) == 90 && ManageWait.timeout(.schedule(.merge(run: run))) == 90
          && ManageWait.timeout(.schedule(.drop(run: run, granted: true))) == 90 && ManageWait.timeout(.schedule(.run(task: task))) == 30
          && ManageWait.timeout(.schedule(.list(have: nil))) == 30, "定时任务里慢的那几样多等一会儿")

    let read = { (j: [String: Any]) in ScheduleReply.parse(Bytes(try! JSONSerialization.data(withJSONObject: j.merging(["v": 1]) { $1 }))) }
    let said = { (j: [String: Any]) in read(j.merging(["ok": true]) { $1 }) }
    let t1: [String: Any] = ["id": task, "name": "简化新代码\u{7}", "preset": "simplify", "prompt": "/simplify {新提交}\n说清楚", "template": tpl,
                             "template_name": "日常", "tool": "claude", "dir": "~/w", "days": [1, 2, 9], "times": ["03:10", "25:00"], "weeks": 1, "when": "周一、周二 03:10",
                             "pick": ["account": macc, "account_name": "工作", "plan": "Max 20x", "why": "本周还剩 80%"], "branch": true, "on": true, "by": "我的 iPhone",
                             "next_epoch": 1794000000, "retry": ["at_epoch": 1793990000, "code": "quota", "text": "额度都不够了"]]
    let t2: [String: Any] = ["id": "0a1b2c3e", "name": "查依赖", "prompt": "x", "template": "x", "fixed": true, "days": [7], "times": ["09:00"], "weeks": 9, "when": "周日 09:00",
                             "branch": false, "on": false, "problem": "no_template", "problem_text": "模板没有了"]
    let r1: [String: Any] = ["id": run, "task": task, "name": "简化新代码", "state": "done", "live": false, "manual": true, "at_epoch": 1793900000, "began_epoch": 1793900010,
                             "over_epoch": 1793900600.5, "tool": "claude", "account": macc, "account_name": "工作", "plan": "Max 20x", "why": "本周还剩 80%", "dir": "~/w",
                             "branch": "cca-schedule/x", "onto": "main", "files": 3, "decide": true, "result": "做完了，改了 3 个文件（还没合并）", "said": "理顺了\n\n三处", "more": true,
                             "resume": [macc2, macc]]
    let r2: [String: Any] = ["id": "1123456789abcdef", "task": task, "name": "简化新代码", "state": "working", "live": true, "manual": false, "due_epoch": 1793990000, "at_epoch": 1793990001,
                             "hidden": true, "tool": "agy", "result": "正在做", "decide": false]
    let p1: [String: Any] = ["id": "simplify", "name": "简化新代码", "about": "把新代码理顺", "edits": true, "days": [1, 2, 3, 4, 5], "times": ["03:10"], "weeks": 1, "when": "工作日 03:10",
                             "prompts": ["claude": "/simplify {新提交}", "gemini": "x", "codex": " "]]
    let whole1: [String: Any] = ["h": run, "add": true, "tasks": [t1, t2, ["id": "x"]], "runs": [r2, r1, ["id": 5]], "more": 4, "presets": [p1, ["id": "A"]]]
    guard case .done(let text, let doc?, let started)? = said(["schedule": whole1, "text": "加好了：「简化新代码」", "started": run]) else {
        check(false, "MANAGED：定时任务的那一份读得出来")
        break schedule
    }
    check(text == "加好了：「简化新代码」" && started == run && doc.digest == run && doc.canAdd && doc.more == 4 && doc.tasks.map(\.id) == [task, "0a1b2c3e"]
          && doc.runs.map(\.id) == ["1123456789abcdef", run] && doc.presets.map(\.id) == ["simplify"], "MANAGED：定时任务的那一份（编号不对的不要）、做完说的那句、是哪一次")
    let a = doc.tasks[0], b = doc.tasks[1]
    check(a.name == "简化新代码" && a.prompt == "/simplify {新提交}\n说清楚" && a.when == ScheduleWhen(days: [1, 2], times: ["03:10"]) && a.whenText == "周一、周二 03:10"
          && !a.fixed && a.pick?.name == "工作" && a.pick?.account == macc && a.pick?.hidden == false && a.by == "我的 iPhone" && a.retry?.text == "额度都不够了" && a.nextEpoch == 1794000000,
          "定时任务：名字、话（留着换行）、什么时候、会用哪个账号、等着再试的")
    check(b.fixed && b.account == nil && b.accountName == nil && b.pick == nil && b.template == "" && b.tool == nil && b.when.weeks == 4 && !b.on && b.nextEpoch == nil
          && b.problemText == "模板没有了", "定时任务：指定了一个看不到的账号、模板没有了的")
    let done = doc.runs[1], other = doc.runs[0]
    check(done.state == .done && done.manual && done.resume == HostResume(id: macc2, account: macc) && done.sid == nil && done.files == 3 && done.decide && done.fate == nil
          && done.said == "理顺了\n\n三处" && done.more && done.prompt == nil && done.overEpoch == 1793900600.5 && doc.runs(of: task).count == 2,
          "一次运行：做得怎么样、改了几个文件、怎么续接")
    check(other.hidden && other.account == nil && other.state == .working && other.live && other.said.isEmpty && !other.decide, "一次运行：用看不到的账号跑的只说有这一次")
    check(doc.presets[0].prompts == ["claude": "/simplify {新提交}"] && doc.presets[0].prompt("codex") == nil && doc.presets[0].edits && doc.preset("simplify") != nil,
          "现成的任务：认得的工具、有话的才算做得了")
    let one = said(["run": r1.merging(["prompt": "/simplify a..b", "said": String(repeating: "长", count: 500), "more": false, "fate": "merged"]) { $1 }])
    guard case .run(let full)? = one else { check(false, "MANAGED：一次运行的全部"); break schedule }
    check(full.prompt == "/simplify a..b" && full.said.count == 500 && full.fate == .merged && said(["run": ["id": "x"] as [String: Any]]) == nil, "MANAGED：一次运行的全部")
    guard case .picked(let picked)? = said(["pick": ["accounts": [["usable": true, "hidden": true], ["account": macc, "account_name": "工作", "plan": "Pro", "usable": false, "code": "basic",
                                                                                                     "why": "基础套餐"], ["account": "x"]]] as [String: Any]]) else {
        check(false, "MANAGED：会用哪个账号")
        break schedule
    }
    check(picked.accounts.map(\.hidden) == [true, false] && picked.accounts.map(\.usable) == [true, false] && picked.accounts[1].code == "basic" && picked.none == nil,
          "MANAGED：会用哪个账号（看不到的只说有一个）")
    let ask1 = { (item: String) in read(["ok": false, "code": "consent", "item": item, "title": "不要这些改动", "question": "删掉吗？", "detail": "找不回来", "text": "要先同意"]) }
    check(said(["same": true]) == .same && said(["pending": true]) == .pending && said(["text": "关掉了"]) == .done(text: "关掉了", schedule: nil, started: nil)
          && ask1("schedule_drop") == .consent(title: "不要这些改动", question: "删掉吗？", detail: "找不回来") && ask1("reset_credit") == .refused(code: "host_consent", text: "")
          && read(["ok": false, "code": "no_launch", "text": "还不能"]) == .refused(code: "no_launch", text: "还不能") && ScheduleReply.parse(Bytes(utf8: "好了")) == nil,
          "MANAGED：没变、一时没做完、没带列表的、要先同意的、没做的")
}

print("通过 \(passed)，失败 \(failed)")
exit(failed == 0 ? 0 : 1)
