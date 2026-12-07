import CcaRemoteKit
import UIKit

/// 终端的软键盘上面那一排键（换掉 SwiftTerm 自带的那一排）：手机键盘上没有、三个工具常用的键。左边钉着 Esc、Ctrl，右边钉着
/// 「快捷键」（这个会话的工具常用的快捷键：CcaRemoteKit 的 Shortcuts）和方向键；中间这一截左右划得动：⇧Tab（三个工具都是切换模式）、
/// 换行（Ctrl+J：换行不发出去，键盘上的回车是发出去）、Tab、要切到符号键盘才有的几个字。
///
/// Esc、Tab、⇧Tab、粘的 Ctrl、按住连发的方向键和网页端的按键条一样；那边的 ⏎、^C、^D 这里不放（键盘上有回车；Ctrl 加 c、d
/// 按得出来，不放成一下就按到的键）。Ctrl 是粘的：点一下亮起来，下一个在键盘上打的字带上 Ctrl，用掉就灭（SwiftTerm 的
/// controlModifier）；这一排别的键不带它。中间那一截手指在键上划是滚动，抬起来才算按（按下就算的话，划一下就敲出一个键）；
/// 方向键按下就算、按住连发（和键盘的删除键一样）。
///
/// 「一直显示按键条」开着时（默认，终端菜单里关得掉：AppModel.keysPinned）这一排不贴在键盘上，放在终端下面（alone：页面里的一条，
/// PinnedKeys）：软键盘弹着时跟着键盘的上沿，收起来以后留在最下面，不弹键盘也按得到方向键、Esc、Tab（Antigravity 的 /btw、
/// 要选一项的那几问都是照方向键翻）。这时没有键盘上的回车，中间那一截最前面多一个 ⏎（enter：键盘弹着时收起来）。
///
/// 这个文件不认识 SwiftTerm：按了什么交给 onPress，TerminalSurface 照会话里的程序现在要的写法（kitty 键盘协议开没开）编成字节发出去
@MainActor
final class KeyBar: UIInputView, UIInputViewAudioFeedback {
    /// 按了一个键
    var onPress: ((TermKey) -> Void)?
    /// 点了 Ctrl（亮、灭）
    var onCtrl: ((Bool) -> Void)?
    /// Ctrl 亮着；SwiftTerm 用掉以后（ctrlUsed）灭
    var ctrl = false {
        didSet { ctrlKey?.isSelected = ctrl }
    }

    /// 放在页面里的那一条有回车（⏎）：软键盘没弹着、也没接着实体键盘时才露出来
    var enter = false {
        didSet { enterKey?.isHidden = !enter }
    }

    /// 这一排多高（iPad 上高一点）
    static var height: CGFloat { UIDevice.current.userInterfaceIdiom != .pad ? 44 : 54 }
    /// 放在页面里的那一条的底色（贴在键盘上的那一条是键盘的底：UIInputView 自己画）；Android 的按键条是同一个颜色
    static let backdrop = UIColor(red: 0x26 / 255.0, green: 0x26 / 255.0, blue: 0x2a / 255.0, alpha: 1)

    private let tool: String
    /// 放在页面里的那一条（不是键盘的一部分）
    private let alone: Bool
    private let phone = UIDevice.current.userInterfaceIdiom != .pad
    private var ctrlKey: UIButton?
    private var enterKey: UIButton?
    private var repeating: Timer?
    /// 放在页面里的那一条按了键轻震一下（系统的按键声只给键盘里的视图）
    private lazy var tick = UIImpactFeedbackGenerator(style: .light)
    #if DEBUG
    private var keys: [String: UIButton] = [:]
    #endif

    private var barHeight: CGFloat { KeyBar.height }
    private var keyHeight: CGFloat { phone ? 34 : 40 }

    init(tool: String, alone: Bool = false) {
        self.tool = tool
        self.alone = alone
        super.init(frame: CGRect(x: 0, y: 0, width: 320, height: KeyBar.height), inputViewStyle: alone ? .default : .keyboard)
        allowsSelfSizing = true
        if alone { backgroundColor = KeyBar.backdrop }
        build()
    }

    required init?(coder: NSCoder) {
        fatalError("不从 storyboard 建")
    }

    override var intrinsicContentSize: CGSize {
        CGSize(width: UIView.noIntrinsicMetric, height: barHeight)
    }

    var enableInputClicksWhenVisible: Bool { true }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil { stopRepeat() }
    }

    /// SwiftTerm 用掉了 Ctrl（TerminalSurface 让通知中心在它说「controlModifier 回到 false」时调这个）
    @objc func ctrlUsed() {
        ctrl = false
    }

    private func build() {
        let ctrlKey = key("Ctrl", quiet: true) { [weak self] in
            guard let self else { return }
            click()
            ctrl.toggle()
            onCtrl?(ctrl)
        }
        ctrlKey.accessibilityHint = "下一个在键盘上打的字带上 Ctrl"
        self.ctrlKey = ctrlKey
        let left = row([key("Esc", quiet: true) { [weak self] in self?.press(.esc) }, ctrlKey])

        let menuKey = key(nil, symbol: "command", spoken: "快捷键", quiet: true) {}
        menuKey.menu = shortcutMenu()
        menuKey.showsMenuAsPrimaryAction = true
        menuKey.preferredMenuElementOrder = .fixed
        menuKey.accessibilityHint = "这个会话的工具常用的快捷键"
        let arrows: [(String, String, TermKey.Base)] = [
            ("arrow.left", "左", .left), ("arrow.down", "下", .down), ("arrow.up", "上", .up), ("arrow.right", "右", .right),
        ]
        let right = row([menuKey] + arrows.map { arrow($0.0, spoken: $0.1, $0.2) })

        var words: [(String, String?, TermKey)] = [("⇧Tab", "Shift Tab", .shiftTab), ("换行", nil, .newline), ("Tab", nil, .tab)]
        for c in "/@!?~|-".unicodeScalars {
            words.append((String(c), nil, TermKey(.char(c))))
        }
        var mids = words.map { w in
            key(w.0, spoken: w.1, quiet: w.1 != nil || w.2.base == .tab || w.2 == .newline) { [weak self] in self?.press(w.2) }
        }
        if alone {
            // 回车（发出去；「换行」是 Ctrl+J，不发出去）：键盘弹着时收起来（enter），键盘上有
            let k = key(nil, symbol: "return", spoken: "回车", quiet: true) { [weak self] in self?.press(TermKey(.enter)) }
            k.isHidden = !enter
            enterKey = k
            mids.insert(k, at: 0)
        }
        let middle = row(mids)
        let scroll = KeyScroll()
        scroll.showsHorizontalScrollIndicator = false
        scroll.delaysContentTouches = false
        scroll.alwaysBounceHorizontal = false
        scroll.addSubview(middle)

        for v in [left, right, scroll] as [UIView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        middle.translatesAutoresizingMaskIntoConstraints = false
        let edge: CGFloat = phone ? 4 : 8, gap: CGFloat = phone ? 6 : 10
        let g = safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            left.leadingAnchor.constraint(equalTo: g.leadingAnchor, constant: edge),
            left.centerYAnchor.constraint(equalTo: topAnchor, constant: barHeight / 2),
            right.trailingAnchor.constraint(equalTo: g.trailingAnchor, constant: -edge),
            right.centerYAnchor.constraint(equalTo: left.centerYAnchor),
            scroll.leadingAnchor.constraint(equalTo: left.trailingAnchor, constant: gap),
            scroll.trailingAnchor.constraint(equalTo: right.leadingAnchor, constant: -gap),
            scroll.topAnchor.constraint(equalTo: topAnchor),
            scroll.heightAnchor.constraint(equalToConstant: barHeight),
            middle.leadingAnchor.constraint(equalTo: scroll.contentLayoutGuide.leadingAnchor),
            middle.trailingAnchor.constraint(equalTo: scroll.contentLayoutGuide.trailingAnchor),
            middle.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor),
            middle.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor),
            middle.heightAnchor.constraint(equalTo: scroll.frameLayoutGuide.heightAnchor),
        ])
    }

    /// 「快捷键」菜单：这个会话的工具常用的（Shortcuts），一项一行，下面一行小字是键（和工具自己的提示里的写法一样）
    private func shortcutMenu() -> UIMenu {
        let groups = Shortcuts.groups(for: tool).map { g in
            UIMenu(title: g.title ?? "", options: .displayInline, children: g.items.map { s in
                UIAction(title: s.title, subtitle: s.key.label) { [weak self] _ in self?.press(s.key) }
            })
        }
        return UIMenu(title: Texts.cliProduct(tool).map { "\($0) 的快捷键" } ?? "快捷键", children: groups)
    }

    private func press(_ k: TermKey) {
        click()
        onPress?(k)
    }

    /// 按了一个键：贴在键盘上的那一条是系统的按键声（照系统的设置），放在页面里的那一条轻震一下；连发的那几下不算
    private func click() {
        if alone { tick.impactOccurred() } else { UIDevice.current.playInputClick() }
    }

    /// 方向键：按下就算，按住 0.45 秒以后连发
    private func arrow(_ symbol: String, spoken: String, _ base: TermKey.Base) -> UIButton {
        let k = TermKey(base)
        let b = key(nil, symbol: symbol, spoken: spoken, quiet: true, on: .touchDown) { [weak self] in
            guard let self else { return }
            press(k)
            stopRepeat()
            let t = Timer(timeInterval: 0.075, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.onPress?(k) }
            }
            t.fireDate = Date(timeIntervalSinceNow: 0.45)
            RunLoop.main.add(t, forMode: .common)
            repeating = t
        }
        b.addAction(UIAction { [weak self] _ in self?.stopRepeat() }, for: [.touchUpInside, .touchUpOutside, .touchCancel, .touchDragExit])
        return b
    }

    private func stopRepeat() {
        repeating?.invalidate()
        repeating = nil
    }

    private func row(_ views: [UIView]) -> UIStackView {
        let s = UIStackView(arrangedSubviews: views)
        s.axis = .horizontal
        s.alignment = .center
        s.spacing = phone ? 4 : 8
        return s
    }

    /// 一个键：功能键（quiet）深一点、字浅一点（和系统键盘一样）；Ctrl 亮着是白底黑字。spoken 是读屏念的（没给就念上面的字）
    private func key(_ title: String?, symbol: String? = nil, spoken: String? = nil, quiet: Bool = false,
                     on event: UIControl.Event = .touchUpInside, _ action: @escaping () -> Void) -> UIButton {
        var c = UIButton.Configuration.plain()
        // 手机上窄一点：右边钉着的五个图标键不挤掉中间那一截（⇧Tab、换行在 375 点宽的屏幕上也整个露出来）
        let pad: CGFloat = phone ? (title == nil ? 4 : 6) : 12
        c.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: pad, bottom: 0, trailing: pad)
        c.background.cornerRadius = 6
        if let title {
            var a = AttributedString(title)
            a.font = UIFont.systemFont(ofSize: phone ? 15 : 17)
            c.attributedTitle = a
        }
        if let symbol {
            c.image = UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: phone ? 14 : 16, weight: .medium))
        }
        let b = UIButton(configuration: c)
        b.configurationUpdateHandler = { b in
            guard var c = b.configuration else { return }
            let lit = b.isSelected
            c.baseForegroundColor = lit ? .black : .white
            c.background.backgroundColor = lit ? .white : UIColor(white: 1, alpha: b.isHighlighted ? 0.45 : (quiet ? 0.14 : 0.26))
            b.configuration = c
        }
        b.addAction(UIAction { _ in action() }, for: event)
        if let spoken { b.accessibilityLabel = spoken }
        b.accessibilityTraits.insert(.keyboardKey)
        b.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            b.heightAnchor.constraint(equalToConstant: keyHeight),
            b.widthAnchor.constraint(greaterThanOrEqualToConstant: phone ? 28 : 44),
        ])
        #if DEBUG
        keys[spoken ?? title ?? ""] = b
        #endif
        return b
    }
}

#if DEBUG
extension KeyBar {
    /// TestDriver 用：像手指那样点一下这个键（按读屏念的找，没有另给的是键上的字；方向键是按下再抬起）。收起来的键（键盘弹着时的回车）点不到
    func testTap(_ name: String) -> Bool {
        guard let b = keys[name], !b.isHidden else { return false }
        if ["左", "下", "上", "右"].contains(name) { b.sendActions(for: .touchDown) }   // 方向键按下就算，抬起来停住连发
        b.sendActions(for: .touchUpInside)
        return true
    }

    /// TestDriver 用：点「快捷键」菜单里的这一项（和菜单里的那一项走同一条路）
    func testShortcut(_ title: String) -> Bool {
        guard let s = Shortcuts.groups(for: tool).flatMap(\.items).first(where: { $0.title == title }) else { return false }
        press(s.key)
        return true
    }
}
#endif

/// 中间那一截：手指按在键上也划得动（UIScrollView 默认不把按在控件上的手指让给滚动）
private final class KeyScroll: UIScrollView {
    override func touchesShouldCancel(in view: UIView) -> Bool { true }
}
