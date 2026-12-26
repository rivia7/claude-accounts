import Foundation

// 「Claude 墓碑」最上面那张夜景（和按套餐、按来源对比的那几张小的）里有什么、各摆在哪儿。Mac App 和 iPhone App 共用这一份（macos/build.sh 把它和
// CemeteryArt.swift 一起编进去），Android 的 CemeteryScene.kt 照它写：改了一起改。画法在 CemeteryArt.swift。

/// 夜景要的数据（Mac 的 `StateCemetery`、手机的 `HostCemetery` 各换成这一份）。数字都是 cca 算好的，这里只管摆
struct CemeteryScene: Equatable {
    /// 一块墓碑：一个已封号的账号
    struct Stone: Equatable, Identifiable {
        let id: String
        let name: String
        /// 被封前用了多久；没有使用记录是 nil（立在右边单独的一小块地上）
        let secs: Double?
        /// 封号前花了多少：花得越多，碑越大。哪国的钱、多大的单位都行，只拿来互相比
        let spent: Double
        /// 刻在碑上的，像「24 天」
        let span: String
        /// 套餐的档位（cca 的 `plan_tier`）：碑上刻它的记号；不知道是空的
        var tier = ""
    }

    /// 一盏灯：一个没被封的账号
    struct Lantern: Equatable, Identifiable {
        let id: String
        let name: String
        /// 用了多久
        let secs: Double
        /// 已移出或删除的：灯灭了
        let gone: Bool
    }

    /// 存活率掉的一级：用到这么久时剩下百分之几
    struct Drop: Equatable {
        let secs: Double
        let pct: Double
    }

    static let day = 86_400.0
    /// 横轴上标出来的四处：48 小时、7 天、14 天、30 天（和「存活率」的四个数一样）
    static let marks = [2 * day, 7 * day, 14 * day, 30 * day]

    let stones: [Stone]
    let lanterns: [Lantern]
    let drops: [Drop]
    /// 四处的存活率（百分数）；还没有账号用到那么久是 nil
    let rates: [Double?]

    init(stones: [Stone], lanterns: [Lantern], drops: [Drop], rates: [Double?]) {
        self.stones = stones
        self.lanterns = lanterns
        self.rates = rates
        // 旧版 cca 只给四处的存活率：每一处掉一级
        let steps = drops.isEmpty ? zip(Self.marks, rates).compactMap { at, pct in pct.map { Drop(secs: at, pct: $0) } } : drops
        var left = 100.0
        self.drops = steps.sorted { $0.secs < $1.secs }.filter { d in
            guard d.secs >= 0, d.pct >= 0, d.pct < left else { return false }
            left = d.pct
            return true
        }
    }

    /// 用到这么久时的存活率
    func pct(at secs: Double) -> Double { drops.last { $0.secs <= secs }?.pct ?? 100 }

    /// 存活率说得准到哪儿：最后一个有使用记录的账号用了多久；都被封了（掉到 0）就一直是 0
    var known: Double {
        if let last = drops.last, last.pct <= 0 { return .infinity }
        let seen = stones.compactMap(\.secs) + lanterns.map(\.secs) + drops.map(\.secs)
            + zip(Self.marks, rates).compactMap { at, pct in pct == nil ? nil : at }
        return seen.max() ?? 0
    }

    /// 用了这么久，在横轴的第 i 段（0…4：48 小时内、2–7 天、7–14 天、14–30 天、30 天以上）里走了几成：列表里一行一条的「用了多久」照它填
    static func part(_ secs: Double, of i: Int, longest: Double) -> Double {
        let edges = [0] + marks + [max(longest, marks[3] * 2)]
        return min(max((secs - edges[i]) / (edges[i + 1] - edges[i]), 0), 1)
    }

    var unknown: [Stone] { stones.filter { $0.secs == nil } }

    /// 用得最久的那个用了多久；没有使用记录的不算
    var longest: Double { (stones.compactMap(\.secs) + lanterns.map(\.secs)).max() ?? 0 }

    /// 花得最多的那个花了多少
    var most: Double { stones.map(\.spent).max() ?? 0 }
}

/// 夜景的排法：一块 `size` 大的画布里，坡、碑、灯各在哪儿（y 向下）。纯计算，不碰界面
struct CemeteryLayout: Equatable {
    struct StoneSpot: Equatable {
        let stone: CemeteryScene.Stone
        /// 碑面（不含右边那道厚度）；底边埋在土里
        let rect: CGRect
        /// 第几排：0 站在坡沿上，1、2 往下
        let row: Int
        /// 画在坡的前面：往下的几排，和站在窄台阶上、左边会被上一级挡住的
        let front: Bool
        /// 刻字：写字的那一条会被后画的碑、坡沿上的记号盖住的不刻，只刻两道线
        var carved = true

        /// 挡得住后面的那一块：连右边那道厚度，最上面圆的那一截不算
        var body: CGRect { CGRect(x: rect.minX, y: rect.minY + rect.width * 0.2, width: rect.width * 1.11, height: rect.height - rect.width * 0.2) }
    }

    struct LanternSpot: Equatable {
        let lantern: CemeteryScene.Lantern
        let center: CGPoint
        let size: CGSize
        /// 正下方的坡面
        let foot: CGFloat

        var rect: CGRect { CGRect(x: center.x - size.width / 2, y: center.y - size.height / 2, width: size.width, height: size.height) }
    }

    let scene: CemeteryScene
    let size: CGSize
    /// 窄的（手机）：碑、灯都小一号
    let compact: Bool
    static let narrow: CGFloat = 600
    /// 对比用的小图：没有字、蜡烛，「没有使用记录」的不画（旁边写着几个）
    let mini: Bool
    /// 花得最多的是多少：碑照它定大小
    let most: Double
    /// 0 秒在哪儿；前四段一样宽（48 小时内、2–7 天、7–14 天、14–30 天），第五段是 30 天以上
    let lead: CGFloat
    let zone: CGFloat
    let tail: CGFloat
    /// 右边留给「没有使用记录」的那一块；没有就是 nil
    let aside: ClosedRange<CGFloat>?
    /// 100%、0% 各在哪一行
    let top: CGFloat
    private(set) var base: CGFloat
    /// 第五段到多久为止
    let end: Double
    private(set) var stones: [StoneSpot] = []
    private(set) var lanterns: [LanternSpot] = []

    /// 坡沿上一级一级掉下去的地方，左右各用这么宽缓一下（直上直下的不像坡）
    let ease: CGFloat

    /// `longest`、`most`：几张小图放在一起比，横轴、碑的大小照同一个标准，不给就照这一张自己的。`avoid`：灯绕开的地方（月亮）
    init(_ scene: CemeteryScene, size: CGSize, mini: Bool = false, longest: Double? = nil, most: Double? = nil, avoid: CGRect = .zero) {
        self.scene = scene
        self.size = size
        self.mini = mini
        self.most = most ?? scene.most
        compact = mini || size.width < Self.narrow
        lead = mini ? 9 : compact ? 14 : 24
        ease = mini ? 4 : 8
        let trail: CGFloat = mini ? 7 : compact ? 14 : 26
        let lost = mini ? 0 : scene.unknown.count
        let gap: CGFloat = compact ? 16 : 40
        let asideWidth: CGFloat = lost == 0 ? 0 : compact ? 48 : 60 + 22 * CGFloat(min(lost, 4))
        let seen = longest ?? scene.longest
        let over = seen > CemeteryScene.marks[3]
        end = max(seen, CemeteryScene.marks[3] * 2)
        let room = size.width - lead - trail - (lost == 0 ? 0 : asideWidth + gap)
        zone = room / (over ? 5 : 4.45)
        tail = room - 4 * zone
        aside = lost == 0 ? nil : (size.width - trail - asideWidth)...(size.width - trail)
        top = mini ? size.height * 0.42 : compact ? 84 : 104
        base = size.height - (mini ? 6 : compact ? 18 : 24)
        let plot = pack()
        // 碑分了几排的，0% 那条线抬高一些，最下面一排才不伸出去；小图不抬：几张放在一起比，要同一把尺子
        if !mini { base -= CGFloat(plot.rows - 1) * (compact ? 9 : 12) }
        stones = placeStones(plot)
        lanterns = placeLanterns(avoid: avoid)
    }

    // MARK: 横轴、竖轴

    /// 用了这么久在哪儿
    func x(_ secs: Double) -> CGFloat {
        let edges = [0] + CemeteryScene.marks
        for i in 0..<4 where secs < edges[i + 1] {
            return lead + zone * (CGFloat(i) + CGFloat((max(secs, 0) - edges[i]) / (edges[i + 1] - edges[i])))
        }
        return axisEnd - tail * CGFloat(1 - min((secs - edges[4]) / (end - edges[4]), 1))
    }

    /// 反过来：这个位置是用了多久；坡以外的是 nil
    func secs(at x: CGFloat) -> Double? {
        let edges = [0] + CemeteryScene.marks
        let u = (x - lead) / zone
        guard u >= 0, x <= axisEnd else { return nil }
        if u < 4 {
            let i = Int(u)
            return edges[i] + Double(u - CGFloat(i)) * (edges[i + 1] - edges[i])
        }
        return edges[4] + Double((x - lead - zone * 4) / tail) * (end - edges[4])
    }

    func y(_ pct: Double) -> CGFloat { base - (base - top) * CGFloat(min(max(pct, 0), 100) / 100) }

    private static func smooth(_ u: CGFloat) -> CGFloat {
        let k = min(max(u, 0), 1)
        return k * k * (3 - 2 * k)
    }

    /// 坡沿在这个位置多高：一级一级掉，掉的地方缓一下；右边有「没有使用记录」那一块地的，坡到头以后落进一道浅沟，再拱起一个小土坡
    func ground(_ x: CGFloat) -> CGFloat {
        var pct = 100.0, before = 100.0
        for d in scene.drops {
            pct -= (before - d.pct) * Double(Self.smooth((x - self.x(d.secs)) / (2 * ease) + 0.5))
            before = d.pct
        }
        guard let aside else { return y(pct) }
        let last = y(scene.drops.last?.pct ?? 100), valley = min(base, last + (compact ? 26 : 44))
        if x <= groundEnd { return y(pct) + (valley - last) * Self.smooth((x - axisEnd) / (groundEnd - axisEnd)) }
        let mid = (aside.lowerBound + aside.upperBound) / 2
        let u = x < mid ? (mid - x) / (mid - groundEnd) : (x - mid) / ((size.width - mid) * 1.5)
        return valley - (compact ? 16 : 26) * Self.smooth(1 - u)
    }

    /// 横轴到哪儿为止
    var axisEnd: CGFloat { lead + zone * 4 + tail }

    /// 坡沿亮到哪儿为止：再往右没有账号用过那么久
    var knownX: CGFloat { scene.known == .infinity ? axisEnd : min(x(scene.known), axisEnd) }

    /// 坡到哪儿为止（沟底）；再往右是「没有使用记录」的那一小块地
    var groundEnd: CGFloat { aside.map { $0.lowerBound - (compact ? 6 : 12) } ?? size.width }

    // MARK: 摆

    /// 一排东西照想要的位置（中心）摆开，两两之间至少隔 `gap`：挤在一起的并成一块，整块落在它们想要的位置的正中间；不出 `lo`…`hi`
    static func spread(_ want: [CGFloat], widths: [CGFloat], gap: CGFloat, lo: CGFloat, hi: CGFloat) -> [CGFloat] {
        struct Block { var from: Int; var width: CGFloat; var sum: CGFloat; var count: CGFloat }
        guard !want.isEmpty else { return [] }
        // 每一样相对它那一块左边的偏移：先当作都挤在一起，减掉各自的偏移就变成求不下降的一串数
        var offset: [CGFloat] = [], x: CGFloat = 0
        for (i, w) in widths.enumerated() {
            x += i == 0 ? 0 : (widths[i - 1] + w) / 2 + gap
            offset.append(x)
        }
        var blocks: [Block] = []
        for i in want.indices {
            blocks.append(Block(from: i, width: 0, sum: want[i] - offset[i], count: 1))
            while blocks.count > 1, blocks[blocks.count - 2].sum / blocks[blocks.count - 2].count > blocks[blocks.count - 1].sum / blocks[blocks.count - 1].count {
                let b = blocks.removeLast()
                blocks[blocks.count - 1].sum += b.sum
                blocks[blocks.count - 1].count += b.count
            }
        }
        let low = lo + widths[0] / 2, high = hi - widths[widths.count - 1] / 2 - offset[offset.count - 1]
        var out = [CGFloat](repeating: 0, count: want.count)
        for (k, b) in blocks.enumerated() {
            let to = k + 1 < blocks.count ? blocks[k + 1].from : want.count
            let at = max(min(b.sum / b.count, high), low)
            for i in b.from..<to { out[i] = at + offset[i] }
        }
        return out
    }

    /// 碑多大：花得最多的那块是 1，别的照花了多少的平方根缩（最小 0.72）；都没花过的一样大
    private func scale(_ s: CemeteryScene.Stone) -> CGFloat {
        most > 0 ? 0.72 + 0.28 * CGFloat(min(max(s.spent, 0) / most, 1)).squareRoot() : 0.84
    }

    /// 花得最多的那块碑多大、两块之间隔多少
    private var full: CGSize {
        let small = size.width < 180
        return mini ? CGSize(width: small ? 11 : 16, height: small ? 15 : 21) : compact ? CGSize(width: 27, height: 37) : CGSize(width: 46, height: 60)
    }

    private var gap: CGFloat { mini ? 2 : compact ? 3 : 6 }

    /// 有使用记录的碑：照用了多久的先后，缩到几成，分几排。每一段要多宽、有多宽，看最挤的那一段：一排摆不下就先缩，缩到六成还不够就分几排（往坡下摆，像真的墓地）
    private func pack() -> (known: [(stone: CemeteryScene.Stone, secs: Double)], k: CGFloat, rows: Int) {
        var known: [(stone: CemeteryScene.Stone, secs: Double)] = []
        for s in scene.stones { if let secs = s.secs { known.append((s, secs)) } }
        known.sort { a, b in a.secs == b.secs ? a.stone.id < b.stone.id : a.secs < b.secs }
        var need = [CGFloat](repeating: 0, count: 5)
        for s in known {
            let i = CemeteryScene.marks.firstIndex { s.secs < $0 } ?? 4
            need[i] += (full.width * scale(s.stone) + gap) / (i == 4 ? tail : zone)
        }
        let tight = max(need.max() ?? 0, 0.01)
        let shrink = min(1, max(1 / tight, 0.62))
        let rows = min(3, max(1, Int((tight * shrink - 0.02).rounded(.up))))
        return (known, min(shrink, CGFloat(rows) / tight), rows)
    }

    private func placeStones(_ plot: (known: [(stone: CemeteryScene.Stone, secs: Double)], k: CGFloat, rows: Int)) -> [StoneSpot] {
        let (known, k, rows) = plot
        var out: [StoneSpot] = []
        for row in 0..<rows {
            var want: [CGFloat] = [], widths: [CGFloat] = [], mine: [(stone: CemeteryScene.Stone, height: CGFloat)] = []
            for (i, s) in known.enumerated() where i % rows == row {
                let w = full.width * scale(s.stone) * k
                mine.append((s.stone, w * full.height / full.width))
                widths.append(w)
                want.append(x(s.secs) - w * 0.61 - ease * 0.6)   // 站在掉下去的那一级的边上：碑的右边（连那道厚度）挨着它
            }
            let at = Self.spread(want, widths: widths, gap: gap * k, lo: mini ? 3 : 6, hi: axisEnd + 4)
            for (i, s) in mine.enumerated() {
                let foot = min(ground(at[i]) + (mini ? 2.5 : 5) + CGFloat(row) * (mini ? 7 : compact ? 15 : 24), size.height - 1)
                let rect = CGRect(x: at[i] - widths[i] / 2, y: foot - s.height, width: widths[i], height: s.height)
                out.append(StoneSpot(stone: s.stone, rect: rect, row: row, front: row > 0 || ground(rect.minX + widths[i] * 0.1) < foot - s.height * 0.3))
            }
        }
        // 没有使用记录的：右边另一小块地上，最多摆六块
        if let aside {
            let lost = Array(scene.unknown.prefix(6))
            let back = lost.count > 3 ? (lost.count + 1) / 2 : lost.count
            let z = CGSize(width: full.width * (compact ? 0.52 : 0.6), height: full.height * (compact ? 0.52 : 0.6))
            for (row, part) in [lost.prefix(back), lost.dropFirst(back)].enumerated() where !part.isEmpty {
                let step = min(z.width + gap, (aside.upperBound - aside.lowerBound - 8) / CGFloat(max(part.count, 1)))
                let mid = (aside.lowerBound + aside.upperBound) / 2 + (row == 1 && part.count == back ? step / 4 : 0)
                for (i, s) in part.enumerated() {
                    let cx = mid + (CGFloat(i) - CGFloat(part.count - 1) / 2) * step
                    let foot = ground(cx) + 4 + CGFloat(row) * (compact ? 11 : 17)
                    out.append(StoneSpot(stone: s, rect: CGRect(x: cx - z.width / 2, y: foot - z.height, width: z.width, height: z.height), row: row, front: row > 0))
                }
            }
        }
        out.sort { ($0.row, $0.rect.midX) < ($1.row, $1.rect.midX) }
        guard !mini else { return out }
        // 画的先后：坡后面的、坡前面的，各照上面排好的
        let dots = zip(CemeteryScene.marks, scene.rates).filter { $0.1 != nil }.map { CGPoint(x: x($0.0), y: ground(x($0.0))) }, dot: CGFloat = compact ? 5 : 6
        for i in out.indices {
            let r = out[i].rect, band = CGRect(x: r.minX + r.width * 0.12, y: r.minY + r.height * 0.34, width: r.width * 0.76, height: r.height * 0.36)
            let hidden = out.indices.contains { j in (out[j].front == out[i].front ? j > i : out[j].front) && out[j].body.intersects(band) }
            out[i].carved = !hidden && !dots.contains { band.insetBy(dx: -dot, dy: -dot).contains($0) }
        }
        return out
    }

    private func placeLanterns(avoid: CGRect) -> [LanternSpot] {
        let list = scene.lanterns.sorted { ($0.secs, $0.id) < ($1.secs, $1.id) }
        guard !list.isEmpty else { return [] }
        let small = size.width < 180
        let full = mini ? CGSize(width: small ? 6.5 : 9, height: small ? 8.5 : 11.5) : compact ? CGSize(width: 15, height: 19) : CGSize(width: 22, height: 28)
        let k = min(1, max(0.55, (compact ? 12 : 20) / CGFloat(list.count)))
        let sizes = list.map { l in CGSize(width: full.width * k * (l.gone ? 0.76 : 1), height: full.height * k * (l.gone ? 0.76 : 1)) }
        let room = axisEnd + 8 - sizes.map(\.width).reduce(0, +)
        let gap = min(mini ? 2 : compact ? 5 : 9, max(room / CGFloat(list.count), -full.width * k * 0.5))
        let at = Self.spread(list.map { x($0.secs) }, widths: sizes.map(\.width), gap: gap, lo: mini ? 3 : 8, hi: axisEnd + (mini ? 3 : 8))
        // 高低错开；灭了的飘得更高、更远
        let highs: [CGFloat] = [0.72, 0.24, 0.5, 0.9, 0.38]
        return list.enumerated().map { i, l in
            let foot = ground(at[i]), half = sizes[i].width / 2 + 2, hi = sizes[i].height / 2 + (mini ? 4 : 10)
            // 正下方有碑的飘在碑顶上面，不挡着它
            let roof = stones.filter { $0.rect.minX < at[i] + half && $0.rect.maxX > at[i] - half }.map(\.rect.minY).min() ?? foot
            let lo = max(hi, min(foot - (mini ? 22 : compact ? 52 : 84), roof - sizes[i].height / 2 - 3))
            let high = highs[i % highs.count] * (l.gone ? 0.5 : 1)
            let spot = LanternSpot(lantern: l, center: CGPoint(x: at[i], y: hi + (lo - hi) * high), size: sizes[i], foot: foot)
            guard spot.rect.insetBy(dx: -4, dy: -4).intersects(avoid) else { return spot }
            return LanternSpot(lantern: l, center: CGPoint(x: at[i], y: avoid.maxY + sizes[i].height / 2 + 6), size: sizes[i], foot: foot)
        }
    }

    // MARK: 指着的是哪一样

    enum Focus: Equatable {
        case stone(String)
        case lantern(String)
        /// 坡上的一处：用了多久
        case ground(Double)
    }

    /// 这个位置（鼠标、手指）上是什么：碑和灯在前，留出 `slack` 那么宽好点一些；别的地方读坡上那一处的存活率
    func focus(at p: CGPoint, slack: CGFloat) -> Focus? {
        var near: (off: CGFloat, what: Focus)?
        func look(_ r: CGRect, _ what: Focus) {
            guard r.insetBy(dx: -slack, dy: -slack).contains(p) else { return }
            let off = hypot(p.x - r.midX, p.y - r.midY)
            if near.map({ off < $0.off }) ?? true { near = (off, what) }
        }
        for s in stones { look(s.rect, .stone(s.stone.id)) }
        for l in lanterns { look(l.rect, .lantern(l.lantern.id)) }
        if let near { return near.what }
        guard let s = secs(at: p.x), s <= scene.known else { return nil }
        return .ground(s)
    }
}
