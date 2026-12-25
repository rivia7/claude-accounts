// 一台电脑上的账号风控、多账号关联图谱与 30 天封号防连坐墓碑（iPhone 的 RiskView.swift，Mac App 侧栏的「账号风控」与账号页的「风控评估」）：
// 按工具分域展示官方账号风险评分、高危关联簇、关联边明细、30 天封号墓碑与已豁免切号提醒仓库；允许远程管理时可直接开关启动前拦截、修改时间窗口、
// 确认/解除封号墓碑以及恢复切号提醒；远程启动命中启动前风控拦截时在手机上弹出 LaunchRiskDialog 供用户选择放行方式或取消启动。
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountRisk
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostRisk
import com.cca.remote.kit.HostRiskSettings
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.LaunchRiskAsk
import com.cca.remote.model.PageRoute

/** tab：推在哪一页里（总览、用量统计、折合金额）：点一个账号接着往里推 */
@Composable
fun RiskPage(model: AppModel, state: AppState, pid: String, tab: AppTab, back: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val peer = state.peers.firstOrNull { it.pid == pid }
    val host = peer?.let { state.status(it) }
    var banConfirm by remember { mutableStateOf<AccountStatus?>(null) }

    PushedPage(model, state, Texts.riskTitle, back) {
        if (peer == null || host == null || host.off || !state.canOpenRisk(peer)) {
            pageItem("none", top = 8.dp) {
                if (peer != null && state.listing(peer) == null) Querying()
                else Text("请将电脑上的 cca 更新到最新版，或确认未取消与这台手机的配对。", style = Type.callout, color = palette.secondary)
            }
            return@PushedPage
        }
        val canManage = state.manageable(peer)
        val known = AccountShelf.knownTools
        val tools = known + (host.accounts.map { it.tool }.toSet() - known.toSet()).sorted()

        pageItem("subtitle", top = 8.dp) {
            Text(Texts.riskPageSubtitle(host, peer.name), style = Type.callout, color = palette.secondary)
        }
        host.riskSettings?.let { settings ->
            pageItem("policy", top = 18.dp) {
                RiskPolicyCard(model, state, peer, settings, canManage)
            }
        }
        for (t in tools) {
            val official = host.accounts.filter { it.tool == t && !it.isAPI }
            val report = host.risk?.tools?.get(t)
            if (official.isNotEmpty() || report?.tombstones?.isNotEmpty() == true || report?.mutedRepos?.isNotEmpty() == true) {
                pageItem("tool " + t, top = 22.dp) {
                    RiskToolGroup(model, state, peer, t, official, report, canManage, tab, now) { banConfirm = it }
                }
            }
        }
        pageItem("uploaded", top = 22.dp) { InfoLabel(UploadedLine.text(listOf(peer to host), now), Glyph.Clock) }
    }

    banConfirm?.let { a ->
        if (peer != null) {
            BanConfirmDialog(
                account = a,
                onConfirm = {
                    banConfirm = null
                    model.manage(ManageOp.RiskBan(a.id), peer)
                },
                onCancel = { banConfirm = null },
            )
        }
    }
}

@Composable
private fun RiskPolicyCard(model: AppModel, state: AppState, peer: Peer, settings: HostRiskSettings, canManage: Boolean) {
    val blocked = state.manageBlocked(peer)
    val pendingIntercept = (state.managingOp(peer) as? ManageOp.RiskIntercept)?.on
    val on = pendingIntercept ?: settings.intercept.value
    Tile("启动前高危冲突拦截", Glyph.LockShield) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (canManage) {
                Row(
                    Modifier.fillMaxWidth()
                        .clickable(enabled = blocked == null, role = Role.Switch, onClickLabel = "开关启动前高危冲突自动拦截") {
                            model.manage(ManageOp.RiskIntercept(!on), peer)
                        }
                        .semantics {
                            toggleableState = ToggleableState(on)
                            blocked?.let { stateDescription = (if (on) "开" else "关") + "，" + it }
                        },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("自动拦截高危冲突", style = Type.callout, color = if (blocked == null) palette.primary else palette.secondary)
                    if (pendingIntercept != null) Spinner(14.dp)
                    Spacer(Modifier.weight(1f))
                    Switch(
                        checked = on,
                        onCheckedChange = null,
                        enabled = blocked == null,
                        colors = SwitchDefaults.colors(checkedTrackColor = palette.green, checkedBorderColor = palette.green),
                    )
                }
                for (k in settings.shown) {
                    val item = settings.items[k] ?: continue
                    RiskKnobRow(model, peer, k, item, blocked)
                }
                if (settings.isCustom) {
                    SmallButton("全部恢复默认", onClick = { model.manage(ManageOp.RiskDefault, peer) }, glyph = Glyph.Undo, enabled = blocked == null)
                }
            } else {
                Text(Texts.riskSettingsNow(settings), style = Type.callout.copy(fontWeight = FontWeight.Medium), color = palette.primary)
            }
            Text(
                "检测同工具出口撞车、Team 跨设备同时活跃、短时跨国跳变、同仓急切与会话跨号污染；30 天内死过同工具账号的烧毁出口始终强制拦截。",
                style = Type.caption,
                color = palette.secondary,
            )
        }
    }
}

@Composable
private fun RiskKnobRow(model: AppModel, peer: Peer, key: String, item: HostRiskSettings.IntItem, blocked: String?) {
    var open by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(Texts.riskKnobShortLabel(key), style = Type.callout, color = palette.primary, modifier = Modifier.weight(1f))
        Box {
            FilterChipLabel(
                Texts.riskKnobChoice(key, item.value, item.defaultValue),
                modifier = Modifier.clickable(enabled = blocked == null, role = Role.Button) { open = true },
            )
            DropdownMenu(open, onDismissRequest = { open = false }) {
                for (n in item.options(item.value)) {
                    val selected = n == item.value
                    DropdownMenuItem(
                        text = { Text(Texts.riskKnobChoice(key, n, item.defaultValue), style = Type.callout) },
                        onClick = {
                            open = false
                            if (!selected) model.manage(ManageOp.RiskKnob(key, n), peer)
                        },
                        enabled = blocked == null,
                        leadingIcon = { Box(Modifier.size(18.dp)) { if (selected) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                        modifier = Modifier.semantics { this.selected = selected },
                    )
                }
            }
        }
    }
}

@Composable
private fun RiskToolGroup(
    model: AppModel,
    state: AppState,
    peer: Peer,
    tool: String,
    accounts: List<AccountStatus>,
    report: HostRisk.ToolReport?,
    canManage: Boolean,
    tab: AppTab,
    now: Double,
    onConfirmBan: (AccountStatus) -> Unit,
) {
    val p = palette
    val blocked = state.manageBlocked(peer)
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                Texts.toolName(tool) + " 官方账号",
                style = Type.title3,
                color = p.primary,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            val c = report?.customItems ?: 0
            if (c > 0) Text("共享 $c 项自定义扩展", style = Type.caption, color = p.secondary)
        }

        val tombs = report?.tombstones.orEmpty()
        if (tombs.isNotEmpty()) {
            Tile("30 天封号防连坐墓碑（${tombs.size} 个生效中）", Glyph.WarningFill) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    for (tb in tombs) {
                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Tag("#" + tb.shortID, color = p.red)
                                Text("封禁账号「${tb.hint}」", style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary, modifier = Modifier.weight(1f))
                                if (canManage) {
                                    SmallButton("撤销墓碑", onClick = { model.manage(ManageOp.RiskUnbanTomb(tool, tb.id), peer) }, enabled = blocked == null)
                                }
                            }
                            Text(Texts.tombstoneMeta(tb, now), style = Type.caption, color = p.secondary)
                        }
                    }
                }
            }
        }

        val clusters = report?.clusters.orEmpty()
        if (clusters.isNotEmpty()) {
            Tile("高危多账号关联簇（关联度 ≥ 70%）", Glyph.People) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (cl in clusters) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Box(Modifier.size(7.dp).background(p.red, CircleShape))
                            Text(cl.names.joinToString(" ↔ "), style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = p.primary, modifier = Modifier.weight(1f))
                            Tag("${cl.names.size} 个互相关联", color = p.red)
                        }
                    }
                    Text("建议立即为簇内每个账号分配独立静态出口，并在电脑上启用 CCA-Chromium 独立浏览器指纹隔离。", style = Type.caption, color = p.secondary)
                }
            }
        }

        if (accounts.isNotEmpty()) {
            val sorted = accounts.sortedByDescending { it.risk?.score ?: 0 }
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(p.tile)) {
                sorted.forEachIndexed { i, a ->
                    if (i > 0) RowDivider(56.dp)
                    key(a.id) {
                        RiskAccountRow(model, peer, a, canManage, blocked, tab) { onConfirmBan(a) }
                    }
                }
            }
        }

        val edges = report?.edges.orEmpty()
        if (edges.isNotEmpty()) {
            Tile("同工具多账号关联边", Glyph.Swap) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    for (e in edges.take(12)) {
                        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text("${e.aName} ↔ ${e.bName}", style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary)
                                Tag("关联度 ${e.pct}%", color = if (e.high) p.red else if (e.pct >= 40) p.orange else null)
                            }
                            if (e.reasons.isNotEmpty()) {
                                Text(e.reasons.joinToString("；") { it.text }, style = Type.caption, color = p.secondary)
                            }
                        }
                    }
                }
            }
        }

        val muted = report?.mutedRepos.orEmpty()
        if (muted.isNotEmpty()) {
            Tile("已豁免短时切号提醒的仓库", Glyph.Bell) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (m in muted) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(m.label, style = Type.callout, color = p.primary, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                            if (canManage) {
                                SmallButton("恢复提醒", onClick = { model.manage(ManageOp.RiskUnmute(tool, m.repo), peer) }, enabled = blocked == null)
                            }
                        }
                    }
                    if (canManage && muted.size > 1) {
                        SmallButton("全部恢复提醒", onClick = { model.manage(ManageOp.RiskUnmute(tool, "all"), peer) }, enabled = blocked == null)
                    }
                }
            }
        }
    }
}

@Composable
private fun RiskAccountRow(
    model: AppModel,
    peer: Peer,
    a: AccountStatus,
    canManage: Boolean,
    blocked: String?,
    tab: AppTab,
    onConfirmBan: () -> Unit,
) {
    val p = palette
    val rk = a.risk
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            Modifier.fillMaxWidth().clickable(onClickLabel = "打开这个账号的页面", role = Role.Button) {
                model.push(tab, PageRoute.Account(AccountRef(peer.pid, a.id)))
            },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            AccountAvatar(a, 32.dp)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        Texts.nonEmpty(a.name) ?: "账号",
                        style = Type.callout.copy(fontWeight = FontWeight.SemiBold),
                        color = p.primary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (a.plan.isNotEmpty()) PlanBadge(a.plan, a.tier)
                    Spacer(Modifier.weight(1f))
                    if (rk != null) Tag(Texts.riskBadgeText(rk), color = p.risk(rk))
                }
                Text(riskRowSummary(rk), style = Type.caption, color = p.secondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (canManage && rk != null && rk.suspect != null && !rk.banned) {
            Row(Modifier.padding(start = 44.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SmallButton("消除疑似", onClick = { model.manage(ManageOp.RiskUnbanAccount(a.id), peer) }, enabled = blocked == null)
                SmallButton("确认封号立碑…", onClick = onConfirmBan, color = p.red, prominent = true, enabled = blocked == null)
            }
        }
    }
}

private fun riskRowSummary(rk: AccountRisk?): String {
    if (rk == null) return "暂无风控数据"
    val first = rk.factors.firstOrNull()
    if (first != null) {
        val link = if (rk.maxLinkPct > 0) " · 最高同工具关联 ${rk.maxLinkPct}%" else ""
        return first.title + link
    }
    return if (rk.maxLinkPct > 0) "未发现单号异常因子 · 最高同工具关联 ${rk.maxLinkPct}%" else "未发现显著风险因子，出口与会话轨迹正常"
}

/** 账号详情页的「风控评估」一节（Mac App 的 RiskSection；仅官方账号有 account.risk 时展示） */
@Composable
fun AccountRiskSection(model: AppModel, state: AppState, peer: Peer, account: AccountStatus, tab: AppTab) {
    val rk = account.risk ?: return
    if (account.isAPI) return
    val p = palette
    val canManage = state.manageable(peer)
    val blocked = state.manageBlocked(peer)
    val hostAccounts = state.status(peer)?.accounts.orEmpty()
    var menuOpen by remember { mutableStateOf(false) }
    var confirmingBan by remember { mutableStateOf(false) }

    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle("风控评估")
            Tag(Texts.riskBadgeText(rk), color = p.risk(rk))
            Spacer(Modifier.weight(1f))
            if (state.canOpenRisk(peer) || canManage) {
                Box {
                    ManageAction("更多", "更多", Glyph.Ellipsis, busy = false, blocked = null, hint = "查看全部关联图谱或标记封号") {
                        menuOpen = true
                    }
                    DropdownMenu(menuOpen, onDismissRequest = { menuOpen = false }) {
                        if (blocked != null && canManage) {
                            DropdownMenuItem(
                                text = { Text(blocked, style = Type.footnote, color = p.secondary) },
                                onClick = {},
                                enabled = false,
                                modifier = Modifier.widthIn(max = 280.dp),
                            )
                        }
                        if (state.canOpenRisk(peer)) {
                            MenuRow("全部关联图谱与防连坐", Glyph.LockShield) {
                                menuOpen = false
                                model.openRisk(peer)
                            }
                        }
                        if (canManage) {
                            if (rk.banned) {
                                MenuRow("解除封号墓碑", Glyph.Undo, enabled = blocked == null) {
                                    menuOpen = false
                                    model.manage(ManageOp.RiskUnbanAccount(account.id), peer)
                                }
                            } else {
                                MenuRow("标记为已封号（开启防连坐）…", Glyph.WarningFill, color = p.red, enabled = blocked == null) {
                                    menuOpen = false
                                    confirmingBan = true
                                }
                            }
                        }
                    }
                }
            }
        }

        val sus = rk.suspect
        if (sus != null && !rk.banned) {
            Banner(
                Glyph.WarningFill,
                p.red,
                "检测到疑似封禁报错（${sus.code}）",
                "${sus.detail}。若核实已被封禁，请立即开启 30 天防连坐保护，阻止其他账号误踩同一烧毁出口或仓库导致连环封禁。",
            ) {
                if (canManage) {
                    SmallButton("误报，消除", onClick = { model.manage(ManageOp.RiskUnbanAccount(account.id), peer) }, enabled = blocked == null)
                    SmallButton("确认被封（防连坐）", onClick = { confirmingBan = true }, color = p.red, prominent = true, enabled = blocked == null)
                }
            }
        }

        Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (rk.factors.isEmpty()) {
                Text("当前未发现显著风险因子（出口环境、会话并发频率与跨账号隔离状态正常）。", style = Type.callout, color = p.secondary)
            } else {
                for (f in rk.factors) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Tag("+${f.points} 分", color = if (f.hard || f.points >= 25) p.red else p.orange)
                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(f.title, style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary)
                            if (f.advice.isNotEmpty()) Text(f.advice, style = Type.caption, color = p.secondary)
                        }
                    }
                }
            }

            if (rk.linked.isNotEmpty()) {
                RowDivider(0.dp)
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("同工具关联账号（最高关联 ${rk.maxLinkPct}%）", style = Type.caption.copy(fontWeight = FontWeight.SemiBold), color = p.secondary)
                    for (item in rk.linked) {
                        val target = hostAccounts.firstOrNull { it.tool == account.tool && !it.isAPI && it.name == item.name }
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Box(Modifier.size(6.dp).background(if (item.high) p.red else if (item.pct >= 40) p.orange else p.secondary, CircleShape))
                            if (target != null) {
                                Text(
                                    item.name,
                                    style = Type.callout.copy(fontWeight = FontWeight.Medium),
                                    color = p.accent,
                                    modifier = Modifier.clickable(role = Role.Button) { model.push(tab, PageRoute.Account(AccountRef(peer.pid, target.id))) },
                                )
                            } else {
                                Text(item.name, style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary)
                            }
                            Text("关联度 ${item.pct}%", style = Type.caption.copy(fontWeight = FontWeight.Medium), color = if (item.high) p.red else p.secondary)
                            if (item.summary.isNotEmpty()) {
                                Text("· ${item.summary}", style = Type.caption, color = p.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            }
        }
    }

    if (confirmingBan) {
        BanConfirmDialog(
            account = account,
            onConfirm = {
                confirmingBan = false
                model.manage(ManageOp.RiskBan(account.id), peer)
            },
            onCancel = { confirmingBan = false },
        )
    }
}

@Composable
private fun BanConfirmDialog(account: AccountStatus, onConfirm: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text("标记封号并开启 30 天防连坐保护") },
        text = {
            Text(
                "确认 ${Texts.toolName(account.tool)} 账号「${Texts.nonEmpty(account.name) ?: "账号"}」已被官方封禁？将立下 30 天脱敏封号墓碑：强拦同工具账号误用其烧毁出口、隔离近期活跃仓库，并向高关联存活号发出防连坐提醒。",
            )
        },
        confirmButton = {
            TextButton(onClick = onConfirm) { Text("确认已封禁（开启防连坐）", color = palette.red) }
        },
        dismissButton = {
            TextButton(onClick = onCancel) { Text("取消") }
        },
    )
}

/** 远程启动命中启动前风控拦截时弹出的确认框（LAUNCHED 的 risk_confirm） */
@Composable
fun LaunchRiskDialog(model: AppModel, ask: LaunchRiskAsk) {
    val body = listOf(ask.prompt.text, ask.prompt.how).map { it.trim() }.filter { it.isNotEmpty() }.joinToString("\n\n")
    AlertDialog(
        onDismissRequest = { model.answerLaunchRisk(ask, null) },
        title = { Text(ask.prompt.title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (body.isNotEmpty()) {
                    Text(body, style = MaterialTheme.typography.bodyMedium)
                    Spacer(Modifier.height(8.dp))
                }
                for (c in ask.prompt.choices) {
                    TextButton(onClick = { model.answerLaunchRisk(ask, c.grant) }, modifier = Modifier.fillMaxWidth()) {
                        Text(c.label, modifier = Modifier.fillMaxWidth())
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = { model.answerLaunchRisk(ask, null) }) { Text("不启动") }
        },
    )
}
