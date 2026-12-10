package com.cca.remote

import com.cca.remote.ui.SyncFrames
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 同步输出（DEC 2026）攒成一整块再交给页面（ui/SyncFrames.kt；和 Mac 的 SyncFramesTests 一项对一项） */
class SyncFramesTest {
    private val esc = "\u001b"
    private val begin = "$esc[?2026h"
    private val end = "$esc[?2026l"

    private fun run(chunks: List<String>): Pair<List<String>, SyncFrames> {
        val f = SyncFrames()
        return chunks.map { String(f.take(it.toByteArray())) } to f
    }

    @Test
    fun plainOutputPassesThrough() {
        val (outs, f) = run(listOf("没有标记的$esc[31m输出$esc[0m"))
        assertEquals(listOf("没有标记的$esc[31m输出$esc[0m"), outs)
        assertFalse(f.holding)
    }

    @Test
    fun aWholeFrameInOneChunk() {
        val (outs, f) = run(listOf("前${begin}一帧${end}后"))
        assertEquals(listOf("前一帧后"), outs)
        assertFalse(f.holding)
        assertEquals(1, f.holds)
    }

    @Test
    fun aFrameAcrossChunksIsHeldTillItEnds() {
        val (outs, f) = run(listOf("a${begin}一帧的", "前半", "后半${end}b"))
        assertEquals(listOf("a", "", "一帧的前半后半b"), outs)
        assertFalse(f.holding)
    }

    @Test
    fun marksCutInTwoAreJoinedFirst() {
        assertEquals(listOf("x", "", "中间尾"), run(listOf("x$esc[?20", "26h中间$esc[?2026", "l尾")).first)
    }

    @Test
    fun otherSequencesThatLookLikeTheMarkPassThrough() {
        // 问支不支持同步输出（DECRQM）
        assertEquals(listOf("", "$esc[?2026\$p"), run(listOf("$esc[?2026", "\$p")).first)
    }

    @Test
    fun anotherEscapeAtTheEndIsNotHeld() {
        assertEquals(listOf("清到行尾$esc[K"), run(listOf("清到行尾$esc[K")).first)
    }

    @Test
    fun aLoneEscAtTheEndWaitsForTheNextChunk() {
        assertEquals(listOf("字", "$esc[31m红"), run(listOf("字$esc", "[31m红")).first)
    }

    @Test
    fun anEndWithoutABeginIsDropped() {
        val (outs, f) = run(listOf("多余的结束${end}照常"))
        assertEquals(listOf("多余的结束照常"), outs)
        assertFalse(f.holding)
    }

    @Test
    fun aBeginWhileHoldingIsTheSameFrame() {
        val (outs, f) = run(listOf("${begin}外${begin}里${end}后"))
        assertEquals(listOf("外里后"), outs)
        assertEquals(1, f.holds)
    }

    @Test
    fun aTimeoutHandsOverWhatIsHeld() {
        val f = SyncFrames()
        f.take("${begin}没结束的$esc[?20".toByteArray())
        assertEquals("没结束的$esc[?20", String(f.flush()))
        assertFalse(f.holding)
        assertEquals("下一块", String(f.take("下一块".toByteArray())))
    }

    @Test
    fun randomCutsNeverStopMidFrame() {
        // 随便切：交出去的接起来就是拿掉标记的原文，每次交完都不停在一帧的中间（Mac 那一份同样的种子、同样的切法）
        var seed = 7L
        fun next(n: Int): Int {
            seed = seed * 6364136223846793005L + 1442695040888963407L
            return ((seed ushr 33) % n).toInt()
        }
        val pieces = listOf("行\r\n", "$esc[2K", "$esc[?25l", "$esc[?25h", "$esc[3A", "──", "$esc[?2026\$p", "x").map { it.toByteArray() }
        val stream = ArrayList<Byte>()
        val stripped = ArrayList<Byte>()
        val inside = HashSet<Int>()
        repeat(300) {
            val framed = next(3) > 0
            if (framed) stream.addAll(begin.toByteArray().toList())
            val start = stripped.size
            repeat(1 + next(6)) {
                val p = pieces[next(pieces.size)]
                stream.addAll(p.toList())
                stripped.addAll(p.toList())
            }
            if (framed) {
                stream.addAll(end.toByteArray().toList())
                for (i in (start + 1) until stripped.size) inside.add(i)
            }
        }
        val all = stream.toByteArray()
        val g = SyncFrames()
        val got = ArrayList<Byte>()
        var cutMidFrame = 0
        var i = 0
        while (i < all.size) {
            val n = minOf(all.size - i, 1 + next(40))
            got.addAll(g.take(all.copyOfRange(i, i + n)).toList())
            if (got.size in inside) cutMidFrame += 1
            i += n
        }
        got.addAll(g.flush().toList())
        assertArrayEquals(stripped.toByteArray(), got.toByteArray())
        assertTrue("$cutMidFrame", cutMidFrame == 0)
    }
}
