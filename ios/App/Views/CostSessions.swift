import CcaRemoteKit
import SwiftUI

/// 会话与评审（Mac App 的 CostSessionsPage；折合金额页上那一行点进来），两样，标题下面切换（AppModel.sessionsMode，记着）：
/// - 「用量」：各台电脑放上来的会话（cost.sessions：近 14 天、每台电脑每种工具最多 20 个）在做什么（内容简介）、折合多少，按工具分组（Claude Code、
///   Codex、Antigravity），各台电脑的放在一起、最后使用的在前（几台电脑时每一行写上是哪台的）；「按金额」换成各台电脑按金额挑的
///   cost.sessions_by_usd（近 14 天金额最多的在前，记着选的）；每组先列 `initial` 个，「显示全部」列出全部。点一行展开：起止时间、请求、token、模型、评审，
///   和「续接」（SessionResumeRow）
/// - 「评审导图」（reviews，ReviewMap.swift）：并行评审评过的会话、各自请过谁、结果怎样，会话的卡片上也能续接。折合金额关着也有；电脑上的 cca 都没有
///   并行评审时不给切换
/// 两边不能互相跳（Mac 上能）。正在运行的会话不在这里接入：不叫「会话」，免得当成「远程会话」。会话只记在那台电脑上，不经 Team
/// 同步；数字都是电脑上的 cca 算好的，这里只排版
struct CostSessionsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    /// 展开了的会话（CostSessionItem.id）
    @State private var open: Set<String> = []
    /// 列出全部的组（CostSessionGroup.id）
    @State private var showAll: Set<String> = []
    /// 导图列出全部、展开了的评审
    @State private var allReviews = false
    @State private var openReviews: Set<String> = []
    /// 每组先列几个（Mac 是 8 个；手机窄，同以前一台电脑一组时一样先列 5 个）
    static let initial = 5

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let now = ctx.date.timeIntervalSince1970
            let hostList = model.hostStatuses()
            let offerUSD = Pages.costSessionsOfferUSD(hostList)
            let offerMap = Pages.reviewsOffered(hostList), hasCost = hostList.contains { $0.host.cost != nil }
            let map = offerMap && (model.sessionsMode == .map || !hasCost)
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    Text(map ? Texts.reviewMapSubtitle : Texts.costSessionsSubtitle(hostList.compactMap(\.host.cost), now: now))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    if offerMap && hasCost || offerUSD && !map {
                        HStack(spacing: 12) {
                            if offerMap, hasCost { SessionsModePicker() }
                            Spacer(minLength: 0)
                            if offerUSD, !map { CostSessionOrderPicker() }
                        }
                    }
                    if model.fetchedAt == nil, hostList.isEmpty {
                        HStack(spacing: 8) { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }
                    } else if map {
                        ReviewMapContent(hosts: hostList, now: now, all: $allReviews, open: $openReviews)
                        UploadedLine(now: now)
                    } else {
                        usage(hostList, order: offerUSD ? model.costSessionOrder : .time, now: now)
                        UploadedLine(now: now)
                    }
                }
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 30)
                .pageColumn()
            }
        }
        .navigationTitle(Texts.costSessionsTitle)
        .refreshable { await model.fetch() }
        // 演示模式截图（-screen cost-sessions、review-map）：展开一个（用量是头一个按同系列估算的，没有就是头一个；导图是头一个会话的第一个评审），
        // 看细节和说明排得下
        .onAppear {
            guard model.costSessionsOpenOne else { return }
            model.costSessionsOpenOne = false
            let all = Pages.costSessions(model.hostStatuses()).groups.flatMap(\.items)
            if let pick = all.first(where: { $0.session.estimated }) ?? all.first { open = [pick.id] }
            if let x = Pages.reviews(model.hostStatuses()).items.first { openReviews = [x.id + ":0"] }
        }
    }

    /// 「用量」：各台电脑的会话按工具分组
    @ViewBuilder
    private func usage(_ hostList: [(peer: Peer, host: HostStatus)], order: CostSessionOrder, now: Double) -> some View {
        let found = Pages.costSessions(hostList, order: order)
        let machines = Set(found.groups.flatMap { $0.items.map(\.peer.pid) }).count > 1
        TipCard(id: .costSessions, message: Texts.costSessionsTip)
        if !found.leftOut.isEmpty { note(Texts.costSessionsLeftOut(found.leftOut.map(\.name))) }
        if !found.partial.isEmpty { note(Texts.costSessionsPartial(found.partial.map(\.name))) }
        if found.groups.isEmpty {
            Text(hostList.contains { $0.host.cost != nil } ? Texts.costSessionsEmpty
                 : "电脑上的 cca 还没有上传折合金额：更新到最新版、统计一次后就会显示（电脑上关闭了折合金额时不显示）。")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        } else {
            ForEach(found.groups) { g in
                group(g, machines: machines, now: now)
            }
            Text(Texts.costFootnote(found.groups.map(\.tool), pricesDate: hostList.compactMap { $0.host.cost?.pricesDate }.max()))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func note(_ text: String) -> some View {
        Label(text, systemImage: "info.circle")
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// 一种工具的会话：标题是工具的名字（同折合金额页的分组），一块底色上的几行，先列 initial 个
    private func group(_ g: CostSessionGroup, machines: Bool, now: Double) -> some View {
        let all = showAll.contains(g.id)
        let shown = all ? g.items : Array(g.items.prefix(Self.initial))
        return VStack(alignment: .leading, spacing: 8) {
            Text(Texts.cliProduct(g.tool) ?? g.tool)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            VStack(spacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.element.id) { i, x in
                    if i > 0 { Divider().padding(.leading, StatsColumns.inset + StatsColumns.lead) }
                    CostSessionRow(item: x, host: model.status(x.peer), machines: machines, now: now, open: open.contains(x.id)) {
                        withAnimation(motion(.snappy(duration: 0.2))) {
                            if open.contains(x.id) { open.remove(x.id) } else { open.insert(x.id) }
                        }
                    }
                }
            }
            .padding(.vertical, 4)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            if g.items.count > Self.initial {
                Button(all ? "收起" : "显示全部 \(g.items.count) 个会话") {
                    if all { showAll.remove(g.id) } else { showAll.insert(g.id) }
                }
                .font(.callout)
            }
        }
    }
}

/// 「用量」「评审导图」（Mac App 的 SessionsViewPicker；AppModel.sessionsMode）
private struct SessionsModePicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker("看哪一样", selection: Binding(get: { model.sessionsMode }, set: { model.sessionsMode = $0 })) {
            Text(Texts.sessionsViewUsage).tag(SessionsMode.usage)
            Text(Texts.sessionsViewMap).tag(SessionsMode.map)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
    }
}

/// 会话用量的「按时间」「按金额」（Mac App 的 CostSessionOrderPicker；AppModel.costSessionOrder）：样子同折合金额页的「周」「日」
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
    }
}

/// 折合金额页上去「会话与评审」的那一行（Mac App 侧栏里「折合金额」下面那一行；手机底下只有五个位置，放在折合金额页的上面）
struct CostSessionsEntry: View {
    var body: some View {
        NavigationLink(value: CostPage.sessions) {
            EntryTile {
                SessionsMark(size: 22).frame(width: 30, height: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(Texts.costSessionsTitle).font(.body.weight(.medium))
                    Text(Texts.costSessionsEntry).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 6)
            }
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("打开会话与评审：各台电脑上每个会话在做什么、折合多少，请谁评审过")
    }
}

/// 一个会话一行（Mac App 的 CostSessionRow）：左边是账号的头像（认不出是哪个账号的、没放上来的是一个问号），标题是内容简介（长的折成两行；以前的
/// cca 没有，写用过的账号），下面一行小字是哪台电脑（几台电脑时）、用过的账号、目录（是哪个工具看组的标题），评审过的再有一个小标记；右边是金额，
/// 下面是最后使用的时间。点了展开 / 收起细节：时间、请求、token、模型、评审和几句说明，能续接的有「续接」（那台电脑上的 cca 是 4.2.6、4.2.7、还没让这台手机续接的，说更新就能）
private struct CostSessionRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let item: CostSessionItem
    /// 那台电脑（让不让续接看它）
    let host: HostStatus?
    /// 几台电脑的会话放在一起：那一行写上是哪台电脑的
    let machines: Bool
    let now: Double
    let open: Bool
    let toggle: () -> Void

    /// Codex 的自动审查用的模型（那台电脑的 cost_review 给的）
    private var review: String? { item.review }

    var body: some View {
        let s = item.session
        let title = Texts.costSessionTitle(item)
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                // 字调大以后，金额和时间写到标题下面
                RoomFor(fixed: 82, text: 190) { tall in
                    HStack(alignment: size.isAccessibilitySize ? .top : .center, spacing: 10) {
                        avatar
                        VStack(alignment: .leading, spacing: 3) {
                            Text(title)
                                .font(.body.weight(.medium))
                                .foregroundStyle(title == Texts.sessionUntitled ? .secondary : .primary)
                                .twoLines()
                            let line = Texts.costSessionLine(item, machines: machines, huge: size >= .accessibility3)
                            if !line.isEmpty {
                                Text(line)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .twoLines()
                                    .truncationMode(.middle)
                            }
                            if let r = s.reviewed { Tag(text: Texts.reviewedMark(r), color: Palette.review(r.last)).padding(.top, 2) }
                            if tall { ChipFlow(spacing: 10, lines: 3) { money(s) }.padding(.top, 2) }
                        }
                        Spacer(minLength: 6)
                        if !tall { VStack(alignment: .trailing, spacing: 3) { money(s) }.layoutPriority(1) }
                        Image(systemName: "chevron.right")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.tertiary)
                            .cappedSize()
                            .rotationEffect(.degrees(open ? 90 : 0))
                    }
                }
                .padding(.horizontal, StatsColumns.inset)
                .padding(.vertical, 10)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(title)
            .accessibilityValue(spoken(s))
            .accessibilityHint(open ? "收起这个会话的细节" : "展开这个会话的细节")
            if open {
                VStack(alignment: .leading, spacing: 10) {
                    // 细节读屏在上面那一行里一起念了；点它照样收起
                    details(s)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                        .onTapGesture(perform: toggle)
                        .accessibilityHidden(true)
                    if let r = s.resume {
                        SessionResumeRow(past: PastSession(peer: item.peer, tool: s.tool, resume: r, topic: s.topic, dir: s.dir))
                    } else if let host, host.resumeLaunch, !host.canResume, host.allow == "control", s.reviewOf == nil {
                        Text(Texts.resumeAsk).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(.leading, StatsColumns.inset + StatsColumns.lead)
                .padding(.trailing, StatsColumns.inset)
                .padding(.bottom, 12)
            }
        }
    }

    /// 折合多少、什么时候最后用过
    @ViewBuilder
    private func money(_ s: HostSession) -> some View {
        Text(Texts.costSessionMoney(s))
            .font(.callout.weight(.semibold).monospacedDigit())
            .oneLine(2)
        // 一周以前的只写日期（几点在展开以后的「时间」里）：右边这一列窄些，左边的目录才排得下
        Text(Texts.pastTime(s.lastEpoch, now: now))
            .font(.caption.monospacedDigit())
            .foregroundStyle(.secondary)
            .oneLine(2)
    }

    /// 账号的头像（不画在用的绿点：说的是这个会话，不是账号现在在不在用）；认不出的是一个问号（同「无法识别账号」那一组）
    @ViewBuilder
    private var avatar: some View {
        if let a = item.account {
            AccountAvatar(account: a, size: StatsColumns.avatar, dot: false)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "questionmark")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: StatsColumns.avatar, height: StatsColumns.avatar)
                .background(Circle().fill(Color.primary.opacity(0.08)))
                .accessibilityHidden(true)
        }
    }

    /// 读屏念的：那一行，展开着时再加上细节
    private func spoken(_ s: HostSession) -> String {
        var parts = [Texts.costSessionSummary(item, now: now, machines: machines)]
        if open {
            parts += detailLines(s).map { k, v in k + " " + v }
            parts += Texts.costSessionNotes(s, review: review)
        }
        return parts.joined(separator: "；")
    }

    /// 展开以后的几行：左边说明、右边电脑给的数
    private func detailLines(_ s: HostSession) -> [(String, String)] {
        [("时间", Texts.costSessionSpan(s, now: now)), ("请求", Texts.costSessionRequests(s)), ("token", Texts.costSessionTokens(s)),
         ("模型", Texts.costSessionModels(s)), ("评审", s.reviewed.map(Texts.reviewedHelp)), ("评审的会话", Texts.costSessionReviewOf(s))]
            .compactMap { k, v in v.map { (k, $0) } }
    }

    private func details(_ s: HostSession) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            // 字大到一行只有几个字时，说明写在数的上面
            let grid = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 5))
                : AnyLayout(GridLayout(alignment: .leadingFirstTextBaseline, horizontalSpacing: 10, verticalSpacing: 5))
            grid {
                ForEach(detailLines(s), id: \.0) { k, v in
                    GridRow {
                        Text(k).foregroundStyle(.secondary)
                        Text(v).monospacedDigit().fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            ForEach(Texts.costSessionNotes(s, review: review), id: \.self) { n in
                Label(n, systemImage: "info.circle")
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .font(.caption)
    }
}

/// 展开的会话下面的两个按钮（Mac App 的 SessionResumeRow）：「续接」用它原来的账号，「换个账号续接」挑别的；原来的账号在这里用不了的只有「选一个账号
/// 续接」和一句为什么。请电脑的启动器接着它（AppModel.startResume），起来了打开它的终端。一次定时任务的详情里也用它
struct SessionResumeRow: View {
    @Environment(AppModel.self) private var model
    let past: PastSession

    var body: some View {
        let mine = model.resumeAccount(past)
        VStack(alignment: .leading, spacing: 6) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { buttons(mine) }.ownWidth()
                VStack(alignment: .leading, spacing: 8) { buttons(mine) }
            }
            .labelStyle(SnugLabel())
            .buttonStyle(.bordered)
            .buttonBorderShape(.capsule)
            .controlSize(.small)
            .disabled(!SessionResumeItems.ready(model, past))
            if let note = SessionResumeItems.note(model, past, mine: mine) {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder
    private func buttons(_ mine: AccountStatus?) -> some View {
        let working = model.resuming[past.peer.pid] == past.resume.id
        if let mine {
            Button { model.startResume(past) } label: {
                Label(working ? Texts.resuming : Texts.resume, systemImage: "terminal").font(.caption.weight(.medium))
            }
            .disabled(mine.whyCLI != nil)
            .accessibilityHint("用原来的账号 \(mine.name) 在电脑上接着这个会话")
        }
        if SessionResumeItems.offered(model, past, mine: mine) {
            Menu {
                SessionResumeItems(past: past, mine: mine)
            } label: {
                Label(mine == nil ? (working ? Texts.resuming : Texts.resumePick) : Texts.resumeOther, systemImage: "person.2").font(.caption.weight(.medium))
            }
        }
    }
}

/// 图标和字挨着：列表的一行里（定时任务的详情）Label 的图标自己占一整列，和字隔得很开，字多了还会挤没
private struct SnugLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 5) {
            configuration.icon
            configuration.title
        }
    }
}

/// 续接的菜单里的几项（用量里「换个账号续接」、导图卡片上的「续接」共用）：那台电脑上这种工具别的账号，名字下面写着现在怎么样；那台电脑上选好了由谁
/// 评审的另有「带并行评审续接」，里面原来的账号也有
struct SessionResumeItems: View {
    @Environment(AppModel.self) private var model
    let past: PastSession
    let mine: AccountStatus?
    /// 头一项是用原来的账号续接（导图上只有这一个菜单）
    var whole = false

    /// 有没有别的可选
    @MainActor
    static func offered(_ model: AppModel, _ past: PastSession, mine: AccountStatus?) -> Bool {
        !model.resumeAccounts(past).isEmpty || (mine != nil && model.resumeReviewer(past) != nil)
    }

    /// 这会儿能不能请电脑续接：它的启动器在、没在等它回话
    @MainActor
    static func ready(_ model: AppModel, _ past: PastSession) -> Bool {
        model.resumer(past.peer)?.usable == true && !model.launching.contains(past.peer.pid)
    }

    /// 按钮下面的一句：电脑收不到请求，或者原来的账号用不了
    @MainActor
    static func note(_ model: AppModel, _ past: PastSession, mine: AccountStatus?) -> String? {
        if model.resumer(past.peer)?.usable != true { return Texts.resumeAsleep }
        if let mine { return mine.whyCLI.map { Texts.canWhy($0, tool: mine.tool) } }
        return model.resumeAccounts(past).isEmpty ? Texts.resumeNoAccount(past.tool) : Texts.resumeWhy
    }

    var body: some View {
        let others = model.resumeAccounts(past), now = Date().timeIntervalSince1970
        if whole, let mine {
            item(mine, title: Texts.resumeWith(mine.name), review: false, now: now)
            if !others.isEmpty { Menu(Texts.resumeOther) { items(others, review: false, now: now) } }
        } else {
            items(others, review: false, now: now)
        }
        if let by = model.resumeReviewer(past) {
            if !whole, !others.isEmpty { Divider() }
            Menu(Texts.resumeReview) {
                Section(Texts.resumeReviewNote(by)) {
                    if let mine { item(mine, title: mine.name, review: true, now: now) }
                    items(others, review: true, now: now)
                }
            }
        }
    }

    private func items(_ accounts: [AccountStatus], review: Bool, now: Double) -> some View {
        ForEach(accounts) { a in item(a, title: a.name, review: review, now: now) }
    }

    private func item(_ a: AccountStatus, title: String, review: Bool, now: Double) -> some View {
        let mood = MoodLine.text(AccountMood(a, now: now), now: now)
        return Button {
            model.startResume(past, as: a.id == past.resume.account ? nil : a, review: review)
        } label: {
            MenuLabel(title, note: a.whyCLI.map { Texts.canWhy($0, tool: a.tool) } ?? (a.isAPI ? "第三方 API · " : "") + mood,
                      systemImage: "person.crop.circle")
        }
        .disabled(a.whyCLI != nil)
    }
}
