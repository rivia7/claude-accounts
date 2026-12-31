package com.cca.remote

import com.cca.remote.kit.ScreenPanel
import com.cca.remote.kit.Span
import com.cca.remote.model.DragPace
import com.cca.remote.ui.ScreenText
import com.cca.remote.ui.ScrollTarget
import com.cca.remote.ui.TermRoll
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 手指按着的是屏幕上自己滚的一块（:kit 的 ScreenPanel，TermRoll 的 decide；docs/dev/android.md「终端」）：假的程序画着 Claude Code 2.1.358
 * 那样的一屏（/btw、评审的窗口、全屏界面里停靠在右边的窗口），假的页面照 assets/term/term.js 交字，一帧一帧地走（每秒 120 帧）。认不认得准、
 * 发的节奏在 :kit 的对照测试里
 */
class PanelRollTest {
    /** 普通屏幕上的 /btw（一下方向键翻 3 行）、评审的窗口（一下翻几行写在键里），全屏界面里停靠在右边的窗口（开着鼠标上报的滚轮） */
    private enum class Look { Btw, Window, Docked }

    /**
     * 假的程序和假的页面：程序收到方向键、滚轮 LAG 秒以后翻、重画；页面每画好一帧交来那一帧。elsewhere：会话照电脑排着（刚在那儿打过字），
     * 这边的头一下键到了才换成手机的大小，再过 LAG 秒程序才照新的大小画好
     */
    private class Fake(private val look: Look, private var elsewhere: Boolean = false) : TermRoll.Host {
        override var target = if (look == Look.Docked) ScrollTarget.Wheel else ScrollTarget.Native
        override var tool: String? = "claude"
        private var cols = if (look == Look.Docked || elsewhere) 100 else 44
        override val grid: Pair<Int, Int> get() = cols to ROWS
        override val cell = 17.0
        val roll = TermRoll(this, DragPace())
        var now = 0.0
        val told = ArrayList<String>()

        /** 发了几次、每次几下（键另记是哪一种、什么时候发的）；滚轮报在第几行、第几列 */
        val keys = ArrayList<Int>()
        val kinds = HashSet<ScreenPanel.Means>()
        val sentAt = ArrayList<Double>()
        val wheels = ArrayList<Int>()
        val points = ArrayList<Pair<Int, Int>>()

        /** 那一块往回翻了几行；关掉了（下面换成输入框）；终端停在最新那一屏 */
        var back = 0
        var closed = false
        var newest = true

        /** 说了开始以后页面过多久交来那一帧 */
        var firstDelay = DT
        private var epoch = 0
        private var frame = 0

        /** 页面照自己的回滚开始的、还没定（r 第几次 2）；翻到了第几行、画到了第几次 */
        private var local = false
        private var asks = false
        private var at = 0
        private var filled = 0
        private var drawAt = Double.NaN

        /** 换了大小、程序还没照新的大小画好（到这时画好；NaN：没在等）：屏幕上哪一块都认不出来 */
        private var messy = Double.NaN
        private val coming = ArrayList<Pair<Double, Int>>()

        override fun cellAt(x: Float, y: Float): Pair<Int, Int> = y.toInt().coerceIn(0, ROWS - 1) to x.toInt().coerceIn(0, cols - 1)

        override fun tell(s: String) {
            for (one in if (s.startsWith("z")) s.substring(1).split('\n') else listOf(s)) {
                told.add(one)
                val a = one.substring(1).trim().split(' ')
                when (one[0]) {
                    'r' -> {
                        epoch = a[0].toInt()
                        local = epoch > 0 && a.size > 1
                        asks = local && a[1] == "2"
                        at = 0
                        filled = 0
                        if (epoch > 0) drawAt = now + firstDelay
                    }
                    'i' -> local = false
                    'j' -> {
                        asks = false
                        at = a[0].toInt().coerceIn(0, HISTORY)
                        filled = a[1].toInt()
                        drawAt = now + DT
                    }
                    'e' -> epoch = 0
                }
            }
        }

        private fun sent(n: Int) {
            coming.add(now + LAG to n)
        }

        override fun keys(n: Int, means: ScreenPanel.Means) {
            keys.add(n)
            kinds.add(means)
            sentAt.add(now)
            sent(if (look == Look.Btw) n * 3 else n)
        }

        override fun wheel(n: Int, row: Int, col: Int) {
            wheels.add(n)
            points.add(row to col)
            sent(n)
        }

        override fun frames(on: Boolean) {}

        /** 屏幕上的字（停靠着的窗口的那条竖线前面隔着一个制表符） */
        private fun screen(): List<String> {
            val up = MOST - back
            return when {
                !messy.isNaN() -> List(ROWS) { "mess $it" }
                closed -> List(ROWS - PROMPT.size) { "talk $it" } + PROMPT
                look == Look.Btw -> listOf("", "❯ /btw what is the list", "", "  /btw what is the list", "") +
                    List(15) { "    - SIDE line ${up + it}" } + listOf("", "  ↑/↓ to scroll · c to copy · f to fork · esc to close", "", "")
                look == Look.Window -> {
                    val inner = listOf("↑↓ 翻看 · Esc 关上 · gpt", "") + List(6) { "- finding ${up + it}" } + listOf("↑ $up more", "", "ask: ...")
                    listOf("⏺ ok, done.", "", "", "╭" + "─".repeat(40) + "✕─╮") + inner.map { "│ " + it.padEnd(40) + " │" } +
                        listOf("╰" + "─".repeat(42) + "╯", "") + PROMPT
                }
                else -> List(ROWS) { r ->
                    val right = when (r) {
                        0 -> "│" + " ".repeat(38) + "✕"
                        in 1..14 -> "│- finding ${up + r}"
                        15 -> "│↑ $up more"
                        16 -> "│ask: ..."
                        else -> ""
                    }
                    (if (r < 17) "talk $r" else PROMPT[r - 17]).padEnd(60) + "\t" + right
                }
            }
        }

        private fun draw() {
            if (epoch == 0) return
            frame += 1
            val text = ScreenText(screen(), if (look == Look.Docked) ScreenPanel.Bar(60, 17) else null)
            if (local) {
                val lo = if (newest) 0 else -5
                roll.drewLocal(epoch, frame, 0.2, at, lo, HISTORY, filled, if (asks) text else ScreenText(emptyList()))
            } else {
                roll.drew(epoch, frame, text, 0.2, newest)
            }
        }

        fun step() {
            now += DT
            val due = coming.filter { it.first <= now }
            coming.removeAll(due)
            // 评审的窗口：几下一起到的一下都不算
            if (!closed && (look != Look.Window || due.size == 1)) for ((_, n) in due) back = (back + n).coerceIn(0, MOST)
            if (elsewhere && due.isNotEmpty()) {
                elsewhere = false
                cols = 44
                messy = now + LAG
            } else if (now >= messy) {
                messy = Double.NaN
                drawAt = now
            }
            if (due.isNotEmpty() || now >= drawAt) {
                drawAt = Double.NaN
                draw()
            }
            roll.tick(now, DT)
        }

        /** 屏幕上变了（那一块关了） */
        fun close() {
            closed = true
            drawAt = now
        }

        fun run(seconds: Double = 10.0): String {
            val before = roll.rolled
            val end = now + seconds
            while (now < end) {
                step()
                val got = roll.rolled
                if (got !== before && got != null) return got
            }
            throw AssertionError("没停：" + told.takeLast(5))
        }

        /** 当成手指按在第 row 行、第 col 列往下拖 12 行（0.5 秒），松手时每秒还走 30 行；停稳了交出结果 */
        fun swipe(row: Int, col: Int): String {
            var said: String? = null
            roll.testSwipe(12.0, 0.5, 30.0, col + 0.5f, row + 0.5f, now, {}, { said = it })
            val rolled = run()
            assertEquals(rolled, said)
            return rolled
        }
    }

    private fun num(rolled: String, word: String): Double {
        val w = rolled.split(' ')
        return w[w.indexOf(word) + 1].toDouble()
    }

    /** 停稳了：翻的是那一块（往回翻了 back 行，和 App 认的、松手停的那一行一样），盖着的撤了，没动 xterm.js 自己的回滚，画面没往回退 */
    private fun settled(f: Fake, rolled: String, from: Int, told: List<String>) {
        val n = rolled.substringBefore(' ').toInt()
        assertEquals(rolled, f.back - from, n)
        assertEquals(rolled, n.toDouble(), num(rolled, "rest"), 0.0)
        assertTrue(rolled, n >= 12 && num(rolled, "veil") > 0 && num(rolled, "back") <= 0.25)
        assertEquals(listOf("u", "r0"), told.takeLast(2))
        assertFalse(told.toString(), told.any { it.startsWith("j") || it.startsWith("e") })
    }

    @Test
    fun theSideQuestionTakesArrowKeys() {
        // 普通屏幕上的 /btw：页面交来按下时的那一帧才知道拖的是它（r 第几次 2 → i）。头一格先发一下看看翻几行，学到 3 行再接着发；停在停得住的
        // 那一行。第二次认得它：一按下就盖上、照上次学的一格 3 行发
        val f = Fake(Look.Btw)
        val first = f.swipe(10, 5)
        assertEquals(listOf("r1 2", "i"), f.told.take(2))
        assertTrue(f.keys.toString(), f.keys.first() == 1 && f.keys.all { it in -2..2 } && f.back % 3 == 0)
        assertTrue(f.kinds == setOf(ScreenPanel.Means.Shifted) && f.wheels.isEmpty())
        settled(f, first, 0, f.told)
        val from = f.back
        val told = f.told.size
        val second = f.swipe(10, 5)
        val said = f.told.subList(told, f.told.size)
        assertEquals("r2 2", said[0])
        assertTrue(said.toString(), said[1] == "i" && said[2].startsWith("g{\"r\":[5,20]"))
        settled(f, second, from, said)
    }

    @Test
    fun theReviewWindowTakesOneKeyAtATime() {
        // 普通屏幕上评审的窗口：一下翻几行写在键里（最多 6 行：那一块露着 8 行），上一下传回来了才发下一下
        val f = Fake(Look.Window)
        val rolled = f.swipe(8, 20)
        assertTrue(f.kinds == setOf(ScreenPanel.Means.Strides) && f.wheels.isEmpty())
        assertTrue(f.keys.toString(), f.keys.all { it in -6..6 } && f.keys.any { it > 3 })
        assertTrue(f.sentAt.toString(), f.sentAt.zipWithNext().all { (a, b) -> b - a >= LAG - 1e-9 })
        settled(f, rolled, 0, f.told)
    }

    @Test
    fun outsideTheWindowIsTheScrollback() {
        // 手指按在窗口上面的对话上、终端翻上去了、发不了键：拖的是 xterm.js 自己的回滚
        for (how in 0..2) {
            val f = Fake(Look.Window)
            if (how == 1) f.newest = false
            if (how == 2) f.tool = null
            assertTrue(f.roll.began(5f, if (how == 0) 1f else 8f, f.now))
            repeat(40) {
                f.roll.dragged(0.25, 5f, 20f, f.now)
                f.step()
            }
            f.roll.lifted(0.0, false, f.now)
            val rolled = f.run()
            assertEquals(rolled, "10", rolled.substringBefore(' '))
            assertEquals(if (how == 2) "r1 1" else "r1 2", f.told.first())
            assertTrue(f.told.toString(), f.told.any { it.startsWith("j") } && f.told.last() == "e10" && "i" !in f.told)
            assertTrue(f.keys.isEmpty() && f.wheels.isEmpty())
        }
    }

    @Test
    fun theDockedWindowOnlyItsColumns() {
        // 全屏界面里停靠在右边的窗口：滚轮报在它里面（手指拖出去了也是），只盖它那几列、挪的那几行；左边的对话是另一块
        val f = Fake(Look.Docked)
        val rolled = f.swipe(6, 80)
        assertEquals("r1", f.told.first())
        assertTrue(f.wheels.isNotEmpty() && f.keys.isEmpty() && f.points.all { it == 6 to 80 })
        val covers = f.told.filter { it.startsWith("g{") }
        assertTrue(covers.toString(), covers.isNotEmpty() && covers.all { it.startsWith("g{\"r\":[1,15],\"c\":[61,100],\"d\":[") })
        settled(f, rolled, 0, f.told)
        assertTrue(f.roll.began(80f, 6f, f.now))
        repeat(30) {
            f.roll.dragged(0.3, 10f, 22f, f.now)
            f.step()
        }
        f.roll.lifted(0.0, false, f.now)
        f.run()
        assertEquals("拖到了窗口下面、左边的对话上：报在它里面最近的那一格", 16 to 61, f.points.last())
        val t = ScreenText(listOf("对话 5 \t│- finding  ", "\t│", "  \t"), ScreenPanel.Bar(7, 2))
        assertEquals(listOf("对话 5 │- finding", "│", ""), t.rows)
        assertEquals(listOf("对话 5", "", ""), t.within(Span(0, 7)))
        assertEquals(listOf("- finding", "", ""), t.within(Span(8, 20)))
        assertEquals("程序写在行尾的空格也去掉", listOf("╭──✕─╮", ""), ScreenText(listOf("╭──✕─╮   ", "   ")).rows)
    }

    @Test
    fun theRollEndsWhenThePanelCloses() {
        // 拖着的时候 /btw 关了（下面换成了输入框）：一下都不再发，到此为止；手指还按着的只接着认那一块，不改去翻回滚。下一次拖起来才是回滚
        val f = Fake(Look.Btw)
        assertTrue(f.roll.began(5f, 10f, f.now))
        repeat(60) {
            f.roll.dragged(0.2, 5f, 12f, f.now)
            f.step()
        }
        assertTrue(f.keys.isNotEmpty())
        f.close()
        f.step()
        val sent = f.keys.size
        repeat(60) {
            f.roll.dragged(0.2, 5f, 14f, f.now)
            f.step()
        }
        f.roll.lifted(0.0, false, f.now)
        repeat(10) { f.step() }
        assertTrue(f.told.toString(), "r0" in f.told && "r2 2" in f.told && f.told.count { it == "i" } == 1)
        assertTrue(f.told.toString(), f.told.last() == "e" && f.told.none { it.startsWith("j") })
        assertTrue(f.roll.began(5f, 10f, f.now))
        repeat(40) {
            f.roll.dragged(0.25, 5f, 20f, f.now)
            f.step()
        }
        f.roll.lifted(0.0, false, f.now)
        assertEquals("10", f.run().substringBefore(' '))
        assertTrue(f.told.toString(), f.told.last() == "e10" && f.told.any { it.startsWith("j") })
        assertEquals(sent, f.keys.size)
    }

    @Test
    fun theRollGoesOnAfterTheSizeChanges() {
        // 会话照电脑排着：头一下键让它换成手机的大小，这一次拖动停了。照新的大小画好以前认不出那一块，手指还按着的也不改去翻回滚；画好了接着
        // 拖那一块，松手停在那头翻到的那一行
        for (look in listOf(Look.Btw, Look.Window)) {
            val f = Fake(look, elsewhere = true)
            assertTrue(f.roll.began(5f, 10f, f.now))
            repeat(80) {
                f.roll.dragged(0.2, 5f, 10f, f.now)
                f.step()
            }
            val told = f.told.toString()
            assertTrue(told, "r0" in f.told && "e" in f.told && f.told.count { it == "i" } == 2 && f.told.none { it.startsWith("j") })
            f.roll.lifted(0.0, false, f.now)
            val rolled = f.run()
            assertEquals(rolled, num(rolled, "rest"), rolled.substringBefore(' ').toDouble(), 0.0)
            assertTrue(rolled + " " + f.back, rolled.substringBefore(' ').toInt() in 6 until f.back && num(rolled, "back") <= 0.25)
            assertEquals(listOf("u", "r0"), f.told.takeLast(2))
        }
    }

    @Test
    fun typingEndsTheRoll() {
        // 滑着的时候打了字（也许是关掉它的 Esc）：到此为止，不再发
        val f = Fake(Look.Btw)
        f.roll.testSwipe(12.0, 0.5, 30.0, 5f, 10f, f.now, {}, {})
        repeat(70) { f.step() }
        assertTrue(f.keys.isNotEmpty())
        val sent = f.keys.size
        f.roll.typed()
        assertEquals(listOf("u", "r0"), f.told.takeLast(2))
        repeat(60) { f.step() }
        assertEquals(sent, f.keys.size)
    }

    @Test
    fun aShortDragBeforeThePageAnswers() {
        // 页面还没交来按下时的那一帧手指就松开了：等它来了再定，停在离手指最近的、停得住的那一行（拖了 4 行，一格 3 行）
        val f = Fake(Look.Btw)
        f.firstDelay = 0.4
        assertTrue(f.roll.began(5f, 10f, f.now))
        repeat(4) {
            f.roll.dragged(1.0, 5f, 11f, f.now)
            f.step()
        }
        f.roll.lifted(0.0, false, f.now)
        val rolled = f.run()
        assertEquals(rolled, "3", rolled.substringBefore(' '))
        assertEquals(3, f.back)
        assertFalse(f.told.toString(), f.told.any { it.startsWith("j") || it.startsWith("e") })
    }

    private companion object {
        const val ROWS = 24
        const val DT = 1.0 / 120

        /** 发出去到程序重画、页面画好（秒） */
        const val LAG = 0.05

        /** 那一块最多往回翻几行；xterm.js 自己的回滚有几行 */
        const val MOST = 60
        const val HISTORY = 200
        val PROMPT = listOf("", "─".repeat(44), "❯", "─".repeat(44), "  ⏵⏵ auto mode on · ← for agents", " ".repeat(24) + "◐ medium · /effort", "")
    }
}
