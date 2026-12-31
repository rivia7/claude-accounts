package com.cca.remote

import com.cca.remote.ui.TermFrame
import com.cca.remote.ui.TermGeometry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 终端的缩放、位置（TermGeometry，iPhone 的 TerminalBox 那一套）和这块屏幕放得下几列几行 */
class TermGeometryTest {
    @Test
    fun wideSessionsFitTheWidth() {
        val g = TermGeometry(1000f, 2000f, 1600f, 1200f)
        assertEquals(0.625f, g.fit, 1e-6f)
        assertEquals(0.625f, g.minZoom, 1e-6f)
        val f = g.bottom(g.fit)
        assertEquals(TermFrame(0.625f, 0f, 0f), f)
        assertTrue(g.atBottom(f))
        assertFalse(g.wide(f))
        assertTrue(g.wide(TermFrame(1f, 0f, 0f)))
    }

    @Test
    fun tallSessionsScroll() {
        val g = TermGeometry(1000f, 800f, 800f, 2400f)
        assertEquals(1f, g.fit, 0f)
        assertEquals(800f / 2400f, g.minZoom, 1e-6f)
        val b = g.bottom(1f)
        assertEquals(-1600f, b.ty, 1e-3f)
        assertTrue(g.atBottom(b))
        val up = g.pan(b, 0f, 500f)
        assertEquals(-1100f, up.ty, 1e-3f)
        assertFalse(g.atBottom(up))
        assertEquals("到顶为止", 0f, g.pan(b, 0f, 5000f).ty, 0f)
        assertEquals("不比屏幕宽的左右不动", 0f, g.pan(b, 300f, 0f).tx, 0f)
    }

    @Test
    fun pinchKeepsThePointUnderTheFingers() {
        val g = TermGeometry(1000f, 1000f, 2000f, 2000f)
        val f = TermFrame(1f, -500f, -500f)
        val z = g.zoomAt(f, 0.75f, 400f, 300f)
        assertEquals(0.75f, z.zoom, 1e-6f)
        assertEquals(400f, z.tx + 900f * 0.75f, 1e-3f)
        assertEquals(300f, z.ty + 800f * 0.75f, 1e-3f)
        assertEquals("最小：整个会话都在屏幕上", 0.5f, g.zoomAt(f, 0.1f, 0f, 0f).zoom, 1e-6f)
        assertEquals("最大是原样", 1f, g.zoomAt(f, 4f, 0f, 0f).zoom, 0f)
    }

    @Test
    fun cellsAndFitting() {
        val g = TermGeometry(800f, 480f, 800f, 480f)
        val f = TermFrame()
        assertEquals(0 to 0, g.cellAt(f, 0f, 0f, 80, 24))
        assertEquals(79 to 23, g.cellAt(f, 799f, 479f, 80, 24))
        assertNull(g.cellAt(f, 800f, 10f, 80, 24))
        assertEquals("外面的算最近的那一格", 79 to 0, g.nearest(f, 900f, -5f, 80, 24))
        assertEquals(1 to 23, g.nearest(f, 15f, 1000f, 80, 24))
        assertNull(g.nearest(f, 0f, 0f, 0, 24))
        assertEquals(57 to 37, TermGeometry.fitting(1080f, 2000f, 18.9f, 53.6f))
        assertEquals("协议认的最小 2", 2 to 2, TermGeometry.fitting(10f, 10f, 20f, 40f))
        assertEquals("最大 1000", 1000 to 1000, TermGeometry.fitting(1e6f, 1e6f, 1f, 1f))
    }
}
