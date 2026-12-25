// 远程管理（docs/dev/launch.md「远程管理」，iPhone 的 ManageViews.swift）：那台电脑让这台手机管理它时（电脑上的 cca App「远程会话」页的
// 「允许远程管理」），手机上请电脑马上刷新用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、恢复默认别名、调整顺序、重置额度、给账号的浏览器指定机型和系统。都在电脑上
// 运行 cca 的同一条命令（Mac App 里点的那几样），要先同意的（重置额度、一起恢复默认别名）照电脑上的 cca 问的那几句在手机上问；结果在底下的提示里说
// （AppModel.manage）
package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostMacs
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.reviewerBlocks
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AliasResetAsk
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.BrowserPickTarget
import com.cca.remote.model.ManageAsk
import com.cca.remote.model.ReorderTarget

/** 标题那一行右边的「⋯」：按钮照常大（好点），可是不把那一行撑高（上下多出来的压在边上的空白里） */
internal fun Modifier.headerSlot(height: Dp = 22.dp): Modifier = layout { m, c ->
    val p = m.measure(c.copy(minHeight = 0, maxHeight = Constraints.Infinity))
    val h = minOf(p.height, height.roundToPx())
    layout(p.width, h) { p.place(0, (h - p.height) / 2) }
}

/**
 * 一节标题右边的一个操作（iPhone 的 ManageAction，Mac App 的 SectionAction：刷新用量、刷新折合金额；一行信息右边的「重置额度…」也是它）：
 * 电脑正在做这一样时写「…中」、转圈；请不了（电脑离线、没回应、正在做上一样）时灰着，读屏说为什么。compact：只画图标（标题那一行放不下时）
 */
@Composable
fun ManageAction(
    title: String,
    busyTitle: String,
    glyph: Glyph,
    busy: Boolean,
    blocked: String?,
    hint: String? = null,
    compact: Boolean = false,
    onClick: () -> Unit,
) {
    val p = palette
    val enabled = !busy && blocked == null
    val tint = if (enabled) p.accent else p.tertiary
    val label = if (busy) busyTitle else title
    Row(
        Modifier
            .clip(CircleShape)
            .background(p.chip)
            // clickable 自己也带上读屏说明（和下面的一样）：不管哪一层的算数
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = hint, onClick = onClick)
            .clearAndSetSemantics {
                contentDescription = label
                role = Role.Button
                if (enabled) {
                    onClick(label = hint) {
                        onClick()
                        true
                    }
                } else {
                    disabled()
                    blocked?.let { stateDescription = it }
                }
            }
            .padding(horizontal = if (compact) 8.dp else 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (busy) Spinner(12.dp) else GlyphIcon(glyph, tint = tint, size = 14.dp)
        if (!compact) Text(label, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = tint, maxLines = 1)
    }
}

/**
 * 一台电脑的标题右边的「⋯」（iPhone 的 MachineMenu；那台电脑让这台手机远程管理时才有：总览、远程会话两页）：刷新用量（这台电脑上这台手机看得到
 * 的账号）、统计折合金额、调整顺序（总览上正在看的这个工具的账号）、恢复默认别名（Team 给了别名的账号都改回 Team 给的：Mac App「共享与同步」的
 * 那一项；有 Team 给了别名的账号才有）、打开 / 关闭远程会话、在终端里启动的会话用不用普通屏幕、打开 / 关闭局域网直连（这两项是 Mac App「远程会话」页的；
 * 那台电脑的 cca 不给这两个开关的没有）、打开 / 关掉状态栏里的本次金额、上下文和额度（Mac App 设置里「状态栏」的那一项）、
 * Codex 自动审查的等效模型（同上，点开换成能选的那几个）、模型检测的阈值（设置里「模型检测」那几项：点开是这台手机看得到账号的那几种工具，
 * 再点开是能选的百分比；iPhone 是子菜单里每种工具一个 Picker）、会话限制（设置里「会话限制」那几项：点开是每一项，再点开是能选的几档；
 * iPhone 是子菜单里每一项一个 Picker）、并行评审请哪个账号、用什么模型（设置里「并行评审」那一项，点开是 ReviewMap.kt 的 ReviewerMenu）；
 * 总览上最下面是「所有账号的浏览器」（Mac App 侧栏的「浏览器」：推进去一页，BrowsersPage）。现在请不了时各项灰着（打开一页的那一项除外），最上面一行说为什么；电脑正在做一样时「⋯」换成转圈
 */
@Composable
fun MachineMenu(model: AppModel, state: AppState, peer: Peer, reorderTool: String? = null) {
    val blocked = state.manageBlocked(peer)
    val st = state.status(peer)
    val running = state.managingOp(peer)
    val ok = blocked == null
    var open by remember { mutableStateOf(false) }
    // 点了「Codex 自动审查的等效模型」：菜单换成能选的那几个（iPhone 的子菜单）
    var reviewing by remember { mutableStateOf(false) }
    // 点了「模型检测的阈值」：null 没点，"" 是那几种工具，工具名是这种工具能选的百分比（iPhone 的子菜单、子菜单里的 Picker）
    var fpPage by remember { mutableStateOf<String?>(null) }
    // 点了「会话限制」：null 没点，"" 是那两组，项的名字是这一项能选的几档（iPhone 的子菜单、子菜单里的 Picker）
    var limitPage by remember { mutableStateOf<String?>(null) }
    // 点了「账号风控设置」：null 没点，"" 是几个开关和时间间隔，键名是这一项能选的几档
    var riskPage by remember { mutableStateOf<String?>(null) }
    // 点了「并行评审」：null 没点，别的是它的菜单在哪一层（ReviewerMenu 的 ReviewerAt；iPhone 的子菜单）
    var reviewerAt by remember { mutableStateOf<ReviewerAt?>(null) }
    Box {
        IconButton(
            onClick = {
                reviewing = false
                fpPage = null
                limitPage = null
                riskPage = null
                reviewerAt = null
                open = true
            },
            modifier = Modifier.size(40.dp).semantics {
                contentDescription = "管理「" + peer.name + "」"
                running?.let { stateDescription = "正在" + Texts.manageWhat(it) }
            },
        ) {
            if (running != null) Spinner(18.dp) else GlyphIcon(Glyph.Ellipsis, tint = palette.accent, size = 22.dp)
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            fun act(op: ManageOp) {
                open = false
                model.manage(op, peer)
            }
            val review = st?.costReview
            val fp = st?.fpThreshold
            val fpTools = MachineMenu.thresholdTools(st)
            val fpAt = fpPage
            val lim = st?.sessionLimits
            val limAt = limitPage
            val limItem = if (limAt != null && lim != null) lim.items[limAt] else null
            val rs = st?.riskSettings
            val rsAt = riskPage
            val rsItem = if (rsAt != null && rs != null) rs.items[rsAt] else null
            val rvAt = reviewerAt
            if (rsAt != null && rs != null && rsAt.isEmpty()) {
                MenuRow("账号风控设置", Glyph.Back) { riskPage = null }
                for (t in rs.watchable) {
                    val on = rs.watches(t)
                    MenuRow(
                        Texts.riskWatchLabel(t),
                        Glyph.LockShield,
                        sub = if (on) "显示风险评分，启动前先检查" else "不评分，启动前也不检查",
                        enabled = ok,
                        checked = on,
                    ) {
                        act(ManageOp.RiskWatch(t, !on))
                    }
                }
                val ic = rs.intercept.value
                MenuRow(
                    Texts.riskInterceptLabel,
                    Glyph.LockShield,
                    sub = if (ic) "发现风险先问你" else "有风险也不再提醒",
                    enabled = ok,
                    checked = ic,
                ) {
                    act(ManageOp.RiskIntercept(!ic))
                }
                for (k in rs.shown) {
                    val item = rs.items[k]
                    if (item != null) {
                        MenuRow(
                            Texts.riskKnobShortLabel(k),
                            Glyph.Clock,
                            sub = Texts.riskKnobChoice(k, item.value, item.defaultValue),
                            more = true,
                            enabled = ok,
                        ) {
                            riskPage = k
                        }
                    }
                }
                if (rs.isCustom) {
                    MenuRow("全部恢复默认", Glyph.Undo, enabled = ok) { act(ManageOp.RiskDefault) }
                }
            } else if (rsAt != null && rsItem != null) {
                MenuRow(Texts.riskKnobLabel(rsAt), Glyph.Back) { riskPage = "" }
                for (n in rsItem.options(rsItem.value)) {
                    val on = n == rsItem.value
                    DropdownMenuItem(
                        text = { Text(Texts.riskKnobChoice(rsAt, n, rsItem.defaultValue), style = Type.callout) },
                        onClick = { if (on) open = false else act(ManageOp.RiskKnob(rsAt, n)) },
                        enabled = ok,
                        leadingIcon = { Box(Modifier.size(18.dp)) { if (on) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                        modifier = Modifier.semantics { selected = on },
                    )
                }
            } else if (limAt != null && lim != null && limAt.isEmpty()) {
                MenuRow("会话限制", Glyph.Back) { limitPage = null }
                // Claude 的、ChatGPT 和 Gemini 的各一组；4.1.18 及以前的 cca 三种账号是一组，没有组名
                for (g in lim.groups) {
                    val who = Texts.sessionLimitWho(g.who)
                    if (who != null) {
                        DropdownMenuItem(
                            text = { Text(who, style = Type.footnote, color = palette.secondary) },
                            onClick = {},
                            enabled = false,
                        )
                    }
                    for (k in g.keys) {
                        val item = lim.items[k]
                        if (item != null) {
                            MenuRow(
                                Texts.sessionLimitLabel(k, item.window),
                                Glyph.Hourglass,
                                sub = Texts.sessionLimitChoice(k, item.value, item.defaultValue),
                                more = true,
                                enabled = ok,
                            ) {
                                limitPage = k
                            }
                        }
                    }
                }
            } else if (limAt != null && lim != null && limItem != null) {
                val who = lim.groups.firstOrNull { limAt in it.keys }?.let { Texts.sessionLimitWho(it.who) }
                MenuRow(Texts.sessionLimitLabel(limAt, limItem.window), Glyph.Back, sub = who) { limitPage = "" }
                for (n in limItem.options(limItem.value)) {
                    val on = n == limItem.value
                    DropdownMenuItem(
                        text = { Text(Texts.sessionLimitChoice(limAt, n, limItem.defaultValue), style = Type.callout) },
                        onClick = { if (on) open = false else act(ManageOp.SessionLimit(limAt, n)) },
                        enabled = ok,
                        leadingIcon = { Box(Modifier.size(18.dp)) { if (on) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                        modifier = Modifier.semantics { selected = on },
                    )
                }
            } else if (fpAt != null && fp != null && fpAt.isEmpty()) {
                MenuRow("模型检测的阈值", Glyph.Back) { fpPage = null }
                for (t in fpTools) {
                    MenuRow(Texts.fingerprintThresholdLabel(t), Glyph.Gauge, sub = Texts.fingerprintThresholdChoice(fp.percent(t), fp.defaultValue), more = true, enabled = ok) {
                        fpPage = t
                    }
                }
            } else if (fpAt != null && fp != null) {
                val now = fp.percent(fpAt)
                MenuRow(Texts.fingerprintThresholdLabel(fpAt), Glyph.Back) { fpPage = "" }
                for (pct in fp.options(now)) {
                    val on = pct == now
                    DropdownMenuItem(
                        text = { Text(Texts.fingerprintThresholdChoice(pct, fp.defaultValue), style = Type.callout) },
                        onClick = { if (on) open = false else act(ManageOp.FpThreshold(fpAt, pct)) },
                        enabled = ok,
                        leadingIcon = { Box(Modifier.size(18.dp)) { if (on) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                        modifier = Modifier.semantics { selected = on },
                    )
                }
            } else if (rvAt != null && st != null && st.reviewerBlocks.isNotEmpty()) {
                // 最上面那一层（三种工具的会话那三行；旧版的 cca 是请哪个账号）返回的那一行在这里画，再往里的几层由 ReviewerMenu 自己画
                if (rvAt == ReviewerOptions.start(st)) MenuRow("并行评审", Glyph.Back) { reviewerAt = null }
                ReviewerMenu(st, rvAt, ok, go = { reviewerAt = it }) { op -> if (op != null) act(op) else open = false }
            } else if (reviewing && review != null) {
                MenuRow(Texts.costReviewLabel, Glyph.Back) { reviewing = false }
                for (c in review.choices) {
                    val on = c.id == review.pricedAs
                    DropdownMenuItem(
                        text = { Text(Texts.costReviewChoice(c, review.defaultModel), style = Type.callout) },
                        onClick = { if (on) open = false else act(ManageOp.CostReview(c.id)) },
                        enabled = ok,
                        leadingIcon = { Box(Modifier.size(18.dp)) { if (on) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                        modifier = Modifier.semantics { selected = on },
                    )
                }
            } else {
                if (blocked != null) {
                    DropdownMenuItem(
                        text = { Text(blocked, style = Type.footnote, color = palette.secondary) },
                        onClick = {},
                        enabled = false,
                        modifier = Modifier.widthIn(max = 280.dp),
                    )
                }
                MenuRow("刷新用量", Glyph.Refresh, enabled = ok) { act(ManageOp.Usage(null, null)) }
                MenuRow("统计折合金额", Glyph.Dollar, enabled = ok) { act(ManageOp.Cost) }
                if (reorderTool != null && MachineMenu.canReorder(st, reorderTool)) {
                    MenuRow("调整 " + Texts.toolName(reorderTool) + " 账号的顺序…", Glyph.Reorder, enabled = ok) {
                        open = false
                        model.openReorder(ReorderTarget(peer, reorderTool))
                    }
                }
                if (MachineMenu.canResetAliases(st)) {
                    MenuRow("恢复默认别名…", Glyph.Undo, sub = "Team 给了别名的账号都改回 Team 给的", enabled = ok) {
                        open = false
                        model.resetAllAliases(peer)
                    }
                }
                st?.remoteOn?.let { on ->
                    MenuRow(if (on) "关闭远程会话" else "打开远程会话", if (on) Glyph.Pause else Glyph.Play, enabled = ok) { act(ManageOp.Remote(!on)) }
                }
                // Mac App「远程会话」页的「终端里启动的会话也用普通屏幕」
                st?.inlineOn?.let { on ->
                    MenuRow(
                        if (on) "终端里启动的会话照工具自己的设置" else "终端里启动的会话也用普通屏幕",
                        if (on) Glyph.RectFill else Glyph.TextLeft,
                        sub = "之后启动的会话；远程启动的总是用普通屏幕",
                        enabled = ok,
                    ) {
                        act(ManageOp.Inline(!on))
                    }
                }
                // Mac App「远程会话」页的「局域网直连」
                st?.lanOn?.let { on ->
                    MenuRow(
                        if (on) "关闭局域网直连" else "打开局域网直连",
                        if (on) Glyph.WifiSlash else Glyph.Wifi,
                        sub = "同一网络里直接连到这台电脑，不经服务器中转",
                        enabled = ok,
                    ) {
                        act(ManageOp.Lan(!on))
                    }
                }
                st?.costLine?.let { on ->
                    MenuRow(
                        if (on) "关掉状态栏里的本次金额、上下文和额度" else "在状态栏里显示本次金额、上下文和额度",
                        if (on) Glyph.EyeSlash else Glyph.Eye,
                        sub = "之后启动的会话；自己设置过状态栏的工具不加",
                        enabled = ok,
                    ) {
                        act(ManageOp.CostLine(!on))
                    }
                }
                if (review != null) {
                    MenuRow(Texts.costReviewLabel, Glyph.Equal, sub = Texts.costReviewNow(review), more = true, enabled = ok) { reviewing = true }
                }
                // 多账号协作的判别器（Mac App「协作」一节的「判别器…」）：看、改每一类活的偏好表
                if (state.canOpenRoute(peer)) {
                    MenuRow("判别器…", Glyph.Branch, sub = "派活时建议用哪个工具、哪个模型", enabled = ok) {
                        open = false
                        model.openRoute(peer)
                    }
                }
                // 模型检测的阈值（Mac App 设置里的「模型检测」）：这台手机看得到账号的那几种工具各一项，选了就请电脑改（cca fingerprint threshold）
                if (fp != null && fpTools.isNotEmpty()) {
                    MenuRow("模型检测的阈值", Glyph.Gauge, sub = Texts.fingerprintThresholdNow(fp, fpTools), more = true, enabled = ok) { fpPage = "" }
                }
                // 官方账号的会话限制（Mac App 设置里的「会话限制」）：点开是每一项，再点开选一档就请电脑改（cca session-limits）
                if (lim != null) {
                    MenuRow("会话限制", Glyph.Hourglass, sub = Texts.sessionLimitsNow(lim), more = true, enabled = ok) { limitPage = "" }
                }
                // 账号风控的设置（Mac App 设置里的「账号风控」）：检测哪几种工具的账号、启动前检不检查、三项时间间隔
                if (rs != null) {
                    MenuRow("账号风控设置", Glyph.LockShield, sub = Texts.riskSettingsNow(rs), more = true, enabled = ok) { riskPage = "" }
                }
                // 并行评审请哪个账号、用什么模型（Mac App 设置里的「并行评审」）：点开选一个就请电脑换（cca [codex|agy] reviewer）。三种工具的会话
                // 各选一份的（新版的 cca）下面一行说哪几种开着，旧版的说现在请的谁
                if (st != null && MachineMenu.offersReviewer(st)) {
                    val sub = if (st.reviewers.isEmpty()) Texts.reviewerNow(st.reviewer ?: HostReviewer.Off, st.accounts, st.reviewerKnobs)
                        else Texts.reviewerSummary(st.reviewers)
                    MenuRow("并行评审", Glyph.CheckCircle, sub = sub, more = true, enabled = ok) { reviewerAt = ReviewerOptions.start(st) }
                }
                // 只是打开一页：电脑暂时请不了时也看得到
                if (reorderTool != null && state.canOpenRisk(peer)) {
                    MenuRow(Texts.riskTitle, Glyph.LockShield, sub = "风险评分、账号关联、封号记录") {
                        open = false
                        model.openRisk(peer)
                    }
                }
                if (reorderTool != null && state.canOpenCemetery(peer)) {
                    MenuRow(Texts.cemeteryTitle, Glyph.Archive, sub = "账号用了多久、哪些被封了") {
                        open = false
                        model.openCemetery(peer)
                    }
                }
                if (reorderTool != null && state.canOpenBrowsers(peer)) {
                    MenuRow(Texts.browsersTitle, Glyph.Board, sub = "机型、系统和云端同步") {
                        open = false
                        model.openBrowsers(peer)
                    }
                }
            }
        }
    }
}

/** 「⋯」里的几样放不放、放哪几项（单元测试照它们查） */
object MachineMenu {
    /** 菜单里给哪几种工具改模型检测的阈值：这台手机看得到账号的（照 cca 的工具先后） */
    fun thresholdTools(st: HostStatus?): List<String> = AccountShelf.knownTools.filter { t -> st?.accounts?.any { it.tool == t } == true }

    /**
     * 菜单里能请谁评审 reviewing 的会话：这台手机看得到的另外两种工具的账号（Claude Code 的会话是 ChatGPT、Gemini 账号……），照那台电脑上的先后
     */
    fun reviewerAccounts(st: HostStatus?, reviewing: String = "claude"): List<AccountStatus> {
        val can = HostReviewer.tools(reviewing)
        return st?.accounts.orEmpty().filter { it.tool in can }
    }

    /** 给不给这一份（一种工具的会话）：开着的总能关掉；关着、一个能请的账号都没有的不给 */
    fun offersReviewer(st: HostStatus, b: HostToolReviewer): Boolean = b.reviewer != HostReviewer.Off || reviewerAccounts(st, b.tool).isNotEmpty()

    /** 放不放「并行评审」：那台电脑给了现在的设置（HostStatus.reviewerBlocks），有一份给的（旧版的 cca 不给：没有这一项） */
    fun offersReviewer(st: HostStatus?): Boolean = st != null && st.reviewerBlocks.any { offersReviewer(st, it) }

    /** 能不能一起恢复默认别名：这台电脑上有 Team 给了别名的账号（那台电脑让这台手机远程管理时才给 team_aliases；旧版的 cca 不给：没有这一项） */
    fun canResetAliases(st: HostStatus?): Boolean = st?.accounts?.any { it.teamAliases.isNotEmpty() } == true

    /** 能不能调整顺序：这个工具在这台电脑上有两个以上的账号，账号都放上来了（有没放上来的，排出来的不是全部：电脑会说账号变过了） */
    fun canReorder(st: HostStatus?, tool: String): Boolean {
        if (st == null || st.off || st.more != 0L) return false
        return st.accounts.count { it.tool == tool } >= 2
    }
}

/**
 * 「调整顺序」（iPhone 的 ReorderSheet，Mac App 侧栏里上下拖动账号，cca reorder）：一台电脑上一个工具的账号（这台手机看得到的那几个；订阅的账号
 * 在前、第三方 API 在后，和 Mac App 一样各组里拖），点「完成」请电脑照这个先后写进账号表（这台手机看不到的账号不动）。总览和各页的先后都照账号表；
 * 端口、路由器、头像的颜色不变。盖在上面的一整页（iPhone 是弹出的一页），返回键和「取消」一样
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReorderScreen(model: AppModel, state: AppState, target: ReorderTarget) {
    // 打开时的那一份（之后列表刷新了也不打断拖动）
    val mine = remember(target) { state.status(target.peer)?.accounts?.filter { it.tool == target.tool }.orEmpty() }
    val official = remember(target) { mutableStateOf(mine.filter { !it.isAPI }) }
    val api = remember(target) { mutableStateOf(mine.filter { it.isAPI }) }
    val original = remember(target) { mine.map { it.id } }
    val order = (official.value + api.value).map { it.id }
    val blocked = state.manageBlocked(target.peer)
    val close = { model.openReorder(null) }
    BackHandler { close() }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { PageTitle("调整顺序", state.demo, center = true) },
                navigationIcon = { TextButton(onClick = close) { Text("取消", style = Type.body) } },
                actions = {
                    TextButton(
                        onClick = {
                            model.manage(ManageOp.Reorder(target.tool, order), target.peer)
                            close()
                        },
                        enabled = order != original && blocked == null,
                    ) { Text("完成", style = Type.body.copy(fontWeight = FontWeight.SemiBold)) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = PageColumn.margin).padding(bottom = 28.dp)) {
                if (official.value.isNotEmpty()) {
                    GroupHeader(Texts.toolName(target.tool))
                    DragGroup(official)
                }
                if (api.value.isNotEmpty()) {
                    GroupHeader("第三方 API")
                    DragGroup(api)
                }
                Spacer(Modifier.height(6.dp))
                GroupFooter(
                    "拖动右边的把手调整先后，点「完成」后「" + target.peer.name + "」上的 cca 按这个顺序保存（和在电脑上拖动一样；端口、路由器、头像的颜色都不变）。" +
                        (blocked?.let { "\n" + it } ?: ""),
                )
            }
        }
    }
}

/** 一组账号：拖右边的把手调整先后（挪过相邻那一行的一半就和它换位置），读屏用这一行的「上移」「下移」 */
@Composable
private fun DragGroup(rows: MutableState<List<AccountStatus>>) {
    val drag = remember { DragOrder<String>() }

    fun step(id: String, by: Int): Boolean {
        val cur = rows.value
        val at = cur.indexOfFirst { it.id == id }
        if (at < 0 || at + by !in cur.indices) return false
        rows.value = cur.moved(at, at + by)
        return true
    }

    val list = rows.value
    Group {
        list.forEachIndexed { i, a ->
            key(a.id) {
                Column(drag.row(a.id, palette.card)) {
                    if (i > 0) RowDivider(start = 58.dp)
                    val handle = Modifier.pointerInput(a.id) {
                        detectDragGestures(
                            onDragStart = { _: Offset -> drag.start(a.id) },
                            onDragEnd = { drag.stop() },
                            onDragCancel = { drag.stop() },
                        ) { change, amount ->
                            change.consume()
                            rows.value = drag.drag(rows.value, amount.y) { it.id }
                        }
                    }
                    val actions = buildList {
                        if (i > 0) add(CustomAccessibilityAction("上移") { step(a.id, -1) })
                        if (i < list.lastIndex) add(CustomAccessibilityAction("下移") { step(a.id, 1) })
                    }
                    ReorderRow(a, handle, actions)
                }
            }
        }
    }
}

/** 一个账号：头像、名字，订阅的是套餐、第三方 API 是它的模型，右边是拖动的把手 */
@Composable
private fun ReorderRow(a: AccountStatus, handle: Modifier, actions: List<CustomAccessibilityAction>) {
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) { customActions = actions }
            .padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AccountAvatar(a, 30.dp)
        Text(Texts.nonEmpty(a.name) ?: "账号", style = Type.body, color = palette.primary, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (a.isAPI) {
            a.model?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        } else if (a.plan.isNotEmpty()) {
            PlanBadge(a.plan, a.tier)
        }
        Box(handle.size(44.dp).semantics { contentDescription = "拖动调整先后" }, contentAlignment = Alignment.Center) {
            GlyphIcon(Glyph.Handle, tint = palette.tertiary, size = 22.dp)
        }
    }
}

/**
 * 「机型和系统」（账号页「浏览器」一节的「更多」里；iPhone 的 BrowserPickSheet，Mac App 的同一项由 cca 分两页问，cca browser config set）：给这个账号的
 * 浏览器选一款 Mac、一版 macOS，网站看到的就是它；第一项是电脑自己的真实硬件（过验证，电脑读得出时才有），选它不选系统。换了机型，现在的系统这一款装不上的
 * 换成它装得上的最新一版。点「完成」请电脑换：电脑上的 cca 先问一遍（换成什么样、哪几台跟着换），在这里同意了才换。两行各点开一层选单（iPhone 的两个 Picker
 * 推进去的那一页），返回键先回到两行的那一层
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BrowserPickScreen(model: AppModel, state: AppState, target: BrowserPickTarget) {
    val st = state.status(target.peer)
    val account = st?.accounts?.firstOrNull { it.id == target.account }
    val macs = st?.macs
    val pick = account?.browser?.pick
    // 从现在的那一个改起（打开时的那一份：之后列表刷新了不动选的）；现在的不在能选的里面（旧的、还没定下来）时先不选
    var mac by remember(target) {
        mutableStateOf(pick?.model?.takeIf { m -> (m == HostMacs.HOST_ID && macs?.host != null) || macs?.models?.any { it.id == m } == true })
    }
    var system by remember(target) { mutableStateOf(macs?.system(mac, pick?.os)) }
    // 点开的是哪一行的选单：机型、系统（null 是两行的那一层）
    var choosing by remember(target) { mutableStateOf<String?>(null) }
    val blocked = state.manageBlocked(target.peer)
    val close = { model.openBrowserPick(null) }
    BackHandler { if (choosing != null) choosing = null else close() }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { PageTitle(choosing ?: Texts.browserPickTitle, state.demo, center = true) },
                navigationIcon = { if (choosing != null) BackButton { choosing = null } else TextButton(onClick = close) { Text("取消", style = Type.body) } },
                actions = {
                    if (choosing == null) {
                        TextButton(
                            onClick = {
                                val m = mac
                                // 真实硬件不带系统
                                val v = if (m == HostMacs.HOST_ID) "" else system
                                if (m != null && v != null) model.manage(ManageOp.BrowserPick(target.account, m, v, granted = false), target.peer)
                                close()
                            },
                            enabled = blocked == null && changed(pick, mac, system),
                        ) { Text("完成", style = Type.body.copy(fontWeight = FontWeight.SemiBold)) }
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad), contentAlignment = Alignment.TopCenter) {
            // 每一层从头滚起
            key(choosing) {
                Column(
                    Modifier.widthIn(max = PageColumn.width).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = PageColumn.margin)
                        .padding(bottom = 28.dp),
                ) {
                    when {
                        macs == null || pick == null -> {
                            // 开着这一页的时候电脑换了样子（这个账号换成了用 Google Chrome、没有了）
                            Spacer(Modifier.height(16.dp))
                            GroupFooter(Texts.manageFailure(ManageOp.BrowserPick(target.account, "", "", false), "browser_config_none", ""))
                        }
                        choosing == Texts.browserPickModel -> {
                            Spacer(Modifier.height(8.dp))
                            PickGroup(listOfNotNull(macs.host?.let { HostMacs.HOST_ID to Texts.browserPickHost }) + macs.models.map { it.id to it.name }, mac) { m ->
                                mac = m
                                system = macs.system(m, system ?: pick.os)
                                choosing = null
                            }
                        }
                        choosing != null -> {
                            Spacer(Modifier.height(8.dp))
                            PickGroup(macs.systems(mac).map { it to "macOS " + it }, system) { v ->
                                system = v
                                choosing = null
                            }
                        }
                        else -> {
                            GroupHeader("「" + (Texts.nonEmpty(account.name) ?: "账号") + "」的浏览器")
                            Group {
                                val name = if (mac == HostMacs.HOST_ID) Texts.browserPickHost else macs.models.firstOrNull { it.id == mac }?.name
                                PickValueRow(Texts.browserPickModel, name ?: "选一款") { choosing = Texts.browserPickModel }
                                // 真实硬件的系统就是电脑自己的：不选
                                if (mac != HostMacs.HOST_ID) {
                                    RowDivider()
                                    PickValueRow(Texts.browserPickSystem, system?.let { "macOS " + it } ?: "", enabled = mac != null) { choosing = Texts.browserPickSystem }
                                }
                            }
                            GroupFooter(Texts.browserPickNote(pick, target.peer.name, account.team, macs.host) + (blocked?.let { "\n" + it } ?: ""))
                        }
                    }
                }
            }
        }
    }
}

/** 选好了、和现在的不一样（真实硬件不带系统：机型一样就是一样；iPhone 的 BrowserPickSheet.changed） */
private fun changed(pick: AccountBrowser.Pick?, mac: String?, system: String?): Boolean {
    if (pick == null || mac == null) return false
    if (mac == HostMacs.HOST_ID) return mac != pick.model
    return system != null && (mac != pick.model || system != pick.os)
}

/** 一行：左边叫什么、右边现在选的（长的折行）和一个箭头，点了换成它的选单 */
@Composable
private fun PickValueRow(label: String, value: String, enabled: Boolean = true, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(enabled = enabled, role = Role.Button, onClickLabel = "选" + label, onClick = onClick)
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(label, style = Type.body, color = if (enabled) palette.primary else palette.tertiary)
        Text(value, style = Type.body, color = palette.secondary, textAlign = TextAlign.End, modifier = Modifier.weight(1f))
        GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 16.dp)
    }
}

/** 选单：一行一个（编号、写什么），选着的右边一个勾 */
@Composable
private fun PickGroup(options: List<Pair<String, String>>, now: String?, onPick: (String) -> Unit) {
    Group {
        options.forEachIndexed { i, (id, text) ->
            if (i > 0) RowDivider()
            Row(
                Modifier.fillMaxWidth().selectable(selected = id == now, role = Role.RadioButton, onClick = { onPick(id) })
                    .padding(horizontal = 16.dp, vertical = 13.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(text, style = Type.body, color = palette.primary, modifier = Modifier.weight(1f))
                if (id == now) GlyphIcon(Glyph.Check, tint = palette.accent, size = 17.dp)
            }
        }
    }
}

/**
 * 电脑上的 cca 要先问的（iPhone 的 RootView 里那个 alert：重置额度会用掉一次重置机会，一起恢复默认别名列出要改的）：它问的几句原样问，同意的按钮
 * 照 ManageAsk（重置额度是红的「重置」，恢复默认别名是「改回」），同意了带上同意再请一次
 */
@Composable
fun ManageAskDialog(model: AppModel, ask: ManageAsk) {
    AlertDialog(
        onDismissRequest = { model.answer(ask, false) },
        title = { Text(ask.title) },
        text = { Text(listOf(ask.question, ask.detail).filter { it.isNotEmpty() }.joinToString("\n")) },
        confirmButton = {
            TextButton(onClick = { model.answer(ask, true) }) { Text(ask.confirm, color = if (ask.destructive) palette.red else palette.accent) }
        },
        dismissButton = { TextButton(onClick = { model.answer(ask, false) }) { Text("取消") } },
    )
}

/**
 * 一起恢复默认别名之前问优先用哪个 Team 给的（iPhone 的 confirmationDialog，和电脑上的 cca 问的一样）：说明有几个账号在几个 Team 里都有别名，
 * 一个 Team 一个按钮（名字和给了其中几个），「取消」
 */
@Composable
fun AliasTeamsDialog(model: AppModel, ask: AliasResetAsk) {
    AlertDialog(
        onDismissRequest = { model.answerAliasTeams(ask, null) },
        title = { Text(Texts.aliasTeamsTitle) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(ask.message, style = MaterialTheme.typography.bodyMedium)
                Spacer(Modifier.height(8.dp))
                for (t in ask.teams) {
                    TextButton(onClick = { model.answerAliasTeams(ask, t.id) }, modifier = Modifier.fillMaxWidth()) {
                        Text(Texts.aliasTeamOption(t), modifier = Modifier.fillMaxWidth())
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = { model.answerAliasTeams(ask, null) }) { Text("取消") } },
    )
}
