import SwiftUI

// 「Claude 墓碑」的夜景那张卡片，和对比用的小图。摆在哪儿见 CemeteryScene.swift，怎么画见 CemeteryArt.swift；这里把几层叠起来，写上字，管指着、点了哪一样。
// Mac App 和 iPhone App 共用这一份，字、字的大小、动不动由两边给；Android 的 CemeteryCard.kt 照它写。

/// 不动的那一刻：静止的一张也是好看的
private let still = 0.37

/// 一层会动的：`running` 时一秒重画 `fps` 次，不连累下面不动的几层。用定时的（`.animation` 那种每一帧都要醒一次，画得再少也不省）
private struct NightTicking<Content: View>: View {
    let fps: Double
    let running: Bool
    @ViewBuilder let content: (Double) -> Content

    var body: some View {
        if running {
            TimelineView(.periodic(from: .now, by: 1 / fps)) { ctx in content(ctx.date.timeIntervalSinceReferenceDate) }
        } else {
            content(still)
        }
    }
}

/// 天空（不动的）
private struct NightSkyLayer: View, Equatable {
    let size: CGSize
    let compact: Bool
    let horizon: CGFloat
    let quiet: CGSize

    var sky: NightSky { NightSky(size: size, compact: compact, horizon: horizon, quiet: quiet) }

    var body: some View {
        Canvas { c, _ in sky.draw(&c) }
    }
}

/// 坡和碑（不动的；指着的那一样换了才重画）
private struct NightGroundLayer: View, Equatable {
    let layout: CemeteryLayout
    let focus: CemeteryLayout.Focus?

    var body: some View {
        Canvas { c, _ in CemeteryPainter(layout: layout, focus: focus).drawGround(&c) }
    }
}

/// 说明框放在指着的那一样上面，放不下就放下面，左右不出卡片
private struct NightPointing: Layout {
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
private struct NightFrame: Layout {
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

    private let focus: State<CemeteryLayout.Focus?>
    /// 出现的时候坡从左往右展开、灯跟着亮起来：0 到 1
    private let shown = State(initialValue: 0.0)
    /// 滚到看不见的地方就停下
    private let visible = State(initialValue: true)

    /// `focus`：一出来就指着的（截图用）
    init(scene: CemeteryScene, words: CemeteryWords, motion: Bool, focus: CemeteryLayout.Focus? = nil,
         point: @escaping (CemeteryLayout.Focus) -> (title: String, lines: [String])?, open: @escaping (CemeteryLayout.Focus) -> Void, @ViewBuilder head: () -> Head) {
        self.scene = scene
        self.words = words
        self.motion = motion
        self.point = point
        self.open = open
        self.head = head()
        self.focus = State(initialValue: focus)
    }

    var body: some View {
        NightFrame { GeometryReader { geo in card(width: geo.size.width) } }
    }

    private func card(width: CGFloat) -> some View {
        let b = NightBands(width: width), compact = b.compact
        let full = CGSize(width: width, height: b.height)
        let moon = NightSky(size: full, compact: compact, horizon: 0).moonRect.offsetBy(dx: 0, dy: -b.head)
        let layout = CemeteryLayout(scene, size: CGSize(width: width, height: b.plot), avoid: moon)
        let sky = NightSkyLayer(size: full, compact: compact, horizon: b.head + layout.base, quiet: CGSize(width: width * 0.62, height: b.head))
        let lit = lit, painter = CemeteryPainter(layout: layout, focus: lit)
        let running = motion && visible.wrappedValue
        return ZStack(alignment: .topLeading) {
            sky.equatable()
            NightTicking(fps: 6, running: running) { t in Canvas { c, _ in sky.sky.drawTwinkle(&c, t: t) } }
            VStack(spacing: 0) {
                NightGroundLayer(layout: layout, focus: lit).equatable().frame(height: b.plot)
                Rectangle().fill(Color(hex: NightInk.soil))
            }
            .frame(width: width, height: b.plot + b.foot)
            .mask(alignment: .leading) { reveal(width) }
            .offset(y: b.head)
            // 灯的光晕会伸到上面写字的那一段里：这两层铺满整张
            NightTicking(fps: 15, running: running) { t in
                ZStack {
                    Canvas { c, _ in c.translateBy(x: 0, y: b.head); painter.drawGlow(&c, t: t, moving: running) }.blendMode(.plusLighter)
                    Canvas { c, _ in c.translateBy(x: 0, y: b.head); painter.drawLights(&c, t: t) }
                }
            }
            .opacity(shown.wrappedValue)
            foot(layout, compact: compact).offset(y: b.head + b.plot).opacity(shown.wrappedValue)
        }
        .frame(width: width, height: full.height, alignment: .topLeading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(words.spoken)
        .overlay(alignment: .topLeading) {
            // 写到月亮左边为止；里面的按钮读屏要点得到，不并进上面那一整句
            head.frame(width: moon.minX - (compact ? 14 : 20), alignment: .leading).padding(.leading, compact ? 14 : 20).padding(.top, compact ? 12 : 16)
        }
        .overlay(alignment: .topLeading) { bubble(layout, down: b.head).frame(width: width, height: full.height) }
        .contentShape(Rectangle())
        .modifier(NightPointer(focus: focus.projectedValue, find: { p in
            let q = CGPoint(x: p.x, y: p.y - b.head)
            return q.y < 0 || q.y > b.plot ? nil : layout.focus(at: q, slack: compact ? 9 : 4)
        }, open: open))
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .onAppear {
            guard motion else { return shown.wrappedValue = 1 }
            withAnimation(.easeInOut(duration: 1.3)) { shown.wrappedValue = 1 }
        }
        .onScrollVisibilityChange(threshold: 0.02) { visible.wrappedValue = $0 }
    }

    /// 指着的碑、灯。指着坡的时候不算：跟着鼠标一直在变，坡和碑不用跟着重画
    private var lit: CemeteryLayout.Focus? {
        if case .ground? = focus.wrappedValue { return nil }
        return focus.wrappedValue
    }

    private func reveal(_ width: CGFloat) -> some View {
        HStack(spacing: 0) {
            Rectangle()
            LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing).frame(width: 90)
        }
        .frame(width: (width + 90) * shown.wrappedValue)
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

    // MARK: 说明框

    @ViewBuilder
    private func bubble(_ l: CemeteryLayout, down: CGFloat) -> some View {
        if let f = focus.wrappedValue, let said = point(f), let r = target(l, f) {
            ZStack(alignment: .topLeading) {
                if case .ground = f { reading(r.offsetBy(dx: 0, dy: down), to: down + l.size.height) }
                NightPointing(target: r.offsetBy(dx: 0, dy: down)) {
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

    private func target(_ l: CemeteryLayout, _ f: CemeteryLayout.Focus) -> CGRect? {
        switch f {
        case .stone(let id): return l.stones.first { $0.stone.id == id }?.rect
        case .lantern(let id): return l.lanterns.first { $0.lantern.id == id }?.rect
        case .ground(let secs):
            let x = l.x(secs)
            return CGRect(x: x - 5, y: l.ground(x) - 5, width: 10, height: 10)
        }
    }

    /// 坡上指着的那一处：一个点、往下一道虚线
    private func reading(_ r: CGRect, to low: CGFloat) -> some View {
        Canvas { c, _ in
            var p = Path()
            p.move(to: CGPoint(x: r.midX, y: r.midY))
            p.addLine(to: CGPoint(x: r.midX, y: low))
            c.stroke(p, with: .color(.white.opacity(0.6)), style: StrokeStyle(lineWidth: 1, dash: [3, 3]))
            c.fill(Path(ellipseIn: r.insetBy(dx: -1.5, dy: -1.5)), with: .color(Color(hex: NightInk.soil)))
            c.fill(Path(ellipseIn: r), with: .color(.white))
        }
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
            var light = c
            light.blendMode = .plusLighter
            p.drawGlow(&light, t: still, moving: false)
            p.drawLights(&c, t: still)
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
        Canvas { c, size in CemeteryPainter.drawGlyph(&c, kind, tier: tier, size: size) }
            .frame(width: height * 0.86, height: height)
            .accessibilityHidden(true)
    }
}

/// 几个小胶囊挨着排，放不下的换到下一行；一个就比整行宽的（名字很长的 Team）压到一行宽，里面的字自己省略
struct ChipFlow: Layout {
    let spacing: CGFloat

    private func place(_ width: CGFloat, _ subviews: Subviews) -> (at: [CGRect], size: CGSize) {
        var at: [CGRect] = [], x: CGFloat = 0, y: CGFloat = 0, tall: CGFloat = 0, wide: CGFloat = 0
        for s in subviews {
            var size = s.sizeThatFits(.unspecified)
            if size.width > width { size = s.sizeThatFits(ProposedViewSize(width: width, height: nil)) }
            // 正好放得下的，别因为小数的零头换行
            if x > 0, x + size.width > width + 0.5 { (x, y, tall) = (0, y + tall + spacing, 0) }
            at.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            (tall, wide) = (max(tall, size.height), max(wide, x + size.width))
            x += size.width + spacing
        }
        return (at, CGSize(width: wide, height: y + tall))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { place(proposal.width ?? .infinity, subviews).size }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (s, r) in zip(subviews, place(b.width, subviews).at) { s.place(at: CGPoint(x: b.minX + r.minX, y: b.minY + r.minY), proposal: ProposedViewSize(r.size)) }
    }
}

/// 分组对比的几张小卡片，一样宽的几格：放得下几格就排几格，每行都排得满（三张在只放得下两张的地方一行一张，不空出一格），每行一样高
struct EvenGrid: Layout {
    let minWidth: CGFloat
    let spacing: CGFloat

    private func columns(_ width: CGFloat, _ n: Int) -> Int {
        let fit = max(1, min(n, Int((width + spacing) / (minWidth + spacing))))
        return (1...fit).last { n % $0 == 0 } ?? 1
    }

    private func rows(_ width: CGFloat, _ subviews: Subviews) -> (cell: CGFloat, count: Int, heights: [CGFloat]) {
        let n = columns(width, subviews.count), cell = (width - spacing * CGFloat(n - 1)) / CGFloat(n)
        var heights: [CGFloat] = []
        for (i, s) in subviews.enumerated() {
            let h = s.sizeThatFits(ProposedViewSize(width: cell, height: nil)).height
            if i % n == 0 { heights.append(h) } else { heights[heights.count - 1] = max(heights[heights.count - 1], h) }
        }
        return (cell, n, heights)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: minWidth, height: 0)).width
        guard !subviews.isEmpty else { return CGSize(width: width, height: 0) }
        let heights = rows(width, subviews).heights
        return CGSize(width: width, height: heights.reduce(0, +) + spacing * CGFloat(heights.count - 1))
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard !subviews.isEmpty else { return }
        let r = rows(b.width, subviews)
        var y = b.minY
        for (i, s) in subviews.enumerated() {
            if i > 0, i % r.count == 0 { y += r.heights[i / r.count - 1] + spacing }
            s.place(at: CGPoint(x: b.minX + CGFloat(i % r.count) * (r.cell + spacing), y: y), proposal: ProposedViewSize(width: r.cell, height: r.heights[i / r.count]))
        }
    }
}
