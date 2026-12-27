import SwiftUI

// 「Claude 墓碑」的夜景那张卡片，和对比用的小图。摆在哪儿见 CemeteryScene.swift，怎么画见 CemeteryArt.swift；这里把几层叠起来，写上字，管指着、点了哪一样。
// Mac App 和 iPhone App 共用这一份，字、字的大小、动不动由两边给；Android 的 CemeteryCard.kt 照它写。

/// 天空（不动的）
private struct NightSkyLayer: View, Equatable {
    let sky: NightSky

    var body: some View {
        Canvas { c, _ in sky.draw(&c) }
    }
}

/// 坡、碑、灯，和天上的星星：会动的几层都交给 `LayerStage`。指着的碑、灯亮一些：碑是盖上去的一小张，灯只重摆灯那两层，坡不用重画
private struct NightStage: View {
    let sky: NightSky
    let layout: CemeteryLayout
    let bands: NightBands
    let running: Bool
    let focus: Binding<CemeteryLayout.Focus?>

    private var stone: String? { if case .stone(let id)? = focus.wrappedValue { id } else { nil } }
    private var lantern: String? { if case .lantern(let id)? = focus.wrappedValue { id } else { nil } }

    var body: some View {
        let painter = CemeteryPainter(layout: layout)
        ZStack(alignment: .topLeading) {
            NightSkyLayer(sky: sky).equatable()
            LayerStage(art: NightStars(sky: sky), running: running)
            LayerStage(art: NightGround(painter: painter, foot: bands.foot), running: running, entrance: .unroll)
                .frame(height: bands.plot + bands.foot)
                .offset(y: bands.head)
            // 灯的光晕会伸到上面写字的那一段里：这几层铺满整张
            LayerStage(art: NightLitStone(painter: painter, lit: stone, down: bands.head), running: running)
            LayerStage(art: NightGlow(painter: painter, lit: lantern, down: bands.head), running: running, entrance: .fade).blendMode(.plusLighter)
            LayerStage(art: NightLights(painter: painter, lit: lantern, down: bands.head), running: running, entrance: .fade)
        }
        .allowsHitTesting(false)
    }
}

/// 说明框放在指着的那一样上面，放不下就放下面，左右不出卡片
private struct NightPointing: PlainLayout {
    let target: CGRect

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { proposal.replacingUnspecifiedDimensions() }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for s in subviews {
            let z = s.sizeThatFits(ProposedViewSize(width: b.width - 24, height: nil))
            let x = max(min(target.midX - z.width / 2, b.width - z.width - 12), 12)
            let above = target.minY - z.height - 10
            s.place(at: CGPoint(x: b.minX + x, y: b.minY + (above >= 8 ? above : target.maxY + 10)), proposal: ProposedViewSize(z))
        }
    }
}

/// 卡片的大小：占满给的宽，窄的（手机）矮一些
private struct NightFrame: PlainLayout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let w = proposal.replacingUnspecifiedDimensions(by: CGSize(width: 700, height: 0)).width
        return CGSize(width: w, height: NightBands(width: w).height)
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for s in subviews { s.place(at: b.origin, proposal: ProposedViewSize(b.size)) }
    }
}

/// 卡片里各段多高：上面写字的、画坡的、下面写字的
private struct NightBands {
    let compact: Bool
    let head: CGFloat
    let plot: CGFloat
    let foot: CGFloat
    var height: CGFloat { head + plot + foot }

    init(width: CGFloat) {
        compact = width < CemeteryLayout.narrow
        (head, plot, foot) = compact ? (62, 200, 74) : (74, 250, 84)
    }
}

/// 图上的字（两边的 `Texts` 给）
struct CemeteryWords {
    /// 四处的记号：(多久, 百分之几)
    let rates: [(String, String)]
    /// 那一排前面写的：「存活率」「用满」
    let rate: String
    let span: String
    /// 图例：碑、亮着的灯、灭了的灯（没有灭了的灯就不写）
    let stone: String
    let lantern: String
    let gone: String
    /// 读屏念的一整句
    let spoken: String
}

/// 夜景：左上角是 `head`（几个账号），中间是坡、碑、灯，下面一排是用满多久的各还剩多少，最下面是图例
struct CemeteryCard<Head: View>: View {
    let scene: CemeteryScene
    let words: CemeteryWords
    /// 让它动起来（看得见、没开「减少动态效果」）
    let motion: Bool
    /// 指着的那一样说什么：名字，下面几行；nil 不说
    let point: (CemeteryLayout.Focus) -> (title: String, lines: [String])?
    /// 点了一块碑、一盏灯
    let open: (CemeteryLayout.Focus) -> Void
    let head: Head
    /// 一出来就指着的（截图用）
    private let start: CemeteryLayout.Focus?

    init(scene: CemeteryScene, words: CemeteryWords, motion: Bool, focus: CemeteryLayout.Focus? = nil,
         point: @escaping (CemeteryLayout.Focus) -> (title: String, lines: [String])?, open: @escaping (CemeteryLayout.Focus) -> Void, @ViewBuilder head: () -> Head) {
        self.scene = scene
        self.words = words
        self.motion = motion
        self.point = point
        self.open = open
        self.head = head()
        start = focus
    }

    var body: some View {
        // 页面一滚，GeometryReader 里面每一帧都重来一遍：只在里面放一个视图、把宽度给它，宽度没变就到此为止
        NightFrame { GeometryReader { geo in NightBody(width: geo.size.width, scene: scene, words: words, motion: motion, point: point, open: open, head: head, start: start) } }
    }
}

/// 卡片里面的：几层夜景、上下的字、说明框
private struct NightBody<Head: View>: View {
    let width: CGFloat
    let scene: CemeteryScene
    let words: CemeteryWords
    let motion: Bool
    let point: (CemeteryLayout.Focus) -> (title: String, lines: [String])?
    let open: (CemeteryLayout.Focus) -> Void
    let head: Head
    private let focus: State<CemeteryLayout.Focus?>
    /// 滚到看不见的地方就停下
    private let visible = State(initialValue: true)

    init(width: CGFloat, scene: CemeteryScene, words: CemeteryWords, motion: Bool, point: @escaping (CemeteryLayout.Focus) -> (title: String, lines: [String])?,
         open: @escaping (CemeteryLayout.Focus) -> Void, head: Head, start: CemeteryLayout.Focus?) {
        self.width = width
        self.scene = scene
        self.words = words
        self.motion = motion
        self.point = point
        self.open = open
        self.head = head
        focus = State(initialValue: start)
    }

    var body: some View {
        let b = NightBands(width: width), compact = b.compact
        let full = CGSize(width: width, height: b.height)
        let moon = NightSky(size: full, compact: compact, horizon: 0).moonRect.offsetBy(dx: 0, dy: -b.head)
        let layout = CemeteryLayout(scene, size: CGSize(width: width, height: b.plot), avoid: moon)
        let sky = NightSky(size: full, compact: compact, horizon: b.head + layout.base, quiet: CGSize(width: width * 0.62, height: b.head))
        ZStack(alignment: .topLeading) {
            NightStage(sky: sky, layout: layout, bands: b, running: motion && visible.wrappedValue, focus: focus.projectedValue)
            foot(layout, compact: compact).offset(y: b.head + b.plot)
        }
        .frame(width: width, height: full.height, alignment: .topLeading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(words.spoken)
        .overlay(alignment: .topLeading) {
            // 写到月亮左边为止；里面的按钮读屏要点得到，不并进上面那一整句
            head.frame(width: moon.minX - (compact ? 14 : 20), alignment: .leading).padding(.leading, compact ? 14 : 20).padding(.top, compact ? 12 : 16)
        }
        .overlay(alignment: .topLeading) { NightBubble(layout: layout, down: b.head, focus: focus.projectedValue, point: point).frame(width: width, height: full.height) }
        .contentShape(Rectangle())
        .modifier(NightPointer(focus: focus.projectedValue, find: { p in
            let q = CGPoint(x: p.x, y: p.y - b.head)
            return q.y < 0 || q.y > b.plot ? nil : layout.focus(at: q, slack: compact ? 9 : 4)
        }, open: open))
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .onScrollVisibilityChange(threshold: 0.02) { visible.wrappedValue = $0 }
    }

    // MARK: 下面的字

    private func foot(_ l: CemeteryLayout, compact: Bool) -> some View {
        ZStack(alignment: .topLeading) {
            // 窄的一列只有四五十点宽：「存活率」和「87.5%」并排会叠在一起，写到上面一行（0% 那一行和这里之间空着的地方）
            Text(words.rate).font(.system(size: compact ? 10 : 11, weight: .medium)).foregroundStyle(.white.opacity(0.8))
                .frame(height: compact ? 14 : 18).offset(x: l.lead, y: compact ? -12 : 5)
            Text(words.span).font(.system(size: compact ? 10 : 11)).foregroundStyle(.white.opacity(0.62)).offset(x: l.lead, y: compact ? 23 : 28)
            ForEach(Array(zip(CemeteryScene.marks, words.rates).enumerated()), id: \.offset) { _, m in
                VStack(spacing: compact ? 4 : 5) {
                    Text(m.1.1).font(.system(size: compact ? 13 : 17, weight: .semibold)).monospacedDigit().frame(height: compact ? 14 : 18)
                    Text(m.1.0).font(.system(size: compact ? 10 : 11)).foregroundStyle(.white.opacity(0.62))
                }
                .fixedSize()
                .frame(width: 0)
                .offset(x: l.x(m.0), y: 5)
            }
            HStack(spacing: compact ? 12 : 18) {
                legend(.stone, words.stone, compact)
                legend(.lantern, words.lantern, compact)
                if scene.lanterns.contains(where: \.gone) { legend(.gone, words.gone, compact) }
            }
            .offset(x: l.lead, y: compact ? 48 : 56)
        }
    }

    private func legend(_ kind: CemeteryPainter.Glyph, _ text: String, _ compact: Bool) -> some View {
        HStack(spacing: compact ? 4 : 6) {
            CemeteryGlyph(kind: kind, height: compact ? 12 : 14)
            Text(text).font(.system(size: compact ? 10 : 11)).foregroundStyle(.white.opacity(0.72)).lineLimit(1)
        }
        .fixedSize()
    }
}

/// 指着的那一样的说明框。单独一个视图：鼠标在坡上挪的时候只有它跟着变
private struct NightBubble: View {
    let layout: CemeteryLayout
    /// 坡从多低的地方画起
    let down: CGFloat
    let focus: Binding<CemeteryLayout.Focus?>
    let point: (CemeteryLayout.Focus) -> (title: String, lines: [String])?

    var body: some View {
        if let f = focus.wrappedValue, let said = point(f), let r = target(f)?.offsetBy(dx: 0, dy: down) {
            ZStack(alignment: .topLeading) {
                if case .ground = f { reading(r, to: down + layout.size.height) }
                NightPointing(target: r) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(said.title).font(.system(size: 13, weight: .semibold)).lineLimit(1)
                        ForEach(said.lines, id: \.self) { Text($0).font(.system(size: 11)).monospacedDigit().foregroundStyle(.white.opacity(0.78)) }
                    }
                    .padding(.horizontal, 11)
                    .padding(.vertical, 8)
                    .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Color(hex: 0x0C1230).opacity(0.92)))
                    .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(.white.opacity(0.2), lineWidth: 0.7))
                    .shadow(color: .black.opacity(0.35), radius: 10, y: 4)
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }

    private func target(_ f: CemeteryLayout.Focus) -> CGRect? {
        switch f {
        case .stone(let id): return layout.stones.first { $0.stone.id == id }?.rect
        case .lantern(let id): return layout.lanterns.first { $0.lantern.id == id }?.rect
        case .ground(let secs):
            let x = layout.x(secs)
            return CGRect(x: x - 5, y: layout.ground(x) - 5, width: 10, height: 10)
        }
    }

    /// 坡上指着的那一处：一个点、往下一道虚线
    private func reading(_ r: CGRect, to low: CGFloat) -> some View {
        Canvas { c, size in
            let x = size.width / 2, dot = CGRect(x: x - r.width / 2, y: 1.5, width: r.width, height: r.height)
            var p = Path()
            p.move(to: CGPoint(x: x, y: dot.midY))
            p.addLine(to: CGPoint(x: x, y: size.height))
            c.stroke(p, with: .color(.white.opacity(0.6)), style: StrokeStyle(lineWidth: 1, dash: [3, 3]))
            c.fill(Path(ellipseIn: dot.insetBy(dx: -1.5, dy: -1.5)), with: .color(Color(hex: NightInk.soil)))
            c.fill(Path(ellipseIn: dot), with: .color(.white))
        }
        .frame(width: r.width + 4, height: max(low - r.minY + 1.5, 0))
        .offset(x: r.minX - 2, y: r.minY - 1.5)
    }
}

/// 鼠标（手指）指着哪一样。Mac 上跟着鼠标，点一下就打开；手机上点一下先看说明，再点同一样才打开
private struct NightPointer: ViewModifier {
    let focus: Binding<CemeteryLayout.Focus?>
    let find: (CGPoint) -> CemeteryLayout.Focus?
    let open: (CemeteryLayout.Focus) -> Void

    private func opens(_ f: CemeteryLayout.Focus?) -> Bool {
        switch f {
        case .stone?, .lantern?: return true
        default: return false
        }
    }

    private func set(_ f: CemeteryLayout.Focus?) { if focus.wrappedValue != f { focus.wrappedValue = f } }

    func body(content: Content) -> some View {
        #if os(macOS)
        content
            .onContinuousHover { phase in
                if case .active(let p) = phase { set(find(p)) } else { set(nil) }
            }
            .onTapGesture { p in if let f = find(p), opens(f) { open(f) } }
            .pointerStyle(opens(focus.wrappedValue) ? .link : .default)
        #else
        content.onTapGesture { p in
            let f = find(p)
            if let f, opens(f), f == focus.wrappedValue { return open(f) }
            set(f)
        }
        #endif
    }
}

/// 对比用的小图：不动、没有字。几张一起比时 `longest`、`most` 给一样的，横轴和碑的大小才是同一个标准
struct CemeteryMini: View, Equatable {
    let scene: CemeteryScene
    let longest: Double
    let most: Double

    var body: some View {
        Canvas { c, size in
            let l = CemeteryLayout(scene, size: size, mini: true, longest: longest, most: most)
            let p = CemeteryPainter(layout: l)
            NightSky(size: size, compact: true, horizon: l.base, mini: true).draw(&c)
            p.drawGround(&c)
            p.drawLanterns(&c)
        }
        .accessibilityHidden(true)
    }
}

/// 一块小碑、一盏小灯：图例和列表里用
struct CemeteryGlyph: View {
    let kind: CemeteryPainter.Glyph
    var tier = ""
    let height: CGFloat

    var body: some View {
        Stamp("glyph \(kind) \(tier)", width: height * 0.86, height: height) { c, size in CemeteryPainter.drawGlyph(&c, kind, tier: tier, size: size) }
    }
}

/// 用了多久的那一条：分五格（48 小时内、2～7 天、7～14 天、14～30 天、30 天以上，和夜景的横轴一样），走到哪儿填到哪儿。
/// 底和填上的各一个形状：几十行一起滚的时候，一格一个视图就是几百个
struct CemeterySpanBar: View {
    let secs: Double?
    let longest: Double
    let color: Color
    let gap: CGFloat
    /// 有一点也至少填这么宽
    let least: CGFloat

    var body: some View {
        Cells(parts: [1, 1, 1, 1, 1], gap: gap, least: least).fill(Surface.track)
            .overlay {
                if let secs { Cells(parts: (0..<5).map { CemeteryScene.part(secs, of: $0, longest: longest) }, gap: gap, least: least).fill(color.opacity(0.85)) }
            }
    }

    private struct Cells: Shape {
        let parts: [Double]
        let gap: CGFloat
        let least: CGFloat

        func path(in r: CGRect) -> Path {
            var p = Path()
            let cell = (r.width - gap * CGFloat(parts.count - 1)) / CGFloat(parts.count)
            for (i, part) in parts.enumerated() where part > 0 {
                let w = max(cell * part, least), k = min(w, r.height) / 2
                p.addRoundedRect(in: CGRect(x: r.minX + CGFloat(i) * (cell + gap), y: r.minY, width: w, height: r.height), cornerSize: CGSize(width: k, height: k))
            }
            return p
        }
    }
}
