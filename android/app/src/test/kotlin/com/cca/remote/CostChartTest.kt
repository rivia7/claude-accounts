package com.cca.remote

import com.cca.remote.kit.CostPeriod
import com.cca.remote.ui.CostChart
import com.cca.remote.ui.SlotPlace
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 折合金额、用量统计的图（Charts.kt 的 CostChart）：和 Mac App 的 CostChart 同一套规矩（macos/Tests/ContractTests/CostTests.swift 的同几项） */
class CostChartTest {
    private val day = 86400.0
    private val week = 7 * day
    private val now = 1_764_000_000.0

    private fun period(start: Double, end: Double, usd: Double = 0.0, current: Boolean = false) =
        CostPeriod(start, end, Math.round(usd * 100), current, false)

    @Test
    fun verticalScale() {
        // 最高的那根到九成以内，取整齐的数
        assertEquals(listOf(600.0, 1500.0, 150.0, 10.0, 100.0, 2.5), listOf(518.48, 1190.81, 91.0, 9.0, 90.0, 2.2).map { CostChart.niceTop(it) })
        // 最少到 $1，都是 0 也是 $1
        for (v in listOf(0.0, 0.004, 0.5, Double.NaN, -3.0)) assertEquals(1.0, CostChart.niceTop(v), 0.0)
        // 最高的那根不超过九成，也不留太多空
        for (v in listOf(0.9, 1.7, 13.0, 47.5, 99.0, 101.0, 333.0, 4321.0, 99_999.0)) {
            val top = CostChart.niceTop(v)
            assertTrue("$v → $top", v <= top * CostChart.headroom + 1e-9 && top < v / CostChart.headroom * 2.01 + 1)
        }
        assertEquals(listOf(0.0, 300.0, 600.0), CostChart.ticks(600.0))
        assertEquals(listOf(0.0, 1.25, 2.5), CostChart.ticks(2.5))
        // 几行共用一个纵轴：取所有行里最高的
        assertEquals(7.0, CostChart.maxUSD(listOf(listOf(period(0.0, 1.0, 3.0)), listOf(period(1.0, 2.0, 7.0)), emptyList())), 0.0)
        assertEquals(0.0, CostChart.maxUSD(emptyList()), 0.0)
    }

    @Test
    fun timeAxis() {
        val weeks = listOf(period(now - 20 * day, now - 13 * day, 5.0), period(now - 13 * day, now - 6 * day, 6.0), period(now - 6 * day, now + day, 2.0, true))
        val w = CostChart.domain(listOf(weeks), false, now)
        // 按周：最右边是这一周结束的时间，往左 13 周
        assertEquals(now + day, w.endInclusive, 0.0)
        assertEquals(13 * week, w.endInclusive - w.start, 0.0)
        // 按天：最右边是今天结束，往左 30 天
        val d = CostChart.domain(listOf(listOf(period(now - 3600, now + 1800, current = true))), true, now)
        assertEquals(now + 1800, d.endInclusive, 0.0)
        assertEquals(30 * day, d.endInclusive - d.start, 0.0)
        // 都结束了时最右边是现在；几行取最晚的
        assertEquals(100.0, CostChart.domain(listOf(listOf(period(0.0, 10.0))), false, 100.0).endInclusive, 0.0)
        assertEquals(180.0, CostChart.domain(listOf(listOf(period(0.0, 150.0)), listOf(period(0.0, 180.0))), false, 100.0).endInclusive, 0.0)
        // 一项在横轴上的位置：按时间，超出的截掉；看不见、不到 1 宽的不画
        val dom = 0.0..100.0
        assertEquals(20.0 to 40.0, CostChart.slot(10.0, 20.0, dom, 200.0))
        assertEquals(0.0 to 10.0, CostChart.slot(-50.0, 5.0, dom, 200.0))
        assertNull(CostChart.slot(120.0, 130.0, dom, 200.0))
        assertNull(CostChart.slot(10.0, 10.2, dom, 200.0))
        assertNull(CostChart.slot(1.0, 2.0, 5.0..5.0, 200.0))
        // 按天：日期之间放得下「11/30」（1、2、7、14 天里最小的）
        assertEquals(listOf(1, 2, 7, 14, 14), listOf(40.0, 20.0, 10.0, 3.0, 1.0).map { CostChart.dayLabelStride(it) })
    }

    /** 柱子下面的日期：系统的字号调大以后隔得远一些，写出来的都在图里面、不碰到一起 */
    @Test
    fun datesUnderTheBars() {
        // 平常的字号：一周放得下一个日期（34 dp）时每根都写，手机上隔一根；更窄的隔到放得下为止
        assertEquals(listOf(1, 2, 2, 3, 4), listOf(34.0, 33.9, 17.0, 16.0, 9.0).map { CostChart.weekLabelStride(it) })
        // 字大了隔得跟着远：同一个宽，1.3 倍还是隔一根，2 倍隔三根
        assertEquals(listOf(2, 2, 4), listOf(1.0, 1.3, 2.0).map { CostChart.weekLabelStride(22.5, it) })
        // 按天看，2 倍时两个日期之间放得下（67 ≥ 65），可是「今天」往里挪以后和左边那个碰到一起：也隔两周
        assertEquals(listOf(7, 7, 14, 14), listOf(1.0, 1.8, 1.9, 2.1).map { CostChart.dayLabelStride(9.6, it) })
        // 从这一周往前数；比别的窄又放不下字的那一周不写，都很窄（字很大时的窄手机）时不管窄不窄
        fun named(widths: List<Double>, text: Double = 1.0) =
            widths.indices.filter { CostChart.weekLabel("11/30", SlotPlace(it, widths.size, widths[it], widths.max(), text)) != null }
        assertEquals(listOf(0, 2, 4), named(List(5) { 20.0 }))
        assertEquals(listOf(0, 4), named(listOf(20.0, 20.0, 9.0, 20.0, 20.0)))
        assertEquals(listOf(0, 4), named(List(5) { 15.0 }, 1.7))

        assertEquals(listOf(32.0, 25.0, 18.0, 22.0), listOf("11/30", "11/7", "1/4", "本周").map { CostChart.dateWidth(it) })
        // 平常：都在那一项的正中间，挨着两头的不挪
        assertEquals(listOf(10.0, 50.0, 90.0), CostChart.datePlaces(listOf("11/2" to 10.0, "11/16" to 50.0, "本周" to 90.0), 100.0))
        // 中间夹着很窄的一周，隔开的两个还是会碰到一起：右边的留着，左边的不写
        assertEquals(listOf(20.0, null, 85.0), CostChart.datePlaces(listOf("11/2" to 20.0, "11/16" to 60.0, "本周" to 85.0), 100.0))
        // 2 倍：两头的往里挪到放得下；挪过来的和左边那个碰到一起时，左边那个不写
        assertEquals(listOf(25.0, 178.0), CostChart.datePlaces(listOf("11/2" to 10.0, "本周" to 190.0), 200.0, 2.0))
        assertEquals(listOf(null, 178.0), CostChart.datePlaces(listOf("11/16" to 125.0, "本周" to 190.0), 200.0, 2.0))
        assertTrue(CostChart.datePlaces(emptyList(), 200.0, 2.0).isEmpty())

        // 手机上会有的各种宽、1～4 倍的字，按周（13 根）、按天（30 根）：最右边的写着，都在图里面，两个之间至少空一点，隔得一样远
        for (width in 150..600 step 7) for (text in listOf(1.0, 1.15, 1.3, 1.5, 1.8, 2.0, 2.6, 3.1, 3.7)) for (count in listOf(13, 30)) {
            val slot = width.toDouble() / count
            val named = (0 until count).filter { i ->
                if (count == 13) CostChart.weekLabel("12/28", SlotPlace(i, count, slot, slot, text)) != null
                else (count - 1 - i) % CostChart.dayLabelStride(slot, text) == 0
            }
            val dates = named.map { i -> (if (i < count - 1) "12/28" else if (count == 13) "本周" else "今天") to slot * (i + 0.5) }
            val shown = named.indices.zip(CostChart.datePlaces(dates, width.toDouble(), text)).mapNotNull { (k, x) -> x?.let { k to it } }
            val what = "$width $text $count"
            assertEquals(what, count - 1, named[shown.last().first])
            val spans = shown.map { (k, x) -> CostChart.dateWidth(dates[k].first) * text / 2 to x }
            if (text > 1) assertTrue(what, spans.all { (h, x) -> x - h >= -1e-9 && x + h <= width + 1e-9 })
            assertTrue(what, spans.zipWithNext { a, b -> b.second - b.first - (a.second + a.first) }.all { it >= 1.4 })
            assertTrue(what, shown.zipWithNext { a, b -> named[b.first] - named[a.first] }.distinct().size <= 1)
        }
    }

    @Test
    fun statsHeaderDates() {
        // 用量统计页表头的日期：这一周还有两天结束
        val dom13 = (now - 13 * week + 2 * day)..(now + 2 * day)
        fun weeksApart(t: List<Pair<Double, Double>>) = t.zipWithNext { a, b -> (a.first - b.first) / week }
        fun roomy(t: List<Pair<Double, Double>>) = t.zipWithNext { a, b -> a.second - b.second >= CostChart.dayLabelMinWidth }.all { it }
        val wide = CostChart.statsTicks(dom13, now, 600.0)
        assertEquals(now, wide.first().first, 0.0)
        assertEquals(List(6) { 2.0 }, weeksApart(wide))
        assertTrue(roomy(wide))
        // 窄的时候隔 2 周、3 周都得跳过一个，所以隔 4 周
        val narrow = CostChart.statsTicks(dom13, now, 185.0)
        assertEquals(now, narrow.first().first, 0.0)
        assertEquals(listOf(4.0, 4.0, 4.0), weeksApart(narrow))
        assertTrue(roomy(narrow))
        // 字不出这一栏（挨着两头的往里挪到 18）
        assertTrue((wide + narrow).all { it.second >= 18 })
        assertTrue(wide.all { it.second <= 582 } && narrow.all { it.second <= 167 })
        // 很窄：放不下第二个时只写今天；一个都放不下、没有时间范围时不写
        assertEquals(listOf(now), CostChart.statsTicks(dom13, now, 60.0).map { it.first })
        assertTrue(CostChart.statsTicks(dom13, now, 30.0).isEmpty())
        assertTrue(CostChart.statsTicks(5.0..5.0, 5.0, 600.0).isEmpty())
    }
}
