package com.cca.remote

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AccountFlag
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AliasResetTeam
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.TerminalGrid
import com.cca.remote.model.TerminalLink
import com.cca.remote.model.Toast
import com.cca.remote.model.lineLength
import com.cca.remote.model.openingLine
import com.cca.remote.model.sameAccount
import com.cca.remote.ui.LaunchSheet
import com.cca.remote.ui.MachineMenu
import com.cca.remote.ui.Texts
import com.cca.remote.ui.UsageSection
import com.cca.remote.ui.aliasTeamOption
import com.cca.remote.ui.aliasTeamsMessage
import com.cca.remote.ui.launchFailure
import com.cca.remote.ui.launchUnreached
import com.cca.remote.ui.manageDone
import com.cca.remote.ui.manageFailure
import com.cca.remote.ui.manageUnreached
import com.cca.remote.ui.moodLineText
import com.cca.remote.ui.templateTool
import com.cca.remote.ui.toolName
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * 新建会话（远程启动）、远程管理：那一页的几句话、菜单里放不放哪几项、开场白和新会话的大小怎么算，AppModel 里请电脑做、先问、做完说的
 * 那几步（演示的两台电脑当成真的：DemoBackend 和真的启动器一样回话、先问，接入的是 FakeLink）
 */
class LaunchManageTest {
    private val now = nowEpoch()

    /**
     * 演示的数据，当成真的：接入的是 FakeLink；refuse 不是 null 时启动器照它回（不起），回之前等 gate 开门（查「正在启动」的那一刻用）。
     * asked：请起的那几次的列、行、开场白
     */
    private class Hosted(
        val links: Links = Links(),
        val refuse: LaunchResult? = null,
        val gate: CountDownLatch = CountDownLatch(0),
        val demo: DemoBackend = DemoBackend(Dispatchers.Unconfined),
    ) : Backend by demo {
        override val isDemo = false
        val asked = ArrayList<Triple<Int, Int, String?>>()

        override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
            links.link(peer, session, cols, rows, readOnly, fresh)

        override fun launch(peer: Peer, launcher: HostLauncher, template: LaunchTemplate, account: LaunchAccount?, cols: Int, rows: Int, line: String?): LaunchResult {
            synchronized(asked) { asked += Triple(cols, rows, line) }
            if (refuse == null) return demo.launch(peer, launcher, template, account, cols, rows, line)
            gate.await(10, TimeUnit.SECONDS)
            return refuse
        }
    }

    /** 演示的两台电脑查一次的样子（不经 AppModel；演示的查一次要等一会儿，用到的测试才查） */
    private val state: AppState by lazy {
        DemoBackend(Dispatchers.Unconfined).let { b ->
            AppState(peers = b.peers(), listings = b.list().associateBy { it.peer.pid }, fetchedAt = now)
        }
    }

    /** 等到 get 回的不是 null（最多 10 秒） */
    private fun <T> waitFor(what: String, get: () -> T?): T {
        val end = System.nanoTime() + 10_000_000_000
        while (System.nanoTime() < end) {
            get()?.let { return it }
            Thread.sleep(20)
        }
        throw AssertionError("等不到：" + what)
    }

    /** 一个查过一次列表的 AppModel（界面的线程换成一条普通的线程 main），做完关掉那条线程 */
    private fun withModel(b: Backend, body: (AppModel, CoroutineDispatcher) -> Unit) {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            body(model, main)
        } finally {
            main.close()
        }
    }

    @Test
    fun openingLines() {
        assertNull(openingLine(""))
        assertNull("只有空白、换行的不带", openingLine(" \n\t "))
        assertEquals("先看看 为什么失败", openingLine("  先看看\n为什么失败 "))
        assertEquals("a b", openingLine("a\tb"))
        // 按码位算（和 LaunchAsk.lineMax 一样）：表情是一个字
        assertEquals(3, lineLength("好😀a"))
        assertTrue(LaunchAsk.lineOK("好".repeat(LaunchAsk.lineMax)))
        assertFalse(LaunchAsk.lineOK("好".repeat(LaunchAsk.lineMax + 1)))
    }

    @Test
    fun launchSize() {
        val prefs = MemPrefs()
        val g = TerminalGrid(prefs)
        assertEquals("还没告诉过", 80 to 24, g.forLaunch)
        // 360×740 的窗口、一格 8.4×16.8：宽放得下 42 列；高去掉顶上那一栏放得下 40 行，只算一半（键盘占掉下面一半）
        g.guess = TerminalGrid.guessOf(360f, 740f, 8.4f, 16.8f)
        assertEquals(42 to 20, g.forLaunch)
        assertEquals(80 to 24, TerminalGrid.guessOf(360f, 740f, 0f, 16.8f))
        // 在会话里打过字的照那时的大小（记在设置里，键和 iPhone 的一样）
        g.remember(57, 30)
        assertEquals("57,30", prefs.get(TerminalGrid.KEY))
        assertEquals(57 to 30, g.forLaunch)
        // 夹到启动器认的范围里；记坏了的照屏幕算
        g.remember(1000, 2)
        assertEquals(LaunchAsk.cols.last to LaunchAsk.rows.first, g.forLaunch)
        prefs.set(TerminalGrid.KEY, "x")
        assertEquals(42 to 20, g.forLaunch)
    }

    @Test
    fun launchSheetNotes() {
        val m = "工作室的 Mac mini"
        val a = LaunchAccount("ab".repeat(8), "claude", "工作")
        assertEquals("正在「" + m + "」上启动会话（最多等 20 秒）。关闭这一页也会继续，启动后会打开它的终端", LaunchSheet.barNote(m, true, a, listOf(a), true, true))
        assertEquals("用「工作」在「" + m + "」上启动新会话，启动后会打开它的终端", LaunchSheet.barNote(m, false, a, listOf(a), true, true))
        assertEquals("选择用哪个账号启动", LaunchSheet.barNote(m, false, null, listOf(a), true, true))
        assertEquals("选择一个模板", LaunchSheet.barNote(m, false, null, null, false, true))
        val plain = "在「" + m + "」上启动新会话，启动后会打开它的终端"
        assertEquals(plain, LaunchSheet.barNote(m, false, null, null, true, true))
        assertEquals("没有能挑的账号", plain, LaunchSheet.barNote(m, false, null, emptyList(), true, true))
        assertEquals("会话启动后作为第一句话发给 Claude Code。最多 500 个字，换行会替换为空格", LaunchSheet.lineNote("", "claude"))
        assertEquals("会话启动后作为第一句话发给 Codex。最多 500 个字，换行会替换为空格", LaunchSheet.lineNote("好".repeat(500), "codex"))
        assertEquals("两头的空白不算", "太长了：501 个字（最多 500 个）", LaunchSheet.lineNote(" " + "好".repeat(501) + "\n", "codex"))
    }

    @Test
    fun templatesAndAccounts() {
        val p = state.peers.first()
        val st = state.status(p) ?: throw AssertionError("没放上来账号")
        val info = state.launcher(p)?.info ?: throw AssertionError("没有启动器")
        val notes = info.templates.first { it.name == "整理笔记" }
        // 模板自己定了账号的照账号摘要找头像；起的时候挑账号的没有
        assertEquals("个人", LaunchSheet.templateAccount(notes, st.accounts)?.name)
        assertNull(LaunchSheet.templateAccount(info.templates.first(), st.accounts))
        assertEquals("Codex · 个人", Texts.templateTool(notes))
        assertEquals("Codex", Texts.templateTool(notes, withAccount = false))
        // 能挑的账号：编号对得上的（第三方 API 账号没有摘要）、对不上照摘要找的，都是「账号」页里的那一个
        val picks = info.accountsFor(info.templates.first()) ?: throw AssertionError("要挑账号")
        assertEquals(listOf("工作", "备用", "API"), picks.map { it.name })
        for (x in picks) assertEquals(x.name, LaunchSheet.statusOf(x, st.accounts)?.name)
        val work = st.accounts.first { it.name == "工作" }
        assertTrue(sameAccount(LaunchAccount("cd".repeat(8), "claude", "工作", work.aid), work))
        assertFalse(sameAccount(LaunchAccount("cd".repeat(8), "claude", "工作"), work))
        assertEquals("工作", LaunchSheet.statusOf(LaunchAccount("cd".repeat(8), "claude", "x", work.aid), st.accounts)?.name)
        assertNull(LaunchSheet.statusOf(LaunchAccount("cd".repeat(8), "claude", "x"), st.accounts))
        // 账号页里的「新建会话」：只列用得了这个账号的模板
        assertEquals(listOf("修 api 的 bug", "看看网站"), state.launchTemplates(p, work).map { it.name })
        assertEquals(listOf("整理笔记"), state.launchTemplates(p, st.accounts.first { it.name == "个人" }).map { it.name })
    }

    @Test
    fun machineMenuItems() {
        val (studio, air) = state.peers
        assertTrue(state.manageable(studio))
        assertFalse("MacBook Air 没让这台手机管理", state.manageable(air))
        val st = state.status(studio) ?: throw AssertionError("没放上来账号")
        assertTrue(MachineMenu.canResetAliases(st))
        assertFalse(MachineMenu.canResetAliases(st.copy(accounts = st.accounts.map { it.copy(teamAliases = emptyList()) })))
        assertTrue("工作、备用、API", MachineMenu.canReorder(st, "claude"))
        assertFalse("只有一个 ChatGPT 账号", MachineMenu.canReorder(st, "codex"))
        assertFalse(MachineMenu.canReorder(st, "agy"))
        assertFalse(MachineMenu.canReorder(null, "claude"))
        assertFalse("有没放上来的账号：排出来的不是全部", MachineMenu.canReorder(st.copy(more = 1L), "claude"))
    }

    @Test
    fun usageButtonsFollowTheRunningOp() {
        val a = state.status(state.peers.first())?.accounts?.first { it.name == "个人" } ?: throw AssertionError("没有「个人」")
        assertTrue("刷新这台电脑上的全部", UsageSection.refreshing(ManageOp.Usage(null, null), a))
        assertTrue(UsageSection.refreshing(ManageOp.Usage(null, a.id), a))
        assertFalse(UsageSection.refreshing(ManageOp.Usage(null, "x"), a))
        assertFalse(UsageSection.refreshing(ManageOp.Cost, a))
        assertFalse(UsageSection.refreshing(null, a))
        assertTrue(UsageSection.resetting(ManageOp.Reset(a.id, false), a))
        assertFalse(UsageSection.resetting(ManageOp.Reset("x", false), a))
        assertFalse(UsageSection.resetting(ManageOp.Usage(null, a.id), a))
    }

    @Test
    fun moodLines() {
        assertEquals("空闲", moodLineText(AccountMood(false, null, emptyList(), null, null), now))
        assertEquals("空闲 · 即将用完", moodLineText(AccountMood(false, null, listOf(AccountFlag.NearLimit), null, null), now))
        assertEquals("快用完以外的小标记不写", "在用", moodLineText(AccountMood(true, null, listOf(AccountFlag.NoApp, AccountFlag.NeverChecked), null, null), now))
        // 演示的：「工作」开着 Claude App、终端里有会话；「备用」本周的额度快重置了、还剩不少
        val all = state.peers.flatMap { state.status(it)?.accounts.orEmpty() }
        fun claude(name: String) = all.first { it.tool == "claude" && it.name == name }
        assertEquals("在用", moodLineText(AccountMood(claude("工作"), now), now))
        assertEquals("空闲 · 建议先用", moodLineText(AccountMood(claude("备用"), now), now))
    }

    @Test
    fun launchAndManageTexts() {
        assertEquals("选择的账号在电脑上已不存在（可能已删除或改了登录）。列表已刷新，请重新选择", Texts.launchFailure("no_account", "", picked = true))
        assertEquals("模板使用的账号已不存在，请在电脑上修改这个模板", Texts.launchFailure("no_account", ""))
        assertEquals("电脑写的原因照说", "磁盘满了", Texts.launchFailure("weird", "磁盘满了"))
        assertEquals("启动失败（weird）", Texts.launchFailure("weird", " "))
        assertEquals("开场白无法发送：不能只有空白，最多 500 个字", Texts.launchUnreached("bad_ask"))
        assertEquals("电脑没有响应。会话可能已经启动，请稍后在列表中查看", Texts.launchUnreached("timeout"))
        val m = "工作室的 Mac mini"
        assertEquals("「" + m + "」已刷新用量，稍后更新", Texts.manageDone(ManageOp.Usage(null, null), m, null))
        assertEquals("「个人」已刷新用量，稍后更新", Texts.manageDone(ManageOp.Usage(null, "x"), m, "个人"))
        assertEquals("已去掉「工作」的别名", Texts.manageDone(ManageOp.Rename("x", "  "), m, "工作"))
        assertEquals("已把「工作」改名为「主力」", Texts.manageDone(ManageOp.Rename("x", " 主力 "), m, "工作"))
        assertEquals("「" + m + "」：1 个账号的别名改回了 Team 给的", Texts.manageDone(ManageOp.TeamAliasAll(null, "s"), m, null, text = "1 个账号的别名改回了 Team 给的"))
        assertEquals("这个账号不能重置额度（只有 ChatGPT 账号可以）", Texts.manageFailure(ManageOp.Reset("x", false), "unsupported", ""))
        assertEquals("改别名失败：管理员锁定了别名", Texts.manageFailure(ManageOp.Rename("x", "y"), "alias_locked", "管理员锁定了别名"))
        assertEquals("调整顺序失败（weird）", Texts.manageFailure(ManageOp.Reorder("claude", emptyList()), "weird", ""))
        assertEquals("电脑上的账号有变化，列表已刷新，请重新选择", Texts.manageFailure(ManageOp.TeamAliasAll("t", null), "changed", ""))
        assertEquals("电脑上的账号有变化，列表已刷新，请重新调整", Texts.manageFailure(ManageOp.Reorder("claude", emptyList()), "changed", ""))
        assertEquals("这个请求无法发送：别名最多 " + ManageOp.aliasMax + " 个字、不能有换行、不能以「-」开头", Texts.manageUnreached("bad_ask"))
        assertEquals("书房组（给了其中 2 个别名）", Texts.aliasTeamOption(AliasResetTeam("t", "书房组", 2)))
    }

    /** 新建会话：照新会话的大小、带着开场白请电脑起；起来了关掉那一页，打开新会话的终端（fresh：服务器上可能还没有它） */
    @Test
    fun launchOpensTheNewSession() {
        val b = Hosted()
        withModel(b) { model, main ->
            val s = model.state.value
            val p = s.peers.first()
            val info = s.launcher(p)?.info ?: throw AssertionError("没有启动器")
            val t = info.templates.first { it.name == "整理笔记" }
            val who = info.accountsFor(t)?.single() ?: throw AssertionError("要挑账号")
            model.grid.guess = 60 to 20
            val why = runBlocking(main) {
                model.openLaunch(LaunchTarget(p))
                model.launch(t, p, who, "先看看")
            }
            assertNull(why)
            assertEquals(listOf(Triple(60, 20, "先看看" as String?)), b.asked)
            val term = model.state.value.terminal ?: throw AssertionError("没打开新会话的终端")
            assertNull("起来了关掉那一页", model.state.value.launchFor)
            assertEquals("个人", term.session.info.name)
            runBlocking(main) { term.sized(60, 20) }
            assertTrue(b.links.made.single().fresh)
        }
    }

    /** 没起成：那一页开着时原因交给那一页（换了选择就不说了）；那一页关了的弹出来说 */
    @Test
    fun launchFailureGoesToTheSheetOrAToast() {
        val b = Hosted(refuse = LaunchResult.Refused("no_dir", ""), gate = CountDownLatch(1))
        withModel(b) { model, _ ->
            val s = model.state.value
            val p = s.peers.first()
            val t = s.launcher(p)?.info?.templates?.first { it.name == "看看网站" } ?: throw AssertionError("没有模板")
            model.openLaunch(LaunchTarget(p))
            model.startLaunch(t, p, null, null)
            assertTrue(p.pid in model.state.value.launching)
            b.gate.countDown()
            val why = waitFor("那一页上说没起成") { model.state.value.launchFailure[p.pid] }
            assertEquals(Texts.launchFailure("no_dir", ""), why)
            assertFalse(p.pid in model.state.value.launching)
            assertNull("开着那一页时不弹", model.state.value.toast)
            model.clearLaunchFailure(p)
            assertNull(model.state.value.launchFailure[p.pid])
            model.openLaunch(null)
            model.startLaunch(t, p, null, null)
            val toast = waitFor("弹出来说") { model.state.value.toast }
            assertEquals("没能在「" + p.name + "」上新建会话：" + Texts.launchFailure("no_dir", ""), toast.text)
            assertEquals(Toast.Style.Warning, toast.style)
        }
    }

    /** 重置额度：电脑上的 cca 先问（会用掉一次），同意了带上同意再请一次；做完了底下说。没让管理的电脑请不了，说为什么 */
    @Test
    fun resetAsksFirst() {
        withModel(Hosted()) { model, _ ->
            val (p, air) = model.state.value.peers
            model.manage(ManageOp.Cost, air)
            assertEquals(Texts.manageUnreached("no_session"), model.state.value.toast?.text)
            assertNull(model.state.value.managingOp(air))
            val a = model.state.value.status(p)?.accounts?.first { it.name == "个人" } ?: throw AssertionError("没有「个人」")
            model.manage(ManageOp.Reset(a.id, false), p)
            assertEquals(ManageOp.Reset(a.id, false), model.state.value.managingOp(p))
            assertEquals("一次只请一样", "正在等电脑完成上一项操作", model.state.value.manageBlocked(p))
            val ask = waitFor("电脑问的那一句") { model.state.value.manageAsk }
            assertEquals(ManageOp.Reset(a.id, true), ask.op)
            assertEquals("重置 个人 的额度", ask.title)
            assertEquals("现在用掉一次重置机会吗？", ask.question)
            assertTrue("用掉的机会回不来：红的", ask.destructive)
            assertNull(model.state.value.managingOp(p))
            model.answer(ask, yes = true)
            assertNull(model.state.value.manageAsk)
            val done = waitFor("做完了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("已重置「个人」的额度（用量本来不需要重置时不扣次数），稍后更新", done.text)
        }
    }

    /** 一起恢复默认别名：有账号在几个 Team 里都有别名时先问用哪个 Team 的，再照电脑列出的那张单子问一次，同意了才改 */
    @Test
    fun aliasResetAsksTwice() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            model.resetAllAliases(p)
            val ask = model.state.value.aliasResetAsk ?: throw AssertionError("没问用哪个 Team 的")
            assertEquals(listOf("示例 Team", "书房组"), ask.teams.map { it.name })
            assertEquals(listOf(1, 1), ask.teams.map { it.count })
            assertEquals(Texts.aliasTeamsMessage(1, Texts.toolName("claude") + " 账号 工作"), ask.message)
            assertNull("还没请电脑", model.state.value.managingOp(p))
            model.answerAliasTeams(ask, ask.teams[1].id)
            assertNull(model.state.value.aliasResetAsk)
            val list = waitFor("要改的那张单子") { model.state.value.manageAsk }
            assertEquals(ManageOp.TeamAliasAll(ask.teams[1].id, "d0d0d0d0d0d0d0d0"), list.op)
            assertEquals("把这 2 个账号的别名改回 Team 给的？", list.question)
            assertEquals("改回", list.confirm)
            assertFalse(list.destructive)
            model.answer(list, yes = true)
            val done = waitFor("做完了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：2 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变", done.text)
            runBlocking(main) { model.fetch() }
            val named = model.state.value.status(p)?.accounts?.filter { it.teamAliases.isNotEmpty() }?.map { it.name }
            assertEquals(listOf("书房-1", "示例 Team-1"), named)
        }
    }

    /** 调整顺序：请电脑照这个先后写进账号表，下一轮放上来的照新的先后 */
    @Test
    fun reorderIsSaved() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun claude() = model.state.value.status(p)?.accounts?.filter { it.tool == "claude" }?.map { it.id }.orEmpty()
            val ids = claude()
            assertEquals(3, ids.size)
            model.manage(ManageOp.Reorder("claude", ids.reversed()), p)
            val done = waitFor("做完了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("已调整「" + p.name + "」上账号的顺序", done.text)
            runBlocking(main) { model.fetch() }
            assertEquals(ids.reversed(), claude())
        }
    }

    /**
     * Team 不再给的账号（「备用」：书房组不给了）：留着的以后不再问，收起来的从列表里拿掉（登录还留着）；已经定过的再请，电脑回 no_account，
     * 说不用再选了（顺手刷新）
     */
    @Test
    fun droppedAccountKeptOrParked() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun spare() = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "备用" }
            val a = spare() ?: throw AssertionError("没有「备用」")
            assertEquals("书房组", a.dropped?.name)
            model.manage(ManageOp.TeamDropped(a.id, false), p)
            val kept = waitFor("留下了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：留下了 1 个账号", kept.text)
            runBlocking(main) { model.fetch() }
            assertNull("留着的不再问", spare()?.dropped)
            model.manage(ManageOp.TeamDropped(a.id, true), p)
            val again = waitFor("不用再选了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("这个账号已经不用再选了（Team 又给回来了，或者在电脑上选过了），列表已刷新", again.text)
            assertTrue("还在列表里", spare() != null)
        }
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            val a = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "备用" } ?: throw AssertionError("没有「备用」")
            model.manage(ManageOp.TeamDropped(a.id, true), p)
            val parked = waitFor("收起了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：收起了 1 个账号（登录还留着，再给回来时不用重新登录）", parked.text)
            runBlocking(main) { model.fetch() }
            assertNull("收起来的从列表里拿掉", model.state.value.status(p)?.accounts?.firstOrNull { it.id == a.id })
        }
    }

    /** 结束远程启动的会话：没开着它的终端时在后台接上它（照远程启动的大小，不显示），接上了请宿主结束，结束了断开、底下说 */
    @Test
    fun endingASessionInTheBackground() {
        val b = Hosted()
        withModel(b) { model, _ ->
            val p = model.state.value.peers.first()
            val one = model.state.value.listing(p)?.sessions?.first { it.info.canEnd } ?: throw AssertionError("没有结束得了的会话")
            model.grid.guess = 70 to 22
            model.end(one, p)
            assertTrue(one.sid in model.state.value.endingSessions)
            val link = b.links.made.single()
            assertEquals(70 to 22, link.cols to link.rows)
            assertNull("不显示", model.state.value.terminal)
            link.onState(Attachment.State.Open)
            waitFor("请宿主结束") { link.calls.toList().takeIf { "end" in it } }
            link.onState(Attachment.State.Closed("ended"))
            val done = waitFor("结束了") { model.state.value.toast }
            assertEquals("已结束「" + Texts.sessionName(one) + "」", done.text)
            assertTrue(model.state.value.endingSessions.isEmpty())
            assertEquals("detach", link.calls.last())
        }
    }
}
