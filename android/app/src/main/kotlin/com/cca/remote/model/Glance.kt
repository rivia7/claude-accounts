// 小组件显示的那一份（iPhone 的 ios/Glance 的 GlanceSnapshot、GlanceTimeline、GlanceLink、GlanceText、GlanceSample，和 ios/App/Model/Glance+App.swift
// 照总览的口径算的那一半）：App 每次取到各台电脑放上来的账号状态时算好（AppModel.updateGlance），封好存进 App 自己的目录（GlanceStore）；
// 小组件（widget/）只读、只画，不联网、碰不到配对的密钥。docs/dev/android.md「小组件」
package com.cca.remote.model

import com.cca.remote.kit.Json
import com.cca.remote.kit.jsonArray
import com.cca.remote.kit.jsonBool
import com.cca.remote.kit.jsonNumber
import com.cca.remote.kit.jsonObject
import com.cca.remote.ui.MiniUsage
import com.cca.remote.ui.Texts
import com.cca.remote.ui.mood
import com.cca.remote.ui.toolName
import java.io.File
import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder
import kotlin.math.floor
import kotlin.math.max

/**
 * 小组件显示的「各个账号现在怎样」：只有要显示的字和数——账号的别名、现在怎样、几条用量、头像的字和颜色、哪台电脑——没有密钥，也没有放上来时
 * 本来就不给的邮箱、账号表的键。taken：App 取到这些的时候（秒；小组件写「几分钟前更新」）；accounts：官方账号（第三方 API 没有额度），
 * 几台电脑上的同一个账号只有一份（和总览留的是同一份），照总览的先后
 */
data class GlanceSnapshot(val taken: Double, val accounts: List<GlanceAccount>) {
    fun toJson(): Map<String, Any?> = mapOf("v" to VERSION, "taken" to taken, "accounts" to accounts.map { it.toJson() })

    companion object {
        /** 存的格式的版本：认不出的当没有（加字段给默认值，不用换它） */
        const val VERSION = 1L

        /** 照总览的口径算（iPhone 的 GlanceSnapshot.init(_:taken:)）：几台电脑上的同一个账号只留一份（Pages.overview：和总览留的是同一份） */
        fun of(rows: List<HostedAccount>, taken: Double): GlanceSnapshot =
            GlanceSnapshot(taken, Pages.overview(rows.filter { !it.account.isAPI }, taken).map { GlanceAccount.of(it, taken) })

        /** 解不开（坏了、版本认不出）是 null：小组件照没配对过的画 */
        fun fromJson(v: Any?): GlanceSnapshot? {
            val o = jsonObject(v) ?: return null
            if ((o["v"] as? Long) != VERSION) return null
            val taken = jsonNumber(o["taken"]) ?: return null
            val list = jsonArray(o["accounts"]) ?: return null
            return GlanceSnapshot(taken, list.map { GlanceAccount.fromJson(it) ?: return null })
        }
    }
}

/** 一个账号（字段照 kit 的 AccountStatus 和总览卡片） */
data class GlanceAccount(
    /** 配对编号、这个配对里认这个账号的编号：点它打开 App 里这个账号的那一页 */
    val pid: String,
    val account: String,
    /** claude、codex、agy */
    val tool: String,
    val name: String,
    /** 头像里的字、颜色（那台电脑给的「#RRGGBB」） */
    val badge: String,
    val color: String?,
    val busy: Boolean,
    /** 现在怎样（总览卡片上那句话）；later：额度用完的窗口重置以后的样子（到了那时小组件换成它） */
    val state: GlanceState,
    val later: GlanceState? = null,
    /** 总览卡片上的小条：5 小时、本周、按模型（Antigravity 是各组里用得最多的） */
    val meters: List<GlanceMeter>,
) {
    val id: String get() = "$pid/$account"

    /** at 那时候的样子：额度用完的到了恢复的时候是 later */
    fun stateAt(at: Double): GlanceState {
        val l = later
        val from = l?.from
        return if (l != null && from != null && at >= from) l else state
    }

    fun toJson(): Map<String, Any?> =
        mapOf(
            "pid" to pid, "account" to account, "tool" to tool, "name" to name, "badge" to badge, "color" to color, "busy" to busy,
            "state" to state.toJson(), "later" to later?.toJson(), "meters" to meters.map { it.toJson() },
        )

    companion object {
        /** iPhone 的 GlanceAccount.init(_:now:) */
        fun of(r: HostedAccount, now: Double): GlanceAccount {
            val a = r.account
            val mood = AccountMood(a, now)
            // 额度用完的：到了恢复的时候（用完的窗口里最晚重置的那个）小组件换成那时的样子（数据还是这一份，只是过了重置时间）
            val until = (mood.trouble as? AccountTrouble.UsedUp)?.until
            val later = if (until != null && until > now) GlanceState.of(AccountMood(a, until + 1), until + 1, from = until) else null
            val u = a.usage
            return GlanceAccount(
                pid = r.peer.pid, account = a.id, tool = a.tool, name = a.name, badge = a.badge, color = a.color, busy = a.busy,
                state = GlanceState.of(mood, now), later = later,
                meters = u?.let { MiniUsage.rows(it, now).map { row -> GlanceMeter.of(row, it.stale) } } ?: emptyList(),
            )
        }

        fun fromJson(v: Any?): GlanceAccount? {
            val o = jsonObject(v) ?: return null
            return GlanceAccount(
                pid = o["pid"] as? String ?: return null,
                account = o["account"] as? String ?: return null,
                tool = o["tool"] as? String ?: return null,
                name = o["name"] as? String ?: return null,
                badge = o["badge"] as? String ?: "",
                color = o["color"] as? String,
                busy = jsonBool(o["busy"]) ?: false,
                state = GlanceState.fromJson(o["state"]) ?: return null,
                later = o["later"]?.let { GlanceState.fromJson(it) ?: return null },
                meters = (jsonArray(o["meters"]) ?: emptyList()).map { GlanceMeter.fromJson(it) ?: return null },
            )
        }
    }
}

/** from：从什么时候起是这样（later 才有）；useFirst：建议先用（沙漏）；risk：高危风控或封号警示（低中风险为 null） */
data class GlanceState(val from: Double? = null, val line: String, val mark: GlanceMark, val useFirst: Boolean, val risk: String? = null) {
    fun toJson(): Map<String, Any?> = mapOf("from" to from, "line" to line, "mark" to mark.raw, "useFirst" to useFirst, "risk" to risk)

    companion object {
        /** iPhone 的 GlanceState.init(_:now:from:)：那句话是总览卡片上的（Texts.mood） */
        fun of(m: AccountMood, now: Double, from: Double? = null): GlanceState =
            GlanceState(from, Texts.mood(m, now), GlanceMark.of(m), m.useFirst != null, m.riskGlance)

        fun fromJson(v: Any?): GlanceState? {
            val o = jsonObject(v) ?: return null
            return GlanceState(
                from = jsonNumber(o["from"]),
                line = o["line"] as? String ?: return null,
                mark = GlanceMark.entries.firstOrNull { it.raw == o["mark"] } ?: return null,
                useFirst = jsonBool(o["useFirst"]) ?: false,
                risk = (o["risk"] as? String)?.takeIf { it.isNotEmpty() },
            )
        }
    }
}

/**
 * 那句话前面的小记号（和总览一样，颜色只表达状态）：在用绿点、未登录灰点、账号不符 / 登录失效 / 节点选错了橙点、端口 / 出口有问题红点、
 * 额度用完灰色的月亮，空闲不画
 */
enum class GlanceMark(val raw: String) {
    None("none"),
    Busy("busy"),
    LoggedOut("loggedOut"),
    Warn("warn"),
    Bad("bad"),
    UsedUp("usedUp"),
    ;

    companion object {
        /** 和总览卡片上那句话前面的一样（Overview 的 DeskMoodMark）：有问题时是问题的颜色，在用、没问题是绿点 */
        fun of(m: AccountMood): GlanceMark =
            when (m.trouble) {
                is AccountTrouble.UsedUp -> UsedUp
                AccountTrouble.LoggedOut -> LoggedOut
                AccountTrouble.WrongAccount, AccountTrouble.Expired, AccountTrouble.WrongNode -> Warn
                is AccountTrouble.Exit, AccountTrouble.PortClosed -> Bad
                null -> if (m.busy) Busy else None
            }
    }
}

/**
 * 一条用量。label：「5h」「周」、模型名；percent：用了百分之几（null 是还没有数据，写「—」）；resets：什么时候重置（过了就写「已重置」）；
 * reset：cca 已经算好是重置过的；stale：cca 说数据已经过时（灰着）
 */
data class GlanceMeter(val label: String, val percent: Double?, val resets: Double?, val reset: Boolean = false, val stale: Boolean) {
    /** 和 kit 的 UsageWindow.isReset 一样 */
    fun isReset(at: Double): Boolean = reset || (resets != null && resets <= at)

    fun toJson(): Map<String, Any?> = mapOf("label" to label, "percent" to percent, "resets" to resets, "reset" to reset, "stale" to stale)

    companion object {
        fun of(r: MiniUsage.Row, stale: Boolean): GlanceMeter =
            GlanceMeter(r.label, r.window?.utilization, r.window?.resetsEpoch, r.window?.reset ?: false, stale)

        fun fromJson(v: Any?): GlanceMeter? {
            val o = jsonObject(v) ?: return null
            return GlanceMeter(
                label = o["label"] as? String ?: return null,
                percent = jsonNumber(o["percent"]),
                resets = jsonNumber(o["resets"]),
                reset = jsonBool(o["reset"]) ?: false,
                stale = jsonBool(o["stale"]) ?: false,
            )
        }
    }
}

/** AppModel 写给小组件的那一份交给它：存好了是 true（CcaApp 给的是 widget 的 GlanceFeed：存好、让小组件重画；单元测试里换成记下来的） */
fun interface GlanceSink {
    suspend fun write(s: GlanceSnapshot?): Boolean
}

/**
 * 存在 App 自己的、不备份的目录（dir 是 noBackupFilesDir，文件 glance.bin），用配对的密钥那一把钥匙封着（iPhone 存在钥匙串里：只在这台设备上，
 * 开机后第一次解锁以后就读得到）；附带的数据是「glance」。开不了、解不开的当没有
 */
class GlanceStore(dir: File, private val box: SecretBox) {
    private val file = File(dir, FILE)

    fun read(): GlanceSnapshot? =
        try {
            if (file.isFile) box.open(file.readBytes(), AAD)?.let { GlanceSnapshot.fromJson(Json.parse(it)) } else null
        } catch (e: Exception) {
            // 读不了（IOException）、里面不是 JSON
            null
        }

    /** 换成这一份（null 是删掉：没有配对的电脑了）；写成了是 true */
    fun write(s: GlanceSnapshot?): Boolean =
        try {
            if (s == null) {
                file.delete() || !file.exists()
            } else {
                writeAtomically(file, box.seal(Json.bytes(s.toJson()), AAD))
                true
            }
        } catch (e: Exception) {
            // 写不了（IOException）、密钥库出错（RemoteFailure）
            false
        }

    private companion object {
        const val FILE = "glance.bin"
        const val AAD = "glance"
    }
}

/**
 * 小组件什么时候重画（iPhone 的 GlanceTimeline：WidgetKit 照时间线换；这边到了下一个时候闹钟叫小组件重画，widget 的 Ticks）：「几分钟前更新」
 * 该换字的时候（GlanceText.updated 的分档，一天以后每天一次）；账号的用量到了重置时间、额度用完的到了恢复的时候。几个小组件可能各看一个工具：
 * 算所有工具的。数据换了 App 让小组件整个重来（GlanceFeed.write）
 */
object GlanceTimeline {
    fun next(s: GlanceSnapshot?, now: Double): Double? {
        if (s == null) return null
        val at = ArrayList<Double>()
        GlanceText.updatedSteps.mapTo(at) { s.taken + it }
        at.add(s.taken + DAY * (floor((now - s.taken) / DAY) + 1))
        for (a in s.accounts) {
            a.later?.from?.let { at.add(it) }
            a.meters.mapNotNullTo(at) { it.resets }
        }
        return at.filter { it > now }.minOrNull()
    }

    private const val DAY = 86400.0
}

/** 点小组件打开 App 的哪儿（AppModel.open 认）：一个账号的那一页、总览的某个工具 */
object GlanceLink {
    sealed interface Target {
        data class Account(val pid: String, val account: String) : Target

        data class Overview(val tool: String?) : Target
    }

    fun account(a: GlanceAccount): String = "cca-remote://account?p=" + enc(a.pid) + "&a=" + enc(a.account)

    fun overview(tool: String): String = "cca-remote://overview?t=" + enc(tool)

    /** cca-remote://account?p=配对&a=账号、cca-remote://overview?t=工具；别的链接（配对的）是 null。一个键写了几次的认头一个，缺了配对或者账号的打开总览 */
    fun parse(link: String): Target? {
        val u = try {
            URI(link)
        } catch (e: Exception) {
            return null
        }
        if (u.scheme != "cca-remote" || (u.host != "account" && u.host != "overview")) return null
        val q = LinkedHashMap<String, String>()
        for (kv in u.rawQuery?.split('&') ?: emptyList()) {
            val i = kv.indexOf('=')
            if (i <= 0) continue
            val k = dec(kv.substring(0, i)) ?: continue
            val v = dec(kv.substring(i + 1)) ?: continue
            q.putIfAbsent(k, v)
        }
        val p = q["p"]
        val a = q["a"]
        return if (u.host == "account" && p != null && a != null) Target.Account(p, a) else Target.Overview(q["t"])
    }

    private fun enc(s: String): String = URLEncoder.encode(s, "UTF-8")

    private fun dec(s: String): String? =
        try {
            URLDecoder.decode(s, "UTF-8")
        } catch (e: IllegalArgumentException) {
            null
        }
}

/** 小组件上的几句（iPhone 的 GlanceText 和 GlanceView 里写着的；工具的叫法、百分比用 App 的 Texts.toolName、Texts.percent） */
object GlanceText {
    /**
     * 小组件上的「几分钟前更新」：说法和 App 的 Texts.agoPhrase 一样，分得粗一点（5 分钟以内每分钟、一小时以内每 5 分钟、再往后每小时换一次字：
     * 小组件只在 GlanceTimeline 的那几个时候重画）
     */
    fun updated(seconds: Double): String {
        val m = (max(seconds, 0.0) / 60).toInt()
        return when {
            m < 1 -> "刚刚更新"
            m < 5 -> "$m 分钟前更新"
            m < 60 -> "${m / 5 * 5} 分钟前更新"
            m < 1440 -> "${m / 60} 小时前更新"
            else -> "${m / 1440} 天前更新"
        }
    }

    /** 上面那几档换字的时候（离 App 取到数据多少秒） */
    val updatedSteps: List<Double> =
        listOf(60.0, 120.0, 180.0, 240.0) + (300 until 3600 step 300).map { it.toDouble() } + (3600..86400 step 3600).map { it.toDouble() }

    fun count(n: Int): String = "$n 个"

    fun more(n: Int): String = "另有 $n 个账号"

    /** 没有可显示的账号：还没有 App 写的那一份（没配对过、没打开过），或者配对的电脑上没有这个工具的账号 */
    fun empty(paired: Boolean, tool: String): String =
        if (!paired) "打开 cca 和电脑配对后，这里显示各个账号的额度。" else "配对的电脑上没有 " + Texts.toolName(tool) + " 的账号。"

    const val USE_FIRST = "建议先用"

    /** 额度用完的短的一句：地方小、写不下总览卡片上的那句话时（iPhone 的 GlanceView.brief） */
    const val USED_UP = "额度用完"
}

/** 小组件的样子用的一份（加小组件时的预览）：几个说明用的账号，不是谁的真账号（iPhone 的 GlanceSample） */
object GlanceSample {
    fun snapshot(now: Double): GlanceSnapshot {
        fun meter(label: String, p: Double, hours: Double) = GlanceMeter(label, p, now + hours * 3600, stale = false)

        fun account(n: Int, tool: String, name: String, badge: String, color: String, busy: Boolean, line: String, mark: GlanceMark, meters: List<GlanceMeter>) =
            GlanceAccount(
                pid = "sample", account = "$n", tool = tool, name = name, badge = badge, color = color, busy = busy,
                state = GlanceState(line = line, mark = mark, useFirst = false), meters = meters,
            )
        return GlanceSnapshot(
            now - 120,
            listOf(
                account(1, "claude", "工作", "工", "#5B7CFA", true, "在用", GlanceMark.Busy, listOf(meter("5h", 42.0, 2.0), meter("周", 63.0, 50.0))),
                account(2, "claude", "个人", "个", "#2BB3A3", false, "空闲", GlanceMark.None, listOf(meter("5h", 8.0, 4.0), meter("周", 21.0, 100.0))),
                account(3, "claude", "备用", "备", "#E0A030", false, "额度已用完，16:00 恢复", GlanceMark.UsedUp, listOf(meter("5h", 100.0, 1.0), meter("周", 77.0, 30.0))),
                account(4, "codex", "工作", "工", "#5B7CFA", false, "空闲", GlanceMark.None, listOf(meter("5h", 12.0, 3.0), meter("周", 35.0, 70.0))),
                account(5, "agy", "工作", "工", "#5B7CFA", false, "空闲", GlanceMark.None, listOf(meter("5h", 0.0, 5.0), meter("周", 18.0, 90.0))),
            ),
        )
    }
}
