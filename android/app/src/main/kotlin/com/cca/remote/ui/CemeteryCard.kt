// 「Claude 墓碑」的夜景那张卡片，和对比用的小图：照 ios/App/Views/CemeteryCard.swift 写（那一份 Mac App 和 iPhone App 共用），改了一起改。
// 摆在哪儿见 CemeteryScene.kt，怎么画见 CemeteryArt.kt；这里把几层叠起来，写上字，管点了哪一样
package com.cca.remote.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseInOut
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** 不动的那一刻：静止的一张也是好看的 */
private const val STILL = 0.37

private val snow = Color.White

/** 坐标都照 dp 画（CemeteryArt.kt） */
private inline fun DrawScope.inDp(block: DrawScope.() -> Unit) = scale(density, density, Offset.Zero, block)

/** 卡片里各段多高（dp）：上面写字的、画坡的、下面写字的 */
internal class NightBands(width: Float) {
    val compact = width < CemeteryLayout.narrow
    val head = if (compact) 62f else 74f
    val plot = if (compact) 200f else 250f
    val foot = if (compact) 74f else 84f
    val height = head + plot + foot

    /** 字离左边多远 */
    val lead = if (compact) 14f else 20f
}

/** 图上的字（Texts 给） */
internal class CemeteryWords(
    /** 四处的记号：(多久, 百分之几) */
    val rates: List<Pair<String, String>>,
    /** 那一排前面写的：「存活率」「用满」 */
    val rate: String,
    val span: String,
    /** 图例：碑、亮着的灯、灭了的灯（没有灭了的灯就不写） */
    val stone: String,
    val lantern: String,
    val gone: String,
    /** 读屏念的一整句 */
    val spoken: String,
)

/** 一秒走 fps 次的钟（秒）：只在画的时候读，不连累下面不动的几层。不动时停在 STILL；App 到了后台、这一块滚出了屏幕就不走了 */
@Composable
private fun nightClock(fps: Int, running: Boolean): State<Double> =
    produceState(STILL, fps, running) {
        if (!running) {
            value = STILL
            return@produceState
        }
        while (true) {
            withFrameNanos { value = it / 1e9 }
            delay(1000L / fps)
        }
    }

/** 星星闪得慢，两帧里跟着换一次就够：和光、灯同一帧画，不另外多画几帧 */
@Composable
private fun slower(clock: State<Double>): State<Double> =
    remember(clock) { derivedStateOf { clock.value.let { if (it == STILL) it else floor(it * 7.5) / 7.5 } } }

/**
 * 夜景：左上角是 head（几个账号），中间是坡、碑、灯，下面一排是用满多久的各还剩多少，最下面是图例。motion：让它动起来（系统允许时）；
 * point：点了的那一样说什么（名字，下面几行；null 不说）；open：又点了一次同一块碑、同一盏灯
 */
@Composable
internal fun CemeteryCard(
    scene: CemeteryScene,
    words: CemeteryWords,
    motion: Boolean,
    point: (CemeteryLayout.Focus) -> Pair<String, List<String>>?,
    open: (CemeteryLayout.Focus) -> Unit,
    modifier: Modifier = Modifier,
    head: @Composable () -> Unit,
) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val width = maxWidth.value
        val b = remember(width) { NightBands(width) }
        val moon = remember(b) { NightSky(Size(width, b.height), b.compact, 0f).moonRect }
        val layout = remember(scene, b) { CemeteryLayout(scene, Size(width, b.plot), avoid = moon.translate(0f, -b.head)) }
        val sky = remember(b, layout.base) { NightSky(Size(width, b.height), b.compact, b.head + layout.base, Size(width * 0.62f, b.head)) }
        var focus by remember { mutableStateOf<CemeteryLayout.Focus?>(null) }
        // 点着的碑、灯；点着坡的时候碑不用跟着重画
        val lit = focus.takeIf { it !is CemeteryLayout.Focus.Ground }
        val painter = remember(layout, lit) { CemeteryPainter(layout, lit) }
        val opened by rememberUpdatedState(open)
        // 出现的时候坡从左往右展开、灯跟着亮起来：0 到 1。滚走了再滚回来不重来
        var played by rememberSaveable { mutableStateOf(false) }
        val shown = remember { Animatable(if (motion && !played) 0f else 1f) }
        LaunchedEffect(Unit) {
            played = true
            if (shown.value < 1f) shown.animateTo(1f, tween(1300, easing = EaseInOut))
        }
        val at = remember { { shown.value } }
        Box(
            Modifier.fillMaxWidth().height(b.height.dp).pointerInput(layout) {
                detectTapGestures { p ->
                    val q = Offset(p.x / density, p.y / density - b.head)
                    val f = if (q.y < 0 || q.y > b.plot) null else layout.focus(q, if (b.compact) 9f else 4f)
                    if (f != null && f !is CemeteryLayout.Focus.Ground && f == focus) opened(f) else focus = f
                }
            },
        ) {
            val clock = nightClock(15, motion)
            Box(Modifier.fillMaxSize().clearAndSetSemantics { contentDescription = words.spoken }) {
                NightSkyLayer(sky)
                NightTwinkleLayer(sky, slower(clock))
                NightGroundLayer(painter, b, at)
                NightLightLayer(painter, b.head, clock, motion, at)
                NightFoot(words, layout, b, at)
            }
            // 写到月亮左边为止；字再大也就这么大：上面写字的那一段就这么高
            val now = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(now.density, min(now.fontScale, 1.12f))) {
                Box(Modifier.padding(start = b.lead.dp, top = (if (b.compact) 12 else 16).dp).width((moon.left - b.lead).dp)) { head() }
            }
            focus?.let { f ->
                val said = point(f)
                val target = targetOf(layout, f)?.translate(0f, b.head)
                if (said != null && target != null) NightBubble(said.first, said.second, target, if (f is CemeteryLayout.Focus.Ground) b.head + b.plot else null)
            }
        }
    }
}

private fun targetOf(l: CemeteryLayout, f: CemeteryLayout.Focus): Rect? =
    when (f) {
        is CemeteryLayout.Focus.Stone -> l.stones.firstOrNull { it.stone.id == f.id }?.rect
        is CemeteryLayout.Focus.Lantern -> l.lanterns.firstOrNull { it.lantern.id == f.id }?.rect
        is CemeteryLayout.Focus.Ground -> l.x(f.secs).let { x -> Rect(Offset(x, l.ground(x)), 5f) }
    }

// ---- 几层。不动的画一次留着（离屏的一张），会动的几层重画时不用跟着画

/** 天空（不动的） */
@Composable
private fun NightSkyLayer(sky: NightSky) {
    Canvas(Modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) { inDp { sky.draw(this) } }
}

@Composable
private fun NightTwinkleLayer(sky: NightSky, clock: State<Double>) {
    Canvas(Modifier.fillMaxSize()) { inDp { sky.drawTwinkle(this, clock.value) } }
}

/** 坡和碑（不动的；点着的那一样换了才重画）。shown 到 1 以前只露出左边那一截，右边淡出去 */
@Composable
private fun NightGroundLayer(painter: CemeteryPainter, b: NightBands, shown: () -> Float) {
    val text = rememberTextMeasurer()
    Box(
        Modifier.offset(y = b.head.dp).fillMaxWidth().height((b.plot + b.foot).dp)
            .graphicsLayer { compositingStrategy = if (shown() < 1f) CompositingStrategy.Offscreen else CompositingStrategy.Auto }
            .drawWithContent {
                drawContent()
                val at = shown()
                if (at < 1f) {
                    val edge = 90.dp.toPx()
                    val end = (size.width + edge) * at
                    drawRect(Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), end - edge, end), blendMode = BlendMode.DstIn)
                }
            },
    ) {
        // 下面写字的那一段是土；往上多垫一点：画布的高不是整像素时接缝上不露出天空
        Box(Modifier.offset(y = (b.plot - 1).dp).fillMaxWidth().height((b.foot + 1).dp).background(NightInk.soil))
        Canvas(Modifier.fillMaxWidth().height(b.plot.dp).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
            inDp { painter.drawGround(this, text) }
        }
    }
}

/** 光、蜡烛、灯：灯的光晕会伸到上面写字的那一段里，所以铺满整张。淡进来的时候一样一样地淡：合成一张再淡，加亮的光就不对了 */
@Composable
private fun NightLightLayer(painter: CemeteryPainter, down: Float, clock: State<Double>, moving: Boolean, shown: () -> Float) {
    Canvas(
        Modifier.fillMaxSize().graphicsLayer {
            alpha = shown()
            compositingStrategy = CompositingStrategy.ModulateAlpha
        },
    ) {
        inDp {
            translate(0f, down) {
                painter.drawGlow(this, clock.value, moving)
                painter.drawLights(this, clock.value)
            }
        }
    }
}

// ---- 下面的字

@Composable
private fun NightFoot(words: CemeteryWords, l: CemeteryLayout, b: NightBands, shown: () -> Float) {
    val compact = b.compact
    val small = if (compact) 10f else 11f
    val row = if (compact) 14f else 18f
    Box(
        Modifier.offset(y = (b.head + b.plot).dp).fillMaxWidth().height(b.foot.dp).graphicsLayer {
            alpha = shown()
            compositingStrategy = CompositingStrategy.ModulateAlpha
        },
    ) {
        // 窄的一列只有四五十点宽：「存活率」和「87.5%」并排会叠在一起，写到上面一行（0% 那一行和这里之间空着的地方）
        NightText(words.rate, small, Modifier.offset(l.lead.dp, (if (compact) -12 else 5).dp), row, FontWeight.Medium, 0.8f)
        NightText(words.span, small, Modifier.offset(l.lead.dp, (if (compact) 23 else 28).dp), alpha = 0.62f)
        CemeteryScene.marks.zip(words.rates).forEach { (secs, said) ->
            Column(
                Modifier.centered(l.x(secs), 5f),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy((if (compact) 4 else 5).dp),
            ) {
                NightText(said.second, if (compact) 13f else 17f, height = row, weight = FontWeight.SemiBold)
                NightText(said.first, small, alpha = 0.62f)
            }
        }
        Row(
            Modifier.offset(l.lead.dp, (if (compact) 48 else 56).dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy((if (compact) 12 else 18).dp),
        ) {
            NightLegend(CemeteryPainter.Glyph.Stone, words.stone, compact)
            NightLegend(CemeteryPainter.Glyph.Lantern, words.lantern, compact)
            if (l.scene.lanterns.any { it.gone }) NightLegend(CemeteryPainter.Glyph.Gone, words.gone, compact)
        }
    }
}

@Composable
private fun NightLegend(kind: CemeteryPainter.Glyph, text: String, compact: Boolean) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy((if (compact) 4 else 6).dp)) {
        CemeteryGlyph(kind, if (compact) 12f else 14f)
        NightText(text, if (compact) 10f else 11f, alpha = 0.72f)
    }
}

@Composable
private fun NightText(text: String, size: Float, modifier: Modifier = Modifier, height: Float? = null, weight: FontWeight = FontWeight.Normal, alpha: Float = 1f) =
    FixedText(text, size, snow.copy(alpha = alpha), modifier, height, weight)

/** 图上、图底下的一段字：大小是定死的（dp，不跟着系统的字号：摆的位置是照它算的）；height：这一行多高，字在正中间 */
@Composable
internal fun FixedText(text: String, size: Float, color: Color, modifier: Modifier = Modifier, height: Float? = null, weight: FontWeight = FontWeight.Normal) {
    Text(
        text,
        if (height == null) modifier else modifier.height(height.dp).wrapContentHeight(unbounded = true),
        style = TextStyle(color = color, fontSize = with(LocalDensity.current) { size.dp.toSp() }, fontWeight = weight, fontFeatureSettings = Type.digits),
        maxLines = 1,
        softWrap = false,
    )
}

/** 左右正中间在 x、上边在 y（dp），自己不占地方 */
internal fun Modifier.centered(x: Float, y: Float): Modifier = layout { m, _ ->
    val p = m.measure(Constraints())
    layout(0, 0) { p.place((x * density - p.width / 2f).roundToInt(), (y * density).roundToInt()) }
}

// ---- 说明框

/** 说明框放在点着的那一样上面，放不下就放下面，左右不出卡片；reading：点着坡上的一处时，往下画一道虚线到哪儿（dp） */
@Composable
private fun NightBubble(title: String, lines: List<String>, target: Rect, reading: Float?) {
    if (reading != null) {
        Canvas(Modifier.fillMaxSize()) {
            inDp {
                val p = target.center
                drawLine(snow.copy(alpha = 0.6f), p, Offset(p.x, reading), 1f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(3f, 3f)))
                drawCircle(NightInk.soil, target.width / 2 + 1.5f, p)
                drawCircle(snow, target.width / 2, p)
            }
        }
    }
    val shape = RoundedCornerShape(10.dp)
    Layout(
        content = {
            Column(
                Modifier.shadow(8.dp, shape).background(hexColor(0x0C1230).copy(alpha = 0.92f), shape).border(0.7.dp, snow.copy(alpha = 0.2f), shape)
                    .padding(horizontal = 11.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                NightText(title, 13f, weight = FontWeight.SemiBold)
                for (t in lines) NightText(t, 11f, alpha = 0.78f)
            }
        },
        modifier = Modifier.fillMaxSize().clearAndSetSemantics {},
    ) { items, c ->
        val side = 12.dp.toPx()
        val p = items.first().measure(Constraints(maxWidth = max(c.maxWidth - 2 * side, 0f).toInt()))
        layout(c.maxWidth, c.maxHeight) {
            val x = max(min(target.center.x * density - p.width / 2f, c.maxWidth - p.width - side), side)
            val above = target.top * density - p.height - 10.dp.toPx()
            p.place(x.roundToInt(), (if (above >= 8.dp.toPx()) above else target.bottom * density + 10.dp.toPx()).roundToInt())
        }
    }
}

// ---- 单独用的

/** 对比用的小图：不动、没有字。layout 是 mini 的；几张一起比时 longest、most 给一样的，横轴和碑的大小才是同一个标准 */
@Composable
internal fun CemeteryMini(layout: CemeteryLayout, modifier: Modifier = Modifier) {
    val sky = remember(layout) { NightSky(layout.size, compact = true, horizon = layout.base, mini = true) }
    val painter = remember(layout) { CemeteryPainter(layout) }
    Canvas(modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
        inDp {
            sky.draw(this)
            painter.drawGround(this, null)
            painter.drawGlow(this, STILL, false)
            painter.drawLights(this, STILL)
        }
    }
}

/** 一块小碑、一盏小灯：图例和列表里用 */
@Composable
internal fun CemeteryGlyph(kind: CemeteryPainter.Glyph, height: Float, modifier: Modifier = Modifier, tier: String = "") {
    val wide = height * 0.86f
    Canvas(modifier.size(wide.dp, height.dp)) { inDp { CemeteryPainter.drawGlyph(this, kind, tier, Size(wide, height)) } }
}
