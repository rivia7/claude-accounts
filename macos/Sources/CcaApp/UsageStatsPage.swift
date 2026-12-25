import SwiftUI

/// 用量统计（侧栏的「用量统计」）：所有官方账号每周用了多少放在一起比，Claude、ChatGPT、Antigravity 各一组（和总览一样的顺序；第三方 API
/// 账号没有订阅的额度，不在这里）。每个账号一行（Antigravity 的额度分几组，每组一行：StatsLine）：头像和名字、最近 12 周的小柱状图
/// （所有行同一个时间范围，上下对得齐）、平均每周用到多少和几周用完 / 没用到一半、本周到现在。点一行进这个账号的页面。
/// 数字都是 cca 算好的（usage_weeks、usage_weeks_groups），App 只排版。
/// 按官方 API 的价格折成多少美元是另一页（侧栏的「折合金额」，CostStatsPage）：钱没有额度、没有填满，图不一样。
struct UsageStatsPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollView {
            TimelineView(.periodic(from: .now, by: 60)) { ctx in
                let now = ctx.date.timeIntervalSince1970
                let groups = model.officialGroups().filter { !$0.accounts.isEmpty }
                let accounts = groups.flatMap(\.accounts)
                let lines = accounts.flatMap(StatsLine.lines)
                let lists = lines.map { $0.weeks?.weeks ?? [] }
                let scale = StatsScale(domain: WeeklyChart.domain(lists, now: now), top: WeeklyChart.scaleTop(lists))
                VStack(alignment: .leading, spacing: 26) {
                    header(lines, now: now)
                    TipCard(id: .usageStats, title: "这一页怎么看",
                            message: "每个账号一行（Gemini 的每组额度各一行），一根竖条代表一周：填得越满用得越多，填满表示这一周的额度已用完；灰色的那一周最后一天没有数据，实际可能更多。"
                                + "右边是平均每周的用量、用完的周数、不到一半的周数，以及本周至今的用量。点击一行查看这个账号的详情。")
                    if model.state == nil {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.small)
                            Text("正在读取账号…").foregroundStyle(.secondary)
                        }
                    } else if accounts.isEmpty {
                        Text("还没有 Claude、ChatGPT、Gemini 账号。第三方 API 账号没有订阅的额度，不在这里统计。")
                            .foregroundStyle(.secondary)
                    } else {
                        VStack(alignment: .leading, spacing: 8) {
                            StatsHeader(domain: scale.domain, now: now)
                            ForEach(groups) { g in
                                StatsGroup(group: g, scale: scale, now: now)
                            }
                        }
                    }
                }
                .padding(.top, 24)
                .padding(.bottom, 36)
                .pageColumn()
            }
        }
        .navigationTitle("用量统计")
    }

    /// 标题和一句说明：数字从哪来、从什么时候开始记
    private func header(_ lines: [StatsLine], now: Double) -> some View {
        let since = lines.compactMap { $0.weeks?.sinceEpoch }.min()
        return VStack(alignment: .leading, spacing: 6) {
            StatsPageTitle(text: "用量统计")
            Text(since.map { "最近 12 周每周用了多少额度。" + Texts.weeksSince($0, now: now) + "，cca 每次查询用量时更新。" }
                    ?? "还没有记录：cca 每次查询用量时会记录本周的用量，满一周后这里就会显示统计。")
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 用量统计页的一行：一个账号；Antigravity 的账号是它的一组额度（cca 每组各记一份每周用量：usage_weeks_groups），
/// 还没有记录时也是一行（「还没有记录」）
private struct StatsLine: Identifiable {
    let account: Account
    /// Antigravity 的一组（组名、这一组的每周用量）；别的工具、还没有记录的 Antigravity 账号是 nil
    let group: GroupWeeks?

    var weeks: UsageWeeks? { group?.weeks ?? account.usageWeeks }
    var id: String { account.stableID + "#" + (group?.id ?? "") }

    static func lines(_ a: Account) -> [StatsLine] {
        guard let groups = a.usageWeeksGroups, !groups.isEmpty else { return [StatsLine(account: a, group: nil)] }
        return groups.map { StatsLine(account: a, group: $0) }
    }
}

/// 统计页（用量统计、折合金额……）的大标题：读 state 时后面转个圈（busy 是别的事：照它）
struct StatsPageTitle: View {
    @Environment(AppModel.self) private var model
    let text: String
    var busy: Bool?

    var body: some View {
        HStack(spacing: 10) {
            Text(text).font(.system(size: 24, weight: .semibold)).fixedSize()
            if busy ?? model.stateLoading { ProgressView().controlSize(.small) }
        }
        .accessibilityAddTraits(.isHeader)
    }
}

/// 所有行的小图共用的坐标：同一段时间（上下对得齐）、同一个纵轴高度（各行的高低才能比）
private struct StatsScale {
    let domain: ClosedRange<Double>
    let top: Double
}

/// 每一行的几栏有多宽（表头和各组的行共用，上下对齐；小图占剩下的宽度）
private enum StatsColumns {
    static let name: CGFloat = 210
    static let average: CGFloat = 150
    static let current: CGFloat = 64
    static let spacing: CGFloat = 18
    /// 行的左右内边距
    static let inset: CGFloat = 14
}

/// 表头：账号、小图的时间刻度（从今天往前每隔几周一个日期，最右边是今天）、平均每周、本周。
private struct StatsHeader: View {
    let domain: ClosedRange<Double>
    let now: Double

    var body: some View {
        HStack(spacing: StatsColumns.spacing) {
            Text("账号").frame(width: StatsColumns.name, alignment: .leading)
            StatsTimeScale(domain: domain, now: now)
                .frame(maxWidth: .infinity)
            Text("平均每周").frame(width: StatsColumns.average, alignment: .trailing)
            Text("本周").frame(width: StatsColumns.current, alignment: .trailing)
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .frame(height: 16)
        .padding(.horizontal, StatsColumns.inset)
        .accessibilityHidden(true)
    }
}

/// 表头里小图上面的时间刻度：从今天往前每隔几周（折合金额按天看时每隔几天）一个日期（这一栏窄时隔得多一点，日期不挤在一起），
/// 最右边是今天（用量统计页、折合金额页的表头共用，和各行的小图同一个时间范围）。写哪几个、写在哪由 CostChart.statsTicks 算
struct StatsTimeScale: View {
    let domain: ClosedRange<Double>
    let now: Double
    var granularity: CostGranularity = .week

    var body: some View {
        GeometryReader { geo in
            let ticks = CostChart.statsTicks(domain: domain, now: now, width: Double(geo.size.width), granularity: granularity)
            ForEach(Array(ticks.enumerated()), id: \.offset) { i, tick in
                Text(i == 0 ? "今天" : Self.day(back: ticks[0].epoch - tick.epoch, now: now))
                    .fixedSize()
                    .position(x: CGFloat(tick.x), y: geo.size.height / 2)
            }
        }
    }

    /// 往前第几天的日期：按日历从今天往回数整天（不直接拿刻度的时间换算：演示数据平移过的一天不从零点开始，换算出来会差一天，
    /// 和下面柱子的日期对不上）
    private static func day(back seconds: Double, now: Double) -> String {
        let cal = Calendar.current
        let today = Date(timeIntervalSince1970: now)
        let d = cal.date(byAdding: .day, value: -Int((seconds / 86400).rounded()), to: today) ?? today.addingTimeInterval(-seconds)
        let c = cal.dateComponents([.month, .day], from: d)
        return "\(c.month ?? 0)/\(c.day ?? 0)"
    }
}

/// 一组（Claude / ChatGPT / Antigravity）：组名和一块底色上的几行
private struct StatsGroup: View {
    let group: AccountGroup
    let scale: StatsScale
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.department(group.department))
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 10)
            VStack(spacing: 0) {
                ForEach(Array(group.accounts.flatMap(StatsLine.lines).enumerated()), id: \.element.id) { i, line in
                    if i > 0 { Divider().padding(.horizontal, StatsColumns.inset) }
                    StatsRow(line: line, scale: scale, now: now)
                }
            }
            .padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }
}

/// 一个账号（Antigravity 是账号的一组额度）一行：点了进账号页
private struct StatsRow: View {
    @Environment(AppModel.self) private var model
    let line: StatsLine
    let scale: StatsScale
    let now: Double
    /// 鼠标在不在这一行上（命令行工具编不了 @State 宏：State 类型直接用）
    private let hovering = State(initialValue: false)

    var body: some View {
        let a = line.account
        let uw = line.weeks
        let summary = uw.flatMap { Texts.weeksSummary($0.summary) }
        Button { model.show(a.ref) } label: {
            HStack(spacing: StatsColumns.spacing) {
                HStack(spacing: 10) {
                    AccountAvatar(account: a, size: 28, dot: 9)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(a.displayName).font(.body.weight(.medium)).lineLimit(1)
                        // Antigravity 的一组：写是哪一组（套餐在账号页、总览里看）
                        if let g = line.group {
                            Text(g.displayName).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        } else if let plan = nonEmpty(a.plan) {
                            PlanBadge(plan: plan, tier: a.planTier, size: .compact)
                        }
                    }
                }
                .frame(width: StatsColumns.name, alignment: .leading)
                chart(uw)
                    .frame(maxWidth: .infinity)
                    .frame(height: 34)
                average(uw?.summary)
                    .frame(width: StatsColumns.average, alignment: .trailing)
                Text(uw?.current.map { Texts.percent($0.usedPercent) } ?? "—")
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(uw?.current == nil ? .secondary : .primary)
                    .frame(width: StatsColumns.current, alignment: .trailing)
            }
            .padding(.horizontal, StatsColumns.inset)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
            .background(RoundedRectangle(cornerRadius: Radius.inner, style: .continuous)
                .fill(hovering.wrappedValue ? Color.primary.opacity(0.05) : .clear)
                .padding(.horizontal, 4))
        }
        .buttonStyle(.plain)
        .onHover { hovering.wrappedValue = $0 }
        .help(summary ?? "点击查看这个账号的详情")
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(a.displayName + (line.group.map { "，" + $0.displayName } ?? ""))
        .accessibilityValue(summary ?? (uw == nil ? "还没有记录" : "最近 12 周没有记录"))
        .accessibilityHint("打开这个账号的页面")
    }

    @ViewBuilder
    private func chart(_ uw: UsageWeeks?) -> some View {
        if let uw, !uw.weeks.isEmpty {
            WeeklyChart(weeks: uw.weeks, domain: scale.domain, now: now, compact: true, top: scale.top)
        } else {
            Text(uw == nil ? "还没有记录" : "最近 12 周没有记录")
                .font(.caption)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// 「平均 63%」，下面一行小字：几周用完、几周没用到一半
    @ViewBuilder
    private func average(_ s: UsageWeeksSummary?) -> some View {
        if let s, let avg = Texts.weeksAverage(s) {
            VStack(alignment: .trailing, spacing: 2) {
                (Text("平均 ").foregroundStyle(.secondary) + Text(avg).monospacedDigit().fontWeight(.semibold))
                    .font(.callout)
                let notes = Texts.weeksNotes(s)
                if !notes.isEmpty {
                    Text(notes.joined(separator: " · "))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.85)
                }
            }
        } else {
            Text("—").font(.callout).foregroundStyle(.secondary)
        }
    }
}
