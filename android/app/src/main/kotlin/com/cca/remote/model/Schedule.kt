// 「远程会话」页里的「定时任务」（iPhone 的 Model/Schedule.swift，Mac App 的 ScheduleDraft.swift；docs/dev/schedule.md「手机上」）：几台电脑的合在一起怎么排、加一个和改一个
// 时填的东西、一次运行的详情。请求在 AppModel 里（schedule、saveScheduleTask、loadScheduleRun……），都是经远程管理请那台电脑上的 cca 做的。和「共享会话」那一页
// （Share.kt）一样是不变的：改的时候 copy，key 认是哪一次打开的
package com.cca.remote.model

import com.cca.remote.kit.HostSchedule
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ScheduleChange
import com.cca.remote.kit.SchedulePick
import com.cca.remote.kit.SchedulePreset
import com.cca.remote.kit.ScheduleRun
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.ScheduleWhen
import com.cca.remote.ui.Texts
import com.cca.remote.ui.scheduleLacks

/** 「远程会话」页看哪一样（Mac App 的 RemoteView；AppState.remoteMode 记着，默认会话）：可以接入的会话，还是定时任务 */
enum class RemoteMode(val raw: String) {
    Sessions("sessions"),
    Schedule("schedule"),
    ;

    companion object {
        fun of(raw: String?): RemoteMode = entries.firstOrNull { it.raw == raw } ?: Sessions
    }
}

/**
 * 一台电脑的定时任务（页上的一组）。同一台电脑经几个 Team 配对时有几份：任务、运行都是那几个，只是各自看得到的账号不一样。合成一组，一个任务、一次运行用看得到
 * 它的账号的那个配对给的那一份；点它的按钮也经那个配对（Row.peer）
 */
data class ScheduleShelf(
    /** 标题写的、新建任务用的配对：能加任务的在前，再是要到了的、能管理的 */
    val peer: Peer,
    /** 这台电脑的几个配对 */
    val peers: List<Peer>,
    val manageable: Boolean,
    /** 要到了（一份都没要到时下面几样是空的） */
    val loaded: Boolean,
    val canAdd: Boolean,
    val tasks: List<Row<ScheduleTask>>,
    val runs: List<Row<ScheduleRun>>,
    val more: Long,
    val presets: List<SchedulePreset>,
) {
    /** 一个配对要到的 */
    data class Source(
        val peer: Peer,
        /** 那台电脑的编号（HostCost.me，空的认不出） */
        val me: String = "",
        /** 那台电脑让这台手机远程管理 */
        val manageable: Boolean = true,
        val doc: HostSchedule? = null,
        /** 什么时候要到的 */
        val at: Double = 0.0,
    )

    data class Row<T>(val peer: Peer, val item: T)

    val id: String get() = (peers.firstOrNull() ?: peer).pid

    /** 照一个现成的任务加过几个 */
    fun added(p: SchedulePreset): Int = tasks.count { it.item.preset == p.id }

    companion object {
        /** 照配对的先后一台电脑一组（me 一样的是同一台） */
        fun make(all: List<Source>): List<ScheduleShelf> {
            val groups = ArrayList<ArrayList<Source>>()
            for (s in all) {
                val same = if (s.me.isEmpty()) null else groups.firstOrNull { it[0].me == s.me }
                if (same != null) same += s else groups += arrayListOf(s)
            }
            return groups.map { one(it) }
        }

        private fun one(g: List<Source>): ScheduleShelf {
            // 有哪些任务、运行照最后要到的那一份：刚在一个配对上删了、加了的，别的配对手里的还是旧的
            val docs = g.mapNotNull { s -> s.doc?.let { Row(s.peer, it) to s.at } }.sortedByDescending { it.second }.map { it.first }
            val main = g.firstOrNull { it.doc?.canAdd == true } ?: g.firstOrNull { it.doc != null } ?: g.firstOrNull { it.manageable } ?: g[0]
            fun <T : Any> pick(ids: List<String>, find: (HostSchedule, String) -> T?, sees: (T) -> Boolean): List<Row<T>> =
                ids.mapNotNull { id ->
                    val found = docs.mapNotNull { d -> find(d.item, id)?.let { Row(d.peer, it) } }
                    found.firstOrNull { sees(it.item) } ?: found.firstOrNull()
                }
            val newest = docs.firstOrNull()?.item
            return ScheduleShelf(
                peer = main.peer, peers = g.map { it.peer }, manageable = g.any { it.manageable }, loaded = docs.isNotEmpty(), canAdd = main.doc?.canAdd == true,
                tasks = pick(newest?.tasks.orEmpty().map { it.id }, { d, id -> d.task(id) }) { if (it.fixed) it.account != null else it.pick?.hidden != true },
                runs = pick(newest?.runs.orEmpty().map { it.id }, { d, id -> d.run(id) }) { !it.hidden },
                more = newest?.more ?: 0L, presets = newest?.presets.orEmpty(),
            )
        }
    }
}

/** 一天里的一个时间（时间那几行的一行）：从零点起几分钟 */
data class ScheduleTime(val minutes: Int) {
    val text: String get() = (minutes / 60).toString().padStart(2, '0') + ":" + (minutes % 60).toString().padStart(2, '0')

    companion object {
        /** HH:MM；看不懂是 null */
        fun of(text: String): ScheduleTime? {
            val p = text.split(':').map { it.toIntOrNull() }
            val h = p.getOrNull(0) ?: return null
            val m = p.getOrNull(1) ?: return null
            return if (p.size == 2 && h in 0..23 && m in 0..59) ScheduleTime(h * 60 + m) else null
        }
    }
}

/** 用哪个账号：自动挑、指定一个（账号的编号，LaunchAccount.id），或者电脑上指定的那个这台手机看不到（不改就还是它） */
sealed interface ScheduleAccount {
    data object Auto : ScheduleAccount

    data class One(val id: String) : ScheduleAccount

    data object Unseen : ScheduleAccount

    companion object {
        fun of(t: ScheduleTask): ScheduleAccount = if (t.fixed) t.account?.let { One(it) } ?: Unseen else Auto
    }
}

/**
 * 加一个、改一个时填的东西（iPhone、Mac App 的同名一个）。发给那台电脑的只写和现成的任务、原来不一样的；话对不对、时间行不行由 cca 查，不行的原因写在那一页里
 */
data class ScheduleDraft(
    /** 第几次打开的（AppModel 给的，回话照它认这一页还在不在） */
    val key: Long,
    val peer: Peer,
    /** 改的是哪一个（加的时候是 null） */
    val original: ScheduleTask?,
    /** 从哪个现成的任务来的：加的时候是照着加的那个，改的时候是它原来照着加的那个（换了工具，话跟着换）；自己写的是 null */
    val preset: SchedulePreset?,
    val name: String,
    /** 要说的话 */
    val prompt: String,
    /** 选着的会话模板；改的时候原来的那个这台手机上没列出来，也没换的是 null */
    val template: LaunchTemplate? = null,
    /** 在哪个文件夹里做（模板没写文件夹的才有用）；还没选是空的 */
    val dir: String,
    /** 星期几（星期一是 1、星期日是 7）、几周一轮、几点 */
    val days: Set<Int>,
    val weeks: Int,
    val times: List<ScheduleTime>,
    val account: ScheduleAccount,
    /** 在单独的 git 分支里做。加的时候关掉才写（不写时文件夹在 git 仓库里就是） */
    val branch: Boolean,
    /** 「看看会用哪个」问到的 */
    val picks: SchedulePick? = null,
    val picksLoading: Boolean = false,
    val picksError: String? = null,
    /** 没存成的原因（写在那一页里） */
    val error: String? = null,
    /** 正在存（按钮先停用） */
    val saving: Boolean = false,
    /** 话是 App 换的（换了模板）第几次：输入框照它换上新的那一句（打着的字在输入框自己那里，晚一拍才到这里：ui/ScheduleViews.kt） */
    val reworded: Int = 0,
) {
    /** 那个会话用哪个工具；还没选模板是 null */
    val tool: String? get() = template?.tool ?: original?.tool

    /** 换了模板（加的时候总是） */
    val moved: Boolean get() = original == null || (template != null && template.id != original.template)

    /** 模板写好了的文件夹；没写是 null（在 dir 里做） */
    val fixedDir: String? get() = template?.let { if (it.pick) null else Texts.nonEmpty(it.dir) }

    /** 在哪个文件夹里做；还没选是 null */
    val place: String? get() = fixedDir ?: Texts.nonEmpty(dir)

    /** 选会话模板。换了工具：话还是现成的那一句的跟着换成给它的，指定的账号不是这种工具的了 */
    fun choose(t: LaunchTemplate): ScheduleDraft {
        val old = tool
        val stock = old?.let { preset?.prompt(it) }
        val said = if (prompt.isEmpty() || stock == prompt) preset?.prompt(t.tool) ?: prompt else prompt
        val next = copy(template = t, prompt = said, reworded = if (said == prompt) reworded else reworded + 1)
        val kept = if (template?.id == t.id) next else next.forgetPicks()
        return if (old != null && old != t.tool) kept.use(ScheduleAccount.Auto) else kept
    }

    fun use(a: ScheduleAccount): ScheduleDraft = if (a == account) this else copy(account = a).forgetPicks()

    /**
     * 那台电脑的授权目录里的（能选的）问到了：选着的不在里面的不算了，只有一个时替人选上。改的时候没换模板的照原来的（可以在授权目录外面）
     */
    fun settle(dirs: List<String>): ScheduleDraft {
        if (fixedDir != null) return this
        val kept = !moved && dir == (original?.dir ?: "")
        val now = if (dir.isNotEmpty() && !kept && dir !in dirs) "" else dir
        return copy(dir = if (now.isEmpty() && dirs.size == 1) dirs[0] else now)
    }

    fun take(p: SchedulePick): ScheduleDraft = copy(picks = p, picksError = null)

    private fun forgetPicks(): ScheduleDraft = copy(picks = null, picksError = null)

    // 时间那几行

    val canAddTime: Boolean get() = times.size < ScheduleWhen.timesMax

    /** 再加一个时间：最后一个以后六小时（已经有了的往后挪） */
    fun addTime(): ScheduleDraft {
        if (!canAddTime) return this
        var m = ((times.lastOrNull()?.minutes ?: (180 - 360)) + 360 + 1440) % 1440
        while (times.any { it.minutes == m }) m = (m + 30) % 1440
        return copy(times = times + ScheduleTime(m))
    }

    fun setTime(at: Int, minutes: Int): ScheduleDraft =
        copy(times = times.mapIndexed { i, t -> if (i == at) ScheduleTime(minutes.coerceIn(0, 24 * 60 - 1)) else t })

    fun removeTime(at: Int): ScheduleDraft = if (times.size > 1) copy(times = times.filterIndexed { i, _ -> i != at }) else this

    fun toggleDay(d: Int): ScheduleDraft = copy(days = if (d in days) days - d else days + d)

    /** 给 cca 的样子：几点照先后、不重复；星期几从星期一起 */
    val whenRuns: ScheduleWhen get() = ScheduleWhen(days.sorted(), times.map { it.minutes }.distinct().sorted().map { ScheduleTime(it).text }, weeks)

    private val cleanName: String get() = ManageOp.trimmed(name)
    private val cleanPrompt: String get() = ManageOp.trimmed(prompt)

    /** 还差什么才能存；都填好了是 null */
    val lacks: String?
        get() = Texts.scheduleLacks(cleanName, cleanPrompt, template = template != null || original != null, place = place != null, days = days.isNotEmpty())

    /** 写过字、改过的：返回键先问一句（「取消」照样关得掉） */
    val typed: Boolean
        get() = cleanName != (original?.name ?: preset?.name ?: "") || cleanPrompt != (original?.prompt ?: tool?.let { preset?.prompt(it) } ?: "")

    /** 请那台电脑加、改的那几项；改的时候什么都没动是空的 */
    val change: ScheduleChange
        get() {
            val w = whenRuns
            val to = if (moved) template?.id else null
            val t = original
            if (t != null) {
                return ScheduleChange(
                    template = to,
                    name = cleanName.takeIf { it != t.name },
                    prompt = cleanPrompt.takeIf { it != t.prompt },
                    dir = dir.takeIf { fixedDir == null && (moved || it != (t.dir ?: "")) },
                    whenRuns = w.takeIf { it != t.whenRuns },
                    account = if (account != ScheduleAccount.of(t)) accountTag else null,
                    branch = branch.takeIf { it != t.branch },
                )
            }
            return ScheduleChange(
                template = to,
                preset = preset?.id,
                name = cleanName.takeIf { it != preset?.name },
                prompt = cleanPrompt.takeIf { s -> preset == null || s != tool?.let { preset.prompt(it) } },
                dir = dir.takeIf { fixedDir == null },
                whenRuns = w.takeIf { it != preset?.whenRuns },
                account = if (account is ScheduleAccount.One) accountTag else null,
                branch = if (branch) null else false,
            )
        }

    /** 空的是自动挑 */
    private val accountTag: String?
        get() = when (account) {
            ScheduleAccount.Auto -> ""
            is ScheduleAccount.One -> account.id
            ScheduleAccount.Unseen -> null
        }

    companion object {
        /** 打开「新建定时任务」「修改定时任务」时填好的样子（模板另外选：choose） */
        fun of(key: Long, peer: Peer, original: ScheduleTask? = null, preset: SchedulePreset? = null): ScheduleDraft {
            val w = original?.whenRuns ?: preset?.whenRuns ?: ScheduleWhen(ScheduleWhen.everyDay, listOf("03:00"))
            return ScheduleDraft(
                key = key, peer = peer, original = original, preset = preset, name = original?.name ?: preset?.name ?: "", prompt = original?.prompt ?: "",
                dir = original?.dir ?: "", days = w.days.toSet(), weeks = w.weeks.coerceIn(1, ScheduleWhen.weeksMax), times = w.times.mapNotNull { ScheduleTime.of(it) },
                account = original?.let { ScheduleAccount.of(it) } ?: ScheduleAccount.Auto, branch = original?.branch ?: true,
            )
        }
    }
}

/** 电脑上的 cca 要先问的（不要这些改动了）：它问的几句原样问，同意了带上同意再请一次 */
data class ScheduleDropAsk(val title: String, val question: String, val detail: String)

/**
 * 一次运行的「详情」那一页：列表里的那一份（说的话最多 400 个字）先显示着，全文再要一次；开着的时候记录变了跟着换。看不到账号的那几次电脑不给全文，不要
 */
data class ScheduleRunPage(
    /** 第几次打开的（同 ScheduleDraft.key） */
    val key: Long,
    val peer: Peer,
    val run: ScheduleRun,
    val loading: Boolean = false,
    /** 要着的时候记录又变了：要完再要一次 */
    val again: Boolean = false,
    val error: String? = null,
    val ask: ScheduleDropAsk? = null,
) {
    fun take(r: ScheduleRun): ScheduleRunPage = copy(run = r, error = null)
}
