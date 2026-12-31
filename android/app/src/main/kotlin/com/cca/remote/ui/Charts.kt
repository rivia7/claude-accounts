// 按时间排的柱状图（ios/App/Views/Charts.swift，iPhone 照 Mac App 的 SlotChart.swift、CostSection.swift 的 CostBarChart、CostView.swift 的
// CostChart）：每周用量的图、折合金额的图共用一个骨架，所以两种图的排法、点选一个样子。手机上没有悬停：点一根柱子选中它（下面那一行说它），
// 再点一下取消。宽度、间距按 dp 算（iPhone 的点），刻度、范围的算法和 iPhone 的一字不差
package com.cca.remote.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.CostDevice
import com.cca.remote.kit.CostHitBase
import com.cca.remote.kit.CostModel
import com.cca.remote.kit.CostPeriod
import com.cca.remote.kit.UsageWeek
import com.cca.remote.kit.roundAway
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostScopeOption
import java.time.Instant
import java.time.ZoneId

/** 柱子下面写不写日期时用得到的：第几项（从 0 数）、一共几项、这一项占多宽、整周（整天）的一项占多宽（dp）、日期的字比平常大几倍 */
data class SlotPlace(val index: Int, val count: Int, val width: Double, val fullWidth: Double, val text: Double = 1.0)

/** 骨架里的一项：在横轴上占的那一段（dp），用结束时间认（点的是哪一项） */
class ChartSlot<T>(val index: Int, val item: T, val key: Double, val x0: Double, val x1: Double) {
    val mid: Double get() = (x0 + x1) / 2
    val width: Double get() = x1 - x0
}

/** 每一项在横轴上占的那一段（看不见的、不到 1 dp 宽的不要） */
fun <T> chartSlots(items: List<T>, span: (T) -> Pair<Double, Double>, domain: ClosedFloatingPointRange<Double>, width: Double): List<ChartSlot<T>> =
    items.mapIndexedNotNull { i, item ->
        val (start, end) = span(item)
        CostChart.slot(start, end, domain, width)?.let { ChartSlot(i, item, end, it.first, it.second) }
    }

/** 图上的小字（日期、刻度）：caption2、数字等宽 */
@Composable
private fun chartText(color: Color): TextStyle = Type.caption2.copy(fontFeatureSettings = Type.digits, color = color)

/** 这种字比平常大几倍（系统的字号；调小了的照平常算）：照它放大的宽、高（iPhone 上宽是 DynamicTypeSize.scale，高是 ScaledMetric）。Android 14 起大的字放大得少一些，所以照哪种字算要说清楚 */
@Composable
internal fun textScale(style: TextStyle): Float = with(LocalDensity.current) { maxOf(style.fontSize.toDp().value / style.fontSize.value, 1f) }

/** 图上的小字比平常大几倍：给它留的高、日期隔多远照着放大 */
@Composable
internal fun chartTextScale(): Float = textScale(Type.caption2)

/** 图里给字留的高（平常的字号下）：顶上的空（最高的刻度有一半在上面）、柱子下面写日期的那一行。字大了跟着放大，图也高这么多（chartHeight），柱子照旧那么高 */
internal object ChartRoom {
    val top = 6.dp
    val dates = 18.dp
}

/** 写日期的图多高：平常是 plain */
@Composable
internal fun chartHeight(plain: Dp): Dp = plain + (ChartRoom.top + ChartRoom.dates) * (chartTextScale() - 1f)

/**
 * 骨架（iPhone 的 SlotChart）：每一项在横轴上占它那一段（横轴的范围由用的地方给：统计页所有行同一个，上下对得齐），柱子在这一段的正中间，
 * 一项太窄（中间重新计时的那一周）时柱子跟着变细；选中的那一列垫一层浅底；柱子下面可以写日期（dateRow 是 0 时不写）。
 * bar 在柱子那一格里画（原点是那一格的左上角）。onPick 给了才能点（再点一下选中的那一项取消）
 */
@Composable
fun <T> SlotChart(
    items: List<T>,
    span: (T) -> Pair<Double, Double>,
    domain: ClosedFloatingPointRange<Double>,
    barWidth: Dp,
    modifier: Modifier = Modifier,
    topInset: Dp = 0.dp,
    dateRow: Dp = 0.dp,
    picked: Double? = null,
    onPick: ((Double?) -> Unit)? = null,
    label: (T, SlotPlace) -> String? = { _, _ -> null },
    accessibility: (T) -> Pair<String, String>,
    bar: DrawScope.(T, Size) -> Unit,
) {
    val p = palette
    val measurer = rememberTextMeasurer()
    val dim = chartText(p.secondary)
    val strong = chartText(p.primary)
    val big = chartTextScale()
    BoxWithConstraints(modifier) {
        val slots = chartSlots(items, span, domain, maxWidth.value.toDouble())
        val full = slots.maxOfOrNull { it.width } ?: 0.0
        val tap = if (onPick == null) Modifier else Modifier.pointerInput(slots, picked) {
            detectTapGestures { pt ->
                val x = pt.x / density
                val hit = slots.firstOrNull { it.x0 <= x && x < it.x1 }?.key
                onPick(if (hit == picked) null else hit)
            }
        }
        Canvas(Modifier.fillMaxSize().then(tap)) {
            val top = topInset.toPx()
            val dr = dateRow.toPx()
            val plot = maxOf(size.height - top - dr, 1f)
            for (s in slots) {
                val chosen = s.key == picked
                val x0 = (s.x0 * density).toFloat()
                val w = (s.width * density).toFloat()
                val mid = (s.mid * density).toFloat()
                if (chosen) {
                    drawRoundRect(
                        p.primary.copy(alpha = 0.06f), Offset(x0 + 2.dp.toPx(), 0f), Size(maxOf(w - 4.dp.toPx(), 0f), size.height),
                        CornerRadius(8.dp.toPx()),
                    )
                }
                val bw = minOf(barWidth.toPx(), maxOf(w * 0.6f, 2.dp.toPx()))
                translate(mid - bw / 2, top) { bar(s.item, Size(bw, plot)) }
            }
            if (dr <= 0) return@Canvas
            val dates = slots.mapNotNull { s -> label(s.item, SlotPlace(s.index, items.size, s.width, full, big.toDouble()))?.let { s to it } }
            val places = CostChart.datePlaces(dates.map { (s, text) -> text to s.mid }, (size.width / density).toDouble(), big.toDouble())
            for ((date, place) in dates.zip(places)) {
                val x = place ?: continue
                val t = measurer.measure(date.second, if (date.first.key == picked) strong else dim)
                drawText(t, topLeft = Offset((x * density).toFloat() - t.size.width / 2f, size.height - dr / 2 - t.size.height / 2f))
            }
        }
        // 读屏：一项一个（照柱子那一段），能点的说选没选中、点了做什么
        for (s in slots) {
            val (l, v) = accessibility(s.item)
            Box(
                Modifier.offset(x = s.x0.dp).width(s.width.dp).fillMaxHeight().semantics {
                    contentDescription = l
                    stateDescription = v
                    if (onPick != null) {
                        selected = s.key == picked
                        onClick(label = if (s.key == picked) "取消选中" else "查看这一项") {
                            onPick(if (s.key == picked) null else s.key)
                            true
                        }
                    }
                },
            )
        }
    }
}

/** 图怎么排（纯函数）：纵轴的刻度、横轴的范围、表头的日期（iPhone 的 CostChart，照 Mac App 的） */
object CostChart {
    const val week = 7 * 86400.0
    const val day = 86400.0

    /** 按周看的范围（最近 12 周和这一周）、按天看的范围（最近 30 天） */
    const val weekSpan = 13 * week
    const val daySpan = 30 * day

    /** 柱子顶上至少留这么多空：最高的那根最多到纵轴的九成 */
    const val headroom = 0.9

    /** 日期之间至少隔这么宽（「11/30」放得下） */
    const val dayLabelMinWidth = 34.0

    /** 纵轴最高到多少的候选（乘 10 的几次方）：一半也是整齐的数（刻度是 0、一半、最高） */
    val topSteps = listOf(1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0)

    /** 纵轴最高到多少（美元）：最高的那根不超过它的九成，取 topSteps 乘 10 的几次方里够用的最小的那个，最少 1；都是 0 时是 1 */
    fun niceTop(maxValue: Double): Double {
        if (!maxValue.isFinite() || maxValue <= 0) return 1.0
        val target = maxValue / headroom
        var p = Math.pow(10.0, Math.floor(Math.log10(target)))
        while (p.isFinite()) {
            for (m in topSteps) if (m * p >= target * (1 - 1e-12)) return maxOf(m * p, 1.0)
            p *= 10
        }
        return maxOf(target, 1.0)
    }

    /** 纵轴的刻度：0、一半、最高 */
    fun ticks(top: Double): List<Double> = listOf(0.0, top / 2, top)

    /** 纵轴的刻度写出来（「$0」「$25」「$50」） */
    fun axisLabels(top: Double): List<String> = ticks(top).map { Texts.moneyAxis(it) }

    /**
     * 账号页每周用量的图右边留多宽（Mac App 的 gutterLabels）：和下面折合金额的纵轴一样宽，同一周的柱子上下对齐。折合金额画了图时
     * 是它纵轴的刻度（CostSection 的 chartTile：这一段有不是 0 的才画），没画时是空的（不留）
     */
    fun gutterLabels(c: AccountCost?, days: Boolean): List<String> {
        val bars = c?.periods(days) ?: return emptyList()
        if (bars.none { it.cents > 0 }) return emptyList()
        return axisLabels(niceTop(maxUSD(listOf(bars))))
    }

    /** 几行里最高的一根（美元） */
    fun maxUSD(lists: List<List<CostPeriod>>): Double = lists.flatten().maxOfOrNull { it.usd } ?: 0.0

    /** 横轴的范围：最右边是最晚结束的那一项（这一周、今天的结束时间）和现在里晚的那个，往左 13 周 / 30 天。各行用同一个（上下对得齐） */
    fun domain(lists: List<List<CostPeriod>>, days: Boolean, now: Double): ClosedFloatingPointRange<Double> {
        val right = maxOf(now, lists.flatten().maxOfOrNull { it.endEpoch } ?: now)
        return (right - (if (days) daySpan else weekSpan))..right
    }

    /** 一项在横轴上占的那一段（只算看得见的部分；不到 1 dp 宽的不画） */
    fun slot(start: Double, end: Double, domain: ClosedFloatingPointRange<Double>, width: Double): Pair<Double, Double>? {
        val span = domain.endInclusive - domain.start
        if (!(span > 0) || !(width > 0)) return null
        fun x(t: Double) = (t - domain.start) / span * width
        val x0 = maxOf(x(start), 0.0)
        val x1 = minOf(x(end), width)
        return if (x1 - x0 >= 1) x0 to x1 else null
    }

    /** 按周的日期：隔 weekLabelStride 根写一个，从这一周往前数；中间重新计时、比别的窄又放不下字的那一项不写 */
    fun weekLabel(text: String, p: SlotPlace): String? {
        val whole = p.width >= minOf(16.0, p.fullWidth - 0.5)
        return if (whole && (p.count - 1 - p.index) % weekLabelStride(p.fullWidth, p.text) == 0) text else null
    }

    /**
     * 按周看时隔几根写一个日期：放得下就每根都写，手机上一周多半没有一个日期宽，隔到放得下为止（平常的字号下隔一根；Mac 那么窄时不写）。
     * text：系统的字号调大以后字大几倍，隔得跟着远
     */
    fun weekLabelStride(slotWidth: Double, text: Double = 1.0): Int = (1..12).firstOrNull { labelsFit(it, slotWidth, text) } ?: 13

    /** 按天看时隔几天写一个日期：一天的宽度乘它至少要放得下一个日期（1、2、7、14 天里最小的那个；text 同 weekLabelStride） */
    fun dayLabelStride(slotWidth: Double, text: Double = 1.0): Int =
        listOf(1, 2, 7, 14).firstOrNull { labelsFit(it, slotWidth, text) } ?: 14

    /**
     * 隔 step 根写一个放不放得下。字大了，最右边的「本周」「今天」往里挪到不出去（datePlaces）：它和左边那个之间也要放得下（半个日期 16、
     * 它自己 22、空 1.5），不然左边那个不写，日期之间就一段宽一段窄
     */
    private fun labelsFit(step: Int, slotWidth: Double, text: Double): Boolean =
        slotWidth * step >= dayLabelMinWidth * text && (text <= 1 || slotWidth * (step + 0.5) >= 39.5 * text)

    /** 柱子下面的一个日期有多宽（平常的字号下）：数字 7，「/」4，「本周」「今天」一个字 11 */
    fun dateWidth(date: String): Double = date.sumOf { c -> if (c in '0'..'9') 7.0 else if (c.code < 128) 4.0 else 11.0 }

    /**
     * 几个日期写在哪（各自的中间；不写的是 null）。dates：写什么、那一项的中间，从左到右；width：图多宽。平常就在那一项的正中间；字大了
     * （text 倍）挨着两头的往里挪，不戳到图外面、不碰到右边的刻度。从最右边往前排，会碰到右边那个的不写：两头的往里挪了、中间夹着很窄的
     * 一周（中途重新计时）时，隔开几根的两个也会碰到一起
     */
    fun datePlaces(dates: List<Pair<String, Double>>, width: Double, text: Double = 1.0): List<Double?> {
        var free = Double.POSITIVE_INFINITY
        return dates.asReversed().map { (date, mid) ->
            val half = dateWidth(date) * text / 2
            val x = if (text > 1) maxOf(minOf(mid, width - half), half) else mid
            if (x + half <= free) x.also { free = x - half - 1.5 } else null
        }.asReversed()
    }

    /**
     * 表头的日期（用量统计页、折合金额页，和各行的小图同一个时间范围）：从今天往前每隔几周（按天看时每隔几天）一个（时间、横坐标）。
     * 挨着两头的往里挪到 edge；隔 2、3、4、6 周（按天 7、14 天）里取最密、又一个都不用跳过的。从右往左排，第一个是今天
     */
    fun statsTicks(
        domain: ClosedFloatingPointRange<Double>, now: Double, width: Double, days: Boolean = false, edge: Double = 18.0,
    ): List<Pair<Double, Double>> {
        val span = domain.endInclusive - domain.start
        if (!(span > 0) || !span.isFinite() || !now.isFinite() || !(width > 2 * edge)) return emptyList()
        val start = if (days) domain.endInclusive - day / 2 else now
        val strides = if (days) listOf(7, 14).map { it * day } else listOf(2, 3, 4, 6).map { it * week }
        var out = ArrayList<Pair<Double, Double>>()
        for (step in strides) {
            out = ArrayList()
            var t = start
            var skipped = false
            while (t >= domain.start) {
                val x = minOf(maxOf((t - domain.start) / span * width, edge), width - edge)
                if (out.lastOrNull()?.let { it.second - x >= dayLabelMinWidth } != false) out.add(t to x) else skipped = true
                t -= step
            }
            if (!skipped) break
        }
        return out
    }

    /**
     * 几个账号按天的金额加在一起（折合金额页合计那一块的 30 天）：以最晚结束的那一份为准，别的每一天落在它哪一天里就加到哪一天
     * （几台电脑的时区不一样、有的电脑好几天没放上来时，日子也对得上；落在外面的不算）
     */
    fun sumDays(lists: List<List<CostPeriod>>): List<CostPeriod> {
        val base = lists.maxByOrNull { it.lastOrNull()?.endEpoch ?: 0.0 } ?: return emptyList()
        if (base.isEmpty()) return emptyList()
        val cents = LongArray(base.size)
        for (l in lists) {
            for (p in l) {
                val mid = (p.startEpoch + p.endEpoch) / 2
                val i = base.indexOfFirst { it.startEpoch <= mid && mid < it.endEpoch }
                if (i >= 0) cents[i] += p.cents
            }
        }
        return base.mapIndexed { i, p -> CostPeriod(p.startEpoch, p.endEpoch, cents[i], p.current, false, date = p.date) }
    }

    // ---- 几个账号加起来（折合金额页合计那一块；Mac App 是 cca 给的 cost_total）

    /**
     * 缓存命中率：照读缓存的、输入的 token 先加起来再算（cca 的 cost_total 一样的算法，不是把比率平均）；有账号没给 token（以前的 cca、
     * 只看一台设备时那一台的那一份）时只有一个账号有用量才照它的，不然算不出来（null，不写）
     */
    fun combinedHit(costs: List<AccountCost>, days: Boolean): Double? {
        val used = costs.filter { it.total(days) > 0 || it.cacheHit(days) != null }
        if (used.all { it.hitBase(days) != null }) {
            used.mapNotNull { it.hitBase(days) }.fold(CostHitBase(0, 0)) { a, b -> a + b }.ratio?.let { return it }
        }
        return if (used.size == 1) used[0].cacheHit(days) else null
    }

    /**
     * 按模型的：几个账号的同一个模型加在一起、排好（CostModel.combined：没有按模型记下的那一部分在最后，别的按近 12 周的金额、
     * 请求数从多到少）
     */
    fun combinedModels(costs: List<AccountCost>): List<CostModel> = CostModel.combined(costs.map { it.models ?: emptyList() })

    /**
     * 按模型的那一块里「其他」（美分）：这一段的合计减去列出的各个模型（电脑只放前 12 个：status.rs 的 COST_MODELS）；差几分钱的是
     * 四舍五入（合计是 cca 算好的，各项到分以后再加会差一两分），不算。电脑没放按模型的（账号太多）时是整个合计
     */
    fun modelOther(c: AccountCost, days: Boolean): Long {
        val models = c.models ?: return c.total(days)
        val other = c.total(days) - models.sumOf { it.cents(days) }
        return if (other > models.size) other else 0L
    }
}

/** 表头里小图上面的日期：最右边是今天，往前每隔几周（按天看时每隔几天）一个（CostChart.statsTicks）；today：旁边那一栏已经写着「今天」时不写 */
@Composable
fun StatsTimeScale(domain: ClosedFloatingPointRange<Double>, now: Double, modifier: Modifier = Modifier, days: Boolean = false, today: Boolean = true) {
    val measurer = rememberTextMeasurer()
    val style = chartText(palette.secondary)
    // 字大几倍，日期隔多远、离两头多远也大几倍（照窄这么多倍的一栏排，再放回来），不叠在一起
    val big = chartTextScale()
    Canvas(modifier.fillMaxWidth().height(16.dp * big).clearAndSetSemantics {}) {
        val ticks = CostChart.statsTicks(domain, now, (size.width / density / big).toDouble(), days)
        for ((i, tick) in ticks.withIndex()) {
            if (i == 0 && !today) continue
            val text = if (i == 0) "今天" else scaleDay(ticks[0].first - tick.first, now)
            val t = measurer.measure(text, style)
            drawText(t, topLeft = Offset((tick.second * density * big).toFloat() - t.size.width / 2f, size.height / 2 - t.size.height / 2f))
        }
    }
}

/** 往前第几天的日期：按日历从今天往回数整天 */
private fun scaleDay(back: Double, now: Double): String {
    val today = Instant.ofEpochMilli((now * 1000).toLong()).atZone(ZoneId.systemDefault()).toLocalDate()
    val d = today.minusDays(roundAway(back / 86400).toLong())
    return d.monthValue.toString() + "/" + d.dayOfMonth
}

/** 柱子的颜色（中性色：折了多少钱没有好坏）、刻度的横线 */
val Palette.bar: Color get() = primary.copy(alpha = 0.62f)
val Palette.grid: Color get() = primary.copy(alpha = 0.08f)

/**
 * 折合金额的柱状图（iPhone 的 CostBarChart）：账号页的大图、折合金额页合计的 30 天（右边写纵轴的刻度、柱子下面写日期、能点），
 * 折合金额页每一行的小图（compact：不写日期、不画刻度，所有行同一个横轴、同一个纵轴）。柱子是中性色，开始时还没有记录的那一项填灰色；
 * 美元没有上限，所以画了纵轴：右边三个刻度（0、一半、最高）和很淡的横线。requests：读屏里说不说请求数（cca 只给整个账号的）
 */
@Composable
fun CostBarChart(
    bars: List<CostPeriod>,
    days: Boolean,
    domain: ClosedFloatingPointRange<Double>,
    top: Double,
    now: Double,
    modifier: Modifier = Modifier,
    requests: Boolean = false,
    compact: Boolean = false,
    picked: Double? = null,
    onPick: ((Double?) -> Unit)? = null,
) {
    val p = palette
    val ticks = CostChart.ticks(top)
    val big = chartTextScale()
    val topInset = if (compact) 0.dp else ChartRoom.top * big
    val dateRow = if (compact) 0.dp else ChartRoom.dates * big
    // 读屏先说这是什么图，再一根一根念（iPhone 的 accessibilityElement(children: .contain) 加名字）
    Row(
        modifier.semantics {
            contentDescription = if (days) "每天折合金额" else "每周折合金额"
            isTraversalGroup = true
        },
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.weight(1f).fillMaxHeight()) {
            Canvas(Modifier.fillMaxSize().clearAndSetSemantics {}) {
                val ti = topInset.toPx()
                val plot = maxOf(size.height - ti - dateRow.toPx(), 1f)
                for (v in if (compact) listOf(0.0) else ticks) {
                    val y = ti + plot * (1 - (v / top).toFloat())
                    drawLine(p.grid, Offset(0f, y), Offset(size.width, y), 1.dp.toPx())
                }
            }
            SlotChart(
                bars, { it.startEpoch to it.endEpoch }, domain, if (compact) 5.dp else 10.dp, Modifier.fillMaxSize(), topInset, dateRow, picked, onPick,
                label = { b, place ->
                    val text = Texts.costLabel(b, days)
                    if (!days) {
                        CostChart.weekLabel(text, place)
                    } else {
                        val stride = CostChart.dayLabelStride(place.fullWidth, place.text)
                        if ((place.count - 1 - place.index) % stride == 0) text else null
                    }
                },
                accessibility = { b ->
                    val label = if (b.current) (if (days) "今天" else "本周至今") else Texts.costRange(b, days, now)
                    var value = Texts.money(b.cents)
                    if (requests && b.requests > 0) value += "，" + Texts.grouped(b.requests) + " 次请求"
                    if (b.partial) value += "，这一项开始时还没有记录"
                    label to value
                },
            ) { b, s -> costColumn(b.usd, top, if (b.partial) p.dim else p.bar, s) }
        }
        if (!compact) AxisLabels(CostChart.axisLabels(top), ticks, top, topInset, dateRow)
    }
}

/** 一根柱子（iPhone 的 CostColumn）：和每周用量的条一个形状（两头圆），只是没有底槽（钱没有上限）。很少时圆头落在实际的高度，多出来的按形状裁掉 */
fun DrawScope.costColumn(usd: Double, top: Double, color: Color, s: Size) {
    val w = s.width
    val h = s.height
    val fill = if (usd > 0 && top > 0) maxOf(h * minOf(usd / top, 1.0).toFloat(), 1.5.dp.toPx()) else 0f
    if (fill <= 0f) return
    val r = CornerRadius(w / 2)
    clipPath(Path().apply { addRoundRect(RoundRect(0f, 0f, w, h, r)) }) {
        val bh = maxOf(fill, w)
        drawRoundRect(color, Offset(0f, h - bh + maxOf(w - fill, 0f)), Size(w, bh), r)
    }
}

/**
 * 一周的条：竖着的用量条（iPhone 的 WeekBar）。底槽是这一周的额度（100%），高是 100 / top；从下往上填；超过 100% 的（中间重置过）
 * 整根高出底槽
 */
fun DrawScope.weekBar(percent: Double, top: Double, color: Color, track: Color, s: Size) {
    val w = s.width
    val h = s.height
    val scale = maxOf(top, 100.0)
    val trackH = (h * 100 / scale).toFloat()
    val fill = if (percent > 0) maxOf((h * minOf(percent, scale) / scale).toFloat(), 1.5.dp.toPx()) else 0f
    val r = CornerRadius(w / 2)
    if (fill > trackH) {
        drawRoundRect(color, Offset(0f, h - fill), Size(w, fill), r)
        return
    }
    val y0 = h - trackH
    clipPath(Path().apply { addRoundRect(RoundRect(0f, y0, w, h, r)) }) {
        drawRoundRect(track, Offset(0f, y0), Size(w, trackH), r)
        if (fill > 0f) {
            val bh = maxOf(fill, w)
            drawRoundRect(color, Offset(0f, h - bh + maxOf(w - fill, 0f)), Size(w, bh), r)
        }
    }
}

/** 图例里的一根小柱子（5 × 12） */
@Composable
fun LegendBar(color: Color) {
    Canvas(Modifier.size(5.dp, 12.dp).clearAndSetSemantics {}) { drawRoundRect(color, cornerRadius = CornerRadius(size.width / 2)) }
}

/** 每周用量的图右边留的那一栏（看不见的刻度撑开，和下面折合金额的纵轴一样宽：同一周的柱子上下对齐）：账号页上设，别处是空的 */
val LocalWeeklyGutter = compositionLocalOf { emptyList<String>() }

/** 纵轴那一栏：宽是最宽的那个刻度；ticks 是 null 时只占地方、不写字（iPhone 的 AxisColumn） */
@Composable
private fun AxisLabels(labels: List<String>, ticks: List<Double>?, top: Double, topInset: Dp, dateRow: Dp) {
    val measurer = rememberTextMeasurer()
    val style = chartText(palette.secondary)
    val width = with(LocalDensity.current) { (labels.maxOfOrNull { measurer.measure(it, style).size.width } ?: 0).toDp() }
    Canvas(Modifier.width(width).fillMaxHeight().clearAndSetSemantics {}) {
        if (ticks == null) return@Canvas
        val ti = topInset.toPx()
        val plot = maxOf(size.height - ti - dateRow.toPx(), 1f)
        for ((v, text) in ticks.zip(labels)) {
            val t = measurer.measure(text, style)
            // 字大得上下碰到一起时，中间那个不写
            if (v > 0 && v < top && plot / 2 < t.size.height) continue
            drawText(t, topLeft = Offset(0f, ti + plot * (1 - (v / top).toFloat()) - t.size.height / 2f))
        }
    }
}

/** 纵轴那一栏只占地方（每周用量的图右边：和下面折合金额的纵轴一样宽） */
@Composable
fun AxisColumn(labels: List<String>) = AxisLabels(labels, null, 1.0, 0.dp, 0.dp)

/** 图例：前面是一根小的灰柱子（开始时还没有记录的那一项） */
@Composable
fun CostPartialLegend() {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        LegendBar(palette.dim)
        Text("颜色较浅的：那一项开始时还没有记录，实际可能更多。", style = Type.caption, color = palette.secondary)
    }
}

/**
 * 按模型分开的金额（iPhone 的 CostModelList）：一个模型一行：名字、一根细条（这一行的金额占这几行加起来的多少）、金额（都没有公开价格的写
 * 「没有公开价格」，暂按同系列的价格估算的新模型前面加「≈」），名字下面一行小字是请求数和缓存命中率，再下面一行是这一段的 token。
 * 字大了、名字会被金额挤成「cod…iew」时（RoomFor），名字自己占一行，金额和细条写在它下面（各行的细条从同一个地方画起，比得出长短）。
 * 按周看是近 12 周的，按天看是 30 天的，这一段里没有用量的不列；按天看照 30 天的金额、请求数重新排。电脑只放前 12 个：其余的算「其他」
 * （other，CostChart.modelOther）；没有按模型记下的那一部分在最后、灰字。review：Codex 的自动审查用的模型（估算的说法和新模型分开）
 */
@Composable
fun CostModelList(models: List<CostModel>, days: Boolean, other: Long = 0, review: String? = null) {
    val shown = models.filter { !it.range(days).isEmpty }
    if (shown.isEmpty()) return
    val p = palette
    val rows = costModelEntries(shown, days, other)
    val sum = rows.sumOf { it.cents }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(Texts.costModelsTitle(days), style = Type.caption, color = p.secondary, modifier = Modifier.semantics { heading() })
        // 并排要多宽：细条和两处间距，平常的字号下名字（「claude-opus-5-6」，130）和金额（72）
        RoomFor(fixed = 76.dp, text = 202.dp) { tall ->
            Column(verticalArrangement = Arrangement.spacedBy(if (tall) 12.dp else 7.dp)) { for (r in rows) ModelRow(r, sum, tall) }
        }
        Texts.costEstimated(shown, days, review)?.let { Text(it, style = Type.caption, color = p.secondary) }
    }
}

@Composable
private fun ModelRow(r: ModelEntry, sum: Long, tall: Boolean) {
    val p = palette
    val style = Type.subheadline.copy(fontFeatureSettings = Type.digits)
    val small = Type.caption.copy(fontFeatureSettings = Type.digits)
    val name = if (r.dim) p.secondary else p.primary
    val money = if (r.dimMoney) p.secondary else p.primary
    val share = if (sum > 0) r.cents.toDouble() / sum else 0.0
    Column(
        Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = r.name + "，" + r.spoken },
        verticalArrangement = Arrangement.spacedBy(1.dp),
    ) {
        if (tall) Text(r.name, style = style, color = name)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            // 没有金额的（没有公开价格）没有细条：不给它留地方
            if (tall) {
                Text(r.money, style = style, color = money, modifier = Modifier.widthIn(min = 72.dp * textScale(style)))
                if (r.cents > 0) CostShareBar(share, Modifier.weight(1f))
            } else {
                Text(r.name, style = style, color = name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f))
                if (r.cents > 0) CostShareBar(share, Modifier.width(56.dp))
                Text(r.money, style = style, color = money, maxLines = 1, textAlign = TextAlign.End, modifier = Modifier.widthIn(min = 72.dp))
            }
        }
        r.sub?.let { Text(it, style = small, color = p.secondary, maxLines = if (tall) Int.MAX_VALUE else 1) }
        r.tokens?.let { Text(it, style = small, color = p.secondary) }
    }
}

/** 按模型那一块的一行：名字、金额、多少美分（细条的长短）、名字灰字（其他、没按模型记下的）、金额灰字（再加上都没有公开价格的）、小字、token、读屏念的 */
private class ModelEntry(
    val name: String, val money: String, val cents: Long, val dim: Boolean, val dimMoney: Boolean, val sub: String?, val tokens: String?, val spoken: String,
)

/** 有名字的（按天看照金额、请求数重排）、其他、没按模型记下的 */
private fun costModelEntries(shown: List<CostModel>, days: Boolean, other: Long): List<ModelEntry> {
    val named = shown.withIndex().filter { it.value.name != null }.sortedWith { a, b ->
        if (!days) return@sortedWith a.index.compareTo(b.index)
        val x = a.value.days
        val y = b.value.days
        when {
            x.cents != y.cents -> y.cents.compareTo(x.cents)
            x.requests != y.requests -> y.requests.compareTo(x.requests)
            else -> a.index.compareTo(b.index)
        }
    }.map { it.value }
    fun entry(m: CostModel): ModelEntry {
        val x = m.range(days)
        return ModelEntry(
            Texts.costModelName(m), Texts.costModelMoney(m, days), x.cents, m.name == null, x.allUnpriced || m.name == null, Texts.costModelSub(x),
            Texts.costModelTokens(x), Texts.costModelValue(m, days),
        )
    }
    val rest = if (other > 0) listOf(ModelEntry("其他", Texts.money(other), other, true, true, null, null, Texts.money(other))) else emptyList()
    return named.map { entry(it) } + rest + shown.filter { it.name == null }.map { entry(it) }
}

/** 设备的名字（窄的时候从中间截）和后面的「（这台电脑）」（不截：截掉了就看不出是哪台） */
@Composable
fun CostDeviceName(device: CostDevice, style: TextStyle, color: Color, modifier: Modifier = Modifier) {
    Row(modifier) {
        Text(device.name, style = style, color = color, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f, fill = false))
        Texts.costDeviceMark(device)?.let { Text(it, style = style, color = color, maxLines = 1, softWrap = false) }
    }
}

/** 按模型、按设备那一块的细条：这一行的金额占多少（没有底槽；很少时至少一个圆点那么长） */
@Composable
fun CostShareBar(fraction: Double, modifier: Modifier = Modifier) {
    val c = palette.bar
    Canvas(modifier.height(10.dp).clearAndSetSemantics {}) {
        if (fraction <= 0) return@Canvas
        val h = 5.dp.toPx()
        val w = maxOf(size.width * minOf(fraction, 1.0).toFloat(), 4.dp.toPx())
        drawRoundRect(c, Offset(0f, (size.height - h) / 2), Size(w, h), CornerRadius(h / 2))
    }
}

/** 同步的状态、还没算进来的设备（Texts.costNotes）：要处理的橙色，别的灰字 */
@Composable
fun CostNoteLine(note: CostNote) {
    val color = if (note.warning) palette.orange else palette.secondary
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
        GlyphIcon(if (note.warning) Glyph.Warning else Glyph.Info, tint = color, size = 14.dp, modifier = Modifier.padding(top = 1.dp))
        Text(note.text, style = Type.caption, color = color)
    }
}

/** 下拉菜单里的一项（iPhone 的 Picker 里的一项）：选着的前面打勾；divider：上面画一条分隔线 */
class MenuChoice(val label: String, val selected: Boolean, val divider: Boolean = false, val onClick: () -> Unit)

/** 下拉菜单（iPhone 的 Menu + Picker）：点了一项就收起来 */
@Composable
fun ChoiceMenu(expanded: Boolean, onDismiss: () -> Unit, choices: List<MenuChoice>) {
    DropdownMenu(expanded, onDismissRequest = onDismiss) {
        for (c in choices) {
            if (c.divider) HorizontalDivider(Modifier.padding(vertical = 4.dp), color = palette.hairline)
            DropdownMenuItem(
                text = { Text(c.label, style = Type.callout) },
                onClick = {
                    onDismiss()
                    c.onClick()
                },
                leadingIcon = { Box(Modifier.width(18.dp)) { if (c.selected) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
                modifier = Modifier.semantics { selected = c.selected },
            )
        }
    }
}

/** 一个下拉筛选的按钮带着它的菜单：按钮上是现在选的（FilterChipLabel），点开是 choices */
@Composable
fun FilterMenu(
    title: String,
    on: Boolean,
    spoken: String,
    choices: List<MenuChoice>,
    modifier: Modifier = Modifier,
    glyph: Glyph? = null,
    seal: String? = null,
    hint: String? = null,
) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        FilterChipLabel(
            title, glyph, on,
            Modifier.clickable(onClickLabel = hint ?: "选择") { open = true }.semantics {
                contentDescription = spoken
                stateDescription = title
                role = Role.DropdownList
            },
            seal = seal,
        )
        ChoiceMenu(open, { open = false }, choices)
    }
}

/**
 * 看哪台设备（iPhone 的 CostScopePicker）：折合金额页的标题下面、账号页「折合金额」的标题右边各一个，两页共用一个设置
 * （AppState.costScope）。菜单里是所有设备，分隔线下面是各台设备。按钮上只写名字（菜单里的说明长，手机上放不下）。
 * shown：这一页实际看的（costScopeShown）
 */
@Composable
fun CostScopePicker(options: List<CostScopeOption>, shown: CostScope, onPick: (CostScope) -> Unit, modifier: Modifier = Modifier) {
    val current = shown.key?.let { k -> options.firstOrNull { it.key == k }?.short } ?: "所有设备"
    val choices = listOf(MenuChoice("所有设备", shown.key == null) { onPick(CostScope.All) }) +
        options.mapIndexed { i, o -> MenuChoice(o.label, shown.key == o.key, divider = i == 0) { onPick(CostScope.Device(o.key)) } }
    FilterMenu(current, shown.key != null, "选择设备", choices, modifier, hint = "所有设备：整个账号在各设备上的合计；选一台设备：只统计那台设备上的用量")
}

/** 按周还是按天看（账号页「折合金额」、折合金额页共用一个设置：AppState.costDays） */
@Composable
fun CostGranularityPicker(days: Boolean, onChange: (Boolean) -> Unit) = SegmentedChoice(listOf(false to "周", true to "日"), days, "按周还是按天", onChange = onChange)

/** 一排分段按钮（「周」「日」，会话用量的「按时间」「按金额」，「用量」「评审导图」）：options 是值和按钮上的字，spoken 是读屏说的这一排管什么。
 *  各段一样宽、放得下最长的字：M3 照各段最窄能有多宽来分（中文最窄只有一个字，四个字的「评审导图」被裁掉），照字的固有宽度又多算了
 *  给勾选图标留的 26dp（两排按钮在一行里放不下）；所以量出最长的字，加上按钮两边各 12dp 和 2dp 的余量。
 *  这一排只有 32dp 高、字不折行：系统的字号最多跟到 1.2 倍，360dp 宽的手机上三段的（「Claude 墓碑」那一排）也放得下（iPhone 的分段按钮不跟字号）。
 *  modifier 带 fillMaxWidth 的铺满一整行、各段平分（「共享会话」最上面那一排） */
@Composable
fun <T> SegmentedChoice(options: List<Pair<T, String>>, selected: T, spoken: String, modifier: Modifier = Modifier, onChange: (T) -> Unit) {
    val now = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(now.density, minOf(now.fontScale, 1.2f))) {
        val measurer = rememberTextMeasurer()
        val widest = with(LocalDensity.current) { options.maxOf { measurer.measure(it.second, Type.footnote, maxLines = 1, softWrap = false).size.width }.toDp() }
        SingleChoiceSegmentedButtonRow(modifier.height(32.dp).semantics { contentDescription = spoken }) {
            options.forEachIndexed { i, (v, t) ->
                SegmentedButton(
                    selected = selected == v,
                    onClick = { onChange(v) },
                    shape = SegmentedButtonDefaults.itemShape(i, options.size),
                    modifier = Modifier.widthIn(min = widest + 26.dp),
                    icon = {},
                ) { Text(t, Modifier.wrapContentHeight(unbounded = true), style = segmentText, maxLines = 1, softWrap = false) }
            }
        }
    }
}

/** 铺满一行、各段平分的分段按钮（总览上选工具、设置里的外观）用的字：照系统的字号，最长的那个在一段里放不下时几段一起收到放得下
 *  （一段两边各留 12dp），不丢掉「ChatGPT」的最后一个字母，也不折成两行、比旁边的高出一截 */
@Composable
fun SegmentsFit(labels: List<String>, style: TextStyle, row: @Composable (TextStyle) -> Unit) {
    BoxWithConstraints {
        val measurer = rememberTextMeasurer()
        val density = LocalDensity.current
        val room = maxWidth / labels.size - 25.dp
        val widest = with(density) { labels.maxOf { measurer.measure(it, style, maxLines = 1, softWrap = false).size.width }.toDp() }
        row(if (widest <= room) style else style.copy(fontSize = with(density) { (style.fontSize.toDp() * (room / widest)).toSp() }))
    }
}

/** 分段按钮上的字：一排里有中文也有纯英文的（「风险检测」「SafeGuard」）时两种高低要齐。英文字体上下的留白比中文的小，照各自的高度居中，英文的
 *  高出 2dp；行高定成一样、多出来的照字体上下的比例分，差不到半个 dp。按钮里留给字的只有 16dp 高，比这一行矮：用的地方不限高、照中间放
 *  （wrapContentHeight），不然中文的下沿被切掉，字号大了切得更多 */
private val segmentText =
    Type.footnote.copy(lineHeight = 20.sp, lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Proportional, LineHeightStyle.Trim.None))
