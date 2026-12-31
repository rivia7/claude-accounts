import CcaRemoteKit
import SwiftUI

/// 一台电脑上每个 Claude 账号触发 SafeGuard 的次数（Mac App 的 SafeguardContent；「账号风控」页切换过来的那一样，说明、切换在 RiskView）：
/// 今天、本周、本月、历史各几次，正建议停一停的在最前；提醒的开关（允许远程管理时能改）；触发以后怎么办。次数、停多久都是电脑上的 cca 算好的，
/// 说法在 `Texts.safeguard…`，和 Mac 的一样
struct SafeguardContent: View {
    let peer: Peer
    let host: HostStatus
    let total: HostSafeguard
    let now: Double

    var body: some View {
        let rows = sorted
        VStack(alignment: .leading, spacing: 12) {
            if !total.on {
                SafeguardCaption(Texts.safeguardOff + Texts.safeguardOffBelow)
            } else if total.sinceEpoch == nil {
                SafeguardCaption(Texts.safeguardNever)
            }
            if rows.isEmpty {
                SafeguardCaption("电脑上没有可以显示的 Claude 账号。")
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(rows.enumerated()), id: \.element.id) { i, a in
                        if i > 0 { Divider().padding(.leading, 56) }
                        SafeguardRow(peer: peer, account: a, total: total, now: now)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
            SafeguardCaption(Texts.safeguardScope(since: total.sinceEpoch, now: now)
                + (total.unattributed > 0 ? Texts.safeguardUnattributed(total.unattributed) : ""))
        }
        if let item = host.riskSettings?.safeguard { SafeguardWarnCard(peer: peer, item: item) }
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.safeguardHowTitle).font(.headline).accessibilityAddTraits(.isHeader)
            ForEach(Texts.safeguardHow, id: \.self) { t in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text("•").foregroundStyle(.tertiary)
                    Text(t).fixedSize(horizontal: false, vertical: true)
                }
                .font(.callout)
                .foregroundStyle(.secondary)
            }
        }
    }

    /// 正建议停一停的在前（停得久的先），再照次数、账号的先后
    private var sorted: [AccountStatus] {
        let key = { (a: AccountStatus) in
            (a.safeguard?.pausedUntil(now: now) ?? 0, Double(a.safeguard?.counts.total ?? 0), a.safeguard?.lastEpoch ?? 0)
        }
        return host.accounts.filter { $0.tool == "claude" }.enumerated().sorted { a, b in
            let x = key(a.element), y = key(b.element)
            return x == y ? a.offset < b.offset : x > y
        }.map(\.element)
    }
}

/// 灰色的一句说明
private struct SafeguardCaption: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// 今天、本周、本月、历史四个数，一样宽；是 0 的淡一点：一眼看到有数的
private struct SafeguardFigures: View {
    let counts: SafeguardCounts
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Group {
            if size > .large {
                // 字号调大以后一行放不下四个：两个一行
                EvenGrid(minWidth: 36 * size.scale(.caption1), spacing: 8, full: true) { figures }
            } else {
                HStack(alignment: .top, spacing: 8) { figures }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.safeguardCounts(counts))
    }

    private var figures: some View {
        ForEach(Array(zip(Texts.safeguardColumns, [counts.today, counts.week, counts.month, counts.total])), id: \.0) { name, n in
            VStack(alignment: .leading, spacing: 1) {
                Text(name).font(.caption).foregroundStyle(.secondary)
                Text("\(n) 次")
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
                    .foregroundStyle(n == 0 ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.primary))
            }
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// 正建议停一停的那一句：橙色的小圆点、停到什么时候、再触发一次停多久
private struct SafeguardPauseLine: View {
    let guarded: AccountSafeguard
    let now: Double

    var body: some View {
        if let until = guarded.pausedUntil(now: now) {
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Circle().fill(Color.orange).frame(width: 6, height: 6).alignmentGuide(.firstTextBaseline) { $0[.bottom] + 2 }
                Text("\(Text(Texts.safeguardPause(until: until, now: now)).foregroundStyle(.primary))\(Text(" · " + Texts.safeguardNext(guarded.nextMinutes)).foregroundStyle(.secondary))")
            }
            .font(.caption)
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .combine)
        }
    }
}

private struct SafeguardRow: View {
    let peer: Peer
    let account: AccountStatus
    let total: HostSafeguard
    let now: Double

    var body: some View {
        let a = account
        NavigationLink(value: AccountRef(pid: peer.pid, id: a.id)) {
            HStack(alignment: .top, spacing: 12) {
                AccountAvatar(account: a, size: 32)
                VStack(alignment: .leading, spacing: 6) {
                    TagLine {
                        Text(Texts.nonEmpty(a.name) ?? "账号").font(.callout.weight(.semibold)).oneLine().truncationMode(.middle)
                        if !a.plan.isEmpty { PlanBadge(plan: a.plan, tier: a.tier) }
                        if a.isAPI { Text("第三方 API").font(.caption).foregroundStyle(.secondary) }
                    }
                    if let g = a.safeguard {
                        SafeguardPauseLine(guarded: g, now: now)
                        SafeguardFigures(counts: total.counts(g.counts, now: now))
                    }
                    Text(Texts.safeguardLine(a.safeguard, counted: total.sinceEpoch != nil, now: now))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("打开这个账号的页面")
    }
}

/// 提醒的开关和停多久的规矩（Mac App 的 SafeguardWarnCard；开关和「⋯」里「账号风控设置」的是同一个）；不能远程管理的只说开没开
private struct SafeguardWarnCard: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let item: HostRiskSettings.BoolItem

    var body: some View {
        let pending: Bool? = {
            if case .riskSafeguard(let on)? = model.managingOp(on: peer) { return on }
            return nil
        }()
        let on = pending ?? item.value
        Card("提醒", systemImage: "hand.raised") {
            VStack(alignment: .leading, spacing: 12) {
                if model.manageable(peer) {
                    Toggle(isOn: Binding(get: { on }, set: { v in
                        if v != on { model.manage(.riskSafeguard(on: v), on: peer) }
                    })) {
                        HStack(spacing: 8) {
                            Text(Texts.safeguardWarnLabel)
                            if pending != nil { ProgressView().controlSize(.small) }
                        }
                    }
                    .toggleStyle(.roomy)
                    .disabled(model.manageBlocked(peer) != nil)
                } else {
                    Text(Texts.safeguardWarnNow(on)).font(.callout.weight(.medium))
                }
                SafeguardCaption(Texts.safeguardWarnAbout)
            }
        }
    }
}

/// 账号详情页的「SafeGuard」一节（Mac App 的同一节：Claude 的账号，第三方 API 账号也有）：四个数、最近一次和类别；正建议停一停时说停到什么时候。
/// 没触发过的只写一句
struct SafeguardSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let total: HostSafeguard
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            SideOrBelow(alignment: .firstTextBaseline) {
                Text(Texts.safeguardTitle).font(.headline)
            } right: {
                Button("查看全部账号") { model.openRisk(on: peer, .safeguard) }
                    .font(.caption.weight(.medium))
                    .buttonStyle(.bordered)
                    .buttonBorderShape(.capsule)
                    .controlSize(.small)
            }
            VStack(alignment: .leading, spacing: 10) {
                if let g = account.safeguard {
                    SafeguardPauseLine(guarded: g, now: now)
                    SafeguardFigures(counts: total.counts(g.counts, now: now))
                    SafeguardCaption(Texts.safeguardLine(g, counted: true, now: now))
                } else {
                    Text(Texts.safeguardZero(on: total.on, counted: total.sinceEpoch != nil))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }
}
