package com.cca.remote

import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SwarmReply
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.CostSessionOrder
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.PageRoute
import com.cca.remote.model.SessionsMode
import com.cca.remote.model.TerminalLink
import com.cca.remote.model.settled
import com.cca.remote.ui.Texts
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** AppModel 里配对的几步（界面的线程换成一条普通的线程） */
class AppModelTest {
    private val link = "cca-remote://pair?v=1&u=https%3A%2F%2Fexample.com&p=sha256%2F%2F" + "A".repeat(43) + "%3D" +
        "&c=ABCD-EFGH-JKMN-PQRS&n=box"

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

        override fun launch(
            peer: Peer,
            launcher: HostLauncher,
            template: LaunchTemplate,
            account: LaunchAccount?,
            dir: String?,
            cols: Int,
            rows: Int,
            line: String?,
            review: Boolean,
            grant: String?,
        ): LaunchResult = throw AssertionError("没远程启动")

        override fun projects(peer: Peer, launcher: HostLauncher): ProjectsResult = throw AssertionError("没问能选哪些项目")

        override fun resume(peer: Peer, launcher: HostLauncher, session: String, account: String?, cols: Int, rows: Int, review: Boolean, grant: String?): LaunchResult =
            throw AssertionError("没续接会话")

        override fun manage(peer: Peer, launcher: HostLauncher, op: ManageOp): ManageResult = throw AssertionError("没远程管理")

        override fun swarm(peer: Peer, launcher: HostLauncher, op: ManageOp): SwarmReply = throw AssertionError("没要看板")

        override fun sharing(peer: Peer, launcher: HostLauncher, op: ManageOp): ShareReply = throw AssertionError("没共享")

        override fun schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk): ScheduleReply = throw AssertionError("没安排定时任务")

        override fun rename(peer: Peer, session: RemoteSession, alias: String): RenameResult = throw AssertionError("没起别名")
    }

    /**
     * 给会话起别名：请电脑改（演示的电脑照宿主那样整理：空白并成一个），改好了提示、过一会儿再查一次列表，列表里是新的别名；去掉别名时说
     * 原来的名字；改不了的（只看的）不请
     */
    @Test
    fun renamingASession() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val model = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            val s = model.state.value
            val p = s.peers.first()
            // 远程启动的那个（演示里起了别名「部署排查」）：接得上、改得了名
            val one = s.listings.getValue(p.pid).sessions.first { it.attachable && it.info.canRename }
            runBlocking(main) { model.rename(one, p, "  修   登录超时 ") }
            assertTrue("等着回话", one.sid in model.state.value.renamingSessions)
            eventually("改好了的提示") { model.state.value.toast?.text?.takeIf { it == "已改名为「修 登录超时」" } }
            assertFalse(one.sid in model.state.value.renamingSessions)
            eventually("列表里是新的别名") {
                model.state.value.listings.getValue(p.pid).sessions.firstOrNull { it.sid == one.sid && it.info.alias == "修 登录超时" }
            }
            val named = model.state.value.listings.getValue(p.pid).sessions.first { it.sid == one.sid }
            runBlocking(main) { model.rename(named, p, "") }
            eventually("去掉了的提示") { model.state.value.toast?.text?.takeIf { it.startsWith("已去掉「") && it.endsWith("」的别名") } }
            // 只看的会话改不了：不请
            val viewOnly = model.state.value.listings.values.flatMap { it.sessions }.first { it.info.viewOnly }
            runBlocking(main) { model.rename(viewOnly, p, "x") }
            assertTrue(model.state.value.renamingSessions.isEmpty())
        } finally {
            main.close()
        }
    }

    /** 「会话与评审」页看用量还是评审导图：记在设置里（键和 iPhone 一样），重开 App 还是它；默认用量；进演示模式不变 */
    @Test
    fun sessionsModeIsKept() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            assertEquals(SessionsMode.Usage, model.state.value.sessionsMode)
            runBlocking(main) { model.setSessionsMode(SessionsMode.Map) }
            assertEquals(SessionsMode.Map, model.state.value.sessionsMode)
            assertEquals("map", prefs.get("sessionsMode"))
            assertEquals(SessionsMode.Map, AppModel(prefs, { Listed() }, "我的 Android 手机", main).state.value.sessionsMode)
            assertEquals("认不出的照默认", SessionsMode.Usage, SessionsMode.of("graph"))
            runBlocking(main) { model.enterDemo() }
            assertEquals(SessionsMode.Map, model.state.value.sessionsMode)
        } finally {
            main.close()
        }
    }

    /** 会话用量按时间还是按金额：记在设置里，重开 App 还是它；默认按时间 */
    @Test
    fun costSessionOrderIsKept() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            assertEquals(CostSessionOrder.Time, model.state.value.costSessionOrder)
            runBlocking(main) { model.setCostSessionOrder(CostSessionOrder.Usd) }
            assertEquals(CostSessionOrder.Usd, model.state.value.costSessionOrder)
            assertEquals(CostSessionOrder.Usd, AppModel(prefs, { Listed() }, "我的 Android 手机", main).state.value.costSessionOrder)
            assertEquals("认不出的照默认", CostSessionOrder.Time, CostSessionOrder.of("cost"))
        } finally {
            main.close()
        }
    }

    /** 「一直显示按键条」（终端的菜单里）：默认开着；关掉了记在设置里，重开 App 还是关着 */
    @Test
    fun keysPinnedIsKept() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            assertTrue("默认开着", model.state.value.keysPinned)
            runBlocking(main) { model.setKeysPinned(false) }
            assertFalse(model.state.value.keysPinned)
            assertEquals("0", prefs.get(AppModel.KEYS_PINNED))
            assertFalse("记着", AppModel(prefs, { Listed() }, "我的 Android 手机", main).state.value.keysPinned)
            runBlocking(main) { model.setKeysPinned(true) }
            assertTrue(AppModel(prefs, { Listed() }, "我的 Android 手机", main).state.value.keysPinned)
        } finally {
            main.close()
        }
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

    /** 终端交给 AppModel 的两样（present 接上的）：贴图片的结果，贴上了不说、没贴上的底下说为什么；键送不到程序时的 Ctrl+C 关掉这个终端 */
    @Test
    fun pasteResultsAndCtrlC() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val b = Linked()
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            val s = model.state.value
            val p = s.peers.first()
            val one = s.listings.getValue(p.pid).sessions.first { it.attachable }
            val t = runBlocking(main) {
                model.attach(one, p, readOnly = true)
                val t = model.state.value.terminal ?: throw AssertionError("没打开终端")
                t.sized(80, 24)
                t
            }
            runBlocking(main) { t.onPasted?.invoke(ImagePaste.Pasted) ?: throw AssertionError("没接上贴图片的结果") }
            assertNull("贴上了不说", model.state.value.toast)
            runBlocking(main) { t.onPasted?.invoke(ImagePaste.Big) }
            assertEquals(Texts.pasteFailure(ImagePaste.Big), model.state.value.toast?.text)
            runBlocking(main) { t.onCtrlC?.invoke() ?: throw AssertionError("没接上 Ctrl+C") }
            assertNull("Ctrl+C 关掉了只看的终端", model.state.value.terminal)
            assertEquals("detach", b.links.made.single().calls.last())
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

    /** 换前两个不在协作里的会话（一次协作的几行是一块，挪也是一起挪：AppModel.sessionBlocks） */
    private fun swapSolo(all: List<RemoteSession>): List<String> {
        val ids = all.map { it.sid }.toMutableList()
        val solo = all.filter { it.info.swarm == null }.map { it.sid }
        // 先记下两个的位置再换（换了一个再 indexOf 会找到刚写进去的那个，又换回来）
        val (i, j) = ids.indexOf(solo[0]) to ids.indexOf(solo[1])
        ids[i] = solo[1]
        ids[j] = solo[0]
        return ids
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
            // 四个自己的（其中一个 Codex 的会话有评审的意见等着定：DemoReview），一次协作（领队、两个队员）
            assertEquals(7, ids.size)
            runBlocking(main) { model.moveSessions(l, ids) }
            assertNull("没挪动的不记", prefs.get("sessionOrder"))
            val next = swapSolo(s.sessions(l))
            assertNotEquals(ids, next)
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
            val dn = swapSolo(d.sessions(dl))
            assertNotEquals(d.sessions(dl).map { it.sid }, dn)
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

    /**
     * 演示的数据，当成真的；查列表等 gate 放行（像刚打开时网络慢：用户在等列表的那几秒里先点了别的），头一次查到的列表里还没有 hidden
     * 这个会话（宿主还没放上来）：接回它的要再等一轮
     */
    private class Gated(val hidden: String) : Backend by DemoBackend(Dispatchers.Unconfined) {
        override val isDemo = false
        val listing = CountDownLatch(1)
        val gate = CountDownLatch(1)

        @Volatile
        private var lists = 0

        override fun list(): List<PeerListing> {
            listing.countDown()
            gate.await(5, TimeUnit.SECONDS)
            val all = DemoBackend(Dispatchers.Unconfined).list()
            return if (lists++ > 0) all else all.map { l -> l.copy(sessions = l.sessions.filter { it.sid != hidden }) }
        }
    }

    private fun <T> eventually(what: String, get: () -> T?): T {
        val end = System.nanoTime() + 5_000_000_000
        while (System.nanoTime() < end) {
            get()?.let { return it }
            Thread.sleep(20)
        }
        throw AssertionError(what)
    }

    /** 接得上的会话（演示的各台电脑上的：头一个能操作，第二个只让看） */
    private fun attachable(model: AppModel, main: CoroutineDispatcher): List<Pair<Peer, RemoteSession>> =
        runBlocking(main) {
            model.fetch()
            val s = model.state.value
            s.peers.flatMap { p -> s.listings.getValue(p.pid).sessions.filter { it.attachable }.map { p to it } }
        }

    /**
     * 被系统关掉以后再打开（MainActivity 记的 viewedTerminalMark，iPhone 的 @SceneStorage）：记的是「配对 会话 只看」，没在看终端、演示模式里是空的；
     * 新的进程照它接回（接法也一样），只在打开以后头一次接
     */
    @Test
    fun restoresTheViewedTerminalOnce() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val model = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
            val (p, one) = attachable(model, main).first()
            assertEquals("没在看终端", "", model.viewedTerminalMark)
            runBlocking(main) { model.attach(one, p, readOnly = true) }
            val mark = model.viewedTerminalMark
            assertEquals(p.pid + " " + one.sid + " 1", mark)
            runBlocking(main) { model.leaveTerminal() }
            assertEquals("返回以后", "", model.viewedTerminalMark)
            val demo = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { demo.enterDemo() }
            val (dp, ds) = attachable(demo, main).first()
            runBlocking(main) { demo.attach(ds, dp, readOnly = false) }
            assertTrue(demo.state.value.viewingTerminal)
            assertEquals("演示模式里不记", "", demo.viewedTerminalMark)

            val again = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { again.restore(mark) }
            val t = eventually("没接回") { again.state.value.terminal }
            assertEquals(one.sid, t.session.sid)
            assertTrue("照原来的接法：只看", t.readOnly)
            runBlocking(main) {
                again.leaveTerminal()
                again.restore(mark)
            }
            Thread.sleep(1_500)
            assertNull("只在打开以后头一次接", again.state.value.terminal)
            for (bad in listOf("", p.pid, p.pid + " " + one.sid)) {
                val m = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
                runBlocking(main) { m.restore(bad) }
                Thread.sleep(300)
                assertNull("记的不全：「$bad」", m.state.value.terminal)
            }
        } finally {
            main.close()
        }
    }

    /**
     * 等列表的那几秒里用户自己打开了别的：点了小组件（总览）、点了另一个会话的通知、点了列表里的另一个会话，照用户点的，记着的那个晚到了
     * 也不换掉它；先点了通知再到前台（restore 晚到）的不接（iPhone 也这样）
     */
    @Test
    fun restoreYieldsToTheUser() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val sessions = attachable(AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main), main)
            assertTrue("演示的数据里要有两个接得上的会话", sessions.size >= 2)
            val (p, one) = sessions[0]
            val (q, two) = sessions[1]
            val mark = p.pid + " " + one.sid + " 0"
            val opens = listOf<(AppModel) -> Unit>(
                { it.open("cca-remote://overview?t=claude") },
                { it.reopen(q.pid, two.sid, false) },
                { m -> m.attach(m.state.value.listings.getValue(q.pid).sessions.first { it.sid == two.sid }, q, false) },
            )
            for ((i, open) in opens.withIndex()) {
                val b = Gated(hidden = one.sid)
                val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
                runBlocking(main) { model.restore(mark) }
                assertTrue(b.listing.await(5, TimeUnit.SECONDS))
                if (i == 2) {
                    // 点列表里的会话：头一次查到列表以后（记着的那个还没列出来，接回它的在等下一轮）
                    b.gate.countDown()
                    eventually("列表没查到") { model.state.value.listings[q.pid]?.sessions?.firstOrNull { it.sid == two.sid } }
                }
                runBlocking(main) { open(model) }
                b.gate.countDown()
                Thread.sleep(1_500)
                val s = model.state.value
                if (i == 0) {
                    assertNull("点了小组件：不接回", s.terminal)
                    assertEquals(AppTab.Overview, s.tab)
                } else {
                    assertEquals("第 $i 种：照用户点的", two.sid, eventually("没接上用户点的") { model.state.value.terminal }.session.sid)
                    Thread.sleep(1_500)
                    assertEquals("第 $i 种：记着的晚到了也不换", listOf(two.sid), model.state.value.terminals.map { it.session.sid })
                }
            }
            val model = AppModel(MemPrefs(), { Listed() }, "我的 Android 手机", main)
            runBlocking(main) {
                model.reopen(q.pid, two.sid, false)
                model.restore(mark)
            }
            assertEquals(two.sid, eventually("没接上点的通知") { model.state.value.terminal }.session.sid)
            Thread.sleep(1_500)
            assertEquals("先点了通知：不接回", listOf(two.sid), model.state.value.terminals.map { it.session.sid })
        } finally {
            main.close()
        }
    }
}
