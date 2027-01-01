// 定时任务的说法（ios/App/ScheduleTexts.swift，docs/dev/schedule.md「手机上」）：和 iPhone 的同名几个一字不差（iPhone 照 Mac App 的 ScheduleTexts.swift，那边的
// 「这台电脑」在这里是「那台电脑」）。什么时候跑、做得怎么样、为什么用这个账号是那台电脑上的 cca 说的，原样放进来
package com.cca.remote.ui

import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleCandidate
import com.cca.remote.kit.ScheduleFate
import com.cca.remote.kit.SchedulePreset
import com.cca.remote.kit.ScheduleRetry
import com.cca.remote.kit.ScheduleRun
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.plainLine
import com.cca.remote.kit.utf8
import com.cca.remote.model.AccountShelf
import java.time.ZoneId

val Texts.scheduleTitle: String get() = "定时任务"

/** 切换下面的那一句 */
val Texts.scheduleAbout: String
    get() = "到点自动开一个会话去做定好的事：照会话模板启动，账号可以自动挑（先用快作废的、剩得多的额度，基础套餐不用）。"
val Texts.scheduleEmpty: String get() = "还没有定时任务。从推荐的任务里选一个，或者自己写一句。"

/** 任务下面的那一句 */
val Texts.scheduleNote: String
    get() = "电脑那时在睡，醒来以后补最近的一次。没有人看着的会话不会问你信不信任文件夹；要你确认的操作会停下来等你，并通知你。"
val Texts.scheduleRemoveNote: String get() = "不再到点运行，它的运行记录也一起删除。做完后还开着的会话会结束，还没合并的分支留在仓库里。"

/** 下一次是什么时候：「今天 03:10」「明天 03:10」「周三 03:10」，一周以后的写日期 */
fun Texts.scheduleNext(epoch: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
    if (epoch - now > 6 * 86400) dayText(epoch, now, zone) + " " + UsageText.clock(epoch, zone) else UsageText.backTime(epoch, now, zone, today = "今天 ")

/** 任务的第二行：「工作日 03:10 · 下一次 明天 03:10」；关着的说已关闭 */
fun Texts.scheduleWhen(t: ScheduleTask, now: Double): String =
    listOfNotNull(nonEmpty(t.whenText), if (t.on) t.nextEpoch?.let { "下一次 " + scheduleNext(it, now) } else "已关闭").joinToString(" · ")

/** 用哪个账号：指定的写名字；自动挑的写现在会用哪个、为什么。这台手机看不到那个账号（它不经这个配对所在的服务器中转）的说一声 */
fun Texts.scheduleAccount(t: ScheduleTask): String {
    if (t.fixed) return "账号：" + (t.accountName ?: scheduleUnseen)
    val p = t.pick ?: return "账号：自动挑"
    if (p.hidden) return "账号：自动挑，现在会用的" + scheduleUnseen
    val a = p.name ?: return "账号：自动挑" + (p.none?.let { "，现在没有能用的：" + it } ?: "")
    return "账号：自动挑，现在会用 " + scheduleWho(a, p.plan) + (p.why?.let { "，" + it } ?: "")
}

/** 那个账号不经这个配对所在的服务器中转，那台电脑不给名字 */
val Texts.scheduleUnseen: String get() = "这台手机看不到"

/** 「工作（Max 20x）」 */
fun Texts.scheduleWho(account: String, plan: String?): String = account + (plan?.let { "（" + it + "）" } ?: "")

/** 到点了没起成、过一会儿再试的那一句 */
fun Texts.scheduleRetry(r: ScheduleRetry, now: Double): String =
    "这一次还没开始：" + (r.text ?: "没起成") + (r.atEpoch?.let { "。" + scheduleNext(it, now) + " 再试" } ?: "")

/** 一次运行的第二行：什么时候、哪个账号，手动跑的说一声 */
fun Texts.scheduleRun(r: ScheduleRun, now: Double): String =
    listOfNotNull(
        (r.atEpoch ?: r.dueEpoch)?.let { pastTime(it, now) },
        if (r.hidden) "用的账号" + scheduleUnseen else r.accountName?.let { scheduleWho(it, r.plan) },
        if (r.manual) "手动运行" else null,
    ).joinToString(" · ")

/** 一次运行下面的那一句：没做成、在等你的写为什么，做完了的写它说的头一段 */
fun Texts.scheduleSaid(r: ScheduleRun): String? =
    r.text?.let { plainLine(it, 300) } ?: nonEmpty(plainLine(r.said.split('\n').firstOrNull { it.isNotEmpty() } ?: "", 300))

/** 现成的任务会不会改文件 */
fun Texts.scheduleEdits(edits: Boolean): String = if (edits) "会改文件" else "只报告"

/** 现成任务的第二行：建议什么时候跑；只有一部分工具做得了的说是哪种；还要先做什么 */
fun Texts.schedulePreset(p: SchedulePreset): String {
    val can = AccountShelf.knownTools.filter { p.prompt(it) != null }
    val only = if (can.size < AccountShelf.knownTools.size) "只有 " + can.mapNotNull { cliProduct(it) }.joinToString("、") + " 能做" else null
    return listOfNotNull(nonEmpty(p.whenText), only, p.needs).joinToString(" · ")
}

val Texts.scheduleWeekdays: List<String> get() = listOf("一", "二", "三", "四", "五", "六", "日")

fun Texts.scheduleWeeks(n: Int): String = if (n <= 1) "每周" else "每" + (if (n == 2) "两" else if (n == 3) "三" else "四") + "周"

/** 「做什么」下面的那一句：话里会换的两处；Codex 不认开头的 / */
fun Texts.schedulePromptNote(prompt: String, tool: String?): String? {
    val text = ManageOp.trimmed(prompt)
    if (tool == "codex" && text.startsWith("/")) return "Codex 不认 / 开头的命令，会当成普通的一句话：要用技能，写 $ 加技能的名字"
    val parts = ArrayList<String>()
    if ("{新提交}" in text || "{commits}" in text) parts += "{新提交} 会换成上次以来的提交，没有新提交这一次就不开会话"
    if ("{上次}" in text || "{last}" in text) parts += "{上次} 会换成上次运行的时间"
    return if (parts.isEmpty()) null else parts.joinToString("；")
}

/** 一次运行的几件事，一行一件：什么时候、多久，哪个账号、为什么，在哪改的 */
fun Texts.scheduleFacts(r: ScheduleRun, now: Double): List<String> {
    val out = ArrayList<String>()
    val at = r.beganEpoch ?: r.atEpoch ?: r.dueEpoch
    if (at != null) {
        val took = r.overEpoch?.let { o -> r.beganEpoch?.let { span(o - it) } }
        val spent = took?.let { "，用了" + (if (it.startsWith("不")) "" else " ") + it } ?: "" // 用了 9 分钟、用了不到 1 分钟
        out += "时间：" + pastTime(at, now) + spent + (if (r.manual) "，手动运行" else "")
    }
    val a = r.accountName
    if (r.hidden) {
        out += "账号：" + scheduleUnseen + "，只看得到什么时候跑的、做得怎么样"
    } else if (a != null) {
        out += "账号：" + scheduleWho(a, r.plan) + (r.tool?.let { cliProduct(it) }?.let { "，" + it } ?: "") + (r.why?.let { "，" + it } ?: "")
    }
    r.dir?.let { out += "文件夹：" + it }
    r.branch?.let { b ->
        out += "分支：" + b + (if (r.files > 0) "，改了 " + r.files + " 个文件" else "") + (r.fate?.let { "，" + scheduleFate(it) } ?: "")
    }
    return out
}

private fun scheduleFate(f: ScheduleFate): String =
    when (f) {
        ScheduleFate.Merged -> "已经合并"
        ScheduleFate.Dropped -> "没有要"
        ScheduleFate.Gone -> "分支已经没有了"
    }

/** 改动还没定的那一句 */
fun Texts.scheduleDecide(r: ScheduleRun): String =
    "它改了 " + r.files + " 个文件，在单独的分支里，还没有合并" + (r.onto?.let { "到 " + it } ?: "") + "。合并只在那台电脑上，不推送。"

val Texts.scheduleAuto: String get() = "自动挑"
val Texts.scheduleAutoNote: String get() = "先用快作废的、剩得多的额度；基础套餐（Claude Pro、ChatGPT Plus、Google AI Pro 这些）不用"
val Texts.scheduleBranch: String get() = "在单独的 git 分支里做"
val Texts.scheduleBranchNote: String get() = "不动你正在改的文件，做完后由你决定合并还是不要；文件夹不在 git 仓库里的直接在里面做"

/** 「看看会用哪个」里的一个账号 */
fun Texts.scheduleCandidate(c: ScheduleCandidate, first: Boolean): String =
    (if (c.usable) (if (first) "会用：" else "其次：") else "不用：") + (if (c.hidden) "一个" + scheduleUnseen + "的账号" else scheduleWho(c.name, c.plan)) +
        (if (c.why.isEmpty()) "" else "，" + c.why)

// ---- 只有手机才有的

/** 那台电脑让这台手机远程管理、不让它远程启动会话：能看、关、删、合并，不能加、改、现在就跑 */
val Texts.scheduleViewOnly: String
    get() = "电脑不允许这台手机远程启动会话，所以不能在这里新建、修改和运行。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许远程启动」（或在终端运行 cca remote allow 手机名称 launch on）。"

/** 几点是哪里的几点：手机和电脑可能不在一个时区 */
val Texts.scheduleClock: String get() = "几点照那台电脑的时间"

/** 指定了一个这台手机看不到的账号（改的时候不动它就还是它） */
val Texts.scheduleUnseenPick: String get() = "电脑上指定的账号"

/** 看会用哪个账号，那台电脑还在一个个重新查额度、先回了一声：查到的它记着，再看一次就快了 */
val Texts.schedulePicksPending: String get() = "电脑还在查各个账号的额度，过一会儿再看一次"

/** 更早的几次 */
fun Texts.scheduleMore(n: Long): String = "更早的 " + n + " 次没有列出来，在电脑上的 cca App 里看"

/** 那几台电脑上的 cca 还没有定时任务 */
fun Texts.scheduleMissing(names: List<String>): String =
    names.joinToString("、") { "「" + it + "」" } + "上的 cca 更新到最新版以后，这里才有它的定时任务。"

/** 已经关了的那一页没有存成（原因接在后面） */
fun Texts.scheduleNotSaved(name: String): String = "定时任务「" + name + "」没有保存："

/** 请电脑做的哪一样（manageWhat） */
fun Texts.scheduleWhat(ask: ScheduleAsk): String =
    when (ask) {
        is ScheduleAsk.Listed -> "读取定时任务"
        is ScheduleAsk.Log -> "读取运行记录"
        is ScheduleAsk.Pick -> "查看会用哪个账号"
        is ScheduleAsk.Add -> "添加定时任务"
        is ScheduleAsk.Edit -> "修改定时任务"
        is ScheduleAsk.Turn -> if (ask.on) "打开定时任务" else "关闭定时任务"
        is ScheduleAsk.Remove -> "删除定时任务"
        is ScheduleAsk.Run -> "运行定时任务"
        is ScheduleAsk.Merge -> "合并改动"
        is ScheduleAsk.Drop -> "删除改动"
    }

/** 那一页上「添加」「保存」现在点不了是差什么；都填好了是 null */
fun Texts.scheduleLacks(name: String, prompt: String, template: Boolean, place: Boolean, days: Boolean): String? {
    val n = name.codePointCount(0, name.length)
    val p = prompt.codePointCount(0, prompt.length)
    return when {
        n > ScheduleTask.nameMax -> "名字太长了：" + n + " 个字（最多 " + ScheduleTask.nameMax + " 个）"
        p > ScheduleTask.promptMax || utf8(prompt).size > ScheduleTask.promptBytes ->
            "交给会话的话太长了：" + p + " 个字（最多 " + ScheduleTask.promptMax + " 个）"
        name.isEmpty() -> "写一个名字"
        prompt.isEmpty() -> "写上到点以后交给会话的那句话"
        !template -> "选择一个会话模板"
        !place -> "选择在哪个项目里做"
        !days -> "选择星期几"
        else -> null
    }
}

/** 在手机上点「合并」时先问的那一句（手机上看不到改了什么） */
fun Texts.scheduleMergeTitle(r: ScheduleRun): String = "合并「" + r.name + "」的改动？"

/** 没要到、没做成：那台电脑说的原因。cca 自己说的原因本身就说全了，照它说 */
fun Texts.scheduleFailure(ask: ScheduleAsk, code: String, text: String): String =
    when (code) {
        "no_launch" -> scheduleViewOnly
        "no_task" -> "电脑上已没有这个定时任务，列表已刷新"
        "no_run" -> "电脑上已没有这次运行的记录，列表已刷新"
        "no_template" -> "这个模板已被删除。列表已刷新，请重新选择"
        "no_account" -> "选择的账号在电脑上已不存在（可能已删除或改了登录）。列表已刷新，请重新选择"
        "denied", "rate", "running", "spawn", "bad", "host_consent", "changed" -> manageFailure(ManageOp.Schedule(ask), code, text)
        else -> nonEmpty(text) ?: (scheduleWhat(ask) + "失败，请稍后再试")
    }
