package com.cca.remote

import com.cca.remote.kit.ScreenPanel
import com.cca.remote.ui.ScrollTarget
import com.cca.remote.ui.TermRoll
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max

/**
 * 手指拖着翻 xterm.js 自己的回滚（TermRoll 的 Native、ui/LocalFill.kt；Mac 的「本地的回滚」，docs/dev/android.md「终端」）：假的页面照
 * assets/term/term.js 和 xterm.js 5 的样子，一帧一帧地走（每秒 120 帧）。每一截拼进来时核对它拼的是不是该在那儿的那几行
 */
class LocalRollTest {
    /**
     * 假的页面：写过 written 行（第 n 行的字是 line n），缓冲区最多留 SCROLLBACK 行回滚加一屏，多了挤掉最早的；屏幕最上面那一行在缓冲区里
     * 是第 vy 行（xterm.js 的 viewportY），翻上去了（userScrolling）时新的输出不带着走（挤掉一行往上挪一行，字不动），在最下面时跟着走。
     * 说给它的 r 第几次 1、j、e、b、g、y、u 照 term.js 办：重画要过 lag 秒（页面交来要几帧），画好了拷下来交给 TermRoll，页面只留最近
     * PAGE_KEEP 帧和钉住的那一帧
     */
    private class Page(lines: Int) : TermRoll.Host {
        override var target = ScrollTarget.Native

        /** 不认屏幕上自己滚的一块（只看的会话）：一开始就说是自己的回滚（认的在 PanelRollTest） */
        override val tool: String? = null
        override var grid: Pair<Int, Int>? = 80 to ROWS
        override val cell = 17.0
        val roll = TermRoll(this)
        var now = 0.0
        var lag = LAG
        var framesOn = false
        val told = ArrayList<String>()

        var written = lines
        var trimmed = max(0, lines - (SCROLLBACK + ROWS))
        val length: Int get() = written - trimmed
        val baseY: Int get() = max(0, length - ROWS)
        var vy = baseY
        var userScrolling = false

        /** 这一次拖动：第几次、开始时光标那一行放的记号（缓冲区里第几行；挤掉了是 null）、它离屏幕最上面那一行几行、画到了 App 让翻的第几次 */
        private var epoch = 0
        private var local = false
        private var mark: Int? = null
        private var markOff = 0
        private var filled = 0
        private var renderAt = Double.NaN
        private var ending = false

        /** 拷下的每一帧屏幕第 0 行是写过的第几行；钉住的那一帧 */
        private val snaps = HashMap<Int, Int>()
        private var seq = 0
        private var pinned = 0

        /** 盖着的那一层：每一截（编号 → 拼出来的行号 [头, 尾)），摆在第几行；拼错了的记在 wrong */
        val pieces = LinkedHashMap<Int, IntRange>()
        var covered = false
        var place = 0.0
        val wrong = ArrayList<String>()

        /** 开始时屏幕最上面那一行是写过的第几行（拼出来的第 L 行该是写过的第 start + L 行） */
        var start = 0

        /** 撤掉盖着的那一刻：撤以前摆在哪、撤以后屏幕最上面那一行是写过的第几行 */
        var uncovered: Pair<Double, Int>? = null

        /** App 让翻过去画的几次里，上一次那一帧还没交过去就又说的（asked：等满了 FILL_WAIT 才又说的） */
        var eager = 0
        var asked = 0
        private var lastAsk = Double.NEGATIVE_INFINITY
        private var lastAsked = 0
        private var delivered = 0

        /** 盖着的时候有几帧露出了还没拼上的行（缓冲区里有这一行，盖着的那一层没有） */
        var blank = 0

        override fun tell(s: String) {
            for (one in if (s.startsWith("z")) s.substring(1).split('\n') else listOf(s)) {
                told.add(one)
                val a = one.substring(1).trim().split(' ').filter { it.isNotEmpty() }
                when (one[0]) {
                    'r' -> {
                        epoch = a[0].toInt()
                        snaps.clear()
                        pinned = 0
                        place = 0.0
                        local = epoch > 0 && a.getOrNull(1) == "1"
                        if (local) {
                            // 记号照 term.js 的放在回滚里：开始时屏幕最上面那一行在回滚里就放在它上，在最下面时放在回滚的最后一行
                            mark = max(0, minOf(vy, baseY - 1))
                            markOff = mark!! - vy
                            start = trimmed + vy
                            filled = 0
                            lastAsked = 0
                            delivered = 0
                        }
                        if (epoch > 0) refresh() else uncover()
                    }
                    'j' -> if (local) {
                        val n = a[1].toInt()
                        if (lastAsked > delivered) {
                            if (now - lastAsk < TermRoll.FILL_WAIT - 1e-9) eager += 1 else asked += 1
                        }
                        lastAsk = now
                        lastAsked = n
                        top()?.let { scrollToLine(it - a[0].toInt()) }
                        if (n > filled) filled = n
                        refresh()
                    }
                    'e' -> {
                        val t = top()
                        if (a.isNotEmpty() && t != null) scrollToLine(t - a[0].toInt())
                        epoch = 0
                        local = false
                        mark = null
                        if (covered) {
                            ending = true
                            refresh()
                        }
                    }
                    'b' -> {
                        scrollToBottom()
                        refresh()
                    }
                    'g' -> land(one)
                    'y' -> place = one.substring(1).toDouble()
                    'u' -> uncover()
                }
            }
        }

        override fun cellAt(x: Float, y: Float): Pair<Int, Int> = 0 to 0

        override fun wheel(n: Int, row: Int, col: Int) {
            throw AssertionError("自己的回滚不发滚轮")
        }

        override fun keys(n: Int, means: ScreenPanel.Means) {
            throw AssertionError("自己的回滚不发方向键")
        }

        override fun frames(on: Boolean) {
            framesOn = on
        }

        private fun top(): Int? = if (local) mark?.let { it - markOff } else null

        /** xterm.js 的 scrollToLine（scrollLines）：往上翻了算用户翻上去了，翻到最下面不算 */
        fun scrollToLine(line: Int) {
            val disp = line - vy
            if (disp == 0) return
            if (disp < 0) {
                if (vy == 0) return
                userScrolling = true
            } else if (disp + vy >= baseY) {
                userScrolling = false
            }
            vy = (vy + disp).coerceIn(0, baseY)
        }

        /** xterm.js 的 scrollToBottom：照翻了多少都走一遍 scrollLines（已经在最下面也不再算翻上去了），scrollToLine 没翻时什么都不做 */
        fun scrollToBottom() {
            userScrolling = false
            vy = baseY
        }

        private fun refresh() {
            if (renderAt.isNaN()) renderAt = now + lag
        }

        /** 记号没了（xterm.js 的 dispose）：正在拖的说 X */
        private fun drop() {
            if (mark != null && local) roll.lost(epoch)
            mark = null
        }

        /** 会话清屏（ED 2：from 0）、擦掉光标以下（ED 0）：屏幕上从第 from 行起的那几行上的记号都没了（xterm.js 的 clearMarkers） */
        fun erase(from: Int) {
            mark?.let { m -> if (m >= baseY + from && m < baseY + ROWS) drop() }
            refresh()
        }

        /**
         * 会话在屏幕上第 0..bottom 行的滚动区域里往上卷 n 行（Codex 不用备用屏时把历史写在它的框上面：xterm.js 的 BufferService.scroll，
         * 区域下面还有行时插一行在区域后面）：区域最上面那一行进回滚，区域下面的几行在屏幕上不动；插的那一行以后的记号往后挪一行（onInsert），
         * 满了再挤掉最早的一行
         */
        fun regionScroll(bottom: Int, n: Int) {
            repeat(n) {
                val at = baseY + bottom + 1
                mark = mark?.let { m -> if (m >= at) m + 1 else m }
                written += 1
                trim()
                if (!userScrolling) vy = baseY
            }
            refresh()
        }

        /** 满了挤掉最早的一行：翻上去了的屏幕上的字不动，记号跟着往上挪（挪出去了就没了） */
        private fun trim() {
            if (length <= SCROLLBACK + ROWS) return
            trimmed += 1
            if (userScrolling) vy = max(vy - 1, 0)
            mark?.let { m -> if (m == 0) drop() else mark = m - 1 }
        }

        /** 会话又写了 n 行（xterm.js 的 BufferService.scroll）：满了挤掉最早的，记号跟着往上挪（挪出去了就没了：说 X） */
        fun write(n: Int) {
            repeat(n) {
                written += 1
                trim()
                if (!userScrolling) vy = baseY
            }
            refresh()
        }

        /** 画好一帧：到此为止的先撤掉盖着的，正在拖的拷下来交给 TermRoll */
        private fun render() {
            renderAt = Double.NaN
            if (ending) {
                ending = false
                uncover()
            }
            val t = top() ?: return
            if (epoch == 0) return
            seq += 1
            snaps[seq] = trimmed + vy
            snaps.keys.removeAll { it <= seq - PAGE_KEEP && it != pinned }
            delivered = filled
            roll.drewLocal(epoch, seq, 0.2, t - vy, t - baseY, t, filled)
        }

        private fun uncover() {
            if (covered) uncovered = place to trimmed + vy
            covered = false
            pieces.clear()
        }

        /** 拼进来（term.js 的 land）：每一截照它那一帧拷，核对拷出来的是不是拼出来的那几行该有的 */
        private fun land(g: String) {
            covered = true
            val dropped = Regex("""\"d\":\[([-\d,]*)]""").find(g)!!.groupValues[1]
            for (id in dropped.split(',').filter { it.isNotEmpty() }) pieces.remove(id.toInt())
            val p = Regex("""\[(\d+),(\d+),(-?\d+),(-?\d+),(-?\d+)]""").findAll(g.substringAfter("\"p\":")).toList()
            for (m in p) {
                val (id, frame, head, tail, at) = m.groupValues.drop(1).map { it.toInt() }
                val zero = snaps[frame]
                if (zero == null) {
                    wrong.add("第 $frame 帧页面已经扔了")
                } else if (zero + at != start) {
                    wrong.add("第 $id 截拼的是写过的第 ${zero + at + head} 行起，该是第 ${start + head} 行")
                }
                pieces[id] = head until tail
            }
            p.lastOrNull()?.let { m ->
                pinned = m.groupValues[2].toInt()
                snaps.keys.removeAll { it < pinned }
            }
        }

        /** 盖着的那一层摆在 place：露出来的每一行（缓冲区里有的）有没有拼上 */
        private fun look() {
            if (!covered || !framesOn) return
            for (l in floor(-place).toInt() until ceil(ROWS - place).toInt()) {
                val n = start + l
                if (n < trimmed || n >= written) continue
                if (pieces.values.none { l in it }) {
                    blank += 1
                    return
                }
            }
        }

        fun step() {
            now += DT
            if (!renderAt.isNaN() && now >= renderAt - 1e-9) render()
            roll.tick(now, DT)
            look()
        }

        /** 一直走到这一次拖动到此为止（最多 seconds 秒），再走到页面撤掉盖着的 */
        fun run(seconds: Double = 10.0): String {
            val before = roll.rolled
            val end = now + seconds
            while (now < end) {
                step()
                val got = roll.rolled
                if (got !== before && got != null) {
                    var i = 0
                    while (covered && i++ < 240) step()
                    return got
                }
            }
            throw AssertionError("没停：" + told.takeLast(5))
        }

        /** 手指往下拖 lines 行（每一帧 perFrame 行），再松手（每秒还走 fling 行） */
        fun drag(lines: Double, perFrame: Double, fling: Double, between: (Int) -> Unit = {}) {
            assertTrue(roll.began(400f, 300f, now))
            var moved = 0.0
            var i = 0
            while (moved < lines - 1e-9) {
                val d = minOf(perFrame, lines - moved)
                roll.dragged(d, 400f, 300f, now)
                moved += d
                step()
                between(i++)
            }
            roll.lifted(fling, fling != 0.0, now)
        }
    }

    private fun num(rolled: String, word: String): Double {
        val w = rolled.split(' ')
        return w[w.indexOf(word) + 1].toDouble()
    }

    private fun lines(rolled: String): Int = rolled.substringBefore(' ').toInt()

    /**
     * 停稳了：页面翻到停的那一行（盖着的那一层撤以前就摆在那儿，撤以后屏幕上是同一行：看不出换过；停在最新那一屏的滚到最下面，往后的输出
     * 接着跟着走），拼的都对，手指带着走时画面没往回退
     */
    private fun stopped(p: Page, rolled: String) {
        val n = lines(rolled)
        val i = p.told.indexOfLast { it.startsWith("e") }
        if (p.told[i] == "e") {
            assertEquals(rolled, "b", p.told.getOrNull(i + 1))
            assertEquals(rolled, p.baseY, p.vy)
            assertFalse(rolled, p.userScrolling)
        } else {
            assertEquals(rolled, "e$n", p.told[i])
        }
        assertEquals(rolled, n.toDouble() to p.start - n, p.uncovered)
        assertEquals(rolled, p.start - n, p.trimmed + p.vy)
        assertFalse(p.framesOn)
        assertEquals(rolled, 0.0, num(rolled, "rendered"), 0.0)
        assertTrue(rolled, num(rolled, "veil") > 0)
        assertTrue(p.wrong.toString(), p.wrong.isEmpty())
        assertEquals("上一次还没画好就又让翻", 0, p.eager)
        assertTrue("画面往回退了：$rolled", num(rolled, "back") <= 0.25)
    }

    @Test
    fun aDragAndAFlingStopOnALine() {
        // 和模拟器里的一样（tests/android_kit.rs 的 swipes）：在最下面往回拖 30 行（0.5 秒），松手时每秒还走 30 行
        val p = Page(2000)
        val from = p.vy
        var halfway = false
        var done: String? = null
        p.roll.testSwipe(30.0, 0.5, 30.0, 400f, 300f, p.now, { halfway = true }, { done = it })
        assertEquals("r1 1", p.told.first())
        assertTrue(p.framesOn)
        val rolled = p.run()
        assertTrue(halfway)
        assertEquals(rolled, done)
        val n = lines(rolled)
        assertTrue(rolled, n > 30)
        assertEquals(from - n, p.vy)
        assertTrue("让页面翻过去画了：$rolled", num(rolled, "draws") > 0)
        stopped(p, rolled)
        // 拼上的一直在手指前面：只有头一帧盖上、赶上手指的那几帧露出过还没拼上的行（TermRoll 自己数的 blank 也是）
        assertTrue("露出没拼上的行：" + p.blank + " " + rolled, p.blank <= 8 && num(rolled, "blank") <= 8)
    }

    @Test
    fun withAFingerBackAndForth() {
        // 手指往回拖、又往新的拖、再往回，最后慢慢松手：停在最近的一行
        val p = Page(2000)
        p.drag(14.0, 0.2, 0.0)
        val first = p.run()
        stopped(p, first)
        assertTrue(p.roll.began(400f, 300f, p.now))
        // 上一次拖动的一帧晚到了：不认（不然拼进来的是别处的几行）
        p.roll.drewLocal(1, 999, 0.2, 7, -50, 50, 9)
        repeat(40) {
            p.roll.dragged(-0.25, 400f, 300f, p.now)
            p.step()
        }
        repeat(32) {
            p.roll.dragged(0.125, 400f, 300f, p.now)
            p.step()
        }
        p.roll.lifted(0.2, false, p.now)
        val second = p.run()
        assertEquals(second, -6, lines(second))
        stopped(p, second)
    }

    @Test
    fun nothingToScrollBack() {
        // 回滚里还没有行（Mac 的 native-empty）：往回拖，拉过头再弹回，停在 0，不用翻过去画
        val p = Page(10)
        var done: String? = null
        p.roll.testSwipe(6.0, 0.3, 0.0, 400f, 300f, p.now, {}, { done = it })
        val rolled = p.run()
        assertEquals(rolled, done)
        assertEquals(rolled, 0, lines(rolled))
        assertTrue(rolled, num(rolled, "stretch") > 0.3)
        assertEquals(rolled, 0.0, num(rolled, "draws"), 0.0)
        stopped(p, rolled)
    }

    @Test
    fun theTopAndTheBottom() {
        // 离最早那一屏只有 5 行：往回拖 20 行，拉过头，停在最早那一屏；再甩回最下面、拉过头，停在最下面（新的输出又跟着走）
        val p = Page(2000)
        p.scrollToLine(5)
        p.drag(20.0, 0.25, 0.0)
        val top = p.run()
        assertEquals(top, 5, lines(top))
        assertTrue(top, num(top, "stretch") > 0.3)
        assertEquals(0, p.vy)
        stopped(p, top)
        val bottom = p.baseY
        var done: String? = null
        p.roll.testSwipe(-(bottom + 8.0), 0.6, -40.0, 400f, 300f, p.now, {}, { done = it })
        val back = p.run()
        assertEquals(back, done)
        assertEquals(back, -bottom, lines(back))
        assertTrue(back, num(back, "stretch") > 0.3)
        assertEquals(p.baseY, p.vy)
        assertFalse(p.userScrolling)
        stopped(p, back)
    }

    @Test
    fun aFlingIntoTheTopBouncesBack() {
        // 惯性甩到最早那一屏：几十毫秒里停下、拉过头不到两行，再弹回停在那儿
        val p = Page(2000)
        p.scrollToLine(20)
        p.drag(3.0, 0.5, 200.0)
        val began = p.now
        val rolled = p.run()
        assertEquals(rolled, 20, lines(rolled))
        assertTrue(rolled, num(rolled, "stretch") in 0.3..2.0)
        assertTrue("弹回来用了 " + (p.now - began) + " 秒", p.now - began < 1.5)
        stopped(p, rolled)
    }

    @Test
    fun newOutputWhileScrolled() {
        // 往回翻着的时候会话又写了 30 行（缓冲区满了：挤掉最早的 30 行）：屏幕上的字不跟着挪，停下的还是手指停的那一行
        val p = Page(3000)
        p.drag(20.0, 0.15, 0.0) { i -> if (i == 60) p.write(30) }
        val rolled = p.run()
        assertEquals(rolled, 20, lines(rolled))
        stopped(p, rolled)
        // 在最下面拖着的时候来了新的输出：最新那一屏往下多了几行，拖回去能看到
        val q = Page(3000)
        assertTrue(q.roll.began(400f, 300f, q.now))
        repeat(10) {
            q.roll.dragged(0.1, 400f, 300f, q.now)
            q.step()
        }
        q.write(5)
        repeat(60) {
            q.roll.dragged(-0.2, 400f, 300f, q.now)
            q.step()
        }
        q.roll.lifted(-30.0, true, q.now)
        val home = q.run()
        assertEquals(home, -5, lines(home))
        assertEquals(q.baseY, q.vy)
        stopped(q, home)
    }

    @Test
    fun typingEndsTheRollWhereThePageGoes() {
        // 拖着的时候打了字（TermView 先告诉 TermRoll，再让页面滚到最下面）：到此为止、不翻，页面滚到最下面画好了再撤掉盖着的
        val p = Page(2000)
        assertTrue(p.roll.began(400f, 300f, p.now))
        repeat(40) {
            p.roll.dragged(0.25, 400f, 300f, p.now)
            p.step()
        }
        assertTrue("盖上了", p.covered)
        p.roll.typed()
        assertEquals("e", p.told.last())
        assertNotNull(p.roll.rolled)
        assertFalse(p.framesOn)
        p.tell("b")
        repeat(20) { p.step() }
        assertFalse(p.covered)
        assertEquals(p.baseY, p.vy)
        assertEquals(p.trimmed + p.baseY, p.uncovered!!.second)
    }

    @Test
    fun aLostMarkEndsTheRoll() {
        // 拖着的时候写了一大堆（开始时光标那一行也挤掉了：页面认不出开始时的那一行）：到此为止、不翻
        val p = Page(3000)
        assertTrue(p.roll.began(400f, 300f, p.now))
        repeat(20) {
            p.roll.dragged(0.25, 400f, 300f, p.now)
            p.step()
        }
        p.write(SCROLLBACK + ROWS + 10)
        assertEquals("e", p.told.last())
        assertNotNull(p.roll.rolled)
        repeat(20) { p.step() }
        assertFalse(p.covered)
    }

    @Test
    fun aTouchWhileSettlingEndsThere() {
        // 松了手、正往整行上靠的时候按下：到此为止，页面翻到停的那一行（点的网址、选的字照它找）
        val p = Page(2000)
        p.drag(6.3, 0.3, 0.0)
        repeat(3) { p.step() }
        p.roll.touchDown()
        val rolled = p.roll.rolled ?: throw AssertionError("没到此为止")
        assertEquals(rolled, 6, lines(rolled))
        repeat(20) { p.step() }
        stopped(p, rolled)
    }

    @Test
    fun theProgramRedrawsTheScreen() {
        // 拖着的时候会话清屏重画（ED 2）、擦掉下面几行重画（ED 0：Claude Code、Codex 重画底下那一块）：屏幕上的行上的记号没了，回滚里的
        // 那个还在，接着跟着手指走、停在那一行
        val p = Page(2000)
        p.drag(20.0, 0.15, 0.0) { i ->
            if (i == 30) p.erase(0)
            if (i % 12 == 5) p.erase(ROWS - 4)
        }
        val rolled = p.run()
        assertEquals(rolled, 20, lines(rolled))
        stopped(p, rolled)
        // 开始时屏幕最上面那一行在回滚里的也一样
        p.drag(10.0, 0.2, 0.0) { i -> if (i == 10) p.erase(0) }
        val more = p.run()
        assertEquals(more, 10, lines(more))
        stopped(p, more)
    }

    @Test
    fun historyWrittenAboveABox() {
        // Codex 不用备用屏时把历史写在它的框上面（屏幕上第 0..17 行的滚动区域往上卷，框的 6 行在下面不动）：往回翻着的时候写了 40 行
        // （缓冲区满了：区域最上面那一行进回滚、挤掉最早的一行），屏幕上的字不跟着挪，停下的还是手指停的那一行，拼的都对
        val p = Page(3000)
        p.drag(25.0, 0.15, 0.0) { i -> if (i in 20..59) p.regionScroll(ROWS - 7, 1) }
        val rolled = p.run()
        assertEquals(rolled, 25, lines(rolled))
        stopped(p, rolled)
        // 缓冲区还没满、在最下面拖起来的也一样（开始时屏幕最上面那一行在区域里，跟着进回滚）
        val q = Page(200)
        q.drag(12.0, 0.1, 0.0) { i -> if (i % 3 == 0) q.regionScroll(ROWS - 7, 2) }
        val more = q.run()
        assertEquals(more, 12, lines(more))
        stopped(q, more)
    }

    @Test
    fun backToTheNewestWhileOutputArrives() {
        // 拖回最新那一屏、正往那儿靠的时候又来了 3 行（页面还没交来新的一帧）：到此为止时页面滚到最下面（照上一帧的那一行翻的话差 3 行、
        // 还当是翻上去了），往后的输出接着跟着走
        val p = Page(2000)
        p.drag(10.0, 0.25, 0.0)
        stopped(p, p.run())
        assertTrue(p.roll.began(400f, 300f, p.now))
        repeat(50) {
            p.roll.dragged(-0.3, 400f, 300f, p.now)
            p.step()
        }
        p.roll.lifted(0.0, false, p.now)
        p.step()
        p.write(3)
        p.roll.touchDown()
        val rolled = p.roll.rolled ?: throw AssertionError("没到此为止")
        assertEquals(rolled, -10, lines(rolled))
        assertEquals(listOf("e", "b"), p.told.takeLast(2))
        repeat(20) { p.step() }
        assertFalse(p.covered)
        assertEquals(p.baseY, p.vy)
        assertFalse(p.userScrolling)
        p.write(2)
        assertEquals(p.baseY, p.vy)
    }

    @Test
    fun aNewDragRightAfterTheEnd() {
        // 停下以后页面还没画好那一帧（盖着的还没撤）就又拖起来：先撤掉旧的，新的一次照样盖上、停在那一行
        val p = Page(2000)
        p.drag(8.0, 0.2, 0.0)
        var i = 0
        while (p.roll.rolled == null && i++ < 1200) p.step()
        assertTrue("还盖着", p.covered)
        p.drag(6.0, 0.2, 0.0)
        val second = p.run()
        assertEquals(second, 6, lines(second))
        stopped(p, second)
    }

    @Test
    fun aVerySlowPageIsAskedAgain() {
        // 页面要 0.7 秒才交来（App 等满 FILL_WAIT 再说一次）：照样停在那一行、拼的都对
        val p = Page(2000)
        p.lag = 0.7
        p.drag(20.0, 0.1, 0.0)
        val rolled = p.run()
        assertEquals(rolled, 20, lines(rolled))
        assertTrue("又说了一次：" + p.asked, p.asked > 0)
        stopped(p, rolled)
    }

    @Test
    fun aSlowPageStillFollows() {
        // 页面要 100 毫秒才交来（卡的手机）：照样停在那一行、拼的都对，一次只等一帧
        val p = Page(2000)
        p.lag = 0.1
        var done: String? = null
        p.roll.testSwipe(30.0, 0.5, 30.0, 400f, 300f, p.now, {}, { done = it })
        val rolled = p.run()
        assertEquals(rolled, done)
        assertTrue(rolled, lines(rolled) > 30)
        stopped(p, rolled)
    }

    private companion object {
        const val ROWS = 24
        const val SCROLLBACK = 500
        const val DT = 1.0 / 120

        /** 页面交来一帧要多久（秒）：说给它、等它画、交回来，几帧 */
        const val LAG = 0.05

        /** 页面留着最近几帧（assets/term/term.js 的 KEEP） */
        const val PAGE_KEEP = 12
    }
}
