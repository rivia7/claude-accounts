import Foundation

/// 单引号转义：结果在 sh / bash 里原样是这个字符串（`it's` → `'it'\''s'`，空字符串 → `''`）。
func shellQuote(_ s: String) -> String {
    "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
}

/// 只有需要时才加引号（给人看、给人复制的命令）。
func shellQuoteIfNeeded(_ s: String) -> String {
    let safe = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789@%+=:,./_-")
    if !s.isEmpty, s.unicodeScalars.allSatisfy({ safe.contains($0) }) { return s }
    return shellQuote(s)
}

/// 给人看的完整命令：`cca login '工作(bob@example.com)'`。
func displayCommand(_ arguments: [String]) -> String {
    (["cca"] + arguments.map(shellQuoteIfNeeded)).joined(separator: " ")
}

/// 认识的终端：App 看这台 Mac 上装了哪些（没装的在选择列表里灰着），用户挑一个用来开账号的会话。
struct TerminalApp: Identifiable, Hashable, Sendable {
    enum Launch: Hashable, Sendable {
        /// 全自动：把 .command 文件交给它，它自己开窗口运行（声明了能打开这种文件，或者收到可执行文件时直接运行）
        case openFile
        /// 全自动：开一个新进程，参数里带上脚本（`scriptToken` 换成脚本的路径）。打开文件这条路不好用的终端：
        /// Ghostty 打开文件每次都要确认，kitty 默认也是，Alacritty、Rio、Tabby 的命令行才能指定运行什么
        case arguments([String])
        /// 半自动：它没有从外面运行命令的办法。打开它，把命令放进剪贴板，用户在它的终端里粘贴
        case paste
    }

    /// bundle id
    let id: String
    let name: String
    let launch: Launch
    /// 选它时在设置里提醒一句（比如运行前它自己要确认）
    var note: String?

    /// 全自动：不用用户再粘贴。
    var isAutomatic: Bool { launch != .paste }

    static let scriptToken = "{script}"
    static let system = TerminalApp(id: "com.apple.Terminal", name: "系统终端", launch: .openFile)
    /// 认识的终端：系统自带的排最前面，然后是全自动的第三方终端（没选过时用这里面第一个装了的），半自动的在最后。
    static let known: [TerminalApp] = [
        system,
        TerminalApp(id: "com.googlecode.iterm2", name: "iTerm2", launch: .openFile, note: "第一次运行时 iTerm2 会问要不要运行这个脚本，选不再询问就行。"),
        TerminalApp(id: "com.mitchellh.ghostty", name: "Ghostty",
                    launch: .arguments(["--quit-after-last-window-closed=true", "-e", "/bin/bash", scriptToken])),
        TerminalApp(id: "dev.warp.Warp-Stable", name: "Warp", launch: .openFile),
        TerminalApp(id: "com.github.wez.wezterm", name: "WezTerm", launch: .openFile),
        TerminalApp(id: "net.kovidgoyal.kitty", name: "kitty", launch: .arguments(["--single-instance", "/bin/bash", scriptToken])),
        TerminalApp(id: "org.alacritty", name: "Alacritty", launch: .arguments(["-e", "/bin/bash", scriptToken])),
        TerminalApp(id: "org.tabby", name: "Tabby", launch: .arguments(["run", "/bin/bash", scriptToken]), note: "每次运行前 Tabby 都会弹窗确认，30 秒内点 Run。"),
        TerminalApp(id: "com.raphaelamorim.rio", name: "Rio", launch: .arguments(["-e", "/bin/bash", scriptToken])),
        TerminalApp(id: "co.zeit.hyper", name: "Hyper", launch: .openFile),
        TerminalApp(id: "com.cmuxterm.app", name: "cmux", launch: .openFile),
        TerminalApp(id: "com.termius-dmg.mac", name: "Termius", launch: .paste),
        TerminalApp(id: "dev.commandline.waveterm", name: "Wave", launch: .paste),
    ]
}

/// 要在终端里运行的一条 cca 命令（PROTOCOL 6）：`terminal` 事件，或者 App 里“添加账号”之类的入口。
struct Handoff: Sendable, Equatable, Hashable, Identifiable {
    /// `cca` 后面的参数。
    var arguments: [String]
    /// 给人看、能直接复制进终端的完整命令（`terminal` 事件里 cca 给的 display 原样用，没给就按参数拼）。
    var display: String
    var title: String
    var message: String
    /// 在哪个文件夹里运行（账号的会话）；nil 是不换目录。
    var directory: String?
    /// 命令结束后留在 shell 里（账号的会话），而不是等按键关窗。
    var staysOpen = false
    /// 用系统自带的“终端”：App 发起的命令（登录、添加账号、配置路由器……）都是。只有账号的会话用用户选的终端；
    /// 选的终端没运行起来、用户点了改用系统自带的时，也变回这样。
    var systemTerminal = true
    /// 这条流程能在 App 里问完（提问会话，PROTOCOL 4.6）；cca 不支持时照旧走终端。
    var inApp = false
    /// 只有 cca 够新（`hello.forms`）才能在 App 里问完：旧版的这几条问的是终端里的那一套。
    var needsForms = false

    var id: String { arguments.joined(separator: "\u{1F}") }

    /// 同一条命令，说清楚在哪个 Team 的中转服务器上配对（`cca remote pair … --team 编号`）。nil 是不说（只用得了一台时）。
    func on(_ hub: RemoteHub?) -> Handoff {
        guard let hub else { return self }
        var h = self
        h.arguments += hub.arguments
        h.display = ""
        return h
    }

    /// 半自动的终端：粘贴进去运行的那一行（cca 用绝对路径，不依赖那个终端的 PATH）。
    func pasteCommand(ccaPath: String) -> String {
        let run = ([ccaPath] + arguments).map(shellQuoteIfNeeded).joined(separator: " ")
        return directory.map { "cd \(shellQuoteIfNeeded($0)) && \(run)" } ?? run
    }

    init(arguments: [String], display: String? = nil, title: String, message: String = "", inApp: Bool = false, needsForms: Bool = false) {
        self.arguments = arguments
        self.display = display ?? displayCommand(arguments)
        self.title = title
        self.message = message
        self.inApp = inApp
        self.needsForms = needsForms
    }

    init(event: TerminalEvent) {
        self.init(arguments: event.argv, display: event.display, title: "需要在终端里完成", message: event.message)
    }

    /// 在 iOS 设备上登录一个账号的那条（`login KEY --ios`）：几分钟，看得到手机的画面。
    var onPhone: Bool { arguments.contains("login") && arguments.last == "--ios" }

    /// 登录的是哪个账号（`[codex|agy] login KEY …`，在哪登录都算）；不是登录的是 nil。
    var loginAccount: AccountRef? {
        let tool = ToolID.allKnown.first { !$0.defaultPrefix.isEmpty && arguments.starts(with: $0.defaultPrefix) } ?? .claude
        let rest = arguments.dropFirst(tool.defaultPrefix.count)
        guard rest.first == "login", let key = rest.dropFirst().first else { return nil }
        return AccountRef(tool: tool, key: key)
    }

    /// 没做成时改在终端里做的那一条：在 iOS 设备上登录的换成用这台 Mac 上的浏览器（手机连不上的，在终端里再来一次还是一样），别的就是它自己。
    var afterFailure: Handoff {
        guard onPhone else { return self }
        return Handoff(arguments: arguments.dropLast() + ["--local"], title: title, message: "在这个账号专属的浏览器窗口里登录，完成后回到 cca。")
    }

    static func login(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["login", key], title: "登录 \(name)", message: "在终端里登录这个账号，完成后回到 cca。")
    }

    /// `cca login` 会先退出现在的登录，再登录一次：改过密码、登录失效、登错号时用。
    static func relogin(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["login", key], title: "重新登录 \(name)",
                message: "会先退出这个账号现在的登录，再在它专属的浏览器窗口里重新登录，完成后回到 cca。")
    }

    /// 在终端里用这个账号（`cca @账号`），从 directory 启动。review：这个会话打开并行评审（`--review`，要 `hello.review_launch`）。
    static func session(prefix: [String], key: String, name: String, directory: String, review: Bool = false) -> Handoff {
        var h = Handoff(arguments: prefix + ["@" + key] + (review ? ["--review"] : []), title: "在终端里打开 \(name)")
        h.directory = directory
        h.staysOpen = true
        h.systemTerminal = false
        return h
    }

    /// 在终端里续接以前的一个会话（`cca resume <会话的 id> [@账号] [--review]`，PROTOCOL 6）。key 是换成的账号（账号表的键），不给是它原来的那个（cca 自己认，
    /// 用不了了在终端里问）；文件夹是会话原来的，也是 cca 定的：这里不 `cd`。review 同 session
    static func resume(_ session: String, key: String? = nil, title: String, review: Bool = false) -> Handoff {
        var h = Handoff(arguments: ["resume", session] + (key.map { ["@" + $0] } ?? []) + (review ? ["--review"] : []), title: title)
        h.staysOpen = true
        h.systemTerminal = false
        return h
    }

    /// 接着看定时任务的一次运行（`cca schedule open <运行>`，PROTOCOL 9.8）：会话还开着的接上它，结束了的续接它的会话。用哪个账号、哪个文件夹是 cca 定的
    static func scheduleOpen(_ run: String, title: String) -> Handoff {
        var h = Handoff(arguments: ["schedule", "open", run], title: title)
        h.staysOpen = true
        h.systemTerminal = false
        return h
    }

    /// 开一次多账号协作（PROTOCOL 9.6）：在 directory 里运行 `cca [codex] swarm @领队 --allow 工具:账号的编号,… --max N [--review]`（review：领队的
    /// 会话打开并行评审）。cca 在终端里说明这次协作
    /// （能用的账号、队员在哪改）、问同意，同意了领队在这个终端里开始；领队退出后留在 shell 里（接着看队员的分支、合并）。和别的 App 发起的命令一样
    /// 用系统自带的终端
    static func swarm(prefix: [String], lead: String, name: String, allow: [String], max: Int, directory: String, review: Bool = false) -> Handoff {
        var h = Handoff(arguments: prefix + ["swarm", "@" + lead, "--allow", allow.joined(separator: ","), "--max", String(max)] + (review ? ["--review"] : []),
                        title: "开协作：\(name) 当领队", message: "在终端里确认队员能用的账号，同意后领队在这个终端里开始。")
        h.directory = directory
        h.staysOpen = true
        return h
    }

    static func edit(prefix: [String]) -> Handoff {
        Handoff(arguments: prefix + ["edit"], title: "编辑 \(Texts.product(prefix.first.map(ToolID.init(rawValue:)) ?? .claude)) 账号表",
                message: "在终端里用编辑器修改账号表，保存后 cca 会检查格式。", inApp: true, needsForms: true)
    }

    static func addAccount(prefix: [String], product: String) -> Handoff {
        Handoff(arguments: prefix + ["add"], title: "添加 \(product) 账号", message: "在终端里按提示添加账号并登录。", inApp: true)
    }

    static func addAPI(prefix: [String] = []) -> Handoff {
        Handoff(arguments: prefix + ["add", "api"], title: "添加第三方 API 账号", message: "在终端里填写接口地址、模型和 key（key 存进钥匙串）。", inApp: true)
    }

    /// 更换第三方 API 账号的 key；官方账号是记一把 API key 备查（record：cca 不拿它启动）。
    static func apiKey(prefix: [String], key: String, name: String, record: Bool = false) -> Handoff {
        Handoff(arguments: prefix + ["key", key], title: record ? "记录 \(name) 的 API key" : "更换 \(name) 的 API key",
                message: "在终端里输入 key，存进钥匙串。", inApp: true)
    }

    /// 给账号换上自定义代理（`cca [codex|agy] node use KEY`，`can.custom_proxy`）：粘贴代理链接（`node.custom`），cca 校验、存成自定义节点、
    /// 账号改走它；配置了路由器的接着同步（写进路由器的配置文件，要重启一次 OpenClash / ShellCrash 时在会话里先问）。
    static func customProxy(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["node", "use", key], title: "给 \(name) 换上自定义代理",
                message: "粘贴一条代理链接（socks5://、http://、vmess:// 这类分享链接），cca 校验后让这个账号改走它。",
                inApp: true, needsForms: true)
    }

    /// 导出账号浏览器的资料（`cca [codex|agy] browser export KEY 文件 --force`，cca 4.0.27 起，PROTOCOL 4.4b；要 `can.browser`）：保存面板先问过存在哪
    /// （要不要换掉已有的也问过了，所以带 `--force`），cca 在 App 里问两遍口令（`browser.export`），读出登录状态、加密写进文件；做完是 `result` 的 `browser_export`
    static func browserExport(prefix: [String], key: String, name: String, path: String) -> Handoff {
        Handoff(arguments: prefix + ["browser", "export", key, path, "--force"], title: "导出 \(name) 的浏览器资料",
                message: "在终端中输入两遍口令（输入不显示），把这个账号的登录状态和书签加密导出；在另一台 Mac 上导入时要输入这个口令。",
                inApp: true)
    }

    /// 导入另一台 Mac 导出的账号浏览器资料（`cca [codex|agy] browser import KEY 文件`）：打开面板先选好文件，cca 在 App 里问口令（`browser.pass`，不对的重问）、
    /// 说是哪台设备什么时候导出的再确认（`browser.import`），现在的先自动备份一份；做完是 `result` 的 `browser_import`
    static func browserImport(prefix: [String], key: String, name: String, path: String) -> Handoff {
        Handoff(arguments: prefix + ["browser", "import", key, path], title: "导入 \(name) 的浏览器资料",
                message: "在终端中输入导出时设的口令（输入不显示），确认后换上导入的那一份；现在的会先自动备份。",
                inApp: true)
    }

    /// 把账号专属的浏览器准备好（`cca [codex|agy] browser setup KEY`，PROTOCOL 4.4b「安装引导」）：从现在差的那一步接着走——下载安装
    ///（一个激活过的 Team 都没有时先开免费版，什么都不问）、给这个账号启用（名额满了问换下哪个还是升级，到期了的问买哪一种）；做完是 `result` 的 `browser_setup`
    static func browserSetup(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["browser", "setup", key], title: "准备 \(name) 的浏览器",
                message: "在终端中按提示做完：下载安装、给这个账号启用。", inApp: true, needsForms: true)
    }

    /// 给账号的浏览器指定机型和系统（`cca [codex|agy] browser config set KEY`，cca 4.1.0 起，PROTOCOL 4.4b；要 `browser.config.pick`）：cca 先后问机型、macOS
    /// 的版本（`browser.config_model`、`browser.config_os`，都能选「先不改」），说清楚会换成什么样、哪几台 Mac 跟着换；做完是 `result` 的 `browser_config`
    static func browserConfigSet(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["browser", "config", "set", key], title: "指定 \(name) 的机型和系统",
                message: "在终端中选机型和 macOS 的版本：网站看到的就是这样一台电脑，下次打开浏览器时生效。", inApp: true, needsForms: true)
    }

    /// 别的命令（打开网页版、账单页……）说浏览器还没准备好（`terminal` 事件的 `browser_setup`）：同一条安装引导，参数照 cca 给的（已经带着工具的前缀）
    static func browserSetup(event e: TerminalEvent) -> Handoff {
        Handoff(arguments: e.argv, display: e.display, title: "准备账号专属的浏览器", message: e.message, inApp: true, needsForms: true)
    }

    /// 浏览器还没准备好时点的「网页版」（`cca [codex|agy] web KEY` 的提问会话）：cca 先走安装引导（下载、占名额前各问一句），弄好了接着打开
    static func webSetup(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["web", key], title: "打开 \(name) 的网页版",
                message: "在终端中按提示把账号专属的浏览器准备好，接着打开网页版。", inApp: true, needsForms: true)
    }

    static func remove(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["rm", key], title: "删除 \(name)", message: "在终端里确认后删除这个账号。", inApp: true)
    }

    /// 恢复默认别名（`cca [codex|agy] rename KEY --team`，cca 3.8.6 起，PROTOCOL 4.4）：几个 Team 都给了它别名时由 cca 问用哪个（`alias.team`，
    /// 默认是现在照的那个）；做完是 `result` 的 `alias_reset`，带着新的键。只有一个时不用它（`CcaCommand.renameTeam` 带着那个 Team 的编号）
    static func aliasTeam(prefix: [String], key: String, name: String) -> Handoff {
        Handoff(arguments: prefix + ["rename", key, "--team"], title: "恢复 \(name) 的默认别名",
                message: "在终端里选用哪个 Team 给的别名：以后跟着那个 Team 改别名，登录、资料和端口都不变。", inApp: true)
    }

    /// 配置向导（`cca _onboard`，App 首次运行时引导：加入 Team → 网络出口 → 添加账号）。要 `hello.forms`；旧版 cca 没有，退回终端的 `cca install`。
    static let onboard = Handoff(arguments: ["_onboard"], title: "配置向导",
                                 message: "一步步来：有没有 Team 的邀请链接、选好网络出口、添加账号。", inApp: true, needsForms: true)
    static let routerSetup = Handoff(arguments: ["router", "setup"], title: "配置路由器", message: "在终端里按提示配置路由器。", inApp: true, needsForms: true)
    static let localSetup = Handoff(arguments: ["local", "setup"], title: "配置本机 Clash", message: "在终端里按提示配置本机的 Clash。", inApp: true, needsForms: true)
    /// 内置代理的端口池旧了（state 的 `routing.local_sync` 是 `pending`，PROTOCOL 2.2）时分流页的「现在更新」：同样是 `cca local setup`——
    /// 已经配置过内置代理时不再问，在家先从路由器拷节点定义，再让内核照现在的账号表重新加载、切好节点
    static let localRefresh = Handoff(arguments: ["local", "setup"], title: "更新本机的端口池",
                                      message: "让内置代理照现在的账号表和节点重新加载。", inApp: true, needsForms: true)
    /// 本机 UDP 走节点（`cca local udp …`，PROTOCOL 7.1）：装、换节点、删掉系统服务时系统自己弹授权框问管理员密码（不经 App）。
    static let localUDPOn = Handoff(arguments: ["local", "udp", "on"], title: "本机 UDP 走节点",
                                    message: "让这台 Mac 的 UDP 也经节点出去；系统会弹出授权框问管理员密码。", inApp: true)
    static let localUDPPick = Handoff(arguments: ["local", "udp", "pick"], title: "本机 UDP 换节点",
                                      message: "选择这台 Mac 的 UDP 经哪个节点出去；系统会弹出授权框，要求输入管理员密码。", inApp: true)
    static let localUDPOff = Handoff(arguments: ["local", "udp", "off"], title: "关闭本机 UDP 走节点",
                                     message: "这台 Mac 的 UDP 恢复直连（系统服务保留，再次打开无需密码）。", inApp: true)
    static let localUDPUninstall = Handoff(arguments: ["local", "udp", "uninstall"], title: "删除本机 UDP 走节点的系统服务",
                                           message: "系统会弹出授权框，要求输入管理员密码。", inApp: true)
    static let install = Handoff(arguments: ["install"], title: "安装 cca", message: "在终端里完成 cca 的安装。")
    /// 远程会话的配对（PROTOCOL 9.2）：这台 Mac 显示配对码 / 输入另一台机器显示的配对码。
    static let remotePair = Handoff(arguments: ["remote", "pair"], title: "显示配对码",
                                    message: "在终端里显示一个配对码，在另一台机器上输入它。", inApp: true)
    /// 和手机配对（`cca remote pair --web`，要 `hello.remote_web`）：显示给手机上的 cca App（iPhone、Android）的链接（二维码）和配对码。
    static let remotePairWeb = Handoff(arguments: ["remote", "pair", "--web"], title: "和手机配对",
                                       message: "在终端里显示给手机上的 cca App 的配对链接。", inApp: true)
    static let remoteJoin = Handoff(arguments: ["remote", "join"], title: "输入配对码",
                                    message: "在终端里输入另一台机器显示的配对码。", inApp: true)
    /// 同一条命令，cca 有会话共享时（`hello.remote_share`）：别人给的共享链接也在这里打开
    static let remoteJoinOrShare = Handoff(arguments: ["remote", "join"], title: "输入配对码或共享链接",
                                           message: "在终端里输入另一台机器显示的配对码，或者粘贴别人给你的共享链接。", inApp: true)

    /// 加入一个 Team（`cca team join`，PROTOCOL 4.14）：贴管理员给的邀请链接（`team.join`，链接不对时带着原因重问）
    static let teamJoin = Handoff(arguments: ["team", "join"], title: "加入 Team",
                                  message: "在终端里贴管理员给的邀请链接（输入不显示）。", inApp: true)

    /// 新建一个 Team（`cca team new` 不写名字，PROTOCOL 4.14）：问名字（`team.new`）。建在这台 Mac 上，它是管理员
    static let teamNew = Handoff(arguments: ["team", "new"], title: "新建 Team",
                                 message: "在终端里运行 cca team new 名字。", inApp: true, needsForms: true)

    /// 部署一个 Team 的同步服务器（`cca team deploy <Team>` 不写服务器，PROTOCOL 4.14）：问服务器地址、SSH 用户和端口（`hub.deploy`），
    /// 这台 Mac 的密钥登录不了时问密码（`hub.password`），只认密钥时给出把公钥加到服务器上的那一行（`hub.pubkey`）；装好了自动接上。
    /// 已经接着的是更新，填别的服务器是搬过去。失败页的「改在终端里完成」也用它：终端里不写服务器时 cca 先问地址、SSH 用户和端口
    static func teamDeploy(team: String) -> Handoff {
        Handoff(arguments: ["team", "deploy", team], title: "部署 Team 的同步服务器",
                message: "在终端中填写服务器地址、SSH 用户和端口，然后部署（ssh 需要的密码、私钥密码也在终端中输入）。", inApp: true, needsForms: true)
    }

    /// 删除一个 Team（这台 Mac 是它的管理员：`cca team leave <Team>`，PROTOCOL 4.14）：先问同意（`consent.team_delete`：说要经 SSH 卸掉它的
    /// 同步服务器、删掉根密钥），卸载时和部署一样，这台 Mac 的密钥登录不了时问密码（`hub.password`），只认密钥时给出加公钥那一行（`hub.pubkey`）；
    /// 卸不掉时问要不要照样删、服务器留着（`team.keep_server`）。成员退出不用它（先同意再重跑：`CcaCommand.teamLeave`）
    static func teamDelete(team: String) -> Handoff {
        Handoff(arguments: ["team", "leave", team], title: "删除 Team",
                message: "在终端中删除：先经 SSH 卸载它的同步服务器（ssh 需要的密码、私钥密码在终端中输入），再删除这台 Mac 上的根密钥。", inApp: true, needsForms: true)
    }

    /// 给一个 Team 加入口、更新这台 Mac 装的入口（建 Team 的设备：`cca team entry <Team> add [用户@主机]`，PROTOCOL 4.14「入口」）：和部署
    /// 同步服务器一样问那台机器的地址、SSH 用户和端口（`hub.deploy`），这台 Mac 的密钥登录不了时问密码（`hub.password`），只认密钥时给出
    /// 加公钥的那一行（`hub.pubkey`）；装好了登记上、发布配置。target 是这台 Mac 上次把它装到的那台：预填它，再装一次就是更新
    static func teamEntryAdd(team: String, target: String? = nil) -> Handoff {
        Handoff(arguments: ["team", "entry", team, "add"] + (target.map { [$0] } ?? []), title: target == nil ? "添加入口" : "更新入口",
                message: "在终端中填写那台机器的地址、SSH 用户和端口，然后安装（ssh 需要的密码、私钥密码也在终端中输入）。", inApp: true, needsForms: true)
    }

    /// 去掉一个入口（建 Team 的设备：`cca team entry <Team> rm <主机:端口>`）：先问同意（`consent.team_entry_rm`：说服务器不再认它、这台 Mac
    /// 装的接着经 SSH 卸载），卸载时登录不了和部署一样问密码、给出加公钥的那一行
    static func teamEntryRemove(team: String, host: String) -> Handoff {
        Handoff(arguments: ["team", "entry", team, "rm", host], title: "去掉入口",
                message: "在终端中去掉：先取消登记，这台 Mac 装的再经 SSH 卸载（ssh 需要的密码、私钥密码在终端中输入）。", inApp: true, needsForms: true)
    }

    /// 手动加上一个入口的地址（`cca team entry <Team> use` 不写地址，谁都能用）：这台 Mac 连不上服务器、手里的配置里又还没有入口时，
    /// 问管理员告诉的地址（`team.entry_use`；地址不对、经它连不上服务器时带着原因重问），通了才记下、马上同步一次
    static func teamEntryUse(team: String) -> Handoff {
        Handoff(arguments: ["team", "entry", team, "use"], title: "手动添加入口地址",
                message: "在终端里运行 cca team entry Team use https://入口地址:端口（地址由管理员提供）。", inApp: true, needsForms: true)
    }

    /// 恢复所有账号的默认别名（`cca team reset-aliases`，cca 3.8.6 起，PROTOCOL 4.14）：有账号在几个 Team 里都有别名时先问优先用哪个 Team 给的
    /// （`alias.team_all`），再列出要改的、问过（`alias.reset_all`）；做完是 `result` 的 `alias_reset`
    static let teamResetAliases = Handoff(arguments: ["team", "reset-aliases"], title: "恢复默认别名",
                                          message: "在终端里选优先用哪个 Team 给的别名，看过要改的账号再确认：以后跟着 Team 改别名，登录、资料和端口都不变。",
                                          inApp: true)

    /// 给 Team 的一个账号设收登录邮件的 Gmail（管理员：`cca team mail <Team> <账号>`，cca 3.8.0 起，PROTOCOL 4.14）：一页问 Gmail 地址
    /// （预填现在的）和它的应用专用密码（`team.mail`），cca 登录一次核对过才存（Gmail 不认、地址不对时带着原因重问）、发布；做完是 `result` 的
    /// `team_mail`。account 是 nil：默认的那个（`--default`，cca 4.1.17 起）：没单独设的账号都用它。终端里一样问（`team.mail_address`、`team.mail_password`）
    static func teamMail(team: String, account: String?) -> Handoff {
        Handoff(arguments: ["team", "mail", team, account ?? "--default"], title: account == nil ? "默认收登录邮件的 Gmail" : "收登录邮件的 Gmail",
                message: "在终端中填写收 \(account ?? "这个 Team 的账号")的登录邮件的 Gmail 地址和它的应用专用密码（输入不显示）；核对过后加密发给拿到\(account == nil ? "这些" : "这个")账号的设备。",
                inApp: true, needsForms: true)
    }

    /// 给 Team 的一个 ChatGPT、Antigravity 账号设登录密码（管理员：`cca team password <Team> <工具:邮箱>`，cca 3.8.9 起，PROTOCOL 4.14）：一页问两遍
    /// 密码（`team.password`），存上、发布（跟着配置加密发给拿到这个账号的设备，那里登录它时在专属的 Chrome 里自动填）；做完是 `result` 的
    /// `team_password`。终端里一样问（`team.password_new`、`team.password_again`）
    static func teamPassword(team: String, tool: ToolID, email: String) -> Handoff {
        Handoff(arguments: ["team", "password", team, "\(tool.rawValue):\(email)"], title: "登录密码",
                message: "在终端中输入 \(email) 的登录密码（输入不显示，要输两遍）；加密发给拿到这个账号的设备，登录时在它专属的 Chrome 里自动填。",
                inApp: true, needsForms: true)
    }

    /// 给 Team 的一个账号指定登录用的 iPhone（管理员：`cca team ios <Team> <账号>`，cca 4.1.11 起，PROTOCOL 4.14）：一页问 Swipt 里的设备名
    /// （`team.ios_device`，预填现在的），存上、发布；做完是 `result` 的 `team_ios`
    static func teamIOS(team: String, account: String) -> Handoff {
        Handoff(arguments: ["team", "ios", team, account], title: "登录用的 iPhone",
                message: "在终端中填写 \(account) 在哪台 iPhone 上登录（Swipt 里的设备名）；发给拿到这个账号的设备。", inApp: true, needsForms: true)
    }

    /// 各台设备怎么连那些 iPhone（`cca team ios <Team> --host`）：一页问手机接在哪台 Mac 上和怎么连它（`team.ios_host`，和 `ios setup` 一样的几项），都能不写；
    /// 写了设备解析程序的接着问它在哪台机器上（`team.ios_resolver`）
    static func teamIOSHost(team: String) -> Handoff {
        Handoff(arguments: ["team", "ios", team, "--host"], title: "怎么连登录用的 iPhone",
                message: "在终端中填写手机接着的那台 Mac 的 SSH 地址、Swipt 配置目录和设备解析程序；各台设备用自己的 SSH 密钥连它。", inApp: true, needsForms: true)
    }

    /// 激活一个 Team 的浏览器服务（`cca team activate <Team>`，PROTOCOL 4.14）：还没激活的开免费版，什么都不问；到期了的先和授权网关对一遍，
    /// 还是到期就问买哪一种（`team.upgrade`）。code：直接输激活码（`--code`，`team.activate_code`：旧版 cca 的升级、续上）。做完是 `result` 的 `team_activated`
    static func teamActivate(team: String, code: Bool) -> Handoff {
        Handoff(arguments: ["team", "activate", team] + (code ? ["--code"] : []), title: code ? "输入激活码" : "激活浏览器服务",
                message: code ? "在终端中输入激活码（输入不显示）。" : "在终端中激活：免费版不用填什么，到期了的选一种续上。", inApp: true, needsForms: true)
    }

    /// 升级、续费一个 Team 的浏览器服务（`cca team upgrade <Team>`，要 `hello.team_upgrade`，PROTOCOL 4.14）：选一种（`team.upgrade`），cca 用系统默认的
    /// 浏览器打开付款页、等着付好（`team.pay`）；有激活码的也在这里输。做完是 `result` 的 `team_activated`
    static func teamUpgrade(team: String) -> Handoff {
        Handoff(arguments: ["team", "upgrade", team], title: "升级、续费",
                message: "在终端中选买哪一种，付款页在浏览器里打开；有激活码的也在这里输入。", inApp: true, needsForms: true)
    }

    /// 给 Team 的一个账号重新生成浏览器配置（`cca team browser-config <Team> new 工具:邮箱`，PROTOCOL 4.14）：问要什么样的电脑
    /// （`team.browser_model`，默认随机），发布给拿到这个账号的 Mac；做完是 `result` 的 `team_browser_config`
    static func teamBrowserConfigNew(team: String, account: TeamAccount) -> Handoff {
        Handoff(arguments: ["team", "browser-config", team, "new", account.spec], title: "重新生成浏览器配置",
                message: "在终端中给 \(account.email) 选一种电脑。", inApp: true, needsForms: true)
    }

    /// 在终端里用编辑器改一个 Team 的配置（`cca team edit <Team>`，要 `hello.team_config`，PROTOCOL 4.14）：存盘退出以后 cca 列出会改什么、
    /// 问过再换、发布。编辑器在终端里，不在 App 里问
    static func teamEdit(team: String) -> Handoff {
        Handoff(arguments: ["team", "edit", team], title: "修改 Team 的配置",
                message: "在终端里用编辑器改这个 Team 的配置（存盘退出以后列出会改什么，问过你再换、发布）。")
    }

    /// 用官方安装脚本装 claude / codex / agy 命令（`cca [codex|agy] install-cli`，`hello.install_cli`）：先直连，不通时问过再经内置代理装。
    static func installCLI(prefix: [String], tool: ToolID) -> Handoff {
        Handoff(arguments: prefix + ["install-cli"], title: "安装 \(Texts.cliCommand(tool)) 命令",
                message: "在终端中用官方安装脚本安装；直连失败时会询问是否经内置代理安装。安装后回到 cca。")
    }
    static let update = Handoff(arguments: ["update"], title: "更新 cca", message: "在终端里把 cca 更新到最新版本。")

    /// 换成私有版、重新输入私有仓库的 GitHub 令牌（`cca update private [--token]`，cca 3.8.13 起，PROTOCOL 2.1、5）：提问会话问令牌（`update.token`，
    /// 只在还没存、`--token`、GitHub 不认存着的了时问），cca 拿它要一次私有仓库的发布列表，认了才存进钥匙串；做完是 `result` 的 `edition`，
    /// 换了版本的接着照 5 换上同版本的 App。要 `hello.edition_switch`
    static func updatePrivate(token: Bool) -> Handoff {
        Handoff(arguments: ["update", "private"] + (token ? ["--token"] : []), title: token ? "私有版的 GitHub 令牌" : "换成私有版",
                message: "在终端中输入能读私有仓库的 GitHub 令牌（输入不显示），cca 核对后存进钥匙串，再换成私有仓库最新的私有版。",
                inApp: true)
    }

    /// 配置邮箱助手（`cca [codex|agy] mail setup [--account]`，PROTOCOL 4.11）：account 为 nil 时配默认（Claude、ChatGPT、Antigravity 的
    /// 账号共用；tool 是从哪种账号的页面点的，cca 照它说明），否则给这个账号单独配一个 Gmail（覆盖默认，按邮箱记：同一个邮箱的几种账号共用）。
    /// 要 `hello.mail`（旧版 cca 没有，不走终端）；ChatGPT、Antigravity 的账号另要 `hello.mail_code`（3.8.0 的 cca 只认 Claude 的）
    static func mailSetup(account: AccountRef?, tool: ToolID = .claude) -> Handoff {
        if let account {
            return Handoff(arguments: account.tool.defaultPrefix + ["mail", "setup", "--account", account.key],
                           title: "为这个账号单独配置邮箱",
                           message: "填收它的登录邮件的 Gmail 地址和应用专用密码（只给这个账号用，覆盖默认；同一个邮箱的 Claude、ChatGPT、Gemini 账号共用）。应用专用密码只存进这台 Mac 的钥匙串。",
                           inApp: true, needsForms: true)
        }
        return Handoff(arguments: tool.defaultPrefix + ["mail", "setup"],
                       title: "配置默认邮箱",
                       message: "填收登录邮件的 Gmail 地址和应用专用密码（Claude、ChatGPT、Gemini 的账号默认共用）。各账号把邮箱转发到这个 Gmail，cca 按收件人认是哪个账号。应用专用密码只存进这台 Mac 的钥匙串。",
                       inApp: true, needsForms: true)
    }

    /// 为一个账号登记「信任转发中转」（`cca [codex|agy] mail trust-forwarder KEY`，PROTOCOL 4.11）：问过中转域名后登记（按邮箱记）。
    /// 这是**不安全**的开关——中转服务重签了邮件，cca 没法再验发件方（Anthropic、OpenAI、Google）的签名，只能信这个域名。要 `hello.mail`，没有不走终端。
    static func mailTrustForwarder(account: AccountRef) -> Handoff {
        Handoff(arguments: account.tool.defaultPrefix + ["mail", "trust-forwarder", account.key],
                title: "信任一个转发中转",
                message: "填中转服务的域名（比如 relay.example.com）。登记后，发件人是这个域名、收件人是本账号的登录邮件也会被当成真的——只有在你清楚这个中转可信时才开。",
                inApp: true, needsForms: true)
    }

    /// 配置全局 Swipt iOS 远程设备连接与解析器（`cca [codex|agy] ios setup`，PROTOCOL 4.15）。
    static func iosSetup(tool: ToolID = .claude) -> Handoff {
        Handoff(arguments: tool.defaultPrefix + ["ios", "setup"],
                title: "配置 iOS 远程设备连接",
                message: "设置 Swipt 控机 SSH、配置目录或自动按账号匹配设备的外部解析程序（Claude、ChatGPT、Gemini 的账号共用）。",
                inApp: true, needsForms: true)
    }

    /// 给一个账号绑定 Swipt iOS 登录设备（`cca [codex|agy] ios bind KEY`，PROTOCOL 4.15）。
    static func iosBind(account: AccountRef, name: String) -> Handoff {
        Handoff(arguments: account.tool.defaultPrefix + ["ios", "bind", account.key],
                title: "给 \(name) 绑定 iOS 设备",
                message: "填写 Swipt 里登记的 iPhone 设备名与浏览器（Apple 邮箱默认 Safari，其余默认 Chrome；同一个邮箱的三种工具共用）。",
                inApp: true, needsForms: true)
    }

    /// 通过配好的远程 iOS 设备完成登录（`cca [codex|agy] login KEY --ios`，PROTOCOL 4.15）：全程在 App 提问会话里执行，遇手机验证码时暂停等用户点继续。
    static func iosLogin(prefix: [String], key: String, name: String, relogin: Bool) -> Handoff {
        Handoff(arguments: prefix + ["login", key, "--ios"],
                title: relogin ? "在 iOS 设备上重新登录 \(name)" : "在 iOS 设备上登录 \(name)",
                message: "通过 Swipt 在对应的 iPhone 上打开登录页并自动回传授权码，完成后回到 cca。",
                inApp: true)
    }

    /// 强制在终端里用本机浏览器登录（`cca [codex|agy] login KEY --local`，账号默认开了 iOS 登录时仍可手动选它）。
    static func localLogin(prefix: [String], key: String, name: String, relogin: Bool) -> Handoff {
        Handoff(arguments: prefix + ["login", key, "--local"],
                title: relogin ? "重新登录 \(name)" : "登录 \(name)",
                message: "会先退出这个账号现在的登录，再在它专属的浏览器窗口里重新登录，完成后回到 cca。")
    }
}

enum TerminalHandoff {
    /// `~/Library/Caches/local.cca.app/handoff/`
    static func defaultDirectory() -> URL {
        let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Caches")
        return caches.appendingPathComponent("local.cca.app/handoff", isDirectory: true)
    }

    /// `.command` 文件的内容：bash；补好 PATH；去掉会让 cca 自作主张的变量；进要求的文件夹；逐个加了单引号运行命令；
    /// 结束时等按任意键再关窗口（账号的会话留在 shell 里，这个窗口接着能用）。文件一开始就挪走再删掉（bash 已经打开了它，
    /// 照样往下读；这样中途关窗口也不会留下文件）。挪走这一步和 App 的 `reclaim` 抢同一个 rename：App 收回了就不运行，
    /// 不会换了终端又跑一遍。dockTidy：cca 有 `_dock-tidy`（`hello.dock`）时，系统终端退出后去掉程序坞里它留下的图标。
    static func script(_ h: Handoff, ccaPath: String, dockTidy: Bool = false) -> String {
        let command = ([ccaPath] + h.arguments).map(shellQuote).joined(separator: " ")
        let enter = h.directory.map { dir in
            "cd -- \(shellQuote(dir)) || { echo \(shellQuote("打不开这个文件夹：" + dir)); cca_wait_close; exit 1; }\n"
        } ?? ""
        let finish = h.staysOpen ? """
        if [ "$status" -ne 0 ]; then echo "命令结束（退出码 ${status}）。"; fi
        exec "${SHELL:-/bin/zsh}" -l

        """ : """
        if [ "$status" -eq 0 ]; then echo "完成。回到 cca App 会自动刷新。"; else echo "命令结束（退出码 ${status}）。"; fi
        if [ -t 0 ]; then cca_wait_close; fi
        exit "$status"

        """
        return """
        #!/bin/bash
        # cca App 的终端交接：运行一次就删掉
        mv -- "$0" "$0.run" 2>/dev/null || exit 0
        rm -f -- "$0.run"
        export PATH="${PATH:-/usr/bin:/bin:/usr/sbin:/sbin}:$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin"
        unset CCA_TTY CCA_YES CCA_GRANT CCA_EVENTS CCA_RO CCA_SKIP_CHECK CCA_GUI CCA_PROMPT
        cca_tidy=\(dockTidy ? shellQuote(ccaPath) : "''")
        \(waitClose)
        \(enter)printf '%s\\n\\n' \(shellQuote("$ " + h.display))
        \(command)
        status=$?
        echo
        \(finish)
        """
    }

    /// 等按键，按了就关窗口。系统自带的“终端”进程结束后默认留着窗口（[进程已完成]，配置文件里的“当 shell 退出时”），要自己关：
    /// 趁脚本还在跑（busy）认出窗口的 id（已经结束的窗口还报着原来的 tty，新窗口会重用这个号，只按 tty 认可能认错）。
    /// 认出来就在后台（setsid：关窗口、退出“终端”都不影响它）等脚本结束：按了键、点了关闭、^C 都算，经一根管道（脚本退出时写端关上，
    /// 不轮询）。然后等 shell 退出、关这个窗口；“终端”没有别的窗口了（别的标签页、用户自己的窗口、最小化的都算）就退出它，免得它一直开在程序坞里；
    /// cca 够新时（`cca_tidy` 是 cca 的路径）再交给 `cca _dock-tidy`，去掉程序坞「最近使用的 App」里它留下的图标：它只是把活交给 cca 的
    /// 后台小 App 就退出（从这个窗口里起的进程都算“终端”的下属，还活着时重启的程序坞会把“终端”又加回去，所以这里什么都不能留下）。
    /// 窗口里还有别的标签页时不关（AppleScript 关不了单个标签页）。Terminal 发给自己的 Apple Event 不用授权（实测）；认不出、发不了就照旧留着窗口。
    /// “终端”已经退出了（用户按了 ⌘Q）就不再找它：`tell` 会把它重新打开。
    private static let waitClose = #"""
    cca_wait_close() {
    	local window="" p c tpid="" tapp="" as close
    	if [ "${TERM_PROGRAM:-}" = Apple_Terminal ]; then
    		window=$(perl -e 'alarm 3; exec @ARGV' osascript -e 'on run argv' -e 'tell application "Terminal"' \
    			-e 'repeat with w in windows' \
    			-e 'if (count of tabs of w) is 1 and tty of tab 1 of w is item 1 of argv and busy of tab 1 of w then return id of w' \
    			-e 'end repeat' -e 'end tell' -e 'end run' "$(tty)" 2>/dev/null)
    		p=$PPID
    		while [ "${p:-0}" -gt 1 ] 2>/dev/null; do
    			c=$(ps -o comm= -p "$p" 2>/dev/null)
    			case "$c" in */Contents/MacOS/Terminal) tpid=$p tapp=${c%/Contents/MacOS/Terminal}; break ;; esac
    			p=$(ps -o ppid= -p "$p" 2>/dev/null | tr -d ' ')
    		done
    	fi
    	if [ -n "$window" ]; then
    		as='on run argv
    	set i to (item 1 of argv) as integer
    	if application "Terminal" is not running then return ""
    	tell application "Terminal"
    		repeat 50 times
    			if not (exists window id i) then exit repeat
    			if not busy of tab 1 of window id i then
    				close window id i
    				exit repeat
    			end if
    			delay 0.1
    		end repeat
    		if (count of windows) > 0 then return ""
    		quit
    	end tell
    	return "quit"
    end run'
    		close='cat >/dev/null
    [ "$(osascript -e "$1" "$2" 2>/dev/null)" = quit ] && [ -n "$3" ] && [ -n "$5" ] && exec "$5" _dock-tidy "$4" "$3"'
    		exec 7> >(exec perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV' /bin/bash -c "$close" cca-close "$as" "$window" "$tpid" "$tapp" "$cca_tidy" >/dev/null 2>&1)
    	fi
    	read -r -s -n 1 -p "按任意键关闭…" _; echo
    }
    """#

    /// 收回还没运行的交接脚本（选的终端没运行它）：true 表示收回了，它不会再被运行；false 表示已经开始运行了（或者已经没了）。
    static func reclaim(_ url: URL) -> Bool {
        let taken = url.appendingPathExtension("cancelled")
        guard rename(url.path, taken.path) == 0 else { return false }
        try? FileManager.default.removeItem(at: taken)
        return true
    }

    /// 写好 `.command` 文件（755），返回它的位置；打开它（用选好的终端）由 App 做。
    static func write(_ handoff: Handoff, ccaPath: String, directory: URL = defaultDirectory(), dockTidy: Bool = false) throws -> URL {
        let fm = FileManager.default
        try fm.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        cleanup(directory: directory)
        let url = directory.appendingPathComponent("cca-\(UUID().uuidString.prefix(8)).command")
        let text = script(handoff, ccaPath: ccaPath, dockTidy: dockTidy)
        try Data(text.utf8).write(to: url, options: .atomic)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: url.path)
        return url
    }

    /// 删掉放了很久的文件（交接文件：“终端”没打开它；运行日志、事件文件：App 中途退出留下的）。
    static func cleanup(directory: URL, olderThan age: TimeInterval = 3600, now: Date = Date(),
                        extensions: Set<String> = ["command", "run"]) {
        let fm = FileManager.default
        guard let items = try? fm.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.contentModificationDateKey]) else { return }
        for u in items where extensions.contains(u.pathExtension) {
            let m = (try? u.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate ?? now
            if now.timeIntervalSince(m) > age { try? fm.removeItem(at: u) }
        }
    }
}
