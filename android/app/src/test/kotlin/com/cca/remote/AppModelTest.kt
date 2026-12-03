package com.cca.remote

import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.Prefs
import com.cca.remote.model.TerminalLink
import com.cca.remote.model.settled
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** AppModel 里配对的几步（界面的线程换成一条普通的线程） */
class AppModelTest {
    private val link = "cca-remote://pair?v=1&u=https%3A%2F%2Fexample.com&p=sha256%2F%2F" + "A".repeat(43) + "%3D" +
        "&c=ABCD-EFGH-JKMN-PQRS&n=box"

    private class MemPrefs : Prefs {
        private val m = HashMap<String, String>()

        override fun get(key: String): String? = m[key]

        override fun set(key: String, value: String?) {
            if (value == null) m.remove(key) else m[key] = value
        }
    }

    /** 配对一直等着电脑确认（像网络慢、电脑上还没点），被中断时记下来 */
    private class Waiting : Backend {
        val asked = CountDownLatch(1)
        val stopped = CountDownLatch(1)

        override val isDemo = false
        override var deviceName = "我的 Android 手机"

        override fun peers(): List<Peer> = emptyList()

        override fun list(): List<PeerListing> = emptyList()

        override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer {
            progress(PairStep.Asking)
            asked.countDown()
            try {
                Thread.sleep(60_000)
            } catch (e: InterruptedException) {
                stopped.countDown()
                throw e
            }
            throw AssertionError("取消了还在配")
        }

        override fun unpair(peer: Peer) = true

        override fun fingerprint(server: ServerRef): String? = null

        override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
            throw AssertionError("没接入会话")
    }

    /** 点了「取消」：阻塞着等电脑的那条线程被中断（kit 的 pair 照没配成的收尾，不再存配对），页面回到没在配对 */
    @Test
    fun cancellingStopsTheWaitingPair() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val b = Waiting()
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            val inv = PairInvite.parse(link) ?: throw AssertionError("链接认不出来")
            runBlocking(main) { model.pair(inv) }
            assertTrue("开始配对", b.asked.await(5, TimeUnit.SECONDS))
            runBlocking(main) { model.cancelPairing() }
            assertTrue("取消以后还在等电脑", b.stopped.await(5, TimeUnit.SECONDS))
            Thread.sleep(200)
            assertNull(model.state.value.pairing)
            assertTrue(model.state.value.peers.isEmpty())
        } finally {
            main.close()
        }
    }

    /** 演示的数据，当成真的（拖完的先后写进设置） */
    private class Listed : Backend by DemoBackend(Dispatchers.Unconfined) {
        override val isDemo = false
    }

    /** 演示的数据，接入的是 FakeLink */
    private class Linked(val links: Links = Links()) : Backend by DemoBackend(Dispatchers.Unconfined) {
        override val isDemo = false

        override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
            links.link(peer, session, cols, rows, readOnly, fresh)
    }

    /** 接入：同一个会话同一种接法用原来的；换一种接法换成新接的、原来的断开；全屏只在看着终端时有；返回就断开 */
    @Test
    fun attachingAndLeaving() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val b = Linked()
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            runBlocking(main) {
                model.fetch()
                model.setTerminalFullScreen(true)
            }
            assertFalse("没在看终端时不能全屏", model.state.value.terminalFullScreen)
            val s = model.state.value
            val p = s.peers.first()
            val one = s.listings.getValue(p.pid).sessions.first { it.attachable && !it.info.viewOnly }
            val t = runBlocking(main) {
                model.attach(one, p, readOnly = false)
                model.setTerminalFullScreen(true)
                model.state.value.terminal ?: throw AssertionError("没打开终端")
            }
            assertTrue(model.state.value.terminalFullScreen)
            runBlocking(main) {
                model.attach(one, p, readOnly = false)
                t.sized(80, 24)
            }
            assertSame(t, model.state.value.terminal)
            val v = runBlocking(main) {
                model.attach(one, p, readOnly = true)
                model.state.value.terminal ?: throw AssertionError("没打开终端")
            }
            assertNotSame(t, v)
            assertTrue(v.readOnly)
            assertEquals("换了接法：原来的断开", "detach", b.links.made.single().calls.last())
            runBlocking(main) { model.leaveTerminal() }
            assertNull(model.state.value.terminal)
            assertFalse(model.state.value.terminalFullScreen)
        } finally {
            main.close()
        }
    }

    /** 取消配对：接着那台电脑上的会话的终端先断开（iPhone 也这样） */
    @Test
    fun unpairingClosesItsTerminal() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val b = Linked()
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            val p = runBlocking(main) {
                model.fetch()
                val s = model.state.value
                val p = s.peers.first()
                model.attach(s.listings.getValue(p.pid).sessions.first { it.attachable && !it.info.viewOnly }, p, readOnly = false)
                model.state.value.terminal?.sized(80, 24) ?: throw AssertionError("没打开终端")
                model.unpair(p)
                p
            }
            assertNull(model.state.value.terminal)
            assertEquals("detach", b.links.made.single().calls.last())
            // 等后台那一步做完（配对表里没了这台），再关掉这条线程
            val end = System.nanoTime() + 5_000_000_000
            while (model.state.value.peers.any { it.pid == p.pid } && System.nanoTime() < end) Thread.sleep(20)
            assertTrue("取消了配对", model.state.value.peers.none { it.pid == p.pid })
        } finally {
            main.close()
        }
    }

    /** 拖完的那一组对上现在的列表（拖的时候又查了一次）：没了的去掉，新来的照它现在的位置插回去 */
    @Test
    fun settlingADrag() {
        assertEquals(listOf("b", "a", "c"), settled(listOf("b", "a", "c"), listOf("a", "b", "c")))
        assertEquals(listOf("a", "c"), settled(listOf("b", "a", "c"), listOf("a", "c")))
        assertEquals(listOf("d", "b", "a", "c"), settled(listOf("b", "a", "c"), listOf("d", "a", "b", "c")))
        assertEquals(listOf("b", "a", "c", "d"), settled(listOf("b", "a", "c"), listOf("a", "b", "c", "d")))
        assertEquals(listOf("d", "c", "a"), settled(listOf("b", "c", "a"), listOf("d", "a", "c")))
        assertEquals(emptyList<String>(), settled(listOf("a"), emptyList()))
    }

    /** 拖完记下来，重开 App 还是这个先后；没挪动的不记；演示模式的只在这一次里，不写进设置 */
    @Test
    fun movedSessionsAreKept() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            val s = model.state.value
            val l = s.listings.getValue(s.peers.first().pid)
            val ids = s.sessions(l).map { it.sid }
            assertEquals(3, ids.size)
            runBlocking(main) { model.moveSessions(l, ids) }
            assertNull("没挪动的不记", prefs.get("sessionOrder"))
            val next = listOf(ids[1], ids[0], ids[2])
            runBlocking(main) { model.moveSessions(l, next) }
            assertEquals(next, model.state.value.sessions(l).map { it.sid })
            val again = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { again.fetch() }
            assertEquals(next, again.state.value.sessions(l).map { it.sid })

            val demoPrefs = MemPrefs()
            val demo = AppModel(demoPrefs, { Listed() }, "我的 Android 手机", main)
            runBlocking(main) {
                demo.enterDemo()
                demo.fetch()
            }
            val d = demo.state.value
            val dl = d.listings.getValue(d.peers.first().pid)
            val dn = d.sessions(dl).map { it.sid }.reversed()
            runBlocking(main) { demo.moveSessions(dl, dn) }
            assertEquals(dn, demo.state.value.sessions(dl).map { it.sid })
            assertNull("演示的不写进设置", demoPrefs.get("sessionOrder"))
        } finally {
            main.close()
        }
    }
}
