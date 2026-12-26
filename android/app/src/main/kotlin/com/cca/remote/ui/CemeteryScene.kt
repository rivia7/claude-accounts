// 「Claude 墓碑」最上面那张夜景（和按套餐、按来源对比的那几张小的）里有什么、各摆在哪儿：照 ios/App/Views/CemeteryScene.swift 写（那一份 Mac App
// 和 iPhone App 共用），改了一起改。画法在 CemeteryArt.kt
package com.cca.remote.ui

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** 夜景要的数据（HostCemetery 换成这一份）。数字都是电脑上的 cca 算好的，这里只管摆；given 是给的存活率曲线，用的是理过的 drops */
data class CemeteryScene(val stones: List<Stone>, val lanterns: List<Lantern>, private val given: List<Drop>, val rates: List<Double?>) {
    /** 一块墓碑：一个已封号的账号 */
    data class Stone(
        val id: String,
        val name: String,
        /** 被封前用了多久；没有使用记录是 null（立在右边单独的一小块地上） */
        val secs: Double?,
        /** 封号前花了多少：花得越多，碑越大。多大的单位都行，只拿来互相比 */
        val spent: Double,
        /** 刻在碑上的，像「24 天」 */
        val span: String,
        /** 套餐的档位（cca 的 plan_tier）：碑上刻它的记号；不知道是空的 */
        val tier: String = "",
    )

    /** 一盏灯：一个没被封的账号；gone：已移出或删除的，灯灭了 */
    data class Lantern(val id: String, val name: String, val secs: Double, val gone: Boolean)

    /** 存活率掉的一级：用到这么久时剩下百分之几 */
    data class Drop(val secs: Double, val pct: Double)

    /** 照先后一级一级往下掉的；旧版 cca 只给四处的存活率：每一处掉一级 */
    val drops: List<Drop> = run {
        val steps = given.ifEmpty { marks.zip(rates).mapNotNull { (at, pct) -> pct?.let { Drop(at, it) } } }
        var left = 100.0
        steps.sortedBy { it.secs }.filter { d -> (d.secs >= 0 && d.pct >= 0 && d.pct < left).also { if (it) left = d.pct } }
    }

    /** 用到这么久时的存活率 */
    fun pct(at: Double): Double = drops.lastOrNull { it.secs <= at }?.pct ?: 100.0

    /** 存活率说得准到哪儿：最后一个有使用记录的账号用了多久；都被封了（掉到 0）就一直是 0 */
    val known: Double
        get() {
            if ((drops.lastOrNull()?.pct ?: 100.0) <= 0) return Double.POSITIVE_INFINITY
            val seen = stones.mapNotNull { it.secs } + lanterns.map { it.secs } + drops.map { it.secs } +
                marks.zip(rates).mapNotNull { (at, pct) -> at.takeIf { pct != null } }
            return seen.maxOrNull() ?: 0.0
        }

    val unknown: List<Stone> get() = stones.filter { it.secs == null }

    /** 用得最久的那个用了多久；没有使用记录的不算 */
    val longest: Double get() = (stones.mapNotNull { it.secs } + lanterns.map { it.secs }).maxOrNull() ?: 0.0

    /** 花得最多的那个花了多少 */
    val most: Double get() = stones.maxOfOrNull { it.spent } ?: 0.0

    companion object {
        const val day = 86_400.0

        /** 横轴上标出来的四处：48 小时、7 天、14 天、30 天（和「存活率」的四个数一样） */
        val marks = listOf(2 * day, 7 * day, 14 * day, 30 * day)

        /** 用了这么久，在横轴的第 i 段（0…4：48 小时内、2–7 天、7–14 天、14–30 天、30 天以上）里走了几成：列表里一行一条的「用了多久」照它填 */
        fun part(secs: Double, i: Int, longest: Double): Double {
            val edges = listOf(0.0) + marks + max(longest, marks[3] * 2)
            return ((secs - edges[i]) / (edges[i + 1] - edges[i])).coerceIn(0.0, 1.0)
        }
    }
}

/** 夜景的排法：一块 size 大的画布里（单位是 dp，y 向下），坡、碑、灯各在哪儿。纯计算，不碰界面 */
class CemeteryLayout(
    val scene: CemeteryScene,
    val size: Size,
    /** 对比用的小图：没有字、蜡烛，「没有使用记录」的不画（旁边写着几个） */
    val mini: Boolean = false,
    /** 几张小图放在一起比，横轴、碑的大小照同一个标准，不给就照这一张自己的 */
    longest: Double? = null,
    most: Double? = null,
    /** 灯绕开的地方（月亮） */
    avoid: Rect = Rect.Zero,
) {
    /**
     * rect：碑面（不含右边那道厚度），底边埋在土里；row：第几排（0 站在坡沿上，1、2 往下）；front：画在坡的前面（往下的几排，和站在窄台阶上、左边会被上一级挡住的）；
     * carved：刻字（写字的那一条会被后画的碑、坡沿上的记号盖住的不刻，只刻两道线）
     */
    data class StoneSpot(val stone: CemeteryScene.Stone, val rect: Rect, val row: Int, val front: Boolean, val carved: Boolean = true) {
        /** 挡得住后面的那一块：连右边那道厚度，最上面圆的那一截不算 */
        val body: Rect get() = Rect(rect.left, rect.top + rect.width * 0.2f, rect.left + rect.width * 1.11f, rect.bottom)
    }

    /** foot：正下方的坡面 */
    data class LanternSpot(val lantern: CemeteryScene.Lantern, val center: Offset, val size: Size, val foot: Float) {
        val rect: Rect get() = Rect(Offset(center.x - size.width / 2, center.y - size.height / 2), size)
    }

    /** 窄的（手机）：碑、灯都小一号 */
    val compact: Boolean = mini || size.width < narrow

    /** 花得最多的是多少：碑照它定大小 */
    val most: Double = most ?: scene.most

    /** 0 秒在哪儿；前四段一样宽（48 小时内、2–7 天、7–14 天、14–30 天），第五段是 30 天以上 */
    val lead: Float = if (mini) 9f else if (compact) 14f else 24f
    val zone: Float
    val tail: Float

    /** 右边留给「没有使用记录」的那一块；没有就是 null */
    val aside: ClosedFloatingPointRange<Float>?

    /** 100%、0% 各在哪一行 */
    val top: Float = if (mini) size.height * 0.42f else if (compact) 84f else 104f
    val base: Float

    /** 第五段到多久为止 */
    val end: Double

    /** 坡沿上一级一级掉下去的地方，左右各用这么宽缓一下（直上直下的不像坡） */
    val ease: Float = if (mini) 4f else 8f
    val stones: List<StoneSpot>
    val lanterns: List<LanternSpot>

    init {
        val trail = if (mini) 7f else if (compact) 14f else 26f
        val lost = if (mini) 0 else scene.unknown.size
        val gap = if (compact) 16f else 40f
        val asideWidth = if (lost == 0) 0f else if (compact) 48f else 60f + 22f * min(lost, 4)
        val seen = longest ?: scene.longest
        val over = seen > CemeteryScene.marks[3]
        end = max(seen, CemeteryScene.marks[3] * 2)
        val room = size.width - lead - trail - (if (lost == 0) 0f else asideWidth + gap)
        zone = room / (if (over) 5f else 4.45f)
        tail = room - 4 * zone
        aside = if (lost == 0) null else (size.width - trail - asideWidth)..(size.width - trail)
        val plot = pack()
        // 碑分了几排的，0% 那条线抬高一些，最下面一排才不伸出去；小图不抬：几张放在一起比，要同一把尺子
        base = size.height - (if (mini) 6f else if (compact) 18f + (plot.rows - 1) * 9f else 24f + (plot.rows - 1) * 12f)
        stones = placeStones(plot)
        lanterns = placeLanterns(avoid)
    }

    // ---- 横轴、竖轴

    /** 用了这么久在哪儿 */
    fun x(secs: Double): Float {
        for (i in 0 until 4) {
            if (secs < edges[i + 1]) return lead + zone * (i + ((max(secs, 0.0) - edges[i]) / (edges[i + 1] - edges[i])).toFloat())
        }
        return axisEnd - tail * (1 - min((secs - edges[4]) / (end - edges[4]), 1.0)).toFloat()
    }

    /** 反过来：这个位置是用了多久；坡以外的是 null */
    fun secs(x: Float): Double? {
        val u = (x - lead) / zone
        if (u < 0 || x > axisEnd) return null
        if (u < 4) {
            val i = u.toInt()
            return edges[i] + (u - i) * (edges[i + 1] - edges[i])
        }
        return edges[4] + ((x - lead - zone * 4) / tail) * (end - edges[4])
    }

    fun y(pct: Double): Float = base - (base - top) * (pct.coerceIn(0.0, 100.0) / 100).toFloat()

    /**
     * 坡沿在这个位置多高：一级一级掉，掉的地方缓一下；右边有「没有使用记录」那一块地的，坡到头以后落进一道浅沟，再拱起一个小土坡
     */
    fun ground(x: Float): Float {
        var pct = 100.0
        var before = 100.0
        for (d in scene.drops) {
            pct -= (before - d.pct) * smooth((x - x(d.secs)) / (2 * ease) + 0.5f)
            before = d.pct
        }
        val side = aside ?: return y(pct)
        val last = y(scene.drops.lastOrNull()?.pct ?: 100.0)
        val valley = min(base, last + (if (compact) 26 else 44))
        if (x <= groundEnd) return y(pct) + (valley - last) * smooth((x - axisEnd) / (groundEnd - axisEnd))
        val mid = (side.start + side.endInclusive) / 2
        val u = if (x < mid) (mid - x) / (mid - groundEnd) else (x - mid) / ((size.width - mid) * 1.5f)
        return valley - (if (compact) 16 else 26) * smooth(1 - u)
    }

    /** 横轴到哪儿为止 */
    val axisEnd: Float get() = lead + zone * 4 + tail

    /** 坡沿亮到哪儿为止：再往右没有账号用过那么久 */
    val knownX: Float get() = if (scene.known == Double.POSITIVE_INFINITY) axisEnd else min(x(scene.known), axisEnd)

    /** 坡到哪儿为止（沟底）；再往右是「没有使用记录」的那一小块地 */
    val groundEnd: Float get() = aside?.let { it.start - (if (compact) 6 else 12) } ?: size.width

    // ---- 摆

    /** 碑多大：花得最多的那块是 1，别的照花了多少的平方根缩（最小 0.72）；都没花过的一样大 */
    private fun scale(s: CemeteryScene.Stone): Float = if (most > 0) 0.72f + 0.28f * sqrt((max(s.spent, 0.0) / most).coerceAtMost(1.0)).toFloat() else 0.84f

    /** 花得最多的那块碑多大、两块之间隔多少 */
    private val full: Size
        get() {
            val small = size.width < 180
            return if (mini) Size(if (small) 11f else 16f, if (small) 15f else 21f) else if (compact) Size(27f, 37f) else Size(46f, 60f)
        }
    private val gap: Float get() = if (mini) 2f else if (compact) 3f else 6f

    private class Plot(val known: List<Pair<CemeteryScene.Stone, Double>>, val k: Float, val rows: Int)

    /**
     * 有使用记录的碑：照用了多久的先后，缩到几成，分几排。每一段要多宽、有多宽，看最挤的那一段：一排摆不下就先缩，缩到六成还不够就分几排（往坡下摆，像真的墓地）
     */
    private fun pack(): Plot {
        val known = scene.stones.mapNotNull { s -> s.secs?.let { s to it } }.sortedWith(compareBy({ it.second }, { it.first.id }))
        val need = FloatArray(5)
        for ((s, secs) in known) {
            val i = CemeteryScene.marks.indexOfFirst { secs < it }.let { if (it < 0) 4 else it }
            need[i] += (full.width * scale(s) + gap) / (if (i == 4) tail else zone)
        }
        val tight = max(need.max(), 0.01f)
        val shrink = min(1f, max(1 / tight, 0.62f))
        val rows = ceil(tight * shrink - 0.02f).toInt().coerceIn(1, 3)
        return Plot(known, min(shrink, rows / tight), rows)
    }

    private fun placeStones(plot: Plot): List<StoneSpot> {
        val (known, k, rows) = Triple(plot.known, plot.k, plot.rows)
        val out = ArrayList<StoneSpot>()
        for (row in 0 until rows) {
            val mine = known.filterIndexed { i, _ -> i % rows == row }
            if (mine.isEmpty()) continue
            val widths = mine.map { (s, _) -> full.width * scale(s) * k }
            // 站在掉下去的那一级的边上：碑的右边（连那道厚度）挨着它
            val want = mine.mapIndexed { i, (_, secs) -> x(secs) - widths[i] * 0.61f - ease * 0.6f }
            val at = spread(want, widths, gap * k, if (mini) 3f else 6f, axisEnd + 4)
            mine.forEachIndexed { i, (s, _) ->
                val w = widths[i]
                val h = w * full.height / full.width
                val foot = min(ground(at[i]) + (if (mini) 2.5f else 5f) + row * (if (mini) 7f else if (compact) 15f else 24f), size.height - 1)
                val rect = Rect(Offset(at[i] - w / 2, foot - h), Size(w, h))
                out += StoneSpot(s, rect, row, row > 0 || ground(rect.left + w * 0.1f) < foot - h * 0.3f)
            }
        }
        // 没有使用记录的：右边另一小块地上，最多摆六块
        aside?.let { side ->
            val lost = scene.unknown.take(6)
            val back = if (lost.size > 3) (lost.size + 1) / 2 else lost.size
            val z = Size(full.width * (if (compact) 0.52f else 0.6f), full.height * (if (compact) 0.52f else 0.6f))
            listOf(lost.take(back), lost.drop(back)).forEachIndexed { row, part ->
                if (part.isEmpty()) return@forEachIndexed
                val step = min(z.width + gap, (side.endInclusive - side.start - 8) / part.size)
                val mid = (side.start + side.endInclusive) / 2 + (if (row == 1 && part.size == back) step / 4 else 0f)
                part.forEachIndexed { i, s ->
                    val cx = mid + (i - (part.size - 1) / 2f) * step
                    val foot = ground(cx) + 4 + row * (if (compact) 11f else 17f)
                    out += StoneSpot(s, Rect(Offset(cx - z.width / 2, foot - z.height), z), row, row > 0)
                }
            }
        }
        val placed = out.sortedWith(compareBy({ it.row }, { it.rect.center.x }))
        if (mini) return placed
        // 画的先后：坡后面的、坡前面的，各照上面排好的
        val dots = CemeteryScene.marks.zip(scene.rates).filter { it.second != null }.map { (at, _) -> Offset(x(at), ground(x(at))) }
        val dot = if (compact) 5f else 6f
        return placed.mapIndexed { i, s ->
            val r = s.rect
            val band = Rect(r.left + r.width * 0.12f, r.top + r.height * 0.34f, r.right - r.width * 0.12f, r.top + r.height * 0.7f)
            val hidden = placed.withIndex().any { (j, b) -> (if (b.front == s.front) j > i else b.front) && b.body.overlaps(band) }
            s.copy(carved = !hidden && dots.none { band.inflate(dot).contains(it) })
        }
    }

    private fun placeLanterns(avoid: Rect): List<LanternSpot> {
        val list = scene.lanterns.sortedWith(compareBy({ it.secs }, { it.id }))
        if (list.isEmpty()) return emptyList()
        val small = size.width < 180
        val full = if (mini) Size(if (small) 6.5f else 9f, if (small) 8.5f else 11.5f) else if (compact) Size(15f, 19f) else Size(22f, 28f)
        val k = min(1f, max(0.55f, (if (compact) 12f else 20f) / list.size))
        val sizes = list.map { l -> (k * (if (l.gone) 0.76f else 1f)).let { Size(full.width * it, full.height * it) } }
        val room = axisEnd + 8 - sizes.sumOf { it.width.toDouble() }.toFloat()
        val gap = min(if (mini) 2f else if (compact) 5f else 9f, max(room / list.size, -full.width * k * 0.5f))
        val at = spread(list.map { x(it.secs) }, sizes.map { it.width }, gap, if (mini) 3f else 8f, axisEnd + (if (mini) 3f else 8f))
        // 高低错开；灭了的飘得更高、更远
        val highs = listOf(0.72f, 0.24f, 0.5f, 0.9f, 0.38f)
        return list.mapIndexed { i, l ->
            val foot = ground(at[i])
            val half = sizes[i].width / 2 + 2
            val hi = sizes[i].height / 2 + (if (mini) 4 else 10)
            // 正下方有碑的飘在碑顶上面，不挡着它
            val roof = stones.filter { it.rect.left < at[i] + half && it.rect.right > at[i] - half }.minOfOrNull { it.rect.top } ?: foot
            val lo = max(hi, min(foot - (if (mini) 22 else if (compact) 52 else 84), roof - sizes[i].height / 2 - 3))
            val high = highs[i % highs.size] * (if (l.gone) 0.5f else 1f)
            val spot = LanternSpot(l, Offset(at[i], hi + (lo - hi) * high), sizes[i], foot)
            if (avoid.isEmpty || !spot.rect.inflate(4f).overlaps(avoid)) spot else spot.copy(center = Offset(at[i], avoid.bottom + sizes[i].height / 2 + 6))
        }
    }

    // ---- 指着的是哪一样

    sealed interface Focus {
        data class Stone(val id: String) : Focus

        data class Lantern(val id: String) : Focus

        /** 坡上的一处：用了多久 */
        data class Ground(val secs: Double) : Focus
    }

    /** 手指点的位置上是什么：碑和灯在前，留出 slack 那么宽好点一些；别的地方读坡上那一处的存活率 */
    fun focus(at: Offset, slack: Float): Focus? {
        var near: Pair<Float, Focus>? = null
        fun look(r: Rect, what: Focus) {
            if (!r.inflate(slack).contains(at)) return
            val off = hypot(at.x - r.center.x, at.y - r.center.y)
            if (near?.let { off < it.first } != false) near = off to what
        }
        for (s in stones) look(s.rect, Focus.Stone(s.stone.id))
        for (l in lanterns) look(l.rect, Focus.Lantern(l.lantern.id))
        near?.let { return it.second }
        return secs(at.x)?.takeIf { it <= scene.known }?.let { Focus.Ground(it) }
    }

    companion object {
        const val narrow = 600f
        private val edges = listOf(0.0) + CemeteryScene.marks

        private fun smooth(u: Float): Float {
            val k = u.coerceIn(0f, 1f)
            return k * k * (3 - 2 * k)
        }

        /**
         * 一排东西照想要的位置（中心）摆开，两两之间至少隔 gap：挤在一起的并成一块，整块落在它们想要的位置的正中间；不出 lo…hi
         */
        fun spread(want: List<Float>, widths: List<Float>, gap: Float, lo: Float, hi: Float): List<Float> {
            class Block(val from: Int, var sum: Float, var count: Int)
            if (want.isEmpty()) return emptyList()
            // 每一样相对它那一块左边的偏移：先当作都挤在一起，减掉各自的偏移就变成求不下降的一串数
            val offset = FloatArray(want.size)
            for (i in 1 until want.size) offset[i] = offset[i - 1] + (widths[i - 1] + widths[i]) / 2 + gap
            val blocks = ArrayList<Block>()
            for (i in want.indices) {
                blocks += Block(i, want[i] - offset[i], 1)
                while (blocks.size > 1 && blocks[blocks.size - 2].let { it.sum / it.count } > blocks.last().let { it.sum / it.count }) {
                    val b = blocks.removeAt(blocks.size - 1)
                    blocks.last().sum += b.sum
                    blocks.last().count += b.count
                }
            }
            val low = lo + widths.first() / 2
            val high = hi - widths.last() / 2 - offset.last()
            val out = FloatArray(want.size)
            blocks.forEachIndexed { k, b ->
                val at = max(min(b.sum / b.count, high), low)
                for (i in b.from until (blocks.getOrNull(k + 1)?.from ?: want.size)) out[i] = at + offset[i]
            }
            return out.toList()
        }

        /** 坡在这附近陡不陡（蜡烛不放在陡的那一边） */
        internal fun steep(l: CemeteryLayout, x: Float): Boolean = abs(l.ground(x + 4) - l.ground(x - 4)) > 7
    }
}
