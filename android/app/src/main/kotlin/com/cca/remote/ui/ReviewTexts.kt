// 并行评审的字（ios/App/ReviewTexts.swift）：远程管理菜单里的「并行评审」、「会话与评审」页的「评审导图」「并行评审怎么用」和会话那几行里的评审、
// 「新建会话」里打开它的开关、终端上面等着定的意见那一排。说法照 iPhone 的同名几个（iPhone 照 Mac App 的 ReviewTexts.swift），一字不差。写成 Texts 的扩展：
// 用的时候是 Texts.xxx。
// perSession：那台电脑的 HostStatus.reviewPerSession（4.1.28 起选好的只管由谁评审，启动时打开了的会话才评审）；false 是旧版 cca 的说法（选了以后
// 新启动的会话都评审）。
package com.cca.remote.ui

import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostReview
import com.cca.remote.kit.HostReviewRound
import com.cca.remote.kit.HostReviewTalk
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostReviewerKnobs
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.Review
import com.cca.remote.kit.ReviewDecision
import com.cca.remote.kit.ReviewResult
import com.cca.remote.kit.SessionReviewed

// ---- 请谁评审、用什么模型（宿主的 reviewer）

/** 一个选项：哪种账号、叫什么；没登录的注明（选了也评不了）（Mac 的 Texts.reviewerChoice） */
fun Texts.reviewerChoice(a: AccountStatus): String = toolName(a.tool) + " · " + a.name + (if (a.login == "logged_out") "（未登录）" else "")

/** 选着的账号不在这台手机看得到的账号里：别的 Team 的、删掉了的（Mac 的 Texts.reviewerGone）；别的是 null */
fun Texts.reviewerOther(r: HostReviewer): String? =
    when (r) {
        is HostReviewer.Hidden -> toolName(r.tool) + " 的账号（这台手机看不到）"
        is HostReviewer.Gone -> toolName(r.tool) + " 的账号（已不在列表中）"
        is HostReviewer.Off, is HostReviewer.Account -> null
    }

/** 菜单里「并行评审」下面那一行：现在请的是谁、用什么模型（旧版的 cca、看不到的账号没有模型） */
fun Texts.reviewerNow(r: HostReviewer, accounts: List<AccountStatus>, knobs: HostReviewerKnobs? = null): String {
    val id = r.accountID ?: return reviewerOther(r) ?: "关闭"
    val used = knobs?.let { reviewerKnobs(it.now.model, it.now.effort, it.now.fast) } ?: ""
    return listOf(accounts.firstOrNull { it.id == id }?.let { reviewerChoice(it) } ?: "已打开", used).filter { it.isNotEmpty() }.joinToString(" · ")
}

/** 选之前先说清楚的那一句（tool：评哪种工具的会话） */
fun Texts.reviewerNote(tool: String = "claude", perSession: Boolean): String {
    val who = cliProduct(tool) ?: tool
    return (if (perSession) "启动时打开了并行评审的 " + who + " 会话，" else who + " ") + "每做完一轮请它看一遍，做很久的一轮中途也看：对话会发给这个账号的服务商，用它的额度"
}

/** 三种工具的会话各选一份时（宿主的 reviewers）一份的叫法：评哪种工具的会话（Mac 的 Texts.reviewerFor） */
fun Texts.reviewerFor(reviewed: String): String = (cliProduct(reviewed) ?: reviewed) + " 的会话"

/** 这种工具的会话不请评审（Mac 的 Texts.reviewerOff） */
val Texts.reviewerOff: String get() = "不评审"

/** 「⋯」里「并行评审」下面那一行，三种工具的会话各选一份时：哪几种选好了评审账号（旧版的 cca 选了就开着：有评审）；都没选是「还没选评审账号」（「关闭」） */
fun Texts.reviewerSummary(blocks: List<HostToolReviewer>, perSession: Boolean): String {
    val on = blocks.filter { it.reviewer != HostReviewer.Off }.map { cliProduct(it.tool) ?: it.tool }
    if (on.isEmpty()) return if (perSession) "还没选评审账号" else "关闭"
    return on.joinToString("、") + (if (perSession) " 的会话选好了评审账号" else " 的会话有评审")
}

/** 选的账号当不了这种工具的会话的评审（MANAGED 的 unsupported：同一种工具的、认不出的） */
fun Texts.reviewerUnsupported(tool: String): String {
    val can = HostReviewer.tools(tool).map { toolName(it) }
    return if (can.isEmpty()) "这个账号不能当评审" else "这个账号不能当评审（只有 " + can.joinToString("、") + " 账号可以）"
}

/** 「模型」「思考强度」的选项：默认的注明；null 是没另外设（第三方 API 账号） */
fun Texts.reviewerOption(value: String?, usual: String?): String = (value ?: "照账号自己的设置") + (if (value == usual) "（默认）" else "")

fun Texts.reviewerFast(on: Boolean, usual: Boolean): String = (if (on) "开" else "关") + (if (on == usual) "（默认）" else "")

/** 「gpt-6.3-astra · xhigh · Fast」 */
fun Texts.reviewerKnobs(model: String?, effort: String?, fast: Boolean): String = listOfNotNull(model, effort, if (fast) "Fast" else null).joinToString(" · ")

/** 评审导图顶上一台电脑的那一行：现在请谁、用什么模型（Mac 的 Texts.reviewerNow；旧版的 cca：只有 Claude Code 的会话那一份） */
fun Texts.reviewerLine(r: HostReviewer, accounts: List<AccountStatus>, knobs: HostReviewerKnobs?): String =
    when (r) {
        is HostReviewer.Off -> reviewerAllOff(perSession = false)
        is HostReviewer.Gone -> "现在请的是 " + toolName(r.tool) + " 的账号，已不在列表中：换一个，或者关掉。"
        is HostReviewer.Hidden -> "现在请的是 " + toolName(r.tool) + " 的账号，这台手机看不到是哪个。"
        is HostReviewer.Account -> {
            val a = accounts.firstOrNull { it.id == r.id }
            if (a == null) {
                "现在请的是 " + toolName(r.tool) + " 的账号，这台手机看不到是哪个。"
            } else {
                "现在请 " + toolName(r.tool) + " · " + a.name + " 评审" + reviewerUsed(knobs)
            }
        }
    }

/** 三种工具的会话各选一份时那一行里的一句（Mac 的 Texts.reviewerNow(for:)）：「Codex 的会话请 Claude · 工作 评审，用 opus · high。」 */
fun Texts.reviewerLine(reviewed: String, r: HostReviewer, accounts: List<AccountStatus>, knobs: HostReviewerKnobs?): String {
    val who = reviewerFor(reviewed)
    return when (r) {
        is HostReviewer.Off -> who + "不评审。"
        is HostReviewer.Gone -> who + "请的是 " + toolName(r.tool) + " 的账号，已不在列表中：换一个，或者关掉。"
        is HostReviewer.Hidden -> who + "请的是 " + toolName(r.tool) + " 的账号，这台手机看不到是哪个。"
        is HostReviewer.Account -> {
            val a = accounts.firstOrNull { it.id == r.id }
            if (a == null) {
                who + "请的是 " + toolName(r.tool) + " 的账号，这台手机看不到是哪个。"
            } else {
                who + "请 " + toolName(r.tool) + " · " + a.name + " 评审" + reviewerUsed(knobs)
            }
        }
    }
}

/** 哪一份都没选（Mac 的 Texts.reviewerAllOff） */
fun Texts.reviewerAllOff(perSession: Boolean): String =
    if (perSession) "还没选由谁评审：选好以后，启动会话时可以打开并行评审。" else "并行评审关着：新启动的会话不会评审。"

/** 选好了的那几句后面的一句（perSession；Mac 的 Texts.reviewerWhen） */
val Texts.reviewerWhen: String get() = "只评启动时打开了并行评审的会话。"

/** 「，用 gpt-6.3-astra · xhigh · Fast。」；旧版的 cca、看不到的账号没给模型时只有句号 */
private fun Texts.reviewerUsed(knobs: HostReviewerKnobs?): String =
    knobs?.let { "，用 " + reviewerKnobs(it.now.model ?: "账号自己的模型", it.now.effort, it.now.fast) + "。" } ?: "。"

// ---- 启动会话时打开（「新建会话」：LaunchAsk 的 review）

val Texts.reviewLaunch: String get() = "并行评审"

/** 开关下面的一句：由谁评审（电脑只说选好的是哪种工具的账号）、对话会发给它。lead：起的会话当领队（只评领队，队员没有评审）（Mac 的 Texts.reviewLaunchNote） */
fun Texts.reviewLaunchNote(tool: String, lead: Boolean = false): String =
    (if (lead) "领队" else "") + "每做完一轮，请电脑上选好的 " + toolName(tool) + " 账号看一遍，做很久的一轮中途也看：对话会发给它，用这个账号的额度。只对这次启动的会话生效。"

// ---- 评审导图（宿主的 reviews）

val Texts.sessionsViewUsage: String get() = "用量"
val Texts.sessionsViewMap: String get() = "评审导图"

val Texts.reviewMapSubtitle: String
    get() = "各台电脑上最近评审过的会话，最后评审的在前；记录只在那台电脑上，没有对话和意见的内容。"

val Texts.reviewMapTip: String
    get() = "上面是评审过的会话（Claude Code、Codex 或 Antigravity 的），下面连着的是请过的评审：每张卡片是评审的一个对话，换了账号、对话太长时会另起一个。" +
        "圆点是最后几次的结果，点击卡片查看各是什么时候、有几条。"

/** 一个评过的会话都没有时（on：有一种工具的会话选了评审）。手机分不出是没有还是电脑上的 cca 太旧，两样一起说 */
fun Texts.reviewMapEmpty(on: Boolean, perSession: Boolean): String =
    when {
        perSession && on -> "还没有评审过的会话：启动时打开了并行评审的会话每做完一轮，结果显示在这里。"
        perSession -> "还没有评审过的会话。先给一种工具的会话选好评审账号（另一种工具的），启动会话时打开并行评审，每做完一轮就请它看一遍，结果显示在这里。"
        on -> "还没有评审过的会话：选了评审的那几种工具，新启动的会话每做完一轮，结果显示在这里。"
        else -> "还没有评审过的会话。给一种工具的会话选了评审账号（另一种工具的）以后，新启动的会话每做完一轮就请它看一遍，结果显示在这里。"
    } + "电脑上的 cca 要比 4.1.0 新才会上传。"

/** 导图里被评审的那个会话的第二行（Mac 的 Texts.reviewSessionLine）：「Codex · 账号名 · ~/work/api」 */
fun Texts.reviewSessionLine(r: HostReview, who: String, path: String?): String =
    (listOf(cliProduct(r.tool) ?: r.tool, who) + listOfNotNull(path)).joinToString(" · ")

// ---- 并行评审怎么用（导图顶上那一块）

val Texts.reviewGuideTitle: String get() = "并行评审怎么用"

val Texts.reviewGuideSteps: List<String>
    get() = listOf(
        "选：给 Claude Code、Codex、Antigravity 的会话各选一个评审账号（另一种工具的）；只选好，会话不会自己评审",
        "开：要评审的会话，启动时打开：在终端里加 --review（像 cca --review、cca codex --review），在 cca App、手机上启动时打开「并行评审」；只对这个会话生效",
        "每做完一轮，评审在项目的一份副本里看一遍；做很久的一轮，刚动手时看它打算怎么做，中途隔一阵再看。有问题的显示在会话里，状态栏里有它用的模型、账号和上次的结果",
        "Claude Code 的会话：输入框上面按 1 交给 Claude、按 2 不交，都没按的发下一句话时问你；输入 /reviewer 打开评审的窗口接着问它，/reviewer --model 模型 换它用的模型",
        "Codex、Antigravity 的会话：下一句话开头写 +评审 才把意见交给 ChatGPT、Gemini，不写就不交；在 cca App、手机上接着会话时点终端上面的「交给 …」「不交」",
        "要换一个账号来评审：Claude Code 的会话输入 /reviewer --account，用方向键选；Codex、Antigravity 的会话一句话开头写 +换评审，照列出来的编号选。这台电脑上同一种工具的会话都跟着换",
        "要评审从头开始（它的对话不接着了，下一轮起一个新的）：Claude Code 的会话输入 /reviewer --new，Codex、Antigravity 的会话一句话开头写 +重开评审；在 cca App、手机上从会话的菜单里选「评审从头开始」",
        "电脑和手机配对过的：评审有意见时，手机会收到通知",
        "每一轮的对话会发给评审的那一家，用那个账号的额度；中途看的也用",
    )

/** 只有手机上有的最后一句（Mac 上说的是设置里的「并行评审」） */
val Texts.reviewGuideWhere: String
    get() = "在哪选：电脑名字右边的「⋯」里的「并行评审」（电脑要允许这台手机远程管理），或者电脑的终端里的 cca reviewer、cca codex reviewer、cca agy reviewer"

// ---- 远程会话里等着定的意见（宿主的 REVIEW、会话说明里的 review）

/** 那一排的说明、会话列表里那一行：「评审有 2 条意见等着定交不交给 ChatGPT」 */
fun Texts.reviewWaiting(n: Long, to: String): String = "评审有 $n 条意见等着定交不交给 $to"

fun Texts.reviewPass(to: String): String = "交给 $to"

val Texts.reviewDecline: String get() = "不交"

/** 读屏念的那几条（Mac 鼠标指着看的）：列出来的几条（一条一行），没列出来的说还有几条；一条的字都没有时是空的 */
fun Texts.reviewWaitingHelp(r: Review): String {
    val lines = r.items.map { it.text }.filter { it.isNotEmpty() }
    if (lines.isEmpty()) return ""
    val more = r.n - lines.size
    return (lines + (if (more > 0) listOf("还有 $more 条") else emptyList())).joinToString("\n")
}

fun Texts.reviewPassHelp(to: String): String = "把这几条意见交给 $to：它还在做就接着带去，停着就随你的下一句话带去"

fun Texts.reviewDeclineHelp(to: String): String = "这几条意见不交给 $to，会话照常往下"

/** 点了以后宿主回的（REVIEWED，和 cca remote review 说的一样）；没送出去的（断着）不说 */
fun Texts.reviewDecided(d: ReviewDecision, send: Boolean, to: String): String? =
    when (d) {
        ReviewDecision.Ok -> if (send) "评审的意见定了交给 $to：它还在做就接着带去，停着就随下一句话带去" else "评审的意见定了不交给 $to"
        ReviewDecision.Stale -> "说的那几条已经不在等了（别处定过了，或者评审换了一轮）"
        ReviewDecision.Off -> "评审没有回应：这个会话的并行评审可能刚关掉了"
        ReviewDecision.Offline -> null
    }

/** 终端菜单里的一项（Mac App 会话那一行、终端那一格的右键菜单里同一句）：评审的那个对话不接着了，下一轮起一个新的 */
val Texts.reviewAnew: String get() = "评审从头开始"

/** 那一项下面的小字（Mac App 鼠标指着看的）：谁在评 */
fun Texts.reviewAnewHint(by: String): String = "$by 的对话不接着了，下一轮起一个新的"

/** 点了「评审从头开始」以后宿主回的（REVIEWED，和 cca remote review … new 说的一样）；没送出去的（断着）不说 */
fun Texts.reviewRestarted(d: ReviewDecision): String? =
    when (d) {
        ReviewDecision.Ok -> "评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条"
        ReviewDecision.Stale, ReviewDecision.Off -> "评审没有回应：这个会话的并行评审可能刚关掉了"
        ReviewDecision.Offline -> null
    }

/** 太长、那几台电脑没放上来（同会话用量的 costSessionsLeftOut） */
fun Texts.reviewMapLeftOut(names: List<String>): String = names.joinToString("、") + " 上的内容较多，评审的记录没有上传（请在电脑上的 cca App 中查看）。"

/** 没有内容简介的会话 */
val Texts.sessionUntitled: String get() = "（没有标题）"

/** 圆点的图例、最后一次怎样 */
fun Texts.reviewResult(r: ReviewResult): String =
    when (r) {
        ReviewResult.Ok -> "没问题"
        ReviewResult.Found -> "有问题"
        ReviewResult.Suspect -> "有待核实的"
        ReviewResult.Failed -> "没评成"
    }

/** 一次的结果：「有问题（2 条，另有 1 条待核实）」 */
fun Texts.reviewOutcome(r: HostReviewRound): String =
    when (r.result) {
        ReviewResult.Found -> "有问题（" + r.confirmed + " 条" + (if (r.suspects > 0) "，另有 " + r.suspects + " 条待核实" else "") + "）"
        ReviewResult.Suspect -> "没有确凿的问题，" + r.suspects + " 条待核实"
        ReviewResult.Ok, ReviewResult.Failed -> reviewResult(r.result)
    }

/** 展开以后的一次：「16:58 有问题（2 条）」 */
fun Texts.reviewRound(r: HostReviewRound, now: Double): String = costSessionTime(r.atEpoch, now) + " " + reviewOutcome(r)

/** 「评了 6 次，2 次有问题」 */
fun Texts.reviewCount(count: Long, found: Long): String = "评了 " + count + " 次" + (if (found > 0) "，" + found + " 次有问题" else "")

/** 评审卡片的第二行：「ChatGPT · gpt-6.3-astra · xhigh · Fast」 */
fun Texts.reviewTalkLine(t: HostReviewTalk): String =
    listOf(toolName(t.tool), reviewerKnobs(t.model, t.effort, t.fast)).filter { it.isNotEmpty() }.joinToString(" · ")

/** 评审的账号叫什么：看得到的照账号列表（评审用的那种工具的账号里找），已经不在列表里的是那时的名字，别的 Team 的看不到 */
fun Texts.reviewTalkName(t: HostReviewTalk, accounts: List<AccountStatus>): String {
    val id = t.account ?: return t.name ?: "这台手机看不到的账号"
    return accounts.firstOrNull { it.id == id && it.tool == t.tool }?.let { nonEmpty(it.name) } ?: "其他账号"
}

/** 会话用的账号叫什么（那种工具的账号里找：同 costSessionAccount） */
fun Texts.reviewAccountName(r: HostReview, accounts: List<AccountStatus>): String {
    val id = r.account ?: return r.name ?: "无法识别账号"
    return accounts.firstOrNull { it.id == id && it.tool == r.tool }?.let { nonEmpty(it.name) } ?: "其他账号"
}

/** 读屏念的一张评审卡片 */
fun Texts.reviewTalkSummary(t: HostReviewTalk, name: String, now: Double): String =
    listOfNotNull(name, reviewTalkLine(t), reviewCount(t.count, t.found), t.rounds.lastOrNull()?.let { "最后一次 " + reviewRound(it, now) }).joinToString("，")

/** 会话用量里评审过的会话的小标记：「评审 6 次」；圆点是最后一次的结果 */
fun Texts.reviewedMark(r: SessionReviewed): String = "评审 " + r.count + " 次"

/** 展开以后的「评审」、读屏念的：「评了 6 次，2 次有问题；最后一次没问题」 */
fun Texts.reviewedHelp(r: SessionReviewed): String = reviewCount(r.count, r.found) + "；最后一次" + reviewResult(r.last)
