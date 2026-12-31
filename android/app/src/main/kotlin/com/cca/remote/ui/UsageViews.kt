// 用量的几样（ios/App/Views/UsageViews.swift，iPhone 照 Mac App 的 UsageCard.swift、WeeklyUsage.swift 搬的，手机上一行两块）：额度的大块、
// Antigravity 的几组、列表里的小条、每周用量的图。数据都是那台电脑放上来的（:kit 的 Status.kt），这里只照着画
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.AccountUsage
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.QuotaBucket
import com.cca.remote.kit.QuotaGroup
import com.cca.remote.kit.QuotaSlot
import com.cca.remote.kit.UsageWeek
import com.cca.remote.kit.UsageWeeks
import com.cca.remote.kit.UsageWindow
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState

/** 小块的底（iPhone 的 RoundedRectangle(cornerRadius: 14).fill(Surface.tile)） */
fun Modifier.tile(color: androidx.compose.ui.graphics.Color): Modifier = background(color, RoundedCornerShape(14.dp))

/** 额度的一大块（iPhone 的 QuotaTile）：名字、百分比、用量条、什么时候重置，下面可能还有一句（分模型的额度占本周的多少） */
@Composable
fun QuotaTile(title: String, window: UsageWindow?, now: Double, modifier: Modifier = Modifier, dim: Boolean = false, note: String? = null) {
    val p = palette
    val reset = window?.isReset(now) ?: false
    val pct = window?.utilization
    val color = p.usage(pct ?: 0.0)
    val resetText = if (reset) null else window?.resetsEpoch?.let { Texts.resetText(it, now) }
    Column(
        modifier.tile(p.tile).padding(14.dp).clearAndSetSemantics {
            contentDescription = title + "用量"
            stateDescription = if (pct == null) "暂无数据" else if (reset) "已重置" else Texts.percent(pct) + (resetText?.let { "，$it" } ?: "")
        },
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(title, style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold), color = p.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
        if (pct != null && !reset) {
            val c = if (dim) p.secondary else if (pct < 70) p.primary else color
            Row {
                Text(
                    Texts.percent(pct).dropLast(1), style = Type.title1.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits), color = c,
                    modifier = Modifier.alignByBaseline(),
                )
                Text("%", style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold), color = c, modifier = Modifier.padding(start = 1.dp).alignByBaseline())
            }
        } else {
            Box(Modifier.heightIn(min = 34.dp), contentAlignment = Alignment.BottomStart) {
                Text(if (reset) "已重置" else "—", style = Type.title3, color = p.secondary)
            }
        }
        Meter(if (reset) 0.0 else (pct ?: 0.0) / 100, color, height = 6.dp, dim = dim)
        resetText?.let { Text(it, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary) }
        // 过了重置时间，那句话（已占多少、用完了）是旧的：等下次查到再说
        if (!reset) Texts.nonEmpty(note)?.let { Text(it, style = Type.caption, color = p.secondary) }
    }
}

/**
 * 一行两块，单出来的最后一块占满一行；同一行的一样高（tile 拿到的 Modifier 要用上：占一半、和旁边的一样高）。字大了一行两块写不下
 * 「2 小时 12 分后重置」时（RoomFor）一块占一行
 */
@Composable
fun <T> TileRows(items: List<T>, tile: @Composable (T, Modifier) -> Unit) {
    // 两块并排要多宽：中间的空和每块两边的空（10 + 4 × 14），平常的字号下两句「2 小时 12 分后重置」（105）
    RoomFor(66.dp, 210.dp) { tall ->
        val each = if (tall) 1 else 2
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            for (i in items.indices step each) {
                Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    tile(items[i], Modifier.weight(1f).fillMaxHeight())
                    if (!tall && i + 1 < items.size) tile(items[i + 1], Modifier.weight(1f).fillMaxHeight())
                }
            }
        }
    }
}

/** 没有数据时那一块：一句灰字（iPhone 的那几处 .padding(14).background(Surface.tile)） */
@Composable
fun EmptyTile(text: String) {
    Text(text, style = Type.callout, color = palette.secondary, modifier = Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp))
}

/**
 * 账号页的「用量」（iPhone 的 UsageSection）：5 小时、本周、分模型的每周额度（Antigravity 是几组额度），下面是还能重置几次、这次没查成的原因。
 * 那台电脑让这台手机远程管理时，标题右边是「刷新用量」（Mac App 账号页的同一个：经这个账号的出口查一次），还能重置的 ChatGPT 账号
 * 那一行右边是「重置额度…」（电脑上的 cca 先问：会用掉一次，默认不重置）。同一个 Team 里别的设备查到的额度会同步过来：说是哪台设备查的；
 * 那台电脑上没登录的账号也有，「刷新用量」是请它从 Team 拿一次，重置不了
 */
@Composable
fun UsageSection(model: AppModel, state: AppState, account: AccountStatus, now: Double, peer: Peer) {
    val p = palette
    val u = account.usage
    val shown = u?.takeIf { it.source != "none" }
    val managed = !account.isAPI && state.manageable(peer)
    val blocked = state.manageBlocked(peer)
    val running = state.managingOp(peer)
    // 标题，右边是什么时候查的（给了才写）、「刷新用量」
    val title: @Composable (AccountUsage?) -> Unit = { fresh ->
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("用量", style = Type.headline, color = p.primary, modifier = Modifier.semantics { heading() })
            Spacer(Modifier.width(8.dp))
            if (fresh != null) UsageFreshness(fresh, now, Modifier.weight(1f), Alignment.End, maxLines = 1) else Spacer(Modifier.weight(1f))
            if (managed) {
                Spacer(Modifier.width(8.dp))
                ManageAction(
                    "刷新用量", "刷新中…", Glyph.Refresh,
                    busy = UsageSection.refreshing(running, account),
                    blocked = blocked,
                    hint = if (account.usageSynced) Texts.usageFromTeamHint else "请电脑经这个账号的出口查一次最新的用量",
                ) { model.manage(ManageOp.Usage(null, account.id), peer) }
            }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (shown != null && shown.by == null) {
            // 标题右边放不下什么时候查的（系统的字号大、手机窄）时另起一行
            FirstThatFits(Modifier.fillMaxWidth(), { title(shown) }, {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    title(null)
                    UsageFreshness(shown, now)
                }
            })
        } else {
            title(null)
            // 别的设备查到的：带着那台设备的名字，标题右边放不下，另起一行
            if (shown != null) UsageFreshness(shown, now)
        }
        if (u != null && u.hasQuota) {
            QuotaGroupsView(u, now, dim = u.isOld)
        } else if (shown != null) {
            TileRows(usageItems(shown)) { it, m -> QuotaTile(it.title, it.window, now, m, dim = shown.isOld, note = it.note) }
        } else {
            EmptyTile(usageEmptyReason(account))
        }
        val rc = shown?.resetCredits
        if (rc != null && rc.availableCount != null) {
            val resettable = managed && (rc.availableCount ?: 0L) > 0 && account.tool == "codex" && account.login == "logged_in"
            val left = @Composable { m: Modifier ->
                GlyphIcon(Glyph.Ticket, tint = p.secondary, size = 15.dp)
                Text(Texts.resetCredits(rc, now), style = Type.footnote, color = p.secondary, modifier = m)
            }
            val reset = @Composable {
                ManageAction(
                    "重置额度…", "重置中…", Glyph.ResetArrow,
                    busy = UsageSection.resetting(running, account),
                    blocked = blocked,
                    hint = "用掉 1 次重置，把 5 小时和本周的用量清零。会先问你；用量本来就是 0 时不扣次数。",
                ) { model.manage(ManageOp.Reset(account.id, false), peer) }
            }
            // 字调大以后一行放不下时，按钮放到那一句下面
            if (resettable && bigText()) {
                BelowIfTight(spacing = 8.dp, below = 8.dp, left = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) { left(Modifier) }
                }) { reset() }
            } else {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    left(if (resettable) Modifier.weight(1f) else Modifier)
                    if (resettable) reset()
                }
            }
        }
        u?.errorCode?.let { code ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                GlyphIcon(Glyph.WarningFill, tint = p.orange, size = 15.dp)
                Text(Texts.usageError(code), style = Type.footnote, color = p.orange)
            }
        }
    }
}

object UsageSection {
    /** 电脑正在刷新这个账号的用量（只查它的，或者查这台电脑上的全部） */
    fun refreshing(op: ManageOp?, a: AccountStatus): Boolean = op is ManageOp.Usage && (op.account == null || op.account == a.id)

    /** 电脑正在重置这个账号的额度 */
    fun resetting(op: ManageOp?, a: AccountStatus): Boolean = op is ManageOp.Reset && op.account == a.id
}

/** 用量是什么时候、在哪查的（Texts.freshness）：过时了是橙色的钟，刚查到的是绿点 */
@Composable
private fun UsageFreshness(
    u: AccountUsage, now: Double, modifier: Modifier = Modifier, side: Alignment.Horizontal = Alignment.Start, maxLines: Int = Int.MAX_VALUE,
) {
    val p = palette
    val (text, fresh) = Texts.freshness(u, now)
    Row(
        modifier.semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp, side),
    ) {
        if (u.stale) {
            GlyphIcon(Glyph.ClockAlert, tint = p.orange, size = 14.dp)
        } else if (fresh) {
            Box(Modifier.size(6.dp).background(p.green, CircleShape))
        }
        Text(text, style = Type.caption, color = p.secondary, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
    }
}

/** 账号页「用量」的几块：名字、窗口、下面那一句 */
class UsageItem(val title: String, val window: UsageWindow?, val note: String? = null)

fun usageItems(u: AccountUsage): List<UsageItem> {
    val out = ArrayList<UsageItem>()
    if (!u.noFiveHourLimit) out.add(UsageItem("5 小时", u.fiveHour)) // 没有 5 小时限制的套餐不画这一块
    out.add(UsageItem("本周", u.sevenDay))
    val seen = HashSet<String>()
    for (m in u.modelScoped) {
        if (m.name.isNotEmpty() && m.window.utilization != null && seen.add(m.name.lowercase())) {
            out.add(UsageItem(m.name, m.window, Texts.modelShare(m, u.sevenDay)))
        }
    }
    return out
}

/** 没有用量时那一句 */
fun usageEmptyReason(a: AccountStatus): String {
    if (a.isAPI) return "第三方 API 账号没有订阅额度。"
    val end = if (a.usageSynced) Texts.usageWillSync else "。"
    return when (a.login) {
        "logged_out" -> "未登录，无法查询用量" + end
        "email_mismatch" -> "登录的不是这个账号，无法查询用量" + end
        else -> if (a.usage?.errorCode == "auth") "登录已失效，无法查询用量。" else "暂无用量数据：电脑上的 cca 查询一次用量后就会显示。"
    }
}

/** Antigravity 的几组额度（iPhone 的 QuotaGroupsView）：一组一段，组名下面是它的几个额度 */
@Composable
fun QuotaGroupsView(usage: AccountUsage, now: Double, dim: Boolean = false) {
    val p = palette
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        for (g in usage.quotaGroups) {
            val tiles = QuotaGroupsView.tiles(g)
            val solo = QuotaGroupsView.solo(g)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                TagLine(spacing = 8.dp) {
                    Text(g.displayName, style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = p.primary, modifier = it)
                    solo?.let { Text(it, style = Type.callout, color = p.secondary) }
                }
                if (tiles.isNotEmpty()) TileRows(tiles) { t, m -> QuotaTile(t.first, t.second.used, now, m, dim = dim) }
                if (solo == null) {
                    for ((title, value) in QuotaGroupsView.minor(g)) {
                        SideOrBelow(spacing = 0.dp, below = 2.dp, left = { Text(title, style = Type.footnote, color = p.secondary, modifier = it) }) {
                            Text(value, style = Type.footnote, color = p.primary)
                        }
                    }
                }
            }
        }
    }
}

object QuotaGroupsView {
    /** 有百分比的额度：5 小时在前、本周其次，认不出窗口的照 agy 的顺序排在后面 */
    fun tiles(g: QuotaGroup): List<Pair<String, QuotaBucket>> {
        val shown = g.buckets.filter { !it.disabled && (it.used.utilization != null || it.used.reset) }
        fun rank(b: QuotaBucket): Int = b.slot?.let { if (it == QuotaSlot.FiveHour) 0 else 1 } ?: 2
        return shown.withIndex().sortedWith(compareBy({ rank(it.value) }, { it.index })).map { title(it.value, g) to it.value }
    }

    /** 认出窗口的叫 5 小时、本周；认不出的叫“其他额度”，一组里有几个时编上号 */
    fun title(b: QuotaBucket, g: QuotaGroup): String =
        when (b.slot) {
            QuotaSlot.FiveHour -> "5 小时"
            QuotaSlot.SevenDay -> "本周"
            null -> {
                val others = g.buckets.filter { it.slot == null }
                val i = others.indexOf(b)
                if (others.size <= 1 || i < 0) "其他额度" else "其他额度 " + (i + 1)
            }
        }

    /** 没有百分比的：停用了的写“不可用”，agy 给了剩几次的写次数 */
    fun minorValue(b: QuotaBucket): String? {
        if (b.disabled) return "不可用"
        if (b.used.utilization != null || b.used.reset) return null
        val n = b.remainingAmount ?: return null
        return "还剩 $n 次"
    }

    fun minor(g: QuotaGroup): List<Pair<String, String>> = g.buckets.mapNotNull { b -> minorValue(b)?.let { title(b, g) to it } }

    /** 一组只有一个额度、认不出窗口、没有百分比：直接写在组名后面 */
    fun solo(g: QuotaGroup): String? {
        val b = g.buckets.singleOrNull() ?: return null
        if (b.slot != null) return null
        return minorValue(b)
    }
}

/**
 * 列表里一个账号右边的几行小用量（iPhone 的 MiniUsage）：5 小时、本周，分模型的每周额度（Claude 的 Fable）也各一行，和账号页的大块一一对应；
 * 没有 5 小时限制的套餐不画 5 小时那一行。还没有数据写「—」，过了重置时间写「已重置」；百分比用量正常时是正文的颜色、到了 70% 是用量条的颜色，
 * 数据旧了是灰的。Antigravity 写各组里用得最多的那个（读屏说是哪一组），窗口都认不出时写用得最多的那个额度
 */
@Composable
fun MiniUsage(usage: AccountUsage, now: Double, modifier: Modifier = Modifier) {
    Column(modifier, horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (r in MiniUsage.rows(usage, now)) MiniUsageLine(usage, r, now)
    }
}

@Composable
private fun MiniUsageLine(usage: AccountUsage, r: MiniUsage.Row, now: Double) {
    val p = palette
    val reset = r.window?.isReset(now) ?: false
    val pct = r.window?.utilization
    val value = pct?.let { if (reset) "已重置" else Texts.percent(it) } ?: "—"
    val color = if (pct == null || reset || usage.stale) p.secondary else if (pct < 70) p.primary else p.usage(pct)
    // 分模型的额度和本周总额度的关系、是哪一组：过了重置时间就不说（那是旧的）
    val note = if (reset) null else r.note
    Row(
        Modifier.clearAndSetSemantics {
            contentDescription = r.spoken
            stateDescription = (if (pct == null) "暂无数据" else value) + (note?.let { "，$it" } ?: "")
        },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        // 留给模型名、百分比的宽跟着字放大
        val big = textScale(Type.caption2)
        val labelStyle = Type.caption2.copy(color = p.secondary, textAlign = TextAlign.End)
        BasicText(
            r.label, if (r.named) Modifier.widthIn(max = 44.dp * big) else Modifier, style = labelStyle, maxLines = 1, overflow = TextOverflow.Ellipsis,
            autoSize = if (r.named) TextAutoSize.StepBased(minFontSize = 7.7.sp, maxFontSize = 11.sp) else null,
        )
        Meter(if (reset) 0.0 else (pct ?: 0.0) / 100, p.usage(pct ?: 0.0), Modifier.width(30.dp), height = 4.dp, dim = usage.stale)
        Text(
            value, style = Type.caption2.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits), color = color, maxLines = 1,
            softWrap = false, textAlign = TextAlign.End, modifier = Modifier.widthIn(min = 34.dp * big),
        )
    }
}

object MiniUsage {
    /**
     * 一行：标签、读屏念的名字（「5 小时用量」）、窗口、读屏接在百分比后面念的（分模型的额度和本周总额度的关系、Antigravity 用得最多的是
     * 哪一组）、标签是模型名（比「5h」「周」宽：放不下时先缩小、再截断）
     */
    data class Row(val label: String, val spoken: String, val window: UsageWindow?, val note: String? = null, val named: Boolean = false)

    fun rows(u: AccountUsage, now: Double): List<Row> {
        if (u.source == "none") return emptyList()
        if (u.hasQuota) return quotaRows(u, now)
        val out = ArrayList<Row>()
        if (!u.noFiveHourLimit) out.add(Row("5h", "5 小时用量", u.fiveHour))
        out.add(Row("周", "本周用量", u.sevenDay))
        // 按名字去重，没有百分比的不要（和账号页的大块、Mac App 的 modelQuotas 一样）
        val seen = HashSet<String>()
        for (m in u.modelScoped) {
            if (m.name.isNotEmpty() && m.window.utilization != null && seen.add(m.name.lowercase())) {
                out.add(Row(m.name, m.name + " 用量", m.window, Texts.modelShare(m, u.sevenDay), named = true))
            }
        }
        return out
    }

    /** Antigravity（Mac App 的 QuotaStack）：5 小时、本周各一行，写各组里用得最多的那个；窗口都认不出时写用得最多的那个额度（停用的、没有百分比的不算） */
    private fun quotaRows(u: AccountUsage, now: Double): List<Row> {
        val named = listOf(Triple(QuotaSlot.FiveHour, "5h", "5 小时"), Triple(QuotaSlot.SevenDay, "周", "本周"))
        val rows = named.mapNotNull { (slot, label, spoken) ->
            val m = u.quotaMost(slot, now) ?: return@mapNotNull null
            val several = u.quotaBuckets(slot).map { it.group }.toSet().size > 1
            Row(label, spoken + "用量", m.window, if (several) "用得最多的是 " + m.group else null)
        }
        if (rows.isNotEmpty()) return rows
        val all = u.quotaGroups.flatMap { g -> g.buckets.filter { !it.disabled && it.used.utilization != null }.map { g to it } }
        val (g, b) = all.maxByOrNull { it.second.used.utilization ?: 0.0 } ?: return emptyList()
        return listOf(Row("额度", "额度用量", b.used, g.displayName))
    }
}

/**
 * 账号页的「每周用量」（iPhone 的 WeeklySection）：最近 12 周每周用到这一周额度的百分之几（cca 每次查用量时记下的）。点一根柱子，
 * 下面那一行说那一周的细节。Antigravity 每组额度一节（title 是组名：「每周用量 · Gemini 模型」）；leftOut：那台电脑的账号太多，没把每周用量放上来
 */
@Composable
fun WeeklySection(weeks: UsageWeeks?, now: Double, title: String? = null, leftOut: Boolean = false) {
    val p = palette
    var picked by remember { mutableStateOf<Double?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        val name: @Composable (Modifier) -> Unit = {
            Text(title?.let { "每周用量 · $it" } ?: "每周用量", style = Type.headline, color = p.primary, modifier = it.semantics { heading() })
        }
        val since: @Composable (Modifier) -> Unit = { room ->
            weeks?.sinceEpoch?.let { Text(Texts.weeksSince(it, now), style = Type.caption, color = p.secondary, modifier = room) }
        }
        // 字大了一行放不下时，从什么时候开始记的写在标题下面
        FirstThatFits(
            Modifier.fillMaxWidth(),
            {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    name(Modifier.weight(1f))
                    since(Modifier.padding(start = 8.dp))
                }
            },
            {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    name(Modifier)
                    since(Modifier)
                }
            },
        )
        if (weeks != null && weeks.weeks.isNotEmpty()) {
            val hit = weeks.weeks.firstOrNull { it.endEpoch == picked }
            Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                WeeklyChart(weeks.weeks, now, Modifier.fillMaxWidth().height(chartHeight(128.dp)), picked = picked, onPick = { picked = it })
                Text(
                    hit?.let { Texts.weekDetail(it, now) } ?: Texts.weeksSummary(weeks.summary) ?: "这一周过完就有第一周的统计。",
                    style = Type.caption, color = p.secondary,
                )
                if (weeks.weeks.any { it.partial }) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                        WeekBarIcon()
                        Text("灰色：那一周最后一天没有数据，实际可能更多。", style = Type.caption, color = p.secondary)
                    }
                }
            }
        } else {
            EmptyTile(
                if (weeks != null) "最近 12 周没有记录。"
                else if (leftOut) "电脑上的账号较多，每周用量没有上传（请在电脑上的 cca App 中查看）。"
                else "还没有记录：电脑每次查询用量时会记录本周的用量。",
            )
        }
    }
}

/** 图例里那一根灰色的周条（70%） */
@Composable
private fun WeekBarIcon() {
    val p = palette
    androidx.compose.foundation.Canvas(Modifier.size(5.dp, 12.dp).clearAndSetSemantics {}) { weekBar(70.0, 100.0, p.dim, p.track, size) }
}

/**
 * 每周用量的图（iPhone 的 WeeklyChart）：一周一根竖着的用量条，底槽是这一周的额度（100%），按用了多少上色（和额度的条同一套），
 * 结束前一天没查到的填灰色；超过 100% 的（中间重置过）整根高出底槽。横轴是时间：最右边是这一周的重置时间和现在里晚的那个，往左 13 周。
 * compact 是用量统计页的小图：条细一点，不写日期，不能点；横轴的范围、纵轴的高由用的地方给（统计页所有行同一个，上下对得齐、高低能比）。
 * 账号页上右边留出和下面折合金额的纵轴一样宽的一栏（LocalWeeklyGutter）
 */
@Composable
fun WeeklyChart(
    weeks: List<UsageWeek>,
    now: Double,
    modifier: Modifier = Modifier,
    domain: ClosedFloatingPointRange<Double>? = null,
    compact: Boolean = false,
    top: Double? = null,
    picked: Double? = null,
    onPick: ((Double?) -> Unit)? = null,
) {
    val p = palette
    val t = top ?: WeeklyChart.scaleTop(listOf(weeks))
    val gutter = LocalWeeklyGutter.current
    val big = chartTextScale()
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SlotChart(
            weeks, { it.startEpoch to it.endEpoch }, domain ?: WeeklyChart.domain(listOf(weeks), now), if (compact) 5.dp else 10.dp,
            Modifier.weight(1f).fillMaxHeight(), topInset = if (compact) 0.dp else ChartRoom.top * big, dateRow = if (compact) 0.dp else ChartRoom.dates * big,
            picked = picked, onPick = onPick,
            label = { w, place -> CostChart.weekLabel(Texts.weekLabel(w), place) },
            accessibility = { w -> Texts.weekLabel(w) to Texts.weekDetail(w, now) },
        ) { w, s -> weekBar(w.usedPercent, t, if (w.partial) p.dim else p.usage(w.usedPercent), p.track, s) }
        // 和 CostBarChart 的纵轴一样：同样的间距、同样宽的一栏（只是不写字）
        if (!compact && gutter.isNotEmpty()) AxisColumn(gutter)
    }
}

object WeeklyChart {
    const val week = 7 * 86400.0

    /** 横轴的范围：最右边是最晚结束的那一周（还没过完的这一周的重置时间）和现在里晚的那个，往左 13 周 */
    fun domain(lists: List<List<UsageWeek>>, now: Double): ClosedFloatingPointRange<Double> {
        val right = maxOf(now, lists.flatten().maxOfOrNull { it.endEpoch } ?: now)
        return (right - 13 * week)..right
    }

    /** 纵轴最高到多少：100%，有超过 100% 的（中间重置过）就到最高的那一周 */
    fun scaleTop(lists: List<List<UsageWeek>>): Double = maxOf(100.0, lists.flatten().maxOfOrNull { it.usedPercent } ?: 0.0)
}

/** 一个账号的头像大小（总览的紧凑列表、用量统计、折合金额那几行） */
val RowAvatar: Dp = 34.dp
