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
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.CostDevice
import com.cca.remote.kit.CostHitBase
import com.cca.remote.kit.CostModel
import com.cca.remote.kit.CostModelRange
import com.cca.remote.kit.CostPeriod
import com.cca.remote.kit.CostTokens
import com.cca.remote.kit.UsageWeek
import com.cca.remote.kit.roundAway
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostScopeOption
import java.time.Instant
import java.time.ZoneId

/** 柱子下面写不写日期时用得到的：第几项（从 0 数）、一共几项、这一项占多宽、整周（整天）的一项占多宽（dp） */
data class SlotPlace(val index: Int, val count: Int, val width: Double, val fullWidth: Double)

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
                if (dr > 0) {
                    val text = label(s.item, SlotPlace(s.index, items.size, s.width, full)) ?: continue
                    val t = measurer.measure(text, if (chosen) strong else dim)
                    drawText(t, topLeft = Offset(mid - t.size.width / 2f, size.height - dr / 2 - t.size.height / 2f))
                }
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

    /** 按周看时一项宽于这个才每一项都写日期（和 Mac App 的 weekLabelMinWidth 一样）；手机窄，不到它时隔一项写（Mac 那么窄时不写） */
    const val weekLabelMinWidth = 30.0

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

    /**
     * 按周的日期：一周宽到 weekLabelMinWidth（30 dp）时每一项都写（和 Mac App 一样）；手机上一周多半更窄，这时隔一根写一个，
     * 从这一周往前数；中间重新计时、窄得放不下字的那一项不写
     */
    fun weekLabel(text: String, p: SlotPlace): String? {
        val every = if (p.fullWidth < weekLabelMinWidth) 2 else 1
        return if ((p.count - 1 - p.index) % every == 0 && p.width >= 16) text else null
    }

    /** 按天看时隔几天写一个日期：一天的宽度乘它至少要放得下一个日期（1、2、7、14 天里最小的那个） */
    fun dayLabelStride(slotWidth: Double): Int {
        for (k in listOf(1, 2, 7, 14)) if (slotWidth * k >= dayLabelMinWidth) return k
        return 14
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
     * 按模型的：同一个模型名的金额、请求数、token 相加，缓存命中率和上面一样先加 token（没有 token 时只有一个账号用过这个模型才照它的）；
     * 暂按别的模型的价格估算的照头一个说的。没有按模型记下的那一部分（name 是 null）也加在一起、在最后；别的按近 12 周的金额、请求数从多到少
     */
    fun combinedModels(costs: List<AccountCost>): List<CostModel> {
        val order = ArrayList<String>()
        val first = HashMap<String, CostModel>()
        val weeks = HashMap<String, MutableList<CostModelRange>>()
        val days = HashMap<String, MutableList<CostModelRange>>()
        val priced = HashMap<String, String>()
        for (c in costs) {
            for (m in c.models ?: emptyList()) {
                val k = m.name?.let { "m:$it" } ?: "-"
                if (k !in first) {
                    order.add(k)
                    first[k] = m
                }
                if (k !in priced) m.pricedAs?.let { priced[k] = it }
                weeks.getOrPut(k) { ArrayList() }.add(m.weeks)
                days.getOrPut(k) { ArrayList() }.add(m.days)
            }
        }
        val rows = order.map { k -> CostModel(first[k]?.name, priced[k], sum(weeks[k] ?: emptyList()), sum(days[k] ?: emptyList())) }
        val named = rows.withIndex().filter { it.value.name != null }.sortedWith { a, b ->
            val x = a.value.weeks
            val y = b.value.weeks
            when {
                x.cents != y.cents -> y.cents.compareTo(x.cents)
                x.requests != y.requests -> y.requests.compareTo(x.requests)
                else -> a.index.compareTo(b.index)
            }
        }
        return named.map { it.value } + rows.filter { it.name == null }
    }

    /**
     * 同一个模型在几个账号里的那几段加在一起。token：用过的那几份都给了才加（有一份没给：电脑上的 cca 太旧、电脑上的账号太多没放，
     * 加出来的会偏小），不然是 null（不写）；只有 token、没有金额和请求的那几份（没有标价的模型补上的）也加上，和读缓存的、输入的一样
     */
    private fun sum(parts: List<CostModelRange>): CostModelRange {
        val used = parts.filter { !it.isEmpty }
        val base = if (used.all { it.hitBase != null }) parts.mapNotNull { it.hitBase }.fold(CostHitBase(0, 0)) { a, b -> a + b } else null
        val hit = base?.ratio ?: (if (used.size == 1) used[0].cacheHit else null)
        val tokens = if (used.all { it.tokens != null }) parts.mapNotNull { it.tokens }.fold(CostTokens(0, 0, 0, 0)) { a, b -> a + b } else null
        return CostModelRange(parts.sumOf { it.cents }, parts.sumOf { it.requests }, parts.sumOf { it.unpricedRequests }, hit, base, tokens)
    }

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
    Canvas(modifier.fillMaxWidth().height(16.dp).clearAndSetSemantics {}) {
        val ticks = CostChart.statsTicks(domain, now, (size.width / density).toDouble(), days)
        for ((i, tick) in ticks.withIndex()) {
            if (i == 0 && !today) continue
            val text = if (i == 0) "今天" else scaleDay(ticks[0].first - tick.first, now)
            val t = measurer.measure(text, style)
            drawText(t, topLeft = Offset((tick.second * density).toFloat() - t.size.width / 2f, size.height / 2 - t.size.height / 2f))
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
    val topInset = if (compact) 0.dp else 6.dp
    val dateRow = if (compact) 0.dp else 18.dp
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
                        val stride = CostChart.dayLabelStride(place.fullWidth)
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
        Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
            val style = Type.subheadline.copy(fontFeatureSettings = Type.digits)
            for (r in rows) {
                Column(
                    Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = r.name + "，" + r.spoken },
                    verticalArrangement = Arrangement.spacedBy(1.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            r.name, style = style, color = if (r.dim) p.secondary else p.primary, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                            modifier = Modifier.weight(1f),
                        )
                        CostShareBar(if (sum > 0) r.cents.toDouble() / sum else 0.0, Modifier.width(56.dp))
                        Text(
                            r.money, style = style, color = if (r.dimMoney) p.secondary else p.primary, maxLines = 1,
                            textAlign = TextAlign.End, modifier = Modifier.widthIn(min = 72.dp),
                        )
                    }
                    r.sub?.let { Text(it, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary, maxLines = 1) }
                    r.tokens?.let { Text(it, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary) }
                }
            }
        }
        Texts.costEstimated(shown, days, review)?.let { Text(it, style = Type.caption, color = p.secondary) }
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
fun FilterMenu(title: String, on: Boolean, spoken: String, choices: List<MenuChoice>, modifier: Modifier = Modifier, glyph: Glyph? = null, hint: String? = null) {
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        FilterChipLabel(
            title, glyph, on,
            Modifier.clickable(onClickLabel = hint ?: "选择") { open = true }.semantics {
                contentDescription = spoken
                stateDescription = title
                role = Role.DropdownList
            },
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
fun CostGranularityPicker(days: Boolean, onChange: (Boolean) -> Unit) {
    SingleChoiceSegmentedButtonRow(Modifier.height(32.dp).semantics { contentDescription = "按周还是按天" }) {
        listOf(false to "周", true to "日").forEachIndexed { i, (v, t) ->
            SegmentedButton(
                selected = days == v,
                onClick = { onChange(v) },
                shape = SegmentedButtonDefaults.itemShape(i, 2),
                icon = {},
            ) { Text(t, style = Type.footnote) }
        }
    }
}
