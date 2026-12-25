import CcaRemoteKit
import SwiftUI

/// 一台电脑上的账号风控、多账号关联图谱与 30 天封号防连坐墓碑（Mac App 侧栏的「账号风控」；从总览那台电脑的「⋯」或账号详情页「风控评估」一节推进来）：
/// 按工具分域展示官方账号风险评分、高危关联簇、关联边明细、30 天封号墓碑与已豁免切号提醒仓库；允许远程管理时可直接开关启动前拦截、修改时间窗口、
/// 确认/解除封号墓碑以及恢复切号提醒。
struct RiskView: View {
    @Environment(AppModel.self) private var model
    let ref: RiskRef

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            if let peer = model.peers.first(where: { $0.pid == ref.pid }), let host = model.status(peer), !host.off, model.canOpenRisk(peer) {
                page(peer, host, now: ctx.date.timeIntervalSince1970)
            } else if let p = model.peers.first(where: { $0.pid == ref.pid }), model.listing(p) == nil {
                ProgressView("正在查询…")
            } else {
                ContentUnavailableView("暂无风控评估数据", systemImage: "shield.slash",
                                       description: Text("请将电脑上的 cca 更新到最新版，或确认未取消与这台手机的配对。"))
            }
        }
        .navigationTitle(Texts.riskTitle)
        .refreshable { await model.fetch() }
    }

    private func page(_ peer: Peer, _ host: HostStatus, now: Double) -> some View {
        let canManage = model.manageable(peer)
        let known = AccountShelf.knownTools
        let tools = known + Set(host.accounts.map(\.tool)).subtracting(known).sorted()
        return ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                Text(Texts.riskPageSubtitle(host, machine: peer.name))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)

                if let settings = host.riskSettings {
                    RiskPolicyCard(peer: peer, settings: settings, canManage: canManage)
                }

                ForEach(tools, id: \.self) { t in
                    let official = host.accounts.filter { $0.tool == t && !$0.isAPI }
                    let report = host.risk?.tools[t]
                    if !official.isEmpty || !(report?.tombstones.isEmpty ?? true) || !(report?.mutedRepos.isEmpty ?? true) {
                        RiskToolGroup(peer: peer, tool: t, accounts: official, report: report, canManage: canManage, now: now)
                    }
                }

                UploadedLine(now: now, only: peer.pid)
            }
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .padding(.bottom, 30)
            .pageColumn()
        }
    }
}

private struct RiskPolicyCard: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let settings: HostRiskSettings
    let canManage: Bool

    var body: some View {
        let blocked = model.manageBlocked(peer)
        let pendingIntercept: Bool? = {
            if case .riskIntercept(let on)? = model.managingOp(on: peer) { return on }
            return nil
        }()
        let on = pendingIntercept ?? settings.intercept.value
        Card("启动前高危冲突拦截", systemImage: "shield.lefthalf.filled") {
            VStack(alignment: .leading, spacing: 12) {
                if canManage {
                    Toggle(isOn: Binding(get: { on }, set: { v in
                        if v != on { model.manage(.riskIntercept(on: v), on: peer) }
                    })) {
                        HStack(spacing: 8) {
                            Text("自动拦截高危冲突")
                            if pendingIntercept != nil { ProgressView().controlSize(.small) }
                        }
                    }
                    .disabled(blocked != nil)

                    ForEach(settings.shown, id: \.self) { k in
                        if let item = settings.items[k] {
                            HStack {
                                Text(Texts.riskKnobShortLabel(k)).font(.callout)
                                Spacer(minLength: 8)
                                Menu {
                                    Picker(Texts.riskKnobLabel(k), selection: Binding(get: { item.value }, set: { n in
                                        if n != item.value { model.manage(.riskKnob(key: k, value: n), on: peer) }
                                    })) {
                                        ForEach(item.options(current: item.value), id: \.self) { n in
                                            Text(Texts.riskKnobChoice(k, n, default: item.defaultValue)).tag(n)
                                        }
                                    }
                                } label: {
                                    HStack(spacing: 4) {
                                        Text(Texts.riskKnobChoice(k, item.value, default: item.defaultValue))
                                        Image(systemName: "chevron.up.chevron.down").imageScale(.small)
                                    }
                                    .font(.callout)
                                }
                                .disabled(blocked != nil)
                            }
                        }
                    }
                    if settings.isCustom {
                        Button("全部恢复默认") { model.manage(.riskDefault, on: peer) }
                            .font(.caption)
                            .disabled(blocked != nil)
                    }
                } else {
                    Text(Texts.riskSettingsNow(settings)).font(.callout.weight(.medium))
                }
                Text("检测同工具出口撞车、Team 跨设备同时活跃、短时跨国跳变、同仓急切与会话跨号污染；30 天内死过同工具账号的烧毁出口始终强制拦截。")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

private struct RiskToolGroup: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let tool: String
    let accounts: [AccountStatus]
    let report: HostRisk.ToolReport?
    let canManage: Bool
    let now: Double
    @State private var banConfirm: AccountStatus?

    var body: some View {
        let blocked = model.manageBlocked(peer)
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("\(Texts.toolName(tool)) 官方账号")
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 8)
                if let c = report?.customItems, c > 0 {
                    Text("共享 \(c) 项自定义扩展").font(.caption).foregroundStyle(.secondary)
                }
            }

            if let tombs = report?.tombstones, !tombs.isEmpty {
                Card("30 天封号防连坐墓碑（\(tombs.count) 个生效中）", systemImage: "exclamationmark.shield.fill") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(tombs) { tb in
                            VStack(alignment: .leading, spacing: 6) {
                                HStack(spacing: 8) {
                                    Tag(text: "#\(tb.shortID)", color: .red)
                                    Text("封禁账号「\(tb.hint)」").font(.callout.weight(.medium))
                                    Spacer(minLength: 4)
                                    if canManage {
                                        Button("撤销墓碑") {
                                            model.manage(.riskUnbanTomb(tool: tool, tomb: tb.id), on: peer)
                                        }
                                        .buttonStyle(.bordered)
                                        .controlSize(.small)
                                        .disabled(blocked != nil)
                                    }
                                }
                                Text(Texts.tombstoneMeta(tb, now: now))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                }
            }

            if let clusters = report?.clusters, !clusters.isEmpty {
                Card("高危多账号关联簇（关联度 ≥ 70%）", systemImage: "point.3.connected.trianglepath.dotted") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(clusters) { cl in
                            HStack(spacing: 8) {
                                Circle().fill(Color.red).frame(width: 7, height: 7)
                                Text(cl.names.joined(separator: " ↔ "))
                                    .font(.callout.weight(.semibold))
                                    .fixedSize(horizontal: false, vertical: true)
                                Spacer(minLength: 4)
                                Tag(text: "\(cl.names.count) 个互相关联", color: .red)
                            }
                        }
                        Text("建议立即为簇内每个账号分配独立静态出口，并在电脑上启用 CCA-Chromium 独立浏览器指纹隔离。")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }

            if !accounts.isEmpty {
                let sorted = accounts.sorted { ($0.risk?.score ?? 0) > ($1.risk?.score ?? 0) }
                VStack(spacing: 0) {
                    ForEach(Array(sorted.enumerated()), id: \.element.id) { idx, a in
                        if idx > 0 { Divider().padding(.leading, 56) }
                        RiskAccountRow(peer: peer, account: a, canManage: canManage, blocked: blocked) {
                            banConfirm = a
                        }
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }

            if let edges = report?.edges, !edges.isEmpty {
                Card("同工具多账号关联边", systemImage: "link") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(edges.prefix(12)) { e in
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 8) {
                                    Text("\(e.aName) ↔ \(e.bName)").font(.callout.weight(.medium))
                                    Tag(text: "关联度 \(e.pct)%", color: e.high ? .red : e.pct >= 40 ? .orange : nil)
                                    Spacer(minLength: 4)
                                }
                                if !e.reasons.isEmpty {
                                    Text(e.reasons.map(\.text).joined(separator: "；"))
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                        }
                    }
                }
            }

            if let muted = report?.mutedRepos, !muted.isEmpty {
                Card("已豁免短时切号提醒的仓库", systemImage: "bell.slash") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(muted) { m in
                            HStack(spacing: 8) {
                                Label(m.label, systemImage: "folder").font(.callout).lineLimit(1)
                                Spacer(minLength: 6)
                                if canManage {
                                    Button("恢复提醒") {
                                        model.manage(.riskUnmute(tool: tool, repo: m.repo), on: peer)
                                    }
                                    .buttonStyle(.bordered)
                                    .controlSize(.small)
                                    .disabled(blocked != nil)
                                }
                            }
                        }
                        if canManage, muted.count > 1 {
                            Button("全部恢复提醒") {
                                model.manage(.riskUnmute(tool: tool, repo: "all"), on: peer)
                            }
                            .font(.caption)
                            .disabled(blocked != nil)
                        }
                    }
                }
            }
        }
        .alert("标记封号并开启 30 天防连坐保护", isPresented: Binding(get: { banConfirm != nil }, set: { if !$0 { banConfirm = nil } }),
               presenting: banConfirm) { a in
            Button("确认已封禁（开启防连坐）", role: .destructive) {
                banConfirm = nil
                model.manage(.riskBan(account: a.id), on: peer)
            }
            Button("取消", role: .cancel) { banConfirm = nil }
        } message: { a in
            Text("确认 \(Texts.toolName(a.tool)) 账号「\(Texts.nonEmpty(a.name) ?? "账号")」已被官方封禁？将立下 30 天脱敏封号墓碑：强拦同工具账号误用其烧毁出口、隔离近期活跃仓库，并向高关联存活号发出防连坐提醒。")
        }
    }
}

private struct RiskAccountRow: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let canManage: Bool
    let blocked: String?
    let onConfirmBan: () -> Void

    var body: some View {
        let a = account
        let rk = a.risk
        VStack(alignment: .leading, spacing: 8) {
            NavigationLink(value: AccountRef(pid: peer.pid, id: a.id)) {
                HStack(spacing: 12) {
                    AccountAvatar(account: a, size: 32)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(Texts.nonEmpty(a.name) ?? "账号").font(.callout.weight(.semibold)).lineLimit(1)
                            if !a.plan.isEmpty { PlanBadge(plan: a.plan, tier: a.tier) }
                            Spacer(minLength: 4)
                            if let rk {
                                Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
                            }
                        }
                        Text(summaryLine(rk))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if canManage, let rk, rk.suspect != nil, !rk.banned {
                HStack(spacing: 8) {
                    Button("消除疑似") {
                        model.manage(.riskUnbanAccount(account: a.id), on: peer)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    Button("确认封号立碑…", role: .destructive) {
                        onConfirmBan()
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(.red)
                    .controlSize(.small)
                }
                .disabled(blocked != nil)
                .padding(.leading, 44)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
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

/// 账号详情页的「风控评估」一节（Mac App 的 `RiskSection`；仅官方账号有 `account.risk` 时展示）
struct AccountRiskSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    @State private var confirmingBan = false

    var body: some View {
        if !account.isAPI, let rk = account.risk {
            let canManage = model.manageable(peer)
            let blocked = model.manageBlocked(peer)
            let hostAccounts = model.status(peer)?.accounts ?? []
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text("风控评估").font(.headline)
                    Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
                    Spacer(minLength: 4)
                    Menu {
                        if model.canOpenRisk(peer) {
                            Button { model.openRisk(on: peer) } label: {
                                Label("全部关联图谱与防连坐", systemImage: "shield.lefthalf.filled")
                            }
                        }
                        if canManage {
                            Section {
                                if rk.banned {
                                    Button { model.manage(.riskUnbanAccount(account: account.id), on: peer) } label: {
                                        Label("解除封号墓碑", systemImage: "arrow.uturn.backward")
                                    }
                                } else {
                                    Button(role: .destructive) { confirmingBan = true } label: {
                                        Label("标记为已封号（开启防连坐）…", systemImage: "exclamationmark.shield")
                                    }
                                }
                            }
                            .disabled(blocked != nil)
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "ellipsis")
                            Text("更多")
                        }
                        .font(.caption.weight(.medium))
                    }
                    .buttonStyle(.bordered)
                    .buttonBorderShape(.capsule)
                    .controlSize(.small)
                }

                if let sus = rk.suspect, !rk.banned {
                    Banner(systemImage: "exclamationmark.shield.fill", tint: .red,
                           title: "检测到疑似封禁报错（\(sus.code)）",
                           message: "\(sus.detail)。若核实已被封禁，请立即开启 30 天防连坐保护，阻止其他账号误踩同一烧毁出口或仓库导致连环封禁。") {
                        if canManage {
                            Button("误报，消除") {
                                model.manage(.riskUnbanAccount(account: account.id), on: peer)
                            }
                            .buttonStyle(.bordered)
                            .disabled(blocked != nil)
                            Button("确认被封（防连坐）") {
                                confirmingBan = true
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(.red)
                            .disabled(blocked != nil)
                        }
                    }
                }

                VStack(alignment: .leading, spacing: 12) {
                    if rk.factors.isEmpty {
                        Text("当前未发现显著风险因子（出口环境、会话并发频率与跨账号隔离状态正常）。")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        ForEach(rk.factors) { f in
                            HStack(alignment: .firstTextBaseline, spacing: 10) {
                                Tag(text: "+\(f.points) 分", color: f.hard || f.points >= 25 ? .red : .orange)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(f.title)
                                        .font(.callout.weight(.medium))
                                        .fixedSize(horizontal: false, vertical: true)
                                    if !f.advice.isEmpty {
                                        Text(f.advice)
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }
                        }
                    }

                    if !rk.linked.isEmpty {
                        Divider()
                        VStack(alignment: .leading, spacing: 6) {
                            Text("同工具关联账号（最高关联 \(rk.maxLinkPct)%）")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(.secondary)
                            ForEach(rk.linked) { item in
                                let target = hostAccounts.first { $0.tool == account.tool && !$0.isAPI && $0.name == item.name }
                                HStack(spacing: 8) {
                                    Circle()
                                        .fill(item.high ? Color.red : item.pct >= 40 ? Color.orange : Color.secondary)
                                        .frame(width: 6, height: 6)
                                    if let target {
                                        NavigationLink(value: AccountRef(pid: peer.pid, id: target.id)) {
                                            Text(item.name).font(.callout.weight(.medium)).foregroundStyle(Color.accentColor)
                                        }
                                        .buttonStyle(.plain)
                                    } else {
                                        Text(item.name).font(.callout.weight(.medium))
                                    }
                                    Text("关联度 \(item.pct)%")
                                        .font(.caption.weight(.medium))
                                        .foregroundStyle(item.high ? .red : .secondary)
                                    if !item.summary.isEmpty {
                                        Text("· \(item.summary)")
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                            .lineLimit(1)
                                    }
                                }
                            }
                        }
                    }
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
            .alert("标记封号并开启 30 天防连坐保护", isPresented: $confirmingBan) {
                Button("确认已封禁（开启防连坐）", role: .destructive) {
                    model.manage(.riskBan(account: account.id), on: peer)
                }
                Button("取消", role: .cancel) {}
            } message: {
                Text("确认 \(Texts.toolName(account.tool)) 账号「\(Texts.nonEmpty(account.name) ?? "账号")」已被官方封禁？将立下 30 天脱敏封号墓碑：强拦同工具账号误用其烧毁出口、隔离近期活跃仓库，并向高关联存活号发出防连坐提醒。")
            }
        }
    }
}
