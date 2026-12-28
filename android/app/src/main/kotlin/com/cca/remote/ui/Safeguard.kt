// 一台电脑上每个 Claude 账号触发 SafeGuard 的次数（iPhone 的 SafeguardView.swift；「账号风控」页切换过来的那一样，说明、切换在 Risk.kt）：今天、本周、
// 本月、历史各几次，正建议停一停的在最前；提醒的开关（允许远程管理时能改）；触发以后怎么办。次数、停多久都是电脑上的 cca 算好的，说法在
// Texts.safeguard…，和 iPhone 的一样。账号页的「SafeGuard」一节（SafeguardSection）也在这里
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
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountSafeguard
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostRiskSettings
import com.cca.remote.kit.HostSafeguard
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.SafeguardCounts
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.PageRoute
import com.cca.remote.model.RiskMode

/** 「SafeGuard」：每个 Claude 账号一行，再是提醒的开关、触发以后怎么办。tab：推在哪一页里（点一个账号接着往里推） */
internal fun LazyListScope.safeguardItems(model: AppModel, state: AppState, peer: Peer, host: HostStatus, total: HostSafeguard, now: Double, tab: AppTab) {
    val rows = safeguardOrder(host.accounts, now)
    pageItem("sg list", top = 22.dp) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (!total.on) SafeguardCaption(Texts.safeguardOff + Texts.safeguardOffBelow)
            else if (total.sinceEpoch == null) SafeguardCaption(Texts.safeguardNever)
            if (rows.isEmpty()) {
                SafeguardCaption("电脑上没有可以显示的 Claude 账号。")
            } else {
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile)) {
                    rows.forEachIndexed { i, a ->
                        if (i > 0) RowDivider(56.dp)
                        key(a.id) { SafeguardRow(a, total, now) { model.push(tab, PageRoute.Account(AccountRef(peer.pid, a.id))) } }
                    }
                }
            }
            SafeguardCaption(Texts.safeguardScope(total.sinceEpoch, now) + if (total.unattributed > 0) Texts.safeguardUnattributed(total.unattributed) else "")
        }
    }
    host.riskSettings?.safeguard?.let { item -> pageItem("sg warn", top = 22.dp) { SafeguardWarnCard(model, state, peer, item) } }
    pageItem("sg how", top = 22.dp) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle(Texts.safeguardHowTitle)
            for (t in Texts.safeguardHow) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
                    Text("•", style = Type.callout, color = palette.tertiary, modifier = Modifier.clearAndSetSemantics {})
                    Text(t, style = Type.callout, color = palette.secondary)
                }
            }
        }
    }
}

/** 那一页列哪些、照什么先后（iPhone 的 SafeguardContent.sorted）：Claude 的账号，正建议停一停的在前（停得久的先），再照次数、最近一次、账号的先后 */
internal fun safeguardOrder(accounts: List<AccountStatus>, now: Double): List<AccountStatus> =
    accounts.filter { it.tool == "claude" }.sortedWith(
        compareByDescending<AccountStatus> { it.safeguard?.pausedUntil(now) ?: 0.0 }
            .thenByDescending { it.safeguard?.counts?.total ?: 0 }
            .thenByDescending { it.safeguard?.lastEpoch ?: 0.0 },
    )

/** 灰色的一句说明 */
@Composable
private fun SafeguardCaption(text: String) = Text(text, style = Type.caption, color = palette.secondary)

/** 今天、本周、本月、历史四个数，一样宽；是 0 的淡一点：一眼看到有数的。字很大、一行放不下时两个一行 */
@Composable
private fun SafeguardFigures(c: SafeguardCounts) {
    val all = Texts.safeguardColumns.zip(listOf(c.today, c.week, c.month, c.total))
    val row = @Composable { some: List<Pair<String, Int>> ->
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((name, n) in some) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    Text(name, style = Type.caption, color = palette.secondary, maxLines = 1)
                    Text(
                        "$n 次",
                        style = Type.callout.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits),
                        color = if (n == 0) palette.tertiary else palette.primary,
                        maxLines = 1,
                    )
                }
            }
        }
    }
    FirstThatFits(
        Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = Texts.safeguardCounts(c) },
        { row(all) },
        { Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { for (two in all.chunked(2)) row(two) } },
    )
}

/** 正建议停一停的那一句：橙色的小圆点、停到什么时候、再触发一次停多久；没有、过了的不画 */
@Composable
private fun SafeguardPauseLine(g: AccountSafeguard, now: Double) {
    val until = g.pausedUntil(now) ?: return
    val p = palette
    val line = with(LocalDensity.current) { Type.caption.lineHeight.toDp() }
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
        Box(Modifier.height(line), contentAlignment = Alignment.Center) { Box(Modifier.size(6.dp).background(p.orange, CircleShape)) }
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = p.primary)) { append(Texts.safeguardPause(until, now)) }
                append(" · " + Texts.safeguardNext(g.nextMinutes))
            },
            style = Type.caption,
            color = p.secondary,
        )
    }
}

/** 一个账号：头像、名字、套餐（第三方 API 账号写明），正建议停一停的说停到什么时候，四个数，最近一次和类别。整行点了进这个账号的那一页 */
@Composable
private fun SafeguardRow(a: AccountStatus, total: HostSafeguard, now: Double, open: () -> Unit) {
    val p = palette
    Row(
        Modifier.fillMaxWidth()
            .clickable(onClickLabel = "打开这个账号的页面", role = Role.Button, onClick = open)
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = 14.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AccountAvatar(a, 32.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    Texts.nonEmpty(a.name) ?: "账号",
                    style = Type.callout.copy(fontWeight = FontWeight.SemiBold),
                    color = p.primary,
                    maxLines = 1,
                    overflow = TextOverflow.MiddleEllipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (a.plan.isNotEmpty()) PlanBadge(a.plan, a.tier)
                if (a.isAPI) Text("第三方 API", style = Type.caption, color = p.secondary, maxLines = 1)
            }
            a.safeguard?.let { g ->
                SafeguardPauseLine(g, now)
                SafeguardFigures(total.counts(g.counts, now))
            }
            SafeguardCaption(Texts.safeguardLine(a.safeguard, counted = total.sinceEpoch != null, now = now))
        }
    }
}

/** 提醒的开关和停多久的规矩（iPhone 的 SafeguardWarnCard；开关和「⋯」里「账号风控设置」的是同一个）；不能远程管理的只说开没开 */
@Composable
private fun SafeguardWarnCard(model: AppModel, state: AppState, peer: Peer, item: HostRiskSettings.BoolItem) {
    val blocked = state.manageBlocked(peer)
    val pending = (state.managingOp(peer) as? ManageOp.RiskSafeguard)?.on
    val on = pending ?: item.value
    Tile("提醒", Glyph.Hand) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (state.manageable(peer)) {
                Row(
                    Modifier.fillMaxWidth()
                        .clickable(enabled = blocked == null, role = Role.Switch, onClickLabel = "开关触发 SafeGuard 后的提醒") {
                            model.manage(ManageOp.RiskSafeguard(!on), peer)
                        }
                        .semantics {
                            toggleableState = ToggleableState(on)
                            blocked?.let { stateDescription = (if (on) "开" else "关") + "，" + it }
                        },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(Texts.safeguardWarnLabel, style = Type.callout, color = if (blocked == null) palette.primary else palette.secondary)
                    if (pending != null) Spinner(14.dp)
                    Spacer(Modifier.weight(1f))
                    Switch(
                        checked = on,
                        onCheckedChange = null,
                        enabled = blocked == null,
                        colors = SwitchDefaults.colors(checkedTrackColor = palette.green, checkedBorderColor = palette.green),
                    )
                }
            } else {
                Text(Texts.safeguardWarnNow(on), style = Type.callout.copy(fontWeight = FontWeight.Medium), color = palette.primary)
            }
            SafeguardCaption(Texts.safeguardWarnAbout)
        }
    }
}

/**
 * 账号详情页的「SafeGuard」一节（iPhone 的同一节：Claude 的账号，第三方 API 账号也有）：四个数、最近一次和类别；正建议停一停时说停到什么时候。
 * 没触发过的只写一句
 */
@Composable
fun SafeguardSection(model: AppModel, peer: Peer, account: AccountStatus, total: HostSafeguard, now: Double) {
    val g = account.safeguard
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle(Texts.safeguardTitle, Modifier.weight(1f))
            ManageAction("查看全部账号", "查看全部账号", Glyph.Hand, busy = false, blocked = null, hint = "打开这台电脑的账号风控，看每个 Claude 账号触发过几次") {
                model.openRisk(peer, RiskMode.Safeguard)
            }
        }
        Column(Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (g != null) {
                SafeguardPauseLine(g, now)
                SafeguardFigures(total.counts(g.counts, now))
                SafeguardCaption(Texts.safeguardLine(g, counted = true, now = now))
            } else {
                Text(Texts.safeguardZero(total.on, counted = total.sinceEpoch != null), style = Type.callout, color = palette.secondary)
            }
        }
    }
}
