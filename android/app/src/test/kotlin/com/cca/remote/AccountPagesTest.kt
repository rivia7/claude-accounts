package com.cca.remote

import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.HostCost
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Peer
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppState
import com.cca.remote.model.CostRemoved
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostSessionOrder
import com.cca.remote.model.DemoAccounts
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.Pages
import com.cca.remote.model.hostStatuses
import com.cca.remote.model.hostedAccounts
import com.cca.remote.ui.AccountDetail
import com.cca.remote.ui.AccountSessions
import com.cca.remote.ui.Advice
import com.cca.remote.ui.CostChart
import com.cca.remote.ui.CostScale
import com.cca.remote.ui.CostSection
import com.cca.remote.ui.CostSessions
import com.cca.remote.ui.CostStats
import com.cca.remote.ui.CostTotal
import com.cca.remote.ui.DeskPainter
import com.cca.remote.ui.Glyph
import com.cca.remote.ui.Overview
import com.cca.remote.ui.SharingGroups
import com.cca.remote.ui.Texts
import com.cca.remote.ui.UploadedLine
import com.cca.remote.ui.UsageStats
import com.cca.remote.ui.canWhy
import com.cca.remote.ui.costOrphanNote
import com.cca.remote.ui.costRemovedNote
import com.cca.remote.ui.launchCommand
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 账号的几页（总览、账号页、用量统计、折合金额、会话用量、共享与同步）的口径和说法：拿演示的两台电脑（DemoAccounts，和 iPhone 的演示数据一样）
 * 放上来的账号查
 */
class AccountPagesTest {
    private val now = nowEpoch()
    private val state: AppState = DemoBackend(Dispatchers.Unconfined).let { b ->
        AppState(peers = b.peers(), listings = b.list().associateBy { it.peer.pid }, fetchedAt = now)
    }
    private val all = state.hostedAccounts()

    private fun named(name: String) = all.first { it.account.name == name }

    @Test
    fun accountsComeInPairingOrder() {
        // 第一台电脑的四个（工作、个人、备用、API），然后是 MacBook Air 的三个（截图的 --ei account 照这个数）
        assertEquals(7, all.size)
        assertEquals(listOf("工作", "个人", "备用", "API", "账号 2", "副号", "Gemini"), all.map { it.account.name })
    }

    @Test
    fun statsLeaveOutApiAccounts() {
        val rows = Pages.statsRows(all)
        assertTrue(rows.none { it.account.isAPI })
        assertEquals(listOf("claude", "codex", "agy"), Pages.groups(rows).map { it.tool })
        val lines = rows.flatMap { Pages.statsLines(it) }
        assertTrue(UsageStats.subtitle(lines, now), UsageStats.subtitle(lines, now).startsWith("最近 12 周每周用了多少额度。从 "))
        assertEquals("还没有记录：电脑上的 cca 每次查询用量时会记录本周的用量，满一周后这里就会显示统计。", UsageStats.subtitle(emptyList(), now))
    }

    @Test
    fun adviceFollowsTheMood() {
        // 出口有问题的（MacBook Air 上的「副号」）：用不了，说结果、在电脑上点哪个重新检测
        val exit = named("副号").account
        assertTrue(AccountMood(exit, now).trouble is AccountTrouble.Exit)
        val e = Advice.make(exit, AccountMood(exit, now), now)
        assertEquals(Advice.Level.Bad, e.level)
        assertTrue(e.text, e.text.startsWith("出口有问题：") && e.text.endsWith("重新检测。"))
        // 路由器选错了节点的（Gemini）
        val node = named("Gemini").account
        assertEquals(
            Advice(Advice.Level.Warn, "路由器给这个账号选错了节点：在电脑上点「同步路由器」（或运行 cca router sync）就能修好。"),
            Advice.make(node, AccountMood(node, now), now),
        )
        // 每个演示账号都有一句
        for (r in all) assertTrue(r.account.name, Advice.make(r.account, AccountMood(r.account, now), now).text.isNotEmpty())
    }

    @Test
    fun emptySessionsSayHowToStartOne() {
        val a = named("备用").account
        val none = "电脑上暂无这个账号可接入的会话。"
        assertEquals(none + "在电脑的终端里运行 " + Texts.launchCommand(a) + " 启动一个，就会显示在这里。", AccountSessions.empty(a, launch = false, remoteOff = false))
        assertEquals(
            none + "电脑上「远程会话」的开关关着，在终端里启动的会话接不上：先在电脑上打开它（或运行 cca remote on）。",
            AccountSessions.empty(a, launch = false, remoteOff = true),
        )
        val missing = a.copy(whyCLI = "tool_missing")
        assertEquals(none + Texts.canWhy("tool_missing", a.tool) + "，无法在终端里启动这个账号。", AccountSessions.empty(missing, launch = false, remoteOff = true))
        assertEquals(
            none + Texts.canWhy("tool_missing", a.tool) + "，无法在终端里启动这个账号；可以点「新建会话」在电脑上启动一个。",
            AccountSessions.empty(missing, launch = true, remoteOff = false),
        )
    }

    /** 账号页顶上的提示卡片（照 iPhone 的 AccountDetailView.tip）：说这一页有哪几节、哪些能请电脑做 */
    @Test
    fun accountTipLikeTheIphone() {
        val head = "名字下方的提示说明这个账号现在能否使用，以及下一步该做什么（登录、检测出口这类操作要在电脑上做"
        val usage = "下方是用量、折合金额（点图上的一根柱子，下面那一行说那一项的细节）"
        val tail = "最下面是这个账号在电脑上的会话，点击一个接入。"
        val net = all.firstNotNullOf { it.account.net }
        val claude = named("工作").account.copy(net = null, exitTz = null)
        assertEquals(head + "）。" + usage + "；" + tail, AccountDetail.tip(claude))
        assertEquals(head + "；刷新用量、改别名可以在这一页请电脑做）。" + usage + "；" + tail, AccountDetail.tip(claude, manage = true))
        val codex = claude.copy(tool = "codex", net = net, exitTz = false)
        assertEquals(head + "；刷新用量、改别名、重置额度、时区跟出口可以在这一页请电脑做）。" + usage + "和网络出口；" + tail, AccountDetail.tip(codex, manage = true))
        assertEquals("没让远程管理：不说能请电脑做的", head + "）。" + usage + "和网络出口；" + tail, AccountDetail.tip(codex))
        val api = named("API").account
        assertEquals(head + "）。" + tail, AccountDetail.tip(api.copy(net = null)))
        assertEquals(head + "）。下方是接口的连接检测；" + tail, AccountDetail.tip(api.copy(net = net)))
    }

    @Test
    fun accountPageScrollsToCost() {
        // 提示卡片那一项（关掉了也在、是空的）、头、用量、每周用量（Antigravity 每组一节），然后是折合金额
        assertEquals(4, AccountDetail.costIndex(named("工作").account, dropped = false))
        assertEquals(5, AccountDetail.costIndex(named("Gemini").account, dropped = false))
        assertEquals(3, AccountDetail.costIndex(named("API").account, dropped = false))
        // 书房组不再给的「备用」：那台电脑让这台手机远程管理时头下面多一块（问收起来还是留着），折合金额往后挪一项
        val spare = named("备用").account
        assertEquals("书房组", spare.dropped?.name)
        assertEquals(5, AccountDetail.costIndex(spare, dropped = true))
        // 第三方 API 账号没有折合金额那一节；用过「工作」的两台设备在菜单里（这台电脑在前）
        val api = named("API")
        assertFalse(CostSection.shows(api.account, api.host))
        val work = named("工作")
        assertTrue(CostSection.shows(work.account, work.host))
        assertEquals(listOf("studio-mac（这台电脑）", "lab-studio"), CostSection.options(work.account.cost!!).map { it.label })
    }

    @Test
    fun costPageAddsUpAndNotes() {
        val rows = Pages.costRows(all)
        val hostList = state.hostStatuses()
        val orphans = Pages.costOrphans(hostList, CostScope.All)
        val removed = Pages.costRemoved(Pages.removedShares(hostList, all), hostList, CostScope.All)
        // 第一台电脑放了「不在列表里的账号」「无法识别账号」：说都算进了合计，分别列在各组最后、最下面
        assertEquals(listOf(Texts.costRemovedNote(null), Texts.costOrphanNote(null)), CostStats.notes(rows, hostList, orphans, removed, CostScope.All, null))
        // 没有账号：金额是 0，平均算不出来
        assertEquals(listOf(0L, null, 0L), CostTotal.figures(emptyList(), true))
        assertTrue(CostScale.make(rows, orphans, CostScope.All, false, now).machines)
        val what = "按官方 API 价格把每个账号用掉的 token 折算成美元，不是实际花费。"
        assertEquals(what, CostStats.subtitle(emptyList(), now))
        assertTrue(CostStats.subtitle(hostList.mapNotNull { it.second.cost }, now).let { it.startsWith(what + "电脑上") && it.endsWith("统计。") })
    }

    /**
     * 「不在列表里的账号」：工作室的 Mac mini 上删掉了的那个 Claude 账号，它自己的那一份和以前经 Team 同步过的 office-imac 上的那一份并成
     * 一行（一个账号），算进合计；office-imac 是一台能选的设备，只看它时只有那一份；Claude 那一组照旧在
     */
    @Test
    fun removedAccountsAreCounted() {
        val hostList = state.hostStatuses()
        val rows = Pages.costRows(all)
        val shares = Pages.removedShares(hostList, all)
        assertEquals(listOf(true, false), shares.map { it.own })
        assertEquals("office-imac", shares.last().name)
        val removed = Pages.costRemoved(shares, hostList, CostScope.All)
        assertEquals(listOf("claude" to 1L), removed.map { it.tool to it.accounts })
        assertEquals(shares.sumOf { it.cost.total(false) }, removed.single().cost.total(false))
        val office = Pages.costDevices(rows, hostList, shares).first { it.name == "office-imac" }
        val only = Pages.costRemoved(shares, hostList, CostScope.Device(office.key))
        assertEquals(listOf(shares.last().cost.total(false)), only.map { it.cost.total(false) })
        assertEquals(listOf("claude", "codex", "agy"), Pages.costGroups(rows, removed).map { it.tool })
        // 合计里有它和「无法识别账号」：比只算列着的账号多
        val listed = CostTotal.figures(CostTotal.shown(rows, CostScope.All), false)[2] ?: 0L
        val orphans = Pages.costOrphans(hostList, CostScope.All)
        assertTrue(orphans.isNotEmpty())
        val extra = removed.sumOf { it.cost.total(false) } + orphans.sumOf { it.cost.total(false) }
        assertTrue(extra > 0)
        assertEquals(listed + extra, CostTotal.figures(CostTotal.parts(rows, removed, orphans, CostScope.All).costs, false)[2])
        // 别的电脑上没有列着这个账号：照加；列着它、那一行用过的设备里有这一台的，已经在里面了
        assertFalse(Pages.listedElsewhere("claude", shares.first().entry, shares.first().key, all, unknown = false))
        val work = named("工作").account
        assertTrue(Pages.listedElsewhere("claude", work.aid, work.cost!!.devices.first().key, all, unknown = false))
    }

    /**
     * 合计那一块（CostTotal.parts）：列着的账号、「不在列表里的账号」、「无法识别账号」都算进合计；分工具列时各工具那一行（带着它的「不在
     * 列表里的账号」）加上「无法识别账号」那一行就是合计。看所有设备、只看工作室的 Mac mini、只看 office-imac（没和这台手机配对的）都是
     */
    @Test
    fun costTotalIsItsLinesAddedUp() {
        val hostList = state.hostStatuses()
        val rows = Pages.costRows(all)
        val shares = Pages.removedShares(hostList, all)
        for (scope in listOf(CostScope.All, CostScope.Device(DemoAccounts.STUDIO), CostScope.Device(DemoAccounts.OFFICE))) {
            val p = CostTotal.parts(Pages.costListed(rows, scope), Pages.costRemoved(shares, hostList, scope), Pages.costOrphans(hostList, scope), scope)
            assertTrue("$scope 有金额", p.costs.isNotEmpty())
            if (p.tools.isEmpty()) {
                assertTrue("$scope：只有一种工具时不分开列，也没有单独的「无法识别账号」那一行", p.orphan.isEmpty())
                continue
            }
            for (days in listOf(false, true)) {
                val total = CostTotal.figures(p.costs, days)
                val lines = p.tools.map { CostTotal.figures(it.second, days) } + listOf(CostTotal.figures(p.orphan, days))
                for (i in 0..2) assertEquals("$scope $days $i", total[i] ?: 0L, lines.sumOf { it[i] ?: 0L })
            }
        }
        // 所有设备：三种工具分开列，Claude 那一行带着「不在列表里的账号」，「无法识别账号」单独一行
        val removed = Pages.costRemoved(shares, hostList, CostScope.All)
        val p = CostTotal.parts(rows, removed, Pages.costOrphans(hostList, CostScope.All), CostScope.All)
        assertEquals(listOf("claude", "codex", "agy"), p.tools.map { it.first })
        assertEquals(rows.count { it.account.tool == "claude" && it.account.cost != null } + removed.size, p.tools.first().second.size)
        assertTrue(p.orphan.isNotEmpty())
    }

    /** 一份折合金额（宿主给的样子）：这一周、今天各一项，都是 cents 美分 */
    private fun costDoc(cents: Long): Map<String, Any?> =
        mapOf("week_end" to now + 3600, "day_end" to now + 3600, "weeks" to listOf(cents), "days" to listOf(cents), "sum" to listOf(cents, cents))

    /**
     * 「不在列表里的账号」去重（Pages.removedShares）：同一个账号在同一台设备上的只算一次（两台电脑都放了它）；别的设备是配对着的电脑、
     * 它把这种工具不在列表里的账号并成了一项（认不出是哪几个）时，那台设备的那一份当作在那一项里了。图的纵轴也照这几行的柱子
     */
    @Test
    fun removedSharesCountOnce() {
        val (one, two) = state.hostStatuses()
        val ka = "a1".repeat(8)
        val kb = "b2".repeat(8)
        val kd = "d4".repeat(8)
        val aid = "c9".repeat(16)
        fun share(k: String, cents: Long) = mapOf("k" to k, "name" to "设备 " + k.take(2), "cost" to costDoc(cents))
        fun account(cents: Long, vararg others: Map<String, Any?>) =
            mapOf("tool" to "claude", "n" to 1, "aid" to aid, "cost" to costDoc(cents), "others" to others.toList())
        fun host(h: Pair<Peer, HostStatus>, me: String, vararg removed: Map<String, Any?>) =
            h.first to h.second.copy(cost = HostCost.fromJson(mapOf("me" to me, "removed" to removed.toList())))
        // 第二台电脑把它不在列表里的 Claude 账号并成了一项：第一台放的这个账号在第二台上的那一份（30 美分）已经在那一项里了
        val merged = listOf(
            host(one, ka, account(100, share(kb, 30), share(kd, 7))),
            host(two, kb, mapOf("tool" to "claude", "n" to 2, "cost" to costDoc(50))),
        )
        val s1 = Pages.removedShares(merged, emptyList())
        assertEquals(listOf(ka to 100L, kb to 50L, kd to 7L), s1.map { it.key to it.cost.total(false) })
        assertEquals(listOf(1L, 2L), Pages.costRemoved(s1, merged, CostScope.All).map { it.accounts })
        // 两台电脑都放了这个账号（各带着另一台上的那一份）：每台设备上的那一份只算一次
        val both = listOf(
            host(one, ka, account(100, share(kb, 30), share(kd, 7))),
            host(two, kb, account(30, share(ka, 100), share(kd, 7))),
        )
        val s2 = Pages.removedShares(both, emptyList())
        assertEquals(listOf(ka to 100L, kb to 30L, kd to 7L), s2.map { it.key to it.cost.total(false) })
        assertEquals(137L, Pages.costRemoved(s2, both, CostScope.All).sumOf { it.cost.total(false) })
        // 纵轴照画出来的最高的柱子：「不在列表里的账号」那一行的也算
        val rows = Pages.costRows(all)
        val orphans = Pages.costOrphans(state.hostStatuses(), CostScope.All)
        val plain = CostScale.make(rows, orphans, CostScope.All, false, now)
        val big = CostRemoved(one.first, "claude", 1, AccountCost.fromJson(costDoc(100_000_000)) ?: throw AssertionError("读不了"))
        val tall = CostScale.make(rows, orphans, CostScope.All, false, now, removed = listOf(big))
        assertTrue(tall.top > plain.top)
        assertTrue(tall.top >= CostChart.maxUSD(listOf(big.cost.weeks)))
    }

    /** 会话用量按金额：各台电脑放上来的按金额挑的那一份，金额多的在前；都没放（以前的 cca）不给选，按金额时说只排得了最后使用的几个 */
    @Test
    fun costSessionsByUsd() {
        val hosts = state.hostStatuses()
        assertTrue(Pages.costSessionsOfferUSD(hosts))
        val byTime = Pages.costSessions(hosts)
        val byUSD = Pages.costSessions(hosts, CostSessionOrder.Usd)
        assertTrue(byUSD.partial.isEmpty())
        for (g in byUSD.groups) {
            val cents = g.items.map { it.session.cents }
            assertEquals(cents.sortedDescending(), cents)
            assertTrue(g.items.all { it.byUSD })
        }
        for (g in byTime.groups) {
            val last = g.items.map { it.session.lastEpoch }
            assertEquals(last.sortedDescending(), last)
        }
        // 展开了的按编号记：两种排法的编号不一样，换了排法不串
        val timeIds = byTime.groups.flatMap { g -> g.items.map { it.id } }.toSet()
        assertTrue(byUSD.groups.flatMap { g -> g.items.map { it.id } }.none { it in timeIds })
        // 以前的 cca：只放了按时间的那一份
        val oldCost = HostCost.fromJson(mapOf("prices_date" to "2026-11-01", "sessions" to listOf(listOf("claude", null, "~/srv", now - 600, now - 60, 1.5, 3))))
        val old = hosts.map { (p, st) -> p to st.copy(cost = oldCost) }
        assertFalse(Pages.costSessionsOfferUSD(old))
        assertEquals(hosts.map { it.first }, Pages.costSessions(old, CostSessionOrder.Usd).partial)
    }

    @Test
    fun costSessionDetails() {
        val found = Pages.costSessions(state.hostStatuses())
        val first = found.groups.first().items.first()
        val lines = CostSessions.detailLines(first.session, now)
        assertEquals("时间", lines.first().first)
        assertTrue(lines.map { it.first }.all { it in listOf("时间", "请求", "token", "模型") })
    }

    @Test
    fun uploadedLineNamesMachines() {
        val hosts = state.hostStatuses()
        val two = UploadedLine.text(hosts, now)
        assertTrue(two, two.startsWith("「工作室的 Mac mini」") && two.contains("更新；「MacBook Air」") && two.endsWith("更新"))
        assertTrue(UploadedLine.text(hosts.take(1), now).startsWith("电脑"))
    }

    @Test
    fun sharingGroupsByTeam() {
        val found = SharingGroups.of(state.peers) { state.listing(it) }
        assertEquals(1, found.teams.size)
        assertEquals("示例 Team", found.teams[0].name)
        assertEquals(listOf("工作室的 Mac mini", "MacBook Air"), found.teams[0].machines.map { it.peer.name })
        assertTrue(found.others.isEmpty())
        // 还没查到的电脑另列
        val asking = SharingGroups.of(state.peers) { null }
        assertTrue(asking.teams.isEmpty())
        assertEquals(listOf("正在查询…", "正在查询…"), asking.others.map { it.second })
    }

    @Test
    fun overviewRules() {
        // 一行放几张卡片：每张至少 150 宽、间隔 12
        assertEquals(listOf(1, 1, 2, 4), listOf(150.dp, 311.dp, 312.dp, 640.dp).map { Overview.columns(it) })
        assertEquals(Glyph.Table to true, Overview.problemLook("table_invalid"))
        assertEquals(Glyph.Gear to false, Overview.problemLook("settings_problems"))
        assertEquals(Glyph.Octagon to true, Overview.problemLook("something_new"))
        // 第一台电脑没有 Gemini 的账号，也没报 Gemini 的问题、没有新版本：这一组不列；MacBook Air 有新版本，照列
        val (studio, air) = state.peers
        assertTrue(Overview.skipped(state.listing(studio), emptyList(), "agy"))
        assertFalse(Overview.skipped(state.listing(air), emptyList(), "claude"))
    }

    /** 工位显示器里滚动的代码每一帧都往上走（每秒 12 点）：2001 年以来的秒数乘 12 有一百亿上下，按 Float 算要隔 85 秒才动一下 */
    @Test
    fun codeOnTheScreenMovesEveryFrame() {
        val t = 8.18e8 // 2026 年前后
        val (s0, o0) = DeskPainter.codeScroll(t)
        for (dt in listOf(0.1, 0.25, 1.0)) {
            val (s, o) = DeskPainter.codeScroll(t + dt)
            assertEquals("过了 ${dt} 秒", dt * 12, (s - s0) * 7 + (o - o0).toDouble(), 1e-3)
            assertTrue(o in 0f..7f)
        }
    }
}
