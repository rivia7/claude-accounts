import CcaRemoteKit
import SwiftUI

// 「远程会话」页的「定时任务」（docs/dev/schedule.md「手机上」；Mac App 的 SchedulePage.swift；Android 的 ui/ScheduleViews.kt 照这一份）：那台电脑到点自己照会话模板
// 开一个会话去做定好的事。上面是有哪些任务、最近几次做得怎么样，下面是能照着加的现成任务；加、改、现在就跑、合并都是经远程管理请那台电脑上的 cca 做的

/// 「远程会话」页顶上的切换：会话、定时任务（有电脑有定时任务时才有）
struct RemoteModePicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        Section {
            Picker("看什么", selection: $model.remoteMode) {
                Text("会话").tag(RemoteMode.sessions)
                Text(Texts.scheduleTitle).tag(RemoteMode.schedule)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .listRowBackground(Color.clear)
            .listRowInsets(EdgeInsets())
        } footer: {
            if model.remoteModeShown == .schedule { Text(Texts.scheduleAbout) }
        }
    }
}

/// 一台电脑一组，先后照配对的；几台都有时，运行、推荐的那两节的标题后面写上是哪台
struct ScheduleSections: View {
    @Environment(AppModel.self) private var model
    let now: Double

    var body: some View {
        let shelves = model.scheduleShelves
        ForEach(shelves) { s in
            TaskSection(shelf: s, now: now)
            if !s.runs.isEmpty { RunSection(shelf: s, named: shelves.count > 1, now: now) }
            if s.manageable, !s.presets.isEmpty { PresetSection(shelf: s, named: shelves.count > 1) }
        }
        let missing = model.scheduleMissing
        if !missing.isEmpty {
            Section {
            } footer: {
                Text(Texts.scheduleMissing(missing))
            }
        }
    }
}

/// 小标题：「最近的运行」，几台电脑时后面写上是哪台
private func heading(_ title: String, _ shelf: ScheduleShelf, named: Bool) -> some View {
    Text(named ? title + " · " + shelf.peer.name : title).textCase(nil).oneLine()
}

/// 一行小字，前面一个图标（不用 Label：列表的行里它的图标占一整列，和字隔得很开）
private struct NoteLine: View {
    let text: String
    let systemImage: String
    var tint = Color.orange

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            Image(systemName: systemImage).imageScale(.small).foregroundStyle(tint).accessibilityHidden(true)
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 「全部 N 个」「收起」
private struct ShowAll: View {
    let all: String
    @Binding var open: Bool
    @Environment(\.motion) private var motion

    var body: some View {
        Button(open ? "收起" : all) { withAnimation(motion(.default)) { open.toggle() } }
            .font(.callout)
    }
}

/// 一行里的字和右边的按钮、开关；字大到一行只有几个字时右边的写到下面
private struct RowWithControl<Content: View, Control: View>: View {
    @ViewBuilder let content: Content
    @ViewBuilder let control: Control
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if size.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 10) {
                content
                control
            }
        } else {
            HStack(spacing: 12) {
                content
                control
            }
        }
    }
}

// MARK: 任务

/// 一台电脑的任务：标题是那台电脑（和「会话」那一边一样），最下面「新建任务…」
private struct TaskSection: View {
    @Environment(AppModel.self) private var model
    let shelf: ScheduleShelf
    let now: Double

    var body: some View {
        let asking = shelf.peers.contains { model.schedulesAsking.contains($0.pid) }
        let why = shelf.peers.lazy.compactMap { model.scheduleFailures[$0.pid] }.first
        Section {
            if !shelf.manageable {
                Text(Texts.manageFailure(.schedule(.list(have: nil)), code: "denied", text: "")).font(.callout).foregroundStyle(.secondary)
            } else {
                if let why {
                    NoteLine(text: why, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                    Button("重试") { for p in shelf.peers { model.loadSchedule(p) } }.disabled(asking)
                }
                if shelf.loaded {
                    if shelf.tasks.isEmpty { Text(Texts.scheduleEmpty).font(.callout).foregroundStyle(.secondary) }
                    ForEach(shelf.tasks) { TaskRow(peer: $0.peer, task: $0.item, canAdd: shelf.canAdd, now: now) }
                    if shelf.canAdd {
                        Button { model.newScheduleTask(on: shelf.peer) } label: { Label("新建任务…", systemImage: "plus.circle") }
                            .disabled(model.manageBlocked(shelf.peer) != nil)
                            .accessibilityHint("选择做什么、什么时候做")
                    }
                } else if why == nil {
                    HStack { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }.font(.callout)
                }
            }
        } header: {
            HStack(spacing: 8) {
                MachineHeader(peer: shelf.peer).layoutPriority(1)
                Spacer(minLength: 6)
                if model.manageable(shelf.peer) { MachineMenu(peer: shelf.peer) }
            }
            .textCase(nil)
        } footer: {
            if shelf.loaded, shelf.manageable { Text(shelf.canAdd ? Texts.scheduleNote : Texts.scheduleViewOnly) }
        }
    }
}

/// 一个任务（样子像系统的闹钟）：点一下改它，右边开、关；右滑、长按现在就跑，左滑、长按删除
private struct TaskRow: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let task: ScheduleTask
    let canAdd: Bool
    let now: Double
    @State private var removing = false

    var body: some View {
        let t = task, on = model.scheduleOn(t, on: peer), blocked = model.manageBlocked(peer)
        let runs = canAdd && blocked == nil && t.problemText == nil
        RowWithControl {
            Button { model.editScheduleTask(t, on: peer) } label: {
                VStack(alignment: .leading, spacing: 3) {
                    TagLine {
                        Text(t.name).font(.body.weight(.medium)).foregroundStyle(Color.primary).oneLine()
                        if let tool = t.tool.flatMap(Texts.cliProduct) { Tag(text: tool) }
                    }
                    Text(Texts.scheduleWhen(t, now: now)).monospacedDigit()
                    if let d = t.dir { Text(d).oneLine().truncationMode(.middle) }
                    if let p = t.problemText {
                        NoteLine(text: p, systemImage: "exclamationmark.triangle")
                    } else {
                        Text(Texts.scheduleAccount(t))
                        if t.on, let r = t.retry { NoteLine(text: Texts.scheduleRetry(r, now: now), systemImage: "clock.arrow.circlepath") }
                    }
                }
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint(canAdd ? "修改这个任务" : "看这个任务")
        } control: {
            // 打开要那台电脑允许远程启动，关掉不用
            Toggle("打开「\(t.name)」", isOn: Binding(get: { on }, set: { model.schedule(.turn(task: t.id, on: $0), on: peer) }))
                .labelsHidden()
                .disabled(blocked != nil || (!on && !canAdd))
                .accessibilityHint(blocked ?? "")
        }
        .contextMenu {
            if runs { Button { run() } label: { Label("现在运行", systemImage: "play") } }
            Button { model.editScheduleTask(t, on: peer) } label: { Label(canAdd ? "修改…" : "查看…", systemImage: "pencil") }
            if blocked == nil { Button(role: .destructive) { removing = true } label: { Label("删除…", systemImage: "trash") } }
        }
        .swipeActions(edge: .leading, allowsFullSwipe: false) {
            if runs { Button { run() } label: { Label("现在运行", systemImage: "play") }.tint(.blue) }
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            if blocked == nil { Button { removing = true } label: { Label("删除", systemImage: "trash") }.tint(.red) }
        }
        .modifier(RemoveTask(task: t, shown: $removing) { model.schedule(.remove(task: t.id), on: peer) })
    }

    private func run() { model.schedule(.run(task: task.id), on: peer) }
}

/// 删除以前问一句
private struct RemoveTask: ViewModifier {
    let task: ScheduleTask
    @Binding var shown: Bool
    let remove: () -> Void

    func body(content: Content) -> some View {
        content.confirmationDialog("删除定时任务「\(task.name)」？", isPresented: $shown, titleVisibility: .visible) {
            Button("删除", role: .destructive, action: remove)
            Button("取消", role: .cancel) {}
        } message: {
            Text(Texts.scheduleRemoveNote)
        }
    }
}

// MARK: 最近的运行

private struct RunSection: View {
    let shelf: ScheduleShelf
    let named: Bool
    let now: Double
    /// 先列几次
    private static let few = 5
    @State private var open = false

    var body: some View {
        let all = shelf.runs
        Section {
            ForEach(open ? all : Array(all.prefix(Self.few))) { RunRow(peer: $0.peer, run: $0.item, now: now) }
            if all.count > Self.few { ShowAll(all: "全部 \(all.count) 次", open: $open) }
        } header: {
            heading("最近的运行", shelf, named: named)
        } footer: {
            if shelf.more > 0, open || all.count <= Self.few { Text(Texts.scheduleMore(shelf.more)) }
        }
    }
}

/// 一次运行：点一下看详情；会话还开着的右边「接入」
private struct RunRow: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let run: ScheduleRun
    let now: Double

    var body: some View {
        let r = run
        RowWithControl {
            Button { model.openScheduleRun(r, on: peer) } label: {
                VStack(alignment: .leading, spacing: 3) {
                    // 「做完了，改了 3 个文件（还没合并）」这样的长：名字后面放不下时写到下一行（TagLine 平常的字号下不换行）
                    ChipFlow(spacing: 6, lines: 4) {
                        Text(r.name).font(.body.weight(.medium)).foregroundStyle(Color.primary).oneLine()
                        ScheduleRunTag(run: r)
                    }
                    Text(Texts.scheduleRun(r, now: now)).monospacedDigit()
                    if let s = Texts.scheduleSaid(r) { Text(s).twoLines() }
                }
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("看这一次的详情")
        } control: {
            if r.live, r.sid != nil {
                Button("接入") { model.openScheduleSession(r, on: peer) }
                    .buttonStyle(.borderless)
                    .accessibilityHint("打开终端，接着看、接着说")
            } else {
                Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary).cappedSize().accessibilityHidden(true)
            }
        }
    }
}

/// 做得怎么样（cca 说的那几个字）：在等你是橙的，没做成是红的，做完了是绿的，别的不上色
struct ScheduleRunTag: View {
    let run: ScheduleRun

    var body: some View {
        Tag(text: run.result, color: run.state == .ask ? .orange : run.state == .failed ? .red : run.state == .done ? .green : nil)
    }
}

// MARK: 推荐的任务

private struct PresetSection: View {
    @Environment(AppModel.self) private var model
    let shelf: ScheduleShelf
    let named: Bool
    /// 先列几个：几乎每个仓库都用得上的在前面
    private static let few = 4
    @State private var open = false

    var body: some View {
        let all = shelf.presets
        let blocked = model.manageBlocked(shelf.peer)
        Section {
            ForEach(open ? all : Array(all.prefix(Self.few))) { p in
                Button { model.newScheduleTask(p, on: shelf.peer) } label: { row(p) }
                    .buttonStyle(.plain)
                    .disabled(!shelf.canAdd || blocked != nil)
                    .accessibilityHint(blocked ?? (shelf.canAdd ? "照它添加一个任务" : ""))
            }
            if all.count > Self.few { ShowAll(all: "全部 \(all.count) 个", open: $open) }
        } header: {
            heading("推荐的任务", shelf, named: named)
        }
    }

    private func row(_ p: SchedulePreset) -> some View {
        let added = shelf.added(p)
        return HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                TagLine {
                    Text(p.name).font(.body.weight(.medium)).foregroundStyle(Color.primary).oneLine()
                    Tag(text: Texts.scheduleEdits(p.edits))
                    if added > 0 { Tag(text: added == 1 ? "已添加" : "已添加 \(added) 个", systemImage: "checkmark") }
                }
                Text(p.about).font(.subheadline).foregroundStyle(Color.primary)
                Text(Texts.schedulePreset(p))
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.leading)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            if shelf.canAdd { Image(systemName: "plus.circle").font(.title3).foregroundStyle(.tint).cappedSize().accessibilityHidden(true) }
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

// MARK: 加一个、改一个

/// 「新建定时任务」「修改定时任务」：名字、要说的话、照哪个会话模板、在哪个项目里、什么时候、用哪个账号、在不在单独的分支里。模板、授权哪些目录在那台电脑上定，
/// 这里只能选。那台电脑不让这台手机远程启动时只能看（改不了），还能删除
struct ScheduleTaskSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
    @Bindable var draft: ScheduleDraft
    /// 推进去的「选择项目」那一页
    @State private var path: [ChooseProject] = []
    @State private var removing = false

    private var peer: Peer { draft.peer }
    private var launcher: HostLauncher? { model.launcher(peer) }
    /// 能改（加）
    private var writes: Bool { launcher != nil }

    var body: some View {
        NavigationStack(path: $path) {
            List {
                if !writes {
                    Section { Text(Texts.scheduleViewOnly).font(.callout).foregroundStyle(.secondary) }
                } else if let p = draft.preset, draft.original == nil {
                    Section {
                        Text(p.about + "。").font(.callout)
                        if let n = p.needs { NoteLine(text: n, systemImage: "info.circle").font(.callout) }
                    }
                }
                Group {
                    what
                    session
                    if draft.template != nil || draft.original != nil { place }
                    when
                    account
                    Section {
                        Toggle(Texts.scheduleBranch, isOn: $draft.branch).toggleStyle(.roomy)
                    } footer: {
                        Text(Texts.scheduleBranchNote)
                    }
                }
                .disabled(!writes || draft.saving)
                if let t = draft.original { more(t) }
            }
            .listStyle(.insetGrouped)
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { SheetHead(title: title, note: peer.name) }
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: writes ? .cancel : .close) { model.scheduleDraft = nil }
                        .accessibilityLabel(writes ? "取消" : "关闭")
                }
            }
            .safeAreaBar(edge: .bottom) { if writes { bar } }
            .navigationDestination(for: ChooseProject.self) { _ in
                ProjectPage(peer: peer, picked: draft.dir) {
                    draft.dir = $0
                    draft.error = nil
                }
            }
        }
        // 写过字的不让一拉就关掉（「取消」照样关得掉）
        .interactiveDismissDisabled(draft.typed || draft.saving)
        .onChange(of: model.projects[peer.pid]?.dirs, initial: true) { _, all in if let all { draft.settle(all) } }
        .onChange(of: draft.template?.id) { _, _ in
            draft.error = nil
            guard draft.fixedDir == nil, writes else { return }
            if let all = model.projects[peer.pid]?.dirs { draft.settle(all) } else { model.loadProjects(peer) }
        }
    }

    private var title: String { draft.original == nil ? "新建定时任务" : "修改定时任务" }

    // MARK: 名字、要说的话

    @ViewBuilder
    private var what: some View {
        Section("名字") {
            TextField("名字", text: $draft.name, prompt: Text("比如「每天检查一遍」"))
        }
        Section {
            TextField("做什么", text: $draft.prompt, prompt: Text("到点以后交给会话的那句话"), axis: .vertical)
                .lineLimit(3...12)
        } header: {
            Text("做什么")
        } footer: {
            if let n = Texts.schedulePromptNote(draft.prompt, tool: draft.tool) { Text(n) }
        }
    }

    // MARK: 会话模板

    private var session: some View {
        Section("会话模板") {
            // 改的时候原来的那个没有列出来（文件夹没有了、模板删了）：不换就还照它
            if let t = draft.original, draft.template == nil {
                ChoiceRow(title: t.templateName ?? "原来的模板已经没有了", note: t.tool.flatMap(Texts.cliProduct), picked: t.templateName != nil) {}
                    .allowsHitTesting(false)
            }
            if let l = launcher {
                let all = model.scheduleTemplates(draft, l)
                ForEach(all) { t in
                    TemplateRow(template: t, account: nil, withAccount: false, picked: t.id == draft.template?.id) { draft.choose(t) }
                }
                if all.isEmpty {
                    Text(l.info.templates.isEmpty
                         ? "电脑上还没有能用的模板。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中点「新建模板…」（或在终端运行 cca remote template add），模板就会显示在这里。"
                         : "电脑上的模板都做不了这个任务：参数里已经有一句话了，或者它用的工具没有这个命令。")
                        .font(.callout).foregroundStyle(.secondary)
                }
            }
        }
    }

    // MARK: 在哪个项目里

    private var place: some View {
        Section {
            if let d = draft.fixedDir {
                ProjectLabel(dir: d, root: nil)
            } else {
                if model.projects[peer.pid] != nil {
                    NavigationLink(value: ChooseProject()) { project }
                } else {
                    if !draft.dir.isEmpty { project }
                    if model.projectsAsking.contains(peer.pid) {
                        HStack(spacing: 12) {
                            ProgressView()
                            Text("正在读取电脑上的项目…").font(.callout).foregroundStyle(.secondary)
                        }
                    }
                }
                if let why = model.projectsFailure[peer.pid] {
                    NoteLine(text: why, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                    Button("重新读取") { model.loadProjects(peer) }
                }
            }
        } header: {
            Text("在哪个项目里做")
        } footer: {
            if draft.fixedDir != nil { Text("由模板固定") }
        }
    }

    @ViewBuilder
    private var project: some View {
        if draft.dir.isEmpty { Text("选择一个项目") } else { ProjectLabel(dir: draft.dir, root: nil) }
    }

    // MARK: 什么时候

    private var when: some View {
        Section {
            WhenRows(draft: draft)
        } header: {
            Text("什么时候")
        } footer: {
            Text(Texts.scheduleClock)
        }
    }

    // MARK: 哪个账号

    private var account: some View {
        Section("账号") {
            ChoiceRow(title: Texts.scheduleAuto, note: Texts.scheduleAutoNote, picked: draft.account == .auto) { draft.account = .auto }
            if draft.account == .auto, draft.template != nil { picks }
            if draft.account == .unseen || draft.original.map({ $0.fixed && $0.account == nil }) == true {
                ChoiceRow(title: Texts.scheduleUnseenPick, note: Texts.scheduleUnseen, picked: draft.account == .unseen) { draft.account = .unseen }
            }
            if let t = draft.template, let l = launcher {
                let now = Date().timeIntervalSince1970
                ForEach(l.info.accounts(for: t) ?? []) { a in
                    PickRow(account: a, status: model.status(peer)?.accounts.first { $0.id == a.id }, picked: draft.account == .one(a.id), now: now) {
                        draft.account = .one(a.id)
                    }
                }
            } else if case .one = draft.account, let n = draft.original?.accountName {
                ChoiceRow(title: n, note: nil, picked: true) {}.allowsHitTesting(false)
            }
        }
    }

    /// 「看看会用哪个」：现在自动挑的话用哪个，别的为什么不用
    @ViewBuilder
    private var picks: some View {
        if let p = draft.picks {
            let first = p.accounts.first { $0.usable }
            VStack(alignment: .leading, spacing: 4) {
                if let n = p.none { Text(n).foregroundStyle(.orange) }
                ForEach(Array(p.accounts.enumerated()), id: \.offset) { _, c in
                    Text(Texts.scheduleCandidate(c, first: c == first)).foregroundStyle(c == first ? Color.primary : Color.secondary)
                }
            }
            .font(.footnote)
            .fixedSize(horizontal: false, vertical: true)
        } else if draft.picksLoading {
            HStack(spacing: 10) { ProgressView(); Text("正在查看各个账号的额度…").foregroundStyle(.secondary) }.font(.callout)
        } else {
            if let why = draft.picksError { NoteLine(text: why, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange) }
            Button("看看会用哪个") { model.loadSchedulePicks(draft) }
                .disabled(model.manageBlocked(peer) != nil)
        }
    }

    // MARK: 现在运行、删除

    private func more(_ t: ScheduleTask) -> some View {
        let blocked = model.manageBlocked(peer)
        return Section {
            if writes {
                Button("现在运行") {
                    model.scheduleDraft = nil
                    model.schedule(.run(task: t.id), on: peer)
                }
                .disabled(blocked != nil || t.problemText != nil || draft.saving)
            }
            Button("删除任务…", role: .destructive) { removing = true }
                .disabled(blocked != nil || draft.saving)
                .modifier(RemoveTask(task: t, shown: $removing) {
                    model.scheduleDraft = nil
                    model.schedule(.remove(task: t.id), on: peer)
                })
        }
    }

    // MARK: 底下

    /// 没存成的原因、还差什么，下面是「添加」「保存」
    private var bar: some View {
        VStack(spacing: 10) {
            if let e = draft.error {
                NoteLine(text: e, systemImage: "exclamationmark.triangle").foregroundStyle(.orange).font(.footnote)
            } else if let n = draft.lacks {
                Text(n).font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)
            }
            Button { model.saveScheduleTask(draft) } label: {
                HStack(spacing: 8) {
                    if draft.saving { ProgressView() }
                    Text(draft.original == nil ? "添加" : "保存")
                }
                .frame(maxWidth: .infinity)
            }
            .glassButton(prominent: true)
            .controlSize(.large)
            .disabled(draft.lacks != nil || draft.saving)
        }
        .cappedSize()
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
        .pageColumn()
    }
}

/// 弹出的一页的标题，下面小一号是哪台电脑
private struct SheetHead: View {
    let title: String
    let note: String

    var body: some View {
        VStack(spacing: 1) {
            Text(title).font(.headline)
            Text(note).font(.caption).foregroundStyle(.secondary).lineLimit(1)
        }
        .accessibilityElement(children: .combine)
    }
}

/// 一个能选的：名字、下面一句，右边的勾
private struct ChoiceRow: View {
    let title: String
    let note: String?
    let picked: Bool
    let pick: () -> Void

    var body: some View {
        Button(action: pick) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.body.weight(.medium)).foregroundStyle(.primary)
                    if let note { Text(note).font(.caption).foregroundStyle(.secondary) }
                }
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 6)
                PickMark(picked: picked)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }
}

/// 星期几、几周一轮、几点
private struct WhenRows: View {
    @Environment(\.dynamicTypeSize) private var size
    @Bindable var draft: ScheduleDraft

    /// 星期几那一排的几种：每天、工作日、周末，别的是自选
    private enum Kind: Hashable { case every, workdays, weekend, custom }
    private static let sets: [(Kind, String, Set<Int>)] = [(.every, "每天", Set(1...7)), (.workdays, "工作日", Set(1...5)), (.weekend, "周末", [6, 7])]
    /// 点了「自选」：几天正好是上面哪一种时也显示七天给人点
    @State private var picking = false

    var body: some View {
        let kind = picking ? Kind.custom : Self.sets.first { $0.2 == draft.days }?.0 ?? .custom
        Picker("星期几", selection: Binding(get: { kind }, set: choose)) {
            ForEach(Self.sets, id: \.0) { Text($0.1).tag($0.0) }
            Text("自选").tag(Kind.custom)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        if kind == .custom { week }
        Picker("几周一轮", selection: $draft.weeks) {
            ForEach(1...ScheduleWhen.weeksMax, id: \.self) { Text(Texts.scheduleWeeks($0)).tag($0) }
        }
        .pickerStyle(.menu)
        ForEach(draft.times) { t in time(t) }
        if draft.canAddTime {
            Button { draft.addTime() } label: { Label("加一个时间", systemImage: "plus.circle") }
                .accessibilityHint("一天里再加一个时间")
        }
    }

    private func choose(_ k: Kind) {
        picking = k == .custom
        if let s = Self.sets.first(where: { $0.0 == k }) { draft.days = s.2 }
    }

    /// 七天；字大到一行放不下时一行四天
    private var week: some View {
        let all = Array(1...7), rows = size.isAccessibilitySize ? [Array(all.prefix(4)), Array(all.dropFirst(4))] : [all]
        return VStack(spacing: 8) {
            ForEach(rows, id: \.self) { r in
                HStack(spacing: 6) {
                    ForEach(r, id: \.self, content: day)
                    // 第二行和第一行对齐
                    if rows.count > 1, r.count < 4 { Color.clear.frame(maxWidth: .infinity, maxHeight: 1).accessibilityHidden(true) }
                }
            }
        }
    }

    private func day(_ n: Int) -> some View {
        let on = draft.days.contains(n)
        return Button {
            if on { draft.days.remove(n) } else { draft.days.insert(n) }
        } label: {
            Text(Texts.scheduleWeekdays[n - 1]).font(.callout.weight(on ? .semibold : .regular)).foregroundStyle(.primary)
                .frame(maxWidth: .infinity, minHeight: 34)
                .chipBackground(on: on)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("周" + Texts.scheduleWeekdays[n - 1])
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func time(_ t: ScheduleTime) -> some View {
        HStack(spacing: 10) {
            DatePicker("几点", selection: Binding(get: { Self.date(t.minutes) }, set: { v in
                guard let i = draft.times.firstIndex(where: { $0.id == t.id }) else { return }
                draft.times[i].minutes = Self.minutes(v)
            }), displayedComponents: .hourAndMinute)
            if draft.times.count > 1 {
                Button { draft.removeTime(t) } label: { Image(systemName: "minus.circle").foregroundStyle(.secondary).cappedSize() }
                    .buttonStyle(.borderless)
                    .accessibilityLabel("去掉 \(t.text)")
            }
        }
    }

    /// 钟点选择框要的是一个时刻：放在一个没有夏令时变化的日子里（2001-01-01），不然那天有的钟点不存在
    private static func date(_ minutes: Int) -> Date {
        Calendar.current.date(from: DateComponents(year: 2001, month: 1, day: 1, hour: minutes / 60, minute: minutes % 60)) ?? Date(timeIntervalSinceReferenceDate: 0)
    }

    private static func minutes(_ d: Date) -> Int {
        let c = Calendar.current.dateComponents([.hour, .minute], from: d)
        return (c.hour ?? 0) * 60 + (c.minute ?? 0)
    }
}

// MARK: 一次运行的详情

/// 做得怎么样、什么时候、用的哪个账号（为什么）、在哪改的；改动还没定的「合并…」「不要了…」（cca 要先问的在这一页上问），会话还开着的「接入」、结束了的
/// 「续接」；下面是它最后说的话（全文）、这一次交给它的话。开着的时候记录变了跟着换
struct ScheduleRunSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let page: ScheduleRunPage
    @State private var merging = false

    var body: some View {
        let r = page.run, now = Date().timeIntervalSince1970
        NavigationStack {
            List {
                Section {
                    VStack(alignment: .leading, spacing: 6) {
                        ScheduleRunTag(run: r)
                        ForEach(Texts.scheduleFacts(r, now: now), id: \.self) { s in
                            Text(s).font(.subheadline).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        }
                        .textSelection(.enabled)
                        if let t = r.text {
                            NoteLine(text: t, systemImage: r.state == .failed ? "exclamationmark.circle" : "info.circle", tint: r.state == .failed ? .red : .orange)
                                .font(.callout)
                        }
                    }
                }
                if let e = page.error {
                    Section {
                        NoteLine(text: e, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                        Button("重试") { model.loadScheduleRun(page) }.disabled(page.loading)
                    }
                }
                if r.decide { decide(r) }
                session(r)
                if !r.said.isEmpty {
                    Section("它说的") {
                        Text(r.said).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                        if r.more, page.loading { reading }
                    }
                }
                if let p = Texts.nonEmpty(r.prompt ?? "") {
                    Section("交给它的话") {
                        Text(p).font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .refreshable { await model.fetchScheduleRun(page) }
            .navigationTitle(r.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { SheetHead(title: r.name, note: page.peer.name) }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .close) { dismiss() }.accessibilityLabel("关闭")
                }
            }
        }
        .toastOverlay(sheet: true)
        .confirmationDialog(Texts.scheduleMergeTitle(r), isPresented: $merging, titleVisibility: .visible) {
            Button("合并") { model.schedule(.merge(run: r.id), on: page.peer, page: page) }
            Button("取消", role: .cancel) {}
        } message: {
            Text(Texts.scheduleDecide(r))
        }
        // 电脑上的 cca 要先问的（不要这些改动了）：问在这一页上（底下那一层的弹不到它上面来）
        .alert(page.ask?.title ?? "", isPresented: Binding(get: { page.ask != nil }, set: { if !$0 { page.ask = nil } }), presenting: page.ask) { _ in
            Button("不要了", role: .destructive) { model.answerScheduleDrop(page, yes: true) }
            Button("取消", role: .cancel) { model.answerScheduleDrop(page, yes: false) }
        } message: { ask in
            Text([ask.question, ask.detail].filter { !$0.isEmpty }.joined(separator: "\n"))
        }
    }

    private var reading: some View {
        HStack(spacing: 10) { ProgressView(); Text("正在读取全文…").foregroundStyle(.secondary) }.font(.callout)
    }

    /// 改动还没定：合并、不要了
    private func decide(_ r: ScheduleRun) -> some View {
        let blocked = model.manageBlocked(page.peer)
        return Section {
            Button { merging = true } label: { doing(.merge(run: r.id), "合并…", "正在合并…") }
            Button(role: .destructive) { model.schedule(.drop(run: r.id, granted: false), on: page.peer, page: page) } label: {
                doing(nil, "不要了…", "正在处理…")
            }
        } footer: {
            Text(Texts.scheduleDecide(r))
        }
        .disabled(blocked != nil)
    }

    /// 正在请电脑做的那一样写着「正在…」。ask 是 nil：不要了（先问一次、同意了再请一次，两次都算）
    private func doing(_ ask: ScheduleAsk?, _ title: String, _ busy: String) -> some View {
        let now = model.scheduleAsked(page.peer)
        var mine = false
        if let now { if let ask { mine = now == ask } else if case .drop = now { mine = true } }
        return HStack(spacing: 10) {
            if mine { ProgressView() }
            Text(mine ? busy : title)
        }
    }

    /// 还开着的接进去，结束了的续接
    @ViewBuilder
    private func session(_ r: ScheduleRun) -> some View {
        if r.live, r.sid != nil {
            Section {
                Button { model.openScheduleSession(r, on: page.peer) } label: { Label("接入", systemImage: "terminal") }
            } footer: {
                Text("打开它的终端，接着看、接着说")
            }
        } else if let past = model.scheduleSession(r, on: page.peer) {
            Section { SessionResumeRow(past: past) }
        }
    }
}
