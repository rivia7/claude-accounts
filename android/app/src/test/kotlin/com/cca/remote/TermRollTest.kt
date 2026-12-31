package com.cca.remote

import com.cca.remote.kit.DragStats
import com.cca.remote.kit.FramePacer
import com.cca.remote.kit.ScreenPanel
import com.cca.remote.kit.Span
import com.cca.remote.model.DragPace
import com.cca.remote.ui.ScreenText
import com.cca.remote.ui.ScrollTarget
import com.cca.remote.ui.ScrollVeil
import com.cca.remote.ui.TermRoll
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

/**
 * 手指拖着、会话里的程序自己翻页（TermRoll、ScrollVeil；iPhone 的 SizedTerminalView「拖动」，docs/dev/android.md「终端」）：假的程序、
 * 假的页面，一帧一帧地走（每秒 120 帧）
 */
class TermRollTest {
    /**
     * 假的会话（像 Claude Code 的全屏界面）：第 0 行是顶上那一问、最后一行是输入框（不挪），中间几行是 TOTAL 行里的一段，收到滚轮
     * lag 秒以后照着翻（往回看是正）、页面画好拷下来交给 TermRoll。也当页面：说给它的记下来，开始拖时马上重画一遍
     */
    private class Fake(var lag: Double, pace: DragPace = DragPace()) : TermRoll.Host {
        override var target = ScrollTarget.Wheel
        override val tool = "claude"
        override var grid: Pair<Int, Int>? = 80 to ROWS
        override val cell = 17.0

        /** 说给页面的（攒成一条的 z 拆开记） */
        val told = ArrayList<String>()

        /** 页面交来的那一条有几句 */
        val messages = ArrayList<String>()
        var framesOn = false

        /** 程序往回翻了几行（0 是最下面） */
        var back = 0

        /** 程序头一下多翻几行（像 Claude Code 的头几格加速）：用掉就没了 */
        var boost = 0
        var now = 0.0
        val roll = TermRoll(this, pace)

        /** 每一次发的滚轮、方向键（几格）、什么时候；滚轮报在哪 */
        val wheels = ArrayList<Int>()
        val arrows = ArrayList<Int>()
        var firstSent = Double.NaN
        var point: Pair<Int, Int>? = null

        /** 开始拖以后页面过多久交来那一帧（真的页面要等下一次画）、什么时候交的 */
        var firstDelay = DT
        var firstAt = Double.NaN

        /** 整屏换了（程序换了一个画面）：之后画的都是别的 */
        var replaced = false

        /** 页面留着的几帧（照 term.js：最近 PAGE_KEEP 帧和钉住的那一帧）；拼的时候要的那一帧页面已经扔了的记在 missing */
        private val held = sortedSetOf<Int>()
        private var pinned = 0
        val missing = ArrayList<Int>()
        private var epoch = 0
        private var frame = 0
        private var refreshAt = Double.NaN
        var redraw = false
        private val coming = ArrayList<Pair<Double, Int>>()

        override fun tell(s: String) {
            messages.add(s)
            for (one in if (s.startsWith("z")) s.substring(1).split('\n') else listOf(s)) {
                told.add(one)
                when {
                    one.startsWith("g{") -> landed(one)
                    one.startsWith("f") -> one.substring(1).toInt().let { if (it in held) pinned = it }
                    one.length > 1 && one[0] == 'r' -> {
                        epoch = one.substring(1).substringBefore(' ').toInt()
                        refreshAt = if (epoch > 0) now + firstDelay else Double.NaN
                        held.clear()
                        pinned = 0
                    }
                }
            }
        }

        /** 页面拼进来（term.js 的 land）：要拷的那几帧还在不在；钉住这一帧的那一截的那一帧，更早的扔掉 */
        private fun landed(g: String) {
            val frames = Regex("""\[(\d+),(\d+),(-?\d+),(-?\d+),(-?\d+)]""").findAll(g.substringAfter("\"p\":")).map { it.groupValues[2].toInt() }.toList()
            for (id in frames) if (id !in held) missing.add(id)
            frames.lastOrNull()?.let { cur ->
                pinned = cur
                held.removeAll { it < cur }
            }
        }

        private fun sent(n: Int) {
            if (firstSent.isNaN()) firstSent = now
            coming.add(now + lag to n)
        }

        /** 一格 10 × 25 */
        override fun cellAt(x: Float, y: Float): Pair<Int, Int> = (y / 25).toInt().coerceIn(0, ROWS - 1) to (x / 10).toInt().coerceIn(0, 79)

        override fun wheel(n: Int, row: Int, col: Int) {
            wheels.add(n)
            point = row to col
            sent(n)
        }

        override fun keys(n: Int, means: ScreenPanel.Means) {
            assertEquals("备用屏幕上是不带修饰的方向键", ScreenPanel.Means.Keys, means)
            arrows.add(n)
            sent(n)
        }

        override fun frames(on: Boolean) {
            framesOn = on
        }

        fun rows(): List<String> = List(ROWS) { r ->
            when {
                replaced -> "another screen $r"
                r == 0 -> "header"
                r == ROWS - 1 -> "> input"
                else -> "line " + (TOTAL - 1 - back - (ROWS - 2 - r))
            }
        }

        /** 到了的滚轮程序照着翻：回 true 是翻了 */
        private fun arrive(): Boolean {
            val due = coming.filter { it.first <= now }
            coming.removeAll(due)
            for ((_, n) in due) {
                val extra = if (n > 0) boost else -boost
                boost = 0
                back = (back + n + extra).coerceIn(0, TOTAL - (ROWS - 2))
            }
            return due.isNotEmpty()
        }

        /** 页面画好一帧、拷下来交给 TermRoll（拖着的时候才拷，照 term.js 只留最近 PAGE_KEEP 帧和钉住的那一帧） */
        private fun draw() {
            frame += 1
            if (epoch > 0) {
                held.add(frame)
                held.removeAll { it <= frame - PAGE_KEEP && it != pinned }
            }
            roll.drew(epoch, frame, ScreenText(rows()), 0.2)
        }

        /**
         * 过一帧：到了的滚轮程序照着翻，页面画好交过来，TermRoll 走一帧。refresh：照 TermView 经 vsync 走（Choreographer 隔 gap 秒叫一次，
         * 屏幕报每秒 refresh 帧）；没有的每一次都 tick
         */
        fun step(gap: Double = DT, refresh: Double? = null) {
            now += gap
            val moved = arrive()
            val first = now >= refreshAt
            if (moved || first || redraw) {
                if (first) {
                    refreshAt = Double.NaN
                    if (firstAt.isNaN()) firstAt = now
                }
                redraw = false
                draw()
            }
            if (refresh == null) roll.tick(now, gap) else roll.vsync(now, refresh)
        }

        /** App 卡住了 n 帧（没有 tick）：页面照样一帧一帧地画、交过来（光标闪，字没变也重画），到了的滚轮程序照着翻 */
        fun stall(n: Int) {
            repeat(n) {
                now += DT
                arrive()
                draw()
            }
        }

        /** 一直走到这一次拖动到此为止（最多 seconds 秒；gap、refresh 照 step） */
        fun run(seconds: Double = 10.0, gap: Double = DT, refresh: Double? = null): String {
            val before = roll.rolled
            val end = now + seconds
            while (now < end) {
                step(gap, refresh)
                val got = roll.rolled
                if (got !== before && got != null) return got
            }
            throw AssertionError("没停：" + told.takeLast(5))
        }

        fun lastY(): Double = told.last { it.startsWith("y") }.substring(1).toDouble()
    }

    private fun num(rolled: String, word: String): Double {
        val w = rolled.split(' ')
        return w[w.indexOf(word) + 1].toDouble()
    }

    private fun lines(rolled: String): Int = rolled.substringBefore(' ').toInt()

    /**
     * 停稳了：那头翻到的（这一次拖动从 from 起）和 App 认的、松手停的那一行一样，盖着的那一层摆在那一行上，撤掉以后说到此为止；
     * 手指带着走时画面没往回退
     */
    private fun settled(f: Fake, rolled: String, from: Int = 0) {
        val n = lines(rolled)
        assertEquals(rolled, f.back - from, n)
        assertEquals(rolled, n.toDouble(), num(rolled, "rest"), 0.0)
        assertTrue(rolled, num(rolled, "veil") > 0)
        assertEquals(rolled, 0.0, num(rolled, "rendered"), 0.0)
        assertEquals(rolled, n.toDouble(), f.lastY(), 0.01)
        assertEquals(listOf("u", "r0"), f.told.takeLast(2))
        assertFalse(f.framesOn)
        assertEquals("拼的时候页面已经扔了的帧", emptyList<Int>(), f.missing)
        assertTrue("画面往回退了：" + rolled, num(rolled, "back") <= 0.25)
    }

    @Test
    fun swipesFollowTheFinger() {
        // 和模拟器里的先后一样（tests/android_kit.rs 的 swipes）：先拖一次，再在画面晚 80 毫秒传回来的会话里拖（认出过的那一块、估出来的来回接着用）
        val f = Fake(0.03)
        for ((i, swipe) in listOf(Triple(0.03, 12.0, 0.4), Triple(0.08, 24.0, 0.8)).withIndex()) {
            val (lag, rows, seconds) = swipe
            f.lag = lag
            val from = f.back
            val told = f.told.size
            var halfway = false
            var done: String? = null
            f.roll.testSwipe(rows, seconds, if (i == 0) 40.0 else 30.0, 400f, 300f, f.now, { halfway = true }, { done = it })
            assertEquals("r" + (i + 1), f.told[told])
            assertTrue(f.framesOn)
            val rolled = f.run()
            assertTrue(halfway)
            assertEquals(rolled, done)
            assertTrue(rolled, lines(rolled) >= rows)
            assertTrue("盖上了：" + rolled, f.told.subList(told, f.told.size).any { it.startsWith("g{\"r\":[1,19]") })
            settled(f, rolled, from)
            // 手指带着走的几帧里没跟上的不到 5%（模拟器里查同一项）
            if (i == 1) assertTrue(rolled, num(rolled, "behind") * 20 <= num(rolled, "follow"))
        }
    }

    @Test
    fun theFirstCoverStartsWhereTheProgramGot() {
        // 头一次盖上（没认出过会挪的那一块）时那头已经翻过了手指（像 Claude Code 的头几格加速多翻）：手指从那头翻到的地方算起，
        // 画面不弹回手指那儿
        val f = Fake(0.03)
        f.boost = 2
        assertTrue(f.roll.began(400f, 300f, f.now))
        repeat(90) {
            f.roll.dragged(0.05, 400f, 300f, f.now)
            f.step()
        }
        assertTrue("盖上了", f.told.any { it.startsWith("g{") })
        f.roll.lifted(0.0, false, f.now)
        settled(f, f.run())
    }

    @Test
    fun aDragWithTheFingerAndAFling() {
        val f = Fake(0.05)
        assertTrue(f.roll.began(400f, 300f, f.now))
        // 0.3 秒往下拖 9 行（往回看），松手时每秒还走 30 行
        repeat(36) {
            f.roll.dragged(0.25, 400f, 300f, f.now)
            f.step()
        }
        f.roll.lifted(30.0, true, f.now)
        val rolled = f.run()
        assertTrue(rolled, lines(rolled) > 9)
        settled(f, rolled)
        // 再往上拖回去（往新的看），慢慢松手不滑：停在最近的一行
        val before = f.back
        assertTrue(f.roll.began(400f, 300f, f.now))
        repeat(60) {
            f.roll.dragged(-0.1, 400f, 300f, f.now)
            f.step()
        }
        f.roll.lifted(-0.5, false, f.now)
        val back = f.run()
        assertEquals(back, before - 6, f.back)
        // 第二次一按下就盖上（认出过会挪的那一块）：头一句 g 跟在 r2 后面、第一帧到了就有
        val second = f.told.subList(f.told.lastIndexOf("r2"), f.told.size)
        assertTrue(second.toString(), second[1].startsWith("g{"))
        settled(f, back, before)
    }

    @Test
    fun aTouchStopsTheGlide() {
        val f = Fake(0.03)
        assertFalse("没在拖：不算", f.roll.letGo(f.now))
        assertTrue(f.roll.began(400f, 300f, f.now))
        repeat(12) {
            f.roll.dragged(0.5, 400f, 300f, f.now)
            f.step()
        }
        f.roll.lifted(60.0, true, f.now)
        repeat(20) { f.step() }
        // 滑着的时候按下：停住；没拖就松开：停在最近的一行，这一下用掉了（不算点了一下）
        f.roll.touchDown()
        repeat(5) { f.step() }
        assertTrue(f.roll.letGo(f.now))
        val rolled = f.run()
        assertTrue(rolled, lines(rolled) in 7..40)
        settled(f, rolled)
    }

    @Test
    fun theRollEndsWhenTheProgramStopsScrolling() {
        val f = Fake(0.03)
        assertTrue(f.roll.began(400f, 300f, f.now))
        repeat(10) {
            f.roll.dragged(0.5, 400f, 300f, f.now)
            f.step()
        }
        // 程序关了鼠标上报：到此为止，露出底下 xterm.js 画的
        f.target = ScrollTarget.Native
        f.step()
        assertNotNull(f.roll.rolled)
        assertEquals("r0", f.told.last())
        assertFalse(f.framesOn)
        // 这以后拖的是 xterm.js 自己的回滚（LocalRollTest），或者屏幕上自己滚的一块（PanelRollTest）：要等页面交来字才知道，说 r 第几次 2；
        // 正拖着时再拖不起来新的一次
        assertTrue(f.roll.began(400f, 300f, f.now))
        assertEquals("r2 2", f.told.last())
        var said: String? = null
        f.roll.testSwipe(3.0, 0.1, 0.0, 0f, 0f, f.now, {}, { said = it })
        assertEquals("no", said)
        f.roll.cancelled(f.now)
        f.run()
        // 这个假的页面不交自己的回滚的帧：一直没定拖的是什么，等久了就算了，不翻
        assertEquals("e", f.told.last())
        // 终端换了大小也到此为止
        f.target = ScrollTarget.Arrows
        assertTrue(f.roll.began(400f, 300f, f.now))
        f.step()
        f.grid = 100 to ROWS
        f.step()
        assertEquals("r0", f.told.last())
    }

    @Test
    fun framesOfAnEarlierRollAreIgnored() {
        val f = Fake(0.03)
        assertTrue(f.roll.began(400f, 300f, f.now))
        f.roll.cancelled(f.now)
        val first = f.run()
        assertEquals(first, 1.0, num(first, "frames"), 0.0)
        assertTrue(f.roll.began(400f, 300f, f.now))
        f.step()
        // 上一次拖动时拷的一帧晚到了：不认（不然拿它当上一帧）
        f.roll.drew(1, 99, ScreenText(List(ROWS) { "stale $it" }), 0.0)
        f.step()
        f.roll.cancelled(f.now)
        val second = f.run()
        assertEquals(second, 1.0, num(second, "frames"), 0.0)
    }

    @Test
    fun arrowsPageLikeLess() {
        // 备用屏上没开鼠标上报（less、man）：发方向键，一次最多 6 下、落后多了 12 下，滚轮一格也不发
        val f = Fake(0.03)
        f.target = ScrollTarget.Arrows
        var done: String? = null
        f.roll.testSwipe(12.0, 0.4, 40.0, 400f, 300f, f.now, {}, { done = it })
        val rolled = f.run()
        assertEquals(rolled, done)
        assertTrue(f.wheels.isEmpty())
        assertTrue(f.arrows.toString(), f.arrows.isNotEmpty() && abs(f.arrows.first()) <= 6 && f.arrows.all { abs(it) <= 12 })
        assertTrue(rolled, lines(rolled) >= 12)
        settled(f, rolled)
    }

    @Test
    fun wheelsGoWhereTheFingerIsAfterTheFirstFrame() {
        // 页面交来按下时的那一帧以前不发（那一帧里也许已经翻过了）；滚轮报在手指那儿
        val f = Fake(0.03)
        f.firstDelay = 0.1
        assertTrue(f.roll.began(400f, 300f, f.now))
        repeat(30) {
            f.roll.dragged(0.5, 120f, 450f, f.now)
            f.step()
        }
        assertTrue("交来了：" + f.firstAt, !f.firstAt.isNaN())
        assertTrue("先等那一帧：" + f.firstSent + " " + f.firstAt, f.firstSent >= f.firstAt)
        assertEquals(18 to 12, f.point)
        f.roll.lifted(0.0, false, f.now)
        settled(f, f.run())
    }

    @Test
    fun aReplacedScreenIsNotCovered() {
        // 拖着的时候整屏换了：撤掉盖着的，这一次拖动不再盖，松手照样到此为止
        val f = Fake(0.03)
        assertTrue(f.roll.began(400f, 300f, f.now))
        var i = 0
        while (f.told.none { it.startsWith("g{") } && i++ < 120) {
            f.roll.dragged(0.3, 400f, 300f, f.now)
            f.step()
        }
        assertTrue("盖上了", f.told.any { it.startsWith("g{") })
        f.replaced = true
        repeat(4) {
            f.redraw = true
            f.roll.dragged(0.3, 400f, 300f, f.now)
            f.step()
        }
        val uncovered = f.told.lastIndexOf("u")
        assertTrue("撤掉了：" + f.told.takeLast(6), uncovered > 0)
        repeat(20) {
            f.roll.dragged(0.3, 400f, 300f, f.now)
            f.step()
        }
        f.roll.lifted(0.0, false, f.now)
        f.run()
        assertTrue("之后不再盖", f.told.subList(uncovered, f.told.size).none { it.startsWith("g{") })
        assertEquals("r0", f.told.last())
    }

    @Test
    fun theFirstCoverCopiesAFrameThePageStillHas() {
        // 还没盖上时 App 卡住了：页面照样画了好多帧（只留最近几帧），头一次盖上要拷的那一帧（认过的上一帧）它还留着
        val f = Fake(0.03)
        assertTrue(f.roll.began(400f, 300f, f.now))
        repeat(3) { f.step() }
        assertTrue("说了留着哪一帧：" + f.told, f.told.any { it.startsWith("f") })
        f.roll.dragged(2.0, 400f, 300f, f.now)
        f.step()
        assertTrue(f.wheels.toString(), f.wheels.isNotEmpty())
        f.stall(PAGE_KEEP + 8)
        f.step()
        assertTrue("盖上了：" + f.told.takeLast(4), f.told.any { it.startsWith("g{") })
        assertEquals(emptyList<Int>(), f.missing)
        f.roll.lifted(0.0, false, f.now)
        settled(f, f.run())
    }

    @Test
    fun oneMessageAFrame() {
        // 一帧里说给页面的几句攒成一条（z）：页面一起办完再画，不会先照旧的位置画一帧
        val f = Fake(0.03)
        var done: String? = null
        f.roll.testSwipe(12.0, 0.4, 40.0, 400f, 300f, f.now, {}, { done = it })
        val before = f.messages.size
        f.run()
        assertNotNull(done)
        val ticks = (f.now / DT).toInt() + 1
        assertTrue(f.messages.size.toString() + " " + ticks, f.messages.size - before <= ticks)
        assertTrue(f.messages.any { it.startsWith("z") && it.contains("\ng{") || it.startsWith("zg{") })
        assertTrue(f.messages.none { it.startsWith("z") && it.substring(1).split('\n').any { m -> m.isEmpty() } })
    }

    @Test
    fun missedFramesStepDownToSixty() {
        // 拖着时主线程跟不上（App 卡了几次、每次两帧）：漏得密（1 秒里 3 帧），当场降到稳定的 60（vsync 照 stride 两次走一次）；
        // 拖完记下这一次的几个数（iPhone 的 DragPace.end）
        val pace = DragPace()
        val f = Fake(0.03, pace)
        var done: String? = null
        f.roll.testSwipe(24.0, 0.8, 0.0, 400f, 300f, f.now, {}, { done = it })
        repeat(36) { f.step() }
        assertEquals(FramePacer.Rate.Fast, pace.rate)
        repeat(3) {
            f.stall(2)
            f.step()
        }
        assertEquals(FramePacer.Rate.Steady, pace.rate)
        val rolled = f.run()
        assertEquals(rolled, done)
        val s = checkNotNull(pace.last.value)
        assertEquals(rolled, 3, s.hitches)
        assertEquals(FramePacer.Choice.Auto, s.choice)
        assertEquals(FramePacer.Rate.Steady, s.rate)
        assertTrue(s.text, s.fps in 100..120 && s.rttMs != null && s.drawMs > 0)
        assertTrue(s.text, s.detail.startsWith("自动，降到了 60 · 卡了 3 次"))
    }

    @Test
    fun framesFollowTheCallbacksNotTheScreen() {
        // 屏幕报 120、系统只给这个 App 每秒 60 次（省电、限了帧率）：一帧多长照实际叫的间隔算，不算卡、不降档（照屏幕报的算每一帧都算漏了，
        // 降下来以后两次走一次只剩每秒 30 帧，还升不回去）。头一次还没量过、照屏幕报的，至多算错一帧；停了一会儿再拖的照上回量的
        val pace = DragPace()
        val f = Fake(0.03, pace)
        val seen = ArrayList<DragStats>()
        repeat(2) {
            f.now += 1.0
            f.roll.testSwipe(24.0, 0.8, 0.0, 400f, 300f, f.now, {}, {})
            f.run(gap = 1.0 / 60, refresh = 120.0)
            seen.add(checkNotNull(pace.last.value))
        }
        assertEquals(FramePacer.Rate.Fast, pace.rate)
        assertTrue(seen[0].text, seen[0].hitches <= 1 && seen[0].fps in 55..61)
        assertTrue(seen[1].text, seen[1].hitches == 0 && seen[1].fps in 55..61)
        // 真的每秒叫 120 次、固定 60：两次走一次，一秒 60 帧，也不算卡
        pace.choice = FramePacer.Choice.Steady
        f.now += 1.0
        f.roll.testSwipe(24.0, 0.8, 0.0, 400f, 300f, f.now, {}, {})
        f.run(gap = 1.0 / 120, refresh = 120.0)
        val s = checkNotNull(pace.last.value)
        assertTrue(s.text, s.hitches == 0 && s.fps in 55..62 && s.rate == FramePacer.Rate.Steady)
        // 每秒 100 帧的屏：隔一次走一次只剩 50，不降，每次都走
        f.now += 1.0
        f.roll.testSwipe(24.0, 0.8, 0.0, 400f, 300f, f.now, {}, {})
        f.run(gap = 1.0 / 100, refresh = 100.0)
        val h = checkNotNull(pace.last.value)
        assertTrue(h.text, h.hitches == 0 && h.fps in 95..101)
    }

    @Test
    fun twoTerminalsCountApart() {
        // 平板的分栏里两格同时拖（iPad 也是）：几时换档几个终端共用，每一次拖动的几个数各是各的。一格卡了两次以后另一格拖起来，不把前一格
        // 数着的清掉（这一格再卡一次就降）；另一格下一帧跟着降、往后隔一次走一次。拖完各记各的：卡了几次只算自己的
        val pace = DragPace()
        val a = Fake(0.03, pace)
        val b = Fake(0.03, pace)
        val got = HashMap<String, DragStats>()
        a.roll.testSwipe(24.0, 0.8, 0.0, 400f, 300f, a.now, {}, { got["a"] = checkNotNull(pace.last.value) })
        repeat(36) { a.step(refresh = 120.0) }
        repeat(2) {
            a.stall(2)
            a.step(refresh = 120.0)
        }
        b.now = a.now
        b.roll.testSwipe(24.0, 0.8, 0.0, 400f, 300f, b.now, {}, { got["b"] = checkNotNull(pace.last.value) })
        a.stall(2)
        a.step(refresh = 120.0)
        assertEquals(FramePacer.Rate.Steady, pace.rate)
        b.run(refresh = 120.0)
        a.run(refresh = 120.0)
        val sa = checkNotNull(got["a"])
        val sb = checkNotNull(got["b"])
        assertTrue(sa.text, sa.hitches == 3 && sa.rate == FramePacer.Rate.Steady)
        assertTrue(sb.text, sb.hitches == 0 && sb.rate == FramePacer.Rate.Steady && sb.fps in 55..65)
    }

    @Test
    fun theVeilTellsThePageWhatToCopy() {
        val out = ArrayList<String>()
        val v = ScrollVeil(16) { out.add(it) }
        assertNull(v.bounds)
        v.land(3, Span(1, 19), 0)
        assertEquals("g{\"r\":[1,19],\"d\":[],\"p\":[[0,3,1,19,0]]}", out.last())
        assertEquals(0.0 to 0.0, v.bounds)
        // 那头往回翻了 2 行：上一帧里挪出屏幕的两行从上一帧里拷，这一帧的那一截盖在最上面
        v.land(4, Span(1, 19), 2)
        assertEquals("g{\"r\":[1,19],\"d\":[0],\"p\":[[1,3,17,19,0],[2,4,-1,17,2]]}", out.last())
        assertEquals(0.0 to 2.0, v.bounds)
        v.show(1.5)
        v.show(1.5)
        v.show(2.0)
        v.remove()
        assertEquals(listOf("y1.5", "y2.0", "u"), out.takeLast(3))
        assertEquals(Span(1, 19), v.region)
    }

    private companion object {
        const val ROWS = 20
        const val TOTAL = 200
        const val DT = 1.0 / 120

        /** 页面留着最近几帧（assets/term/term.js 的 KEEP） */
        const val PAGE_KEEP = 12
    }
}
