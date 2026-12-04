package com.cca.remote

import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.SessionInfo
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.KeyCommand
import com.cca.remote.model.Pusher
import com.cca.remote.model.TerminalLink
import com.cca.remote.model.TerminalSession
import com.cca.remote.ui.DeckFrame
import com.cca.remote.ui.DeckLayout
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExecutorCoroutineDispatcher
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.Executors

/** 平板的分栏（AppState.wide）：几格怎么放、换、断开，换页、变宽变窄、全屏（照 iPad 的 AppModel） */
class DeckTest {
    /** 演示的数据，接入的是 FakeLink：按会话记着（同一个会话先后接的几个） */
    private class Linked : Backend by DemoBackend(Dispatchers.Unconfined) {
        override val isDemo = false
        val links = HashMap<String, MutableList<FakeLink>>()

        override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
            FakeLink(cols, rows, readOnly, fresh).also { links.getOrPut(session.sid) { ArrayList() } += it }
    }

    private val main: ExecutorCoroutineDispatcher = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
    private val b = Linked()
    private val prefs = MemPrefs()
    private val model = AppModel(prefs, { b }, "我的 Android 手机", main)
    private lateinit var peer: Peer

    @After
    fun done() = main.close()

    private fun <T> onMain(block: suspend () -> T): T = runBlocking(main) { block() }

    private fun setUp(wide: Boolean = true) = onMain {
        model.fetch()
        peer = model.state.value.peers.first()
        model.setWide(wide)
    }

    private fun session(n: Int, viewOnly: Boolean = false) =
        RemoteSession(n.toString().repeat(32), SessionInfo(peer.name, "claude", "账号 " + n, "~/srv/" + n, 0.0, viewOnly), true, 0)

    /** 接入，排好版（接上了才有 FakeLink） */
    private fun open(s: RemoteSession, readOnly: Boolean = false): TerminalSession = onMain {
        model.attach(s, peer, readOnly)
        val t = model.state.value.terminal ?: throw AssertionError("没打开终端")
        t.sized(80, 24)
        t
    }

    /** 这个终端断开了（它接的那一个最后是 detach） */
    private fun detached(t: TerminalSession) = b.links.getValue(t.session.sid).first { it.readOnly == t.readOnly }.calls.lastOrNull() == "detach"

    private fun shown() = model.state.value.terminals.map { it.session.sid.take(1) }

    @Test
    fun fillsTheDeckThenReplacesTheCellInUse() {
        setUp()
        val a = open(session(1))
        val c = open(session(2))
        assertEquals("没满接在后面", listOf("1", "2"), shown())
        assertSame("后接的是正在用的", c, model.state.value.terminal)
        val d = open(session(3))
        assertEquals("满了换掉正在用的那一格", listOf("1", "3"), shown())
        assertTrue("换下来的断开", detached(c))
        onMain { model.focus(a) }
        assertSame(a, model.state.value.terminal)
        open(session(4))
        assertEquals(listOf("4", "3"), shown())
        assertTrue(detached(a))
        assertFalse(detached(d))
        assertEquals("都在「远程会话」页", AppTab.Sessions, model.state.value.tab)
    }

    @Test
    fun anOpenSessionIsShownAgainOrReplacedInPlace() {
        setUp()
        val a = open(session(1))
        open(session(2))
        val again = open(session(1))
        assertSame("同一个会话、同一种接法：换过去，不再接一次", a, again)
        assertEquals(listOf("1", "2"), shown())
        val v = open(session(1), readOnly = true)
        assertTrue(v.readOnly)
        assertEquals("换一种接法：原地换上", listOf("1", "2"), shown())
        assertSame(v, model.state.value.terminals.first())
        assertTrue("原来的断开", detached(a))
        assertFalse(detached(v))
    }

    /** 两格对调位置（按住标题栏拖到另一格上、菜单里的「往前挪一格」「往后挪一格」）：正在用的那一格照旧，都不重新接；到头了不动；窄的时候没得换 */
    @Test
    fun swappingCells() {
        setUp()
        onMain { model.setDeckCells(4) }
        val a = open(session(1))
        val c = open(session(2))
        val d = open(session(3))
        onMain { model.swapTerminals(a, d) }
        assertEquals(listOf("3", "2", "1"), shown())
        assertSame("正在用的照旧", d, model.state.value.terminal)
        onMain { model.stepTerminal(c, -1) }
        assertEquals(listOf("2", "3", "1"), shown())
        onMain { model.stepTerminal(c, -1) }
        assertEquals("到头了不动", listOf("2", "3", "1"), shown())
        onMain { model.stepTerminal(a, 1) }
        assertEquals(listOf("2", "3", "1"), shown())
        onMain { model.swapTerminals(a, a) }
        assertEquals(listOf("2", "3", "1"), shown())
        assertTrue("都没重新接", b.links.values.all { it.size == 1 } && listOf(a, c, d).none { detached(it) })
        // 推送登记的那几个会话照编号排：换位置不用重新登记
        assertEquals(mapOf(peer.server.url to listOf("1", "2", "3").map { it.repeat(32) }), Pusher.openOf(model.state.value))
        onMain { model.setWide(false) }
        val only = model.state.value.terminals.single()
        onMain { model.swapTerminals(only, only) }
        assertEquals(1, model.state.value.terminals.size)
    }

    @Test
    fun cyclingWrapsAroundOnlyWhenWide() {
        setUp()
        onMain { model.setDeckCells(4) }
        val a = open(session(1))
        val c = open(session(2))
        val d = open(session(3))
        assertTrue(model.state.value.canCycleTerminals)
        // 快捷键（KeyCommand）经 AppModel.run
        onMain { model.run(KeyCommand.NextTerminal) }
        assertSame("到头了转回来", a, model.state.value.terminal)
        onMain { model.run(KeyCommand.PreviousTerminal) }
        assertSame(d, model.state.value.terminal)
        onMain { model.cycleTerminals(-1) }
        assertSame(c, model.state.value.terminal)
        onMain { model.run(KeyCommand.FullScreen) }
        assertTrue(model.state.value.terminalFullScreenShown)
        onMain { model.run(KeyCommand.FullScreen) }
        assertFalse(model.state.value.terminalFullScreen)
        // 变窄：只留正在用的那一格，没得换
        onMain { model.setWide(false) }
        assertEquals(listOf("2"), shown())
        assertTrue(detached(a) && detached(d))
        assertFalse(model.state.value.canCycleTerminals)
        onMain { model.cycleTerminals(1) }
        assertSame(c, model.state.value.terminal)
    }

    @Test
    fun fewerCellsKeepTheOneInUseAndAreRemembered() {
        setUp()
        onMain { model.setDeckCells(4) }
        val a = open(session(1))
        val c = open(session(2))
        val d = open(session(3))
        val e = open(session(4))
        onMain { model.focus(d) }
        onMain { model.setDeckCells(2) }
        assertEquals("留下前面的和正在用的那一格", listOf("1", "3"), shown())
        assertTrue(detached(c) && detached(e))
        assertFalse(detached(a) || detached(d))
        assertEquals("2", prefs.get(AppModel.DECK_CELLS))
        onMain { model.setDeckCells(3) }
        assertEquals("只能选 1、2、4", 2, model.state.value.deckCells)
        onMain { model.setDeckCells(4) }
        assertEquals("记着", 4, AppModel(prefs, { b }, "我的 Android 手机", main).state.value.deckCells)
        prefs.set(AppModel.DECK_CELLS, "3")
        assertEquals("记着的不对照默认", 2, AppModel(prefs, { b }, "我的 Android 手机", main).state.value.deckCells)
    }

    @Test
    fun otherPagesDetachAndClosingMovesTheFocus() {
        setUp()
        val a = open(session(1))
        val c = open(session(2))
        onMain { model.closeTerminal(c) }
        assertEquals(listOf("1"), shown())
        assertSame("正在用的断开了：换成剩下的头一格", a, model.state.value.terminal)
        open(session(2))
        onMain { model.setTerminalFullScreen(true) }
        assertTrue(model.state.value.terminalFullScreenShown)
        onMain { model.run(KeyCommand.Overview) }
        assertEquals(AppTab.Overview, model.state.value.tab)
        assertTrue("换到别的页都断开", model.state.value.terminals.isEmpty())
        assertNull(model.state.value.terminal)
        assertFalse("没在看终端：退出全屏", model.state.value.terminalFullScreen)
        // 从别的页接入的也放进「远程会话」右边
        open(session(3))
        assertEquals(AppTab.Sessions, model.state.value.tab)
        assertTrue(model.state.value.viewingTerminal)
        // 平板分栏时没有「返回」
        onMain { model.leaveTerminal() }
        assertEquals(listOf("3"), shown())
    }

    @Test
    fun wideningMovesTheShownTerminalIntoTheDeck() {
        setUp(wide = false)
        onMain { model.setTab(AppTab.Overview) }
        val a = open(session(1))
        assertEquals("手机上盖在上面，不换页", AppTab.Overview, model.state.value.tab)
        open(session(2))
        assertEquals("手机上只接着显示着的那一个", listOf("2"), shown())
        assertTrue(detached(a))
        onMain { model.setWide(true) }
        assertEquals(AppTab.Sessions, model.state.value.tab)
        assertEquals(listOf("2"), shown())
        // 手机上换页就断开（接着键盘时的快捷键）
        onMain { model.setWide(false) }
        onMain { model.setTab(AppTab.Stats) }
        assertTrue(model.state.value.terminals.isEmpty())
    }

    @Test
    fun pushCoversEveryShownTerminal() {
        setUp()
        open(session(1))
        open(session(2))
        assertEquals(mapOf(peer.server.url to listOf("1".repeat(32), "2".repeat(32))), Pusher.openOf(model.state.value))
    }

    @Test
    fun layoutLikeTheIpad() {
        assertEquals(emptyList<DeckFrame>(), DeckLayout.frames(0, 800f, 600f, 8f))
        assertEquals(listOf(DeckFrame(0f, 0f, 800f, 600f)), DeckLayout.frames(1, 800f, 600f, 8f))
        // 横着：左右并排；竖着的窄长条：上下
        assertEquals(listOf(DeckFrame(0f, 0f, 396f, 600f), DeckFrame(404f, 0f, 396f, 600f)), DeckLayout.frames(2, 800f, 600f, 8f))
        assertEquals(listOf(DeckFrame(0f, 0f, 600f, 396f), DeckFrame(0f, 404f, 600f, 396f)), DeckLayout.frames(2, 600f, 800f, 8f))
        // 三个：左边一个、右边上下两个；竖着时上面两个、下面一个通栏
        assertEquals(
            listOf(DeckFrame(0f, 0f, 396f, 600f), DeckFrame(404f, 0f, 396f, 296f), DeckFrame(404f, 304f, 396f, 296f)),
            DeckLayout.frames(3, 800f, 600f, 8f),
        )
        assertEquals(
            listOf(DeckFrame(0f, 0f, 296f, 396f), DeckFrame(304f, 0f, 296f, 396f), DeckFrame(0f, 404f, 600f, 396f)),
            DeckLayout.frames(3, 600f, 800f, 8f),
        )
        val four = DeckLayout.frames(4, 800f, 600f, 8f)
        assertEquals(listOf(0f to 0f, 404f to 0f, 0f to 304f, 404f to 304f), four.map { it.x to it.y })
        // 右上角的那一格：全屏时「退出全屏」放在它上面
        assertEquals(0, DeckLayout.topTrailing(DeckLayout.frames(1, 800f, 600f, 8f)))
        assertEquals(1, DeckLayout.topTrailing(DeckLayout.frames(2, 800f, 600f, 8f)))
        assertEquals(0, DeckLayout.topTrailing(DeckLayout.frames(2, 600f, 800f, 8f)))
        assertEquals(1, DeckLayout.topTrailing(DeckLayout.frames(3, 600f, 800f, 8f)))
        assertEquals(1, DeckLayout.topTrailing(four))
        assertNull(DeckLayout.topTrailing(emptyList()))
    }

    /** 拖到哪一格（DeckLayout.at：两格对调时找手指下面那一格）：格子里是那一格（左上边沿算、右下边沿不算），缝里、外面不算 */
    @Test
    fun whereADropLands() {
        val one = DeckLayout.frames(1, 800f, 600f, 8f)
        assertEquals(0, DeckLayout.at(one, 0f, 0f))
        assertEquals(0, DeckLayout.at(one, 400f, 300f))
        assertNull(DeckLayout.at(one, 800f, 300f))
        assertNull(DeckLayout.at(one, -1f, 300f))
        // 左右两格：[0, 396)、[404, 800)，中间 8 的缝
        val two = DeckLayout.frames(2, 800f, 600f, 8f)
        assertEquals(0, DeckLayout.at(two, 198f, 300f))
        assertEquals(1, DeckLayout.at(two, 602f, 300f))
        assertEquals(1, DeckLayout.at(two, 404f, 0f))
        assertNull(DeckLayout.at(two, 396f, 0f))
        assertNull(DeckLayout.at(two, 400f, 300f))
        // 竖着：上下两格
        val tall = DeckLayout.frames(2, 600f, 800f, 8f)
        assertEquals(1, DeckLayout.at(tall, 300f, 602f))
        assertNull(DeckLayout.at(tall, 300f, 400f))
        // 三个：左边一个、右边上下两个
        val three = DeckLayout.frames(3, 800f, 600f, 8f)
        assertEquals(listOf(0, 1, 2), listOf(DeckLayout.at(three, 100f, 500f), DeckLayout.at(three, 600f, 100f), DeckLayout.at(three, 600f, 500f)))
        assertNull(DeckLayout.at(three, 600f, 300f))
        val four = DeckLayout.frames(4, 800f, 600f, 8f)
        assertEquals(listOf(0, 1, 2, 3), four.map { f -> DeckLayout.at(four, f.x + f.w / 2, f.y + f.h / 2) })
        assertNull(DeckLayout.at(four, 400f, 300f))
        assertNull(DeckLayout.at(four, 900f, 100f))
        assertNull(DeckLayout.at(emptyList(), 0f, 0f))
    }
}
