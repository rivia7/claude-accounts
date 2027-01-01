import SwiftUI

// 「远程会话」页的「定时任务」（PROTOCOL 9.8，要 `hello.schedule`）：任务（开关、下一次、现在会用哪个账号）、最近的运行（做得怎么样）、推荐的任务，和两个弹层：
// 加一个、改一个（ScheduleTaskSheet），一次运行的详情（ScheduleRunSheet：说了什么、改动合不合并）。什么时候跑、用哪个账号、做得怎么样都是 cca 说的，这里不重算。

/// 「远程会话」页的页头：「会话」「定时任务」的切换（cca 有定时任务时才有），右边是现在这一样的操作
struct RemotePageHeader<Controls: View>: View {
    @Environment(AppModel.self) private var model
    let note: String
    let controls: Controls

    init(note: String, @ViewBuilder controls: () -> Controls) {
        self.note = note
        self.controls = controls()
    }

    var body: some View {
        SwitchedPageHeader("远程会话", note: note, busy: model.remoteBusy,
                           views: model.scheduleAvailable ? [(RemoteView.sessions, "会话"), (.schedule, Texts.scheduleTitle)] : [],
                           selection: Binding(get: { model.remoteViewShown }, set: { model.remoteView = $0 })) { controls }
    }
}

struct ScheduleList: View {
    @Environment(AppModel.self) private var model
    /// 要删掉的那个任务（等确认）
    private let deleting = State<ScheduleTask?>(initialValue: nil)
    /// 「最近的运行」「推荐的任务」展开了没有
    private let allRuns = State(initialValue: false)
    private let allPresets = State(initialValue: false)

    private static let runsShown = 8
    private static let presetsShown = 6

    var body: some View {
        let snap = model.schedule
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                RemotePageHeader(note: Texts.scheduleAbout) {
                    SectionAction(model.scheduleLoading ? "刷新中…" : "刷新", systemImage: "arrow.clockwise") { model.refreshSchedule() }
                        .disabled(model.scheduleLoading)
                }
                if let e = snap.error {
                    Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: "无法获取定时任务", message: e) {
                        Button("重试") { model.refreshSchedule() }
                            .buttonStyle(.borderedProminent).disabled(model.scheduleLoading)
                    }
                }
                if snap.doc?.running == false {
                    Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: Texts.scheduleStoppedTitle, message: Texts.scheduleStopped)
                }
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    let now = context.date.timeIntervalSince1970
                    VStack(alignment: .leading, spacing: 22) {
                        tasks(snap.doc, now: now)
                        if let runs = snap.doc?.runs, !runs.isEmpty { recent(runs, now: now) }
                    }
                }
                if let doc = snap.doc, !doc.presets.isEmpty { presets(doc) }
            }
            .padding(.top, 24).padding(.bottom, 36).pageColumn()
        }
        .confirmationDialog(deleting.wrappedValue.map { "删除定时任务「\($0.name)」？" } ?? "",
                            isPresented: Binding(get: { deleting.wrappedValue != nil }, set: { if !$0 { deleting.wrappedValue = nil } }),
                            titleVisibility: .visible) {
            Button("删除", role: .destructive) {
                if let t = deleting.wrappedValue { model.removeScheduleTask(t) }
                deleting.wrappedValue = nil
            }
            Button("取消", role: .cancel) { deleting.wrappedValue = nil }
        } message: {
            Text(Texts.scheduleRemoveNote)
        }
    }

    // MARK: 任务

    @ViewBuilder
    private func tasks(_ doc: ScheduleDoc?, now: Double) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("任务") {
                SectionAction("新建任务…", systemImage: "plus") { model.newScheduleTask() }
                    .disabled(doc == nil || model.remoteBusy)
                    .help("自己写一句话，选好会话模板、文件夹和时间")
            }
            VStack(alignment: .leading, spacing: 14) {
                if let doc {
                    if doc.tasks.isEmpty {
                        Text(Texts.scheduleEmpty).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    } else {
                        ForEach(doc.tasks) { t in ScheduleTaskLine(task: t, now: now) { deleting.wrappedValue = t } }
                        Text(Texts.scheduleNote).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                } else if model.scheduleLoading {
                    ProgressView().controlSize(.small)
                }
            }
            .padding(.horizontal, 4)
        }
    }

    // MARK: 最近的运行

    private func recent(_ runs: [ScheduleRun], now: Double) -> some View {
        let open = allRuns.wrappedValue
        return VStack(alignment: .leading, spacing: 12) {
            SectionHeader("最近的运行") {
                if runs.count > Self.runsShown {
                    SectionAction(open ? "收起" : "全部 \(runs.count) 次", systemImage: open ? "chevron.up" : "chevron.down") { allRuns.wrappedValue.toggle() }
                }
            }
            VStack(alignment: .leading, spacing: 12) {
                ForEach(open ? runs : Array(runs.prefix(Self.runsShown))) { r in ScheduleRunLine(run: r, now: now) }
            }
            .padding(.horizontal, 4)
        }
    }

    // MARK: 推荐的任务

    private func presets(_ doc: ScheduleDoc) -> some View {
        let open = allPresets.wrappedValue
        return VStack(alignment: .leading, spacing: 12) {
            SectionHeader("推荐的任务") {
                if doc.presets.count > Self.presetsShown {
                    SectionAction(open ? "收起" : "全部 \(doc.presets.count) 个", systemImage: open ? "chevron.up" : "chevron.down") { allPresets.wrappedValue.toggle() }
                }
            }
            VStack(alignment: .leading, spacing: 12) {
                ForEach(open ? doc.presets : Array(doc.presets.prefix(Self.presetsShown))) { p in
                    SchedulePresetLine(preset: p, added: doc.tasks.filter { $0.preset == p.id }.count)
                }
            }
            .padding(.horizontal, 4)
        }
    }
}

/// 一个任务：开关，名字和工具，什么时候、下一次、哪个文件夹，用哪个账号；跑不了、等着再试时说原因。右边「现在运行」和「更多」（修改、删除）
private struct ScheduleTaskLine: View {
    @Environment(AppModel.self) private var model
    let task: ScheduleTask
    let now: Double
    let remove: () -> Void

    var body: some View {
        let t = task
        HStack(alignment: .top, spacing: 12) {
            toggle
            text(t)
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                RowAction("现在运行", systemImage: "play") { model.runScheduleTask(t) }
                    .disabled(t.problem != nil)
                    .help(t.problemText ?? "不等到点，现在就运行一次")
                Menu {
                    Button("修改…", systemImage: "pencil") { model.editScheduleTask(t) }
                    Divider()
                    Button("删除…", systemImage: "trash", role: .destructive) { remove() }
                } label: {
                    Text("更多")
                }
                .glassMenu()
            }
            .disabled(model.remoteBusy)
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
    }

    private var toggle: some View {
        Toggle("打开「\(task.name)」", isOn: Binding(get: { task.on }, set: { model.setScheduleTask(task, on: $0) }))
            .labelsHidden().neutralSwitch().controlSize(.small)
            .disabled(model.remoteBusy)
            .help(task.on ? "关闭后不再到点运行，可以随时再打开" : "打开后到点自动运行")
    }

    private func text(_ t: ScheduleTask) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                Text(t.name).fontWeight(.medium).lineLimit(1)
                if let tool = t.tool { Tag(text: Texts.cliProduct(tool)).fixedSize() }
            }
            Text([Texts.scheduleWhen(t, now: now), t.dir.map(model.displayPath)].compactMap { $0 }.joined(separator: " · "))
                .font(.caption).foregroundStyle(.secondary).monospacedDigit()
            if let p = t.problemText {
                why(p, "exclamationmark.triangle")
            } else {
                Text(Texts.scheduleAccount(t)).font(.caption).foregroundStyle(.secondary)
                if let r = t.retry { why(Texts.scheduleRetry(r, now: now), "clock.arrow.circlepath") }
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .help(Texts.scheduleTaskHelp(t))
    }

    private func why(_ s: String, _ icon: String) -> some View {
        Label { Text(s).fixedSize(horizontal: false, vertical: true) } icon: { Image(systemName: icon).foregroundStyle(.orange) }
            .font(.caption)
    }

}

/// 一次运行：哪个任务、做得怎么样，什么时候、用的哪个账号，它说的头一句。右边「接入」（会话还开着）、「详情」
private struct ScheduleRunLine: View {
    @Environment(AppModel.self) private var model
    let run: ScheduleRun
    let now: Double

    var body: some View {
        let r = run
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(r.name).fontWeight(.medium).lineLimit(1)
                    ScheduleRunTag(run: r)
                }
                Text(Texts.scheduleRun(r, now: now)).font(.caption).foregroundStyle(.secondary).monospacedDigit().lineLimit(1)
                if let s = Texts.scheduleSaid(r) {
                    Text(s).font(.caption).foregroundStyle(.secondary).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                if r.open == .attach {
                    RowAction("接入", systemImage: "terminal") { model.openScheduleSession(r) }
                        .help("在这里接入这个会话，接着看、接着说")
                }
                RowAction("详情", systemImage: "doc.text") { model.openScheduleRun(r) }
                    .help(r.decide ? "看它说了什么、改了什么，决定改动要不要合并" : "看它说了什么，或者续接它的会话")
            }
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
    }
}

/// 一次运行做得怎么样（做完了绿、在等你橙、没做成红，别的不上色：颜色只表达状态）
private struct ScheduleRunTag: View {
    let run: ScheduleRun

    var body: some View {
        Tag(text: nonEmpty(run.result) ?? run.state.rawValue, color: color).fixedSize()
    }

    private var color: Color? {
        switch run.state.shown {
        case .done: return .green
        case .ask: return .orange
        case .failed: return .red
        default: return nil
        }
    }
}

/// 一个现成的任务：名字、会不会改文件、做什么、建议什么时候跑。右边「添加…」
private struct SchedulePresetLine: View {
    @Environment(AppModel.self) private var model
    let preset: SchedulePreset
    let added: Int

    var body: some View {
        let p = preset
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(p.name).fontWeight(.medium).lineLimit(1)
                    Tag(text: Texts.scheduleEdits(p.edits)).fixedSize()
                    if added > 0 { Tag(text: added > 1 ? "已添加 \(added) 个" : "已添加", systemImage: "checkmark").fixedSize() }
                }
                Text(p.about).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Text(Texts.schedulePreset(p)).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 8)
            RowAction("添加…", systemImage: "plus") { model.newScheduleTask(p) }
                .disabled(model.remoteBusy || model.scheduleTools(p).isEmpty)
                .help("选好文件夹和时间就能用，每一项都能改")
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
    }
}

// MARK: 加一个、改一个

/// 名字、做什么、会话怎么起、文件夹、什么时候、用哪个账号、在不在单独的分支里做。存的时候 cca 校验，不行的原因写在下面，接着改
struct ScheduleTaskSheet: View {
    @Environment(AppModel.self) private var model
    let draft: ScheduleDraft

    var body: some View {
        let d = draft
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text(d.original == nil ? "新建定时任务" : "修改定时任务").font(.title3.weight(.semibold))
                if d.original == nil, let p = d.preset {
                    Text(p.about + (p.needs.map { "。" + $0 } ?? "")).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            field("名字") {
                TextField("", text: Binding(get: { d.name }, set: { d.name = $0 }), prompt: Text("比如「每天检查一遍」"))
                    .textFieldStyle(.roundedBorder)
            }
            field("做什么", note: Texts.schedulePromptNote(d.prompt, tool: d.tool)) {
                TextField("", text: Binding(get: { d.prompt }, set: { d.prompt = $0 }), prompt: Text("到点以后交给会话的那句话"), axis: .vertical)
                    .textFieldStyle(.roundedBorder)
                    .lineLimit(3...7)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(alignment: .top, spacing: 16) {
                field("会话") { session(d) }
                field("文件夹") { folder(d) }
            }
            field("什么时候") { ScheduleWhenEditor(draft: d) }
            field("账号", note: d.account == nil ? Texts.scheduleAutoNote : nil) { account(d) }
            VStack(alignment: .leading, spacing: 5) {
                Toggle(Texts.scheduleBranch, isOn: Binding(get: { d.branch }, set: { d.branch = $0 })).toggleStyle(.checkbox)
                Text(Texts.scheduleBranchNote).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if let e = d.error {
                Label(e, systemImage: "exclamationmark.circle.fill")
                    .font(.callout)
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            HStack {
                if d.saving { ProgressView().controlSize(.small) }
                Spacer()
                Button("取消") { model.dismissSheet() }
                    .keyboardShortcut(.cancelAction)
                Button(d.original == nil ? "添加" : "保存") { model.saveScheduleTask(d) }
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
                    .disabled(!d.canSave)
            }
        }
        .padding(22)
        .frame(width: 600)
    }

    /// 会话怎么起：照一个模板；还没有合适的（加的时候）照一种工具自己的设置
    private func session(_ d: ScheduleDraft) -> some View {
        let templates = model.scheduleTemplates(d.original == nil ? d.preset : nil, keep: d.original?.template)
        return Picker("会话", selection: Binding(get: { d.session }, set: { if let s = $0 { model.chooseScheduleSession(d, s) } })) {
            if d.session == nil { Text("选择会话模板").tag(ScheduleSession?.none) }
            ForEach(templates) { t in
                Text("模板「\(nonEmpty(t.name) ?? t.id)」" + (t.tool.map { " · " + Texts.cliProduct($0) } ?? "")).tag(Optional(ScheduleSession.template(t.id)))
            }
            if d.original == nil {
                if !templates.isEmpty { Divider() }
                ForEach(model.scheduleTools(d.preset), id: \.self) { t in
                    Text(Texts.scheduleOwnSettings(t)).tag(Optional(ScheduleSession.tool(t)))
                }
            }
        }
        .labelsHidden()
    }

    @ViewBuilder
    private func folder(_ d: ScheduleDraft) -> some View {
        HStack(spacing: 10) {
            Text(d.place.map(model.displayPath) ?? "未选择")
                .foregroundStyle(d.place == nil ? Color.secondary : Color.primary)
                .lineLimit(1).truncationMode(.middle)
                .help(d.place ?? "")
            Spacer(minLength: 8)
            if d.fixedDir == nil {
                Button("选择…") { model.chooseScheduleDirectory(d) }
            } else {
                Text("由模板固定").font(.caption).foregroundStyle(.secondary).fixedSize()
            }
        }
        .frame(minHeight: 22)
    }

    /// 自动挑，或者指定一个；「看看会用哪个」照现在的额度排一遍
    private func account(_ d: ScheduleDraft) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Picker("账号", selection: Binding(get: { d.account }, set: { d.account = $0 })) {
                    Text(Texts.scheduleAuto).tag(String?.none)
                    if let t = d.tool {
                        Divider()
                        ForEach(model.accounts(t).filter { $0.accountID != nil }) { a in
                            Text(Texts.scheduleWho(a.displayName, plan: nonEmpty(a.plan))).tag(a.accountID)
                        }
                    }
                    // 指定的账号已经不在了：照样列着，不然选择框是空的
                    if let id = d.account, model.accounts(d.tool ?? .claude).allSatisfy({ $0.accountID != id }) {
                        Text(d.original?.accountName ?? "已经不在账号表里").tag(Optional(id))
                    }
                }
                .labelsHidden()
                .fixedSize()
                Spacer(minLength: 8)
                if d.picksLoading { ProgressView().controlSize(.small) }
                Button("看看会用哪个") { model.loadSchedulePicks(d) }
                    .disabled(d.session == nil || d.picksLoading)
                    .help("照现在的额度挑一遍，太旧的先重新查询")
            }
            if let p = d.picks { ScheduleCandidates(doc: p) }
            if let e = d.picksError {
                Label(e, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func field<Content: View>(_ label: String, note: String? = nil, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(label).font(.callout.weight(.medium))
            content()
            if let note {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 「看看会用哪个」：一行一个，能用的在前面；没有能用的先说为什么
private struct ScheduleCandidates: View {
    let doc: SchedulePickDoc

    var body: some View {
        let first = doc.accounts.first { $0.usable }?.key
        ScrollView {
            VStack(alignment: .leading, spacing: 4) {
                if let n = doc.none { Text(n) }
                ForEach(doc.accounts, id: \.key) { c in
                    Text(Texts.scheduleCandidate(c, first: c.key == first)).foregroundStyle(c.key == first ? Color.primary : Color.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .font(.caption)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(height: min(CGFloat(doc.accounts.count + (doc.none == nil ? 0 : 1)) * 19, 96))
    }
}

/// 星期几、几周一轮、几点
private struct ScheduleWhenEditor: View {
    let draft: ScheduleDraft

    /// 星期几那一排的几种：每天、工作日、周末，别的是自选
    private enum Kind: Hashable { case every, workdays, weekend, custom }
    private static let sets: [(Kind, String, Set<Int>)] = [(.every, "每天", Set(1...7)), (.workdays, "工作日", Set(1...5)), (.weekend, "周末", [6, 7])]
    /// 点了「自选」：几天正好是上面哪一种时也显示七天给人点
    private let picking = State(initialValue: false)

    var body: some View {
        let d = draft
        let kind = picking.wrappedValue ? Kind.custom : Self.sets.first { $0.2 == d.days }?.0 ?? .custom
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Picker("星期几", selection: Binding(get: { kind }, set: { choose($0) })) {
                    ForEach(Self.sets, id: \.0) { Text($0.1).tag($0.0) }
                    Text("自选").tag(Kind.custom)
                }
                .labelsHidden().pickerStyle(.segmented).fixedSize()
                if kind == .custom {
                    HStack(spacing: 3) {
                        ForEach(1...7, id: \.self) { n in
                            Toggle(Texts.scheduleWeekdays[n - 1], isOn: Binding(get: { d.days.contains(n) }, set: { on in
                                if on { d.days.insert(n) } else { d.days.remove(n) }
                            }))
                            .toggleStyle(.button)
                            .accessibilityLabel("周\(Texts.scheduleWeekdays[n - 1])")
                        }
                    }
                }
            }
            HStack(spacing: 10) {
                Picker("几周一轮", selection: Binding(get: { d.weeks }, set: { d.weeks = $0 })) {
                    ForEach(1...ScheduleWhen.weeksMax, id: \.self) { n in Text(Texts.scheduleWeeks(n)).tag(n) }
                }
                .labelsHidden().fixedSize()
                ForEach(d.times) { t in time(d, t) }
                if d.canAddTime {
                    Button("加一个时间", systemImage: "plus") { d.addTime() }.labelStyle(.iconOnly)
                        .help("一天里再加一个时间")
                }
            }
        }
    }

    private func choose(_ k: Kind) {
        picking.wrappedValue = k == .custom
        if let s = Self.sets.first(where: { $0.0 == k }) { draft.days = s.2 }
    }

    private func time(_ d: ScheduleDraft, _ t: ScheduleTime) -> some View {
        HStack(spacing: 2) {
            DatePicker("几点", selection: Binding(get: { Self.date(t.minutes) }, set: { v in
                guard let i = d.times.firstIndex(where: { $0.id == t.id }) else { return }
                d.times[i].minutes = Self.minutes(v)
            }), displayedComponents: .hourAndMinute)
            .labelsHidden()
            if d.times.count > 1 {
                Button("去掉 \(t.text)", systemImage: "minus.circle") { d.removeTime(t) }
                    .labelStyle(.iconOnly).buttonStyle(.plain).foregroundStyle(.secondary)
                    .help("去掉这个时间")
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

/// 做得怎么样、什么时候、用的哪个账号（为什么）、在哪改的，它最后说的话（全文）、这一次交给它的话。改动还没定的：「合并」「不要了…」（cca 再确认一次）；
/// 会话还开着的「接入」，结束了的「续接」
struct ScheduleRunSheet: View {
    @Environment(AppModel.self) private var model
    let shown: ScheduleRunModel

    var body: some View {
        let r = shown.run
        let now = Date().timeIntervalSince1970
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 8) {
                Text(r.name).font(.title3.weight(.semibold)).lineLimit(1)
                ScheduleRunTag(run: r)
                if shown.loading { ProgressView().controlSize(.small) }
            }
            VStack(alignment: .leading, spacing: 3) {
                ForEach(Texts.scheduleFacts(r, now: now, path: model.displayPath), id: \.self) { s in
                    Text(s).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                }
            }
            if let t = r.text {
                Label { Text(t).fixedSize(horizontal: false, vertical: true).textSelection(.enabled) } icon: {
                    Image(systemName: r.state == .failed ? "exclamationmark.circle" : "info.circle").foregroundStyle(r.state == .failed ? Color.red : Color.orange)
                }
                .font(.callout)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if !r.said.isEmpty { part("它说的", r.said) }
                    if !r.prompt.isEmpty { part("交给它的话", r.prompt) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.trailing, 8)
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(minHeight: 120, maxHeight: 420)
            if r.decide {
                Text(Texts.scheduleDecide(r)).font(.callout).fixedSize(horizontal: false, vertical: true)
            }
            if let e = shown.error {
                Label(e, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                if let how = r.open {
                    Button(how == .attach ? "接入" : "续接") { model.openScheduleSession(r) }
                        .help(how == .attach ? "接入这个会话，接着看、接着说" : "在终端里续接这个会话，接着问它、让它改")
                }
                Spacer()
                SheetButtons {
                    if r.decide {
                        Button("不要了…") { model.dropSchedule(r) }.disabled(model.remoteBusy)
                            .help("删除这次的分支和里面的改动（会先确认）")
                    }
                    Button("关闭") { model.dismissSheet() }.keyboardShortcut(.cancelAction)
                    if r.decide {
                        Button("合并") { model.mergeSchedule(r) }.disabled(model.remoteBusy)
                            .buttonStyle(.glassProminent)
                            .help("把改动合并到仓库现在的分支，不推送")
                    }
                }
            }
        }
        .padding(22)
        .frame(width: 640)
    }

    private func part(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(.callout.weight(.medium))
            Text(text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        }
    }
}
