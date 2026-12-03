// 图标：自己画的几个线条图标（照 iPhone 用的 SF Symbols 的样子：qrcode.viewfinder、gearshape、desktopcomputer……），
// 不另外引 Material 的图标库。24 × 24 的格子，线宽 1.8
package com.cca.remote.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

enum class Glyph {
    Gear, Qr, Computer, Sparkles, Info, Warning, WarningFill, NoSign, Chevron, Eye, Camera, CheckFill, Handle, Back, Paste,

    // App 有新版本（arrow.down.circle：Mac App 页顶「cca 有新版本」的那一个）
    Download,

    // 终端那一页（command、arrow.left…、keyboard.chevron.compact.down、keyboard、stop.circle、ellipsis.circle、
    // arrow.up.left.and.arrow.down.right、arrow.down.right.and.arrow.up.left、xmark.circle、doc.on.doc）
    Command, ArrowLeft, ArrowDown, ArrowUp, ArrowRight, KeyboardDown, Keyboard, Stop, Ellipsis, Expand, Contract, XCircle, Copy,
}

/** 一个图标（读屏不念：要念的由外面的按钮、行说） */
@Composable
fun GlyphIcon(g: Glyph, modifier: Modifier = Modifier, tint: Color = LocalContentColor.current, size: Dp = 24.dp) {
    Canvas(modifier.size(size)) { drawGlyph(g, tint) }
}

fun DrawScope.drawGlyph(g: Glyph, c: Color) {
    val u = size.minDimension / 24f
    val line = Stroke(width = 1.8f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)

    fun pt(x: Float, y: Float) = Offset(x * u, y * u)

    fun poly(vararg xy: Float, close: Boolean = false): Path =
        Path().apply {
            moveTo(xy[0] * u, xy[1] * u)
            var i = 2
            while (i < xy.size) {
                lineTo(xy[i] * u, xy[i + 1] * u)
                i += 2
            }
            if (close) close()
        }

    fun box(x0: Float, y0: Float, x1: Float, y1: Float, r: Float, fill: Boolean = false) =
        drawRoundRect(c, pt(x0, y0), Size((x1 - x0) * u, (y1 - y0) * u), CornerRadius(r * u), style = if (fill) Fill else line)

    fun ring(x: Float, y: Float, r: Float) = drawCircle(c, r * u, pt(x, y), style = line)

    fun dot(x: Float, y: Float, r: Float, color: Color = c) = drawCircle(color, r * u, pt(x, y))

    // 四角星（sparkles）：中心、半径
    fun star(x: Float, y: Float, r: Float) {
        val k = r * 0.1f
        val p = Path().apply {
            moveTo(x * u, (y - r) * u)
            quadraticTo((x + k) * u, (y - k) * u, (x + r) * u, y * u)
            quadraticTo((x + k) * u, (y + k) * u, x * u, (y + r) * u)
            quadraticTo((x - k) * u, (y + k) * u, (x - r) * u, y * u)
            quadraticTo((x - k) * u, (y - k) * u, x * u, (y - r) * u)
            close()
        }
        drawPath(p, c)
    }

    when (g) {
        Glyph.Gear -> {
            ring(12f, 12f, 6.6f)
            ring(12f, 12f, 2.6f)
            val tooth = Stroke(width = 2.8f * u, cap = StrokeCap.Round)
            for (i in 0 until 8) {
                val a = i * PI / 4
                val dx = cos(a).toFloat()
                val dy = sin(a).toFloat()
                drawLine(c, pt(12f + 7.4f * dx, 12f + 7.4f * dy), pt(12f + 9.6f * dx, 12f + 9.6f * dy), tooth.width, StrokeCap.Round)
            }
        }
        Glyph.Qr -> {
            drawPath(poly(3f, 8f, 3f, 3f, 8f, 3f), c, style = line)
            drawPath(poly(16f, 3f, 21f, 3f, 21f, 8f), c, style = line)
            drawPath(poly(21f, 16f, 21f, 21f, 16f, 21f), c, style = line)
            drawPath(poly(8f, 21f, 3f, 21f, 3f, 16f), c, style = line)
            box(7f, 7f, 10.6f, 10.6f, 0.8f, fill = true)
            box(13.4f, 7f, 17f, 10.6f, 0.8f, fill = true)
            box(7f, 13.4f, 10.6f, 17f, 0.8f, fill = true)
            box(13.8f, 13.8f, 16.6f, 16.6f, 0.6f, fill = true)
        }
        Glyph.Computer -> {
            box(3f, 4.5f, 21f, 15.5f, 2f)
            drawPath(poly(12f, 15.5f, 12f, 19.5f), c, style = line)
            drawPath(poly(8f, 19.5f, 16f, 19.5f), c, style = line)
        }
        Glyph.Sparkles -> {
            star(10f, 13.5f, 8f)
            star(18.6f, 5.4f, 3.2f)
        }
        Glyph.Info -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(12f, 10.8f, 12f, 16.6f), c, style = line)
            dot(12f, 7.6f, 1.2f)
        }
        Glyph.Warning -> {
            drawPath(poly(12f, 3.6f, 21.2f, 19.6f, 2.8f, 19.6f, close = true), c, style = line)
            drawPath(poly(12f, 9.6f, 12f, 13.8f), c, style = line)
            dot(12f, 16.6f, 1.15f)
        }
        Glyph.WarningFill -> {
            val t = poly(12f, 3f, 21.8f, 20f, 2.2f, 20f, close = true)
            drawPath(t, c)
            drawPath(t, c, style = Stroke(width = 2f * u, join = StrokeJoin.Round))
            drawLine(Color.White, pt(12f, 9.4f), pt(12f, 14f), 2.2f * u, StrokeCap.Round)
            dot(12f, 17f, 1.3f, Color.White)
        }
        Glyph.NoSign -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(5.5f, 5.5f, 18.5f, 18.5f), c, style = line)
        }
        Glyph.Download -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(12f, 7.2f, 12f, 16.4f), c, style = line)
            drawPath(poly(8.2f, 12.8f, 12f, 16.6f, 15.8f, 12.8f), c, style = line)
        }
        Glyph.Chevron -> drawPath(poly(9.5f, 5.5f, 15.5f, 12f, 9.5f, 18.5f), c, style = Stroke(width = 2.2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
        Glyph.Eye -> {
            val e = Path().apply {
                moveTo(2.5f * u, 12f * u)
                cubicTo(5.5f * u, 6.2f * u, 18.5f * u, 6.2f * u, 21.5f * u, 12f * u)
                cubicTo(18.5f * u, 17.8f * u, 5.5f * u, 17.8f * u, 2.5f * u, 12f * u)
                close()
            }
            drawPath(e, c, style = line)
            ring(12f, 12f, 2.9f)
        }
        Glyph.Camera -> {
            box(2.5f, 7f, 21.5f, 19.5f, 2.5f)
            drawPath(poly(8f, 7f, 9.6f, 4.5f, 14.4f, 4.5f, 16f, 7f), c, style = line)
            ring(12f, 13.2f, 3.6f)
        }
        Glyph.CheckFill -> {
            dot(12f, 12f, 11f)
            drawPath(poly(7f, 12.4f, 10.6f, 16f, 17.2f, 8.8f), Color.White, style = Stroke(width = 2.4f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        Glyph.Handle -> for (y in listOf(8f, 12f, 16f)) drawPath(poly(4.5f, y, 19.5f, y), c, style = line)
        Glyph.Back -> {
            val s = Stroke(width = 2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawPath(poly(20f, 12f, 4.5f, 12f), c, style = s)
            drawPath(poly(11f, 5.5f, 4.5f, 12f, 11f, 18.5f), c, style = s)
        }
        Glyph.Paste -> {
            box(5f, 4.5f, 19f, 21f, 2f)
            box(8.5f, 2.6f, 15.5f, 6.4f, 1.2f)
        }
        Glyph.Command -> {
            // 四个角上的圈各缺朝里的那四分之一，接上中间方框的四条边
            for ((x, y, start) in listOf(Triple(6.5f, 6.5f, 90f), Triple(17.5f, 6.5f, 180f), Triple(6.5f, 17.5f, 0f), Triple(17.5f, 17.5f, 270f))) {
                drawArc(c, start, 270f, false, pt(x - 2.5f, y - 2.5f), Size(5f * u, 5f * u), style = line)
            }
            drawPath(poly(9f, 6.5f, 9f, 17.5f), c, style = line)
            drawPath(poly(15f, 6.5f, 15f, 17.5f), c, style = line)
            drawPath(poly(6.5f, 9f, 17.5f, 9f), c, style = line)
            drawPath(poly(6.5f, 15f, 17.5f, 15f), c, style = line)
        }
        Glyph.ArrowLeft, Glyph.ArrowRight, Glyph.ArrowUp, Glyph.ArrowDown -> {
            val s = Stroke(width = 2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            when (g) {
                Glyph.ArrowLeft -> {
                    drawPath(poly(19f, 12f, 5f, 12f), c, style = s)
                    drawPath(poly(11f, 6f, 5f, 12f, 11f, 18f), c, style = s)
                }
                Glyph.ArrowRight -> {
                    drawPath(poly(5f, 12f, 19f, 12f), c, style = s)
                    drawPath(poly(13f, 6f, 19f, 12f, 13f, 18f), c, style = s)
                }
                Glyph.ArrowUp -> {
                    drawPath(poly(12f, 19f, 12f, 5f), c, style = s)
                    drawPath(poly(6f, 11f, 12f, 5f, 18f, 11f), c, style = s)
                }
                else -> {
                    drawPath(poly(12f, 5f, 12f, 19f), c, style = s)
                    drawPath(poly(6f, 13f, 12f, 19f, 18f, 13f), c, style = s)
                }
            }
        }
        Glyph.KeyboardDown -> {
            box(2.5f, 3f, 21.5f, 15f, 2f)
            for (y in listOf(6.8f, 9.6f)) for (x in listOf(6.5f, 10f, 13.5f, 17f)) dot(x, y, 0.9f)
            drawPath(poly(8.5f, 12.4f, 15.5f, 12.4f), c, style = line)
            drawPath(poly(9f, 18.2f, 12f, 20.8f, 15f, 18.2f), c, style = line)
        }
        Glyph.Keyboard -> {
            box(2.5f, 5.5f, 21.5f, 18.5f, 2f)
            for (y in listOf(9.2f, 12.2f)) for (x in listOf(6.5f, 10f, 13.5f, 17f)) dot(x, y, 0.9f)
            drawPath(poly(8.5f, 15.2f, 15.5f, 15.2f), c, style = line)
        }
        Glyph.Stop -> {
            ring(12f, 12f, 9.2f)
            box(8.7f, 8.7f, 15.3f, 15.3f, 1.2f, fill = true)
        }
        Glyph.Ellipsis -> {
            ring(12f, 12f, 9.2f)
            for (x in listOf(7.8f, 12f, 16.2f)) dot(x, 12f, 1.25f)
        }
        Glyph.Expand -> {
            drawPath(poly(4.5f, 10f, 4.5f, 4.5f, 10f, 4.5f), c, style = line)
            drawPath(poly(4.5f, 4.5f, 10.5f, 10.5f), c, style = line)
            drawPath(poly(19.5f, 14f, 19.5f, 19.5f, 14f, 19.5f), c, style = line)
            drawPath(poly(19.5f, 19.5f, 13.5f, 13.5f), c, style = line)
        }
        Glyph.Contract -> {
            drawPath(poly(4.5f, 10.5f, 10.5f, 10.5f, 10.5f, 4.5f), c, style = line)
            drawPath(poly(10.5f, 10.5f, 4f, 4f), c, style = line)
            drawPath(poly(19.5f, 13.5f, 13.5f, 13.5f, 13.5f, 19.5f), c, style = line)
            drawPath(poly(13.5f, 13.5f, 20f, 20f), c, style = line)
        }
        Glyph.XCircle -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(8.6f, 8.6f, 15.4f, 15.4f), c, style = line)
            drawPath(poly(15.4f, 8.6f, 8.6f, 15.4f), c, style = line)
        }
        Glyph.Copy -> {
            drawPath(poly(4.5f, 16.5f, 4.5f, 3.5f, 15.5f, 3.5f), c, style = line)
            box(8f, 7f, 19.5f, 21f, 2f)
        }
    }
}
