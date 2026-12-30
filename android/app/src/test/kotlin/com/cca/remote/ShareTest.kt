package com.cca.remote

import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerShare
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.SessionSharing
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.ShareMember
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoShares
import com.cca.remote.model.KeyCommand
import com.cca.remote.model.PairPhase
import com.cca.remote.model.Pusher
import com.cca.remote.model.SharePage
import com.cca.remote.ui.Texts
import com.cca.remote.ui.manageFailure
import com.cca.remote.ui.openShareAsk
import com.cca.remote.ui.openShareFrom
import com.cca.remote.ui.shareDetail
import com.cca.remote.ui.shareEnded
import com.cca.remote.ui.shareLife
import com.cca.remote.ui.shareLinkGone
import com.cca.remote.ui.shareLinkState
import com.cca.remote.ui.shareName
import com.cca.remote.ui.shareNoList
import com.cca.remote.ui.shareRow
import com.cca.remote.ui.shareSeen
import com.cca.remote.ui.sharedDetail
import com.cca.remote.ui.sharedHidden
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.Executors

/**
 * 会话共享（model/Share.kt、ui/ShareTexts.kt）：那一页的规矩和说法；AppModel 里请电脑共享、让对方操作和给 Team 外面的链接先问、停止的那几步（演示的
 * 电脑当成真的：和真的启动器一样回话、先问）；别人只共享给这台手机看的会话：点了链接先问、打开、不再显示，不算配对的电脑
 */
class ShareTest {
    private val now = nowEpoch()
    private val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
    private val peer = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, "示例 Team")
    private val session = RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false, canShare = true), true, 0)
    private val all = (1..10).map { ShareMember("%016x".format(it), "设备 " + it, 20.0) }

    private fun page() = SharePage(1, peer, session)

    private fun sharing(members: List<ShareMember>?, shares: List<SessionShare> = emptyList(), team: String? = "示例 Team", error: String? = null) =
        SessionSharing(team, members, shares = shares, error = error)

    /** 等到 get 回的不是 null（最多 20 秒：请电脑做几样要一样一样隔开 3.2 秒） */
    private fun <T> waitFor(what: String, get: () -> T?): T {
        val end = System.nanoTime() + 20_000_000_000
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

    /** 挑设备：一个会话最多共享给 8 个，一次挑的不超过它；照列出来的先后；不在 Team 里了的跟着去掉 */
    @Test
    fun picksAtMostEight() {
        var p = page().took(sharing(all), 0)
        assertFalse("一台都没挑", p.canShare)
        assertTrue("给 Team 外面的链接不用挑", p.canMakeLink)
        for (m in all.reversed()) p = p.choose(m, true)
        assertEquals(ManageOp.shareMax, p.picked.size)
        assertEquals("照列出来的先后", all.drop(2).map { it.id }, p.picked)
        assertFalse("满了不再加", p.isChosen(all[0]))
        assertTrue(p.canShare)
        assertFalse("正在请电脑做", p.copy(busy = true).canShare)
        p = p.took(sharing(all.take(4), team = null), 0)
        assertEquals("不在 Team 里了的去掉", all.subList(2, 4).map { it.id }, p.picked)
        assertEquals("没说走哪个 Team 的照旧", "示例 Team", p.team)
        p = p.choose(all[2], false)
        assertEquals(listOf(all[3].id), p.picked)
    }

    /** 设备没要到：电脑说的原因；没说原因的照这里的；共享给了谁照样看得到 */
    @Test
    fun membersThatCouldNotBeAsked() {
        val one = SessionShare("a".repeat(32), false, "设备 1", member = all[0].id)
        val p = page().took(sharing(null, listOf(one), error = "连不上 Team 的服务器"), 0)
        assertNull(p.members)
        assertEquals("连不上 Team 的服务器", p.membersError)
        assertEquals(one, p.current(all[0]))
        assertNull(p.current(all[1]))
        assertEquals(Texts.shareNoList, page().took(sharing(null), 0).membersError)
        assertNull("再问要到了", p.took(sharing(all, listOf(one)), 0).membersError)
    }

    /** 问的时候以后又共享、停止过的：晚到的那一份里共享给了谁是旧的，只换设备；会话不在了什么都共享不了 */
    @Test
    fun aLateAnswerDoesNotUndoAChange() {
        val one = SessionShare("a".repeat(32), false, "设备 1", member = all[0].id)
        val shared = page().took(listOf(one))
        val late = shared.took(sharing(all), 0)
        assertEquals(all, late.members)
        assertEquals("刚共享的还在", listOf(one), late.shares)
        assertTrue(late.took(sharing(all), late.changes).shares.isEmpty())
        val over = late.choose(all[1], true).took(null)
        assertTrue(over.ended)
        assertFalse(over.canShare)
        assertFalse(over.canMakeLink)
        assertTrue(over.shares.isEmpty())
        // 那台电脑一时没连着：列表里没有它，回来了就又能共享
        val missing = late.choose(all[1], true).copy(missing = true)
        assertTrue(missing.ended)
        assertTrue(missing.copy(missing = false).canShare)
    }

    @Test
    fun words() {
        val at = now + 3600
        val clock = UsageText.backTime(at, now)
        val team = SessionShare("a".repeat(32), false, "MacBook Air", control = true, member = all[0].id)
        assertEquals("MacBook Air", Texts.shareName(team))
        assertEquals("能操作 · 到会话结束", Texts.shareDetail(team, now))
        val outside = SessionShare("c".repeat(32), true, "小李的手机", control = true, until = at, watching = true)
        assertEquals("外面的总是只能看", "Team 外面的 · 只能看 · 到 " + clock + " · 正在看", Texts.shareDetail(outside, now))
        val link = SessionShare("d".repeat(32), true, "", waiting = true, until = at)
        assertEquals("还没人打开的链接", Texts.shareName(link))
        assertEquals("只能看 · " + clock + " 以前有效", Texts.shareDetail(link, now))
        assertEquals("还没人打开，" + clock + " 以前有效", Texts.shareLinkState(link, now))
        assertEquals("「小李的手机」打开了：只能看，到 " + clock, Texts.shareLinkState(outside, now))
        assertEquals(Texts.shareLinkGone, Texts.shareLinkState(null, now))
        assertEquals(listOf("还没来过", "在线", "3 小时前在线"), listOf(null, 100.0, 3 * 3600.0).map { Texts.shareSeen(it) })
        assertEquals("正在共享" to "正在共享（2 个）", Texts.shareRow(1) to Texts.shareRow(2))
        assertEquals(listOf("到会话结束", "1 小时", "8 小时", "1 天", "7 天"), ShareLife.team.map { Texts.shareLife(it) })
        assertEquals("链接没有「到会话结束」，最长 1 天", listOf("30 分钟", "1 小时", "8 小时", "1 天"), ShareLife.link.map { Texts.shareLife(it) })
        val p = peer.copy(name = "小李的 Mac Studio", share = PeerShare("4".repeat(32), at))
        assertEquals("小李的 Mac Studio · 共享到 " + clock, Texts.sharedDetail(p, now))
        assertEquals("打开「小李的 Mac」共享给你的会话？", Texts.openShareAsk("小李的 Mac"))
        assertEquals("打开别人共享给你的会话？", Texts.openShareAsk(null))
        // 没成的：会话不在了、这个共享没有了照这里说；电脑上的 cca 说的原因本身就说全了，不再套一层
        val op = ManageOp.Share(session.sid, listOf(all[0].id), false, ShareLife.End, granted = false)
        assertEquals(Texts.shareEnded, Texts.manageFailure(op, "no_session", "那台电脑上没有这个会话了：刷新一下"))
        val said = "没有共享给「设备 1」：共享给那台设备的已经够多了；「设备 2」的共享好了"
        assertEquals(said, Texts.manageFailure(op, "failed", said))
        assertEquals("共享会话失败，请稍后再试", Texts.manageFailure(op, "failed", ""))
        // 打开链接没成的：大多要请对方再给一个，不说「重新配对」
        assertTrue(Texts.pairFailure("no_pairing", share = true).startsWith("链接已使用或已过期"))
        assertTrue(Texts.pairFailure("no_pairing").startsWith("二维码已使用或已过期"))
    }

    /** 共享给 Team 里的设备：只能看的马上就好；让它操作先问，不同意就不做，同意了换掉原来的；停止 */
    @Test
    fun sharingWithTheTeam() =
        withModel(Listed()) { model, main ->
            val s = model.state.value
            val (studio, air) = s.peers
            val one = s.listing(studio)?.sessions?.first { it.sid == DemoShares.sid } ?: throw AssertionError("没有「部署排查」")
            assertEquals("已经共享给了一台", 1L, one.info.shared)
            assertTrue(s.canOpenShare(one, studio))
            val other = s.listing(air)?.sessions?.first() ?: throw AssertionError("MacBook Air 上没有会话")
            assertFalse("MacBook Air 没让这台手机管理", s.canOpenShare(other, air))
            runBlocking(main) { model.openShare(other, air) }
            assertNull(model.state.value.shareFor)

            runBlocking(main) { model.openShare(one, studio) }
            val key = waitFor("Team 里的设备") { model.state.value.shareFor?.takeIf { it.members != null } }.key
            fun page() = model.state.value.shareFor ?: throw AssertionError("那一页关掉了")
            assertEquals(DemoShares.members, page().members)
            assertEquals(listOf<String?>(DemoShares.members[1].id), page().shares.map { it.member })
            assertTrue("盖着别的几页", model.state.value.overlaid)

            val m = DemoShares.members[0]
            runBlocking(main) {
                model.updateShare(key) { it.choose(m, true) }
                model.share(key)
            }
            val viewing = waitFor("共享好了") { model.state.value.shareFor?.takeIf { it.done != null && !it.busy } }
            assertEquals("已经共享给「" + m.name + "」（只能看）", viewing.done)
            assertEquals(false, viewing.current(m)?.control)
            assertEquals(2, viewing.shares.size)
            assertTrue("挑好的清掉", viewing.chosen.isEmpty())

            // 让它操作：先问；不同意什么都没变
            runBlocking(main) {
                model.updateShare(key) { it.choose(m, true).copy(control = true) }
                model.share(key)
            }
            val ask = waitFor("先问一句") { model.state.value.shareFor?.ask }
            assertEquals("让「" + m.name + "」操作这个会话吗？", ask.question)
            assertTrue(ask.detail, ask.detail.contains("「" + m.name + "」是 " + m.id + "（"))
            assertFalse(page().busy)
            runBlocking(main) { model.answerShare(key, ask, yes = false) }
            assertNull(page().ask)
            assertEquals(false, page().current(m)?.control)
            // 同意了：换掉它原来那个只能看的
            runBlocking(main) { model.answerShare(key, ask, yes = true) }
            waitFor("能操作了") { model.state.value.shareFor?.takeIf { it.current(m)?.control == true } }
            assertEquals(2, page().shares.size)

            runBlocking(main) { page().current(m)?.let { model.stopShare(key, it) } }
            waitFor("停止了") { model.state.value.shareFor?.takeIf { it.current(m) == null && it.done == "已经停止共享" } }
            runBlocking(main) { model.closeShare() }
            assertNull(model.state.value.shareFor)
        }

    /** 给 Team 外面的人一个链接：总是先问；开好了还没人打开；停止以后作废。关掉那一页以后回来的结果在底下的提示里说 */
    @Test
    fun aLinkForAnOutsider() =
        withModel(Listed()) { model, main ->
            val p = model.state.value.peers.first()
            val one = model.state.value.listing(p)?.sessions?.first { it.sid == DemoShares.sid } ?: throw AssertionError("没有「部署排查」")
            runBlocking(main) { model.openShare(one, p) }
            val key = waitFor("Team 里的设备") { model.state.value.shareFor?.takeIf { it.members != null } }.key
            runBlocking(main) {
                model.updateShare(key) { it.copy(outside = true) }
                model.makeShareLink(key)
            }
            val ask = waitFor("先问一句") { model.state.value.shareFor?.ask }
            assertEquals("给一个只能看的链接吗？", ask.question)
            assertTrue("说清楚看得到什么", "只能看" in ask.detail)
            runBlocking(main) { model.answerShare(key, ask, yes = true) }
            val page = waitFor("链接") { model.state.value.shareFor?.takeIf { it.link != null } }
            val link = page.link ?: throw AssertionError("没有链接")
            assertEquals("是共享的链接，不是配对的", true, PairInvite.parse(link.url)?.share)
            val s = page.linkShare ?: throw AssertionError("共享里没有它")
            assertTrue(s.waiting && s.outside && !s.control)
            // 停止了，那一页也关掉了：结果在底下说
            runBlocking(main) {
                model.stopShare(key, s)
                model.closeShare()
            }
            val toast = waitFor("停止了的提示") { model.state.value.toast }
            assertEquals("「" + p.name + "」：已经停止共享", toast.text)
        }

    /** 别人只共享给这台手机看的会话：点了链接先问，打开了只能看，不算配对的电脑；不再显示以后终端断开、列表里没有了 */
    @Test
    fun openingWhatOthersShared() =
        withModel(Listed()) { model, main ->
            val before = model.state.value
            assertEquals(listOf("小李的 Mac Studio"), before.shares.map { it.name })
            runBlocking(main) { model.open(DemoShares.url(before.shares.first())) }
            val inv = (model.state.value.pairing as? PairPhase.Confirm)?.invite ?: throw AssertionError("没先问")
            assertTrue(inv.share)
            assertEquals("「小李的 Mac Studio」共享的会话，经 demo.example.com 中转", Texts.openShareFrom(inv))
            runBlocking(main) { model.pair(inv) }
            val opened = waitFor("打开好了") { (model.state.value.pairing as? PairPhase.Done)?.peer }
            assertNotNull(opened.share)
            assertEquals("不算配对的电脑", before.peers.map { it.pid }, model.state.value.peers.map { it.pid })
            assertEquals(2, model.state.value.shares.size)

            runBlocking(main) { model.watchShared(opened) }
            val t = waitFor("它的终端") { model.state.value.terminal }
            assertNull("配对那一页关掉了", model.state.value.pairing)
            assertEquals(opened.share?.sid, t.session.sid)
            assertTrue("只能看", t.readOnly)
            assertEquals(AppTab.Sessions, model.state.value.tab)
            assertFalse("共享不了别人共享来的", model.state.value.canOpenShare(t.session, opened))
            assertTrue("没有通知：不登记推送", Pusher.openOf(model.state.value).isEmpty())
            runBlocking(main) { model.hideShared(opened) }
            assertNull("终端断开了", model.state.value.terminal)
            waitFor("列表里没有了") { model.state.value.takeIf { x -> x.shares.none { it.pid == opened.pid } } }
            assertEquals(Texts.sharedHidden(opened), waitFor("提示") { model.state.value.toast }.text)
        }

    /** 没配对过电脑、只有别人共享来的会话：不是欢迎页，也没有账号那几页；都没有了才回欢迎页 */
    @Test
    fun onlySharedSessions() =
        withModel(Listed()) { model, main ->
            assertTrue(model.state.value.started)
            assertFalse(model.state.value.sharedOnly)
            for (p in model.state.value.peers) runBlocking(main) { model.unpair(p) }
            val s = waitFor("只剩共享来的") { model.state.value.takeIf { it.peers.isEmpty() } }
            assertTrue(s.started && s.sharedOnly)
            assertTrue("查得了", KeyCommand.Refresh.enabled(s, home = true))
            assertFalse("没有总览", KeyCommand.Overview.enabled(s, home = true))
            assertFalse("不弹新手教程", s.guideReady(home = true))
            runBlocking(main) { model.hideShared(s.shares.single()) }
            assertFalse(waitFor("都没有了") { model.state.value.takeIf { it.shares.isEmpty() } }.started)
        }
}
