import CcaRemoteKit
import SwiftUI

/// 「折合金额」（Mac App 的 CostStatsPage）：按官方 API 的价格，把各台电脑上每个账号用掉的 token 折成美元放在一起比。不是实际花费：
/// 订阅不按这个收费。和用量统计分开两页：钱没有额度、没有“填满”，图不一样（不画底槽，按纵轴的刻度比高低）。标题下面的右边是看哪台设备
/// （所有设备，或者其中一台：和账号页的「折合金额」共用一个设置）和按周 / 按日。顶上是所有账号加起来的（按周：本周、平均每周、近 12 周合计；
/// 按日：今天、平均每天、近 30 天合计和最近 30 天每天一根柱子；缓存命中率、按模型的；有两种以上工具时分开列），下面每个账号一行（几台电脑上
/// 都有的只列一次；看一台设备时只列它用过的）：名字、平均、合计，最近 12 周每周一根（或者最近 30 天每天一根）的小柱子（所有行同一个时间范围、
/// 同一个纵轴）和本周（今天）；看所有设备、用过它的设备有两台以上时下面缩进列出各台设备。各组最后是各台电脑上不在列表里、cca 管过的账号的
/// 用量（「不在列表里的账号」，算进合计），最下面是各台电脑认不出是哪个账号的用量（「无法识别账号」，不算进合计；一台电脑经几个 Team 配对时
/// 这两样只认一份：Pages.perMachine）。点一行打开账号页的「折合金额」。
/// 数字都是电脑上的 cca 给的（各台设备之间经 Team 的服务器同步过），这里只把几个账号的加起来、排版
struct CostStatsView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let now = ctx.date.timeIntervalSince1970
            let days = model.costDays
            let all = model.hostedAccounts()
            let rows = Pages.costRows(all)
            let hostList = model.hostStatuses()
            let hosts = hostList.compactMap(\.host.cost)
            let shares = Pages.removedShares(hostList, all: all)
            let devices = Pages.costDevices(rows, hosts: hostList, removed: shares)
            let scope = model.costScopeShown(devices)
            let device = scope.key.flatMap { k in devices.first { $0.key == k }?.name }
            let listed = Pages.costListed(rows, scope: scope)
            let orphans = Pages.costOrphans(hostList, scope: scope)
            let removed = Pages.costRemoved(shares, hosts: hostList, scope: scope)
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    VStack(alignment: .leading, spacing: 12) {
                        Text(Self.subtitle(hosts, now: now))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                        if !rows.isEmpty { controls(devices: devices, scope: scope) }
                    }
                    TipCard(id: .costStats, message: "按 Anthropic、OpenAI、Google 官方 API 的价格，把每个账号用掉的 token 折算成美元，方便比较哪个账号用得多；"
                        + "订阅并不按此收费。右边可以选择设备（所有设备或其中一台），以及按周或按天查看。每个账号一行，一根竖条代表一周（或一天），"
                        + "颜色较浅的表示那一项开始时还没有记录；查看所有设备时，用过多台设备的账号会分设备列出。不在列表里的账号（删掉的、"
                        + "Team 不再分配而移出的，别的设备上的第三方 API 账号）的用量也计入合计，列在各组最后；无法识别账号的用量单独列在最下面，不计入合计；"
                        + "不经 cca 登录的账号不计入。"
                        + "点击一行查看这个账号的柱状图。"
                        + "每个会话在做什么、各折合多少在下面的「会话与评审」里。")
                    if model.fetchedAt == nil, all.isEmpty {
                        HStack(spacing: 8) { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }
                    } else if rows.isEmpty {
                        Text(hosts.isEmpty
                             ? "电脑上的 cca 还没有上传折合金额：更新到最新版、统计一次后就会显示（电脑上关闭了折合金额时不显示）。"
                             : "还没有 Claude、ChatGPT、Gemini 账号。")
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                        // 折合金额关着、没有能统计的账号时：并行评审开着、有评审过的会话的，照样去得了「会话与评审」（那一页就是评审导图）
                        if Pages.reviewsInUse(hostList) { CostSessionsEntry() }
                    } else {
                        CostSessionsEntry()
                        VStack(alignment: .leading, spacing: 10) {
                            CostTotalTile(rows: listed, removed: removed, scope: scope, device: device, days: days, now: now,
                                          review: hostList.compactMap { $0.host.costReview?.model }.first)
                            if hosts.contains(where: \.scanning) {
                                HStack(spacing: 8) {
                                    ProgressView()
                                    Text("电脑正在统计：首次需要读取全部会话记录，可能需要一些时间。")
                                }
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            }
                            notes(rows: rows, hostList: hostList, orphans: orphans, removed: removed, scope: scope, device: device)
                            Text(Texts.costFootnote(Pages.groups(rows).map(\.tool), pricesDate: hosts.map(\.pricesDate).max()))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        let scale = CostScale.make(listed, orphans: orphans, removed: removed, scope: scope, days: days, now: now)
                        VStack(alignment: .leading, spacing: 8) {
                            if listed.isEmpty, removed.isEmpty, let device {
                                Text(Texts.costNoAccounts(device))
                                    .foregroundStyle(.secondary)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            if !listed.isEmpty || !orphans.isEmpty || !removed.isEmpty {
                                StatsRoom { tall in
                                    VStack(alignment: .leading, spacing: 8) {
                                        CostHeader(scale: scale.tall(tall), now: now)
                                        ForEach(Pages.costGroups(listed, removed: removed)) { g in
                                            CostGroup(group: g, removed: removed.filter { $0.tool == g.tool }, scale: scale.tall(tall), now: now)
                                        }
                                        if !orphans.isEmpty {
                                            CostOrphanGroup(orphans: orphans, scale: scale.tall(tall), now: now)
                                        }
                                    }
                                }
                            }
                        }
                        UploadedLine(now: now)
                    }
                }
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 30)
                .pageColumn()
            }
        }
        .navigationTitle("折合金额")
        .refreshable { await model.fetch() }
        .toolbar { PageToolbar(mark: { CostMark(size: 22) }) }
    }

    /// 「刷新」、看哪台设备、按周按日：一行放不下（系统的字号大、设备的名字长、手机窄）时「刷新」自己占一行，还放不下时一样一行，不把它们挤成省略号
    private func controls(devices: [CostDeviceEntry], scope: CostScope) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                refresh
                Spacer(minLength: 0)
                picker(devices, scope: scope)
                CostGranularityPicker()
            }
            VStack(alignment: .leading, spacing: 10) {
                refresh
                HStack(spacing: 12) {
                    picker(devices, scope: scope)
                    CostGranularityPicker()
                }
            }
            VStack(alignment: .leading, spacing: 10) {
                refresh
                picker(devices, scope: scope)
                CostGranularityPicker()
            }
        }
    }

    @ViewBuilder
    private func picker(_ devices: [CostDeviceEntry], scope: CostScope) -> some View {
        if devices.count >= 2 { CostScopePicker(options: devices.map(\.option), shown: scope) }
    }

    /// 让这台手机远程管理的电脑：请它们立即统计（Mac App 的「刷新」：并与各账号的其他设备同步）
    @ViewBuilder
    private var refresh: some View {
        let managed = model.peers.filter { model.manageable($0) && model.status($0)?.cost != nil }
        if !managed.isEmpty {
            let ready = managed.filter { model.manageBlocked($0) == nil }
            ManageAction(title: "刷新", busyTitle: "刷新中…", systemImage: "arrow.clockwise",
                         busy: managed.contains { model.managingOp(on: $0) == .cost },
                         blocked: ready.isEmpty ? managed.compactMap { model.manageBlocked($0) }.first : nil,
                         hint: "请电脑立即统计，并与各账号的其他设备同步") {
                for p in ready { model.manage(.cost, on: p) }
            }
        }
    }

    /// 合计下面的几句（Mac App 的 costUnattributed、「不在列表里的账号」那一行的提示、账号太多没放的）：有「不在列表里的账号」的说那是什么、
    /// 也算进了合计（Mac 上鼠标指着那一行时说），放了「无法识别账号」那一组的说不算进合计、单独列在最下面；以前的 cca、账号太多没放那一组的
    /// 电脑只放了近 30 天的金额，照旧说多少、没算进（一台电脑经几个 Team 配对时只算一份；看一台设备时不说：认不出是哪台的）
    @ViewBuilder
    private func notes(rows: [HostedAccount], hostList: [(peer: Peer, host: HostStatus)], orphans: [CostOrphan], removed: [CostRemoved],
                       scope: CostScope, device: String?) -> some View {
        let old = scope == .all
            ? Pages.perMachine(hostList) { $0.orphan == nil && $0.unattributed > 0 }.reduce(0) { n, h in n + (h.host.cost?.unattributed ?? 0) } : 0
        if !removed.isEmpty { info(Texts.costRemovedNote(device)) }
        if !orphans.isEmpty { info(Texts.costOrphanNote(device)) }
        if old > 0 { info(Texts.costUnattributedOld(old)) }
        if rows.contains(where: { $0.host.costLeftOut }) {
            info("有电脑上的账号较多，折合金额没有上传（请在电脑上的 cca App 中查看）。")
        } else if hostList.contains(where: { $0.host.cost?.brief == true }) {
            info("有电脑上的账号较多，按模型、按设备的金额没有上传（请在电脑上的 cca App 中查看）。")
        }
    }

    private func info(_ text: String) -> some View {
        Label(text, systemImage: "info.circle")
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// 标题下面那一句：数字是什么、多久以前统计的（几台电脑时说最近的那一次；Mac App 的 costFreshness：都还没统计过时照实说）
    static func subtitle(_ hosts: [HostCost], now: Double) -> String {
        let what = "按官方 API 价格把每个账号用掉的 token 折算成美元，不是实际花费。"
        if hosts.contains(where: \.scanning) { return what + "电脑正在统计…" }
        guard let at = hosts.compactMap(\.updatedEpoch).max() else { return what + (hosts.isEmpty ? "" : "电脑上还没有统计过。") }
        return what + "电脑上" + Texts.agoPhrase(now - at) + "统计。"
    }
}

/// 所有行共用的：看谁的、按周还是按天，小图的坐标（同一段时间，上下对得齐；同一个纵轴，各行的高低才能比）；字大了右边放不下、数写在名字下面
/// （StatsRoom）
struct CostScale {
    let days: Bool
    var scope: CostScope = .all
    let domain: ClosedRange<Double>
    let top: Double
    var machines = false
    var tall = false

    func tall(_ on: Bool) -> CostScale {
        var s = self
        s.tall = on
        return s
    }

    /// 账号那几行、「不在列表里的账号」「无法识别账号」那几行一起定（Mac App 的 CostStatsScale.make）：横轴照各项的起止（看一台设备时也
    /// 一样），纵轴照画出来的（看一台设备时是那一台的）；各台设备那几行的柱子不比整个账号的高，不用看
    static func make(_ rows: [HostedAccount], orphans: [CostOrphan], removed: [CostRemoved] = [], scope: CostScope, days: Bool,
                     now: Double) -> CostScale {
        let extra = removed.map(\.cost) + orphans.map(\.cost)
        let full = rows.compactMap(\.account.cost) + extra
        let shown = rows.compactMap { $0.account.cost.map { $0.scoped(scope.key) ?? $0 } } + extra
        return CostScale(days: days, scope: scope, domain: CostChart.domain(full.map { $0.periods(days: days) }, days: days, now: now),
                         top: CostChart.niceTop(CostChart.maxUSD(shown.map { $0.periods(days: days) })), machines: Pages.machines(rows) > 1)
    }
}

/// 顶上的合计（Mac App 的 CostTotalTile）：三个数（按周：本周、平均每周、近 12 周合计；按日：今天、平均每天、近 30 天合计）和缓存命中率
/// （几个账号的照 token 先加起来再算：CostChart.combinedHit；算不出来时不写），有两种以上工具时下面按工具分开列；手机窄、四栏放不下时缓存
/// 命中率写在下面一行；系统的字号调大以后再放不下时字小一点、挤紧一点，还放不下时不排成表，一项一行（FigureList）。按日时再下面是最近 30 天每天的柱子（各账号加起来；各账号的周期不一样，所以按周时没有加起来的柱子），点一天，下面那一行
/// 换成那一天的；最下面是按模型的（各账号加起来：CostChart.combinedModels）。看一台设备时都是那一台的。「不在列表里的账号」也算进合计、
/// 算进它那个工具（Mac App 的 cost_total 一样，3.9.8 起）；「无法识别账号」不算进合计（cca 3.9.13 起的 cost_total 一样）
private struct CostTotalTile: View {
    let rows: [HostedAccount]
    var removed: [CostRemoved] = []
    let scope: CostScope
    /// 看的那台设备的名字（读屏）；所有设备是 nil
    let device: String?
    let days: Bool
    let now: Double
    /// Codex 的自动审查用的模型（电脑给的 cost_review）：按模型那一块里估算的说法和新模型分开
    var review: String? = nil
    @State private var picked: Double?
    @Environment(\.dynamicTypeSize) private var size

    private var titles: [String] { days ? ["今天", "平均每天", "近 30 天合计"] : ["本周", "平均每周", "近 12 周合计"] }
    private var hitTitle: String { days ? "近 30 天缓存命中" : "近 12 周缓存命中" }

    /// 这几个账号画的那一份（看一台设备时是那一台的）
    private func shown(_ rows: [HostedAccount]) -> [AccountCost] {
        rows.compactMap { $0.account.cost.map { $0.scoped(scope.key) ?? $0 } }
    }

    /// 几个账号加起来的三个数（美分；平均都算不出来时是 nil）
    private func figures(_ costs: [AccountCost]) -> [Int?] {
        let avg = costs.compactMap { $0.average(days: days) }
        return [costs.reduce(0) { $0 + $1.current(days: days) }, avg.isEmpty ? nil : avg.reduce(0, +),
                costs.reduce(0) { $0 + $1.total(days: days) }]
    }

    var body: some View {
        let costs = shown(rows) + removed.map(\.cost)
        let groups = Pages.costGroups(rows, removed: removed)
            .filter { g in g.rows.contains { $0.account.cost != nil } || removed.contains { $0.tool == g.tool } }
        let tools = groups.count > 1 ? groups.map { g in (g.tool, shown(g.rows) + removed.filter { $0.tool == g.tool }.map(\.cost)) } : []
        let hit = Texts.costCacheHit(CostChart.combinedHit(costs, days: days))
        let bars = days ? CostChart.sumDays(costs.map(\.days)) : []
        let pickedBar = bars.first { $0.id == picked }
        let models = CostChart.combinedModels(costs)
        VStack(alignment: .leading, spacing: 14) {
            ViewThatFits(in: .horizontal) {
                grid(costs, tools: tools, hit: hit, hitColumn: true)
                table(costs, tools: tools, hit: hit)
                // 平常的字号下到这里为止：窄的手机上放不下时数字自己缩小一点
                if size > .large {
                    table(costs, tools: tools, hit: hit, tight: true)
                    FigureList(items: items(costs, tools: tools, hit: hit), stacked: false)
                    FigureList(items: items(costs, tools: tools, hit: hit), stacked: true)
                }
            }
            if bars.contains(where: { $0.cents > 0 }) {
                VStack(alignment: .leading, spacing: 8) {
                    CostBarChart(bars: bars, days: true, domain: CostChart.domain([bars], days: true, now: now),
                                 top: CostChart.niceTop(CostChart.maxUSD([bars])), now: now, picked: $picked)
                        .chartHeight(104)
                    Text(pickedBar.map { Texts.costBarDetail($0, days: true, now: now) } ?? "点一根柱子查看那一天的金额。")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            if models.contains(where: { !$0.range(days: days).isEmpty }) {
                CostModelList(models: models, days: days, other: costs.reduce(0) { $0 + CostChart.modelOther($1, days: days) }, review: review)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Texts.costTotalLabel(device))
        .onChange(of: days) { picked = nil }
        .onChange(of: scope) { picked = nil }
    }

    /// 三栏，缓存命中率在下面一行（会折行，挑排法时不算它多宽：不然一整句不折行要那么宽，总是「放不下」）；tight：挤紧一点
    private func table(_ costs: [AccountCost], tools: [(String, [AccountCost])], hit: String?, tight: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            grid(costs, tools: tools, hit: hit, hitColumn: false, tight: tight)
            if let hit { hitLine(hit, tools: tools).frame(idealWidth: 0, maxWidth: .infinity, alignment: .leading) }
        }
    }

    /// 不排成表时一项一项的（FigureList）
    private func items(_ costs: [AccountCost], tools: [(String, [AccountCost])], hit: String?) -> [FigureList.Item] {
        func text(_ v: Int?) -> String { v.map { Texts.money(cents: $0) } ?? "—" }
        let all = figures(costs)
        let each = tools.map { (name: Texts.toolName($0.0), figures: figures($0.1), hit: Texts.costCacheHit(CostChart.combinedHit($0.1, days: days))) }
        let sums = titles.indices.map { i in FigureList.Item(title: titles[i], total: text(all[i]), tools: each.map { ($0.name, text($0.figures[i])) }) }
        guard let hit else { return sums }
        return sums + [FigureList.Item(title: hitTitle, total: hit, tools: each.compactMap { t in t.hit.map { (t.name, $0) } })]
    }

    /// 三个数（hitColumn 时和缓存命中率一共四栏）：上面一行是说明，下面是金额；分开列时左边多一栏写合计和各个工具；tight：合计那一行的字小一点。
    /// 读屏：每个数自己说是哪一项
    private func grid(_ costs: [AccountCost], tools: [(String, [AccountCost])], hit: String?, hitColumn: Bool, tight: Bool = false) -> some View {
        let hits = hitColumn && hit != nil
        let split = !tools.isEmpty
        return Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: tight ? 8 : 14, verticalSpacing: 6) {
            GridRow {
                if split { Color.clear.gridCellUnsizedAxes([.horizontal, .vertical]) }
                ForEach(titles, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary).accessibilityHidden(true) }
                if hits { Text(hitTitle).font(.caption).foregroundStyle(.secondary).accessibilityHidden(true) }
            }
            GridRow {
                if split { Text("合计").font(.callout).foregroundStyle(.secondary).accessibilityHidden(true) }
                let vs = figures(costs)
                ForEach(titles.indices, id: \.self) { i in
                    FigureValue(text: vs[i].map { Texts.money(cents: $0) } ?? "—", label: (split ? "合计 " : "") + titles[i], big: true, tight: tight)
                }
                if hits { FigureValue(text: hit ?? "—", label: (split ? "合计 " : "") + hitTitle, big: true) }
            }
            ForEach(tools, id: \.0) { t, cs in
                GridRow {
                    Text(Texts.toolName(t)).font(.callout).foregroundStyle(.secondary).lineLimit(1).minimumScaleFactor(0.7)
                        .accessibilityHidden(true)
                    let vs = figures(cs)
                    ForEach(titles.indices, id: \.self) { i in
                        FigureValue(text: vs[i].map { Texts.money(cents: $0) } ?? "—", label: Texts.toolName(t) + " " + titles[i], big: false)
                    }
                    if hits {
                        FigureValue(text: Texts.costCacheHit(CostChart.combinedHit(cs, days: days)) ?? "—", label: Texts.toolName(t) + " " + hitTitle, big: false)
                    }
                }
            }
        }
    }

    /// 四栏放不下时缓存命中率写在下面一行：「近 12 周缓存命中 97.3%」，分开列时后面跟着各个工具的（算不出来的不写）
    private func hitLine(_ hit: String, tools: [(String, [AccountCost])]) -> some View {
        let named = tools.map { (Texts.toolName($0.0), $0.1) }
        let parts = named.compactMap { n, cs in Texts.costCacheHit(CostChart.combinedHit(cs, days: days)).map { n + " " + $0 } }
        let more = parts.isEmpty ? "" : "（" + parts.joined(separator: " · ") + "）"
        return Text("\(Text(hitTitle + " ").foregroundStyle(.secondary))\(Text(hit).fontWeight(.semibold))\(Text(more).foregroundStyle(.secondary))")
            .font(.callout.monospacedDigit())
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(hitTitle)
            .accessibilityValue(hit + (parts.isEmpty ? "" : "；" + parts.joined(separator: "，")))
    }
}

/// 合计里的一个数；big 是合计那一行的，tight 时字小一点
private struct FigureValue: View {
    let text: String
    /// 读屏念的：是哪一项
    let label: String
    let big: Bool
    var tight = false

    var body: some View {
        Text(text)
            .font((!big ? Font.callout : tight ? .callout.weight(.semibold) : .title3.weight(.semibold)).monospacedDigit())
            .foregroundStyle(big ? .primary : .secondary)
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .accessibilityLabel(label)
            .accessibilityValue(text)
    }
}

/// 合计排不成表时（系统的字号大）：一项一块，左边是哪一项、右边是金额，分开列时下面一个工具一行；这样也放不下（stacked）时金额接在说明
/// 后面，放不下的换到下一行。读屏和表里一样，每个数自己说是哪一项
private struct FigureList: View {
    /// 一项（本周、平均每周、合计、缓存命中率）：总数，和各个工具的（分开列时才有；算不出来的缓存命中率不列）
    struct Item {
        let title: String
        let total: String
        let tools: [(name: String, value: String)]
    }

    let items: [Item]
    let stacked: Bool

    var body: some View {
        let split = items.contains { !$0.tools.isEmpty }
        VStack(alignment: .leading, spacing: split ? 12 : 6) {
            ForEach(items, id: \.title) { item in
                VStack(alignment: .leading, spacing: 3) {
                    line(item.title, item.total, label: (split ? "合计 " : "") + item.title, big: true)
                    ForEach(item.tools, id: \.name) { t in line(t.name, t.value, label: t.name + " " + item.title, big: false) }
                }
            }
        }
    }

    @ViewBuilder
    private func line(_ name: String, _ v: String, label: String, big: Bool) -> some View {
        let title = Text(name).font(.callout).foregroundStyle(big ? .primary : .secondary).accessibilityHidden(true)
        let value = FigureValue(text: v, label: label, big: big)
        if stacked {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 10) { title; value }.ownWidth()
                VStack(alignment: .leading, spacing: 0) { title; value }
            }
        } else {
            HStack(alignment: .firstTextBaseline, spacing: 12) { title; Spacer(minLength: 0); value }
        }
    }
}

/// 表头（Mac App 的 CostStatsHeader：账号、时间刻度、平均、本周、合计）：两层，上面「账号」「平均每周 · 合计」对着名字和右上那两个数，
/// 下面是小图的时间刻度（按日时每隔几天一个日期）和「本周」（「今天」）
private struct CostHeader: View {
    let scale: CostScale
    let now: Double

    var body: some View {
        StatsHeaderLayers(right: scale.days ? "平均每天 · 合计" : "平均每周 · 合计", tall: scale.tall) {
            // 按天看时最右边一根就是今天，右边那一栏写着「今天」：刻度上不再写一遍
            StatsTimeScale(domain: scale.domain, now: now, days: scale.days, today: !scale.days || scale.tall).frame(maxWidth: .infinity)
            if !scale.tall { Text(scale.days ? "今天" : "本周").figureColumn(CostColumns.current) }
        }
    }
}

/// 金额那一栏比百分比宽（字大了跟着宽：figureColumn）
enum CostColumns {
    static let current: CGFloat = 70
}

/// 一组（Claude / ChatGPT / Antigravity）：组名和一块底色上的几行（看一台设备时只有它用过的账号）；看所有设备时，用过它的设备有两台以上的
/// 账号下面紧跟着各台设备。最后是各台电脑的「不在列表里的账号」（有才列）
private struct CostGroup: View {
    let group: HostedGroup
    var removed: [CostRemoved] = []
    let scale: CostScale
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.department(group.tool))
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 10)
            VStack(spacing: 0) {
                ForEach(Array(group.rows.enumerated()), id: \.element.id) { i, r in
                    if i > 0 { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
                    CostRow(row: r, scale: scale, now: now)
                }
                ForEach(Array(removed.enumerated()), id: \.element.id) { i, r in
                    if i > 0 || !group.rows.isEmpty { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
                    CostRemovedRow(removed: r, scale: scale, now: now)
                }
            }
            .padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }
}

/// 一个账号一行：点了进账号页的「折合金额」。数字没算全（同步出错、有设备没算进来、很久没同步上来）时名字后面一个橙色的三角；看一台设备时
/// 是那一台的数字（它很久没同步上来时也是一个三角）；看所有设备、用过它的设备有两台以上时下面缩进列出各台设备（小图、数字是那一台的）
private struct CostRow: View {
    let row: HostedAccount
    let scale: CostScale
    let now: Double

    var body: some View {
        let a = row.account
        let full = a.cost
        let c = full.map { $0.scoped(scale.scope.key) ?? $0 }
        let notes = full.map { Texts.costNotes($0, scope: scale.scope, now: now) } ?? []
        let caption = c.map { Texts.costCaption($0, days: scale.days) } ?? (row.host.costLeftOut ? "没有上传" : "还没有记录")
        let devices = listedDevices
        NavigationLink(value: row.ref) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .center, spacing: 10) {
                    AccountAvatar(account: a, size: StatsColumns.avatar)
                    AccountName(row: row, machines: scale.machines, warn: notes.contains(where: \.warning), tall: scale.tall)
                    Spacer(minLength: scale.tall ? 0 : 6)
                    CostRowFigures(cost: c, scale: scale)
                }
                CostRowChart(cost: c, scale: scale, now: now, missing: row.host.costLeftOut ? "电脑上的账号较多，没有上传" : "还没有记录")
                    .padding(.leading, StatsColumns.lead)
                if !devices.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(Array(devices.enumerated()), id: \.offset) { _, d in
                            CostDeviceItem(device: d, scale: scale, now: now)
                        }
                    }
                    .padding(.leading, StatsColumns.lead)
                }
                // 名字后面的橙色三角是为什么（Mac App 鼠标指着时的提示里一条条列着；手机上没有指着，直接写在下面）
                let warnings = notes.filter(\.warning)
                if !warnings.isEmpty {
                    VStack(alignment: .leading, spacing: 3) {
                        ForEach(Array(warnings.enumerated()), id: \.offset) { _, n in CostNoteLine(note: n) }
                    }
                    .padding(.leading, StatsColumns.lead)
                }
            }
            .padding(.horizontal, StatsColumns.inset)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.nonEmpty(a.name) ?? "账号")
        .accessibilityValue(spoken(caption, devices: devices, notes: notes))
        .accessibilityHint("打开这个账号的折合金额")
    }

    /// 下面列出的各台设备：看所有设备、用过它的有两台以上时
    private var listedDevices: [CostDevice] {
        guard scale.scope == .all, let list = row.account.cost?.devices, list.count >= 2 else { return [] }
        return list
    }

    /// 读屏念的：统计那一行、各台设备、提示
    private func spoken(_ caption: String, devices: [CostDevice], notes: [CostNote]) -> String {
        let lines: [String] = devices.map { Texts.costDeviceSpoken($0, days: scale.days) }
        return ([caption] + lines + notes.map(\.text)).joined(separator: "；")
    }
}

/// 账号下面的一台设备：cca 放了这台设备自己的那一份时画它的小图（CostDeviceRow），以前的 cca 只有金额（CostDeviceLine）
private struct CostDeviceItem: View {
    let device: CostDevice
    let scale: CostScale
    let now: Double

    var body: some View {
        if let detail = device.detail {
            CostDeviceRow(device: device, cost: detail, scale: scale, now: now)
        } else {
            CostDeviceLine(device: device, scale: scale, now: now)
        }
    }
}

/// 一行右上：平均（加粗），下面一行小字是合计；字大了放不下时不在这里，写在小图上面（CostRowChart）
private struct CostRowFigures: View {
    let cost: AccountCost?
    let scale: CostScale

    /// 「12 周合计 $9,642」「30 天合计 $3,120」
    static func total(_ c: AccountCost, days: Bool) -> String { (days ? "30 天合计 " : "12 周合计 ") + Texts.money(cents: c.total(days: days)) }

    var body: some View {
        let days = scale.days
        if scale.tall {
            EmptyView()
        } else if let c = cost {
            VStack(alignment: .trailing, spacing: 2) {
                Text("\(Text("平均 ").foregroundStyle(.secondary))\(Text(c.average(days: days).map { Texts.money(cents: $0) } ?? "—").monospacedDigit().fontWeight(.semibold))")
                    .font(.callout)
                Text(Self.total(c, days: days))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        } else {
            Text("—").font(.callout).foregroundStyle(.secondary)
        }
    }
}

/// 一行里的小图和右边的本周（今天）：最近 12 周每周一根或者最近 30 天每天一根（所有行同一个时间范围、同一个纵轴）；没有记录、都是 0 时
/// 写一句。设备那几行矮一点、灰字。字大了放不下时（StatsRoom）本周、平均、合计写在小图上面，小图占满一行
private struct CostRowChart: View {
    let cost: AccountCost?
    let scale: CostScale
    let now: Double
    /// 没有记录时写的
    var missing = "还没有记录"
    var device = false

    var body: some View {
        if scale.tall {
            VStack(alignment: .leading, spacing: device ? 3 : 8) {
                if let c = cost { figures(c) }
                chart
            }
        } else {
            HStack(spacing: StatsColumns.spacing) {
                chart
                Text(cost.map { Texts.money(cents: $0.current(days: scale.days)) } ?? "—")
                    .font((device ? Font.caption : Font.callout).monospacedDigit())
                    .foregroundStyle(cost == nil || device ? .secondary : .primary)
                    .minimumScaleFactor(0.8)
                    .figureColumn(CostColumns.current)
            }
        }
    }

    private var chart: some View {
        let high: CGFloat = device ? 24 : 34
        return Group {
            if let c = cost {
                let bars = c.periods(days: scale.days)
                if bars.contains(where: { $0.cents > 0 }) {
                    CostBarChart(bars: bars, days: scale.days, domain: scale.domain, top: scale.top, compact: true, now: now).frame(height: high)
                } else {
                    note(scale.days ? "最近 30 天没有用量" : "最近 12 周没有用量")
                }
            } else {
                note(missing)
            }
        }
        .frame(maxWidth: .infinity, minHeight: high)
    }

    /// 字大了写在小图上面的几个数
    private func figures(_ c: AccountCost) -> StatsFigures {
        let days = scale.days
        let shown: [(name: String, value: String?)] = [(days ? "今天" : "本周", Texts.money(cents: c.current(days: days))),
                                                       ("平均", c.average(days: days).map { Texts.money(cents: $0) })]
        return device ? StatsFigures(figures: shown + [("合计", Texts.money(cents: c.total(days: days)))], small: true)
            : StatsFigures(figures: shown, note: CostRowFigures.total(c, days: days))
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.caption).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 账号下面的一台设备（看所有设备、用过它的有两台以上时；Mac App 的 CostDeviceRow）：缩进、灰字，小图和数字是这台设备的（cca 排好的：
/// 放上来的那台在前，别的按 30 天的金额从多到少）；很久没同步上来的名字后面一个橙色的钟
private struct CostDeviceRow: View {
    let device: CostDevice
    /// 这台设备上的那一份（CostDevice.detail）
    let cost: AccountCost
    let scale: CostScale
    let now: Double

    var body: some View {
        let d = device
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 5) {
                CostDeviceName(device: d, tall: scale.tall)
                if Texts.costStale(d, now: now) != nil {
                    Image(systemName: "clock.badge.exclamationmark").foregroundStyle(.orange)
                }
                if !scale.tall {
                    Spacer(minLength: 6)
                    Text("平均 " + (cost.average(days: scale.days).map { Texts.money(cents: $0) } ?? "—") + " · 合计 "
                         + Texts.money(cents: cost.total(days: scale.days)))
                        .monospacedDigit()
                        .lineLimit(1)
                        .layoutPriority(1)
                }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            CostRowChart(cost: cost, scale: scale, now: now, device: true)
        }
    }
}

/// 用过这个账号的一台设备（以前的 cca 放上来的：没有这台设备自己的那一份，只有近 12 周、近 30 天的金额）：缩进、灰字；很久没同步上来的
/// 名字后面一个橙色的钟。字大了放不下时（StatsRoom）金额写在名字下面
private struct CostDeviceLine: View {
    let device: CostDevice
    let scale: CostScale
    let now: Double

    var body: some View {
        let d = device, days = scale.days
        let stale = Texts.costStale(d, now: now)
        let money = Text(Texts.money(cents: days ? d.days : d.weeks)).monospacedDigit()
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 5) {
                CostDeviceName(device: d, tall: scale.tall)
                if stale != nil {
                    Image(systemName: "clock.badge.exclamationmark").foregroundStyle(.orange)
                }
                if !scale.tall {
                    Spacer(minLength: 6)
                    money
                }
            }
            if scale.tall { money }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.costDeviceName(d))
        .accessibilityValue(((days ? "近 30 天 " : "近 12 周 ") + Texts.money(cents: days ? d.days : d.weeks)) + (stale.map { "；" + $0 } ?? ""))
    }
}

/// 不是哪个账号的那几行左边的名字（AccountName 的样子，没有套餐）：名字，下面一行小字；字大了右边没有别的，长的折行、不截
private struct PlainName: View {
    let name: String
    let note: String
    let tall: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(name).font(.body.weight(.medium)).lineLimit(tall ? 3 : 1)
            Text(note).font(.caption).foregroundStyle(.secondary).lineLimit(tall ? 3 : 1)
        }
    }
}

/// 一组最后的「不在列表里的账号」（Mac App 的 CostRemovedRow）：一台电脑上不在它账号表里、cca 管过的账号（删掉的、Team 不再分配而移出的）的用量
/// （经 Team 同步过的含别的设备上的），算进了上面的合计。和账号那一行一样的几样，左边是一个人形（没有账号的头像），名字下面是几个账号（几台电脑时后面写是哪台；
/// Mac 上写的是邮箱，电脑不放给手机）。没有账号页，点了不跳转
private struct CostRemovedRow: View {
    let removed: CostRemoved
    let scale: CostScale
    let now: Double

    var body: some View {
        let c = removed.cost
        let caption = Texts.costRemovedCaption(removed.accounts, machine: scale.machines ? removed.peer.name : nil)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .center, spacing: 10) {
                Image(systemName: "person")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: StatsColumns.avatar, height: StatsColumns.avatar)
                    .background(Circle().fill(Color.primary.opacity(0.08)))
                    .accessibilityHidden(true)
                PlainName(name: Texts.costRemovedName, note: caption, tall: scale.tall)
                Spacer(minLength: scale.tall ? 0 : 6)
                CostRowFigures(cost: c, scale: scale)
            }
            CostRowChart(cost: c, scale: scale, now: now)
                .padding(.leading, StatsColumns.lead)
        }
        .padding(.horizontal, StatsColumns.inset)
        .padding(.vertical, 10)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.costRemovedName + "：" + caption)
        .accessibilityValue(Texts.costCaption(c, days: scale.days) + "；已计入合计")
    }
}

/// 「无法识别账号」（Mac App 的 CostOrphanGroup）：各台电脑自己认不出是哪个账号的用量，不算进上面的合计，单独一组放在最下面。一台电脑一行
/// （Mac 上是所有设备加起来的一行、下面分台列；手机上每台电脑只放它自己的那一份）；看一台设备时只有那一台的。小图、数字和账号那几行同一个
/// 纵轴、横轴。不是哪个账号的，点了不跳转
private struct CostOrphanGroup: View {
    let orphans: [CostOrphan]
    let scale: CostScale
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.costOrphanName)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 10)
            VStack(spacing: 0) {
                ForEach(Array(orphans.enumerated()), id: \.element.id) { i, o in
                    if i > 0 { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
                    CostOrphanRow(orphan: o, scale: scale, now: now)
                }
            }
            .padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }
}

/// 「无法识别账号」的一行：和账号那一行一样的几样，左边是一个问号（没有账号的头像）和「未计入合计」（几台电脑时后面写是哪台）
private struct CostOrphanRow: View {
    let orphan: CostOrphan
    let scale: CostScale
    let now: Double

    var body: some View {
        let c = orphan.cost
        let machine = scale.machines && orphan.peer.name != orphan.name ? " · " + orphan.peer.name : ""
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .center, spacing: 10) {
                Image(systemName: "questionmark")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: StatsColumns.avatar, height: StatsColumns.avatar)
                    .background(Circle().fill(Color.primary.opacity(0.08)))
                    .accessibilityHidden(true)
                PlainName(name: orphan.name, note: "未计入合计" + machine, tall: scale.tall)
                Spacer(minLength: scale.tall ? 0 : 6)
                CostRowFigures(cost: c, scale: scale)
            }
            CostRowChart(cost: c, scale: scale, now: now)
                .padding(.leading, StatsColumns.lead)
        }
        .padding(.horizontal, StatsColumns.inset)
        .padding(.vertical, 10)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.costOrphanName + "：" + orphan.name)
        .accessibilityValue(Texts.costCaption(c, days: scale.days) + "；未计入合计")
    }
}
