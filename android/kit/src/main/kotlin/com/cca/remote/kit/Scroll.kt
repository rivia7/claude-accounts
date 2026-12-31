// 手指拖动终端、会话里的程序自己翻页时（Claude Code 的全屏界面收滚轮，less、man 收方向键）怎么做得像手机上的列表一样跟手（Scroll.swift，
// 一行对一行地照着写的）。手机这头只能发滚轮、方向键，翻了几行要等那头重画、画面传回来才知道（隔着网络，几十到几百毫秒）。
// 这几样不碰界面（guest 的 KitTests 和 Swift 的同一套对照）：
// - ScreenPanel：手指按着的是不是屏幕上自己滚的一块（普通屏幕上的 /btw、评审的窗口、Codex 翻着看的几屏，全屏界面里只占一块的窗口），
//   拿什么滚它（方向键、滚轮）
// - ScreenShift：两帧之间是不是有一块连着的行整块挪了几行（翻页），挪的是屏幕上的哪几行（顶上、底下不动的不算）
// - WheelPacer：什么时候发几格。Claude Code 隔得近的滚轮会加速，所以每 50 毫秒最多发一次、一次最多 3 格；
//   照手指的速度和来回提前多要（画面传回来时手指已经又走了一个多来回）；松手停在手指停下的那一行，多要了的退回来
//   （一个来回里能发几次就发几次）；传回来的少了（被吞了一格）马上再要，晚到的照那头自己挪的算；那头没照着翻（到顶、到底了）
//   就当它停在那儿。一下方向键翻几行的（Claude Code 的 /btw 是 3 行）照传回来的学着算
// - ScrollTape：传回来的几帧拼成的一条（按行号记着每一截是哪几行），App 照它摆图
// - ScrollFollow：盖在会挪的那几行上的那一层每一帧摆在哪：一直跟着手指走，还有几行在路上时先走过去（没到的几行露出终端的底色，
//   到了补上）；拼出来的那一条到头了、那头翻不动了就像列表拉过头那样只再走一小段，用弹簧收回来；松手以后停在整行上
// - FramePacer：盖着的那一层每秒走几帧：屏幕最高，主线程跟不上时降到稳定的 60；DragStats：上一次拖动的几个数（「显示拖动统计」）
// 为什么这样做、Claude Code 实测的数见 docs/dev/ios.md「滚动」
package com.cca.remote.kit

import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

/**
 * 一段连着的行（Swift 的 Range<Int>：lowerBound..<upperBound，不含 upperBound）。和 Swift 一样：倒着的造不出来，空的和谁都不重叠，
 * 只挨着的也不算重叠（Kotlin 的 IntRange 空的都相等，这里 5..<5 和 3..<3 不一样）
 */
data class Span(val lowerBound: Int, val upperBound: Int) {
    init {
        require(lowerBound <= upperBound) { "${lowerBound}..<${upperBound}" }
    }

    val count: Int get() = upperBound - lowerBound
    val isEmpty: Boolean get() = lowerBound == upperBound

    /** 里面的每一行 */
    val indices: IntRange get() = lowerBound until upperBound

    /** 有一行是两段都有的（Swift 的 overlaps） */
    fun overlaps(other: Span): Boolean =
        !(other.upperBound <= lowerBound || upperBound <= other.lowerBound || isEmpty || other.isEmpty)

    override fun toString(): String = "${lowerBound}..<${upperBound}"
}

private fun Span.moved(by: Int): Span = Span(lowerBound + by, upperBound + by)

/**
 * 屏幕上自己滚的一块，手指按在它上面拖的是它，按在别处的照旧。两种：
 * - 普通屏幕（会话的输出都在终端的回滚里，拖着动的是回滚，不开鼠标上报）上的面板：Claude Code 的 /btw、有边框的窗口（评审的窗口），
 *   Antigravity 的 /btw，Codex 翻着看的几屏（记录、/diff）。要替手指发它认的键它才滚
 * - Claude Code 全屏界面里只占一块的：滚轮照样按手指的位置发，只是先说好在挪的是哪一块——不到屏幕四成的、停靠在一边的，
 *   照整个屏幕看认不出挪了几行（ScreenWatch）
 *
 * 照屏幕上的字认，宁可认不出来（照旧拖回滚）也不认错：方向键会发到输入框里，翻出以前说过的话
 */
data class ScreenPanel(
    val means: Means,
    /** 会挪的都在这几行里（屏幕上的行；不挪的标题、提示不一定都去掉了，挪的到底是哪几行还是 ScreenWatch 认） */
    val rows: Span,
    /** 只占一边的（停靠着的窗口、它左边的那一半）从哪一列到哪一列 */
    val cols: Span? = null,
    /**
     * 它自己写着上面还有几行没露出来（评审的窗口「↑ 45 more」，Antigravity 的 /btw「(52-80 of 80)」）：两帧一减就是挪了几行，
     * 窗口再小、一下挪得再多也认得出（ScreenWatch.see）
     */
    val above: Int? = null,
) {
    /** 拿什么滚它 */
    enum class Means {
        /** 方向键（Codex、Antigravity 只认不带修饰的），一下翻几行各是各的 */
        Keys,

        /**
         * 带 ⇧ 的方向键：Claude Code 的 /btw 照样翻。那一块刚好关了、落到输入框里的，不带修饰的会把写了一半的话换成上一句，带着的
         * 什么都不做
         */
        Shifted,

        /** 一下翻几行写在修饰里的键（stride），一次只一下：评审的窗口，cca 的 mod 照它翻 */
        Strides,

        /** 滚轮，程序开着鼠标上报（全屏界面）：照程序要的写法 */
        Mouse,
    }

    /** 从屏幕第 0 行起连着往下 rows 行的一条竖线，在第 col 列：停靠在右边的窗口和左边那一半的界线 */
    data class Bar(val col: Int, val rows: Int) {
        companion object {
            /** 不到这么多行的不算 */
            const val least = 8

            /** 找那条竖线（没有是 null）：最右边的那一条（窗口的第 0 行只有 ✕，左边的回答里也许有顶到第 0 行的表格）。cell：第几行第几列的那个字 */
            fun find(rows: Int, cols: Int, cell: (row: Int, col: Int) -> Char?): Bar? {
                if (rows < least) return null
                for (c in cols - 2 downTo 1) {
                    if (cell(0, c) != '│') continue
                    var n = 1
                    while (n < rows && cell(n, c) == '│') n += 1
                    if (n >= least) return Bar(c, n)
                }
                return null
            }
        }
    }

    /** 还是那一块（翻到哪了不算；Swift 的 same(as:)） */
    fun same(o: ScreenPanel?): Boolean = o != null && o.means == means && o.rows == rows && o.cols == cols

    /** 滚轮报在哪一格（第几行、第几列）：手指拖出了这一块也还报在它里面（Claude Code 按位置认滚的是哪一块） */
    fun inside(row: Int, col: Int): Pair<Int, Int> {
        val left = cols?.lowerBound ?: 0
        val right = cols?.upperBound ?: Int.MAX_VALUE
        return min(max(row, rows.lowerBound), rows.upperBound - 1) to min(max(col, left), right - 1)
    }

    /**
     * 一次最多几格、没见到的最多几行（WheelPacer 的 burst、cap）：几下攒在一帧里到，挪过去留在这一块里的不到两三行就认不出来了；
     * 自己写着翻到哪了的认得出，挪得比这一块还多时拼出来的那一条也断开了（减掉的是标题那一两行）
     */
    fun burst(usual: Int): Int = if (means == Means.Strides) min(usual, cap) else max(1, min(usual, rows.count / 2))

    val cap: Int get() = max(1, rows.count - if (above == null) 5 else 2)

    companion object {
        /** 三种工具说「能滚」的那句提示，都是这么开头 */
        private const val HINT = "↑/↓ to scroll"

        /** 评审的窗口头一行这么开头（cca 的 mod 写的，register.tsx 的 pane）：Strides 只有它收，别的 mod 的窗口、旧版 cca 开的都不收 */
        private const val OURS = "↑↓ 翻看"

        /** 停靠着的窗口才要找竖线：Claude Code 的全屏界面，第 0 行最右边是它的 ✕ */
        fun wantsBar(tool: String, mouse: Boolean, first: String): Boolean = tool == "claude" && mouse && first.endsWith("✕")

        /**
         * 手指按在第 row 行、第 col 列时拖的是哪一块（null：不是哪一块，照旧）。rows：屏幕上每一行的字（行尾的空白去掉，停在最新那一屏），
         * cols：几列，mouse：程序开着鼠标上报，bar：wantsBar 时找到的竖线
         */
        fun find(tool: String, rows: List<String>, cols: Int, mouse: Boolean, bar: Bar? = null, row: Int, col: Int): ScreenPanel? {
            if (row !in rows.indices) return null
            return when (tool) {
                "claude" -> {
                    if (bar != null && wantsBar(tool, mouse, rows[0]) && row < bar.rows && bar.col < cols) {
                        docked(rows, cols, bar, col)
                    } else {
                        aside(rows, mouse, row) ?: framed(rows, mouse, row)
                    }
                }
                "codex" -> if (mouse) null else pager(rows)
                "agy" -> if (mouse) null else barred(rows, row)
                else -> null
            }
        }

        /** Claude Code 停靠在右边的窗口（bar 右边）、它左边的那一半（对话） */
        private fun docked(rows: List<String>, cols: Int, bar: Bar, col: Int): ScreenPanel {
            if (col < bar.col) return ScreenPanel(Means.Mouse, Span(0, bar.rows), Span(0, bar.col))
            val more = rows.take(bar.rows).map { it.substring(max(0, it.lastIndexOf('│'))) }.lastOrNull { isMore(it) }
            return ScreenPanel(Means.Mouse, Span(0, bar.rows), Span(bar.col + 1, cols), more?.let { unseen(it) })
        }

        /**
         * Claude Code 的 /btw：提示是屏幕上最后有字的一行（窄的折成两三行），下面没有输入框、状态栏；上面有「/btw 问的话」那一行。
         * 会话的回答里写着这句提示的，下面总还有输入框。全屏界面里它上面有一条 ▔▔▔，线上面的是对话
         */
        private fun aside(rows: List<String>, mouse: Boolean, row: Int): ScreenPanel? {
            val last = rows.indexOfLast { it.isNotEmpty() }
            val at = (max(0, last - 2)..last).firstOrNull { bare(rows[it]).startsWith(HINT) } ?: return null
            if (!rows.subList(at, last + 1).joinToString(" ") { bare(it) }.contains("esc to ")) return null
            val title = rows.subList(0, at).indexOfLast { bare(it).startsWith("/btw") } // 没有是 -1
            if (mouse) {
                if (title <= 0 || rows[title - 1].isEmpty() || !rows[title - 1].all { it == '▔' }) return null
                return ScreenPanel(Means.Mouse, if (row >= title - 1) Span(title + 1, at) else Span(0, title - 1))
            }
            return if (row < title) null else ScreenPanel(Means.Shifted, Span(title + 1, at))
        }

        /**
         * Claude Code 里有边框的窗口（mod 的，评审的窗口就是）：头一行 ╭──✕─╮，中间每一行 │ 开头 │ 结尾，最后一行 ╰──╯。装不下、能滚的
         * 里面有一行写着「↑ 45 more · ↓ 19 more」：没有的、不是评审的在普通屏幕上照旧拖回滚
         */
        private fun framed(rows: List<String>, mouse: Boolean, row: Int): ScreenPanel? {
            val top = rows.indexOfLast { it.startsWith("╭") && it.endsWith("╮") && it.contains("✕") }
            if (top < 0) return null
            val bottom = (top + 1 until rows.size).firstOrNull { !(rows[it].startsWith("│") && rows[it].endsWith("│")) } ?: return null
            if (!rows[bottom].startsWith("╰") || !rows[bottom].endsWith("╯")) return null
            val more = (top + 1 until bottom).lastOrNull { isMore(rows[it]) }
            val up = more?.let { unseen(rows[it]) }
            if (mouse) {
                if (row > bottom) return null
                if (row < top) return ScreenPanel(Means.Mouse, Span(0, top))
                return ScreenPanel(Means.Mouse, Span(top + 1, more ?: bottom), above = up)
            }
            if (more == null || row < top || row > bottom || !bare(rows[top + 1].filter { it != '│' }).startsWith(OURS)) return null
            return ScreenPanel(Means.Strides, Span(top + 1, more), above = up)
        }

        /** 「│ ↑ 45 more · ↓ 19 more │」：上面、下面还有几行没露出来 */
        fun isMore(row: String): Boolean {
            val parts = bare(row.filter { it != '│' }).split(" · ")
            return parts.size <= 2 && parts.all { p ->
                val w = words(p)
                w.size == 3 && (w[0] == "↑" || w[0] == "↓") && w[1].any { it.isDigit() } && w[2] == "more"
            }
        }

        /** isMore 的那一行里上面还有几行（只写了下面的是 0；数字认不出是 null；Swift 的 above） */
        private fun unseen(row: String): Int? {
            val w = words(row)
            val i = w.indexOfFirst { it.endsWith("↑") }
            if (i < 0 || i + 1 >= w.size) return 0
            return w[i + 1].filter { it != ',' }.toIntOrNull()
        }

        /** Codex 翻着看的几屏（记录、/diff、要你同意的改动）：第 0 行是隔开写的大写字母「/ T R A N S C R I P T / / /」 */
        private fun pager(rows: List<String>): ScreenPanel? {
            val marks = words(rows[0])
            if (rows.size < 6 || marks.size < 6 || marks.first() != "/" || marks.last() != "/" || !marks.all { it.length == 1 }) return null
            if (marks.count { it[0] in 'A'..'Z' } < 3) return null
            return ScreenPanel(Means.Keys, Span(1, rows.size))
        }

        /** Antigravity 的 /btw（展开了的）：左边一条粗线「 ┃ 」，最后一两行是提示「↑/↓ to scroll (1-29 of 80)」，紧接着就是输入框的那条横线 */
        private fun barred(rows: List<String>, row: Int): ScreenPanel? {
            fun inside(r: String): Boolean = r.startsWith(" ┃")
            val at = rows.indexOfLast { inside(it) && bare(it.drop(2)).startsWith("$HINT (") }
            if (at < 0) return null
            var top = at
            var end = at
            while (end + 1 < rows.size && inside(rows[end + 1])) end += 1
            while (top > 0 && inside(rows[top - 1])) top -= 1
            if (end - at > 2 || end + 1 >= rows.size || rows[end + 1].length < 10 || !rows[end + 1].all { it == '─' }) return null
            if (row < top || row > end) return null
            // 「(52-80 of 80)」：露出来的头一行是第 52 行
            val first = rows[at].substringAfterLast("$HINT (").takeWhile { it.isDigit() }
            return ScreenPanel(Means.Keys, Span(top, at), above = first.toIntOrNull()?.let { it - 1 })
        }

        private fun bare(s: String): String = s.trim()

        /** 空格隔开的几个（空的不算：Swift 的 split） */
        private fun words(s: String): List<String> = s.split(' ').filter { it.isNotEmpty() }

        /** 屏幕上的一行在这里认的样子：没写过的格子（SwiftTerm 给的是 NUL，xterm.js 给的本来就是空格）当空格，行尾的空白去掉 */
        fun plain(row: String): String = row.trimEnd(' ', '\u0000').replace('\u0000', ' ')

        /** Strides 一下最多几行 */
        const val stride = 14

        /** n 下键（往上、往回看是正；Strides 是一下翻 n 行）照 means 怎么写。app：程序要 ESC O A 那一种。滚轮不归这里 */
        fun bytes(n: Int, means: Means, app: Boolean): ByteArray {
            val way = if (n > 0) "A" else "B"
            val count = abs(n)
            val rows = min(count, stride)
            return utf8(
                when (means) {
                    Means.Keys -> ("\u001b" + (if (app) "O" else "[") + way).repeat(count)
                    Means.Shifted -> "\u001b[1;2$way".repeat(count)
                    // 修饰（⇧ 1、⌥ 2、⌃ 4）加起来是几行，写的时候再加 1；多于 7 行的换成 F7（往上）、F8，各算 7 行。落到别处的（窗口刚好关了、
                    // 换成了授权的提问）什么都不做
                    Means.Strides -> when {
                        rows == 0 -> ""
                        rows > 7 -> "\u001b[${if (n > 0) 18 else 19};${rows - 6}~"
                        else -> "\u001b[1;${rows + 1}$way"
                    }
                    Means.Mouse -> ""
                },
            )
        }
    }
}

/**
 * 两帧之间一块连着的行整块往下挪了 k 行（k 是负的：往上挪），挪完在屏幕上是第 top..<bottom 行：往下挪的最上面 k 行、
 * 往上挪的最下面 -k 行是新露出来的。顶上、底下不动的那几行（Claude Code 的输入框、往回翻时顶上那一行提问、
 * 「Jump to bottom」那一行）不在里面
 */
data class ScreenShift(val k: Int, val top: Int, val bottom: Int) {
    val region: Span get() = Span(top, bottom)

    companion object {
        /**
         * old、new：两帧每一行的字（行尾的空白去掉）。挪过的那一块里，有字、挪过以后对得上、原地却对不上的行（证据）
         * 不到 least 行的不算：空行、一样的几行到处都对得上，看不出挪没挪。对得上的不止一种挪法时取证据多的，再取挪动的那一块大的、
         * 挪得少的
         */
        fun find(old: List<String>, new: List<String>, least: Int = 3): ScreenShift? {
            val n = min(old.size, new.size)
            if (n <= least) return null
            fun same(i: Int, j: Int): Boolean = new[i] == old[j]
            var bk = 0
            var ba = 0
            var bb = 0
            var bp = -1
            fun consider(k: Int, a: Int, b: Int, proof: Int) {
                // Swift 比的是元组 (proof, b - a, -abs(k))：照字典序，大了才换（一样的留先来的）
                val better = bp < 0 || when {
                    proof != bp -> proof > bp
                    b - a != bb - ba -> b - a > bb - ba
                    else -> -abs(k) > -abs(bk)
                }
                if (better) {
                    bk = k
                    ba = a
                    bb = b
                    bp = proof
                }
            }
            for (k in -(n - least)..(n - least)) {
                if (k == 0) continue
                // new[i] 和 old[i - k] 对得上的连着的几段
                val lo = max(0, k)
                val hi = min(n, n + k)
                var start = -1
                var proof = 0
                for (i in lo..hi) {
                    if (i < hi && same(i, i - k)) {
                        if (start < 0) {
                            start = i
                            proof = 0
                        }
                        if (new[i].isNotEmpty() && !same(i, i)) proof += 1
                    } else if (start >= 0) {
                        consider(k, start, i, proof)
                        start = -1
                    }
                }
            }
            if (bp < least) return null
            return if (bk > 0) ScreenShift(bk, ba - bk, bb) else ScreenShift(bk, ba, bb - bk)
        }
    }
}

/**
 * 一帧一帧地看：和认过的上一帧比，是整块挪了（翻页）、没挪（原地改了几行也算），还是认不出来。认不出来的多半是画了一半的一帧
 * （一帧分几次传过来，先画了前一半：上面挪了、下面还没动），不拿它当上一帧，等下一帧；接连几帧都认不出来是整屏换了
 * （或者一下挪得太多），从这一帧起重新认。拖的是屏幕上的一块（ScreenPanel）时只看那一块的几行，也看着它还在不在（gone）。
 * rows：屏幕上每一行的字（只占一边的一块：只给它那几列的），region：上一次认出来的挪动的那一块（屏幕上的行）
 */
class ScreenWatch(
    rows: List<String>,
    region: Span? = null,
    /** 只看屏幕上的这一块；null 是整个屏幕 */
    val panel: ScreenPanel? = null,
) {
    sealed class Seen {
        data class Moved(val shift: ScreenShift) : Seen()

        data object Same : Seen()

        data object Unsure : Seen()

        data object Lost : Seen()
    }

    /** 认过的上一帧（只看一块的是那一块的几行；Swift 的数组是值：这里拷一份，传进来的列表以后改了也不碍事） */
    var rows: List<String> = own(rows, panel)
        private set

    /** 挪动的那一块（rows 里的第几行）：认出来过一次才有 */
    private var found: Span? = region?.let { r ->
        val top = panel?.rows?.lowerBound ?: 0
        if (r.lowerBound >= top && r.upperBound - top <= this.rows.size && r.count >= 4) r.moved(-top) else null
    }

    /** 刚看的这一帧有好几行（stir）变了，可认不出是整块挪了（WheelPacer.stirred） */
    var stirred = false
        private set

    /** 那一块从什么时候起不在了（也许只是画了一半）；已经换了地方的是负无穷 */
    private var away: Double? = null

    /** 上一帧它自己写着上面还有几行（ScreenPanel.above） */
    private var above: Int? = panel?.above
    private var misses = 0

    /** 挪动的那一块（屏幕上的行） */
    val region: Span? get() = found?.moved(panel?.rows?.lowerBound ?: 0)

    /** 刚看的这一帧里那一块不在（画了一半、关了、换了地方）：先别往里发 */
    val missing: Boolean get() = away != null

    /** 那一块没了：这一次拖动到此为止（手指还按着的照新的画面重新认） */
    fun gone(now: Double): Boolean {
        val a = away ?: return false
        return now - a > patience
    }

    /** 画好了一帧：all 是屏幕上每一行的字（同上），now 是这一帧里照同一个地方认出来的那一块（看整个屏幕的不用给），at 是几点（秒） */
    fun see(all: List<String>, now: ScreenPanel? = null, at: Double = 0.0): Seen {
        stirred = false
        val mine = panel
        if (mine != null) {
            if (!mine.same(now)) {
                away = if (now == null) away ?: at else Double.NEGATIVE_INFINITY
                return Seen.Unsure
            }
            away = null
        }
        val seen = compare(own(all, mine), now?.above)
        val top = mine?.rows?.lowerBound ?: 0
        if (seen !is Seen.Moved || top == 0) return seen
        return Seen.Moved(ScreenShift(seen.shift.k, seen.shift.top + top, seen.shift.bottom + top))
    }

    /** above：这一帧它自己写着上面还有几行（ScreenPanel.above；没写是 null） */
    private fun compare(new: List<String>, above: Int?): Seen {
        if (new.size != rows.size) return Seen.Lost
        // 那头自己写着翻到哪了：挪了几行照它的（和认出来的不一样：画了一半，等下一帧）
        val was = this.above
        val told = if (was != null && above != null) was - above else null
        val s = ScreenShift.find(rows, new, if (new.size < small) 2 else 3)
        if (s != null && fits(s.region) && (told == null || told == s.k)) {
            took(new, above, s.region)
            return Seen.Moved(s)
        }
        if (told != null && told != 0) {
            val r = found ?: changed(new)
            if (r != null && reads(new, r, told)) {
                took(new, above, r)
                return Seen.Moved(ScreenShift(told, r.lowerBound, r.upperBound))
            }
        }
        stirred = new.indices.count { rows[it] != new[it] } >= stir
        val band = found ?: Span(0, new.size)
        if ((told ?: 0) == 0 && band.indices.count { rows[it] == new[it] } * 10 >= band.count * 6) {
            took(new, above, found?.let { trimmed(it, rows, new) })
            return Seen.Same
        }
        misses += 1
        if (misses < 3) return Seen.Unsure
        took(new, above, found)
        return Seen.Lost
    }

    private fun took(new: List<String>, above: Int?, region: Span?) {
        rows = new
        this.above = above
        found = region
        misses = 0
    }

    /** 有哪几行变了（头一行到最后一行）：还没认出过挪动的那一块时当它是 */
    private fun changed(new: List<String>): Span? {
        val a = new.indices.firstOrNull { rows[it] != new[it] } ?: return null
        val b = new.indices.last { rows[it] != new[it] }
        return if (b - a >= 3) Span(a, b + 1) else null
    }

    /**
     * 它自己写着的数说往下挪了 k 行，画面是不是也这么变的（写着的数先到、别的还没画完的不算）：挪过去还在这几行里的有字的行，一多半
     * 对得上；全挪出去了的，有字的行一多半和原来那儿的不一样
     */
    private fun reads(new: List<String>, r: Span, k: Int): Boolean {
        val stay = r.indices.filter { new[it].isNotEmpty() && (it - k) in r.indices }
        if (stay.isNotEmpty()) return stay.count { new[it] == rows[it - k] } * 2 > stay.size
        val all = r.indices.filter { new[it].isNotEmpty() }
        return all.count { new[it] != rows[it] } * 2 > all.size
    }

    /** 挪动的那一块像不像真的：头一次至少占屏幕的四成；以后和上次的那一块重合七成以上（画了一半的一帧只挪了上面一截） */
    private fun fits(r: Span): Boolean {
        val known = found ?: return r.count >= 4 && r.count * 5 >= rows.size * 2
        val both = max(0, min(r.upperBound, known.upperBound) - max(r.lowerBound, known.lowerBound))
        return both * 10 >= known.count * 7
    }

    companion object {
        /** 这么多行变了才算（stirred）：转圈的、计时的、状态栏只有一两行 */
        private const val stir = 4

        /** 看的几行不到这么多时，对得上的有字的两行就够（ScreenShift.find 的 least）：小窗口里挪一下留不下三行 */
        private const val small = 12

        /** 那一块不见了这么久（秒）：关了，或者翻回滚里去了 */
        private const val patience = 0.2

        private fun own(rows: List<String>, p: ScreenPanel?): List<String> =
            if (p == null) rows.toList() else rows.subList(min(p.rows.lowerBound, rows.size), min(p.rows.upperBound, rows.size)).toList()

        /**
         * 没挪的一帧里原地变了的只有这一块最上面、最下面的一两行：那是不跟着挪的（Claude Code 从最底下往回翻的头一下整块都挪，
         * 下一帧才在第一行冒出钉住的那一问、最后一行冒出「Jump to bottom」），从这一块里去掉。中间也有变了的（程序在原地改内容）
         * 不动；去掉以后不到原来的七成也不动
         */
        internal fun trimmed(r: Span, old: List<String>, new: List<String>): Span {
            val edge = 2
            val changed = r.indices.filter { old[it] != new[it] }
            if (changed.isEmpty() || !changed.all { it < r.lowerBound + edge || it >= r.upperBound - edge }) return r
            val top = changed.filter { it < r.lowerBound + edge }.map { it + 1 }.maxOrNull() ?: r.lowerBound
            val bottom = changed.filter { it >= r.upperBound - edge }.minOrNull() ?: r.upperBound
            if (!(bottom - top >= 4 && (bottom - top) * 10 >= r.count * 7)) return r
            return Span(top, bottom)
        }
    }
}

/**
 * 什么时候发几格滚轮（方向键）。行数往下拖、往回看是正：target 是手指要到的地方（第一帧算 0），那头照着翻了（moved）多少记在
 * confirmed，发出去了还没见到的记在 asked 里。只在手指走的方向上发，不往回拉（手指停住时不来回抖）。
 * rtt、leading、step：上一次拖动时估出来的（同一个会话里差不多）
 */
class WheelPacer(
    /** 一次最多几格（Claude Code：同一次写进去的不超过 3 格不加速） */
    val burst: Int = 3,
    rush: Int = 8,
    rtt: Double = 0.15,
    /** 提前多要（照手指的速度）：程序翻过一次以后才开（方向键也可能只是在挪光标，像 vim） */
    var leading: Boolean = false,
    /** 提前多要最多几行（reach(rows)）：那头翻得再远，手指那儿的几行在拼出来的那一条里也还留着 */
    val reach: Int = WheelPacer.reach(0),
    /** 发了没见到的最多几行（ScreenPanel.cap：小窗口里几下攒成一帧、挪得比它还多就认不出来了）；null 是不管 */
    var cap: Int? = null,
    step: Int = 1,
    /** 拖的是收方向键的一块（ScreenPanel 的 Keys、Shifted）：一格翻几行各是各的（Claude Code 2.1.358 的 /btw 是 3 行），照传回来的学 */
    val learns: Boolean = false,
    /** 一次只一下在路上（ScreenPanel 的 Strides）：几下一起读到的 Claude Code 不交给 mod，一下都不翻 */
    private val single: Boolean = false,
) {
    /**
     * 拖起来时用的：means 是拿什么滚（滚轮一次多于 3 格 Claude Code 就加速；方向键没有这回事，可以多发几下），panel 是拖的那一块
     * （null 是整屏的），屏幕有 screen 行
     */
    constructor(means: ScreenPanel.Means, panel: ScreenPanel?, screen: Int, rtt: Double, leading: Boolean, step: Int = 1) : this(
        burst = WheelPacer.usual(means, 3, 6).let { panel?.burst(it) ?: it },
        rush = WheelPacer.usual(means, 8, 12).let { panel?.burst(it) ?: it },
        rtt = rtt,
        leading = leading,
        reach = WheelPacer.reach(screen),
        cap = panel?.cap,
        step = step,
        learns = panel != null && (means == ScreenPanel.Means.Keys || means == ScreenPanel.Means.Shifted),
        single = means == ScreenPanel.Means.Strides,
    )

    /**
     * 落后很多（手指甩得快）时一次最多几格：加速就加速，翻了几行照传回来的算。那头头一次传回来以前不用（头一次挪得太多也认不出来），
     * 以后照挪动的那一块有几行定（fit）
     */
    var rush: Int = rush
        private set
    private val most: Int = rush

    /** 一格翻几行。滚轮、多数程序的方向键是 1；learns 时照传回来的改。asked、confirmed、goal 这些都是行，发几格另算 */
    var step: Int = max(1, step)
        private set

    /**
     * 先只发一格看看，传回来挪了几行就是一格几行，再接着发：每次拖动的头一格（万一认错了、那一块刚好关了，也只多按了一下），
     * 没照着翻的以后（也许是到头了）
     */
    var learning: Boolean = learns
        private set

    /** 见过的、估的一格最多翻几行：一次发几格照它算（到了头只翻了一截的那一下学出来的少，照少的算一次就发得太多） */
    private var widest: Int = max(1, step)

    /** 有发了又不等了的：传回来的一帧里也许有它们，一格几行不照它往多里改 */
    private var mixed = false
    var asked = 0
        private set
    var confirmed = 0
        private set

    /** 发出去到画面传回来要多久（秒）：照最近几次估 */
    var rtt: Double = min(1.0, max(0.03, rtt))
        private set

    /** 往哪边走（1 往回看、-1 往新的看、0 还没动） */
    var heading = 0
        private set

    /** 松手以后要停在哪一行（rest 定的，手指停下的那一行；那头自己挪了、翻不动了、再要了还不动照那头停下的地方改） */
    var goal: Int? = null
        private set

    /** 手指停下的地方（goal 照它定；一格翻几行的，能停住的几行变了再照它定一次） */
    private var aim = 0.0
    private var lastSend = Double.NEGATIVE_INFINITY
    private var lastHeard = Double.NEGATIVE_INFINITY

    /** 发了还没见到的一下：什么时候发的、几格（Swift 的元组；先到的那一下只用掉一部分时改它的 n） */
    private class Wait(val at: Double, var n: Int)

    private val waiting = ArrayList<Wait>()

    /** 翻不动的那一头（expire 放弃的那几格往哪边：到顶、到底了）：往这边在路上的不指望（expected），那头往这边翻了就忘掉 */
    private var stuck = 0

    /** 这一次拖动里那头翻到过的最小、最大的一行（confirmed）：松手以后要停的那一行那头到过没有（expire） */
    private var low = 0
    private var high = 0

    /** 松手以后等太久、丢掉没见到的接着走过一次了，这以后还没见到那头照着翻（expire：再这样就停在那头停下的地方） */
    private var retried = false

    /**
     * 松手以后当被吞了不等了的那几格（什么时候发的、几格）：也许只是网络卡了还在路上。晚到了照那头自己挪的算（不改 goal，多翻了的
     * 由 toward 退回来）；停稳前等它们（arrived），那头这么久（patience 或者 4 个来回）没再挪就不等了（expire）
     */
    private val late = ArrayList<Wait>()

    /** 最近一次见到那头照着发的翻（松手以后还在往 goal 走：App 照它定还等不等） */
    var answeredAt = Double.NEGATIVE_INFINITY
        private set

    /** 发了以后画面动过、可认不出挪了几行（stirred）；等太久了也还没认出来（blind） */
    private var doubt = false

    /** 这一次拖动里那头挪了几行看不出来（App 也就不盖了，露着底下的终端）：手指走几行就发几格，发了的当翻到了 */
    var blind = false
        private set

    /** 认出来挪动的那一块是这几行：落后很多时一次最多几格照它有几行定（一帧挪得太多就认不出来了） */
    fun fit(region: Span) {
        rush = max(burst, min(most, region.count / 4))
    }

    /** 还有发了没见到的 */
    val pending: Boolean get() = asked != confirmed

    /**
     * 现在该发几格（带正负，0 是不发）：手指要到 target、每秒走 velocity 行。hold：手指按着不动了一会儿，那头停到手指最近的
     * 那一行（提前多要了的退回来：松手时画面不再往前滑）
     */
    fun due(target: Double, velocity: Double, now: Double, hold: Boolean = false): Int {
        if (hold) return drive(near(target), now)
        if (velocity > still) heading = 1 else if (velocity < -still) heading = -1
        if (heading == 0 || now - lastSend < gap) return 0
        val ahead = lead(velocity)
        val want = if (heading > 0) ceil(target + ahead - 1e-6).toInt() else floor(target - ahead + 1e-6).toInt()
        val short = want - asked
        // 发了没见到的不超过这么多（多要的那几行、一个半来回里手指走的，再加两次的量）：那头不照着翻（到顶了）时不越攒越多，
        // 回头时也差不出去多少
        val left = room(ceil(ahead + abs(velocity) * rtt * 1.5).toInt() + 2 * burst, now)
        if (short * heading <= 0 || left <= 0) return 0
        val most = min(if (abs(short) > 3 * burst && lastHeard > Double.NEGATIVE_INFINITY) max(burst, rush) else burst, left)
        // 一格翻几行的：手指到了两格中间就要后面那一格（画面照手指摆在中间，没到的几行不空着）
        return send(heading * min((abs(short) + step - 1) / step, keys(most)), now)
    }

    /** 发了没见到的最多 most 行（小窗口里再少些：cap）时现在还能要几行，0 是等一等：放不下一格的也等，什么都没在路上的总能发一格 */
    private fun room(most: Int, now: Double): Int {
        // 一次只一下的：上一下还该传回来就等着
        val last = waiting.lastOrNull()
        if (single && last != null && now - last.at <= hopeRTT * rtt + hopeBase) return 0
        // 小窗口里回头时，往前发的还在路上的也算上：两头的混在一帧里挪得太多
        val limit = cap
        val out = if (limit == null) abs(asked - confirmed) else waiting.sumOf { abs(it.n) }
        val left = min(most, limit ?: Int.MAX_VALUE) - out
        return if (left >= widest) left else if (out == 0) widest else 0
    }

    /** 最多 rows 行是几格（至少一格）；还不知道一格翻几行时一次一格，见到了再发 */
    private fun keys(rows: Int): Int = if (learning) (if (waiting.isEmpty()) 1 else 0) else max(1, rows / widest)

    private fun send(n: Int, now: Double): Int {
        if (n == 0) return 0
        asked += n * step
        lastSend = now
        waiting.add(Wait(now, n * step))
        return n
    }

    /** 停得住的、离 target 最近的那一行：一格翻几行的，从要到了的地方（asked）起隔几行才有一个（一样近的不再走） */
    private fun near(target: Double): Int {
        if (step == 1) return roundAway(target).toInt()
        val d = (target - asked) / step
        return asked + step * (if (d > 0) ceil(d - 0.5) else floor(d + 0.5)).toInt()
    }

    /** 手指每秒走 velocity 行时提前多要几行（程序还没翻过时不多要；Swift 的 lead(for:)） */
    fun lead(velocity: Double): Double =
        if (leading) min(reach.toDouble(), abs(velocity) * (leadRTT * rtt + leadBase) + leadLines) else 0.0

    /**
     * 松手了（惯性也停了）：停在手指最近的那一行（goal）。提前多要了的、加速翻过了头的由 toward 退回来（画面照拼出来的那一条摆着，
     * 看不出来）；那一头已经翻不动了（stuck）就停在那头停下的地方
     */
    fun rest(target: Double): Int {
        aim = target
        var g = near(target)
        if (stuck * (g - confirmed) > 0) {
            stop()
            g = confirmed
        }
        goal = g
        retried = false
        return g
    }

    /** 松手以后就停在那头停下的地方 */
    private fun stop() {
        goal = confirmed
        aim = confirmed.toDouble()
    }

    /** 松手以后又拖起来了 */
    fun resume() {
        goal = null
    }

    /**
     * 往 goal 走：还没要到的现在要（带正负的格数，0 是不发）。最近一次发的以后传回来过挪、那头又静下来了（lull），还有没见到的：
     * 当被吞了（Claude Code 停了一会儿以后的头一格：拖动开始的那一下、往回退的头一下），照见到的接着走，往回退也不再等它——等到
     * expire 再要，再要的头一格又是停了一会儿以后的。也许只是网络卡了：记进 late，晚到了多翻的再退回来。一下也没传回来的（到顶、
     * 到底了，或者整个被吞了）由 expire 等
     */
    fun toward(now: Double): Int {
        var g = goal ?: return 0
        if (waiting.isNotEmpty() && lastHeard > lastSend && now - lastHeard > max(lull, rtt / 2)) {
            late.add(Wait(lastSend, asked - confirmed))
            forget()
            learning = learns
        }
        // 一格翻几行的：到过头（那一下只翻了一截）、刚学出来一格几行以后，原来那一行停不住了，换成离手指最近的一行
        if (step > 1 && waiting.isEmpty()) {
            g = near(aim)
            goal = g
        }
        return drive(g, now)
    }

    /**
     * 要到 line（可以往回）：一次最多 burst 格、隔开 gap 秒（Claude Code 不加速），发了没见到的最多一个来回里能发的那几次（至少两次：
     * 来回长、退得多时也退得快）；要往回时先等往前发的都见到（两头的混在一起，传回来的一帧分不清是哪一下的）
     */
    private fun drive(line: Int, now: Double): Int {
        val left = room(max(2, ceil(rtt / gap).toInt()) * burst, now)
        if (now - lastSend < gap || line == asked || left <= 0 || (line - asked) * (asked - confirmed) < 0) return 0
        val most = keys(if (cap == null) burst else min(burst, left))
        return send(max(-most, min(most, roundAway((line - asked).toDouble() / step).toInt())), now)
    }

    /** 停稳了：松手了，那头停在了 goal，没有发了没见到的、不等了的也不在路上了（late），最近一次发的也该传回来了（quietRTT） */
    fun arrived(now: Double): Boolean =
        goal != null && goal == confirmed && !pending && late.isEmpty() && now - lastSend > quietRTT * rtt + quietBase

    /** 画面挪了 k 行（ScreenShift 认出来的） */
    fun moved(k: Int, now: Double) {
        if (k == 0) return
        // 没有发了没见到的、最近也没发过：那头自己挪的（停在最下面时来了新的输出）
        val alone = waiting.isEmpty() && now - lastSend > quietRTT * rtt + quietBase
        learn(k)
        val short = asked - confirmed
        confirmed += k
        lastHeard = now
        low = min(low, confirmed)
        high = max(high, confirmed)
        if (stuck * k > 0) stuck = 0
        var lateCame = false
        try {
            if (short == 0 || (short > 0) != (k > 0)) {
                asked += k // 那头自己挪的（停在最下面时来了新的输出）、不等了的晚到了：要了的还在后面
                lateCame = came(k)
                return
            }
            leading = true
            answeredAt = now
            retried = false
            doubt = false
            blind = false
            // 还有不等了的没到时不估来回：传回来的这一帧也许是它的（配给了后来再要的那一下，估出来的就短了）
            val first = waiting.firstOrNull()
            if (late.isEmpty() && first != null) rtt = min(1.0, max(0.03, rtt * 0.7 + (now - first.at) * 0.3))
            var left = abs(k)
            var cut = false
            while (left > 0) {
                val w = waiting.firstOrNull() ?: break
                if (abs(w.n) <= left) {
                    left -= abs(w.n)
                    waiting.removeAt(0)
                } else {
                    w.n = if (w.n > 0) w.n - left else w.n + left
                    left = 0
                    cut = true
                }
            }
            if (left > 0) came(if (k > 0) left else -left)
            // 说好翻几行的那一下只翻了一截：碰到头了，剩下的不等
            if (single && cut) stuck = if (k > 0) 1 else -1
            if ((confirmed - asked) * k > 0 || waiting.isEmpty() || single && cut) {
                forget() // 翻得比要的多（加速了、不等了的晚到了）：照那头的
            }
        } finally {
            // （Swift 的 defer）松手以后那头自己挪过了要停的那一行：停在那头停下的地方（发过去的那几下翻过了头的由 toward 退回来；
            // 不等了的晚到了不算）
            val g = goal
            if (alone && !lateCame && g != null && (if (k > 0) confirmed > g else confirmed < g)) stop()
        }
    }

    /**
     * 一格翻几行（learns）：先看看时（learning）只有一格在路上，挪了几行就是几行；以后翻得比要的多的照多的改。学出来的比估的、见过的
     * 少时再看一格（也许是碰到了头，只翻了一截），两格都这么多才算数。在路上的都当到了
     */
    private fun learn(k: Int) {
        val short = asked - confirmed
        val n = abs(k)
        val first = waiting.firstOrNull() ?: return
        if (!learns || short * k <= 0) return
        val sent = max(1, abs(short) / step)
        val each = (n + sent - 1) / sent
        if (!learning && n <= abs(short) || each > (if (mixed) widest else stepMax)) return
        val sure = each >= widest || each == step
        if (sure) widest = each
        learning = !sure
        step = each
        asked = confirmed + k
        waiting.clear()
        waiting.add(Wait(first.at, k))
    }

    /**
     * 这一帧画面动了好几行、可认不出是整块挪了几行（App 处理每一帧时说；ScreenWatch.stirred）。这一次拖动里还没认出来过的才算数：先记着，
     * 等太久了（expire）还没认出来就当看不出来的（blind），这以后动一下就算翻到了
     */
    fun stirred() {
        if (answeredAt > Double.NEGATIVE_INFINITY || waiting.isEmpty()) return
        doubt = true
        if (blind) assume()
    }

    /** 接连几帧都认不出来（ScreenWatch 的 Lost）：发了的当翻到了 */
    fun lost() {
        if (waiting.isNotEmpty()) assume()
    }

    /** 看不出那头挪了几行：发了的都当翻到了。不然等太久了又当没翻、再要一遍，手指按着不动那头也一直滚下去 */
    private fun assume() {
        confirmed = asked
        low = min(low, confirmed)
        high = max(high, confirmed)
        waiting.clear()
    }

    /**
     * 最早发的那一下等太久了、这期间也没见到挪（每一帧问一下）：没见到的不要了，当那头停在 confirmed（到顶、到底了），往那边的
     * 不再指望（stuck）。松手以后要停的那一行那头到过（再要的那一下整个被吞了）：接着往那儿走一次，再要了还不动才停在那头停下的
     * 地方。不等了的（late）那头这么久没再挪也不等了。true 是刚放弃（不等了的到期不算）
     */
    fun expire(now: Double): Boolean {
        late.removeAll { now - max(it.at, lastHeard) > max(patience, 4 * rtt) }
        val first = waiting.firstOrNull() ?: return false
        if (!(now - max(first.at, lastHeard) > max(patience, 4 * rtt))) return false
        if (doubt) {
            blind = true
            assume()
            return true
        }
        // 没翻、只翻了一截：也许是到头了，也许一格没有这么多行，下一格再看
        learning = learns
        forget()
        val g = goal
        if (g == null || g !in low..high) {
            stuck = if (first.n > 0) 1 else -1
            if (goal != null) stop()
            return true
        }
        if (retried) stop()
        retried = true
        return true
    }

    /** 发了没见到的都不算了：照那头翻到的重新算 */
    private fun forget() {
        if (waiting.isNotEmpty()) mixed = true
        asked = confirmed
        waiting.clear()
    }

    /** 那头挪了 k 行，里面有不等了的晚到了（同一个方向的）：到了的不再等。true 是有 */
    private fun came(k: Int): Boolean {
        var left = abs(k)
        var any = false
        while (left > 0) {
            val i = late.indexOfFirst { it.n * k > 0 }
            if (i < 0) break
            any = true
            val w = late[i]
            if (abs(w.n) <= left) {
                left -= abs(w.n)
                late.removeAt(i)
            } else {
                w.n += if (k > 0) -left else left
                left = 0
            }
        }
        return any
    }

    /**
     * 还在路上的那几下都到了以后，那头翻到哪一行（null：没有在路上的，或者不指望了）：画面先照手指走到还没拼出来的地方
     * （ScrollFollow.expect）。早该传回来的（hopeRTT）、往翻不动的那一头的（stuck）不指望
     */
    fun expected(now: Double): Int? {
        val net = asked - confirmed
        val first = waiting.firstOrNull()
        if (net == 0 || first == null || stuck * net > 0 || !(now - first.at <= hopeRTT * rtt + hopeBase)) return null
        return asked
    }

    /**
     * 那头翻到的地方比 target 往手指走的方向（heading）多出去几行，没多出去是 0：头一次盖上时画面摆在那头翻到的地方，
     * 多出去的（多要的、程序加速多翻的）手指从那儿算起，画面不往回退（Swift 的 ahead(of:)）
     */
    fun ahead(target: Double): Double {
        val d = confirmed - target
        return if (d * heading > 0) d else 0.0
    }

    /** 新的一次拖动：从这一帧算起（rtt、程序翻不翻留着） */
    fun restart() {
        asked = 0
        confirmed = 0
        heading = 0
        goal = null
        lastSend = Double.NEGATIVE_INFINITY
        lastHeard = Double.NEGATIVE_INFINITY
        waiting.clear()
        stuck = 0
        low = 0
        high = 0
        retried = false
        late.clear()
        answeredAt = Double.NEGATIVE_INFINITY
        doubt = false
        blind = false
        learning = learns
        mixed = false
    }

    companion object {
        /** 一格翻得比这还多的不信（那头自己跳了一下） */
        private const val stepMax = 8

        /**
         * 两次之间至少隔开多久（秒）。Claude Code 2.1.336 实测：隔开 40 毫秒以上的一格滚一行，隔得近的加速（16 毫秒一格的滚到
         * 一格 6 行）；同一次写进去的不超过 3 格、隔开 50 毫秒以上的正好滚几行
         */
        const val gap = 0.05

        /** 每秒走不到这么多行算停着 */
        const val still = 0.5

        /**
         * 提前多要：手指每秒走 v 行时要到手指前面 v ×（leadRTT × 来回 + leadBase）+ leadLines 行（最多 reach 行）。画面传回来时手指
         * 已经又走了一个来回，来回忽长忽短，每 50 毫秒才发一次：要的一直比手指先到，拼出来的那一条就一直在手指前面
         */
        const val leadRTT = 1.5
        const val leadBase = 0.1
        const val leadLines = 2.0

        /**
         * 发了没见到的，最早发的那一下过了 hopeRTT × 来回 + hopeBase 秒还没传回来：不再指望它（到顶、到底了），画面不再往没拼出来的
         * 地方走（expected）。从发的时候算，不从最近一次见到挪算：提前多要的那几下比手指早到，到了头手指还没到就收住了
         */
        const val hopeRTT = 1.5
        const val hopeBase = 0.1

        /**
         * 最近一次发的过了 quietRTT × 来回 + quietBase 秒：发的都该传回来了（再挪的是那头自己挪的；松手以后停稳了也要等到这时候：
         * 不算数了的那几下——等太久不要了的、加速翻过了头当都到了的——也许还在路上）
         */
        const val quietRTT = 1.5
        const val quietBase = 0.05

        /** 发了这么久（秒，至少）还没见到挪：那头没照着翻（到顶、到底了，或者这一下它不翻），不再等它 */
        const val patience = 0.5

        /** 松手以后最近一次发的以后传回来过挪、那头又这么久（秒，至少；或者半个来回）没再挪：还没见到的当被吞了（toward） */
        const val lull = 0.1

        /** 屏幕有 rows 行时提前多要最多几行：拼出来的那一条两头各留的（ScrollTape.keep）的四分之三 */
        fun reach(rows: Int): Int = ScrollTape.keep(rows) * 3 / 4

        /** 一次几格：滚轮、方向键各是多少（Strides 是一下几行） */
        private fun usual(means: ScreenPanel.Means, wheel: Int, keys: Int): Int = when (means) {
            ScreenPanel.Means.Mouse -> wheel
            ScreenPanel.Means.Strides -> ScreenPanel.stride
            else -> keys
        }
    }
}

/**
 * 传回来的几帧拼成的一条：每一截是一帧里挪动的那几行。行号：第一帧屏幕上的第 r 行是 r，那头往下挪了 P 行以后屏幕上的第 r 行是
 * r - P。最后一截是最近的一帧（盖在前面的上面），前面的是以前几帧里挪出屏幕的（往回拖时还用得着），离得远的不留（每一截在手机上是
 * 一条整屏宽的图）
 */
class ScrollTape(
    /** 最近这一帧以外，两头各留多少行（keep(rows)） */
    val keep: Int,
) {
    data class Piece(
        val id: Int,
        val lines: Span,
        /** 这一截是那头翻到第几行时的画面（App 从那一帧的图里裁：屏幕上的第 lines.lowerBound + at 行起） */
        val at: Int,
    )

    /** land 的结果：这一帧的那一截、从上一帧里留下的几截（App 从上一帧的图里裁）、不要了的几截的编号（Swift 的元组） */
    data class Landed(val current: Piece, val kept: List<Piece>, val dropped: List<Int>)

    private val list = ArrayList<Piece>()

    /** 现在的几截（Swift 的数组是值：给的是一份拷贝） */
    val pieces: List<Piece> get() = list.toList()
    private var next = 0
    private var lastRegion: Span? = null
    private var lastAt = 0

    /** 最近的一帧：屏幕上挪动的是 region 这几行，那头翻到了 at */
    fun land(region: Span, at: Int): Landed {
        val lines = Span(region.lowerBound - at, region.upperBound - at)
        val kept = ArrayList<Piece>()
        val dropped = ArrayList<Int>()
        val last = lastRegion
        val cur = list.lastOrNull()
        if (last != null && cur != null) {
            list.removeAt(list.size - 1)
            dropped.add(cur.id)
            // 上一帧挪动的那几行里，这一帧也在挪的那一块（盖在上面、不跟着挪的那几行不留），减掉这一帧自己就有的
            val lo = max(last.lowerBound, region.lowerBound)
            val rows = Span(lo, maxOf(last.lowerBound, region.lowerBound, min(last.upperBound, region.upperBound)))
            val old = Span(rows.lowerBound - lastAt, rows.upperBound - lastAt)
            for (r in minus(old, lines)) {
                val p = Piece(next, r, lastAt)
                next += 1
                list.add(p)
                kept.add(p)
            }
        }
        val window = Span(lines.lowerBound - keep, lines.upperBound + keep)
        list.removeAll { p ->
            val gone = lines.lowerBound <= p.lines.lowerBound && p.lines.upperBound <= lines.upperBound || !p.lines.overlaps(window)
            if (gone) dropped.add(p.id)
            gone
        }
        kept.removeAll { k -> k.id in dropped }
        val current = Piece(next, lines, at)
        next += 1
        list.add(current)
        lastRegion = region
        lastAt = at
        return Landed(current, kept, dropped)
    }

    /** 拼出来的、连着最近这一帧的那一段（行号） */
    val covered: Span?
        get() {
            val cur = list.lastOrNull() ?: return null
            var lo = cur.lines.lowerBound
            var hi = cur.lines.upperBound
            var grew = true
            while (grew) {
                grew = false
                for (p in list) {
                    if (p.lines.lowerBound <= hi && p.lines.upperBound >= lo && (p.lines.lowerBound < lo || p.lines.upperBound > hi)) {
                        lo = min(lo, p.lines.lowerBound)
                        hi = max(hi, p.lines.upperBound)
                        grew = true
                    }
                }
            }
            return Span(lo, hi)
        }

    companion object {
        /** 屏幕有 rows 行时两头各留多少行：至少 16 行，屏幕高的留一屏 */
        fun keep(rows: Int): Int = max(16, rows)

        /** a 减掉 b：剩下的零到两段 */
        internal fun minus(a: Span, b: Span): List<Span> {
            if (!a.overlaps(b)) return if (a.isEmpty) emptyList() else listOf(a)
            val out = ArrayList<Span>()
            if (a.lowerBound < b.lowerBound) out.add(Span(a.lowerBound, b.lowerBound))
            if (b.upperBound < a.upperBound) out.add(Span(b.upperBound, a.upperBound))
            return out
        }
    }
}

/**
 * 盖在会挪的那几行上的那一层每一帧摆在哪（position，行，和 WheelPacer 的 target 一样往回看是正）。手指（惯性）挪到哪就跟到哪，
 * 一点不差：拼出来的那一条（lo..hi）还没到、但还有几行在路上时（expect）先走过去，没到的几行露出终端的底色，到了补上；
 * 再往外（那头翻不动了）像列表拉过头那样越拉越费劲，最多再走 stretch 行；那一条长了（新的几行到了）、target 跳了（松手停在整行上、
 * 那头没照着翻退回来）用临界阻尼的弹簧过去，不跳。在路上的不指望了（指望的少了）时画面已经走过去的那一截留着（reached）：
 * 手指按着、惯性带着时画面只跟着手指走，不自己往回退
 */
class ScrollFollow {
    var position = 0.0
        private set
    var target = 0.0
        private set
    private var err = 0.0
    private var errV = 0.0
    private var lo = 0.0
    private var hi = 0.0
    private var coming: Double? = null

    /** 不指望了时画面已经走到的、拼出来的那一条还没到的地方：再往外从这儿算拉过头；拼出来的赶上来了、手指退回那一条里就不要了 */
    private var reached: Double? = null

    /** 拼出来的那一条能摆到哪：position 在 lo..hi 里时画面上没有空着的行 */
    fun bound(lo: Double, hi: Double) {
        val before = goal
        this.lo = min(lo, hi)
        this.hi = max(lo, hi)
        reached?.let { r -> if (r >= this.lo && r <= this.hi) reached = null }
        reshaped(before)
    }

    /**
     * 还在路上的那几下都到了以后那头翻到的那一行（WheelPacer.expected；null 是没有）：那一头先放开到这儿，没到的几行空着，
     * 到了补上（拼出来的长了，画面不动）
     */
    fun expect(line: Int?) {
        val before = goal
        val next = line?.toDouble()
        val p = position
        val c = coming
        if (c != null && c > hi && p > max(hi, next ?: hi)) {
            reached = max(reached ?: hi, min(c, p))
        } else if (c != null && c < lo && p < min(lo, next ?: lo)) {
            reached = min(reached ?: lo, max(c, p))
        }
        coming = next
        reshaped(before)
    }

    /** 手指（惯性）挪到了 t */
    fun follow(t: Double) {
        target = t
        if (reached != null && t >= lo && t <= hi) reached = null
        position = goal + err
    }

    /** target 跳到 t：画面不跳，弹簧带过去 */
    fun jump(t: Double) {
        val before = goal
        target = t
        reshaped(before)
    }

    /** 要去的地方变了（goal 原来是 before）：画面不跳，差出去的交给弹簧 */
    private fun reshaped(before: Double) {
        err -= goal - before
        position = goal + err
    }

    /** 画面就摆在 p（那头已经翻到那儿、这一层刚盖上时），再用弹簧去 target */
    fun hold(p: Double) {
        err = p - goal
        errV = 0.0
        position = p
    }

    /** 过了 dt 秒 */
    fun step(dt: Double) {
        val w = omega
        val e = err
        val v = errV
        val x = exp(-w * dt)
        err = (e + (v + w * e) * dt) * x
        errV = (v - w * (v + w * e) * dt) * x
        position = goal + err
    }

    /** 停稳了：在目标上（拉过头的、还空着的不算）、几乎不动了 */
    val settled: Boolean get() = abs(err) < 0.002 && abs(errV) < 0.05 && target >= lo - 1e-9 && target <= hi + 1e-9

    private val goal: Double
        get() {
            val top = maxOf(hi, coming ?: hi, reached ?: hi)
            val bottom = minOf(lo, coming ?: lo, reached ?: lo)
            return when {
                target > top -> top + pull(target - top)
                target < bottom -> bottom - pull(bottom - target)
                else -> target
            }
        }

    companion object {
        /** 拉过头最多再走几行 */
        const val stretch = 2.0

        /** 弹簧多快（每秒）：差出去的 0.15 秒左右收回来 */
        const val omega = 32.0

        /**
         * 拉过头 x 行时画面走多少（UIScrollView 拉过头的那条曲线：一开始走一半多，越拉越费劲，最多 stretch）。Swift 的是 internal
         * （KitTests 和它编在一起）；guest 是另一个模块，这里公开
         */
        fun pull(x: Double): Double = (1 - 1 / (x * 0.55 / stretch + 1)) * stretch
    }
}

/**
 * 拖动时盖着的那一层每秒走几帧（Swift 的 FramePacer，docs/dev/ios.md「滚动」）。屏幕给得了 120 的先照屏幕最高的走，跟手；拖着时 span 秒里
 * 漏了 missesDown 帧（两帧之间隔了一帧半以上：主线程忙不过来）当场降到稳定的每秒 60 帧，这次 App 运行里记着；降了以后连着 cleanUp 次拖动
 * 一帧没漏、每画好一帧处理得够快（busyUp 毫秒以内）再试回去，试了又漏的下回要的次数翻倍（最多 cleanMax）；处理得慢的连着 cleanMax 次
 * 一帧没漏也试一次，不会降了一次就一直是 60。「显示拖动统计」开着时可以固定（choice）。学到的那一档几个终端共用（这里）；每一次拖动的
 * 几个数各是各的（Drag：平板的分栏里两格可以同时拖），拖完交回来定下一次照哪一档、出统计。这里只定什么时候换档，换档本身（隔几帧走一帧：
 * stride）在 App 里
 */
class FramePacer {
    /** 「拖动帧率」：自动、固定 60、屏幕最高（raw 是存在设置里的，和 Swift 的 rawValue 一样） */
    enum class Choice(val raw: String) {
        Auto("auto"),
        Steady("steady"),
        Fast("fast"),
        ;

        val title: String
            get() = when (this) {
                Auto -> "自动"
                Steady -> "固定 60"
                Fast -> "屏幕最高"
            }

        companion object {
            /** 存着的认不出（没存过）照自动 */
            fun of(raw: String?): Choice = entries.firstOrNull { it.raw == raw } ?: Auto
        }
    }

    /** 照哪一档走：屏幕最高、稳定的每秒 60 帧 */
    enum class Rate { Fast, Steady }

    /** 一次拖动（按下到停稳，含松手后的惯性）的几个数：每一次拖动一份，拖动的那一头拿着（begin 给，每一帧 frame 数，拖完交给 end） */
    class Drag internal constructor(internal val began: Double, rate: Rate) {
        /** 拖起来时是不是已经降了 */
        internal val steadyAtBegin = rate == Rate.Steady

        /** 这一次照哪一档走：拖着时只会降（自己漏得密，或者别的终端降了） */
        var rate = rate
            internal set

        /** 走了几帧，头一帧、最后一帧在什么时候（平均每秒几帧） */
        var ticks = 0
            internal set
        internal var first = 0.0
        internal var last = 0.0

        /** 卡了几次：拖起来 WARMUP 秒以后两帧之间隔了一帧半以上的（换档、统计照同一个数）；照屏幕最高走时最近 SPAN 秒里卡的那几帧在什么时候 */
        var hitches = 0
            internal set
        internal val hits = ArrayList<Double>()

        /** 处理了几帧、最慢的那一帧画加拼一共几毫秒 */
        internal var events = 0
        internal var busy = 0.0

        /** 画一帧、拼一帧最长几毫秒（统计；Android 的画是页面拷一帧） */
        var drawMs = 0.0
            private set
        var absorbMs = 0.0
            private set

        /** 画好了一帧（iPhone、Mac：SwiftTerm 画；Android：页面拷），花了 ms 毫秒 */
        fun drew(ms: Double) {
            drawMs = max(drawMs, ms)
        }

        /** 画好的一帧处理完了：画它 draw 毫秒、拷图拼进盖着的那一层 absorb 毫秒 */
        fun event(draw: Double, absorb: Double) {
            events += 1
            busy = max(busy, draw + absorb)
            absorbMs = max(absorbMs, absorb)
        }
    }

    var choice = Choice.Auto

    /** 自动时照哪一档（这次 App 运行里记着，几个终端共用） */
    var learned = Rate.Fast
        private set

    // 降了以后：连着几次干净的、几次一帧没漏的（处理得慢的也算），要连着几次干净的；正在试回去
    private var clean = 0
    private var quiet = 0
    private var need = CLEAN_UP
    private var probing = false

    /** 现在照哪一档（新拖起来的照它） */
    val rate: Rate
        get() = when (choice) {
            Choice.Auto -> learned
            Choice.Steady -> Rate.Steady
            Choice.Fast -> Rate.Fast
        }

    /** 拖起来了（now：秒）：这一次拖动的几个数从这里起 */
    fun begin(now: Double): Drag = Drag(now, rate)

    /** 这一次拖动走了一帧：离上一帧 gap 秒，这一帧该是 interval 秒。true：这一次拖动刚降到稳定的 60（自己漏得密，或者别的终端刚降了），App 跟着换档 */
    fun frame(d: Drag, now: Double, gap: Double, interval: Double): Boolean {
        if (d.ticks == 0) d.first = now
        d.ticks += 1
        d.last = now
        if (missed(gap, interval) && now - d.began > WARMUP) {
            d.hitches += 1
            if (choice == Choice.Auto && learned == Rate.Fast && d.rate == Rate.Fast && interval < FAST_FRAME) {
                d.hits.add(now)
                d.hits.removeAll { now - it > SPAN }
                if (d.hits.size >= MISSES_DOWN) stepDown()
            }
        }
        if (d.rate != Rate.Fast || rate != Rate.Steady) return false
        d.rate = Rate.Steady
        return true
    }

    private fun stepDown() {
        learned = Rate.Steady
        clean = 0
        quiet = 0
        if (probing) {
            need = min(need * 2, CLEAN_MAX)
            probing = false
        }
    }

    /** 这一次拖动到此为止：交出统计（behind：手指带着走的几帧里没跟上的；rttMs：估出来的来回，本地的回滚没有），再看下一次要不要换回屏幕最高 */
    fun end(d: Drag, behind: Int, rttMs: Double?): DragStats {
        learn(d)
        return DragStats(DragStats.fps(d.ticks, d.last - d.first), choice, d.rate, d.hitches, behind, d.drawMs, d.absorbMs, rttMs)
    }

    /** 拖完的这一次算不算数：照屏幕最高拖完的看试回去成没成；降了以后的看干净的、一帧没漏的又多了一次没有，够了就试回去 */
    private fun learn(d: Drag) {
        if (choice != Choice.Auto) return
        if (d.rate == Rate.Fast) {
            // 试回来的这一次一帧没漏、处理过几帧（那头翻了）：试成了；没处理过几帧的不算数，下一次接着试
            if (probing && d.hitches == 0 && d.events >= EVENTS_UP) {
                probing = false
                need = CLEAN_UP
            }
            return
        }
        // 拖着拖着降下来的那一次不算，拖着时别的终端已经试回去了的也不算；漏了的两样都重新数，有一帧处理得慢的只是干净的重新数，
        // 没处理过几帧的（那头没翻）不算数
        if (!d.steadyAtBegin || learned != Rate.Steady) return
        if (d.hitches > 0) {
            clean = 0
            quiet = 0
        } else {
            if (d.busy > BUSY_UP) {
                clean = 0
            } else if (d.events >= EVENTS_UP) {
                clean += 1
            }
            if (d.events >= EVENTS_UP) quiet += 1
        }
        if (clean < need && quiet < CLEAN_MAX) return
        learned = Rate.Fast
        clean = 0
        quiet = 0
        probing = true
    }

    companion object {
        /** 两帧之间隔了这么多帧以上算漏了一帧（统计里「卡了几次」也照它数） */
        const val MISS_AT = 1.5

        /** 拖起来以后这么久（秒）漏的不算（统计里也不算）：按下时的那一帧 */
        const val WARMUP = 0.25

        /** SPAN 秒里漏了 MISSES_DOWN 帧就降 */
        const val SPAN = 1.0
        const val MISSES_DOWN = 3

        /**
         * 稳定的 60 最少每秒这么多帧（量出来的屏幕帧率有抖动）：屏幕每秒两倍这么多帧以上（一帧短于 FAST_FRAME 秒）才有得降，隔几帧走一帧
         * 也照它（stride）；90、100 的屏不降（降下来是 45、50）
         */
        const val STEADY_MIN = 58.0
        const val FAST_FRAME = 1.0 / (2 * STEADY_MIN)

        /**
         * 降了以后：连着几次拖动一帧没漏、至少处理了 EVENTS_UP 帧、每帧最多 BUSY_UP 毫秒，试回屏幕最高；试了又漏的下回翻倍，最多 CLEAN_MAX 次。
         * 处理得慢的那几次不算干净，可一帧没漏的连着 CLEAN_MAX 次（慢的也算）也试一次
         */
        const val CLEAN_UP = 3
        const val CLEAN_MAX = 24
        const val EVENTS_UP = 3
        const val BUSY_UP = 5.0

        /** 离上一帧 gap 秒、这一帧该是 interval 秒：漏了一帧没有 */
        fun missed(gap: Double, interval: Double): Boolean = interval > 0 && gap > MISS_AT * interval

        /**
         * 屏幕每秒 refresh 帧时照 rate 这一档隔几帧走一帧（TermRoll 的 vsync）。稳定的 60 不低于每秒 STEADY_MIN 帧：120、144、165 的屏两帧
         * 走一帧，180 的三帧，240 的四帧，100、90 的不降
         */
        fun stride(rate: Rate, refresh: Double): Int =
            if (rate != Rate.Steady || !refresh.isFinite() || refresh < 2 * STEADY_MIN) 1 else (refresh / STEADY_MIN).toInt()
    }
}

/**
 * 上一次拖动的几个数（Swift 的 DragStats）：「显示拖动统计」开着时终端的菜单里写着（几个 App 一样的说法）。rate 是这一次拖完时照哪一档，
 * hitches 是拖起来 0.25 秒以后卡的几次（FramePacer.Drag.hitches），drawMs 是页面拷一帧（iPhone 是 SwiftTerm 画一帧），rttMs 是估出来的
 * 来回（本地的回滚没有）
 */
data class DragStats(
    val fps: Int,
    val choice: FramePacer.Choice,
    val rate: FramePacer.Rate,
    val hitches: Int,
    val behind: Int,
    val drawMs: Double,
    val absorbMs: Double,
    val rttMs: Double?,
) {
    val title: String get() = "上一次拖动：平均每秒 ${fps} 帧"

    /** 几行（终端的菜单里一行一项）：照哪一档、卡了几次、没跟上手指的几帧；画一帧、拼一帧最长几毫秒；估出来的来回 */
    val lines: List<String>
        get() {
            val mode = if (choice == FramePacer.Choice.Auto) (if (rate == FramePacer.Rate.Steady) "自动，降到了 60" else "自动") else choice.title
            val l = arrayListOf(
                "$mode · 卡了 ${hitches} 次 · 没跟上手指 ${behind} 帧",
                "画一帧最长 " + String.format(Locale.ROOT, "%.1f", drawMs) + " 毫秒 · 拼一帧最长 " +
                    String.format(Locale.ROOT, "%.1f", absorbMs) + " 毫秒",
            )
            rttMs?.let { l.add("来回 " + String.format(Locale.ROOT, "%.0f", it) + " 毫秒") }
            return l
        }

    val detail: String get() = lines.joinToString(" · ")

    /** 写成一行 */
    val text: String get() = "$title · $detail"

    companion object {
        /** 还没拖过时写这一句 */
        const val NONE_YET = "还没有拖动过"

        /** 一次拖动走了 ticks 帧、从头一帧到最后一帧 seconds 秒：平均每秒几帧（不到两帧的是 0） */
        fun fps(ticks: Int, seconds: Double): Int = if (ticks >= 2 && seconds > 0) roundAway((ticks - 1) / seconds).toInt() else 0
    }
}
