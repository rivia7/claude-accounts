package com.cca.remote

import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.PageRoute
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

        override fun launch(peer: Peer, launcher: HostLauncher, template: LaunchTemplate, account: LaunchAccount?, cols: Int, rows: Int, line: String?): LaunchResult =
            throw AssertionError("没远程启动")

        override fun manage(peer: Peer, launcher: HostLauncher, op: ManageOp): ManageResult = throw AssertionError("没远程管理")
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

    /** 演示的数据，当成真的；每台电脑放上来的状态里说 Android App 最近一次改动的那一版是 android */
    private class Advertised(val android: String) : Backend by DemoBackend(Dispatchers.Unconfined) {
        override val isDemo = false

        override fun list(): List<PeerListing> =
            DemoBackend(Dispatchers.Unconfined).list().map { it.copy(status = HostStatus.fromJson(mapOf("v" to 1L, "android" to android), 0.0, 0.0)) }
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

    /** 底下几页的路径：推进去、返回、再点一下标签回到最上面；转场时又点了一次同一个账号，不再推一份（不然要返回两次） */
    @Test
    fun pagesArePushedOnce() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val model = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
            val a = PageRoute.Account(AccountRef("p1", "a"))
            model.push(AppTab.Overview, a)
            model.push(AppTab.Overview, a)
            assertEquals(listOf<PageRoute>(a), model.state.value.path(AppTab.Overview))
            model.push(AppTab.Overview, a.copy(cost = true))
            model.push(AppTab.Cost, PageRoute.CostSessions)
            assertEquals(2, model.state.value.path(AppTab.Overview).size)
            model.pop(AppTab.Overview)
            assertEquals(listOf<PageRoute>(a), model.state.value.path(AppTab.Overview))
            model.popToRoot(AppTab.Overview)
            assertEquals(emptyList<PageRoute>(), model.state.value.path(AppTab.Overview))
            assertEquals("别的页各记各的", listOf<PageRoute>(PageRoute.CostSessions), model.state.value.path(AppTab.Cost))
        } finally {
            main.close()
        }
    }

    /** 电脑说 App 有新版本：会话列表上面提示，点了「以后再说」记下来（重开 App 不再提示这一个，设置的「关于」里照样说），有更新的再提示 */
    @Test
    fun appUpdateIsShownUntilDismissed() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Advertised("3.10.0") }, "我的 Android 手机", main, appVersion = "3.9.5")
            assertNull("还没查到", model.state.value.appUpdate)
            runBlocking(main) { model.fetch() }
            assertEquals("3.10.0", model.state.value.appUpdateBanner)
            runBlocking(main) { model.dismissAppUpdate() }
            assertEquals("3.10.0", prefs.get("appUpdateSeen"))
            assertEquals(Pair("3.10.0", null as String?), model.state.value.let { it.appUpdate to it.appUpdateBanner })
            val again = AppModel(prefs, { Advertised("3.10.0") }, "我的 Android 手机", main, appVersion = "3.9.5")
            runBlocking(main) { again.fetch() }
            assertEquals(Pair("3.10.0", null as String?), again.state.value.let { it.appUpdate to it.appUpdateBanner })
            val newer = AppModel(prefs, { Advertised("3.11.0") }, "我的 Android 手机", main, appVersion = "3.9.5")
            runBlocking(main) { newer.fetch() }
            assertEquals("有更新的再提示", "3.11.0", newer.state.value.appUpdateBanner)
            val current = AppModel(MemPrefs(), { Advertised("3.10.0") }, "我的 Android 手机", main, appVersion = "3.10.0")
            runBlocking(main) { current.fetch() }
            assertNull("已经是这一版", current.state.value.appUpdate)

            val demoPrefs = MemPrefs()
            val demo = AppModel(demoPrefs, { Advertised("3.10.0") }, "我的 Android 手机", main, appVersion = "3.9.5")
            runBlocking(main) {
                demo.enterDemo()
                demo.fetch()
            }
            assertNull("演示的电脑不说新版本", demo.state.value.appUpdate)
            runBlocking(main) { demo.showAppUpdate("3.10.0") }
            runBlocking(main) { demo.dismissAppUpdate() }
            assertNull("演示的不写进设置", demoPrefs.get("appUpdateSeen"))
            assertNull(demo.state.value.appUpdateBanner)
        } finally {
            main.close()
        }
    }
}
