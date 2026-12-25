import AppKit
import SwiftUI

// 颜色和小部件：品牌色、内容层的色块、状态色、头像、用量条、标签。文字本身在 CcaKit 的 Texts 里（可测试）。
// 颜色表达什么、给谁用，见 macos/README.md「界面的规矩」；套餐档位的样子在 PlanBadge.swift（TierStyle）。

extension Color {
    /// `#RRGGBB`；格式不对时用灰色。
    init(badge: Badge?) {
        if let (r, g, b) = badge?.rgb {
            self = Color(red: r, green: g, blue: b)
        } else {
            self = Color(nsColor: .systemGray)
        }
    }

    init(hex: UInt32) {
        self = Color(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
                     blue: Double(hex & 0xFF) / 255, opacity: 1)
    }
}

/// Logo 的颜色（取 LogoGlyph 的，App 图标也是这一份）。最高档的套餐用 spectrum：Logo 的颜色连成的一条渐变。
enum Brand {
    static let blue = Color(hex: LogoGlyph.blue)
    static let violet = Color(hex: LogoGlyph.violet)
    static let rose = Color(hex: LogoGlyph.rose)
    static let teal = Color(hex: LogoGlyph.teal)
    static let amber = Color(hex: LogoGlyph.amber)
    /// 蓝 → 紫 → 玫红 → 琥珀
    static let spectrum: [Color] = [blue, violet, rose, amber]
    /// 绕一圈回到蓝（环、光晕用：首尾接得上）
    static let spectrumLoop: [Color] = spectrum + [blue]
}

/// 内容层的色块（不是玻璃）：深浅色下都比背景深一点 / 亮一点；系统设置里开了「增强对比度」时深一截（SurfaceStyle），
/// 不然这么淡的底色、细线几乎看不出来。
enum Surface {
    /// 额度砖、分流图的面板、引导卡片
    static let tile = SurfaceStyle(0.045, increased: 0.1)
    /// 用量条的底槽
    static let track = SurfaceStyle(0.09, increased: 0.2)
    static let hairline = SurfaceStyle(0.12, increased: 0.4)
    /// 开着的开关（`neutralSwitch`）：系统的灰，深浅色下都看得出开着
    static let switchOn = Color(nsColor: .systemGray)
}

/// Surface 的颜色：前景色的几成，照环境里的对比度（`colorSchemeContrast`，系统设置的「增强对比度」）取深浅。是 ShapeStyle 不是 Color：
/// 用的地方（fill、strokeBorder、background）不用自己读对比度
struct SurfaceStyle: ShapeStyle {
    let normal: Double
    let increased: Double

    init(_ normal: Double, increased: Double) {
        self.normal = normal
        self.increased = increased
    }

    func resolve(in environment: EnvironmentValues) -> Color {
        Color.primary.opacity(environment.colorSchemeContrast == .increased ? increased : normal)
    }
}

extension View {
    /// 开关（`Toggle` 的 `.switch`）：开着时是中性的灰（`Surface.switchOn`），不跟系统的强调色——一页里别的控件（菜单、按钮）都是
    /// 中性的，只有开关一块蓝太跳（macos/README.md「界面的规矩」）。App 里的开关都用它
    func neutralSwitch() -> some View {
        toggleStyle(.switch).tint(Surface.switchOn)
    }
}

enum Palette {
    /// 用量的颜色档：固定的语义色（不用强调色：强调色是橙色、红色时三档会分不清）。
    static func usage(_ level: UsageLevel) -> Color {
        switch level {
        case .normal: return .green
        case .warning: return .orange
        case .critical: return .red
        }
    }

    static func usage(percent: Double) -> Color { usage(UsageLevel(percent: percent)) }

    static func risk(_ r: AccountRisk) -> Color {
        if r.banned || r.suspect != nil || r.level == .high { return .red }
        if r.level == .medium || r.highCluster { return .orange }
        return .green
    }

    static func slot(_ s: SlotState?) -> Color {
        switch s {
        case .some(.ok): return .green
        case .some(.drift): return .orange
        case .some(.closed): return .red
        case .some(.empty): return .secondary
        default: return .gray
        }
    }

    static func health(_ r: HealthResult?) -> Color {
        switch r {
        case .some(.ok), .some(.apiOk): return .green
        case .some(.lowPurity), .some(.noScore): return .orange
        case .some(.restricted), .some(.noExit), .some(.portClosed), .some(.apiUnreachable): return .red
        default: return .gray
        }
    }

    /// 模型检测的结论（PROTOCOL 3.6）：正常绿、疑似降智（以前记下的「像别家的模型」也是）红，和要的不一样、判断不了、额度用完了橙。
    /// 只看结论：只供参考的也一样（比例照样比过了阈值，只在后面的说明里注明；维护者 2026-12-06 问低于阈值的为什么也是黄的）
    static func fingerprint(_ v: FingerprintVerdict) -> Color {
        switch v {
        case .ok: return .green
        case .downgraded, .otherVendor: return .red
        case .mismatch, .unscorable, .notModel, .limit: return .orange
        default: return .gray
        }
    }

    /// 一次评审的结果：没问题绿、有问题红、只有待核实的橙；没评成的灰（画成空心的）
    static func review(_ r: ReviewResult) -> Color {
        switch r {
        case .ok: return .green
        case .found: return .red
        case .suspect: return .orange
        default: return .gray
        }
    }

    static func leak(_ s: LeakState?) -> Color {
        switch s {
        case .some(.ok): return .green
        case .some(.leak): return .red
        case .some(.failed): return .orange
        default: return .secondary
        }
    }
}

/// 品牌标记：App 图标里那个字形（LogoGlyph），不带底（Google 新图标的做法：形状自己站着）。
struct BrandMark: View {
    var size: CGFloat = 28

    var body: some View {
        Canvas { ctx, s in
            ctx.withCGContext { LogoGlyph.draw(in: $0, rect: CGRect(origin: .zero, size: s)) }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// “总览”的图标：同一套颜色的 2×2 圆角方块（每块一个颜色，从浅到深）。
struct OverviewMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width, gap = w * 0.12, b = (w - gap) / 2
            let colors = [Brand.blue, Brand.rose, Brand.teal, Brand.amber]
            for (i, c) in colors.enumerated() {
                let r = CGRect(x: CGFloat(i % 2) * (b + gap), y: CGFloat(i / 2) * (b + gap), width: b, height: b)
                ctx.fill(Path(roundedRect: r, cornerRadius: b * 0.32, style: .continuous),
                         with: .linearGradient(Gradient(colors: [c.mix(with: .white, by: 0.25), c]), startPoint: r.origin,
                                               endPoint: CGPoint(x: r.maxX, y: r.maxY)))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// “客户端更新”的图标：一支箭头落进敞口的盒子。和总览、节点分流的图标一套画法：粗圆的线（线宽是边长的 0.15，和 Logo 一样）、
/// 不带底；颜色是 Logo 的蓝渐变到青绿（左上角先掺一点白，和 OverviewMark 的方块一样从浅到深）。整条渐变只给最高档的套餐，这里不用。
struct UpdatesMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.50, 0.12)); g.addLine(to: p(0.50, 0.56))                                  // 箭杆
            g.move(to: p(0.29, 0.35)); g.addLine(to: p(0.50, 0.56)); g.addLine(to: p(0.71, 0.35))    // 箭头
            g.move(to: p(0.16, 0.57)); g.addLine(to: p(0.16, 0.72))                                  // 盒子：左壁、底、右壁
            g.addQuadCurve(to: p(0.30, 0.86), control: p(0.16, 0.86)); g.addLine(to: p(0.70, 0.86))
            g.addQuadCurve(to: p(0.84, 0.72), control: p(0.84, 0.86)); g.addLine(to: p(0.84, 0.57))
            let shade = Gradient(stops: [.init(color: Brand.blue.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.blue, location: 0.35), .init(color: Brand.teal, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0), endPoint: p(0.85, 1)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// “用量统计”的图标：三根高低不同的柱子。和客户端更新的图标一套画法（粗圆的线，线宽是边长的 0.15，不带底）；
/// 颜色是 Logo 的蓝渐变到紫（左上角先掺一点白）。
struct StatsMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.20, 0.84)); g.addLine(to: p(0.20, 0.56))
            g.move(to: p(0.50, 0.84)); g.addLine(to: p(0.50, 0.16))
            g.move(to: p(0.80, 0.84)); g.addLine(to: p(0.80, 0.40))
            let shade = Gradient(stops: [.init(color: Brand.blue.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.blue, location: 0.35), .init(color: Brand.violet, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0), endPoint: p(0.85, 1)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// “账号风控”的图标：盾牌轮廓与中心勾选折线（粗圆的线，线宽是边长的 0.14，不带底；Logo 的青绿渐变到蓝）。
struct RiskMark: View {
    var size: CGFloat = 23

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.50, 0.10))
            g.addLine(to: p(0.84, 0.24))
            g.addCurve(to: p(0.50, 0.90), control1: p(0.84, 0.60), control2: p(0.68, 0.80))
            g.addCurve(to: p(0.16, 0.24), control1: p(0.32, 0.80), control2: p(0.16, 0.60))
            g.closeSubpath()
            let shade = Gradient(stops: [.init(color: Brand.teal.mix(with: .white, by: 0.22), location: 0),
                                         .init(color: Brand.teal, location: 0.4), .init(color: Brand.blue, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0.1), endPoint: p(0.85, 0.9)),
                       style: StrokeStyle(lineWidth: w * 0.135, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// “Claude 墓碑”的图标：圆拱碑身与底座横线（粗圆的线，线宽是边长的 0.135，不带底；Logo 的紫渐变到玫红）。
struct CemeteryMark: View {
    var size: CGFloat = 23

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.24, 0.86))
            g.addLine(to: p(0.24, 0.42))
            g.addArc(center: p(0.50, 0.42), radius: w * 0.26, startAngle: .degrees(180), endAngle: .degrees(0), clockwise: false)
            g.addLine(to: p(0.76, 0.86))
            g.move(to: p(0.14, 0.86))
            g.addLine(to: p(0.86, 0.86))
            g.move(to: p(0.39, 0.46))
            g.addLine(to: p(0.61, 0.46))
            let shade = Gradient(stops: [.init(color: Brand.violet.mix(with: .white, by: 0.22), location: 0),
                                         .init(color: Brand.violet, location: 0.42), .init(color: Brand.rose, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0.1), endPoint: p(0.85, 0.9)),
                       style: StrokeStyle(lineWidth: w * 0.135, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// “折合金额”的图标：美元符号（一笔 S，上下各露出一小截竖线）。和用量统计、客户端更新的图标一套画法（粗圆的线，线宽是边长的 0.15，
/// 不带底），S 以 (0.5, 0.5) 中心对称；颜色是 Logo 的琥珀渐变到玫红（左上角先掺一点白）：Logo 末端的暖色，钱的意思，和别的几个图标分得开。
struct CostMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.71, 0.30))                                                                    // S：右上的收笔
            g.addCurve(to: p(0.50, 0.21), control1: p(0.68, 0.24), control2: p(0.60, 0.21))
            g.addCurve(to: p(0.29, 0.355), control1: p(0.39, 0.21), control2: p(0.29, 0.27))
            g.addCurve(to: p(0.50, 0.50), control1: p(0.29, 0.44), control2: p(0.40, 0.475))
            g.addCurve(to: p(0.71, 0.645), control1: p(0.60, 0.525), control2: p(0.71, 0.56))
            g.addCurve(to: p(0.50, 0.79), control1: p(0.71, 0.73), control2: p(0.61, 0.79))
            g.addCurve(to: p(0.29, 0.70), control1: p(0.40, 0.79), control2: p(0.32, 0.76))
            g.move(to: p(0.50, 0.08)); g.addLine(to: p(0.50, 0.21))                                  // 上下露出的竖线
            g.move(to: p(0.50, 0.79)); g.addLine(to: p(0.50, 0.92))
            let shade = Gradient(stops: [.init(color: Brand.amber.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.amber, location: 0.35), .init(color: Brand.rose, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0), endPoint: p(0.85, 1)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 周结算提醒的沙漏（侧栏、菜单栏的账号行，名字后面）：本周额度快重置了、还剩不少，建议先用这个账号。
/// 用强调色：是提示不是警告（绿是在用，橙、红是问题）。悬停和读屏是同一句话；到了重置时间自己消失（每分钟按时间重算）。
struct UseFirstMark: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let now = ctx.date.timeIntervalSince1970
            if let f = model.useFirst(for: account, now: now) {
                let text = Texts.useFirst(f, now: now)
                Image(systemName: "hourglass")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Color.accentColor)
                    .help(text)
                    .accessibilityLabel(text)
            }
        }
    }
}

/// 账号头像：和启动器图标右下角一样的标识（文字 + 颜色）；API 账号是钥匙。最高档的套餐（Ultra、Pro 500）只在侧栏里有光晕：
/// 一道细的渐变环，环外一层很淡的柔光。光晕画在头像外面、不改变占的位置，最远伸出 haloRoom：放它的地方得留出这么宽，
/// 不然会被裁掉（侧栏的一格只到头像的边）。
struct BadgeAvatar: View {
    let badge: Badge?
    var isAPI = false
    var size: CGFloat = 28
    /// 画光晕（init(account:) 按套餐算好：要了、又是最高档才画）
    var halo = false
    /// 光晕慢慢流动（AccountAvatar：账号在用、能动的时候）
    var haloFlowing = false

    /// 光晕伸出头像边缘多远（含柔光）
    static func haloRoom(_ size: CGFloat) -> CGFloat { HaloMetrics(size).room }

    var body: some View {
        ZStack {
            Circle().fill(badge == nil ? Color(nsColor: .systemGray).opacity(0.6) : Color(badge: badge))
            if let b = badge, !b.label.isEmpty {
                Text(b.label)
                    .font(.system(size: size * 0.44, weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .padding(size * 0.1)
            } else {
                Image(systemName: isAPI ? "key.horizontal.fill" : "person.fill")
                    .font(.system(size: size * 0.4, weight: .semibold))
                    .foregroundStyle(.white)
            }
        }
        .overlay(Circle().strokeBorder(.white.opacity(0.18), lineWidth: 0.5))
        .frame(width: size, height: size)
        .background {
            if halo { Halo(size: size, flowing: haloFlowing) }
        }
        .accessibilityHidden(true)
    }
}

extension BadgeAvatar {
    /// halo：这里要不要光晕（只有侧栏要）；画不画还看套餐是不是最高档
    init(account a: Account, size: CGFloat, halo: Bool = false, haloFlowing: Bool = false) {
        self.init(badge: a.badge, isAPI: a.isAPI, size: size, halo: halo && a.isPremium, haloFlowing: haloFlowing)
    }
}

/// 光晕的尺寸（按头像的大小）：头像和环之间一道透明的缝，细的环，环外柔光的模糊半径；room 是连柔光一共伸出头像边缘多远。
private struct HaloMetrics {
    let gap, ring, glow, room: CGFloat

    init(_ size: CGFloat) {
        gap = max(size * 0.04, 1)
        ring = max(size * 0.045, 1.2)
        glow = size * 0.05
        room = (gap + ring + glow * 1.6).rounded(.up)
    }
}

/// 最高档头像的光晕。流动（6 秒一圈）是转整个光晕：除了渐变它都是圆的，转它就是转渐变。
/// 流动时把 HaloLayer 画成一张图（HaloImage）交给 Core Animation 转（SpinningImage）：转在系统的渲染进程里，App 这边每一帧什么都不做。
/// 以前是 SwiftUI 的 TimelineView 一秒算 24 次，侧栏的列表每一次都把那几行重新交给 AppKit，一路通知上去，整个窗口跟着重新排版
/// （远程会话的终端在刷新时主线程本来就忙，再加上它就掉帧）
private struct Halo: View {
    let size: CGFloat
    let flowing: Bool
    @Environment(\.displayScale) private var scale

    var body: some View {
        Group {
            if flowing, let image = HaloImage.of(size: size, scale: scale) {
                let box = size + 2 * HaloMetrics(size).room
                SpinningImage(image: image, scale: scale, period: 6)
                    .frame(width: box, height: box)
            } else {
                HaloLayer(size: size)
            }
        }
        .allowsHitTesting(false)
    }
}

/// 画好的光晕，大小、屏幕的倍数各一张：渐变的颜色是固定的（不分浅色、深色），画一次一直用
@MainActor
private enum HaloImage {
    private static var cache: [String: CGImage] = [:]

    static func of(size: CGFloat, scale: CGFloat) -> CGImage? {
        let key = "\(size)@\(scale)"
        if let image = cache[key] { return image }
        let renderer = ImageRenderer(content: HaloLayer(size: size))
        renderer.scale = scale
        guard let image = renderer.cgImage else { return nil }
        cache[key] = image
        return image
    }
}

/// 一张图由 Core Animation 一直转（顺时针，period 秒一圈）。起点照现在的时刻算：几个一起转的转到同一个角度（和以前照时间算角度一样）
private struct SpinningImage: NSViewRepresentable {
    let image: CGImage
    let scale: CGFloat
    let period: Double

    func makeNSView(context: Context) -> SpinningImageView { SpinningImageView(period: period) }

    func updateNSView(_ view: SpinningImageView, context: Context) {
        view.show(image, scale: scale)
    }
}

final class SpinningImageView: NSView {
    private let spinner = CALayer()
    private let period: Double

    init(period: Double) {
        self.period = period
        super.init(frame: .zero)
        wantsLayer = true
        // 换图、跟着视图改大小时不要隐式动画
        spinner.actions = ["contents": NSNull(), "bounds": NSNull(), "position": NSNull()]
        layer?.addSublayer(spinner)
    }

    required init?(coder: NSCoder) { nil }

    /// 只是画在那里：点击、悬停都落到下面
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    func show(_ image: CGImage, scale: CGFloat) {
        spinner.contents = image
        spinner.contentsScale = scale
        spinner.frame = bounds
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        spinner.frame = bounds
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { spinner.removeAnimation(forKey: "spin") } else { spin() }
    }

    private func spin() {
        let turn = 2 * Double.pi
        let phase = Date().timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: period) / period * turn
        let a = CABasicAnimation(keyPath: "transform.rotation.z")
        // 图层的 y 朝上：角度往负的走是顺时针（和 SwiftUI 的 rotationEffect 正的角度一样）
        a.fromValue = -phase
        a.toValue = -phase - turn
        a.duration = period
        a.repeatCount = .infinity
        // 6 秒一圈的光，一秒 24 帧就够了（和以前一样）：高刷屏上不用每一帧都重新合成
        a.preferredFrameRateRange = CAFrameRateRange(minimum: 8, maximum: 24, preferred: 24)
        spinner.add(a, forKey: "spin")
    }
}

/// 不转的光晕：一道细的渐变环，环和头像之间一道真正透明的缝（选中的行、彩色的底上都对），环外面淡淡晕开一点同色的光。
private struct HaloLayer: View {
    let size: CGFloat

    var body: some View {
        let m = HaloMetrics(size)
        let outer = size + 2 * (m.gap + m.ring), box = size + 2 * m.room
        ZStack {
            Circle().strokeBorder(TierStyle.ring(0), lineWidth: m.ring * 2)
                .frame(width: outer, height: outer)
                .blur(radius: m.glow)
                .opacity(0.4)
                .frame(width: box, height: box)
                // 柔光只在环外面（缝是空的），外边在 room 处裁成圆：转起来裁的地方不变，也碰不到侧栏格子的直边
                .clipShape(Circle().subtracting(Circle().inset(by: m.room - m.gap - m.ring / 2)))
            Circle().strokeBorder(TierStyle.ring(0), lineWidth: m.ring)
                .frame(width: outer, height: outer)
                .opacity(0.85)
        }
        .drawingGroup()
    }
}

/// 账号的头像，在用（桌面 App 开着、命令行里有会话）时右下角有绿点，悬停说在用什么。侧栏、菜单栏、账号页共用；
/// 只有侧栏要最高档的光晕（halo），在用时慢慢流动（只在 motionAllowed 时：所在的窗口、面板看得见，没开“减少动态效果”）。
struct AccountAvatar: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motionAllowed
    let account: Account
    let size: CGFloat
    /// 绿点的大小
    let dot: CGFloat
    var halo = false

    var body: some View {
        let a = account
        BadgeAvatar(account: a, size: size, halo: halo, haloFlowing: halo && a.isWorking && motionAllowed)
            .overlay(alignment: .bottomTrailing) {
                if a.isWorking {
                    let what = Texts.working(a, appLabel: model.appLabel(a.tool), now: Date().timeIntervalSince1970)
                    RunningDot(size: dot)
                        .offset(x: 1, y: 1)
                        .help(what)
                        .accessibilityLabel(what)
                }
            }
    }
}

/// 头像右下角的绿点：这个账号在用（桌面 App 开着，或者有经 cca 启动的命令行会话）。
struct RunningDot: View {
    var size: CGFloat = 9

    var body: some View {
        Circle().fill(Color.green)
            .frame(width: size, height: size)
            .overlay(Circle().stroke(.background, lineWidth: max(size * 0.18, 1.5)))
    }
}

/// 一根用量条。dim 时（数据旧了）用灰色，不靠透明度。每周用量的图（WeeklyChart）是竖着的同一种条。
struct Meter: View {
    var fraction: Double
    var color: Color
    var height: CGFloat = 8
    var dim = false

    /// 数据旧了、不全时填的灰色（每周用量里没记全的那一周也是它）
    static let dimColor = Color.secondary.opacity(0.6)

    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Surface.track)
                if fraction > 0 {
                    Capsule()
                        .fill(dim ? Self.dimColor : color)
                        .frame(width: max(g.size.width * min(fraction, 1), height))
                }
            }
        }
        .frame(height: height)
        .accessibilityHidden(true)
    }
}

/// 一个小标签（套餐、状态）：文字一律 primary / secondary（对比度够），颜色只用在前面的圆点或图标上。
struct Tag: View {
    let text: String
    /// 圆点 / 图标的颜色；nil 是中性的标签（文字用 secondary）。
    var color: Color?
    var systemImage: String?

    var body: some View {
        HStack(spacing: 4) {
            if let systemImage {
                Image(systemName: systemImage).foregroundStyle(color ?? .secondary)
            } else if let color {
                Circle().fill(color).frame(width: 6, height: 6)
            }
            Text(text).foregroundStyle(color == nil ? Color.secondary : Color.primary)
        }
        .font(.caption.weight(.medium))
        .lineLimit(1)
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .background(Capsule().fill(.quaternary.opacity(0.7)))
        .accessibilityElement(children: .combine)
    }
}

/// 侧栏、菜单栏账号第二行的一段：文字、套餐（画成徽章）、节点（放不下时先省掉）。
enum SubtitlePart: Hashable {
    case text(String)
    case plan(String)
    case node(String)

    var text: String {
        switch self {
        case .text(let s), .plan(let s), .node(let s): return s
        }
    }
}

extension Account {
    /// 侧栏、菜单栏的第二行：套餐 · 节点；没登录时先说登录状态；API 账号：接口 · 直连 / 节点。画的（AccountSubtitle）和读屏念的
    /// （subtitle）都按这一份。
    var subtitleParts: [SubtitlePart] {
        if isAPI { return [.text(api?.host ?? "第三方 API"), .node(node ?? "直连")] }
        var parts: [SubtitlePart] = []
        if login != .loggedIn { parts.append(.text(Texts.login(login, loginEmail: nil))) }
        if let p = nonEmpty(plan) { parts.append(.plan(p)) }
        if let n = node { parts.append(.node(n)) }
        return parts
    }

    var subtitle: String { subtitleParts.map(\.text).joined(separator: " · ") }

    /// 这个账号的颜色（启动器角标的颜色）：头像、线路、分流图里的线都用它；没有角标的（第三方 API 账号）是灰色。
    var lineColor: Color { badge == nil ? Color(nsColor: .systemGray) : Color(badge: badge) }

    /// 登录有问题时的颜色（侧栏、菜单栏第二行前面的点）；登录正常时为 nil（不显示）。
    var loginIssueColor: Color? {
        switch login {
        case .loggedOut: return .gray
        case .emailMismatch: return .orange
        default: return nil
        }
    }
}

/// 侧栏、菜单栏账号的第二行（按 Account.subtitleParts）：套餐画成徽章；放不下时先不写节点（只剩一个省略号没有意义），徽章不截断。
/// 读屏照旧念 subtitle。
struct AccountSubtitle: View {
    let account: Account
    /// 登录已失效（查用量时才知道）：先说这个
    var expired = false

    var body: some View {
        let a = account
        // 登录失效时不写套餐：徽章不截断，放在一行里会把这句话挤没
        let parts = expired ? [SubtitlePart.text(Texts.usageError(.auth))] + a.subtitleParts.filter { if case .plan = $0 { return false }; return true }
            : a.subtitleParts
        let noNode = parts.filter { if case .node = $0 { return false }; return true }
        // 最后一种：徽章也放不下（Business Premium 这类长名字，右边还有用量的小条）时让它截断，鼠标指着有全名
        ViewThatFits(in: .horizontal) {
            line(a, parts)
            line(a, noNode)
            line(a, noNode, badgeFits: false)
        }
        .font(.caption)
        .foregroundStyle(.plainSecondary)
        .lineLimit(1)
        .frame(height: PlanBadge.Size.compact.height)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(parts.map(\.text).joined(separator: " · "))
    }

    @ViewBuilder
    private func badge(_ a: Account, _ s: String, fits: Bool) -> some View {
        if fits {
            PlanBadge(plan: s, tier: a.planTier, size: .compact).fixedSize().layoutPriority(1)
        } else {
            PlanBadge(plan: s, tier: a.planTier, size: .compact)
        }
    }

    private func line(_ a: Account, _ parts: [SubtitlePart], badgeFits: Bool = true) -> some View {
        HStack(spacing: 4) {
            if let c = a.loginIssueColor ?? (expired ? .orange : nil) {
                Circle().fill(c).frame(width: 6, height: 6).padding(.trailing, 1)
            }
            ForEach(Array(parts.enumerated()), id: \.offset) { i, p in
                if i > 0 { Text("·") }
                if case .plan(let s) = p {
                    badge(a, s, fits: badgeFits)
                } else {
                    Text(p.text)
                }
            }
        }
    }
}
