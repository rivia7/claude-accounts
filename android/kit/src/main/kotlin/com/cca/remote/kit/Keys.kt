// 终端里的按键编成发给会话的字节（Keys.swift）：手机键盘上面那一排键、「快捷键」菜单、接着实体键盘时的 ⇧⏎（换行）、⌘.（Esc）。
// 照 SwiftTerm 的 KittyKeyboardEncoder 编（iPhone 上实体键盘的键走的就是它），同一个键两条路发出去的字节一样：会话里的程序没开 kitty 键盘
// 协议时是传统的写法；开了（CSI > 标志 u）照协议写。程序开没开、开了哪几项，终端记着（宿主也记着，接入时重放给这台手机）。
// 只编按下（不报松开）、只编这里用得到的几种键。对照的例子在 ios/Tests/KitTests（:kit 的单元测试照搬）；为什么这样编见 docs/dev/ios.md「按键」。
package com.cca.remote.kit

/** 一个键加上按着的 Shift、Alt（Option）、Ctrl */
data class TermKey(val base: Base, val mods: Mods = Mods.none) {
    sealed class Base {
        data object Escape : Base()

        data object Enter : Base()

        data object Tab : Base()

        data object Backspace : Base()

        data object Up : Base()

        data object Down : Base()

        data object Left : Base()

        data object Right : Base()

        data object Home : Base()

        data object End : Base()

        /**
         * 字母（小写）、数字、符号：照这个字发（「?」就是 ?，不写成 Shift 加 /）。scalar 是这个字的 Unicode 码位
         * （Swift 的 Unicode.Scalar：0～0x10FFFF，不能是代理项）
         */
        data class Char(val scalar: Int) : Base() {
            init {
                require(scalar in 0..0x10FFFF && scalar !in 0xD800..0xDFFF) { "不是 Unicode 的字：$scalar" }
            }
        }
    }

    /** 和 kitty 键盘协议的位一样（报给程序时加 1）。Swift 的 OptionSet：[] 是 none，[.ctrl, .shift] 是 ctrl + shift */
    data class Mods(val raw: Int) {
        /** 两组合起来（Swift 的 union） */
        operator fun plus(other: Mods): Mods = Mods(raw or other.raw)

        infix fun or(other: Mods): Mods = Mods(raw or other.raw)

        /** other 里的都按着（Swift 的 contains）：Mods.ctrl in mods */
        operator fun contains(other: Mods): Boolean = (raw and other.raw) == other.raw

        /** 什么修饰键都没按 */
        val isEmpty: Boolean get() = raw == 0

        companion object {
            /** 没按修饰键（Swift 的 []） */
            val none = Mods(0)
            val shift = Mods(1)
            val alt = Mods(2)
            val ctrl = Mods(4)
        }
    }

    /** 写出来给人看：Esc、Shift+Tab、Ctrl+O、Alt+P、Shift+↑、?（和三个工具自己提示里的写法一样，只是首字母大写） */
    val label: String
        get() {
            val parts = ArrayList<String>()
            if (Mods.ctrl in mods) parts.add("Ctrl")
            if (Mods.alt in mods) parts.add("Alt")
            if (Mods.shift in mods) parts.add("Shift")
            parts.add(
                when (base) {
                    Base.Escape -> "Esc"
                    Base.Enter -> "Enter"
                    Base.Tab -> "Tab"
                    Base.Backspace -> "Backspace"
                    Base.Up -> "↑"
                    Base.Down -> "↓"
                    Base.Left -> "←"
                    Base.Right -> "→"
                    Base.Home -> "Home"
                    Base.End -> "End"
                    is Base.Char -> if (mods.isEmpty) scalarText(base.scalar) else scalarText(base.scalar).uppercase()
                },
            )
            return parts.joinToString("+")
        }

    companion object {
        val esc = TermKey(Base.Escape)
        val tab = TermKey(Base.Tab)
        val shiftTab = TermKey(Base.Tab, Mods.shift)

        /**
         * 换行（不发出去）：Ctrl+J。三个工具默认都认（Claude Code 的 chat:newline、Codex 的 insert_newline、Antigravity 的
         * prompt.insert_newline），传统的写法就是 LF；手机键盘上的回车是 CR，是发出去
         */
        val newline = TermKey(Base.Char('j'.code), Mods.ctrl)

        /** Ctrl 加这个字（c 是码位：TermKey.ctrl('o'.code)） */
        fun ctrl(c: Int): TermKey = TermKey(Base.Char(c), Mods.ctrl)

        /** Alt 加这个字（c 是码位） */
        fun alt(c: Int): TermKey = TermKey(Base.Char(c), Mods.alt)
    }
}

/** 一个码位写成的字符串（Swift 的 String(Unicode.Scalar)） */
private fun scalarText(cp: Int): String = String(Character.toChars(cp))

/** 会话里的程序要的键盘写法（终端记着的；iPhone 上是 SwiftTerm 的终端） */
data class KeyMode(
    /** kitty 键盘协议的标志（0 是没开，传统的写法）：1 消除歧义、2 报按下松开、4 报另一种写法、8 所有键都用转义序列、16 带上字 */
    val kitty: Int = 0,
    /** 程序开了 DECCKM：没按修饰键的方向键、Home、End 用 SS3（ESC O） */
    val appCursor: Boolean = false,
) {
    companion object {
        val legacy = KeyMode()
    }
}

object KeyEncoder {
    private const val esc: Byte = 0x1b

    fun bytes(k: TermKey, m: KeyMode): ByteArray {
        val allKeys = (m.kitty and 8) != 0
        val disambiguate = (m.kitty and 1) != 0 || allKeys
        val mod = k.mods.raw
        val base = k.base
        return when (base) {
            is TermKey.Base.Char -> {
                val c = base.scalar
                if (m.kitty == 0 || !disambiguate) return legacyChar(c, k.mods)
                val plain = TermKey.Mods.alt !in k.mods && TermKey.Mods.ctrl !in k.mods
                if (allKeys || !plain) {
                    // 所有键都用转义序列、还要带上字（16）时，没按 Alt、Ctrl 的带上这个字（控制字符不带）
                    val text = allKeys && (m.kitty and 16) != 0 && plain && c >= 0x20 && c !in 0x7f..0x9f
                    return csiU(c, mod, if (text) c else null)
                }
                utf8(scalarText(c))
            }
            TermKey.Base.Escape -> if (m.kitty != 0 && disambiguate) csiU(27, mod) else legacySpecial(k)
            TermKey.Base.Enter, TermKey.Base.Tab, TermKey.Base.Backspace -> {
                if (m.kitty != 0 && (allKeys || (disambiguate && mod != 0))) {
                    val code = when (base) {
                        TermKey.Base.Enter -> 13
                        TermKey.Base.Tab -> 9
                        else -> 127
                    }
                    return csiU(code, mod)
                }
                legacySpecial(k)
            }
            TermKey.Base.Up, TermKey.Base.Down, TermKey.Base.Left, TermKey.Base.Right, TermKey.Base.Home, TermKey.Base.End -> {
                val letter: Byte = when (base) {
                    TermKey.Base.Up -> 0x41.toByte()
                    TermKey.Base.Down -> 0x42.toByte()
                    TermKey.Base.Right -> 0x43.toByte()
                    TermKey.Base.Left -> 0x44.toByte()
                    TermKey.Base.Home -> 0x48.toByte()
                    else -> 0x46.toByte()
                }
                if (mod != 0) return byteArrayOf(esc, 0x5b) + utf8("1;${mod + 1}") + byteArrayOf(letter)
                // 没按修饰键：传统的写法（以及开了 kitty 却没要消除歧义的）照 DECCKM 用 SS3；要消除歧义时总是 CSI
                if (m.appCursor && !(m.kitty != 0 && disambiguate)) return byteArrayOf(esc, 0x4f, letter)
                byteArrayOf(esc, 0x5b, letter)
            }
        }
    }

    /** Esc、回车、Tab、退格的传统写法：Shift+Tab 是 CSI Z，Alt 在前面加一个 ESC；Shift+回车还是 CR（实体键盘的 ⇧⏎ 由 App 另外换成换行） */
    private fun legacySpecial(k: TermKey): ByteArray {
        val body: ByteArray = when (k.base) {
            TermKey.Base.Enter -> byteArrayOf(0x0d)
            TermKey.Base.Tab -> if (TermKey.Mods.shift in k.mods) byteArrayOf(esc, 0x5b, 0x5a) else byteArrayOf(0x09)
            TermKey.Base.Backspace -> byteArrayOf((if (TermKey.Mods.ctrl in k.mods) 0x08 else 0x7f).toByte())
            else -> byteArrayOf(esc)
        }
        return if (TermKey.Mods.alt in k.mods) byteArrayOf(esc) + body else body
    }

    /** 字的传统写法：Ctrl 加字母是控制字符（照 SwiftTerm 的那张表），Alt 在前面加一个 ESC；Ctrl 加 Shift 传统的写法表示不了，用 CSI u */
    private fun legacyChar(c: Int, mods: TermKey.Mods): ByteArray {
        if (TermKey.Mods.ctrl in mods && TermKey.Mods.shift in mods) {
            return csiU(c, mods.raw)
        }
        val out = if (TermKey.Mods.alt in mods) byteArrayOf(esc) else ByteArray(0)
        val code = if (TermKey.Mods.ctrl in mods) control(c) else null
        return out + (if (code != null) byteArrayOf(code.toByte()) else utf8(scalarText(c)))
    }

    /** SwiftTerm 的 legacyControlMapping：先换成小写再查 */
    private fun control(c: Int): Int? {
        val lower = scalarText(c).lowercase()
        val low = if (lower.isEmpty()) c else lower.codePointAt(0)
        if (low in 0x61..0x7a) return low - 0x60
        return when (low) {
            ' '.code, '@'.code, '2'.code -> 0
            '['.code, '3'.code -> 27
            '\\'.code, '4'.code -> 28
            ']'.code, '5'.code -> 29
            '^'.code, '6'.code, '~'.code -> 30
            '_'.code, '/'.code, '7'.code -> 31
            '8'.code, '?'.code -> 127
            '0'.code -> 48
            '1'.code -> 49
            '9'.code -> 57
            else -> null
        }
    }

    /**
     * 接着实体键盘时 App 自己换掉的两个键（别的键照 SwiftTerm 的），null 是不换：
     * - ⇧⏎ 是换行：传统的写法里 Shift+回车还是 CR，三个工具都当成发出去；开了 kitty 键盘协议的照协议报 Shift+回车，三个工具都认作换行
     * - ⌘. 是 Esc：iPad 的妙控键盘没有 Esc 键（⌘. 在苹果的系统里一向是「取消」）
     */
    fun hardware(base: TermKey.Base, mods: TermKey.Mods, command: Boolean, m: KeyMode): TermKey? {
        if (base == TermKey.Base.Enter && mods == TermKey.Mods.shift && !command && m.kitty == 0) return TermKey.newline
        if (base == TermKey.Base.Char('.'.code) && mods.isEmpty && command) return TermKey.esc
        return null
    }

    /**
     * 这几个字节是不是一下 Ctrl+C（终端、那一排粘的 Ctrl 编出来的样子）：传统的 0x03，kitty 键盘协议的 `CSI 99 ; 5 u`（开了报按下松开的
     * 按下 `:1`、大写锁定和数字锁定加的 64、128 都算；松开的 `:3` 不算），modifyOtherKeys 的 `CSI 27 ; 5 ; 99 ~`。按键送不到会话里的程序时
     * （只看的、断着、结束了）App 照它关掉终端，和 `cca remote attach` 认的一样（cli 的 keys.rs）
     */
    fun isCtrlC(b: ByteArray): Boolean {
        if (b.size == 1 && b[0] == 0x03.toByte()) return true
        // 后面只认 ASCII（Swift 的 String(bytes:encoding: .ascii) 遇到 0x80 以上的就不认）
        if (b.size <= 3 || b[0] != esc || b[1] != 0x5b.toByte() || (2 until b.size).any { b[it] < 0 }) return false
        val s = String(b, 2, b.size - 2, Charsets.US_ASCII)
        fun ctrlOnly(mod: String): Boolean {
            val m = mod.toLongOrNull() ?: return false
            return m >= 1 && ((m - 1) and (64L or 128L).inv()) == 4L
        }
        val fields = s.dropLast(1).split(";")
        return when (s.last()) {
            'u' -> {
                // 码位那一项里的 `:` 后面是别的写法（Swift 的 split 不要空的段）
                if (fields.size < 2 || fields[0].split(":").firstOrNull { it.isNotEmpty() } != "99") return false
                val mod = fields[1].split(":")
                ctrlOnly(mod[0]) && (mod.size < 2 || mod[1] != "3")
            }
            '~' -> fields.size == 3 && fields[0] == "27" && ctrlOnly(fields[1]) && fields[2] == "99"
            else -> false
        }
    }

    private fun csiU(code: Int, mod: Int, text: Int? = null): ByteArray {
        var body = "$code"
        if (mod != 0) body += ";${mod + 1}"
        if (text != null) body += (if (mod != 0) ";" else ";;") + "$text"
        return byteArrayOf(esc, 0x5b) + utf8(body + "u")
    }
}

/** 「快捷键」菜单里的一项：做什么、按哪个键 */
data class Shortcut(val title: String, val key: TermKey)

/** 菜单里的一组（第一组不写标题） */
data class ShortcutGroup(val title: String?, val items: List<Shortcut>)

/**
 * 三个工具常用的快捷键（默认的键位；用户自己改过键位的照不了）。取自：Claude Code 2.1.332（程序里的默认键位表）、
 * Codex 0.172.0（codex-rs/tui 的 keymap.rs）、Antigravity（antigravity.google/docs/cli/reference 的「Default keybindings」）。
 * 三个都认的放在最前面（切换模式、中断、换行）；按两下 Esc 的（回退、清空）不放：两个 ESC 连在一起到了程序那头可能被当成 Alt 加 Esc，
 * 在按键栏上点两下 Esc
 */
object Shortcuts {
    private val common = listOf(
        Shortcut("切换模式", TermKey.shiftTab),
        Shortcut("中断", TermKey.esc),
        Shortcut("换行", TermKey.newline),
    )

    /** 一个工具（claude、codex、agy）的几组；认不出的工具只有三个都认的那一组（Swift 的 groups(for:)） */
    fun groups(tool: String): List<ShortcutGroup> =
        when (tool) {
            "claude" -> listOf(
                ShortcutGroup(
                    null,
                    common + listOf(
                        Shortcut("展开详情", TermKey.ctrl('o'.code)),
                        Shortcut("任务列表", TermKey.ctrl('t'.code)),
                        Shortcut("搜索历史", TermKey.ctrl('r'.code)),
                        Shortcut("转到后台运行", TermKey.ctrl('b'.code)),
                    ),
                ),
                ShortcutGroup(
                    "模型",
                    listOf(
                        Shortcut("选模型", TermKey.alt('p'.code)),
                        Shortcut("思考开关", TermKey.alt('t'.code)),
                        Shortcut("提高思考力度", TermKey(TermKey.Base.Up, TermKey.Mods.shift)),
                        Shortcut("降低思考力度", TermKey(TermKey.Base.Down, TermKey.Mods.shift)),
                    ),
                ),
                ShortcutGroup(
                    "输入",
                    listOf(
                        Shortcut("暂存输入", TermKey.ctrl('s'.code)),
                        Shortcut("清空输入", TermKey.ctrl('l'.code)),
                        Shortcut("快捷键说明", TermKey(TermKey.Base.Char('?'.code))),
                    ),
                ),
            )
            "codex" -> listOf(
                ShortcutGroup(
                    null,
                    common + listOf(
                        Shortcut("完整记录", TermKey.ctrl('t'.code)),
                        Shortcut("搜索历史", TermKey.ctrl('r'.code)),
                        Shortcut("排队发送（进行中时）", TermKey.tab),
                        Shortcut("编辑排队的消息", TermKey(TermKey.Base.Left, TermKey.Mods.shift)),
                    ),
                ),
                ShortcutGroup(
                    "推理强度",
                    listOf(
                        Shortcut("提高推理强度", TermKey(TermKey.Base.Up, TermKey.Mods.shift)),
                        Shortcut("降低推理强度", TermKey(TermKey.Base.Down, TermKey.Mods.shift)),
                    ),
                ),
                ShortcutGroup(
                    "其他",
                    listOf(
                        Shortcut("清屏", TermKey.ctrl('l'.code)),
                        Shortcut("快捷键说明", TermKey(TermKey.Base.Char('?'.code))),
                    ),
                ),
            )
            "agy" -> listOf(
                ShortcutGroup(
                    null,
                    common + listOf(
                        Shortcut("展开工具详情", TermKey.ctrl('o'.code)),
                        Shortcut("审阅产物", TermKey.ctrl('r'.code)),
                    ),
                ),
                ShortcutGroup(
                    "子代理",
                    listOf(
                        Shortcut("批准子代理的操作", TermKey.ctrl('k'.code)),
                        Shortcut("跳到等确认的子代理", TermKey.alt('j'.code)),
                    ),
                ),
                ShortcutGroup(
                    "其他",
                    listOf(
                        Shortcut("上翻半页", TermKey(TermKey.Base.Up, TermKey.Mods.shift)),
                        Shortcut("下翻半页", TermKey(TermKey.Base.Down, TermKey.Mods.shift)),
                        Shortcut("清屏", TermKey.ctrl('l'.code)),
                        Shortcut("帮助", TermKey(TermKey.Base.Char('?'.code))),
                    ),
                ),
            )
            else -> listOf(ShortcutGroup(null, common))
        }
}
