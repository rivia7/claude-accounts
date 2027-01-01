// 客户端：身份、配对表、配对、列会话、接入、远程启动。和 server/web/core.js 的 Client 是同一套流程（那一份以后去掉；远程启动它没有）。
import Foundation

/// 配对过的一台机器（这台手机能接入它上面的会话）
public struct Peer: Codable, Hashable, Identifiable, Sendable {
    /// 配对编号（服务器只知道它）
    public let pid: String
    /// 那台机器的指纹（服务器验过签名的、和它在密文里说的一样）
    public let fp: String
    /// 给人看的名字
    public let name: String
    /// 什么时候配的（秒）
    public let at: Double
    /// 配对记在哪台服务器上：经它接入
    public let server: ServerRef
    /// 那台服务器是哪个 Team 的（名字，给人看的；维护者的服务器没有）
    public let team: String?
    /// 不是配对：那台机器的主人只共享了一个会话给这台手机看（Share.swift）。这样的在 RemoteClient.shares 里，不在 peers 里
    public let share: PeerShare?

    public var id: String { pid }

    public init(pid: String, fp: String, name: String, at: Double, server: ServerRef, team: String?, share: PeerShare? = nil) {
        self.pid = pid
        self.fp = fp
        self.name = name
        self.at = at
        self.server = server
        self.team = team
        self.share = share
    }
}

/// 存东西的地方。密钥（这台设备在每台服务器上的身份、每个配对的密钥 P）App 里存钥匙串，配对表（不是秘密）存文件；
/// 测试、命令行里是一个目录
public protocol RemoteStore: AnyObject {
    func secret(_ key: String) -> Bytes?
    func setSecret(_ key: String, _ value: Bytes?) throws
    func peersData() -> Data?
    func setPeersData(_ data: Data) throws
}

/// 配对的进度：算密钥（PBKDF2，要一会儿）、问服务器、等对方确认
public enum PairStep: Sendable, Equatable {
    case deriving, asking, confirming
}

/// 一台机器和它上面这台手机能接入的会话、它放上来的账号的状态
public struct PeerListing: Sendable {
    public let peer: Peer
    /// 对方已经取消了配对
    public let gone: Bool
    public let sessions: [RemoteSession]
    /// 没问到这台机器所在的服务器（原因）
    public let failure: RemoteFailure?
    /// 那台机器放上来的账号的状态（Status.swift）：还没放过（旧版的 cca、刚配好还没查过用量）、服务器重启过（它只在内存里存着）、
    /// 解不开时是 nil
    public let status: HostStatus?
    /// 那台服务器转不转账号的状态（3.7.5 起的才转：旧的服务器上 status 总是 nil，要管理员更新服务器）
    public let statusServed: Bool
    /// 那台机器的启动器（Launch.swift）：这台手机能照它的模板远程启动会话。那台机器没让这台手机远程启动、旧版的 cca 是 nil
    public let launcher: HostLauncher?

    public init(peer: Peer, gone: Bool, sessions: [RemoteSession], failure: RemoteFailure?, status: HostStatus? = nil,
                statusServed: Bool = false, launcher: HostLauncher? = nil) {
        self.peer = peer
        self.gone = gone
        self.sessions = sessions
        self.failure = failure
        self.status = status
        self.statusServed = statusServed
        self.launcher = launcher
    }
}

public struct RemoteSession: Identifiable, Hashable, Sendable {
    public let sid: String
    public let info: SessionInfo
    /// 那台机器这会儿连着服务器
    public let online: Bool
    /// 连着服务器、那台机器上的宿主却有一阵没说话了（被挂起了、睡着了；3.8.0 起的服务器才给）：接不上，Mac App 上是「无响应」
    public let busy: Bool
    /// 现在有几处接着
    public let viewers: Int

    public var id: String { sid }
    /// 接得上（Mac App 的 `attachable`：state 是 ok）
    public var attachable: Bool { online && !busy }

    public init(sid: String, info: SessionInfo, online: Bool, viewers: Int, busy: Bool = false) {
        self.sid = sid
        self.info = info
        self.online = online
        self.busy = online && busy
        self.viewers = viewers
    }
}

extension SessionInfo: Hashable {
    public func hash(into h: inout Hasher) {
        h.combine(machine)
        h.combine(name)
        h.combine(cwd)
        h.combine(since)
    }
}

public final class RemoteClient: @unchecked Sendable {
    public static let peerName = 48
    private let store: RemoteStore
    private let lock = NSLock()
    /// 改配对表时拿着（change）
    private let bookLock = NSLock()
    private var requesters = [String: Requester]()
    /// 解开过的账号的状态（配对编号 → 那一份的 n 和解开的）：查的时候告诉服务器手里有哪一份（have），一样的它就不再发
    private var statuses = [String: (n: String, status: HostStatus)]()
    /// 会话的说明里宿主在局域网里的地址（配对编号 → 会话编号 → SessionInfo.lan；启动器是空的）：列会话时记下，接入时先直接连（Lan.swift）；
    /// 没有这一项的是还没列到的（learn）。没问到服务器时留着上一次的（服务器连不上、电脑就在这个局域网里时照样接得上）
    private var lans = [String: [String: [String]]]()
    /// 直接连没成的电脑（配对编号 → 什么时候，单调时钟）：Lan.skipAfterMiss 里不再试
    private var lanMissed = [String: Double]()
    /// 各台服务器的入口和记着的先后（服务器的地址 → 存着的那一份，Route.swift）：读过一次就留在这里
    private var nets = [String: ServerNet]()
    /// 配对时告诉对方这台设备叫什么
    public var deviceName: String

    public init(store: RemoteStore, deviceName: String) {
        self.store = store
        self.deviceName = deviceName
    }

    // MARK: 身份、配对表

    private func idKey(_ s: ServerRef) -> String { "id " + s.url }
    private func pKey(_ pid: String) -> String { "p " + pid }
    private func netKey(_ s: ServerRef) -> String { "net " + s.url }

    /// 这台设备在这台服务器上的身份：第一次用时生成。每台服务器一把（几台服务器之间认不出是同一台手机）
    func identity(for server: ServerRef) throws -> Identity {
        if let raw = store.secret(idKey(server)), let id = Identity(raw: raw) {
            return id
        }
        let raw = Identity.generate()
        try store.setSecret(idKey(server), raw)
        guard let id = Identity(raw: raw) else { throw RemoteFailure("error") }
        return id
    }

    func requester(_ server: ServerRef) throws -> Requester {
        lock.lock()
        defer { lock.unlock() }
        if let r = requesters[server.url], r.server == server {
            return r
        }
        let book = Requester.Book(order: { [weak self] in self?.routeOrder(server, .api) ?? [server.url] },
                                  settle: { [weak self] good, failed in self?.routeSettle(server, .api, good: good, failed: failed) })
        let r = Requester(server: server, identity: try identity(for: server), book: book)
        requesters[server.url] = r
        return r
    }

    // MARK: 入口（Route.swift）

    /// 这台服务器记着的那一份（在 lock 里调）
    private func netLocked(_ s: ServerRef) -> ServerNet {
        if let n = nets[s.url] { return n }
        let n = ServerNet(data: store.secret(netKey(s)))
        nets[s.url] = n
        return n
    }

    /// 存下（在 lock 里调）：什么都没记的不留。存不成不算错（只是下次再试一遍）
    private func saveLocked(_ s: ServerRef, _ net: ServerNet) {
        nets[s.url] = net
        try? store.setSecret(netKey(s), net.isEmpty ? nil : net.data)
    }

    /// 这台服务器的几个地址（在 lock 里调）：第一个是它自己的；没有指纹的（照证书机构验的）没有入口
    private func urlsLocked(_ s: ServerRef) -> [String] {
        s.pins.isEmpty ? [s.url] : [s.url] + netLocked(s).alt.filter { $0 != s.url }
    }

    /// 这一次照什么先后试
    func routeOrder(_ s: ServerRef, _ lane: RouteLane) -> [String] {
        lock.withLock {
            let urls = urlsLocked(s)
            return urls.count > 1 ? Routes.order(urls, netLocked(s)[lane], now: Int(Date().timeIntervalSince1970)) : urls
        }
    }

    /// 试完了：good 是通了的那个（没有是 nil），failed 是连不上的那几个。变了才存
    func routeSettle(_ s: ServerRef, _ lane: RouteLane, good: String?, failed: [String]) {
        lock.withLock {
            let urls = urlsLocked(s)
            guard urls.count > 1 else { return }
            var net = netLocked(s)
            guard let new = Routes.settled(urls, net[lane], good: good, failed: failed, now: Int(Date().timeIntervalSince1970)) else { return }
            net[lane] = new
            saveLocked(s, net)
        }
    }

    /// 这台服务器的入口换成这一份（https://主机:端口）。merge：二维码里的（可能放不下整份）排在前面、手里原来的接在后面；
    /// 不是 merge 的（电脑放上来的 Team 状态里的整份）就照它。没变不存
    func setEntries(_ s: ServerRef, _ urls: [String], merge: Bool = false) {
        guard !s.pins.isEmpty else { return }
        lock.withLock {
            var net = netLocked(s)
            var alt = [String]()
            for u in urls + (merge ? net.alt : []) where u != s.url && !alt.contains(u) && alt.count < Routes.altMax {
                alt.append(u)
            }
            guard alt != net.alt else { return }
            // 一个入口都没有了：记着的先后也不留
            if alt.isEmpty { net = ServerNet() }
            net.alt = alt
            saveLocked(s, net)
        }
    }

    /// 这台手机到这台服务器现在怎么走：有哪些入口，请求、远程会话的连接各经哪个（设置页里说；直接连的是 nil）
    public func paths(on server: ServerRef) -> ServerPaths {
        lock.withLock {
            let net = netLocked(server)
            let alt = server.pins.isEmpty ? [] : net.alt.filter { $0 != server.url }
            let via = { (r: RouteRec) in alt.contains(r.url) ? Routes.entryText(r.url) : nil }
            return ServerPaths(entries: alt.map(Routes.entryText), api: via(net.api), relay: via(net.relay))
        }
    }

    /// 这台服务器上一个配对、一个共享来的会话都没有了：入口、记着的先后不留
    private func forgetNet(_ s: ServerRef) {
        guard !book().contains(where: { $0.server.url == s.url }) else { return }
        lock.withLock {
            nets[s.url] = nil
            try? store.setSecret(netKey(s), nil)
        }
    }

    /// 配对过的机器
    public func peers() -> [Peer] { book().filter { $0.share == nil } }

    /// 别人只共享给这台手机看的会话（一个会话一项：Peer.share），照打开链接的先后；到点了的不算
    public func shares() -> [Peer] {
        let now = Date().timeIntervalSince1970
        return book().filter { $0.share.map { $0.until > now } == true }
    }

    /// 配对表里的全部：配对的、共享来的
    private func book() -> [Peer] {
        guard let d = store.peersData(), let all = try? JSONDecoder().decode([Peer].self, from: d) else { return [] }
        return all
    }

    /// 改配对表（读出来、改、写回是一口气的：列会话时去掉没有了的共享，可能和配对、取消配对同时）；没变的不写
    private func change(_ edit: (inout [Peer]) -> Void) throws {
        try bookLock.withLock {
            let old = book()
            var all = old
            edit(&all)
            if all != old { try store.setPeersData(try JSONEncoder().encode(all)) }
        }
    }

    /// 配对表里去掉这几项（编号），它们的密钥也删掉
    private func forget(_ pids: Set<String>) {
        guard !pids.isEmpty else { return }
        try? change { $0.removeAll { pids.contains($0.pid) } }
        for p in pids { try? store.setSecret(pKey(p), nil) }
    }

    /// 这台设备在这台服务器上的指纹（设置页里显示前几位，电脑那头 `cca remote peers` 看得到同一个）
    public func fingerprint(on server: ServerRef) -> String? {
        try? identity(for: server).fp
    }

    // MARK: 推送

    /// 这台手机上每个配对的通知密钥（App 把它们存进和通知扩展共用的钥匙串分组：NoteKeychain）
    public func noteKeys() -> [NoteKey] {
        peers().compactMap { p in store.secret(pKey(p.pid)).map { NoteKey(pid: p.pid, p: $0, name: p.name) } }
    }

    /// 配对的机器所在的服务器，每台一次（照配对表的先后）
    public func servers() -> [ServerRef] {
        var seen = Set<String>()
        return peers().map(\.server).filter { seen.insert($0.url).inserted }
    }

    /// 在这台服务器上登记推送（push_set，只有手机能发）：推送服务给这台手机上这个 App 的令牌（小写的十六进制）和推送服务的环境
    /// （production / sandbox）；令牌空的是拿掉。sids：只推这几个会话（会话编号，最多 8 个；空的是一个都不推：「已关闭的会话也推送」
    /// 关着时是 App 里开着的那个），nil 是都推。usage：也推额度的通知（额度用完了、恢复了），nil 是不说（服务器当作不推）。
    /// 没成的原因：no_push（这台服务器没接推送网关）、denied（服务器不认这台手机了）……
    public func pushSet(on server: ServerRef, token: String, env: String, sids: [String]? = nil, usage: Bool? = nil) async -> PushSetResult {
        var body: [String: Any] = ["token": token, "env": env]
        if let sids { body["sids"] = sids }
        if let usage { body["usage"] = usage }
        do {
            let j = try await requester(server).post("push_set", body)
            return .ok(filtered: sids != nil && j["sids"] as? Bool == true, usage: usage != nil && j["usage"] as? Bool == true)
        } catch {
            return .failed(error as? RemoteFailure ?? RemoteFailure("error"))
        }
    }

    // MARK: 配对

    /// 扫到的二维码（或者粘贴的链接）里的配对码：和那台机器配对。回配对表里新的那一项。共享的链接（PairInvite.share）也走这里：配好的那一项
    /// 只有对方说的那一个会话（Peer.share），到点就没有了
    public func pair(_ invite: PairInvite, progress: @Sendable (PairStep) -> Void = { _ in }) async throws -> Peer {
        // 二维码里的入口先记下：这台手机连不上服务器自己的地址时，配对的请求就经它们走
        setEntries(invite.server, invite.entries, merge: true)
        do {
            return try await pairing(invite, progress: progress)
        } catch {
            // 没配成：这台服务器上一个配对都没有的话，入口也不留
            forgetNet(invite.server)
            throw error
        }
    }

    private func pairing(_ invite: PairInvite, progress: @Sendable (PairStep) -> Void) async throws -> Peer {
        let req = try requester(invite.server)
        let me = req.identity
        progress(.deriving)
        let k = await Task.detached(priority: .userInitiated) { pairKeys(invite.code) }.value
        let nb = random(32)
        let once = invite.share ? LinkKey() : nil
        let mine = pairMsg(k.keys, rid: k.rid, role: "b", fp: me.fp, nonce: nb, name: deviceName, x: once?.pub)
        progress(.asking)
        do {
            // 带上公钥：这台设备不在服务器的设备清单里，凭这次配对（知道配对码才知道 rid）让服务器认它
            _ = try await req.post("pair_put", ["rid": k.rid, "pub": me.pub, "m": mine])
        } catch let e as RemoteFailure where [400, 403, 404, 409].contains(e.status) {
            // 没有这个配对码（过期了、用过了）、它不是开给手机的：服务器对不认识的设备回的都一样
            throw RemoteFailure("no_pairing", status: e.status)
        }
        var committed: String?
        do {
            var theirs: (m: Any, fp: String, listed: String)?
            for _ in 0..<4 where theirs == nil {
                let j = try await req.post("pair_get", ["rid": k.rid, "wait": 10])
                if let m = j["m"], !(m is NSNull), let fp = j["fp"] as? String {
                    theirs = (m, fp, j["name"] as? String ?? "")
                }
            }
            guard let theirs else { throw RemoteFailure("no_answer") }
            // 链接说的是配对还是共享，要和对方封在里面的一样：别让一个共享的链接配成整台机器的，也别反过来
            guard let opened = pairOpen(k.keys, rid: k.rid, role: "a", theirs.m), opened.fp == theirs.fp, opened.fp != me.fp,
                  (opened.share != nil) == invite.share
            else { throw RemoteFailure("bad_peer") }
            var (p, pid) = pairSecret(k.kc, na: opened.n, nb: nb, fpa: opened.fp, fpb: me.fp)
            if let offer = opened.share {
                guard let made = once?.secret(p, host: offer.x) else { throw RemoteFailure("bad_peer") }
                (p, pid) = made
            }
            progress(.confirming)
            var done = try await req.post("pair_commit", ["rid": k.rid, "pid": pid])["done"] as? Bool == true
            for _ in 0..<6 where !done {
                done = try await req.post("pair_get", ["rid": k.rid, "wait": 10, "until": "done"])["done"] as? Bool == true
            }
            guard done else { throw RemoteFailure("no_answer") }
            committed = pid
            // 名字先用服务器的设备清单里那台机器叫什么（访客问到的总是空的），再是它自己说的、二维码里写的
            let named = [theirs.listed, opened.name, invite.machine].map { clean($0, Self.peerName) }.first { !$0.isEmpty }
            let name = named ?? "电脑 \(pid.prefix(6))"
            let now = Date().timeIntervalSince1970
            let share = opened.share.map { PeerShare(sid: $0.sid, until: now + min($0.ttl, PeerShare.ttlMax)) }
            let peer = Peer(pid: pid, fp: opened.fp, name: name, at: now, server: invite.server, team: invite.team, share: share)
            try store.setSecret(pKey(pid), p)
            // 同一台服务器上的同一台机器以前配过的换掉（服务器上也是换掉）；别的服务器上的照旧。共享的只换掉同一个会话的那一个：和配对、别的会话不相干
            var old = [Peer]()
            try change { all in
                old = all.filter {
                    ($0.fp == peer.fp && $0.server.url == peer.server.url && $0.share?.sid == share?.sid) || $0.pid == pid
                }
                all.removeAll { x in old.contains { $0.pid == x.pid } }
                all.append(peer)
            }
            for o in old where o.pid != pid {
                try? store.setSecret(pKey(o.pid), nil)
            }
            return peer
        } catch {
            // 服务器已经记下了、这边却没存成：把那条配对删掉，不留一条这台设备用不了的；没配成：告诉服务器这次作废
            if let committed {
                try? store.setSecret(pKey(committed), nil)
                _ = try? await req.post("pair_drop", ["pid": committed])
            } else {
                _ = try? await req.post("pair_close", ["rid": k.rid])
            }
            throw error
        }
    }

    /// 取消配对：服务器上的记录删掉（删不成也不拦着，回 false），这台设备上的密钥、配对表里的那一项删掉。共享来的会话「不再显示」也是它
    @discardableResult
    public func unpair(_ peer: Peer) async -> Bool {
        var told = true
        do {
            _ = try await requester(peer.server).post("pair_drop", ["pid": peer.pid])
        } catch {
            told = false
        }
        forget([peer.pid])
        forgetNet(peer.server)
        return told
    }

    // MARK: 会话

    /// 配对过的机器和它们上面可以接入的会话（照配对表的先后），再是共享来的会话（peer.share 不是 nil 的，各只有那一个会话）。每台服务器问一次。
    /// 共享来的到点了、服务器说没有了（对方停了、会话结束了）的从配对表里去掉，不在回的里面
    public func list() async -> [PeerListing] {
        let now = Date().timeIntervalSince1970
        forget(Set(book().filter { $0.share.map { $0.until <= now } == true }.map(\.pid)))
        let all = peers() + shares()
        var byServer = [ServerRef: [Peer]]()
        for p in all {
            byServer[p.server, default: []].append(p)
        }
        var out = [String: PeerListing]()
        await withTaskGroup(of: [PeerListing].self) { group in
            for (server, ps) in byServer {
                group.addTask { await self.list(on: server, ps) }
            }
            for await rows in group {
                for r in rows {
                    out[r.peer.pid] = r
                }
            }
        }
        let over = Set(out.values.filter { $0.gone && $0.peer.share != nil }.map(\.peer.pid))
        forget(over)
        for s in Set(all.filter { over.contains($0.pid) }.map(\.server)) { forgetNet(s) }
        return all.compactMap { over.contains($0.pid) ? nil : out[$0.pid] }
    }

    private func list(on server: ServerRef, _ ps: [Peer]) async -> [PeerListing] {
        let j: [String: Any]
        // 手里有的账号的状态是哪一份（可以是空的：带了 have 的，3.7.5 起的服务器才回 status）
        let have = lock.withLock { Dictionary(ps.compactMap { p in statuses[p.pid].map { (p.pid, $0.n) } }, uniquingKeysWith: { a, _ in a }) }
        var ask: [String: Any] = ["pids": ps.map(\.pid), "have": have]
        // 有共享来的才说：认得共享的服务器（级别 6 起）回的里面也有这一项
        if ps.contains(where: { $0.share != nil }) { ask["shares"] = true }
        do {
            j = try await requester(server).post("relay_list", ask)
        } catch {
            let f = error as? RemoteFailure ?? RemoteFailure("error")
            // 没问到：账号的状态照手里那一份（界面上写着是多久以前的）。这台手机在那台服务器上只有共享来的、都没有了的话，服务器连它也不认了
            let unknown = f.code == "unknown_device" && f.status == 403
            return ps.map { p in
                PeerListing(peer: p, gone: unknown && p.share != nil, sessions: [], failure: f, status: lock.withLock { statuses[p.pid]?.status })
            }
        }
        let shared = jsonBool(j["shares"]) == true
        let known = j["peers"] as? [String: Any] ?? [:]
        let rows = j["sessions"] as? [String: Any] ?? [:]
        let served = j["status"] is [String: Any]
        let status = j["status"] as? [String: Any] ?? [:]
        let now = Date().timeIntervalSince1970
        let listed = ps.map { peer in
            if let share = peer.share {
                return sharedRow(peer, share, known: known[peer.pid] as? [String: Any], rows: rows[peer.pid], served: shared)
            }
            guard let p = store.secret(pKey(peer.pid)) else {
                return PeerListing(peer: peer, gone: known[peer.pid] == nil, sessions: [], failure: RemoteFailure("no_key"), statusServed: served)
            }
            let keys = dirKeys(p), lkeys = launchKeys(p)
            var sessions = [RemoteSession]()
            var launcher: HostLauncher?
            for r in rows[peer.pid] as? [Any] ?? [] {
                guard let r = r as? [String: Any], let sid = r["sid"] as? String, sid.count == 32, Bytes.unhex(sid) != nil else { continue }
                let online = r["online"] as? Bool == true, busy = r["busy"] as? Bool == true
                if let info = dirOpen(keys, pid: peer.pid, sid: sid, r["blob"]) {
                    sessions.append(RemoteSession(sid: sid, info: info, online: online, viewers: jsonInt(r["viewers"]) ?? 0, busy: busy))
                } else if launcher == nil, let info = launchOpen(lkeys, pid: peer.pid, sid: sid, r["blob"]) {
                    // 那台机器的启动器：在服务器上它也是一个“会话”，说明是另一把密钥封的（有几个时认头一个）
                    launcher = HostLauncher(sid: sid, info: info, online: online, busy: busy)
                }
                // 都解不开的：不是这个配对的密钥封的（服务器、别人塞进来的），不显示
            }
            // 先起的在前（和 cca 的 remote list 一样：Mac App 照它排；拖动排过的另外照 SessionOrder）
            sessions.sort { $0.info.since < $1.info.since }
            var lan = Dictionary(sessions.map { ($0.sid, $0.info.lan) }, uniquingKeysWith: { a, _ in a })
            if let l = launcher, lan[l.sid] == nil { lan[l.sid] = [] } // 启动器的说明里没有地址：记下列到了它（learn）
            lock.withLock { lans[peer.pid] = lan }
            let st = known[peer.pid] == nil ? nil : statusOf(peer.pid, p: p, row: status[peer.pid], now: now)
            return PeerListing(peer: peer, gone: known[peer.pid] == nil, sessions: sessions, failure: nil, status: st, statusServed: served,
                               launcher: launcher)
        }
        // 这台服务器的入口：照各台电脑放上来的 Team 状态里配置最新的那一份（一样新的照配对表的先后）；都没说的（旧版的 cca）留着手里的
        var newest: HostTeam?
        for t in listed.compactMap({ $0.status?.team }) where t.entries != nil && t.seq > (newest?.seq ?? -1) {
            newest = t
        }
        if let e = newest?.entries {
            setEntries(server, Routes.entryURLs(e, primary: server.url))
        }
        return listed
    }

    /// relay_list 回的一个共享来的会话：peers 里的那一行有 share（还剩多少秒），会话只认链接里说的那一个，说明里别的都不要（SessionInfo.watched：总是只看）。
    /// 服务器认得共享（served）又不在回的里面的是没有了；旧版的服务器（退回去了）说不准，当没问到
    private func sharedRow(_ peer: Peer, _ share: PeerShare, known: [String: Any]?, rows: Any?, served: Bool) -> PeerListing {
        guard let p = store.secret(pKey(peer.pid)) else {
            return PeerListing(peer: peer, gone: known == nil && served, sessions: [], failure: RemoteFailure("no_key"))
        }
        guard let row = known?["share"] as? [String: Any] else {
            return PeerListing(peer: peer, gone: served, sessions: [], failure: served ? nil : RemoteFailure("old_server"))
        }
        let keys = dirKeys(p)
        var one: RemoteSession?
        for r in rows as? [Any] ?? [] {
            guard one == nil, let r = r as? [String: Any], r["sid"] as? String == share.sid,
                  let info = dirOpen(keys, pid: peer.pid, sid: share.sid, r["blob"]) else { continue }
            one = RemoteSession(sid: share.sid, info: info.watched, online: r["online"] as? Bool == true, viewers: jsonInt(r["viewers"]) ?? 0,
                                busy: r["busy"] as? Bool == true)
        }
        lock.withLock { lans[peer.pid] = [share.sid: []] }   // 共享的不走局域网直连
        // 到点的时候以服务器说的为准：这台手机的钟改过、差得多了才换（每次都差一点，不为它写文件）
        var now = peer
        if let left = jsonNumber(row["left"]), left.isFinite, left >= 0 {
            let until = Date().timeIntervalSince1970 + min(left, PeerShare.ttlMax)
            if abs(until - share.until) > 60 {
                now = Peer(pid: peer.pid, fp: peer.fp, name: peer.name, at: peer.at, server: peer.server, team: peer.team,
                           share: PeerShare(sid: share.sid, until: until))
                try? change { all in
                    if let i = all.firstIndex(of: peer) { all[i] = now }
                }
            }
        }
        return PeerListing(peer: now, gone: false, sessions: one.map { [$0] } ?? [], failure: nil)
    }

    /// relay_list 回的一个配对的状态（`{"blob", "age"}`，和手里那一份一样的是 `{"same": true, "age"}`）：解开、记下；没有的（还没放过、
    /// 服务器重启过、对方取消了配对）、解不开的把手里那一份也忘掉
    private func statusOf(_ pid: String, p: Bytes, row: Any?, now: Double) -> HostStatus? {
        let r = row as? [String: Any]
        let age = r.flatMap { finiteNumber($0["age"]) } ?? 0
        if let r, jsonBool(r["same"]) == true {
            return lock.withLock {
                guard var s = statuses[pid] else { return nil }
                s.status.age = max(age, 0)
                s.status.received = now
                statuses[pid] = s
                return s.status
            }
        }
        guard let blob = r?["blob"] as? [String: Any], let n = blob["n"] as? String,
              let s = statusOpen(statusKeys(p), pid: pid, blob, age: age, received: now)
        else {
            lock.withLock { statuses[pid] = nil }
            return nil
        }
        lock.withLock { statuses[pid] = (n, s) }
        return s
    }

    /// 接入一个会话（一次连接；断了要不要重新接上由调用方定，见 Attachment）。first：握手以后的头一帧，进启动器时是 LAUNCH（launch）
    func link(_ peer: Peer, sid: String, cols: Int, rows: Int, readOnly: Bool, first: Bytes? = nil, queue: DispatchQueue,
              events: Link.Events) async throws -> Link {
        guard Frame.validSize(cols, rows), let p = store.secret(pKey(peer.pid)) else { throw RemoteFailure("error") }
        // 别人只共享了一个会话给这台手机看：别的会话接不了，只看（宿主那头也只替它转只看的那几样）
        if let s = peer.share, s.sid != sid { throw RemoteFailure("no_session") }
        let readOnly = readOnly || peer.share != nil
        let req = try requester(peer.server)
        try await learn(peer, sid: sid)
        if let l = await direct(peer, sid: sid, p: p, me: req.identity.fp, cols: cols, rows: rows, readOnly: readOnly, first: first,
                                queue: queue, events: events) {
            return l
        }
        let t: [String: Any]
        do {
            t = try await req.post("relay_attach", ["sid": sid, "pid": peer.pid])
        } catch let f as RemoteFailure where peer.share != nil && (f.code == "no_session" || f.code == "unknown_device") {
            // 共享没有了和会话没有了，服务器回的一样：再列一次分得出来（会话那头正在重连的，共享还在）
            throw await ended(peer) ? RemoteFailure("unshared") : f
        }
        guard let tid = t["tid"] as? String, tid.count == 32, Bytes.unhex(tid) != nil, let ts = t["tkey"] as? String,
              let tkey = Bytes.unb64(ts), tkey.count == 32, let port = jsonInt(t["port"]), (1...65535).contains(port),
              let channel = Channel(p: p, pid: peer.pid, sid: sid, fpH: peer.fp, fpV: req.identity.fp)
        else { throw RemoteFailure("error") }
        // 服务器自己的地址：数据端口是票据里说的；入口只有一个端口，接口和数据都走它。照记着的先后一个个试（Link）
        let server = peer.server
        var targets = [Link.Target]()
        for u in routeOrder(server, .relay) {
            if u == server.url {
                targets.append(Link.Target(host: server.host, port: UInt16(port), url: u))
            } else if let hp = Routes.hostPort(u) {
                targets.append(Link.Target(host: hp.host, port: hp.port, url: u))
            }
        }
        let link = Link(targets: targets, route: .relay(tid: tid, tkey: tkey), channel: channel, cols: cols, rows: rows, readOnly: readOnly,
                        first: first, queue: queue, events: events) { [weak self] good, failed in
            self?.routeSettle(server, .relay, good: good, failed: failed)
        }
        link.start()
        return link
    }

    /// 别人共享来的会话：是不是没有了（对方停了、到点了、会话结束了）。没有了就从配对表里去掉；没问到的不算
    private func ended(_ peer: Peer) async -> Bool {
        guard await list(on: peer.server, [peer]).first?.gone == true else { return false }
        forget([peer.pid])
        forgetNet(peer.server)
        return true
    }

    /// 还没列到的会话（刚远程启动的、上次列会话以后才起的）、启动器：先只列这一台电脑，记下会话的说明里宿主在局域网里的地址再接
    /// （命令行的 cca remote launch 也是等列到了新会话才接）。列到了、里面没有它：服务器上还没有它，和 relay_attach 一样说 no_session
    /// （刚远程启动的会话 Attachment 隔一会儿再问：问的次数和以前一样，一次一个请求）。没问到服务器、对方取消了配对的照旧往下接，
    /// 由 relay_attach 说
    private func learn(_ peer: Peer, sid: String) async throws {
        guard lock.withLock({ lans[peer.pid]?[sid] == nil }) else { return }
        guard let got = await list(on: peer.server, [peer]).first, got.failure == nil, !got.gone else { return }
        // 照这一次列到的说（同时在列的那一次可能先问的、后回来，盖掉 lans）
        if !got.sessions.contains(where: { $0.sid == sid }), got.launcher?.sid != sid { throw RemoteFailure("no_session") }
    }

    /// 局域网直连（Lan.swift）：列会话时记下的说明里有宿主在局域网里的地址、这台手机和它在同一个网段里时先直接连，握完手回 Link；
    /// 没成回 nil（照旧经服务器），这台电脑 Lan.skipAfterMiss 里不再试。启动器的说明里没有地址：远程启动、远程管理总是经服务器
    private func direct(_ peer: Peer, sid: String, p: Bytes, me: String, cols: Int, rows: Int, readOnly: Bool, first: Bytes?,
                        queue: DispatchQueue, events: Link.Events) async -> Link? {
        let now = monotonic()
        let addrs = lock.withLock { () -> [String] in
            if let t = lanMissed[peer.pid], now - t < Lan.skipAfterMiss { return [] }
            return lans[peer.pid]?[sid] ?? []
        }
        guard !addrs.isEmpty else { return nil }
        let near = Lan.candidates(addrs, mine: Lan.ifaces())
        guard !near.isEmpty else { return nil }
        for a in near {
            guard let channel = Channel(p: p, pid: peer.pid, sid: sid, fpH: peer.fp, fpV: me) else { return nil }
            if let l = await Lan.dial(host: a.host, port: a.port, channel: channel, cols: cols, rows: rows, readOnly: readOnly,
                                      first: first, queue: queue, events: events) {
                return l
            }
        }
        lock.withLock { lanMissed[peer.pid] = monotonic() }
        return nil
    }

    /// 请那台机器上的启动器照模板起一个新的会话（Launch.swift）：进启动器（票据、开场白、握手都和接入会话一样），头一帧说要起哪个
    /// （LAUNCH），等它回话（LAUNCHED），从要票据算起最多 20 秒。cols、rows：新会话的大小（LaunchAsk 的范围）；line：开场白（模板
    /// 能带的才给）；account：挑的账号（LaunchAccount.id；那台电脑上的 cca 是旧版时不给）；dir：选的项目（要选的模板才给：LaunchTemplate.pick，
    /// projects 列出来的一个）；review：这个会话打开并行评审（LauncherInfo.reviewer
    /// 说得出由谁评审的才给）；grant：风控冲突确认后带回的授权。起来了回新会话的编号：接着用 Attachment（fresh）接入它
    public func launch(_ peer: Peer, launcher: String, template: LaunchTemplate, cols: Int, rows: Int, line: String? = nil,
                       account: String? = nil, dir: String? = nil, review: Bool = false, grant: String? = nil) async -> LaunchResult {
        guard let ask = LaunchAsk.frame(id: template.id, digest: template.digest, cols: cols, rows: rows, line: line, account: account,
                                        dir: dir, review: review, grant: grant) else {
            return .failed(RemoteFailure("bad_ask"))
        }
        return await awaitLaunch { events in
            try await self.link(peer, sid: launcher, cols: cols, rows: rows, readOnly: false, first: ask,
                                queue: DispatchQueue(label: "cca.remote.launch"), events: events)
        }
    }

    /// 问那台机器起会话时能选哪些项目（Projects.swift，没写文件夹的模板用）：和 launch 一样进启动器（票据、开场白、握手），头一帧是问的那一句，等它回话
    /// （LAUNCHED），从要票据算起最多 20 秒。只问，不起会话
    public func projects(_ peer: Peer, launcher: String) async -> ProjectsResult {
        await awaitReply(timeout: LaunchWait.timeout, read: ProjectsResult.parse) { events in
            try await self.link(peer, sid: launcher, cols: 80, rows: 24, readOnly: false, first: LaunchAsk.projects,
                                queue: DispatchQueue(label: "cca.remote.projects"), events: events)
        }
    }

    /// 请那台机器上的启动器接着以前的一个会话再起一次（LauncherInfo.canResume；同 launch，说的是会话）：session 是它的编号（HostResume.id），文件夹、
    /// 参数是那台机器照记录定的；account：换成哪个账号（AccountStatus.id；nil：用它原来的）
    public func resume(_ peer: Peer, launcher: String, session: String, cols: Int, rows: Int, account: String? = nil, review: Bool = false,
                       grant: String? = nil) async -> LaunchResult {
        guard let ask = LaunchAsk.frame(session: session, cols: cols, rows: rows, account: account, review: review, grant: grant) else {
            return .failed(RemoteFailure("bad_ask"))
        }
        return await awaitLaunch { events in
            try await self.link(peer, sid: launcher, cols: cols, rows: rows, readOnly: false, first: ask,
                                queue: DispatchQueue(label: "cca.remote.launch"), events: events)
        }
    }

    /// 请那台机器做一样（远程管理，Manage.swift）：进它的启动器（launcher：启动器的编号；票据、开场白、握手都和接入会话一样），
    /// 头一帧说做哪一样（MANAGE），等它回话（MANAGED），从要票据算起最多 30 秒（那台机器等命令最多 15 秒，再久先回 pending；
    /// 代理中转的测速、测延迟是 90 秒：ManageWait）
    public func manage(_ peer: Peer, launcher: String, op: ManageOp) async -> ManageResult {
        guard let ask = op.frame else { return .failed(RemoteFailure("bad_ask")) }
        return await awaitReply(timeout: ManageWait.timeout(op), read: ManageResult.parse) { events in
            try await self.link(peer, sid: launcher, cols: 80, rows: 24, readOnly: false, first: ask,
                                queue: DispatchQueue(label: "cca.remote.manage"), events: events)
        }
    }

    /// 多账号协作的看板、判别器的偏好表（op 是 swarmBoard、swarmRoute，Board.swift）：和 manage 一样进启动器（票据、开场白、握手），头一帧是
    /// MANAGE，等它回话（MANAGED：看板、一条的全文、偏好表），从要票据算起最多 30 秒。启动器自己答、不起 cca
    public func swarm(_ peer: Peer, launcher: String, op: ManageOp) async -> SwarmReply {
        switch op {
        case .swarmBoard, .swarmRoute: break
        default: return .failed(RemoteFailure("bad_ask"))
        }
        guard let ask = op.frame else { return .failed(RemoteFailure("bad_ask")) }
        return await awaitReply(timeout: ManageWait.timeout(op), read: SwarmReply.parse) { events in
            try await self.link(peer, sid: launcher, cols: 80, rows: 24, readOnly: false, first: ask,
                                queue: DispatchQueue(label: "cca.remote.swarm"), events: events)
        }
    }

    /// 把那台机器上的一个会话共享出去、看它共享给了谁、停止一个共享（op 是 shareList、share、shareLink、unshare，Share.swift）：和 manage 一样进启动器
    /// （票据、开场白、握手），头一帧是 MANAGE，等它回话（MANAGED）。看的那一样启动器自己答，别的运行 cca 的同一条命令；从要票据算起最多等多久见 ManageWait
    public func sharing(_ peer: Peer, launcher: String, op: ManageOp) async -> ShareReply {
        switch op {
        case .shareList, .share, .shareLink, .unshare: break
        default: return .failed(RemoteFailure("bad_ask"))
        }
        guard let ask = op.frame else { return .failed(RemoteFailure("bad_ask")) }
        return await awaitReply(timeout: ManageWait.timeout(op), read: ShareReply.parse) { events in
            try await self.link(peer, sid: launcher, cols: 80, rows: 24, readOnly: false, first: ask,
                                queue: DispatchQueue(label: "cca.remote.share"), events: events)
        }
    }

    /// 那台机器上的定时任务：看有哪些、加、改、现在就跑……（Schedule.swift）：和 manage 一样进启动器（票据、开场白、握手），头一帧是 MANAGE，等它回话
    /// （MANAGED）。看的启动器自己答，别的运行 cca schedule；从要票据算起最多等多久见 ManageWait
    public func schedule(_ peer: Peer, launcher: String, _ ask: ScheduleAsk) async -> ScheduleReply {
        let op = ManageOp.schedule(ask)
        guard let first = op.frame else { return .failed(RemoteFailure("bad_ask")) }
        return await awaitReply(timeout: ManageWait.timeout(op), read: ScheduleReply.parse) { events in
            try await self.link(peer, sid: launcher, cols: 80, rows: 24, readOnly: false, first: first,
                                queue: DispatchQueue(label: "cca.remote.schedule"), events: events)
        }
    }

    /// 给一个会话起别名（alias：空的是去掉；宿主清理：空白并成一个、去掉控制字符、最多 SessionInfo.aliasMax 个字）：进这个会话（票据、开场白、
    /// 握手都和接入一样），头一帧就是 RENAME（不发 HELLO：不算接进了会话、不改它的大小），等宿主回 RENAMED，从要票据算起最多 25 秒。
    /// 只给说明里说了改得了的会话（SessionInfo.canRename：能操作的配对、cca 3.9.5 起的宿主；别的宿主不回，等到时限）。别名记在那台电脑的
    /// 宿主里：电脑上的列表、Mac App、别的手机都照它显示，这台手机下次刷新会话的列表时看到
    public func rename(_ peer: Peer, sid: String, alias: String) async -> RenameResult {
        let b = Bytes(utf8: alias)
        guard b.count <= 4096 else { return .failed(RemoteFailure("bad_ask")) }
        return await awaitReply(timeout: RenameResult.timeout, read: RenameResult.parse) { events in
            try await self.link(peer, sid: sid, cols: 80, rows: 24, readOnly: false, first: Frame.make(Frame.rename, b),
                                queue: DispatchQueue(label: "cca.remote.rename"), events: events)
        }
    }
}

/// push_set 的结果（`RemoteClient.pushSet`）
public enum PushSetResult: Equatable, Sendable {
    /// 登记上了。filtered：服务器认了 sids、只推那几个会话；没带 sids 时总是 false，旧的服务器不认 sids（照旧都推）时也是 false。
    /// usage：服务器认了 usage（推得了额度的通知）；没带 usage 时总是 false，旧的服务器（3.7.5 以前的）也是 false
    case ok(filtered: Bool, usage: Bool)
    case failed(RemoteFailure)
}
