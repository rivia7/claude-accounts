import CcaRemoteKit
import SwiftUI

/// 一台电脑的「代理中转」（Mac App 分流页的同一节，docs/dev/relay.md）：这个 Team 的节点从那台电脑上先连到哪个中转，走 Cloudflare 的中转连哪些
/// 优选 IP。有哪些中转、哪些节点要经它由 Team 的管理员定，这里选用哪一个；路由器上的、内置代理的各选各的，一边一块。那台电脑让这台手机远程管理时
/// 能换、能测速、能自己填、能测延迟（都在电脑上运行 cca relay，说法照它回的），没让的只看得到用的是哪个。优选 IP 的地址不放到手机上，只有几个、
/// 什么时候定的。那台电脑在几个 Team 里、节点在几个 Team 里都要经中转连时，一个节点只能经一个 Team 的：现在经别的 Team 的另写一行，能管理的可以改成
/// 优先用这个 Team 的
struct RelaySection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let relays: [HostRelay]
    /// 带着开头那一段说明（同一个 Team 里几台电脑都有时只写一遍）
    var explained = true

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(Texts.relayTitle).font(.callout.weight(.medium))
            if explained { note(Texts.relayCaption) }
            ForEach(relays) { RelayRows(peer: peer, relay: $0) }
            if !model.manageable(peer) { note(Texts.relayOnComputer) }
        }
        .padding(.top, 4)
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// 一边（路由器、内置代理）的几行：哪些节点、用哪个中转，经别的 Team 的中转连的节点，走 Cloudflare 的中转各一行优选 IP，测出来的延迟。要经中转的节点
/// 都经别的 Team 的时（allAway）换中转、测速不起作用：只剩那一行和「优先用这个 Team 的中转」
private struct RelayRows: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let relay: HostRelay
    /// 正在给哪个中转填优选 IP；写错了的留着，下次打开还在
    @State private var filling: HostRelay.Hop?
    @State private var draft = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text(Texts.relayPlace(relay.place)).font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                Spacer(minLength: 8)
                if manage, !relay.allAway {
                    ManageAction(title: "测延迟", busyTitle: "测试中…", systemImage: "arrow.clockwise",
                                 busy: running == .relayTest(place: relay.place), blocked: blocked, hint: Texts.relayTestHelp) {
                        model.manage(.relayTest(place: relay.place), on: peer)
                    }
                }
            }
            if !relay.allAway {
                // 一行放不下（节点的名字长、字号大）时选单在下面
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 10) {
                        Text(Texts.relayLabel(relay)).lineLimit(1)
                        Spacer(minLength: 8)
                        choice
                    }
                    VStack(alignment: .leading, spacing: 8) {
                        Text(Texts.relayLabel(relay)).fixedSize(horizontal: false, vertical: true)
                        choice
                    }
                }
                .font(.callout)
            }
            if relay.awayCount > 0 {
                InfoLine(text: Texts.relayAway(relay), systemImage: "person.3")
                if manage {
                    ManageAction(title: Texts.relayPreferThis, busyTitle: "正在更换…", systemImage: "arrow.triangle.swap",
                                 busy: running == .relayPrefer(place: relay.place), blocked: blocked, hint: Texts.relayPreferHelp) {
                        model.manage(.relayPrefer(place: relay.place), on: peer)
                    }
                }
            }
            if relay.waiting { InfoLine(text: Texts.relayWaiting, systemImage: "clock") }
            if !relay.allAway {
                TimelineView(.periodic(from: .now, by: 60)) { ctx in
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(relay.hops.filter(\.cf)) { ipRow($0, now: ctx.date.timeIntervalSince1970) }
                    }
                }
            }
            ForEach(model.relayDelays(peer, relay.place), id: \.self) { line in
                Text(line).font(.callout).monospacedDigit().foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .alert(filling.map { Texts.relayIPsTitle($0) } ?? "", isPresented: Binding(get: { filling != nil }, set: { if !$0 { filling = nil } }),
               presenting: filling) { h in
            TextField("192.0.2.1 192.0.2.2", text: $draft)
                .keyboardType(.numbersAndPunctuation)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("保存") { save(h) }
            Button("取消", role: .cancel) { draft = "" }
        } message: { h in
            Text(Texts.relayIPsMessage(h))
        }
    }

    private var manage: Bool { model.manageable(peer) }
    private var blocked: String? { model.manageBlocked(peer) }
    private var running: ManageOp? { model.managingOp(on: peer) }

    /// 用哪个：能换的是选单（正在换的先显示换成的那个、转圈），不能的只写出来
    @ViewBuilder
    private var choice: some View {
        let moving: String? = {
            if case .relayUse(let w, let r)? = running, w == relay.place { return r }
            return nil
        }()
        let use = moving ?? relay.use
        let title = relay.hops.first { $0.id == use }.map(Texts.relayChoice) ?? Texts.relayDirectChoice
        if manage {
            HStack(spacing: 8) {
                if moving != nil { ProgressView().controlSize(.small) }
                Menu {
                    Picker(Texts.relayTitle, selection: Binding(get: { use }, set: { r in
                        if r != use { model.manage(.relayUse(place: relay.place, relay: r), on: peer) }
                    })) {
                        ForEach(relay.hops) { Text(Texts.relayChoice($0)).tag($0.id) }
                        Text(Texts.relayDirectChoice).tag(HostRelay.direct)
                    }
                } label: {
                    FilterChipLabel(title: title)
                }
                .disabled(blocked != nil)
                .accessibilityLabel(Texts.relayLabel(relay))
                .accessibilityValue(title)
                .accessibilityHint(blocked ?? "")
            }
        } else {
            Text(title).foregroundStyle(.secondary)
        }
    }

    /// 一个走 Cloudflare 的中转：有几个优选 IP、什么时候定的；能管理的右边是测速、自己填、不用优选 IP
    private func ipRow(_ h: HostRelay.Hop, now: Double) -> some View {
        let speeding = running == .relaySpeed(place: relay.place, relay: h.id)
        let saving: Bool = {
            if case .relayIPs(let w, let r, _)? = running { return w == relay.place && r == h.id }
            return false
        }()
        return HStack(spacing: 8) {
            InfoLine(text: speeding ? "\(h.name)：\(Texts.relaySpeeding)" : Texts.relayIPs(h, now: now), systemImage: "bolt")
            Spacer(minLength: 4)
            if speeding || saving {
                ProgressView().controlSize(.small).frame(minWidth: 32, minHeight: 32)
            } else if manage {
                Menu {
                    Button { model.manage(.relaySpeed(place: relay.place, relay: h.id), on: peer) } label: {
                        Label { Text("测速"); Text(Texts.relaySpeedHelp) } icon: { Image(systemName: "gauge.with.dots.needle.50percent") }
                    }
                    Button { filling = h } label: { Label("自己填…", systemImage: "pencil") }
                    if h.ips > 0 {
                        Button { model.manage(.relayIPs(place: relay.place, relay: h.id, ips: []), on: peer) } label: {
                            Label("不用优选 IP", systemImage: "xmark.circle")
                        }
                    }
                } label: {
                    Image(systemName: "ellipsis.circle").font(.body).frame(minWidth: 32, minHeight: 32).contentShape(Rectangle())
                }
                .disabled(blocked != nil)
                .accessibilityLabel(Texts.relayIPsTitle(h))
                .accessibilityHint(blocked ?? "")
            }
        }
    }

    private func save(_ h: HostRelay.Hop) {
        guard let ips = HostRelay.ips(draft) else {
            model.showToast(Texts.relayIPsBad, .warning)
            return
        }
        draft = ""
        if !ips.isEmpty { model.manage(.relayIPs(place: relay.place, relay: h.id, ips: ips), on: peer) }
    }
}
