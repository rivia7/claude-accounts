import Foundation

/// 问用户同不同意（PROTOCOL 4.2）。App 里是 NSAlert；测试里按剧本回答。
protocol Prompter: Sendable {
    func confirm(_ consent: ConsentEvent) async -> Bool
    /// 同意的办法不止一种的（`choices`）：用户选的那一种的授权，不同意是 nil
    func choose(_ consent: ConsentEvent) async -> String?
}

extension Prompter {
    func choose(_ consent: ConsentEvent) async -> String? { await confirm(consent) ? consent.grant : nil }
}

/// 移除邮箱助手设置的范围（`cca mail forget`，PROTOCOL 4.11）：只移这个账号单独配的（改回默认）/ 只移默认（各账号单独配的留着）。
enum MailForgetScope: String, Sendable, Hashable {
    case account
    case `default`
}

/// 移除 iOS 远程设备登录设置的范围（`cca ios forget`，PROTOCOL 4.15）。
enum IOSForgetScope: Sendable, Hashable {
    /// 一个账号绑定的设备 | 这台 Mac 上自己配的怎么连手机（`--default`）| 不再运行这个 Team 的设备解析程序（`--team <编号>`，cca 4.1.13 起）
    case account, `default`, team(String)
}

/// 改 Team 的「登录用的 iPhone」里不用问的几样（`cca team ios <Team> …`，PROTOCOL 4.14）
enum TeamIOSChange: Sendable, Hashable {
    /// 不再给一个账号指定
    case off(account: String)
    /// 怎么连那些手机整份照这台 Mac 上的设置写（cca 4.1.13 起）
    case fromHere
    /// 各台设备点「登录…」时默认走不走手机（cca 4.1.13 起）
    case auto(Bool)

    var arguments: [String] {
        switch self {
        case .off(let account): return [account, "off"]
        case .fromHere: return ["--from-here"]
        case .auto(let on): return ["--auto", on ? "on" : "off"]
        }
    }
}

/// 会改东西的 cca 命令（带事件文件、走重跑流程）。
enum CcaCommand: Sendable, Hashable {
    case usage(ToolID, key: String?)
    /// 自动刷新用量：只查到期的这几个账号，低优先级，最多同时查两个。
    case usagePoll(ToolID, keys: [String])
    case check(ToolID, key: String?)
    /// 自动检测出口：只测到期的这几个账号，低优先级。
    case checkPoll(ToolID, keys: [String])
    case app(ToolID, key: String)
    case web(ToolID, key: String)
    /// 控制台的账单页（`cca [codex] billing KEY`）：每月 API 额度和余额在那里看，检查和网页版一样。
    case billing(ToolID, key: String)
    /// claude.ai 的用量页（`cca limit-resets KEY`）：Claude 账号的重置次数和到期日在那里看，检查和网页版一样。
    case limitResets(ToolID, key: String)
    case routerSync
    /// 「更新并重新打开」的第一步：下载校验好和 cca 同版本的 App，先放着（PROTOCOL 5）。
    case guiUpdate
    /// 账号表按这个顺序排（`cca [codex] reorder 账号…`）：只改先后，端口、路由器都不动。
    case reorder(ToolID, keys: [String])
    /// 改别名（`cca [codex] rename KEY 新别名`，新别名是 - 时去掉别名）：stdout 是新的键。
    case rename(ToolID, key: String, alias: String)
    /// 恢复默认别名（`cca [codex|agy] rename KEY --team 编号`，cca 3.8.6 起，PROTOCOL 4.4）：带着账号的 `team_aliases` 里那个 Team 的编号，不问；
    /// stdout 是新的键。几个 Team 都给了它别名时不用它，走提问会话（`Handoff.aliasTeam`：cca 问用哪个）
    case renameTeam(ToolID, key: String, team: String)
    /// 重置额度（`cca codex reset KEY --json`，PROTOCOL 4.5）：要同意（reset_credit），stdout 是 kind=reset 的文档。
    case reset(ToolID, key: String)
    /// 「更新并重新打开」之前先把 cca 更新到这个版本（`cca update 版本号`，PROTOCOL 5.1）。
    case update(String)
    /// 换回公开版（`cca update public [--forget]`，cca 3.8.13 起，PROTOCOL 5）：换成公开仓库最新的正式版（比现在的私有版旧也换）；forget：顺带删掉
    /// 存着的私有仓库的 GitHub 令牌。做完是 `result` 的 `edition`，cca 换了版本的接着照 5 换上同版本的 App。要 `hello.edition_switch`
    case updatePublic(forget: Bool)
    /// 检查更新（`cca update --check --json`，PROTOCOL 5.1）：只读、要联网，stdout 是 kind=update 的文档；查不了时看 fail 事件。
    case updateCheck
    /// 客户端（Claude、ChatGPT、Gemini 桌面版，终端里的 Claude Code、Codex、Antigravity）更新：检查不安装，安装需经过绑定 token 的 consent。
    /// install：用户允许了自动更新（ClientUpdatesDoc.autoInstall），这次检查可能顺带装上：要跑完为止（runsToCompletion）。
    case clientCheck(force: Bool, install: Bool = false)
    case clientMode(automatic: Bool)
    /// 允许自动更新（`cca clients auto-install on|off --json`）：打开时连自动检查一起打开。
    case clientAutoInstall(enabled: Bool)
    case clientInstall(token: String)
    /// 账号连着的设备（`cca [codex] devices KEY --json`，PROTOCOL 3.4）：只读、要联网。auto 是账号页开着时的定时刷新（低优先级）。
    case devices(ToolID, key: String, auto: Bool)
    /// 这个工具里经服务器同步的全部官方账号连着的设备（`cca [codex|agy] devices --json`，不写账号）：总览用它标出别的设备上在用的账号。
    /// 定时、低优先级
    case devicesAll(ToolID)
    /// 读这个账号存的 API key（`cca [codex] key KEY --show`，PROTOCOL 4.10）：stdout 原样是 key。**输出只经内存里的管道**，
    /// 不能是 runsToCompletion（那种的 stdout 写进文件）；用完马上丢，不进被观察的状态、不进提示、不进读屏。
    case keyShow(ToolID, key: String)
    /// 删掉官方账号记下的 API key（`cca [codex] key KEY --forget`）：要同意（key_forget，默认不同意）。
    case keyForget(ToolID, key: String)
    /// 统计折合金额（`cca cost sync [--now] --json`，PROTOCOL 3.5）：不带工具前缀（一次统计 Claude 和 Codex），stdout 是 kind=cost_sync
    /// 的文档，金额本身在 `_gui state` 里。manual 是用户点的「刷新」：带 `--now`（上次同步失败了也不等重试的时间）、不降优先级；
    /// 定时的低优先级。全局一次一个。
    case costSync(manual: Bool)
    /// Claude App 里的 Code 会话开始时记不记下 App 登录的账号（`cca cost hook on|off`）：改共享的 ~/.claude/settings.json，
    /// 打开时 cca 先问同意（`consent.cost_hook`）。
    case costHook(on: Bool)
    /// cca 启动的会话显示不显示本次金额和额度（`cca cost line on|off`，PROTOCOL 3.5）：只改 config.json，不用同意；
    /// 之后启动的会话才照它。要 `hello.cost_line`
    case costLine(on: Bool)
    /// Codex 的自动审查按哪个模型的价格折算（`cca cost review 模型`，PROTOCOL 3.5）：只改 config.json，不用同意；换了 cca 在后台从头
    /// 重新统计一遍（不等它）。要 state 的 `config.cost_review`
    case costReview(model: String)
    /// 在账号的浏览器里打开某封登录邮件（`cca mail open KEY --msg 文件夹:uid:uidvalidity`，PROTOCOL 4.11）：
    /// cca 重新取这封、再核对、打开里面的链接；要跑完为止，进 `launch:` 闸门。mail 只给 Claude。
    case mailOpen(ToolID, key: String, msg: String)
    /// 移除邮箱助手设置（`cca mail forget`，PROTOCOL 4.11）：account 时 key 是账号的键，default 时 key 是 nil。
    case mailForget(ToolID, key: String?, scope: MailForgetScope)
    /// 关掉一个账号的「信任转发中转」（`cca mail trust-forwarder KEY off`，PROTOCOL 4.11）：快速改 config.json，emit `mail_ready`。
    /// 开启是不安全操作，走 `Handoff.mailTrustForwarder`（要问域名、要同意）；关闭没有风险，直接跑。
    case mailTrustForwarderOff(ToolID, key: String)
    /// 开关 iOS 远程设备自动登录（`cca [codex|agy] ios auto on|off [--account KEY]`，PROTOCOL 4.15）。
    case iosAuto(ToolID, key: String?, on: Bool)
    /// 移除 iOS 远程设备登录设置（`cca [codex|agy] ios forget [--account KEY | --default | --team <Team>]`，PROTOCOL 4.15）。
    case iosForget(ToolID, key: String?, scope: IOSForgetScope)
    /// 照 Team 写的怎么连手机来（`cca [codex|agy] ios import <Team>`，cca 4.1.13 起，PROTOCOL 4.15）：先和 Team 同步一次（账号表跟着变时可能同步
    /// 路由器），要运行它的设备解析程序、要去掉这台 Mac 上自己配的时要同意（`ios_import`），emit `ios_ready`
    case iosImport(ToolID, team: String)
    /// 在 iOS 设备上登录时显不显示手机的实时画面（`cca [codex|agy] ios setup --screen on|off`，cca 4.1.11 起，PROTOCOL 4.15）：这台 Mac 上的
    /// 账号都照它，只改 config.json，emit `ios_ready`。要 state 的 `config.ios_login.screen`
    case iosScreen(ToolID, on: Bool)
    /// 登录的脚本没走完时请谁看着屏幕接着做（`cca [codex|agy] ios setup --helper 账号|ask|off`，cca 4.1.13 起，PROTOCOL 4.15）：和上面那个一样是这台 Mac 上
    /// 的账号共用的，只改 config.json，emit `ios_ready`。要 state 的 `config.ios_login.helper`
    case iosHelper(ToolID, IOSHelper)
    /// 测试这个账号对应的远程 iOS 设备连通性（`cca [codex|agy] ios test KEY`，PROTOCOL 4.15）。
    case iosTest(ToolID, key: String)
    /// 时区跟出口（`cca [codex|agy] tz KEY on|off`，cca 3.9.3 起）：只改 config.json，不用同意，emit `exit_tz`；之后打开的浏览器和 App 才照它。
    /// 要账号的 `can.exit_tz`
    case exitTz(ToolID, key: String, on: Bool)
    /// 模型检测（`cca [codex|agy] fingerprint KEY --json`，PROTOCOL 3.6）：要账号的 `can.fingerprint`。经账号的出口在交互会话里出几道题，
    /// 一个账号几分钟、用掉一点额度；不用同意，结论记进账号目录（之后的 `state` 里账号的 `fingerprint`）
    case fingerprint(ToolID, key: String)
    /// 模型检测的阈值（`cca [codex|agy] fingerprint threshold 百分比`，cca 3.9.20 起）：回答像要的模型的比例不到多少算疑似降智，每种工具一个；
    /// 只改 config.json，emit `fp_threshold`。要 state 的 `config.fingerprint_threshold`
    case fpThreshold(ToolID, percent: Int)
    /// 备份账号浏览器的资料（`cca [codex|agy] browser backup KEY`，cca 4.0.27 起，PROTOCOL 4.4b）：要账号的 `can.browser`、它的 Chrome 关着；不用同意，
    /// emit `browser_backup`。跑完为止（复制到一半停下会留下半份，cca 下次清掉）
    case browserBackup(ToolID, key: String)
    /// 用一份备份换掉账号浏览器现在的资料（`cca [codex|agy] browser restore KEY 编号`）：要同意（`browser_restore`，范围是账号和这份备份），
    /// 现在的先自动备份一份；emit `browser_restore`。跑完为止
    case browserRestore(ToolID, key: String, backup: String)
    /// 把账号浏览器的资料加密存到 Team 的云端、从云端恢复（`cca [codex|agy] browser push|pull KEY`；恢复要同意：`browser_pull`）
    case browserPush(ToolID, key: String)
    case browserPull(ToolID, key: String)
    /// 账号的浏览器改用 Team 给它定的配置，或者换回这台 Mac 自己原来的（`cca [codex|agy] browser config team|own KEY`）：要同意（`browser_config`，范围是账号
    /// 和换成哪一份）；只改账号目录里的记录，下次打开它的浏览器时生效。emit `browser_config`
    case browserConfig(ToolID, key: String, team: Bool)
    /// 账号的浏览器跟不跟着自动更新内核（`cca [codex|agy] browser kernel auto on|off KEY`，cca 4.1.0 起）：只改账号目录里的记录，不用同意，
    /// emit `browser_kernel`。要账号的 `browser.kernel`
    case browserKernelAuto(ToolID, key: String, on: Bool)
    /// 账号的浏览器在这台 Mac 上自动和云端同步没有（`cca [codex|agy] browser sync on|off KEY`，cca 4.1.1 起）：只改账号目录里的记录，不用同意，emit `browser_sync`。
    /// 要账号的 `browser.sync`；browserSyncAll 是三种工具云端存得上的账号一起改（`--all`，没有工具的前缀，要 `hello.browser_sync`）
    case browserSync(ToolID, key: String, on: Bool)
    case browserSyncAll(on: Bool)
    /// 「全部备份」（`cca browser backup --all`，要 `hello.browser_sync`）：三种工具用过浏览器的账号一个个备份，有云端备份的也存一份到云端，浏览器开着的跳过。
    /// 有 `hello.browser_sync_now` 的 cca 只做这台 Mac 管的账号（`browser.owner`），没有的叫「全部备份并同步」。没有工具的前缀，不用同意，emit `browser_backup_all`；
    /// 有的没备份成是 fail `browser_backup_part`（别的照样做完）
    case browserBackupAll
    /// 「全部同步」（`cca browser sync now --all`，要 `hello.browser_sync_now`）：存得了云端的账号现在就和云端同步一遍（自动的那一份），在这台 Mac 上关了自动同步的不动。
    /// 没有工具的前缀，不用同意，emit `browser_sync_now`；有的没同步成是 fail `browser_sync_part`（别的照样做完）
    case browserSyncNow
    /// 「立即同步」：只同步一个账号的（`cca [codex|agy] browser sync now KEY`，也要 `hello.browser_sync_now`）。emit、fail 和「全部同步」一样，带着账号
    case browserSyncOne(ToolID, key: String)
    /// 官方账号的会话限制（`cca session-limits 项 数`，cca 4.0.22 起）：单账号同时运行几个、新建的频率，0 是不限；只改 config.json，
    /// emit `session_limits`。要 state 的 `config.session_limits`。和工具无关，没有前缀
    case sessionLimit(key: String, value: Int)
    /// 官方账号风控策略与封号墓碑防连坐（`cca [codex|agy] risk set|unmute|banned|unban`，PROTOCOL 2.2、4.1）
    case riskIntercept(on: Bool)
    /// 哪种工具的官方账号查风控（`cca risk set claude|codex|agy on|off`：不带工具前缀，工具写在后面）。要 state 的 `config.risk` 有这一项
    case riskWatch(ToolID, on: Bool)
    /// Claude 账号触发 SafeGuard 以后提不提醒（`cca risk set safeguard on|off`）。要 state 的 `config.risk` 有这一项
    case riskSafeguard(on: Bool)
    case riskKnob(key: String, value: Int)
    case riskDefault
    case riskUnmute(ToolID?, target: String?)
    case riskBan(ToolID, key: String)
    case riskUnban(ToolID, target: String)
    /// 标一个 Claude 账号的套餐（pro、max、ultra）、来源（own、bought），给「Claude 墓碑」分组对比；cca 说不准是哪个 Team 给的，选它属于哪个（Team 的编号）
    /// （`cca risk mark 账号|记录编号 plan|source|team 值`）。值是空的是清掉标记（`default`）。要 `state.cemetery` 有 `by_plan`，emit `risk_mark`
    case riskMark(String, CemeteryMarkItem, String)
    /// 并行评审请哪个账号（`cca [codex|agy] reviewer 工具:账号|off`）：第一项是评哪种工具的会话——Claude Code 的没有前缀（`cca reviewer`，
    /// 要 state 的 `config.reviewer`），Codex、Antigravity 的前缀是它们的（`cca codex|agy reviewer`，4.1.6 起：要 `hello.reviewers` 和 `config.reviewers`）。
    /// 账号是另外两种工具的。只改 config.json，emit `reviewer`
    case reviewer(ToolID, ReviewerChoice)
    /// 换并行评审的模型、思考强度、快速模式（`cca [codex|agy] reviewer --model …`、`--effort …`、`--fast on|off`；`default` 是改回默认的）：同上。
    /// 要那一份的 `choices`；那种工具的会话没开评审时 cca 不收
    case reviewerKnob(ToolID, ReviewerKnob)
    /// 账号的节点先连到哪个中转（`cca relay use 节点|direct --team 编号 --router|--local`，PROTOCOL 2.5）：name 是 state 的 `config.relay` 里中转的名字，
    /// 或者 `RelayTeam.direct`（网络直连）。只切内核里的策略组，不断开会话；路由器上还没有配进去时要先同步，可能要重载（先问）。要 `config.relay`
    case relayUse(team: String, place: RelayPlace, name: String)
    /// 账号的节点在几个 Team 里都要经中转连时，优先用哪个 Team 的中转（`cca relay prefer 编号 --router|--local`）：另一边还没选过的也照它。路由器上要重载
    /// 一次才生效（先问）。要那个 Team 的 `prefer`（`config.relay`）
    case relayPrefer(team: String, place: RelayPlace)
    /// 给走 Cloudflare 的中转测速、换成最快的几个优选 IP（`cca relay speedtest 节点 …`）：在账号走的那条路上测（路由器上的就在路由器上跑），
    /// 最多用 90 MB 流量。路由器上要重载一次才生效（先问）：同意以后重跑这一条，cca 不再测一遍
    case relaySpeed(team: String, place: RelayPlace, node: String)
    /// 自己填一个中转的优选 IP（`cca relay ip 节点 IP…`）；空的是不用优选 IP（`off`）
    case relayIPs(team: String, place: RelayPlace, node: String, ips: [String])
    /// 测各个中转、优选 IP 和经中转的节点通不通、多快（`cca relay test --json`）：不改东西，要联网
    case relayTest(RelayPlace)
    /// 可以接入的会话和配对过的机器（`cca remote list [--local] --json`，PROTOCOL 9.1）：只读。local：只要这台 Mac 上的（不联网）；
    /// auto 是这一页开着时的定时刷新（低优先级）。和工具无关，没有前缀。
    case remoteList(local: Bool, auto: Bool)
    /// 远程会话的开关（`cca remote on|off`）。
    case remoteSwitch(on: Bool)
    /// 「远程会话」的另外两个开关（`cca remote inline|lan on|off`，PROTOCOL 9.2）：要 9.1 的 `inline` / `lan` 不是 nil（4.0.2 起）。
    case remoteSetting(RemoteSetting, on: Bool)
    /// 配对的那台机器能对这台 Mac 的会话做什么（`cca remote allow <配对的 id> control|view|none`）。
    case remoteAllow(peer: String, access: RemoteAccess)
    /// 取消配对（`cca remote unpair <配对的 id>`）。
    case remoteUnpair(peer: String)
    /// 结束一个会话（`cca remote end <会话的 id>`，PROTOCOL 9.2：这台 Mac 上的，别的机器上的要 `can_end`）：等于关掉它的终端。cca 先发
    /// `consent.remote_end`（范围是这个会话的 id），同意了重跑才结束；等会话真的结束了才返回。要 `hello.remote_end`。
    case remoteEnd(session: String)
    /// 给一个会话起别名（`cca remote rename <会话的 id> <别名>`，PROTOCOL 9.2）：这台 Mac 上的、别的机器上能操作的都行；别名记在会话的宿主那里，
    /// 各处都照它显示。空的是去掉。不用同意。要 `hello.remote_rename` 和会话的 `can_rename`。
    case remoteRename(session: String, alias: String)
    /// 定一个会话里并行评审等着的意见交不交给会话里的模型（`cca remote review <会话的 id> pass|decline [意见的编号…]`，PROTOCOL 9.2，4.1.6 起）：
    /// 这台 Mac 上的、别的机器上能操作的 Codex、Antigravity 会话；编号是 9.1 的 `review.items[].id`（没写是等着的全部）。交的等会话的模型接着做时带去。
    /// 不用同意。要 `hello.remote_review` 和会话的 `review`
    case remoteReview(session: String, send: Bool, ids: [Int])
    /// 让一个会话的并行评审从头开始（`cca remote review <会话的 id> new`，PROTOCOL 9.2，4.1.6 起）：它的对话不接着了，下一轮起一个新的。这台 Mac 上的、
    /// 别的机器上能操作的会话，三种工具的都行；要 `hello.remote_review` 和会话的 `review.by`（开着评审）。不用同意
    case remoteReviewNew(session: String)
    /// 一个会话的共享（`cca remote share <会话的 id> --json`，PROTOCOL 9.7）：能共享给 Team 里的哪几台设备（要问 Team 的服务器）、现在共享给了谁。只读。
    /// 要 `hello.remote_share` 和会话的 `can_share`（下面三条也是）。
    case remoteShares(session: String)
    /// 共享给 Team 里的几台设备（`cca remote share <会话的 id> <设备的编号…> --for <多久> [--control]`）：只能看的不问；能操作的 cca 先发
    /// `consent.remote_share`，同意了重跑。已经共享给它的换成这次说的。
    case remoteShare(session: String, to: [String], life: RemoteShareLife, control: Bool)
    /// 给 Team 外面的人一个链接（`cca remote share <会话的 id> --link --for <多久> --json`）：只能看。cca 先发 `consent.remote_share`。stdout 是
    /// `RemoteShareLinkDoc`，里面有一次性的配对码：**输出只经内存里的管道**（不能是 runsToCompletion）
    case remoteShareLink(session: String, life: RemoteShareLife)
    /// 停止共享（`cca remote unshare <共享的编号 | 会话的 id>`）：写会话的 id 是它的全部共享；写别人共享给这台 Mac 的那个编号是不再显示它。不用同意
    case remoteUnshare(id: String)
    /// 远程启动用的模板（`cca remote template list --json`，PROTOCOL 9.4）：只读、不联网。要 `hello.remote_launch`。
    case remoteTemplates
    /// 存一个模板（`cca remote template add --name … --tool … [--dir …] [--replace <编号>] [--model …] [--effort …] [--fast on|off] --args-line …`）：
    /// dir 是绝对路径；空的是不写文件夹（启动时从授权目录里挑一个项目，要 `hello.remote_dirs`）。replace 是改的那一个的编号（新建是 nil）。model、effort、fast 是另外设的模型、思考强度、快速模式（nil 是不设，照工具自己的；
    /// 模板的文档里有 `choices` 时才给：旧版 cca 不认）。swarmAllow、swarmMax：「协作」圈给队员的账号（`工具:账号的编号`）、最多几个队员
    /// （`--swarm-allow`、`--swarm-max`，要 `hello.swarm`；nil、空的是不带协作）。账号不在模板里（3.7.10 起：起会话时挑）、模板不分 Team（不给 --team）。
    /// cca 校验（文件夹在不在，参数能不能起交互的会话，模型这几项对不对、和参数重不重复，圈的账号在不在），不行时 `fail` 说原因
    case remoteTemplateSave(name: String, tool: ToolID, dir: String, argsLine: String, replace: String?, model: String? = nil, effort: String? = nil,
                            fast: Bool? = nil, swarmAllow: [String]? = nil, swarmMax: Int? = nil)
    /// 删掉一个模板（`cca remote template rm <编号>`）。
    case remoteTemplateRemove(id: String)
    /// 添加、去掉一个授权目录（`cca remote dirs add|rm <绝对路径>`，PROTOCOL 9.4）：没写文件夹的模板，启动的那一头从授权目录里挑一个项目。
    /// 不用同意。要 `hello.remote_dirs`。
    case remoteDirs(add: Bool, path: String)
    /// 这台手机能不能用这台 Mac 上的模板新建会话（`cca remote allow <配对的 id> launch on|off`）：打开时 cca 先发 `consent.remote_launch`
    /// （范围是配对的 id），同意了重跑。
    case remoteLaunch(peer: String, on: Bool)
    /// 这台手机能不能在手机上管理这台 Mac（`cca remote allow <配对的 id> manage on|off`）：打开时 cca 先发 `consent.remote_manage`
    /// （范围是配对的 id），同意了重跑。要 `hello.remote_manage`。
    case remoteManage(peer: String, on: Bool)
    /// 在配对过的另一台机器上启动时能挑哪些项目（`cca remote projects <配对的 id> --json`，PROTOCOL 9.5）：cca 进那台机器的启动器问它，stdout 是
    /// `RemoteProjectsDoc`。只读。模板的 `pick` 是 true 时才用得着。
    case remoteProjects(peer: String)
    /// 用配对过的另一台机器上的模板在那台机器上新建会话（`cca remote launch <配对的 id> <模板的编号> --digest <摘要> --size <列>x<行>
    /// [--dir <项目>] [--account <账号的编号>] [--review] [--line <开场白>] --json`，PROTOCOL 9.5）：cca 进那台机器的启动器、等它起好、等新会话在服务器上登记好，
    /// stdout 是 `RemoteLaunchStartDoc`；那台机器不起时 `fail` 说原因，它启动前发现了风险的先发 `consent.risk_conflict`，同意了重跑。account：挑的账号（`peer_launchers[].accounts[].id`；那台机器上的
    /// cca 是旧版时是 nil）。dir：挑的项目（`RemoteProjectsDoc.dirs` 里的一个；模板的 `pick` 是 true 时才有）。review：这个会话打开并行评审（要
    /// `peer_launchers[].reviews` 里有模板的工具）。要 `hello.remote_launch_machines`。
    case remoteStart(peer: String, template: String, digest: String, cols: Int, rows: Int, line: String?, account: String? = nil, dir: String? = nil,
                     review: Bool = false)
    /// 这台 Mac 上的多账号协作（`cca swarm list --json`，PROTOCOL 9.6）：只读、不联网（问一遍各队员的会话宿主）。要 `hello.swarm`。
    /// 和工具无关，没有前缀。
    case swarmList
    /// 结束整个协作或者一个队员（`cca swarm stop <协作的编号> [<队员的名字>]`，9.6）：等于关掉它们的终端，worktree、分支留着。cca 先发
    /// `consent.swarm_stop`（范围是协作的编号，一个队员时是「编号:名字」），同意了重跑才结束。要 `hello.swarm`。
    case swarmStop(id: String, worker: String?)
    /// 清掉结束了的协作留下的 worktree 和分支（`cca swarm clean <协作的编号>`，9.6；有没提交的改动、有新提交的留着）：cca 先发
    /// `consent.swarm_clean`。还在进行的 cca 直接 `fail`。要 `hello.swarm`。
    case swarmClean(id: String)
    /// 一次协作的看板（`cca swarm board <协作的编号> --json`，9.6）：只读、不联网，最多 200 条（多了给最新的）。要 `hello.swarm`。
    case swarmBoard(id: String)
    /// 看板上一条和它的全文（`cca swarm board <协作的编号> --entry <编号> --json`）：只读
    case swarmBoardEntry(id: String, n: Int)
    /// 判别器的偏好表（`cca swarm route --show --json`，9.6）：只读
    case swarmRoute
    /// 改偏好表的一类（`cca swarm route --set <类> [<工具:模型>,…]`；没有模型是不排先后）：只改 ~/.cca/swarm-route.json，不用同意
    case swarmRouteSet(kind: String, models: [String])
    /// 偏好表回到 cca 默认的（`cca swarm route --reset`）：不用同意
    case swarmRouteReset
    /// 这台 Mac 上的定时任务（`cca schedule list --json`，PROTOCOL 9.8）：任务、每个任务最近几次、现成的任务。只读、不联网、不查额度。要 `hello.schedule`（下面几条
    /// 都是）。和工具无关，没有前缀
    case scheduleList
    /// 一次运行，它最后说的话是全文（`cca schedule log <运行> --json`）：只读
    case scheduleLog(run: String)
    /// 现在会用哪个账号（`cca schedule pick <模板>|--tool <工具> [--account <账号>] --json`）：太旧的额度先重新查，最多 4 个账号
    case schedulePick(ScheduleSession, account: String?)
    /// 加一个、改一个定时任务（`cca schedule add|edit <任务> 选项…`，选项见 `ScheduleDraft.options`）：不用同意，emit `schedule_updated`
    case scheduleSave(task: String?, options: [String])
    /// 打开、关掉一个任务（`cca schedule on|off <任务>`）
    case scheduleSwitch(task: String, on: Bool)
    /// 删掉一个任务和它的记录（`cca schedule rm <任务>`；界面先问过）：还没合并的分支留在仓库里
    case scheduleRemove(task: String)
    /// 现在就跑一次（`cca schedule run <任务>`）：起了就回来，不等它做完
    case scheduleRun(task: String)
    /// 一次运行的改动合进仓库现在的分支（`cca schedule merge <运行>`：只在这台 Mac 上，不推送）；不要了（`cca schedule drop <运行>`：先发 `consent.schedule_drop`，
    /// 范围是运行的编号，同意了重跑才删分支）
    case scheduleMerge(run: String)
    case scheduleDrop(run: String)
    /// 一个 Team 的设备和配置（`cca team devices <Team> --json`，PROTOCOL 4.14；只有管理员的设备问得到）：和服务器对一遍，可能发布。
    /// auto：这一页看得见时自己查的（低优先级）
    case teamDevices(team: String, auto: Bool)
    /// 各个 Team 同步一次配置（`cca team sync`）：同步到新的，账号表马上照它改、同步路由器
    case teamSync
    /// 退出一个 Team（`cca team leave <编号>`）：要同意（成员是 team_leave，管理员是 team_delete，范围是 Team 的编号，默认不同意）
    case teamLeave(team: String)
    /// 给一台设备发邀请（`cca team invite <Team> <名字> --accounts …`）：stdout 一行是邀请链接，它是那台设备的密钥。
    /// **输出只经内存里的管道**（不能是 runsToCompletion）
    case teamInvite(team: String, label: String, accounts: String)
    /// 移除一台设备、撤回邀请（`cca team revoke <Team> <设备编号>`）：要同意（team_revoke，范围是设备编号，默认不同意）
    case teamRevoke(team: String, device: String)
    /// 授予 / 收回一台设备的管理员身份（`cca team admin <Team> add|remove <设备编号>`，cca 3.6.15 起；只有建 Team 的设备能）：要同意
    /// （team_admin_add / team_admin_remove，范围是设备编号，默认不同意）
    case teamAdmin(team: String, device: String, add: Bool)
    /// 改一台设备能用哪些账号（`cca team grant <Team> <设备编号> all | none | +工具:邮箱 | -工具:邮箱 …`）
    case teamGrant(team: String, device: String, changes: [String])
    /// 给一台设备改名字（`cca team rename <Team> <设备编号> <新名字>`）：加入了的，它在服务器上的名字跟着改
    case teamRename(team: String, device: String, name: String)
    /// 定一个账号走哪个节点（`cca team map <Team> <工具> <邮箱> <节点>`；节点写 `-` 是从这个 Team 里去掉这个账号）
    case teamMap(team: String, tool: ToolID, email: String, node: String)
    /// 改一个账号在这个 Team 里的别名（`cca team alias <Team> <工具:邮箱> <新别名>`：别名按工具记，只改这个工具里的）
    case teamAlias(team: String, account: String, alias: String)
    /// 锁定（解开）这个 Team 里账号的别名，再发布（`cca team alias Team --lock|--unlock`）
    case teamAliasLock(team: String, on: Bool)
    /// Team 给的 Claude 账号信任哪些转发中转（`cca team forwarder <Team> [<账号>] <域名…>`，一个域名都没有时是 `off`：不再信任；cca 3.7.11 起，
    /// `team devices --json` 有 `mail_forwarders` 时才有）。account：单独给这个账号的（邮箱；cca 3.8.0 起，有 `account_forwarders` 时才有），
    /// 它信任的是给每个账号的加上单独给它的。比现在宽了要同意（team_forwarders，范围是 Team 的编号和改完以后整份的摘要，默认不同意），
    /// 改完发布、这台设备马上同步一次、照它对一遍账号表
    case teamForwarders(team: String, account: String? = nil, domains: [String])
    /// 不再给 Team 的一个账号设收登录邮件的 Gmail（`cca team mail <Team> <账号> off`，cca 3.8.0 起，`team devices --json` 有 `account_gmail`
    /// 时才有；不用同意；有默认的也不给它）：发布，拿到这个账号的设备改回它们自己配的，这台设备马上同步一次。account 是 nil：不要默认的了
    /// （`--default off`，cca 4.1.17 起，有 `default_gmail` 时才有）。设、改是提问会话（`Handoff.teamMail`：要问应用专用密码）
    case teamMailOff(team: String, account: String?)
    /// 一个账号改用默认的收登录邮件的 Gmail（`cca team mail <Team> <账号> --default`，cca 4.1.17 起，不用同意）：单独设的、说过不用的都去掉
    case teamMailDefault(team: String, account: String)
    /// 不再给 Team 的一个 ChatGPT、Antigravity 账号设登录密码（`cca team password <Team> <工具:邮箱> off`，cca 3.8.9 起，`team devices --json` 有
    /// `login_passwords` 时才有；不用同意）：发布，拿到这个账号的设备登录时改回自己输，这台设备马上同步一次。设、改是提问会话（`Handoff.teamPassword`：要问密码）
    case teamPasswordOff(team: String, tool: ToolID, email: String)
    /// 改 Team 的「登录用的 iPhone」（`cca team ios <Team> <账号> off | --from-here | --auto on|off`，cca 4.1.11 起，`team devices --json` 有
    /// `ios_login` 时才有；不用同意）：发布给拿到账号的设备，这台设备马上同步一次。指定手机、自己填怎么连是提问会话（`Handoff.teamIOS`、`teamIOSHost`）
    case teamIOS(team: String, TeamIOSChange)
    /// 把这个 Team 的配置导出成 JSON 文件（`cca team export <Team> <文件> --force`，要 `hello.team_config`）：保存面板问过要不要换掉已有的，
    /// 所以总是带 --force；文件里有节点的密钥（cca 写成只有自己能读）
    case teamExport(team: String, path: String)
    /// 照文件整份换掉这个 Team 的配置（`cca team import <Team> <文件>`）：要同意（team_config，范围是 Team 的编号和文件的摘要；要去掉账号时默认不同意），
    /// 换好以后发布、账号表照它对一遍
    case teamImport(team: String, path: String)
    /// Team 的浏览器服务（PROTOCOL 4.14；管理员的设备）：给账号启用、移出独立浏览器（`cca team browser-profile <Team> add|rm 工具:邮箱`）、把一个账号的名额换给
    /// 另一个（`swap 换下的 换上的`）；给账号定的浏览器配置用这台 Mac 现在的那一份（`cca team browser-config <Team> set 工具:邮箱`）。改完和授权网关对一遍、发布
    case teamBrowserProfile(team: String, account: String, on: Bool)
    case teamBrowserSwap(team: String, out: String, new: String)
    case teamBrowserConfigSet(team: String, account: String)
    /// Team 不再分配、这台设备本来就有的账号删除还是保留（`cca team dropped delete|keep 工具:邮箱…`，cca 3.9.6 起、delete 3.9.18 起，PROTOCOL 4.14）：
    /// 账号的 `team_dropped` 不是 nil 才有。删除：cca 先要同意（`consent.dropped_delete`），和 `cca rm` 一样退出登录、删掉登录凭证和账号目录，
    /// 可能同步路由器；保留：以后算这台设备自己的账号，不再问
    case teamDropped(delete: Bool, accounts: [String])

    var tool: ToolID? {
        switch self {
        case .usage(let t, _), .usagePoll(let t, _), .check(let t, _), .checkPoll(let t, _), .app(let t, _), .web(let t, _), .billing(let t, _), .limitResets(let t, _), .rename(let t, _, _), .renameTeam(let t, _, _), .reorder(let t, _), .reset(let t, _), .devices(let t, _, _), .devicesAll(let t), .keyShow(let t, _), .keyForget(let t, _), .mailOpen(let t, _, _), .mailForget(let t, _, _), .mailTrustForwarderOff(let t, _), .iosAuto(let t, _, _), .iosForget(let t, _, _), .iosImport(let t, _), .iosScreen(let t, _), .iosHelper(let t, _), .iosTest(let t, _), .exitTz(let t, _, _), .fingerprint(let t, _), .fpThreshold(let t, _), .browserBackup(let t, _), .browserRestore(let t, _, _), .browserPush(let t, _), .browserPull(let t, _), .browserConfig(let t, _, _), .browserKernelAuto(let t, _, _), .browserSync(let t, _, _), .browserSyncOne(let t, _): return t
        // Claude Code 的会话的评审没有前缀（`cca reviewer`）；Codex、Antigravity 的是 `cca codex|agy reviewer`，那种工具没启用时不跑
        case .reviewer(let t, _), .reviewerKnob(let t, _): return t == .claude ? nil : t
        case .riskBan(let t, _), .riskUnban(let t, _): return t
        case .riskUnmute(let t, _): return t
        case .riskMark: return .claude
        case .routerSync, .guiUpdate, .update, .updatePublic, .updateCheck, .clientCheck, .clientMode, .clientAutoInstall, .clientInstall, .browserSyncAll, .browserBackupAll, .browserSyncNow,
             .costSync, .costHook, .costLine, .costReview, .sessionLimit, .riskIntercept, .riskWatch, .riskSafeguard, .riskKnob, .riskDefault, .relayUse, .relayPrefer, .relaySpeed, .relayIPs, .relayTest, .remoteList, .remoteSwitch, .remoteSetting, .remoteAllow, .remoteUnpair, .remoteEnd, .remoteRename, .remoteReview, .remoteReviewNew, .remoteShares, .remoteShare, .remoteShareLink, .remoteUnshare,
             .remoteTemplates, .remoteTemplateSave, .remoteTemplateRemove, .remoteDirs, .remoteLaunch, .remoteManage, .remoteProjects, .remoteStart,
             .teamDevices, .teamSync, .teamLeave, .teamInvite, .teamRevoke, .teamAdmin, .teamGrant, .teamRename, .teamMap, .teamAlias, .teamAliasLock,
             .teamForwarders, .teamMailOff, .teamMailDefault, .teamPasswordOff, .teamIOS, .teamExport, .teamImport, .teamDropped, .teamBrowserProfile, .teamBrowserSwap, .teamBrowserConfigSet,
             .swarmList, .swarmStop, .swarmClean, .swarmBoard, .swarmBoardEntry, .swarmRoute, .swarmRouteSet, .swarmRouteReset,
             .scheduleList, .scheduleLog, .schedulePick, .scheduleSave, .scheduleSwitch, .scheduleRemove, .scheduleRun, .scheduleMerge, .scheduleDrop: return nil
        }
    }

    var key: String? {
        switch self {
        case .usage(_, let k), .check(_, let k): return k
        case .app(_, let k), .web(_, let k), .billing(_, let k), .limitResets(_, let k), .rename(_, let k, _), .renameTeam(_, let k, _), .reset(_, let k), .devices(_, let k, _), .keyShow(_, let k), .keyForget(_, let k), .mailOpen(_, let k, _), .mailTrustForwarderOff(_, let k), .exitTz(_, let k, _), .fingerprint(_, let k), .browserBackup(_, let k), .browserRestore(_, let k, _), .browserPush(_, let k), .browserPull(_, let k), .browserConfig(_, let k, _), .browserKernelAuto(_, let k, _), .browserSync(_, let k, _), .browserSyncOne(_, let k): return k
        case .mailForget(_, let k, _), .iosAuto(_, let k, _), .iosForget(_, let k, _): return k
        case .iosTest(_, let k), .riskBan(_, let k): return k
        case .usagePoll, .checkPoll, .reorder, .devicesAll, .iosImport, .iosScreen, .iosHelper, .fpThreshold, .browserSyncAll, .browserBackupAll, .browserSyncNow, .routerSync, .guiUpdate, .update, .updatePublic, .updateCheck, .clientCheck, .clientMode,
             .clientAutoInstall, .clientInstall, .costSync, .costHook, .costLine, .costReview, .sessionLimit, .riskIntercept, .riskWatch, .riskSafeguard, .riskKnob, .riskDefault, .riskUnmute, .riskUnban, .riskMark, .reviewer, .reviewerKnob, .relayUse, .relayPrefer, .relaySpeed, .relayIPs, .relayTest, .remoteList, .remoteSwitch, .remoteSetting, .remoteAllow, .remoteUnpair, .remoteEnd, .remoteRename, .remoteReview, .remoteReviewNew, .remoteShares, .remoteShare, .remoteShareLink, .remoteUnshare,
             .remoteTemplates, .remoteTemplateSave, .remoteTemplateRemove, .remoteDirs, .remoteLaunch, .remoteManage, .remoteProjects, .remoteStart,
             .teamDevices, .teamSync, .teamLeave, .teamInvite, .teamRevoke, .teamAdmin, .teamGrant, .teamRename, .teamMap, .teamAlias, .teamAliasLock,
             .teamForwarders, .teamMailOff, .teamMailDefault, .teamPasswordOff, .teamIOS, .teamExport, .teamImport, .teamDropped, .teamBrowserProfile, .teamBrowserSwap, .teamBrowserConfigSet,
             .swarmList, .swarmStop, .swarmClean, .swarmBoard, .swarmBoardEntry, .swarmRoute, .swarmRouteSet, .swarmRouteReset,
             .scheduleList, .scheduleLog, .schedulePick, .scheduleSave, .scheduleSwitch, .scheduleRemove, .scheduleRun, .scheduleMerge, .scheduleDrop: return nil
        }
    }

    /// 后台的活：低优先级运行。
    var isBackground: Bool {
        switch self {
        case .usagePoll, .checkPoll, .clientCheck(force: false, install: _), .devices(_, _, auto: true), .devicesAll,
             .costSync(manual: false), .remoteList(local: _, auto: true), .teamDevices(team: _, auto: true): return true
        default: return false
        }
    }

    var extraEnvironment: [String: String] {
        // CCA_USAGE_POLL：这是后台定时刷新，值是 App 的进程号（cca 记下要同意、没查成，给手机上这台 Mac 的一栏；App 退出了就不算，PROTOCOL 3.1）
        if case .usagePoll = self { return ["CCA_USAGE_JOBS": "2", "CCA_USAGE_POLL": String(ProcessInfo.processInfo.processIdentifier)] }
        return [:]
    }

    /// `cca` 后面的参数（工具的前缀见 ToolID.defaultPrefix）。
    var arguments: [String] {
        let prefix = tool?.defaultPrefix ?? []
        switch self {
        case .usage(_, let k): return prefix + ["usage"] + (k.map { [$0] } ?? []) + ["--json"]
        case .usagePoll(_, let keys): return prefix + ["usage"] + keys + ["--json"]
        case .check(_, let k): return prefix + ["check"] + (k.map { [$0] } ?? []) + ["--json"]
        case .checkPoll(_, let keys): return prefix + ["check"] + keys + ["--json"]
        case .app(_, let k): return prefix + ["app", k]
        case .web(_, let k): return prefix + ["web", k]
        case .billing(_, let k): return prefix + ["billing", k]
        case .limitResets(_, let k): return prefix + ["limit-resets", k]
        case .routerSync: return ["router", "sync"]
        case .guiUpdate: return ["gui", "update"]
        case .rename(_, let k, let a): return prefix + ["rename", k, a]
        case .renameTeam(_, let k, let team): return prefix + ["rename", k, "--team", team]
        case .reorder(_, let keys): return prefix + ["reorder"] + keys
        case .reset(_, let k): return prefix + ["reset", k, "--json"]
        case .update(let v): return ["update", v]
        case .updatePublic(let forget): return ["update", "public"] + (forget ? ["--forget"] : [])
        case .updateCheck: return ["update", "--check", "--json"]
        case .clientCheck(let force, _): return ["clients", "check"] + (force ? ["--force"] : []) + ["--json"]
        case .clientMode(let automatic): return ["clients", "mode", automatic ? "auto" : "off", "--json"]
        case .clientAutoInstall(let enabled): return ["clients", "auto-install", enabled ? "on" : "off", "--json"]
        case .clientInstall(let token): return ["clients", "install", token, "--json"]
        case .devices(_, let k, _): return prefix + ["devices", k, "--json"]
        case .devicesAll: return prefix + ["devices", "--json"]
        case .keyShow(_, let k): return prefix + ["key", k, "--show"]
        case .keyForget(_, let k): return prefix + ["key", k, "--forget"]
        case .costSync(let manual): return ["cost", "sync"] + (manual ? ["--now"] : []) + ["--json"]
        case .costHook(let on): return ["cost", "hook", on ? "on" : "off"]
        case .costLine(let on): return ["cost", "line", on ? "on" : "off"]
        case .costReview(let m): return ["cost", "review", m]
        case .sessionLimit(let k, let v): return ["session-limits", k, String(v)]
        case .riskIntercept(let on): return ["risk", "set", "intercept", on ? "on" : "off"]
        case .riskWatch(let t, let on): return ["risk", "set", t.rawValue, on ? "on" : "off"]
        case .riskSafeguard(let on): return ["risk", "set", "safeguard", on ? "on" : "off"]
        case .riskKnob(let k, let v): return ["risk", "set", k, String(v)]
        case .riskDefault: return ["risk", "set", "default"]
        case .riskUnmute(let t, let target):
            return prefix + ["risk", "unmute"] + (target.map { [$0] } ?? []) + (t == nil ? ["--all"] : [])
        case .riskBan(_, let k): return prefix + ["risk", "banned", k]
        case .riskUnban(_, let target): return prefix + ["risk", "unban", target]
        case .riskMark(let who, let item, let value): return prefix + ["risk", "mark", who, item.rawValue, value.isEmpty ? "default" : value]
        case .reviewer(_, let c): return prefix + ["reviewer", c.argument]
        case .reviewerKnob(_, let k): return prefix + ["reviewer"] + k.arguments
        case .relayUse(let t, let p, let n): return ["relay", "use", n, "--team", t, "--" + p.rawValue]
        case .relayPrefer(let t, let p): return ["relay", "prefer", t, "--" + p.rawValue]
        case .relaySpeed(let t, let p, let n): return ["relay", "speedtest", n, "--team", t, "--" + p.rawValue]
        case .relayIPs(let t, let p, let n, let ips): return ["relay", "ip", n] + (ips.isEmpty ? ["off"] : ips) + ["--team", t, "--" + p.rawValue]
        case .relayTest(let p): return ["relay", "test", "--json", "--" + p.rawValue]
        case .mailOpen(_, let k, let msg): return prefix + ["mail", "open", k, "--msg", msg]
        case .mailForget(_, let k, let scope):
            switch scope {
            case .account: return prefix + ["mail", "forget", "--account", k ?? ""]
            case .default: return prefix + ["mail", "forget", "--default"]
            }
        case .mailTrustForwarderOff(_, let k): return prefix + ["mail", "trust-forwarder", k, "off"]
        case .iosAuto(_, let k, let on):
            return prefix + ["ios", "auto", on ? "on" : "off"] + (k.map { ["--account", $0] } ?? [])
        case .iosForget(_, let k, let scope):
            switch scope {
            case .account: return prefix + ["ios", "forget", "--account", k ?? ""]
            case .default: return prefix + ["ios", "forget", "--default"]
            case .team(let team): return prefix + ["ios", "forget", "--team", team]
            }
        case .iosImport(_, let team): return prefix + ["ios", "import", team]
        case .iosScreen(_, let on): return prefix + ["ios", "setup", "--screen", on ? "on" : "off"]
        case .iosHelper(_, let who): return prefix + ["ios", "setup", "--helper", who.argument]
        case .iosTest(_, let k): return prefix + ["ios", "test", k]
        case .exitTz(_, let k, let on): return prefix + ["tz", k, on ? "on" : "off"]
        case .fingerprint(_, let k): return prefix + ["fingerprint", k, "--json"]
        case .fpThreshold(_, let p): return prefix + ["fingerprint", "threshold", String(p)]
        case .browserBackup(_, let k): return prefix + ["browser", "backup", k]
        case .browserRestore(_, let k, let b): return prefix + ["browser", "restore", k, b]
        case .browserPush(_, let k): return prefix + ["browser", "push", k]
        case .browserPull(_, let k): return prefix + ["browser", "pull", k]
        case .browserConfig(_, let k, let team): return prefix + ["browser", "config", team ? "team" : "own", k]
        case .browserKernelAuto(_, let k, let on): return prefix + ["browser", "kernel", "auto", on ? "on" : "off", k]
        case .browserSync(_, let k, let on): return prefix + ["browser", "sync", on ? "on" : "off", k]
        case .browserSyncAll(let on): return ["browser", "sync", on ? "on" : "off", "--all"]
        case .browserBackupAll: return ["browser", "backup", "--all"]
        case .browserSyncNow: return ["browser", "sync", "now", "--all"]
        case .browserSyncOne(_, let k): return prefix + ["browser", "sync", "now", k]
        case .remoteList(let local, _): return ["remote", "list"] + (local ? ["--local"] : []) + ["--json"]
        case .remoteSwitch(let on): return ["remote", on ? "on" : "off"]
        case .remoteSetting(let s, let on): return ["remote", s.rawValue, on ? "on" : "off"]
        case .remoteAllow(let peer, let access): return ["remote", "allow", peer, access.rawValue]
        case .remoteUnpair(let peer): return ["remote", "unpair", peer]
        case .remoteEnd(let session): return ["remote", "end", session]
        case .remoteRename(let session, let alias): return ["remote", "rename", session, alias]
        case .remoteReview(let session, let send, let ids): return ["remote", "review", session, send ? "pass" : "decline"] + ids.map(String.init)
        case .remoteReviewNew(let session): return ["remote", "review", session, "new"]
        case .remoteShares(let session): return ["remote", "share", session, "--json"]
        case .remoteShare(let session, let to, let life, let control):
            return ["remote", "share", session] + to + ["--for", life.rawValue] + (control ? ["--control"] : [])
        case .remoteShareLink(let session, let life): return ["remote", "share", session, "--link", "--for", life.rawValue, "--json"]
        case .remoteUnshare(let id): return ["remote", "unshare", id]
        case .remoteTemplates: return ["remote", "template", "list", "--json"]
        case .remoteTemplateSave(let name, let tool, let dir, let argsLine, let replace, let model, let effort, let fast, let swarmAllow, let swarmMax):
            // 参数是弹层里的那一行字，原样交给 cca 拆（照 shell 的写法；拆不开的 cca 说原因）：放在最后，没有参数也写。模板不分 Team：不给 --team
            let swarm = swarmAllow.flatMap { $0.isEmpty ? nil : $0 }
                .map { ["--swarm-allow", $0.joined(separator: ",")] + (swarmMax.map { ["--swarm-max", String($0)] } ?? []) } ?? []
            return ["remote", "template", "add", "--name", name, "--tool", tool.rawValue] + (dir.isEmpty ? [] : ["--dir", dir])
                + (replace.map { ["--replace", $0] } ?? []) + (model.map { ["--model", $0] } ?? []) + (effort.map { ["--effort", $0] } ?? [])
                + (fast.map { ["--fast", $0 ? "on" : "off"] } ?? []) + swarm + ["--args-line", argsLine]
        case .remoteTemplateRemove(let id): return ["remote", "template", "rm", id]
        case .remoteDirs(let add, let path): return ["remote", "dirs", add ? "add" : "rm", path]
        case .remoteLaunch(let peer, let on): return ["remote", "allow", peer, "launch", on ? "on" : "off"]
        case .remoteManage(let peer, let on): return ["remote", "allow", peer, "manage", on ? "on" : "off"]
        case .remoteProjects(let peer): return ["remote", "projects", peer, "--json"]
        case .remoteStart(let peer, let template, let digest, let cols, let rows, let line, let account, let dir, let review):
            return ["remote", "launch", peer, template, "--digest", digest, "--size", "\(cols)x\(rows)"] + (dir.map { ["--dir", $0] } ?? [])
                + (account.map { ["--account", $0] } ?? []) + (review ? ["--review"] : []) + (line.map { ["--line", $0] } ?? []) + ["--json"]
        case .teamDevices(let team, _): return ["team", "devices", team, "--json"]
        case .teamSync: return ["team", "sync"]
        case .teamLeave(let team): return ["team", "leave", team]
        case .teamInvite(let team, let label, let accounts): return ["team", "invite", team, label, "--accounts", accounts]
        case .teamRevoke(let team, let device): return ["team", "revoke", team, device]
        case .teamAdmin(let team, let device, let add): return ["team", "admin", team, add ? "add" : "remove", device]
        case .teamGrant(let team, let device, let changes): return ["team", "grant", team, device] + changes
        case .teamRename(let team, let device, let name): return ["team", "rename", team, device, name]
        case .teamMap(let team, let tool, let email, let node): return ["team", "map", team, tool.rawValue, email, node]
        case .teamAlias(let team, let account, let alias): return ["team", "alias", team, account, alias]
        case .teamAliasLock(let team, let on): return ["team", "alias", team, on ? "--lock" : "--unlock"]
        case .teamForwarders(let team, let account, let domains):
            return ["team", "forwarder", team] + (account.map { [$0] } ?? []) + (domains.isEmpty ? ["off"] : domains)
        case .teamMailOff(let team, let account): return ["team", "mail", team, account ?? "--default", "off"]
        case .teamMailDefault(let team, let account): return ["team", "mail", team, account, "--default"]
        case .teamPasswordOff(let team, let tool, let email): return ["team", "password", team, "\(tool.rawValue):\(email)", "off"]
        case .teamIOS(let team, let change): return ["team", "ios", team] + change.arguments
        case .teamDropped(let delete, let accounts): return ["team", "dropped", delete ? "delete" : "keep"] + accounts
        case .teamBrowserProfile(let team, let account, let on): return ["team", "browser-profile", team, on ? "add" : "rm", account]
        case .teamBrowserSwap(let team, let out, let new): return ["team", "browser-profile", team, "swap", out, new]
        case .teamBrowserConfigSet(let team, let account): return ["team", "browser-config", team, "set", account]
        case .teamExport(let team, let path): return ["team", "export", team, path, "--force"]
        case .teamImport(let team, let path): return ["team", "import", team, path]
        case .swarmList: return ["swarm", "list", "--json"]
        case .swarmStop(let id, let worker): return ["swarm", "stop", id] + (worker.map { [$0] } ?? [])
        case .swarmClean(let id): return ["swarm", "clean", id]
        case .swarmBoard(let id): return ["swarm", "board", id, "--json"]
        case .swarmBoardEntry(let id, let n): return ["swarm", "board", id, "--entry", String(n), "--json"]
        case .swarmRoute: return ["swarm", "route", "--show", "--json"]
        case .swarmRouteSet(let kind, let models): return ["swarm", "route", "--set", kind] + (models.isEmpty ? [] : [models.joined(separator: ",")])
        case .swarmRouteReset: return ["swarm", "route", "--reset"]
        case .scheduleList: return ["schedule", "list", "--json"]
        case .scheduleLog(let run): return ["schedule", "log", run, "--json"]
        case .schedulePick(let s, let account):
            let who: [String]
            switch s {
            case .template(let id): who = [id]
            case .tool(let t): who = ["--tool", t.rawValue]
            }
            return ["schedule", "pick"] + who + (account.map { ["--account", $0] } ?? []) + ["--json"]
        case .scheduleSave(let task, let options): return ["schedule"] + (task.map { ["edit", $0] } ?? ["add"]) + options
        case .scheduleSwitch(let task, let on): return ["schedule", on ? "on" : "off", task]
        case .scheduleRemove(let task): return ["schedule", "rm", task]
        case .scheduleRun(let task): return ["schedule", "run", task]
        case .scheduleMerge(let run): return ["schedule", "merge", run]
        case .scheduleDrop(let run): return ["schedule", "drop", run]
        }
    }

    /// PROTOCOL 1 建议的超时（runsToCompletion 的命令不限时）。
    var timeout: TimeInterval {
        switch self {
        case .usage, .usagePoll: return 150
        case .check: return 180
        case .checkPoll: return 300
        case .app, .web, .billing, .limitResets, .mailOpen, .iosTest: return 120
        case .mailForget, .mailTrustForwarderOff, .iosAuto, .iosForget, .iosScreen, .iosHelper, .exitTz: return 60
        // 两个系列各 3 道题，一道最多等 4 分钟（加上起会话、下载参考数据）；这台电脑上一次只检测一个账号，前面有在检测、排着队的要等它们
        // （每个之间还随机隔 1～3 分钟）
        case .fingerprint: return 21600
        case .fpThreshold: return 30   // 只改 config.json
        case .browserBackup, .browserRestore, .browserPush, .browserPull, .browserSyncOne: return 600   // 复制整个资料目录（APFS 上是克隆，一般几秒；资料大、不是 APFS 的盘要久一些）
        case .browserConfig, .browserKernelAuto, .browserSync, .browserSyncAll: return 60   // 只改账号目录里的记录，改之前等 ~/.cca/sync.lock
        case .browserBackupAll, .browserSyncNow: return 3600   // 一个个来：各复制一遍资料目录、存一次云端
        case .routerSync: return 180
        case .guiUpdate, .update, .updatePublic: return 300
        case .rename, .renameTeam, .reorder: return 60
        case .reset, .updateCheck: return 150
        case .clientCheck, .clientInstall: return 900
        case .clientMode, .clientAutoInstall, .devices: return 30
        case .devicesAll: return 60   // 账号可能分在几个 Team 的服务器上：各问一次
        case .keyShow, .keyForget: return 40   // cca 读钥匙串最多等 30 秒
        case .costSync: return 300   // 第一次要把会话记录全读一遍
        case .costHook: return 60   // 改共享的设置前等 ~/.cca/sync.lock（别的命令同步账号时拿着）
        case .costLine: return 30   // 只改 config.json
        case .costReview: return 30   // 只改 config.json（重新统计在后台，不等）
        case .sessionLimit, .riskIntercept, .riskWatch, .riskSafeguard, .riskKnob, .riskDefault, .riskUnmute, .riskBan, .riskUnban, .riskMark, .reviewer, .reviewerKnob: return 30   // 只改 config.json 或 ~/.cca/risk/local.json
        case .relayUse, .relayPrefer, .relaySpeed, .relayIPs: return 300   // 记下来、同步路由器（测速约半分钟）；跑完为止
        case .relayTest: return 120   // 一项最多等 6 秒，一次测 10 个
        case .remoteList, .remoteAllow, .remoteUnpair: return 40   // 问一次服务器（签名、直连），取消配对被限流时还要再试两次
        case .remoteSwitch, .remoteSetting: return 30   // 只改 config.json
        case .remoteEnd: return 60   // 里面的程序不理会时 cca 等宿主强行结束它（5 秒），再等它收场；别的机器上的会话还要问服务器、经服务器接上
        case .remoteRename: return 40   // 别的机器上的会话：问一次服务器、等宿主回话
        case .remoteReview, .remoteReviewNew: return 40   // 同上：经服务器接上那台机器的宿主，等它回话（最多 15 秒）
        case .remoteShares, .remoteShareLink: return 40   // 问一次 Team 的服务器
        case .remoteShare, .remoteUnshare: return 90   // 一台设备（一个共享）告诉服务器一次，最多 8 个
        case .remoteTemplates, .remoteTemplateSave, .remoteTemplateRemove, .remoteDirs: return 30   // 只读写这台 Mac 上的文件
        case .remoteLaunch, .remoteManage: return 40   // 改配对表，再照它装上 / 卸掉启动器（launchctl）
        case .remoteProjects: return 70   // 问服务器、进启动器、等它回话（最多 25 秒）；刚进过的隔 3 秒再进一次
        case .remoteStart: return 110   // 同上，再等新会话登记好（最多 45 秒）
        case .teamDevices, .teamInvite, .teamRevoke, .teamAdmin, .teamRename: return 60   // 问 Team 的服务器，发布配置（设备多时分几次存）
        case .teamSync, .teamLeave, .teamGrant, .teamMap, .teamAlias, .teamAliasLock, .teamForwarders, .teamMailOff, .teamMailDefault, .teamPasswordOff, .teamIOS, .teamDropped,
             .teamBrowserProfile, .teamBrowserSwap, .teamBrowserConfigSet, .iosImport: return 180   // 改完账号表马上照它对一遍，可能同步路由器
        case .teamExport: return 30   // 只读管理员这边的配置、写一个文件
        case .teamImport: return 240   // 新的节点定义先拿内核校验（可能要先下载内核），再发布、对账号表
        case .swarmList: return 30   // 问一遍这台 Mac 上各队员的会话宿主
        case .swarmStop: return 40   // 结束队员（各等宿主收场），在会话宿主里的领队也结束
        case .swarmClean: return 120   // 删 git worktree、分支
        case .swarmBoard, .swarmBoardEntry, .swarmRoute, .swarmRouteSet, .swarmRouteReset: return 15   // 只读写这台 Mac 上的文件
        case .scheduleList, .scheduleLog: return 30   // 只读这台 Mac 上的文件
        case .schedulePick: return 260   // 太旧的额度要重新查：一个接一个，最多 6 个账号，180 秒以后不再查下一个，一个最多 60 秒
        case .scheduleSave, .scheduleSwitch, .scheduleRemove, .scheduleRun: return 40   // 改任务，再照它装上 / 卸掉启动器（launchctl）
        case .scheduleMerge, .scheduleDrop: return 120   // 在仓库里合并、删 worktree 和分支
        }
    }

    /// 一旦开始就要跑完（PROTOCOL 1）：输出接文件，不限时，App 退出时也不杀。重置额度也是：同意之后就会用掉一次，
    /// 半路杀掉可能用掉了却没记下重置后的用量。
    var runsToCompletion: Bool {
        switch self {
        case .app, .web, .billing, .limitResets, .mailOpen, .routerSync, .reset, .clientInstall, .browserBackup, .browserRestore, .browserPush, .browserPull,
             .browserBackupAll, .browserSyncNow, .browserSyncOne, .relayUse, .relayPrefer, .relaySpeed, .relayIPs: return true   // 代理中转的这几条可能重载路由器上的 Clash
        case .iosTest: return true   // 设备解析程序给手机换代理、改定位要几分钟，锁屏在最后：半路停掉，手机就停在没锁屏的样子
        case .clientCheck(_, let install): return install   // 允许自动更新、有账号跟着更新内核时检查完可能马上装上：半路杀掉要等下次检查才回滚、接着下
        case .usage, .usagePoll, .check, .checkPoll, .guiUpdate, .rename, .renameTeam, .reorder, .update, .updatePublic, .updateCheck, .clientMode,
             .clientAutoInstall, .devices, .devicesAll, .keyShow, .keyForget, .costSync, .costHook, .costLine, .costReview, .sessionLimit, .riskIntercept, .riskWatch, .riskSafeguard, .riskKnob, .riskDefault, .riskUnmute, .riskBan, .riskUnban, .riskMark, .reviewer, .reviewerKnob, .relayTest, .mailForget, .mailTrustForwarderOff, .iosAuto, .iosForget, .iosScreen, .iosHelper, .exitTz, .fingerprint, .fpThreshold, .browserConfig, .browserKernelAuto, .browserSync, .browserSyncAll,
             .remoteList, .remoteSwitch, .remoteSetting, .remoteAllow, .remoteUnpair, .remoteEnd, .remoteRename, .remoteReview, .remoteReviewNew, .remoteShares, .remoteShare, .remoteShareLink, .remoteUnshare, .remoteTemplates, .remoteTemplateSave, .remoteTemplateRemove, .remoteDirs, .remoteLaunch, .remoteManage, .remoteProjects,
             .remoteStart, .teamDevices, .teamInvite, .teamRevoke, .teamAdmin, .teamRename, .teamExport, .swarmList, .swarmStop,
             .swarmBoard, .swarmBoardEntry, .swarmRoute, .swarmRouteSet, .swarmRouteReset,
             .scheduleList, .scheduleLog, .schedulePick, .scheduleSave, .scheduleSwitch, .scheduleRemove, .scheduleRun: return false
        case .teamSync, .teamLeave, .teamGrant, .teamMap, .teamAlias, .teamAliasLock, .teamForwarders, .teamMailOff, .teamMailDefault, .teamPasswordOff, .teamIOS, .teamImport, .teamDropped,
             .teamBrowserProfile, .teamBrowserSwap, .teamBrowserConfigSet, .iosImport, .swarmClean, .scheduleMerge, .scheduleDrop: return true   // 改账号表、同步路由器、合并、删 worktree：半路杀掉会留下一半
        }
    }

    /// 同一个闸门里的命令一次只跑一个：同一个账号的 app / web；同一个工具的 usage；同一个账号的 reset；
    /// router sync 全局一个；更新 cca、gui update 全局一个（一个接着一个）。
    var gate: String? {
        switch self {
        case .app(let t, let k), .web(let t, let k), .billing(let t, let k), .limitResets(let t, let k), .rename(let t, let k, _), .renameTeam(let t, let k, _), .mailOpen(let t, let k, _), .browserBackup(let t, let k), .browserRestore(let t, let k, _), .browserPush(let t, let k), .browserPull(let t, let k), .browserConfig(let t, let k, _), .browserKernelAuto(let t, let k, _), .browserSync(let t, let k, _), .browserSyncOne(let t, let k): return "launch:\(t.rawValue):\(k)"
        case .browserBackupAll, .browserSyncAll, .browserSyncNow: return "browser-all"
        case .mailForget, .mailTrustForwarderOff, .iosAuto, .iosForget, .iosScreen, .iosHelper, .exitTz: return nil   // 快速改 config.json：不占闸门
        case .iosTest(let t, let k): return "launch:\(t.rawValue):\(k)"
        case .usage(let t, _), .usagePoll(let t, _): return "usage:\(t.rawValue)"
        case .reorder(let t, _): return "reorder:\(t.rawValue)"   // 连着拖几次：一个接一个，最后拖的那次写在最后
        case .reset(let t, let k): return "reset:\(t.rawValue):\(k)"
        case .routerSync: return "router-sync"
        case .guiUpdate, .update, .updatePublic: return "gui-update"
        case .clientCheck, .clientMode, .clientAutoInstall, .clientInstall: return "client-update"
        case .check, .checkPoll, .updateCheck, .devices: return nil   // devices：AppModel 已保证同一个账号一次一个
        case .fingerprint: return nil   // AppModel 保证同一个账号一次一个；不挡这个账号别的操作（要几分钟）
        case .devicesAll(let t): return "devices-all:\(t.rawValue)"
        case .keyShow(let t, let k), .keyForget(let t, let k): return "key:\(t.rawValue):\(k)"
        case .costSync: return "cost-sync"   // 定时的和手动的一个接一个
        case .costHook: return "cost-hook"
        case .costLine: return "cost-line"
        case .costReview: return "cost-review"
        case .sessionLimit: return "session-limits"
        case .riskIntercept, .riskWatch, .riskSafeguard, .riskKnob, .riskDefault, .riskUnmute, .riskBan, .riskUnban, .riskMark: return "risk"
        case .reviewer, .reviewerKnob: return "reviewer"
        case .relayTest: return nil   // 只读；AppModel 保证一次一个
        case .relayUse, .relayPrefer, .relaySpeed, .relayIPs: return "router-sync"   // 可能同步路由器：和同步路由器排队
        case .fpThreshold: return "fp-threshold"
        case .remoteList, .remoteTemplates, .swarmList, .scheduleList, .scheduleLog, .schedulePick: return nil   // 只读：AppModel 保证同一份一次一个
        case .remoteShares: return nil   // 只读：AppModel 保证同一个弹层一次一个
        case .swarmBoard, .swarmBoardEntry, .swarmRoute: return nil   // 只读：AppModel 保证同一份一次一个
        case .swarmRouteSet, .swarmRouteReset: return "swarm-route"   // 改偏好表：一个接一个，最后改的写在最后
        case .remoteReview, .remoteReviewNew: return "remote-review"   // 定评审的意见、评审从头开始：一个接一个，不在改配对表、结束会话的后面排队（按了要马上有回话）
        case .remoteProjects, .remoteStart: return "remote-start"   // 问别的机器有哪些项目、在它上面起会话：一个接一个（那台机器的启动器 3 秒内只认同一台的一次），不和改配对表的排队
        case .remoteSwitch, .remoteSetting, .remoteAllow, .remoteUnpair, .remoteEnd, .remoteRename, .remoteShare, .remoteShareLink, .remoteUnshare, .remoteLaunch, .remoteManage, .remoteTemplateSave, .remoteTemplateRemove, .remoteDirs, .swarmStop, .swarmClean,
             .scheduleSave, .scheduleSwitch, .scheduleRemove, .scheduleRun, .scheduleMerge, .scheduleDrop:
            return "remote"   // 改配对表、共享表、开关、模板、定时任务、结束会话、改名、结束和清理协作：一个接一个
        case .teamDevices: return nil   // AppModel 保证一次一个
        case .teamInvite, .teamRevoke, .teamAdmin, .teamRename, .teamExport: return "team"   // 改管理员这边记着的设备、读它的配置：一个接一个
        case .teamSync, .teamLeave, .teamGrant, .teamMap, .teamAlias, .teamAliasLock, .teamForwarders, .teamMailOff, .teamMailDefault, .teamPasswordOff, .teamIOS, .teamImport, .teamDropped,
             .teamBrowserProfile, .teamBrowserSwap, .teamBrowserConfigSet, .iosImport: return "router-sync"   // 账号表跟着变，可能同步路由器：和同步路由器排队
        }
    }
}

/// 只读查询出错。
enum CcaError: Error, CustomStringConvertible, Equatable {
    case launch(String)
    case timedOut(TimeInterval)
    case cancelled
    case exit(Int32, stderrTail: String)
    case badOutput(String, stderrTail: String)
    case codexDisabled

    var description: String {
        switch self {
        case .launch(let s): return s
        case .timedOut(let t): return "cca 在 \(Int(t)) 秒内没有完成"
        case .cancelled: return "已取消"
        case .exit(let c, let tail): return tail.isEmpty ? "cca 出错了（退出码 \(c)）" : "cca 出错了（退出码 \(c)）：\(tail)"
        case .badOutput(let s, _): return s
        case .codexDisabled: return "未启用这种账号"
        }
    }
}

/// 失败的原因（给界面挑文案和补救按钮）。
enum FailureReason: Sendable, Equatable {
    /// cca 报的失败（最后一条 fail 事件，或者没有事件时的退出码）。
    case command
    /// 同一个授权被再次要求（PROTOCOL 4.3 第 6 条）。
    case loopGuard
    /// 重跑了 3 轮还要授权。
    case tooManyRounds
    case launch
    case timedOut
    case cancelled
    case codexDisabled
}

struct Failure: Sendable, Equatable {
    var reason: FailureReason
    /// 最后一条 fail 事件的 code。
    var code: FailCode?
    var message: String
    /// stderr 的最后几行（“详情”）。
    var stderrTail: String
    var exitCode: Int32?
    var tool: ToolID?
    var key: String?
}

enum ExecStatus: Sendable, Equatable {
    case success
    /// 用户没同意：停下，什么都没改（不是错误）。
    case refused(ConsentEvent)
    /// 要同意，但这次调用不弹框（例如后台自动刷新用量）。
    case needsConsent([ConsentEvent])
    /// 要在终端里完成。
    case terminal(TerminalEvent)
    case failed(Failure)
}

struct ExecResult: Sendable {
    var status: ExecStatus
    /// 最后一次运行的输出。
    var last: CcaResponse?
    var runs: Int
    var grants: [String]

    var resultEvent: ResultEvent? { last?.events.compactMap(\.result).last }
    var isSuccess: Bool { status == .success }
    var failure: Failure? { if case .failed(let f) = status { return f }; return nil }
}

/// 先来先得的异步锁。
actor AsyncGate {
    private var busy = false
    private var waiters: [CheckedContinuation<Void, Never>] = []

    func acquire() async {
        if !busy {
            busy = true
            return
        }
        await withCheckedContinuation { waiters.append($0) }
    }

    func release() {
        if waiters.isEmpty {
            busy = false
        } else {
            waiters.removeFirst().resume()
        }
    }
}

/// 和 cca 打交道的唯一入口（PROTOCOL 全文）。
actor CcaClient {
    let transport: Transport
    /// 最多重跑几轮（PROTOCOL 4.3 第 6 条）。
    let maxReruns = 3
    private var gates: [String: AsyncGate] = [:]
    /// 能调用的工具（PROTOCOL 1）：Claude 一直能；`cca codex …`、`cca agy …` 只在 hello 说启用了时才能（不然会建出账号表）。
    private(set) var enabledTools: Set<ToolID> = [.claude]
    var codexEnabled: Bool { enabledTools.contains(.codex) }

    init(transport: Transport) {
        self.transport = transport
    }

    /// 按最新的 hello 更新：哪些工具的命令能调用。
    func setEnabledTools(_ tools: [ToolID]) {
        enabledTools = Set(tools).union([.claude])
    }

    /// 只改 Codex 的（测试用）。
    func setCodexEnabled(_ enabled: Bool) {
        if enabled { enabledTools.insert(.codex) } else { enabledTools.remove(.codex) }
    }

    private func gate(_ name: String) -> AsyncGate {
        if let g = gates[name] { return g }
        let g = AsyncGate()
        gates[name] = g
        return g
    }

    // MARK: 只读查询（PROTOCOL 2）

    func hello() async throws -> HelloDoc {
        try await query(HelloDoc.self, ["_gui", "hello"], timeout: 5)
    }

    func state() async throws -> StateDoc {
        try await query(StateDoc.self, ["_gui", "state"], timeout: 15)
    }

    func clientUpdates() async throws -> ClientUpdatesDoc {
        try await query(ClientUpdatesDoc.self, ["clients", "status", "--json"], timeout: 30)
    }

    /// route 为 nil 时按 route_pref；给了就用 CCA_ROUTE 看指定的一边。
    func live(route: Route? = nil) async throws -> LiveDoc {
        var extra: [String: String] = [:]
        if let route, route == .router || route == .local { extra["CCA_ROUTE"] = route.rawValue }
        return try await query(LiveDoc.self, ["_gui", "live"], timeout: 30, extra: extra)
    }

    /// 账号页「邮箱」一节的登录邮件列表（`cca _gui mail-list [--tool 工具] --account KEY [小时]`，PROTOCOL 2.4）：只读、要联网（连 Gmail，慢几秒）。
    /// 文档自带 `error`（没配置、连不上）；硬错误（崩溃、超时）才 throw。mail 只给 Claude，前缀固定是空的。
    func mailList(tool: ToolID = .claude, key: String, hours: Int = 24) async throws -> MailListDoc {
        let only = tool == .claude ? [] : ["--tool", tool.rawValue]   // ChatGPT、Antigravity 的账号（cca 3.8.1 起，hello.mail_code）；Claude 的照旧不写
        return try await query(MailListDoc.self, ["_gui", "mail-list"] + only + ["--account", key, String(hours)], timeout: 45)
    }

    private func query<T: CcaDocument>(_ type: T.Type, _ args: [String], timeout: TimeInterval,
                                       extra: [String: String] = [:]) async throws -> T {
        let resp: CcaResponse
        do {
            resp = try await transport.send(CcaRequest(arguments: args, timeout: timeout, extraEnvironment: extra), onEvent: nil)
        } catch {
            throw CcaError.launch(String(describing: error))
        }
        let tail = resp.stderrText.lastLines(8)
        if resp.cancelled { throw CcaError.cancelled }
        if resp.timedOut { throw CcaError.timedOut(timeout) }
        guard resp.exitCode == 0 else { throw CcaError.exit(resp.exitCode, stderrTail: tail) }
        do {
            return try DocumentDecoder.decode(T.self, from: resp.stdout)
        } catch {
            throw CcaError.badOutput(String(describing: error), stderrTail: tail)
        }
    }

    // MARK: 提问会话（PROTOCOL 4.6）

    /// App 同一时间只开一个流程，不用闸门；不限时（用户答题要多久就多久）。
    nonisolated func startSession(_ arguments: [String]) throws -> CcaSession {
        try transport.startSession(arguments)
    }

    /// 界面里的终端（PROTOCOL 9.3）：`cca remote attach [-r] <会话的 id>` 跑在 App 开的伪终端上，不限时。
    nonisolated func startTerminal(_ arguments: [String], cols: Int, rows: Int,
                                   onEvent: @escaping @Sendable (PtyEvent) -> Void) throws -> TerminalHandle {
        try transport.startTerminal(arguments, cols: cols, rows: rows, onEvent: onEvent)
    }

    // MARK: 会改东西的命令（PROTOCOL 4）

    /// 没有 JSON 输出的命令（app、web、router sync、gui update）。
    func execute(_ command: CcaCommand, prompter: Prompter?,
                 onEvent: (@Sendable (CcaEvent) -> Void)? = nil) async -> ExecResult {
        await gated(command, prompter: prompter, decode: { _ in Bool?.none }, onEvent: onEvent).1
    }

    /// 输出 JSON 的命令（usage、check）：stdout 的 JSON 能解码就以它为准（例如 usage 退出码 1：没有一个账号有数据）。
    /// 每次运行只解码一次；返回最后一次运行解码出来的文档。
    func document<T: CcaDocument>(_ command: CcaCommand, as type: T.Type, prompter: Prompter?,
                                  onEvent: (@Sendable (CcaEvent) -> Void)? = nil) async -> (T?, ExecResult) {
        await gated(command, prompter: prompter, decode: { try? DocumentDecoder.decode(T.self, from: $0.stdout) }, onEvent: onEvent)
    }

    /// 同一个闸门里的命令排队（整个流程，包括弹框和重跑，都在闸门里）。
    private func gated<T: Sendable>(_ command: CcaCommand, prompter: Prompter?, decode: @escaping @Sendable (CcaResponse) -> T?,
                                    onEvent: (@Sendable (CcaEvent) -> Void)?) async -> (T?, ExecResult) {
        if let tool = command.tool, !enabledTools.contains(tool) {
            let f = Failure(reason: .codexDisabled, code: nil, message: "未启用 \(Texts.product(tool)) 账号", stderrTail: "",
                            exitCode: nil, tool: tool, key: command.key)
            return (nil, ExecResult(status: .failed(f), last: nil, runs: 0, grants: []))
        }
        guard let name = command.gate else {
            return await rounds(command, prompter: prompter, decode: decode, onEvent: onEvent)
        }
        let g = gate(name)
        await g.acquire()
        let r = await rounds(command, prompter: prompter, decode: decode, onEvent: onEvent)
        await g.release()
        return r
    }

    /// PROTOCOL 4.3 的重跑流程。prompter 为 nil 表示不弹框：要同意时返回 `.needsConsent`。
    private func rounds<T: Sendable>(_ command: CcaCommand, prompter: Prompter?, decode: @Sendable (CcaResponse) -> T?,
                                     onEvent: (@Sendable (CcaEvent) -> Void)?) async -> (T?, ExecResult) {
        var grants: [String] = []
        var answered = Set<String>()   // 问过、同意了的（事件的 grant）：选了别的办法的，回传的授权和它不一样
        var runs = 0
        func result(_ status: ExecStatus, _ resp: CcaResponse?, _ doc: T?) -> (T?, ExecResult) {
            (doc, ExecResult(status: status, last: resp, runs: runs, grants: grants))
        }
        func fail(_ reason: FailureReason, _ message: String, _ resp: CcaResponse?, _ doc: T? = nil) -> (T?, ExecResult) {
            let f = Failure(reason: reason, code: resp?.events.compactMap(\.fail).last?.code, message: message,
                            stderrTail: resp?.stderrText.lastLines(12) ?? "", exitCode: resp?.exitCode,
                            tool: command.tool, key: command.key)
            return result(.failed(f), resp, doc)
        }
        while true {
            runs += 1
            let req = CcaRequest(arguments: command.arguments, timeout: command.timeout, wantsEvents: true, grants: grants,
                                 extraEnvironment: command.extraEnvironment, runsToCompletion: command.runsToCompletion, background: command.isBackground)
            let resp: CcaResponse
            do {
                resp = try await transport.send(req, onEvent: onEvent)
            } catch {
                return fail(.launch, "无法运行 cca：\(error)", nil)
            }
            let doc = decode(resp)
            if resp.cancelled { return fail(.cancelled, "已取消", resp, doc) }
            if resp.timedOut { return fail(.timedOut, "cca 在 \(Int(command.timeout)) 秒内没有完成，已停止", resp, doc) }
            if resp.exitCode == 0 { return result(.success, resp, doc) }
            // 同一个授权被再次要求：停下（防止死循环）
            var seen = Set<String>()
            let consents = resp.events.compactMap(\.consent).filter { seen.insert($0.grant).inserted }
            if let again = consents.first(where: { answered.contains($0.grant) }) {
                let what = again.title.isEmpty ? again.grant : again.title
                return fail(.loopGuard, "已经同意过「\(what)」，cca 仍然要求同意，已停止", resp, doc)
            }
            if !consents.isEmpty {
                guard let prompter else { return result(.needsConsent(consents), resp, doc) }
                if runs > maxReruns {
                    return fail(.tooManyRounds, "重跑了 \(maxReruns) 次仍然需要同意，已停止", resp, doc)
                }
                var picked: [String] = []
                for c in consents {
                    let grant = c.choices.isEmpty ? (await prompter.confirm(c) ? c.grant : nil) : await prompter.choose(c)
                    guard let grant else { return result(.refused(c), resp, doc) }
                    picked.append(grant)
                }
                grants.append(contentsOf: picked)
                answered.formUnion(consents.map(\.grant))
                continue
            }
            if let t = resp.events.compactMap(\.terminal).last { return result(.terminal(t), resp, doc) }
            if doc != nil { return result(.success, resp, doc) }
            let lastFail = resp.events.compactMap(\.fail).last
            return fail(.command, nonEmpty(lastFail?.message) ?? "cca 没有完成（退出码 \(resp.exitCode)）", resp)
        }
    }

    // MARK: 更新（PROTOCOL 5 的第二步）

    /// 新版本已经下载好之后：脱离 App 运行 `cca gui update --relaunch <pid>`（不设 CCA_EVENTS、不限时，输出接到文件）。
    /// 它等 App 退出后换上新版本再打开；App 随后自己退出。
    func relaunchAfterUpdate(pid: Int32) throws {
        try transport.spawnDetached(CcaRequest(arguments: ["gui", "update", "--relaunch", String(pid)], timeout: 300))
    }
}
