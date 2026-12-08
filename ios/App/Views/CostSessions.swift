import CcaRemoteKit
import SwiftUI

/// 会话用量（Mac App 的 CostSessionsPage；折合金额页上那一行点进来）：各台电脑放上来的会话（cost.sessions：近 14 天、每台电脑每种工具
/// 最多 20 个）按工具分组（Claude、ChatGPT、Antigravity），各台电脑的放在一起、最后使用的在前（几台电脑时每一行写上是哪台的）；「按金额」
/// 换成各台电脑按金额挑的 cost.sessions_by_usd（近 14 天金额最多的在前，记着选的）；每组先列
/// `initial` 个，「显示全部」列出全部。点一行展开：起止时间、请求、token、模型。只是用量的记录，接不进会话：叫「会话用量」不叫「最近的会话」，
/// 免得当成「远程会话」。会话只记在那台电脑上，不经 Team 同步；数字都是电脑上的 cca 算好的，这里只排版
struct CostSessionsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    /// 展开了的会话（CostSessionItem.id）
    @State private var open: Set<String> = []
    /// 列出全部的组（CostSessionGroup.id）
    @State private var showAll: Set<String> = []
    /// 每组先列几个（Mac 是 8 个；手机窄，同以前一台电脑一组时一样先列 5 个）
    static let initial = 5

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let now = ctx.date.timeIntervalSince1970
            let hostList = model.hostStatuses()
            let offerUSD = Pages.costSessionsOfferUSD(hostList)
            let found = Pages.costSessions(hostList, order: offerUSD ? model.costSessionOrder : .time)
            let machines = Set(found.groups.flatMap { $0.items.map(\.peer.pid) }).count > 1
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    Text(Texts.costSessionsSubtitle(hostList.compactMap(\.host.cost), now: now))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    if offerUSD {
                        HStack {
                            Spacer(minLength: 0)
                            CostSessionOrderPicker()
                        }
                    }
                    TipCard(id: .costSessions, message: Texts.costSessionsTip)
                    if model.fetchedAt == nil, hostList.isEmpty {
                        HStack(spacing: 8) { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }
                    } else {
                        if !found.leftOut.isEmpty {
                            Label(Texts.costSessionsLeftOut(found.leftOut.map(\.name)), systemImage: "info.circle")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        if !found.partial.isEmpty {
                            Label(Texts.costSessionsPartial(found.partial.map(\.name)), systemImage: "info.circle")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        if found.groups.isEmpty {
                            Text(hostList.contains { $0.host.cost != nil } ? Texts.costSessionsEmpty
                                 : "电脑上的 cca 还没有上传折合金额：更新到最新版、统计一次后就会显示（电脑上关闭了折合金额时不显示）。")
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        } else {
                            ForEach(found.groups) { g in
                                group(g, machines: machines, now: now)
                            }
                            Text(Texts.costFootnote(found.groups.map(\.tool), pricesDate: hostList.compactMap { $0.host.cost?.pricesDate }.max()))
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
        .navigationTitle(Texts.costSessionsTitle)
        .refreshable { await model.fetch() }
        // 演示模式截图（-screen cost-sessions）：展开一个（头一个按同系列估算的，没有就是头一个），看细节和说明排得下
        .onAppear {
            guard model.costSessionsOpenOne else { return }
            model.costSessionsOpenOne = false
            let all = Pages.costSessions(model.hostStatuses()).groups.flatMap(\.items)
            if let pick = all.first(where: { $0.session.estimated }) ?? all.first { open = [pick.id] }
        }
    }

    /// 一种工具的会话：标题是工具的名字（同折合金额页的分组），一块底色上的几行，先列 initial 个
    private func group(_ g: CostSessionGroup, machines: Bool, now: Double) -> some View {
        let all = showAll.contains(g.id)
        let shown = all ? g.items : Array(g.items.prefix(Self.initial))
        return VStack(alignment: .leading, spacing: 8) {
            Text(Texts.cliProduct(g.tool) ?? g.tool)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            VStack(spacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.element.id) { i, x in
                    if i > 0 { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
                    CostSessionRow(item: x, machines: machines, now: now, open: open.contains(x.id)) {
                        withAnimation(motion(.snappy(duration: 0.2))) {
                            if open.contains(x.id) { open.remove(x.id) } else { open.insert(x.id) }
                        }
                    }
                }
            }
            .padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            if g.items.count > Self.initial {
                Button(all ? "收起" : "显示全部 \(g.items.count) 个会话") {
                    if all { showAll.remove(g.id) } else { showAll.insert(g.id) }
                }
                .font(.callout)
            }
        }
    }
}

/// 会话用量页的「按时间」「按金额」（Mac App 的 CostSessionOrderPicker；AppModel.costSessionOrder）：样子同折合金额页的「周」「日」
private struct CostSessionOrderPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker("会话的排序", selection: Binding(get: { model.costSessionOrder }, set: { model.costSessionOrder = $0 })) {
            Text("按时间").tag(CostSessionOrder.time)
            Text("按金额").tag(CostSessionOrder.usd)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
    }
}

/// 折合金额页上去「会话用量」的那一行（Mac App 侧栏里「折合金额」下面那一行；手机底下只有五个位置，放在折合金额页的上面）
struct CostSessionsEntry: View {
    var body: some View {
        NavigationLink(value: CostPage.sessions) {
            HStack(spacing: 12) {
                SessionsMark(size: 22).frame(width: 30, height: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(Texts.costSessionsTitle).font(.body.weight(.medium))
                    Text(Texts.costSessionsEntry).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 6)
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.tertiary)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("打开会话用量：各台电脑上每个会话折合多少钱")
    }
}

/// 一个会话一行（Mac App 的 CostSessionRow）：左边是账号的头像（认不出是哪个账号的、没放上来的是一个问号），名字是用过的账号，下面一行
/// 小字是哪台电脑（几台电脑时）、目录（长的折成两行；是哪个工具看组的标题）；右边是金额，下面是最后使用的时间。点了展开 / 收起细节：
/// 时间、请求、token、模型和几句说明
private struct CostSessionRow: View {
    let item: CostSessionItem
    /// 几台电脑的会话放在一起：那一行写上是哪台电脑的
    let machines: Bool
    let now: Double
    let open: Bool
    let toggle: () -> Void

    /// Codex 的自动审查用的模型（那台电脑的 cost_review 给的）
    private var review: String? { item.review }

    var body: some View {
        let s = item.session
        let who = Texts.costSessionAccount(item)
        Button(action: toggle) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .center, spacing: 10) {
                    avatar
                    VStack(alignment: .leading, spacing: 3) {
                        Text(who).font(.body.weight(.medium)).lineLimit(1)
                        let line = Texts.costSessionLine(item, machines: machines)
                        if !line.isEmpty {
                            Text(line)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(2)
                                .truncationMode(.middle)
                        }
                    }
                    Spacer(minLength: 6)
                    VStack(alignment: .trailing, spacing: 3) {
                        Text(Texts.costSessionMoney(s))
                            .font(.callout.weight(.semibold).monospacedDigit())
                            .lineLimit(1)
                        // 一周以前的只写日期（几点在展开以后的「时间」里）：右边这一列窄些，左边的目录才排得下
                        Text(Texts.pastTime(s.lastEpoch, now: now))
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    .layoutPriority(1)
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary)
                        .rotationEffect(.degrees(open ? 90 : 0))
                }
                if open { details(s) }
            }
            .padding(.horizontal, StatsColumns.inset)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(who)
        .accessibilityValue(spoken(s))
        .accessibilityHint(open ? "收起这个会话的细节" : "展开这个会话的细节")
    }

    /// 账号的头像（不画在用的绿点：说的是这个会话，不是账号现在在不在用）；认不出的是一个问号（同「无法识别账号」那一组）
    @ViewBuilder
    private var avatar: some View {
        if let a = item.account {
            AccountAvatar(account: a, size: StatsColumns.avatar, dot: false)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "questionmark")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: StatsColumns.avatar, height: StatsColumns.avatar)
                .background(Circle().fill(Color.primary.opacity(0.08)))
                .accessibilityHidden(true)
        }
    }

    /// 读屏念的：那一行，展开着时再加上细节
    private func spoken(_ s: HostSession) -> String {
        var parts = [Texts.costSessionSummary(s, now: now, machine: machines ? item.peer.name : nil)]
        if open {
            parts += detailLines(s).map { k, v in k + " " + v }
            parts += Texts.costSessionNotes(s, review: review)
        }
        return parts.joined(separator: "；")
    }

    /// 展开以后的几行：左边说明、右边电脑给的数
    private func detailLines(_ s: HostSession) -> [(String, String)] {
        [("时间", Texts.costSessionSpan(s, now: now)), ("请求", Texts.costSessionRequests(s)), ("token", Texts.costSessionTokens(s)),
         ("模型", Texts.costSessionModels(s))]
            .compactMap { k, v in v.map { (k, $0) } }
    }

    private func details(_ s: HostSession) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 10, verticalSpacing: 5) {
                ForEach(detailLines(s), id: \.0) { k, v in
                    GridRow {
                        Text(k).foregroundStyle(.secondary)
                        Text(v).monospacedDigit().fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            ForEach(Texts.costSessionNotes(s, review: review), id: \.self) { n in
                Label(n, systemImage: "info.circle")
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .font(.caption)
        .padding(.leading, StatsColumns.lead)
    }
}
