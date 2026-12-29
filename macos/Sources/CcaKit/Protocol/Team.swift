import Foundation

/// Team（PROTOCOL 4.14）的版本：`hello.team` 是它时 App 才显示 Team 的那一块、按 Team 筛选账号，才调 `cca team`。
enum TeamAPI {
    static let version = 1
    /// `hello.team_config`（导出、导入、修改 Team 的配置：`cca team export|import|edit`，PROTOCOL 4.14）↔ bash `gui_hello` 的 `"team_config":1`
    static let config = 1
    /// `hello.team_upgrade`（`cca team upgrade`：升级、续费浏览器服务，PROTOCOL 4.14）↔ bash `gui_hello` 的 `"team_upgrade":1`
    static let upgrade = 1
}

/// 这台设备在一个 Team 里是什么（`config.teams[].role`）。不认识的值当成员
struct TeamRole: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 拿着根密钥：管设备、定账号走哪个节点
    static let admin = TeamRole(rawValue: "admin")
    static let member = TeamRole(rawValue: "member")
    static let allKnown: [TeamRole] = [.admin, .member]
}

/// 一个 Team 在这台设备上的状态（`config.teams[].state`）。不认识的值当 `error`
struct TeamState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 管理员刚建的，还没接上同步服务器
    static let local = TeamState(rawValue: "local")
    /// 还没同步过配置
    static let pending = TeamState(rawValue: "pending")
    /// 最近一次同步配置成了
    static let ok = TeamState(rawValue: "ok")
    /// 被管理员移除了
    static let removed = TeamState(rawValue: "removed")
    /// 服务器的记录没了，等管理员把这台设备登记回去
    static let lost = TeamState(rawValue: "lost")
    /// 最近一次没同步成（`error` 是给人看的原因）
    static let error = TeamState(rawValue: "error")
    static let allKnown: [TeamState] = [.local, .pending, .ok, .removed, .lost, .error]

    /// 要用户知道的：被移除了、记录没了、没同步成，和不认识的值
    var failing: Bool { self == .removed || self == .lost || self == .error || !isKnown }
}

/// 一个 Team 的浏览器服务：哪一档套餐、给了多少、用了多少（`config.teams[].browser_plan` 和 `team devices --json` 的 `browser_plan`，PROTOCOL 4.14；
/// 没激活过、也没给账号启用过是 nil）。和账号自己的套餐（`plan_tier`）是两回事
struct TeamBrowserPlan: Decodable, Sendable, Equatable {
    var activated: Bool
    /// 档位的编号（`free`、`pro`、`max`、`ultra`，以前签发的还有 `business`）、名字（原样显示）、它的档次（取值和画法同账号的 `plan_tier`）
    var plan: String
    var label: String
    var tier: PlanTier
    /// 往上一档；没有、旧版 cca 是 nil
    var next: BrowserPlanName?
    var paid: Bool
    /// 能给几个账号启用独立浏览器、启用了几个
    var maxProfiles: Int
    var usedProfiles: Int
    /// 云端给每个账号留几份、一份最大多少字节
    var vaultVersions: Int?
    var vaultMaxBytes: Int64?
    /// 付费的什么时候到期；免费版不会到期（nil）
    var expiresEpoch: Double?
    var expired: Bool
    /// 到期以后接着用的（换成更大的一档时原来剩下的、先买好的低一档的），照先后；没有、旧版 cca 是空的
    var later: [BrowserPlanLater]
    var endpoint: String?
    /// 启用了独立浏览器的账号：工具 → 邮箱
    var browserProfiles: [String: [String]]
    /// 给它们定的浏览器配置：工具 → 邮箱 → 第几版、什么样的电脑
    var browserConfigs: [String: [String: TeamBrowserConfig]]
    /// 还没启用的账号（「启用账号」列它们）；只给管得了这个 Team 的设备，成员的是空的
    var idleProfiles: [String: [String]]

    enum CodingKeys: String, CodingKey {
        case activated, plan, label, tier, next, paid, expired, later, endpoint
        case maxProfiles = "max_profiles"
        case usedProfiles = "used_profiles"
        case vaultVersions = "vault_versions"
        case vaultMaxBytes = "vault_max_bytes"
        case expiresEpoch = "expires_epoch"
        case browserProfiles = "browser_profiles"
        case browserConfigs = "browser_configs"
        case idleProfiles = "idle_profiles"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        activated = c.bool(.activated) ?? false
        let id = c.string(.plan) ?? "free"
        plan = id
        // 4.1.0 的几个测试版没有 label：照编号写，首字母大写
        label = c.string(.label).flatMap { $0.isEmpty ? nil : $0 } ?? id.capitalized
        tier = c.lossy(PlanTier.self, .tier) ?? .unknown
        next = c.lossy(BrowserPlanName.self, .next)
        paid = c.bool(.paid) ?? false
        maxProfiles = c.int(.maxProfiles) ?? 3
        usedProfiles = c.int(.usedProfiles) ?? 0
        vaultVersions = c.int(.vaultVersions)
        vaultMaxBytes = c.double(.vaultMaxBytes).map { Int64($0) }
        expiresEpoch = c.double(.expiresEpoch)
        expired = c.bool(.expired) ?? false
        later = c.lossyArray(BrowserPlanLater.self, .later) ?? []
        endpoint = c.string(.endpoint)
        browserProfiles = c.lossyDictionary([String].self, .browserProfiles) ?? [:]
        browserConfigs = c.lossyDictionary([String: TeamBrowserConfig].self, .browserConfigs) ?? [:]
        idleProfiles = c.lossyDictionary([String].self, .idleProfiles) ?? [:]
    }

    /// 激活着、没到期
    var live: Bool { activated && !expired }
    /// 还能再给账号启用
    var hasRoom: Bool { usedProfiles < maxProfiles }
    /// 这个账号启用了独立浏览器
    func enabled(_ a: TeamAccount) -> Bool {
        (browserProfiles[a.tool.rawValue] ?? []).contains { $0.caseInsensitiveCompare(a.email) == .orderedSame }
    }
    /// 给这个账号定的浏览器配置（还没有是 nil）
    func config(_ a: TeamAccount) -> TeamBrowserConfig? { browserConfigs[a.tool.rawValue]?[a.email.lowercased()] }
}

/// 给一个账号定的浏览器配置（`browser_plan.browser_configs`）：第几版、什么时候、在哪台设备上定的、什么样的电脑
struct TeamBrowserConfig: Decodable, Sendable, Equatable {
    var rev: Int
    var atEpoch: Double?
    var by: String?
    var model: String?
    var chip: String?
    /// 用每台 Mac 自己的真实硬件（过验证）：没有固定的芯片和系统
    var host: Bool

    enum CodingKeys: String, CodingKey {
        case rev, by, model, chip, host
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        rev = c.int(.rev) ?? 1
        atEpoch = c.double(.atEpoch)
        by = c.string(.by).flatMap { $0.isEmpty ? nil : $0 }
        model = c.string(.model).flatMap { $0.isEmpty ? nil : $0 }
        chip = c.string(.chip).flatMap { $0.isEmpty ? nil : $0 }
        host = c.bool(.host) ?? (model == "真实硬件" && chip == nil)
    }
}

/// 一档套餐叫什么（`browser_plan.next`）
struct BrowserPlanName: Decodable, Sendable, Equatable {
    var id: String
    var label: String
    var tier: PlanTier

    enum CodingKeys: String, CodingKey { case id, label, tier }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.string(.id), !id.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "plan without id"))
        }
        self.id = id
        label = c.string(.label).flatMap { $0.isEmpty ? nil : $0 } ?? id.capitalized
        tier = c.lossy(PlanTier.self, .tier) ?? .unknown
    }
}

/// 现在这一档到期以后接着用的一段（`browser_plan.later[]`）：哪一档、多少天
struct BrowserPlanLater: Decodable, Sendable, Equatable {
    var plan: String
    var label: String
    var days: Int

    enum CodingKeys: String, CodingKey { case plan, label, days }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let plan = c.string(.plan), !plan.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "later plan without id"))
        }
        self.plan = plan
        label = c.string(.label).flatMap { $0.isEmpty ? nil : $0 } ?? plan.capitalized
        days = c.int(.days) ?? 0
    }
}

/// 浏览器服务的一档（`config.browser_plans[]`，`cca team plans --json` 是同一份；docs/dev/browser.md「套餐」）：「各档对照」照它列，数字不写死在 App 里
struct BrowserPlan: Decodable, Sendable, Equatable, Identifiable {
    var id: String
    var label: String
    var tier: PlanTier
    var paid: Bool
    /// 几个账号能有独立浏览器（设备不限）
    var profiles: Int
    /// 云端给每个账号留几份、一份最大多少字节
    var vaultVersions: Int
    var vaultMaxBytes: Int64
    /// 一台 Mac 上最多几个 Team 用这一档；不限是 nil
    var teams: Int?
    /// 换一个账号要等几小时；0 是不用等
    var swapHours: Int

    enum CodingKeys: String, CodingKey {
        case id, label, tier, paid, profiles, teams
        case vaultVersions = "vault_versions"
        case vaultMaxBytes = "vault_max_bytes"
        case swapHours = "swap_hours"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.string(.id), !id.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "plan without id"))
        }
        self.id = id
        label = c.string(.label).flatMap { $0.isEmpty ? nil : $0 } ?? id.capitalized
        tier = c.lossy(PlanTier.self, .tier) ?? .unknown
        paid = c.bool(.paid) ?? false
        profiles = c.int(.profiles) ?? 0
        vaultVersions = c.int(.vaultVersions) ?? 0
        vaultMaxBytes = Int64(c.double(.vaultMaxBytes) ?? 0)
        teams = c.int(.teams)
        swapHours = c.int(.swapHours) ?? 0
    }
}

/// `config.teams[]`（PROTOCOL 2.2），`cca team ls --json` 的 `teams[]` 也是它
struct TeamEntry: Decodable, Sendable, Equatable, Identifiable {
    /// Team 的编号（32 个十六进制字符）：账号的 `team`、`cca team` 命令里认它
    var id: String
    var name: String
    var role: TeamRole
    /// 同步服务器的主机和端口（显示用）；管理员还没接上服务器时是 nil
    var host: String?
    /// 这台设备在这个 Team 里的名字
    var device: String?
    var state: TeamState
    var error: String?
    /// 手里那一份配置是第几版（还没同步下来是 0）
    var seq: Int
    /// 这一份配置给了这台设备几个账号
    var accounts: Int
    var joinedEpoch: Double?
    /// 别的管理员（cca 3.6.15 起）：这台设备是成员，建 Team 的设备给了它管理员身份。能管设备、账号、节点；不能删除 Team、部署服务器、
    /// 授予别人管理员身份（以前的 cca 没有这一项：false）
    var coadmin: Bool
    /// 服务器要更新（cca 3.7.1 起：上次同步时问到的服务端级别比这一版 cca 要的低）；不用更新、不知道、旧版 cca 是 nil
    var serverUpdate: TeamServerUpdate?
    /// 浏览器服务：哪一档、给了多少、用了多少；没激活过、旧版 cca 是 nil
    var browserPlan: TeamBrowserPlan?
    /// 入口（PROTOCOL 4.14「入口」）：这台设备记着的服务器之外的地址（主机:端口，照配置里的先后），空的是还没有。nil：这个 Team 用不了入口
    /// （还没接上服务器、服务器的证书是照证书机构验的），或者 cca 太旧——App 都不给入口的那几样
    var entries: [String]?
    /// 这台设备现在经哪个入口连服务器（上一次是经它连上的）；直接连着、没有入口、旧版 cca 是 nil
    var via: String?

    /// 身份牌上画哪一档：激活着的照它的套餐，到期了的按免费版，没激活的是 nil
    var liveTier: PlanTier? { browserPlan.flatMap { $0.activated ? ($0.expired ? .entry : $0.tier) : nil } }

    /// 能管理这个 Team（建 Team 的设备，和别的管理员）
    var isAdmin: Bool { role == .admin || coadmin }
    /// 建这个 Team 的设备（拿着根密钥）：只有它能删除 Team、部署服务器、授予和收回管理员身份
    var isOwner: Bool { role == .admin }

    enum CodingKeys: String, CodingKey {
        case id, name, role, host, device, state, error, seq, accounts, coadmin, entries, via
        case serverUpdate = "server_update"
        case joinedEpoch = "joined_epoch"
        case browserPlan = "browser_plan"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.string(.id) ?? ""
        name = c.string(.name) ?? ""
        role = c.lossy(TeamRole.self, .role) ?? .member
        host = c.string(.host)
        device = c.string(.device)
        state = c.lossy(TeamState.self, .state) ?? .error
        error = c.string(.error)
        seq = c.int(.seq) ?? 0
        accounts = c.int(.accounts) ?? 0
        joinedEpoch = c.double(.joinedEpoch)
        coadmin = c.bool(.coadmin) ?? false
        serverUpdate = try? c.decodeIfPresent(TeamServerUpdate.self, forKey: .serverUpdate)
        browserPlan = try? c.decodeIfPresent(TeamBrowserPlan.self, forKey: .browserPlan)
        entries = c.lossyArray(String.self, .entries)
        via = nonEmpty(c.string(.via))
    }
}

/// 一个入口现在在不在转连接（`team devices --json` 的 `entries.entries[].state`，PROTOCOL 4.14「入口」）。不认识的值照 `unknown` 显示
struct TeamEntryState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 在转连接（刚连上过服务器）
    static let ok = TeamEntryState(rawValue: "ok")
    /// 有一阵没连上服务器了
    static let quiet = TeamEntryState(rawValue: "quiet")
    /// 服务器启动以来还没连上来过
    static let never = TeamEntryState(rawValue: "never")
    /// 这台设备问不到（只有建 Team 的设备问得到）、这一次没问到
    static let unknown = TeamEntryState(rawValue: "unknown")
    static let allKnown: [TeamEntryState] = [.ok, .quiet, .never, .unknown]
}

/// 一个入口（`entries.entries[]`）：另一台机器上只转连接的小程序，连不上服务器、连得上它的设备经它走
struct TeamEntryPoint: Decodable, Equatable, Sendable, Identifiable {
    /// 序号（1 起）
    var n: Int
    /// 主机:端口（显示用；`cca team entry <Team> rm` 也认它）
    var host: String
    var url: String
    /// 入口的密钥的编号（成员的设备不知道：nil）
    var key: String?
    var state: TeamEntryState
    /// 最近一次连上服务器（没有、不知道是 nil）
    var seenEpoch: Double?
    /// 这台设备现在经它连服务器
    var using: Bool
    /// 这台设备经 SSH 把它装在了哪台（用户@主机）；不是这台设备装的是 nil
    var target: String?
    /// 它还指着换服务器以前的那台：要再装一次（`cca team entry <Team> add`）
    var stale: Bool

    var id: String { host }

    enum CodingKeys: String, CodingKey {
        case n, host, url, state, using, target, stale
        case key = "id"
        case seenEpoch = "seen_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        n = c.int(.n) ?? 0
        host = c.string(.host) ?? ""
        url = c.string(.url) ?? ""
        key = nonEmpty(c.string(.key))
        state = c.lossy(TeamEntryState.self, .state) ?? .unknown
        seenEpoch = c.double(.seenEpoch)
        using = c.bool(.using) ?? false
        target = nonEmpty(c.string(.target))
        stale = c.bool(.stale) ?? false
    }
}

/// 已经不是入口、这台设备装的程序还留在那台机器上的（`entries.leftovers[]`）
struct TeamEntryLeftover: Decodable, Equatable, Sendable, Identifiable {
    var host: String
    /// 入口的密钥的编号
    var key: String
    /// 经 SSH 装在了哪台（用户@主机）
    var target: String

    var id: String { key.isEmpty ? host : key }

    enum CodingKeys: String, CodingKey {
        case host, target
        case key = "id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        host = c.string(.host) ?? ""
        key = c.string(.key) ?? ""
        target = c.string(.target) ?? ""
    }
}

/// 入口（`team devices --json` 的 `entries`；`team entry ls --json` 是同一份，PROTOCOL 4.14「入口」）
struct TeamEntries: Decodable, Equatable, Sendable {
    /// 服务器的主机:端口
    var server: String?
    /// 这台设备现在直接连着服务器（不经哪个入口）
    var direct: Bool
    /// 最多几个入口
    var max: Int
    var list: [TeamEntryPoint]
    var leftovers: [TeamEntryLeftover]
    /// cca 给的提醒（照原样显示）
    var notes: [String]

    /// 加满了
    var full: Bool { max > 0 && list.count >= max }

    enum CodingKeys: String, CodingKey {
        case server, direct, max, leftovers, notes
        case list = "entries"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        server = nonEmpty(c.string(.server))
        direct = c.bool(.direct) ?? true
        max = c.int(.max) ?? 0
        list = (c.lossyArray(TeamEntryPoint.self, .list) ?? []).filter { !$0.host.isEmpty }
        leftovers = (c.lossyArray(TeamEntryLeftover.self, .leftovers) ?? []).filter { !$0.host.isEmpty }
        notes = (c.lossyArray(String.self, .notes) ?? []).filter { !$0.isEmpty }
    }
}

/// 这个 Team 的账号在哪台 iPhone 上登录、怎么连（`team devices --json` 的 `ios_login`，cca 4.1.11 起，PROTOCOL 4.14）
struct TeamIOSLogin: Decodable, Equatable, Sendable {
    /// 邮箱 → Swipt 里的设备名（同一个邮箱的几种账号共用一台）
    var devices: [String: String]
    /// 怎么连这些手机（cca 4.1.11、4.1.12 只有地址和 Swipt 配置目录）；空的是没写，各台设备照自己配的
    var host: IOSHost
    /// 各台设备点「登录…」时默认走手机（cca 4.1.13 起；nil：cca 太旧，不能照这台 Mac 上的设置写、也没有这个开关）
    var auto: Bool?

    enum CodingKeys: String, CodingKey { case devices, auto }

    init(devices: [String: String] = [:], host: IOSHost = IOSHost(), auto: Bool? = nil) {
        self.devices = devices
        self.host = host
        self.auto = auto
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        devices = (c.lossyDictionary(String.self, .devices) ?? [:]).filter { !$0.value.isEmpty }
        host = try IOSHost(from: decoder)
        auto = c.bool(.auto)
    }
}

/// Team 默认的收登录邮件的 Gmail（`team devices --json` 的 `default_gmail`，cca 4.1.17 起）
struct TeamDefaultGmail: Equatable, Decodable {
    /// 它的地址（不带应用专用密码；nil：没有默认的）
    var user: String?
    /// 不用默认的那些账号（邮箱；单独设了的不在里面）
    var off: [String]

    enum CodingKeys: String, CodingKey { case user, off }

    init(user: String?, off: [String] = []) {
        self.user = user
        self.off = off
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        user = nonEmpty(c.string(.user))
        off = c.lossyArray(String.self, .off) ?? []
    }
}

/// `cca team devices <Team> --json`（PROTOCOL 4.14；只有管理员的设备问得到）：这个 Team 的设备、配置里的账号 → 节点
struct TeamDevicesDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "team_devices"

    var version: Int?
    var kind: String?
    /// Team 的编号
    var team: String
    var name: String?
    /// 配置里的账号：工具 → 邮箱 → 节点（管理员定的）
    var accounts: [String: [String: String]]
    /// 邮箱 → 别名（各工具通用的那一份：每个邮箱用它最前面那个工具里的；cca 3.5.3-beta.5 及以前只有它）
    var aliases: [String: String]
    /// 工具 → 邮箱 → 别名（按工具记的，各工具各编各的号；cca 3.5.3-beta.6 起，有它时照它）
    var toolAliases: [String: [String: String]]?
    /// 管理员锁定了别名（各台设备上不能自己改；cca 3.5.3-beta.7 起，以前的 cca 没有这一项：nil，App 不给锁定的开关）
    var aliasLock: Bool?
    /// 这个 Team 给的 Claude 账号信任的转发中转（不安全；空的是一个都不信；cca 3.7.11 起，以前的 cca 没有这一项：nil，App 不给这一行）
    var mailForwarders: [String]?
    /// 单独给某几个 Claude 账号的转发中转：邮箱 → 名单（这个账号信任的是 mailForwarders 加上它的；cca 3.8.0 起，以前的 cca 没有这一项：
    /// nil，App 不给「单独给一个账号…」）
    var accountForwarders: [String: [String]]?
    /// 单独给哪几个账号设了收登录邮件的 Gmail：邮箱 → Gmail 地址（不带应用专用密码；cca 3.8.0 起，以前的 cca 没有这一项：nil，App 不给
    /// 「收登录邮件的 Gmail」这一块）
    var accountGmail: [String: String]?
    /// 默认的那个：没单独设的账号都用它（cca 4.1.17 起，以前的 cca 没有这一项：nil，App 不给默认的那一行）
    var defaultGmail: TeamDefaultGmail?
    /// 给哪几个账号设了登录密码：工具 → 邮箱（不带密码；登录用密码的工具都列上，没设的是空的：App 照它知道哪几种账号能设；cca 3.8.9 起，
    /// 以前的 cca 没有这一项：nil，App 不给「登录密码」这一块）
    var loginPasswords: [String: [String]]?
    /// 哪些账号在哪台 iPhone 上登录、那些 iPhone 接在哪台 Mac 上（cca 4.1.11 起，以前的 cca 没有这一项：nil，App 不给「登录用的 iPhone」这一块）
    var iosLogin: TeamIOSLogin?
    /// 浏览器服务（同 `config.teams[].browser_plan`）：给哪些账号启用了、定了什么样的配置
    var browserPlan: TeamBrowserPlan?
    /// 配置里带着定义的节点的名字
    var nodes: [String]
    /// 入口（cca 新加的；以前的 cca 没有这一项、这个 Team 用不了入口：nil，App 不给「入口」这一块）
    var entries: TeamEntries?
    var devices: [TeamDevice]

    enum CodingKeys: String, CodingKey {
        case version, kind, team, name, accounts, aliases, nodes, devices, entries
        case toolAliases = "tool_aliases"
        case aliasLock = "alias_lock"
        case mailForwarders = "mail_forwarders"
        case accountForwarders = "account_forwarders"
        case accountGmail = "account_gmail"
        case defaultGmail = "default_gmail"
        case loginPasswords = "login_passwords"
        case iosLogin = "ios_login"
        case browserPlan = "browser_plan"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        team = c.string(.team) ?? ""
        name = c.string(.name)
        accounts = c.lossyDictionary([String: String].self, .accounts) ?? [:]
        aliases = c.lossyDictionary(String.self, .aliases) ?? [:]
        toolAliases = c.lossyDictionary([String: String].self, .toolAliases)
        aliasLock = c.bool(.aliasLock)
        mailForwarders = c.lossyArray(String.self, .mailForwarders)
        accountForwarders = c.lossyDictionary([String].self, .accountForwarders)
        accountGmail = c.lossyDictionary(String.self, .accountGmail)
        defaultGmail = c.lossy(TeamDefaultGmail.self, .defaultGmail)
        loginPasswords = c.lossyDictionary([String].self, .loginPasswords)
        iosLogin = c.lossy(TeamIOSLogin.self, .iosLogin)
        browserPlan = try? c.decodeIfPresent(TeamBrowserPlan.self, forKey: .browserPlan)
        nodes = c.lossyArray(String.self, .nodes) ?? []
        entries = c.lossy(TeamEntries.self, .entries)
        devices = c.lossyArray(TeamDevice.self, .devices) ?? []
    }

    /// 设过收登录邮件的 Gmail（默认的，或者单独给哪个账号的）：Team 里一个账号都没有了也要看得到、去得掉
    var hasTeamGmail: Bool { accountGmail?.isEmpty == false || defaultGmail?.user != nil }

    /// 配置里的账号，排好的：先照工具（Claude、Codex、Antigravity，别的在后），再照别名（数字按大小：书房组-2 在 书房组-10 前面；
    /// 不分大小写、不随系统的语言变），没有别名的在后，最后照邮箱
    var accountList: [TeamAccount] {
        accounts.flatMap { tool, m in
            m.map { TeamAccount(tool: ToolID(rawValue: tool), email: $0.key, node: $0.value, alias: toolAliases?[tool]?[$0.key] ?? aliases[$0.key]) }
        }
            .sorted(by: TeamAccount.listOrder)
    }

    /// 给一个账号换节点时能选哪些；local 是这台 Mac 的可选节点。账号现在走的节点 Team 带着定义（`nodes`）：只列 Team 的。这台 Mac 自己的
    /// 不列：别的设备不一定有，选了它，没有它的设备上这个工具的账号表就校验不过、一个账号都启动不了；Team 已经去掉的节点也会混进来。
    /// 没带定义的（Team 不带节点，`cca team import --mine` 放进来的账号也是：靠各台设备自己的节点）：Team 的、这台 Mac 有的，加上现在写着的
    /// 那个（免得选单里没有它）。去重，保持先后
    func nodeChoices(for account: TeamAccount, local: [String]) -> [String] {
        var seen = Set<String>()
        let all = nodes.contains(account.node) ? nodes : nodes + local + [account.node]
        return all.filter { !$0.isEmpty && seen.insert($0).inserted }
    }
}

/// Team 的配置里的一个账号
struct TeamAccount: Equatable, Sendable, Identifiable {
    var tool: ToolID
    var email: String
    var node: String
    var alias: String?

    /// `cca team grant`、`cca team invite --accounts` 里的写法：工具:邮箱
    var spec: String { "\(tool.rawValue):\(email)" }
    var id: String { spec }

    /// `TeamDevicesDoc.accountList` 的先后：工具、别名（`.numeric`，不带 locale：结果不随系统的语言变）、邮箱
    static func listOrder(_ a: TeamAccount, _ b: TeamAccount) -> Bool {
        if a.tool != b.tool { return a.tool < b.tool }
        let named = { (s: String?) in s.flatMap { $0.isEmpty ? nil : $0 } }
        switch (named(a.alias), named(b.alias)) {
        case let (x?, y?):
            let r = x.compare(y, options: [.numeric, .caseInsensitive])
            if r != .orderedSame { return r == .orderedAscending }
        case (.some, nil): return true
        case (nil, .some): return false
        case (nil, nil): break
        }
        return a.email < b.email
    }
}

/// 一台设备在管理员这边的状态（`devices[].state`）。不认识的值照原样显示不了，当 `invited` 以外的“别的”
struct TeamDeviceState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    /// 管理员自己这台，还没接上服务器时
    static let local = TeamDeviceState(rawValue: "local")
    /// 发了邀请，还没加入
    static let invited = TeamDeviceState(rawValue: "invited")
    static let joined = TeamDeviceState(rawValue: "joined")
    /// 邀请过期了，没用上
    static let expired = TeamDeviceState(rawValue: "expired")
    /// 它自己退出了
    static let left = TeamDeviceState(rawValue: "left")
    /// 管理员移除了
    static let revoked = TeamDeviceState(rawValue: "revoked")
    static let allKnown: [TeamDeviceState] = [.local, .invited, .joined, .expired, .left, .revoked]

    /// 还在 Team 里、或者还能加入的（列在前面；别的是留着备查的）
    var active: Bool { self == .local || self == .invited || self == .joined }
    /// 不再列出来的：自己退出了的、被移除了的（3.6.6 起 cca 不再记、不再给它们，以前的 cca 还给：界面上不列，解码照样留着）
    var removed: Bool { self == .left || self == .revoked }
}

struct TeamDevice: Decodable, Sendable, Equatable, Identifiable {
    /// 设备编号（十六进制）：`cca team revoke` / `grant` 的参数、`team_revoke` 同意的范围
    var id: String
    /// 设备的名字（管理员起的；界面上只用它）
    var label: String
    /// 它在服务器上的名字：cca 3.5.3-beta.7 起对一遍时照 label 改成一样的（以前的设备加入时报的是主机名）；界面上不显示
    var name: String?
    var state: TeamDeviceState
    /// 管理员自己这台
    var me: Bool
    /// 全部账号都给它
    var grantsAll: Bool
    /// 只给这些（`grantsAll` 时是空的）：工具 → 邮箱
    var grants: [String: [String]]
    /// 发布到第几版
    var seq: Int
    /// 它手里是第几版（服务器说的；没说是 nil）
    var have: Int?
    /// 多少秒以前来过服务器
    var seenAge: Double?
    /// 邀请什么时候过期（只有还没加入的）
    var expiresEpoch: Double?
    /// 要告诉管理员的（公钥对不上、配置没存上……）
    var problem: String?
    /// 它在 Team 里是什么（cca 3.6.15 起）：`owner`（建 Team 的那台）| `admin`（别的管理员）| `member`；以前的 cca 没有这一项：nil
    var role: String?

    var isOwnerDevice: Bool { role == "owner" }
    var isAdminDevice: Bool { role == "admin" }

    enum CodingKeys: String, CodingKey {
        case id = "dev"
        case label, name, state, me, grants, seq, have, problem, role
        case seenAge = "seen_age"
        case expiresEpoch = "expires_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.string(.id) ?? ""
        label = c.string(.label) ?? ""
        name = c.string(.name)
        state = c.lossy(TeamDeviceState.self, .state) ?? TeamDeviceState(rawValue: "")
        me = c.bool(.me) ?? false
        grantsAll = c.string(.grants) == "all"
        grants = c.lossyDictionary([String].self, .grants) ?? [:]
        seq = c.int(.seq) ?? 0
        have = c.int(.have)
        seenAge = c.double(.seenAge)
        expiresEpoch = c.double(.expiresEpoch)
        problem = c.string(.problem)
        role = c.string(.role)
    }

    /// 这个账号给不给它
    func has(_ a: TeamAccount) -> Bool { grantsAll || grants[a.tool.rawValue]?.contains(a.email) == true }

    /// 给了它几个账号（all：这个 Team 里的全部）
    func grantCount(of total: Int) -> Int { grantsAll ? total : grants.values.reduce(0) { $0 + $1.count } }
}

/// 最近一次问到的一个 Team 的设备（`team devices --json`，只在内存里）：问的是哪个 Team、没问到的原因（问到了是 nil，上次问到的
/// 照样显示）、什么时候问到的
struct TeamSnapshot: Equatable, Sendable {
    var team: String?
    var doc: TeamDevicesDoc?
    var error: String?
    var fetchedEpoch: Double?
}

/// 正在填的邀请：给哪个 Team 的哪台设备（起的名字）、给哪些账号（all：全部，以后加进 Team 的也给；不然是 picked 里的「工具:邮箱」）
struct TeamInviteDraft: Equatable, Sendable {
    var team: String?
    var label = ""
    var all = true
    var picked: Set<String> = []
}

/// 正在改名字的设备：哪个 Team 的哪台（设备编号）、输入框里的名字（一次只改一台）
struct TeamRenameDraft: Equatable, Sendable {
    var team: String
    var device: String
    var name: String
}

/// 正在改别名的账号：哪个 Team 的哪个账号（`spec`：输入框开在这一行下面；别名按工具记，只改这个工具里的）、输入框里的别名（一次只改一个）
struct TeamAliasDraft: Equatable, Sendable {
    var team: String
    var spec: String
    var email: String
    var alias: String
}

/// 管理员在改的「信任的转发中转」（「修改…」「单独给一个账号…」打开的输入框）：哪个 Team、改的是单独给哪个 Claude 账号的（邮箱；nil 是给
/// 每个账号的）、框里的字（几个域名，空格或逗号隔开）、是不是「单独给一个账号…」开的（输入框前面有账号的选单）
struct TeamForwardersDraft: Equatable, Sendable {
    var team: String
    var account: String? = nil
    var text: String
    var picking = false
}

/// 按 Team 筛选账号（侧栏、总览、菜单栏面板共用一个选择；只管显示）
enum TeamFilter: Equatable, Hashable, Sendable {
    /// 全部账号
    case all
    /// 某个 Team 给的
    case team(String)
    /// 不是哪个 Team 给的（自己的账号、第三方 API 的）
    case outside

    /// 存进设置里的写法
    var stored: String {
        switch self {
        case .all: return ""
        case .team(let id): return "team:" + id
        case .outside: return "outside"
        }
    }

    init(stored: String?) {
        switch stored {
        case "outside"?: self = .outside
        case let s? where s.hasPrefix("team:") && s.count > 5: self = .team(String(s.dropFirst(5)))
        default: self = .all
        }
    }

    /// 这个账号在不在筛出来的里面
    func includes(_ a: Account) -> Bool {
        switch self {
        case .all: return true
        case .team(let id): return a.team == id
        case .outside: return a.team == nil
        }
    }
}

/// Team 的服务器要更新（`config.teams[].server_update`，PROTOCOL 4.14）：服务器的级别、这一版 cca 要的级别、少了什么（cca 给的一句话）
struct TeamServerUpdate: Decodable, Sendable, Equatable {
    var level: Int
    var need: Int
    var why: String

    enum CodingKeys: String, CodingKey { case level, need, why }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        level = c.int(.level) ?? 0
        need = c.int(.need) ?? 0
        why = c.string(.why) ?? ""
    }
}
