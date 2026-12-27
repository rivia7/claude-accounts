package com.cca.remote

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import com.cca.remote.ui.Beat
import com.cca.remote.ui.CemeteryLayout
import com.cca.remote.ui.CemeteryLayout.Focus
import com.cca.remote.ui.CemeteryPainter
import com.cca.remote.ui.CemeteryScene
import com.cca.remote.ui.NightDice
import com.cca.remote.ui.cemeteryColumns
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.math.min
import kotlin.random.Random

/** 「Claude 墓碑」那张夜景里什么摆在哪儿（CemeteryScene.kt）：和 iPhone、Mac App 共用的那一份是同一套规矩，照 Mac 的 CemeteryTests.swift 查 */
class CemeteryTest {
    private val day = CemeteryScene.day

    private fun stone(id: String, secs: Double?, spent: Double = 0.0) = CemeteryScene.Stone(id, "t", secs, spent, "1 天")

    private fun randomScene(d: Random): CemeteryScene {
        val stones = List(d.nextInt(40)) { d.nextDouble().let { u -> stone("t$it", u * u * 70 * day, d.nextDouble(0.0, 5000.0)) } }
        val lost = List(d.nextInt(9)) { stone("u$it", null) }
        val lanterns = List(d.nextInt(14)) { CemeteryScene.Lantern("a$it", "a", d.nextDouble(0.0, 90.0) * day, d.nextDouble() < 0.3) }
        // 存活率照先后往下掉
        var left = 100.0
        val drops = stones.mapNotNull { it.secs }.sorted().map { at ->
            left *= d.nextDouble(0.7, 0.98)
            CemeteryScene.Drop(at, left)
        }
        return CemeteryScene(stones + lost, lanterns, drops, CemeteryScene.marks.map { at -> drops.lastOrNull { it.secs <= at }?.pct ?: 100.0 })
    }

    /** 随便多少个账号、多宽：坡只往下，碑和灯不叠、不出边 */
    @Test
    fun anyNumberOfAccountsFits() {
        val d = Random(20_261_226)
        val bad = sortedSetOf<String>()
        // 平板、手机（最窄的），和对比用的小图
        val sizes = listOf(Triple(700f, 250f, false), Triple(1340f, 250f, false), Triple(361f, 200f, false), Triple(320f, 200f, false), Triple(210f, 96f, true), Triple(106f, 66f, true))
        for ((w, h, mini) in sizes) repeat(60) {
            val scene = randomScene(d)
            val moon = if (mini) Rect.Zero else Rect(Offset(w * 0.82f, -40f), Size(80f, 90f)) // 小图上没有月亮
            val l = CemeteryLayout(scene, Size(w, h), mini, avoid = moon)
            // 坡只往下走，不出上下两条线
            var y = 0f
            var x = 0f
            while (x <= l.axisEnd) {
                val g = l.ground(x)
                if (g < y - 0.01f) bad += "坡往上走"
                if (g < l.top - 0.01f || g > l.base + 0.01f) bad += "坡出了线"
                y = g
                x += 3
            }
            for (s in listOf(0.0, 0.4, 1.9, 2.0, 6.0, 13.0, 29.0, 30.0, 44.0, 59.0).map { it * day }.filter { it <= l.end }) {
                // 屏幕上的位置是单精度的：差不到一个像素的百分之一
                if (abs(l.x(l.secs(l.x(s)) ?: -day) - l.x(s)) > 0.01f) bad += "横轴换过去再换回来不一样"
            }
            CemeteryScene.marks.forEachIndexed { i, m -> if (abs(l.x(m) - l.lead - l.zone * (i + 1)) > 0.01f) bad += "四处的记号不是一样宽" }
            // 每一块都摆了，不出边，同一排不叠在一起，照用了多久的先后
            val (known, lost) = l.stones.partition { it.stone.secs != null }
            if (known.size != scene.stones.size - scene.unknown.size || lost.size != (if (mini) 0 else min(scene.unknown.size, 6))) bad += "少摆了碑"
            for ((a, b) in (0 until 3).flatMap { row -> known.filter { it.row == row }.zipWithNext() }) {
                if (b.rect.left < a.rect.right - 0.01f) bad += "碑叠在一起"
                if (b.stone.secs!! < a.stone.secs!!) bad += "碑的先后不对"
            }
            if (l.stones.any { it.rect.left < 0 || it.rect.right > w || it.rect.top < 0 || it.rect.bottom > h }) bad += "碑出了边"
            // 刻着字的，那一行字（头、中间、尾）不会被后画的碑盖住（先画坡后面的，再画坡前面的）
            l.stones.forEachIndexed { i, s ->
                if (mini || s.stone.secs == null || !s.carved) return@forEachIndexed
                val later = l.stones.filterIndexed { j, b -> if (b.front == s.front) j > i else b.front }.map { it.rect }
                for (u in listOf(0.16f, 0.5f, 0.84f)) {
                    val at = Offset(s.rect.left + s.rect.width * u, s.rect.top + s.rect.height * 0.45f)
                    if (later.any { Rect(it.left, it.top + it.width * 0.2f, it.left + it.width * 1.1f, it.bottom).contains(at) }) bad += "刻的字被挡住了 $w"
                }
            }
            if (l.lanterns.map { it.lantern.secs } != scene.lanterns.map { it.secs }.sorted()) bad += "少摆了灯"
            for (a in l.lanterns) {
                if (!moon.isEmpty && a.rect.overlaps(moon)) bad += "灯挡着月亮"
                if (a.rect.left < -4 || a.rect.right > w + 4 || a.rect.top < 0) bad += "灯出了边 $w ${a.rect}"
                if (a.center.y > a.foot) bad += "灯埋在土里 $w ${a.rect} ${a.foot}"
                // 挪到月亮下面去的那几盏顾不上
                val moved = abs(a.center.y - moon.bottom - a.size.height / 2 - 6) < 0.01f
                if (!moved && l.stones.any { it.rect.overlaps(a.rect) }) bad += "灯挡着碑 $w"
            }
        }
        assertEquals(emptyList<String>(), bad.toList())
    }

    /** 挤在一起的整块挪到它们想要的位置的正中间，不出两头 */
    @Test
    fun spreading() {
        fun spread(want: List<Float>) = CemeteryLayout.spread(want, want.map { 10f }, gap = 2f, lo = 0f, hi = 100f)
        assertEquals(listOf(5f, 17f, 50f), spread(listOf(10f, 12f, 50f)))
        assertEquals(listOf(83f, 95f), spread(listOf(98f, 99f)))
        assertEquals(emptyList<Float>(), spread(emptyList()))
    }

    @Test
    fun whatTheCurveSays() {
        // 旧版的电脑只有四处的存活率：每一处掉一级，说到哪儿为止
        val old = CemeteryScene(emptyList(), emptyList(), emptyList(), listOf(83.3, 83.3, null, null))
        assertEquals(listOf(CemeteryScene.Drop(2 * day, 83.3)), old.drops)
        assertEquals(listOf(100.0, 83.3), listOf(1, 3).map { old.pct(it * day) })
        assertEquals(7 * day, old.known, 0.0)
        // 都被封了：往后一直是 0
        val dead = CemeteryScene(listOf(stone("a", 3 * day, 1.0)), emptyList(), listOf(CemeteryScene.Drop(3 * day, 0.0)), listOf(100.0, 0.0, 0.0, 0.0))
        assertEquals(Double.POSITIVE_INFINITY, dead.known, 0.0)
        assertEquals(0.0, dead.pct(40 * day), 0.0)

        // 点着碑是碑，点着别处读坡上那一处，坡以外的没有
        val l = CemeteryLayout(dead, Size(700f, 250f))
        assertEquals(Focus.Stone("a"), l.focus(l.stones[0].rect.center, 4f))
        val at = l.focus(Offset(l.x(20 * day), 20f), 4f) as Focus.Ground
        assertEquals(20 * day, at.secs, 60.0)
        assertNull(l.focus(Offset(2f, 20f), 4f))

        // 列表里「用了多久」的那一条分五格：填到哪儿
        fun parts(days: Double) = List(5) { CemeteryScene.part(days * day, it, 40 * day) }
        assertEquals(listOf(1.0, 1.0, 0.5, 0.0, 0.0), parts(10.5))
        assertEquals(1.0, parts(60.0)[4], 0.0)
        assertEquals(0.5, parts(45.0)[4], 0.0)
    }

    /** 分组对比一行放几张：每行都排得满（三张在只放得下两张的地方一行一张） */
    @Test
    fun comparingInFullRows() {
        assertEquals(listOf(1, 1, 1, 3, 3), listOf(312f, 400f, 600f, 714f, 1200f).map { cemeteryColumns(it, 3) })
        assertEquals(listOf(1, 1, 2, 2), listOf(328f, 400f, 600f, 1200f).map { cemeteryColumns(it, 2) })
        assertEquals(listOf(1, 1, 2, 2, 4), listOf(328f, 400f, 600f, 800f, 960f).map { cemeteryColumns(it, 4) })
        assertEquals(1, cemeteryColumns(100f, 0))
    }

    /** 星星、草长在 iPhone 上同样的地方：骰子掷出来的数一样（Swift 那一份的头几个） */
    @Test
    fun sameDiceAsTheIPhone() {
        fun first(seed: ULong) = NightDice(seed).let { d -> List(4) { d.next() } }
        val want = mapOf(
            7uL to listOf(0.9619058f, 0.9250322f, 0.4974575f, 0.5638781f), 20uL to listOf(0.9911590f, 0.4040043f, 0.9248850f, 0.9877644f),
            12345uL to listOf(0.5502377f, 0.7709116f, 0.3037889f, 0.6698979f),
        )
        for ((seed, list) in want) first(seed).zip(list).forEach { (a, b) -> assertEquals(b, a, 1e-6f) }
    }

    /** 会动的几处踩着同一个点：一格里只有一个数，等完正好到下一格；慢的钟动的那一刻快的也在动 */
    @Test
    fun movingOnOneBeat() {
        for ((beat, perSecond) in listOf(Beat.Slow to 6, Beat.Usual to 12, Beat.Quick to 24)) {
            var at = 86_400_123_456_789L
            repeat(200) {
                val now = beat.at(at)
                assertTrue(at / 1e9 - now in 0.0..1.001 / perSecond)
                at = beat.next(at)
                assertEquals(now + 1.0 / perSecond, beat.at(at), 1e-6)
                assertEquals(now, beat.at(at - 1), 0.0)
                for (faster in Beat.entries.filter { it > beat }) assertEquals(beat.at(at), faster.at(at), 0.0)
            }
        }
    }

    /** 碑上刻得下的名字：最多 9 个半角字宽，中文算两个 */
    @Test
    fun carvedNames() {
        assertEquals(listOf("旧测试号", "personal-…", "w***", "示例 Team…"), listOf("旧测试号", "personal-7", "w***", "示例 Team-2").map { CemeteryPainter.short(it) })
    }
}
