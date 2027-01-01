// 「会话与评审」（iPhone 的 CostSessionsView，照 Mac App 的 CostSessionsPage；折合金额页上那一行点进来）：「用量」和「评审导图」，上面左边切换，记着
// 选的（AppState.sessionsMode）；电脑上的 cca 都没有并行评审时只有用量，不给切换。用量：各台电脑放上来的会话（cost.sessions：近 14 天、每台电脑每种工具
// 最多 20 个）按工具分组（Claude Code、Codex、Antigravity），各台电脑的放在一起、最后使用的在前（几台电脑时每一行写上是哪台的），标题是会话的内容简介；
// 「按金额」换成各台电脑按金额挑的 cost.sessions_by_usd（近 14 天金额最多的在前，记着选的）；每组先列 initial 个，「显示全部」列出全部。点一行展开：
// 起止时间、请求、token、模型、评审，和「续接」（SessionResumeRow）。评审导图在 ReviewMap.kt，会话的卡片上也能续接。正在运行的会话不在这里接入：
// 不叫「会话」，免得当成「远程会话」。会话只记在那台电脑上，不经 Team 同步；数字都是电脑上的 cca 算好的，这里只排版
package com.cca.remote.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostSession
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.CostSessionGroup
import com.cca.remote.model.CostSessionItem
import com.cca.remote.model.CostSessionOrder
import com.cca.remote.model.Pages
import com.cca.remote.model.PastSession
import com.cca.remote.model.SessionsMode
import com.cca.remote.model.Tip
import com.cca.remote.model.hostStatuses

@Composable
fun CostSessionsPage(model: AppModel, state: AppState, back: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val hostList = state.hostStatuses()
    // 电脑都没放上来按金额挑的那一份时照样按时间、不给选
    val offerUSD = Pages.costSessionsOfferUSD(hostList)
    // 电脑上的 cca 都没有并行评审时只有用量；折合金额都没放上来（关着）时只有导图
    val offerMap = Pages.reviewsOffered(hostList)
    val hasCost = hostList.any { it.second.cost != null }
    val map = offerMap && (state.sessionsMode == SessionsMode.Map || !hasCost)
    val found = Pages.costSessions(hostList, if (offerUSD) state.costSessionOrder else CostSessionOrder.Time)
    val machines = found.groups.flatMap { g -> g.items.map { it.peer.pid } }.toSet().size > 1
    // 展开了的会话（CostSessionItem.id）、列出全部的组（工具）；导图点开了的评审（ReviewMap.talkID）、列出全部
    var open by rememberSaveable { mutableStateOf(listOf<String>()) }
    var showAll by rememberSaveable { mutableStateOf(listOf<String>()) }
    var openReviews by rememberSaveable { mutableStateOf(listOf<String>()) }
    var allReviews by rememberSaveable { mutableStateOf(false) }
    // 演示模式截图（TestDriver 的 cost-sessions、review-map）：展开一个（用量是头一个按同系列估算的，没有就是头一个；导图是头一个会话的第一个评审），
    // 看细节和说明排得下
    LaunchedEffect(state.costSessionsOpenOne, found) {
        if (!state.costSessionsOpenOne) return@LaunchedEffect
        val all = found.groups.flatMap { it.items }
        val pick = all.firstOrNull { it.session.estimated } ?: all.firstOrNull() ?: return@LaunchedEffect
        model.setCostSessionsOpenOne(false)
        open = listOf(pick.id)
        Pages.reviews(hostList).items.firstOrNull()?.let { openReviews = listOf(ReviewMap.talkID(it, 0)) }
    }
    val guide by model.guide.state.collectAsState()
    PushedPage(model, state, Texts.costSessionsTitle, back) {
        pageItem("subtitle", top = 8.dp) {
            Text(
                if (map) Texts.reviewMapSubtitle else Texts.costSessionsSubtitle(hostList.mapNotNull { it.second.cost }, now),
                style = Type.callout,
                color = palette.secondary,
            )
        }
        // 左边「用量」「评审导图」，右边「按时间」「按金额」（有电脑放了按金额挑的那一份才有）：和 iPhone 一样另起一项（上下隔 22）。
        // 字放得很大、一行放不下时（iPhone 的分段按钮不跟着字变宽）上下两行
        val modes = offerMap && hasCost
        val orders = offerUSD && !map
        if (modes || orders) {
            pageItem("order", top = 22.dp) {
                val mode: @Composable () -> Unit = { if (modes) SessionsModePicker(state.sessionsMode) { model.setSessionsMode(it) } }
                val order: @Composable () -> Unit = { if (orders) CostSessionOrderPicker(state.costSessionOrder) { model.setCostSessionOrder(it) } }
                FirstThatFits(
                    Modifier.fillMaxWidth(),
                    {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            mode()
                            Spacer(Modifier.weight(1f))
                            order()
                        }
                    },
                    {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            mode()
                            order()
                        }
                    },
                )
            }
        }
        if (!map) tipItem(model, guide, Tip.CostSessions, Texts.costSessionsTip, top = 22.dp)
        if (state.fetchedAt == null && hostList.isEmpty()) {
            pageItem("querying", top = 22.dp) { Querying() }
            return@PushedPage
        }
        if (map) {
            reviewMapItems(
                model, state, hostList, guide, now, allReviews, openReviews,
                toggleAll = { allReviews = !allReviews },
                toggle = { id -> openReviews = if (id in openReviews) openReviews - id else openReviews + id },
            )
            pageItem("uploaded", top = 22.dp) { UploadedLine(state, now) }
            return@PushedPage
        }
        if (found.leftOut.isNotEmpty()) pageItem("left-out", top = 22.dp) { InfoLabel(Texts.costSessionsLeftOut(found.leftOut.map { it.name })) }
        if (found.partial.isNotEmpty()) pageItem("partial", top = 22.dp) { InfoLabel(Texts.costSessionsPartial(found.partial.map { it.name })) }
        if (found.groups.isEmpty()) {
            pageItem("empty", top = 22.dp) {
                Text(
                    if (hostList.any { it.second.cost != null }) Texts.costSessionsEmpty
                    else "电脑上的 cca 还没有上传折合金额：更新到最新版、统计一次后就会显示（电脑上关闭了折合金额时不显示）。",
                    style = Type.body,
                    color = palette.secondary,
                )
            }
        } else {
            for (g in found.groups) {
                pageItem("group " + g.tool, top = 22.dp) {
                    CostSessionGroupView(
                        model, state, g, machines, now, open, all = g.tool in showAll,
                        toggle = { id -> open = if (id in open) open - id else open + id },
                        toggleAll = { showAll = if (g.tool in showAll) showAll - g.tool else showAll + g.tool },
                    )
                }
            }
            pageItem("footnote", top = 22.dp) {
                Text(
                    Texts.costFootnote(found.groups.map { it.tool }, hostList.mapNotNull { it.second.cost?.pricesDate }.maxOrNull()),
                    style = Type.caption,
                    color = palette.secondary,
                )
            }
        }
        pageItem("uploaded", top = 22.dp) { UploadedLine(state, now) }
    }
}

/** 「用量」「评审导图」（Mac App 的 SessionsViewPicker；AppState.sessionsMode） */
@Composable
private fun SessionsModePicker(mode: SessionsMode, onChange: (SessionsMode) -> Unit) =
    SegmentedChoice(listOf(SessionsMode.Usage to Texts.sessionsViewUsage, SessionsMode.Map to Texts.sessionsViewMap), mode, "看哪一样", onChange = onChange)

/** 会话用量的「按时间」「按金额」（Mac App 的 CostSessionOrderPicker；AppState.costSessionOrder）：样子同折合金额页的「周」「日」 */
@Composable
private fun CostSessionOrderPicker(order: CostSessionOrder, onChange: (CostSessionOrder) -> Unit) =
    SegmentedChoice(listOf(CostSessionOrder.Time to "按时间", CostSessionOrder.Usd to "按金额"), order, "会话的排序", onChange = onChange)

object CostSessions {
    /** 每组先列几个（Mac 是 8 个；手机窄，同 iPhone 一样先列 5 个） */
    const val initial = 5

    /** 展开以后的几行：左边说明、右边电脑给的数 */
    fun detailLines(s: HostSession, now: Double): List<Pair<String, String>> =
        listOf(
            "时间" to Texts.costSessionSpan(s, now),
            "请求" to Texts.costSessionRequests(s),
            "token" to Texts.costSessionTokens(s),
            "模型" to Texts.costSessionModels(s),
            "评审" to s.reviewed?.let { Texts.reviewedHelp(it) },
            "评审的会话" to Texts.costSessionReviewOf(s),
        ).mapNotNull { (k, v) -> v?.let { k to it } }
}

/** 一种工具的会话：标题是工具的名字（同折合金额页的分组），一块底色上的几行，先列 initial 个 */
@Composable
private fun CostSessionGroupView(
    model: AppModel,
    state: AppState,
    g: CostSessionGroup,
    machines: Boolean,
    now: Double,
    open: List<String>,
    all: Boolean,
    toggle: (String) -> Unit,
    toggleAll: () -> Unit,
) {
    val shown = if (all) g.items else g.items.take(CostSessions.initial)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        StatsTile(Texts.cliProduct(g.tool) ?: g.tool, top = 0.dp) {
            shown.forEachIndexed { i, x ->
                // 先后变了，开着的菜单跟着它那个会话走
                key(x.id) {
                    if (i > 0) RowDivider(StatsColumns.inset + StatsColumns.lead)
                    CostSessionRow(model, state, x, machines, now, x.id in open) { toggle(x.id) }
                }
            }
        }
        if (g.items.size > CostSessions.initial) {
            Text(
                if (all) "收起" else "显示全部 " + g.items.size + " 个会话",
                style = Type.callout,
                color = palette.accent,
                modifier = Modifier.clickable(role = Role.Button, onClick = toggleAll).padding(vertical = 6.dp),
            )
        }
    }
}

/**
 * 一个会话一行（Mac App 的 CostSessionRow）：左边是账号的头像（认不出是哪个账号的、没放上来的是一个问号），标题是内容简介（长的折成两行；以前的
 * cca 没有，写用过的账号），下面一行小字是哪台电脑（几台电脑时）、用过的账号、目录（是哪个工具看组的标题），评审过的再有一个小标记；右边是金额，
 * 下面是最后使用的时间。点了展开 / 收起细节：时间、请求、token、模型、评审和几句说明，能续接的有「续接」（那台电脑上的 cca 是 4.2.6、4.2.7、还没让这台手机续接的，说更新就能）
 */
@Composable
private fun CostSessionRow(model: AppModel, state: AppState, item: CostSessionItem, machines: Boolean, now: Double, open: Boolean, toggle: () -> Unit) {
    val p = palette
    val s = item.session
    val title = Texts.costSessionTitle(item)
    val lines = CostSessions.detailLines(s, now)
    // Codex 的自动审查用的模型（那台电脑的 cost_review 给的）
    val notes = Texts.costSessionNotes(s, item.review)
    val spoken = buildList {
        add(Texts.costSessionSummary(item, now, machines))
        if (open) {
            addAll(lines.map { (k, v) -> k + " " + v })
            addAll(notes)
        }
    }.joinToString("；")
    // 折合多少、什么时候最后用过。一周以前的只写日期（几点在展开以后的「时间」里）：右边这一列窄些，左边的目录才排得下
    val money: @Composable () -> Unit = {
        Text(
            Texts.costSessionMoney(s),
            style = Type.callout.copy(fontFeatureSettings = Type.digits),
            fontWeight = FontWeight.SemiBold,
            color = p.primary,
            maxLines = oneLine(2),
        )
        Text(Texts.pastTime(s.lastEpoch, now), style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary, maxLines = oneLine(2))
    }
    Column(Modifier.fillMaxWidth().animateContentSize()) {
        // 字调大以后，金额和时间写到标题下面
        RoomFor(82.dp, 190.dp) { tall ->
            Row(
                Modifier.fillMaxWidth()
                    .clickable(onClickLabel = if (open) "收起这个会话的细节" else "展开这个会话的细节", role = Role.Button, onClick = toggle)
                    .clearAndSetSemantics {
                        contentDescription = title
                        stateDescription = spoken
                    }
                    .padding(horizontal = StatsColumns.inset, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                // 不画在用的绿点：说的是这个会话，不是账号现在在不在用
                item.account?.let { AccountAvatar(it, StatsColumns.avatar, dot = false) } ?: QuestionAvatar()
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(
                        title, style = Type.body, fontWeight = FontWeight.Medium, color = if (title == Texts.sessionUntitled) p.secondary else p.primary,
                        maxLines = twoLines(), overflow = TextOverflow.Ellipsis,
                    )
                    val line = Texts.costSessionLine(item, machines)
                    if (line.isNotEmpty()) Text(line, style = Type.caption, color = p.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis)
                    s.reviewed?.let { Box(Modifier.padding(top = 2.dp)) { Tag(Texts.reviewedMark(it), color = p.review(it.last)) } }
                    if (tall) {
                        FlowRow(
                            Modifier.padding(top = 2.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), itemVerticalAlignment = Alignment.CenterVertically,
                        ) { money() }
                    }
                }
                if (!tall) Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(3.dp)) { money() }
                GlyphIcon(Glyph.Chevron, tint = p.tertiary, size = 14.dp, modifier = Modifier.rotate(if (open) 90f else 0f))
            }
        }
        if (open) {
            Column(
                Modifier.fillMaxWidth().padding(start = StatsColumns.inset + StatsColumns.lead, end = StatsColumns.inset, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                // 细节读屏在上面那一行里一起念了；点它照样收起
                Column(
                    Modifier.fillMaxWidth().clickable(onClick = toggle).clearAndSetSemantics {},
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    // 字大到一行只有几个字时，说明写在数的上面
                    val above = fewWords()
                    FigureGrid(
                        lines.flatMap { (k, v) ->
                            val cells = listOf<@Composable () -> Unit>(
                                { Text(k, style = Type.caption, color = p.secondary) },
                                { Text(v, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.primary) },
                            )
                            if (above) cells.map { listOf(it) } else listOf(cells)
                        },
                        gap = 10.dp,
                        lineGap = 5.dp,
                    )
                    for (n in notes) InfoLabel(n)
                }
                val again = s.resume
                if (again != null) {
                    SessionResumeRow(model, state, PastSession(item.peer, s.tool, again, s.topic, s.dir))
                } else if (SessionResume.ask(state, item)) {
                    Text(Texts.resumeAsk, style = Type.caption, color = p.secondary)
                }
            }
        }
    }
}

// ---- 续接

/** 续接的菜单在哪一层（iPhone 上是子菜单）：最上面那一层、「换个账号续接」、「带并行评审续接」 */
enum class ResumePage { Top, Others, Review }

object SessionResume {
    /**
     * 那台电脑上的 cca 是 4.2.6、4.2.7，还没让这台手机续接（这台能操作它：更新以后就能）：展开的会话下面说一句（Texts.resumeAsk）；评审自己的对话
     * 续接不了，不说
     */
    fun ask(state: AppState, item: CostSessionItem): Boolean {
        val host = state.status(item.peer) ?: return false
        return host.resumeLaunch && !host.canResume && host.allow == "control" && item.session.reviewOf == null
    }

    /** 有没有别的可选 */
    fun offered(state: AppState, past: PastSession, mine: AccountStatus?): Boolean =
        state.resumeAccounts(past).isNotEmpty() || (mine != null && state.resumeReviewer(past) != null)

    /** 按钮下面的一句：电脑收不到请求，或者原来的账号用不了 */
    fun note(state: AppState, past: PastSession, mine: AccountStatus?): String? =
        when {
            state.resumer(past.peer)?.usable != true -> Texts.resumeAsleep
            mine != null -> mine.whyCLI?.let { Texts.canWhy(it, mine.tool) }
            state.resumeAccounts(past).isEmpty() -> Texts.resumeNoAccount(past.tool)
            else -> Texts.resumeWhy
        }

    /** 菜单里一个账号下面那一行小字：现在怎么样，用不了的说为什么 */
    fun mood(a: AccountStatus, now: Double): String =
        a.whyCLI?.let { Texts.canWhy(it, a.tool) } ?: ((if (a.isAPI) "第三方 API · " else "") + moodLineText(AccountMood(a, now), now))
}

/**
 * 展开的会话下面的两个按钮（iPhone 的 SessionResumeRow）：「续接」用它原来的账号，「换个账号续接」挑别的；原来的账号在这里用不了的只有「选一个账号
 * 续接」和一句为什么。请电脑的启动器接着它（AppModel.startResume），起来了打开它的终端。定时任务一次运行的详情（ScheduleViews.kt）也用它
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SessionResumeRow(model: AppModel, state: AppState, past: PastSession) {
    val mine = state.resumeAccount(past)
    val working = state.resuming[past.peer.pid] == past.resume.id
    val note = SessionResume.note(state, past, mine)
    // 正在等电脑回话时也点不了：读屏说为什么
    val blocked = if (state.resumeReady(past)) null else note ?: Texts.resuming
    val menu = remember { ResumeMenuState() }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        // 菜单照这一排的左边摆：照第二个按钮的话往右放不下，会被推到贴着屏幕的边
        Box {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (mine != null) {
                    ManageAction(
                        Texts.resume, Texts.resuming, Glyph.Terminal, busy = working, blocked = blocked ?: note,
                        hint = "用原来的账号 " + mine.name + " 在电脑上接着这个会话",
                    ) { model.startResume(past) }
                }
                if (SessionResume.offered(state, past, mine)) {
                    val title = if (mine == null) Texts.resumePick else Texts.resumeOther
                    ManageAction(title, Texts.resuming, Glyph.People, busy = working && mine == null, blocked = blocked) { menu.show() }
                }
            }
            ResumeItems(model, state, past, mine, menu, blocked)
        }
        note?.let { Text(it, style = Type.caption, color = palette.secondary) }
    }
}

/** 续接的菜单开着没有、在哪一层；打开时从最上面那一层开始 */
private class ResumeMenuState {
    var open by mutableStateOf(false)
    var at by mutableStateOf(ResumePage.Top)

    fun show() {
        at = ResumePage.Top
        open = true
    }
}

/** 导图卡片上的「续接」（iPhone 的 ReviewTree.resumeMenu）：一个菜单，用原来的账号、换一个、带并行评审；请不了的也点得开，菜单里说为什么 */
@Composable
fun ResumeMenu(model: AppModel, state: AppState, past: PastSession, mine: AccountStatus?, busy: Boolean, blocked: String?, hint: String) {
    val menu = remember { ResumeMenuState() }
    Box {
        ManageAction(Texts.resume, Texts.resuming, Glyph.Terminal, busy = busy, blocked = null, hint = hint) { menu.show() }
        ResumeItems(model, state, past, mine, menu, blocked, whole = true)
    }
}

/**
 * 续接的菜单（用量里「换个账号续接」、导图卡片上的「续接」共用；iPhone 的 SessionResumeItems），照它外面那个 Box 摆：那台电脑上这种工具别的账号，
 * 名字下面写着现在怎么样；那台电脑上选好了由谁评审的另有「带并行评审续接」，里面原来的账号也有。whole：头一项是用原来的账号续接（导图上只有这一个
 * 菜单），这时请不了的原因写在菜单最上面
 */
@Composable
private fun ResumeItems(
    model: AppModel,
    state: AppState,
    past: PastSession,
    mine: AccountStatus?,
    menu: ResumeMenuState,
    blocked: String?,
    whole: Boolean = false,
) {
    DropdownMenu(menu.open, onDismissRequest = { menu.open = false }) {
        val now by rememberNow(state.fetchedAt)
        val others = state.resumeAccounts(past)
        val by = state.resumeReviewer(past)
        val ok = blocked == null
        fun go(a: AccountStatus?, review: Boolean) {
            menu.open = false
            model.startResume(past, a, review)
        }
        @Composable
        fun account(a: AccountStatus, name: String, review: Boolean) {
            MenuRow(name, Glyph.PersonCircle, sub = SessionResume.mood(a, now), enabled = ok && a.whyCLI == null) {
                go(a.takeIf { it.id != past.resume.account }, review)
            }
        }
        @Composable
        fun line(text: String) =
            DropdownMenuItem(
                text = { Text(text, style = Type.footnote, color = palette.secondary) },
                onClick = {},
                enabled = false,
                modifier = Modifier.widthIn(max = 280.dp),
            )
        when (menu.at) {
            ResumePage.Top -> {
                if (whole) (blocked ?: SessionResume.note(state, past, mine))?.let { line(it) }
                if (whole && mine != null) {
                    account(mine, Texts.resumeWith(mine.name), review = false)
                    if (others.isNotEmpty()) MenuRow(Texts.resumeOther, Glyph.People, more = true, enabled = ok) { menu.at = ResumePage.Others }
                } else {
                    for (a in others) account(a, a.name, review = false)
                }
                if (by != null && (mine != null || others.isNotEmpty())) {
                    MenuRow(Texts.resumeReview, Glyph.CheckCircle, sub = Texts.resumeReviewNote(by), more = true, enabled = ok) { menu.at = ResumePage.Review }
                }
            }
            ResumePage.Others -> {
                MenuRow(Texts.resumeOther, Glyph.Back) { menu.at = ResumePage.Top }
                for (a in others) account(a, a.name, review = false)
            }
            ResumePage.Review -> {
                MenuRow(Texts.resumeReview, Glyph.Back) { menu.at = ResumePage.Top }
                if (mine != null) account(mine, mine.name, review = true)
                for (a in others) account(a, a.name, review = true)
            }
        }
    }
}
