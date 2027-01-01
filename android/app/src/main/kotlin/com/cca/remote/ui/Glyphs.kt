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
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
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

    // 按键条上的回车（return）、终端的菜单里的「一直显示按键条」（rectangle.bottomthird.inset.filled）
    Return, BarBottom,

    // 底下的五个位置（square.grid.2x2、chart.bar、dollarsign.circle、terminal、person.3）
    Grid, ChartBar, Dollar, Terminal, People,

    // 账号的几页：头像（person.fill、key.fill）、菜单里选着的（checkmark）、筛选的胶囊（chevron.up.chevron.down）、紧凑的样子（list.bullet）、
    // 折合金额页「不在列表里的账号」那一行（person）、账号页「Team 不再分配这个账号」那一块（person.crop.circle.badge.minus）
    PersonFill, KeyFill, Check, UpDown, List, Person, PersonMinus,

    // 记号（clock、clock.badge.exclamationmark、ticket、ticket.fill、hourglass、hourglass.circle.fill、macwindow、moon.zzz.fill、
    // bolt.circle.fill、key.horizontal、hand.raised、questionmark、person.crop.circle、person.crop.circle.badge.questionmark、
    // arrow.up.circle、arrow.triangle.swap、checkmark.circle、info.circle.fill、exclamationmark.circle.fill、xmark.octagon.fill、
    // exclamationmark.octagon、tablecells、exclamationmark.arrow.triangle.2.circlepath）
    Clock, ClockAlert, Ticket, TicketFill, Hourglass, HourglassFill, Window, MoonZzz, Bolt, Key, Hand, Question, PersonCircle,
    PersonQuestion, Upload, Swap, CheckCircle, InfoFill, ExclamationFill, OctagonX, Octagon, Table, Sync,

    // 远程启动、远程管理（arrow.clockwise、arrow.counterclockwise、arrow.up.arrow.down、arrow.uturn.backward、play.circle、pause.circle、
    // eye.slash、equal.circle、plus.circle、pencil）
    Refresh, ResetArrow, Reorder, Undo, Play, Pause, EyeSlash, Equal, Plus, Pencil,

    // 平板的分栏（rectangle、rectangle.split.2x1、sidebar.left、arrow.right.circle：切换到它的终端）
    Rect, Split, Sidebar, ArrowCircle,

    // 新手引导：教程的要点、设置里的「帮助」、提示卡片（lock.shield、hand.tap、hand.pinch、calendar、bell.badge、book、lightbulb）
    LockShield, HandTap, HandPinch, Calendar, Bell, Book, Lightbulb,

    // 账号页「模型检测」的「检测模型」（brain.head.profile）、电脑名字右边的「⋯」里的「模型检测的阈值」（gauge.with.dots.needle.50percent）
    Brain, Gauge,

    // 终端的菜单里怎么连着的（wifi：局域网直连，server.rack：经服务器中转）；电脑的「⋯」里局域网直连的开关（wifi、wifi.slash）、
    // 普通屏幕的开关（rectangle.inset.filled、text.alignleft）
    Wifi, WifiSlash, Server, RectFill, TextLeft,

    // 多账号协作：领队那一行的「看板」（list.bullet.rectangle）、电脑的「⋯」里的「判别器…」（arrow.triangle.branch）
    Board, Branch,

    // 共享与同步：Team 的浏览器服务（globe）
    Globe,

    // 所有账号的浏览器：自动同步到云端（icloud）、「全部同步」（arrow.triangle.2.circlepath.icloud）
    Cloud, CloudSync,

    // 评审导图：请谁评审那一行的「更换」（slider.horizontal.3）、并行评审关着（circle.dashed）；评审的意见等着定交不交：终端上面那一排、
    // 会话列表里那一行（text.bubble）；Claude 墓碑（archivebox）
    Sliders, CircleDashed, Bubble, Archive,

    // Claude 墓碑：来源的自养、外采、没标记（leaf.fill、cart.fill、questionmark.circle），回到全部账号的叉、能点开的小箭头、一行后面的「⋯」
    // （xmark、chevron.down、ellipsis：没有外面的圈）
    Leaf, Cart, QuestionCircle, Cross, Down, Dots,

    // 新建会话的「选择项目」：一个项目（folder）、按名字查找（magnifyingglass）
    Folder, Search,

    // 定时任务：删除（trash）、去掉一个时间（minus.circle）
    Trash, Minus,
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

    fun curve(vararg xy: Float): Path =
        Path().apply {
            moveTo(xy[0] * u, xy[1] * u)
            var i = 2
            while (i + 5 < xy.size) {
                cubicTo(xy[i] * u, xy[i + 1] * u, xy[i + 2] * u, xy[i + 3] * u, xy[i + 4] * u, xy[i + 5] * u)
                i += 6
            }
        }

    // 填满的圆上一个白色的记号（xxx.circle.fill）
    fun disc() = dot(12f, 12f, 11f)

    val white = Stroke(width = 2.4f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)

    // 八角形（octagon）：外接圆的半径
    fun octagon(r: Float): Path {
        val p = Path()
        for (i in 0 until 8) {
            val a = PI / 8 + i * PI / 4
            val x = (12 + r * cos(a)).toFloat() * u
            val y = (12 + r * sin(a)).toFloat() * u
            if (i == 0) p.moveTo(x, y) else p.lineTo(x, y)
        }
        p.close()
        return p
    }

    // 小票（ticket）：左右两边中间各一个半圆的缺口
    fun ticket(): Path =
        Path().apply {
            moveTo(3f * u, 6.5f * u)
            lineTo(21f * u, 6.5f * u)
            lineTo(21f * u, 9.6f * u)
            quadraticTo(18.4f * u, 12f * u, 21f * u, 14.4f * u)
            lineTo(21f * u, 17.5f * u)
            lineTo(3f * u, 17.5f * u)
            lineTo(3f * u, 14.4f * u)
            quadraticTo(5.6f * u, 12f * u, 3f * u, 9.6f * u)
            close()
        }

    // 人（person.crop.circle 里的）：头、肩
    fun person(x: Float, head: Float, r: Float, shoulders: Float, w: Float) {
        ring(x, head, r)
        drawPath(curve(x - w, shoulders + w * 0.55f, x - w * 0.8f, shoulders + 0.6f, x - w * 0.42f, shoulders, x, shoulders, x + w * 0.42f, shoulders, x + w * 0.8f, shoulders + 0.6f, x + w, shoulders + w * 0.55f), c, style = line)
    }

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
        Glyph.Return -> {
            // 回车键上的那个箭头：从右上往下，拐向左
            val s = Stroke(width = 2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawPath(poly(19f, 6f, 19f, 14f, 5f, 14f), c, style = s)
            drawPath(poly(10f, 9f, 5f, 14f, 10f, 19f), c, style = s)
        }
        Glyph.BarBottom -> {
            // 一块屏幕，下面三分之一是实心的一条
            box(2.5f, 5f, 21.5f, 19f, 2.5f)
            box(5.6f, 12.6f, 18.4f, 15.9f, 1f, fill = true)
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
        Glyph.Grid -> {
            box(3.5f, 3.5f, 10.5f, 10.5f, 2f)
            box(13.5f, 3.5f, 20.5f, 10.5f, 2f)
            box(3.5f, 13.5f, 10.5f, 20.5f, 2f)
            box(13.5f, 13.5f, 20.5f, 20.5f, 2f)
        }
        Glyph.ChartBar -> {
            box(3.8f, 12.5f, 8.2f, 20.5f, 1.4f)
            box(9.8f, 3.5f, 14.2f, 20.5f, 1.4f)
            box(15.8f, 8f, 20.2f, 20.5f, 1.4f)
        }
        Glyph.Dollar -> {
            ring(12f, 12f, 9.2f)
            val s = Stroke(width = 1.6f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawPath(poly(12f, 5.6f, 12f, 18.4f), c, style = s)
            drawPath(curve(15f, 9.1f, 14.5f, 8f, 13.4f, 7.6f, 12f, 7.6f, 10.3f, 7.6f, 9.1f, 8.5f, 9.1f, 9.8f, 9.1f, 11.3f, 10.6f, 11.7f, 12f, 12f, 13.6f, 12.3f, 15f, 12.8f, 15f, 14.3f, 15f, 15.7f, 13.7f, 16.4f, 12f, 16.4f, 10.5f, 16.4f, 9.4f, 15.9f, 8.9f, 14.8f), c, style = s)
        }
        Glyph.Terminal -> {
            box(2.5f, 4f, 21.5f, 20f, 2.5f)
            drawPath(poly(6.5f, 9f, 9.5f, 12f, 6.5f, 15f), c, style = line)
            drawPath(poly(11.5f, 15f, 16.5f, 15f), c, style = line)
        }
        Glyph.People -> {
            // 两边的两个在中间那个后面：中间那个周围空出一圈
            val front = Path().apply {
                addOval(androidx.compose.ui.geometry.Rect(pt(7.1f, 3.1f), Size(9.8f * u, 9.8f * u)))
                addRoundRect(RoundRect(5.2f * u, 11.4f * u, 18.8f * u, 21f * u, CornerRadius(6f * u)))
            }
            clipPath(front, ClipOp.Difference) {
                person(4.6f, 9.6f, 2.2f, 13.6f, 3.2f)
                person(19.4f, 9.6f, 2.2f, 13.6f, 3.2f)
            }
            person(12f, 8f, 3.1f, 13.4f, 5.4f)
        }
        Glyph.PersonFill -> {
            dot(12f, 7.6f, 4.3f)
            val body = Path().apply {
                moveTo(4f * u, 21f * u)
                lineTo(4f * u, 19.6f * u)
                cubicTo(4f * u, 15.7f * u, 7.6f * u, 13.6f * u, 12f * u, 13.6f * u)
                cubicTo(16.4f * u, 13.6f * u, 20f * u, 15.7f * u, 20f * u, 19.6f * u)
                lineTo(20f * u, 21f * u)
                close()
            }
            drawPath(body, c)
        }
        Glyph.KeyFill -> {
            val head = Path().apply {
                addOval(androidx.compose.ui.geometry.Rect(pt(2f, 6.6f), Size(10.8f * u, 10.8f * u)))
                addOval(androidx.compose.ui.geometry.Rect(pt(4.6f, 10.2f), Size(3.6f * u, 3.6f * u)))
                fillType = PathFillType.EvenOdd
            }
            drawPath(head, c)
            box(12.2f, 10.7f, 21.5f, 13.3f, 0.8f, fill = true)
            box(16.6f, 12f, 18.4f, 16.2f, 0.6f, fill = true)
            box(19.7f, 12f, 21.5f, 15.4f, 0.6f, fill = true)
        }
        Glyph.Check -> drawPath(poly(5f, 12.5f, 10f, 17.5f, 19f, 7f), c, style = Stroke(width = 2.2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
        Glyph.UpDown -> {
            val s = Stroke(width = 2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawPath(poly(7.5f, 9.5f, 12f, 5f, 16.5f, 9.5f), c, style = s)
            drawPath(poly(7.5f, 14.5f, 12f, 19f, 16.5f, 14.5f), c, style = s)
        }
        Glyph.List -> for (y in listOf(6.5f, 12f, 17.5f)) {
            dot(4.8f, y, 1.4f)
            drawPath(poly(9f, y, 20.5f, y), c, style = line)
        }
        Glyph.Clock -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(12f, 6.8f, 12f, 12f, 15.6f, 14.2f), c, style = line)
        }
        Glyph.ClockAlert -> {
            ring(10f, 12.6f, 7.8f)
            drawPath(poly(10f, 8.6f, 10f, 12.6f, 12.8f, 14.4f), c, style = line)
            drawPath(poly(21f, 3.5f, 21f, 9.8f), c, style = Stroke(width = 2.2f * u, cap = StrokeCap.Round))
            dot(21f, 13.4f, 1.3f)
        }
        Glyph.Ticket -> {
            drawPath(ticket(), c, style = line)
            for (y in listOf(9.4f, 12f, 14.6f)) dot(15.5f, y, 0.8f)
        }
        Glyph.TicketFill -> drawPath(ticket(), c)
        Glyph.Hourglass -> {
            drawPath(poly(7f, 3.5f, 17f, 3.5f), c, style = line)
            drawPath(poly(7f, 20.5f, 17f, 20.5f), c, style = line)
            drawPath(curve(8.6f, 3.5f, 8.6f, 8.2f, 12f, 9.6f, 12f, 12f, 12f, 14.4f, 8.6f, 15.8f, 8.6f, 20.5f), c, style = line)
            drawPath(curve(15.4f, 3.5f, 15.4f, 8.2f, 12f, 9.6f, 12f, 12f, 12f, 14.4f, 15.4f, 15.8f, 15.4f, 20.5f), c, style = line)
            drawPath(poly(10f, 19.6f, 14f, 19.6f, 12f, 16.6f, close = true), c)
        }
        Glyph.HourglassFill -> {
            disc()
            val sand = Path().apply {
                moveTo(8.4f * u, 6.6f * u)
                lineTo(15.6f * u, 6.6f * u)
                lineTo(12f * u, 12f * u)
                lineTo(15.6f * u, 17.4f * u)
                lineTo(8.4f * u, 17.4f * u)
                lineTo(12f * u, 12f * u)
                close()
            }
            drawPath(sand, Color.White)
            drawPath(poly(7.4f, 6.6f, 16.6f, 6.6f), Color.White, style = Stroke(width = 1.6f * u, cap = StrokeCap.Round))
            drawPath(poly(7.4f, 17.4f, 16.6f, 17.4f), Color.White, style = Stroke(width = 1.6f * u, cap = StrokeCap.Round))
        }
        Glyph.Window -> {
            box(2.5f, 4.5f, 21.5f, 19.5f, 2.5f)
            drawPath(poly(2.5f, 8.8f, 21.5f, 8.8f), c, style = line)
            for (x in listOf(5.4f, 7.7f, 10f)) dot(x, 6.65f, 0.8f)
        }
        Glyph.MoonZzz -> {
            val outer = Path().apply { addOval(androidx.compose.ui.geometry.Rect(pt(2f, 6f), Size(15f * u, 15f * u))) }
            val bite = Path().apply { addOval(androidx.compose.ui.geometry.Rect(pt(7.4f, 2.6f), Size(13f * u, 13f * u))) }
            drawPath(Path.combine(PathOperation.Difference, outer, bite), c)
            val z = Stroke(width = 1.5f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawPath(poly(15.4f, 2.6f, 19f, 2.6f, 15.4f, 6.2f, 19f, 6.2f), c, style = z)
            drawPath(poly(19.4f, 8.8f, 21.8f, 8.8f, 19.4f, 11.2f, 21.8f, 11.2f), c, style = z)
        }
        Glyph.Bolt -> {
            disc()
            drawPath(poly(13.4f, 4.6f, 7.2f, 13.2f, 11.4f, 13.2f, 10.6f, 19.4f, 16.8f, 10.6f, 12.6f, 10.6f, close = true), Color.White)
        }
        Glyph.Key -> {
            ring(7f, 12f, 4.2f)
            dot(6.2f, 12f, 1.1f)
            drawPath(poly(11.2f, 12f, 21f, 12f), c, style = line)
            drawPath(poly(16.8f, 12f, 16.8f, 15.2f), c, style = line)
            drawPath(poly(20f, 12f, 20f, 14.6f), c, style = line)
        }
        Glyph.Hand -> {
            box(7.2f, 10.2f, 18.2f, 21f, 4.4f)
            for ((x, top) in listOf(8.9f to 5.4f, 11.8f to 3.6f, 14.7f to 4.2f, 17.4f to 6.6f)) drawPath(poly(x, 11.4f, x, top), c, style = line)
            drawPath(poly(7.4f, 15.4f, 4.6f, 12.2f), c, style = line)
        }
        Glyph.Question -> {
            drawPath(curve(8.4f, 8.6f, 8.4f, 6.3f, 10.1f, 4.8f, 12.1f, 4.8f, 14.2f, 4.8f, 15.8f, 6.3f, 15.8f, 8.3f, 15.8f, 10.2f, 14.5f, 11f, 13.3f, 11.8f, 12.4f, 12.4f, 12f, 13f, 12f, 14.4f), c, style = Stroke(width = 2.2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
            dot(12f, 18.6f, 1.4f)
        }
        Glyph.PersonCircle -> {
            ring(12f, 12f, 9.2f)
            person(12f, 9.6f, 3.1f, 15.2f, 6f)
        }
        Glyph.Person -> person(12f, 8.2f, 3.8f, 15.6f, 7f)
        Glyph.PersonMinus -> {
            ring(10.4f, 13.4f, 8f)
            person(10.4f, 11.4f, 2.7f, 16.2f, 5.2f)
            drawPath(poly(17.2f, 4.4f, 22f, 4.4f), c, style = line)
        }
        Glyph.PersonQuestion -> {
            ring(10.4f, 13.4f, 8f)
            person(10.4f, 11.4f, 2.7f, 16.2f, 5.2f)
            drawPath(curve(17.6f, 4.2f, 17.6f, 3f, 18.5f, 2.2f, 19.6f, 2.2f, 20.7f, 2.2f, 21.6f, 3f, 21.6f, 4.1f, 21.6f, 5.2f, 20.7f, 5.6f, 20.1f, 6.1f, 19.7f, 6.4f, 19.6f, 6.8f, 19.6f, 7.4f), c, style = Stroke(width = 1.5f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
            dot(19.6f, 9.6f, 0.9f)
        }
        Glyph.Upload -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(12f, 16.8f, 12f, 7.6f), c, style = line)
            drawPath(poly(8.2f, 11.2f, 12f, 7.4f, 15.8f, 11.2f), c, style = line)
        }
        Glyph.Swap -> {
            drawPath(poly(4f, 8f, 18.5f, 8f), c, style = line)
            drawPath(poly(15f, 4.5f, 18.5f, 8f, 15f, 11.5f), c, style = line)
            drawPath(poly(20f, 16f, 5.5f, 16f), c, style = line)
            drawPath(poly(9f, 12.5f, 5.5f, 16f, 9f, 19.5f), c, style = line)
        }
        Glyph.CheckCircle -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(7.6f, 12.3f, 10.6f, 15.3f, 16.4f, 9f), c, style = line)
        }
        Glyph.InfoFill -> {
            disc()
            drawPath(poly(12f, 10.8f, 12f, 17f), Color.White, style = white)
            dot(12f, 7.2f, 1.45f, Color.White)
        }
        Glyph.ExclamationFill -> {
            disc()
            drawPath(poly(12f, 6.6f, 12f, 13.2f), Color.White, style = white)
            dot(12f, 17f, 1.45f, Color.White)
        }
        Glyph.OctagonX -> {
            drawPath(octagon(11f), c)
            drawPath(poly(8.6f, 8.6f, 15.4f, 15.4f), Color.White, style = white)
            drawPath(poly(15.4f, 8.6f, 8.6f, 15.4f), Color.White, style = white)
        }
        Glyph.Octagon -> {
            drawPath(octagon(9.8f), c, style = line)
            drawPath(poly(12f, 7.4f, 12f, 13f), c, style = line)
            dot(12f, 16.4f, 1.15f)
        }
        Glyph.Table -> {
            box(3f, 4.5f, 21f, 19.5f, 2.2f)
            drawPath(poly(3f, 9.5f, 21f, 9.5f), c, style = line)
            drawPath(poly(3f, 14.5f, 21f, 14.5f), c, style = line)
            drawPath(poly(9.5f, 9.5f, 9.5f, 19.5f), c, style = line)
        }
        Glyph.Refresh -> {
            // 缺了右上角的一圈，上面的口上一个朝右的箭头（顺时针）
            drawArc(c, -45f, 315f, false, pt(4.5f, 4.5f), Size(15f * u, 15f * u), style = line)
            drawPath(poly(10.4f, 1.8f, 13.1f, 4.5f, 10.4f, 7.2f), c, style = line)
        }
        Glyph.ResetArrow -> {
            // 和上面的左右相反（逆时针）
            drawArc(c, -90f, 315f, false, pt(4.5f, 4.5f), Size(15f * u, 15f * u), style = line)
            drawPath(poly(13.6f, 1.8f, 10.9f, 4.5f, 13.6f, 7.2f), c, style = line)
        }
        Glyph.Reorder -> {
            drawPath(poly(8f, 19.5f, 8f, 4.5f), c, style = line)
            drawPath(poly(4.5f, 8f, 8f, 4.5f, 11.5f, 8f), c, style = line)
            drawPath(poly(16f, 4.5f, 16f, 19.5f), c, style = line)
            drawPath(poly(12.5f, 16f, 16f, 19.5f, 19.5f, 16f), c, style = line)
        }
        Glyph.Undo -> {
            // 往左的箭头，右边绕一个弯回来
            drawPath(poly(9f, 18.5f, 14.5f, 18.5f), c, style = line)
            drawPath(curve(14.5f, 18.5f, 21.4f, 18.5f, 21.4f, 8.5f, 14.5f, 8.5f), c, style = line)
            drawPath(poly(14.5f, 8.5f, 5f, 8.5f), c, style = line)
            drawPath(poly(8.5f, 5f, 5f, 8.5f, 8.5f, 12f), c, style = line)
        }
        Glyph.Play -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(10f, 8.2f, 16f, 12f, 10f, 15.8f, close = true), c)
        }
        Glyph.Pause -> {
            ring(12f, 12f, 9.2f)
            box(9f, 8.2f, 10.8f, 15.8f, 0.6f, fill = true)
            box(13.2f, 8.2f, 15f, 15.8f, 0.6f, fill = true)
        }
        Glyph.EyeSlash -> {
            val e = Path().apply {
                moveTo(2.5f * u, 12f * u)
                cubicTo(5.5f * u, 6.2f * u, 18.5f * u, 6.2f * u, 21.5f * u, 12f * u)
                cubicTo(18.5f * u, 17.8f * u, 5.5f * u, 17.8f * u, 2.5f * u, 12f * u)
                close()
            }
            drawPath(e, c, style = line)
            ring(12f, 12f, 2.9f)
            drawPath(poly(4.5f, 4.5f, 19.5f, 19.5f), c, style = line)
        }
        Glyph.Equal -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(8.2f, 10f, 15.8f, 10f), c, style = line)
            drawPath(poly(8.2f, 14f, 15.8f, 14f), c, style = line)
        }
        Glyph.Plus -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(12f, 7.6f, 12f, 16.4f), c, style = line)
            drawPath(poly(7.6f, 12f, 16.4f, 12f), c, style = line)
        }
        Glyph.Pencil -> {
            drawPath(poly(4.5f, 19.5f, 6.2f, 15.3f, 15.6f, 5.9f, 18.1f, 8.4f, 8.7f, 17.8f, close = true), c, style = line)
            drawPath(poly(13.9f, 7.6f, 16.4f, 10.1f), c, style = line)
        }
        Glyph.Sync -> {
            // 两条绕圈的箭头，中间一个叹号（内置代理停了）
            drawArc(c, 200f, 130f, false, pt(3.5f, 3.5f), Size(17f * u, 17f * u), style = line)
            drawArc(c, 20f, 130f, false, pt(3.5f, 3.5f), Size(17f * u, 17f * u), style = line)
            drawPath(poly(20.2f, 4.7f, 19.4f, 7.8f, 16.4f, 6.9f), c, style = line)
            drawPath(poly(3.8f, 19.3f, 4.6f, 16.2f, 7.6f, 17.1f), c, style = line)
            drawPath(poly(12f, 8f, 12f, 12.8f), c, style = line)
            dot(12f, 15.8f, 1.15f)
        }
        Glyph.Rect -> box(2.5f, 5f, 21.5f, 19f, 2.5f)
        Glyph.Split -> {
            box(2.5f, 5f, 21.5f, 19f, 2.5f)
            drawPath(poly(12f, 5f, 12f, 19f), c, style = line)
        }
        Glyph.Sidebar -> {
            box(2.5f, 4.5f, 21.5f, 19.5f, 2.5f)
            drawPath(poly(9f, 4.5f, 9f, 19.5f), c, style = line)
            for (y in listOf(8.2f, 10.9f, 13.6f)) drawPath(poly(4.9f, y, 6.6f, y), c, style = line)
        }
        Glyph.ArrowCircle -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(7.4f, 12f, 16.4f, 12f), c, style = line)
            drawPath(poly(12.6f, 8.2f, 16.4f, 12f, 12.6f, 15.8f), c, style = line)
        }
        Glyph.LockShield -> {
            // 盾（上边平、两边往下收成尖），里面一把锁：锁身实心，锁梁一道弧
            val s = Path().apply {
                moveTo(12f * u, 2.6f * u)
                lineTo(19.6f * u, 5.4f * u)
                lineTo(19.6f * u, 11f * u)
                cubicTo(19.6f * u, 15.8f * u, 16.4f * u, 19.4f * u, 12f * u, 21.4f * u)
                cubicTo(7.6f * u, 19.4f * u, 4.4f * u, 15.8f * u, 4.4f * u, 11f * u)
                lineTo(4.4f * u, 5.4f * u)
                close()
            }
            drawPath(s, c, style = line)
            box(9f, 10.8f, 15f, 15.8f, 1f, fill = true)
            drawArc(c, 180f, 180f, false, pt(10.1f, 7.4f), Size(3.8f * u, 6.8f * u), style = Stroke(width = 1.5f * u, cap = StrokeCap.Round))
        }
        Glyph.HandTap -> {
            // 竖着的食指点下去（指尖上面两道短弧），后面几个指节、手掌
            val h = Path().apply {
                moveTo(9.2f * u, 14.6f * u)
                lineTo(9.2f * u, 6.6f * u)
                cubicTo(9.2f * u, 5.8f * u, 9.8f * u, 5.2f * u, 10.6f * u, 5.2f * u)
                cubicTo(11.4f * u, 5.2f * u, 12f * u, 5.8f * u, 12f * u, 6.6f * u)
                lineTo(12f * u, 11.8f * u)
                cubicTo(12f * u, 10.7f * u, 14.6f * u, 10.7f * u, 14.6f * u, 11.9f * u)
                cubicTo(14.6f * u, 11f * u, 17.2f * u, 11f * u, 17.2f * u, 12.4f * u)
                lineTo(17.2f * u, 16.2f * u)
                cubicTo(17.2f * u, 19.2f * u, 15.2f * u, 21.2f * u, 12.4f * u, 21.2f * u)
                lineTo(11.8f * u, 21.2f * u)
                cubicTo(10.2f * u, 21.2f * u, 9f * u, 20.4f * u, 8.2f * u, 19.1f * u)
                lineTo(6.6f * u, 16.3f * u)
                cubicTo(6.1f * u, 15.4f * u, 6.6f * u, 14.4f * u, 7.5f * u, 14.3f * u)
                cubicTo(8.2f * u, 14.2f * u, 8.8f * u, 14.6f * u, 9.2f * u, 15.3f * u)
            }
            drawPath(h, c, style = line)
            val tap = Stroke(width = 1.5f * u, cap = StrokeCap.Round)
            drawArc(c, 200f, 45f, false, pt(6.6f, 2f), Size(8f * u, 8f * u), style = tap)
            drawArc(c, 295f, 45f, false, pt(6.6f, 2f), Size(8f * u, 8f * u), style = tap)
        }
        Glyph.HandPinch -> {
            // 侧着的一只手，食指弯下来和大拇指捏着（食指、指缝、大拇指、手掌、手背一笔，中指的指节另一笔），左边两道短弧
            val h = Path().apply {
                moveTo(15.6f * u, 8.4f * u)
                cubicTo(14.9f * u, 6.6f * u, 13.6f * u, 5.4f * u, 12f * u, 5.8f * u)
                lineTo(7.8f * u, 6.8f * u)
                cubicTo(6.5f * u, 7.2f * u, 6.6f * u, 9.1f * u, 7.9f * u, 8.9f * u)
                lineTo(11.8f * u, 8.2f * u)
                cubicTo(13.3f * u, 7.9f * u, 14.4f * u, 10.1f * u, 14.4f * u, 11.8f * u)
                cubicTo(14.4f * u, 13.6f * u, 12.5f * u, 14.8f * u, 10.7f * u, 13.8f * u)
                lineTo(7.6f * u, 11.6f * u)
                cubicTo(6.6f * u, 10.9f * u, 5.2f * u, 11.8f * u, 5.8f * u, 13f * u)
                lineTo(8.9f * u, 16.3f * u)
                cubicTo(10.7f * u, 18.2f * u, 12.6f * u, 19.1f * u, 15f * u, 19.1f * u)
                cubicTo(18.6f * u, 19.1f * u, 21.2f * u, 16.7f * u, 21.2f * u, 13.4f * u)
                cubicTo(21.2f * u, 11.5f * u, 20.6f * u, 9.6f * u, 20.2f * u, 8f * u)
                cubicTo(19.8f * u, 6.8f * u, 18.5f * u, 6.5f * u, 17.9f * u, 7.6f * u)
            }
            drawPath(h, c, style = line)
            drawPath(curve(14.6f, 6.5f, 15.7f, 5.5f, 17.4f, 5.8f, 18f, 7.9f), c, style = line)
            for (start in listOf(135f, 194f)) drawArc(c, start, 31f, false, pt(2.5f, 2.4f), Size(16.6f * u, 16.6f * u), style = line)
        }
        Glyph.Calendar -> {
            box(3.5f, 5f, 20.5f, 20.5f, 2.6f)
            drawPath(poly(3.5f, 9.6f, 20.5f, 9.6f), c, style = line)
            drawPath(poly(8f, 3f, 8f, 6.6f), c, style = line)
            drawPath(poly(16f, 3f, 16f, 6.6f), c, style = line)
            for (y in listOf(13.2f, 16.8f)) for (x in listOf(8f, 12f, 16f)) dot(x, y, 1.05f)
        }
        Glyph.Bell -> {
            // 铃（右上角挖掉一圈，放实心的角标）
            val bell = Path().apply {
                moveTo(4.8f * u, 17.2f * u)
                lineTo(6.6f * u, 15f * u)
                lineTo(6.6f * u, 10.6f * u)
                cubicTo(6.6f * u, 7.1f * u, 8.9f * u, 4.6f * u, 12f * u, 4.6f * u)
                cubicTo(15.1f * u, 4.6f * u, 17.4f * u, 7.1f * u, 17.4f * u, 10.6f * u)
                lineTo(17.4f * u, 15f * u)
                lineTo(19.2f * u, 17.2f * u)
                close()
            }
            val hole = Path().apply { addOval(androidx.compose.ui.geometry.Rect(pt(13.6f, 0.6f), Size(9.6f * u, 9.6f * u))) }
            clipPath(hole, ClipOp.Difference) {
                drawPath(bell, c, style = line)
                drawArc(c, 0f, 180f, false, pt(9.8f, 17.6f), Size(4.4f * u, 3.6f * u), style = line)
            }
            dot(18.4f, 5.4f, 3f)
        }
        Glyph.Book -> {
            // 打开的书：左右两页，中间书脊
            drawPath(curve(12f, 6.4f, 10f, 4.9f, 6.6f, 4.6f, 3f, 5.4f), c, style = line)
            drawPath(poly(3f, 5.4f, 3f, 18.6f), c, style = line)
            drawPath(curve(3f, 18.6f, 6.6f, 17.8f, 10f, 18.1f, 12f, 19.6f), c, style = line)
            drawPath(curve(12f, 6.4f, 14f, 4.9f, 17.4f, 4.6f, 21f, 5.4f), c, style = line)
            drawPath(poly(21f, 5.4f, 21f, 18.6f), c, style = line)
            drawPath(curve(21f, 18.6f, 17.4f, 17.8f, 14f, 18.1f, 12f, 19.6f), c, style = line)
            drawPath(poly(12f, 6.4f, 12f, 19.6f), c, style = line)
        }
        Glyph.Lightbulb -> {
            val b = Path().apply {
                moveTo(9.3f * u, 16.2f * u)
                cubicTo(9.3f * u, 14.2f * u, 5.8f * u, 12.6f * u, 5.8f * u, 9.2f * u)
                cubicTo(5.8f * u, 5.6f * u, 8.6f * u, 2.8f * u, 12f * u, 2.8f * u)
                cubicTo(15.4f * u, 2.8f * u, 18.2f * u, 5.6f * u, 18.2f * u, 9.2f * u)
                cubicTo(18.2f * u, 12.6f * u, 14.7f * u, 14.2f * u, 14.7f * u, 16.2f * u)
                close()
            }
            drawPath(b, c, style = line)
            drawPath(poly(9.4f, 18.9f, 14.6f, 18.9f), c, style = line)
            drawPath(poly(10.4f, 21.5f, 13.6f, 21.5f), c, style = line)
        }
        Glyph.Gauge -> {
            // 一圈，左右和上半圈几个刻度点，指针朝上（50%）
            ring(12f, 12f, 9.2f)
            for (deg in listOf(180.0, 225.0, 315.0, 360.0)) {
                val a = deg * PI / 180
                dot(12f + 6f * cos(a).toFloat(), 12f + 6f * sin(a).toFloat(), 1.1f)
            }
            drawPath(poly(12f, 12f, 12f, 6.2f), c, style = line)
            dot(12f, 12f, 1.6f)
        }
        Glyph.Wifi, Glyph.WifiSlash -> {
            // 底下一个点，往上三道同心的弧；wifi.slash 再加一道斜线
            for (r in listOf(4.2f, 8.4f, 12.6f)) drawArc(c, 222f, 96f, false, pt(12f - r, 18.5f - r), Size(2 * r * u, 2 * r * u), style = line)
            dot(12f, 18.5f, 1.5f)
            if (g == Glyph.WifiSlash) drawPath(poly(4.5f, 4f, 19.5f, 20f), c, style = line)
        }
        Glyph.Server -> {
            // 一个机柜分三格，每格左边一个灯、右边一道
            box(3f, 3.5f, 21f, 20.5f, 2.5f)
            drawPath(poly(3f, 9.17f, 21f, 9.17f), c, style = line)
            drawPath(poly(3f, 14.83f, 21f, 14.83f), c, style = line)
            for (y in listOf(6.33f, 12f, 17.67f)) {
                dot(6.8f, y, 1.1f)
                drawPath(poly(13.5f, y, 17.5f, y), c, style = line)
            }
        }
        Glyph.RectFill -> {
            box(2.5f, 5f, 21.5f, 19f, 2.5f)
            box(5.6f, 8.1f, 18.4f, 15.9f, 1f, fill = true)
        }
        Glyph.TextLeft -> {
            for ((y, x) in listOf(6f to 20f, 10f to 14.5f, 14f to 20f, 18f to 12f)) drawPath(poly(4f, y, x, y), c, style = line)
        }
        Glyph.Board -> {
            box(2.5f, 4f, 21.5f, 20f, 3f)
            for (y in listOf(8.6f, 12f, 15.4f)) {
                dot(7f, y, 1.15f)
                drawPath(poly(10f, y, 17.5f, y), c, style = line)
            }
        }
        Glyph.Branch -> {
            // 下面一根竖线，到中间分成两股：往左上、往右上，各带一个箭头
            drawPath(poly(12f, 21f, 12f, 12.5f, 5.5f, 6f), c, style = line)
            drawPath(poly(12f, 12.5f, 18.5f, 6f), c, style = line)
            drawPath(poly(5.5f, 10.5f, 5.5f, 6f, 10f, 6f), c, style = line)
            drawPath(poly(14f, 6f, 18.5f, 6f, 18.5f, 10.5f), c, style = line)
        }
        Glyph.Globe -> {
            // 一个圆，中间一条经线圈、一道赤道，上下各一道纬线
            ring(12f, 12f, 9f)
            drawOval(c, pt(8f, 3f), Size(8f * u, 18f * u), style = line)
            drawPath(poly(3f, 12f, 21f, 12f), c, style = line)
            for (y in listOf(7.2f, 16.8f)) drawPath(poly(4.4f, y, 19.6f, y), c, style = line)
        }
        Glyph.Cloud, Glyph.CloudSync -> {
            // 一朵云：左边一团小的、上面一团大的、右边一团小的，底下是平的
            drawPath(
                curve(
                    7f, 18.5f, 4.5f, 18.5f, 2.5f, 16.6f, 2.5f, 14.2f, 2.5f, 12f, 4.2f, 10.2f, 6.4f, 9.9f, 7.2f, 7.3f, 9.5f, 5.5f, 12.2f, 5.5f,
                    15.4f, 5.5f, 18f, 7.9f, 18.3f, 11f, 20.1f, 11.3f, 21.5f, 12.8f, 21.5f, 14.7f, 21.5f, 16.8f, 19.8f, 18.5f, 17.7f, 18.5f,
                ).apply { close() },
                c, style = line,
            )
            if (g == Glyph.CloudSync) {
                // 云里两条绕圈的箭头（Sync 的那两条缩小，没有叹号；细一点的线：小图标上不糊成一团）
                val thin = Stroke(width = 1.4f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
                drawArc(c, 200f, 130f, false, pt(8.6f, 10f), Size(6.8f * u, 6.8f * u), style = thin)
                drawArc(c, 20f, 130f, false, pt(8.6f, 10f), Size(6.8f * u, 6.8f * u), style = thin)
                drawPath(poly(15.3f, 10.5f, 15f, 11.7f, 13.8f, 11.4f), c, style = thin)
                drawPath(poly(8.7f, 16.3f, 9f, 15.1f, 10.2f, 15.4f), c, style = thin)
            }
        }
        Glyph.Sliders -> {
            // 三道横线，每道上一个圈（滑块）
            for ((y, x) in listOf(6f to 15f, 12f to 8.5f, 18f to 15f)) {
                drawPath(poly(3f, y, x - 2.4f, y), c, style = line)
                drawPath(poly(x + 2.4f, y, 21f, y), c, style = line)
                ring(x, y, 2.4f)
            }
        }
        Glyph.Bubble -> {
            // 圆角的对话框，左下角一个小尾巴，里面两行字
            box(2.5f, 3.5f, 21.5f, 16.5f, 4f)
            drawPath(poly(7f, 16.5f, 6f, 21f, 11.5f, 16.5f), c, style = line)
            drawPath(poly(7f, 8.2f, 17f, 8.2f), c, style = line)
            drawPath(poly(7f, 11.8f, 13.5f, 11.8f), c, style = line)
        }
        Glyph.CircleDashed -> {
            // 虚线的圈：八小段弧
            for (i in 0 until 8) drawArc(c, i * 45f + 11.5f, 22f, false, pt(2.8f, 2.8f), Size(18.4f * u, 18.4f * u), style = line)
        }
        Glyph.Brain -> {
            // 侧面的头（脸朝右：后脑、头顶、额头、鼻子、下巴、脖子），里面一个脑子（细一点的线：小图标上不糊成一团）
            val head = Path().apply {
                moveTo(7.6f * u, 21.4f * u)
                lineTo(7.6f * u, 17.6f * u)
                cubicTo(4.9f * u, 15.8f * u, 3.9f * u, 12.8f * u, 4.1f * u, 9.8f * u)
                cubicTo(4.4f * u, 5.6f * u, 7.7f * u, 2.8f * u, 11.7f * u, 2.8f * u)
                cubicTo(15.8f * u, 2.8f * u, 18.9f * u, 5.7f * u, 19f * u, 9.4f * u)
                lineTo(20.7f * u, 12.7f * u)
                lineTo(19.3f * u, 13.4f * u)
                lineTo(19.3f * u, 15.6f * u)
                cubicTo(19.3f * u, 16.6f * u, 18.5f * u, 17.3f * u, 17.5f * u, 17.3f * u)
                lineTo(15.4f * u, 17.3f * u)
                lineTo(15.4f * u, 21.4f * u)
            }
            drawPath(head, c, style = line)
            val thin = Stroke(width = 1.35f * u, cap = StrokeCap.Round, join = StrokeJoin.Round)
            val brain = Path().apply {
                moveTo(8.6f * u, 11.6f * u)
                cubicTo(7.4f * u, 11.4f * u, 7.1f * u, 9.7f * u, 8.1f * u, 9.1f * u)
                cubicTo(7.9f * u, 7.4f * u, 9.6f * u, 6.4f * u, 10.9f * u, 7.1f * u)
                cubicTo(11.6f * u, 5.9f * u, 13.6f * u, 5.9f * u, 14.2f * u, 7.2f * u)
                cubicTo(15.6f * u, 6.9f * u, 16.8f * u, 8.1f * u, 16.2f * u, 9.4f * u)
                cubicTo(17f * u, 10.2f * u, 16.5f * u, 11.8f * u, 15.2f * u, 11.7f * u)
                cubicTo(14.6f * u, 12.7f * u, 13f * u, 12.8f * u, 12.4f * u, 11.9f * u)
                cubicTo(11.6f * u, 12.9f * u, 9.6f * u, 12.8f * u, 8.6f * u, 11.6f * u)
                close()
            }
            drawPath(brain, c, style = thin)
            drawPath(poly(12.4f, 7.4f, 12.4f, 11.9f), c, style = thin)
        }
        Glyph.Archive -> {
            // 归档箱（iOS 的 archivebox）：盖子、箱身与中间把手横槽
            box(2.5f, 4f, 21.5f, 8.2f, 1.4f)
            box(4f, 8.2f, 20f, 20f, 2f)
            drawPath(poly(9.5f, 13f, 14.5f, 13f), c, style = line)
        }
        Glyph.Leaf -> {
            // 一片叶子，尖朝右上；左下角一截叶柄
            drawPath(curve(20.8f, 3.2f, 21.4f, 11.6f, 17.9f, 18.6f, 10.6f, 18.6f, 6.8f, 18.6f, 4.4f, 16.2f, 4.4f, 12.8f, 4.4f, 6.6f, 11.4f, 4.6f, 20.8f, 3.2f).apply { close() }, c)
            drawPath(curve(2.8f, 21.2f, 4f, 18.6f, 5.6f, 16.6f, 8f, 14.6f), c, style = Stroke(width = 2f * u, cap = StrokeCap.Round))
        }
        Glyph.Cart -> {
            // 购物车：把手、车斗、两个轮子
            drawPath(poly(2.2f, 4f, 4.6f, 4f, 7.6f, 17f, 19.4f, 17f), c, style = Stroke(width = 2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
            drawPath(poly(5.4f, 6.6f, 21.8f, 6.6f, 19.6f, 14.4f, 7.2f, 14.4f, close = true), c)
            dot(9.6f, 20.4f, 1.7f)
            dot(17.6f, 20.4f, 1.7f)
        }
        Glyph.QuestionCircle -> {
            ring(12f, 12f, 9.2f)
            drawPath(curve(9.9f, 9.8f, 9.9f, 8.4f, 10.9f, 7.5f, 12f, 7.5f, 13.3f, 7.5f, 14.2f, 8.4f, 14.2f, 9.6f, 14.2f, 10.7f, 13.4f, 11.2f, 12.7f, 11.6f, 12.2f, 12f, 12f, 12.4f, 12f, 13.2f), c, style = line)
            dot(12f, 16.2f, 1.1f)
        }
        Glyph.Cross -> {
            val s = Stroke(width = 2.8f * u, cap = StrokeCap.Round)
            drawPath(poly(5.5f, 5.5f, 18.5f, 18.5f), c, style = s)
            drawPath(poly(18.5f, 5.5f, 5.5f, 18.5f), c, style = s)
        }
        Glyph.Down -> drawPath(poly(4.5f, 8.5f, 12f, 16f, 19.5f, 8.5f), c, style = Stroke(width = 3f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
        Glyph.Dots -> for (x in listOf(5f, 12f, 19f)) dot(x, 12f, 1.9f)
        Glyph.Folder -> {
            // 文件夹：左上角一截标签，中间一条开口
            drawPath(poly(3f, 19f, 3f, 5f, 9.2f, 5f, 11.4f, 7.4f, 21f, 7.4f, 21f, 19f, close = true), c, style = line)
            drawPath(poly(3f, 11f, 21f, 11f), c, style = line)
        }
        Glyph.Search -> {
            ring(10.4f, 10.4f, 6.9f)
            drawPath(poly(15.6f, 15.6f, 21f, 21f), c, style = Stroke(width = 2.2f * u, cap = StrokeCap.Round))
        }
        Glyph.Trash -> {
            // 垃圾桶：盖子和提手，桶身往下收一点，里面两道竖线
            drawPath(poly(4f, 6.4f, 20f, 6.4f), c, style = line)
            drawPath(poly(9f, 6.2f, 9f, 3.6f, 15f, 3.6f, 15f, 6.2f), c, style = line)
            drawPath(poly(5.8f, 6.6f, 6.8f, 20.6f, 17.2f, 20.6f, 18.2f, 6.6f), c, style = line)
            drawPath(poly(10.1f, 10.2f, 10.4f, 17f), c, style = line)
            drawPath(poly(13.9f, 10.2f, 13.6f, 17f), c, style = line)
        }
        Glyph.Minus -> {
            ring(12f, 12f, 9.2f)
            drawPath(poly(7.6f, 12f, 16.4f, 12f), c, style = line)
        }
    }
}
