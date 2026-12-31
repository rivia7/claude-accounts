import CcaRemoteKit
import SwiftUI

/// 「共享与同步」（Mac App 的 SharingPage、TeamsCard）：配对过的电脑在哪个 Team 里、在里面怎么样（配置同步了没有、是不是管理员、
/// 分给它几个账号）。这台手机经这个 Team 的服务器和电脑配对、接入会话、看账号的状态。一个 Team 一块，里面是这个 Team 里的几台电脑；
/// 照那台电脑上的 cca 给的说（config.teams 里这个配对所在的那一项，跟账号的状态一起放上来），这里只排版。加入、新建、邀请、退出都在电脑上做；
/// Team 定了代理中转的，这里能换、能测速（RelaySection）；让这台手机远程管理的电脑，从这里点进它上面所有账号的浏览器（MachineBrowsers）
struct SharingView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let found = SharingGroups(model)
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                Text("电脑所在的 Team：管理员定好每个账号走哪个节点、分给哪些设备；设备统计、折合金额经这个 Team 的服务器在几台设备之间同步。这台手机也经这台服务器和电脑配对、接入会话。")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                ForEach(found.teams) { TeamCard(group: $0) }
                if !found.others.isEmpty { OtherMachines(rows: found.others) }
                Text("加入或新建 Team、邀请设备、分配账号，请在电脑上的 cca App 的「共享与同步」中操作（或在终端运行 cca team）。")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .padding(.bottom, 30)
            .pageColumn()
        }
        .navigationTitle("共享与同步")
        .refreshable { await model.fetch() }
        .toolbar { PageToolbar(mark: { SharingMark(size: 22) }) }
    }
}

/// 一个 Team 里的一台电脑：配对的那台、它放上来的这个 Team 的状态、这个 Team 的代理中转在它那里用的是哪个
struct TeamMachine: Identifiable {
    let peer: Peer
    let team: HostTeam
    let relays: [HostRelay]
    var id: String { peer.pid }
}

/// 一个 Team：同名、同一台服务器的算一个（几台电脑在同一个 Team 里）
struct TeamGroup: Identifiable {
    let name: String
    let host: String
    var machines: [TeamMachine]
    var id: String { name + "\u{0}" + host }

    /// 浏览器服务是哪一档：几台电脑说的是同一个 Team 的，照管理员的那台的（成员的要等配置同步到）
    var plan: HostBrowserPlan? {
        machines.first { $0.team.isAdmin && $0.team.plan != nil }?.team.plan ?? machines.lazy.compactMap(\.team.plan).first
    }
}

/// 按 Team 分好的电脑（照配对的先后）；没放上来 Team 的状态的电脑另列，说为什么
struct SharingGroups {
    var teams: [TeamGroup] = []
    var others: [(peer: Peer, text: String)] = []

    @MainActor
    init(_ model: AppModel) {
        for p in model.peers {
            guard let l = model.listing(p) else {
                others.append((p, "正在查询…"))
                continue
            }
            if l.gone {
                others.append((p, "对方已取消配对，需要重新配对才能继续使用。"))
            } else if let st = l.status {
                if st.off {
                    others.append((p, "电脑已不允许这台手机接入。"))
                } else if let t = st.team {
                    let key = t.name + "\u{0}" + t.host
                    let m = TeamMachine(peer: p, team: t, relays: st.relays)
                    if let i = teams.firstIndex(where: { $0.id == key }) {
                        teams[i].machines.append(m)
                    } else {
                        teams.append(TeamGroup(name: t.name, host: t.host, machines: [m]))
                    }
                } else {
                    others.append((p, "电脑上的 cca 没有上传 Team 的状态：更新到最新版并查询一次用量后就会显示。"))
                }
            } else if let f = l.failure {
                others.append((p, Texts.listFailure(f.code)))
            } else {
                others.append((p, l.statusServed ? "电脑还没上传状态：把电脑上的 cca 更新到最新版并查询一次用量后就会显示。"
                                  : "这台电脑使用的服务器还不支持在手机上查看状态，需要管理员更新服务器。"))
            }
        }
    }
}

/// 一个 Team 的身份（Mac App 的 TeamIdentity），它那张卡片的标题：牌子、名字，下面是哪一档、电脑在里面是什么，再下面是服务器。颜色只在牌子上
private struct TeamIdentity: View {
    let group: TeamGroup

    var body: some View {
        let plan = group.plan
        HStack(spacing: 12) {
            if let plan {
                TierSeal(tier: plan.liveTier, size: 40)
            } else {
                Image(systemName: "person.3").font(.title3).foregroundStyle(.secondary).frame(width: 40, height: 40).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(Texts.nonEmpty(group.name) ?? "Team").font(.title3.weight(.semibold)).lineLimit(2)
                TagLine(spacing: 5) {
                    if let plan {
                        Text(plan.expired ? "\(plan.label) 到期了" : plan.label).fontWeight(.medium)
                            .foregroundStyle(plan.expired ? Color.orange : Color.primary)
                            .accessibilityLabel(Texts.browserPlanName(plan.label) + (plan.expired ? "，到期了" : ""))
                        Text("·").foregroundStyle(.secondary).accessibilityHidden(true)
                    }
                    Text(Texts.teamStanding(owner: group.machines.contains { $0.team.isOwner }, admin: group.machines.contains { $0.team.isAdmin }))
                        .foregroundStyle(.secondary)
                }
                .font(.subheadline)
                if !group.host.isEmpty {
                    Text(group.host).font(.caption.monospaced()).foregroundStyle(.secondary).oneLine().truncationMode(.middle)
                        .accessibilityLabel("服务器 " + group.host)
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// 一个 Team 一块（Mac App 的 TeamBlock）：是哪一档、叫什么、服务器，下面是在这个 Team 里的几台电脑
private struct TeamCard: View {
    let group: TeamGroup

    var body: some View {
        let plan = group.plan
        VStack(alignment: .leading, spacing: 14) {
            TeamIdentity(group: group)
            if let plan {
                InfoLine(text: Texts.teamBrowser(plan, now: Date().timeIntervalSince1970), systemImage: "globe", tint: plan.expired ? .orange : nil)
            }
            let explain = group.machines.first { !$0.relays.isEmpty }?.id
            ForEach(group.machines) { m in
                Divider()
                MachineInTeam(machine: m, explainsRelay: m.id == explain)
            }
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
    }
}

/// 一台电脑在这个 Team 里：名字和是不是管理员，状态（同步了没有）、服务器要不要更新、在里面叫什么和分给它几个账号、入口，它上面所有账号的浏览器
/// （代理中转那一段长，排在它后面就要往下滚两屏才看得到），代理中转（Team 定了的）
private struct MachineInTeam: View {
    let machine: TeamMachine
    /// 代理中转带着那一段说明（这个 Team 里头一台有它的电脑）
    let explainsRelay: Bool

    var body: some View {
        let t = machine.team
        VStack(alignment: .leading, spacing: 8) {
            TagLine(spacing: 8) {
                HStack(spacing: 8) {
                    HeadIcon(systemName: "desktopcomputer")
                    Text(machine.peer.name).font(.body.weight(.medium)).oneLine()
                }
                if let role = Texts.teamRole(t) { Tag(text: role) }
            }
            .accessibilityElement(children: .combine)
            InfoLine(text: Texts.teamState(t), systemImage: Self.symbol(t.state), tint: Self.tint(t.state))
            if let u = Texts.teamServerUpdate(t) {
                InfoLine(text: u, systemImage: "arrow.up.circle", tint: .orange)
            }
            InfoLine(text: Texts.teamSummary(t, host: false), systemImage: "person.crop.circle")
            if let entries = Texts.teamEntries(t) {
                // 入口（服务器之外的地址）：有几个、这台电脑现在经哪条路连服务器
                InfoLine(text: entries, systemImage: "arrow.triangle.branch")
            }
            MachineBrowsers(peer: machine.peer)
            if !machine.relays.isEmpty { RelaySection(peer: machine.peer, relays: machine.relays, explained: explainsRelay) }
        }
    }

    static func symbol(_ s: String) -> String {
        switch s {
        case "ok": return "checkmark.circle"
        case "pending", "local": return "clock"
        default: return "exclamationmark.triangle"
        }
    }

    static func tint(_ s: String) -> Color? {
        switch s {
        case "ok": return .green
        case "pending", "local": return nil
        default: return .orange
        }
    }
}

/// 去一台电脑上所有账号的浏览器（BrowsersView；Mac App「共享与同步」页的「浏览器」）的那一行：它让这台手机远程管理、能一起备份时才有
private struct MachineBrowsers: View {
    @Environment(AppModel.self) private var model
    let peer: Peer

    var body: some View {
        if model.canOpenBrowsers(peer) {
            NavigationLink(value: BrowsersRef(pid: peer.pid)) {
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(Texts.browsersTitle).font(.callout.weight(.medium))
                        Text(Texts.browsersEntry).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 6)
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary)
                        .cappedSize()
                }
                .padding(.vertical, 6)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
        }
    }
}

/// 一行说明（Mac App 的 InfoRow）：前面一个小图标（有颜色的是状态），字灰色（要处理的用状态的颜色）
struct InfoLine: View {
    let text: String
    let systemImage: String
    var tint: Color?

    var body: some View {
        Label {
            Text(text).foregroundStyle(tint == .orange ? Color.orange : Color.secondary).fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: systemImage).foregroundStyle(tint ?? .secondary).cappedSize()
        }
        .font(.callout)
    }
}

/// 没放上来 Team 的状态的电脑：说为什么
private struct OtherMachines: View {
    let rows: [(peer: Peer, text: String)]

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Label("其他电脑", systemImage: "desktopcomputer").font(.headline)
            ForEach(rows, id: \.peer.pid) { r in
                Divider()
                VStack(alignment: .leading, spacing: 6) {
                    MachineHeader(peer: r.peer)
                    Text(r.text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    MachineBrowsers(peer: r.peer)
                }
            }
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
    }
}
