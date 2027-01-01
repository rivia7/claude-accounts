// 远程管理（docs/dev/launch.md「远程管理」）：那台电脑让这台手机管理它时（`cca remote allow 手机 manage on`；启动器的说明里的 m、
// 账号的状态里的 manage），手机进它的启动器（和远程启动一样的票据、开场白、握手），头一帧说要做哪一样（MANAGE，不发 HELLO），等它回话
// （MANAGED）。启动器在那台电脑上运行 Mac 上的 App 用的同一条 cca 命令：马上查一次用量、统计折合金额、开关远程会话、开关普通屏幕和局域网直连、开关状态栏里的本次金额、换 Codex 自动审查的等效模型、改别名、恢复默认别名
// （一个账号的、这台手机看得到的账号一起的）、Team 不再分配的账号删除还是保留、排序、重置额度、开关时区跟出口、检测模型（查「降智」）、改模型检测的阈值、改会话限制、换并行评审的账号、
// 备份和恢复账号浏览器的资料（一个账号的、所有账号一次）、和云端自动同步、换账号浏览器的配置、给它指定机型和系统、跟不跟着自动更新内核、代理中转（换、测速、填优选 IP、测延迟：Relay.swift）；
// 多账号协作的看板、判别器的偏好表启动器自己答（Board.swift）；把会话共享给 Team 里的设备、给 Team 外面的人一个只能看的链接（Share.swift）；定时任务（Schedule.swift）。
// 格式见 server/README.md「启动器」，和辅助程序的 ops.rs（Op::parse、answer）是一对
import Foundation

/// 要那台电脑做的一样（MANAGE 的内容）。账号是账号的状态里的编号（AccountStatus.id：按配对算的，和启动器的说明里能挑的账号一样）
public enum ManageOp: Equatable, Sendable {
    /// 马上查一次用量：tool（claude、codex、agy）、account 都可以没有——没有时查这台手机看得到的官方账号
    case usage(tool: String?, account: String?)
    /// 马上统计折合金额
    case cost
    /// 打开、关掉远程会话
    case remote(on: Bool)
    /// 打开、关掉「在终端里启动的会话也用普通屏幕」（cca remote inline on|off）：那台电脑的账号的状态里有 inline 时才有（cca 4.0.2 起）
    case inline(on: Bool)
    /// 打开、关掉局域网直连（cca remote lan on|off）：那台电脑的账号的状态里有 lan 时才有（cca 4.0.2 起）
    case lan(on: Bool)
    /// 打开、关掉 cca 启动的会话显示的本次金额（cca cost line on|off）：那台电脑的账号的状态里有 cost_line 时才有
    case costLine(on: Bool)
    /// 换 Codex 的自动审查按哪个模型的价格折算（cca cost review 模型）：model 是那台电脑的账号的状态里 cost_review 能选的一个
    case costReview(model: String)
    /// 改别名（空的是去掉别名、只留邮箱）
    case rename(account: String, alias: String)
    /// 恢复默认别名：改回 team（账号的状态里 `teamAliases` 的 id，按配对算的 Team 的编号）给的别名，以后跟着那个 Team 改（cca 3.8.6 起）
    case teamAlias(account: String, team: String)
    /// 这台手机看得到的账号一起恢复默认别名（cca team reset-aliases，cca 3.8.6 起）：team 是优先用的那个 Team（`teamAliases` 的 id；有账号在几个
    /// Team 里都有别名时要有，没有那台电脑回 changed）；scope：手机上同意了那台电脑问的（alias_reset），它给的那张单子的编号
    case teamAliasAll(team: String?, scope: String?)
    /// Team 不再给、那台电脑本来就有的账号（账号的状态里 `dropped` 不是 nil）删除、保留，还是移出账号列表：cca team dropped delete|keep|park
    /// （cca 3.9.6 起；删除 3.9.18 起，账号的状态里 dropped 的 canDelete）
    case teamDropped(account: String, choice: DroppedChoice)
    /// 排先后：这个工具的、这台手机看得到的那几个账号排好的先后（看不到的在那台电脑的账号表里不动）
    case reorder(tool: String, order: [String])
    /// 重置额度（ChatGPT 账号）；granted：手机上已经同意了那台电脑问的（reset_credit）
    case reset(account: String, granted: Bool)
    /// 时区跟出口（cca tz 账号 on|off）：开着时那台电脑给这个账号开的浏览器和桌面 App 用出口所在地的时区；账号的状态里有 tz 时才有
    case exitTz(account: String, on: Bool)
    /// 模型检测（cca fingerprint 账号）：给旗舰、次旗舰各出几道题，看是不是「降智」了；几分钟（那台电脑上一次只检测一个账号，前面有在检测的
    /// 要排队），那台电脑先回 pending（3.9.19 的 cca 这期间别的远程管理回 running，之后的照样能做），结论在账号的状态里
    /// （AccountStatus.fingerprint，排队、检测中是 fingerprintBusy）；账号的状态里有 fp_can 时才有（旧版的宿主不给）
    case fingerprint(account: String)
    /// 模型检测的阈值（cca [codex|agy] fingerprint threshold 百分比）：tool 这种工具的回答像要的模型的比例不到 percent% 算疑似降智，
    /// 已有的结果也照新的说；那台电脑的账号的状态里有 fp_threshold 时才有（旧版的宿主不给）
    case fpThreshold(tool: String, percent: Int)
    /// 官方账号的会话限制（cca session-limits 项 数）：key 是 HostSessionLimits.keys 的一个，value 是 0 起的整数（0 是不限；那台电脑还会照
    /// 那一项的 max 查一遍）；那台电脑的账号的状态里有 session_limits 时才有（cca 4.0.22 起，旧版的宿主不给）
    case sessionLimit(key: String, value: Int)
    /// 并行评审请哪个账号（cca [codex|agy] reviewer 工具:账号|off）：tool 是哪种工具的会话（claude、codex、agy：HostReviewer.reviewed），account 是
    /// 另一种工具的账号的编号，nil 是关掉；那台电脑的账号的状态里有 reviewer 时才有（旧版的宿主不给），tool 不是 claude 的要有 reviewers（新版的 cca：
    /// MANAGE 里带 `t`；claude 的不带，和以前一样）
    case reviewer(account: String?, tool: String = "claude")
    /// 换评审用的模型、思考强度、快速模式（cca [codex|agy] reviewer 工具:账号 --model … / --effort … / --fast …）：account 是这种工具的会话现在的评审
    /// 账号的编号；账号的状态里有那一块的 knobs 时才有（旧版的宿主不给）
    case reviewerKnob(account: String, ReviewerKnob, tool: String = "claude")
    /// 备份账号浏览器的资料（cca browser backup 账号）：那台电脑把这个账号专属的 Chrome 的资料复制一份留在它那里；账号的状态里有 browser 时才有
    /// （cca 4.0.27 起）。不用同意；这个账号的 Chrome 开着时电脑说 browser_open
    case browserBackup(account: String)
    /// 用一份备份换掉账号浏览器现在的资料（cca browser restore 账号 编号）：backup 是账号的状态里 browser 的一份备份的 id；那台电脑先要同意
    /// （browser_restore，现在的会先自动备份一份）：granted 是手机上已经同意了它问的那几句（启动器自己算这个账号和这一份备份的范围）
    case browserRestore(account: String, backup: String, granted: Bool)
    /// 账号的浏览器改用 Team 给它定的配置（team 是 true），或者换回那台电脑自己原来的（cca browser config team|own 账号，cca 4.1.0 起）：账号的状态里
    /// browser 的 config 是 differs、ownKept 是 true 时才有。网站会当成换了一台电脑：那台电脑先要同意（browser_config），granted 是手机上已经同意了；
    /// 下次打开这个账号的浏览器时生效
    case browserConfig(account: String, team: Bool, granted: Bool)
    /// 给账号的浏览器指定机型和系统（cca browser config set 账号 --model 机型 --macos 版本，cca 4.1.0 起）：账号的状态里 browser 有 pick 时才有，model、os
    /// 是 HostStatus.macs 里的；model 是 HostMacs.hostID 的是用那台电脑的真实硬件（过验证，cca 4.1.6 起），os 是空的。和 browserConfig 一样先要同意
    /// （browser_config）、下次打开这个账号的浏览器时生效
    case browserPick(account: String, model: String, os: String, granted: Bool)
    /// 账号的浏览器跟不跟着自动更新内核（cca browser kernel auto on|off 账号，cca 4.1.0 起）：账号的状态里 browser 有 kernel 时才有，不用同意。关了的停在
    /// 现在这一版
    case browserKernel(account: String, on: Bool)
    /// 账号的浏览器和 Team 的云端自动同步（cca browser sync on|off 账号，cca 4.1.1 起）：只管那台电脑上的，不用同意。账号的状态里 browser 有 sync 时才有。
    /// account 是 nil：这台手机看得到的账号里存得了云端的一起开、关（HostStatus.browserAll 时才有）
    case browserSync(account: String?, on: Bool)
    /// 一键备份（cca browser backup --all，cca 4.1.1 起）：这台手机看得到的账号，用过浏览器的都在那台电脑上备份一份，开着自动同步的再存到云端；浏览器开着
    /// 的先跳过。不用同意。HostStatus.browserAll 时才有。HostStatus.browserNow 的电脑只备份它管的账号（AccountBrowser.backsUp），在云端也单独留一份
    case browserBackupAll
    /// 立即同步（cca browser sync now 账号）：这个账号的浏览器现在就和云端同步一遍，不用同意。HostStatus.browserNowOne 时才有（cca 4.1.12 起：以前的电脑不看带没
    /// 带账号，一律一起同步）。account 是 nil：全部同步（cca browser sync now --all，cca 4.1.2 起），这台手机看得到的账号里存得了云端、开着自动同步的一起；
    /// HostStatus.browserNow 时才有
    case browserSyncNow(account: String?)
    /// 换代理中转（cca relay use）：place 那一边的账号经 relay 连，一个中转的 id（HostRelay.Hop）或者 HostRelay.direct（网络直连）。开着的会话不断。
    /// 这几样只管这个配对所在的 Team 的；那台电脑的账号的状态里有 relay 时才有（旧版的宿主不给）。要重载路由器才生效的，那台电脑只记下，回话里说
    case relayUse(place: HostRelay.Place, relay: String)
    /// 几个 Team 都要经中转连的节点，优先用这个配对的 Team 的中转（cca relay prefer）：账号的状态里 relay 有 away 时才有
    case relayPrefer(place: HostRelay.Place)
    /// 测速（cca relay speedtest）：在那台电脑上（路由器那一边的在路由器上）从 Cloudflare 的地址里挑最快的几个给这个中转用，约半分钟
    case relaySpeed(place: HostRelay.Place, relay: String)
    /// 这个走 Cloudflare 的中转连哪些优选 IP（cca relay ip，换掉原来的）：先用前面的；空的是不用优选 IP，连它自己的域名
    case relayIPs(place: HostRelay.Place, relay: String, ips: [String])
    /// 测每个中转、经它连的节点的延迟（cca relay test）：结果是回话里的那句
    case relayTest(place: HostRelay.Place)
    /// 多账号协作的看板（cca swarm board，只读；Board.swift）：swarm 是领队的会话说明里的协作编号（SwarmTag.id），since：只要这个编号以后的
    /// （nil 是最新的那些），entry：只要这一条和它的全文。那台电脑的启动器自己答，回话经 RemoteClient.swarm 读
    case swarmBoard(swarm: String, since: Int?, entry: Int?)
    /// 判别器的偏好表（cca swarm route --show|--set|--reset）：看、改一类的先后、回到 cca 默认的；那台电脑的账号的状态里 swarm 是 1 起才有
    /// （HostStatus.swarm），回话经 RemoteClient.swarm 读
    case swarmRoute(SwarmRouteChange)
    /// 哪种工具的官方账号查风控（cca risk set claude|codex|agy on|off）：那台电脑的 riskSettings 里有这种工具的开关时才有
    case riskWatch(tool: String, on: Bool)
    /// Claude 账号触发 SafeGuard 以后提不提醒（cca risk set safeguard on|off）：那台电脑的 riskSettings 里有这一项时才有
    case riskSafeguard(on: Bool)
    /// 开关启动前高危风控冲突拦截（cca risk set intercept on|off）：那台电脑的账号状态里有 riskSettings 时才有
    case riskIntercept(on: Bool)
    /// 修改启动前风控的时间窗口（cca risk set cooldown|travel|quarantine 数）：key 在 HostRiskSettings.knobKeys 里，0 是不限
    case riskKnob(key: String, value: Int)
    /// 恢复启动前风控的全部默认设置（cca risk set default）
    case riskDefault
    /// 恢复已豁免短时切号提醒的仓库（cca [工具] risk unmute [仓库|all] [--all]）：tool 为 nil 时恢复全部工具，repo 为 nil 或 "all" 时恢复全部仓库
    case riskUnmute(tool: String?, repo: String?)
    /// 确认账号已被官方封禁，立下 30 天脱敏封号防连坐墓碑（cca [工具] risk banned 账号）；account 是「Claude 墓碑」页上已移出或删除的那一项的
    /// 编号（HostCemetery.TombItem.id）时补一条标记，只算进那一页的统计
    case riskBan(account: String)
    /// 解除存活账号的封号墓碑或消除疑似封禁标记（cca [工具] risk unban 账号）
    case riskUnbanAccount(account: String)
    /// 按墓碑编号撤销一条 30 天封号墓碑（cca [工具] risk unban 墓碑编号，用于已删死号的墓碑）
    case riskUnbanTomb(tool: String, tomb: String)
    /// 标一个 Claude 账号的套餐、来源，或者是不是配对的这个 Team 给的（cca risk mark）：account 是「Claude 墓碑」页上那一项的编号（在用的、已封号的、
    /// 已移出或删除的都行），value 在 HostCemetery.MarkItem.choices 里，空的是清掉标记。那台电脑的 HostCemetery.grouped 时才有；
    /// team 只给 HostCemetery.TombItem.team 不是 nil 的
    case riskMark(account: String, item: HostCemetery.MarkItem, value: String)
    /// 看一个会话现在共享给了谁、能共享给 Team 里的哪几台：启动器自己答。这四样的回话经 RemoteClient.sharing 读；会话的说明里有 share
    /// （SessionInfo.canShare）时才有
    case shareList(session: String)
    /// 把会话共享给 Team 里的设备（cca remote share 会话 设备… --for 多久 [--control]）：to 是设备的编号（ShareMember.id，1～ManageOp.shareMax 台），
    /// control 是让它们操作（不是就只能看），life 是 ShareLife.team 里的。让它们操作的那台电脑先要同意（remote_share）：granted 是手机上已经同意了
    /// 它问的那几句（启动器自己算这个会话和这几台的范围）；只能看的不问
    case share(session: String, to: [String], control: Bool, life: ShareLife, granted: Bool)
    /// 给 Team 外面的人一个链接（cca remote share 会话 --link --for 多久）：只能看，10 分钟内只能一台设备打开；life 是 ShareLife.link 里的，从对方打开时
    /// 算起。那台电脑先要同意（remote_share）
    case shareLink(session: String, life: ShareLife, granted: Bool)
    /// 停止一个共享（cca remote unshare 编号）：id 是 SessionShare.id
    case unshare(id: String)
    /// 定时任务的哪一样（Schedule.swift），回话经 RemoteClient.schedule 读
    case schedule(ScheduleAsk)

    /// 别名最多几个字（按 Unicode 码位数，和辅助程序的 chars().count() 一样）
    public static let aliasMax = 64
    /// 排序时最多几个账号
    public static let orderMax = 64
    /// 一次最多共享给几台（辅助程序 share.rs 的 PER_SESSION：一个会话最多共享给这么多）
    public static let shareMax = 8
    /// MANAGE 的内容最长多少个字节（4.2.7 及以前的 cca 是 4096：只有定时任务的会超过，它们不认那几样）
    static let payloadMax = 16384
    /// 模型检测的阈值能设多少（百分之几：辅助程序 fingerprint/threshold.rs 的 MIN～MAX）
    public static let thresholdRange = 1...99
    /// 会话限制的一项能设多少（辅助程序 session/limit.rs 的 KNOBS 里最大的那个 max）
    public static let sessionLimitRange = 0...999

    /// 模型名能不能发（cost_review 的 m）：小写字母或数字开头，只有小写字母、数字、「.」「-」，最多 48 个字符（那台电脑上的 cca 还会照
    /// 它的价格表查一遍）
    public static func modelOK(_ m: String) -> Bool {
        let lower: ClosedRange<Unicode.Scalar> = "a"..."z", digit: ClosedRange<Unicode.Scalar> = "0"..."9"
        let ok = { (c: Unicode.Scalar) in lower.contains(c) || digit.contains(c) }
        guard let f = m.unicodeScalars.first, m.unicodeScalars.count <= 48, ok(f) else { return false }
        return m.unicodeScalars.allSatisfy { ok($0) || $0 == "." || $0 == "-" }
    }

    /// 去掉首尾的空白（Unicode 的 White_Space：和辅助程序的 trim() 一样）
    public static func trimmed(_ s: String) -> String {
        var u = Array(s.unicodeScalars)
        while let f = u.first, f.properties.isWhitespace { u.removeFirst() }
        while let l = u.last, l.properties.isWhitespace { u.removeLast() }
        var out = String.UnicodeScalarView()
        out.append(contentsOf: u)
        return String(out)
    }

    /// reviewer 的 `t`（哪种工具的会话）：claude 不写（旧版的 cca 只认这一种，没写的就是它），codex、agy 写 `,"t":"codex"`；认不出的是 nil（不发）
    static func reviewedField(_ tool: String) -> String? {
        guard HostReviewer.reviewed.contains(tool) else { return nil }
        return tool == "claude" ? "" : ",\"t\":\"\(tool)\""
    }

    /// 别名能不能发（去掉首尾的空白以后）：最多 64 个字、没有控制字符、不以 - 开头（cca 拿「-」当去掉别名）；空的能发（去掉别名）
    public static func aliasOK(_ s: String) -> Bool {
        let t = trimmed(s)
        return t.unicodeScalars.count <= aliasMax && !t.unicodeScalars.contains { $0.properties.generalCategory == .control } && !t.hasPrefix("-")
    }

    /// MANAGE 的内容：`{"v":1,"op":…}`，紧凑的 JSON、非 ASCII 原样、键照这个先后，各样只带它要的（server/README.md「启动器」）。
    /// 工具、账号的编号、别名、个数不是那个样子：nil（辅助程序不认的这里就不发）
    public var payload: Bytes? {
        var s = "{\"v\":1,\"op\":"
        switch self {
        case .usage(let tool, let account):
            s += "\"usage\""
            if let tool {
                guard LaunchTemplate.tools.contains(tool) else { return nil }
                s += ",\"k\":\"\(tool)\""
            }
            if let account {
                guard lowerHex(account, 16) else { return nil }
                s += ",\"a\":\"\(account)\""
            }
        case .cost:
            s += "\"cost\""
        case .remote(let on):
            s += "\"remote\",\"on\":\(on)"
        case .inline(let on):
            s += "\"inline\",\"on\":\(on)"
        case .lan(let on):
            s += "\"lan\",\"on\":\(on)"
        case .costLine(let on):
            s += "\"cost_line\",\"on\":\(on)"
        case .costReview(let m):
            guard Self.modelOK(m) else { return nil }
            s += "\"cost_review\",\"m\":\"\(m)\""
        case .rename(let account, let alias):
            let t = Self.trimmed(alias)
            guard lowerHex(account, 16), Self.aliasOK(t) else { return nil }
            s += "\"rename\",\"a\":\"\(account)\",\"n\":" + LaunchAsk.quoted(t)
        case .teamAlias(let account, let team):
            guard lowerHex(account, 16), lowerHex(team, 16) else { return nil }
            s += "\"team_alias\",\"a\":\"\(account)\",\"t\":\"\(team)\""
        case .teamAliasAll(let team, let scope):
            s += "\"team_alias_all\""
            if let team {
                guard lowerHex(team, 16) else { return nil }
                s += ",\"t\":\"\(team)\""
            }
            if let scope {
                guard lowerHex(scope, 16) else { return nil }
                s += ",\"s\":\"\(scope)\""
            }
        case .teamDropped(let account, let choice):
            guard lowerHex(account, 16) else { return nil }
            switch choice {
            case .delete(let granted):
                s += "\"team_rm\",\"a\":\"\(account)\""
                if granted { s += ",\"g\":\"dropped_delete\"" }
            case .keep: s += "\"team_keep\",\"a\":\"\(account)\""
            case .park: s += "\"team_park\",\"a\":\"\(account)\""
            }
        case .reorder(let tool, let order):
            guard LaunchTemplate.tools.contains(tool), (1...Self.orderMax).contains(order.count), order.allSatisfy({ lowerHex($0, 16) }),
                  Set(order).count == order.count
            else { return nil }
            s += "\"reorder\",\"k\":\"\(tool)\",\"o\":[" + order.map { "\"\($0)\"" }.joined(separator: ",") + "]"
        case .reset(let account, let granted):
            guard lowerHex(account, 16) else { return nil }
            s += "\"reset\",\"a\":\"\(account)\""
            if granted { s += ",\"g\":\"reset_credit\"" }
        case .exitTz(let account, let on):
            guard lowerHex(account, 16) else { return nil }
            s += "\"exit_tz\",\"a\":\"\(account)\",\"on\":\(on)"
        case .fingerprint(let account):
            guard lowerHex(account, 16) else { return nil }
            s += "\"fingerprint\",\"a\":\"\(account)\""
        case .fpThreshold(let tool, let percent):
            guard LaunchTemplate.tools.contains(tool), Self.thresholdRange.contains(percent) else { return nil }
            s += "\"fp_threshold\",\"k\":\"\(tool)\",\"p\":\(percent)"
        case .sessionLimit(let key, let value):
            guard HostSessionLimits.keys.contains(key), Self.sessionLimitRange.contains(value) else { return nil }
            s += "\"session_limit\",\"i\":\"\(key)\",\"x\":\(value)"
        case .reviewer(let account, let tool):
            guard let t = Self.reviewedField(tool) else { return nil }
            if let account {
                guard lowerHex(account, 16) else { return nil }
                s += "\"reviewer\",\"on\":true,\"a\":\"\(account)\"" + t
            } else {
                s += "\"reviewer\",\"on\":false" + t
            }
        case .reviewerKnob(let account, let knob, let tool):
            guard lowerHex(account, 16), let field = knob.field, let t = Self.reviewedField(tool) else { return nil }
            s += "\"reviewer\",\"on\":true,\"a\":\"\(account)\"" + t + field
        case .browserBackup(let account):
            guard lowerHex(account, 16) else { return nil }
            s += "\"browser_backup\",\"a\":\"\(account)\""
        case .browserRestore(let account, let backup, let granted):
            guard lowerHex(account, 16), AccountBrowser.stampOK(backup) else { return nil }
            s += "\"browser_restore\",\"a\":\"\(account)\",\"b\":\"\(backup)\""
            if granted { s += ",\"g\":\"browser_restore\"" }
        case .browserConfig(let account, let team, let granted):
            guard lowerHex(account, 16) else { return nil }
            s += "\"browser_config\",\"a\":\"\(account)\",\"b\":\"\(team ? "team" : "own")\""
            if granted { s += ",\"g\":\"browser_config\"" }
        case .browserPick(let account, let model, let os, let granted):
            // 真实硬件（HostMacs.hostID）不带系统：系统就是那台电脑自己的
            let host = model == HostMacs.hostID
            guard lowerHex(account, 16), HostMacs.modelOK(model), host ? os.isEmpty : HostMacs.systemOK(os) else { return nil }
            s += "\"browser_config\",\"a\":\"\(account)\",\"b\":\"set\",\"m\":\"\(model)\"" + (host ? "" : ",\"os\":\"\(os)\"")
            if granted { s += ",\"g\":\"browser_config\"" }
        case .browserKernel(let account, let on):
            guard lowerHex(account, 16) else { return nil }
            s += "\"browser_kernel\",\"a\":\"\(account)\",\"on\":\(on)"
        case .browserSync(let account, let on):
            s += "\"browser_sync\""
            if let account {
                guard lowerHex(account, 16) else { return nil }
                s += ",\"a\":\"\(account)\""
            }
            s += ",\"on\":\(on)"
        case .browserBackupAll:
            s += "\"browser_backup_all\""
        case .browserSyncNow(let account):
            s += "\"browser_sync_now\""
            if let account {
                guard lowerHex(account, 16) else { return nil }
                s += ",\"a\":\"\(account)\""
            }
        case .relayUse(let place, let relay):
            guard relay == HostRelay.direct || HostRelay.idOK(relay) else { return nil }
            s += "\"relay\",\"w\":\"\(place.rawValue)\",\"n\":\"\(relay)\""
        case .relayPrefer(let place):
            s += "\"relay_prefer\",\"w\":\"\(place.rawValue)\""
        case .relaySpeed(let place, let relay):
            guard HostRelay.idOK(relay) else { return nil }
            s += "\"relay_speed\",\"w\":\"\(place.rawValue)\",\"n\":\"\(relay)\""
        case .relayIPs(let place, let relay, let ips):
            guard HostRelay.idOK(relay), ips.count <= HostRelay.ipsMax, ips.allSatisfy({ HostRelay.ipOK($0) }) else { return nil }
            s += "\"relay_ip\",\"w\":\"\(place.rawValue)\",\"n\":\"\(relay)\",\"ips\":[" + ips.map { "\"\($0)\"" }.joined(separator: ",") + "]"
        case .relayTest(let place):
            s += "\"relay_test\",\"w\":\"\(place.rawValue)\""
        case .swarmBoard(let swarm, let since, let entry):
            guard lowerHex(swarm, 16) else { return nil }
            s += "\"swarm_board\",\"w\":\"\(swarm)\""
            if let since {
                guard since >= 0 else { return nil }
                s += ",\"f\":\(since)"
            }
            if let entry {
                guard entry >= 1 else { return nil }
                s += ",\"e\":\(entry)"
            }
        case .swarmRoute(let change):
            s += "\"swarm_route\""
            switch change {
            case .show: break
            case .set(let kind, let models):
                guard SwarmRoute.kindIDs.contains(kind), models.count <= SwarmRoute.modelsMax, Set(models).count == models.count,
                      models.allSatisfy({ SwarmRoute.specOK($0) })
                else { return nil }
                s += ",\"c\":\"\(kind)\",\"ms\":[" + models.map { LaunchAsk.quoted($0) }.joined(separator: ",") + "]"
            case .reset:
                s += ",\"r\":true"
            }
        case .riskWatch(let tool, let on):
            guard HostRiskSettings.watchKeys.contains(tool) else { return nil }
            s += "\"risk_set\",\"i\":\"\(tool)\",\"on\":\(on)"
        case .riskSafeguard(let on):
            s += "\"risk_set\",\"i\":\"safeguard\",\"on\":\(on)"
        case .riskIntercept(let on):
            s += "\"risk_set\",\"i\":\"intercept\",\"on\":\(on)"
        case .riskKnob(let key, let value):
            guard HostRiskSettings.knobKeys.contains(key), (0...HostRiskSettings.knobMax).contains(value) else { return nil }
            s += "\"risk_set\",\"i\":\"\(key)\",\"x\":\(value)"
        case .riskDefault:
            s += "\"risk_set\",\"i\":\"default\""
        case .riskUnmute(let tool, let repo):
            s += "\"risk_unmute\""
            if let tool {
                guard LaunchTemplate.tools.contains(tool) else { return nil }
                s += ",\"k\":\"\(tool)\""
            }
            if let repo {
                guard HostRisk.repoOK(repo) else { return nil }
                s += ",\"n\":\"\(repo)\""
            }
        case .riskBan(let account):
            guard lowerHex(account, 16) else { return nil }
            s += "\"risk_ban\",\"a\":\"\(account)\""
        case .riskUnbanAccount(let account):
            guard lowerHex(account, 16) else { return nil }
            s += "\"risk_unban\",\"a\":\"\(account)\""
        case .riskUnbanTomb(let tool, let tomb):
            guard LaunchTemplate.tools.contains(tool), HostRisk.tombIDOK(tomb) else { return nil }
            s += "\"risk_unban\",\"k\":\"\(tool)\",\"n\":\"\(tomb)\""
        case .riskMark(let account, let item, let value):
            guard lowerHex(account, 16), value.isEmpty || item.choices.contains(value) else { return nil }
            s += "\"risk_mark\",\"a\":\"\(account)\",\"i\":\"\(item.rawValue)\",\"m\":\"\(value.isEmpty ? "default" : value)\""
        case .shareList(let session):
            guard lowerHex(session, 32) else { return nil }
            s += "\"share_list\",\"sid\":\"\(session)\""
        case .share(let session, let to, let control, let life, let granted):
            guard lowerHex(session, 32), (1...Self.shareMax).contains(to.count), to.allSatisfy({ lowerHex($0, 16) }), Set(to).count == to.count,
                  ShareLife.team.contains(life)
            else { return nil }
            s += "\"share\",\"sid\":\"\(session)\",\"to\":[" + to.map { "\"\($0)\"" }.joined(separator: ",") + "],\"on\":\(control),\"for\":\"\(life.rawValue)\""
            if granted { s += ",\"g\":\"remote_share\"" }
        case .shareLink(let session, let life, let granted):
            guard lowerHex(session, 32), ShareLife.link.contains(life) else { return nil }
            s += "\"share_link\",\"sid\":\"\(session)\",\"for\":\"\(life.rawValue)\""
            if granted { s += ",\"g\":\"remote_share\"" }
        case .unshare(let id):
            guard lowerHex(id, 32) else { return nil }
            s += "\"unshare\",\"id\":\"\(id)\""
        case .schedule(let ask):
            guard let f = ask.fields else { return nil }
            s += f
        }
        let b = Bytes(utf8: s + "}")
        return b.count <= Self.payloadMax ? b : nil
    }

    /// 整个 MANAGE 帧（类型、4 个字节的大端长度、内容）；不能发是 nil（同 payload）
    public var frame: Bytes? { payload.map { Frame.make(Frame.manage, $0) } }
}

/// Team 不再给的账号怎么定（ManageOp.teamDropped）
public enum DroppedChoice: Equatable, Sendable {
    /// 删除（team_rm，cca 3.9.18 起）：和电脑上的 cca rm 一样，退出登录，删掉登录凭证、浏览器资料和账号目录。那台电脑先要同意（dropped_delete，
    /// 默认不删）：granted 是手机上已经同意了它问的那一句（启动器自己算这个账号的范围）
    case delete(granted: Bool)
    /// 保留（team_keep）：以后就是那台电脑自己的账号，不再问
    case keep
    /// 移出账号列表（team_park）：登录信息留着，Team 再分配时加回来。电脑上的 cca 还不能删除（3.9.6～3.9.17）时只能这样
    case park
}

/// 远程管理的结果（RemoteClient.manage）
public enum ManageResult: Equatable, Sendable {
    /// 做完了（查用量的话，各个账号查没查成看账号的状态）；text：那台电脑上的 cca 做完说的那句（一起恢复默认别名：改了几个、这次没改的；
    /// 状态栏里的本次金额：打开、关掉了没有；代理中转：之后怎么连、测出来的延迟；清理过，别的是空的）
    case done(text: String)
    /// 那台电脑开始做了，一时没做完：它照样做完，结果在账号的状态里
    case pending
    /// 要先同意（重置额度会用掉一次机会：reset_credit；一起恢复默认别名：alias_reset；删除 Team 不再分配的账号：dropped_delete；用一份备份换掉
    /// 账号浏览器现在的资料：browser_restore；换账号浏览器的配置：browser_config）：那台电脑上的 cca 问的几句（邮箱只留 @ 前面那一截）；同意了带上
    /// 同意再做一次（重置额度、删除、浏览器的那两样是 granted；恢复默认别名是 scope：那张单子的编号，没有是空的）
    case consent(item: String, title: String, question: String, detail: String, scope: String)
    /// 那台电脑说不做：原因码（denied、rate、running、no_account、changed、unsupported、alias_no_team、relay_gone、host_consent、spawn、bad、failed，
    /// 还有 cca 自己的，像 alias_locked；App 的 Texts.manageFailure 照它说）、那台电脑写的原因（清理过，可能是空的）
    case refused(code: String, text: String)
    /// 没等到回话（同 LaunchResult.failed；另有 timeout、cancelled、bad_ask）
    case failed(RemoteFailure)

    /// MANAGED 帧的内容：`{"v":1,"ok":true}`（可能另有 `text`）、`{"v":1,"ok":true,"pending":true}`、`{"v":1,"ok":false,"code":…,"text":…}`，
    /// 要同意时另有 `item`、`title`、`question`、`detail`（一起恢复默认别名另有 `s`）；样子不对是 nil
    public static func parse(_ payload: Bytes) -> ManageResult? {
        guard let j = parsed(payload), jsonInt(j["v"]) == 1, let ok = jsonBool(j["ok"]) else { return nil }
        if ok { return jsonBool(j["pending"]) == true ? .pending : .done(text: clean(j["text"], 300)) }
        guard let code = j["code"] as? String, codeWord(code) else { return nil }
        if code == "consent", let item = j["item"] as? String, codeWord(item) {
            let s = j["s"] as? String ?? ""
            return .consent(item: item, title: clean(j["title"], 80), question: clean(j["question"], 120), detail: clean(j["detail"], 600),
                            scope: lowerHex(s, 16) ? s : "")
        }
        return .refused(code: code, text: clean(j["text"], 200))
    }
}

extension ManageResult: LauncherReply {}

enum ManageWait {
    /// 从要票据算起，最多等这么久（秒）：比那台电脑等命令的 15 秒（ops.rs 的 WAIT）长，它先回的 pending 等得到。代理中转的测速、测延迟，一键备份、
    /// 和云端同步浏览器、共享会话（要问 Team 的服务器）、定时任务里慢的那几样那台电脑等 75 秒（WAIT_TEST：没做成的原因、测出来的延迟、开好的链接只在回话里）
    static func timeout(_ op: ManageOp) -> Double {
        switch op {
        case .relaySpeed, .relayTest, .browserBackupAll, .browserSyncNow, .share, .shareLink: return 90.0
        case .schedule(let ask) where ask.slow: return 90.0
        default: return 30.0
        }
    }
}
