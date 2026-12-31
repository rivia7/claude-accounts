// 「用量统计」（iPhone 的 UsageStatsView，照 Mac App 的 UsageStatsPage）：各台电脑上的官方账号每周用了多少放在一起比，Claude、ChatGPT、Gemini 各一组
// （第三方 API 账号没有订阅的额度，不在这里）。几台电脑上都有的账号（同一个 Team）只列一次。每个账号一行（Antigravity 每组额度一行：StatsLine）：
// 头像和名字、平均每周用到多少和几周用完 / 没用到一半，下面是最近 12 周的小柱状图（所有行同一个时间范围、同一个纵轴，上下对得齐、高低能比）和
// 本周到现在。点一行进这个账号的页面。数字都是电脑上的 cca 算好的（usage_weeks），这里只排版。顶上的提示卡片在 A11
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Peer
import com.cca.remote.kit.UsageWeeks
import com.cca.remote.kit.UsageWeeksSummary
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.HostedAccount
import com.cca.remote.model.HostedGroup
import com.cca.remote.model.PageRoute
import com.cca.remote.model.Pages
import com.cca.remote.model.StatsLine
import com.cca.remote.model.Tip
import com.cca.remote.model.hostStatuses
import com.cca.remote.model.hostedAccounts

@Composable
fun UsageStats(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val all = state.hostedAccounts()
    val rows = Pages.statsRows(all)
    val lines = rows.flatMap { Pages.statsLines(it) }
    val lists = lines.map { it.weeks?.weeks ?: emptyList() }
    val scale = StatsScale(WeeklyChart.domain(lists, now), WeeklyChart.scaleTop(lists), machines = Pages.machines(rows) > 1)
    val guide by model.guide.state.collectAsState()
    TabPage(model, state, AppTab.Stats.title, openSettings, mark = { StatsMark(22.dp) }) {
        pageItem("subtitle", top = 8.dp) { Text(UsageStats.subtitle(lines, now), style = Type.callout, color = palette.secondary) }
        tipItem(model, guide, Tip.UsageStats, UsageStats.tip, top = 22.dp)
        if (state.fetchedAt == null && all.isEmpty()) {
            pageItem("querying", top = 22.dp) { Querying() }
        } else if (rows.isEmpty()) {
            pageItem("empty", top = 22.dp) {
                Text("电脑上还没有 Claude、ChatGPT、Gemini 账号（或电脑还没上传账号状态）。第三方 API 账号没有订阅的额度，不在这里统计。", style = Type.body, color = palette.secondary)
            }
        } else {
            pageItem("header", top = 22.dp) { StatsRoom { StatsHeader(scale.tall(it), now) } }
            for (g in Pages.groups(rows)) pageItem("group " + g.tool, top = 8.dp) { StatsRoom { StatsGroup(model, g, scale.tall(it), now) } }
            if (rows.any { it.host.weeksLeftOut }) {
                pageItem("left-out", top = 22.dp) { InfoLabel("有电脑上的账号较多，每周用量没有上传（请在电脑上的 cca App 中查看）。") }
            }
            pageItem("uploaded", top = 22.dp) { UploadedLine(state, now) }
        }
    }
}

object UsageStats {
    /** 顶上的提示卡片（照 iPhone 的同一句） */
    const val tip = "每个账号一行，一根竖条代表一周：填得越满用得越多，填满表示这一周的额度已用完；灰色的那一周最后一天没有数据，" +
        "实际可能更多。名字右边是平均每周的用量、用完的周数、不到一半的周数，小图右边是本周至今的用量。点击一行查看这个账号的详情。"

    /** 标题下面那一句：数字从哪来、从什么时候开始记 */
    fun subtitle(lines: List<StatsLine>, now: Double): String {
        val since = lines.mapNotNull { it.weeks?.sinceEpoch }.minOrNull()
            ?: return "还没有记录：电脑上的 cca 每次查询用量时会记录本周的用量，满一周后这里就会显示统计。"
        return "最近 12 周每周用了多少额度。" + Texts.weeksSince(since, now) + "，电脑上的 cca 每次查询用量时更新。"
    }
}

/**
 * 所有行的小图共用的：同一段时间（上下对得齐）、同一个纵轴高度（各行的高低才能比）；有几台电脑（两台以上时一行写上是哪台的）；
 * 字大了右边放不下、数写在名字下面（StatsRoom）
 */
data class StatsScale(val domain: ClosedFloatingPointRange<Double>, val top: Double, val machines: Boolean = false, val tall: Boolean = false) {
    fun tall(on: Boolean): StatsScale = if (on) copy(tall = true) else this
}

/**
 * 两个统计页（用量统计、折合金额）的表头、每一组：一行放得下名字和右边的几个数时照平常排；系统的字号调大以后放不下时，数写到名字下面
 * （StatsFigures）、小图占满一行，表头只剩日期那一层。表头和各组照同一个宽、同一个字号算，一起换
 */
@Composable
internal fun StatsRoom(content: @Composable (tall: Boolean) -> Unit) = RoomFor(StatsColumns.fixed, StatsColumns.text, content)

/** 一行里几栏有多宽（表头和各组的行共用，上下对齐） */
object StatsColumns {
    /** 右边那一栏：本周（今天）；字大了跟着宽（figureColumn） */
    val current = 58.dp
    val spacing = 10.dp
    val inset = 14.dp

    /** 头像的宽和它后面的间距：表头的日期、各行的小图从这里开始，和名字对齐 */
    val avatar = 28.dp
    val lead = avatar + 10.dp

    /**
     * 名字和右边的几个数并排要多宽（StatsRoom）：两头的空、头像和间距；平常的字号下左边是套餐的徽章和看得出是哪台的电脑名（120），右边是
     * 「1 周用完 · 2 周不到一半」（130）
     */
    val fixed = inset + lead + spacing + inset
    val text = 250.dp
}

/** 右边写本周（今天）的那一栏多宽，表头和各行一样：平常是 plain，字大了跟着宽，「100%」「$1,234」不折行、不被切掉 */
@Composable
internal fun figureColumn(plain: Dp): Dp = plain * textScale(Type.callout)

/**
 * 表头（Mac App 的 StatsHeader：账号、时间刻度、平均每周、本周）：手机上一行分上下两层，表头也是两层：上面「账号」「平均每周」对着名字
 * 和平均，下面是小图的时间刻度（从今天往前每隔几周一个日期）和「本周」
 */
@Composable
private fun StatsHeader(scale: StatsScale, now: Double) {
    StatsHeaderLayers("平均每周", scale.tall) {
        StatsTimeScale(scale.domain, now, Modifier.weight(1f))
        if (!scale.tall) StatsCurrentTitle("本周", StatsColumns.current)
    }
}

/** 表头里小图右边那一栏的名字：「本周」（「今天」） */
@Composable
internal fun StatsCurrentTitle(text: String, width: Dp) =
    Text(text, style = Type.caption2, color = palette.secondary, textAlign = TextAlign.End, modifier = Modifier.width(figureColumn(width)))

/**
 * 两层的表头（用量统计、折合金额共用）：上面一层「账号」和名字那一层右边的说明，下面一层对着小图那一层。tall（各行的数写在名字下面，自己说了
 * 是哪一项：StatsRoom）时只有下面一层。读屏不念
 */
@Composable
internal fun StatsHeaderLayers(right: String, tall: Boolean, lower: @Composable RowScope.() -> Unit) {
    val p = palette
    Column(Modifier.fillMaxWidth().clearAndSetSemantics {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        if (!tall) {
            Row(Modifier.fillMaxWidth().padding(horizontal = StatsColumns.inset)) {
                Text("账号", style = Type.caption2, color = p.secondary)
                Spacer(Modifier.weight(1f).width(8.dp))
                Text(right, style = Type.caption2, color = p.secondary)
            }
        }
        Row(
            Modifier.fillMaxWidth().height(16.dp * chartTextScale()).padding(start = StatsColumns.inset + StatsColumns.lead, end = StatsColumns.inset),
            horizontalArrangement = Arrangement.spacedBy(StatsColumns.spacing),
            verticalAlignment = Alignment.CenterVertically,
            content = lower,
        )
    }
}

/**
 * 统计页（用量统计、折合金额）最下面一行：各台电脑多久以前上传的（手机上的数字是各台电脑各自上传的，时间不一样；Mac 上是本机现算的，
 * 不用说），少传了账号的说一声（和「总览」那一组下面的说法一样）
 */
@Composable
fun UploadedLine(state: AppState, now: Double) {
    val hosts = state.hostStatuses()
    if (hosts.isEmpty()) return
    InfoLabel(UploadedLine.text(hosts, now), Glyph.Clock)
}

object UploadedLine {
    /** 「电脑 3 分钟前更新」；几台电脑时「「工作」3 分钟前更新；「家里」2 小时前更新（另有 2 个账号未显示）」 */
    fun text(hosts: List<Pair<Peer, HostStatus>>, now: Double): String =
        hosts.joinToString("；") { (p, st) ->
            (if (hosts.size > 1) "「" + p.name + "」" else "电脑") + Texts.agoPhrase(maxOf(now - st.putAt, 0.0)) + "更新" +
                (if (st.more > 0) "（另有 " + st.more + " 个账号未显示）" else "")
        }
}

/** 一组（Claude / ChatGPT / Gemini）：组名和一块底色上的几行 */
@Composable
private fun StatsGroup(model: AppModel, group: HostedGroup, scale: StatsScale, now: Double) {
    StatsTile(Texts.department(group.tool)) {
        group.rows.flatMap { Pages.statsLines(it) }.forEachIndexed { i, line ->
            if (i > 0) RowDivider(StatsColumns.inset + StatsColumns.lead)
            StatsRow(model, line, scale, now)
        }
    }
}

/** 一个账号（Antigravity 是账号的一组额度）一行：点了进账号页 */
@Composable
private fun StatsRow(model: AppModel, line: StatsLine, scale: StatsScale, now: Double) {
    val p = palette
    val row = line.row
    val a = row.account
    val uw = line.weeks
    val summary = uw?.let { Texts.weeksSummary(it.summary) }
    val current = uw?.weeks?.lastOrNull { it.current }
    Column(
        Modifier.fillMaxWidth()
            .clickable(onClickLabel = "打开这个账号的页面", role = Role.Button) { model.push(AppTab.Stats, PageRoute.Account(row.ref)) }
            .clearAndSetSemantics {
                contentDescription = (Texts.nonEmpty(a.name) ?: "账号") + (line.group?.let { "，" + it.displayName } ?: "")
                stateDescription = summary ?: (if (uw == null) "还没有记录" else "最近 12 周没有记录")
            }
            .padding(horizontal = StatsColumns.inset, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(StatsColumns.spacing)) {
            AccountAvatar(a, StatsColumns.avatar)
            AccountName(row, scale.machines, Modifier.weight(1f), group = line.group?.displayName, tall = scale.tall)
            if (!scale.tall) Average(uw?.summary)
        }
        if (scale.tall) {
            StatsFigures(
                listOf("本周" to current?.let { Texts.percent(it.usedPercent) }, "平均" to uw?.summary?.let { Texts.weeksAverage(it) }),
                uw?.summary?.let { Texts.weeksNotes(it).joinToString(" · ") },
                Modifier.padding(start = StatsColumns.lead),
            )
        }
        Row(Modifier.padding(start = StatsColumns.lead), horizontalArrangement = Arrangement.spacedBy(StatsColumns.spacing), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).heightIn(min = 34.dp), contentAlignment = Alignment.CenterStart) { StatsChart(row, uw, scale, now) }
            if (!scale.tall) {
                Text(
                    current?.let { Texts.percent(it.usedPercent) } ?: "—",
                    style = Type.callout.copy(fontFeatureSettings = Type.digits),
                    color = if (current == null) p.secondary else p.primary,
                    textAlign = TextAlign.End,
                    modifier = Modifier.width(figureColumn(StatsColumns.current)),
                )
            }
        }
    }
}

/**
 * 字大了、右边放不下时写在名字下面的几个数（StatsRoom）：「本周 63%」「平均 73%」挨着排，放不下的换到下一行（没有的不写），下面一行小字。
 * small：设备那几行的小字、灰字
 */
@Composable
internal fun StatsFigures(figures: List<Pair<String, String?>>, note: String?, modifier: Modifier = Modifier, small: Boolean = false) {
    val p = palette
    val shown = figures.mapNotNull { (k, v) -> v?.let { k to it } }
    if (shown.isEmpty() && note.isNullOrEmpty()) return
    Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(if (small) 10.dp else 14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            for ((k, v) in shown) {
                Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(color = p.secondary)) { append("$k ") }
                        withStyle(SpanStyle(fontWeight = if (small) null else FontWeight.SemiBold, fontFeatureSettings = Type.digits)) { append(v) }
                    },
                    style = if (small) Type.caption else Type.callout,
                    color = if (small) p.secondary else p.primary,
                )
            }
        }
        if (!note.isNullOrEmpty()) Text(note, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary)
    }
}

@Composable
private fun StatsChart(row: HostedAccount, uw: UsageWeeks?, scale: StatsScale, now: Double) {
    if (uw != null && uw.weeks.isNotEmpty()) {
        WeeklyChart(uw.weeks, now, Modifier.fillMaxWidth().height(34.dp), domain = scale.domain, compact = true, top = scale.top)
    } else {
        Text(
            if (uw != null) "最近 12 周没有记录" else if (row.host.weeksLeftOut) "没有上传" else "还没有记录",
            style = Type.caption,
            color = palette.secondary,
        )
    }
}

/** 「平均 63%」，下面一行小字：几周用完、几周没用到一半 */
@Composable
private fun Average(s: UsageWeeksSummary?) {
    val p = palette
    val avg = s?.let { Texts.weeksAverage(it) }
    if (s == null || avg == null) {
        Text("—", style = Type.callout, color = p.secondary)
        return
    }
    Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = p.secondary)) { append("平均 ") }
                withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits)) { append(avg) }
            },
            style = Type.callout,
            color = p.primary,
        )
        val notes = Texts.weeksNotes(s)
        if (notes.isNotEmpty()) Text(notes.joinToString(" · "), style = Type.caption, color = p.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/**
 * 一行左边的名字：名字，下面是套餐（和几台电脑时是哪台电脑的；几台电脑上都有的不写）；用量统计页上 Antigravity 的一组写组名，不写套餐。
 * warn：名字后面一个橙色的叹号（折合金额页：这个账号的同步有问题）；tall：字大了、右边没有别的（StatsRoom），长的折行、不截
 */
@Composable
fun AccountName(row: HostedAccount, machines: Boolean, modifier: Modifier = Modifier, warn: Boolean = false, group: String? = null, tall: Boolean = false) {
    val p = palette
    val a = row.account
    val lines = if (tall) 3 else 1
    Column(modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            Text(
                Texts.nonEmpty(a.name) ?: "账号",
                style = Type.body,
                fontWeight = FontWeight.Medium,
                color = p.primary,
                maxLines = lines,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            if (warn) GlyphIcon(Glyph.WarningFill, tint = p.orange, size = 13.dp)
        }
        val under: @Composable () -> Unit = {
            if (group != null) {
                Text(group, style = Type.caption, color = p.secondary, maxLines = lines, overflow = TextOverflow.Ellipsis)
            } else if (a.plan.isNotEmpty()) {
                PlanBadge(a.plan, a.tier)
            } else if (a.isAPI) {
                Tag("第三方 API", Glyph.Key, Brand.blue) // 同账号页的标签（折合金额页上的第三方 API 账号）
            }
            if (machines && !row.shared) Text(row.peer.name, style = Type.caption, color = p.secondary, maxLines = lines, overflow = TextOverflow.Ellipsis)
        }
        if (tall) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(3.dp), itemVerticalAlignment = Alignment.CenterVertically) { under() }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) { under() }
        }
    }
}
