import Foundation

// 折合金额的图怎么排（纯函数，测试用）：柱的高低、哪一根是浅色、平均和合计都是 cca 给的（PROTOCOL 2.2 的 cost），
// 这里只挑看谁的数字、算纵轴的刻度和横轴的范围、哪根柱子下面写日期。

/// 折合金额按周还是按天看（账号页、折合金额页共用）。记在 App 的设置里。
enum CostGranularity: String, Sendable, CaseIterable {
    case week, day
}

extension CostSummary {
    /// 这一段的缓存命中率（cca 给的）：按周看是列出的周期的，按天看是 30 天的
    func cacheHit(_ g: CostGranularity) -> Double? { g == .week ? weeksCacheHit : daysCacheHit }
}

/// 折合金额看谁的（账号页、折合金额页共用）：所有设备加起来（整个账号）、这台设备（本机），或者另一台设备（cca 给的设备 id，
/// `cost_total.devices`）。记在 App 的设置里：`all`、`me`、`d:设备 id`（旧版 App 读到不认识的当作所有设备）。
enum CostScope: Hashable, Sendable {
    case all, me
    case device(String)

    var rawValue: String {
        switch self {
        case .all: return "all"
        case .me: return "me"
        case .device(let id): return "d:" + id
        }
    }

    init?(rawValue: String) {
        switch rawValue {
        case "all": self = .all
        case "me": self = .me
        default:
            guard rawValue.hasPrefix("d:"), rawValue.count > 2 else { return nil }
            self = .device(String(rawValue.dropFirst(2)))
        }
    }

    /// 看的是另一台设备（不是所有设备、不是本机）
    var isOtherDevice: Bool {
        if case .device = self { return true }
        return false
    }
}

/// 一根柱子：一个周期（或者一天），和看的那一方在这一项里折了多少钱。
struct CostBar: Identifiable, Sendable, Equatable {
    let period: CostPeriod
    let usd: Double

    var id: Double { period.endEpoch }
}

/// 用量统计页、折合金额页表头的一个日期（CostChart.statsTicks）：哪个时刻、在小图那一栏里的横坐标（字的中间）。
struct StatsTick: Equatable, Sendable {
    let epoch: Double
    let x: Double
}

/// 页面上一行提示（同步的状态、哪台设备还没算进来）：warning 的用橙色，别的用灰字。
struct CostNote: Sendable, Equatable {
    let text: String
    var warning = false
}

enum CostChart {
    static let week: Double = 7 * 86400
    static let day: Double = 86400
    /// 按周看的范围（最近 12 周和这一周）、按天看的范围（最近 30 天）
    static let weekSpan = 13 * week
    static let daySpan = 30 * day
    /// 柱子顶上至少留这么多空：最高的那根最多到纵轴的九成
    static let headroom = 0.9
    /// 按周看时一项窄于这个宽度（不到一天的零头并进去以后，中间换了切法的那一项）不写日期，和每周用量的图一样
    static let weekLabelMinWidth = 30.0
    /// 按天看时日期之间至少隔这么宽（「11/30」放得下）；用量统计页、折合金额页表头的日期也是（statsTicks）
    static let dayLabelMinWidth = 34.0

    /// 纵轴最高到多少的候选（乘 10 的几次方）：一半也是整齐的数（刻度是 0、一半、最高）
    static let topSteps: [Double] = [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8]

    /// 纵轴最高到多少：最高的那根不超过它的九成，取 topSteps 乘 10 的几次方里够用的最小的那个，最少 1（美元）；都是 0 时是 1。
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

    /// 大图右边写的刻度
    static func axisLabels(top: Double, currency: String) -> [String] {
        ticks(top: top).map { Texts.moneyAxis($0, currency: currency) }
    }

    /// 账号页「折合金额」画不画大图：有一根柱子有金额才画（都是 0 时只说没有用量）
    static func charted(_ bars: [CostBar]) -> Bool { bars.contains { $0.usd > 0 } }

    /// 账号页「每周用量」的图右边留多宽：和「折合金额」的大图右边的刻度一样宽（两张图的绘图区一样宽，同一周的条上下对齐），
    /// 那里没画图时不留（看本机、这台设备没有用量时也不留）
    static func gutterLabels(_ c: AccountCost?, granularity g: CostGranularity, scope: CostScope) -> [String] {
        guard let c else { return [] }
        let bars = bars(c, granularity: g, scope: scope)
        return charted(bars) ? axisLabels(top: niceTop(maxUSD([bars])), currency: c.currency) : []
    }

    /// 这几根柱子里最高的（几行共用一个纵轴时取所有行的）
    static func maxUSD(_ lists: [[CostBar]]) -> Double {
        lists.joined().map(\.usd).max() ?? 0
    }

    static func periods(_ c: AccountCost, _ g: CostGranularity) -> [CostPeriod] {
        g == .week ? c.weeks : c.days
    }

    /// 看的那一台设备在这个账号里的那一份：本机是 `me` 为真的那一台，别的按 id；看所有设备、那台设备没有这个账号的记录时是 nil
    static func device(_ c: AccountCost, scope: CostScope) -> CostDevice? {
        switch scope {
        case .all: return nil
        case .me: return c.me
        case .device(let id): return c.device(id)
        }
    }

    /// 柱子：所有设备用 weeks / days 的 usd，本机、某一台设备用那台设备的（它没有这个账号的记录时都是 0）
    static func bars(_ c: AccountCost, granularity g: CostGranularity, scope: CostScope) -> [CostBar] {
        scope == .all ? periods(c, g).map { CostBar(period: $0, usd: $0.usd) } : bars(c, granularity: g, device: device(c, scope: scope))
    }

    /// 一台设备的柱子（本机，折合金额页各台设备那一行）：它的 weeks_usd / days_usd（和 weeks / days 一一对应，cca 给的），
    /// 没有这台设备时都是 0。周期（日期、partial）都是账号的
    static func bars(_ c: AccountCost, granularity g: CostGranularity, device d: CostDevice?) -> [CostBar] {
        let values = d.map { g == .week ? $0.weeksUSD : $0.daysUSD } ?? []
        return periods(c, g).enumerated().map { i, p in CostBar(period: p, usd: i < values.count ? values[i] : 0) }
    }

    /// 统计：整个账号的 summary，或者看的那一台设备的（没有记录时都是 0、没有平均）
    static func summary(_ c: AccountCost, scope: CostScope) -> CostSummary {
        scope == .all ? c.summary : device(c, scope: scope)?.summary ?? CostSummary()
    }

    /// 折合金额页看另一台设备时列不列这个账号：那台设备用过它（cca 给的 `used`）。看所有设备、本机时都列（和以前一样）
    static func listed(_ c: AccountCost?, scope: CostScope) -> Bool {
        guard case .device(let id) = scope else { return true }
        return c?.device(id)?.used == true
    }

    /// 账号页的设备菜单里分隔线下面的那几台：cca 列的别的设备（`cost_total.devices`，顺序照它）里用过这个账号的，和折合金额页看一台设备时
    /// 列哪些账号是同一个规则（listed）。几个 Team 的设备都在 `cost_total.devices` 里：以前每个账号的菜单都全列，只在 Team B 的设备
    /// 也出现在 Team A 的账号下面；只为诊断列出来的（used 是 false）也不列
    static func menuDevices(_ total: CostTotal?, account c: AccountCost?) -> [CostTotalDevice] {
        (total?.otherDevices ?? []).filter { listed(c, scope: .device($0.id)) }
    }

    /// 横轴的范围：最右边是最晚结束的那一项（这一周、今天的结束时间）和现在里晚的那个，往左 13 周 / 30 天。
    /// 折合金额页所有行用同一个（上下对得齐），和每周用量的图一样按时间排，不按第几项排。
    static func domain(_ lists: [[CostPeriod]], granularity g: CostGranularity, now: Double) -> ClosedRange<Double> {
        let right = max(now, lists.joined().map(\.endEpoch).max() ?? now)
        return (right - (g == .week ? weekSpan : daySpan))...right
    }

    /// 一项在横轴上占的那一段（只算看得见的部分；不到 1 点宽的不画）
    static func slot(start: Double, end: Double, domain: ClosedRange<Double>, width: Double) -> (x0: Double, x1: Double)? {
        let span = domain.upperBound - domain.lowerBound
        guard span > 0, width > 0 else { return nil }
        func x(_ t: Double) -> Double { (t - domain.lowerBound) / span * width }
        let x0 = max(x(start), 0), x1 = min(x(end), width)
        return x1 - x0 >= 1 ? (x0, x1) : nil
    }

    /// 按天看时隔几天写一个日期：一天的宽度乘它至少要放得下一个日期（1、2、7、14 天里最小的那个）
    static func dayLabelStride(slotWidth: Double) -> Int {
        for k in [1, 2, 7, 14] where slotWidth * Double(k) >= dayLabelMinWidth { return k }
        return 14
    }

    /// 第 index 根（从 0 数，一共 count 根）下面写不写日期：从最后一根（今天）往前数，每 stride 根写一个
    static func showsDayLabel(index: Int, count: Int, stride: Int) -> Bool {
        guard index >= 0, index < count, stride > 0 else { return false }
        return (count - 1 - index) % stride == 0
    }

    /// 用量统计页、折合金额页表头的日期（两页的表头共用，和各行的小图同一个时间范围）：从今天往前每隔几周（按天看时每隔几天）一个。
    /// 位置按时间算，挨着两头的往里挪到 edge（字不出这一栏）；离右边那个不到 dayLabelMinWidth 的不写。按周隔 2、3、4、6 周，
    /// 按天隔 7、14 天，取最密、又一个都不用跳过的（今天常常挨着右边、往里挪了，只看一周多宽的话它左边那个会被跳过，隔得不匀）；
    /// 都要跳过时用最稀的。按周从现在往前数；按天从今天那一天的正中间往前数（和下面每天的柱子对齐：横轴的最右边是今天结束的时候）。
    /// 从右往左排，第一个是今天
    static func statsTicks(domain: ClosedRange<Double>, now: Double, width: Double, granularity: CostGranularity = .week,
                           edge: Double = 18) -> [StatsTick] {
        let span = domain.upperBound - domain.lowerBound
        guard span > 0, span.isFinite, now.isFinite, width > 2 * edge else { return [] }
        let start = granularity == .week ? now : domain.upperBound - day / 2
        let strides = granularity == .week ? [2, 3, 4, 6].map { Double($0) * week } : [7, 14].map { Double($0) * day }
        var out: [StatsTick] = []
        for step in strides {
            out = []
            var t = start, skipped = false
            while t >= domain.lowerBound {
                let x = min(max((t - domain.lowerBound) / span * width, edge), width - edge)
                if out.last.map({ $0.x - x >= dayLabelMinWidth }) ?? true {
                    out.append(StatsTick(epoch: t, x: x))
                } else {
                    skipped = true
                }
                t -= step
            }
            if !skipped { break }
        }
        return out
    }

    /// 折合金额页一行下面列哪几台设备（看所有设备时）：用过这个账号的（cca 给的 `used`；3.7.4 及以前的 cca 只为诊断列出来的那种是 false，不列）
    static func listedDevices(_ c: AccountCost) -> [CostDevice] {
        c.devices.filter(\.used)
    }

    /// 折合金额页一行下面要不要列各台设备（看所有设备时）：列的设备至少两台（只有一台时和整个账号一样）
    static func listsDevices(_ c: AccountCost?) -> Bool {
        (c.map(listedDevices)?.count ?? 0) >= 2
    }

    // MARK: 按模型

    /// 按模型分开的（cca 给的 `models`）：看所有设备是整个账号的，本机、另一台设备是那一台的（那台设备没有这个账号的记录时是空的）。
    /// 旧版 cca 没给时是 nil（不显示按模型的那一块）
    static func models(_ c: AccountCost, scope: CostScope) -> [CostModelRow]? {
        guard let all = c.models else { return nil }
        guard scope != .all else { return all }
        return device(c, scope: scope)?.models ?? []
    }

    /// 按模型的那一块列哪几行：这一段（按周：列出的周期；按天：30 天）里有用量的。按周照 cca 排的顺序；按天按 30 天的金额、请求数
    /// 从多到少重新排（一样多照 cca 的顺序），没有按模型记下的那一项照旧在最后
    static func modelRows(_ rows: [CostModelRow], granularity g: CostGranularity) -> [CostModelRow] {
        let shown = rows.filter { !$0.range(g).isEmpty }
        guard g == .day else { return shown }
        let named = shown.enumerated().filter { $0.element.model != nil }.sorted { a, b in
            let x = a.element.days, y = b.element.days
            if x.usd != y.usd { return x.usd > y.usd }
            if x.requests != y.requests { return x.requests > y.requests }
            return a.offset < b.offset
        }
        return named.map(\.element) + shown.filter { $0.model == nil }
    }

    /// 一行的条有多长（0…1）：这一行的金额占这几行加起来的多少；都没有金额（都没有公开价格）时都是 0
    static func modelShare(_ row: CostModelRow, of rows: [CostModelRow], granularity g: CostGranularity) -> Double {
        let total = rows.reduce(0) { $0 + $1.range(g).usd }
        return total > 0 ? min(max(row.range(g).usd / total, 0), 1) : 0
    }

    // MARK: 认不出账号

    /// 折合金额页「认不出账号」那一组看谁的：所有设备的（cca 给的 `unattributed.cost`），本机、另一台设备时那一台在里面才列
    /// （它没有这种用量时不列这一组）。cca 没给（旧版 cca、哪台设备都没有这种用量）时是 nil
    static func orphan(_ total: CostTotal?, scope: CostScope) -> AccountCost? {
        guard let c = total?.unattributed?.cost else { return nil }
        return scope == .all || device(c, scope: scope) != nil ? c : nil
    }

    /// 「认不出账号」那一组下面要不要列各台设备（看所有设备时）：有这种用量的设备至少两台
    static func listsOrphanDevices(_ c: AccountCost?, scope: CostScope) -> Bool {
        scope == .all && listsDevices(c)
    }

    /// 合计分工具列时最后那一行「无法识别账号」：cca 把它算进了合计（3.9.8～3.9.12 的 `counted`）、看的那一方有这种用量时是那一方的几项，
    /// 不然 nil（以前的、3.9.13 起的 cca 不算进合计，不列）
    static func orphanCounted(_ total: CostTotal?, scope: CostScope) -> CostSummary? {
        guard total?.unattributed?.counted == true, let c = orphan(total, scope: scope) else { return nil }
        return summary(c, scope: scope)
    }

    // MARK: 不在账号列表里的账号

    /// 一组最后那一行「不在列表里的账号」（cca 给的 `removed` 里这个工具的，3.9.8 起）：看所有设备时列，看一台设备时那台用过它们才列
    /// （以前经 Team 同步过的含别的设备上的；3.9.8～3.9.10 的 cca 只有这台设备的，看另一台设备时不列）
    static func removed(_ total: CostTotal?, tool: ToolID?, scope: CostScope) -> CostRemoved? {
        guard let tool, let r = total?.removed.first(where: { $0.tool == tool }) else { return nil }
        return scope == .all || device(r.cost, scope: scope) != nil ? r : nil
    }
}

/// 「会话与评审」页看哪一样（AppModel.sessionsView，记在 App 的设置里，默认用量）：每个会话在做什么、折合多少，还是并行评审评过哪些会话、各自请过谁
enum SessionsView: String, Sendable, CaseIterable {
    case usage, map
}

/// 会话用量页怎么排（AppModel.costSessionOrder，记在 App 的设置里，默认按时间）：按时间是 cca 给的 `cost_sessions`（最后一条回复新的在前），
/// 按金额是 `cost_sessions_by_usd`（近 30 天的会话里金额最多的在前，不只是最后使用的那些）。两份都是 cca 挑好、排好的，App 不重排
enum CostSessionOrder: String, Sendable, CaseIterable {
    case time, usd
}

extension StateDoc {
    /// 会话用量页照 order 列的那一份：按金额是 `cost_sessions_by_usd`，cca 没给（旧版 cca）时还是最后使用的那一份
    /// （页面这时不给「按金额」：AppModel.costSessionOrderShown）
    func costSessions(_ order: CostSessionOrder) -> [CostSession]? {
        order == .usd ? costSessionsByUSD ?? costSessions : costSessions
    }
}

/// 会话用量页的一组：一种工具的会话（cca 给的 `cost_sessions` 或者 `cost_sessions_by_usd` 里这个工具的，照 cca 排好的先后：最后一条回复新的在前，
/// 或者金额多的在前；每种工具 cca 最多给 100 个）
struct CostSessionGroup: Identifiable {
    let tool: ToolID
    let sessions: [CostSession]
    var id: ToolID { tool }

    /// 照 tools 的先后分组（App 里列着的、有折合金额的工具，和折合金额页一样）：不在 tools 里的工具的会话不列，没有会话的工具不列
    static func make(_ sessions: [CostSession], tools: [ToolID]) -> [CostSessionGroup] {
        tools.compactMap { t in
            let mine = sessions.filter { $0.tool == t }
            return mine.isEmpty ? nil : CostSessionGroup(tool: t, sessions: mine)
        }
    }
}
