// 界面上的文字（ios/App/Texts.swift、CostTexts.swift 里会话列表、配对用到的那几个）：说法照 iPhone 的（iPhone 照 Mac App），
// 照实说、不用比喻，简短；改了这里对着 iPhone 的同名函数看（.claude/rules/android-app.md）
package com.cca.remote.ui

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.BoardEntry
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerPaths
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SwarmRoute
import com.cca.remote.kit.SwarmRouteChoice
import com.cca.remote.kit.SwarmRouteKind
import com.cca.remote.kit.SwarmTurn
import com.cca.remote.kit.UsageText
import java.time.Instant
import java.time.ZoneId
import java.time.temporal.ChronoUnit
import kotlin.math.roundToLong

object Texts {
    fun nonEmpty(s: String?): String? = s?.takeIf { it.isNotBlank() }

    /** 会话里跑的是哪个程序（终端里的程序名 Claude Code、Codex、Antigravity；说账号、额度用模型名） */
    fun cliProduct(tool: String): String? =
        when (tool) {
            "claude" -> "Claude Code"
            "codex" -> "Codex"
            "agy" -> "Antigravity"
            "" -> null
            else -> tool
        }

    /** 一个会话的名字：「Claude Code · 工作」 */
    fun sessionTitle(s: SessionInfo): String = listOfNotNull(cliProduct(s.tool), nonEmpty(s.name)).joinToString(" · ")

    /** 说明里什么都没写的：会话编号的前 8 位 */
    fun sessionTitle(s: RemoteSession): String = nonEmpty(sessionTitle(s.info)) ?: s.sid.take(8)

    /** 会话叫什么（Mac App 的 remoteName）：起了别名的是别名，没起的是 sessionTitle（程序 · 账号，都没有的是编号的前 8 位） */
    fun sessionName(s: RemoteSession): String = nonEmpty(s.info.alias) ?: sessionTitle(s)

    /** 起了别名的会话名字后面再写的那一截：是哪个程序、哪个账号（Mac App 列表里别名后面灰着的那一段）；没起别名的是 null */
    fun sessionAside(s: RemoteSession): String? = if (nonEmpty(s.info.alias) == null) null else nonEmpty(sessionTitle(s.info))

    /** 会话的第二行：「~/srv/api · 已运行 2 小时 · 本次 $1.25 · 另有 1 处接入」。cents 是这次花了多少，不知道是 null */
    fun sessionDetail(s: RemoteSession, now: Double, cents: Long? = null): String {
        val parts = ArrayList<String>()
        nonEmpty(s.info.cwd)?.let { parts += it }
        if (s.info.since > 0) parts += "已运行 " + span(now - s.info.since)
        if (cents != null) parts += "本次 " + money(cents)
        if (s.viewers > 0) parts += "另有 " + s.viewers + " 处接入"
        return parts.joinToString(" · ")
    }

    fun span(seconds: Double): String {
        val m = (maxOf(seconds, 0.0) / 60).toLong()
        if (m < 1) return "不到 1 分钟"
        if (m < 60) return "$m 分钟"
        val h = m / 60
        val mm = m % 60
        if (h < 24) return if (mm > 0) "$h 小时 $mm 分" else "$h 小时"
        val d = h / 24
        val hh = h % 24
        return if (hh > 0) "$d 天 $hh 小时" else "$d 天"
    }

    fun agoPhrase(seconds: Double): String {
        val m = (maxOf(seconds, 0.0) / 60).toLong()
        if (seconds < 60) return "刚刚"
        if (m < 60) return "$m 分钟前"
        if (m < 1440) return (m / 60).toString() + " 小时前"
        return (m / 1440).toString() + " 天前"
    }

    /** 配对过的电脑的第三行：「cca 3.8.0（有新版本 3.8.1）· 只看」（那台电脑放上来的；旧版的 cca 不放版本、权限，是 null） */
    fun peerHost(st: HostStatus?): String? {
        st ?: return null
        val parts = ArrayList<String>()
        st.ccaVersion?.let { v ->
            val update = st.update?.let { if (it.contains("-beta.")) "（有新的测试版 $it）" else "（有新版本 $it）" } ?: ""
            parts += "cca $v$update"
            if (isPrivateVersion(v)) parts += "私有版"
        }
        if (st.allow == "view") parts += "只看" else if (st.allow == "control") parts += "可以操作"
        if (st.manage) parts += "可以远程管理"
        if (st.canResume) parts += "可以续接会话"
        return if (parts.isEmpty()) null else parts.joinToString(" · ")
    }

    /** 配对过的电脑那一行下面：这台手机现在经服务器的哪个入口连它（请求走的那个，还没记过就看远程会话的连接走的）；直接连着的不说 */
    fun peerEntry(p: ServerPaths?): String? = (p?.api ?: p?.relay)?.let { "这台手机现在经入口 $it 连接服务器" }

    /** 这个 App 有新版本（会话列表上面的提示条；AppState.appUpdate：配对的电脑上的 cca 说的） */
    fun appUpdate(v: String): String = "App 有新版本 $v"

    const val appUpdateHint = "在浏览器里下载新的安装包，打开它安装即可，配对和设置都会保留。"

    /** 设置的「关于」里：有新版本时 */
    fun appDownload(v: String): String = "下载新版本 $v"

    /** 配对过的电脑的第二行：「昨天 09:12 配对 · 示例 Team」 */
    fun peerDetail(p: Peer, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
        listOfNotNull(pastTime(p.at, now, zone) + " 配对", p.team).joinToString(" · ")

    /** 私有版的版本号：公开版的后面多一段编号（X.Y.Z.1、X.Y.Z-beta.N.1） */
    fun isPrivateVersion(v: String): Boolean {
        val parts = v.split("-beta.")
        return if (parts.size == 2) parts[1].contains('.') else parts[0].split('.').size == 4
    }

    // ---- 时间、金额（CostTexts.swift）

    /** 过去的一个时刻：今天的写钟点，昨天的「昨天 15:00」，一周以内「周四 15:00」，再早写日期 */
    fun pastTime(epoch: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String {
        val days = ChronoUnit.DAYS.between(day(epoch, zone), day(now, zone))
        if (days <= 0) return UsageText.clock(epoch, zone)
        if (days == 1L) return "昨天 " + UsageText.clock(epoch, zone)
        if (days < 7) return UsageText.weekdayTime(epoch, zone)
        return dayText(epoch, now, zone)
    }

    /** 「11 月 3 日」（不是今年的带年份：「2025 年 10 月 3 日」） */
    fun dayText(epoch: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String {
        val d = day(epoch, zone)
        val text = d.monthValue.toString() + " 月 " + d.dayOfMonth + " 日"
        return if (d.year == day(now, zone).year) text else d.year.toString() + " 年 " + text
    }

    private fun day(epoch: Double, zone: ZoneId) = Instant.ofEpochMilli((epoch * 1000).toLong()).atZone(zone).toLocalDate()

    /** 金额（美分）：0 写 $0，不到 100 美元带两位小数（$12.35），再大取整、加千分位（$123、$1,235） */
    fun money(cents: Long): String {
        if (cents <= 0) return "$0"
        if (cents < 10000) return "$" + "%d.%02d".format(cents / 100, cents % 100)
        return "$" + grouped((cents / 100.0).roundToLong())
    }

    /** 整数加千分位：1,234,567 */
    fun grouped(n: Long): String {
        val digits = if (n < 0) (-n).toString() else n.toString()
        val out = StringBuilder()
        for ((i, ch) in digits.withIndex()) {
            if (i > 0 && (digits.length - i) % 3 == 0) out.append(',')
            out.append(ch)
        }
        return (if (n < 0) "-" else "") + out
    }

    // ---- 会话列表

    /**
     * 没有会话时那句话：电脑上「远程会话」的开关关着时，终端里启动的会话接不上（远程启动的照样接得上）。launch：能在这台电脑上新建会话；
     * manage：能请它打开远程会话（那台电脑让这台手机远程管理：AppState.manageable）
     */
    fun noSessions(launch: Boolean, remoteOff: Boolean, manage: Boolean = false): String {
        if (remoteOff) {
            return "暂无可接入的会话。" + (if (launch) "点「新建会话」在电脑上启动一个；" else "") +
                "电脑上「远程会话」的开关关着，在终端里启动的会话接不上：" +
                (if (manage) "点下面的「打开远程会话」（或在电脑上运行 cca remote on）。" else "先在电脑上打开它（或运行 cca remote on）。")
        }
        return if (launch) {
            "暂无可接入的会话。点「新建会话」在电脑上启动一个，或在电脑的终端里用 cca 启动。"
        } else {
            "暂无可接入的会话。在电脑的终端里用 cca 启动一个（例如 cca @账号），就会显示在这里。"
        }
    }

    /** 没列出会话：一台电脑所在的服务器没问到 */
    fun listFailure(code: String): String =
        when (code) {
            "pin" -> "服务器证书与配对时的不一致"
            "unreachable" -> "无法连接服务器"
            "denied", "unknown_device" -> "服务器不再识别这台手机，配对可能已取消"
            "no_key" -> "手机上缺少这个配对的密钥，请重新配对"
            "rate", "busy" -> "服务器繁忙"
            "clock" -> "手机时间与服务器相差太多"
            "old_server" -> "对方的服务器版本太旧，看不了共享的会话"
            // Android 才有的（Store.kt）：密钥库出错、App 自己的目录写不了
            "keystore" -> "无法使用系统的密钥库，请重启手机后再试"
            "store" -> "无法保存配对信息，存储空间可能已满"
            else -> "查询失败（$code）"
        }

    // ---- 配对

    /** 配对没成：RemoteFailure 的 code → 一句话。share：打开的是别人共享会话的链接 */
    fun pairFailure(code: String, share: Boolean = false): String {
        if (share) return openShareFailure(code)
        return when (code) {
            "pin" -> "服务器证书与二维码不符，可能连到了其他服务器。请换个网络重新扫码；如果仍然不行，请联系服务器的管理员。"
            "unreachable" -> "无法连接服务器。请检查网络后重新扫码。"
            "no_pairing" -> "二维码已使用或已过期。请在电脑上重新点「和手机配对…」，扫描新的二维码。"
            "no_answer" -> "电脑无响应。请确认电脑上的配对窗口仍然开着，然后重新点「和手机配对…」并扫码。"
            "bad_peer" -> "验证失败，未完成配对。请重新扫码。"
            "rate", "busy" -> "服务器繁忙，请稍后再试。"
            // iPhone 写的是「设置」→「通用」→「日期与时间」；Android 各家的设置不一样，只说打开自动设置
            "clock" -> "手机时间与服务器相差太多。请在系统设置的「日期和时间」中打开自动设置。"
            "edges" -> "配对的设备已达上限（每台最多 16 个）。请先在电脑上取消不用的配对。"
            "mismatch" -> "两端的配对信息不一致，未完成配对。请在电脑上重新点「和手机配对…」并扫码。"
            "full" -> "服务器存储已满，请联系服务器的管理员。"
            // Android 才有的（Store.kt）：密钥库出错、App 自己的目录写不了
            "keystore" -> "无法使用系统的密钥库保存配对的密钥。请重启手机后重新扫码。"
            "store" -> "无法保存配对信息（存储空间可能已满）。请清理空间后重新扫码。"
            else -> "配对失败（$code），请重新扫码。"
        }
    }

    /** 共享的链接没能打开：一个链接只能用一次，失败了大多要请对方再给一个 */
    private fun openShareFailure(code: String): String =
        when (code) {
            "pin" -> "服务器证书与链接里的不符，可能连到了其他服务器。请换个网络再试；如果仍然不行，请让对方联系服务器的管理员。"
            "unreachable" -> "无法连接服务器。请检查网络后重新扫码。"
            "no_pairing" -> "链接已使用或已过期（10 分钟内有效，只能一台设备打开）。请让对方再给一个。"
            "no_answer" -> "对方的电脑无响应。请让对方再给一个链接。"
            "bad_peer", "mismatch" -> "验证失败，没有打开。请让对方再给一个链接。"
            "shares" -> "对方共享的已达上限。请让对方先停止几个，再给一个链接。"
            "their_shares" -> "共享给这台手机的会话已达上限。请先去掉几个不看的，再让对方给一个链接。"
            "full" -> "服务器存储已满，请让对方联系服务器的管理员。"
            "rate", "busy", "clock" -> pairFailure(code)
            // Android 才有的（Store.kt）：密钥库出错、App 自己的目录写不了
            "keystore" -> "无法使用系统的密钥库保存共享的密钥。请重启手机，再让对方给一个链接。"
            "store" -> "无法保存共享的信息（存储空间可能已满）。请清理空间，再让对方给一个链接。"
            else -> "没能打开（$code）。请让对方再给一个链接。"
        }

    const val notPairLink = "这不是 cca 的配对链接或共享链接。要配对电脑，请在电脑上点「和手机配对…」，然后用本 App 扫描二维码。"
    const val notPairCode = "这不是 cca 的配对二维码或共享二维码。要配对电脑，请在电脑上点「和手机配对…」，扫描显示的二维码。"

    // ---- 终端

    /**
     * 终端标题下面那一行：哪台电脑、哪个 Team、文件夹、会话的内容简介（三种工具一样：TermUi.topic）；演示模式时最前面写着「演示模式」。
     * 起了别名的（标题写的是别名）先写是哪个程序、哪个账号
     */
    fun terminalPlace(peer: Peer, session: RemoteSession, topic: String, demo: Boolean): String =
        listOfNotNull(
            if (demo) "演示模式" else null,
            sessionAside(session),
            peer.name,
            peer.team?.let { "「" + it + "」" },
            nonEmpty(session.info.cwd),
            nonEmpty(topic),
        ).joinToString(" · ")

    /** 没改成名（RemoteClient.rename 的 RemoteFailure）：等不到回话多半是电脑上的 cca 还是旧版、会话刚结束 */
    fun renameFailure(code: String): String =
        when (code) {
            "timeout" -> "电脑没有回应。会话可能刚结束，或电脑上的 cca 需要更新到最新版"
            "bad_ask" -> "别名太长了"
            "cancelled" -> "已取消等待"
            "pin", "unreachable", "denied", "unknown_device", "no_key", "rate", "busy", "clock" -> listFailure(code)
            else -> closed(code)
        }

    /** 图片没贴上（ImagePaste：这一头没送出去的、宿主说没贴上的），和电脑上 cca remote attach 弹的那一条说法一样 */
    fun pasteFailure(r: ImagePaste): String =
        when (r) {
            ImagePaste.Pasted -> "已贴上图片"
            ImagePaste.Big -> "图片太大了（最大 10 MB）"
            ImagePaste.Kind -> "只能贴 PNG、JPEG、GIF、WebP 的图片"
            ImagePaste.Tool -> "这个会话里的程序不收图片"
            ImagePaste.Save -> "那台机器上存不下这张图片"
            ImagePaste.Offline -> "这个终端现在贴不了图片"
        }

    /** 结束会话之前问的那一句的说明；多账号协作的：结束领队就是结束整个协作（cca 结束它的全部队员），队员的改动都留着 */
    fun endSessionWarning(s: RemoteSession): String =
        (cliProduct(s.info.tool)?.let { "电脑上的 " + it + " 会被关掉" } ?: "电脑上的这个程序会被关掉") + "，和关掉它的终端一样；没有保存的内容会丢失。" +
            when (s.info.swarm?.worker) {
                true -> "它是多账号协作的队员：它的 worktree、分支和对话都留着，领队会看到它结束了。"
                false -> "它是多账号协作的领队：队员会一起结束，它们的 worktree、分支和对话都留着。"
                null -> ""
            }

    // ---- 多账号协作（说法照 Mac App 的 swarmTurn、swarmTurnHelp、swarmSummary，和 iPhone 的同名几个一字不差）

    /** 队员这一轮怎么样了（会话那一行里的标签）；宿主没说的（旧版的）、认不出的当在干活 */
    fun swarmTurn(t: SwarmTurn?): String =
        when (t?.state) {
            SwarmTurn.State.Starting -> "刚起来"
            SwarmTurn.State.Done -> "做完了"
            SwarmTurn.State.Ask -> "在等你"
            SwarmTurn.State.Failed -> if (t?.limit == true) "额度用完" else "出错了"
            SwarmTurn.State.Ended -> t?.code?.let { "已退出（" + it + "）" } ?: "已退出"
            SwarmTurn.State.Working, null -> "在干活"
        }

    /** 读屏念的：这个状态是什么意思、该谁做什么（Mac App 标签的悬停说明） */
    fun swarmTurnHelp(t: SwarmTurn?): String =
        when (t?.state) {
            SwarmTurn.State.Starting -> "队员刚起来，正要开始领队派的活"
            SwarmTurn.State.Done -> "这一轮做完了，等领队看回复、派下一步"
            SwarmTurn.State.Ask -> "在等你确认（跑命令这类）：接入它的会话去点，领队不能替你点"
            SwarmTurn.State.Failed ->
                if (t?.limit == true) {
                    "这个账号的额度用完了，队员停下了：由领队决定换个账号接着做，还是等额度恢复"
                } else {
                    "这一轮出错停下了：领队会看到，接入它的会话可以看出了什么错"
                }
            SwarmTurn.State.Ended -> "队员里的程序已经退出"
            SwarmTurn.State.Working, null -> "队员在干活"
        }

    /**
     * 一次协作的第一行（领队；领队不在列表里时是第一个队员）里的那一句（Mac App 的 swarmSummary）：「2 个队员 · 1 个在等你 · 1 个做完了」
     * （0 的不写）；领队不在列表里（它只在电脑上启动它的终端里，或者经别的配对）时先说一句
     */
    fun swarmSummary(workers: List<SwarmTurn?>, lead: Boolean = true): String {
        val parts = if (lead) mutableListOf<String>() else mutableListOf("领队不在列表里")
        if (workers.isEmpty()) return (parts + "还没有队员").joinToString(" · ")
        parts.add(workers.size.toString() + " 个队员")
        val ask = workers.count { it?.state == SwarmTurn.State.Ask }
        if (ask > 0) parts.add(ask.toString() + " 个在等你")
        val limited = workers.count { it?.limit == true }
        if (limited > 0) parts.add(limited.toString() + " 个额度用完")
        val failed = workers.count { it?.state == SwarmTurn.State.Failed && it?.limit != true }
        if (failed > 0) parts.add(failed.toString() + " 个出错了")
        val done = workers.count { it?.state == SwarmTurn.State.Done }
        if (done > 0) parts.add(done.toString() + " 个做完了")
        return parts.joinToString(" · ")
    }

    // ---- 多账号协作的看板、判别器（说法照 Mac App 的 swarmBoard…、swarmRoute…，和 iPhone 的同名几个一字不差）

    /** 「看板」那一页开头的说明 */
    const val swarmBoardAbout = "领队派的活、队员每一轮的结果（cca 自动贴）、判别器的建议和成员之间说的话。每个会话里的程序都看得到别人新贴的；这里只能看，要说的跟领队说。"
    const val swarmBoardEmpty = "看板上还没有记录：领队派活、队员做完一轮时 cca 会贴上来"

    /** 看板上一条是谁的：判别器的建议写「判别器」，领队写「领队」，队员是 cca 给的叫法（名字加程序名、模型） */
    fun swarmBoardWho(e: BoardEntry): String {
        if (e.kind == BoardEntry.Kind.Route) return "判别器"
        return if (e.byLead) "领队" else e.who
    }

    /** 看板上一条是什么 */
    fun swarmBoardKind(k: BoardEntry.Kind): String =
        when (k) {
            BoardEntry.Kind.Task -> "派活"
            BoardEntry.Kind.Result -> "结果"
            BoardEntry.Kind.Route -> "建议"
            BoardEntry.Kind.Post -> "留言"
        }

    /** 给谁的（看板上的名字：领队是 lead） */
    fun swarmBoardTo(name: String): String = if (name == BoardEntry.lead) "领队" else name

    /** 长按菜单里「看板」下面那一句：有几条 */
    fun swarmBoardHint(n: Long): String = if (n > 0) n.toString() + " 条：派的活、每一轮的结果、判别器的建议" else "派的活、每一轮的结果、判别器的建议"

    /** 更早的没给的（手机上一次最多给最新的 60 条） */
    fun swarmBoardMore(n: Long): String = "更早的 " + n + " 条没显示"

    /** 电脑回的看板、偏好表看不懂（两边的版本对不上） */
    const val swarmUnreadable = "电脑回的内容无法识别，请把本 App 和电脑上的 cca 都更新到最新版"

    /** 「判别器」那一页开头的说明 */
    const val swarmRouteAbout = "领队派活时，cca 照这张表、圈定账号的套餐和额度、上次的模型检测和电脑上做过的同类活，说这件活交给哪个工具、哪个模型合适；可能被 Claude 的 safeguards 拦下的活（领队说的，或者这次协作里同一类的活被拦过）不推荐 Claude 的模型。只是建议：用哪个账号还是领队点。"
    const val swarmRouteJudge = "还设了外部判别器（config.json 的 swarm_judge，只能在电脑的终端里改）：先问它，10 秒没回、出错时照这张表。"

    /** 偏好表是谁的 */
    fun swarmRouteWhose(r: SwarmRoute): String = if (r.custom) "你改过的" else (r.defaultSince?.let { "cca 默认的（" + it + " 定的）" } ?: "cca 默认的")

    /** 改一类时一个都没挑 */
    const val swarmRouteUnranked = "不排先后：只看能不能用、额度和电脑上做过的同类活"

    /** 一类先后列的模型：「Claude Code · Fable、Claude Code · Opus」，空的是「不排先后」 */
    fun swarmRouteModels(models: List<SwarmRouteChoice>): String = if (models.isEmpty()) "不排先后" else models.joinToString("、") { it.label }

    /** 改好了一类（和电脑上 cca swarm route --set 说的一样）：「判别器的偏好表：「只读代码（审查、找问题）」（review）先 Codex · GPT-6.2 Sol、Claude Code · Opus」 */
    fun swarmRouteSaved(k: SwarmRouteKind): String =
        "判别器的偏好表：「" + k.text + "」（" + k.kind + "）" + (if (k.models.isEmpty()) "不排先后" else "先 " + k.models.joinToString("、") { it.label })

    /** 回到 cca 默认的了（和 cca swarm route --reset 说的一样） */
    fun swarmRouteReset(r: SwarmRoute): String = "判别器的偏好表回到 cca 默认的了" + (r.defaultSince?.let { "（" + it + " 定的）" } ?: "")

    /** 终端那一页顶上的那句话：连接的状态（接着时没有） */
    fun linkState(s: Attachment.State): String? =
        when (s) {
            Attachment.State.Connecting -> "正在接入…"
            Attachment.State.Open -> null
            Attachment.State.Retrying -> "连接已断开，正在重新连接…"
            is Attachment.State.Closed -> closed(s.why)
        }

    fun closed(why: String): String =
        when (why) {
            "detached" -> "已断开，会话仍在电脑上运行"
            "ended" -> "会话已结束"
            "gone" -> "找不到这个会话（可能已结束）"
            "unpaired" -> "对方已取消配对，无法接入"
            "unshared" -> "对方不再共享这个会话了（停止了、到时间了，或者会话结束了）"
            "gave_up" -> "连接已断开，重新连接失败"
            "refused" -> "电脑不允许这台手机接入这个会话"
            "version" -> "两边的 cca 版本不兼容，请都更新到最新版"
            "auth" -> "无法确认对方是配对的电脑，已断开（未发送任何内容）"
            "nohost" -> "电脑暂时没有连接服务器"
            "unreachable" -> "无法连接服务器的数据端口"
            "busy", "rate", "sessions" -> "服务器繁忙，请稍后再试"
            "ticket" -> "服务器拒绝了这次接入，请重试"
            else -> "接入失败（" + why + "）"
        }

    /** 会话自己退出、退出码不是 0 的 */
    fun exited(code: Int): String = "会话已结束（退出码 " + code + "）"

    // Android 才有的：终端用系统的 WebView 画（xterm.js），没有、太旧的画不了
    const val webViewMissing = "这台手机上没有可用的 Android System WebView，无法显示终端。请在系统设置的应用列表中启用它，或在应用商店中安装后再试。"

    fun webViewOld(version: String, need: Int): String =
        "这台手机上的 Android System WebView 版本太旧（" + version + "），无法显示终端。请在应用商店中把它更新到 " + need + " 或更高的版本后再试。"
}
