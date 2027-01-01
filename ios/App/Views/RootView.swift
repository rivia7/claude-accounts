import CcaRemoteKit
import SwiftUI

/// 最外面一层：没配对过时是欢迎页（只有别人共享来的会话时只有「远程会话」那一页，没有底下那一排）；配对过是底下五页，和 Mac App 侧栏的先后、叫法一样：总览（各台电脑上的账号，一个一张卡片）、
/// 用量统计、折合金额、远程会话（可以接入的会话）、共享与同步（电脑所在的 Team）。前三页点一个账号推进它的那一页，折合金额页上还点得进
/// 「会话用量」（Mac App 侧栏里「折合金额」下面那一页：底下只有五个位置），总览那台电脑名字下面的「账号风控」点得进它的那一页（Mac App 侧栏的「账号风控」），
/// 共享与同步页上那台电脑的「所有账号的浏览器」点得进它上面所有账号的浏览器（Mac App「共享与同步」页的「浏览器」）；
/// 终端推进当时那一页的导航里（看着终端时底下那一排收起来；返回时断开），配对、设置、新建会话是弹出的一页。
/// iPad 横着够宽时那几页可以放在侧栏里，「远程会话」左边是列表、右边同时显示几个终端（TerminalDeck）。
/// 第一次进来（配对好、进了演示）弹新手教程，更新以后弹更新了什么（Guide）；底下浮着的提示（Toast）放在每一页的导航外面，在标签栏上面
/// （往下滚时标签栏缩小）；演示模式时每一页的标题下面写着「演示模式」（demoSubtitle）。配对、设置、新建会话从点的那个按钮放大出来（SheetSource）
struct RootView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.scenePhase) private var phase
    /// 正看着的终端（AppModel.viewedTerminalMark）：系统在后台关掉 App 时随场景留着，下次打开照它接上（AppModel.restore）；
    /// 用户自己划掉 App 的，系统不留
    @SceneStorage("viewedTerminal") private var viewedTerminal = ""
    /// 弹出来的那几页从哪个按钮放大出来（SheetSource）
    @Namespace private var zoom

    /// iPad、横着够宽：分栏（侧栏里是那几页，「远程会话」左边列表、右边几个终端：SessionsSplit）。iPhone 横过来也可能是 regular，不算
    private var wide: Bool { UIDevice.current.userInterfaceIdiom == .pad && sizeClass == .regular }

    var body: some View {
        @Bindable var model = model
        Group {
            if !model.started {
                NavigationStack {
                    WelcomeView()
                }
                .toastOverlay()
            } else if model.sharedOnly {
                sessions
            } else {
                TabView(selection: $model.tab) {
                    Tab("总览", systemImage: "square.grid.2x2", value: AppTab.overview) {
                        NavigationStack(path: $model.accountPath) {
                            AccountsView()
                                .modifier(PageDestinations())
                                .modifier(TerminalDestination(tab: .overview))
                                .demoSubtitle()
                        }
                        .tabPage(.overview)
                    }
                    Tab("用量统计", systemImage: "chart.bar", value: AppTab.stats) {
                        NavigationStack(path: $model.statsPath) {
                            UsageStatsView()
                                .modifier(PageDestinations())
                                .modifier(TerminalDestination(tab: .stats))
                                .demoSubtitle()
                        }
                        .tabPage(.stats)
                    }
                    Tab("折合金额", systemImage: "dollarsign.circle", value: AppTab.cost) {
                        NavigationStack(path: $model.costPath) {
                            CostStatsView()
                                .modifier(PageDestinations(focus: .cost))
                                .navigationDestination(for: CostPage.self) { _ in CostSessionsView().demoSubtitle() }
                                .modifier(TerminalDestination(tab: .cost))
                                .demoSubtitle()
                        }
                        .tabPage(.cost)
                    }
                    Tab("远程会话", systemImage: "terminal", value: AppTab.sessions) {
                        sessions
                    }
                    // 角标照 Mac App 侧栏那几行右边的标签：共享与同步「Team 要处理」（这里是几台电脑）。标签栏的角标只有数字、只有一种颜色
                    // （Mac 上是橙的）。远程会话不放（Mac 侧栏那一行的「已接入 N 个」）：手机上离开终端就断开，不看着的时候一个都不接着；
                    // 总览不放（Mac 侧栏那一行的「N 个要处理」）：系统画成红色的数字，像有新消息，要处理的账号在总览的卡片上说
                    Tab("共享与同步", systemImage: "person.3", value: AppTab.sharing) {
                        NavigationStack(path: $model.sharingPath) {
                            SharingView()
                                .modifier(PageDestinations())
                                .modifier(TerminalDestination(tab: .sharing))
                                .demoSubtitle()
                        }
                        .tabPage(.sharing)
                    }
                    .badge(model.teamsNeedingAttention)
                }
                // iPad 上可以换成侧栏（和 Mac App 的侧栏一样的几页、一样的先后）；iPhone 上照旧是底下那一排，往下滚时缩小（往上滚又出来）
                .tabViewStyle(.sidebarAdaptable)
                .tabBarMinimizeBehavior(.onScrollDown)
            }
        }
        // 只有共享来的会话时只有「远程会话」那一页：终端推进那一页的导航里
        .onChange(of: model.sharedOnly, initial: true) { _, only in if only { model.tab = .sessions } }
        .onChange(of: wide, initial: true) { _, w in model.wide = w }
        .onAppear { model.updatePolling() }
        // 配对、设置、新建会话：点工具栏上的、欢迎页的、会话列表里的按钮弹出来的，从那个按钮放大出来（SheetSource）；别处打开的照默认的滑上来
        .sheet(isPresented: Binding(get: { model.pairing != nil }, set: { if !$0 { model.cancelPairing() } }), onDismiss: { closed(.pairing) }) {
            PairSheet().zoom(from: source(.pairing), in: zoom)
        }
        .sheet(isPresented: $model.showSettings, onDismiss: { closed(.settings) }) {
            SettingsView().zoom(from: source(.settings), in: zoom)
        }
        .sheet(item: $model.launchFor, onDismiss: { closed(.launch) }) { t in
            LaunchSheet(target: t).zoom(from: source(.launch), in: zoom)
        }
        .sheet(item: $model.reorderFor) { t in
            ReorderSheet(target: t)
        }
        .sheet(item: $model.browserPickFor) { t in
            BrowserPickSheet(target: t)
        }
        // 多账号协作的看板、判别器的偏好表（SwarmViews.swift）
        .sheet(item: $model.boardFor) { page in
            SwarmBoardSheet(page: page)
        }
        .sheet(item: $model.routeFor) { page in
            SwarmRouteSheet(page: page)
        }
        // 会话共享（ShareViews.swift）
        .sheet(item: $model.shareFor) { page in
            ShareSheet(page: page)
        }
        // 定时任务：加一个、改一个，一次运行的详情（ScheduleViews.swift）
        .sheet(item: $model.scheduleDraft) { draft in
            ScheduleTaskSheet(draft: draft)
        }
        .sheet(item: $model.scheduleRunFor) { page in
            ScheduleRunSheet(page: page)
        }
        // 远程管理时电脑上的 cca 要先问的（重置额度、一起恢复默认别名要改的那张单子）：照它问的那几句问，点了同意才做
        .alert(model.manageAsk?.title ?? "", isPresented: Binding(get: { model.manageAsk != nil }, set: { if !$0 { model.manageAsk = nil } }),
               presenting: model.manageAsk) { ask in
            Button(ask.confirm, role: ask.destructive ? .destructive : nil) { model.answer(ask, yes: true) }
            Button("取消", role: .cancel) { model.answer(ask, yes: false) }
        } message: { ask in
            Text([ask.question, ask.detail].filter { !$0.isEmpty }.joined(separator: "\n"))
        }
        // 远程启动命中启动前可放行风控冲突（出口撞车、跨设备重叠在线、跨国急跳、死号仓库隔离期、同仓急切等）：列出选项由用户拍板
        .confirmationDialog(model.launchRiskAsk?.prompt.title ?? "",
                            isPresented: Binding(get: { model.launchRiskAsk != nil }, set: { if !$0 { model.launchRiskAsk = nil } }),
                            titleVisibility: .visible, presenting: model.launchRiskAsk) { ask in
            ForEach(ask.prompt.choices) { c in
                Button(c.label) { model.answerLaunchRisk(ask, grant: c.grant) }
            }
            Button("不启动", role: .cancel) { model.answerLaunchRisk(ask, grant: nil) }
        } message: { ask in
            Text([ask.prompt.text, ask.prompt.how].filter { !$0.isEmpty }.joined(separator: "\n"))
        }
        // 一起恢复默认别名：有账号在几个 Team 里都有别名时先问优先用哪个 Team 给的（和电脑上的 cca 问的一样）
        .confirmationDialog(Texts.aliasTeamsTitle,
                            isPresented: Binding(get: { model.aliasResetAsk != nil }, set: { if !$0 { model.aliasResetAsk = nil } }),
                            titleVisibility: .visible, presenting: model.aliasResetAsk) { ask in
            ForEach(ask.teams) { t in
                Button(Texts.aliasTeamOption(t)) {
                    model.aliasResetAsk = nil
                    model.manage(.teamAliasAll(team: t.id, scope: nil), on: ask.peer)
                }
            }
            Button("取消", role: .cancel) { model.aliasResetAsk = nil }
        } message: { ask in
            Text(ask.message)
        }
        // 新手教程、更新了什么：设置开着时从设置那一页上弹（SettingsView），这里不弹
        .sheet(item: Binding(get: { model.showSettings ? nil : model.guide.sheet }, set: { if $0 == nil { model.guide.dismissSheet() } })) { _ in
            GuideSheet()
        }
        // 第一次进来是新手教程，更新以后是更新了什么：等底下那几页出来、上面别的弹层都关了、没在看终端，再等一会儿（弹层收起来的动画）
        .task(id: guideReady) {
            guard guideReady else { return }
            try? await Task.sleep(for: .milliseconds(700))
            guard !Task.isCancelled, guideReady else { return }
            model.guide.startIfNeeded()
        }
        .onChange(of: model.viewedTerminalMark) { _, v in viewedTerminal = v }
        // 打开以后头一次到前台：上次被系统关掉以前正看着的终端照样接上（只这一次；记着的换成现在的）
        .onChange(of: phase, initial: true) { _, p in
            guard p == .active else { return }
            let saved = viewedTerminal
            viewedTerminal = model.viewedTerminalMark
            model.restore(saved)
        }
        .environment(\.sheetZoom, zoom)
    }

    /// 「远程会话」那一页：iPad 横着够宽时左边列表、右边几个终端
    private var sessions: some View {
        Group {
            if wide {
                SessionsSplit()
            } else {
                NavigationStack {
                    SessionsView()
                        .modifier(TerminalDestination(tab: .sessions))
                        .demoSubtitle()
                }
            }
        }
        .tabPage(.sessions)
    }

    /// 这一页（sheet）是从哪个按钮弹出来的；记着的是别的页的不算
    private func source(_ sheet: SheetSource.Sheet) -> SheetSource? {
        model.sheetSource?.sheet == sheet ? model.sheetSource : nil
    }

    /// 这一页关了：清掉记着的按钮（下次从别处打开的照默认的滑上来）
    private func closed(_ sheet: SheetSource.Sheet) {
        if model.sheetSource?.sheet == sheet { model.sheetSource = nil }
    }

    /// 能自己弹新手教程、更新了什么了：底下那几页出来了，没有配对、设置、新建会话那几页，没在看终端（点了通知进来的先看会话）
    private var guideReady: Bool {
        !model.peers.isEmpty && model.pairing == nil && !model.showSettings && model.launchFor == nil && model.reorderFor == nil
            && model.browserPickFor == nil && model.aliasResetAsk == nil && model.launchRiskAsk == nil && model.boardFor == nil && model.routeFor == nil
            && model.shareFor == nil && model.scheduleDraft == nil && model.scheduleRunFor == nil && !model.viewingTerminal
    }
}

private extension View {
    /// 底下的一页（导航的外面）：底下浮着的提示放在这一层（ToastOverlay：推进去的账号页、终端上也在），这一页工具栏上的配对、设置
    /// 照它区分（PageToolbar）
    func tabPage(_ tab: AppTab) -> some View {
        toastOverlay(tab).environment(\.pageTab, tab)
    }
}

/// 几页都推得进去的：一个账号（focus：打开时滚到哪一节）、一台电脑的账号风控、一台电脑上所有账号的浏览器
private struct PageDestinations: ViewModifier {
    var focus: AccountDetailView.Focus?

    func body(content: Content) -> some View {
        content
            .navigationDestination(for: AccountRef.self) { AccountDetailView(ref: $0, focus: focus).demoSubtitle() }
            .navigationDestination(for: RiskRef.self) { RiskView(ref: $0).demoSubtitle() }
            .navigationDestination(for: BrowsersRef.self) { BrowsersView(ref: $0).demoSubtitle() }
    }
}

/// 显示着的终端推在哪一页的导航里：从哪一页接入的就在哪一页（返回时回到那里，终端断开：AppModel.leaveTerminal）。点了通知换成另一个
/// 会话的终端时整页换掉（id：终端的视图跟着各自的 TerminalSession）。iPad 分栏时不推：终端在「远程会话」右边的格子里
private struct TerminalDestination: ViewModifier {
    @Environment(AppModel.self) private var model
    let tab: AppTab

    func body(content: Content) -> some View {
        content.navigationDestination(item: Binding(get: { !model.wide && model.terminalTab == tab ? model.terminal : nil },
                                                     set: { if $0 == nil, model.terminalTab == tab { model.leaveTerminal() } })) { t in
            TerminalScreen(session: t).id(t.id)
        }
    }
}

/// 还没配对过：Logo、一句话说这是做什么的、扫码配对；也可以先看看演示
struct WelcomeView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.sheetZoom) private var zoom
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        ScrollView {
            VStack(spacing: 28) {
                Spacer(minLength: 40)
                BrandMark(size: 76)
                VStack(spacing: 10) {
                    Text("在手机上继续使用电脑上的会话").font(.title2.weight(.semibold)).multilineTextAlignment(.center)
                    Text("在这里查看和操作电脑上用 cca 启动的会话（Claude Code、Codex、Antigravity）。内容端到端加密，中转服务器无法查看。")
                        .font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Card("先和电脑配对", systemImage: "qrcode.viewfinder") {
                    VStack(alignment: .leading, spacing: 8) {
                        step(1, "在 Mac 上打开 cca App 的「远程会话」，点「和手机配对…」（或在终端运行 cca remote pair --web）")
                        step(2, "点下方的「扫码配对」，扫描电脑上的二维码")
                        step(3, "电脑上的会话就会显示在这里")
                    }
                    Button {
                        model.sheetSource = .pairing(nil)
                        model.startPairing()
                    } label: {
                        Label("扫码配对", systemImage: "qrcode.viewfinder").frame(maxWidth: .infinity)
                    }
                    .glassButton(prominent: true)
                    .controlSize(.large)
                    .zoomSource(.pairing(nil), in: zoom)
                    .padding(.top, 4)
                }
                Text(Texts.sharedScanHint)
                    .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                if model.isDemo {
                    Text("演示模式").font(.footnote).foregroundStyle(.secondary)
                } else {
                    Button("没有电脑？先看看演示") { model.enterDemo() }
                        .font(.callout)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 30)
            .pageColumn()
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    model.sheetSource = .settings(nil)
                    model.showSettings = true
                } label: {
                    Image(systemName: "gearshape")
                }
                .accessibilityLabel("设置")
            }
            .zoomSource(.settings(nil), in: zoom)
        }
    }

    private func step(_ n: Int, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text("\(n)").font(.callout.weight(.semibold).monospacedDigit()).foregroundStyle(.secondary).frame(width: 16 * size.scale(.callout))
            Text(text).font(.callout).fixedSize(horizontal: false, vertical: true)
        }
    }
}
