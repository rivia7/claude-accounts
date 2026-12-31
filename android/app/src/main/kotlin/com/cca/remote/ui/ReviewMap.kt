// 「会话与评审」页的「评审导图」（iPhone 的 Views/ReviewMap.swift，照 Mac App 的 ReviewMapContent；各台电脑放上来的 reviews，:kit 的 Review.kt）：提示卡片
// 下面是「并行评审怎么用」，再下面是各台电脑现在请谁评审、用什么模型（三种工具的会话各一句；让这台手机远程管理的能就地换），下面一个会话一棵（Claude Code、
// Codex、Antigravity 的会话都有）：会话在上面，请过的评审缩进在下面、用线连着（手机窄，Mac 上是左右两栏）。圆点是最后几次的结果；手机上没有鼠标指着看，
// 点评审的卡片展开，写着各是什么时候、有几条。那台电脑让这台手机续接的，会话的卡片上有「续接」（CostSessions.kt 的 ResumeMenu）。并行评审的菜单
// （ReviewerMenu）也在这里：「⋯」里的「并行评审」（ManageViews.kt 的 MachineMenu）和导图顶上的「更换」用同一份
package com.cca.remote.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostReview
import com.cca.remote.kit.HostReviewTalk
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostReviewerKnobs
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ReviewResult
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.reviewerBlocks
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.Guide
import com.cca.remote.model.Pages
import com.cca.remote.model.PastSession
import com.cca.remote.model.ReviewedItem
import com.cca.remote.model.Tip
import com.cca.remote.model.reviewerOn

/** 导图的几个算法（单元测试照它们查） */
object ReviewMap {
    /** 先列几个（Mac 是 12 个） */
    const val initial = 6

    /** 一个会话请过的第几个评审（点开了哪几个照它记） */
    fun talkID(item: ReviewedItem, i: Int): String = item.id + ":" + i

    /** 账号在那种工具的账号里找（被评审的会话、评审各是各的工具）；看不到的是 null */
    fun account(accounts: List<AccountStatus>, tool: String, id: String?): AccountStatus? =
        id?.let { i -> accounts.firstOrNull { it.id == i && it.tool == tool } }

    /** 最近评过的那个对话：从会话往下分出来的几条线里，它的那一条是实的，以前的淡一些 */
    fun latest(r: HostReview): Int? = r.by.indices.maxByOrNull { r.by[it].rounds.lastOrNull()?.atEpoch ?: 0.0 }

    /**
     * 会话那张卡片的第二行：哪台电脑（几台时），再是哪个程序（三种工具的会话都有）、用的账号、目录（目录里的「/」后面不断行，同 costSessionLine）
     */
    fun sessionLine(item: ReviewedItem, machine: String?): String {
        val dir = item.review.dir?.replace("/", "/" + Char(0x2060))
        return listOfNotNull(machine, Texts.reviewSessionLine(item.review, Texts.reviewAccountName(item.review, item.host.accounts), dir)).joinToString(" · ")
    }

    /**
     * 导图顶上一台电脑的那几句（iPhone 的 ReviewerLine.lines）：三种工具的会话各选一份的（宿主的 reviewers）一种一句，最后说只评启动时打开了的
     * （旧版的 cca 没有这一句），都没选的只说一句；更旧的只有 Claude Code 的会话那一句
     */
    fun reviewerLines(host: HostStatus): List<String> =
        when {
            host.reviewers.isEmpty() -> listOf(Texts.reviewerLine(host.reviewer ?: HostReviewer.Off, host.accounts, host.reviewerKnobs))
            !host.reviewerOn -> listOf(Texts.reviewerAllOff(host.reviewPerSession))
            else -> host.reviewers.map { Texts.reviewerLine(it.tool, it.reviewer, host.accounts, it.knobs) } +
                (if (host.reviewPerSession) listOf(Texts.reviewerWhen) else emptyList())
        }
}

/** 「评审导图」的几项（PushedPage 的内容里放）：all、open 是「显示全部」、点开了的评审（ReviewMap.talkID），记在页面里 */
fun LazyListScope.reviewMapItems(
    model: AppModel,
    state: AppState,
    hosts: List<Pair<Peer, HostStatus>>,
    guide: Guide.State,
    now: Double,
    all: Boolean,
    open: List<String>,
    toggleAll: () -> Unit,
    toggle: (String) -> Unit,
) {
    val found = Pages.reviews(hosts)
    val settings = Pages.reviewerHosts(hosts)
    val machines = found.items.map { it.peer.fp }.toSet().size > 1
    tipItem(model, guide, Tip.ReviewMap, Texts.reviewMapTip, top = 22.dp, title = "这张图怎么看")
    pageItem("review-guide", top = 22.dp) { ReviewGuide(model, open = state.reviewGuideOpen ?: found.items.isEmpty()) }
    if (settings.isNotEmpty()) {
        pageItem("reviewers", top = 22.dp) {
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile)) {
                settings.forEachIndexed { i, (p, st) ->
                    if (i > 0) RowDivider(42.dp)
                    ReviewerLine(model, state, p, st, named = settings.size > 1)
                }
            }
        }
    }
    if (found.leftOut.isNotEmpty()) pageItem("reviews-left-out", top = 22.dp) { InfoLabel(Texts.reviewMapLeftOut(found.leftOut.map { it.name })) }
    if (found.items.isEmpty()) {
        if (found.leftOut.isEmpty()) {
            pageItem("reviews-empty", top = 22.dp) {
                Text(
                    Texts.reviewMapEmpty(hosts.any { (_, st) -> st.reviewerOn }, perSession = hosts.any { (_, st) -> st.reviewPerSession }),
                    style = Type.body,
                    color = palette.secondary,
                )
            }
        }
        return
    }
    pageItem("review-legend", top = 22.dp) { ReviewLegend() }
    for (x in if (all) found.items else found.items.take(ReviewMap.initial)) {
        pageItem("review " + x.id, top = 12.dp) { ReviewTree(model, state, x, if (machines) x.peer.name else null, now, open, toggle) }
    }
    if (found.items.size > ReviewMap.initial) {
        pageItem("reviews-all", top = 12.dp) {
            Text(
                if (all) "收起" else "显示全部 " + found.items.size + " 个会话",
                style = Type.callout,
                color = palette.accent,
                modifier = Modifier.clickable(role = Role.Button, onClick = toggleAll).padding(vertical = 6.dp),
            )
        }
    }
}

/**
 * 导图顶上的「并行评审怎么用」（iPhone、Mac App 的 ReviewGuide）：点标题展开、收起（记着：AppState.reviewGuideOpen；没点过的，还没有评过的会话时展开着，
 * 有了就收起）。几步和 Mac、iPhone 上的一字不差，最后一句说在哪选（手机上的说法）。字能选中拷贝（终端里的命令）；不画框、不上色
 */
@Composable
private fun ReviewGuide(model: AppModel, open: Boolean) {
    val p = palette
    Column(Modifier.fillMaxWidth().animateContentSize(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            Modifier.fillMaxWidth()
                .clickable(onClickLabel = if (open) "收起这几句说明" else "展开这几句说明", role = Role.Button) { model.setReviewGuideOpen(!open) }
                .semantics { stateDescription = if (open) "已展开" else "已收起" }
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            GlyphIcon(Glyph.Chevron, tint = p.secondary, size = 12.dp, modifier = Modifier.rotate(if (open) 90f else 0f))
            Text(Texts.reviewGuideTitle, style = Type.callout, fontWeight = FontWeight.SemiBold, color = p.primary)
        }
        if (open) {
            SelectionContainer {
                Column(Modifier.padding(start = 18.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Texts.reviewGuideSteps.forEachIndexed { i, step ->
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(
                                (i + 1).toString() + ".", style = Type.callout.copy(fontFeatureSettings = Type.digits), color = p.secondary,
                                textAlign = TextAlign.End, modifier = Modifier.widthIn(min = 16.dp),
                            )
                            Text(step, style = Type.callout, color = p.primary, modifier = Modifier.weight(1f))
                        }
                    }
                    Text(Texts.reviewGuideWhere, style = Type.callout, color = p.secondary, modifier = Modifier.padding(start = 22.dp, top = 2.dp))
                }
            }
        }
    }
}

/** 圆点各是什么意思：一行，字调大了一行放不下时换行 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ReviewLegend() {
    FlowRow(
        Modifier.clearAndSetSemantics {},
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        for (r in listOf(ReviewResult.Ok, ReviewResult.Suspect, ReviewResult.Found, ReviewResult.Failed)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                ReviewDot(r)
                Text(Texts.reviewResult(r), style = Type.caption, color = palette.secondary, maxLines = 1)
            }
        }
    }
}

/**
 * 一台电脑现在请谁评审、用什么模型（named：几台电脑时写上是哪台）：三种工具的会话各选一份的（宿主的 reviewers）一种一句，都关着的只说一句关着
 * （Mac App 的 ReviewerLine；ReviewMap.reviewerLines）；让这台手机远程管理的，右边是「更换」（和「⋯」里的「并行评审」是同一个菜单）
 */
@Composable
private fun ReviewerLine(model: AppModel, state: AppState, peer: Peer, host: HostStatus, named: Boolean) {
    val p = palette
    val words: @Composable (Modifier) -> Unit = { m ->
        Row(m.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GlyphIcon(
                if (host.reviewerOn) Glyph.CheckCircle else Glyph.CircleDashed,
                tint = p.secondary, size = 18.dp, modifier = Modifier.padding(top = 1.dp),
            )
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                if (named) {
                    Text(peer.name, style = Type.callout, fontWeight = FontWeight.Medium, color = p.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
                }
                for (line in ReviewMap.reviewerLines(host)) {
                    Text(line, style = if (named) Type.caption else Type.callout, color = if (named) p.secondary else p.primary)
                }
            }
        }
    }
    val change = state.manageable(peer) && MachineMenu.offersReviewer(host)
    // 字调大以后，「更换」放到几句话的下面
    RoomFor(74.dp, 230.dp) { tall ->
        if (tall) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                words(Modifier)
                if (change) Box(Modifier.padding(start = 28.dp)) { ReviewerButton(model, state, peer, host) }
            }
        } else {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                words(Modifier.weight(1f))
                if (change) ReviewerButton(model, state, peer, host)
            }
        }
    }
}

/** 「更换」：点开是并行评审的菜单；现在请不了时各项灰着，最上面一行说为什么 */
@Composable
private fun ReviewerButton(model: AppModel, state: AppState, peer: Peer, host: HostStatus) {
    val running = state.managingOp(peer)
    val blocked = state.manageBlocked(peer)
    var open by remember { mutableStateOf(false) }
    var at by remember { mutableStateOf(ReviewerOptions.start(host)) }
    Box {
        ManageAction(
            "更换", "更换中…", Glyph.Sliders,
            busy = running is ManageOp.Reviewer || running is ManageOp.ReviewerKnob,
            blocked = null,
            hint = "更换「" + peer.name + "」的评审账号、模型",
        ) {
            at = ReviewerOptions.start(host)
            open = true
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            if (blocked != null) {
                DropdownMenuItem(
                    text = { Text(blocked, style = Type.footnote, color = palette.secondary) },
                    onClick = {},
                    enabled = false,
                    modifier = Modifier.widthIn(max = 280.dp),
                )
            }
            ReviewerMenu(host, at, ok = blocked == null, go = { at = it }) { op ->
                open = false
                if (op != null) model.manage(op, peer)
            }
        }
    }
}

// ---- 并行评审的菜单

/** 并行评审的一份（一种工具的会话）在菜单的哪一层：请哪个账号（下面是「模型」「思考强度」「快速模式」三行），或者点开了其中一行（iPhone 上是子菜单） */
enum class ReviewerPage { Accounts, Model, Effort, Fast }

/**
 * 并行评审的菜单在哪一层（iPhone 上是子菜单）：tool 是哪种工具的会话的那一份（claude、codex、agy），null 是三种工具的会话各一行的那一层（电脑上的 cca
 * 三种工具的会话各选一份时：宿主的 reviewers）；page 是那一份里的哪一层
 */
data class ReviewerAt(val tool: String?, val page: ReviewerPage = ReviewerPage.Accounts)

/** 点开一行以后能选的一项：写什么、是不是现在用的、请电脑改成什么（选的是默认的那一项时是改回默认：以后 cca 换了默认的跟着换） */
class ReviewerOption(val label: String, val on: Boolean, val knob: ReviewerKnob)

object ReviewerOptions {
    /** 菜单最上面那一层：三种工具的会话各选一份的（新版的 cca）是那三行，旧版的 cca 直接是 Claude Code 的会话请哪个账号 */
    fun start(st: HostStatus): ReviewerAt = ReviewerAt(if (st.reviewers.isEmpty()) "claude" else null)

    /** tool 的会话的那一份（HostStatus.reviewerBlocks：旧版的 cca 只有 Claude Code 的会话那一份）；没有的是 null */
    fun block(st: HostStatus, tool: String): HostToolReviewer? = st.reviewerBlocks.firstOrNull { it.tool == tool }

    /** 那一层的标题 */
    fun title(page: ReviewerPage): String =
        when (page) {
            ReviewerPage.Accounts -> "并行评审"
            ReviewerPage.Model -> "模型"
            ReviewerPage.Effort -> "思考强度"
            ReviewerPage.Fast -> "快速模式"
        }

    /** 有哪几行：Antigravity 没有快速模式，第三方 API 账号不知道有哪些模型 */
    fun pages(k: HostReviewerKnobs): List<ReviewerPage> =
        listOfNotNull(
            ReviewerPage.Model.takeIf { k.models.isNotEmpty() }, ReviewerPage.Effort.takeIf { k.efforts.isNotEmpty() },
            ReviewerPage.Fast.takeIf { k.hasFast },
        )

    /** 那一行现在是什么 */
    fun now(page: ReviewerPage, k: HostReviewerKnobs): String =
        when (page) {
            ReviewerPage.Accounts -> ""
            ReviewerPage.Model -> Texts.reviewerOption(k.now.model, k.usual.model)
            ReviewerPage.Effort -> Texts.reviewerOption(k.now.effort, k.usual.effort)
            ReviewerPage.Fast -> Texts.reviewerFast(k.now.fast, k.usual.fast)
        }

    /** 点开以后能选的几项；没有默认的（第三方 API 账号）多一项「照账号自己的设置」 */
    fun choices(page: ReviewerPage, k: HostReviewerKnobs): List<ReviewerOption> =
        when (page) {
            ReviewerPage.Accounts -> emptyList()
            ReviewerPage.Model ->
                values(k.models, k.usual.model).map { m ->
                    ReviewerOption(Texts.reviewerOption(m, k.usual.model), m == k.now.model, ReviewerKnob.Model(m.takeIf { it != k.usual.model }))
                }
            ReviewerPage.Effort ->
                values(k.efforts, k.usual.effort).map { e ->
                    ReviewerOption(Texts.reviewerOption(e, k.usual.effort), e == k.now.effort, ReviewerKnob.Effort(e.takeIf { it != k.usual.effort }))
                }
            ReviewerPage.Fast ->
                listOf(true, false).map { f ->
                    ReviewerOption(Texts.reviewerFast(f, k.usual.fast), f == k.now.fast, ReviewerKnob.Fast(f.takeIf { it != k.usual.fast }))
                }
        }

    private fun values(all: List<String>, usual: String?): List<String?> = if (usual == null) listOf<String?>(null) + all else all
}

/**
 * 并行评审请哪个账号、用什么模型（iPhone 的 ReviewerMenu、ReviewerOptions，Mac App 设置里的「并行评审」；放在 DropdownMenu 里的几行）。电脑上的 cca
 * 三种工具的会话各选一份的（宿主的 reviewers：新版的 cca）最上面那一层是 Claude Code、Codex、Antigravity 的会话各一行，下面一行是现在请的谁，点开是那一份；
 * 旧版的 cca 只有 Claude Code 的会话那一份，照旧直接在最上面那一层。一份里：这台手机看得到的另外两种工具的账号，选了就请电脑换（cca [codex|agy] reviewer，
 * MANAGE 的 reviewer 带 `t`；三种工具各一份时关掉那一项叫「不评审」）；评审账号看得到、那台电脑给了能选哪些时，再有模型、思考强度、快速模式，点开是能选的
 * 几项。go：换到哪一层（往里的几层最上面一行回到上一层；最上面那一层的那一行由放它的地方画）；act：请电脑做什么（null 是没有要做的：选的就是现在的），
 * 菜单收起来
 */
@Composable
fun ReviewerMenu(host: HostStatus, at: ReviewerAt, ok: Boolean, go: (ReviewerAt) -> Unit, act: (ManageOp?) -> Unit) {
    val perTool = host.reviewers.isNotEmpty()
    val tool = at.tool
    if (tool == null) {
        for (b in host.reviewers.filter { MachineMenu.offersReviewer(host, it) }) {
            // 没选的写「不评审」：和点进去的那一项、Mac 设置里的一样（Texts.reviewerOff；「关闭」是旧版 cca 只有一份时的说法）
            val off = b.reviewer == HostReviewer.Off
            MenuRow(
                Texts.reviewerFor(b.tool), if (off) Glyph.CircleDashed else Glyph.CheckCircle,
                sub = if (off) Texts.reviewerOff else Texts.reviewerNow(b.reviewer, host.accounts, b.knobs), more = true, enabled = ok,
            ) {
                go(ReviewerAt(b.tool))
            }
        }
        return
    }
    val block = ReviewerOptions.block(host, tool) ?: return
    val rv = block.reviewer
    val id = rv.accountID
    val knobs = block.knobs.takeIf { id != null }
    if (at.page != ReviewerPage.Accounts && id != null && knobs != null) {
        MenuRow(ReviewerOptions.title(at.page), Glyph.Back) { go(ReviewerAt(tool)) }
        for (c in ReviewerOptions.choices(at.page, knobs)) {
            ReviewerPick(c.label, c.on, ok) { act(if (c.on) null else ManageOp.ReviewerKnob(id, c.knob, tool)) }
        }
        return
    }
    // 三种工具各一份时这一层是点开了其中一行：最上面一行回到那三行
    if (perTool) MenuRow(Texts.reviewerFor(tool), Glyph.Back) { go(ReviewerAt(null)) }
    DropdownMenuItem(
        text = { Text(Texts.reviewerNote(tool, host.reviewPerSession), style = Type.footnote, color = palette.secondary) },
        onClick = {},
        enabled = false,
        modifier = Modifier.widthIn(max = 280.dp),
    )
    val other = Texts.reviewerOther(rv)
    for (a in listOf<AccountStatus?>(null) + MachineMenu.reviewerAccounts(host, tool)) {
        val on = other == null && a?.id == id
        ReviewerPick(a?.let { Texts.reviewerChoice(it) } ?: (if (perTool) Texts.reviewerOff else "关闭"), on, ok) {
            act(if (on) null else ManageOp.Reviewer(a?.id, tool))
        }
    }
    // 现在请的那个不在上面：照样写出来、打着勾，点它没有事做
    if (other != null) ReviewerPick(other, true, ok) { act(null) }
    if (knobs != null) {
        val pages = ReviewerOptions.pages(knobs)
        if (pages.isNotEmpty()) HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)
        for (q in pages) {
            val glyph = when (q) {
                ReviewerPage.Effort -> Glyph.Gauge
                ReviewerPage.Fast -> Glyph.Bolt
                else -> Glyph.Brain
            }
            MenuRow(ReviewerOptions.title(q), glyph, sub = ReviewerOptions.now(q, knobs), more = true, enabled = ok) { go(ReviewerAt(tool, q)) }
        }
    }
}

/** 能选的一项：现在的那一个前面打勾 */
@Composable
private fun ReviewerPick(text: String, on: Boolean, ok: Boolean, pick: () -> Unit) =
    DropdownMenuItem(
        text = { Text(text, style = Type.callout) },
        onClick = pick,
        enabled = ok,
        leadingIcon = { Box(Modifier.size(18.dp)) { if (on) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
        modifier = Modifier.semantics { selected = on },
    )

// ---- 一个会话一棵

/** 一次的结果：一个小圆点，没评成的是空心的（Mac App 的 ReviewDot） */
@Composable
private fun ReviewDot(r: ReviewResult, modifier: Modifier = Modifier) {
    val color = palette.review(r)
    val ring = palette.secondary
    Canvas(modifier.size(7.dp).clearAndSetSemantics {}) {
        if (r == ReviewResult.Failed) {
            val w = 1.3.dp.toPx()
            drawCircle(ring, (size.minDimension - w) / 2, style = Stroke(w))
        } else {
            drawCircle(color)
        }
    }
}

/** 树的尺寸：会话、评审两种卡片里的头像在一样的地方，线从会话的头像正下方下来、指着评审的头像 */
private object Branch {
    val avatar = 26.dp

    /** 卡片里左右、上下的留白 */
    val inset = 12.dp
    val top = 10.dp

    /** 两张卡片之间 */
    val gap = 10.dp

    /** 评审的卡片缩进多少 */
    val width = 46.dp
    val bend = 10.dp
}

/**
 * 会话到一个评审的那一段线（画在评审那一块的后面）：从上面那张卡片的头像正下方下来，拐个弯指着这个评审的头像；后面还有评审时竖着的那一段接着往下
 * （中性色：它是几条线共用的），只有最后一条从头到尾是自己的颜色
 */
private fun Modifier.branch(last: Boolean, color: Color, trunk: Color): Modifier =
    drawBehind {
        val x = (Branch.inset + Branch.avatar / 2).toPx()
        val y = (Branch.gap + Branch.top + Branch.avatar / 2).toPx()
        val bend = Branch.bend.toPx()
        if (!last) drawLine(trunk, Offset(x, 0f), Offset(x, size.height), 2.dp.toPx())
        val p = Path().apply {
            moveTo(x, if (last) 0f else y - bend)
            lineTo(x, y - bend)
            quadraticTo(x, y, x + bend, y)
            lineTo(Branch.width.toPx(), y)
        }
        drawPath(p, color, style = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round))
    }

/** 一个会话和请过的评审（Mac App 的 ReviewTree）：会话的卡片下面，一个评审一行，从会话往下分出来的线是那个评审账号的颜色 */
@Composable
private fun ReviewTree(
    model: AppModel,
    state: AppState,
    item: ReviewedItem,
    machine: String?,
    now: Double,
    open: List<String>,
    toggle: (String) -> Unit,
) {
    val r = item.review
    val accounts = item.host.accounts
    val latest = ReviewMap.latest(r)
    // iOS 的 systemGray3
    val trunk = if (palette.dark) hexColor(0x48484A) else hexColor(0xC7C7CC)
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile).padding(12.dp)) {
        ReviewSessionCard(model, state, item, machine, now)
        r.by.forEachIndexed { i, t ->
            val id = ReviewMap.talkID(item, i)
            val by = ReviewMap.account(accounts, t.tool, t.account)
            val color = (hexColor(by?.color) ?: SystemGray).copy(alpha = if (i == latest) 1f else 0.4f)
            Box(Modifier.fillMaxWidth().branch(i == r.by.lastIndex, color, trunk).padding(start = Branch.width, top = Branch.gap)) {
                ReviewTalkCard(t, by, accounts, now, shown = id in open) { toggle(id) }
            }
        }
    }
}

/** 导图里一张卡片的样子（Mac App 的 ReviewCard） */
@Composable
private fun Modifier.reviewCard(): Modifier {
    val shape = RoundedCornerShape(12.dp)
    return fillMaxWidth().clip(shape).background(palette.page).border(0.5.dp, palette.hairline, shape)
}

/** 导图里的头像：看得到的账号是它自己的，看不到、不在账号列表里了的是一个问号（同会话用量） */
@Composable
private fun ReviewAvatar(account: AccountStatus?) =
    if (account != null) AccountAvatar(account, Branch.avatar, dot = false) else QuestionAvatar(size = Branch.avatar)

/** 被评审的会话：谁的、在做什么、最后一次评审的时候；能续接的右边是「续接」（一个菜单：用原来的账号、换一个、带并行评审） */
@Composable
private fun ReviewSessionCard(model: AppModel, state: AppState, item: ReviewedItem, machine: String?, now: Double) {
    val p = palette
    val r = item.review
    val title = r.topic ?: Texts.sessionUntitled
    val line = ReviewMap.sessionLine(item, machine)
    val time = "最后评审 " + Texts.costSessionTime(r.atEpoch, now)
    val words: @Composable (Modifier) -> Unit = { m ->
        Row(
            m.clearAndSetSemantics { contentDescription = Texts.reviewerFor(r.tool) + "：" + listOf(title, line, time).joinToString("，") },
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ReviewAvatar(ReviewMap.account(item.host.accounts, r.tool, r.account))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    title, style = Type.callout, fontWeight = FontWeight.Medium, color = if (r.topic == null) p.secondary else p.primary,
                    maxLines = twoLines(), overflow = TextOverflow.Ellipsis,
                )
                Text(line, style = Type.caption, color = p.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis)
                Text(time, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary, maxLines = oneLine())
            }
        }
    }
    val again: @Composable () -> Unit = {
        r.resume?.let { resume ->
            val past = PastSession(item.peer, r.tool, resume, r.topic, r.dir)
            val mine = state.resumeAccount(past)
            ResumeMenu(
                model, state, past, mine,
                busy = state.resuming[item.peer.pid] == resume.id,
                blocked = if (state.resumeReady(past)) null else SessionResume.note(state, past, mine) ?: Texts.resuming,
                hint = "续接「" + title + "」",
            )
        }
    }
    // 字调大以后，「续接」放到下面
    RoomFor(80.dp, if (r.resume == null) 0.dp else 200.dp) { tall ->
        if (tall) {
            Column(Modifier.reviewCard().padding(horizontal = Branch.inset, vertical = Branch.top), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                words(Modifier.fillMaxWidth())
                if (r.resume != null) Box(Modifier.padding(start = Branch.avatar + 10.dp)) { again() }
            }
        } else {
            Row(
                Modifier.reviewCard().padding(horizontal = Branch.inset, vertical = Branch.top),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                words(Modifier.weight(1f))
                again()
            }
        }
    }
}

/** 评审的一个对话：账号、模型、最后几次的结果；点了展开 / 收起最后几次各是什么时候、有几条（新的在上面） */
@Composable
private fun ReviewTalkCard(t: HostReviewTalk, by: AccountStatus?, accounts: List<AccountStatus>, now: Double, shown: Boolean, toggle: () -> Unit) {
    val p = palette
    val name = Texts.reviewTalkName(t, accounts)
    val digits = Type.caption.copy(fontFeatureSettings = Type.digits)
    val newest = t.rounds.reversed()
    Row(
        Modifier.reviewCard()
            .clickable(
                enabled = t.rounds.isNotEmpty(), onClickLabel = if (shown) "收起最后几次的结果" else "展开最后几次的结果", role = Role.Button, onClick = toggle,
            )
            .clearAndSetSemantics {
                contentDescription = "评审：" + Texts.reviewTalkSummary(t, name, now)
                if (shown) stateDescription = newest.joinToString("；") { Texts.reviewRound(it, now) }
            }
            .animateContentSize()
            .padding(horizontal = Branch.inset, vertical = Branch.top),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ReviewAvatar(by)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val last: @Composable () -> Unit = {
                newest.firstOrNull()?.let { Text(Texts.pastTime(it.atEpoch, now), style = digits, color = p.secondary, maxLines = oneLine()) }
            }
            // 字调大以后，最后一次是什么时候写到名字下面
            RoomFor(28.dp, 155.dp) { tall ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(name, style = Type.callout, fontWeight = FontWeight.Medium, color = p.primary, maxLines = oneLine(), overflow = middleCut())
                        if (tall) last()
                    }
                    if (!tall) last()
                    GlyphIcon(Glyph.Chevron, tint = p.tertiary, size = 13.dp, modifier = Modifier.rotate(if (shown) 90f else 0f))
                }
            }
            Text(Texts.reviewTalkLine(t), style = Type.caption, color = p.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis)
            // 最后几次的结果（先评的在左边）和一共几次：放不下时少画几个圆点
            val count = Texts.reviewCount(t.count, t.found)
            fun dots(n: Int): @Composable () -> Unit = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) { for (x in t.rounds.takeLast(n)) ReviewDot(x.result) }
                    Text(count, style = digits, color = p.secondary, maxLines = 1)
                }
            }
            FirstThatFits(
                Modifier, dots(8), dots(5), { Text(count, style = digits, color = p.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis) },
            )
            if (shown) {
                HorizontalDivider(Modifier.padding(vertical = 2.dp), thickness = 0.5.dp, color = p.hairline)
                for (x in newest) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        ReviewDot(x.result, Modifier.padding(top = 4.5.dp))
                        Text(Texts.reviewRound(x, now), style = digits, color = p.primary)
                    }
                }
                val earlier = t.count - t.rounds.size
                if (earlier > 0) Text("更早的 " + earlier + " 次只在电脑上看得到。", style = digits, color = p.secondary)
            }
        }
    }
}
