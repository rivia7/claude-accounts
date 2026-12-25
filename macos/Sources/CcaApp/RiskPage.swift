import SwiftUI

/// 「账号风控」（侧栏独立页，要 `hello.risk` 与 `state.risk`）：按工具分域展示官方账号风险评分、同工具多账号关联图谱、
/// 30 天脱敏封号防连坐墓碑与已豁免的同仓切号仓库；顶部也能直接开关启动前高危冲突拦截。
struct RiskPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollView {
            TimelineView(.periodic(from: .now, by: 60)) { ctx in
                let now = ctx.date.timeIntervalSince1970
                VStack(alignment: .leading, spacing: 24) {
                    header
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
                .padding(.top, 24)
                .padding(.bottom, 36)
                .pageColumn()
            }
        }
        .navigationTitle(Texts.riskTitle)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 6) {
            StatsPageTitle(text: Texts.riskTitle)
            Text(Texts.riskPageSubtitle(model.state?.risk))
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct RiskPolicyBar: View {
    @Environment(AppModel.self) private var model
    let settings: RiskSettings

    var body: some View {
        Card("启动前高危冲突拦截", systemImage: "shield.lefthalf.filled") {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 12) {
                    Toggle("启动前自动拦截高危冲突（出口撞车、跨设备重叠、短时跨国跳变、同仓急切与会话跨号污染）",
                           isOn: Binding(get: { model.riskInterceptOn }, set: { model.setRiskIntercept($0) }))
                        .neutralSwitch()
                        .disabled(model.riskInterceptPending != nil || model.riskBusy)
                    Spacer(minLength: 8)
                }
                HStack(spacing: 16) {
                    ForEach(settings.knobKeys, id: \.rawValue) { k in
                        if let item = settings.knobs[k] {
                            let cur = model.riskKnobValue(k) ?? item.value
                            HStack(spacing: 6) {
                                Text(Texts.riskKnobShortLabel(k)).font(.caption).foregroundStyle(.secondary)
                                Picker(Texts.riskKnobShortLabel(k), selection: Binding(get: { model.riskKnobValue(k) ?? item.value },
                                                                                       set: { model.setRiskKnob(k, to: $0) })) {
                                    ForEach(item.options(current: cur), id: \.self) { n in
                                        Text(Texts.riskKnobChoice(k, n, default: item.defaultValue)).tag(n)
                                    }
                                }
                                .labelsHidden()
                                .controlSize(.small)
                                .fixedSize()
                                .disabled(model.riskKnobPending[k] != nil || model.riskBusy)
                            }
                        }
                    }
                }
                Text("烧毁出口（30 天内死过同工具账号的节点或公网 IP）始终强制拦截。第三方 API 账号不参与官方账号风控与多账号关联评估。")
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

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            SectionHeader("\(Texts.product(tool)) 官方账号（\(Texts.cliProduct(tool))）") {
                if let c = report?.customItems, c > 0 {
                    Text("跨号共享 \(c) 项自定义 MCP / 插件 / 技能")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            if let tombs = report?.tombstones, !tombs.isEmpty {
                Card("30 天封号防连坐墓碑（\(tombs.count) 个生效中）", systemImage: "exclamationmark.shield.fill") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(tombs) { tb in
                            HStack(alignment: .firstTextBaseline, spacing: 10) {
                                Tag(text: "#\(tb.shortID)", color: .red)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text("封禁账号「\(tb.hint)」" + (tb.nodes.isEmpty ? "" : " · 烧毁节点：\(tb.nodes.joined(separator: "、"))"))
                                        .font(.callout.weight(.medium))
                                    Text(Texts.tombstoneMeta(tb, now: now))
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                                Spacer(minLength: 8)
                                Button("撤销墓碑") {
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
                Card("高危多账号关联簇（关联度 ≥ 70%，存在连坐风险）", systemImage: "point.3.connected.trianglepath.dotted") {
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
                        Text("建议立即为簇内每个账号分配独立静态出口，并在 macOS 上启用 CCA-Chromium 独立浏览器硬件指纹隔离。")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
            }

            if !accounts.isEmpty {
                VStack(spacing: 0) {
                    let sorted = accounts.sorted { ($0.risk?.score ?? 0) > ($1.risk?.score ?? 0) }
                    ForEach(Array(sorted.enumerated()), id: \.element.id) { idx, a in
                        if idx > 0 { Divider().padding(.leading, 52) }
                        RiskAccountRow(account: a)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
                .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Surface.hairline, lineWidth: 0.5))
            }

            if let edges = report?.edges, !edges.isEmpty {
                Card("同工具多账号关联边", systemImage: "link") {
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
                Card("已豁免短时切号提醒的仓库", systemImage: "bell.slash") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(muted) { m in
                            HStack(spacing: 10) {
                                Label(m.label, systemImage: "folder")
                                    .font(.callout)
                                Text("（#\(String(m.repo.prefix(8)))）")
                                    .font(.caption)
                                    .foregroundStyle(.tertiary)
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
                    Button("确认封号立碑…") { model.markAccountBanned(a.ref) }
                        .buttonStyle(.borderedProminent)
                        .tint(.red)
                        .controlSize(.small)
                        .disabled(model.riskBusy)
                    Button("消除疑似") { model.unbanRiskTarget(tool: a.tool, target: a.key, label: a.displayName) }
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
        guard let rk else { return "暂无风控数据" }
        if let first = rk.factors.first {
            let link = rk.maxLinkPct > 0 ? " · 最高同工具关联 \(rk.maxLinkPct)%" : ""
            return first.title + link
        }
        return rk.maxLinkPct > 0 ? "未发现单号异常因子 · 最高同工具关联 \(rk.maxLinkPct)%" : "未发现显著风险因子，出口与会话轨迹正常"
    }
}

/// 侧栏的「账号风控」行：显示高风险账号或生效封号墓碑角标。
struct RiskSidebarRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let rk = model.state?.risk
        let high = rk?.highAccounts ?? 0
        let tombs = rk?.activeTombstones ?? 0
        HStack(spacing: 10) {
            RiskMark(size: 23).frame(width: 30, height: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text(Texts.riskTitle).font(.body.weight(.medium))
                Text(tombs > 0 ? "\(tombs) 个封号墓碑防连坐中" : "单号风险与多账号关联")
                    .font(.caption).foregroundStyle(.plainSecondary).lineLimit(1)
            }
            Spacer(minLength: 4)
            if high > 0 {
                Tag(text: "\(high) 个高风险", color: .red)
            } else if tombs > 0 {
                Tag(text: "\(tombs) 个墓碑", color: .orange)
            }
        }
        .sidebarRowPadding()
        .accessibilityElement(children: .combine)
    }
}
