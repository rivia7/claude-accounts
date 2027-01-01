import Foundation
import Observation

/// 侧栏选中的东西：办公室（首页，所有账号一眼看全）、某个账号、用量统计、折合金额、会话与评审、节点分流、远程会话、客户端更新。
enum SidebarItem: Hashable, Sendable {
    case office
    case account(AccountRef)
    /// 用量统计：所有官方账号每周用了多少，放在一起比
    case usageStats
    /// 折合金额：所有账号（官方账号、第三方 API 账号）用掉的 token 按官方 API 的价格折成美元，放在一起比（cca 有折合金额时才有这一项）
    case costStats
    /// 会话与评审：这台 Mac 上每个会话在做什么、折合多少，按工具分组；切到「评审导图」是并行评审评过哪些会话、各自请过谁（折合金额下面那一页，
    /// 同样是 cca 有折合金额时才有）。能在终端里续接以前的会话；正在运行的在「远程会话」里接入（不叫「最近的会话」：免得当成远程会话）
    case costSessions
    case routing
    /// 远程会话：可以接入的会话（这台 Mac 上的、配对过的机器上的）、配对、内嵌的终端（cca 有远程会话时才有这一项）
    case remoteSessions
    /// 共享与同步，两样（SharingView，页上切换）：Team（这台设备在哪些 Team 里、加入和新建 Team、管理员的设备和账号）；浏览器（这台 Mac 上每个账号
    /// 的浏览器放在一起看，各自能改、能一起备份、一起开关自动同步）。有其中一样就有这一项（AppModel.sharingPageAvailable）
    case sharing
    /// 账号风控，三样（RiskView，页上切换）：风险检测（风险评分、账号之间的关联、30 天的封号记录）；SafeGuard（每个 Claude 账号触发过几次、建议停到
    /// 什么时候）；Claude 墓碑（Claude 账号用了多久、哪些被封了、花了多少）。有其中一样就有这一项（AppModel.riskPageAvailable）
    case risk
    case clientUpdates

    var account: AccountRef? { if case .account(let r) = self { return r }; return nil }
}

/// 「共享与同步」页看哪一样（AppModel.sharingView，记在 App 的设置里，默认 Team）：Team，还是这台 Mac 上所有账号的浏览器
enum SharingView: String, Sendable, CaseIterable {
    case team, browsers
}

/// 「远程会话」页看哪一样（AppModel.remoteView，记在 App 的设置里，默认会话）：可以接入的会话，还是定时任务
enum RemoteView: String, Sendable, CaseIterable {
    case sessions, schedule
}

/// 「账号风控」页看哪一样（AppModel.riskView，记在 App 的设置里，默认风险检测）：风险检测、触发 SafeGuard 的次数，还是 Claude 墓碑
enum RiskView: String, Sendable, CaseIterable {
    case check, safeguard, cemetery
}

enum ActivityKind: Sendable, Equatable {
    case app, web, billing, limitResets, check, sync, rename, reset, mail, ios
    /// 测试 iOS 设备连接，用哪台手机由设备解析程序定：它先给手机准备代理和定位，可能要几分钟
    case iosPrepare
    /// 改用 Team 写的怎么连手机：先和 Team 同步一次
    case iosImport
    /// 在 iOS 设备上登录：几分钟，问答在它自己的窗口里（AppModel.phoneLogin）
    case iosLogin(PhoneLogin.Step)
}

/// 一个账号正在做的事（按钮旁边显示进度）。
struct Activity: Sendable, Equatable {
    var kind: ActivityKind
    var step: StepCode?
    var started = Date()
}

struct Toast: Identifiable, Equatable {
    enum Style: Equatable { case info, success, warning }
    let id = UUID()
    var text: String
    var style: Style
}

struct FailureInfo: Equatable, Identifiable {
    let id = UUID()
    var title: String
    var failure: Failure
}

/// 主窗口上的弹层：终端交接、失败说明。
enum Sheet: Identifiable, Equatable {
    case handoff(Handoff)
    case failure(FailureInfo)
    /// 在 App 里问完的流程（提问会话，PROTOCOL 4.6）。
    case flow(FlowModel)
    /// 新建、修改一个远程启动的模板（PROTOCOL 9.4）。
    case remoteTemplate(RemoteTemplateDraft)
    /// 用配对过的另一台机器上的模板在那台机器上新建会话（PROTOCOL 9.5）。
    case remoteLaunch(RemoteLaunchDraft)
    /// 开一次多账号协作（PROTOCOL 9.6）：填好了交给终端。
    case swarm(SwarmDraft)
    /// 一次协作的看板（PROTOCOL 9.6）：只读。
    case swarmBoard(SwarmBoardModel)
    /// 判别器的偏好表（PROTOCOL 9.6）。
    case swarmRoute(SwarmRouteDraft)
    /// 把一个会话共享给别人（PROTOCOL 9.7）。
    case remoteShare(RemoteShareDraft)
    /// 加一个、改一个定时任务（PROTOCOL 9.8）。
    case scheduleTask(ScheduleDraft)
    /// 定时任务的一次运行：说了什么、用的哪个账号、改动怎么办（PROTOCOL 9.8）。
    case scheduleRun(ScheduleRunModel)

    var id: String {
        switch self {
        case .handoff(let h): return "handoff:" + h.id
        case .failure(let f): return "failure:" + f.id.uuidString
        case .flow(let f): return "flow:" + f.id.uuidString
        case .remoteTemplate(let d): return "remote-template:" + d.id.uuidString
        case .remoteLaunch(let d): return "remote-launch:" + d.id.uuidString
        case .swarm(let d): return "swarm:" + d.id.uuidString
        case .swarmBoard(let b): return "swarm-board:" + b.id.uuidString
        case .swarmRoute(let d): return "swarm-route:" + d.id.uuidString
        case .remoteShare(let d): return "remote-share:" + d.id.uuidString
        case .scheduleTask(let d): return "schedule-task:" + d.id.uuidString
        case .scheduleRun(let m): return "schedule-run:" + m.id.uuidString
        }
    }
}

/// 记住选择用的键值存储：App 里是 UserDefaults，测试里是内存（不碰 ~/Library/Preferences）。
protocol PrefsStore: AnyObject {
    func string(forKey key: String) -> String?
    func bool(forKey key: String) -> Bool
    func double(forKey key: String) -> Double
    func set(_ value: Any?, forKey key: String)
}

extension UserDefaults: PrefsStore {}

final class MemoryPrefs: PrefsStore {
    private(set) var values: [String: Any] = [:]
    init() {}
    func string(forKey key: String) -> String? { values[key] as? String }
    func bool(forKey key: String) -> Bool { values[key] as? Bool ?? false }
    func double(forKey key: String) -> Double { values[key] as? Double ?? 0 }
    func set(_ value: Any?, forKey key: String) { values[key] = value }
}

/// AppKit 那边提供的动作（测试里换成记录用的假实现）。
struct AppHooks {
    var prompter: Prompter
    /// 用这个终端打开交接脚本；打不开时回调 false。
    var openInTerminal: @MainActor (URL, TerminalApp, @escaping @MainActor (Bool) -> Void) -> Void = { _, _, done in done(true) }
    /// 打开这个终端（半自动：命令在剪贴板里，用户自己粘贴）；打不开时回调 false。
    var openTerminalApp: @MainActor (TerminalApp, @escaping @MainActor (Bool) -> Void) -> Void = { _, done in done(true) }
    /// 后台干活之前看的系统状态（用户走开了没有、低电量模式、过热）。
    var systemConditions: @MainActor () -> SystemConditions = { SystemConditions() }
    /// 这台 Mac 上装了哪些终端（系统自带的在最前面）。
    var installedTerminals: @MainActor () -> [TerminalApp] = { [.system] }
    /// 选一个文件夹（从这里开始看）；取消时是 nil。
    var chooseDirectory: @MainActor (String?) async -> String? = { _ in nil }
    /// 选远程启动的模板在哪个文件夹里起会话（从这里开始看）；取消时是 nil。
    var chooseTemplateDirectory: @MainActor (String?) async -> String? = { _ in nil }
    /// 选定时任务在哪个文件夹里做（从这里开始看）；取消时是 nil。
    var chooseScheduleDirectory: @MainActor (String?) async -> String? = { _ in nil }
    /// 选一个授权目录（从这里开始看）；取消时是 nil。
    var chooseRemoteDir: @MainActor (String?) async -> String? = { _ in nil }
    /// 选保存到哪个文件（先填着这个文件名）；取消时是 nil。已经有这个文件时面板自己问过要不要换掉
    var chooseSaveFile: @MainActor (String) async -> String? = { _ in nil }
    /// 选一个要打开的文件；取消时是 nil
    var chooseOpenFile: @MainActor () async -> String? = { nil }
    /// 账号浏览器的资料：选导出到哪个文件（先填着这个文件名；已经有了面板自己问过要不要换掉）、选一份要导入的文件；取消时是 nil
    var chooseBrowserSaveFile: @MainActor (String) async -> String? = { _ in nil }
    var chooseBrowserOpenFile: @MainActor () async -> String? = { nil }
    var openURL: @MainActor (URL) -> Void = { _ in }
    var copy: @MainActor (String) -> Void = { _ in }
    /// 复制密文（API key）：剪贴板标成机密，过一会儿还是它就清掉（App 里是 SecretClipboard）。不进提示、不进读屏。
    var copySecret: @MainActor (String) -> Void = { _ in }
    var showMainWindow: @MainActor () -> Void = {}
    /// 在 iOS 设备上登录的窗口：打开、叫人、关掉（App 里是 PhoneLoginWindow）
    var phoneLogin: @MainActor (PhoneLoginSignal) -> Void = { _ in }
    var terminate: @MainActor () -> Void = {}
    /// 读屏软件播报（提示条出现时）。
    var announce: @MainActor (String) -> Void = { _ in }
    /// 账号、用量可能变了（读完 state、查完用量、每分钟的定时器）：App 照它弹额度用完、恢复的通知（UsageNotifier）
    var accountsChanged: @MainActor () -> Void = {}
    /// 别处的另一份 cca App（CopyWatch）：请这个路径的那一份退出、把它移到废纸篓；没成是 false
    var quitCopy: @MainActor (String) async -> Bool = { _ in true }
    var trashCopy: @MainActor (String) async -> Bool = { _ in true }
}

/// 整个 App 的状态（主窗口和菜单栏面板共用一份）。所有界面状态都在这里（这套工具链里 @State 用不了）。
@MainActor @Observable
final class AppModel {
    enum Phase: Equatable {
        case starting
        /// 找不到 cca：显示安装命令。
        case missingCca
        /// cca 还没装好（hello.installed == false）。
        case notInstalled
        /// cca 的接口版本不在 App 支持的范围（或者 cca 太旧，没有 `_gui`）。
        case unsupported(api: Int?)
        case ready
        case failed(String)
    }

    // MARK: 连接

    private(set) var phase: Phase = .starting
    private(set) var hello: HelloDoc?
    private(set) var ccaPath: String?
    let appVersion: String
    let isFixtureMode: Bool

    // MARK: 数据

    private(set) var state: StateDoc?
    private(set) var stateError: String?
    private(set) var stateLoading = false

    /// 第一次装好、还没配置过（cca 说 `config.onboarded == false`）：首页给个「开始配置」的欢迎，点了走配置向导（`Handoff.onboard`）。
    /// 只在连上、读到 state 之后才算数（旧版 cca 不给这个字段 → 不弹）。
    var needsOnboarding: Bool { phase == .ready && (state?.config?.needsOnboarding ?? false) }
    /// 首页欢迎卡片这次会话里关掉了（「以后再说」）：不持久——下次打开 App 还会出现（真配置过后 needsOnboarding 自然变 false）。
    /// 走完配置向导才会持久（中间哪一步先跳过都算，cca 记下 onboarded）。
    var onboardingDismissed = false
    /// 首页要不要显示欢迎卡片。
    var showWelcome: Bool { needsOnboarding && !onboardingDismissed }

    /// 启动配置向导（首页「开始配置」）。
    func startOnboarding() { run(.onboard) }
    private(set) var live: LiveDoc?
    private(set) var liveError: String?
    private(set) var liveLoading = false
    /// 这次 App 里 `usage --json` 查到的（工具 → 键 → 条目）。
    private(set) var usageRuns: [ToolID: [String: UsageEntry]] = [:]
    private(set) var usageRefreshing: Set<ToolID> = []
    private(set) var usageRefreshingKeys: Set<AccountRef> = []
    /// 一键检测所有账号出口时，正在测的工具（分流页区头的「检测全部出口」据此显示“检测中…”）。要被观察，不能 @ObservationIgnored。
    private(set) var checkingExits: Set<ToolID> = []
    /// 自动刷新上次试过的时间：查失败时 fetchedEpoch 不变，靠它按间隔重试，不每分钟试一次。
    @ObservationIgnored private var usageAttempted: [AccountRef: Double] = [:]
    /// 自动检测出口：上次试的时间、正在测的工具
    @ObservationIgnored private var exitAttempted: [AccountRef: Double] = [:]
    @ObservationIgnored private var exitPolling: Set<ToolID> = []
    /// 什么时候点的“重新登录”（UsagePolling.reloginWatch 之内盯着它）
    @ObservationIgnored private var reloginStarted: [AccountRef: Double] = [:]
    /// 写回账号表的第几次（连着拖几次时只有最后一次收尾）；这次运行看过 App 里有没有没写回的顺序了没有
    @ObservationIgnored private var orderGeneration = 0
    @ObservationIgnored private var orderChecked = false
    /// 后台自动刷新用量时遇到的、需要用户同意的事（不弹框，显示一条提示，点了再手动刷新）。
    private(set) var usageNeedsConsent: [ToolID: [ConsentEvent]] = [:]
    /// 后台自动刷新用量失败（不弹框，显示一条可以重试的提示）。
    private(set) var usageFailure: [ToolID: Failure] = [:]
    private(set) var activities: [AccountRef: Activity] = [:]
    /// 账号在各组里的排序和置顶（用户拖的；存在 App 的设置里）
    private(set) var arrangement = AccountArrangement()
    private(set) var syncActivity: Activity?
    /// 账号页「设备」一节（`cca [codex] devices KEY --json`，PROTOCOL 3.4）：账号页看得见时一分钟查一次，只记在内存里
    private(set) var devices: [AccountRef: DevicesSnapshot] = [:]
    private(set) var devicesLoading: Set<AccountRef> = []
    /// 别的设备上在用的账号（`cca [codex|agy] devices --json` 不写账号，PROTOCOL 3.4）：账号 → 在用的那几台的名字。总览用它，只记在内存里
    private(set) var elsewhere: [AccountRef: [String]] = [:]
    /// 每个工具上次查成的时候（这台 Mac 的时钟）、正在查的
    private(set) var elsewhereEpoch: [ToolID: Double] = [:]
    private var elsewhereLoading: Set<ToolID> = []
    /// 账号页「邮箱」一节的登录邮件列表（`cca _gui mail-list`，PROTOCOL 2.4、4.11）：按需拉（展开 / 刷新），只记在内存里
    private(set) var mailLists: [AccountRef: MailListSnapshot] = [:]
    private(set) var mailLoading: Set<AccountRef> = []
    /// 折合金额（PROTOCOL 2.2、3.5）：正在跑几个 `cost sync`（全局一次一个，排着队）、用户点的「刷新」在不在里面
    private(set) var costRuns = 0
    private(set) var costRefreshing = false
    /// 最近一次统计没成的原因（cca 的 fail 事件）；统计好了、关掉了就清掉
    private(set) var costFailure: String?
    /// 上次跑 `cost sync` 的时间（没成也按间隔重试，见 CostPolling）
    @ObservationIgnored private var costAttempted: Double?
    /// 折合金额页点了一行：打开账号页、滚到「折合金额」那一节（账号页滚过去以后清掉）
    var costFocus: AccountRef?
    /// 「更新并重新打开」做到哪一步了：先把 cca 换成检查更新找到的新版本（`cca update 版本号`），再下载和它同版本的 App
    /// （`cca gui update`）；cca 已经比 App 新时只有后一步。
    enum UpdateStep: Equatable { case cca, app }
    private(set) var updateStep: UpdateStep?
    var updating: Bool { updateStep != nil }
    /// 最近一次检查更新的结果（`cca update --check --json`，PROTOCOL 5.1）
    private(set) var updateInfo: UpdateDoc?
    private(set) var updateChecking = false
    private(set) var clientUpdates: ClientUpdatesDoc?
    /// 有新版本的客户端有几个（侧栏「客户端更新」右边的标签）
    var clientUpdatesReady: Int { clientUpdates?.updatableCount ?? 0 }
    /// 客户端更新被 macOS 的「App管理」挡住了，等用户在系统设置里允许 cca（PROTOCOL 8 的 `needs`）：页顶的提示条、侧栏的标签，
    /// 系统设置为了让权限生效发来的退出请求照办（AppExit）
    var waitingForAppManagement: Bool { clientUpdates?.appManagementLabels.isEmpty == false }
    /// 系统设置里「App管理」那一页（cca 的 `CU_APP_MANAGEMENT_URL` 是同一个）
    static let appManagementSettings = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles")!
    private(set) var clientUpdatesError: String?
    private(set) var clientUpdatesLoading = false
    enum ClientUpdateActivity: Equatable { case check, mode, autoInstall, install }
    private(set) var clientUpdateActivity: ClientUpdateActivity?
    var clientUpdatesBusy: Bool { clientUpdateActivity != nil || clientUpdatesLoading }
    /// 点过“以后再说”的版本（记在 App 的设置里）：这个版本不再提示，出了更新的照常提示
    private(set) var updateDismissed: String?
    /// 手动检查时正好有一次自动检查在跑：它跑完照样说一声
    @ObservationIgnored private var manualCheckPending = false
    /// 自动检查更新的间隔（查不了时 3 小时后再查）
    static let updateCheckInterval: Double = 86400
    /// 内置代理的内核（CoreHost，PROTOCOL 7）：退出了的时候界面上显示一条提示
    private(set) var coreStatus: CoreHost.Status = .off
    var sheet: Sheet?
    private(set) var toast: Toast?
    /// 鼠标正指着浮着的提示（ToastHost）：这段时间不算进它的 5 秒
    @ObservationIgnored var toastHeld = false

    // MARK: 终端（记在 UserDefaults 里）

    /// 这台 Mac 上装了的终端，系统自带的在最前面。
    private(set) var terminals: [TerminalApp] = [.system]
    /// 用户挑的默认终端（bundle id）；没挑过是 nil。
    private(set) var terminalID: String?
    /// 账号的终端会话最近在哪些文件夹里打开过，最新的在前。所有账号共用：额度用完换个账号，接着在同一个项目里干活。
    private(set) var terminalDirectories: [String] = []

    // MARK: 选择（记在 UserDefaults 里）

    var tool: ToolID = .claude {
        didSet {
            guard tool != oldValue else { return }
            defaults.set(tool.rawValue, forKey: Prefs.tool)
            // 办公室、分流页看的是所有工具：切工具只换侧栏的名册
            if selection?.account != nil { selection = defaultSelection(for: tool) }
        }
    }

    var selection: SidebarItem? {
        didSet {
            guard selection != oldValue else { return }
            if case .account(let r)? = selection { defaults.set(r.key, forKey: Prefs.selected(r.tool)) }
            if let e = aliasEditing, selection != .account(e) { cancelRename() }
            visibilityChanged(wasVisible: isVisible, wasRouting: oldValue == .routing && mainVisible)
            reconcileDevicesPolling(restart: true)
            reconcileRemotePolling()
            if selection == .office { refreshLiveIfStale() }
            if selection == .clientUpdates { refreshClientUpdates() }
            if selection != .remoteSessions { remoteFullScreen = false }
            syncRemoteFill()
        }
    }

    /// 折合金额按周还是按天看（账号页、折合金额页共用：从折合金额页点进账号页，看到的和那一行一样）
    var costGranularity: CostGranularity = .week {
        didSet {
            guard costGranularity != oldValue else { return }
            defaults.set(costGranularity.rawValue, forKey: Prefs.costGranularity)
        }
    }

    /// 折合金额看哪台设备：所有设备、本机或者另一台（同上，两页共用）。界面上用 costScopeShown
    var costScope: CostScope = .all {
        didSet {
            guard costScope != oldValue else { return }
            defaults.set(costScope.rawValue, forKey: Prefs.costScope)
        }
    }

    /// 「会话与评审」页看用量还是评审导图（默认用量）。界面上用 sessionsViewShown
    var sessionsView: SessionsView = .usage {
        didSet {
            guard sessionsView != oldValue else { return }
            defaults.set(sessionsView.rawValue, forKey: Prefs.sessionsView)
        }
    }

    /// 「共享与同步」页看 Team 还是浏览器（默认 Team）。界面上用 sharingViewShown
    var sharingView: SharingView = .team {
        didSet {
            guard sharingView != oldValue else { return }
            defaults.set(sharingView.rawValue, forKey: Prefs.sharingView)
        }
    }
    /// 有没有「共享与同步」那一页：cca 有 Team，或者有「浏览器」那一样
    var sharingPageAvailable: Bool { teamAvailable || browsersAvailable }
    /// 给不给「Team」「浏览器」的切换
    var sharingViewSwitchable: Bool { teamAvailable && browsersAvailable }
    /// 实际显示的（只有一样时就是它）；设置里的不改
    var sharingViewShown: SharingView {
        if !browsersAvailable { return .team }
        return teamAvailable ? sharingView : .browsers
    }
    /// 打开「共享与同步」，看着 view 那一样（账号页的「所有账号的浏览器」）
    func openSharing(_ view: SharingView) {
        sharingView = view
        selection = .sharing
    }

    /// 「远程会话」页看会话还是定时任务（默认会话）。界面上用 remoteViewShown；换到定时任务时查一次
    var remoteView: RemoteView = .sessions {
        didSet {
            guard remoteView != oldValue else { return }
            defaults.set(remoteView.rawValue, forKey: Prefs.remoteView)
            if scheduleVisible { refreshSchedule() }
        }
    }

    /// 「账号风控」页看哪一样（默认风险检测）。界面上用 riskViewShown
    var riskView: RiskView = .check {
        didSet {
            guard riskView != oldValue else { return }
            defaults.set(riskView.rawValue, forKey: Prefs.riskView)
        }
    }
    /// 「账号风控」页现在有哪几样（照切换上的先后）：旧版 cca 少几样
    var riskViews: [RiskView] {
        (riskAvailable ? [.check] : []) + (safeguardAvailable ? [.safeguard] : []) + (cemeteryAvailable ? [.cemetery] : [])
    }
    /// 有没有「账号风控」那一页
    var riskPageAvailable: Bool { !riskViews.isEmpty }
    /// 给不给那几样的切换
    var riskViewSwitchable: Bool { riskViews.count > 1 }
    /// 实际显示的（设置里的那一样没有时是第一样）；设置里的不改
    var riskViewShown: RiskView { riskViews.contains(riskView) ? riskView : riskViews.first ?? .check }
    /// 打开「账号风控」，看着 view 那一样（账号页的「查看全部账号」）
    func openRisk(_ view: RiskView) {
        riskView = view
        selection = .risk
    }

    /// 「评审导图」顶上的「并行评审怎么用」：点过的（展开、收起）记在设置里；没点过的是 nil，照有没有评过的会话（还没有时展开着）
    var reviewGuideOpen: Bool? {
        didSet {
            guard reviewGuideOpen != oldValue else { return }
            defaults.set(reviewGuideOpen.map { $0 ? "open" : "closed" }, forKey: Prefs.reviewGuide)
        }
    }
    /// 现在展开着没有
    var reviewGuideShown: Bool { reviewGuideOpen ?? (state?.reviews ?? []).isEmpty }
    /// 点了标题：展开、收起（记下来，以后照它）
    func toggleReviewGuide() { reviewGuideOpen = !reviewGuideShown }

    /// cca 给了评审的记录（`reviews`；旧版没有）：这一页才有「评审导图」
    var reviewsAvailable: Bool { state?.reviews != nil }
    /// 折合金额用不了（关掉了、没有能统计的账号），并行评审开着或者有评过的会话：这一页只有导图，不用切换
    private var onlyReviews: Bool {
        guard let s = state, s.costTotal == nil, let reviews = s.reviews else { return false }
        return !reviews.isEmpty || reviewerOn
    }
    /// 「用量」里列得出来的会话（CostSession.id；按时间、按金额两份合起来）：导图里点了能过去
    var listedSessions: Set<String> {
        guard let s = state else { return [] }
        return Set((s.costSessions ?? []).map(\.id) + (s.costSessionsByUSD ?? []).map(\.id))
    }
    /// 给不给「用量」「评审导图」的切换
    var sessionsViewSwitchable: Bool { reviewsAvailable && !onlyReviews }
    /// 实际显示的；设置里的不改
    var sessionsViewShown: SessionsView {
        if !reviewsAvailable { return .usage }
        return onlyReviews ? .map : sessionsView
    }

    /// 会话用量按时间还是按金额排（默认按时间）。界面上用 costSessionOrderShown
    var costSessionOrder: CostSessionOrder = .time {
        didSet {
            guard costSessionOrder != oldValue else { return }
            defaults.set(costSessionOrder.rawValue, forKey: Prefs.costSessionOrder)
        }
    }

    /// 实际显示的：cca 没给按金额的那一份（旧版 cca）时按时间、页面不给切换，设置里的不改
    var costSessionOrderShown: CostSessionOrder {
        state?.costSessionsByUSD == nil ? .time : costSessionOrder
    }

    /// 总览怎么排：卡片（默认）还是紧凑（一个账号一行），总览标题右边换
    var officeLayout: OfficeLayout = .cards {
        didSet {
            guard officeLayout != oldValue else { return }
            defaults.set(officeLayout.rawValue, forKey: Prefs.officeLayout)
        }
    }

    /// 实际显示的：选的那台设备这次 cca 没列出来（不再同步了、旧版 cca）时看所有设备，设置里的不改（那台设备回来了接着看它）；
    /// 选的是这台设备自己（cca 列的 me）时就是本机
    var costScopeShown: CostScope {
        guard case .device(let id) = costScope else { return costScope }
        guard let d = state?.costTotal?.device(id) else { return .all }
        return d.isMe ? .me : costScope
    }

    /// 账号页实际显示的：选的那台设备没用过这个账号（不在这一页的设备菜单里，CostChart.menuDevices）时这一页看所有设备，
    /// 设置不改（回到折合金额页、换到它用过的账号接着看它）
    func costScopeShown(for c: AccountCost?) -> CostScope {
        let s = costScopeShown
        return CostChart.listed(c, scope: s) ? s : .all
    }

    /// 分流页看哪一边：nil 按 route_pref，否则用 CCA_ROUTE 指定。
    var liveRoute: Route? {
        didSet {
            guard liveRoute != oldValue else { return }
            live = nil
            refreshLive(restart: true)
        }
    }

    // MARK: 可见性

    private(set) var mainVisible = false
    private(set) var panelVisible = false
    var isVisible: Bool { mainVisible || panelVisible }
    var routingVisible: Bool { mainVisible && selection == .routing }
    /// 看得见、并且用得上路由器实况的页面开着：分流页，或者办公室（端口连不上、选错节点的员工看它）
    var liveVisible: Bool { mainVisible && (selection == .routing || selection == .office) }
    /// 看得见的账号页有「设备」一节（cca 说这个账号有：Team 给的官方账号、这台设备用得了那个 Team 的服务器）：这个账号
    var devicesRef: AccountRef? {
        guard mainVisible, case .account(let r)? = selection, account(r)?.can.devices == true else { return nil }
        return r
    }

    // MARK: 内部

    @ObservationIgnored var hooks: AppHooks
    @ObservationIgnored let defaults: PrefsStore
    @ObservationIgnored private let environment: [String: String]
    @ObservationIgnored private let homeDir: String
    @ObservationIgnored private var transport: Transport?
    /// 测试注入的 transport：绝不自己去找、换成真的 cca。
    @ObservationIgnored private let injected: Bool
    @ObservationIgnored private(set) var client: CcaClient?
    @ObservationIgnored let scheduler: Scheduler
    @ObservationIgnored private var watcher: CcaWatcher?
    @ObservationIgnored private var dirty = false
    /// 看不见时 cca 本身换了（bin/cca）：看得见了再跑 hello。
    @ObservationIgnored private var helloDirty = false
    @ObservationIgnored private var stateTask: Task<Void, Never>?
    @ObservationIgnored private var stateAgain = false
    @ObservationIgnored private var connectTask: Task<Void, Never>?
    @ObservationIgnored private var liveTask: Task<Void, Never>?
    /// 每次查 live 加一：被取消、被取代的查询不改状态。
    @ObservationIgnored private var liveGeneration = 0
    @ObservationIgnored private var appsDebounce: Task<Void, Never>?
    /// 允许自动更新、等着桌面客户端退出（ClientUpdatesDoc.autoInstallPending）：它退出后过这么久检查一次（cca 装上）。
    /// 留几秒给它自己的更新程序：它下载过的更新也在这时候装
    @ObservationIgnored var autoInstallSettle: TimeInterval = 5
    @ObservationIgnored private var autoInstallKick: Task<Void, Never>?
    @ObservationIgnored private var toastTask: Task<Void, Never>?
    /// 退出时要取消的任务（usage / check / live / 检查更新 / 更新 cca / gui update 的子进程）。app、web、router sync、重置额度
    /// 不在这里：它们的输出接文件，App 退出后照样跑完（PROTOCOL 1）。
    @ObservationIgnored private var cancelOnQuit: [UUID: Task<Void, Never>] = [:]
    @ObservationIgnored private var startedOnce = false
    @ObservationIgnored private var coreHost: CoreHost?
    /// 交接脚本放在哪（测试里换成临时目录）。
    @ObservationIgnored var handoffDirectory = TerminalHandoff.defaultDirectory()
    /// 等多久（秒）：选的终端过了这么久还没运行交接脚本，就请用户改用系统自带的。留够时间给 iTerm2 问“要运行吗”。
    @ObservationIgnored var terminalGrace: Double = 30

    enum Prefs {
        static let tool = "tool"
        /// 上次检查更新的时间（Unix 秒）：自动检查一天最多一次；查不了时记成 3 小时后再查
        static let updateCheckedAt = "update.checkedAt"
        /// 点过“以后再说”的版本
        static let updateDismissed = "update.dismissed"
        /// 默认终端（bundle id）
        static let terminalApp = "terminal.app"
        /// 账号的终端会话最近打开过的文件夹（一行一个）
        static let terminalDirectories = "terminal.directories"
        /// 账号在各组里的排序和置顶（AccountArrangement 的 JSON）
        static let arrangement = "accounts.arrangement"
        /// 「远程会话」页里会话的先后（拖动排的：会话编号的 JSON 数组，RemoteOrder）
        static let remoteOrder = "remote.order"
        /// 折合金额按周还是按天（CostGranularity）、看哪台设备（CostScope：all、me、d:设备 id）：账号页、折合金额页共用
        static let costGranularity = "cost.period"
        static let costScope = "cost.scope"
        /// 会话用量页怎么排（CostSessionOrder：time、usd）
        static let costSessionOrder = "cost.sessions.order"
        /// 「会话与评审」页看哪一样（SessionsView：usage、map）
        static let sessionsView = "sessions.view"
        /// 「共享与同步」页看哪一样（SharingView：team、browsers）、「账号风控」页看哪一样（RiskView：check、safeguard、cemetery）
        static let sharingView = "sharing.view"
        static let riskView = "risk.view"
        /// 「远程会话」页看哪一样（RemoteView：sessions、schedule）
        static let remoteView = "remote.view"
        /// 评审导图顶上的「并行评审怎么用」点过没有：open、closed（没点过的没有这一项：照有没有评过的会话）
        static let reviewGuide = "review.guide"
        /// 按 Team 筛选账号（TeamFilter.stored）：侧栏、总览、菜单栏面板共用
        static let teamFilter = "team.filter"
        /// 总览怎么排（OfficeLayout：cards、compact）
        static let officeLayout = "office.layout"
        /// 别处的另一份 cca App 里，用户说保留、不再提示的路径（一行一个）
        static let keptCopies = "copies.kept"
        /// 各工具上次看的账号（侧栏换工具时选中它）
        static func selected(_ t: ToolID) -> String { "selection.\(t.rawValue)" }
    }

    /// transport 给了就用它（测试）；否则 CCA_GUI_FIXTURES 有值时用演示数据，不运行 cca；再否则找 cca。
    init(environment: [String: String] = ProcessInfo.processInfo.environment, home: String = NSHomeDirectory(),
         appVersion: String, defaults: PrefsStore = UserDefaults.standard, hooks: AppHooks, transport: Transport? = nil,
         scheduler: Scheduler? = nil) {
        self.environment = environment
        self.homeDir = home
        self.appVersion = appVersion
        self.defaults = defaults
        self.hooks = hooks
        self.scheduler = scheduler ?? Scheduler()
        terminalID = defaults.string(forKey: Prefs.terminalApp)
        terminalDirectories = (defaults.string(forKey: Prefs.terminalDirectories) ?? "").split(separator: "\n").map(String.init)
        if let s = defaults.string(forKey: Prefs.arrangement),
           let saved = try? JSONDecoder().decode(AccountArrangement.self, from: Data(s.utf8)) {
            arrangement = saved
        }
        remoteOrder = RemoteOrder(stored: defaults.string(forKey: Prefs.remoteOrder))
        if let transport {
            self.transport = transport
            isFixtureMode = transport.isFixture
            injected = true
        } else if let dir = environment["CCA_GUI_FIXTURES"], !dir.isEmpty {
            let url = URL(fileURLWithPath: CcaLocator.expandTilde(dir, home: home))
            // 演示数据的时间平移到现在（几点重置、几点回来才有意义）
            self.transport = FixtureTransport(directory: url, environment: environment, rebaseTo: Date().timeIntervalSince1970)
            isFixtureMode = true
            injected = false
        } else {
            isFixtureMode = false
            injected = false
        }
        if let transport = self.transport { client = CcaClient(transport: transport) }
        if let t = defaults.string(forKey: Prefs.tool) { tool = ToolID(rawValue: t) }
        teamFilter = TeamFilter(stored: defaults.string(forKey: Prefs.teamFilter))
        if let g = defaults.string(forKey: Prefs.costGranularity).flatMap(CostGranularity.init(rawValue:)) { costGranularity = g }
        if let v = defaults.string(forKey: Prefs.costScope).flatMap(CostScope.init(rawValue:)) { costScope = v }
        if let o = defaults.string(forKey: Prefs.costSessionOrder).flatMap(CostSessionOrder.init(rawValue:)) { costSessionOrder = o }
        if let v = defaults.string(forKey: Prefs.sessionsView).flatMap(SessionsView.init(rawValue:)) { sessionsView = v }
        if let v = defaults.string(forKey: Prefs.sharingView).flatMap(SharingView.init(rawValue:)) { sharingView = v }
        if let v = defaults.string(forKey: Prefs.riskView).flatMap(RiskView.init(rawValue:)) { riskView = v }
        if let v = defaults.string(forKey: Prefs.remoteView).flatMap(RemoteView.init(rawValue:)) { remoteView = v }
        switch defaults.string(forKey: Prefs.reviewGuide) {
        case "open": reviewGuideOpen = true
        case "closed": reviewGuideOpen = false
        default: break
        }
        if let l = defaults.string(forKey: Prefs.officeLayout).flatMap(OfficeLayout.init(rawValue:)) { officeLayout = l }
        updateDismissed = defaults.string(forKey: Prefs.updateDismissed)
        self.scheduler.onUsageTick = { [weak self] in
            self?.refreshUsageIfNeeded()
            self?.hooks.accountsChanged()   // 没查也看一眼：过了重置时间、读到的 state 里的用量变了
        }
        self.scheduler.clientCheckDelay = { [weak self] in self?.clientCheckDelay() ?? 3600 }
        self.scheduler.onLiveTick = { [weak self] in self?.refreshLive() }
        self.scheduler.onClientCheckTick = { [weak self] in self?.checkClientUpdates(manual: false) }
        self.scheduler.onDevicesTick = { [weak self] in self?.pollDevices() }
        self.scheduler.onRemoteTick = { [weak self] in self?.pollRemote() }
        self.scheduler.onElsewhereTick = { [weak self] in self?.pollElsewhere() }
    }

    // MARK: 启动和连接

    /// 启动：找 cca → `_gui hello` → `_gui state` → 看得见的话 `_gui live` 和用量。
    func start() async {
        guard !startedOnce else { return }
        startedOnce = true
        refreshTerminals()
        await connect()
        if phase == .ready, isVisible {
            refreshLive()
            refreshUsageIfNeeded()
            checkForUpdatesIfDue()
        }
    }

    /// 重新跑 `_gui hello` 和 `_gui state`（App 被激活、cca 换了版本时）。并发调用合并成一次。
    func connect() async {
        if let t = connectTask {
            await t.value
            return
        }
        let t = Task { [weak self] in
            guard let self else { return }
            await self.connectOnce()
            self.connectTask = nil
        }
        connectTask = t
        await t.value
    }

    /// 演示模式和测试注入的 transport 都不找 cca。
    private var canLocate: Bool { !isFixtureMode && !injected }

    private func connectOnce() async {
        defer { reconcileBackgroundPolling() }
        if canLocate && (transport == nil || ccaPath.map { !CcaLocator.isExecutableFile($0) } ?? true) {
            locate()
        }
        guard let client else {
            phase = .missingCca
            return
        }
        do {
            let h = try await client.hello()
            await apply(hello: h)
        } catch {
            // 已经在用了（读到过 state）又偶尔出错：保留界面，显示一条可以重试的提示
            let wasReady = phase == .ready && state != nil
            let message: String
            switch error {
            case CcaError.launch:
                if canLocate { locate() }
                if transport == nil {
                    phase = .missingCca
                    return
                }
                message = "无法运行 cca"
            case CcaError.timedOut:
                message = "cca 没有响应（_gui hello 超时）"
            default:
                // 旧版 cca 没有 `_gui`：退出码非 0 或者输出不是 JSON
                if !wasReady {
                    phase = .unsupported(api: nil)
                    return
                }
                message = "cca 出错了：\(error)"
            }
            if wasReady {
                stateError = message
            } else {
                phase = .failed(message)
            }
            return
        }
        if phase == .ready {
            await loadState()
            await loadClientUpdates()
        }
    }

    /// 找 cca（演示模式、测试注入时不找）。
    private func locate() {
        guard canLocate else { return }
        if let p = CcaLocator.locate(environment: environment, home: homeDir) {
            if p != ccaPath || transport == nil {
                ccaPath = p
                let t = ProcessTransport(ccaPath: p, baseEnvironment: environment, home: homeDir)
                transport = t
                client = CcaClient(transport: t)
            }
        } else {
            ccaPath = nil
            transport = nil
            client = nil
        }
    }

    private func apply(hello h: HelloDoc) async {
        let homeChanged = h.home != hello?.home
        hello = h
        if !GUIAPI.isSupported(h.api) {
            phase = .unsupported(api: h.api)
        } else if !h.installed {
            phase = .notInstalled
        } else {
            phase = .ready
        }
        await client?.setEnabledTools(h.enabledTools)
        if !h.supports(tool) { tool = .claude }
        if homeChanged { restartWatcher() }
        reconcileCore()
    }

    // MARK: 内置代理

    /// 内置代理（PROTOCOL 7）：state 里本机客户端是内置代理时让内核一直跑着（`cca _core run`），不是了就停掉。演示数据不跑。
    private func reconcileCore() {
        let want = !isFixtureMode && phase == .ready && state?.config?.local?.client == .builtin
        if want && coreHost == nil {
            let host = CoreHost(logPath: ProcessTransport.coreLogPath()) { [weak self] log, onExit in
                guard let t = self?.transport else { throw CcaError.launch("找不到 cca") }
                return try t.startCore(logPath: log, onExit: onExit)
            }
            host.onChange = { [weak self] s in self?.coreStatus = s }
            coreHost = host
        }
        coreHost?.setWanted(want)
    }

    /// 提示条上的“现在重启”：不等退避。
    func retryCore() {
        coreHost?.retryNow()
    }

    /// 内置代理的内核停了、等着重启：(退出码，没启动起来时是 -1；日志的最后几行)
    var coreTrouble: (code: Int32, detail: String)? {
        if case .waiting(_, let code, let detail) = coreStatus { return (code, detail) }
        return nil
    }

    // MARK: 别处的另一份 cca App（AppCopies）

    /// 要提示的另外几份（窗口顶上）；CopyWatch 在开着的几份变了、App 到前面来时更新它
    var otherCopies: [OtherCopy] = []
    /// 正在请它退出、移到废纸篓
    private(set) var copyBusy = false
    /// 用户说保留的路径：没开着时不再提示
    var keptCopies: Set<String> { Set((defaults.string(forKey: Prefs.keptCopies) ?? "").split(separator: "\n").map(String.init)) }

    /// 另一份退出了：内置代理的内核是它托管的话，这一份马上接着运行，不等下一次重试
    func otherCopyQuit() {
        coreHost?.retryNow()
    }

    func quitOtherCopy(_ c: OtherCopy) {
        onCopy(failed: Texts.otherCopyStays) { [hooks] in await hooks.quitCopy(c.path) }
    }

    func trashOtherCopy(_ c: OtherCopy) {
        onCopy(failed: Texts.otherCopyNotTrashed) { [hooks] in await hooks.trashCopy(c.path) }
    }

    func keepOtherCopy(_ c: OtherCopy) {
        defaults.set(keptCopies.union([c.path]).sorted().joined(separator: "\n"), forKey: Prefs.keptCopies)
        otherCopies.removeAll { $0 == c }
    }

    private func onCopy(failed: String, _ act: @escaping @MainActor () async -> Bool) {
        guard !copyBusy else { return }
        copyBusy = true
        Task { [weak self] in
            let ok = await act()
            self?.copyBusy = false
            if !ok { self?.showToast(failed, .warning) }
        }
    }

    private func restartWatcher() {
        watcher?.stop()
        watcher = nil
        guard canLocate, let home = hello?.home, !home.isEmpty else { return }
        let w = CcaWatcher(home: home) { [weak self] trigger in
            Task { @MainActor in self?.watcherFired(trigger) }
        }
        w.start()
        watcher = w
    }

    // MARK: 读取

    func refreshState() {
        Task { await loadState() }
    }

    /// 跑一次 `_gui state`；正在跑时等它跑完再跑一次（保证拿到的是这之后的状态）。
    func loadState() async {
        if let t = stateTask {
            stateAgain = true
            await t.value
            return
        }
        let t = Task { [weak self] in
            guard let self else { return }
            repeat {
                self.stateAgain = false
                await self.fetchStateOnce()
            } while self.stateAgain
            self.stateTask = nil
        }
        stateTask = t
        await t.value
    }

    private func fetchStateOnce() async {
        guard let client, phase == .ready else { return }
        stateLoading = true
        defer { stateLoading = false }
        do {
            let s = try await client.state()
            state = s
            stateError = nil
            fixSelection()
            reconcileCore()
            reconcileDevicesPolling()  // 刚加入了 Team、这个账号刚由 Team 给了这台设备
            if s.costTotal?.scan.state == .never { startDueCostSync() }   // 还没统计过：马上统计一次（PROTOCOL 3.5）
            hooks.accountsChanged()
            // 2.9.0-beta.17 的顺序只记在 App 里：第一次读到账号表时写回去
            if !orderChecked {
                orderChecked = true
                if !arrangement.order.isEmpty { writeOrder() }
            }
        } catch {
            stateError = String(describing: error)
        }
    }

    /// `_gui live`（同一时间只跑一个；restart 时取消正在跑的、重新查）。
    func refreshLive(restart: Bool = false) {
        guard phase == .ready, let client else { return }
        if liveTask != nil {
            guard restart else { return }
            liveTask?.cancel()
            liveTask = nil
        }
        guard routerConfigured || localConfigured || state == nil else {
            live = nil
            return
        }
        liveLoading = true
        liveGeneration += 1
        let gen = liveGeneration
        let route = liveRoute
        liveTask = track { [weak self] in
            var result: LiveDoc?
            var failure: String?
            do {
                result = try await client.live(route: route)
            } catch CcaError.cancelled {
            } catch {
                failure = String(describing: error)
            }
            guard let self, self.liveGeneration == gen else { return }
            if let result {
                self.live = result
                self.liveError = nil
            } else if let failure {
                self.liveError = failure
            }
            self.liveLoading = false
            self.liveTask = nil
        }
    }

    /// 登记一个退出时要取消的任务（usage / check / live / 检查更新 / 更新），跑完自己注销。
    @discardableResult
    private func track(_ body: @escaping @MainActor () async -> Void) -> Task<Void, Never> {
        let id = UUID()
        let t = Task { @MainActor [weak self] in
            await body()
            self?.cancelOnQuit[id] = nil
        }
        cancelOnQuit[id] = t
        return t
    }

    /// 工具栏的“刷新”：重新读 state，查用量（要同意的事弹框问），分流页、办公室开着时也查 live（端口连不上的员工要看它）。
    func refreshAll() {
        Task {
            await loadState()
            refreshUsage(manual: true)
            if selection == .routing || selection == .office { refreshLive() }
            if selection == .remoteSessions { refreshRemote(manual: true) }
        }
    }

    // MARK: 用量

    /// 账号该显示的用量：`_gui state` 里的和这次 App 里查到的取新的那份（一样新时用查到的，它带着这次的出错原因）。没登录的官方账号只有 state 里的：
    /// Team 里别的设备查到、同步过来的（`by`）。
    func usage(for a: Account) -> UsageEntry? {
        guard a.kind != .api else { return nil }
        guard a.login == .loggedIn, let run = usageRuns[a.tool]?[a.key] else { return a.usage }
        guard var c = a.usage, (c.fetchedEpoch ?? 0) > (run.fetchedEpoch ?? 0) else { return run }
        // 新的那份是别的设备查到的：这台电脑上次为什么没查到（登录失效、出口不通）还是那样，跟着说
        if c.by != nil, run.errorCode != nil {
            (c.error, c.errorCode, c.errorDetail) = (run.error, run.errorCode, run.errorDetail)
            c.useFirst = nil
        }
        return c
    }

    /// Team 给的、经它的服务器同步的账号：别的设备查到了额度会同步过来（hello 的 usage_sync）
    func usageShared(_ a: Account) -> Bool { !a.isAPI && a.can.devices && (hello?.usageSync ?? 0) >= 1 }

    /// 这台电脑查不了（没登录、没装命令），「刷新用量」是从 Team 拿别的设备查到的。没装命令的要已经有一份：一份都没有时 cca 说的是没装
    func usageFromTeam(_ a: Account) -> Bool {
        guard !a.can.usage, usageShared(a) else { return false }
        return a.canWhy["usage"] == .notLoggedIn || (a.canWhy["usage"] == .toolMissing && a.usage != nil)
    }

    /// 「刷新用量」点得了：这台电脑查得了，或者能从 Team 拿
    func usageRefreshable(_ a: Account) -> Bool { a.can.usage || usageFromTeam(a) }

    /// 用量上次是什么时候查的（自动刷新照它算到没到期）：自己查到、试过的，再看别的设备查到的（UsagePolling.updated）。
    /// 上次没查到的只看自己的：登录失效、出口不通是这台电脑的事，照自己的间隔再试
    private func usageUpdated(_ a: Account) -> Double {
        let run = usageRuns[a.tool]?[a.key]
        let mine = [run, a.usage].compactMap { $0 }.filter { $0.by == nil }.compactMap(\.fetchedEpoch)
        let own = max(mine.max() ?? 0, usageAttempted[a.ref] ?? 0)
        guard run?.errorCode == nil, let u = usage(for: a), u.by != nil else { return own }
        return UsagePolling.updated(own: own, shared: u.fetchedEpoch ?? 0)
    }

    /// 额度用完、恢复的通知（UsageAlerts）看的：三个工具的账号和各自该显示的用量
    func usageAlertItems() -> [(account: Account, usage: UsageEntry?)] {
        ToolID.allKnown.flatMap { t in accounts(t).map { (account: $0, usage: usage(for: $0)) } }
    }

    /// 登录已失效（查用量时才知道：本地的登录信息还在，所以 cca 算的 login 还是已登录）。
    func loginExpired(_ a: Account) -> Bool { usage(for: a)?.errorCode == .auth }

    /// 周结算提醒：本周额度快重置了、还剩不少，建议先用（侧栏、菜单栏的沙漏）。和账号页那句话、总览一样从 Diagnosis 取。
    func useFirst(for a: Account, now: Double) -> UseFirst? {
        for d in Diagnosis.all(a, usage: usage(for: a), live: liveSlot(for: a.ref), now: now) {
            if case .useFirst(let f) = d { return f }
        }
        return nil
    }

    /// 自动刷新用量、检测出口（定时器每分钟一次，App 变得看得见时也来一次）：只查到期的账号（UsagePolling、ExitPolling）。
    func refreshUsageIfNeeded() {
        guard phase == .ready else { return }
        let conditions = hooks.systemConditions()
        guard conditions.idleSeconds < UsagePolling.awayAfter, !conditions.thermalPressure else { return }
        guard dirty, !isVisible else {
            startDueRuns(lowPower: conditions.lowPower)
            return
        }
        dirty = false   // 看不见时 state 只记下“变了”，要判断哪些账号在用时才读
        track { [weak self] in
            await self?.loadState()
            self?.startDueRuns(lowPower: conditions.lowPower)
        }
    }

    private func startDueRuns(lowPower: Bool) {
        startDueUsageRuns(lowPower: lowPower)
        startDueExitChecks(lowPower: lowPower)
        startDueCostSync()
    }

    /// 刚点了“重新登录”、还没看到成功：这段时间每分钟查一次（登录过程中查到“没登录”不花什么）。
    /// Claude Code 记的套餐过时了的也算：重新登录之后要再查一次用量，cca 才知道它记下了现在的套餐，提示才会消失。
    private func isRelogging(_ a: Account, now: Double) -> Bool {
        guard let started = reloginStarted[a.ref], now - started < UsagePolling.reloginWatch else { return false }
        return a.login != .loggedIn || usage(for: a)?.errorCode != nil || usage(for: a)?.outdatedLoginPlan != nil
    }

    /// 登录好了能不能查用量：除了“没登录”没有别的原因挡着。旧版 cca 给的 Antigravity 查不了（`unsupported`），
    /// 没装命令的（`tool_missing`）登录了也查不了。
    private func usageAfterLogin(_ a: Account) -> Bool {
        guard features(a.tool).usage else { return false }
        let why = a.canWhy["usage"]
        return why == nil || why == .notLoggedIn
    }

    private func startDueUsageRuns(lowPower: Bool) {
        let now = Date().timeIntervalSince1970
        // 在等登录、登录好了也查不了用量的账号（旧版 cca 给的 Antigravity）：不跑 cca … usage（只会失败，留下一条“后台刷新没有成功”），
        // 按同样的间隔只重读 state，看登录好了没有
        var watchOnly: [AccountRef] = []
        for t in visibleTools where toolState(t)?.enabled ?? (t == .claude) {
            let items = accounts(t).filter { isRelogging($0, now: now) && !usageAfterLogin($0) }.map { a in
                UsagePolling.Item(key: a.key, inUse: false, updated: usageAttempted[a.ref] ?? 0, login: .relogging)
            }
            watchOnly += UsagePolling.dueKeys(items, visible: isVisible, lowPower: lowPower, now: now).map { AccountRef(tool: t, key: $0) }
        }
        if !watchOnly.isEmpty {
            for r in watchOnly { usageAttempted[r] = now }
            track { [weak self] in await self?.loadState() }
        }
        for t in visibleTools where toolState(t)?.enabled ?? (t == .claude) {
            // 同一个工具一次只查一批；看不见时，等着用户同意的不白跑
            guard !usageRefreshing.contains(t), !usageRefreshingKeys.contains(where: { $0.tool == t }),
                  isVisible || usageNeedsConsent[t] == nil else { continue }
            let items = accounts(t).filter { ($0.can.usage && $0.login == .loggedIn) || (isRelogging($0, now: now) && usageAfterLogin($0)) }.map { a in
                UsagePolling.Item(key: a.key, inUse: a.appRunning || a.cliSessions > 0,
                                  updated: usageUpdated(a),
                                  login: isRelogging(a, now: now) ? .relogging : loginExpired(a) ? .expired : .normal,
                                  slow: t == .agy)
            }
            let keys = UsagePolling.dueKeys(items, visible: isVisible, lowPower: lowPower, now: now)
            if !keys.isEmpty { pollUsage(t, keys: keys, now: now) }
        }
    }

    private func pollUsage(_ t: ToolID, keys: [String], now: Double) {
        guard let client else { return }
        let refs = keys.map { AccountRef(tool: t, key: $0) }
        for r in refs { usageAttempted[r] = now }
        usageRefreshingKeys.formUnion(refs)
        track { [weak self] in
            let (doc, r) = await client.document(.usagePoll(t, keys: keys), as: UsageDoc.self, prompter: nil)
            guard let self else { return }
            self.usageRefreshingKeys.subtract(refs)
            await self.finishUsage(t, doc: doc, result: r, manual: false)
        }
    }

    /// 自动检测出口：只测到期的账号（ExitPolling），结果 cca 记进各账号的 health.json，读一次 state 就有了。不弹框、不占用账号的按钮；
    /// 没测成就等下一轮（`exitAttempted`），账号页上照样有“多久以前测的”。没登录的账号用不了，不测。
    private func startDueExitChecks(lowPower: Bool) {
        guard let client else { return }
        let now = Date().timeIntervalSince1970
        for t in visibleTools where toolState(t)?.enabled ?? (t == .claude) {
            // 一个工具一次只测一批；正在查用量时等下一分钟（两边都要核实路由器上的节点，错开）
            guard !exitPolling.contains(t), !usageRefreshing.contains(t),
                  !usageRefreshingKeys.contains(where: { $0.tool == t }) else { continue }
            let items = accounts(t).filter { $0.can.check && ($0.isAPI || $0.login == .loggedIn) && activity($0.ref) == nil }.map { a in
                // 换了节点的旧结果说的不是现在的出口：算没测过
                UsagePolling.Item(key: a.key, inUse: a.appRunning || a.cliSessions > 0,
                                  updated: max(a.health?.applies == true ? a.health?.checkedAt ?? 0 : 0, exitAttempted[a.ref] ?? 0))
            }
            let keys = ExitPolling.dueKeys(items, visible: isVisible, lowPower: lowPower, now: now)
            guard !keys.isEmpty else { continue }
            for k in keys { exitAttempted[AccountRef(tool: t, key: k)] = now }
            exitPolling.insert(t)
            track { [weak self] in
                _ = await client.execute(.checkPoll(t, keys: keys), prompter: nil)
                guard let self else { return }
                self.exitPolling.remove(t)
                await self.loadState()
            }
        }
    }

    /// 刷新用量。manual 为真时（用户点的）要同意的事弹框问；自动刷新不弹框，只记下来显示一条提示。
    /// key 为 nil 时查这个工具的全部账号；tool 为 nil 时 Claude 和 ChatGPT 一起（各走各的闸门，并行）。
    func refreshUsage(tool only: ToolID? = nil, key: String? = nil, manual: Bool) {
        guard phase == .ready, let client else { return }
        let tools = only.map { [$0] } ?? visibleTools
        for t in tools {
            guard toolState(t)?.enabled ?? (t == .claude), accounts(t).contains(where: usageRefreshable) else { continue }
            if let key {
                usageRefreshingKeys.insert(AccountRef(tool: t, key: key))
            } else {
                if usageRefreshing.contains(t) { continue }
                usageRefreshing.insert(t)
            }
            let prompter: Prompter? = manual ? hooks.prompter : nil
            track { [weak self] in
                let (doc, r) = await client.document(.usage(t, key: key), as: UsageDoc.self, prompter: prompter)
                guard let self else { return }
                if let key {
                    self.usageRefreshingKeys.remove(AccountRef(tool: t, key: key))
                } else {
                    self.usageRefreshing.remove(t)
                }
                await self.finishUsage(t, doc: doc, result: r, manual: manual)
                if manual, let key, r.isSuccess, let a = self.account(AccountRef(tool: t, key: key)), self.usageFromTeam(a), a.usage == nil {
                    self.showToast(Texts.usageNotInTeam, .info)
                }
            }
        }
    }

    private func finishUsage(_ t: ToolID, doc: UsageDoc?, result r: ExecResult, manual: Bool) async {
        if let doc {
            var entries = usageRuns[t] ?? [:]
            for e in doc.accounts { if let k = e.key ?? e.account { entries[k] = e } }
            usageRuns[t] = entries
            hooks.accountsChanged()
        }
        switch r.status {
        case .success:
            usageNeedsConsent[t] = nil
            usageFailure[t] = nil
        case .needsConsent(let cs):
            usageNeedsConsent[t] = cs
        case .refused:
            showToast("没有同意，没有做任何改动", .info)
        case .terminal(let e):
            if manual { presentHandoff(e) }
        case .failed(let f):
            if f.reason == .cancelled { break }
            if manual {
                usageFailure[t] = nil   // 已经弹框说过了，不再留着后台那一条
                present(.failure(FailureInfo(title: "刷新用量失败", failure: f)))
            } else {
                usageFailure[t] = f
            }
        }
        await loadState()
    }

    // MARK: 动作

    func openApp(_ ref: AccountRef) {
        launch(ref, kind: .app, command: .app(ref.tool, key: ref.key), title: "无法打开 \(appLabel(ref.tool))")
    }

    /// 账号专属的浏览器还没准备好时（`browser.setup`，PROTOCOL 4.4b）在提问会话里打开：cca 先一步步弄好，接着就打开
    func openWeb(_ ref: AccountRef) {
        if let a = account(ref), needsBrowserSetup(a) {
            run(.webSetup(prefix: prefix(ref.tool), key: ref.key, name: a.displayName))
            return
        }
        launch(ref, kind: .web, command: .web(ref.tool, key: ref.key), title: "无法打开网页版")
    }

    /// 「网页版」点得了：打得开，或者浏览器还没准备好、能在这台 Mac 上接着弄好
    func webReachable(_ a: Account) -> Bool { a.can.web || needsBrowserSetup(a) }

    private func needsBrowserSetup(_ a: Account) -> Bool { formsSupported && a.browser?.setup?.canContinue == true }

    /// 查看 API 额度：在账号自己的浏览器里打开控制台的账单页（Antigravity 是 Google Builders Hub 的福利页；网址是 cca 的事）。
    func openBilling(_ ref: AccountRef) {
        launch(ref, kind: .billing, command: .billing(ref.tool, key: ref.key), title: "无法打开账单页")
    }

    /// 查看重置次数：在账号自己的浏览器里打开 claude.ai 的用量页（Claude 账号的次数和到期日只在那里显示）。
    func openLimitResets(_ ref: AccountRef) {
        launch(ref, kind: .limitResets, command: .limitResets(ref.tool, key: ref.key), title: "无法打开用量页")
    }

    private func launch(_ ref: AccountRef, kind: ActivityKind, command: CcaCommand, title: String) {
        guard phase == .ready, let client, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: kind)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter, onEvent: { ev in
                Task { @MainActor in self?.progress(ref, ev) }
            })
            guard let self else { return }
            self.activities[ref] = nil
            let billing = ref.tool == .agy ? "已打开 Builders Hub 的福利页" : "已打开账单页"
            let opened = kind == .web ? "已打开网页版" : kind == .billing ? billing : kind == .limitResets ? "已打开用量页"
                : kind == .mail ? (ref.tool == .claude ? "已在浏览器里打开登录邮件里的链接" : "已把验证码复制到剪贴板") : "已打开 \(self.appLabel(ref.tool))"
            self.finish(r, failureTitle: title, success: r.resultEvent?.message ?? opened)
            if kind == .mail { self.refreshMail(ref) }   // 打开后刷新：这封标为已打开过
            await self.afterAction()
        }
    }

    /// 出口检测（`cca [codex] check KEY --json`）。
    func checkExit(_ ref: AccountRef) {
        guard phase == .ready, let client, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .check)
        let prompter = hooks.prompter
        track { [weak self] in
            let (doc, r) = await client.document(.check(ref.tool, key: ref.key), as: CheckDoc.self, prompter: prompter, onEvent: { ev in
                Task { @MainActor in self?.progress(ref, ev) }
            })
            guard let self else { return }
            self.activities[ref] = nil
            let health = doc?.accounts.first { $0.key == ref.key }?.health
            var text = nonEmpty(health?.message) ?? "检测完成"
            if let ips = doc?.sharedExitIPs, !ips.isEmpty { text += "（几个账号共用出口 IP：\(ips.joined(separator: "、"))）" }
            self.finish(r, failureTitle: "出口检测失败", success: text)
            await self.afterAction()
        }
    }

    /// 一键检测所有账号的出口（分流页区头的「检测全部出口」）：所有启用工具下能检测的账号一起，
    /// 复用后台轮询用的批量 check。结果照样记进各账号的 health.json，读一次 state 就有了；不弹框、不占用账号自己的按钮。
    func checkAllExits() {
        guard phase == .ready, let client, checkingExits.isEmpty else { return }
        let now = Date().timeIntervalSince1970
        for t in visibleTools where toolState(t)?.enabled ?? (t == .claude) {
            guard !exitPolling.contains(t) else { continue }   // 这个工具正好在后台测，跳过
            let keys = accounts(t).filter { $0.can.check && ($0.isAPI || $0.login == .loggedIn) && activity($0.ref) == nil }.map(\.key)
            guard !keys.isEmpty else { continue }
            for k in keys { exitAttempted[AccountRef(tool: t, key: k)] = now }
            exitPolling.insert(t)
            checkingExits.insert(t)
            track { [weak self] in
                _ = await client.execute(.checkPoll(t, keys: keys), prompter: nil)
                guard let self else { return }
                self.exitPolling.remove(t)
                self.checkingExits.remove(t)
                await self.loadState()
            }
        }
    }

    /// 有没有能检测出口的账号（登录了的官方账号，或第三方 API 账号）——分流页那个「检测全部出口」据此决定显不显示。
    var anyCheckableAccount: Bool {
        visibleTools.contains { t in
            (toolState(t)?.enabled ?? (t == .claude))
                && accounts(t).contains { $0.can.check && ($0.isAPI || $0.login == .loggedIn) }
        }
    }

    /// `cca router sync`（同一时间一个）。
    func syncRouter() {
        guard phase == .ready, let client, syncActivity == nil else { return }
        syncActivity = Activity(kind: .sync)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.routerSync, prompter: prompter, onEvent: { ev in
                Task { @MainActor in
                    if case .step(let s) = ev { self?.syncActivity?.step = s.code }
                }
            })
            guard let self else { return }
            self.syncActivity = nil
            self.finish(r, failureTitle: "路由器同步失败", success: "路由器已同步")
            await self.afterAction()
        }
    }

    private func progress(_ ref: AccountRef, _ ev: CcaEvent) {
        if case .step(let s) = ev, activities[ref] != nil { activities[ref]?.step = s.code }
    }

    /// 按重跑流程的结果提示（PROTOCOL 4.3）。
    /// 跑完一条改东西的命令：成了照 success 提示（nil：成了由调用的一方自己说），没同意、要同意、要终端、失败各有各的说法
    private func finish(_ r: ExecResult, failureTitle: String, success: String?) {
        switch r.status {
        case .success:
            if let success { showToast(success, .success) }
        case .refused:
            showToast("没有同意，没有做任何改动", .info)
        case .needsConsent:
            showToast("需要你的同意才能继续", .warning)
        case .terminal(let e):
            presentHandoff(e)
        case .failed(let f):
            if f.reason == .cancelled { return }
            present(.failure(FailureInfo(title: failureTitle, failure: f)))
        }
    }

    // MARK: 改别名

    /// 正在直接改哪个账号的别名（账号页的名字变成输入框）；换到别的账号时自动放弃。
    var aliasEditing: AccountRef?
    /// 改别名时 cca 说的原因（写在输入框下面）。
    private(set) var renameError: String?

    /// 开始改别名：选中这个账号，它的名字变成输入框。别名被 Team 锁定了的不改（cca 也不让改：`alias_locked`）
    func beginRename(_ ref: AccountRef) {
        guard account(ref)?.aliasLocked != true else { return }
        if phoneLoginRunning(ref) {   // 登录的命令一直用着现在的键
            showToast("\(accountName(ref)) 正在 iOS 设备上登录，完成后再改别名", .info)
            return
        }
        renameError = nil
        show(ref)
        aliasEditing = ref
        hooks.showMainWindow()
    }

    func cancelRename() {
        aliasEditing = nil
        renameError = nil
    }

    /// 改别名（`cca [codex] rename KEY 新别名`；新别名空着就去掉别名、只留邮箱）。成功后输入框收起、选中改名后的账号
    /// （新的键是 cca 打在 stdout 上的，App 不自己拼）；cca 说不行时把原因写在输入框下面，接着改。
    func rename(_ ref: AccountRef, to alias: String) {
        guard phase == .ready, let client, activity(ref) == nil else { return }
        let wanted = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        activities[ref] = Activity(kind: .rename)
        renameError = nil
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.rename(ref.tool, key: ref.key, alias: wanted.isEmpty ? "-" : wanted), prompter: prompter)
            guard let self else { return }
            switch r.status {
            case .success:
                let out = String(decoding: r.last?.stdout ?? Data(), as: UTF8.self)
                let newKey = nonEmpty(out.split(whereSeparator: \.isNewline).last.map(String.init)) ?? ref.key
                // 读新的 state 时改名还算在进行：fixSelection 不会因为旧键没了就回办公室，读完再换成新键
                await self.loadState()
                self.activities[ref] = nil
                self.aliasEditing = nil
                self.follow(ref, to: newKey)
                self.showToast(newKey == ref.key ? "别名未改变" : "别名已修改：登录、资料和端口都不变", .success)
            case .failed(let f) where f.reason == .command:
                self.activities[ref] = nil
                self.renameError = nonEmpty(f.message) ?? "修改别名失败"
            default:
                self.activities[ref] = nil
                self.aliasEditing = nil
                self.finish(r, failureTitle: "修改别名失败", success: "别名已修改")
            }
        }
    }

    // MARK: 恢复默认别名

    /// 能「恢复默认别名」：cca 给了这个账号能改回的 Team 给的别名（`team_aliases`，cca 3.8.6 起；旧版 cca 没有这一项，不给这个按钮）
    func aliasResettable(_ a: Account) -> Bool { !a.teamAliases.isEmpty }

    /// 有能「恢复默认别名」的账号（三种工具的）：「共享与同步」页标题右边才给「恢复默认别名…」（`cca team reset-aliases`）
    var aliasResetAvailable: Bool { state?.allAccounts.contains(where: aliasResettable) ?? false }

    /// 经提问会话恢复默认别名的那个账号（几个 Team 都给了它别名时由 cca 问用哪个）：做完了换成新的键、选中着时跟过去
    @ObservationIgnored private var aliasResetFlow: (flow: FlowModel, ref: AccountRef)?

    /// 恢复默认别名（PROTOCOL 4.4）：改回 Team 给的别名，以后跟着那个 Team 改。只有一个 Team 给了它别名时带着那个 Team 的编号直接改
    /// （和改别名一样：转圈、提示 cca 的那句话、选中改名后的账号；新的键是 cca 给的，App 不自己拼）；几个时走提问会话，由 cca 问用哪个
    /// （`alias.team`，默认是现在照的那个）。改别名的输入框开着时先收起
    func resetAlias(_ ref: AccountRef) {
        guard phase == .ready, let client, activity(ref) == nil, let a = account(ref), aliasResettable(a) else { return }
        if aliasEditing == ref { cancelRename() }
        if a.teamAliases.count > 1 {
            let h = Handoff.aliasTeam(prefix: prefix(ref.tool), key: ref.key, name: a.displayName)
            run(h)
            if let f = flow, f.handoff == h { aliasResetFlow = (f, ref) }
            return
        }
        let team = a.teamAliases[0].team
        activities[ref] = Activity(kind: .rename)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.renameTeam(ref.tool, key: ref.key, team: team), prompter: prompter)
            guard let self else { return }
            guard case .success = r.status else {
                self.activities[ref] = nil
                self.finish(r, failureTitle: "恢复默认别名失败", success: nil)
                return
            }
            let out = String(decoding: r.last?.stdout ?? Data(), as: UTF8.self)
            let newKey = nonEmpty(r.resultEvent?.key) ?? nonEmpty(out.split(whereSeparator: \.isNewline).last.map(String.init)) ?? ref.key
            // 读新的 state 时改名还算在进行：fixSelection 不会因为旧键没了就回总览，读完再换成新键
            await self.loadState()
            self.activities[ref] = nil
            self.follow(ref, to: newKey)
            self.showToast(nonEmpty(r.resultEvent?.message) ?? "已恢复默认别名", .success)
        }
    }

    /// 恢复所有账号的默认别名（`cca team reset-aliases`，PROTOCOL 4.14）：提问会话，有账号在几个 Team 里都有别名时 cca 先问优先用哪个 Team 给的
    /// （`alias.team_all`），再列出要改的、问过（`alias.reset_all`）
    func resetAllAliases() {
        guard phase == .ready, aliasResetAvailable else { return }
        run(.teamResetAliases)
    }

    /// 账号换了键（改别名、恢复默认别名）：选中着旧的键时换成新的
    private func follow(_ ref: AccountRef, to newKey: String) {
        if selection == .account(ref) { selection = .account(AccountRef(tool: ref.tool, key: newKey)) }
    }

    /// 每次操作之后重新读 state（分流页、办公室开着时也读 live：同步路由器之后工位要跟着好起来）。
    private func afterAction() async {
        await loadState()
        if liveVisible { refreshLive() }
    }

    /// 办公室打开、变得看得见时：上次的实况超过 2 分钟（或者还没有）就查一次。办公室不定时轮询（分流页才每 60 秒查）。
    func refreshLiveIfStale(maxAge: Double = 120) {
        guard phase == .ready, liveVisible else { return }
        if let at = live?.generatedAt, Date().timeIntervalSince1970 - at < maxAge { return }
        refreshLive()
    }

    func present(_ s: Sheet) {
        // 流程问到一半时不能被别的弹层顶掉：排着，流程结束再出
        if flow != nil {
            queuedSheet = s
            return
        }
        sheet = s
        hooks.showMainWindow()
    }

    // MARK: 提问会话（PROTOCOL 4.6）

    /// 正在 App 里问的流程（同一时间一个）。
    private(set) var flow: FlowModel?
    @ObservationIgnored private var queuedSheet: Sheet?

    var promptSupported: Bool { hello?.prompt == PromptAPI.version }
    var formsSupported: Bool { promptSupported && hello?.forms == PromptAPI.forms }

    private func canAskInApp(_ h: Handoff) -> Bool {
        h.inApp && promptSupported && (!h.needsForms || formsSupported)
    }

    /// 运行一条要和用户交互的命令：能在 App 里问完的在 App 里问，否则（cca 太旧、这条还没搬过来）开终端。在 iOS 设备上登录的在它自己的窗口里问。
    func run(_ h: Handoff) {
        if let ref = h.loginAccount, phoneLoginBlocks(ref, onPhone: h.onPhone) { return }
        if h.onPhone, canAskInApp(h) { return runOnPhone(h) }
        guard canAskInApp(h), flow == nil, let client else {
            if flow == nil { runInTerminal(h) }
            return
        }
        do {
            let session = try client.startSession(h.arguments)
            let f = FlowModel(handoff: h, session: session) { [weak self] flow, end in
                self?.flowEnded(flow, end)
            }
            flow = f
            sheet = .flow(f)
            hooks.showMainWindow()
        } catch {
            runInTerminal(h)
        }
    }

    private func flowEnded(_ f: FlowModel, _ end: FlowModel.End) {
        guard flow === f else { return }
        var result: ResultEvent?
        switch end {
        case .success(let r):
            result = r
            if let m = nonEmpty(r?.message) { showToast(m, .success) }
        case .cancelled:
            break
        case .terminal(let t):
            queuedSheet = .handoff(Handoff(event: t))
        }
        finishFlow(result)
    }

    /// 关掉结束了的流程（失败页、提醒页的“好”）。
    func closeFlow(_ f: FlowModel) {
        guard flow === f else { return }
        finishFlow(f.result)
    }

    private func finishFlow(_ result: ResultEvent?) {
        // 经提问会话恢复了一个账号的默认别名、换了键：读新的 state 时改名还算在进行（fixSelection 不会因为旧键没了就回总览），读完换成新键
        let resetting = aliasResetFlow.flatMap { $0.flow === flow ? $0.ref : nil }
        aliasResetFlow = nil
        // 入口的流程（添加、更新、去掉）成没成都算：登记去掉了、那台机器上的没卸成也是失败收场，名单已经变了
        let entryFlow = flow?.handoff.arguments.starts(with: ["team", "entry"]) == true
        let renamed: (from: AccountRef, to: String)? = {
            guard let ref = resetting, let r = result, r.code == .aliasReset, let key = nonEmpty(r.key), key != ref.key else { return nil }
            return (ref, key)
        }()
        if let renamed, activities[renamed.from] == nil { activities[renamed.from] = Activity(kind: .rename) }
        flow = nil
        sheet = queuedSheet
        queuedSheet = nil
        if sheet != nil { hooks.showMainWindow() }
        if result?.code == .remotePaired { refreshRemote(manual: true) }   // 配好了：马上列出那台机器和它上面的会话
        if result?.code == .teamActivated, let t = activatingTeam { teamBrowserOpen.insert(t) }   // 激活好了：接着给账号启用
        activatingTeam = nil
        // 给一个账号设好了收登录邮件的 Gmail、登录密码、登录用的 iPhone，动过入口：展开着的 Team 再问一次（那一块照它列）
        if result?.code == .teamMail || result?.code == .teamPassword || result?.code == .teamIOS || entryFlow {
            for t in teams where t.isAdmin && teamExpanded.contains(t.id) { refreshTeamDevices(t, manual: true) }
        }
        Task { [weak self] in
            guard let self else { return }
            // 重新跑 hello：第一次添加 ChatGPT 账号时 Codex 才启用
            await self.connect()
            if result?.code == .edition { await self.afterEditionSwitch() }   // 换成了私有版：照常换上同版本的 App
            if let renamed {
                if self.activities[renamed.from]?.kind == .rename { self.activities[renamed.from] = nil }
                self.follow(renamed.from, to: renamed.to)
            }
            if let r = result, r.code == .added, let key = r.key {
                let ref = AccountRef(tool: r.tool ?? .claude, key: key)
                if self.account(ref) != nil { self.show(ref) }
            }
            if self.liveVisible { self.refreshLive() }
        }
    }

    func dismissSheet() {
        sheet = nil
    }

    // MARK: 在 iOS 设备上登录（PROTOCOL 4.15）

    /// 在 iOS 设备上登录的那一次：要几分钟，问答和手机的画面在它自己的窗口里（PhoneLoginWindow），不占 `flow`、不弹在主窗口上，App 照常用，
    /// 只有这个账号在忙（`activity`）。没登录成、做完了要提醒的留着，看过了（closePhoneLogin）才没有。同一时间一个
    private(set) var phoneLogin: PhoneLogin?

    /// 这个账号正在 iOS 设备上登录（停的时候在收尾也算）；不写账号的是有没有
    func phoneLoginRunning(_ ref: AccountRef? = nil) -> Bool {
        guard let p = phoneLogin, p.flow.isRunning else { return false }
        return ref == nil || p.ref == ref
    }

    /// 要人过来：停下来在问、没登录成、做完了要提醒（菜单栏图标带标记）
    var phoneLoginWaiting: Bool { phoneLogin.map { $0.flow.phase != .working } ?? false }

    /// 登录邮件现在打不开、验证码复制不了（这个账号在做别的）。在 iOS 设备上登录着的不算：手机上要验证码时，正好在这里复制
    func mailBusy(_ ref: AccountRef) -> Bool { activities[ref] != nil }

    /// 把那个窗口放到最前面（关掉了的重新打开）
    func showPhoneLogin() {
        if phoneLogin != nil { hooks.phoneLogin(.show) }
    }

    /// 看过了（没登录成、要提醒的那一页点了「好」，或者关掉了窗口）。还在登录的不动：关掉窗口，登录照常进行
    func closePhoneLogin() {
        guard phoneLogin != nil, !phoneLoginRunning() else { return }
        phoneLogin = nil
        hooks.phoneLogin(.close(nil))
    }

    func accountName(_ ref: AccountRef) -> String { account(ref)?.displayName ?? ref.key }

    /// 有账号正在 iOS 设备上登录，要登录 ref 的这一次开不了：把那个窗口放到前面，返回 true。同一个账号不再开一次（后开的会把先开的挤掉）；在手机上
    /// 一次只登录一个（几个账号可能是同一台手机）；ChatGPT 账号在哪登录都一次一个（都用这台 Mac 的 1455 端口，后开的会让先开的退出）
    private func phoneLoginBlocks(_ ref: AccountRef, onPhone: Bool) -> Bool {
        guard phoneLoginRunning(), let p = phoneLogin else { return false }
        if p.ref != ref {
            guard onPhone || (ref.tool == .codex && p.ref.tool == .codex) else { return false }
            showToast(Texts.phoneLoginBusy(accountName(p.ref), stopping: p.flow.stopping, next: accountName(ref)), .info)
        }
        showPhoneLogin()
        return true
    }

    private func runOnPhone(_ h: Handoff) {
        guard let client, let ref = h.loginAccount else { return runInTerminal(h) }
        if updating {   // 更新完 App 要重新打开
            showToast("正在更新 cca App，更新完再登录", .info)
            return
        }
        if let kind = activities[ref]?.kind, [.ios, .iosPrepare, .iosImport].contains(kind) {
            showToast("正在连接 \(accountName(ref)) 的 iOS 设备，完成后再登录", .info)
            return
        }
        do {
            let session = try client.startSession(h.arguments)
            // 上一次的那一页话（没登录成……）还留着的换成这一次
            phoneLogin = PhoneLogin(ref: ref, flow: FlowModel(handoff: h, session: session, onMove: { [weak self] f, was in
                self?.phoneLoginMoved(f, from: was)
            }, onEnd: { [weak self] f, end in
                self?.phoneLoginEnded(f, end)
            }))
            showPhoneLogin()
        } catch {
            runInTerminal(h)
        }
    }

    private func phoneLoginMoved(_ f: FlowModel, from was: FlowModel.Phase) {
        guard let p = phoneLogin, p.flow === f else { return }
        if case .asking(let e) = f.phase, case .asking(let prev) = was, prev.q == e.q { return }   // 同一题换了说明再发：叫过了
        if let notice = Texts.phoneLoginNotice(p.ref, name: accountName(p.ref), f.phase) { hooks.phoneLogin(.attention(notice)) }
        if !f.isRunning { Task { [weak self] in await self?.afterAction() } }   // 没登录成的，原来的登录可能已经退出了
    }

    private func phoneLoginEnded(_ f: FlowModel, _ end: FlowModel.End) {
        guard let p = phoneLogin, p.flow === f else { return }
        let name = accountName(p.ref)
        phoneLogin = nil
        switch end {
        case .success(let r):
            reloginStarted[p.ref] = Date().timeIntervalSince1970   // 从登录好了起盯着它的用量：点的时候可能是十几分钟以前了
            let said = nonEmpty(r?.message) ?? "\(name) 已在 iOS 设备上登录"
            showToast(said, .success)
            hooks.phoneLogin(.close(Texts.phoneLoginDone(p.ref, name: name, said)))
        case .cancelled:
            showToast("已停止登录 \(name)", .info)
            hooks.phoneLogin(.close(nil))
        case .terminal(let t):
            hooks.phoneLogin(.close(nil))
            present(.handoff(Handoff(event: t)))
        }
        Task { [weak self] in await self?.afterAction() }
    }

    /// cca 说这一步要用户来做（`terminal` 事件）：配置路由器、配置本机 Clash、准备账号专属的浏览器能在 App 里问，别的交给终端。
    private func presentHandoff(_ e: TerminalEvent) {
        let form: Handoff? = e.code == .routerSetup ? .routerSetup : e.code == .localSetup ? .localSetup
            : e.code == .browserSetup ? .browserSetup(event: e) : nil
        if let form, canAskInApp(form), flow == nil {
            run(form)
        } else {
            present(.handoff(Handoff(event: e)))
        }
    }

    func showToast(_ text: String, _ style: Toast.Style) {
        let t = Toast(text: text, style: style)
        toast = t
        toastHeld = false
        hooks.announce(text)
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            // 5 秒后收起；鼠标指着它的时候不算
            var left = 5.0
            while left > 0 {
                try? await Task.sleep(nanoseconds: 250_000_000)
                if Task.isCancelled { return }
                if self?.toastHeld != true { left -= 0.25 }
            }
            if self?.toast?.id == t.id { self?.toast = nil }
        }
    }

    // MARK: 终端交接、补救

    /// 账号的会话用哪个终端（别的命令固定用系统自带的，见 `Handoff.systemTerminal`）：用户选的；没选过（或者选的卸载了）时用第一个装了的全自动第三方终端，都没有就是系统自带的。半自动的要用户自己选。
    var terminalChoice: TerminalApp {
        terminals.first { $0.id == terminalID } ?? terminals.first { $0 != .system && $0.isAutomatic } ?? .system
    }

    func isInstalled(_ terminal: TerminalApp) -> Bool {
        terminals.contains(terminal)
    }

    /// 选默认的终端。没装的选不了（选择列表里是灰的）。
    func chooseTerminal(_ id: String) {
        guard terminals.contains(where: { $0.id == id }) else { return }
        terminalID = id
        defaults.set(id, forKey: Prefs.terminalApp)
    }

    func refreshTerminals() {
        terminals = hooks.installedTerminals()
    }

    /// 终端会话可选的文件夹：最近用过、现在还在的，最新的在前。
    var sessionDirectories: [String] {
        terminalDirectories.filter { path in
            var isDirectory: ObjCBool = false
            return FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory) && isDirectory.boolValue
        }
    }

    /// 给人看的路径（主目录写成 ~）。
    func displayPath(_ path: String) -> String {
        if path == homeDir { return "~" }
        return path.hasPrefix(homeDir + "/") ? "~" + path.dropFirst(homeDir.count) : path
    }

    private func rememberDirectory(_ path: String) {
        guard !path.contains("\n") else { return }
        terminalDirectories = Array(([path] + terminalDirectories.filter { $0 != path }).prefix(8))
        defaults.set(terminalDirectories.joined(separator: "\n"), forKey: Prefs.terminalDirectories)
    }

    /// 在终端里用这个账号：不给文件夹就用最近用的那个，一个都没有时先选一个。review：这个会话打开并行评审（要 `sessionReviewer`），不记。
    func openSession(_ ref: AccountRef, directory: String? = nil, review: Bool = false) {
        guard let a = account(ref), a.can.cli else { return }
        if phoneLoginRunning(ref) {   // 还没登录好的会再问一次登录
            showToast("\(a.displayName) 正在 iOS 设备上登录，完成后再打开", .info)
            return
        }
        guard let dir = directory ?? sessionDirectories.first ?? (isFixtureMode ? homeDir : nil) else {
            chooseSessionDirectory(ref, review: review)
            return
        }
        rememberDirectory(dir)
        runInTerminal(.session(prefix: prefix(a.tool), key: a.key, name: a.displayName, directory: dir, review: review && sessionReviewer(a.tool) != nil))
    }

    // MARK: 续接以前的会话（PROTOCOL 6）

    /// cca 能续接以前的会话（`hello.resume`）
    var resumeAvailable: Bool { hello?.resume == 1 }

    /// 在终端里续接「会话与评审」里的一个会话（`cca resume`）：with 是换成的账号，不给是它原来的那个。原来的那个不写进命令：手里的状态可能旧了，
    /// 由 cca 认（这时账号已经没了的，它在终端里问换哪个）。文件夹是会话原来的，cca 定，不记进最近用过的。review 同 openSession
    func resumeSession(_ tool: ToolID, _ session: String, _ resume: SessionResume, with ref: AccountRef? = nil, review: Bool = false) {
        guard resumeAvailable, !resume.running, let a = account(ref ?? AccountRef(tool: tool, key: resume.account ?? "")), a.can.cli else { return }
        if phoneLoginRunning(a.ref) {
            showToast("\(a.displayName) 正在 iOS 设备上登录，完成后再续接", .info)
            return
        }
        runInTerminal(.resume(session, key: ref?.key, title: "用 \(a.displayName) 续接会话", review: review && sessionReviewer(tool) != nil))
    }

    /// 续接一个会话时能换成的账号：这种工具的，去掉它原来的那个（那是「续接」）和 Team 不再分配、还没定删除还是保留的（先在页顶的提示里定），
    /// 照总览里的先后
    func resumeAccounts(_ tool: ToolID, _ resume: SessionResume) -> [Account] {
        accounts(tool).filter { $0.key != resume.account && $0.teamDropped == nil }
    }

    /// 选一个文件夹，在里面打开这个账号的终端会话（选了就记住）。
    func chooseSessionDirectory(_ ref: AccountRef, review: Bool = false) {
        Task { [weak self] in
            guard let self, let dir = await self.hooks.chooseDirectory(self.sessionDirectories.first ?? self.homeDir) else { return }
            self.openSession(ref, directory: dir, review: review)
        }
    }

    /// 在选好的终端里运行一条 cca 命令（PROTOCOL 6）。
    func runInTerminal(_ h: Handoff) {
        if isFixtureMode {
            showToast("演示模式：不会打开终端（\(h.display)）", .info)
            return
        }
        guard let path = ccaPath else {
            showToast("找不到 cca", .warning)
            return
        }
        launchInTerminal(h, ccaPath: path)
    }

    func launchInTerminal(_ h: Handoff, ccaPath path: String) {
        let app = h.systemTerminal ? TerminalApp.system : terminalChoice
        guard app.isAutomatic else {
            pasteInTerminal(h, app, ccaPath: path)
            return
        }
        let url: URL
        do {
            url = try TerminalHandoff.write(h, ccaPath: path, directory: handoffDirectory, dockTidy: hello?.dock == 1)
        } catch {
            showToast("无法写入交接文件：\(error.localizedDescription)", .warning)
            return
        }
        hooks.openInTerminal(url, app) { [weak self] opened in
            if !opened { self?.terminalDidNotRun(url, h, app) }
        }
        guard app != .system else { return }
        let grace = terminalGrace
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(grace * 1_000_000_000))
            self?.terminalDidNotRun(url, h, app)
        }
    }

    /// 半自动：打开终端，把命令放进剪贴板，用户在它的终端里粘贴运行（不写交接文件）。
    private func pasteInTerminal(_ h: Handoff, _ app: TerminalApp, ccaPath path: String) {
        hooks.copy(h.pasteCommand(ccaPath: path))
        hooks.openTerminalApp(app) { [weak self] opened in
            if opened {
                self?.showToast("命令已复制：请在 \(app.name) 的本地终端中粘贴运行", .info)
            } else {
                self?.showToast("无法打开 \(app.name)，命令已复制，可以粘贴到其他终端中运行", .warning)
            }
        }
    }

    /// 选的终端没有运行交接脚本：收回脚本（它不会再被运行），问用户要不要改用系统自带的。脚本已经开始运行时什么也不做。
    private func terminalDidNotRun(_ url: URL, _ h: Handoff, _ app: TerminalApp) {
        guard TerminalHandoff.reclaim(url) else { return }
        var fallback = h
        fallback.systemTerminal = true
        fallback.title = "\(app.name) 未运行这条命令"
        fallback.message = "可能它在等你确认，或当前版本不支持被其他 App 打开。可以改用系统自带的「终端」，也可以复制命令自行运行（默认终端可在「设置」中更换）。"
        present(.handoff(fallback))
    }

    func copy(_ text: String) {
        hooks.copy(text)
        showToast("已复制：\(text)", .info)
    }

    // MARK: API key（PROTOCOL 4.10）

    /// 读这个账号存的 API key（`cca [codex] key KEY --show`，经内存里的管道）；读不了时弹框说原因、返回 nil。
    /// 明文不进被观察的状态、不进提示和读屏：调用的一方（复制、点开看）用完就丢。
    func readAPIKey(_ a: Account) async -> APIKeyValue? {
        guard phase == .ready, let client else { return nil }
        let r = await client.execute(.keyShow(a.tool, key: a.key), prompter: nil)
        if r.isSuccess, let v = APIKeyValue(cca: r.last?.stdout ?? Data()) { return v }
        if r.isSuccess {
            present(.failure(FailureInfo(title: "无法读取 API key", failure: Failure(reason: .command, code: nil, message: "cca 返回的不是有效的 key",
                                                                                 stderrTail: "", exitCode: 0, tool: a.tool, key: a.key))))
        } else {
            finish(r, failureTitle: "无法读取 API key", success: "")
        }
        return nil
    }

    /// 复制 API key：剪贴板标成机密（剪贴板管理器不记），60 秒后还是它就清掉。提示里不写 key。
    func copyAPIKey(_ a: Account) {
        Task { [weak self] in
            guard let self, let v = await self.readAPIKey(a) else { return }
            self.hooks.copySecret(v.text)
            self.showToast("已复制 \(a.displayName) 的 API key（60 秒后从剪贴板清除）", .success)
        }
    }

    /// 换上自定义代理：App 里的提问会话（粘贴代理链接；配置了路由器的接着同步，要重启 OpenClash / ShellCrash 时 cca 在会话里先问）。
    func useCustomProxy(_ a: Account) {
        guard a.can.customProxy else { return }
        run(.customProxy(prefix: prefix(a.tool), key: a.key, name: a.displayName))
    }

    /// 记下 / 更换 API key：App 里的提问会话（密文框），cca 存进钥匙串。官方账号的只是备查，cca 不拿它启动。
    func recordAPIKey(_ a: Account) {
        run(.apiKey(prefix: prefix(a.tool), key: a.key, name: a.displayName, record: !a.isAPI))
    }

    /// 删掉官方账号记下的 API key（cca 先问：key_forget，默认不删）。
    func forgetAPIKey(_ a: Account) {
        guard phase == .ready, let client else { return }
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.keyForget(a.tool, key: a.key), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "删除 API key 失败", success: r.resultEvent?.message ?? "已删除记录的 API key")
            await self.afterAction()
        }
    }

    func apply(_ remedy: Remedy) {
        switch remedy {
        case .none: break
        case .routerSync: syncRouter()
        case .handoff(let h): run(h)
        case .openURL(let s): if let u = URL(string: s) { hooks.openURL(u) }
        }
    }

    /// 失败的补救按钮（交接命令用 state 里这个工具真正的前缀和账号名）。
    func remedy(for f: Failure) -> Remedy {
        guard f.reason == .command, let code = f.code else { return .none }
        let tool = f.tool ?? .claude
        let r = Remedy.forCode(code, tool: tool, key: f.key, prefix: prefix(tool))
        if case .handoff(var h) = r, code == .notLoggedIn || code == .loginMismatch, let key = f.key {
            h.title = "登录 \(account(AccountRef(tool: tool, key: key))?.displayName ?? key)"
            return .handoff(h)
        }
        if r == .routerSync && !routerConfigured { return .none }
        if code == .toolMissing && !installCLISupported { return .none }
        return r
    }

    /// cca 能用官方安装脚本装 claude / codex / agy 命令（`hello.install_cli`，PROTOCOL 2.1）。
    var installCLISupported: Bool { hello?.installCLI == 1 }

    /// cca 有邮箱助手的 App 入口（`hello.mail`，PROTOCOL 2.1）：旧版 cca 没有，账号页不显示「邮箱」一节。
    var mailSupported: Bool { hello?.mail == 1 }
    /// ChatGPT、Antigravity 的账号也有邮箱助手（`hello.mail_code`，cca 3.8.1 起）：Team 的转发中转、收登录邮件的 Gmail 也列它们的账号
    var mailCodeSupported: Bool { hello?.mailCode == 1 }
    /// 通过 Swipt 操控远程 iOS 设备完成登录（`hello.ios_login`，PROTOCOL 4.15）
    var iosLoginSupported: Bool { hello?.iosLogin == 1 }

    /// 账号页「邮箱」一节：问一次这个账号的登录邮件（实时连 Gmail，慢几秒）。拉不成时上次拉到的照样显示，旁边说原因。
    func refreshMail(_ ref: AccountRef) {
        guard phase == .ready, let client, mailSupported, !mailLoading.contains(ref), account(ref)?.can.mailSection == true else { return }
        mailLoading.insert(ref)
        track { [weak self] in
            do {
                let doc = try await client.mailList(tool: ref.tool, key: ref.key, hours: 24)
                guard let self else { return }
                self.mailLoading.remove(ref)
                self.mailLists[ref] = MailListSnapshot(doc: doc, error: nil,
                                                       fetchedEpoch: doc.generatedAt ?? Date().timeIntervalSince1970)
            } catch {
                guard let self else { return }
                self.mailLoading.remove(ref)
                if case CcaError.cancelled = error { return }
                var s = self.mailLists[ref] ?? MailListSnapshot()
                s.error = (error as? CcaError)?.description ?? "无法查询登录邮件"
                self.mailLists[ref] = s
            }
        }
    }

    /// 在这个账号专属的浏览器里打开某封登录邮件（cca 重新取、再核对、打开里面的链接；ChatGPT、Antigravity 的是把里面的验证码复制到剪贴板）。
    func openMailMessage(_ ref: AccountRef, _ handle: MailHandle) {
        let title = account(ref)?.can.mailCode == true ? "无法复制验证码" : "无法打开登录邮件"
        launch(ref, kind: .mail, command: .mailOpen(ref.tool, key: ref.key, msg: handle.argument), title: title)
    }

    /// 配置 / 更换邮箱助手：account 为 nil 配默认（Claude、ChatGPT、Antigravity 的账号共用；tool 是从哪种账号的页面点的），否则给这个账号单独配。
    func mailSetup(_ account: AccountRef?, tool: ToolID = .claude) {
        guard mailSupported else { return }
        run(.mailSetup(account: account, tool: account?.tool ?? tool))
    }

    /// 移除邮箱助手设置（移完重读 state，「邮箱」一节会刷新）。
    func mailForget(_ ref: AccountRef, scope: MailForgetScope) {
        guard phase == .ready, let client, mailSupported, activities[ref] == nil else { return }
        activities[ref] = Activity(kind: .mail)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.mailForget(ref.tool, key: scope == .account ? ref.key : nil, scope: scope),
                                         prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.mailLists[ref] = nil
            self.finish(r, failureTitle: "移除邮箱助手失败", success: r.resultEvent?.message ?? "已移除")
            await self.afterAction()
        }
    }

    /// 登记「信任转发中转」（不安全）：要问中转域名、要同意，走提问会话（`cca mail trust-forwarder KEY`）。
    func mailTrustForwarder(_ ref: AccountRef) {
        guard mailSupported else { return }
        run(.mailTrustForwarder(account: ref))
    }

    /// 关掉「信任转发中转」：没有风险，直接跑（跑完重读 state，「邮箱」一节会刷新）。
    func mailTrustForwarderOff(_ ref: AccountRef) {
        guard phase == .ready, let client, mailSupported, activities[ref] == nil else { return }
        activities[ref] = Activity(kind: .mail)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.mailTrustForwarderOff(ref.tool, key: ref.key), prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.mailLists[ref] = nil
            self.finish(r, failureTitle: "关闭信任转发中转失败", success: r.resultEvent?.message ?? "已关闭")
            await self.afterAction()
        }
    }

    // MARK: iOS 远程设备登录（PROTOCOL 4.15）

    func iosSetup(tool: ToolID = .claude) {
        guard iosLoginSupported else { return }
        run(.iosSetup(tool: tool))
    }

    func iosBind(_ a: Account) {
        guard iosLoginSupported else { return }
        run(.iosBind(account: a.ref, name: a.displayName))
    }

    func iosTest(_ ref: AccountRef) {
        guard phase == .ready, let client, iosLoginSupported, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: account(ref)?.iosLogin?.takesMinutes == true ? .iosPrepare : .ios)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.iosTest(ref.tool, key: ref.key), prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.finish(r, failureTitle: "连接 iOS 设备失败", success: r.resultEvent?.message ?? "已连上 iOS 设备")
            await self.afterAction()
        }
    }

    func iosAuto(_ ref: AccountRef, on: Bool) {
        guard phase == .ready, let client, iosLoginSupported, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .ios)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.iosAuto(ref.tool, key: ref.key, on: on), prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.finish(r, failureTitle: on ? "开启默认 iOS 登录失败" : "关闭默认 iOS 登录失败",
                        success: r.resultEvent?.message ?? (on ? "已开启默认 iOS 登录" : "已关闭默认 iOS 登录"))
            await self.afterAction()
        }
    }

    /// 在 iOS 设备上登录时显不显示手机的实时画面：这台 Mac 上的账号都照它（ref 只是从哪个账号的页面点的）
    func iosScreen(_ ref: AccountRef, on: Bool) {
        guard phase == .ready, let client, iosLoginSupported, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .ios)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.iosScreen(ref.tool, on: on), prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.finish(r, failureTitle: "没改成", success: on ? "以后在 iOS 设备上登录时显示手机的实时画面" : "以后只在要你验证时显示手机的画面")
            await self.afterAction()
        }
    }

    /// 能请来接着登录的：这台 Mac 上登录着的 Gemini 账号（cca 也这样挑；正要登录的就是它自己时 cca 另外问）
    var iosHelpers: [Account] { accounts(.agy).filter { $0.login == .loggedIn && !$0.isAPI } }

    /// 登录的脚本没走完时请谁接着做：这台 Mac 上的账号都照它（ref 只是从哪个账号的页面点的）
    func setIOSHelper(_ ref: AccountRef, _ who: IOSHelper) {
        guard phase == .ready, let client, let now = state?.config?.iosLogin?.helper, now != who, iosLoginSupported, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .ios)
        let prompter = hooks.prompter, name = iosHelpers.first { .account($0.key) == who }?.displayName
        Task { [weak self] in
            let r = await client.execute(.iosHelper(ref.tool, who), prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.finish(r, failureTitle: "没改成", success: Texts.iosHelperSaved(who, name: name))
            await self.afterAction()
        }
    }

    /// 给这个账号的 Team 写的怎么连手机，在这台 Mac 上用得怎么样；没写、不是 Team 给的、旧版 cca 是 nil
    func iosTeamHost(_ a: Account) -> IOSTeamHost? {
        guard iosLoginSupported, let team = a.team else { return nil }
        return state?.config?.iosLogin?.teams?.first { $0.id == team }
    }

    /// 照 Team 写的怎么连手机来（`cca ios import <Team>`）：要在这台 Mac 上运行它的设备解析程序、要去掉这台 Mac 上自己配的时 cca 先问（`consent.ios_import`）
    func iosImport(_ ref: AccountRef, _ team: IOSTeamHost) {
        guard phase == .ready, let client, iosLoginSupported, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .iosImport)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.iosImport(ref.tool, team: team.id), prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.finish(r, failureTitle: "没用上「\(team.name)」的设置", success: r.resultEvent?.message ?? "已改用「\(team.name)」的设置")
            await self.afterAction()
        }
    }

    func iosForget(_ ref: AccountRef, scope: IOSForgetScope) {
        guard phase == .ready, let client, iosLoginSupported, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .ios)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.iosForget(ref.tool, key: scope == .account ? ref.key : nil, scope: scope),
                                         prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            self.finish(r, failureTitle: "移除 iOS 登录设置失败", success: r.resultEvent?.message ?? "已移除")
            await self.afterAction()
        }
    }

    /// 正在改「时区跟出口」的账号和改成的样子（改完、读回 state 以后照 cca 的）
    private(set) var exitTzPending: [AccountRef: Bool] = [:]

    /// 这个账号的「时区跟出口」开着没有（旧版 cca 没有这个字段时当作开着）
    func exitTzOn(_ a: Account) -> Bool { exitTzPending[a.ref] ?? a.exitTz }

    /// 开关一个账号的「时区跟出口」（`cca [codex|agy] tz KEY on|off`）：只改 config.json、不用同意；之后打开的浏览器和 App 才照它
    func setExitTz(_ ref: AccountRef, on: Bool) {
        guard phase == .ready, let client, let a = account(ref), a.can.exitTz, exitTzPending[ref] == nil, on != a.exitTz else { return }
        exitTzPending[ref] = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.exitTz(ref.tool, key: ref.key, on: on), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: on ? "打开时区跟出口失败" : "关掉时区跟出口失败",
                        success: nonEmpty(r.resultEvent?.message) ?? (on ? "已打开时区跟出口" : "已关掉时区跟出口"))
            await self.loadState()
            self.exitTzPending[ref] = nil
        }
    }

    // MARK: 账号专属的浏览器（PROTOCOL 4.4b）

    /// 正在备份、恢复、换配置的账号和那一句进度（「浏览器」一节照它写、灰掉按钮）
    private(set) var browserWorking: [AccountRef: String] = [:]

    /// 「安装」「启用」「处理…」这些（照 `browser.setup.action`）、「换成独立浏览器…」（`browser.offer`）：安装引导从差的那一步接着走，
    /// 后面几步它自己接着做（`cca [codex|agy] browser setup KEY` 的提问会话）
    func browserSetup(_ a: Account) {
        guard phase == .ready, let b = a.browser, b.setup?.canContinue == true || b.canSwitch, browserWorking[a.ref] == nil else { return }
        run(.browserSetup(prefix: prefix(a.tool), key: a.key, name: a.displayName))
    }

    /// 改用 Team 给这个账号定的浏览器配置，或者换回这台 Mac 自己原来的（`cca [codex|agy] browser config team|own KEY`）：cca 先要同意
    /// （`browser_config`，弹窗里的话都是 cca 给的），下次打开它的浏览器时生效
    func browserConfig(_ ref: AccountRef, team: Bool) {
        guard phase == .ready, let client, let a = account(ref), a.can.browser, browserWorking[ref] == nil else { return }
        browserWorking[ref] = Texts.browserSwitching
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserConfig(ref.tool, key: ref.key, team: team), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "换浏览器的配置失败", success: nonEmpty(r.resultEvent?.message) ?? "换好了，下次打开时生效")
            await self.loadState()
            self.browserWorking[ref] = nil
        }
    }

    /// 「机型和系统…」（账号的 `browser.config.pick`）：cca 在 App 里先后问机型、系统（`cca [codex|agy] browser config set KEY` 的提问会话）
    func browserConfigSet(_ a: Account) {
        guard phase == .ready, a.browser?.config?.pick != nil, browserWorking[a.ref] == nil else { return }
        run(.browserConfigSet(prefix: prefix(a.tool), key: a.key, name: a.displayName))
    }

    /// 正在改「自动更新内核」的账号和改成的样子（改完、读回 state 以后照 cca 的）
    private(set) var browserKernelPending: [AccountRef: Bool] = [:]

    /// 这个账号的浏览器跟着自动更新内核没有（`browser.kernel`；没有这一项的不给开关）
    func browserKernelAuto(_ a: Account) -> Bool { browserKernelPending[a.ref] ?? a.browser?.kernel?.auto ?? true }

    /// 开关一个账号的「自动更新内核」（`cca [codex|agy] browser kernel auto on|off KEY`）：只改这台 Mac 上这个账号的记录、不用同意；关了的停在现在这一版
    func setBrowserKernelAuto(_ ref: AccountRef, on: Bool) {
        guard phase == .ready, let client, let k = account(ref)?.browser?.kernel, browserKernelPending[ref] == nil, on != k.auto else { return }
        browserKernelPending[ref] = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserKernelAuto(ref.tool, key: ref.key, on: on), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: on ? "打开自动更新内核失败" : "关掉自动更新内核失败",
                        success: nonEmpty(r.resultEvent?.message) ?? (on ? "已打开自动更新内核" : "已关掉自动更新内核"))
            await self.loadState()
            self.browserKernelPending[ref] = nil
        }
    }

    /// 用得了专属浏览器的账号（`can.browser`），照侧栏里工具和账号的先后：「共享与同步」页的「浏览器」列的就是它们
    var browserAccounts: [Account] { listedTools.flatMap { accounts($0) }.filter(\.can.browser) }

    /// 「共享与同步」页有没有「浏览器」：cca 能一起备份、一起开关自动同步（`hello.browser_sync`），也有这样的账号
    var browsersAvailable: Bool { hello?.browserSync == 1 && !browserAccounts.isEmpty }

    /// 正在开关自动同步的账号和改成的样子（改完、读回 state 以后照 cca 的）
    private(set) var browserSyncPending: [AccountRef: Bool] = [:]
    /// 正在一起开关所有账号的自动同步：改成的样子
    private(set) var browserSyncAllPending: Bool?

    /// 这个账号的浏览器在这台 Mac 上自动和云端同步没有（`browser.sync`；没有这一项的不给开关）
    func browserSyncAuto(_ a: Account) -> Bool { browserSyncAllPending ?? browserSyncPending[a.ref] ?? a.browser?.sync?.auto ?? false }

    /// 开关一个账号的自动同步（`cca [codex|agy] browser sync on|off KEY`）：只改这台 Mac 上这个账号的记录、不用同意；别的设备照旧各管各的
    func setBrowserSync(_ ref: AccountRef, on: Bool) {
        guard phase == .ready, let client, let s = account(ref)?.browser?.sync, browserSyncPending[ref] == nil, browserSyncAllPending == nil, on != s.auto else { return }
        browserSyncPending[ref] = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserSync(ref.tool, key: ref.key, on: on), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: on ? "打开自动同步失败" : "关掉自动同步失败",
                        success: nonEmpty(r.resultEvent?.message) ?? (on ? "已打开自动同步" : "已关掉自动同步"))
            await self.loadState()
            self.browserSyncPending[ref] = nil
        }
    }

    /// 「共享与同步」页「浏览器」的总开关（`cca browser sync on|off --all`）：三种工具云端存得上的账号一起开、一起关
    func setBrowserSyncAll(on: Bool) {
        guard phase == .ready, browsersAvailable, let client, browserSyncAllPending == nil, browserSyncPending.isEmpty,
              browserAccounts.contains(where: { $0.browser?.sync.map { $0.auto != on } ?? false }) else { return }
        browserSyncAllPending = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserSyncAll(on: on), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: on ? "打开自动同步失败" : "关掉自动同步失败",
                        success: nonEmpty(r.resultEvent?.message) ?? (on ? "已打开自动同步" : "已关掉自动同步"))
            await self.loadState()
            self.browserSyncAllPending = nil
        }
    }

    /// 正在「全部备份」（旧版 cca 的「全部备份并同步」）、「全部同步」
    private(set) var browserSavingAll = false
    private(set) var browserSyncingAll = false

    /// cca 把「全部同步」和「全部备份」分开（`hello.browser_sync_now`，4.1.2 起）：「全部备份」只做这台 Mac 管的账号（`browser.owner`）
    var browserSyncNowAvailable: Bool { hello?.browserSyncNow == 1 }

    /// 这个账号的浏览器现在先别动（账号页「浏览器」一节、「共享与同步」页「浏览器」的行照它灰掉按钮）：正在备份、恢复、换配置、一起备份、一起同步，或者这个账号正在打开、登录，开着提问会话
    func browserBusy(_ a: Account) -> Bool {
        browserWorking[a.ref] != nil || browserSavingAll || browserSyncingAll || activity(a.ref) != nil || flow != nil
    }

    /// 「全部备份」（`cca browser backup --all`）：用过浏览器的账号（新的 cca 只做这台 Mac 管的）一个个换上云端更新的、在这台 Mac 上备份、在云端也存一份，
    /// 浏览器开着的跳过；不用同意，做完提示 cca 说的（有没备份成的弹窗说是哪几个、为什么）
    func browserBackupAll() {
        guard phase == .ready, browsersAvailable, let client, !browserSavingAll, !browserSyncingAll, browserWorking.isEmpty else { return }
        browserSavingAll = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserBackupAll, prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "有的账号没备份成", success: nonEmpty(r.resultEvent?.message) ?? "都备份好了")
            await self.loadState()
            self.browserSavingAll = false
        }
    }

    /// 「全部同步」（`cca browser sync now --all`，要 `hello.browser_sync_now`）：存得了云端的账号现在就和云端同步一遍，每台设备都有（在云端单独留一份是
    /// 「全部备份」，只有建 Team 的设备做）；不用同意，做完提示 cca 说的（有没同步成的弹窗说是哪几个、为什么）
    func browserSyncNow() {
        guard phase == .ready, browsersAvailable, browserSyncNowAvailable, let client, !browserSavingAll, !browserSyncingAll, browserWorking.isEmpty else { return }
        browserSyncingAll = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserSyncNow, prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "有的账号没同步成", success: nonEmpty(r.resultEvent?.message) ?? "都同步好了")
            await self.loadState()
            self.browserSyncingAll = false
        }
    }

    /// 「立即同步」（`cca [codex|agy] browser sync now KEY`，要 `hello.browser_sync_now`）：这个账号现在就和云端同步一遍，每台设备都有，不用同意。在这台 Mac 上
    /// 关了自动同步的 cca 不动：不发。做完提示 cca 说的（存上去了、换上了哪台设备的，还是云端已经是最新的），没同步成的弹窗说为什么
    func browserSyncOne(_ ref: AccountRef) {
        guard phase == .ready, browserSyncNowAvailable, let client, let a = account(ref), a.browser?.sync?.auto == true, browserWorking[ref] == nil else { return }
        browserWorking[ref] = Texts.browserSyncing
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserSyncOne(ref.tool, key: ref.key), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "和云端同步失败", success: nonEmpty(r.resultEvent?.message) ?? "已和云端同步")
            await self.loadState()
            self.browserWorking[ref] = nil
        }
    }

    /// 备份账号浏览器的资料（`cca [codex|agy] browser backup KEY`）：不用同意；它的 Chrome 开着时 cca 说先退出（`browser_open`），App 照它的话提示
    func browserBackup(_ ref: AccountRef) {
        guard phase == .ready, let client, let a = account(ref), a.can.browser, browserWorking[ref] == nil else { return }
        browserWorking[ref] = Texts.browserBackingUp
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserBackup(ref.tool, key: ref.key), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "备份浏览器失败", success: nonEmpty(r.resultEvent?.message) ?? "已备份")
            await self.loadState()
            self.browserWorking[ref] = nil
        }
    }

    /// 用一份备份换掉账号浏览器现在的资料（`cca [codex|agy] browser restore KEY 编号`）：cca 先要同意（`browser_restore`，范围是账号和这一份备份，
    /// 弹窗里的话都是 cca 给的），同意了带着授权重跑；现在的先自动备份一份
    func browserRestore(_ ref: AccountRef, backup: String) {
        guard phase == .ready, let client, let a = account(ref), a.can.browser, browserWorking[ref] == nil,
              a.browser?.backups.contains(where: { $0.id == backup }) == true else { return }
        browserWorking[ref] = Texts.browserRestoring
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserRestore(ref.tool, key: ref.key, backup: backup), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "恢复浏览器失败", success: nonEmpty(r.resultEvent?.message) ?? "已恢复")
            await self.loadState()
            self.browserWorking[ref] = nil
        }
    }

    /// 「导出…」：保存面板选好文件（面板问过要不要换掉已有的），再在 App 里的提问会话问两遍口令（`cca [codex|agy] browser export KEY 文件 --force`）
    func browserExport(_ a: Account) {
        guard phase == .ready, a.can.browser, browserWorking[a.ref] == nil else { return }
        let name = Self.browserFileName(a)
        Task { [weak self] in
            guard let self, let path = await self.hooks.chooseBrowserSaveFile(name) else { return }
            self.run(.browserExport(prefix: self.prefix(a.tool), key: a.key, name: a.displayName, path: path))
        }
    }

    /// 「导入…」：打开面板选一份别的 Mac 导出的文件，再在 App 里的提问会话问口令、说是哪台设备什么时候导出的、确认
    /// （`cca [codex|agy] browser import KEY 文件`：不是这个账号的 cca 说 `browser_mismatch`）
    func browserImport(_ a: Account) {
        guard phase == .ready, a.can.browser, browserWorking[a.ref] == nil else { return }
        Task { [weak self] in
            guard let self, let path = await self.hooks.chooseBrowserOpenFile() else { return }
            self.run(.browserImport(prefix: self.prefix(a.tool), key: a.key, name: a.displayName, path: path))
        }
    }

    /// 「存到云端」：把浏览器的资料加密存到 Team 的云端（`cca [codex|agy] browser push KEY`）
    func browserPush(_ ref: AccountRef) {
        guard phase == .ready, let client, let a = account(ref), a.can.browser, browserWorking[ref] == nil else { return }
        browserWorking[ref] = Texts.browserPushing
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserPush(ref.tool, key: ref.key), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "存到云端失败", success: nonEmpty(r.resultEvent?.message) ?? "已存到云端")
            await self.loadState()
            self.browserWorking[ref] = nil
        }
    }

    /// 「从云端恢复…」：换成 Team 云端最新的那一份（`cca [codex|agy] browser pull KEY`）：cca 先要同意（`browser_pull`），现在的先自动备份一份
    func browserPull(_ ref: AccountRef) {
        guard phase == .ready, let client, let a = account(ref), a.can.browser, browserWorking[ref] == nil else { return }
        browserWorking[ref] = Texts.browserPulling
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.browserPull(ref.tool, key: ref.key), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: "从云端恢复失败", success: nonEmpty(r.resultEvent?.message) ?? "已从云端恢复")
            await self.loadState()
            self.browserWorking[ref] = nil
        }
    }

    /// 导出时保存面板先填的文件名：账号的名字（`/`、`:` 换成 `-`）后面接「 浏览器资料.ccab」
    nonisolated static func browserFileName(_ a: Account) -> String {
        a.displayName.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-") + " 浏览器资料.ccab"
    }

    // MARK: 模型检测

    /// 正在检测模型的账号和开始的时间（「模型检测」一节照它说检测了多久、灰掉按钮）：一次要几分钟，不占 activities（不挡这个账号别的操作）
    private(set) var fingerprinting: [AccountRef: Date] = [:]

    /// 模型检测（`cca [codex|agy] fingerprint KEY --json`，PROTOCOL 3.6）：经账号的出口在交互会话里给旗舰、次旗舰各出 3 道题，几分钟
    /// （这台电脑上一次只检测一个账号：前面有在检测的，cca 排着队等，state 的 `fingerprint_busy.queued` 说在排队）；
    /// 结论记进账号目录，做完再读一次 state（账号页「模型检测」一节照 `fingerprint` 画）。提示说这一次的结论（有疑似降智的是警告）；
    /// 刚检测过、正在别处检测（fp_recent、fp_busy：state 还没跟上，别的设备刚查过）只提示 cca 的那句话；别的没检测（没登录、端口连不上……）
    /// 照失败说，补救照 cca 记的 fail 事件（没登录给「登录」）
    func checkModels(_ ref: AccountRef) {
        guard phase == .ready, let client, let a = account(ref), a.can.fingerprint, fingerprinting[ref] == nil else { return }
        fingerprinting[ref] = Date()
        let prompter = hooks.prompter
        track { [weak self] in
            let (doc, r) = await client.document(.fingerprint(ref.tool, key: ref.key), as: FingerprintDoc.self, prompter: prompter)
            guard let self else { return }
            self.fingerprinting[ref] = nil
            let row = doc?.accounts.first { $0.key == ref.key } ?? doc?.accounts.first
            if r.isSuccess, let res = row?.result {
                self.showToast(Texts.fingerprintToast(res), res.alarming ? .warning : .success)
            } else if r.isSuccess, let skip = row?.skipped, ["recent", "done", "busy"].contains(skip.why) {
                self.showToast(skip.text ?? "这个账号刚检测过", .info)
            } else if r.isSuccess, let skip = row?.skipped {
                let f = Failure(reason: .command, code: r.last?.events.compactMap(\.fail).last?.code, message: skip.text ?? "这个账号这次没有检测",
                                stderrTail: r.last?.stderrText.lastLines(12) ?? "", exitCode: r.last?.exitCode, tool: ref.tool, key: ref.key)
                self.present(.failure(FailureInfo(title: "模型检测没做成", failure: f)))
            } else {
                self.finish(r, failureTitle: "模型检测失败", success: "模型检测完成")
            }
            await self.loadState()
        }
    }

    /// 模型检测的阈值（state 的 `config.fingerprint_threshold`；旧版 cca 没有：nil，设置里不给这一节）
    var fingerprintThreshold: FingerprintThresholdSetting? { state?.config?.fingerprintThreshold }
    /// 正在改的工具和改成的（改完、读回 state 以后照 cca 的）
    private(set) var fingerprintThresholdPending: [ToolID: Int] = [:]
    /// 这种工具现在的阈值（正在改的是改成的那个）
    func fingerprintThresholdValue(_ t: ToolID) -> Int? { fingerprintThresholdPending[t] ?? fingerprintThreshold?.percent(t) }

    /// 改一种工具的模型检测的阈值（`cca [codex|agy] fingerprint threshold 百分比`，PROTOCOL 3.6）：只改 config.json；已有的结论 cca 读的时候
    /// 照新的阈值说，读回 state 就是新的
    func setFingerprintThreshold(_ t: ToolID, percent p: Int) {
        guard phase == .ready, let client, let s = fingerprintThreshold, fingerprintThresholdPending[t] == nil,
              p != fingerprintThresholdValue(t), (s.min...s.max).contains(p) else { return }
        fingerprintThresholdPending[t] = p
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.fpThreshold(t, percent: p), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改模型检测的阈值失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.fingerprintThresholdPending[t] = nil
        }
    }

    /// 官方账号的会话限制（state 的 `config.session_limits`，cca 4.0.22 起；旧版 cca 没有：nil，设置里不给这一节）
    var sessionLimits: SessionLimitsSetting? { state?.config?.sessionLimits }
    /// 正在改的项和改成的（改完、读回 state 以后照 cca 的）
    private(set) var sessionLimitPending: [SessionLimitsSetting.Key: Int] = [:]
    /// 这一项现在的（正在改的是改成的那个）
    func sessionLimitValue(_ k: SessionLimitsSetting.Key) -> Int? { sessionLimitPending[k] ?? sessionLimits?.items[k]?.value }

    /// 改一项会话限制（`cca session-limits 项 数`，PROTOCOL 2.2）：只改 config.json，以后启动的会话照新的算
    func setSessionLimit(_ k: SessionLimitsSetting.Key, to n: Int) {
        guard phase == .ready, let client, let item = sessionLimits?.items[k], sessionLimitPending[k] == nil,
              n != sessionLimitValue(k), (0...item.max).contains(n) else { return }
        sessionLimitPending[k] = n
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.sessionLimit(key: k.rawValue, value: n), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改会话限制失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.sessionLimitPending[k] = nil
        }
    }

    // MARK: 账号风控（PROTOCOL 2.2 的 config.risk、account.risk、state.risk）

    var riskAvailable: Bool { hello?.risk == 1 && state?.risk != nil }
    var cemeteryAvailable: Bool { (hello?.cemetery ?? 0) >= 1 && state?.cemetery != nil }
    /// 有触发 SafeGuard 的次数（PROTOCOL 2.2 的 `safeguard`）
    var safeguardAvailable: Bool { (hello?.safeguard ?? 0) >= 1 && state?.safeguard != nil }
    var cemeterySort: CemeterySortOrder = .recent
    /// 「分组对比」按套餐还是按来源；换了就回到全部账号
    var cemeteryAxis: CemeteryAxis = .plan {
        didSet { if cemeteryAxis != oldValue { cemeteryGroupID = nil } }
    }
    /// 只看哪一组（`by_plan`、`by_source` 的 `id`）；nil 是全部账号
    var cemeteryGroupID: String?
    /// 选中的那一组；没有了（像最后一个没标记的也标上了）就是全部账号
    var cemeteryGroup: StateCemetery.Group? {
        cemeteryGroupID.flatMap { id in state?.cemetery?.groups(cemeteryAxis).first { $0.id == id } }
    }
    /// 正在标的套餐、来源、属于哪个 Team（空的是清掉）：读到新的 state 以前先照它显示
    private(set) var cemeteryMarking: [CemeteryMark: String] = [:]
    var riskSettings: RiskSettings? { state?.config?.risk }
    private(set) var riskInterceptPending: Bool? = nil
    private(set) var riskKnobPending: [RiskSettings.KnobKey: Int] = [:]
    private(set) var riskWatchPending: [ToolID: Bool] = [:]
    private(set) var safeguardWarnPending: Bool? = nil
    private(set) var riskBusy = false

    /// 启动前检不检查（默认不检查，只评分；正在改的照要改成的）。三项时间间隔只在它开着时用，界面上也只在那时列
    var riskInterceptOn: Bool { riskInterceptPending ?? riskSettings?.intercept.value ?? false }

    func riskKnobValue(_ k: RiskSettings.KnobKey) -> Int? { riskKnobPending[k] ?? riskSettings?.knobs[k]?.value }

    /// 这种工具的官方账号查不查风控（正在改的照要改成的）；旧版 cca 三种都查
    func riskWatched(_ t: ToolID) -> Bool { riskWatchPending[t] ?? riskSettings?.watches(t) ?? true }

    /// 查哪几种工具的账号；旧版 cca 没有这几个开关：nil
    var riskWatchedTools: [ToolID]? {
        guard let s = riskSettings, !s.watch.isEmpty else { return nil }
        return ToolID.allKnown.filter { riskWatched($0) }
    }

    /// 这种工具有没有这个开关（旧版 cca 没有）
    func riskWatchable(_ t: ToolID) -> Bool { riskSettings?.watch[t] != nil }

    func setRiskWatch(_ t: ToolID, _ on: Bool) {
        guard phase == .ready, let client, riskWatchable(t), riskWatchPending[t] == nil, on != riskWatched(t) else { return }
        riskWatchPending[t] = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskWatch(t, on: on), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改 \(Texts.product(t)) 账号的风控检测失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.riskWatchPending[t] = nil
        }
    }

    /// 触发 SafeGuard 以后提不提醒（正在改的照要改成的）；旧版 cca 没有这个开关
    var safeguardWarnOn: Bool { safeguardWarnPending ?? riskSettings?.safeguard?.value ?? false }

    /// 正建议停一停的有几个账号（侧栏右边的标签）
    func safeguardPaused(now: Double) -> Int { accounts(.claude).filter { $0.safeguard?.pausedUntil(now: now) != nil }.count }

    func setSafeguardWarn(_ on: Bool) {
        guard phase == .ready, let client, riskSettings?.safeguard != nil, safeguardWarnPending == nil, on != safeguardWarnOn else { return }
        safeguardWarnPending = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskSafeguard(on: on), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改「\(Texts.safeguardWarnLabel)」失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.safeguardWarnPending = nil
        }
    }

    func setRiskIntercept(_ on: Bool) {
        guard phase == .ready, let client, riskSettings != nil, riskInterceptPending == nil, on != riskInterceptOn else { return }
        riskInterceptPending = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskIntercept(on: on), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改「\(Texts.riskInterceptLabel)」失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.riskInterceptPending = nil
        }
    }

    func setRiskKnob(_ k: RiskSettings.KnobKey, to n: Int) {
        guard phase == .ready, let client, let item = riskSettings?.knobs[k], riskKnobPending[k] == nil,
              n != riskKnobValue(k), (0...item.max).contains(n) else { return }
        riskKnobPending[k] = n
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskKnob(key: k.rawValue, value: n), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改账号风控设置失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.riskKnobPending[k] = nil
        }
    }

    /// 标记为已封号，先问一次（`cca risk banned`：记录保留 30 天，docs/dev/risk.md）
    func markAccountBanned(_ ref: AccountRef) {
        guard let a = account(ref), !a.isAPI else { return }
        markBanned(ref.tool, target: a.key, name: a.displayName,
                   detail: "标记后 30 天内（删掉这个账号也算）：\n1. 它不能再启动，其他 \(Texts.product(ref.tool)) 账号也不能用它用过的出口；\n2. 和它关联深的账号会提高风险分。")
    }

    /// 「Claude 墓碑」里已移出或删除的补标记（`cca risk banned 邮箱`）：只算进那里的统计，不影响别的账号
    func markGoneBanned(_ item: StateCemetery.TombItem) {
        guard item.markable else { return }
        markBanned(.claude, target: item.email, name: item.name, detail: Texts.cemeteryMarkDetail(item, now: Date().timeIntervalSince1970))
    }

    /// 标一个 Claude 账号的套餐、来源、属于哪个 Team（`cca risk mark`）；value 空的是清掉标记。几个账号能接着标，不用等上一个
    func markCemetery(_ mark: CemeteryMark, _ value: String, name: String) {
        guard phase == .ready, let client, state?.cemetery?.grouped == true, cemeteryMarking[mark] == nil else { return }
        cemeteryMarking[mark] = value
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskMark(mark.who, mark.item, value), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "标记「\(name)」失败", success: nonEmpty(res.resultEvent?.message) ?? "已标记")
            await self.loadState()
            self.cemeteryMarking[mark] = nil
        }
    }

    private func markBanned(_ tool: ToolID, target: String, name: String, detail: String) {
        guard phase == .ready, let client, !riskBusy else { return }
        riskBusy = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let ask = ConsentEvent(item: .riskConflict, scope: "ban:\(target)", grant: "risk_ban:\(target)",
                                   title: "把「\(name)」标记为已封号", question: "确认这个账号已经被封了吗？", detail: detail,
                                   severity: .warn, defaultYes: false)
            let ok = await prompter.confirm(ask)
            guard let self else { return }
            if !ok {
                self.riskBusy = false
                return
            }
            let res = await client.execute(.riskBan(tool, key: target), prompter: prompter)
            self.finish(res, failureTitle: "标记封号失败", success: nonEmpty(res.resultEvent?.message) ?? "已标记为封号")
            await self.loadState()
            self.riskBusy = false
        }
    }

    /// 撤销封号标记，或者说疑似封号是误报
    func unbanRiskTarget(tool: ToolID, target: String, label: String) {
        guard phase == .ready, let client, !riskBusy else { return }
        riskBusy = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskUnban(tool, target: target), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "撤销「\(label)」的封号标记失败", success: nonEmpty(res.resultEvent?.message) ?? "已撤销")
            await self.loadState()
            self.riskBusy = false
        }
    }

    /// 选过「这个项目以后不再问」的恢复提醒
    func unmuteRiskRepo(tool: ToolID?, target: String?) {
        guard phase == .ready, let client, !riskBusy else { return }
        riskBusy = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.riskUnmute(tool, target: target), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "恢复提醒失败", success: nonEmpty(res.resultEvent?.message) ?? "已恢复提醒")
            await self.loadState()
            self.riskBusy = false
        }
    }

    /// cca 给了三种工具各一份（`hello.reviewers` 和 state 的 `config.reviewers`，4.1.6 起）：设置里一种工具的会话一份。
    /// 没有的旧版 cca 只评 Claude Code 的会话（`config.reviewer`）
    var reviewersPerTool: Bool { hello?.reviewers == 1 && state?.config?.reviewers != nil }
    /// 设置里给哪几种工具的会话选评审：显示着的工具，照总览的先后（没启用的那种没有会话可评，`cca codex|agy` 也不跑）；
    /// 旧版 cca 只有 Claude Code 的，再旧的（没有 `config.reviewer`）一种都没有：设置里不给这一节
    var reviewedTools: [ToolID] {
        guard let c = state?.config else { return [] }
        if reviewersPerTool, let all = c.reviewers { return visibleTools.filter { all[$0] != nil } }
        return c.reviewer == nil ? [] : [.claude]
    }
    /// 这种工具的会话请谁评审（`config.reviewers` 的那一份；旧版 cca 只有 Claude Code 的会话的 `config.reviewer`）
    func reviewer(_ reviewed: ToolID) -> ReviewerSetting? {
        guard let c = state?.config else { return nil }
        if reviewersPerTool, let r = c.reviewers?[reviewed] { return r }
        return reviewed == .claude ? c.reviewer : nil
    }
    /// 有一种工具的会话选了由谁评审（「会话与评审」页、导图空着时怎么说）
    var reviewerOn: Bool { reviewedTools.contains { reviewer($0).map { $0.choice != .off } == true } }
    /// 选好的只管由谁评审，启动时打开了的会话才评审（`hello.review_launch`，4.1.28 起）；旧版 cca 选了以后新启动的会话都评审
    var reviewPerSession: Bool { hello?.reviewLaunch == 1 }
    /// 用这种工具启动会话时能不能打开并行评审（`--review`）、由谁评审：选好了、账号还在列表里的才有；旧版 cca 是 nil
    func sessionReviewer(_ tool: ToolID) -> ReviewerSetting? {
        guard reviewPerSession, let r = reviewer(tool), r.choice != .off, r.name != nil else { return nil }
        return r
    }
    /// 正在换成的（评哪种工具的会话 → 换成的；换完、读回 state 以后照 cca 的）
    private(set) var reviewerPending: [ToolID: ReviewerChoice] = [:]
    /// 现在选着的（正在换的是换成的那个）
    func reviewerChoice(_ reviewed: ToolID) -> ReviewerChoice { reviewerPending[reviewed] ?? reviewer(reviewed)?.choice ?? .off }
    /// 能请来评审这种工具的会话的：另外两种工具的账号（同一种工具自己评自己不行），照总览里的先后
    func reviewerAccounts(for reviewed: ToolID) -> [Account] { visibleTools.filter { $0 != reviewed }.flatMap { accounts($0) } }

    /// 换评审这种工具的会话的账号、不评审（`cca [codex|agy] reviewer 工具:账号|off`，PROTOCOL 2.2）：只改 config.json。
    /// 几种工具的可以接着改（cca 一个接一个地跑），同一种的等上一次改完
    func setReviewer(_ reviewed: ToolID, _ c: ReviewerChoice) {
        guard phase == .ready, let client, reviewer(reviewed) != nil, reviewerPending[reviewed] == nil, reviewerKnobPending[reviewed] == nil,
              c != reviewerChoice(reviewed) else { return }
        reviewerPending[reviewed] = c
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.reviewer(reviewed, c), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改并行评审失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.reviewerPending[reviewed] = nil
        }
    }

    /// 正在换的模型、思考强度、快速模式（评哪种工具的会话 → 换的那一项；换完、读回 state 以后照 cca 的）
    private(set) var reviewerKnobPending: [ToolID: ReviewerKnob] = [:]
    /// 评审这种工具的会话现在用的（正在换的是换成的那个）
    func reviewerKnobs(_ reviewed: ToolID) -> ReviewerKnobs? {
        guard let r = reviewer(reviewed) else { return nil }
        return reviewerKnobPending[reviewed].map { r.knobs.with($0, usual: r.usual) } ?? r.knobs
    }

    /// 换评审用的模型、思考强度、快速模式（`cca [codex|agy] reviewer --model …` 这些）：选的是默认的那个就改回默认，以后默认的变了跟着变
    func setReviewerKnob(_ reviewed: ToolID, _ k: ReviewerKnob) {
        guard phase == .ready, let client, let r = reviewer(reviewed), r.choice != .off, r.choices != nil, reviewerPending[reviewed] == nil,
              reviewerKnobPending[reviewed] == nil, let now = reviewerKnobs(reviewed), r.knobs.with(k, usual: r.usual) != now else { return }
        reviewerKnobPending[reviewed] = k
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.reviewerKnob(reviewed, k), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "修改并行评审失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.reviewerKnobPending[reviewed] = nil
        }
    }

    // MARK: 代理中转（分流页的「代理中转」，PROTOCOL 2.5）

    /// 这一边（路由器 / 内置代理）各个 Team 的中转（state 的 `config.relay`）；没有 Team 定中转、旧版 cca 没有时是空的
    func relayTeams(_ p: RelayPlace) -> [RelayTeam] { state?.config?.relay?.teams(p) ?? [] }

    /// 正在改的中转：哪一边哪个 Team 的、改什么。一次只改一样（都可能同步路由器）
    struct RelayJob: Equatable, Sendable {
        enum Kind: Equatable, Sendable {
            /// 换成哪个中转（`RelayTeam.direct`：网络直连）
            case use(String)
            /// 几个 Team 共用的节点改成优先用这个 Team 的中转
            case prefer
            /// 给哪个中转测速
            case speed(String)
            /// 改哪个中转的优选 IP
            case ips(String)
        }
        var team: String
        var place: RelayPlace
        var kind: Kind
    }
    private(set) var relayJob: RelayJob?
    /// 「测延迟」的结果（两边各一份）；换了中转、优选 IP 以后不算数了，去掉
    private(set) var relayDelays: [RelayPlace: [RelayTeam]] = [:]
    private(set) var relayTesting: RelayPlace?
    /// 正在填哪个中转的优选 IP（`text` 是输入框里的字）
    struct RelayDraft: Equatable, Sendable {
        var team: String
        var place: RelayPlace
        var node: String
        var text: String
    }
    var relayDraft: RelayDraft?

    /// 选单上显示的那个（正在换的是换成的那个）
    func relayUse(_ t: RelayTeam, _ p: RelayPlace) -> String {
        if let j = relayJob, j.team == t.team, j.place == p, case .use(let n) = j.kind { return n }
        return t.use
    }

    /// 正在给这个中转测速
    func relaySpeeding(_ t: RelayTeam, _ p: RelayPlace, node: String) -> Bool {
        relayJob == RelayJob(team: t.team, place: p, kind: .speed(node))
    }

    /// 换中转（`cca relay use`）：只切内核里的策略组，开着的会话不断
    func useRelay(_ t: RelayTeam, _ p: RelayPlace, name: String) {
        guard name != relayUse(t, p), name == RelayTeam.direct || t.relays.contains(where: { $0.name == name }) else { return }
        runRelay(RelayJob(team: t.team, place: p, kind: .use(name)), .relayUse(team: t.team, place: p, name: name), failureTitle: "换中转没有完成")
    }

    /// 共用着节点的那几个 Team（账号的节点在几个 Team 里都要经中转连，一个节点只能经一个 Team 的）：要选优先用谁的。没有共用的、旧版 cca 时是空的
    func relayRivals(_ p: RelayPlace) -> [RelayTeam] { relayTeams(p).filter { $0.prefer != nil } }

    /// 选单上显示的优先用谁的（正在换的是换成的那个）；还没选过、现在用的是别的设备的 Team 的是 nil
    func relayPreferred(_ p: RelayPlace) -> String? {
        if let j = relayJob, j.place == p, j.kind == .prefer { return j.team }
        let all = relayRivals(p)
        return all.contains(where: \.preferOpen) ? nil : all.first { $0.prefer == true }?.team
    }

    /// 几个 Team 共用的节点优先用这个 Team 的中转（`cca relay prefer`）：路由器上要重载一次（先问）
    func preferRelay(_ t: RelayTeam, _ p: RelayPlace) {
        guard t.prefer != nil, t.team != relayPreferred(p) else { return }
        runRelay(RelayJob(team: t.team, place: p, kind: .prefer), .relayPrefer(team: t.team, place: p), failureTitle: "没能换成优先用「\(t.name)」的中转")
    }

    /// 给走 Cloudflare 的中转测速、换上最快的几个优选 IP（`cca relay speedtest`，约半分钟）
    func speedRelay(_ t: RelayTeam, _ p: RelayPlace, node: String) {
        runRelay(RelayJob(team: t.team, place: p, kind: .speed(node)), .relaySpeed(team: t.team, place: p, node: node), failureTitle: "测速没有完成")
    }

    /// 自己填优选 IP（`cca relay ip`）；空的是不用。是不是 IP 由 cca 查，没改成时输入框留着
    func setRelayIPs(_ t: RelayTeam, _ p: RelayPlace, node: String, ips: [String]) {
        let draft = relayDraft
        runRelay(RelayJob(team: t.team, place: p, kind: .ips(node)), .relayIPs(team: t.team, place: p, node: node, ips: ips),
                 failureTitle: "修改优选 IP 没有完成") { [weak self] in
            if self?.relayDraft == draft { self?.relayDraft = nil }
        }
    }

    /// done：记下了（生效了，或者要等路由器下次同步）
    private func runRelay(_ job: RelayJob, _ command: CcaCommand, failureTitle: String, done: (@MainActor () -> Void)? = nil) {
        guard phase == .ready, let client, relayJob == nil else { return }
        relayJob = job
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter)
            guard let self else { return }
            self.relayDelays[job.place] = nil
            if case .refused = r.status {   // 不让路由器现在重载：cca 已经记下了，下次同步时生效
                self.showToast(Texts.relayLater, .info)
                done?()
            } else {
                self.finish(r, failureTitle: failureTitle, success: nonEmpty(r.resultEvent?.message) ?? "已修改")
                if r.isSuccess { done?() }
            }
            await self.afterAction()
            self.relayJob = nil
        }
    }

    /// 测各个中转、经中转的节点通不通、多快（`cca relay test --json`）
    func testRelays(_ p: RelayPlace) {
        guard phase == .ready, let client, relayTesting == nil, relayJob == nil else { return }
        relayTesting = p
        Task { [weak self] in
            let (doc, r) = await client.document(.relayTest(p), as: RelayDoc.self, prompter: nil)
            guard let self else { return }
            self.relayTesting = nil
            guard r.isSuccess, let doc else {
                self.finish(r, failureTitle: "没能测延迟", success: nil)
                return
            }
            self.relayDelays[p] = doc.teams
            if !doc.running {
                self.showToast(p == .router ? "连不上路由器上的 Clash，没能测延迟" : "内置代理的内核现在没有运行，没能测延迟", .warning)
            }
        }
    }

    /// 账号页“没装 X 命令”旁边的「安装」：终端打不开是因为没装命令、cca 也有辅助安装时才有。
    func installCLIHandoff(for a: Account) -> Handoff? {
        guard installCLISupported, !a.can.cli, a.canWhy["cli"] == .toolMissing else { return nil }
        return .installCLI(prefix: prefix(a.tool), tool: a.tool)
    }

    func loginHandoff(_ a: Account) -> Handoff {
        if iosLoginSupported, a.iosLogin?.ready == true, a.iosLogin?.auto == true {
            return .iosLogin(prefix: prefix(a.tool), key: a.key, name: a.displayName, relogin: a.login != .loggedOut)
        }
        return a.login == .loggedOut ? .login(prefix: prefix(a.tool), key: a.key, name: a.displayName)
            : .relogin(prefix: prefix(a.tool), key: a.key, name: a.displayName)
    }

    /// 登录、重新登录。默认开启了 iOS 设备登录的账号直接在 App 提问会话里经 Swipt 完成；其余在终端里打开账号专属的浏览器。
    func relogin(_ a: Account) {
        if phoneLoginBlocks(a.ref, onPhone: false) { return }
        reloginStarted[a.ref] = Date().timeIntervalSince1970
        if iosLoginSupported, a.iosLogin?.ready == true, a.iosLogin?.auto == true {
            reloginOnIOS(a)
            return
        }
        let h = loginHandoff(a)
        if a.login == .loggedIn, !loginExpired(a) {
            present(.handoff(h))
        } else {
            runInTerminal(h)
        }
    }

    /// 通过配好的远程 iOS 设备完成登录（提问会话，在它自己的窗口里：`cca [codex|agy] login KEY --ios`）。
    func reloginOnIOS(_ a: Account) {
        guard iosLoginSupported else { return }
        reloginStarted[a.ref] = Date().timeIntervalSince1970
        run(.iosLogin(prefix: prefix(a.tool), key: a.key, name: a.displayName, relogin: a.login != .loggedOut))
    }

    /// 强制在终端里用这台 Mac 上的浏览器登录（`cca [codex|agy] login KEY --local`）。
    func reloginLocal(_ a: Account) {
        if phoneLoginBlocks(a.ref, onPhone: false) { return }
        reloginStarted[a.ref] = Date().timeIntervalSince1970
        let h = Handoff.localLogin(prefix: prefix(a.tool), key: a.key, name: a.displayName, relogin: a.login != .loggedOut)
        if a.login == .loggedIn, !loginExpired(a) {
            present(.handoff(h))
        } else {
            runInTerminal(h)
        }
    }

    // MARK: 重置额度

    /// 重置额度（ChatGPT 账号，`cca codex reset KEY --json`，PROTOCOL 4.5）：cca 先要同意（reset_credit，默认不同意：
    /// 会用掉一次重置机会），同意后重置，带回重置后的用量。用量还不需要重置时 OpenAI 不扣次数，只提示一句。
    /// 同意之后就会用掉一次：跑完为止，App 退出也不杀（PROTOCOL 1），所以不登记到 cancelOnQuit。
    func resetQuota(_ ref: AccountRef) {
        guard phase == .ready, let client, activity(ref) == nil else { return }
        activities[ref] = Activity(kind: .reset)
        let prompter = hooks.prompter
        Task { [weak self] in
            let (doc, r) = await client.document(.reset(ref.tool, key: ref.key), as: ResetDoc.self, prompter: prompter)
            guard let self else { return }
            self.activities[ref] = nil
            if let u = doc?.usage, let k = u.key ?? u.account {
                self.usageRuns[ref.tool, default: [:]][k] = u
                self.hooks.accountsChanged()
            }
            let text = nonEmpty(doc?.message) ?? "已重置额度"
            if r.isSuccess, doc?.outcome == .nothingToReset {
                self.showToast(text, .info)
            } else {
                self.finish(r, failureTitle: "重置额度失败", success: text)
            }
            await self.afterAction()
            // 重置成了却没读到重置后的用量：再查一次，不然页面上还是重置前的数
            if r.isSuccess, doc?.didReset == true, doc?.usage == nil {
                self.refreshUsage(tool: ref.tool, key: ref.key, manual: false)
            }
        }
    }

    // MARK: 桌面客户端更新

    /// 连上 cca 之后才开始定时。App 隐藏时也检查客户端更新；默认检查不安装（允许自动更新时由 cca 在检查里顺带装上），开发和演示模式不自动运行。
    private func reconcileBackgroundPolling() {
        scheduler.updateUsagePolling(enabled: phase == .ready)
        scheduler.updateElsewherePolling(enabled: phase == .ready)
        scheduler.updateClientChecks(enabled: phase == .ready && !isFixtureMode && hello?.devMode != true)
    }

    // MARK: 账号连着的设备（PROTOCOL 3.4）

    /// 账号页的「设备」看得见时才定时查（换了账号马上查一次）；看不见、cca 说没有就停
    private func reconcileDevicesPolling(restart: Bool = false) {
        scheduler.updateDevicesPolling(enabled: phase == .ready && devicesRef != nil, restart: restart)
    }

    private func pollDevices() {
        guard let r = devicesRef, hooks.systemConditions().idleSeconds < UsagePolling.awayAfter else { return }   // 走开了：没人看
        refreshDevices(r, manual: false)
    }

    /// 问一次这个账号连着哪些设备。查不成时上次查到的照样显示，旁边说原因
    func refreshDevices(_ ref: AccountRef, manual: Bool) {
        guard phase == .ready, let client, !devicesLoading.contains(ref), account(ref)?.can.devices == true else { return }
        devicesLoading.insert(ref)
        track { [weak self] in
            let (doc, r) = await client.document(.devices(ref.tool, key: ref.key, auto: !manual), as: DevicesDoc.self, prompter: nil)
            guard let self else { return }
            self.devicesLoading.remove(ref)
            if let doc, let a = doc.account(ref.key) {
                self.devices[ref] = DevicesSnapshot(doc: doc, account: a, error: nil,
                                                    fetchedEpoch: doc.generatedEpoch ?? Date().timeIntervalSince1970)
            } else if r.failure?.reason != .cancelled {
                var s = self.devices[ref] ?? DevicesSnapshot()
                s.error = nonEmpty(r.failure?.message) ?? "无法获取使用这个账号的设备"
                self.devices[ref] = s
            }
        }
    }

    // MARK: 别的设备上在用（总览）

    /// 查成以后多久还算数：过了就当不知道（不标在用）
    static let elsewhereFresh: TimeInterval = 15 * 60
    /// 窗口、面板都看不见时多久查一次
    static let elsewhereHidden: TimeInterval = 10 * 60

    /// 这个账号在别的设备上在用：那几台的名字。账号页的「设备」刚查过（更新）时用它的
    func elsewhereNames(_ ref: AccountRef, now: Double = Date().timeIntervalSince1970) -> [String] {
        var names = elsewhere[ref] ?? []
        var at = elsewhereEpoch[ref.tool] ?? 0
        if let s = devices[ref], let a = s.account, let f = s.fetchedEpoch, f > at {
            names = Self.inUseElsewhere(a)
            at = f
        }
        return now - at < Self.elsewhereFresh ? names : []
    }

    /// 别的设备里在用的（这台 Mac 自己不算）
    static func inUseElsewhere(_ a: DevicesAccount) -> [String] {
        a.devices.filter { !$0.isMe && $0.state == .inUse }.map(\.name)
    }

    /// since：距上次查成不到这么多秒的不查（定时的：看得见时到点就查、看不见时 elsewhereHidden；刚打开窗口的：60 秒）
    private func pollElsewhere(since: TimeInterval? = nil) {
        guard phase == .ready, hooks.systemConditions().idleSeconds < UsagePolling.awayAfter else { return }   // 走开了：不查
        let now = Date().timeIntervalSince1970
        let gap = since ?? (isVisible ? 0 : Self.elsewhereHidden)
        for tool in visibleTools where accounts(tool).contains(where: { $0.can.devices }) {
            if now - (elsewhereEpoch[tool] ?? 0) < gap { continue }
            refreshElsewhere(tool)
        }
    }

    /// 问一次这个工具里经服务器同步的账号都连着哪些设备。查不成时留着上次的（过了 elsewhereFresh 就不标了）
    func refreshElsewhere(_ tool: ToolID) {
        guard phase == .ready, let client, !elsewhereLoading.contains(tool) else { return }
        elsewhereLoading.insert(tool)
        track { [weak self] in
            let (doc, _) = await client.document(.devicesAll(tool), as: DevicesDoc.self, prompter: nil)
            guard let self else { return }
            self.elsewhereLoading.remove(tool)
            guard let doc else { return }
            for ref in self.elsewhere.keys where ref.tool == tool { self.elsewhere[ref] = nil }
            for a in doc.accounts {
                let names = Self.inUseElsewhere(a)
                if !names.isEmpty { self.elsewhere[AccountRef(tool: tool, key: a.key)] = names }
            }
            self.elsewhereEpoch[tool] = Date().timeIntervalSince1970
        }
    }

    // MARK: Team（PROTOCOL 4.14）

    /// cca 有 Team（`hello.team` 是 App 认识的版本；旧版 cca 没有：「共享与同步」页没有 Team、不按 Team 筛选、不调 `cca team`）。
    /// 3.6.0 以前这一页看的是 `config.policy`（维护者的共享），现在只看这一项
    var teamAvailable: Bool { hello?.team == TeamAPI.version }
    /// cca 能导出、导入、修改 Team 的配置（`hello.team_config`，PROTOCOL 4.14；3.6.13 及以前的 cca 的 `team import` 只认 `--mine`）
    var teamConfigAvailable: Bool { teamAvailable && hello?.teamConfig == TeamAPI.config }
    /// cca 能在线升级、续费浏览器服务（`hello.team_upgrade`，PROTOCOL 4.14）；旧版 cca 只能输激活码
    var teamUpgradeAvailable: Bool { teamAvailable && hello?.teamUpgrade == TeamAPI.upgrade }
    /// 这台设备在的 Team，照加入的先后
    var teams: [TeamEntry] { teamAvailable ? state?.config?.teams ?? [] : [] }

    /// 按 Team 筛选账号：侧栏、总览、菜单栏面板共用这一个选择（记在设置里）。只管显示：账号表、启动器、排序都照全部的
    var teamFilter: TeamFilter = .all {
        didSet {
            guard teamFilter != oldValue else { return }
            defaults.set(teamFilter.stored, forKey: Prefs.teamFilter)
        }
    }
    /// 在至少一个 Team 里才有得筛
    var teamFilterAvailable: Bool { !teams.isEmpty }
    /// 现在生效的筛选：不在任何 Team 里、选的那个 Team 已经不在了（退出了）时是全部
    var activeTeamFilter: TeamFilter {
        guard teamFilterAvailable else { return .all }
        if case .team(let id) = teamFilter, !teams.contains(where: { $0.id == id }) { return .all }
        return teamFilter
    }
    /// 读到新的 state 以后：记着的筛选指着的 Team 已经不在了（退出了）就改回全部——不然以后再加入同一个 Team，筛选会自己变回去；
    /// 不在了的 Team 留在内存里的（问到的设备、展开着、填了一半的邀请）也清掉。还没读到 state、cca 没有 Team 时不动
    private func dropGoneTeams() {
        guard teamAvailable, state != nil else { return }
        let ids = Set(teams.map(\.id))
        if case .team(let id) = teamFilter, !ids.contains(id) { teamFilter = .all }
        if teams.isEmpty, teamFilter != .all { teamFilter = .all }
        teamSnapshots = teamSnapshots.filter { ids.contains($0.key) }
        teamExpanded = teamExpanded.filter { ids.contains($0) }
        teamBrowserOpen = teamBrowserOpen.filter { ids.contains($0) }
        if let t = browserPlansShown, !ids.contains(t) { browserPlansShown = nil }
        if let t = teamInvite.team, !ids.contains(t) { teamInvite = TeamInviteDraft() }
        if let r = teamRename, !ids.contains(r.team) { teamRename = nil }
        if let r = teamAlias, !ids.contains(r.team) { teamAlias = nil }
    }

    /// 筛选菜单里的几项：全部、各个 Team、不在 Team 里的
    var teamFilterOptions: [TeamFilter] { [.all] + teams.map { .team($0.id) } + [.outside] }
    func teamFilterTitle(_ f: TeamFilter) -> String { Texts.teamFilter(f, teams: teams) }

    /// 侧栏显示的分组：accountGroups 里筛出选中的那个 Team 的（官方账号那一组空了也留着：标题上有添加按钮）
    func shownGroups(_ t: ToolID) -> [AccountGroup] {
        let f = activeTeamFilter
        guard f != .all else { return accountGroups(t) }
        return accountGroups(t).enumerated().compactMap { i, g in
            let kept = g.accounts.filter(f.includes)
            return i > 0 && kept.isEmpty ? nil : AccountGroup(department: g.department, accounts: kept)
        }
    }
    /// 菜单栏面板显示的账号（同一个筛选）
    func shownAccounts(_ t: ToolID) -> [Account] { shownGroups(t).flatMap(\.accounts) }

    /// 最近一次问到的各个 Team 的设备和配置（只在内存里；只有管理员的设备问得到）
    private(set) var teamSnapshots: [String: TeamSnapshot] = [:]
    private(set) var teamLoading: Set<String> = []
    /// 正在改（同步配置、退出、发邀请、移除、改授权、改节点）：按钮先停用
    private(set) var teamBusy = false
    /// 展开着「设备和账号」的 Team（管理员的）
    var teamExpanded: Set<String> = []
    /// 正在填的邀请（哪个 Team、给设备起的名字、给哪些账号）
    var teamInvite = TeamInviteDraft()
    /// 正在改名字的设备（「改名…」打开的输入框；改好了、取消了是 nil）
    var teamRename: TeamRenameDraft?
    /// 正在改别名的账号（「改别名…」打开的输入框）
    var teamAlias: TeamAliasDraft?
    /// 正在改「信任的转发中转」的 Team（「修改…」打开的输入框）
    var teamForwarders: TeamForwardersDraft?

    func teamSnapshot(_ t: TeamEntry) -> TeamSnapshot? { teamSnapshots[t.id] }

    /// 问一次这个 Team 的设备和配置（展开时、「刷新」、改过东西之后）。没问到时上次问到的照样显示，旁边说原因
    func refreshTeamDevices(_ t: TeamEntry, manual: Bool) {
        guard phase == .ready, teamAvailable, t.isAdmin, t.state != .local, let client, !teamLoading.contains(t.id) else { return }
        teamLoading.insert(t.id)
        track { [weak self] in
            let (doc, r) = await client.document(.teamDevices(team: t.id, auto: !manual), as: TeamDevicesDoc.self, prompter: nil)
            guard let self else { return }
            self.teamLoading.remove(t.id)
            if let doc {
                self.teamSnapshots[t.id] = TeamSnapshot(team: t.id, doc: doc, error: nil, fetchedEpoch: Date().timeIntervalSince1970)
            } else if r.failure?.reason != .cancelled {
                var s = self.teamSnapshots[t.id] ?? TeamSnapshot(team: t.id)
                s.error = nonEmpty(r.failure?.message) ?? "无法获取这个 Team 的设备"
                self.teamSnapshots[t.id] = s
            }
        }
    }

    /// 展开 / 收起一个 Team 的「设备和账号」；展开时问一次
    func toggleTeam(_ t: TeamEntry) {
        if teamExpanded.contains(t.id) {
            teamExpanded.remove(t.id)
        } else {
            teamExpanded.insert(t.id)
            refreshTeamDevices(t, manual: false)
        }
    }

    /// 「粘贴邀请链接…」：提问会话（`cca team join`，`team.join`；链接不对时 cca 带着原因重问）
    func joinTeam() {
        guard phase == .ready, teamAvailable else { return }
        run(.teamJoin)
    }

    /// 「新建 Team…」：提问会话（`cca team new`，`team.new` 问名字）。建在这台 Mac 上，它是管理员；建好以后要部署它的同步服务器
    func newTeam() {
        guard phase == .ready, teamAvailable else { return }
        run(.teamNew)
    }

    /// 「部署到我的服务器…」「更新服务器…」：提问会话（`cca team deploy <Team>`：问服务器地址、SSH 用户和端口，登录不了时问密码）
    func deployTeam(_ t: TeamEntry) {
        guard phase == .ready, teamAvailable, t.isAdmin else { return }
        run(.teamDeploy(team: t.id))
    }

    /// 「添加入口…」和入口那一行的「更新…」（PROTOCOL 4.14「入口」）：提问会话（`cca team entry <Team> add [用户@主机]`：和部署一样问那台机器的
    /// 地址、SSH 用户和端口，登录不了时问密码；target 是这台 Mac 上次把它装到的那台，预填它，再装一次就是更新）。只有建 Team 的设备能；
    /// cca 没给 `entries`（旧版，或者这个 Team 用不了入口）时不做
    func addTeamEntry(_ t: TeamEntry, target: String? = nil) {
        guard phase == .ready, teamAvailable, t.isOwner, t.entries != nil, !teamBusy else { return }
        run(.teamEntryAdd(team: t.id, target: target))
    }

    /// 入口那一行的「去掉…」「卸载…」：提问会话（`cca team entry <Team> rm <主机:端口>`：cca 先问同意 `consent.team_entry_rm`，这台 Mac 装的
    /// 接着经 SSH 卸载，登录不了时问密码）。只有建 Team 的设备能
    func removeTeamEntry(_ t: TeamEntry, host: String) {
        guard phase == .ready, teamAvailable, t.isOwner, t.entries != nil, !teamBusy, !host.isEmpty else { return }
        run(.teamEntryRemove(team: t.id, host: host))
    }

    /// 「手动添加入口地址…」：提问会话（`cca team entry <Team> use`，`team.entry_use` 问地址；经它连得上服务器才记下、马上同步一次）。
    /// 这台 Mac 连不上服务器、手里的配置里又还没有入口时用，谁都能用
    func useTeamEntry(_ t: TeamEntry) {
        guard phase == .ready, teamAvailable, t.entries != nil, !teamBusy else { return }
        run(.teamEntryUse(team: t.id))
    }

    /// 「导出配置…」：保存面板选好文件（面板问过要不要换掉已有的），`cca team export <Team> <文件> --force`。文件里有节点的密钥：
    /// cca 写成只给自己读写，提示里的话（几个账号、几个节点、怎么导入回去）是 cca 给的
    func exportTeamConfig(_ t: TeamEntry) {
        guard phase == .ready, teamConfigAvailable, t.isAdmin, !teamBusy else { return }
        let name = Self.teamConfigFileName(t)
        Task { [weak self] in
            guard let self, let path = await self.hooks.chooseSaveFile(name) else { return }
            self.runTeam(.teamExport(team: t.id, path: path), failureTitle: "导出「\(t.name)」的配置失败", success: "已导出", refresh: nil)
        }
    }

    /// 「导入配置…」：打开面板选一个文件，`cca team import <Team> <文件>`：cca 先列出会改什么、问同意（`consent.team_config`，对话框里的话都是 cca 给的），
    /// 换好以后发布、照它对一遍账号表。展开着「设备和账号」时跟着重新问一次
    func importTeamConfig(_ t: TeamEntry) {
        guard phase == .ready, teamConfigAvailable, t.isAdmin, !teamBusy else { return }
        Task { [weak self] in
            guard let self, let path = await self.hooks.chooseOpenFile() else { return }
            self.runTeam(.teamImport(team: t.id, path: path), failureTitle: "导入「\(t.name)」的配置失败", success: "已导入",
                         refresh: self.teamExpanded.contains(t.id) ? t : nil)
        }
    }

    /// 「在终端里修改配置…」：`cca team edit <Team>`（编辑器在终端里：存盘退出以后 cca 列出会改什么、问过再换）
    func editTeamConfig(_ t: TeamEntry) {
        guard phase == .ready, teamConfigAvailable, t.isAdmin, !teamBusy else { return }
        run(Handoff.teamEdit(team: t.id))
    }

    /// 导出时保存面板里先填的文件名：Team 的名字（`/`、`:` 换成 `-`；没有名字时用编号的前 8 位）
    static func teamConfigFileName(_ t: TeamEntry) -> String {
        let name = (nonEmpty(t.name) ?? String(t.id.prefix(8))).replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
        return name + " Team 配置.json"
    }

    /// 各个 Team 同步一次配置：同步到新的，账号表马上照它改
    func syncTeams() {
        runTeam(.teamSync, failureTitle: "同步 Team 的配置失败", success: "已同步", refresh: nil)
    }

    /// Team 不再分配、这台 Mac 本来就有、还没定删除还是保留的账号（账号的 `team_dropped`，cca 3.9.6 起；旧版 cca 没有：空的）：页顶的提示条问
    var droppedAccounts: [Account] { visibleTools.flatMap { accounts($0) }.filter { $0.teamDropped != nil } }

    /// 删除（和 `cca rm` 一样：退出登录，删掉登录凭证、浏览器资料和账号目录；cca 先问同意 `consent.dropped_delete`，对话框里的话都是 cca 给的）
    /// 还是保留（以后就是这台 Mac 自己的账号，不再问）这几个账号（`cca team dropped delete|keep 工具:邮箱…`）
    func resolveDropped(_ list: [Account], delete: Bool) {
        let specs = list.filter { $0.teamDropped != nil }.map { "\($0.tool.rawValue):\($0.email ?? $0.key)" }
        guard !specs.isEmpty else { return }
        runTeam(.teamDropped(delete: delete, accounts: specs), failureTitle: delete ? "删除账号失败" : "保留账号失败",
                success: delete ? "已删除" : "已保留", refresh: nil)
    }

    /// 退出一个 Team（cca 先问同意：`consent.team_leave`）。管理员是删除：提问会话（`Handoff.teamDelete`，`consent.team_delete`——先经 SSH 卸掉
    /// 它的同步服务器，登录不了时问密码、卸不掉时问要不要照样删，这台设备上的根密钥跟着没了）
    func leaveTeam(_ t: TeamEntry) {
        if t.isOwner {
            guard phase == .ready, teamAvailable, !teamBusy else { return }
            run(.teamDelete(team: t.id))
            return
        }
        runTeam(.teamLeave(team: t.id), failureTitle: "退出「\(t.name)」失败", success: "已退出", refresh: nil)
    }

    /// 移除一台设备、撤回还没用的邀请（cca 先问同意：`consent.team_revoke`）
    func revokeTeamDevice(_ t: TeamEntry, _ d: TeamDevice) {
        runTeam(.teamRevoke(team: t.id, device: d.id), failureTitle: "移除「\(d.label)」失败", success: "已移除", refresh: t)
    }

    /// 授予 / 收回一台设备的管理员身份（只有建 Team 的设备能；cca 先问同意：`consent.team_admin_add` / `team_admin_remove`）
    func setTeamAdmin(_ t: TeamEntry, _ d: TeamDevice, add: Bool) {
        guard t.isOwner else { return }
        runTeam(.teamAdmin(team: t.id, device: d.id, add: add), failureTitle: add ? "授予「\(d.label)」管理员身份失败" : "收回「\(d.label)」的管理员身份失败",
                success: add ? "授予了" : "收回了", refresh: t)
    }

    /// 给 / 不给一台设备某个账号。全部都给的设备去掉一个：改成只给剩下的那些
    func setTeamGrant(_ t: TeamEntry, _ d: TeamDevice, _ a: TeamAccount, on: Bool, all: [TeamAccount]) {
        let changes: [String]
        if !on, d.grantsAll {
            changes = ["none"] + all.filter { $0.id != a.id }.map { "+" + $0.spec }
        } else {
            changes = [(on ? "+" : "-") + a.spec]
        }
        runTeam(.teamGrant(team: t.id, device: d.id, changes: changes), failureTitle: "修改「\(d.label)」可用的账号失败", success: "已修改", refresh: t)
    }

    /// 全部账号都给这台设备（以后加进 Team 的也给）/ 一个都不给
    func setTeamGrantAll(_ t: TeamEntry, _ d: TeamDevice, _ all: Bool) {
        runTeam(.teamGrant(team: t.id, device: d.id, changes: [all ? "all" : "none"]), failureTitle: "修改「\(d.label)」可用的账号失败",
                success: "已修改", refresh: t)
    }

    /// 「改名…」：这台设备的名字换成输入框（先填着现在的名字）
    func startTeamRename(_ t: TeamEntry, _ d: TeamDevice) {
        teamRename = TeamRenameDraft(team: t.id, device: d.id, name: d.label)
    }

    /// 改好：管理员这边记着的名字换成它；加入了的设备在服务器上的名字也改（它下次同步配置时看到）。没改成时输入框留着，原因在提示里
    func renameTeamDevice(_ t: TeamEntry, _ d: TeamDevice) {
        guard let draft = teamRename, draft.team == t.id, draft.device == d.id else { return }
        let name = draft.name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        guard name != d.label else {
            teamRename = nil
            return
        }
        runTeam(.teamRename(team: t.id, device: d.id, name: name), failureTitle: "修改「\(d.label)」的名称失败", success: "已修改", refresh: t) { [weak self] ok in
            if ok, self?.teamRename == draft { self?.teamRename = nil }
        }
    }

    /// 「改别名…」：这个账号的别名换成输入框（先填着现在的别名）
    func startTeamAlias(_ t: TeamEntry, _ a: TeamAccount) {
        teamAlias = TeamAliasDraft(team: t.id, spec: a.spec, email: a.email, alias: a.alias ?? "")
    }

    /// 改好：这个账号在 Team 里的别名换成它，发布；各台设备上照 Team 给的用着的下次同步配置时跟着改。没改成时输入框留着，原因在提示里
    func setTeamAlias(_ t: TeamEntry, _ a: TeamAccount) {
        guard let draft = teamAlias, draft.team == t.id, draft.spec == a.spec else { return }
        let alias = draft.alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !alias.isEmpty else { return }
        guard alias != a.alias else {
            teamAlias = nil
            return
        }
        runTeam(.teamAlias(team: t.id, account: a.spec, alias: alias), failureTitle: "修改 \(a.email) 的别名失败", success: "已修改", refresh: t) { [weak self] ok in
            if ok, self?.teamAlias == draft { self?.teamAlias = nil }
        }
    }

    /// 锁定（解开）这个 Team 里账号的别名：锁定了，各台设备上照 Team 给的用，自己改过的换回来，在设备上改不了
    func setTeamAliasLock(_ t: TeamEntry, _ on: Bool) {
        runTeam(.teamAliasLock(team: t.id, on: on), failureTitle: on ? "锁定别名失败" : "解锁别名失败", success: on ? "已锁定别名" : "已解锁别名",
                refresh: t)
    }

    /// 「信任的转发中转」的「修改…」：输入框里先填着现在的名单。account：单独给这个账号的那一行（邮箱；nil 是给每个账号的）；
    /// picking：「单独给一个账号…」开的（输入框前面有账号的选单）
    func startTeamForwarders(_ t: TeamEntry, account: String? = nil, current: [String], picking: Bool = false) {
        teamForwarders = TeamForwardersDraft(team: t.id, account: account, text: current.joined(separator: ", "), picking: picking)
    }

    /// 「单独给一个账号…」的选单里换了账号：输入框换成这个账号现在单独信任的（own：`team devices --json` 的 `account_forwarders`）
    func pickTeamForwarderAccount(_ t: TeamEntry, _ email: String, own: [String: [String]]) {
        guard let draft = teamForwarders, draft.team == t.id, draft.picking, draft.account != email else { return }
        teamForwarders = TeamForwardersDraft(team: t.id, account: email, text: (own[email] ?? []).joined(separator: ", "), picking: true)
    }

    /// 改好：这个 Team 给的 Claude 账号（输入框是单独给一个账号的：只是这个账号）照输入框里的域名信任转发中转（`cca team forwarder`；
    /// 对不对、怎么规整由 cca 查）。current 是输入框改的那一份现在的名单。比现在宽了 cca 先问同意（`consent.team_forwarders`，对话框里的话
    /// 是 cca 给的），同意了重跑。名单没变不发命令；没改成时输入框留着，原因在提示里
    func setTeamForwarders(_ t: TeamEntry, current: [String]) {
        guard let draft = teamForwarders, draft.team == t.id else { return }
        let domains = Self.forwarderDomains(draft.text)
        guard !domains.isEmpty else { return }
        guard domains != current else {
            teamForwarders = nil
            return
        }
        runTeam(.teamForwarders(team: t.id, account: draft.account, domains: domains), failureTitle: Self.forwardersFailure(t, draft.account),
                success: "已修改", refresh: t) { [weak self] ok in
            if ok, self?.teamForwarders == draft { self?.teamForwarders = nil }
        }
    }

    /// 「不再信任」：这个 Team 给的 Claude 账号改回只认带 Anthropic 签名的登录邮件（`cca team forwarder <Team> off`，不用同意）；account：
    /// 只去掉单独给这个账号的（它还信任给每个账号的）
    func clearTeamForwarders(_ t: TeamEntry, account: String? = nil) {
        runTeam(.teamForwarders(team: t.id, account: account, domains: []), failureTitle: Self.forwardersFailure(t, account),
                success: "已不再信任转发中转", refresh: t) { [weak self] ok in
            if ok, let d = self?.teamForwarders, d.team == t.id, d.account == account { self?.teamForwarders = nil }
        }
    }

    private static func forwardersFailure(_ t: TeamEntry, _ account: String?) -> String {
        "修改「\(t.name)」" + (account.map { "给 \($0) 单独" } ?? "") + "信任的转发中转失败"
    }

    /// 输入框里的字拆成一个个域名：空格、换行、逗号、顿号、分号（全角半角都算）隔开，去掉空的；是不是域名由 cca 查
    nonisolated static func forwarderDomains(_ text: String) -> [String] {
        text.components(separatedBy: CharacterSet(charactersIn: ",，、;；").union(.whitespacesAndNewlines)).filter { !$0.isEmpty }
    }

    /// 「收登录邮件的 Gmail」的「给一个账号设…」「修改…」：提问会话（`cca team mail <Team> <账号>`，`team.mail`：Gmail 地址和它的应用专用密码，
    /// cca 登录一次核对过才存、发布）；account 是 nil：默认的那个。做完了（`result` 的 `team_mail`）展开着的 Team 再问一次设备和配置（`finishFlow`）
    func setTeamMail(_ t: TeamEntry, account: String?) {
        guard phase == .ready, teamAvailable, t.isAdmin, t.state != .local, !teamBusy else { return }
        run(.teamMail(team: t.id, account: account))
    }

    /// 「不再给」：拿到这个账号的设备改回它们自己配的 Gmail（`cca team mail <Team> <账号> off`，不用同意；有默认的也不给它）；account 是 nil：
    /// 不要默认的了，用着它的账号都改回去
    func clearTeamMail(_ t: TeamEntry, account: String?) {
        guard t.isAdmin else { return }
        runTeam(.teamMailOff(team: t.id, account: account), failureTitle: account.map { "修改 \($0) 收登录邮件的 Gmail 失败" } ?? "修改「\(t.name)」默认收登录邮件的 Gmail 失败",
                success: account.map { "已不再给 \($0) 设收登录邮件的 Gmail" } ?? "「\(t.name)」不再有默认的收登录邮件的 Gmail", refresh: t)
    }

    /// 「改用默认的」：单独设的、说过不用的都去掉（`cca team mail <Team> <账号> --default`，不用同意）
    func followTeamMail(_ t: TeamEntry, account: String) {
        guard t.isAdmin else { return }
        runTeam(.teamMailDefault(team: t.id, account: account), failureTitle: "修改 \(account) 收登录邮件的 Gmail 失败",
                success: "\(account) 改用默认的 Gmail 收登录邮件", refresh: t)
    }

    /// 「登录密码」的「给一个账号设…」「修改…」：提问会话（`cca team password <Team> <工具:邮箱>`，`team.password`：输两遍密码，存上、发布）。
    /// 做完了（`result` 的 `team_password`）展开着的 Team 再问一次设备和配置（`finishFlow`）
    func setTeamPassword(_ t: TeamEntry, account a: TeamAccount) {
        guard phase == .ready, teamAvailable, t.isAdmin, t.state != .local, !teamBusy else { return }
        run(.teamPassword(team: t.id, tool: a.tool, email: a.email))
    }

    /// 「不再给」：拿到这个账号的设备登录时改回自己输（`cca team password <Team> <工具:邮箱> off`，不用同意）
    func clearTeamPassword(_ t: TeamEntry, account a: TeamAccount) {
        guard t.isAdmin else { return }
        runTeam(.teamPasswordOff(team: t.id, tool: a.tool, email: a.email), failureTitle: "修改 \(a.email) 的登录密码失败",
                success: "已不再给 \(a.email) 设登录密码", refresh: t)
    }

    /// 「登录用的 iPhone」的「给一个账号指定…」「修改…」：提问会话（`cca team ios <Team> <账号>`，`team.ios_device`：Swipt 里的设备名）；
    /// account 是 nil：各台设备怎么连那些手机（`--host`，`team.ios_host`、`team.ios_resolver`）。做完了（`result` 的 `team_ios`）展开着的 Team 再问一次设备和配置（`finishFlow`）
    func setTeamIOS(_ t: TeamEntry, account: String?) {
        guard phase == .ready, teamAvailable, t.isAdmin, t.state != .local, !teamBusy else { return }
        run(account.map { .teamIOS(team: t.id, account: $0) } ?? .teamIOSHost(team: t.id))
    }

    /// 「不再指定」：拿到这个账号的设备改回照自己配的（`cca team ios <Team> <账号> off`，不用同意）
    func clearTeamIOS(_ t: TeamEntry, account: String) {
        guard t.isAdmin else { return }
        runTeam(.teamIOS(team: t.id, .off(account: account)), failureTitle: "修改 \(account) 登录用的 iPhone 失败",
                success: "已不再给 \(account) 指定登录用的 iPhone", refresh: t)
    }

    /// 「照这台 Mac 上的写」：怎么连那些手机整份换成这台 Mac 上配的（`cca team ios <Team> --from-here`），别的设备就不用各自填了。SSH 私钥放进去的是内容，
    /// 换上一把新的时 cca 先问同意（`team_ios_key`）
    func setTeamIOSFromHere(_ t: TeamEntry) {
        guard t.isAdmin else { return }
        runTeam(.teamIOS(team: t.id, .fromHere), failureTitle: "没能照这台 Mac 上的写", success: "已照这台 Mac 上的写好", refresh: t)
    }

    /// 各台设备点「登录…」时默认走不走手机（`cca team ios <Team> --auto on|off`）
    func setTeamIOSAuto(_ t: TeamEntry, on: Bool) {
        guard t.isAdmin else { return }
        runTeam(.teamIOS(team: t.id, .auto(on)), failureTitle: "没改成", success: on ? "点「登录」时默认走 iPhone 了" : "点「登录」时默认不走 iPhone 了", refresh: t)
    }

    // MARK: Team 的浏览器服务（PROTOCOL 4.14）

    /// 展开着「浏览器服务」的 Team（管理员的）：启用了独立浏览器的账号和给它们定的配置
    var teamBrowserOpen: Set<String> = []
    /// 开着「各档对照」的 Team
    var browserPlansShown: String?
    /// 正在激活哪个 Team（提问会话）：激活好了展开它的「浏览器服务」，接着给账号启用
    @ObservationIgnored private var activatingTeam: String?

    /// 浏览器服务有哪几档（`config.browser_plans`）；旧版 cca 没有：空的，不给「激活」「各档对照」
    var browserPlans: [BrowserPlan] { state?.config?.browserPlans ?? [] }

    func toggleTeamBrowser(_ t: TeamEntry) {
        if teamBrowserOpen.remove(t.id) == nil { teamBrowserOpen.insert(t.id) }
    }

    /// 浏览器服务里的账号（`browser_plan` 的 `browser_profiles`、`idle_profiles`）排好：工具、别名、邮箱；别名照这台 Mac 的账号表
    func teamBrowserAccounts(_ list: [String: [String]]) -> [TeamAccount] {
        let mine = state?.allAccounts.filter { !$0.isAPI } ?? []
        return list.flatMap { tool, emails in
            emails.map { e -> TeamAccount in
                let a = mine.first { $0.tool.rawValue == tool && $0.email?.caseInsensitiveCompare(e) == .orderedSame }
                return TeamAccount(tool: ToolID(rawValue: tool), email: e, node: "", alias: nonEmpty(a?.alias))
            }
        }
        .sorted(by: TeamAccount.listOrder)
    }

    /// 这台 Mac 上这个账号的浏览器用过了（有一份配置可以定给 Team）
    func hasBrowserConfig(_ a: TeamAccount) -> Bool {
        state?.allAccounts.contains {
            $0.tool == a.tool && $0.email?.caseInsensitiveCompare(a.email) == .orderedSame && $0.browser?.config?.now != nil
        } ?? false
    }

    /// 「激活」（开免费版，什么都不问）「续上…」（到期了的：cca 先和授权网关对一遍，还是到期就接着问买哪一种）：提问会话（`cca team activate <Team>`）
    func activateTeam(_ t: TeamEntry) { startActivation(t, .teamActivate(team: t.id, code: false)) }

    /// 「升级、续费…」：选一种、在浏览器里付款，或者输激活码，都在 cca 问的那几页里（`cca team upgrade <Team>`）；旧版 cca 是「输入激活码…」
    func upgradeTeam(_ t: TeamEntry) {
        startActivation(t, teamUpgradeAvailable ? .teamUpgrade(team: t.id) : .teamActivate(team: t.id, code: true))
    }

    private func startActivation(_ t: TeamEntry, _ handoff: Handoff) {
        guard phase == .ready, teamAvailable, t.isAdmin, !teamBusy, flow == nil else { return }
        run(handoff)
        if flow != nil { activatingTeam = t.id }
    }

    /// 给一个账号启用独立浏览器（占一个名额）、移出（`cca team browser-profile <Team> add|rm 工具:邮箱`）：和授权网关对一遍再发布
    func setTeamBrowser(_ t: TeamEntry, _ a: TeamAccount, on: Bool) {
        guard t.isAdmin else { return }
        runTeam(.teamBrowserProfile(team: t.id, account: a.spec, on: on), failureTitle: on ? "给 \(a.email) 启用独立浏览器失败" : "移出 \(a.email) 失败",
                success: on ? "已启用" : "已移出", refresh: nil)
    }

    /// 把 old 的名额换给 new（`cca team browser-profile <Team> swap 换下的 换上的`）
    func swapTeamBrowser(_ t: TeamEntry, from old: TeamAccount, to new: TeamAccount) {
        guard t.isAdmin else { return }
        runTeam(.teamBrowserSwap(team: t.id, out: old.spec, new: new.spec), failureTitle: "换账号失败", success: "已换好", refresh: nil)
    }

    /// 给一个账号定浏览器的配置：用这台 Mac 现在的那一份（`cca team browser-config <Team> set 工具:邮箱`）
    func setTeamBrowserConfig(_ t: TeamEntry, _ a: TeamAccount) {
        guard t.isAdmin, hasBrowserConfig(a) else { return }
        runTeam(.teamBrowserConfigSet(team: t.id, account: a.spec), failureTitle: "定 \(a.email) 的浏览器配置失败", success: "已定好", refresh: nil)
    }

    /// 重新生成一份（`… new 工具:邮箱`）：提问会话，cca 问要什么样的电脑
    func newTeamBrowserConfig(_ t: TeamEntry, _ a: TeamAccount) {
        guard phase == .ready, teamAvailable, t.isAdmin, !teamBusy else { return }
        run(.teamBrowserConfigNew(team: t.id, account: a))
    }

    /// 定一个账号走哪个节点（各台设备下次同步配置时跟着换）
    func mapTeamAccount(_ t: TeamEntry, _ a: TeamAccount, node: String) {
        guard node != a.node, !node.isEmpty else { return }
        runTeam(.teamMap(team: t.id, tool: a.tool, email: a.email, node: node), failureTitle: "修改 \(a.email) 的节点失败", success: "已修改",
                refresh: t)
    }

    private func runTeam(_ command: CcaCommand, failureTitle: String, success: String, refresh: TeamEntry?, done: (@MainActor (Bool) -> Void)? = nil) {
        guard phase == .ready, teamAvailable, let client, !teamBusy else { return }
        teamBusy = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter)
            guard let self else { return }
            self.teamBusy = false
            done?(r.isSuccess)
            self.finish(r, failureTitle: failureTitle, success: nonEmpty(r.resultEvent?.message) ?? success)
            await self.afterAction()
            if let refresh { self.refreshTeamDevices(refresh, manual: true) }
        }
    }

    /// 「发邀请」：`cca team invite` 的那一行（邀请链接）放进剪贴板。链接就是那台设备的密钥：stdout 只经内存里的管道读，
    /// 不进被观察的状态、不进提示和读屏；剪贴板里标成机密，60 秒后还是它就清掉
    func sendTeamInvite(_ t: TeamEntry) {
        let label = teamInvite.label.trimmingCharacters(in: .whitespacesAndNewlines)
        guard phase == .ready, teamAvailable, t.isAdmin, teamInvite.team == t.id, !label.isEmpty, let client, !teamBusy else { return }
        let accounts = teamInvite.all ? "all" : teamInvite.picked.sorted().joined(separator: ",")
        teamBusy = true
        Task { [weak self] in
            let r = await client.execute(.teamInvite(team: t.id, label: label, accounts: accounts.isEmpty ? "none" : accounts), prompter: nil)
            guard let self else { return }
            self.teamBusy = false
            guard r.isSuccess else {
                self.finish(r, failureTitle: "创建邀请失败", success: nil)
                return
            }
            let line = String(decoding: r.last?.stdout ?? Data(), as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            guard !line.isEmpty, !line.contains("\n") else {
                self.showToast("cca 没有给出邀请链接", .warning)
                return
            }
            self.hooks.copySecret(line)
            self.teamInvite = TeamInviteDraft()
            self.showToast("给「\(label)」的邀请已复制（60 秒后从剪贴板清除）：只发给那台设备的主人，它相当于那台设备的密钥；对方通过「粘贴邀请链接…」加入", .success)
            self.refreshTeamDevices(t, manual: true)
        }
    }

    // MARK: 远程会话（PROTOCOL 9）

    /// cca 有远程会话（`hello.remote` 是 App 认识的版本；旧版 cca 没有：不显示这一页、不调这些命令）
    var remoteAvailable: Bool { hello?.remote == RemoteAPI.version }
    /// 最近一次查到的：开关、可以接入的会话、配对过的机器（只在内存里）
    private(set) var remote = RemoteSnapshot()
    private(set) var remoteLoading = false
    /// 正在改开关、改某台机器能做什么、取消配对（按钮先停用）
    private(set) var remoteBusy = false
    /// 界面里开着的终端：可以同时接着几个会话，各是各的 `cca remote attach`，按接入的先后排（一个会话在这里只开一个）；页顶那一排里
    /// 拖动、右键「左移」「右移」换位置（`moveRemoteTerminal`）。断开、会话结束以后还留着（看得到最后的输出），关掉才没有
    private(set) var remoteTerminals: [RemoteTerminal] = [] {
        didSet { syncRemoteFill() }
    }
    /// 这一页现在显示哪一个终端；nil 是会话列表（开着的终端照样接着）
    private(set) var remoteShown: RemoteTerminal.ID? {
        didSet { syncRemoteFill() }
    }
    /// 现在显示的那个终端
    var remoteTerminal: RemoteTerminal? {
        guard let id = remoteShown else { return nil }
        return remoteTerminals.first { $0.id == id }
    }
    /// 还接着的有几个（侧栏那一行说一声）
    var remoteAttachedCount: Int { remoteTerminals.filter { $0.isRunning }.count }
    /// 最多同时开几个终端：一台机器最多开 100 个会话（3.7.10 起的服务器，PROTOCOL 9.1），都开着也够。每个终端都是一个进程、在会话那边
    /// 占一处接入（窗口大小要照顾它）；接着别的机器的那些断线时各自重试，都要问 Team 的服务器，而服务器给每台设备限了流
    static let remoteTerminalLimit = 100
    @ObservationIgnored private var remoteAgain = false
    /// 全屏显示远程会话（终端上面那一行的「全屏」、显示菜单里的「全屏显示远程会话」⌘⏎）：主窗口进入系统的全屏，只留正显示的这个终端——
    /// 侧栏、页顶那一排、终端上面那一行、页顶的提示条都收起来，工具栏要把鼠标移到屏幕顶上才出来。只在「远程会话」页显示着一个终端时有：
    /// 回到会话列表、换到别的页、关掉最后一个终端、主窗口关了都退出（换到另一个终端、重新接入照样全屏）。界面照 `remoteFullScreenShown`
    private(set) var remoteFullScreen = false {
        didSet { syncRemoteFill() }
    }
    /// 现在全屏显示着一个终端：界面照它收起别的，主窗口照它进出系统的全屏
    var remoteFullScreenShown: Bool { remoteFullScreen && canRemoteFullScreen }
    /// cca 的接入端认得「照这个终端排」（`hello.remote_fill`，PROTOCOL 9.3；3.9.2 及以前没有）
    var remoteFillAvailable: Bool { hello?.remoteFill == 1 }
    /// cca 的接入端认得 App 贴来的图片（`hello.remote_image`，PROTOCOL 9.3；3.9.4 及以前没有）
    var remoteImageAvailable: Bool { hello?.remoteImage == 1 }
    /// App 在前台（`becameActive` / `resignedActive`）
    private(set) var appActive = true {
        didSet { syncRemoteFill() }
    }

    /// 全屏显示着的那个终端叫会话照它排（PROTOCOL 9.3「全屏」：全屏铺得满，不管别处画不画得下），别的都不叫。App 换到后面去了也不叫：
    /// 回到启动会话的终端（多半比全屏小）不用先打一个键就看得全，回到 App 又马上照全屏排
    private func syncRemoteFill() {
        let on = remoteFullScreenShown && appActive ? remoteShown : nil
        for t in remoteTerminals { t.fill(t.id == on) }
    }
    /// 能全屏显示：「远程会话」页正显示着一个终端（显示菜单里那一项亮不亮）
    var canRemoteFullScreen: Bool { selection == .remoteSessions && remoteTerminal != nil }

    var remoteVisible: Bool { mainVisible && selection == .remoteSessions }

    /// 这一页看得见时才定时查（马上查一次）；看不见、cca 没有就停。刚看得见时模板也查一次（模板不定时查，见 refreshRemoteTemplates）
    private func reconcileRemotePolling() {
        let on = phase == .ready && remoteAvailable && remoteVisible
        if on && !scheduler.remotePollingRunning {
            refreshRemoteTemplates()
            if scheduleVisible { refreshSchedule() }
        }
        scheduler.updateRemotePolling(enabled: on)
    }

    private func pollRemote() {
        guard remoteVisible, hooks.systemConditions().idleSeconds < UsagePolling.awayAfter else { return }   // 走开了：没人看
        refreshRemote(manual: false)
        if scheduleVisible { refreshSchedule() }
    }

    /// 查一次可以接入的会话和配对过的机器。查不成时上次查到的照样显示，旁边说原因。正在查时又要查：查完再查一次（刚改过东西）
    func refreshRemote(manual: Bool) {
        guard phase == .ready, remoteAvailable, let client else { return }
        if manual { refreshRemoteTemplates() }   // 点了「刷新」、刚改过东西：模板也再查一次
        if remoteLoading {
            remoteAgain = remoteAgain || manual
            return
        }
        remoteLoading = true
        track { [weak self] in
            let (doc, r) = await client.document(.remoteList(local: false, auto: !manual), as: RemoteDoc.self, prompter: nil)
            guard let self else { return }
            self.remoteLoading = false
            if let doc {
                self.remote = RemoteSnapshot(doc: doc, error: nil, fetchedEpoch: doc.generatedEpoch ?? Date().timeIntervalSince1970)
                // 刚定好的：查回来的还是那一份（宿主还没换）接着收起，不是了的不再记
                if !self.remoteReviewDecided.isEmpty {
                    self.remoteReviewDecided = self.remoteReviewDecided.filter { id, r in doc.session(id)?.review == r }
                }
                if case .remoteShare(let d)? = self.sheet { d.take(doc) }   // 开着的「共享…」：给了谁、谁打开了链接跟着换
                if self.swarmsWanted(after: doc, manual: manual) { self.refreshSwarms() }
                // 列表里说的模板个数和手里的对不上（还没查过、在终端里加过删过）：再查一次模板（正在查、上次没查成的不跟着列表一遍遍查）
                if let n = doc.launcher?.templates, n != self.remoteTemplates.doc?.templates.count, !self.remoteTemplatesLoading,
                   self.remoteTemplates.error == nil {
                    self.refreshRemoteTemplates()
                }
            } else if r.failure?.reason != .cancelled {
                self.remote.error = nonEmpty(r.failure?.message) ?? "无法获取可接入的会话"
            }
            if self.remoteAgain {
                self.remoteAgain = false
                self.refreshRemote(manual: true)
            }
        }
    }

    /// 开关：之后在终端里启动的会话放不放进会话宿主里运行（放进去的才接得上）
    func setRemoteEnabled(_ on: Bool) {
        runRemote(.remoteSwitch(on: on), failureTitle: on ? "打开远程会话失败" : "关闭远程会话失败")
    }

    /// 「远程会话」页的另外两个开关：在终端里启动的会话也用普通屏幕、局域网直连（9.1 的 `inline` / `lan` 是 nil 的旧版 cca 不给）
    func setRemoteSetting(_ setting: RemoteSetting, _ on: Bool) {
        let what = setting == .inline ? "普通屏幕" : "局域网直连"
        runRemote(.remoteSetting(setting, on: on), failureTitle: on ? "打开\(what)失败" : "关闭\(what)失败")
    }

    /// 配对过的那台机器能对这台 Mac 的会话做什么
    func setRemoteAccess(_ peer: RemotePeer, _ access: RemoteAccess) {
        guard peer.incoming != access else { return }
        runRemote(.remoteAllow(peer: peer.id, access: access), failureTitle: "修改「\(peer.name)」的权限失败")
    }

    func unpairRemote(_ peer: RemotePeer) {
        runRemote(.remoteUnpair(peer: peer.id), failureTitle: "取消与「\(peer.name)」的配对失败")
    }

    /// cca 能结束会话（`hello.remote_end`；旧版 cca 没有：不给「结束」）
    var remoteEndAvailable: Bool { remoteAvailable && hello?.remoteEnd == 1 }

    /// 这个会话在这里结束得了：这台 Mac 上的都是；别的机器上的要那边的宿主说这台 Mac 结束得了（`can_end`），现在也接得上
    func canEndRemote(_ session: RemoteSession) -> Bool {
        remoteEndAvailable && (session.isLocal || (session.canEnd && session.attachable))
    }

    /// 结束一个会话：等于关掉它的终端，里面的程序会退出。这台 Mac 上的经宿主的 socket，别的机器上的经服务器请那边的宿主结束
    /// （`canEndRemote`）。cca 先要同意（`consent.remote_end`，对话框里说的是哪个会话、意味着什么都是 cca 给的），同意了才结束
    func endRemote(_ session: RemoteSession) {
        guard canEndRemote(session) else { return }
        runRemote(.remoteEnd(session: session.id), failureTitle: "结束会话失败")
    }

    /// cca 能给会话起别名（`hello.remote_rename`；旧版 cca 没有：不给「重命名…」）
    var remoteRenameAvailable: Bool { remoteAvailable && hello?.remoteRename == 1 }

    /// 给一个会话起别名（空的是去掉）：这台 Mac 上的、别的机器上能操作的（`can_rename`）都行。别名记在会话的宿主那里，各处（别的机器、
    /// 手机、终端里的 `cca remote list`）都照它显示，会话结束就没了。cca 清理（一行、最多 40 个字），改好了再查一次列表
    func renameRemote(_ session: RemoteSession, alias: String) {
        guard remoteRenameAvailable, session.canRename else { return }
        let clean = Texts.plainLine(alias, max: RemoteSession.aliasMax)
        guard clean != (session.alias ?? "") else { return }
        runRemote(.remoteRename(session: session.id, alias: clean), failureTitle: "改名失败")
    }

    /// cca 能在远程会话里定评审的意见交不交（`hello.remote_review`，4.1.6 起；旧版 cca 没有：不给那一排）
    var remoteReviewAvailable: Bool { remoteAvailable && hello?.remoteReview == 1 }
    /// 正在定的会话（会话的 id）：那一排的按钮先停用
    private(set) var remoteReviewPending: Set<String> = []
    /// 定好了、列表还没查回来的（会话的 id → 定的那一份）：那一排先收起；查回来的不是这一份了（定好了、又有了新的）就不再记
    private var remoteReviewDecided: [String: RemoteReview] = [:]

    /// 这个会话那一排显示什么：评审等着定的意见（9.1 的 `review`，`n` 不是 0 的；cca 定得了、刚定好的不算）；没有是 nil
    func remoteReview(_ session: RemoteSession) -> RemoteReview? {
        guard remoteReviewAvailable, let r = session.review, r.pending, remoteReviewDecided[session.id] != r else { return nil }
        return r
    }

    /// 这个会话开着并行评审时谁在评（9.1 的 `review.by`，三种工具的会话都有）：右键菜单里给「评审从头开始」；没开、cca 没说、只让看的是 nil
    func remoteReviewer(_ session: RemoteSession) -> String? {
        guard remoteReviewAvailable, session.access != .view else { return nil }
        return session.review?.by
    }

    /// 让一个会话的并行评审从头开始（`cca remote review <会话的 id> new`，PROTOCOL 9.2）：评审的那个对话不接着了，下一轮起一个新的（先给它看会话到
    /// 现在的记录和它以前提过的几条）。正在评的那一轮不打断。做完显示 cca 说的那一句；评审已经关了（退出码 67）不算出错，提一句原因
    func restartRemoteReview(_ session: RemoteSession) {
        guard phase == .ready, let client, remoteReviewer(session) != nil, !remoteReviewPending.contains(session.id) else { return }
        remoteReviewPending.insert(session.id)
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.remoteReviewNew(session: session.id), prompter: prompter)
            guard let self else { return }
            self.remoteReviewPending.remove(session.id)
            if case .failed(let f) = res.status, f.exitCode == 67 {
                self.showToast(nonEmpty(f.message) ?? Texts.reviewAnewOff, .info)
                self.refreshRemote(manual: true)
            } else {
                self.finish(res, failureTitle: "没能让评审从头开始", success: nonEmpty(res.resultEvent?.message) ?? Texts.reviewRestarted)
            }
        }
    }

    /// 定一个会话里评审等着的意见交不交给会话里的模型（`cca remote review <会话的 id> pass|decline <意见的编号…>`，PROTOCOL 9.2）：只定显示着的
    /// 这几条（定的时候评审又说了新的，新的接着等），交的等会话的模型接着做时带去。这台 Mac 上的、别的机器上能操作的都行。做完显示 cca 说的那一句，
    /// 再查一次列表；别处定过了、评审换了一轮（退出码 67）不算出错，提一句原因
    func decideRemoteReview(_ session: RemoteSession, send: Bool) {
        guard phase == .ready, let client, let r = remoteReview(session), !remoteReviewPending.contains(session.id) else { return }
        remoteReviewPending.insert(session.id)
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.remoteReview(session: session.id, send: send, ids: r.ids), prompter: prompter)
            guard let self else { return }
            self.remoteReviewPending.remove(session.id)
            if case .failed(let f) = res.status, f.exitCode == 67 {
                self.remoteReviewDecided[session.id] = r
                self.showToast(nonEmpty(f.message) ?? Texts.reviewGone, .info)
            } else {
                if case .success = res.status { self.remoteReviewDecided[session.id] = r }
                let done = send ? "评审的意见定了交给 \(r.to)" : "评审的意见定了不交给 \(r.to)"
                self.finish(res, failureTitle: "没能定下评审的意见", success: nonEmpty(res.resultEvent?.message) ?? done)
            }
            self.refreshRemote(manual: true)
        }
    }

    /// 开关、对方能做什么、取消配对、结束会话（只有它 cca 要先问同意，走平时的重跑流程）：做完显示 cca 说的那句话，再查一次
    private func runRemote(_ command: CcaCommand, failureTitle: String, then: (@MainActor (AppModel) -> Void)? = nil) {
        guard phase == .ready, remoteAvailable, let client, !remoteBusy else { return }
        remoteBusy = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter)
            guard let self else { return }
            self.remoteBusy = false
            self.finish(r, failureTitle: failureTitle, success: nonEmpty(r.resultEvent?.message) ?? "已修改")
            self.refreshRemote(manual: true)
            then?(self)
        }
    }

    /// 配对：这台 Mac 显示配对码（输入它的那台机器之后能接入这台 Mac 的会话）/ 输入另一台机器显示的配对码。都是提问会话
    /// hub：在哪台中转服务器上配对（用得了好几台时显示配对码要选：配对记在哪个 Team 的服务器上，对方看得到的就是那个 Team 的账号的会话）；
    /// 输入配对码不用选，cca 自己找得到是哪台
    func pairRemote(show: Bool, hub: RemoteHub? = nil) {
        guard phase == .ready, remoteAvailable else { return }
        run(show ? Handoff.remotePair.on(hub) : remoteShareAvailable ? .remoteJoinOrShare : .remoteJoin)
    }

    /// cca 有 `remote pair --web`（hello 的 `remote_web`）：才给「和手机配对…」
    var remoteWebAvailable: Bool { remoteAvailable && hello?.remoteWeb == 1 }

    /// 和手机配对：显示二维码（cca-remote:// 链接，带配对码）和配对码，手机上的 cca App（iPhone、Android）扫了就配好；之后手机能接入这台 Mac 的会话。提问会话
    func pairRemotePhone(hub: RemoteHub? = nil) {
        guard phase == .ready, remoteWebAvailable else { return }
        run(Handoff.remotePairWeb.on(hub))
    }

    // MARK: 会话共享（PROTOCOL 9.7）

    /// cca 能共享会话（`hello.remote_share`；旧版 cca 没有：不给「共享…」，「输入配对码…」也不认共享链接）
    var remoteShareAvailable: Bool { remoteAvailable && hello?.remoteShare == 1 }

    /// 这个会话能从这里共享出去（cca 说的 `can_share`：这台 Mac 上的、走得了中转、宿主是新的）
    func canShareRemote(_ session: RemoteSession) -> Bool { remoteShareAvailable && session.canShare }

    /// 「共享…」：弹层里挑给谁、能做什么、多久。先弹出来，再去问 Team 里有哪些设备
    func openRemoteShare(_ session: RemoteSession) {
        guard phase == .ready, canShareRemote(session) else { return }
        let d = RemoteShareDraft(session: session)
        present(.remoteShare(d))
        loadRemoteShare(d)
    }

    /// 要一次能共享给谁（`cca remote share <会话的 id> --json`：只读，要问 Team 的服务器）
    func loadRemoteShare(_ d: RemoteShareDraft) {
        guard phase == .ready, let client, !d.loading else { return }
        d.loading = true
        Task {
            let (doc, r) = await client.document(.remoteShares(session: d.session.id), as: RemoteShareDoc.self, prompter: nil)
            d.loading = false
            if let doc {
                d.take(doc)
            } else if r.failure?.reason != .cancelled {
                d.membersError = nonEmpty(r.failure?.message) ?? "无法获取 Team 里的设备"
            }
        }
    }

    /// 共享给挑中的几台：只能看的马上就好，能操作的 cca 先要同意（`consent.remote_share`，对话框里的话是 cca 给的）
    func shareRemote(_ d: RemoteShareDraft) {
        guard d.canShare else { return }
        changeRemoteShare(d, .remoteShare(session: d.session.id, to: d.picked, life: d.life, control: d.control)) { d.shared() }
    }

    /// 停止其中一个共享：对方正接着的马上断开
    func stopRemoteShare(_ d: RemoteShareDraft, _ share: RemoteShare) {
        changeRemoteShare(d, .remoteUnshare(id: share.id)) {}
    }

    private func changeRemoteShare(_ d: RemoteShareDraft, _ command: CcaCommand, done: @escaping @MainActor () -> Void) {
        guard phase == .ready, remoteShareAvailable, let client, !d.busy else { return }
        d.busy = true
        d.done = nil
        d.error = nil
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter)
            d.busy = false
            if r.isSuccess {
                done()
                d.done = nonEmpty(r.resultEvent?.message) ?? "已修改"
            } else if let f = r.failure, f.reason != .cancelled {
                d.error = nonEmpty(f.message) ?? "没能修改共享"
            }
            self?.reloadRemoteShares(d)   // 几台里有没成的，别的已经好了：都再看一遍
        }
    }

    /// 给 Team 外面的人开一个只能看的链接（cca 先要同意）。链接里有一次性的配对码：只在内存里，关掉弹层就没有了
    func makeRemoteShareLink(_ d: RemoteShareDraft) {
        guard phase == .ready, remoteShareAvailable, let client, d.canMakeLink else { return }
        d.busy = true
        d.done = nil
        d.error = nil
        let prompter = hooks.prompter
        Task { [weak self] in
            let (doc, r) = await client.document(.remoteShareLink(session: d.session.id, life: d.linkLife), as: RemoteShareLinkDoc.self, prompter: prompter)
            d.busy = false
            if let doc, r.isSuccess {
                d.made(doc)
            } else if r.isSuccess || (r.failure.map { $0.reason != .cancelled } ?? false) {
                d.error = nonEmpty(r.failure?.message) ?? "cca 没有给出共享链接"
            }
            self?.reloadRemoteShares(d)
        }
    }

    /// 复制刚开好的链接：谁拿到谁就能看，照密钥那样放（剪贴板标成机密，60 秒后清掉）
    func copyRemoteShareLink(_ d: RemoteShareDraft) {
        guard let url = d.link?.url else { return }
        hooks.copySecret(url)
        d.done = "链接已复制（60 秒后从剪贴板清除）：只发给要看的那个人"
    }

    /// 改完以后先问这台 Mac 上的（不联网，马上就有），再整份查一次
    private func reloadRemoteShares(_ d: RemoteShareDraft) {
        guard phase == .ready, let client else { return }
        Task { [weak self] in
            let (doc, _) = await client.document(.remoteList(local: true, auto: false), as: RemoteDoc.self, prompter: nil)
            if let doc { d.take(doc) }
            self?.refreshRemote(manual: true)
        }
    }

    /// 停止一个会话的全部共享（会话底下那一行的「停止共享」）：对方正接着的马上断开
    func stopRemoteShares(_ session: RemoteSession) {
        guard remoteShareAvailable, session.isLocal, !session.shares.isEmpty else { return }
        runRemote(.remoteUnshare(id: session.id), failureTitle: "停止共享失败")
    }

    /// 别人共享给这台 Mac 的一个会话不再显示：这边开着的它的终端先关掉，共享也就没有了（对方那边看得到）
    func hideSharedSession(_ session: RemoteSession) {
        guard remoteShareAvailable, let s = session.shared, !remoteBusy else { return }
        if let t = remoteTerminal(for: session) { closeRemoteTerminal(t) }
        runRemote(.remoteUnshare(id: s.id), failureTitle: "没能去掉这个会话")
    }

    // MARK: 多账号协作（PROTOCOL 9.6）

    /// cca 有多账号协作（`hello.swarm`）：才给「协作」一节、「开协作…」、结束整个协作。旧版 cca 会把 `swarm` 当成启动账号的参数：不调
    var swarmAvailable: Bool { remoteAvailable && hello?.swarm == 1 }
    /// 最近一次查到的这台 Mac 上的协作（只在内存里）
    private(set) var swarms = SwarmsSnapshot()
    private(set) var swarmsLoading = false
    @ObservationIgnored private var swarmsAgain = false

    /// 查一次这台 Mac 上的协作（`cca swarm list --json`：只读、不联网）。跟着会话列表查：点「刷新」、改过东西、这一页打开时，
    /// 定时刷新时只在有协作（列表里有协作的会话、上次查到过协作）时查。正在查时又要查：查完再查一次
    func refreshSwarms() {
        guard phase == .ready, swarmAvailable, let client else { return }
        if swarmsLoading {
            swarmsAgain = true
            return
        }
        swarmsLoading = true
        track { [weak self] in
            let (doc, r) = await client.document(.swarmList, as: SwarmsDoc.self, prompter: nil)
            guard let self else { return }
            self.swarmsLoading = false
            if let doc {
                self.swarms = SwarmsSnapshot(doc: doc, error: nil)
            } else if r.failure?.reason != .cancelled {
                self.swarms.error = nonEmpty(r.failure?.message) ?? "无法获取协作"
            }
            if self.swarmsAgain {
                self.swarmsAgain = false
                self.refreshSwarms()
            }
        }
    }

    /// 查完会话列表以后要不要接着查协作：手动的、还没查过的都查；定时的只在有协作时查（大多数人不开协作，不多跑一条命令）
    private func swarmsWanted(after doc: RemoteDoc, manual: Bool) -> Bool {
        guard swarmAvailable else { return false }
        return manual || swarms.doc == nil || swarms.doc?.swarms.isEmpty == false || doc.sessions.contains { $0.swarm != nil }
    }

    /// 结束整个协作（`cca swarm stop <编号>`）或者其中一个队员：等于关掉它们的终端，正在做的那一步会中断；worktree、分支和对话都留着。
    /// cca 先要同意（`consent.swarm_stop`，对话框里的话是 cca 给的），同意了才结束
    func stopSwarm(_ id: String, worker: String? = nil) {
        guard swarmAvailable else { return }
        runRemote(.swarmStop(id: id, worker: worker), failureTitle: worker == nil ? "结束协作失败" : "结束队员失败")
    }

    /// 清掉结束了的协作留下的 worktree 和分支（`cca swarm clean <编号>`）：有没提交的改动的、分支上有新提交的留着，cca 说清了什么、留着什么。
    /// cca 先要同意（`consent.swarm_clean`）
    func cleanSwarm(_ id: String) {
        guard swarmAvailable else { return }
        runRemote(.swarmClean(id: id), failureTitle: "清理协作失败")
    }

    /// 「看板」：一次协作的看板（`cca swarm board <编号> --json`，只读、不联网）。开着的时候看板文件变了再要一次（watcherFired 的 swarm）
    func openSwarmBoard(_ id: String) {
        guard phase == .ready, swarmAvailable, RemoteSwarmTag.idOK(id) else { return }
        let b = SwarmBoardModel(swarm: id, dir: swarms.doc?.swarm(id)?.dir)
        present(.swarmBoard(b))
        loadSwarmBoard(b)
    }

    /// 要一次看板：要着的时候又要的，这次要完再要一次（最后一次总是最新的）
    func loadSwarmBoard(_ b: SwarmBoardModel) {
        guard phase == .ready, let client else { return }
        if b.loading {
            b.again = true
            return
        }
        b.loading = true
        Task { [weak self] in
            let (doc, r) = await client.document(.swarmBoard(id: b.swarm), as: SwarmBoardDoc.self, prompter: nil)
            b.loading = false
            if let doc {
                b.doc = doc
                b.error = nil
            } else {
                b.error = nonEmpty(r.failure?.message) ?? "无法获取看板"
            }
            if b.again {
                b.again = false
                self?.loadSwarmBoard(b)
            }
        }
    }

    /// 一条的全文（另存过的才有：`--entry`）：展开、收起
    func toggleSwarmBoardEntry(_ b: SwarmBoardModel, _ e: SwarmBoardEntry) {
        if b.opened[e.n] != nil {
            b.opened[e.n] = nil
            return
        }
        guard e.full, !b.fetching.contains(e.n), phase == .ready, let client else { return }
        b.fetching.insert(e.n)
        b.fullErrors[e.n] = nil
        Task {
            let (doc, r) = await client.document(.swarmBoardEntry(id: b.swarm, n: e.n), as: SwarmBoardEntryDoc.self, prompter: nil)
            b.fetching.remove(e.n)
            if let text = doc?.entry?.fullText {
                b.opened[e.n] = text
            } else {
                b.fullErrors[e.n] = nonEmpty(r.failure?.message) ?? "无法获取全文"
            }
        }
    }

    /// 「判别器…」：偏好表（`cca swarm route --show --json`，只读）
    func openSwarmRoute() {
        guard phase == .ready, swarmAvailable else { return }
        let d = SwarmRouteDraft()
        present(.swarmRoute(d))
        loadSwarmRoute(d)
    }

    func loadSwarmRoute(_ d: SwarmRouteDraft) {
        guard phase == .ready, let client, !d.loading else { return }
        d.loading = true
        Task {
            let (doc, r) = await client.document(.swarmRoute, as: SwarmRouteDoc.self, prompter: nil)
            d.loading = false
            if let doc {
                d.doc = doc
                d.error = nil
            } else {
                d.error = nonEmpty(r.failure?.message) ?? "无法获取判别器的偏好表"
            }
        }
    }

    /// 保存改的那一类（`cca swarm route --set <类> <工具:模型>,…`；空的是不排先后）：只改 ~/.cca/swarm-route.json，不用同意。
    /// 做完显示 cca 说的那句话，再读一次；没改成的原因写在弹层里，接着改
    func saveSwarmRoute(_ d: SwarmRouteDraft) {
        guard let k = d.editing, d.changed else { return }
        changeSwarmRoute(d, .swarmRouteSet(kind: k.rawValue, models: d.specs))
    }

    /// 偏好表回到 cca 默认的（`cca swarm route --reset`）
    func resetSwarmRoute(_ d: SwarmRouteDraft) {
        guard d.doc?.custom == true else { return }
        changeSwarmRoute(d, .swarmRouteReset)
    }

    private func changeSwarmRoute(_ d: SwarmRouteDraft, _ command: CcaCommand) {
        guard phase == .ready, swarmAvailable, let client, !d.saving else { return }
        d.saving = true
        d.error = nil
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter)
            d.saving = false
            if r.isSuccess {
                d.cancel()
                self?.showToast(nonEmpty(r.resultEvent?.message) ?? "已修改", .success)
                self?.loadSwarmRoute(d)
            } else if let f = r.failure, f.reason != .cancelled {
                d.error = nonEmpty(f.message) ?? "没改成"   // 接着改：不重新读（读完会清掉原因）
            }
        }
    }

    /// 能当领队的工具：Claude Code、Codex 里有账号的（Antigravity 当不了领队：它不从启动参数加载 MCP 服务，PROTOCOL 9.6）
    var swarmLeadTools: [ToolID] { visibleTools.filter { $0 != .agy && !accounts($0).isEmpty } }

    /// 能圈给队员的账号：三种工具的，照总览的先后（领队自己的那个在弹层里停用）
    var swarmAccounts: [Account] { visibleTools.flatMap { accounts($0) } }

    /// 「开协作…」：弹层里挑领队、文件夹、圈队员能用的账号和上限，填好了交给终端
    func newSwarm() {
        guard phase == .ready, swarmAvailable, let tool = swarmLeadTools.first else { return }
        let lead = accounts(tool).first
        let d = SwarmDraft(leadTool: tool, leadKey: lead?.key, dir: sessionDirectories.first ?? "")
        present(.swarm(d))
    }

    /// 给协作挑文件夹（选了就记住，和终端会话共用最近用过的文件夹）
    func chooseSwarmDirectory(_ d: SwarmDraft) {
        Task { [weak self] in
            guard let self, let dir = await self.hooks.chooseDirectory(nonEmpty(d.dir) ?? self.sessionDirectories.first ?? self.homeDir) else { return }
            d.dir = dir
        }
    }

    /// 选账号时名字后面（下面）的那一句：现在怎么样（未登录、额度用完到几点、在用……，和总览里的一样）；「开协作」、协作的模板、「换个账号续接」用
    func accountNote(_ a: Account, now: Double) -> String {
        Texts.mood(Employee.make(a, usage: usage(for: a), live: liveSlot(for: a.ref), now: now), appLabel: appLabel(a.tool), now: now, brief: true)
    }

    /// 弹层填好了：交给终端运行 `cca [codex] swarm @领队 --allow 工具:账号的编号,… --max N`（在选的文件夹里）。cca 在终端里说明这次协作、问同意，
    /// 同意了领队在那个终端里开始；领队、队员之后在「可以接入的会话」里按协作分在一起
    func startSwarm(_ d: SwarmDraft) {
        guard swarmAvailable, d.canStart, let key = d.leadKey, let lead = account(AccountRef(tool: d.leadTool, key: key)) else { return }
        dismissSheet()
        rememberDirectory(d.dir)
        runInTerminal(.swarm(prefix: prefix(d.leadTool), lead: key, name: lead.displayName, allow: d.allowList, max: d.max, directory: d.dir,
                             review: d.review && sessionReviewer(d.leadTool) != nil))
    }

    // MARK: 远程启动（PROTOCOL 9.4）

    /// cca 有远程启动（`hello.remote_launch`）：手机能用这台 Mac 上的模板新建会话。旧版 cca 没有：不显示模板、不给「允许远程启动」
    var remoteLaunchAvailable: Bool { remoteAvailable && hello?.remoteLaunch == 1 }
    /// 最近一次查到的模板（只在内存里）
    private(set) var remoteTemplates = RemoteTemplatesSnapshot()
    private(set) var remoteTemplatesLoading = false
    @ObservationIgnored private var remoteTemplatesAgain = false

    /// 查一次模板（`cca remote template list --json`：只读、不联网）。模板只在这台 Mac 上改，不跟着列表定时查：这一页打开时、点「刷新」、
    /// 改过东西以后、列表里说的个数和手里的对不上时查。正在查时又要查：查完再查一次
    func refreshRemoteTemplates() {
        guard phase == .ready, remoteLaunchAvailable, let client else { return }
        if remoteTemplatesLoading {
            remoteTemplatesAgain = true
            return
        }
        remoteTemplatesLoading = true
        track { [weak self] in
            let (doc, r) = await client.document(.remoteTemplates, as: RemoteTemplatesDoc.self, prompter: nil)
            guard let self else { return }
            self.remoteTemplatesLoading = false
            if let doc {
                self.remoteTemplates = RemoteTemplatesSnapshot(doc: doc, error: nil)
            } else if r.failure?.reason != .cancelled {
                self.remoteTemplates.error = nonEmpty(r.failure?.message) ?? "无法获取模板"
            }
            if self.remoteTemplatesAgain {
                self.remoteTemplatesAgain = false
                self.refreshRemoteTemplates()
            }
        }
    }

    /// 启动器（等手机来起会话的后台进程）：列表里的（定时查的）在前，没有就用模板那一份的
    var remoteLauncher: RemoteLauncher? { remote.doc?.launcher ?? remoteTemplates.doc?.launcher }

    /// 有允许远程启动的手机时，启动器在不在跑（界面说一句）；一台都没有、cca 没说时是 nil：不说
    var remoteLauncherRunning: Bool? {
        guard remoteLaunchAvailable, let l = remoteLauncher, l.peers > 0 else { return nil }
        return l.running
    }

    /// 这台配对的设备现在为什么不能打开「允许远程启动」（cca 也这么查：要它能看和操作这台 Mac 的会话；cca 没有
    /// `hello.remote_launch_machines` 时只给手机）；能开、已经开着时是 nil
    func remoteLaunchBlocked(_ peer: RemotePeer) -> String? {
        if peer.launch { return nil }
        if !peer.web, !remoteLaunchMachinesAvailable { return "只有手机能远程启动会话" }
        if peer.incoming != .control { return "请先把「它接入这台 Mac 时」改为「查看和操作」" }
        return nil
    }

    /// 这台配对的设备有没有「允许远程启动」这一项：手机都有；配对过的电脑要 cca 有 `hello.remote_launch_machines`
    func remoteLaunchOffered(_ peer: RemotePeer) -> Bool {
        remoteLaunchAvailable && (peer.web || remoteLaunchMachinesAvailable)
    }

    // MARK: 远程管理（PROTOCOL 9.2）

    /// cca 有远程管理（`hello.remote_manage`）：手机能让这台 Mac 马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度、换代理中转、看定时任务。
    /// 旧版 cca 没有：不给「允许远程管理」
    var remoteManageAvailable: Bool { remoteAvailable && hello?.remoteManage == 1 }

    /// 这台配对的设备有没有「允许远程管理」这一项：只有手机（电脑上的 cca App 只管它自己那一台）
    func remoteManageOffered(_ peer: RemotePeer) -> Bool { remoteManageAvailable && peer.web }

    /// 这台手机现在为什么不能打开「允许远程管理」（cca 也这么查：要它能看和操作这台 Mac 的会话）；能开、已经开着时是 nil
    func remoteManageBlocked(_ peer: RemotePeer) -> String? {
        if peer.manage { return nil }
        if peer.incoming != .control { return "请先把「它接入这台 Mac 时」改为「查看和操作」" }
        return nil
    }

    /// 这台手机能不能在手机上管理这台 Mac（`cca remote allow <配对的 id> manage on|off`）。打开时 cca 先要同意（`consent.remote_manage`，
    /// 对话框里说的都是 cca 给的），同意了重跑；做完再查一次列表
    func setRemoteManage(_ peer: RemotePeer, _ on: Bool) {
        guard remoteManageOffered(peer), peer.manage != on, !on || remoteManageBlocked(peer) == nil else { return }
        runRemote(.remoteManage(peer: peer.id, on: on), failureTitle: on ? "允许「\(peer.name)」远程管理失败" : "关闭「\(peer.name)」的远程管理失败")
    }

    /// 这台配对的设备能不能用这台 Mac 上的模板新建会话（`cca remote allow <配对的 id> launch on|off`）。打开时 cca 先要同意
    /// （`consent.remote_launch`，对话框里说的都是 cca 给的），同意了重跑；做完再查一次列表和模板
    func setRemoteLaunch(_ peer: RemotePeer, _ on: Bool) {
        guard remoteLaunchOffered(peer), peer.launch != on, !on || remoteLaunchBlocked(peer) == nil else { return }
        runRemote(.remoteLaunch(peer: peer.id, on: on), failureTitle: on ? "允许「\(peer.name)」远程启动失败" : "关闭「\(peer.name)」的远程启动失败")
    }

    // MARK: 授权目录（PROTOCOL 9.4）

    /// 模板可以不写文件夹，启动的那一头从授权目录里挑一个项目（`hello.remote_dirs`）。旧版 cca 没有：模板必须写文件夹
    var remoteDirsAvailable: Bool { remoteLaunchAvailable && hello?.remoteDirs == 1 }

    /// 这台 Mac 的授权目录（跟着模板的文档查）
    var remoteDirs: [RemoteDir] { remoteDirsAvailable ? remoteTemplates.doc?.dirs ?? [] : [] }

    /// 添加一个授权目录：面板从放项目的地方开始（最近用的文件夹的上一层）；加好了再查一次模板
    func addRemoteDir() {
        guard phase == .ready, remoteDirsAvailable, !remoteBusy else { return }
        Task { [weak self] in
            guard let self else { return }
            let start = self.sessionDirectories.first.map { ($0 as NSString).deletingLastPathComponent } ?? self.homeDir
            guard let dir = await self.hooks.chooseRemoteDir(start) else { return }
            self.runRemote(.remoteDirs(add: true, path: dir), failureTitle: "添加授权目录失败")
        }
    }

    /// 去掉一个授权目录（文件夹不动；已经在里面启动的会话照常运行）
    func removeRemoteDir(_ d: RemoteDir) {
        guard remoteDirsAvailable else { return }
        runRemote(.remoteDirs(add: false, path: d.path), failureTitle: "去掉授权目录失败")
    }

    /// 模板可以选的工具（启用了的）
    var remoteTemplateTools: [ToolID] { visibleTools }

    /// 新建一个模板（不给）、改一个模板：弹层里填名字、工具、参数，总在同一个文件夹里启动的再选文件夹，存的时候 cca 校验。账号不在模板里
    /// （3.7.10 起），文件夹平常也不在（4.2.8 起）：起会话的那一头（手机、另一台机器）挑这台 Mac 上这个工具的一个账号、授权目录里的一个项目
    func editRemoteTemplate(_ t: RemoteTemplate? = nil) {
        guard phase == .ready, remoteLaunchAvailable else { return }
        let tools = remoteTemplateTools
        let d: RemoteTemplateDraft
        if let t {
            // 工具没启用了：换成能选的（另外设的模型这些是原来那个工具的，不带过去）
            let tool = t.tool.flatMap { tools.contains($0) ? $0 : nil }
            // 协作圈的账号：这台 Mac 上已经删掉了的不带过去（不然存的时候 cca 说没有这个账号）
            let have = Set(swarmAccounts.compactMap(SwarmDraft.spec))
            let swarm = t.swarm.map { RemoteTemplateSwarm(allow: $0.allow.filter(have.contains), max: $0.max) }
            let fixed = !remoteDirsAvailable || !t.dir.isEmpty
            d = tool == nil ? RemoteTemplateDraft(original: t, name: t.name, tool: tools.first ?? .claude, fixed: fixed, dir: t.dir, args: t.argsLine, swarm: swarm)
                : RemoteTemplateDraft(original: t, name: t.name, tool: tool ?? .claude, fixed: fixed, dir: t.dir, args: t.argsLine, model: t.model ?? "",
                                      effort: t.effort, fast: t.fast, swarm: swarm)
        } else {
            let tool = tools.contains(self.tool) ? self.tool : tools.first ?? .claude
            d = RemoteTemplateDraft(original: nil, name: "", tool: tool, fixed: !remoteDirsAvailable, dir: sessionDirectories.first ?? "", args: "")
        }
        present(.remoteTemplate(d))
    }

    /// 弹层里换了工具（模型清掉，思考强度、快速模式新的工具没有的不设）
    func setRemoteTemplateTool(_ d: RemoteTemplateDraft, _ tool: ToolID) {
        d.switchTool(tool, choices: remoteTemplateChoices(tool))
    }

    /// 这个工具在模板里能另外设的（模型、思考强度、快速模式）；cca 是旧版（模板的文档里没有 `choices`）时是 nil：弹层里不给这几项
    func remoteTemplateChoices(_ tool: ToolID) -> RemoteTemplateChoices? { remoteTemplates.doc?.choices(tool) }

    /// 模板能不能带「协作」：cca 认（`hello.swarm`）、这个工具当得了领队
    func remoteTemplateSwarmOffered(_ tool: ToolID) -> Bool { swarmAvailable && RemoteTemplateDraft.swarmTools.contains(tool) }

    /// 模板的「协作」给人看的样子（和 cca 的 `swarm_text` 一样的说法）：圈的账号照这台 Mac 上的名字，删掉了的不算
    func remoteTemplateSwarmText(_ s: RemoteTemplateSwarm) -> String {
        let names = s.allow.compactMap { spec in
            swarmAccounts.first { SwarmDraft.spec($0) == spec }.map { "\(Texts.product($0.tool)) \($0.displayName)" }
        }
        return Texts.templateSwarm(names: names, max: s.max)
    }

    /// 选模板的文件夹（面板从现在填的、最近用的文件夹开始）
    func chooseRemoteTemplateDirectory(_ d: RemoteTemplateDraft) {
        Task { [weak self] in
            guard let self, let dir = await self.hooks.chooseTemplateDirectory(nonEmpty(d.dir) ?? self.sessionDirectories.first ?? self.homeDir) else { return }
            d.dir = dir
            d.error = nil
        }
    }

    /// 存好弹层里的模板（`cca remote template add … [--dir …] [--replace <编号>] [--model …] [--effort …] [--fast on|off] --args-line <参数那一行>`）。
    /// 参数那一行原样交给 cca 拆；cca 说不行（拆不开、校验不过）时把原因写在弹层里，接着改；存好了关掉弹层、说一句、再查一次列表和模板。
    /// 模型这几项只在 cca 给了这个工具的 `choices` 时给（旧版 cca 不认）
    func saveRemoteTemplate(_ d: RemoteTemplateDraft) {
        guard phase == .ready, remoteLaunchAvailable, let client, d.canSave else { return }
        d.error = nil
        d.saving = true
        let knobs = remoteTemplateChoices(d.tool)
        let swarm = d.swarmSaved && remoteTemplateSwarmOffered(d.tool)
        let command = CcaCommand.remoteTemplateSave(name: d.name.trimmingCharacters(in: .whitespacesAndNewlines), tool: d.tool,
                                                    dir: d.dirToSave, argsLine: d.args, replace: d.original?.id,
                                                    model: knobs == nil ? nil : d.modelToSave, effort: knobs == nil ? nil : d.effort,
                                                    fast: knobs?.fast == true ? d.fast : nil,
                                                    swarmAllow: swarm ? d.swarmAllowList : nil, swarmMax: swarm ? d.swarmMax : nil)
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(command, prompter: prompter)
            guard let self else { return }
            d.saving = false
            if case .failed(let f) = r.status, f.reason == .command {
                d.error = nonEmpty(f.message) ?? "保存模板失败"
                return
            }
            if self.sheet == .remoteTemplate(d) { self.sheet = nil }
            self.finish(r, failureTitle: "保存模板失败", success: nonEmpty(r.resultEvent?.message) ?? "模板已保存")
            self.refreshRemote(manual: true)
        }
    }

    /// 删掉一个模板（界面先问过一句；cca 不发 consent）
    func removeRemoteTemplate(_ t: RemoteTemplate) {
        guard remoteLaunchAvailable else { return }
        runRemote(.remoteTemplateRemove(id: t.id), failureTitle: "删除模板「\(t.name)」失败")
    }

    // MARK: 定时任务（PROTOCOL 9.8）

    /// cca 有定时任务（`hello.schedule`）：「远程会话」页才能换到「定时任务」。旧版 cca 会把 `schedule` 当成启动账号的参数：不调
    var scheduleAvailable: Bool { remoteLaunchAvailable && hello?.schedule == 1 }
    /// 「远程会话」页实际显示的（旧版 cca 总是会话）；设置里的不改
    var remoteViewShown: RemoteView { scheduleAvailable ? remoteView : .sessions }
    /// 「定时任务」正看得见（没有在显示终端）
    var scheduleVisible: Bool { remoteVisible && remoteViewShown == .schedule && remoteShown == nil }
    /// 最近一次查到的任务、运行、现成的任务（只在内存里）
    private(set) var schedule = ScheduleSnapshot()
    private(set) var scheduleLoading = false
    @ObservationIgnored private var scheduleAgain = false

    /// 查一次定时任务（`cca schedule list --json`：只读、不联网、不查额度）：看得见时和会话列表一起定时查，任务、记录变了（watcherFired 的 schedule）、
    /// 改过东西以后也查（changed）。正在查时又要查：有东西变了才查完再查一次，只是刚看得见的用正在查的这一次
    func refreshSchedule(changed: Bool = false) {
        guard phase == .ready, scheduleAvailable, let client else { return }
        if scheduleLoading {
            if changed { scheduleAgain = true }
            return
        }
        scheduleLoading = true
        track { [weak self] in
            let (doc, r) = await client.document(.scheduleList, as: ScheduleDoc.self, prompter: nil)
            guard let self else { return }
            self.scheduleLoading = false
            if let doc {
                self.schedule = ScheduleSnapshot(doc: doc, error: nil)
            } else if r.failure?.reason != .cancelled {
                self.schedule.error = nonEmpty(r.failure?.message) ?? "无法获取定时任务"
            }
            if self.scheduleAgain {
                self.scheduleAgain = false
                self.refreshSchedule()
            }
        }
    }

    /// 打开「远程会话」页的「定时任务」（看得见了就查一次：showRemoteList）
    func openSchedule() {
        remoteView = .schedule
        showRemoteList()
    }

    /// 任务能照着起的模板：现在用得了、能带一句话的；keep 是任务现在用的那个，用不了了也列着（换不换由人定）
    /// preset 给了时只列做得了它的工具的
    func scheduleTemplates(_ preset: SchedulePreset? = nil, keep: String? = nil) -> [RemoteTemplate] {
        (remoteTemplates.doc?.templates ?? []).filter { t in
            guard let tool = t.tool else { return false }
            return t.id == keep || (t.problem == nil && t.line && preset.map { $0.prompt(tool) != nil } ?? true)
        }
    }

    /// 不照模板、照工具自己的设置起的那几个选项：现成的任务只列做得了它的工具
    func scheduleTools(_ preset: SchedulePreset?) -> [ToolID] {
        remoteTemplateTools.filter { t in preset.map { $0.prompt(t) != nil } ?? true }
    }

    /// 「新建任务…」「添加…」：preset 是现成的那一个（自己写一句的不给）。会话先选第一个合适的模板，没有时照工具自己的设置
    func newScheduleTask(_ preset: SchedulePreset? = nil) {
        guard phase == .ready, scheduleAvailable else { return }
        let d = ScheduleDraft(preset: preset, dir: sessionDirectories.first ?? "")
        let tools = scheduleTools(preset)
        if let t = scheduleTemplates(preset).first, let tool = t.tool {
            d.choose(.template(t.id), tool: tool, dir: t.dir)
        } else if let t = tools.contains(tool) ? tool : tools.first {
            d.choose(.tool(t), tool: t)
        }
        present(.scheduleTask(d))
    }

    /// 「修改…」：模板已经没有了的先空着，等人另选
    func editScheduleTask(_ t: ScheduleTask) {
        guard phase == .ready, scheduleAvailable else { return }
        let d = ScheduleDraft(original: t, preset: t.preset.flatMap { schedule.doc?.preset($0) }, dir: sessionDirectories.first ?? "")
        if let tpl = scheduleTemplates(keep: t.template).first(where: { $0.id == t.template }), let tool = tpl.tool {
            d.choose(.template(tpl.id), tool: tool, dir: tpl.dir)
        }
        present(.scheduleTask(d))
    }

    /// 弹层里选了会话怎么起
    func chooseScheduleSession(_ d: ScheduleDraft, _ s: ScheduleSession) {
        switch s {
        case .template(let id):
            guard let t = remoteTemplates.doc?.templates.first(where: { $0.id == id }), let tool = t.tool else { return }
            d.choose(s, tool: tool, dir: t.dir)
        case .tool(let t): d.choose(s, tool: t)
        }
        d.error = nil
    }

    /// 选任务在哪个文件夹里做（面板从现在填的、最近用的文件夹开始）
    func chooseScheduleDirectory(_ d: ScheduleDraft) {
        Task { [weak self] in
            guard let self, let dir = await self.hooks.chooseScheduleDirectory(nonEmpty(d.dir) ?? self.sessionDirectories.first ?? self.homeDir) else { return }
            d.dir = dir
            d.error = nil
        }
    }

    /// 「看看会用哪个」（`cca schedule pick`）：太旧的额度 cca 先重新查，可能要一会儿；查着的时候换了会话、账号的，查回来的不要
    func loadSchedulePicks(_ d: ScheduleDraft) {
        guard phase == .ready, scheduleAvailable, let client, let session = d.session, !d.picksLoading else { return }
        let account = d.account
        d.picksLoading = true
        d.picksError = nil
        Task {
            let (doc, r) = await client.document(.schedulePick(session, account: account), as: SchedulePickDoc.self, prompter: nil)
            d.picksLoading = false
            guard d.session == session, d.account == account else { return }
            if let doc {
                d.take(doc)
            } else if r.failure?.reason != .cancelled {
                d.picksError = nonEmpty(r.failure?.message) ?? "无法查询会用哪个账号"
            }
        }
    }

    /// 存好弹层里的任务（`cca schedule add|edit`，选项见 `ScheduleDraft.options`）。cca 说不行时把原因写在弹层里，接着改；存好了关掉弹层、说一句、
    /// 再查一次。改的时候什么都没动：关掉就行
    func saveScheduleTask(_ d: ScheduleDraft) {
        guard phase == .ready, scheduleAvailable, let client, d.canSave else { return }
        let options = d.options
        if d.original != nil, options.isEmpty {
            dismissSheet()
            return
        }
        d.error = nil
        d.saving = true
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.scheduleSave(task: d.original?.id, options: options), prompter: prompter)
            guard let self else { return }
            d.saving = false
            if case .failed(let f) = r.status, f.reason == .command {
                d.error = nonEmpty(f.message) ?? "保存定时任务失败"
                return
            }
            if self.sheet == .scheduleTask(d) { self.sheet = nil }
            self.finish(r, failureTitle: "保存定时任务失败", success: nonEmpty(r.resultEvent?.message) ?? "定时任务已保存")
            self.refreshRemote(manual: true)
            self.refreshSchedule(changed: true)
        }
    }

    func setScheduleTask(_ t: ScheduleTask, on: Bool) {
        runSchedule(.scheduleSwitch(task: t.id, on: on), failureTitle: "\(on ? "打开" : "关闭")「\(t.name)」失败")
    }

    /// 「现在运行」：起了就回来，做完有通知
    func runScheduleTask(_ t: ScheduleTask) {
        runSchedule(.scheduleRun(task: t.id), failureTitle: "运行「\(t.name)」失败")
    }

    /// 删掉一个任务（界面先问过一句；cca 不发 consent）
    func removeScheduleTask(_ t: ScheduleTask) {
        runSchedule(.scheduleRemove(task: t.id), failureTitle: "删除「\(t.name)」失败")
    }

    /// 一次运行的改动：合进仓库现在的分支、不要了（cca 先要同意：`consent.schedule_drop`）。详情开着的跟着换（记录变了）
    func mergeSchedule(_ r: ScheduleRun) {
        runSchedule(.scheduleMerge(run: r.id), failureTitle: "合并「\(r.name)」的改动失败")
    }

    func dropSchedule(_ r: ScheduleRun) {
        runSchedule(.scheduleDrop(run: r.id), failureTitle: "删除「\(r.name)」的改动失败")
    }

    private func runSchedule(_ command: CcaCommand, failureTitle: String) {
        guard scheduleAvailable else { return }
        runRemote(command, failureTitle: failureTitle) { m in
            m.refreshSchedule(changed: true)
            if case .scheduleRun(let d)? = m.sheet { m.loadScheduleRun(d) }
        }
    }

    /// 「详情」：列表里的那一份先显示着，再要全文
    func openScheduleRun(_ r: ScheduleRun) {
        guard phase == .ready, scheduleAvailable else { return }
        let m = ScheduleRunModel(r)
        present(.scheduleRun(m))
        loadScheduleRun(m)
    }

    /// 要一次全文：要着的时候又要的，这次要完再要一次
    func loadScheduleRun(_ m: ScheduleRunModel) {
        guard phase == .ready, scheduleAvailable, let client else { return }
        if m.loading {
            m.again = true
            return
        }
        m.loading = true
        Task { [weak self] in
            let (doc, r) = await client.document(.scheduleLog(run: m.run.id), as: ScheduleLogDoc.self, prompter: nil)
            m.loading = false
            if let run = doc?.run {
                m.take(run)
            } else if r.failure?.reason != .cancelled {
                m.error = nonEmpty(r.failure?.message) ?? "无法获取这次运行的详情"
            }
            if m.again {
                m.again = false
                self?.loadScheduleRun(m)
            }
        }
    }

    /// 接着看一次运行：会话还开着的在这一页里接上它，结束了的在终端里续接（`cca schedule open <运行>`）
    func openScheduleSession(_ r: ScheduleRun) {
        guard scheduleAvailable, let how = r.open else { return }
        if how == .attach, let s = remote.doc?.sessions.first(where: { $0.isLocal && $0.id == r.sid }), s.attachable {
            dismissSheet()
            attachRemote(s, readOnly: false)
            return
        }
        runInTerminal(.scheduleOpen(r.id, title: "「\(r.name)」的会话"))
    }

    // MARK: 用别的机器上的模板新建会话（PROTOCOL 9.5）

    /// cca 能用配对过的另一台机器上的模板在那台机器上新建会话（`cca remote launch --json`），配对过的电脑也能打开「允许远程启动」
    /// （`hello.remote_launch_machines`）。旧版 cca 没有：只有手机能远程启动，这里不给「新建会话…」
    var remoteLaunchMachinesAvailable: Bool { remoteLaunchAvailable && hello?.remoteLaunchMachines == 1 }

    /// 配对过的机器上允许这台 Mac 远程启动的启动器（列表里的 `peer_launchers`，跟着列表定时查）
    var remotePeerLaunchers: [RemotePeerLauncher] { remoteLaunchMachinesAvailable ? remote.doc?.peerLaunchers ?? [] : [] }

    /// 在别的机器上起的会话一开始多大：上次在这里开的终端的大小（接进去以后会话跟着这里的终端调），还没开过是 120 列 36 行
    @ObservationIgnored private(set) var remoteLaunchSize = (cols: 120, rows: 36)

    /// 打开「新建会话」的弹层：挑那台机器上的一个模板、一个项目、一个账号（只有一个时先选上）。那台机器暂时连不上服务器时不开
    func newRemoteSession(on launcher: RemotePeerLauncher) {
        guard phase == .ready, remoteLaunchMachinesAvailable, launcher.online, !launcher.templates.isEmpty else { return }
        let d = RemoteLaunchDraft(launcher: launcher, template: nil)
        present(.remoteLaunch(d))
        if launcher.templates.count == 1 { chooseRemoteTemplate(d, launcher.templates[0].id) }
    }

    /// 弹层里选了一个模板：要挑项目的（`pick`），问那台机器能挑哪些（问到过的不再问，要新的点「刷新」）
    func chooseRemoteTemplate(_ d: RemoteLaunchDraft, _ id: String?) {
        d.choose(template: id)
        if d.picksProject, d.projects == nil { loadRemoteProjects(d) }
    }

    /// 问那台机器能挑哪些项目（`cca remote projects <配对的 id> --json`：要进它的启动器，几秒钟）。没问到的原因写在弹层里，上次问到的照样在
    func loadRemoteProjects(_ d: RemoteLaunchDraft) {
        guard phase == .ready, remoteLaunchMachinesAvailable, let client, !d.projectsLoading, !d.starting else { return }
        d.projectsLoading = true
        d.projectsError = nil
        track {
            let (doc, r) = await client.document(.remoteProjects(peer: d.launcher.peer), as: RemoteProjectsDoc.self, prompter: nil)
            d.projectsLoading = false
            if let doc {
                d.take(doc)
            } else if r.failure?.reason != .cancelled {
                d.projectsError = nonEmpty(r.failure?.message) ?? "没问到「\(d.launcher.machine)」上有哪些项目"
            }
        }
    }

    /// 照弹层里选的在那台机器上起会话（`cca remote launch … --json`）：起好了关掉弹层、再查一次列表、接入新会话（在这一页里开一个终端）。
    /// 那台机器启动前发现了可以照样启动的风险：弹对话框问，同意了带着授权再起；不启动的弹层留着（能换一个账号），不算没起成。
    /// 那台机器不起（模板改过了、会话太多……）、经服务器没成：cca 说的原因写在弹层里，列表也再查一次（模板可能变了），要挑项目的再问一遍有哪些（挑的可能不在了）。
    /// 正在起的时候关掉了弹层：照样起完、接入；没起成就弹一条提示说原因（弹层没了）
    func startRemoteLaunch(_ d: RemoteLaunchDraft) {
        guard phase == .ready, remoteLaunchMachinesAvailable, let client, let t = d.chosen, d.canStart else { return }
        d.error = nil
        d.starting = true
        let size = remoteLaunchSize
        let command = CcaCommand.remoteStart(peer: d.launcher.peer, template: t.id, digest: t.digest, cols: size.cols, rows: size.rows,
                                             line: d.sentLine, account: d.sentAccount, dir: d.sentDir, review: d.sentReview)
        let prompter = hooks.prompter
        track { [weak self] in
            let (doc, r) = await client.document(command, as: RemoteLaunchStartDoc.self, prompter: prompter)
            guard let self else { return }
            d.starting = false
            guard let doc else {
                if case .refused = r.status { return }
                if r.failure?.reason == .cancelled { return }
                let why = nonEmpty(r.failure?.message) ?? "无法在「\(d.launcher.machine)」上新建会话"
                d.error = why
                if self.sheet != .remoteLaunch(d) {
                    self.showToast(why, .warning)
                } else if d.picksProject, r.failure?.exitCode == 67 {
                    self.loadRemoteProjects(d)
                }
                self.refreshRemote(manual: true)
                return
            }
            if self.sheet == .remoteLaunch(d) { self.sheet = nil }
            self.refreshRemote(manual: true)
            if let s = doc.session, s.attachable {
                self.attachRemote(s, readOnly: false)
            } else {
                self.showToast("已在「\(d.launcher.machine)」上启动会话，但它还没在服务器上完成登记：请稍后在列表中接入", .info)
            }
        }
    }

    /// 这台 Mac 上的一个远程会话这次花了多少（美元）：先照 state 里账号的 `cli.hosted`（状态栏每次回复都记，`.live` 一变就重读），
    /// 没有再用列表查到时的；别的机器上的会话是 nil
    func remoteUSD(_ session: RemoteSession) -> Double? {
        guard session.isLocal else { return nil }
        return state?.tools.lazy.flatMap(\.accounts).compactMap { $0.hostedUSD(session.id) }.first ?? session.usd
    }

    /// 这个会话在这里开着的终端（没有就是 nil；断开了、结束了但还没关掉的也算）
    func remoteTerminal(for session: RemoteSession) -> RemoteTerminal? {
        remoteTerminals.first { $0.session.id == session.id }
    }

    /// 接入一个会话：在这一页里开一个终端、显示它，别的终端照样接着。这个会话已经有一个还接着的终端、要的又是同一种接法
    /// （操作 / 只看）：换过去就行，不再接一次。它的终端已经断开、结束了，或者要换一种接法：原地换成新的（原来的断开）。
    /// 开满了（`remoteTerminalLimit`）说一声、不接。cca 说接不上的（`state` 不是 ok）不接
    func attachRemote(_ session: RemoteSession, readOnly: Bool) {
        guard phase == .ready, remoteAvailable, session.attachable, let client else { return }
        let viewing = readOnly || session.access == .view
        let old = remoteTerminal(for: session)
        if let old, !old.hasEnded, old.readOnly == viewing {
            showRemoteTerminal(old)
            return
        }
        if old == nil, remoteTerminals.count >= AppModel.remoteTerminalLimit {
            showToast("最多同时打开 \(AppModel.remoteTerminalLimit) 个终端：请先关闭一个再接入", .warning)
            return
        }
        let t = RemoteTerminal(session: session, readOnly: viewing, fills: remoteFillAvailable, images: remoteImageAvailable) { [weak self] arguments, cols, rows, onEvent in
            self?.remoteLaunchSize = (cols, rows)   // 在别的机器上新起的会话照这个大小起
            return try client.startTerminal(arguments, cols: cols, rows: rows, onEvent: onEvent)
        }
        t.onEnd = { [weak self] t in
            guard let self else { return }
            // 按键送不到程序时按了 Ctrl+C（接入端在重连的那一阵退出）：关掉这个终端（已经结束了的，它自己再查一次列表）
            if t.quitByCtrlC(), self.remoteTerminals.contains(where: { $0 === t }) {
                self.closeRemoteTerminal(t)
            } else {
                self.refreshRemote(manual: true)
            }
        }
        if let old, let i = remoteTerminals.firstIndex(where: { $0 === old }) {
            old.close()
            remoteTerminals[i] = t
        } else {
            remoteTerminals.append(t)
        }
        showRemoteTerminal(t)
    }

    // MARK: 会话的先后（拖动排的）

    /// 「远程会话」页里会话的先后：拖过的照拖的，没拖过的（新的）照 cca 给的先后接在后面。只记在 App 的设置里（不进 ~/.cca）
    private(set) var remoteOrder = RemoteOrder()

    /// 一台机器的会话照拖出来的先后排
    func orderedRemoteSessions(_ sessions: [RemoteSession]) -> [RemoteSession] {
        remoteOrder.sorted(sessions, id: \.id)
    }

    /// 把 id 那个会话拖到 target 上：排到它的位置（往下拖排在它后面，往上拖排在它前面）。group：这台机器的会话现在显示的先后；
    /// 只在同一台机器的会话之间挪
    @discardableResult
    func dropRemoteSession(_ id: String, onto target: RemoteSession, in group: [RemoteSession]) -> Bool {
        let ids = group.map(\.id)
        guard let from = ids.firstIndex(of: id), let to = ids.firstIndex(of: target.id), from != to else { return false }
        moveRemoteSession(in: ids, from: from, to: to)
        return true
    }

    /// 往上 / 往下挪一个（右键菜单里的「上移」「下移」：不用拖也排得了）
    func stepRemoteSession(_ s: RemoteSession, by step: Int, in group: [RemoteSession]) {
        let ids = group.map(\.id)
        guard let from = ids.firstIndex(of: s.id), ids.indices.contains(from + step), step != 0 else { return }
        moveRemoteSession(in: ids, from: from, to: from + step)
    }

    private func moveRemoteSession(in ids: [String], from: Int, to: Int) {
        var g = ids
        let moved = g.remove(at: from)
        g.insert(moved, at: to)
        remoteOrder.record(g)
        guard !isFixtureMode else { return }
        defaults.set(remoteOrder.stored, forKey: Prefs.remoteOrder)
    }

    // MARK: 开着的终端的先后（页顶那一排里拖动排的）

    /// 把开着的一个终端挪到页顶那一排的第 index 格（从 0 数，不算钉在最左边的「会话列表」；拖到哪就是哪，别的往两边让）。
    /// 「全部 N 个」、⇧⌘] / ⇧⌘[ 都照这个先后。只在这次开着时有：终端不留到下次打开 App，先后也不记
    @discardableResult
    func moveRemoteTerminal(_ terminal: RemoteTerminal, to index: Int) -> Bool {
        guard let from = remoteTerminals.firstIndex(where: { $0 === terminal }) else { return false }
        let to = min(max(index, 0), remoteTerminals.count - 1)
        guard from != to else { return false }
        var next = remoteTerminals
        next.insert(next.remove(at: from), at: to)
        remoteTerminals = next
        return true
    }

    /// 往左（-1）、往右（+1）挪一格（右键菜单里的「左移」「右移」：不用拖也排得了）；到头了不动
    func stepRemoteTerminal(_ terminal: RemoteTerminal, by step: Int) {
        guard step != 0, let from = remoteTerminals.firstIndex(where: { $0 === terminal }), remoteTerminals.indices.contains(from + step) else { return }
        moveRemoteTerminal(terminal, to: from + step)
    }

    /// 这个终端接着的会话在最近一次查到的列表里的样子（别名、内容简介会变）；列表里已经没有了的用接入时的
    func remoteSessionNow(_ terminal: RemoteTerminal) -> RemoteSession {
        remote.doc?.session(terminal.session.id) ?? terminal.session
    }

    /// 换到一个开着的终端（别的照样接着）
    func showRemoteTerminal(_ terminal: RemoteTerminal) {
        guard remoteTerminals.contains(where: { $0 === terminal }) else { return }
        remoteShown = terminal.id
        selection = .remoteSessions
        hooks.showMainWindow()
    }

    /// 回到会话列表：开着的终端照样接着（全屏显示着的退出全屏）
    func showRemoteList() {
        remoteShown = nil
        remoteFullScreen = false
        selection = .remoteSessions
        if scheduleVisible { refreshSchedule() }
    }

    /// 全屏显示正显示的这个终端，或者退出全屏（`remoteFullScreen`）。没在显示终端时不能全屏
    func setRemoteFullScreen(_ on: Bool) {
        let was = remoteFullScreenShown
        remoteFullScreen = on && canRemoteFullScreen
        if remoteFullScreenShown, !was { showToast("按 ⌘⏎ 退出全屏", .info) }
    }

    /// 显示菜单里的「全屏显示远程会话 / 退出全屏显示」（⌘⏎）
    func toggleRemoteFullScreen() {
        setRemoteFullScreen(!remoteFullScreenShown)
    }

    /// 在「会话列表、各个终端」这一排里往后（+1）、往前（-1）换一个，到头了转回来。没有开着的终端时什么都不做。
    /// 在别的页时只是先到这一页（显示的还是上次那个）：不然等于跳过了一个没看见的。全屏显示时只在开着的终端之间换（不换到会话列表，
    /// 那一排收起来了），换过去的照样全屏
    func cycleRemote(by step: Int) {
        guard !remoteTerminals.isEmpty else { return }
        guard selection == .remoteSessions else {
            selection = .remoteSessions
            hooks.showMainWindow()
            return
        }
        if remoteFullScreenShown {
            let n = remoteTerminals.count
            guard n > 1, let now = remoteTerminals.firstIndex(where: { $0.id == remoteShown }) else { return }
            showRemoteTerminal(remoteTerminals[((now + step) % n + n) % n])
            return
        }
        let n = remoteTerminals.count + 1   // 第 0 个是会话列表
        let now = remoteTerminals.firstIndex { $0.id == remoteShown }.map { $0 + 1 } ?? 0
        let next = ((now + step) % n + n) % n
        if next == 0 { showRemoteList() } else { showRemoteTerminal(remoteTerminals[next - 1]) }
    }

    /// 主窗口关了（不是被挡住、最小化）：没人看着的终端都断开，免得它们一直各占着一处接入（会话的窗口大小还得照顾它们）；全屏显示也退出
    func mainWindowClosed() {
        for t in remoteTerminals { t.close() }
        remoteFullScreen = false
    }

    /// 关掉一个终端（不说是哪个就是正显示的那个；还接着的话先断开）。关的是正显示的：换到它旁边的那个（全屏显示着的照样全屏），
    /// 一个都不剩就回到列表（退出全屏）。
    /// 列表只查一次：还接着的等进程真的退出时查（`onEnd`：那时这一处接入才算走了），早就结束了的现在查
    func closeRemoteTerminal(_ terminal: RemoteTerminal? = nil) {
        guard let t = terminal ?? remoteTerminal, let i = remoteTerminals.firstIndex(where: { $0 === t }) else { return }
        let ended = t.hasEnded
        t.close()
        remoteTerminals.remove(at: i)
        if remoteShown == t.id {
            remoteShown = remoteTerminals.isEmpty ? nil : remoteTerminals[min(i, remoteTerminals.count - 1)].id
        }
        if remoteTerminals.isEmpty { remoteFullScreen = false }
        if ended { refreshRemote(manual: true) }
    }

    /// 都断开、都关掉（cca 换成了没有远程会话的旧版；截图场景收场）
    func closeAllRemoteTerminals() {
        for t in remoteTerminals { t.close() }
        remoteTerminals = []
        remoteShown = nil
        remoteFullScreen = false
    }

    // MARK: 折合金额（PROTOCOL 2.2、3.5）

    /// cca 有折合金额（`hello.cost` 是 App 认识的版本；旧版 cca 没有）
    var costAvailable: Bool { hello?.cost == CostAPI.version }

    /// 有能统计的账号：`cost_total` 不是 null（没关掉、有 Claude、Codex、Antigravity 的账号）。这时才显示金额、才跑 `cost sync`
    var costEnabled: Bool { costAvailable && state?.costTotal != nil }

    /// 看得见金额：折合金额页、会话与评审页，或者有「折合金额」一节的账号页（主窗口开着时）
    var costVisible: Bool {
        guard mainVisible, costEnabled else { return false }
        switch selection {
        case .costStats?, .costSessions?: return true
        case .account(let r)?: return account(r)?.can.cost == true
        default: return false
        }
    }

    /// 正在统计（自动的或者用户点的）
    var costSyncing: Bool { costRuns > 0 }

    /// 第一次统计还没做完：cca 说正在统计（scanning），或者还没统计过（never）而 App 正在跑 `cost sync`。
    /// never 时没在跑（用户走开了、过热、上次没统计成）就不是“正在统计”，显示“还没统计”
    var costScanning: Bool {
        guard let s = state?.costTotal?.scan.state else { return false }
        return s == .scanning || (s == .never && costSyncing)
    }

    /// cca 有「状态栏里的本次金额、上下文和额度」的开关（`hello.cost_line`），state 里也读到了它（`config.cost_line`）：设置里才给「状态栏」那一节
    var costLineAvailable: Bool { hello?.costLine == 1 && state?.config?.costLine != nil }
    /// 正在改的话是改成的样子（改完、读回 state 以后照 cca 的）
    private(set) var costLinePending: Bool?
    /// 开着没有：cca 启动的会话在状态栏里显示本次金额、上下文和额度（用户自己设置过状态栏的工具不加）
    var costLineOn: Bool { costLinePending ?? state?.config?.costLine ?? true }

    /// 开关状态栏里的本次金额、上下文和额度（`cca cost line on|off`，PROTOCOL 3.5）：只改 config.json，之后启动的会话才照它
    func setCostLine(_ on: Bool) {
        guard phase == .ready, costLineAvailable, let client, costLinePending == nil, on != costLineOn else { return }
        costLinePending = on
        let prompter = hooks.prompter
        Task { [weak self] in
            let r = await client.execute(.costLine(on: on), prompter: prompter)
            guard let self else { return }
            self.finish(r, failureTitle: on ? "打开状态栏里的本次金额、上下文和额度失败" : "关掉状态栏里的本次金额、上下文和额度失败",
                        success: nonEmpty(r.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.costLinePending = nil
        }
    }

    /// Codex 的自动审查按哪个模型的价格折算（state 的 `config.cost_review`；旧版 cca 没有：nil，设置里不给选择栏）
    var costReview: CostReviewSetting? { state?.config?.costReview }
    /// 正在换的话是换成的那个（换完、读回 state 以后照 cca 的）
    private(set) var costReviewPending: String?
    /// 现在按哪个模型折算
    var costReviewAs: String? { costReviewPending ?? costReview?.pricedAs }

    /// 换 Codex 的自动审查按哪个模型折算（`cca cost review 模型`，PROTOCOL 3.5）：只改 config.json，cca 在后台从头重新统计一遍，
    /// 统计完金额照新的算（App 盯着折合金额的文件，到时候自己再读 state）
    func setCostReview(_ id: String) {
        guard phase == .ready, let client, let r = costReview, costReviewPending == nil, id != costReviewAs,
              r.choices.contains(where: { $0.id == id }) else { return }
        costReviewPending = id
        let prompter = hooks.prompter
        Task { [weak self] in
            let res = await client.execute(.costReview(model: id), prompter: prompter)
            guard let self else { return }
            self.finish(res, failureTitle: "更换自动审查的等效模型失败", success: nonEmpty(res.resultEvent?.message) ?? "已修改")
            await self.loadState()
            self.costReviewPending = nil
        }
    }

    /// 折合金额页点了一行（或者其中一台设备）：打开这个账号的页面，滚到「折合金额」（按周还是按天、看哪台设备两页共用，不用另设）
    func showCost(_ ref: AccountRef) {
        costFocus = ref
        show(ref)
    }

    /// 折合金额页的分组：有折合金额的工具（`features.cost`）里 `can.cost` 的账号，官方账号在前、第三方 API 账号在后（各自和总览一样
    /// 按用户排的顺序）；看另一台设备时只列它用过的账号（cca 给的 `used`，CostChart.listed）。一个都没有、也没有「不在列表里的账号」
    /// 那一行的组不列
    func costGroups() -> [AccountGroup] {
        let scope = costScopeShown
        let total = state?.costTotal
        let api = arranged(.contractors)
        return visibleTools.filter { features($0).cost }
            .map { t in
                let d = Employee.Department.official(t)
                let members = arranged(d) + api.filter { $0.tool == t }
                return AccountGroup(department: d, accounts: members.filter { $0.can.cost && CostChart.listed($0.cost, scope: scope) })
            }
            .filter { !$0.accounts.isEmpty || CostChart.removed(total, tool: $0.department.tool, scope: scope) != nil }
    }

    /// 用户点「刷新」：马上统计、和别的设备同步（`--now`，不降优先级）
    func refreshCost() {
        guard costEnabled else { return }
        syncCost(manual: true)
    }

    /// 定时统计（跟着查用量的那一下，见 CostPolling）：看得见金额时 5 分钟一次、看不见 30 分钟一次，还没统计过马上来一次；
    /// 用户走开了、过热时不跑
    private func startDueCostSync() {
        guard phase == .ready, costEnabled, !costSyncing else { return }
        let conditions = hooks.systemConditions()
        guard conditions.idleSeconds < UsagePolling.awayAfter, !conditions.thermalPressure else { return }
        let scan = state?.costTotal?.scan
        guard CostPolling.isDue(lastAttempt: costAttempted, updated: scan?.updatedEpoch, never: scan?.state == .never,
                                visible: costVisible, now: Date().timeIntervalSince1970) else { return }
        syncCost(manual: false)
    }

    private func syncCost(manual: Bool) {
        guard phase == .ready, let client else { return }
        if manual {
            guard !costRefreshing else { return }
            costRefreshing = true
        }
        costRuns += 1
        costAttempted = Date().timeIntervalSince1970
        track { [weak self] in
            let (_, r) = await client.document(.costSync(manual: manual), as: CostSyncDoc.self, prompter: nil)
            guard let self else { return }
            // 间隔从这次结束时算：第一次统计、等别的统计让出锁都可能跑满超时（300 秒，和看得见时的间隔一样长），
            // 只记开始的时间的话，没成的那一次一结束就又到期了，接连重跑
            self.costAttempted = Date().timeIntervalSince1970
            self.costRuns -= 1
            if manual { self.costRefreshing = false }
            switch r.status {
            case .success:
                self.costFailure = nil
            case .failed(let f) where f.reason == .cancelled:
                return
            case .failed(let f) where f.code == .costOff:
                self.costFailure = nil   // 关掉了、没有能统计的账号：读了 state 金额就不显示了
            case .failed(let f):
                self.costFailure = nonEmpty(f.message) ?? "折合金额统计失败"
            default:
                break
            }
            await self.loadState()
        }
    }

    /// 离下次该检查客户端更新还有多久：cca 给的时间（间隔由 cca 决定）。已经到了或者没查成时过一会儿再来，不空转。
    private func clientCheckDelay() -> TimeInterval {
        guard let next = clientUpdates?.nextCheckEpoch else { return scheduler.clientCheckInterval }
        return max(next - Date().timeIntervalSince1970, min(scheduler.clientCheckInterval, 15 * 60))
    }

    func refreshClientUpdates() {
        track { [weak self] in await self?.loadClientUpdates() }
    }

    private func loadClientUpdates() async {
        guard phase == .ready, let client, !clientUpdatesBusy else { return }
        clientUpdatesLoading = true
        defer { clientUpdatesLoading = false }
        do {
            clientUpdates = try await client.clientUpdates()
            clientUpdatesError = nil
        } catch CcaError.cancelled {
        } catch {
            clientUpdatesError = "无法读取客户端更新状态：\(error)"
        }
    }

    func checkClientUpdates(manual: Bool) {
        if !manual {
            guard !isFixtureMode, hello?.devMode != true, clientUpdates?.mode == "auto" else { return }
            let conditions = hooks.systemConditions()   // 发现新版要下载、解包几百 MB：低电量、过热时晚点再说
            guard !conditions.lowPower, !conditions.thermalPressure else { return }
        }
        // 允许自动更新、有账号跟着更新内核时这次检查可能顺带装上（cca 决定），要跑完为止
        runClientUpdate(.clientCheck(force: manual, install: clientUpdates?.checkInstalls == true), activity: .check, manual: manual)
    }

    func setClientUpdateAutomatic(_ enabled: Bool) {
        guard !isFixtureMode else { showToast("演示模式：不会更改自动检查设置", .info); return }
        runClientUpdate(.clientMode(automatic: enabled), activity: .mode, manual: true)
    }

    /// 允许自动更新（「客户端更新」页的第二个开关）：打开后马上在后台检查一次，下载好了的这就装上（客户端开着的等它退出）
    func setClientUpdateAutoInstall(_ enabled: Bool) {
        guard !isFixtureMode else { showToast("演示模式：不会更改自动更新设置", .info); return }
        runClientUpdate(.clientAutoInstall(enabled: enabled), activity: .autoInstall, manual: true)
    }

    /// 「客户端更新」页提示条上的「打开系统设置…」：直接到「隐私与安全性 › App管理」
    func openAppManagementSettings() {
        hooks.openURL(Self.appManagementSettings)
    }

    func installClientUpdate(_ entry: ClientUpdateEntry) {
        guard !isFixtureMode else { showToast("演示模式：不会安装客户端更新", .info); return }
        // 从当前快照重取，不能使用页面尚未刷新的旧 token。
        guard let current = clientUpdates?.clients.first(where: { $0.id == entry.id }),
              current.readyToInstall, current.installToken == entry.installToken, let token = current.installToken else {
            showToast("要安装的版本变了，请重新检查后再安装", .warning)
            return
        }
        runClientUpdate(.clientInstall(token: token), activity: .install, manual: true, entryID: entry.id)
    }

    private func runClientUpdate(_ command: CcaCommand, activity: ClientUpdateActivity, manual: Bool, entryID: String? = nil) {
        guard phase == .ready, let client, !clientUpdatesBusy else { return }
        clientUpdateActivity = activity
        clientUpdatesError = nil
        let prompter = manual ? hooks.prompter : nil
        let operation: @MainActor () async -> Void = { [weak self] in
            let (doc, result) = await client.document(command, as: ClientUpdatesDoc.self, prompter: prompter)
            guard let self else { return }
            self.clientUpdateActivity = nil
            if let doc {
                self.clientUpdates = doc
            } else if result.isSuccess {
                self.clientUpdatesError = "cca 没有返回有效的客户端更新状态，请重新检查。"
            } else if let failure = result.failure, failure.reason != .cancelled {
                self.clientUpdatesError = failure.message
            }
            if manual {
                let message: String
                if let entry = doc?.clients.first(where: { $0.status == "needs_recheck" }) {
                    message = entry.detail
                } else if activity == .mode {
                    message = doc?.mode == "auto" ? "已开启自动检查；安装前仍会询问" : "已关闭自动检查"
                } else if activity == .autoInstall {
                    message = doc?.autoInstall == true ? "已允许自动更新：查到新版本就装，客户端开着时等它退出" : "已关闭自动更新：安装前会先问你"
                } else if activity == .install {
                    message = doc?.clients.first(where: { $0.id == entryID })?.detail ?? "客户端更新操作已完成"
                } else {
                    message = "客户端更新状态已刷新"
                }
                if result.isSuccess, doc?.clients.contains(where: { $0.status == "needs_recheck" }) == true {
                    self.showToast(message, .warning)
                } else if result.isSuccess, let error = self.clientUpdatesError {
                    self.showToast(error, .warning)
                } else {
                    self.finish(result, failureTitle: "客户端更新未完成", success: message)
                }
            }
            // 安装没开始（凭据过期了、客户端自己先更新了）：那一行还是旧的，重新读一次
            if activity == .install, doc == nil, let failure = result.failure, failure.reason != .cancelled {
                await self.loadClientUpdates()
            }
            if activity == .install || (activity == .check && doc?.clients.contains(where: { $0.status == "updated" }) == true) {
                await self.loadState()
            }
            if activity == .autoInstall, result.isSuccess, doc?.autoInstall == true { self.checkClientUpdates(manual: false) }
        }
        if command.runsToCompletion {
            Task { await operation() }   // 安装事务必须完成或回滚，退出 App 也不杀进程。
        } else {
            track(operation)
        }
    }

    // MARK: cca 自身的检查更新、更新

    /// 检查更新找到的新版本：比现在的 cca 新（按版本号的先后）、没点过“以后再说”、不是开发模式（看 hello）；cca 已经换成它了
    /// （顶上已经有“更新并重新打开”）就不再说。换成私有版、换回公开版以后还没再查（记下的是另一种的：PROTOCOL 5.1 的 `edition`）也不说。
    var availableUpdate: UpdateDoc? {
        guard hello?.devMode != true, let u = updateInfo, u.available, let v = nonEmpty(u.latest), v != updateDismissed,
              let latest = AppVersion(v) else { return nil }
        if let cur = hello?.ccaVersion.flatMap(AppVersion.init), !(latest > cur) { return nil }
        guard (u.edition ?? "public") == (hello?.edition ?? "public"), latest.isPrivate == isPrivateEdition else { return nil }
        return u
    }

    /// 有新版本时它的版本号
    var availableVersion: String? { availableUpdate?.latest }

    /// 检查更新（`cca update --check --json`）：按现在的版本挑（测试版也看更新的测试版），cca 只检查不安装。
    /// manual 是用户点的「检查更新…」：结果都说一声（已是最新、有新版本、查不了，查不了的原因是 cca 的 fail 事件），
    /// 正好有一次自动检查在跑就等它的结果；自动检查只在有新版本时出现在窗口顶上，查不了不说、3 小时后再查。
    func checkForUpdates(manual: Bool) {
        guard phase == .ready, let client else { return }
        if manual { manualCheckPending = true }
        guard !updateChecking else { return }
        updateChecking = true
        track { [weak self] in
            let (doc, r) = await client.document(.updateCheck, as: UpdateDoc.self, prompter: nil)
            guard let self else { return }
            self.updateChecking = false
            let announce = self.manualCheckPending
            self.manualCheckPending = false
            let now = Date().timeIntervalSince1970
            if let u = doc, r.isSuccess {
                self.updateInfo = u
                self.defaults.set(now, forKey: Prefs.updateCheckedAt)
                if announce { self.announceUpdate(u) }
            } else {
                self.defaults.set(now - Self.updateCheckInterval + 3 * 3600, forKey: Prefs.updateCheckedAt)
                if announce, let f = r.failure, f.reason != .cancelled {
                    self.showToast("检查更新失败：\(f.message)", .warning)
                }
            }
        }
    }

    /// 手动检查的结果说一声；点过“以后再说”的版本这时也重新提示。
    private func announceUpdate(_ u: UpdateDoc) {
        if let d = updateDismissed, d == u.latest {
            updateDismissed = nil
            defaults.set(nil, forKey: Prefs.updateDismissed)
        }
        if hello?.devMode == true {
            showToast(u.available ? "有新版本 \(u.latest ?? "")：开发模式下请在仓库中 git pull 更新" : "已是最新版本（开发模式）", .info)
        } else if let v = availableVersion {
            showToast("有新版本 \(v)：点窗口顶部的「更新并重新打开」", .info)
        } else {
            showToast("已是最新版本 \(hello?.ccaVersion ?? u.latest ?? "")", .success)
        }
    }

    /// 自动检查更新：窗口或菜单栏面板看得见、离上次检查超过一天（查不了时 3 小时）；关掉了自动更新（`cca update off`）、
    /// 开发模式、演示数据都不查。
    func checkForUpdatesIfDue(now: Date = Date()) {
        guard phase == .ready, isVisible, !isFixtureMode, hello?.devMode != true, let state, state.config?.update != "off" else { return }
        guard now.timeIntervalSince1970 - defaults.double(forKey: Prefs.updateCheckedAt) >= Self.updateCheckInterval else { return }
        checkForUpdates(manual: false)
    }

    /// 这个版本先不更新：不再提示它，出了更新的照常提示（手动「检查更新…」也会重新提示它）。
    func dismissUpdate() {
        guard let v = availableVersion else { return }
        updateDismissed = v
        defaults.set(v, forKey: Prefs.updateDismissed)
    }

    /// 开始「更新并重新打开」：演示模式只说一声；已经在更新时不再开始。
    private func beginUpdate(_ step: UpdateStep) -> CcaClient? {
        if isFixtureMode {
            showToast("演示模式：不会更新", .info)
            return nil
        }
        guard let client, updateStep == nil, !phoneLoginBlocksUpdate() else { return nil }
        updateStep = step
        return client
    }

    /// 更新完 App 要重新打开，在 iOS 设备上登录着的就断了：等它完成（窗口放到前面）
    private func phoneLoginBlocksUpdate() -> Bool {
        guard phoneLoginRunning(), let p = phoneLogin else { return false }
        showToast("\(accountName(p.ref)) 正在 iOS 设备上登录，完成后再更新", .info)
        showPhoneLogin()
        return true
    }

    /// 检查更新找到新版本时的「更新并重新打开」（PROTOCOL 5.1）：先 `cca update 版本号` 把 cca 换成新版本（失败就显示原因，
    /// 什么都没换），再照常下载同版本的 App、重新打开。
    func installUpdate() {
        guard let v = availableVersion, let client = beginUpdate(.cca) else { return }
        let prompter = hooks.prompter
        track { [weak self] in
            let r = await client.execute(.update(v), prompter: prompter)
            guard let self else { return }
            guard r.isSuccess else {
                self.updateStep = nil
                self.finish(r, failureTitle: "更新 cca 到 \(v) 失败", success: "")
                return
            }
            await self.connect()   // hello 换成新版本的 cca（App 的版本对不上了，顶上换成“更新并重新打开”的进度）
            await self.relaunchIntoNewApp()
        }
    }

    /// 「更新并重新打开」（cca 已经比 App 新，PROTOCOL 5）：先照常运行 `cca gui update`，等它下载校验好新版本（失败就显示原因，
    /// App 照常开着）；成功后脱离 App 运行 `cca gui update --relaunch <pid>`（它等 App 退出后换上新版本再打开），然后退出。
    func updateAndRelaunch() {
        guard beginUpdate(.app) != nil else { return }
        track { [weak self] in await self?.relaunchIntoNewApp() }
    }

    private func relaunchIntoNewApp() async {
        guard let client else {
            updateStep = nil
            return
        }
        updateStep = .app
        let r = await client.execute(.guiUpdate, prompter: hooks.prompter)
        updateStep = nil
        guard r.isSuccess else {
            finish(r, failureTitle: "下载新版本的 cca App 失败", success: "")
            return
        }
        do {
            try await client.relaunchAfterUpdate(pid: ProcessInfo.processInfo.processIdentifier)
        } catch {
            let f = Failure(reason: .launch, code: nil, message: "无法运行 cca gui update --relaunch：\(error)", stderrTail: "",
                            exitCode: nil, tool: nil, key: nil)
            present(.failure(FailureInfo(title: "无法重新打开 cca App", failure: f)))
            return
        }
        shutdown()
        hooks.terminate()
    }

    // MARK: 公开版、私有版（cca update private|public，PROTOCOL 2.1、5）

    /// 这一版 cca 是私有版（hello 的 `edition`）
    var isPrivateEdition: Bool { hello?.isPrivate ?? false }
    /// 能在 App 里换成私有版、换回公开版、重新输入令牌（hello 的 `edition_switch`）；开发模式用 git 换，不给
    var editionSwitchAvailable: Bool { (hello?.editionSwitch ?? 0) >= 1 && hello?.devMode != true }
    /// 私有仓库的 GitHub 令牌（state 的 `config.private_token`；旧版 cca 没有：nil）
    var privateToken: PrivateToken? { state?.config?.privateToken }

    /// 私有版收不到更新的原因（窗口顶上提示，按钮是「重新输入令牌…」）：还没有令牌、GitHub 不认它了；公开版、旧版 cca 是 nil
    var privateTokenTrouble: PrivateTokenTrouble? {
        guard isPrivateEdition, editionSwitchAvailable, let t = privateToken else { return nil }
        if t.bad { return .rejected }
        return t.saved ? nil : .missing
    }

    /// 换成私有版（`cca update private`：还没存令牌时提问会话问它）；已经是私有版时就是更新到最新的私有版
    func switchToPrivate() { runEditionFlow(.updatePrivate(token: false)) }

    /// 重新输入私有仓库的 GitHub 令牌（`cca update private --token`）：私有版上只换令牌，公开版上输完接着换成私有版
    func reenterUpdateToken() { runEditionFlow(.updatePrivate(token: true)) }

    private func runEditionFlow(_ h: Handoff) {
        if isFixtureMode {
            showToast("演示模式：不会更新", .info)
            return
        }
        guard editionSwitchAvailable, updateStep == nil, !phoneLoginBlocksUpdate() else { return }
        run(h)
    }

    /// 换回公开版（`cca update public [--forget]`；界面上先确认过）：成了说 cca 给的那句话，cca 换了版本的接着换上同版本的 App、重新打开
    func switchToPublic(forget: Bool) {
        guard editionSwitchAvailable, let client = beginUpdate(.cca) else { return }
        let prompter = hooks.prompter
        track { [weak self] in
            let r = await client.execute(.updatePublic(forget: forget), prompter: prompter)
            guard let self else { return }
            self.updateStep = nil
            guard r.isSuccess else {
                self.finish(r, failureTitle: "换回公开版失败", success: nil)
                return
            }
            if let m = nonEmpty(r.resultEvent?.message) { self.showToast(m, .success) }
            await self.connect()
            await self.afterEditionSwitch()
        }
    }

    /// 换了版本以后（`result` 的 `edition`）：记下的检查结果是另一种的，不要了；cca 和 App 的版本对不上了就照 PROTOCOL 5
    /// 下载同版本的 App、重新打开（私有版的 App 也在私有仓库的发布里，cca 带着令牌下载）
    private func afterEditionSwitch() async {
        updateInfo = nil
        guard versionMismatch, !isFixtureMode, updateStep == nil, !phoneLoginRunning() else { return }   // 登录着的：窗口顶上有「更新并重新打开」
        await relaunchIntoNewApp()
    }

    // MARK: 可见性、外部事件

    func setMainVisible(_ v: Bool) {
        guard v != mainVisible else { return }
        let was = isVisible, wasRouting = routingVisible
        mainVisible = v
        visibilityChanged(wasVisible: was, wasRouting: wasRouting)
        if v, selection == .office { refreshLiveIfStale() }
    }

    func setPanelVisible(_ v: Bool) {
        guard v != panelVisible else { return }
        let was = isVisible, wasRouting = routingVisible
        panelVisible = v
        visibilityChanged(wasVisible: was, wasRouting: wasRouting)
    }

    private func visibilityChanged(wasVisible: Bool, wasRouting: Bool) {
        scheduler.update(visible: isVisible, routingVisible: routingVisible)
        reconcileDevicesPolling()
        reconcileRemotePolling()
        guard phase == .ready else { return }
        startDueCostSync()   // 刚看到金额（打开折合金额页、账号页）：上次统计过了 5 分钟就再统计一次
        if isVisible && !wasVisible {
            pollElsewhere(since: 60)   // 刚打开窗口、面板（人回来了）：不等下一次定时
            if helloDirty {
                helloDirty = false
                dirty = false
                Task { await connect() }
            } else if dirty {
                dirty = false
                refreshState()
            }
            refreshUsageIfNeeded()
            checkForUpdatesIfDue()
        }
    }

    /// App 被激活（包括从“终端”回来）：重新跑 hello 和 state；全屏显示的终端又叫会话照它排。
    func becameActive() {
        appActive = true
        guard startedOnce else { return }
        refreshTerminals()
        Task { await connect() }
    }

    /// App 换到后面去了（点了别的 App、⌘H）：全屏显示的终端不再叫会话照它排（`syncRemoteFill`）。
    func resignedActive() {
        appActive = false
    }

    /// Claude App / ChatGPT App 启动或退出：稍等一下再读 state（多开时会连着来好几个通知）。只有客户端更新关心的桌面 App
    /// （Gemini，没有按账号开的实例：accountApps 为 false）不读 state，只看有没有更新在等它退出
    func desktopAppsChanged(terminated: Bool = false, accountApps: Bool = true) {
        guard phase == .ready else { return }
        if accountApps {
            appsDebounce?.cancel()
            appsDebounce = Task { [weak self] in
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard !Task.isCancelled, let self else { return }
                if self.isVisible { await self.loadState() } else { self.dirty = true }
            }
        }
        guard terminated else { return }
        if clientUpdates?.autoInstallPending == true {
            // 允许自动更新、下载好了在等桌面客户端退出：退出了就检查一次（cca 装上），不用等到 15 分钟以后。
            // 它自己的更新程序可能还在装，或者正好有别的检查在跑：还在等就过一会儿再看一次
            autoInstallKick?.cancel()
            autoInstallKick = Task { [weak self] in
                for settles in [1.0, 6.0] {
                    try? await Task.sleep(nanoseconds: UInt64(max(0, self?.autoInstallSettle ?? 5) * settles * 1_000_000_000))
                    guard !Task.isCancelled, let self, self.clientUpdates?.autoInstallPending == true else { return }
                    self.checkClientUpdates(manual: false)
                }
            }
        } else if clientUpdates?.waitingForQuit == true {
            refreshClientUpdates()   // 点了安装、因为它还开着没装成的：退出了，那一行回到「可以安装了」
        }
    }

    /// ~/.cca 变了（CcaWatcher）：看得见就重新读；看不见只记下，等看得见了再读。
    func watcherFired(_ t: CcaWatcher.Trigger) {
        // 内置代理的配置变了（或者 cca 碰了它一下）：cca 刚切到内置代理、在等内核（App 可能只在菜单栏里），看不见时也马上读 state；
        // 内核正在退避重启的话不再等
        if t == .core {
            Task {
                await loadState()
                coreHost?.retryNow()
            }
            return
        }
        // 多账号协作的看板变了：开着的「看板」再要一次（只读、几毫秒；不读 state）
        if t == .swarm {
            if case .swarmBoard(let b)? = sheet { loadSwarmBoard(b) }
            return
        }
        // 共享给了谁变了（有人打开了链接、到期了、在终端里改了）：「远程会话」页看得见时再查一次列表（不读 state）
        if t == .share {
            if remoteVisible { refreshRemote(manual: false) }
            return
        }
        // 定时任务到点开始了、做完了、在终端里改了：看得见时再查一次，开着的「详情」再要一次全文（不读 state）
        if t == .schedule {
            if scheduleVisible { refreshSchedule(changed: true) }
            if case .scheduleRun(let m)? = sheet { loadScheduleRun(m) }
            return
        }
        guard isVisible else {
            dirty = true
            if t == .hello { helloDirty = true }
            return
        }
        switch t {
        case .hello: Task { await connect() }
        case .state, .core, .live: refreshState()   // live：CcaWatcher 限过频率后交来的是 state，这里只为写全
        case .swarm, .share, .schedule: break   // 上面处理了
        }
    }

    /// 退出前：取消 usage / check / live / 检查更新 / 更新的子进程（SIGTERM 进程组）。app、web、router sync、重置额度不杀：
    /// 它们的输出接文件，App 退出后照样跑完。内置代理的内核停掉并等它退出（App 托管它，App 退出它就停）。
    func shutdown() {
        for t in remoteTerminals { t.close() }   // 界面里的终端：都断开（会话在那边照常运行）
        phoneLogin?.flow.stop()   // 没人答它问的了；手机由 cca 接着锁屏
        coreHost?.shutdown()
        scheduler.stop()
        watcher?.stop()
        for (_, t) in cancelOnQuit { t.cancel() }
        cancelOnQuit.removeAll()
    }

    // MARK: 给界面用的派生数据

    var codexEnabled: Bool { hello?.codexEnabled ?? false }

    /// 启用了的工具（Claude 一直有；Codex、Antigravity 有账号表时才有）：cca 能对它跑命令（查用量这些，PROTOCOL 1）。界面上列哪些工具看 listedTools
    var visibleTools: [ToolID] { hello?.enabledTools ?? [.claude] }

    /// 这一版 cca 有没有这个工具（`HelloDoc.supports`；还没读到 hello 时 Claude、Codex 算有）
    func toolSupported(_ t: ToolID) -> Bool { hello?.supports(t) ?? (t == .claude || t == .codex) }

    /// 界面上列出来的工具：总览的组、侧栏和菜单栏的工具切换。这一版 cca 有的都列，启用了没有、装没装命令、有没有账号都一样——Claude、
    /// ChatGPT、Antigravity 一样的地位（没有账号的组和列表就是添加它的地方：加它的第一个账号就启用了它）。3.7.12 及以前只列启用了的，
    /// Claude 组一直排在最前面，没启用的工具在侧栏底下给「启用 X 账号」
    var listedTools: [ToolID] { ToolID.allKnown.filter { toolSupported($0) } }

    /// 工具栏「＋」里列哪几组的「添加 X 账号…」：cca 有的工具都列，启用了没有、装没装命令都不管；第三方 API 一直有
    var addMenuDepartments: [Employee.Department] {
        Employee.Department.allCases.filter { d in d.tool.map { toolSupported($0) } ?? true }
    }

    /// 这个工具有没有桌面 App、第三方 API 账号、App 里显示的用量（cca 给的 features；还没读到 state 时按工具认）
    func features(_ t: ToolID) -> ToolFeatures { toolState(t)?.features ?? .defaults(t) }

    /// 账号页有没有「实际模型」一节（PROTOCOL 2.2 的 `actual_models`）：cca 说这个工具有（只有 Antigravity）、是官方账号，
    /// 这个账号或者这台电脑上无法识别账号的有记录
    func actualModelsShown(_ a: Account) -> Bool {
        !a.isAPI && features(a.tool).actualModels && (a.actualModels != nil || state?.actualModels?.unattributed != nil)
    }

    func toolState(_ t: ToolID) -> ToolState? { state?.tool(t) }

    func accounts(_ t: ToolID) -> [Account] { toolState(t)?.accounts ?? [] }

    func account(_ ref: AccountRef) -> Account? { state?.account(ref) }

    var selectedAccount: Account? { selection?.account.flatMap { account($0) } }

    /// 交接命令的前缀：`_gui state` 给的 cli_prefix，没有就用默认的。
    func prefix(_ t: ToolID) -> [String] { toolState(t)?.cliPrefix ?? t.defaultPrefix }

    func appLabel(_ t: ToolID) -> String {
        nonEmpty(toolState(t)?.appLabel) ?? (t == .codex ? "ChatGPT App" : t == .agy ? "Antigravity App" : "Claude App")
    }

    var routerConfigured: Bool { state?.config?.routerConfigured ?? false }
    var localConfigured: Bool { state?.config?.localConfigured ?? false }

    func liveSlot(for ref: AccountRef) -> LiveSlot? { live?.slot(for: ref) }

    func activity(_ ref: AccountRef) -> Activity? {
        if let p = phoneLogin, p.ref == ref, let step = p.step { return Activity(kind: .iosLogin(step), started: p.started) }
        return activities[ref]
    }

    func isUsageRefreshing(_ ref: AccountRef) -> Bool {
        usageRefreshing.contains(ref.tool) || usageRefreshingKeys.contains(ref)
    }

    /// cca 和 App 的版本号不同（提示“更新并重新打开”）。
    var versionMismatch: Bool {
        guard let v = hello?.ccaVersion, !v.isEmpty else { return false }
        return v != appVersion
    }

    /// 菜单栏图标要不要带标记。
    var needsAttention: Bool {
        if phoneLoginWaiting { return true }
        let now = Date().timeIntervalSince1970
        // 没登录的账号这台电脑上用不了，额度用了多少（Team 里别的设备查到的）不用在这儿提醒
        let usages = visibleTools.flatMap { t in accounts(t).filter { $0.login == .loggedIn }.compactMap { usage(for: $0) } }
        return Attention.needed(sync: state?.routing?.sync, live: live, usages: usages, now: now)
    }

    /// 账号表校验不过的工具（启动会失败：提示在终端里 `cca [codex] edit`）。
    var invalidTables: [(tool: ToolID, issues: [StateIssue])] {
        visibleTools.compactMap { t in
            guard let issues = toolState(t)?.tableInvalid, !issues.isEmpty else { return nil }
            return (t, issues)
        }
    }

    // MARK: 选择

    /// 添加这个组的账号（办公室各组的标题、工具栏的“＋”菜单）。
    func addHandoff(_ d: Employee.Department) -> Handoff { d.addHandoff(prefix: d.tool.map { prefix($0) } ?? []) }

    /// 打开一个账号的页面（办公室的工位、分流图里的账号）：侧栏的工具跟着换过去。
    func show(_ ref: AccountRef) {
        if tool != ref.tool { tool = ref.tool }
        selection = .account(ref)
    }

    /// 办公室：按组排好的工位，每个账号此刻的样子（和账号页那句话用同一份用量、实况）。
    /// filtered：照「按 Team 筛选」只留选中的那个 Team 的账号（总览那一页）；侧栏「总览」那一行的统计（几个要处理）不筛：
    /// 筛选只管列哪些账号，别的账号出了问题照样要看得到
    func office(now: Double, filtered: Bool = true) -> Office {
        let filter = filtered ? activeTeamFilter : .all
        let tools = (state?.tools ?? []).map { t -> ToolState in
            guard filter != .all else { return t }
            var t = t
            t.accounts = t.accounts.filter(filter.includes)
            return t
        }
        return Office.make(tools: tools, listed: listedTools, usage: { self.usage(for: $0) },
                    live: { self.liveSlot(for: $0) }, now: now, elsewhere: { self.elsewhereNames($0, now: now) },
                    arrange: { d, people in self.arrangement.arranged(people, group: d.key, id: \.account.stableID) })
    }

    // MARK: 账号怎么排（拖动、置顶）

    func isOnTop(_ a: Account) -> Bool { arrangement.top.contains(a.stableID) }

    func setOnTop(_ a: Account, _ on: Bool) {
        arrangement.setTop(a.stableID, on)
        saveArrangement()
        writeOrder()
    }

    /// 这个组的全部账号，按用户排的顺序。第三方 API 账号的组是两个工具共用的。
    private func arranged(_ d: Employee.Department) -> [Account] {
        let members: [Account]
        switch d {
        case .claude: members = accounts(.claude).filter { !$0.isAPI }
        case .chatgpt: members = accounts(.codex).filter { !$0.isAPI }
        case .antigravity: members = accounts(.agy).filter { !$0.isAPI }
        case .contractors: members = visibleTools.flatMap { accounts($0) }.filter(\.isAPI)
        }
        return arrangement.arranged(members, group: d.key, id: \.stableID)
    }

    /// 侧栏的分组：这个工具的官方账号（没有账号时这一组也在：标题上有添加按钮），有第三方 API 账号时再加一组。
    func accountGroups(_ t: ToolID) -> [AccountGroup] {
        let official = Employee.Department.official(t)
        var out = [AccountGroup(department: official, accounts: arranged(official))]
        let api = arranged(.contractors).filter { $0.tool == t }
        if !api.isEmpty { out.append(AccountGroup(department: .contractors, accounts: api)) }
        return out
    }

    /// 用量统计页的分组：能查用量的工具的官方账号（Claude 一直有，ChatGPT、Antigravity 在启用了 Codex、agy 时有；Antigravity 的
    /// 每组额度各一行，见 UsageStatsPage），和总览一样按用户排的顺序。第三方 API 账号没有订阅的额度，不在里面。
    func officialGroups() -> [AccountGroup] {
        visibleTools.filter { features($0).usage }.map { Employee.Department.official($0) }
            .map { AccountGroup(department: $0, accounts: arranged($0)) }
    }

    /// 这个工具的账号（官方的在前，各组里按用户排的顺序）：菜单栏面板、第一次选中哪个账号用。
    func arrangedAccounts(_ t: ToolID) -> [Account] { accountGroups(t).flatMap(\.accounts) }

    /// 拖动排序：shown 是这一组现在显示的账号（置顶的在前面）。置顶的只在置顶的里面挪，没置顶的只在没置顶的里面挪，
    /// 拖过界的停在边上；要换区用「置顶」「取消置顶」。
    func moveAccounts(_ d: Employee.Department, shown: [Account], from offsets: IndexSet, to destination: Int) {
        guard let first = offsets.first, shown.indices.contains(first) else { return }
        let onTop = isOnTop(shown[first])
        let zone = shown.filter { isOnTop($0) == onTop }
        let start = onTop ? 0 : shown.count - zone.count
        let from = IndexSet(offsets.map { $0 - start }.filter { zone.indices.contains($0) })
        arrangement.move(group: d.key, full: arranged(d).map(\.stableID), shown: zone.map(\.stableID), from: from,
                         to: min(max(destination - start, 0), zone.count))
        saveArrangement()
        writeOrder()
    }

    /// 总览：把账号拖到另一张卡片上，排到那张卡片的位置。只认同一组、同一区（置顶的 / 没置顶的）里的。
    @discardableResult
    func dropAccount(_ id: String, onto target: Account) -> Bool {
        let d = Employee.department(of: target)
        let list = arranged(d)
        guard let from = list.firstIndex(where: { $0.stableID == id }), let to = list.firstIndex(of: target), from != to,
              isOnTop(list[from]) == isOnTop(target) else { return false }
        moveAccounts(d, shown: list, from: IndexSet(integer: from), to: from < to ? to + 1 : to)
        return true
    }

    private func saveArrangement() {
        guard !isFixtureMode, let d = try? JSONEncoder().encode(arrangement) else { return }
        defaults.set(String(decoding: d, as: UTF8.self), forKey: Prefs.arrangement)
    }

    /// 把现在的顺序写回账号表（终端里的菜单、编号也是这个顺序）。写之前界面先按拖出来的顺序显示，不等 cca；
    /// 写好、读回 state 后账号表就是唯一的依据（在终端里改了顺序，App 也跟着变）。连着拖几次时只有最后一次收尾。
    private func writeOrder() {
        guard let client, phase == .ready, !isFixtureMode, hello?.reorder == 1 else { return }
        orderGeneration += 1
        let generation = orderGeneration
        let plans = visibleTools.compactMap { t -> (ToolID, [String])? in
            let keys = arrangedAccounts(t).map(\.key)
            return keys == accounts(t).map(\.key) ? nil : (t, keys)
        }
        Task { [weak self] in
            var problem: String?
            for (t, keys) in plans {
                let r = await client.execute(.reorder(t, keys: keys), prompter: nil)
                if case .failed(let f) = r.status, f.reason != .cancelled { problem = f.message }
            }
            guard let self, generation == self.orderGeneration else { return }
            if !plans.isEmpty { await self.loadState() }
            guard generation == self.orderGeneration else { return }
            self.arrangement.order = [:]
            self.saveArrangement()
            if let problem { self.showToast("无法把顺序写入账号表：\(problem)", .warning) }
        }
    }

    private func defaultSelection(for t: ToolID) -> SidebarItem? {
        let list = arrangedAccounts(t)
        if let k = defaults.string(forKey: Prefs.selected(t)), list.contains(where: { $0.key == k }) {
            return .account(AccountRef(tool: t, key: k))
        }
        if let last = toolState(t)?.last, list.contains(where: { $0.key == last }) {
            return .account(AccountRef(tool: t, key: last))
        }
        return list.first.map { .account($0.ref) }
    }

    /// state 变了之后：选中的账号不在了就回办公室；第一次加载时打开办公室（首页）。
    private func fixSelection() {
        if !listedTools.contains(tool) { tool = .claude }
        // 还没选过工具（第一次打开）、正列着的这个没有账号、别的有：先列有账号的那个——三种工具一样，不总是 Claude
        if defaults.string(forKey: Prefs.tool) == nil, accounts(tool).isEmpty,
           let t = listedTools.first(where: { !accounts($0).isEmpty }) {
            tool = t
        }
        dropGoneTeams()
        // 换成了没有远程会话的旧版 cca：那一页没了，开着的终端也断开（不然没有入口能断开它）
        if !remoteAvailable, !remoteTerminals.isEmpty { closeAllRemoteTerminals() }
        switch selection {
        case .office?, .usageStats?, .routing?, .clientUpdates?:
            return
        case .costStats?, .costSessions?:
            // 侧栏只在 cca 有折合金额时列这两页：换成了没有它的旧版 cca 就回总览
            if !costAvailable { selection = .office }
        case .remoteSessions?:
            if !remoteAvailable { selection = .office }
        case .sharing?:
            // 侧栏只在几样里有一样时列这一页（下面的账号风控也是）
            if !sharingPageAvailable { selection = .office }
        case .risk?:
            if !riskPageAvailable { selection = .office }
        case .account(let r)?:
            if r.tool == tool, account(r) != nil { return }
            // 正在改名：旧键没了是改名的结果，改名完成后会换成新键（rename）
            if activities[r]?.kind == .rename { return }
            selection = .office
        case nil:
            selection = .office
        }
    }
}
