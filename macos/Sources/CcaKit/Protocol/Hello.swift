import Foundation

/// `cca _gui hello`（PROTOCOL 2.1）。
struct HelloDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "hello"

    var version: Int?
    var kind: String?
    var api: Int?
    /// 提问会话的版本（PROTOCOL 4.6）；旧版 cca 没有这个字段，流程都走终端。
    var prompt: Int?
    /// 有 `cca reorder`（App 调整账号顺序时写回账号表）；旧版 cca 没有这个字段
    var reorder: Int?
    /// 配置路由器、配置本机 Clash、账号表能在 App 里填表（`PromptAPI.forms`）；旧版 cca 没有这个字段，这几条走终端
    var forms: Int?
    /// 有 `cca _dock-tidy`（PROTOCOL 6）：终端交接退出系统终端后，去掉程序坞「最近使用的 App」里它留下的图标；旧版 cca 没有这个字段
    var dock: Int?
    /// 有 `cca [codex|agy] install-cli`（辅助安装：用官方安装脚本装 claude / codex / agy 命令，直连不通时问过再经内置代理装）；
    /// 旧版 cca 没有这个字段，“没装 X 命令”的地方不给「安装」
    var installCLI: Int?
    /// 有折合金额（`_gui state` 的 `cost`、`cost_total`，`cca cost sync --json`，PROTOCOL 2.2、3.5）；旧版 cca 没有这个字段，
    /// App 不显示折合金额、不调 `cost sync`（版本不是 CostAPI.version 时也一样）
    var cost: Int?
    /// 有「状态栏里的本次金额」的开关（`cca cost line on|off`，PROTOCOL 2.1、3.5；state 的 `config.cost_line`、账号的 `cli.usd`）；
    /// 旧版 cca 没有这个字段，App 不给这个开关
    var costLine: Int?
    /// 有邮箱助手的 App 入口（账号页的「邮箱」一节，PROTOCOL 2.4、4.11：`mail setup`、`_gui mail-list`、`mail open --msg`、`mail forget`）；
    /// 旧版 cca 没有这个字段，App 不显示「邮箱」一节、不调这些命令
    var mail: Int?
    /// ChatGPT、Antigravity 的账号也有邮箱助手（cca 3.8.1 起，PROTOCOL 2.1：登录时发来的验证码复制到剪贴板）：账号的 `can.mail_code`、
    /// `_gui mail-list --tool`，Team 的「信任的转发中转」「收登录邮件的 Gmail」也认这两种工具的账号；旧版 cca 没有这个字段，只有 Claude 的
    var mailCode: Int?
    /// 有通过 Swipt 操控远程 iOS 设备完成登录的入口（账号页的「iOS 登录」一节，PROTOCOL 2.1、4.15：`ios setup|bind|test|auto|forget`、`login --ios`）；
    /// 旧版 cca 没有这个字段，App 不显示这一节、不调这些命令
    var iosLogin: Int?
    /// 有远程会话的 App 入口（「远程会话」一页，PROTOCOL 9：`remote list --json`、配对、`remote attach`）；旧版 cca 没有这个字段，
    /// App 不显示这一页、不调这些命令（旧版 cca 会把 `remote` 当成给 claude 的参数）
    var remote: Int?
    /// 有 `cca remote end`（结束一个会话，PROTOCOL 9.2；别的机器上的还要会话的 `can_end`）；旧版 cca 没有这个字段，App 不给「结束」
    var remoteEnd: Int?
    /// 有 `cca remote pair --web`（和手机配对：手机上的 cca App（iPhone、Android）扫二维码，3.5.3 是手机浏览器里的那一页，PROTOCOL 9.2）；旧版 cca 没有这个字段，App 不给「和手机配对…」
    var remoteWeb: Int?
    /// 有远程启动（手机用这台 Mac 上的模板新建会话：`cca remote template`、`cca remote allow <配对的 id> launch on|off`，PROTOCOL 9.4）；
    /// 旧版 cca 没有这个字段，App 不显示模板、不给「允许远程启动」
    var remoteLaunch: Int?
    /// 远程启动不只给手机（2026-11-27 起）：配对过的电脑也能打开「允许远程启动」，这台 Mac 也能用配对过的另一台机器上的模板在那台机器上
    /// 新建会话（`remote list --json` 的 `peer_launchers`、`cca remote launch … --json`，PROTOCOL 9.5）。旧版 cca 没有这个字段：
    /// 只有手机能打开，App 不给「新建会话…」
    var remoteLaunchMachines: Int?
    /// 模板可以不写文件夹（4.2.8 起）：启动的那一头从授权目录里挑一个项目（`cca remote dirs`、`remote template list --json` 的 `dirs`、
    /// `cca remote projects`、`cca remote launch … --dir`，PROTOCOL 9.4、9.5）。旧版 cca 没有这个字段：模板必须写文件夹
    var remoteDirs: Int?
    /// 有远程管理（2026-11-28 起：手机上让这台 Mac 马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度、换代理中转、看定时任务，
    /// `cca remote allow <配对的 id> manage on|off`，`remote list --json` 的 `peers[].manage`，PROTOCOL 9.2）。旧版 cca 没有这个字段：
    /// App 不给「允许远程管理」
    var remoteManage: Int?
    /// 能续接以前的会话（`cca resume <会话的 id> [@账号] [--review]`，`cost_sessions[]`、`reviews[]` 的 `resume`，PROTOCOL 2.1、6）。
    /// 旧版 cca 没有这个字段：App 不给「续接」（旧版会把 `resume` 当成启动账号的参数）
    var resume: Int?
    /// 有定时任务（PROTOCOL 9.8：`cca schedule …`、同意项 `schedule_drop`）。旧版 cca 没有这个字段：「远程会话」页没有「定时任务」、不调 `cca schedule`
    /// （旧版会把 `schedule` 当成启动账号的参数）
    var schedule: Int?
    /// 全屏显示的终端能叫会话照它排（3.9.3 起：`cca remote attach` 认 App 写进终端的 `ESC _ cca;fill=1 ESC \`，PROTOCOL 9.3）。
    /// 旧版 cca 没有这个字段：App 不写（旧的接入端会把这一句当成按键送给会话），全屏时会话照旧取各处都画得下的大小
    var remoteFill: Int?
    /// 能给会话起别名（3.9.5 起：`cca remote rename`、`remote list --json` 的 `alias`、`can_rename`，PROTOCOL 9.1、9.2）。旧版 cca 没有这个字段：
    /// App 不给「重命名…」
    var remoteRename: Int?
    /// 界面里的终端能贴图片（3.9.5 起：`cca remote attach` 认 App 写进终端的 `ESC _ cca;image=路径 ESC \`，PROTOCOL 9.3）。旧版 cca 没有这个字段：
    /// App 不写（旧的接入端会把这一句当成按键送给会话），⌘V 照旧只贴字
    var remoteImage: Int?
    /// 远程会话里能定评审的意见交不交（4.1.6 起：`remote list --json` 的会话有 `review`、`cca remote review`，PROTOCOL 9.1、9.2）。旧版 cca 没有这个字段：
    /// App 不给终端上面的「交给 …」「不交」
    var remoteReview: Int?
    /// 三种工具的会话各请谁评审（4.1.6 起：`cca codex reviewer`、`cca agy reviewer`，state 的 `config.reviewers`，PROTOCOL 2.2）。旧版 cca 没有这个字段：
    /// 设置里只给 Claude Code 的会话那一份（`config.reviewer`）
    var reviewers: Int?
    /// 评审照会话打开（4.1.28 起）：`config.reviewers` 只是选好由谁评审，启动时带 `--review` 的会话才评审（PROTOCOL 2.2、6、9.5、9.6）。旧版 cca 没有这个字段：
    /// 选了以后新启动的会话都评审，App 不给「带并行评审打开」和弹层里的「并行评审」
    var reviewLaunch: Int?
    /// 能共享会话（PROTOCOL 9.7：`cca remote share`、`cca remote unshare`，`remote list --json` 的会话有 `can_share`、`shares`、`shared`，`cca remote join` 认
    /// 共享链接）。旧版 cca 没有这个字段：App 不给「共享…」，「输入配对码…」也只认配对码
    var remoteShare: Int?
    /// 有多账号协作（PROTOCOL 9.6：`cca swarm list --json`、`cca swarm stop|clean`，开协作交给终端；`remote list --json` 的会话有 `swarm`、`turn`）。
    /// 旧版 cca 没有这个字段：App 不给「开协作…」、不按协作把会话分在一起、不调 `cca swarm`（旧版 cca 会把它当成启动账号的参数）
    var swarm: Int?
    /// 有 Team（`cca team …`，PROTOCOL 4.14；state 的 `config.teams`、账号的 `team`）；旧版 cca 没有这个字段，App 不显示 Team 的那一块、
    /// 不按 Team 筛选、不调 `cca team`（版本不是 TeamAPI.version 时也一样）
    var team: Int?
    /// 有导出、导入、修改 Team 的配置（`cca team export|import|edit`，PROTOCOL 4.14）；旧版 cca 没有这个字段，App 不给「导出配置…」
    /// 「导入配置…」「在终端里修改配置…」（旧版 cca 的 `team import` 只认 `--mine`）
    var teamConfig: Int?
    /// 有 `cca team upgrade`（升级、续费浏览器服务：选一种、在浏览器里付款，或者输激活码，PROTOCOL 4.14）；旧版 cca 没有这个字段，App 给「输入激活码…」
    var teamUpgrade: Int?
    /// 账号的浏览器会自动和云端同步，能一起备份、一起开关（`cca browser backup --all`、`cca browser sync on|off --all`，cca 4.1.1 起，PROTOCOL 4.4b）；
    /// 旧版 cca 没有这个字段，App 的「共享与同步」页没有「浏览器」
    var browserSync: Int?
    /// 「全部同步」和「全部备份」分开（`cca browser sync now --all`，cca 4.1.2 起，PROTOCOL 4.4b）：备份只做这台 Mac 管的账号（账号的 `browser.owner`），
    /// 每台设备都能同步；旧版 cca 没有这个字段，App 只给「全部备份并同步」
    var browserSyncNow: Int?
    /// 这一版 cca 是公开版还是私有版（`public` | `private`，cca 3.8.13 起，PROTOCOL 2.1：私有版是私有仓库的发布，版本号多一段编号，
    /// 从私有仓库更新，要能读它的 GitHub 令牌）；旧版 cca 没有这个字段：当作公开版
    var edition: String?
    /// 有 `cca update private [--token]`、`cca update public [--forget]`（换成私有版、换回公开版、重新输入令牌，PROTOCOL 2.1、5）；
    /// 旧版 cca 没有这个字段，App 不给这几个入口
    var editionSwitch: Int?
    /// 有官方账号三维风控、多账号关联图谱与 30 天封号墓碑防连坐（PROTOCOL 2.1、2.2：`cca [codex|agy] risk`，state 的 `config.risk`、账号的 `risk` 和顶层 `risk`）
    var risk: Int?
    /// 有 Claude 墓碑（PROTOCOL 2.1、2.2：`cca risk cemetery`，state 顶层的 `cemetery`）
    var cemetery: Int?
    /// 有每个 Claude 账号触发 SafeGuard 的次数和按次数退避的提醒（PROTOCOL 2.1、2.2：`cca risk safeguard`，state 顶层和账号的 `safeguard`、
    /// `config.risk.safeguard`）
    var safeguard: Int?
    /// 额度在 Team 的设备之间同步（PROTOCOL 2.1、3.1）：这台电脑上没登录的 Team 账号也有 `usage`，刷新它是从 Team 拿别的设备最近查到的
    var usageSync: Int?
    var ccaVersion: String?
    var devMode: Bool
    /// 缺这个字段时当作已安装（不无故显示安装引导）。
    var installed: Bool
    var selfPath: String?
    var home: String?
    var tools: [ToolID: HelloTool]
    var gui: HelloGUI?

    enum CodingKeys: String, CodingKey {
        case version, kind, api, prompt, reorder, forms, dock, cost, mail, remote, team, resume, schedule
        case installCLI = "install_cli"
        case costLine = "cost_line"
        case mailCode = "mail_code"
        case iosLogin = "ios_login"
        case remoteEnd = "remote_end"
        case remoteWeb = "remote_web"
        case remoteLaunch = "remote_launch"
        case remoteLaunchMachines = "remote_launch_machines"
        case remoteDirs = "remote_dirs"
        case remoteManage = "remote_manage"
        case remoteFill = "remote_fill"
        case remoteRename = "remote_rename"
        case remoteImage = "remote_image"
        case remoteReview = "remote_review"
        case remoteShare = "remote_share"
        case reviewers
        case reviewLaunch = "review_launch"
        case swarm
        case teamConfig = "team_config"
        case teamUpgrade = "team_upgrade"
        case browserSync = "browser_sync"
        case browserSyncNow = "browser_sync_now"
        case edition
        case editionSwitch = "edition_switch"
        case risk, cemetery, safeguard
        case usageSync = "usage_sync"
        case ccaVersion = "cca_version"
        case devMode = "dev_mode"
        case installed
        case selfPath = "self"
        case home, tools, gui
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        api = c.int(.api)
        prompt = c.int(.prompt)
        reorder = c.int(.reorder)
        forms = c.int(.forms)
        dock = c.int(.dock)
        installCLI = c.int(.installCLI)
        cost = c.int(.cost)
        costLine = c.int(.costLine)
        mail = c.int(.mail)
        mailCode = c.int(.mailCode)
        iosLogin = c.int(.iosLogin)
        remote = c.int(.remote)
        remoteEnd = c.int(.remoteEnd)
        remoteWeb = c.int(.remoteWeb)
        remoteLaunch = c.int(.remoteLaunch)
        remoteLaunchMachines = c.int(.remoteLaunchMachines)
        remoteDirs = c.int(.remoteDirs)
        remoteManage = c.int(.remoteManage)
        resume = c.int(.resume)
        schedule = c.int(.schedule)
        remoteFill = c.int(.remoteFill)
        remoteRename = c.int(.remoteRename)
        remoteImage = c.int(.remoteImage)
        remoteReview = c.int(.remoteReview)
        remoteShare = c.int(.remoteShare)
        reviewers = c.int(.reviewers)
        reviewLaunch = c.int(.reviewLaunch)
        swarm = c.int(.swarm)
        team = c.int(.team)
        teamConfig = c.int(.teamConfig)
        teamUpgrade = c.int(.teamUpgrade)
        browserSync = c.int(.browserSync)
        browserSyncNow = c.int(.browserSyncNow)
        edition = c.string(.edition)
        editionSwitch = c.int(.editionSwitch)
        risk = c.int(.risk)
        cemetery = c.int(.cemetery)
        safeguard = c.int(.safeguard)
        usageSync = c.int(.usageSync)
        ccaVersion = c.string(.ccaVersion)
        devMode = c.bool(.devMode) ?? false
        installed = c.bool(.installed) ?? true
        selfPath = c.string(.selfPath)
        home = c.string(.home)
        var t: [ToolID: HelloTool] = [:]
        for (k, v) in c.lossyDictionary(HelloTool.self, .tools) ?? [:] {
            t[ToolID(rawValue: k)] = v
        }
        tools = t
        gui = c.lossy(HelloGUI.self, .gui)
    }

    /// `cca codex …`、`cca agy …` 只有这里为真时才能调用（PROTOCOL 1）：Claude 一直能用，别的缺字段一律当作没启用。
    func enabled(_ t: ToolID) -> Bool { t == .claude || (tools[t]?.enabled ?? false) }
    /// 这一版 cca 有没有这个工具（认不认识 `cca agy …`）：Claude、Codex 一直有，Antigravity 看 hello 里有没有 `tools.agy`（3.1.0 以前的
    /// cca 没有）。和 `enabled` 不同：有、还没启用的，App 可以调 `cca agy add` 启用它（加它的第一个账号，PROTOCOL 1），装没装 agy 命令都行
    func supports(_ t: ToolID) -> Bool { t == .claude || t == .codex || tools[t] != nil }
    /// 启用了的工具（认识的），按 Claude、Codex、Antigravity 的顺序。
    var enabledTools: [ToolID] { ToolID.allKnown.filter { enabled($0) } }
    var codexEnabled: Bool { enabled(.codex) }
    /// 私有版（`edition`；没有这个字段的旧版 cca 都是公开版）
    var isPrivate: Bool { edition == "private" }
}

struct HelloTool: Decodable, Sendable, Equatable {
    var enabled: Bool
    var bin: String?

    enum CodingKeys: String, CodingKey { case enabled, bin }

    init(enabled: Bool, bin: String?) {
        self.enabled = enabled
        self.bin = bin
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = c.bool(.enabled) ?? false
        bin = c.string(.bin)
    }
}

struct HelloGUI: Decodable, Sendable, Equatable {
    var app: String?
    var appVersion: String?
    var stagedVersion: String?

    enum CodingKeys: String, CodingKey {
        case app
        case appVersion = "app_version"
        case stagedVersion = "staged_version"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        app = c.string(.app)
        appVersion = c.string(.appVersion)
        stagedVersion = c.string(.stagedVersion)
    }
}
