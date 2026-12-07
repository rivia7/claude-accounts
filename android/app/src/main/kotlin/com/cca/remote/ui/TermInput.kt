package com.cca.remote.ui

import android.view.KeyEvent
import com.cca.remote.kit.KeyEncoder
import com.cca.remote.kit.KeyMode
import com.cca.remote.kit.TermKey
import java.io.ByteArrayOutputStream

/**
 * 键盘上打的怎么编成发给会话的字节（iPhone 上是 SwiftTerm 的 insertText、实体键盘的 pressesBegan）。照会话里的程序现在要的写法
 * （KeyMode：kitty 键盘协议的标志、DECCKM），编法在 kit 的 KeyEncoder；kit 没有的 F1～F12、Insert、Delete、PageUp、PageDown 在这里，
 * 照 SwiftTerm 的 KittyKeyboardEncoder。这里只管从 Android 的输入法、按键事件换成 TermKey，和 App 自己接键盘时弹不弹软键盘（popsKeyboard）
 */
object TermInput {
    private val ESC = Char(0x1b).toString()

    /**
     * App 自己接键盘时（刚打开、平板分栏里换到这一格、盖着的那一页拿掉）弹不弹软键盘：只有手机整个屏幕显示时一打开就弹（iPhone 也这样）。
     * 平板、展开的折叠屏上（tablet：分栏里软键盘连左边的会话列表一起盖住下半个屏幕，竖着拿、照手机排的整页终端也一样）和分屏、自由窗口里
     * （windowed：软键盘和按键条要占掉窗口的一大半）没接实体键盘、键盘也不在这一页的终端上（keyboardUp：这一格刚点过，或者软键盘正在别的终端上弹着）
     * 时不弹，点了终端才弹；接着实体键盘时软键盘不出来，照旧接（打的字一打开就进终端）。iPad 一样（TerminalSurface.autoFocus）
     */
    fun popsKeyboard(tablet: Boolean, windowed: Boolean, hardKeys: Boolean, keyboardUp: Boolean): Boolean =
        !(tablet || windowed) || hardKeys || keyboardUp

    /** 按键条出不出来（keyBar）：没有；有；有，中间那一截最前面另有一个回车 */
    enum class Bar { None, Keys, KeysAndEnter }

    /**
     * 按键条出不出来、带不带回车（iPhone 的 PinnedKeys）。pinned 是「一直显示按键条」（AppState.keysPinned，默认开）；typing 是键盘在
     * （要了键盘，而且软键盘出来了或者接着实体键盘：有回车可按）。开着时能打字、没关掉的会话一直有（正在接、断了在重新连接时也在：
     * 不然每断一次终端的大小要变两回），键盘不在时多一个回车（不弹键盘也发得出去）；关着时照以前的：接着、键盘在时才有，没有回车
     */
    fun keyBar(pinned: Boolean, readOnly: Boolean, open: Boolean, closed: Boolean, typing: Boolean): Bar =
        when {
            readOnly -> Bar.None
            pinned -> if (closed) Bar.None else if (typing) Bar.Keys else Bar.KeysAndEnter
            else -> if (open && typing) Bar.Keys else Bar.None
        }

    /**
     * 输入法提交的一段字：单独一个换行是回车（发出去）；带着换行的一段（粘贴）回 null，交给页面照括号粘贴模式发（xterm.js 的 paste）。
     * ctrl：按键条上的 Ctrl 亮着，头一个字带上 Ctrl（用掉就灭，外面管）。程序开了 kitty 的「所有键都用转义序列」（8）时每个字都照协议编
     */
    fun typed(text: String, ctrl: Boolean, m: KeyMode): ByteArray? {
        if (text == "\n" || text == "\r") return KeyEncoder.bytes(TermKey(TermKey.Base.Enter), m)
        if (text.length > 1 && (text.contains('\n') || text.contains('\r'))) return null
        val out = ByteArrayOutputStream()
        var i = 0
        var first = true
        while (i < text.length) {
            val cp = text.codePointAt(i)
            i += Character.charCount(cp)
            val key = when {
                // 落单的代理项（输入法给错了的）不是字、编不成键：照原样写（UTF-8 里成了「?」）
                cp in SURROGATES -> null
                cp == '\t'.code -> TermKey.tab
                first && ctrl -> TermKey.ctrl(cp)
                (m.kitty and 8) != 0 -> TermKey(TermKey.Base.Char(cp))
                else -> null
            }
            first = false
            out.write(if (key != null) KeyEncoder.bytes(key, m) else String(Character.toChars(cp)).toByteArray(Charsets.UTF_8))
        }
        return out.toByteArray()
    }

    /**
     * 一个按键事件（实体键盘；有的输入法也这样发退格、回车）：发什么，null 是不归终端管（返回键、音量键、⌘ 加别的键）。
     * char 是这个键打出的字（算上 Shift、AltGr；0 是不打字的键），plain 是不算 Shift 的（小写的字母）。和 Ctrl 一起按的（会话要消除歧义——
     * kitty 键盘协议的 1、8——时还有和 Alt 一起按的）是一个键加上修饰键：照 plain 报、Shift 另算（Ctrl+Shift+A 是 a 加 Ctrl、Shift，
     * 和 iPhone 一样）；别的照打出的字发，Shift 已经在字里（大写的 A 就是 A）。照 iPhone：Shift+回车是换行、Meta（⌘）+ . 是 Esc
     * （KeyEncoder.hardware），别的键照 KeyEncoder
     */
    fun hardware(keyCode: Int, char: Int, plain: Int, ctrl: Boolean, alt: Boolean, shift: Boolean, meta: Boolean, m: KeyMode): ByteArray? {
        var mods = TermKey.Mods.none
        if (ctrl) mods += TermKey.Mods.ctrl
        if (alt) mods += TermKey.Mods.alt
        if (keyCode in FUNCTIONAL) {
            if (meta) return null
            if (shift) mods += TermKey.Mods.shift
            return functional(keyCode, mods, m)
        }
        val perKey = ctrl || (alt && (m.kitty and 9) != 0)
        val base: TermKey.Base = when (keyCode) {
            KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> TermKey.Base.Enter
            KeyEvent.KEYCODE_DEL -> TermKey.Base.Backspace
            KeyEvent.KEYCODE_TAB -> TermKey.Base.Tab
            KeyEvent.KEYCODE_ESCAPE -> TermKey.Base.Escape
            KeyEvent.KEYCODE_DPAD_UP -> TermKey.Base.Up
            KeyEvent.KEYCODE_DPAD_DOWN -> TermKey.Base.Down
            KeyEvent.KEYCODE_DPAD_LEFT -> TermKey.Base.Left
            KeyEvent.KEYCODE_DPAD_RIGHT -> TermKey.Base.Right
            KeyEvent.KEYCODE_MOVE_HOME -> TermKey.Base.Home
            KeyEvent.KEYCODE_MOVE_END -> TermKey.Base.End
            else -> {
                val c = if (perKey && plain > 0) plain else char
                if (c <= 0 || c in SURROGATES) return null
                TermKey.Base.Char(c)
            }
        }
        if (shift && (base !is TermKey.Base.Char || perKey)) mods += TermKey.Mods.shift
        KeyEncoder.hardware(base, mods, meta, m)?.let { return KeyEncoder.bytes(it, m) }
        if (meta) return null
        return KeyEncoder.bytes(TermKey(base, mods), m)
    }

    /**
     * 实体键盘上的这一下是不是 Ctrl+C（只按着 Ctrl）：只看的终端不接键盘，这一下是关掉它（iPhone 放了一个看不见的按钮接
     * keyboardShortcut("c", modifiers: .control)，也是只按着 Ctrl 才算）
     */
    fun ctrlC(keyCode: Int, ctrl: Boolean, alt: Boolean, shift: Boolean, meta: Boolean): Boolean =
        keyCode == KeyEvent.KEYCODE_C && ctrl && !alt && !shift && !meta

    /** 不是字的码位（代理项）：kit 的 TermKey.Base.Char 不收 */
    private val SURROGATES = 0xD800..0xDFFF

    /** 写成 CSI 数字 ~ 的那几个键 */
    private val TILDE = mapOf(
        KeyEvent.KEYCODE_INSERT to 2,
        KeyEvent.KEYCODE_FORWARD_DEL to 3,
        KeyEvent.KEYCODE_PAGE_UP to 5,
        KeyEvent.KEYCODE_PAGE_DOWN to 6,
        KeyEvent.KEYCODE_F5 to 15,
        KeyEvent.KEYCODE_F6 to 17,
        KeyEvent.KEYCODE_F7 to 18,
        KeyEvent.KEYCODE_F8 to 19,
        KeyEvent.KEYCODE_F9 to 20,
        KeyEvent.KEYCODE_F10 to 21,
        KeyEvent.KEYCODE_F11 to 23,
        KeyEvent.KEYCODE_F12 to 24,
    )

    /** F1～F4：传统的写法是 SS3 加这个字母 */
    private val LETTER = mapOf(KeyEvent.KEYCODE_F1 to 'P', KeyEvent.KEYCODE_F2 to 'Q', KeyEvent.KEYCODE_F3 to 'R', KeyEvent.KEYCODE_F4 to 'S')

    private val FUNCTIONAL = TILDE.keys + LETTER.keys

    /**
     * F1～F12、Insert、Delete、PageUp、PageDown（照 SwiftTerm 的 KittyKeyboardEncoder）：带修饰键的在中间写上（Ctrl+F5 是 CSI 15;5~）。
     * F1～F4 不带修饰键时传统的写法是 SS3（ESC O P），会话要消除歧义时是 CSI P；kitty 键盘协议里 F3 是 CSI 13~（CSI R 是光标位置的回答）
     */
    private fun functional(keyCode: Int, mods: TermKey.Mods, m: KeyMode): ByteArray {
        val mod = if (mods.isEmpty) "" else ";" + (mods.raw + 1)
        val number = TILDE[keyCode] ?: if (keyCode == KeyEvent.KEYCODE_F3 && m.kitty != 0) 13 else null
        val s = when {
            number != null -> "[" + number + mod + "~"
            !mods.isEmpty -> "[1" + mod + LETTER.getValue(keyCode)
            (m.kitty and 9) != 0 -> "[" + LETTER.getValue(keyCode)
            else -> "O" + LETTER.getValue(keyCode)
        }
        return (ESC + s).toByteArray(Charsets.UTF_8)
    }
}

/**
 * 剪贴板里的、拖进来的是不是只有图片（照说明里的 MIME 类型）：有图片（image/…）、没有字（text/… 里除了 text/uri-list：图片的地址
 * 不算字）时贴图片，和 iPhone 的「剪贴板里只有图片、没有字」一样；有字的照旧贴字
 */
object ClipImage {
    fun only(types: List<String>): Boolean = has(types) && types.none { it.lowercase().let { t -> t.startsWith("text/") && t != "text/uri-list" } }

    /** 拖进来的里有图片（iPad 的 UIDropInteraction 也只看有没有图片：带着字的图片——浏览器里拖的——也当图片） */
    fun has(types: List<String>): Boolean = types.any { it.lowercase().startsWith("image/") }
}

/**
 * 实体键盘上的死键（´ ^ ¨ ` ~；有的布局里 ' " 也是）：按了先记着，和下一个字合成一个（´ 加 e 是 é）；合不成的先打出这个符号再打那个字，
 * 同一个按两下、后面跟着空格的是这个符号自己（和 Android 的输入框一样）。combine 是 KeyCharacterMap.getDeadChar（合不成是 0）
 */
class DeadKeys(private val combine: (Int, Int) -> Int) {
    /** 记着的死键（这个符号），没有是 0 */
    var pending = 0
        private set

    /** 按了一个死键：回要先打出来的字（之前记着的另一个死键；同一个按两下是这个符号自己，不再记着），没有是 0 */
    fun press(accent: Int): Int {
        val before = pending
        pending = if (before == accent) 0 else accent
        return before
    }

    /** 记着的死键和这个字合成的字：合不成、没记着是 0。plain：没和 Ctrl、Alt、Meta 一起按（一起按的不合成） */
    fun composed(char: Int, plain: Boolean): Int = if (pending != 0 && plain && char > 0) combine(pending, char) else 0

    /** 记着的死键这一下用掉了 */
    fun clear() {
        pending = 0
    }
}
