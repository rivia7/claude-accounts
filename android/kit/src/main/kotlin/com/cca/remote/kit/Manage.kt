// 远程管理（Manage.swift；docs/dev/launch.md「远程管理」）：那台电脑让这台手机管理它时（cca remote allow 手机 manage on；启动器的说明里的 m、
// 账号的状态里的 manage），手机进它的启动器（和远程启动一样的票据、开场白、握手），头一帧说要做哪一样（MANAGE，不发 HELLO），等它回话
// （MANAGED）。启动器在那台电脑上运行 Mac 上的 App 用的同一条 cca 命令：马上查一次用量、统计折合金额、开关远程会话、开关普通屏幕和局域网直连、
// 开关状态栏里的本次金额、
// 换 Codex 自动审查的等效模型、改别名、恢复默认别名（一个账号的、这台手机看得到的账号一起的）、Team 不再分配的账号删除还是保留、排序、
// 重置额度、开关时区跟出口、检测模型（查「降智」）、改模型检测的阈值、改会话限制、换并行评审的账号、备份和恢复账号浏览器的资料（一个账号的、
// 所有账号一次）、和云端自动同步、换账号浏览器的配置、给它指定机型和系统、跟不跟着自动更新内核、
// 代理中转（换、测速、填优选 IP、测延迟：Relay.kt）；
// 多账号协作的看板、判别器的偏好表启动器自己答（Board.kt）；把会话共享给 Team 里的设备、给 Team 外面的人一个只能看的链接（Share.kt）；定时任务（Schedule.kt）。
// 格式见 server/README.md「启动器」，和辅助程序的 ops.rs（Op::parse、answer）是一对
package com.cca.remote.kit

/** 要那台电脑做的一样（MANAGE 的内容）。账号是账号的状态里的编号（AccountStatus.id：按配对算的，和启动器的说明里能挑的账号一样） */
sealed class ManageOp {
    /** 马上查一次用量：tool（claude、codex、agy）、account 都可以没有——没有时查这台手机看得到的官方账号 */
    data class Usage(val tool: String?, val account: String?) : ManageOp()

    /** 马上统计折合金额 */
    data object Cost : ManageOp()

    /** 打开、关掉远程会话 */
    data class Remote(val on: Boolean) : ManageOp()

    /** 打开、关掉「在终端里启动的会话也用普通屏幕」（cca remote inline on|off）：那台电脑的账号的状态里有 inline 时才有（cca 4.0.2 起） */
    data class Inline(val on: Boolean) : ManageOp()

    /** 打开、关掉局域网直连（cca remote lan on|off）：那台电脑的账号的状态里有 lan 时才有（cca 4.0.2 起） */
    data class Lan(val on: Boolean) : ManageOp()

    /** 打开、关掉 cca 启动的会话显示的本次金额（cca cost line on|off）：那台电脑的账号的状态里有 cost_line 时才有 */
    data class CostLine(val on: Boolean) : ManageOp()

    /** 换 Codex 的自动审查按哪个模型的价格折算（cca cost review 模型）：model 是那台电脑的账号的状态里 cost_review 能选的一个 */
    data class CostReview(val model: String) : ManageOp()

    /** 改别名（空的是去掉别名、只留邮箱） */
    data class Rename(val account: String, val alias: String) : ManageOp()

    /** 恢复默认别名：改回 team（账号的状态里 teamAliases 的 id，按配对算的 Team 的编号）给的别名，以后跟着那个 Team 改（cca 3.8.6 起） */
    data class TeamAlias(val account: String, val team: String) : ManageOp()

    /**
     * 这台手机看得到的账号一起恢复默认别名（cca team reset-aliases，cca 3.8.6 起）：team 是优先用的那个 Team（teamAliases 的 id；有账号在几个
     * Team 里都有别名时要有，没有那台电脑回 changed）；scope：手机上同意了那台电脑问的（alias_reset），它给的那张单子的编号
     */
    data class TeamAliasAll(val team: String?, val scope: String?) : ManageOp()

    /**
     * Team 不再给、那台电脑本来就有的账号（账号的状态里 dropped 不是 null）删除、保留，还是移出账号列表：cca team dropped delete|keep|park
     * （cca 3.9.6 起；删除 3.9.18 起，账号的状态里 dropped 的 canDelete）
     */
    data class TeamDropped(val account: String, val choice: DroppedChoice) : ManageOp()

    /** 排先后：这个工具的、这台手机看得到的那几个账号排好的先后（看不到的在那台电脑的账号表里不动） */
    data class Reorder(val tool: String, val order: List<String>) : ManageOp()

    /** 重置额度（ChatGPT 账号）；granted：手机上已经同意了那台电脑问的（reset_credit） */
    data class Reset(val account: String, val granted: Boolean) : ManageOp()

    /** 时区跟出口（cca tz 账号 on|off）：开着时那台电脑给这个账号开的浏览器和桌面 App 用出口所在地的时区；账号的状态里有 tz 时才有 */
    data class ExitTz(val account: String, val on: Boolean) : ManageOp()

    /**
     * 模型检测（cca fingerprint 账号）：给旗舰、次旗舰各出几道题，看是不是「降智」了；几分钟（那台电脑上一次只检测一个账号，前面有在检测的
     * 要排队），那台电脑先回 pending（3.9.19 的 cca 这期间别的远程管理回 running，之后的照样能做），结论在账号的状态里
     * （AccountStatus.fingerprint，排队、检测中是 fingerprintBusy）；账号的状态里有 fp_can 时才有（旧版的宿主不给）
     */
    data class Fingerprint(val account: String) : ManageOp()

    /**
     * 模型检测的阈值（cca [codex|agy] fingerprint threshold 百分比）：tool 这种工具的回答像要的模型的比例不到 percent% 算疑似降智，
     * 已有的结果也照新的说；那台电脑的账号的状态里有 fp_threshold 时才有（旧版的宿主不给）
     */
    data class FpThreshold(val tool: String, val percent: Int) : ManageOp()

    /**
     * 官方账号的会话限制（cca session-limits 项 数）：key 是 HostSessionLimits.keys 的一个，value 是 0 起的整数（0 是不限；那台电脑还会照
     * 那一项的 max 查一遍）；那台电脑的账号的状态里有 session_limits 时才有（cca 4.0.22 起，旧版的宿主不给）
     */
    data class SessionLimit(val key: String, val value: Int) : ManageOp()

    /**
     * 并行评审请哪个账号（cca [codex|agy] reviewer 工具:账号|off）：tool 是哪种工具的会话（claude、codex、agy：HostReviewer.reviewed），account 是
     * 另一种工具的账号的编号，null 是关掉；那台电脑的账号的状态里有 reviewer 时才有（旧版的宿主不给），tool 不是 claude 的要有 reviewers（新版的 cca：
     * MANAGE 里带 `t`；claude 的不带，和以前一样）
     */
    data class Reviewer(val account: String?, val tool: String = "claude") : ManageOp()

    /**
     * 换评审用的模型、思考强度、快速模式（cca [codex|agy] reviewer 工具:账号 --model … / --effort … / --fast …）：account 是这种工具的会话现在的评审
     * 账号的编号；账号的状态里有那一块的 knobs 时才有（旧版的宿主不给）
     */
    data class ReviewerKnob(val account: String, val knob: com.cca.remote.kit.ReviewerKnob, val tool: String = "claude") : ManageOp()

    /**
     * 备份账号浏览器的资料（cca browser backup 账号）：那台电脑把这个账号专属的 Chrome 的资料复制一份留在它那里；账号的状态里有 browser 时才有
     * （cca 4.0.27 起）。不用同意；这个账号的 Chrome 开着时电脑说 browser_open
     */
    data class BrowserBackup(val account: String) : ManageOp()

    /**
     * 用一份备份换掉账号浏览器现在的资料（cca browser restore 账号 编号）：backup 是账号的状态里 browser 的一份备份的 id；那台电脑先要同意
     * （browser_restore，现在的会先自动备份一份）：granted 是手机上已经同意了它问的那几句（启动器自己算这个账号和这一份备份的范围）
     */
    data class BrowserRestore(val account: String, val backup: String, val granted: Boolean) : ManageOp()

    /**
     * 账号的浏览器改用 Team 给它定的配置（team 是 true），或者换回那台电脑自己原来的（cca browser config team|own 账号，cca 4.1.0 起）：账号的状态里
     * browser 的 config 是 differs、ownKept 是 true 时才有。网站会当成换了一台电脑：那台电脑先要同意（browser_config），granted 是手机上已经同意了；
     * 下次打开这个账号的浏览器时生效
     */
    data class BrowserConfig(val account: String, val team: Boolean, val granted: Boolean) : ManageOp()

    /**
     * 给账号的浏览器指定机型和系统（cca browser config set 账号 --model 机型 --macos 版本，cca 4.1.0 起）：账号的状态里 browser 有 pick 时才有，model、os
     * 是 HostStatus.macs 里的；model 是 HostMacs.HOST_ID 的是用那台电脑的真实硬件（过验证，cca 4.1.6 起），os 是空的。和 BrowserConfig 一样先要同意
     * （browser_config）、下次打开这个账号的浏览器时生效
     */
    data class BrowserPick(val account: String, val model: String, val os: String, val granted: Boolean) : ManageOp()

    /**
     * 账号的浏览器跟不跟着自动更新内核（cca browser kernel auto on|off 账号，cca 4.1.0 起）：账号的状态里 browser 有 kernel 时才有，不用同意。关了的停在
     * 现在这一版
     */
    data class BrowserKernel(val account: String, val on: Boolean) : ManageOp()

    /**
     * 账号的浏览器和 Team 的云端自动同步（cca browser sync on|off 账号，cca 4.1.1 起）：只管那台电脑上的，不用同意。账号的状态里 browser 有 sync 时才有。
     * account 是 null：这台手机看得到的账号里存得了云端的一起开、关（HostStatus.browserAll 时才有）
     */
    data class BrowserSync(val account: String?, val on: Boolean) : ManageOp()

    /**
     * 一键备份（cca browser backup --all，cca 4.1.1 起）：这台手机看得到的账号，用过浏览器的都在那台电脑上备份一份，开着自动同步的再存到云端；浏览器
     * 开着的先跳过。不用同意。HostStatus.browserAll 时才有。HostStatus.browserNow 的电脑只备份它管的账号（AccountBrowser.backsUp），在云端也单独留一份
     */
    data object BrowserBackupAll : ManageOp()

    /**
     * 立即同步（cca browser sync now 账号）：这个账号的浏览器现在就和云端同步一遍，不用同意。HostStatus.browserNowOne 时才有（cca 4.1.12 起：以前的电脑不看带没
     * 带账号，一律一起同步）。account 是 null：全部同步（cca browser sync now --all，cca 4.1.2 起），这台手机看得到的账号里存得了云端、开着自动同步的一起；
     * HostStatus.browserNow 时才有
     */
    data class BrowserSyncNow(val account: String?) : ManageOp()

    /**
     * 换代理中转（cca relay use）：place 那一边的账号经 relay 连，一个中转的 id（HostRelay.Hop）或者 HostRelay.direct（网络直连）。开着的会话不断。
     * 这几样只管这个配对所在的 Team 的；那台电脑的账号的状态里有 relay 时才有（旧版的宿主不给）。要重载路由器才生效的，那台电脑只记下，回话里说
     */
    data class RelayUse(val place: HostRelay.Place, val relay: String) : ManageOp()

    /** 几个 Team 都要经中转连的节点，优先用这个配对的 Team 的中转（cca relay prefer）：账号的状态里 relay 有 away 时才有 */
    data class RelayPrefer(val place: HostRelay.Place) : ManageOp()

    /** 测速（cca relay speedtest）：在那台电脑上（路由器那一边的在路由器上）从 Cloudflare 的地址里挑最快的几个给这个中转用，约半分钟 */
    data class RelaySpeed(val place: HostRelay.Place, val relay: String) : ManageOp()

    /** 这个走 Cloudflare 的中转连哪些优选 IP（cca relay ip，换掉原来的）：先用前面的；空的是不用优选 IP，连它自己的域名 */
    data class RelayIPs(val place: HostRelay.Place, val relay: String, val ips: List<String>) : ManageOp()

    /** 测每个中转、经它连的节点的延迟（cca relay test）：结果是回话里的那句 */
    data class RelayTest(val place: HostRelay.Place) : ManageOp()

    /**
     * 多账号协作的看板（cca swarm board，只读；Board.kt）：swarm 是领队的会话说明里的协作编号（SwarmTag.id），since：只要这个编号以后的
     * （null 是最新的那些），entry：只要这一条和它的全文。那台电脑的启动器自己答，回话经 RemoteClient.swarm 读
     */
    data class SwarmBoard(val swarm: String, val since: Long?, val entry: Long?) : ManageOp()

    /**
     * 判别器的偏好表（cca swarm route --show|--set|--reset）：看、改一类的先后、回到 cca 默认的；那台电脑的账号的状态里 swarm 是 1 起才有
     * （HostStatus.swarm），回话经 RemoteClient.swarm 读
     */
    data class SwarmRoute(val change: SwarmRouteChange) : ManageOp()

    /** 哪种工具的官方账号查风控（cca risk set claude|codex|agy on|off）：那台电脑的 riskSettings 里有这种工具的开关时才有 */
    data class RiskWatch(val tool: String, val on: Boolean) : ManageOp()

    /** Claude 账号触发 SafeGuard 以后提不提醒（cca risk set safeguard on|off）：那台电脑的 riskSettings 里有这一项时才有 */
    data class RiskSafeguard(val on: Boolean) : ManageOp()

    /** 开关启动前高危风控冲突拦截（cca risk set intercept on|off）：那台电脑的账号状态里有 riskSettings 时才有 */
    data class RiskIntercept(val on: Boolean) : ManageOp()

    /** 修改启动前风控的时间窗口（cca risk set cooldown|travel|quarantine 数）：key 在 HostRiskSettings.knobKeys 里，0 是不限 */
    data class RiskKnob(val key: String, val value: Int) : ManageOp()

    /** 恢复启动前风控的全部默认设置（cca risk set default） */
    data object RiskDefault : ManageOp()

    /** 恢复已豁免短时切号提醒的仓库（cca [工具] risk unmute [仓库|all] [--all]）：tool 为 null 时恢复全部工具，repo 为 null 或 "all" 时恢复全部仓库 */
    data class RiskUnmute(val tool: String?, val repo: String?) : ManageOp()

    /**
     * 确认账号已被官方封禁，立下 30 天脱敏封号防连坐墓碑（cca [工具] risk banned 账号）；account 是「Claude 墓碑」页上已移出或删除的那一项的
     * 编号（HostCemetery.TombItem.id）时补一条标记，只算进那一页的统计
     */
    data class RiskBan(val account: String) : ManageOp()

    /** 解除存活账号的封号墓碑或消除疑似封禁标记（cca [工具] risk unban 账号） */
    data class RiskUnbanAccount(val account: String) : ManageOp()

    /** 按墓碑编号撤销一条 30 天封号墓碑（cca [工具] risk unban 墓碑编号，用于已删死号的墓碑） */
    data class RiskUnbanTomb(val tool: String, val tomb: String) : ManageOp()

    /**
     * 标一个 Claude 账号的套餐、来源，或者是不是配对的这个 Team 给的（cca risk mark）：account 是「Claude 墓碑」页上那一项的编号（在用的、已封号的、
     * 已移出或删除的都行），value 在 HostCemetery.MarkItem.choices 里，空的是清掉标记。那台电脑的 HostCemetery.grouped 时才有；
     * Team 只给 HostCemetery.TombItem.team 不是 null 的
     */
    data class RiskMark(val account: String, val item: HostCemetery.MarkItem, val value: String) : ManageOp()

    /**
     * 看一个会话现在共享给了谁、能共享给 Team 里的哪几台：启动器自己答。这四样的回话经 RemoteClient.sharing 读；会话的说明里有 share
     * （SessionInfo.canShare）时才有
     */
    data class ShareList(val session: String) : ManageOp()

    /**
     * 把会话共享给 Team 里的设备（cca remote share 会话 设备… --for 多久 [--control]）：to 是设备的编号（ShareMember.id，1～ManageOp.shareMax 台），
     * control 是让它们操作（不是就只能看），life 是 ShareLife.team 里的。让它们操作的那台电脑先要同意（remote_share）：granted 是手机上已经同意了
     * 它问的那几句（启动器自己算这个会话和这几台的范围）；只能看的不问
     */
    data class Share(val session: String, val to: List<String>, val control: Boolean, val life: ShareLife, val granted: Boolean) : ManageOp()

    /**
     * 给 Team 外面的人一个链接（cca remote share 会话 --link --for 多久）：只能看，10 分钟内只能一台设备打开；life 是 ShareLife.link 里的，从对方打开时
     * 算起。那台电脑先要同意（remote_share）
     */
    data class ShareLink(val session: String, val life: ShareLife, val granted: Boolean) : ManageOp()

    /** 停止一个共享（cca remote unshare 编号）：id 是 SessionShare.id */
    data class Unshare(val id: String) : ManageOp()

    /** 定时任务的哪一样（Schedule.kt），回话经 RemoteClient.schedule 读 */
    data class Schedule(val ask: ScheduleAsk) : ManageOp()

    /**
     * MANAGE 的内容：{"v":1,"op":…}，紧凑的 JSON、非 ASCII 原样、键照这个先后，各样只带它要的（server/README.md「启动器」）。
     * 工具、账号的编号、别名、个数不是那个样子：null（辅助程序不认的这里就不发）
     */
    val payload: ByteArray?
        get() {
            val s = StringBuilder("{\"v\":1,\"op\":")
            when (this) {
                is Usage -> {
                    s.append("\"usage\"")
                    if (tool != null) {
                        if (tool !in LaunchTemplate.tools) return null
                        s.append(",\"k\":\"$tool\"")
                    }
                    if (account != null) {
                        if (!lowerHex(account, 16)) return null
                        s.append(",\"a\":\"$account\"")
                    }
                }
                Cost -> s.append("\"cost\"")
                is Remote -> s.append("\"remote\",\"on\":$on")
                is Inline -> s.append("\"inline\",\"on\":$on")
                is Lan -> s.append("\"lan\",\"on\":$on")
                is CostLine -> s.append("\"cost_line\",\"on\":$on")
                is CostReview -> {
                    if (!modelOK(model)) return null
                    s.append("\"cost_review\",\"m\":\"$model\"")
                }
                is Rename -> {
                    val t = trimmed(alias)
                    if (!lowerHex(account, 16) || !aliasOK(t)) return null
                    s.append("\"rename\",\"a\":\"$account\",\"n\":").append(LaunchAsk.quoted(t))
                }
                is TeamAlias -> {
                    if (!lowerHex(account, 16) || !lowerHex(team, 16)) return null
                    s.append("\"team_alias\",\"a\":\"$account\",\"t\":\"$team\"")
                }
                is TeamAliasAll -> {
                    s.append("\"team_alias_all\"")
                    if (team != null) {
                        if (!lowerHex(team, 16)) return null
                        s.append(",\"t\":\"$team\"")
                    }
                    if (scope != null) {
                        if (!lowerHex(scope, 16)) return null
                        s.append(",\"s\":\"$scope\"")
                    }
                }
                is TeamDropped -> {
                    if (!lowerHex(account, 16)) return null
                    when (choice) {
                        is DroppedChoice.Delete -> {
                            s.append("\"team_rm\",\"a\":\"$account\"")
                            if (choice.granted) s.append(",\"g\":\"dropped_delete\"")
                        }
                        DroppedChoice.Keep -> s.append("\"team_keep\",\"a\":\"$account\"")
                        DroppedChoice.Park -> s.append("\"team_park\",\"a\":\"$account\"")
                    }
                }
                is Reorder -> {
                    if (tool !in LaunchTemplate.tools || order.size !in 1..orderMax || !order.all { lowerHex(it, 16) } ||
                        order.toSet().size != order.size
                    ) {
                        return null
                    }
                    s.append("\"reorder\",\"k\":\"$tool\",\"o\":[").append(order.joinToString(",") { "\"$it\"" }).append("]")
                }
                is Reset -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"reset\",\"a\":\"$account\"")
                    if (granted) s.append(",\"g\":\"reset_credit\"")
                }
                is ExitTz -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"exit_tz\",\"a\":\"$account\",\"on\":$on")
                }
                is Fingerprint -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"fingerprint\",\"a\":\"$account\"")
                }
                is FpThreshold -> {
                    if (tool !in LaunchTemplate.tools || percent !in thresholdRange) return null
                    s.append("\"fp_threshold\",\"k\":\"$tool\",\"p\":$percent")
                }
                is SessionLimit -> {
                    if (key !in HostSessionLimits.keys || value !in sessionLimitRange) return null
                    s.append("\"session_limit\",\"i\":\"$key\",\"x\":$value")
                }
                is Reviewer -> {
                    val t = reviewedField(tool) ?: return null
                    if (account == null) {
                        s.append("\"reviewer\",\"on\":false").append(t)
                    } else {
                        if (!lowerHex(account, 16)) return null
                        s.append("\"reviewer\",\"on\":true,\"a\":\"$account\"").append(t)
                    }
                }
                is ReviewerKnob -> {
                    val field = knob.field
                    val t = reviewedField(tool)
                    if (!lowerHex(account, 16) || field == null || t == null) return null
                    s.append("\"reviewer\",\"on\":true,\"a\":\"$account\"").append(t).append(field)
                }
                is BrowserBackup -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"browser_backup\",\"a\":\"$account\"")
                }
                is BrowserRestore -> {
                    if (!lowerHex(account, 16) || !AccountBrowser.stampOK(backup)) return null
                    s.append("\"browser_restore\",\"a\":\"$account\",\"b\":\"$backup\"")
                    if (granted) s.append(",\"g\":\"browser_restore\"")
                }
                is BrowserConfig -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"browser_config\",\"a\":\"$account\",\"b\":\"${if (team) "team" else "own"}\"")
                    if (granted) s.append(",\"g\":\"browser_config\"")
                }
                is BrowserPick -> {
                    // 真实硬件（HostMacs.HOST_ID）不带系统：系统就是那台电脑自己的
                    val host = model == HostMacs.HOST_ID
                    if (!lowerHex(account, 16) || !HostMacs.modelOK(model) || !(if (host) os.isEmpty() else HostMacs.systemOK(os))) return null
                    s.append("\"browser_config\",\"a\":\"$account\",\"b\":\"set\",\"m\":\"$model\"")
                    if (!host) s.append(",\"os\":\"$os\"")
                    if (granted) s.append(",\"g\":\"browser_config\"")
                }
                is BrowserKernel -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"browser_kernel\",\"a\":\"$account\",\"on\":$on")
                }
                is BrowserSync -> {
                    s.append("\"browser_sync\"")
                    if (account != null) {
                        if (!lowerHex(account, 16)) return null
                        s.append(",\"a\":\"$account\"")
                    }
                    s.append(",\"on\":$on")
                }
                is BrowserBackupAll -> s.append("\"browser_backup_all\"")
                is BrowserSyncNow -> {
                    s.append("\"browser_sync_now\"")
                    if (account != null) {
                        if (!lowerHex(account, 16)) return null
                        s.append(",\"a\":\"$account\"")
                    }
                }
                is RelayUse -> {
                    if (relay != HostRelay.direct && !HostRelay.idOK(relay)) return null
                    s.append("\"relay\",\"w\":\"${place.raw}\",\"n\":\"$relay\"")
                }
                is RelayPrefer -> s.append("\"relay_prefer\",\"w\":\"${place.raw}\"")
                is RelaySpeed -> {
                    if (!HostRelay.idOK(relay)) return null
                    s.append("\"relay_speed\",\"w\":\"${place.raw}\",\"n\":\"$relay\"")
                }
                is RelayIPs -> {
                    if (!HostRelay.idOK(relay) || ips.size > HostRelay.ipsMax || !ips.all { HostRelay.ipOK(it) }) return null
                    s.append("\"relay_ip\",\"w\":\"${place.raw}\",\"n\":\"$relay\",\"ips\":[").append(ips.joinToString(",") { "\"$it\"" }).append("]")
                }
                is RelayTest -> s.append("\"relay_test\",\"w\":\"${place.raw}\"")
                is SwarmBoard -> {
                    if (!lowerHex(swarm, 16)) return null
                    s.append("\"swarm_board\",\"w\":\"$swarm\"")
                    if (since != null) {
                        if (since < 0) return null
                        s.append(",\"f\":$since")
                    }
                    if (entry != null) {
                        if (entry < 1) return null
                        s.append(",\"e\":$entry")
                    }
                }
                is SwarmRoute -> {
                    s.append("\"swarm_route\"")
                    when (val c = change) {
                        SwarmRouteChange.Show -> {}
                        is SwarmRouteChange.Set -> {
                            val table = com.cca.remote.kit.SwarmRoute
                            if (c.kind !in table.kindIDs || c.models.size > table.modelsMax || c.models.toSet().size != c.models.size ||
                                !c.models.all { table.specOK(it) }
                            ) {
                                return null
                            }
                            s.append(",\"c\":\"${c.kind}\",\"ms\":[").append(c.models.joinToString(",") { LaunchAsk.quoted(it) }).append("]")
                        }
                        SwarmRouteChange.Reset -> s.append(",\"r\":true")
                    }
                }
                is RiskWatch -> {
                    if (tool !in HostRiskSettings.watchKeys) return null
                    s.append("\"risk_set\",\"i\":\"$tool\",\"on\":$on")
                }
                is RiskSafeguard -> s.append("\"risk_set\",\"i\":\"safeguard\",\"on\":$on")
                is RiskIntercept -> s.append("\"risk_set\",\"i\":\"intercept\",\"on\":$on")
                is RiskKnob -> {
                    if (key !in HostRiskSettings.knobKeys || value !in 0..HostRiskSettings.knobMax) return null
                    s.append("\"risk_set\",\"i\":\"$key\",\"x\":$value")
                }
                RiskDefault -> s.append("\"risk_set\",\"i\":\"default\"")
                is RiskUnmute -> {
                    s.append("\"risk_unmute\"")
                    if (tool != null) {
                        if (tool !in LaunchTemplate.tools) return null
                        s.append(",\"k\":\"$tool\"")
                    }
                    if (repo != null) {
                        if (!HostRisk.repoOK(repo)) return null
                        s.append(",\"n\":\"$repo\"")
                    }
                }
                is RiskBan -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"risk_ban\",\"a\":\"$account\"")
                }
                is RiskUnbanAccount -> {
                    if (!lowerHex(account, 16)) return null
                    s.append("\"risk_unban\",\"a\":\"$account\"")
                }
                is RiskUnbanTomb -> {
                    if (tool !in LaunchTemplate.tools || !HostRisk.tombIDOK(tomb)) return null
                    s.append("\"risk_unban\",\"k\":\"$tool\",\"n\":\"$tomb\"")
                }
                is RiskMark -> {
                    if (!lowerHex(account, 16) || (value.isNotEmpty() && value !in item.choices)) return null
                    s.append("\"risk_mark\",\"a\":\"$account\",\"i\":\"${item.raw}\",\"m\":\"${value.ifEmpty { "default" }}\"")
                }
                is ShareList -> {
                    if (!lowerHex(session, 32)) return null
                    s.append("\"share_list\",\"sid\":\"$session\"")
                }
                is Share -> {
                    if (!lowerHex(session, 32) || to.size !in 1..shareMax || !to.all { lowerHex(it, 16) } || to.toSet().size != to.size ||
                        life !in ShareLife.team
                    ) {
                        return null
                    }
                    s.append("\"share\",\"sid\":\"$session\",\"to\":[").append(to.joinToString(",") { "\"$it\"" })
                    s.append("],\"on\":$control,\"for\":\"${life.raw}\"")
                    if (granted) s.append(",\"g\":\"remote_share\"")
                }
                is ShareLink -> {
                    if (!lowerHex(session, 32) || life !in ShareLife.link) return null
                    s.append("\"share_link\",\"sid\":\"$session\",\"for\":\"${life.raw}\"")
                    if (granted) s.append(",\"g\":\"remote_share\"")
                }
                is Unshare -> {
                    if (!lowerHex(id, 32)) return null
                    s.append("\"unshare\",\"id\":\"$id\"")
                }
                is Schedule -> s.append(ask.fields ?: return null)
            }
            val b = utf8(s.append("}").toString())
            return if (b.size <= payloadMax) b else null
        }

    /** 整个 MANAGE 帧（类型、4 个字节的大端长度、内容）；不能发是 null（同 payload） */
    val frame: ByteArray? get() = payload?.let { Frame.make(Frame.manage, it) }

    companion object {
        /** 别名最多几个字（按 Unicode 码位数，和辅助程序的 chars().count() 一样） */
        const val aliasMax = 64

        /** 排序时最多几个账号 */
        const val orderMax = 64

        /** 一次最多共享给几台（辅助程序 share.rs 的 PER_SESSION：一个会话最多共享给这么多） */
        const val shareMax = 8

        /** MANAGE 的内容最长多少个字节（4.2.7 及以前的 cca 是 4096：只有定时任务的会超过，它们不认那几样） */
        const val payloadMax = 16384

        /** 模型检测的阈值能设多少（百分之几：辅助程序 fingerprint/threshold.rs 的 MIN～MAX） */
        val thresholdRange = 1..99

        /** 会话限制的一项能设多少（辅助程序 session/limit.rs 的 KNOBS 里最大的那个 max） */
        val sessionLimitRange = 0..999

        /** reviewer 的 `t`（哪种工具的会话）：claude 不写（旧版的 cca 只认这一种，没写的就是它），codex、agy 写 `,"t":"codex"`；认不出的是 null（不发） */
        internal fun reviewedField(tool: String): String? =
            when {
                tool !in HostReviewer.reviewed -> null
                tool == "claude" -> ""
                else -> ",\"t\":\"$tool\""
            }

        /** JSON 里的阈值（百分之几，四舍五入同 Swift 的 roundedInt）：不在 thresholdRange 里的、不是数的是 null */
        fun threshold(x: Any?): Int? = roundedInt(x)?.takeIf { it in thresholdRange.first.toLong()..thresholdRange.last.toLong() }?.toInt()

        /**
         * 模型名能不能发（cost_review 的 m）：小写字母或数字开头，只有小写字母、数字、「.」「-」，最多 48 个字符（那台电脑上的 cca 还会照
         * 它的价格表查一遍）
         */
        fun modelOK(m: String): Boolean {
            fun ok(c: Int) = c in 'a'.code..'z'.code || c in '0'.code..'9'.code
            val u = scalars(m)
            val f = u.firstOrNull() ?: return false
            if (u.size > 48 || !ok(f)) return false
            return u.all { ok(it) || it == '.'.code || it == '-'.code }
        }

        /** 去掉首尾的空白（Unicode 的 White_Space：和辅助程序的 trim() 一样） */
        fun trimmed(s: String): String {
            val u = scalars(s)
            var a = 0
            var b = u.size
            while (a < b && isWhite(u[a])) a++
            while (b > a && isWhite(u[b - 1])) b--
            val out = StringBuilder()
            for (i in a until b) out.appendCodePoint(u[i])
            return out.toString()
        }

        /** 别名能不能发（去掉首尾的空白以后）：最多 64 个字、没有控制字符、不以 - 开头（cca 拿「-」当去掉别名）；空的能发（去掉别名） */
        fun aliasOK(s: String): Boolean {
            val t = trimmed(s)
            val u = scalars(t)
            return u.size <= aliasMax && u.none { Character.getType(it) == Character.CONTROL.toInt() } && !t.startsWith("-")
        }
    }
}

/** Team 不再给的账号怎么定（ManageOp.TeamDropped） */
sealed class DroppedChoice {
    /**
     * 删除（team_rm，cca 3.9.18 起）：和电脑上的 cca rm 一样，退出登录，删掉登录凭证、浏览器资料和账号目录。那台电脑先要同意（dropped_delete，
     * 默认不删）：granted 是手机上已经同意了它问的那一句（启动器自己算这个账号的范围）
     */
    data class Delete(val granted: Boolean) : DroppedChoice()

    /** 保留（team_keep）：以后就是那台电脑自己的账号，不再问 */
    data object Keep : DroppedChoice()

    /** 移出账号列表（team_park）：登录信息留着，Team 再分配时加回来。电脑上的 cca 还不能删除（3.9.6～3.9.17）时只能这样 */
    data object Park : DroppedChoice()
}

/** 远程管理的结果（RemoteClient.manage） */
sealed class ManageResult {
    /**
     * 做完了（查用量的话，各个账号查没查成看账号的状态）；text：那台电脑上的 cca 做完说的那句（一起恢复默认别名：改了几个、这次没改的；
     * 状态栏里的本次金额：打开、关掉了没有；代理中转：之后怎么连、测出来的延迟；清理过，别的是空的）
     */
    data class Done(val text: String) : ManageResult()

    /** 那台电脑开始做了，一时没做完：它照样做完，结果在账号的状态里 */
    data object Pending : ManageResult()

    /**
     * 要先同意（重置额度会用掉一次机会：reset_credit；一起恢复默认别名：alias_reset；删除 Team 不再分配的账号：dropped_delete；用一份备份换掉
     * 账号浏览器现在的资料：browser_restore；换账号浏览器的配置：browser_config）：那台电脑上的 cca 问的几句（邮箱只留 @ 前面那一截）；同意了带上
     * 同意再做一次（重置额度、删除、浏览器的那两样是 granted；恢复默认别名是 scope：那张单子的编号，没有是空的）
     */
    data class Consent(val item: String, val title: String, val question: String, val detail: String, val scope: String) : ManageResult()

    /**
     * 那台电脑说不做：原因码（denied、rate、running、no_account、changed、unsupported、alias_no_team、relay_gone、host_consent、spawn、bad、failed，
     * 还有 cca 自己的，像 alias_locked；App 的说法照它说）、那台电脑写的原因（清理过，可能是空的）
     */
    data class Refused(val code: String, val text: String) : ManageResult()

    /** 没等到回话（同 LaunchResult.Failed；另有 timeout、cancelled、bad_ask） */
    data class Failed(val failure: RemoteFailure) : ManageResult()

    companion object {
        /**
         * MANAGED 帧的内容：{"v":1,"ok":true}（可能另有 text）、{"v":1,"ok":true,"pending":true}、{"v":1,"ok":false,"code":…,"text":…}，
         * 要同意时另有 item、title、question、detail（一起恢复默认别名另有 s）；样子不对是 null
         */
        fun parse(payload: ByteArray): ManageResult? {
            val j = parsed(payload) ?: return null
            if (jsonInt(j["v"]) != 1L) return null
            val ok = jsonBool(j["ok"]) ?: return null
            if (ok) return if (jsonBool(j["pending"]) == true) Pending else Done(clean(j["text"], 300))
            val code = (j["code"] as? String)?.takeIf { codeWord(it) } ?: return null
            val item = j["item"] as? String
            if (code == "consent" && item != null && codeWord(item)) {
                val s = j["s"] as? String ?: ""
                return Consent(item, clean(j["title"], 80), clean(j["question"], 120), clean(j["detail"], 600), if (lowerHex(s, 16)) s else "")
            }
            return Refused(code, clean(j["text"], 200))
        }
    }
}

object ManageWait {
    /**
     * 从要票据算起，最多等这么久（秒）：比那台电脑等命令的 15 秒（ops.rs 的 WAIT）长，它先回的 pending 等得到。代理中转的测速、测延迟，一键备份、
     * 和云端同步浏览器、共享会话（要问 Team 的服务器）、定时任务里慢的那几样那台电脑等 75 秒（WAIT_TEST：没做成的原因、测出来的延迟、开好的链接只在回话里）
     */
    fun timeout(op: ManageOp): Double =
        when (op) {
            is ManageOp.RelaySpeed, is ManageOp.RelayTest, is ManageOp.BrowserBackupAll, is ManageOp.BrowserSyncNow -> 90.0
            is ManageOp.Share, is ManageOp.ShareLink -> 90.0
            is ManageOp.Schedule -> if (op.ask.slow) 90.0 else 30.0
            else -> 30.0
        }
}
