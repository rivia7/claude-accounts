package com.cca.remote

import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostMacs
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostReviewerKnobs
import com.cca.remote.kit.HostSessionLimits
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.LaunchProjects
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchRiskPrompt
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.ReviewerKnobs
import com.cca.remote.kit.SafeguardCounts
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AccountFlag
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AliasResetTeam
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoAccounts
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.DemoLaunch
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.PageRoute
import com.cca.remote.model.Pages
import com.cca.remote.model.PastSession
import com.cca.remote.model.RiskMode
import com.cca.remote.model.TerminalGrid
import com.cca.remote.model.TerminalLink
import com.cca.remote.model.Toast
import com.cca.remote.model.hostStatuses
import com.cca.remote.model.lineLength
import com.cca.remote.model.openingLine
import com.cca.remote.model.riskHigh
import com.cca.remote.model.safeguardPaused
import com.cca.remote.model.sameAccount
import com.cca.remote.ui.AccountDetail
import com.cca.remote.ui.Browsers
import com.cca.remote.ui.LaunchSheet
import com.cca.remote.ui.MachineMenu
import com.cca.remote.ui.ReviewerAt
import com.cca.remote.ui.ReviewerOptions
import com.cca.remote.ui.ReviewerPage
import com.cca.remote.ui.SessionResume
import com.cca.remote.ui.Texts
import com.cca.remote.ui.UsageSection
import com.cca.remote.ui.aliasTeamOption
import com.cca.remote.ui.aliasTeamsMessage
import com.cca.remote.ui.browserBackedUp
import com.cca.remote.ui.browserComputer
import com.cca.remote.ui.browserComputerNote
import com.cca.remote.ui.browserKernelNow
import com.cca.remote.ui.browserPickNote
import com.cca.remote.ui.browserSize
import com.cca.remote.ui.browserSyncHelp
import com.cca.remote.ui.browserSyncNote
import com.cca.remote.ui.browserSyncingAll
import com.cca.remote.ui.browsersNote
import com.cca.remote.ui.browsersSave
import com.cca.remote.ui.browsersSummary
import com.cca.remote.ui.browsersSyncAbout
import com.cca.remote.ui.browsersSyncNow
import com.cca.remote.ui.cemeteryAccounts
import com.cca.remote.ui.cemeteryCost
import com.cca.remote.ui.cemeteryEarly
import com.cca.remote.ui.cemeteryGroupCounts
import com.cca.remote.ui.cemeteryGroupFacts
import com.cca.remote.ui.cemeteryRates
import com.cca.remote.ui.launchFailure
import com.cca.remote.ui.launchUnreached
import com.cca.remote.ui.manageDone
import com.cca.remote.ui.manageFailure
import com.cca.remote.ui.managePending
import com.cca.remote.ui.manageUnreached
import com.cca.remote.ui.manageWhat
import com.cca.remote.ui.moodLineText
import com.cca.remote.ui.projectGroup
import com.cca.remote.ui.projectRow
import com.cca.remote.ui.projectsFailure
import com.cca.remote.ui.projectsFooter
import com.cca.remote.ui.projectsNote
import com.cca.remote.ui.projectsUnreached
import com.cca.remote.ui.relayAway
import com.cca.remote.ui.relayChoice
import com.cca.remote.ui.relayDelays
import com.cca.remote.ui.relayIPs
import com.cca.remote.ui.relayIPsBad
import com.cca.remote.ui.relayIPsMessage
import com.cca.remote.ui.relayLabel
import com.cca.remote.ui.resumeFailure
import com.cca.remote.ui.resumeReviewNote
import com.cca.remote.ui.resumeUnreached
import com.cca.remote.ui.resumeWhy
import com.cca.remote.ui.resumeWith
import com.cca.remote.ui.reviewLaunchNote
import com.cca.remote.ui.reviewerChoice
import com.cca.remote.ui.reviewerFor
import com.cca.remote.ui.reviewerNote
import com.cca.remote.ui.reviewerNow
import com.cca.remote.ui.reviewerSummary
import com.cca.remote.ui.reviewerUnsupported
import com.cca.remote.ui.riskEntry
import com.cca.remote.ui.riskEntryTag
import com.cca.remote.ui.riskPageSubtitle
import com.cca.remote.ui.riskSettingsNow
import com.cca.remote.ui.safeguardOrder
import com.cca.remote.ui.sessionLimitChoice
import com.cca.remote.ui.sessionLimitLabel
import com.cca.remote.ui.sessionLimitSaid
import com.cca.remote.ui.sessionLimitWho
import com.cca.remote.ui.sessionLimitsNow
import com.cca.remote.ui.templateTool
import com.cca.remote.ui.toolName
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/**
 * 新建会话（远程启动）、远程管理：那一页的几句话、菜单里放不放哪几项、开场白和新会话的大小怎么算，AppModel 里请电脑做、先问、做完说的
 * 那几步（演示的两台电脑当成真的：DemoBackend 和真的启动器一样回话、先问，接入的是 FakeLink）
 */
class LaunchManageTest {
    private val now = nowEpoch()

    /**
     * 演示的数据，当成真的：接入的是 FakeLink；refuse 不是 null 时启动器照它回（不起），回之前等 gate 开门（查「正在启动」的那一刻用）。
     * asked：请起的那几次的列、行、开场白；dirs：选的项目；reviews：打没打开并行评审；resumed：请续接的那几次是哪个会话、换成的账号；
     * listed：问能选哪些项目时照它回（null 是演示的那几个），looked：问了几次
     */
    private class Hosted(
        val links: Links = Links(),
        val refuse: LaunchResult? = null,
        val gate: CountDownLatch = CountDownLatch(0),
        val demo: DemoBackend = DemoBackend(Dispatchers.Unconfined),
    ) : Backend by demo {
        override val isDemo = false
        val asked = ArrayList<Triple<Int, Int, String?>>()
        val dirs = ArrayList<String?>()
        val grants = ArrayList<String?>()
        val reviews = ArrayList<Boolean>()
        val resumed = ArrayList<Pair<String, String?>>()

        @Volatile
        var listed: ProjectsResult? = null
        val looked = AtomicInteger()

        override fun projects(peer: Peer, launcher: HostLauncher): ProjectsResult {
            looked.incrementAndGet()
            return listed ?: demo.projects(peer, launcher)
        }

        override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
            links.link(peer, session, cols, rows, readOnly, fresh)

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
        ): LaunchResult {
            synchronized(asked) {
                asked += Triple(cols, rows, line)
                dirs += dir
                grants += grant
                reviews += review
            }
            if (refuse != null && (refuse !is LaunchResult.RiskConfirm || grant == null)) {
                gate.await(10, TimeUnit.SECONDS)
                return refuse
            }
            return demo.launch(peer, launcher, template, account, dir, cols, rows, line, review, grant)
        }

        override fun resume(
            peer: Peer,
            launcher: HostLauncher,
            session: String,
            account: String?,
            cols: Int,
            rows: Int,
            review: Boolean,
            grant: String?,
        ): LaunchResult {
            synchronized(asked) {
                asked += Triple(cols, rows, null)
                resumed += session to account
                grants += grant
                reviews += review
            }
            if (refuse != null && (refuse !is LaunchResult.RiskConfirm || grant == null)) {
                gate.await(10, TimeUnit.SECONDS)
                return refuse
            }
            return demo.resume(peer, launcher, session, account, cols, rows, review, grant)
        }
    }

    /** 工作室的 Mac mini 上以前的一个会话（用量那一页上，照它的内容简介找；null 是没有标题的那个） */
    private fun past(s: AppState, topic: String?): PastSession {
        val item = Pages.costSessions(s.hostStatuses()).groups.flatMap { it.items }.first { it.peer.pid == s.peers.first().pid && it.session.topic == topic }
        val x = item.session
        return PastSession(item.peer, x.tool, x.resume ?: throw AssertionError("续接不了：" + topic), x.topic, x.dir)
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
        assertEquals("先选项目，再选账号", "选择在哪个项目里启动", LaunchSheet.barNote(m, false, null, listOf(a), true, true, project = true))
        assertTrue("正在启动的照旧说", LaunchSheet.barNote(m, true, a, listOf(a), true, true, project = true).startsWith("正在"))
        assertEquals("选择电脑上的一个模板、一个项目和一个账号：其他设置按模板（在电脑上修改），启动后会打开它的终端。", LaunchSheet.about(projects = true, accounts = true))
        assertTrue(LaunchSheet.about(projects = false, accounts = true).startsWith("选择电脑上的一个模板和一个账号：文件夹、参数都按模板设置"))
        assertTrue(LaunchSheet.about(projects = false, accounts = false).startsWith("选择电脑上的一个模板：账号、文件夹、参数都按模板设置"))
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
        assertEquals(listOf("修 bug", "先写方案"), state.launchTemplates(p, work).map { it.name })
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
        // 模型检测的阈值：这台手机看得到账号的那几种工具（工作室的 Mac mini 上是 Claude、ChatGPT），没改过的都是默认的 60%
        assertEquals(listOf("claude", "codex"), MachineMenu.thresholdTools(st))
        assertEquals(emptyList<String>(), MachineMenu.thresholdTools(null))
        val fp = st.fpThreshold ?: throw AssertionError("没给模型检测的阈值")
        assertEquals(listOf(60, 60), MachineMenu.thresholdTools(st).map { fp.percent(it) })
        assertEquals((30..95 step 5).toList(), fp.choices)
        // 会话限制：Claude 的、ChatGPT 和 Gemini 的各一组，几项照 cca 的先后，没改过的都是 cca 默认的（单账号同时最多 5 个、10 个）
        val lim = st.sessionLimits ?: throw AssertionError("没给会话限制")
        val whats = listOf("max", "gap", "acct", "burst", "global")
        val (mine, others) = lim.groups
        assertEquals(listOf("Claude", "ChatGPT、Gemini"), lim.groups.map { Texts.sessionLimitWho(it.who) })
        assertEquals(whats.map { "claude_" + it } to whats, mine.keys to others.keys)
        assertEquals("单账号同时最多：Claude 5 个，ChatGPT、Gemini 10 个", Texts.sessionLimitsNow(lim))
        val max = lim.items.getValue("max")
        assertEquals(listOf("不限", "最多 1 个", "最多 10 个（默认）"), listOf(0, 1, 10).map { Texts.sessionLimitChoice("max", it, max.defaultValue) })
        val gap = lim.items.getValue("claude_gap").defaultValue
        assertEquals(listOf("不用隔", "3 秒", "5 秒（默认）"), listOf(0, 3, 5).map { Texts.sessionLimitChoice("claude_gap", it, gap) })
        assertEquals("所有官方账号 10 秒内启动的会话", Texts.sessionLimitLabel("claude_burst", lim.items.getValue("claude_burst").window))
        assertEquals("单账号同时运行的会话", Texts.sessionLimitLabel("claude_max", max.window))
        assertEquals("所有官方账号一段时间内启动的会话", Texts.sessionLimitLabel("global", null))
        assertEquals("单账号同时最多：Claude 5 个，ChatGPT、Gemini 不限", Texts.sessionLimitsNow(lim.copy(items = lim.items + ("max" to max.copy(value = 0)))))
        // 4.1.18 及以前的 cca：三种账号一起用一份，没有组名
        val single = HostSessionLimits(lim.items - mine.keys.toSet())
        assertEquals(listOf(null to whats), single.groups.map { Texts.sessionLimitWho(it.who) to it.keys })
        assertEquals("单账号同时最多 10 个会话", Texts.sessionLimitsNow(single))
        assertEquals("单账号同时运行的会话不限个数", Texts.sessionLimitsNow(HostSessionLimits(mapOf("max" to max.copy(value = 0)))))
        // 并行评审（演示里请着「个人」）：能请的是这台手机看得到的 ChatGPT、Gemini 账号；关着、看不到的账号、不在了的账号各说各的，旧版的 cca 不给这一项
        assertEquals(HostReviewer.Account("codex", st.accounts.first { it.name == "个人" }.id), st.reviewer)
        assertEquals("ChatGPT · 个人 · gpt-6.3-astra · xhigh · Fast", st.reviewer?.let { Texts.reviewerNow(it, st.accounts, st.reviewerKnobs) })
        assertEquals(listOf("ChatGPT · 个人"), MachineMenu.reviewerAccounts(st).map { Texts.reviewerChoice(it) })
        assertEquals(emptyList<String>(), MachineMenu.reviewerAccounts(null).map { it.id })
        assertTrue(MachineMenu.offersReviewer(st))
        // 旧版的 cca 只有 reviewer（Claude Code 的会话那一份）
        val old = st.copy(reviewers = emptyList())
        assertFalse("更旧的 cca", MachineMenu.offersReviewer(old.copy(reviewer = null)))
        val only = old.copy(accounts = st.accounts.filter { it.tool == "claude" })
        assertTrue("关着、有账号可选", MachineMenu.offersReviewer(old.copy(reviewer = HostReviewer.Off)))
        assertFalse("没有能请的账号", MachineMenu.offersReviewer(only.copy(reviewer = HostReviewer.Off)))
        assertTrue("开着的还能关掉", MachineMenu.offersReviewer(only.copy(reviewer = HostReviewer.Hidden("agy"))))
        // 新版的 cca 三种工具的会话各一份（Claude Code 的请着「个人」，Codex 的请着 Claude 的「工作」，Antigravity 的不评审）：能请的是另外两种工具的账号
        assertEquals(listOf("claude", "codex", "agy"), st.reviewers.map { it.tool })
        assertEquals(ReviewerAt(null), ReviewerOptions.start(st))
        assertEquals(ReviewerAt("claude"), ReviewerOptions.start(old))
        val codexBlock = ReviewerOptions.block(st, "codex") ?: throw AssertionError("没有 Codex 的会话那一份")
        assertEquals(HostReviewer.Account("claude", st.accounts.first { it.name == "工作" && it.tool == "claude" }.id), codexBlock.reviewer)
        assertEquals("Claude · 工作 · opus · xhigh", Texts.reviewerNow(codexBlock.reviewer, st.accounts, codexBlock.knobs))
        assertEquals(HostReviewer.Off, ReviewerOptions.block(st, "agy")?.reviewer)
        assertNull("旧版的 cca 没有 Codex 的会话那一份", ReviewerOptions.block(old, "codex"))
        assertEquals(st.reviewerKnobs, ReviewerOptions.block(old, "claude")?.knobs)
        assertEquals(st.accounts.filter { it.tool == "claude" }.map { it.id }, MachineMenu.reviewerAccounts(st, "codex").map { it.id })
        assertEquals(st.accounts.filter { it.tool != "agy" }.map { it.id }, MachineMenu.reviewerAccounts(st, "agy").map { it.id })
        assertEquals(emptyList<String>(), MachineMenu.reviewerAccounts(st, "gemini").map { it.id })
        val nobody = st.copy(accounts = emptyList())
        assertEquals("关着、没有能请的账号的那一份不给", listOf(true, true, false), nobody.reviewers.map { MachineMenu.offersReviewer(nobody, it) })
        assertTrue(MachineMenu.offersReviewer(nobody))
        // 新版的 cca 选好的只管由谁评审（启动时打开了的会话才评审），旧版的选了就开着
        assertTrue(st.reviewPerSession)
        val none = st.reviewers.map { HostToolReviewer.of(it.tool, HostReviewer.Off) }
        assertEquals(
            listOf("Claude Code、Codex 的会话选好了评审账号", "还没选评审账号", "Claude Code、Codex 的会话有评审", "关闭"),
            listOf(true, false).flatMap { listOf(Texts.reviewerSummary(st.reviewers, it), Texts.reviewerSummary(none, it)) },
        )
        assertEquals(listOf("Claude Code 的会话", "Codex 的会话", "Antigravity 的会话"), st.reviewers.map { Texts.reviewerFor(it.tool) })
        assertEquals(
            listOf(
                "启动时打开了并行评审的 Codex 会话，每做完一轮请它看一遍，做很久的一轮中途也看：对话会发给这个账号的服务商，用它的额度",
                "Codex 每做完一轮请它看一遍，做很久的一轮中途也看：对话会发给这个账号的服务商，用它的额度",
            ),
            listOf(true, false).map { Texts.reviewerNote("codex", it) },
        )
        assertEquals(
            listOf("这个账号不能当评审（只有 ChatGPT、Gemini 账号可以）", "这个账号不能当评审（只有 Claude、Gemini 账号可以）", "这个账号不能当评审"),
            listOf("claude", "codex", "gemini").map { Texts.reviewerUnsupported(it) },
        )
        val personal = MachineMenu.reviewerAccounts(st).first()
        assertEquals(
            listOf("关闭", "ChatGPT · 个人", "Gemini 的账号（这台手机看不到）", "ChatGPT 的账号（已不在列表中）", "已打开"),
            listOf(
                HostReviewer.Off, HostReviewer.Account("codex", personal.id), HostReviewer.Hidden("agy"), HostReviewer.Gone("codex"),
                HostReviewer.Account("codex", "0".repeat(16)),
            ).map { Texts.reviewerNow(it, st.accounts) },
        )
        assertEquals("ChatGPT · 个人（未登录）", Texts.reviewerChoice(personal.copy(login = "logged_out")))
    }

    /**
     * 并行评审的菜单里模型、思考强度、快速模式那三行：默认的注明，选默认的那一项是改回默认（给电脑的是 null）；Antigravity 没有快速模式，第三方 API
     * 账号没有能选的模型、没另外设的写「照账号自己的设置」，旧版的 cca 一行都没有
     */
    @Test
    fun reviewerKnobMenu() {
        val st = state.status(state.peers.first()) ?: throw AssertionError("头一台没有账号的状态")
        val k = st.reviewerKnobs ?: throw AssertionError("没给评审的模型")
        assertEquals(listOf(ReviewerPage.Model, ReviewerPage.Effort, ReviewerPage.Fast), ReviewerOptions.pages(k))
        assertEquals(listOf("并行评审", "模型", "思考强度", "快速模式"), ReviewerPage.entries.map { ReviewerOptions.title(it) })
        assertEquals(
            listOf("gpt-6.3-astra（默认）", "xhigh（默认）", "开（默认）"),
            listOf(ReviewerPage.Model, ReviewerPage.Effort, ReviewerPage.Fast).map { ReviewerOptions.now(it, k) },
        )
        val models = ReviewerOptions.choices(ReviewerPage.Model, k)
        assertEquals(listOf("gpt-6.3-astra（默认）", "gpt-6.2-astra"), models.take(2).map { it.label })
        assertEquals(listOf("gpt-6.3-astra（默认）"), models.filter { it.on }.map { it.label })
        assertEquals(listOf(ReviewerKnob.Model(null), ReviewerKnob.Model("gpt-6.2-astra")), models.take(2).map { it.knob })
        assertEquals(
            listOf(Triple("low", false, ReviewerKnob.Effort("low")), Triple("xhigh（默认）", true, ReviewerKnob.Effort(null))),
            ReviewerOptions.choices(ReviewerPage.Effort, k).filter { it.label.startsWith("low") || it.on }.map { Triple(it.label, it.on, it.knob) },
        )
        assertEquals(
            listOf(Triple("开（默认）", true, ReviewerKnob.Fast(null)), Triple("关", false, ReviewerKnob.Fast(false))),
            ReviewerOptions.choices(ReviewerPage.Fast, k).map { Triple(it.label, it.on, it.knob) },
        )
        val api = HostReviewerKnobs.of(ReviewerKnobs(), ReviewerKnobs(), emptyList(), listOf("low", "high"), hasFast = false)
        assertEquals(listOf(ReviewerPage.Effort), ReviewerOptions.pages(api))
        assertEquals("照账号自己的设置（默认）", ReviewerOptions.now(ReviewerPage.Effort, api))
        assertEquals(
            listOf(Triple("照账号自己的设置（默认）", true, ReviewerKnob.Effort(null)), Triple("low", false, ReviewerKnob.Effort("low"))),
            ReviewerOptions.choices(ReviewerPage.Effort, api).take(2).map { Triple(it.label, it.on, it.knob) },
        )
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
        assertEquals("这个账号在电脑上打开的会话已达上限，请先结束几个或换一个账号再试", Texts.launchFailure("account_busy", "", picked = true))
        assertEquals("模板使用的账号在电脑上打开的会话已达上限，请先结束几个再试", Texts.launchFailure("account_busy", ""))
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
        assertEquals("这个账号不能当评审（只有 ChatGPT、Gemini 账号可以）", Texts.manageFailure(ManageOp.Reviewer("x"), "unsupported", ""))
        assertEquals("改别名失败：管理员锁定了别名", Texts.manageFailure(ManageOp.Rename("x", "y"), "alias_locked", "管理员锁定了别名"))
        assertEquals("调整顺序失败（weird）", Texts.manageFailure(ManageOp.Reorder("claude", emptyList()), "weird", ""))
        assertEquals("电脑上的账号有变化，列表已刷新，请重新选择", Texts.manageFailure(ManageOp.TeamAliasAll("t", null), "changed", ""))
        assertEquals("电脑上的账号有变化，列表已刷新，请重新调整", Texts.manageFailure(ManageOp.Reorder("claude", emptyList()), "changed", ""))
        assertEquals("这个请求无法发送：别名最多 " + ManageOp.aliasMax + " 个字、不能有换行、不能以「-」开头", Texts.manageUnreached("bad_ask"))
        assertEquals("书房组（给了其中 2 个别名）", Texts.aliasTeamOption(AliasResetTeam("t", "书房组", 2)))
        // Team 不再分配的账号：删除、保留、移出账号列表（cca 说了的照它说的）；已经定过的说处理过了
        assertEquals("删除账号", Texts.manageWhat(ManageOp.TeamDropped("x", DroppedChoice.Delete(true))))
        assertEquals("保留账号", Texts.manageWhat(ManageOp.TeamDropped("x", DroppedChoice.Keep)))
        assertEquals("移出账号列表", Texts.manageWhat(ManageOp.TeamDropped("x", DroppedChoice.Park)))
        assertEquals("「" + m + "」：已删除「备用」：已退出登录，登录凭证和浏览器资料已删除", Texts.manageDone(ManageOp.TeamDropped("x", DroppedChoice.Delete(true)), m, "备用"))
        assertEquals("「" + m + "」：已保留「备用」，以后作为这台电脑自己的账号", Texts.manageDone(ManageOp.TeamDropped("x", DroppedChoice.Keep), m, "备用"))
        assertEquals(
            "「" + m + "」：已将「备用」移出账号列表，登录信息仍保留，Team 重新分配时无需再次登录",
            Texts.manageDone(ManageOp.TeamDropped("x", DroppedChoice.Park), m, "备用"),
        )
        assertEquals("「" + m + "」：已删除 Claude 账号 备用", Texts.manageDone(ManageOp.TeamDropped("x", DroppedChoice.Delete(true)), m, "备用", text = "已删除 Claude 账号 备用"))
        assertEquals("这个账号已经处理过了（Team 重新分配了它，或者已在电脑上选择过），列表已刷新", Texts.manageFailure(ManageOp.TeamDropped("x", DroppedChoice.Keep), "no_account", ""))
        assertEquals("电脑上已没有这个账号，列表已刷新", Texts.manageFailure(ManageOp.Reset("x", false), "no_account", ""))
        // 检测模型：开始做了以后做完的那一句；2 小时内检测过、正在检测照 cca 说的；没检测成的说「这次没有检测」
        assertEquals("检测模型", Texts.manageWhat(ManageOp.Fingerprint("x")))
        assertEquals("「工作」的模型检测做完了，结论稍后更新", Texts.manageDone(ManageOp.Fingerprint("x"), m, "工作"))
        assertEquals("11:00 在 mini 上检测过，13:00 以后可以再检测", Texts.manageFailure(ManageOp.Fingerprint("x"), "fp_recent", "11:00 在 mini 上检测过，13:00 以后可以再检测"))
        assertEquals("这个账号刚检测过", Texts.manageFailure(ManageOp.Fingerprint("x"), "fp_recent", ""))
        assertEquals("这个账号正在检测", Texts.manageFailure(ManageOp.Fingerprint("x"), "fp_busy", " "))
        assertEquals("这次没有检测：账号没有登录", Texts.manageFailure(ManageOp.Fingerprint("x"), "fp_failed", "账号没有登录"))
        assertEquals("检测模型失败（weird）", Texts.manageFailure(ManageOp.Fingerprint("x"), "weird", ""))
        assertEquals("这个账号不能检测模型", Texts.manageFailure(ManageOp.Fingerprint("x"), "unsupported", ""))
        // 模型检测的阈值：cca 说的那句（改好了、改回默认了、本来就是）；没说的照这里
        assertEquals("改模型检测的阈值", Texts.manageWhat(ManageOp.FpThreshold("codex", 70)))
        assertEquals(
            "「" + m + "」已改好：ChatGPT 的回答像要的模型的比例不到 70% 算疑似降智，已有的结果也照这个说",
            Texts.manageDone(ManageOp.FpThreshold("codex", 70), m, null),
        )
        assertEquals("「" + m + "」ChatGPT 的阈值本来就是 70%", Texts.manageDone(ManageOp.FpThreshold("codex", 70), m, null, text = "ChatGPT 的阈值本来就是 70%"))
        // 会话限制：cca 说的那句（改好了、改回默认了、本来就是）；没说的照这里（和 session/limit.rs 的 describe 一样）
        assertEquals("改会话限制", Texts.manageWhat(ManageOp.SessionLimit("max", 5)))
        assertEquals("「" + m + "」已改好：Claude 单账号同时运行的会话最多 3 个", Texts.manageDone(ManageOp.SessionLimit("claude_max", 3), m, null))
        assertEquals("「" + m + "」已改好：所有 ChatGPT、Gemini 官方账号 10 秒内启动的会话不限个数", Texts.manageDone(ManageOp.SessionLimit("burst", 0), m, null))
        assertEquals(
            "「" + m + "」本来就是：Claude 同一账号两次启动会话至少隔 5 秒",
            Texts.manageDone(ManageOp.SessionLimit("claude_gap", 5), m, null, text = "本来就是：Claude 同一账号两次启动会话至少隔 5 秒"),
        )
        assertEquals(
            listOf(
                "ChatGPT、Gemini 单账号同时运行的会话不限个数", "Claude 同一账号两次启动会话不用隔",
                "ChatGPT、Gemini 单账号 60 秒内最多启动 3 个会话", "所有 Claude 官方账号 60 秒内最多启动 6 个会话",
            ),
            listOf("max" to 0, "claude_gap" to 0, "acct" to 3, "claude_global" to 6).map { (k, n) -> Texts.sessionLimitSaid(k, n, null) },
        )
        // 并行评审：cca 说的那句（由谁评审、对话发给谁，不请评审了，本来就是）；没说的照这里
        assertEquals(listOf("更换评审账号", "关闭并行评审"), listOf(Texts.manageWhat(ManageOp.Reviewer("x")), Texts.manageWhat(ManageOp.Reviewer(null))))
        assertEquals("「" + m + "」：Claude Code 的会话由「个人」评审", Texts.manageDone(ManageOp.Reviewer("x"), m, "个人"))
        assertEquals("「" + m + "」：Codex 的会话不请评审了", Texts.manageDone(ManageOp.Reviewer(null, "codex"), m, null))
        assertEquals("「" + m + "」：本来就是：没选", Texts.manageDone(ManageOp.Reviewer(null), m, null, text = "本来就是：没选"))
        val knobs = listOf(ReviewerKnob.Model("gpt-6.2-astra"), ReviewerKnob.Effort(null), ReviewerKnob.Fast(false)).map { ManageOp.ReviewerKnob("x", it) }
        assertEquals(listOf("更换评审的模型", "更换评审的思考强度", "更改评审的快速模式"), knobs.map { Texts.manageWhat(it) })
        assertEquals("「" + m + "」：评审的设置已改好：正在评审的会话从下一次起用它", Texts.manageDone(knobs[0], m, "个人"))
        assertEquals("这个账号不能当评审（只有 ChatGPT、Gemini 账号可以）", Texts.manageFailure(knobs[1], "unsupported", ""))
        assertEquals("电脑上已没有这个账号，列表已刷新", Texts.manageFailure(knobs[2], "no_account", ""))
        // 普通屏幕、局域网直连的开关：cca 说的那句；没说的照这里
        assertEquals("打开普通屏幕", Texts.manageWhat(ManageOp.Inline(true)))
        assertEquals("关闭局域网直连", Texts.manageWhat(ManageOp.Lan(false)))
        assertEquals("「" + m + "」：之后在终端里启动的会话也用普通屏幕", Texts.manageDone(ManageOp.Inline(true), m, null))
        assertEquals("「" + m + "」：之后在终端里启动的会话照各工具自己的设置", Texts.manageDone(ManageOp.Inline(false), m, null))
        assertEquals("「" + m + "」：已关闭局域网直连", Texts.manageDone(ManageOp.Lan(false), m, null))
        assertEquals("「" + m + "」：局域网直连已打开", Texts.manageDone(ManageOp.Lan(true), m, null, text = "局域网直连已打开"))
        // 代理中转：cca 说的那句；测延迟的结果在「代理中转」那一块里，提示只说测好了；一时没测完的请稍后再试；Team 删了的说列表已刷新
        val router = HostRelay.Place.Router
        assertEquals(listOf("换中转", "测速", "修改优选 IP", "测延迟"), listOf(ManageOp.RelayUse(router, "direct"), ManageOp.RelaySpeed(router, "abcdef"), ManageOp.RelayIPs(router, "abcdef", emptyList()), ManageOp.RelayTest(router)).map { Texts.manageWhat(it) })
        assertEquals("「" + m + "」：已换成优先用这个 Team 的中转", Texts.manageDone(ManageOp.RelayPrefer(router), m, null))
        assertEquals("「" + m + "」：「示例 Team」的账号经 SG-CF 连（路由器）", Texts.manageDone(ManageOp.RelayUse(router, "abcdef"), m, null, text = "「示例 Team」的账号经 SG-CF 连（路由器）"))
        assertEquals("「" + m + "」：已换中转", Texts.manageDone(ManageOp.RelayUse(router, "abcdef"), m, null))
        assertEquals("「" + m + "」的中转测好了延迟", Texts.manageDone(ManageOp.RelayTest(router), m, null, text = "中转的延迟：HK-A 182 毫秒"))
        assertEquals("「" + m + "」还没测完延迟，请稍后再试", Texts.managePending(ManageOp.RelayTest(router), m))
        assertEquals("「" + m + "」正在测速，完成后会自动更新", Texts.managePending(ManageOp.RelaySpeed(router, "abcdef"), m))
        assertEquals("Team 已没有这个中转，列表已刷新", Texts.manageFailure(ManageOp.RelayUse(router, "abcdef"), "relay_gone", ""))
        assertEquals("测速失败：Cloudflare 的地址一个都连不上", Texts.manageFailure(ManageOp.RelaySpeed(router, "abcdef"), "relay_speed", "Cloudflare 的地址一个都连不上"))
    }

    /**
     * 代理中转那一块的字：哪些节点（名字给全了的都写，多的写前两个和一共几个）、优选 IP 几个、什么时候定的，选单里的一项，测延迟的结果分两行
     */
    @Test
    fun relayTexts() {
        val now = 1_800_000_000.0
        fun relay(nodes: List<String>, count: Int) = HostRelay(HostRelay.Place.Local, emptyList(), HostRelay.direct, nodes, count, false)
        assertEquals("节点怎么连", Texts.relayLabel(relay(emptyList(), 0)))
        assertEquals("US-A、US-B 怎么连", Texts.relayLabel(relay(listOf("US-A", "US-B"), 2)))
        assertEquals("US-A、US-B 等 4 个节点怎么连", Texts.relayLabel(relay(listOf("US-A", "US-B", "US-C"), 4)))
        val away = relay(emptyList(), 0).copy(away = listOf("US-A", "US-B"), awayCount = 2, awayBy = "书房组")
        assertEquals("US-A、US-B 在几个 Team 里都要经中转连，现在经「书房组」的中转连", Texts.relayAway(away))
        assertEquals("US-A、US-B 等 5 个节点在几个 Team 里都要经中转连，现在经别的 Team 的中转连", Texts.relayAway(away.copy(awayCount = 5, awayBy = null)))
        assertTrue(away.allAway && !away.copy(count = 1).allAway && !relay(emptyList(), 0).allAway)
        val cf = HostRelay.Hop("9e6c92", "SG-CF", cf = true, ips = 5, at = now - 3 * 86400, tested = true)
        assertEquals("SG-CF 的优选 IP：5 个，3 天前测的", Texts.relayIPs(cf, now))
        assertEquals("SG-CF 的优选 IP：2 个，刚刚自己填的", Texts.relayIPs(cf.copy(ips = 2, at = now - 10, tested = false), now))
        assertEquals("SG-CF 没有优选 IP，连的是它自己的域名", Texts.relayIPs(cf.copy(ips = 0, at = null), now))
        assertEquals("经 SG-CF（Cloudflare）", Texts.relayChoice(cf))
        assertEquals("经 HK-A", Texts.relayChoice(HostRelay.Hop("2890d7", "HK-A")))
        assertEquals("IP 地址，几个用空格或逗号隔开，先用前面的。保存后换掉现在的 5 个。", Texts.relayIPsMessage(cf))
        assertEquals("IP 地址，几个用空格或逗号隔开，先用前面的。", Texts.relayIPsMessage(cf.copy(ips = 0)))
        assertEquals("没有修改：只能填 IP 地址，最多 10 个", Texts.relayIPsBad)
        assertEquals(listOf("中转的延迟：HK-A 182 毫秒", "节点的延迟（经 HK-A）：US-A 240 毫秒"), Texts.relayDelays("中转的延迟：HK-A 182 毫秒；节点的延迟（经 HK-A）：US-A 240 毫秒"))
        assertTrue(Texts.relayDelays("").isEmpty())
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
                model.launch(t, p, who, null, "先看看")
            }
            assertNull(why)
            assertEquals(listOf(Triple(60, 20, "先看看" as String?)), b.asked)
            assertEquals("没打开的不带并行评审", listOf(false), b.reviews)
            assertEquals("模板写了文件夹的不带", listOf(null as String?), b.dirs)
            val term = model.state.value.terminal ?: throw AssertionError("没打开新会话的终端")
            assertNull("起来了关掉那一页", model.state.value.launchFor)
            assertEquals("个人", term.session.info.name)
            runBlocking(main) { term.sized(60, 20) }
            assertTrue(b.links.made.single().fresh)
        }
    }

    /**
     * 启动时打开并行评审：电脑上选好了由谁评审的那几种工具的模板才有这个开关（说明里的 rv；旧版的 cca 没有），去掉了评审账号的跟着没有；打开了请电脑带上，
     * 起的会话说谁在评；评审账号没了的，列表刷新一次、说怎么办
     */
    @Test
    fun launchWithReview() {
        val b = Hosted()
        withModel(b) { model, main ->
            val (p, air) = model.state.value.peers
            fun info() = model.state.value.launcher(p)?.info ?: throw AssertionError("没有启动器")
            assertEquals(mapOf("claude" to "codex", "codex" to "claude"), info().reviews)
            assertNull("旧版的 cca", model.state.value.launcher(air)?.info?.reviews)
            val t = info().templates.first { it.name == "整理笔记" }
            assertEquals("claude", info().reviewerFor(t))
            assertEquals("每做完一轮，请电脑上选好的 Claude 账号看一遍，做很久的一轮中途也看：对话会发给它，用这个账号的额度。只对这次启动的会话生效。", Texts.reviewLaunchNote("claude"))
            assertNull(runBlocking(main) { model.launch(t, p, info().accountsFor(t)?.single(), null, null, review = true) })
            assertEquals(listOf(true), b.reviews)
            runBlocking(main) { model.fetch() }
            val made = model.state.value.listing(p)?.sessions?.first { it.sid == model.state.value.terminal?.session?.sid }
            assertEquals("Claude", made?.info?.review?.by)
            // Codex 的会话不请评审了：这个模板没有开关了，别的工具的还有
            model.manage(ManageOp.Reviewer(null, "codex"), p)
            waitFor("去掉了 Codex 的评审账号") { info().takeIf { it.reviews == mapOf("claude" to "codex") } }
            assertNull(info().reviewerFor(t))
        }
        val gone = Hosted(refuse = LaunchResult.Refused("no_reviewer", ""))
        withModel(gone) { model, main ->
            val p = model.state.value.peers.first()
            val info = model.state.value.launcher(p)?.info ?: throw AssertionError("没有启动器")
            val t = info.templates.first { it.name == "整理笔记" }
            val why = runBlocking(main) { model.launch(t, p, info.accountsFor(t)?.single(), null, null, review = true) }
            assertEquals("no_reviewer", why?.first)
            assertTrue(why?.second.toString(), why?.second?.contains("不打开「并行评审」再启动") == true)
        }
    }

    /** 没起成：那一页开着时原因交给那一页（换了选择就不说了）；那一页关了的弹出来说 */
    @Test
    fun launchFailureGoesToTheSheetOrAToast() {
        val b = Hosted(refuse = LaunchResult.Refused("no_dir", ""), gate = CountDownLatch(1))
        withModel(b) { model, _ ->
            val s = model.state.value
            val p = s.peers.first()
            val t = s.launcher(p)?.info?.templates?.first { it.name == "整理笔记" } ?: throw AssertionError("没有模板")
            model.openLaunch(LaunchTarget(p))
            model.startLaunch(t, p, null, null, null)
            assertTrue(p.pid in model.state.value.launching)
            b.gate.countDown()
            val why = waitFor("那一页上说没起成") { model.state.value.launchFailure[p.pid] }
            assertEquals(Texts.launchFailure("no_dir", ""), why)
            assertFalse(p.pid in model.state.value.launching)
            assertNull("开着那一页时不弹", model.state.value.toast)
            model.clearLaunchFailure(p)
            assertNull(model.state.value.launchFailure[p.pid])
            model.openLaunch(null)
            model.startLaunch(t, p, null, null, null)
            val toast = waitFor("弹出来说") { model.state.value.toast }
            assertEquals("没能在「" + p.name + "」上新建会话：" + Texts.launchFailure("no_dir", ""), toast.text)
            assertEquals(Toast.Style.Warning, toast.style)
            assertEquals("文件夹是模板写的：没有项目可问", 0, b.looked.get())
        }
    }

    /** 模板没写文件夹：先问那台电脑能选哪些项目，选的那个带去启动，新会话就在那里 */
    @Test
    fun launchInAChosenProject() {
        val b = Hosted()
        withModel(b) { model, main ->
            val s = model.state.value
            val p = s.peers.first()
            val info = s.launcher(p)?.info ?: throw AssertionError("没有启动器")
            assertEquals(listOf("修 bug" to true, "整理笔记" to false, "先写方案" to true), info.templates.map { it.name to it.pick })
            assertNull("还没问过", s.projects[p.pid])
            model.loadProjects(p)
            val all = waitFor("问到了能选的项目") { model.state.value.projects[p.pid] }
            assertEquals(DemoLaunch.projects, all)
            assertTrue(model.state.value.let { it.projectsAsking.isEmpty() && it.projectsFailure.isEmpty() })
            val t = info.templates.first { it.name == "先写方案" }
            val who = info.accountsFor(t)!!.first { it.name == "API" }
            assertNull(runBlocking(main) { model.launch(t, p, who, "~/Projects/blog", null) })
            assertEquals(listOf("~/Projects/blog" as String?), b.dirs)
            assertEquals("API" to "~/Projects/blog", model.state.value.terminal?.session?.info?.let { it.name to it.cwd })
            runBlocking(main) { model.fetch() }
            val sid = model.state.value.terminal?.session?.sid
            assertEquals("~/Projects/blog", model.state.value.listing(p)?.sessions?.first { it.sid == sid }?.info?.cwd)
        }
    }

    /** 没问到能选的项目：说原因，上次问到的留着；授权目录没了的顺手刷新列表。再问到了就不说了 */
    @Test
    fun projectsThatCannotBeRead() {
        val b = Hosted()
        withModel(b) { model, main ->
            val p = model.state.value.peers.first()
            fun why() = model.state.value.projectsFailure[p.pid]
            b.listed = ProjectsResult.Failed(RemoteFailure("timeout"))
            runBlocking(main) { model.fetchProjects(p) }
            assertEquals("电脑没有响应，请稍后再试", why())
            assertNull(model.state.value.projects[p.pid])
            b.listed = null
            runBlocking(main) { model.fetchProjects(p) }
            assertNull(why())
            assertEquals(14, model.state.value.projects[p.pid]?.dirs?.size)
            val before = model.state.value.fetchedAt ?: throw AssertionError("没查过列表")
            b.listed = ProjectsResult.Refused("no_roots", "电脑写的一句")
            runBlocking(main) { model.fetchProjects(p) }
            assertEquals("认得的原因码说 App 自己的那句话，不照电脑写的", Texts.launchFailure("no_roots", ""), why())
            assertEquals("上次问到的留着", DemoLaunch.projects, model.state.value.projects[p.pid])
            waitFor("授权目录没了：列表过时了，刷新一次") { model.state.value.fetchedAt?.takeIf { it > before } }
            assertEquals(3, b.looked.get())
            // 没有启动器的电脑不去问
            runBlocking(main) { model.fetchProjects(p.copy(pid = "0".repeat(32))) }
            assertEquals(3, b.looked.get())
        }
    }

    /** 选的项目用不了了（文件夹没了，不在授权目录里了）：说选的那个不行，不说模板，再问一遍能选哪些 */
    @Test
    fun aProjectThatIsGone() {
        for (code in listOf("bad_dir", "no_dir")) {
            val b = Hosted(refuse = LaunchResult.Refused(code, ""))
            withModel(b) { model, _ ->
                val s = model.state.value
                val p = s.peers.first()
                val info = s.launcher(p)?.info ?: throw AssertionError("没有启动器")
                val t = info.templates.first { it.pick }
                val left = LaunchProjects(listOf("~/srv"), listOf("~/srv", "~/srv/api"))
                b.listed = ProjectsResult.Listed(left)
                model.openLaunch(LaunchTarget(p))
                model.startLaunch(t, p, info.accountsFor(t)!!.first(), "~/Projects/blog", null)
                val why = waitFor("那一页上说没起成") { model.state.value.launchFailure[p.pid] }
                assertEquals(Texts.launchFailure(code, "", picked = true, project = true), why)
                assertTrue(why, why.startsWith("选择的项目"))
                assertEquals(left, waitFor("再问一遍能选哪些") { model.state.value.projects[p.pid] })
                assertEquals("那句话还在", why, model.state.value.launchFailure[p.pid])
            }
        }
    }

    /** 能选的项目怎么写：分的组、每一行，没列全的那一句（和 Mac App、iPhone 一样的说法） */
    @Test
    fun projectTexts() {
        val all = DemoLaunch.projects
        assertEquals(
            listOf("最近用过" to 4, "~/Projects" to 6, "~/srv" to 4),
            all.groups().map { Texts.projectGroup(it) to it.dirs.size },
        )
        assertEquals("其他", Texts.projectGroup(LaunchProjects.Group("", listOf("/x"))))
        assertEquals("site" to "~/Projects", Texts.projectRow("~/Projects/site", null))
        assertEquals("notes" to "~", Texts.projectRow("~/notes", null))
        assertEquals("srv" to "/", Texts.projectRow("/srv", null))
        assertEquals("~" to null, Texts.projectRow("~", null))
        assertEquals("Projects" to "授权目录本身", Texts.projectRow("~/Projects", "~/Projects"))
        assertEquals("work/api" to null, Texts.projectRow("~/Projects/work/api", "~/Projects"))
        assertNull(Texts.projectsNote(all))
        assertEquals("另外 12 个没有列出来（太多了）", Texts.projectsNote(all.copy(more = 12)))
        assertEquals(
            "另外 12 个没有列出来（太多了）；有的授权目录没有读到，只能选它本身：电脑可能正在询问是否允许读取",
            Texts.projectsNote(all.copy(more = 12, partial = true)),
        )
        val where = "授权目录在电脑上添加：打开 cca App 的「远程会话」，在「远程启动」中点「添加…」（或在终端运行 cca remote dirs add 文件夹）。"
        assertEquals(where, Texts.projectsFooter(null))
        assertEquals(where, Texts.projectsFooter(all))
        assertEquals("另外 1 个没有列出来（太多了）\n" + where, Texts.projectsFooter(all.copy(more = 1)))
        assertEquals(Texts.launchFailure("denied", ""), Texts.projectsFailure("denied", ""))
        assertEquals("读取太频繁，请过几秒再试", Texts.projectsFailure("rate", ""))
        assertTrue(Texts.projectsFailure("no_roots", "").contains("cca remote dirs add 文件夹"))
        assertTrue(Texts.projectsUnreached("nohost").startsWith("电脑暂时收不到请求"))
        assertEquals("启动时要选择一个项目。列表已刷新，请选择项目后再启动", Texts.launchFailure("need_dir", ""))
        assertEquals("模板写的文件夹没了", "模板的文件夹已不存在，请在电脑上修改这个模板", Texts.launchFailure("no_dir", "", picked = true))
    }

    /**
     * 续接以前的会话（「会话与评审」）：用它原来的账号，也能换一个、带上并行评审；等着回话时那一行写着，别的也先不让点；起来了打开它的终端
     * （fresh：服务器上可能还没有它），接上以前先写着以前的内容简介、目录
     */
    @Test
    fun resumingAPastSession() {
        val b = Hosted()
        withModel(b) { model, main ->
            val s = model.state.value
            val (studio, air) = s.peers
            val one = past(s, "给订单接口加幂等键")
            val mine = s.resumeAccount(one)
            assertEquals("工作", mine?.name)
            assertEquals("别的账号；Team 不再分配、还没定的（「备用」）不列", listOf("API"), s.resumeAccounts(one).map { it.name })
            assertEquals("codex", s.resumeReviewer(one))
            assertTrue(s.resumeReady(one) && SessionResume.offered(s, one, mine))
            assertNull(SessionResume.note(s, one, mine))
            model.grid.guess = 60 to 20
            model.startResume(one)
            assertEquals(mapOf(studio.pid to one.resume.id), model.state.value.resuming)
            assertFalse("等着它回话", model.state.value.resumeReady(one))
            model.startResume(one) // 等着时再点的不算
            val term = waitFor("打开了它的终端") { model.state.value.terminal }
            waitFor("不等了") { model.state.value.takeIf { it.resuming.isEmpty() && it.launching.isEmpty() } }
            assertEquals(listOf(one.resume.id to null), b.resumed)
            assertEquals(listOf(Triple(60, 20, null as String?)), b.asked)
            assertEquals(listOf(false), b.reviews)
            assertEquals(listOf("工作", "~/srv/api", "给订单接口加幂等键"), term.session.info.let { listOf(it.name, it.cwd, it.topic) })
            runBlocking(main) { term.sized(60, 20) }
            assertTrue(b.links.made.single().fresh)
            // 换一个账号、带并行评审：带上换成的那个，起的会话说谁在评
            val other = s.resumeAccounts(one).single()
            assertNull(runBlocking(main) { model.resume(one, other, review = true) })
            assertEquals(one.resume.id to other.id, b.resumed.last())
            assertEquals(true, b.reviews.last())
            val again = model.state.value.terminal?.session ?: throw AssertionError("没打开终端")
            assertEquals("API", again.info.name)
            runBlocking(main) { model.fetch() }
            assertEquals("ChatGPT", model.state.value.listing(studio)?.sessions?.first { it.sid == again.sid }?.info?.review?.by)
            // 评审自己的对话续接不了；旧一些的 cca 没有这一样，也不说怎么打开
            val rows = Pages.costSessions(s.hostStatuses()).groups.flatMap { it.items }
            assertTrue(rows.filter { it.session.reviewOf != null || it.peer.pid == air.pid }.all { it.session.resume == null && !SessionResume.ask(s, it) })
            // 4.2.6、4.2.7 的 cca 没让这台手机续接（那两版要另外打开）：能操作的说怎么办，只看的不说
            fun asks(allow: String): Set<Boolean> {
                val st = s.status(studio) ?: throw AssertionError("没放上来账号")
                val l = s.listings.getValue(studio.pid)
                val off = s.copy(listings = s.listings + (studio.pid to l.copy(status = st.copy(canResume = false, allow = allow))))
                return rows.filter { it.peer.pid == studio.pid && it.session.reviewOf == null }.map { SessionResume.ask(off, it) }.toSet()
            }
            assertEquals(setOf(true) to setOf(false), asks("control") to asks("view"))
            assertEquals("能操作的就能续接：设置里不另外写", "cca 3.8.1 · 可以操作 · 可以远程管理", Texts.peerHost(s.status(studio)))
        }
    }

    /** 原来的账号用不了（认不出是谁的、已经不在那台电脑上了）：先选一个；没续接成的弹出来说，说列表过时了的顺手刷新 */
    @Test
    fun resumingNeedsAnotherAccountOrFails() {
        val b = Hosted()
        withModel(b) { model, main ->
            val s = model.state.value
            val studio = s.peers.first()
            val unknown = past(s, null)
            assertNull(s.resumeAccount(unknown))
            assertEquals(listOf("工作", "API"), s.resumeAccounts(unknown).map { it.name })
            assertEquals(Texts.resumeWhy, SessionResume.note(s, unknown, null))
            assertEquals("need_account", runBlocking(main) { model.resume(unknown) }?.first)
            // 演示里这个会话没有记下文件夹：选了账号也说为什么不行
            model.startResume(unknown, s.resumeAccounts(unknown).first())
            val toast = waitFor("弹出来说") { model.state.value.toast }
            assertEquals("没能续接「" + studio.name + "」上的会话：没有记下这个会话原来在哪个文件夹：只能在电脑的终端里续接（cca resume）", toast.text)
            assertEquals(Toast.Style.Warning, toast.style)
            // 还开着的那个（评审导图最前面的）
            val open = Pages.reviews(s.hostStatuses()).items.first()
            val running = PastSession(open.peer, open.review.tool, open.review.resume ?: throw AssertionError("续接不了"), open.review.topic, open.review.dir)
            assertEquals("个人", s.resumeAccount(running)?.name)
            assertEquals("running" to Texts.resumeFailure("running", "", picked = false), runBlocking(main) { model.resume(running) })
            // 那个账号从电脑上没了：变成先选一个
            val st = s.status(studio) ?: throw AssertionError("没放上来账号")
            val gone = s.copy(
                listings = s.listings + (studio.pid to s.listings.getValue(studio.pid).copy(status = st.copy(accounts = st.accounts.filter { it.name != "工作" }))),
            )
            val one = past(gone, "给订单接口加幂等键")
            assertNull(gone.resumeAccount(one))
            assertEquals(listOf("API"), gone.resumeAccounts(one).map { it.name })
            assertNull("没打开终端", model.state.value.terminal)
        }
    }

    /** 原来的账号 Team 不再分配、还没定删除还是保留：不接着用它，也不列进能选的；请了的电脑也不让。定了保留的照旧用它 */
    @Test
    fun resumingWithADroppedAccount() {
        val b = Hosted()
        withModel(b) { model, main ->
            val s = model.state.value
            val studio = s.peers.first()
            val spare = s.status(studio)?.accounts?.first { it.name == "备用" } ?: throw AssertionError("没有「备用」")
            assertNotNull("还没定", spare.dropped)
            val one = past(s, "把安装说明改成三步，配上截图")
            assertNull(one.resume.account)
            assertNull(s.resumeAccount(one))
            assertEquals(Texts.resumeWhy, SessionResume.note(s, one, null))
            assertEquals(listOf("工作", "API"), s.resumeAccounts(one).map { it.name })
            assertEquals("dropped" to Texts.resumeFailure("dropped", "", picked = true), runBlocking(main) { model.resume(one, spare) })
            val l = s.resumer(studio) ?: throw AssertionError("没有启动器")
            assertTrue(b.demo.manage(studio, l, ManageOp.TeamDropped(spare.id, DroppedChoice.Keep)) is ManageResult.Done)
            runBlocking(main) { model.fetch() }
            val kept = model.state.value
            val same = past(kept, "把安装说明改成三步，配上截图")
            assertEquals("备用", kept.resumeAccount(same)?.name)
            assertNull(SessionResume.note(kept, same, kept.resumeAccount(same)))
            assertEquals(listOf("备用", "API"), kept.resumeAccounts(past(kept, "给订单接口加幂等键")).map { it.name })
        }
    }

    /** 续接前发现风险：同远程启动，在手机上问；选了照样启动的带上授权再请一次，账号、并行评审照旧 */
    @Test
    fun riskBeforeResuming() {
        val prompt = LaunchRiskPrompt(
            scope = "risk_repo_handoff:claude",
            title = "这个项目刚换过账号",
            text = "容易被关联",
            choices = listOf(LaunchRiskPrompt.Choice("risk_conflict:once", "这次照样启动")),
        )
        val b = Hosted(refuse = LaunchResult.RiskConfirm(prompt))
        withModel(b) { model, main ->
            val s = model.state.value
            val one = past(s, "给订单接口加幂等键")
            val other = s.resumeAccounts(one).single()
            model.startResume(one, other, review = true)
            val ask = waitFor("弹出风控确认框") { model.state.value.launchRiskAsk }
            assertNull(model.state.value.toast)
            waitFor("不等了") { model.state.value.takeIf { it.resuming.isEmpty() } }
            model.answerLaunchRisk(ask, "risk_conflict:once")
            val term = waitFor("带上授权再请一次，打开终端") { model.state.value.terminal }
            assertEquals("API", term.session.info.name)
            assertEquals(List(2) { one.resume.id to other.id }, b.resumed)
            assertEquals(listOf(null, "risk_conflict:once"), b.grants)
            assertEquals(listOf(true, true), b.reviews)
            waitFor("不等了") { model.state.value.takeIf { it.resuming.isEmpty() } }
            runBlocking(main) { model.leaveTerminal() }
        }
    }

    /** 没续接成的几句：和模板无关的照续接说，换了账号的照挑的那个说；电脑写了原因的照它写的 */
    @Test
    fun resumeTexts() {
        assertEquals("用 工作 续接", Texts.resumeWith("工作"))
        assertEquals("由电脑上选好的 ChatGPT 账号评审", Texts.resumeReviewNote("codex"))
        assertTrue(Texts.resumeFailure("denied", "", false).contains("cca remote allow 手机名称 control"))
        assertEquals("这个会话原来的文件夹已不存在", Texts.resumeFailure("no_dir", " ", false))
        assertEquals("这个会话原来的文件夹不在了：~/srv", Texts.resumeFailure("no_dir", "这个会话原来的文件夹不在了：~/srv", false))
        for (code in listOf("no_account", "other_hub", "account_busy")) {
            assertTrue(code, Texts.resumeFailure(code, "", false).startsWith("原来的账号"))
            assertEquals(code, Texts.launchFailure(code, "", picked = true), Texts.resumeFailure(code, "", true))
        }
        assertEquals("启动失败（weird）", Texts.resumeFailure("weird", "", false))
        assertTrue(Texts.resumeUnreached("nohost").startsWith("电脑暂时收不到请求"))
        assertEquals("电脑没有响应。会话可能已经启动，请稍后在列表中查看", Texts.resumeUnreached("timeout"))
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
     * Team 不再分配的账号（「备用」：书房组不给了，那台电脑上的 cca 能删除）：保留的以后不再问；已经定过的再请，电脑回 no_account，说已经处理
     * 过了（顺手刷新）。删除先照电脑上的 cca 问一句（和 cca rm 一样：红的「删除」），不同意什么都不做，同意了带着同意再请、从列表里拿掉；
     * 移出账号列表（以前的 cca 只能这样）也从列表里拿掉
     */
    @Test
    fun droppedAccountKeptDeletedOrParked() {
        val who = Texts.toolName("claude") + " 账号 备用"
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun spare() = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "备用" }
            val a = spare() ?: throw AssertionError("没有「备用」")
            assertEquals("书房组", a.dropped?.name)
            assertTrue("那台电脑上的 cca 能删除", a.dropped?.canDelete == true)
            model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Keep), p)
            val kept = waitFor("保留了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：已保留 " + who, kept.text)
            runBlocking(main) { model.fetch() }
            assertNull("保留的不再问", spare()?.dropped)
            model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Park), p)
            val again = waitFor("已经处理过了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("这个账号已经处理过了（Team 重新分配了它，或者已在电脑上选择过），列表已刷新", again.text)
            assertTrue("还在列表里", spare() != null)
        }
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun listed(id: String) = model.state.value.status(p)?.accounts?.any { it.id == id } == true
            val a = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "备用" } ?: throw AssertionError("没有「备用」")
            model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Delete(false)), p)
            val ask = waitFor("电脑问的那一句") { model.state.value.manageAsk }
            assertEquals(ManageOp.TeamDropped(a.id, DroppedChoice.Delete(true)), ask.op)
            assertEquals("删除账号", ask.title)
            assertEquals("删除 $who？", ask.question)
            assertEquals("删除", ask.confirm)
            assertTrue("删了要重新登录：红的", ask.destructive)
            assertNull(model.state.value.managingOp(p))
            model.answer(ask, yes = false)
            assertNull(model.state.value.manageAsk)
            assertNull("不同意：不再请电脑", model.state.value.managingOp(p))
            runBlocking(main) { model.fetch() }
            assertTrue("不同意：还在列表里", listed(a.id))
            model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Delete(false)), p)
            model.answer(waitFor("再问一次") { model.state.value.manageAsk }, yes = true)
            val deleted = waitFor("删了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：已删除 " + who, deleted.text)
            runBlocking(main) { model.fetch() }
            assertFalse("删了的从列表里拿掉", listed(a.id))
        }
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            val a = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "备用" } ?: throw AssertionError("没有「备用」")
            model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Park), p)
            val parked = waitFor("移出了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：已将 1 个账号移出账号列表（登录信息仍保留，Team 重新分配时无需再次登录）", parked.text)
            runBlocking(main) { model.fetch() }
            assertNull("移出的从列表里拿掉", model.state.value.status(p)?.accounts?.firstOrNull { it.id == a.id })
        }
    }

    /**
     * 检测模型：电脑先回「开始做了」（底下说正在检测），记下请的时候（账号页那一节照它说「正在检测」），下一轮账号的状态里电脑正在检测（fpb）；
     * 正在检测、2 小时内检测过的再请，电脑不检测，照 cca 说的那句说；不能检测的（第三方 API 账号）电脑回 unsupported
     */
    @Test
    fun fingerprintStartsAndWaits() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有「$name」")
            // 每次等新的那一句（上一句还浮着时别拿错）
            var seen = model.state.value.toast?.id
            fun warned(what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning && it.id != seen } }
                seen = t.id
                return t.text
            }
            val spare = acct("备用")
            assertNull("还没检测过", spare.fingerprint)
            assertTrue(spare.fingerprintCan)
            assertNull(model.state.value.fingerprintAsked(p, spare, nowEpoch()))
            model.manage(ManageOp.Fingerprint(spare.id), p)
            assertEquals(ManageOp.Fingerprint(spare.id), model.state.value.managingOp(p))
            val pending = waitFor("开始做了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Info } }
            assertEquals("「" + p.name + "」正在检测模型，完成后会自动更新", pending.text)
            val at = model.state.value.fingerprintAsks[p.pid + "/" + spare.id] ?: throw AssertionError("没记下请的时候")
            assertEquals(at, model.state.value.fingerprintAsked(p, spare, nowEpoch()))
            runBlocking(main) { model.fetch() }
            val busy = acct("备用")
            assertEquals("电脑正在检测", p.name, busy.fingerprintBusy?.by)
            assertTrue(busy.fingerprintBusy?.here == true)
            assertEquals(at, model.state.value.fingerprintAsked(p, busy, nowEpoch()))
            model.manage(ManageOp.Fingerprint(spare.id), p)
            assertEquals("正在检测的不再检测", "这个账号正在检测", warned("正在检测"))
            // 「个人」40 分钟前在 MacBook Air 上检测过：2 小时内不再检测（cca 说几点在哪台设备上检测过、几点以后可以再检测）
            val personal = acct("个人")
            model.manage(ManageOp.Fingerprint(personal.id), p)
            val recent = warned("刚检测过")
            assertTrue(recent, recent.contains(" 在 MacBook Air 上检测过，") && recent.endsWith(" 以后可以再检测"))
            assertNull("没开始的不记", model.state.value.fingerprintAsks[p.pid + "/" + personal.id])
            model.manage(ManageOp.Fingerprint(acct("API").id), p)
            assertEquals("这个账号不能检测模型", warned("不能检测"))
        }
    }

    /**
     * 远程管理的「模型检测的阈值」：请电脑改（演示的和真的 cca 说一样的话：改好了、本来就是、改回默认了），下一轮账号的状态里那台电脑的阈值
     * 变了，已有的结果也照新的说（「工作」的 Opus 回答像要的模型的比例是 12%：阈值改成 10% 就正常了）
     */
    @Test
    fun fingerprintThresholdChanges() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            var seen = model.state.value.toast?.id
            fun done(what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.id != seen } }
                seen = t.id
                return t.text
            }
            fun work() = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "工作" }?.fingerprint ?: throw AssertionError("「工作」没检测过")
            assertEquals(listOf("ok", "downgraded"), work().models.map { it.verdict })
            model.manage(ManageOp.FpThreshold("codex", 70), p)
            assertEquals("「" + p.name + "」已改好：ChatGPT 的回答像要的模型的比例不到 70% 算疑似降智，已有的结果也照这个说", done("改好了"))
            runBlocking(main) { model.fetch() }
            assertEquals(70, model.state.value.status(p)?.fpThreshold?.percent("codex"))
            model.manage(ManageOp.FpThreshold("codex", 70), p)
            assertEquals("「" + p.name + "」ChatGPT 的阈值本来就是 70%", done("本来就是"))
            model.manage(ManageOp.FpThreshold("claude", 10), p)
            done("改成 10%")
            runBlocking(main) { model.fetch() }
            val low = work()
            assertEquals(listOf("ok", "ok"), low.models.map { it.verdict })
            assertEquals(listOf(10, 10), low.models.map { it.threshold })
            assertEquals("Opus", low.models[1].like)
            model.manage(ManageOp.FpThreshold("claude", 60), p)
            assertEquals("「" + p.name + "」已改回默认：Claude 的回答像要的模型的比例不到 60% 算疑似降智，已有的结果也照这个说", done("改回默认"))
            runBlocking(main) { model.fetch() }
            assertEquals(listOf("ok", "downgraded"), work().models.map { it.verdict })
            assertEquals("Sonnet", work().models[1].like)
        }
    }

    /** 会话限制：演示里和真的 cca 一样改（改好了、本来就是、改回默认了各说一句），改了以后电脑放上来的账号的状态里就是新的 */
    @Test
    fun sessionLimitChanges() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            var seen = model.state.value.toast?.id
            fun done(what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.id != seen } }
                seen = t.id
                return t.text
            }
            fun max() = listOf("claude_max", "max").map { model.state.value.status(p)?.sessionLimits?.items?.get(it)?.value }
            assertEquals(listOf(5, 10), max())
            model.manage(ManageOp.SessionLimit("claude_max", 3), p)
            assertEquals("「" + p.name + "」已改好：Claude 单账号同时运行的会话最多 3 个", done("改好了"))
            runBlocking(main) { model.fetch() }
            assertEquals("只改 Claude 的", listOf(3, 10), max())
            model.manage(ManageOp.SessionLimit("claude_max", 3), p)
            assertEquals("「" + p.name + "」本来就是：Claude 单账号同时运行的会话最多 3 个", done("本来就是"))
            model.manage(ManageOp.SessionLimit("claude_max", 5), p)
            assertEquals("「" + p.name + "」已改回默认：Claude 单账号同时运行的会话最多 5 个", done("改回默认"))
            runBlocking(main) { model.fetch() }
            assertEquals(listOf(5, 10), max())
        }
    }

    /** 并行评审：演示里和真的 cca 一样换（请谁、用什么模型、本来就是、关掉了各说一句），换了以后电脑放上来的账号的状态里就是新的；Claude 账号不能当评审 */
    @Test
    fun reviewerChanges() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            var seen = model.state.value.toast?.id
            fun said(style: Toast.Style, what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == style && it.id != seen } }
                seen = t.id
                return t.text
            }
            fun now() = model.state.value.status(p)?.reviewer
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有账号「$name」")
            fun knobs() = model.state.value.status(p)?.reviewerKnobs?.now
            // 演示里本来请着「个人」，用默认的模型
            assertEquals(HostReviewer.Account("codex", acct("个人").id), now())
            model.manage(ManageOp.Reviewer(acct("个人").id), p)
            assertEquals("「" + p.name + "」：本来就是：ChatGPT（个人），用 gpt-6.3-astra · xhigh · Fast", said(Toast.Style.Success, "本来就是"))
            model.manage(ManageOp.ReviewerKnob(acct("个人").id, ReviewerKnob.Model("gpt-6.2-sol")), p)
            assertEquals("「" + p.name + "」：评审改用 gpt-6.2-sol · xhigh · Fast：正在评审的会话从下一次起用它", said(Toast.Style.Success, "换了模型"))
            model.manage(ManageOp.ReviewerKnob(acct("个人").id, ReviewerKnob.Fast(false)), p)
            assertEquals("「" + p.name + "」：评审改用 gpt-6.2-sol · xhigh：正在评审的会话从下一次起用它", said(Toast.Style.Success, "关了快速模式"))
            runBlocking(main) { model.fetch() }
            assertEquals(ReviewerKnobs("gpt-6.2-sol", "xhigh"), knobs())
            model.manage(ManageOp.ReviewerKnob(acct("个人").id, ReviewerKnob.Model(null)), p)
            assertEquals("「" + p.name + "」：评审改用 gpt-6.3-astra · xhigh：正在评审的会话从下一次起用它", said(Toast.Style.Success, "改回默认的模型"))
            model.manage(ManageOp.Reviewer(acct("工作").id), p)
            assertEquals("这个账号不能当评审（只有 ChatGPT、Gemini 账号可以）", said(Toast.Style.Warning, "Claude 账号"))
            model.manage(ManageOp.Reviewer(null), p)
            assertEquals("「" + p.name + "」：Claude Code 的会话不请评审了：正在评审的会话也停下", said(Toast.Style.Success, "不选了"))
            runBlocking(main) { model.fetch() }
            assertEquals(HostReviewer.Off, now())
            assertNull("没选时没有模型可换", knobs())
            model.manage(ManageOp.Reviewer(null), p)
            assertEquals("「" + p.name + "」：本来就是：没选", said(Toast.Style.Success, "本来就没选"))
            model.manage(ManageOp.Reviewer(acct("个人").id), p)
            assertEquals(
                "「" + p.name + "」：Claude Code 的会话由 ChatGPT（个人）评审，用 gpt-6.3-astra · xhigh。启动时打开了的会话才评审（终端里是 cca --review）：每一轮的对话会发给 OpenAI，用这个账号的额度",
                said(Toast.Style.Success, "换好了"),
            )
            // 三种工具的会话各是一份（cca codex reviewer、cca agy reviewer）：Codex 的会话请着 Claude 的「工作」，ChatGPT 账号评不了 Codex 的会话
            fun block(tool: String) = model.state.value.status(p)?.reviewers?.firstOrNull { it.tool == tool }
            val work = model.state.value.status(p)?.accounts?.firstOrNull { it.name == "工作" && it.tool == "claude" } ?: throw AssertionError("没有 Claude 的「工作」")
            model.manage(ManageOp.Reviewer(work.id, "codex"), p)
            assertEquals("「" + p.name + "」：本来就是：Claude（工作），用 opus · xhigh", said(Toast.Style.Success, "Codex 的会话本来就是"))
            model.manage(ManageOp.Reviewer(acct("个人").id, "codex"), p)
            assertEquals("这个账号不能当评审（只有 Claude、Gemini 账号可以）", said(Toast.Style.Warning, "同一种工具的账号"))
            model.manage(ManageOp.ReviewerKnob(work.id, ReviewerKnob.Model("sonnet"), "codex"), p)
            assertEquals("「" + p.name + "」：评审改用 sonnet · xhigh：正在评审的会话从下一次起用它", said(Toast.Style.Success, "Codex 的会话换了模型"))
            runBlocking(main) { model.fetch() }
            assertEquals(ReviewerKnobs("sonnet", "xhigh"), block("codex")?.knobs?.now)
            assertEquals("Claude Code 的那一份不跟着变", ReviewerKnobs("gpt-6.3-astra", "xhigh"), knobs())
            model.manage(ManageOp.Reviewer(null, "codex"), p)
            assertEquals("「" + p.name + "」：Codex 的会话不请评审了：正在评审的会话也停下", said(Toast.Style.Success, "Codex 的会话不选了"))
            model.manage(ManageOp.Reviewer(work.id, "agy"), p)
            assertEquals(
                "「" + p.name + "」：Antigravity 的会话由 Claude（工作）评审，用 opus · xhigh。启动时打开了的会话才评审（终端里是 cca agy --review）：每一轮的对话会发给 Anthropic，用这个账号的额度",
                said(Toast.Style.Success, "Antigravity 的会话换好了"),
            )
            runBlocking(main) { model.fetch() }
            assertEquals(listOf(HostReviewer.Account("codex", acct("个人").id), HostReviewer.Off, HostReviewer.Account("claude", work.id)), HostReviewer.reviewed.map { block(it)?.reviewer })
            assertEquals("旧版的手机看的还是 Claude Code 的那一份", block("claude")?.reviewer, now())
        }
    }

    /**
     * 代理中转：演示里和真的 cca relay 一样说（换了、记下了等路由器同步）；换了以后电脑放上来的状态里就是新的，路由器那一边的优选 IP 改了
     * 说「有修改还没写到路由器上」；测延迟的结果记在 App 里（那一块照着写），换了中转、优选 IP 就不算数了
     */
    @Test
    fun relayChangesAndTests() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            val router = HostRelay.Place.Router
            var seen = model.state.value.toast?.id
            fun done(what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.id != seen } }
                seen = t.id
                return t.text
            }
            fun relay() = model.state.value.status(p)?.relays?.firstOrNull() ?: throw AssertionError("没有代理中转")
            assertEquals(router, relay().place)
            assertEquals("9e6c92", relay().use)
            assertEquals(listOf("HK-A", "SG-CF"), relay().hops.map { it.name })
            assertEquals("US-A、US-B 等 4 个节点怎么连", Texts.relayLabel(relay()))
            assertFalse(relay().waiting)
            model.manage(ManageOp.RelayUse(router, HostRelay.direct), p)
            assertEquals("「" + p.name + "」：「示例 Team」的账号不经中转，直接连（路由器）", done("换了"))
            runBlocking(main) { model.fetch() }
            assertEquals(HostRelay.direct, relay().use)
            model.manage(ManageOp.RelayTest(router), p)
            assertEquals("「" + p.name + "」的中转测好了延迟", done("测好了"))
            assertEquals(
                listOf("中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上", "节点的延迟（直连）：US-A 240 毫秒，US-B 251 毫秒，US-C 连不上"),
                model.state.value.relayDelays(p, router),
            )
            model.manage(ManageOp.RelayIPs(router, "9e6c92", listOf("192.0.2.1", "192.0.2.2")), p)
            assertEquals("「" + p.name + "」：已记下，路由器下次同步以后生效：同步要重载路由器上的 Clash，请在电脑上操作", done("记下了"))
            // 换过优选 IP：测的延迟不算数了
            assertTrue(model.state.value.relayDelays(p, router).isEmpty())
            runBlocking(main) { model.fetch() }
            val cf = relay().hops.first { it.cf }
            assertEquals(2, cf.ips)
            assertFalse(cf.tested)
            assertTrue(relay().waiting)
            // 几个 Team 都要经中转连的节点改成优先用这个 Team 的：路由器那一边的一样只记下，以后都经它的
            assertEquals("US-D 在几个 Team 里都要经中转连，现在经「书房组」的中转连", Texts.relayAway(relay()))
            model.manage(ManageOp.RelayPrefer(router), p)
            assertEquals("「" + p.name + "」：已记下，路由器下次同步以后生效：同步要重载路由器上的 Clash，请在电脑上操作", done("改成优先用这个 Team 的"))
            runBlocking(main) { model.fetch() }
            assertEquals(listOf(5, 0), listOf(relay().count, relay().awayCount))
            // 内置代理那一边这台电脑没有：Team 删了的一样回 relay_gone
            model.manage(ManageOp.RelayTest(HostRelay.Place.Local), p)
            val refused = waitFor("没有这一边") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning && it.id != seen } }
            assertEquals("Team 已没有这个中转，列表已刷新", refused.text)
        }
    }

    /**
     * 浏览器资料：备份照做（做完说电脑上的 cca 说的那句，新的一份排在最前）；恢复先照电脑上的 cca 问（默认恢复，不是红的），同意了带着同意
     * 再请一次，现在的先自动备份一份；还没打开过的（「备用」）电脑说没有要备份的；没有的那一份电脑回 browser_none
     */
    @Test
    fun browserBackupAndRestore() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有「$name」")
            fun browser() = acct("工作").browser ?: throw AssertionError("「工作」没有浏览器资料")
            val work = acct("工作")
            val before = browser()
            assertEquals(2, before.backups.size)
            model.manage(ManageOp.BrowserBackup(work.id), p)
            val done = waitFor("备份好了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：在这台 Mac 上备份好了 工作 的浏览器资料（" + Texts.browserSize(before.backups.first().size + 12_288) + "）", done.text)
            runBlocking(main) { model.fetch() }
            assertEquals("新的一份排在最前", 3, browser().backups.size)
            assertNull("手动备份的", browser().backups.first().auto)
            // 恢复原来最新的那一份：电脑上的 cca 先问
            val old = before.backups.first()
            val at = DemoAccounts.minute(old.atEpoch)
            model.manage(ManageOp.BrowserRestore(work.id, old.id, false), p)
            val ask = waitFor("电脑问的那一句") { model.state.value.manageAsk }
            assertEquals(ManageOp.BrowserRestore(work.id, old.id, true), ask.op)
            assertEquals("恢复 工作 的浏览器资料", ask.title)
            assertEquals("用 " + at + " 的这份手动备份（" + Texts.browserSize(old.size) + "）换掉 工作 现在的浏览器资料吗？", ask.question)
            assertEquals("恢复", ask.confirm)
            assertFalse("现在的先自动备份、换错了能换回来：不是红的", ask.destructive)
            model.answer(ask, yes = true)
            val restored = waitFor("换好了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != done.text } }
            assertEquals("「" + p.name + "」：工作 的浏览器资料换成了 " + at + " 的备份", restored.text)
            runBlocking(main) { model.fetch() }
            assertEquals("恢复前自动备份了一份", "restore", browser().backups.first().auto)
            // 还没打开过的：电脑上的 cca 说的那句；没有的那一份：列表刷新
            model.manage(ManageOp.BrowserBackup(acct("备用").id), p)
            val empty = waitFor("没有要备份的") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("备用 的浏览器还没打开过，没有要备份的", empty.text)
            model.manage(ManageOp.BrowserRestore(work.id, "20200101-000000", false), p)
            val none = waitFor("没有这份") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning && it.text != empty.text } }
            assertEquals(Texts.manageFailure(ManageOp.BrowserRestore(work.id, "20200101-000000", false), "browser_none", ""), none.text)
        }
    }

    /**
     * 浏览器的配置：改用 Team 定的、换回电脑自己原来的都先照电脑上的 cca 问（从什么样的电脑换成什么样的，按钮「更换」，不是红的），同意了带着同意再
     * 请一次，下一轮账号的状态里就是新的；Team 没定过的（「备用」）电脑回 browser_config_none
     */
    @Test
    fun browserConfigSwitches() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有「$name」")
            fun browser() = acct("个人").browser ?: throw AssertionError("「个人」没有浏览器资料")
            val id = acct("个人").id
            // 自己原来的那一份用的是那台电脑的真实硬件（过验证，cca 4.1.6 起的默认）：不写芯片和系统
            val own = "真实硬件"
            val team = "MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.3"
            assertEquals(listOf("differs", own, team, true), listOf(browser().config, browser().hardware, browser().teamHardware, browser().real))
            // 旧版 cca 放上来的写得不一样：4.1.15 及以前带着芯片和系统，4.1.16 写着「过验证」
            for (old in listOf("真实硬件 · Apple M4 Pro · 14 核 · macOS 26.7.4", "真实硬件（过验证）")) {
                assertEquals("也只写这四个字：$old", own, Texts.browserComputer(browser().copy(hardware = old)))
            }
            assertEquals("网站看到的就是这台电脑，和「示例 Team」定的不一样（" + team + "）", Texts.browserComputerNote(browser(), acct("个人").team))
            val same = browser().copy(config = "synced", teamHardware = null)
            assertEquals("网站看到的就是这台电脑，和「示例 Team」定的一致", Texts.browserComputerNote(same, acct("个人").team))
            assertEquals("第一次打开时用这台电脑自己的硬件（「示例 Team」定的）", Texts.browserComputerNote(same.copy(config = "first"), acct("个人").team))
            assertEquals("网站看到的就是这台电脑，和它上面的 Chrome 一样", Texts.browserComputerNote(same.copy(config = null), null))
            model.manage(ManageOp.BrowserConfig(id, team = true, granted = false), p)
            val ask = waitFor("电脑问的那一句") { model.state.value.manageAsk }
            assertEquals(ManageOp.BrowserConfig(id, team = true, granted = true), ask.op)
            assertEquals("更换 个人 的浏览器配置", ask.title)
            assertEquals("让 个人 的浏览器改用「示例 Team」定的配置吗？", ask.question)
            assertTrue(ask.detail, ask.detail.startsWith("从 真实硬件 换成 " + team + "。"))
            assertEquals("更换", ask.confirm)
            assertFalse("以后能换回来：不是红的", ask.destructive)
            model.answer(ask, yes = true)
            val done = waitFor("换好了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：个人 的浏览器换成了「示例 Team」定的配置，下次打开时生效", done.text)
            runBlocking(main) { model.fetch() }
            assertEquals(listOf("synced", team, false), listOf(browser().config, browser().hardware, browser().real))
            assertTrue("自己原来的还留着", browser().ownKept)
            // 换回自己的
            model.manage(ManageOp.BrowserConfig(id, team = false, granted = false), p)
            val back = waitFor("换回去也先问") { model.state.value.manageAsk?.takeIf { it.question != ask.question } }
            assertEquals("让 个人 的浏览器换回这台 Mac 自己原来的配置吗？", back.question)
            model.answer(back, yes = true)
            waitFor("换回来了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != done.text } }
            runBlocking(main) { model.fetch() }
            assertEquals(listOf("differs", own, true, HostMacs.HOST_ID), listOf(browser().config, browser().hardware, browser().real, browser().pick?.model))
            // Team 没给它定过
            model.manage(ManageOp.BrowserConfig(acct("备用").id, team = true, granted = false), p)
            val none = waitFor("没有能换的") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("电脑上已没有能换的配置，列表已刷新", none.text)
        }
    }

    /**
     * 给账号的浏览器指定机型和系统：能选的机型、系统照电脑放上来的（browser_macs），先照电脑上的 cca 问（换成什么样的、哪几台跟着换），同意了带着同意再
     * 请一次，下一轮账号的状态里就是新的；改的是 Team 定的那一份的照样一致，只改那台电脑的和 Team 定的不一样。装不上的系统电脑说不行；用 Google Chrome
     * 的（「备用」）没有这一项
     */
    @Test
    fun browserPicksAMac() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有「$name」")
            fun browser(name: String) = acct(name).browser ?: throw AssertionError("「$name」没有浏览器资料")
            val macs = model.state.value.status(p)?.macs ?: throw AssertionError("没有能选的机型")
            assertEquals(listOf(50, 15), listOf(macs.models.size, macs.systems.size))
            assertEquals(AccountBrowser.Pick("apple-m4-air13-8g", "15.8.4", team = true), browser("工作").pick)
            val mac = "MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU"
            val system = macs.systems("apple-m4-mbp14").first()
            assertEquals("新的在前", "27.3.0", system)
            assertTrue(Texts.browserPickNote(browser("工作").pick!!, p.name, acct("工作").team).contains("这是「示例 Team」给它定的：拿到这个账号的电脑下次打开它的浏览器时都换上。"))
            assertTrue(Texts.browserPickNote(browser("个人").pick!!, p.name, acct("个人").team).contains("只换「" + p.name + "」上的。"))
            val id = acct("工作").id
            model.manage(ManageOp.BrowserPick(id, "apple-m4-mbp14", system, granted = false), p)
            val ask = waitFor("电脑问的那一句") { model.state.value.manageAsk }
            assertEquals(ManageOp.BrowserPick(id, "apple-m4-mbp14", system, granted = true), ask.op)
            assertEquals("把 工作 的浏览器换成 " + mac + " · macOS 27.3.0 吗？", ask.question)
            assertTrue(ask.detail, ask.detail.startsWith("现在是 MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU · macOS 15.8.4。网站会当成换了一台电脑"))
            assertEquals("更换", ask.confirm)
            assertFalse("不是红的", ask.destructive)
            model.answer(ask, yes = true)
            val done = waitFor("换好了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：工作 的浏览器定成了 " + mac + " · macOS 27.3.0，下次打开时换上", done.text)
            runBlocking(main) { model.fetch() }
            assertEquals(AccountBrowser.Pick("apple-m4-mbp14", "27.3.0", team = true), browser("工作").pick)
            assertEquals(listOf("synced", "MacBook Pro (14-inch, 2024) · Apple M4 · macOS 27.3.0", 3), listOf(browser("工作").config, browser("工作").hardware, browser("工作").revision))
            // 只改这台电脑的：「个人」用的是那台电脑的真实硬件（过验证），换成一款机型网站会当成换了一台电脑
            val own = acct("个人").id
            val real = "真实硬件"
            assertEquals(
                listOf(HostMacs.HOST_ID, "26.7.4", true, real),
                listOf(browser("个人").pick?.model, browser("个人").pick?.os, browser("个人").real, browser("个人").hardware),
            )
            assertEquals("Apple M4 Pro · 14 核 · macOS 26.7.4", macs.host)
            assertTrue(
                Texts.browserPickNote(browser("个人").pick!!, p.name, acct("个人").team, macs.host).startsWith(
                    "默认用每台电脑自己的真实硬件（「" + p.name +
                        "」的是 Apple M4 Pro · 14 核 · macOS 26.7.4），网站看到的和那台电脑上的 Chrome 一样，最少被要求做人机验证；也能指定一款 Mac，",
                ),
            )
            val pro = "MacBook Pro (14-inch, 2024) · Apple M4 Pro · 14 核 · 20 核 GPU"
            model.manage(ManageOp.BrowserPick(own, "apple-m4-pro-mbp14", "27.0.0", granted = false), p)
            val mine = waitFor("再问一次") { model.state.value.manageAsk?.takeIf { it.question != ask.question } }
            assertEquals("把 个人 的浏览器换成 " + pro + " · macOS 27.0.0 吗？", mine.question)
            assertTrue(mine.detail, mine.detail.startsWith("现在是 真实硬件。网站会当成换了一台电脑") && mine.detail.endsWith("只改这台 Mac"))
            model.answer(mine, yes = true)
            val moved = waitFor("也换好了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != done.text } }
            runBlocking(main) { model.fetch() }
            assertEquals(
                listOf("differs", "apple-m4-pro-mbp14", "27.0.0", false),
                listOf(browser("个人").config, browser("个人").pick?.model, browser("个人").pick?.os, browser("个人").real),
            )
            // 只换系统：网站看着像是这台电脑换了系统的版本
            model.manage(ManageOp.BrowserPick(own, "apple-m4-pro-mbp14", "26.7.4", granted = false), p)
            val osOnly = waitFor("只换系统也问") { model.state.value.manageAsk?.takeIf { it.question != mine.question } }
            assertTrue(osOnly.detail, osOnly.detail.contains("网站看着像是这台电脑换了系统的版本") && osOnly.detail.endsWith("只改这台 Mac"))
            model.answer(osOnly, yes = true)
            val osDone = waitFor("系统也换好了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != moved.text } }
            runBlocking(main) { model.fetch() }
            assertEquals(listOf("apple-m4-pro-mbp14", "26.7.4"), listOf(browser("个人").pick?.model, browser("个人").pick?.os))
            // 换回真实硬件：不带系统（系统就是那台电脑自己的）
            model.manage(ManageOp.BrowserPick(own, HostMacs.HOST_ID, "", granted = false), p)
            val back = waitFor("换回去也先问") { model.state.value.manageAsk?.takeIf { it.question != osOnly.question } }
            assertEquals("把 个人 的浏览器换成 真实硬件 吗？", back.question)
            model.answer(back, yes = true)
            waitFor("换回来了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != osDone.text } }
            runBlocking(main) { model.fetch() }
            assertEquals(
                listOf(HostMacs.HOST_ID, "26.7.4", true, real),
                listOf(browser("个人").pick?.model, browser("个人").pick?.os, browser("个人").real, browser("个人").hardware),
            )
            // 这一款出厂的系统更新：装不上
            model.manage(ManageOp.BrowserPick(own, "apple-m6-mini-12c", "26.7.4", granted = false), p)
            val bad = waitFor("装不上") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("Mac mini (2026) · Apple M6 · 12 核 · 12 核 GPU 装不了 macOS 26.7.4：它最早的是 macOS 27.0.0", bad.text)
            assertEquals("用 Google Chrome 的没有这两项", listOf(null, null), listOf(browser("备用").pick, browser("备用").kernel))
        }
    }

    /** 浏览器跟不跟着自动更新内核：开关不用同意，做完说电脑上的 cca 说的那句；打开的下次用电脑上最新的那一版，关掉的停在现在这一版 */
    @Test
    fun browserKernelFollowsOrStays() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有「$name」")
            fun kernel(name: String) = acct(name).browser?.kernel ?: throw AssertionError("「$name」没有内核")
            assertEquals("停在 159.0.8154.108-cca.2，电脑上已经有 159.0.8154.108-cca.3", Texts.browserKernelNow(kernel("个人")))
            assertEquals("现在用 159.0.8154.108-cca.3", Texts.browserKernelNow(kernel("工作")))
            model.manage(ManageOp.BrowserKernel(acct("个人").id, on = true), p)
            val on = waitFor("打开了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success } }
            assertEquals("「" + p.name + "」：个人 的浏览器跟着自动更新内核", on.text)
            assertNull("不用同意", model.state.value.manageAsk)
            runBlocking(main) { model.fetch() }
            assertEquals(AccountBrowser.Kernel("159.0.8154.108-cca.3", true), kernel("个人"))
            model.manage(ManageOp.BrowserKernel(acct("工作").id, on = false), p)
            val off = waitFor("关掉了") { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != on.text } }
            assertEquals("「" + p.name + "」：工作 的浏览器停在 CCA-Chromium 159.0.8154.108-cca.3，不跟着自动更新", off.text)
            runBlocking(main) { model.fetch() }
            assertEquals(AccountBrowser.Kernel("159.0.8154.108-cca.3", false), kernel("工作"))
            model.manage(ManageOp.BrowserKernel(acct("备用").id, on = false), p)
            val none = waitFor("用的是 Google Chrome") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("备用 用的是 Google Chrome，它由 Google 更新", none.text)
        }
    }

    /**
     * 浏览器和云端自动同步：一个账号的开关、一起开、一起关，做完说电脑上的 cca 说的那句；等电脑回话时开关是要改成的样子，之后照下一轮账号的状态。存不了云端的
     * （「备用」用的是 Google Chrome）没有开关，硬请的电脑回 browser_no_cloud。一键备份：用过的各备份一份，开着自动同步的在云端也有了。全部同步，和一个账号的
     * 「立即同步」：只有后一种在那个账号的「更多」上转圈
     */
    @Test
    fun browsersSyncAndBackUpTogether() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun acct(name: String) = model.state.value.status(p)?.accounts?.firstOrNull { it.name == name } ?: throw AssertionError("没有「$name」")
            fun browser(name: String) = acct(name).browser ?: throw AssertionError("「$name」没有浏览器资料")
            fun on(name: String) = model.state.value.browserSyncOn(p, acct(name))
            var said = ""
            fun done(what: String): String {
                said = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.text != said } }.text
                runBlocking(main) { model.fetch() }
                return said
            }
            assertTrue(model.state.value.canOpenBrowsers(p))
            assertEquals(listOf(true, false, null), listOf(on("工作"), on("个人"), on("备用")))
            assertEquals(listOf("自动同步开着", "自动同步关着", null), listOf("工作", "个人", "备用").map { Texts.browserSyncNote(browser(it)) })
            assertEquals("还没用过", Texts.browsersNote(browser("备用"), acct("备用").team, nowEpoch()))
            val workNote = Texts.browsersNote(browser("工作"), acct("工作").team, nowEpoch())
            assertTrue(workNote, workNote.endsWith("，在云端"))
            // Team 换了新的一版、还没换上的：先说一句（那一行写的还是网站现在看到的那一台），再说上次备份
            val pendingWork = browser("工作").copy(config = "pending", teamHardware = "MacBook Air (13-inch, 2025) · Apple M4 · macOS 27.3.0")
            assertEquals(
                "「示例 Team」换了新的一版（MacBook Air (13-inch, 2025) · Apple M4 · macOS 27.3.0），下次打开时换上。" + workNote,
                Texts.browsersNote(pendingWork, acct("工作").team, nowEpoch()),
            )
            // 等电脑回话时就是要改成的样子（这一个、一起的；别的账号照账号的状态）
            fun waiting(op: ManageOp) = model.state.value.copy(managingOps = mapOf(p.pid to op)).let { s -> listOf("工作", "个人", "备用").map { s.browserSyncOn(p, acct(it)) } }
            assertEquals(listOf(true, true, null), waiting(ManageOp.BrowserSync(acct("个人").id, on = true)))
            assertEquals(listOf(false, false, null), waiting(ManageOp.BrowserSync(null, on = false)))
            assertEquals(listOf(true, false, null), waiting(ManageOp.BrowserBackupAll))
            // 一个账号的
            model.manage(ManageOp.BrowserSync(acct("个人").id, on = true), p)
            assertEquals("「" + p.name + "」：个人 的浏览器和云端自动同步：用完就存上去，打开前换上别的设备存的新一份", done("打开了"))
            assertNull("不用同意", model.state.value.manageAsk)
            assertEquals(true, browser("个人").sync?.on)
            // 一起关、存不了云端的不动
            model.manage(ManageOp.BrowserSync(null, on = false), p)
            assertEquals("「" + p.name + "」：2 个账号的浏览器在这台 Mac 上不自动同步了", done("都关掉了"))
            assertEquals(listOf(false, false), listOf(browser("工作").sync?.on, browser("个人").sync?.on))
            model.manage(ManageOp.BrowserSync(acct("备用").id, on = true), p)
            val none = waitFor("存不了云端") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning } }
            assertEquals("备用 存不了云端：启用了独立浏览器、套餐里带云端备份的账号才有自动同步", none.text)
            // 都关着时一键备份只在电脑上；打开一个以后它在云端也有了
            model.manage(ManageOp.BrowserBackupAll, p)
            assertEquals("「" + p.name + "」：备份好了 2 个账号的浏览器", done("备份好了"))
            assertEquals(listOf(3, 3), listOf(browser("工作").backups.size, browser("个人").backups.size))
            model.manage(ManageOp.BrowserSync(acct("工作").id, on = true), p)
            done("打开一个")
            model.manage(ManageOp.BrowserBackupAll, p)
            assertEquals("「" + p.name + "」：备份好了 2 个账号的浏览器，1 个在云端也有了", done("又备份好了"))
            assertTrue(Texts.browserBackedUp(browser("工作"), nowEpoch())!!.endsWith("，在云端"))
            assertTrue(Texts.browserBackedUp(browser("个人"), nowEpoch())!!.endsWith("，在电脑上"))
            // 全部同步：开着自动同步的现在就和云端同步一遍，关着的不动；不用同意
            assertTrue(model.state.value.status(p)!!.browserNow)
            model.manage(ManageOp.BrowserSyncNow(null), p)
            assertEquals("「" + p.name + "」：1 个账号的浏览器和云端同步好了；1 个在这台 Mac 上关了自动同步，没动", done("同步好了"))
            assertNull("不用同意", model.state.value.manageAsk)
            // 立即同步：一个账号的
            assertTrue(model.state.value.status(p)!!.browserNowOne)
            val work = acct("工作").id
            assertEquals(
                listOf("正在和云端同步…", null, null),
                listOf(work to work, work to acct("个人").id, null to work).map { (asked, shown) -> AccountDetail.browserWorking(ManageOp.BrowserSyncNow(asked), shown) },
            )
            model.manage(ManageOp.BrowserSyncNow(work), p)
            assertTrue(done("同步好了一个"), said.startsWith("「" + p.name + "」：工作：存到云端了（12 条 Cookie，"))
            assertNull("不用同意", model.state.value.manageAsk)
            model.manage(ManageOp.BrowserSyncNow(acct("个人").id), p)
            assertEquals("「" + p.name + "」：个人：在这台 Mac 上关了自动同步，没动它", done("关着的不动"))
            model.manage(ManageOp.BrowserSyncNow(acct("备用").id), p)
            val cannot = waitFor("存不了云端的") { model.state.value.toast?.takeIf { it.style == Toast.Style.Warning && it.id != none.id } }
            assertEquals("备用 存不了云端：启用了独立浏览器、套餐里带云端备份的账号才和云端同步", cannot.text)
            assertEquals("「书房」：「工作」的浏览器和云端同步好了", Texts.manageDone(ManageOp.BrowserSyncNow(work), "书房", "工作", null, ""))
            assertEquals("没和云端同步成，请在电脑上查看", Texts.manageFailure(ManageOp.BrowserSyncNow(work), "browser_sync_part", ""))
            assertEquals("有的账号没同步成，请在电脑上查看", Texts.manageFailure(ManageOp.BrowserSyncNow(null), "browser_sync_part", ""))
        }
    }

    /** 「所有账号的浏览器」那一页：按工具分组、没有自己的浏览器的不列；说有几个关着、一个能存到云端的都没有时为什么；推进当时看着的那一页 */
    @Test
    fun browsersPage() {
        withModel(Hosted()) { model, _ ->
            val p = model.state.value.peers.first()
            val all = model.state.value.status(p)!!.accounts
            val groups = Browsers.groups(Browsers.accounts(all))
            assertEquals(listOf("claude", "codex"), groups.map { it.first })
            assertEquals(listOf(listOf("工作", "备用"), listOf("个人")), groups.map { g -> g.second.map { it.name } })
            assertEquals("「" + p.name + "」上 3 个账号的浏览器：网站看到的是什么样的电脑、上次备份和同步。", Texts.browsersSummary(3, p.name))
            assertEquals(Texts.browserSyncHelp + "现在 2 个账号里有 1 个关着。", Texts.browsersSyncAbout(1, 2))
            assertEquals(listOf(Texts.browserSyncHelp, Texts.browserSyncHelp), listOf(Texts.browsersSyncAbout(2, 2), Texts.browsersSyncAbout(0, 2)))
            assertTrue(Texts.browsersSyncAbout(0, 0).startsWith("还没有能存到云端的账号"))
            assertEquals(listOf("全部备份并同步", "全部备份"), listOf(Texts.browsersSave(true), Texts.browsersSave(false)))
            assertEquals(listOf("全部同步", "正在同步…"), listOf(Texts.browsersSyncNow, Texts.browserSyncingAll))
            // 总览上打开的推进总览；在折合金额里点的推进折合金额，返回时回到那里
            model.setTab(AppTab.Overview)
            model.openBrowsers(p)
            assertEquals(listOf<PageRoute>(PageRoute.Browsers(p.pid)), model.state.value.path(AppTab.Overview))
            model.setTab(AppTab.Cost)
            model.openBrowsers(p)
            assertEquals(listOf<PageRoute>(PageRoute.Browsers(p.pid)), model.state.value.path(AppTab.Cost))
            // 「共享与同步」页上那台电脑的那一行点的推在那一页；「远程会话」页不推这一页，换到总览
            model.setTab(AppTab.Sharing)
            model.openBrowsers(p)
            assertEquals(AppTab.Sharing, model.state.value.tab)
            assertEquals(listOf<PageRoute>(PageRoute.Browsers(p.pid)), model.state.value.path(AppTab.Sharing))
            model.popToRoot(AppTab.Overview)
            model.setTab(AppTab.Sessions)
            model.openBrowsers(p)
            assertEquals(AppTab.Overview, model.state.value.tab)
            assertEquals(listOf<PageRoute>(PageRoute.Browsers(p.pid)), model.state.value.path(AppTab.Overview))
            // 只能看的电脑没有这一页
            val other = model.state.value.peers.first { !model.state.value.manageable(it) }
            model.setTab(AppTab.Overview)
            model.popToRoot(AppTab.Overview)
            model.openBrowsers(other)
            assertTrue(model.state.value.path(AppTab.Overview).isEmpty())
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

    /** 远程启动前发现风险（risk_confirm）：在手机上弹出确认框，不报错误；用户选了照样启动的，带上 grant 重新请求启动并打开新会话 */
    @Test
    fun riskLaunchConfirmAndRetryWithGrant() {
        val prompt = LaunchRiskPrompt(
            scope = "risk_repo_handoff:codex",
            title = "这个项目刚换过账号",
            text = "「工作」120 秒前刚用过项目「docs」，换账号的间隔不到 5 分钟，容易被关联",
            how = "建议隔 5 分钟再换账号",
            choices = listOf(
                LaunchRiskPrompt.Choice("risk_conflict:once", "这次照样启动"),
                LaunchRiskPrompt.Choice("risk_conflict:mute", "照样启动，这个项目以后不再问"),
            ),
        )
        val b = Hosted(refuse = LaunchResult.RiskConfirm(prompt))
        withModel(b) { model, main ->
            val p = model.state.value.peers.first()
            val info = model.state.value.launcher(p)?.info ?: throw AssertionError("没有启动器")
            val t = info.templates.first { it.name == "整理笔记" }
            val who = info.accountsFor(t)?.single()
            model.openLaunch(LaunchTarget(p))
            model.startLaunch(t, p, who, null, "测试风控放行", review = true)
            val ask = waitFor("弹出风控确认框") { model.state.value.launchRiskAsk }
            assertEquals("risk_repo_handoff:codex", ask.prompt.scope)
            assertEquals(2, ask.prompt.choices.size)
            assertNull("确认期间不算启动失败", model.state.value.launchFailure[p.pid])
            assertNull(model.state.value.toast)
            model.answerLaunchRisk(ask, "risk_conflict:once")
            assertNull(model.state.value.launchRiskAsk)
            val term = waitFor("带 grant 重试后打开终端") { model.state.value.terminal }
            assertEquals("个人", term.session.info.name)
            assertEquals(listOf(null, "risk_conflict:once"), b.grants)
            assertEquals("确认以后照样打开并行评审", listOf(true, true), b.reviews)
            runBlocking(main) { model.leaveTerminal() }
        }
    }

    /** 「账号风控」那一页看哪一样：默认风险检测，切换了记着；电脑没有这一样时看第一样，记着的不改；几样都没有的没有这一页 */
    @Test
    fun riskPageModes() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Hosted() }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            val p = model.state.value.peers.first()
            fun shown() = model.state.value.riskModeShown(p)
            assertEquals(RiskMode.Check, shown())
            assertNull(prefs.get("riskMode"))
            model.setRiskMode(RiskMode.Cemetery)
            assertEquals(RiskMode.Cemetery, shown())
            assertEquals("cemetery", prefs.get("riskMode"))
            // 总览那一行打开的看上次看的那一样；账号页的「查看全部账号」看风险检测
            model.openRisk(p)
            assertEquals(listOf<PageRoute>(PageRoute.Risk(p.pid)), model.state.value.path(AppTab.Overview))
            assertEquals(RiskMode.Cemetery, shown())
            model.openRisk(p, RiskMode.Check)
            assertEquals("最上面已经是那一页：不再推一份，只换看哪一样", 1, model.state.value.path(AppTab.Overview).size)
            assertEquals(RiskMode.Check, shown())
            // 重开 App 还是上次看的
            model.setRiskMode(RiskMode.Cemetery)
            assertEquals(RiskMode.Cemetery, AppModel(prefs, { Hosted() }, "我的 Android 手机", main).state.value.riskMode)

            val s = model.state.value
            val st = s.status(p)!!
            fun having(h: HostStatus) = s.copy(listings = s.listings + (p.pid to s.listings.getValue(p.pid).copy(status = h)))
            fun unscored(h: HostStatus) = h.copy(risk = null, riskSettings = null, accounts = h.accounts.map { it.copy(risk = null) })
            fun uncounted(h: HostStatus) = h.copy(safeguard = null, accounts = h.accounts.map { it.copy(safeguard = null) })
            assertEquals("照切换上的先后", listOf(RiskMode.Check, RiskMode.Safeguard, RiskMode.Cemetery), s.riskModes(p))
            val old = having(uncounted(st).copy(cemetery = null))
            assertEquals("只有风险检测的：只看它", listOf(true, RiskMode.Check), listOf(old.canOpenRisk(p), old.riskModeShown(p)))
            assertEquals("记着的不改", RiskMode.Cemetery, old.riskMode)
            val tombs = having(uncounted(unscored(st))).copy(riskMode = RiskMode.Check)
            assertEquals("只有 Claude 墓碑的：只看它", listOf(true, RiskMode.Cemetery), listOf(tombs.canOpenRisk(p), tombs.riskModeShown(p)))
            val two = having(st.copy(cemetery = null))
            assertEquals("记着的那一样没有：看第一样", RiskMode.Check, two.riskModeShown(p))
            assertEquals(RiskMode.Safeguard, two.copy(riskMode = RiskMode.Safeguard).riskModeShown(p))
            assertFalse("几样都没有的：没有这一页", having(uncounted(unscored(st)).copy(cemetery = null)).canOpenRisk(p))
            assertEquals("风险检测、SafeGuard、Claude 墓碑", Texts.riskEntry(0, s.riskModes(p)))
            assertEquals("风险评分、账号关联", Texts.riskEntry(0, listOf(RiskMode.Check)))
            assertEquals("Claude 墓碑", Texts.riskEntry(0, listOf(RiskMode.Cemetery)))
            assertEquals("有封号记录时说几条", "2 条封号记录", Texts.riskEntry(2, s.riskModes(p)))
            assertEquals("要留意的在前", "3 个需留意" to true, Texts.riskEntryTag(3, 1, 2))
            assertEquals("再是建议停一停的", "1 个建议暂停" to false, Texts.riskEntryTag(0, 1, 2))
            assertEquals("2 个封号" to false, Texts.riskEntryTag(0, 0, 2))
            assertNull("都没有时不放", Texts.riskEntryTag(0, 0, 0))
            assertEquals(st.accounts.count { !it.isAPI && it.risk?.needsWarning == true }, st.riskHigh)
            assertEquals("没有评分的不算", 0, unscored(st).riskHigh)
        } finally {
            main.close()
        }
    }

    /** 「SafeGuard」那一样：次数、建议停到什么时候照电脑放上来的；提醒的开关请电脑改，关掉以后只剩次数，恢复默认又打开 */
    @Test
    fun safeguardCountsAndTheSwitch() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            fun host() = model.state.value.status(p)!!
            fun work() = host().accounts.first { it.name == "工作" }.safeguard!!
            assertTrue(model.state.value.hasSafeguard(p))
            model.openRisk(p, RiskMode.Safeguard)
            assertEquals(RiskMode.Safeguard, model.state.value.riskModeShown(p))
            assertEquals(listOf("工作", "备用", "API"), safeguardOrder(host().accounts, nowEpoch()).map { it.name })
            assertEquals(SafeguardCounts(2, 3, 5, 12), work().counts)
            assertEquals(30 to 60, work().minutes to work().nextMinutes)
            assertEquals(1, host().safeguardPaused(nowEpoch()))
            assertEquals(listOf(true, true), listOf(host().safeguard?.on, host().safeguard?.warn))
            assertFalse("没放上来的电脑没有这一样", model.state.value.peers.any { it.pid != p.pid && model.state.value.hasSafeguard(it) })

            var seen = model.state.value.toast?.id
            fun done(what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.id != seen } }
                seen = t.id
                runBlocking(main) { model.fetch() }
                return t.text
            }
            model.manage(ManageOp.RiskSafeguard(false), p)
            assertEquals("「" + p.name + "」：触发 SafeGuard 后不再提醒，次数照样统计", done("关掉提醒"))
            assertEquals(false to true, host().riskSettings?.safeguard?.value to host().riskSettings?.isCustom)
            assertEquals(listOf<Any?>(false, SafeguardCounts(2, 3, 5, 12), null, 0), listOf(host().safeguard?.warn, work().counts, work().untilEpoch, host().safeguardPaused(nowEpoch())))
            model.manage(ManageOp.RiskSafeguard(true), p)
            assertEquals("「" + p.name + "」：触发 SafeGuard 后会提醒：越频繁，建议停得越久", done("打开提醒"))
            assertEquals(true to false, host().riskSettings?.safeguard?.value to host().riskSettings?.isCustom)
            assertEquals(1, host().safeguardPaused(nowEpoch()))
            model.manage(ManageOp.RiskSafeguard(false), p)
            done("再关掉")
            model.manage(ManageOp.RiskDefault, p)
            done("恢复默认")
            assertEquals("恢复默认又提醒", true to false, host().riskSettings?.safeguard?.value to host().riskSettings?.isCustom)
            assertEquals("打开触发 SafeGuard 后的提醒" to "关闭触发 SafeGuard 后的提醒", Texts.manageWhat(ManageOp.RiskSafeguard(true)) to Texts.manageWhat(ManageOp.RiskSafeguard(false)))
        }
    }

    /** 账号风控的远程管理：开关检测和启动前的检查、改时间间隔、恢复换账号提醒、标记为已封号（不再建议先用，远程启动不了）、撤销封号标记 */
    @Test
    fun riskManageAndTombstones() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            assertTrue(model.state.value.hasRiskCheck(p))
            assertTrue(model.state.value.hasCemetery(p))
            model.openRisk(p)
            assertEquals(listOf<PageRoute>(PageRoute.Risk(p.pid)), model.state.value.path(AppTab.Overview))

            var seen = model.state.value.toast?.id
            fun done(what: String): String {
                val t = waitFor(what) { model.state.value.toast?.takeIf { it.style == Toast.Style.Success && it.id != seen } }
                seen = t.id
                runBlocking(main) { model.fetch() }
                return t.text
            }

            fun spare() = model.state.value.status(p)!!.accounts.first { it.name == "备用" }
            assertTrue("封号前「备用」建议先用", AccountMood(spare(), nowEpoch()).useFirst != null)

            // 默认只检测 Claude：ChatGPT、Gemini 的账号没有评分；打开了才有，关掉 Claude 的也就没有了
            fun rs() = model.state.value.status(p)!!.riskSettings!!
            fun scored(tool: String) = model.state.value.status(p)!!.accounts.filter { it.tool == tool && !it.isAPI }.map { it.risk != null }.distinct()
            assertEquals(listOf("claude", "codex", "agy"), rs().watchable)
            assertEquals(listOf(true, false, false), rs().watchable.map { rs().watches(it) })
            assertEquals(false, rs().isCustom)
            assertEquals("只检测 Claude · 启动前不检查", Texts.riskSettingsNow(rs()))
            assertEquals(listOf(true), scored("claude"))
            assertEquals(listOf(false), scored("codex"))
            model.manage(ManageOp.RiskWatch("codex", true), p)
            assertEquals("「" + p.name + "」：ChatGPT 账号的风控检测已打开：显示风险评分", done("打开 ChatGPT 的检测"))
            assertEquals(listOf(true, true, false), rs().watchable.map { rs().watches(it) })
            assertTrue(rs().isCustom)
            assertEquals(listOf(true), scored("codex"))
            model.manage(ManageOp.RiskWatch("claude", false), p)
            assertTrue(done("关掉 Claude 的检测").contains("Claude 账号的风控检测已关闭"))
            assertEquals(listOf(false), scored("claude"))
            assertEquals("只检测 ChatGPT · 启动前不检查", Texts.riskSettingsNow(rs()))
            model.manage(ManageOp.RiskDefault, p)
            done("恢复默认只检测 Claude")
            assertEquals(listOf(true, false, false), rs().watchable.map { rs().watches(it) })

            // 启动前默认不检查：打开以后有风险先问，再关掉；评分一直有
            fun asks() = model.state.value.status(p)?.riskSettings?.intercept?.value
            assertEquals(false, asks())
            model.manage(ManageOp.RiskIntercept(true), p)
            assertEquals("「" + p.name + "」：启动前会检查风险，发现问题先问你", done("打开启动前检查"))
            assertEquals("只检测 Claude · 启动前检查", Texts.riskSettingsNow(rs()))
            assertEquals(true to true, asks() to rs().isCustom)
            model.manage(ManageOp.RiskWatch("codex", true), p)
            assertTrue(done("开着启动前检查时打开 ChatGPT 的检测").endsWith("显示风险评分，启动前先检查"))
            model.manage(ManageOp.RiskIntercept(false), p)
            assertEquals("「" + p.name + "」：启动前不再检查风险（已封号的账号和它用过的出口仍然不能用）", done("关闭启动前检查"))
            assertEquals(listOf(true), scored("claude"))
            assertEquals(false, asks())
            model.manage(ManageOp.RiskIntercept(true), p)
            done("再打开启动前检查")

            model.manage(ManageOp.RiskKnob("cooldown", 15), p)
            assertTrue(done("修改换账号间隔").contains("同一项目换账号间隔"))
            assertEquals(15, model.state.value.status(p)?.riskSettings?.items?.get("cooldown")?.value)

            model.manage(ManageOp.RiskDefault, p)
            assertTrue(done("恢复默认").contains("已恢复默认"))
            assertEquals(false to false, asks() to rs().isCustom)
            assertEquals(5, model.state.value.status(p)?.riskSettings?.items?.get("cooldown")?.value)

            val spareId = spare().id
            model.manage(ManageOp.RiskBan(spareId), p)
            assertTrue(done("标记为已封号").contains("已标记为封号"))
            val bannedMood = AccountMood(spare(), nowEpoch())
            assertNull("封号后不再建议先用", bannedMood.useFirst)
            assertEquals("已封号", bannedMood.riskGlance)

            // 「Claude 墓碑」：它归到「已封号」里，数字跟着变；撤销了回到「在用」
            fun cm() = model.state.value.status(p)!!.cemetery!!
            assertEquals(listOf("备用", "旧测试号", "小号", "小号 2", "老主力", "写作号", "w***"), cm().sortedTombs(HostCemetery.SortOrder.Recent).map { it.name })
            assertEquals("1 个在用 · 7 个已封号" to "另有 1 个已移出或删除，不算封号", Texts.cemeteryAccounts(cm().stats))
            assertEquals(spareId, cm().tombs.first { it.name == "备用" }.tombstoneID)

            // 封号后远程启动不了这个账号（risk_blocked）
            val info = model.state.value.launcher(p)!!.info
            val t = info.templates.first { it.name == "先写方案" }
            val pick = info.accountsFor(t)!!.first { it.name == "备用" }
            val refused = runBlocking(main) { model.launch(t, p, pick, "~/srv/api", null) }
            assertEquals("risk_blocked", refused?.first)

            model.manage(ManageOp.RiskUnbanAccount(spareId), p)
            assertTrue(done("撤销封号标记").contains("撤销"))
            assertTrue("撤销封号标记后恢复建议先用", AccountMood(spare(), nowEpoch()).useFirst != null)
            assertEquals("2 个在用 · 6 个已封号" to "另有 1 个已移出或删除，不算封号", Texts.cemeteryAccounts(cm().stats))
            assertEquals(listOf("87.5%", "62.5%", "46.9%", "23.4%"), Texts.cemeteryRates(cm().stats).map { it.second })
            assertEquals(
                "1 个，占已封号的 20%" to "被封前用了多久：中位数 5 天，最短 1 天，最长 25 天；另有 1 个没有使用记录，不算在内",
                Texts.cemeteryEarly(cm().stats),
            )
            assertEquals("$4,663" to "平均每个 $933 · 共 22,530 次请求", Texts.cemeteryCost(cm().stats))

            assertEquals(1, model.state.value.status(p)?.risk?.activeTombstones)
            model.manage(ManageOp.RiskUnbanTomb("claude", "c0ffee1234567890"), p)
            assertTrue(done("撤销封号记录").contains("c0ffee12"))
            assertEquals(0, model.state.value.status(p)?.risk?.activeTombstones)
            // 撤销了的那个不在账号列表里：算移出、删除的，不算封号
            assertEquals("2 个在用 · 5 个已封号" to "另有 2 个已移出或删除，不算封号", Texts.cemeteryAccounts(cm().stats))
            assertEquals("没有" to "被封前用了多久：中位数 8 天 12 小时，最短 3 天，最长 25 天；另有 1 个没有使用记录，不算在内", Texts.cemeteryEarly(cm().stats))
            assertEquals(listOf("100%", "71.4%", "53.6%", "26.8%"), Texts.cemeteryRates(cm().stats).map { it.second })

            // 已移出账号列表的补标记为已封号：算进「已封号」，没有 30 天保护期，账号风控页、别的账号都不变；提示里说得出是哪个。撤销了回到原来那里
            val left = cm().retired.first { it.name == "示例 Team-2" }
            model.manage(ManageOp.RiskBan(left.id), p)
            val said = done("补标记为已封号")
            assertTrue(said, said.contains("已把「示例 Team-2」标记为封号，封号时间按最后一次使用（") && said.endsWith("）算。只算进「Claude 墓碑」的统计，不影响其他账号"))
            assertEquals("2 个在用 · 6 个已封号" to "另有 1 个已移出或删除，不算封号", Texts.cemeteryAccounts(cm().stats))
            val marked = cm().tombs.first { it.name == left.name }
            assertEquals(listOf(left.id, left.id, "在「studio-mac」上标记", false), listOf(marked.id, marked.tombstoneID, marked.reason, marked.protected))
            assertEquals(left.endEpoch!!, marked.endEpoch!!, 120.0)
            assertEquals(0, model.state.value.status(p)?.risk?.activeTombstones)
            model.manage(ManageOp.RiskUnbanTomb("claude", left.id), p)
            done("撤销补的标记")
            assertEquals("2 个在用 · 5 个已封号" to "另有 2 个已移出或删除，不算封号", Texts.cemeteryAccounts(cm().stats))
            assertEquals(
                "「" + p.name + "」上的 Claude 账号都没有高风险。",
                Texts.riskPageSubtitle(model.state.value.status(p)!!, p.name),
            )

            model.manage(ManageOp.RiskUnmute("claude", "all"), p)
            assertTrue(done("恢复换账号提醒").contains("提醒"))
            assertTrue(model.state.value.status(p)?.risk?.tools?.get("claude")?.mutedRepos.isNullOrEmpty())
        }
    }

    /** 「Claude 墓碑」页的分组对比，标记套餐、来源、属于哪个 Team：接着标几样的一个一个请电脑做，没轮到的先照选的显示；标好了分组跟着变 */
    @Test
    fun cemeteryGroupsAndMarks() {
        withModel(Hosted()) { model, main ->
            val p = model.state.value.peers.first()
            val plan = HostCemetery.Axis.Plan
            val source = HostCemetery.Axis.Source
            fun s() = model.state.value
            fun cm() = s().status(p)!!.cemetery!!
            fun groups(a: HostCemetery.Axis) = cm().groups(a).map { it.label + " " + it.stats.totalAccounts }
            assertEquals(listOf("Pro 3", "Max 3", "Ultra 2", "没标记 1"), groups(plan))
            assertEquals(listOf("自养 4", "外采 3", "没标记 2"), groups(source))

            // 只看一组：统计、几个列表都是这一组的；换一种分法、重新打开那一页，从全部的看起
            model.openRisk(p, RiskMode.Cemetery)
            model.setCemeteryGroup("max")
            val max = cm().only(cm().groups(plan).first { it.id == s().cemeteryGroupID }, plan)
            assertEquals(listOf("旧测试号", "小号", "写作号"), max.sortedTombs(HostCemetery.SortOrder.Recent).map { it.name })
            assertEquals("3 个已封号", Texts.cemeteryGroupCounts(max.stats))
            assertEquals(listOf("66.7%", "33.3%", "0%", "0%"), Texts.cemeteryRates(max.stats).map { it.second })
            assertEquals(listOf("被封前用了（中位数）" to "5 天", "平均每个花了" to "$448"), Texts.cemeteryGroupFacts(max.stats))
            model.setCemeteryAxis(source)
            assertNull(s().cemeteryGroupID)
            model.setCemeteryGroup("own")
            model.openRisk(p)
            assertEquals(listOf(source, null), listOf(s().cemeteryAxis, s().cemeteryGroupID))

            var seen = s().toast?.id
            fun said(style: Toast.Style): String {
                val t = waitFor("电脑说的那一句") { s().toast?.takeIf { it.style == style && it.id != seen } }
                seen = t.id
                return t.text
            }

            // 同一项改了主意的照后一次的：头一次的已经在请了，做完接着请后一次的
            val w = cm().tombs.first { it.name == "w***" }.id
            runBlocking(main) {
                model.markCemetery(w, HostCemetery.MarkItem.Plan, "max", p)
                model.markCemetery(w, HostCemetery.MarkItem.Plan, "pro", p)
                model.markCemetery(w, HostCemetery.MarkItem.Source, "bought", p)
            }
            fun shown(id: String) = listOf(HostCemetery.MarkItem.Plan, HostCemetery.MarkItem.Source).map { s().cemeteryMarked(p, id, it, nowEpoch()) }
            assertEquals("正在做别的也能接着标", listOf(true, true), listOf(s().canMark(p), s().manageBlocked(p) != null))
            assertEquals(listOf("pro", "bought"), shown(w))
            assertEquals("「" + p.name + "」：已把「w***」标记为 Max", said(Toast.Style.Success))
            assertEquals("「" + p.name + "」：已把「w***」标记为 Pro", said(Toast.Style.Success))
            assertEquals("「" + p.name + "」：已把「w***」标记为外采", said(Toast.Style.Success))
            assertEquals("电脑放上来新的状态以前照样显示", listOf("pro", "bought"), shown(w))
            runBlocking(main) { model.fetch() }
            assertEquals(listOf("Pro 4", "Max 3", "Ultra 2"), groups(plan))
            assertEquals(listOf("自养 4", "外采 4", "没标记 1"), groups(source))
            assertEquals(listOf("Pro", true, "standard"), cm().tombs.first { it.id == w }.let { listOf(it.plan, it.planMarked, it.planTier) })

            // 在用的、官方的账号信息看得出套餐的：电脑不标，就不再照选的显示
            val work = cm().active.first { it.name == "工作" }
            assertFalse(work.planMarkable)
            runBlocking(main) { model.markCemetery(work.id, HostCemetery.MarkItem.Plan, "max", p) }
            assertEquals("这个账号不能标记套餐", said(Toast.Style.Warning))
            assertEquals(listOf(null, null), shown(work.id))

            // 不知道来自哪个 Team 的：选配对的这个，再清掉
            fun ken() = cm().tombs.first { it.name == "老主力" }
            assertEquals(listOf(HostCemetery.TeamPick.Unknown, 1), listOf(ken().team, cm().teamless))
            runBlocking(main) { model.markCemetery(ken().id, HostCemetery.MarkItem.Team, "this", p) }
            assertEquals("「" + p.name + "」：已把「老主力」归到 Team「" + p.team + "」，它的封号记录、套餐和来源会同步给这个 Team 的设备", said(Toast.Style.Success))
            assertEquals("this", s().cemeteryMarked(p, ken().id, HostCemetery.MarkItem.Team, nowEpoch()))
            runBlocking(main) { model.fetch() }
            assertEquals(listOf(HostCemetery.TeamPick.This, 0), listOf(ken().team, cm().teamless))
            runBlocking(main) { model.markCemetery(ken().id, HostCemetery.MarkItem.Team, "", p) }
            assertEquals("「" + p.name + "」：已清掉「老主力」的 Team 标记，它的封号记录、套餐和来源以后只留在这台设备上", said(Toast.Style.Success))
            runBlocking(main) { model.fetch() }
            assertEquals(HostCemetery.TeamPick.Unknown, ken().team)
        }
    }
}
