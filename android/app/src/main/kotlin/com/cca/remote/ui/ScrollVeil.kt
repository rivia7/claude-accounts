package com.cca.remote.ui

import com.cca.remote.kit.ScrollTape
import com.cca.remote.kit.Span

/**
 * 手指拖着、会话里的程序自己翻页时（Claude Code 的全屏界面收滚轮，less、man 收方向键，屏幕上自己滚的一块：ScreenPanel）盖在终端会挪的
 * 那几行上的一层：iPhone 的 ScrollVeil.swift（docs/dev/ios.md「滚动」）。拼法照 :kit 的 ScrollTape，画在页面里（assets/term/term.js 的
 * 「盖在会挪的那几行上的一层」）：iPhone 拿 SwiftTerm 画好的几帧位图拼，这里拿页面拷下来的几帧（xterm.js 画好的那几行的拷贝，按编号）拼成一条，照 ScrollFollow
 * 算的位置挪。不挪的那几行（输入框、顶上那一问）露着底下的终端。那头翻到了、停稳了就撤掉：底下 xterm.js 画的是同一帧，看不出换过。
 * 只在 TermRoll 里用；不碰 android.*（说给页面的经 tell）
 */
internal class ScrollVeil(
    keep: Int,
    /** 只盖终端的这几列（停靠在一边的窗口、它旁边的那一半）；null 是整个宽 */
    private val cols: Span? = null,
    private val tell: (String) -> Unit,
) {
    private val tape = ScrollTape(keep)

    /** 上一次拼进来的那一帧（下一帧到了以后从它里面拷留下的那几截） */
    private var last: Int? = null

    /** 屏幕上在挪的那几行 */
    var region = Span(0, 0)
        private set

    /** 上一次说给页面的位置（一样的不再说） */
    private var shown = Double.NaN

    /**
     * 最近的一帧（页面拷下来的第 frame 帧）：屏幕上的 region 这几行在挪，那头翻到了 at。说给页面：
     * g{"r":[头,尾],"d":[不要了的几截],"p":[[编号,哪一帧,头一行,尾,那一帧翻到的],…]}（留下的那几截从上一帧里拷，这一帧的那一截在最后；
     * 只盖几列的 r 后面多一项 "c":[头,尾]）
     */
    fun land(frame: Int, region: Span, at: Int) {
        val r = tape.land(region, at)
        val s = StringBuilder("g{\"r\":[").append(region.lowerBound).append(',').append(region.upperBound)
        if (cols != null) s.append("],\"c\":[").append(cols.lowerBound).append(',').append(cols.upperBound)
        s.append("],\"d\":[")
        r.dropped.joinTo(s, ",")
        s.append("],\"p\":[")
        val from = last
        if (from != null) {
            for (p in r.kept) piece(s, p, from).append(',')
        }
        piece(s, r.current, frame).append("]}")
        tell(s.toString())
        last = frame
        this.region = region
    }

    private fun piece(s: StringBuilder, p: ScrollTape.Piece, frame: Int): StringBuilder =
        s.append('[').append(p.id).append(',').append(frame).append(',').append(p.lines.lowerBound).append(',')
            .append(p.lines.upperBound).append(',').append(p.at).append(']')

    /** 拼出来的那一条能摆到哪（行，给 ScrollFollow：lo、hi）：在这里面时盖住的那几行没有空着的 */
    val bounds: Pair<Double, Double>?
        get() {
            val c = tape.covered ?: return null
            if (region.isEmpty) return null
            return (region.upperBound - c.upperBound).toDouble() to (region.lowerBound - c.lowerBound).toDouble()
        }

    /** 摆在 position（行）：屏幕上的第 r 行（region 里的）露出的是第 r - position 行 */
    fun show(position: Double) {
        if (position == shown) return
        shown = position
        tell("y$position")
    }

    /** 撤掉 */
    fun remove() = tell("u")
}
