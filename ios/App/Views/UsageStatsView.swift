import CcaRemoteKit
import SwiftUI

/// 「用量统计」（Mac App 的 UsageStatsPage）：各台电脑上的官方账号每周用了多少放在一起比，Claude、ChatGPT、Antigravity 各一组（第三方 API
/// 账号没有订阅的额度，不在这里）。几台电脑上都有的账号（同一个 Team）只列一次。每个账号一行（Antigravity 每组额度一行：StatsLine）：头像和名字、
/// 平均每周用到多少和几周用完 / 没用到一半，下面是最近 12 周的小柱状图（所有行同一个时间范围、同一个纵轴，上下对得齐、高低能比）和本周
/// 到现在。点一行进这个账号的页面。数字都是电脑上的 cca 算好的（usage_weeks），这里只排版
struct UsageStatsView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let now = ctx.date.timeIntervalSince1970
            let all = model.hostedAccounts()
            let rows = Pages.statsRows(all)
            let lines = rows.flatMap(Pages.statsLines)
            let lists = lines.map { $0.weeks?.weeks ?? [] }
            let scale = StatsScale(domain: WeeklyChart.domain(lists, now: now), top: WeeklyChart.scaleTop(lists),
                                   machines: Pages.machines(rows) > 1)
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    Text(Self.subtitle(lines, now: now))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    TipCard(id: .usageStats, message: "每个账号一行，一根竖条代表一周：填得越满用得越多，填满表示这一周的额度已用完；灰色的那一周最后一天没有数据，"
                        + "实际可能更多。名字右边是平均每周的用量、用完的周数、不到一半的周数，小图右边是本周至今的用量。点击一行查看这个账号的详情。")
                    if model.fetchedAt == nil, all.isEmpty {
                        HStack(spacing: 8) { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }
                    } else if rows.isEmpty {
                        Text("电脑上还没有 Claude、ChatGPT、Gemini 账号（或电脑还没上传账号状态）。第三方 API 账号没有订阅的额度，不在这里统计。")
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        StatsRoom { tall in
                            VStack(alignment: .leading, spacing: 8) {
                                StatsHeader(scale: scale.tall(tall), now: now)
                                ForEach(Pages.groups(rows)) { g in
                                    StatsGroup(group: g, scale: scale.tall(tall), now: now)
                                }
                            }
                        }
                        if rows.contains(where: { $0.host.weeksLeftOut }) {
                            Label("有电脑上的账号较多，每周用量没有上传（请在电脑上的 cca App 中查看）。", systemImage: "info.circle")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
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
        .navigationTitle("用量统计")
        .refreshable { await model.fetch() }
        .toolbar { PageToolbar(mark: { StatsMark(size: 22) }) }
    }

    /// 标题下面那一句：数字从哪来、从什么时候开始记
    static func subtitle(_ lines: [StatsLine], now: Double) -> String {
        guard let since = lines.compactMap({ $0.weeks?.sinceEpoch }).min() else {
            return "还没有记录：电脑上的 cca 每次查询用量时会记录本周的用量，满一周后这里就会显示统计。"
        }
        return "最近 12 周每周用了多少额度。" + Texts.weeksSince(since, now: now) + "，电脑上的 cca 每次查询用量时更新。"
    }
}

/// 所有行的小图共用的：同一段时间（上下对得齐）、同一个纵轴高度（各行的高低才能比）；有几台电脑（两台以上时一行写上是哪台的）；
/// 字大了右边放不下、数写在名字下面（StatsRoom）
struct StatsScale {
    let domain: ClosedRange<Double>
    let top: Double
    var machines = false
    var tall = false

    func tall(_ on: Bool) -> StatsScale {
        var s = self
        s.tall = on
        return s
    }
}

/// 两个统计页（用量统计、折合金额）的表头、各组：一行放得下名字和右边的几个数时照平常排；系统的字号调大以后放不下时，数写到名字下面
/// （StatsFigures）、小图占满一行，表头只剩日期那一层
struct StatsRoom<Content: View>: View {
    @ViewBuilder let content: (_ tall: Bool) -> Content

    var body: some View { RoomFor(fixed: StatsColumns.fixed, text: StatsColumns.text, content: content) }
}

/// 一行里几栏有多宽（表头和各组的行共用，上下对齐）
enum StatsColumns {
    /// 右边那一栏：本周（今天）；字大了跟着宽（figureColumn）
    static let current: CGFloat = 58
    static let spacing: CGFloat = 10
    static let inset: CGFloat = 14
    /// 头像的宽和它后面的间距：表头的日期、各行的小图从这里开始，和名字对齐
    static let avatar: CGFloat = 28
    static let lead: CGFloat = avatar + 10
    /// 名字和右边的几个数并排要多宽（StatsRoom）：两头的空、头像和间距；平常的字号下左边是套餐的徽章和看得出是哪台的电脑名（120），右边是
    /// 「1 周用完 · 2 周不到一半」（130）
    static let fixed: CGFloat = inset + lead + spacing + inset
    static let text: CGFloat = 250
}

/// 右边写本周（今天）的那一栏，表头和各行一样宽：平常是 plain，字大了跟着宽，「100%」「$1,234」不折行、不缩小
private struct FigureColumn: ViewModifier {
    let plain: CGFloat
    @Environment(\.dynamicTypeSize) private var size

    func body(content: Content) -> some View {
        content.lineLimit(1).frame(width: plain * size.scale(.callout), alignment: .trailing)
    }
}

extension View {
    func figureColumn(_ plain: CGFloat) -> some View { modifier(FigureColumn(plain: plain)) }
}

/// 表头（Mac App 的 StatsHeader：账号、时间刻度、平均每周、本周）：手机上一行分上下两层，表头也是两层：上面「账号」「平均每周」对着名字
/// 和平均，下面是小图的时间刻度（从今天往前每隔几周一个日期）和「本周」
private struct StatsHeader: View {
    let scale: StatsScale
    let now: Double

    var body: some View {
        StatsHeaderLayers(right: "平均每周", tall: scale.tall) {
            StatsTimeScale(domain: scale.domain, now: now).frame(maxWidth: .infinity)
            if !scale.tall { Text("本周").figureColumn(StatsColumns.current) }
        }
    }
}

/// 两层的表头（用量统计、折合金额共用）：上面一层「账号」和名字那一层右边的说明，下面一层对着小图那一层。tall（各行的数写在名字下面，自己说了
/// 是哪一项：StatsRoom）时只有下面一层
struct StatsHeaderLayers<Lower: View>: View {
    let right: String
    let tall: Bool
    @ViewBuilder let lower: () -> Lower
    /// 下面一层的高，跟着字号放大
    @ScaledMetric(relativeTo: .caption2) private var row = 16.0

    var body: some View {
        VStack(spacing: 2) {
            if !tall {
                HStack {
                    Text("账号")
                    Spacer(minLength: 8)
                    Text(right)
                }
                .padding(.horizontal, StatsColumns.inset)
            }
            HStack(spacing: StatsColumns.spacing) { lower() }
                .frame(height: max(row, 16))
                .padding(.leading, StatsColumns.inset + StatsColumns.lead)
                .padding(.trailing, StatsColumns.inset)
        }
        .font(.caption2)
        .foregroundStyle(.secondary)
        .accessibilityHidden(true)
    }
}

/// 统计页（用量统计、折合金额）最下面一行：各台电脑多久以前上传的（手机上的数字是各台电脑各自上传的，时间不一样；Mac 上是本机现算的，
/// 不用说），少传了账号的说一声（和「总览」那一组下面的说法一样）
struct UploadedLine: View {
    @Environment(AppModel.self) private var model
    let now: Double
    /// 只说这一台电脑的（配对编号：只讲一台电脑的那一页）；nil 是各台都说
    var only: String?

    var body: some View {
        let hosts = model.peers.filter { only == nil || $0.pid == only }.compactMap { p in model.status(p).flatMap { $0.off ? nil : (p, $0) } }
        if !hosts.isEmpty {
            Label(Self.text(hosts, now: now), systemImage: "clock")
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// 「电脑 3 分钟前更新」；几台电脑时「「工作」3 分钟前更新；「家里」2 小时前更新（另有 2 个账号未显示）」
    static func text(_ hosts: [(Peer, HostStatus)], now: Double) -> String {
        hosts.map { p, st in
            (hosts.count > 1 ? "「\(p.name)」" : "电脑") + Texts.agoPhrase(max(now - st.putAt, 0)) + "更新"
                + (st.more > 0 ? "（另有 \(st.more) 个账号未显示）" : "")
        }.joined(separator: "；")
    }
}

/// 一组（Claude / ChatGPT）：组名和一块底色上的几行
private struct StatsGroup: View {
    let group: HostedGroup
    let scale: StatsScale
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.department(group.tool))
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 10)
            VStack(spacing: 0) {
                ForEach(Array(group.rows.flatMap(Pages.statsLines).enumerated()), id: \.element.id) { i, line in
                    if i > 0 { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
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
    let line: StatsLine
    let scale: StatsScale
    let now: Double

    private var row: HostedAccount { line.row }

    var body: some View {
        let a = row.account
        let uw = line.weeks
        let summary = uw.flatMap { Texts.weeksSummary($0.summary) }
        let current: String? = uw?.weeks.last(where: \.current).map { Texts.percent($0.usedPercent) }
        NavigationLink(value: row.ref) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .center, spacing: 10) {
                    AccountAvatar(account: a, size: StatsColumns.avatar)
                    AccountName(row: row, machines: scale.machines, group: line.group?.displayName, tall: scale.tall)
                    Spacer(minLength: scale.tall ? 0 : 6)
                    if !scale.tall { average(uw?.summary) }
                }
                if scale.tall { figures(uw?.summary, current: current).padding(.leading, StatsColumns.lead) }
                HStack(spacing: StatsColumns.spacing) {
                    chart(uw)
                        .frame(maxWidth: .infinity, minHeight: 34)
                    if !scale.tall {
                        Text(current ?? "—")
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(current == nil ? .secondary : .primary)
                            .figureColumn(StatsColumns.current)
                    }
                }
                .padding(.leading, StatsColumns.lead)
            }
            .padding(.horizontal, StatsColumns.inset)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel((Texts.nonEmpty(a.name) ?? "账号") + (line.group.map { "，" + $0.displayName } ?? ""))
        .accessibilityValue(summary ?? (uw == nil ? "还没有记录" : "最近 12 周没有记录"))
        .accessibilityHint("打开这个账号的页面")
    }

    /// 字大了写在名字下面的：本周、平均，几周用完、几周没用到一半
    private func figures(_ s: UsageWeeksSummary?, current: String?) -> StatsFigures {
        let average: String? = s.flatMap { Texts.weeksAverage($0) }
        let notes: [String] = s.map { Texts.weeksNotes($0) } ?? []
        return StatsFigures(figures: [("本周", current), ("平均", average)], note: notes.joined(separator: " · "))
    }

    @ViewBuilder
    private func chart(_ uw: UsageWeeks?) -> some View {
        if let uw, !uw.weeks.isEmpty {
            WeeklyChart(weeks: uw.weeks, domain: scale.domain, now: now, compact: true, top: scale.top).frame(height: 34)
        } else {
            Text(uw != nil ? "最近 12 周没有记录" : row.host.weeksLeftOut ? "没有上传" : "还没有记录")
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
                Text("\(Text("平均 ").foregroundStyle(.secondary))\(Text(avg).monospacedDigit().fontWeight(.semibold))")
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

/// 字大了、右边放不下时写在名字下面的几个数（StatsRoom）：「本周 63%」「平均 73%」挨着排，放不下的换到下一行（没有的不写），下面一行小字
struct StatsFigures: View {
    let figures: [(name: String, value: String?)]
    var note: String?
    /// 设备那几行的：小字、灰字
    var small = false

    var body: some View {
        let shown = figures.compactMap { f in f.value.map { (name: f.name, value: $0) } }
        VStack(alignment: .leading, spacing: 2) {
            if !shown.isEmpty {
                ChipFlow(spacing: small ? 10 : 14, lines: 2) {
                    ForEach(shown, id: \.name) { f in
                        Text("\(Text(f.name + " ").foregroundStyle(.secondary))\(Text(f.value).fontWeight(small ? .regular : .semibold))")
                    }
                }
                .font((small ? Font.caption : Font.callout).monospacedDigit())
                .foregroundStyle(small ? .secondary : .primary)
            }
            if let note, !note.isEmpty {
                Text(note).font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 一行左边的名字：名字，下面是套餐（和几台电脑时是哪台电脑的；几台电脑上都有的不写）；用量统计页上 Antigravity 的一组写组名，不写套餐
struct AccountName: View {
    let row: HostedAccount
    let machines: Bool
    var warn = false
    /// 用量统计页上 Antigravity 的一组：组名（Gemini 模型）
    var group: String?
    /// 字大了、右边没有别的（StatsRoom）：长的折行，不截
    var tall = false

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 5) {
                Text(Texts.nonEmpty(row.account.name) ?? "账号").font(.body.weight(.medium)).lineLimit(tall ? 3 : 1)
                if warn {
                    Image(systemName: "exclamationmark.triangle.fill").font(.caption).foregroundStyle(.orange)
                }
            }
            if tall {
                ChipFlow(spacing: 6, lines: 3) { under }
            } else {
                HStack(spacing: 6) { under }
            }
        }
    }

    /// 名字下面的：组名、套餐，是哪台电脑的
    @ViewBuilder
    private var under: some View {
        let a = row.account
        if let group {
            Text(group).font(.caption).foregroundStyle(.secondary).lineLimit(tall ? 3 : 1)
        } else if !a.plan.isEmpty {
            PlanBadge(plan: a.plan, tier: a.tier)
        } else if a.isAPI {
            Tag(text: "第三方 API", color: .blue, systemImage: "key.horizontal")   // 同账号页的标签（折合金额页上的第三方 API 账号）
        }
        if machines, !row.shared {
            Text(row.peer.name).font(.caption).foregroundStyle(.secondary).lineLimit(tall ? 3 : 1)
        }
    }
}
