// 新建会话（远程启动）、远程管理的字（ios/App/Texts.swift 里的同名几个）：说法照 iPhone 的（iPhone 照 Mac App 里那几个按钮），改了这里对着
// iPhone 的同名函数看（.claude/rules/android-app.md）。写成 Texts 的扩展：用的时候和 iPhone 一样是 Texts.xxx
package com.cca.remote.ui

import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.AccountDropped
import com.cca.remote.kit.AccountTeamAlias
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.LaunchProjects
import com.cca.remote.kit.LaunchSwarm
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.SwarmRouteChange
import com.cca.remote.model.AliasResetTeam

// ---- 新建会话（远程启动）

/** 模板的第二行：「Claude Code · 工作」；withAccount 是 false（那台电脑的 cca 让起的时候挑账号）时只写工具 */
fun Texts.templateTool(t: LaunchTemplate, withAccount: Boolean = true): String =
    listOfNotNull(cliProduct(t.tool), if (withAccount) nonEmpty(t.account) else null).joinToString(" · ")

/**
 * 模板另外设的模型、思考强度、快速模式（和 Mac App 的 Texts.templateKnobs、cca 的 knobs_text 一样的说法）：
 * 「模型 opus · 思考强度 high · 快速模式 开」；都没设是空的
 */
fun Texts.templateKnobs(t: LaunchTemplate): String =
    listOfNotNull(
        nonEmpty(t.model)?.let { "模型 " + it },
        nonEmpty(t.effort)?.let { "思考强度 " + it },
        t.fast?.let { "快速模式 " + if (it) "开" else "关" },
    ).joinToString(" · ")

/**
 * 模板的「协作」（和 cca 的 swarm_text、Mac App 的 Texts.templateSwarm 一样的说法）：「协作：队员用 ChatGPT 个人、Gemini 工作（最多 4 个）」；
 * 圈的账号在那台电脑上都没了时说一句
 */
fun Texts.templateSwarm(s: LaunchSwarm): String {
    val who = if (s.accounts.isEmpty()) "圈的账号都不在了" else "队员用 " + s.accounts.joinToString("、") { toolName(it.tool) + " " + it.name }
    return "协作：" + who + "（最多 " + s.max + " 个）"
}

/** 能选的项目分的组（和 Mac App 的 Texts.projectGroup 一样的说法）：最近用过的、哪个授权目录里的 */
fun Texts.projectGroup(g: LaunchProjects.Group): String = g.root?.ifEmpty { "其他" } ?: "最近用过"

/**
 * 能选的一个项目怎么写（和 Mac App 的 Texts.projectRow 一样）：名字、下面的小字。在授权目录 root 那一组里的写它下面的那一截（root 自己写明是授权目录
 * 本身），「最近用过」里的、选好的（root 是 null）写最后一截，后面是在哪
 */
fun Texts.projectRow(dir: String, root: String?): Pair<String, String?> {
    val last = dir.split('/').lastOrNull { it.isNotEmpty() } ?: dir
    if (root.isNullOrEmpty()) {
        val place = if ('/' in dir) dir.dropLast(last.length) else ""
        return last to nonEmpty(if (place.length > 1) place.removeSuffix("/") else place)
    }
    return if (dir == root) last to "授权目录本身" else dir.removePrefix(root + "/") to null
}

/** 能选的项目没列全时说一句；列全了是 null */
fun Texts.projectsNote(p: LaunchProjects): String? =
    nonEmpty(
        listOfNotNull(
            if (p.more > 0) "另外 " + p.more + " 个没有列出来（太多了）" else null,
            if (p.partial) "有的授权目录没有读到，只能选它本身：电脑可能正在询问是否允许读取" else null,
        ).joinToString("；"),
    )

/** 「选择项目」那一页最下面：没列全的说一句，再说授权目录在哪里加（手机上加不了） */
fun Texts.projectsFooter(p: LaunchProjects?): String =
    listOfNotNull(
        p?.let { projectsNote(it) },
        "授权目录在电脑上添加：打开 cca App 的「远程会话」，在「远程启动」中点「添加…」（或在终端运行 cca remote dirs add 文件夹）。",
    ).joinToString("\n")

/** 没问到能选哪些项目：那台电脑说的原因码（同 launchFailure） */
fun Texts.projectsFailure(code: String, text: String): String = if (code == "rate") "读取太频繁，请过几秒再试" else launchFailure(code, text)

/** 没问到能选哪些项目：没等到回话（同 launchUnreached；只是读一下，没有启动什么） */
fun Texts.projectsUnreached(code: String): String =
    when (code) {
        "no_session", "nohost" -> "电脑暂时收不到请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        "timeout", "lost" -> "电脑没有响应，请稍后再试"
        else -> launchUnreached(code)
    }

/** 选着的模板没有能挑的账号（那台电脑上这个工具的账号都不经这个配对所在的服务器中转，或者都删了） */
fun Texts.launchNoAccount(tool: String): String =
    "电脑上没有可用于这个模板的 " + toolName(tool) + " 账号（账号需要经这个配对所在的服务器中转）。请在电脑上添加账号后再试"

/**
 * 那台电脑的启动器说没起：原因码（server/README.md「启动器」）→ App 自己的一句话；不认识的原因码照那台电脑写的原因说，它也没写的说一句通用的。
 * picked：挑了账号（3.7.10 起的 cca）：说账号的那几个照挑的账号说，不是模板的；project：文件夹是选的项目，不是模板写的
 */
fun Texts.launchFailure(code: String, text: String, picked: Boolean = false, project: Boolean = false): String =
    when (code) {
        "denied" -> "电脑不允许这台手机远程启动会话。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许远程启动」（或在终端运行 cca remote allow 手机名称 launch on）"
        "no_template" -> "这个模板已被删除。列表已刷新，请重新选择"
        "changed" -> "这个模板已被修改。列表已刷新，请确认后再启动"
        "no_account" -> if (picked) "选择的账号在电脑上已不存在（可能已删除或改了登录）。列表已刷新，请重新选择" else "模板使用的账号已不存在，请在电脑上修改这个模板"
        "need_account" -> "电脑上的 cca 已更新，启动时要选择账号。列表已刷新，请选择账号后再启动"
        "no_dir" -> if (project) "选择的项目在电脑上已不存在。列表已刷新，请重新选择" else "模板的文件夹已不存在，请在电脑上修改这个模板"
        "need_dir" -> "启动时要选择一个项目。列表已刷新，请选择项目后再启动"
        "bad_dir" -> "选择的项目已不在电脑的授权目录中。列表已刷新，请重新选择"
        "no_roots" -> "电脑上没有授权目录，没有项目可选。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中添加授权目录（或在终端运行 cca remote dirs add 文件夹）"
        "bad_args" -> "模板的参数无法使用（未通过启动前的检查），请在电脑上修改这个模板"
        "other_hub" ->
            if (picked) {
                "这个账号现在经另一个 Team 的服务器中转，无法从这里启动。请换一个账号，或使用经那个 Team 的配对"
            } else {
                "模板的账号现在经另一个 Team 的服务器中转，无法从这里启动，请使用经那个 Team 的配对"
            }
        "account_busy" ->
            if (picked) {
                "这个账号在电脑上打开的会话已达上限，请先结束几个或换一个账号再试"
            } else {
                "模板使用的账号在电脑上打开的会话已达上限，请先结束几个再试"
            }
        "busy" -> "电脑上打开的会话太多，请先结束几个再试"
        "rate" -> "启动太频繁，请稍后再试"
        "spawn" -> "会话启动失败。可在电脑上运行 cca remote launcher log 查看原因"
        "swarm" ->
            if (picked) {
                "模板圈给队员的账号在电脑上都已不存在，或只剩选择的这个账号（领队的账号不能当队员）。请换一个账号，或在电脑上修改这个模板"
            } else {
                "模板圈给队员的账号在电脑上都已不存在，或只剩模板自己的账号（领队的账号不能当队员）。请在电脑上修改这个模板"
            }
        "no_reviewer" -> "电脑上还没选由谁评审，或选的账号已不存在，没有启动。列表已刷新：可以不打开「并行评审」再启动，或先在电脑上选好评审账号"
        "risk_blocked" -> nonEmpty(text) ?: "这个账号或它的出口涉及封号，电脑没有启动。请先换个节点或撤销封号标记"
        "risk_confirm" -> nonEmpty(text) ?: "启动前发现风险，需要确认后才能启动"
        "bad" -> "电脑无法识别这个请求，请把本 App 和电脑上的 cca 都更新到最新版"
        else -> nonEmpty(text) ?: ("启动失败（" + code + "）")
    }

/**
 * 没等到启动器回话：原因码（RemoteFailure 的、连接关掉的那几个词，另有 timeout、bad_ask，kit 的 LaunchResult）→ 一句话。请求发出去以后断了、
 * 没等到回话的，会话可能已经起来了
 */
fun Texts.launchUnreached(code: String): String =
    when (code) {
        "no_session", "nohost" -> "电脑暂时收不到启动请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        "timeout", "lost" -> "电脑没有响应。会话可能已经启动，请稍后在列表中查看"
        "bad_ask" -> "开场白无法发送：不能只有空白，最多 " + LaunchAsk.lineMax + " 个字"
        "cancelled" -> "已取消等待"
        "refused" -> "电脑不允许这台手机远程启动会话"
        "pin", "unreachable", "denied", "unknown_device", "no_key", "rate", "busy", "clock" -> listFailure(code)
        else -> closed(code)
    }

// ---- 远程管理（手机上让电脑做：在电脑上运行 cca 的同一条命令，说法照 Mac App 里那几个按钮）

/** 一样操作叫什么（按钮、「…失败」） */
fun Texts.manageWhat(op: ManageOp): String =
    when (op) {
        is ManageOp.Usage -> "刷新用量"
        ManageOp.Cost -> "统计折合金额"
        is ManageOp.Remote -> if (op.on) "打开远程会话" else "关闭远程会话"
        is ManageOp.Inline -> if (op.on) "打开普通屏幕" else "关闭普通屏幕"
        is ManageOp.Lan -> if (op.on) "打开局域网直连" else "关闭局域网直连"
        is ManageOp.CostLine -> if (op.on) "打开状态栏里的本次金额、上下文和额度" else "关掉状态栏里的本次金额、上下文和额度"
        is ManageOp.CostReview -> "更换自动审查的等效模型"
        is ManageOp.Rename -> "改别名"
        is ManageOp.TeamAlias, is ManageOp.TeamAliasAll -> "恢复默认别名"
        is ManageOp.TeamDropped ->
            when (op.choice) {
                is DroppedChoice.Delete -> "删除账号"
                DroppedChoice.Keep -> "保留账号"
                DroppedChoice.Park -> "移出账号列表"
            }
        is ManageOp.Reorder -> "调整顺序"
        is ManageOp.Reset -> "重置额度"
        is ManageOp.ExitTz -> if (op.on) "打开时区跟出口" else "关掉时区跟出口"
        is ManageOp.Fingerprint -> "检测模型"
        is ManageOp.FpThreshold -> "改模型检测的阈值"
        is ManageOp.SessionLimit -> "改会话限制"
        is ManageOp.Reviewer -> if (op.account == null) "关闭并行评审" else "更换评审账号"
        is ManageOp.ReviewerKnob ->
            when (op.knob) {
                is ReviewerKnob.Model -> "更换评审的模型"
                is ReviewerKnob.Effort -> "更换评审的思考强度"
                is ReviewerKnob.Fast -> "更改评审的快速模式"
            }
        is ManageOp.BrowserBackup -> "备份浏览器资料"
        is ManageOp.BrowserRestore -> "恢复浏览器资料"
        is ManageOp.BrowserConfig -> "换浏览器的配置"
        is ManageOp.BrowserPick -> "指定浏览器的机型和系统"
        is ManageOp.BrowserKernel -> if (op.on) "打开自动更新内核" else "关掉自动更新内核"
        is ManageOp.BrowserSync -> if (op.on) "打开浏览器的自动同步" else "关掉浏览器的自动同步"
        ManageOp.BrowserBackupAll -> "备份所有账号的浏览器"
        is ManageOp.BrowserSyncNow -> if (op.account == null) "同步所有账号的浏览器" else "同步浏览器"
        is ManageOp.RelayUse -> "换中转"
        is ManageOp.RelayPrefer -> "换成优先用这个 Team 的中转"
        is ManageOp.RelaySpeed -> "测速"
        is ManageOp.RelayIPs -> "修改优选 IP"
        is ManageOp.RelayTest -> "测延迟"
        is ManageOp.SwarmBoard -> "看看板"
        is ManageOp.SwarmRoute -> if (op.change == SwarmRouteChange.Show) "看判别器的偏好表" else "改判别器的偏好表"
        is ManageOp.ShareList -> "查看共享"
        is ManageOp.Share -> "共享会话"
        is ManageOp.ShareLink -> "生成共享链接"
        is ManageOp.Unshare -> shareStop
        is ManageOp.RiskWatch -> (if (op.on) "打开" else "关闭") + " " + toolName(op.tool) + " 账号的风控检测"
        is ManageOp.RiskIntercept -> if (op.on) "打开启动前检查" else "关闭启动前检查"
        is ManageOp.RiskSafeguard -> if (op.on) "打开触发 SafeGuard 后的提醒" else "关闭触发 SafeGuard 后的提醒"
        is ManageOp.RiskKnob -> "修改" + riskKnobShortLabel(op.key)
        ManageOp.RiskDefault -> "恢复账号风控的默认设置"
        is ManageOp.RiskUnmute -> "恢复换账号提醒"
        is ManageOp.RiskBan -> "标记为已封号"
        is ManageOp.RiskUnbanAccount, is ManageOp.RiskUnbanTomb -> "撤销封号标记"
        is ManageOp.RiskMark -> if (op.item == HostCemetery.MarkItem.Team) "标记是哪个 Team 给的" else cemeteryMarkLabel(op.item)
        is ManageOp.Schedule -> scheduleWhat(op.ask)
    }

/**
 * 电脑做完了（底下的提示）：结果要等电脑放上来的下一轮账号的状态（几秒）。teamAlias：恢复默认别名时选的那个 Team 给的（和 cca 做完说的一样）；
 * text：电脑上的 cca 做完说的那句（一起恢复默认别名：改了几个、这次没改的）
 */
fun Texts.manageDone(op: ManageOp, machine: String, account: String?, teamAlias: AccountTeamAlias? = null, text: String = ""): String {
    val who = "「" + (account ?: "这个账号") + "」"
    val host = "「" + machine + "」"
    return when (op) {
        is ManageOp.Usage -> (if (op.account == null) host else who) + "已刷新用量，稍后更新"
        ManageOp.Cost -> host + "已统计折合金额，稍后更新"
        is ManageOp.Remote ->
            if (op.on) "已打开" + host + "的远程会话：之后在终端里启动的会话可以接入" else "已关闭" + host + "的远程会话：已经开着的会话不受影响"
        // cca 说的那句（折合金额关着时打开了照样不显示）；没说的照这里
        is ManageOp.CostLine -> {
            val said =
                if (op.on) "已打开：之后启动的会话在状态栏里显示本次金额、上下文和额度（自己设置过状态栏的工具不加）" else "已关掉：之后启动的会话的状态栏不再加本次金额、上下文和额度"
            host + (nonEmpty(text) ?: said)
        }
        // cca 说的那句；没说的照这里
        is ManageOp.Inline -> host + "：" + (nonEmpty(text) ?: (if (op.on) "之后在终端里启动的会话也用普通屏幕" else "之后在终端里启动的会话照各工具自己的设置"))
        is ManageOp.Lan -> host + "：" + (nonEmpty(text) ?: (if (op.on) "已打开局域网直连" else "已关闭局域网直连"))
        // cca 说的那句（换了、正在后台重新统计）；没说的照这里
        is ManageOp.CostReview -> host + (nonEmpty(text) ?: ("已改成按 " + op.model + " 的价格折算，重新统计完金额照新的算"))
        is ManageOp.Rename -> {
            val t = ManageOp.trimmed(op.alias)
            if (t.isEmpty()) "已去掉" + who + "的别名" else "已把" + who + "改名为「" + t + "」"
        }
        is ManageOp.TeamAlias ->
            when {
                teamAlias == null -> who + "的别名改回了 Team 给的：登录、资料和端口都不变"
                teamAlias.same -> who + "的别名本来就是「" + teamAlias.name + "」给的，以后跟着它改"
                else -> who + "的别名改回了「" + teamAlias.name + "」给的「" + teamAlias.alias + "」：登录、资料和端口都不变，以后跟着这个 Team 改"
            }
        is ManageOp.TeamAliasAll -> host + "：" + (nonEmpty(text) ?: "账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变")
        // cca 说的那句（已删除、已保留、已移出账号列表、还有命令行会话在运行的会话结束后再移出）；没说的照这里
        is ManageOp.TeamDropped -> {
            val said = when (op.choice) {
                is DroppedChoice.Delete -> "已删除" + who + "：已退出登录，登录凭证和浏览器资料已删除"
                DroppedChoice.Keep -> "已保留" + who + "，以后作为这台电脑自己的账号"
                DroppedChoice.Park -> "已将" + who + "移出账号列表，登录信息仍保留，Team 重新分配时无需再次登录"
            }
            host + "：" + (nonEmpty(text) ?: said)
        }
        is ManageOp.Reorder -> "已调整" + host + "上账号的顺序"
        is ManageOp.Reset -> "已重置" + who + "的额度（用量本来不需要重置时不扣次数），稍后更新"
        is ManageOp.ExitTz ->
            (if (op.on) "已打开" + who + "的时区跟出口：之后打开的浏览器和 App 用出口所在地的时区" else "已关掉" + who + "的时区跟出口：之后打开的浏览器和 App 用电脑的时区") +
                "，开着的要退出后再打开才换"
        is ManageOp.Fingerprint -> who + "的模型检测做完了，结论稍后更新"
        // cca 说的那句（改好了、改回默认了、本来就是）；没说的照这里
        is ManageOp.FpThreshold ->
            host + (nonEmpty(text) ?: ("已改好：" + toolName(op.tool) + " 的回答像要的模型的比例不到 " + op.percent + "% 算疑似降智，已有的结果也照这个说"))
        // cca 说的那句（改好了、改回默认了、本来就是）；没说的照这里
        is ManageOp.SessionLimit -> host + (nonEmpty(text) ?: ("已改好：" + sessionLimitSaid(op.key, op.value, null)))
        // cca 说的那句（由谁评审、对话发给谁，不请评审了，本来就是）；没说的照这里
        // （哪种工具的会话：旧版 cca 只有 Claude Code 的）
        is ManageOp.Reviewer -> {
            val program = cliProduct(op.tool) ?: op.tool
            host + "：" + (nonEmpty(text) ?: (program + (if (op.account == null) " 的会话不请评审了" else " 的会话由" + who + "评审")))
        }
        // cca 说的那句（改成用什么、本来就是）；没说的照这里
        is ManageOp.ReviewerKnob -> host + "：" + (nonEmpty(text) ?: "评审的设置已改好：正在评审的会话从下一次起用它")
        // cca 说的那句（备份好了谁的、多大）；没说的照这里
        is ManageOp.BrowserBackup -> host + "：" + (nonEmpty(text) ?: ("在电脑上备份好了" + who + "的浏览器资料"))
        // cca 说的那句（换成了哪一天的备份）；没说的照这里
        is ManageOp.BrowserRestore -> host + "：" + (nonEmpty(text) ?: (who + "的浏览器资料换成了那一份备份，原来的先自动备份了一份"))
        // cca 说的那句（换成了谁定的）；没说的照这里
        is ManageOp.BrowserConfig ->
            host + "：" + (nonEmpty(text) ?: (who + "的浏览器" + (if (op.team) "改用 Team 定的配置" else "换回了电脑自己原来的配置") + "，下次打开时生效"))
        // cca 说的那句（换成了哪一款、哪一版）；没说的照这里
        is ManageOp.BrowserPick -> host + "：" + (nonEmpty(text) ?: (who + "的浏览器换成了选的机型和系统，下次打开时生效"))
        // cca 说的那句（停在哪一版、下次打开用哪一版）；没说的照这里
        is ManageOp.BrowserKernel ->
            host + "：" + (nonEmpty(text) ?: (who + (if (op.on) "的浏览器跟着自动更新内核" else "的浏览器停在现在这一版内核")))
        // cca 说的那句（谁的、以后怎么同步，一起的是几个账号）；没说的照这里
        is ManageOp.BrowserSync ->
            host + "：" + (nonEmpty(text) ?: ((if (op.account == null) "账号的浏览器" else who + "的浏览器") + (if (op.on) "和云端自动同步" else "不自动同步了")))
        // cca 说的那句（备份好了几个、几个在云端也有了、几个开着的先跳过了）；没说的照这里
        ManageOp.BrowserBackupAll -> host + "：" + (nonEmpty(text) ?: "用过的浏览器都备份好了")
        // cca 说的那句（一个账号的是存上去了、换上了哪台设备的还是云端已经是最新的；一起的是同步好了几个、几个开着的退出以后存、几个关了自动同步）；没说的照这里
        is ManageOp.BrowserSyncNow ->
            host + "：" + (nonEmpty(text) ?: (if (op.account == null) "能同步的浏览器都和云端同步好了" else who + "的浏览器和云端同步好了"))
        // cca 说的那句（换成了哪个、要等路由器下次同步才生效）；没说的照这里
        is ManageOp.RelayUse, is ManageOp.RelayPrefer, is ManageOp.RelaySpeed, is ManageOp.RelayIPs -> host + "：" + (nonEmpty(text) ?: ("已" + manageWhat(op)))
        is ManageOp.RelayTest -> host + "的中转测好了延迟"
        // 看板、偏好表、会话共享回的是数据（RemoteClient.swarm、sharing），不经这里
        is ManageOp.SwarmBoard, is ManageOp.SwarmRoute, is ManageOp.ShareList, is ManageOp.Share, is ManageOp.ShareLink, is ManageOp.Unshare ->
            host + "：" + (nonEmpty(text) ?: ("已" + manageWhat(op)))
        is ManageOp.RiskIntercept ->
            host + "：" + (nonEmpty(text) ?: (if (op.on) "启动前会检查风险，发现问题先问你" else "启动前不再检查风险（已封号的账号和它用过的出口仍然不能用）"))
        is ManageOp.RiskSafeguard ->
            host + "：" + (nonEmpty(text) ?: (if (op.on) "触发 SafeGuard 后会提醒：越频繁，建议停得越久" else "触发 SafeGuard 后不再提醒，次数照样统计"))
        is ManageOp.RiskWatch, is ManageOp.RiskKnob, ManageOp.RiskDefault, is ManageOp.RiskUnmute -> host + "：" + (nonEmpty(text) ?: ("已" + manageWhat(op)))
        is ManageOp.RiskBan -> host + "：" + (nonEmpty(text) ?: ("已把" + who + "标记为封号"))
        is ManageOp.RiskUnbanAccount -> host + "：" + (nonEmpty(text) ?: ("已撤销" + who + "的封号标记"))
        is ManageOp.RiskUnbanTomb -> host + "：" + (nonEmpty(text) ?: ("已撤销封号记录 #" + op.tomb.take(8)))
        is ManageOp.RiskMark -> {
            val said = if (op.value.isEmpty()) "已清掉" + who + "的标记"
            else if (op.item == HostCemetery.MarkItem.Team) "已把" + who + "归到这个 Team" else "已把" + who + "标记为" + cemeteryMarkName(op.item, op.value)
            host + "：" + (nonEmpty(text) ?: said)
        }
        // cca 说的那句（加好了、下一次什么时候，合并进哪个分支了）；没说的照这里
        is ManageOp.Schedule -> host + "：" + (nonEmpty(text) ?: ("已" + scheduleWhat(op.ask)))
    }
}

/** 电脑开始做了、一时没做完（MANAGED 的 pending）：它照样做完，结果在之后的账号状态里 */
fun Texts.managePending(op: ManageOp, machine: String): String =
    // 测出来的延迟只在回话里
    if (op is ManageOp.RelayTest) "「" + machine + "」还没测完延迟，请稍后再试" else "「" + machine + "」正在" + manageWhat(op) + "，完成后会自动更新"

/** 电脑说不做（MANAGED 的 code，server/README.md「启动器」）；cca 自己的原因（像 alias_locked）用电脑写的那句话 */
fun Texts.manageFailure(op: ManageOp, code: String, text: String): String {
    val what = manageWhat(op)
    return when (code) {
        "denied" -> "电脑不允许这台手机远程管理。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许远程管理」（或在终端运行 cca remote allow 手机名称 manage on）"
        "rate" -> "操作太频繁，请稍后再试"
        "running" -> "电脑上还有一项操作没有完成，请稍后再试"
        "no_account" ->
            if (op is ManageOp.TeamDropped) "这个账号已经处理过了（Team 重新分配了它，或者已在电脑上选择过），列表已刷新" else "电脑上已没有这个账号，列表已刷新"
        "changed" -> if (op is ManageOp.TeamAliasAll) "电脑上的账号有变化，列表已刷新，请重新选择" else "电脑上的账号有变化，列表已刷新，请重新调整"
        "unsupported" ->
            when (op) {
                is ManageOp.Reset -> "这个账号不能重置额度（只有 ChatGPT 账号可以）"
                is ManageOp.ExitTz -> "这个账号不能切换时区（第三方 API 账号没有自己的浏览器和 App）"
                is ManageOp.BrowserBackup, is ManageOp.BrowserRestore, is ManageOp.BrowserConfig, is ManageOp.BrowserPick, is ManageOp.BrowserKernel, is ManageOp.BrowserSync,
                is ManageOp.BrowserSyncNow ->
                    "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）"
                is ManageOp.Reviewer -> reviewerUnsupported(op.tool)
                is ManageOp.ReviewerKnob -> reviewerUnsupported(op.tool)
                else -> "这个账号不能" + what
            }
        "alias_no_team" ->
            if (op is ManageOp.TeamAliasAll) "电脑上已没有 Team 给了别名的账号（这台手机看得到的），列表已刷新" else "电脑上这个 Team 已没有给这个账号别名，列表已刷新"
        // 2 小时内检测过、正在检测：电脑上的 cca 说的那句（「11:00 在 mini 上检测过，13:00 以后可以再检测」，和 Mac App 的提示一样）
        "fp_recent", "fp_busy" -> nonEmpty(text) ?: if (code == "fp_busy") "这个账号正在检测" else "这个账号刚检测过"
        // Team 给的账号、那台电脑是成员（只在管理员设备上检测）；连不上 Team 的同步服务器（不知道别的设备是不是正在检测）：cca 说的那句
        "fp_admin", "fp_offline" -> nonEmpty(text) ?: if (code == "fp_admin") "这个账号只在 Team 的管理员设备上检测" else "连不上 Team 的同步服务器：不检测"
        // 账号的 Chrome 开着、正在启动，资料目录是空的：电脑上的 cca 说的那句（和 Mac App 的提示一样）
        "browser_open", "browser_busy", "browser_empty" ->
            nonEmpty(text) ?: when (code) {
                "browser_open" -> "这个账号的 Chrome 还开着：先在电脑上退出它，再" + what
                "browser_busy" -> "这个账号的浏览器正在启动，请稍后再试"
                else -> browserNotUsed
            }
        "browser_none" -> "电脑上已没有这份备份（每个账号只留最新的几份），列表已刷新"
        // 换成了用 Google Chrome 的没有固定的机型、内核由 Google 更新：cca 说的那句
        "browser_config_none" ->
            if (op is ManageOp.BrowserKernel) nonEmpty(text) ?: "这个账号用的是电脑上的 Google Chrome，列表已刷新" else "电脑上已没有能换的配置，列表已刷新"
        "browser_config_bad" -> nonEmpty(text) ?: "电脑上不能换成这个机型和系统，列表已刷新"
        // 存不了云端（没启用独立浏览器、套餐里没有云端备份）；一键备份、全部同步时有的账号没做成（别的做好了），一个账号的没同步成：cca 说的那句
        "browser_no_cloud" -> nonEmpty(text) ?: "存不了云端：启用了独立浏览器、套餐里带云端备份的账号才有自动同步"
        "browser_backup_part" -> nonEmpty(text) ?: "有的账号没备份成，请在电脑上查看"
        "browser_sync_part" ->
            nonEmpty(text) ?: if (op is ManageOp.BrowserSyncNow && op.account != null) "没和云端同步成，请在电脑上查看" else "有的账号没同步成，请在电脑上查看"
        "relay_gone" -> "Team 已没有这个中转，列表已刷新"
        "host_consent" -> what + "需要在电脑上确认，请在电脑上操作"
        "spawn" -> "电脑上没能开始" + what + "。可在电脑上运行 cca remote launcher log 查看原因"
        "bad" -> "电脑无法识别这个请求，请把本 App 和电脑上的 cca 都更新到最新版"
        // 多账号协作的看板、偏好表（启动器自己答的，ops.rs 的 swarm_reply）
        "no_swarm" -> "电脑上没有这次协作了（结束后清理掉了），或者这台手机看不到它的领队"
        "no_entry" -> "看板上没有这一条了"
        "bad_route" -> nonEmpty(text) ?: "电脑上的 cca 认不出这个模型，请把本 App 和电脑上的 cca 都更新到最新版"
        // 会话共享（启动器查过，或者电脑上的 cca 说的：ops.rs 的 share_reply、answer）
        "no_session" -> shareEnded
        "no_share" -> "这个共享已经没有了"
        else -> {
            val t = nonEmpty(text)
            when {
                // 共享没成的：电脑上的 cca 说的原因本身就说全了（「没有共享给「X」：…；「Y」的共享好了」）
                code == "failed" && shareOp(op) -> t ?: (what + "失败，请稍后再试")
                // 模型检测没检测（没登录、端口连不上……）：电脑上的 cca 说的那句（Mac App 的「模型检测没做成」）
                op is ManageOp.Fingerprint && t != null -> "这次没有检测：" + t
                t != null -> what + "失败：" + t
                else -> what + "失败（" + code + "）"
            }
        }
    }
}

/** 会话共享的几样 */
private fun shareOp(op: ManageOp): Boolean = op is ManageOp.ShareList || op is ManageOp.Share || op is ManageOp.ShareLink || op is ManageOp.Unshare

/** 没等到电脑回话：原因码（RemoteFailure 的、连接关掉的那几个词，另有 timeout、bad_ask）→ 一句话。请求发出去以后没等到回话的，电脑可能已经做了 */
fun Texts.manageUnreached(code: String): String =
    when (code) {
        "no_session", "nohost" -> "电脑暂时收不到请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        "timeout", "lost" -> "电脑没有响应。操作可能已经完成，请稍后刷新查看"
        "bad_ask" -> "这个请求无法发送：别名最多 " + ManageOp.aliasMax + " 个字、不能有换行、不能以「-」开头"
        "cancelled" -> "已取消等待"
        "refused" -> "电脑不允许这台手机远程管理"
        "pin", "unreachable", "denied", "unknown_device", "no_key", "rate", "busy", "clock" -> listFailure(code)
        else -> closed(code)
    }

/** 账号页「时区跟出口」开关下面那一句（Mac App 账号页的同一个开关） */
val Texts.exitTzNote: String
    get() = "开着时这个账号的浏览器和 App 用出口所在地的时区，网页里的时间和出口 IP 对得上；终端里的会话不变。改了以后，开着的要退出后再打开才换。"

// ---- 浏览器（Mac App 账号页的「浏览器」一节：说法和 Mac 的 Texts.browser… 一样；安装、给账号启用，换一台 Mac 的导出、导入只在电脑上做）

val Texts.browserTitle: String get() = "浏览器"
val Texts.browserNotUsed: String get() = "这个账号的浏览器还没打开过，没有要备份的"
val Texts.browserBackingUp: String get() = "正在备份…"
val Texts.browserRestoring: String get() = "正在恢复…"
val Texts.browserSwitching: String get() = "正在换配置…"
val Texts.browserSavingAll: String get() = "正在备份并同步…"
val Texts.browserSyncingAll: String get() = "正在同步…"
val Texts.browserSyncing: String get() = "正在和云端同步…"

/** 「更多」里的「备份」只存在电脑上，和云端来回的是「立即同步」（每台电脑都有；Mac 的 browserBackupTitle、browserBackupHelp、browserSyncOneTitle） */
val Texts.browserBackupTitle: String get() = "在电脑上备份"
val Texts.browserBackupNote: String get() = "只存在电脑上，云端没有这一份"
val Texts.browserSyncOneTitle: String get() = "立即同步"

/** 还没准备好时那一行的标题：差哪一步（账号的 browser 的 need；Mac 的 browserStep；service 只有 cca 4.1.0 的几个测试版有）；怎么做在下面那一句 */
fun Texts.browserNeed(step: String): String =
    when (step) {
        "service" -> "浏览器服务还没激活"
        "kernel" -> "专属的浏览器还没安装"
        "slot" -> "还没给这个账号启用"
        else -> "专属的浏览器还没准备好"
    }

val Texts.browserNeedNote: String
    get() = "在电脑上的 cca App 里打开这个账号，按「浏览器」一节里的按钮一步步做完（或在终端运行 cca browser setup）"

/**
 * 网站看到的是什么样的电脑：「MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.4」（Mac 的 browserComputer；macOS 的版本 cca 4.1.1 起才给）；用电脑自己的真实硬件的
 * 只写「真实硬件」，不看电脑放上来的那几个字（旧版 cca 的带着芯片和系统，4.1.16 的写着「过验证」）；没启用独立浏览器的是「Google Chrome」；旧版 cca 只给芯片，还没打开过的说什么时候定
 */
fun Texts.browserComputer(b: AccountBrowser): String = if (b.real) browserPickHost else b.hardware ?: b.chip ?: "第一次打开时定下来"

/** 标题下面那句：它是什么，和 Team 给这个账号定的一样不一样（Mac 的 browserComputerNote）；team：这个账号是哪个 Team 给的 */
fun Texts.browserComputerNote(b: AccountBrowser, team: String?): String {
    if (b.chrome) return "用这个账号自己的资料和出口打开"
    val who = team?.let { "「" + it + "」" } ?: "Team "
    val seen = if (b.real) "网站看到的就是这台电脑" else "网站看到的电脑"
    val theirs = b.teamHardware?.let { "（" + it + "）" } ?: ""
    return when (b.config) {
        "synced" -> seen + "，和" + who + "定的一致"
        "pending" -> who + "换了新的一版" + theirs + "，下次打开时换上"
        "differs" -> seen + "，和" + who + "定的不一样" + theirs
        "first" -> if (b.real) "第一次打开时用这台电脑自己的硬件（" + who + "定的）" else who + "定的，第一次打开时用这一份"
        else -> if (b.real) seen + "，和它上面的 Chrome 一样" else "网站看到的电脑：定下来以后一直是这一台"
    }
}

/** 「更多」里指定机型和系统的那一项、那一页的标题和两个选择 */
val Texts.browserPick: String get() = "机型和系统…"
val Texts.browserPickTitle: String get() = "机型和系统"
val Texts.browserPickModel: String get() = "机型"
val Texts.browserPickSystem: String get() = "系统"

/** 「机型」的第一项：用电脑自己的真实硬件（HostMacs.HOST_ID，过验证；系统就是那台的，不另外选） */
val Texts.browserPickHost: String get() = "真实硬件"

/**
 * 那一页下面的说明：换了会怎样（和电脑上的 cca 问的时候说的一样）、改的是哪几台的；team：这个账号是哪个 Team 给的；host：那台电脑的真实硬件
 * （HostMacs.host：能选它时先说它）
 */
fun Texts.browserPickNote(p: AccountBrowser.Pick, machine: String, team: String?, host: String? = null): String =
    (host?.let { "默认用每台电脑自己的真实硬件（「" + machine + "」的是 " + it + "），网站看到的和那台电脑上的 Chrome 一样，最少被要求做人机验证；也能指定一款 Mac，" } ?: "") +
        "网站看到的就是这样一台电脑。换了机型，网站会当成换了一台电脑，可能要重新验证登录；只换系统，看着像是升级了系统。Cookie、书签这些不动。\n" +
        (if (p.team) "这是" + (team?.let { "「" + it + "」" } ?: "Team ") + "给它定的：拿到这个账号的电脑下次打开它的浏览器时都换上。" else "只换「" + machine + "」上的。") +
        "点「完成」后电脑先问一遍。"

/** 「更多」里的「自动更新内核」，下面一行说现在用哪一版（停着的说电脑上已经有更新的一版） */
val Texts.browserKernelAuto: String get() = "自动更新内核"

fun Texts.browserKernelNow(k: AccountBrowser.Kernel): String =
    if (k.auto) "现在用 " + k.version else "停在 " + k.version + (k.newer?.let { "，电脑上已经有 " + it } ?: "")

/** 「上次备份：昨天 18:40，在电脑上」：电脑上的、云端的里面最近的一次（Mac 的 browserBackedUp）；都没有是 null（那一行不放） */
fun Texts.browserBackedUp(b: AccountBrowser, now: Double): String? {
    val at = listOfNotNull(b.backups.firstOrNull()?.atEpoch, b.cloudEpoch).maxOrNull() ?: return null
    return "上次备份：" + pastTime(at, now) + (if (at == b.cloudEpoch) "，在云端" else "，在电脑上")
}

/** 和云端自动同步（账号的 browser 的 sync）的开关、它的说明，菜单里那一项下面的一行 */
val Texts.browserSyncTitle: String get() = "自动同步到云端"
val Texts.browserSyncHelp: String get() = "退出浏览器后自动存到云端，打开前换上别的设备存的新一份；还没登录过的账号，一开始就用云端的。两台设备同时用过时，以建 Team 的设备为准。"
val Texts.browserSyncShort: String get() = "退出后存上去，打开前换上别的设备存的"

/** 「上次备份」下面那句：自动同步现在怎么样（Mac 的 browserSyncNote；为什么没存上是电脑上的 cca 写好的，原样显示）；存不了云端的（没有 sync）是 null */
fun Texts.browserSyncNote(b: AccountBrowser): String? {
    val s = b.sync ?: return null
    if (!s.on) return "自动同步关着"
    return s.why?.let { "上次没存：" + it } ?: "自动同步开着"
}

/** 一台电脑上所有账号的浏览器那一页（Mac App「共享与同步」页的「浏览器」）：打开它的那一行（「共享与同步」页那台电脑里的、账号页菜单里的） */
val Texts.browsersTitle: String get() = "所有账号的浏览器"
val Texts.browsersEntry: String get() = "机型、系统和云端同步"

/**
 * 那一页一行里的小字（Mac 的 browsersNote）：Team 换了新的一版、还没换上的先说一句（那一行写的还是网站现在看到的那一台）；上次备份；
 * 自动同步有话要说的接在后面（开着、关着看旁边的开关）。team：这个账号是哪个 Team 给的
 */
fun Texts.browsersNote(b: AccountBrowser, team: String?, now: Double): String {
    val change = if (b.config == "pending") browserComputerNote(b, team) else null
    val last = browserBackedUp(b, now)
    val rest = if (b.used || last != null) {
        listOf(last ?: "还没备份过", if (b.sync?.on == true && b.sync?.why != null) browserSyncNote(b) else null)
    } else {
        listOf("还没用过")
    }
    return (listOf(change) + rest).filterNotNull().joinToString("。")
}

/** 那一页标题下面的一句、「自动同步」那张卡片的说明（有几个单独关着的、一个能存到云端的都没有的另说；Mac 的 browsersSummary、browsersSyncAbout） */
fun Texts.browsersSummary(accounts: Int, machine: String): String = "「" + machine + "」上 " + accounts + " 个账号的浏览器：网站看到的是什么样的电脑、上次备份和同步。"

fun Texts.browsersSyncAbout(on: Int, all: Int): String =
    if (all == 0) "还没有能存到云端的账号：启用了独立浏览器、套餐里带云端备份的才有。别的账号只在电脑上备份。"
    else browserSyncHelp + (if (on in 1 until all) "现在 " + all + " 个账号里有 " + (all - on) + " 个关着。" else "")

/** 主按钮（旧版的电脑）：一个能存到云端的都没有时只是备份（Mac 的 browsersSave）；读屏说它做什么 */
fun Texts.browsersSave(cloud: Boolean): String = if (cloud) "全部备份并同步" else "全部备份"
fun Texts.browsersSaveHint(cloud: Boolean): String =
    "用过浏览器的账号都在电脑上备份一份" + (if (cloud) "，开着自动同步的再和云端同步" else "") + "。浏览器开着的先跳过"

/** 两个按钮（电脑是 cca 4.1.2 起，Mac 的 browsersSyncNow、browsersBackupHelp）：「全部同步」每台设备都有；「全部备份」只备份电脑管的账号，Team 给的由建 Team 的设备备份 */
val Texts.browsersSyncNow: String get() = "全部同步"
val Texts.browsersSyncNowHint: String
    get() = "存得了云端的账号现在就和云端同步一遍：先换上别的设备存的新一份，再把电脑上的存上去。浏览器开着的退出以后自动存上去"

fun Texts.browsersBackupHint(cloud: Boolean): String =
    "电脑管的账号都在电脑上备份一份" + (if (cloud) "，有云端备份的也在云端单独留一份" else "") + "。Team 给的账号由建 Team 的设备备份，别的设备只同步。浏览器开着的先跳过"

/** 为什么备份的（和 cca 的说法一样：电脑上的 cca 恢复前问的那一句里也是它） */
fun Texts.browserBackupWhy(auto: String?): String =
    when (auto) {
        null -> "手动备份"
        "restore" -> "恢复前自动备份"
        "import" -> "导入前自动备份"
        "pull" -> "从云端恢复前自动备份"
        "migrate" -> "换浏览器前自动备份"
        else -> "自动备份"
    }

/** 菜单「恢复到」里的一份：什么时候的 · 为什么备份的 · 多大（「昨天 18:40 · 手动备份 · 991 KB」；Mac 的 browserBackupItem） */
fun Texts.browserBackupItem(b: AccountBrowser.Backup, now: Double): String =
    listOf(pastTime(b.atEpoch, now), browserBackupWhy(b.auto), browserSize(b.size)).joinToString(" · ")

/** 大小（和 cca 的 size_text、Mac 的 browserSize 一样：1000 进位，KB 取整、MB / GB 一位小数；照 C 的 printf 取舍：fixed） */
fun Texts.browserSize(bytes: Long): String {
    val n = maxOf(bytes, 0L).toDouble()
    return when {
        n >= 1e9 -> fixed(n / 1e9, 1) + " GB"
        n >= 1e6 -> fixed(n / 1e6, 1) + " MB"
        n >= 1e3 -> fixed(n / 1e3, 0) + " KB"
        else -> fixed(n, 0) + " B"
    }
}

/** 账号页「Team 不再分配」那一块（账号的 dropped，cca 3.9.6 起；Mac App 页顶的提示条）的标题 */
fun Texts.droppedTitle(d: AccountDropped): String = (d.name?.let { "「" + it + "」" } ?: "Team ") + "不再分配这个账号"

/** 同上，标题下面的说明：删除和电脑上的 cca rm 一样（Mac App 提示条的那句）；电脑上的 cca 还不能删除（canDelete 是 false）时说移出账号列表 */
fun Texts.droppedNote(d: AccountDropped): String {
    val keep = "保留则作为这台电脑自己的账号继续使用，以后不再询问。"
    if (!d.canDelete) {
        return "它原本就在这台电脑上，所以还留在账号列表中。移出账号列表后登录信息仍保留，Team 重新分配时无需再次登录；" + keep + "电脑上的 cca 更新后可以直接删除。"
    }
    return "它原本就在这台电脑上，所以还留在账号列表中。删除会退出登录，删掉它的登录凭证和浏览器资料（共享的会话和记忆不受影响）；" + keep
}

/** 一起恢复默认别名之前问优先用哪个 Team 的（和电脑上的 cca 问的一样：alias.team_all） */
val Texts.aliasTeamsTitle: String get() = "优先用哪个 Team 给的别名？"

fun Texts.aliasTeamsMessage(count: Int, who: String): String =
    "有 " + count + " 个账号（" + who + "）在几个 Team 里都有别名。选的那个 Team 给的优先，以后跟着它改；它没给别名的账号照原来的。"

/** 一个 Team 那一项：名字和给了其中几个 */
fun Texts.aliasTeamOption(t: AliasResetTeam): String = t.name + "（给了其中 " + t.count + " 个别名）"

/** 设置里「已配对的电脑」下面那一句：怎么让手机管理电脑 */
val Texts.manageHint: String
    get() = "电脑上的 cca App「远程会话」页为这台手机打开「允许远程管理」后，可以在手机上让电脑刷新用量、统计折合金额、改别名和顺序、恢复默认别名、删除或保留 Team 不再分配的账号、重置额度、开关远程会话和状态栏里的本次金额、改会话限制、换评审账号、换代理中转、安排定时任务（或在电脑的终端运行 cca remote allow 手机名称 manage on）。"

// ---- 代理中转（账号的状态里的 relay；说法照 iPhone 的 Texts，iPhone 照 Mac App 的分流页）

val Texts.relayTitle: String get() = "代理中转"
val Texts.relayCaption: String
    get() = "电脑直接连不上的节点，先连到中转，再从中转连到节点。网站看到的出口还是账号自己的节点；换中转马上生效，开着的会话不会断。"
val Texts.relayDirectChoice: String get() = "网络直连（不经中转）"

/** 没让这台手机远程管理的电脑：在哪儿换 */
val Texts.relayOnComputer: String get() = "换中转、测速请在电脑上的 cca App 的「节点分流」页操作（或在终端运行 cca relay）。"

fun Texts.relayPlace(p: HostRelay.Place): String = if (p == HostRelay.Place.Router) "路由器" else "内置代理"

/** 选单里的一项：走 Cloudflare 的注一句 */
fun Texts.relayChoice(h: HostRelay.Hop): String = "经 " + h.name + (if (h.cf) "（Cloudflare）" else "")

/** 哪些节点要经中转 */
fun Texts.relayLabel(r: HostRelay): String = relayNodes(r.nodes, r.count, "怎么连")

/** 说几个节点，后面接着 rest：名字给全了的都写，多的写前两个和一共几个 */
private fun relayNodes(names: List<String>, count: Int, rest: String): String =
    when {
        names.isEmpty() -> (if (count > 0) "$count 个节点" else "节点") + rest
        count <= names.size -> names.joinToString("、") + " " + rest
        else -> names.take(2).joinToString("、") + " 等 " + count + " 个节点" + rest
    }

/** 在几个 Team 里都要经中转连、现在经别的 Team 的中转连的节点（一个节点只能经一个 Team 的） */
fun Texts.relayAway(r: HostRelay): String =
    relayNodes(r.away, r.awayCount, "在几个 Team 里都要经中转连，现在经" + (r.awayBy?.let { "「$it」" } ?: "别的 Team ") + "的中转连")

val Texts.relayPreferThis: String get() = "优先用这个 Team 的中转"
val Texts.relayPreferHelp: String get() = "这几个节点改成经这个 Team 的中转连"

/** 一个走 Cloudflare 的中转连哪些优选 IP、什么时候定的 */
fun Texts.relayIPs(h: HostRelay.Hop, now: Double): String {
    if (h.ips == 0) return h.name + " 没有优选 IP，连的是它自己的域名"
    return h.name + " 的优选 IP：" + h.ips + " 个，" + (h.at?.let { agoPhrase(now - it) } ?: "") + (if (h.tested) "测的" else "自己填的")
}

fun Texts.relayIPsTitle(h: HostRelay.Hop): String = h.name + " 的优选 IP"

/** 自己填优选 IP 时的说明（手机上没有现在的地址） */
fun Texts.relayIPsMessage(h: HostRelay.Hop): String = "IP 地址，几个用空格或逗号隔开，先用前面的。" + (if (h.ips > 0) "保存后换掉现在的 " + h.ips + " 个。" else "")

val Texts.relayIPsBad: String get() = "没有修改：只能填 IP 地址，最多 " + HostRelay.ipsMax + " 个"
val Texts.relaySpeedHelp: String get() = "从几百个 Cloudflare 地址里挑最快的几个，约半分钟，最多 90 MB 流量"
val Texts.relaySpeeding: String get() = "正在测速，约半分钟…"
val Texts.relayTestHelp: String get() = "经每个中转连一次海外，再经现在的中转连一次账号的节点"

/** 「测延迟」的结果：cca 说的那句里中转的、节点的各一行 */
fun Texts.relayDelays(text: String): List<String> = text.split("；").filter { it.isNotEmpty() }

/** 换过的还没写到路由器上（要重载路由器上的 Clash 才生效：不从手机上点） */
val Texts.relayWaiting: String get() = "有修改还没写到路由器上，在电脑上同步路由器以后生效"
