import CcaRemoteKit
import SwiftUI

// 按时间排的柱状图（Mac App 的 SlotChart.swift、CostSection.swift 的 CostBarChart、CostView.swift 的 CostChart）：每周用量的图、
// 折合金额的图共用一个骨架，所以两种图的排法、点选一个样子。手机上没有悬停：点一根柱子选中它（下面那一行说它），再点一下取消

/// 横轴上占一段时间的一项：每周用量的一周、折合金额的一项。用结束时间认（点的是哪一项）
protocol TimeSlot {
    var startEpoch: Double { get }
    var endEpoch: Double { get }
}

extension UsageWeek: TimeSlot {}
extension CostPeriod: TimeSlot {}

/// 柱子下面写不写日期时用得到的：第几项（从 0 数）、一共几项、这一项占多宽、整周（整天）的一项占多宽、日期的字比平常大几倍
struct SlotPlace {
    let index: Int
    let count: Int
    let width: CGFloat
    let fullWidth: CGFloat
    var text = 1.0
}

/// 图里给字留的高（平常的字号下）：顶上的空（最高的刻度有一半在上面）、柱子下面写日期的那一行。字大了跟着放大，图也高这么多
/// （chartHeight），柱子照旧那么高
enum ChartRoom {
    static let top: CGFloat = 6
    static let dates: CGFloat = 18
}

/// 写日期的图多高：平常是 plain
private struct ChartHeight: ViewModifier {
    let plain: CGFloat
    /// 100 照字号放大成多少：图上的小字比平常大几倍
    @ScaledMetric(relativeTo: .caption2) private var hundred = 100.0

    func body(content: Content) -> some View {
        content.frame(height: plain + (ChartRoom.top + ChartRoom.dates) * (max(hundred / 100, 1) - 1))
    }
}

extension View {
    func chartHeight(_ plain: CGFloat) -> some View { modifier(ChartHeight(plain: plain)) }
}

/// 骨架：每一项在横轴上占它那一段（横轴的范围由用的地方给：统计页所有行同一个，上下对得齐），柱子在这一段的正中间，
/// 一项太窄（中间重新计时的那一周）时柱子跟着变细；选中的那一列垫一层浅底；柱子下面可以写日期（dateRow 是 0 时不写）
struct SlotChart<Item: TimeSlot, Bar: View>: View {
    let items: [Item]
    let domain: ClosedRange<Double>
    /// 柱子最粗多少（一项太窄时是它宽度的六成，至少 2 点）
    let barWidth: CGFloat
    var topInset: CGFloat = 0
    var dateRow: CGFloat = 0
    /// 选中的那一项（它的 endEpoch）；给了才能点
    var picked: Binding<Double?>?
    var label: (Item, SlotPlace) -> String? = { _, _ in nil }
    let accessibility: (Item) -> (label: String, value: String)
    let bar: (Item) -> Bar
    @Environment(\.dynamicTypeSize) private var typeSize

    struct Slot {
        let index: Int
        let item: Item
        let x0: CGFloat
        let x1: CGFloat
        var key: Double { item.endEpoch }
        var mid: CGFloat { (x0 + x1) / 2 }
        var width: CGFloat { x1 - x0 }
    }

    var body: some View {
        let on = picked?.wrappedValue
        GeometryReader { geo in
            let size = geo.size
            let plot = max(size.height - topInset - dateRow, 1)
            let slots = Self.slots(items, domain: domain, width: size.width)
            let dates = dates(slots, width: size.width)
            ZStack(alignment: .topLeading) {
                ForEach(slots, id: \.key) { s in
                    let chosen = s.key == on
                    if chosen {
                        RoundedRectangle(cornerRadius: Radius.small, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                            .frame(width: max(s.width - 4, 0), height: size.height)
                            .position(x: s.mid, y: size.height / 2)
                    }
                    let a11y = accessibility(s.item)
                    bar(s.item)
                        .frame(width: min(barWidth, max(s.width * 0.6, 2)), height: plot)
                        .position(x: s.mid, y: topInset + plot / 2)
                        .accessibilityElement()
                        .accessibilityLabel(a11y.label)
                        .accessibilityValue(a11y.value)
                }
                ForEach(dates, id: \.key) { d in
                    Text(d.text)
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(d.key == on ? .primary : .secondary)
                        .fixedSize()
                        .position(x: d.x, y: size.height - dateRow / 2)
                        .accessibilityHidden(true)
                }
            }
            .frame(width: size.width, height: size.height)
            .contentShape(Rectangle())
            .onTapGesture(coordinateSpace: .local) { p in
                guard let picked else { return }
                let hit = slots.first { $0.x0 <= p.x && p.x < $0.x1 }?.key
                picked.wrappedValue = hit == picked.wrappedValue ? nil : hit
            }
            .allowsHitTesting(picked != nil)
        }
    }

    /// 柱子下面写的日期、各写在哪（CostChart.datePlaces）
    private func dates(_ slots: [Slot], width: CGFloat) -> [(key: Double, text: String, x: CGFloat)] {
        guard dateRow > 0 else { return [] }
        let full = slots.map(\.width).max() ?? 0, big = typeSize.scale(.caption2)
        let named = slots.compactMap { s in
            label(s.item, SlotPlace(index: s.index, count: items.count, width: s.width, fullWidth: full, text: big)).map { (slot: s, text: $0) }
        }
        let places = CostChart.datePlaces(named.map { ($0.text, Double($0.slot.mid)) }, width: Double(width), text: big)
        return zip(named, places).compactMap { n, x in x.map { (n.slot.key, n.text, CGFloat($0)) } }
    }

    static func slots(_ items: [Item], domain: ClosedRange<Double>, width: CGFloat) -> [Slot] {
        items.enumerated().compactMap { i, item in
            CostChart.slot(start: item.startEpoch, end: item.endEpoch, domain: domain, width: Double(width))
                .map { Slot(index: i, item: item, x0: CGFloat($0.x0), x1: CGFloat($0.x1)) }
        }
    }
}

/// 图怎么排（纯函数）：纵轴的刻度、横轴的范围、表头的日期（Mac App 的 CostChart）
enum CostChart {
    static let week: Double = 7 * 86400
    static let day: Double = 86400
    /// 按周看的范围（最近 12 周和这一周）、按天看的范围（最近 30 天）
    static let weekSpan = 13 * week
    static let daySpan = 30 * day
    /// 柱子顶上至少留这么多空：最高的那根最多到纵轴的九成
    static let headroom = 0.9
    /// 日期之间至少隔这么宽（「11/30」放得下）
    static let dayLabelMinWidth = 34.0
    /// 纵轴最高到多少的候选（乘 10 的几次方）：一半也是整齐的数（刻度是 0、一半、最高）
    static let topSteps: [Double] = [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8]

    /// 纵轴最高到多少（美元）：最高的那根不超过它的九成，取 topSteps 乘 10 的几次方里够用的最小的那个，最少 1；都是 0 时是 1
    static func niceTop(_ maxValue: Double) -> Double {
        guard maxValue.isFinite, maxValue > 0 else { return 1 }
        let target = maxValue / headroom
        var p = pow(10, floor(log10(target)))
        while p.isFinite {
            for m in topSteps where m * p >= target * (1 - 1e-12) { return max(m * p, 1) }
            p *= 10
        }
        return max(target, 1)
    }

    /// 纵轴的刻度：0、一半、最高
    static func ticks(top: Double) -> [Double] { [0, top / 2, top] }

    /// 纵轴的刻度写出来（「$0」「$25」「$50」）
    static func axisLabels(top: Double) -> [String] { ticks(top: top).map(Texts.moneyAxis) }

    /// 账号页每周用量的图右边留多宽（Mac App 的 gutterLabels）：和下面折合金额的纵轴一样宽，同一周的柱子上下对齐。折合金额画了图时
    /// 是它纵轴的刻度（CostSection 的 chartTile：这一段有不是 0 的才画），没画时是空的（不留）
    static func gutterLabels(_ c: AccountCost?, days: Bool) -> [String] {
        guard let bars = c?.periods(days: days), bars.contains(where: { $0.cents > 0 }) else { return [] }
        return axisLabels(top: niceTop(maxUSD([bars])))
    }

    /// 几行里最高的一根（美元）
    static func maxUSD(_ lists: [[CostPeriod]]) -> Double {
        lists.joined().map(\.usd).max() ?? 0
    }

    /// 横轴的范围：最右边是最晚结束的那一项（这一周、今天的结束时间）和现在里晚的那个，往左 13 周 / 30 天。各行用同一个（上下对得齐）
    static func domain(_ lists: [[CostPeriod]], days: Bool, now: Double) -> ClosedRange<Double> {
        let right = max(now, lists.joined().map(\.endEpoch).max() ?? now)
        return (right - (days ? daySpan : weekSpan))...right
    }

    /// 一项在横轴上占的那一段（只算看得见的部分；不到 1 点宽的不画）
    static func slot(start: Double, end: Double, domain: ClosedRange<Double>, width: Double) -> (x0: Double, x1: Double)? {
        let span = domain.upperBound - domain.lowerBound
        guard span > 0, width > 0 else { return nil }
        func x(_ t: Double) -> Double { (t - domain.lowerBound) / span * width }
        let x0 = max(x(start), 0), x1 = min(x(end), width)
        return x1 - x0 >= 1 ? (x0, x1) : nil
    }

    /// 按周的日期：隔 weekLabelStride 根写一个，从这一周往前数；中间重新计时、比别的窄又放不下字的那一项不写
    static func weekLabel(_ text: String, _ p: SlotPlace) -> String? {
        let whole = p.width >= min(16, p.fullWidth - 0.5)
        return whole && (p.count - 1 - p.index) % weekLabelStride(slotWidth: Double(p.fullWidth), text: p.text) == 0 ? text : nil
    }

    /// 按周看时隔几根写一个日期：放得下就每根都写，手机上一周多半没有一个日期宽，隔到放得下为止（平常的字号下隔一根；Mac 那么窄时不写）。
    /// text：系统的字号调大以后字大几倍，隔得跟着远
    static func weekLabelStride(slotWidth: Double, text: Double = 1) -> Int {
        (1...12).first { labelsFit($0, slotWidth: slotWidth, text: text) } ?? 13
    }

    /// 按天看时隔几天写一个日期：一天的宽度乘它至少要放得下一个日期（1、2、7、14 天里最小的那个；text 同 weekLabelStride）
    static func dayLabelStride(slotWidth: Double, text: Double = 1) -> Int {
        [1, 2, 7, 14].first { labelsFit($0, slotWidth: slotWidth, text: text) } ?? 14
    }

    /// 隔 step 根写一个放不放得下。字大了，最右边的「本周」「今天」往里挪到不出去（datePlaces）：它和左边那个之间也要放得下（半个日期 16、
    /// 它自己 22、空 1.5），不然左边那个不写，日期之间就一段宽一段窄
    private static func labelsFit(_ step: Int, slotWidth: Double, text: Double) -> Bool {
        slotWidth * Double(step) >= dayLabelMinWidth * text && (text <= 1 || slotWidth * (Double(step) + 0.5) >= 39.5 * text)
    }

    /// 柱子下面的一个日期有多宽（平常的字号下）：数字 7，「/」4，「本周」「今天」一个字 11
    static func dateWidth(_ date: String) -> Double {
        date.unicodeScalars.reduce(0) { $0 + (("0"..."9").contains($1) ? 7 : $1.isASCII ? 4 : 11) }
    }

    /// 几个日期写在哪（各自的中间；不写的是 nil）。dates：写什么、那一项的中间，从左到右；width：图多宽。平常就在那一项的正中间；字大了
    /// （text 倍）挨着两头的往里挪，不戳到图外面、不碰到右边的刻度。从最右边往前排，会碰到右边那个的不写：两头的往里挪了、中间夹着很窄的
    /// 一周（中途重新计时）时，隔开几根的两个也会碰到一起
    static func datePlaces(_ dates: [(String, Double)], width: Double, text: Double = 1) -> [Double?] {
        var free = Double.infinity
        return Array(dates.reversed().map { date, mid -> Double? in
            let half = dateWidth(date) * text / 2
            let x = text > 1 ? max(min(mid, width - half), half) : mid
            guard x + half <= free else { return nil }
            free = x - half - 1.5
            return x
        }.reversed())
    }

    /// 表头的日期（用量统计页、折合金额页，和各行的小图同一个时间范围）：从今天往前每隔几周（按天看时每隔几天）一个。
    /// 挨着两头的往里挪到 edge；隔 2、3、4、6 周（按天 7、14 天）里取最密、又一个都不用跳过的。从右往左排，第一个是今天
    static func statsTicks(domain: ClosedRange<Double>, now: Double, width: Double, days: Bool = false,
                           edge: Double = 18) -> [(epoch: Double, x: Double)] {
        let span = domain.upperBound - domain.lowerBound
        guard span > 0, span.isFinite, now.isFinite, width > 2 * edge else { return [] }
        let start = days ? domain.upperBound - day / 2 : now
        let strides = days ? [7, 14].map { Double($0) * day } : [2, 3, 4, 6].map { Double($0) * week }
        var out: [(epoch: Double, x: Double)] = []
        for step in strides {
            out = []
            var t = start, skipped = false
            while t >= domain.lowerBound {
                let x = min(max((t - domain.lowerBound) / span * width, edge), width - edge)
                if out.last.map({ $0.x - x >= dayLabelMinWidth }) ?? true {
                    out.append((t, x))
                } else {
                    skipped = true
                }
                t -= step
            }
            if !skipped { break }
        }
        return out
    }

    /// 几个账号按天的金额加在一起（折合金额页合计那一块的 30 天）：以最晚结束的那一份为准，别的每一天落在它哪一天里就加到哪一天
    /// （几台电脑的时区不一样、有的电脑好几天没放上来时，日子也对得上；落在外面的不算）
    static func sumDays(_ lists: [[CostPeriod]]) -> [CostPeriod] {
        guard let base = lists.max(by: { ($0.last?.endEpoch ?? 0) < ($1.last?.endEpoch ?? 0) }), !base.isEmpty else { return [] }
        var cents = Array(repeating: 0, count: base.count)
        for l in lists {
            for p in l {
                let mid = (p.startEpoch + p.endEpoch) / 2
                if let i = base.firstIndex(where: { $0.startEpoch <= mid && mid < $0.endEpoch }) { cents[i] += p.cents }
            }
        }
        return base.enumerated().map { i, p in
            CostPeriod(startEpoch: p.startEpoch, endEpoch: p.endEpoch, cents: cents[i], current: p.current, partial: false, date: p.date)
        }
    }

    // MARK: 几个账号加起来（折合金额页合计那一块；Mac App 是 cca 给的 cost_total）

    /// 缓存命中率：照读缓存的、输入的 token 先加起来再算（cca 的 cost_total 一样的算法，不是把比率平均）；有账号没给 token（以前的 cca、
    /// 只看一台设备时那一台的那一份）时只有一个账号有用量才照它的，不然算不出来（nil，不写）
    static func combinedHit(_ costs: [AccountCost], days: Bool) -> Double? {
        let used = costs.filter { $0.total(days: days) > 0 || $0.cacheHit(days: days) != nil }
        if used.allSatisfy({ $0.hitBase(days: days) != nil }),
           let r = used.compactMap({ $0.hitBase(days: days) }).reduce(CostHitBase(read: 0, input: 0), +).ratio {
            return r
        }
        return used.count == 1 ? used[0].cacheHit(days: days) : nil
    }

    /// 按模型的：几个账号的同一个模型加在一起、排好（CostModel.combined：没有按模型记下的那一部分在最后，别的按近 12 周的金额、
    /// 请求数从多到少）
    static func combinedModels(_ costs: [AccountCost]) -> [CostModel] {
        CostModel.combined(costs.map { $0.models ?? [] })
    }

    /// 按模型的那一块里「其他」（美分）：这一段的合计减去列出的各个模型（电脑只放前 12 个：status.rs 的 COST_MODELS）；差几分钱的是
    /// 四舍五入（合计是 cca 算好的，各项到分以后再加会差一两分），不算。电脑没放按模型的（账号太多）时是整个合计
    static func modelOther(_ c: AccountCost, days: Bool) -> Int {
        guard let models = c.models else { return c.total(days: days) }
        let other = c.total(days: days) - models.reduce(0) { $0 + $1.cents(days: days) }
        return other > models.count ? other : 0
    }
}

/// 表头里小图上面的日期：最右边是今天，往前每隔几周（按天看时每隔几天）一个（CostChart.statsTicks）
struct StatsTimeScale: View {
    let domain: ClosedRange<Double>
    let now: Double
    var days = false
    /// 写不写「今天」（第一个刻度）：旁边那一栏已经写着「今天」时不写
    var today = true
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        GeometryReader { geo in
            // 字大几倍，日期隔多远、离两头多远也大几倍（照窄这么多倍的一栏排，再放回来），不叠在一起
            let big = typeSize.scale(.caption2)
            let ticks = CostChart.statsTicks(domain: domain, now: now, width: Double(geo.size.width) / big, days: days)
            ForEach(Array(ticks.enumerated()), id: \.offset) { i, tick in
                if i > 0 || today {
                    Text(i == 0 ? "今天" : Self.day(back: ticks[0].epoch - tick.epoch, now: now))
                        .fixedSize()
                        .position(x: CGFloat(tick.x * big), y: geo.size.height / 2)
                }
            }
        }
        .font(.caption2.monospacedDigit())
        .foregroundStyle(.secondary)
        .accessibilityHidden(true)
    }

    /// 往前第几天的日期：按日历从今天往回数整天
    private static func day(back seconds: Double, now: Double) -> String {
        let cal = Calendar.current
        let today = Date(timeIntervalSince1970: now)
        let d = cal.date(byAdding: .day, value: -Int((seconds / 86400).rounded()), to: today) ?? today.addingTimeInterval(-seconds)
        let c = cal.dateComponents([.month, .day], from: d)
        return "\(c.month ?? 0)/\(c.day ?? 0)"
    }
}

/// 折合金额的柱状图（Mac App 的 CostBarChart）：账号页的大图、折合金额页合计的 30 天（右边写纵轴的刻度、柱子下面写日期、能点），
/// 折合金额页每一行的小图（compact：不写日期、不画刻度，所有行同一个横轴、同一个纵轴）。柱子是中性色（折了多少钱没有好坏），
/// 开始时还没有记录的那一项填灰色；美元没有上限，所以画了纵轴：右边三个刻度（0、一半、最高）和很淡的横线
struct CostBarChart: View {
    let bars: [CostPeriod]
    let days: Bool
    let domain: ClosedRange<Double>
    /// 纵轴最高到多少（美元，CostChart.niceTop）
    let top: Double
    /// 读屏里说不说请求数（Mac App 的 requests）：cca 只给整个账号的，看所有设备时的账号页才有
    var requests = false
    var compact = false
    let now: Double
    var picked: Binding<Double?>?

    static let barColor = Color.primary.opacity(0.62)
    static let gridColor = Color.primary.opacity(0.08)

    /// 100 照字号放大成多少：图上的小字比平常大几倍，给它留的高跟着放大
    @ScaledMetric(relativeTo: .caption2) private var hundred = 100.0
    private var big: CGFloat { max(hundred / 100, 1) }
    private var topInset: CGFloat { ChartRoom.top * big }
    private var dateRow: CGFloat { ChartRoom.dates * big }

    var body: some View {
        if compact {
            MiniBars(bars: bars.map { b in
                .init(start: b.startEpoch, end: b.endEpoch, fill: top > 0 ? min(b.usd / top, 1) : 0, color: Self.color(b))
            }, domain: domain, barWidth: 5, base: Self.gridColor).equatable()
        } else {
            let ticks = CostChart.ticks(top: top)
            HStack(alignment: .top, spacing: 8) {
                ZStack {
                    grid(ticks)
                    SlotChart(items: bars, domain: domain, barWidth: 10, topInset: topInset, dateRow: dateRow, picked: picked,
                              label: label, accessibility: accessibility) { b in
                        CostColumn(usd: b.usd, top: top, color: Self.color(b))
                    }
                }
                axis(ticks)
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(days ? "每天折合金额" : "每周折合金额")
        }
    }

    private static func color(_ b: CostPeriod) -> Color { b.partial ? Meter.dimColor : barColor }

    private func label(_ bar: CostPeriod, _ p: SlotPlace) -> String? {
        let text = Texts.costLabel(bar, days: days)
        guard days else { return CostChart.weekLabel(text, p) }
        let stride = CostChart.dayLabelStride(slotWidth: Double(p.fullWidth), text: p.text)
        return (p.count - 1 - p.index) % stride == 0 ? text : nil
    }

    private func accessibility(_ bar: CostPeriod) -> (label: String, value: String) {
        let label = bar.current ? (days ? "今天" : "本周至今") : Texts.costRange(bar, days: days, now: now)
        var value = Texts.money(cents: bar.cents)
        if requests, bar.requests > 0 { value += "，\(Texts.grouped(bar.requests)) 次请求" }
        if bar.partial { value += "，这一项开始时还没有记录" }
        return (label, value)
    }

    private func grid(_ ticks: [Double]) -> some View {
        GeometryReader { g in
            let plot = max(g.size.height - topInset - dateRow, 1)
            Path { p in
                for v in ticks {
                    let y = topInset + plot * (1 - CGFloat(v / top))
                    p.move(to: CGPoint(x: 0, y: y))
                    p.addLine(to: CGPoint(x: g.size.width, y: y))
                }
            }
            .stroke(Self.gridColor, lineWidth: 1)
        }
        .accessibilityHidden(true)
    }

    private func axis(_ ticks: [Double]) -> some View {
        let labels = CostChart.axisLabels(top: top)
        return AxisColumn(labels: labels)
            .frame(maxHeight: .infinity)
            .overlay {
                GeometryReader { g in
                    let plot = max(g.size.height - topInset - dateRow, 1)
                    // 字大得上下碰到一起时，中间那个不写（一行小字高 13 多一点）
                    let middle = plot / 2 >= 14 * big
                    ForEach(Array(zip(ticks, labels)).filter { middle || $0.0 == 0 || $0.0 == top }, id: \.0) { v, text in
                        Text(text)
                            .font(.caption2.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .fixedSize()
                            .frame(width: g.size.width, alignment: .leading)
                            .position(x: g.size.width / 2, y: topInset + plot * (1 - CGFloat(v / top)))
                    }
                }
            }
            .accessibilityHidden(true)
    }
}

/// 一根柱子：和每周用量的条一个形状（两头圆），只是没有底槽（钱没有上限）。很少时圆头落在实际的高度，多出来的按形状裁掉
struct CostColumn: View {
    let usd: Double
    let top: Double
    let color: Color

    var body: some View {
        GeometryReader { g in
            let w = g.size.width, h = g.size.height
            let fill = usd > 0 && top > 0 ? max(h * min(usd / top, 1), 1.5) : 0
            ZStack(alignment: .bottom) {
                if fill > 0 {
                    Capsule().fill(color)
                        .frame(height: max(fill, w))
                        .offset(y: max(w - fill, 0))
                }
            }
            .frame(width: w, height: h, alignment: .bottom)
            .clipShape(Capsule())
        }
    }
}

extension EnvironmentValues {
    /// 每周用量的图右边留的那一栏（看不见的刻度撑开，和下面折合金额的纵轴一样宽：同一周的柱子上下对齐）：账号页上设
    /// （CostChart.gutterLabels），别处是空的
    @Entry var weeklyGutter: [String] = []
}

/// 纵轴那一栏：宽是最宽的那个刻度（看不见的文字撑开）
struct AxisColumn: View {
    let labels: [String]

    var body: some View {
        ZStack(alignment: .leading) {
            ForEach(labels, id: \.self) { Text($0).hidden() }
        }
        .font(.caption2.monospacedDigit())
        .accessibilityHidden(true)
    }
}

/// 图例：前面是一根小的灰柱子（开始时还没有记录的那一项）
struct CostPartialLegend: View {
    var body: some View {
        HStack(spacing: 6) {
            Capsule().fill(Meter.dimColor).frame(width: 5, height: 12).accessibilityHidden(true)
            Text("颜色较浅的：那一项开始时还没有记录，实际可能更多。").fixedSize(horizontal: false, vertical: true)
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }
}

/// 按模型分开的金额（cca 排在前面的几个；Mac App 的 CostModelList）：一个模型一行：名字、一根细条（这一行的金额占这几行加起来的多少）、
/// 金额（都没有公开价格的写「没有公开价格」，暂按同系列的价格估算的新模型前面加「≈」），名字下面一行小字是请求数和缓存命中率（Mac 上是
/// 右边两栏，手机窄），再下面一行是这一段的 token（输入、输出、缓存读、缓存写；Mac 上输入、输出是右边两栏，缓存的两样显示细节时才写。
/// 几个账号加起来的照 CostChart.combinedModels，电脑上的 cca 3.9.1 及以前的不给一台设备的）。按周看是近 12 周的，按天看是 30 天的，这一段里没有用量的不列；按天看照 30 天的金额、请求数重新排（和 Mac App 的
/// modelRows 一样）。电脑只放前 12 个（status.rs 的 COST_MODELS）：其余的算「其他」（other，CostChart.modelOther；Mac 那边 cca 给全了，
/// 没有这一行）；没有按模型记下的那一部分在最后、灰字。字大了、名字会被金额挤成「cod…iew」时（RoomFor），名字自己占一行，金额和细条写在它下面
struct CostModelList: View {
    let models: [CostModel]
    let days: Bool
    /// 「其他」（美分）：0 时不列
    var other = 0
    /// Codex 的自动审查用的模型（那台电脑的 cost_review 给的）：估算的说法和新模型分开
    var review: String? = nil
    @Environment(\.dynamicTypeSize) private var typeSize

    /// 一行：名字、金额、多少美分（细条的长短）、名字灰字（其他、没按模型记下的）、金额灰字（再加上都没有公开价格的）、小字、token、读屏念的
    private struct Entry {
        let name: String
        let money: String
        let cents: Int
        let dim: Bool
        let dimMoney: Bool
        let sub: String?
        var tokens: String?
        let spoken: String
    }

    var body: some View {
        let shown = models.filter { !$0.range(days: days).isEmpty }
        if !shown.isEmpty {
            let rows = entries(shown)
            let sum = rows.reduce(0) { $0 + $1.cents }
            VStack(alignment: .leading, spacing: 6) {
                Text(Texts.costModelsTitle(days: days))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .accessibilityAddTraits(.isHeader)
                // 并排要多宽：细条和两处间距，平常的字号下名字（「claude-opus-5-6」，130）和金额（72）
                RoomFor(fixed: 76, text: 202) { tall in
                    VStack(alignment: .leading, spacing: tall ? 12 : 7) {
                        ForEach(Array(rows.enumerated()), id: \.offset) { _, r in
                            line(r, share: sum > 0 ? Double(r.cents) / Double(sum) : 0, tall: tall)
                        }
                    }
                }
                .font(.subheadline.monospacedDigit())
                if let note = Texts.costEstimated(shown, days: days, review: review) {
                    Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// share：细条画多长（占这几行加起来的多少）
    private func line(_ r: Entry, share: Double, tall: Bool) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            if tall { Text(r.name).foregroundStyle(r.dim ? .secondary : .primary).fixedSize(horizontal: false, vertical: true) }
            HStack(spacing: 10) {
                // 没有金额的（没有公开价格）没有细条：不给它留地方
                if tall {
                    // 先让金额放得下，细条画在剩下的地方；各行的细条从同一个地方画起，比得出长短
                    Text(r.money)
                        .foregroundStyle(r.dimMoney ? .secondary : .primary)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(minWidth: 72 * typeSize.scale(.subheadline), alignment: .leading)
                        .layoutPriority(1)
                    if r.cents > 0 { CostShareBar(fraction: share) }
                } else {
                    Text(r.name)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .foregroundStyle(r.dim ? .secondary : .primary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    if r.cents > 0 { CostShareBar(fraction: share).frame(width: 56) }
                    Text(r.money)
                        .lineLimit(1)
                        .foregroundStyle(r.dimMoney ? .secondary : .primary)
                        .frame(minWidth: 72, alignment: .trailing)
                }
            }
            if let sub = r.sub {
                Text(sub).font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(tall ? nil : 1).fixedSize(horizontal: false, vertical: tall)
            }
            if let t = r.tokens {
                Text(t).font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(r.name)
        .accessibilityValue(r.spoken)
    }

    /// 有名字的（按天看照金额、请求数重排）、其他、没按模型记下的
    private func entries(_ shown: [CostModel]) -> [Entry] {
        let named = shown.enumerated().filter { $0.element.name != nil }
            .sorted { a, b in
                guard days else { return a.offset < b.offset }
                let x = a.element.days, y = b.element.days
                if x.cents != y.cents { return x.cents > y.cents }
                if x.requests != y.requests { return x.requests > y.requests }
                return a.offset < b.offset
            }
            .map(\.element)
        func entry(_ m: CostModel) -> Entry {
            let x = m.range(days: days)
            return Entry(name: Texts.costModelName(m), money: Texts.costModelMoney(m, days: days), cents: x.cents, dim: m.name == nil,
                         dimMoney: x.allUnpriced || m.name == nil, sub: Texts.costModelSub(x), tokens: Texts.costModelTokens(x),
                         spoken: Texts.costModelValue(m, days: days))
        }
        let rest = other > 0
            ? [Entry(name: "其他", money: Texts.money(cents: other), cents: other, dim: true, dimMoney: true, sub: nil, spoken: Texts.money(cents: other))]
            : []
        return named.map(entry) + rest + shown.filter { $0.name == nil }.map(entry)
    }
}

/// 设备的名字（窄的时候从中间截）和后面的「（这台电脑）」（不截：截掉了就看不出是哪台）；tall：字大了，长的折行、不截
struct CostDeviceName: View {
    let device: CostDevice
    var tall = false

    var body: some View {
        if tall { Text(Texts.costDeviceName(device)).lineLimit(3) } else { line }
    }

    private var line: some View {
        HStack(spacing: 0) {
            Text(device.name).lineLimit(1).truncationMode(.middle)
            if let mark = Texts.costDeviceMark(device) {
                Text(mark).lineLimit(1).fixedSize()
            }
        }
    }
}

/// 按模型、按设备那一块的细条：这一行的金额占多少（没有底槽；很少时至少一个圆点那么长）
private struct CostShareBar: View {
    let fraction: Double

    var body: some View {
        GeometryReader { g in
            Capsule().fill(CostBarChart.barColor)
                .frame(width: fraction > 0 ? max(g.size.width * min(fraction, 1), 4) : 0, height: 5)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        }
        .frame(height: 10)
        .accessibilityHidden(true)
    }
}

/// 同步的状态、还没算进来的设备（Texts.costNotes）：要处理的橙色，别的灰字
struct CostNoteLine: View {
    let note: CostNote

    var body: some View {
        Label(note.text, systemImage: note.warning ? "exclamationmark.triangle" : "info.circle")
            .font(.caption)
            .foregroundStyle(note.warning ? Color.orange : Color.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// 看哪台设备（Mac App 的 CostScopePicker）：折合金额页的标题下面、账号页「折合金额」的标题右边各一个，两页共用一个设置
/// （AppModel.costScope）。菜单里是所有设备，分隔线下面是各台设备（折合金额页：列出来的账号用过的，按 30 天的金额从多到少；账号页：
/// 用过这个账号的，cca 排好的）。按钮上只写名字（菜单里的说明长，手机上放不下）
struct CostScopePicker: View {
    @Environment(AppModel.self) private var model
    let options: [CostScopeOption]
    /// 这一页实际看的（AppModel.costScopeShown）
    let shown: CostScope

    var body: some View {
        let current = shown.key.flatMap { k in options.first { $0.key == k }?.short } ?? "所有设备"
        Menu {
            Picker("选择设备", selection: Binding(get: { shown }, set: { model.costScope = $0 })) {
                Text("所有设备").tag(CostScope.all)
                Divider()
                ForEach(options) { o in
                    Text(o.label).tag(CostScope.device(o.key))
                }
            }
        } label: {
            FilterChipLabel(title: current, on: shown.key != nil)
        }
        .tint(.primary)
        // 一行里先照顾它（HStack 按各自能伸缩多少分宽度：旁边还有空它也会被挤成「所…备」）
        .layoutPriority(1)
        .accessibilityLabel("选择设备")
        .accessibilityValue(current)
        .accessibilityHint("所有设备：整个账号在各设备上的合计；选一台设备：只统计那台设备上的用量")
    }
}

/// 按周还是按天看（账号页「折合金额」、折合金额页共用一个设置：AppModel.costDays）
struct CostGranularityPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker("按周还是按天", selection: Binding(get: { model.costDays }, set: { model.costDays = $0 })) {
            Text("周").tag(false)
            Text("日").tag(true)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
    }
}
