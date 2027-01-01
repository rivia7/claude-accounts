import CcaRemoteKit
import SwiftUI

/// iOS 上的 cca：接入电脑上开着的远程会话（docs/dev/ios.md）。
/// 启动参数（截图、界面测试用，ios/test.sh）：`-demo` 进演示模式；
/// `-screen list|accounts|account|stats|cost|cost-sessions|cost-sessions-usd|review-map|account-cost|sharing|terminal|terminal-full|terminal-keys|pair|settings|launch|launch-pick|launch-project|launch-projects|sort|tutorial|whatsnew|toast|reorder|manage-ask|list-manage|deck|deck-full|deck-keys|widgets|widgets-more|account-fp|account-actual|swarm-board|swarm-route|share|share-control|share-link|shared-only|shared-ask` 直接打开那一页
/// （演示模式里；list 是远程会话，accounts 是总览，account 是总览里第一个账号的那一页，account-cost 是从折合金额页点进去的那一页，
/// account-fp 是同一页滚到「模型检测」，account-actual 是滚到「实际模型」（Gemini 的账号才有这一节），
/// cost-sessions 是折合金额页上点进去的「会话与评审」、展开一个，cost-sessions-usd 是同一页按金额排，review-map 是同一页的「评审导图」、展开一个评审；
/// 总览另带 `-tool 工具`、`-plan 套餐`、`-team outside|team:名字`、`-layout compact`：看哪个工具的、只看哪种套餐、按 Team 筛、紧凑的样子；`-account 第几个` 是哪个账号；折合金额带 `-days` 是按天看；
/// tutorial 是新手教程（`-step 第几步`，从 0 数），whatsnew 是更新说明，toast 是会话列表底下浮着一句提示；`-tips off` 把提示卡片都关掉；
/// 远程管理的 reorder（调整顺序，看 `-tool`）、manage-ask（重置额度前问的）、list-manage（关掉了「远程会话」以后的会话列表）；
/// 多账号协作的 swarm-board（演示的那次协作的看板，展开另存了全文的那一条）、swarm-route（判别器的偏好表，在改「只读代码」那一类）；
/// 会话共享的 share（「共享会话」那一页，挑了 Team 里的一台）、share-control（让它操作：电脑上的 cca 先问的那一句）、share-link（给 Team 外面的人
/// 开好了链接）、shared-only（没配对过电脑，只有别人共享来的会话）、shared-ask（点了别人给的链接，先问一句）；
/// deck 是接入两个会话（iPad 上是「远程会话」右边的两格；正在用的是后接入的只看的那一格，不弹键盘；iPhone 上只留后接入的那一个）；
/// terminal-full、deck-full 是 terminal、deck 再全屏显示；terminal-keys 是 terminal 再收起键盘（按键条留在终端下面、多一个回车），
/// deck-keys 是 deck 换到能打字的那一格（按键条在几格下面）；带 `-keysPinned NO` 是「一直显示按键条」关着的样子（那一排贴在键盘上）；
/// widgets、widgets-more 是照小组件的尺寸画的几个小组件（GlanceGallery，只在调试版里））。
/// 截图、界面测试（`-test-…`，TestDriver）时不自己弹新手教程、更新了什么
@main
struct CcaApp: App {
    /// 推送令牌经它来（Pusher）
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @State private var model: AppModel
    @Environment(\.scenePhase) private var phase

    init() {
        let args = ProcessInfo.processInfo.arguments
        let model = AppModel(demo: args.contains("-demo"))
        if args.contains("-screen") || args.contains(where: { $0.hasPrefix("-test-") }) {
            model.guide.automatic = false
            // 截图、界面测试时不照上次的接（-test-restore 测的就是它，-test-open 测先点了链接的不接）
            model.restorable = args.contains("-test-restore") || args.contains("-test-open")
        }
        _model = State(initialValue: model)
        Notifier.start(model)
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
                .preferredColorScheme(model.appearance.scheme)
                .onOpenURL { model.open($0) }
                #if DEBUG
                .overlay {
                    if let g = model.glanceGallery { GlanceGallery(page: g).environment(model) }
                }
                #endif
                .task {
                    #if DEBUG
                    TestDriver.prepare()
                    #endif
                    Pusher.shared.start(model)
                    await Self.openScreen(model)
                    #if DEBUG
                    await TestDriver.run(model)
                    #endif
                }
        }
        .onChange(of: phase) { _, p in
            switch p {
            case .active: model.becameActive()
            case .background: model.wentBackground()
            default: break
            }
        }
        // 接着键盘时的快捷键（iPad 的菜单栏里、按住 ⌘ 时列出来）：照 Mac App 的菜单——⌘R 刷新（手机上是重新取一次放上来的，和下拉一样）、
        // 外观、⇧⌘] / ⇧⌘[ 换远程会话、⌘⏎ 全屏显示、⇧⌘/ 新手教程、⌘, 设置；另有 ⌘1～⌘5 换页（照底下那几页的先后）。终端接着键盘时带 ⌘ 的按键
        // SwiftTerm 不收（pressesBegan 里跳过），照样到这里
        .commands {
            CommandGroup(replacing: .appSettings) {
                Button("设置…") { model.showSettings = true }
                    .keyboardShortcut(",", modifiers: .command)
            }
            CommandGroup(after: .toolbar) {
                Button("刷新") { model.refresh() }
                    .keyboardShortcut("r", modifiers: .command)
                    .disabled(!model.started)
                Picker("外观", selection: Binding(get: { model.appearance }, set: { model.appearance = $0 })) {
                    ForEach(AppearanceMode.allCases) { m in
                        Text(m.title).tag(m)
                    }
                }
                Divider()
                // iPad 分栏时在右边显示着的几个终端之间换（只接着显示着的那几个：iPhone 上没得换）
                Button("下一个远程会话") { model.cycleTerminals(by: 1) }
                    .keyboardShortcut("]", modifiers: [.command, .shift])
                    .disabled(!model.canCycleTerminals)
                Button("上一个远程会话") { model.cycleTerminals(by: -1) }
                    .keyboardShortcut("[", modifiers: [.command, .shift])
                    .disabled(!model.canCycleTerminals)
                // 看着终端时（iPhone 上那一页、iPad 分栏右边有终端）全屏显示 / 退出全屏，和 Mac App 的同一项
                Button(model.terminalFullScreenShown ? "退出全屏显示" : "全屏显示远程会话") { model.toggleTerminalFullScreen() }
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(!model.viewingTerminal)
                Divider()
                ForEach(Array(Self.pages.enumerated()), id: \.offset) { i, page in
                    Button(page.title) { model.tab = page.tab }
                        .keyboardShortcut(KeyEquivalent(Character(String(i + 1))), modifiers: .command)
                        .disabled(model.peers.isEmpty)
                }
            }
            CommandGroup(replacing: .help) {
                Button("新手教程") { model.guide.openTutorial() }
                    .keyboardShortcut("/", modifiers: [.command, .shift])
                Button("更新说明") { model.guide.openWhatsNew() }
                Button("重新显示提示卡片") { model.guide.resetTips() }
            }
        }
    }

    /// ⌘1～⌘5 换到的那几页（和底下那一排、Mac App 侧栏的先后一样）
    private static let pages: [(tab: AppTab, title: String)] = [
        (.overview, "总览"), (.stats, "用量统计"), (.cost, "折合金额"), (.sessions, "远程会话"), (.sharing, "共享与同步"),
    ]

    /// `-screen 名字`：截图用，直接打开某一页（只在演示模式里）
    @MainActor
    private static func openScreen(_ model: AppModel) async {
        let args = ProcessInfo.processInfo.arguments
        guard model.isDemo, let i = args.firstIndex(of: "-screen"), i + 1 < args.count else { return }
        // 等列表查回来：定时查的那一次正在查时 fetch 马上就回（App 起得慢的时候常这样），接着往下的就没有会话可接（deck 截出来是空的）
        for _ in 0..<50 where model.fetchedAt == nil {
            await model.fetch()
            if model.fetchedAt == nil { try? await Task.sleep(for: .milliseconds(100)) }
        }
        let screen = args[i + 1]
        model.tab = Self.tab(screen)
        // 总览看哪个工具、只看哪种套餐（-tool codex、-plan Pro）：没写的照默认（Claude、全部套餐）；折合金额按周还是按天（-days）：
        // 上次截图记下的不算
        func value(_ flag: String) -> String? {
            args.firstIndex(of: flag).flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
        }
        model.accountTool = value("-tool") ?? "claude"
        model.accountPlan = value("-plan") ?? ""
        // 按 Team 筛（-team outside、-team team:示例 Team）：没写的是全部账号
        model.accountTeam = AccountShelf.TeamPick(stored: value("-team") ?? "")
        // 总览紧凑的样子（-layout compact）：没写的是卡片
        model.accountLayout = value("-layout").flatMap(AccountLayout.init(rawValue:)) ?? .cards
        model.costDays = args.contains("-days")
        // 「远程会话」页看会话（定时任务的几张自己换过去）
        model.remoteMode = .sessions
        // 折合金额看哪台设备（-scope d:设备编号，演示数据的编号在 DemoAccounts）：没写的是所有设备
        model.costScope = value("-scope").flatMap(CostScope.init(rawValue:)) ?? .all
        // 提示卡片都关掉（像点过「知道了」；演示模式只记在内存里）
        if value("-tips") == "off" {
            for t in TipCard.ID.allCases { model.guide.dismiss(t) }
        }
        switch screen {
        case "account", "account-cost", "account-fp", "account-actual":
            // -account 第几个（从 0 数，各台电脑的账号接着数）：默认第一个
            let all = model.peers.flatMap { p in (model.status(p)?.accounts ?? []).map { AccountRef(pid: p.pid, id: $0.id) } }
            let n = args.firstIndex(of: "-account").flatMap { $0 + 1 < args.count ? Int(args[$0 + 1]) : nil } ?? 0
            if all.indices.contains(n) {
                if screen == "account-cost" { model.costPath = NavigationPath([all[n]]) } else { model.accountPath = NavigationPath([all[n]]) }
                model.accountScrollTo = screen == "account-fp" ? .fingerprint : screen == "account-actual" ? .actual : nil
            }
        case "cost-sessions":
            // 折合金额页上点进去的「会话与评审」，展开一个（按时间排、看用量：别的几张截过以后记着的是按金额、导图）
            model.sessionsMode = .usage
            model.costSessionOrder = .time
            model.costPath = NavigationPath([CostPage.sessions])
            model.costSessionsOpenOne = true
        case "cost-sessions-usd":
            // 同一页按金额排
            model.sessionsMode = .usage
            model.costSessionOrder = .usd
            model.costPath = NavigationPath([CostPage.sessions])
        case "review-map", "review-guide":
            // 同一页的「评审导图」，展开头一个评审；「并行评审怎么用」照没点过的（有评过的会话：收着），review-guide 是点开了的样子
            model.sessionsMode = .map
            model.reviewGuideOpen = screen == "review-guide" ? true : nil
            model.costPath = NavigationPath([CostPage.sessions])
            model.costSessionsOpenOne = true
        case "terminal-review":
            // 并行评审有意见等着定的那个 Codex 会话（演示的 DemoReview）：终端上面那一排「交给 ChatGPT」「不交」
            if let p = model.peers.first(where: { model.listing($0)?.sessions.contains { $0.info.review != nil } == true }),
               let s = model.listing(p)?.sessions.first(where: { $0.info.review != nil }) {
                model.attach(s, on: p, readOnly: false)
            }
        case "terminal", "terminal-full", "terminal-keys":
            if let p = model.peers.first, let s = model.listing(p)?.sessions.first { model.attach(s, on: p, readOnly: false) }
            if screen == "terminal-full" { model.setTerminalFullScreen(true) }
            if screen == "terminal-keys" {
                // 等键盘弹出来（iPhone 上一打开就弹）再收起：按键条留在终端下面（「一直显示按键条」），这时多一个回车
                try? await Task.sleep(for: .seconds(2))
                model.terminal?.hideKeyboard()
            }
        case "launch", "launch-pick", "launch-project", "launch-projects":
            // 新建会话：头一台有启动器的电脑。launch-pick 是从它的 ChatGPT 账号那一页点进来的（能用的模板只有一个，先选上了）：多出「用哪个账号」、
            // 「并行评审」的开关、开场白。launch-project 是选了一个没写文件夹的模板（多出「在哪个项目里启动」），launch-projects 是点进去的「选择项目」
            if let p = model.peers.first(where: { model.launcher($0) != nil }) {
                let a = screen == "launch-pick" ? model.status(p)?.accounts.first { $0.tool == "codex" } : nil
                let t = screen.hasPrefix("launch-project") ? model.launcher(p)?.info.templates.first { $0.pick } : nil
                model.launchFor = LaunchTarget(peer: p, account: a?.id, template: t?.id, choosing: screen == "launch-projects")
            }
        case "schedule", "schedule-task", "schedule-new", "schedule-run":
            // 「远程会话」页的「定时任务」：列表；schedule-task 是改头一个任务，schedule-new 是照推荐的第一个加，schedule-run 是改了文件等着定的那一次的详情
            model.remoteMode = .schedule
            for _ in 0..<50 where model.scheduleShelves.first(where: { $0.loaded }) == nil { try? await Task.sleep(for: .milliseconds(100)) }
            guard let s = model.scheduleShelves.first(where: { $0.loaded }) else { break }
            switch screen {
            case "schedule-task": if let t = s.tasks.first { model.editScheduleTask(t.item, on: t.peer) }
            case "schedule-new": if let p = s.presets.first { model.newScheduleTask(p, on: s.peer) }
            case "schedule-run": if let r = s.runs.first(where: { $0.item.decide }) { model.openScheduleRun(r.item, on: r.peer) }
            default: break
            }
        case "sort":
            // 会话列表在「排序」
            model.sortingSessions = true
        case "pair": model.startPairing()
        case "settings": model.showSettings = true
        case "tutorial": model.guide.openTutorial(at: value("-step").flatMap(Int.init) ?? 0)
        case "whatsnew": model.guide.openWhatsNew()
        case "toast":
            // 结束会话没成的那一句（Mac App 的提示条）
            if let p = model.peers.first, let s = model.listing(p)?.sessions.first {
                model.showToast("没能结束「\(Texts.sessionName(s))」：电脑没有响应，请稍后再试", .warning)
            }
        case "reorder":
            // 远程管理：调整头一台能管理的电脑上这个工具（-tool）的账号的顺序
            if let p = model.peers.first(where: { model.manageable($0) }) {
                model.reorderFor = ReorderTarget(peer: p, tool: model.accountTool)
            }
        case "browser-pick":
            // 远程管理：给头一台能管理的电脑上头一个能指定的账号的浏览器选机型和系统
            if let p = model.peers.first(where: { model.manageable($0) }), let a = model.status(p)?.accounts.first(where: { $0.browser?.pick != nil }) {
                model.accountPath = NavigationPath([AccountRef(pid: p.pid, id: a.id)])
                model.browserPickFor = BrowserPickTarget(peer: p, account: a.id)
            }
        case "browsers":
            // 远程管理：头一台能管理的电脑上所有账号的浏览器（「共享与同步」页上那台电脑的那一行推进来的那一页）
            if let p = model.peers.first(where: { model.canOpenBrowsers($0) }) { model.openBrowsers(on: p) }
        case "risk":
            // 头一台能管理的电脑的「账号风控」（总览那台电脑名字下面那一行推进来的那一页）：默认只有 Claude 开着检测
            if let p = model.peers.first(where: { model.manageable($0) && model.hasRiskCheck($0) }) { model.openRisk(on: p, .check) }
        case "safeguard":
            // 那一页切换到「SafeGuard」：头一台放上来触发次数的电脑的
            if let p = model.peers.first(where: { model.hasSafeguard($0) }) { model.openRisk(on: p, .safeguard) }
        case "cemetery":
            // 那一页切换到「Claude 墓碑」：头一台有 Claude 账号的电脑的。按来源分（-axis source）、只看一组（-group max）、滚到哪一节
            // （-scroll compare、tombs、end）
            if let p = model.peers.first(where: { model.hasCemetery($0) }) {
                model.openRisk(on: p, .cemetery)
                if let axis = value("-axis").flatMap(HostCemetery.Axis.init(rawValue:)) { model.cemeteryAxis = axis }
                model.cemeteryGroupID = value("-group")
                model.cemeteryScroll = value("-scroll")
            }
        case "manage-ask":
            // 远程管理：重置额度前电脑上的 cca 问的那几句（头一台能管理的电脑上还能重置的 ChatGPT 账号，在它的账号页上问）
            if let p = model.peers.first(where: { model.manageable($0) }),
               let a = model.status(p)?.accounts.first(where: { $0.tool == "codex" && ($0.usage?.resetCredits?.availableCount ?? 0) > 0 }) {
                model.tab = .overview
                model.accountPath = NavigationPath([AccountRef(pid: p.pid, id: a.id)])
                model.manage(.reset(account: a.id, granted: false), on: p)
            }
        case "alias-teams":
            // 远程管理：一起恢复默认别名，先问优先用哪个 Team 给的（头一台能管理的电脑上有账号在几个 Team 里都有别名）
            if let p = model.peers.first(where: { model.manageable($0) }) { model.resetAllAliases(on: p) }
        case "alias-ask":
            // 远程管理：选了 Team（「书房组」）以后，电脑上的 cca 列出的要改的那张单子：照它问，点了「改回」才改
            if let p = model.peers.first(where: { model.manageable($0) }),
               let t = model.status(p)?.accounts.first(where: { $0.teamAliases.count >= 2 })?.teamAliases.last {
                model.manage(.teamAliasAll(team: t.id, scope: nil), on: p)
            }
        case "deck", "deck-full", "deck-keys":
            // iPad 分栏：右边并排显示两个终端（演示里能接入的头两个会话；iPhone 上是推进去的整页终端，接着的只有后接入的那一个）
            model.deckCells = 2
            var n = 0
            for p in model.peers {
                for s in model.listing(p)?.sessions ?? [] where s.attachable && n < 2 {
                    model.attach(s, on: p, readOnly: false)
                    n += 1
                }
            }
            // 全屏照人点的那样：两格先显示出来再全屏（和接入放在同一下里时，机器很忙的时候分栏收起左边那一栏会停在半截，截出来几格偏在右边）
            if screen == "deck-full" {
                try? await Task.sleep(for: .seconds(1))
                model.setTerminalFullScreen(true)
            }
            // 换到能打字的那一格（先接入的）、收起键盘：按键条在几格下面（iPad 上没接实体键盘时本来就不弹键盘，按键条照样在）
            if screen == "deck-keys", let t = model.terminals.first(where: { !$0.readOnly }) {
                model.focus(t)
                try? await Task.sleep(for: .seconds(1))
                t.hideKeyboard()
            }
        #if DEBUG
        case "widgets", "widgets-more":
            model.glanceGallery = screen == "widgets" ? 0 : 1
        #endif
        case "swarm-board":
            // 演示的那次协作（头一台能管理的电脑上的领队）的看板，展开另存了全文的那一条
            if let p = model.peers.first(where: { model.manageable($0) }),
               let s = model.listing(p)?.sessions.first(where: { model.canOpenBoard($0, on: p) }) {
                model.openBoard(s, on: p)
                for _ in 0..<30 where model.boardFor?.board == nil { try? await Task.sleep(for: .milliseconds(100)) }
                if let page = model.boardFor, let e = page.board?.entries.first(where: \.full) { model.toggleBoardEntry(page, e) }
            }
        case "swarm-route":
            // 判别器的偏好表（头一台能管理的电脑上的），在改「只读代码」那一类
            if let p = model.peers.first(where: { model.canOpenRoute($0) }) {
                model.openRoute(on: p)
                for _ in 0..<30 where model.routeFor?.route == nil { try? await Task.sleep(for: .milliseconds(100)) }
                if let page = model.routeFor, let k = page.route?.kind("review") {
                    page.edit(k)
                    if let c = page.route?.choices.first(where: { $0.spec == "codex:gpt-6.2-sol" }) { page.add(c) }
                }
            }
        case "share", "share-control", "share-link":
            // 演示的头一个能共享的会话（「部署排查」）：等设备要到了挑第一台；share-control 再请电脑让它操作（停在问的那一句），share-link 是开好了链接
            if let p = model.peers.first(where: { model.manageable($0) }),
               let s = model.listing(p)?.sessions.first(where: { model.canOpenShare($0, on: p) }) {
                model.openShare(s, on: p)
                for _ in 0..<30 where model.shareFor?.members == nil { try? await Task.sleep(for: .milliseconds(100)) }
                guard let page = model.shareFor, let m = page.members?.first else { break }
                if screen == "share-link" {
                    page.outside = true
                    model.makeShareLink(page)
                    for _ in 0..<60 where page.ask == nil { try? await Task.sleep(for: .milliseconds(100)) }
                    if let ask = page.ask { model.answerShare(page, ask, yes: true) }
                } else {
                    page.choose(m, true)
                    if screen == "share-control" {
                        page.control = true
                        model.share(page)
                    }
                }
            }
        case "shared-only":
            // 没配对过电脑的手机，别人共享来一个会话：演示的两台电脑取消配对
            for p in model.peers { model.unpair(p) }
            try? await Task.sleep(for: .milliseconds(300))
            model.dismissToast()
        case "shared-ask":
            // 点了别人给的共享链接（系统相机扫的、聊天里点的）：先问一句再打开
            if let p = model.shares.first, let u = URL(string: DemoShares.url(p)) { model.open(u) }
        case "list-manage":
            // 远程管理：请头一台能管理的电脑关掉「远程会话」：底下说做好了，那台电脑一组里多一行「打开远程会话」
            if let p = model.peers.first(where: { model.manageable($0) }) {
                model.manage(.remote(on: false), on: p)
                try? await Task.sleep(for: .milliseconds(1200))
                await model.fetch()
            }
        default: break
        }
        // 这一屏上另外浮出一句提示（-toast）：看它浮在哪（终端下面一直显示着的按键条上面、设置那一页上面……，ToastOverlay）
        if args.contains("-toast") {
            model.showToast("别名已修改：登录、资料和端口都不变", .success)
        }
        #if DEBUG
        // 往下滚几点再截（-down 900）：长的一页的下半截
        if let n = value("-down").flatMap(Double.init) { await TestDriver.scroll(down: n) }
        #endif
    }

    /// 截图的那一页在底下哪一页里
    private static func tab(_ screen: String) -> AppTab {
        switch screen {
        case "accounts", "account", "account-fp", "account-actual", "browser-pick", "risk", "safeguard", "cemetery", "manage-ask", "alias-teams", "alias-ask": return .overview
        case "stats": return .stats
        case "cost", "cost-sessions", "cost-sessions-usd", "review-map", "review-guide", "account-cost": return .cost
        case "sharing", "browsers": return .sharing
        default: return .sessions
        }
    }
}
