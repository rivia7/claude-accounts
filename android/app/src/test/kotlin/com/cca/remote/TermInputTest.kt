package com.cca.remote

import android.view.KeyEvent
import com.cca.remote.kit.KeyEncoder
import com.cca.remote.kit.KeyMode
import com.cca.remote.kit.TermKey
import com.cca.remote.ui.ClipImage
import com.cca.remote.ui.DeadKeys
import com.cca.remote.ui.TermInput
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 输入法打的、实体键盘按的怎么编（TermInput）：照 iPhone 的 SwiftTerm 加 KeyEncoder */
class TermInputTest {
    private val e = Char(0x1b).toString()
    private val legacy = KeyMode.legacy

    private fun s(b: ByteArray?): String? = b?.let { String(it) }

    private fun hw(
        code: Int,
        char: Int = 0,
        plain: Int = char,
        ctrl: Boolean = false,
        alt: Boolean = false,
        shift: Boolean = false,
        meta: Boolean = false,
        m: KeyMode = legacy,
    ) = s(TermInput.hardware(code, char, plain, ctrl, alt, shift, meta, m))

    @Test
    fun appTakesKeyboard() {
        val pops = { tablet: Boolean, windowed: Boolean -> TermInput.popsKeyboard(tablet, windowed, hardKeys = false, keyboardUp = false) }
        assertTrue("手机整个屏幕：一打开就弹（iPhone 也这样）", pops(false, false))
        assertFalse("平板、展开的折叠屏（整个屏幕的分栏、竖着照手机排的整页）：不弹，点了终端才弹", pops(true, false))
        assertFalse("手机分屏、开小窗：不弹", pops(false, true))
        assertFalse("平板分屏：不弹", pops(true, true))
        for (tablet in listOf(false, true)) for (windowed in listOf(false, true)) {
            assertTrue("接着实体键盘：软键盘不出来，照旧接", TermInput.popsKeyboard(tablet, windowed, hardKeys = true, keyboardUp = false))
            assertTrue("软键盘正在别的终端上弹着（平板分栏里换一格）：接过来", TermInput.popsKeyboard(tablet, windowed, hardKeys = false, keyboardUp = true))
        }
    }

    /** 按键条出不出来、带不带回车（TermInput.keyBar；iPhone 的 PinnedKeys 一样）：「一直显示按键条」默认开着 */
    @Test
    fun keyBarShown() {
        val bar = { pinned: Boolean, open: Boolean, closed: Boolean, typing: Boolean ->
            TermInput.keyBar(pinned, readOnly = false, open = open, closed = closed, typing = typing)
        }
        assertEquals("开着、键盘没出来：按键条照样在终端下面，多一个回车", TermInput.Bar.KeysAndEnter, bar(true, true, false, false))
        assertEquals("开着、键盘在：用键盘上的回车", TermInput.Bar.Keys, bar(true, true, false, true))
        assertEquals("开着、正在接或者断了在重新连接：照样在（终端的大小不跟着变）", TermInput.Bar.KeysAndEnter, bar(true, false, false, false))
        assertEquals("开着、会话关掉了：没有", TermInput.Bar.None, bar(true, false, true, false))
        assertEquals("关着、键盘在：和以前一样", TermInput.Bar.Keys, bar(false, true, false, true))
        assertEquals("关着、键盘没出来：没有", TermInput.Bar.None, bar(false, true, false, false))
        assertEquals("关着、没接着：没有", TermInput.Bar.None, bar(false, false, false, true))
        for (pinned in listOf(false, true)) for (typing in listOf(false, true)) {
            assertEquals("只看的不打字：没有按键条", TermInput.Bar.None, TermInput.keyBar(pinned, readOnly = true, open = true, closed = false, typing = typing))
        }
    }

    @Test
    fun typedText() {
        assertEquals("abc 中文", s(TermInput.typed("abc 中文", false, legacy)))
        assertEquals("单独一个换行是回车", "\r", s(TermInput.typed("\n", false, legacy)))
        assertNull("带换行的一段是粘贴：交给页面", TermInput.typed("a\nb", false, legacy))
        assertEquals("Ctrl 只带给头一个字", Char(3).toString() + "x", s(TermInput.typed("cx", true, legacy)))
        assertEquals("\t", s(TermInput.typed("\t", false, legacy)))
        val all = KeyMode(kitty = 1 or 8)
        assertEquals(s(KeyEncoder.bytes(TermKey(TermKey.Base.Char('a'.code)), all)), s(TermInput.typed("a", false, all)))
        assertEquals("落单的代理项编不成键：照原样写（成了 ?），不崩", "?x", s(TermInput.typed(Char(0xD800).toString() + "x", true, legacy)))
        assertEquals("?", s(TermInput.typed(Char(0xDC00).toString(), false, all)))
    }

    @Test
    fun hardwareKeys() {
        assertEquals("\r", hw(KeyEvent.KEYCODE_ENTER, '\n'.code))
        assertEquals("Shift+回车是换行", "\n", hw(KeyEvent.KEYCODE_ENTER, '\n'.code, shift = true))
        assertEquals("Meta+. 是 Esc", e, hw(KeyEvent.KEYCODE_PERIOD, '.'.code, meta = true))
        assertNull("Meta 加别的键不归终端", hw(KeyEvent.KEYCODE_C, 'c'.code, meta = true))
        assertEquals(Char(3).toString(), hw(KeyEvent.KEYCODE_C, 'c'.code, ctrl = true))
        assertEquals(e + "x", hw(KeyEvent.KEYCODE_X, 'x'.code, alt = true))
        assertEquals("大写的 A 就是 A", "A", hw(KeyEvent.KEYCODE_A, 'A'.code, shift = true))
        assertEquals(e + "[A", hw(KeyEvent.KEYCODE_DPAD_UP))
        assertEquals(e + "OA", hw(KeyEvent.KEYCODE_DPAD_UP, m = KeyMode(appCursor = true)))
        assertEquals(e + "[Z", hw(KeyEvent.KEYCODE_TAB, '\t'.code, shift = true))
        assertEquals(e + "[3~", hw(KeyEvent.KEYCODE_FORWARD_DEL))
        assertEquals(s(KeyEncoder.bytes(TermKey(TermKey.Base.Backspace), legacy)), hw(KeyEvent.KEYCODE_DEL))
        assertNull(hw(KeyEvent.KEYCODE_VOLUME_UP))
        val kitty = KeyMode(kitty = 1)
        assertEquals(s(KeyEncoder.bytes(TermKey(TermKey.Base.Enter, TermKey.Mods.shift), kitty)), hw(KeyEvent.KEYCODE_ENTER, '\n'.code, shift = true, m = kitty))
    }

    /** 和 Ctrl（会话要消除歧义时还有 Alt）一起按的照不带 Shift 的字报、Shift 另算（ios/Tests/KitTests 的 Ctrl+Shift+b 是 CSI 98;6u）；AltGr 打出的字照字发 */
    @Test
    fun modifiedKeys() {
        assertEquals(e + "[97;6u", hw(KeyEvent.KEYCODE_A, 'A'.code, 'a'.code, ctrl = true, shift = true))
        val kitty = KeyMode(kitty = 1)
        assertEquals(e + "[97;6u", hw(KeyEvent.KEYCODE_A, 'A'.code, 'a'.code, ctrl = true, shift = true, m = kitty))
        assertEquals(e + "[97;4u", hw(KeyEvent.KEYCODE_A, 'A'.code, 'a'.code, alt = true, shift = true, m = kitty))
        assertEquals("传统的写法里 Alt+Shift+A 是 ESC A", e + "A", hw(KeyEvent.KEYCODE_A, 'A'.code, 'a'.code, alt = true, shift = true))
        assertEquals("德文键盘的 AltGr+Q", "@", hw(KeyEvent.KEYCODE_Q, '@'.code, 'q'.code))
        assertEquals("Ctrl+Shift+2 照 2 报", e + "[50;6u", hw(KeyEvent.KEYCODE_2, '@'.code, '2'.code, ctrl = true, shift = true))
    }

    /** F1～F12、Insert、Delete、PageUp、PageDown：照 SwiftTerm 的 KittyKeyboardEncoder（带修饰键的、kitty 键盘协议的） */
    @Test
    fun functionKeys() {
        assertEquals(e + "OP", hw(KeyEvent.KEYCODE_F1))
        assertEquals(e + "OR", hw(KeyEvent.KEYCODE_F3))
        assertEquals(e + "[1;2P", hw(KeyEvent.KEYCODE_F1, shift = true))
        assertEquals(e + "[1;5S", hw(KeyEvent.KEYCODE_F4, ctrl = true))
        assertEquals(e + "[15~", hw(KeyEvent.KEYCODE_F5))
        assertEquals(e + "[21~", hw(KeyEvent.KEYCODE_F10))
        assertEquals(e + "[24;5~", hw(KeyEvent.KEYCODE_F12, ctrl = true))
        assertEquals(e + "[2~", hw(KeyEvent.KEYCODE_INSERT))
        assertEquals(e + "[3~", hw(KeyEvent.KEYCODE_FORWARD_DEL))
        assertEquals(e + "[3;5~", hw(KeyEvent.KEYCODE_FORWARD_DEL, ctrl = true))
        assertEquals(e + "[5~", hw(KeyEvent.KEYCODE_PAGE_UP))
        assertEquals(e + "[6;2~", hw(KeyEvent.KEYCODE_PAGE_DOWN, shift = true))
        assertNull("Meta 加功能键不归终端", hw(KeyEvent.KEYCODE_F1, meta = true))
        val kitty = KeyMode(kitty = 1)
        assertEquals(e + "[P", hw(KeyEvent.KEYCODE_F1, m = kitty))
        assertEquals("kitty 键盘协议里 F3 是 CSI 13~", e + "[13~", hw(KeyEvent.KEYCODE_F3, m = kitty))
        assertEquals(e + "[13;3~", hw(KeyEvent.KEYCODE_F3, alt = true, m = kitty))
        assertEquals(e + "[1;5Q", hw(KeyEvent.KEYCODE_F2, ctrl = true, m = kitty))
        assertEquals("只报按下松开（2）、不消除歧义的还是 SS3", e + "OQ", hw(KeyEvent.KEYCODE_F2, m = KeyMode(kitty = 2)))
    }

    /** 只看的终端上实体键盘的 Ctrl+C 关掉它：只按着 Ctrl 才算（和 iPhone 的 keyboardShortcut("c", modifiers: .control) 一样） */
    @Test
    fun ctrlCOnAViewOnlyTerminal() {
        assertTrue(TermInput.ctrlC(KeyEvent.KEYCODE_C, ctrl = true, alt = false, shift = false, meta = false))
        assertFalse("Ctrl+Alt+C", TermInput.ctrlC(KeyEvent.KEYCODE_C, ctrl = true, alt = true, shift = false, meta = false))
        assertFalse("Ctrl+Shift+C", TermInput.ctrlC(KeyEvent.KEYCODE_C, ctrl = true, alt = false, shift = true, meta = false))
        assertFalse("只按 C", TermInput.ctrlC(KeyEvent.KEYCODE_C, ctrl = false, alt = false, shift = false, meta = false))
        assertFalse("Ctrl+V", TermInput.ctrlC(KeyEvent.KEYCODE_V, ctrl = true, alt = false, shift = false, meta = false))
        // 能操作的终端上编出来的 Ctrl+C 正是 kit 认的那一下（送不到程序时关掉终端：KeyEncoder.isCtrlC）
        assertTrue(KeyEncoder.isCtrlC(TermInput.hardware(KeyEvent.KEYCODE_C, 'c'.code, 'c'.code, true, false, false, false, legacy)!!))
        assertTrue(KeyEncoder.isCtrlC(TermInput.typed("c", true, legacy)!!))
        assertTrue(KeyEncoder.isCtrlC(TermInput.hardware(KeyEvent.KEYCODE_C, 'c'.code, 'c'.code, true, false, false, false, KeyMode(kitty = 1))!!))
    }

    /** 剪贴板里只有图片（没有字）时「粘贴」贴图片；拖进来的有图片就当图片（和 iPhone、iPad 一样） */
    @Test
    fun clipboardImages() {
        assertTrue(ClipImage.only(listOf("image/png")))
        assertTrue("图片的地址不算字", ClipImage.only(listOf("image/jpeg", "text/uri-list")))
        assertFalse("有字照旧贴字", ClipImage.only(listOf("image/png", "text/plain")))
        assertFalse(ClipImage.only(listOf("text/plain")))
        assertFalse(ClipImage.only(emptyList()))
        assertTrue(ClipImage.has(listOf("text/plain", "IMAGE/WEBP")))
        assertFalse(ClipImage.has(listOf("text/html")))
    }

    /** 死键：和下一个字合成；按两下、跟着空格的是这个符号自己；合不成、和 Ctrl 一起按的不合成（外面先打出这个符号） */
    @Test
    fun deadKeys() {
        val acute = 0xB4
        // 照 KeyCharacterMap.getDeadChar：同一个、空格是这个符号自己，别的查表
        val d = DeadKeys { a, c -> if (c == a || c == ' '.code) a else if (a == acute && c == 'e'.code) 0xE9 else 0 }
        assertEquals(0, d.press(acute))
        assertEquals(acute, d.pending)
        assertEquals(0xE9, d.composed('e'.code, plain = true))
        assertEquals("和 Ctrl 一起按的不合成", 0, d.composed('e'.code, plain = false))
        assertEquals("合不成", 0, d.composed('x'.code, plain = true))
        assertEquals(acute, d.composed(' '.code, plain = true))
        d.clear()
        assertEquals(0, d.pending)
        d.press(acute)
        assertEquals("按两下：这个符号自己，不再记着", acute, d.press(acute))
        assertEquals(0, d.pending)
        d.press(acute)
        assertEquals("换了一个死键：先打出前一个", acute, d.press('^'.code))
        assertEquals('^'.code, d.pending)
    }
}
