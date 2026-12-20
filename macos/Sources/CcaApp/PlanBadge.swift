import SwiftUI

// 套餐的四档（cca 给的 plan_tier，App 不按套餐名猜）。徽章不抢眼：和 Tag 一样的中性胶囊、secondary 的字，
// 档位只看前面的小徽记，一档比一档足：entry 灰色圆圈、standard 蓝色圆点、advanced 紫色菱形、premium（Ultra、Pro 500）Logo 渐变的四角星。
// 档位界面上不写字（没有中文的叫法），套餐照 cca 给的原名（Pro、Max、Plus……）。
// Logo 的整条渐变（蓝 → 紫 → 玫红 → 琥珀）只给最高档：这颗星、Ultra 的 Team 的身份牌（TierSeal），和侧栏里它头像的光晕（BadgeAvatar）。画法都在 TierStyle。

enum TierStyle {
    /// Logo 的渐变绕一圈（首尾都是蓝，接得上）：侧栏头像的光晕用 0°
    static func ring(_ degrees: Double) -> AngularGradient {
        AngularGradient(colors: Brand.spectrumLoop, center: .center, angle: .degrees(degrees))
    }
    /// Canvas 里最高档的徽记：在 r 里从左上到右下
    static func shading(_ r: CGRect) -> GraphicsContext.Shading {
        .linearGradient(spectrum, startPoint: r.origin, endPoint: CGPoint(x: r.maxX, y: r.maxY))
    }
    private static let spectrum = Gradient(colors: Brand.spectrum)
    /// 最低一档的灰
    static let entry = Color(hex: 0x8E95A1)

    /// 这一档的颜色（身份牌的底）：灰、蓝、紫、Logo 的整条渐变
    static func paint(_ tier: PlanTier) -> AnyShapeStyle {
        switch tier {
        case .premium: return AnyShapeStyle(LinearGradient(colors: Brand.spectrum, startPoint: .topLeading, endPoint: .bottomTrailing))
        case .advanced: return AnyShapeStyle(LinearGradient(colors: [Brand.violet.mix(with: .white, by: 0.2), Brand.violet], startPoint: .topLeading, endPoint: .bottomTrailing))
        case .standard: return AnyShapeStyle(LinearGradient(colors: [Brand.blue.mix(with: .white, by: 0.2), Brand.blue], startPoint: .topLeading, endPoint: .bottomTrailing))
        default: return AnyShapeStyle(entry)
        }
    }
}

/// Team 的身份牌：浏览器服务是哪一档，画成一块实心的牌子。和账号自己的套餐（`PlanBadge`：灰胶囊里一颗小徽记）是两种画法，一眼分得开：
/// 免费版是空心的，Pro 蓝、Max 紫、Ultra 是 Logo 的整条渐变；没激活的是虚线框。颜色只在牌子上（像账号的头像）：它旁边的字、那一排的底都是中性的，
/// 不铺渐变、不描彩边（维护者 2026-12-20：和别的卡片放在一起太突兀）
struct TierSeal: View {
    /// nil 是没激活
    let tier: PlanTier?
    var size: CGFloat = 36

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.28, style: .continuous)
        let line = max(size * 0.055, 1)
        ZStack {
            if let tier, tier.isKnown, tier != .unknown, tier != .entry {
                shape.fill(TierStyle.paint(tier))
                TierMark(tier: tier, size: size * 0.5, flat: .white)
            } else if let tier, tier == .entry {
                shape.strokeBorder(TierStyle.entry, lineWidth: line)
                TierMark(tier: tier, size: size * 0.46)
            } else {
                shape.strokeBorder(TierStyle.entry.opacity(0.7), style: StrokeStyle(lineWidth: line, dash: [size * 0.12, size * 0.09]))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 档位的小徽记：圈 → 圆 → 菱形 → 四角星。浏览器服务的各档（Free、Pro、Max、Ultra）用同一套
struct TierMark: View {
    let tier: PlanTier
    let size: CGFloat
    /// 一种颜色画整个徽记（身份牌里是白的）；不给是各档自己的颜色
    var flat: Color?

    var body: some View {
        Canvas { c, s in
            let w = s.width, r = CGRect(origin: .zero, size: s)
            switch tier {
            case .entry:
                c.stroke(Path(ellipseIn: r.insetBy(dx: w * 0.14, dy: w * 0.14)), with: .color(flat ?? TierStyle.entry), lineWidth: w * 0.16)
            case .standard:
                c.fill(Path(ellipseIn: r.insetBy(dx: w * 0.08, dy: w * 0.08)), with: flat.map { .color($0) } ?? Self.tint(Brand.blue, w))
            case .advanced:
                var d = Path()
                d.addRoundedRect(in: r.insetBy(dx: w * 0.17, dy: w * 0.17), cornerSize: CGSize(width: w * 0.16, height: w * 0.16), style: .continuous,
                                 transform: CGAffineTransform(translationX: w / 2, y: w / 2).rotated(by: .pi / 4).translatedBy(x: -w / 2, y: -w / 2))
                c.fill(d, with: flat.map { .color($0) } ?? Self.tint(Brand.violet, w))
            case .premium:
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
                c.fill(star, with: flat.map { .color($0) } ?? TierStyle.shading(r))
            default:
                break
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    /// 从左上的浅色到右下的本色（和总览的图标一样的做法）
    private static func tint(_ c: Color, _ w: CGFloat) -> GraphicsContext.Shading {
        .linearGradient(Gradient(colors: [c.mix(with: .white, by: 0.25), c]), startPoint: .zero, endPoint: CGPoint(x: w, y: w))
    }
}

/// 套餐徽章：中性的胶囊和字（和 Tag 一样），颜色只在前面的小徽记上。compact 用在一行字里（侧栏、菜单栏、总览的卡片、分流图），
/// regular 用在账号页名字下面那排标签里（和旁边的 Tag 一样高）。
struct PlanBadge: View {
    enum Size {
        case compact, regular
        /// 胶囊的高（侧栏、菜单栏账号的第二行按 compact 的高排：AccountSubtitle）
        var height: CGFloat { self == .compact ? 17 : 19 }
    }

    let plan: String
    let tier: PlanTier
    var size: Size = .regular

    var body: some View {
        let compact = size == .compact
        HStack(spacing: compact ? 3 : 4) {
            if tier.isKnown && tier != .unknown {
                TierMark(tier: tier, size: compact ? 9 : 10)
            }
            Text(plan)
                .font(.caption.weight(.medium))
                .foregroundStyle(.plainSecondary)
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .padding(.horizontal, compact ? 6.5 : 8)
        .frame(height: size.height)
        .background(Capsule().fill(.quaternary.opacity(0.7)))
        .help(Texts.planName(plan))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.planName(plan))
    }
}
