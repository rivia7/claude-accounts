// 每个 Claude 账号触发 SafeGuard 的次数、按次数退避的提醒（Safeguard.swift；宿主的 status.rs 放上来的 safeguard 和 accounts[].sg；Mac App 的是
// PROTOCOL 2.2 的 safeguard），和触发时推来的那条通知（Push.kt 解开）。数字、建议停多久都是电脑上的 cca 算好的，手机不重算，只比时间。
// docs/dev/risk.md「SafeGuard」
package com.cca.remote.kit

import java.time.ZoneId

/** 今天、这一周（周一起）、这个月、数得到的全部各几次 */
data class SafeguardCounts(val today: Int = 0, val week: Int = 0, val month: Int = 0, val total: Int = 0)

/** 次数、分钟：没有、是负数的当 0 */
private fun small(x: Any?): Int = (roundedInt(x) ?: 0L).coerceIn(0L, Int.MAX_VALUE.toLong()).toInt()

/**
 * 一个 Claude 账号触发过几次、现在建议停到什么时候（宿主的 accounts[].sg，status.rs 的 guard_of；第三方 API 账号也有）。
 * 没触发过的、ChatGPT 和 Gemini 的账号、旧版的宿主不给：null
 */
data class AccountSafeguard(
    /** 那台电脑封它的时候的（过了零点还没有新的状态时用 HostSafeguard.counts） */
    val counts: SafeguardCounts,
    val lastEpoch: Double? = null,
    /** 各类几次（多的在前，没写类别的在最后） */
    val kinds: List<Kind> = emptyList(),
    /** 建议停到什么时候（过没过照现在的时间看：pausedUntil）；没有、那台电脑关着提醒的是 null */
    val untilEpoch: Double? = null,
    /** 建议停多久、再触发一次建议停多久（分钟） */
    val minutes: Int = 0,
    val nextMinutes: Int = 0,
) {
    /** 一类几次：text 是给人看的说法（不认得的类别是官方的原名），code 空的是没写类别 */
    data class Kind(val code: String, val text: String, val count: Int) {
        companion object {
            fun fromJson(x: Any?): Kind? {
                val j = jsonArray(x)?.takeIf { it.size == 3 } ?: return null
                val n = small(j[2]).takeIf { it > 0 } ?: return null
                val code = clean(j[0], 40)
                return Kind(code, Texts0.nonEmpty(clean(j[1], 40)) ?: code, n)
            }
        }
    }

    /** 建议停到什么时候；没有、过了的是 null */
    fun pausedUntil(now: Double): Double? = untilEpoch?.takeIf { it > now }

    companion object {
        const val kindsMax = 6

        fun fromJson(x: Any?): AccountSafeguard? {
            val j = jsonObject(x) ?: return null
            val total = small(j["t"]).takeIf { it > 0 } ?: return null
            return AccountSafeguard(
                counts = SafeguardCounts(small(j["d"]), small(j["w"]), small(j["m"]), total),
                lastEpoch = finiteNumber(j["last"]),
                kinds = (jsonArray(j["k"]) ?: emptyList()).take(kindsMax).mapNotNull { Kind.fromJson(it) },
                untilEpoch = finiteNumber(j["until"]),
                minutes = small(j["mins"]),
                nextMinutes = small(j["next"]),
            )
        }
    }
}

/** 整机的（宿主的 safeguard）：数着没有、提不提醒、从什么时候起，今天、这一周、这个月到什么时候。旧版的宿主不给：null（没有「SafeGuard」那一样） */
data class HostSafeguard(
    /** 数着没有：那台电脑的折合金额关着时会话记录没人读，数不了（以前数到的照样有） */
    val on: Boolean,
    /** 触发以后提不提醒（risk_settings 的 safeguard；远程管理能改：ManageOp.RiskSafeguard） */
    val warn: Boolean = false,
    /** 从什么时候起的会话记录都看过；还没统计过是 null */
    val sinceEpoch: Double? = null,
    val dayEndsEpoch: Double? = null,
    val weekEndsEpoch: Double? = null,
    val monthEndsEpoch: Double? = null,
    /** 认不出是哪个账号的一共几次 */
    val unattributed: Int = 0,
) {
    /** 照现在的时间显示的次数：今天、这一周、这个月已经过了的是 0（电脑睡着时放着的还是以前的） */
    fun counts(c: SafeguardCounts, now: Double): SafeguardCounts {
        fun open(ends: Double?): Boolean = ends == null || now < ends
        return SafeguardCounts(
            today = if (open(dayEndsEpoch)) c.today else 0,
            week = if (open(weekEndsEpoch)) c.week else 0,
            month = if (open(monthEndsEpoch)) c.month else 0,
            total = c.total,
        )
    }

    companion object {
        fun fromJson(x: Any?): HostSafeguard? {
            val j = jsonObject(x) ?: return null
            val on = jsonBool(j["on"]) ?: return null
            val ends = jsonArray(j["ends"]) ?: emptyList()
            return HostSafeguard(
                on = on,
                warn = jsonBool(j["warn"]) == true,
                sinceEpoch = finiteNumber(j["since"]),
                dayEndsEpoch = finiteNumber(ends.getOrNull(0)),
                weekEndsEpoch = finiteNumber(ends.getOrNull(1)),
                monthEndsEpoch = finiteNumber(ends.getOrNull(2)),
                unattributed = small(j["none"]),
            )
        }
    }
}

/** 触发 SafeGuard 的通知（宿主的 status.rs 的 slow_note 推的）：哪个账号、今天第几次、建议停到什么时候 */
data class SafeguardNote(
    /** 哪个账号（AccountStatus.id） */
    val account: String,
    /** 会话的说明里的账号摘要（没有是空的） */
    val aid: String,
    val tool: String,
    val name: String,
    /** 今天第几次；零点以前触发的是 0 */
    val today: Int,
    val untilEpoch: Double,
) {
    companion object {
        fun fromJson(x: Any?): SafeguardNote? {
            val j = jsonObject(x) ?: return null
            val a = (j["account"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
            val until = finiteNumber(j["until_epoch"]) ?: return null
            return SafeguardNote(
                account = a,
                aid = (j["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: "",
                tool = clean(j["tool"], 16),
                name = clean(j["name"], 64),
                today = small(j["today"]),
                untilEpoch = until,
            )
        }
    }
}

/** SafeGuard 的几句话（App 和推来的通知用同一份；说法照 Mac App 的 Texts.safeguard…） */
object SafeguardText {
    /** 「建议停到 16:00」（明天的写「明天 09:30」） */
    fun pause(until: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String = "建议停到 " + UsageText.backTime(until, now, zone)

    /** 通知弹出来的标题、正文（时间照 zone 写）：「触发了 SafeGuard」「今天第 2 次，建议停到 16:00 再用」；送到时已经过了的不说停到几点 */
    fun note(n: SafeguardNote, now: Double, zone: ZoneId = ZoneId.systemDefault()): UsageText.NoteText {
        val nth = if (n.today > 0) "今天第 ${n.today} 次" else ""
        val stop = if (n.untilEpoch > now) pause(n.untilEpoch, now, zone) + " 再用" else ""
        val body = listOf(nth, stop).filter { it.isNotEmpty() }.joinToString("，")
        return UsageText.NoteText("触发了 SafeGuard", body.ifEmpty { "别把同样的内容再发一遍" })
    }

    /** 副标题里机器名后面的那一段：「工作 · Claude」 */
    fun who(n: SafeguardNote): String = listOfNotNull(Texts0.nonEmpty(n.name), Texts0.nonEmpty(UsageText.product(n.tool))).joinToString(" · ")
}
