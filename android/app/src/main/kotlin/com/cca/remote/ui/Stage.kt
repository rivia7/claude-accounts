// 一直在动的画（「Claude 墓碑」的夜景、总览的插画）里会动的那几样：照什么钟走、怎么画。iPhone 的 LayerStage.swift 把画好的小图交给系统的渲染进程去挪，
// 每一帧 App 什么都不做；Android 没有给 App 用的这一套，要自己一帧一帧地画，而且有一处动了，整个窗口都要跟着重画一遍。省在三处：几处的钟踩在同一个点上，
// 同一帧里一起画（各走各的话，几张卡片一秒要画几十帧）；不动的整块留成一张图，重画时只贴（keptLayer）；会动的先各画成一张小图（Sprite），每一帧只挪、转、
// 放大缩小，不重画渐变和路径
package com.cca.remote.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.center
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.sin

/** 会动的几处共用的几种钟：一秒几格。慢的踩在快的格上，同一帧里一起画 */
enum class Beat(perSecond: Int) {
    /** 动得慢的：星星、热气、zZ、汗 */
    Slow(6),

    /** 火苗、灯、雾，打字的手、屏幕上的代码 */
    Usual(12),

    /** 走得快、一会儿就没了的：流星 */
    Quick(24);

    private val step = 1_000_000_000L / 24 * (24 / perSecond)

    /** 这一刻（纳秒）在哪一格（秒）。同一格里是同一个数：早到了一点又来一次，不多画一帧 */
    fun at(nanos: Long): Double = nanos / step * step / 1e9

    /** 下一格从哪一刻（纳秒）开始 */
    fun next(nanos: Long): Long = (nanos / step + 1) * step

    companion object {
        /** 不动的时候都停在这一刻（秒）：静止的一张也是设计过的 */
        const val STILL = 0.37
    }
}

/** 等到哪一刻：几处等同一刻的一起醒。各等各的话，有的赶上这一帧、有的落到下一帧，一格就画了两遍 */
private object Bell {
    private val scope = CoroutineScope(Dispatchers.Main.immediate)
    private val rings = HashMap<Long, Job>()

    /** at：照 System.nanoTime 的纳秒（每一帧的时间也是照它的） */
    suspend fun wait(at: Long) = rings.getOrPut(at) {
        scope.launch {
            delay(max((at - System.nanoTime()) / 1_000_000, 0) + 1)
            rings.remove(at)
        }
    }.join()
}

/** 现在是第几秒：只在画的时候读，不连累不动的那些。不动时停在 Beat.STILL；App 到了后台、这一块滚出了屏幕就不走了 */
@Composable
internal fun stageClock(running: Boolean, beat: Beat = Beat.Usual): State<Double> =
    produceState(Beat.STILL, running, beat) {
        if (!running) {
            value = Beat.STILL
            return@produceState
        }
        while (true) {
            val now = withFrameNanos { it.also { at -> value = beat.at(at) } }
            Bell.wait(beat.next(now))
        }
    }

/** 偶尔走一下、走得快的（every 秒一次，一次走 long 秒）：只在它走的时候画，别的时候是 null */
@Composable
internal fun rareClock(running: Boolean, every: Double, long: Double): State<Double?> =
    produceState<Double?>(null, running) {
        value = null
        val round = (every * 1e9).toLong()
        while (running) {
            val now = withFrameNanos { it.also { at -> value = Beat.Quick.at(at).takeIf { at % round < long * 1e9 } } }
            Bell.wait(if (value != null) Beat.Quick.next(now) else (now / round + 1) * round)
        }
    }

/** 自己一层：每一帧只重录它，不连着旁边不动的字、图一起 */
internal fun Modifier.ownLayer(): Modifier = graphicsLayer {}

/** 不动的：画一次留着（离屏的一张），别处有东西在动、页面在滚时直接贴这一张。这一张只有它自己这么大：画到外面去的会被切掉 */
internal fun Modifier.keptLayer(): Modifier = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }

/** 正弦来回（-1…1）：t 秒时，每秒走 speed 弧度，0 秒时在 phase */
internal fun wave(t: Double, speed: Double, phase: Double = 0.0): Float = sin(speed * t + phase).toFloat()

/** 画一次的小图：size 多大（画它时用的单位），一个单位占 zoom 个像素；pin 是图里的哪一点落在要画的地方，转、放大缩小也绕着它 */
internal class Sprite(size: Size, val zoom: Float, val pin: Offset = size.center, draw: DrawScope.() -> Unit) {
    val image = ImageBitmap(ceil(size.width * zoom).toInt(), ceil(size.height * zoom).toInt())

    init {
        val all = Size(image.width.toFloat(), image.height.toFloat())
        CanvasDrawScope().draw(Density(zoom), LayoutDirection.Ltr, Canvas(image), all) { scale(zoom, zoom, Offset.Zero, draw) }
    }
}

/** 把小图画在 at：横、竖各放大几倍，转几度 */
internal fun DrawScope.put(s: Sprite, at: Offset, sx: Float = 1f, sy: Float = sx, turn: Float = 0f, alpha: Float = 1f, blend: BlendMode = BlendMode.SrcOver) =
    withTransform({
        translate(at.x, at.y)
        if (turn != 0f) rotate(turn, Offset.Zero)
        scale(sx / s.zoom, sy / s.zoom, Offset.Zero)
    }) { drawImage(s.image, Offset(-s.pin.x * s.zoom, -s.pin.y * s.zoom), alpha, blendMode = blend) }
