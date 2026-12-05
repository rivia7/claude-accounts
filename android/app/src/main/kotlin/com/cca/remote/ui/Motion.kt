package com.cca.remote.ui

import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector4D
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsIgnoringVisibility
import androidx.compose.foundation.layout.systemBarsIgnoringVisibility
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.node.GlobalPositionAwareModifierNode
import androidx.compose.ui.node.LayoutModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.toSize
import com.cca.remote.BuildConfig
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

// 进出全屏、平板上收起会话列表、分栏里几格换了位置的过渡动画（iPhone、iPad 是 .snappy(duration: 0.25)）。终端（WebView 里的 xterm.js）
// 不跟着动画一帧一帧改大小：布局一下子换成最后的样子，终端照最后的大小排一次（TermView 量一次、报给会话一次）；上面那一栏、旁边那一排、
// 会话列表滑进滑出（SlideAway），挪了地方的从原来画的地方挪过去（glide：分栏里的每一格连框带标题栏一起变大小，终端照最后的大小从左上角摆、
// 超出去的剪掉），新放进来的淡入（appear）。系统设置里把动画关了时一下子换过去（Compose 照系统的动画时长）

/**
 * iPhone 的 .snappy(duration: 0.25)：0.25 秒、回弹一点点的弹簧。SwiftUI 的 snappy 是 bounce 0.15，换成 Compose 的说法（质量都是 1）：
 * 阻尼比 1 − 0.15，劲度 (2π / 0.25)²
 */
internal fun <T> snappy(threshold: T? = null): SpringSpec<T> = spring(dampingRatio = 0.85f, stiffness = 631.7f, visibilityThreshold = threshold)

/**
 * 终端那一页（手机上整页的终端、平板的分栏）让开的地方：全屏时状态栏、导航栏收起来，只让开挖孔和键盘；不全屏时照状态栏、导航栏在的时候让。
 * 不跟着系统栏收起、出来的那一段动画一帧一帧变（WindowInsets.safeDrawing 会跟着），终端一下子换成最后的大小。系统不让收起的照样让开：
 * 分屏、自由窗口里状态栏、导航栏一直在（不理 MainActivity 的 hide）；键盘出来时导航栏跟着出来（接着实体键盘时键盘不占地方，导航栏照样在）
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun termInsets(full: Boolean): WindowInsets {
    val stay = barsStay()
    val keyboard = WindowInsets.isImeVisible
    val cut = WindowInsets.displayCutout.union(WindowInsets.ime)
    return when {
        !full || stay -> cut.union(WindowInsets.systemBarsIgnoringVisibility)
        keyboard -> cut.union(WindowInsets.navigationBarsIgnoringVisibility)
        else -> cut
    }
}

/** 在分屏、自由窗口里（isInMultiWindowMode：系统栏收不起来）。进出分屏时配置跟着变（LocalConfiguration 换一份），照它重新看 */
@Composable
internal fun barsStay(): Boolean {
    val config = LocalConfiguration.current
    val activity = LocalActivity.current
    return remember(config, activity) { activity?.isInMultiWindowMode == true }
}

/** SlideAway 的那一栏在哪一边：上面（标题栏），开头的那一边（旁边那一排页、会话列表） */
internal enum class BarSide { Top, Start }

/**
 * 一栏（终端上面的标题栏、平板旁边那一排页、会话列表）和它让出来的地方：shown 变了，content 一下子换成新的大小、新的位置，那一栏盖在
 * content 上面跟着动画滑进来、滑出去（上面的那种同时淡入淡出：滑到头时还有一截在挖孔那一条里），滑出去以后不再画它。外面那一层也挪了的
 * （会话列表在旁边那一排右边、标题栏在会话列表右边）从原来的地方挪过去（glide），不跳一下。iPhone 收起导航栏、iPad 收起侧栏是一样的 0.25 秒
 */
@Composable
internal fun SlideAway(shown: Boolean, side: BarSide, modifier: Modifier = Modifier, bar: @Composable () -> Unit, content: @Composable () -> Unit) {
    val f = animateFloatAsState(if (shown) 1f else 0f, snappy(0.001f), label = "slide")
    val present by remember(shown) { derivedStateOf { shown || f.value > 0.001f } }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val aside: @Composable () -> Unit = {
        if (present) {
            Box(
                Modifier.glide(shown).graphicsLayer {
                    val gone = 1f - f.value
                    if (side == BarSide.Top) {
                        translationY = -gone * size.height
                        alpha = f.value.coerceIn(0f, 1f)
                    } else {
                        translationX = (if (rtl) gone else -gone) * size.width
                    }
                },
            ) { bar() }
        }
    }
    Layout(listOf(content, aside), modifier) { (inner, bars), c ->
        val w = c.maxWidth
        val h = c.maxHeight
        val b = bars.firstOrNull()?.measure(if (side == BarSide.Top) Constraints(w, w, 0, h) else Constraints(0, w, h, h))
        val take = if (!shown || b == null) 0 else if (side == BarSide.Top) b.height else b.width
        val rest = if (side == BarSide.Top) Constraints.fixed(w, (h - take).coerceAtLeast(0)) else Constraints.fixed((w - take).coerceAtLeast(0), h)
        val ps = inner.map { it.measure(rest) }
        layout(w, h) {
            for (p in ps) if (side == BarSide.Top) p.place(0, take) else p.placeRelative(take, 0)
            b?.placeRelative(0, 0)
        }
    }
}

/**
 * 换布局时（key 变了：进出全屏、几格换了、换了位置、收起会话列表）这一块从原来画在哪、多大，跟着动画挪到新的地方（照画面上的位置算：
 * 外面那一层一起挪了、变了大小也接得上）；别的变化（键盘弹出、转屏、改窗口大小）一下子换过去。resize：里面的东西照动画里的大小排
 * （外面给的要是定死的大小：分栏里一格的框、标题栏跟着变，终端另外照最后的大小排）；不然一下子就是最后的大小，只挪位置（手机上整页的终端：
 * 黑底上看不出框）
 */
internal fun Modifier.glide(key: Any?, resize: Boolean = false): Modifier = this then GlideElement(key, resize)

/**
 * TestDriver 用（只在调试版里说，--ez sizes true）：换布局时开始挪了 → glide；挪完了、照最后的大小量过、摆好了 → glide end
 * （resize 的挪完了还是别的大小：glide stuck 量的宽x高 最后的宽x高）
 */
internal var glideSpy: ((String) -> Unit)? = null

private data class GlideElement(val key: Any?, val resize: Boolean) : ModifierNodeElement<GlideNode>() {
    override fun create() = GlideNode(key, resize)

    override fun update(node: GlideNode) {
        node.key = key
        node.resize = resize
    }
}

private class GlideNode(var key: Any?, var resize: Boolean) : Modifier.Node(), LayoutModifierNode, GlobalPositionAwareModifierNode {
    /** 该在的地方（画面上，像素）：上一次摆的，外面那一层自己挪了的在 onGloballyPositioned 里跟上 */
    private var target: Rect? = null

    /** 上一次摆的时候的 key：变了就是换了布局 */
    private var keyAt: Any? = null

    /** 正在挪（挪完是 null）。是快照里的状态：量大小、摆的时候读它，开始挪了、挪完了都重新量（resize 的照动画里的大小、最后照最后的大小）、重新摆 */
    private var anim by mutableStateOf<Animatable<Rect, AnimationVector4D>?>(null)

    /** resize：里面的东西上一次照多大量的；刚挪完（下一次摆的时候看量的是不是最后的大小，调试版说 glide end / glide stuck） */
    private var measured = IntSize.Zero
    private var ended = false

    override fun onDetach() {
        anim = null
        target = null
        ended = false
    }

    override fun MeasureScope.measure(measurable: Measurable, constraints: Constraints): MeasureResult {
        val p = if (resize) {
            // 外面给的是最后的大小；正在挪的、换了布局还没开始挪的（头一帧，从原来的地方挪）照现在画的大小排
            val now = anim?.value ?: target.takeIf { key != keyAt }
            val w = (now?.width?.roundToInt() ?: constraints.maxWidth).coerceAtLeast(0)
            val h = (now?.height?.roundToInt() ?: constraints.maxHeight).coerceAtLeast(0)
            measured = IntSize(w, h)
            measurable.measure(Constraints.fixed(w, h))
        } else {
            measurable.measure(constraints)
        }
        val w = if (resize) constraints.maxWidth else p.width
        val h = if (resize) constraints.maxHeight else p.height
        return layout(w, h) {
            val at = coordinates?.positionInRoot()
            if (at == null) {
                p.place(0, 0)
                return@layout
            }
            val next = Rect(at, Size(w.toFloat(), h.toFloat()))
            val last = target
            var moving = anim
            // 换了布局，或者正挪着又变了（接着挪过去）
            if (last != null && last != next && (key != keyAt || moving != null)) {
                val a = moving ?: Animatable(last, Rect.VectorConverter).also {
                    // 写进快照：下一帧重新量（resize 的这一帧还是照原来的大小量的）
                    anim = it
                    if (BuildConfig.DEBUG) glideSpy?.invoke("glide")
                }
                moving = a
                coroutineScope.launch {
                    a.animateTo(next, snappy(Rect.VisibilityThreshold))
                    if (anim === a) {
                        anim = null
                        ended = true
                    }
                }
            }
            keyAt = key
            target = next
            if (ended && moving == null) {
                ended = false
                if (BuildConfig.DEBUG) {
                    val ok = !resize || measured == IntSize(w, h)
                    glideSpy?.invoke(if (ok) "glide end" else "glide stuck " + measured.width + "x" + measured.height + " " + w + "x" + h)
                }
            }
            val shown = moving?.value ?: next
            p.place((shown.left - at.x).roundToInt(), (shown.top - at.y).roundToInt())
        }
    }

    override fun onGloballyPositioned(coordinates: LayoutCoordinates) {
        // 外面那一层自己挪了、这一层没有重新摆（盖上来的终端页滑进来这类）：记下现在在哪，换布局时从这里挪
        if (anim == null && key == keyAt) target = Rect(coordinates.positionInRoot(), coordinates.size.toSize())
    }
}

/** 新出来的（平板分栏里新放进来的一格）淡入，和 iPad 动画里插进来的一样 */
internal fun Modifier.appear(): Modifier = this then FadeInElement

private data object FadeInElement : ModifierNodeElement<FadeInNode>() {
    override fun create() = FadeInNode()

    override fun update(node: FadeInNode) = Unit
}

private class FadeInNode : Modifier.Node(), LayoutModifierNode {
    private val shown = Animatable(0f)

    override fun onAttach() {
        coroutineScope.launch { shown.animateTo(1f, snappy(0.01f)) }
    }

    override fun MeasureScope.measure(measurable: Measurable, constraints: Constraints): MeasureResult {
        val p = measurable.measure(constraints)
        return layout(p.width, p.height) { p.placeWithLayer(0, 0) { alpha = shown.value.coerceIn(0f, 1f) } }
    }
}
