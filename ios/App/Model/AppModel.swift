import CcaRemoteKit
import Observation
import SwiftUI
import WidgetKit

/// 外观：跟随系统、浅色、深色（和 Mac App 一样三种）
enum AppearanceMode: String, CaseIterable, Identifiable {
    case system, light, dark

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return "跟随系统"
        case .light: return "浅色"
        case .dark: return "深色"
        }
    }

    var scheme: ColorScheme? {
        switch self {
        case .system: return nil
        case .light: return .light
        case .dark: return .dark
        }
    }
}

/// 底下的几页（和 Mac App 侧栏的先后、叫法一样）：总览（各台电脑上的账号，一个账号一张卡片）、用量统计、折合金额、
/// 远程会话（可以接入的会话）、共享与同步（这些电脑所在的 Team）。总览以前叫「账号」，记着的还是原来的那个值
enum AppTab: String {
    case overview = "accounts"
    case stats, cost, sessions, sharing
}

/// 配对的那一页现在到哪了
enum PairPhase: Equatable {
    /// 扫码或者粘贴
    case choosing
    /// 经链接打开的（系统相机扫的、点的链接）：先问一句
    case confirm(PairInvite)
    case working(PairInvite, PairStep)
    case done(Peer)
    case failed(PairInvite?, String)

    static func == (a: PairPhase, b: PairPhase) -> Bool {
        switch (a, b) {
        case (.choosing, .choosing): return true
        case let (.confirm(x), .confirm(y)): return x == y
        case let (.working(x, s), .working(y, t)): return x == y && s == t
        case let (.done(x), .done(y)): return x == y
        case let (.failed(x, m), .failed(y, n)): return x == y && m == n
        default: return false
        }
    }
}

/// 「新建会话」那一页在哪台电脑上起；account：先选上的账号（账号页里点的「新建会话」：那个账号的编号，只列用得了它的模板）；template：先选上的模板的编号，
/// choosing：直接打开「选择项目」那一页（这两样截图用：ios/test.sh 的 launch-project、launch-projects）
struct LaunchTarget: Identifiable, Equatable {
    let peer: Peer
    var account: String?
    var template: String?
    var choosing = false

    var id: String { peer.pid + "|" + (account ?? "") }
}

/// 弹出来的设置、配对、新建会话是点哪个按钮弹出来的：那一页从这个按钮放大出来，关的时候缩回去（RootView）。工具栏上的配对、设置
/// 几页各有一份（带着是哪一页，欢迎页的是 nil），新建会话是哪台电脑的那一行（配对的 pid）
enum SheetSource: Hashable {
    case settings(AppTab?)
    case pairing(AppTab?)
    case launch(String)

    /// 哪一页
    enum Sheet { case settings, pairing, launch }

    var sheet: Sheet {
        switch self {
        case .settings: return .settings
        case .pairing: return .pairing
        case .launch: return .launch
        }
    }
}

/// 电脑上的 cca 要先问的（远程管理的重置额度：会用掉一次重置机会；一起恢复默认别名：要改的那张单子；删除 Team 不再分配的账号：和 cca rm
/// 一样）：它问的几句原样在手机上问，同意了带上同意再请一次
struct ManageAsk: Identifiable {
    let id = UUID()
    let peer: Peer
    /// 同意了要发的那一样（重置额度、删除账号、恢复浏览器的资料：granted 是 true 的；恢复默认别名：带着那张单子的编号）
    let op: ManageOp
    let title: String
    let question: String
    let detail: String
    /// 同意的那个按钮怎么写、是不是红的（重置额度用掉的机会回不来，删了的账号要重新登录）
    var confirm = "重置"
    var destructive = true
}

/// 「会话与评审」里以前的一个会话，要续接它（用量的一行、评审导图的一张卡片）
struct PastSession {
    let peer: Peer
    let tool: String
    let resume: HostResume
    /// 内容简介、在哪个目录：刚打开的终端上先写着，接上以后照电脑说的
    let topic: String?
    let dir: String?
}

/// 远程启动、续接会话命中启动前可放行风控冲突（LAUNCHED 的 `risk_confirm`）：在手机上原样弹出选项，点了其中一个带上它的 `grant` 再请一次
struct LaunchRiskAsk: Identifiable {
    /// 请电脑做的：照模板起一个新的（dir：选的项目，模板写了文件夹的是 nil），或者续接以前的一个（account：换成的账号，nil 是它原来的）
    enum What {
        case template(LaunchTemplate, account: LaunchAccount?, dir: String?, line: String?)
        case session(PastSession, account: AccountStatus?)
    }

    let id = UUID()
    let peer: Peer
    let what: What
    /// 打开了并行评审（确认以后照样带上）
    let review: Bool
    let prompt: LaunchRiskPrompt
}

/// 一起恢复默认别名之前问优先用哪个 Team 给的（有账号在几个 Team 里都有别名：和电脑上的 cca 问的一样，alias.team_all）
struct AliasResetAsk: Identifiable {
    let id = UUID()
    let peer: Peer
    /// 这些账号在的 Team（先出现的在前）
    let teams: [AliasResetTeam]
    /// 有几个账号、是哪几个在几个 Team 里都有别名
    let message: String
}

/// 一个 Team：按配对算的编号（AccountTeamAlias.id）、名字、给了其中几个（在几个 Team 里都有别名的那几个账号里）
struct AliasResetTeam: Identifiable {
    let id: String
    let name: String
    var count: Int
}

/// 「调整顺序」那一页开着的：哪台电脑上哪个工具的账号
struct ReorderTarget: Identifiable, Equatable {
    let peer: Peer
    let tool: String

    var id: String { peer.pid + "|" + tool }
}

/// 「机型和系统」那一页是给哪台电脑上的哪个账号的浏览器选（账号页「浏览器」一节的「更多」里打开；BrowserPickSheet）
struct BrowserPickTarget: Identifiable, Equatable {
    let peer: Peer
    /// 账号的编号（AccountStatus.id）
    let account: String

    var id: String { peer.pid + "|" + account }
}

/// 「Claude 墓碑」页上标的一项：哪台电脑上的哪个账号（那一页上的编号）的套餐、来源、属于哪个 Team（Mac App 的 CemeteryMark；AppModel.markCemetery）
struct CemeteryMark: Hashable {
    let pid: String
    let account: String
    let item: HostCemetery.MarkItem
}

/// 标成了什么（空的是清掉标记），电脑标好了没有
struct CemeteryMarked: Equatable {
    var value: String
    /// 电脑标好的时候；nil 是还排着队、正在请
    var done: Double?
}

/// 浮在底下的一句提示（Mac App 的 Toast）：几秒后自己消失，读屏念出来（AppModel.showToast）
struct Toast: Identifiable, Equatable {
    enum Style: Equatable { case info, success, warning }
    let id = UUID()
    var text: String
    var style: Style

    /// 停多久再自己消失：照字数，每 8 个字 1 秒，至少 5 秒（两行以内的都是）、最多 15 秒（换了评审账号的那一句，一百三四十个字）
    var stay: Duration { .seconds(min(15, max(5, Double(text.count) / 8))) }
}

/// App 的状态：配对过的电脑、它们上面的会话、配对、开着的终端。界面只读它、调它的方法
@MainActor
@Observable
final class AppModel {
    static let refreshEvery: TimeInterval = 15   // 和 Mac App 的「远程会话」一页一样（服务器给每台设备限了流）

    private(set) var backend: Backend
    private(set) var peers: [Peer] = []
    /// 别人只共享给这台手机看的会话（一个会话一项，Peer.share）：不算配对的电脑，列在「远程会话」的「共享给你的」里；到点、对方停了就没有了
    private(set) var shares: [Peer] = []
    private(set) var listings: [String: PeerListing] = [:]
    private(set) var loading = false
    private(set) var fetchedAt: Date?
    /// 配对的那一页（nil 是没开）
    var pairing: PairPhase?
    /// 接着的终端：就是显示着的那几个（2026-11-29 维护者定的：离开终端就断开，会话在电脑上照常运行；不在后台留着接着的终端，也就没有
    /// 「已打开的终端」那一组）。iPhone 上最多一个：推到导航里的那一页（terminal），返回、换页、点了通知换成别的会话时断开（leaveTerminal、
    /// present）；iPad 分栏时是「远程会话」右边的那几格（先后就是位置：两个是左、右，四个是左上、右上、左下、右下；最多 deckCells 个），
    /// 换下来、断开的那一格拿掉，换到别的页时都断开（tab）。切到别的 App、锁屏不算离开：照样接着（wentBackground）
    private(set) var terminals: [TerminalSession] = [] {
        didSet {
            // 「已关闭的会话也推送」关着时，服务器上登记的只推开着的这些会话：开了、关了一个跟着改（iPad 分栏里只换了位置的不算）
            if Set(oldValue.map(\.id)) != Set(terminals.map(\.id)) { Pusher.shared.openChanged() }
            syncFill()
        }
    }
    /// 显示着的那个终端（iPhone 上推到导航里的那一页；iPad 分栏时是正在用的那一格，键盘打的字进它）；nil 是没在看终端。iPhone 上看着终端时
    /// 不查列表
    private(set) var terminal: TerminalSession? {
        didSet {
            guard oldValue !== terminal else { return }
            updatePolling()
            syncFill()
        }
    }
    /// 终端是从哪一页推进去的（账号页里点了这个账号的会话的，返回时回到账号页）
    private(set) var terminalTab: AppTab = .sessions
    /// iPad、横着够宽（horizontalSizeClass 是 regular：RootView 照窗口设）：「远程会话」一页分栏，左边是会话列表，右边同时显示几个终端
    /// （terminals）；从别的页接入的终端也放到这里（和 Mac App 一样，终端都在「远程会话」那一页里），列表照样定时查
    var wide = false {
        didSet {
            guard oldValue != wide else { return }
            if wide, terminal != nil {
                // 变宽之前推在哪一页里看着的那个：放进分栏（就它一格），换到「远程会话」
                terminalTab = .sessions
                tab = .sessions
            } else if !wide {
                // 变窄：只留正在用的那一格（推进「远程会话」的导航里接着看），别的几格断开；人在别的页时一个都不留（换页时已经断开了）
                let keep = tab == .sessions ? terminal ?? terminals.first : nil
                terminalTab = .sessions
                detach(terminals.filter { $0 !== keep })
                if terminal !== keep { terminal = keep }
            }
            updatePolling()
            syncFill()
        }
    }
    /// 全屏显示终端（Mac App 的「全屏显示远程会话」，⌘⏎）：iPhone 上整页的终端收起导航栏、状态栏，右上角只留「收起键盘」「退出全屏」两个小按钮
    /// （灵动岛、刘海旁边空着的那一截放得下时放在那里，不挡终端）；iPad 分栏时收起左边的会话列表、那一排页、导航栏（状态栏留着：iPad 上
    /// 收起来顶上让出的反而更高），右边的几格铺满屏幕（右上角那一格的标题栏里多一个「退出全屏」）。只在看着终端时有（viewingTerminal）：返回、换页、断开最后一个都退出；
    /// 点了通知换成别的会话、重新接入照样全屏
    private(set) var terminalFullScreen = false {
        didSet { syncFill() }
    }
    /// 现在全屏显示着终端：界面照它收起别的
    var terminalFullScreenShown: Bool { terminalFullScreen && viewingTerminal }

    /// 全屏显示着的终端（iPhone 上那一个，iPad 分栏里的每一格）叫会话照这块屏幕排（Mac App 的 `syncRemoteFill`；PROTOCOL 9.3「全屏」）：
    /// 铺得满，不管电脑上的终端画不画得下；退出全屏、切到后台了照旧（电脑上的终端不用先打一个键就看得全）。只看的不叫
    private func syncFill() {
        let on = terminalFullScreenShown && foreground
        for t in terminals { t.fill(on) }
    }
    /// 分栏里最多同时显示几个终端（1、2、4：右上角选，记在这台手机上）
    var deckCells: Int {
        didSet {
            UserDefaults.standard.set(deckCells, forKey: "deckCells")
            fitDeck()
        }
    }
    nonisolated static let deckChoices = [1, 2, 4]
    /// 「一直显示按键条」（终端的菜单里，默认开，记在这台手机上）：按键条放在终端下面，软键盘收起来以后也在（不弹键盘也按得到方向键、
    /// Esc、Tab、回车）；关掉以后和以前一样，那一排贴在键盘上、跟着键盘出来和收起（TerminalSurface.keysPinned、PinnedKeys）
    var keysPinned: Bool {
        didSet { UserDefaults.standard.set(keysPinned, forKey: "keysPinned") }
    }
    var showSettings = false
    /// 弹出来的设置、配对、新建会话是点哪个按钮弹出来的（从它放大出来，SheetSource）：点了先记下，那一页关了清掉。别处打开的
    /// （菜单命令、链接、账号页、设置里的「和另一台电脑配对」）没有，照默认的从底下滑上来
    var sheetSource: SheetSource?
    /// 「新建会话」那一页开着的：在哪台电脑上起、先选上哪个账号（nil 是没开）
    var launchFor: LaunchTarget?
    /// 正在等哪几台电脑回话（远程启动，配对的 pid）：「新建会话」那一页关了也照样等，起来了打开它的终端（和 Mac App 一样）
    private(set) var launching: Set<String> = []
    /// 没起成的原因（配对的 pid）：「新建会话」那一页上说；那一页已经关了的在底下的提示里说（toast）
    private(set) var launchFailure: [String: String] = [:]
    /// 各台电脑上起会话时能选的项目（配对的 pid），「新建会话」里选了要选项目的模板时问的：问到的留着，下次先看着它、再问一遍（fetchProjects）
    private(set) var projects: [String: LaunchProjects] = [:]
    /// 正在问的那几台、没问到的原因（配对的 pid；上次问到的照样留着）
    private(set) var projectsAsking: Set<String> = []
    private(set) var projectsFailure: [String: String] = [:]
    /// 等着回话的那几台里，请它续接的是哪个会话（配对的 pid → HostResume.id）：那一行写「正在续接…」
    private(set) var resuming: [String: String] = [:]
    /// 正在后台结束的会话（列表里点了「结束会话」、没开着它能操作的终端的，见 end）
    private(set) var endingSessions: Set<String> = []
    /// 正在等电脑回话的改名（会话编号，见 rename）
    private(set) var renamingSessions: Set<String> = []
    /// 正在请哪几台电脑做什么（远程管理，配对的 pid → 那一样）：一台一次一样（电脑上也是一次只做一样）
    private(set) var managingOps: [String: ManageOp] = [:]
    /// 代理中转「测延迟」的结果（配对的 pid|哪一边 → 电脑上的 cca 说的那句，见 noteRelay）
    private var relayTested: [String: String] = [:]
    /// 电脑上的 cca 要先问的（重置额度、一起恢复默认别名）：弹出来问（RootView）
    var manageAsk: ManageAsk?
    /// 远程启动时电脑上的 cca 发回的启动前风控冲突确认单：弹出来问（RootView）
    var launchRiskAsk: LaunchRiskAsk?
    /// 一起恢复默认别名之前问优先用哪个 Team 的（RootView）
    var aliasResetAsk: AliasResetAsk?
    /// 「调整顺序」那一页（nil 是没开）
    var reorderFor: ReorderTarget?
    /// 「机型和系统」那一页（nil 是没开）
    var browserPickFor: BrowserPickTarget?
    /// 「看板」那一页（多账号协作的看板，nil 是没开；Swarm.swift）
    var boardFor: SwarmBoardPage?
    /// 「判别器」那一页（偏好表，nil 是没开）
    var routeFor: SwarmRoutePage?
    /// 「共享会话」那一页（nil 是没开；Share.swift）
    var shareFor: SharePage?
    /// 各台电脑的定时任务（配对的 pid；Schedule.swift）：「定时任务」看得见时向它的启动器要，要到的留着，下次先看着它。什么时候要到的、正在要的、没要到的原因
    private(set) var schedules: [String: HostSchedule] = [:]
    private var schedulesAt: [String: Date] = [:]
    private(set) var schedulesAsking: Set<String> = []
    private(set) var scheduleFailures: [String: String] = [:]
    /// 「新建定时任务」「修改定时任务」那一页、一次运行的详情那一页（nil 是没开）
    var scheduleDraft: ScheduleDraft?
    var scheduleRunFor: ScheduleRunPage?
    /// 上次进这台电脑的启动器的时候（远程启动、远程管理）：同一台手机两次进同一个启动器要隔 3 秒（launch.rs 的 JOIN_GAP），不然它回 rate
    @ObservationIgnored private var launcherJoined: [String: Date] = [:]
    nonisolated static let joinGap: TimeInterval = 3.2
    /// 浮在底下的一句提示（Mac App 窗口底下的那一条）：开满了终端接不了、关了「新建会话」那一页以后没起成、结束会话成没成、取消了配对、
    /// 重新显示了提示卡片。5 秒后自己消失（点一下也消失），出来时读屏念一遍
    private(set) var toast: Toast?
    @ObservationIgnored private var toastTask: Task<Void, Never>?
    /// 新手教程、更新了什么、提示卡片（演示模式只记在内存里）
    let guide: Guide
    /// 会话列表里会话的先后（拖动排的，CcaRemoteKit 的 SessionOrder）：记在 UserDefaults 里；演示模式的只在内存里，退出演示时丢掉
    private(set) var sessionOrder = SessionOrder()
    /// 会话列表在「排序」（List 的编辑状态：拖动右边的把手调整先后）
    var sortingSessions = false
    /// 底下选着的那一页（记着，下次打开还是它）。换到别的页时看不见的终端断开：iPad 分栏的终端都在「远程会话」页里；iPhone 上看着终端时
    /// 底下那一排收起来，接着键盘按 ⌘1～⌘5、点了通知才换得了页
    var tab: AppTab {
        didSet {
            UserDefaults.standard.set(tab.rawValue, forKey: "tab")
            if oldValue != tab, wide ? tab != .sessions : tab != terminalTab { detach(terminals) }
            syncFill()
            if oldValue != tab { followSchedules() }
        }
    }
    /// 「总览」「用量统计」「折合金额」「共享与同步」各自推进去的：账号（AccountRef）、一台电脑的账号风控（RiskRef）、一台电脑上所有账号的浏览器
    /// （BrowsersRef）、折合金额那一页的「会话与评审」（CostPage.sessions）
    var accountPath = NavigationPath()
    var statsPath = NavigationPath()
    var costPath = NavigationPath()
    var sharingPath = NavigationPath()
    /// 折合金额按天看（不然按周）：账号页的「折合金额」、折合金额页共用（Mac App 的 costGranularity），记着
    var costDays: Bool {
        didSet { UserDefaults.standard.set(costDays, forKey: "costDays") }
    }
    /// 折合金额看哪台设备（所有设备，或者其中一台：CostScope）：账号页的「折合金额」、折合金额页共用（Mac App 的 costScope），记着
    var costScope: CostScope {
        didSet { UserDefaults.standard.set(costScope.rawValue, forKey: "costScope") }
    }
    /// 「会话与评审」页看用量还是评审导图（Mac App 的 sessionsView，默认用量），记着；电脑上的 cca 都没有并行评审时只有用量（Pages.reviewsOffered）
    var sessionsMode: SessionsMode {
        didSet { UserDefaults.standard.set(sessionsMode.rawValue, forKey: "sessionsMode") }
    }
    /// 「远程会话」页看会话还是定时任务（Mac App 的 remoteView，默认会话），记着；没有一台电脑有定时任务时只有会话（remoteModeShown）
    var remoteMode: RemoteMode {
        didSet {
            UserDefaults.standard.set(remoteMode.rawValue, forKey: "remoteMode")
            sortingSessions = false
            if oldValue != remoteMode { followSchedules() }
        }
    }
    /// 「账号风控」页看哪一样（Mac App 的 riskView，默认风险检测），记着；那台电脑没有这一样时看第一样（riskModeShown）
    var riskMode: RiskMode {
        didSet { UserDefaults.standard.set(riskMode.rawValue, forKey: "riskMode") }
    }
    /// 「Claude 墓碑」页的「分组对比」按什么分、整页只看哪一组（nil 是全部账号）（Mac App 的 cemeteryAxis、cemeteryGroupID）：打开那一页时从全部的看起
    var cemeteryAxis: HostCemetery.Axis = .plan {
        didSet { if cemeteryAxis != oldValue { cemeteryGroupID = nil } }
    }
    var cemeteryGroupID: String?
    /// 在那一页上标的套餐、来源、属于哪个 Team（markCemetery）：电脑放上来新的状态以前，界面先照它显示（cemeteryMarked）；markQueue 是还没请的，照点的先后
    private var cemeteryMarks: [CemeteryMark: CemeteryMarked] = [:]
    @ObservationIgnored private var markQueue: [CemeteryMark] = []
    /// 评审导图顶上的「并行评审怎么用」点开、收起过（Mac App 的 reviewGuideOpen），记着；nil 是没点过：还没有评过的会话时展开着，有了就收起
    var reviewGuideOpen: Bool? {
        didSet { UserDefaults.standard.set(reviewGuideOpen.map { $0 ? "open" : "closed" }, forKey: "reviewGuide") }
    }
    /// 会话用量按时间还是按金额排（Mac App 的 costSessionOrder，默认按时间），记着；电脑都没放上来按金额挑的那一份时照样按时间
    /// （Pages.costSessionsOfferUSD）
    var costSessionOrder: CostSessionOrder {
        didSet { UserDefaults.standard.set(costSessionOrder.rawValue, forKey: "costSessionOrder") }
    }
    /// 演示模式截图（-screen cost-sessions、review-map）：「会话与评审」页一出来就展开一个（展开以后那一页把它放回 false）
    var costSessionsOpenOne = false
    /// 演示模式截图（-screen account-fp、account-actual）：账号页一出来就滚到「模型检测」「实际模型」那一节（滚过以后那一页把它放回 nil）
    var accountScrollTo: AccountDetailView.Focus?
    /// 截图用的（-scroll）：「Claude 墓碑」页一出来就滚到哪一节（CemeteryContent 的编号）
    var cemeteryScroll: String?
    /// 「账号」页看哪个工具的账号（claude、codex、agy）、只看哪种套餐（cca 给的原名，如 Pro、Max、Plus，空的是全部）：记着，
    /// 下次打开还是它们。记着的已经没有账号了时照默认的看（AccountShelf）
    var accountTool: String {
        didSet { UserDefaults.standard.set(accountTool, forKey: "accountTool") }
    }
    var accountPlan: String {
        didSet { UserDefaults.standard.set(accountPlan, forKey: "accountPlan") }
    }
    /// 按 Team 筛（Mac App 侧栏的「按 Team 筛选」：只管显示），记着；记着的那个 Team 已经没有账号了时照全部的看
    var accountTeam: AccountShelf.TeamPick {
        didSet { UserDefaults.standard.set(accountTeam.stored, forKey: "accountTeam") }
    }
    /// 总览怎么排：卡片（默认）还是紧凑（一个账号一行；Mac App 的 officeLayout），右上角换，记着
    var accountLayout: AccountLayout {
        didSet { UserDefaults.standard.set(accountLayout.rawValue, forKey: "accountLayout") }
    }

    var appearance: AppearanceMode {
        didSet { UserDefaults.standard.set(appearance.rawValue, forKey: "appearance") }
    }

    /// 这台手机在电脑那头叫什么（配对时告诉对方；改了只影响以后的配对）
    var deviceName: String {
        didSet {
            UserDefaults.standard.set(deviceName, forKey: "deviceName")
            (backend as? LiveBackend)?.client.deviceName = deviceName
        }
    }

    @ObservationIgnored private var poll: Task<Void, Never>?
    @ObservationIgnored private var pairTask: Task<Void, Never>?
    /// App 在前台（回到后台时不查）
    @ObservationIgnored private var foreground = true {
        didSet { syncFill() }
    }
    /// 这次打开 App 以来最后写给小组件的那一份（updateGlance）
    @ObservationIgnored private var glanceWritten: GlanceSnapshot?
    #if DEBUG
    /// 截图用的小组件那一页（GlanceGallery，`-screen widgets`）：第几页
    var glanceGallery: Int?
    #endif

    init(demo: Bool = false) {
        let d = UserDefaults.standard
        appearance = AppearanceMode(rawValue: d.string(forKey: "appearance") ?? "") ?? .system
        // 没选过时打开总览（和 Mac App 一样是首页）；以后照上次看的那一页
        tab = AppTab(rawValue: d.string(forKey: "tab") ?? "") ?? .overview
        accountTool = d.string(forKey: "accountTool") ?? "claude"
        accountPlan = d.string(forKey: "accountPlan") ?? ""
        accountTeam = AccountShelf.TeamPick(stored: d.string(forKey: "accountTeam") ?? "")
        accountLayout = AccountLayout(rawValue: d.string(forKey: "accountLayout") ?? "") ?? .cards
        costDays = d.bool(forKey: "costDays")
        deckCells = Self.deckChoices.contains(d.integer(forKey: "deckCells")) ? d.integer(forKey: "deckCells") : 2
        // 没记过的照默认（开）；启动参数 -keysPinned NO 也认（截图、测试用）
        keysPinned = d.object(forKey: "keysPinned") == nil || d.bool(forKey: "keysPinned")
        costScope = CostScope(rawValue: d.string(forKey: "costScope") ?? "") ?? .all
        sessionsMode = SessionsMode(rawValue: d.string(forKey: "sessionsMode") ?? "") ?? .usage
        remoteMode = RemoteMode(rawValue: d.string(forKey: "remoteMode") ?? "") ?? .sessions
        riskMode = RiskMode(rawValue: d.string(forKey: "riskMode") ?? "") ?? .check
        switch d.string(forKey: "reviewGuide") {
        case "open": reviewGuideOpen = true
        case "closed": reviewGuideOpen = false
        default: reviewGuideOpen = nil
        }
        costSessionOrder = CostSessionOrder(rawValue: d.string(forKey: "costSessionOrder") ?? "") ?? .time
        let name = Texts.nonEmpty(d.string(forKey: "deviceName")) ?? Self.defaultName
        deviceName = name
        let b: Backend = demo ? DemoBackend() : LiveBackend(deviceName: name)
        let known = b.peers()
        // 打开时已经配对过电脑的（从有引导以前的版本更新上来的）不再给新手教程（Guide）
        guide = Guide(demo: demo, paired: !known.isEmpty)
        backend = b
        sessionOrder = demo ? SessionOrder() : Self.storedOrder()
        peers = known
        shares = b.shares()
    }

    static var defaultName: String {
        UIDevice.current.userInterfaceIdiom == .pad ? "我的 iPad" : "我的 iPhone"
    }

    var isDemo: Bool { backend.isDemo }

    /// 有可看的了：配对过电脑，或者有别人共享来的会话（正看着的那个刚到点也算，看完了再回欢迎页）；都没有时是欢迎页
    var started: Bool { !peers.isEmpty || !shares.isEmpty || !terminals.isEmpty }

    /// 没配对过电脑，只有别人共享来的会话：没有账号那几页，只有「远程会话」
    var sharedOnly: Bool { peers.isEmpty && started }

    // MARK: 演示

    func enterDemo() {
        switchBackend(DemoBackend())
    }

    func leaveDemo() {
        switchBackend(LiveBackend(deviceName: deviceName))
    }

    private func switchBackend(_ b: Backend) {
        closeAllTerminals()
        pairTask?.cancel()
        pairing = nil
        launchFor = nil
        launching = []
        launchFailure = [:]
        projects = [:]
        projectsAsking = []
        projectsFailure = [:]
        resuming = [:]
        endingSessions = []
        renamingSessions = []
        managingOps = [:]
        cemeteryGroupID = nil
        cemeteryMarks = [:]
        markQueue = []
        relayTested = [:]
        manageAsk = nil
        launchRiskAsk = nil
        aliasResetAsk = nil
        reorderFor = nil
        browserPickFor = nil
        boardFor = nil
        routeFor = nil
        shareFor = nil
        schedules = [:]
        schedulesAt = [:]
        schedulesAsking = []
        scheduleFailures = [:]
        scheduleDraft = nil
        scheduleRunFor = nil
        launcherJoined = [:]
        dismissToast()
        guide.reset(demo: b.isDemo)
        backend = b
        peers = b.peers()
        shares = b.shares()
        listings = [:]
        sessionOrder = b.isDemo ? SessionOrder() : Self.storedOrder()
        sortingSessions = false
        accountPath = NavigationPath()
        statsPath = NavigationPath()
        costPath = NavigationPath()
        sharingPath = NavigationPath()
        fetchedAt = nil
        loading = false   // 前一个那头还没查完的，回来时看到换了就不管了（fetch 里的 b === backend）
        refresh()
        Pusher.shared.start(self)
    }

    // MARK: 提示

    /// 底下浮出一句提示（Mac App 的 showToast）：停一会儿自己消失（Toast.stay）；同时让读屏念出来（优先级高：打断正在念的，和 Mac App 一样）
    func showToast(_ text: String, _ style: Toast.Style) {
        let t = Toast(text: text, style: style)
        toast = t
        var spoken = AttributedString(text)
        spoken.accessibilitySpeechAnnouncementPriority = .high
        AccessibilityNotification.Announcement(spoken).post()
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(for: t.stay)
            if !Task.isCancelled, self?.toast?.id == t.id { self?.toast = nil }
        }
    }

    func dismissToast() {
        toastTask?.cancel()
        toast = nil
    }

    // MARK: 会话

    /// App 在前台、没在看终端时查列表（会话和账号的状态是同一次查到的；iPad 分栏时列表一直在旁边，看着终端也查）：马上查一次（刚断开了
    /// 终端的等一会儿，见 fetch），之后每 15 秒一次
    func updatePolling() {
        if foreground && (terminal == nil || wide) {
            startPolling()
        } else {
            stopPolling()
        }
    }

    private func startPolling() {
        guard poll == nil else { return }
        poll = Task { [weak self] in
            while !Task.isCancelled {
                await self?.fetch()
                try? await Task.sleep(for: .seconds(Self.refreshEvery))
            }
        }
    }

    private func stopPolling() {
        poll?.cancel()
        poll = nil
    }

    func refresh() {
        Task { await fetch() }
    }

    func fetch() async {
        // 刚断开了终端：等服务器看到这一头断开了再查（detach）
        if let wait = settleUntil?.timeIntervalSinceNow, wait > 0 {
            try? await Task.sleep(for: .seconds(wait))
            if Task.isCancelled { return }
        }
        peers = backend.peers()
        shares = backend.shares()
        guard !peers.isEmpty || !shares.isEmpty, !loading else { return }
        loading = true
        let b = backend
        let rows = await b.list()
        guard b === backend else { return }   // 中途切了演示
        loading = false
        listings = Dictionary(rows.map { ($0.peer.pid, $0) }, uniquingKeysWith: { a, _ in a })
        shares = b.shares()   // 到点的、对方停了的，查的时候去掉了
        fetchedAt = Date()
        updateGlance()
        // 开着的终端照新查到的说明更新（像能不能结束：刚远程启动的会话起的时候还不知道）
        for t in terminals {
            if let s = listings[t.peer.pid]?.sessions.first(where: { $0.sid == t.session.sid }) { t.adopt(s) }
        }
        // 开着的「看板」：领队的说明里看板的编号比看到的新了，再要一次
        if let page = boardFor, let n = boardMark(page), n > (page.board?.latest ?? 0) { loadBoard(page) }
        if let page = shareFor { followShare(page) }
        followSchedules()
    }

    func listing(_ p: Peer) -> PeerListing? { listings[p.pid] }

    /// 叫这个名字的 Team 的浏览器服务是哪一档（它的牌子照着画，HostBrowserPlan.liveTier）：先看 peer 这台电脑说的，再看别的电脑说的。
    /// 账号、配对里只有 Team 的名字：几个同名的 Team 说的不一样时分不清，和没激活、还没问到一样是 nil（不画牌子）
    func teamTier(_ name: String?, on peer: Peer? = nil) -> String? {
        guard let name else { return nil }
        func told(_ p: Peer) -> String? { listing(p)?.status?.team.flatMap { $0.name == name ? $0.plan?.liveTier : nil } }
        if let t = peer.flatMap(told) { return t }
        let found = Set(peers.compactMap(told))
        return found.count == 1 ? found.first : nil
    }

    /// 小组件的那一份照现在查到的重写，写了让小组件重画（ios/Glance，docs/dev/ios.md「小组件」）：和上次写的一样、上次写的不到 5 分钟时
    /// 不写（小组件写着「几分钟前更新」，差几分钟不要紧；不然每 15 秒重画一次）；一台都没问到（没网）时不写，留着上次的和它的时间；
    /// 没有配对的电脑了就删掉。演示模式不碰
    private func updateGlance() {
        guard !isDemo else { return }
        if peers.isEmpty {
            guard GlanceStore.write(nil) else { return }
            glanceWritten = nil
        } else {
            guard peers.contains(where: { listings[$0.pid].map { $0.failure == nil } ?? false }) else { return }
            let s = GlanceSnapshot(hostedAccounts(), taken: fetchedAt ?? Date())
            if let old = glanceWritten, old.accounts == s.accounts, s.taken.timeIntervalSince(old.taken) < 300 { return }
            guard GlanceStore.write(s) else { return }
            glanceWritten = s
        }
        WidgetCenter.shared.reloadAllTimelines()
    }

    // MARK: 会话的先后

    private static let orderKey = "sessionOrder"

    private static func storedOrder() -> SessionOrder {
        SessionOrder(ids: UserDefaults.standard.stringArray(forKey: orderKey) ?? [])
    }

    /// 一台电脑的会话，照拖动排过的先后（排过的在前，新起的照列表原来的先后接在后面）；同一次多账号协作的放在一起
    /// （SessionOrder.swarmed：领队在前、队员接在后面）
    func sessions(_ l: PeerListing) -> [RemoteSession] { SessionOrder.swarmed(sessionOrder.sorted(l.sessions, id: \.sid)) { $0.info.swarm } }

    /// sessions(_:) 排好的会话里第 i 个所在的那一块：同一次协作的几行（挨着的）；不在协作里的就是它自己
    static func sessionBlock(_ list: [RemoteSession], at i: Int) -> ClosedRange<Int> {
        guard let id = list[i].info.swarm?.id else { return i...i }
        var lo = i, hi = i
        while lo > 0, list[lo - 1].info.swarm?.id == id { lo -= 1 }
        while hi + 1 < list.count, list[hi + 1].info.swarm?.id == id { hi += 1 }
        return lo...hi
    }

    /// 拖动排一台电脑的会话（List 的 onMove 给的位置，照 sessions(_:) 的先后）：整组记下来；演示模式的不写进 UserDefaults。
    /// 挪的是一次协作的第一行：同一次协作的几行一起挪（别的几行在列表里挪不了）
    func moveSessions(of l: PeerListing, from: IndexSet, to: Int) {
        let list = sessions(l)
        var ids = list.map(\.sid)
        let before = ids
        var rows = IndexSet()
        for i in from where list.indices.contains(i) { rows.insert(integersIn: Self.sessionBlock(list, at: i)) }
        ids.move(fromOffsets: rows, toOffset: to)
        guard ids != before else { return }
        sessionOrder.record(ids)
        if !isDemo { UserDefaults.standard.set(sessionOrder.ids, forKey: Self.orderKey) }
    }

    /// 读屏的「上移」「下移」：第 i 个所在的那一块（同一次协作的一起）和前面 / 后面的那一块换个位置
    func stepSessions(of l: PeerListing, at i: Int, up: Bool) {
        let list = sessions(l)
        guard list.indices.contains(i) else { return }
        let block = Self.sessionBlock(list, at: i)
        if up {
            guard block.lowerBound > 0 else { return }
            moveSessions(of: l, from: IndexSet(integer: block.lowerBound), to: Self.sessionBlock(list, at: block.lowerBound - 1).lowerBound)
        } else {
            guard block.upperBound + 1 < list.count else { return }
            moveSessions(of: l, from: IndexSet(integer: block.lowerBound), to: Self.sessionBlock(list, at: block.upperBound + 1).upperBound + 1)
        }
    }

    // MARK: 账号

    /// 一台电脑放上来的账号的状态（那台电脑上的 cca、它所在的服务器都够新、放过一次以后才有）
    func status(_ p: Peer) -> HostStatus? { listings[p.pid]?.status }

    /// 那台电脑上的一个远程会话这次花了多少（美分）：照它放上来的账号的状态（AccountStatus.sessionCents，最晚一分钟跟上）；没记下、
    /// 没放上来的是 nil
    func sessionCents(_ s: RemoteSession, on p: Peer) -> Int? {
        status(p)?.accounts.lazy.compactMap { $0.sessionCents[s.sid] }.first
    }

    /// 底下「共享与同步」的角标（Mac App 侧栏的「Team 要处理」）：在 Team 里被移除、记录没了、没同步成的电脑有几台
    var teamsNeedingAttention: Int {
        peers.filter { p in status(p).map { !$0.off && $0.team?.failing == true } ?? false }.count
    }

    /// 「账号」页推进去的那个账号：哪台电脑、账号现在的状态（那台电脑后来没放它了是 nil）
    func account(_ ref: AccountRef) -> (peer: Peer, account: AccountStatus)? {
        guard let p = peers.first(where: { $0.pid == ref.pid }), let a = status(p)?.accounts.first(where: { $0.id == ref.id }) else { return nil }
        return (p, a)
    }

    /// 打开一个账号的那一页（点了额度的通知）：从显示着的终端退回来（断开它），换到「总览」
    func openAccount(peer pid: String, account id: String) {
        asked += 1
        leaveTerminal()
        tab = .overview
        let ref = AccountRef(pid: pid, id: id)
        accountPath = NavigationPath([ref])
        // 返回时列表里要有它：换到它的工具，筛着的套餐不是它的就不筛了（还没查到它的照上次的选择）
        if let a = account(ref)?.account {
            accountTool = a.tool
            if !accountPlan.isEmpty, a.plan != accountPlan { accountPlan = "" }
            if !accountTeam.includes(a) { accountTeam = .all }
        }
        refresh()
    }

    // MARK: 配对

    func startPairing() {
        pairing = .choosing
    }

    /// 打开总览（点了小组件上账号以外的地方）：从显示着的终端退回来（断开它），换到小组件的那个工具
    func openOverview(tool: String?) {
        asked += 1
        leaveTerminal()
        tab = .overview
        accountPath = NavigationPath()
        if let tool, AccountShelf.knownTools.contains(tool) { accountTool = tool }
        refresh()
    }

    /// 经链接打开 App（系统相机扫了二维码、点了链接、点了小组件）
    func open(_ url: URL) {
        asked += 1
        // 小组件的（ios/Glance 的 GlanceLink）：cca-remote://account?p=配对&a=账号、cca-remote://overview?t=工具
        if url.scheme == "cca-remote", let c = URLComponents(url: url, resolvingAgainstBaseURL: false), c.host == "account" || c.host == "overview" {
            let q = Dictionary((c.queryItems ?? []).compactMap { i in i.value.map { (i.name, $0) } }, uniquingKeysWith: { a, _ in a })
            if c.host == "account", let p = q["p"], let a = q["a"] {
                openAccount(peer: p, account: a)
            } else {
                openOverview(tool: q["t"])
            }
            return
        }
        guard let inv = PairInvite(url.absoluteString) else {
            pairing = .failed(nil, "这不是 cca 的配对链接或共享链接。要配对电脑，请在电脑上点「和手机配对…」，然后用本 App 扫描二维码。")
            return
        }
        // 正在配对时不打断
        if case .working = pairing { return }
        pairing = .confirm(inv)
    }

    /// 扫到的、粘贴的文字
    func scanned(_ text: String) {
        guard let inv = PairInvite(text) else {
            pairing = .failed(nil, "这不是 cca 的配对二维码或共享二维码。要配对电脑，请在电脑上点「和手机配对…」，扫描显示的二维码。")
            return
        }
        pair(inv)
    }

    /// 和一台电脑配对，或者打开别人共享的会话（PairInvite.share：只多出那一个会话，不登记推送）
    func pair(_ inv: PairInvite) {
        pairing = .working(inv, .deriving)
        let b = backend
        pairTask = Task { [weak self] in
            do {
                let peer = try await b.pair(inv) { step in
                    Task { @MainActor in
                        guard let self, case .working(let i, _) = self.pairing, i == inv else { return }
                        self.pairing = .working(inv, step)
                    }
                }
                guard let self, b === self.backend else { return }
                self.pairing = .done(peer)
                self.peers = b.peers()
                self.shares = b.shares()
                // 通知密钥、在这台服务器上登记推送；头一次配好时问能不能发通知
                if peer.share == nil { Pusher.shared.peersChanged(on: peer.server) }
                await self.fetch()
            } catch is CancellationError {
            } catch {
                guard let self, b === self.backend else { return }
                self.pairing = .failed(inv, Texts.pairFailure((error as? RemoteFailure)?.code ?? "error", share: inv.share))
            }
        }
    }

    func cancelPairing() {
        pairTask?.cancel()
        pairing = nil
    }

    func unpair(_ p: Peer) {
        detach(terminals.filter { $0.peer.pid == p.pid })
        if launchFor?.peer.pid == p.pid { launchFor = nil }
        let b = backend
        Task {
            await b.unpair(p)
            guard b === backend else { return }
            peers = b.peers()
            listings[p.pid] = nil
            updateGlance()
            Pusher.shared.peersChanged(on: p.server)
            showToast("已取消和「\(p.name)」的配对", .success)
        }
    }

    /// 打开好了别人共享的会话，点了「查看会话」：关掉配对那一页，接上它（只看）
    func watchShared(_ p: Peer) {
        guard let s = p.share else { return }
        cancelPairing()
        tab = .sessions
        reopen(peer: p.pid, sid: s.sid, readOnly: true)
    }

    /// 别人共享给这台手机的一个会话不再显示（和 Mac App 的「不再显示」一样）：开着的它的终端先断开，共享也就没有了（对方那边看得到）
    func hideShared(_ p: Peer) {
        guard p.share != nil else { return }
        detach(terminals.filter { $0.peer.pid == p.pid })
        let b = backend
        Task {
            await b.unpair(p)
            guard b === backend else { return }
            shares = b.shares()
            listings[p.pid] = nil
            showToast(Texts.sharedHidden(p), .success)
        }
    }

    // MARK: 新建会话（远程启动）

    /// 一台电脑的启动器：那台电脑让这台手机远程启动会话、它的启动器在服务器上登记着时才有（只让远程管理、续接会话的那一份不算：它没有模板、
    /// 起不了新的会话，见 manageable、resumer）
    func launcher(_ p: Peer) -> HostLauncher? {
        guard let l = listings[p.pid]?.launcher, l.info.canLaunch else { return nil }
        return l
    }

    /// 用得了这个账号的模板（账号页的「新建会话」）：3.7.10 起的 cca 看模板能挑的账号，旧版的看模板自己定的账号
    func launchTemplates(on p: Peer, for account: AccountStatus) -> [LaunchTemplate] {
        guard let l = launcher(p) else { return [] }
        return l.info.templates.filter { t in
            if let list = l.info.accounts(for: t) { return list.contains { LaunchSheet.same($0, account) } }
            return !t.aid.isEmpty && t.aid == account.aid
        }
    }

    /// 「新建会话」那一页点了「启动」：在 App 这里等回话（那一页关了也照样等，见 launching），没起成的原因交给那一页；那一页已经关了的
    /// 弹出来说（和 Mac App 的 startRemoteLaunch 一样）。选的项目用不了了：再问一遍能选哪些
    func startLaunch(_ t: LaunchTemplate, on peer: Peer, as account: LaunchAccount?, dir: String?, line: String?, review: Bool = false,
                     grant: String? = nil) {
        guard !launching.contains(peer.pid) else { return }
        launching.insert(peer.pid)
        launchFailure[peer.pid] = nil
        let b = backend
        Task {
            let why = await launch(t, on: peer, as: account, dir: dir, line: line, review: review, grant: grant)
            guard b === backend else { return }
            launching.remove(peer.pid)
            guard let why else { return }
            if launchFor?.peer.pid == peer.pid {
                launchFailure[peer.pid] = why.text
                if dir != nil, ["bad_dir", "no_dir"].contains(why.code) { loadProjects(peer) }
            } else {
                showToast("没能在「\(peer.name)」上新建会话：\(why.text)", .warning)
            }
        }
    }

    /// 用户在风控冲突确认单里选了一个处理方式：带上它的授权再发一次启动请求
    func answerLaunchRisk(_ ask: LaunchRiskAsk, grant: String?) {
        launchRiskAsk = nil
        guard let grant else { return }
        switch ask.what {
        case .template(let t, let account, let dir, let line):
            startLaunch(t, on: ask.peer, as: account, dir: dir, line: line, review: ask.review, grant: grant)
        case .session(let s, let account): startResume(s, as: account, review: ask.review, grant: grant)
        }
    }

    /// 「新建会话」那一页换了选择：上次没起成的原因不说了
    func clearLaunchFailure(_ peer: Peer) {
        launchFailure[peer.pid] = nil
    }

    /// 问那台电脑起会话时能选哪些项目（要进它的启动器，几秒钟）：「新建会话」里选了要选项目的模板、点了「重新读取」、选的那个用不了了时
    func loadProjects(_ peer: Peer) {
        Task { await fetchProjects(peer) }
    }

    /// 同上，等到问完（「选择项目」那一页下拉）。问到的换掉上次的；没问到的记下原因，上次的留着
    func fetchProjects(_ peer: Peer) async {
        guard let l = launcher(peer), projectsAsking.insert(peer.pid).inserted else { return }
        projectsFailure[peer.pid] = nil
        let b = backend
        await joinGap(peer)
        let r = await b.projects(peer: peer, launcher: l)
        guard b === backend else { return }   // 中途切了演示
        projectsAsking.remove(peer.pid)
        switch r {
        case .listed(let p):
            projects[peer.pid] = p
        case .refused(let code, let text):
            projectsFailure[peer.pid] = Texts.projectsFailure(code: code, text: text)
            if code == "denied" || code == "no_roots" { refresh() }
        case .failed(let f):
            // 下拉的那一次被系统取消了（那一页关了）：不算没问到
            if f.code != "cancelled" { projectsFailure[peer.pid] = Texts.projectsUnreached(f.code) }
            if f.code == "no_session" || f.code == "nohost" { refresh() }
        }
    }

    /// 请那台电脑照模板起一个会话（多大见 TerminalGrid）；account：挑的账号（那台电脑的 cca 让挑时，见 LaunchSheet；旧版的 cca 是 nil：
    /// 用模板自己定的）；dir：选的项目（要选的模板才有）；review：打开并行评审（那台电脑说能打开时：LauncherInfo.reviewer(for:)）。起来了：
    /// 关掉「新建会话」那一页，打开新会话的终端（fresh：服务器上可能还没有它），回 nil；没起成：回原因码和要说的那句话，列表过时了的（模板变了、
    /// 没了，改成要选项目了，授权目录都没了，不让启动了，账号没了、改走别的 Team 了，要挑账号了，评审账号没了，启动器不在了）顺手刷新
    func launch(_ t: LaunchTemplate, on peer: Peer, as account: LaunchAccount?, dir: String? = nil, line: String?, review: Bool = false,
                grant: String? = nil) async -> (code: String, text: String)? {
        guard let l = launcher(peer) else { return ("no_session", Texts.launchUnreached("no_session")) }
        let size = TerminalGrid.forLaunch
        let b = backend
        await joinGap(peer)
        let r = await b.launch(peer: peer, launcher: l, template: t, account: account, dir: dir, cols: size.cols, rows: size.rows, line: line,
                               review: review, grant: grant)
        guard b === backend else { return nil }   // 中途切了演示
        switch r {
        case .launched(let sid):
            let info = SessionInfo(machine: l.info.machine, tool: t.tool, name: account?.name ?? t.account, cwd: dir ?? t.dir,
                                   since: Date().timeIntervalSince1970, viewOnly: false, aid: account?.aid ?? t.aid)
            if launchFor?.peer.pid == peer.pid { launchFor = nil }
            openFresh(sid, info, on: peer)
            return nil
        case .riskConfirm(let prompt):
            launchRiskAsk = LaunchRiskAsk(peer: peer, what: .template(t, account: account, dir: dir, line: line), review: review, prompt: prompt)
            return nil
        case .refused(let code, let text):
            if ["changed", "no_template", "denied", "other_hub", "no_account", "need_account", "need_dir", "no_roots", "swarm", "no_reviewer"].contains(code) {
                refresh()
            }
            return (code, Texts.launchFailure(code: code, text: text, picked: account != nil, project: dir != nil))
        case .failed(let f):
            if f.code == "no_session" || f.code == "nohost" { refresh() }
            return (f.code, Texts.launchUnreached(f.code))
        }
    }

    /// 那台电脑刚起来的会话（远程启动、续接会话）：打开它的终端（fresh：服务器上可能还没有它）
    private func openFresh(_ sid: String, _ info: SessionInfo, on peer: Peer) {
        scheduleRunFor = nil   // 在一次定时任务的详情里点的：那一页收起来，不盖着终端
        let b = backend
        let s = TerminalSession(backend: b, peer: peer, session: RemoteSession(sid: sid, info: info, online: true, viewers: 0),
                                readOnly: false, fresh: true)
        present(s)
        // 起的时候还不知道宿主给这个会话的说明（能不能在手机上结束：说明里的 end）：接上以后查一次列表（看着终端时不定时查）
        Task {
            for _ in 0..<90 where !s.isOpen && !s.isClosed {
                try? await Task.sleep(for: .milliseconds(500))
            }
            guard s.isOpen, b === backend else { return }
            await fetch()
        }
    }

    // MARK: 续接以前的会话（「会话与评审」里点的；Mac App 在终端里续接，这里请电脑的启动器）

    /// 一台电脑的启动器：这台手机能续接那台电脑上的会话（能操作它的都能）、它的启动器在服务器上登记着时才有
    func resumer(_ p: Peer) -> HostLauncher? {
        guard let l = listings[p.pid]?.launcher, l.info.canResume else { return nil }
        return l
    }

    /// 这个会话原来的账号（这台手机看得到、还用得了的）；nil：先选一个
    func resumeAccount(_ s: PastSession) -> AccountStatus? {
        s.resume.account.flatMap { id in status(s.peer)?.accounts.first { $0.id == id && $0.tool == s.tool } }
    }

    /// 能换成的账号：那台电脑上这种工具的，去掉它原来的那个（那是「续接」）和 Team 不再分配、还没定删除还是保留的，照总览里的先后
    func resumeAccounts(_ s: PastSession) -> [AccountStatus] {
        (status(s.peer)?.accounts ?? []).filter { $0.tool == s.tool && $0.id != s.resume.account && $0.dropped == nil }
    }

    /// 续接时能打开并行评审的，由哪种工具的账号评审（那台电脑上选好的）；没选、旧版的 cca 是 nil
    func resumeReviewer(_ s: PastSession) -> String? {
        guard let host = status(s.peer), host.reviewPerSession else { return nil }
        switch host.reviewers.first(where: { $0.tool == s.tool })?.reviewer {
        case .account(let tool, _)?, .hidden(let tool)?: return tool
        default: return nil
        }
    }

    /// 点了「续接」、选了换成的账号：在 App 这里等回话，起来了打开它的终端，没起成在底下的提示里说
    func startResume(_ s: PastSession, as account: AccountStatus? = nil, review: Bool = false, grant: String? = nil) {
        let pid = s.peer.pid
        guard !launching.contains(pid) else { return }
        launching.insert(pid)
        resuming[pid] = s.resume.id
        let b = backend
        Task {
            let why = await resume(s, as: account, review: review, grant: grant)
            guard b === backend else { return }
            launching.remove(pid)
            resuming[pid] = nil
            if let why { showToast("没能续接「\(s.peer.name)」上的会话：\(why.text)", .warning) }
        }
    }

    /// 请那台电脑接着以前的一个会话再起一次：account 是换成的账号，nil 是它原来的；文件夹、参数由那台电脑照记录定。回的同 launch
    func resume(_ s: PastSession, as account: AccountStatus? = nil, review: Bool = false,
                grant: String? = nil) async -> (code: String, text: String)? {
        guard let l = resumer(s.peer) else { return ("no_session", Texts.resumeUnreached("no_session")) }
        let size = TerminalGrid.forLaunch
        let b = backend
        await joinGap(s.peer)
        let r = await b.resume(peer: s.peer, launcher: l, session: s.resume.id, account: account?.id, cols: size.cols, rows: size.rows,
                               review: review, grant: grant)
        guard b === backend else { return nil }   // 中途切了演示
        switch r {
        case .launched(let sid):
            let who = account ?? resumeAccount(s)
            openFresh(sid, SessionInfo(machine: l.info.machine, tool: s.tool, name: who?.name ?? "", cwd: s.dir ?? "",
                                       since: Date().timeIntervalSince1970, viewOnly: false, aid: who?.aid ?? "", topic: s.topic ?? ""), on: s.peer)
            return nil
        case .riskConfirm(let prompt):
            launchRiskAsk = LaunchRiskAsk(peer: s.peer, what: .session(s, account: account), review: review, prompt: prompt)
            return nil
        case .refused(let code, let text):
            if ["denied", "no_record", "other_hub", "no_account", "need_account", "dropped", "no_reviewer"].contains(code) { refresh() }
            return (code, Texts.resumeFailure(code: code, text: text, picked: account != nil))
        case .failed(let f):
            if f.code == "no_session" || f.code == "nohost" { refresh() }
            return (f.code, Texts.resumeUnreached(f.code))
        }
    }

    // MARK: 远程管理

    /// 那台电脑让这台手机管理它（电脑上的 cca App「远程会话」页的「允许远程管理」，或者 cca remote allow 手机 manage on）：账号的状态里的
    /// manage（启动器暂时不在线时也知道），或者启动器的说明里的 m。没让的电脑上不放这几样操作（设置里说怎么打开）
    func manageable(_ p: Peer) -> Bool {
        status(p)?.manage == true || listings[p.pid]?.launcher?.info.canManage == true
    }

    /// 那台电脑有没有「所有账号的浏览器」那一页（BrowsersView）：它让这台手机管理，能一次备份所有账号的浏览器、一起开关自动同步（账号的状态里的
    /// browser_all，cca 4.1.1 起，有账号能备份时才有）
    func canOpenBrowsers(_ p: Peer) -> Bool { manageable(p) && status(p)?.browserAll == true }

    /// 打开那一页（账号页「浏览器」一节的「更多」；「共享与同步」页上那台电脑的那一行是直接推进去的）
    func openBrowsers(on p: Peer) {
        guard canOpenBrowsers(p) else { return }
        push(BrowsersRef(pid: p.pid))
    }

    /// 从「Claude 墓碑」的夜景、列表上打开一个在用的账号的那一页（返回时回到那里）
    func showAccount(_ ref: AccountRef) { push(ref) }

    /// 推进当时看着的那一页的导航里，返回时回到点它的地方；「远程会话」页不推这几页，换到总览
    private func push(_ ref: some Hashable) {
        switch tab {
        case .stats: statsPath.append(ref)
        case .cost: costPath.append(ref)
        case .sharing: sharingPath.append(ref)
        case .overview, .sessions:
            tab = .overview
            accountPath.append(ref)
        }
    }

    /// 那台电脑有没有放上来风险检测的（评分、设置、关联和封号记录）：「账号风控」页的「风险检测」
    func hasRiskCheck(_ p: Peer) -> Bool {
        guard let st = status(p), !st.off else { return false }
        return st.risk != nil || st.riskSettings != nil || st.accounts.contains { $0.risk != nil }
    }

    /// 那台电脑有没有放上来 Claude 墓碑：「账号风控」页的「Claude 墓碑」
    func hasCemetery(_ p: Peer) -> Bool {
        guard let st = status(p), !st.off else { return false }
        return st.cemetery != nil
    }

    /// 那台电脑有没有放上来触发 SafeGuard 的次数：「账号风控」页的「SafeGuard」
    func hasSafeguard(_ p: Peer) -> Bool {
        guard let st = status(p), !st.off else { return false }
        return st.safeguard != nil
    }

    /// 那台电脑的「账号风控」页现在有哪几样（照切换上的先后，Mac App 的 riskViews）：旧版的 cca 少几样
    func riskModes(_ p: Peer) -> [RiskMode] {
        (hasRiskCheck(p) ? [.check] : []) + (hasSafeguard(p) ? [.safeguard] : []) + (hasCemetery(p) ? [.cemetery] : [])
    }

    /// 那台电脑有没有「账号风控」那一页（RiskView）：几样里有一样就有
    func canOpenRisk(_ p: Peer) -> Bool { !riskModes(p).isEmpty }

    /// 那台电脑的「账号风控」页实际显示的（记着的那一样没有时是第一样）；记着的（riskMode）不改
    func riskModeShown(_ p: Peer) -> RiskMode {
        let all = riskModes(p)
        return all.contains(riskMode) ? riskMode : all.first ?? .check
    }

    /// 打开「账号风控」那一页（总览上那台电脑名字下面那一行：看上次看的那一样；账号页「账号风控」「SafeGuard」两节的「查看全部账号」：看那一样）
    func openRisk(on p: Peer, _ mode: RiskMode? = nil) {
        guard canOpenRisk(p) else { return }
        if let mode { riskMode = mode }
        cemeteryGroupID = nil
        push(RiskRef(pid: p.pid))
    }

    /// 这个账号的浏览器和云端自动同步没有：正在请电脑改的（这一个、一起的）是要改成的样子，别的照账号的状态；存不了云端的是 nil（没有开关）
    func browserSyncOn(_ p: Peer, _ a: AccountStatus) -> Bool? {
        guard let s = a.browser?.sync else { return nil }
        if case .browserSync(let id, let on)? = managingOps[p.pid], id == nil || id == a.id { return on }
        return s.on
    }

    /// 现在请不了的原因（按钮灰着，旁边、读屏说这一句）：启动器不在线、没回应，正在等它做上一样；nil 是请得了
    func manageBlocked(_ p: Peer) -> String? {
        manageOffline(p) ?? (managingOps[p.pid] == nil ? nil : "正在等电脑完成上一项操作")
    }

    /// 启动器不在线、没回应时是为什么
    private func manageOffline(_ p: Peer) -> String? {
        guard let l = listings[p.pid]?.launcher, l.info.canManage else { return Texts.manageUnreached("no_session") }
        return l.usable ? nil : l.busy ? "电脑没有回应（可能已休眠）" : "电脑暂时没有连接服务器"
    }

    /// 这台电脑正在做的那一样（按钮上写「刷新中…」这类）
    func managingOp(on p: Peer) -> ManageOp? { managingOps[p.pid] }

    /// 请电脑检测模型、它回了「开始做了」的时候（电脑|账号的编号 → 那时的时间）：检测要几分钟，账号页那一节照它说「电脑正在检测」
    private(set) var fingerprintAsks: [String: Double] = [:]
    /// 请了多久也没等到新的结论就不再说「正在检测」（秒；电脑那头一道题最多等几分钟，几道题加起来也到不了。前面有别的账号在检测、排着队的，
    /// 电脑封的状态里有 fpb，这一节照它说，不看这个）
    static let fingerprintAskFor = 1800.0
    /// 请了这么久以后电脑封的状态里还没在检测（秒；电脑上可能先要下参考数据才开始）
    static let fingerprintStartIn = 300.0

    /// 这个账号请电脑检测了、还没等到新的结论时是请的时间：账号的状态里的结论比请的时候新了、过了 fingerprintAskFor 都算等到了；
    /// 请了 fingerprintStartIn 以后电脑封的状态里没在检测（fpb）、也没有新的结论的，是电脑这次没检测（同一时刻别的设备先开始了……）
    func fingerprintAsked(_ p: Peer, _ a: AccountStatus, now: Double) -> Double? {
        guard let at = fingerprintAsks[p.pid + "/" + a.id], now - at < Self.fingerprintAskFor else { return nil }
        if let done = a.fingerprint?.checkedEpoch, done >= at { return nil }
        if a.fingerprintBusy == nil, let st = status(p), st.at >= at + Self.fingerprintStartIn { return nil }
        return at
    }

    /// 请那台电脑做一样（远程管理）：在 App 这里等回话（那一页关了也照样等），结果在底下的提示里说；要先同意的（重置额度、删除账号）弹出来问。
    /// 做完了、开始做了的过一会儿多查几次列表：电脑做完会马上放一轮账号的状态（放上来要几秒）。和 Mac App 里点的是同一条 cca 命令
    func manage(_ op: ManageOp, on peer: Peer) {
        if let why = manageBlocked(peer) {
            showToast(why, .warning)
            return
        }
        guard let l = listings[peer.pid]?.launcher else { return }
        managingOps[peer.pid] = op
        let b = backend
        let account = manageAccountName(op, on: peer)
        // 恢复默认别名：选的那个 Team 给的（做完了照它说改回了谁给的什么）
        let teamAlias: AccountTeamAlias? = {
            guard case .teamAlias(let a, let t) = op else { return nil }
            return status(peer)?.accounts.first { $0.id == a }?.teamAliases.first { $0.id == t }
        }()
        Task {
            await joinGap(peer)
            let r = await b.manage(peer: peer, launcher: l, op: op)
            guard b === backend else { return }   // 中途切了演示
            managingOps[peer.pid] = nil
            noteMark(op, on: peer, r)
            defer { nextMark(on: peer) }
            switch r {
            case .done(let text):
                noteRelay(op, on: peer, text: text)
                showToast(Texts.manageDone(op, machine: peer.name, account: account, teamAlias: teamAlias, text: text), .success)
                // 还排着几个要标的（markCemetery）：都标完了再多查几次
                if !markQueue.contains(where: { $0.pid == peer.pid }) { followUp(after: [2, 8]) }
            case .pending:
                noteRelay(op, on: peer, text: "")
                showToast(Texts.managePending(op, machine: peer.name), .info)
                // 模型检测要几分钟：记下请了（账号页那一节说「电脑正在检测」，等到新的结论为止），过几分钟多查几次
                if case .fingerprint(let a) = op {
                    fingerprintAsks[peer.pid + "/" + a] = Date().timeIntervalSince1970
                    followUp(after: [15, 40, 120, 240, 420])
                } else {
                    followUp(after: [15, 40])
                }
            case .consent(let item, let title, let question, let detail, let scope):
                if item == "reset_credit", case .reset(let a, false) = op {
                    manageAsk = ManageAsk(peer: peer, op: .reset(account: a, granted: true), title: title, question: question, detail: detail)
                } else if item == "dropped_delete", case .teamDropped(let a, .delete(false)) = op {
                    // 删除 Team 不再分配的账号：和电脑上的 cca rm 一样先问（默认不删），同意了带着同意再请一次（启动器自己算这个账号的范围）
                    manageAsk = ManageAsk(peer: peer, op: .teamDropped(account: a, choice: .delete(granted: true)), title: title, question: question,
                                          detail: detail, confirm: "删除")
                } else if item == "alias_reset", case .teamAliasAll(let t, nil) = op, !scope.isEmpty {
                    // 电脑上的 cca 列出的要改的那张单子：同意了带着它的编号再请一次（单子变了的话电脑回 changed）
                    manageAsk = ManageAsk(peer: peer, op: .teamAliasAll(team: t, scope: scope), title: title, question: question, detail: detail,
                                          confirm: "改回", destructive: false)
                } else if item == "browser_restore", case .browserRestore(let a, let bk, false) = op {
                    // 用一份备份换掉账号浏览器现在的资料：和电脑上的 cca 一样先问（默认恢复：现在的先自动备份一份，换错了还能换回来），同意了带着
                    // 同意再请一次（启动器自己算这个账号和这一份备份的范围）
                    manageAsk = ManageAsk(peer: peer, op: .browserRestore(account: a, backup: bk, granted: true), title: title, question: question,
                                          detail: detail, confirm: "恢复", destructive: false)
                } else if item == "browser_config", case .browserConfig(let a, let team, false) = op {
                    // 浏览器改用 Team 定的配置、换回电脑自己原来的：网站会当成换了一台电脑，和电脑上的 cca 一样先问，同意了带着同意再请一次
                    manageAsk = ManageAsk(peer: peer, op: .browserConfig(account: a, team: team, granted: true), title: title, question: question,
                                          detail: detail, confirm: "更换", destructive: false)
                } else if item == "browser_config", case .browserPick(let a, let m, let v, false) = op {
                    // 给浏览器指定机型和系统：同上（电脑说清楚换成什么样、哪几台跟着换）
                    manageAsk = ManageAsk(peer: peer, op: .browserPick(account: a, model: m, os: v, granted: true), title: title, question: question,
                                          detail: detail, confirm: "更换", destructive: false)
                } else {
                    showToast(Texts.manageFailure(op, code: "host_consent", text: ""), .warning)
                }
            case .refused(let code, let text):
                // 列表过时了的（账号没了、变了，不让管理了）顺手刷新
                if ["changed", "no_account", "denied", "unsupported", "alias_no_team", "browser_none", "browser_config_none", "browser_config_bad", "browser_no_cloud",
                    "relay_gone"].contains(code) { refresh() }
                // 一键备份、全部同步有没做成的：别的账号做好了，等电脑放上来
                if code == "browser_backup_part" || code == "browser_sync_part" { followUp(after: [2, 8]) }
                showToast(Texts.manageFailure(op, code: code, text: text), .warning)
            case .failed(let f):
                if f.code == "no_session" || f.code == "nohost" { refresh() }
                showToast(Texts.manageUnreached(f.code), .warning)
            }
        }
    }

    // 「Claude 墓碑」页标记套餐、来源、属于哪个 Team（Mac App 的 markCemetery）

    /// 能标：那台电脑让这台手机管理它，启动器在线（正在做别的也能标，排着队）
    func canMark(_ p: Peer) -> Bool { manageable(p) && manageOffline(p) == nil }

    /// 标一个 Claude 账号的套餐、来源、是不是配对的这个 Team 给的；account 是它在「Claude 墓碑」页上的编号，value 空的是清掉标记。电脑一次只做一样、
    /// 同一台手机两次要隔几秒（joinGap）：接着标几个的排着队，一个一个请，不用等上一个
    func markCemetery(_ account: String, _ item: HostCemetery.MarkItem, _ value: String, on p: Peer) {
        let mark = CemeteryMark(pid: p.pid, account: account, item: item)
        cemeteryMarks[mark] = CemeteryMarked(value: value)
        if !markQueue.contains(mark) { markQueue.append(mark) }
        nextMark(on: p)
    }

    /// 刚标的那一项先照它显示（空的是清掉了）：还排着、正在请的，电脑标好了、新的状态还没放上来的（最多等一分钟）；nil 照电脑放上来的
    func cemeteryMarked(_ account: String, _ item: HostCemetery.MarkItem, on p: Peer) -> String? {
        guard let m = cemeteryMarks[CemeteryMark(pid: p.pid, account: account, item: item)] else { return nil }
        guard let done = m.done else { return m.value }
        return Date().timeIntervalSince1970 - done < 60 && (status(p)?.at ?? 0) < done ? m.value : nil
    }

    /// 那台电脑没在做别的了：请排着队的下一个
    private func nextMark(on p: Peer) {
        guard managingOps[p.pid] == nil, let mark = markQueue.first(where: { $0.pid == p.pid }), let m = cemeteryMarks[mark] else { return }
        if let why = manageOffline(p) {
            dropMarks(on: p)
            showToast(why, .warning)
            return
        }
        markQueue.removeAll { $0 == mark }
        manage(.riskMark(account: mark.account, item: mark.item, value: m.value), on: p)
    }

    /// 标的那一项有结果了：标好的记下时候，没标成的不照它显示了。连不上电脑的，后面排着的也不标了
    private func noteMark(_ op: ManageOp, on p: Peer, _ r: ManageResult) {
        guard case .riskMark(let account, let item, _) = op else { return }
        let mark = CemeteryMark(pid: p.pid, account: account, item: item)
        switch r {
        case .done, .pending:
            if !markQueue.contains(mark) { cemeteryMarks[mark]?.done = Date().timeIntervalSince1970 }   // 又改了主意、还排着的先不算
        case .failed: dropMarks(on: p)
        case .refused, .consent: if !markQueue.contains(mark) { cemeteryMarks[mark] = nil }
        }
    }

    private func dropMarks(on p: Peer) {
        markQueue.removeAll { $0.pid == p.pid }
        cemeteryMarks = cemeteryMarks.filter { $0.key.pid != p.pid || $0.value.done != nil }
    }

    /// 一起恢复默认别名（Mac App「共享与同步」的「恢复默认别名…」，cca team reset-aliases）：这台电脑上这台手机看得到的、Team 给了别名的账号
    /// 都改回 Team 给的，以后跟着 Team 改。有账号在几个 Team 里都有别名时先问优先用哪个 Team 的（和电脑上的 cca 问的一样）；要改哪些由电脑上的
    /// cca 列出来、在这里问过才改（manage 收到 alias_reset 的同意）
    func resetAllAliases(on peer: Peer) {
        guard let st = status(peer) else { return }
        let multi = st.accounts.filter { $0.teamAliases.count >= 2 }
        guard !multi.isEmpty else {
            manage(.teamAliasAll(team: nil, scope: nil), on: peer)
            return
        }
        var teams: [AliasResetTeam] = []
        for a in multi {
            for t in a.teamAliases {
                if let i = teams.firstIndex(where: { $0.id == t.id }) {
                    teams[i].count += 1
                } else {
                    teams.append(AliasResetTeam(id: t.id, name: t.name, count: 1))
                }
            }
        }
        let who = multi.prefix(3).map { "\(Texts.toolName($0.tool)) 账号 \($0.name)" }.joined(separator: "、") + (multi.count > 3 ? "等" : "")
        aliasResetAsk = AliasResetAsk(peer: peer, teams: teams, message: Texts.aliasTeamsMessage(count: multi.count, who: who))
    }

    /// 电脑上问的那一句答了：同意了照它问的再请一次（这一次带着同意：启动器自己算这个账号的范围），不同意就算了
    func answer(_ ask: ManageAsk, yes: Bool) {
        manageAsk = nil
        if yes { manage(ask.op, on: ask.peer) }
    }

    /// 提示里说的账号名字（改别名、恢复默认别名、重置额度、查一个账号的用量）：手机上看到的那个；补标记为已封号、标记套餐和来源的在「Claude 墓碑」页上
    private func manageAccountName(_ op: ManageOp, on p: Peer) -> String? {
        let id: String?
        switch op {
        case .usage(_, let a): id = a
        case .rename(let a, _), .reset(let a, _), .teamAlias(let a, _), .exitTz(let a, _), .teamDropped(let a, _), .fingerprint(let a), .browserBackup(let a),
             .browserRestore(let a, _, _), .browserConfig(let a, _, _), .browserPick(let a, _, _, _), .browserKernel(let a, _): id = a
        case .reviewer(let a, _), .browserSync(let a, _), .browserSyncNow(let a): id = a
        case .reviewerKnob(let a, _, _): id = a
        case .riskBan(let a), .riskUnbanAccount(let a), .riskMark(let a, _, _): id = a
        case .cost, .remote, .inline, .lan, .reorder, .teamAliasAll, .costLine, .costReview, .fpThreshold, .sessionLimit, .browserBackupAll, .relayUse,
             .relayPrefer, .relaySpeed, .relayIPs, .relayTest, .swarmBoard, .swarmRoute, .shareList, .share, .shareLink, .unshare,
             .riskWatch, .riskIntercept, .riskSafeguard, .riskKnob, .riskDefault, .riskUnmute, .riskUnbanTomb, .schedule: id = nil
        }
        guard let id, let st = status(p) else { return nil }
        let gone = st.cemetery.map { $0.tombs + $0.retired } ?? []
        return (st.accounts.first { $0.id == id }?.name ?? gone.first { $0.id == id }?.name).flatMap { Texts.nonEmpty($0) }
    }

    /// 代理中转的几样做完了：测出来的延迟记下（「代理中转」那一块照着写）；换了中转、优选 IP 的，以前测的不算数了
    private func noteRelay(_ op: ManageOp, on p: Peer, text: String) {
        switch op {
        case .relayTest(let w): relayTested[p.pid + "|" + w.rawValue] = Texts.nonEmpty(text)
        case .relayUse(let w, _), .relayPrefer(let w), .relaySpeed(let w, _), .relayIPs(let w, _, _): relayTested[p.pid + "|" + w.rawValue] = nil
        default: break
        }
    }

    /// 那台电脑那一边「测延迟」测出来的几行（没测过、之后换过的是空的）
    func relayDelays(_ p: Peer, _ place: HostRelay.Place) -> [String] { Texts.relayDelays(relayTested[p.pid + "|" + place.rawValue] ?? "") }

    /// 隔几秒多查几次列表（delays：从现在算起的秒数）
    private func followUp(after delays: [Double]) {
        let b = backend
        Task {
            var waited = 0.0
            for d in delays {
                try? await Task.sleep(for: .seconds(d - waited))
                waited = d
                guard b === backend else { return }
                await fetch()
            }
        }
    }

    /// 同一台手机两次进同一个启动器要隔 3 秒：不够就先等一会儿（远程启动、远程管理都经它）
    private func joinGap(_ p: Peer) async {
        // 先占下自己进的时候再等：几样一起请（看板、远程管理）时一个接一个隔开，不会等完了同时进
        let now = Date()
        let at = max(now, (launcherJoined[p.pid] ?? .distantPast).addingTimeInterval(Self.joinGap))
        launcherJoined[p.pid] = at
        let wait = at.timeIntervalSince(now)
        if wait > 0 { try? await Task.sleep(for: .seconds(wait)) }
    }

    // MARK: 定时任务（Schedule.swift；Mac App「远程会话」页的「定时任务」）

    /// 隔多久再要一次（秒；跟着列表一起，有任务在跑的每次都要）：带着手里那一份的摘要，没变的电脑不再给一遍
    nonisolated static let scheduleEvery: TimeInterval = 28

    /// 有电脑有定时任务（新版的 cca）：「远程会话」页上才有「会话」「定时任务」的切换
    var scheduleOffered: Bool { peers.contains(where: hasSchedule) }
    /// 「远程会话」页现在看的（没有定时任务时是会话）；记着的（remoteMode）不改
    var remoteModeShown: RemoteMode { scheduleOffered ? remoteMode : .sessions }

    private func hasSchedule(_ p: Peer) -> Bool { status(p)?.hasSchedule == true }

    /// 看得见「定时任务」：iPad 分栏时列表一直在旁边，看着终端也算
    private var scheduleVisible: Bool { foreground && tab == .sessions && remoteModeShown == .schedule && (terminal == nil || wide) }

    /// 页上的几组：一台电脑一组（同一台电脑经几个 Team 配对的合成一组）
    var scheduleShelves: [ScheduleShelf] {
        ScheduleShelf.make(peers.filter(hasSchedule).map { p in
            ScheduleShelf.Source(peer: p, me: status(p)?.cost?.me ?? "", manageable: manageable(p), doc: schedules[p.pid],
                                 at: schedulesAt[p.pid]?.timeIntervalSince1970 ?? 0)
        })
    }

    /// 查到了状态、上面的 cca 还没有定时任务的电脑
    var scheduleMissing: [String] { peers.filter { status($0).map { !$0.off && !$0.hasSchedule } ?? false }.map(\.name) }

    /// 看得见时跟着列表一起要（fetch）；刚换过来的马上要
    private func followSchedules() {
        guard scheduleVisible else { return }
        for p in peers where hasSchedule(p) && manageable(p) {
            let live = schedules[p.pid]?.runs.contains(where: \.live) == true
            if let at = schedulesAt[p.pid], Date().timeIntervalSince(at) < (live ? 10 : Self.scheduleEvery) { continue }
            loadSchedule(p)
        }
    }

    func loadSchedule(_ p: Peer) {
        Task { await fetchSchedule(p) }
    }

    /// 「定时任务」下拉：列表和各台电脑的定时任务都再问一遍
    func refreshSchedules() async {
        await fetch()
        await withTaskGroup(of: Void.self) { g in
            for p in peers where hasSchedule(p) && manageable(p) { g.addTask { await self.fetchSchedule(p) } }
        }
    }

    /// 要一台电脑的定时任务。没要到的记下原因，上次要到的照样留着
    func fetchSchedule(_ p: Peer) async {
        guard schedulesAsking.insert(p.pid).inserted else { return }
        guard let l = listings[p.pid]?.launcher, l.info.canManage, l.usable else {
            schedulesAsking.remove(p.pid)
            schedulesAt[p.pid] = Date()
            scheduleFailures[p.pid] = manageOffline(p)
            return
        }
        let b = backend
        await joinGap(p)
        let ask = ScheduleAsk.list(have: schedules[p.pid]?.digest)
        let r = await b.schedule(peer: p, launcher: l, ask: ask)
        guard b === backend else { return }   // 中途切了演示
        schedulesAsking.remove(p.pid)
        // 下拉的那一次被系统取消了（那一页关了）：不算没要到
        if case .failed(let f) = r, f.code == "cancelled" { return }
        schedulesAt[p.pid] = Date()
        scheduleFailures[p.pid] = nil
        switch r {
        case .same: break
        case .done(_, let doc?, _): take(doc, on: p)
        default:
            // 手里的摘要不算了：下次要整个的
            if let why = scheduleWhy(ask, r, on: p) { scheduleFailures[p.pid] = why }
        }
    }

    /// 换成新的一份；正开着的那一次运行变了的，全文再要一次
    private func take(_ doc: HostSchedule, on p: Peer) {
        let old = schedules[p.pid]
        schedules[p.pid] = doc
        schedulesAt[p.pid] = Date()
        scheduleFailures[p.pid] = nil
        if let page = scheduleRunFor, page.peer.pid == p.pid, let now = doc.run(page.run.id), now != old?.run(page.run.id) { loadScheduleRun(page) }
    }

    /// 没做成的原因；列表过时了的（任务、运行、模板没了，不让管理、不让启动了）顺手刷新。做成了的是 nil
    private func scheduleWhy(_ ask: ScheduleAsk, _ r: ScheduleReply, on p: Peer) -> String? {
        switch r {
        case .refused(let code, let text):
            if ["no_template", "no_account", "denied", "no_launch"].contains(code) { refresh() }
            if ["no_task", "no_run", "no_launch"].contains(code) { schedulesAt[p.pid] = nil }
            return Texts.scheduleFailure(ask, code: code, text: text)
        case .failed(let f):
            if f.code == "no_session" || f.code == "nohost" { refresh() }
            return Texts.manageUnreached(f.code)
        case .consent: return Texts.manageFailure(.schedule(ask), code: "host_consent", text: "")
        case .same, .done, .run, .picked, .pending: return nil
        }
    }

    /// 正在请那台电脑改的定时任务的哪一样
    func scheduleAsked(_ p: Peer) -> ScheduleAsk? {
        if case .schedule(let ask)? = managingOps[p.pid] { return ask }
        return nil
    }

    /// 一个任务开着没有：正在请电脑打开、关掉的是要改成的样子
    func scheduleOn(_ t: ScheduleTask, on p: Peer) -> Bool {
        if case .turn(let id, let on)? = scheduleAsked(p), id == t.id { return on }
        return t.on
    }

    /// 请那台电脑改（打开、关掉、现在就跑、删除、合并、不要了）：和别的远程管理一样一次一样，结果在底下的提示里说。page：在一次运行的详情那一页上点的，
    /// cca 要先问的在那一页上问
    func schedule(_ ask: ScheduleAsk, on p: Peer, page: ScheduleRunPage? = nil) {
        if let why = manageBlocked(p) {
            showToast(why, .warning)
            return
        }
        guard let l = listings[p.pid]?.launcher else { return }
        managingOps[p.pid] = .schedule(ask)
        let b = backend
        Task {
            await joinGap(p)
            let r = await b.schedule(peer: p, launcher: l, ask: ask)
            guard b === backend else { return }   // 中途切了演示
            managingOps[p.pid] = nil
            defer { nextMark(on: p) }
            switch r {
            case .done(let text, let doc, let started): scheduleDone(ask, text, doc, on: p, soon: started != nil)
            case .pending:
                showToast(Texts.managePending(.schedule(ask), machine: p.name), .info)
                scheduleSoon(p, after: [8, 20])
            case .consent(let title, let question, let detail) where page != nil && page === scheduleRunFor:
                page?.ask = ScheduleRunPage.Ask(title: title, question: question, detail: detail)
            default:
                if let why = scheduleWhy(ask, r, on: p) { showToast(why, .warning) }
                if schedulesAt[p.pid] == nil { loadSchedule(p) }
            }
        }
    }

    /// 做完了：换成新的一份，底下说一句；现在就跑的过一会儿再看几次（会话要几秒才起来）
    private func scheduleDone(_ ask: ScheduleAsk, _ text: String, _ doc: HostSchedule?, on p: Peer, soon: Bool) {
        if let doc { take(doc, on: p) } else { loadSchedule(p) }
        // 同一台电脑的别的配对手里的那一份旧了
        if let shelf = scheduleShelves.first(where: { $0.peers.contains { $0.pid == p.pid } }) {
            for other in shelf.peers where other.pid != p.pid { schedulesAt[other.pid] = nil }
        }
        followSchedules()
        showToast(Texts.manageDone(.schedule(ask), machine: p.name, account: nil, text: text), .success)
        if soon { scheduleSoon(p, after: [5, 15]) }
    }

    /// 过几秒再要几次；多出来、结束了的会话列表里也看得到
    private func scheduleSoon(_ p: Peer, after seconds: [Double]) {
        let b = backend
        Task {
            var waited = 0.0
            for s in seconds {
                try? await Task.sleep(for: .seconds(s - waited))
                waited = s
                guard b === backend, scheduleVisible || scheduleRunFor != nil else { return }
                await fetchSchedule(p)
                await fetch()
            }
        }
    }

    /// 打开「新建定时任务」：preset 是照着加的现成任务，自己写的是 nil。先选上头一个合适的模板（和 Mac App 一样：话照它的工具填好），可以换
    func newScheduleTask(_ preset: SchedulePreset? = nil, on p: Peer) {
        guard let l = launcher(p) else {
            showToast(Texts.scheduleViewOnly, .warning)
            return
        }
        let d = ScheduleDraft(peer: p, preset: preset)
        if let t = scheduleTemplates(d, l).first { d.choose(t) }
        openDraft(d)
    }

    /// 打开「修改定时任务」
    func editScheduleTask(_ t: ScheduleTask, on p: Peer) {
        let d = ScheduleDraft(peer: p, original: t, preset: t.preset.flatMap { schedules[p.pid]?.preset($0) })
        if let now = launcher(p)?.info.templates.first(where: { $0.id == t.template }) { d.choose(now) }
        openDraft(d)
    }

    private func openDraft(_ d: ScheduleDraft) {
        projectsFailure[d.peer.pid] = nil
        scheduleDraft = d
        if d.fixedDir == nil, launcher(d.peer) != nil { loadProjects(d.peer) }
    }

    /// 那一页上能选的模板：能带一句话的，照现成的任务加的只列做得了它的工具的；改的时候原来的那个总列着
    func scheduleTemplates(_ d: ScheduleDraft, _ l: HostLauncher) -> [LaunchTemplate] {
        l.info.templates.filter { t in
            t.id == d.original?.template || (t.line && (d.original != nil || d.preset.map { $0.prompt(t.tool) != nil } ?? true))
        }
    }

    /// 「看看会用哪个」：照选着的模板、现在的额度排一遍（太旧的那台电脑先重新查，要等一会儿）；等着的时候换了模板的，回来的不要
    func loadSchedulePicks(_ d: ScheduleDraft) {
        guard !d.picksLoading, let t = d.template else { return }
        guard let l = listings[d.peer.pid]?.launcher, l.info.canManage else {
            d.picksError = Texts.manageUnreached("no_session")
            return
        }
        d.picksLoading = true
        d.picksError = nil
        let b = backend
        let ask = ScheduleAsk.pick(template: t.id)
        Task {
            await joinGap(d.peer)
            let r = await b.schedule(peer: d.peer, launcher: l, ask: ask)
            guard b === backend else { return }
            d.picksLoading = false
            guard d.template?.id == t.id else { return }
            switch r {
            case .picked(let p): d.take(p)
            case .pending: d.picksError = Texts.schedulePicksPending
            default: d.picksError = scheduleWhy(ask, r, on: d.peer) ?? Texts.manageUnreached("timeout")
            }
        }
    }

    /// 存好那一页上的任务。那台电脑说不行时把原因写在那一页上，接着改；存好了关掉那一页、底下说一句
    func saveScheduleTask(_ d: ScheduleDraft) {
        guard !d.saving, d.lacks == nil else { return }
        let c = d.change
        if d.original != nil, c == ScheduleChange() {
            scheduleDraft = nil
            return
        }
        let p = d.peer
        if let why = manageBlocked(p) {
            d.error = why
            return
        }
        guard let l = listings[p.pid]?.launcher else { return }
        let ask = d.original.map { ScheduleAsk.edit(task: $0.id, c) } ?? .add(c)
        d.saving = true
        d.error = nil
        managingOps[p.pid] = .schedule(ask)
        let b = backend
        Task {
            await joinGap(p)
            let r = await b.schedule(peer: p, launcher: l, ask: ask)
            guard b === backend else { return }   // 中途切了演示
            managingOps[p.pid] = nil
            defer { nextMark(on: p) }
            d.saving = false
            let open = scheduleDraft === d
            switch r {
            case .done(let text, let doc, _):
                if open { scheduleDraft = nil }
                scheduleDone(ask, text, doc, on: p, soon: false)
            case .pending:
                if open { scheduleDraft = nil }
                showToast(Texts.managePending(.schedule(ask), machine: p.name), .info)
                scheduleSoon(p, after: [8, 20])
            default:
                let why = scheduleWhy(ask, r, on: p) ?? Texts.manageUnreached("timeout")
                // 那一页已经关了的在底下说
                if open { d.error = why } else { showToast(Texts.scheduleNotSaved(d.name) + why, .warning) }
            }
        }
    }

    /// 打开一次运行的详情：先显示列表里的那一份，全文再要一次
    func openScheduleRun(_ r: ScheduleRun, on p: Peer) {
        let page = ScheduleRunPage(peer: p, run: r)
        scheduleRunFor = page
        loadScheduleRun(page)
    }

    func loadScheduleRun(_ page: ScheduleRunPage) {
        Task { await fetchScheduleRun(page) }
    }

    /// 要全文（打开时、这一次又变了、下拉）；正在要的时候又要了，这一次回来再要一次。看不到账号的那几次只有列表里的那些
    func fetchScheduleRun(_ page: ScheduleRunPage) async {
        if page.run.hidden {
            if let now = schedules[page.peer.pid]?.run(page.run.id) { page.take(now) }
            return
        }
        if page.loading {
            page.again = true
            return
        }
        page.loading = true
        defer { page.loading = false }
        repeat {
            page.again = false
            guard let l = listings[page.peer.pid]?.launcher, l.info.canManage else {
                page.error = Texts.manageUnreached("no_session")
                return
            }
            let b = backend
            await joinGap(page.peer)
            let ask = ScheduleAsk.log(run: page.run.id)
            let r = await b.schedule(peer: page.peer, launcher: l, ask: ask)
            guard b === backend else { return }   // 中途切了演示
            if case .run(let now) = r { page.take(now) } else if let why = scheduleWhy(ask, r, on: page.peer) { page.error = why }
        } while page.again && scheduleRunFor === page
    }

    /// 详情那一页上 cca 问的（不要这些改动了）：同意了带着同意再请一次
    func answerScheduleDrop(_ page: ScheduleRunPage, yes: Bool) {
        page.ask = nil
        if yes { schedule(.drop(run: page.run.id, granted: true), on: page.peer, page: page) }
    }

    /// 接着看一次运行的会话（还开着的）：打开它的终端。列表里还没有它的（刚起来）照刚启动的那样接
    func openScheduleSession(_ r: ScheduleRun, on p: Peer) {
        guard let sid = r.sid else { return }
        scheduleRunFor = nil
        if let s = listings[p.pid]?.sessions.first(where: { $0.sid == sid }) {
            attach(s, on: p, readOnly: false)
            return
        }
        openFresh(sid, SessionInfo(machine: p.name, tool: r.tool ?? "", name: r.accountName ?? "", cwd: r.dir ?? "",
                                   since: r.beganEpoch ?? Date().timeIntervalSince1970, viewOnly: false, aid: "", topic: r.name), on: p)
    }

    /// 结束了的会话请电脑续接（「会话与评审」里的「续接」同一路）；接不了的是 nil
    func scheduleSession(_ r: ScheduleRun, on p: Peer) -> PastSession? {
        guard let resume = r.resume, let tool = r.tool, resumer(p) != nil else { return nil }
        return PastSession(peer: p, tool: tool, resume: resume, topic: r.name, dir: r.dir)
    }

    // MARK: 多账号协作的看板、判别器（Swarm.swift；Mac App「协作」一节的「看板」「判别器…」）

    /// 能看这次协作的看板：领队的会话（说明里的 swarm）、电脑让这台手机管理它（看板经远程管理要，启动器自己答）
    func canOpenBoard(_ s: RemoteSession, on p: Peer) -> Bool {
        s.info.swarm.map { !$0.worker } == true && manageable(p)
    }

    /// 打开「看板」那一页（领队那一行的长按菜单、右滑的「看板」）
    func openBoard(_ s: RemoteSession, on p: Peer) {
        guard canOpenBoard(s, on: p), let tag = s.info.swarm else { return }
        let page = SwarmBoardPage(peer: p, swarm: tag.id, lead: Texts.sessionName(s))
        boardFor = page
        loadBoard(page)
    }

    /// 领队的说明里这次协作的看板最新一条的编号（领队不在列表里了是 nil）
    private func boardMark(_ page: SwarmBoardPage) -> Int? {
        listings[page.peer.pid]?.sessions.first { $0.info.swarm?.id == page.swarm && $0.info.swarm?.worker == false }?.info.swarm?.board
    }

    /// 要看板（打开时、领队的说明里看板的编号变了、下拉刷新）：最新的最多 60 条；正在要的时候又要了，这一次回来再要一次
    func loadBoard(_ page: SwarmBoardPage) {
        Task { await fetchBoard(page) }
    }

    func fetchBoard(_ page: SwarmBoardPage) async {
        if page.loading {
            page.again = true
            return
        }
        page.loading = true
        defer { page.loading = false }
        repeat {
            page.again = false
            guard let l = listings[page.peer.pid]?.launcher, l.info.canManage else {
                page.error = Texts.manageUnreached("no_session")
                return
            }
            let b = backend
            await joinGap(page.peer)
            let r = await b.swarm(peer: page.peer, launcher: l, op: .swarmBoard(swarm: page.swarm, since: nil, entry: nil))
            guard b === backend else { return }   // 中途切了演示
            switch r {
            case .board(let doc):
                page.board = doc
                page.error = nil
            case .refused(let code, let text):
                page.error = Texts.manageFailure(.swarmBoard(swarm: page.swarm, since: nil, entry: nil), code: code, text: text)
            case .failed(let f):
                page.error = Texts.manageUnreached(f.code)
            case .entry, .route:
                page.error = Texts.swarmUnreadable
            }
        } while page.again && boardFor === page
    }

    /// 看板上一条的全文：展开（向电脑要这一条）、收起
    func toggleBoardEntry(_ page: SwarmBoardPage, _ e: BoardEntry) {
        if page.opened[e.n] != nil {
            page.opened[e.n] = nil
            return
        }
        guard e.full, !page.fetching.contains(e.n) else { return }
        guard let l = listings[page.peer.pid]?.launcher, l.info.canManage else {
            page.fullErrors[e.n] = Texts.manageUnreached("no_session")
            return
        }
        page.fetching.insert(e.n)
        page.fullErrors[e.n] = nil
        let b = backend
        let op = ManageOp.swarmBoard(swarm: page.swarm, since: nil, entry: e.n)
        Task {
            await joinGap(page.peer)
            let r = await b.swarm(peer: page.peer, launcher: l, op: op)
            guard b === backend else { return }
            page.fetching.remove(e.n)
            switch r {
            case .entry(let x) where x.n == e.n:
                page.opened[e.n] = Texts.nonEmpty(x.fullText) ?? x.text
            case .refused(let code, let text):
                page.fullErrors[e.n] = Texts.manageFailure(op, code: code, text: text)
            case .failed(let f):
                page.fullErrors[e.n] = Texts.manageUnreached(f.code)
            default:
                page.fullErrors[e.n] = Texts.swarmUnreadable
            }
        }
    }

    /// 能看、改判别器的偏好表：电脑让这台手机管理它，那台电脑上的 cca 能开协作（账号的状态里的 swarm）
    func canOpenRoute(_ p: Peer) -> Bool {
        manageable(p) && (status(p)?.swarm ?? 0) >= 1
    }

    /// 打开「判别器」那一页（那台电脑的「⋯」菜单里的「判别器…」）
    func openRoute(on p: Peer) {
        guard canOpenRoute(p) else { return }
        let page = SwarmRoutePage(peer: p)
        routeFor = page
        loadRoute(page)
    }

    /// 要偏好表（打开时、下拉刷新）
    func loadRoute(_ page: SwarmRoutePage) {
        guard !page.loading, !page.saving else { return }
        page.loading = true
        Task {
            _ = await routeOp(page, .show)
            page.loading = false
        }
    }

    /// 保存正在改的那一类（cca swarm route --set）：做完照电脑回的那一份显示，底下说改成了什么；没改成的原因写在这一页上，接着改
    func saveRoute(_ page: SwarmRoutePage) {
        guard let k = page.editing, page.changed, !page.saving else { return }
        let models = page.picked.map(\.spec)
        page.saving = true
        Task {
            if let r = await routeOp(page, .set(kind: k, models: models)) {
                page.cancel()
                if let now = r.kind(k) { showToast(Texts.swarmRouteSaved(now), .success) }
            }
            page.saving = false
        }
    }

    /// 回到 cca 默认的（cca swarm route --reset）
    func resetRoute(_ page: SwarmRoutePage) {
        guard page.route?.custom == true, !page.saving else { return }
        page.saving = true
        Task {
            if let r = await routeOp(page, .reset) {
                page.cancel()
                showToast(Texts.swarmRouteReset(r), .success)
            }
            page.saving = false
        }
    }

    /// 请电脑看、改偏好表：要到了换上、清掉原因，交出那一份；没要到的原因写在这一页上
    private func routeOp(_ page: SwarmRoutePage, _ change: SwarmRouteChange) async -> SwarmRoute? {
        guard let l = listings[page.peer.pid]?.launcher, l.info.canManage else {
            page.error = Texts.manageUnreached("no_session")
            return nil
        }
        let b = backend
        await joinGap(page.peer)
        let op = ManageOp.swarmRoute(change)
        let r = await b.swarm(peer: page.peer, launcher: l, op: op)
        guard b === backend else { return nil }
        switch r {
        case .route(let x):
            page.route = x
            page.error = nil
            return x
        case .refused(let code, let text):
            page.error = Texts.manageFailure(op, code: code, text: text)
        case .failed(let f):
            page.error = Texts.manageUnreached(f.code)
        case .board, .entry:
            page.error = Texts.swarmUnreadable
        }
        return nil
    }

    // MARK: 会话共享（Share.swift；Mac App 的「共享…」）

    /// 能把这个会话共享给别人：电脑说它能共享（会话的说明里的 share，只给能操作的配对），那台电脑让这台手机管理它（共享经远程管理请它做）
    func canOpenShare(_ s: RemoteSession, on p: Peer) -> Bool { s.info.canShare && manageable(p) }

    /// 打开「共享会话」那一页（会话那一行的长按菜单、终端的菜单）
    func openShare(_ s: RemoteSession, on p: Peer) {
        guard canOpenShare(s, on: p) else { return }
        let page = SharePage(peer: p, session: s)
        shareFor = page
        loadShare(page)
    }

    func loadShare(_ page: SharePage) {
        Task { await fetchShare(page) }
    }

    /// 问一次能共享给谁、共享给了谁：打开时、改了以后、会话的说明里给了几个变了、下拉刷新、开着这一页时隔一会儿（有人打开了链接、开始看了）
    func fetchShare(_ page: SharePage) async {
        guard !page.loading, !page.ended else { return }
        page.loading = true
        defer { page.loading = false }
        let since = page.changes, op = ManageOp.shareList(session: page.session.sid)
        switch await shareOp(page, op) {
        case nil: break   // 中途切了演示
        case .list(let s)?: page.take(s, since: since)
        case .refused(let code, let text)?:
            if code == "no_session" { page.gone() } else { page.membersError = Texts.manageFailure(op, code: code, text: text) }
        case .failed(let f)?: page.membersError = Texts.manageUnreached(f.code)
        case .done?, .pending?, .consent?: page.membersError = Texts.shareUnreadable
        }
    }

    /// 共享给挑中的几台：只能看的马上就好；让它们操作的，电脑上的 cca 先问（page.ask），点了同意才做
    func share(_ page: SharePage) {
        guard page.canShare else { return }
        changeShare(page, .share(session: page.session.sid, to: page.picked, control: page.control, life: page.life, granted: false))
    }

    /// 给 Team 外面的人开一个只能看的链接（电脑上的 cca 先问）。链接只在内存里，关掉这一页就没有了
    func makeShareLink(_ page: SharePage) {
        guard page.canMakeLink else { return }
        changeShare(page, .shareLink(session: page.session.sid, life: page.linkLife, granted: false))
    }

    /// 停止其中一个：对方正看着的马上断开，还没人打开的链接马上作废
    func stopShare(_ page: SharePage, _ s: SessionShare) { changeShare(page, .unshare(id: s.id)) }

    /// 电脑上问的那一句答了：同意了带着同意再请一次，不同意就算了
    func answerShare(_ page: SharePage, _ ask: ShareAsk, yes: Bool) {
        page.ask = nil
        if yes { changeShare(page, ask.op) }
    }

    /// 请电脑共享、停止共享：做成了什么、没做成的原因写在那一页上（那一页已经关了的在底下的提示里说）
    private func changeShare(_ page: SharePage, _ op: ManageOp) {
        guard !page.busy, !page.ended else { return }
        page.busy = true
        page.done = nil
        page.error = nil
        Task {
            let r = await shareOp(page, op)
            page.busy = false
            guard let r else { return }
            switch r {
            case .done(let text, let shares, let link):
                page.take(shares)
                if let link {
                    page.made(link)
                } else {
                    if case .share = op { page.shared() }
                    sayShare(page, Texts.nonEmpty(text) ?? "已" + Texts.manageWhat(op), ok: true)
                }
            case .consent(let title, let question, let detail):
                switch op {
                case .share(let s, let to, let control, let life, false):
                    page.ask = ShareAsk(op: .share(session: s, to: to, control: control, life: life, granted: true), title: title, question: question, detail: detail)
                case .shareLink(let s, let life, false):
                    page.ask = ShareAsk(op: .shareLink(session: s, life: life, granted: true), title: title, question: question, detail: detail)
                default:
                    sayShare(page, Texts.manageFailure(op, code: "host_consent", text: ""), ok: false)
                }
                return   // 还没做，不用再查
            case .refused(code: "no_session", text: _):
                page.gone()   // 那一页上写着结束了
                if shareFor !== page { sayShare(page, Texts.shareEnded, ok: false) }
            case .refused(let code, let text):
                sayShare(page, Texts.manageFailure(op, code: code, text: text), ok: false)
                loadShare(page)   // 几台里有没成的，别的已经好了；已经没有了的那一个：都再看一遍
            case .pending:
                sayShare(page, Texts.managePending(op, machine: page.peer.name), ok: true)
            case .failed(let f):
                sayShare(page, Texts.manageUnreached(f.code), ok: false)
                loadShare(page)
            case .list:
                sayShare(page, Texts.shareUnreadable, ok: false)
            }
            followUp(after: [2, 8])   // 会话那一行里的「正在共享」跟着变
        }
    }

    /// 做成了什么、没做成的原因：写在那一页上；那一页已经关了的在底下的提示里说
    private func sayShare(_ page: SharePage, _ text: String, ok: Bool) {
        if shareFor !== page {
            showToast(ok ? "「\(page.peer.name)」：" + text : text, ok ? .success : .warning)
        } else if ok {
            page.done = text
        } else {
            page.error = text
        }
    }

    /// 请那台电脑做共享的一样，等它回话；中途切了演示是 nil
    private func shareOp(_ page: SharePage, _ op: ManageOp) async -> ShareReply? {
        guard let l = listings[page.peer.pid]?.launcher, l.info.canManage else { return .failed(RemoteFailure("no_session")) }
        let b = backend
        await joinGap(page.peer)
        let r = await b.sharing(peer: page.peer, launcher: l, op: op)
        return b === backend ? r : nil
    }

    /// 开着的「共享会话」那一页跟着刚查到的列表：会话不在了就是结束了；说明里给了几个和看到的不一样，再问一次
    private func followShare(_ page: SharePage) {
        guard let l = listings[page.peer.pid], l.failure == nil else { return }
        let s = l.sessions.first { $0.sid == page.session.sid }
        page.missing = s == nil
        if let s, s.info.shared != page.shares.count, !page.busy { loadShare(page) }
    }

    // MARK: 终端

    /// 接入一个会话，显示它的终端（推到现在这一页的导航里；账号页里点的，返回时回到账号页）。和 Mac App 的 attachRemote 一样：这个会话已经有
    /// 一个还接着的终端（iPad 分栏里显示着的）、要的又是同一种接法（操作 / 只看）的，用它就行，不再接一次；它的终端已经断开、结束了，或者要换
    /// 一种接法：原地换成新的（原来的断开）。别的照 present：iPhone 上显示着的那个断开，iPad 分栏满了换掉正在用的那一格
    func attach(_ s: RemoteSession, on peer: Peer, readOnly: Bool) {
        let viewing = readOnly || s.info.viewOnly
        let old = openTerminal(for: s.sid, on: peer.pid)
        if let old, !old.isClosed, old.readOnly == viewing {
            old.adopt(s)
            show(old)
            return
        }
        present(TerminalSession(backend: backend, peer: peer, session: s, readOnly: viewing), replacing: old)
    }

    /// 这个会话在 App 里开着的终端（断开了、结束了但还显示着的也算）
    func openTerminal(for sid: String, on pid: String) -> TerminalSession? {
        terminals.first { $0.peer.pid == pid && $0.session.sid == sid }
    }

    /// 显示新接的一个终端（attach、launch）：iPhone 上换掉显示着的那个；iPad 分栏时放进「远程会话」右边，没满接在后面，满了换掉正在用的
    /// 那一格（没有正在用的换最后一格）。replacing：这个会话原来的终端（换一种接法、断了以后再点）：原地换上。换下来的都断开
    private func present(_ t: TerminalSession, replacing old: TerminalSession? = nil) {
        // 贴图片的结果（没贴上的原因）在底下的提示里说
        t.onPasted = { [weak self] r in self?.pasted(r) }
        // 按键送不到程序时按了 Ctrl+C（只看的、断着、结束了）：关掉它，和菜单里的「断开」「关闭」一样
        t.onCtrlC = { [weak self, weak t] in if let t { self?.closeTerminal(t) } }
        var next = terminals
        if let old, let i = next.firstIndex(where: { $0 === old }) {
            next[i] = t
        } else if !wide || next.isEmpty {
            next = [t]
        } else if next.count < deckCells {
            next.append(t)
        } else {
            let i = terminal.flatMap { f in next.firstIndex { $0 === f } } ?? next.count - 1
            next[i] = t
        }
        let gone = terminals.filter { o in !next.contains { $0 === o } }
        terminals = next
        show(t)
        detach(gone)
    }

    /// 显示一个接着的终端：推到现在这一页的导航里（iPhone 上接着的只有显示着的那一个，点了通知回到它时就是它）。iPad 分栏时用它那一格，
    /// 换到「远程会话」
    func show(_ t: TerminalSession) {
        guard terminals.contains(where: { $0 === t }) else { return }
        if wide {
            terminalTab = .sessions
            tab = .sessions
        } else {
            terminalTab = tab
        }
        terminal = t
        t.nudge()
        if wide { t.showKeyboard() }   // 已经显示着的那一格接键盘（刚放进去的那一格出来时自己接）
    }

    /// 从终端返回（iPhone：导航里那一页退回去了；点了额度的通知、小组件要换到总览）：断开它（会话在电脑上照常运行），回到列表。
    /// iPad 分栏时终端一直在右边，不用返回（变宽时导航里那一页收起来也会到这里：不做事）
    func leaveTerminal() {
        guard !wide, let t = terminal else { return }
        detach([t])
    }

    /// 正看着终端（不自己弹新手教程这些）：iPad 分栏时是在「远程会话」页、右边有终端
    var viewingTerminal: Bool { wide ? (tab == .sessions && !terminals.isEmpty) : terminal != nil }

    /// iPad 分栏里点了一格（或者它接了键盘）：键盘打的字进它，算正在用的那一格
    func focus(_ t: TerminalSession) {
        guard wide, terminal !== t, terminals.contains(where: { $0 === t }) else { return }
        terminal = t
    }

    /// ⇧⌘] / ⇧⌘[（Mac App 的「下一个 / 上一个远程会话」）：iPad 分栏时换正在用的那一格（到头了转回来）。iPhone 上只接着显示着的那一个，
    /// 没得换（菜单里是灰的）
    func cycleTerminals(by step: Int) {
        guard canCycleTerminals else { return }
        let n = terminals.count
        let now = terminal.flatMap { t in terminals.firstIndex { $0 === t } }
        show(terminals[now.map { (($0 + step) % n + n) % n } ?? (step > 0 ? 0 : n - 1)])
    }

    /// 有可换的终端（⇧⌘] / ⇧⌘[）：iPad 分栏里显示着不止一个
    var canCycleTerminals: Bool { wide && terminals.count > 1 }

    /// iPad 分栏里两格对调位置（按住一格的标题栏拖到另一格上；Mac App 是在页顶那一排里拖着换位置）：先后就是位置，正在用的那一格
    /// 照旧是它、照样接着。只在分栏时有（iPhone 上只有一个）
    func swapTerminals(_ a: TerminalSession, _ b: TerminalSession) {
        guard wide, a !== b, let i = terminals.firstIndex(where: { $0 === a }), let j = terminals.firstIndex(where: { $0 === b }) else { return }
        var next = terminals
        next.swapAt(i, j)
        terminals = next
    }

    /// 和前一格（-1）、后一格（+1）对调（每一格的菜单里的「往前挪一格」「往后挪一格」：不用拖也排得了，和 Mac App 的「左移」「右移」一样）；
    /// 到头了不动
    func stepTerminal(_ t: TerminalSession, by step: Int) {
        guard step != 0, let i = terminals.firstIndex(where: { $0 === t }), terminals.indices.contains(i + step) else { return }
        swapTerminals(t, terminals[i + step])
    }

    /// iPad 分栏里正拖着换位置的那一格（开始拖时记下，`DeckDraggable`）：只有拖着它的时候别的格子才亮、才收（别的 App 拖来的字、拖回它自己身上的不算）。
    /// 拖到半路取消的不会告诉谁，留下的可能是上一回的：落下时照拖着的字再核对一遍（dropDeck），所以它只管亮不亮
    @ObservationIgnored var deckDragging: UUID?

    /// 拖着的那一格带的字（`DeckDrag.tag`）是开着的哪一格：别的字、已经关掉了的是 nil
    func deckTerminal(tagged text: String) -> TerminalSession? {
        guard let id = DeckDrag.id(text) else { return nil }
        return terminals.first { $0.id == id }
    }

    /// 拖着的一格落到了 target 那一格上：两格对调。带的字不是拖着的一格的、拖的是它自己、已经关掉了的不动
    func dropDeck(_ text: String?, on target: UUID) {
        deckDragging = nil
        guard let text, let from = deckTerminal(tagged: text), let to = terminals.first(where: { $0.id == target }) else { return }
        swapTerminals(from, to)
    }

    /// 全屏显示看着的终端，或者退出全屏（terminalFullScreen）。没在看终端时不能全屏
    func setTerminalFullScreen(_ on: Bool) {
        terminalFullScreen = on && viewingTerminal
    }

    /// 终端的菜单、接着键盘时的 ⌘⏎：全屏显示 / 退出全屏
    func toggleTerminalFullScreen() {
        setTerminalFullScreen(!terminalFullScreenShown)
    }

    /// 分栏的格子少了：留下正在用的那一格和前面的几格，别的断开
    private func fitDeck() {
        guard terminals.count > deckCells else { return }
        var keep = Array(terminals.prefix(deckCells))
        if let f = terminal, !keep.contains(where: { $0 === f }) { keep[keep.count - 1] = f }
        detach(terminals.filter { t in !keep.contains { $0 === t } })
    }

    /// 断开并关掉一个终端（不说是哪个就是显示着的那个；会话在电脑上照常运行）：iPhone 上回到列表，iPad 分栏里拿掉那一格
    func closeTerminal(_ which: TerminalSession? = nil) {
        guard let t = which ?? terminal, terminals.contains(where: { $0 === t }) else { return }
        detach([t])
    }

    /// 断开这几个终端（会话在电脑上照常运行），拿掉：正在用的在里面时，iPad 分栏换成剩下的头一格，iPhone 上回到列表（回到列表就接着
    /// 定时查）。之后的头一次查列表等一会儿（settleUntil，fetch 里等）：马上查的话服务器可能还没看到这一头断开，列表上还算着这台手机的
    /// 那一处接入（「另有 1 处接入」）；结束了的会话也是那时不再列。iPad 分栏时列表一直在查，这里另查一次
    private func detach(_ gone: [TerminalSession]) {
        guard !gone.isEmpty else { return }
        for t in gone { t.close() }
        settleUntil = Date().addingTimeInterval(Self.detachSettle)
        terminals.removeAll { t in gone.contains { $0 === t } }
        if let f = terminal, gone.contains(where: { $0 === f }) { terminal = wide ? terminals.first : nil }
        if !viewingTerminal { terminalFullScreen = false }
        if wide { refresh() }
    }

    /// 断开终端以后等多久再查列表（detach）：服务器要看到这一头的连接关了，才不再算它那一处接入
    nonisolated static let detachSettle: TimeInterval = 1
    @ObservationIgnored private var settleUntil: Date?

    private func closeAllTerminals() {
        for t in terminals { t.close() }
        terminals = []
        terminal = nil
        terminalFullScreen = false
    }

    /// 结束一个会话（列表里的「结束会话」，先问过一句；能操作的配对，远程启动的、终端里起的都行）：开着它能操作、接着的终端时用那个终端结束；不然在后台接上它（不显示，
    /// 照远程启动的大小），接上了就结束、断开。20 秒还没结束成（电脑没回应、接不上）说一声
    func end(_ s: RemoteSession, on peer: Peer) {
        guard s.info.canEnd, !endingSessions.contains(s.sid) else { return }
        if let t = openTerminal(for: s.sid, on: peer.pid), t.canEnd, t.isOpen {
            t.end()
            return
        }
        endingSessions.insert(s.sid)
        let b = backend
        let t = TerminalSession(backend: b, peer: peer, session: s, readOnly: false)
        let size = TerminalGrid.forLaunch
        t.sized(cols: size.cols, rows: size.rows)
        Task {
            for _ in 0..<100 {
                if !t.ending, t.isOpen { t.end() }
                if t.isClosed || b !== backend { break }
                try? await Task.sleep(for: .milliseconds(200))
            }
            var why: String?
            if case .closed(let w) = t.state { why = w }
            let done = t.ending || why == "ended" || why == "gone"
            t.close()
            guard b === backend else { return }
            endingSessions.remove(s.sid)
            refresh()
            if done {
                showToast("已结束「\(Texts.sessionName(s))」", .success)
            } else {
                showToast("没能结束「\(Texts.sessionName(s))」：" + (why.map(Texts.closed) ?? "电脑没有响应，请稍后再试"), .warning)
            }
        }
    }

    /// 给会话起别名（列表里长按的「重命名…」，和 Mac App 的 renameRemote 一样）：经服务器接上它那台电脑上的宿主说一句（不接进会话），
    /// 宿主改好了回话；别名记在会话里，电脑上的列表、Mac App、别的手机都照它显示。空的是去掉别名。改好了再查一次列表（宿主那头的说明
    /// 一秒以内重新放上来）
    func rename(_ s: RemoteSession, on peer: Peer, alias: String) {
        guard s.info.canRename, !renamingSessions.contains(s.sid) else { return }
        renamingSessions.insert(s.sid)
        let b = backend
        Task {
            let r = await b.rename(peer: peer, session: s, alias: alias)
            guard b === backend else { return }
            renamingSessions.remove(s.sid)
            switch r {
            case .done(let now):
                showToast(now.isEmpty ? "已去掉「\(Texts.sessionTitle(s))」的别名" : "已改名为「\(now)」", .success)
                try? await Task.sleep(for: .milliseconds(1500))
                guard b === backend else { return }
                refresh()
            case .failed(let f):
                showToast("没能改名：" + Texts.renameFailure(f.code), .warning)
            }
        }
    }

    /// 宿主说贴来的图片怎么样了、这一头没送出去的原因：贴上了不说（会话里的程序自己显示贴了一张图），没贴上的说为什么（和 Mac App 一样）
    func pasted(_ r: ImagePaste) {
        guard r != .pasted else { return }
        showToast(Texts.pasteFailure(r), .warning)
    }

    /// 点了通知：回到那个会话的终端。开着它的终端（还接着的）就换过去；没开着、断了的接上（会话还在、那台电脑在线时）
    func reopen(peer pid: String, sid: String, readOnly: Bool) {
        asked += 1
        bring(peer: pid, sid: sid, readOnly: readOnly)
    }

    /// 回到一个会话的终端（reopen、restore）：开着它的终端（还接着的）就换过去；没开着、断了的等列表查到它，接上（会话还在、那台电脑在线时）。
    /// restoring：每一步先看用户这期间自己打开了别的没有（untouched），打开了就不接了
    private func bring(peer pid: String, sid: String, readOnly: Bool, restoring: Bool = false) {
        if let t = openTerminal(for: sid, on: pid), !t.isClosed {
            show(t)
            return
        }
        let b = backend
        Task {
            // 刚启动（点通知把 App 打开的、被系统关掉以后再打开的）时列表还没查过、正在查：等一等
            for i in 0..<5 {
                guard b === backend, !restoring || untouched else { return }
                if let p = (peers + shares).first(where: { $0.pid == pid }), let s = listings[pid]?.sessions.first(where: { $0.sid == sid }) {
                    if s.attachable { attach(s, on: p, readOnly: readOnly) }
                    return
                }
                if i > 0 { try? await Task.sleep(for: .seconds(1)) }
                await fetch()
            }
        }
    }

    /// App 回到前台（系统设置里的通知开关可能改过：Pusher 对一对登记）。开着的终端各看一眼（Attachment.nudge：还接着的照旧，
    /// 挂起时断了的马上重新接上，放弃了的从头再试）
    func becameActive() {
        letGo()
        Pusher.shared.sync()
        foreground = true
        for t in terminals { t.nudge() }
        updatePolling()   // 没在看终端：马上查一次
    }

    /// 切到后台、锁屏：开着终端时向系统多要一会儿（holdOn）
    func wentBackground() {
        foreground = false
        updatePolling()
        for t in terminals { t.asleep() }
        if terminals.contains(where: { !$0.isClosed }) { holdOn() }
    }

    /// 切到后台时向系统多要的那一会儿（beginBackgroundTask，iOS 给 30 秒上下）：这段时间里终端照常收发、心跳照说，很快切回来时还接着、
    /// 画面也是新的。时间到了系统挂起 App，挂起时系统会收走它的连接（模拟器里挂起十几秒回来就没了；宿主那头 60 秒没听到这一头也断开）：
    /// 再晚回来是 becameActive 让它马上重新接上（TerminalSession.nudge：画面宿主重放，接上前的几秒终端上面不说断了）
    @ObservationIgnored private var keepAlive = UIBackgroundTaskIdentifier.invalid

    private func holdOn() {
        guard keepAlive == .invalid else { return }
        keepAlive = UIApplication.shared.beginBackgroundTask(withName: "远程会话") { [weak self] in self?.letGo() }
    }

    private func letGo() {
        guard keepAlive != .invalid else { return }
        UIApplication.shared.endBackgroundTask(keepAlive)
        keepAlive = .invalid
    }

    // MARK: 被系统关掉以后

    /// 正看着的终端（配对的编号、会话、只看）：RootView 记进场景的状态（@SceneStorage）。App 在后台被系统关掉（内存紧张时；用户自己
    /// 划掉的系统不留这一份）、下次打开时照它接上、显示出来（restore），像没关过一样。没在看终端、演示模式里是空的
    var viewedTerminalMark: String {
        guard !isDemo, viewingTerminal, let t = terminal, !t.isClosed else { return "" }
        return [t.peer.pid, t.session.sid, t.readOnly ? "1" : "0"].joined(separator: " ")
    }

    /// 截图、界面测试（-screen、-test-…）时不照上次的接（CcaApp 设）
    @ObservationIgnored var restorable = true
    @ObservationIgnored private var restoreTried = false

    /// 打开以后头一次到前台（RootView）：上次被系统关掉以前正看着的那个终端（viewedTerminalMark）照样接上、显示出来
    /// （和点了通知一样等列表：bring；会话已经不在了就算了）。用户先自己打开了别的（点了通知、小组件、会话）就不接，等列表的那几秒里
    /// 点了的也照用户点的
    func restore(_ mark: String) {
        guard !restoreTried else { return }
        restoreTried = true
        let f = mark.split(separator: " ").map(String.init)
        guard restorable, !isDemo, f.count == 3, untouched else { return }
        bring(peer: f[0], sid: f[1], readOnly: f[2] == "1", restoring: true)
    }

    /// 用户自己要打开的（点了通知、小组件、配对的链接：reopen、open、openAccount、openOverview）有几次：restore 只在这以前接回
    @ObservationIgnored private var asked = 0

    /// 打开以后用户还没自己打开什么：没点过通知、小组件、链接（asked），也没开着终端
    private var untouched: Bool { asked == 0 && terminals.isEmpty }
}

/// 一个开着的终端：哪个会话、连接的状态、会话的内容简介。画面（SwiftTerm 的视图）在 TerminalSurface 里，这里只管字节进出
@MainActor
@Observable
final class TerminalSession: Identifiable, Hashable {
    nonisolated static func == (a: TerminalSession, b: TerminalSession) -> Bool { a === b }
    nonisolated func hash(into h: inout Hasher) { h.combine(ObjectIdentifier(self)) }

    let id = UUID()
    let peer: Peer
    /// 接着的会话（列表里新查到的说明照 adopt 换上：名字、能不能结束……）
    private(set) var session: RemoteSession
    let readOnly: Bool
    private(set) var state: Attachment.State = .connecting
    /// 接着、直接连着那台电脑（局域网直连）：终端的菜单里说一句
    private(set) var direct = false
    private(set) var exitCode: Int32?
    /// 宿主说的内容简介（TOPIC：接上时说一次、变了再说）；还没说过（旧版的宿主、正在接）是 nil
    private(set) var hostTopic: String?
    /// 并行评审（宿主说的 REVIEW，接上时有就说、变了再说；只看的也收得到）：等着定交不交的意见（Review.pending：Codex、Antigravity 的会话）、
    /// 谁在评（Review.by：开着评审的会话）；没开、没有、还没说是 nil。每次接上时先清掉（断着的时候别处定过了的话宿主不再说），宿主那时还有的接着就说
    private(set) var review: Review?
    /// 点了「交给 …」「不交」「评审从头开始」、等宿主回话（那两个按钮先灰着）
    private(set) var reviewDeciding = false
    /// 定了以后宿主回的那一句（ReviewStrip 在那一排说，过 reviewSaidFor 秒收起）
    private(set) var reviewSaid: String?
    @ObservationIgnored private var reviewSaidTask: Task<Void, Never>?
    /// 定了以后那一句说多久（秒）
    static let reviewSaidFor = 4.0
    @ObservationIgnored private let backend: Backend
    @ObservationIgnored private var link: TerminalLink?
    /// 终端的字节交给谁（TerminalSurface 接上以后设）：at 不是 nil 的是回放的一段，会话照这么大时写的（Attachment.onPast：终端先排成
    /// 这么大再画）。接上之前来的照先后攒着（一共最多 1 MB）
    @ObservationIgnored var sink: ((Bytes, (cols: Int, rows: Int)?) -> Void)? {
        didSet {
            guard let sink, !pending.isEmpty else { return }
            for p in pending { sink(p.bytes, p.at) }
            pending = []
            pendingBytes = 0
        }
    }
    @ObservationIgnored private var pending: [(bytes: Bytes, at: (cols: Int, rows: Int)?)] = []
    @ObservationIgnored private var pendingBytes = 0
    /// 刚远程启动的会话：头一次接入时服务器上可能还没有它（Attachment 的 fresh）；重新接入时不算
    @ObservationIgnored private var fresh: Bool
    @ObservationIgnored var surface: AnyObject?
    /// 会话现在的大小（新的宿主说的）：nil 是没说，会话照这台手机的窗口排
    @ObservationIgnored private(set) var hostSize: (cols: Int, rows: Int)?
    /// 宿主说了会话的大小交给谁（TerminalSurface 接上以后设）
    @ObservationIgnored var sizeSink: ((Int, Int) -> Void)?
    /// 接上过（断了又接上时先把终端复位）
    @ObservationIgnored private var everOpen = false
    /// 回到前台以后的几秒（nudge）：挂起时断了的这会儿正重新接上，终端上面先不说「连接已断开，正在重新连接…」（quietlyReconnecting）
    private(set) var resuming = false
    /// 显示着它的终端接着键盘（软键盘弹着，或者接着实体键盘：SizedTerminalView.onTyping）：这时页面里的那一条按键条不露出回车（PinnedKeys）
    var typing = false
    /// 叫会话照这块屏幕排（全屏显示着：AppModel.syncFill）
    @ObservationIgnored private var filling = false
    @ObservationIgnored private var resumeTask: Task<Void, Never>?

    init(backend: Backend, peer: Peer, session: RemoteSession, readOnly: Bool, fresh: Bool = false) {
        self.backend = backend
        self.peer = peer
        self.session = session
        self.readOnly = readOnly
        self.fresh = fresh
    }

    var isOpen: Bool { state == .open }

    /// 按键送得到会话里的程序：能操作、接着。送不到的时候（只看的、正在接、断了在重新连接、结束了）按 Ctrl+C 是关掉这个终端
    /// （`onCtrlC`，和 Mac App、`cca remote attach` 一样：docs/dev/remote.md「Ctrl+C 退出」）；送得到的照常送给程序
    var keysReach: Bool { !readOnly && isOpen }
    /// 按键送不到程序时按了 Ctrl+C：关掉这个终端（AppModel 设：closeTerminal）
    @ObservationIgnored var onCtrlC: (() -> Void)?

    /// 列表里新查到的这个会话的说明（同一个会话）：换上
    func adopt(_ s: RemoteSession) {
        guard s.sid == session.sid, s != session else { return }
        session = s
    }

    /// 会话的内容简介（终端上面那一行，三种工具一样：Claude Code 的终端标题、Codex 起的标题、Antigravity 的会话标题，cca 整理过的）：
    /// 宿主接着时说的为准，变了马上跟着换；旧版的宿主不说，用列表里查到的说明里的（看着终端时不再查列表，晚一点）。空的是没有
    var topic: String { hostTopic ?? session.info.topic }

    /// 这台手机结束得了这个会话（能操作的配对，远程启动的、终端里起的都算：宿主在会话的说明里说的；旧版的宿主不说）
    var canEnd: Bool { !readOnly && session.info.canEnd }
    /// 能贴图片：能操作、宿主说收图片（里面的程序认图片：SessionInfo.canImage）、接着
    var canPasteImage: Bool { !readOnly && session.info.canImage && isOpen }
    /// 贴图片的结果（AppModel.pasted）：这一头没送出去的原因、宿主回的贴没贴上
    @ObservationIgnored var onPasted: ((ImagePaste) -> Void)?

    /// 贴一张图片（剪贴板里的、拖进来的：TerminalSurface 给，PNG、JPEG、GIF、WebP 的原样字节）：经会话的通道送给宿主，宿主存下来、
    /// 把路径当成粘贴敲给里面的程序。没送出去的（不收图片、断着、太大、不是图片）马上说原因
    func pasteImage(_ data: Bytes) {
        let refused: ImagePaste?
        if readOnly || !session.info.canImage {
            refused = .tool
        } else if let link, isOpen {
            refused = link.pasteImage(data)
        } else {
            refused = .offline
        }
        if let refused { onPasted?(refused) }
    }
    /// 能定评审的意见交不交：能操作、接着，宿主列出了是哪几条（只看的只看得到那一句，没有按钮）
    var canDecideReview: Bool { !readOnly && isOpen && review?.pending == true && !(review?.ids.isEmpty ?? true) }
    /// 能让评审从头开始（终端菜单里的「评审从头开始」）：能操作、接着，宿主说了谁在评（开着评审，三种工具的会话都有）
    var canRestartReview: Bool { !readOnly && isOpen && review?.by != nil }

    /// 点了「交给 …」「不交」（send：交）：定的是显示着的那几条（Review.ids），交的等会话的模型接着做时带去。等宿主回话时按钮灰着，回了在那一排说一句
    /// （Texts.reviewDecided），过几秒收起；定下了的宿主接着说没有了（REVIEW 是空的），那一排就没了
    func decideReview(send: Bool) {
        guard let r = review, canDecideReview, !reviewDeciding, let link else { return }
        reviewDeciding = true
        Task { [weak self] in
            let d = await link.decideReview(send: send, ids: r.ids)
            guard let self else { return }
            self.reviewDeciding = false
            // 等着的时候断了（也算没有回应）：上面那一句说着断了，不再说评审
            if d == .off, !self.isOpen { return }
            guard let said = Texts.reviewDecided(d, send: send, to: r.to) else { return }
            self.sayReview(said)
        }
    }

    /// 点了终端菜单里的「评审从头开始」：评审的那个对话不接着了，下一轮起一个新的。和定交不交一样等宿主回话，回了在终端上面那一排说一句（Texts.reviewRestarted）
    func restartReview() {
        guard canRestartReview, !reviewDeciding, let link else { return }
        reviewDeciding = true
        Task { [weak self] in
            let d = await link.restartReview()
            guard let self else { return }
            self.reviewDeciding = false
            if d == .off, !self.isOpen { return }
            guard let said = Texts.reviewRestarted(d) else { return }
            self.sayReview(said)
        }
    }

    /// 宿主回的那一句：终端上面那一排说 reviewSaidFor 秒
    private func sayReview(_ said: String) {
        reviewSaid = said
        reviewSaidTask?.cancel()
        reviewSaidTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(Self.reviewSaidFor))
            guard !Task.isCancelled else { return }
            self?.reviewSaid = nil
        }
    }

    /// 点了「结束会话」、送出去了：结束时不说退出码（是这台手机让它结束的）
    private(set) var ending = false

    /// 结束会话：宿主照关掉它的终端那样结束里面的程序，之后和会话自己退出一样（退出码、连接关上）
    func end() {
        guard canEnd, isOpen, let link, link.end() else { return }
        ending = true
    }

    var isClosed: Bool {
        if case .closed = state { return true }
        return false
    }

    /// App 断开了它（close：返回、换页、分栏里换下来、菜单里的「断开」）：之后终端再排版也不再接上。返回的动画里终端还在窗口上，
    /// 键盘收起来、大小一变就会再排一次（TerminalSurface.measure）：不挡住的话又接上一条没人管的连接，服务器上一直算着这台手机
    /// （列表上「另有 1 处接入」），会话的推送也照它算
    @ObservationIgnored private var dropped = false

    /// 全屏显示着它：叫会话照这块屏幕排（还没接上的，接上时说）。只看的不叫（宿主不理）
    func fill(_ on: Bool) {
        let want = on && !readOnly
        guard want != filling else { return }
        filling = want
        link?.fill(want)
    }

    /// 终端排好版、知道了几列几行：头一次是接入，之后是改大小
    func sized(cols: Int, rows: Int) {
        if let link {
            link.resize(cols: cols, rows: rows)
            return
        }
        guard !isClosed, !dropped else { return }
        let l = backend.link(peer: peer, session: session, cols: cols, rows: rows, readOnly: readOnly, fresh: fresh)
        // 换掉了的那一条（重新接入、关掉以后）再来的事件不算数
        l.onOutput = { [weak self, weak l] b in if let self, self.link === l { self.output(b) } }
        l.onSize = { [weak self, weak l] c, r in if let self, self.link === l { self.hostSized(c, r) } }
        l.onPast = { [weak self, weak l] c, r, b in if let self, self.link === l { self.output(b, at: (c, r)) } }
        l.onState = { [weak self, weak l] s in if let self, self.link === l { self.changed(s) } }
        l.onExit = { [weak self, weak l] c in if let self, self.link === l { self.exitCode = c } }
        l.onNote = { [weak self, weak l] n in if let self, self.link === l { self.noted(n) } }
        l.onTopic = { [weak self, weak l] t in if let self, self.link === l { self.hostTopic = t } }
        l.onPasted = { [weak self, weak l] r in if let self, self.link === l { self.onPasted?(r) } }
        l.onReview = { [weak self, weak l] r in if let self, self.link === l { self.review = r } }
        link = l
        if filling { l.fill(true) }
        l.start()
    }

    /// 断了又接上（自己接上的、点了「重新接入」的）：宿主照新接入的补上模式、重放最近的输出。先让终端回到刚打开的样子——CAN（断的时候
    /// 可能正写到一条序列的半中间）、RIS（整个复位）——不然重放的叠在原来的画面上（网页端 app.js 也这样）。接上的消息排在重放的输出前面
    /// （Attachment 一个队列里先后交到主线程）
    private func changed(_ s: Attachment.State) {
        if s == .open {
            if everOpen { output([0x18, 0x1B, 0x63]) }
            everOpen = true
            // 等着定的意见照这一次接上以后宿主说的（接上的消息排在宿主说的前面）
            review = nil
        }
        direct = s == .open && link?.direct == true
        state = s
    }

    /// 回到前台以后几秒里正在重新接上：终端上面不说断了（很快接上的话画面照旧、宿主重放，看不出断过；这几秒还没接上才说）
    var quietlyReconnecting: Bool { resuming && (state == .retrying || state == .connecting) }

    private func hostSized(_ c: Int, _ r: Int) {
        hostSize = (c, r)
        sizeSink?(c, r)
    }

    private func output(_ b: Bytes, at: (cols: Int, rows: Int)? = nil) {
        if let sink {
            sink(b, at)
        } else if pendingBytes < 1 << 20 {
            pending.append((b, at))
            pendingBytes += b.count
        }
    }

    func send(_ b: Bytes) {
        guard !readOnly else { return }
        link?.input(b)
        // 打了字：新的宿主照这台手机的窗口排会话，下次远程启动就照这个大小起
        let s = terminalSize
        TerminalGrid.remember(cols: s.cols, rows: s.rows)
    }

    /// 会话推来一条通知（宿主转来的 NOTIFY，或者会话里的程序写的 OSC 777 / 9）：弹成这台手机的通知（Notifier）。别人共享来的不弹：
    /// 守规矩的宿主本来就不推给它们，这里是不靠那台陌生的机器守规矩
    func noted(_ n: Note) {
        guard peer.share == nil else { return }
        Notifier.post(n, from: self)
    }

    /// 会话里的程序自己写的通知（OSC 777 / 9，TerminalSurface 认出来的）
    func noted(title: String, body: String) {
        noted(Note(title: title, body: body))
    }

    /// App 到了后台（AppModel.wentBackground）：在后台时断了、正在重新接的也不说断了——看不见，回来那一下的动画里也不闪一下；
    /// 回到前台以后 nudge 再给几秒
    func asleep() {
        resumeTask?.cancel()
        resuming = true
    }

    /// App 回到前台（AppModel.becameActive）：还接着的照旧，挂起时断了的马上重新接上（Attachment.nudge）；接上之前的几秒不说断了
    func nudge() {
        link?.nudge()
        resuming = true
        resumeTask?.cancel()
        resumeTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(Self.resumeGrace))
            guard !Task.isCancelled else { return }
            self?.resuming = false
        }
    }

    /// 回到前台以后这么久里正在重新接上的不说断了（Attachment.nudge 看连接还活不活着要 3 秒，接上一般一两秒）
    static let resumeGrace = 5.0

    /// 重新接入（断了、没接上以后，用户点的；App 已经断开了的不接，见 dropped）
    func reconnect(cols: Int, rows: Int) {
        guard !dropped else { return }
        link?.detach()
        link = nil
        fresh = false
        state = .connecting
        exitCode = nil
        ending = false
        sized(cols: cols, rows: rows)
    }

    /// 断开（会话在电脑上照常运行）：这个终端不再接（dropped）
    func close() {
        dropped = true
        link?.detach()
        link = nil
    }
}

/// 新会话（远程启动）照多大起：这台手机上次在会话里打字时的窗口大小（新的宿主那时照它排会话；记在 UserDefaults）。还没打过字的照屏幕
/// 算：宽是去掉安全区放得下的列数，高只算一半（终端打开时键盘弹出来，差不多占掉下面一半：宁可矮一点，高了的话新会话开头的那几行在
/// 屏幕上面、看到的是下面空着的那一截）。夹到 LaunchAsk 的范围里。只管起的时候：起来以后手机上一打字，会话就照这块屏幕排
enum TerminalGrid {
    private static let key = "terminalGrid"

    static func remember(cols: Int, rows: Int) {
        let d = UserDefaults.standard
        guard (d.array(forKey: key) as? [Int]) != [cols, rows] else { return }
        d.set([cols, rows], forKey: key)
    }

    @MainActor
    static var forLaunch: (cols: Int, rows: Int) {
        let last = (UserDefaults.standard.array(forKey: key) as? [Int]).flatMap { $0.count == 2 ? ($0[0], $0[1]) : nil }
        let (c, r) = last ?? guess
        return LaunchAsk.clamp(cols: c, rows: r)
    }

    /// 照屏幕算：现在这个窗口去掉安全区、导航栏（44 点），高再减半；一格多大照 SwiftTerm 的算法（字的上下高度加行距取整，“W” 的宽）
    @MainActor
    private static var guess: (Int, Int) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let w = scenes.first(where: { $0.activationState == .foregroundActive })?.keyWindow ?? scenes.first?.windows.first else {
            return (80, 24)
        }
        let area = w.bounds.inset(by: w.safeAreaInsets)
        let f = TerminalSurface.font
        let cell = CGSize(width: ("W" as NSString).size(withAttributes: [.font: f]).width, height: ceil(f.ascender - f.descender + f.leading))
        guard cell.width > 0, cell.height > 0 else { return (80, 24) }
        return (Int(area.width / cell.width), Int((area.height - 44) / cell.height) / 2)
    }
}
