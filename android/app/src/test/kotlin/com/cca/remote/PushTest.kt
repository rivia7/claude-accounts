package com.cca.remote

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.ListenedNote
import com.cca.remote.kit.Listener
import com.cca.remote.kit.Mac
import com.cca.remote.kit.Note
import com.cca.remote.kit.NoteKey
import com.cca.remote.kit.NoteSound
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerShare
import com.cca.remote.kit.PushSetResult
import com.cca.remote.kit.PushedNote
import com.cca.remote.kit.QuotaSlot
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.SafeguardNote
import com.cca.remote.kit.SealKeys
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.UsageNote
import com.cca.remote.kit.padded
import com.cca.remote.kit.seal
import com.cca.remote.model.AppState
import com.cca.remote.model.NoteShown
import com.cca.remote.model.NoteStream
import com.cca.remote.model.Notifier
import com.cca.remote.model.PushLink
import com.cca.remote.model.PushState
import com.cca.remote.model.PushSystem
import com.cca.remote.model.Pusher
import com.cca.remote.model.TerminalSession
import com.cca.remote.ui.Texts
import com.cca.remote.ui.batteryAsk
import com.cca.remote.ui.pushFooter
import com.cca.remote.ui.pushLink
import com.cca.remote.ui.pushState
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.suspendCancellableCoroutine
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.coroutines.resume

/**
 * 拨着走的钟：Pusher 的 monotonic 和定时器（sleep）都照它。advance 往后拨，其间到点的定时器照先后叫醒（在调它的线程上：主线程是
 * Unconfined）；doze 只拨钟、定时器不走（手机睡着了：闹钟叫醒以后补上）
 */
private class VirtualTime {
    var now = 1_000.0
        private set

    private class Timer(val at: Double, val n: Int, val cont: CancellableContinuation<Unit>)

    private val timers = ArrayList<Timer>()
    private var made = 0

    suspend fun sleep(ms: Long) =
        suspendCancellableCoroutine<Unit> { c ->
            val t = Timer(now + ms / 1000.0, made++, c)
            timers += t
            c.invokeOnCancellation { timers.remove(t) }
        }

    fun advance(secs: Double) {
        val end = now + secs
        while (true) {
            val next = timers.filter { it.at <= end }.minWithOrNull(compareBy<Timer>({ it.at }, { it.n })) ?: break
            timers.remove(next)
            now = next.at
            next.cont.resume(Unit)
        }
        now = end
    }

    fun doze(secs: Double) {
        now += secs
    }
}

/** 直推的那一头：登记的结果、换票据的结果由测试定，记下 Pusher 做了什么、什么时候换的票据 */
private class FakePush(var servers: List<ServerRef>, private val time: VirtualTime) : PushLink {
    var keys: List<NoteKey> = emptyList()
    val calls = ArrayList<String>()
    var answer: (List<String>?, Boolean?) -> PushSetResult = { sids, usage -> PushSetResult.Ok(filtered = sids != null, usage = usage == true) }
    var listenFails: String? = null

    /** 换票据的那一会儿（还没换回来时）做的 */
    var onListen: (() -> Unit)? = null
    val listened = ArrayList<Double>()
    val streams = ArrayList<FakeStream>()

    override fun servers() = servers

    override fun noteKeys() = keys

    override fun register(server: ServerRef, sids: List<String>?, usage: Boolean?): PushSetResult {
        calls += "register " + server.host + " " + (sids?.joinToString(",", "[", "]") ?: "all") + " " + usage
        return answer(sids, usage)
    }

    override fun unregister(server: ServerRef): PushSetResult {
        calls += "unregister " + server.host
        return PushSetResult.Ok(filtered = false, usage = false)
    }

    override fun listen(server: ServerRef, events: Listener.Events): NoteStream {
        calls += "listen " + server.host
        listened += time.now
        onListen?.invoke()
        listenFails?.let { throw RemoteFailure(it, 409) }
        return FakeStream(events, time).also { streams += it }
    }
}

/** 收通知的一条：事件由测试调 events 的，服务器什么时候回了一句也由测试定（pong） */
private class FakeStream(val events: Listener.Events, private val time: VirtualTime) : NoteStream {
    override var heard = time.now
    override val ping = 240.0
    val calls = ArrayList<String>()

    override fun start() {
        calls += "start"
    }

    override fun ack(ids: List<String>) {
        calls += "ack " + ids.joinToString(",")
    }

    override fun nudge() {
        calls += "nudge"
    }

    override fun close() {
        calls += "close"
    }

    /** 服务器回了一句（PONG、一条通知） */
    fun pong() {
        heard = time.now
    }
}

private class FakeSystem : PushSystem {
    var allowed: Boolean? = true
    var battery = false
    val calls = ArrayList<String>()
    var held = 0

    override fun allowed() = allowed

    override fun batteryLimited() = battery

    override fun startService() {
        calls += "start"
    }

    override fun stopService() {
        calls += "stop"
    }

    override fun hold(ms: Long): () -> Unit {
        held++
        var done = false
        return {
            if (!done) held--
            done = true
        }
    }
}

/** Pusher（直推的登记、连接、收到的通知、重连、闹钟叫醒）和 Notifier（字、限流、去重）、TerminalSession 在后台断开再接上、设置里说的 */
class PushTest {
    private val a = ServerRef.of("https://a.example.com", emptyList()) ?: throw AssertionError("服务器")
    private val b = ServerRef.of("https://b.example.com", emptyList()) ?: throw AssertionError("服务器")
    private val peer = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, a, "示例 Team")
    private val sid = "ab".repeat(16)
    private val scope = CoroutineScope(Dispatchers.Unconfined)

    private inner class Rig(servers: List<ServerRef> = listOf(a)) {
        val prefs = MemPrefs()
        val time = VirtualTime()
        val link = FakePush(servers, time)
        val system = FakeSystem()
        val shown = ArrayList<NoteShown>()
        var now = 2.0e9
        val said = ArrayList<String>()
        val pusher = Pusher(
            prefs, link, system, Notifier({ shown += it }), Dispatchers.Unconfined, Dispatchers.Unconfined,
            clock = { now }, mono = { time.now }, sleep = { time.sleep(it) },
        ).also { it.spy = { s -> said += s } }
        val stream: FakeStream get() = link.streams.last()
    }

    private fun session() = RemoteSession(sid, SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false), true, 0)

    @Test
    fun registersOnceAndListens() {
        val r = Rig()
        r.pusher.sync()
        assertEquals(listOf("register a.example.com all true", "listen a.example.com"), r.link.calls)
        assertEquals(listOf("start"), r.system.calls)
        assertEquals("1", r.prefs.get(Pusher.LISTENING))
        assertEquals(listOf("start"), r.stream.calls)
        assertEquals(listOf("a.example.com"), r.pusher.state.value.connecting)
        r.stream.events.open(0)
        assertEquals(listOf("a.example.com"), r.pusher.state.value.connected)
        assertEquals(listOf("push a.example.com ok usage", "listen a.example.com open 0"), r.said)
        // 再对一次：一样的不再登记，连着的不再连
        r.pusher.sync()
        assertEquals(2, r.link.calls.size)
        // 一周以后再登记一次（服务器那边可能丢了），连接照旧
        r.now += Pusher.WEEK
        r.pusher.sync()
        assertEquals(listOf("register a.example.com all true"), r.link.calls.drop(2))
        // 额度的通知关了：登记时说不要
        r.pusher.setUsageNotes(false)
        assertEquals("register a.example.com all false", r.link.calls.last())
        assertEquals("0", r.prefs.get(Pusher.USAGE))
    }

    @Test
    fun onlyOpenSessionsWhenClosedTooIsOff() {
        val r = Rig()
        r.pusher.setClosedToo(false)
        // 一个都没开着、要额度的通知：照样连着（额度的通知会来）
        assertEquals(listOf("register a.example.com [] true", "listen a.example.com"), r.link.calls)
        r.pusher.openChanged(mapOf(a.url to listOf(sid)))
        assertEquals("register a.example.com [" + sid + "] true", r.link.calls.last())
        assertEquals("push a.example.com ok only usage", r.said.last())
        // 一个都没开着、也不要额度的通知：什么都不会来，不连着，前台服务停掉
        r.pusher.setUsageNotes(false)
        r.pusher.openChanged(emptyMap())
        assertEquals("register a.example.com [] false", r.link.calls.last())
        assertEquals(listOf("close"), r.stream.calls.drop(1))
        assertEquals("stop", r.system.calls.last())
        assertNull(r.prefs.get(Pusher.LISTENING))
    }

    @Test
    fun oldServersThatPushEverything() {
        val r = Rig()
        r.link.answer = { _, usage -> PushSetResult.Ok(filtered = false, usage = usage == true) }
        r.pusher.setClosedToo(false)
        assertEquals("push a.example.com ok all usage", r.said.first())
        assertEquals(listOf("a.example.com"), r.pusher.state.value.unfiltered)
        // 开着的会话变了不用再登记（它照旧都推），一天以后再看它更新了没有
        r.pusher.openChanged(mapOf(a.url to listOf(sid)))
        assertEquals(2, r.link.calls.size)
        r.now += Pusher.DAY
        r.pusher.sync()
        assertEquals("register a.example.com [" + sid + "] true", r.link.calls.last())
    }

    @Test
    fun serversThatCannotPushDirectly() {
        val r = Rig(listOf(a, b))
        r.link.answer = { _, _ -> PushSetResult.Failed(RemoteFailure("no_push", 404)) }
        r.pusher.sync()
        assertEquals(listOf("register a.example.com all true", "register b.example.com all true"), r.link.calls)
        assertEquals(listOf("a.example.com", "b.example.com"), r.pusher.state.value.unsupported)
        assertEquals(listOf("stop"), r.system.calls)
        // 一天里不再问；一天以后再问一次（更新了的连上）
        r.pusher.sync()
        assertEquals(2, r.link.calls.size)
        r.now += Pusher.DAY
        r.link.answer = { sids, usage -> PushSetResult.Ok(filtered = sids != null, usage = usage == true) }
        r.pusher.sync()
        assertEquals(listOf("listen a.example.com", "listen b.example.com"), r.link.calls.filter { it.startsWith("listen") })
        assertEquals(emptyList<String>(), r.pusher.state.value.unsupported)
        // 没问到（没有网）：照上次登记的连着
        r.now += Pusher.WEEK
        r.link.answer = { _, _ -> PushSetResult.Failed(RemoteFailure("unreachable")) }
        r.pusher.sync()
        assertEquals(2, r.link.streams.size)
        assertTrue(r.link.streams.all { it.calls == listOf("start") })
    }

    @Test
    fun notificationsTurnedOffDropsTheRegistration() {
        val r = Rig()
        r.pusher.sync()
        r.system.allowed = false
        r.pusher.sync()
        assertEquals("unregister a.example.com", r.link.calls.last())
        assertEquals(listOf("start", "close"), r.stream.calls)
        assertEquals(listOf("start", "stop"), r.system.calls)
        assertEquals(false, r.pusher.state.value.allowed)
        // 拿掉了的不再拿
        r.pusher.sync()
        assertEquals(3, r.link.calls.size)
        // 又打开了：再登记、再连
        r.system.allowed = true
        r.pusher.foreground()
        assertEquals(listOf("register a.example.com all true", "listen a.example.com"), r.link.calls.drop(3))
    }

    @Test
    fun theServerForgotThePhone() {
        val r = Rig()
        r.pusher.sync()
        r.stream.events.open(0)
        // 票据不对（服务器上这台手机已经不是直推的了）：重新登记再连（等一会儿；到前台、闹钟叫醒时马上）
        r.stream.events.close("ticket")
        assertEquals("listen a.example.com closed ticket", r.said.last())
        assertEquals(listOf("a.example.com"), r.pusher.state.value.connecting)
        r.pusher.foreground()
        assertEquals(listOf("register a.example.com all true", "listen a.example.com", "register a.example.com all true", "listen a.example.com"), r.link.calls)
        // 换票据时说没有直推的登记：一样
        r.link.listenFails = "no_direct"
        r.stream.events.close("lost")
        r.pusher.foreground()
        assertEquals("listen a.example.com error no_direct", r.said.last())
        r.link.listenFails = null
        r.pusher.foreground()
        assertEquals(listOf("register a.example.com all true", "listen a.example.com"), r.link.calls.takeLast(2))
        // 服务器不认这台手机了：不等着重连，闹钟叫醒时也不连；下次对登记时再试一次
        r.link.listenFails = "denied"
        r.stream.events.close("lost")
        r.pusher.foreground()
        assertEquals("listen a.example.com error denied", r.said.last())
        assertEquals(emptyList<String>(), r.pusher.state.value.connecting)
        val n = r.link.calls.size
        r.pusher.tick {}
        assertEquals(n, r.link.calls.size)
        r.pusher.foreground()
        assertEquals(listOf("listen a.example.com"), r.link.calls.drop(n))
    }

    @Test
    fun notesAreShownAndAcked() {
        val r = Rig()
        val key = NoteKey(pid = peer.pid, p = ByteArray(32) { 7 }, name = "工作室的 Mac")
        r.pusher.sync()
        r.stream.events.open(1)
        // 刚配的（对登记时还没有它的通知密钥）：收到时再读一次
        r.link.keys = listOf(key)
        val id = "0123456789abcdef"
        val pt = padded(mapOf("v" to 1, "id" to id, "sid" to sid, "title" to "做完了", "subtitle" to "alice", "body" to "第一行回复"))
        val blob = seal("cca-remote-note", SealKeys(Mac(key.raw)), listOf(key.pid), pt)
        r.stream.events.note(ListenedNote(key.pid, id, blob, 0))
        val n = r.shown.single()
        assertEquals(
            listOf<Any?>("做完了", "来自「工作室的 Mac」 · alice", "第一行回复", NoteSound.Done, peer.pid, sid, false, null),
            listOf(n.title, n.subtitle, n.body, n.sound, n.peer, n.sid, n.readOnly, n.account),
        )
        assertEquals("ack " + id, r.stream.calls.last())
        assertEquals("listen a.example.com note " + id + " shown", r.said.last())
        assertEquals(0, r.system.held)
        // 再来一遍（重连以后服务器又发了一次）：不再弹，照样回执
        r.stream.events.note(ListenedNote(key.pid, id, blob, 0))
        assertEquals(1, r.shown.size)
        assertEquals("listen a.example.com note " + id + " seen", r.said.last())
        // 解不开的（这台手机上没有这个配对了）：回执、不弹
        val other = "fedcba9876543210"
        r.stream.events.note(ListenedNote("q".repeat(32), other, blob, 0))
        assertEquals(listOf("ack " + id, "ack " + other), r.stream.calls.takeLast(2))
        assertEquals("listen a.example.com note " + other + " sealed", r.said.last())
        assertEquals(1, r.shown.size)
    }

    @Test
    fun tickPingsAndWaitsForTheAnswer() {
        val r = Rig()
        r.pusher.sync()
        r.stream.events.open(0)
        assertEquals(240.0, r.pusher.pingSecs(), 0.0)
        r.time.advance(60.0)
        // 闹钟叫醒：连着的说一声 PING，听到回音才放开唤醒锁
        var done = 0
        r.pusher.tick { done++ }
        assertEquals("nudge", r.stream.calls.last())
        r.time.advance(5.0)
        assertEquals(0, done)
        r.stream.pong()
        r.time.advance(0.5)
        assertEquals(1, done)
        // 没有回音（连接坏了、服务器没回）：最多醒着 TICK_HOLD 秒
        r.pusher.tick { done++ }
        r.time.advance(Pusher.TICK_HOLD - 1)
        assertEquals(1, done)
        r.time.advance(1.5)
        assertEquals(2, done)
        // 网络换了：连着的说一声，醒一会儿
        r.pusher.networkBack()
        assertEquals("nudge", r.stream.calls.last())
        assertEquals(1, r.system.held)
        r.time.advance(Pusher.NET_HOLD_MS / 1000.0)
        assertEquals(0, r.system.held)
    }

    @Test
    fun reconnectsLaterAndLater() {
        val r = Rig()
        r.link.listenFails = "unreachable"
        r.pusher.sync()
        // 连不上：等 1、2、4 秒……最多 RETRY_MAX 秒再连
        r.time.advance(1_500.0)
        assertEquals(
            listOf(1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 300.0, 300.0, 300.0),
            r.link.listened.zipWithNext { x, y -> y - x },
        )
        assertEquals(listOf("a.example.com"), r.pusher.state.value.connecting)
        // 连上了从头算
        r.link.listenFails = null
        r.time.advance(Pusher.RETRY_MAX)
        r.stream.events.open(0)
        r.stream.events.close("lost")
        val n = r.link.listened.size
        r.time.advance(0.5)
        assertEquals(n, r.link.listened.size)
        r.time.advance(0.5)
        assertEquals(n + 1, r.link.listened.size)
        // 手机睡着了：协程的定时器不走；闹钟叫醒时到点的马上连，连上了才放开唤醒锁
        r.stream.events.open(0)
        r.stream.events.close("lost")
        r.time.doze(60.0)
        assertEquals(n + 1, r.link.listened.size)
        var done = 0
        r.pusher.tick { done++ }
        assertEquals(n + 2, r.link.listened.size)
        r.time.advance(1.0)
        assertEquals(0, done)
        r.stream.events.open(0)
        r.time.advance(0.5)
        assertEquals(1, done)
        // 网络回来了：等着重连的马上连
        r.stream.events.close("lost")
        r.pusher.networkBack()
        assertEquals(n + 3, r.link.listened.size)
    }

    @Test
    fun oldStreamsAreIgnored() {
        val r = Rig()
        // 换票据的那一会儿这一条停了（调试版的 reset；取消了配对、通知被关掉了也会这样）：换回来的那一条关掉、不用
        r.link.onListen = {
            r.link.onListen = null
            r.pusher.reset()
        }
        r.pusher.sync()
        val (first, second) = r.link.streams
        assertEquals(listOf("close"), first.calls)
        assertEquals(listOf("start"), second.calls)
        // 停了的那一条再来的事件不算数：不重连
        first.events.close("lost")
        r.time.advance(10.0)
        assertEquals(2, r.link.streams.size)
        // 断了、重连以后，前一条再来的也不算数：不说连上了、不解、不回执
        second.events.open(0)
        second.events.close("lost")
        r.time.advance(1.0)
        assertEquals(3, r.link.streams.size)
        val said = r.said.size
        second.events.open(5)
        second.events.note(ListenedNote(peer.pid, "0123456789abcdef", emptyMap(), 0))
        assertEquals(said, r.said.size)
        assertEquals(listOf("start"), second.calls)
        assertEquals(0, r.system.held)
    }

    @Test
    fun newPeersAreRegisteredAgain() {
        val r = Rig()
        r.pusher.peersChanged(listOf(peer))
        assertEquals(2, r.link.calls.size)
        // 同样的配对：不用再登记
        r.pusher.peersChanged(listOf(peer))
        assertEquals(2, r.link.calls.size)
        // 这台服务器上新配了一台：以前登记的不算数了（新的配对的会话也要推）
        r.pusher.peersChanged(listOf(peer, Peer("q".repeat(32), "SHA256:y", "MacBook Air", 0.0, a, "示例 Team")))
        assertEquals("register a.example.com all true", r.link.calls[2])
    }

    @Test
    fun unpairedServersAreLeftAlone() {
        val r = Rig(listOf(a, b))
        r.pusher.peersChanged(listOf(peer, Peer("q".repeat(32), "SHA256:y", "MacBook Air", 0.0, b, "示例 Team")))
        assertEquals(listOf("register a.example.com all true", "register b.example.com all true", "listen a.example.com", "listen b.example.com"), r.link.calls)
        val (sa, sb) = r.link.streams
        // 取消了经 b 的那个配对：不再连着 b，记着的登记忘掉（服务器在最后一个配对取消时连登记一起删掉：不用拿掉）
        r.link.servers = listOf(a)
        r.pusher.peersChanged(listOf(peer))
        assertEquals(4, r.link.calls.size)
        assertEquals(listOf("start", "close"), sb.calls)
        assertEquals(listOf("start"), sa.calls)
        assertNull(r.prefs.get(Pusher.MEMO + b.url))
        assertEquals(listOf("a.example.com"), r.pusher.state.value.connecting)
        // 都取消了：前台服务停掉
        r.link.servers = emptyList()
        r.pusher.peersChanged(emptyList())
        assertEquals(listOf("start", "close"), sa.calls)
        assertNull(r.prefs.get(Pusher.MEMO + a.url))
        assertEquals("stop", r.system.calls.last())
        assertNull(r.prefs.get(Pusher.LISTENING))
    }

    @Test
    fun followsTheApp() {
        val r = Rig()
        val states = MutableStateFlow(AppState(peers = listOf(peer)))
        r.pusher.follow(states)
        assertEquals(listOf("register a.example.com all true", "listen a.example.com"), r.link.calls)
        r.pusher.setClosedToo(false)
        assertEquals("register a.example.com [] true", r.link.calls.last())
        // 开着一个终端：只推它
        val t = TerminalSession(Links(), peer, session(), false, scope)
        states.update { it.copy(terminals = listOf(t), terminal = t) }
        assertEquals("register a.example.com [" + sid + "] true", r.link.calls.last())
        // 平板分栏里开着两个：两个都推（同一台服务器上的一起登记）
        val other = "cd".repeat(16)
        val u = TerminalSession(Links(), peer, RemoteSession(other, session().info, true, 0), false, scope)
        states.update { it.copy(terminals = listOf(t, u), terminal = u, wide = true) }
        assertEquals("register a.example.com [" + sid + "," + other + "] true", r.link.calls.last())
        states.update { it.copy(terminals = listOf(t), terminal = t, wide = false) }
        assertEquals("register a.example.com [" + sid + "] true", r.link.calls.last())
        // 演示模式里的不算（演示的电脑；推送照真的配对一直收）
        val n = r.link.calls.size
        states.update { it.copy(demo = true) }
        assertEquals(n, r.link.calls.size)
        // 退出演示、终端关了：照真的
        states.update { it.copy(demo = false, terminals = emptyList(), terminal = null) }
        assertEquals("register a.example.com [] true", r.link.calls.last())
    }

    @Test
    fun notifierLimitsAndDeduplicates() {
        var t = 100.0
        val shown = ArrayList<NoteShown>()
        val n = Notifier({ shown += it }, clock = { t })
        val term = TerminalSession(Links(), peer, session(), false, scope, notes = n)
        val id = "0123456789abcdef"
        term.noted(Note("做完了", "", "改好了", id))
        assertEquals("来自「m」 · Claude Code · 工作", shown.single().subtitle)
        assertEquals(listOf(peer.pid, sid), listOf(shown[0].peer, shown[0].sid))
        // 几秒里最多一条
        t += 1
        term.noted("", "要你确认")
        assertEquals(1, shown.size)
        t += Notifier.GAP
        term.noted("", "要你确认")
        assertEquals(listOf("远程会话", "要你确认", "来自「m」 · Claude Code · 工作"), shown.last().let { listOf(it.title, it.body, it.subtitle) })
        // 同一条经直推又来了：不再弹
        val pushed = PushedNote(peer.pid, "工作室的 Mac", id, sid, 0.0, "做完了", "", "改好了", null)
        assertFalse(n.pushed(pushed))
        assertEquals(2, shown.size)
        // 额度的通知：点了打开那个账号
        val usage = UsageNote(UsageNote.Event.UsedUp, "0123456789abcdef", "", "claude", "工作", QuotaSlot.FiveHour, null)
        assertTrue(n.pushed(pushed.copy(id = "1111111111111111", sid = "", usage = usage)))
        assertEquals(listOf<Any?>("0123456789abcdef", "", NoteSound.Ask), shown.last().let { listOf(it.account, it.sid, it.sound) })
        // 触发 SafeGuard 的：也是点了打开那个账号，响「在等你」那一声；副标题写哪个账号、哪台机器
        val slow = SafeguardNote("fedcba9876543210", "", "claude", "工作", 2, 0.0)
        assertTrue(n.pushed(pushed.copy(id = "2222222222222222", sid = "", safeguard = slow)))
        assertEquals(listOf<Any?>("fedcba9876543210", "", NoteSound.Ask), shown.last().let { listOf(it.account, it.sid, it.sound) })
        assertEquals(listOf("触发了 SafeGuard", "今天第 2 次"), shown.last().let { listOf(it.title, it.body) })
        assertTrue(shown.last().subtitle, shown.last().subtitle.contains("工作 · Claude"))
        // 编号只记 REMEMBER 秒：过了再来的又弹
        t += Notifier.REMEMBER
        assertTrue(n.pushed(pushed))
    }

    /** 别人共享来的会话：陌生的机器推来的、写在终端里的通知都不弹 */
    @Test
    fun sharedSessionsNeverNotify() {
        val shown = ArrayList<NoteShown>()
        val lent = peer.copy(share = PeerShare(sid, 9e9))
        val term = TerminalSession(Links(), lent, session(), false, scope, notes = Notifier({ shown += it }, clock = { 100.0 }))
        term.noted(Note("做完了", "", "改好了", "0123456789abcdef"))
        term.noted("", "要你确认")
        assertEquals(emptyList<NoteShown>(), shown)
    }

    @Test
    fun parkedTerminalReconnects() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        t.park()
        assertEquals(listOf("start", "detach"), l.calls)
        // 回到前台：照这块屏幕重新接上（宿主重放）
        t.nudge()
        val again = b.made.last()
        assertEquals(listOf<Any>(2, 80, 24, false), listOf<Any>(b.made.size, again.cols, again.rows, again.fresh))
        // 接着的只看一眼
        t.nudge()
        assertEquals(listOf("start", "nudge"), again.calls)
        // 断开了的不再接
        t.park()
        t.close()
        t.nudge()
        assertEquals(2, b.made.size)
    }

    @Test
    fun settingsTexts() {
        val on = PushState(allowed = true, connected = listOf("a.example.com"))
        assertEquals("已开启", Texts.pushState(on, demo = false))
        assertEquals("演示模式不可用", Texts.pushState(on, demo = true))
        assertEquals("已关闭", Texts.pushState(on.copy(allowed = false), demo = false))
        assertEquals("尚未授权", Texts.pushState(on.copy(allowed = null), demo = false))
        assertEquals("正在连接", Texts.pushState(on.copy(connected = emptyList(), connecting = listOf("a.example.com")), demo = false))
        assertEquals(1, Texts.pushFooter(on, demo = true).lines().size)
        val all = on.copy(closedToo = false, unfiltered = listOf("a.example.com"), usageless = listOf("b.example.com"), unsupported = listOf("c.example.com"), batteryLimited = true)
        val lines = Texts.pushFooter(all, demo = false).lines()
        assertEquals(7, lines.size)
        assertTrue(lines[4], lines[4].startsWith("服务器「b.example.com」还不支持额度和 SafeGuard 通知"))
        assertTrue(Texts.batteryAsk(all))
        assertFalse(Texts.batteryAsk(all.copy(connected = emptyList())))
        assertEquals("已连接服务器「a.example.com」", Texts.pushLink(on))
        assertEquals("正在连接服务器「a.example.com」「b.example.com」", Texts.pushLink(on.copy(connecting = listOf("a.example.com", "b.example.com"))))
    }
}
