import SwiftUI

/// 「SafeGuard」（「账号风控」页切换过来的那一样，页头在 `RiskPage`；要 `hello.safeguard` 与 `state.safeguard`）：每个 Claude 账号今天、本周、
/// 本月、历史各触发过几次，正建议停一停的在最前；下面是提醒的开关、触发以后怎么办。次数、停多久都是 cca 算好的（docs/dev/risk.md「SafeGuard」），
/// 说法在 `Texts.safeguard…`。
struct SafeguardContent: View {
    @Environment(AppModel.self) private var model
    let now: Double

    var body: some View {
        if let total = model.state?.safeguard {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 14) {
                    if !total.on {
                        SafeguardCaption(Texts.safeguardOff + Texts.safeguardOffBelow)
                    } else if total.sinceEpoch == nil {
                        SafeguardCaption(Texts.safeguardNever)
                    }
                    list(total)
                    SafeguardCaption(footnote(total))
                }
                if model.riskSettings?.safeguard != nil { SafeguardWarnCard() }
                SafeguardHow()
            }
        }
    }

    @ViewBuilder
    private func list(_ total: StateSafeguard) -> some View {
        let rows = sorted(total)
        if rows.isEmpty {
            ContentUnavailableView(Texts.cemeteryEmptyTitle, systemImage: "hand.raised",
                                   description: Text(Texts.safeguardIntro))
                .frame(maxWidth: .infinity)
                .padding(.vertical, 36)
        } else {
            VStack(spacing: 0) {
                HStack(spacing: 12) {
                    Text("账号")
                    Spacer(minLength: 8)
                    SafeguardFigures(texts: Texts.safeguardColumns)
                }
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
                .accessibilityHidden(true)   // 每一行自己把四个数念全
                ForEach(rows, id: \.account.id) { r in
                    Divider().padding(.leading, 14)
                    SafeguardRow(account: r.account, guarded: r.guarded, counts: r.counts, counted: total.sinceEpoch != nil, now: now)
                }
            }
            .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Surface.hairline, lineWidth: 0.5))
        }
    }

    /// 正建议停一停的在前（停得久的先），再照次数、账号表的先后
    private func sorted(_ total: StateSafeguard) -> [(account: Account, guarded: AccountSafeguard, counts: SafeguardCounts)] {
        let rows = model.accounts(.claude).compactMap { a in a.safeguard.map { (account: a, guarded: $0, counts: total.counts($0.counts, now: now)) } }
        let key = { (r: (account: Account, guarded: AccountSafeguard, counts: SafeguardCounts)) in
            (r.guarded.pausedUntil(now: now) ?? 0, Double(r.counts.total), r.guarded.lastEpoch ?? 0)
        }
        return rows.enumerated().sorted { a, b in
            let x = key(a.element), y = key(b.element)
            return x == y ? a.offset < b.offset : x > y
        }.map(\.element)
    }

    private func footnote(_ total: StateSafeguard) -> String {
        Texts.safeguardScope(since: total.sinceEpoch, now: now)
            + (total.unattributed.total > 0 ? Texts.safeguardUnattributed(total.unattributed.total) : "")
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

/// 四列数字，一样宽、靠右
private struct SafeguardFigures: View {
    let texts: [String]
    /// 是 0 的淡一点：一眼看到有数的
    var dim: [Bool] = []

    var body: some View {
        HStack(spacing: 4) {
            ForEach(Array(texts.enumerated()), id: \.offset) { i, t in
                Text(t)
                    .monospacedDigit()
                    .foregroundStyle(i < dim.count && dim[i] ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.foreground))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .frame(width: 52, alignment: .trailing)
            }
        }
    }
}

private struct SafeguardRow: View {
    @Environment(AppModel.self) private var model
    let account: Account
    let guarded: AccountSafeguard
    let counts: SafeguardCounts
    /// 会话记录看过没有：没看过时说不了「没有触发过」
    let counted: Bool
    let now: Double
    private let hover = State(initialValue: false)

    var body: some View {
        let a = account
        let until = guarded.pausedUntil(now: now)
        Button {
            model.show(a.ref)
        } label: {
            HStack(spacing: 12) {
                AccountAvatar(account: a, size: 30, dot: 9)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(a.displayName).font(.callout.weight(.semibold)).lineLimit(1).truncationMode(.middle)
                        if let p = nonEmpty(a.plan) { PlanBadge(plan: p, tier: a.planTier, size: .compact) }
                        if a.isAPI { Text("第三方 API").font(.caption).foregroundStyle(.tertiary) }
                    }
                    if let until {
                        HStack(spacing: 5) {
                            Circle().fill(Color.orange).frame(width: 6, height: 6)
                            Text(Texts.safeguardPause(until: until, now: now)).foregroundStyle(.primary)
                            Text("· " + Texts.safeguardNext(guarded.nextMinutes)).foregroundStyle(.secondary)
                        }
                        .font(.caption)
                        .lineLimit(1)
                    }
                    Text(Texts.safeguardLine(guarded, counted: counted, now: now))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                Spacer(minLength: 8)
                let n = [counts.today, counts.week, counts.month, counts.total]
                SafeguardFigures(texts: n.map(String.init), dim: n.map { $0 == 0 }).font(.callout.weight(.medium))
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
            .background(hover.wrappedValue ? Color.primary.opacity(0.04) : Color.clear)
        }
        .buttonStyle(.plain)
        .onHover { hover.wrappedValue = $0 }
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel([a.displayName, Texts.safeguardCounts(counts), until.map { Texts.safeguardPause(until: $0, now: now) }, Texts.safeguardLine(guarded, counted: counted, now: now)]
            .compactMap { $0 }.joined(separator: "，"))
        .accessibilityHint("打开这个账号的页面")
    }
}

/// 提醒的开关和停多久的规矩
private struct SafeguardWarnCard: View {
    var body: some View {
        Card("提醒", systemImage: "hand.raised") {
            VStack(alignment: .leading, spacing: 12) {
                SafeguardWarnToggle()
                SafeguardCaption(Texts.safeguardWarnAbout)
            }
        }
    }
}

/// 「触发 SafeGuard 后提醒」：页上和设置里的是同一个
struct SafeguardWarnToggle: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Toggle(Texts.safeguardWarnLabel, isOn: Binding(get: { model.safeguardWarnOn }, set: { model.setSafeguardWarn($0) }))
            .neutralSwitch()
            .disabled(model.safeguardWarnPending != nil || model.riskBusy)
    }
}

private struct SafeguardHow: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionHeader(Texts.safeguardHowTitle) { EmptyView() }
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
}

/// 账号页的「SafeGuard」一节（Claude 的账号，第三方 API 账号也有）：四个数、最近一次和类别；正建议停一停时说停到什么时候。没触发过的只写一句。
struct SafeguardSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        if let g = account.safeguard, let total = model.state?.safeguard {
            TimelineView(.periodic(from: .now, by: 60)) { ctx in
                let now = ctx.date.timeIntervalSince1970
                let c = total.counts(g.counts, now: now)
                VStack(alignment: .leading, spacing: 12) {
                    SectionHeader(Texts.safeguardTitle) {
                        Button("查看全部账号") { model.openRisk(.safeguard) }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                    if c.total == 0 {
                        Text(Texts.safeguardZero(on: total.on, counted: total.sinceEpoch != nil))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        if let until = g.pausedUntil(now: now) {
                            HStack(spacing: 8) {
                                Tag(text: Texts.safeguardPause(until: until, now: now), color: .orange)
                                Text(Texts.safeguardNext(g.nextMinutes)).font(.caption).foregroundStyle(.secondary)
                            }
                        }
                        HStack(spacing: 28) {
                            ForEach(Array(zip(Texts.safeguardColumns, [c.today, c.week, c.month, c.total])), id: \.0) { name, n in
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(name).font(.caption).foregroundStyle(.secondary)
                                    Text("\(n) 次").font(.title3.weight(.semibold)).monospacedDigit()
                                        .foregroundStyle(n == 0 ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.primary))
                                }
                                .accessibilityElement(children: .combine)
                            }
                        }
                        Text(Texts.safeguardLine(g, counted: true, now: now))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
    }
}
