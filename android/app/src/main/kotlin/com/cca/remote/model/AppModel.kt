package com.cca.remote.model

import com.cca.remote.kit.Json
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionOrder
import com.cca.remote.kit.nowEpoch
import com.cca.remote.ui.Texts
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.withContext

/** 外观：跟随系统、浅色、深色（和 iPhone、Mac App 一样三种）。key 是存着的值（和 iPhone 的一样） */
enum class Appearance(val key: String, val title: String) {
    System("system", "跟随系统"),
    Light("light", "浅色"),
    Dark("dark", "深色"),
    ;

    companion object {
        fun of(key: String?): Appearance = entries.firstOrNull { it.key == key } ?: System
    }
}

/** 配对的那一页现在到哪了（iPhone 的 PairPhase） */
sealed interface PairPhase {
    /** 扫码或者粘贴 */
    data object Choosing : PairPhase

    /** 经链接打开的（系统相机扫的、点的链接）：先问一句 */
    data class Confirm(val invite: PairInvite) : PairPhase

    data class Working(val invite: PairInvite, val step: PairStep) : PairPhase

    data class Done(val peer: Peer) : PairPhase

    data class Failed(val invite: PairInvite?, val message: String) : PairPhase
}

/** 浮在底下的一句提示（iPhone 的 Toast）：几秒后自己消失 */
data class Toast(val id: Long, val text: String, val style: Style) {
    enum class Style { Info, Success, Warning }
}

/** 界面看到的一切：界面只读它、调 AppModel 的方法 */
data class AppState(
    val demo: Boolean = false,
    val peers: List<Peer> = emptyList(),
    /** 配对编号 → 这次查到的 */
    val listings: Map<String, PeerListing> = emptyMap(),
    val loading: Boolean = false,
    /** 下拉刷新的那一次还没查完 */
    val refreshing: Boolean = false,
    /** 上次查到的时间（秒） */
    val fetchedAt: Double? = null,
    /** 配对的那一页（null 是没开） */
    val pairing: PairPhase? = null,
    /** 「排序」：拖动右边的把手调整会话的先后 */
    val sorting: Boolean = false,
    /** 拖动排过的会话的先后（SessionOrder 的 ids） */
    val order: List<String> = emptyList(),
    val toast: Toast? = null,
    val appearance: Appearance = Appearance.System,
    /** 设置里正在改的名字（原样，可能是空的；用的时候空的换成默认的） */
    val deviceName: String = "",
) {
    fun listing(p: Peer): PeerListing? = listings[p.pid]

    /** 一台电脑的会话，照拖动排过的先后（排过的在前，新起的照列表原来的先后接在后面） */
    fun sessions(l: PeerListing): List<RemoteSession> = SessionOrder(order).sorted(l.sessions) { it.sid }

    /** 有一台电脑上不止一个会话时才排得了 */
    val sortable: Boolean get() = peers.any { (listings[it.pid]?.sessions?.size ?: 0) > 1 }

    /** 那台电脑上的一个会话这次花了多少（美分）：照它放上来的账号的状态；没记下、没放上来的是 null */
    fun sessionCents(s: RemoteSession, p: Peer): Long? = listings[p.pid]?.status?.accounts?.firstNotNullOfOrNull { it.sessionCents[s.sid] }
}

/** 记在 App 自己的设置里的（SharedPreferences；演示模式不写） */
interface Prefs {
    fun get(key: String): String?

    fun set(key: String, value: String?)
}

/**
 * App 的状态（iPhone 的 AppModel）：配对过的电脑、它们上面的会话、配对。整个进程一份（CcaApp），界面经 state 看、调这里的方法；
 * 都在主线程上调，联网、算密钥、读写文件在 Dispatchers.IO 上。看得见时（MainActivity 在前台）每 15 秒查一次
 */
class AppModel(
    private val prefs: Prefs,
    makeLive: (String) -> Backend,
    private val defaultName: String,
    main: CoroutineDispatcher = Dispatchers.Main.immediate,
) {
    private val scope = CoroutineScope(SupervisorJob() + main)
    private val live: Backend
    private var backend: Backend
    private val mutable: MutableStateFlow<AppState>
    val state: StateFlow<AppState>

    private var poll: Job? = null
    private var inflight: Job? = null
    private var pairJob: Job? = null
    private var toastJob: Job? = null
    private var foreground = false
    private var toastSeq = 0L

    init {
        val name = Texts.nonEmpty(prefs.get(NAME)) ?: defaultName
        live = makeLive(name)
        backend = live
        mutable = MutableStateFlow(
            AppState(peers = peersOf(live), order = storedOrder(), appearance = Appearance.of(prefs.get(APPEARANCE)), deviceName = name),
        )
        state = mutable.asStateFlow()
    }

    val isDemo: Boolean get() = backend.isDemo

    // ---- 演示

    fun enterDemo() = switchBackend(DemoBackend())

    fun leaveDemo() = switchBackend(live)

    private fun switchBackend(b: Backend) {
        pairJob?.cancel()
        pairJob = null
        inflight = null
        toastJob?.cancel()
        backend = b
        mutable.update {
            AppState(demo = b.isDemo, peers = peersOf(b), order = if (b.isDemo) emptyList() else storedOrder(), appearance = it.appearance, deviceName = it.deviceName)
        }
        refresh()
    }

    // ---- 查列表

    /** MainActivity 到前台、回到后台：看得见时马上查一次，之后每 15 秒一次（和 iPhone、Mac App 一样：服务器给每台设备限了流） */
    fun setForeground(on: Boolean) {
        foreground = on
        if (on) {
            if (poll == null) {
                poll = scope.launch {
                    while (isActive) {
                        fetch()
                        delay(REFRESH_EVERY_MS)
                    }
                }
            }
        } else {
            poll?.cancel()
            poll = null
        }
    }

    fun refresh() {
        scope.launch { fetch() }
    }

    /** 下拉刷新：转圈转到这一次查完（正在查的那一次也算） */
    fun pullRefresh() {
        if (state.value.refreshing) return
        mutable.update { it.copy(refreshing = true) }
        scope.launch {
            try {
                fetch()
            } finally {
                mutable.update { it.copy(refreshing = false) }
            }
        }
    }

    /** 查一次（正在查的话等它查完）。中途切了演示的，查到的不要 */
    suspend fun fetch() {
        val b = backend
        val peers = withContext(Dispatchers.IO) { peersOf(b) }
        if (b !== backend) return
        mutable.update { it.copy(peers = peers) }
        if (peers.isEmpty()) return
        inflight?.let {
            if (it.isActive) {
                it.join()
                return
            }
        }
        val job = scope.launch {
            mutable.update { it.copy(loading = true) }
            val rows = try {
                withContext(Dispatchers.IO) { b.list() }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                null
            }
            if (b !== backend) return@launch
            mutable.update { s ->
                if (rows == null) {
                    s.copy(loading = false)
                } else {
                    val by = LinkedHashMap<String, PeerListing>()
                    for (r in rows) by.putIfAbsent(r.peer.pid, r)
                    s.copy(loading = false, listings = by, fetchedAt = nowEpoch())
                }
            }
        }
        inflight = job
        job.join()
    }

    // ---- 会话的先后

    fun setSorting(on: Boolean) = mutable.update { it.copy(sorting = on) }

    /**
     * 拖完一台电脑的会话（iPhone 的 moveSessions(of:from:to:)）：next 是拖完的那一组（开始拖时照 sessions 排的、挪过的），对上现在的列表
     * （settled）整组记下来（排过的在最前面）。没挪动的不记；演示模式的不写进设置
     */
    fun moveSessions(l: PeerListing, next: List<String>) {
        val s = state.value
        val now = s.sessions(s.listings[l.peer.pid] ?: l).map { it.sid }
        val group = settled(next, now)
        if (group == now) return
        val o = SessionOrder(s.order)
        o.record(group)
        mutable.update { it.copy(order = o.ids) }
        if (!isDemo) prefs.set(ORDER, Json.encode(o.ids))
    }

    private fun storedOrder(): List<String> =
        (prefs.get(ORDER)?.let { Json.parse(it) } as? List<*>)?.filterIsInstance<String>()?.let { SessionOrder(it).ids } ?: emptyList()

    // ---- 配对

    fun startPairing() = setPairing(PairPhase.Choosing)

    /** 经链接打开 App（系统相机扫了二维码、在别处点了链接）：先问一句再配；正在配对时不打断 */
    fun open(link: String) {
        val inv = PairInvite.parse(link)
        if (inv == null) {
            setPairing(PairPhase.Failed(null, Texts.notPairLink))
            return
        }
        if (state.value.pairing is PairPhase.Working) return
        setPairing(PairPhase.Confirm(inv))
    }

    /** 扫到的、粘贴的文字 */
    fun scanned(text: String) {
        val inv = PairInvite.parse(text)
        if (inv == null) {
            setPairing(PairPhase.Failed(null, Texts.notPairCode))
            return
        }
        pair(inv)
    }

    fun pair(inv: PairInvite) {
        setPairing(PairPhase.Working(inv, PairStep.Deriving))
        val b = backend
        pairJob?.cancel()
        pairJob = scope.launch {
            try {
                // 取消（关掉这一页、换了演示）时中断那条线程：kit 的 pair 每次联网回来看一眼，不再往下配（不存配对），告诉服务器这次作废
                val peer = runInterruptible(Dispatchers.IO) {
                    b.pair(inv) { step ->
                        scope.launch {
                            val now = state.value.pairing
                            if (now is PairPhase.Working && now.invite == inv) setPairing(PairPhase.Working(inv, step))
                        }
                    }
                }
                if (b !== backend) return@launch
                mutable.update { it.copy(pairing = PairPhase.Done(peer), peers = peersOf(b)) }
                fetch()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (b !== backend) return@launch
                setPairing(PairPhase.Failed(inv, Texts.pairFailure((e as? RemoteFailure)?.code ?: "error")))
            }
        }
    }

    fun cancelPairing() {
        pairJob?.cancel()
        pairJob = null
        setPairing(null)
    }

    /** 调试版的 TestDriver 截图用：直接摆出配对那一页的某一步 */
    internal fun showPairing(p: PairPhase?) = setPairing(p)

    private fun setPairing(p: PairPhase?) = mutable.update { it.copy(pairing = p) }

    fun unpair(p: Peer) {
        val b = backend
        scope.launch {
            withContext(Dispatchers.IO) {
                try {
                    b.unpair(p)
                } catch (e: Exception) {
                    false
                }
            }
            if (b !== backend) return@launch
            mutable.update { it.copy(peers = peersOf(b), listings = it.listings - p.pid) }
            showToast("已取消和「" + p.name + "」的配对", Toast.Style.Success)
        }
    }

    /** 这台手机在这台服务器上的指纹（电脑那头 cca remote peers 看得到同一个）：要读密钥库，在后台算 */
    suspend fun fingerprint(server: ServerRef): String? {
        val b = backend
        return withContext(Dispatchers.IO) {
            try {
                b.fingerprint(server)
            } catch (e: Exception) {
                null
            }
        }
    }

    // ---- 提示

    /** 底下浮出一句提示：5 秒后自己消失 */
    fun showToast(text: String, style: Toast.Style) {
        val t = Toast(++toastSeq, text, style)
        mutable.update { it.copy(toast = t) }
        toastJob?.cancel()
        toastJob = scope.launch {
            delay(TOAST_MS)
            mutable.update { s -> if (s.toast?.id == t.id) s.copy(toast = null) else s }
        }
    }

    fun dismissToast() {
        toastJob?.cancel()
        mutable.update { it.copy(toast = null) }
    }

    // ---- 设置

    fun setAppearance(a: Appearance) {
        prefs.set(APPEARANCE, a.key)
        mutable.update { it.copy(appearance = a) }
    }

    /** 这台手机在电脑那头叫什么（配对时告诉对方；改了只影响以后的配对）。改成空的时用默认的 */
    fun setDeviceName(v: String) {
        prefs.set(NAME, v)
        live.deviceName = Texts.nonEmpty(v) ?: defaultName
        mutable.update { it.copy(deviceName = v) }
    }

    /** 改完名字（输入法上点了完成、离开设置）：空的换成默认的 */
    fun finishDeviceName() {
        if (Texts.nonEmpty(state.value.deviceName) == null) setDeviceName(defaultName)
    }

    /** 配对表读不了的（文件坏了）当作没有配对 */
    private fun peersOf(b: Backend): List<Peer> =
        try {
            b.peers()
        } catch (e: Exception) {
            emptyList()
        }

    companion object {
        const val REFRESH_EVERY_MS = 15_000L
        const val TOAST_MS = 5_000L
        const val APPEARANCE = "appearance"
        const val NAME = "deviceName"
        const val ORDER = "sessionOrder"
    }
}

/**
 * 拖完的那一组（开始拖时的先后、挪过的）对上现在的列表（拖的时候又查了一次：会话多了、少了）：没了的去掉，新来的照它在现在的列表里的位置插回去
 */
internal fun settled(dragged: List<String>, now: List<String>): List<String> {
    val here = now.toSet()
    val known = dragged.toSet()
    val out = dragged.filter { it in here }.toMutableList()
    for ((i, id) in now.withIndex()) if (id !in known) out.add(minOf(i, out.size), id)
    return out
}
