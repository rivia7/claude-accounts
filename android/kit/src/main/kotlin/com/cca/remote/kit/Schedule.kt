// 定时任务（Schedule.swift；docs/dev/schedule.md「手机上」）：那台电脑到点自己照会话模板开一个会话去做定好的事。手机经远程管理看有哪些、最近几次怎么样，
// 加、改、现在就跑，合并或者不要它在单独的分支里改的（MANAGE 的 schedule_…，server/README.md「启动器」）：列表、一次运行的全文由那台电脑的启动器自己答，
// 别的它运行 cca schedule 的同一条命令，做完了带上新的列表。什么时候跑、挑哪个账号、做得怎么样都是那台电脑说的，手机不重算。
// 字段和 macos/PROTOCOL.md 9.8 的 schedule list --json 一样，照这个配对看得到的账号改过；和辅助程序的 schedule/phone.rs 是一对
package com.cca.remote.kit

/** 什么时候跑：星期几（1 是星期一）、几点（HH:MM）、几周一轮 */
data class ScheduleWhen(val days: List<Int>, val times: List<String>, val weeks: Int = 1) {
    /** 能不能发 */
    internal val ok: Boolean
        get() = days.size in 1..7 && days.toSet().size == days.size && days.all { it in 1..7 } && times.size in 1..timesMax &&
            times.all { timeOK(it) } && weeks in 1..weeksMax

    companion object {
        val everyDay = (1..7).toList()
        val workdays = (1..5).toList()
        const val weeksMax = 4
        const val timesMax = 6

        /** 任务、现成任务里的那三项；不像样的那一天、那个时间不要 */
        internal fun fromJson(d: Map<String, Any?>): ScheduleWhen {
            val days = (jsonArray(d["days"]) ?: emptyList()).take(7).mapNotNull { jsonInt(it) }.filter { it in 1L..7L }.map { it.toInt() }
            val times = (jsonArray(d["times"]) ?: emptyList()).take(timesMax).mapNotNull { it as? String }.filter { timeOK(it) }
            return ScheduleWhen(days.toSet().sorted(), times, (jsonInt(d["weeks"]) ?: 1L).coerceIn(1L, weeksMax.toLong()).toInt())
        }

        /** 是不是 03:10 这样的 */
        fun timeOK(s: String): Boolean {
            if (s.length != 5 || s[2] != ':' || !listOf(0, 1, 3, 4).all { s[it] in '0'..'9' }) return false
            return (s[0] - '0') * 10 + (s[1] - '0') < 24 && s[3] < '6'
        }
    }
}

/** 一个定时任务 */
data class ScheduleTask(
    /** 任务的编号（8 个小写的十六进制字符） */
    val id: String,
    val name: String,
    /** 从哪个现成的任务来的；自己写的是 null */
    val preset: String?,
    /** 交给会话的话，原样（{新提交} 这些到时候才换；可能有换行） */
    val prompt: String,
    /** 照哪个会话模板启动（启动器的说明里模板的编号）；模板没有了，名字和工具是 null */
    val template: String,
    val templateName: String?,
    val tool: String?,
    /** 在哪个文件夹里做（那台电脑上的，它的主目录写成 ~）；不知道（模板没有了）是 null */
    val dir: String?,
    val whenRuns: ScheduleWhen,
    /** 什么时候跑，给人看的（cca 说的，原样显示） */
    val whenText: String,
    /** 指定了账号（不是自动挑）。这个配对看不到那个账号、它不在账号表里了时 account、accountName 是 null */
    val fixed: Boolean,
    val account: String?,
    val accountName: String?,
    /** 自动挑的现在会用哪个；指定了账号的是 null */
    val pick: ScheduleNow?,
    /** 在单独的 git 分支里做 */
    val branch: Boolean,
    val on: Boolean,
    /** 在哪台手机上建的；那台电脑上建的是 null */
    val by: String?,
    /** 下一次（Unix 时间，秒）；关着的是 null */
    val nextEpoch: Double?,
    /** 到点了没起成，过一会儿再试 */
    val retry: ScheduleRetry?,
    /** 现在跑不了的原因（cca 的说法，原样显示）；跑得了是 null */
    val problem: String?,
    val problemText: String?,
) {
    companion object {
        const val nameMax = 40

        /** 交给会话的话最多几个字、几个字节（辅助程序 task.rs 的 PROMPT_MAX、PROMPT_BYTES） */
        const val promptMax = 4000
        const val promptBytes = 12000

        /** 编号不是那个样子的不要 */
        internal fun fromJson(x: Any?): ScheduleTask? {
            val d = jsonObject(x) ?: return null
            val id = (d["id"] as? String)?.takeIf { lowerHex(it, 8) } ?: return null
            val word = { k: String, max: Int -> clean(d[k], max).takeIf { it.isNotEmpty() } }
            return ScheduleTask(
                id = id,
                name = word("name", 64) ?: id,
                preset = word("preset", 32),
                prompt = cleanLines(d["prompt"], promptMax),
                template = (d["template"] as? String)?.takeIf { lowerHex(it, 8) } ?: "",
                templateName = word("template_name", 64),
                tool = word("tool", 16),
                dir = word("dir", 1024),
                whenRuns = ScheduleWhen.fromJson(d),
                whenText = clean(d["when"], 120),
                fixed = jsonBool(d["fixed"]) == true,
                account = (d["account"] as? String)?.takeIf { lowerHex(it, 16) },
                accountName = word("account_name", 64),
                pick = ScheduleNow.fromJson(d["pick"]),
                branch = jsonBool(d["branch"]) == true,
                on = jsonBool(d["on"]) == true,
                by = word("by", 64),
                nextEpoch = epochOf(d["next_epoch"]),
                retry = ScheduleRetry.fromJson(d["retry"]),
                problem = word("problem", 32),
                problemText = word("problem_text", 300),
            )
        }
    }
}

/**
 * 自动挑的任务现在会用哪个账号（只看那台电脑记着的额度）：有能用的时前四项有值，会用一个这个配对看不到的是 hidden，没有能用的时 none 说为什么
 */
data class ScheduleNow(
    /** 账号在这个配对里的编号（AccountStatus.id）、短名字 */
    val account: String?,
    val name: String?,
    val plan: String?,
    val why: String?,
    val none: String?,
    val hidden: Boolean,
) {
    companion object {
        internal fun fromJson(x: Any?): ScheduleNow? {
            val d = jsonObject(x) ?: return null
            val word = { k: String, max: Int -> clean(d[k], max).takeIf { it.isNotEmpty() } }
            return ScheduleNow(
                account = (d["account"] as? String)?.takeIf { lowerHex(it, 16) },
                name = word("account_name", 64),
                plan = word("plan", 32),
                why = word("why", 120),
                none = word("none", 300),
                hidden = jsonBool(d["hidden"]) == true,
            )
        }
    }
}

/** 到点了没起成、过一会儿再试的那一次 */
data class ScheduleRetry(val atEpoch: Double?, val code: String?, val text: String?) {
    companion object {
        internal fun fromJson(x: Any?): ScheduleRetry? {
            val d = jsonObject(x) ?: return null
            val word = { k: String, max: Int -> clean(d[k], max).takeIf { it.isNotEmpty() } }
            return ScheduleRetry(epochOf(d["at_epoch"]), word("code", 32), word("text", 300))
        }
    }
}

/** 一次运行到哪了；认不出的当在做 */
enum class ScheduleRunState(val raw: String) {
    Starting("starting"),
    Working("working"),
    Ask("ask"),
    Done("done"),
    Failed("failed"),
    Skipped("skipped"),
    ;

    companion object {
        fun of(raw: String?): ScheduleRunState = entries.firstOrNull { it.raw == raw } ?: Working
    }
}

/** 单独的分支里的改动后来怎么了：合并了、不要了、分支没有了 */
enum class ScheduleFate(val raw: String) {
    Merged("merged"),
    Dropped("dropped"),
    Gone("gone"),
    ;

    companion object {
        fun of(raw: String?): ScheduleFate? = entries.firstOrNull { it.raw == raw }
    }
}

/** 一次运行 */
data class ScheduleRun(
    /** 运行的编号（16 个小写的十六进制字符） */
    val id: String,
    /** 哪个任务、它那时叫什么 */
    val task: String,
    val name: String,
    val state: ScheduleRunState,
    /** 会话还开着 */
    val live: Boolean,
    /** 手动跑的 */
    val manual: Boolean,
    val dueEpoch: Double?,
    val atEpoch: Double?,
    val beganEpoch: Double?,
    val overEpoch: Double?,
    /** 没做成、没开始的原因码和说法；在等你的那一句；做完了但有话要说的 */
    val code: String?,
    val text: String?,
    /** 做得怎么样，几个字（cca 说的，原样显示） */
    val result: String,
    val tool: String?,
    /** 用的账号这个配对看不到：只有上面那几样 */
    val hidden: Boolean,
    /** 账号在这个配对里的编号（AccountStatus.id）、短名字 */
    val account: String?,
    val accountName: String?,
    val plan: String?,
    /** 为什么是这个账号 */
    val why: String?,
    /** 在哪个仓库（不是仓库时是文件夹）里做的 */
    val dir: String?,
    val branch: String?,
    val onto: String?,
    /** 改了几个文件 */
    val files: Long,
    val fate: ScheduleFate?,
    /** 改动等人定要不要 */
    val decide: Boolean,
    /** 它最后说的话（列表里最多 400 个字，more 是还有；可能有换行） */
    val said: String,
    val more: Boolean,
    /** 会话还开着：它的编号（照它接入） */
    val sid: String?,
    /** 会话结束了：照这个续接 */
    val resume: HostResume?,
    /** 这一次实际交给它的话（只在要这一次的全部时有） */
    val prompt: String?,
) {
    companion object {
        /** 它最后说的话最多多长（辅助程序 record.rs 的 SAID_MAX） */
        internal const val saidMax = 16000

        /** 编号不是那个样子的不要 */
        internal fun fromJson(x: Any?): ScheduleRun? {
            val d = jsonObject(x) ?: return null
            val id = (d["id"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
            val word = { k: String, max: Int -> clean(d[k], max).takeIf { it.isNotEmpty() } }
            return ScheduleRun(
                id = id,
                task = (d["task"] as? String)?.takeIf { lowerHex(it, 8) } ?: "",
                name = word("name", 64) ?: id,
                state = ScheduleRunState.of(d["state"] as? String),
                live = jsonBool(d["live"]) == true,
                manual = jsonBool(d["manual"]) == true,
                dueEpoch = epochOf(d["due_epoch"]),
                atEpoch = epochOf(d["at_epoch"]),
                beganEpoch = epochOf(d["began_epoch"]),
                overEpoch = epochOf(d["over_epoch"]),
                code = word("code", 32),
                text = word("text", 300),
                result = clean(d["result"], 80),
                tool = word("tool", 16),
                hidden = jsonBool(d["hidden"]) == true,
                account = (d["account"] as? String)?.takeIf { lowerHex(it, 16) },
                accountName = word("account_name", 64),
                plan = word("plan", 32),
                why = word("why", 120),
                dir = word("dir", 1024),
                branch = word("branch", 200),
                onto = word("onto", 200),
                files = maxOf(jsonInt(d["files"]) ?: 0L, 0L),
                fate = ScheduleFate.of(d["fate"] as? String),
                decide = jsonBool(d["decide"]) == true,
                said = cleanLines(d["said"], saidMax),
                more = jsonBool(d["more"]) == true,
                sid = (d["sid"] as? String)?.takeIf { lowerHex(it, 32) },
                resume = HostResume.fromJson(d["resume"]),
                prompt = (d["prompt"] as? String)?.let { cleanLines(it, saidMax) },
            )
        }
    }
}

/** 一个现成的任务 */
data class SchedulePreset(
    val id: String,
    val name: String,
    /** 做什么，一句话 */
    val about: String,
    /** 会改文件；不改的只报告 */
    val edits: Boolean,
    val whenRuns: ScheduleWhen,
    val whenText: String,
    /** 交给各种工具的话；没有的那种工具做不了 */
    val prompts: Map<String, String>,
    /** 还要先做什么才用得了；没有是 null */
    val needs: String?,
) {
    /** 交给这种工具的话；它做不了是 null */
    fun prompt(tool: String): String? = prompts[tool]

    companion object {
        internal fun fromJson(x: Any?): SchedulePreset? {
            val d = jsonObject(x) ?: return null
            val id = (d["id"] as? String)?.takeIf { idOK(it) } ?: return null
            val all = jsonObject(d["prompts"]) ?: emptyMap()
            val prompts = LinkedHashMap<String, String>()
            for (t in LaunchTemplate.tools) cleanLines(all[t], ScheduleTask.promptMax).takeIf { it.isNotEmpty() }?.let { prompts[t] = it }
            return SchedulePreset(
                id = id,
                name = clean(d["name"], 64).ifEmpty { id },
                about = clean(d["about"], 300),
                edits = jsonBool(d["edits"]) == true,
                whenRuns = ScheduleWhen.fromJson(d),
                whenText = clean(d["when"], 120),
                prompts = prompts,
                needs = clean(d["needs"], 200).takeIf { it.isNotEmpty() },
            )
        }

        /** 编号：小写字母、数字、「-」，最多 32 个 */
        internal fun idOK(s: String): Boolean = s.length in 1..32 && s.all { it in 'a'..'z' || it in '0'..'9' || it == '-' }
    }
}

/** 那台电脑上的定时任务（回话里的 schedule） */
data class HostSchedule(
    /** 这一份的摘要：再要时带上它，没变就不再给一遍 */
    val digest: String,
    /** 这台手机加得了、改得了、能现在就跑（那台电脑还要允许它远程启动）；不能时只能看、关、删、合并 */
    val canAdd: Boolean,
    val tasks: List<ScheduleTask>,
    /** 跑过的、正在跑的，最近的在前（最近的 60 次和改动还等着决定的） */
    val runs: List<ScheduleRun>,
    /** 更早的、没给的有几次 */
    val more: Long,
    /** 现成的任务，照值不值得排的 */
    val presets: List<SchedulePreset>,
) {
    fun task(id: String): ScheduleTask? = tasks.firstOrNull { it.id == id }
    fun run(id: String): ScheduleRun? = runs.firstOrNull { it.id == id }
    fun preset(id: String): SchedulePreset? = presets.firstOrNull { it.id == id }

    /** 一个任务跑过的，最近的在前 */
    fun runsOf(task: String): List<ScheduleRun> = runs.filter { it.task == task }

    companion object {
        fun fromJson(x: Any?): HostSchedule? {
            val d = jsonObject(x) ?: return null
            val h = (d["h"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
            val tasks = jsonArray(d["tasks"]) ?: return null
            return HostSchedule(
                digest = h,
                canAdd = jsonBool(d["add"]) == true,
                tasks = tasks.take(100).mapNotNull { ScheduleTask.fromJson(it) }.distinctBy { it.id },
                runs = (jsonArray(d["runs"]) ?: emptyList()).take(1000).mapNotNull { ScheduleRun.fromJson(it) }.distinctBy { it.id },
                more = maxOf(jsonInt(d["more"]) ?: 0L, 0L),
                presets = (jsonArray(d["presets"]) ?: emptyList()).take(100).mapNotNull { SchedulePreset.fromJson(it) }.distinctBy { it.id },
            )
        }
    }
}

/** 「看看会用哪个」里的一个账号 */
data class ScheduleCandidate(
    /** 在这个配对里的编号（AccountStatus.id）、短名字；会用一个这个配对看不到的时是空的 */
    val id: String,
    val name: String,
    val plan: String?,
    val usable: Boolean,
    /** 用不了的原因码（basic 是基础套餐）；能用的是 null */
    val code: String?,
    /** 能用的：为什么先用它；用不了的：为什么不用 */
    val why: String,
) {
    /** 这个配对看不到的（那台电脑只说头一个会用的是这样的） */
    val hidden: Boolean get() = id.isEmpty()

    companion object {
        internal fun fromJson(x: Any?): ScheduleCandidate? {
            val d = jsonObject(x) ?: return null
            val id = (d["account"] as? String ?: "").let { if (lowerHex(it, 16)) it else "" }
            if (id.isEmpty() && jsonBool(d["hidden"]) != true) return null
            return ScheduleCandidate(
                id = id,
                name = clean(d["account_name"], 64).ifEmpty { id },
                plan = clean(d["plan"], 32).takeIf { it.isNotEmpty() },
                usable = jsonBool(d["usable"]) == true,
                code = clean(d["code"], 32).takeIf { it.isNotEmpty() },
                why = clean(d["why"], 120),
            )
        }
    }
}

/** 照一个模板自动挑的话现在会用哪个账号（回话里的 pick）：照会用的先后，用不了的在后面 */
data class SchedulePick(
    val accounts: List<ScheduleCandidate>,
    /** 一个能用的都没有时说为什么；有是 null */
    val none: String?,
) {
    companion object {
        internal fun fromJson(x: Any?): SchedulePick? {
            val d = jsonObject(x) ?: return null
            val list = jsonArray(d["accounts"]) ?: return null
            return SchedulePick(
                list.take(200).mapNotNull { ScheduleCandidate.fromJson(it) }.distinctBy { it.id },
                clean(d["none"], 300).takeIf { it.isNotEmpty() },
            )
        }
    }
}

/** 要加的、要改的：没写的是 null（改的时候不动，加的时候照现成的任务、默认的来） */
data class ScheduleChange(
    /** 照哪个会话模板（启动器的说明里的编号） */
    val template: String? = null,
    /** 现成的任务的编号（只有加的时候有） */
    val preset: String? = null,
    val name: String? = null,
    val prompt: String? = null,
    /** 在哪个文件夹（那台电脑的授权目录里的，照它列的写法） */
    val dir: String? = null,
    val whenRuns: ScheduleWhen? = null,
    /** 用哪个账号（AccountStatus.id）；空的是自动挑 */
    val account: String? = null,
    val branch: Boolean? = null,
) {
    /** 那几项，照固定的先后；有一样不像样是 null */
    internal val fields: String?
        get() {
            val s = StringBuilder()
            if (template != null) {
                if (!lowerHex(template, 8)) return null
                s.append(",\"t\":\"$template\"")
            }
            if (preset != null) {
                if (!SchedulePreset.idOK(preset)) return null
                s.append(",\"p\":\"$preset\"")
            }
            if (name != null) {
                if (!nameOK(name)) return null
                s.append(",\"n\":").append(LaunchAsk.quoted(ManageOp.trimmed(name)))
            }
            if (prompt != null) {
                if (!promptOK(prompt)) return null
                s.append(",\"l\":").append(quoted(ManageOp.trimmed(prompt)))
            }
            if (dir != null) {
                if (!LaunchAsk.dirOK(dir)) return null
                s.append(",\"d\":").append(LaunchAsk.quoted(dir))
            }
            if (whenRuns != null) {
                if (!whenRuns.ok) return null
                s.append(",\"days\":[").append(whenRuns.days.joinToString(",")).append("],\"at\":[")
                s.append(whenRuns.times.joinToString(",") { "\"$it\"" }).append("],\"w\":${whenRuns.weeks}")
            }
            if (account != null) {
                if (account.isNotEmpty() && !lowerHex(account, 16)) return null
                s.append(",\"a\":\"${account.ifEmpty { "auto" }}\"")
            }
            if (branch != null) s.append(",\"br\":$branch")
            return s.toString()
        }

    companion object {
        /** 名字能不能发（去掉首尾的空白以后）：有、最多 40 个字、没有控制字符 */
        fun nameOK(s: String): Boolean {
            val u = scalars(ManageOp.trimmed(s))
            return u.size in 1..ScheduleTask.nameMax && u.none { Character.getType(it) == Character.CONTROL.toInt() }
        }

        /** 交给会话的话能不能发（去掉首尾的空白以后）：有、不太长；换行、tab 可以有，别的控制字符不行 */
        fun promptOK(s: String): Boolean {
            val t = ManageOp.trimmed(s)
            val u = scalars(t)
            return u.size in 1..ScheduleTask.promptMax && utf8(t).size <= ScheduleTask.promptBytes &&
                u.none { Character.getType(it) == Character.CONTROL.toInt() && it != '\n'.code && it != '\t'.code }
        }

        /** 同 LaunchAsk.quoted，换行、tab 写成两个字符的：最长的话加上它们也放得下（ManageOp.payloadMax） */
        internal fun quoted(s: String): String =
            s.split('\n').joinToString("\\n", "\"", "\"") { line ->
                line.split('\t').joinToString("\\t") { LaunchAsk.quoted(it).removeSurrounding("\"") }
            }
    }
}

/**
 * 请那台电脑做定时任务的哪一样（ManageOp.Schedule，cca schedule …）：那台电脑的账号的状态里有 schedule（HostStatus.hasSchedule）、让这台手机管理它时才有，
 * 回话经 RemoteClient.schedule 读。加、改、打开、现在就跑另要那台电脑允许它远程启动（HostSchedule.canAdd；不能是 no_launch）
 */
sealed class ScheduleAsk {
    /** 有哪些、最近几次怎么样；have：手里那一份的摘要（HostSchedule.digest），没变回 Same */
    data class Listed(val have: String?) : ScheduleAsk()

    /** 一次运行的全部：它最后说的全文、交给它的话 */
    data class Log(val run: String) : ScheduleAsk()

    /** 照这个模板自动挑的话现在会用哪个账号（太旧的额度那台电脑先重新查，要等一会儿） */
    data class Pick(val template: String) : ScheduleAsk()

    /** 加一个：照哪个模板、做什么（现成的任务，或者名字和要说的话）都要有 */
    data class Add(val change: ScheduleChange) : ScheduleAsk()

    /** 改一个：只写改了的 */
    data class Edit(val task: String, val change: ScheduleChange) : ScheduleAsk()

    data class Turn(val task: String, val on: Boolean) : ScheduleAsk()

    data class Remove(val task: String) : ScheduleAsk()

    /** 现在就跑一次（关着的也行） */
    data class Run(val task: String) : ScheduleAsk()

    /** 把一次运行在单独的分支里改的合进仓库现在的分支（只在那台电脑上，不推送） */
    data class Merge(val run: String) : ScheduleAsk()

    /** 那些改动不要了：那台电脑先要同意（schedule_drop），granted 是手机上已经同意了它问的那几句（启动器自己算这一次运行的范围） */
    data class Drop(val run: String, val granted: Boolean) : ScheduleAsk()

    /** MANAGE 里 "op": 后面的；编号不是那个样子、缺了要有的是 null */
    internal val fields: String?
        get() = when (this) {
            is Listed -> when {
                have == null -> "\"schedule_list\""
                lowerHex(have, 16) -> "\"schedule_list\",\"h\":\"$have\""
                else -> null
            }
            is Log -> about("log", run, 16)
            is Pick -> if (lowerHex(template, 8)) "\"schedule_pick\",\"t\":\"$template\"" else null
            is Add ->
                if (change.template == null || (change.preset == null && (change.name == null || change.prompt == null))) null
                else change.fields?.let { "\"schedule_add\"$it" }
            is Edit -> {
                val head = about("edit", task, 8)
                val rest = change.fields
                if (change.preset != null || head == null || rest.isNullOrEmpty()) null else head + rest
            }
            is Turn -> about(if (on) "on" else "off", task, 8)
            is Remove -> about("rm", task, 8)
            is Run -> about("run", task, 8)
            is Merge -> about("merge", run, 16)
            is Drop -> about("drop", run, 16)?.let { it + if (granted) ",\"g\":\"schedule_drop\"" else "" }
        }

    private fun about(verb: String, id: String, n: Int): String? = if (lowerHex(id, n)) "\"schedule_$verb\",\"id\":\"$id\"" else null

    /** 那台电脑要多等一会儿的（重新查几个账号的额度，先结束那个会话再合并、删掉：phone.rs 的 slow） */
    internal val slow: Boolean get() = this is Pick || this is Merge || this is Drop
}

/** 定时任务的回话（RemoteClient.schedule） */
sealed class ScheduleReply {
    /** 手里的那一份还是新的 */
    data object Same : ScheduleReply()

    /** 现在的那一份（没列出来是 null：再要一次）；text：做完了说的那句（只是看的是空的）；started：现在就跑的是哪一次运行 */
    data class Done(val text: String, val schedule: HostSchedule?, val started: String?) : ScheduleReply()

    /** 一次运行的全部 */
    data class Run(val run: ScheduleRun) : ScheduleReply()

    /** 现在会用哪个账号 */
    data class Picked(val pick: SchedulePick) : ScheduleReply()

    /** 那台电脑开始做了，一时没做完：过一会儿再看 */
    data object Pending : ScheduleReply()

    /** 要先同意（schedule_drop）：那台电脑上的 cca 问的几句，同意了带着 granted 再请一次 */
    data class Consent(val title: String, val question: String, val detail: String) : ScheduleReply()

    /** 那台电脑说不做：原因码（no_launch、no_task、no_run、no_template、no_account、denied、rate、running、error、bad……）、那台电脑写的原因 */
    data class Refused(val code: String, val text: String) : ScheduleReply()

    /** 没等到回话（同 ManageResult.Failed） */
    data class Failed(val failure: RemoteFailure) : ScheduleReply()

    companion object {
        /**
         * MANAGED 帧的内容：看的 {"v":1,"ok":true,"schedule":{…}}、{"v":1,"ok":true,"same":true}、"run":{…}、"pick":{…}，改的另有 text、
         * 现在就跑的另有 started；没做的和 ManageResult.parse 一样；样子不对是 null
         */
        fun parse(payload: ByteArray): ScheduleReply? {
            val j = parsed(payload) ?: return null
            return when (val r = ManageResult.parse(payload) ?: return null) {
                is ManageResult.Done -> when {
                    jsonBool(j["same"]) == true -> Same
                    j.containsKey("run") -> ScheduleRun.fromJson(j["run"])?.let { Run(it) }
                    j.containsKey("pick") -> SchedulePick.fromJson(j["pick"])?.let { Picked(it) }
                    else -> Done(r.text, HostSchedule.fromJson(j["schedule"]), (j["started"] as? String)?.takeIf { lowerHex(it, 16) })
                }
                ManageResult.Pending -> Pending
                is ManageResult.Consent ->
                    if (r.item == "schedule_drop") Consent(r.title, r.question, r.detail) else Refused("host_consent", "")
                is ManageResult.Refused -> Refused(r.code, r.text)
                is ManageResult.Failed -> Failed(r.failure)
            }
        }
    }
}
