import Foundation

// PROTOCOL.md 里所有“枚举”字段：按字符串收，不认识的值不报错（isKnown 为 false，界面当“其它”处理）。

protocol KnownValues: OpenEnum {
    static var allKnown: [Self] { get }
}

extension KnownValues {
    var isKnown: Bool { Self.allKnown.contains(self) }
}

/// 工具：Claude（`cca …`）、Codex（`cca codex …`，界面上叫 ChatGPT）和 Antigravity（`cca agy …`，Google 的 agy 命令行）。
struct ToolID: KnownValues, Comparable {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let claude = ToolID(rawValue: "claude")
    static let codex = ToolID(rawValue: "codex")
    static let agy = ToolID(rawValue: "agy")
    static let allKnown: [ToolID] = [.claude, .codex, .agy]

    /// `cca` 后面的命令前缀（`cli_prefix`）：Claude 是空的，其它工具是 [工具名]（Codex 是 ["codex"]，Antigravity 是 ["agy"]）。
    /// 这是唯一写死前缀的地方；`_gui state` 给了 `cli_prefix` 时界面以它为准。
    var defaultPrefix: [String] { self == .claude ? [] : [rawValue] }

    static func < (a: ToolID, b: ToolID) -> Bool {
        let ia = allKnown.firstIndex(of: a) ?? Int.max, ib = allKnown.firstIndex(of: b) ?? Int.max
        return ia != ib ? ia < ib : a.rawValue < b.rawValue
    }
}

struct AccountKind: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let oauth = AccountKind(rawValue: "oauth")
    static let api = AccountKind(rawValue: "api")
    static let allKnown: [AccountKind] = [.oauth, .api]
}

struct LoginState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let loggedIn = LoginState(rawValue: "logged_in")
    static let loggedOut = LoginState(rawValue: "logged_out")
    static let emailMismatch = LoginState(rawValue: "email_mismatch")
    static let api = LoginState(rawValue: "api")
    static let allKnown: [LoginState] = [.loggedIn, .loggedOut, .emailMismatch, .api]
}

/// 套餐档位（`plan_tier`）：cca 按结构化的账号信息算好，App 不从套餐名猜（官方随时改叫法）。
/// `""` = 不知道（没登录、登录的不是这个账号、第三方 API 账号、认不出的新套餐、旧版 cca）。
struct PlanTier: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// Free、Go
    static let entry = PlanTier(rawValue: "entry")
    /// Pro、Plus、Team、Business、Enterprise…
    static let standard = PlanTier(rawValue: "standard")
    /// Max、Pro 100 / 200、Team Premium…
    static let advanced = PlanTier(rawValue: "advanced")
    /// Ultra、Pro 500
    static let premium = PlanTier(rawValue: "premium")
    static let unknown = PlanTier(rawValue: "")
    static let allKnown: [PlanTier] = [.entry, .standard, .advanced, .premium, .unknown]
}

/// 账号专属的浏览器在安装引导的哪一步（`browser.setup.step`，PROTOCOL 2.2）：下载安装、给这个账号启用，都好了；
/// `service`（激活浏览器服务）只有 4.1.0 的几个测试版有，现在下载时顺带开免费版
struct BrowserStep: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let service = BrowserStep(rawValue: "service")
    static let kernel = BrowserStep(rawValue: "kernel")
    static let slot = BrowserStep(rawValue: "slot")
    static let ready = BrowserStep(rawValue: "ready")
    static let allKnown: [BrowserStep] = [.service, .kernel, .slot, .ready]
}

/// 安装引导的下一步做什么（`browser.setup.action`）：照它写按钮的名字，按了都是 `browser setup`。不认识的当作能接着做；`ask` 是这台设备做不了、
/// 要请 Team 的管理员
struct BrowserAction: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 激活、再激活一次：只有 4.1.0 的几个测试版有（`step` 是 `service` 的）
    static let activate = BrowserAction(rawValue: "activate")
    static let renew = BrowserAction(rawValue: "renew")
    static let install = BrowserAction(rawValue: "install")
    static let enable = BrowserAction(rawValue: "enable")
    /// 账号的 Team 还没激活、它不在 Team 里：开免费版，顺带给它启用
    static let enroll = BrowserAction(rawValue: "enroll")
    /// 名额满了、到期了：换一个账号，或者升级、续上
    static let upgrade = BrowserAction(rawValue: "upgrade")
    /// 和授权网关把名单再对一遍
    static let roster = BrowserAction(rawValue: "roster")
    /// 同步 Team 的配置
    static let sync = BrowserAction(rawValue: "sync")
    static let ask = BrowserAction(rawValue: "ask")
    static let allKnown: [BrowserAction] = [.activate, .renew, .install, .enable, .enroll, .upgrade, .roster, .sync, .ask]
}

/// 现在拿哪个浏览器打开这个账号（`browser.kind`，PROTOCOL 2.2）：启用了独立浏览器的是 CCA-Chromium，别的是这台 Mac 上的 Google Chrome
struct BrowserKind: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ccaChromium = BrowserKind(rawValue: "cca-chromium")
    static let systemChrome = BrowserKind(rawValue: "system-chrome")
    static let allKnown: [BrowserKind] = [.ccaChromium, .systemChrome]
}

/// 账号的浏览器和 Team 给它定的配置对得怎样（`browser.config.state`，PROTOCOL 2.2）；不认识的当 `none`
struct BrowserConfigState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// Team 没给它定
    static let none = BrowserConfigState(rawValue: "none")
    /// 还没打开过：第一次打开时用 Team 的
    static let first = BrowserConfigState(rawValue: "first")
    /// 用的就是 Team 的这一版
    static let synced = BrowserConfigState(rawValue: "synced")
    /// Team 换了新的一版，下次打开时换上
    static let pending = BrowserConfigState(rawValue: "pending")
    /// 用的是这台 Mac 自己的，和 Team 的不一样
    static let differs = BrowserConfigState(rawValue: "differs")
    static let allKnown: [BrowserConfigState] = [.none, .first, .synced, .pending, .differs]
}

/// `can_why` 的原因码。
struct CanWhy: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let apiAccount = CanWhy(rawValue: "api_account")
    static let appMissing = CanWhy(rawValue: "app_missing")
    static let noChrome = CanWhy(rawValue: "no_chrome")
    static let notLoggedIn = CanWhy(rawValue: "not_logged_in")
    static let toolMissing = CanWhy(rawValue: "tool_missing")
    /// 这种账号没有这个功能（4.0.21 及以前的 cca 拿它说 Gemini 账号打不开 Antigravity App；3.6.10 及以前的也拿它说 Antigravity 的用量 App 里拿不到）
    static let unsupported = CanWhy(rawValue: "unsupported")
    /// 模型检测（`can_why.fingerprint`，cca 4.0.25 起）：Team 给的账号，这台电脑是那个 Team 的成员：只在 Team 的管理员设备上检测
    static let teamAdmin = CanWhy(rawValue: "team_admin")
    static let allKnown: [CanWhy] = [.apiAccount, .appMissing, .noChrome, .notLoggedIn, .toolMissing, .unsupported, .teamAdmin]
}

/// 顶层 `errors[]`：config_unreadable / table_unreadable / account_unreadable（某个账号的登录状态文件读不了，
/// 这个账号当作没登录）；`tools[].errors[]`：table_invalid。
struct StateErrorCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let configUnreadable = StateErrorCode(rawValue: "config_unreadable")
    static let tableUnreadable = StateErrorCode(rawValue: "table_unreadable")
    static let accountUnreadable = StateErrorCode(rawValue: "account_unreadable")
    static let tableInvalid = StateErrorCode(rawValue: "table_invalid")
    static let allKnown: [StateErrorCode] = [.configUnreadable, .tableUnreadable, .accountUnreadable, .tableInvalid]
}

/// `notices[].code`（PROTOCOL 2.2）：对账时要做的改动，多半是照 Team 给这台设备的配置（名字里的 `policy` 是以前维护者的映射留下的叫法）；
/// `nodes_pruned` 是没有路由器的设备上去掉可选节点里没有定义、也没有账号在用的（3.8.8 起）。`team_parked`、`team_busy`（Team 不再分配的账号移出账号列表、
/// 还有命令行会话在运行的先不移）以前的 cca 就有，App 3.8.8 起才认得（以前显示笼统的一句）。`team_dropped`（Team 不再分配、这台设备本来就有的账号：
/// 暂时留在账号列表中、等你定删除还是保留）、`team_sorted`（Team 分配的账号照 Team 的列表重新排了先后）是 3.9.6 起的
struct NoticeCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let policyAdded = NoticeCode(rawValue: "policy_added")
    static let policyAlias = NoticeCode(rawValue: "policy_alias")
    static let policyPinned = NoticeCode(rawValue: "policy_pinned")
    static let nodesFilled = NoticeCode(rawValue: "nodes_filled")
    static let nodesPruned = NoticeCode(rawValue: "nodes_pruned")
    static let teamParked = NoticeCode(rawValue: "team_parked")
    static let teamBusy = NoticeCode(rawValue: "team_busy")
    static let teamDropped = NoticeCode(rawValue: "team_dropped")
    static let teamSorted = NoticeCode(rawValue: "team_sorted")
    static let allKnown: [NoticeCode] = [.policyAdded, .policyAlias, .policyPinned, .nodesFilled, .nodesPruned, .teamParked, .teamBusy,
                                         .teamDropped, .teamSorted]
}

struct RoutePref: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let auto = RoutePref(rawValue: "auto")
    static let router = RoutePref(rawValue: "router")
    static let local = RoutePref(rawValue: "local")
    static let allKnown: [RoutePref] = [.auto, .router, .local]
}

/// 走哪边：`router` | `local`；live 的 `route` 还有 `none`（哪边都没配置）；health / result 的 `route` 还有
/// `direct`（直连的第三方 API 账号，不经端口）。
struct Route: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let router = Route(rawValue: "router")
    static let local = Route(rawValue: "local")
    static let none = Route(rawValue: "none")
    static let direct = Route(rawValue: "direct")
    static let allKnown: [Route] = [.router, .local, .none, .direct]
}

/// `routing.sync` / `routing.local_sync`。
struct SyncState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ok = SyncState(rawValue: "ok")
    static let pending = SyncState(rawValue: "pending")
    static let notApplicable = SyncState(rawValue: "n/a")
    static let allKnown: [SyncState] = [.ok, .pending, .notApplicable]
}

struct LocalClient: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 内置代理：cca 托管的 mihomo 内核（macOS 26+ 在 App 里，以下在后台；PROTOCOL 7）
    static let builtin = LocalClient(rawValue: "builtin")
    static let unset = LocalClient(rawValue: "")
    static let allKnown: [LocalClient] = [.builtin, .unset]
}

/// 本机 UDP 走节点的状态（`config.local.udp.state`，PROTOCOL 2.2、7.1）：cca 判断，App 只照着显示。
struct LocalUDPState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 没开（本机客户端不是内置代理时也是它）
    static let off = LocalUDPState(rawValue: "off")
    /// 装着的就是设的这一份
    static let ok = LocalUDPState(rawValue: "ok")
    /// 装着的配置旧了（节点的定义变了、cca 更新了）：再打开一次，要输管理员密码
    static let stale = LocalUDPState(rawValue: "stale")
    /// 设了，系统服务却不在了
    static let missing = LocalUDPState(rawValue: "missing")
    /// 内置代理里已经没有这个节点转发 UDP 的定义
    static let undefined = LocalUDPState(rawValue: "undefined")
    static let allKnown: [LocalUDPState] = [.off, .ok, .stale, .missing, .undefined]
}

struct Backend: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let openClash = Backend(rawValue: "OpenClash")
    static let shellCrash = Backend(rawValue: "ShellCrash")
    static let allKnown: [Backend] = [.openClash, .shellCrash]
}

struct LiveErrorCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let unreachable = LiveErrorCode(rawValue: "unreachable")
    static let statusFailed = LiveErrorCode(rawValue: "status_failed")
    static let notConfigured = LiveErrorCode(rawValue: "not_configured")
    static let notRunning = LiveErrorCode(rawValue: "not_running")
    static let allKnown: [LiveErrorCode] = [.unreachable, .statusFailed, .notConfigured, .notRunning]
}

struct SlotState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ok = SlotState(rawValue: "ok")
    static let drift = SlotState(rawValue: "drift")
    static let closed = SlotState(rawValue: "closed")
    static let unknown = SlotState(rawValue: "unknown")
    static let empty = SlotState(rawValue: "empty")
    static let allKnown: [SlotState] = [.ok, .drift, .closed, .unknown, .empty]
}

struct UsageSource: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let live = UsageSource(rawValue: "live")
    static let cache = UsageSource(rawValue: "cache")
    static let none = UsageSource(rawValue: "none")
    static let allKnown: [UsageSource] = [.live, .cache, .none]
}

struct UsageErrorCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let login = UsageErrorCode(rawValue: "login")
    static let mismatch = UsageErrorCode(rawValue: "mismatch")
    static let route = UsageErrorCode(rawValue: "route")
    static let port = UsageErrorCode(rawValue: "port")
    static let region = UsageErrorCode(rawValue: "region")
    static let trace = UsageErrorCode(rawValue: "trace")
    static let unsupported = UsageErrorCode(rawValue: "unsupported")
    static let timeout = UsageErrorCode(rawValue: "timeout")
    static let nolimits = UsageErrorCode(rawValue: "nolimits")
    /// 登录凭证失效了（改过密码、在别处退出过）：本地看着还登录着，要重新登录
    static let auth = UsageErrorCode(rawValue: "auth")
    static let error = UsageErrorCode(rawValue: "error")
    /// 没装这个工具的命令：自己查不了，有的话是 Team 里别的设备查到、同步过来的
    static let noclient = UsageErrorCode(rawValue: "noclient")
    static let allKnown: [UsageErrorCode] = [.login, .mismatch, .route, .port, .region, .trace, .unsupported, .timeout, .nolimits, .auth, .error, .noclient]
}

struct HealthSource: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let launch = HealthSource(rawValue: "launch")
    static let check = HealthSource(rawValue: "check")
    static let allKnown: [HealthSource] = [.launch, .check]
}

struct HealthKind: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let exit = HealthKind(rawValue: "exit")
    static let api = HealthKind(rawValue: "api")
    static let allKnown: [HealthKind] = [.exit, .api]
}

/// 账号的浏览器、App 的时区和语言跟出口对不对得上（账号的 `exit_match.result`，PROTOCOL 2.2）。
struct ExitMatchResult: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ok = ExitMatchResult(rawValue: "ok")
    /// 对不上：打开浏览器、App 以前 cca 会先问
    static let mismatch = ExitMatchResult(rawValue: "mismatch")
    /// 有没比成的（没拿到出口所在地的时区、不知道那里用什么语言）
    static let unknown = ExitMatchResult(rawValue: "unknown")
    static let allKnown: [ExitMatchResult] = [.ok, .mismatch, .unknown]
}

struct HealthResult: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ok = HealthResult(rawValue: "ok")
    static let lowPurity = HealthResult(rawValue: "low_purity")
    static let restricted = HealthResult(rawValue: "restricted")
    static let noExit = HealthResult(rawValue: "no_exit")
    static let noScore = HealthResult(rawValue: "no_score")
    static let portClosed = HealthResult(rawValue: "port_closed")
    static let apiOk = HealthResult(rawValue: "api_ok")
    static let apiUnreachable = HealthResult(rawValue: "api_unreachable")
    static let allKnown: [HealthResult] = [.ok, .lowPurity, .restricted, .noExit, .noScore, .portClosed, .apiOk, .apiUnreachable]
}

/// 泄露检测：`dns` 有 ok / leak / failed，`webrtc` 还有 note（STUN 看到的地址和出口不同，但不是中国大陆的：只作提醒）。
struct LeakState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let ok = LeakState(rawValue: "ok")
    static let leak = LeakState(rawValue: "leak")
    static let note = LeakState(rawValue: "note")
    static let failed = LeakState(rawValue: "failed")
    static let allKnown: [LeakState] = [.ok, .leak, .note, .failed]
}

// MARK: 事件（PROTOCOL 4）

struct EventType: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let step = EventType(rawValue: "step")
    static let consent = EventType(rawValue: "consent")
    static let terminal = EventType(rawValue: "terminal")
    static let fail = EventType(rawValue: "fail")
    static let result = EventType(rawValue: "result")
    static let ask = EventType(rawValue: "ask")
    static let screen = EventType(rawValue: "screen")
    static let allKnown: [EventType] = [.step, .consent, .terminal, .fail, .result, .ask, .screen]
}

struct StepCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let sync = StepCode(rawValue: "sync")
    static let preflight = StepCode(rawValue: "preflight")
    static let prepare = StepCode(rawValue: "prepare")
    static let open = StepCode(rawValue: "open")
    static let allKnown: [StepCode] = [.sync, .preflight, .prepare, .open]
}

struct ResultCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let opened = ResultCode(rawValue: "opened")
    static let activated = ResultCode(rawValue: "activated")
    /// 提问会话做完了（PROTOCOL 4.6）。
    static let added = ResultCode(rawValue: "added")
    static let keySaved = ResultCode(rawValue: "key_saved")
    static let removed = ResultCode(rawValue: "removed")
    /// 账号表保存了（`cca [codex] edit` 的表单）。
    static let saved = ResultCode(rawValue: "saved")
    static let routerReady = ResultCode(rawValue: "router_ready")
    static let localReady = ResultCode(rawValue: "local_ready")
    /// 删掉了官方账号记下的 API key（`cca [codex] key 账号 --forget`；本来就没有时也是它）。
    static let keyForgotten = ResultCode(rawValue: "key_forgotten")
    /// 邮箱助手配好了（`cca mail setup [--account]`，PROTOCOL 4.11）。
    static let mailReady = ResultCode(rawValue: "mail_ready")
    /// 移除了邮箱助手的设置（`cca mail forget`）。
    static let mailForgotten = ResultCode(rawValue: "mail_forgotten")
    /// iOS 远程设备登录配置、测试、移除与登录完成（`cca [codex|agy] ios …`、`login --ios`，PROTOCOL 4.15）。
    static let iosReady = ResultCode(rawValue: "ios_ready")
    static let iosForgotten = ResultCode(rawValue: "ios_forgotten")
    static let iosTested = ResultCode(rawValue: "ios_tested")
    static let iosLoggedIn = ResultCode(rawValue: "ios_logged_in")
    /// 本机 UDP 走节点：打开、换节点、关掉、删掉系统服务（`cca local udp …`，PROTOCOL 7.1）。
    static let localUDP = ResultCode(rawValue: "local_udp")
    /// 配置向导走完了（`cca _onboard`，PROTOCOL 4.6）：中途的 `added`、`router_ready` 等被它盖掉。
    static let onboarded = ResultCode(rawValue: "onboarded")
    /// 远程会话（PROTOCOL 9.2）：和另一台机器配好了（`cca remote pair` / `join`）。
    static let remotePaired = ResultCode(rawValue: "remote_paired")
    /// 远程会话：开关、对方能做什么、取消配对改好了（`cca remote on|off|allow|unpair`）。
    static let remoteUpdated = ResultCode(rawValue: "remote_updated")
    /// Team（`cca team join` / `leave` / `revoke`；PROTOCOL 4.14）
    static let teamJoined = ResultCode(rawValue: "team_joined")
    static let teamLeft = ResultCode(rawValue: "team_left")
    static let teamRevoked = ResultCode(rawValue: "team_revoked")
    /// 授予、收回了一台设备的管理员身份（`cca team admin add` / `remove`，cca 3.6.15 起）
    static let teamAdminAdded = ResultCode(rawValue: "team_admin_added")
    static let teamAdminRemoved = ResultCode(rawValue: "team_admin_removed")
    /// 新建了一个 Team（还没接上同步服务器）；部署好了、更新了它的同步服务器（PROTOCOL 4.14）
    static let teamCreated = ResultCode(rawValue: "team_created")
    static let teamDeployed = ResultCode(rawValue: "team_deployed")
    /// 导出了 Team 的配置；照文件换好了（和现在的一样时也是它）（`cca team export` / `import`，PROTOCOL 4.14）
    static let teamExported = ResultCode(rawValue: "team_exported")
    static let teamImported = ResultCode(rawValue: "team_imported")
    /// 给 Team 的一个 Claude 账号设好了、不再给收登录邮件的 Gmail（`cca team mail <Team> <账号> [off]`，cca 3.8.0 起，PROTOCOL 4.14）
    static let teamMail = ResultCode(rawValue: "team_mail")
    /// 给 Team 的一个 ChatGPT、Antigravity 账号设好了、不再给登录密码（`cca team password <Team> <工具:邮箱> [off]`，cca 3.8.9 起，PROTOCOL 4.14）
    static let teamPassword = ResultCode(rawValue: "team_password")
    /// Team 的「登录用的 iPhone」改好了：给一个账号指定、不再指定，怎么连那些手机，默认走不走手机（`cca team ios <Team> …`，cca 4.1.11 起，PROTOCOL 4.14）
    static let teamIOS = ResultCode(rawValue: "team_ios")
    /// Team 的入口（`cca team entry <Team> add` 和 `attach` / `rm` / `use`，PROTOCOL 4.14「入口」）：加好了（再装一次也是它）、去掉了、
    /// 这台设备手动加上了入口的地址
    static let teamEntryAdded = ResultCode(rawValue: "team_entry_added")
    static let teamEntryRemoved = ResultCode(rawValue: "team_entry_removed")
    static let teamEntryUsed = ResultCode(rawValue: "team_entry_used")
    /// Team 的浏览器服务（PROTOCOL 4.14）：激活了、换了一档（`cca team activate`）；启用、移出、换了账号（`cca team browser-profile`）；
    /// 给一个账号定好了浏览器配置（`cca team browser-config`）
    static let teamActivated = ResultCode(rawValue: "team_activated")
    static let teamBrowserProfile = ResultCode(rawValue: "team_browser_profile")
    static let teamBrowserConfig = ResultCode(rawValue: "team_browser_config")
    /// 恢复默认别名（`cca [codex|agy] rename KEY --team`、`cca team reset-aliases`，cca 3.8.6 起，PROTOCOL 4.4、4.14）：改好了（本来就是时也是它）；
    /// 一个账号的带着新的键
    static let aliasReset = ResultCode(rawValue: "alias_reset")
    /// Team 不再分配、这台设备本来就有的账号删除了、保留了（`cca team dropped delete|keep`，3.9.17 及以前的 App 还会请 `park`：移出账号列表了；cca 3.9.6 起，PROTOCOL 4.14）
    static let teamDropped = ResultCode(rawValue: "team_dropped")
    /// `cca cost hook on|off`：加上、去掉了 Claude App 里的会话记下账号的 hook（本来就是这样时也是它）。
    static let costHook = ResultCode(rawValue: "cost_hook")
    /// `cca cost line on|off`：状态栏里的本次金额改好了（本来就是这样时也是它；PROTOCOL 3.5）。
    static let costLine = ResultCode(rawValue: "cost_line")
    /// `cca cost review 模型`：换好了 Codex 的自动审查按哪个模型折算（本来就是它时也是它；PROTOCOL 3.5）。
    static let costReview = ResultCode(rawValue: "cost_review")
    /// `cca [codex|agy] fingerprint threshold 百分比`（cca 3.9.20 起）：改好了这种工具的模型检测的阈值（本来就是它时也是它；PROTOCOL 3.6）。
    static let fpThreshold = ResultCode(rawValue: "fp_threshold")
    /// `cca session-limits 项 数`（cca 4.0.22 起）：改好了官方账号的会话限制（本来就是它时也是它；PROTOCOL 2.2）。
    static let sessionLimits = ResultCode(rawValue: "session_limits")
    /// `cca reviewer 工具:账号|off`：换好了并行评审的账号、关掉了（本来就是这样时也是它；PROTOCOL 2.2）。
    static let reviewer = ResultCode(rawValue: "reviewer")
    /// `cca relay use|speedtest|ip`：换好了中转、优选 IP，内核已经照它连（内核没在运行时是记下了，起来就照它；PROTOCOL 2.5）。
    static let relay = ResultCode(rawValue: "relay")
    /// `cca [codex|agy] tz KEY on|off`（cca 3.9.3 起）：这个账号的「时区跟出口」改好了（本来就是这样时也是它）；之后打开的浏览器和 App 才照它
    static let exitTz = ResultCode(rawValue: "exit_tz")
    /// `cca update private|public`（cca 3.8.13 起，PROTOCOL 5）：换成私有版、换回公开版、更新到最新的私有版、换好了 / 删掉了令牌；
    /// cca 换了版本的接着照 5 换上同版本的 App
    static let edition = ResultCode(rawValue: "edition")
    /// `cca swarm stop|clean`：结束了协作（或者一个队员）、清好了它留下的 worktree（PROTOCOL 9.6；`message` 说清了什么、留着什么）
    static let swarmUpdated = ResultCode(rawValue: "swarm_updated")
    /// `cca schedule add|edit|on|off|rm|run|merge|drop` 做完了（PROTOCOL 9.8；`message` 是给人看的那句话）
    static let scheduleUpdated = ResultCode(rawValue: "schedule_updated")
    /// `cca [codex|agy] browser backup|restore|export|import`（cca 4.0.27 起，PROTOCOL 4.4b）：备份好了、换成了一份备份、导出好了、导入好了这个账号浏览器的资料
    static let browserBackup = ResultCode(rawValue: "browser_backup")
    static let browserRestore = ResultCode(rawValue: "browser_restore")
    static let browserExport = ResultCode(rawValue: "browser_export")
    static let browserImport = ResultCode(rawValue: "browser_import")
    static let browserPush = ResultCode(rawValue: "browser_push")
    static let browserPull = ResultCode(rawValue: "browser_pull")
    static let browserKernel = ResultCode(rawValue: "browser_kernel")
    /// 安装引导走完了，专属的浏览器打得开了（`cca [codex|agy] browser setup KEY`）；换好了浏览器的配置（`browser config team|own|set KEY`）
    static let browserSetup = ResultCode(rawValue: "browser_setup")
    static let browserConfig = ResultCode(rawValue: "browser_config")
    /// 所有账号一起的（cca 4.1.1 起）：用过浏览器的都备份、和云端同步了一遍（`cca browser backup --all`）；开了、关了自动同步（`cca [codex|agy] browser sync on|off KEY`，
    /// `cca browser sync on|off --all`）
    static let browserBackupAll = ResultCode(rawValue: "browser_backup_all")
    static let browserSync = ResultCode(rawValue: "browser_sync")
    /// 「全部同步」：存得了云端的账号现在就和云端同步了一遍（`cca browser sync now --all`，cca 4.1.2 起）
    static let browserSyncNow = ResultCode(rawValue: "browser_sync_now")
    /// `cca [codex|agy] risk set|unmute|banned|unban|mark`（PROTOCOL 2.2、4.1）
    static let riskSettings = ResultCode(rawValue: "risk_settings")
    static let riskUnmute = ResultCode(rawValue: "risk_unmute")
    static let riskBanned = ResultCode(rawValue: "risk_banned")
    static let riskUnban = ResultCode(rawValue: "risk_unban")
    /// `cca risk mark`：标好了（清掉了）一个 Claude 账号的套餐、来源
    static let riskMark = ResultCode(rawValue: "risk_mark")
    static let allKnown: [ResultCode] = [.opened, .activated, .added, .keySaved, .removed, .saved, .routerReady, .localReady, .keyForgotten,
                                         .mailReady, .mailForgotten, .iosReady, .iosForgotten, .iosTested, .iosLoggedIn, .localUDP, .onboarded, .remotePaired, .remoteUpdated,
                                         .teamJoined, .teamLeft, .teamRevoked, .teamAdminAdded, .teamAdminRemoved, .teamCreated, .teamDeployed,
                                         .teamExported, .teamImported, .teamMail, .teamPassword, .teamIOS, .teamEntryAdded, .teamEntryRemoved, .teamEntryUsed,
                                         .teamActivated, .teamBrowserProfile, .teamBrowserConfig,
                                         .aliasReset, .teamDropped, .costHook, .costLine,
                                         .costReview, .fpThreshold, .sessionLimits, .reviewer, .relay, .edition, .exitTz, .swarmUpdated, .scheduleUpdated,
                                         .browserBackup, .browserRestore, .browserExport, .browserImport, .browserPush, .browserPull, .browserKernel,
                                         .browserSetup, .browserConfig, .browserBackupAll, .browserSync, .browserSyncNow,
                                         .riskSettings, .riskUnmute, .riskBanned, .riskUnban, .riskMark]
}

struct FailCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let error = FailCode(rawValue: "error")
    static let appMissing = FailCode(rawValue: "app_missing")
    static let apiAccount = FailCode(rawValue: "api_account")
    static let toolMissing = FailCode(rawValue: "tool_missing")
    static let tableInvalid = FailCode(rawValue: "table_invalid")
    static let syncFailed = FailCode(rawValue: "sync_failed")
    static let noRouter = FailCode(rawValue: "no_router")
    static let portClosed = FailCode(rawValue: "port_closed")
    static let localUnavailable = FailCode(rawValue: "local_unavailable")
    /// 在外面时本机 Clash 里没有这个节点。
    static let nodeMissing = FailCode(rawValue: "node_missing")
    static let settingsConflict = FailCode(rawValue: "settings_conflict")
    static let regionRestricted = FailCode(rawValue: "region_restricted")
    static let noExitIP = FailCode(rawValue: "no_exit_ip")
    static let lowPurity = FailCode(rawValue: "low_purity")
    static let notLoggedIn = FailCode(rawValue: "not_logged_in")
    static let loginMismatch = FailCode(rawValue: "login_mismatch")
    static let apiUnreachable = FailCode(rawValue: "api_unreachable")
    static let openFailed = FailCode(rawValue: "open_failed")
    /// 账号的浏览器、App 的时区或者语言和出口对不上，没同意打开（cca 4.1.0 起，PROTOCOL 4.2）
    static let exitMismatch = FailCode(rawValue: "exit_mismatch")
    static let noChrome = FailCode(rawValue: "no_chrome")
    static let invalidURL = FailCode(rawValue: "invalid_url")
    static let loginUnsupported = FailCode(rawValue: "login_unsupported")
    static let appProfileUnsupported = FailCode(rawValue: "app_profile_unsupported")
    /// 改别名（`cca rename`）：新别名不合规、和别的账号重了、第三方 API 账号不能去掉别名、键里没有邮箱的官方账号不能改。
    static let aliasInvalid = FailCode(rawValue: "alias_invalid")
    /// 改别名时找不到这个账号。
    static let accountMissing = FailCode(rawValue: "account_missing")
    /// 改别名（`cca rename`）：这个账号的别名是 Team 给的，管理员锁定了别名；恢复默认别名：先加入的 Team 锁定了别名，只能用它给的。
    static let aliasLocked = FailCode(rawValue: "alias_locked")
    /// 恢复默认别名（cca 3.8.6 起）：没有 Team 给这个账号别名、写的 Team 没给它别名、没有这个 Team。
    static let aliasNoTeam = FailCode(rawValue: "alias_no_team")
    /// 重置额度：没有能用的重置机会了。
    static let noResetCredit = FailCode(rawValue: "no_reset_credit")
    /// 重置额度：这个版本的 codex 不支持（升级后再试）。
    static let resetUnsupported = FailCode(rawValue: "reset_unsupported")
    /// 提问会话被取消了（App 关掉了答案管道）。
    static let cancelled = FailCode(rawValue: "cancelled")
    /// 删除账号：它的桌面 App 还开着。
    static let appRunning = FailCode(rawValue: "app_running")
    /// 设备统计（PROTOCOL 3.4）：服务器那边没成（连不上、不认这台 Mac、证书指纹对不上……，message 是原因）/ 这台 Mac 用不了
    static let devicesUnavailable = FailCode(rawValue: "devices_unavailable")
    static let devicesOff = FailCode(rawValue: "devices_off")
    /// `cca [codex] key 账号 --show`：这个账号还没有存 API key / 钥匙串读不了（锁着、超时）。
    static let keyMissing = FailCode(rawValue: "key_missing")
    static let keychainUnavailable = FailCode(rawValue: "keychain_unavailable")
    /// 这种账号没有这个功能（Antigravity 账号：桌面 App、第三方 API 账号、控制台的账单页、重置次数；旧版 cca 的查用量）。
    static let unsupported = FailCode(rawValue: "unsupported")
    /// 统计折合金额（`cca cost sync --json`，PROTOCOL 3.5）：没统计成（message 是原因）/ 用不了（关掉了、没有 Claude、Codex、Antigravity 的账号）。
    static let costUnavailable = FailCode(rawValue: "cost_unavailable")
    static let costOff = FailCode(rawValue: "cost_off")
    /// 邮箱助手：连不上 Gmail（网络 / 代理 / 证书 / 认证，`cca mail setup`，PROTOCOL 4.11）。
    static let mailConnect = FailCode(rawValue: "mail_connect")
    /// 邮箱助手（`cca mail trust-forwarder`，cca 3.7.11 起）：这个账号是 Team 给的，信任哪些转发中转照 Team 的配置，这台设备上登记不了
    static let mailTeam = FailCode(rawValue: "mail_team")
    /// 换自定义代理（`cca [codex|agy] node use`）：Team 的配置固定了这个账号的节点。
    static let nodePinned = FailCode(rawValue: "node_pinned")
    /// Team 的部署（`cca team deploy`，PROTOCOL 4.14）：App 里问 SSH 密码，错了三次（3.5.3 以前自己的同步服务器的那些 `hub_` 开头的码都没有了；
    /// Team 的命令没成是 `team_` 开头的，App 照 message 说）
    static let hubSSH = FailCode(rawValue: "hub_ssh")
    /// Team 的部署装好了、接上了，但地址是内网的：别的网络里的设备连不上（提醒，退出码 0；message 说怎么换成公网地址）
    static let teamLan = FailCode(rawValue: "team_lan")
    /// Team 的入口（PROTOCOL 4.14「入口」；都是提醒，退出码 0）：装好了、登记了，但这台设备经它连到的不是这个 Team 的服务器（证书对不上）；
    /// 换了服务器以后还有入口指着原来那台（message 说怎么让它改过来）
    static let teamEntryReach = FailCode(rawValue: "team_entry_reach")
    static let teamEntriesStale = FailCode(rawValue: "team_entries_stale")
    /// 私有版（cca 3.8.13 起）：还没有私有仓库的 GitHub 令牌、GitHub 不认它、看不到私有仓库、读不了钥匙串里的令牌；补救是重新输入令牌
    static let updateToken = FailCode(rawValue: "update_token")
    /// 模型检测（PROTOCOL 3.6）：下载不了参考数据（lm-detector 的参考库）
    static let fpData = FailCode(rawValue: "fp_data")
    /// 模型检测：2 小时内检测过（主动检测）/ 这半天自动检测过；message 说上次在哪台设备上、几点以后可以再检测
    static let fpRecent = FailCode(rawValue: "fp_recent")
    /// 模型检测：这个账号正在检测（这台电脑上的另一个检测，或者登录了这个账号的别的设备）
    static let fpBusy = FailCode(rawValue: "fp_busy")
    /// 模型检测（cca 4.0.25 起）：Team 给的账号，这台电脑是那个 Team 的成员（只在管理员设备上检测）；message 说是哪个 Team
    static let fpAdmin = FailCode(rawValue: "fp_admin")
    /// 模型检测（cca 4.0.25 起）：连不上这台电脑所在的 Team 的同步服务器，不知道别的设备是不是正在检测（同一个 Team 里一次只有一台设备检测）
    static let fpOffline = FailCode(rawValue: "fp_offline")
    /// 账号浏览器的资料（cca 4.0.27 起，PROTOCOL 4.4b）：它的 Chrome 还开着 / 正在启动、查不了 Chrome 进程 / 资料目录是空的 / 没有这份备份 / 文件已经有了 /
    /// 口令太短 / 口令不对 / 不是 cca 导出的文件 / 更新的 cca 导出的 / 不是这个账号的 / 这台没有这个账号 / 后台的 Chrome 没起来、没读写成；message 是原因
    static let browserOpen = FailCode(rawValue: "browser_open")
    static let browserBusy = FailCode(rawValue: "browser_busy")
    static let browserEmpty = FailCode(rawValue: "browser_empty")
    static let browserNone = FailCode(rawValue: "browser_none")
    static let browserExists = FailCode(rawValue: "browser_exists")
    static let browserShort = FailCode(rawValue: "browser_short")
    static let browserPass = FailCode(rawValue: "browser_pass")
    static let browserForeign = FailCode(rawValue: "browser_foreign")
    static let browserNewer = FailCode(rawValue: "browser_newer")
    static let browserMismatch = FailCode(rawValue: "browser_mismatch")
    static let browserNoAccount = FailCode(rawValue: "browser_no_account")
    static let browserChrome = FailCode(rawValue: "browser_chrome")
    static let browserQuota = FailCode(rawValue: "browser_quota")
    static let browserTeamKey = FailCode(rawValue: "browser_team_key")
    static let browserNoCloud = FailCode(rawValue: "browser_no_cloud")
    static let browserCloud = FailCode(rawValue: "browser_cloud")
    /// 独立浏览器打开以前要的授权没拿到（第一次打开、换了配置以后要连一次授权网关）；message 是原因
    static let browserLicense = FailCode(rawValue: "browser_license")
    /// 专属的浏览器（PROTOCOL 4.4b）：安装引导没走完 / 还没激活浏览器服务 / 没下载成（下次接着下）/ 别处正在下载安装 / 下载的、装着的不对 /
    /// 没有能换的配置；message 是原因
    static let browserSetup = FailCode(rawValue: "browser_setup")
    static let browserServiceOff = FailCode(rawValue: "browser_service_off")
    static let browserDownload = FailCode(rawValue: "browser_download")
    static let browserKernelBusy = FailCode(rawValue: "browser_kernel_busy")
    static let browserKernelBad = FailCode(rawValue: "browser_kernel_bad")
    static let browserConfigNone = FailCode(rawValue: "browser_config_none")
    /// 指定的机型、系统不行（没有这一个，或者这个机型装不上这一版系统；`browser config set`）；message 是原因
    static let browserConfigBad = FailCode(rawValue: "browser_config_bad")
    /// 「全部备份并同步」里有的账号没备份成（别的照样做完了）：message 说做好了几个、哪几个没成、为什么
    static let browserBackupPart = FailCode(rawValue: "browser_backup_part")
    /// 「全部同步」里有的账号没同步成（别的照样做完了，cca 4.1.2 起）：message 说同步好了几个、哪几个没成、为什么
    static let browserSyncPart = FailCode(rawValue: "browser_sync_part")
    /// 代理中转的测速没测成（`cca relay speedtest`，PROTOCOL 2.5）：连接被转到别处（路由器在做透明代理、开着 TUN）、连不上 Cloudflare……；message 是原因，
    /// 优选 IP 照旧
    static let relaySpeed = FailCode(rawValue: "relay_speed")
    /// `cca ios import`（cca 4.1.13 起）：没有哪个 Team 写了怎么连登录用的 iPhone / Team 的设备解析程序这台 Mac 上没有、运行不了；message 是原因
    static let iosNoTeam = FailCode(rawValue: "ios_no_team")
    static let iosProgram = FailCode(rawValue: "ios_program")
    /// 启动前风控强拦或用户拒绝放行（PROTOCOL 4.1、4.2）
    static let riskBurnedExit = FailCode(rawValue: "risk_burned_exit")
    static let riskAccountBanned = FailCode(rawValue: "risk_account_banned")
    static let riskExitCollision = FailCode(rawValue: "risk_exit_collision")
    static let riskCrossDevice = FailCode(rawValue: "risk_cross_device")
    static let riskImpossibleTravel = FailCode(rawValue: "risk_impossible_travel")
    static let riskDeadRepo = FailCode(rawValue: "risk_dead_repo")
    static let riskRepoHandoff = FailCode(rawValue: "risk_repo_handoff")
    static let riskSessionPollution = FailCode(rawValue: "risk_session_pollution")
    static let allKnown: [FailCode] = [.cancelled, .appRunning, .error, .appMissing, .apiAccount, .toolMissing, .tableInvalid, .syncFailed, .noRouter,
                                       .portClosed, .localUnavailable, .nodeMissing, .settingsConflict, .regionRestricted,
                                       .noExitIP, .lowPurity, .notLoggedIn, .loginMismatch, .apiUnreachable, .openFailed, .exitMismatch,
                                       .appProfileUnsupported, .noChrome, .invalidURL, .loginUnsupported,
                                       .aliasInvalid, .accountMissing, .aliasLocked, .aliasNoTeam, .noResetCredit, .resetUnsupported,
                                       .devicesUnavailable, .devicesOff, .keyMissing, .keychainUnavailable, .unsupported,
                                       .costUnavailable, .costOff, .mailConnect, .mailTeam, .nodePinned, .hubSSH, .teamLan, .teamEntryReach, .teamEntriesStale, .updateToken, .fpData, .fpRecent, .fpBusy,
                                       .fpAdmin, .fpOffline, .browserOpen, .browserBusy, .browserEmpty, .browserNone, .browserExists, .browserShort,
                                       .browserPass, .browserForeign, .browserNewer, .browserMismatch, .browserNoAccount, .browserChrome,
                                       .browserQuota, .browserTeamKey, .browserNoCloud, .browserCloud, .browserLicense, .browserSetup, .browserServiceOff, .browserDownload,
                                       .browserKernelBusy, .browserKernelBad, .browserConfigNone, .browserConfigBad, .browserBackupPart, .browserSyncPart, .relaySpeed,
                                       .iosNoTeam, .iosProgram,
                                       .riskBurnedExit, .riskAccountBanned, .riskExitCollision, .riskCrossDevice,
                                       .riskImpossibleTravel, .riskDeadRepo, .riskRepoHandoff, .riskSessionPollution]
}

/// `terminal.code`（`install` 不在其中：`hello.installed == false` 由 App 自己处理）。
struct TerminalCode: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let login = TerminalCode(rawValue: "login")
    static let routerSync = TerminalCode(rawValue: "router_sync")
    static let routerSetup = TerminalCode(rawValue: "router_setup")
    static let localSetup = TerminalCode(rawValue: "local_setup")
    static let apiKey = TerminalCode(rawValue: "api_key")
    /// 账号表有表单改不了的问题（不是 JSON、键写错了）：在终端里编辑。
    static let edit = TerminalCode(rawValue: "edit")
    /// 部署 Team 的同步服务器（`cca team deploy`）：服务器只认密钥，这台 Mac 的私钥有密码、或者要用别的私钥（`argv` 是整条命令，带上 Team、服务器和端口）。
    static let hubDeploy = TerminalCode(rawValue: "hub_deploy")
    /// 账号专属的浏览器还没准备好（`argv` 是 `browser setup 账号`，PROTOCOL 4.4b）：App 直接在提问会话里走安装引导。
    static let browserSetup = TerminalCode(rawValue: "browser_setup")
    static let allKnown: [TerminalCode] = [.login, .routerSync, .routerSetup, .localSetup, .apiKey, .edit, .hubDeploy, .browserSetup]
}

struct ConsentItem: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let routerReload = ConsentItem(rawValue: "router_reload")
    static let routerRestart = ConsentItem(rawValue: "router_restart")
    static let lowPurity = ConsentItem(rawValue: "low_purity")
    static let codexFallbackOff = ConsentItem(rawValue: "codex_fallback_off")
    /// 打开账号的浏览器、桌面 App 以前：它的时区、语言和出口对不上（cca 4.1.0 起；范围是账号目录名和对不上的那几样，默认不打开）。同意的办法不止一种：
    /// 用出口的时区打开、这次照样打开、以后不再问，在 `choices` 里
    static let exitMismatch = ConsentItem(rawValue: "exit_mismatch")
    static let builtinCore = ConsentItem(rawValue: "builtin_core")
    /// 重置额度会用掉一次重置机会（范围是账号目录名，默认不同意）。
    static let resetCredit = ConsentItem(rawValue: "reset_credit")
    /// 删掉官方账号记下的 API key（范围是账号目录名，默认不同意）。
    static let keyForget = ConsentItem(rawValue: "key_forget")
    /// `cca team reset-aliases` 不能交互时（手机上的远程管理）：把列出来的账号的别名改回 Team 给的（范围是那张单子的编号，默认同意；App 走提问会话，
    /// 问的是 alias.reset_all，不会收到它，认得而已）。
    static let aliasReset = ConsentItem(rawValue: "alias_reset")
    /// 辅助安装直连不通：经内置代理的一个节点装 claude / codex / agy 命令（范围是节点名，默认同意；App 平时把 install-cli 交给终端）。
    static let installProxy = ConsentItem(rawValue: "install_proxy")
    /// `cca settings fix`、`cca agy settings fix`：先备份共享的 ~/.claude/settings.json（Antigravity 是 ~/.gemini/antigravity-cli/settings.json），再去掉会盖掉各账号设置的几项（范围是这次要改的摘要，默认同意；App 不运行这条命令）。
    static let settingsFix = ConsentItem(rawValue: "settings_fix")
    /// `cca remote pair`：这台机器显示配对码，输入它的那台机器之后能看和操作这台机器上开着远程会话的会话
    /// （范围为空，默认同意；现在只在终端里问，App 里的入口和远程会话的终端一起做）。
    static let remotePair = ConsentItem(rawValue: "remote_pair")
    /// `cca remote end`：结束一个会话（这台机器上的，或者别的机器上 `can_end` 的），等于关掉它的终端（范围是会话的 id，默认不同意）。
    static let remoteEnd = ConsentItem(rawValue: "remote_end")
    /// `cca remote allow <配对的 id> launch on`：让这台手机能用这台机器上的模板新建会话（远程启动，范围是配对的 id，默认不同意；PROTOCOL 9.4）。
    static let remoteLaunch = ConsentItem(rawValue: "remote_launch")
    /// `cca remote allow <配对的 id> manage on`：让这台手机能在手机上管理这台机器（查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度、
    /// 换代理中转；范围是配对的 id，默认不同意；PROTOCOL 9.2）。
    static let remoteManage = ConsentItem(rawValue: "remote_manage")
    /// `cca remote share … --control`：让 Team 里的设备操作一个会话（范围是会话的 id、设备的编号和 `control`）；`cca remote share … --link`：给 Team 外面的人
    /// 一个只能看的链接（范围是会话的 id 和 `link`）。都默认不同意；给 Team 里的设备只看的不问（PROTOCOL 9.7）。
    static let remoteShare = ConsentItem(rawValue: "remote_share")
    /// `cca team leave`（这台设备是成员）：退出一个 Team（范围是 Team 的编号，默认不同意；PROTOCOL 4.14）。
    static let teamLeave = ConsentItem(rawValue: "team_leave")
    /// `cca team leave`（这台设备是管理员）：这台设备上就没有这个 Team 的根密钥了（范围是 Team 的编号，默认不同意）。
    static let teamDelete = ConsentItem(rawValue: "team_delete")
    /// `cca team dropped delete`（3.9.18 起）：删除 Team 不再分配、这台设备本来就有的账号，和 `cca rm` 一样（范围是账号目录名，几个时照先后用 + 连起来，
    /// 默认不同意）。
    static let droppedDelete = ConsentItem(rawValue: "dropped_delete")
    /// `cca team revoke`：管理员从 Team 里移除一台设备（范围是设备在 Team 里的编号，默认不同意）。
    static let teamRevoke = ConsentItem(rawValue: "team_revoke")
    /// `cca team entry <Team> rm`（只有建 Team 的设备能）：去掉这个 Team 的一个入口（范围是 Team 的编号和入口的主机:端口，默认不同意；
    /// PROTOCOL 4.14「入口」）。
    static let teamEntryRm = ConsentItem(rawValue: "team_entry_rm")
    /// `cca team admin add` / `remove`（cca 3.6.15 起）：授予一台设备管理员身份（它拿到这个 Team 的全部设置）/ 收回（范围是设备编号，默认不同意）。
    static let teamAdminAdd = ConsentItem(rawValue: "team_admin_add")
    static let teamAdminRemove = ConsentItem(rawValue: "team_admin_remove")
    /// `cca team import` / `edit`：照文件整份换掉一个 Team 的配置，再发布（范围是 Team 的编号和文件的摘要：同意以后文件又改过就对不上，cca 重问；
    /// detail 一项一句、提醒在最后，要去掉账号时默认不同意）。
    static let teamConfig = ConsentItem(rawValue: "team_config")
    /// `cca team forwarder` / `import`（cca 3.7.11 起）：这个 Team 给的 Claude 账号在各台设备上信任这些转发中转（不安全，各台设备上关不掉；
    /// 范围是 Team 的编号和新名单的摘要，默认不同意；只在名单变宽时问，import 先问 team_config）。
    static let teamForwarders = ConsentItem(rawValue: "team_forwarders")
    /// `cca ios import`、在 iOS 设备上登录和测试以前（cca 4.1.13 起）：照 Team 写的怎么连手机来。它的设备解析程序是在这台 Mac 上运行的程序，路径是管理员写的，
    /// 默认不同意；只是去掉这台 Mac 上自己配的那几项时默认同意。范围是 Team 的编号和它现在写的、会去掉的那几项的摘要：哪边变了都重新问
    static let iosImport = ConsentItem(rawValue: "ios_import")
    /// `cca team ios --host` / `--from-here` / `--ssh-key`（cca 4.1.19 起）：把连手机接着的那台 Mac 的 SSH 私钥放进 Team 的配置，发给拿到账号的每台设备
    /// （它们都能登录那台 Mac，移除设备收不回来；范围是 Team 的编号和私钥的指纹，默认不同意；还是原来那一把时不问）。
    static let teamIOSKey = ConsentItem(rawValue: "team_ios_key")
    /// `cca cost hook on`：在共享的 ~/.claude/settings.json 里加一条 SessionStart hook，Claude App 里的 Code 会话开始时记下 App 登录的账号
    /// （范围为空，默认同意；PROTOCOL 4.2）。
    static let costHook = ConsentItem(rawValue: "cost_hook")
    /// `cca [codex] swarm @领队 --allow …`：开一次多账号协作，领队用圈定的这些账号开队员（范围是圈定的账号和上限的摘要，默认同意；App 把开协作交给终端，
    /// 在终端里问，认得而已；PROTOCOL 9.6）。
    static let swarm = ConsentItem(rawValue: "swarm")
    /// `cca swarm stop`：结束整个协作或者一个队员，等于关掉它们的终端（范围是协作的编号，一个队员时是「编号:名字」，默认不同意）。
    static let swarmStop = ConsentItem(rawValue: "swarm_stop")
    /// `cca swarm clean`：清掉结束了的协作留下的 worktree 和分支（有没提交的改动、有新提交的留着；范围是协作的编号，默认同意）。
    static let swarmClean = ConsentItem(rawValue: "swarm_clean")
    /// `cca schedule drop`：不要定时任务这一次的改动，删掉它的分支，找不回来（范围是运行的编号，默认不同意）。
    static let scheduleDrop = ConsentItem(rawValue: "schedule_drop")
    /// `cca [codex|agy] browser restore`（cca 4.0.27 起）：用一份备份换掉账号浏览器现在的资料，现在的先自动备份一份（范围是账号目录名和备份的编号，默认同意）。
    static let browserRestore = ConsentItem(rawValue: "browser_restore")
    /// `cca [codex|agy] browser pull`：用 Team 云端加密备份换掉账号浏览器现在的资料，现在的先自动备份一份（范围是账号目录名和云端版本，默认同意）。
    static let browserPull = ConsentItem(rawValue: "browser_pull")
    /// `cca [codex|agy] browser config team|own|set`：账号的浏览器改用 Team 定的配置、换回这台 Mac 自己原来的、换成指定的机型和系统（范围是账号目录名和换成哪一份，默认同意）。
    static let browserConfig = ConsentItem(rawValue: "browser_config")
    /// 启动前发现账号有风险，先问（带 `choices`：这次照样启动、这个项目以后不再问、复制一份再继续……，默认不启动；PROTOCOL 4.2）
    static let riskConflict = ConsentItem(rawValue: "risk_conflict")
    static let allKnown: [ConsentItem] = [.routerReload, .routerRestart, .lowPurity, .exitMismatch, .codexFallbackOff, .builtinCore,
                                          .resetCredit, .aliasReset, .keyForget, .installProxy, .settingsFix, .remotePair, .remoteEnd, .remoteLaunch,
                                          .remoteManage, .remoteShare, .teamLeave, .teamDelete, .teamRevoke, .teamEntryRm, .teamAdminAdd, .teamAdminRemove, .teamConfig, .teamForwarders, .iosImport, .teamIOSKey, .costHook,
                                          .droppedDelete, .swarm, .swarmStop, .swarmClean, .scheduleDrop, .browserRestore, .browserPull, .browserConfig, .riskConflict]
}

/// `api_key.source`：key 在哪——钥匙串里（`keychain`）、账号表的 key 字段里（`table`，明文），没存是空的。
struct APIKeySource: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let keychain = APIKeySource(rawValue: "keychain")
    static let table = APIKeySource(rawValue: "table")
    static let none = APIKeySource(rawValue: "")
    static let allKnown: [APIKeySource] = [.keychain, .table, .none]
}

/// 重置额度的结果（PROTOCOL 4.5）：重置了 / 这一次早就重置过了 / 用量还不需要重置（没扣次数）/ 没有能用的重置机会。
struct ResetOutcome: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let reset = ResetOutcome(rawValue: "reset")
    static let alreadyRedeemed = ResetOutcome(rawValue: "already_redeemed")
    static let nothingToReset = ResetOutcome(rawValue: "nothing_to_reset")
    static let noCredit = ResetOutcome(rawValue: "no_credit")
    static let allKnown: [ResetOutcome] = [.reset, .alreadyRedeemed, .nothingToReset, .noCredit]
}

/// 检查更新跟着哪种版本（PROTOCOL 5.1）：`stable`（正式版只看正式版）| `beta`（测试版也看更新的测试版）。
struct UpdateChannel: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let stable = UpdateChannel(rawValue: "stable")
    static let beta = UpdateChannel(rawValue: "beta")
    static let allKnown: [UpdateChannel] = [.stable, .beta]
}

/// 检查更新的版本从哪来（PROTOCOL 5.1）：`releases`（GitHub 的发布列表，有更新说明）| `latest`（列表拿不到时退回 releases/latest：
/// 只看得到正式版、没有更新说明）。
struct UpdateSource: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let releases = UpdateSource(rawValue: "releases")
    static let latest = UpdateSource(rawValue: "latest")
    static let allKnown: [UpdateSource] = [.releases, .latest]
}

struct Severity: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let warn = Severity(rawValue: "warn")
    static let info = Severity(rawValue: "info")
    static let allKnown: [Severity] = [.warn, .info]
}
