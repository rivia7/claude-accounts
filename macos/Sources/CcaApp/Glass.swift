import SwiftUI

// Liquid Glass 只用在控件层（按钮、浮着的提示）；侧栏、工具栏由系统画成玻璃。
// 内容层（额度、线路、分流图、提示条）是实的，用 Surface 的色块，玻璃上不再叠玻璃。
// 圆角只有 Radius 那几档（新手教程里照着界面画的示意小图照它画的东西，不算）；淡的底色（Surface、tintedPanel）照系统的「增强对比度」加深；玻璃在「减少透明度」下怎么画由系统管。

/// 圆角的几档（都用连续曲率 .continuous）：小块（代码框、标签、示意图里的小格子）、里面一层的面板（图表的说明框、二维码的白底）、
/// 终端和提示条、额度砖和提示卡片、头一次打开时总览上面欢迎的那一大块（WelcomeBanner）、卡片
enum Radius {
    static let small: CGFloat = 8
    static let inner: CGFloat = 10
    static let medium: CGFloat = 12
    static let tile: CGFloat = 14
    static let welcome: CGFloat = 16
    static let card: CGFloat = 18
}

/// 分区标题：左边是标题，右边是这一节的状态和操作（操作放在它作用的内容旁边）。
struct SectionHeader<Accessory: View>: View {
    let title: String
    let accessory: Accessory

    init(_ title: String, @ViewBuilder accessory: () -> Accessory) {
        self.title = title
        self.accessory = accessory()
    }

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            Text(title)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            // 右边的几个操作是一排玻璃（GlassRow）：调用的地方不用再自己套
            GlassRow(spacing: 10) { accessory }
        }
        .frame(minHeight: 28)
    }
}

// 按钮的样子只有几种（写进 macos/README.md「界面的规矩」）：
// - 一节标题上的操作（刷新用量、检测出口、显示细节）用 SectionAction；一行信息右边的操作（重新登录…、在控制台查看、复制）用
//   RowAction。两种一个样子：玻璃、图标加文字、常规大小，右边和标题上的按钮对齐；行里的按钮一样宽、左边也对齐，
//   按钮里的图标和文字靠左（上下几个按钮的图标排成一列，文字从同一个位置开始）。
// - 点了弹出菜单的（更多、账号、配置）是 Menu { … }.glassMenu()：和旁边的一个样子，右边多一个小箭头。选一个值的（节点、设备、筛选）是系统的选择框。
// - 打开网页的（在账号自己的浏览器里）图标是 ↗（RowAction.web）。
// - 提示条里的按钮小一号（Banner 设的）：解决问题的那个 .borderedProminent，其余 .bordered。

/// 行里按钮的标签至少这么宽：同一节里上下几个按钮一样宽（最长的「在 claude.ai 查看」也放得下；更长的只会让它自己变宽）。
enum RowMetrics {
    static let actionLabelWidth: CGFloat = 124
    /// 按钮里图标那一栏的宽（最宽的 person.badge.key 也放得下）
    static let actionIconWidth: CGFloat = 18
}

/// 一节标题上的操作：玻璃按钮、图标加文字、常规大小。
struct SectionAction: View {
    let title: String
    let systemImage: String
    var prominent = false
    let action: () -> Void

    init(_ title: String, systemImage: String, prominent: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.systemImage = systemImage
        self.prominent = prominent
        self.action = action
    }

    var body: some View {
        Button(action: action) { Label(title, systemImage: systemImage).labelStyle(ButtonLabelStyle()) }
            .glassButton(prominent: prominent)
            .controlSize(.regular)
    }
}

/// 按钮里的图标只占宽度、不占高度：SF Symbols 高矮不一（带角标的会把按钮撑高 2 点多），这样一排按钮都照文字的高度，一样高
struct ButtonLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        Label { configuration.title } icon: { configuration.icon.frame(height: 0) }
    }
}

/// 下拉菜单的按钮（`glassMenu`）。系统的 `Menu` 在工具栏以外不认 `.buttonStyle(.glass)`：画出来和 `.bordered` 一样，是平的灰块（macOS 27.3 上试的，用 PrimitiveButtonStyle 包一层也一样）。
/// 所以标签交给一个真的玻璃按钮画（深色、停用、窗口在后台时都和旁边的一样）：它不收点击、不要键盘的焦点，上面那层透明的收点击，弹菜单、读屏念的都还是外面的 Menu。
/// 别给它加 `accessibilityHidden`：整个菜单会从读屏里消失
private struct GlassMenuStyle: ButtonStyle {
    let arrow: Bool

    func makeBody(configuration: Configuration) -> some View {
        Button {} label: {
            HStack(spacing: 8) {
                configuration.label.labelStyle(ButtonLabelStyle())
                if arrow {
                    Image(systemName: "chevron.down").imageScale(.small).fontWeight(.semibold).frame(height: 0).accessibilityHidden(true)
                }
            }
            // 只有图标的（⋯）也和带字的一样高
            .frame(minHeight: 16)
        }
        .buttonStyle(.glass)
        .focusable(false)
        .allowsHitTesting(false)
        .overlay { Color.clear.contentShape(Rectangle()) }
    }
}

extension View {
    /// 点了弹出菜单的按钮，和旁边的 SectionAction、RowAction 一个样子；arrow 是右边的小箭头，只有图标的不带。
    /// 左边是主操作、右边才是菜单的（`primaryAction`，账号页的「终端」）不能用它：右边那一半会没了
    func glassMenu(arrow: Bool = true) -> some View {
        menuStyle(.button).buttonStyle(GlassMenuStyle(arrow: arrow)).menuIndicator(.hidden).fixedSize()
    }
}

extension View {
    /// 主按钮用 .glassProminent，其它 .glass。
    @ViewBuilder
    func glassButton(prominent: Bool) -> some View {
        if prominent {
            self.buttonStyle(.glassProminent)
        } else {
            self.buttonStyle(.glass)
        }
    }
}

/// 一行信息右边的操作：和 SectionAction 一个样子，标签有最小宽度（同一节里的几个一样宽），图标和文字靠左：
/// 图标占固定的宽度（SF Symbols 各个宽度不一样），上下几个按钮的文字从同一个位置开始。
struct RowAction: View {
    let title: String
    let systemImage: String
    let action: () -> Void

    init(_ title: String, systemImage: String, action: @escaping () -> Void) {
        self.title = title
        self.systemImage = systemImage
        self.action = action
    }

    /// 在账号自己的浏览器里打开一个网页（图标是 ↗）
    static func web(_ title: String, action: @escaping () -> Void) -> RowAction {
        RowAction(title, systemImage: "arrow.up.right.square", action: action)
    }

    var body: some View {
        Button(action: action) {
            Label(title, systemImage: systemImage)
                .labelStyle(FixedIconLabelStyle(iconWidth: RowMetrics.actionIconWidth, iconHeight: 0, spacing: 6))
                .frame(minWidth: RowMetrics.actionLabelWidth, alignment: .leading)
        }
        .buttonStyle(.glass)
        .controlSize(.regular)
    }
}

/// 一行信息：左边图标和说明（太长会折行），中间可以放一个值，右边是这一行的操作（RowAction）。
/// 不缩进：左边和额度砖、右边和标题上的按钮对齐。
struct InfoRow<Value: View, Actions: View>: View {
    let title: Text
    let systemImage: String
    var tint: Color?
    let value: Value
    let actions: Actions

    init(_ title: Text, systemImage: String, tint: Color? = nil, @ViewBuilder value: () -> Value, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.systemImage = systemImage
        self.tint = tint
        self.value = value()
        self.actions = actions()
    }

    var body: some View {
        HStack(spacing: 10) {
            Label {
                title.foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: systemImage).foregroundStyle(tint.map { AnyShapeStyle($0) } ?? AnyShapeStyle(.secondary))
            }
            .labelStyle(FixedIconLabelStyle(iconWidth: 20, spacing: 8))
            Spacer(minLength: 8)
            value
            GlassRow { actions }
        }
        .font(.callout)
        .frame(minHeight: 28)
        .accessibilityElement(children: .contain)
    }
}

extension InfoRow where Value == EmptyView {
    init(_ title: Text, systemImage: String, tint: Color? = nil, @ViewBuilder actions: () -> Actions) {
        self.init(title, systemImage: systemImage, tint: tint, value: { EmptyView() }, actions: actions)
    }
}

/// 一台机器（远程会话配对过的、Team 里的）：电脑图标、名字和它的标记、下面一行说明，右边是这一行的操作
struct MachineLine<Badge: View, Trailing: View>: View {
    let name: String
    let detail: String
    let badge: Badge
    let trailing: Trailing

    init(name: String, detail: String, @ViewBuilder badge: () -> Badge, @ViewBuilder trailing: () -> Trailing) {
        self.name = name
        self.detail = detail
        self.badge = badge()
        self.trailing = trailing()
    }

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "desktopcomputer").foregroundStyle(.secondary).frame(width: 20)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(name).fontWeight(.medium).lineLimit(1)
                    badge
                }
                Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).monospacedDigit()
            }
            Spacer(minLength: 8)
            GlassRow(spacing: 10) { trailing }
        }
        .font(.callout)
        .frame(minHeight: 34)
        .accessibilityElement(children: .contain)
    }
}

/// 图标占固定的宽度、文字左边对齐（SF Symbols 各个宽度不一样，上下几行的文字会对不齐）。
struct FixedIconLabelStyle: LabelStyle {
    var iconWidth: CGFloat
    /// 按钮里是 0：图标不占高度（见 ButtonLabelStyle）
    var iconHeight: CGFloat?
    var spacing: CGFloat = 8

    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: spacing) {
            configuration.icon.frame(width: iconWidth, height: iconHeight)
            configuration.title
        }
    }
}

/// 「显示细节」开关（账号页的网络出口、分流页共用一个设置）：样子和标题上的别的按钮一样。
struct DetailsToggle: View {
    @Environment(Guide.self) private var guide
    @Environment(\.motionAllowed) private var motion
    let help: String

    var body: some View {
        SectionAction(guide.showDetails ? "收起细节" : "显示细节", systemImage: "list.bullet.below.rectangle") {
            withMotion(motion) { guide.toggleDetails() }
        }
        .help(help)
    }
}

/// 侧栏和账号行里的灰字。侧栏的列表给 .secondary 用系统的混色（vibrancy），深色外观下对比度只有约 3:1，小字发虚，
/// 清掉 backgroundMaterial 也没用（列表不认它）；这里直接用不混色的 55% 白，和内容区的 .secondary 一样，约 5.6:1。
/// 只在深色外观、窗口在前台时这样：窗口在后台时系统把整个侧栏调暗（名字也暗，灰字不能比名字亮），浅色外观、选中后底色变强的行也都照系统的。
struct PlainSecondary: ShapeStyle {
    /// 不换颜色时用系统的哪一级（侧栏的分组标题、版本号本来就淡一级）
    var system = HierarchicalShapeStyle.secondary

    func resolve(in environment: EnvironmentValues) -> AnyShapeStyle {
        environment.colorScheme == .dark && environment.controlActiveState != .inactive && environment.backgroundProminence != .increased
            ? AnyShapeStyle(Color.white.opacity(0.55)) : AnyShapeStyle(system)
    }
}

extension ShapeStyle where Self == PlainSecondary {
    static var plainSecondary: PlainSecondary { PlainSecondary() }
}

extension View {
    /// 菜单栏面板的文字用普通的颜色：深色外观下玻璃的混色（vibrancy）让灰字的对比度只有约 3:1，小字发虚，状态色也比内容区的艳；
    /// 不用它，灰字约 6:1，和内容区一样。浅色外观下这层混色反而让字更深，不动。
    func plainTextOnDarkGlass() -> some View {
        modifier(PlainTextOnDarkGlass())
    }
}

private struct PlainTextOnDarkGlass: ViewModifier {
    @Environment(\.colorScheme) private var colorScheme

    func body(content: Content) -> some View {
        content.transformEnvironment(\.backgroundMaterial) { if colorScheme == .dark { $0 = nil } }
    }
}

extension View {
    /// 详情页的版心：内容最宽 1400pt，两边各留 28pt，再宽就居中。顶上的提示条、账号页、分流页都用它，左右边对齐。
    func pageColumn() -> some View {
        frame(maxWidth: 1400, alignment: .leading)
            .padding(.horizontal, 28)
            .frame(maxWidth: .infinity)
    }
}

/// 几节内容（账号页的用量、网络出口）：每栏都能有 minColumnWidth 宽时左右并排（一样宽、顶端对齐），不够宽就上下排。
/// 用 Layout 而不用 ViewThatFits：换排法时还是同一份视图（不会建两份、不丢状态），也不用先量宽度再排一遍。
struct SectionColumns: PlainLayout {
    var minColumnWidth: CGFloat = 500
    var spacing: CGFloat = 32
    /// 并排时各栏都给最高那一栏的高度（几格小卡片的底边对齐）
    var evenHeights = false

    /// 并排时每栏的宽度；不并排时为 nil。
    private func columnWidth(_ width: CGFloat?, count: Int) -> CGFloat? {
        guard let width, width.isFinite, count > 1 else { return nil }
        let w = (width - spacing * CGFloat(count - 1)) / CGFloat(count)
        return w >= minColumnWidth ? w : nil
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        if let col = columnWidth(proposal.width, count: subviews.count) {
            let heights = subviews.map { $0.sizeThatFits(ProposedViewSize(width: col, height: nil)).height }
            return CGSize(width: proposal.width ?? 0, height: heights.max() ?? 0)
        }
        let sizes = subviews.map { $0.sizeThatFits(ProposedViewSize(width: proposal.width, height: nil)) }
        let height = sizes.map(\.height).reduce(0, +) + spacing * CGFloat(max(sizes.count - 1, 0))
        return CGSize(width: proposal.width ?? sizes.map(\.width).max() ?? 0, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        if let col = columnWidth(bounds.width, count: subviews.count) {
            let p = ProposedViewSize(width: col, height: evenHeights ? bounds.height : nil)
            for (i, s) in subviews.enumerated() {
                s.place(at: CGPoint(x: bounds.minX + CGFloat(i) * (col + spacing), y: bounds.minY), anchor: .topLeading, proposal: p)
            }
            return
        }
        let p = ProposedViewSize(width: bounds.width, height: nil)
        var y = bounds.minY
        for s in subviews {
            s.place(at: CGPoint(x: bounds.minX, y: y), anchor: .topLeading, proposal: p)
            y += s.sizeThatFits(p).height + spacing
        }
    }
}

/// 卡片（实的色块）：引导页、客户端更新页。图标占固定的宽度，几张卡片的标题左边对齐。
struct Card<Icon: View, Content: View>: View {
    let title: String
    let icon: Icon
    let content: Content

    init(_ title: String, @ViewBuilder icon: () -> Icon, @ViewBuilder content: () -> Content) {
        self.title = title
        self.icon = icon()
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Label { Text(title) } icon: { icon }
                .labelStyle(FixedIconLabelStyle(iconWidth: 26, spacing: 10))
                .font(.title3.weight(.semibold))
            content
        }
        .cardSurface()
    }
}

extension Card where Icon == Image {
    init(_ title: String, systemImage: String, @ViewBuilder content: () -> Content) {
        self.init(title, icon: { Image(systemName: systemImage) }, content: content)
    }
}

extension View {
    /// 卡片的底：四周的边距、圆角、颜色只写在这里。`Card` 用它，标题那一排自己画的卡片也用它（「共享与同步」里一个 Team 一张：`TeamBlock`）
    func cardSurface() -> some View {
        padding(22)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
    }
}

/// 一排相邻的玻璃按钮：放在一个 GlassEffectContainer 里一起渲染；容器的 spacing 比排列的间距小，彼此不会融在一起。
struct GlassRow<Content: View>: View {
    var spacing: CGFloat = 8
    let content: Content

    init(spacing: CGFloat = 8, @ViewBuilder content: () -> Content) {
        self.spacing = spacing
        self.content = content()
    }

    var body: some View {
        GlassEffectContainer(spacing: max(spacing / 2, 1)) {
            HStack(spacing: spacing) { content }
        }
    }
}

/// 弹层底下的一排按钮（取消、上一步、主按钮……）：一排玻璃（GlassRow），没写样子的按钮是 .glass，主按钮自己写 .glassProminent
struct SheetButtons<Content: View>: View {
    let content: Content

    init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    var body: some View {
        GlassRow(spacing: 10) { content }
            .buttonStyle(.glass)
    }
}

extension View {
    /// 提示条、提示卡片的底（内容层，实的）：先铺一层页面的底色（放在页顶时，下面滚过去的内容不透上来），再染一层很淡的颜色、
    /// 描一圈细边。系统设置开了「增强对比度」时颜色和边都深一截，不然几乎看不出是一块
    func tintedPanel<S: InsettableShape>(_ tint: Color, in shape: S, fill: Double = 0.09, stroke: Double = 0.24) -> some View {
        modifier(TintedPanel(tint: tint, shape: shape, fill: fill, stroke: stroke))
    }
}

private struct TintedPanel<S: InsettableShape>: ViewModifier {
    @Environment(\.colorSchemeContrast) private var contrast
    let tint: Color
    let shape: S
    let fill: Double
    let stroke: Double

    func body(content: Content) -> some View {
        let more = contrast == .increased
        content
            .background {
                shape.fill(.background)
                    .overlay(shape.fill(tint.opacity(more ? fill * 2 : fill)))
            }
            .overlay(shape.strokeBorder(tint.opacity(more ? 0.6 : stroke), lineWidth: more ? 1 : 0.5))
    }
}

/// 提示条（内容层，实的）：按严重程度染一层很淡的颜色，左边图标和文字，右边按钮（.bordered / .borderedProminent）。
/// 文字那一栏有个最小宽度、排版时优先：按钮多的时候也不会被挤成一个字一行（那样提示条会高得把整个窗口撑出去）。
/// messageLines 给了就最多显示这么多行（多的省略），不给就全显示。
struct Banner<Actions: View>: View {
    let systemImage: String
    let tint: Color
    let title: String
    var message: String = ""
    var messageLines: Int?
    let actions: Actions

    init(systemImage: String, tint: Color, title: String, message: String = "", messageLines: Int? = nil,
         @ViewBuilder actions: () -> Actions) {
        self.systemImage = systemImage
        self.tint = tint
        self.title = title
        self.message = message
        self.messageLines = messageLines
        self.actions = actions()
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.medium, style: .continuous)
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: systemImage)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(tint)
                .frame(width: 22)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.callout.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                if !message.isEmpty {
                    Text(message)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(messageLines)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
            }
            .frame(minWidth: 180, alignment: .leading)
            .layoutPriority(1)
            Spacer(minLength: 8)
            HStack(spacing: 8) { actions }
                .controlSize(.small)
                .fixedSize()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .tintedPanel(tint, in: shape)
        .accessibilityElement(children: .contain)
    }
}

extension Banner where Actions == EmptyView {
    init(systemImage: String, tint: Color, title: String, message: String = "") {
        self.init(systemImage: systemImage, tint: tint, title: title, message: message) { EmptyView() }
    }
}

/// 一叠提示条。
struct BannerStack<Content: View>: View {
    let content: Content

    init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    var body: some View {
        VStack(spacing: 8) { content }
    }
}

/// 浮着的提示放在哪：详情那一栏底下居中（不压着侧栏；还没连上 cca 时的引导页没有这一栏，MainWindow 自己放）。
/// 显示着远程会话里还接着的终端时浮在终端那一块的顶上（RemoteTerminalPane 放的那一份，照深色画）：终端最下面几行是程序的输入框，
/// 上面是终端那一排标签和标题，都别压着（断开了的没有输入框，全屏时顶上又浮着断开的那一排：照常在详情那一栏底下）。
/// 同一时候只显示一份（overTerminal）。5 秒后收起，鼠标指着的时候不收（AppModel.toastHeld：移开以后走完剩下的时间）
struct ToastHost: View {
    @Environment(AppModel.self) private var model
    /// 从哪一边浮出来：详情那一栏的在底下，终端上的在顶上
    var edge: Edge = .bottom

    /// 这时提示浮在终端上（RemoteTerminalPane 那一份）：远程会话页显示着还接着的终端；详情那一栏的那一份这时让开
    static func overTerminal(_ model: AppModel) -> Bool {
        model.selection == .remoteSessions && model.remoteTerminal.map { !$0.hasEnded } == true
    }

    var body: some View {
        let alignment: Alignment = edge == .top ? .top : .bottom
        ZStack(alignment: alignment) {
            if let t = model.toast {
                ToastView(toast: t)
                    .onHover { model.toastHeld = $0 }
                    .padding(.horizontal, 20)
                    .padding(edge == .top ? .top : .bottom, 20)
                    .transition(.move(edge: edge).combined(with: .opacity))
                    .id(t.id)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: alignment)
        .motionAnimation(value: model.toast)
    }
}

/// 浮着的提示（玻璃）：几秒后自己消失。
struct ToastView: View {
    let toast: Toast

    var body: some View {
        let (icon, color): (String, Color) = {
            switch toast.style {
            case .success: return ("checkmark.circle.fill", .green)
            case .warning: return ("exclamationmark.triangle.fill", .orange)
            case .info: return ("info.circle.fill", .accentColor)
            }
        }()
        HStack(spacing: 8) {
            Image(systemName: icon).foregroundStyle(color)
            Text(toast.text).font(.callout).lineLimit(3).textSelection(.enabled)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 9)
        .glassEffect(.regular, in: .capsule)
        .accessibilityElement(children: .combine)
    }
}

extension View {
    /// macOS 27 的标签页样式，26 上用分段控件。
    @ViewBuilder
    func toolPickerStyle() -> some View {
        if #available(macOS 27, *) {
            self.pickerStyle(.tabs)
        } else {
            self.pickerStyle(.segmented)
        }
    }
}
