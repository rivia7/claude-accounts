import CcaRemoteKit
import SwiftUI

/// 一台电脑上的账号风控（Mac App 侧栏的「账号风控」；从总览那台电脑名字下面的「账号风控」或账号详情页的「账号风控」「SafeGuard」两节推进来），三样，
/// 标题下面切换（AppModel.riskMode，记着；电脑只放上来一样时没有切换）：
/// - 「风险检测」：每种工具一组，列官方账号的风险评分、关联度过高的账号、账号之间的关联、30 天的封号记录、不再提醒的项目；允许远程管理时能开关
///   每种工具的检测（默认只有 Claude 开着）和启动前的检查（默认关着，只评分；开着时才列时间间隔），标记和撤销封号，恢复提醒
/// - 「SafeGuard」（SafeguardContent）：每个 Claude 账号触发过几次、建议停到什么时候
/// - 「Claude 墓碑」（CemeteryContent）：Claude 账号一般能用多久、哪些被封了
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
                ContentUnavailableView("暂无账号风控数据", systemImage: "shield.slash",
                                       description: Text("请将电脑上的 cca 更新到最新版，或确认未取消与这台手机的配对。"))
            }
        }
        .navigationTitle(Texts.riskTitle)
        .refreshable { await model.fetch() }
    }

    private func page(_ peer: Peer, _ host: HostStatus, now: Double) -> some View {
        let modes = model.riskModes(peer), shown = model.riskModeShown(peer)
        return ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    Text(intro(shown, peer, host))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    if modes.count > 1 { RiskModePicker(modes: modes, shown: shown) }
                    if shown == .cemetery, let cemetery = host.cemetery {
                        CemeteryContent(peer: peer, host: host, cemetery: cemetery, now: now) { proxy.scrollTo($0, anchor: $1) }
                    } else if shown == .safeguard, let total = host.safeguard {
                        SafeguardContent(peer: peer, host: host, total: total, now: now)
                    } else {
                        checks(peer, host, now: now)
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

    /// 标题下面那一段：这一样是看什么的
    private func intro(_ m: RiskMode, _ peer: Peer, _ host: HostStatus) -> String {
        switch m {
        case .check: return Texts.riskPageSubtitle(host, machine: peer.name)
        case .safeguard: return Texts.safeguardIntro
        case .cemetery: return Texts.cemeteryIntro(grouped: host.cemetery?.grouped ?? false)
        }
    }

    @ViewBuilder
    private func checks(_ peer: Peer, _ host: HostStatus, now: Double) -> some View {
        let canManage = model.manageable(peer)
        let known = AccountShelf.knownTools
        let tools = known + Set(host.accounts.map(\.tool)).subtracting(known).sorted()
        if let settings = host.riskSettings {
            RiskPolicyCard(peer: peer, settings: settings, canManage: canManage)
        }
        ForEach(tools, id: \.self) { t in
            let official = host.accounts.filter { $0.tool == t && !$0.isAPI }
            let report = host.risk?.tools[t]
            if !official.isEmpty || !(report?.tombstones.isEmpty ?? true) || !(report?.mutedRepos.isEmpty ?? true) {
                RiskToolGroup(peer: peer, tool: t, accounts: official, report: report, settings: host.riskSettings, canManage: canManage, now: now)
            }
        }
    }
}

/// 「风险检测」「SafeGuard」「Claude 墓碑」（Mac App「账号风控」页的切换；AppModel.riskMode）：那台电脑有的几样
private struct RiskModePicker: View {
    @Environment(AppModel.self) private var model
    let modes: [RiskMode]
    let shown: RiskMode

    var body: some View {
        Picker("看哪一样", selection: Binding(get: { shown }, set: { model.riskMode = $0 })) {
            ForEach(modes, id: \.self) { Text(Texts.riskModeName($0)).tag($0) }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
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
        Card("启动前检查", systemImage: "shield.lefthalf.filled") {
            VStack(alignment: .leading, spacing: 12) {
                if canManage {
                    Toggle(isOn: Binding(get: { on }, set: { v in
                        if v != on { model.manage(.riskIntercept(on: v), on: peer) }
                    })) {
                        HStack(spacing: 8) {
                            Text(Texts.riskInterceptLabel)
                            if pendingIntercept != nil { ProgressView().controlSize(.small) }
                        }
                    }
                    .toggleStyle(.roomy)
                    .disabled(blocked != nil)

                    ForEach(on ? settings.shown : [], id: \.self) { k in
                        if let item = settings.items[k] {
                            SideOrBelow(spacing: nil, gap: 8) {
                                Text(Texts.riskKnobShortLabel(k)).font(.callout)
                            } right: {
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
    let peer: Peer
    let tool: String
    let accounts: [AccountStatus]
    let report: HostRisk.ToolReport?
    let settings: HostRiskSettings?
    let canManage: Bool
    let now: Double
    @State private var banConfirm: AccountStatus?

    private var watched: Bool { settings?.watches(tool) ?? true }

    var body: some View {
        let blocked = model.manageBlocked(peer)
        VStack(alignment: .leading, spacing: 12) {
            SideOrBelow(spacing: nil, gap: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("\(Texts.toolName(tool)) 账号")
                        .font(.title3.weight(.semibold))
                        .accessibilityAddTraits(.isHeader)
                    if let c = report?.customItems, c > 0 {
                        Text("共用 \(c) 个自定义 MCP / 插件 / 技能").font(.caption).foregroundStyle(.secondary)
                    }
                }
            } right: {
                if canManage, settings?.watch[tool] != nil {
                    RiskWatchSwitch(peer: peer, tool: tool, on: watched).disabled(blocked != nil)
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
                            VStack(alignment: .leading, spacing: 6) {
                                SideOrBelow {
                                    Tag(text: "#\(tb.shortID)", color: .red)
                                    Text("「\(tb.hint)」").font(.callout.weight(.medium))
                                } right: {
                                    if canManage {
                                        Button("撤销") {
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
                Card("关联度过高的账号（≥ 70%）", systemImage: "point.3.connected.trianglepath.dotted") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(clusters) { cl in
                            SideOrBelow {
                                HStack(spacing: 8) {
                                    Circle().fill(Color.red).frame(width: 7, height: 7)
                                    Text(cl.names.joined(separator: " ↔ "))
                                        .font(.callout.weight(.semibold))
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            } right: {
                                Tag(text: "\(cl.names.count) 个互相关联", color: .red)
                            }
                        }
                        Text("其中一个被封，其他的也容易受牵连。建议给每个账号换成独立的静态 IP，并改用独立浏览器 CCA-Chromium。")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }

            // 关着检测的只列已封号的、用着它用过的出口的那几个（电脑只给它们 risk）
            let listed = watched ? accounts : accounts.filter { $0.risk != nil }
            if !listed.isEmpty {
                let sorted = listed.sorted { ($0.risk?.score ?? 0) > ($1.risk?.score ?? 0) }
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
                Card("账号之间的关联", systemImage: "link") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(edges.prefix(12)) { e in
                            VStack(alignment: .leading, spacing: 3) {
                                TagLine(spacing: 8) {
                                    Text("\(e.aName) ↔ \(e.bName)").font(.callout.weight(.medium))
                                    Tag(text: "关联度 \(e.pct)%", color: e.high ? .red : e.pct >= 40 ? .orange : nil)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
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
                Card("不再提醒的项目", systemImage: "bell.slash") {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(muted) { m in
                            SideOrBelow(gap: 6) {
                                Label(m.label, systemImage: "folder").font(.callout).oneLine()
                            } right: {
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
        .alert("标记为已封号", isPresented: Binding(get: { banConfirm != nil }, set: { if !$0 { banConfirm = nil } }),
               presenting: banConfirm) { a in
            Button("标记为已封号", role: .destructive) {
                banConfirm = nil
                model.manage(.riskBan(account: a.id), on: peer)
            }
            Button("取消", role: .cancel) { banConfirm = nil }
        } message: { a in
            Text(Texts.riskBanAsk(tool: a.tool, name: a.name))
        }
    }
}

/// 一种工具的检测开关（那一组的标题右边）：正在改的时候照要改成的
private struct RiskWatchSwitch: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let tool: String
    let on: Bool

    var body: some View {
        let pending: Bool? = {
            if case .riskWatch(tool, let v)? = model.managingOp(on: peer) { return v }
            return nil
        }()
        HStack(spacing: 8) {
            if pending != nil { ProgressView().controlSize(.small) }
            Text("检测").font(.subheadline).accessibilityHidden(true)
            Toggle(Texts.riskWatchLabel(tool), isOn: Binding(get: { pending ?? on }, set: { v in
                if v != on { model.manage(.riskWatch(tool: tool, on: v), on: peer) }
            }))
            .labelsHidden()
        }
    }
}

private struct RiskAccountRow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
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
                HStack(alignment: size.isAccessibilitySize ? .top : .center, spacing: 12) {
                    AccountAvatar(account: a, size: 32)
                    VStack(alignment: .leading, spacing: 3) {
                        SideOrBelow(spacing: 6, below: 4) {
                            Text(Texts.nonEmpty(a.name) ?? "账号").font(.callout.weight(.semibold)).oneLine()
                            if !a.plan.isEmpty { PlanBadge(plan: a.plan, tier: a.tier) }
                        } right: {
                            if let rk {
                                Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
                            }
                        }
                        Text(summaryLine(rk))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .twoLines(6)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if canManage, let rk, rk.suspect != nil, !rk.banned {
                TagLine(spacing: 8) {
                    Button("误报") {
                        model.manage(.riskUnbanAccount(account: a.id), on: peer)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    Button("确认被封…", role: .destructive) {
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
        guard let rk else { return "暂无数据" }
        if let first = rk.factors.first {
            let link = rk.maxLinkPct > 0 ? " · 最高关联度 \(rk.maxLinkPct)%" : ""
            return first.title + link
        }
        return rk.maxLinkPct > 0 ? "没有发现风险 · 最高关联度 \(rk.maxLinkPct)%" : "没有发现风险"
    }
}

/// 账号详情页的「账号风控」一节（Mac App 的 `RiskSection`；仅官方账号有 `account.risk` 时展示）
struct AccountRiskSection: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    let account: AccountStatus
    @State private var confirmingBan = false

    var body: some View {
        if !account.isAPI, let rk = account.risk {
            let canManage = model.manageable(peer)
            let blocked = model.manageBlocked(peer)
            let hostAccounts = model.status(peer)?.accounts ?? []
            VStack(alignment: .leading, spacing: 12) {
                SideOrBelow(alignment: .firstTextBaseline) {
                    Text(Texts.riskTitle).font(.headline)
                    Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
                } right: {
                    Menu {
                        if model.hasRiskCheck(peer) {
                            Button { model.openRisk(on: peer, .check) } label: {
                                Label("查看全部账号", systemImage: "shield.lefthalf.filled")
                            }
                        }
                        if canManage {
                            Section {
                                if rk.banned {
                                    Button { model.manage(.riskUnbanAccount(account: account.id), on: peer) } label: {
                                        Label("撤销封号标记", systemImage: "arrow.uturn.backward")
                                    }
                                } else {
                                    Button(role: .destructive) { confirmingBan = true } label: {
                                        Label("标记为已封号…", systemImage: "exclamationmark.shield")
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
                           title: "这个账号可能被封了",
                           message: "\(sus.detail)。确认被封就标记一下：30 天内其他账号不能用它的出口，避免一起被封。") {
                        if canManage {
                            Button("误报") {
                                model.manage(.riskUnbanAccount(account: account.id), on: peer)
                            }
                            .buttonStyle(.bordered)
                            .disabled(blocked != nil)
                            Button("确认被封…") {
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
                        Text("没有发现风险：出口、使用频率、和其他账号的关联都正常。")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        // 字大到一行只有几个字时，扣几分的标签放到上面
                        let row = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
                            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 10))
                        ForEach(rk.factors) { f in
                            row {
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
                            Text("关联的账号（最高 \(rk.maxLinkPct)%）")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(.secondary)
                            ForEach(rk.linked) { item in
                                let target = hostAccounts.first { $0.tool == account.tool && !$0.isAPI && $0.name == item.name }
                                TagLine(spacing: 8) {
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
                                    }
                                    Text("关联度 \(item.pct)%")
                                        .font(.caption.weight(.medium))
                                        .foregroundStyle(item.high ? .red : .secondary)
                                    if !item.summary.isEmpty {
                                        Text("· \(item.summary)")
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                            .oneLine()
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
            .alert("标记为已封号", isPresented: $confirmingBan) {
                Button("标记为已封号", role: .destructive) {
                    model.manage(.riskBan(account: account.id), on: peer)
                }
                Button("取消", role: .cancel) {}
            } message: {
                Text(Texts.riskBanAsk(tool: account.tool, name: account.name))
            }
        }
    }
}
