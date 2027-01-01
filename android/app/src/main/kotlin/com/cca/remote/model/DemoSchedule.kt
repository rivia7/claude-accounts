package com.cca.remote.model

import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Json
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ScheduleWhen
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.hex
import com.cca.remote.kit.random
import com.cca.remote.kit.roundAway
import com.cca.remote.ui.Texts
import com.cca.remote.ui.scheduleWeekdays
import com.cca.remote.ui.scheduleWeeks
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.ceil
import kotlin.math.floor

/**
 * 演示的定时任务（iPhone 的 Model/DemoSchedule.swift，一样的数据、一样的话；工作室的 Mac mini 上的，MacBook Air 的 cca 旧一些，没有）：四个任务（平常的、一周一次的、
 * 指定了账号在等额度的、关着又跑不了的）、几次运行（在等你的、改了文件等你定的、没开始的、没做成的、这台手机看不到账号的），和几个现成的任务。加、改、开关、删除、合并、
 * 不要了照着改，现在就跑的过一会儿自己做完；说的话、问的那几句和真的 cca 一样。t：演示开始的时候。调用时 DemoBackend 已经锁着
 */
class DemoSchedule(t: Double) {
    private data class Job(
        val id: String,
        val name: String,
        val preset: String? = null,
        val prompt: String,
        val template: String,
        /** 模板写好了文件夹的是它的 */
        val dir: String,
        val whenRuns: ScheduleWhen,
        /** 空的是自动挑 */
        val account: String = "",
        val branch: Boolean = true,
        val on: Boolean = true,
        /** 文件夹没有了：跑不了 */
        val lost: Boolean = false,
    )

    private data class Turn(
        val id: String,
        val job: String,
        val name: String,
        val at: Double,
        val manual: Boolean = false,
        val state: String = "done",
        val code: String? = null,
        val text: String? = null,
        val spent: Double = 0.0,
        val tool: String = "claude",
        val account: String = "",
        val why: String = "",
        val hidden: Boolean = false,
        val dir: String = "",
        val what: String = "",
        val files: Int = 0,
        val fate: String? = null,
        val said: String = "",
        val prompt: String = "",
        val sid: String? = null,
        /** 刚点了「现在运行」的：照过了多久算到哪了，做完了会话还开着；ended 是在终端页上点了「结束会话」 */
        val fresh: Boolean = false,
        val ended: Boolean = false,
    )

    /** 结束了的一次运行的会话（请电脑续接时照它起） */
    data class Past(val tool: String, val account: String?, val dir: String?, val topic: String?)

    private val jobs = ArrayList<Job>()
    private val turns = ArrayList<Turn>()

    init {
        val site = "~/Projects/site"
        val main = DemoAccounts.id(1)
        val codex = DemoAccounts.id(2)
        val simplify = presets[1]
        val audit = presets[0]
        // 前几天凌晨的那几次：从最近的一个 03:10 往前数
        val night = before("03:10", t)
        val done = """
            整理了 3 处，相关的测试都过了：

            1. src/cart.ts：三个地方各写了一遍的满减计算合成 applyDiscount()，行为没变。
            2. src/api/orders.ts：两层只转发的函数去掉一层，调用的地方直接调里面那个。
            3. src/utils/date.ts：formatDay() 换成已经有的 dayText()，删掉没人用的 padZero()。

            没动的：src/checkout.ts 里那段重复是故意的（两种税率以后要分开改），注释里写着。

            测试：npm test 212 个全过。
        """.trimIndent()
        val todo = "看一遍 TODO.md：做完了的划掉，过期的标出来，每一条写一句现在到哪了。只改这一个文件"
        val notes = "把昨天记的几条笔记归到各自的主题下面，重复的合成一条，拿不准的列在最后"
        jobs += Job("a1b2c3d4", simplify.name, simplify.id, simplify.claude, "0a1b2c3d", site, ScheduleWhen(ScheduleWhen.workdays, listOf("03:10")))
        jobs += Job("b2c3d4e5", "整理待办", null, todo, "0a1b2c3d", "~/Projects/docs", ScheduleWhen(listOf(6), listOf("09:00", "16:50")))
        jobs += Job("c3d4e5f6", "整理笔记", null, notes, "1b2c3d4e", "~/notes", ScheduleWhen(ScheduleWhen.everyDay, listOf(half(t))), account = codex)
        jobs += Job(
            "d4e5f6a7", audit.name, audit.id, audit.claude, "0a1b2c3d", "~/Projects/old-blog", ScheduleWhen(audit.days, audit.times, audit.weeks), on = false, lost = true,
        )
        turns += Turn(
            "0b0b0b0b0b0b0b02", "b2c3d4e5", "整理待办", t - 26 * 60, manual = true, state = "ask", text = "要运行 git push origin main", account = main,
            why = "本周还剩 37%", dir = "~/Projects/docs", what = "b2c3d4e5", prompt = todo, sid = "9".repeat(32),
        )
        turns += Turn(
            "0c0c0c0c0c0c0c03", "a1b2c3d4", simplify.name, night, spent = 612.0, account = main, why = "本周还剩 41%", dir = site, what = simplify.id, files = 3,
            said = done, prompt = simplify.claude.replace("{新提交}", "1a2b3c4..9d8c7b6"),
        )
        turns += Turn(
            "0d0d0d0d0d0d0d04", "c3d4e5f6", "整理笔记", before(half(t), night), spent = 245.0, tool = "codex", account = codex, why = "你指定的", dir = "~/notes",
            said = "昨天的 6 条笔记归到了 3 个主题下面，重复的 2 条合成了一条。\n\n拿不准的：「周五之前问一下」没写问谁，先留在收件箱里。", prompt = notes,
        )
        turns += Turn("0e0e0e0e0e0e0e05", "a1b2c3d4", simplify.name, night - 86400, state = "skipped", code = "nothing_new", text = "上次以来没有新提交")
        turns += Turn("1010101010101007", "a1b2c3d4", simplify.name, night - 2 * 86400, spent = 530.0, hidden = true, files = 1, fate = "merged")
        turns += Turn(
            "0f0f0f0f0f0f0f06", "b2c3d4e5", "整理待办", night - 3 * 86400 + 6 * 3600, state = "failed", code = "quota", text = "额度用完了，停在了一半", spent = 1870.0,
            account = main, why = "本周还剩 12%", dir = "~/Projects/docs", what = "b2c3d4e5", prompt = todo,
        )
    }

    // ---- 回话

    /** 照请求答一句。host、launcher：那台电脑现在的账号、模板 */
    fun answer(ask: ScheduleAsk, host: HostStatus?, launcher: HostLauncher, now: Double): ScheduleReply {
        val templates = launcher.info.templates
        fun done(text: String, started: String? = null): ScheduleReply = reply(mapOf("text" to text, "schedule" to doc(host, launcher, now), "started" to started))
        return when (ask) {
            is ScheduleAsk.Listed -> {
                val d = doc(host, launcher, now)
                if (d["h"] == ask.have) ScheduleReply.Same else reply(mapOf("schedule" to d))
            }
            is ScheduleAsk.Log -> {
                val t = turns.firstOrNull { it.id == ask.run } ?: return ScheduleReply.Refused("no_run", "")
                val d = LinkedHashMap(runDoc(t, host, now))
                if (!t.hidden) {
                    d["said"] = said(t, now)
                    d["prompt"] = t.prompt
                    d.remove("more")
                }
                reply(mapOf("run" to d))
            }
            is ScheduleAsk.Pick -> {
                val t = templates.firstOrNull { it.id == ask.template } ?: return ScheduleReply.Refused("no_template", "")
                reply(mapOf("pick" to picked(t.tool, host)))
            }
            is ScheduleAsk.Add -> {
                val c = ask.change
                val t = templates.firstOrNull { it.id == c.template } ?: return ScheduleReply.Refused("no_template", "")
                val p = presets.firstOrNull { it.id == c.preset }
                val name = c.name ?: p?.name ?: ""
                val w = c.whenRuns ?: p?.let { ScheduleWhen(it.days, it.times, it.weeks) } ?: return ScheduleReply.Refused("bad", "")
                val prompt = c.prompt ?: p?.prompt(t.tool) ?: return ScheduleReply.Refused("bad", "")
                if (jobs.any { it.name == name }) return bad("已经有叫「" + name + "」的定时任务了")
                jobs += Job(random(4).hex, name, p?.id, prompt, t.id, if (t.pick) c.dir ?: "" else t.dir, w, account = c.account ?: "", branch = c.branch ?: true)
                done("加好了：「" + name + "」，" + text(w))
            }
            is ScheduleAsk.Edit -> {
                val c = ask.change
                val i = jobs.indexOfFirst { it.id == ask.task }
                if (i < 0) return ScheduleReply.Refused("no_task", "")
                if (jobs.any { it.name == c.name && it.id != ask.task }) return bad("已经有叫「" + c.name + "」的定时任务了")
                val to = c.template?.let { id -> templates.firstOrNull { it.id == id } ?: return ScheduleReply.Refused("no_template", "") }
                val old = jobs[i]
                val j = old.copy(
                    name = c.name ?: old.name, prompt = c.prompt ?: old.prompt, dir = if (to != null && !to.pick) to.dir else c.dir ?: old.dir,
                    whenRuns = c.whenRuns ?: old.whenRuns, account = c.account ?: old.account, branch = c.branch ?: old.branch, template = to?.id ?: old.template,
                    lost = old.lost && c.dir == null && to == null,
                )
                jobs[i] = j
                done("改好了：「" + j.name + "」，" + text(j.whenRuns))
            }
            is ScheduleAsk.Turn -> {
                val i = jobs.indexOfFirst { it.id == ask.task }
                if (i < 0) return ScheduleReply.Refused("no_task", "")
                val j = jobs[i].copy(on = ask.on)
                jobs[i] = j
                done(if (ask.on) "打开了：「" + j.name + "」，下一次 " + moment(next(j.whenRuns, now), now) else "关掉了：「" + j.name + "」不再自动开始")
            }
            is ScheduleAsk.Remove -> {
                val j = jobs.firstOrNull { it.id == ask.task } ?: return ScheduleReply.Refused("no_task", "")
                if (turns.any { it.job == j.id && state(it, now) in BUSY }) return bad("「" + j.name + "」正在跑：等它做完，或者先结束那个会话，再删")
                jobs.removeAll { it.id == j.id }
                turns.removeAll { it.job == j.id }
                done("删掉了：「" + j.name + "」")
            }
            is ScheduleAsk.Run -> {
                val j = jobs.firstOrNull { it.id == ask.task } ?: return ScheduleReply.Refused("no_task", "")
                if (j.lost) return bad("「" + j.name + "」跑不了：文件夹没有了：" + j.dir)
                val tool = templates.firstOrNull { it.id == j.template }?.tool ?: "claude"
                val who = if (j.account.isEmpty()) auto(tool) else j.account to "你指定的"
                val t = Turn(
                    random(8).hex, j.id, j.name, now, manual = true, tool = tool, dir = j.dir, what = j.preset ?: j.id,
                    said = "（演示）这里是它最后说的话。真的任务做完后，这里是它的报告。", prompt = j.prompt,
                )
                turns.add(
                    0,
                    if (who != null) {
                        t.copy(account = who.first, why = who.second, fresh = true, sid = random(16).hex)
                    } else {
                        t.copy(state = "skipped", code = "no_account", text = NOBODY)
                    },
                )
                done("开始了：「" + j.name + "」", started = t.id)
            }
            is ScheduleAsk.Merge -> {
                val i = turns.indexOfFirst { it.id == ask.run }
                if (i < 0) return ScheduleReply.Refused("no_run", "")
                turns[i] = turns[i].copy(fate = "merged")
                done("合并进 main 了：" + change(turns[i], now) + "。只在这台电脑上，没有推送")
            }
            is ScheduleAsk.Drop -> {
                val i = turns.indexOfFirst { it.id == ask.run }
                if (i < 0) return ScheduleReply.Refused("no_run", "")
                if (!ask.granted) return ScheduleReply.Consent("不要这次的改动", "删掉这一次的改动吗？", change(turns[i], now) + "。删掉以后找不回来。")
                turns[i] = turns[i].copy(fate = "dropped")
                done("删掉了：" + change(turns[i], now))
            }
        }
    }

    /** 刚点了「现在运行」的那几次的会话（起来了的）和交给它的话：会话列表里也有它 */
    fun sessions(machine: String, host: HostStatus?, now: Double): List<Pair<RemoteSession, String>> =
        turns.mapNotNull { t ->
            val sid = t.sid
            val a = host?.accounts?.firstOrNull { it.id == t.account }
            if (!t.fresh || t.ended || sid == null || a == null || state(t, now) == "starting") return@mapNotNull null
            RemoteSession(sid, SessionInfo(machine, t.tool, a.name, t.dir, t.at, false, a.aid, canEnd = true, topic = t.name), online = true, viewers = 0) to t.prompt
        }

    /** 一次运行的会话在终端页上结束了（点了「结束会话」） */
    fun end(sid: String, now: Double) {
        val i = turns.indexOfFirst { it.sid == sid && !it.ended }
        if (i < 0) return
        val t = turns[i]
        val was = state(t, now)
        val over = t.copy(ended = true, fresh = false, spent = now - t.at - 9)
        turns[i] = when {
            was == "ask" -> over.copy(state = "failed", code = "unanswered", text = "在等你，会话先结束了")
            was in BUSY -> over.copy(state = "failed", code = "ended", text = "还没做完，会话就被结束了")
            else -> over
        }
    }

    /** 结束了的一次运行的会话：请电脑续接时照它起 */
    fun past(id: String): Past? = turns.firstOrNull { it.id == id }?.let { Past(it.tool, it.account, it.dir, it.name) }

    private fun bad(text: String): ScheduleReply = ScheduleReply.Refused("error", text)

    /** 和真的一样经 JSON 读一遍 */
    private fun reply(d: Map<String, Any?>): ScheduleReply =
        ScheduleReply.parse(Json.bytes(d + mapOf("v" to 1, "ok" to true))) ?: ScheduleReply.Failed(RemoteFailure("bad_reply"))

    private fun doc(host: HostStatus?, launcher: HostLauncher, now: Double): Map<String, Any?> {
        val d = linkedMapOf<String, Any?>(
            "add" to launcher.info.canManage, "tasks" to jobs.map { taskDoc(it, host, launcher, now) }, "runs" to turns.map { runDoc(it, host, now) }, "more" to 0,
            "presets" to presets.map { it.doc },
        )
        // 摘要：里面的变了就不一样（真的那台电脑用的是 SHA-256）
        var h = 0xcbf29ce484222325uL
        for (b in Json.bytes(d)) h = (h xor b.toUByte().toULong()) * 0x100000001b3uL
        d["h"] = h.toString(16).padStart(16, '0')
        return d
    }

    private fun taskDoc(j: Job, host: HostStatus?, launcher: HostLauncher, now: Double): Map<String, Any?> {
        val tpl = launcher.info.templates.firstOrNull { it.id == j.template }
        val d = whenDoc(j.whenRuns)
        d += mapOf("id" to j.id, "name" to j.name, "prompt" to j.prompt, "template" to j.template, "dir" to j.dir, "branch" to j.branch, "on" to j.on)
        if (j.preset != null) d["preset"] = j.preset
        if (tpl != null) {
            d["template_name"] = tpl.name
            d["tool"] = tpl.tool
        }
        if (j.account.isEmpty()) {
            if (tpl != null) d["pick"] = choice(tpl.tool, host)
        } else {
            d["fixed"] = true
            d["account"] = j.account
            d["account_name"] = name(j.account, host)
            // 「个人」5 小时的额度用完了（它的用量就是这样的）：等它重置
            if (j.on && j.account == DemoAccounts.id(2)) {
                d["retry"] = mapOf("at_epoch" to ceil(now / 1200) * 1200, "code" to "quota", "text" to "「" + name(j.account, host) + "」5 小时的额度用完了")
            }
        }
        if (j.lost) {
            d["problem"] = "no_dir"
            d["problem_text"] = "文件夹没有了：" + j.dir
        }
        if (j.on) d["next_epoch"] = next(j.whenRuns, now)
        return d
    }

    private fun choice(tool: String, host: HostStatus?): Map<String, Any?> {
        val a = auto(tool) ?: return mapOf("none" to NOBODY)
        return mapOf("account" to a.first, "account_name" to name(a.first, host), "why" to a.second, "plan" to plan(a.first, host)).filterValues { it != null }
    }

    private fun runDoc(t: Turn, host: HostStatus?, now: Double): Map<String, Any?> {
        val state = state(t, now)
        val live = state in BUSY || t.fresh
        val d = linkedMapOf<String, Any?>(
            "id" to t.id, "task" to t.job, "name" to t.name, "state" to state, "live" to live, "manual" to t.manual, "at_epoch" to roundAway(t.at), "result" to result(t, state),
        )
        if (t.code != null) d["code"] = t.code
        if (state != "skipped" && state != "starting") d["began_epoch"] = roundAway(t.at + 9)
        if (!live) d["over_epoch"] = roundAway(t.at + (if (state == "skipped") 0.0 else 9 + t.spent))
        if (t.hidden) {
            d["hidden"] = true
            return d
        }
        if (t.text != null) d["text"] = t.text
        if (t.dir.isNotEmpty()) d["dir"] = t.dir
        if (t.account.isNotEmpty()) {
            d["tool"] = t.tool
            d["account"] = t.account
            d["account_name"] = name(t.account, host)
            plan(t.account, host)?.let { d["plan"] = it }
            d["why"] = t.why
        }
        if (t.what.isNotEmpty() && t.tool == "claude" && t.account.isNotEmpty()) {
            d["branch"] = branch(t)
            d["onto"] = "main"
        }
        d["files"] = t.files
        if (t.fate != null) d["fate"] = t.fate
        d["decide"] = t.files > 0 && t.fate == null
        val said = said(t, now)
        d["said"] = said.take(400)
        d["more"] = said.length > 400
        if (live && state != "starting") d["sid"] = t.sid
        if (!live && t.account.isNotEmpty()) d["resume"] = listOf(t.id, t.account)
        return d
    }

    private fun picked(tool: String, host: HostStatus?): Map<String, Any?> {
        val x = auto(tool)
        val rows = host?.accounts.orEmpty().filter { it.tool == tool }.map { a ->
            val who = mapOf<String, Any?>("account" to a.id, "account_name" to a.name, "plan" to a.plan)
            when {
                x != null && x.first == a.id -> who + mapOf("usable" to true, "why" to x.second)
                a.kind == "api" -> who + mapOf("usable" to false, "code" to "api", "why" to "第三方 API 账号：要指定它才用")
                else -> who + mapOf("usable" to false, "code" to "basic", "why" to "基础套餐（" + a.plan + "）")
            }
        }
        val sorted = rows.filter { it["usable"] == true } + rows.filter { it["usable"] != true }
        return if (x == null) mapOf("accounts" to sorted, "none" to NOBODY) else mapOf("accounts" to sorted)
    }

    // ---- 说法（照辅助程序的 schedule/）

    private fun name(id: String, host: HostStatus?): String = host?.accounts?.firstOrNull { it.id == id }?.name ?: ""

    private fun plan(id: String, host: HostStatus?): String? = host?.accounts?.firstOrNull { it.id == id }?.plan

    private fun branch(t: Turn): String = "cca-schedule/" + t.what + "-" + local(t.at, "yyyyMMdd-HHmm")

    private fun change(t: Turn, now: Double): String =
        "「" + t.name + "」" + moment(t.at, now) + " 那一次改的 " + t.files + " 个文件（分支 " + branch(t) + "）"

    /** 一个现成的任务（照辅助程序的 schedule/preset.rs，演示里只有前后八个） */
    private class Preset(
        val id: String,
        val name: String,
        val about: String,
        val edits: Boolean,
        val days: List<Int>,
        val times: List<String>,
        val weeks: Int = 1,
        val claude: String,
        /** 给 Codex、Antigravity 的；它们做不了的是空的 */
        val other: String = "",
        val needs: String? = null,
    ) {
        fun prompt(tool: String): String? = if (tool == "claude") claude else Texts.nonEmpty(other)

        val doc: Map<String, Any?>
            get() {
                val d = whenDoc(ScheduleWhen(days, times, weeks))
                d += mapOf(
                    "id" to id, "name" to name, "about" to about, "edits" to edits,
                    "prompts" to (if (other.isEmpty()) mapOf("claude" to claude) else mapOf("claude" to claude, "codex" to other, "agy" to other)),
                )
                if (needs != null) d["needs"] = needs
                return d
            }
    }

    private companion object {
        val BUSY = setOf("starting", "working", "ask")

        const val NOBODY = "只有基础套餐的账号：自动挑不用它们，要用就指定一个"

        /** 自动挑的话用哪个、为什么：只有「工作」（Ultra）能用，别的 Claude 是基础套餐、第三方 API；ChatGPT 的那个是基础套餐 */
        fun auto(tool: String): Pair<String, String>? = if (tool == "claude") DemoAccounts.id(1) to "本周还剩 37%" else null

        fun state(t: Turn, now: Double): String =
            when {
                !t.fresh -> t.state
                now - t.at < 4 -> "starting"
                now - t.at < 20 -> "working"
                else -> "done"
            }

        fun said(t: Turn, now: Double): String = if (t.fresh && state(t, now) != "done") "" else t.said

        fun result(t: Turn, state: String): String =
            when (state) {
                "starting" -> "在启动"
                "working" -> "在做"
                "ask" -> "在等你"
                "failed" -> "没做成"
                "skipped" -> "没开始"
                else ->
                    if (t.files == 0) {
                        "做完了"
                    } else {
                        "做完了，改了 " + t.files + " 个文件" + (if (t.fate == null) "（还没合并）" else if (t.fate == "merged") "（合并了）" else "（没要）")
                    }
            }

        fun whenDoc(w: ScheduleWhen): LinkedHashMap<String, Any?> = linkedMapOf("days" to w.days, "times" to w.times, "weeks" to w.weeks, "when" to text(w))

        fun text(w: ScheduleWhen): String {
            val names = w.days.filter { it in 1..7 }.joinToString("、") { Texts.scheduleWeekdays[it - 1] }
            val days = if (w.days.size == 7) "每天" else if (w.days == ScheduleWhen.workdays) "工作日" else if (w.days == listOf(6, 7)) "周末" else "每周" + names
            val which = if (w.weeks < 2) days else Texts.scheduleWeeks(w.weeks) + "的" + (if (w.days.size == 7) "每一天" else days.removePrefix("每"))
            return which + " " + w.times.joinToString("、")
        }

        /** 下一次（演示的不算隔几周一轮） */
        fun next(w: ScheduleWhen, now: Double): Double {
            val today = at(now).toLocalDate()
            for (n in 0L..7L) {
                val day = today.plusDays(n)
                if (day.dayOfWeek.value !in w.days) continue
                w.times.mapNotNull { epoch(it, day) }.filter { it > now }.minOrNull()?.let { return it }
            }
            return now + 7 * 86400
        }

        fun at(epoch: Double): ZonedDateTime = Instant.ofEpochMilli((epoch * 1000).toLong()).atZone(ZoneId.systemDefault())

        fun epoch(clock: String, day: LocalDate): Double? =
            ScheduleTime.of(clock)?.let { day.atTime(it.minutes / 60, it.minutes % 60).atZone(ZoneId.systemDefault()).toEpochSecond().toDouble() }

        /** t 以前最近的一个几点 */
        fun before(clock: String, t: Double): Double {
            val e = epoch(clock, at(t).toLocalDate()) ?: return t
            return if (e < t) e else e - 86400
        }

        /** 刚过去的那个整点、半点（等额度的那个任务到点没多久） */
        fun half(t: Double): String = local(floor((t - 600) / 1800) * 1800, "HH:mm")

        fun moment(t: Double, now: Double): String {
            val day =
                when (ChronoUnit.DAYS.between(at(now).toLocalDate(), at(t).toLocalDate())) {
                    0L -> "今天"
                    1L -> "明天"
                    -1L -> "昨天"
                    else -> local(t, "M 月 d 日")
                }
            return day + " " + local(t, "HH:mm")
        }

        fun local(epoch: Double, pattern: String): String = DateTimeFormatter.ofPattern(pattern, Locale.ROOT).format(at(epoch))

        val presets: List<Preset> = run {
            val work = ScheduleWhen.workdays
            val docs = "把 README 和 docs 里的文档和代码对一遍，直接改好：先看 {新提交} 这些提交改到的地方，再看别处。命令、参数、配置项、路径、默认值，和现在的代码不一样的改成一样；已经没有的功能删掉，新加的功能缺了说明的补上。以代码为准，只改文档，不改代码；拿不准的不改，列在最后"
            val tests = "看 {新提交} 这些提交改过的代码，挑出最该测、现在还没测到的，最多 3 处，照这个项目现有测试的写法补上。只加测试，不改被测的代码。每个新测试都要跑过，再故意改坏被测的那一处，确认它会失败，然后改回来"
            val digest = "写一页给我早上看的：{上次} 以来合进来的提交，还开着的分支和 PR 走到哪一步，CI 过没过，代码里新加的 TODO。用 git，有 gh 就用 gh，都只读：不改文件，不推送，不发评论。照「做完的、卡住的、今天该接着做的」三段写，每段最多五条，写清楚提交号或者 PR 号；没有的那一段就不写"
            listOf(
                Preset(id = "prompt-audit", name = "检查提示词", about = "找提示词、规则、skill 里过时和互相矛盾的地方，只报告", edits = false, days = listOf(7), times = listOf("03:30"), weeks = 2,
                    claude = "/doctor prompt-audit",
                    other = "把会带进会话的说明都看一遍：AGENTS.md、GEMINI.md（包括子目录和家目录里的）、skills。找过时的、互相矛盾的、提到的文件和命令已经没有了的。只报告，不改文件：每一条写清楚在哪个文件哪一行、为什么、建议改成什么，最要紧的在前面"),
                Preset(id = "simplify", name = "简化新代码", about = "把新提交里重复、绕弯的代码理顺，不改行为", edits = true, days = work, times = listOf("03:10"),
                    claude = "/simplify {新提交} 这些提交改到的代码。只整理，不改行为。改完把相关的测试跑一遍，跑不过的那一处退回去",
                    other = "把 {新提交} 这些提交改到的代码理顺：重复的合成一处，有现成的就用现成的，绕弯的写直，没用的删掉。只整理，不改行为，不加新功能。改完把相关的测试跑一遍，跑不过的那一处退回去"),
                Preset(id = "docs", name = "文档和代码对一遍", about = "README 和文档里跟代码对不上的地方改过来", edits = true, days = listOf(3), times = listOf("03:30"), claude = docs, other = docs),
                Preset(id = "review", name = "检查新提交", about = "找新提交里真的会出错的地方，只报告", edits = false, days = work, times = listOf("04:10"),
                    claude = "/code-review high {新提交} 这些提交。只报告，不改文件，最要紧的在前面",
                    other = "把 {新提交} 这些提交逐个看一遍，找真的会出错的地方：逻辑错误、漏掉的情况、和别处对不上的改动。每一条自己先顺着代码核实，写清楚文件和行号、什么情况下会错、怎么改；拿不准的单独列。只报告，不改文件，最要紧的在前面"),
                Preset(id = "claude-md", name = "维护 CLAUDE.md", about = "对照代码更新 CLAUDE.md（Codex、Antigravity 是 AGENTS.md、GEMINI.md）", edits = true, days = listOf(6), times = listOf("03:30"), weeks = 4,
                    claude = "/claude-md-management:claude-md-improver 查这个仓库里的 CLAUDE.md。我已经同意你改：写完报告不用再问，直接改好。过时的、和代码对不上的先改掉或者删掉，再补缺的；只写从代码里看不出来的，总长度别比现在长",
                    other = "把这个仓库里的 AGENTS.md、GEMINI.md（包括子目录里的）和代码对一遍，直接改好：命令、路径、文件还在不在，说的做法和代码一不一样；过时的改掉或者删掉，再补缺的。只写从代码里看不出来的，总长度别比现在长",
                    needs = "Claude Code 要先装插件 claude-md-management：在会话里输入 /plugin，搜它的名字"),
                Preset(id = "tests", name = "补测试", about = "给最近改过、还没测到的代码补上测试", edits = true, days = listOf(5), times = listOf("03:50"), claude = tests, other = tests),
                Preset(id = "digest", name = "昨天做了什么", about = "早上看一页：新提交、PR、CI，还有什么没做完", edits = false, days = work, times = listOf("08:30"), claude = digest, other = digest),
                Preset(id = "permissions", name = "少问几次权限", about = "把常用的只读命令加进项目的允许名单（只有 Claude Code 有）", edits = true, days = listOf(7), times = listOf("04:50"), weeks = 4,
                    claude = "/fewer-permission-prompts"),
            )
        }
    }
}
