import SwiftUI

/// 分流页的「代理中转」（PROTOCOL 2.5）：账号的节点从这里直接连不上时先连到哪个中转，走 Cloudflare 的中转连哪些优选 IP。有哪些中转、哪些节点要经它
/// 由 Team 的管理员定（`cca team relay`），这里只选用哪一个；路由器上的、内置代理的各选各的，列的是正在看的那一边。没有 Team 定中转时不放这一节。
/// 账号的节点在几个 Team 里都要经中转连时，一个节点只能经一个 Team 的：最上面一行选优先用哪个 Team 的
struct RelaySection: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let teams = model.relayTeams(place), rivals = model.relayRivals(place)
        if !teams.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                SectionHeader(Texts.relayTitle) {
                    SectionAction(model.relayTesting == nil ? "测延迟" : "测试中…", systemImage: "gauge.with.dots.needle.33percent") { model.testRelays(place) }
                        .disabled(model.relayTesting != nil || busy)
                        .help("经每个中转、每个优选 IP 连一次海外，再经现在的中转连一次账号的节点")
                }
                Text(Texts.relayCaption)
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if !rivals.isEmpty { RelayPreferRow(teams: rivals, place: place) }
                ForEach(teams) { t in
                    RelayTeamRows(team: t, place: place, teams: teams, delays: model.relayDelays[place]?.first { $0.team == t.team })
                }
            }
            .disabled(away)
        }
    }

    /// 正在看的那一边；还没查到现在走哪边时照配置的（有路由器先看路由器）
    private var place: RelayPlace {
        switch model.live?.route {
        case .some(.router): return .router
        case .some(.local): return .local
        default: return model.liveRoute == .local || !model.routerConfigured ? .local : .router
        }
    }

    private var busy: Bool { model.relayJob != nil }
    /// 连不上路由器：路由器上的中转现在改不了
    private var away: Bool { place == .router && model.live?.router?.reachable == false }
}

/// 几个 Team 都要经中转连的节点优先用哪个 Team 的中转（选单）。还没选过的说清楚现在用的是谁的
private struct RelayPreferRow: View {
    @Environment(AppModel.self) private var model
    /// 共用着节点的那几个 Team
    let teams: [RelayTeam]
    let place: RelayPlace

    var body: some View {
        let now = model.relayPreferred(place), open = now == nil && teams.contains(where: \.preferOpen)
        InfoRow(Text(Texts.relayPreferLabel(teams)), systemImage: "person.3", tint: open ? .orange : nil, value: {
            HStack(spacing: 8) {
                if let j = model.relayJob, j.kind == .prefer, j.place == place { ProgressView().controlSize(.small) }
                Picker(Texts.relayPreferTitle, selection: Binding(get: { now }, set: { pick in
                    if let t = teams.first(where: { $0.team == pick }) { model.preferRelay(t, place) }
                })) {
                    if now == nil {
                        Text(Texts.relayPreferNone(teams)).tag(String?.none)
                        Divider()
                    }
                    ForEach(teams) { t in Text(Texts.relayPreferChoice(t)).tag(Optional(t.team)) }
                }
                .labelsHidden()
                .fixedSize()
                .disabled(model.relayJob != nil)
            }
        }, actions: {})
    }
}

/// 一个 Team 的几行：用哪个中转（选单），测出来的延迟，走 Cloudflare 的中转各一行优选 IP。节点现在都经别的 Team 的中转连时换它的不起作用：
/// 只说经谁的
private struct RelayTeamRows: View {
    @Environment(AppModel.self) private var model
    let team: RelayTeam
    let place: RelayPlace
    /// 这一边的各个 Team
    let teams: [RelayTeam]
    /// 「测延迟」的结果（同一个 Team 的）；没测过是 nil
    let delays: RelayTeam?

    var body: some View {
        if team.allAway {
            InfoRow(Text(Texts.relayAway(team, teams)), systemImage: "arrow.triangle.branch", actions: {})
        } else {
            InfoRow(Text(Texts.relayLabel(team)), systemImage: "arrow.triangle.branch", value: {
                HStack(spacing: 8) {
                    if case .use = job?.kind { ProgressView().controlSize(.small) }
                    Picker(Texts.relayTitle, selection: Binding(get: { model.relayUse(team, place) }, set: { model.useRelay(team, place, name: $0) })) {
                        ForEach(team.relays) { r in Text(Texts.relayChoice(r)).tag(r.name) }
                        Divider()
                        Text(Texts.relayDirectChoice).tag(RelayTeam.direct)
                    }
                    .labelsHidden()
                    .fixedSize()
                    .disabled(model.relayJob != nil)
                }
            }, actions: {})
            if !team.shared.isEmpty { note(Texts.relayAway(team, teams)) }
        }
        // 几个 Team 的都没写进去时只说一次（同步一次就都写了）
        if place == .router && team.pending && teams.first(where: \.pending)?.team == team.team {
            InfoRow(Text(Texts.relayPending), systemImage: "clock", value: {}, actions: {
                RowAction("同步路由器", systemImage: "arrow.triangle.2.circlepath") { model.syncRouter() }
                    .help(Texts.relayPendingHelp)
            })
            .disabled(model.syncActivity != nil)
        }
        if !team.allAway {
            if let d = delays { ForEach(Texts.relayDelays(d), id: \.self) { note($0) } }
            ForEach(team.relays.filter(\.cf)) { r in ipRow(r) }
        }
    }

    /// 上面一行下面接着的一句，和它的字对齐（图标 20 加间距 8）
    private func note(_ line: String) -> some View {
        Text(line)
            .font(.callout).foregroundStyle(.secondary).monospacedDigit()
            .fixedSize(horizontal: false, vertical: true)
            .padding(.leading, 28)
    }

    private var job: AppModel.RelayJob? {
        model.relayJob.flatMap { $0.team == team.team && $0.place == place ? $0 : nil }
    }

    private func editing(_ r: RelayTeam.Node) -> Bool {
        model.relayDraft.map { $0.team == team.team && $0.place == place && $0.node == r.name } ?? false
    }

    @ViewBuilder
    private func ipRow(_ r: RelayTeam.Node) -> some View {
        let speeding = model.relaySpeeding(team, place, node: r.name)
        TimelineView(.periodic(from: .now, by: 30)) { context in
            InfoRow(Text(speeding ? "\(r.name)：\(Texts.relaySpeeding)" : Texts.relayIPs(r, now: context.date.timeIntervalSince1970)), systemImage: "bolt", value: {
                if speeding { ProgressView().controlSize(.small) }
            }, actions: {
                RowAction("测速", systemImage: "speedometer") { model.speedRelay(team, place, node: r.name) }
                    .help(Texts.relaySpeedHelp)
                RowAction("自己填…", systemImage: "pencil") {
                    model.relayDraft = .init(team: team.team, place: place, node: r.name, text: r.ips.joined(separator: " "))
                }
                .disabled(editing(r))
                if !r.ips.isEmpty {
                    RowAction("不用优选 IP", systemImage: "xmark.circle") { model.setRelayIPs(team, place, node: r.name, ips: []) }
                        .help("照中转自己的域名连")
                }
            })
            .disabled(model.relayJob != nil)
            .help(r.ips.joined(separator: "\n"))
        }
        if editing(r) { editor(r) }
    }

    private func editor(_ r: RelayTeam.Node) -> some View {
        let ips = AppModel.forwarderDomains(model.relayDraft?.text ?? "")
        return HStack(spacing: 10) {
            TextField(Texts.relayIPsPrompt, text: Binding(get: { model.relayDraft?.text ?? "" }, set: { model.relayDraft?.text = $0 }))
                .textFieldStyle(.roundedBorder)
                .frame(maxWidth: 420)
                .onSubmit { if !ips.isEmpty { model.setRelayIPs(team, place, node: r.name, ips: ips) } }
            GlassRow(spacing: 10) {
                SectionAction("改好", systemImage: "checkmark", prominent: true) { model.setRelayIPs(team, place, node: r.name, ips: ips) }
                    .disabled(ips.isEmpty)
                SectionAction("取消", systemImage: "xmark") { model.relayDraft = nil }
            }
        }
        .padding(.leading, 28)
        .disabled(model.relayJob != nil)
    }
}
