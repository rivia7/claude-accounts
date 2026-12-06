package com.cca.remote

import com.cca.remote.kit.Span
import com.cca.remote.ui.LocalFill
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** 本地的回滚让页面翻到哪一行画（ui/LocalFill.kt）：前一半和 Mac 的契约测试（macos/Tests/ContractTests/TrackpadTests.swift）一项对一项 */
class LocalFillTest {
    // 开始时屏幕上是第 0..<10 行，往回还能翻 100 行，往新的还能翻 5 行
    private fun fill(p: Double, heading: Int, covered: Span?, ahead: Int = 0): Int? = LocalFill.next(p, heading, covered, -5, 100, 10, ahead)

    @Test
    fun likeTheMac() {
        assertNull("盖着的够：不画", fill(0.0, 0, Span(0, 10)))
        assertEquals("往回翻：缺上面的一行，多翻半屏", 7, fill(0.4, 1, Span(0, 10)))
        assertNull("翻过的够看：不画", fill(4.5, 1, Span(-7, 10)))
        assertEquals("再往回：又缺上面的", 13, fill(6.2, 1, Span(-7, 10)))
        assertEquals("往新的翻：缺下面的，多翻半屏（到最新那一屏为止）", -5, fill(-0.3, -1, Span(0, 10)))
        assertEquals("往回翻到最早那一屏为止", 100, fill(99.5, 1, Span(-95, -80)))
        assertNull("拉过头：最早那一屏有了就不画", fill(101.7, 1, Span(-100, -80)))
        assertNull("最新那一屏也一样", fill(-7.0, -1, Span(-3, 15)))
        assertEquals("还没有拼的：画手指最近的那一行", 3, fill(2.6, 1, null))
        assertNull("停着时只要看得见的那几行", fill(0.5, 0, Span(-1, 10)))
        assertEquals("停着时只要看得见的那几行", 1, fill(0.5, 0, Span(0, 10)))
    }

    @Test
    fun aheadOfTheFinger() {
        // 页面两三帧才交来：往手指走的方向多算 ahead 行，还没露出空着的行就先要
        assertNull(fill(0.4, 1, Span(-3, 10)))
        assertEquals(10, fill(0.4, 1, Span(-3, 10), ahead = 3))
        assertEquals("往新的翻也一样", -5, fill(0.0, -1, Span(-20, 12), ahead = 3))
        assertNull(fill(0.0, -1, Span(-20, 14), ahead = 3))
        // 只往手指走的那一边多算：后面缺的照样要
        assertEquals(0, fill(0.4, 1, Span(-12, 9), ahead = 10))
        // 最多多算到画出来的那一帧还连着看得见的那几行（十行的屏幕是 3 行）：甩得再快也不跳过去
        assertEquals(fill(0.4, 1, Span(0, 10), ahead = 3), fill(0.4, 1, Span(0, 10), ahead = 40))
        assertEquals(10, fill(0.4, 1, Span(0, 10), ahead = 40))
        // 到最早那一屏为止
        assertEquals(100, fill(95.0, 1, Span(-96, -85), ahead = 10))
    }
}
