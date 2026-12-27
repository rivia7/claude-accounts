import SwiftUI

// 总览里一个账号的插画怎么画（Canvas 画的，没有图片资源）：桌子、显示器、椅子、坐着的人（身子是账号色，脸是账号的头像）。Mac App 和 iPhone App 共用这一份，
// 哪个账号画成什么样由两边的 DeskArt.swift 照状态定；Android 的 DeskArt.kt 照它画。设计空间 240×168，按宽度缩放。
// 显示器上演这个账号此刻在干什么。不动的是一张画；会动的（打字、滚动的代码、热气、zZ、汗、犯困时点头）各画成一张小图，怎么动写在 `DeskMotion`，交给 `LayerStage`。
// 没人、坐着陌生人的工位没有会动的。额度快用完（或者用完了、还开着）时在用、空闲的人犯困：头一点一点，打字的手跟着停，头顶一个快没电的电池在闪；
// 姿势还是原来的，一眼看得出在用还是空闲。家具一律中性灰（不带含义），账号色只用在人、地毯和屏幕上。套餐的档位不画进来：看卡片上的徽章。

/// 人的姿势
enum DeskPose {
    /// 没人：椅子推开，账号色的外套搭在椅背上（未登录、登录失效）
    case away
    /// 坐着一个陌生人（登录的不是这个账号）
    case stranger
    /// 趴在桌上睡觉（额度用完了）：弓着背，头枕在胳膊上
    case sleeping
    /// 扶着额头冒汗（线路、出口有问题）
    case sweating
    /// 前倾打字（在用）
    case typing
    /// 往后靠、端着杯子（空闲）
    case relaxed
}

/// 显示器上演的
enum DeskScreen: Equatable {
    case login(warn: Bool)
    case asleep
    case noSignal(severe: Bool)
    case standby
    /// 只有命令行
    case terminal
    /// 只有桌面 App
    case chat
    /// 两样都开着
    case split
}

/// 一个工位。`face` 是这个账号的头像，多大由这里定
struct DeskStage<Face: View & Equatable>: View {
    let painter: DeskPainter
    /// 让它动起来（看得见、系统没开「减少动态效果」）
    let animate: Bool
    /// 额度用完时显示器上写的：几点恢复
    let back: String?
    let face: (CGFloat) -> Face

    var body: some View {
        // 页面一滚，GeometryReader 里面每一帧都重来一遍：只在里面放一个视图、把宽度给它，宽度没变就到此为止
        GeometryReader { g in DeskBody(width: g.size.width, painter: painter, animate: animate, back: back, face: face) }
            .aspectRatio(DeskPainter.design.width / DeskPainter.design.height, contentMode: .fit)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

private struct DeskBody<Face: View & Equatable>: View {
    let width: CGFloat
    let painter: DeskPainter
    let animate: Bool
    let back: String?
    let face: (CGFloat) -> Face

    var body: some View {
        let s = width / DeskPainter.design.width, p = painter
        ZStack(alignment: .topLeading) {
            DeskStill(painter: p, width: width).equatable()
            if p.moves { LayerStage(art: DeskMotion(painter: p, face: p.drowsy ? face(p.headSize) : nil), running: animate) }
            faces(s)
            if let back {
                Text(back)
                    .font(.system(size: 8.5 * s, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                    .foregroundStyle(OfficePalette.moon)
                    .frame(width: (p.screenRect.width - 8) * s)
                    .position(x: p.screenRect.midX * s, y: (p.screenRect.midY + 9) * s)
            }
        }
    }

    /// 脸（账号的头像）；陌生人是灰色的问号，真主人的头像别在显示器角上；没人时别在外套上。犯困的跟着头动，画在 `DeskMotion` 里
    @ViewBuilder
    private func faces(_ s: CGFloat) -> some View {
        let p = painter
        switch p.pose {
        case .away:
            face(15 * s).position(x: (DeskPainter.coat.midX + p.chairShift) * s, y: (DeskPainter.coat.minY + 18) * s)
        case .stranger:
            ZStack {
                Circle().fill(p.palette.stranger)
                Text("?").font(.system(size: 15 * s, weight: .bold, design: .rounded)).foregroundStyle(.white)
            }
            .frame(width: 30 * s, height: 30 * s)
            .position(x: p.head.x * s, y: p.head.y * s)
            face(16 * s).position(x: (p.monitor.maxX - 3) * s, y: (p.monitor.minY + 3) * s)
        default:
            if !p.drowsy {
                face(p.headSize * s)
                    .rotationEffect(.degrees(p.pose == .sleeping ? -14 : 0))
                    .position(x: p.head.x * s, y: p.head.y * s)
            }
        }
    }
}

/// 不动的那一张
private struct DeskStill: View, Equatable {
    let painter: DeskPainter
    let width: CGFloat

    var body: some View {
        let s = width / DeskPainter.design.width
        Stamp(width: width, height: DeskPainter.design.height * s) { c, _ in
            c.scaleBy(x: s, y: s)
            painter.draw(&c)
        }
    }
}

/// 工位的配色。家具在浅色、深色下各一套中性灰；屏幕本来就是深色的，两种外观一样。
struct OfficePalette: Equatable {
    let deskTop, deskFront, drawer, chairBack, chairSeat, chairPole, frame, keyboard, mug, steam, zzz, sweat, pants, stranger: Color
    let dark: Bool

    static let moon = Color(hex: 0xB3C2DD)
    static let screenOff = Color(hex: 0x07090C)
    static let screenLogin = Color(hex: 0x1B2A44)
    static let screenStandby = Color(hex: 0x10151C)
    static let screenTerminal = Color(hex: 0x0D1319)
    static let screenChat = Color(hex: 0x161E29)
    static let screenNoSignal = Color(hex: 0x1C1517)
    static let codeGrey = Color(hex: 0x9AA7B8)

    init(_ scheme: ColorScheme) {
        dark = scheme == .dark
        if dark {
            deskTop = Color(hex: 0x77756F); deskFront = Color(hex: 0x615F5A); drawer = Color(hex: 0x4E4C48)
            chairBack = Color(hex: 0x8D96A3); chairSeat = Color(hex: 0x707A88); chairPole = Color(hex: 0xA3ADBB)
            frame = Color(hex: 0x2A2F37); keyboard = Color(hex: 0x9AA1AD); mug = Color(hex: 0xD9DBE0)
            steam = Color(hex: 0xE5E9F0).opacity(0.5); zzz = Color(hex: 0xB3C2DD); sweat = Color(hex: 0x9FB4C7); pants = Color(hex: 0x4B5260)
            stranger = Color(hex: 0x6E7580)
        } else {
            // 杯子、汗要比卡片的底色（Surface.tile）深出一截：浅色的杯子和底色几乎一样，热气就成了飘着的灰点
            deskTop = Color(hex: 0xD9D6D0); deskFront = Color(hex: 0xC4C0B8); drawer = Color(hex: 0xADA8A0)
            chairBack = Color(hex: 0x4B525C); chairSeat = Color(hex: 0x3A4048); chairPole = Color(hex: 0x6B7280)
            frame = Color(hex: 0x252A32); keyboard = Color(hex: 0x6B7280); mug = Color(hex: 0xBFC4CC)
            steam = Color(hex: 0x6B7280).opacity(0.55); zzz = Color(hex: 0x5C6B86); sweat = Color(hex: 0x6F8FB0); pants = Color(hex: 0x3A4048)
            stranger = Color(hex: 0x8B929C)
        }
    }
}

/// 画一个工位
struct DeskPainter: Equatable {
    static let design = CGSize(width: 240, height: 168)

    let pose: DeskPose
    let screen: DeskScreen
    let accent: Color
    let palette: OfficePalette
    /// 外包（第三方 API 账号）：桌上是笔记本，不是显示器
    let laptop: Bool
    /// 犯困（只在打字、往后靠这两个姿势时是 true）
    let drowsy: Bool

    /// 有没有会动的
    var moves: Bool { pose != .away && pose != .stranger }

    // MARK: 几何（设计空间 240×168，y 向下）

    static let coat = CGRect(x: 186, y: 50, width: 32, height: 50)
    fileprivate static let codeWidths: [CGFloat] = [0.62, 0.40, 0.78, 0.30, 0.55, 0.70, 0.45, 0.36, 0.66, 0.50, 0.28, 0.58]

    /// 没人时椅子往后推一点
    var chairShift: CGFloat { pose == .away ? 14 : 0 }

    var monitor: CGRect { laptop ? CGRect(x: 52, y: 58, width: 62, height: 44) : CGRect(x: 30, y: 34, width: 90, height: 62) }
    var screenRect: CGRect { monitor.insetBy(dx: laptop ? 3 : 4, dy: laptop ? 3 : 4) }

    var hip: CGPoint { CGPoint(x: pose == .relaxed ? 193 : 190, y: 104) }

    var shoulder: CGPoint {
        switch pose {
        case .typing, .stranger: return CGPoint(x: 179, y: 68)
        case .relaxed: return CGPoint(x: 197, y: 67)
        case .sleeping: return CGPoint(x: 160, y: 86)
        case .sweating: return CGPoint(x: 186, y: 67)
        case .away: return .zero
        }
    }

    var head: CGPoint {
        switch pose {
        case .typing, .stranger: return CGPoint(x: 171, y: 46)
        case .relaxed: return CGPoint(x: 194, y: 44)
        case .sleeping: return CGPoint(x: 142, y: 94)
        case .sweating: return CGPoint(x: 184, y: 45)
        case .away: return .zero
        }
    }

    var headSize: CGFloat { pose == .sleeping ? 26 : 30 }

    /// 打一个盹（头一点一点的一个来回）几秒
    fileprivate static let nap = 3.6

    /// 犯困时头往下垂了多少（0…1），`u` 是走到一个来回的哪儿：前一半醒着，然后慢慢垂下去、一下子抬起来（打了个盹又惊醒）。
    /// 不动的时候（`SineWave.still`）停在垂到大半：也看得出在犯困
    fileprivate static func nod(_ u: Double) -> Double {
        let u = (u + 0.6).truncatingRemainder(dividingBy: 1)
        switch u {
        case ..<0.5: return 0
        case ..<0.8: let x = (u - 0.5) / 0.3; return x * x * (3 - 2 * x)
        case ..<0.86: return 1 - (u - 0.8) / 0.06
        default: return 0
        }
    }

    /// 趴着时身子从胯弯过弓起来的背、低下去接到头上（二次曲线的控制点）；别的姿势身子是直的。
    /// 身子要是直着往上伸，头落在它前下方，看着像头掉在了桌上
    var back: CGPoint? { pose == .sleeping ? CGPoint(x: 178, y: 78) : nil }

    /// 手臂：从肩到手（elbow 是二次曲线的控制点）
    fileprivate var arm: (from: CGPoint, elbow: CGPoint, hand: CGPoint)? {
        switch pose {
        case .typing, .stranger:
            return (CGPoint(x: 177, y: 74), CGPoint(x: 158, y: 102), CGPoint(x: 128, y: 102))
        case .relaxed:
            return (CGPoint(x: 195, y: 74), CGPoint(x: 182, y: 104), CGPoint(x: 160, y: 100))
        case .sleeping:
            return (CGPoint(x: 162, y: 100), CGPoint(x: 152, y: 108), CGPoint(x: 122, y: 104))
        case .sweating:
            return (CGPoint(x: 182, y: 74), CGPoint(x: 160, y: 74), CGPoint(x: 170, y: 51))
        case .away:
            return nil
        }
    }

    /// 手会动：打字的、犯困时端着杯子的
    fileprivate var armMoves: Bool { pose == .typing || pose == .relaxed && drowsy }

    fileprivate func rr(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat) -> Path {
        Path(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerRadius: r, style: .continuous)
    }

    private var armColor: Color { accent.mix(with: .black, by: 0.2) }

    // MARK: 画

    /// 不动的那些：会动的位置空着
    func draw(_ c: inout GraphicsContext) {
        // 地毯
        c.fill(Path(ellipseIn: CGRect(x: 54, y: 143, width: 180, height: 15)), with: .color(accent.opacity(palette.dark ? 0.26 : 0.15)))
        drawChairBack(&c)
        if pose != .away { drawBody(&c) }
        drawChairSeat(&c)
        if pose != .away { drawLegs(&c) }
        if pose == .away { drawCoat(&c) }
        drawDesk(&c)
        drawMonitor(&c)
        drawKeyboardAndMug(&c)
        if !armMoves { drawArm(&c) }
        if drowsy { drawLowBattery(&c) }
    }

    fileprivate func drawArm(_ c: inout GraphicsContext) {
        guard let a = arm else { return }
        var p = Path()
        p.move(to: a.from)
        p.addQuadCurve(to: a.hand, control: a.elbow)
        c.stroke(p, with: .color(pose == .stranger ? palette.stranger.mix(with: .black, by: 0.2) : armColor),
                 style: StrokeStyle(lineWidth: 7, lineCap: .round))
    }

    private func drawChairBack(_ c: inout GraphicsContext) {
        c.fill(rr(182 + chairShift, 46, 32, 58, 12), with: .color(palette.chairBack))
    }

    private func drawChairSeat(_ c: inout GraphicsContext) {
        let dx = chairShift
        c.fill(rr(166 + dx, 102, 50, 8, 4), with: .color(palette.chairSeat))
        c.fill(rr(189 + dx, 110, 4, 27, 1), with: .color(palette.chairPole))
        var base = Path()
        base.move(to: CGPoint(x: 172 + dx, y: 139))
        base.addLine(to: CGPoint(x: 210 + dx, y: 139))
        c.stroke(base, with: .color(palette.chairPole), style: StrokeStyle(lineWidth: 3.5, lineCap: .round))
        for x in [174.0, 191.0, 208.0] {
            c.fill(Path(ellipseIn: CGRect(x: x + dx - 3, y: 140, width: 6, height: 6)), with: .color(palette.chairSeat))
        }
    }

    private func drawBody(_ c: inout GraphicsContext) {
        var torso = Path()
        torso.move(to: hip)
        if let b = back { torso.addQuadCurve(to: shoulder, control: b) } else { torso.addLine(to: shoulder) }
        let color = pose == .stranger ? palette.stranger : accent
        c.stroke(torso, with: .color(color), style: StrokeStyle(lineWidth: 26, lineCap: .round))
    }

    private func drawLegs(_ c: inout GraphicsContext) {
        var leg = Path()
        leg.move(to: CGPoint(x: hip.x - 2, y: 106))
        leg.addLine(to: CGPoint(x: 164, y: 110))
        leg.addLine(to: CGPoint(x: 163, y: 135))
        c.stroke(leg, with: .color(palette.pants), style: StrokeStyle(lineWidth: 9, lineCap: .round, lineJoin: .round))
    }

    private func drawCoat(_ c: inout GraphicsContext) {
        let r = Self.coat.offsetBy(dx: chairShift, dy: 0)
        c.fill(rr(r.minX, r.minY, r.width, r.height, 10), with: .color(accent))
        var lapel = Path()
        lapel.move(to: CGPoint(x: r.minX + 8, y: r.minY + 2))
        lapel.addLine(to: CGPoint(x: r.midX, y: r.minY + 16))
        lapel.addLine(to: CGPoint(x: r.maxX - 8, y: r.minY + 2))
        c.stroke(lapel, with: .color(accent.mix(with: .black, by: 0.3)), style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))
    }

    private func drawDesk(_ c: inout GraphicsContext) {
        c.fill(rr(20, 116, 142, 34, 3), with: .color(palette.deskFront))
        c.fill(rr(12, 108, 158, 8, 3), with: .color(palette.deskTop))
        // 抽屉
        c.stroke(rr(116, 121, 40, 12, 2), with: .color(palette.drawer), lineWidth: 1)
        c.stroke(rr(116, 136, 40, 11, 2), with: .color(palette.drawer), lineWidth: 1)
        for y in [127.0, 141.5] {
            c.fill(rr(131, y - 1, 10, 2, 1), with: .color(palette.drawer))
        }
    }

    private func drawMonitor(_ c: inout GraphicsContext) {
        let m = monitor
        if laptop {
            // 笔记本：屏幕 + 薄薄的底座
            c.fill(rr(m.minX, m.minY, m.width, m.height, 4), with: .color(palette.frame))
            c.fill(rr(m.minX - 7, 102, m.width + 14, 6, 2), with: .color(palette.keyboard.opacity(0.9)))
        } else {
            c.fill(rr(m.minX, m.minY, m.width, m.height, 7), with: .color(palette.frame))
            if palette.dark { c.stroke(rr(m.minX, m.minY, m.width, m.height, 7), with: .color(.white.opacity(0.3)), lineWidth: 0.6) }
            c.fill(rr(m.midX - 4, m.maxY, 8, 8, 1), with: .color(palette.frame))
            c.fill(rr(m.midX - 19, m.maxY + 8, 38, 4, 2), with: .color(palette.frame))
        }
        let r = screenRect
        let shape = rr(r.minX, r.minY, r.width, r.height, laptop ? 2 : 4)
        var sc = c
        sc.clip(to: shape)
        switch screen {
        case .login(let warn):
            sc.fill(shape, with: .color(OfficePalette.screenLogin))
            drawLock(&sc, center: CGPoint(x: r.midX, y: r.midY), color: warn ? .orange : .white.opacity(0.9))
        case .asleep:
            sc.fill(shape, with: .color(OfficePalette.screenOff))
            var moon = Path(ellipseIn: CGRect(x: r.midX - 6, y: r.minY + 7, width: 12, height: 12))
            moon.addEllipse(in: CGRect(x: r.midX - 2, y: r.minY + 4.5, width: 12, height: 12))
            sc.fill(moon, with: .color(OfficePalette.moon), style: FillStyle(eoFill: true))
        case .noSignal(let severe):
            sc.fill(shape, with: .color(OfficePalette.screenNoSignal))
            drawWarning(&sc, center: CGPoint(x: r.midX, y: r.midY), color: severe ? .red : .orange)
        case .standby:
            sc.fill(shape, with: .color(OfficePalette.screenStandby))
            drawPower(&sc, center: CGPoint(x: r.midX, y: r.midY))
        case .terminal:
            sc.fill(shape, with: .color(OfficePalette.screenTerminal))
        case .chat:
            sc.fill(shape, with: .color(OfficePalette.screenChat))
            drawChat(&sc, in: r)
        case .split:
            let (left, right) = halves
            sc.fill(Path(left), with: .color(OfficePalette.screenTerminal))
            sc.fill(Path(right), with: .color(OfficePalette.screenChat))
            var rc = sc
            rc.clip(to: Path(right))
            drawChat(&rc, in: right)
            var div = Path()
            div.move(to: CGPoint(x: r.midX, y: r.minY))
            div.addLine(to: CGPoint(x: r.midX, y: r.maxY))
            sc.stroke(div, with: .color(.white.opacity(0.12)), lineWidth: 0.8)
        }
    }

    private func drawKeyboardAndMug(_ c: inout GraphicsContext) {
        if !laptop { c.fill(rr(98, 103, 44, 5, 2), with: .color(palette.keyboard)) }
        // 趴着时杯子在头底下，露出的一截夹在头和身子中间：不画
        if pose == .sleeping { return }
        c.fill(rr(148, 96, 12, 12, 2.5), with: .color(palette.mug))
        var handle = Path()
        handle.addArc(center: CGPoint(x: 160, y: 102), radius: 3.5, startAngle: .degrees(-80), endAngle: .degrees(80), clockwise: false)
        c.stroke(handle, with: .color(palette.mug), lineWidth: 1.8)
    }

    // MARK: 屏幕里

    /// 两样都开着时：左半边是终端，右半边是聊天
    fileprivate var halves: (CGRect, CGRect) {
        let r = screenRect
        return (CGRect(x: r.minX, y: r.minY, width: r.width / 2, height: r.height), CGRect(x: r.midX, y: r.minY, width: r.width / 2, height: r.height))
    }

    /// 聊天：对方的灰气泡、自己的账号色气泡，对方正在输入的那个气泡（三个点在 `DeskMotion`）
    private func drawChat(_ c: inout GraphicsContext, in r: CGRect) {
        let h: CGFloat = 9
        c.fill(rr(r.minX + 5, r.minY + 6, r.width * 0.5, h, 4.5), with: .color(OfficePalette.codeGrey.opacity(0.55)))
        c.fill(rr(r.maxX - 5 - r.width * 0.56, r.minY + 19, r.width * 0.56, h, 4.5), with: .color(accent.opacity(0.9)))
        if let t = Self.typing(in: r) { c.fill(rr(t.minX, t.minY, t.width, t.height, 4.5), with: .color(OfficePalette.codeGrey.opacity(0.55))) }
    }

    /// 对方正在输入的气泡在哪儿；屏幕矮（笔记本）放不下的没有
    fileprivate static func typing(in r: CGRect) -> CGRect? {
        let t = CGRect(x: r.minX + 5, y: r.minY + 32, width: 22, height: 9)
        return t.maxY < r.maxY ? t : nil
    }

    private func drawLock(_ c: inout GraphicsContext, center p: CGPoint, color: Color) {
        c.fill(rr(p.x - 7, p.y - 1, 14, 10, 2), with: .color(color))
        var shackle = Path()
        shackle.addArc(center: CGPoint(x: p.x, y: p.y - 1), radius: 4.5, startAngle: .degrees(180), endAngle: .degrees(0), clockwise: false)
        c.stroke(shackle, with: .color(color), lineWidth: 2)
    }

    private func drawWarning(_ c: inout GraphicsContext, center p: CGPoint, color: Color) {
        var tri = Path()
        tri.move(to: CGPoint(x: p.x, y: p.y - 9))
        tri.addLine(to: CGPoint(x: p.x + 9.5, y: p.y + 7))
        tri.addLine(to: CGPoint(x: p.x - 9.5, y: p.y + 7))
        tri.closeSubpath()
        c.stroke(tri, with: .color(color), style: StrokeStyle(lineWidth: 2, lineJoin: .round))
        c.fill(rr(p.x - 1, p.y - 4, 2, 6, 1), with: .color(color))
        c.fill(Path(ellipseIn: CGRect(x: p.x - 1.2, y: p.y + 3, width: 2.4, height: 2.4)), with: .color(color))
    }

    private func drawPower(_ c: inout GraphicsContext, center p: CGPoint) {
        var ring = Path()
        ring.addArc(center: p, radius: 6.5, startAngle: .degrees(-60), endAngle: .degrees(240), clockwise: false)
        c.stroke(ring, with: .color(accent.opacity(0.85)), style: StrokeStyle(lineWidth: 1.8, lineCap: .round))
        var line = Path()
        line.move(to: CGPoint(x: p.x, y: p.y - 8))
        line.addLine(to: CGPoint(x: p.x, y: p.y - 2))
        c.stroke(line, with: .color(accent.opacity(0.85)), style: StrokeStyle(lineWidth: 1.8, lineCap: .round))
    }

    /// 犯困：头顶一个快没电的电池（橙色），不跟着头动，好认。剩下的那一格在 `DeskMotion` 里闪
    private func drawLowBattery(_ c: inout GraphicsContext) {
        let b = battery
        c.stroke(rr(b.minX, b.minY, b.width, b.height, 3), with: .color(.orange), lineWidth: 1.5)
        c.fill(rr(b.maxX + 1, b.midY - 2.25, 2, 4.5, 1), with: .color(.orange))   // 正极
    }

    fileprivate var battery: CGRect { CGRect(x: head.x - 11.5, y: head.y - headSize / 2 - 17, width: 20, height: 10) }
}

/// 会动的几样，坐标是设计空间的。`face`：犯困的人的脸，跟着头一点一点（没犯困的脸不动，不在这里）
struct DeskMotion<Face: View & Equatable>: StageArt {
    let painter: DeskPainter
    let face: Face?

    var span: CGFloat? { DeskPainter.design.width }

    func build(_ stage: StageBuilder) {
        let p = painter
        switch p.screen {
        case .terminal: code(stage, p.screenRect)
        case .chat: typing(stage, p.screenRect)
        case .split:
            code(stage, p.halves.0)
            typing(stage, p.halves.1)
        default: break
        }
        if p.armMoves { arm(stage) }
        switch p.pose {
        // 只有端着杯子（空闲）时冒热气：打字时小臂压着杯口，热气像是从胳膊上冒出来的
        case .relaxed: steam(stage)
        case .sleeping: zzz(stage)
        case .sweating: sweat(stage)
        default: break
        }
        if p.drowsy { nap(stage) }
    }
}

@MainActor private extension DeskMotion {
    /// 滚动的代码：账号色和灰色的行，每秒往上 12，12 行一轮；左下角的光标半秒亮、半秒灭
    func code(_ stage: StageBuilder, _ r: CGRect) {
        let p = painter, row: CGFloat = 7, widths = DeskPainter.codeWidths, turn = CGFloat(widths.count) * row
        let view = stage.window(r), size = CGSize(width: r.width, height: turn + r.height)
        let lines = stage.put(stage.render(size) { c in
            for i in 0..<Int(size.height / row) {
                let indent: CGFloat = i % 4 == 2 ? 6 : 0
                c.fill(p.rr(5 + indent, 5 + CGFloat(i) * row, (r.width - 12 - indent) * widths[i % widths.count], 3, 1.5),
                       with: .color(i % 3 == 0 ? p.accent.opacity(0.95) : OfficePalette.codeGrey.opacity(0.8)))
            }
        }, size: size, at: .zero, pin: .zero, into: view)
        stage.cycle(lines, "position.y", secs: Double(turn) / 12, steps: 1) { -turn * CGFloat($0) }
        let box = CGSize(width: 4, height: 4)
        blink(stage, stage.put(stage.render(box) { $0.fill(p.rr(0, 0, 4, 4, 0.5), with: .color(p.accent)) }, size: box, at: CGPoint(x: 7, y: r.height - 6), into: view), secs: 1)
    }

    /// 前一半亮着，后一半灭
    func blink(_ stage: StageBuilder, _ layer: CALayer, secs: Double) {
        stage.cycle(layer, "opacity", secs: secs, jumps: true, [(0, 1.0), (0.5, 0.0), (1, 0.0)])
    }

    /// 聊天里对方正在输入的三个点：一个接一个亮
    func typing(_ stage: StageBuilder, _ r: CGRect) {
        guard let box = DeskPainter.typing(in: r) else { return }
        for k in 0..<3 {
            let dot = dot(stage, "desk dot", 1.25, .white)
            dot.position = CGPoint(x: box.minX + 6.25 + CGFloat(k) * 5, y: box.midY)
            stage.cycle(dot, "opacity", secs: 2 / 3, late: -Double(k) * 2 / 9, steps: 16) { 0.3 + 0.7 * max(0, sin(2 * .pi * $0)) }
        }
    }

    func dot(_ stage: StageBuilder, _ key: String, _ r: CGFloat, _ ink: Color) -> CALayer {
        let size = CGSize(width: 2 * r + 2, height: 2 * r + 2)
        return stage.put(stage.sprite(key, size) { $0.fill(Path(ellipseIn: CGRect(x: 1, y: 1, width: 2 * r, height: 2 * r)), with: .color(ink)) }, size: size, at: .zero)
    }

    /// 打字：手一上一下；犯困时头垂下去手就停下，端着杯子的跟着往下沉一点。肩膀不动，整条胳膊跟着拉长、缩短一点点
    func arm(_ stage: StageBuilder) {
        guard let a = painter.arm else { return }
        let box = CGRect(x: a.hand.x - 5, y: a.from.y - 5, width: a.from.x - a.hand.x + 10, height: max(a.hand.y, a.elbow.y) - a.from.y + 10), long = a.hand.y - a.from.y
        let arm = stage.put(stage.render(box.size) { c in
            c.translateBy(x: -box.minX, y: -box.minY)
            painter.drawArm(&c)
        }, size: box.size, at: a.from, pin: CGPoint(x: (a.from.x - box.minX) / box.width, y: (a.from.y - box.minY) / box.height))
        if painter.pose == .relaxed {
            stage.cycle(arm, "transform.scale.y", secs: DeskPainter.nap, steps: 90) { 1 + 2.5 / long * DeskPainter.nod($0) }
        } else if painter.drowsy {
            stage.cycle(arm, "transform.scale.y", secs: DeskPainter.nap, steps: 110) { 1 + 1.4 / long * sin(2 * .pi * 11 * $0) * (1 - DeskPainter.nod($0)) }
        } else {
            stage.swing(arm, "transform.scale.y", SineWave(mid: 1, size: 1.4 / long, speed: 6 * .pi))
        }
    }

    func steam(_ stage: StageBuilder) {
        for k in 0..<3 {
            let puff = dot(stage, "desk steam", 2.8, painter.palette.steam), late = 0.8 * Double(k)
            stage.cycle(puff, "position", secs: 2.4, late: late, steps: 16) { CGPoint(x: 154 + 2.5 * sin(2 * .pi * $0 + Double(k)), y: 93 - 14 * $0) }
            stage.cycle(puff, "transform.scale", secs: 2.4, late: late, steps: 1) { (1.6 + 1.2 * $0) / 2.8 }
            stage.cycle(puff, "opacity", secs: 2.4, late: late, steps: 1) { 1 - $0 }
        }
    }

    /// zZ：从头顶飘上去，越飘越大
    func zzz(_ stage: StageBuilder) {
        let most: CGFloat = 5.5, box = CGSize(width: most + 3, height: most + 3), ink = painter.palette.zzz
        for k in 0..<3 {
            let z = stage.put(stage.sprite("desk z", box) { c in
                var z = Path()
                z.addLines([CGPoint(x: 1.5, y: 1.5), CGPoint(x: 1.5 + most, y: 1.5), CGPoint(x: 1.5, y: 1.5 + most), CGPoint(x: 1.5 + most, y: 1.5 + most)])
                c.stroke(z, with: .color(ink), style: StrokeStyle(lineWidth: 1.9, lineCap: .round, lineJoin: .round))   // 飘到一半（最清楚的时候）正好 1.5
            }, size: box, at: .zero, pin: CGPoint(x: 1.5 / box.width, y: 1.5 / box.height))
            let late = 3.2 * Double(k) / 3
            stage.cycle(z, "position", secs: 3.2, late: late, steps: 1) { CGPoint(x: 138 + 8 * $0, y: 76 - 24 * $0) }
            stage.cycle(z, "transform.scale", secs: 3.2, late: late, steps: 1) { (0.6 + 0.5 * $0) / 1.1 }
            stage.cycle(z, "opacity", secs: 3.2, late: late, steps: 12) { sin(.pi * $0) }
        }
    }

    func sweat(_ stage: StageBuilder) {
        let box = CGSize(width: 8, height: 9), ink = painter.palette.sweat
        let drop = stage.put(stage.sprite("desk sweat", box) { c in
            var d = Path()
            d.move(to: CGPoint(x: 4, y: 1))
            d.addQuadCurve(to: CGPoint(x: 4, y: 8), control: CGPoint(x: 9, y: 8))
            d.addQuadCurve(to: CGPoint(x: 4, y: 1), control: CGPoint(x: -1, y: 8))
            c.fill(d, with: .color(ink))
        }, size: box, at: CGPoint(x: 202, y: 36), pin: CGPoint(x: 0.5, y: 5 / 9))
        stage.cycle(drop, "position.y", secs: 1.4, steps: 1) { 36 + 10 * $0 }
        stage.cycle(drop, "opacity", secs: 1.4, steps: 1) { 1 - $0 }
    }

    /// 犯困：电池剩下的那一格一闪一闪，头一点一点
    func nap(_ stage: StageBuilder) {
        let p = painter, cell = CGSize(width: 4, height: p.battery.height - 5)
        blink(stage, stage.put(stage.sprite("desk battery", cell) { $0.fill(p.rr(0, 0, cell.width, cell.height, 1), with: .color(.orange)) }, size: cell,
                               at: CGPoint(x: p.battery.minX + 2.5, y: p.battery.minY + 2.5), pin: .zero), secs: 1.2)
        guard let face else { return }
        let head = stage.put(stage.picture(face), size: CGSize(width: p.headSize, height: p.headSize), at: p.head)
        stage.cycle(head, "transform.rotation.z", secs: DeskPainter.nap, steps: 90) { -DeskPainter.nod($0) * .pi / 9 }
        stage.cycle(head, "position", secs: DeskPainter.nap, steps: 90) { CGPoint(x: p.head.x - 3 * DeskPainter.nod($0), y: p.head.y + 6.5 * DeskPainter.nod($0)) }
    }
}
