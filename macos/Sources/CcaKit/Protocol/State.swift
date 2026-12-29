import Foundation

/// 一个账号：工具 + 账号表里的键（PROTOCOL 1：两者一起才唯一）。
struct AccountRef: Hashable, Sendable, Decodable, CustomStringConvertible {
    var tool: ToolID
    var key: String

    init(tool: ToolID, key: String) {
        self.tool = tool
        self.key = key
    }

    enum CodingKeys: String, CodingKey { case tool, key }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let tool = c.lossy(ToolID.self, .tool), let key = c.string(.key), !key.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "account ref without tool/key"))
        }
        self.tool = tool
        self.key = key
    }

    var description: String { "\(tool.rawValue):\(key)" }
}

/// `cca _gui state`（PROTOCOL 2.2）。
struct StateDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "state"

    var version: Int?
    var kind: String?
    var generatedAt: Double?
    var ccaVersion: String?
    var errors: [StateIssue]
    var notices: [StateNotice]
    var config: StateConfig?
    var routing: Routing?
    var tools: [ToolState]
    /// 所有账号的折合金额加起来（折合金额页的页头，PROTOCOL 2.2）：关掉了、没有 Claude、Codex、Antigravity 的账号时为 nil，旧版 cca 没有
    var costTotal: CostTotal?
    /// 这台设备上每个会话各花了多少（会话用量；PROTOCOL 2.2 的 `cost_sessions`，最后一条回复新的在前，每种工具最多 100 个）：`cost_total` 是 null 时、旧版 cca 没有时为 nil
    var costSessions: [CostSession]?
    /// 同上，按金额挑、排的（`cost_sessions_by_usd`，2026-12-03 起：近 30 天每种工具金额最多的 100 个，金额多的在前；会话用量页的「按金额」）：
    /// 和 `costSessions` 有重的（同一个会话两边一样）。`cost_total` 是 null 时、旧版 cca 没有时为 nil（页面不给「按金额」）
    var costSessionsByUSD: [CostSession]?
    /// 并行评审评过的会话、各自请过谁（PROTOCOL 2.2 的 `reviews`，最后评的在前，最多 50 个；「会话与评审」页的「评审导图」）：折合金额关着也有，
    /// 没评过是空的；旧版 cca 没有时为 nil（页面不给「评审导图」）
    var reviews: [ReviewedSession]?
    /// 整机风控与多账号关联总览（PROTOCOL 2.2 的 `risk`）：旧版 cca 没有时为 nil
    var risk: StateRisk?
    /// Claude 墓碑：Claude 账号用了多久、哪些被封了（PROTOCOL 2.2 的 `cemetery`）：旧版 cca 没有时为 nil
    var cemetery: StateCemetery?
    /// 触发 SafeGuard 的次数：整机的那几样（PROTOCOL 2.2 的 `safeguard`，各账号的在 `Account.safeguard`）：旧版 cca 没有时为 nil
    var safeguard: StateSafeguard?
    /// 实际模型里无法识别账号的那一份（PROTOCOL 2.2 的 `actual_models`，各账号的在 `Account.actualModels`）：旧版 cca 没有时为 nil
    var actualModels: StateActualModels?

    enum CodingKeys: String, CodingKey {
        case version, kind
        case generatedAt = "generated_at"
        case ccaVersion = "cca_version"
        case errors, notices, config, routing, tools, reviews, risk, cemetery, safeguard
        case actualModels = "actual_models"
        case costTotal = "cost_total"
        case costSessions = "cost_sessions"
        case costSessionsByUSD = "cost_sessions_by_usd"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        generatedAt = c.double(.generatedAt)
        ccaVersion = c.string(.ccaVersion)
        errors = c.lossyArray(StateIssue.self, .errors) ?? []
        notices = c.lossyArray(StateNotice.self, .notices) ?? []
        config = c.lossy(StateConfig.self, .config)
        routing = c.lossy(Routing.self, .routing)
        tools = c.lossyArray(ToolState.self, .tools) ?? []
        costTotal = c.lossy(CostTotal.self, .costTotal)
        costSessions = c.lossyArray(CostSession.self, .costSessions)
        costSessionsByUSD = c.lossyArray(CostSession.self, .costSessionsByUSD)
        reviews = c.lossyArray(ReviewedSession.self, .reviews)
        risk = c.lossy(StateRisk.self, .risk)
        cemetery = c.lossy(StateCemetery.self, .cemetery)
        safeguard = c.lossy(StateSafeguard.self, .safeguard)
        actualModels = c.lossy(StateActualModels.self, .actualModels)
    }

    func tool(_ id: ToolID) -> ToolState? { tools.first { $0.id == id } }

    func account(_ ref: AccountRef) -> Account? { tool(ref.tool)?.accounts.first { $0.key == ref.key } }

    var allAccounts: [Account] { tools.flatMap(\.accounts) }
}

/// `errors[]`（文件读不了）和 `tools[].errors[]`（账号表校验不过）。
struct StateIssue: Decodable, Sendable, Equatable {
    var code: StateErrorCode
    var tool: ToolID?
    var message: String

    enum CodingKeys: String, CodingKey { case code, tool, message }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        code = c.lossy(StateErrorCode.self, .code) ?? StateErrorCode(rawValue: "")
        tool = c.lossy(ToolID.self, .tool)
        message = c.string(.message) ?? ""
    }
}

/// `notices[]`：只读对账时“本来会做”的改动。
struct StateNotice: Decodable, Sendable, Equatable {
    var code: NoticeCode
    var tool: ToolID?
    var key: String?
    var oldKey: String?
    var node: String?
    var oldNode: String?

    enum CodingKeys: String, CodingKey {
        case code, tool, key
        case oldKey = "old_key"
        case node
        case oldNode = "old_node"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        code = c.lossy(NoticeCode.self, .code) ?? NoticeCode(rawValue: "")
        tool = c.lossy(ToolID.self, .tool)
        key = c.string(.key)
        oldKey = c.string(.oldKey)
        node = c.string(.node)
        oldNode = c.string(.oldNode)
    }
}

struct StateConfig: Decodable, Sendable, Equatable {
    var routePref: RoutePref?
    var router: RouterConfig?
    var local: LocalConfig?
    var nodes: [String]
    var minTrust: Double?
    var leakCheck: Bool?
    var update: String?
    /// cca 启动的会话在状态栏里显示不显示本次金额、上下文和额度（`cca cost line`，PROTOCOL 2.2 的 `config.cost_line`；用户自己设置过状态栏的工具不加）；
    /// 旧版 cca 没有这个字段：nil，不给开关
    var costLine: Bool?
    /// Codex 的自动审查按哪个模型的价格折算（`cca cost review`，PROTOCOL 2.2 的 `config.cost_review`）；旧版 cca 没有这个字段：nil，
    /// 不给选择栏
    var costReview: CostReviewSetting?
    /// 模型检测的阈值：三种工具各是多少（`cca [codex|agy] fingerprint threshold`，PROTOCOL 2.2 的 `config.fingerprint_threshold`）；
    /// 旧版 cca 没有这个字段：nil，设置里不给这一节
    var fingerprintThreshold: FingerprintThresholdSetting?
    /// 官方账号的会话限制：每一项现在的、默认的、能选的（`cca session-limits`，PROTOCOL 2.2 的 `config.session_limits`，cca 4.0.22 起）；
    /// 旧版 cca 没有这个字段：nil，设置里不给这一节
    var sessionLimits: SessionLimitsSetting?
    /// 官方账号启动前风控拦截策略（`cca risk set`，PROTOCOL 2.2 的 `config.risk`）；旧版 cca 没有这个字段：nil
    var risk: RiskSettings?
    /// 并行评审请哪个账号（`cca reviewer`，PROTOCOL 2.2 的 `config.reviewer`）；旧版 cca 没有这个字段：nil，设置里不给这一节
    var reviewer: ReviewerSetting?
    /// 三种工具的会话各请谁评审（PROTOCOL 2.2 的 `config.reviewers`，4.1.6 起；`cca [codex|agy] reviewer`）：Claude Code 的那一份和 `reviewer` 一样。
    /// 旧版 cca 没有这个字段：nil，设置里只给 `reviewer`；不认识的工具名不要
    var reviewers: [ToolID: ReviewerSetting]?
    /// 代理中转（`cca relay`，PROTOCOL 2.2 的 `config.relay`）：账号的节点先连到哪个中转，路由器上的、内置代理的各一份；没有 Team 定中转、旧版 cca
    /// 没有这个字段：nil，分流页不放这一节
    var relay: RelayConfig?
    /// 私有版从私有仓库更新用的 GitHub 令牌（PROTOCOL 2.2 的 `config.private_token`，cca 3.8.13 起）：只有记下的，令牌本身不在 state 里；
    /// 旧版 cca 没有这个字段：nil（当作没存、不提示）
    var privateToken: PrivateToken?
    /// 经哪几台服务器和自己的其他设备同步（PROTOCOL 2.2 的 `config.hubs`）：各个 Team 的，照加入的先后；
    /// 不认识的 `kind`（旧版 cca 的 `own`：自己的同步服务器；3.6.0 以前的 `maintainer`：维护者的服务器）已经去掉；
    /// 旧版 cca 没有这个字段，是空的。`config.policy`（3.6.0 起是固定的「关着」）不读
    var hubs: [HubEntry]
    /// 这台设备在哪些 Team 里（`cca team`，PROTOCOL 4.14），照加入的先后；一个都不在、旧版 cca 没有这个字段时是空的
    var teams: [TeamEntry]
    /// 浏览器服务有哪几档（`cca team plans`，PROTOCOL 2.2 的 `config.browser_plans`），从低到高；旧版 cca 没有这个字段，是空的：不给「各档对照」
    var browserPlans: [BrowserPlan]
    /// iOS 远程设备登录的全局默认设置（`cca ios`，PROTOCOL 2.2 的 `config.ios_login`）；旧版 cca 没有这个字段，是 nil
    var iosLogin: IOSLoginDefaults?
    /// 这台机器走过配置向导、或者已经有账号/路由器/本机客户端（老版 cca 没有这个字段 → 当作已配置，不弹向导）。
    var onboarded: Bool?

    enum CodingKeys: String, CodingKey {
        case routePref = "route_pref"
        case router, local, nodes
        case minTrust = "min_trust"
        case leakCheck = "leak_check"
        case costLine = "cost_line"
        case costReview = "cost_review"
        case fingerprintThreshold = "fingerprint_threshold"
        case sessionLimits = "session_limits"
        case risk
        case privateToken = "private_token"
        case browserPlans = "browser_plans"
        case iosLogin = "ios_login"
        case reviewer, reviewers, relay, update, hubs, teams, onboarded
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        routePref = c.lossy(RoutePref.self, .routePref)
        router = c.lossy(RouterConfig.self, .router)
        local = c.lossy(LocalConfig.self, .local)
        nodes = c.lossyArray(String.self, .nodes) ?? []
        minTrust = c.double(.minTrust)
        leakCheck = c.bool(.leakCheck)
        costLine = c.bool(.costLine)
        costReview = c.lossy(CostReviewSetting.self, .costReview)
        fingerprintThreshold = c.lossy(FingerprintThresholdSetting.self, .fingerprintThreshold)
        sessionLimits = c.lossy(SessionLimitsSetting.self, .sessionLimits)
        risk = c.lossy(RiskSettings.self, .risk)
        reviewer = c.lossy(ReviewerSetting.self, .reviewer)
        reviewers = c.lossyDictionary(ReviewerSetting.self, .reviewers).map { all in
            Dictionary(uniqueKeysWithValues: all.compactMap { k, v in ToolID.allKnown.contains(ToolID(rawValue: k)) ? (ToolID(rawValue: k), v) : nil })
        }
        relay = c.lossy(RelayConfig.self, .relay)
        privateToken = c.lossy(PrivateToken.self, .privateToken)
        update = c.stringish(.update)
        hubs = (c.lossyArray(HubEntry.self, .hubs) ?? []).filter { $0.kind.isKnown }
        teams = (c.lossyArray(TeamEntry.self, .teams) ?? []).filter { !$0.id.isEmpty }
        browserPlans = c.lossyArray(BrowserPlan.self, .browserPlans) ?? []
        iosLogin = c.lossy(IOSLoginDefaults.self, .iosLogin)
        onboarded = c.bool(.onboarded)
    }

    var routerConfigured: Bool { router?.configured ?? false }
    var localConfigured: Bool { local?.configured ?? false }
    /// 配置向导还要不要出现：只有 cca 明确说 false 时才要（字段缺省、或 true 都不弹）。
    var needsOnboarding: Bool { onboarded == false }
}

/// 私有版从私有仓库更新用的 GitHub 令牌（PROTOCOL 2.2 的 `config.private_token`）：cca 只读 ~/.cca/update 里记下的（不读钥匙串、不联网）
struct PrivateToken: Decodable, Sendable, Equatable {
    /// 存着没有
    var saved: Bool
    /// 掩码（`github_pat_…wxyz`）；没存是 nil
    var hint: String?
    /// 什么时候存的
    var savedEpoch: Double?
    /// GitHub 不认它了（过期了、被撤销了、看不到私有仓库了）：自动更新、检查更新时发现的；重新输入、GitHub 又认了就是 false
    var bad: Bool

    enum CodingKeys: String, CodingKey {
        case saved, hint, bad
        case savedEpoch = "saved_epoch"
    }

    init(saved: Bool, hint: String? = nil, savedEpoch: Double? = nil, bad: Bool = false) {
        self.saved = saved
        self.hint = hint
        self.savedEpoch = savedEpoch
        self.bad = bad
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        saved = c.bool(.saved) ?? false
        hint = c.string(.hint)
        savedEpoch = c.double(.savedEpoch)
        bad = c.bool(.bad) ?? false
    }
}

/// 私有版收不到更新的原因（`AppModel.privateTokenTrouble`：窗口顶上提示，补救是重新输入令牌）
enum PrivateTokenTrouble: Equatable, Sendable {
    /// 还没有私有仓库的 GitHub 令牌（删掉了、钥匙串里没有了）
    case missing
    /// GitHub 不认存着的令牌了（过期了、被撤销了、看不到私有仓库了）
    case rejected
}

struct RouterConfig: Decodable, Sendable, Equatable {
    var configured: Bool
    var host: String?
    var sshPort: Int?
    var proxyHost: String?

    enum CodingKeys: String, CodingKey {
        case configured, host
        case sshPort = "ssh_port"
        case proxyHost = "proxy_host"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        configured = c.bool(.configured) ?? false
        host = c.string(.host)
        sshPort = c.int(.sshPort)
        proxyHost = c.string(.proxyHost)
    }
}

struct LocalConfig: Decodable, Sendable, Equatable {
    var configured: Bool
    var client: LocalClient?
    var name: String?
    /// 本机 UDP 走节点（`cca local udp`，PROTOCOL 7.1）。只在 macOS 上有；Linux 上、旧版 cca 是 nil。
    var udp: LocalUDP?

    enum CodingKeys: String, CodingKey { case configured, client, name, udp }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        configured = c.bool(.configured) ?? false
        client = c.lossy(LocalClient.self, .client)
        name = c.string(.name)
        udp = c.lossy(LocalUDP.self, .udp)
    }
}

/// `config.local.udp`：这台 Mac 自己的 UDP（浏览器的 WebRTC、QUIC）经不经节点出去。内置代理只管账号的端口，这些平时直连；
/// 打开后一个 root 的系统服务（TUN）只把 UDP 交给设的节点。状态由 cca 判断，App 只照着显示。
struct LocalUDP: Decodable, Sendable, Equatable {
    /// 设的节点；没开是 nil
    var node: String?
    var state: LocalUDPState
    /// root 的系统服务装着（不管开没开）
    var installed: Bool
    /// root 的内核在跑
    var running: Bool
    /// 别的 VPN、代理客户端的 TUN 接管了这台 Mac 的流量，root 那边先让给了它：那块虚拟网卡的名字（如 `utun5`）。没让开、旧版 cca 是 nil
    var otherVPN: String?
    /// 在家暂停着（路由器已经让 UDP 出了大陆，出门在外时 cca 自动再打开）：`ok` 却没在跑也是正常的。旧版 cca 没有，当作 false
    var paused: Bool

    enum CodingKeys: String, CodingKey { case node, state, installed, running, otherVPN = "other_vpn", paused }

    init(node: String?, state: LocalUDPState, installed: Bool, running: Bool, otherVPN: String? = nil, paused: Bool = false) {
        self.node = node
        self.state = state
        self.installed = installed
        self.running = running
        self.otherVPN = otherVPN
        self.paused = paused
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        node = c.string(.node)
        state = c.lossy(LocalUDPState.self, .state) ?? LocalUDPState(rawValue: "")
        installed = c.bool(.installed) ?? false
        running = c.bool(.running) ?? false
        otherVPN = c.string(.otherVPN)
        paused = c.bool(.paused) ?? false
    }

    /// 开着、root 的内核在跑：UDP 正经节点出去
    var active: Bool { state == .ok && running }
    /// 开着、给别的 VPN 让开了：UDP 照它的规则出去，它关掉后 cca 自动接回节点（不用做什么）
    var yielded: Bool { state == .ok && otherVPN != nil }
}

struct Routing: Decodable, Sendable, Equatable {
    var firstPort: Int?
    var poolSize: Int?
    var sync: SyncState
    var localSync: SyncState
    var slots: [Slot]
    var nodes: [NodeUse]

    enum CodingKeys: String, CodingKey {
        case firstPort = "first_port"
        case poolSize = "pool_size"
        case sync
        case localSync = "local_sync"
        case slots, nodes
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        firstPort = c.int(.firstPort)
        poolSize = c.int(.poolSize)
        sync = c.lossy(SyncState.self, .sync) ?? .notApplicable
        localSync = c.lossy(SyncState.self, .localSync) ?? .notApplicable
        slots = (c.lossyArray(Slot.self, .slots) ?? []).sorted { $0.slot < $1.slot }
        nodes = c.lossyArray(NodeUse.self, .nodes) ?? []
    }

    func slot(_ n: Int) -> Slot? { slots.first { $0.slot == n } }
}

/// 端口池的一个槽位。`tool` / `key` 为 null 的是空槽位。
struct Slot: Decodable, Sendable, Equatable, Identifiable {
    var slot: Int
    var group: String?
    var port: Int?
    var tool: ToolID?
    var key: String?
    var node: String?
    var localNode: String?

    var id: Int { slot }

    enum CodingKeys: String, CodingKey {
        case slot, group, port, tool, key, node
        case localNode = "local_node"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let n = c.int(.slot) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "slot without number"))
        }
        slot = n
        group = c.string(.group)
        port = c.int(.port)
        tool = c.lossy(ToolID.self, .tool)
        key = c.string(.key)
        node = c.string(.node)
        localNode = c.string(.localNode)
    }

    var isEmpty: Bool { tool == nil || key == nil }

    var ref: AccountRef? {
        guard let tool, let key else { return nil }
        return AccountRef(tool: tool, key: key)
    }
}

/// 可选节点和用它的账号。
struct NodeUse: Decodable, Sendable, Equatable, Identifiable {
    var name: String
    var localName: String?
    var users: [AccountRef]

    var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name
        case localName = "local_name"
        case users
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let name = c.string(.name) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "node without name"))
        }
        self.name = name
        localName = c.string(.localName)
        users = c.lossyArray(AccountRef.self, .users) ?? []
    }
}

/// 一个工具（Claude / Codex / Antigravity）。
/// `tools[].features`：这个工具有没有桌面 App（`app`）、第三方 API 账号（`api`）、App 里显示的用量（`usage`）、折合金额（`cost`）、
/// 实际模型（`actual_models`）。旧版 cca 没有这个字段：那时只有 Claude 和 Codex，都有（折合金额、实际模型除外：没有这个键当作没有）。
struct ToolFeatures: Decodable, Sendable, Equatable {
    var app: Bool
    var api: Bool
    var usage: Bool
    /// 折合金额（PROTOCOL 2.2）：旧版 cca 没有这个键，当作没有
    var cost: Bool
    /// 实际模型（PROTOCOL 2.2）：会话记录里每次请求既有选的模型、也有服务器报的实际回答的模型，只有 Antigravity 有；旧版 cca 没有这个键，当作没有
    var actualModels: Bool

    enum CodingKeys: String, CodingKey {
        case app, api, usage, cost
        case actualModels = "actual_models"
    }

    init(app: Bool, api: Bool, usage: Bool, cost: Bool = false, actualModels: Bool = false) {
        self.app = app
        self.api = api
        self.usage = usage
        self.cost = cost
        self.actualModels = actualModels
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        app = c.bool(.app) ?? true
        api = c.bool(.api) ?? true
        usage = c.bool(.usage) ?? true
        cost = c.bool(.cost) ?? false
        actualModels = c.bool(.actualModels) ?? false
    }

    /// cca 没给 features 时：Antigravity 什么都没有，别的都有（折合金额都没有）
    static func defaults(_ id: ToolID) -> ToolFeatures {
        id == .agy ? ToolFeatures(app: false, api: false, usage: false) : ToolFeatures(app: true, api: true, usage: true)
    }
}

struct ToolState: Decodable, Sendable, Equatable, Identifiable {
    var id: ToolID
    var label: String?
    var appLabel: String?
    var cliPrefix: [String]
    var enabled: Bool
    var bin: String?
    var app: AppInstall?
    var chrome: Bool
    var settingsProblems: [String]
    var errors: [StateIssue]
    var last: String?
    var accounts: [Account]
    /// 这个工具有没有桌面 App、第三方 API 账号、App 里显示的用量（Antigravity 没有第三方 API 账号；4.0.21 及以前的 cca 给它的桌面 App
    /// 是 false（那时还不能按账号打开 Antigravity App），3.6.10 及以前的给它的用量也是 false）
    var features: ToolFeatures

    enum CodingKeys: String, CodingKey {
        case id, label
        case appLabel = "app_label"
        case cliPrefix = "cli_prefix"
        case enabled, bin, app, chrome
        case settingsProblems = "settings_problems"
        case errors, last, accounts, features
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.lossy(ToolID.self, .id), !id.rawValue.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "tool without id"))
        }
        self.id = id
        label = c.string(.label)
        appLabel = c.string(.appLabel)
        cliPrefix = c.lossyArray(String.self, .cliPrefix) ?? id.defaultPrefix
        enabled = c.bool(.enabled) ?? (id == .claude)
        bin = c.string(.bin)
        app = c.lossy(AppInstall.self, .app)
        chrome = c.bool(.chrome) ?? true
        settingsProblems = c.lossyArray(String.self, .settingsProblems) ?? []
        features = c.lossy(ToolFeatures.self, .features) ?? .defaults(id)
        errors = c.lossyArray(StateIssue.self, .errors) ?? []
        last = c.string(.last)
        accounts = (c.lossyArray(Account.self, .accounts) ?? []).map { a in
            var a = a
            a.tool = id
            return a
        }
    }

    /// 账号表校验不过（有它时启动会失败，App 提示在终端里 `cca [codex] edit`）。
    var tableInvalid: [StateIssue] { errors.filter { $0.code == .tableInvalid } }
}

struct AppInstall: Decodable, Sendable, Equatable {
    var installed: Bool
    var path: String?

    enum CodingKeys: String, CodingKey { case installed, path }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        installed = c.bool(.installed) ?? false
        path = c.string(.path)
    }
}

/// 账号的 `team_aliases`（PROTOCOL 2.2，cca 3.8.6 起）里的一项：「恢复默认别名」能改回的、一个 Team 给的别名。没有编号、没有别名的不要
struct TeamAlias: Decodable, Sendable, Equatable {
    /// Team 的编号（`cca rename KEY --team` 写它）
    var team: String
    /// Team 的名字（cca 没给时是编号的开头）
    var name: String
    var alias: String
    /// 那个 Team 的管理员锁定了别名（选了它以后这台设备上改不了；cca 3.8.6 起，没有是 false）
    var locked = false

    enum CodingKeys: String, CodingKey { case team, name, alias, locked }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let team = nonEmpty(c.string(.team)), let alias = nonEmpty(c.string(.alias)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "team alias without team or alias"))
        }
        self.team = team
        self.alias = alias
        name = nonEmpty(c.string(.name)) ?? String(team.prefix(8))
        locked = c.bool(.locked) ?? false
    }
}

/// 账号的 `team_dropped`（PROTOCOL 2.2，cca 3.9.6 起）：Team 不再分配了、这台设备本来就有的账号，还没定删除还是保留（`cca team dropped delete|keep`）。
/// 没有编号的不要
struct TeamDropped: Decodable, Sendable, Equatable {
    /// Team 的编号
    var team: String
    /// Team 的名字（退出了的 Team cca 也许读不出来：nil）
    var name: String?

    enum CodingKeys: String, CodingKey { case team, name }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let team = nonEmpty(c.string(.team)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "team_dropped without team"))
        }
        self.team = team
        name = nonEmpty(c.string(.name))
    }
}

/// 账号的 `exit_match`（PROTOCOL 2.2）：cca 照最近一次的出口检测比的，App 只显示 `message`，不自己比
struct ExitMatch: Decodable, Sendable, Equatable {
    var result: ExitMatchResult
    /// 对不上的这几样，用户选过「以后不再问」了
    var muted = false
    /// 给人看的那句话，对得上时是空的
    var message = ""

    enum CodingKeys: String, CodingKey { case result, muted, message }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        result = c.lossy(ExitMatchResult.self, .result) ?? .unknown
        muted = c.bool(.muted) ?? false
        message = c.string(.message) ?? ""
    }

    /// 打开它的浏览器、App 以前会问
    var willAsk: Bool { result == .mismatch && !muted }
}

/// 一个账号（`tools[].accounts[]`）。
struct Account: Decodable, Sendable, Equatable, Identifiable {
    /// 所属工具：解码后由 ToolState 填上（账号对象里没有这个字段）。
    var tool: ToolID = .claude
    var key: String
    var accountID: String?
    var alias: String?
    var email: String?
    var name: String?
    var label: String?
    var kind: AccountKind
    var login: LoginState
    var loginEmail: String?
    var plan: String?
    /// 套餐档位（cca 算的；旧版 cca 没有这个字段时是 .unknown）
    var planTier: PlanTier
    var node: String?
    var port: Int?
    var slot: Int?
    var group: String?
    var pinned: Bool
    var pinnedNode: String?
    /// 时区跟出口（cca 3.9.3 起，PROTOCOL 2.2）：开着时 cca 用出口所在地的时区打开这个账号的浏览器和 App；终端里的会话不变。
    /// 能不能改看 `can.exitTz`；旧版 cca 没有这个字段，当作开着
    var exitTz: Bool = true
    /// 它的浏览器、App 会报给网站的时区和语言跟出口对不对得上（cca 4.1.0 起，PROTOCOL 2.2）：没测过出口、没有账号专属的浏览器的、旧版 cca 是 nil
    var exitMatch: ExitMatch?
    /// 别名被 Team 的管理员锁定了（`cca rename` 改不了：`alias_locked`）；旧版 cca 没有这个字段是 false
    var aliasLocked: Bool
    /// 「恢复默认别名」能改回哪几个 Team 给的别名（`team_aliases`，照加入 Team 的先后；cca 3.8.6 起）：空的（旧版 cca、不是 Team 给了别名的）
    /// 不给这个按钮，一个时直接改回它，几个时由 cca 问用哪个
    var teamAliases: [TeamAlias] = []
    /// Team 不再分配了、这台设备本来就有的账号，还没定删除还是保留（`team_dropped`，cca 3.9.6 起）：页顶的提示条问；别的账号、旧版 cca 是 nil
    var teamDropped: TeamDropped?
    var isLast: Bool
    /// 设备统计、记下的 API key、折合金额经哪台服务器同步（PROTOCOL 2.2）：某个 Team 的（是哪个看 `team`），不同步、
    /// 不认识的值（3.6.0 以前的 `maintainer`：维护者的服务器）、旧版 cca 没有这个字段时是 nil
    var hub: HubKind?
    /// 这个账号是哪个 Team 给的（Team 的编号，PROTOCOL 2.2）：只说是谁给的，它的服务器这台设备用不了时也有；不是 Team 给的是 nil
    var team: String?
    var api: APIInfo?
    var badge: Badge?
    var app: AppRun?
    /// 经 cca 启动、还在运行的命令行会话（旧版 cca 没有这个字段时是 nil：当作没有会话）
    var cli: CLIRun?
    var can: Can
    var canWhy: [String: CanWhy]
    /// 邮箱助手状态（账号页的「邮箱」一节，PROTOCOL 2.2、4.11）：只给 `can.mail` 或 `can.mail_code`（cca 3.8.1 起）为真的账号，其余（含旧版 cca）是 nil
    var mail: MailConfig?
    /// iOS 远程设备登录状态（账号页的「iOS 登录」一节，PROTOCOL 2.2、4.15）：只给 `can.ios_login` 为真的官方账号，其余是 nil
    var iosLogin: IOSLoginConfig?
    /// 存没存 API key、掩码（PROTOCOL 2.2；旧版 cca 没有，是 nil）
    var apiKey: APIKeyInfo?
    var usage: UsageEntry?
    /// 最近几周每周用了多少（PROTOCOL 2.2；cca 记下的，官方账号才有；旧版 cca 没有，是 nil）
    var usageWeeks: UsageWeeks?
    /// Antigravity 各组额度的每周用量（PROTOCOL 2.2 的 `usage_weeks_groups`；agy 的官方账号才有，没有记录、旧版 cca 是 nil）
    var usageWeeksGroups: [GroupWeeks]?
    /// 折合金额（PROTOCOL 2.2；只给 `can.cost` 为真的账号，还没有任何记录、旧版 cca 是 nil）
    var cost: AccountCost?
    var health: Health?
    /// 上次模型检测的结论（PROTOCOL 2.2、3.6）：没检测过、旧版 cca 是 nil
    var fingerprint: FingerprintResult?
    /// 正在检测这个账号（PROTOCOL 2.2）：没在检测、旧版 cca 是 nil
    var fingerprintBusy: FingerprintBusy?
    /// 账号专属的浏览器：打得开了没有、什么样的电脑、这台 Mac 上的备份（PROTOCOL 2.2、4.4b；只给 `can.browser` 为真的账号，别的、旧版 cca 是 nil）
    var browser: BrowserProfile?
    /// 官方账号三维风控与多账号关联评估（PROTOCOL 2.2 的 `tools[].accounts[].risk`；第三方 API 账号与旧版 cca 为 nil）
    var risk: AccountRisk?
    /// 触发 SafeGuard 的次数和按次数退避的提醒（PROTOCOL 2.2；只有 Claude 的账号有，第三方 API 账号也算；旧版 cca 为 nil）
    var safeguard: AccountSafeguard?
    /// 实际模型：近 30 天每次请求选的模型和实际回答的模型是否一致（PROTOCOL 2.2；只有 Gemini 的官方账号有，没有请求、旧版 cca 为 nil）
    var actualModels: ActualModels?

    var id: AccountRef { ref }
    var ref: AccountRef { AccountRef(tool: tool, key: key) }

    enum CodingKeys: String, CodingKey {
        case key
        case accountID = "id"
        case alias, email, name, label, kind, login
        case loginEmail = "login_email"
        case plan
        case planTier = "plan_tier"
        case node, port, slot, group, pinned
        case pinnedNode = "pinned_node"
        case exitTz = "exit_tz"
        case exitMatch = "exit_match"
        case aliasLocked = "alias_locked"
        case teamAliases = "team_aliases"
        case teamDropped = "team_dropped"
        case isLast = "is_last"
        case hub, team
        case api, badge, app, cli, can, mail
        case iosLogin = "ios_login"
        case canWhy = "can_why"
        case apiKey = "api_key"
        case usage
        case usageWeeks = "usage_weeks"
        case usageWeeksGroups = "usage_weeks_groups"
        case cost
        case health
        case fingerprint
        case fingerprintBusy = "fingerprint_busy"
        case browser
        case risk, safeguard
        case actualModels = "actual_models"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let key = c.string(.key), !key.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "account without key"))
        }
        self.key = key
        accountID = c.string(.accountID)
        alias = c.string(.alias)
        email = c.string(.email)
        name = c.string(.name)
        label = c.string(.label)
        kind = c.lossy(AccountKind.self, .kind) ?? .oauth
        login = c.lossy(LoginState.self, .login) ?? LoginState(rawValue: "")
        loginEmail = c.string(.loginEmail)
        plan = c.string(.plan)
        planTier = c.lossy(PlanTier.self, .planTier) ?? .unknown
        node = c.string(.node)
        port = c.int(.port)
        slot = c.int(.slot)
        group = c.string(.group)
        pinned = c.bool(.pinned) ?? false
        pinnedNode = c.string(.pinnedNode)
        exitTz = c.bool(.exitTz) ?? true
        exitMatch = c.lossy(ExitMatch.self, .exitMatch)
        aliasLocked = c.bool(.aliasLocked) ?? false
        teamAliases = c.lossyArray(TeamAlias.self, .teamAliases) ?? []
        teamDropped = c.lossy(TeamDropped.self, .teamDropped)
        isLast = c.bool(.isLast) ?? false
        api = c.lossy(APIInfo.self, .api)
        badge = c.lossy(Badge.self, .badge)
        app = c.lossy(AppRun.self, .app)
        cli = c.lossy(CLIRun.self, .cli)
        can = c.lossy(Can.self, .can) ?? Can()
        hub = c.lossy(HubKind.self, .hub).flatMap { $0.isKnown ? $0 : nil }
        team = c.string(.team).flatMap { $0.isEmpty ? nil : $0 }
        canWhy = c.lossyDictionary(CanWhy.self, .canWhy) ?? [:]
        mail = c.lossy(MailConfig.self, .mail)
        iosLogin = c.lossy(IOSLoginConfig.self, .iosLogin)
        apiKey = c.lossy(APIKeyInfo.self, .apiKey)
        usage = c.lossy(UsageEntry.self, .usage)
        usageWeeks = c.lossy(UsageWeeks.self, .usageWeeks)
        usageWeeksGroups = c.lossyArray(GroupWeeks.self, .usageWeeksGroups).flatMap { $0.isEmpty ? nil : $0 }
        cost = c.lossy(AccountCost.self, .cost)
        health = c.lossy(Health.self, .health)
        fingerprint = c.lossy(FingerprintResult.self, .fingerprint)
        fingerprintBusy = c.lossy(FingerprintBusy.self, .fingerprintBusy)
        browser = c.lossy(BrowserProfile.self, .browser)
        risk = c.lossy(AccountRisk.self, .risk)
        safeguard = c.lossy(AccountSafeguard.self, .safeguard)
        actualModels = c.lossy(ActualModels.self, .actualModels).flatMap { $0.rows.isEmpty ? nil : $0 }
    }

    var isAPI: Bool { kind == .api }
    /// App 记排序、置顶时认账号用：工具 + 账号目录名（改别名不变）。
    var stableID: String { tool.rawValue + ":" + (accountID ?? key) }
    /// 显示用的名字：别名，没有别名就是邮箱（cca 算好的 `name`）。
    var displayName: String { nonEmpty(name) ?? nonEmpty(alias) ?? nonEmpty(email) ?? key }
    var displayLabel: String { nonEmpty(label) ?? displayName }
    var appRunning: Bool { app?.running ?? false }
    /// 经 cca 启动的命令行会话有几个还在运行
    var cliSessions: Int { cli?.running == true ? cli?.sessions ?? 0 : 0 }
    /// 最早那个命令行会话开始的时间（没有会话时 nil）
    var cliSince: Double? { cliSessions > 0 ? cli?.sinceEpoch : nil }
    /// 这些命令行会话里状态栏记下了花多少的那几个这次合计花了多少（美元；Claude Code 的官方账号、状态栏开着时才有，PROTOCOL 2.2 的 `cli.usd`）
    var cliUSD: Double? { cliSessions > 0 ? cli?.usd : nil }
    /// 是几个会话的（`cli.usd_sessions`；没写时当作全部）
    var cliUSDSessions: Int { cliUSD == nil ? 0 : min(cli?.usdSessions ?? cliSessions, cliSessions) }
    /// 放在远程会话里运行的那一个这次花了多少（美元；`cli.hosted`，sid 是会话的编号）：不在运行、没记下的是 nil
    func hostedUSD(_ sid: String) -> Double? { cliSessions > 0 ? cli?.hosted[sid] : nil }
    /// 在用：桌面 App 开着，或者有经 cca 启动的命令行会话（总览里的“在用”、头像右下角的绿点）
    var isWorking: Bool { appRunning || cliSessions > 0 }
    /// 最高档的套餐（Ultra、Pro 500）。第三方 API 账号的档位总是空的
    var isPremium: Bool { planTier == .premium }
    /// 走节点（有端口）。直连的第三方 API 账号没有。
    var isRouted: Bool { port != nil }
}

struct APIInfo: Decodable, Sendable, Equatable {
    var host: String?
    var model: String?

    enum CodingKeys: String, CodingKey { case host, model }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        host = c.string(.host)
        model = c.string(.model)
    }
}

/// `api_key`（PROTOCOL 2.2）：这个账号存没存 API key。官方账号的是记下备查的（cca 不拿它启动），第三方 API 账号的是启动要用的。
/// `hint` 是掩码（`sk-ant-…x7Qa`；短的 key 没有，是空的），存的时候 cca 算好的，**不是** key；明文只在点「显示」「复制」时
/// 经管道向 cca 要（`cca [codex] key 账号 --show`）。
/// 官方账号记下的那一把可能经设备统计的服务器加密同步给登录了这个账号的其他设备（`shared`）：`fromDevice` 是从哪台设备同步来的，
/// `savedEpoch` 是什么时候记下的，`syncError` 是最近一次没同步成的原因（都是 cca 给的；旧版 cca 没有这几个字段：当作不同步）。
struct APIKeyInfo: Decodable, Sendable, Equatable {
    var saved: Bool
    var hint: String
    var source: APIKeySource
    var shared = false
    var savedEpoch: Double?
    var fromDevice: String?
    var syncError: String?

    enum CodingKeys: String, CodingKey {
        case saved, hint, source, shared
        case savedEpoch = "saved_epoch", fromDevice = "from_device", syncError = "sync_error"
    }

    init(saved: Bool, hint: String, source: APIKeySource, shared: Bool = false, savedEpoch: Double? = nil,
         fromDevice: String? = nil, syncError: String? = nil) {
        self.saved = saved
        self.hint = hint
        self.source = source
        self.shared = shared
        self.savedEpoch = savedEpoch
        self.fromDevice = fromDevice
        self.syncError = syncError
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        saved = c.bool(.saved) ?? false
        hint = c.string(.hint) ?? ""
        source = c.lossy(APIKeySource.self, .source) ?? APIKeySource(rawValue: "")
        shared = c.bool(.shared) ?? false
        savedEpoch = c.double(.savedEpoch)
        fromDevice = c.string(.fromDevice).flatMap { $0.isEmpty ? nil : $0 }
        syncError = c.string(.syncError).flatMap { $0.isEmpty ? nil : $0 }
    }
}

struct Badge: Decodable, Sendable, Equatable {
    var label: String
    var color: String

    enum CodingKeys: String, CodingKey { case label, color }

    init(label: String, color: String) {
        self.label = label
        self.color = color
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        label = c.string(.label) ?? ""
        color = c.string(.color) ?? ""
    }

    /// `#RRGGBB` → (r, g, b) 0…1；格式不对返回 nil。
    var rgb: (Double, Double, Double)? {
        var s = color.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
        return (Double((v >> 16) & 0xFF) / 255, Double((v >> 8) & 0xFF) / 255, Double(v & 0xFF) / 255)
    }
}

struct AppRun: Decodable, Sendable, Equatable {
    var running: Bool
    var pid: Int?

    enum CodingKeys: String, CodingKey { case running, pid }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        running = c.bool(.running) ?? false
        pid = c.int(.pid)
    }
}

/// `cli`：经 cca 启动、还在运行的命令行会话（cca 核对过进程，App 不判活）。
struct CLIRun: Decodable, Sendable, Equatable {
    var running: Bool
    var sessions: Int
    /// 最早那个会话开始的时间（Unix 秒）
    var sinceEpoch: Double?
    /// 这些会话里状态栏记下了花多少的那几个这次合计花了多少（美元）、是几个会话的；没有、坏了为 nil（旧版 cca 没有）
    var usd: Double?
    var usdSessions: Int?
    /// 其中放在远程会话里运行的各花了多少：会话的编号（`RemoteSession.id`）→ 美元（没有、旧版 cca 给的是空的）
    var hosted: [String: Double] = [:]

    enum CodingKeys: String, CodingKey {
        case running, sessions, usd, hosted
        case sinceEpoch = "since_epoch"
        case usdSessions = "usd_sessions"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let n = max(c.int(.sessions) ?? 0, 0)
        running = c.bool(.running) ?? (n > 0)
        sessions = running ? max(n, 1) : 0   // 在运行就至少一个
        sinceEpoch = c.double(.sinceEpoch)
        usd = c.double(.usd).flatMap { $0.isFinite && $0 >= 0 ? $0 : nil }
        usdSessions = c.int(.usdSessions).flatMap { $0 > 0 ? $0 : nil }
        // 一项坏了只丢那一项：编号要像（32 个十六进制字符），金额要是不小于 0 的数
        let raw = (try? c.decodeIfPresent([String: LossyNumber].self, forKey: .hosted)) ?? nil
        hosted = (raw ?? [:]).reduce(into: [:]) { out, kv in
            if let v = kv.value.value, v.isFinite, v >= 0, kv.key.utf8.count == 32, kv.key.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) {
                out[kv.key] = v
            }
        }
    }
}

/// 一个数：不是数的（null、字符串……）解成 nil，不让整份字典解不出来
struct LossyNumber: Decodable, Sendable, Equatable {
    var value: Double?
    init(from decoder: Decoder) throws {
        value = try? decoder.singleValueContainer().decode(Double.self)
    }
}

/// `can`：按钮可不可用。`check` 总是可用；缺的项当作不可用（由 cca 决定，App 不猜）。
struct Can: Decodable, Sendable, Equatable {
    var app: Bool = false
    var web: Bool = false
    /// 能不能打开控制台的账单页（每月 API 额度和余额在那里看；旧版 cca 没有这一项，当作不能）
    var billing: Bool = false
    /// 能不能打开 claude.ai 的用量页（Claude 账号的重置次数和到期日在那里看；旧版 cca 没有这一项，当作不能）
    var limitResets: Bool = false
    var usage: Bool = false
    var check: Bool = true
    /// 能不能在终端里打开（要有 claude、codex 或 agy 命令）
    var cli: Bool = false
    /// 账号页有没有「设备」一节（Team 给的官方账号、这台设备用得了那个 Team 的服务器、没关掉设备统计；PROTOCOL 3.4）。
    /// 旧版 cca 没有这一项，当作没有。`policy_lock`（3.6.0 起总是 false）、`gemini`（4.0.24 起总是 false）不读
    var devices: Bool = false
    /// 能不能记下 / 显示 / 复制 API key（`cca [codex] key`，PROTOCOL 4.10；旧版 cca 没有这一项，当作不能）
    var apiKey: Bool = false
    /// 账号页有没有「折合金额」一节、折合金额页里有没有这一行（Claude、Codex、Antigravity 的账号，没登录的也有；4.0.12 以后第三方 API 账号也有；
    /// PROTOCOL 2.2）。旧版 cca 没有这一项，当作没有
    var cost: Bool = false
    /// 账号页有没有「邮箱」一节（邮箱助手，PROTOCOL 4.11；只有 Claude 官方账号、账号表里写了邮箱：交出去的是登录链接）。
    /// ChatGPT、Antigravity 的账号看 `mailCode`（3.8.0 的 App 只看这一项）。旧版 cca 没有这一项，当作没有
    var mail: Bool = false
    /// 账号页有没有「邮箱」一节、交出去的是验证码（ChatGPT、Antigravity 的官方账号写了邮箱时，cca 3.8.1 起，PROTOCOL 2.2）。
    /// 旧版 cca 没有这一项，当作没有
    var mailCode: Bool = false
    /// 能不能给这个账号换上自定义代理（`cca [codex|agy] node use`，PROTOCOL 4.6 的 `node.custom`；Team 的配置固定了节点的官方账号不能）。
    /// 旧版 cca 没有这一项，当作不能
    var customProxy: Bool = false
    /// 账号页、右键菜单里有没有「时区跟出口」的开关（`cca [codex|agy] tz KEY on|off`；macOS 上的官方账号，cca 3.9.3 起）。
    /// 旧版 cca 没有这一项，当作没有
    var exitTz: Bool = false
    /// 账号页有没有「模型检测」一节、能不能点「检测模型」（`cca [codex|agy] fingerprint KEY --json`，PROTOCOL 3.6）：官方账号、第三方 API 账号
    /// 都有，要装了 claude / codex / agy。旧版 cca 没有这一项，当作没有
    var fingerprint: Bool = false
    /// 账号页有没有「浏览器」一节（安装引导、配置、备份、恢复、导出、导入，`cca [codex|agy] browser …`，PROTOCOL 4.4b；macOS 上的官方账号，cca 4.0.27 起）。
    /// 旧版 cca 没有这一项，当作没有
    var browser: Bool = false
    /// 账号页有没有「iOS 登录」一节（`cca [codex|agy] ios …`，PROTOCOL 4.15；官方账号）。旧版 cca 没有这一项，当作没有
    var iosLogin: Bool = false

    enum CodingKeys: String, CodingKey {
        case app, web, billing, usage, check, cli, devices, cost, mail
        case limitResets = "limit_resets"
        case mailCode = "mail_code"
        case iosLogin = "ios_login"
        case apiKey = "api_key"
        case customProxy = "custom_proxy"
        case exitTz = "exit_tz"
        case fingerprint, browser
    }

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        app = c.bool(.app) ?? false
        web = c.bool(.web) ?? false
        billing = c.bool(.billing) ?? false
        limitResets = c.bool(.limitResets) ?? false
        usage = c.bool(.usage) ?? false
        check = c.bool(.check) ?? true
        cli = c.bool(.cli) ?? false
        devices = c.bool(.devices) ?? false
        apiKey = c.bool(.apiKey) ?? false
        cost = c.bool(.cost) ?? false
        mail = c.bool(.mail) ?? false
        mailCode = c.bool(.mailCode) ?? false
        customProxy = c.bool(.customProxy) ?? false
        exitTz = c.bool(.exitTz) ?? false
        fingerprint = c.bool(.fingerprint) ?? false
        browser = c.bool(.browser) ?? false
        iosLogin = c.bool(.iosLogin) ?? false
    }

    /// 账号页有没有「邮箱」一节（交出去的是链接、验证码的都算）
    var mailSection: Bool { mail || mailCode }
}

/// 账号的邮箱助手状态（`account.mail`，PROTOCOL 2.2、4.11）：只读 config.json、不碰钥匙串。
/// `source`：`account`（这个账号单独配了 Gmail）| `default`（用的是默认那个，所有账号共用）| `""`（没配置）。
/// 应用专用密码存不存在、能不能连上，要调 `_gui mail-list` 才知道。
struct MailConfig: Decodable, Sendable, Equatable {
    /// 解析得到收登录邮件的 Gmail 了没有
    var configured: Bool
    /// 那个 Gmail 地址（没配置为 nil）
    var user: String?
    /// 这个账号用的是单独配的还是默认的
    var source: String?
    /// 登录时自不自动打开登录邮件里的链接（ChatGPT、Antigravity 的：验证码一到就复制到剪贴板）
    var auto: Bool
    /// 这个账号登记的「信任转发中转」域名（不安全的开关，默认 nil = 关；PROTOCOL 4.11）。Team 给的账号总是 nil：看 `teamForwarders`
    var forwarder: String?
    /// 这个账号是 Team 给的：信任哪些转发中转照那个 Team 的配置，这台设备上改不了（cca 3.7.11 起；不是 Team 给的、旧版 cca 是 nil）
    var teamForwarders: TeamForwarders?
    /// 这个账号收登录邮件的 Gmail 是 Team 给的（cca 3.8.0 起，管理员 `cca team mail`）：这时 `user` 就是它、`source` 是 account，应用专用密码
    /// 在那个 Team 的配置里，这台设备上改不了（App 不给「配置 / 更换」）。不是 Team 给的、没给 Gmail 的、旧版 cca 是 nil
    var teamGmail: TeamGmail?
    /// 登录邮件里交出去的是什么（cca 3.8.1 起）：`link`（Claude：登录链接，在账号专属的浏览器里打开）| `code`（ChatGPT、Antigravity：
    /// 验证码，放进这台 Mac 的剪贴板）；旧版 cca 没有，当作 link
    var gives: String?

    enum CodingKeys: String, CodingKey {
        case configured, user, source, auto, forwarder, gives
        case teamForwarders = "team_forwarders"
        case teamGmail = "team_gmail"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        configured = c.bool(.configured) ?? false
        user = c.string(.user)
        source = c.string(.source)
        auto = c.bool(.auto) ?? true
        forwarder = nonEmpty(c.string(.forwarder))
        teamForwarders = c.lossy(TeamForwarders.self, .teamForwarders)
        teamGmail = c.lossy(TeamGmail.self, .teamGmail)
        gives = c.string(.gives)
    }

    /// 交出去的是验证码（ChatGPT、Antigravity 的账号）
    var givesCode: Bool { gives == "code" }

    /// 这个账号单独配了 Gmail（不是用的默认那个）。Team 给的 Gmail 也是（`teamGmail`，界面上先看它）
    var isAccountSpecific: Bool { source == "account" }
    /// 开了「信任转发中转」（不安全）
    var trustsForwarder: Bool { forwarder != nil }
}

/// Team 给的账号信任的转发中转（`account.mail.team_forwarders`，PROTOCOL 2.2、4.11）：由那个 Team 的配置定（管理员 `cca team forwarder`）
struct TeamForwarders: Decodable, Sendable, Equatable {
    /// 定这件事的 Team：编号、名字
    var team: String
    var teamName: String
    /// 信任的中转域名（每一项也认它的子域名）；空的是一个都不信
    var domains: [String]
    /// 这台设备以前给这个账号登记过、现在不算数的那一个
    var local: String?

    enum CodingKeys: String, CodingKey {
        case team, domains, local
        case teamName = "team_name"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        team = c.string(.team) ?? ""
        teamName = c.string(.teamName) ?? ""
        domains = c.lossyArray(String.self, .domains) ?? []
        local = nonEmpty(c.string(.local))
    }
}

/// Team 给的收登录邮件的 Gmail（`account.mail.team_gmail`，PROTOCOL 2.2、4.11「Team 给的 Gmail」）：由那个 Team 的配置定（管理员 `cca team mail`），
/// 它的应用专用密码跟着配置来、不在这台 Mac 的钥匙串里
struct TeamGmail: Decodable, Sendable, Equatable {
    /// 定这件事的 Team：编号、名字
    var team: String
    var teamName: String
    /// 那个 Gmail 地址
    var user: String
    /// 这台设备给这个账号单独配过、现在不算数的那个地址
    var local: String?

    enum CodingKeys: String, CodingKey {
        case team, user, local
        case teamName = "team_name"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        team = c.string(.team) ?? ""
        teamName = c.string(.teamName) ?? ""
        user = c.string(.user) ?? ""
        local = nonEmpty(c.string(.local))
    }
}

func nonEmpty(_ s: String?) -> String? {
    guard let s, !s.isEmpty else { return nil }
    return s
}

/// 怎么连登录用的 iPhone：这台 Mac 上自己配的（`config.ios_login`）、Team 写的（`config.ios_login.teams` 的每一项、`team devices --json` 的
/// `ios_login`）都是这六项，和别的字段写在同一层。没写的是 nil。Team 的还能带着 SSH 私钥本身和那台 Mac 的主机密钥（cca 4.1.19 起），这里只有指纹
struct IOSHost: Decodable, Sendable, Equatable {
    /// 手机接着的那台 Mac（控机）：[用户@]主机[:端口]
    var ssh: String?
    /// 私钥在哪：这台 Mac 上配的；Team 的是在各台设备上的哪里（各台设备自己备着，以前的写法）
    var sshKey: String?
    /// Team 的配置里带着 SSH 私钥：它的指纹（有它时 `sshKey` 是 nil）
    var keyFingerprint: String?
    /// Team 的配置里带着那台 Mac 的主机密钥：它的指纹
    var hostFingerprint: String?
    /// 控机上的 Swipt 配置目录
    var configHome: String?
    /// 设备解析程序：运行 cca 的机器上的路径
    var resolver: String?
    /// 设备解析程序就在手机接着的那台 Mac 上（`resolver` 是那里的路径）：登录时经 SSH 用它，各台设备不用装、不用同意。只有 Team 的有
    var resolverOverSSH = false
    var hubPort: Int?
    var hubTokenFile: String?

    var isEmpty: Bool { self == IOSHost() }

    enum CodingKeys: String, CodingKey {
        case ssh, resolver
        case sshKey = "ssh_key"
        case keyFingerprint = "key_fingerprint"
        case hostFingerprint = "host_fingerprint"
        case configHome = "config_home"
        case resolverOverSSH = "resolver_over_ssh"
        case hubPort = "hub_port"
        case hubTokenFile = "hub_token_file"
    }

    init(ssh: String? = nil, sshKey: String? = nil, configHome: String? = nil, resolver: String? = nil, resolverOverSSH: Bool = false, hubPort: Int? = nil,
         hubTokenFile: String? = nil, keyFingerprint: String? = nil, hostFingerprint: String? = nil) {
        self.ssh = ssh
        self.sshKey = sshKey
        self.keyFingerprint = keyFingerprint
        self.hostFingerprint = hostFingerprint
        self.configHome = configHome
        self.resolver = resolver
        self.resolverOverSSH = resolverOverSSH
        self.hubPort = hubPort
        self.hubTokenFile = hubTokenFile
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ssh = nonEmpty(c.string(.ssh))
        sshKey = nonEmpty(c.string(.sshKey))
        keyFingerprint = nonEmpty(c.string(.keyFingerprint))
        hostFingerprint = nonEmpty(c.string(.hostFingerprint))
        configHome = nonEmpty(c.string(.configHome))
        resolver = nonEmpty(c.string(.resolver))
        resolverOverSSH = c.bool(.resolverOverSSH) ?? false
        hubPort = c.int(.hubPort)
        hubTokenFile = nonEmpty(c.string(.hubTokenFile))
    }
}

/// iOS 远程设备登录的全局默认设置（`config.ios_login`，PROTOCOL 2.2、4.15）。
struct IOSLoginDefaults: Decodable, Sendable, Equatable {
    var configured: Bool
    var auto: Bool
    /// 登录时把手机的实时画面给人看（cca 4.1.11 起；nil：cca 太旧，没有这个开关）。关着时只在要人验证的那一页上看得到
    var screen: Bool?
    /// 这台 Mac 上自己配的
    var host: IOSHost
    /// 登录的脚本没走完时请谁看着屏幕接着做（cca 4.1.13 起；nil：cca 太旧，没有这个选择）
    var helper: IOSHelper?
    /// 哪几个 Team 写了怎么连手机（管理员 `cca team ios`，cca 4.1.13 起；nil：cca 太旧，没有「用 Team 的」）
    var teams: [IOSTeamHost]?

    enum CodingKeys: String, CodingKey { case configured, auto, screen, helper, teams }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        configured = c.bool(.configured) ?? false
        auto = c.bool(.auto) ?? true
        screen = c.bool(.screen)
        helper = c.lossy(IOSHelper.self, .helper)
        host = try IOSHost(from: decoder)
        teams = c.lossyArray(IOSTeamHost.self, .teams)
    }
}

/// 在 iOS 设备上登录、脚本没走完时请谁看着屏幕接着做（`config.ios_login.helper`，PROTOCOL 2.2、4.15）：每次问、不请、一个 Gemini 账号。不认得的当每次问
enum IOSHelper: Decodable, Hashable, Sendable {
    case ask, off
    /// 账号的键（`Account.key`）
    case account(String)

    /// `cca ios setup --helper` 后面写的
    var argument: String {
        switch self {
        case .ask: "ask"
        case .off: "off"
        case .account(let key): key
        }
    }

    enum CodingKeys: String, CodingKey { case mode, key }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch (c.string(.mode), nonEmpty(c.string(.key))) {
        case ("off", _): self = .off
        case ("account", let key?): self = .account(key)
        default: self = .ask
        }
    }
}

/// 一个 Team 写的怎么连手机，在这台 Mac 上用得怎么样（`config.ios_login.teams` 的一项，PROTOCOL 2.2）：登录它给的账号时直接照它的，
/// 只有在这台 Mac 上运行的设备解析程序要先同意过（`cca ios import`）。没有编号的不要
struct IOSTeamHost: Decodable, Sendable, Equatable {
    /// 照它的用着 | 它的设备解析程序还没在这台 Mac 上同意过（换了路径的也是）| 那个程序这台 Mac 上没有 | 这台 Mac 上自己配的盖过了它；不认得的当照着用
    enum State: String, Sendable { case used, ask, missing, own }

    var id: String
    var name: String
    var host: IOSHost
    /// 点「登录…」时默认走手机
    var auto: Bool
    var state: State

    enum CodingKeys: String, CodingKey { case id, name, auto, state }

    init(id: String, name: String, host: IOSHost, auto: Bool = true, state: State) {
        self.id = id
        self.name = name
        self.host = host
        self.auto = auto
        self.state = state
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = nonEmpty(c.string(.id)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "ios_login team without id"))
        }
        self.id = id
        name = nonEmpty(c.string(.name)) ?? String(id.prefix(8))
        host = try IOSHost(from: decoder)
        auto = c.bool(.auto) ?? true
        state = c.string(.state).flatMap(State.init) ?? .used
    }
}

/// 账号的 iOS 远程设备登录配置（`account.ios_login`，PROTOCOL 2.2、4.15）。
struct IOSLoginConfig: Decodable, Sendable, Equatable {
    /// 给这个账号的 Team 指定的手机（`cca team ios`，cca 4.1.11 起）
    struct TeamPhone: Decodable, Sendable, Equatable {
        var name: String
        var device: String
    }

    var ready: Bool
    /// `account`（单独绑定了设备）| `team`（Team 指定的）| `resolver`（由全局解析器按账号匹配）| `none`
    var source: String
    var device: String?
    /// `safari` | `chrome`
    var browser: String
    /// `auto` | `safari` | `chrome`
    var browserMode: String
    var auto: Bool
    var ssh: String?
    var hubPort: Int?
    /// Team 指定的那一台：单独绑定了设备的账号上也给（绑定的盖住了它）；没有是 nil
    var team: TeamPhone?
    /// 登录、测试以前先由设备解析程序准备手机（换代理、改定位，可能要几分钟；cca 4.1.13 起，以前的 cca 没有这一项：nil）
    var prepares: Bool?
    /// 要先经 Team 的设备解析程序、它现在用不了：还没在这台 Mac 上同意过（`ask`：登录、测试时先问）| 这台 Mac 上没有它（`missing`）；不是这样的是 nil
    var held: IOSTeamHost.State?

    enum CodingKeys: String, CodingKey {
        case ready, source, device, browser, auto, ssh, team, prepares, held
        case browserMode = "browser_mode"
        case hubPort = "hub_port"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ready = c.bool(.ready) ?? false
        source = c.string(.source) ?? "none"
        device = nonEmpty(c.string(.device))
        browser = c.string(.browser) ?? "chrome"
        browserMode = c.string(.browserMode) ?? "auto"
        auto = c.bool(.auto) ?? true
        ssh = nonEmpty(c.string(.ssh))
        hubPort = c.int(.hubPort)
        team = c.lossy(TeamPhone.self, .team)
        prepares = c.bool(.prepares)
        held = c.string(.held).flatMap(IOSTeamHost.State.init)
    }

    /// 登录、测试时要等设备解析程序准备手机：还没同意过它的，同意了接着就是它
    var takesMinutes: Bool { (prepares ?? (source == "resolver")) || held == .ask }

    var isAccountSpecific: Bool { source == "account" }
    var isTeamPhone: Bool { source == "team" }
    var browserLabel: String { browser == "safari" ? "Safari" : "Chrome" }
}
