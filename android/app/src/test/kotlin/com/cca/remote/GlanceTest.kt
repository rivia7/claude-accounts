package com.cca.remote

import com.cca.remote.kit.Json
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.GlanceAccount
import com.cca.remote.model.GlanceLink
import com.cca.remote.model.GlanceMark
import com.cca.remote.model.GlanceMeter
import com.cca.remote.model.GlanceSample
import com.cca.remote.model.GlanceSink
import com.cca.remote.model.GlanceSnapshot
import com.cca.remote.model.GlanceState
import com.cca.remote.model.GlanceStore
import com.cca.remote.model.GlanceText
import com.cca.remote.model.GlanceTimeline
import com.cca.remote.model.PageRoute
import com.cca.remote.model.Pages
import com.cca.remote.model.SecretBox
import com.cca.remote.model.hostedAccounts
import com.cca.remote.ui.MiniUsage
import com.cca.remote.ui.Texts
import com.cca.remote.ui.mood
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.util.Collections
import java.util.concurrent.Executors
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 小组件的那一份（model/Glance.kt）：照总览的口径算、封着存、什么时候重画、点了打开哪一页、「几分钟前更新」；AppModel 什么时候写
 * （iPhone 的 AppModel.updateGlance）。拿演示的两台电脑（DemoAccounts）放上来的账号查
 */
class GlanceTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val now = nowEpoch()
    private val all = DemoBackend(Dispatchers.Unconfined).let { b ->
        AppState(peers = b.peers(), listings = b.list().associateBy { it.peer.pid }, fetchedAt = now)
    }.hostedAccounts()

    private class PlainBox(private val k: SecretKey) : SecretBox() {
        override fun key(): SecretKey = k
    }

    private fun box() = PlainBox(KeyGenerator.getInstance("AES").apply { init(256) }.generateKey())

    private fun idle(from: Double? = null) = GlanceState(from, "空闲", GlanceMark.None, false)

    @Test
    fun snapshotFollowsTheOverview() {
        val s = GlanceSnapshot.of(all, now)
        assertEquals(now, s.taken, 0.0)
        // 照总览：第三方 API 的账号不放（没有额度），两台电脑上同一个账号只放一次
        val rows = Pages.distinct(all.filter { !it.account.isAPI }) { it.account.usage != null }
        assertEquals(rows.map { it.peer.pid + "/" + it.account.id }, s.accounts.map { it.id })
        assertTrue(s.accounts.none { it.name == "API" })
        for ((r, g) in rows.zip(s.accounts)) {
            val m = AccountMood(r.account, now)
            assertEquals(Texts.mood(m, now), g.state.line)
            assertEquals(GlanceMark.of(m), g.state.mark)
            assertEquals(m.useFirst != null, g.state.useFirst)
            assertEquals(r.account.usage?.let { u -> MiniUsage.rows(u, now).map { it.label } } ?: emptyList<String>(), g.meters.map { it.label })
        }
        assertTrue("「备用」建议先用", s.accounts.first { it.name == "备用" }.state.useFirst)
        // 额度用完的（「个人」，ChatGPT）：带着恢复以后的样子，到时候小组件自己换，不用等 App 再取
        val used = s.accounts.first { it.name == "个人" }
        assertEquals(GlanceMark.UsedUp, used.state.mark)
        val until = (AccountMood(all.first { it.account.name == "个人" }.account, now).trouble as AccountTrouble.UsedUp).until ?: throw AssertionError("几点恢复")
        val later = used.later ?: throw AssertionError("额度用完的要有恢复以后的样子")
        assertEquals(until, later.from ?: 0.0, 0.0)
        assertNotEquals(GlanceMark.UsedUp, later.mark)
        assertSame(used.state, used.stateAt(until - 1))
        assertSame(later, used.stateAt(until))
        assertTrue(s.accounts.filter { it.state.mark != GlanceMark.UsedUp }.all { it.later == null })
    }

    @Test
    fun itComesBackFromJson() {
        for (s in listOf(GlanceSnapshot.of(all, now), GlanceSample.snapshot(now), GlanceSnapshot(now, emptyList()))) {
            assertEquals(s, GlanceSnapshot.fromJson(Json.parse(Json.bytes(s.toJson()))))
        }
    }

    /** 别的版本写的、坏了的当没有（小组件照没配对过画） */
    @Suppress("UNCHECKED_CAST")
    @Test
    fun otherVersionsAndBrokenOnesAreNothing() {
        val good = GlanceSample.snapshot(now).toJson()
        assertEquals(GlanceSample.snapshot(now), GlanceSnapshot.fromJson(good))
        assertNull(GlanceSnapshot.fromJson(good + ("v" to 2L)))
        assertNull(GlanceSnapshot.fromJson(good - "v"))
        assertNull(GlanceSnapshot.fromJson(good - "accounts"))
        val one = (good["accounts"] as List<Map<String, Any?>>).first()
        val oddMark = one + ("state" to ((one["state"] as Map<String, Any?>) + ("mark" to "sleepy")))
        assertNull(GlanceSnapshot.fromJson(good + ("accounts" to listOf(oddMark))))
        assertNull(GlanceSnapshot.fromJson(good + ("accounts" to listOf(one - "name"))))
        assertNull(GlanceSnapshot.fromJson("[]"))
    }

    @Test
    fun theStoreKeepsItSealed() {
        val dir = tmp.root
        val f = dir.resolve("glance.bin")
        val key = box()
        val store = GlanceStore(dir, key)
        assertNull(store.read())
        val s = GlanceSnapshot.of(all, now)
        assertTrue(store.write(s))
        assertEquals(s, store.read())
        assertEquals(s, GlanceStore(dir, key).read())
        // 封着存：文件里看不出账号的名字；别的钥匙开不了，改过的开不了
        assertFalse(String(f.readBytes(), Charsets.UTF_8).contains("备用"))
        assertNull(GlanceStore(dir, box()).read())
        val bytes = f.readBytes()
        bytes[bytes.size - 1] = (bytes[bytes.size - 1] + 1).toByte()
        f.writeBytes(bytes)
        assertNull(store.read())
        // null 是删掉（没有配对的电脑了）；没有的再删一次也算成了
        assertTrue(store.write(s))
        assertTrue(store.write(null))
        assertFalse(f.exists())
        assertNull(store.read())
        assertTrue(store.write(null))
    }

    /** 「几分钟前更新」换字的地方（一天以内）正好是时间线上的那几个时候；一天以后每天换一次 */
    @Test
    fun theTimelineIsWhereTheTextChanges() {
        val changes = ArrayList<Double>()
        var last = GlanceText.updated(0.0)
        for (sec in 1..86400) {
            val t = GlanceText.updated(sec.toDouble())
            if (t != last) changes.add(sec.toDouble())
            last = t
        }
        assertEquals(GlanceText.updatedSteps, changes)
        assertEquals("刚刚更新", GlanceText.updated(-5.0))
        assertEquals("4 分钟前更新", GlanceText.updated(299.0))
        assertEquals("55 分钟前更新", GlanceText.updated(3599.0))
        assertEquals("1 天前更新", GlanceText.updated(86400.0))

        val t0 = 1_000_000.0
        val empty = GlanceSnapshot(t0, emptyList())
        assertNull(GlanceTimeline.next(null, t0))
        assertEquals(t0 + 60, GlanceTimeline.next(empty, t0) ?: 0.0, 0.0)
        assertEquals(t0 + 300, GlanceTimeline.next(empty, t0 + 240) ?: 0.0, 0.0)
        assertEquals(t0 + 7200, GlanceTimeline.next(empty, t0 + 3600) ?: 0.0, 0.0)
        assertEquals(t0 + 2 * 86400, GlanceTimeline.next(empty, t0 + 86400) ?: 0.0, 0.0)
        assertEquals(t0 + 3 * 86400, GlanceTimeline.next(empty, t0 + 2 * 86400 + 5) ?: 0.0, 0.0)
        // 额度恢复、用量重置的时候也重画
        val a = GlanceAccount(
            "p", "a", "claude", "工作", "工", null, false, GlanceState(null, "额度已用完", GlanceMark.UsedUp, false), idle(t0 + 30),
            listOf(GlanceMeter("5h", 100.0, t0 + 40, stale = false), GlanceMeter("周", 50.0, t0 + 45, stale = false)),
        )
        val s = GlanceSnapshot(t0, listOf(a))
        assertEquals(t0 + 30, GlanceTimeline.next(s, t0) ?: 0.0, 0.0)
        assertEquals(t0 + 40, GlanceTimeline.next(s, t0 + 30) ?: 0.0, 0.0)
        assertEquals(t0 + 45, GlanceTimeline.next(s, t0 + 40) ?: 0.0, 0.0)
        assertEquals(t0 + 60, GlanceTimeline.next(s, t0 + 45) ?: 0.0, 0.0)
        // 过了重置时间的那一格写「已重置」
        assertFalse(a.meters[0].isReset(t0 + 39))
        assertTrue(a.meters[0].isReset(t0 + 40))
    }

    @Test
    fun linksSayWhatWasTapped() {
        val odd = GlanceAccount("p 1&x=2", "a/b?c#d%e", "claude", "工作", "", null, false, idle(), meters = emptyList())
        assertEquals(GlanceLink.Target.Account("p 1&x=2", "a/b?c#d%e"), GlanceLink.parse(GlanceLink.account(odd)))
        assertEquals(GlanceLink.Target.Overview("codex"), GlanceLink.parse(GlanceLink.overview("codex")))
        // 缺了配对或者账号的打开总览；一个键写了几次的认头一个；别的链接（配对的、网页）不是小组件的
        assertEquals(GlanceLink.Target.Overview(null), GlanceLink.parse("cca-remote://account?p=x"))
        assertEquals(GlanceLink.Target.Account("x", "y"), GlanceLink.parse("cca-remote://account?p=x&a=y&p=z"))
        assertNull(GlanceLink.parse("cca-remote://pair?v=1&u=x"))
        assertNull(GlanceLink.parse("https://example.com/account?p=x&a=y"))
        assertNull(GlanceLink.parse("not a link"))
    }

    /** 记下 AppModel 交给小组件的每一份 */
    private class Sink : GlanceSink {
        val wrote: MutableList<GlanceSnapshot?> = Collections.synchronizedList(ArrayList())

        override suspend fun write(s: GlanceSnapshot?): Boolean {
            wrote.add(s)
            return true
        }
    }

    /** 演示的电脑，哪一台的服务器都没问到（没网） */
    private class Unreachable : Backend by DemoBackend(Dispatchers.Unconfined) {
        override val isDemo = false

        override fun list(): List<PeerListing> = DemoBackend(Dispatchers.Unconfined).list().map { it.copy(failure = RemoteFailure("network"), status = null) }
    }

    private fun withModel(b: Backend, body: (AppModel, Sink, CoroutineDispatcher) -> Unit) {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val sink = Sink()
            body(AppModel(MemPrefs(), { b }, "我的 Android 手机", main, glance = sink), sink, main)
        } finally {
            main.close()
        }
    }

    private fun waitUntil(what: String, ok: () -> Boolean) {
        val end = System.nanoTime() + 5_000_000_000L
        while (!ok()) {
            if (System.nanoTime() > end) throw AssertionError(what)
            Thread.sleep(20)
        }
    }

    @Test
    fun theAppWritesWhatTheWidgetShows() =
        withModel(Listed()) { model, sink, main ->
            runBlocking(main) { model.fetch() }
            val s = model.state.value
            assertEquals(listOf(GlanceSnapshot.of(s.hostedAccounts(), s.fetchedAt ?: 0.0)), sink.wrote.toList())
            // 和上次写的一样、不到 5 分钟：不再写（不然每 15 秒重画一次）。演示的数据照查的那一刻算（额度用完的正好 65 分钟后恢复），
            // 两次查之间「1 小时 5 分」可能正好变成「1 小时 4 分」：那样就该再写。照第二次查到的算一份比一比
            runBlocking(main) { model.fetch() }
            val again = model.state.value.let { GlanceSnapshot.of(it.hostedAccounts(), it.fetchedAt ?: 0.0) }
            val n = if (again.accounts == sink.wrote[0]?.accounts) 1 else 2
            assertEquals(n, sink.wrote.size)
            // 取消了一台：剩下那台的账号；都取消了：删掉
            val (first, second) = s.peers
            runBlocking(main) { model.unpair(first) }
            waitUntil("取消一台以后重写") { sink.wrote.size == n + 1 }
            assertEquals(s.hostedAccounts().filter { it.peer.pid == second.pid && !it.account.isAPI }.map { it.account.id }, sink.wrote[n]?.accounts?.map { it.account })
            runBlocking(main) { model.unpair(second) }
            waitUntil("都取消了以后删掉") { sink.wrote.size == n + 2 }
            assertNull(sink.wrote[n + 1])
        }

    @Test
    fun demoAndUnreachableLeaveItAlone() {
        withModel(Listed()) { model, sink, main ->
            runBlocking(main) {
                model.enterDemo()
                model.fetch()
            }
            assertTrue("演示模式不碰", sink.wrote.isEmpty())
        }
        withModel(Unreachable()) { model, sink, main ->
            runBlocking(main) { model.fetch() }
            assertTrue("一台都没问到：留着上次写的", sink.wrote.isEmpty())
        }
    }

    @Test
    fun tappingTheWidgetOpensThePage() =
        withModel(Listed()) { model, _, main ->
            runBlocking(main) { model.fetch() }
            val codex = model.state.value.hostedAccounts().first { it.account.tool == "codex" }
            runBlocking(main) {
                model.setTab(AppTab.Sessions)
                model.open(GlanceLink.account(GlanceAccount.of(codex, now)))
            }
            var t = model.state.value
            assertEquals(AppTab.Overview, t.tab)
            assertEquals(listOf(PageRoute.Account(AccountRef(codex.peer.pid, codex.account.id))), t.path(AppTab.Overview))
            assertEquals("codex", t.accountTool)
            // 账号以外的地方：总览的最上面，换到小组件的那个工具；认不出的工具只回到总览
            runBlocking(main) { model.open(GlanceLink.overview("agy")) }
            t = model.state.value
            assertEquals(AppTab.Overview, t.tab)
            assertTrue(t.path(AppTab.Overview).isEmpty())
            assertEquals("agy", t.accountTool)
            runBlocking(main) { model.open(GlanceLink.overview("vim")) }
            assertEquals("agy", model.state.value.accountTool)
        }
}
