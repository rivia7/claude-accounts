// 「总览」（iPhone 的 AccountsView，照 Mac App 的总览）：上面切看哪个工具的账号（Claude、ChatGPT、Gemini；只有一个工具有账号时不放），可以只看
// 一种套餐、一个 Team（AccountShelf，选的记着），下面一句点名；配对过的每台电脑一组，一个账号一张卡片（几台电脑上的同一个账号只列一次：Pages.overview
// 挑的那台电脑下面列，别的电脑下面说另有几个；插画是它此刻的状态：在打字是在用，趴在桌上
// 是额度用完、显示器上写几点恢复，椅子空着是未登录，灰色的人是登录的不是这个账号），点一张看它的那一页。右上角能换成紧凑的样子（一个账号一行，
// 不画插画：AccountLayout，选的记着）。每台电脑名字右边的「⋯」请那台电脑做事（MachineMenu：刷新用量、调整顺序……），名字下面的「账号风控」（MachineRisk）
// 点进它的那一页。账号的状态和会话列表是同一次查到的（15 秒查一次，下拉也查）
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostProblem
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.model.AccountCensus
import com.cca.remote.model.AccountLayout
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.PageRoute
import com.cca.remote.model.Pages
import com.cca.remote.model.Tip
import com.cca.remote.model.hostedAccounts
import com.cca.remote.model.riskHigh
import com.cca.remote.model.safeguardPaused

@Composable
fun Overview(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val listed = Pages.overview(state.hostedAccounts(), now)
    val kept = listed.map { it.ref }.toSet()
    val all = listed.map { it.account }
    val shelf = AccountShelf(all, state.accountTool, state.accountPlan, state.accountTeam)
    val animate = rememberMotion(state.covered)
    val guide by model.guide.state.collectAsState()
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // 一行几张卡片（iPhone 的 LazyVGrid(.adaptive(minimum: 150, maximum: 300), spacing: 12)）：照这一页放内容的宽（两边留出页边、最宽照版心：
        // 平板上三张，和 iPad 一样）
        val columns = Overview.columns(minOf(maxWidth - PageColumn.margin * 2, PageColumn.inner), textScale(Type.caption))
        TabPage(model, state, "总览", openSettings, mark = { OverviewMark(22.dp) }, extra = { LayoutMenu(model, state.accountLayout) }) {
            if (state.demo) pageItem("demo", top = 4.dp) { DemoBanner(model, "账号") }
            state.appUpdateBanner?.let { v -> pageItem("app-update", top = 4.dp) { AppUpdateBanner(model, v) } }
            if (all.isNotEmpty()) pageItem("shelf", top = 8.dp) { ShelfHeader(model, state, shelf, now) }
            val above = state.demo || state.appUpdateBanner != null || all.isNotEmpty()
            tipItem(model, guide, Tip.Office, if (state.accountLayout == AccountLayout.Compact) Overview.compactTip else Overview.cardsTip, top = if (above) 24.dp else 8.dp)
            for (p in state.peers) machineAccounts(model, state, p, shelf, kept, now, animate, columns)
            pageItem("footnote", top = 24.dp) {
                Text(
                    "电脑上的 cca 每次查询用量后，会把账号状态加密上传，只有这台手机能解密（不含邮箱）。额度用完或恢复、账号触发 SafeGuard 时会通知你（可在设置中关闭）。",
                    style = Type.footnote,
                    color = palette.secondary,
                )
            }
        }
    }
}

/** 总览的几条规矩（单元测试照它们查） */
object Overview {
    /** 放上来超过这么久没更新：那台电脑多半关机了、睡着了（没变的话它半小时放一次） */
    const val oldAfter: Double = Pages.staleAfter

    /** 提示卡片（照 iPhone 的同一句）：卡片的样子、紧凑的样子各一句 */
    const val cardsTip = "每台电脑一组，每个账号一张卡片，图中是它当前的状态：屏幕在动表示在用；趴在桌上表示额度已用完，屏幕上显示几点恢复；" +
        "椅子空着表示未登录，灰色的人表示登录的不是这个账号。左下角的小票是还能重置额度的次数，右下角的沙漏表示建议先用（本周额度即将重置、" +
        "还剩不少）。用量下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。点击卡片查看详情。账号多时，可以在右上角换成紧凑的列表。"
    const val compactTip = "每台电脑一组，每个账号一行：名字和套餐、当前的状态，右边是 5 小时和本周的用量；头像右下角有绿点表示在用。" +
        "状态下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。" +
        "小票是还能重置额度的次数，沙漏表示建议先用（本周额度即将重置、还剩不少）。点击一行查看详情，右上角可以换回卡片。"

    /** 一行放几张卡片：每张至少 150 宽、间隔 12；字调大以后（big：比平常大几倍）一张要宽些才写得下 */
    fun columns(width: Dp, big: Float = 1f): Int = maxOf(1, ((width.value + 12) / (60 + 90 * big + 12)).toInt())

    /**
     * 这一组不列：那台电脑放上来了账号，可是没有这个工具（这个套餐、这个 Team）的，也没报这个工具的问题、没有新版本（报了的照列：
     * Mac App 页顶的提示条不跟着筛选走，一直看得到）
     */
    fun skipped(l: PeerListing?, rows: List<AccountStatus>, tool: String): Boolean {
        if (l == null || l.gone || l.failure != null) return false
        val st = l.status ?: return false
        if (st.off || st.accounts.isEmpty()) return false
        return rows.isEmpty() && relevantProblems(st, tool).isEmpty() && st.update == null
    }

    /** 那台电脑报的问题里要在这一页列的：不分工具的和这个工具的；tool 是 null 时全列（那台电脑一个账号也没放上来：没有别的可看） */
    fun relevantProblems(st: HostStatus, tool: String?): List<HostProblem> = st.problems.filter { p -> tool == null || p.tool == null || p.tool == tool }

    /** 一条提示的记号和是不是红的（Mac App 的 TopBanners：账号表校验不过、文件读不了是红的，别的是橙的） */
    fun problemLook(code: String): Pair<Glyph, Boolean> =
        when (code) {
            "settings_problems" -> Glyph.Gear to false
            "table_invalid" -> Glyph.Table to true
            "usage_consent" -> Glyph.Hand to false
            "usage_failed" -> Glyph.Warning to false
            "core_down" -> Glyph.Sync to false
            "update_token" -> Glyph.Key to false
            else -> Glyph.Octagon to true
        }

    /** 那台电脑多久以前放上来的那一句 */
    fun uploaded(age: Double): String = Texts.agoPhrase(age) + "更新" + (if (age > oldAfter) "：电脑可能已关机或休眠，唤醒并查询用量后会再更新" else "")
}

/** 读屏念的一整句（卡片、紧凑的一行）：「工作，Claude 账号，Ultra 套餐，在用，Claude App 开着 · 终端里在用，已 2 小时」 */
internal fun deskLabel(a: AccountStatus, m: AccountMood, now: Double): String {
    val parts = mutableListOf(Texts.nonEmpty(a.name) ?: "账号", if (a.isAPI) "第三方 API" else Texts.department(a.tool))
    if (a.plan.isNotEmpty()) parts += Texts.planName(a.plan)
    if (a.isAPI) a.model?.let { parts += it }
    parts += Texts.mood(m, now)
    parts += Texts.flags(m.flags, a.tool)
    if (m.busy && (a.appOpen || a.cliSessions > 0)) parts += Texts.working(a, now)
    m.useFirst?.let { parts += Texts.useFirst(it, now) }
    // 一次都不能重置的不念（Mac App 的 resetSummary 也不说）
    a.usage?.resetCredits?.let { rc -> if ((rc.availableCount ?: 0L) > 0) parts += Texts.resetCredits(rc, now) }
    m.riskGlance?.let { parts += Texts.riskTitle + "：" + it }
    m.safeguardUntil?.let { parts += Texts.safeguardGlance(it, now) }
    // 上次模型检测的结论（和 Mac App 的 deskLabel 一样放在最后）
    Texts.fingerprintGlance(m.checked)?.let { parts += it }
    return parts.joinToString("，")
}

/** 右上角的「显示方式」（Mac App 总览标题右边的「卡片 | 紧凑」）：图标是现在的样子，选的记着 */
@Composable
private fun LayoutMenu(model: AppModel, layout: AccountLayout) {
    var open by remember { mutableStateOf(false) }
    val compact = layout == AccountLayout.Compact
    Box {
        IconButton(
            onClick = { open = true },
            modifier = Modifier.semantics {
                contentDescription = "显示方式"
                stateDescription = if (compact) "紧凑" else "卡片"
            },
        ) { GlyphIcon(if (compact) Glyph.List else Glyph.Grid) }
        ChoiceMenu(
            open, { open = false },
            listOf(
                MenuChoice("卡片", !compact) { model.setAccountLayout(AccountLayout.Cards) },
                MenuChoice("紧凑", compact) { model.setAccountLayout(AccountLayout.Compact) },
            ),
        )
    }
}

/** 页头：工具切换（几个工具有账号时才放）、按套餐筛（这个工具的账号里有两种以上套餐时才放），下面一句点名，右边按 Team 筛（分得出两组时才放） */
@Composable
private fun ShelfHeader(model: AppModel, state: AppState, shelf: AccountShelf, now: Double) {
    Column(Modifier.padding(vertical = 2.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (shelf.tools.size > 1) {
            SegmentsFit(shelf.tools.map { Texts.toolName(it) }, Type.footnote) { style ->
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().semantics { contentDescription = "选择工具" }) {
                    shelf.tools.forEachIndexed { i, t ->
                        SegmentedButton(
                            selected = shelf.tool == t,
                            onClick = { model.setAccountTool(t) },
                            shape = SegmentedButtonDefaults.itemShape(i, shelf.tools.size),
                            icon = {},
                        ) { Text(Texts.toolName(t), style = style, maxLines = 1, softWrap = false) }
                    }
                }
            }
        }
        if (shelf.planChips.isNotEmpty()) PlanFilter(shelf) { model.setAccountPlan(it) }
        val census = @Composable { m: Modifier -> Text(Texts.census(AccountCensus(shelf.shown, now), shelf.tool), style = Type.footnote, color = palette.secondary, modifier = m) }
        if (shelf.teamPicks.isEmpty()) {
            census(Modifier)
        } else {
            val filter = @Composable {
                FilterMenu(
                    Texts.teamPick(shelf.team), shelf.team != AccountShelf.TeamPick.All, "按 Team 筛选账号",
                    (listOf(AccountShelf.TeamPick.All) + shelf.teamPicks).map { t -> MenuChoice(Texts.teamPick(t), t == shelf.team) { model.setAccountTeam(t) } },
                    glyph = Glyph.People,
                    seal = state.teamTier((shelf.team as? AccountShelf.TeamPick.Team)?.name),
                )
            }
            // 字调大以后，这一句和筛选挤在一行里就一行只有几个字了：筛选放到下面
            RoomFor(50.dp, 210.dp) { tall ->
                if (tall) {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        census(Modifier)
                        filter()
                    }
                } else {
                    // 一行里先照顾筛选（旁边那句话换行，它不挤成省略号）
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        census(Modifier.weight(1f))
                        filter()
                    }
                }
            }
        }
    }
}

/**
 * 按套餐筛（照 Mac App 侧栏的 Team 筛选，只管显示）：「全部」和这个工具的账号里有的那几种套餐（档位从低到高），一种一个胶囊：档位的小徽记、
 * 套餐的原名、这个工具里有几个。选着的那个底色深一些、带边。放不下时先不写个数，再放不下左右划
 */
@Composable
private fun PlanFilter(shelf: AccountShelf, pick: (String) -> Unit) {
    FirstThatFits(
        Modifier.fillMaxWidth().semantics {
            contentDescription = "按套餐筛选"
            isTraversalGroup = true
        },
        { PlanChips(shelf, true, pick) },
        { PlanChips(shelf, false, pick) },
        { Box(Modifier.horizontalScroll(rememberScrollState())) { PlanChips(shelf, false, pick) } },
    )
}

@Composable
private fun PlanChips(shelf: AccountShelf, counts: Boolean, pick: (String) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PlanChipButton(null, shelf, counts, pick)
        for (c in shelf.planChips) PlanChipButton(c, shelf, counts, pick)
    }
}

@Composable
private fun PlanChipButton(c: AccountShelf.PlanChip?, shelf: AccountShelf, counts: Boolean, pick: (String) -> Unit) {
    val p = palette
    val plan = c?.plan ?: ""
    val on = shelf.plan == plan
    val n = shelf.count(plan)
    Row(
        Modifier.heightIn(min = 30.dp)
            .clip(CircleShape)
            .background(if (on) p.primary.copy(alpha = 0.12f) else p.tile)
            .border(if (on) 1.dp else 0.5.dp, if (on) p.primary.copy(alpha = 0.28f) else p.hairline, CircleShape)
            .clickable(role = Role.Button) { pick(plan) }
            .clearAndSetSemantics {
                contentDescription = c?.let { Texts.planName(it.plan) } ?: "全部套餐"
                stateDescription = n.toString() + " 个账号"
                selected = on
                role = Role.Button
            }
            .padding(horizontal = 11.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (c != null && c.tier in AccountShelf.knownTiers) TierMark(c.tier, 10.dp)
        val style = Type.footnote.copy(fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium)
        Text(c?.plan ?: "全部", style = style, color = if (on) p.primary else p.secondary, maxLines = 1)
        if (counts) Text(n.toString(), style = style.copy(fontFeatureSettings = Type.digits), color = p.tertiary, maxLines = 1)
    }
}

/**
 * 一台电脑：标题行（电脑图标、名字、Team）、那台电脑本身有要说的（还在查、取消了配对、没问到、还没放、不让看、新版本、cca 报的问题）、
 * 去它的账号风控的那一行，它放上来的这个工具（这个套餐、这个 Team）的账号（卡片一行一项，紧凑的几行在一块底色上），最下面一行说是多久以前放上来的。
 * 别的电脑下面已经列了的（kept 里没有的：几台电脑上的同一个账号只列一次）不列，说另有几个。
 * 一个也不是这个工具（这个套餐、这个 Team）的、也没什么要说的电脑不列（Overview.skipped）
 */
private fun LazyListScope.machineAccounts(
    model: AppModel,
    state: AppState,
    p: Peer,
    shelf: AccountShelf,
    kept: Set<AccountRef>,
    now: Double,
    animate: Boolean,
    columns: Int,
) {
    val l = state.listing(p)
    val st = l?.status
    val mine = st?.let { shelf.rows(it.accounts) } ?: emptyList()
    val rows = mine.filter { AccountRef(p.pid, it.id) in kept }
    if (Overview.skipped(l, mine, shelf.tool)) return
    val listed = l != null && !l.gone && st != null && !st.off && st.accounts.isNotEmpty()
    val compact = state.accountLayout == AccountLayout.Compact
    val cards = listed && !compact
    pageItem("m " + p.pid, top = 24.dp) {
        // 和第一行卡片隔开的那一点算在这一项里：「⋯」的波纹比标题那一行高，这一项留的那一张不把它切掉
        Column(Modifier.padding(bottom = if (cards) 10.dp else 0.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            // 那台电脑让这台手机远程管理时：刷新用量、统计折合金额、调整这个工具的账号的顺序、恢复默认别名、开关远程会话和状态栏里的本次金额
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                MachineTitle(p, state.teamTier(p.team, p), Modifier.weight(1f))
                if (state.manageable(p)) Box(Modifier.headerSlot()) { MachineMenu(model, state, p, reorderTool = shelf.tool) }
            }
            when {
                l == null -> Querying()
                l.gone -> {
                    PageNote("对方已取消配对，需要重新配对才能继续使用。", Glyph.Info)
                    SmallButton("移除", onClick = { model.unpair(p) }, color = palette.red)
                }
                else -> {
                    l.failure?.let { PageNote(Texts.listFailure(it.code), Glyph.Warning, palette.orange) }
                    when {
                        st == null -> if (l.failure == null) {
                            PageNote(
                                if (l.statusServed) "电脑还没上传账号状态：把电脑上的 cca 更新到最新版并查询一次用量后就会显示。"
                                else "这台电脑使用的服务器还不支持在手机上查看账号，需要管理员更新服务器。",
                                Glyph.Clock,
                            )
                        }
                        st.off -> PageNote("电脑已不允许这台手机接入，账号也不再显示。", Glyph.Hand)
                        st.accounts.isEmpty() -> {
                            Problems(st, null)
                            MachineRisk(model, state, p, st, now)
                            PageNote("电脑上没有可以显示的账号（只显示经同一台服务器中转的账号）。", Glyph.PersonQuestion)
                        }
                        else -> {
                            Problems(st, shelf.tool)
                            MachineRisk(model, state, p, st, now)
                            if (compact && rows.isNotEmpty()) DeskRows(model, p, rows, now)
                        }
                    }
                }
            }
        }
    }
    if (cards) {
        rows.chunked(columns).forEachIndexed { i, chunk ->
            pageItem("c " + p.pid + " " + i, top = if (i == 0) 0.dp else 12.dp, type = "cards", moving = true) {
                DeskCardRow(model, p, chunk, columns, now, animate)
            }
        }
    }
    if (st != null && !st.off) {
        pageItem("f " + p.pid, top = 10.dp) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (listed && mine.size > rows.size) {
                    Text(Texts.accountsElsewhere(mine.size - rows.size, rows.isEmpty()), style = Type.footnote, color = palette.secondary)
                }
                if (listed && st.more > 0) {
                    Text("另有 " + st.more + " 个账号未显示（每台电脑最多显示 " + HostStatus.maxAccounts + " 个）", style = Type.footnote, color = palette.secondary)
                }
                Text(Overview.uploaded(maxOf(now - st.putAt, 0.0)), style = Type.footnote.copy(fontFeatureSettings = Type.digits), color = palette.secondary)
            }
        }
    }
}

/**
 * 那台电脑上的 cca 有新版本（Mac App 页顶最上面那一条）、cca 报的问题（Mac App 页顶的提示条：账号表校验不过、文件读不了是红的，共享设置有问题、
 * 后台刷新用量要同意 / 没查成、内置代理停了、私有版收不到更新是橙的）：问题只列不分工具的和正在看的这个工具的（Overview.relevantProblems）
 */
@Composable
private fun Problems(st: HostStatus, tool: String?) {
    st.update?.let { PageNote(Texts.hostUpdate(it), Glyph.Download, palette.accent) }
    for (p in Overview.relevantProblems(st, tool)) {
        val (glyph, red) = Overview.problemLook(p.code)
        PageNote(Texts.hostProblem(p), glyph, if (red) palette.red else palette.orange)
    }
}

/**
 * 去一台电脑的账号风控（RiskPage）的那一行（Mac App 侧栏的「账号风控」那一行：底下只有五个位置，放在这台电脑的账号前面，不用往下滚）：
 * 图标、几条封号记录，右边是几个账号要留意、几个建议停一停。没放上来风险检测、触发 SafeGuard 的次数，也没有 Claude 墓碑的电脑没有这一行
 */
@Composable
private fun MachineRisk(model: AppModel, state: AppState, peer: Peer, host: HostStatus, now: Double) {
    if (!state.canOpenRisk(peer)) return
    val p = palette
    val tombs = host.risk?.activeTombstones ?: 0
    EntryTile(hint = "打开这台电脑的账号风控", onClick = { model.openRisk(peer) }) {
        val words = @Composable {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(Texts.riskTitle, style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = p.primary)
                Text(Texts.riskEntry(tombs, state.riskModes(peer)), style = Type.caption, color = p.secondary)
            }
        }
        val tag = @Composable {
            Texts.riskEntryTag(host.riskHigh, host.safeguardPaused(now), tombs)?.let { (text, urgent) -> Tag(text, color = if (urgent) p.red else p.orange) }
        }
        RiskMark()
        // 字很大、一行放不下时标签放到下面
        FirstThatFits(
            Modifier.weight(1f),
            {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    words()
                    Spacer(Modifier.weight(1f))
                    tag()
                }
            },
            {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    words()
                    tag()
                }
            },
        )
    }
}

/** 点一个账号：推进「总览」这一栏，打开它的那一页 */
private fun AppModel.openDesk(p: Peer, a: AccountStatus) = push(AppTab.Overview, PageRoute.Account(AccountRef(p.pid, a.id)))

/** 一行卡片：一样宽、一样高（iPhone 的 LazyVGrid 里同一行的一样高） */
@Composable
private fun DeskCardRow(model: AppModel, p: Peer, chunk: List<AccountStatus>, columns: Int, now: Double, animate: Boolean) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val w = (maxWidth - 12.dp * (columns - 1)) / columns
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            for (a in chunk) key(a.id) { DeskCard(model, p, a, now, animate, w, Modifier.width(w).fillMaxHeight()) }
        }
    }
}

/**
 * 一个账号的卡片（Mac App 总览的 DeskCard）：插画、名字和套餐（第三方 API 账号是它的模型）、现在怎么样、5 小时和本周的小条，下面是上次模型
 * 检测的结论（DeskCheckMark）。整张卡片点了进这个账号的那一页。
 * 插画的左上角是在用什么（桌面 App、命令行里几个会话），右上角是头条之外的小事（额度即将用完、纯净度偏低、可能泄露是
 * 橙色的叹号，没装桌面 App、没检测过出口是灰色的提示），左下角是还能重置几次额度和最早什么时候过期，右下角是建议先用
 */
@Composable
private fun DeskCard(model: AppModel, peer: Peer, a: AccountStatus, now: Double, animate: Boolean, width: Dp, modifier: Modifier) {
    val m = AccountMood(a, now)
    val shape = RoundedCornerShape(18.dp)
    Column(
        modifier.clip(shape).background(palette.tile)
            .clickable(onClickLabel = "打开这个账号的页面", role = Role.Button) { model.openDesk(peer, a) }
            .clearAndSetSemantics { contentDescription = deskLabel(a, m, now) }
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box {
            DeskScene(a, DeskLook(a, m), animate, now, width - 20.dp)
            Box(Modifier.align(Alignment.TopStart).keptLayer()) { DeskWorkMark(a, m, MarkPlace.Scene) }
            Box(Modifier.align(Alignment.TopEnd).keptLayer()) { DeskFlagMark(m, MarkPlace.Scene) }
            Box(Modifier.align(Alignment.BottomStart).keptLayer()) { DeskResetMark(a, now, MarkPlace.Scene) }
            Box(Modifier.align(Alignment.BottomEnd).keptLayer()) { DeskUseFirstMark(m, MarkPlace.Scene) }
        }
        Column(Modifier.keptLayer(), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            DeskNameLine(a)
            // 灰字（和 Mac 一样：颜色只在前面的小记号上）；快用完了、建议先用是插画角上的标记
            MoodText(m, now, mark = null)
            a.usage?.let { u -> if (MiniUsage.rows(u, now).isNotEmpty()) MiniUsage(u, now) }
            DeskRiskMark(m.riskGlance)
            DeskSafeguardMark(m.safeguardUntil, now)
            DeskCheckMark(m.checked)
        }
    }
}

/** 紧凑的样子：一块底色上的几行（Mac App 紧凑的总览） */
@Composable
private fun DeskRows(model: AppModel, p: Peer, rows: List<AccountStatus>, now: Double) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile)) {
        rows.forEachIndexed { i, a ->
            if (i > 0) RowDivider(DeskRow.dividerInset)
            key(a.id) { DeskRow(model, p, a, now) }
        }
    }
}

/**
 * 紧凑的总览里的一个账号（Mac App 的 DeskRow）：头像（在用时右下角有绿点）、名字和套餐、现在怎么样（和卡片上同一句），卡片插画角上的那几样
 * （在用什么、头条之外的小标记、还能重置几次、建议先用）有的话在下面一行，再下面是上次模型检测的结论（DeskCheckMark），右边是 5 小时、
 * 本周的小条。整行点了进这个账号的那一页
 */
@Composable
private fun DeskRow(model: AppModel, p: Peer, a: AccountStatus, now: Double) {
    val m = AccountMood(a, now)
    val used = a.usage?.takeIf { MiniUsage.rows(it, now).isNotEmpty() }
    Box(
        Modifier.fillMaxWidth()
            .clickable(onClickLabel = "打开这个账号的页面", role = Role.Button) { model.openDesk(p, a) }
            .clearAndSetSemantics { contentDescription = deskLabel(a, m, now) }
            .padding(horizontal = DeskRow.inset, vertical = 10.dp),
    ) {
        // 字调大以后，用量的小条放到那几句的下面
        RoomFor(98.dp, if (used == null) 0.dp else 165.dp) { tall ->
            Row(verticalAlignment = if (tall) Alignment.Top else Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                AccountAvatar(a, DeskRow.avatar)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    DeskRowWords(a, m, now)
                    if (tall && used != null) Box(Modifier.padding(start = DeskRow.mark + DeskRow.markGap, top = 2.dp)) { MiniUsage(used, now) }
                }
                if (!tall && used != null) MiniUsage(used, now)
            }
        }
    }
}

/** 紧凑的一行里的字：名字和套餐、现在怎么样、那几样小标记和几句结论 */
@Composable
private fun DeskRowWords(a: AccountStatus, m: AccountMood, now: Double) {
    val marked = (m.busy && (a.appOpen || a.cliSessions > 0)) || m.flags.isNotEmpty() || m.useFirst != null ||
        (a.usage?.resetCredits?.availableCount ?: 0L) > 0
    DeskNameLine(a, packed = true)
    // 记号占着固定的宽，空闲时没有记号也占着（各行的那一句从同一处开始）
    MoodText(m, now, mark = DeskRow.mark)
    if (marked) {
        TagLine(Modifier.padding(start = DeskRow.mark + DeskRow.markGap), spacing = 8.dp) {
            DeskWorkMark(a, m, MarkPlace.Inline)
            DeskFlagMark(m, MarkPlace.Inline)
            DeskResetMark(a, now, MarkPlace.Inline)
            DeskUseFirstMark(m, MarkPlace.Inline)
        }
    }
    DeskRiskMark(m.riskGlance, Modifier.padding(start = DeskRow.mark + DeskRow.markGap))
    DeskSafeguardMark(m.safeguardUntil, now, Modifier.padding(start = DeskRow.mark + DeskRow.markGap))
    DeskCheckMark(m.checked, Modifier.padding(start = DeskRow.mark + DeskRow.markGap))
}

private object DeskRow {
    /** 头像的大小、行的左右内边距：行之间的分隔线从名字那里开始 */
    val avatar = 34.dp
    val inset = 14.dp
    val dividerInset = inset + avatar + 12.dp

    /** 那一句前面的记号占多宽、和那一句隔多远：下面一行的小标记跟那一句的字对齐 */
    val mark = 10.dp
    val markGap = 5.dp
}

/** 名字和套餐（第三方 API 账号是它的模型）：放不下套餐的徽章时只放档位的小徽记。packed：紧凑的一行里套餐紧跟在名字后面（卡片上靠右） */
@Composable
private fun DeskNameLine(a: AccountStatus, packed: Boolean = false) {
    val plan = @Composable {
        if (a.isAPI) {
            Text(a.model ?: "第三方 API", style = Type.caption, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
        } else if (a.plan.isNotEmpty()) {
            PlanBadge(a.plan, a.tier)
        }
    }
    if (bigText()) {
        // 字调大以后放不下的换到下一行，都写全。卡片先要知道多高（一行的几张一样高），TagLine 答不准，用 BelowIfTight
        if (packed) {
            TagLine(Modifier.fillMaxWidth()) { name ->
                DeskName(a, name)
                plan()
            }
        } else {
            BelowIfTight(spacing = 6.dp, below = 4.dp, left = { DeskName(a, Modifier) }) { plan() }
        }
        return
    }
    FirstThatFits(
        Modifier.fillMaxWidth(),
        {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                DeskName(a, Modifier.weight(1f, fill = !packed))
                plan()
            }
        },
        {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                DeskName(a, Modifier.weight(1f, fill = !packed))
                if (!a.isAPI && a.tier in AccountShelf.knownTiers) TierMark(a.tier, 10.dp)
            }
        },
    )
}

@Composable
private fun DeskName(a: AccountStatus, modifier: Modifier) {
    Text(
        Texts.nonEmpty(a.name) ?: "账号",
        style = Type.callout.copy(fontWeight = FontWeight.SemiBold),
        color = palette.primary,
        maxLines = oneLine(),
        overflow = middleCut(),
        modifier = modifier,
    )
}

/** 现在怎么样那一句（最多两行）和前面的小记号；mark：记号占多宽（紧凑的一行：没有记号也占着），null：有记号才占 */
@Composable
private fun MoodText(m: AccountMood, now: Double, mark: Dp?) {
    val line = with(LocalDensity.current) { Type.caption.lineHeight.toDp() }
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        if (mark != null || DeskMoodMark.shows(m)) {
            Box(Modifier.height(line).then(if (mark != null) Modifier.width(mark) else Modifier), contentAlignment = Alignment.Center) { DeskMoodMark(m) }
        }
        Text(Texts.mood(m, now), style = Type.caption, color = palette.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis)
    }
}

/** 高危风控警示（AccountMood.riskGlance：仅高风险 ≥ 70、封禁、疑似封禁或处于高危关联簇的官方账号展示；低中风险不占空间） */
@Composable
private fun DeskRiskMark(glance: String?, modifier: Modifier = Modifier) {
    if (glance == null) return
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        GlyphIcon(Glyph.LockShield, tint = palette.red, size = 12.dp)
        Text(glance, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = palette.red, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
    }
}

/** 触发了 SafeGuard、正建议停一停的（AccountMood.safeguardUntil；iPhone 的 DeskSafeguardMark）：「触发 SafeGuard，建议停到 16:00」。过了就没有 */
@Composable
private fun DeskSafeguardMark(until: Double?, now: Double, modifier: Modifier = Modifier) {
    if (until == null) return
    val line = with(LocalDensity.current) { Type.caption.lineHeight.toDp() }
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(Modifier.height(line), contentAlignment = Alignment.Center) { MoodDot(palette.orange) }
        Text(Texts.safeguardGlance(until, now), style = Type.caption, color = palette.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis)
    }
}

/**
 * 上次模型检测的结论（AccountMood.checked：比出了结论的系列，登录有问题时没有；iPhone 的 DeskCheckMark）：一个系列一句「Fable 正常 92%」，
 * 前面的小圆点是结论的颜色（Palette.fingerprint：正常绿、疑似降智红、和要的不一样橙；字照旧是灰的，颜色只在圆点上）。卡片上在用量下面、
 * 紧凑的一行里在状态下面：几个系列排成一行，放不下时一个系列一行。细节（像什么、阈值、什么时候在哪台设备上检测的）在账号页里
 */
@Composable
private fun DeskCheckMark(models: List<AccountFingerprint.Model>, modifier: Modifier = Modifier) {
    if (models.isEmpty()) return
    FirstThatFits(
        modifier,
        { Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) { for (m in models) DeskCheckItem(m) } },
        { Column(verticalArrangement = Arrangement.spacedBy(2.dp)) { for (m in models) DeskCheckItem(m) } },
    )
}

@Composable
private fun DeskCheckItem(m: AccountFingerprint.Model) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        MoodDot(palette.fingerprint(m.shownVerdict))
        Text(Texts.fingerprintGlance(m), style = Type.caption, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
    }
}

/**
 * 状态前面的小记号（和 Mac App 的一样）：颜色只表达状态（在用是绿点；在用、又有问题时是问题的记号）；账号不符、登录失效、节点选错了
 * 是橙点，端口连不上、出口有问题是红点，未登录是灰点，额度用完是灰色的月亮，空闲不画
 */
@Composable
private fun DeskMoodMark(m: AccountMood) {
    val p = palette
    when (m.trouble) {
        is AccountTrouble.UsedUp -> GlyphIcon(Glyph.MoonZzz, tint = p.secondary, size = 11.dp)
        AccountTrouble.LoggedOut -> MoodDot(SystemGray)
        AccountTrouble.WrongAccount, AccountTrouble.Expired, AccountTrouble.WrongNode -> MoodDot(p.orange)
        is AccountTrouble.Exit, AccountTrouble.PortClosed -> MoodDot(p.red)
        null -> if (m.busy) MoodDot(p.green)
    }
}

private object DeskMoodMark {
    fun shows(m: AccountMood): Boolean = m.trouble != null || m.busy
}

@Composable
private fun MoodDot(c: Color) = Box(Modifier.size(6.dp).background(c, CircleShape))

/** 卡片插画角上的几样小标记画在哪：插画的角上（小胶囊），还是紧凑的一行里（不带底的灰字） */
private enum class MarkPlace { Scene, Inline }

/** 插画角上的小胶囊（文字灰色，不抢插画：颜色只表达状态）；紧凑的一行里是不带底的灰字（不为装饰画框） */
@Composable
private fun MarkRow(place: MarkPlace, gap: Dp = 3.dp, content: @Composable RowScope.() -> Unit) {
    val p = palette
    val scene = place == MarkPlace.Scene
    val style = Type.caption2.copy(fontWeight = if (scene) FontWeight.SemiBold else FontWeight.Medium, color = p.secondary, fontFeatureSettings = Type.digits)
    val shape = CircleShape
    val m = if (scene) {
        Modifier.padding(4.dp).background(p.page.copy(alpha = 0.85f), shape).border(0.5.dp, p.hairline, shape).padding(horizontal = 6.dp, vertical = 2.dp)
    } else {
        Modifier
    }
    CompositionLocalProvider(LocalTextStyle provides style, LocalContentColor provides p.secondary) {
        Row(m, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(gap), content = content)
    }
}

/** 左上角：在用什么（桌面 App、命令行里几个会话） */
@Composable
private fun DeskWorkMark(a: AccountStatus, m: AccountMood, place: MarkPlace) {
    if (!m.busy || !(a.appOpen || a.cliSessions > 0)) return
    MarkRow(place, gap = 4.dp) {
        if (a.appOpen) GlyphIcon(Glyph.Window, size = 11.dp)
        if (a.cliSessions > 0) {
            GlyphIcon(Glyph.Terminal, size = 11.dp)
            if (a.cliSessions > 1) Text(a.cliSessions.toString(), maxLines = 1)
        }
    }
}

/** 右上角：头条之外还要提一句的（额度快用完、泄露、纯净度低是橙色的叹号；没装 App、没检测过只是灰色的提示：和 Mac App 的 DeskFlagMark 一样） */
@Composable
private fun DeskFlagMark(m: AccountMood, place: MarkPlace) {
    if (m.flags.isEmpty()) return
    val p = palette
    val warn = m.flags.any { it.warns }
    val glyph = if (warn) Glyph.ExclamationFill else Glyph.Info
    val tint = if (warn) p.orange else p.secondary
    when (place) {
        MarkPlace.Scene -> Box(Modifier.padding(4.dp).background(p.page, CircleShape).padding(1.dp)) { GlyphIcon(glyph, tint = tint, size = 16.dp) }
        MarkPlace.Inline -> GlyphIcon(glyph, tint = tint, size = 12.dp)
    }
}

/** 左下角：还能重置几次额度，一张小票一次（太多了写 +N），旁边是最早什么时候过期（和 Mac App 一样） */
@Composable
private fun DeskResetMark(a: AccountStatus, now: Double, place: MarkPlace) {
    val rc = a.usage?.resetCredits ?: return
    val n = rc.availableCount ?: return
    if (n <= 0) return
    val drawn = minOf(n, 5L)
    MarkRow(place) {
        repeat(drawn.toInt()) { GlyphIcon(Glyph.TicketFill, size = 11.dp) }
        if (n > drawn) Text("+" + (n - drawn), maxLines = 1)
        rc.nextExpiresEpoch?.let { Text(Texts.expiryText(it, now), maxLines = oneLine(2), modifier = Modifier.padding(start = 2.dp)) }
    }
}

/** 右下角：本周额度快重置了、还剩不少，建议先用（沙漏是强调色：提示，不是警告） */
@Composable
private fun DeskUseFirstMark(m: AccountMood, place: MarkPlace) {
    if (m.useFirst == null) return
    MarkRow(place) {
        GlyphIcon(Glyph.Hourglass, tint = palette.accent, size = 11.dp)
        Text("建议先用", maxLines = 1)
    }
}
