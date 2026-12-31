import CcaRemoteKit
import SwiftUI

// 样子照 Mac App（macos/README.md「界面的规矩」）：Logo 的颜色只取 LogoGlyph（和 Mac App 共用 macos/Sources/CcaApp/LogoGlyph.swift
// 那一个文件）；颜色只表达状态（系统的绿 / 橙 / 红，正常时尽量不出现）；内容层是实的色块（Surface），玻璃只给控件（按钮、浮着的条）；
// 不为装饰上色、画框。这里的几样是 Mac App 里同名的那几样搬过来的（Mac 的在 Format.swift、Glass.swift），只留手机上用得到的。

// Color(hex:)、Color(hexString:) 在 ios/Glance/GlanceViews.swift（小组件也用）

/// Logo 的颜色（取 LogoGlyph 的，App 图标也是这一份）
enum Brand {
    static let blue = Color(hex: LogoGlyph.blue)
    static let violet = Color(hex: LogoGlyph.violet)
    static let rose = Color(hex: LogoGlyph.rose)
    static let teal = Color(hex: LogoGlyph.teal)
    static let amber = Color(hex: LogoGlyph.amber)
    /// Logo 的整条渐变：只给最高档套餐的四角星（PlanBadge）
    static let spectrum = [blue, violet, rose, amber]
}

/// 内容层的色块（不是玻璃）：深浅色下都比背景深一点 / 亮一点。系统设置里开了「增强对比度」时深一些（色块、边都看得出来）
enum Surface {
    static let tile = shade(0.045, high: 0.08)
    /// 用量条的底槽
    static let track = shade(0.09, high: 0.16)
    static let hairline = shade(0.12, high: 0.4)

    /// 前景色（浅色下是黑、深色下是白）透出这么多；开了「增强对比度」时是 high（照系统给的特征换，不用每一处自己读）
    private static func shade(_ normal: CGFloat, high: CGFloat) -> Color {
        Color(uiColor: UIColor { traits in
            UIColor.label.resolvedColor(with: traits).withAlphaComponent(traits.accessibilityContrast == .high ? high : normal)
        })
    }

    /// 染了颜色的底（提示条、提示卡片、选着的胶囊）：开了「增强对比度」时深一倍
    static func wash(_ tint: Color, _ amount: Double, _ contrast: ColorSchemeContrast) -> Color {
        tint.opacity(contrast == .increased ? amount * 2 : amount)
    }

    /// 它们的边：开了「增强对比度」时深得多
    static func edge(_ tint: Color, _ amount: Double, _ contrast: ColorSchemeContrast) -> Color {
        tint.opacity(contrast == .increased ? 0.6 : amount)
    }

    /// 边的粗细：开了「增强对比度」时至少 1pt（半个点的细线看不清）
    static func edgeWidth(_ width: CGFloat, _ contrast: ColorSchemeContrast) -> CGFloat {
        contrast == .increased ? max(width, 1) : width
    }
}

/// 圆角（各页一样的几种，前五种和 Mac App 的 Radius 一样）：小块（图表里选着的那一格），里面一层的小面板（拖着的那一格），
/// 终端和账号页那一句建议（medium：iPad 分栏里的一格终端），色块、提示条（tile），卡片（card），浮在上面的提示（popup），配对页扫码的取景框（viewfinder）。
/// 新手教程里照着界面画的示意小图、小组件的样张照它们画的东西，不算
enum Radius {
    static let small: CGFloat = 8
    static let inner: CGFloat = 10
    static let medium: CGFloat = 12
    static let tile: CGFloat = 14
    static let card: CGFloat = 18
    static let popup: CGFloat = 20
    static let viewfinder: CGFloat = 22
}

/// 下拉筛选的按钮（总览的按 Team 筛：筛着一个 Team 时图标是它的牌子；折合金额的看哪台设备）：和按套餐筛的胶囊一个样子，中性色、不用强调色（菜单按钮默认是蓝字，
/// 一排灰的胶囊旁边只有它一块蓝，太跳）。筛着（不是「全部」）时和选着的胶囊一样底色深一些、带边；右边的上下箭头说点开是一个菜单
struct FilterChipLabel: View {
    let title: String
    var systemImage: String?
    var seal: String?
    var on = false

    var body: some View {
        HStack(spacing: 4) {
            if let seal { TierSeal(tier: seal, size: 15) } else if let systemImage { Image(systemName: systemImage).imageScale(.small) }
            Text(title).oneLine(2).truncationMode(.middle)
            Image(systemName: "chevron.up.chevron.down").imageScale(.small).foregroundStyle(.secondary)
        }
        .font(.footnote.weight(on ? .semibold : .medium))
        .foregroundStyle(.primary)
        .padding(.horizontal, 11)
        .padding(.vertical, 3)
        .frame(minHeight: 30)
        .chipBackground(on: on)
    }
}

extension View {
    /// 胶囊的底和边（按套餐筛的胶囊、下拉筛选的按钮）：选着的底色深一些、带边；开了「增强对比度」时底、边都深一些，细线加粗
    func chipBackground(on: Bool) -> some View {
        modifier(ChipBackground(on: on))
    }
}

private struct ChipBackground: ViewModifier {
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.dynamicTypeSize) private var size
    let on: Bool

    func body(content: Content) -> some View {
        let shape = PillShape(size, half: 15)
        content
            .background(shape.fill(on ? Surface.wash(.primary, 0.12, contrast) : Surface.tile))
            .overlay(shape.strokeBorder(on ? Surface.edge(.primary, 0.28, contrast) : Surface.hairline,
                                        lineWidth: on ? 1 : Surface.edgeWidth(0.5, contrast)))
            .contentShape(shape)
    }
}

/// 用量的颜色档（和 Mac App 的 Palette.usage 一样：固定的语义色）：70% 以下绿、70–89% 橙、90% 以上红
enum Palette {
    static func usage(percent: Double) -> Color { UsageTint.color(percent) }

    /// 出口检测的结果（Mac App 的 Palette.health）：正常是绿的，纯净度偏低、没有评分是橙的，用不了的是红的，认不出的是灰的
    static func health(_ r: String) -> Color {
        switch r {
        case "ok", "api_ok": return .green
        case "low_purity", "no_score": return .orange
        case "restricted", "no_exit", "port_closed", "api_unreachable": return .red
        default: return .gray
        }
    }

    /// 模型检测的结论（Mac App 的 Palette.fingerprint）：正常绿、疑似降智（以前记下的「像别家的模型」也是）红，和要的不一样、判断不了、
    /// 额度用完了橙。只看结论：只供参考的也一样，只在后面的说明里注明
    static func fingerprint(_ v: String) -> Color {
        switch v {
        case "ok": return .green
        case "downgraded", "other_vendor": return .red
        case "mismatch", "unscorable", "not_model", "limit": return .orange
        default: return .gray
        }
    }

    /// 实际模型的结论（Mac App 的 Palette.actual）：一致绿、变体橙、不一致（认不出的结论也是）红
    static func actual(_ v: String) -> Color {
        switch v {
        case "same": return .green
        case "variant": return .orange
        default: return .red
        }
    }

    /// 一次评审的结果（Mac App 的 Palette.review）：没问题绿、有问题红、只有待核实的橙；没评成的灰（画成空心的）
    static func review(_ r: ReviewResult) -> Color {
        switch r {
        case .ok: return .green
        case .found: return .red
        case .suspect: return .orange
        case .failed: return .gray
        }
    }

    /// DNS / WebRTC 的泄露检测（Mac App 的 Palette.leak）
    static func leak(_ s: String?) -> Color {
        switch s {
        case "ok"?: return .green
        case "leak"?: return .red
        case "failed"?: return .orange
        default: return .secondary
        }
    }

    /// 账号风控评分的颜色（Mac App 的 Palette.risk）：已封禁、疑似封禁、高风险或高危关联簇为红，中风险为橙，低风险为绿
    static func risk(_ r: AccountRisk) -> Color {
        if r.banned || r.suspect != nil || r.level == .high || r.highCluster { return .red }
        if r.level == .medium { return .orange }
        return .green
    }
}

/// 用量条（Mac App 的 Meter）：灰色的底槽，按用了多少填上颜色；数据旧了填灰色（不靠透明度）
struct Meter: View {
    var fraction: Double
    var color: Color
    var height: CGFloat = 6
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

/// 账号的头像（Mac App 的 BadgeAvatar）：启动器的颜色和上面的字（那台电脑给的）；没有时是灰色的人像，第三方 API 是钥匙。
/// 在用（那台电脑上桌面 App 开着、命令行里有会话）时右下角一个绿点
struct AccountAvatar: View, Equatable {
    let account: AccountStatus
    var size: CGFloat = 34
    /// 在用时画绿点（总览的插画里的脸不画）
    var dot = true

    var body: some View {
        ZStack {
            Circle().fill(account.color.flatMap { Color(hexString: $0) } ?? Color(uiColor: .systemGray).opacity(0.6))
            if !account.badge.isEmpty {
                Text(account.badge)
                    .font(.system(size: size * 0.44, weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .padding(size * 0.1)
            } else {
                Image(systemName: account.isAPI ? "key.horizontal.fill" : "person.fill")
                    .font(.system(size: size * 0.4, weight: .semibold))
                    .foregroundStyle(.white)
            }
        }
        .overlay(Circle().strokeBorder(.white.opacity(0.18), lineWidth: 0.5))
        .frame(width: size, height: size)
        .overlay(alignment: .bottomTrailing) {
            if dot, account.busy {
                Circle().fill(.green)
                    .frame(width: max(size * 0.28, 8), height: max(size * 0.28, 8))
                    .overlay(Circle().strokeBorder(Color(uiColor: .systemBackground), lineWidth: 1.5))
                    .offset(x: 1, y: 1)
            }
        }
        .accessibilityHidden(true)
    }
}

/// 档位的颜色（Mac App 的 TierStyle），身份牌的底用它：灰、蓝、紫、Logo 的整条渐变
enum TierStyle {
    /// 最低一档的灰
    static let entry = Color(hex: 0x8E95A1)

    static func paint(_ tier: String) -> AnyShapeStyle {
        func tint(_ c: Color) -> AnyShapeStyle {
            AnyShapeStyle(LinearGradient(colors: [c.mix(with: .white, by: 0.2), c], startPoint: .topLeading, endPoint: .bottomTrailing))
        }
        switch tier {
        case "premium": return AnyShapeStyle(LinearGradient(colors: Brand.spectrum, startPoint: .topLeading, endPoint: .bottomTrailing))
        case "advanced": return tint(Brand.violet)
        case "standard": return tint(Brand.blue)
        default: return AnyShapeStyle(entry)
        }
    }

    /// 付费的几档（牌子是实心的）
    static func paid(_ tier: String?) -> Bool { ["standard", "advanced", "premium"].contains(tier ?? "") }
}

/// Team 的身份牌（Mac App 的 TierSeal）：浏览器服务是哪一档，画成一块实心的牌子。和账号自己的套餐（PlanBadge：灰胶囊里一颗小徽记）是
/// 两种画法，一眼分得开：免费版是空心的，Pro 蓝、Max 紫、Ultra 是 Logo 的整条渐变。颜色只在牌子上：旁边的字、那一排的底都是中性的
struct TierSeal: View {
    let tier: String
    var size: CGFloat = 36

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.28, style: .continuous)
        ZStack {
            if TierStyle.paid(tier) {
                shape.fill(TierStyle.paint(tier))
                TierMark(tier: tier, size: size * 0.5, flat: .white)
            } else {
                shape.strokeBorder(TierStyle.entry, lineWidth: max(size * 0.055, 1))
                TierMark(tier: tier, size: size * 0.46)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 账号、配对的电脑旁边说是哪个 Team 的（Mac App 的 TeamTag）：小牌子加 Team 的名字，不写档位的字（不然和账号自己的套餐「Max」分不清）；
/// 不知道是哪一档的（没激活浏览器服务、旧版的电脑）前面是人像
struct TeamTag: View {
    let name: String
    let tier: String?

    var body: some View {
        HStack(spacing: 4) {
            if let tier { TierSeal(tier: tier, size: 13) } else { Image(systemName: "person.3").imageScale(.small) }
            Text(name).oneLine(2)
        }
        .font(.caption.weight(.medium))
        .foregroundStyle(.secondary)
        .padding(.leading, tier == nil ? 8 : 5)
        .padding(.trailing, 8)
        .padding(.vertical, 3)
        .pill()
        .accessibilityElement(children: .combine)
    }
}

/// 套餐档位的小徽记（Mac App 的 TierMark，一档比一档足）：entry 灰色圆圈、standard 蓝色圆点、advanced 紫色菱形、premium Logo 渐变的四角星。
/// 套餐徽章、「账号」页按套餐筛的胶囊、Team 的身份牌都用它（账号的档位界面上不写字，只有这个样子）
struct TierMark: View {
    let tier: String
    let size: CGFloat
    /// 一种颜色画整个徽记（身份牌里是白的）；不给是各档自己的颜色
    var flat: Color?

    var body: some View {
        Stamp("tier \(tier) \(flat?.description ?? "")", width: size, height: size) { c, s in
            let w = s.width, r = CGRect(origin: .zero, size: s)
            func tint(_ color: Color) -> GraphicsContext.Shading {
                flat.map { .color($0) }
                    ?? .linearGradient(Gradient(colors: [color.mix(with: .white, by: 0.25), color]), startPoint: .zero, endPoint: CGPoint(x: w, y: w))
            }
            switch tier {
            case "entry":
                c.stroke(Path(ellipseIn: r.insetBy(dx: w * 0.14, dy: w * 0.14)), with: .color(flat ?? TierStyle.entry), lineWidth: w * 0.16)
            case "standard":
                c.fill(Path(ellipseIn: r.insetBy(dx: w * 0.08, dy: w * 0.08)), with: tint(Brand.blue))
            case "advanced":
                var d = Path()
                d.addRoundedRect(in: r.insetBy(dx: w * 0.17, dy: w * 0.17), cornerSize: CGSize(width: w * 0.16, height: w * 0.16), style: .continuous,
                                 transform: CGAffineTransform(translationX: w / 2, y: w / 2).rotated(by: .pi / 4).translatedBy(x: -w / 2, y: -w / 2))
                c.fill(d, with: tint(Brand.violet))
            case "premium":
                // 圆润的四角星：四条边向里弯
                let m = w / 2
                let tips = [CGPoint(x: m, y: 0), CGPoint(x: w, y: m), CGPoint(x: m, y: w), CGPoint(x: 0, y: m)]
                var star = Path()
                star.move(to: tips[0])
                for i in 0..<4 {
                    let a = tips[i], b = tips[(i + 1) % 4]
                    star.addQuadCurve(to: b, control: CGPoint(x: m + (a.x + b.x - w) * 0.12, y: m + (a.y + b.y - w) * 0.12))
                }
                star.closeSubpath()
                c.fill(star, with: flat.map { .color($0) }
                    ?? .linearGradient(Gradient(colors: Brand.spectrum), startPoint: .zero, endPoint: CGPoint(x: w, y: w)))
            default:
                break
            }
        }
    }
}

/// 套餐徽章（Mac App 的 PlanBadge）：中性的胶囊和字，颜色只在前面的小徽记上（档位是那台电脑上的 cca 给的 plan_tier，不按名字猜）
struct PlanBadge: View {
    let plan: String
    let tier: String

    var body: some View {
        HStack(spacing: 4) {
            if ["entry", "standard", "advanced", "premium"].contains(tier) {
                TierMark(tier: tier, size: 9)
            }
            Text(plan).font(.caption.weight(.medium)).foregroundStyle(.secondary).oneLine(2)
        }
        .padding(.horizontal, 7)
        .frame(minHeight: 18)
        .pill()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.planName(plan))
    }
}

/// 品牌标记：App 图标里那个字形，不带底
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

/// “远程会话”的图标（和 Mac App 侧栏里的一样）：终端的提示符，紫渐变到玫红
struct RemoteMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.16, 0.24)); g.addLine(to: p(0.46, 0.50)); g.addLine(to: p(0.16, 0.76))
            g.move(to: p(0.56, 0.78)); g.addLine(to: p(0.86, 0.78))
            let shade = Gradient(stops: [.init(color: Brand.violet.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.violet, location: 0.35), .init(color: Brand.rose, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0), endPoint: p(0.85, 1)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 「总览」的图标（Mac App 的 OverviewMark）：同一套颜色的 2×2 圆角方块（每块一个颜色，从浅到深）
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

/// 「用量统计」「折合金额」「共享与同步」「账号风控」的图标（Mac App 的 StatsMark、CostMark、SharingMark、RiskMark）：粗圆的线（线宽是边长的
/// 0.15，和 Logo 一样）、不带底，Logo 的两种颜色渐变过去（左上角先掺一点白）
private struct StrokeMark: View {
    let size: CGFloat
    let from: Color
    let to: Color
    var line: CGFloat = 0.15
    let path: (CGFloat) -> Path

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            let shade = Gradient(stops: [.init(color: from.mix(with: .white, by: 0.25), location: 0), .init(color: from, location: 0.35),
                                         .init(color: to, location: 1)])
            ctx.stroke(path(w), with: .linearGradient(shade, startPoint: CGPoint(x: 0.15 * w, y: 0), endPoint: CGPoint(x: 0.85 * w, y: w)),
                       style: StrokeStyle(lineWidth: w * line, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 三根高低不同的柱子，蓝渐变到紫
struct StatsMark: View {
    var size: CGFloat = 22

    var body: some View {
        StrokeMark(size: size, from: Brand.blue, to: Brand.violet) { w in
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.20, 0.84)); g.addLine(to: p(0.20, 0.56))
            g.move(to: p(0.50, 0.84)); g.addLine(to: p(0.50, 0.16))
            g.move(to: p(0.80, 0.84)); g.addLine(to: p(0.80, 0.40))
            return g
        }
    }
}

/// 美元符号（一笔 S，上下各露出一小截竖线），琥珀渐变到玫红
struct CostMark: View {
    var size: CGFloat = 22

    var body: some View {
        StrokeMark(size: size, from: Brand.amber, to: Brand.rose) { w in
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.71, 0.30))
            g.addCurve(to: p(0.50, 0.21), control1: p(0.68, 0.24), control2: p(0.60, 0.21))
            g.addCurve(to: p(0.29, 0.355), control1: p(0.39, 0.21), control2: p(0.29, 0.27))
            g.addCurve(to: p(0.50, 0.50), control1: p(0.29, 0.44), control2: p(0.40, 0.475))
            g.addCurve(to: p(0.71, 0.645), control1: p(0.60, 0.525), control2: p(0.71, 0.56))
            g.addCurve(to: p(0.50, 0.79), control1: p(0.71, 0.73), control2: p(0.61, 0.79))
            g.addCurve(to: p(0.29, 0.70), control1: p(0.40, 0.79), control2: p(0.32, 0.76))
            g.move(to: p(0.50, 0.08)); g.addLine(to: p(0.50, 0.21))
            g.move(to: p(0.50, 0.79)); g.addLine(to: p(0.50, 0.92))
            return g
        }
    }
}

/// 一张明细（三行，每行一个圆点、一道长短不一的线），琥珀渐变到玫红：会话与评审（折合金额按会话分开的明细；Mac App 的 SessionsMark）
struct SessionsMark: View {
    var size: CGFloat = 22

    var body: some View {
        StrokeMark(size: size, from: Brand.amber, to: Brand.rose) { w in
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            for (y, end) in [(0.22, 0.86), (0.50, 0.72), (0.78, 0.80)] as [(CGFloat, CGFloat)] {
                g.move(to: p(0.14, y)); g.addLine(to: p(0.141, y))   // 圆点：很短的一笔，圆头画出来是个点
                g.move(to: p(0.40, y)); g.addLine(to: p(end, y))
            }
            return g
        }
    }
}

/// 扣在一起的两个环，青绿渐变到紫
struct SharingMark: View {
    var size: CGFloat = 22

    var body: some View {
        StrokeMark(size: size, from: Brand.teal, to: Brand.violet) { w in
            var g = Path()
            g.addEllipse(in: CGRect(x: 0.10 * w, y: 0.27 * w, width: 0.46 * w, height: 0.46 * w))
            g.addEllipse(in: CGRect(x: 0.44 * w, y: 0.27 * w, width: 0.46 * w, height: 0.46 * w))
            return g
        }
    }
}

/// 一面盾牌（线比别的细一点），青绿渐变到蓝
struct RiskMark: View {
    var size: CGFloat = 22

    var body: some View {
        StrokeMark(size: size, from: Brand.teal, to: Brand.blue, line: 0.135) { w in
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.50, 0.10)); g.addLine(to: p(0.84, 0.24))
            g.addCurve(to: p(0.50, 0.90), control1: p(0.84, 0.60), control2: p(0.68, 0.80))
            g.addCurve(to: p(0.16, 0.24), control1: p(0.32, 0.80), control2: p(0.16, 0.60))
            g.closeSubpath()
            return g
        }
    }
}

/// 中性的小胶囊：「只看」「Team 名」；color 给了的话前面一个小圆点（或者图标）是这个颜色
struct Tag: View {
    let text: String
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
        .oneLine(2)
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .pill()
        .accessibilityElement(children: .combine)
    }
}

/// 提示条（内容层，实的）：按严重程度染一层很淡的颜色，图标和文字，下面是按钮（解决问题的那个 .borderedProminent，其余 .bordered）。
/// 开了「增强对比度」时底色、边深一些
struct Banner<Actions: View>: View {
    @Environment(\.colorSchemeContrast) private var contrast
    let systemImage: String
    let tint: Color
    let title: String
    var message: String = ""
    let actions: Actions

    init(systemImage: String, tint: Color, title: String, message: String = "", @ViewBuilder actions: () -> Actions) {
        self.systemImage = systemImage
        self.tint = tint
        self.title = title
        self.message = message
        self.actions = actions()
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.tile, style: .continuous)
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: systemImage)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(tint)
                    .frame(width: 22)
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.callout.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
                    if !message.isEmpty {
                        Text(message).font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
            }
            TagLine(spacing: 8) { actions }
                .controlSize(.small)
                .padding(.leading, 32)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(shape.fill(Surface.wash(tint, 0.09, contrast)))
        .overlay(shape.strokeBorder(Surface.edge(tint, 0.24, contrast), lineWidth: Surface.edgeWidth(0.5, contrast)))
        .accessibilityElement(children: .contain)
    }
}

extension Banner where Actions == EmptyView {
    init(systemImage: String, tint: Color, title: String, message: String = "") {
        self.init(systemImage: systemImage, tint: tint, title: title, message: message) { EmptyView() }
    }
}

/// 去另一页的那一行（总览里的「账号风控」、折合金额页的「会话与评审」）的样子：内容、右边的箭头、底色。整行都点得到，外面套 Button 或者
/// NavigationLink；宽要内容自己撑满
struct EntryTile<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        HStack(spacing: 12) {
            content
            Image(systemName: "chevron.right")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.tertiary)
                .cappedSize()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        .contentShape(Rectangle())
    }
}

/// 卡片（实的色块）：图标、标题、内容
struct Card<Content: View>: View {
    let title: String
    let systemImage: String
    let content: Content

    init(_ title: String, systemImage: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.systemImage = systemImage
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(title, systemImage: systemImage)
                .font(.headline)
            content
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
    }
}

/// 状态点：接着、在线是实心绿；没有回应是橙圈；不在线、断了是灰圈；还在接是淡的
struct StatusDot: View {
    enum Kind { case on, busy, off, pending }
    let kind: Kind

    var body: some View {
        Group {
            switch kind {
            case .on: Circle().fill(.green)
            case .busy: Circle().strokeBorder(.orange, lineWidth: 1.5)
            case .off: Circle().strokeBorder(.secondary, lineWidth: 1.5)
            case .pending: Circle().fill(.quaternary)
            }
        }
        .frame(width: 8, height: 8)
        .accessibilityHidden(true)
    }
}

extension View {
    /// 主按钮 .glassProminent，其它 .glass（和 Mac App 一样：玻璃只给控件）
    @ViewBuilder
    func glassButton(prominent: Bool) -> some View {
        if prominent {
            self.buttonStyle(.glassProminent)
        } else {
            self.buttonStyle(.glass)
        }
    }

    /// 列表里每行都有的小菜单，样子照标签自己画的。不写成 `.buttonStyle(.plain)`：那样系统给每个菜单都备一套玻璃（弹出来时从它化开），
    /// 几十行一起滚时每一步都要把它们重算一遍
    func rowMenu() -> some View { modifier(RowMenu()) }

    /// 内容的版心：iPad、横屏时不铺满整个宽度
    func pageColumn() -> some View {
        frame(maxWidth: 640).frame(maxWidth: .infinity)
    }
}

extension View {
    /// 平常最多写 usual 行、写不下就省略的：系统的字号调大以后一行写不了几个字，改成最多 big 行（Android 的同名一个）；「辅助功能」里的那几档
    /// 字到平常的两三倍、一行只有三五个字，再多一倍
    func lines(_ usual: Int, big: Int) -> some View { modifier(Lines(usual: usual, big: big)) }

    /// 平常只写一行的（名字、一行说明）
    func oneLine(_ big: Int = 3) -> some View { lines(1, big: big) }

    /// 平常最多两行的（现在怎么样、内容简介）
    func twoLines(_ big: Int = 5) -> some View { lines(2, big: big) }

    /// 小胶囊的底（标签、套餐、Team）
    func pill() -> some View { modifier(Pill()) }

    /// 只跟着字大到「辅助功能」的第一档为止：名字、说明旁边的小图标（电脑、箭头、打勾：再跟下去一个图标占掉三四个字的地方，「MacBook」从中间断开），
    /// 固定在屏幕底下的那一块（再跟下去它自己就盖住大半屏；系统的标题栏、标签栏也不跟到底）
    func cappedSize() -> some View { dynamicTypeSize(...DynamicTypeSize.accessibility1) }

    /// 要多宽就给多宽，不让旁边的挤窄：ViewThatFits 挑中的「一行放得下」的排法里，各样都带上它。不带的话 HStack 先让最不能伸缩的那一样挑，最多给它平分的
    /// 那么宽：带着图标、字又短的（套餐的胶囊、「刷新」），后面明明空着也挤成「M…」
    func ownWidth() -> some View { fixedSize(horizontal: true, vertical: false) }
}

/// 一台电脑、一组的小标题前面的图标：平常照小标题的字号，「辅助功能」里的那几档只跟到第一档（同 cappedSize；列表的小标题给里面的是已经放大好的字号，
/// 得写明是哪一种字才收得小）
struct HeadIcon: View {
    let systemName: String
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.font) private var font

    var body: some View {
        Image(systemName: systemName)
            .font(size.isAccessibilitySize ? .body : font)
            .foregroundStyle(.secondary)
            .cappedSize()
            .accessibilityHidden(true)
    }
}

/// 一页里的开关：平常照系统的，字在左、开关靠右；「辅助功能」里的那几档字号下，一行放不下时开关写到字下面（不然它占掉一截，「SafeGuard」
/// 从中间断开）。菜单里的开关不用它
struct RoomySwitch: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View { Arranged(configuration: configuration) }

    private struct Arranged: View {
        let configuration: Configuration
        @Environment(\.dynamicTypeSize) private var size

        var body: some View {
            if size.isAccessibilitySize {
                SideOrBelow(below: 8) {
                    configuration.label.accessibilityHidden(true)
                } right: {
                    Toggle(configuration).labelsHidden()
                }
            } else {
                Toggle(configuration)
            }
        }
    }
}

extension ToggleStyle where Self == RoomySwitch {
    static var roomy: RoomySwitch { RoomySwitch() }
}

/// 能挑的一行里挑中了的勾（没挑中的也占着地方，挑的时候字不挪）
struct PickMark: View {
    let picked: Bool

    var body: some View {
        Image(systemName: "checkmark")
            .font(.body.weight(.semibold))
            .foregroundStyle(.tint)
            .cappedSize()
            .opacity(picked ? 1 : 0)
            .accessibilityHidden(true)
    }
}

private struct Lines: ViewModifier {
    let usual: Int
    let big: Int
    @Environment(\.dynamicTypeSize) private var size

    func body(content: Content) -> some View { content.lineLimit(size <= .large ? usual : size.isAccessibilitySize ? big * 2 : big) }
}

private struct Pill: ViewModifier {
    @Environment(\.dynamicTypeSize) private var size

    func body(content: Content) -> some View { content.background(PillShape(size).fill(.quaternary.opacity(0.7))) }
}

/// 小胶囊的形状。字号调大以后里面的字可能折成两行：圆角照一行的高（half 是平常一行时高的一半），不然两头的字压在圆角外面
struct PillShape: InsettableShape {
    private let radius: CGFloat?
    private var inset: CGFloat = 0

    init(_ size: DynamicTypeSize, half: CGFloat = 11) {
        radius = size > .large ? half * size.scale(.caption1) : nil
    }

    func path(in rect: CGRect) -> Path {
        let r = rect.insetBy(dx: inset, dy: inset)
        guard let radius else { return Capsule().path(in: r) }
        return RoundedRectangle(cornerRadius: max(radius - inset, 0), style: .continuous).path(in: r)
    }

    func inset(by amount: CGFloat) -> PillShape {
        var s = self
        s.inset += amount
        return s
    }
}

/// 一行里挨着的几样（名字、后面的标签）：平常排一行；系统的字号调大以后，放不下的那一样换到下一行（Android 的同名一个）
struct TagLine<Content: View>: View {
    var spacing: CGFloat = 6
    @ViewBuilder let content: Content
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if size > .large {
            ChipFlow(spacing: spacing, lines: 4) { content }
        } else {
            HStack(spacing: spacing) { content }
        }
    }
}

/// 左边是字（可以有几样）、右边是一个按钮、开关、标签的一行：平常排一行，right 靠右；系统的字号调大以后一行放不下，right 写到下面，left 里的
/// 几样也各自换行（Android 的同名一个）
struct SideOrBelow<Left: View, Right: View>: View {
    var spacing: CGFloat? = 8
    /// 平常 left 和 right 之间至少空多少
    var gap: CGFloat = 4
    var below: CGFloat = 6
    var alignment: VerticalAlignment = .center
    @ViewBuilder let left: Left
    @ViewBuilder let right: Right
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if size > .large {
            ViewThatFits(in: .horizontal) {
                // 一行放得下才用它，所以各照自己要的宽：不然放得下的「更多」也会折成两行
                HStack(alignment: alignment, spacing: spacing) {
                    left.ownWidth()
                    Spacer(minLength: gap)
                    right.ownWidth()
                }
                VStack(alignment: .leading, spacing: below) {
                    ChipFlow(spacing: spacing ?? 8, lines: 4) { left }
                    right
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        } else {
            HStack(alignment: alignment, spacing: spacing) {
                left
                Spacer(minLength: gap)
                right
            }
        }
    }
}

/// 一行里并排的几样（左边是名字，右边是几个数）放不放得下（Android 的同名一个）：系统的字号调大以后右边的把名字挤成「工…」，这时换一种排法
/// （content(true)：右边的写到名字下面）。照这一块多宽、字大几倍算（fixed 是不跟字号的那几样，text 是平常的字号下字要多宽），不看写了什么，
/// 所以一页里的几行一起换。平常的字号下总是并排，也不多量一遍
struct RoomFor<Content: View>: View {
    let fixed: CGFloat
    let text: CGFloat
    @ViewBuilder let content: (_ tall: Bool) -> Content
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if size <= .large {
            content(false)
        } else {
            ViewThatFits(in: .horizontal) {
                content(false).frame(idealWidth: fixed + text * size.scale(.caption1), maxWidth: .infinity, alignment: .leading)
                content(true).frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
}

extension DynamicTypeSize {
    /// 这一档下，这种字比平常大几倍：算几个字要多宽用它。@ScaledMetric 照的是行高，和字的大小不一样（caption2 调大一档，行高是 1.38 倍、
    /// 字是 1.18 倍）：给字留多高才用那个。平常的字号（和调小了的）就是 1，不去查字体：一页几十行，每行都要问
    func scale(_ style: UIFont.TextStyle) -> Double {
        guard self > .large else { return 1 }
        func points(_ c: UIContentSizeCategory) -> Double {
            Double(UIFont.preferredFont(forTextStyle: style, compatibleWith: UITraitCollection(preferredContentSizeCategory: c)).pointSize)
        }
        return points(UIContentSizeCategory(self)) / points(.large)
    }
}

private struct RowMenu: ViewModifier {
    @Environment(\.isEnabled) private var enabled

    func body(content: Content) -> some View {
        content.buttonStyle(.borderless).tint(.primary).opacity(enabled ? 1 : 0.5)
    }
}

/// 菜单里带一行小字的一项（按钮、子菜单、长按出来的菜单里都用它）：名字，下面的小字（系统最多画三行），图标。两个 Text 和 Image 要这样直接放：
/// 写成 `Label { Text(名字); Text(小字) } icon: { … }` 的话系统只画名字，小字不见了，也不报错（2026-12-28 在 iOS 27.2 上看到的）
struct MenuLabel: View {
    let title: String
    let note: String
    let systemImage: String

    init(_ title: String, note: String, systemImage: String) {
        self.title = title
        self.note = note
        self.systemImage = systemImage
    }

    var body: some View {
        Text(title)
        Text(note)
        Image(systemName: systemImage)
    }
}

/// 系统设置里开了「减弱动态效果」时不带动画（一下子换过去）：withAnimation(motion(.snappy)) { … }、.animation(motion(.snappy), value: …)。
/// 从环境里读（@Environment(\.motion)），弹出来的那几页里也一样
struct Motion: Equatable {
    var reduce = false

    func callAsFunction(_ animation: Animation) -> Animation? {
        reduce ? nil : animation
    }
}

extension EnvironmentValues {
    var motion: Motion { Motion(reduce: accessibilityReduceMotion) }
    /// 弹出来的那几页从哪个按钮放大出来用的命名空间（RootView 放的，SheetSource）；没有时照默认的从底下滑上来
    @Entry var sheetZoom: Namespace.ID? = nil
    /// 这是底下哪一页（RootView 给每一页放的）：工具栏上的配对、设置照它区分（几页各有一份，SheetSource）
    @Entry var pageTab: AppTab? = nil
}

extension View {
    /// 弹出来的这一页从 source 那个按钮放大出来、关的时候缩回去（source 是 nil：照默认的从底下滑上来）
    @ViewBuilder
    func zoom(from source: SheetSource?, in space: Namespace.ID?) -> some View {
        if let source, let space {
            navigationTransition(.zoom(sourceID: source, in: space))
        } else {
            self
        }
    }

    /// 弹出那一页的按钮（工具栏以外的：欢迎页的「扫码配对」、会话列表的「新建会话」）
    @ViewBuilder
    func zoomSource(_ source: SheetSource, in space: Namespace.ID?) -> some View {
        if let space {
            matchedTransitionSource(id: source, in: space)
        } else {
            self
        }
    }
}

extension ToolbarContent {
    /// 工具栏上弹出那一页的按钮（各页的配对、设置）：从它那一块玻璃放大出来
    @ToolbarContentBuilder
    func zoomSource(_ source: SheetSource, in space: Namespace.ID?) -> some ToolbarContent {
        if let space {
            matchedTransitionSource(id: source, in: space)
        } else {
            self
        }
    }
}

/// 浮在底下的一句提示（和 Mac App 的 ToastView 一样是一块玻璃）：有几行画几行（电脑回的话可以很长：换了评审账号那一句有七行），整页都放不下才
/// 截掉末尾；几秒后自己消失（AppModel.showToast），点一下也消失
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
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: icon).foregroundStyle(color)
            Text(toast.text).font(.callout)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 11)
        .glassEffect(.regular, in: .rect(cornerRadius: Radius.popup))
        .accessibilityElement(children: .combine)
    }
}

extension View {
    /// 底下浮着的提示（AppModel.toast）：底下每一页的导航外面放一份（tab：哪一页；欢迎页是 nil），在标签栏、键盘上面一点（照安全区），
    /// 这一页显示着的终端下面一直显示着按键条时再让开那一条；设置那一页上另放一份（sheet），它开着时别处的不显示：一次只有一个
    func toastOverlay(_ tab: AppTab? = nil, sheet: Bool = false) -> some View {
        modifier(ToastOverlay(tab: tab, sheet: sheet))
    }
}

private struct ToastOverlay: ViewModifier {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    let tab: AppTab?
    let sheet: Bool

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .bottom) {
                if let t = model.toast, sheet || !model.showSettings {
                    ToastView(toast: t)
                        .padding(.horizontal, 20)
                        .padding(.bottom, 8 + keys)
                        .onTapGesture { model.dismissToast() }
                        // 减弱动态效果时只淡入淡出，不从底下滑上来
                        .transition(motion.reduce ? AnyTransition.opacity : AnyTransition.move(edge: .bottom).combined(with: .opacity))
                        .id(t.id)
                }
            }
            // 不走 motion：开了「减弱动态效果」时上面的 transition 只是淡入淡出，这一下还是要的（一下子冒出来、消失太突兀）
            .animation(.snappy, value: model.toast)
    }

    /// 这一页上显示着终端（iPad 分栏的在「远程会话」里），它下面一直显示着按键条（PinnedKeys，不在安全区里）：多让开那一条
    private var keys: CGFloat {
        guard let tab, let t = model.terminal, PinnedKeys.shown(t, pinned: model.keysPinned),
              model.wide ? tab == .sessions : model.terminalTab == tab else { return 0 }
        return KeyBar.height
    }
}

extension View {
    /// 演示模式时导航栏的标题下面写着「演示模式」（每一页都写：和 Mac App 侧栏最下面的「演示数据」一样一直看得到）
    func demoSubtitle() -> some View {
        modifier(DemoSubtitle())
    }
}

private struct DemoSubtitle: ViewModifier {
    @Environment(AppModel.self) private var model

    func body(content: Content) -> some View {
        if model.isDemo {
            content.navigationSubtitle("演示模式")
        } else {
            content
        }
    }
}
