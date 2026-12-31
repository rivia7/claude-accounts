// 小组件的样子（iPhone 的 ios/Glance/GlanceViews.swift：照 Mac App 的菜单栏面板，每个账号一行，头像、名字、现在怎样、5 小时和本周用了多少）。
// Glance 照 Compose 的写法排、交给桌面画（RemoteViews）：只有 Box、Row、Column、Text、Image 这几样，一排最多 10 个，圆角、圆点靠着色的图片，
// 字号只有 sp，没有「最小宽度」「优先级」：放不放得下这里先量好（Look）。docs/dev/android.md「小组件」
package com.cca.remote.widget

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Typeface
import android.net.Uri
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.background
import androidx.glance.appwidget.cornerRadius
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.ColumnScope
import androidx.glance.layout.ContentScale
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextAlign
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import com.cca.remote.MainActivity
import com.cca.remote.R
import com.cca.remote.model.GlanceAccount
import com.cca.remote.model.GlanceLink
import com.cca.remote.model.GlanceMark
import com.cca.remote.model.GlanceMeter
import com.cca.remote.model.GlanceSnapshot
import com.cca.remote.model.GlanceState
import com.cca.remote.model.GlanceText
import com.cca.remote.ui.DarkPalette
import com.cca.remote.ui.Glyph
import com.cca.remote.ui.LightPalette
import com.cca.remote.ui.Palette
import com.cca.remote.ui.SystemGray
import com.cca.remote.ui.Texts
import com.cca.remote.ui.drawGlyph
import com.cca.remote.ui.hexColor
import com.cca.remote.ui.percent
import com.cca.remote.ui.toolName
import com.cca.remote.ui.usage
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import androidx.glance.color.ColorProvider as DayNight

/**
 * 一个小组件（iPhone 的 GlanceView）。tool：看哪个工具的账号（claude、codex、agy）；now：照哪个时候画（几分钟前更新、过了重置时间、额度用完的恢复了）。
 * 窄的（不到 250dp，iPhone 的小的）：头几个账号，各两行（名字；5 小时、本周用了多少，有问题时是那句话），底下是几分钟前更新的，点哪儿都打开总览；
 * 宽的：一个账号一行（高的——280dp 起——一个账号两行：名字和那句话，右边两条用量上下排，iPhone 的大的），点一行打开那个账号的那一页；
 * 放不下的写「另有几个账号」。放几个照高度算，最多 ROWS_MAX 个。系统的字号调大以后少放几个，字最多跟着大到 Look.scale 那么大，名字先写全：
 * 放不下时用量不画小条、那句话写短的或者折成两行
 */
@Composable
internal fun GlanceView(snapshot: GlanceSnapshot?, tool: String, now: Double) {
    val context = LocalContext.current
    val size = LocalSize.current
    val tall = size.width >= SMALL_BELOW && size.height >= TALL_FROM
    val look = remember(context, tall, context.resources.configuration.fontScale) { Look(context, if (tall) SCALE_TALL else SCALE_MAX) }
    val rows = snapshot?.accounts?.filter { it.tool == tool }.orEmpty()
    val pad = if (size.width < 160.dp) 12.dp else 16.dp
    val inner = Room(size.width.value - pad.value * 2, size.height.value - pad.value * 2)
    Box(GlanceModifier.fillMaxSize().appWidgetBackground().then(card()).clickable(open(context, GlanceLink.overview(tool))).padding(pad)) {
        if (size.width < SMALL_BELOW) {
            Small(snapshot, rows, tool, now, look, inner)
        } else {
            Listed(snapshot, rows, tool, now, look, inner, tall)
        }
    }
}

/** 窄于它的是「小的」 */
private val SMALL_BELOW = 250.dp

/** 高于它的一个账号两行 */
private val TALL_FROM = 280.dp

/** 小组件多大是定死的：字最多跟着系统的字号大到几倍（高的地方大，多给一些），再大一行就写不下几个字了（iPhone 的 dynamicTypeSize(...)） */
private const val SCALE_MAX = 1.5f
private const val SCALE_TALL = 1.8f

/** 去掉四边的空白以后能放东西的那一块（dp） */
private class Room(val width: Float, val height: Float)

/** 底色（iPhone 小组件的 systemBackground：浅色白、深色黑）：Android 12 起照系统的圆角裁，更早的画一块圆角的 */
private fun card(): GlanceModifier =
    if (Build.VERSION.SDK_INT >= 31) {
        GlanceModifier.background(LightPalette.page, DarkPalette.page).cornerRadius(android.R.dimen.system_app_widget_background_radius)
    } else {
        GlanceModifier.background(ImageProvider(R.drawable.glance_card), colorFilter = ColorFilter.tint(Ink.page))
    }

/** 点了打开 App 的哪儿：交给 MainActivity，它照链接打开（AppModel.open） */
private fun open(context: Context, link: String): Action =
    actionStartActivity(Intent(context, MainActivity::class.java).setAction(Intent.ACTION_VIEW).setData(Uri.parse(link)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

@Composable
private fun Small(snapshot: GlanceSnapshot?, rows: List<GlanceAccount>, tool: String, now: Double, look: Look, inner: Room) {
    Column(GlanceModifier.fillMaxSize()) {
        Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Title(tool, look, GlanceModifier.defaultWeight())
            if (rows.isNotEmpty()) Text(GlanceText.count(rows.size), style = look.text(Ink.secondary, NOTE_SP), maxLines = 1, modifier = GlanceModifier.padding(start = 4.dp))
        }
        if (snapshot == null || rows.isEmpty()) {
            Empty(snapshot, tool, look)
        } else {
            // 标题、底下那一行以外的高度（再留 4dp 的余地）放几个
            val room = inner.height - look.line(TITLE_SP) - 4f
            val heights = rows.take(ROWS_MAX).map { look.smallRow(it, it.stateAt(now), now, inner) }
            val n = look.fit(room - look.line(NOTE_SP), SmallSize.ROW_GAP, heights)
            // 字调大以后，底下那一行占了一个账号的地方就不写它（iPhone 的也是先不写它，再少放一个账号）
            val most = if (look.big) max(look.fit(room, SmallSize.ROW_GAP, heights), 1) else n
            Column(GlanceModifier.fillMaxWidth()) {
                for (a in rows.take(max(most, 1))) SmallRow(a, now, look, inner)
            }
            if (most <= n) {
                Spacer(GlanceModifier.defaultWeight())
                Text(
                    GlanceText.updated(now - snapshot.taken), style = look.text(Ink.secondary, NOTE_SP, end = true), maxLines = 1,
                    modifier = GlanceModifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun Listed(snapshot: GlanceSnapshot?, rows: List<GlanceAccount>, tool: String, now: Double, look: Look, inner: Room, tall: Boolean) {
    val gap = if (tall) TallSize.ROW_GAP else LineSize.ROW_GAP
    val room = inner.height - look.line(TITLE_SP)
    val heights = rows.take(ROWS_MAX).map { if (tall) look.tallRow(it, it.stateAt(now), inner) else look.lineRow(it, it.stateAt(now), inner) }
    // 放不下的最后一个换成「另有几个账号」那一句（iPhone 的 list(limit:)）
    val limit = max(look.fit(room, gap, heights), 1)
    val shown = if (rows.size > limit) max(limit - 1, 1) else rows.size
    // 最矮的里字调大以后，放了一个账号就写不下那一句了
    val more = shown < rows.size && (!look.big || room - heights.take(shown).sumOf { (it + gap).toDouble() } >= gap + look.line(NOTE_SP))
    Column(GlanceModifier.fillMaxSize()) {
        Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Title(tool, look, GlanceModifier.defaultWeight())
            if (snapshot != null && rows.isNotEmpty()) {
                Text(GlanceText.updated(now - snapshot.taken), style = look.text(Ink.secondary, NOTE_SP), maxLines = 1, modifier = GlanceModifier.padding(start = 4.dp))
            }
        }
        if (rows.isEmpty()) {
            Empty(snapshot, tool, look)
        } else {
            Column(GlanceModifier.fillMaxWidth()) {
                for (a in rows.take(shown)) if (tall) TallRow(a, now, look, inner) else LineRow(a, now, look, inner)
                if (more) Text(GlanceText.more(rows.size - shown), style = look.text(Ink.secondary, NOTE_SP), maxLines = 1, modifier = GlanceModifier.padding(top = gap.dp))
            }
        }
    }
}

@Composable
private fun Title(tool: String, look: Look, modifier: GlanceModifier) {
    Text(Texts.toolName(tool), style = look.text(Ink.primary, TITLE_SP, FontWeight.Medium), maxLines = 1, modifier = modifier)
}

@Composable
private fun ColumnScope.Empty(snapshot: GlanceSnapshot?, tool: String, look: Look) {
    Column(GlanceModifier.fillMaxWidth().defaultWeight(), verticalAlignment = Alignment.CenterVertically) {
        Text(GlanceText.empty(snapshot != null, tool), style = look.text(Ink.secondary, 12f))
    }
}

/** 有问题（不只是在用、空闲）：写那句话，不写用量 */
private fun troubled(st: GlanceState): Boolean = st.mark != GlanceMark.None && st.mark != GlanceMark.Busy

// 下面几行的空白都用 padding、不用 Spacer：Spacer 也是一个视图（Android 12 以前定了尺寸的占三个），一个小组件的视图有上限（ROWS_MAX）

/** 小的：名字一行，下面是 5 小时、本周用了多少（有问题时是那句话）；字调大以后一行写不下的写两行 */
@Composable
private fun SmallRow(a: GlanceAccount, now: Double, look: Look, inner: Room) {
    val st = a.stateAt(now)
    val lines = look.smallLines(a, st, now, inner)
    Column(GlanceModifier.fillMaxWidth().padding(top = SmallSize.ROW_GAP.dp)) {
        Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Avatar(a, SmallSize.AVATAR, look)
            Text(
                a.name, style = look.text(Ink.primary, SmallSize.NAME_SP, FontWeight.Medium), maxLines = 1,
                modifier = GlanceModifier.defaultWeight().padding(start = SmallSize.GAP.dp),
            )
            Marks(st, look, SmallSize.GAP)
        }
        val second = GlanceModifier.padding(top = SmallSize.LINE_GAP.dp)
        if (troubled(st) || a.meters.isEmpty()) {
            Text(st.line, style = look.text(Ink.secondary, SmallSize.SECOND_SP), maxLines = lines, modifier = second)
        } else if (lines > 1) {
            Column(second) {
                for (m in a.meters.take(2)) Figure(m, now, look, GlanceModifier)
            }
        } else {
            Row(second, verticalAlignment = Alignment.CenterVertically) {
                for ((i, m) in a.meters.take(2).withIndex()) Figure(m, now, look, if (i == 0) GlanceModifier else GlanceModifier.padding(start = SmallSize.FIGURE_GAP.dp))
            }
        }
    }
}

/** 宽的：头像、名字、记号，右边是两条短的用量（有问题时是那句话）；名字放不下时截断名字（字调大以后先写全：Look.bars、Look.said） */
@Composable
private fun LineRow(a: GlanceAccount, now: Double, look: Look, inner: Room) {
    val st = a.stateAt(now)
    val context = LocalContext.current
    val line = troubled(st) || a.meters.isEmpty()
    val meters = a.meters.take(2)
    val bar = if (look.bars(a, st, inner)) LineSize.BAR else null
    // 右边那一块多宽：那句话、用量都照量好的
    val said = look.said(a, st, inner)
    val right = if (line) said.width else look.metersWidth(meters, bar)
    val nameFits = look.width(a.name, LineSize.NAME_SP, bold = true) + look.marksWidth(st, LineSize.GAP) <= inner.width - LineSize.AVATAR - 2 * LineSize.GAP - right
    Row(
        GlanceModifier.fillMaxWidth().padding(top = LineSize.ROW_GAP.dp).clickable(open(context, GlanceLink.account(a))),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(a, LineSize.AVATAR, look)
        Row(GlanceModifier.defaultWeight().padding(start = LineSize.GAP.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                a.name, style = look.text(Ink.primary, LineSize.NAME_SP, FontWeight.Medium), maxLines = 1,
                modifier = if (nameFits) GlanceModifier else GlanceModifier.defaultWeight(),
            )
            Marks(st, look, LineSize.GAP)
        }
        if (line) {
            EndText(said.text, look.text(Ink.secondary, LineSize.LINE_SP, end = said.lines > 1), said.width, look.line(LineSize.LINE_SP), gap = LineSize.GAP, lines = said.lines)
        } else {
            for ((i, m) in meters.withIndex()) Meter(m, now, look, bar, GlanceModifier.padding(start = (if (i == 0) LineSize.GAP else LineSize.METER_GAP).dp))
        }
    }
}

/** 高的：名字、那句话两行，右边两条用量上下排 */
@Composable
private fun TallRow(a: GlanceAccount, now: Double, look: Look, inner: Room) {
    val st = a.stateAt(now)
    val context = LocalContext.current
    val meters = a.meters.take(2)
    val right = look.tallRight(meters)
    val extraMarks = (if (st.risk != null) TallSize.MARK_GAP + GLYPH else 0f) + (if (st.useFirst) TallSize.MARK_GAP + GLYPH else 0f)
    val nameFits = look.width(a.name, TallSize.NAME_SP, bold = true) + extraMarks <= inner.width - TallSize.AVATAR - TallSize.GAP - right
    Row(
        GlanceModifier.fillMaxWidth().padding(top = TallSize.ROW_GAP.dp).clickable(open(context, GlanceLink.account(a))),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(a, TallSize.AVATAR, look)
        Column(GlanceModifier.defaultWeight().padding(start = TallSize.GAP.dp)) {
            Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    a.name, style = look.text(Ink.primary, TallSize.NAME_SP, FontWeight.Medium), maxLines = 1,
                    modifier = if (nameFits) GlanceModifier else GlanceModifier.defaultWeight(),
                )
                if (st.risk != null) RiskMark(look, st.risk, GlanceModifier.padding(start = TallSize.MARK_GAP.dp))
                if (st.useFirst) UseFirst(look, GlanceModifier.padding(start = TallSize.MARK_GAP.dp))
            }
            Row(GlanceModifier.fillMaxWidth().padding(top = TallSize.LINE_GAP.dp), verticalAlignment = Alignment.CenterVertically) {
                Mark(st.mark, look, GlanceModifier)
                Text(
                    st.line, style = look.text(Ink.secondary, TallSize.LINE_SP), maxLines = look.tallLines(a, st, inner),
                    modifier = if (st.mark != GlanceMark.None) GlanceModifier.padding(start = TallSize.MARK_GAP.dp) else GlanceModifier,
                )
            }
        }
        if (meters.isNotEmpty()) {
            Column(GlanceModifier.padding(start = TallSize.RIGHT_GAP.dp), horizontalAlignment = Alignment.End) {
                for ((i, m) in meters.withIndex()) {
                    Meter(m, now, look, TallSize.BAR, if (i == 0) GlanceModifier else GlanceModifier.padding(top = TallSize.METER_GAP.dp), column = true)
                }
            }
        }
    }
}

/** 名字后面的风控盾牌、沙漏、记号（小的、宽的；高的记号在那句话前面）：前面各空 gap */
@Composable
private fun Marks(st: GlanceState, look: Look, gap: Float) {
    if (st.risk != null) RiskMark(look, st.risk, GlanceModifier.padding(start = gap.dp))
    if (st.useFirst) UseFirst(look, GlanceModifier.padding(start = gap.dp))
    Mark(st.mark, look, GlanceModifier.padding(start = gap.dp))
}

/** 高危风控警示（红色盾牌）：仅高风险 / 封号 / 疑似封禁 / 高危关联簇时展示 */
@Composable
private fun RiskMark(look: Look, label: String, modifier: GlanceModifier) {
    Box(modifier) { GlyphImage(look, Glyph.LockShield, GLYPH, Ink.red, label) }
}

/** 建议先用（沙漏）。modifier 是外面那一层的（左边的空白）：定了大小的图片自己不带空白（Glance 的空白在宽度里面） */
@Composable
private fun UseFirst(look: Look, modifier: GlanceModifier) {
    Box(modifier) { GlyphImage(look, Glyph.Hourglass, GLYPH, Ink.accent, GlanceText.USE_FIRST) }
}

/** 那句话前面的小记号（总览的 DeskMoodMark）：额度用完是灰色的月亮，别的是小圆点，空闲不画 */
@Composable
private fun Mark(mark: GlanceMark, look: Look, modifier: GlanceModifier) {
    when (mark) {
        GlanceMark.UsedUp -> Box(modifier) { GlyphImage(look, Glyph.MoonZzz, GLYPH, Ink.secondary) }
        GlanceMark.LoggedOut -> Dot(Ink.gray, modifier)
        GlanceMark.Warn -> Dot(Ink.orange, modifier)
        GlanceMark.Bad -> Dot(Ink.red, modifier)
        GlanceMark.Busy -> Dot(Ink.green, modifier)
        GlanceMark.None -> Unit
    }
}

@Composable
private fun Dot(c: ColorProvider, modifier: GlanceModifier) {
    Box(modifier) { Shape(R.drawable.glance_oval, c, GlanceModifier.size(DOT.dp)) }
}

/** 头像（App 的 AccountAvatar）：那台电脑给的颜色和字，没有字时是个人的图标 */
@Composable
private fun Avatar(a: GlanceAccount, size: Float, look: Look) {
    Box(GlanceModifier.size(size.dp), contentAlignment = Alignment.Center) {
        Shape(R.drawable.glance_oval, Ink.avatar(a.color), GlanceModifier.fillMaxSize())
        if (a.badge.isEmpty()) {
            GlyphImage(look, Glyph.PersonFill, size * 0.52f, Ink.white)
        } else {
            Text(a.badge, style = TextStyle(color = Ink.white, fontSize = look.badgeSp(a.badge, size).sp, fontWeight = FontWeight.Medium), maxLines = 1)
        }
    }
}

/** 画好的白色图标照颜色着色（Glyphs.kt 的线条图标，和 App 里的一样） */
@Composable
private fun GlyphImage(look: Look, g: Glyph, size: Float, c: ColorProvider, description: String? = null) {
    Image(ImageProvider(look.glyph(g, size)), description, GlanceModifier.size(size.dp), colorFilter = ColorFilter.tint(c))
}

/**
 * 一块着色的图形（圆点、头像的底、小条）：白色的图形照颜色着色（着色是 SRC_ATOP，形状照图形的）。是一张图、不是着色的底图：
 * 底图 Glance 另包一层 Box、多放一张图
 */
@Composable
private fun Shape(shape: Int, c: ColorProvider, modifier: GlanceModifier) {
    Image(ImageProvider(shape), null, modifier, contentScale = ContentScale.FillBounds, colorFilter = ColorFilter.tint(c))
}

/**
 * 定宽、靠右的一行字（右边那句话、百分比、上下排时太长的标签），左边空 gap：放进宽、高都定好的 Box 里靠右、上下居中（height 是这一行字的高：Look.line）。
 * Android 12 以前 Glance 给定了宽的外面套一层量尺寸的（complex_fixed_wrap：一个空的 TextView 撑着，照系统默认的字号有十几 dp 高），
 * 里面的贴着那一层的上边，比同一行别的字高一点；高也定了，那一层就和里面的一样高。lines：折成几行（style 带上靠右）
 */
@Composable
private fun EndText(s: String, style: TextStyle, width: Float, height: Float, gap: Float = 0f, lines: Int = 1) {
    Box(GlanceModifier.width((width + gap).dp).height((height * lines).dp).padding(start = gap.dp), contentAlignment = Alignment.CenterEnd) {
        Text(s, style = style, maxLines = lines)
    }
}

/**
 * 一条用量（和总览卡片上的小条一样：过了重置时间写「已重置」，还没有数据写「—」，70% 起字也上色）。bar：小条多宽（null 是只有字）；
 * column：上下排的几条（标签最宽 Look.labelMax，放不下的截断）
 */
@Composable
private fun Meter(m: GlanceMeter, now: Double, look: Look, bar: Float?, modifier: GlanceModifier, column: Boolean = false) {
    val reset = m.isReset(now)
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        val label = look.text(Ink.secondary, METER_SP, end = true)
        val most = look.labelMax(m.label)
        if (column && look.width(m.label, METER_SP) > most) EndText(m.label, label, most, look.line(METER_SP)) else Text(m.label, style = label, maxLines = 1)
        if (bar != null) Bar(if (reset) 0.0 else (m.percent ?: 0.0) / 100, m.percent ?: 0.0, m.stale, bar)
        EndText(value(m, reset), look.text(textColor(m, reset), METER_SP, FontWeight.Medium), look.valueBox, look.line(METER_SP), gap = METER_GAP)
    }
}

/** 只有字的一条（小的）：「5h 42%」 */
@Composable
private fun Figure(m: GlanceMeter, now: Double, look: Look, modifier: GlanceModifier) {
    val reset = m.isReset(now)
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Text(m.label, style = look.text(Ink.secondary, SmallSize.SECOND_SP), maxLines = 1)
        Text(
            value(m, reset), style = look.text(textColor(m, reset), SmallSize.SECOND_SP, FontWeight.Medium), maxLines = 1,
            modifier = GlanceModifier.padding(start = SmallSize.FIGURE_INNER.dp),
        )
    }
}

/** 用量的小条（左边空 METER_GAP）：底是淡淡的一层正文色，上面是用量的颜色（数据过时了淡一些） */
@Composable
private fun Bar(fraction: Double, percent: Double, dim: Boolean, width: Float) {
    val f = fraction.coerceIn(0.0, 1.0).toFloat()
    Box(GlanceModifier.width((width + METER_GAP).dp).height(BAR_HEIGHT.dp).padding(start = METER_GAP.dp), contentAlignment = Alignment.CenterStart) {
        Shape(R.drawable.glance_pill, Ink.track, GlanceModifier.fillMaxSize())
        if (f > 0f) Shape(R.drawable.glance_pill, Ink.usage(percent, dim), GlanceModifier.width((width * f).dp).height(BAR_HEIGHT.dp))
    }
}

private fun value(m: GlanceMeter, reset: Boolean): String = m.percent?.let { if (reset) "已重置" else Texts.percent(it) } ?: "—"

private fun textColor(m: GlanceMeter, reset: Boolean): ColorProvider {
    val p = m.percent
    if (p == null || reset || m.stale) return Ink.secondary
    return if (p < 70) Ink.primary else Ink.usage(p, false)
}

/**
 * 最多放几个账号（放不下的连「另有几个账号」那一句；和 iPhone 大的一样）。也是为了画得出来：Glance 一个小组件最多 500 个视图，
 * 高的一个账号 30 个上下，Android 12 以前定了尺寸的一个占三个、要将近 50 个。WidgetGallery 的 widgets 那一页最底下画着最满的一种
 */
private const val ROWS_MAX = 6

// 尺寸（dp；字号是 sp）：排的时候和量放不放得下的时候（Look）都照这几个，改一处两边一起变

/** 标题（工具名）、右上角和底下的小字（几个、几分钟前更新、另有几个账号）、用量的标签和百分比 */
private const val TITLE_SP = 12f
private const val NOTE_SP = 11f
private const val METER_SP = 11f

/** 沙漏、月亮多大，小圆点多大，用量的小条多高；用量里标签、小条、百分比之间；上下排时标签最宽多少 */
private const val GLYPH = 11f
private const val DOT = 6f
private const val BAR_HEIGHT = 4f
private const val METER_GAP = 4f
private const val LABEL_MAX = 40f
private const val LABEL_MAX_BIG = 64f

/** 宽的一行里放得下两条带小条的用量（再窄只写字） */
private const val BARS_FROM = 240f

/** 小的一个账号（两行）：头像、名字的字号，头像和名字、名字和记号之间，两行之间，下面那一行的字号，两个百分比之间、标签和百分比之间，和上一个账号之间 */
private object SmallSize {
    const val AVATAR = 18f
    const val NAME_SP = 12f
    const val GAP = 5f
    const val LINE_GAP = 3f
    const val SECOND_SP = 11f
    const val FIGURE_GAP = 8f
    const val FIGURE_INNER = 3f
    const val ROW_GAP = 7f
}

/** 宽的一个账号一行：头像、名字的字号，头像和名字、名字和记号、左边和右边那一块之间，右边那句话的字号，两条用量之间、小条多长，和上一个账号之间 */
private object LineSize {
    const val AVATAR = 20f
    const val NAME_SP = 13f
    const val GAP = 6f
    const val LINE_SP = 12f
    const val METER_GAP = 10f
    const val BAR = 24f
    const val ROW_GAP = 7f
}

/**
 * 高的一个账号两行：头像、名字的字号，头像和名字之间，记号和名字、那句话之间，那句话的字号、和名字之间，右边的用量离左边多远、两条之间、小条多长，
 * 和上一个账号之间
 */
private object TallSize {
    const val AVATAR = 26f
    const val NAME_SP = 15f
    const val GAP = 8f
    const val MARK_GAP = 4f
    const val LINE_SP = 11f
    const val LINE_GAP = 1f
    const val RIGHT_GAP = 6f
    const val METER_GAP = 3f
    const val BAR = 34f
    const val ROW_GAP = 10f
}

/**
 * 颜色（App 的 Palette，浅色、深色两套）。Android 12 起两套都交给桌面，照桌面的深浅色挑；更早的 Glance 画的时候照当时的深浅色定下
 * （换了深浅色要重画：CcaApp.onConfigurationChanged）。桌面上着色只能整块换颜色（图片的着色），带透明的那几样（小条的底、
 * 过时的用量、没有颜色的头像）先照底色调好
 */
private object Ink {
    val page = both { it.page }
    val primary = both { it.primary }
    val secondary = both { it.secondary }
    val accent = both { it.accent }
    val green = both { it.green }
    val orange = both { it.orange }
    val red = both { it.red }
    val gray = both { SystemGray }
    val track = both { lerp(it.page, it.primary, 0.09f) }
    val white = DayNight(Color.White, Color.White)
    private val noColor = both { lerp(it.page, SystemGray, 0.6f) }

    fun usage(percent: Double, dim: Boolean): ColorProvider = both { p -> p.usage(percent).let { if (dim) lerp(p.page, it, 0.4f) else it } }

    fun avatar(hex: String?): ColorProvider = hexColor(hex)?.let { DayNight(it, it) } ?: noColor

    private fun both(f: (Palette) -> Color): ColorProvider = DayNight(f(LightPalette), f(DarkPalette))
}

/** 宽的一行右边那句话：写哪一句、占多宽（dp）、折成几行 */
private class Said(val text: String, val width: Float, val lines: Int)

/** 照这台设备的字号（最多 most 倍）、密度量字、算放几个账号，画几个图标（自己画的线条图标，和 App 里的一样） */
private class Look(context: Context, most: Float) {
    private val density = context.resources.displayMetrics.density
    private val system = context.resources.configuration.fontScale
    private val regularPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val boldPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.DEFAULT_BOLD }

    /** 小组件里的字是平常的几倍 */
    private val scale = min(system, most)

    /** 字调大了：排法照 iPhone 调大以后的；平常的字号（和调小了的）还是老样子 */
    val big: Boolean = scale > 1f

    fun text(color: ColorProvider, sp: Float, weight: FontWeight? = null, end: Boolean = false): TextStyle =
        TextStyle(color = color, fontSize = (if (system > scale) sp * scale / system else sp).sp, fontWeight = weight, textAlign = if (end) TextAlign.End else null)

    /** 一行字多宽（dp；粗的照粗体量，宁宽勿窄） */
    fun width(s: String, sp: Float, bold: Boolean = false): Float {
        val p = if (bold) boldPaint else regularPaint
        p.textSize = sp * scale * density
        return p.measureText(s) / density
    }

    /** 一行字多高（dp，连着上下的留白） */
    fun line(sp: Float): Float = sp * 1.34f * scale

    /** 小的第二行写成几行：平常一行；字调大以后一行写不下的（那句话、两条用量）两行 */
    fun smallLines(a: GlanceAccount, st: GlanceState, now: Double, inner: Room): Int {
        if (!big) return 1
        val wide = if (troubled(st) || a.meters.isEmpty()) {
            width(st.line, SmallSize.SECOND_SP)
        } else {
            val figures = a.meters.take(2).map { width(it.label, SmallSize.SECOND_SP) + SmallSize.FIGURE_INNER + width(value(it, it.isReset(now)), SmallSize.SECOND_SP, bold = true) }
            figures.sum() + SmallSize.FIGURE_GAP * (figures.size - 1)
        }
        return if (wide > inner.width) 2 else 1
    }

    fun smallRow(a: GlanceAccount, st: GlanceState, now: Double, inner: Room): Float =
        max(SmallSize.AVATAR, line(SmallSize.NAME_SP)) + SmallSize.LINE_GAP + line(SmallSize.SECOND_SP) * smallLines(a, st, now, inner)

    /** 宽的一行里头像右边放名字、记号和右边那一块的地方 */
    private fun lineRoom(inner: Room): Float = inner.width - LineSize.AVATAR - 2 * LineSize.GAP

    /** 宽的一行里名字和它后面的记号要多宽 */
    private fun nameWidth(a: GlanceAccount, st: GlanceState): Float = width(a.name, LineSize.NAME_SP, bold = true) + marksWidth(st, LineSize.GAP)

    fun metersWidth(meters: List<GlanceMeter>, bar: Float?): Float =
        meters.sumOf { meterWidth(it, bar).toDouble() }.toFloat() + LineSize.METER_GAP * (meters.size - 1)

    /** 宽的一行里画不画用量的小条：太窄的不画；字调大以后，画了就写不全名字的也不画 */
    fun bars(a: GlanceAccount, st: GlanceState, inner: Room): Boolean =
        inner.width >= BARS_FROM && (!big || nameWidth(a, st) + metersWidth(a.meters.take(2), LineSize.BAR) <= lineRoom(inner))

    /** 宽的一行右边那句话：平常最多占六成、截断；字调大以后名字先写全，整句放不下时写短的（iPhone 锁屏上的那一句），短的也放不下就折成两行 */
    fun said(a: GlanceAccount, st: GlanceState, inner: Room): Said {
        val full = width(st.line, LineSize.LINE_SP)
        if (!big) return Said(st.line, ceil(min(full, inner.width * 0.6f)), 1)
        val room = lineRoom(inner)
        val left = room - nameWidth(a, st)
        if (ceil(full) <= left) return Said(st.line, ceil(full), 1)
        val short = if (st.mark == GlanceMark.UsedUp) GlanceText.USED_UP else st.line
        // 名字太长时那句话最多占一半：短的在一半里一行写得下就是一行（别照两行量高：少放账号），名字多得一点地方
        val w = ceil(width(short, LineSize.LINE_SP))
        val most = floor(max(left, room / 2))
        return if (w <= most) Said(short, w, 1) else Said(short, most, 2)
    }

    fun lineRow(a: GlanceAccount, st: GlanceState, inner: Room): Float {
        val lines = if (troubled(st) || a.meters.isEmpty()) said(a, st, inner).lines else 1
        return max(LineSize.AVATAR, max(line(LineSize.NAME_SP), if (lines > 1) line(LineSize.LINE_SP) * lines else 0f))
    }

    /** 高的一行右边的用量占多宽（连着左边的空白） */
    fun tallRight(meters: List<GlanceMeter>): Float = meters.maxOfOrNull { meterWidth(it, TallSize.BAR, column = true) + TallSize.RIGHT_GAP } ?: 0f

    /** 高的那句话写成几行：平常一行；字调大以后一行写不下的两行 */
    fun tallLines(a: GlanceAccount, st: GlanceState, inner: Room): Int {
        if (!big) return 1
        val mark = if (st.mark != GlanceMark.None) GLYPH + TallSize.MARK_GAP else 0f
        val room = inner.width - TallSize.AVATAR - TallSize.GAP - tallRight(a.meters.take(2)) - mark
        return if (width(st.line, TallSize.LINE_SP) > room) 2 else 1
    }

    fun tallRow(a: GlanceAccount, st: GlanceState, inner: Room): Float {
        val words = line(TallSize.NAME_SP) + TallSize.LINE_GAP + line(TallSize.LINE_SP) * tallLines(a, st, inner)
        return max(TallSize.AVATAR, max(words, 2 * line(METER_SP) + TallSize.METER_GAP))
    }

    /** 从头数，room 里放得下几个（heights 是各有多高，每个前面空 gap）；一个也放不下是 0 */
    fun fit(room: Float, gap: Float, heights: List<Float>): Int {
        var left = room + 0.01f
        return heights.takeWhile { left -= it + gap; left >= 0f }.size
    }

    /** 百分比那一格（右对齐）：放得下「100%」「已重置」 */
    val valueBox: Float = ceil(max(30f, max(width("100%", METER_SP, bold = true), width("已重置", METER_SP, bold = true)))) + 1f

    /** 上下排时标签最宽多少：模型名比「5h」「周」宽，字调大以后给它多留一些（iPhone 的 meter 一样） */
    fun labelMax(label: String): Float = if (big && label.length > 2) LABEL_MAX_BIG else LABEL_MAX

    fun meterWidth(m: GlanceMeter, bar: Float?, column: Boolean = false): Float {
        val label = width(m.label, METER_SP).let { if (column) min(it, labelMax(m.label)) else it }
        return label + (bar?.let { METER_GAP + it } ?: 0f) + METER_GAP + valueBox
    }

    /** 名字后面的风控盾牌、沙漏、记号占多宽（Marks） */
    fun marksWidth(st: GlanceState, gap: Float): Float =
        (if (st.risk != null) gap + GLYPH else 0f) + (if (st.useFirst) gap + GLYPH else 0f) + when (st.mark) {
            GlanceMark.None -> 0f
            GlanceMark.UsedUp -> gap + GLYPH
            else -> gap + DOT
        }

    /** 头像里的字多大（sp）：照 App 的 AccountAvatar，直径的 0.44，放不下时缩小、最小一半；不跟着系统的字号变大（头像不变大） */
    fun badgeSp(badge: String, size: Float): Float {
        val full = size * 0.44f
        val w = width(badge, full / scale, bold = true)
        val room = size * 0.8f
        val shrink = if (w > room) max(0.5f, room / w) else 1f
        return full * shrink / system
    }

    fun glyph(g: Glyph, dp: Float): Bitmap = GlyphBitmaps.of(g, ceil(dp * density).toInt())
}

/** 画好的白色图标（桌面上照记号的颜色着色）：同一个、同样大的只画一次 */
private object GlyphBitmaps {
    private val cache = HashMap<Pair<Glyph, Int>, Bitmap>()

    @Synchronized
    fun of(g: Glyph, px: Int): Bitmap =
        cache.getOrPut(g to px) {
            val b = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
            CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(b.asImageBitmap()), Size(px.toFloat(), px.toFloat())) { drawGlyph(g, Color.White) }
            b
        }
}
