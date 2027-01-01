import CcaRemoteKit
import SwiftUI

/// 会话列表：一台电脑一组（照配对的先后），组里是它上面这台手机能接入的会话；别人只共享给这台手机看的会话另一组，在最后。看得见时 15 秒查一次，
/// 下拉也查。有电脑有定时任务时，顶上切换看会话还是定时任务（ScheduleViews.swift）
struct SessionsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion

    /// 「排序」：拖动右边的把手调整会话的先后（List 的编辑状态，只能挪、不能删）。不点它也能长按拖动
    private var editing: Bool { model.sortingSessions }
    private var editMode: Binding<EditMode> {
        Binding(get: { model.sortingSessions ? .active : .inactive }, set: { model.sortingSessions = $0.isEditing })
    }
    /// 有一台电脑上不止一个会话时才排得了
    private var sortable: Bool { model.peers.contains { (model.listing($0)?.sessions.count ?? 0) > 1 } }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let now = context.date.timeIntervalSince1970
            List {
                if model.isDemo {
                    Section {
                        Banner(systemImage: "sparkles", tint: .accentColor, title: "演示模式",
                               message: "这里的电脑和会话是模拟的，不联网。") {
                            Button("退出演示") { model.leaveDemo() }.buttonStyle(.bordered)
                        }
                        .listRowInsets(EdgeInsets())
                        .listRowBackground(Color.clear)
                    }
                }
                // 有电脑有定时任务：切换看会话还是定时任务（Mac App 的同一个切换）
                if model.scheduleOffered { RemoteModePicker() }
                if model.remoteModeShown == .schedule {
                    ScheduleSections(now: now)
                } else {
                    sessions(now)
                }
            }
            .listStyle(.insetGrouped)
            .environment(\.editMode, editMode)
        }
        .navigationTitle("远程会话")
        .refreshable { if model.remoteModeShown == .schedule { await model.refreshSchedules() } else { await model.fetch() } }
        .toolbar {
            PageToolbar(mark: { RemoteMark(size: 22) }, extraShown: model.remoteModeShown == .sessions && (editing || sortable), extra: {
                Button(editing ? "完成" : "排序") {
                    withAnimation(motion(.default)) { model.sortingSessions.toggle() }
                }
                .accessibilityHint(editing ? "结束排序" : "拖动会话右边的把手调整先后")
            })
        }
    }

    @ViewBuilder
    private func sessions(_ now: Double) -> some View {
        ForEach(model.peers) { p in
            MachineSection(peer: p, listing: model.listing(p), now: now)
        }
        if !model.shares.isEmpty {
            Section {
                ForEach(model.shares) { p in
                    SharedRow(peer: p, listing: model.listing(p), now: now)
                }
            } header: {
                HStack(spacing: 8) {
                    HeadIcon(systemName: "person.2")
                    Text(Texts.shareGroup).font(.subheadline.weight(.semibold)).foregroundStyle(.primary).textCase(nil)
                }
            }
        }
        Section {
            footer(now: now)
                .listRowBackground(Color.clear)
        }
    }

    private func footer(now: Double) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if model.loading, model.fetchedAt == nil {
                ProgressView()
            } else if let at = model.fetchedAt {
                Text(Texts.agoPhrase(now - at.timeIntervalSince1970) + "查询").monospacedDigit()
            }
            Text(model.sharedOnly ? Texts.sharedOnlyFooter
                 : "只有电脑上用 cca 启动、且打开了「之后启动的会话可以重新接入」的会话才会显示在这里。断开后，会话仍在电脑上运行。")
        }
        .font(.footnote)
        .foregroundStyle(.secondary)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 一台电脑：标题行是它的名字（和 Mac App 的 MachineLine 一样：电脑图标、名字、标签），下面是会话
private struct MachineSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let listing: PeerListing?
    let now: Double

    var body: some View {
        Section {
            if let l = listing {
                if l.gone {
                    Label("对方已取消配对，需要重新配对才能继续使用。", systemImage: "info.circle")
                        .font(.callout).foregroundStyle(.secondary)
                    Button("移除", role: .destructive) { model.unpair(peer) }
                } else if let f = l.failure {
                    Label(Texts.listFailure(f.code), systemImage: "exclamationmark.triangle")
                        .font(.callout).foregroundStyle(.orange)
                } else if l.status?.off == true, l.sessions.isEmpty {
                    // 那台电脑改成了不让这台手机接入（总览、共享与同步也这么说）
                    Label("电脑已不允许这台手机接入。", systemImage: "hand.raised")
                        .font(.callout).foregroundStyle(.secondary)
                } else {
                    if l.sessions.isEmpty {
                        Text(Self.empty(launch: model.launcher(peer) != nil, remoteOff: l.status?.remoteOn == false,
                                        manage: model.manageable(peer)))
                            .font(.callout).foregroundStyle(.secondary)
                    } else {
                        // 照这台手机记着的先后（拖动排过的，SessionOrder），同一次多账号协作的放在一起（领队在前，队员缩进挂在下面）；
                        // 读屏的用「上移」「下移」。只挪得了每一块的第一行（不在协作里的、领队；领队不在列表里时是第一个队员）：同一次协作的跟着一起挪
                        let ordered = model.sessions(l)
                        ForEach(Array(ordered.enumerated()), id: \.element.id) { i, s in
                            let block = AppModel.sessionBlock(ordered, at: i)
                            let head = block.lowerBound == i
                            SessionRow(peer: peer, session: s, now: now, nested: s.info.swarm?.worker == true,
                                       swarmNote: head ? Self.swarmNote(ordered[block]) : nil)
                                .moveDisabled(ordered.count < 2 || !head)
                                .accessibilityActions {
                                    if head, i > 0 {
                                        Button("上移") { model.stepSessions(of: l, at: i, up: true) }
                                    }
                                    if head, block.upperBound + 1 < ordered.count {
                                        Button("下移") { model.stepSessions(of: l, at: i, up: false) }
                                    }
                                }
                        }
                        .onMove { model.moveSessions(of: l, from: $0, to: $1) }
                    }
                    if let launcher = model.launcher(peer) {
                        LaunchRow(peer: peer, launcher: launcher)
                    }
                    // 「远程会话」的开关关着、电脑让这台手机远程管理：在这里就能请它打开（终端里启动的会话才接得上）
                    if l.status?.remoteOn == false, model.manageable(peer) {
                        let blocked = model.manageBlocked(peer)
                        Button { model.manage(.remote(on: true), on: peer) } label: {
                            RowWithNote {
                                Label(model.managingOp(on: peer) == .remote(on: true) ? "正在打开远程会话…" : "打开远程会话", systemImage: "play.circle")
                            } note: {
                                if let blocked, model.managingOp(on: peer) == nil { Text(blocked).font(.caption).foregroundStyle(.secondary).oneLine() }
                            }
                        }
                        .disabled(blocked != nil)
                        .accessibilityHint(blocked ?? "请电脑打开「远程会话」：之后在终端里启动的会话可以接入")
                    }
                }
            } else {
                HStack { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }.font(.callout)
            }
        } header: {
            HStack(spacing: 8) {
                // 那台电脑只让这台手机看、不让操作（Mac App「远程会话」页的「它接入这台 Mac 时」选了「只看」）
                MachineHeader(peer: peer, viewOnly: listing?.status?.allow == "view").layoutPriority(1)
                Spacer(minLength: 6)
                if model.manageable(peer) { MachineMenu(peer: peer) }
            }
            .textCase(nil)
        }
    }

    /// 一次多账号协作的第一行里的那一句（Texts.swarmSummary：几个队员、几个在等你……）；不在协作里的没有
    static func swarmNote(_ rows: ArraySlice<RemoteSession>) -> String? {
        guard let first = rows.first?.info.swarm else { return nil }
        return Texts.swarmSummary(rows.filter { $0.info.swarm?.worker == true }.map(\.info.turn), lead: !first.worker)
    }

    /// 没有会话时那句话（Mac App「远程会话」页的说法）：电脑上「远程会话」的开关关着时，终端里启动的会话接不上（远程启动的照样接得上）
    static func empty(launch: Bool, remoteOff: Bool, manage: Bool = false) -> String {
        if remoteOff {
            return "暂无可接入的会话。" + (launch ? "点「新建会话」在电脑上启动一个；" : "")
                + "电脑上「远程会话」的开关关着，在终端里启动的会话接不上："
                + (manage ? "点下面的「打开远程会话」（或在电脑上运行 cca remote on）。" : "先在电脑上打开它（或运行 cca remote on）。")
        }
        return launch ? "暂无可接入的会话。点「新建会话」在电脑上启动一个，或在电脑的终端里用 cca 启动。"
            : "暂无可接入的会话。在电脑的终端里用 cca 启动一个（例如 cca @账号），就会显示在这里。"
    }
}

/// 一行里左边要做什么（图标和字）、右边为什么现在点不了。字大到一行只有几个字时写到下面。不用 SideOrBelow：列表里的 Label 这时字绕着图标排，
/// 「新建会话」折成了两行，ViewThatFits 还当一行放得下，所以照字号换
private struct RowWithNote<Name: View, Note: View>: View {
    @Environment(\.dynamicTypeSize) private var size
    @ViewBuilder let name: Name
    @ViewBuilder let note: Note

    var body: some View {
        if size.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 4) {
                name
                note
            }
        } else {
            HStack(spacing: 12) {
                name
                Spacer(minLength: 6)
                note
            }
        }
    }
}

/// 「新建会话」：那台电脑让这台手机远程启动会话时才有（它的启动器在服务器上登记着），点了弹出挑模板的那一页。启动器不在线、
/// 电脑上还没有能用的模板时点不了（和 Mac App 一样）。弹出的那一页从这一行放大出来（SheetSource）
private struct LaunchRow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.sheetZoom) private var zoom
    let peer: Peer
    let launcher: HostLauncher

    var body: some View {
        let usable = launcher.usable && !launcher.info.templates.isEmpty
        Button {
            model.sheetSource = .launch(peer.pid)
            model.launchFor = LaunchTarget(peer: peer)
        } label: {
            RowWithNote {
                Label("新建会话", systemImage: "plus.circle")
                    .foregroundStyle(usable ? Color.accentColor : Color.secondary)
            } note: {
                if !launcher.usable {
                    Text(launcher.busy ? "无响应" : "离线").font(.caption).foregroundStyle(.secondary)
                } else if launcher.info.templates.isEmpty {
                    Text("暂无模板").font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .disabled(!usable)
        .zoomSource(.launch(peer.pid), in: zoom)
        .accessibilityHint(!launcher.usable ? (launcher.busy ? "电脑没有回应（可能已休眠）" : "电脑暂时没有连接服务器")
                           : usable ? "选择一个模板，在电脑上启动新会话" : "电脑上还没有能用的模板")
    }
}

/// 一个会话：状态点、名字、在哪个文件夹、开了多久；点一下接入（那台电脑只让看的只能看），已经开着它的终端的（iPad 分栏里显示着的：
/// 「已接入」）换过去（和 Mac App 的「切换」一样）；长按可以选只看、换一种接法、断开、起别名（重命名）、共享给别人，能操作的还能结束会话
/// （先问一句，列表里左滑也行）。
/// 账号的那一页也用它
struct SessionRow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.editMode) private var editMode
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    let session: RemoteSession
    let now: Double
    /// 多账号协作的队员：缩进、左边一道竖线，挂在领队下面（Mac App 的 SwarmBlock）
    var nested = false
    /// 一次协作的第一行（领队；领队不在列表里时是第一个队员）：这次协作现在怎么样（MachineSection.swarmNote）
    var swarmNote: String?
    @State private var confirmingEnd = false
    /// 正在起别名（弹出的框）、框里的字
    @State private var renaming = false
    @State private var aliasDraft = ""

    var body: some View {
        let detail = Texts.sessionDetail(session, now: now, cents: model.sessionCents(session, on: peer))
        let editing = editMode?.wrappedValue.isEditing == true
        // 这个会话在 App 里开着、还接着的终端（iPad 分栏里显示着的；iPhone 上看得到列表时一个都没接着）：点一下换过去，不再接一次
        let open = model.openTerminal(for: session.sid, on: peer.pid).flatMap { $0.isClosed ? nil : $0 }
        let ending = model.endingSessions.contains(session.sid)
        // 字大到一行只有几个字时，「离线」「正在结束…」写到下面：在右边要占去一小半宽；空的地方也收窄，协作的队员那一行里「Antigravity」不从中间断开
        let below = size.isAccessibilitySize
        Button {
            // 排序的时候点了不接入（拖的是右边的把手）
            guard !editing else { return }
            model.attach(session, on: peer, readOnly: open?.readOnly ?? false)
        } label: {
            HStack(spacing: below ? 6 : 12) {
                StatusDot(kind: session.attachable ? .on : session.busy ? .busy : .off)
                VStack(alignment: .leading, spacing: 3) {
                    TagLine {
                        Text(Texts.sessionName(session)).font(.body.weight(.medium)).foregroundStyle(.primary).oneLine()
                        // 起了别名的：后面再写是哪个程序、哪个账号（和 Mac App 一样）
                        if let aside = Texts.sessionAside(session) {
                            Text(aside).font(.subheadline).foregroundStyle(.secondary).oneLine()
                        }
                        if session.info.viewOnly { Tag(text: "只看", systemImage: "eye") }
                        if open != nil { Tag(text: "已接入", color: .green) }
                    }
                    if let tag = session.info.swarm { SwarmLine(tag: tag, turn: session.info.turn, note: swarmNote) }
                    // 内容简介（会话的标题，Mac App 的 RemoteSessionLine 一样放在名字下面）：有才有
                    if let topic = Texts.nonEmpty(session.info.topic) {
                        Text(topic).font(.subheadline).foregroundStyle(.primary).oneLine()
                    }
                    // 并行评审有意见等着定交不交（Codex、Antigravity 的会话，能操作的配对才有：会话的说明里的 review；Mac App 会话那一行底下的那一排）：
                    // 接进去在终端上面定
                    // （不用 Label：列表的行里它的图标占一整列，和字隔得很开）
                    if let r = session.info.review, r.pending {
                        HStack(spacing: 5) {
                            Image(systemName: "text.bubble").imageScale(.small).accessibilityHidden(true)
                            Text(Texts.reviewWaiting(r.n, to: r.to)).oneLine()
                        }
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    }
                    // 共享着的（会话的说明里的 shared，能操作的配对才有）：给了几个；给了谁在长按菜单的「共享…」里看
                    if session.info.shared > 0 {
                        HStack(spacing: 5) {
                            Image(systemName: "person.2").imageScale(.small).accessibilityHidden(true)
                            Text(Texts.shareRow(session.info.shared)).oneLine()
                        }
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    }
                    if !detail.isEmpty {
                        Text(detail).font(.caption).foregroundStyle(.secondary).oneLine(4).truncationMode(.middle).monospacedDigit()
                    }
                    if below, ending || !session.attachable { HStack(spacing: 6) { state(ending: ending) } }
                }
                Spacer(minLength: below ? 0 : 6)
                if ending || !session.attachable {
                    if !below { state(ending: ending) }
                } else if !editing {
                    Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary).cappedSize()
                }
            }
            .padding(.leading, nested ? below ? 8 : 18 : 0)
            .overlay(alignment: .leading) {
                if nested { Rectangle().fill(.quaternary).frame(width: 1).padding(.leading, below ? 1 : 5).accessibilityHidden(true) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!session.attachable && !editing)
        .contextMenu {
            if session.attachable {
                if let open {
                    Button { model.show(open) } label: { Label("切换到它的终端", systemImage: "arrow.right.circle") }
                    if !session.info.viewOnly {
                        Button { model.attach(session, on: peer, readOnly: !open.readOnly) } label: {
                            Label(open.readOnly ? "改成可以操作（重新接入）" : "改成只看（重新接入）", systemImage: open.readOnly ? "keyboard" : "eye")
                        }
                    }
                    Button { model.closeTerminal(open) } label: {
                        MenuLabel("断开", note: "会话仍在电脑上运行", systemImage: "xmark.circle")
                    }
                } else {
                    if !session.info.viewOnly {
                        Button { model.attach(session, on: peer, readOnly: false) } label: { Label("接入", systemImage: "terminal") }
                    }
                    Button { model.attach(session, on: peer, readOnly: true) } label: { Label("只看，不操作", systemImage: "eye") }
                }
                // 起别名：记在会话里，电脑上、Mac App、别的手机都照它显示（宿主说改得了的：能操作、电脑上的 cca 认）
                if session.info.canRename, !model.renamingSessions.contains(session.sid) {
                    Button {
                        aliasDraft = session.info.alias
                        renaming = true
                    } label: { Label("重命名…", systemImage: "pencil") }
                }
                // 共享给 Team 里的设备、Team 外面的人（经远程管理请那台电脑做）
                if model.canOpenShare(session, on: peer), !ending {
                    Button { model.openShare(session, on: peer) } label: { Label(Texts.shareMenu, systemImage: "person.2") }
                }
                if session.info.canEnd, !ending {
                    Button(role: .destructive) { confirmingEnd = true } label: { Label("结束会话…", systemImage: "stop.circle") }
                }
            }
            // 多账号协作的领队：这次协作的看板（电脑让这台手机管理它时，经远程管理要；会话离线了也看得了）
            if model.canOpenBoard(session, on: peer) {
                Button { model.openBoard(session, on: peer) } label: {
                    MenuLabel("看板", note: Texts.swarmBoardHint(session.info.swarm?.board ?? 0), systemImage: "list.bullet.rectangle")
                }
            }
        }
        .alert("给会话起个别名", isPresented: $renaming) {
            TextField("别名", text: $aliasDraft, prompt: Text("比如「修登录超时」"))
            Button("保存") { model.rename(session, on: peer, alias: aliasDraft) }
            if !session.info.alias.isEmpty {
                Button("去掉别名") { model.rename(session, on: peer, alias: "") }
            }
            Button("取消", role: .cancel) {}
        } message: {
            Text("「\(Texts.sessionTitle(session))」（在「\(peer.name)」上）。别名记在会话里：电脑、Mac App、手机上都显示这个名字，会话结束后就没了。最多 \(SessionInfo.aliasMax) 个字。")
        }
        .swipeActions(edge: .leading, allowsFullSwipe: false) {
            if !editing, model.canOpenBoard(session, on: peer) {
                Button { model.openBoard(session, on: peer) } label: { Label("看板", systemImage: "list.bullet.rectangle") }
                    .tint(.blue)
            }
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            if session.attachable, session.info.canEnd, !ending {
                Button { confirmingEnd = true } label: { Label("结束", systemImage: "stop.circle") }
                    .tint(.red)
            }
        }
        .confirmationDialog("结束这个会话？", isPresented: $confirmingEnd, titleVisibility: .visible) {
            Button("结束会话", role: .destructive) { model.end(session, on: peer) }
            Button("取消", role: .cancel) {}
        } message: {
            Text(Texts.endSessionWarning(session))
        }
        // 同一次协作的几行之间不画分隔线：看得出是一块
        .listRowSeparator(nested ? .hidden : .automatic, edges: .top)
        .accessibilityHint(hint(open: open != nil))
    }

    /// 正在结束、接不进去的说一声（Mac App 的 remoteStateNote：宿主没有回应（被挂起了、睡着了）是「无响应」）
    @ViewBuilder
    private func state(ending: Bool) -> some View {
        if ending { ProgressView().controlSize(.small) }
        Text(ending ? "正在结束…" : session.busy ? "无响应" : "离线").font(.caption).foregroundStyle(.secondary)
    }

    private func hint(open: Bool) -> String {
        let board = model.canOpenBoard(session, on: peer) ? "。长按或右滑可以看这次协作的看板" : ""
        return what(open: open) + board
    }

    private func what(open: Bool) -> String {
        let what: String
        if !session.attachable {
            what = session.busy ? "电脑没有回应（可能已休眠）" : "电脑离线"
        } else if open {
            what = "已接入：切换到它的终端"
        } else {
            what = session.info.viewOnly ? "打开终端查看这个会话" : "打开终端，查看和操作这个会话"
        }
        // 协作的队员：先念它这一轮怎么样了、该谁做什么（Mac App 标签的悬停说明）
        guard session.info.swarm?.worker == true else { return what }
        return Texts.swarmTurnHelp(session.info.turn) + "。" + what
    }
}

/// 多账号协作的标签（Mac App 的 SwarmTags）：领队是「领队」，队员是「队员 名字」和它这一轮怎么样了（做完了绿、在等你橙、出错了红）；
/// 一次协作的第一行后面再写这次协作现在怎么样
private struct SwarmLine: View {
    let tag: SwarmTag
    let turn: SwarmTurn?
    let note: String?

    var body: some View {
        TagLine {
            if tag.worker {
                Tag(text: "队员 \(tag.name)")
                Tag(text: Texts.swarmTurn(turn), color: Self.color(turn))
            } else {
                Tag(text: "领队", systemImage: "person.3")
            }
            if let note { Text(note).font(.caption).foregroundStyle(.secondary).oneLine() }
        }
    }

    static func color(_ t: SwarmTurn?) -> Color? {
        switch t?.state {
        case .done?: return .green
        case .ask?: return .orange
        case .failed?: return .red
        default: return nil
        }
    }
}
