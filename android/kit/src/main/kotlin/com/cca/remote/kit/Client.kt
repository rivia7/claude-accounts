// 客户端（Client.swift）：身份、配对表、配对、列会话、接入、远程启动、远程管理。和 server/web/core.js 的 Client 是同一套流程。
// 都是阻塞的（Swift 那边是 async）：App 在后台的线程上调
package com.cca.remote.kit

import java.util.concurrent.Callable

/** 配对过的一台机器（这台手机能接入它上面的会话） */
data class Peer(
    /** 配对编号（服务器只知道它） */
    val pid: String,
    /** 那台机器的指纹（服务器验过签名的、和它在密文里说的一样） */
    val fp: String,
    /** 给人看的名字 */
    val name: String,
    /** 什么时候配的（秒） */
    val at: Double,
    /** 配对记在哪台服务器上：经它接入 */
    val server: ServerRef,
    /** 那台服务器是哪个 Team 的（名字，给人看的；维护者的服务器没有） */
    val team: String?,
    /** 不是配对：那台机器的主人只共享了一个会话给这台手机看（Share.kt）。这样的在 RemoteClient.shares 里，不在 peers 里 */
    val share: PeerShare? = null,
) {
    val id: String get() = pid

    /** 存进配对表的那一份（和 Swift 的 Codable 一样的键；没有 Team 的不写 team，不是共享来的不写 share） */
    fun toJson(): Map<String, Any?> {
        val m = LinkedHashMap<String, Any?>()
        m["pid"] = pid
        m["fp"] = fp
        m["name"] = name
        m["at"] = at
        m["server"] = server.toJson()
        if (team != null) m["team"] = team
        if (share != null) m["share"] = share.toJson()
        return m
    }

    companion object {
        fun fromJson(x: Any?): Peer? {
            val j = jsonObject(x) ?: return null
            val team = j["team"]
            if (team != null && team !is String) return null
            val share = j["share"]
            return Peer(
                pid = j["pid"] as? String ?: return null,
                fp = j["fp"] as? String ?: return null,
                name = j["name"] as? String ?: return null,
                at = jsonNumber(j["at"]) ?: return null,
                server = ServerRef.fromJson(j["server"]) ?: return null,
                team = team as String?,
                share = if (share == null) null else PeerShare.fromJson(share) ?: return null,
            )
        }
    }
}

/**
 * 存东西的地方。密钥（这台设备在每台服务器上的身份、每个配对的密钥 P）App 里存进系统的密钥库加密的文件，配对表（不是秘密）存文件；
 * 测试、命令行里是一个目录
 */
interface RemoteStore {
    fun secret(key: String): ByteArray?

    fun setSecret(key: String, value: ByteArray?)

    fun peersData(): ByteArray?

    fun setPeersData(data: ByteArray)
}

/** 配对的进度：算密钥（PBKDF2，要一会儿）、问服务器、等对方确认 */
enum class PairStep { Deriving, Asking, Confirming }

/** 一台机器和它上面这台手机能接入的会话、它放上来的账号的状态 */
data class PeerListing(
    val peer: Peer,
    /** 对方已经取消了配对 */
    val gone: Boolean,
    val sessions: List<RemoteSession>,
    /** 没问到这台机器所在的服务器（原因） */
    val failure: RemoteFailure?,
    /**
     * 那台机器放上来的账号的状态（Status.kt）：还没放过（旧版的 cca、刚配好还没查过用量）、服务器重启过（它只在内存里存着）、
     * 解不开时是 null
     */
    val status: HostStatus? = null,
    /** 那台服务器转不转账号的状态（3.7.5 起的才转：旧的服务器上 status 总是 null，要管理员更新服务器） */
    val statusServed: Boolean = false,
    /** 那台机器的启动器（Launch.kt）：这台手机能照它的模板远程启动会话。那台机器没让这台手机远程启动、旧版的 cca 是 null */
    val launcher: HostLauncher? = null,
)

class RemoteSession(
    val sid: String,
    val info: SessionInfo,
    /** 那台机器这会儿连着服务器 */
    val online: Boolean,
    /** 现在有几处接着 */
    val viewers: Int,
    busy: Boolean = false,
) {
    /** 连着服务器、那台机器上的宿主却有一阵没说话了（被挂起了、睡着了；3.8.0 起的服务器才给）：接不上，Mac App 上是「无响应」 */
    val busy: Boolean = online && busy

    val id: String get() = sid

    /** 接得上（Mac App 的 attachable：state 是 ok） */
    val attachable: Boolean get() = online && !busy

    override fun equals(other: Any?): Boolean =
        other is RemoteSession && sid == other.sid && info == other.info && online == other.online && busy == other.busy && viewers == other.viewers

    override fun hashCode(): Int = listOf(sid, info, online, busy, viewers).hashCode()

    override fun toString(): String = "RemoteSession(sid=$sid, info=$info, online=$online, busy=$busy, viewers=$viewers)"
}

class RemoteClient(
    private val store: RemoteStore,
    /** 配对时告诉对方这台设备叫什么 */
    @Volatile var deviceName: String,
) {
    private val lock = Any()

    /** 改配对表时拿着（change） */
    private val bookLock = Any()
    private val requesters = HashMap<String, Requester>()

    /** 解开过的账号的状态（配对编号 → 那一份的 n 和解开的）：查的时候告诉服务器手里有哪一份（have），一样的它就不再发 */
    private val statuses = HashMap<String, Pair<String, HostStatus>>()

    /**
     * 会话的说明里宿主在局域网里的地址（配对编号 → 会话编号 → SessionInfo.lan；启动器是空的）：列会话时记下，接入时先直接连（Lan.kt）；
     * 没有这一项的是还没列到的（learn）。没问到服务器时留着上一次的（服务器连不上、电脑就在这个局域网里时照样接得上）
     */
    private val lans = HashMap<String, Map<String, List<String>>>()

    /** 直接连没成的电脑（配对编号 → 什么时候，单调时钟）：Lan.skipAfterMiss 里不再试 */
    private val lanMissed = HashMap<String, Double>()

    /** 各台服务器的入口和记着的先后（服务器的地址 → 存着的那一份，Route.kt）：读过一次就留在这里 */
    private val nets = HashMap<String, ServerNet>()

    /**
     * Android 才有的（Swift 没有）：这台手机让不让 App 连局域网里的地址。Android 17 起要用户同意本地网络的权限（ACCESS_LOCAL_NETWORK），
     * 没同意的连局域网里的地址等满了才放弃：App 设成看权限，没同意时不直接连、照旧经服务器。ccaguest、Android 16 以前总是让
     */
    @Volatile
    var lanAllowed: () -> Boolean = { true }

    /** Android 才有的：有能直接连的（会话的说明里有地址、和这台手机在同一个网段里）而 lanAllowed 说不让时告诉 App（问用户要权限）；在后台线程上调 */
    @Volatile
    var lanWanted: () -> Unit = {}

    // ---- 身份、配对表

    private fun idKey(s: ServerRef): String = "id " + s.url

    private fun pKey(pid: String): String = "p $pid"

    private fun netKey(s: ServerRef): String = "net " + s.url

    /** 这台设备在这台服务器上的身份：第一次用时生成。每台服务器一把（几台服务器之间认不出是同一台手机） */
    fun identity(server: ServerRef): Identity {
        store.secret(idKey(server))?.let { raw -> Identity.of(raw)?.let { return it } }
        val raw = Identity.generate()
        store.setSecret(idKey(server), raw)
        return Identity.of(raw) ?: throw RemoteFailure("error")
    }

    fun requester(server: ServerRef): Requester =
        synchronized(lock) {
            requesters[server.url]?.takeIf { it.server == server }
                ?: Requester(
                    server,
                    identity(server),
                    Requester.Book(
                        order = { routeOrder(server, RouteLane.Api) },
                        settle = { good, failed -> routeSettle(server, RouteLane.Api, good, failed) },
                    ),
                ).also { requesters[server.url] = it }
        }

    // ---- 入口（Route.kt）

    /** 这台服务器记着的那一份（在 lock 里调） */
    private fun netLocked(s: ServerRef): ServerNet = nets.getOrPut(s.url) { ServerNet.of(store.secret(netKey(s))) }

    /** 存下（在 lock 里调）：什么都没记的不留。存不成不算错（只是下次再试一遍） */
    private fun saveLocked(s: ServerRef, net: ServerNet) {
        nets[s.url] = net
        bestEffort { store.setSecret(netKey(s), if (net.isEmpty) null else net.data) }
    }

    /** 这台服务器的几个地址（在 lock 里调）：第一个是它自己的；没有指纹的（照证书机构验的）没有入口 */
    private fun urlsLocked(s: ServerRef): List<String> =
        if (s.pins.isEmpty()) listOf(s.url) else listOf(s.url) + netLocked(s).alt.filter { it != s.url }

    /** 这一次照什么先后试 */
    fun routeOrder(s: ServerRef, lane: RouteLane): List<String> =
        synchronized(lock) {
            val urls = urlsLocked(s)
            if (urls.size > 1) Routes.order(urls, netLocked(s)[lane], nowEpoch().toLong()) else urls
        }

    /** 试完了：good 是通了的那个（没有是 null），failed 是连不上的那几个。变了才存 */
    fun routeSettle(s: ServerRef, lane: RouteLane, good: String?, failed: List<String>) {
        synchronized(lock) {
            val urls = urlsLocked(s)
            if (urls.size > 1) {
                val net = netLocked(s)
                Routes.settled(urls, net[lane], good, failed, nowEpoch().toLong())?.let { saveLocked(s, net.with(lane, it)) }
            }
        }
    }

    /**
     * 这台服务器的入口换成这一份（https://主机:端口）。merge：二维码里的（可能放不下整份）排在前面、手里原来的接在后面；
     * 不是 merge 的（电脑放上来的 Team 状态里的整份）就照它。没变不存
     */
    fun setEntries(s: ServerRef, urls: List<String>, merge: Boolean = false) {
        if (s.pins.isEmpty()) return
        synchronized(lock) {
            val net = netLocked(s)
            val alt = ArrayList<String>()
            for (u in urls + (if (merge) net.alt else emptyList())) {
                if (u != s.url && u !in alt && alt.size < Routes.altMax) alt.add(u)
            }
            // 一个入口都没有了：记着的先后也不留
            if (alt != net.alt) saveLocked(s, if (alt.isEmpty()) ServerNet() else net.copy(alt = alt))
        }
    }

    /** 这台手机到这台服务器现在怎么走：有哪些入口，请求、远程会话的连接各经哪个（设置页里说；直接连的是 null） */
    fun paths(server: ServerRef): ServerPaths =
        synchronized(lock) {
            val net = netLocked(server)
            val alt = if (server.pins.isEmpty()) emptyList() else net.alt.filter { it != server.url }
            val api = net.api.url.takeIf { it in alt }?.let { Routes.entryText(it) }
            val relay = net.relay.url.takeIf { it in alt }?.let { Routes.entryText(it) }
            ServerPaths(alt.map { Routes.entryText(it) }, api, relay)
        }

    /** 这台服务器上一个配对、一个共享来的会话都没有了：入口、记着的先后不留 */
    private fun forgetNet(s: ServerRef) {
        if (book().any { it.server.url == s.url }) return
        synchronized(lock) {
            nets.remove(s.url)
            bestEffort { store.setSecret(netKey(s), null) }
        }
    }

    /**
     * 数据端口的几个地址，照记着的先后（Link、Listener 一个个试）。服务器自己的地址：数据端口是票据里说的；入口只有一个端口，
     * 接口和数据都走它
     */
    private fun targets(server: ServerRef, port: Int): List<Link.Target> =
        routeOrder(server, RouteLane.Relay).mapNotNull { u ->
            if (u == server.url) {
                Link.Target(server.host, port, u)
            } else {
                Routes.hostPort(u)?.let { Link.Target(it.first, it.second, u) }
            }
        }

    /** 配对过的机器 */
    fun peers(): List<Peer> = book().filter { it.share == null }

    /** 别人只共享给这台手机看的会话（一个会话一项：Peer.share），照打开链接的先后；到点了的不算 */
    fun shares(): List<Peer> {
        val now = nowEpoch()
        return book().filter { it.share != null && it.share.until > now }
    }

    /** 配对表里的全部：配对的、共享来的 */
    private fun book(): List<Peer> {
        val d = store.peersData() ?: return emptyList()
        val all = jsonArray(Json.parse(d)) ?: return emptyList()
        // 和 Swift 的 JSONDecoder 一样：有一项读不了就当整个没有
        return all.map { Peer.fromJson(it) ?: return emptyList() }
    }

    /** 改配对表（读出来、改、写回是一口气的：列会话时去掉没有了的共享，可能和配对、取消配对同时）；没变的不写 */
    private fun change(edit: (List<Peer>) -> List<Peer>) {
        synchronized(bookLock) {
            val old = book()
            val all = edit(old)
            if (all != old) store.setPeersData(Json.bytes(all.map { it.toJson() }))
        }
    }

    /** 配对表里去掉这几项（编号），它们的密钥也删掉 */
    private fun forget(pids: Set<String>) {
        if (pids.isEmpty()) return
        bestEffort { change { all -> all.filter { it.pid !in pids } } }
        for (p in pids) bestEffort { store.setSecret(pKey(p), null) }
    }

    /** 这台设备在这台服务器上的指纹（设置页里显示前几位，电脑那头 cca remote peers 看得到同一个） */
    fun fingerprint(server: ServerRef): String? =
        try {
            identity(server).fp
        } catch (e: Exception) {
            null
        }

    // ---- 推送

    /** 这台手机上每个配对的通知密钥（App 把它们存起来，收推送的那一头用） */
    fun noteKeys(): List<NoteKey> = peers().mapNotNull { p -> store.secret(pKey(p.pid))?.let { NoteKey(pid = p.pid, p = it, name = p.name) } }

    /** 配对的机器所在的服务器，每台一次（照配对表的先后） */
    fun servers(): List<ServerRef> {
        val seen = HashSet<String>()
        return peers().map { it.server }.filter { seen.add(it.url) }
    }

    /**
     * 在这台服务器上登记推送（push_set，只有手机能发）：令牌和推送的环境；令牌空的是拿掉。sids：只推这几个会话（会话编号，最多 8 个；
     * 空的是一个都不推：「已关闭的会话也推送」关着时是 App 里开着的那个），null 是都推。usage：也推额度的通知（额度用完了、恢复了），
     * null 是不说（服务器当作不推）。没成的原因：no_push（这台服务器没接推送网关）、denied（服务器不认这台手机了）……
     */
    fun pushSet(server: ServerRef, token: String, env: String, sids: List<String>? = null, usage: Boolean? = null): PushSetResult {
        val body = LinkedHashMap<String, Any?>()
        body["token"] = token
        body["env"] = env
        if (sids != null) body["sids"] = sids
        if (usage != null) body["usage"] = usage
        return try {
            val j = requester(server).post("push_set", body)
            PushSetResult.Ok(filtered = sids != null && j["sids"] == true, usage = usage != null && j["usage"] == true)
        } catch (e: Exception) {
            PushSetResult.Failed(e as? RemoteFailure ?: RemoteFailure("error"))
        }
    }

    /**
     * 登记直推（Android 才有：没有推送服务，App 自己连着这台服务器收，Listen.kt；级别 4 起的服务器才认）：push_set 的 env 是 direct、
     * 不带令牌。sids、usage 和 pushSet 的一样。拿掉和推送服务的一样：pushSet(server, "", "")。没成的原因：旧的服务器不认（no_push、
     * bad；成了却没说 direct 的当 no_direct）、denied……
     */
    fun pushDirect(server: ServerRef, sids: List<String>? = null, usage: Boolean? = null): PushSetResult {
        val body = LinkedHashMap<String, Any?>()
        body["env"] = "direct"
        if (sids != null) body["sids"] = sids
        if (usage != null) body["usage"] = usage
        return try {
            val j = requester(server).post("push_set", body)
            if (j["direct"] != true) return PushSetResult.Failed(RemoteFailure("no_direct", 200))
            PushSetResult.Ok(filtered = sids != null && j["sids"] == true, usage = usage != null && j["usage"] == true)
        } catch (e: Exception) {
            PushSetResult.Failed(e as? RemoteFailure ?: RemoteFailure("error"))
        }
    }

    /**
     * 连着这台服务器收通知（直推，Listen.kt）：换一张收通知的票据（push_listen：登记了直推的才给，不然是 no_direct），备好连接。
     * 回的还没连：拿到手（记下它，好在事件里 ack）再 start。一次连接，断了要不要重新连由调用方定。没换到票据抛 RemoteFailure
     */
    fun listen(server: ServerRef, queue: SerialQueue, events: Listener.Events): Listener {
        val t = requester(server).post("push_listen", emptyMap())
        val tid = (t["tid"] as? String)?.takeIf { it.length == 32 && unhex(it) != null } ?: throw RemoteFailure("error")
        val tkey = (t["tkey"] as? String)?.let { unb64(it) }?.takeIf { it.size == 32 } ?: throw RemoteFailure("error")
        val port = jsonInt(t["port"])?.takeIf { it in 1..65535 } ?: throw RemoteFailure("error")
        val ping = jsonInt(t["ping"])?.takeIf { it in Listener.PING_RANGE } ?: Listener.PING_DEFAULT
        // 服务器有入口时照记着的先后一个个试（和 link 一样），试完记一笔
        return Listener(
            targets(server, port.toInt()), tid, tkey, ping.toDouble(), queue, events,
            routed = { good, failed -> routeSettle(server, RouteLane.Relay, good, failed) },
        )
    }

    // ---- 配对

    /**
     * 扫到的二维码（或者粘贴的链接）里的配对码：和那台机器配对。回配对表里新的那一项。共享的链接（PairInvite.share）也走这里：配好的那一项
     * 只有对方说的那一个会话（Peer.share），到点就没有了。没成抛 RemoteFailure
     */
    fun pair(invite: PairInvite, progress: (PairStep) -> Unit = {}): Peer {
        // 二维码里的入口先记下：这台手机连不上服务器自己的地址时，配对的请求就经它们走
        setEntries(invite.server, invite.entries, merge = true)
        try {
            return pairing(invite, progress)
        } catch (e: Exception) {
            // 没配成：这台服务器上一个配对都没有的话，入口也不留。被取消的（线程中断了）也要删：先清掉中断，删完再还原
            val interrupted = Thread.interrupted()
            try {
                bestEffort { forgetNet(invite.server) }
            } finally {
                if (interrupted) Thread.currentThread().interrupt()
            }
            throw e
        }
    }

    private fun pairing(invite: PairInvite, progress: (PairStep) -> Unit): Peer {
        val req = requester(invite.server)
        val me = req.identity
        progress(PairStep.Deriving)
        val k = pairKeys(invite.code)
        stopIfInterrupted()
        val nb = random(32)
        val once = if (invite.share) LinkKey() else null
        val mine = pairMsg(k.keys, k.rid, "b", me.fp, nb, deviceName, once?.pub)
        progress(PairStep.Asking)
        try {
            // 带上公钥：这台设备不在服务器的设备清单里，凭这次配对（知道配对码才知道 rid）让服务器认它
            req.post("pair_put", mapOf("rid" to k.rid, "pub" to me.pub, "m" to mine))
        } catch (e: RemoteFailure) {
            // 没有这个配对码（过期了、用过了）、它不是开给手机的：服务器对不认识的设备回的都一样
            if (e.status in listOf(400, 403, 404, 409)) throw RemoteFailure("no_pairing", e.status)
            throw e
        }
        var committed: String? = null
        try {
            var theirs: Triple<Any, String, String>? = null
            for (i in 0 until 4) {
                if (theirs != null) break
                val j = req.post("pair_get", mapOf("rid" to k.rid, "wait" to 10))
                stopIfInterrupted()
                val m = j["m"]
                val fp = j["fp"] as? String
                if (m != null && fp != null) theirs = Triple(m, fp, j["name"] as? String ?: "")
            }
            if (theirs == null) throw RemoteFailure("no_answer")
            val opened = pairOpen(k.keys, k.rid, "a", theirs.first)
            // 链接说的是配对还是共享，要和对方封在里面的一样：别让一个共享的链接配成整台机器的，也别反过来
            if (opened == null || opened.fp != theirs.second || opened.fp == me.fp || (opened.share != null) != invite.share) {
                throw RemoteFailure("bad_peer")
            }
            val plain = pairSecret(k.kc, opened.n, nb, opened.fp, me.fp)
            val (p, pid) = opened.share.let { offer ->
                if (offer == null) plain else once?.secret(plain.first, offer.x) ?: throw RemoteFailure("bad_peer")
            }
            progress(PairStep.Confirming)
            var done = req.post("pair_commit", mapOf("rid" to k.rid, "pid" to pid))["done"] == true
            stopIfInterrupted()
            for (i in 0 until 6) {
                if (done) break
                done = req.post("pair_get", mapOf("rid" to k.rid, "wait" to 10, "until" to "done"))["done"] == true
                stopIfInterrupted()
            }
            if (!done) throw RemoteFailure("no_answer")
            committed = pid
            // 名字先用服务器的设备清单里那台机器叫什么（访客问到的总是空的），再是它自己说的、二维码里写的
            val named = listOf(theirs.third, opened.name, invite.machine).map { clean(it, peerName) }.firstOrNull { it.isNotEmpty() }
            val name = named ?: "电脑 ${pid.take(6)}"
            val now = nowEpoch()
            val share = opened.share?.let { PeerShare(it.sid, now + minOf(it.ttl, PeerShare.ttlMax)) }
            val peer = Peer(pid, opened.fp, name, now, invite.server, invite.team, share)
            store.setSecret(pKey(pid), p)
            // 同一台服务器上的同一台机器以前配过的换掉（服务器上也是换掉）；别的服务器上的照旧。共享的只换掉同一个会话的那一个：和配对、别的会话不相干
            var old = emptyList<Peer>()
            change { all ->
                old = all.filter {
                    (it.fp == peer.fp && it.server.url == peer.server.url && it.share?.sid == share?.sid) || it.pid == pid
                }
                all.filter { x -> old.none { it.pid == x.pid } } + peer
            }
            for (o in old) {
                if (o.pid == pid) continue
                try {
                    store.setSecret(pKey(o.pid), null)
                } catch (e: Exception) {
                    // 删不掉也不拦着
                }
            }
            return peer
        } catch (e: Exception) {
            // 服务器已经记下了、这边却没存成：把那条配对删掉，不留一条这台设备用不了的；没配成：告诉服务器这次作废。
            // 被取消的（线程中断了）也要发：先清掉中断（Android 的 HTTP 看见中断就不收发了），发完再还原
            val interrupted = Thread.interrupted()
            try {
                val c = committed
                if (c != null) {
                    bestEffort { store.setSecret(pKey(c), null) }
                    bestEffort { req.post("pair_drop", mapOf("pid" to c)) }
                } else {
                    bestEffort { req.post("pair_close", mapOf("rid" to k.rid)) }
                }
            } finally {
                if (interrupted) Thread.currentThread().interrupt()
            }
            throw e
        }
    }

    /**
     * Swift 的 await 在任务取消时抛 CancellationError、不再往下走；这里联网是阻塞的，取消是线程的中断（App 用 runInterruptible 跑 pair）。
     * 每次联网回来看一眼：取消了就不存配对，照没配成的收尾
     */
    private fun stopIfInterrupted() {
        if (Thread.interrupted()) throw InterruptedException("配对取消了")
    }

    /**
     * 取消配对：服务器上的记录删掉（删不成也不拦着，回 false），这台设备上的密钥、配对表里的那一项删掉。共享来的会话「不再显示」也是它
     */
    fun unpair(peer: Peer): Boolean {
        var told = true
        try {
            requester(peer.server).post("pair_drop", mapOf("pid" to peer.pid))
        } catch (e: Exception) {
            told = false
        }
        forget(setOf(peer.pid))
        bestEffort { forgetNet(peer.server) }
        return told
    }

    // ---- 会话

    /**
     * 配对过的机器和它们上面可以接入的会话（照配对表的先后），再是共享来的会话（peer.share 不是 null 的，各只有那一个会话）。每台服务器问一次
     * （几台一起问）。共享来的到点了、服务器说没有了（对方停了、会话结束了）的从配对表里去掉，不在回的里面
     */
    fun list(): List<PeerListing> {
        val now = nowEpoch()
        forget(book().filter { it.share != null && it.share.until <= now }.mapTo(HashSet()) { it.pid })
        val all = peers() + shares()
        val byServer = LinkedHashMap<ServerRef, MutableList<Peer>>()
        for (p in all) byServer.getOrPut(p.server) { ArrayList() }.add(p)
        val jobs = byServer.map { (server, ps) -> kitIO.submit(Callable { list(server, ps) }) }
        val out = HashMap<String, PeerListing>()
        for (j in jobs) for (r in j.get()) out[r.peer.pid] = r
        val over = out.values.filter { it.gone && it.peer.share != null }.mapTo(HashSet()) { it.peer.pid }
        forget(over)
        for (s in all.filter { it.pid in over }.mapTo(LinkedHashSet()) { it.server }) bestEffort { forgetNet(s) }
        return all.mapNotNull { p -> if (p.pid in over) null else out[p.pid] }
    }

    private fun list(server: ServerRef, ps: List<Peer>): List<PeerListing> {
        // 手里有的账号的状态是哪一份（可以是空的：带了 have 的，3.7.5 起的服务器才回 status）
        val have = LinkedHashMap<String, Any?>()
        synchronized(lock) { for (p in ps) statuses[p.pid]?.let { if (!have.containsKey(p.pid)) have[p.pid] = it.first } }
        val ask = LinkedHashMap<String, Any?>()
        ask["pids"] = ps.map { it.pid }
        ask["have"] = have
        // 有共享来的才说：认得共享的服务器（级别 6 起）回的里面也有这一项
        if (ps.any { it.share != null }) ask["shares"] = true
        val j: Map<String, Any?>
        try {
            j = requester(server).post("relay_list", ask)
        } catch (e: Exception) {
            val f = e as? RemoteFailure ?: RemoteFailure("error")
            // 没问到：账号的状态照手里那一份（界面上写着是多久以前的）。这台手机在那台服务器上只有共享来的、都没有了的话，服务器连它也不认了
            val unknown = f.code == "unknown_device" && f.status == 403
            return ps.map { p ->
                PeerListing(p, unknown && p.share != null, emptyList(), f, synchronized(lock) { statuses[p.pid]?.second })
            }
        }
        val shared = jsonBool(j["shares"]) == true
        val known = jsonObject(j["peers"]) ?: emptyMap()
        val rows = jsonObject(j["sessions"]) ?: emptyMap()
        val served = jsonObject(j["status"]) != null
        val status = jsonObject(j["status"]) ?: emptyMap()
        val now = nowEpoch()
        val listed = ps.map { peer ->
            if (peer.share != null) return@map sharedRow(peer, peer.share, jsonObject(known[peer.pid]), rows[peer.pid], shared)
            val gone = !known.containsKey(peer.pid)
            val p = store.secret(pKey(peer.pid))
                ?: return@map PeerListing(peer, gone, emptyList(), RemoteFailure("no_key"), statusServed = served)
            val keys = dirKeys(p)
            val lkeys = launchKeys(p)
            val sessions = ArrayList<RemoteSession>()
            var launcher: HostLauncher? = null
            for (x in jsonArray(rows[peer.pid]) ?: emptyList()) {
                val r = jsonObject(x) ?: continue
                val sid = r["sid"] as? String ?: continue
                if (sid.length != 32 || unhex(sid) == null) continue
                val online = r["online"] == true
                val busy = r["busy"] == true
                val info = dirOpen(keys, peer.pid, sid, r["blob"])
                if (info != null) {
                    sessions.add(RemoteSession(sid, info, online, (jsonInt(r["viewers"]) ?: 0L).toInt(), busy))
                } else if (launcher == null) {
                    // 那台机器的启动器：在服务器上它也是一个“会话”，说明是另一把密钥封的（有几个时认头一个）
                    launchOpen(lkeys, peer.pid, sid, r["blob"])?.let { launcher = HostLauncher(sid, it, online, busy) }
                }
                // 都解不开的：不是这个配对的密钥封的（服务器、别人塞进来的），不显示
            }
            // 先起的在前（和 cca 的 remote list 一样：Mac App 照它排；拖动排过的另外照 SessionOrder）
            sessions.sortBy { it.info.since }
            val lan = LinkedHashMap<String, List<String>>()
            for (s in sessions) lan.putIfAbsent(s.sid, s.info.lan)
            launcher?.let { lan.putIfAbsent(it.sid, emptyList()) } // 启动器的说明里没有地址：记下列到了它（learn）
            synchronized(lock) { lans[peer.pid] = lan }
            val st = if (gone) null else statusOf(peer.pid, p, status[peer.pid], now)
            PeerListing(peer, gone, sessions, null, st, served, launcher)
        }
        // 这台服务器的入口：照各台电脑放上来的 Team 状态里配置最新的那一份（一样新的照配对表的先后）；都没说的（旧版的 cca）留着手里的
        var newest: HostTeam? = null
        for (t in listed.mapNotNull { it.status?.team }) {
            if (t.entries != null && t.seq > (newest?.seq ?: -1L)) newest = t
        }
        newest?.entries?.let { setEntries(server, Routes.entryURLs(it, server.url)) }
        return listed
    }

    /**
     * relay_list 回的一个共享来的会话：peers 里的那一行有 share（还剩多少秒），会话只认链接里说的那一个，说明里别的都不要（SessionInfo.watched：
     * 总是只看）。服务器认得共享（served）又不在回的里面的是没有了；旧版的服务器（退回去了）说不准，当没问到
     */
    private fun sharedRow(peer: Peer, share: PeerShare, known: Map<String, Any?>?, rows: Any?, served: Boolean): PeerListing {
        val p = store.secret(pKey(peer.pid)) ?: return PeerListing(peer, known == null && served, emptyList(), RemoteFailure("no_key"))
        val row = jsonObject(known?.get("share"))
            ?: return PeerListing(peer, served, emptyList(), if (served) null else RemoteFailure("old_server"))
        val keys = dirKeys(p)
        var one: RemoteSession? = null
        for (x in jsonArray(rows) ?: emptyList()) {
            if (one != null) break
            val r = jsonObject(x) ?: continue
            if (r["sid"] as? String != share.sid) continue
            val info = dirOpen(keys, peer.pid, share.sid, r["blob"]) ?: continue
            one = RemoteSession(share.sid, info.watched, r["online"] == true, (jsonInt(r["viewers"]) ?: 0L).toInt(), r["busy"] == true)
        }
        synchronized(lock) { lans[peer.pid] = mapOf(share.sid to emptyList()) } // 共享的不走局域网直连
        // 到点的时候以服务器说的为准：这台手机的钟改过、差得多了才换（每次都差一点，不为它写文件）
        var now = peer
        val left = finiteNumber(row["left"])
        if (left != null && left >= 0) {
            val until = nowEpoch() + minOf(left, PeerShare.ttlMax)
            if (Math.abs(until - share.until) > 60) {
                val moved = peer.copy(share = PeerShare(share.sid, until))
                now = moved
                bestEffort { change { all -> all.map { if (it == peer) moved else it } } }
            }
        }
        return PeerListing(now, false, listOfNotNull(one), null)
    }

    /**
     * relay_list 回的一个配对的状态（{"blob", "age"}，和手里那一份一样的是 {"same": true, "age"}）：解开、记下；没有的（还没放过、
     * 服务器重启过、对方取消了配对）、解不开的把手里那一份也忘掉
     */
    private fun statusOf(pid: String, p: ByteArray, row: Any?, now: Double): HostStatus? {
        val r = jsonObject(row)
        val age = r?.let { finiteNumber(it["age"]) } ?: 0.0
        if (r != null && jsonBool(r["same"]) == true) {
            return synchronized(lock) {
                val s = statuses[pid] ?: return@synchronized null
                val st = s.second.at(maxOf(age, 0.0), now)
                statuses[pid] = s.first to st
                st
            }
        }
        val blob = jsonObject(r?.get("blob"))
        val n = blob?.get("n") as? String
        val s = if (blob != null && n != null) statusOpen(statusKeys(p), pid, blob, age, now) else null
        synchronized(lock) {
            if (s == null || n == null) statuses.remove(pid) else statuses[pid] = n to s
        }
        return s
    }

    /** 接入一个会话（一次连接；断了要不要重新接上由调用方定，见 Attachment）。first：握手以后的头一帧，进启动器时是 LAUNCH（launch） */
    fun link(
        peer: Peer,
        sid: String,
        cols: Int,
        rows: Int,
        readOnly: Boolean,
        queue: SerialQueue,
        events: Link.Events,
        first: ByteArray? = null,
    ): Link {
        if (!Frame.validSize(cols, rows)) throw RemoteFailure("error")
        val p = store.secret(pKey(peer.pid)) ?: throw RemoteFailure("error")
        // 别人只共享了一个会话给这台手机看：别的会话接不了，只看（宿主那头也只替它转只看的那几样）
        if (peer.share != null && peer.share.sid != sid) throw RemoteFailure("no_session")
        val watch = readOnly || peer.share != null
        val req = requester(peer.server)
        learn(peer, sid)
        direct(peer, sid, p, req.identity.fp, cols, rows, watch, first, queue, events)?.let { return it }
        val t: Map<String, Any?>
        try {
            t = req.post("relay_attach", mapOf("sid" to sid, "pid" to peer.pid))
        } catch (e: RemoteFailure) {
            // 共享没有了和会话没有了，服务器回的一样：再列一次分得出来（会话那头正在重连的，共享还在）
            if (peer.share != null && (e.code == "no_session" || e.code == "unknown_device") && ended(peer)) throw RemoteFailure("unshared")
            throw e
        }
        val tid = (t["tid"] as? String)?.takeIf { it.length == 32 && unhex(it) != null } ?: throw RemoteFailure("error")
        val tkey = (t["tkey"] as? String)?.let { unb64(it) }?.takeIf { it.size == 32 } ?: throw RemoteFailure("error")
        val port = jsonInt(t["port"])?.takeIf { it in 1..65535 } ?: throw RemoteFailure("error")
        val channel = Channel.create(p, peer.pid, sid, peer.fp, req.identity.fp) ?: throw RemoteFailure("error")
        // 服务器有入口时照记着的先后一个个试（Link），试完记一笔
        val server = peer.server
        val link = Link(
            targets(server, port.toInt()), Link.Route.Relay(tid, tkey), channel, cols, rows, watch, first, queue, events,
            routed = { good, failed -> routeSettle(server, RouteLane.Relay, good, failed) },
        )
        link.start()
        return link
    }

    /** 别人共享来的会话：是不是没有了（对方停了、到点了、会话结束了）。没有了就从配对表里去掉；没问到的不算 */
    private fun ended(peer: Peer): Boolean {
        if (list(peer.server, listOf(peer)).firstOrNull()?.gone != true) return false
        forget(setOf(peer.pid))
        bestEffort { forgetNet(peer.server) }
        return true
    }

    /**
     * 还没列到的会话（刚远程启动的、上次列会话以后才起的）、启动器：先只列这一台电脑，记下会话的说明里宿主在局域网里的地址再接
     * （命令行的 cca remote launch 也是等列到了新会话才接）。列到了、里面没有它：服务器上还没有它，和 relay_attach 一样说 no_session
     * （刚远程启动的会话 Attachment 隔一会儿再问：问的次数和以前一样，一次一个请求）。没问到服务器、对方取消了配对的照旧往下接，
     * 由 relay_attach 说
     */
    private fun learn(peer: Peer, sid: String) {
        if (synchronized(lock) { lans[peer.pid]?.containsKey(sid) == true }) return
        val got = list(peer.server, listOf(peer)).firstOrNull() ?: return
        if (got.failure != null || got.gone) return
        // 照这一次列到的说（同时在列的那一次可能先问的、后回来，盖掉 lans）
        if (got.sessions.none { it.sid == sid } && got.launcher?.sid != sid) throw RemoteFailure("no_session")
    }

    /**
     * 局域网直连（Lan.kt）：列会话时记下的说明里有宿主在局域网里的地址、这台手机和它在同一个网段里时先直接连，握完手回 Link；
     * 没成回 null（照旧经服务器），这台电脑 Lan.skipAfterMiss 里不再试。启动器的说明里没有地址：远程启动、远程管理总是经服务器。
     * 这台手机不让 App 连局域网（lanAllowed）的不试，告诉 App 一声（lanWanted）
     */
    private fun direct(
        peer: Peer,
        sid: String,
        p: ByteArray,
        me: String,
        cols: Int,
        rows: Int,
        readOnly: Boolean,
        first: ByteArray?,
        queue: SerialQueue,
        events: Link.Events,
    ): Link? {
        val now = monotonic()
        val addrs = synchronized(lock) {
            val missed = lanMissed[peer.pid]
            if (missed != null && now - missed < Lan.skipAfterMiss) emptyList() else lans[peer.pid]?.get(sid).orEmpty()
        }
        if (addrs.isEmpty()) return null
        val near = Lan.candidates(addrs, Lan.ifaces())
        if (near.isEmpty()) return null
        if (!lanAllowed()) {
            lanWanted()
            return null
        }
        for ((host, port) in near) {
            val channel = Channel.create(p, peer.pid, sid, peer.fp, me) ?: return null
            Lan.dial(host, port, channel, cols, rows, readOnly, first, queue, events)?.let { return it }
        }
        synchronized(lock) { lanMissed[peer.pid] = monotonic() }
        return null
    }

    /**
     * 请那台机器上的启动器照模板起一个新的会话（Launch.kt）：进启动器（票据、开场白、握手都和接入会话一样），头一帧说要起哪个
     * （LAUNCH），等它回话（LAUNCHED），从要票据算起最多 20 秒。cols、rows：新会话的大小（LaunchAsk 的范围）；line：开场白（模板
     * 能带的才给）；account：挑的账号（LaunchAccount.id；那台电脑上的 cca 是旧版时不给）；dir：选的项目（要选的模板才给：LaunchTemplate.pick，
     * projects 列出来的一个）；review：这个会话打开并行评审（LauncherInfo.reviewerFor 说得出由谁评审的才给）。起来了回新会话的编号：接着用 Attachment（fresh）接入它
     */
    fun launch(
        peer: Peer,
        launcher: String,
        template: LaunchTemplate,
        cols: Int,
        rows: Int,
        line: String? = null,
        account: String? = null,
        dir: String? = null,
        review: Boolean = false,
        grant: String? = null,
    ): LaunchResult {
        val ask = LaunchAsk.frame(template.id, template.digest, cols, rows, line, account, dir, review, grant)
            ?: return LaunchResult.Failed(RemoteFailure("bad_ask"))
        return awaitLaunch { events ->
            link(peer, launcher, cols, rows, readOnly = false, queue = SerialQueue("cca.remote.launch"), events = events, first = ask)
        }
    }

    /**
     * 问那台机器起会话时能选哪些项目（Projects.kt，没写文件夹的模板用）：和 launch 一样进启动器（票据、开场白、握手），头一帧是问的那一句，等它回话
     * （LAUNCHED），从要票据算起最多 20 秒。只问，不起会话
     */
    fun projects(peer: Peer, launcher: String): ProjectsResult =
        awaitReply(LaunchWait.timeout, ProjectsResult::parse, { ProjectsResult.Failed(it) }) { events ->
            link(peer, launcher, 80, 24, readOnly = false, queue = SerialQueue("cca.remote.projects"), events = events, first = LaunchAsk.projects)
        }

    /**
     * 请那台机器上的启动器接着以前的一个会话再起一次（LauncherInfo.canResume；同 launch，说的是会话）：session 是它的编号（HostResume.id），文件夹、
     * 参数是那台机器照记录定的；account：换成哪个账号（AccountStatus.id；null：用它原来的）
     */
    fun resume(
        peer: Peer,
        launcher: String,
        session: String,
        cols: Int,
        rows: Int,
        account: String? = null,
        review: Boolean = false,
        grant: String? = null,
    ): LaunchResult {
        val ask = LaunchAsk.resumeFrame(session, cols, rows, account, review, grant) ?: return LaunchResult.Failed(RemoteFailure("bad_ask"))
        return awaitLaunch { events ->
            link(peer, launcher, cols, rows, readOnly = false, queue = SerialQueue("cca.remote.launch"), events = events, first = ask)
        }
    }

    /**
     * 请那台机器做一样（远程管理，Manage.kt）：进它的启动器（launcher：启动器的编号；票据、开场白、握手都和接入会话一样），
     * 头一帧说做哪一样（MANAGE），等它回话（MANAGED），从要票据算起最多 30 秒（那台机器等命令最多 15 秒，再久先回 pending；
     * 代理中转的测速、测延迟是 90 秒：ManageWait）
     */
    fun manage(peer: Peer, launcher: String, op: ManageOp): ManageResult {
        val ask = op.frame ?: return ManageResult.Failed(RemoteFailure("bad_ask"))
        return awaitReply(ManageWait.timeout(op), ManageResult::parse, { ManageResult.Failed(it) }) { events ->
            link(peer, launcher, 80, 24, readOnly = false, queue = SerialQueue("cca.remote.manage"), events = events, first = ask)
        }
    }

    /**
     * 多账号协作的看板、判别器的偏好表（op 是 SwarmBoard、SwarmRoute，Board.kt）：和 manage 一样进启动器（票据、开场白、握手），头一帧是
     * MANAGE，等它回话（MANAGED：看板、一条的全文、偏好表），从要票据算起最多 30 秒。启动器自己答、不起 cca
     */
    fun swarm(peer: Peer, launcher: String, op: ManageOp): SwarmReply {
        if (op !is ManageOp.SwarmBoard && op !is ManageOp.SwarmRoute) return SwarmReply.Failed(RemoteFailure("bad_ask"))
        val ask = op.frame ?: return SwarmReply.Failed(RemoteFailure("bad_ask"))
        return awaitReply(ManageWait.timeout(op), SwarmReply::parse, { SwarmReply.Failed(it) }) { events ->
            link(peer, launcher, 80, 24, readOnly = false, queue = SerialQueue("cca.remote.swarm"), events = events, first = ask)
        }
    }

    /**
     * 把那台机器上的一个会话共享出去、看它共享给了谁、停止一个共享（op 是 ShareList、Share、ShareLink、Unshare，Share.kt）：和 manage 一样进启动器
     * （票据、开场白、握手），头一帧是 MANAGE，等它回话（MANAGED）。看的那一样启动器自己答，别的运行 cca 的同一条命令；从要票据算起最多等多久见
     * ManageWait
     */
    fun sharing(peer: Peer, launcher: String, op: ManageOp): ShareReply {
        when (op) {
            is ManageOp.ShareList, is ManageOp.Share, is ManageOp.ShareLink, is ManageOp.Unshare -> {}
            else -> return ShareReply.Failed(RemoteFailure("bad_ask"))
        }
        val ask = op.frame ?: return ShareReply.Failed(RemoteFailure("bad_ask"))
        return awaitReply(ManageWait.timeout(op), ShareReply::parse, { ShareReply.Failed(it) }) { events ->
            link(peer, launcher, 80, 24, readOnly = false, queue = SerialQueue("cca.remote.share"), events = events, first = ask)
        }
    }

    /**
     * 那台机器上的定时任务：看有哪些、加、改、现在就跑……（Schedule.kt）：和 manage 一样进启动器（票据、开场白、握手），头一帧是 MANAGE，等它回话
     * （MANAGED）。看的启动器自己答，别的运行 cca schedule；从要票据算起最多等多久见 ManageWait
     */
    fun schedule(peer: Peer, launcher: String, ask: ScheduleAsk): ScheduleReply {
        val op = ManageOp.Schedule(ask)
        val first = op.frame ?: return ScheduleReply.Failed(RemoteFailure("bad_ask"))
        return awaitReply(ManageWait.timeout(op), ScheduleReply::parse, { ScheduleReply.Failed(it) }) { events ->
            link(peer, launcher, 80, 24, readOnly = false, queue = SerialQueue("cca.remote.schedule"), events = events, first = first)
        }
    }

    /**
     * 给一个会话起别名（alias：空的是去掉；宿主清理：空白并成一个、去掉控制字符、最多 SessionInfo.aliasMax 个字）：进这个会话（票据、开场白、
     * 握手都和接入一样），头一帧就是 RENAME（不发 HELLO：不算接进了会话、不改它的大小），等宿主回 RENAMED，从要票据算起最多 25 秒。
     * 只给说明里说了改得了的会话（SessionInfo.canRename：能操作的配对、cca 3.9.5 起的宿主；别的宿主不回，等到时限）。别名记在那台电脑的
     * 宿主里：电脑上的列表、Mac App、别的手机都照它显示，这台手机下次刷新会话的列表时看到
     */
    fun rename(peer: Peer, sid: String, alias: String): RenameResult {
        val b = utf8(alias)
        if (b.size > 4096) return RenameResult.Failed(RemoteFailure("bad_ask"))
        return awaitReply(RenameResult.timeout, RenameResult::parse, { RenameResult.Failed(it) }) { events ->
            link(peer, sid, 80, 24, readOnly = false, queue = SerialQueue("cca.remote.rename"), events = events, first = Frame.make(Frame.rename, b))
        }
    }

    companion object {
        const val peerName = 48
    }
}

/** push_set 的结果（RemoteClient.pushSet） */
sealed class PushSetResult {
    /**
     * 登记上了。filtered：服务器认了 sids、只推那几个会话；没带 sids 时总是 false，旧的服务器不认 sids（照旧都推）时也是 false。
     * usage：服务器认了 usage（推得了额度的通知）；没带 usage 时总是 false，旧的服务器（3.7.5 以前的）也是 false
     */
    data class Ok(val filtered: Boolean, val usage: Boolean) : PushSetResult()

    data class Failed(val failure: RemoteFailure) : PushSetResult()
}

/** 尽力而为（Swift 的 try?）：出了错也不拦着 */
private inline fun bestEffort(f: () -> Unit) {
    try {
        f()
    } catch (e: Exception) {
        // 尽力而为
    }
}
