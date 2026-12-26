import SwiftUI

// 「Claude 墓碑」最上面那张夜景怎么画（Canvas 画的，没有图片资源；摆在哪儿见 CemeteryScene.swift）。Mac App 和 iPhone App 共用这一份，
// Android 的 CemeteryArt.kt 照它画。浅色、深色外观下都是夜里的样子。分几层：天空（渐变、远山、月亮、星星）不动；坡和碑不动（出现时从左往右
// 展开一次）；星星闪、蜡烛晃、灯浮动、雾飘、偶尔一颗流星，只在 `animate` 时走。

/// 夜景的颜色
enum NightInk {
    static let sky: [(CGFloat, UInt32)] = [(0, 0x060A1C), (0.34, 0x111A42), (0.62, 0x2A2A62), (0.82, 0x51407F), (1, 0x7A4F86)]
    static let hills: [UInt32] = [0x2B2C63, 0x1C2250]
    static let soilTop: UInt32 = 0x1A2348
    static let soil: UInt32 = 0x0A0F24
    static let moon: UInt32 = 0xFFF6DC
    static let star: UInt32 = 0xE9EEFF
    static let mist: UInt32 = 0xC9D2FF
    static let stoneLight: UInt32 = 0xC3CADD
    static let stoneDark: UInt32 = 0x6C7593
    static let edge: UInt32 = 0xF7F1DD
    static let edgeDark: UInt32 = 0x98A1BD
    static let carve: UInt32 = 0x1D2542
    static let moss: UInt32 = 0x3F7F6B
    static let flame: UInt32 = 0xFFD98A
    static let glow: UInt32 = 0xFFA64D
    static let lanternTop: UInt32 = 0xE8622F
    static let lanternLow: UInt32 = 0xFFD36E
    static let ash: UInt32 = 0x6B7296
    /// 坡沿：存活率高的一头青绿，掉到一半琥珀，掉到底玫红（0…1 是从 100% 往下）
    static let rim: [(CGFloat, UInt32)] = [(0, 0x2FE3B0), (0.3, 0xA6E36B), (0.52, 0xFFC857), (0.76, 0xFF8A5B), (1, 0xFF4F78)]

    static func stops(_ list: [(CGFloat, UInt32)], opacity: Double = 1) -> Gradient {
        Gradient(stops: list.map { .init(color: Color(hex: $0.1).opacity(opacity), location: $0.0) })
    }

    /// 这个存活率在坡沿上是什么颜色
    static func rimColor(_ pct: Double) -> Color {
        let u = CGFloat(1 - min(max(pct, 0), 100) / 100)
        for (a, b) in zip(rim, rim.dropFirst()) where u <= b.0 {
            return Color(hex: a.1).mix(with: Color(hex: b.1), by: Double((u - a.0) / (b.0 - a.0)))
        }
        return Color(hex: rim.last!.1)
    }
}

/// 一串看着随机、每次都一样的数（0…1）
struct NightDice {
    private var seed: UInt64

    init(_ seed: UInt64) { self.seed = seed &* 0x9E37_79B9_7F4A_7C15 | 1 }

    mutating func next() -> CGFloat {
        seed ^= seed << 13
        seed ^= seed >> 7
        seed ^= seed << 17
        return CGFloat(seed >> 40) / CGFloat(1 << 24)
    }

    mutating func next(_ lo: CGFloat, _ hi: CGFloat) -> CGFloat { lo + (hi - lo) * next() }
}

/// 天空：整张卡片的底。`horizon` 是远山的山脚在哪儿
struct NightSky {
    let size: CGSize
    let compact: Bool
    let horizon: CGFloat
    /// 左上角写字的那一块：里面不画星星
    var quiet: CGSize = .zero
    /// 对比用的小图：没有月亮
    var mini = false

    var moon: CGPoint { CGPoint(x: size.width - (compact ? 46 : 92), y: compact ? 48 : 74) }
    var moonRadius: CGFloat { compact ? 17 : 30 }
    /// 月亮连光晕占的地方：灯绕开它
    var moonRect: CGRect { CGRect(x: moon.x, y: moon.y, width: 0, height: 0).insetBy(dx: -moonRadius * 1.25, dy: -moonRadius * 1.25) }

    struct Star {
        let at: CGPoint
        let radius: CGFloat
        let light: Double
        /// 闪的：一轮几秒、从哪儿开始；不闪的是 nil
        let beat: (period: Double, shift: Double)?
    }

    var stars: [Star] {
        var dice = NightDice(20)
        let n = Int(size.width * horizon / (mini ? 700 : compact ? 1500 : 2600))
        return (0..<max(n, mini ? 10 : 24)).compactMap { i in
            let p = CGPoint(x: dice.next(0, size.width), y: horizon * dice.next() * dice.next(0.35, 1))
            let r = dice.next(0.45, 1.25), light = Double(dice.next(0.35, 0.95)), period = Double(dice.next(2.4, 5.6)), shift = Double(dice.next())
            guard mini || hypot(p.x - moon.x, p.y - moon.y) > moonRadius * 1.7, p.x > quiet.width || p.y > quiet.height else { return nil }
            return Star(at: p, radius: mini ? r * 0.7 : r, light: light, beat: i % 3 == 0 && !mini ? (period, shift) : nil)
        }
    }

    func draw(_ c: inout GraphicsContext) {
        let all = Path(CGRect(origin: .zero, size: size))
        c.fill(all, with: .linearGradient(NightInk.stops(NightInk.sky), startPoint: .zero, endPoint: CGPoint(x: 0, y: horizon + 24)))
        // 天边几团光：青绿、紫、玫红
        glow(&c, at: CGPoint(x: size.width * 0.2, y: horizon * 0.5), rx: size.width * 0.34, ry: horizon * 0.42, LogoGlyph.teal, 0.2)
        glow(&c, at: CGPoint(x: size.width * 0.55, y: horizon * 0.66), rx: size.width * 0.36, ry: horizon * 0.5, LogoGlyph.violet, 0.34)
        glow(&c, at: CGPoint(x: size.width * 0.9, y: horizon * 0.95), rx: size.width * 0.34, ry: horizon * 0.46, LogoGlyph.rose, 0.3)
        for s in stars where s.beat == nil { dot(&c, s, light: s.light) }
        if !mini { drawMoon(&c) }
        for (i, ink) in NightInk.hills.enumerated() { drawHill(&c, i, Color(hex: ink)) }
    }

    /// 一闪一闪的那几颗
    func drawTwinkle(_ c: inout GraphicsContext, t: Double) {
        for s in stars {
            guard let b = s.beat else { continue }
            let u = 0.5 + 0.5 * sin(2 * .pi * (t / b.period + b.shift))
            dot(&c, s, light: s.light * (0.25 + 0.75 * u))
            if s.radius > 0.95 { cross(&c, s, light: s.light * u * 0.7) }
        }
    }

    private func dot(_ c: inout GraphicsContext, _ s: Star, light: Double) {
        c.fill(Path(ellipseIn: CGRect(x: s.at.x - s.radius, y: s.at.y - s.radius, width: 2 * s.radius, height: 2 * s.radius)),
               with: .color(Color(hex: NightInk.star).opacity(light)))
    }

    private func cross(_ c: inout GraphicsContext, _ s: Star, light: Double) {
        let k = s.radius * 3.4
        var p = Path()
        p.move(to: CGPoint(x: s.at.x - k, y: s.at.y))
        p.addLine(to: CGPoint(x: s.at.x + k, y: s.at.y))
        p.move(to: CGPoint(x: s.at.x, y: s.at.y - k))
        p.addLine(to: CGPoint(x: s.at.x, y: s.at.y + k))
        c.stroke(p, with: .color(Color(hex: NightInk.star).opacity(light)), style: StrokeStyle(lineWidth: 0.6, lineCap: .round))
    }

    private func glow(_ c: inout GraphicsContext, at p: CGPoint, rx: CGFloat, ry: CGFloat, _ ink: UInt32, _ opacity: Double) {
        var g = c
        g.blendMode = .plusLighter
        g.translateBy(x: p.x, y: p.y)
        g.scaleBy(x: 1, y: ry / rx)
        g.fill(Path(ellipseIn: CGRect(x: -rx, y: -rx, width: 2 * rx, height: 2 * rx)),
               with: .radialGradient(NightInk.fade(ink, opacity), center: .zero, startRadius: 0, endRadius: rx))
    }

    private func drawMoon(_ c: inout GraphicsContext) {
        let m = moon, r = moonRadius
        var halo = c
        halo.blendMode = .plusLighter
        for (k, o) in [(6, 0.13), (2.3, 0.26)] as [(CGFloat, Double)] {
            halo.fill(Path(ellipseIn: CGRect(x: m.x - r * k, y: m.y - r * k, width: 2 * r * k, height: 2 * r * k)),
                      with: .radialGradient(NightInk.fade(0xD9D6FF, o), center: m, startRadius: r * 0.7, endRadius: r * k))
        }
        let disc = Path(ellipseIn: CGRect(x: m.x - r, y: m.y - r, width: 2 * r, height: 2 * r))
        c.fill(disc, with: .radialGradient(Gradient(colors: [Color(hex: 0xFFFDF3), Color(hex: NightInk.moon), Color(hex: 0xE3D3A8)]),
                                           center: CGPoint(x: m.x - r * 0.3, y: m.y - r * 0.35), startRadius: 0, endRadius: r * 1.55))
        var inside = c
        inside.clip(to: disc)
        for (x, y, k) in [(-0.36, 0.12, 0.24), (0.3, -0.34, 0.17), (0.18, 0.44, 0.3), (-0.12, -0.5, 0.11), (0.62, 0.16, 0.13)] as [(CGFloat, CGFloat, CGFloat)] {
            inside.fill(Path(ellipseIn: CGRect(x: m.x + (x - k) * r, y: m.y + (y - k) * r, width: 2 * k * r, height: 2 * k * r)),
                        with: .color(Color(hex: 0xCDBB8C).opacity(0.42)))
        }
    }

    /// 远山：几个正弦叠出来的剪影，近的一层深
    private func drawHill(_ c: inout GraphicsContext, _ i: Int, _ color: Color) {
        let tall = horizon * (i == 0 ? 0.34 : 0.22), w = size.width
        var p = Path()
        p.move(to: CGPoint(x: 0, y: size.height))
        for x in stride(from: CGFloat(0), through: w + 6, by: 6) {
            let u = x / max(w, 1) * .pi * 2
            let k = i == 0 ? 0.52 + 0.3 * sin(u * 1.3 + 0.6) + 0.18 * sin(u * 3.1 + 2) : 0.5 + 0.28 * sin(u * 1.9 + 3.4) + 0.2 * sin(u * 4.3 + 1)
            p.addLine(to: CGPoint(x: x, y: horizon - tall * k))
        }
        p.addLine(to: CGPoint(x: w, y: size.height))
        p.closeSubpath()
        c.fill(p, with: .linearGradient(Gradient(colors: [color, color.opacity(0.2)]),
                                        startPoint: CGPoint(x: 0, y: horizon - tall), endPoint: CGPoint(x: 0, y: horizon + tall * 0.5)))
    }
}

extension NightInk {
    /// 从中间往外淡出去的光
    static func fade(_ ink: UInt32, _ opacity: Double) -> Gradient {
        let k = Color(hex: ink)
        return Gradient(stops: [.init(color: k.opacity(opacity), location: 0), .init(color: k.opacity(opacity * 0.42), location: 0.42),
                                .init(color: k.opacity(opacity * 0.1), location: 0.76), .init(color: k.opacity(0), location: 1)])
    }
}

/// 坡、碑、灯
struct CemeteryPainter {
    let layout: CemeteryLayout
    /// 指着的那一样：亮一些
    var focus: CemeteryLayout.Focus?

    private var compact: Bool { layout.compact }
    private var size: CGSize { layout.size }

    // MARK: 不动的

    /// 坡、碑、四处的记号
    func drawGround(_ c: inout GraphicsContext) {
        for s in layout.stones where !s.front { drawStone(&c, s) }
        drawSoil(&c)
        if !layout.mini { drawMarkLines(&c) }
        for s in layout.stones where s.front {   // 已经照先后排好，前一排的画在后面
            drawShade(&c, s)
            drawStone(&c, s)
            drawTuft(&c, s)
        }
        drawMarks(&c)
    }

    private func rimPath(from: CGFloat, to: CGFloat) -> Path {
        var p = Path()
        var x = from
        p.move(to: CGPoint(x: x, y: layout.ground(x)))
        while x < to {
            x = min(x + 1.5, to)
            p.addLine(to: CGPoint(x: x, y: layout.ground(x)))
        }
        return p
    }

    private func drawSoil(_ c: inout GraphicsContext) {
        let l = layout, right = size.width
        let known = min(max(l.knownX, l.lead), l.axisEnd)
        var body = rimPath(from: 0, to: right)
        body.addLine(to: CGPoint(x: right, y: size.height))
        body.addLine(to: CGPoint(x: 0, y: size.height))
        body.closeSubpath()
        c.fill(body, with: .linearGradient(Gradient(colors: [Color(hex: NightInk.soilTop), Color(hex: NightInk.soil)]),
                                           startPoint: CGPoint(x: 0, y: l.top), endPoint: CGPoint(x: 0, y: size.height)))
        let ink = GraphicsContext.Shading.linearGradient(NightInk.stops(NightInk.rim), startPoint: CGPoint(x: 0, y: l.top), endPoint: CGPoint(x: 0, y: l.base))
        let line = rimPath(from: 0, to: known)
        // 坡沿的光往坡里渗：一竖条一竖条地画，从坡沿往下淡出去；说得准的那一段以外很快没了
        let far = min(known + (l.mini ? 14 : compact ? 34 : 60), l.aside == nil ? right : l.groundEnd)
        var inside = c
        inside.blendMode = .plusLighter
        for x in stride(from: CGFloat(0), to: far, by: 2) {
            let y = l.ground(x + 1), color = NightInk.rimColor(Double((l.base - y) / (l.base - l.top)) * 100)
            let deep = min(l.mini ? 30 : compact ? 58 : 84, max(size.height - y, 1))
            let light = x < known ? 1 : Double(1 - (x - known) / max(far - known, 1))
            inside.fill(Path(CGRect(x: x, y: y, width: 2, height: deep)),
                        with: .linearGradient(Gradient(stops: [.init(color: color.opacity(0.4 * light), location: 0), .init(color: color.opacity(0.2 * light), location: 0.22),
                                                               .init(color: color.opacity(0.07 * light), location: 0.56), .init(color: color.opacity(0), location: 1)]),
                                              startPoint: CGPoint(x: x, y: y), endPoint: CGPoint(x: x, y: y + deep)))
        }
        // 右边那一小块地不在曲线上：坡沿只有一点月光
        if l.aside != nil {
            c.stroke(rimPath(from: l.axisEnd, to: right), with: .linearGradient(Gradient(colors: [.white.opacity(0), .white.opacity(0.3), .white.opacity(0.3)]),
                                                                                startPoint: CGPoint(x: l.axisEnd, y: 0), endPoint: CGPoint(x: right, y: 0)), style: StrokeStyle(lineWidth: 1))
        }
        // 坡沿：说得准的那一段亮着，再往右淡出去
        for (w, o) in (l.mini ? [(4, 0.2), (1.4, 1)] : [(8, 0.16), (4.5, 0.26), (2, 1)]) as [(CGFloat, Double)] {
            var k = c
            k.opacity = o
            k.stroke(line, with: ink, style: StrokeStyle(lineWidth: w, lineCap: .round, lineJoin: .round))
        }
        if known < right {
            let color = NightInk.rimColor(l.scene.drops.last?.pct ?? 100)
            c.stroke(rimPath(from: known, to: far), with: .linearGradient(Gradient(colors: [color, color.opacity(0)]), startPoint: CGPoint(x: known, y: 0), endPoint: CGPoint(x: far, y: 0)),
                     style: StrokeStyle(lineWidth: l.mini ? 1.4 : 2))
        }
        if !l.mini { drawGrass(&c, to: right) }
    }

    /// 坡沿上零星的草
    private func drawGrass(_ c: inout GraphicsContext, to right: CGFloat) {
        var dice = NightDice(7), x: CGFloat = 6
        while x < right - 4 {
            let y = layout.ground(x) + 1, h = dice.next(3, compact ? 5.5 : 8)
            var p = Path()
            for lean in [-0.5, 0.1, 0.6] as [CGFloat] {
                p.move(to: CGPoint(x: x + lean * 2, y: y))
                p.addQuadCurve(to: CGPoint(x: x + lean * h * 0.9, y: y - h * (1 - abs(lean) * 0.4)), control: CGPoint(x: x + lean * 2.4, y: y - h * 0.6))
            }
            let known = x <= layout.knownX
            c.stroke(p, with: .color(NightInk.rimColor(layout.scene.pct(at: layout.secs(at: x) ?? 0)).mix(with: Color(hex: NightInk.soil), by: known ? 0.42 : 0.86)),
                     style: StrokeStyle(lineWidth: 1, lineCap: .round))
            x += dice.next(9, compact ? 26 : 38)
        }
    }

    /// 坡前面的碑：脚下一片影子，和坡上的草
    private func drawShade(_ c: inout GraphicsContext, _ s: CemeteryLayout.StoneSpot) {
        let r = s.rect, rx = r.width * 0.8
        var k = c
        k.translateBy(x: r.midX + r.width * 0.1, y: r.maxY - 1)
        k.scaleBy(x: 1, y: 0.22)
        k.fill(Path(ellipseIn: CGRect(x: -rx, y: -rx, width: 2 * rx, height: 2 * rx)),
               with: .radialGradient(Gradient(colors: [Color(hex: 0x050818).opacity(0.75), Color(hex: 0x050818).opacity(0)]), center: .zero, startRadius: 0, endRadius: rx))
    }

    private func drawTuft(_ c: inout GraphicsContext, _ s: CemeteryLayout.StoneSpot) {
        guard !layout.mini else { return }
        let r = s.rect, h: CGFloat = compact ? 3.5 : 5.5
        var p = Path()
        for (u, lean) in [(0.06, -0.7), (0.2, 0.3), (0.78, -0.3), (0.96, 0.7)] as [(CGFloat, CGFloat)] {
            let x = r.minX + r.width * u
            p.move(to: CGPoint(x: x, y: r.maxY + 0.5))
            p.addQuadCurve(to: CGPoint(x: x + lean * h * 0.8, y: r.maxY - h), control: CGPoint(x: x, y: r.maxY - h * 0.6))
        }
        c.stroke(p, with: .color(NightInk.rimColor(layout.scene.pct(at: s.stone.secs ?? 0)).mix(with: Color(hex: NightInk.soil), by: s.stone.secs == nil ? 0.86 : 0.6)),
                 style: StrokeStyle(lineWidth: 1, lineCap: .round))
    }

    /// 48 小时、7 天、14 天、30 天：从坡沿往下一道细线
    private func drawMarkLines(_ c: inout GraphicsContext) {
        for (at, pct) in zip(CemeteryScene.marks, layout.scene.rates) {
            let x = layout.x(at), y = pct == nil ? layout.base : layout.ground(x)
            var p = Path()
            p.move(to: CGPoint(x: x, y: y))
            p.addLine(to: CGPoint(x: x, y: size.height))
            c.stroke(p, with: .linearGradient(Gradient(colors: [.white.opacity(0.34), .white.opacity(0.12)]), startPoint: CGPoint(x: x, y: y), endPoint: CGPoint(x: x, y: size.height)), lineWidth: 1)
        }
    }

    /// 同上，坡沿上的那个点
    private func drawMarks(_ c: inout GraphicsContext) {
        for (at, pct) in zip(CemeteryScene.marks, layout.scene.rates) {
            guard let pct else { continue }
            let x = layout.x(at), y = layout.ground(x)
            if layout.mini {
                c.fill(Path(ellipseIn: CGRect(x: x - 1.8, y: y - 1.8, width: 3.6, height: 3.6)), with: .color(.white))
                continue
            }
            let k: CGFloat = compact ? 3.5 : 4.5
            c.fill(Path(ellipseIn: CGRect(x: x - k * 2.6, y: y - k * 2.6, width: k * 5.2, height: k * 5.2)),
                   with: .radialGradient(Gradient(colors: [NightInk.rimColor(pct).opacity(0.6), .clear]), center: CGPoint(x: x, y: y), startRadius: 0, endRadius: k * 2.6))
            c.fill(Path(ellipseIn: CGRect(x: x - k - 1.5, y: y - k - 1.5, width: 2 * k + 3, height: 2 * k + 3)), with: .color(Color(hex: NightInk.soil)))
            c.fill(Path(ellipseIn: CGRect(x: x - k, y: y - k, width: 2 * k, height: 2 * k)), with: .color(NightInk.rimColor(pct)))
            c.fill(Path(ellipseIn: CGRect(x: x - k * 0.4, y: y - k * 0.4, width: k * 0.8, height: k * 0.8)), with: .color(.white.opacity(0.95)))
        }
    }

    // MARK: 碑

    static func slab(_ r: CGRect) -> Path {
        let a = r.width / 2, k = a * 0.94
        var p = Path()
        p.move(to: CGPoint(x: r.minX, y: r.maxY))
        p.addLine(to: CGPoint(x: r.minX, y: r.minY + k))
        p.addCurve(to: CGPoint(x: r.midX, y: r.minY), control1: CGPoint(x: r.minX, y: r.minY + k * 0.42), control2: CGPoint(x: r.midX - a * 0.56, y: r.minY))
        p.addCurve(to: CGPoint(x: r.maxX, y: r.minY + k), control1: CGPoint(x: r.midX + a * 0.56, y: r.minY), control2: CGPoint(x: r.maxX, y: r.minY + k * 0.42))
        p.addLine(to: CGPoint(x: r.maxX, y: r.maxY))
        p.closeSubpath()
        return p
    }

    /// 一块碑：月亮在右上方，右边那道厚度和顶沿亮，碑面暗一些；刻着用了多久，宽的还刻名字
    private func drawStone(_ c: inout GraphicsContext, _ s: CemeteryLayout.StoneSpot) {
        let r = s.rect, deep = max(r.width * 0.11, 2), blank = s.stone.secs == nil
        let on = focus == .stone(s.stone.id)
        var k = c
        // 每块歪一点点，不像一排机器压出来的
        var dice = NightDice(UInt64(truncatingIfNeeded: s.stone.id.utf8.reduce(17) { $0 &* 31 &+ Int($1) }))
        let lean = blank ? dice.next(-7, 7) : dice.next(-2.2, 2.2)
        k.translateBy(x: r.midX, y: r.maxY)
        k.rotate(by: .degrees(Double(lean)))
        k.translateBy(x: -r.midX, y: -r.maxY)
        if blank { k.opacity = 0.8 }
        if on {
            k.fill(Path(ellipseIn: r.insetBy(dx: -r.width * 0.7, dy: -r.height * 0.36)),
                   with: .radialGradient(NightInk.fade(NightInk.edge, 0.5), center: CGPoint(x: r.midX, y: r.midY), startRadius: 0, endRadius: r.height))
        }
        k.fill(Self.slab(r.offsetBy(dx: deep, dy: -deep * 0.35)), with: .linearGradient(Gradient(colors: [Color(hex: NightInk.edge), Color(hex: NightInk.edgeDark)]),
                                                                                        startPoint: CGPoint(x: r.maxX, y: r.minY), endPoint: CGPoint(x: r.maxX, y: r.maxY)))
        let face = Self.face(&k, r)
        let inset = r.width * 0.1
        k.stroke(Self.slab(CGRect(x: r.minX + inset, y: r.minY + inset, width: r.width - 2 * inset, height: r.height)), with: .color(Color(hex: NightInk.carve).opacity(0.24)), lineWidth: 1)
        if on { k.stroke(face, with: .color(.white.opacity(0.9)), lineWidth: 1.2) }
        if layout.mini {
            Self.line(&k, r, at: 0.42, 0.44, Color(hex: NightInk.carve))
        } else {
            Self.drawTier(&k, r, s.stone.tier)
            drawCarving(&k, s)
        }
        // 碑脚下的影子（埋进土里那一截）
        k.fill(face, with: .linearGradient(Gradient(stops: [.init(color: .clear, location: 0.8), .init(color: Color(hex: NightInk.soil).opacity(0.55), location: 1)]),
                                           startPoint: CGPoint(x: 0, y: r.minY), endPoint: CGPoint(x: 0, y: r.maxY)))
    }

    /// 碑面：石头，底下长着苔藓
    @discardableResult
    private static func face(_ c: inout GraphicsContext, _ r: CGRect) -> Path {
        let face = slab(r)
        c.fill(face, with: .linearGradient(Gradient(colors: [Color(hex: NightInk.stoneLight), Color(hex: NightInk.stoneDark)]),
                                           startPoint: CGPoint(x: r.maxX, y: r.minY), endPoint: CGPoint(x: r.minX, y: r.maxY)))
        c.fill(face, with: .linearGradient(Gradient(stops: [.init(color: .clear, location: 0.6), .init(color: Color(hex: NightInk.moss).opacity(0.5), location: 1)]),
                                           startPoint: CGPoint(x: 0, y: r.minY), endPoint: CGPoint(x: 0, y: r.maxY)))
        return face
    }

    /// 碑顶上套餐的记号，和界面上的徽标一样：圈、圆、菱形、四角星
    private static func drawTier(_ c: inout GraphicsContext, _ r: CGRect, _ tier: String) {
        let k = max(r.width * 0.085, 1.8), at = CGPoint(x: r.midX, y: r.minY + r.height * 0.2)
        let box = CGRect(x: at.x - k, y: at.y - k, width: 2 * k, height: 2 * k)
        switch tier {
        case "entry": c.stroke(Path(ellipseIn: box), with: .color(Color(hex: NightInk.carve).opacity(0.7)), lineWidth: max(k * 0.45, 1))
        case "standard": c.fill(Path(ellipseIn: box), with: .color(Color(hex: 0x1F6FE0)))
        case "advanced":
            var p = Path()
            p.addLines([CGPoint(x: at.x, y: at.y - k * 1.25), CGPoint(x: at.x + k * 1.1, y: at.y), CGPoint(x: at.x, y: at.y + k * 1.25), CGPoint(x: at.x - k * 1.1, y: at.y)])
            p.closeSubpath()
            c.fill(p, with: .color(Color(hex: 0x7A3FE0)))
        case "premium":
            let b = k * 1.5
            var p = Path()
            p.move(to: CGPoint(x: at.x, y: at.y - b))
            for (dx, dy, u, v) in [(1, 0, 1, -1), (0, 1, 1, 1), (-1, 0, -1, 1), (0, -1, -1, -1)] as [(CGFloat, CGFloat, CGFloat, CGFloat)] {
                p.addQuadCurve(to: CGPoint(x: at.x + dx * b, y: at.y + dy * b), control: CGPoint(x: at.x + u * b * 0.16, y: at.y + v * b * 0.16))
            }
            c.fill(p, with: .linearGradient(Gradient(colors: [Color(hex: 0x2A6CF0), Color(hex: 0x8A3FE8), Color(hex: 0xE0407E)]),
                                            startPoint: CGPoint(x: at.x - b, y: at.y - b), endPoint: CGPoint(x: at.x + b, y: at.y + b)))
        default: break
        }
    }

    /// 刻的字：放得下、不会被挡住才刻，不然刻两道线
    private func drawCarving(_ c: inout GraphicsContext, _ s: CemeteryLayout.StoneSpot) {
        let r = s.rect, ink = Color(hex: NightInk.carve)
        if s.stone.secs != nil, s.carved {
            let far = CGSize(width: 200, height: 40), room = r.width * 0.74, named = r.width >= 36   // 够宽的下面还刻名字
            func span(_ big: CGFloat) -> GraphicsContext.ResolvedText {
                c.resolve(Text(s.stone.span).font(.system(size: big, weight: .bold, design: .rounded)).foregroundStyle(ink.opacity(0.92)))
            }
            // 用了几天：字跟着碑的大小，不碰里面那圈细线；缩到 6.5 以下就看不清了，不写
            var big = min(r.width * (named ? 0.32 : 0.37), 13)
            big *= min(1, room / max(span(big).measure(in: far).width, 1))
            if big >= 6.5 {
                c.draw(span(big), at: CGPoint(x: r.midX, y: r.minY + r.height * 0.44), anchor: .center)
                guard named else { return Self.line(&c, r, at: 0.62, 0.34, ink) }
                let name = c.resolve(Text(Self.short(s.stone.name)).font(.system(size: 8, weight: .semibold)).foregroundStyle(ink.opacity(0.7)))
                if name.measure(in: far).width <= r.width * 0.84 { return c.draw(name, at: CGPoint(x: r.midX, y: r.minY + r.height * 0.65), anchor: .center) }
                return Self.line(&c, r, at: 0.62, 0.34, ink)
            }
        }
        Self.line(&c, r, at: 0.4, 0.42, ink)
        Self.line(&c, r, at: 0.54, 0.28, ink)
    }

    private static func line(_ c: inout GraphicsContext, _ r: CGRect, at y: CGFloat, _ w: CGFloat, _ ink: Color) {
        let h = max(r.height * 0.035, 1.2)
        c.fill(Path(roundedRect: CGRect(x: r.midX - r.width * w / 2, y: r.minY + r.height * y - h / 2, width: r.width * w, height: h), cornerRadius: h / 2), with: .color(ink.opacity(0.45)))
    }

    /// 碑上刻得下的名字：最多 9 个半角字宽（中文算两个）
    static func short(_ name: String) -> String {
        var out = "", w = 0
        for ch in name {
            w += ch.unicodeScalars.allSatisfy { $0.value < 0x2E80 } ? 1 : 2
            if w > 9 { return out + "…" }
            out.append(ch)
        }
        return out
    }

    // MARK: 单独一块碑、一盏灯

    enum Glyph { case stone, lantern, gone }

    /// 图例、列表里的小图：一块碑（带套餐的记号）、亮着的灯、灭了的灯
    static func drawGlyph(_ c: inout GraphicsContext, _ kind: Glyph, tier: String = "", size: CGSize) {
        let w = size.width, h = size.height
        switch kind {
        case .stone:
            let r = CGRect(x: w * 0.12, y: h * 0.1, width: w * 0.66, height: h * 0.86)
            c.fill(slab(r.offsetBy(dx: w * 0.1, dy: -h * 0.04)), with: .color(Color(hex: NightInk.edge)))
            face(&c, r)
            drawTier(&c, CGRect(x: r.minX, y: r.minY + r.height * 0.04, width: r.width * 1.05, height: r.height), tier)
            line(&c, r, at: tier.isEmpty ? 0.42 : 0.5, 0.5, Color(hex: NightInk.carve))
            line(&c, r, at: tier.isEmpty ? 0.58 : 0.66, 0.34, Color(hex: NightInk.carve))
        case .lantern, .gone:
            var k = c
            k.translateBy(x: w / 2, y: h / 2)
            if kind == .gone { k.opacity = 0.75 }
            paper(&k, min(w, h * 0.8) * 0.9, min(h, w * 1.25) * 0.9, gone: kind == .gone, on: false)
        }
    }

    // MARK: 会动的

    /// 光（这一层整个是加亮的，`.blendMode(.plusLighter)`）：雾、烛光、灯的光晕和照在坡上的一片、流星。`t` 是秒
    func drawGlow(_ c: inout GraphicsContext, t: Double, moving: Bool) {
        if layout.mini {
            for l in layout.lanterns where !l.lantern.gone { drawLanternGlow(&c, l, t: 0) }
            return
        }
        drawMist(&c, t: t)
        let light = dimmed
        for (i, k) in candles.enumerated() { drawCandleGlow(&c, k, t: t + Double(i) * 1.7, light: light) }
        for (i, l) in layout.lanterns.enumerated() where !l.lantern.gone { drawLanternGlow(&c, l, t: t + Double(i) * 2.3) }
        if moving { drawMeteor(&c, t: t) }
    }

    /// 蜡烛、灯
    func drawLights(_ c: inout GraphicsContext, t: Double) {
        for (i, k) in candles.enumerated() { drawCandle(&c, k, t: t + Double(i) * 1.7) }
        for (i, l) in layout.lanterns.enumerated() { drawLantern(&c, l, t: t + Double(i) * 2.3) }
    }

    /// 碑旁边的蜡烛（蜡烛脚的位置）：哪边空就放哪边；坡陡的、会立在别的碑面前的那一边不放，两边都不行就没有。碑多的时候隔几块一支
    private var candles: [CGPoint] {
        guard !layout.mini else { return [] }
        let k: CGFloat = compact ? 0.62 : 1
        let list = layout.stones.filter { $0.stone.secs != nil }, every = max((list.count + 8) / 9, 1)
        var out: [CGPoint] = []
        for (i, s) in list.enumerated() where i % every == 0 {
            let beside = list.filter { $0.row == s.row }
            let left = s.rect.minX - (beside.map(\.rect.maxX).filter { $0 < s.rect.midX }.max() ?? 0)
            let right = (beside.map(\.rect.minX).filter { $0 > s.rect.midX }.min() ?? layout.axisEnd + 30) - s.rect.maxX
            let after = s.rect.maxX + 8 * k, before = s.rect.minX - 5 * k
            for x in right >= left ? [after, before] : [before, after] {
                let foot = CGPoint(x: x, y: s.front ? s.rect.maxY : layout.ground(x) + 1.5)
                let taken = CGRect(x: x - 2 * k, y: foot.y - 14 * k, width: 4 * k, height: 14 * k)
                if abs(layout.ground(x + 4) - layout.ground(x - 4)) > 7 || list.contains(where: { $0.stone.id != s.stone.id && $0.body.intersects(taken) }) { continue }
                out.append(foot)
                break
            }
        }
        return out
    }

    /// 碑多、挤在一起的时候烛光弱一些，不然糊成一片
    private var dimmed: Double { min(1, (9 / Double(max(layout.stones.count, 1))).squareRoot()) }

    private func beat(_ t: Double) -> CGFloat { 1 + 0.1 * CGFloat(sin(t * 7.1) + sin(t * 11.7 + 2)) / 2 }

    private func drawCandleGlow(_ c: inout GraphicsContext, _ at: CGPoint, t: Double, light: Double) {
        let k: CGFloat = compact ? 0.62 : 1
        let halo = 24 * k * beat(t), y = at.y - 8 * k
        c.fill(Path(ellipseIn: CGRect(x: at.x - halo, y: y - halo, width: 2 * halo, height: 2 * halo)),
               with: .radialGradient(NightInk.fade(NightInk.glow, 0.55 * light), center: CGPoint(x: at.x, y: y), startRadius: 0, endRadius: halo))
    }

    private func drawCandle(_ c: inout GraphicsContext, _ at: CGPoint, t: Double) {
        let k: CGFloat = compact ? 0.62 : 1
        let x = at.x, foot = at.y
        let sway = CGFloat(sin(t * 5.1) * 0.5 + sin(t * 8.3 + 1) * 0.3)
        let tip = CGPoint(x: x + sway * k, y: foot - 13.5 * k * beat(t)), wick = CGPoint(x: x, y: foot - 6 * k)
        c.fill(Path(roundedRect: CGRect(x: x - 1.7 * k, y: foot - 6 * k, width: 3.4 * k, height: 7 * k), cornerRadius: 1 * k), with: .color(Color(hex: 0xF2E3C2)))
        var f = Path()
        f.move(to: tip)
        f.addCurve(to: CGPoint(x: x, y: wick.y + 0.6 * k), control1: CGPoint(x: x + 2.9 * k, y: tip.y + 4.2 * k), control2: CGPoint(x: x + 2.4 * k, y: wick.y + 0.6 * k))
        f.addCurve(to: tip, control1: CGPoint(x: x - 2.4 * k, y: wick.y + 0.6 * k), control2: CGPoint(x: x - 2.9 * k, y: tip.y + 4.2 * k))
        c.fill(f, with: .linearGradient(Gradient(colors: [Color(hex: NightInk.glow), Color(hex: 0xFFF3C4)]), startPoint: tip, endPoint: wick))
    }

    /// 灯这一刻飘到哪儿
    private func float(_ l: CemeteryLayout.LanternSpot, _ t: Double) -> CGPoint {
        CGPoint(x: l.center.x + CGFloat(sin(t * 0.45)) * 1.6, y: l.center.y + CGFloat(sin(t * 0.9)) * (compact ? 1.6 : 2.8))
    }

    private func drawLanternGlow(_ c: inout GraphicsContext, _ l: CemeteryLayout.LanternSpot, t: Double) {
        let on = focus == .lantern(l.lantern.id), p = float(l, t), h = l.size.height
        // 照在坡上的一小片光，正好在它用了多久的那个位置
        let rx = l.size.width * 1.5
        var g = c
        g.translateBy(x: l.center.x, y: l.foot)
        g.scaleBy(x: 1, y: 0.26)
        g.fill(Path(ellipseIn: CGRect(x: -rx, y: -rx, width: 2 * rx, height: 2 * rx)), with: .radialGradient(NightInk.fade(NightInk.glow, 0.42), center: .zero, startRadius: 0, endRadius: rx))
        let halo = h * (on ? 2.6 : 2) * CGFloat(1 + 0.04 * sin(t * 3.1)), mid = CGPoint(x: p.x, y: p.y + h * 0.16)
        c.fill(Path(ellipseIn: CGRect(x: mid.x - halo, y: mid.y - halo, width: 2 * halo, height: 2 * halo)),
               with: .radialGradient(NightInk.fade(NightInk.glow, on ? 0.75 : 0.5), center: mid, startRadius: 0, endRadius: halo))
    }

    /// 一盏孔明灯：上宽下窄，底下的火把纸照亮；灭了的只剩灰影
    private func drawLantern(_ c: inout GraphicsContext, _ l: CemeteryLayout.LanternSpot, t: Double) {
        let gone = l.lantern.gone, on = focus == .lantern(l.lantern.id)
        let p = float(l, t), sway = Double(sin(t * 0.6 + 1)) * (gone ? 5 : 2.4), w = l.size.width, h = l.size.height
        var k = c
        k.translateBy(x: p.x, y: p.y)
        k.rotate(by: .degrees(sway))
        if gone { k.opacity = on ? 0.9 : 0.55 }
        Self.paper(&k, w, h, gone: gone, on: on)
    }

    /// 灯的纸罩子，中心在原点
    private static func paper(_ k: inout GraphicsContext, _ w: CGFloat, _ h: CGFloat, gone: Bool, on: Bool) {
        let top = -h / 2, low = h / 2, a = w / 2, b = w * 0.31
        var body = Path()
        body.move(to: CGPoint(x: -b, y: low))
        body.addCurve(to: CGPoint(x: -a, y: top + h * 0.3), control1: CGPoint(x: -b - w * 0.05, y: low - h * 0.3), control2: CGPoint(x: -a, y: top + h * 0.52))
        body.addCurve(to: CGPoint(x: 0, y: top), control1: CGPoint(x: -a, y: top + h * 0.08), control2: CGPoint(x: -a * 0.5, y: top))
        body.addCurve(to: CGPoint(x: a, y: top + h * 0.3), control1: CGPoint(x: a * 0.5, y: top), control2: CGPoint(x: a, y: top + h * 0.08))
        body.addCurve(to: CGPoint(x: b, y: low), control1: CGPoint(x: a, y: top + h * 0.52), control2: CGPoint(x: b + w * 0.05, y: low - h * 0.3))
        body.closeSubpath()
        if gone {
            k.fill(body, with: .linearGradient(Gradient(colors: [Color(hex: NightInk.ash), Color(hex: NightInk.ash).opacity(0.5)]), startPoint: CGPoint(x: 0, y: top), endPoint: CGPoint(x: 0, y: low)))
            k.stroke(body, with: .color(.white.opacity(0.4)), lineWidth: 0.7)
        } else {
            k.fill(body, with: .linearGradient(Gradient(colors: [Color(hex: NightInk.lanternTop), Color(hex: 0xFF9C48), Color(hex: NightInk.lanternLow)]),
                                               startPoint: CGPoint(x: 0, y: top), endPoint: CGPoint(x: 0, y: low)))
            k.fill(body, with: .radialGradient(NightInk.fade(0xFFF7D6, 0.95), center: CGPoint(x: 0, y: low - h * 0.14), startRadius: 0, endRadius: h * 0.52))
            if on { k.stroke(body, with: .color(.white.opacity(0.9)), lineWidth: 1.1) }
        }
        // 纸上两道竖褶、底下的圈
        var folds = Path()
        for s in [-1, 1] as [CGFloat] {
            folds.move(to: CGPoint(x: s * w * 0.1, y: top + h * 0.03))
            folds.addQuadCurve(to: CGPoint(x: s * w * 0.09, y: low), control: CGPoint(x: s * w * 0.24, y: top + h * 0.4))
        }
        k.stroke(folds, with: .color(Color(hex: gone ? 0x2A315A : 0xB4431C).opacity(0.36)), lineWidth: 0.7)
        k.fill(Path(roundedRect: CGRect(x: -b - 0.6, y: low - h * 0.045, width: 2 * b + 1.2, height: h * 0.09), cornerRadius: h * 0.045), with: .color(Color(hex: gone ? 0x3A4270 : 0x7A2F16)))
    }

    /// 贴着坡的几团雾，慢慢往一边飘
    private func drawMist(_ c: inout GraphicsContext, t: Double) {
        let w = size.width
        for (i, m) in ([(0.18, 0.3, 26, 0.16), (0.52, 0.34, 34, 0.2), (0.84, 0.32, 30, 0.22)] as [(CGFloat, CGFloat, CGFloat, Double)]).enumerated() {
            let x = w * m.0 + CGFloat(sin(t * 0.11 + Double(i) * 2)) * w * 0.07
            let y = layout.ground(min(max(x, 0), layout.groundEnd)) - (compact ? 4 : 8)
            let rx = w * m.1 * 0.62
            var g = c
            g.translateBy(x: x, y: y)
            g.scaleBy(x: 1, y: m.2 * (compact ? 0.6 : 1) / rx)
            g.fill(Path(ellipseIn: CGRect(x: -rx, y: -rx, width: 2 * rx, height: 2 * rx)), with: .radialGradient(NightInk.fade(NightInk.mist, m.3), center: .zero, startRadius: 0, endRadius: rx))
        }
    }

    /// 11 秒一颗流星，走 0.9 秒
    private func drawMeteor(_ c: inout GraphicsContext, t: Double) {
        let round = (t / 11).rounded(.down), u = (t - round * 11) / 0.9
        guard u < 1 else { return }
        var dice = NightDice(UInt64(truncatingIfNeeded: Int(round)) &+ 3)
        let from = CGPoint(x: size.width * dice.next(0.3, 0.8), y: dice.next(2, 22)), run = size.width * (compact ? 0.3 : 0.2)
        let head = CGPoint(x: from.x - run * CGFloat(u), y: from.y + run * 0.42 * CGFloat(u)), long = run * 0.34 * CGFloat(sin(.pi * u))
        var p = Path()
        p.move(to: head)
        p.addLine(to: CGPoint(x: head.x + long, y: head.y - long * 0.42))
        c.stroke(p, with: .linearGradient(Gradient(colors: [.white.opacity(0.9 * sin(.pi * u)), .white.opacity(0)]), startPoint: head, endPoint: CGPoint(x: head.x + long, y: head.y - long * 0.42)),
                 style: StrokeStyle(lineWidth: 1.4, lineCap: .round))
    }
}
