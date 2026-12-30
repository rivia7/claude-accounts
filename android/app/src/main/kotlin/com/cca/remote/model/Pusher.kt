package com.cca.remote.model

import com.cca.remote.kit.Json
import com.cca.remote.kit.ListenedNote
import com.cca.remote.kit.Listener
import com.cca.remote.kit.NoteKey
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PushSetResult
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.jsonNumber
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.monotonic
import com.cca.remote.kit.nowEpoch
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.pow

/** 直推要的那一头（LiveBackend 里的 RemoteClient；单元测试换成假的）：都是阻塞的，在 Dispatchers.IO 上调 */
interface PushLink {
    /** 配对的电脑所在的服务器，每台一次 */
    fun servers(): List<ServerRef>

    /** 每个配对的通知密钥（解收到的通知） */
    fun noteKeys(): List<NoteKey>

    /** 在这台服务器上登记直推（RemoteClient.pushDirect：sids、usage 一样） */
    fun register(server: ServerRef, sids: List<String>?, usage: Boolean?): PushSetResult

    /** 拿掉这台服务器上的登记（通知被关掉了：服务器就不再放进信箱） */
    fun unregister(server: ServerRef): PushSetResult

    /** 换收通知的票据、备好连接（start 才连）。事件在别的线程上来。没换到抛 RemoteFailure（no_direct：服务器上没有这台手机的直推登记） */
    fun listen(server: ServerRef, events: Listener.Events): NoteStream
}

/** 收通知的一条连接（kit 的 Listener；单元测试换成假的） */
interface NoteStream {
    /** 最后一次听到服务器（秒，monotonic：睡着的时间也算） */
    val heard: Double

    /** 隔多久说一声（秒，服务器给的） */
    val ping: Double

    fun start()

    fun ack(ids: List<String>)

    /** 马上说一声 PING，没回音就算断了 */
    fun nudge()

    fun close()
}

/** 这台手机上和推送有关的（App 里是 AndroidPush：通知的权限、省电优化、前台服务、唤醒锁；单元测试换成假的） */
interface PushSystem {
    /** 能不能发通知：true 能；false 不能（系统设置里关了、拒绝过了）；null 还没问过（Android 13 起要问一次） */
    fun allowed(): Boolean?

    /** 省电优化管着这个 App：手机待机久了，系统可能断开它的连接 */
    fun batteryLimited(): Boolean

    /** 开前台服务（开着的不再开；在后台开不了的不开：下次 App 到前台再开） */
    fun startService()

    fun stopService()

    /** 让手机至少这么久（毫秒）不睡：收到一条通知时弹出来、回执发出去；闹钟叫醒时等回音、重连。回的那个提前放开 */
    fun hold(ms: Long): () -> Unit
}

/** 设置里「通知」那一节看的 */
data class PushState(
    /** 能不能发通知（PushSystem.allowed）：还没看过时是 null，和「还没问过」一样说 */
    val allowed: Boolean? = null,
    /** 「已关闭的会话也推送」 */
    val closedToo: Boolean = true,
    /** 「额度、SafeGuard 通知」 */
    val usageNotes: Boolean = true,
    /** 还不能直推的服务器（主机名；级别 4 以前的）：经它配对的电脑只在 App 开着、接着会话时才收得到通知 */
    val unsupported: List<String> = emptyList(),
    /** 不认只推哪几个会话的服务器（旧版）：「已关闭的会话也推送」关着时，经它配对的电脑关掉的会话照样推 */
    val unfiltered: List<String> = emptyList(),
    /** 推不了额度的通知的服务器（旧版） */
    val usageless: List<String> = emptyList(),
    /** 连着收通知的服务器（主机名）、正在连（断了等着重连）的 */
    val connected: List<String> = emptyList(),
    val connecting: List<String> = emptyList(),
    /** 省电优化管着这个 App */
    val batteryLimited: Boolean = false,
)

/**
 * 直推（Android 才有，iPhone 的 Pusher 经 Apple 的推送服务）：锁着屏、App 没开着时也收得到会话里的通知（做完了、在等你）和额度的、触发 SafeGuard 的通知。
 * 在配对的电脑所在的每台 Team 服务器上登记直推（push_set 的 env 是 direct），再一台一条连接收（kit 的 Listener，push.md「直推」）：
 * 宿主把通知封给这个配对，服务器放进这台手机的信箱、交给连着的这一条；这里解开（通知密钥）、弹出来（Notifier），回执。
 * 登记的规矩照 iPhone：通知被关掉了（系统设置里）时把登记拿掉；「已关闭的会话也推送」关着时只推 App 里开着的终端（sids）；
 * 「额度、SafeGuard 通知」（usage）；记着每台服务器上登记的（Memo），一样的不再发，一周再登记一次；旧的服务器（还不能直推的、不认 sids、
 * 推不了额度的）在设置里说，一天以后再看它更新了没有。
 * 连着：前台服务（PushService）让进程在后台一直活着；断了越等越久地重连（最多 5 分钟），手机睡着时协程的定时器不走，前台服务的闹钟
 * （tick）叫醒手机：连着的说一声 PING，到点的重连。服务器说这台手机已经不是直推的了（票据不对、no_direct）：重新登记再连。都在主线程上调
 */
class Pusher(
    private val prefs: Prefs,
    private val link: PushLink,
    private val system: PushSystem,
    private val notifier: Notifier,
    main: CoroutineDispatcher = Dispatchers.Main.immediate,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    /** 现在（秒，1970 年起）：记着的登记是什么时候的 */
    private val clock: () -> Double = { nowEpoch() },
    /** 现在（秒，monotonic：睡着的时间也算）、等一会儿：重连、闹钟叫醒以后醒着的这一会儿（单元测试换成拨着走的钟） */
    private val mono: () -> Double = { monotonic() },
    private val sleep: suspend (Long) -> Unit = { delay(it) },
) {
    private val scope = CoroutineScope(SupervisorJob() + main)
    private val mutable = MutableStateFlow(PushState(closedToo = prefs.get(CLOSED_TOO) != "0", usageNotes = prefs.get(USAGE) != "0"))
    val state: StateFlow<PushState> = mutable.asStateFlow()

    /** 配对编号 → 服务器（url）：变了的服务器上登记的不算数了（peersChanged）；还没看过是 null */
    private var paired: Map<String, String>? = null

    /** App 里开着的终端：服务器（url）→ 会话编号（「已关闭的会话也推送」关着时只推它们） */
    private var open: Map<String, List<String>> = emptyMap()

    private var keys: List<NoteKey> = emptyList()

    /** 连着收通知的（服务器的 url → 那一条） */
    private val conns = LinkedHashMap<String, Conn>()
    private var syncing = false
    private var again = false

    /** 上次对完登记（monotonic）：闹钟叫醒时隔久了顺手再对一次 */
    private var syncedAt = Double.NEGATIVE_INFINITY

    /** 调试版的 TestDriver：登记、连接的每一步说一句（push 主机 ok…、listen 主机 open 几条…） */
    var spy: ((String) -> Unit)? = null

    fun setClosedToo(on: Boolean) {
        prefs.set(CLOSED_TOO, if (on) "1" else "0")
        mutable.update { it.copy(closedToo = on) }
        sync()
    }

    fun setUsageNotes(on: Boolean) {
        prefs.set(USAGE, if (on) "1" else "0")
        mutable.update { it.copy(usageNotes = on) }
        sync()
    }

    /** 上次知道的是连着收通知：开机、App 更新以后接着开前台服务（PushReceiver）；前台服务照它决定留不留 */
    fun wasListening(): Boolean = prefs.get(LISTENING) == "1"

    /** 前台服务的闹钟隔多久（秒）：连着的服务器里说得最短的那个 */
    fun pingSecs(): Double = conns.values.minOfOrNull { it.ping } ?: Listener.PING_DEFAULT.toDouble()

    /**
     * 跟着 App 的状态（CcaApp 交 AppModel.state，调一次）：配对变了、开着的终端变了（演示模式里的不算：那是演示的电脑；推送照真的配对
     * 一直收）。头一次看到配对表时对一遍登记
     */
    fun follow(states: Flow<AppState>) {
        scope.launch {
            states
                .map { s -> if (s.demo) null else s.peers to openOf(s) }
                .distinctUntilChanged()
                .collect { v ->
                    if (v == null) return@collect
                    peersChanged(v.first)
                    openChanged(v.second)
                }
        }
    }

    /** 配好了一台、取消了一个配对：这几台服务器上以前登记的不算数了（配对是新的；最后一个配对取消时服务器连登记一起删掉） */
    fun peersChanged(peers: List<Peer>) {
        val now = peers.associate { it.pid to it.server.url }
        val before = paired
        paired = now
        if (before == now) return
        if (before != null) {
            for (pid in before.keys + now.keys) {
                if (before[pid] == now[pid]) continue
                before[pid]?.let { forget(it) }
                now[pid]?.let { forget(it) }
            }
        }
        sync()
    }

    /** App 里开着的终端变了（开了、断开一个）：只推开着的会话时，登记跟着改 */
    fun openChanged(now: Map<String, List<String>>) {
        if (now == open) return
        open = now
        if (!state.value.closedToo) sync()
    }

    /** 每台服务器上登记的和该登记的对一对，不一样的才发；该连着的连上，不该的断开（App 到前台、配对变了、开关改了、开着的终端变了） */
    fun sync() {
        if (syncing) {
            again = true
            return
        }
        syncing = true
        scope.launch {
            try {
                syncNow()
            } finally {
                syncing = false
                if (again) {
                    again = false
                    sync()
                }
            }
        }
    }

    /**
     * 前台服务的闹钟叫醒了手机（PushReceiver；手机睡着时 Listener 自己的定时器不走）：连着的说一声 PING，到点该重连的重连；
     * 都听到了回音、连上了或者没成（最多 TICK_HOLD 秒）调 done（放开唤醒锁）。隔久了顺手对一遍登记
     */
    fun tick(done: () -> Unit) {
        val start = mono()
        if (conns.isEmpty() || start - syncedAt > RESYNC) sync()
        for (c in conns.values.toList()) {
            if (c.open) c.stream?.nudge() else if (c.due(start)) c.runPending()
        }
        scope.launch {
            try {
                while (true) {
                    val now = mono()
                    if (now - start >= TICK_HOLD) break
                    for (c in conns.values.toList()) if (c.due(now)) c.runPending()
                    if (!syncing && conns.values.all { it.settled(start, start + TICK_HOLD) }) break
                    sleep(200)
                }
            } finally {
                done()
            }
        }
    }

    /** App 到了前台（MainActivity）：系统设置里的通知开关、省电优化可能改过，对一遍登记；断了等着重连的马上连 */
    fun foreground() {
        for (c in conns.values.toList()) if (!c.open) c.runPending()
        sync()
    }

    /** 网络回来了、换了（前台服务的网络回调）：连着的说一声（旧的连接在新的网络上多半不通了），等着重连的马上连 */
    fun networkBack() {
        if (conns.isEmpty()) return
        val release = system.hold(NET_HOLD_MS)
        for (c in conns.values.toList()) {
            if (c.open) c.stream?.nudge() else c.runPending()
        }
        scope.launch {
            sleep(NET_HOLD_MS)
            release()
        }
    }

    /** 正在对登记（调试版的 TestDriver 等它对完再 reset） */
    internal val busy: Boolean get() = syncing

    /** 调试版的 TestDriver：忘掉记着的登记、断开收通知的连接，重新登记、重新连（spy 说每一步） */
    internal fun reset() {
        for (c in conns.values) c.stop()
        conns.clear()
        scope.launch {
            blocking { link.servers() }?.forEach { forget(it.url) }
            sync()
        }
    }

    // ---- 登记

    /**
     * 记着的：一台服务器上登记的是什么（"direct"，要额度的通知时后面是 " usage"，只推开着的会话时再后面是 " only:会话编号,…"；拿掉了是空的）、
     * 什么时候登记的、它是不是说过还不能直推、是不是不认只推哪几个会话、是不是推不了额度的通知（iPhone 的 Memo，键的样子也一样）
     */
    private data class Memo(
        val reg: String,
        val at: Double,
        val unsupported: Boolean,
        val unfiltered: Boolean = false,
        val usageless: Boolean = false,
    )

    private fun memoKey(url: String) = MEMO + url

    private fun memo(s: ServerRef): Memo? {
        val j = prefs.get(memoKey(s.url))?.let { jsonObject(Json.parse(it)) } ?: return null
        return Memo(
            reg = j["reg"] as? String ?: return null,
            at = jsonNumber(j["at"]) ?: return null,
            unsupported = j["unsupported"] == true,
            unfiltered = j["unfiltered"] == true,
            usageless = j["usageless"] == true,
        )
    }

    private fun remember(s: ServerRef, m: Memo) {
        val j = linkedMapOf<String, Any?>("reg" to m.reg, "at" to m.at, "unsupported" to m.unsupported)
        if (m.unfiltered) j["unfiltered"] = true
        if (m.usageless) j["usageless"] = true
        prefs.set(memoKey(s.url), Json.encode(j))
    }

    private fun forget(url: String) {
        prefs.set(memoKey(url), null)
    }

    private suspend fun <T> blocking(f: () -> T): T? =
        withContext(io) {
            try {
                f()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // 配对表、密钥读不出来（文件坏了）：当作没有
                null
            }
        }

    private suspend fun syncNow() {
        val allowed = system.allowed()
        val can = allowed == true
        // 设置里那一行先照这个说（下面要连服务器，慢的时候不让它一直说上一次的）
        mutable.update { it.copy(allowed = allowed, batteryLimited = system.batteryLimited()) }
        val s0 = state.value
        // 额度的通知：登记时总说要不要（关着也说：服务器照它不推）
        val usage: Boolean? = if (can) s0.usageNotes else null
        val base = if (can) "direct" + (if (s0.usageNotes) " usage" else "") else ""
        val now = clock()
        val servers = blocking { link.servers() } ?: emptyList()
        blocking { link.noteKeys() }?.let { keys = it }
        val notYet = ArrayList<String>()
        val notOnly = ArrayList<String>()
        val notUsage = ArrayList<String>()
        val listen = ArrayList<ServerRef>()
        for (s in servers) {
            val m = memo(s)
            if (m != null && m.unsupported && now - m.at < DAY) {
                notYet += s.host
                continue
            }
            // 关掉的会话不推：只推开着的（这台服务器上一个都没开着是空的）
            val sids = if (can && !s0.closedToo) open[s.url].orEmpty() else null
            val want = base + (sids?.let { " only:" + it.joinToString(",") } ?: "")
            // 推不了额度的通知的服务器（旧版）：一天以后再登记一次，看它更新了没有
            val usageless = usage == true && m?.usageless == true
            // 不认 sids 的服务器（旧版，照旧都推）：开着的会话变了不用再登记，一天以后再看它更新了没有
            if (sids != null && m != null && m.unfiltered && m.reg == base && now - m.at < DAY) {
                notOnly += s.host
                if (usageless) notUsage += s.host
                listen += s
                continue
            }
            // 一样的过一周再登记一次（服务器那边可能丢了：换过服务器）
            if (m != null && !m.unsupported && m.reg == want && now - m.at < (if (usageless) DAY else WEEK)) {
                if (usageless) notUsage += s.host
                if (can && anything(sids, usage)) listen += s
                continue
            }
            if (m == null && want.isEmpty()) continue // 没登记过：没什么可拿掉的
            val r = blocking { if (can) link.register(s, sids, usage) else link.unregister(s) } ?: PushSetResult.Failed(RemoteFailure("error"))
            when (r) {
                is PushSetResult.Ok -> {
                    val noUsage = usage == true && !r.usage
                    spy?.invoke(
                        "push " + s.host + " ok" + (if (sids == null) "" else if (r.filtered) " only" else " all") +
                            (if (usage == true) (if (r.usage) " usage" else " no-usage") else ""),
                    )
                    if (sids == null || r.filtered) {
                        remember(s, Memo(want, now, false, usageless = noUsage))
                        if (can && anything(sids, usage)) listen += s
                    } else {
                        remember(s, Memo(base, now, false, unfiltered = true, usageless = noUsage))
                        notOnly += s.host
                        if (can) listen += s
                    }
                    if (noUsage) notUsage += s.host
                }
                is PushSetResult.Failed -> {
                    spy?.invoke("push " + s.host + " " + r.failure.code)
                    if (r.failure.code in OLD_SERVER) {
                        remember(s, Memo("", now, true))
                        notYet += s.host
                    } else if (can && m != null && m.reg.isNotEmpty() && !m.unsupported) {
                        // 没问到（没有网、服务器这会儿忙）：照上次登记的连着，下次再登记
                        listen += s
                    }
                }
            }
        }
        syncedAt = mono()
        mutable.update { it.copy(unsupported = notYet, unfiltered = notOnly, usageless = notUsage) }
        connectTo(listen)
    }

    /** 这样登记的有没有可推的：只推开着的会话、一个都没开着、也不要额度的通知时什么都不会来，不用连着 */
    private fun anything(sids: List<String>?, usage: Boolean?): Boolean = sids == null || sids.isNotEmpty() || usage == true

    // ---- 连着收

    /** 该连着的连上，不该的断开；有要连着的才开前台服务 */
    private fun connectTo(servers: List<ServerRef>) {
        val want = servers.associateBy { it.url }
        for (url in conns.keys.toList()) {
            if (want[url] != conns[url]?.server) conns.remove(url)?.stop()
        }
        for (s in servers) {
            val c = conns.getOrPut(s.url) { Conn(s) }
            c.blocked = false
            c.ensure()
        }
        val on = conns.isNotEmpty()
        if (on != wasListening()) prefs.set(LISTENING, if (on) "1" else null)
        if (on) system.startService() else system.stopService()
        publish()
    }

    private fun publish() {
        val all = conns.values
        mutable.update { s ->
            s.copy(connected = all.filter { it.open }.map { it.host }, connecting = all.filter { !it.open && !it.blocked }.map { it.host })
        }
    }

    /** 和一台服务器之间收通知的那一条（断了重连） */
    private inner class Conn(val server: ServerRef) {
        val host: String get() = server.host
        var stream: NoteStream? = null

        /** 这一次连接的编号：换了一条以后，前一条再来的事件不算数 */
        private var seq = 0
        var open = false
        private var connecting = false

        /** 服务器不认这台手机了（denied）：下次对登记以前不再连 */
        var blocked = false
        private var failures = 0

        /** 等着做的（重连，或者重新登记再连）和什么时候（monotonic）：协程的定时器在手机睡着时不走，闹钟（tick）到点补上 */
        private var pending: (() -> Unit)? = null
        private var retryAt = 0.0
        private var retry: Job? = null
        var ping = Listener.PING_DEFAULT.toDouble()

        fun ensure() {
            if (stream != null || connecting || blocked || pending != null) return
            connect()
        }

        fun due(now: Double): Boolean = pending != null && now >= retryAt

        /** 闹钟叫醒的这一会儿（start 起、到 until）里有着落了：听到了回音、断了等着下一次闹钟、不再连 */
        fun settled(start: Double, until: Double): Boolean =
            when {
                blocked -> true
                open -> (stream?.heard ?: 0.0) >= start
                connecting || stream != null -> false
                else -> pending == null || retryAt > until
            }

        fun runPending() {
            val f = pending ?: return
            pending = null
            retry?.cancel()
            retry = null
            f()
        }

        private fun connect() {
            connecting = true
            val me = ++seq
            val events = Listener.Events(
                open = { q -> scope.launch { if (me == seq) opened(q) } },
                note = { n ->
                    // 在连接的线程上先拿住唤醒锁：手机这时可能是被这一条叫醒的，处理完再睡
                    val release = system.hold(NOTE_HOLD_MS)
                    scope.launch {
                        try {
                            if (me == seq) noted(n)
                        } finally {
                            release()
                        }
                    }
                },
                close = { why -> scope.launch { if (me == seq) closed(why) } },
            )
            scope.launch {
                val st = try {
                    withContext(io) { link.listen(server, events) }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    if (me == seq) failed((e as? RemoteFailure)?.code ?: "error")
                    return@launch
                }
                if (me != seq) {
                    st.close()
                    return@launch
                }
                connecting = false
                stream = st
                ping = st.ping
                st.start()
                publish()
            }
            publish()
        }

        private fun opened(queued: Int) {
            open = true
            failures = 0
            spy?.invoke("listen " + host + " open " + queued)
            publish()
        }

        private suspend fun noted(n: ListenedNote) {
            var p = n.open(keys)
            if (p == null && keys.none { it.pid == n.pid }) {
                // 刚配的（通知密钥还没读进来）
                blocking { link.noteKeys() }?.let { keys = it }
                p = n.open(keys)
            }
            val shown = p != null && notifier.pushed(p)
            // 解不开的（这台手机上已经没有这个配对了、被改过）、弹过的也回执：留在服务器上没用
            stream?.ack(listOf(n.id))
            spy?.invoke("listen " + host + " note " + n.id + (if (p == null) " sealed" else if (shown) " shown" else " seen"))
        }

        /** 断了（自己关的到不了这里：stop 先换了编号，那一条再来的事件不算数） */
        private fun closed(why: String) {
            stream = null
            open = false
            connecting = false
            spy?.invoke("listen " + host + " closed " + why)
            // 票据不对：这台手机在服务器上已经不是直推的了（登记丢了、换了），重新登记再连
            if (why == "ticket") later { relist() } else later { connect() }
            publish()
        }

        private fun failed(code: String) {
            connecting = false
            spy?.invoke("listen " + host + " error " + code)
            when (code) {
                "no_direct" -> later { relist() }
                "denied" -> blocked = true
                else -> later { connect() }
            }
            publish()
        }

        /** 重新登记再连（服务器上没有这台手机的直推登记了） */
        private fun relist() {
            forget(server.url)
            sync()
        }

        /** 过一会儿再做（一次比一次等得久：1、2、4 秒……最多 RETRY_MAX 秒；连上了从头算） */
        private fun later(f: () -> Unit) {
            failures++
            val wait = minOf(RETRY_MAX, 2.0.pow(failures - 1))
            pending = f
            retryAt = mono() + wait
            retry?.cancel()
            retry = scope.launch {
                sleep((wait * 1000).toLong())
                runPending()
            }
        }

        /** 不连了（拿掉了登记、取消了配对、通知被关掉了）：说 BYE、断开 */
        fun stop() {
            seq++
            pending = null
            retry?.cancel()
            retry = null
            stream?.close()
            stream = null
            open = false
            connecting = false
        }
    }

    companion object {
        // 设置里的键（前三个和 iPhone 的 UserDefaults 一样；LISTENING 是 Android 才有的）
        const val CLOSED_TOO = "pushClosedToo"
        const val USAGE = "pushUsage"
        const val MEMO = "push "
        const val LISTENING = "pushListening"

        /** 说「还不能直推」的：旧的服务器不认 direct（no_push、bad；回了却没说 direct 的 kit 当作 no_direct） */
        val OLD_SERVER = setOf("no_push", "bad", "no_direct")

        const val DAY = 86_400.0
        const val WEEK = 7 * DAY

        /** 断了以后最多等多久再连（秒） */
        const val RETRY_MAX = 300.0

        /** 闹钟叫醒以后最多醒着等多久（秒）：PING 的回音（kit 的 PONG_WAIT 是 20 秒）、重连 */
        const val TICK_HOLD = 25.0

        /** 闹钟叫醒时隔了这么久（秒）没对过登记就再对一次 */
        const val RESYNC = 3_600.0

        /** 收到一条通知、网络换了以后醒着多久（毫秒） */
        const val NOTE_HOLD_MS = 10_000L
        const val NET_HOLD_MS = 10_000L

        /** 开着的终端（平板分栏里是那几格）：服务器（url）→ 会话编号（排好的：平板分栏里只换了位置的不算变了）。别人共享来的会话没有通知，不登记 */
        fun openOf(s: AppState): Map<String, List<String>> =
            s.terminals.filter { it.peer.share == null }.groupBy({ it.peer.server.url }, { it.session.sid }).mapValues { it.value.sorted() }
    }
}
