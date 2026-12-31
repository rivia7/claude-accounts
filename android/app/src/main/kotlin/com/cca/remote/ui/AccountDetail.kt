// 一个账号的那一页（iPhone 的 AccountDetailView，照 Mac App 的账号页）：头像、名字、套餐、在哪台电脑、现在怎么样和下一步做什么；用量（5 小时、
// 本周、分模型的，Antigravity 的几组）；每周用量的图（Antigravity 每组一张）；折合金额；网络出口；这个账号在那台电脑上的会话，点一个接入。
// 从折合金额页点进来的（PageRoute.Account 的 cost）打开时滚到「折合金额」那一节。那台电脑让这台手机远程管理时：名字右边的笔改别名（Team 给了
// 别名的还能恢复默认别名），「刷新用量」「重置额度…」、折合金额的「刷新」、「检测模型」、时区跟出口；让这台手机远程启动时会话下面是「新建会话」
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.AccountDropped
import com.cca.remote.kit.AccountNet
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.QuotaSlot
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.UsageWindow
import com.cca.remote.model.AccountFlag
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.BrowserPickTarget
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.Tip
import com.cca.remote.model.costShown
import com.cca.remote.model.sessionsOf
import kotlinx.coroutines.delay

@Composable
fun AccountDetail(
    model: AppModel,
    state: AppState,
    ref: AccountRef,
    focusCost: Boolean,
    back: () -> Unit,
    focusFingerprint: Boolean = false,
    focusActual: Boolean = false,
) {
    val now by rememberNow(state.fetchedAt)
    val list = rememberLazyListState()
    val found = state.account(ref)
    if (found == null) {
        PushedPage(model, state, "账号", back, list = list) {
            val peer = state.peers.firstOrNull { it.pid == ref.pid }
            if (peer != null && state.listing(peer) == null) {
                pageItem("querying", top = 40.dp) { Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { Querying() } }
            } else {
                pageItem("missing", top = 60.dp) {
                    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        GlyphIcon(Glyph.PersonQuestion, tint = palette.secondary, size = 48.dp)
                        Text("找不到这个账号", style = Type.title3, color = palette.primary)
                        Text("电脑上已没有这个账号，或已取消与这台手机的配对。", style = Type.callout, color = palette.secondary, textAlign = TextAlign.Center)
                    }
                }
            }
        }
        return
    }
    val (peer, a) = found
    val host = state.listing(peer)?.status
    val costShows = CostSection.shows(a, host)
    // Team 不再分配、还没定删除还是保留（Mac App 页顶的提示条）：那台电脑让这台手机远程管理时才有；滚到「折合金额」时也要数上它
    val dropped = a.dropped?.takeIf { state.manageable(peer) }
    // 模型检测（Mac App 账号页的「模型检测」一节）：检测过的哪台手机都看得到；那台电脑让这台手机远程管理、这个账号能检测时（fp_can）还能请电脑检测；
    // Team 给的账号、那台电脑是成员的（fp_why 是 admin）说只在管理员设备上检测
    val fpShows = a.fingerprint != null || a.fingerprintBusy != null || a.fingerprintAdminOnly || (state.manageable(peer) && a.fingerprintCan)
    // 实际模型（Mac App 账号页的「实际模型」一节）：Gemini 的官方账号，电脑放上来 act 时有
    val actualShows = AccountDetail.actualShows(a, host)
    val guide by model.guide.state.collectAsState()
    // 滚过了（只在头一次打开时滚：从终端返回时不再滚）
    var focused by rememberSaveable(ref) { mutableStateOf(false) }
    LaunchedEffect(ref, focusCost, focusFingerprint, focusActual) {
        if (focused) return@LaunchedEffect
        // 截图（调试版 TestDriver 的 account-fp、account-actual）：滚到「模型检测」「实际模型」那一节
        if (focusFingerprint && fpShows) {
            focused = true
            delay(250)
            list.animateScrollToItem(AccountDetail.fingerprintIndex(a, dropped = dropped != null, cost = costShows))
            return@LaunchedEffect
        }
        if (focusActual && actualShows) {
            focused = true
            delay(250)
            list.animateScrollToItem(AccountDetail.actualIndex(a, dropped = dropped != null, cost = costShows, fingerprint = fpShows))
            return@LaunchedEffect
        }
        if (!focusCost || !costShows) return@LaunchedEffect
        focused = true
        delay(250)
        list.animateScrollToItem(AccountDetail.costIndex(a, dropped = dropped != null))
    }
    // 每周用量的图右边留出和下面折合金额的纵轴一样宽的一栏：同一周的柱子上下对齐（和 Mac App 一样）
    CompositionLocalProvider(LocalWeeklyGutter provides CostChart.gutterLabels(state.costShown(a.cost), state.costDays)) {
        PushedPage(model, state, Texts.nonEmpty(a.name) ?: "账号", back, list = list) {
            tipItem(model, guide, Tip.Account, AccountDetail.tip(a, manage = state.manageable(peer)), top = 8.dp, bottom = 18.dp)
            pageItem("header", top = 8.dp) { AccountHeader(model, state, peer, a, now) }
            dropped?.let { d -> pageItem("dropped", top = 26.dp) { DroppedSection(model, state, peer, a, d) } }
            pageItem("usage", top = 26.dp) { UsageSection(model, state, a, now, peer) }
            // Antigravity 的额度分几组：每组一节（电脑上的 cca 每组各记一份，和 Mac App 一样）
            if (!a.isAPI) {
                val groups = a.weeksGroups
                if (!groups.isNullOrEmpty()) {
                    for (g in groups) pageItem("weeks " + g.id, top = 26.dp) { WeeklySection(g.weeks, now, g.displayName, host?.weeksLeftOut ?: false) }
                } else {
                    pageItem("weeks", top = 26.dp) { WeeklySection(a.weeks, now, leftOut = host?.weeksLeftOut ?: false) }
                }
            }
            if (costShows) pageItem("cost", top = 26.dp) { CostSection(model, state, a, host, now, peer) }
            // 出口检测（Mac App 账号页的「网络出口」；旧版的 cca 不放上来，没有这一节）
            a.net?.let { net -> pageItem("net", top = 26.dp) { NetSection(a, net, now) } }
            if (fpShows) pageItem("fingerprint", top = 26.dp) { FingerprintSection(model, state, peer, a, now) }
            if (!a.isAPI && a.risk != null) pageItem("risk", top = 26.dp) { AccountRiskSection(model, state, peer, a, state.tab) }
            // SafeGuard：触发过几次、建议停到什么时候（iPhone 账号页的同一节：Claude 的账号，第三方 API 账号也有；电脑放上来 safeguard 时有）
            host?.safeguard?.takeIf { a.tool == "claude" }?.let { total -> pageItem("safeguard", top = 26.dp) { SafeguardSection(model, peer, a, total, now) } }
            if (actualShows) pageItem("actual", top = 26.dp) { ActualModelsSection(a, host?.actualModels, now) }
            // 时区跟出口（Mac App 账号页的同一个开关）：那台电脑让这台手机远程管理、这个账号能切换时才有
            if (state.manageable(peer) && a.exitTz != null) pageItem("tz", top = 26.dp) { ExitTzSection(model, state, peer, a) }
            // 浏览器（Mac App 账号页的「浏览器」一节）：那台电脑让这台手机远程管理、这个账号能备份时才有
            a.browser?.takeIf { state.manageable(peer) }?.let { b -> pageItem("browser", top = 26.dp) { BrowserSection(model, state, peer, a, b, now) } }
            pageItem("sessions", top = 26.dp) { AccountSessions(model, state, peer, a, now) }
        }
    }
}

object AccountDetail {
    /** 电脑正在给这个账号的浏览器做的那一样怎么写（「更多」那里转圈）；没在做、做的是别的是 null */
    fun browserWorking(op: ManageOp?, id: String): String? =
        when {
            op is ManageOp.BrowserBackup && op.account == id -> Texts.browserBackingUp
            op is ManageOp.BrowserRestore && op.account == id -> Texts.browserRestoring
            op is ManageOp.BrowserConfig && op.account == id -> Texts.browserSwitching
            op is ManageOp.BrowserPick && op.account == id -> Texts.browserSwitching
            op is ManageOp.BrowserSyncNow && op.account == id -> Texts.browserSyncing
            else -> null
        }

    /**
     * 「折合金额」那一节是这一页的第几项（iPhone 照它的 id 滚，这边照第几项）：最前面是提示卡片那一项（关掉了也在、是空的），然后是头、
     * Team 不再分配这个账号的那一块（dropped：那台电脑让这台手机远程管理、还没定时才有）、用量、每周用量的一节或几组，再是它
     */
    fun costIndex(a: AccountStatus, dropped: Boolean): Int = 3 + (if (dropped) 1 else 0) + (if (a.isAPI) 0 else a.weeksGroups?.takeIf { it.isNotEmpty() }?.size ?: 1)

    /** 「模型检测」那一节是第几项（截图滚到它）：折合金额那一节的位置，再数上折合金额（cost：有这一节时）、网络出口（有出口检测时） */
    fun fingerprintIndex(a: AccountStatus, dropped: Boolean, cost: Boolean): Int = costIndex(a, dropped) + (if (cost) 1 else 0) + (if (a.net != null) 1 else 0)

    /**
     * 「实际模型」那一节是第几项（截图的 account-actual 滚到它）：模型检测那一节的位置，再数上模型检测（fingerprint：有这一节时）、账号风控
     * （电脑放上来 risk 时）。只有 Gemini 的账号有这一节：它前面不会有 Claude 账号才有的 SafeGuard
     */
    fun actualIndex(a: AccountStatus, dropped: Boolean, cost: Boolean, fingerprint: Boolean): Int =
        fingerprintIndex(a, dropped, cost) + (if (fingerprint) 1 else 0) + (if (!a.isAPI && a.risk != null) 1 else 0)

    /**
     * 「实际模型」那一节出不出现（iPhone 的 ActualModelsSection.shows，Mac App 的 AppModel.actualModelsShown）：Gemini 的官方账号，它自己有记录，
     * 或者那台电脑上有无法识别账号的
     */
    fun actualShows(a: AccountStatus, host: HostStatus?): Boolean = !a.isAPI && a.tool == "agy" && (a.actualModels != null || host?.actualModels != null)

    /** 顶上的提示卡片（照 iPhone 的同一句）：这一页有哪几节、哪些能请电脑做（那台电脑让这台手机远程管理时：manage） */
    fun tip(a: AccountStatus, manage: Boolean = false): String {
        val net = a.net != null
        return "名字下方的提示说明这个账号现在能否使用，以及下一步该做什么（登录、检测出口这类操作要在电脑上做" +
            (if (manage) "；刷新用量、改别名" + (if (a.tool == "codex") "、重置额度" else "") + (if (a.exitTz != null) "、时区跟出口" else "") + (if (a.fingerprintCan) "、检测模型" else "") +
                (if (a.browser != null) "、备份和恢复浏览器资料" else "") + "可以在这一页请电脑做" else "") +
            "）。" +
            if (a.isAPI) {
                (
                    if (a.cost != null) "下方是折合金额（点图上的一根柱子，下面那一行说那一项的细节）" + (if (net) "和接口的连接检测" else "") + "；"
                    else if (net) "下方是接口的连接检测；" else ""
                    ) + "最下面是这个账号在电脑上的会话，点击一个接入。"
            } else {
                "下方是用量、折合金额（点图上的一根柱子，下面那一行说那一项的细节）" + (if (net) "和网络出口" else "") + "；最下面是这个账号在电脑上的会话，点击一个接入。"
            }
    }
}

/**
 * 头像、名字、标签（工具、套餐，登录有问题时是登录状态：和 Mac App 账号页名字下面那一行一样）、哪台电脑（Team 给的账号后面是哪个 Team）；
 * 在用时下面一行说在用什么；再下面是「下一步」那句话（Advice）。那台电脑让这台手机远程管理时右边是改别名的笔（Mac App 上点名字改：交给
 * cca rename，规则由 cca 判断，Team 锁定了别名这类不行的照 cca 说的那句话说）；Team 给了别名的账号（teamAliases 不是空的）这支笔是一个菜单：
 * 改别名、恢复默认别名（Mac App 账号页「更多」里、改别名旁边的那一项）
 */
@Composable
private fun AccountHeader(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, now: Double) {
    val m = AccountMood(a, now)
    val p = palette
    var renaming by rememberSaveable(a.id) { mutableStateOf(false) }
    var draft by rememberSaveable(a.id) { mutableStateOf("") }
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                AccountAvatar(a, 58.dp)
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    // 字大了长的别名折行，不截
                    Text(Texts.nonEmpty(a.name) ?: "账号", style = Type.title2, color = p.primary, maxLines = if (textScale(Type.title2) > 1f) 3 else 1, overflow = TextOverflow.Ellipsis)
                    FirstThatFits(Modifier, { Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { AccountTags(a, m) } }, {
                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { AccountTags(a, m) }
                    })
                    // 哪台电脑；Team 给的账号后面是哪个 Team。放不下一行的（系统的字号大、名字长）换到下一行，不挤成「…」
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
                        itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        SmallLabel(peer.name, Glyph.Computer)
                        a.team?.let { TeamTag(it, state.teamTier(it, peer)) }
                    }
                }
            }
            if (state.manageable(peer)) {
                RenameButton(model, state, peer, a) {
                    draft = a.name
                    renaming = true
                }
            }
        }
        if (m.busy) {
            // 绿只表示在用（和 Mac App 的「在用」标签一样）
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
                GlyphIcon(Glyph.Bolt, tint = p.green, size = 17.dp, modifier = Modifier.padding(top = 2.dp))
                Text(Texts.working(a, now), style = Type.callout, color = p.green)
            }
        }
        AdviceLine(Advice.make(a, m, now))
    }
    if (renaming) {
        RenameDialog(
            peer,
            draft,
            onDraft = { draft = it },
            onSave = {
                renaming = false
                model.manage(ManageOp.Rename(a.id, draft), peer)
            },
            onCancel = { renaming = false },
        )
    }
}

/**
 * 改别名的笔（iPhone 是带边框的圆形按钮）：Team 没给别名的点了就改；给了的点开一个菜单：改别名…、恢复默认别名（只有一个 Team 给了时直接改回它；
 * 几个时先选用哪个 Team 给的：和电脑上的 cca 问的一样，Team 的名字、别名、现在用的是不是它、锁定了没有）。都请电脑运行 cca rename（--team），
 * 结果在底下的提示里说（AppModel.manage）。电脑在做别的（manageBlocked）时灰着
 */
@Composable
private fun RenameButton(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, rename: () -> Unit) {
    val blocked = state.manageBlocked(peer)
    val teams = a.teamAliases
    var open by remember { mutableStateOf(false) }
    // 几个 Team 给了别名：菜单换成选哪个 Team 的那一层（iPhone 的子菜单）
    var picking by remember { mutableStateOf(false) }
    val hint = if (teams.isEmpty()) "请电脑修改这个账号的别名" else "请电脑修改这个账号的别名，或者改回 Team 给的别名"
    Box {
        Box(
            Modifier.size(38.dp).clip(CircleShape).background(palette.chip)
                .clickable(enabled = blocked == null, onClickLabel = hint, role = Role.Button) {
                    if (teams.isEmpty()) {
                        rename()
                    } else {
                        picking = false
                        open = true
                    }
                }
                .semantics {
                    contentDescription = "改别名"
                    blocked?.let { stateDescription = it }
                },
            contentAlignment = Alignment.Center,
        ) { GlyphIcon(Glyph.Pencil, tint = if (blocked == null) palette.accent else palette.tertiary, size = 19.dp) }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            fun reset(team: String) {
                open = false
                model.manage(ManageOp.TeamAlias(a.id, team), peer)
            }
            if (picking) {
                MenuRow("用哪个 Team 给的别名？以后跟着它改", Glyph.Back) { picking = false }
                for (t in teams) MenuRow(t.name, if (t.same) Glyph.Check else Glyph.People, sub = Texts.teamAliasNote(t)) { reset(t.id) }
            } else {
                MenuRow("改别名…", Glyph.Pencil) {
                    open = false
                    rename()
                }
                if (teams.size == 1) {
                    MenuRow("恢复默认别名", Glyph.Undo, sub = Texts.teamAliasOne(teams[0])) { reset(teams[0].id) }
                } else if (teams.size > 1) {
                    MenuRow("恢复默认别名…", Glyph.Undo, more = true) { picking = true }
                }
            }
        }
    }
}

/** 改别名（iPhone 的 alert 里一个输入框）：打开时是现在的名字，留空是去掉别名 */
@Composable
private fun RenameDialog(peer: Peer, draft: String, onDraft: (String) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    val focus = remember { FocusRequester() }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text("改别名") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("请「" + peer.name + "」修改这个账号的别名：登录、资料和端口都不变。留空则去掉别名。")
                OutlinedTextField(
                    draft,
                    onDraft,
                    modifier = Modifier.fillMaxWidth().focusRequester(focus),
                    singleLine = true,
                    placeholder = { Text("别名") },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { onSave() }),
                )
                // 和输入框在同一个组合里（对话框的窗口另外组合）：输入框装上以后才要焦点
                LaunchedEffect(Unit) { focus.requestFocus() }
            }
        },
        confirmButton = { TextButton(onClick = onSave) { Text("保存") } },
        dismissButton = { TextButton(onClick = onCancel) { Text("取消") } },
    )
}

/**
 * Team 不再分配、那台电脑本来就有、还没定删除还是保留的账号（账号的 dropped，cca 3.9.6 起；Mac App 页顶的那一条提示）：「保留」「删除…」
 * 请电脑做（ManageOp.TeamDropped，cca team dropped keep|delete；删除先照电脑上的 cca 问一句，和 cca rm 一样：AppModel.manage 的 dropped_delete；
 * 结果在底下的提示里说），做完了下一轮账号的状态里就没有这一块了。电脑上的 cca 还不能删除（3.9.17 以前，dropped 的 canDelete 是 false）时是
 * 「保留」「移出账号列表」。电脑在做别的（manageBlocked）时不能点
 */
@Composable
private fun DroppedSection(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, dropped: AccountDropped) {
    val blocked = state.manageBlocked(peer)
    val busy = (state.managingOp(peer) as? ManageOp.TeamDropped)?.account == a.id
    val hint = blocked ?: if (dropped.canDelete) "让电脑删除或保留这个账号" else "让电脑把这个账号移出账号列表或保留"
    Column(Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GlyphIcon(Glyph.PersonMinus, tint = palette.orange, size = 20.dp)
            Text(Texts.droppedTitle(dropped), style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = palette.primary, modifier = Modifier.weight(1f, fill = false))
            if (busy) Spinner(16.dp)
        }
        Text(Texts.droppedNote(dropped), style = Type.caption, color = palette.secondary)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            val enabled = blocked == null && !busy
            // 醒目的放在后面（和 iPhone、Mac 一样）：能删除时是「保留」（不丢东西的那一个），还不能删除时是「移出账号列表」
            if (dropped.canDelete) {
                // 红的（iPhone 的 role: .destructive）：删了要重新登录，所以不当醒目的那个；点了先问（电脑上的 cca 问的那几句）
                SmallButton(
                    "删除…", { model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Delete(false)), peer) }, color = palette.red, enabled = enabled, hint = hint,
                )
                SmallButton("保留", { model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Keep), peer) }, enabled = enabled, hint = hint, prominent = true)
            } else {
                SmallButton("保留", { model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Keep), peer) }, enabled = enabled, hint = hint)
                SmallButton("移出账号列表", { model.manage(ManageOp.TeamDropped(a.id, DroppedChoice.Park), peer) }, enabled = enabled, hint = hint, prominent = true)
            }
        }
    }
}

/**
 * 模型检测（Mac App 账号页的「模型检测」一节，查「降智」；iPhone 的 FingerprintSection）：旗舰、次旗舰各一项（结论和回答像要的模型的比例的小标签，
 * 下面是阈值、像什么），再下面是百分比是什么、什么时候在哪台设备上检测的、几点以后可以再检测。那台电脑让这台手机远程管理、这个账号能检测时（fp_can）
 * 标题旁边是「检测模型」：请电脑做（ManageOp.Fingerprint，几分钟；那台电脑上一次只检测一个账号，前面有在检测的要排队；电脑先回「开始做了」，
 * 这一节说「正在检测」，结论在之后的账号状态里）；正在检测、排着队（fpb，在等同一个 Team 里别的设备时说是哪台）、2 小时内检测过（fp 的 next）时灰着。
 * Team 给的账号、那台电脑是那个 Team 的成员时（fp_why 是 admin）只在管理员设备上检测：没有「检测模型」，说是哪个 Team 给的、结论经 Team 同步过来。
 * 结论、阈值、间隔都是电脑上的 cca 定的，这里只照着说、上色
 */
@Composable
private fun FingerprintSection(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, now: Double) {
    val p = palette
    val canRun = state.manageable(peer) && a.fingerprintCan
    val sending = (state.managingOp(peer) as? ManageOp.Fingerprint)?.account == a.id
    val asked = state.fingerprintAsked(peer, a, now)
    val busy = a.fingerprintBusy
    // 电脑说了的（排着队、在检测）以它为准；还没说的（刚请）照请的时候
    val wait = if (busy == null && asked != null) "这个账号正在检测" else Texts.fingerprintWait(a.fingerprint, busy, now)
    val threshold = state.status(peer)?.fpThreshold?.percent(a.tool)
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle("模型检测", Modifier.weight(1f))
            if (canRun) {
                ManageAction(
                    if (busy?.queued == true) "排队中…" else if (asked != null || busy != null) "检测中…" else "检测模型", "请求中…", Glyph.Brain,
                    busy = sending,
                    blocked = wait ?: state.manageBlocked(peer),
                    hint = "请电脑检测这个账号的模型，要几分钟",
                ) { model.manage(ManageOp.Fingerprint(a.id), peer) }
            }
        }
        Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (busy != null) {
                InfoLabel(Texts.fingerprintBusy(busy, now), if (busy.queued) Glyph.Clock else Glyph.Hourglass, tint = p.secondary, style = Type.callout)
            } else if (asked != null) {
                InfoLabel(Texts.fingerprintRunning(asked, now), Glyph.Hourglass, tint = p.secondary, style = Type.callout)
            }
            val f = a.fingerprint
            if (f != null) {
                for (m in f.models) {
                    // 一个系列读屏念成一句（iPhone 的 accessibilityElement(children: .combine)）
                    Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(m.label, style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary)
                            Tag(Texts.fingerprintLabel(m), color = p.fingerprint(m.shownVerdict))
                        }
                        val detail = Texts.fingerprintDetail(m)
                        if (detail.isNotEmpty()) Text(detail, style = Type.caption, color = p.secondary)
                    }
                }
                Texts.fingerprintScale(f, manage = state.manageable(peer) && state.status(peer)?.fpThreshold != null)?.let {
                    Text(it, style = Type.caption, color = p.secondary)
                }
                Text(Texts.fingerprintFooter(f, now), style = Type.caption, color = p.secondary)
                if (a.fingerprintAdminOnly) Text(Texts.fingerprintAdmin(a.team), style = Type.caption, color = p.secondary)
            } else if (asked == null && busy == null) {
                Text(
                    "还没检测过。" + (
                        if (a.fingerprintAdminOnly) {
                            Texts.fingerprintAdmin(a.team)
                        } else {
                            Texts.fingerprintAbout(a.tool, auto = !a.isAPI, threshold = threshold) +
                                (if (canRun) "" else "要马上检测，在电脑上点「检测模型」或运行 " + Texts.fingerprintCommand(a) + "。")
                        }
                        ),
                    style = Type.callout,
                    color = p.secondary,
                )
            }
        }
    }
}

/**
 * 浏览器（Mac App 账号页的「浏览器」一节；账号的状态里的 browser：那台电脑让这台手机远程管理、这个账号能备份时才有）。平时只有一两行：网站看到的是
 * 什么样的电脑（机型、芯片、macOS 的版本）、上次备份的时间和自动同步现在怎么样；备份、恢复、自动同步、指定机型和系统、换回电脑自己原来的配置、跟不跟着自动更新
 * 内核、所有账号放在一起的那一页收在标题右边的「更多」里，要同意的由电脑上的 cca 说清楚、在这里问。只在和 Team 给这个账号定的配置不一样时多一个
 * 「改用 Team 的…」；还没准备好的（差安装、启用哪一步）只说差什么：那几步和换一台 Mac 的导出、导入在电脑上做
 */
@Composable
private fun BrowserSection(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, b: AccountBrowser, now: Double) {
    val p = palette
    val blocked = state.manageBlocked(peer)
    val working = AccountDetail.browserWorking(state.managingOp(peer), a.id)
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle(Texts.browserTitle, Modifier.weight(1f))
            BrowserMenu(model, state, peer, a, b, now, blocked, working)
        }
        Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            b.need?.let { BrowserLine(Texts.browserNeed(it), Texts.browserNeedNote, if (it == "kernel") Glyph.Download else Glyph.Key) }
            // 还没准备好、也没打开过的：不说网站看到的是什么样的电脑
            if (b.need == null || b.id != null) {
                BrowserLine(Texts.browserComputer(b), Texts.browserComputerNote(b, a.team), if (b.chrome) Glyph.Globe else Glyph.Computer) {
                    if (b.config == "differs") {
                        ManageAction(
                            "改用 Team 的…", Texts.browserSwitching, Glyph.Swap,
                            busy = working == Texts.browserSwitching,
                            blocked = blocked,
                            hint = "电脑先问一遍，下次打开这个账号的浏览器时生效",
                        ) { model.manage(ManageOp.BrowserConfig(a.id, team = true, granted = false), peer) }
                    }
                }
            }
            val last = Texts.browserBackedUp(b, now)
            if (last != null || (b.used && b.sync != null)) BrowserLine(last ?: "还没备份过", Texts.browserSyncNote(b), Glyph.Server)
        }
    }
}

/** 一行：图标、主要的那句、下面一句灰的说明，再下面最多一个按钮（读屏把两句念成一句，按钮另外一项） */
@Composable
private fun BrowserLine(title: String, note: String?, glyph: Glyph, action: @Composable () -> Unit = {}) {
    val p = palette
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        GlyphIcon(glyph, tint = p.secondary, size = 14.dp, modifier = Modifier.padding(top = 2.dp))
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(title, style = Type.callout, color = p.primary)
                if (note != null) Text(note, style = Type.caption, color = p.secondary)
            }
            action()
        }
    }
}

/**
 * 「更多」：在电脑上备份、恢复到哪一份（点了换成那几份的一层）；立即和云端同步；自动同步、跟不跟着自动更新内核（开着时右边一个勾）；指定机型和系统（另开一页选：
 * BrowserPickScreen）、换回电脑自己原来的配置；所有账号放在一起的那一页（Mac App 的 BrowserMenu；导出、导入，自己挑云端的哪一份在电脑上做）。请不了时
 * 各项灰着（打开一页的那一项除外），最上面一行说为什么；电脑正在给这个账号的浏览器做一样时写「正在备份…」这些、转圈。inPage：在所有账号的那一页
 * （BrowsersPage）的一行里，自动同步的开关、「机型和系统…」已经放在行里了
 */
@Composable
internal fun BrowserMenu(
    model: AppModel, state: AppState, peer: Peer, a: AccountStatus, b: AccountBrowser, now: Double, blocked: String?, working: String?, inPage: Boolean = false,
) {
    var open by remember { mutableStateOf(false) }
    var picking by remember { mutableStateOf(false) }
    val ok = blocked == null
    val hint = if (inPage) "备份、恢复、同步这个账号的浏览器" else "备份、恢复、同步这个账号的浏览器，指定机型和系统"
    Box {
        ManageAction("更多", working ?: "更多", Glyph.Ellipsis, busy = working != null, blocked = null, hint = hint) {
            picking = false
            open = true
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            fun act(op: ManageOp) {
                open = false
                model.manage(op, peer)
            }
            if (blocked != null) {
                DropdownMenuItem(
                    text = { Text(blocked, style = Type.footnote, color = palette.secondary) },
                    onClick = {},
                    enabled = false,
                    modifier = Modifier.widthIn(max = 280.dp),
                )
            }
            if (picking) {
                MenuRow("恢复到", Glyph.Back) { picking = false }
                for (bk in b.backups) {
                    MenuRow(Texts.browserBackupItem(bk, now) + "…", if (bk.auto == null) Glyph.Server else Glyph.Clock, enabled = ok) {
                        act(ManageOp.BrowserRestore(a.id, bk.id, false))
                    }
                }
            } else {
                MenuRow(Texts.browserBackupTitle, Glyph.Server, sub = Texts.browserBackupNote, enabled = ok && b.used) { act(ManageOp.BrowserBackup(a.id)) }
                if (b.backups.isNotEmpty()) MenuRow("恢复到", Glyph.Clock, more = true, enabled = ok) { picking = true }
                val sync = state.browserSyncOn(peer, a)
                // 每台电脑都有；那台电脑上还没用过的也能按：换上云端的那一份
                if (sync != null && state.status(peer)?.browserNowOne == true) {
                    MenuRow(Texts.browserSyncOneTitle, Glyph.CloudSync, enabled = ok && sync) { act(ManageOp.BrowserSyncNow(a.id)) }
                }
                // 点一下请电脑改（结果在底下的提示里说）；之后照下一轮账号的状态
                if (sync != null && !inPage) {
                    MenuRow(Texts.browserSyncTitle, Glyph.Cloud, sub = Texts.browserSyncShort, enabled = ok, checked = sync) { act(ManageOp.BrowserSync(a.id, !sync)) }
                }
                if (!inPage && b.pick != null && state.status(peer)?.macs != null) {
                    MenuRow(Texts.browserPick, Glyph.Computer, enabled = ok) {
                        open = false
                        model.openBrowserPick(BrowserPickTarget(peer, a.id))
                    }
                }
                if (inPage && b.config == "differs") {
                    MenuRow("改用 Team 的…", Glyph.Swap, enabled = ok) { act(ManageOp.BrowserConfig(a.id, team = true, granted = false)) }
                }
                if (b.ownKept) {
                    MenuRow("换回电脑自己原来的配置…", Glyph.Undo, enabled = ok) { act(ManageOp.BrowserConfig(a.id, team = false, granted = false)) }
                }
                b.kernel?.let { k ->
                    MenuRow(Texts.browserKernelAuto, Glyph.Refresh, sub = Texts.browserKernelNow(k), enabled = ok, checked = k.auto) {
                        act(ManageOp.BrowserKernel(a.id, !k.auto))
                    }
                }
                // 只是打开一页：电脑暂时请不了时也看得到
                if (!inPage && state.canOpenBrowsers(peer)) {
                    MenuRow(Texts.browsersTitle, Glyph.Board) {
                        open = false
                        model.openBrowsers(peer)
                    }
                }
            }
        }
    }
}

/**
 * 时区跟出口（Mac App 账号页的同一个开关，cca tz 账号 on|off）：开着时那台电脑给这个账号开的浏览器和桌面 App 用出口所在地的时区。拨一下请电脑改
 * （ManageOp.ExitTz，结果在底下的提示里说：AppModel.manage）；等电脑回话时开关显示要改成的样子、转圈，之后照下一轮账号的状态。电脑在做别的
 * （manageBlocked）时不能拨。和出口对不上时下面写着哪里对不上（exitDiff，Mac App 上同一句）
 */
@Composable
private fun ExitTzSection(model: AppModel, state: AppState, peer: Peer, a: AccountStatus) {
    val blocked = state.manageBlocked(peer)
    // 正在改这个账号的：显示要改成的样子
    val pending = (state.managingOp(peer) as? ManageOp.ExitTz)?.takeIf { it.account == a.id }?.on
    val on = pending ?: a.exitTz ?: true
    Column(Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            Modifier.fillMaxWidth()
                // 开关的样子（读屏说开、关）加上点了做什么（iPhone 的 accessibilityHint；toggleable 带不上说明）：拨一下是请电脑改
                .clickable(enabled = blocked == null, role = Role.Switch, onClickLabel = "请电脑切换这个账号的浏览器和 App 用不用出口所在地的时区") {
                    model.manage(ManageOp.ExitTz(a.id, !on), peer)
                }
                .semantics {
                    toggleableState = ToggleableState(on)
                    blocked?.let { stateDescription = (if (on) "开" else "关") + "，" + it }
                },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("时区跟出口", style = Type.callout, color = if (blocked == null) palette.primary else palette.secondary)
            if (pending != null) Spinner(14.dp)
            Spacer(Modifier.weight(1f))
            Switch(
                checked = on,
                onCheckedChange = null,
                enabled = blocked == null,
                colors = SwitchDefaults.colors(checkedTrackColor = palette.green, checkedBorderColor = palette.green),
            )
        }
        Text(Texts.exitTzNote, style = Type.caption, color = palette.secondary)
        a.exitDiff?.takeIf { pending == null }?.let {
            if (it.muted) InfoLabel(it.text) else InfoLabel(it.text, Glyph.WarningFill, tint = palette.orange)
        }
    }
}

/** 哪个工具（Claude、ChatGPT、Gemini）、套餐（第三方 API 账号写「第三方 API」和它的模型）；登录有问题时说登录状态 */
@Composable
private fun AccountTags(a: AccountStatus, m: AccountMood) {
    Tag(Texts.toolName(a.tool))
    if (a.isAPI) {
        Tag("第三方 API", Glyph.Key, Brand.blue)
        a.model?.let { Tag(it) }
    } else if (a.plan.isNotEmpty()) {
        PlanBadge(a.plan, a.tier)
    }
    when (m.trouble) {
        AccountTrouble.LoggedOut -> Tag("未登录", color = SystemGray)
        AccountTrouble.WrongAccount -> Tag("登录的不是这个账号", color = palette.orange)
        AccountTrouble.Expired -> Tag(Texts.usageError("auth"), color = palette.orange)
        else -> {}
    }
}

/** 一行小灰字，前面一个小图标（哪台电脑） */
@Composable
private fun SmallLabel(text: String, glyph: Glyph) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        GlyphIcon(glyph, tint = palette.secondary, size = 13.dp)
        Text(text, style = Type.caption, color = palette.secondary, maxLines = 3, overflow = TextOverflow.Ellipsis)
    }
}

/**
 * 账号页顶上那句话（Mac App 的 Advice）：这个账号现在能不能用、下一步做什么。只照 AccountMood 说，不重算规则；先后照 Mac App 的 Diagnosis.all
 * （取最要紧的那一条）：登录的问题、建议先用（只在没有挡路的问题时有）、出口有问题、额度用完（哪个窗口、几点恢复）、快用完（哪个窗口、用了多少、
 * 几点重置）、套餐过时、没装桌面 App、纯净度偏低、可能泄露、没检测过出口。登录、检测出口、同步路由器要在电脑上做（写上在电脑上点哪个、运行哪条
 * 命令）；端口池的实况（端口连不上、节点选错了）排在出口前面，那台电脑的界面 App 开着时才有
 */
data class Advice(val level: Level, val text: String) {
    /** Suggest：建议（建议先用），不是问题；Info：只是提示（套餐过时、没装桌面 App、没检测过出口）；Bad：用不了（出口有问题） */
    enum class Level { Ok, Suggest, Info, Warn, Bad }

    companion object {
        fun make(a: AccountStatus, m: AccountMood, now: Double): Advice {
            when (m.trouble) {
                AccountTrouble.LoggedOut -> return Advice(Level.Warn, "这个账号未登录：请在电脑上运行 " + Texts.loginCommand(a) + "，按提示登录。")
                AccountTrouble.WrongAccount -> return Advice(Level.Warn, "登录的不是这个账号：请在电脑上运行 " + Texts.loginCommand(a) + "，换成这个账号重新登录。")
                AccountTrouble.Expired -> return Advice(Level.Warn, "登录已失效（比如改过密码）：请在电脑上运行 " + Texts.loginCommand(a) + "，按提示重新登录。")
                else -> {}
            }
            // 建议先用只在没有挡路的问题时有（AccountMood），有就排最前（Mac App 一样）
            m.useFirst?.let { return Advice(Level.Suggest, Texts.useFirst(it, now) + "。") }
            val check = "在电脑上点「" + (if (a.isAPI) "检测连接" else "检测出口") + "」（或运行 " + Texts.checkCommand(a) + "）"
            when (val t = m.trouble) {
                AccountTrouble.PortClosed -> return Advice(Level.Bad, "这个账号的端口无法连接：请在电脑上点「同步路由器」（或运行 cca router sync），仍不行请检查路由器。")
                AccountTrouble.WrongNode -> return Advice(Level.Warn, "路由器给这个账号选错了节点：在电脑上点「同步路由器」（或运行 cca router sync）就能修好。")
                is AccountTrouble.Exit -> {
                    val why = a.net?.why?.let { "（" + it + "）" } ?: ""
                    return Advice(Level.Bad, "出口有问题：" + Texts.healthResult(t.result, t.region) + why + "。" + check + "重新检测。")
                }
                is AccountTrouble.UsedUp -> {
                    val b = a.blocking(now)
                    val name = b?.let { UsageText.window(it.slot) + "的" } ?: ""
                    val back = b?.resetsEpoch?.let { "，" + UsageText.backAt(it, now) } ?: ""
                    return Advice(Level.Warn, name + "额度已用完" + back + "。可以先换个账号。")
                }
                else -> {}
            }
            if (m.nearLimit) {
                pressed(a, now)?.let { (slot, w, pct) ->
                    val whenText = w.resetsEpoch?.let { "，" + Texts.resetText(it, now) } ?: ""
                    return Advice(Level.Warn, UsageText.window(slot) + "的额度即将用完（" + Texts.percent(pct) + whenText + "）。可以先换个账号。")
                }
            }
            m.safeguardUntil?.let { return Advice(Level.Warn, Texts.safeguardAdvice(it, now)) }
            m.outdatedPlan?.let { old ->
                return Advice(Level.Info, Texts.outdatedLoginPlan(old, a.plan) + "：在电脑上运行 " + Texts.loginCommand(a) + " 重新登录后会更新。")
            }
            for (f in m.flags) {
                when (f) {
                    AccountFlag.NearLimit -> continue
                    AccountFlag.NoApp -> return Advice(Level.Info, Texts.canWhy("app_missing", a.tool) + "：可以先在电脑上用网页版。")
                    AccountFlag.LowPurity -> return Advice(Level.Warn, "出口 IP 的纯净度偏低，用的时候注意风险。")
                    AccountFlag.Leak -> return Advice(Level.Warn, "DNS 或 WebRTC 可能泄露，详情看下面的网络出口。")
                    AccountFlag.NeverChecked -> return Advice(
                        Level.Info,
                        if (a.isAPI) "第一次使用这个接口？" + check + "检查能否连接。" else "第一次使用这个账号？先" + check + "，查看出口位置和纯净度。",
                    )
                }
            }
            return Advice(Level.Ok, "一切正常。")
        }

        /** 快用完了的那个窗口（90% 以上、还没重置，5 小时在前：和 AccountStatus.nearLimit 同一个规则） */
        private fun pressed(a: AccountStatus, now: Double): Triple<QuotaSlot, UsageWindow, Double>? {
            for (sw in a.usage?.pressureWindows(now) ?: emptyList()) {
                val w = sw.window ?: continue
                val pct = w.utilization ?: continue
                if (!w.isReset(now) && pct >= 90) return Triple(sw.slot, w, pct)
            }
            return null
        }
    }
}

/**
 * 「下一步」那句话：图标、颜色跟着轻重（和 Mac App 的 AdviceLine 一样：正常是绿的勾，建议先用是强调色的沙漏，提示是强调色的 i，要处理的是橙色的叹号，
 * 用不了的是红色的八角形）
 */
@Composable
fun AdviceLine(advice: Advice) {
    val p = palette
    val (glyph, color) = when (advice.level) {
        Advice.Level.Ok -> Glyph.CheckFill to p.green
        Advice.Level.Suggest -> Glyph.HourglassFill to p.accent
        Advice.Level.Info -> Glyph.InfoFill to p.accent
        Advice.Level.Warn -> Glyph.ExclamationFill to p.orange
        Advice.Level.Bad -> Glyph.OctagonX to p.red
    }
    Row(
        Modifier.fillMaxWidth().background(color.copy(alpha = 0.08f), RoundedCornerShape(12.dp)).padding(horizontal = 14.dp, vertical = 10.dp)
            .semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        GlyphIcon(glyph, tint = color, size = 18.dp, modifier = Modifier.padding(top = 1.5.dp))
        Text(advice.text, style = Type.callout, color = p.primary)
    }
}

/**
 * 这个账号在那台电脑上开着的会话（照会话说明里的账号摘要认）：点一个接入，终端推到这一页上面，返回时回到这里；长按弹出菜单（只看、结束）。
 * 那台电脑让这台手机远程启动、有用得了这个账号的模板时，下面是「新建会话」（先选好这个账号，LaunchSheet）
 */
@Composable
private fun AccountSessions(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, now: Double) {
    val l = state.listing(peer)
    val sessions = l?.sessionsOf(a) ?: emptyList()
    val launcher = state.launcher(peer)
    val templates = state.launchTemplates(peer, a)
    var menuFor by remember { mutableStateOf<String?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionTitle("会话")
        if (sessions.isEmpty()) {
            Text(
                AccountSessions.empty(a, launch = launcher != null && templates.isNotEmpty(), remoteOff = l?.status?.remoteOn == false),
                style = Type.callout,
                color = palette.secondary,
                modifier = Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp),
            )
        } else {
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile)) {
                sessions.forEachIndexed { i, s ->
                    if (i > 0) RowDivider(36.dp)
                    SessionRow(
                        model, state, peer, s, now,
                        menu = menuFor == s.sid,
                        onMenu = { open -> menuFor = if (open) s.sid else null },
                        swipable = false,
                    )
                }
            }
        }
        if (launcher != null && templates.isNotEmpty()) {
            SmallButton(
                "新建会话",
                onClick = { model.openLaunch(LaunchTarget(peer, a.id)) },
                glyph = Glyph.Plus,
                enabled = launcher.usable,
                hint = if (launcher.usable) "用这个账号在电脑上启动一个新会话" else if (launcher.busy) "电脑没有回应（可能已休眠）" else "电脑暂时没有连接服务器",
            )
            if (!launcher.usable) {
                Text("电脑暂时收不到启动请求（可能已休眠、断网，或远程启动的后台进程没有运行）。", style = Type.caption, color = palette.secondary)
            }
        }
    }
}

object AccountSessions {
    /**
     * 没有会话时那句话：怎么启动一个。那台电脑上没装这个工具的命令时终端里起不来；「远程会话」的开关关着时终端里启动的接不上
     * （远程启动的照样接得上：它总是放进宿主里）。launch：能在这里「新建会话」
     */
    fun empty(a: AccountStatus, launch: Boolean, remoteOff: Boolean): String {
        val none = "电脑上暂无这个账号可接入的会话。"
        val launchHint = if (launch) "点「新建会话」在电脑上启动一个" else ""
        if (a.whyCLI == "tool_missing") {
            return none + Texts.canWhy("tool_missing", a.tool) + "，无法在终端里启动这个账号" + (if (launch) "；可以" + launchHint else "") + "。"
        }
        if (remoteOff) {
            return none + (if (launch) launchHint + "；" else "") + "电脑上「远程会话」的开关关着，在终端里启动的会话接不上：先在电脑上打开它（或运行 cca remote on）。"
        }
        return none + (
            if (launch) launchHint + "，或在电脑的终端里运行 " + Texts.launchCommand(a) + "。"
            else "在电脑的终端里运行 " + Texts.launchCommand(a) + " 启动一个，就会显示在这里。"
            )
    }
}

/**
 * 网络出口（Mac App 账号页「网络出口」一节里出口检测的那一部分）：最近一次检测的结果（标题旁边）、纯净度、DNS / WebRTC 的泄露检测、什么时候测的、
 * 过时了没有。线路（端口、节点、出口 IP、运营商）手机上没有：电脑不放上来；检测要在电脑上做（「检测出口」，或者运行 cca check 账号）
 */
@Composable
private fun NetSection(a: AccountStatus, net: AccountNet, now: Double) {
    val p = palette
    // 旧结果（过时、换了节点）是灰的：它说的不是现在的出口（和 Mac App 一样）
    val dim = net.stale || !net.applies
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle("网络出口", Modifier.weight(1f))
            if (net.checked) Tag(Texts.healthResult(net.result, net.region), color = if (dim) SystemGray else p.health(net.result))
        }
        Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (!net.checked) {
                Text(
                    if (a.isAPI) "尚未检测。在电脑上点「检测连接」（或运行 " + Texts.checkCommand(a) + "），检查接口能否连接。"
                    else "尚未检测。在电脑上点「检测出口」（或运行 " + Texts.checkCommand(a) + "），查看这个账号的出口 IP、地区、纯净度，以及 DNS / WebRTC 是否有泄露风险。",
                    style = Type.callout,
                    color = p.secondary,
                )
            } else {
                if (!net.applies) InfoLabel("节点已更换：这是旧节点的结果，请在电脑上重新检测新的出口。", Glyph.Swap, tint = p.primary, style = Type.callout)
                if (!a.isAPI && (net.trust != null || net.dns != null || net.webrtc != null)) {
                    // 一行放不下时纯净度单独一行、DNS 和 WebRTC 一行，再放不下才一个一行
                    FirstThatFits(
                        Modifier,
                        { Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { TrustTag(net, dim); LeakTags(net, dim) } },
                        {
                            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                TrustTag(net, dim)
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { LeakTags(net, dim) }
                            }
                        },
                        { Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { TrustTag(net, dim); LeakTags(net, dim) } },
                    )
                }
                net.why?.let { Text("原因：" + it + "。", style = Type.callout, color = p.secondary) }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    net.checkedEpoch?.let { Text(Texts.agoPhrase(now - it) + (if (net.atLaunch) "启动时检测" else "检测"), style = Type.caption, color = p.secondary) }
                    if (net.stale) InfoLabel("结果已经过时", Glyph.ClockAlert, tint = p.orange)
                }
            }
        }
    }
}

/** 纯净度的小标签（Mac App 的 HealthSummary：颜色跟着检测的结果） */
@Composable
private fun TrustTag(net: AccountNet, dim: Boolean) {
    val t = net.trust ?: return
    Tag("纯净度 " + t + (net.trustLabel?.let { " · " + it } ?: ""), color = if (dim) SystemGray else palette.health(net.result))
}

/** 泄露检测的小标签（Mac App 的 HealthSummary：有泄露检测时 DNS、WebRTC 两个都放） */
@Composable
private fun LeakTags(net: AccountNet, dim: Boolean) {
    if (net.dns == null && net.webrtc == null) return
    Tag(Texts.leak(net.dns, "DNS"), color = if (dim) SystemGray else palette.leak(net.dns))
    Tag(Texts.leak(net.webrtc, "WebRTC"), color = if (dim) SystemGray else palette.leak(net.webrtc))
}
