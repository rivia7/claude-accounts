package com.cca.remote

import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AliasResetAsk
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.AppVersion
import com.cca.remote.model.BrowserPickTarget
import com.cca.remote.model.Guide
import com.cca.remote.model.KeyCommand
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.ManageAsk
import com.cca.remote.model.PairPhase
import com.cca.remote.model.ReleaseNote
import com.cca.remote.model.ReorderTarget
import com.cca.remote.model.TerminalSession
import com.cca.remote.model.Tip
import com.cca.remote.model.WhatsNew
import com.cca.remote.ui.GuideArt
import com.cca.remote.ui.TutorialCard
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.Executors

/** 新手引导（iPhone 的 Guide、Mac App 的 WhatsNew）：什么时候弹新手教程、给哪几条更新说明，提示卡片关掉了哪几张，演示模式另记一份 */
class GuideTest {
    private val notes = listOf("2.9.2", "2.9.1", "2.9.0", "2.9.0-beta.3").map { ReleaseNote(it, it, emptyList()) }

    private fun launch(done: Boolean, last: String?, cur: String): Pair<List<String>, String?> {
        val r = WhatsNew.onLaunch(done, last, cur, notes)
        return r.show.map { it.version } to r.seen
    }

    /** 和 Mac App 的 FeatureTests「更新了什么」同一张表 */
    @Test
    fun notesOnLaunchLikeTheMacApp() {
        assertEquals("第一次装：只看新手教程，这个版本记作看过", emptyList<String>() to "2.9.1", launch(false, null, "2.9.1"))
        assertEquals("升级一个版本：给这个版本的，记下", listOf("2.9.1") to "2.9.1", launch(true, "2.9.0", "2.9.1"))
        assertEquals("跳过了几个版本：都给（最新的在前），比现在新的不给", listOf("2.9.1", "2.9.0") to "2.9.1", launch(true, "2.9.0-beta.3", "2.9.1"))
        assertEquals("测试版升到同号的正式版：正式版算新的", listOf("2.9.0") to "2.9.0", launch(true, "2.9.0-beta.3", "2.9.0"))
        assertEquals("不知道上次看到哪个版本：只给这个版本的", listOf("2.9.1") to "2.9.1", launch(true, null, "2.9.1"))
        assertEquals("上次看的版本号认不出：当作没看过", listOf("2.9.1") to "2.9.1", launch(true, "x", "2.9.1"))
        assertEquals("没升级：不给、不改", emptyList<String>() to null, launch(true, "2.9.1", "2.9.1"))
        assertEquals("降级：不给、不改（再升回来也不重复给）", emptyList<String>() to null, launch(true, "2.9.2", "2.9.1"))
        assertEquals("这个版本没写更新说明：不给，照样记下", emptyList<String>() to "2.9.3", launch(true, "2.9.2", "2.9.3"))
        assertEquals("「更新说明」：不比现在新的都给（最新的在前）", listOf("2.9.1", "2.9.0", "2.9.0-beta.3"), WhatsNew.history("2.9.1", notes).map { it.version })
    }

    @Test
    fun notesAndCardsAreWellFormed() {
        val all = WhatsNew.all
        val versions = all.map { AppVersion.of(it.version) ?: throw AssertionError("版本号认不出：" + it.version) }
        assertEquals("不重复", all.size, versions.toSet().size)
        assertTrue("最新的在前", versions.zipWithNext().all { (a, b) -> a > b })
        assertTrue("每一条都有标题和要点", all.all { n -> n.title.isNotEmpty() && n.points.isNotEmpty() && n.points.all { it.text.isNotEmpty() } })
        assertEquals("新手教程五步（和 iPhone 的一样）", 5, TutorialCard.all.size)
        assertTrue(TutorialCard.all.all { c -> c.title.isNotEmpty() && c.points.size in 3..4 })
        val texts = all.flatMap { n -> listOf(n.title) + n.points.map { it.text } } + TutorialCard.all.flatMap { c -> listOf(c.title) + c.points.map { it.text } }
        val metaphors = listOf("办公室", "员工", "工位", "在忙", "休息", "回来")
        assertTrue("界面上的文字不用办公室、员工这类比喻", texts.none { t -> metaphors.any { t.contains(it) } })
        assertTrue("教程讲的是 Android 上的这几页（平板不叫 iPad）", TutorialCard.all.none { c -> c.points.any { it.text.contains("iPad") || it.text.contains("iPhone") } })
    }

    @Test
    fun firstLaunchShowsTheTutorialOnce() {
        val prefs = MemPrefs()
        val shown = ArrayList<Boolean>()
        val g = Guide(prefs, "2.9.1", notes) { shown.add(it) }
        assertFalse(g.state.value.tutorialDone)
        g.startIfNeeded()
        assertEquals(Guide.Sheet.Tutorial, g.state.value.sheet)
        assertEquals("这个版本记作看过（看完教程不再给它的更新说明）", "2.9.1", prefs.get(Guide.SEEN))
        g.setStep(3)
        assertEquals(3, g.state.value.step)
        g.dismissSheet()
        assertNull(g.state.value.sheet)
        assertTrue("收起来（返回、点外面）也算看过", g.state.value.tutorialDone)
        assertEquals("1", prefs.get(Guide.DONE))
        assertEquals("弹出、收起各说一次", listOf(true, false), shown)
        g.startIfNeeded()
        assertNull("打开 App 以后只看一次", g.state.value.sheet)
        // 下次打开：教程看过了，这一版的不给；升级了给新的那一条
        Guide(prefs, "2.9.1", notes).let {
            it.startIfNeeded()
            assertNull(it.state.value.sheet)
        }
        Guide(prefs, "2.9.2", notes).let {
            it.startIfNeeded()
            assertEquals(Guide.Sheet.Notes(listOf(notes[0])), it.state.value.sheet)
            assertEquals("2.9.2", prefs.get(Guide.SEEN))
            it.dismissSheet()
            assertNull(it.state.value.sheet)
        }
    }

    @Test
    fun skippingAndTestDrivenLaunches() {
        val prefs = MemPrefs()
        val g = Guide(prefs, "2.9.1", notes)
        g.startIfNeeded()
        g.finishTutorial()
        assertNull("「跳过」「开始使用」", g.state.value.sheet)
        assertEquals("1", prefs.get(Guide.DONE))
        // 调试版的 TestDriver 打开的：不自己弹，也不记看过哪一版
        val quiet = MemPrefs()
        val t = Guide(quiet, "2.9.1", notes)
        t.automatic = false
        t.startIfNeeded()
        assertNull(t.state.value.sheet)
        assertNull(quiet.get(Guide.SEEN))
    }

    @Test
    fun settingsReopenThem() {
        val prefs = MemPrefs().apply {
            set(Guide.DONE, "1")
            set(Guide.SEEN, "2.9.1")
        }
        val g = Guide(prefs, "2.9.1", notes)
        g.startIfNeeded()
        assertNull(g.state.value.sheet)
        g.openWhatsNew()
        assertEquals(Guide.Sheet.Notes(notes.drop(1)), g.state.value.sheet)
        assertEquals(0, g.state.value.step)
        g.openTutorial(at = 2)
        assertEquals(Guide.Sheet.Tutorial, g.state.value.sheet)
        assertEquals(2, g.state.value.step)
        g.dismissSheet()
        assertNull(g.state.value.sheet)
        Guide(prefs, "dev", notes).let {
            it.openWhatsNew()
            assertEquals("自己编的（版本号认不出）：都能翻", Guide.Sheet.Notes(notes), it.state.value.sheet)
        }
    }

    @Test
    fun tipsStayDismissed() {
        assertEquals(
            "和 iPhone、Mac App 的同一页同一个值",
            listOf("office-page", "account-page", "usage-stats-page", "cost-stats-page", "cost-sessions-page", "review-map"),
            Tip.entries.map { it.key },
        )
        val prefs = MemPrefs()
        val g = Guide(prefs, "2.9.1", notes)
        assertTrue(Tip.entries.all { g.state.value.shows(it) })
        g.dismiss(Tip.CostStats)
        g.dismiss(Tip.Office)
        assertEquals("cost-stats-page,office-page", prefs.get(Guide.TIPS))
        assertFalse(g.state.value.shows(Tip.Office))
        assertTrue(g.state.value.shows(Tip.Account))
        assertFalse("下次打开还关着", Guide(prefs, "2.9.1", notes).state.value.shows(Tip.CostStats))
        g.resetTips()
        assertNull(prefs.get(Guide.TIPS))
        assertTrue(Tip.entries.all { g.state.value.shows(it) })
    }

    @Test
    fun demoHasItsOwnInMemory() {
        val prefs = MemPrefs().apply {
            set(Guide.DONE, "1")
            set(Guide.TIPS, "office-page")
        }
        val shown = ArrayList<Boolean>()
        val g = Guide(prefs, "2.9.1", notes) { shown.add(it) }
        g.openWhatsNew()
        g.reset(demo = true)
        assertNull("进演示：弹着的收起", g.state.value.sheet)
        assertEquals(listOf(true, false), shown)
        assertFalse("像刚装好：教程没看过", g.state.value.tutorialDone)
        assertTrue("提示卡片都在", g.state.value.shows(Tip.Office))
        g.startIfNeeded()
        assertEquals("进出演示也再看一次", Guide.Sheet.Tutorial, g.state.value.sheet)
        g.dismissSheet()
        g.dismiss(Tip.Account)
        assertEquals("只记在内存里", "office-page", prefs.get(Guide.TIPS))
        assertNull(prefs.get(Guide.SEEN))
        g.reset(demo = false)
        assertTrue(g.state.value.tutorialDone)
        assertFalse(g.state.value.shows(Tip.Office))
        assertTrue(g.state.value.shows(Tip.Account))
    }

    @Test
    fun officeArtHasThreeDesks() {
        // 教程第二步的小图：演示的账号里有在用的、额度用完的、未登录或登录失效的
        val now = nowEpoch()
        val picks = GuideArt.officePicks(now).map { it.second }
        assertEquals(3, picks.size)
        assertTrue(picks[0].busy)
        assertTrue(!picks[1].busy && picks[1].trouble is AccountTrouble.UsedUp)
        assertTrue(!picks[2].busy && (picks[2].trouble == AccountTrouble.Expired || picks[2].trouble == AccountTrouble.LoggedOut))
        assertEquals("每周用量、折合金额的小图一样多根", GuideArt.used.size, GuideArt.usd.size)
        assertTrue(GuideArt.used.all { it in 0.0..GuideArt.usedTop } && GuideArt.usd.all { it in 0.0..GuideArt.usdTop })
    }

    /** 什么时候能自己弹（iPhone RootView 的 guideReady）：底下那几页出来了，上面没盖着别的，没在看终端 */
    @Test
    fun popsUpOnlyOverTheBottomPages() {
        val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
        val peer = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, "示例 Team")
        val session = RemoteSession("1".repeat(32), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false), true, 0)
        val term = TerminalSession(Links(), peer, session, false, CoroutineScope(Dispatchers.Unconfined))
        val ready = AppState(peers = listOf(peer))
        assertTrue(ready.guideReady(home = true))
        assertFalse("在设置那一页", ready.guideReady(home = false))
        val waits = mapOf(
            "还没配对过（欢迎页）" to AppState(),
            "配对" to ready.copy(pairing = PairPhase.Choosing),
            "新建会话" to ready.copy(launchFor = LaunchTarget(peer)),
            "调整顺序" to ready.copy(reorderFor = ReorderTarget(peer, "claude")),
            "给浏览器选机型和系统" to ready.copy(browserPickFor = BrowserPickTarget(peer, "a")),
            "已经弹着" to ready.copy(guideOpen = true),
            "问着要不要重置额度" to ready.copy(manageAsk = ManageAsk(peer, ManageOp.Reset("a", true), "重置额度", "要重置吗？", "")),
            "问着优先用哪个 Team 给的别名" to ready.copy(aliasResetAsk = AliasResetAsk(peer, emptyList(), "")),
            "手机上看着终端（点了通知进来的先看会话）" to ready.copy(terminals = listOf(term), terminal = term),
            "平板分栏里看着终端" to ready.copy(wide = true, tab = AppTab.Sessions, terminals = listOf(term), terminal = term),
        )
        for ((why, s) in waits) assertFalse(why, s.guideReady(home = true))
    }

    /** 弹着时和配对、新建会话那几页一样盖在上面：下面的终端不收按键，设置、新手教程的快捷键用不了；演示模式另一份 */
    @Test
    fun theGuideCoversThePages() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Listed() }, "我的 Android 手机", main, appVersion = "3.9.4")
            runBlocking(main) {
                assertTrue(KeyCommand.Tutorial.enabled(model.state.value, home = true))
                model.run(KeyCommand.Tutorial)
                val s = model.state.value
                assertTrue(s.guideOpen && s.overlaid && s.covered)
                assertFalse(KeyCommand.Tutorial.enabled(s, home = true))
                assertFalse(KeyCommand.Settings.enabled(s, home = true))
                model.guide.dismissSheet()
                assertFalse(model.state.value.guideOpen)
                assertEquals("1", prefs.get(Guide.DONE))
                model.enterDemo()
                assertFalse(model.guide.state.value.tutorialDone)
                model.guide.startIfNeeded()
                assertTrue(model.state.value.guideOpen)
                model.leaveDemo()
                assertFalse("退出演示：弹着的收起", model.state.value.guideOpen)
                assertTrue(model.guide.state.value.tutorialDone)
            }
        } finally {
            main.close()
        }
    }
}
