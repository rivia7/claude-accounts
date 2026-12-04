import Foundation

// 终端里的按键编成发给会话的字节：手机键盘上面那一排键、「快捷键」菜单、接着实体键盘时的 ⇧⏎（换行）、⌘.（Esc）。
// 照 SwiftTerm 的 KittyKeyboardEncoder 编（实体键盘的键走的就是它），同一个键两条路发出去的字节一样：会话里的程序没开 kitty 键盘
// 协议时是传统的写法；开了（CSI > 标志 u）照协议写。程序开没开、开了哪几项，SwiftTerm 的终端记着（宿主也记着，接入时重放给这台
// 手机）。只编按下（不报松开）、只编这里用得到的几种键。对照的例子在 ios/Tests/KitTests；为什么这样编见 docs/dev/ios.md「按键」。

/// 一个键加上按着的 Shift、Alt（Option）、Ctrl
public struct TermKey: Hashable, Sendable {
    public enum Base: Hashable, Sendable {
        case escape, enter, tab, backspace, up, down, left, right, home, end
        /// 字母（小写）、数字、符号：照这个字发（「?」就是 ?，不写成 Shift 加 /）
        case char(Unicode.Scalar)
    }

    /// 和 kitty 键盘协议的位一样（报给程序时加 1）
    public struct Mods: OptionSet, Hashable, Sendable {
        public let rawValue: Int
        public init(rawValue: Int) { self.rawValue = rawValue }
        public static let shift = Mods(rawValue: 1)
        public static let alt = Mods(rawValue: 2)
        public static let ctrl = Mods(rawValue: 4)
    }

    public let base: Base
    public let mods: Mods

    public init(_ base: Base, _ mods: Mods = []) {
        self.base = base
        self.mods = mods
    }

    public static let esc = TermKey(.escape)
    public static let tab = TermKey(.tab)
    public static let shiftTab = TermKey(.tab, .shift)
    /// 换行（不发出去）：Ctrl+J。三个工具默认都认（Claude Code 的 chat:newline、Codex 的 insert_newline、Antigravity 的
    /// prompt.insert_newline），传统的写法就是 LF；手机键盘上的回车是 CR，是发出去
    public static let newline = TermKey(.char("j"), .ctrl)

    public static func ctrl(_ c: Unicode.Scalar) -> TermKey { TermKey(.char(c), .ctrl) }
    public static func alt(_ c: Unicode.Scalar) -> TermKey { TermKey(.char(c), .alt) }

    /// 写出来给人看：Esc、Shift+Tab、Ctrl+O、Alt+P、Shift+↑、?（和三个工具自己提示里的写法一样，只是首字母大写）
    public var label: String {
        var parts: [String] = []
        if mods.contains(.ctrl) { parts.append("Ctrl") }
        if mods.contains(.alt) { parts.append("Alt") }
        if mods.contains(.shift) { parts.append("Shift") }
        switch base {
        case .escape: parts.append("Esc")
        case .enter: parts.append("Enter")
        case .tab: parts.append("Tab")
        case .backspace: parts.append("Backspace")
        case .up: parts.append("↑")
        case .down: parts.append("↓")
        case .left: parts.append("←")
        case .right: parts.append("→")
        case .home: parts.append("Home")
        case .end: parts.append("End")
        case .char(let c): parts.append(mods.isEmpty ? String(c) : String(c).uppercased())
        }
        return parts.joined(separator: "+")
    }
}

/// 会话里的程序要的键盘写法（SwiftTerm 的终端记着的）
public struct KeyMode: Hashable, Sendable {
    /// kitty 键盘协议的标志（0 是没开，传统的写法）：1 消除歧义、2 报按下松开、4 报另一种写法、8 所有键都用转义序列、16 带上字
    public var kitty: Int
    /// 程序开了 DECCKM：没按修饰键的方向键、Home、End 用 SS3（ESC O）
    public var appCursor: Bool

    public init(kitty: Int = 0, appCursor: Bool = false) {
        self.kitty = kitty
        self.appCursor = appCursor
    }

    public static let legacy = KeyMode()
}

public enum KeyEncoder {
    private static let esc: UInt8 = 0x1b

    public static func bytes(_ k: TermKey, _ m: KeyMode) -> Bytes {
        let allKeys = m.kitty & 8 != 0
        let disambiguate = m.kitty & 1 != 0 || allKeys
        let mod = k.mods.rawValue
        switch k.base {
        case .char(let c):
            if m.kitty == 0 || !disambiguate {
                return legacyChar(c, k.mods)
            }
            let plain = !k.mods.contains(.alt) && !k.mods.contains(.ctrl)
            if allKeys || !plain {
                // 所有键都用转义序列、还要带上字（16）时，没按 Alt、Ctrl 的带上这个字（控制字符不带）
                let text = allKeys && m.kitty & 16 != 0 && plain && c.value >= 0x20 && !(0x7f...0x9f).contains(c.value)
                return csiU(Int(c.value), mod, text: text ? Int(c.value) : nil)
            }
            return Bytes(String(c).utf8)
        case .escape:
            if m.kitty != 0 && disambiguate { return csiU(27, mod) }
            return legacySpecial(k)
        case .enter, .tab, .backspace:
            if m.kitty != 0 && (allKeys || (disambiguate && mod != 0)) {
                return csiU(k.base == .enter ? 13 : k.base == .tab ? 9 : 127, mod)
            }
            return legacySpecial(k)
        case .up, .down, .left, .right, .home, .end:
            let letter: UInt8 = switch k.base {
            case .up: 0x41
            case .down: 0x42
            case .right: 0x43
            case .left: 0x44
            case .home: 0x48
            default: 0x46
            }
            if mod != 0 { return [esc, 0x5b] + Bytes("1;\(mod + 1)".utf8) + [letter] }
            // 没按修饰键：传统的写法（以及开了 kitty 却没要消除歧义的）照 DECCKM 用 SS3；要消除歧义时总是 CSI
            if m.appCursor && !(m.kitty != 0 && disambiguate) { return [esc, 0x4f, letter] }
            return [esc, 0x5b, letter]
        }
    }

    /// Esc、回车、Tab、退格的传统写法：Shift+Tab 是 CSI Z，Alt 在前面加一个 ESC；Shift+回车还是 CR（实体键盘的 ⇧⏎ 由 App 另外换成换行）
    private static func legacySpecial(_ k: TermKey) -> Bytes {
        let body: Bytes = switch k.base {
        case .enter: [0x0d]
        case .tab: k.mods.contains(.shift) ? [esc, 0x5b, 0x5a] : [0x09]
        case .backspace: [k.mods.contains(.ctrl) ? 0x08 : 0x7f]
        default: [esc]
        }
        return k.mods.contains(.alt) ? [esc] + body : body
    }

    /// 字的传统写法：Ctrl 加字母是控制字符（照 SwiftTerm 的那张表），Alt 在前面加一个 ESC；Ctrl 加 Shift 传统的写法表示不了，用 CSI u
    private static func legacyChar(_ c: Unicode.Scalar, _ mods: TermKey.Mods) -> Bytes {
        if mods.contains(.ctrl) && mods.contains(.shift) {
            return csiU(Int(c.value), mods.rawValue)
        }
        var out: Bytes = mods.contains(.alt) ? [esc] : []
        if mods.contains(.ctrl), let code = control(c) {
            out.append(code)
        } else {
            out += Bytes(String(c).utf8)
        }
        return out
    }

    /// SwiftTerm 的 legacyControlMapping：先换成小写再查
    private static func control(_ c: Unicode.Scalar) -> UInt8? {
        let low = String(c).lowercased().unicodeScalars.first ?? c
        if (0x61...0x7a).contains(low.value) { return UInt8(low.value - 0x60) }
        switch low {
        case " ", "@", "2": return 0
        case "[", "3": return 27
        case "\\", "4": return 28
        case "]", "5": return 29
        case "^", "6", "~": return 30
        case "_", "/", "7": return 31
        case "8", "?": return 127
        case "0": return 48
        case "1": return 49
        case "9": return 57
        default: return nil
        }
    }

    /// 接着实体键盘时 App 自己换掉的两个键（别的键照 SwiftTerm 的），nil 是不换：
    /// - ⇧⏎ 是换行：传统的写法里 Shift+回车还是 CR，三个工具都当成发出去；开了 kitty 键盘协议的照协议报 Shift+回车，三个工具都认作换行
    /// - ⌘. 是 Esc：iPad 的妙控键盘没有 Esc 键（⌘. 在苹果的系统里一向是「取消」）
    public static func hardware(_ base: TermKey.Base, _ mods: TermKey.Mods, command: Bool, _ m: KeyMode) -> TermKey? {
        if base == .enter, mods == .shift, !command, m.kitty == 0 { return .newline }
        if base == .char("."), mods.isEmpty, command { return .esc }
        return nil
    }

    /// 这几个字节是不是一下 Ctrl+C（SwiftTerm、那一排粘的 Ctrl 编出来的样子）：传统的 0x03，kitty 键盘协议的 `CSI 99 ; 5 u`（开了报按下松开的
    /// 按下 `:1`、大写锁定和数字锁定加的 64、128 都算；松开的 `:3` 不算），modifyOtherKeys 的 `CSI 27 ; 5 ; 99 ~`。按键送不到会话里的程序时
    /// （只看的、断着、结束了）App 照它关掉终端，和 `cca remote attach` 认的一样（cli 的 `keys.rs`）
    public static func isCtrlC(_ b: Bytes) -> Bool {
        if b == [0x03] { return true }
        guard b.count > 3, b[0] == esc, b[1] == 0x5b, let s = String(bytes: b[2...], encoding: .ascii) else { return false }
        let ctrlOnly = { (mod: Substring) -> Bool in
            guard let m = Int(mod), m >= 1 else { return false }
            return (m - 1) & ~(64 | 128) == 4
        }
        let body = s.dropLast()
        let fields = body.split(separator: ";", omittingEmptySubsequences: false)
        switch s.last {
        case "u":
            guard fields.count >= 2, fields[0].split(separator: ":").first == "99" else { return false }
            let mod = fields[1].split(separator: ":", omittingEmptySubsequences: false)
            return ctrlOnly(mod[0]) && (mod.count < 2 || mod[1] != "3")
        case "~":
            return fields.count == 3 && fields[0] == "27" && ctrlOnly(fields[1]) && fields[2] == "99"
        default:
            return false
        }
    }

    private static func csiU(_ code: Int, _ mod: Int, text: Int? = nil) -> Bytes {
        var body = "\(code)"
        if mod != 0 { body += ";\(mod + 1)" }
        if let text { body += (mod != 0 ? ";" : ";;") + "\(text)" }
        return [esc, 0x5b] + Bytes((body + "u").utf8)
    }
}

/// 「快捷键」菜单里的一项：做什么、按哪个键
public struct Shortcut: Hashable, Sendable {
    public let title: String
    public let key: TermKey

    public init(_ title: String, _ key: TermKey) {
        self.title = title
        self.key = key
    }
}

/// 菜单里的一组（第一组不写标题）
public struct ShortcutGroup: Hashable, Sendable {
    public let title: String?
    public let items: [Shortcut]

    public init(_ title: String?, _ items: [Shortcut]) {
        self.title = title
        self.items = items
    }
}

/// 三个工具常用的快捷键（默认的键位；用户自己改过键位的照不了）。取自：Claude Code 2.1.332（程序里的默认键位表）、
/// Codex 0.172.0（codex-rs/tui 的 keymap.rs）、Antigravity（antigravity.google/docs/cli/reference 的「Default keybindings」）。
/// 三个都认的放在最前面（切换模式、中断、换行）；按两下 Esc 的（回退、清空）不放：两个 ESC 连在一起到了程序那头可能被当成 Alt 加 Esc，
/// 在按键栏上点两下 Esc
public enum Shortcuts {
    private static let common = [
        Shortcut("切换模式", .shiftTab),
        Shortcut("中断", .esc),
        Shortcut("换行", .newline),
    ]

    public static func groups(for tool: String) -> [ShortcutGroup] {
        switch tool {
        case "claude":
            return [
                ShortcutGroup(nil, common + [
                    Shortcut("展开详情", .ctrl("o")),
                    Shortcut("任务列表", .ctrl("t")),
                    Shortcut("搜索历史", .ctrl("r")),
                    Shortcut("转到后台运行", .ctrl("b")),
                ]),
                ShortcutGroup("模型", [
                    Shortcut("选模型", .alt("p")),
                    Shortcut("思考开关", .alt("t")),
                    Shortcut("提高思考力度", TermKey(.up, .shift)),
                    Shortcut("降低思考力度", TermKey(.down, .shift)),
                ]),
                ShortcutGroup("输入", [
                    Shortcut("暂存输入", .ctrl("s")),
                    Shortcut("清空输入", .ctrl("l")),
                    Shortcut("快捷键说明", TermKey(.char("?"))),
                ]),
            ]
        case "codex":
            return [
                ShortcutGroup(nil, common + [
                    Shortcut("完整记录", .ctrl("t")),
                    Shortcut("搜索历史", .ctrl("r")),
                    Shortcut("排队发送（进行中时）", .tab),
                    Shortcut("编辑排队的消息", TermKey(.left, .shift)),
                ]),
                ShortcutGroup("推理强度", [
                    Shortcut("提高推理强度", TermKey(.up, .shift)),
                    Shortcut("降低推理强度", TermKey(.down, .shift)),
                ]),
                ShortcutGroup("其他", [
                    Shortcut("清屏", .ctrl("l")),
                    Shortcut("快捷键说明", TermKey(.char("?"))),
                ]),
            ]
        case "agy":
            return [
                ShortcutGroup(nil, common + [
                    Shortcut("展开工具详情", .ctrl("o")),
                    Shortcut("审阅产物", .ctrl("r")),
                ]),
                ShortcutGroup("子代理", [
                    Shortcut("批准子代理的操作", .ctrl("k")),
                    Shortcut("跳到等确认的子代理", .alt("j")),
                ]),
                ShortcutGroup("其他", [
                    Shortcut("上翻半页", TermKey(.up, .shift)),
                    Shortcut("下翻半页", TermKey(.down, .shift)),
                    Shortcut("清屏", .ctrl("l")),
                    Shortcut("帮助", TermKey(.char("?"))),
                ]),
            ]
        default:
            return [ShortcutGroup(nil, common)]
        }
    }
}
