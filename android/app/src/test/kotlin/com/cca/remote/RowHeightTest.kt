package com.cca.remote

import androidx.compose.ui.graphics.GraphicsLayerScope
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.Placeable
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import com.cca.remote.ui.BelowIfTightPolicy
import com.cca.remote.ui.StripRowsPolicy
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 终端上面那两行（断了时那一句的 BelowIfTight、评审等着定的那一排 StripRows）先问的高和真排出来的一样高：平板分栏的一格在动画里先问它们多高、照着排
 * 终端（TerminalDeck.kt 的 PaneColumn），答得不一样时动画完了终端跳一下
 */
class RowHeightTest {
    /** 一样东西：一行排完要 full 宽，窄了折行，最多 most 行（再长的截掉），一行 tall 高；full 是 0 的是空的 */
    private class Piece(private val full: Int, private val tall: Int = 20, private val most: Int = Int.MAX_VALUE) : Measurable {
        override val parentData: Any? = null

        private fun height(width: Int): Int = if (full == 0) 0 else tall * minOf((full - 1) / maxOf(width, 1) + 1, most)

        override fun measure(constraints: Constraints): Placeable = Placed(minOf(full, constraints.maxWidth), height(constraints.maxWidth))
        override fun minIntrinsicWidth(height: Int): Int = minOf(full, 20)
        override fun maxIntrinsicWidth(height: Int): Int = full
        override fun minIntrinsicHeight(width: Int): Int = height(width)
        override fun maxIntrinsicHeight(width: Int): Int = height(width)
    }

    private class Placed(w: Int, h: Int) : Placeable() {
        init {
            measuredSize = IntSize(w, h)
        }

        override fun get(alignmentLine: AlignmentLine): Int = AlignmentLine.Unspecified
        override fun placeAt(position: IntOffset, zIndex: Float, layerBlock: (GraphicsLayerScope.() -> Unit)?) = Unit
    }

    private object Scope : MeasureScope {
        override val density = 1f
        override val fontScale = 1f
        override val layoutDirection = LayoutDirection.Ltr
    }

    private fun asked(p: MeasurePolicy, parts: List<Measurable>, width: Int): Int = with(p) { Scope.minIntrinsicHeight(parts, width) }

    private fun laidOut(p: MeasurePolicy, parts: List<Measurable>, width: Int): Int = with(p) { Scope.measure(parts, Constraints(maxWidth = width)).height }

    @Test
    fun theSentenceAndItsButton() {
        val p = BelowIfTightPolicy(spacing = 10, below = 8)
        for (words in listOf(60, 200, 430)) for (button in listOf(0, 90, 160)) for (width in 100..700) {
            val parts = listOf(Piece(words), Piece(button, tall = 30))
            assertEquals("字 $words、按钮 $button、宽 $width", laidOut(p, parts, width), asked(p, parts, width))
        }
        // 200 + 10 + 90：正好放得下是一行的高，差一点就是两行的
        val parts = listOf(Piece(200), Piece(90, tall = 30))
        assertEquals(listOf(30, 20 + 8 + 30), listOf(300, 299).map { asked(p, parts, it) })
        // 没有按钮的不多留一行
        assertEquals(20, asked(p, listOf(Piece(200), Piece(0)), 200))
    }

    @Test
    fun theReviewStrip() {
        val p = StripRowsPolicy(gap = 10, minFirst = 80, indent = 28, rowGap = 6)
        for (head in listOf(120, 260)) for (first in listOf(0, 70, 500)) for (buttons in listOf(0, 180)) for (width in 200..700) {
            val parts = listOf(Piece(head), Piece(first, most = 1), Piece(first, most = 2), Piece(buttons, tall = 30))
            assertEquals("说明 $head、第一条 $first、按钮 $buttons、宽 $width", laidOut(p, parts, width), asked(p, parts, width))
        }
    }
}
