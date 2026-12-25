// 一台电脑上的 Claude 墓碑（iPhone 的 CemeteryView.swift，Mac App 侧栏的「Claude 墓碑」；从总览那台电脑的「⋯」或「账号风控」页推进来）：Claude 账号一般能用多久——
// 几个在用、几个被封了、存活率、各用了多久；下面是已封号的、在用的、已移出或删除的各一个列表。说法在 Texts.cemetery…，和 iPhone 的一样
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.PageRoute

/** tab：推在哪一页里（总览、用量统计、折合金额）：点一个账号接着往里推 */
@Composable
fun CemeteryPage(model: AppModel, state: AppState, pid: String, tab: AppTab, back: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val peer = state.peers.firstOrNull { it.pid == pid }
    val host = peer?.let { state.status(it) }
    val cm = host?.cemetery
    var order by remember { mutableStateOf(HostCemetery.SortOrder.Recent) }

    PushedPage(model, state, Texts.cemeteryTitle, back) {
        if (peer == null || host == null || host.off || cm == null) {
            pageItem("none", top = 8.dp) {
                if (peer != null && state.listing(peer) == null) Querying() else CemeteryNote(Texts.cemeteryEmptyText)
            }
            return@PushedPage
        }
        pageItem("intro", top = 8.dp) { CemeteryNote(Texts.cemeteryIntro) }
        pageItem("summary", top = 16.dp) { CemeterySummary(cm) }
        if (cm.buckets.any { it.total > 0 }) {
            pageItem("buckets", top = 18.dp) { CemeteryBucketsTile(cm.buckets) }
        }
        pageItem("tombs", top = 20.dp) { CemeteryTombsSection(model, state, peer, cm, order, now) { order = it } }
        if (cm.active.isNotEmpty()) {
            pageItem("active", top = 20.dp) {
                CemeterySection("在用（${cm.activeAccounts}）") {
                    CemeteryRows(cm.active, Texts.cemeteryRest(cm.activeAccounts, cm.active.size), divider = 56.dp) { a ->
                        CemeteryActiveRow(a, host.accounts.firstOrNull { it.id == a.id }, now) {
                            model.push(tab, PageRoute.Account(AccountRef(peer.pid, a.id)))
                        }
                    }
                }
            }
        }
        if (cm.retired.isNotEmpty()) {
            pageItem("retired", top = 20.dp) {
                CemeterySection("已移出或删除（${cm.retiredAccounts}）") {
                    CemeteryNote(Texts.cemeteryRetiredNote + if (state.manageable(peer)) Texts.cemeteryRetiredMark else "")
                    CemeteryRows(cm.retired, Texts.cemeteryRest(cm.retiredAccounts, cm.retired.size)) { CemeteryGoneRow(model, state, peer, it, now) }
                }
            }
        }
        pageItem("uploaded", top = 22.dp) { InfoLabel(UploadedLine.text(listOf(peer to host), now), Glyph.Clock) }
    }
}

/** 最上面那几格：几个账号、存活率；有账号被封了才有「48 小时内被封」和「封号前的折合金额」 */
@Composable
private fun CemeterySummary(cm: HostCemetery) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        CemeteryTile("账号", Glyph.People, Texts.cemeteryAccounts(cm))
        CemeteryRateTile(Texts.cemeteryRates(cm))
        if (cm.bannedAccounts > 0) {
            CemeteryTile("48 小时内被封", Glyph.Bolt, Texts.cemeteryEarly(cm))
            Texts.cemeteryCost(cm)?.let { CemeteryTile("封号前的折合金额", Glyph.Dollar, it) }
        }
        Text(Texts.cemeteryRateNote, style = Type.caption, color = palette.secondary)
    }
}

/** 一格：标题、大字一行、小字一行 */
@Composable
private fun CemeteryTile(title: String, glyph: Glyph, text: Pair<String, String>) {
    Column(cemeteryTile(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        CemeteryTileTitle(title, glyph)
        Text(text.first, style = Type.title3, color = palette.primary)
        Text(text.second, style = Type.caption, color = palette.secondary)
    }
}

/** 「存活率」：四段并排，上面百分之几、下面用满多久 */
@Composable
private fun CemeteryRateTile(rates: List<Pair<String, String>>) {
    Column(cemeteryTile(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        CemeteryTileTitle("存活率", Glyph.Gauge)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((span, pct) in rates) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(pct, style = Type.title3, color = palette.primary, maxLines = 1)
                    Text(span, style = Type.caption, color = palette.secondary, maxLines = 1)
                }
            }
        }
    }
}

@Composable
private fun CemeteryTileTitle(title: String, glyph: Glyph) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        GlyphIcon(glyph, tint = palette.secondary, size = 14.dp)
        Text(title, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = palette.secondary)
    }
}

@Composable
private fun cemeteryTile(): Modifier = Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp).semantics(mergeDescendants = true) {}

/** 「账号用了多久」：一段一行，已封号的红、在用的绿 */
@Composable
private fun CemeteryBucketsTile(rows: List<HostCemetery.Bucket>) {
    val p = palette
    val top = maxOf(rows.maxOf { it.total }, 1)
    Tile("账号用了多久", Glyph.ChartBar) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
                LegendDot(p.red, "已封号（${rows.sumOf { it.banned }}）")
                LegendDot(p.green, "在用（${rows.sumOf { it.active }}）")
            }
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                for (b in rows) {
                    Row(
                        Modifier.fillMaxWidth().clearAndSetSemantics {
                            contentDescription = "用了 ${b.label}：已封号 ${b.banned} 个，在用 ${b.active} 个"
                        },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(b.label, style = Type.footnote, color = p.primary, maxLines = 1, modifier = Modifier.width(76.dp))
                        CemeteryBucketBar(b, top, Modifier.weight(1f))
                        Text(
                            "封号 ${b.banned} · 在用 ${b.active}",
                            style = Type.caption2,
                            color = p.secondary,
                            textAlign = TextAlign.End,
                            maxLines = 1,
                            modifier = Modifier.width(96.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CemeteryBucketBar(b: HostCemetery.Bucket, top: Int, modifier: Modifier) {
    val p = palette
    val shape = RoundedCornerShape(5.dp)
    val rest = (top - b.total).toFloat()
    Row(
        modifier.height(9.dp).clip(shape).background(p.chip),
        horizontalArrangement = Arrangement.spacedBy(if (b.banned > 0 && b.active > 0) 2.dp else 0.dp),
    ) {
        for ((n, color) in listOf(b.banned to p.red, b.active to p.green)) {
            if (n > 0) Box(Modifier.weight(n.toFloat()).fillMaxHeight().clip(shape).background(color.copy(alpha = 0.85f)))
        }
        if (rest > 0f) Spacer(Modifier.weight(rest))
    }
}

@Composable
private fun LegendDot(color: Color, text: String) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(Modifier.size(7.dp).background(color, CircleShape))
        Text(text, style = Type.caption, color = palette.secondary)
    }
}

@Composable
private fun CemeteryNote(text: String) {
    Text(text, style = Type.callout, color = palette.secondary)
}

/** 一节：标题（右边可能有排序），下面是说明和列表 */
@Composable
private fun CemeterySection(title: String, action: @Composable () -> Unit = {}, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = Type.title3, color = palette.primary, modifier = Modifier.weight(1f).semantics { heading() })
            action()
        }
        content()
    }
}

/** 几行放在一张卡片里；没列全的说一句 */
@Composable
private fun <T> CemeteryRows(items: List<T>, rest: String?, divider: Dp = 16.dp, row: @Composable (T) -> Unit) {
    if (items.isNotEmpty()) {
        Column(Modifier.fillMaxWidth().tile(palette.tile)) {
            items.forEachIndexed { i, item ->
                if (i > 0) RowDivider(start = divider)
                row(item)
            }
        }
    }
    if (rest != null) Text(rest, style = Type.caption, color = palette.secondary)
}

/** 「已封号」：能换先后，没有时说怎么记 */
@Composable
private fun CemeteryTombsSection(
    model: AppModel,
    state: AppState,
    peer: Peer,
    cm: HostCemetery,
    order: HostCemetery.SortOrder,
    now: Double,
    onOrder: (HostCemetery.SortOrder) -> Unit,
) {
    val sorted = cm.sortedTombs(order)
    CemeterySection(
        if (cm.bannedAccounts == 0) "已封号" else "已封号（${cm.bannedAccounts}）",
        action = { if (sorted.size > 1) CemeteryOrderMenu(order, onOrder) },
    ) {
        if (cm.bannedAccounts == 0) {
            CemeteryNote(Texts.cemeteryNoBans)
        } else {
            if (sorted.any { it.protected }) CemeteryNote(Texts.cemeteryBannedNote)
            CemeteryRows(sorted, Texts.cemeteryRest(cm.bannedAccounts, sorted.size)) { CemeteryGoneRow(model, state, peer, it, now) }
        }
    }
}

@Composable
private fun CemeteryOrderMenu(order: HostCemetery.SortOrder, onOrder: (HostCemetery.SortOrder) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        FilterChipLabel(Texts.cemeterySortLabel(order), modifier = Modifier.clickable(role = Role.Button) { open = true })
        DropdownMenu(open, onDismissRequest = { open = false }) {
            for (o in HostCemetery.SortOrder.entries) {
                DropdownMenuItem(
                    text = { Text(Texts.cemeterySortLabel(o), style = Type.callout) },
                    onClick = {
                        open = false
                        onOrder(o)
                    },
                    leadingIcon = { Box(Modifier.size(18.dp)) { if (o == order) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                    modifier = Modifier.semantics { selected = o == order },
                )
            }
        }
    }
}

/** 不在用了的一个账号：叫什么、花了多少、用了多久、为什么；允许远程管理时，在那台电脑上标记的封号能撤销，已移出或删除的能补标记 */
@Composable
private fun CemeteryGoneRow(model: AppModel, state: AppState, peer: Peer, item: HostCemetery.TombItem, now: Double) {
    val p = palette
    val banned = item.status == "banned"
    val early = banned && item.under48h
    val undo = item.tombstoneID?.takeIf { state.manageable(peer) }
    val mark = !banned && state.manageable(peer)
    var marking by remember(item.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 11.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            CemeteryName(item.name, item.plan, item.planTier, Modifier.weight(1f))
            CemeteryAmount(item.cents, item.requests)
        }
        Text(Texts.cemeteryGone(item, now), style = Type.caption, color = p.secondary)
        if (early || item.protected || undo != null || mark) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (early) Tag("48 小时内被封", color = p.red)
                if (item.protected) Tag("30 天保护期内", color = p.orange)
                Spacer(Modifier.weight(1f))
                val enabled = state.manageBlocked(peer) == null
                if (undo != null) {
                    SmallButton("撤销封号标记", onClick = { model.manage(ManageOp.RiskUnbanTomb("claude", undo), peer) }, enabled = enabled)
                } else if (mark) {
                    SmallButton("标记为已封号…", onClick = { marking = true }, enabled = enabled)
                }
            }
        }
    }
    if (marking) {
        BanConfirmDialog(
            text = Texts.cemeteryMarkAsk(item, now),
            onConfirm = {
                marking = false
                model.manage(ManageOp.RiskBan(item.id), peer)
            },
            onCancel = { marking = false },
        )
    }
}

/** 账号的名字、套餐，后面还能跟一个标签；名字长了省略 */
@Composable
private fun CemeteryName(name: String, plan: String, tier: String, modifier: Modifier, tag: @Composable () -> Unit = {}) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            name,
            style = Type.callout.copy(fontWeight = FontWeight.SemiBold),
            color = palette.primary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
        if (plan.isNotEmpty()) PlanBadge(plan, tier)
        tag()
    }
}

/** 花了多少、几次请求；没有用量记录的不写 */
@Composable
private fun CemeteryAmount(cents: Int, requests: Int) {
    if (requests == 0) return
    Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(Texts.money(cents.toLong()), style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = palette.primary)
        Text("${Texts.grouped(requests.toLong())} 次请求", style = Type.caption2, color = palette.secondary)
    }
}

/** 在用的一个账号：点了去它的账号页 */
@Composable
private fun CemeteryActiveRow(item: HostCemetery.ActiveAccount, account: AccountStatus?, now: Double, open: () -> Unit) {
    val p = palette
    Row(
        Modifier.clickable(role = Role.Button, onClick = open).fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (account != null) AccountAvatar(account, 32.dp) else Box(Modifier.size(32.dp).background(p.chip, CircleShape))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            CemeteryName(item.name, item.plan, item.planTier, Modifier.fillMaxWidth()) {
                if (item.under48h) Tag("不到 48 小时", color = p.orange)
            }
            Text(Texts.cemeteryActive(item, now), style = Type.caption, color = p.secondary)
        }
        CemeteryAmount(item.cents, item.requests)
    }
}
