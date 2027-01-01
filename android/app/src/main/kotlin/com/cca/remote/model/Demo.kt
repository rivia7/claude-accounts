package com.cca.remote.model

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.BoardEntry
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostMacs
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostRiskSettings
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchProjects
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchSwarm
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.LauncherInfo
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.Note
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.PeerShare
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.Review
import com.cca.remote.kit.ReviewDecision
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.SessionSharing
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.ShareMember
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SharedLink
import com.cca.remote.kit.SwarmBoard
import com.cca.remote.kit.SwarmReply
import com.cca.remote.kit.SwarmRoute
import com.cca.remote.kit.SwarmRouteChange
import com.cca.remote.kit.SwarmRouteChoice
import com.cca.remote.kit.SwarmRouteKind
import com.cca.remote.kit.SwarmTag
import com.cca.remote.kit.SwarmTurn
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.clean
import com.cca.remote.kit.hex
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.random
import com.cca.remote.ui.Texts
import com.cca.remote.ui.browserBackupWhy
import com.cca.remote.ui.browserSize
import com.cca.remote.ui.cemeteryMarkName
import com.cca.remote.ui.relayPlace
import com.cca.remote.ui.reviewerKnobs
import com.cca.remote.ui.riskKnobLabel
import com.cca.remote.ui.sessionLimitSaid
import com.cca.remote.ui.shareAccess
import com.cca.remote.ui.shareLife
import com.cca.remote.ui.toolName
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.net.URLEncoder

/**
 * 演示模式（ios/App/Model/Demo.swift 的 DemoBackend）：两台模拟的电脑、四个会话（一个只看、一个无响应、一个不在线），别人共享来的一个会话，配对照样走一遍
 * （配上的是假的），不联网、不碰密钥库；接入是演示的终端（DemoLink）。账号的状态照 iPhone 的演示数据（DemoAccounts），启动器照 DemoLaunch：
 * 工作室的 Mac mini 让这台手机远程启动、远程管理，MacBook Air 的启动器不在线。main 是界面的线程（演示的终端在它上面一段一段地放输出）
 */
class DemoBackend(main: CoroutineDispatcher) : Backend {
    private val started = nowEpoch()
    private val all = ArrayList<Peer>()
    private val scope = CoroutineScope(SupervisorJob() + main)

    /** 点了「结束会话」结束了的：不再列 */
    private val ended = HashSet<String>()

    /** 远程管理改过的 */
    private val tweaks = DemoTweaks()

    /** 在列表里给会话起的别名（会话编号 → 别名，空的是去掉了）：列出来的会话照它 */
    private val aliases = HashMap<String, String>()

    /** 在终端里定过评审的意见交不交的会话：不再列它等着的意见 */
    private val reviewed = HashSet<String>()

    /** 工作室的 Mac mini 上的定时任务 */
    private val schedule = DemoSchedule(started)

    /** 别人只共享给这台手机看的会话（一个会话一项）；这台手机请电脑共享出去的（会话编号 → 现在给了谁） */
    private val incoming = ArrayList<Peer>()
    private val given = HashMap<String, List<SessionShare>>()

    /** 「新建会话」起的（哪台电脑、会话、开场白）：和写好的那几个一起列 */
    private val launched = ArrayList<Launched>()

    private class Launched(val pid: String, val session: RemoteSession, val line: String?)

    init {
        val server = ServerRef.of("https://demo.example.com", emptyList()) ?: error("演示的服务器地址")
        val now = nowEpoch()
        all += Peer("a1".repeat(16), "SHA256:demo-studio", "工作室的 Mac mini", now - 86400 * 9, server, "示例 Team")
        all += Peer("b2".repeat(16), "SHA256:demo-laptop", "MacBook Air", now - 86400 * 2, server, "示例 Team")
        incoming += DemoShares.incoming(server, now)
        given[DemoShares.sid] = listOf(DemoShares.first(now))
    }

    override val isDemo: Boolean get() = true

    override var deviceName: String = ""

    @Synchronized
    override fun peers(): List<Peer> = all.toList()

    @Synchronized
    override fun shares(): List<Peer> {
        val now = nowEpoch()
        return incoming.filter { p -> (p.share?.until ?: 0.0) > now }
    }

    override fun list(): List<PeerListing> {
        Thread.sleep(350)
        val t = started
        return peers().map { p ->
            val sessions =
                when (p.pid.take(2)) {
                    "a1" -> listOf(
                        // 照模板远程启动的（这台手机结束得了）
                        RemoteSession(
                            "1".repeat(32),
                            SessionInfo(p.name, "claude", "工作", "~/srv/api", t - 2 * 3600 - 640, false, aid(1), canEnd = true, topic = "看部署脚本为什么失败", alias = "部署排查"),
                            online = true,
                            viewers = 0,
                        ),
                        RemoteSession(
                            "2".repeat(32),
                            SessionInfo(p.name, "codex", "个人", "~/notes", t - 25 * 60, true, aid(2), topic = "整理这周的读书笔记"),
                            online = true,
                            viewers = 1,
                        ),
                        // Codex 的会话，请了 Claude 的「工作」评审（DemoTweaks.reviewer）：评审有 2 条意见等着定交不交给 ChatGPT（列表里一行字，终端上面
                        // 「交给 ChatGPT」「不交」；定了以后就没有了）
                        RemoteSession(
                            DemoReview.SID,
                            SessionInfo(
                                p.name, "codex", "个人", "~/srv/billing", t - 70 * 60, false, aid(2), canEnd = true, topic = "账单导出改成按月分文件",
                                review = DemoReview.waiting,
                            ),
                            online = true,
                            viewers = 0,
                        ),
                        // 电脑连着服务器，这个会话的宿主却没有回应（终端里被挂起了）：「无响应」，接不上
                        RemoteSession(
                            "5".repeat(32),
                            SessionInfo(p.name, "claude", "备用", "~/Projects/docs", t - 50 * 60, false, aid(3)),
                            online = true,
                            viewers = 0,
                            busy = true,
                        ),
                        // 一次多账号协作（终端里 cca swarm 开的）：Claude 的领队，ChatGPT、Gemini 的两个队员（一个做完了，一个在等你确认），
                        // 队员在仓库里各自的 worktree 里；这台电脑让这台手机管理它，领队那一行看得了看板（DemoSwarm.entries）
                        RemoteSession(
                            DemoSwarm.lead,
                            SessionInfo(
                                p.name, "claude", "工作", "~/Projects/site", t - 40 * 60, false, aid(1), canEnd = true, topic = "把登录页改成新的设计",
                                swarm = SwarmTag.of(DemoSwarm.ID, false, board = DemoSwarm.entries(t).size.toLong()),
                            ),
                            online = true,
                            viewers = 0,
                        ),
                        RemoteSession(
                            DemoSwarm.workers[0],
                            SessionInfo(
                                p.name, "codex", "个人", "~/Projects/site/.cca-swarm/5a1c2e3f-api", t - 32 * 60, false, aid(2), canEnd = true,
                                topic = "登录接口加上「记住我」", swarm = SwarmTag.of(DemoSwarm.ID, true, "api"),
                                turn = SwarmTurn(SwarmTurn.State.Done, t - 3 * 60),
                            ),
                            online = true,
                            viewers = 0,
                        ),
                        RemoteSession(
                            DemoSwarm.workers[1],
                            SessionInfo(
                                p.name, "agy", "Gemini", "~/Projects/site/.cca-swarm/5a1c2e3f-copy", t - 31 * 60, false, canEnd = true,
                                topic = "照新设计改登录页的文案", swarm = SwarmTag.of(DemoSwarm.ID, true, "copy"),
                                turn = SwarmTurn(SwarmTurn.State.Ask, t - 60),
                            ),
                            online = true,
                            viewers = 0,
                        ),
                    )
                    "b2" -> listOf(
                        RemoteSession(
                            "3".repeat(32),
                            SessionInfo(p.name, "claude", "账号 2", "~/Projects/site", t - 86400 - 3600, false, aid(4), topic = "修复登录超时"),
                            online = false,
                            viewers = 0,
                        ),
                    )
                    else -> emptyList()
                }
            val status = statusOf(p)
            val listed = synchronized(this) {
                takeScheduled(p, status)
                (sessions + launched.filter { it.pid == p.pid }.map { it.session }).filter { it.sid !in ended }.map { dressed(it) }
            }
            PeerListing(p, gone = false, sessions = listed, failure = null, status = status, statusServed = true, launcher = DemoLaunch.launcher(p, status?.let { DemoLaunch.reviews(it) }))
        } + shares().map { PeerListing(it, gone = false, sessions = DemoShares.sessions(it, t), failure = null) }
    }

    override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer {
        progress(PairStep.Deriving)
        Thread.sleep(600)
        progress(PairStep.Asking)
        Thread.sleep(500)
        progress(PairStep.Confirming)
        Thread.sleep(400)
        // 共享的链接：多出一个只能看的会话，1 小时后就没有了
        val now = nowEpoch()
        val share = if (invite.share) PeerShare(random(16).hex, now + 3600) else null
        val p = Peer(random(16).hex, "SHA256:demo", Texts.nonEmpty(invite.machine) ?: "演示的电脑", now, invite.server, invite.team, share)
        synchronized(this) { (if (share == null) all else incoming).add(p) }
        return p
    }

    @Synchronized
    override fun unpair(peer: Peer): Boolean {
        all.removeAll { it.pid == peer.pid }
        incoming.removeAll { it.pid == peer.pid }
        return true
    }

    override fun fingerprint(server: ServerRef): String = "SHA256:demo"

    /**
     * 列出来的会话换上在列表里改过的别名、现在共享给了几个；能操作的都改得了名、共享得了、贴得了图片（演示的终端里贴了只显示一行字）；评审的意见在终端里
     * 定过了的不再列（只剩谁在评）。调用时已经锁着
     */
    private fun dressed(s: RemoteSession): RemoteSession {
        val i = s.info
        val info = SessionInfo(
            i.machine, i.tool, i.name, i.cwd, i.since, i.viewOnly, i.aid, canEnd = i.canEnd, topic = i.topic, alias = aliases[s.sid] ?: i.alias,
            canRename = true, canImage = true, swarm = i.swarm, turn = i.turn, review = if (s.sid in reviewed) DemoReview.decided(i.review) else i.review,
            canShare = true, shared = current(s.sid, nowEpoch()).size.toLong(),
        )
        return RemoteSession(s.sid, info, online = s.online, viewers = s.viewers, busy = s.busy)
    }

    /** 起别名：和宿主一样清理（空白并成一个、去掉控制字符、最多 40 个字），一下就改好 */
    override fun rename(peer: Peer, session: RemoteSession, alias: String): RenameResult {
        Thread.sleep(500)
        if (!session.attachable) return RenameResult.Failed(RemoteFailure("nohost"))
        val now = clean(alias.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" "), SessionInfo.aliasMax)
        synchronized(this) { aliases[session.sid] = now }
        return RenameResult.Done(now)
    }

    override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink {
        val sid = session.sid
        val mine = synchronized(this) { launched.firstOrNull { it.session.sid == sid } }
        val lead = session.info.swarm?.worker == false
        return DemoLink(session, readOnly || session.info.viewOnly, scope, launched = mine != null, opening = mine?.line).also { l ->
            l.ended = {
                synchronized(this) {
                    ended += sid
                    schedule.end(sid, nowEpoch())
                    // 结束领队就是结束整个协作：队员一起结束（和电脑上的 cca 一样）
                    if (lead) ended += DemoSwarm.workers
                }
            }
            l.decided = { synchronized(this) { reviewed += sid } }
            // 定过了的不再说等着的（重新接入也一样），还说谁在评
            if (synchronized(this) { sid in reviewed }) l.review = DemoReview.decided(l.review)
        }
    }

    override fun launch(
        peer: Peer,
        launcher: HostLauncher,
        template: LaunchTemplate,
        account: LaunchAccount?,
        dir: String?,
        cols: Int,
        rows: Int,
        line: String?,
        review: Boolean,
        grant: String?,
    ): LaunchResult {
        Thread.sleep(900)
        if (!launcher.usable) return LaunchResult.Failed(RemoteFailure("nohost"))
        val pickedId = account?.id ?: statusOf(peer)?.accounts?.firstOrNull { it.aid.isNotEmpty() && it.aid == template.aid }?.id
        if (pickedId != null && synchronized(this) { pickedId in tweaks.riskBanned }) {
            return LaunchResult.Refused("risk_blocked", "没有启动：这个账号已标记为封号，继续用会牵连其他账号。已经解封的话，先撤销标记")
        }
        val sid = random(16).hex
        // 带着「协作」的模板：起的会话是领队（还没有队员）。打开了并行评审的：说谁在评（终端的菜单里有「评审从头开始」）
        val by = if (review) launcher.info.reviewerFor(template) else null
        val info = SessionInfo(
            peer.name, template.tool, account?.name ?: template.account, dir ?: template.dir, nowEpoch(), false, account?.aid ?: template.aid, canEnd = true,
            swarm = if (template.swarm == null) null else SwarmTag.of(sid.take(16), false),
            review = by?.let { Review(Texts.toolName(template.tool), 0, emptyList(), Texts.toolName(it)) },
        )
        synchronized(this) { launched += Launched(peer.pid, RemoteSession(sid, info, online = true, viewers = 0), line) }
        return LaunchResult.Launched(sid)
    }

    /** 起会话时能选的项目：工作室的 Mac mini 上的两个授权目录 */
    override fun projects(peer: Peer, launcher: HostLauncher): ProjectsResult {
        Thread.sleep(700)
        return if (launcher.usable) ProjectsResult.Listed(DemoLaunch.projects) else ProjectsResult.Failed(RemoteFailure("nohost"))
    }

    /** 续接以前的会话（只有工作室的 Mac mini 能，另一台的 cca 旧）：导图里那个还开着的 Codex 会话说还开着，没记下文件夹的说不行，别的照样起来 */
    override fun resume(
        peer: Peer,
        launcher: HostLauncher,
        session: String,
        account: String?,
        cols: Int,
        rows: Int,
        review: Boolean,
        grant: String?,
    ): LaunchResult {
        Thread.sleep(900)
        if (!launcher.usable) return LaunchResult.Failed(RemoteFailure("nohost"))
        val host = statusOf(peer) ?: return LaunchResult.Refused("no_record", "")
        if (session == DemoAccounts.past(9)) return LaunchResult.Refused("running", "这个会话还开着：先关掉那一边的，再续接")
        // 「会话与评审」里列的，或者定时任务的一次运行
        val old = host.cost?.sessions?.firstOrNull { it.resume?.id == session }?.let { DemoSchedule.Past(it.tool, it.resume?.account, it.dir, it.topic) }
            ?: synchronized(this) { schedule.past(session) } ?: return LaunchResult.Refused("no_record", "")
        val id = account ?: old.account
        val who = host.accounts.firstOrNull { it.id == id } ?: return LaunchResult.Refused("need_account", "")
        if (who.dropped != null) return LaunchResult.Refused("dropped", "")
        val dir = old.dir ?: return LaunchResult.Refused("no_dir", "没有记下这个会话原来在哪个文件夹：只能在电脑的终端里续接（cca resume）")
        if (synchronized(this) { who.id in tweaks.riskBanned }) {
            return LaunchResult.Refused("risk_blocked", "没有启动：这个账号已标记为封号，继续用会牵连其他账号。已经解封的话，先撤销标记")
        }
        val sid = random(16).hex
        val by = if (review) launcher.info.reviews?.get(old.tool) else null
        val info = SessionInfo(
            peer.name, old.tool, who.name, dir, nowEpoch(), false, who.aid, canEnd = true, topic = old.topic ?: "",
            review = by?.let { Review(Texts.toolName(old.tool), 0, emptyList(), Texts.toolName(it)) },
        )
        synchronized(this) { launched += Launched(peer.pid, RemoteSession(sid, info, online = true, viewers = 0), null) }
        return LaunchResult.Launched(sid)
    }

    /**
     * 远程管理：工作室的 Mac mini 让这台手机管理它（MacBook Air 没让：看不到这几样操作）。查用量、统计一下就“做完了”；改别名、恢复默认别名
     * （改成那个 Team 给的）、排序、远程会话和状态栏里的本次金额的开关、模型检测的阈值、代理中转照着改；重置额度、一起恢复默认别名、删除 Team 不再分配的
     * 账号、恢复浏览器资料、换浏览器的配置先问一句（和真的 cca 问的一样），同意了才做；备份浏览器资料照做（新的一份排在最前）；检测模型先回「开始做了」，
     * 排一会儿队（前面有在检测的话）、过一会儿换上新的结论
     */
    override fun manage(peer: Peer, launcher: HostLauncher, op: ManageOp): ManageResult {
        Thread.sleep(800)
        if (!launcher.usable) return ManageResult.Failed(RemoteFailure("nohost"))
        if (!launcher.info.canManage) return ManageResult.Refused("denied", "")
        if (op.payload == null) return ManageResult.Failed(RemoteFailure("bad_ask"))
        // 测速、测延迟和真的一样要等几秒（不占着锁）
        when (op) {
            is ManageOp.RelaySpeed -> Thread.sleep(3_000)
            is ManageOp.RelayTest -> Thread.sleep(2_000)
            else -> {}
        }
        synchronized(this) {
            when (op) {
                is ManageOp.Usage, ManageOp.Cost -> {}
                is ManageOp.RelayUse, is ManageOp.RelayPrefer, is ManageOp.RelaySpeed, is ManageOp.RelayIPs, is ManageOp.RelayTest ->
                    return relay(peer, op)
                is ManageOp.Remote -> tweaks.remote[peer.pid] = op.on
                is ManageOp.Inline -> tweaks.inline[peer.pid] = op.on
                is ManageOp.Lan -> tweaks.lan[peer.pid] = op.on
                is ManageOp.CostLine -> tweaks.costLine[peer.pid] = op.on
                is ManageOp.CostReview -> tweaks.costReview[peer.pid] = op.model
                is ManageOp.FpThreshold -> {
                    // 和真的 cca 一样说一句（改回默认的 60% 说「已改回默认」，本来就是的只说一句）
                    val key = peer.pid + "|" + op.tool
                    val before = tweaks.fpThreshold[key] ?: 60
                    val tool = Texts.toolName(op.tool)
                    if (before == op.percent) return ManageResult.Done(tool + " 的阈值本来就是 " + op.percent + "%")
                    if (op.percent == 60) tweaks.fpThreshold.remove(key) else tweaks.fpThreshold[key] = op.percent
                    return ManageResult.Done(
                        (if (op.percent == 60) "已改回默认" else "已改好") + "：" + tool + " 的回答像要的模型的比例不到 " + op.percent + "% 算疑似降智，已有的结果也照这个说",
                    )
                }
                is ManageOp.SessionLimit -> {
                    // 和真的 cca 一样说一句（改回默认的说「已改回默认」，本来就是的只说「本来就是」）
                    val key = peer.pid + "|" + op.key
                    val d = DemoTweaks.limitDefaults[op.key] ?: 0
                    val said = Texts.sessionLimitSaid(op.key, op.value, null)
                    if ((tweaks.sessionLimits[key] ?: d) == op.value) return ManageResult.Done("本来就是：" + said)
                    if (op.value == d) tweaks.sessionLimits.remove(key) else tweaks.sessionLimits[key] = op.value
                    return ManageResult.Done((if (op.value == d) "已改回默认" else "已改好") + "：" + said)
                }
                is ManageOp.Reviewer -> {
                    // 和真的 cca 一样说一句（本来就是的只说「本来就是」）：哪种工具的会话各是一份（cca [codex|agy] reviewer）
                    val key = peer.pid + "|" + op.tool
                    val before = tweaks.reviewer[key]
                    val program = Texts.cliProduct(op.tool) ?: op.tool
                    val id = op.account
                    if (id == null) {
                        tweaks.reviewer.remove(key)
                        return ManageResult.Done(if (before == null) "本来就是：没选" else program + " 的会话不请评审了：正在评审的会话也停下")
                    }
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == id } ?: return ManageResult.Refused("no_account", "")
                    if (x.tool !in HostReviewer.tools(op.tool)) return ManageResult.Refused("unsupported", "")
                    val used = tweaks.reviewerUsed(peer.pid, op.tool, x.tool)
                    val who = Texts.toolName(x.tool) + "（" + x.name + "）"
                    val what = "用 " + Texts.reviewerKnobs(used.model, used.effort, used.fast)
                    if (before == id) return ManageResult.Done("本来就是：" + who + "，" + what)
                    tweaks.reviewer[key] = id
                    val sent = when (x.tool) {
                        "agy" -> "Google"
                        "claude" -> "Anthropic"
                        else -> "OpenAI"
                    }
                    val open = if (op.tool == "claude") "cca --review" else "cca " + op.tool + " --review"
                    return ManageResult.Done(
                        program + " 的会话由 " + who + "评审，" + what + "。启动时打开了的会话才评审（终端里是 " + open + "）：每一轮的对话会发给 " + sent + "，用这个账号的额度" +
                            (if (before == null) "" else "。正在评审的会话从下一次起换成它"),
                    )
                }
                is ManageOp.ReviewerKnob -> {
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account }?.takeIf { tweaks.reviewer[peer.pid + "|" + op.tool] == op.account }
                        ?: return ManageResult.Refused("no_account", "")
                    val usual = DemoTweaks.reviewerUsual(x.tool)
                    val old = tweaks.reviewerUsed(peer.pid, op.tool, x.tool)
                    val used = when (val k = op.knob) {
                        is ReviewerKnob.Model -> old.copy(model = k.value ?: usual.model)
                        is ReviewerKnob.Effort -> old.copy(effort = k.value ?: usual.effort)
                        is ReviewerKnob.Fast -> old.copy(fast = k.on ?: usual.fast)
                    }
                    tweaks.reviewerKnobs[peer.pid + "|" + op.tool + "|" + x.tool] = used
                    return ManageResult.Done("评审改用 " + Texts.reviewerKnobs(used.model, used.effort, used.fast) + "：正在评审的会话从下一次起用它")
                }
                is ManageOp.Rename -> {
                    val t = ManageOp.trimmed(op.alias)
                    if (t.isEmpty()) tweaks.names.remove(op.account) else tweaks.names[op.account] = t
                }
                is ManageOp.TeamAlias -> {
                    val t = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account }?.teamAliases?.firstOrNull { it.id == op.team }
                        ?: return ManageResult.Refused("alias_no_team", "")
                    tweaks.names[op.account] = t.alias
                }
                is ManageOp.Reorder -> tweaks.order[peer.pid + "|" + op.tool] = op.order
                is ManageOp.Reset -> {
                    if (op.account != DemoAccounts.id(2)) return ManageResult.Refused("unsupported", "")
                    if (op.account in tweaks.resets) return ManageResult.Refused("no_reset_credit", "个人 没有能用的重置机会")
                    if (!op.granted) {
                        return ManageResult.Consent(
                            "reset_credit", "重置 个人 的额度", "现在用掉一次重置机会吗？",
                            "会用掉一次（现在还剩 2 次），把 5 小时和每周的用量清零。用量还不需要重置时不扣次数。", "",
                        )
                    }
                    tweaks.resets[op.account] = nowEpoch()
                }
                is ManageOp.TeamAliasAll -> return aliasResetAll(peer, op.team, op.scope)
                is ManageOp.TeamDropped -> {
                    // 还没定的才能定（和真的 cca team dropped 一样：别的回 no_account）；删除和真的一样先问（默认不删），删了、移出了的从列表里拿掉
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account }?.takeIf { it.dropped != null }
                        ?: return ManageResult.Refused("no_account", "")
                    val who = Texts.toolName(x.tool) + " 账号 " + x.name
                    return when (val c = op.choice) {
                        is DroppedChoice.Delete -> {
                            if (!c.granted) {
                                return ManageResult.Consent(
                                    "dropped_delete", "删除账号", "删除 " + who + "？",
                                    "会退出登录，删除它的登录凭证、浏览器资料等账号专属的数据；共享的会话、记忆和设置不受影响。以后 Team 再分配时需要重新登录。", "",
                                )
                            }
                            tweaks.dropped[op.account] = true
                            ManageResult.Done("已删除 " + who)
                        }
                        DroppedChoice.Keep -> {
                            tweaks.dropped[op.account] = false
                            ManageResult.Done("已保留 " + who)
                        }
                        DroppedChoice.Park -> {
                            tweaks.dropped[op.account] = true
                            ManageResult.Done("已将 1 个账号移出账号列表（登录信息仍保留，Team 重新分配时无需再次登录）")
                        }
                    }
                }
                is ManageOp.ExitTz -> {
                    // 能切换的才有 tz（第三方 API 账号没有）：和真的启动器一样回 unsupported
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    if (x.exitTz == null) return ManageResult.Refused("unsupported", "")
                    tweaks.exitTz[op.account] = op.on
                }
                is ManageOp.Fingerprint -> {
                    // 要几分钟：和真的启动器一样先回「开始做了」，过一会儿账号的状态里换上新的结论（DemoTweaks.apply）
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    if (!x.fingerprintCan) return ManageResult.Refused("unsupported", "")
                    // 正在检测、2 小时内检测过的和真的 cca 一样不检测（回 cca 的原因码和那句话）
                    val now = nowEpoch()
                    x.fingerprintBusy?.let { b -> return ManageResult.Refused("fp_busy", if (b.queued) "这个账号在排队等着检测" else "这个账号正在检测") }
                    val f = x.fingerprint
                    val next = f?.nextEpoch
                    if (f != null && next != null && next > now) {
                        val at = UsageText.clock(f.checkedEpoch ?: now) + (f.by?.let { " 在 $it 上" } ?: " ")
                        return ManageResult.Refused("fp_recent", at + "检测过，" + UsageText.clock(next) + " 以后可以再检测")
                    }
                    tweaks.fingerprint[op.account] = now
                    return ManageResult.Pending
                }
                is ManageOp.BrowserBackup -> {
                    // 和真的 cca 一样：能备份的账号才有 browser（第三方 API 账号回 unsupported），浏览器还没打开过的没有要备份的（browser_empty）
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                    if (!b.used) return ManageResult.Refused("browser_empty", x.name + " 的浏览器还没打开过，没有要备份的")
                    val size = (b.backups.firstOrNull()?.size ?: 1_000_000L) + 12_288
                    tweaks.browserBackups.getOrPut(op.account) { mutableListOf() } += DemoBrowserBackup(nowEpoch(), size)
                    return ManageResult.Done("在这台 Mac 上备份好了 " + x.name + " 的浏览器资料（" + Texts.browserSize(size) + "）")
                }
                is ManageOp.BrowserRestore -> {
                    // 和真的 cca 一样先问（用哪一天的哪一份换掉现在的，默认恢复），同意了才换：现在的先自动备份一份（恢复前自动备份）
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                    val one = b.backups.firstOrNull { it.id == op.backup }
                        ?: return ManageResult.Refused("browser_none", x.name + " 没有 " + op.backup + " 这份备份")
                    val at = DemoAccounts.minute(one.atEpoch)
                    if (!op.granted) {
                        return ManageResult.Consent(
                            "browser_restore", "恢复 " + x.name + " 的浏览器资料",
                            "用 " + at + " 的这份" + Texts.browserBackupWhy(one.auto) + "（" + Texts.browserSize(one.size) + "）换掉 " + x.name + " 现在的浏览器资料吗？",
                            "登录状态、Local Storage、书签、历史都换成那时候的；现在的先自动备份一份，换错了还能换回来。这个账号的 Chrome 要关着", "",
                        )
                    }
                    tweaks.browserBackups.getOrPut(op.account) { mutableListOf() } += DemoBrowserBackup(nowEpoch(), b.backups.firstOrNull()?.size ?: one.size, "restore")
                    return ManageResult.Done(x.name + " 的浏览器资料换成了 " + at + " 的备份")
                }
                is ManageOp.BrowserConfig -> {
                    // 和真的 cca 一样：先问（从什么样的电脑换成什么样的），同意了才换；Team 没定过、没留着自己原来的回 browser_config_none
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                    val was = b.hardware
                    if (was == null || !(if (op.team) b.config == "differs" else b.ownKept)) return ManageResult.Refused("browser_config_none", "")
                    val dst = if (op.team) b.teamHardware ?: "" else DemoAccounts.OWN_HARDWARE
                    val what = if (op.team) "「" + (x.team ?: "示例 Team") + "」定的配置" else "这台 Mac 自己原来的配置"
                    if (!op.granted) {
                        return ManageResult.Consent(
                            "browser_config", "更换 " + x.name + " 的浏览器配置", "让 " + x.name + " 的浏览器" + (if (op.team) "改用" else "换回") + what + "吗？",
                            "从 " + was + " 换成 " + dst + "。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动，以后能换回来", "",
                        )
                    }
                    tweaks.browserConfigs[op.account] = op.team
                    tweaks.browserPicks.remove(op.account)
                    return ManageResult.Done(x.name + " 的浏览器换成了" + what + "，下次打开时生效")
                }
                is ManageOp.BrowserPick -> {
                    // 和真的 cca 一样：先问（换成什么样的、哪几台跟着换），同意了才换；没有独立浏览器的回 browser_config_none，本来就是这样的不问
                    val st = statusOf(peer)
                    val x = st?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                    val macs = st.macs
                    val pick = b.pick
                    if (pick == null || macs == null) return ManageResult.Refused("browser_config_none", "")
                    // 真实硬件（HostMacs.HOST_ID）不带系统：系统就是电脑自己的
                    val host = op.model == HostMacs.HOST_ID
                    if (host) {
                        if (macs.host == null) return ManageResult.Refused("browser_config_bad", "读不出这台电脑的硬件，用不了真实硬件：选一款机型")
                        if (op.os.isNotEmpty()) {
                            return ManageResult.Refused("browser_config_bad", "用真实硬件时系统就是每台 Mac 自己的，不能指定 macOS " + op.os + "：要指定系统，先选一款机型")
                        }
                    } else {
                        val m = macs.models.firstOrNull { it.id == op.model } ?: return ManageResult.Refused("browser_config_bad", "没有「" + op.model + "」这个机型")
                        if (op.os !in macs.systems(op.model)) return ManageResult.Refused("browser_config_bad", m.name + " 装不了 macOS " + op.os + "：它最早的是 macOS " + macs.systems(op.model).lastOrNull())
                    }
                    val name = { id: String?, os: String? ->
                        if (id == HostMacs.HOST_ID) {
                            DemoAccounts.OWN_HARDWARE
                        } else {
                            macs.models.firstOrNull { it.id == id }?.let { it.name + (os?.let { v -> " · macOS " + v } ?: "") } ?: b.hardware ?: ""
                        }
                    }
                    val dst = name(op.model, op.os)
                    if (pick.model == op.model && (host || pick.os == op.os)) return ManageResult.Done(x.name + " 的浏览器本来就是这样：" + dst)
                    if (!op.granted) {
                        return ManageResult.Consent(
                            "browser_config", "指定 " + x.name + " 的浏览器", "把 " + x.name + " 的浏览器换成 " + dst + " 吗？",
                            "现在是 " + name(pick.model, pick.os) + "。" +
                                (if (pick.model == op.model) "网站看着像是这台电脑换了系统的版本" else "网站会当成换了一台电脑，可能要重新验证登录") + "；Cookie、书签这些不动。" +
                                (if (pick.team) "改的是「" + (x.team ?: "示例 Team") + "」给它定的那一份：拿到这个账号的每台 Mac 下次打开它时都换上" else "只改这台 Mac"),
                            "",
                        )
                    }
                    tweaks.browserPicks[op.account] = op.model to op.os
                    // Team 定的真实硬件是每台 Mac 用自己的
                    val said = if (host && pick.team) dst + "（每台 Mac 用自己的）" else dst
                    return ManageResult.Done(
                        x.name + (if (pick.team) " 的浏览器定成了 " + said + "，下次打开时换上" else " 的浏览器换成了 " + said + "，下次打开时生效"),
                    )
                }
                is ManageOp.BrowserKernel -> {
                    // 和真的 cca 一样：关掉的停在现在这一版，打开的下次打开时用电脑上最新的那一版；用 Google Chrome 的没有这回事
                    val x = statusOf(peer)?.accounts?.firstOrNull { it.id == op.account } ?: return ManageResult.Refused("no_account", "")
                    val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                    val k = b.kernel ?: return ManageResult.Refused("browser_config_none", x.name + " 用的是 Google Chrome，它由 Google 更新")
                    tweaks.browserKernels[op.account] = op.on
                    return ManageResult.Done(
                        x.name + (if (op.on) " 的浏览器跟着自动更新内核" else " 的浏览器停在 CCA-Chromium " + k.version + "，不跟着自动更新"),
                    )
                }
                is ManageOp.BrowserSync -> {
                    // 和真的 cca 一样：存得了云端的账号才有自动同步（别的回 browser_no_cloud）；没说哪个账号的，存得了的一起开、关
                    val all = statusOf(peer)?.accounts.orEmpty()
                    val id = op.account
                    if (id != null) {
                        val x = all.firstOrNull { it.id == id } ?: return ManageResult.Refused("no_account", "")
                        val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                        if (b.sync == null) {
                            return ManageResult.Refused("browser_no_cloud", x.name + " 存不了云端：启用了独立浏览器、套餐里带云端备份的账号才有自动同步")
                        }
                        tweaks.browserSyncs[id] = op.on
                        return ManageResult.Done(
                            x.name + " 的浏览器" + (if (op.on) "和云端自动同步：用完就存上去，打开前换上别的设备存的新一份" else "在这台 Mac 上不自动同步：要存、要取回时自己来"),
                        )
                    }
                    val can = all.filter { it.browser?.sync != null }
                    if (can.isEmpty()) return ManageResult.Refused("browser_no_cloud", "没有存得了云端的账号：启用了独立浏览器、套餐里带云端备份的账号才有自动同步")
                    for (x in can) tweaks.browserSyncs[x.id] = op.on
                    return ManageResult.Done(
                        can.size.toString() + " 个账号的浏览器" + (if (op.on) "和云端自动同步：用完就存上去，打开前换上别的设备存的新一份" else "在这台 Mac 上不自动同步了"),
                    )
                }
                ManageOp.BrowserBackupAll -> {
                    // 和真的 cca 一样：用过浏览器的账号各备份一份，开着自动同步的在云端也有了
                    val now = nowEpoch()
                    val used = statusOf(peer)?.accounts.orEmpty().filter { it.browser?.used == true && it.browser?.backsUp == true }
                    if (used.isEmpty()) return ManageResult.Done("这台 Mac 上的账号都还没用过浏览器，没什么要备份的")
                    for (x in used) {
                        tweaks.browserBackups.getOrPut(x.id) { mutableListOf() } += DemoBrowserBackup(now, (x.browser?.backups?.firstOrNull()?.size ?: 1_000_000L) + 12_288)
                    }
                    val cloud = used.filter { it.browser?.sync?.on == true }
                    for (x in cloud) tweaks.browserClouds[x.id] = now
                    return ManageResult.Done(
                        "备份好了 " + used.size + " 个账号的浏览器" + (if (cloud.isEmpty()) "" else "，" + cloud.size + " 个在云端也有了"),
                    )
                }
                is ManageOp.BrowserSyncNow -> {
                    // 和真的 cca 一样：存得了云端、开着自动同步的现在就和云端同步一遍，关着的不动；一个存得了的都没有回 browser_no_cloud。一个账号的说它做成了什么
                    val now = nowEpoch()
                    val id = op.account
                    if (id != null) {
                        val x = statusOf(peer)?.accounts?.firstOrNull { it.id == id } ?: return ManageResult.Refused("no_account", "")
                        val b = x.browser ?: return ManageResult.Refused("unsupported", "")
                        val s = b.sync
                            ?: return ManageResult.Refused("browser_no_cloud", x.name + " 存不了云端：启用了独立浏览器、套餐里带云端备份的账号才和云端同步")
                        if (!s.on) return ManageResult.Done(x.name + "：在这台 Mac 上关了自动同步，没动它")
                        tweaks.browserClouds[id] = now
                        return ManageResult.Done(x.name + "：存到云端了（12 条 Cookie，" + Texts.browserSize(b.backups.firstOrNull()?.size ?: 1_000_000L) + "）")
                    }
                    val able = statusOf(peer)?.accounts.orEmpty().filter { it.browser?.sync != null }
                    if (able.isEmpty()) return ManageResult.Refused("browser_no_cloud", "没有存得了云端的账号：启用了独立浏览器、套餐里带云端备份的账号才和云端同步")
                    val on = able.filter { it.browser?.sync?.on == true }
                    for (x in on) tweaks.browserClouds[x.id] = now
                    return ManageResult.Done(
                        listOfNotNull(
                            if (on.isEmpty()) null else on.size.toString() + " 个账号的浏览器和云端同步好了",
                            if (on.size == able.size) null else (able.size - on.size).toString() + " 个在这台 Mac 上关了自动同步，没动",
                        ).joinToString("；"),
                    )
                }
                is ManageOp.RiskWatch -> {
                    tweaks.riskWatch[peer.pid + "|" + op.tool] = op.on
                    return ManageResult.Done(
                        Texts.toolName(op.tool) + if (op.on) {
                            " 账号的风控检测已打开：显示风险评分" + if (tweaks.riskAsks(peer.pid)) "，启动前先检查" else ""
                        } else {
                            " 账号的风控检测已关闭：不评分，启动前也不检查（已封号的账号和它用过的出口仍然不能用）"
                        },
                    )
                }
                is ManageOp.RiskIntercept -> {
                    tweaks.riskIntercept[peer.pid] = op.on
                    return ManageResult.Done(if (op.on) "启动前会检查风险，发现问题先问你" else "启动前不再检查风险（已封号的账号和它用过的出口仍然不能用）")
                }
                is ManageOp.RiskSafeguard -> {
                    tweaks.riskSafeguard[peer.pid] = op.on
                    return ManageResult.Done(if (op.on) "触发 SafeGuard 后会提醒：越频繁，建议停得越久" else "触发 SafeGuard 后不再提醒，次数照样统计")
                }
                is ManageOp.RiskKnob -> {
                    tweaks.riskKnobs[peer.pid + "|" + op.key] = op.value
                    return ManageResult.Done("已修改" + Texts.riskKnobLabel(op.key))
                }
                ManageOp.RiskDefault -> {
                    tweaks.riskIntercept.remove(peer.pid)
                    tweaks.riskSafeguard.remove(peer.pid)
                    for (k in HostRiskSettings.knobKeys) tweaks.riskKnobs.remove(peer.pid + "|" + k)
                    for (t in HostRiskSettings.watchKeys) tweaks.riskWatch.remove(peer.pid + "|" + t)
                    return ManageResult.Done("账号风控的设置已恢复默认（只检测 Claude 账号，启动前不检查）")
                }
                is ManageOp.RiskUnmute -> {
                    tweaks.riskUnmuted += peer.pid
                    return ManageResult.Done("已恢复 1 个项目的换账号提醒")
                }
                is ManageOp.RiskBan -> {
                    // 「Claude 墓碑」页上已移出或删除的：只算进那一页的统计（hostCemeteryDoc）
                    val gone = tweaks.riskGone(op.account, nowEpoch())
                    tweaks.riskBanned += op.account
                    if (gone != null) {
                        return ManageResult.Done(
                            "已把「${gone.first}」标记为封号，封号时间按最后一次使用（${gone.second}）算。只算进「Claude 墓碑」的统计，不影响其他账号",
                        )
                    }
                    return ManageResult.Done("已标记为封号，记录保留 30 天：期间其他账号不能用它的出口，和它关联深的账号会提高风险分")
                }
                is ManageOp.RiskUnbanAccount -> {
                    tweaks.riskBanned -= op.account
                    return ManageResult.Done("已撤销封号标记")
                }
                is ManageOp.RiskUnbanTomb -> {
                    // 「Claude 墓碑」页上还在账号列表里的、移出或删除以后补标记的，记录的编号用的是账号的（hostCemeteryDoc）
                    if (!tweaks.riskBanned.remove(op.tomb)) tweaks.riskUnbannedTombs += op.tomb
                    return ManageResult.Done("已撤销封号记录 #" + op.tomb.take(8))
                }
                is ManageOp.RiskMark -> {
                    // 「Claude 墓碑」页上标记套餐、来源、属于哪个 Team（hostCemeteryDoc），和真的 cca risk mark 一样说
                    val cm = statusOf(peer)?.cemetery
                    val live = cm?.active?.firstOrNull { it.id == op.account }
                    val name = live?.name ?: cm?.let { it.tombs + it.retired }?.firstOrNull { it.id == op.account }?.name
                        ?: return ManageResult.Refused("no_account", "")
                    val plan = op.item == HostCemetery.MarkItem.Plan
                    if (plan && op.value.isNotEmpty() && live?.planMarkable == false) {
                        return ManageResult.Refused("unsupported", "「$name」还在用，套餐照官方的账号信息显示，不用标记")
                    }
                    tweaks.cemeteryMarks[op.account + "|" + op.item.raw] = op.value
                    if (op.item == HostCemetery.MarkItem.Team) {
                        return ManageResult.Done(
                            if (op.value.isEmpty()) "已清掉「$name」的 Team 标记，它的封号记录、套餐和来源以后只留在这台设备上"
                            else "已把「$name」归到 Team「${peer.team.orEmpty()}」，它的封号记录、套餐和来源会同步给这个 Team 的设备",
                        )
                    }
                    if (op.value.isEmpty()) return ManageResult.Done("已清掉「$name」的" + (if (plan) "套餐" else "来源") + "标记")
                    return ManageResult.Done("已把「$name」标记为" + (if (plan) " " else "") + Texts.cemeteryMarkName(op.item, op.value))
                }
                // 看板、偏好表、会话共享、定时任务回的是数据，经 swarm、sharing、schedule
                is ManageOp.SwarmBoard, is ManageOp.SwarmRoute, is ManageOp.ShareList, is ManageOp.Share, is ManageOp.ShareLink, is ManageOp.Unshare, is ManageOp.Schedule ->
                    return ManageResult.Refused("bad", "")
            }
        }
        return ManageResult.Done("")
    }

    /**
     * 代理中转（和真的 cca relay 一样说）：换中转马上换；测速换上 5 个；自己填的换上；路由器上的优选 IP 变了要重载路由器上的 Clash，
     * 手机上不重载：和真的一样只记下（「有修改还没写到路由器上」）；测延迟回几个中转、节点的延迟
     */
    private fun relay(peer: Peer, op: ManageOp): ManageResult {
        val now = nowEpoch()
        val doc = tweaks.relayDoc(peer.pid, now).firstOrNull() ?: return ManageResult.Refused("relay_gone", "")
        val w = HostRelay.Place.of(doc["w"] as? String ?: "") ?: return ManageResult.Refused("relay_gone", "")
        val key = peer.pid + "|" + w.raw
        val side = "（" + Texts.relayPlace(w) + "）"
        val later = "已记下，路由器下次同步以后生效：同步要重载路由器上的 Clash，请在电脑上操作"
        fun hop(id: String): DemoRelayHop? = DemoTweaks.relayHops.firstOrNull { it.id == id }
        return when (op) {
            is ManageOp.RelayUse -> {
                if (op.place != w || (op.relay != HostRelay.direct && hop(op.relay) == null)) return ManageResult.Refused("relay_gone", "")
                tweaks.relayUse[key] = op.relay
                ManageResult.Done("「示例 Team」的账号" + (hop(op.relay)?.let { "经 " + it.name + " 连" } ?: "不经中转，直接连") + side)
            }
            is ManageOp.RelayPrefer -> {
                if (op.place != w || doc["away_count"] == null) return ManageResult.Refused("error", "这个 Team 没有和别的 Team 共用的节点")
                tweaks.relayPrefer += key
                if (w == HostRelay.Place.Router) {
                    tweaks.relayWait += peer.pid
                    ManageResult.Done(later)
                } else {
                    ManageResult.Done("几个 Team 都有的节点优先用「示例 Team」的中转" + side)
                }
            }
            is ManageOp.RelaySpeed -> {
                val h = hop(op.relay)?.takeIf { op.place == w && it.cf } ?: return ManageResult.Refused("relay_gone", "")
                tweaks.relayIPs[key + "|" + op.relay] = DemoRelayIPs(5, now, true)
                if (w == HostRelay.Place.Router) {
                    tweaks.relayWait += peer.pid
                    ManageResult.Done(later)
                } else {
                    ManageResult.Done("「" + h.name + "」换成了测出来最快的几个优选 IP" + side)
                }
            }
            is ManageOp.RelayIPs -> {
                val h = hop(op.relay)?.takeIf { op.place == w && it.cf } ?: return ManageResult.Refused("relay_gone", "")
                tweaks.relayIPs[key + "|" + op.relay] = DemoRelayIPs(op.ips.size, if (op.ips.isEmpty()) null else now, false)
                if (w == HostRelay.Place.Router) {
                    tweaks.relayWait += peer.pid
                    ManageResult.Done(later)
                } else {
                    ManageResult.Done((if (op.ips.isEmpty()) "「" + h.name + "」不用优选 IP，连它自己的域名" else "「" + h.name + "」换成了填的 " + op.ips.size + " 个优选 IP") + side)
                }
            }
            is ManageOp.RelayTest -> {
                if (op.place != w) return ManageResult.Refused("relay_gone", "")
                val by = hop(tweaks.relayUse[key] ?: (doc["use"] as? String ?: ""))?.let { "经 " + it.name } ?: "直连"
                val nodes = ((doc["nodes"] as? List<*>)?.filterIsInstance<String>() ?: emptyList()).zip(listOf("240 毫秒", "251 毫秒", "连不上")) { n, d -> "$n $d" }
                ManageResult.Done("中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上；节点的延迟（" + by + "）：" + nodes.joinToString("，"))
            }
            else -> ManageResult.Refused("bad", "")
        }
    }

    /**
     * 多账号协作的看板、判别器的偏好表（工作室的 Mac mini 让这台手机管理它）：看板是 DemoSwarm 写好的几条，一条的全文照 DemoSwarm.full；
     * 偏好表照 cca 默认的那一份，改了照改（和真的 cca 一样回改完的那一份）
     */
    override fun swarm(peer: Peer, launcher: HostLauncher, op: ManageOp): SwarmReply {
        Thread.sleep(600)
        if (!launcher.usable) return SwarmReply.Failed(RemoteFailure("nohost"))
        if (!launcher.info.canManage) return SwarmReply.Refused("denied", "")
        if (op.payload == null) return SwarmReply.Failed(RemoteFailure("bad_ask"))
        synchronized(this) {
            return when (op) {
                is ManageOp.SwarmBoard -> {
                    if (op.swarm != DemoSwarm.ID || DemoSwarm.lead in ended) return SwarmReply.Refused("no_swarm", "那台电脑上没有这次协作了：刷新一下")
                    val all = DemoSwarm.entries(started)
                    val n = op.entry
                    if (n != null) {
                        val e = all.firstOrNull { it.n == n } ?: return SwarmReply.Refused("no_entry", "看板上没有这一条了：刷新一下")
                        SwarmReply.Entry(e.copy(fullText = DemoSwarm.full[n] ?: e.text))
                    } else {
                        SwarmReply.Board(SwarmBoard.of(all.size.toLong(), 0, all.filter { it.n > (op.since ?: 0L) }))
                    }
                }
                is ManageOp.SwarmRoute -> {
                    when (val c = op.change) {
                        SwarmRouteChange.Show -> {}
                        is SwarmRouteChange.Set -> tweaks.route[peer.pid] = (tweaks.route[peer.pid] ?: DemoSwarm.defaultRoute) + (c.kind to c.models)
                        SwarmRouteChange.Reset -> tweaks.route.remove(peer.pid)
                    }
                    SwarmReply.Route(DemoSwarm.route(tweaks.route[peer.pid]))
                }
                else -> SwarmReply.Failed(RemoteFailure("bad_ask"))
            }
        }
    }

    /**
     * 会话共享（工作室的 Mac mini 让这台手机管理它）：Team 里的几台设备照 DemoShares 写好的；共享、停止照着改，让对方操作、给 Team 外面的链接
     * 先问一句（和真的 cca 问的一样），同意了才做。链接是演示的，扫了打不开
     */
    override fun sharing(peer: Peer, launcher: HostLauncher, op: ManageOp): ShareReply {
        Thread.sleep(600)
        if (!launcher.usable) return ShareReply.Failed(RemoteFailure("nohost"))
        if (!launcher.info.canManage) return ShareReply.Refused("denied", "")
        if (op.payload == null) return ShareReply.Failed(RemoteFailure("bad_ask"))
        val now = nowEpoch()
        val gone = ShareReply.Refused("no_session", "那台电脑上没有这个会话了：刷新一下")
        synchronized(this) {
            return when (op) {
                is ManageOp.ShareList ->
                    if (op.session in ended) gone
                    else ShareReply.Listed(SessionSharing(peer.team, DemoShares.members, shares = current(op.session, now)))
                is ManageOp.Share -> {
                    if (op.session in ended) return gone
                    val picked = DemoShares.members.filter { it.id in op.to }
                    val who = picked.joinToString("、") { "「" + it.name + "」" }
                    if (op.control && !op.granted) {
                        return ShareReply.Consent("让 Team 里的设备操作会话", "让" + who + "操作这个会话吗？", DemoShares.controlDetail(picked, Texts.shareLife(op.life)))
                    }
                    val until = DemoShares.seconds(op.life)?.let { now + it }
                    given[op.session] = current(op.session, now).filter { x -> picked.none { it.id == x.member } } +
                        picked.map { SessionShare(random(16).hex, false, it.name, control = op.control, until = until, member = it.id) }
                    ShareReply.Done("已经共享给" + who + "（" + Texts.shareAccess(op.control) + "）", current(op.session, now), null)
                }
                is ManageOp.ShareLink -> {
                    if (op.session in ended) return gone
                    if (!op.granted) return ShareReply.Consent("共享给 Team 外面的人", "给一个只能看的链接吗？", DemoShares.linkDetail(Texts.shareLife(op.life)))
                    val link = SharedLink(random(16).hex, DemoShares.url(peer), now + 600)
                    given[op.session] = current(op.session, now) + SessionShare(link.id, true, "", waiting = true, until = link.until)
                    ShareReply.Done("共享链接好了：10 分钟内有效，只能一台设备打开", current(op.session, now), link)
                }
                is ManageOp.Unshare -> {
                    val sid = given.entries.firstOrNull { e -> e.value.any { it.id == op.id } }?.key
                        ?: return ShareReply.Refused("no_share", "这个共享已经没有了：刷新一下")
                    given[sid] = current(sid, now).filter { it.id != op.id }
                    ShareReply.Done("已经停止共享", current(sid, now), null)
                }
                else -> ShareReply.Failed(RemoteFailure("bad_ask"))
            }
        }
    }

    /** 定时任务（工作室的 Mac mini 让这台手机管理它）：DemoSchedule 照请求改、照真的 cca 说；刚点了「现在运行」的，它的会话过几秒也列在会话里 */
    override fun schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk): ScheduleReply {
        Thread.sleep(600)
        if (!launcher.usable) return ScheduleReply.Failed(RemoteFailure("nohost"))
        if (!launcher.info.canManage) return ScheduleReply.Refused("denied", "")
        if (ManageOp.Schedule(ask).payload == null) return ScheduleReply.Failed(RemoteFailure("bad_ask"))
        val host = statusOf(peer)
        return synchronized(this) { schedule.answer(ask, host, launcher, nowEpoch()) }
    }

    /** 定时任务刚起来的会话也算「新建会话」起的。调用时已经锁着 */
    private fun takeScheduled(p: Peer, host: HostStatus?) {
        if (!p.pid.startsWith("a1")) return
        for ((s, line) in schedule.sessions(p.name, host, nowEpoch())) if (launched.none { it.session.sid == s.sid }) launched += Launched(p.pid, s, line)
    }

    /** 一个会话现在共享给了谁：到点了的、没人打开的链接过了 10 分钟的不算。调用时已经锁着 */
    private fun current(sid: String, now: Double): List<SessionShare> =
        given[sid].orEmpty().filter { s -> s.until.let { it == null || it > now } }

    /**
     * 一起恢复默认别名（和真的 cca team reset-aliases 一样算、一样说）：优先 team 给的，它没给的照第一个；有要改的先问（单子的编号是演示的），
     * 同意了照改。调用时已经锁着
     */
    private fun aliasResetAll(peer: Peer, team: String?, scope: String?): ManageResult {
        val rows = statusOf(peer)?.accounts.orEmpty().filter { it.teamAliases.isNotEmpty() }
        if (rows.isEmpty()) return ManageResult.Refused("alias_no_team", "")
        if (team == null && rows.any { it.teamAliases.size >= 2 }) return ManageResult.Refused("changed", "")
        val picks = rows.map { a -> a to (a.teamAliases.firstOrNull { it.id == team } ?: a.teamAliases[0]) }
        val moving = picks.filter { (a, t) -> a.name != t.alias }
        val same = picks.size - moving.size
        if (moving.isNotEmpty() && scope == null) {
            val list = moving.joinToString("；") { (a, t) -> Texts.toolName(a.tool) + " 账号 " + a.name + " → " + t.alias }
            return ManageResult.Consent(
                "alias_reset", "恢复默认别名", "把这 " + moving.size + " 个账号的别名改回 Team 给的？",
                "要改的：" + list + "。以后跟着 Team 改别名；登录、资料和端口都不变。", "d0d0d0d0d0d0d0d0",
            )
        }
        for ((a, t) in moving) tweaks.names[a.id] = t.alias
        if (moving.isEmpty()) return ManageResult.Done(same.toString() + " 个账号的别名本来就是 Team 给的：以后跟着 Team 改")
        return ManageResult.Done(
            moving.size.toString() + " 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变" +
                (if (same > 0) "（另有 " + same + " 个本来就是）" else ""),
        )
    }

    /** 那台电脑现在的账号的状态（远程管理改过的照改过的） */
    private fun statusOf(p: Peer): HostStatus? = synchronized(this) { DemoAccounts.status(p.pid, p.name, nowEpoch(), tweaks) }

    companion object {
        /** 第 n 个演示账号的摘要 */
        fun aid(n: Int): String = DemoAccounts.aid(n)
    }
}

/**
 * 演示的终端（iPhone 的 DemoLink）：一段预先写好的输出（一点一点放出来），之后是一个提示符，敲的字回显，回车后答一句“这是演示”。
 * 「新建会话」刚起的（launched）是另一段：工具、文件夹，有开场白的先放它（opening）
 */
class DemoLink(
    private val session: RemoteSession,
    private val readOnly: Boolean,
    private val scope: CoroutineScope,
    private val launched: Boolean = false,
    private val opening: String? = null,
) : TerminalLink {
    override var onOutput: (ByteArray) -> Unit = {}
    override var onSize: (Int, Int) -> Unit = { _, _ -> }
    override var onPast: ((Int, Int, ByteArray) -> Unit)? = null
    override var onState: (Attachment.State) -> Unit = {}
    override var onExit: (Int) -> Unit = {}
    override var onNote: (Note) -> Unit = {}
    override var onTopic: (String) -> Unit = {}
    override var onPasted: (ImagePaste) -> Unit = {}
    override var onReview: (Review?) -> Unit = {}

    /** 评审等着定的意见（会话说明里的 review：DemoReview）：接上时说；定下了只剩谁在评 */
    var review: Review? = session.info.review

    /** 定下了评审的意见交不交：演示的那一头不再列它等着的意见 */
    var decided: () -> Unit = {}

    /** 贴了几张图片（演示的那一行照它编号，像 Claude Code 写的「[Image #1]」） */
    private var images = 0
    private val line = StringBuilder()
    private var closed = false
    private var opened = false

    /** 结束了（点了「结束会话」）：演示的那一头不再列它 */
    var ended: () -> Unit = {}

    /** 演示的不连电脑：总是「经服务器中转」那样 */
    override val direct = false

    override fun start() {
        onState(Attachment.State.Connecting)
        scope.launch {
            delay(500)
            if (closed) return@launch
            if (!session.attachable) {
                onState(Attachment.State.Closed("nohost"))
                return@launch
            }
            opened = true
            onState(Attachment.State.Open)
            // 和真的宿主一样：接上以后先说等着定的意见
            review?.let { onReview(it) }
            for ((ms, text) in if (launched) fresh(session, opening) else script(session)) {
                delay(ms)
                if (closed) return@launch
                say(text)
            }
        }
    }

    private fun say(s: String) = onOutput(s.toByteArray(Charsets.UTF_8))

    override fun nudge() {}

    override fun input(data: ByteArray): Boolean {
        if (!opened || closed || readOnly) return false
        val text = String(plain(data), Charsets.UTF_8)
        var i = 0
        while (i < text.length) {
            val cp = text.codePointAt(i)
            i += Character.charCount(cp)
            when {
                // 换行（按键条上的「换行」、实体键盘的 Shift+回车）：另起一行接着打，不发出去（和三个工具一样）
                cp == '\n'.code -> {
                    line.append(' ')
                    say("\r\n  ")
                }
                cp == '\r'.code -> {
                    // Swift 里 \r\n 是一个字：一起算一次回车
                    if (i < text.length && text[i] == '\n') i++
                    val said = line.toString().trim()
                    line.setLength(0)
                    say(
                        if (said.isEmpty()) {
                            PROMPT
                        } else {
                            "\r\n\r\n  " + DIM + "（演示）在真实的会话中，这句话会发送给电脑上的 " + (Texts.cliProduct(session.info.tool) ?: "程序") + "。" +
                                OFF + "\r\n" + PROMPT
                        },
                    )
                }
                cp == 0x7f || cp == 0x08 -> if (line.isNotEmpty()) {
                    val last = line.codePointBefore(line.length)
                    line.setLength(line.length - Character.charCount(last))
                    say("\b \b")
                }
                cp >= 0x20 -> {
                    line.appendCodePoint(cp)
                    say(String(Character.toChars(cp)))
                }
            }
        }
        return true
    }

    override fun resize(cols: Int, rows: Int) {}

    override fun fill(on: Boolean) {}

    override fun detach() {
        if (closed) return
        closed = true
        onState(Attachment.State.Closed("detached"))
    }

    /** 定评审的意见交不交：和真的一样过一会儿回话，定下了就没有等着的了（宿主接着说只剩谁在评）；说的不是还等着的那几条（定过了）是 Stale */
    override fun decideReview(send: Boolean, ids: List<Long>, done: (ReviewDecision) -> Unit) {
        if (!opened || closed || readOnly) {
            done(ReviewDecision.Offline)
            return
        }
        scope.launch {
            delay(600)
            if (closed) {
                done(ReviewDecision.Off)
                return@launch
            }
            val r = review
            if (r == null || !r.pending || ids.isEmpty() || !r.ids.containsAll(ids)) {
                done(ReviewDecision.Stale)
                return@launch
            }
            review = DemoReview.decided(r)
            decided()
            onReview(review)
            done(ReviewDecision.Ok)
        }
    }

    /** 评审从头开始：和真的一样过一会儿回话；没开评审的是 Off */
    override fun restartReview(done: (ReviewDecision) -> Unit) {
        if (!opened || closed || readOnly) {
            done(ReviewDecision.Offline)
            return
        }
        scope.launch {
            delay(600)
            done(if (closed || review?.by == null) ReviewDecision.Off else ReviewDecision.Ok)
        }
    }

    /** 贴图片：和真的一样先看是不是认得的图片、大不大，一会儿以后「贴上了」，在打的这一行里接上一个记号（演示不送到任何地方） */
    override fun pasteImage(data: ByteArray): ImagePaste? {
        if (!opened || closed) return ImagePaste.Offline
        if (readOnly) return ImagePaste.Tool
        ImagePaste.check(data)?.let { return it }
        scope.launch {
            delay(400)
            if (closed) return@launch
            images++
            val mark = "[Image #" + images + "] "
            line.append(mark)
            say(mark)
            onPasted(ImagePaste.Pasted)
        }
        return null
    }

    /** 结束会话：和真的一样，里面的程序收到 SIGHUP 退出（128 + 1），一会儿以后连接关上 */
    override fun end(): Boolean {
        if (!opened || closed || readOnly || !session.info.canEnd) return false
        scope.launch {
            delay(400)
            if (closed) return@launch
            closed = true
            say("\r\n")
            ended()
            onExit(129)
            onState(Attachment.State.Closed("ended"))
        }
        return true
    }

    companion object {
        private val ESC = Char(0x1b).toString()
        private val DIM = ESC + "[2m"
        private val OFF = ESC + "[0m"
        private val GREEN = ESC + "[32m"
        private val VIOLET = ESC + "[38;5;141m"
        private val BOLD = ESC + "[1m"
        private val PROMPT = "\r\n" + VIOLET + "›" + OFF + " "
        private val INTRO = ESC + "[2J" + ESC + "[H" + DIM + "演示：这是示意画面，不是真实的会话。输入的内容只在这台手机上显示，不会发送到任何地方。" + OFF + "\r\n\r\n"

        /** 预先写好的那一段（等多久、放什么），和 iPhone 的一字不差 */
        fun script(s: RemoteSession): List<Pair<Long, String>> {
            val tool = Texts.cliProduct(s.info.tool) ?: "会话"
            return listOf(
                80L to INTRO,
                250L to VIOLET + BOLD + "● " + tool + OFF + "  " + DIM + s.info.cwd + OFF + "\r\n\r\n",
                300L to VIOLET + "›" + OFF + " 把 api 的单元测试跑一遍，挂了的修好\r\n\r\n",
                500L to "  先跑一遍看看现在的情况。\r\n\r\n",
                350L to "  " + GREEN + "⏺" + OFF + " " + BOLD + "Bash" + OFF + "(npm test)\r\n",
                600L to "    " + DIM + "⎿  Tests: 2 failed, 46 passed, 48 total" + OFF + "\r\n\r\n",
                500L to "  两个挂的都在 " + BOLD + "src/date.ts" + OFF + "：时区换算少算了夏令时。改一下：\r\n\r\n",
                400L to "  " + GREEN + "⏺" + OFF + " " + BOLD + "Update" + OFF + "(src/date.ts)\r\n",
                300L to "    " + DIM + "⎿  改了 1 处，加了 3 行、删了 1 行" + OFF + "\r\n\r\n",
                500L to "  " + GREEN + "⏺" + OFF + " " + BOLD + "Bash" + OFF + "(npm test)\r\n",
                700L to "    " + DIM + "⎿  Tests: 48 passed, 48 total" + OFF + "\r\n\r\n",
                300L to "  全部通过了。\r\n",
                200L to if (s.info.viewOnly) "\r\n" + DIM + "（只看：电脑只允许查看这个会话）" + OFF + "\r\n" else PROMPT,
            )
        }

        /** 「新建会话」刚起的会话：工具、文件夹，有开场白的先放它，然后是提示符（和 iPhone 的一字不差） */
        fun fresh(s: RemoteSession, line: String?): List<Pair<Long, String>> {
            val tool = Texts.cliProduct(s.info.tool) ?: "会话"
            val out = arrayListOf(80L to INTRO, 400L to VIOLET + BOLD + "● " + tool + OFF + "  " + DIM + s.info.cwd + OFF + "\r\n\r\n")
            if (line != null) {
                out += 300L to VIOLET + "›" + OFF + " " + line + "\r\n\r\n"
                out += 600L to "  " + DIM + "（演示）在真实的会话中，开场白是会话启动后收到的第一句话，" + tool + " 会接着开始处理。" + OFF + "\r\n"
            }
            out += 200L to PROMPT
            return out
        }

        /** 按键条、「快捷键」发来的转义序列（Esc、Shift+Tab、方向键、Alt 加字……）演示里不理，不把后半截当成字显示出来 */
        fun plain(data: ByteArray): ByteArray {
            val out = java.io.ByteArrayOutputStream()
            var i = 0
            while (i < data.size) {
                if (data[i] != 0x1b.toByte()) {
                    out.write(data[i].toInt())
                    i++
                    continue
                }
                i++
                if (i >= data.size) break
                if (data[i] == 0x5b.toByte()) {
                    // CSI：到 0x40–0x7e 的那一个为止
                    i++
                    while (i < data.size && (data[i].toInt() and 0xff) !in 0x40..0x7e) i++
                    i++
                } else {
                    // SS3（ESC O 再一个）、Alt 加一个字
                    i += if (data[i] == 0x4f.toByte()) 2 else 1
                }
            }
            return out.toByteArray()
        }
    }
}

/**
 * 演示的那个 Codex 会话（工作室的 Mac mini 上的「个人」，请了 Claude 的「工作」评审；iPhone 的 DemoReview）里评审等着定的意见：2 条，定交不交给
 * ChatGPT（会话里的模型）。会话的说明里有（列表里那一行），接上以后终端上面那一排；定了以后只剩谁在评（DemoBackend 的 reviewed：终端的菜单里照样有「评审从头开始」）
 */
object DemoReview {
    val SID = "9".repeat(32)
    val waiting: Review? = Review.of(
        "ChatGPT", 2,
        listOf(
            Review.Item(7, "按月切文件用的是服务器的时区：月底最后几个小时的账单会落进下个月的文件"),
            Review.Item(8, "新加的 splitByMonth 没有测试；文件名改了格式，旧的导入脚本读不到"),
        ),
        by = "Claude",
    )

    /** 定了以后：没有等着定的，还开着评审（宿主说的就是这样） */
    fun decided(r: Review?): Review? = r?.by?.let { Review.of(r.to, 0, emptyList(), by = it) }
}

/**
 * 演示的会话共享（iPhone 的 DemoShares）：Team 里的几台设备；工作室的 Mac mini 上「部署排查」已经共享给了其中一台；别人共享给这台手机的一个会话
 * （小李的，Codex）
 */
object DemoShares {
    /** 已经共享着的那个会话（「部署排查」） */
    val sid = "1".repeat(32)

    val members = listOf(
        ShareMember("b2b2b2b2b2b2b2b2", "MacBook Air", 40.0),
        ShareMember("d4d4d4d4d4d4d4d4", "小王的 MacBook Pro", 20.0),
        ShareMember("e5e5e5e5e5e5e5e5", "机房的 Linux", 3 * 3600.0),
    )

    fun first(now: Double): SessionShare =
        SessionShare("d4".repeat(16), false, members[1].name, until = now + 5 * 3600, watching = true, member = members[1].id)

    fun incoming(server: ServerRef, now: Double): Peer =
        Peer("c3".repeat(16), "SHA256:demo-shared", "小李的 Mac Studio", now - 600, server, null, PeerShare("4".repeat(32), now + 50 * 60))

    /** 共享来的那一个会话（和真的一样：只说得出是哪个程序、别名、什么时候起的）；t：演示开始的时候 */
    fun sessions(p: Peer, t: Double): List<RemoteSession> {
        val s = p.share ?: return emptyList()
        return listOf(RemoteSession(s.sid, SessionInfo(p.name, "codex", "", "", t - 35 * 60, true, alias = "数据迁移"), online = true, viewers = 1))
    }

    fun seconds(l: ShareLife): Double? =
        when (l) {
            ShareLife.End -> null
            ShareLife.HalfHour -> 1800.0
            ShareLife.Hour -> 3600.0
            ShareLife.Workday -> 8 * 3600.0
            ShareLife.Day -> 86400.0
            ShareLife.Week -> 7 * 86400.0
        }

    /** 演示的链接：样子和真的一样，服务器是演示的 */
    fun url(p: Peer): String {
        // URLEncoder 把空格写成 +：换成 %20（链接里照百分号转义读）
        val name = URLEncoder.encode(p.name, "UTF-8").replace("+", "%20")
        return "cca-remote://share?v=1&u=https%3A%2F%2Fdemo.example.com&c=DEMO-DEMO-DEMO-DEMO&n=" + name
    }

    // 电脑上的 cca 问的那两句的说明（和 bash 的 remote_share 一样）
    fun controlDetail(to: List<ShareMember>, life: String): String {
        val who = to.joinToString("、") { "「" + it.name + "」" }
        val ids = to.joinToString("、") { "「" + it.name + "」是 " + it.id }
        return who + "能接进这一个会话，看得到它最近留着的输出和之后屏幕上的一切，还能往里打字：等于能在这台机器上用这个账号让会话里的工具执行命令、改文件。" +
            "改不了名、结束不了会话，看不到这台机器上别的会话。多久：" + life + "，随时能停止共享。只想让对方看的话，共享成「只能看」。" +
            "有哪些设备是 Team 的服务器说的，要确认没弄错，就和对方对一下核对码：" + ids + "（对方运行 cca remote share 看得到自己的）。"
    }

    fun linkDetail(life: String): String =
        "10 分钟内第一台打开链接的设备（手机上的 cca App、装了 cca 的电脑）能看这一个会话 " + life + "：它最近留着的输出和之后屏幕上的一切，里面有密钥、私人信息的话对方也看得到。" +
            "对方只能看：打不了字、改不了名、结束不了会话，看不到这台机器上别的会话。到时间、会话结束或者你停止共享就断开。谁先打开就是谁的，只发给要给看的人。"
}

/**
 * 演示的多账号协作（工作室的 Mac mini 上的，iPhone 的 DemoSwarm）：协作的编号、领队和两个队员（api、copy）的会话编号，看板上的几条，
 * 判别器的偏好表
 */
object DemoSwarm {
    const val ID = "5a1c2e3f4b6d7e80"
    val lead = "6".repeat(32)
    val workers = listOf("7".repeat(32), "8".repeat(32))

    /** 看板（时间照演示开始的时候 t 算，和几个会话的时间对得上）：判别器的建议、领队派的活、队员说的、api 这一轮的结果（另存了全文） */
    fun entries(t: Double): List<BoardEntry> {
        val api = "api（Codex · gpt-6.2-sol）"
        val copy = "copy（Antigravity · gemini-4-carbon）"
        return listOf(
            BoardEntry.of(
                1, t - 33 * 60, "lead", tool = "claude", kind = BoardEntry.Kind.Route,
                text = "api 的活归为「改代码、跑测试」（code）：建议 Claude Code · Fable，其次 Claude Code · Opus；适合 Claude Code",
            ),
            BoardEntry.of(2, t - 32 * 60, "lead", tool = "claude", kind = BoardEntry.Kind.Task, to = "api", text = "登录接口加上「记住我」：remember 参数、30 天的令牌，测试一起补"),
            BoardEntry.of(
                3, t - 32 * 60 + 20, "lead", tool = "claude", kind = BoardEntry.Kind.Route,
                text = "copy 的活归为「纯文字」（text）：建议 Antigravity · Gemini 4 Carbon；不一定要 Claude Code",
            ),
            BoardEntry.of(4, t - 31 * 60, "lead", tool = "claude", kind = BoardEntry.Kind.Task, to = "copy", text = "照新设计稿改登录页的文案：标题、按钮、出错时的提示"),
            BoardEntry.of(
                5, t - 20 * 60, "copy", tool = "agy", model = "gemini-4-carbon", kind = BoardEntry.Kind.Post, text = "文案放在 src/i18n/login.json 里了，按钮的字比以前短",
                who = copy,
            ),
            BoardEntry.of(
                6, t - 3 * 60, "api", tool = "codex", model = "gpt-6.2-sol", kind = BoardEntry.Kind.Result,
                text = "做完了：登录接口加了 remember，令牌 30 天；改了 api/login.ts、api/token.ts，测试全过", full = true, who = api,
            ),
            BoardEntry.of(7, t - 2 * 60, "lead", tool = "claude", kind = BoardEntry.Kind.Post, to = "copy", text = "出错提示照 #6 的接口说，别写死「7 天」"),
        )
    }

    /** 另存了全文的那几条（编号 → 全文） */
    val full: Map<Long, String> = mapOf(
        6L to "摘要：登录接口加上了「记住我」\n\n改动：\n- api/login.ts：remember 为 true 时发 30 天的令牌\n- api/token.ts：令牌带上过期时间\n- tests/login.test.ts：加了 4 个用例\n\nnpm test：58 passed",
    )

    /** 判别器能选的模型（和真的 cca 列的一样：三种工具各自的） */
    private val choices = listOf(
        Triple("claude", "fable", "Claude Code · Fable"), Triple("claude", "opus", "Claude Code · Opus"), Triple("claude", "sonnet", "Claude Code · Sonnet"),
        Triple("claude", "haiku", "Claude Code · Haiku"), Triple("codex", "gpt-6.2-sol", "Codex · GPT-6.2 Sol"), Triple("codex", "gpt-6.2-astra", "Codex · GPT-6.2 Astra"),
        Triple("codex", "gpt-6.1-terra", "Codex · GPT-6.1 Terra"), Triple("codex", "gpt-6.1-sol", "Codex · GPT-6.1 Sol"), Triple("codex", "gpt-6-astra", "Codex · GPT-6 Astra"),
        Triple("codex", "gpt-6-sol", "Codex · GPT-6 Sol"), Triple("codex", "gpt-6-luna", "Codex · GPT-6 Luna"), Triple("agy", "gemini-4-neon", "Antigravity · Gemini 4 Neon"),
        Triple("agy", "gemini-4-hydrogen", "Antigravity · Gemini 4 Hydrogen"), Triple("agy", "gemini-4-carbon", "Antigravity · Gemini 4 Carbon"),
        Triple("agy", "gemini-4-argon", "Antigravity · Gemini 4 Argon"), Triple("agy", "claude-opus-5-5", "Antigravity · Claude Opus 5.5"),
        Triple("agy", "claude-sonnet-5-5", "Antigravity · Claude Sonnet 5.5"),
    )

    /** 几类和 cca 给的说法（route.rs 的 KINDS） */
    private val kinds = listOf(
        "code" to "改代码、跑测试", "review" to "只读代码（审查、找问题）", "text" to "纯文字（写、改、翻译、总结、抽取）",
        "research" to "要联网查", "vision" to "看图、读 PDF", "reason" to "推理、算法",
    )

    /** cca 默认的偏好表（2026-12-10 定的：改代码先 Fable、Opus，纯文字先 Gemini 4 Carbon） */
    val defaultRoute: Map<String, List<String>> = mapOf("code" to listOf("claude:fable", "claude:opus"), "text" to listOf("agy:gemini-4-carbon"))

    /** 偏好表（mine：演示里改过的，null 是 cca 默认的） */
    fun route(mine: Map<String, List<String>>?): SwarmRoute {
        val all = choices.mapNotNull { SwarmRouteChoice.of(it.first, it.second, it.third) }
        val table = mine ?: defaultRoute
        return SwarmRoute.of(
            mine != null, "2026-12-10", false,
            kinds.map { (k, text) -> SwarmRouteKind.of(k, text, (table[k] ?: emptyList()).mapNotNull { s -> all.firstOrNull { it.spec == s } }) },
            all,
        )
    }
}

/**
 * 演示的「新建会话」（iPhone 的 DemoLaunch）：工作室的 Mac mini 上写好了三个模板（两个能带开场白，第一个带着「协作」；Codex 的那个写了文件夹，另外两个
 * 起的时候选项目），起的时候挑账号（Claude Code 的有工作、备用、API 三个，Codex 的只有个人：替人选好），选好了由谁评审的能打开「并行评审」，
 * MacBook Air 的启动器不在线、cca 是旧版的
 */
object DemoLaunch {
    /** 起的时候能选的项目：两个授权目录，近来开过会话的四个在前（和演示的会话、用量里的那几个目录对得上） */
    val projects = LaunchProjects(
        roots = listOf("~/Projects", "~/srv"),
        dirs = listOf(
            "~/Projects/site", "~/srv/billing", "~/srv/api", "~/Projects/docs",
            "~/Projects", "~/Projects/blog", "~/Projects/design", "~/Projects/ios-app", "~/Projects/playground", "~/Projects/scripts",
            "~/srv", "~/srv/deploy", "~/srv/migrate", "~/srv/search",
        ),
        recent = 4,
    )

    /** 起会话时能打开并行评审的（启动器的说明里的 rv）：照这台电脑的状态里选着的，换了、去掉了跟着变；旧版的 cca 没有 */
    fun reviews(st: HostStatus): Map<String, String>? =
        if (!st.reviewPerSession) null
        else st.reviewers.mapNotNull { b -> (b.reviewer as? HostReviewer.Account)?.let { b.tool to it.tool } }.toMap()

    fun launcher(p: Peer, reviews: Map<String, String>? = null): HostLauncher? = when (p.pid.take(2)) {
        "a1" -> HostLauncher(
            "f1".repeat(16),
            LauncherInfo(
                p.name,
                listOf(
                    LaunchTemplate(
                        "0a1b2c3d", "0123456789abcdef", "修 bug", "claude", "启动时选账号", "", "启动时选项目", "--append-system-prompt '说中文'",
                        line = true, model = "opus", effort = "high",
                        swarm = LaunchSwarm(
                            3,
                            listOf(LaunchSwarm.Account("codex", "个人"), LaunchSwarm.Account("claude", "备用"), LaunchSwarm.Account("claude", "API")),
                        ),
                        pick = true,
                    ),
                    LaunchTemplate("1b2c3d4e", "123456789abcdef0", "整理笔记", "codex", "个人", DemoAccounts.aid(2), "~/notes", "", line = true, fast = true),
                    LaunchTemplate("2c3d4e5f", "23456789abcdef01", "先写方案", "claude", "启动时选账号", "", "启动时选项目", "--permission-mode plan", line = false, pick = true),
                ),
                accounts = listOf(
                    LaunchAccount(DemoAccounts.id(1), "claude", "工作", DemoAccounts.aid(1)),
                    LaunchAccount(DemoAccounts.id(3), "claude", "备用", DemoAccounts.aid(3)),
                    LaunchAccount(DemoAccounts.id(7), "claude", "API"),
                    LaunchAccount(DemoAccounts.id(2), "codex", "个人", DemoAccounts.aid(2)),
                ),
                reviews = reviews,
                canManage = true,
                canResume = true,
            ),
            online = true,
        )
        "b2" -> HostLauncher(
            "f2".repeat(16),
            LauncherInfo(
                p.name,
                listOf(LaunchTemplate("3d4e5f60", "3456789abcdef012", "写周报", "claude", "账号 2", DemoAccounts.aid(4), "~/Documents", "", line = true)),
                accounts = listOf(LaunchAccount(DemoAccounts.id(4), "claude", "账号 2", DemoAccounts.aid(4))),
            ),
            online = false,
        )
        else -> null
    }
}
