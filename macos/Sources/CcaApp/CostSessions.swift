import AppKit
import SwiftUI

/// 会话与评审（侧栏「折合金额」下面那一页），两样，标题下面切换：
/// - 「用量」（cca 给的 `cost_sessions`，PROTOCOL 2.2）：这台 Mac 上近 30 天每个会话在做什么（内容简介）、折合多少，按工具分组（和折合金额页一样只列
///   显示着的、有折合金额的工具），组里一个会话一行，默认最后一条回复新的在前；「按金额」换成 cca 给的 `cost_sessions_by_usd`（近 30 天全部会话里金额
///   最多的在前，记在 App 的设置里）。两份都是 cca 挑好、排好的。每组先列 `initial` 个，「显示全部」列出 cca 给的这个工具的全部（每种工具最多 100 个）。
///   点一行展开：起止时间、token、模型、用过的几个账号、评审的结果、补上的和估算的说明，「续接」「换个账号续接」（SessionResumeRow），「复制会话 ID」「在访达中显示」
/// - 「评审导图」（`reviews`，Review.swift）：并行评审评过的会话（三种工具的）、各自请过谁、结果怎样。折合金额关着也有；旧版 cca 没有，不给切换
/// 两边能互相跳：导图的卡片 → 用量里那一行，展开的细节里「看评审导图」→ 那一棵。两边都能续接（在终端里再打开一次，`cca resume`）；正在运行的会话不在这里接入：
/// 不叫「会话」，免得当成「远程会话」。
/// 会话只记在这台 Mac 上、不同步，所以不跟着折合金额页选的设备走。数字都是 cca 给的，App 只排版
struct CostSessionsPage: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motion
    /// 列出全部的组（命令行工具编不了 @State 宏：State 类型直接用）
    private let showAll = State<Set<ToolID>>(initialValue: [])
    /// 展开了的会话（CostSession.id）
    private let open = State<Set<String>>(initialValue: Self.openAtStart)
    /// 导图列出全部
    private let allReviews = State<Bool>(initialValue: false)
    /// 要滚到的：一个会话（CostSession.id）、导图里的一棵（ReviewMapContent.anchor）
    private let target = State<String?>(initialValue: nil)
    /// 每组先列几个
    static let initial = 8
    #if DEBUG
    /// 截图模式（Snapshot 的 cost-sessions 场景）：一出来就展开着的会话
    static var openAtStart: Set<String> = []
    #else
    static let openAtStart: Set<String> = []
    #endif

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                TimelineView(.periodic(from: .now, by: 60)) { ctx in
                    let now = ctx.date.timeIntervalSince1970
                    VStack(alignment: .leading, spacing: 26) {
                        header(now: now)
                        if model.sessionsViewShown == .map {
                            ReviewMapContent(now: now, all: Binding(get: { allReviews.wrappedValue }, set: { allReviews.wrappedValue = $0 }),
                                             reveal: showSession)
                        } else {
                            content(now: now)
                        }
                    }
                    .padding(.top, 24)
                    .padding(.bottom, 36)
                    .pageColumn()
                }
            }
            .task(id: target.wrappedValue) {
                guard let id = target.wrappedValue else { return }
                // 刚换了一样、刚展开：等这一遍排好，才有地方可滚
                try? await Task.sleep(nanoseconds: 100_000_000)
                withMotion(motion) { proxy.scrollTo(id, anchor: .center) }
                target.wrappedValue = nil
            }
        }
        .navigationTitle(Texts.costSessionsTitle)
    }

    /// 到「用量」里看一个会话：展开它、滚过去。它只在另一种排法里时换过去，排在后面的先列出全部
    private func showSession(_ id: String) {
        if model.state?.costSessions(model.costSessionOrderShown)?.contains(where: { $0.id == id }) != true {
            model.costSessionOrder = model.costSessionOrder == .time ? .usd : .time
        }
        let list = model.state?.costSessions(model.costSessionOrderShown) ?? []
        guard let s = list.first(where: { $0.id == id }) else { return }
        if list.filter({ $0.tool == s.tool }).prefix(Self.initial).allSatisfy({ $0.id != id }) { showAll.wrappedValue.insert(s.tool) }
        open.wrappedValue.insert(id)
        model.sessionsView = .usage
        target.wrappedValue = id
    }

    /// 到「评审导图」里看一个会话的那一棵（ReviewedSession.id：工具和会话的 id）
    private func showReview(_ id: String) {
        guard let i = model.state?.reviews?.firstIndex(where: { $0.id == id }) else { return }
        if i >= ReviewMapContent.initial { allReviews.wrappedValue = true }
        model.sessionsView = .map
        target.wrappedValue = ReviewMapContent.anchor(id)
    }

    /// 标题、「按时间」「按金额」、「刷新」（和折合金额页的一样：统计一遍，会话也跟着更新），一句说明（数字是什么、多久以前统计的），
    /// 「用量」「评审导图」的切换
    private func header(now: Double) -> some View {
        let map = model.sessionsViewShown == .map
        return SwitchedPageHeader(
            Texts.costSessionsTitle,
            note: map ? Texts.reviewMapSubtitle : Texts.costSessionsSubtitle(model.state?.costTotal?.scan, scanning: model.costScanning, now: now),
            views: model.sessionsViewSwitchable ? [(SessionsView.usage, Texts.sessionsViewUsage), (.map, Texts.sessionsViewMap)] : [],
            selection: Binding(get: { model.sessionsView }, set: { model.sessionsView = $0 })
        ) { controls }
    }

    /// 「按时间」「按金额」（cca 给了按金额的那一份时才有）和「刷新」：只管用量
    @ViewBuilder
    private var controls: some View {
        let usage = model.sessionsViewShown == .usage
        if usage, model.state?.costSessionsByUSD != nil {
            CostSessionOrderPicker()
        }
        if usage, model.costEnabled {
            SectionAction(model.costRefreshing ? "刷新中…" : "刷新", systemImage: "arrow.clockwise") { model.refreshCost() }
                .disabled(model.costRefreshing)
                .help("立即统计，并与各账号的其他设备同步")
        }
    }

    private func content(now: Double) -> some View {
        VStack(alignment: .leading, spacing: 26) {
            TipCard(id: .costSessions, title: "这一页怎么看", message: Texts.costSessionsTip)
            if model.state == nil {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("正在读取账号…").foregroundStyle(.secondary)
                }
            } else if let total = model.state?.costTotal {
                let tools = model.visibleTools.filter { model.features($0).cost }
                if model.costScanning {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text("正在统计：首次需要读取全部会话记录，可能需要一些时间。")
                    }
                    .font(.callout)
                    .foregroundStyle(.secondary)
                }
                if let sessions = model.state?.costSessions(model.costSessionOrderShown) {
                    let groups = CostSessionGroup.make(sessions, tools: tools)
                    if groups.isEmpty {
                        if let empty = Texts.costSessionsEmpty(total.scan) {
                            Text(empty).foregroundStyle(.secondary)
                        }
                    }
                    ForEach(groups) { g in
                        group(g, currency: total.currency, now: now)
                    }
                } else {
                    Text(Texts.costSessionsOld).foregroundStyle(.secondary)
                }
                Text(Texts.costFootnote(tools, pricesDate: total.pricesDate))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text("没有可折算的账号：还没有 Claude、ChatGPT、Gemini 账号，或已在 config.json 中关闭了折合金额（\"cost\": false）。")
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// 一种工具的会话：标题是程序的名字（Claude Code、Codex、Antigravity：会话是程序里的），先列 initial 个
    private func group(_ g: CostSessionGroup, currency: String, now: Double) -> some View {
        let all = showAll.wrappedValue.contains(g.tool)
        let shown = all ? g.sessions : Array(g.sessions.prefix(Self.initial))
        return VStack(alignment: .leading, spacing: 8) {
            Text(Texts.cliProduct(g.tool))
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            VStack(spacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.element.id) { i, s in
                    if i > 0 { Divider().padding(.horizontal, 14) }
                    CostSessionRow(session: s, currency: currency, now: now, open: open.wrappedValue.contains(s.id), showReview: showReview) {
                        withMotion(motion, .snappy(duration: 0.2)) {
                            if open.wrappedValue.contains(s.id) { open.wrappedValue.remove(s.id) } else { open.wrappedValue.insert(s.id) }
                        }
                    }
                    .id(s.id)
                }
            }
            .padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            if g.sessions.count > Self.initial {
                Button(all ? "收起" : "显示全部 \(g.sessions.count) 个会话") {
                    if all { showAll.wrappedValue.remove(g.tool) } else { showAll.wrappedValue.insert(g.tool) }
                }
                .buttonStyle(.link)
                .font(.callout)
            }
        }
    }
}

/// 会话用量的「按时间」「按金额」（AppModel.costSessionOrder）：样子同折合金额页的「周」「日」
private struct CostSessionOrderPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker("会话的排序", selection: Binding(get: { model.costSessionOrder }, set: { model.costSessionOrder = $0 })) {
            Text("按时间").tag(CostSessionOrder.time)
            Text("按金额").tag(CostSessionOrder.usd)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
        .help("按时间：最后使用的在前；按金额：近 30 天金额最多的在前")
    }
}

/// 侧栏「折合金额」下面那一行：会话与评审（自己的图标 SessionsMark）。只在 cca 有折合金额时列（Sidebar）
struct CostSessionsRow: View {
    var body: some View {
        HStack(spacing: 10) {
            SessionsMark(size: 22).frame(width: 30, height: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text(Texts.costSessionsTitle).font(.body.weight(.medium))
                Text(Texts.costSessionsSidebar)
                    .font(.caption).foregroundStyle(.plainSecondary).lineLimit(1)
            }
            Spacer(minLength: 4)
        }
        .sidebarRowPadding()
        .accessibilityElement(children: .combine)
    }
}

/// “会话与评审”的图标：一张明细（三行，每行一个圆点、一道长短不一的线）。和折合金额、用量统计的图标一套画法（粗圆的线，线宽是边长的 0.15，
/// 不带底）；颜色和折合金额的一样（琥珀渐变到玫红，左上角先掺一点白）：它是折合金额按会话分开的明细，侧栏里紧挨着它
struct SessionsMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            for (y, end) in [(0.22, 0.86), (0.50, 0.72), (0.78, 0.80)] as [(CGFloat, CGFloat)] {
                g.move(to: p(0.14, y)); g.addLine(to: p(0.141, y))   // 圆点：很短的一笔，圆头画出来是个点
                g.move(to: p(0.40, y)); g.addLine(to: p(end, y))
            }
            let shade = Gradient(stops: [.init(color: Brand.amber.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.amber, location: 0.35), .init(color: Brand.rose, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0), endPoint: p(0.85, 1)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 一个会话一行：左边是账号的头像（只用过一个账号表里的账号时；用过几个的是金额最多的那个，认不出的是一个问号），标题是内容简介，评审过的后面跟一个
/// 小标记；下面一行小字是用过的账号（同 cca cost sessions 的账号那一栏）、目录、请求数（是哪个工具看组的标题）；右边是最后使用的时间和金额。
/// 点了展开 / 收起细节
private struct CostSessionRow: View {
    @Environment(AppModel.self) private var model
    let session: CostSession
    let currency: String
    let now: Double
    let open: Bool
    /// 到评审导图里看这个（ReviewedSession.id：工具和会话的 id）
    let showReview: (String) -> Void
    let toggle: () -> Void
    /// 鼠标在不在这一行上
    private let hovering = State(initialValue: false)

    /// 账号表里的键 → 显示用的名字（别名，没有别名是邮箱）
    private func name(_ key: String) -> String? {
        model.state?.account(AccountRef(tool: session.tool, key: key))?.displayName
    }

    var body: some View {
        let s = session
        let title = Texts.costSessionTitle(s, name: name)
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                HStack(spacing: 10) {
                    avatar
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 8) {
                            Text(title)
                                .font(.body.weight(.medium))
                                .foregroundStyle(title == Texts.sessionUntitled ? .secondary : .primary)
                                .lineLimit(1)
                            if let r = s.reviewed {
                                Tag(text: Texts.reviewedMark(r), color: Palette.review(r.last)).fixedSize().help(Texts.reviewedHelp(r, now: now))
                            }
                        }
                        let line = Texts.costSessionLine(s, name: name, path: model.displayPath)
                        if !line.isEmpty {
                            Text(line)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                    }
                    Spacer(minLength: 12)
                    Text(Texts.costSessionTime(s.lastEpoch, now: now))
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Text(Texts.costSessionMoney(s, currency: currency))
                        .font(.callout.weight(.semibold).monospacedDigit())
                        .lineLimit(1)
                        .frame(minWidth: 76, alignment: .trailing)
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary)
                        .rotationEffect(.degrees(open ? 90 : 0))
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .contentShape(Rectangle())
                .background(RoundedRectangle(cornerRadius: Radius.inner, style: .continuous)
                    .fill(hovering.wrappedValue ? Color.primary.opacity(0.05) : .clear)
                    .padding(.horizontal, 4))
            }
            .buttonStyle(.plain)
            .onHover { hovering.wrappedValue = $0 }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(title)
            .accessibilityValue(Texts.costSessionSummary(s, currency: currency, now: now, name: name, path: model.displayPath))
            .accessibilityHint(open ? "收起这个会话的细节" : "展开这个会话的细节")
            if open { details }
        }
    }

    /// 评审的账号显示的名字
    private func reviewer(_ t: ReviewTalk) -> String {
        t.account.flatMap { model.state?.account(AccountRef(tool: t.tool, key: $0))?.displayName } ?? t.name ?? "无法识别账号"
    }

    /// 用过的账号里在账号表里的第一个（cca 排好的：金额最多的在前）
    private var tableAccount: Account? {
        for a in session.accounts {
            if let k = a.account, let found = model.state?.account(AccountRef(tool: session.tool, key: k)) { return found }
        }
        return nil
    }

    /// 账号的头像（不画在用的绿点：说的是这个会话，不是账号现在在不在用）；没有账号表里的账号时是一个问号（同「无法识别账号」那一行）
    @ViewBuilder
    private var avatar: some View {
        if let a = tableAccount {
            BadgeAvatar(account: a, size: 28)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "questionmark")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 28, height: 28)
                .background(Circle().fill(Color.primary.opacity(0.08)))
                .accessibilityHidden(true)
        }
    }

    /// 展开以后：左边一栏说明、右边是 cca 给的数（可以选中复制），下面几句说明，续接这个会话的一行，别的几个操作
    private var details: some View {
        let s = session
        // 评审过的会话在导图里的那一项；是评审自己的对话时，被评审的那个会话的（工具和会话的 id 都对上：两种工具的会话 id 可能一样）
        let review = (s.reviewed != nil ? s.id : s.reviewOf?.id).flatMap { id in model.state?.reviews?.first { $0.id == id } }
        let rows: [(String, String)] = [
            ("时间", Texts.costSessionSpan(s, now: now)),
            ("token", Texts.costSessionTokens(s)),
            ("模型", Texts.costSessionModels(s, currency: currency)),
            ("账号", Texts.costSessionAccounts(s, currency: currency, name: name)),
            ("评审", Texts.costSessionReviews(s, review: review, name: reviewer)),
            ("评审的会话", s.reviewOf.map { $0.topic ?? Texts.sessionUntitled }),
        ].compactMap { k, v in v.map { (k, $0) } }
        return VStack(alignment: .leading, spacing: 10) {
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 12, verticalSpacing: 5) {
                ForEach(rows, id: \.0) { k, v in
                    GridRow {
                        Text(k).foregroundStyle(.secondary)
                        Text(v)
                            .monospacedDigit()
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            ForEach(Texts.costSessionNotes(s, currency: currency, review: model.costReview?.model), id: \.self) { n in
                Label(n, systemImage: "info.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let r = s.resume, model.resumeAvailable {
                SessionResumeRow(tool: s.tool, session: s.sessionID, directory: s.cwd, resume: r)
            }
            HStack(spacing: 8) {
                if let review {
                    RowAction("看评审导图", systemImage: "arrow.triangle.branch") { showReview(review.id) }
                }
                RowAction("复制会话 ID", systemImage: "doc.on.doc") { model.copy(s.sessionID) }
                    .help("复制这个会话的 ID：" + s.sessionID)
                if let d = s.cwd, FileManager.default.fileExists(atPath: d) {
                    RowAction("在访达中显示", systemImage: "folder") {
                        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: d)])
                    }
                    .help(d)
                }
            }
        }
        .font(.callout)
        .padding(.leading, 14 + 28 + 10)
        .padding(.trailing, 14)
        .padding(.bottom, 12)
    }
}

// MARK: - 续接以前的会话

/// 续接这个会话（PROTOCOL 6 的 `cca resume`，在终端里打开）：「续接」用它原来的账号，「换个账号续接」的菜单里是别的账号；原来的用不了时只有「选一个账号续接」，
/// 旁边说为什么。还开着的先不能续接
struct SessionResumeRow: View {
    @Environment(AppModel.self) private var model
    let tool: ToolID
    let session: String
    let directory: String?
    let resume: SessionResume

    var body: some View {
        let mine = resume.account.flatMap { model.account(AccountRef(tool: tool, key: $0)) }
        let dir = directory.map(model.displayPath)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                if let mine {
                    RowAction(Texts.resume, systemImage: "terminal") { model.resumeSession(tool, session, resume) }
                        .disabled(resume.running || !mine.can.cli || model.activity(mine.ref) != nil)
                        .help(resume.running ? Texts.resumeRunning : Texts.resumeHelp(mine.displayName, tool: tool, directory: dir))
                }
                if SessionResumeItems.offered(model, tool, resume) {
                    Menu {
                        SessionResumeItems(tool: tool, session: session, resume: resume)
                    } label: {
                        Label(mine == nil ? Texts.resumePick : Texts.resumeOther, systemImage: "person.2")
                    }
                    .glassMenu()
                    .disabled(resume.running)
                    .help(resume.running ? Texts.resumeRunning : Texts.resumeOtherHelp)
                }
            }
            if let note = Texts.resumeNote(resume, tool: tool, others: model.resumeAccounts(tool, resume).count) {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// 评审导图里会话卡片右下角的「续接」：点了是一个菜单，用原来的账号、换一个账号都在里面（手机上那张卡片也是这样）
struct SessionResumeMenu: View {
    @Environment(AppModel.self) private var model
    let tool: ToolID
    let session: String
    let resume: SessionResume

    /// 有没有这个按钮：原来的账号还在，或者有别的账号可换
    @MainActor
    static func offered(_ model: AppModel, _ tool: ToolID, _ resume: SessionResume?) -> Bool {
        guard model.resumeAvailable, let resume else { return false }
        return resume.account.flatMap { model.account(AccountRef(tool: tool, key: $0)) } != nil || SessionResumeItems.offered(model, tool, resume)
    }

    var body: some View {
        Menu {
            SessionResumeItems(tool: tool, session: session, resume: resume, whole: true)
        } label: {
            Text(Texts.resume)
        }
        .glassMenu()
        .controlSize(.small)
        .disabled(resume.running)
        .help(resume.running ? Texts.resumeRunning : Texts.resumeWhy(resume) ?? Texts.resumeMenuHelp)
    }
}

/// 续接的菜单里的几项（用量里的「换个账号续接」，导图里卡片上的「续接」和右键）：这种工具别的账号，名字下面写着现在怎么样；选好了由谁评审的另有
/// 「带并行评审续接」，里面原来的账号也有
struct SessionResumeItems: View {
    @Environment(AppModel.self) private var model
    let tool: ToolID
    let session: String
    let resume: SessionResume
    /// 导图里的：旁边没有单独的「续接」，原来的账号是第一项，别的账号收在下一级；要说的一句（为什么要选一个、还开着）写在最上面
    var whole = false

    /// 有没有东西可选
    @MainActor
    static func offered(_ model: AppModel, _ tool: ToolID, _ resume: SessionResume) -> Bool {
        !model.resumeAccounts(tool, resume).isEmpty || (resume.account != nil && model.sessionReviewer(tool) != nil)
    }

    var body: some View {
        if whole, let note = Texts.resumeNote(resume, tool: tool, others: model.resumeAccounts(tool, resume).count) {
            Section(note) { list }
        } else {
            list
        }
    }

    @ViewBuilder private var list: some View {
        let others = model.resumeAccounts(tool, resume)
        let mine = resume.account.flatMap { model.account(AccountRef(tool: tool, key: $0)) }
        if whole, let mine {
            own(mine, title: Texts.resumeWith(mine.displayName), review: false)
            if !others.isEmpty { Menu(Texts.resumeOther) { items(others, review: false) }.disabled(resume.running) }
        } else {
            items(others, review: false)
        }
        if let by = model.sessionReviewer(tool) {
            if whole || !others.isEmpty { Divider() }
            Menu(Texts.resumeReview) {
                Section(Texts.reviewOpenBy(by)) {
                    if let mine { own(mine, title: mine.displayName, review: true) }
                    items(others, review: true)
                }
            }
            .disabled(resume.running)
        }
    }

    /// 原来的那个账号
    private func own(_ a: Account, title: String, review: Bool) -> some View {
        Button(title) { model.resumeSession(tool, session, resume, review: review) }
            .disabled(resume.running || !a.can.cli || model.activity(a.ref) != nil)
    }

    private func items(_ accounts: [Account], review: Bool) -> some View {
        let now = Date().timeIntervalSince1970
        return ForEach(accounts) { a in
            Button {
                model.resumeSession(tool, session, resume, with: a.ref, review: review)
            } label: {
                Text(a.displayName)
                Text(model.accountNote(a, now: now))
            }
            .disabled(resume.running || !a.can.cli || model.activity(a.ref) != nil)
        }
    }
}
