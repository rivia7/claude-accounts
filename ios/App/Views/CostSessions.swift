import CcaRemoteKit
import SwiftUI

/// 折合金额页最下面的「最近的会话」（Mac App 的 CostSessionsSection：那边是「这台 Mac 上最近的会话」）：各台电脑放上来的最近的会话
/// （cost.sessions：近 14 天、每台最多 20 个），一台电脑一组（电脑的名字、一块底色上的几行），最后使用的在前（电脑排好的）；每组先列
/// `initial` 个，「显示全部」列出那台电脑放上来的全部。点一行展开：起止时间、请求、token、模型。会话只记在那台电脑上，不经 Team 同步；
/// 数字都是电脑上的 cca 算好的，这里只排版
struct CostSessionsSection: View {
    let groups: [CostSessionGroup]
    let now: Double
    /// 展开了的会话（CostSessionItem.id）
    @State private var open: Set<String> = []
    /// 列出全部的电脑（CostSessionGroup.id）
    @State private var showAll: Set<String> = []
    /// 每台电脑先列几个
    static let initial = 5

    /// openOne：演示模式截图（-screen cost-sessions）时展开一个（头一个按同系列估算的，没有就是头一个），看细节和说明排得下
    init(groups: [CostSessionGroup], now: Double, openOne: Bool = false) {
        self.groups = groups
        self.now = now
        let pick = groups.flatMap(\.items).first { $0.session.estimated } ?? groups.first?.items.first
        _open = State(initialValue: openOne ? Set(pick.map { [$0.id] } ?? []) : [])
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.costSessionsTitle)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 10)
            Text(Texts.costSessionsCaption)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            ForEach(groups) { g in
                VStack(alignment: .leading, spacing: 6) {
                    Text(g.peer.name)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .padding(.top, 4)
                    if g.items.isEmpty {
                        Label(Texts.costSessionsLeftOut, systemImage: "info.circle")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        let all = showAll.contains(g.id)
                        let shown = all ? g.items : Array(g.items.prefix(Self.initial))
                        VStack(spacing: 0) {
                            ForEach(Array(shown.enumerated()), id: \.element.id) { i, x in
                                if i > 0 { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
                                CostSessionRow(item: x, now: now, open: open.contains(x.id), review: g.review) {
                                    withAnimation(.snappy(duration: 0.2)) {
                                        if open.contains(x.id) { open.remove(x.id) } else { open.insert(x.id) }
                                    }
                                }
                            }
                        }
                        .padding(.vertical, 4)
                        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Surface.tile))
                        if g.items.count > Self.initial {
                            Button(all ? "收起" : "显示全部 \(g.items.count) 个会话") {
                                if all { showAll.remove(g.id) } else { showAll.insert(g.id) }
                            }
                            .font(.callout)
                        }
                    }
                }
                .accessibilityElement(children: .contain)
                .accessibilityLabel(g.peer.name)
            }
        }
    }
}

/// 一个会话一行（Mac App 的 CostSessionRow）：左边是账号的头像（认不出是哪个账号的、没放上来的是一个问号），名字是用过的账号，下面一行
/// 小字是工具、目录（长的折成两行）；右边是金额，下面是最后使用的时间。点了展开 / 收起细节：时间、请求、token、模型和几句说明
private struct CostSessionRow: View {
    let item: CostSessionItem
    let now: Double
    let open: Bool
    /// Codex 的自动审查用的模型（CostSessionGroup.review）
    let review: String?
    let toggle: () -> Void

    var body: some View {
        let s = item.session
        let who = Texts.costSessionAccount(item)
        Button(action: toggle) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .center, spacing: 10) {
                    avatar
                    VStack(alignment: .leading, spacing: 3) {
                        Text(who).font(.body.weight(.medium)).lineLimit(1)
                        Text(Texts.costSessionLine(s))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                            .truncationMode(.middle)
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
        var parts = [Texts.costSessionSummary(s, now: now)]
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
