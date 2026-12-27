import SwiftUI

// 多账号协作在「远程会话」页（PROTOCOL 9.1、9.6）：会话那一行的协作标签、「协作」一节、「开协作…」「看板」「判别器…」的弹层。可以接入的会话里
// 按协作分在一起的那一块（SwarmBlock）在 RemoteSessionsPage.swift：它用那里的会话行。

/// 会话那一行里协作的标签：领队的是「领队」；队员的是它的名字和这一轮怎么样了（做完了绿、在等你橙、额度用完和出错了红，别的不上色：
/// 颜色只表达状态）。
struct SwarmTags: View {
    let tag: RemoteSwarmTag
    let turn: RemoteTurn?

    var body: some View {
        if tag.isLead {
            Tag(text: "领队", systemImage: "person.3")
                .help("多账号协作的领队：它用开协作时圈定的账号开队员、派活、合并改动")
        } else {
            if let name = tag.name { Tag(text: "队员 \(name)") }
            let state = turn?.state ?? .working
            let limit = turn?.limit == true
            Tag(text: Texts.swarmTurn(state, limit: limit, code: turn?.code), color: SwarmTags.color(state))
                .help(Texts.swarmTurnHelp(state, limit: limit))
        }
    }

    static func color(_ state: SwarmTurnState) -> Color? {
        switch state.shown {
        case .done: return .green
        case .ask: return .orange
        case .failed: return .red
        default: return nil
        }
    }
}

/// 「协作」一节（PROTOCOL 9.6）：这台 Mac 上的多账号协作，新开的在前（进行中的、结束了还没清的），标题旁边是「开协作…」「判别器…」。每一次都给
/// 「看板」；进行中的给「结束…」（领队和全部队员），结束了的给「清理…」（删掉没有改动的 worktree、没有新提交的分支；cca 都先问一句）。
struct SwarmSection: View {
    @Environment(AppModel.self) private var model
    let now: Double

    var body: some View {
        let snap = model.swarms
        let leads = model.swarmLeadTools
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("协作") {
                SectionAction("判别器…", systemImage: "arrow.triangle.branch") { model.openSwarmRoute() }
                    .help("派活时 cca 说一件活交给哪个工具、哪个模型合适（只是建议）：看、改每一类活的偏好表")
                SectionAction("开协作…", systemImage: "person.3") { model.newSwarm() }
                    .disabled(leads.isEmpty)
                    .help(leads.isEmpty ? "先添加一个 Claude 或 ChatGPT 账号：领队用 Claude Code 或 Codex"
                          : "几个账号一起做一件事：一个会话当领队，用你圈定的账号开队员，各用各的登录、出口和额度")
            }
            VStack(alignment: .leading, spacing: 9) {
                if let doc = snap.doc, !doc.swarms.isEmpty {
                    ForEach(doc.swarms.reversed()) { s in SwarmLine(swarm: s, now: now) }
                } else if snap.doc != nil {
                    Text("还没有协作。「开协作…」选一个账号当领队、圈几个账号给它开队员：领队拆任务、派活，队员各在自己的 git worktree 里改，跑命令等你确认。")
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                if let e = snap.error {
                    Label(e, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.horizontal, 4)
        }
    }
}

/// 「协作」一节里的一次协作：在哪个文件夹（仓库）、进行中还是已结束、领队、队员和它们现在怎么样；右边是「结束…」或「清理…」。
private struct SwarmLine: View {
    @Environment(AppModel.self) private var model
    let swarm: SwarmEntry
    let now: Double

    var body: some View {
        let s = swarm
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(model.displayPath(s.dir)).fontWeight(.medium).lineLimit(1).truncationMode(.middle)
                    Tag(text: s.active ? "进行中" : "已结束", color: s.active ? .green : nil)
                    if s.repo == nil { Tag(text: "不在 git 仓库里", systemImage: "exclamationmark.triangle") }
                }
                Text(Texts.swarmLine(s, now: now)).font(.caption).foregroundStyle(.secondary).lineLimit(1).monospacedDigit()
                Text(Texts.swarmWorkers(s)).font(.caption).foregroundStyle(.secondary).lineLimit(2).fixedSize(horizontal: false, vertical: true)
            }
            .help("协作 \(s.short)：\(s.dir)")
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                RowAction("看板", systemImage: "list.bullet.rectangle") { model.openSwarmBoard(s.id) }
                    .help(s.board > 0 ? "看这次协作的看板（\(s.board) 条）：派的活、每一轮的结果、判别器的建议和成员之间说的话"
                          : "看这次协作的看板：派的活、每一轮的结果、判别器的建议和成员之间说的话")
                if s.active {
                    RowAction("结束…", systemImage: "stop.circle") { model.stopSwarm(s.id) }
                        .help("结束领队和全部队员：相当于关闭它们的终端（会先确认）；队员的 worktree、分支和对话都留着")
                } else {
                    RowAction("清理…", systemImage: "trash") { model.cleanSwarm(s.id) }
                        .help("删掉没有改动的 worktree 和没有新提交的分支（会先确认）；有没提交的改动、有新提交的留着")
                }
            }
            .disabled(model.remoteBusy)
        }
        .font(.callout)
        .frame(minHeight: 34)
        .accessibilityElement(children: .contain)
    }
}

/// 「开协作…」（PROTOCOL 9.6）：领队用哪个账号（Claude Code、Codex 的）、在哪个文件夹里开、圈哪些账号给队员用（三种工具的，后面写着现在怎么样）、
/// 同时最多几个队员。填好了交给终端：cca 在那里说明这次协作、问同意，同意了领队在那个终端里开始。
struct SwarmSheet: View {
    @Environment(AppModel.self) private var model
    let draft: SwarmDraft

    var body: some View {
        let d = draft
        let now = Date().timeIntervalSince1970
        let tools = model.swarmLeadTools
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text("开协作").font(.title3.weight(.semibold))
                Text("几个账号一起做一件事：领队是一个交互会话，它把任务拆开，用你圈定的账号开队员。每个队员是那个账号自己的会话（自己的登录、出口和额度），在仓库里各自的 git worktree 和分支里改文件，跑命令要等你接入它的会话确认。领队退出时队员一起结束，改动都留着。")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            field("领队") {
                HStack(spacing: 10) {
                    if tools.count > 1 {
                        Picker("工具", selection: Binding(get: { d.leadTool }, set: { t in d.pickLead(model.accounts(t).first) })) {
                            ForEach(tools, id: \.self) { t in Text(Texts.cliProduct(t)).tag(t) }
                        }
                        .labelsHidden().pickerStyle(.segmented).fixedSize()
                    }
                    Picker("账号", selection: Binding(get: { d.leadKey }, set: { k in d.pickLead(model.accounts(d.leadTool).first { $0.key == k }) })) {
                        ForEach(model.accounts(d.leadTool)) { a in Text(a.displayName).tag(Optional(a.key)) }
                    }
                    .labelsHidden()
                }
            }
            field("文件夹", note: "在 git 仓库里开：队员各在仓库的 .cca-swarm/ 下自己的 worktree 和分支里改，不碰你的工作区；不在仓库里时队员和领队在同一个文件夹里改") {
                HStack(spacing: 10) {
                    Text(d.dir.isEmpty ? "未选择" : model.displayPath(d.dir))
                        .foregroundStyle(d.dir.isEmpty ? Color.secondary : Color.primary)
                        .lineLimit(1).truncationMode(.middle)
                        .help(d.dir)
                    Spacer(minLength: 8)
                    Button("选择…") { model.chooseSwarmDirectory(d) }
                }
            }
            field("队员能用的账号", note: "领队开队员时只能从这里面点名；一个账号同时只开一个队员，领队自己的账号不当队员") {
                ScrollView {
                    VStack(alignment: .leading, spacing: 5) {
                        ForEach(model.swarmAccounts) { a in
                            Toggle(isOn: Binding(get: { d.isAllowed(a) && !d.isLead(a) }, set: { d.setAllowed(a, $0) })) {
                                HStack(spacing: 8) {
                                    Text("\(Texts.product(a.tool))：\(a.displayName)").lineLimit(1)
                                    Text(d.isLead(a) ? "领队" : model.swarmAccountNote(a, now: now)).foregroundStyle(.secondary).lineLimit(1)
                                }
                            }
                            .toggleStyle(.checkbox)
                            .disabled(d.isLead(a) || SwarmDraft.spec(a) == nil)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 220)
            }
            field("同时最多几个队员") {
                Stepper(value: Binding(get: { d.max }, set: { d.max = $0 }), in: 1...SwarmDraft.maxLimit) {
                    Text("\(d.max) 个").monospacedDigit()
                }
                .fixedSize()
            }
            if let by = model.sessionReviewer(d.leadTool) {
                ReviewToggle(on: Binding(get: { d.review }, set: { d.review = $0 }), note: Texts.reviewLaunchNote(by, lead: true))
            }
            HStack {
                Spacer()
                Button("取消") { model.dismissSheet() }
                    .keyboardShortcut(.cancelAction)
                Button("在终端里开始") { model.startSwarm(d) }
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
                    .disabled(!d.canStart)
                    .help(d.canStart ? "在终端里运行 cca swarm：先确认队员能用的账号，同意后领队在那个终端里开始" : "选好领队、文件夹，至少圈一个账号")
            }
        }
        .padding(22)
        .frame(width: 560)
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

/// 「看板」（PROTOCOL 9.6 的 `swarm board`）：一次协作里所有会话共用的记录，照先后、最新的在下面，看板变了自己刷新。另存了全文的（长的、
/// 队员的回复）点「全文」展开。只能看：人在这里不贴，要说的跟领队说。
struct SwarmBoardSheet: View {
    @Environment(AppModel.self) private var model
    let board: SwarmBoardModel

    var body: some View {
        let b = board
        let entries = b.doc?.entries ?? []
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Text("看板").font(.title3.weight(.semibold))
                    Text(b.dir.map(model.displayPath) ?? "协作 \(b.short)")
                        .foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                        .help(b.dir ?? b.swarm)
                    if b.loading { ProgressView().controlSize(.small) }
                }
                Text(Texts.swarmBoardAbout).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    if let more = b.doc?.more, more > 0 {
                        Text(Texts.swarmBoardMore(more) + "：终端里 cca swarm board \(b.short) 看全部")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    ForEach(entries) { e in SwarmBoardLine(board: b, entry: e) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 4)
                .padding(.trailing, 8)
            }
            .defaultScrollAnchor(.bottom)
            .defaultScrollAnchor(.bottom, for: .sizeChanges)
            .frame(minHeight: 260, maxHeight: 460)
            .overlay {
                if b.doc != nil, entries.isEmpty {
                    Text(Texts.swarmBoardEmpty).foregroundStyle(.secondary).multilineTextAlignment(.center).padding()
                } else if b.doc == nil, b.error == nil {
                    ProgressView()
                }
            }
            if let e = b.error {
                Label(e, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("关闭") { model.dismissSheet() }
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(22)
        .frame(width: 640)
    }
}

/// 看板上的一条：几点、编号，谁（判别器、领队、队员的名字和程序、模型）、是什么（派活、结果、建议、留言）、给谁，那一行；另存了全文的
/// 右边是「全文」，展开在那一行下面
private struct SwarmBoardLine: View {
    @Environment(AppModel.self) private var model
    let board: SwarmBoardModel
    let entry: SwarmBoardEntry

    var body: some View {
        let e = entry
        let full = board.opened[e.n]
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            VStack(alignment: .trailing, spacing: 2) {
                Text(e.atEpoch.map { Texts.clock($0, calendar: .current) } ?? "")
                Text("#\(e.n)")
            }
            .font(.caption).foregroundStyle(.secondary).monospacedDigit()
            .frame(width: 40, alignment: .trailing)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(Texts.swarmBoardWho(e)).fontWeight(.medium).lineLimit(1)
                    Tag(text: Texts.swarmBoardKind(e.kind))
                    if let to = e.to { Text("→ " + Texts.swarmBoardTo(to)).foregroundStyle(.secondary).lineLimit(1) }
                }
                Text(e.text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                if let full {
                    Text(full).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                        .padding(.leading, 10)
                        .overlay(alignment: .leading) { Rectangle().fill(.quaternary).frame(width: 1) }
                }
                if let err = board.fullErrors[e.n] {
                    Label(err, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 8)
            if e.full {
                RowAction(full == nil ? "全文" : "收起", systemImage: full == nil ? "text.alignleft" : "chevron.up") {
                    model.toggleSwarmBoardEntry(board, e)
                }
                .disabled(board.fetching.contains(e.n))
                .help(full == nil ? "看这一条另存的全文（像队员这一轮的整段回复）" : "收起全文")
            }
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
    }
}

/// 「判别器…」（PROTOCOL 9.6 的 `swarm route`）：偏好表，每一类活先后列的模型（空着的不排先后）。一次改一类：「改…」展开，挪先后、加减模型，
/// 保存了交给 cca；改过的能「回到默认」。外部判别器只能在终端里设，这里只说一句。
struct SwarmRouteSheet: View {
    @Environment(AppModel.self) private var model
    let draft: SwarmRouteDraft

    var body: some View {
        let d = draft
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Text("判别器").font(.title3.weight(.semibold))
                    if d.loading || d.saving { ProgressView().controlSize(.small) }
                }
                Text(Texts.swarmRouteAbout).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if let doc = d.doc {
                HStack(spacing: 8) {
                    Text("偏好表：" + Texts.swarmRouteWhose(doc)).font(.callout.weight(.medium))
                    Spacer(minLength: 8)
                    if doc.custom {
                        RowAction("回到默认", systemImage: "arrow.uturn.backward") { model.resetSwarmRoute(d) }
                            .disabled(d.saving || d.editing != nil)
                            .help("换回 cca 默认的偏好表：你改过的都不要了")
                    }
                }
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(doc.shownKinds) { k in SwarmRouteRow(draft: d, kind: k) }
                }
                if doc.judge {
                    Label(Texts.swarmRouteJudge, systemImage: "info.circle").font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else if d.error == nil {
                ProgressView().frame(maxWidth: .infinity)
            }
            if let e = d.error {
                Label(e, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("完成") { model.dismissSheet() }
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(22)
        .frame(width: 600)
    }
}

/// 偏好表的一类：说法、先后列的模型，右边「改…」；在改的这一类展开：排好的模型（挪前、挪后、去掉）、「加一个模型」、取消、保存
private struct SwarmRouteRow: View {
    @Environment(AppModel.self) private var model
    let draft: SwarmRouteDraft
    let kind: SwarmRouteKind

    var body: some View {
        let d = draft
        let editing = d.editing == kind.kind
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(kind.text).fontWeight(.medium)
                    if !editing {
                        Text(Texts.swarmRouteModels(kind.models)).font(.caption).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 8)
                if !editing {
                    RowAction("改…", systemImage: "pencil") { d.edit(kind) }
                        .disabled(d.saving || d.editing != nil || d.doc?.choices.isEmpty != false)
                }
            }
            if editing { editor(d) }
        }
        .font(.callout)
    }

    private func editor(_ d: SwarmRouteDraft) -> some View {
        let tools = d.addable.reduce(into: [ToolID]()) { if !$0.contains($1.tool) { $0.append($1.tool) } }
        return VStack(alignment: .leading, spacing: 6) {
            if d.picked.isEmpty {
                Text(Texts.swarmRouteUnranked).font(.caption).foregroundStyle(.secondary)
            }
            ForEach(Array(d.picked.enumerated()), id: \.element.id) { i, c in
                HStack(spacing: 8) {
                    Text("\(i + 1).").monospacedDigit().foregroundStyle(.secondary)
                    Text(c.label).lineLimit(1)
                    Spacer(minLength: 8)
                    Button { d.move(c, by: -1) } label: { Image(systemName: "chevron.up") }
                        .disabled(i == 0).help("往前挪").accessibilityLabel("把 \(c.label) 往前挪")
                    Button { d.move(c, by: 1) } label: { Image(systemName: "chevron.down") }
                        .disabled(i == d.picked.count - 1).help("往后挪").accessibilityLabel("把 \(c.label) 往后挪")
                    Button { d.remove(c) } label: { Image(systemName: "xmark") }
                        .help("不排这个模型").accessibilityLabel("去掉 \(c.label)")
                }
                .buttonStyle(.borderless)
            }
            HStack(spacing: 10) {
                Menu("加一个模型") {
                    ForEach(tools, id: \.self) { t in
                        Section(Texts.cliProduct(t)) {
                            ForEach(d.addable.filter { $0.tool == t }) { c in Button(c.label) { d.add(c) } }
                        }
                    }
                }
                .menuStyle(.button)
                .fixedSize()
                .disabled(!d.canAdd || d.saving)
                .help(d.picked.count >= SwarmRouteChoice.max ? "一类最多排 \(SwarmRouteChoice.max) 个" : "往这一类的最后加一个")
                Spacer()
                Button("取消") { d.cancel() }
                    .disabled(d.saving)
                Button("保存") { model.saveSwarmRoute(d) }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!d.changed || d.saving)
            }
        }
        .padding(.leading, 14)
    }
}
