package com.cca.remote.ui

import kotlin.math.floor
import kotlin.math.min

/** 终端怎么摆：缩放（1 是原样）、左上角在哪（屏幕像素，相对终端那一块的左上角；没超出屏幕的那一边是 0） */
data class TermFrame(val zoom: Float = 1f, val tx: Float = 0f, val ty: Float = 0f)

/**
 * 终端的缩放、位置（iPhone 的 TerminalBox：UIScrollView 的那一套）。终端照会话的大小排（宿主说的，没说时照这块屏幕原样放得下的），
 * 宽了缩小到放得下（fit），最小缩到整个会话都在屏幕上（minZoom），最大是原样（1）。会话的大小变了照 fit 摆、滚到最下面（bottom）；
 * 只是屏幕上这一块变了（键盘弹出、收起）保持缩放（夹到范围里），原来在最下面的还在最下面。都是屏幕像素
 */
class TermGeometry(val viewW: Float, val viewH: Float, val contentW: Float, val contentH: Float) {
    /** 宽放得下的缩放（不放大） */
    val fit: Float get() = min(1f, viewW / contentW)

    /** 最小的缩放：整个会话都在屏幕上 */
    val minZoom: Float get() = min(fit, viewH / contentH)

    fun clamp(f: TermFrame): TermFrame {
        val z = f.zoom.coerceIn(minZoom, 1f)
        return TermFrame(z, axis(f.tx, viewW, contentW * z), axis(f.ty, viewH, contentH * z))
    }

    /** 这样缩放、滚到最下面（左边对齐） */
    fun bottom(zoom: Float): TermFrame {
        val z = zoom.coerceIn(minZoom, 1f)
        return TermFrame(z, 0f, min(0f, viewH - contentH * z))
    }

    /** 现在在最下面（会话的最后一行在屏幕上；整个会话都在屏幕上也算） */
    fun atBottom(f: TermFrame): Boolean = f.ty <= viewH - contentH * f.zoom + 0.5f

    /** 比屏幕宽（左右划得动） */
    fun wide(f: TermFrame): Boolean = contentW * f.zoom > viewW + 0.5f

    /** 两指捏合：以 (x, y) 为中心缩放 factor 倍（夹到范围里），那一点下面的字不动 */
    fun zoomAt(f: TermFrame, factor: Float, x: Float, y: Float): TermFrame {
        val z = (f.zoom * factor).coerceIn(minZoom, 1f)
        val k = z / f.zoom
        return clamp(TermFrame(z, x - (x - f.tx) * k, y - (y - f.ty) * k))
    }

    fun pan(f: TermFrame, dx: Float, dy: Float): TermFrame = clamp(f.copy(tx = f.tx + dx, ty = f.ty + dy))

    /** 屏幕上的这一点是第几列、第几行（从 0 数）：不在终端上是 null */
    fun cellAt(f: TermFrame, x: Float, y: Float, cols: Int, rows: Int): Pair<Int, Int>? {
        if (cols <= 0 || rows <= 0) return null
        val c = floor((x - f.tx) / (contentW * f.zoom / cols)).toInt()
        val r = floor((y - f.ty) / (contentH * f.zoom / rows)).toInt()
        return if (c in 0 until cols && r in 0 until rows) c to r else null
    }

    /** 离屏幕上的这一点最近的是第几列、第几行：拖到终端外面的滚轮也报在终端里 */
    fun nearest(f: TermFrame, x: Float, y: Float, cols: Int, rows: Int): Pair<Int, Int>? {
        if (cols <= 0 || rows <= 0 || contentW <= 0f || contentH <= 0f) return null
        val c = floor((x - f.tx) / (contentW * f.zoom / cols)).toInt()
        val r = floor((y - f.ty) / (contentH * f.zoom / rows)).toInt()
        return c.coerceIn(0, cols - 1) to r.coerceIn(0, rows - 1)
    }

    private fun axis(t: Float, view: Float, content: Float): Float = if (content <= view) 0f else t.coerceIn(view - content, 0f)

    companion object {
        /** 这块屏幕原样（不缩放）放得下几列几行：报给会话的大小，夹到协议认的 2…1000（kit 的 Frame.validSize） */
        fun fitting(viewW: Float, viewH: Float, cellW: Float, cellH: Float): Pair<Int, Int> {
            val c = if (cellW > 0f) (viewW / cellW).toInt() else 80
            val r = if (cellH > 0f) (viewH / cellH).toInt() else 24
            return c.coerceIn(2, 1000) to r.coerceIn(2, 1000)
        }
    }
}
