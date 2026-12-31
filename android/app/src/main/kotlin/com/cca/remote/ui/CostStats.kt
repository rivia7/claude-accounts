// 「折合金额」（iPhone 的 CostStatsView，照 Mac App 的 CostStatsPage）：按官方 API 的价格，把各台电脑上每个账号用掉的 token 折成美元放在一起比。
// 不是实际花费：订阅不按这个收费。和用量统计分开两页：钱没有额度、没有“填满”，图不一样（不画底槽，按纵轴的刻度比高低）。标题下面的右边是看哪台
// 设备（所有设备，或者其中一台：和账号页的「折合金额」共用一个设置）和按周 / 按日。顶上是所有账号加起来的（按周：本周、平均每周、近 12 周合计；
// 按日：今天、平均每天、近 30 天合计和最近 30 天每天一根柱子；缓存命中率、按模型的；有两种以上工具时分开列），下面每个账号一行（几台电脑上
// 都有的只列一次；看一台设备时只列它用过的）：名字、平均、合计，最近 12 周每周一根（或者最近 30 天每天一根）的小柱子（所有行同一个时间范围、
// 同一个纵轴）和本周（今天）；看所有设备、用过它的设备有两台以上时下面缩进列出各台设备。各组最后是各台电脑上不在列表里、cca 管过的账号的
// 用量（「不在列表里的账号」，算进合计），最下面是各台电脑认不出是哪个账号的用量（「无法识别账号」，不算进合计；一台电脑经几个 Team 配对时
// 这两样只认一份：Pages.perMachine）。点一行打开账号页的「折合金额」。
// 数字都是电脑上的 cca 给的（各台设备之间经 Team 的服务器同步过），这里只把几个账号的加起来、排版。「刷新」请每台让这台手机远程管理的电脑
// 立即统计；顶上的提示卡片在 A11
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.CostDevice
import com.cca.remote.kit.HostCost
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.CostOrphan
import com.cca.remote.model.CostRemoved
import com.cca.remote.model.CostScope
import com.cca.remote.model.HostedAccount
import com.cca.remote.model.HostedGroup
import com.cca.remote.model.PageRoute
import com.cca.remote.model.Pages
import com.cca.remote.model.Tip
import com.cca.remote.model.costScopeShown
import com.cca.remote.model.hostStatuses
import com.cca.remote.model.hostedAccounts

@Composable
fun CostStats(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val days = state.costDays
    val all = state.hostedAccounts()
    val rows = Pages.costRows(all)
    val hostList = state.hostStatuses()
    val hosts = hostList.mapNotNull { it.second.cost }
    val shares = Pages.removedShares(hostList, all)
    val devices = Pages.costDevices(rows, hostList, shares)
    val scope = state.costScopeShown(devices)
    val device = scope.key?.let { k -> devices.firstOrNull { it.key == k }?.name }
    val listed = Pages.costListed(rows, scope)
    val orphans = Pages.costOrphans(hostList, scope)
    val removed = Pages.costRemoved(shares, hostList, scope)
    val guide by model.guide.state.collectAsState()
    TabPage(model, state, AppTab.Cost.title, openSettings, mark = { CostMark(22.dp) }) {
        pageItem("subtitle", top = 8.dp) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(CostStats.subtitle(hosts, now), style = Type.callout, color = palette.secondary)
                if (rows.isNotEmpty()) {
                    val refresh: @Composable () -> Unit = {
                        // 让这台手机远程管理的电脑：请它们立即统计（Mac App 的「刷新」：并与各账号的其他设备同步）
                        val managed = state.peers.filter { state.manageable(it) && state.status(it)?.cost != null }
                        if (managed.isNotEmpty()) {
                            val ready = managed.filter { state.manageBlocked(it) == null }
                            ManageAction(
                                "刷新", "刷新中…", Glyph.Refresh,
                                busy = managed.any { state.managingOp(it) == ManageOp.Cost },
                                blocked = if (ready.isEmpty()) managed.firstNotNullOfOrNull { state.manageBlocked(it) } else null,
                                hint = "请电脑立即统计，并与各账号的其他设备同步",
                            ) { for (p in ready) model.manage(ManageOp.Cost, p) }
                        }
                    }
                    val device: @Composable () -> Unit = {
                        if (devices.size >= 2) CostScopePicker(devices.map { it.option }, scope, onPick = { model.setCostScope(it) })
                    }
                    val span: @Composable () -> Unit = { CostGranularityPicker(days) { model.setCostDays(it) } }
                    // 一行放不下（系统的字号大、设备的名字长、手机窄）时「刷新」自己占一行，还放不下时一样一行：不把它们挤成省略号
                    FirstThatFits(
                        Modifier.fillMaxWidth(),
                        {
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                refresh()
                                Spacer(Modifier.weight(1f))
                                device()
                                span()
                            }
                        },
                        {
                            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                refresh()
                                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                    device()
                                    span()
                                }
                            }
                        },
                        {
                            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                refresh()
                                device()
                                span()
                            }
                        },
                    )
                }
            }
        }
        tipItem(model, guide, Tip.CostStats, CostStats.tip, top = 22.dp)
        if (state.fetchedAt == null && all.isEmpty()) {
            pageItem("querying", top = 22.dp) { Querying() }
        } else if (rows.isEmpty()) {
            pageItem("empty", top = 22.dp) {
                Text(
                    if (hosts.isEmpty()) "电脑上的 cca 还没有上传折合金额：更新到最新版、统计一次后就会显示（电脑上关闭了折合金额时不显示）。"
                    else "还没有 Claude、ChatGPT、Gemini 账号。",
                    style = Type.body,
                    color = palette.secondary,
                )
            }
            // 折合金额关着、没有能统计的账号时：并行评审开着、有评审过的会话的，照样去得了「会话与评审」（那一页就是评审导图）
            if (Pages.reviewsInUse(hostList)) pageItem("sessions-entry", top = 22.dp) { CostSessionsEntry(model) }
        } else {
            pageItem("sessions-entry", top = 22.dp) { CostSessionsEntry(model) }
            pageItem("total", top = 22.dp) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    CostTotalTile(listed, removed, scope, device, days, now, hostList.firstNotNullOfOrNull { it.second.costReview?.model })
                    if (hosts.any { it.scanning }) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Spinner(14.dp)
                            Text("电脑正在统计：首次需要读取全部会话记录，可能需要一些时间。", style = Type.caption, color = palette.secondary)
                        }
                    }
                    CostStatsNotes(rows, hostList, orphans, removed, scope, device)
                    Text(
                        Texts.costFootnote(Pages.groups(rows).map { it.tool }, hosts.map { it.pricesDate }.maxOrNull()),
                        style = Type.caption,
                        color = palette.secondary,
                    )
                }
            }
            val scale = CostScale.make(listed, orphans, scope, days, now, removed)
            val noAccounts = listed.isEmpty() && removed.isEmpty() && device != null
            if (noAccounts && device != null) {
                pageItem("no-accounts", top = 22.dp) { Text(Texts.costNoAccounts(device), style = Type.body, color = palette.secondary) }
            }
            if (listed.isNotEmpty() || orphans.isNotEmpty() || removed.isNotEmpty()) {
                pageItem("header", top = if (noAccounts) 8.dp else 22.dp) { StatsRoom { CostHeader(scale.tall(it), now) } }
                for (g in Pages.costGroups(listed, removed)) {
                    pageItem("group " + g.tool, top = 8.dp) { StatsRoom { tall -> CostGroup(model, g, removed.filter { it.tool == g.tool }, scale.tall(tall), now) } }
                }
                if (orphans.isNotEmpty()) pageItem("orphans", top = 8.dp) { StatsRoom { CostOrphanGroup(orphans, scale.tall(it), now) } }
            }
            pageItem("uploaded", top = 22.dp) { UploadedLine(state, now) }
        }
    }
}

object CostStats {
    /** 顶上的提示卡片（照 iPhone 的同一句） */
    const val tip = "按 Anthropic、OpenAI、Google 官方 API 的价格，把每个账号用掉的 token 折算成美元，方便比较哪个账号用得多；" +
        "订阅并不按此收费。右边可以选择设备（所有设备或其中一台），以及按周或按天查看。每个账号一行，一根竖条代表一周（或一天），" +
        "颜色较浅的表示那一项开始时还没有记录；查看所有设备时，用过多台设备的账号会分设备列出。不在列表里的账号（删掉的、" +
        "Team 不再分配而移出的，别的设备上的第三方 API 账号）的用量也计入合计，列在各组最后；无法识别账号的用量单独列在最下面，不计入合计；" +
        "不经 cca 登录的账号不计入。" +
        "点击一行查看这个账号的柱状图。" +
        "每个会话在做什么、各折合多少在下面的「会话与评审」里。"

    /** 一行里的合计：「12 周合计 $9,642」「30 天合计 $3,120」 */
    fun rowTotal(cost: AccountCost, days: Boolean): String = (if (days) "30 天合计 " else "12 周合计 ") + Texts.money(cost.total(days))

    /** 标题下面那一句：数字是什么、多久以前统计的（几台电脑时说最近的那一次；Mac App 的 costFreshness：都还没统计过时照实说） */
    fun subtitle(hosts: List<HostCost>, now: Double): String {
        val what = "按官方 API 价格把每个账号用掉的 token 折算成美元，不是实际花费。"
        if (hosts.any { it.scanning }) return what + "电脑正在统计…"
        val at = hosts.mapNotNull { it.updatedEpoch }.maxOrNull() ?: return what + (if (hosts.isEmpty()) "" else "电脑上还没有统计过。")
        return what + "电脑上" + Texts.agoPhrase(now - at) + "统计。"
    }

    /**
     * 合计下面的几句（Mac App 的 costUnattributed、「不在列表里的账号」那一行的提示、账号太多没放的）：有「不在列表里的账号」的说那是什么、
     * 也算进了合计（Mac 上鼠标指着那一行时说），放了「无法识别账号」那一组的说不算进合计、单独列在最下面；以前的 cca、账号太多没放那一组的
     * 电脑只放了近 30 天的金额，照旧说多少、没算进（一台电脑经几个 Team 配对时只算一份；看一台设备时不说：认不出是哪台的）
     */
    fun notes(
        rows: List<HostedAccount>,
        hostList: List<Pair<Peer, HostStatus>>,
        orphans: List<CostOrphan>,
        removed: List<CostRemoved>,
        scope: CostScope,
        device: String?,
    ): List<String> {
        val old = if (scope == CostScope.All) {
            Pages.perMachine(hostList) { it.orphan == null && it.unattributed > 0 }.sumOf { (_, h) -> h.cost?.unattributed ?: 0L }
        } else {
            0L
        }
        return buildList {
            if (removed.isNotEmpty()) add(Texts.costRemovedNote(device))
            if (orphans.isNotEmpty()) add(Texts.costOrphanNote(device))
            if (old > 0) add(Texts.costUnattributedOld(old))
            if (rows.any { it.host.costLeftOut }) {
                add("有电脑上的账号较多，折合金额没有上传（请在电脑上的 cca App 中查看）。")
            } else if (hostList.any { it.second.cost?.brief == true }) {
                add("有电脑上的账号较多，按模型、按设备的金额没有上传（请在电脑上的 cca App 中查看）。")
            }
        }
    }
}

@Composable
private fun CostStatsNotes(
    rows: List<HostedAccount>,
    hostList: List<Pair<Peer, HostStatus>>,
    orphans: List<CostOrphan>,
    removed: List<CostRemoved>,
    scope: CostScope,
    device: String?,
) {
    for (n in CostStats.notes(rows, hostList, orphans, removed, scope, device)) InfoLabel(n)
}

/**
 * 所有行共用的：看谁的、按周还是按天，小图的坐标（同一段时间，上下对得齐；同一个纵轴，各行的高低才能比）；字大了右边放不下、数写在名字下面
 * （StatsRoom）
 */
data class CostScale(
    val days: Boolean,
    val scope: CostScope,
    val domain: ClosedFloatingPointRange<Double>,
    val top: Double,
    val machines: Boolean = false,
    val tall: Boolean = false,
) {
    fun tall(on: Boolean): CostScale = if (on) copy(tall = true) else this

    companion object {
        /**
         * 账号那几行、「不在列表里的账号」「无法识别账号」那几行一起定（Mac App 的 CostStatsScale.make）：横轴照各项的起止（看一台设备时也
         * 一样），纵轴照画出来的（看一台设备时是那一台的）；各台设备那几行的柱子不比整个账号的高，不用看
         */
        fun make(
            rows: List<HostedAccount>,
            orphans: List<CostOrphan>,
            scope: CostScope,
            days: Boolean,
            now: Double,
            removed: List<CostRemoved> = emptyList(),
        ): CostScale {
            val extra = removed.map { it.cost } + orphans.map { it.cost }
            val full = rows.mapNotNull { it.account.cost } + extra
            val shown = rows.mapNotNull { r -> r.account.cost?.let { it.scoped(scope.key) ?: it } } + extra
            return CostScale(
                days, scope,
                CostChart.domain(full.map { it.periods(days) }, days, now),
                CostChart.niceTop(CostChart.maxUSD(shown.map { it.periods(days) })),
                machines = Pages.machines(rows) > 1,
            )
        }
    }
}

/** 金额那一栏比百分比宽（字大了跟着宽：figureColumn） */
object CostColumns {
    val current = 70.dp
}

/**
 * 顶上的合计（Mac App 的 CostTotalTile）：三个数（按周：本周、平均每周、近 12 周合计；按日：今天、平均每天、近 30 天合计）和缓存命中率
 * （几个账号的照 token 先加起来再算：CostChart.combinedHit；算不出来时不写），有两种以上工具时下面按工具分开列；手机窄、四栏放不下时缓存
 * 命中率写在下面一行，再放不下时字小一点、挤紧一点，还放不下（系统的字号大）时不排成表，一项一行（FigureList）。按日时再下面是最近 30 天每天的柱子（各账号加起来；各账号的周期不一样，所以按周时没有加起来的柱子），点一天，下面那一行
 * 换成那一天的；最下面是按模型的（各账号加起来：CostChart.combinedModels）。看一台设备时都是那一台的。「不在列表里的账号」也算进合计、
 * 算进它那个工具（Mac App 的 cost_total 一样，3.9.8 起）；「无法识别账号」不算进合计（cca 3.9.13 起的 cost_total 一样）
 */
@Composable
private fun CostTotalTile(
    rows: List<HostedAccount>,
    removed: List<CostRemoved>,
    scope: CostScope,
    device: String?,
    days: Boolean,
    now: Double,
    review: String?,
) {
    val p = palette
    // 点了的那一天：换了按周 / 按天、换了设备就不算了
    var picked by remember(days, scope) { mutableStateOf<Double?>(null) }
    val (costs, tools) = CostTotal.parts(rows, removed, scope)
    val hit = Texts.costCacheHit(CostChart.combinedHit(costs, days))
    val bars = if (days) CostChart.sumDays(costs.map { it.days }) else emptyList()
    val pickedBar = bars.firstOrNull { it.id == picked }
    val models = CostChart.combinedModels(costs)
    Column(
        Modifier.fillMaxWidth().tile(p.tile).semantics { isTraversalGroup = true; contentDescription = Texts.costTotalLabel(device) }.padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val table: @Composable (Boolean) -> Unit = { tight ->
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                FigureGrid(CostTotal.cells(costs, tools, hit, days, hitColumn = false, tight = tight), gap = if (tight) 8.dp else 14.dp)
                if (hit != null) Folding { HitLine(hit, tools, days) }
            }
        }
        FirstThatFitsLazily(
            Modifier.fillMaxWidth(),
            { FigureGrid(CostTotal.cells(costs, tools, hit, days, hitColumn = true)) },
            { table(false) },
            { table(true) },
            { FigureList(CostTotal.items(costs, tools, hit, days), stacked = false) },
            { FigureList(CostTotal.items(costs, tools, hit, days), stacked = true) },
        )
        if (bars.any { it.cents > 0 }) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                CostBarChart(
                    bars, true, CostChart.domain(listOf(bars), true, now), CostChart.niceTop(CostChart.maxUSD(listOf(bars))), now,
                    Modifier.height(chartHeight(104.dp)), picked = picked, onPick = { picked = it },
                )
                Text(
                    pickedBar?.let { Texts.costBarDetail(it, true, now = now) } ?: "点一根柱子查看那一天的金额。",
                    style = Type.caption.copy(fontFeatureSettings = Type.digits),
                    color = p.secondary,
                )
            }
        }
        if (models.any { !it.range(days).isEmpty }) CostModelList(models, days, costs.sumOf { CostChart.modelOther(it, days) }, review)
    }
}

/** 合计那一块的数（纯函数） */
object CostTotal {
    fun titles(days: Boolean): List<String> = if (days) listOf("今天", "平均每天", "近 30 天合计") else listOf("本周", "平均每周", "近 12 周合计")

    fun hitTitle(days: Boolean): String = if (days) "近 30 天缓存命中" else "近 12 周缓存命中"

    /** 这几个账号画的那一份（看一台设备时是那一台的） */
    fun shown(rows: List<HostedAccount>, scope: CostScope): List<AccountCost> = rows.mapNotNull { r -> r.account.cost?.let { it.scoped(scope.key) ?: it } }

    /**
     * 合计那一块加的几份（iPhone 的 CostTotalTile 里算的）：costs 是都算进合计的（列着的账号，看一台设备时是那一台的那一份；「不在列表里的
     * 账号」；「无法识别账号」不算进，cca 3.9.13 起）。两种以上工具时按工具分开列（tools：每种工具列着的账号加上它的「不在列表里的账号」）：
     * 分开列时 tools 的几行加起来就是 costs
     */
    data class Parts(val costs: List<AccountCost>, val tools: List<Pair<String, List<AccountCost>>>)

    fun parts(rows: List<HostedAccount>, removed: List<CostRemoved>, scope: CostScope): Parts {
        val costs = shown(rows, scope) + removed.map { it.cost }
        val groups = Pages.costGroups(rows, removed).filter { g -> g.rows.any { it.account.cost != null } || removed.any { it.tool == g.tool } }
        val tools = if (groups.size > 1) groups.map { g -> g.tool to shown(g.rows, scope) + removed.filter { it.tool == g.tool }.map { it.cost } } else emptyList()
        return Parts(costs, tools)
    }

    /** 几个账号加起来的三个数（美分；平均都算不出来时是 null） */
    fun figures(costs: List<AccountCost>, days: Boolean): List<Long?> {
        val avg = costs.mapNotNull { it.average(days) }
        return listOf(costs.sumOf { it.current(days) }, if (avg.isEmpty()) null else avg.sum(), costs.sumOf { it.total(days) })
    }

    /** 一项（本周、平均每周、合计、缓存命中率）：总数，和各个工具的（分开列时才有；算不出来的缓存命中率不列） */
    data class Item(val title: String, val total: String, val tools: List<Pair<String, String>>)

    /** 不排成表时一项一项的（FigureList） */
    fun items(costs: List<AccountCost>, tools: List<Pair<String, List<AccountCost>>>, hit: String?, days: Boolean): List<Item> {
        fun text(v: Long?): String = v?.let { Texts.money(it) } ?: "—"
        val all = figures(costs, days)
        val each = tools.map { (tool, cs) -> Texts.toolName(tool) to figures(cs, days) }
        val sums = titles(days).mapIndexed { i, t -> Item(t, text(all[i]), each.map { (name, vs) -> name to text(vs[i]) }) }
        if (hit == null) return sums
        return sums + Item(hitTitle(days), hit, tools.mapNotNull { (tool, cs) -> Texts.costCacheHit(CostChart.combinedHit(cs, days))?.let { Texts.toolName(tool) to it } })
    }

    /**
     * 三个数（hitColumn 时和缓存命中率一共四栏）：上面一行是说明，下面是金额；分开列时左边多一栏写合计和各个工具；tight：合计那一行的字小一点。
     * 读屏：每个数自己说是哪一项
     */
    fun cells(
        costs: List<AccountCost>,
        tools: List<Pair<String, List<AccountCost>>>,
        hit: String?,
        days: Boolean,
        hitColumn: Boolean,
        tight: Boolean = false,
    ): List<List<@Composable () -> Unit>> {
        val hits = hitColumn && hit != null
        val split = tools.isNotEmpty()
        val titles = titles(days)
        val hitTitle = hitTitle(days)
        return buildList {
            add(buildList {
                if (split) add { Spacer(Modifier) }
                for (t in titles) add { FigureTitle(t) }
                if (hits) add { FigureTitle(hitTitle) }
            })
            add(buildList {
                if (split) add { FigureSide("合计") }
                val vs = figures(costs, days)
                titles.forEachIndexed { i, t -> add { FigureValue(vs[i]?.let { Texts.money(it) } ?: "—", (if (split) "合计 " else "") + t, big = true, tight = tight) } }
                if (hits) add { FigureValue(hit ?: "—", (if (split) "合计 " else "") + hitTitle, big = true) }
            })
            for ((tool, cs) in tools) {
                val name = Texts.toolName(tool)
                add(buildList {
                    add { FigureSide(name) }
                    val vs = figures(cs, days)
                    titles.forEachIndexed { i, t -> add { FigureValue(vs[i]?.let { Texts.money(it) } ?: "—", "$name $t", big = false) } }
                    if (hits) add { FigureValue(Texts.costCacheHit(CostChart.combinedHit(cs, days)) ?: "—", "$name $hitTitle", big = false) }
                })
            }
        }
    }
}

@Composable
private fun FigureTitle(text: String) = Text(text, style = Type.caption, color = palette.secondary, maxLines = 1, modifier = Modifier.clearAndSetSemantics {})

@Composable
private fun FigureSide(text: String) =
    Text(text, style = Type.callout, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.clearAndSetSemantics {})

@Composable
private fun FigureValue(v: String, label: String, big: Boolean, modifier: Modifier = Modifier, tight: Boolean = false) {
    val style = if (!big) Type.callout else if (tight) Type.callout.copy(fontWeight = FontWeight.SemiBold) else Type.title3
    Text(
        v,
        style = style.copy(fontFeatureSettings = Type.digits),
        color = if (big) palette.primary else palette.secondary,
        maxLines = 1,
        softWrap = false,
        modifier = modifier.clearAndSetSemantics {
            contentDescription = label
            stateDescription = v
        },
    )
}

/**
 * 合计排不成表时（系统的字号大、手机窄）：一项一块，左边是哪一项、右边是金额，分开列时下面一个工具一行；这样也放不下（stacked）时金额接在
 * 说明后面，放不下的换到下一行。读屏和表里一样，每个数自己说是哪一项
 */
@Composable
private fun FigureList(items: List<CostTotal.Item>, stacked: Boolean) {
    val split = items.any { it.tools.isNotEmpty() }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(if (split) 12.dp else 6.dp)) {
        for (item in items) {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                FigureLine(item.title, item.total, (if (split) "合计 " else "") + item.title, big = true, stacked)
                for ((name, v) in item.tools) FigureLine(name, v, name + " " + item.title, big = false, stacked)
            }
        }
    }
}

@Composable
private fun FigureLine(name: String, v: String, label: String, big: Boolean, stacked: Boolean) {
    val title: @Composable (Modifier) -> Unit = {
        Text(name, style = Type.callout, color = if (big) palette.primary else palette.secondary, modifier = it.clearAndSetSemantics {})
    }
    if (stacked) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            title(Modifier.alignByBaseline())
            FigureValue(v, label, big, Modifier.alignByBaseline())
        }
    } else {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            title(Modifier.weight(1f).alignByBaseline())
            FigureValue(v, label, big, Modifier.alignByBaseline())
        }
    }
}

/** 四栏放不下时缓存命中率写在下面一行：「近 12 周缓存命中 97.3%」，分开列时后面跟着各个工具的（算不出来的不写） */
@Composable
private fun HitLine(hit: String, tools: List<Pair<String, List<AccountCost>>>, days: Boolean) {
    val p = palette
    val title = CostTotal.hitTitle(days)
    val named = tools.map { (t, cs) -> Texts.toolName(t) to cs }
    val parts = named.mapNotNull { (n, cs) -> Texts.costCacheHit(CostChart.combinedHit(cs, days))?.let { "$n $it" } }
    val more = if (parts.isEmpty()) "" else "（" + parts.joinToString(" · ") + "）"
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = p.secondary)) { append(title + " ") }
            withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(hit) }
            withStyle(SpanStyle(color = p.secondary)) { append(more) }
        },
        style = Type.callout.copy(fontFeatureSettings = Type.digits),
        color = p.primary,
        modifier = Modifier.clearAndSetSemantics {
            contentDescription = title
            stateDescription = hit + (if (parts.isEmpty()) "" else "；" + parts.joinToString("，"))
        },
    )
}

/**
 * 一张表（iOS 的 Grid：每一栏和它最宽的那一格一样宽，左对齐；同一行照第一行字的基线对齐）。cells 一行一行给，每格一个界面元素；
 * 最后一栏用剩下的宽（会话用量展开以后的模型那一行长，折成几行）
 */
@Composable
internal fun FigureGrid(cells: List<List<@Composable () -> Unit>>, modifier: Modifier = Modifier, gap: Dp = 14.dp, lineGap: Dp = 6.dp) {
    val counts = cells.map { it.size }
    Layout(content = { for (r in cells) for (c in r) Box { c() } }, modifier = modifier, measurePolicy = remember(counts, gap, lineGap) { FigureGridPolicy(counts, gap, lineGap) })
}

private class FigureGridPolicy(val counts: List<Int>, val gap: Dp, val lineGap: Dp) : MeasurePolicy {
    private fun <T> rows(items: List<T>): List<List<T>> {
        var k = 0
        return counts.map { n -> items.subList(k, k + n).also { k += n } }
    }

    private fun columns(): Int = counts.maxOrNull() ?: 0

    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val g = gap.roundToPx()
        val lg = lineGap.roundToPx()
        val loose = Constraints(maxWidth = constraints.maxWidth, maxHeight = constraints.maxHeight)
        val cols = columns()
        val cells = rows(measurables)
        // 先量前面几栏，最后一栏用剩下的宽
        val front = cells.map { r -> r.mapIndexed { j, m -> if (j < cols - 1) m.measure(loose) else null } }
        val frontW = (0 until cols - 1).sumOf { j -> front.maxOf { r -> r.getOrNull(j)?.width ?: 0 } } + g * maxOf(cols - 1, 0)
        val rest = if (constraints.hasBoundedWidth) maxOf(constraints.maxWidth - frontW, 0) else Constraints.Infinity
        val last = Constraints(maxWidth = rest, maxHeight = constraints.maxHeight)
        val grid = cells.mapIndexed { i, r -> r.mapIndexed { j, m -> front[i][j] ?: m.measure(last) } }
        val widths = IntArray(cols) { j -> grid.maxOf { r -> r.getOrNull(j)?.width ?: 0 } }
        val base = grid.map { r -> r.maxOfOrNull { c -> c[FirstBaseline].takeIf { it != androidx.compose.ui.layout.AlignmentLine.Unspecified } ?: 0 } ?: 0 }
        val heights = grid.mapIndexed { i, r ->
            r.maxOfOrNull { c ->
                val b = c[FirstBaseline].takeIf { it != androidx.compose.ui.layout.AlignmentLine.Unspecified } ?: 0
                base[i] - b + c.height
            } ?: 0
        }
        val w = (widths.sum() + g * maxOf(widths.size - 1, 0)).coerceIn(constraints.minWidth, constraints.maxWidth)
        val h = (heights.sum() + lg * maxOf(heights.size - 1, 0)).coerceIn(constraints.minHeight, constraints.maxHeight)
        return layout(w, h) {
            var y = 0
            grid.forEachIndexed { i, r ->
                var x = 0
                r.forEachIndexed { j, c ->
                    val b = c[FirstBaseline].takeIf { it != androidx.compose.ui.layout.AlignmentLine.Unspecified } ?: 0
                    c.place(x, y + base[i] - b)
                    x += widths[j] + g
                }
                y += heights[i] + lg
            }
        }
    }

    override fun IntrinsicMeasureScope.maxIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int): Int {
        val grid = rows(measurables)
        val widths = IntArray(columns()) { j -> grid.maxOf { r -> r.getOrNull(j)?.maxIntrinsicWidth(Constraints.Infinity) ?: 0 } }
        return widths.sum() + gap.roundToPx() * maxOf(widths.size - 1, 0)
    }

    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int): Int = maxIntrinsicWidth(measurables, height)

    override fun IntrinsicMeasureScope.maxIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int): Int {
        val heights = rows(measurables).map { r -> r.maxOfOrNull { it.maxIntrinsicHeight(Constraints.Infinity) } ?: 0 }
        return heights.sum() + lineGap.roundToPx() * maxOf(heights.size - 1, 0)
    }

    override fun IntrinsicMeasureScope.minIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int): Int = maxIntrinsicHeight(measurables, width)
}

/**
 * 表头（Mac App 的 CostStatsHeader：账号、时间刻度、平均、本周、合计）：两层，上面「账号」「平均每周 · 合计」对着名字和右上那两个数，
 * 下面是小图的时间刻度（按日时每隔几天一个日期）和「本周」（「今天」）
 */
@Composable
private fun CostHeader(scale: CostScale, now: Double) {
    StatsHeaderLayers(if (scale.days) "平均每天 · 合计" else "平均每周 · 合计", scale.tall) {
        // 按天看时最右边一根就是今天，右边那一栏写着「今天」：刻度上不再写一遍
        StatsTimeScale(scale.domain, now, Modifier.weight(1f), days = scale.days, today = !scale.days || scale.tall)
        if (!scale.tall) StatsCurrentTitle(if (scale.days) "今天" else "本周", CostColumns.current)
    }
}

/** 一组（Claude / ChatGPT / Gemini）的标题和一块底色上的几行（用量统计、折合金额、会话用量、无法识别账号都是这个样子） */
@Composable
internal fun StatsTile(title: String, top: Dp = 10.dp, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, style = Type.title3, color = palette.primary, modifier = Modifier.padding(top = top).semantics { heading() })
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile).padding(vertical = 4.dp)) { content() }
    }
}

/**
 * 一组（看一台设备时只有它用过的账号）；看所有设备时，用过它的设备有两台以上的账号下面紧跟着各台设备。最后是各台电脑的「不在列表里的账号」
 * （有才列）
 */
@Composable
private fun CostGroup(model: AppModel, group: HostedGroup, removed: List<CostRemoved>, scale: CostScale, now: Double) {
    StatsTile(Texts.department(group.tool)) {
        group.rows.forEachIndexed { i, r ->
            if (i > 0) RowDivider(StatsColumns.inset + StatsColumns.lead)
            CostRow(model, r, scale, now)
        }
        removed.forEachIndexed { i, r ->
            if (i > 0 || group.rows.isNotEmpty()) RowDivider(StatsColumns.inset + StatsColumns.lead)
            CostRemovedRow(r, scale, now)
        }
    }
}

/**
 * 一个账号一行：点了进账号页的「折合金额」。数字没算全（同步出错、有设备没算进来、很久没同步上来）时名字后面一个橙色的三角；看一台设备时
 * 是那一台的数字（它很久没同步上来时也是一个三角）；看所有设备、用过它的设备有两台以上时下面缩进列出各台设备（小图、数字是那一台的）
 */
@Composable
private fun CostRow(model: AppModel, row: HostedAccount, scale: CostScale, now: Double) {
    val a = row.account
    val full = a.cost
    val c = full?.let { it.scoped(scale.scope.key) ?: it }
    val notes = full?.let { Texts.costNotes(it, scale.scope, now) } ?: emptyList()
    val caption = c?.let { Texts.costCaption(it, scale.days) } ?: (if (row.host.costLeftOut) "没有上传" else "还没有记录")
    val devices = if (scale.scope == CostScope.All) full?.devices?.takeIf { it.size >= 2 } ?: emptyList() else emptyList()
    val warnings = notes.filter { it.warning }
    Column(
        Modifier.fillMaxWidth()
            .clickable(onClickLabel = "打开这个账号的折合金额", role = Role.Button) { model.push(AppTab.Cost, PageRoute.Account(row.ref, cost = true)) }
            .clearAndSetSemantics {
                contentDescription = Texts.nonEmpty(a.name) ?: "账号"
                stateDescription = (listOf(caption) + devices.map { Texts.costDeviceSpoken(it, scale.days) } + notes.map { it.text }).joinToString("；")
            }
            .padding(horizontal = StatsColumns.inset, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            AccountAvatar(a, StatsColumns.avatar)
            AccountName(row, scale.machines, Modifier.weight(1f), warn = warnings.isNotEmpty(), tall = scale.tall)
            CostRowFigures(c, scale)
        }
        CostRowChart(c, scale, now, Modifier.padding(start = StatsColumns.lead), missing = if (row.host.costLeftOut) "电脑上的账号较多，没有上传" else "还没有记录")
        if (devices.isNotEmpty()) {
            Column(Modifier.padding(start = StatsColumns.lead), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (d in devices) {
                    val detail = d.detail
                    if (detail != null) CostDeviceRow(d, detail, scale, now) else CostDeviceLine(d, scale, now)
                }
            }
        }
        // 名字后面的橙色三角是为什么（Mac App 鼠标指着时的提示里一条条列着；手机上没有指着，直接写在下面）
        if (warnings.isNotEmpty()) {
            Column(Modifier.padding(start = StatsColumns.lead), verticalArrangement = Arrangement.spacedBy(3.dp)) { for (n in warnings) CostNoteLine(n) }
        }
    }
}

/** 一行右上：平均（加粗），下面一行小字是合计；字大了放不下时不在这里，写在小图上面（CostRowChart） */
@Composable
private fun CostRowFigures(cost: AccountCost?, scale: CostScale) {
    if (scale.tall) return
    val p = palette
    val days = scale.days
    if (cost == null) {
        Text("—", style = Type.callout, color = p.secondary)
        return
    }
    Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = p.secondary)) { append("平均 ") }
                withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits)) { append(cost.average(days)?.let { Texts.money(it) } ?: "—") }
            },
            style = Type.callout,
            color = p.primary,
        )
        Text(
            CostStats.rowTotal(cost, days),
            style = Type.caption.copy(fontFeatureSettings = Type.digits),
            color = p.secondary,
            maxLines = 1,
        )
    }
}

/**
 * 一行里的小图和右边的本周（今天）：最近 12 周每周一根或者最近 30 天每天一根（所有行同一个时间范围、同一个纵轴）；没有记录、都是 0 时
 * 写一句。设备那几行矮一点、灰字。字大了放不下时（StatsRoom）本周、平均、合计写在小图上面，小图占满一行
 */
@Composable
private fun CostRowChart(cost: AccountCost?, scale: CostScale, now: Double, modifier: Modifier = Modifier, missing: String = "还没有记录", device: Boolean = false) {
    val p = palette
    val days = scale.days
    val high = if (device) 24.dp else 34.dp
    val chart: @Composable (Modifier) -> Unit = { room ->
        Box(room.heightIn(min = high), contentAlignment = Alignment.CenterStart) {
            val bars = cost?.periods(days)
            when {
                bars == null -> Text(missing, style = Type.caption, color = p.secondary)
                bars.any { it.cents > 0 } -> CostBarChart(bars, days, scale.domain, scale.top, now, Modifier.fillMaxWidth().height(high), compact = true)
                else -> Text(if (days) "最近 30 天没有用量" else "最近 12 周没有用量", style = Type.caption, color = p.secondary)
            }
        }
    }
    if (scale.tall) {
        Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(if (device) 3.dp else 8.dp)) {
            if (cost != null) {
                val figures = listOf((if (days) "今天" else "本周") to Texts.money(cost.current(days)), "平均" to cost.average(days)?.let { Texts.money(it) })
                if (device) {
                    StatsFigures(figures + ("合计" to Texts.money(cost.total(days))), note = null, small = true)
                } else {
                    StatsFigures(figures, CostStats.rowTotal(cost, days))
                }
            }
            chart(Modifier.fillMaxWidth())
        }
        return
    }
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(StatsColumns.spacing), verticalAlignment = Alignment.CenterVertically) {
        chart(Modifier.weight(1f))
        Text(
            cost?.let { Texts.money(it.current(days)) } ?: "—",
            style = (if (device) Type.caption else Type.callout).copy(fontFeatureSettings = Type.digits),
            color = if (cost == null || device) p.secondary else p.primary,
            maxLines = 1,
            textAlign = TextAlign.End,
            modifier = Modifier.width(figureColumn(CostColumns.current)),
        )
    }
}

/**
 * 账号下面的一台设备（看所有设备、用过它的有两台以上时；Mac App 的 CostDeviceRow）：缩进、灰字，小图和数字是这台设备的（cca 排好的：
 * 放上来的那台在前，别的按 30 天的金额从多到少）；很久没同步上来的名字后面一个橙色的钟
 */
@Composable
private fun CostDeviceRow(d: CostDevice, cost: AccountCost, scale: CostScale, now: Double) {
    val p = palette
    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            CostDeviceTitle(d, Texts.costStale(d, now) != null, scale.tall, Modifier.weight(1f))
            if (!scale.tall) {
                Spacer(Modifier.width(6.dp))
                Text(
                    "平均 " + (cost.average(scale.days)?.let { Texts.money(it) } ?: "—") + " · 合计 " + Texts.money(cost.total(scale.days)),
                    style = Type.caption.copy(fontFeatureSettings = Type.digits),
                    color = p.secondary,
                    maxLines = 1,
                )
            }
        }
        CostRowChart(cost, scale, now, device = true)
    }
}

/** 用过这个账号的一台设备（以前的 cca 放上来的：没有这台设备自己的那一份，只有近 12 周、近 30 天的金额）：缩进、灰字；很久没同步上来的名字后面一个橙色的钟 */
@Composable
private fun CostDeviceLine(d: CostDevice, scale: CostScale, now: Double) {
    val p = palette
    val stale = Texts.costStale(d, now)
    val money = Texts.money(if (scale.days) d.days else d.weeks)
    val figure: @Composable () -> Unit = { Text(money, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary) }
    val line = Modifier.fillMaxWidth().clearAndSetSemantics {
        contentDescription = Texts.costDeviceName(d)
        stateDescription = (if (scale.days) "近 30 天 " else "近 12 周 ") + money + (stale?.let { "；" + it } ?: "")
    }
    if (scale.tall) {
        Column(line, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            CostDeviceTitle(d, stale != null, tall = true, Modifier)
            figure()
        }
        return
    }
    Row(line, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        CostDeviceTitle(d, stale != null, tall = false, Modifier.weight(1f))
        Spacer(Modifier.width(6.dp))
        figure()
    }
}

/**
 * 一台设备的名字，很久没同步上来时紧跟着一个橙色的钟：占这一行左边剩下的宽，右边的数先排好、不截（iPhone 的 layoutPriority）；
 * 窄的时候只截名字（CostDeviceName）。名字和右边的数中间不另分剩下的宽：两样都按比例分的话名字只拿得到一半。tall：字大了、右边没有数，长的折行、不截
 */
@Composable
private fun CostDeviceTitle(d: CostDevice, stale: Boolean, tall: Boolean, modifier: Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        val room = Modifier.weight(1f, fill = false)
        if (tall) {
            Text(Texts.costDeviceName(d), style = Type.caption, color = palette.secondary, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = room)
        } else {
            CostDeviceName(d, Type.caption, palette.secondary, room)
        }
        if (stale) GlyphIcon(Glyph.ClockAlert, tint = palette.orange, size = 13.dp)
    }
}

/** 认不出是哪个账号的：一个问号（没有账号的头像；「无法识别账号」、会话用量和评审导图里没放上来的账号）；「不在列表里的账号」是一个人形 */
@Composable
internal fun QuestionAvatar(glyph: Glyph = Glyph.Question, size: Dp = StatsColumns.avatar) {
    Box(Modifier.size(size).background(palette.primary.copy(alpha = 0.08f), CircleShape).clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        GlyphIcon(glyph, tint = palette.secondary, size = if (size < StatsColumns.avatar) 14.dp else 15.dp)
    }
}

/**
 * 一组最后的「不在列表里的账号」（Mac App 的 CostRemovedRow）：一台电脑上不在它账号表里、cca 管过的账号（删掉的、Team 不再分配而移出的）的
 * 用量（经 Team 同步过的含别的设备上的），算进了上面的合计。和账号那一行一样的几样，左边是一个人形（没有账号的头像），名字下面是几个账号（几台
 * 电脑时后面写是哪台；Mac 上写的是邮箱，电脑不放给手机）。没有账号页，点了不跳转
 */
@Composable
private fun CostRemovedRow(r: CostRemoved, scale: CostScale, now: Double) {
    val p = palette
    val c = r.cost
    val caption = Texts.costRemovedCaption(r.accounts, if (scale.machines) r.peer.name else null)
    Column(
        Modifier.fillMaxWidth()
            .clearAndSetSemantics {
                contentDescription = Texts.costRemovedName + "：" + caption
                stateDescription = Texts.costCaption(c, scale.days) + "；已计入合计"
            }
            .padding(horizontal = StatsColumns.inset, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            QuestionAvatar(Glyph.Person)
            PlainName(Texts.costRemovedName, caption, scale.tall, Modifier.weight(1f))
            CostRowFigures(c, scale)
        }
        CostRowChart(c, scale, now, Modifier.padding(start = StatsColumns.lead))
    }
}

/**
 * 「无法识别账号」（Mac App 的 CostOrphanGroup）：各台电脑自己认不出是哪个账号的用量，不算进上面的合计，单独一组放在最下面。一台电脑一行
 * （Mac 上是所有设备加起来的一行、下面分台列；手机上每台电脑只放它自己的那一份）；看一台设备时只有那一台的。小图、数字和账号那几行同一个
 * 纵轴、横轴。不是哪个账号的，点了不跳转
 */
@Composable
private fun CostOrphanGroup(orphans: List<CostOrphan>, scale: CostScale, now: Double) {
    StatsTile(Texts.costOrphanName) {
        orphans.forEachIndexed { i, o ->
            if (i > 0) RowDivider(StatsColumns.inset + StatsColumns.lead)
            CostOrphanRow(o, scale, now)
        }
    }
}

/** 「无法识别账号」的一行：和账号那一行一样的几样，左边是一个问号（没有账号的头像）和「未计入合计」（几台电脑时后面写是哪台） */
@Composable
private fun CostOrphanRow(o: CostOrphan, scale: CostScale, now: Double) {
    val p = palette
    val c = o.cost
    val machine = if (scale.machines && o.peer.name != o.name) " · " + o.peer.name else ""
    Column(
        Modifier.fillMaxWidth()
            .clearAndSetSemantics {
                contentDescription = Texts.costOrphanName + "：" + o.name
                stateDescription = Texts.costCaption(c, scale.days) + "；未计入合计"
            }
            .padding(horizontal = StatsColumns.inset, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            QuestionAvatar()
            PlainName(o.name, "未计入合计" + machine, scale.tall, Modifier.weight(1f))
            CostRowFigures(c, scale)
        }
        CostRowChart(c, scale, now, Modifier.padding(start = StatsColumns.lead))
    }
}

/** 不是哪个账号的那几行左边的名字（AccountName 的样子，没有套餐）：名字，下面一行小字；字大了右边没有别的，长的折行、不截 */
@Composable
private fun PlainName(name: String, note: String, tall: Boolean, modifier: Modifier) {
    val p = palette
    val lines = if (tall) 3 else 1
    Column(modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(name, style = Type.body, fontWeight = FontWeight.Medium, color = p.primary, maxLines = lines, overflow = TextOverflow.Ellipsis)
        Text(note, style = Type.caption, color = p.secondary, maxLines = lines, overflow = TextOverflow.Ellipsis)
    }
}

/** 折合金额页上去「会话与评审」的那一行（Mac App 侧栏里「折合金额」下面那一行；手机底下只有五个位置，放在折合金额页的上面） */
@Composable
private fun CostSessionsEntry(model: AppModel) {
    val p = palette
    EntryTile(
        hint = "打开会话与评审：各台电脑上每个会话在做什么、折合多少，请谁评审过",
        onClick = { model.push(AppTab.Cost, PageRoute.CostSessions) },
    ) {
        Box(Modifier.size(30.dp), contentAlignment = Alignment.Center) { SessionsMark(22.dp) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(Texts.costSessionsTitle, style = Type.body, fontWeight = FontWeight.Medium, color = p.primary)
            Text(Texts.costSessionsEntry, style = Type.caption, color = p.secondary)
        }
    }
}
