import SwiftUI

/// 折合金额的柱状图：账号页「折合金额」的大图、折合金额页合计的 30 天（右边写纵轴的刻度、柱子下面写日期、跟着鼠标），
/// 折合金额页每一行的小图（compact：不写日期、不画刻度，所有行同一个横轴、同一个纵轴）。
/// 排法和每周用量的图一样（SlotChart）：一项占它那一段时间，柱子在正中间，鼠标指着的那一列垫一层浅底。
/// 柱子是中性色：不用账号色，也不用用量的绿、橙、红（折了多少钱没有好坏）；开始时还没有记录的那一项（cca 标的 `partial`）
/// 填灰色（和每周用量里没记全的那一周一样）。美元没有上限，所以和每周用量的图不同，画了纵轴：右边三个刻度（0、一半、最高，
/// 最高是 CostChart.niceTop 取的整齐的数）和很淡的横线。数字、哪一项是灰色都是 cca 给的。
struct CostBarChart: View {
    let bars: [CostBar]
    let granularity: CostGranularity
    let domain: ClosedRange<Double>
    /// 纵轴最高到多少（CostChart.niceTop）：折合金额页所有行用同一个，各行的高低才能比
    let top: Double
    var currency = "USD"
    /// 读屏里说不说请求数：cca 只给整个账号的（看所有设备时），本机、一台设备的没有
    var requests = true
    var compact = false
    let now: Double
    /// 鼠标指着的那一项（它的 endEpoch）；给了才跟着鼠标
    var hover: Binding<Double?>?

    /// 柱子的颜色：和每周用量的条差不多重，深浅色下都看得清
    static let barColor = Color.primary.opacity(0.62)
    /// 纵轴刻度的横线：比分隔线还淡
    static let gridColor = Color.primary.opacity(0.08)

    private let topInset: CGFloat = 8
    private let dateRow: CGFloat = 18

    /// 条有多粗：小图和每周用量的小图（6）一样细，大图和每周用量的大图（10）一样；一项太窄时跟着变细
    var body: some View {
        if compact {
            // 横线只画底下那一条（各行的柱子落在同一条线上）
            MiniBars(bars: bars.map { b in
                .init(start: b.startEpoch, end: b.endEpoch, fill: top > 0 ? min(b.usd / top, 1) : 0, color: Self.color(b))
            }, domain: domain, barWidth: 6, base: Self.gridColor).equatable()
        } else {
            let ticks = CostChart.ticks(top: top)
            HStack(alignment: .top, spacing: 8) {
                ZStack {
                    grid(ticks)
                    SlotChart(items: bars, domain: domain, barWidth: 10, topInset: topInset, dateRow: dateRow, hover: hover,
                              label: { label($0, $1, $2) }, accessibility: accessibility) { b in
                        CostColumn(usd: b.usd, top: top, color: Self.color(b))
                    }
                }
                axis(ticks)
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(granularity == .week ? "每周折合金额" : "每天折合金额")
        }
    }

    private static func color(_ b: CostBar) -> Color { b.period.partial ? Meter.dimColor : barColor }

    /// 柱子下面的日期：按周的和每周用量的图一样，一项太窄（换了切法的零头）时不写；按天的从今天往前每隔几天写一个
    /// （一天的宽度乘它放得下一个日期：1、2、7、14 天）
    private func label(_ index: Int, _ bar: CostBar, _ width: CGFloat) -> String? {
        switch granularity {
        case .week:
            return Double(width) >= CostChart.weekLabelMinWidth ? Texts.costLabel(bar.period, granularity: .week) : nil
        case .day:
            // 夏令时的那一天长一点、短一点：按 24 小时的宽度算隔几天，各天才一样
            let span = bar.period.endEpoch - bar.period.startEpoch
            let day = span > 0 ? Double(width) * CostChart.day / span : Double(width)
            let stride = CostChart.dayLabelStride(slotWidth: day)
            return CostChart.showsDayLabel(index: index, count: bars.count, stride: stride)
                ? Texts.costLabel(bar.period, granularity: .day) : nil
        }
    }

    private func accessibility(_ bar: CostBar) -> (label: String, value: String) {
        var value = Texts.money(bar.usd, currency: currency)
        if requests, bar.period.requests > 0 { value += "，\(Texts.grouped(bar.period.requests)) 次请求" }
        if bar.period.partial { value += "，这一项开始时还没有记录" }
        let label = bar.period.current ? (granularity == .week ? "本周至今" : "今天")
            : Texts.costRange(bar.period, granularity: granularity, now: now)
        return (label, value)
    }

    /// 0、一半、最高三条很淡的横线（和柱子同一个纵轴）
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

    /// 右边的刻度：和横线对齐，这一栏的宽是最宽的那个刻度（AxisColumn：账号页「每周用量」的图照它留出同样宽的一栏）
    private func axis(_ ticks: [Double]) -> some View {
        let labels = CostChart.axisLabels(top: top, currency: currency)
        return AxisColumn(labels: labels)
            .frame(maxHeight: .infinity)
        .overlay {
            GeometryReader { g in
                let plot = max(g.size.height - topInset - dateRow, 1)
                ForEach(Array(zip(ticks, labels)), id: \.0) { v, text in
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

/// 一根柱子：和每周用量的条一个形状（两头圆，竖着的 Meter 填的那一段），只是没有底槽（钱没有上限，没有“填满”）。
/// 很少时不至少画一个圆点（竖着的条短，会显得比实际多）：圆头落在实际的高度，按两头圆的形状裁掉多出来的（和每周用量的条一样）。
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

/// 图例：前面是一根小的灰柱子（开始时还没有记录的那一项）
struct CostPartialLegend: View {
    var body: some View {
        HStack(spacing: 6) {
            Capsule().fill(Meter.dimColor)
                .frame(width: 5, height: 12)
                .accessibilityHidden(true)
            Text("颜色较浅的：那一项开始时还没有记录，实际可能更多。")
                .fixedSize(horizontal: false, vertical: true)
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }
}

/// 看哪台设备：账号页「折合金额」的标题、折合金额页的标题上各一个，两页共用一个设置（AppModel.costScope）。
/// 菜单里是所有设备、本机，下面是 cca 列的别的设备（`cost_total.devices`：在哪个账号里用过的，按 30 天的金额从多到少）。
/// 账号页的只列用过这个账号的（CostChart.menuDevices：别的 Team 的设备不出现在这个账号下），选的那台没用过这个账号时
/// 这一页看所有设备（AppModel.costScopeShown(for:)）
struct CostScopePicker: View {
    /// 哪一页的：折合金额页（所有账号）、账号页（这个账号的折合金额）
    enum Page {
        case stats
        case account(AccountCost?)
    }

    @Environment(AppModel.self) private var model
    let page: Page

    /// 分隔线下面列哪几台
    private var menuDevices: [CostTotalDevice] {
        let total = model.state?.costTotal
        switch page {
        case .stats: return total?.otherDevices ?? []
        case .account(let c): return CostChart.menuDevices(total, account: c)
        }
    }

    /// 菜单上选着的：这一页实际看的
    private var shown: CostScope {
        switch page {
        case .stats: return model.costScopeShown
        case .account(let c): return model.costScopeShown(for: c)
        }
    }

    private var helpText: String {
        let others: String
        if case .account = page { others = "用过这个账号的设备，只统计那台设备上的用量" } else { others = "只统计那台设备上的用量" }
        return "所有设备：整个账号在各设备上的合计；本机：只统计这台设备上的用量；其他设备：" + others
    }

    var body: some View {
        let others = menuDevices
        Picker("选择设备", selection: Binding(get: { shown }, set: { model.costScope = $0 })) {
            Text("所有设备").tag(CostScope.all)
            Text("本机").tag(CostScope.me)
            if !others.isEmpty {
                Divider()
                ForEach(others) { d in
                    Text(Texts.costMenuName(d)).tag(CostScope.device(d.id))
                }
            }
        }
        .pickerStyle(.menu)
        .labelsHidden()
        .fixedSize()
        .help(helpText)
    }
}

/// 按周还是按天看：同上，两页共用一个设置（AppModel.costGranularity）
struct CostGranularityPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker("按周还是按天", selection: Binding(get: { model.costGranularity }, set: { model.costGranularity = $0 })) {
            Text("周").tag(CostGranularity.week)
            Text("日").tag(CostGranularity.day)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
        .help("周：最近 12 周和本周；日：最近 30 天")
    }
}

/// 按模型分开的金额（cca 给的 `models[]`，3.6.8 起；旧版 cca 没有，不显示）：账号页「折合金额」、折合金额页合计那一块里。
/// 一个模型一行：名字、一根细条（这一行的金额占这几行加起来的多少；中性色，和折合金额的柱子一样）、金额（都没有公开价格的写
/// 「没有公开价格」，cca 的价格表里还没有、按同系列估算的新模型前面加「≈」，列表下面说一句）、请求数、输入和输出的 token（cca 给了
/// token 时：放得下排成两栏，窗口窄时写在名字下面一行）、缓存命中率（3.7.6 起 cca 给的 `cache_hit`；一行都没有时不留这一栏）。
/// 按周看是列出的周期（近 12 周）的，按天看是 30 天的；没有按模型记下的那一部分在最后、灰字。数字都是 cca 给的，App 只挑那一段、排版（rows 是
/// CostChart.modelRows 挑好、排好的）。details（账号页显示细节时）：名字下面一行小字再写缓存读、缓存写（排不下两栏时四样都写）
struct CostModelList: View {
    let rows: [CostModelRow]
    let granularity: CostGranularity
    let currency: String
    var details = false
    /// Codex 的自动审查用的模型（state 的 `config.cost_review.model`）：估算的说法和新模型分开
    var review: String?

    var body: some View {
        if !rows.isEmpty {
            let hits = rows.contains { $0.range(granularity).cacheHit != nil }
            let tokens = rows.contains { Texts.costModelTokens($0.range(granularity)) != nil }
            VStack(alignment: .leading, spacing: 6) {
                Text(Texts.costModelsTitle(granularity))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .accessibilityAddTraits(.isHeader)
                // 输入、输出放得下时排成两栏（和金额、请求数一样右对齐，上下好比较），窗口窄时写在名字下面那一行
                ViewThatFits(in: .horizontal) {
                    list(hits: hits, columns: tokens)
                    list(hits: hits, columns: false)
                }
                .font(.callout.monospacedDigit())
                if let note = Texts.costEstimated(rows, granularity: granularity, review: review) {
                    Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// 各模型一行；columns：输入、输出排成两栏（名字至少留 140 点，再长的从中间截）
    private func list(hits: Bool, columns: Bool) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            ForEach(rows) { r in
                let x = r.range(granularity)
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 12) {
                        Text(Texts.costModelName(r))
                            .lineLimit(1)
                            .truncationMode(.middle)
                            .foregroundStyle(r.model == nil ? .secondary : .primary)
                            .frame(idealWidth: columns ? 140 : nil, maxWidth: .infinity, alignment: .leading)
                        CostShareBar(fraction: CostChart.modelShare(r, of: rows, granularity: granularity))
                            .frame(width: 80)
                        Text(Texts.costModelMoney(x, currency: currency, estimated: r.pricedAs != nil))
                            .foregroundStyle(x.allUnpriced || r.model == nil ? .secondary : .primary)
                            .frame(width: 96, alignment: .trailing)
                        Text(Texts.costModelRequests(x))
                            .foregroundStyle(.secondary)
                            .frame(width: 84, alignment: .trailing)
                        if columns {
                            Text(Texts.costModelInput(x))
                                .foregroundStyle(.secondary)
                                .frame(width: 72, alignment: .trailing)
                            Text(Texts.costModelOutput(x))
                                .foregroundStyle(.secondary)
                                .frame(width: 72, alignment: .trailing)
                        }
                        if hits {
                            Text(Texts.costModelHit(x))
                                .foregroundStyle(.secondary)
                                .frame(width: 84, alignment: .trailing)
                        }
                    }
                    if let t = Texts.costModelTokenLine(x, columns: columns, details: details) {
                        Text(t)
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                }
                .lineLimit(1)
                .help(Texts.costModelHelp(r, granularity: granularity, currency: currency, review: review))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Texts.costModelName(r))
                .accessibilityValue(Texts.costModelValue(r, granularity: granularity, currency: currency))
            }
        }
    }
}

/// 按模型那一块的细条：这一行的金额占多少（没有底槽：和折合金额的柱子一样只画有的那一段；很少时至少一个圆点那么长）
private struct CostShareBar: View {
    let fraction: Double

    var body: some View {
        GeometryReader { g in
            Capsule().fill(CostBarChart.barColor)
                .frame(width: fraction > 0 ? max(g.size.width * fraction, 4) : 0, height: 5)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        }
        .frame(height: 10)
        .accessibilityHidden(true)
    }
}

/// 同步的状态、还没算进来的设备（cca 给的，Texts.costNotes 写成一句一句的）：要处理的橙色，别的灰字
struct CostNoteLine: View {
    let note: CostNote

    var body: some View {
        Label(note.text, systemImage: note.warning ? "exclamationmark.triangle" : "info.circle")
            .font(.caption)
            .foregroundStyle(note.warning ? Color.orange : Color.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// 账号页的「折合金额」（官方账号的在「每周用量」下面，第三方 API 账号的在 API key 下面；cca 说这个账号有（`can.cost`）、cca 也有
/// 折合金额时才显示）：
/// 这个账号（所有设备加起来，或者只算设备菜单里选的那一台）最近 12 周每周、最近 30 天每天按官方 API 的价格折成多少美元。不是实际花费：订阅不按这个收费。
/// 标题右边是多久以前统计的、看哪台设备、按周 / 按日（这两个和折合金额页共用）和「刷新」。图下面一行是统计（鼠标指着一根柱子时换成那一项的细节），
/// 再下面按模型分开列（CostModelList），然后是同步的提示，显示细节时多几行（token、没有公开价格的模型、从什么时候开始有记录、上次同步）；最下面一直有一行小字：
/// 按谁的价格折算、价格表是哪天的。数字都是 cca 给的（PROTOCOL 2.2 的 `cost`），App 只排版。
struct CostSection: View {
    @Environment(AppModel.self) private var model
    @Environment(Guide.self) private var guide
    let account: Account
    /// 鼠标指着的那一项（命令行工具编不了 @State 宏：State 类型直接用）
    private let hover = State<Double?>(initialValue: nil)

    /// 折合金额页点了一行时滚到这里（ScrollViewReader 的 id）
    static let anchor = "cost"

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let now = ctx.date.timeIntervalSince1970
            VStack(alignment: .leading, spacing: 12) {
                SectionHeader("折合金额") { header(now: now) }
                content(now: now)
            }
        }
    }

    // MARK: 标题右边

    @ViewBuilder
    private func header(now: Double) -> some View {
        let c = account.cost
        let scan = model.state?.costTotal?.scan
        Group {
            if model.costRefreshing || model.costScanning {
                ProgressView().controlSize(.small)
            } else if let text = Texts.costFreshness(scan, now: now) {
                Text(text)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .lineLimit(1)
            }
        }
        .layoutPriority(-1)   // 放不下时先让它省略，按钮不挤
        if c != nil {
            CostScopePicker(page: .account(c))
            CostGranularityPicker()
        }
        SectionAction(model.costRefreshing ? "刷新中…" : "刷新", systemImage: "arrow.clockwise") { model.refreshCost() }
            .disabled(model.costRefreshing)
            .help("立即统计，并与这个账号的其他设备同步")
    }

    // MARK: 内容

    @ViewBuilder
    private func content(now: Double) -> some View {
        let total = model.state?.costTotal
        VStack(alignment: .leading, spacing: 10) {
            if let c = account.cost {
                tile(c, now: now)
            } else {
                emptyTile(scanning: model.costScanning, never: total?.scan.state == .never)
            }
            if let f = model.costFailure {
                Label(f, systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Text(Texts.costFootnote([account.tool], pricesDate: account.cost?.pricesDate ?? total?.pricesDate))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func tile(_ c: AccountCost, now: Double) -> some View {
        let g = model.costGranularity
        let scope = model.costScopeShown(for: c)
        let bars = CostChart.bars(c, granularity: g, scope: scope)
        let hovered = bars.first { $0.id == hover.wrappedValue }
        return VStack(alignment: .leading, spacing: 10) {
            if CostChart.charted(bars) {
                CostBarChart(bars: bars, granularity: g,
                             domain: CostChart.domain([CostChart.periods(c, g)], granularity: g, now: now),
                             top: CostChart.niceTop(CostChart.maxUSD([bars])), currency: c.currency, requests: scope == .all,
                             now: now, hover: hover.projectedValue)
                    .frame(height: 128)
                Text(hovered.map { Texts.costBarDetail($0, granularity: g, scope: scope, currency: c.currency, now: now) }
                     ?? Texts.costCaption(CostChart.summary(c, scope: scope), granularity: g, currency: c.currency))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .fixedSize(horizontal: false, vertical: true)
                // 图例：鼠标指着一项时也留着，这一块不变高矮
                if bars.contains(where: { $0.period.partial && $0.usd > 0 }) { CostPartialLegend() }
                if let rows = CostChart.models(c, scope: scope) {
                    CostModelList(rows: CostChart.modelRows(rows, granularity: g), granularity: g, currency: c.currency,
                                  details: guide.showDetails, review: model.costReview?.model)
                        .padding(.top, 4)
                }
            } else {
                Text(Texts.costNoUsage(scope, total: model.state?.costTotal, granularity: g))
                    .foregroundStyle(.secondary)
            }
            ForEach(Array(Texts.costNotes(c, scope: scope, now: now).enumerated()), id: \.offset) { _, n in
                CostNoteLine(note: n)
            }
            if guide.showDetails { details(c, bars: bars, hovered: hovered, scope: scope, granularity: g, now: now) }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }

    /// 显示细节时：指着的那一项（没指着时是本周 / 今天）的 token（cca 只给整个账号的：看所有设备时才有）、没有公开价格的模型、
    /// 从什么时候开始有记录、上次同步
    @ViewBuilder
    private func details(_ c: AccountCost, bars: [CostBar], hovered: CostBar?, scope: CostScope,
                         granularity g: CostGranularity, now: Double) -> some View {
        let bar = hovered ?? bars.last(where: \.period.current)
        VStack(alignment: .leading, spacing: 4) {
            if scope == .all, let bar, let t = bar.period.tokens, t.total > 0 {
                let when = hovered == nil || bar.period.current ? (g == .week ? "本周至今" : "今天")
                    : Texts.costRange(bar.period, granularity: g, now: now)
                Text(when + "的 token：" + Texts.costTokens(t))
            }
            if let u = Texts.costUnpriced(c.unpricedModels, requests: c.summary.unpricedRequests) { Text(u) }
            if let since = c.sinceEpoch { Text(Texts.costSince(since, tool: account.tool, now: now)) }
            if let at = c.sync?.checkedEpoch { Text(Texts.costSynced(at, now: now)) }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .monospacedDigit()
        .fixedSize(horizontal: false, vertical: true)
    }

    /// 还没有记录：正在统计（第一次要把会话记录全读一遍）时说一声，否则说用过以后会有
    /// scanning：第一次统计还没做完；never：还没统计过、也没在统计（上次没统计成，或者用户走开了）
    private func emptyTile(scanning: Bool, never: Bool) -> some View {
        Group {
            if scanning {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("正在统计：首次需要读取全部会话记录，可能需要一些时间。")
                }
            } else {
                Text(never ? Texts.costNotScanned : Texts.costEmpty(account.tool))
            }
        }
        .foregroundStyle(.secondary)
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }
}
