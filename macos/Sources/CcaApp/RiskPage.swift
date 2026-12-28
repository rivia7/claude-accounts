import SwiftUI

/// 账号风控（侧栏），三样，标题下面切换（只有一样时没有切换）：
/// - 「风险检测」（要 `hello.risk` 与 `state.risk`）：每种工具一组，列官方账号的风险评分、账号之间的关联、30 天的封号记录、不再提醒的项目；检测开没开
///   在组的标题右边（默认只有 Claude 开着；关着的只写一句，有封号记录、不再提醒的项目时照样列着）。顶上能直接开关启动前的检查（默认关着：
///   只评分，不问；三项时间间隔开着时才列）
/// - 「SafeGuard」（要 `hello.safeguard` 与 `state.safeguard`，`SafeguardContent`）：每个 Claude 账号触发过几次、建议停到什么时候
/// - 「Claude 墓碑」（要 `hello.cemetery` 与 `state.cemetery`，`CemeteryContent`）：Claude 账号一般能用多久、哪些被封了
/// 叫法见 docs/dev/risk.md「叫法」。
struct RiskPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                TimelineView(.periodic(from: .now, by: 60)) { ctx in
                    let now = ctx.date.timeIntervalSince1970
                    let shown = model.riskViewShown
                    VStack(alignment: .leading, spacing: 24) {
                        SwitchedPageHeader(
                            Texts.riskTitle,
                            note: note(shown),
                            views: model.riskViewSwitchable ? model.riskViews.map { ($0, Texts.riskViewName($0)) } : [],
                            selection: Binding(get: { shown }, set: { model.riskView = $0 })
                        ) { EmptyView() }
                        switch shown {
                        case .check: content(now: now)
                        case .safeguard: SafeguardContent(now: now)
                        case .cemetery: CemeteryContent(now: now) { proxy.scrollTo($0, anchor: .center) }
                        }
                    }
                    .padding(.top, 24)
                    .padding(.bottom, 36)
                    .pageColumn()
                }
            }
        }
        .navigationTitle(Texts.riskTitle)
    }

    private func note(_ v: RiskView) -> String {
        switch v {
        case .check: return Texts.riskPageSubtitle(model.state?.risk, watched: model.riskWatchedTools)
        case .safeguard: return Texts.safeguardIntro
        case .cemetery: return Texts.cemeteryIntro
        }
    }

    @ViewBuilder
    private func content(now: Double) -> some View {
        if let s = model.riskSettings {
            RiskPolicyBar(settings: s)
        }
        ForEach(model.listedTools, id: \.self) { t in
            let official = model.accounts(t).filter { !$0.isAPI }
            let report = model.state?.risk?.tools[t]
            if !official.isEmpty || !(report?.tombstones.isEmpty ?? true) || !(report?.mutedRepos.isEmpty ?? true) {
                RiskToolGroup(tool: t, accounts: official, report: report, now: now)
            }
        }
    }
}

private struct RiskPolicyBar: View {
    @Environment(AppModel.self) private var model
    let settings: RiskSettings

    var body: some View {
        Card("启动前检查", systemImage: "shield.lefthalf.filled") {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 12) {
                    Toggle(Texts.riskInterceptLabel,
                           isOn: Binding(get: { model.riskInterceptOn }, set: { model.setRiskIntercept($0) }))
                        .neutralSwitch()
                        .disabled(model.riskInterceptPending != nil || model.riskBusy)
                    Spacer(minLength: 8)
                }
                if model.riskInterceptOn {
                    HStack(spacing: 16) {
                        ForEach(settings.knobKeys, id: \.rawValue) { k in
                            if let item = settings.knobs[k] {
                                HStack(spacing: 6) {
                                    Text(Texts.riskKnobShortLabel(k)).font(.caption).foregroundStyle(.secondary)
                                    RiskKnobPicker(knob: k, item: item, label: Texts.riskKnobShortLabel(k))
                                        .labelsHidden()
                                        .controlSize(.small)
                                        .fixedSize()
                                }
                            }
                        }
                    }
                }
                Text(Texts.riskInterceptAbout)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

private struct RiskToolGroup: View {
    @Environment(AppModel.self) private var model
    let tool: ToolID
    let accounts: [Account]
    let report: StateRisk.ToolReport?
    let now: Double

    private var watched: Bool { model.riskSettings?.watches(tool) ?? true }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SectionHeader("\(Texts.product(tool)) 账号") {
                if let c = report?.customItems, c > 0 {
                    Text("共用 \(c) 个自定义 MCP / 插件 / 技能")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                if model.riskWatchable(tool) {
                    Toggle("检测", isOn: Binding(get: { model.riskWatched(tool) }, set: { model.setRiskWatch(tool, $0) }))
                        .neutralSwitch()
                        .controlSize(.small)
                        .fixedSize()
                        .disabled(model.riskWatchPending[tool] != nil || model.riskBusy)
                        .accessibilityLabel(Texts.riskWatchLabel(tool))
                }
            }
            if !watched {
                Text(Texts.riskWatchOff)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if let tombs = report?.tombstones, !tombs.isEmpty {
                Card("封号记录（\(tombs.count) 条，保留 30 天）", systemImage: "exclamationmark.shield.fill") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(tombs) { tb in
                            HStack(alignment: .firstTextBaseline, spacing: 10) {
                                Tag(text: "#\(tb.shortID)", color: .red)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text("「\(tb.hint)」" + (tb.nodes.isEmpty ? "" : " · 用过的节点：\(tb.nodes.joined(separator: "、"))"))
                                        .font(.callout.weight(.medium))
                                    Text(Texts.tombstoneMeta(tb, now: now))
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                                Spacer(minLength: 8)
                                Button("撤销") {
                                    model.unbanRiskTarget(tool: tool, target: tb.id, label: tb.hint)
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                                .disabled(model.riskBusy)
                            }
                        }
                    }
                }
            }

            if let clusters = report?.clusters, !clusters.isEmpty {
                Card("关联度过高的账号（≥ 70%）", systemImage: "point.3.connected.trianglepath.dotted") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(clusters) { cl in
                            HStack(spacing: 8) {
                                Circle().fill(Color.red).frame(width: 7, height: 7)
                                Text(cl.names.joined(separator: " ↔ "))
                                    .font(.callout.weight(.semibold))
                                Spacer(minLength: 4)
                                Tag(text: "\(cl.names.count) 个账号互相关联", color: .red)
                            }
                        }
                        Text("其中一个被封，其他的也容易受牵连。建议给每个账号换成独立的静态 IP，并改用独立浏览器 CCA-Chromium。")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
            }

            // 关着检测的只列已封号的、用着它用过的出口的那几个（cca 只给它们 risk）
            let listed = watched ? accounts : accounts.filter { $0.risk != nil }
            if !listed.isEmpty {
                VStack(spacing: 0) {
                    let sorted = listed.sorted { ($0.risk?.score ?? 0) > ($1.risk?.score ?? 0) }
                    ForEach(Array(sorted.enumerated()), id: \.element.id) { idx, a in
                        if idx > 0 { Divider().padding(.leading, 52) }
                        RiskAccountRow(account: a)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
                .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Surface.hairline, lineWidth: 0.5))
            }

            if let edges = report?.edges, !edges.isEmpty {
                Card("账号之间的关联", systemImage: "link") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(edges.prefix(12)) { e in
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 8) {
                                    Text("\(e.aName) ↔ \(e.bName)")
                                        .font(.callout.weight(.medium))
                                    Tag(text: "关联度 \(e.pct)%", color: e.high ? .red : e.pct >= 40 ? .orange : .secondary)
                                    Spacer(minLength: 4)
                                }
                                Text(e.reasons.map(\.text).joined(separator: "；"))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                }
            }

            if let muted = report?.mutedRepos, !muted.isEmpty {
                Card("不再提醒的项目", systemImage: "bell.slash") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(muted) { m in
                            HStack(spacing: 10) {
                                Label(m.label, systemImage: "folder")
                                    .font(.callout)
                                // 没有名字的，cca 给的名字就是「项目 #编号」
                                if !m.label.contains(m.repo.prefix(8)) {
                                    Text("（#\(String(m.repo.prefix(8)))）")
                                        .font(.caption)
                                        .foregroundStyle(.tertiary)
                                }
                                Spacer(minLength: 8)
                                Button("恢复提醒") {
                                    model.unmuteRiskRepo(tool: tool, target: m.repo)
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                                .disabled(model.riskBusy)
                            }
                        }
                        if muted.count > 1 {
                            Button("全部恢复提醒") {
                                model.unmuteRiskRepo(tool: tool, target: "all")
                            }
                            .buttonStyle(.borderless)
                            .font(.caption)
                            .disabled(model.riskBusy)
                        }
                    }
                }
            }
        }
    }
}

private struct RiskAccountRow: View {
    @Environment(AppModel.self) private var model
    let account: Account
    private let hover = State(initialValue: false)

    var body: some View {
        let a = account
        let rk = a.risk
        HStack(spacing: 12) {
            Button {
                model.show(a.ref)
            } label: {
                HStack(spacing: 12) {
                    AccountAvatar(account: a, size: 30, dot: 9)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(a.displayName).font(.callout.weight(.semibold)).lineLimit(1)
                            if let p = nonEmpty(a.plan) { PlanBadge(plan: p, tier: a.planTier, size: .compact) }
                            if let n = nonEmpty(a.node) {
                                Text(n).font(.caption).foregroundStyle(.tertiary)
                            }
                        }
                        Text(summaryLine(rk))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                    }
                    Spacer(minLength: 8)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if let rk {
                if rk.suspect != nil && !rk.banned {
                    Button("确认被封…") { model.markAccountBanned(a.ref) }
                        .buttonStyle(.borderedProminent)
                        .tint(.red)
                        .controlSize(.small)
                        .disabled(model.riskBusy)
                    Button("误报") { model.unbanRiskTarget(tool: a.tool, target: a.key, label: a.displayName) }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(model.riskBusy)
                }
                Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(hover.wrappedValue ? Color.primary.opacity(0.04) : Color.clear)
        .onHover { hover.wrappedValue = $0 }
    }

    private func summaryLine(_ rk: AccountRisk?) -> String {
        guard let rk else { return "暂无数据" }
        if let first = rk.factors.first {
            let link = rk.maxLinkPct > 0 ? " · 最高关联度 \(rk.maxLinkPct)%" : ""
            return first.title + link
        }
        return rk.maxLinkPct > 0 ? "没有发现风险 · 最高关联度 \(rk.maxLinkPct)%" : "没有发现风险"
    }
}

/// 侧栏的「账号风控」行：右边写有几个账号要留意、几个触发了 SafeGuard 建议停一停、几条封号记录（有前面的就不说后面的）。
struct RiskSidebarRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let rk = model.state?.risk
        let tombs = rk?.activeTombstones ?? 0
        HStack(spacing: 10) {
            RiskMark(size: 23).frame(width: 30, height: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text(Texts.riskTitle).font(.body.weight(.medium))
                Text(Texts.riskSidebarSubtitle(tombstones: tombs, views: model.riskViews))
                    .font(.caption).foregroundStyle(.plainSecondary).lineLimit(1)
            }
            Spacer(minLength: 4)
            // 建议停一停的到点就没有了：自己看着时间
            TimelineView(.periodic(from: .now, by: 60)) { ctx in
                tag(high: rk?.highAccounts ?? 0, paused: model.safeguardPaused(now: ctx.date.timeIntervalSince1970), tombs: tombs)
            }
            .layoutPriority(1)   // 标签先放完整，左边那一句放不下再截短
        }
        .sidebarRowPadding()
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func tag(high: Int, paused: Int, tombs: Int) -> some View {
        if high > 0 {
            Tag(text: "\(high) 个需留意", color: .red)
        } else if paused > 0 {
            Tag(text: Texts.safeguardPausedTag(paused), color: .orange)
        } else if tombs > 0 {
            Tag(text: "\(tombs) 个封号", color: .orange)
        }
    }
}
