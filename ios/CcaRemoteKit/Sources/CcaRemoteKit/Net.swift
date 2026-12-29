// 和服务器说话：签了名的请求（HTTPS，证书照二维码里的指纹钉住，和 cca 的设备一样）、进数据端口的 TCP 连接。
import CryptoKit
import Foundation
import Network
import Security

/// 出了什么事：界面照 code 说话。code 是服务器说的 error（`^[a-z_]{1,32}$`），或者这边的：unreachable（没问到）、
/// pin（证书和二维码里的指纹对不上）、code（配对码不对）、no_pairing、no_answer、bad_peer、error
public struct RemoteFailure: Error, Equatable, Sendable {
    public let code: String
    /// 服务器回的状态码（没问到是 0）
    public let status: Int

    public init(_ code: String, status: Int = 0) {
        self.code = code
        self.status = status
    }
}

// MARK: - 证书的公钥指纹

/// DER 的一项：(标签, 内容的范围, 整项的范围)
private func tlv(_ b: Bytes, _ at: Int) -> (tag: UInt8, body: Range<Int>, whole: Range<Int>)? {
    guard at + 2 <= b.count else { return nil }
    let tag = b[at]
    var len = Int(b[at + 1])
    var head = 2
    if len & 0x80 != 0 {
        let n = len & 0x7F
        guard (1...4).contains(n), at + 2 + n <= b.count else { return nil }
        len = 0
        for i in 0..<n {
            len = len << 8 | Int(b[at + 2 + i])
        }
        head += n
    }
    guard at + head + len <= b.count else { return nil }
    return (tag, at + head..<at + head + len, at..<at + head + len)
}

/// 证书（DER）里的 SubjectPublicKeyInfo（整项）：curl 的 --pinnedpubkey 算的就是它的 SHA-256
func spki(ofCertificate der: Bytes) -> Bytes? {
    guard let cert = tlv(der, 0), cert.tag == 0x30, let tbs = tlv(der, cert.body.lowerBound), tbs.tag == 0x30 else { return nil }
    var at = tbs.body.lowerBound
    var fields = [(tag: UInt8, body: Range<Int>, whole: Range<Int>)]()
    while at < tbs.body.upperBound, let f = tlv(der, at) {
        fields.append(f)
        at = f.whole.upperBound
    }
    // [0] 版本（可以没有）、序列号、签名算法、签发者、有效期、主体、公钥
    let rest = fields.first?.tag == 0xA0 ? Array(fields.dropFirst()) : fields
    guard rest.count >= 6, rest[5].tag == 0x30 else { return nil }
    return Bytes(der[rest[5].whole])
}

func pinOf(certificate der: Bytes) -> String? {
    spki(ofCertificate: der).map { "sha256//" + sha256($0).b64 }
}

/// HTTPS：有指纹时只认指纹对得上的证书（自签的，不看证书机构、名字），没有时照系统的证书机构验
final class PinnedDelegate: NSObject, URLSessionDelegate, @unchecked Sendable {
    let pins: [String]
    /// 握手时证书对不上过几次：一个请求前后比一比，多了就是这一次对不上（给出 pin 这个原因，不笼统地说连不上）
    private let lock = NSLock()
    private var mismatch = 0

    init(pins: [String]) {
        self.pins = pins
    }

    var mismatches: Int {
        lock.lock()
        defer { lock.unlock() }
        return mismatch
    }

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        guard challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              let trust = challenge.protectionSpace.serverTrust, !pins.isEmpty
        else { return completionHandler(.performDefaultHandling, nil) }
        let chain = (SecTrustCopyCertificateChain(trust) as? [SecCertificate]) ?? []
        if let leaf = chain.first, let pin = pinOf(certificate: Bytes(SecCertificateCopyData(leaf) as Data)), pins.contains(pin) {
            return completionHandler(.useCredential, URLCredential(trust: trust))
        }
        lock.lock()
        mismatch += 1
        lock.unlock()
        completionHandler(.cancelAuthenticationChallenge, nil)
    }
}

/// 一个正在发的请求：记着它的任务，好在连接的那一段太久时、调用方不等了时叫停
private final class Flight: @unchecked Sendable {
    private let lock = NSLock()
    private var task: URLSessionDataTask?
    private var stopped = false

    func set(_ t: URLSessionDataTask) {
        lock.lock()
        task = t
        let stop = stopped
        lock.unlock()
        if stop { t.cancel() }
    }

    /// 调用方不等了
    func cancel() {
        lock.lock()
        stopped = true
        let t = task
        lock.unlock()
        t?.cancel()
    }

    /// 请求发出去了没有（请求的内容交给连接了：TLS 的握手已经完成）
    var sent: Bool {
        lock.lock()
        defer { lock.unlock() }
        return (task?.countOfBytesSent ?? 0) > 0
    }

    /// 到点了还没发出去（没连上、握手没完成）：不等了
    func giveUpIfUnsent() {
        lock.lock()
        let t = task
        lock.unlock()
        if let t, t.state == .running, t.countOfBytesSent == 0 { t.cancel() }
    }
}

/// 发签了名的请求（`POST /v1/<op>`，格式见 server/README.md「请求」）
final class Requester: @unchecked Sendable {
    /// 服务器有别的地址（入口，Route.swift）时这一次照什么先后试、试完记一笔：RemoteClient 给的。没给的只有服务器自己的地址
    struct Book: Sendable {
        var order: @Sendable () -> [String]
        var settle: @Sendable (_ good: String?, _ failed: [String]) -> Void
    }

    /// 一个请求最多等这么久（秒）：服务器替 pair_get 最多等 10 秒，给得比它长；手机的网络半死不活时不一直挂着
    static let timeout = 25.0
    /// 后面还有别的地址时，连接的那一段（TCP、TLS 的握手）最多等这么久就换（cca 的 curl --connect-timeout 5）
    static let connectWait = 5.0

    let server: ServerRef
    let identity: Identity
    /// 后面还有别的地址时连接的那一段等多久（测试里调短）
    var connectWait = Requester.connectWait
    /// 只有测试给：地址可以是 http 的（真的地址都是 https：ServerRef、Routes.entryURL 只出这一种）
    var plain = false
    private let book: Book?
    private let delegate: PinnedDelegate
    private let session: URLSession
    private let lock = NSLock()
    /// 这台设备的钟和服务器差多少秒（服务器说钟不准时照它的时间再发一次）
    private var skew = 0.0

    init(server: ServerRef, identity: Identity, book: Book? = nil) {
        self.server = server
        self.identity = identity
        self.book = book
        delegate = PinnedDelegate(pins: server.pins)
        let cfg = URLSessionConfiguration.ephemeral
        cfg.httpCookieStorage = nil
        cfg.urlCache = nil
        cfg.requestCachePolicy = .reloadIgnoringLocalCacheData
        cfg.timeoutIntervalForRequest = Self.timeout
        cfg.connectionProxyDictionary = [:]   // 和 cca 的 --noproxy 一样：不经系统设置的代理（中转是端到端加密的，代理也看不到）
        cfg.tlsMinimumSupportedProtocolVersion = .TLSv12   // App 为了钉住自签证书关了 ATS（Info.plist）：TLS 的下限照 ATS 的
        session = URLSession(configuration: cfg, delegate: delegate, delegateQueue: nil)
    }

    deinit {
        session.invalidateAndCancel()
    }

    /// 一个地址上试一次的结果
    private enum Sent {
        /// 服务器回了话：内容、HTTP 状态码
        case reply(Data, Int)
        /// 请求没发出去（握手都没完成：连不上、太久、证书不是钉住的那张）：原因是 unreachable、pin。可以换个地址
        case unsent(String)
        /// 发出去了、没等到回话（或者调用方不等了）：说不准服务器收没收到
        case lost
    }

    /// 往一个地址发一次。connectWait：连接的那一段最多等多久（后面还有别的地址时才给）
    private func once(_ base: String, op: String, body: Data, sig: String, connectWait: Double?) async -> Sent {
        guard base.hasPrefix("https://") || plain, let url = URL(string: base + "/v1/" + op) else { return .unsent("unreachable") }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.httpBody = body
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue(Bytes(utf8: sig).b64, forHTTPHeaderField: "X-Cca-Sig")
        let before = delegate.mismatches
        let flight = Flight()
        let session = self.session
        let got: Result<(Data, URLResponse), Error> = await withTaskCancellationHandler {
            await withCheckedContinuation { go in
                let task = session.dataTask(with: req) { data, resp, err in
                    if let data, let resp {
                        go.resume(returning: .success((data, resp)))
                    } else {
                        go.resume(returning: .failure(err ?? URLError(.unknown)))
                    }
                }
                flight.set(task)
                task.resume()
                if let connectWait {
                    DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + connectWait) { flight.giveUpIfUnsent() }
                }
            }
        } onCancel: {
            flight.cancel()
        }
        switch got {
        case let .success((data, resp)):
            return .reply(data, (resp as? HTTPURLResponse)?.statusCode ?? 0)
        case .failure:
            if delegate.mismatches != before { return .unsent("pin") }
            if Task.isCancelled { return .lost }
            return flight.sent ? .lost : .unsent("unreachable")
        }
    }

    /// 回服务器的 JSON；不是 200 抛 RemoteFailure。服务器有别的地址（入口）时照记着的先后一个个试：只有请求确实没发出去的
    /// （连不上、握手没完成、证书不是钉住的那张）才换下一个地址；发出去了、没等到回话的不换地址重发（说不准服务器收没收到：
    /// 配对码只能用一次，签过名的请求再发一遍是重放）。几个地址合起来不比一个请求能等的久——和 cca 的 hub_curl 一样
    func post(_ op: String, _ extra: [String: Any], again: Bool = true) async throws -> [String: Any] {
        let ts = Date().timeIntervalSince1970 + lock.withLock { skew }
        var obj = extra
        obj["v"] = 1
        obj["op"] = op
        obj["key"] = identity.fp
        obj["ts"] = ts
        obj["nonce"] = random(16).hex
        let body = try JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys])
        let sig = identity.sign(Bytes(body))
        guard URL(string: server.url + "/v1/" + op) != nil else { throw RemoteFailure("error") }
        let urls = book?.order() ?? [server.url]
        let begin = monotonic()
        var failed = [String]()
        var why = "unreachable"
        var reply: (data: Data, status: Int, url: String)?
        attempts: for (i, base) in urls.enumerated() {
            if i > 0, Self.timeout - (monotonic() - begin) < 2 { break }
            switch await once(base, op: op, body: body, sig: sig, connectWait: i + 1 < urls.count ? connectWait : nil) {
            case let .reply(data, status):
                reply = (data, status, base)
                break attempts
            case .lost:
                break attempts
            case let .unsent(w):
                // 证书不对比连不上要紧：有一个地址是这样就照它说
                if w != "unreachable" { why = w }
                failed.append(base)
            }
        }
        if urls.count > 1 { book?.settle(reply?.url, failed) }
        guard let reply else { throw RemoteFailure(why) }
        let (data, status) = (reply.data, reply.status)
        let j = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        if status == 200, let j, j["ok"] as? Bool == true {
            return j
        }
        let err = (j?["error"] as? String).flatMap { e in
            e.range(of: "^[a-z_]{1,32}$", options: .regularExpression) != nil ? e : nil
        } ?? "error"
        if err == "clock", again, let now = jsonNumber(j?["now"]), now.isFinite {
            lock.withLock { skew = now - Date().timeIntervalSince1970 }
            return try await post(op, extra, again: false)
        }
        throw RemoteFailure(err, status: status)
    }
}

// MARK: - 数据端口

/// 一条 TCP 连接（Network.framework）：收到的字节、断开都经回调出来，回调在 queue 上
final class TCPStream: @unchecked Sendable {
    private let conn: NWConnection
    private let queue: DispatchQueue
    var onData: ((Bytes) -> Void)?
    var onReady: (() -> Void)?
    var onClose: (() -> Void)?
    private var closed = false

    /// local：直接连局域网里的电脑（局域网直连）：不走蜂窝网络
    init(host: String, port: UInt16, queue: DispatchQueue, local: Bool = false) {
        self.queue = queue
        // 关掉 Nagle（Android 的 Net.kt、宿主、服务器都关了）：按键、滚轮是一小段一小段的，等着前一段的确认再发会晚一个来回
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let params = NWParameters(tls: nil, tcp: tcp)
        params.preferNoProxies = true
        if local { params.prohibitedInterfaceTypes = [.cellular] }
        conn = NWConnection(host: NWEndpoint.Host(host), port: NWEndpoint.Port(rawValue: port) ?? 1, using: params)
    }

    func start() {
        conn.stateUpdateHandler = { [weak self] st in
            guard let self else { return }
            switch st {
            case .ready:
                self.onReady?()
                self.receive()
            case .failed, .cancelled:
                self.finish()
            case .waiting:
                self.conn.cancel()   // 连不上（没有网、端口不通）：不等系统自己重试，交给上面的退避
            default:
                break
            }
        }
        conn.start(queue: queue)
    }

    private func receive() {
        conn.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, done, err in
            guard let self else { return }
            if let data, !data.isEmpty {
                self.onData?(Bytes(data))
            }
            if done || err != nil {
                self.finish()
            } else if !self.closed {
                self.receive()
            }
        }
    }

    func send(_ b: Bytes) {
        guard !closed else { return }
        conn.send(content: Data(b), completion: .contentProcessed { [weak self] err in
            if err != nil { self?.finish() }
        })
    }

    func close() {
        guard !closed else { return }
        closed = true
        conn.cancel()
    }

    private func finish() {
        let first = !closed
        closed = true
        conn.cancel()
        if first || onClose != nil {
            let f = onClose
            onClose = nil
            f?()
        }
    }
}
