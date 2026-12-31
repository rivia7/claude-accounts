package com.cca.remote

import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostBrowserPlan
import com.cca.remote.kit.HostCost
import com.cca.remote.kit.HostReview
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostTeam
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ServerPaths
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.roundAway
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.CostRemoved
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostSessionOrder
import com.cca.remote.model.DemoAccounts
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.DemoTweaks
import com.cca.remote.model.HostedAccount
import com.cca.remote.model.Pages
import com.cca.remote.model.hostStatuses
import com.cca.remote.model.hostedAccounts
import com.cca.remote.model.liveTier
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
import com.cca.remote.ui.ReviewMap
import com.cca.remote.ui.SharingGroups
import com.cca.remote.ui.Texts
import com.cca.remote.ui.UploadedLine
import com.cca.remote.ui.UsageStats
import com.cca.remote.ui.accountsElsewhere
import com.cca.remote.ui.browserPlanName
import com.cca.remote.ui.canWhy
import com.cca.remote.ui.costOrphanNote
import com.cca.remote.ui.costRemovedNote
import com.cca.remote.ui.costSessionLine
import com.cca.remote.ui.costSessionSummary
import com.cca.remote.ui.costSessionTitle
import com.cca.remote.ui.costUnattributedOld
import com.cca.remote.ui.deskLabel
import com.cca.remote.ui.fingerprintGlance
import com.cca.remote.ui.freshness
import com.cca.remote.ui.launchCommand
import com.cca.remote.ui.reviewCount
import com.cca.remote.ui.reviewMapEmpty
import com.cca.remote.ui.reviewOutcome
import com.cca.remote.ui.reviewTalkLine
import com.cca.remote.ui.reviewTalkName
import com.cca.remote.ui.teamBrowser
import com.cca.remote.ui.teamEntries
import com.cca.remote.ui.teamStanding
import com.cca.remote.ui.usageEmptyReason
import com.cca.remote.ui.usageError
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 账号的几页（总览、账号页、用量统计、折合金额、会话与评审、共享与同步）的口径和说法：拿演示的两台电脑（DemoAccounts，和 iPhone 的演示数据一样）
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

    /** 几台电脑上的同一个账号，用量统计留登录着的那份：没登录的那份只有别的设备同步过来的，从开始同步那天才有（docs/dev/usage.md「额度同步」） */
    @Test
    fun statsPreferTheLoggedInCopy() {
        val (_, air) = state.peers
        val airHost = state.listing(air)?.status ?: throw AssertionError("MacBook Air 没放上来")
        val work = named("工作")
        assertTrue(work.account.weeks != null)
        // MacBook Air 上没登录「工作」，放上来得晚
        val away = HostedAccount(air, airHost.copy(age = -60.0), work.account.copy(login = "logged_out"))
        fun kept(rows: List<HostedAccount>) = Pages.statsRows(rows).single { it.account.name == "工作" }
        assertEquals("logged_in", kept(all + away).account.login)
        assertEquals("先后反过来也一样", "logged_in", kept(listOf(away) + all).account.login)
        // 登录着的那份还没有每周用量：留有的那份
        val bare = work.copy(account = work.account.copy(weeks = null))
        assertEquals("logged_out", kept(all.map { if (it === work) bare else it } + away).account.login)
    }

    /**
     * 同一个 Team 里别的设备查到、同步过来的额度：说是哪台设备查的，刚查到的有绿点、不画成灰的；那台电脑上没登录的账号还没有用量时，说别的设备
     * 查询后会显示在这里（docs/dev/usage.md「额度同步」）
     */
    @Test
    fun usageFromAnotherDevice() {
        val a = named("Gemini").account
        val u = a.usage!!
        assertEquals("lab-studio", u.by)
        assertEquals("3 分钟前在 lab-studio 上查询" to true, Texts.freshness(u, now))
        assertEquals("2 小时前在 lab-studio 上查询" to false, Texts.freshness(u, now + 7200))
        assertEquals("数据已经过时，2 小时前在 lab-studio 上查询" to false, Texts.freshness(u.copy(stale = true), now + 7200))
        assertEquals("在 lab-studio 上查询" to false, Texts.freshness(u.copy(fetchedEpoch = null), now))
        assertFalse(u.isOld)
        assertFalse("这台电脑自己这次没查成，画的是别的设备刚查到的", u.copy(errorCode = "timeout").isOld)
        assertTrue(u.copy(stale = true).isOld)
        // 那台电脑自己查的：说法和以前一样
        assertEquals("3 分钟前查询" to true, Texts.freshness(u.copy(by = null, source = "live"), now))
        assertEquals("缓存，3 分钟前更新" to false, Texts.freshness(u.copy(by = null), now))
        assertEquals("数据已经过时，2 小时前更新" to false, Texts.freshness(u.copy(by = null, stale = true), now + 7200))
        assertTrue(u.copy(by = null, errorCode = "timeout").isOld)
        val away = a.copy(usage = null, login = "logged_out", usageSynced = true)
        assertEquals("未登录，无法查询用量；Team 里别的设备查询后会显示在这里。", usageEmptyReason(away))
        assertEquals("登录的不是这个账号，无法查询用量；Team 里别的设备查询后会显示在这里。", usageEmptyReason(away.copy(login = "email_mismatch")))
        assertEquals("未登录，无法查询用量。", usageEmptyReason(away.copy(usageSynced = false)))
        assertEquals("没有安装对应的命令", Texts.usageError("noclient"))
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
        // 演示的「工作」能检测模型（fp_can）、有浏览器资料：先当它都没有
        val claude = named("工作").account.copy(net = null, exitTz = null, fingerprintCan = false, browser = null)
        assertEquals(head + "）。" + usage + "；" + tail, AccountDetail.tip(claude))
        assertEquals(head + "；刷新用量、改别名可以在这一页请电脑做）。" + usage + "；" + tail, AccountDetail.tip(claude, manage = true))
        val codex = claude.copy(tool = "codex", net = net, exitTz = false)
        assertEquals(head + "；刷新用量、改别名、重置额度、时区跟出口可以在这一页请电脑做）。" + usage + "和网络出口；" + tail, AccountDetail.tip(codex, manage = true))
        // 能请电脑检测模型的（fp_can）
        assertEquals(head + "；刷新用量、改别名、检测模型可以在这一页请电脑做）。" + usage + "；" + tail, AccountDetail.tip(claude.copy(fingerprintCan = true), manage = true))
        assertEquals("没让远程管理：不说", head + "）。" + usage + "；" + tail, AccountDetail.tip(claude.copy(fingerprintCan = true)))
        // 能请电脑备份、恢复浏览器资料的（browser：那台电脑让这台手机远程管理时才放上来）
        val browser = named("工作").account.browser
        assertTrue(browser != null)
        assertEquals(head + "；刷新用量、改别名、备份和恢复浏览器资料可以在这一页请电脑做）。" + usage + "；" + tail, AccountDetail.tip(claude.copy(browser = browser), manage = true))
        assertEquals("没让远程管理：不说能请电脑做的", head + "）。" + usage + "和网络出口；" + tail, AccountDetail.tip(codex))
        // 第三方 API 账号：有折合金额（4.0.12 以后的 cca 才算）时说它，没有时只说接口的连接检测
        val api = named("API").account
        assertTrue(api.cost != null)
        val cost = "下方是折合金额（点图上的一根柱子，下面那一行说那一项的细节）"
        assertEquals(head + "）。" + cost + "；" + tail, AccountDetail.tip(api.copy(net = null)))
        assertEquals(head + "）。" + cost + "和接口的连接检测；" + tail, AccountDetail.tip(api.copy(net = net)))
        assertEquals(head + "）。" + tail, AccountDetail.tip(api.copy(net = null, cost = null)))
        assertEquals(head + "）。下方是接口的连接检测；" + tail, AccountDetail.tip(api.copy(net = net, cost = null)))
    }

    @Test
    fun accountPageScrollsToCost() {
        // 提示卡片那一项（关掉了也在、是空的）、头、用量、每周用量（Antigravity 每组一节），然后是折合金额
        assertEquals(4, AccountDetail.costIndex(named("工作").account, dropped = false))
        assertEquals(5, AccountDetail.costIndex(named("Gemini").account, dropped = false))
        assertEquals(3, AccountDetail.costIndex(named("API").account, dropped = false))
        // 书房组不再分配的「备用」：那台电脑让这台手机远程管理时头下面多一块（问删除还是保留），折合金额往后挪一项
        val spare = named("备用").account
        assertEquals("书房组", spare.dropped?.name)
        assertEquals(5, AccountDetail.costIndex(spare, dropped = true))
        // 「模型检测」在折合金额、网络出口后面（截图的 account-fp 滚到它）
        assertEquals(6, AccountDetail.fingerprintIndex(named("工作").account, dropped = false, cost = true))
        assertEquals(7, AccountDetail.fingerprintIndex(spare, dropped = true, cost = true))
        assertEquals(5, AccountDetail.fingerprintIndex(named("API").account, dropped = false, cost = true))
        assertEquals(4, AccountDetail.fingerprintIndex(named("API").account, dropped = false, cost = false))
        // 「实际模型」在模型检测、账号风控后面（截图的 account-actual 滚到它；只有 Gemini 的账号有）：两组额度、折合金额、网络出口，再是它前面有的那几节
        val gem = named("Gemini").account.copy(risk = null)
        assertEquals(7, AccountDetail.fingerprintIndex(gem, dropped = false, cost = true))
        assertEquals(8, AccountDetail.actualIndex(gem, dropped = false, cost = true, fingerprint = true))
        assertEquals(7, AccountDetail.actualIndex(gem, dropped = false, cost = true, fingerprint = false))
        val risk = named("工作").account.risk ?: throw AssertionError("「工作」没有账号风控")
        assertEquals("电脑放上来账号风控时多一节", 9, AccountDetail.actualIndex(gem.copy(risk = risk), dropped = false, cost = true, fingerprint = true))
        // 第三方 API 账号有记录时才有折合金额那一节（cca 4.0.12 及以前不算它们的：那台电脑开着折合金额也不放空的一节）；
        // 用过「工作」的两台设备在菜单里（这台电脑在前）
        val api = named("API")
        assertTrue(CostSection.shows(api.account, api.host))
        assertFalse(CostSection.shows(api.account.copy(cost = null), api.host))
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
        // 第一台电脑放了「不在列表里的账号」「无法识别账号」：说前者算进了合计、列在各组最后，后者不算进、单独列在最下面
        assertEquals(listOf(Texts.costRemovedNote(null), Texts.costOrphanNote(null)), CostStats.notes(rows, hostList, orphans, removed, CostScope.All, null))
        // 没有账号：金额是 0，平均算不出来
        assertEquals(listOf(0L, null, 0L), CostTotal.figures(emptyList(), true))
        assertTrue(CostScale.make(rows, orphans, CostScope.All, false, now).machines)
        val what = "按官方 API 价格把每个账号用掉的 token 折算成美元，不是实际花费。"
        assertEquals(what, CostStats.subtitle(emptyList(), now))
        assertTrue(CostStats.subtitle(hostList.mapNotNull { it.second.cost }, now).let { it.startsWith(what + "电脑上") && it.endsWith("统计。") })
    }

    /**
     * 折合金额页的第三方 API 账号（4.0.12 以后的 cca 才有它们的记录，只有那台电脑上的）：有记录的列在同一种工具的官方账号后面、算进合计；没有记录的
     * 不列（以前的 cca 不算它们的，列出来是空的一行）
     */
    @Test
    fun costRowsTakeApiAccountsWithRecords() {
        val claude = Pages.costGroups(Pages.costRows(all), emptyList()).first { it.tool == "claude" }.rows
        assertEquals(listOf("API"), claude.filter { it.account.isAPI }.map { it.account.name })
        assertTrue(claude.last().account.isAPI)
        val api = named("API").account.cost!!
        assertTrue(CostTotal.parts(Pages.costRows(all), emptyList(), CostScope.All).costs.any { it === api })
        val before = all.map { if (it.account.isAPI) it.copy(account = it.account.copy(cost = null)) else it }
        assertTrue(Pages.costRows(before).none { it.account.isAPI })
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
        // 合计里有它（比只算列着的账号多），没有「无法识别账号」（cca 3.9.13 起不算进合计）
        val listed = CostTotal.figures(CostTotal.shown(rows, CostScope.All), false)[2] ?: 0L
        val orphans = Pages.costOrphans(hostList, CostScope.All)
        assertTrue(orphans.sumOf { it.cost.total(false) } > 0)
        val extra = removed.sumOf { it.cost.total(false) }
        assertTrue(extra > 0)
        assertEquals(listed + extra, CostTotal.figures(CostTotal.parts(rows, removed, CostScope.All).costs, false)[2])
        // 别的电脑上没有列着这个账号：照加；列着它、那一行用过的设备里有这一台的，已经在里面了
        assertFalse(Pages.listedElsewhere("claude", shares.first().entry, shares.first().key, all, unknown = false))
        val work = named("工作").account
        assertTrue(Pages.listedElsewhere("claude", work.aid, work.cost!!.devices.first().key, all, unknown = false))
    }

    /**
     * 合计那一块（CostTotal.parts）：列着的账号、「不在列表里的账号」算进合计，「无法识别账号」不算进（cca 3.9.13 起）；分工具列时各工具
     * 那一行（带着它的「不在列表里的账号」）加起来就是合计。看所有设备、只看工作室的 Mac mini、只看 office-imac（没和这台手机配对的）都是
     */
    @Test
    fun costTotalIsItsLinesAddedUp() {
        val hostList = state.hostStatuses()
        val rows = Pages.costRows(all)
        val shares = Pages.removedShares(hostList, all)
        for (scope in listOf(CostScope.All, CostScope.Device(DemoAccounts.STUDIO), CostScope.Device(DemoAccounts.OFFICE))) {
            val p = CostTotal.parts(Pages.costListed(rows, scope), Pages.costRemoved(shares, hostList, scope), scope)
            assertTrue("$scope 有金额", p.costs.isNotEmpty())
            val orphans = Pages.costOrphans(hostList, scope).map { it.cost }
            assertTrue("$scope：「无法识别账号」不算进合计", orphans.none { o -> p.costs.any { it === o } })
            if (p.tools.isEmpty()) continue
            for (days in listOf(false, true)) {
                val total = CostTotal.figures(p.costs, days)
                val lines = p.tools.map { CostTotal.figures(it.second, days) }
                for (i in 0..2) assertEquals("$scope $days $i", total[i] ?: 0L, lines.sumOf { it[i] ?: 0L })
            }
        }
        // 所有设备：三种工具分开列，Claude 那一行带着「不在列表里的账号」
        val removed = Pages.costRemoved(shares, hostList, CostScope.All)
        val p = CostTotal.parts(rows, removed, CostScope.All)
        assertEquals(listOf("claude", "codex", "agy"), p.tools.map { it.first })
        assertEquals(rows.count { it.account.tool == "claude" && it.account.cost != null } + removed.size, p.tools.first().second.size)
        assertEquals(p.costs.size, p.tools.sumOf { it.second.size })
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

    /**
     * 一台电脑经几个 Team 配对（同一台电脑放上来两份，me 一样）：它自己的那几样只认一份（Pages.perMachine：照配对的先后取头一份）——「无法识别
     * 账号」那一行、「不在列表里的账号」的各份、认不出账号的会话、以前的 cca 给的近 30 天认不出账号的金额；认得出账号的会话照旧都列
     */
    @Test
    fun oneMachineCountsOnce() {
        val (one, two) = state.hostStatuses()
        val again = one.first.copy(pid = "c3".repeat(16), name = "工作室的 Mac mini（书房组）") to one.second
        val single = listOf(one, two)
        val twice = listOf(one, again, two)
        val orphans = Pages.costOrphans(twice, CostScope.All)
        assertEquals(Pages.costOrphans(single, CostScope.All).map { it.peer.pid }, orphans.map { it.peer.pid })
        assertTrue("头一份的那台", orphans.none { it.peer.pid == again.first.pid })
        val shares = { hosts: List<Pair<Peer, HostStatus>> -> Pages.removedShares(hosts, all).map { Triple(it.peer.pid, it.key, it.cost.total(false)) } }
        assertEquals(shares(single), shares(twice))
        for (order in CostSessionOrder.entries) {
            fun items(hosts: List<Pair<Peer, HostStatus>>) = Pages.costSessions(hosts, order).groups.flatMap { it.items }
            val unknown = items(single).count { it.session.account == null }
            assertTrue("演示里有认不出账号的会话", unknown > 0)
            assertEquals("$order：认不出账号的只认一份", unknown, items(twice).count { it.session.account == null })
            assertEquals(
                "$order：认得出账号的照旧都列",
                items(single).count { it.session.account != null && it.peer.pid == one.first.pid },
                items(twice).count { it.session.account != null && it.peer.pid == again.first.pid },
            )
        }
        // 以前的 cca（只放了近 30 天认不出账号的金额）：同一台电脑的两份只算一次
        val old = HostCost.fromJson(mapOf("me" to DemoAccounts.STUDIO, "unattributed" to 500))
        val olds = listOf(one, again).map { (p, st) -> p to st.copy(cost = old) }
        assertEquals(listOf(Texts.costUnattributedOld(500)), CostStats.notes(emptyList(), olds, emptyList(), emptyList(), CostScope.All, null))
    }

    /**
     * 请电脑检测模型以后「正在检测」说到什么时候（AppState.fingerprintAsked）：等到比请的时候新的结论、请了 30 分钟、请了 5 分钟以后电脑封的
     * 状态里还没在检测（这次没检测）都不再说；电脑正在检测（fpb）的照旧说
     */
    @Test
    fun fingerprintAskedUntilAnswered() {
        val p = state.peers.first()
        val a = named("备用").account
        val at = now - 60
        val asked = state.copy(fingerprintAsks = mapOf(p.pid + "/" + a.id to at))
        assertEquals(null, state.fingerprintAsked(p, a, now))
        assertEquals(at, asked.fingerprintAsked(p, a, now))
        assertEquals("请了 30 分钟", null, asked.fingerprintAsked(p, a, at + AppModel.FINGERPRINT_ASK_FOR))
        // 演示里请了 20 秒以后换上新的结论（DemoTweaks.apply，fpTakes）：比请的时候新，算等到了
        val tweaks = DemoTweaks().apply { fingerprint[a.id] = at }
        val done = DemoAccounts.status(p.pid, p.name, now, tweaks)?.accounts?.first { it.id == a.id } ?: throw AssertionError("没有「备用」")
        assertEquals(roundAway(at + DemoTweaks.fpTakes), done.fingerprint?.checkedEpoch)
        assertEquals(listOf("ok", "ok"), done.fingerprint?.models?.map { it.verdict })
        assertEquals(null, asked.fingerprintAsked(p, done, now))
        val running = DemoAccounts.status(p.pid, p.name, at + 10, tweaks)?.accounts?.first { it.id == a.id } ?: throw AssertionError("没有「备用」")
        assertTrue("20 秒内是正在检测", running.fingerprintBusy?.here == true && running.fingerprintBusy?.queued == false && running.fingerprint == null)
        // 请了 5 分钟以后电脑封的状态（at）里没在检测：这次没检测；正在检测的照旧
        val l = state.listing(p) ?: throw AssertionError("没有列表")
        val late = asked.copy(listings = asked.listings + (p.pid to l.copy(status = l.status?.copy(at = at + AppModel.FINGERPRINT_START_IN))))
        assertEquals(null, late.fingerprintAsked(p, a, now))
        assertEquals(at, late.fingerprintAsked(p, running, now))
    }

    /**
     * 演示的模型检测和真的 cca 一样一台电脑上一次只检测一个账号：后请的排队（since 是请的时候），前一个检测完隔一会儿（fpPause）才开始，
     * 开始以后 since 是开始的时候
     */
    @Test
    fun demoFingerprintQueue() {
        val p = state.peers.first()
        val spare = named("备用").account
        val work = named("工作").account
        val at = now - 600
        val tweaks = DemoTweaks().apply {
            fingerprint[spare.id] = at
            fingerprint[work.id] = at + 1
        }
        fun busy(t: Double, a: AccountStatus) = DemoAccounts.status(p.pid, p.name, t, tweaks)?.accounts?.first { it.id == a.id } ?: throw AssertionError("没有「" + a.name + "」")
        val first = busy(at + 10, spare).fingerprintBusy
        val queued = busy(at + 10, work).fingerprintBusy
        assertTrue("先请的在检测：" + first, first != null && !first.queued && first.since == roundAway(at))
        assertTrue("后请的排队：" + queued, queued != null && queued.queued && queued.since == roundAway(at + 1))
        val start = at + DemoTweaks.fpTakes + DemoTweaks.fpPause
        val running = busy(start + 1, work).fingerprintBusy
        assertTrue("前一个检测完、隔一会儿才开始：" + running, running != null && !running.queued && running.since == roundAway(start))
        assertEquals(roundAway(start + DemoTweaks.fpTakes), busy(start + DemoTweaks.fpTakes, work).fingerprint?.checkedEpoch)
    }

    /**
     * 改了模型检测的阈值，演示里已有的结果也照新的说（和真的 cca 一样）：比例到了阈值的正常（像要的模型），不到的疑似降智（不编像什么）；
     * 比出来的都带着比例、阈值
     */
    @Test
    fun demoThresholdRejudges() {
        val p = state.peers.first()
        fun work(threshold: Int?): AccountFingerprint {
            val tweaks = DemoTweaks().apply { threshold?.let { fpThreshold[p.pid + "|claude"] = it } }
            return DemoAccounts.status(p.pid, p.name, now, tweaks)?.accounts?.first { it.name == "工作" }?.fingerprint ?: throw AssertionError("「工作」没检测过")
        }
        val base = work(null)
        assertEquals(listOf("ok", "downgraded"), base.models.map { it.verdict })
        assertEquals(listOf(98, 12), base.models.map { it.sharePercent })
        assertEquals(listOf(60, 60), base.models.map { it.threshold })
        val low = work(10)
        assertEquals(listOf("ok", "ok"), low.models.map { it.verdict })
        assertEquals("Opus", low.models[1].like)
        assertEquals(listOf(10, 10), low.models.map { it.threshold })
        val high = work(99)
        assertEquals(listOf("downgraded", "downgraded"), high.models.map { it.verdict })
        assertNull(high.models[0].like)
    }

    /** 演示的模型检测：「工作」Opus 疑似降智（红的），「账号 2」Fable 只供参考、Opus 额度用完了，「个人」2 小时内不能再检测，「备用」还没检测过 */
    @Test
    fun demoFingerprints() {
        val work = named("工作").account.fingerprint ?: throw AssertionError("「工作」没检测过")
        assertTrue(work.alarming && work.auto)
        assertEquals("工作室的 Mac mini", work.by)
        assertEquals(listOf("ok", "downgraded"), work.models.map { it.shownVerdict })
        val second = named("账号 2").account.fingerprint ?: throw AssertionError("「账号 2」没检测过")
        assertFalse(second.alarming)
        assertEquals(listOf(true, false), second.models.map { it.tentative })
        assertEquals(listOf("ok", "limit"), second.models.map { it.shownVerdict })
        assertFalse("在只看的电脑上：不能请", named("账号 2").account.fingerprintCan)
        val personal = named("个人").account.fingerprint ?: throw AssertionError("「个人」没检测过")
        assertTrue((personal.nextEpoch ?: 0.0) > now)
        assertTrue(named("备用").account.let { it.fingerprint == null && it.fingerprintCan })
    }

    /**
     * 总览里的模型检测（卡片上用量下面、紧凑的一行里状态下面：AccountMood.checked，和 iPhone、Mac App 一个口径）：比出了结论的系列各一句，
     * 没比出来的不放，登录有问题时不放；读屏念的整句最后是它们；两句提示卡片说这一行
     */
    @Test
    fun overviewShowsTheLastModelCheck() {
        val work = named("工作").account
        val m = AccountMood(work, now)
        assertEquals(listOf("Fable 正常 98%", "Opus 疑似降智 12%"), m.checked.map { Texts.fingerprintGlance(it) })
        assertEquals("模型检测：Fable 正常 98% · Opus 疑似降智 12%", Texts.fingerprintGlance(m.checked))
        assertTrue(deskLabel(work, m, now), deskLabel(work, m, now).endsWith("，模型检测：Fable 正常 98% · Opus 疑似降智 12%"))
        // 额度用完了的账号照放（「个人」两个系列都正常）
        val personal = named("个人").account
        assertTrue(AccountMood(personal, now).trouble is AccountTrouble.UsedUp)
        assertEquals("模型检测：Astra 正常 95% · Sol 正常 91%", Texts.fingerprintGlance(AccountMood(personal, now).checked))
        // 没检测过的：没有这一行，读屏也不念
        val spare = named("备用").account
        assertTrue(AccountMood(spare, now).checked.isEmpty())
        assertNull(Texts.fingerprintGlance(emptyList()))
        assertFalse(deskLabel(spare, AccountMood(spare, now), now).contains("模型检测"))
        // 登录失效的（「账号 2」）：只说登录的事，以前的结论不放；登录好了以后放比出来的那个（额度用完了的那个系列不放）
        val second = named("账号 2").account
        assertEquals(AccountTrouble.Expired, AccountMood(second, now).trouble)
        assertTrue(AccountMood(second, now).checked.isEmpty())
        assertFalse(deskLabel(second, AccountMood(second, now), now).contains("模型检测"))
        val fixed = second.copy(usage = second.usage?.copy(errorCode = null))
        assertEquals(listOf("Fable 正常 72%"), AccountMood(fixed, now).checked.map { Texts.fingerprintGlance(it) })
        // 没登录、登错号也不放
        assertTrue(AccountMood(work.copy(login = "logged_out"), now).checked.isEmpty())
        assertTrue(AccountMood(work.copy(login = "email_mismatch"), now).checked.isEmpty())

        // 没比出来的结论（连更新的 cca 加的、这里不认识的）一个都不放；和要的不一样的放；旧的结论没有比例：只有结论
        fun only(verdict: String, share: Double? = null): AccountStatus =
            work.copy(fingerprint = AccountFingerprint(listOf(AccountFingerprint.Model("opus", "Opus", verdict, 3, 3, share = share))))
        for (v in listOf("unavailable", "limit", "login", "unscorable", "not_model", "failed", "zz_future")) {
            assertTrue(v, AccountMood(only(v), now).checked.isEmpty())
        }
        assertEquals(listOf("Opus 和要的不一样 31%"), AccountMood(only("mismatch", 0.31), now).checked.map { Texts.fingerprintGlance(it) })
        assertEquals(listOf("Opus 疑似降智"), AccountMood(only("other_vendor"), now).checked.map { Texts.fingerprintGlance(it) })
        // 提示卡片说这一行（和 iPhone 的同一句）
        assertTrue(Overview.cardsTip.contains("用量下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。"))
        assertTrue(Overview.compactTip.contains("状态下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。"))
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
        // 展开了的按编号记，换了排法不串：能续接的两种排法里是同一个编号，没有会话编号的（那台电脑没让这台手机续接）两种不一样
        val rows = { c: Pages.CostSessions, again: Boolean -> c.groups.flatMap { it.items }.filter { (it.session.resume != null) == again } }
        val timeIds = rows(byTime, false).map { it.id }.toSet()
        assertTrue(timeIds.isNotEmpty() && rows(byUSD, false).none { it.id in timeIds })
        val again = rows(byTime, true).associate { it.id to it.session.topic }
        assertEquals(again, rows(byUSD, true).associate { it.id to it.session.topic })
        assertTrue(again.size > 2)
        // 以前的 cca：只放了按时间的那一份
        val oldCost = HostCost.fromJson(mapOf("prices_date" to "2026-11-01", "sessions" to listOf(listOf("claude", null, "~/srv", now - 600, now - 60, 1.5, 3))))
        val old = hosts.map { (p, st) -> p to st.copy(cost = oldCost) }
        assertFalse(Pages.costSessionsOfferUSD(old))
        assertEquals(hosts.map { it.first }, Pages.costSessions(old, CostSessionOrder.Usd).partial)
    }

    /**
     * 一行是哪个会话照会话的编号认：列表刷新了、前面多了一个，展开着的、开着的续接菜单还是原来那个会话的（不然会续接到别的会话上）；没有编号的（只能看）
     * 照第几个。同一个编号给了两次的留头一个（Android 的列表遇到重复的键会崩）
     */
    @Test
    fun rowsFollowTheirSession() {
        val (p, st) = state.hostStatuses().first()
        fun row(topic: String, last: Double, tag: String?): List<Any?> =
            listOf("claude", null, "~/srv", now - 900, last, 150, 3, listOf(1, 2, 3, 4), 0, 0, 0, emptyList<Any>(), topic, null, tag?.let { listOf(it) })
        fun ids(vararg rows: List<Any?>): Map<String?, String> {
            val cost = HostCost.fromJson(mapOf("sessions" to rows.toList()))
            return Pages.costSessions(listOf(p to st.copy(cost = cost))).groups.flatMap { it.items }.associate { it.session.topic to it.id }
        }
        val a = "a1".repeat(8)
        val b = "b2".repeat(8)
        val before = ids(row("甲", now - 60, a), row("乙", now - 120, null))
        val after = ids(row("新的", now - 10, b), row("甲", now - 60, a), row("乙", now - 120, null))
        assertEquals(before["甲"], after["甲"])
        assertEquals(3, after.values.toSet().size)
        assertTrue(before.values.first() !in listOf(after["新的"], after["乙"]))
        assertEquals("重复的只留头一个", setOf("甲"), ids(row("甲", now - 60, a), row("乙", now - 120, a)).keys)

        val seen = st.reviews.filter { it.resume != null }
        assertTrue(seen.size > 2)
        fun maps(list: List<HostReview>) = Pages.reviews(listOf(p to st.copy(reviews = list))).items.associate { it.review.topic to it.id }
        val moved = seen.reversed().mapIndexed { i, r -> r.copy(index = i.toLong()) }
        assertEquals(maps(seen), maps(moved))
        assertEquals(seen.size, maps(seen + seen.map { it.copy(topic = "又一次") }).size)
        assertEquals(seen.size, maps(seen.map { it.copy(resume = null) }).values.toSet().size)
    }

    @Test
    fun costSessionDetails() {
        val found = Pages.costSessions(state.hostStatuses())
        val first = found.groups.first().items.first()
        val lines = CostSessions.detailLines(first.session, now)
        assertEquals("时间", lines.first().first)
        assertTrue(lines.map { it.first }.all { it in listOf("时间", "请求", "token", "模型", "评审", "评审的会话") })
        assertTrue(lines.contains("评审" to "评了 6 次，2 次有问题；最后一次没问题"))
        // 评审自己的对话：写评的是哪个会话
        val own = found.groups.first { it.tool == "codex" }.items.first { it.session.reviewOf != null }
        assertTrue(CostSessions.detailLines(own.session, now).contains("评审的会话" to "给订单接口加幂等键"))
    }

    /** 会话那一行的标题是内容简介，账号挪到小字里；没有标题的写「（没有标题）」，评审自己的对话写评的是哪个；以前的 cca 不给简介：照旧写账号 */
    @Test
    fun sessionTitles() {
        val hosts = state.hostStatuses()
        val items = Pages.costSessions(hosts).groups.flatMap { it.items }.filter { it.peer.pid == hosts.first().first.pid }
        assertEquals(
            listOf("给订单接口加幂等键", "把安装说明改成三步，配上截图", "（没有标题）", "把用户表拆成两张，迁移数据", "评审：给订单接口加幂等键", "整理上周的会议记录"),
            items.map { Texts.costSessionTitle(it) },
        )
        val j = Char(0x2060)
        assertEquals("工作室的 Mac mini · 工作 · ~/" + j + "srv/" + j + "api", Texts.costSessionLine(items[0], machines = true))
        assertEquals("无法识别账号", Texts.costSessionLine(items[2], machines = false))
        val spoken = Texts.costSessionSummary(items[0], now, machines = true)
        assertTrue(spoken, spoken.startsWith("Claude Code，工作室的 Mac mini，工作，~/srv/api，$12.43，最后使用 ") && spoken.endsWith("，评审 6 次"))
        val oldCost = HostCost.fromJson(mapOf("sessions" to listOf(listOf("claude", null, "~/srv", now - 600, now - 60, 1.5, 3))))
        val old = Pages.costSessions(listOf(hosts.first().first to hosts.first().second.copy(cost = oldCost))).groups.single().items.single()
        assertEquals("无法识别账号" to "~/" + j + "srv", Texts.costSessionTitle(old) to Texts.costSessionLine(old, machines = false))
    }

    /** 评审导图：最后评审的在前；请过谁、结果怎样照宿主给的说，已经不在列表里的写那时的名字；顶上是各台电脑现在请谁 */
    @Test
    fun reviewMapOfTheDemo() {
        val hosts = state.hostStatuses()
        assertTrue(Pages.reviewsOffered(hosts) && Pages.reviewsInUse(hosts))
        val found = Pages.reviews(hosts)
        assertTrue(found.leftOut.isEmpty())
        // 最前面是那个 Codex 的会话（请的是 Claude 的「工作」），后面三个是 Claude Code 的
        assertEquals(
            listOf("账单导出改成按月分文件", "给订单接口加幂等键", "把安装说明改成三步，配上截图", "把用户表拆成两张，迁移数据"),
            found.items.map { it.review.topic },
        )
        assertEquals(listOf("codex", "claude", "claude", "claude"), found.items.map { it.review.tool })
        val j = Char(0x2060)
        assertEquals("Codex · 个人 · ~/" + j + "srv/" + j + "billing", ReviewMap.sessionLine(found.items[0], null))
        assertEquals("Claude Code · 工作 · ~/" + j + "srv/" + j + "api", ReviewMap.sessionLine(found.items[1], null))
        assertEquals("工作", Texts.reviewTalkName(found.items[0].review.by.single(), found.items[0].host.accounts))
        assertEquals("Claude · opus · high", Texts.reviewTalkLine(found.items[0].review.by.single()))
        // 中间换过账号的：先请的 Antigravity 账号已经不在列表里了，最近在用的是后来的「个人」
        val x = found.items[2]
        assertEquals(listOf("旧的 Gemini", "个人"), x.review.by.map { Texts.reviewTalkName(it, x.host.accounts) })
        assertEquals(1, ReviewMap.latest(x.review))
        assertEquals(listOf("Gemini · gemini-4-carbon · high", "ChatGPT · gpt-6.3-astra · xhigh · Fast"), x.review.by.map { Texts.reviewTalkLine(it) })
        assertEquals(listOf("评了 2 次，1 次有问题", "评了 3 次"), x.review.by.map { Texts.reviewCount(it.count, it.found) })
        assertEquals(listOf("没问题", "有问题（1 条）"), x.review.by[0].rounds.map { Texts.reviewOutcome(it) })
        assertEquals("没有确凿的问题，2 条待核实", Texts.reviewOutcome(x.review.by[1].rounds.last()))
        assertEquals("有问题（2 条，另有 1 条待核实）", Texts.reviewOutcome(found.items[1].review.by[0].rounds[1]))
        // 顶上那几句：三种工具的会话一种一句（旧版的 cca 只有 Claude Code 的会话那一句）
        fun now(list: List<Pair<Peer, HostStatus>>) = Pages.reviewerHosts(list).map { (p, st) -> p.name to ReviewMap.reviewerLines(st) }
        assertEquals(
            listOf(
                "工作室的 Mac mini" to listOf(
                    "Claude Code 的会话请 ChatGPT · 个人 评审，用 gpt-6.3-astra · xhigh · Fast。", "Codex 的会话请 Claude · 工作 评审，用 opus · xhigh。",
                    "Antigravity 的会话不评审。", "只评启动时打开了并行评审的会话。",
                ),
            ),
            now(hosts),
        )
        val (one, two) = hosts
        assertEquals(listOf("现在请 ChatGPT · 个人 评审，用 gpt-6.3-astra · xhigh · Fast。"), now(listOf(one.first to one.second.copy(reviewers = emptyList()))).single().second)
        // 同一台电脑经几个 Team 配对：请谁只列一次，留看得到的评审账号最多的那一份；不知道是哪个账号的会话只列一次
        val hide = { b: HostToolReviewer -> HostToolReviewer.of(b.tool, (b.reviewer as? HostReviewer.Account)?.let { HostReviewer.Hidden(it.tool) } ?: b.reviewer) }
        val blind = one.first.copy(pid = "c3".repeat(16), name = "工作室的 Mac mini（书房组）") to
            one.second.copy(reviewer = HostReviewer.Hidden("codex"), reviewerKnobs = null, reviewers = one.second.reviewers.map(hide))
        assertEquals(listOf("工作室的 Mac mini"), now(listOf(blind, one, two)).map { it.first })
        assertEquals(
            listOf("Claude Code 的会话请的是 ChatGPT 的账号，这台手机看不到是哪个。", "Codex 的会话请的是 Claude 的账号，这台手机看不到是哪个。", "Antigravity 的会话不评审。"),
            now(listOf(blind.first to blind.second.copy(reviewPerSession = false))).single().second,
        )
        val nameless = { h: Pair<Peer, HostStatus> -> h.first to h.second.copy(reviews = h.second.reviews.map { it.copy(account = null, name = "旧账号") }) }
        assertEquals(4, Pages.reviews(listOf(nameless(one), nameless(blind))).items.size)
        // 关着、也没有评审过的（旧版的 cca、三种工具的会话都关着）：「会话与评审」的入口照折合金额有没有；电脑上的 cca 没有并行评审的，不给切换
        val allOff = HostReviewer.reviewed.map { HostToolReviewer.of(it, HostReviewer.Off) }
        for (blocks in listOf(emptyList(), allOff)) {
            val off = listOf(one.first to one.second.copy(reviewer = HostReviewer.Off, reviewerKnobs = null, reviewers = blocks, reviews = emptyList()))
            assertTrue(Pages.reviewsOffered(off) && !Pages.reviewsInUse(off))
            // 更旧的 cca（只有 Claude Code 的会话那一份）选了就开着，照旧说；新版的说选好以后怎么开
            assertEquals(
                listOf(if (blocks.isEmpty()) "并行评审关着：新启动的会话不会评审。" else "还没选由谁评审：选好以后，启动会话时可以打开并行评审。"),
                now(off).single().second,
            )
            val old = off.map { (p, st) -> p to st.copy(reviewPerSession = false) }
            assertEquals(listOf("并行评审关着：新启动的会话不会评审。"), now(old).single().second)
        }
        // 只有 Codex 的会话请了评审也算开着
        val codexOnly = allOff.map { b -> if (b.tool == "codex") one.second.reviewers.first { it.tool == "codex" } else b }
        assertTrue(Pages.reviewsInUse(listOf(one.first to one.second.copy(reviewer = HostReviewer.Off, reviewers = codexOnly, reviews = emptyList()))))
        assertFalse(Pages.reviewsOffered(listOf(two)))
        assertTrue(Texts.reviewMapEmpty(on = false, perSession = false).contains("给一种工具的会话选了评审账号"))
        assertTrue(Texts.reviewMapEmpty(on = false, perSession = true).contains("启动会话时打开并行评审"))
        assertTrue(Texts.reviewMapEmpty(on = true, perSession = true).contains("启动时打开了并行评审的会话"))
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
        // 浏览器服务是哪一档：照管理员的那台的
        val plan = found.teams[0].plan ?: throw AssertionError("没有档位")
        assertEquals(listOf("Pro", "standard"), listOf(plan.label, plan.tier))
        val line = Texts.teamBrowser(plan, now)
        assertTrue(line, line.startsWith("浏览器服务：2/20 个账号用独立浏览器，") && line.endsWith("到期"))
        assertEquals(line + "，之后接着用 Max", Texts.teamBrowser(plan.copy(laterLabel = "Max"), now))
        assertEquals("浏览器服务：Pro 套餐", Texts.browserPlanName(plan.label))
        // 身份牌：哪一档（到期了的按免费版）、电脑在里面是什么（Mac 的 TeamTests 查同样的三句）
        assertEquals(listOf("standard", "entry"), listOf(plan.liveTier, plan.copy(expired = true).liveTier))
        assertEquals(
            listOf("你创建的", "你是管理员", "你是成员"),
            listOf(Texts.teamStanding(owner = true, admin = true), Texts.teamStanding(owner = false, admin = true), Texts.teamStanding(owner = false, admin = false)),
        )
        assertEquals("浏览器服务：1/3 个账号用独立浏览器", Texts.teamBrowser(HostBrowserPlan("free", "Free", "entry", 1, 3, 1825578000.0, false), now))
        val over = Texts.teamBrowser(plan.copy(label = "Max", expired = true), now)
        assertTrue(over, over.startsWith("浏览器服务的 Max 套餐 ") && over.endsWith("到期了：启用过的照常能用，再启用账号按免费版算，云端存不了新的备份"))
        // 还没查到的电脑另列
        val asking = SharingGroups.of(state.peers) { null }
        assertTrue(asking.teams.isEmpty())
        assertEquals(listOf("正在查询…", "正在查询…"), asking.others.map { it.second })
    }

    @Test
    fun teamTagsShowTheTier() {
        val (studio, air) = state.peers
        fun with(p: Peer, plan: Map<String, Any>?): AppState {
            val l = state.listings.getValue(p.pid)
            val team = HostTeam.fromJson(mapOf("name" to "示例 Team", "role" to "admin", "state" to "ok", "plan" to plan))
            return state.copy(listings = state.listings + (p.pid to l.copy(status = l.status?.copy(team = team))))
        }
        // 账号、配对里只有 Team 的名字：照放上来这个 Team 的那几台电脑说的画
        assertEquals(listOf("standard", "standard", null, null), listOf(state.teamTier("示例 Team"), state.teamTier("示例 Team", air), state.teamTier("别的 Team"), state.teamTier(null)))
        val plan = mapOf("id" to "ultra", "label" to "Ultra", "tier" to "premium", "used" to 2, "max" to 200)
        // 几台电脑说的不一样：有是哪台的照它说的，没有的分不清、不画；一台还没激活过时照另一台的
        val two = with(studio, plan)
        assertEquals(listOf("premium", "standard", null), listOf(two.teamTier("示例 Team", studio), two.teamTier("示例 Team", air), two.teamTier("示例 Team")))
        assertEquals(listOf("standard", "standard"), listOf(with(studio, null).teamTier("示例 Team"), with(studio, null).teamTier("示例 Team", studio)))
    }

    @Test
    fun teamEntriesSayWhichWay() {
        val base: Map<String, Any?> = mapOf("name" to "示例 Team", "role" to "member", "state" to "ok")
        fun team(vararg more: Pair<String, Any?>) = HostTeam.fromJson(base + more)!!
        // 那台电脑没给 entries（用不了入口的 Team、旧版的 cca）、还没有入口：不说
        assertNull(Texts.teamEntries(team()))
        assertNull(Texts.teamEntries(team("entries" to emptyList<String>())))
        assertEquals("入口 1 个 · 这台电脑现在经 a.example.com:1 连接服务器", Texts.teamEntries(team("entries" to listOf("a.example.com:1"), "via" to "a.example.com:1")))
        assertEquals("入口 2 个 · 这台电脑现在直接连接服务器", Texts.teamEntries(team("entries" to listOf("a.example.com:1", "b.example.com:2"))))
        // 没同步成：不知道走哪条路，只说有几个；via 不在入口里的不算
        assertEquals("入口 2 个", Texts.teamEntries(team("state" to "error", "entries" to listOf("a.example.com:1", "b.example.com:2"), "via" to "c.example.com:3")))
        // 演示的两台电脑：一台直接连着服务器，一台经入口
        val lines = state.peers.map { p -> state.listings.getValue(p.pid).status?.team?.let { Texts.teamEntries(it) } }
        assertEquals(listOf("入口 1 个 · 这台电脑现在直接连接服务器", "入口 1 个 · 这台电脑现在经 entry.example.com:18445 连接服务器"), lines)
        // 设置里配对的电脑下面：这台手机经入口连着时才说（请求走的那个先说）
        assertNull(Texts.peerEntry(null))
        assertNull(Texts.peerEntry(ServerPaths(entries = listOf("a.example.com:1"))))
        assertEquals("这台手机现在经入口 a.example.com:1 连接服务器", Texts.peerEntry(ServerPaths(listOf("a.example.com:1", "b.example.com:2"), api = "a.example.com:1", relay = "b.example.com:2")))
        assertEquals("这台手机现在经入口 b.example.com:2 连接服务器", Texts.peerEntry(ServerPaths(listOf("b.example.com:2"), relay = "b.example.com:2")))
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

    /**
     * 几台电脑上的同一个账号（账号摘要一样）总览只列一次（Pages.overview）：留那台电脑最近更新过的、在那台电脑上用着的、登录着的、有用量的、
     * 能请那台电脑检测模型的，都一样时留配对在前的电脑的
     */
    @Test
    fun overviewListsEachAccountOnce() {
        val (studio, air) = state.peers
        val studioHost = state.listing(studio)?.status ?: throw AssertionError("工作室的 Mac mini 没放上来")
        val airHost = state.listing(air)?.status ?: throw AssertionError("MacBook Air 没放上来")
        val work = named("工作")
        // MacBook Air 也放上来了「工作」（同一个 Team 里的电脑：账号摘要一样），没在那台电脑上用
        val copy = HostedAccount(air, airHost, work.account.copy(busy = false))
        fun kept(rows: List<HostedAccount>): HostedAccount {
            val one = Pages.overview(rows, now)
            assertEquals(all.size, one.size)
            return one.single { it.account.name == "工作" }
        }
        fun withWork(w: HostedAccount) = all.map { if (it === work) w else it }
        // 在工作室的 Mac mini 上用着：留它的，在原来的位置，记着几台电脑上都有
        val first = kept(all + copy)
        assertEquals(studio.pid, first.peer.pid)
        assertTrue(first.shared)
        assertEquals(all.map { it.account.name }, Pages.overview(all + copy, now).map { it.account.name })
        // 两份一样（都没在用）：留配对在前的那台电脑的，不照谁放上来得晚（卡片不随各台电脑上传换来换去）
        val idle = work.copy(account = work.account.copy(busy = false))
        assertEquals(studio.pid, kept(withWork(idle) + copy.copy(host = airHost.copy(age = airHost.age - 60))).peer.pid)
        // 在 MacBook Air 上用着：留它的
        assertEquals(air.pid, kept(withWork(idle) + copy.copy(account = copy.account.copy(busy = true))).peer.pid)
        // 工作室的 Mac mini 三个小时没放上来了（多半关机了）：那一份写着在用也留 MacBook Air 的
        assertEquals(air.pid, kept(withWork(work.copy(host = studioHost.copy(age = studioHost.age + 3 * 3600))) + copy).peer.pid)
        // MacBook Air 上没登录：留登录着的那份
        assertEquals(studio.pid, kept(withWork(idle) + copy.copy(account = copy.account.copy(login = "logged_out"))).peer.pid)
        // 别的都一样，工作室的 Mac mini 那份不能请它检测模型（Team 给的账号只在管理员设备上检测，它是成员）：留能检测的那份
        val member = idle.copy(account = idle.account.copy(fingerprintCan = false, fingerprintWhy = "admin"))
        assertEquals(air.pid, kept(withWork(member) + copy).peer.pid)
        // 没有账号摘要的认不出是同一个：照列（「Gemini」没给摘要）
        val gemini = named("Gemini")
        assertEquals(2, Pages.overview(all + HostedAccount(studio, studioHost, gemini.account), now).count { it.account.name == "Gemini" })
        // 别的电脑下面那一句
        assertEquals("另有 1 个账号已在其他电脑下显示（几台电脑上的同一个账号只显示一次）", Texts.accountsElsewhere(1, false))
        assertEquals("这台电脑上的 2 个账号已在其他电脑下显示（几台电脑上的同一个账号只显示一次）", Texts.accountsElsewhere(2, true))
    }

    /** 工位显示器里滚动的代码每一帧都往上走（每秒 12 点），开机多久都一样：乘 12 以后按 Float 算，几个月没重启的手机上就一顿一顿的 */
    @Test
    fun codeOnTheScreenMovesEveryFrame() {
        val t = 8.18e8
        val (s0, o0) = DeskPainter.codeScroll(t)
        for (dt in listOf(0.1, 0.25, 1.0)) {
            val (s, o) = DeskPainter.codeScroll(t + dt)
            assertEquals("过了 ${dt} 秒", dt * 12, (s - s0) * 7 + (o - o0).toDouble(), 1e-3)
            assertTrue(o in 0f..7f)
        }
    }
}
