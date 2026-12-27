// 「Claude 墓碑」最上面那张夜景怎么画（Canvas 画的，没有图片资源；摆在哪儿见 CemeteryScene.kt）：照 ios/App/Views/CemeteryArt.swift 画（那一份 Mac App
// 和 iPhone App 共用），改了一起改。浅色、深色外观下都是夜里的样子。分几层：天空（渐变、远山、月亮、星星）不动；坡和碑不动（出现时从左往右展开一次）；
// 星星闪、蜡烛晃、灯浮动、雾飘（NightLights）、偶尔一颗流星，只在允许动画时走（钟和小图见 Stage.kt）。
// 坐标都是 dp：画之前先 scale(density)（CemeteryCard.kt 的 inDp）。iPhone 上整层「加亮」的，这里一样一样地用 BlendMode.Plus 画
package com.cca.remote.ui

import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** 夜景的颜色 */
object NightInk {
    val sky = listOf(0f to 0x060A1CL, 0.34f to 0x111A42L, 0.62f to 0x2A2A62L, 0.82f to 0x51407FL, 1f to 0x7A4F86L)
    val hills = listOf(0x2B2C63L, 0x1C2250L)
    val soilTop = hexColor(0x1A2348)
    val soil = hexColor(0x0A0F24)
    val star = hexColor(0xE9EEFF)
    val mist = hexColor(0xC9D2FF)
    val stoneLight = hexColor(0xC3CADD)
    val stoneDark = hexColor(0x6C7593)
    val edge = hexColor(0xF7F1DD)
    val edgeDark = hexColor(0x98A1BD)
    val carve = hexColor(0x1D2542)
    val moss = hexColor(0x3F7F6B)
    val glow = hexColor(0xFFA64D)
    val lanternTop = hexColor(0xE8622F)
    val lanternLow = hexColor(0xFFD36E)
    val ash = hexColor(0x6B7296)

    /** 坡沿：存活率高的一头青绿，掉到一半琥珀，掉到底玫红（0…1 是从 100% 往下） */
    val rim = listOf(0f to 0x2FE3B0L, 0.3f to 0xA6E36BL, 0.52f to 0xFFC857L, 0.76f to 0xFF8A5BL, 1f to 0xFF4F78L)

    fun stops(list: List<Pair<Float, Long>>): Array<Pair<Float, Color>> = Array(list.size) { list[it].first to hexColor(list[it].second) }

    /** 这个存活率在坡沿上是什么颜色 */
    fun rimColor(pct: Double): Color {
        val u = (1 - pct.coerceIn(0.0, 100.0) / 100).toFloat()
        val i = rim.indexOfFirst { u <= it.first }.coerceAtLeast(1)
        val (a, b) = rim[i - 1] to rim[i]
        return hexColor(a.second).mix(hexColor(b.second), ((u - a.first) / (b.first - a.first)).coerceIn(0f, 1f))
    }

    /** 从中间往外淡出去的光 */
    fun fade(ink: Color, opacity: Double): Array<Pair<Float, Color>> = fade(ink, opacity, 0f)

    /** 同上，从 from（半径的几成）起才开始淡 */
    fun fade(ink: Color, opacity: Double, from: Float): Array<Pair<Float, Color>> =
        Array(4) { i -> (from + FADE_AT[i] * (1 - from)) to ink.copy(alpha = (opacity * FADE[i]).toFloat().coerceIn(0f, 1f)) }

    private val FADE_AT = floatArrayOf(0f, 0.42f, 0.76f, 1f)
    private val FADE = doubleArrayOf(1.0, 0.42, 0.1, 0.0)
}

/** 一串看着随机、每次都一样的数（0…1；和 iPhone 的 NightDice 一样的数：星星、草在同样的地方） */
class NightDice(seed: ULong) {
    private var seed: ULong = seed * 0x9E3779B97F4A7C15uL or 1uL

    fun next(): Float {
        seed = seed xor (seed shl 13)
        seed = seed xor (seed shr 7)
        seed = seed xor (seed shl 17)
        return (seed shr 40).toLong().toFloat() / (1 shl 24)
    }

    fun next(lo: Float, hi: Float): Float = lo + (hi - lo) * next()
}

private val white = Color.White

private fun DrawScope.disc(at: Offset, r: Float, brush: Brush, alpha: Float = 1f, blend: BlendMode = BlendMode.SrcOver) = drawCircle(brush, r, at, alpha, blendMode = blend)

private fun DrawScope.disc(at: Offset, r: Float, color: Color) = drawCircle(color, r, at)

/** 一团光：中心在 at，横、竖各多大；加亮的 */
private fun DrawScope.light(at: Offset, rx: Float, ry: Float, ink: Color, opacity: Double, blend: BlendMode = BlendMode.Plus) {
    if (rx <= 0 || ry <= 0) return
    withTransform({
        translate(at.x, at.y)
        scale(1f, ry / rx, Offset.Zero)
    }) { disc(Offset.Zero, rx, Brush.radialGradient(*NightInk.fade(ink, opacity), center = Offset.Zero, radius = rx), blend = blend) }
}

private fun vertical(y0: Float, y1: Float, vararg stops: Pair<Float, Color>): Brush = Brush.verticalGradient(*stops, startY = y0, endY = y1)

private fun DrawScope.fill(p: Path, brush: Brush, alpha: Float = 1f) = drawPath(p, brush, alpha)

private fun DrawScope.line(p: Path, brush: Brush, width: Float, alpha: Float = 1f, blend: BlendMode = BlendMode.SrcOver) =
    drawPath(p, brush, alpha, Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round), blendMode = blend)

private fun DrawScope.line(p: Path, color: Color, width: Float, alpha: Float = 1f) = line(p, SolidColor(color), width, alpha)

/** 天空：整张卡片的底。horizon 是远山的山脚在哪儿；quiet：左上角写字的那一块，里面不画星星；mini：对比用的小图，没有月亮 */
data class NightSky(val size: Size, val compact: Boolean, val horizon: Float, val quiet: Size = Size.Zero, val mini: Boolean = false) {
    val moon: Offset get() = Offset(size.width - (if (compact) 46 else 92), if (compact) 48f else 74f)
    val moonRadius: Float get() = if (compact) 17f else 30f

    /** 月亮连光晕占的地方：灯绕开它，左上角的字写到它左边为止 */
    val moonRect: Rect get() = Rect(moon, moonRadius * 1.25f)

    /** beat：闪的，一轮几秒、从哪儿开始；不闪的是 null */
    private class Star(val at: Offset, val radius: Float, val light: Double, val beat: Pair<Double, Double>?)

    private val stars: List<Star> = run {
        val dice = NightDice(20uL)
        val n = (size.width * horizon / (if (mini) 700 else if (compact) 1500 else 2600)).toInt()
        (0 until max(n, if (mini) 10 else 24)).mapNotNull { i ->
            val x = dice.next(0f, size.width)
            val p = Offset(x, horizon * dice.next() * dice.next(0.35f, 1f))
            val r = dice.next(0.45f, 1.25f)
            val light = dice.next(0.35f, 0.95f).toDouble()
            val period = dice.next(2.4f, 5.6f).toDouble()
            val shift = dice.next().toDouble()
            if (!mini && hypot(p.x - moon.x, p.y - moon.y) <= moonRadius * 1.7f) return@mapNotNull null
            if (p.x <= quiet.width && p.y <= quiet.height) return@mapNotNull null
            Star(p, if (mini) r * 0.7f else r, light, if (i % 3 == 0 && !mini) period to shift else null)
        }
    }

    fun draw(d: DrawScope) = with(d) {
        val foot = horizon + 24
        drawRect(Brush.verticalGradient(*NightInk.stops(NightInk.sky), startY = 0f, endY = foot), Offset.Zero, this@NightSky.size)
        // 天边几团光：青绿、紫、玫红
        val w = this@NightSky.size.width
        light(Offset(w * 0.2f, horizon * 0.5f), w * 0.34f, horizon * 0.42f, Brand.teal, 0.2)
        light(Offset(w * 0.55f, horizon * 0.66f), w * 0.36f, horizon * 0.5f, Brand.violet, 0.34)
        light(Offset(w * 0.9f, horizon * 0.95f), w * 0.34f, horizon * 0.46f, Brand.rose, 0.3)
        for (s in stars) if (s.beat == null) dot(s, s.light)
        if (!mini) drawMoon()
        NightInk.hills.forEachIndexed { i, ink -> drawHill(i, hexColor(ink)) }
    }

    /** 一闪一闪的那几颗 */
    fun drawTwinkle(d: DrawScope, t: Double) = with(d) {
        for (s in stars) {
            val (period, shift) = s.beat ?: continue
            val u = 0.5 + 0.5 * sin(2 * PI * (t / period + shift))
            dot(s, s.light * (0.25 + 0.75 * u))
            if (s.radius > 0.95f) cross(s, s.light * u * 0.7)
        }
    }

    private fun DrawScope.dot(s: Star, light: Double) = disc(s.at, s.radius, NightInk.star.copy(alpha = light.toFloat()))

    private fun DrawScope.cross(s: Star, light: Double) {
        val k = s.radius * 3.4f
        val ink = NightInk.star.copy(alpha = light.toFloat())
        drawLine(ink, Offset(s.at.x - k, s.at.y), Offset(s.at.x + k, s.at.y), 0.6f, StrokeCap.Round)
        drawLine(ink, Offset(s.at.x, s.at.y - k), Offset(s.at.x, s.at.y + k), 0.6f, StrokeCap.Round)
    }

    private fun DrawScope.drawMoon() {
        val m = moon
        val r = moonRadius
        for ((k, o) in listOf(6f to 0.13, 2.3f to 0.26)) {
            disc(m, r * k, Brush.radialGradient(*NightInk.fade(hexColor(0xD9D6FF), o, 0.7f / k), center = m, radius = r * k), blend = BlendMode.Plus)
        }
        disc(m, r, Brush.radialGradient(listOf(hexColor(0xFFFDF3), hexColor(0xFFF6DC), hexColor(0xE3D3A8)), Offset(m.x - r * 0.3f, m.y - r * 0.35f), r * 1.55f))
        clipPath(Path().apply { addOval(Rect(m, r)) }) {
            for ((x, y, k) in listOf(
                Triple(-0.36f, 0.12f, 0.24f), Triple(0.3f, -0.34f, 0.17f), Triple(0.18f, 0.44f, 0.3f), Triple(-0.12f, -0.5f, 0.11f), Triple(0.62f, 0.16f, 0.13f),
            )) disc(Offset(m.x + x * r, m.y + y * r), k * r, hexColor(0xCDBB8C).copy(alpha = 0.42f))
        }
    }

    /** 远山：几个正弦叠出来的剪影，近的一层深 */
    private fun DrawScope.drawHill(i: Int, color: Color) {
        val sky = this@NightSky.size
        val tall = horizon * (if (i == 0) 0.34f else 0.22f)
        val p = Path().apply {
            moveTo(0f, sky.height)
            var x = 0f
            while (x <= sky.width + 6) {
                val u = x / max(sky.width, 1f) * PI * 2
                val k = if (i == 0) 0.52 + 0.3 * sin(u * 1.3 + 0.6) + 0.18 * sin(u * 3.1 + 2) else 0.5 + 0.28 * sin(u * 1.9 + 3.4) + 0.2 * sin(u * 4.3 + 1)
                lineTo(x, horizon - tall * k.toFloat())
                x += 6
            }
            lineTo(sky.width, sky.height)
            close()
        }
        fill(p, vertical(horizon - tall, horizon + tall * 0.5f, 0f to color, 1f to color.copy(alpha = 0.2f)))
    }
}

/** 坡、碑、流星，小图上的灯；focus：指着的那一样，亮一些 */
class CemeteryPainter(val layout: CemeteryLayout, val focus: CemeteryLayout.Focus? = null) {
    private val compact get() = layout.compact

    // ---- 不动的

    /** 坡、碑、四处的记号；text：碑上刻字用的（对比用的小图没有字） */
    fun drawGround(d: DrawScope, text: TextMeasurer?) = with(d) {
        for (s in layout.stones) if (!s.front) drawStone(s, text)
        drawSoil()
        if (!layout.mini) drawMarkLines()
        for (s in layout.stones) { // 已经照先后排好，前一排的画在后面
            if (!s.front) continue
            drawShade(s)
            drawStone(s, text)
            drawTuft(s)
        }
        drawMarks()
    }

    private fun Path.rim(from: Float, to: Float) {
        var x = from
        while (x < to) {
            x = min(x + 1.5f, to)
            lineTo(x, layout.ground(x))
        }
    }

    private fun rimPath(from: Float, to: Float): Path = Path().apply {
        moveTo(from, layout.ground(from))
        rim(from, to)
    }

    private fun DrawScope.drawSoil() {
        val l = layout
        val right = l.size.width
        val low = l.size.height
        val known = min(max(l.knownX, l.lead), l.axisEnd)
        val body = rimPath(0f, right).apply {
            lineTo(right, low)
            lineTo(0f, low)
            close()
        }
        fill(body, vertical(l.top, low, 0f to NightInk.soilTop, 1f to NightInk.soil))
        val ink = Brush.verticalGradient(*NightInk.stops(NightInk.rim), startY = l.top, endY = l.base)
        val crest = rimPath(0f, known)
        // 坡沿的光往坡里渗：一竖条一竖条地画（每条正好占几个像素，不然条和条之间有缝），从坡沿往下淡出去；说得准的那一段以外很快没了
        val far = min(known + (if (l.mini) 14 else if (compact) 34 else 60), if (l.aside == null) right else l.groundEnd)
        val wide = max((2 * density).roundToInt(), 1) / density
        for (i in 0 until (far / wide).toInt()) {
            val x = i * wide
            val y = l.ground(x + wide / 2)
            val color = NightInk.rimColor(((l.base - y) / (l.base - l.top)) * 100.0)
            val deep = min(if (l.mini) 30f else if (compact) 58f else 84f, max(low - y, 1f))
            val on = if (x < known) 1f else 1 - (x - known) / max(far - known, 1f)
            val brush = vertical(
                y, y + deep, 0f to color.copy(alpha = 0.4f * on), 0.22f to color.copy(alpha = 0.2f * on), 0.56f to color.copy(alpha = 0.07f * on), 1f to color.copy(alpha = 0f),
            )
            drawRect(brush, Offset(x, y), Size(wide, deep), blendMode = BlendMode.Plus)
        }
        // 右边那一小块地不在曲线上：坡沿只有一点月光
        if (l.aside != null) {
            line(rimPath(l.axisEnd, right), Brush.horizontalGradient(listOf(white.copy(alpha = 0f), white.copy(alpha = 0.3f), white.copy(alpha = 0.3f)), l.axisEnd, right), 1f)
        }
        // 坡沿：说得准的那一段亮着，再往右淡出去
        for ((w, o) in if (l.mini) listOf(4f to 0.2f, 1.4f to 1f) else listOf(8f to 0.16f, 4.5f to 0.26f, 2f to 1f)) line(crest, ink, w, o)
        if (known < right && far > known) {
            val color = NightInk.rimColor(l.scene.drops.lastOrNull()?.pct ?: 100.0)
            val out = Brush.horizontalGradient(listOf(color, color.copy(alpha = 0f)), known, far)
            drawPath(rimPath(known, far), out, style = Stroke(if (l.mini) 1.4f else 2f))
        }
        if (!l.mini) drawGrass(right)
    }

    /** 坡沿上零星的草 */
    private fun DrawScope.drawGrass(right: Float) {
        val dice = NightDice(7uL)
        var x = 6f
        while (x < right - 4) {
            val y = layout.ground(x) + 1
            val h = dice.next(3f, if (compact) 5.5f else 8f)
            val p = Path()
            for (lean in floatArrayOf(-0.5f, 0.1f, 0.6f)) {
                p.moveTo(x + lean * 2, y)
                p.quadraticTo(x + lean * 2.4f, y - h * 0.6f, x + lean * h * 0.9f, y - h * (1 - abs(lean) * 0.4f))
            }
            line(p, NightInk.rimColor(layout.scene.pct(layout.secs(x) ?: 0.0)).mix(NightInk.soil, if (x <= layout.knownX) 0.42f else 0.86f), 1f)
            x += dice.next(9f, if (compact) 26f else 38f)
        }
    }

    /** 坡前面的碑：脚下一片影子，和坡上的草 */
    private fun DrawScope.drawShade(s: CemeteryLayout.StoneSpot) {
        val r = s.rect
        val rx = r.width * 0.8f
        val ink = hexColor(0x050818)
        withTransform({
            translate(r.center.x + r.width * 0.1f, r.bottom - 1)
            scale(1f, 0.22f, Offset.Zero)
        }) { disc(Offset.Zero, rx, Brush.radialGradient(listOf(ink.copy(alpha = 0.75f), ink.copy(alpha = 0f)), Offset.Zero, rx)) }
    }

    private fun DrawScope.drawTuft(s: CemeteryLayout.StoneSpot) {
        if (layout.mini) return
        val r = s.rect
        val h = if (compact) 3.5f else 5.5f
        val p = Path()
        for ((u, lean) in listOf(0.06f to -0.7f, 0.2f to 0.3f, 0.78f to -0.3f, 0.96f to 0.7f)) {
            val x = r.left + r.width * u
            p.moveTo(x, r.bottom + 0.5f)
            p.quadraticTo(x, r.bottom - h * 0.6f, x + lean * h * 0.8f, r.bottom - h)
        }
        line(p, NightInk.rimColor(layout.scene.pct(s.stone.secs ?: 0.0)).mix(NightInk.soil, if (s.stone.secs == null) 0.86f else 0.6f), 1f)
    }

    /** 48 小时、7 天、14 天、30 天：从坡沿往下一道细线 */
    private fun DrawScope.drawMarkLines() {
        for ((at, pct) in CemeteryScene.marks.zip(layout.scene.rates)) {
            val x = layout.x(at)
            val y = if (pct == null) layout.base else layout.ground(x)
            val low = layout.size.height
            drawLine(vertical(y, low, 0f to white.copy(alpha = 0.34f), 1f to white.copy(alpha = 0.12f)), Offset(x, y), Offset(x, low), 1f)
        }
    }

    /** 同上，坡沿上的那个点 */
    private fun DrawScope.drawMarks() {
        for ((at, pct) in CemeteryScene.marks.zip(layout.scene.rates)) {
            if (pct == null) continue
            val x = layout.x(at)
            val p = Offset(x, layout.ground(x))
            if (layout.mini) {
                disc(p, 1.8f, white)
                continue
            }
            val k = if (compact) 3.5f else 4.5f
            val color = NightInk.rimColor(pct)
            disc(p, k * 2.6f, Brush.radialGradient(listOf(color.copy(alpha = 0.6f), color.copy(alpha = 0f)), p, k * 2.6f))
            disc(p, k + 1.5f, NightInk.soil)
            disc(p, k, color)
            disc(p, k * 0.4f, white.copy(alpha = 0.95f))
        }
    }

    // ---- 碑

    /** 一块碑：月亮在右上方，右边那道厚度和顶沿亮，碑面暗一些；刻着用了多久，宽的还刻名字 */
    private fun DrawScope.drawStone(s: CemeteryLayout.StoneSpot, text: TextMeasurer?) {
        val r = s.rect
        val deep = max(r.width * 0.11f, 2f)
        val blank = s.stone.secs == null
        val on = focus == CemeteryLayout.Focus.Stone(s.stone.id)
        // 每块歪一点点，不像一排机器压出来的
        val dice = NightDice(s.stone.id.encodeToByteArray().fold(17L) { a, b -> a * 31 + (b.toInt() and 0xFF) }.toULong())
        val lean = if (blank) dice.next(-7f, 7f) else dice.next(-2.2f, 2.2f)
        val a = if (blank) 0.8f else 1f
        withTransform({ rotate(lean, Offset(r.center.x, r.bottom)) }) {
            if (on) light(r.center, r.width * 1.2f, r.height * 0.86f, NightInk.edge, 0.5, BlendMode.SrcOver)
            fill(slab(r.translate(deep, -deep * 0.35f)), vertical(r.top, r.bottom, 0f to NightInk.edge, 1f to NightInk.edgeDark), a)
            val front = face(r, a)
            val inset = r.width * 0.1f
            drawPath(slab(Rect(r.left + inset, r.top + inset, r.right - inset, r.bottom + inset)), NightInk.carve.copy(alpha = 0.24f * a), style = Stroke(1f))
            if (on) drawPath(front, white.copy(alpha = 0.9f), style = Stroke(1.2f))
            if (layout.mini) {
                groove(r, 0.42f, 0.44f, a)
            } else {
                drawTier(r, s.stone.tier, a)
                drawCarving(s, text, a)
            }
            // 碑脚下的影子（埋进土里那一截）
            fill(front, vertical(r.top, r.bottom, 0.8f to NightInk.soil.copy(alpha = 0f), 1f to NightInk.soil.copy(alpha = 0.55f)), a)
        }
    }

    /** 刻的字：放得下、不会被挡住才刻，不然刻两道线 */
    private fun DrawScope.drawCarving(s: CemeteryLayout.StoneSpot, text: TextMeasurer?, a: Float) {
        val r = s.rect
        if (text != null && s.stone.secs != null && s.carved) {
            fun words(t: String, big: Float, weight: FontWeight): TextLayoutResult =
                text.measure(t, TextStyle(fontSize = big.dp.toSp(), fontWeight = weight), softWrap = false, maxLines = 1)

            fun carve(t: TextLayoutResult, y: Float, ink: Color) = scale(1 / density, 1 / density, Offset.Zero) {
                drawText(t, ink, Offset(r.center.x * density - t.size.width / 2f, (r.top + r.height * y) * density - t.size.height / 2f))
            }
            // 用了几天：字跟着碑的大小，不碰里面那圈细线；缩到 6.5 以下就看不清了，不写
            val named = r.width >= 36   // 够宽的下面还刻名字
            var big = min(r.width * (if (named) 0.32f else 0.37f), 13f)
            big *= min(1f, r.width * 0.74f * density / max(words(s.stone.span, big, FontWeight.Bold).size.width, 1))
            if (big >= 6.5f) {
                carve(words(s.stone.span, big, FontWeight.Bold), 0.44f, NightInk.carve.copy(alpha = 0.92f * a))
                val name = if (named) words(short(s.stone.name), 8f, FontWeight.SemiBold).takeIf { it.size.width / density <= r.width * 0.84f } else null
                if (name != null) carve(name, 0.65f, NightInk.carve.copy(alpha = 0.7f * a)) else groove(r, 0.62f, 0.34f, a)
                return
            }
        }
        groove(r, 0.4f, 0.42f, a)
        groove(r, 0.54f, 0.28f, a)
    }

    // ---- 灯、流星

    /** 对比用的小图上的灯：不动、没有蜡烛 */
    fun drawLanterns(d: DrawScope) = with(d) {
        for (l in layout.lanterns) {
            if (l.lantern.gone) continue
            val h = l.size.height
            val rx = l.size.width * 1.5f
            light(Offset(l.center.x, l.foot), rx, rx * 0.26f, NightInk.glow, 0.42)
            light(Offset(l.center.x, l.center.y + h * 0.16f), h * 2, h * 2, NightInk.glow, 0.5)
        }
        layout.lanterns.forEachIndexed { i, l ->
            val now = layout.drift(i, Beat.STILL)
            withTransform({
                translate(now.at.x, now.at.y)
                rotate(now.tilt, Offset.Zero)
            }) { paper(l.size.width, l.size.height, l.lantern.gone, false, if (l.lantern.gone) 0.55f else 1f) }
        }
    }

    /** 11 秒一颗流星，走 0.9 秒（Meteor） */
    fun drawMeteor(d: DrawScope, t: Double) = with(d) {
        val round = floor(t / Meteor.EVERY)
        val u = (t - round * Meteor.EVERY) / Meteor.LONG
        val dice = NightDice(round.toLong().toULong() + 3uL)
        val w = layout.size.width
        val from = Offset(w * dice.next(0.3f, 0.8f), dice.next(2f, 22f))
        val run = w * (if (compact) 0.3f else 0.2f)
        val head = Offset(from.x - run * u.toFloat(), from.y + run * 0.42f * u.toFloat())
        val long = run * 0.34f * sin(PI * u).toFloat()
        val end = Offset(head.x + long, head.y - long * 0.42f)
        if (u >= 1 || long <= 0) return@with
        val ink = Brush.linearGradient(listOf(white.copy(alpha = (0.9 * sin(PI * u)).toFloat()), white.copy(alpha = 0f)), head, end)
        drawLine(ink, head, end, 1.4f, StrokeCap.Round, blendMode = BlendMode.Plus)
    }

    // ---- 单独一块碑、一盏灯

    enum class Glyph { Stone, Lantern, Gone }

    companion object {
        fun slab(r: Rect): Path {
            val a = r.width / 2
            val k = a * 0.94f
            val mid = r.center.x
            return Path().apply {
                moveTo(r.left, r.bottom)
                lineTo(r.left, r.top + k)
                cubicTo(r.left, r.top + k * 0.42f, mid - a * 0.56f, r.top, mid, r.top)
                cubicTo(mid + a * 0.56f, r.top, r.right, r.top + k * 0.42f, r.right, r.top + k)
                lineTo(r.right, r.bottom)
                close()
            }
        }

        /** 碑面：石头，底下长着苔藓 */
        private fun DrawScope.face(r: Rect, a: Float = 1f): Path {
            val face = slab(r)
            fill(face, Brush.linearGradient(listOf(NightInk.stoneLight, NightInk.stoneDark), r.topRight, r.bottomLeft), a)
            fill(face, vertical(r.top, r.bottom, 0.6f to NightInk.moss.copy(alpha = 0f), 1f to NightInk.moss.copy(alpha = 0.5f)), a)
            return face
        }

        /** 碑顶上套餐的记号，和界面上的徽标一样：圈、圆、菱形、四角星 */
        private fun DrawScope.drawTier(r: Rect, tier: String, a: Float = 1f) {
            val k = max(r.width * 0.085f, 1.8f)
            val at = Offset(r.center.x, r.top + r.height * 0.2f)
            when (tier) {
                "entry" -> drawCircle(NightInk.carve.copy(alpha = 0.7f * a), k, at, style = Stroke(max(k * 0.45f, 1f)))
                "standard" -> drawCircle(hexColor(0x1F6FE0), k, at, a)
                "advanced" -> drawPath(
                    Path().apply {
                        moveTo(at.x, at.y - k * 1.25f)
                        lineTo(at.x + k * 1.1f, at.y)
                        lineTo(at.x, at.y + k * 1.25f)
                        lineTo(at.x - k * 1.1f, at.y)
                        close()
                    },
                    hexColor(0x7A3FE0), a,
                )
                "premium" -> {
                    val b = k * 1.5f
                    val star = Path().apply {
                        moveTo(at.x, at.y - b)
                        for ((dx, dy, u, v) in listOf(listOf(1, 0, 1, -1), listOf(0, 1, 1, 1), listOf(-1, 0, -1, 1), listOf(0, -1, -1, -1))) {
                            quadraticTo(at.x + u * b * 0.16f, at.y + v * b * 0.16f, at.x + dx * b, at.y + dy * b)
                        }
                    }
                    fill(star, Brush.linearGradient(listOf(hexColor(0x2A6CF0), hexColor(0x8A3FE8), hexColor(0xE0407E)), Offset(at.x - b, at.y - b), Offset(at.x + b, at.y + b)), a)
                }
            }
        }

        /** 碑上刻的一道线：在几成高的地方、几成宽 */
        private fun DrawScope.groove(r: Rect, y: Float, w: Float, a: Float = 1f) {
            val h = max(r.height * 0.035f, 1.2f)
            drawRoundRect(NightInk.carve.copy(alpha = 0.45f * a), Offset(r.center.x - r.width * w / 2, r.top + r.height * y - h / 2), Size(r.width * w, h), CornerRadius(h / 2))
        }

        /** 碑上刻得下的名字：最多 9 个半角字宽（中文算两个） */
        fun short(name: String): String {
            val out = StringBuilder()
            var w = 0
            for (c in name.codePoints().toArray()) {
                w += if (c < 0x2E80) 1 else 2
                if (w > 9) return "$out…"
                out.appendCodePoint(c)
            }
            return out.toString()
        }

        /** 图例、列表里的小图：一块碑（带套餐的记号）、亮着的灯、灭了的灯 */
        fun drawGlyph(d: DrawScope, kind: Glyph, tier: String, size: Size) = with(d) {
            val w = size.width
            val h = size.height
            when (kind) {
                Glyph.Stone -> {
                    val r = Rect(Offset(w * 0.12f, h * 0.1f), Size(w * 0.66f, h * 0.86f))
                    drawPath(slab(r.translate(w * 0.1f, -h * 0.04f)), NightInk.edge)
                    face(r)
                    drawTier(Rect(Offset(r.left, r.top + r.height * 0.04f), Size(r.width * 1.05f, r.height)), tier)
                    groove(r, if (tier.isEmpty()) 0.42f else 0.5f, 0.5f)
                    groove(r, if (tier.isEmpty()) 0.58f else 0.66f, 0.34f)
                }
                Glyph.Lantern, Glyph.Gone -> {
                    val gone = kind == Glyph.Gone
                    withTransform({ translate(w / 2, h / 2) }) { paper(min(w, h * 0.8f) * 0.9f, min(h, w * 1.25f) * 0.9f, gone, false, if (gone) 0.75f else 1f) }
                }
            }
        }
    }
}

/** 第 i 盏灯这一刻飘到哪儿、歪多少度；几盏先后错开 */
private class Drift(val at: Offset, val tilt: Float)

private fun CemeteryLayout.drift(i: Int, t: Double): Drift {
    val l = lanterns[i]
    val late = t + i * 2.3
    return Drift(
        Offset(l.center.x + 1.6f * wave(late, 0.45), l.center.y + (if (compact) 1.6f else 2.8f) * wave(late, 0.9)),
        (if (l.lantern.gone) 5f else 2.4f) * wave(late, 0.6, 1.0),
    )
}

/** 灯的纸罩子，中心在原点 */
private fun DrawScope.paper(w: Float, h: Float, gone: Boolean, on: Boolean, alpha: Float) {
    val top = -h / 2
    val low = h / 2
    val a = w / 2
    val b = w * 0.31f
    val body = Path().apply {
        moveTo(-b, low)
        cubicTo(-b - w * 0.05f, low - h * 0.3f, -a, top + h * 0.52f, -a, top + h * 0.3f)
        cubicTo(-a, top + h * 0.08f, -a * 0.5f, top, 0f, top)
        cubicTo(a * 0.5f, top, a, top + h * 0.08f, a, top + h * 0.3f)
        cubicTo(a, top + h * 0.52f, b + w * 0.05f, low - h * 0.3f, b, low)
        close()
    }
    if (gone) {
        fill(body, vertical(top, low, 0f to NightInk.ash, 1f to NightInk.ash.copy(alpha = 0.5f)), alpha)
        drawPath(body, white.copy(alpha = 0.4f * alpha), style = Stroke(0.7f))
    } else {
        fill(body, vertical(top, low, 0f to NightInk.lanternTop, 0.5f to hexColor(0xFF9C48), 1f to NightInk.lanternLow), alpha)
        fill(body, Brush.radialGradient(*NightInk.fade(hexColor(0xFFF7D6), 0.95), center = Offset(0f, low - h * 0.14f), radius = h * 0.52f), alpha)
        if (on) drawPath(body, white.copy(alpha = 0.9f), style = Stroke(1.1f))
    }
    // 纸上两道竖褶、底下的圈
    val folds = Path()
    for (s in intArrayOf(-1, 1)) {
        folds.moveTo(s * w * 0.1f, top + h * 0.03f)
        folds.quadraticTo(s * w * 0.24f, top + h * 0.4f, s * w * 0.09f, low)
    }
    drawPath(folds, hexColor(if (gone) 0x2A315A else 0xB4431C).copy(alpha = 0.36f * alpha), style = Stroke(0.7f))
    val ring = Path().apply { addRoundRect(RoundRect(-b - 0.6f, low - h * 0.045f, b + 0.6f, low + h * 0.045f, CornerRadius(h * 0.045f))) }
    drawPath(ring, hexColor(if (gone) 0x3A4270 else 0x7A2F16), alpha)
}

/** 流星：几秒一颗、一颗走几秒 */
internal object Meteor {
    const val EVERY = 11.0
    const val LONG = 0.9
}

/**
 * 会动的几样：贴着坡飘的雾、烛光、灯的光晕和照在坡上的一片（加亮的），蜡烛和灯。光、火苗、灯先各画成一张小图（Stage.kt 的 Sprite），每一帧只贴一遍；
 * 多大、怎么动照 iPhone 的 NightGlow、NightLights。density：一个 dp 几个像素
 */
internal class NightLights(private val layout: CemeteryLayout, density: Float) {
    private val compact = layout.compact

    /** 会转、会停在半个像素上的画细一倍，边上才不糊 */
    private val fine = density * 2

    /** 从中间往外淡出去的一团光：半径是 1，用的时候放大 */
    private fun glow(ink: Color) = Sprite(Size(2f, 2f), 64f) { disc(Offset(1f, 1f), 1f, Brush.radialGradient(*NightInk.fade(ink, 1.0), center = Offset(1f, 1f), radius = 1f)) }

    private val mist = glow(NightInk.mist)
    private val warm = glow(NightInk.glow)

    /** 蜡烛多大 */
    private val k = if (compact) 0.62f else 1f
    private val wax = Sprite(Size(3.4f * k + 2, 7 * k + 2), fine) { drawRoundRect(hexColor(0xF2E3C2), Offset(1f, 1f), Size(3.4f * k, 7 * k), CornerRadius(k)) }

    /** 火苗：绕着脚下的烛芯晃 */
    private val flame = Sprite(Size(6 * k + 2, 8.1f * k + 2), fine, pin = Offset(3 * k + 1, 8.1f * k + 1)) {
        val x = 3 * k + 1
        val low = 8.1f * k + 1
        val p = Path().apply {
            moveTo(x, 1f)
            cubicTo(x + 2.9f * k, 1 + 4.2f * k, x + 2.4f * k, low, x, low)
            cubicTo(x - 2.4f * k, low, x - 2.9f * k, 1 + 4.2f * k, x, 1f)
        }
        fill(p, vertical(1f, low - 0.6f * k, 0f to NightInk.glow, 1f to hexColor(0xFFF3C4)))
    }

    private val lamps = HashMap<Any, Sprite>()

    /** 一盏灯；一样大、一样亮的几盏用同一张 */
    private fun lamp(l: CemeteryLayout.LanternSpot, on: Boolean): Sprite = lamps.getOrPut(Triple(l.size, l.lantern.gone, on)) {
        val z = l.size
        val box = Size(z.width + 4, z.height * 1.1f + 4)
        Sprite(box, fine) { translate(box.width / 2, box.height / 2) { paper(z.width, z.height, l.lantern.gone, on, 1f) } }
    }

    /** 碑旁边的蜡烛（蜡烛脚的位置）：哪边空就放哪边；坡陡的、会立在别的碑面前的那一边不放，两边都不行就没有。碑多的时候隔几块一支 */
    private val candles: List<Offset> = run {
        val list = layout.stones.filter { it.stone.secs != null }
        val every = max((list.size + 8) / 9, 1)
        list.filterIndexed { i, _ -> i % every == 0 }.mapNotNull { s ->
            val beside = list.filter { it.row == s.row }
            val left = s.rect.left - (beside.map { it.rect.right }.filter { it < s.rect.center.x }.maxOrNull() ?: 0f)
            val right = (beside.map { it.rect.left }.filter { it > s.rect.center.x }.minOrNull() ?: (layout.axisEnd + 30)) - s.rect.right
            val sides = listOf(s.rect.right + 8 * k, s.rect.left - 5 * k)
            (if (right >= left) sides else sides.reversed()).map { x -> Offset(x, if (s.front) s.rect.bottom else layout.ground(x) + 1.5f) }.firstOrNull { foot ->
                val taken = Rect(foot.x - 2 * k, foot.y - 14 * k, foot.x + 2 * k, foot.y)
                !CemeteryLayout.steep(layout, foot.x) && list.none { it.stone.id != s.stone.id && it.body.overlaps(taken) }
            }
        }
    }

    /** 烛光多亮：碑多、挤在一起的时候弱一些，不然糊成一片 */
    private val candleLight = 0.55f * min(1f, sqrt(9f / max(layout.stones.size, 1)))

    /** t 是秒；lit：点着的那盏灯 */
    fun draw(d: DrawScope, t: Double, lit: String?) = with(d) {
        val w = layout.size.width
        MIST.forEachIndexed { i, m ->
            val x = w * m[0] + w * 0.07f * wave(t, 0.11, i * 2.0)
            val y = layout.ground(x.coerceIn(0f, layout.groundEnd)) - (if (compact) 4 else 8)
            put(mist, Offset(x, y), w * m[1] * 0.62f, m[2] * (if (compact) 0.6f else 1f), alpha = m[3], blend = BlendMode.Plus)
        }
        candles.forEachIndexed { i, at ->
            val late = t + i * 1.7
            val r = 24 * k * (1 + 0.07f * wave(late, 7.1))
            put(warm, Offset(at.x, at.y - 8 * k), r, alpha = candleLight * (1 + 0.12f * wave(late, 11.7, 2.0)), blend = BlendMode.Plus)
        }
        val now = layout.lanterns.indices.map { layout.drift(it, t) }
        layout.lanterns.forEachIndexed { i, l ->
            if (l.lantern.gone) return@forEachIndexed
            val on = l.lantern.id == lit
            val h = l.size.height
            // 照在坡上的一小片光，正好在它用了多久的那个位置
            val rx = l.size.width * 1.5f
            put(warm, Offset(l.center.x, l.foot), rx, rx * 0.26f, alpha = 0.42f, blend = BlendMode.Plus)
            val halo = h * (if (on) 2.6f else 2f) * (1 + 0.04f * wave(t + i * 2.3, 3.1))
            put(warm, now[i].at.let { Offset(it.x, it.y + h * 0.16f) }, halo, alpha = if (on) 0.75f else 0.5f, blend = BlendMode.Plus)
        }
        candles.forEachIndexed { i, at ->
            val late = t + i * 1.7
            put(wax, Offset(at.x, at.y - 2.5f * k))
            put(flame, Offset(at.x, at.y - 5.4f * k), 1f, 1 + 0.13f * wave(late, 7.1), turn = 4.6f * wave(late, 5.1))
        }
        layout.lanterns.forEachIndexed { i, l ->
            val on = l.lantern.id == lit
            put(lamp(l, on), now[i].at, turn = now[i].tilt, alpha = if (!l.lantern.gone) 1f else if (on) 0.9f else 0.55f)
        }
    }

    private companion object {
        /** 贴着坡的几团雾：在哪儿、多宽（卡片宽的几成），多高，多浓 */
        val MIST = listOf(floatArrayOf(0.18f, 0.3f, 26f, 0.16f), floatArrayOf(0.52f, 0.34f, 34f, 0.2f), floatArrayOf(0.84f, 0.32f, 30f, 0.22f))
    }
}
