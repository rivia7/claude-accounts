// 电脑上账号的状态（Status.swift：手机上的「总览」「用量统计」「折合金额」「共享与同步」几页）：宿主（cli/src/cmd/remote/status.rs）把那台电脑上
// 各个账号的状态（登录、套餐、用量、每周用量、折合金额、在不在用）和这个配对所在的 Team（Cost.kt）封给这个配对，放到配对所在的服务器上（status_put）；
// 这里查会话列表时一起拿（relay_list 的 have / status，Client.kt）。格式见 docs/dev/remote.md「手机上的账号」。密文和会话的说明一样（标签
// cca-remote-status，密钥 HMAC(P, "cca-remote/v1/status")），和 crypto.rs 的 status_seal、tests/kit/spec.rs 的 status_seal 是同一套
// 用量的几样和 Mac App 的 Protocol/Usage.swift 同名、同样的规矩；Swift 里返回元组的几个方法，这里返回字段名一样的小 data class（AccountUsage.SlotWindow 这样的）
package com.cca.remote.kit

import java.io.ByteArrayOutputStream
import java.time.Instant
import java.time.ZoneId
import java.time.ZonedDateTime
import java.util.zip.DataFormatException
import java.util.zip.Inflater

/** JSON 里的 true / false（数不算） */
fun jsonBool(x: Any?): Boolean? = x as? Boolean

/** 有限的数（null、不是数的是 null） */
fun finiteNumber(x: Any?): Double? = jsonNumber(x)?.takeIf { it.isFinite() }

/** 四舍五入（Swift 的 rounded()：一半的往离 0 远的那边） */
fun roundAway(d: Double): Double {
    val a = Math.abs(d)
    val t = Math.floor(a)
    return Math.copySign(if (a - t >= 0.5) t + 1 else t, d)
}

/** 四舍五入成整数（cca 给的百分比、次数；不是数是 null） */
fun roundedInt(x: Any?): Long? = finiteNumber(x)?.takeIf { Math.abs(it) < 1e15 }?.let { roundAway(it).toLong() }

/** n 个小写的十六进制字符 */
fun lowerHex(s: String, n: Int): Boolean = s.length == n && s.all { it in '0'..'9' || it in 'a'..'f' }

/** 一个用量窗口（5 小时、本周、分模型的、Antigravity 的一个额度）：用了百分之几、什么时候重置、过没过重置时间（cca 算好的 reset） */
data class UsageWindow(
    val utilization: Double?,
    val resetsEpoch: Double? = null,
    val reset: Boolean = false,
) {
    /** 显示时算不算已经重置：cca 算好的 reset，或者重置时间已经过了（放上来的那一份可能是半小时以前的） */
    fun isReset(now: Double): Boolean {
        if (reset) return true
        val at = resetsEpoch ?: return false
        return at <= now
    }

    companion object {
        fun fromJson(x: Any?): UsageWindow? {
            val j = jsonObject(x) ?: return null
            return UsageWindow(finiteNumber(j["utilization"]), finiteNumber(j["resets_epoch"]), jsonBool(j["reset"]) ?: false)
        }
    }
}

/** 判断额度用完的两个窗口；Antigravity 的额度认出是哪一个的（cca 认的 slot） */
enum class QuotaSlot(val raw: String) {
    FiveHour("five_hour"),
    SevenDay("seven_day"),
    ;

    companion object {
        fun of(raw: String?): QuotaSlot? = entries.firstOrNull { it.raw == raw }
    }
}

/** 按模型的每周额度（Claude 的 Fable、Codex 另外计的）：占本周总额度多少是 cca 认出来的 */
data class ModelWindow(
    val name: String,
    val window: UsageWindow,
    /** 最多能用本周总额度的百分之几（Fable 是 50）；cca 认不出时是 null */
    val allowancePercentOfWeekly: Double?,
    /** 已经用掉本周总额度的百分之几 */
    val usedPercentOfWeekly: Double?,
) {
    companion object {
        fun fromJson(x: Any?): ModelWindow? {
            val j = jsonObject(x) ?: return null
            val w = UsageWindow.fromJson(j) ?: return null
            return ModelWindow(
                clean(j["name"], 32),
                w,
                finiteNumber(j["allowance_percent_of_weekly"]),
                finiteNumber(j["used_percent_of_weekly"]),
            )
        }
    }
}

/** 本周额度快重置了、还剩不少，建议先用这个账号（cca 给的 use_first；规则由 cca 定，这里只拿现在的时间和区间比） */
data class UseFirst(
    /** 本周还剩百分之几 */
    val leftPercent: Long,
    val fromEpoch: Double,
    /** 本周的重置时间 */
    val untilEpoch: Double,
) {
    fun isActive(now: Double): Boolean = fromEpoch <= now && now < untilEpoch

    companion object {
        fun fromJson(x: Any?): UseFirst? {
            val j = jsonObject(x) ?: return null
            val left = roundedInt(j["left_percent"]) ?: return null
            val from = finiteNumber(j["from_epoch"]) ?: return null
            val until = finiteNumber(j["until_epoch"]) ?: return null
            if (!(from < until)) return null
            return UseFirst(left, from, until)
        }
    }
}

/** Codex 还能重置几次额度，最早的那次什么时候过期（cca 算好的） */
data class ResetCredits(
    val availableCount: Long?,
    val nextExpiresEpoch: Double?,
) {
    companion object {
        fun fromJson(x: Any?): ResetCredits? {
            val j = jsonObject(x) ?: return null
            return ResetCredits(roundedInt(j["availableCount"])?.let { maxOf(it, 0L) }, finiteNumber(j["next_expires_epoch"]))
        }
    }
}

/** Antigravity 的一个额度 */
data class QuotaBucket(
    val used: UsageWindow,
    /** 认出的窗口（5 小时、本周）；认不出是 null */
    val slot: QuotaSlot?,
    /** agy 停用了这个额度：不显示百分比 */
    val disabled: Boolean,
    /** 没有百分比时 agy 可能给还剩几次 */
    val remainingAmount: Long?,
) {
    companion object {
        fun fromJson(x: Any?): QuotaBucket? {
            val j = jsonObject(x) ?: return null
            val w = UsageWindow.fromJson(j) ?: return null
            return QuotaBucket(w, QuotaSlot.of(j["slot"] as? String), jsonBool(j["disabled"]) ?: false, jsonInt(j["remaining_amount"]))
        }
    }
}

/** Antigravity 的一组额度（一般是一类模型），各有 5 小时、本周的额度 */
data class QuotaGroup(
    val name: String,
    val buckets: List<QuotaBucket>,
) {
    /**
     * 界面上的组名（和 Mac App 的 QuotaGroup.displayName 一样）：agy 给的是英文，“… models”写成“… 模型”、“ and ”写成顿号；
     * 没有名字是“额度”
     */
    val displayName: String get() = QuotaGroup.displayName(name)

    companion object {
        fun fromJson(x: Any?): QuotaGroup? {
            val j = jsonObject(x) ?: return null
            return QuotaGroup(clean(j["name"], 64), (jsonArray(j["buckets"]) ?: emptyList()).take(16).mapNotNull { QuotaBucket.fromJson(it) })
        }

        /** 组名的译法（额度的组、每周用量的组 GroupWeeks 共用） */
        fun displayName(name: String): String {
            var n = trimSpaces(name)
            if (n.isEmpty()) return "额度"
            for (suffix in listOf(" models", " model")) {
                if (n.lowercase().endsWith(suffix)) {
                    n = n.dropLast(suffix.length) + " 模型"
                    break
                }
            }
            return n.replace(" and ", "、", ignoreCase = true)
        }
    }
}

/** 一个账号的用量（PROTOCOL 3.1 的用量条目里手机要的那几项） */
data class AccountUsage(
    /** live（刚查的）、cache（缓存的）、none（没有） */
    val source: String,
    val fetchedEpoch: Double?,
    /** 数据过时了 */
    val stale: Boolean,
    /** 这次没查成的原因码（auth 是登录失效） */
    val errorCode: String?,
    /**
     * 同一个 Team 里别的设备查到、同步到那台电脑的：是哪台设备（PROTOCOL 3.1 的 by；那台电脑上没登录的账号也有）；那台电脑自己查的、
     * 旧版的宿主不给是 null
     */
    val by: String?,
    val fiveHour: UsageWindow?,
    val sevenDay: UsageWindow?,
    val modelScoped: List<ModelWindow>,
    val useFirst: UseFirst?,
    val resetCredits: ResetCredits?,
    /** Antigravity 的几组额度（别的工具是空的） */
    val quotaGroups: List<QuotaGroup>,
    /** Claude Code 登录时记下的套餐过时了（升降级以后要重新登录才会更新）：记下的那个（「Pro」）；没过时、旧版的宿主不给是 null */
    val outdatedLoginPlan: String?,
) {
    /** quotaBuckets 的一项（Swift 那边是元组 (group:, bucket:)）：界面上的组名、这一组里的那个额度 */
    data class GroupBucket(val group: String, val bucket: QuotaBucket)

    /** quotaMost 的结果（Swift 那边是元组 (window:, group:)）：那个额度的用量、界面上的组名 */
    data class GroupWindow(val window: UsageWindow, val group: String)

    /** pressureWindows 的一项（Swift 那边是元组 (slot:, window:)）：窗口、判断它用的那个用量（没有是 null） */
    data class SlotWindow(val slot: QuotaSlot, val window: UsageWindow?)

    /** 刚查到的（10 分钟以内；别的设备刚查到的也算） */
    fun isFresh(now: Double): Boolean = (source == "live" || by != null) && fetchedEpoch != null && now - fetchedEpoch < 600

    /** 数据旧了（过时了，或者这次没查到、用的是那台电脑上的缓存）：用灰色画 */
    val isOld: Boolean get() = stale || (source == "cache" && errorCode != null && by == null)

    /** 有 5 小时、本周的用量可以显示 */
    val hasData: Boolean get() = source != "none" && (fiveHour != null || sevenDay != null)

    /** 这个账号没有 5 小时的限制（Claude 的 Ultra、ChatGPT 的 Pro 500 这类：有本周的、没有 5 小时的） */
    val noFiveHourLimit: Boolean get() = source != "none" && fiveHour == null && sevenDay != null

    /** 有 Antigravity 的额度可以显示 */
    val hasQuota: Boolean get() = source != "none" && quotaGroups.isNotEmpty()

    /** 各组里这个窗口的额度（停用的、没有百分比的不算），带着组名 */
    fun quotaBuckets(slot: QuotaSlot): List<GroupBucket> =
        quotaGroups.flatMap { g ->
            g.buckets.filter { it.slot == slot && !it.disabled && it.used.utilization != null }.map { GroupBucket(g.displayName, it) }
        }

    /** 这个窗口用得最多的那个（过了重置时间的算最少）：小条显示它。一样多时是前面的那个（和 Swift 的 max(by:) 一样） */
    fun quotaMost(slot: QuotaSlot, now: Double): GroupWindow? {
        val all = quotaBuckets(slot)
        fun used(b: QuotaBucket): Double = if (b.used.isReset(now)) -1.0 else b.used.utilization ?: 0.0
        var top = all.firstOrNull() ?: return null
        for (e in all.drop(1)) {
            if (used(top.bucket) < used(e.bucket)) top = e
        }
        return GroupWindow(top.bucket.used, top.group)
    }

    /** 这个窗口用得最少的那个（过了重置时间的算 0；一样多时先重置的那个）：它也用完了，这个窗口才算用完 */
    fun quotaLeast(slot: QuotaSlot, now: Double): UsageWindow? {
        val all = quotaBuckets(slot).map { it.bucket.used }
        fun used(w: UsageWindow): Double = if (w.isReset(now)) 0.0 else w.utilization ?: 0.0
        fun less(a: UsageWindow, b: UsageWindow): Boolean =
            if (used(a) != used(b)) {
                used(a) < used(b)
            } else {
                (a.resetsEpoch ?: Double.POSITIVE_INFINITY) < (b.resetsEpoch ?: Double.POSITIVE_INFINITY)
            }
        // 一样小时留前面的那个（和 Swift 的 min(by:) 一样）
        var least = all.firstOrNull() ?: return null
        for (e in all.drop(1)) {
            if (less(e, least)) least = e
        }
        return least
    }

    /** 判断额度紧不紧的两个窗口（5 小时、本周）：Claude、Codex 是 fiveHour、sevenDay；Antigravity 是各组里用得最少的那个 */
    fun pressureWindows(now: Double): List<SlotWindow> =
        if (hasQuota) {
            QuotaSlot.entries.map { SlotWindow(it, quotaLeast(it, now)) }
        } else {
            listOf(SlotWindow(QuotaSlot.FiveHour, fiveHour), SlotWindow(QuotaSlot.SevenDay, sevenDay))
        }

    companion object {
        fun fromJson(x: Any?): AccountUsage? {
            val j = jsonObject(x) ?: return null
            return AccountUsage(
                source = Texts0.nonEmpty(clean(j["source"], 16)) ?: "none",
                fetchedEpoch = finiteNumber(j["fetched_epoch"]),
                stale = jsonBool(j["stale"]) ?: false,
                errorCode = Texts0.nonEmpty(clean(j["error_code"], 32)),
                by = Texts0.nonEmpty(clean(j["by"], 48)),
                fiveHour = UsageWindow.fromJson(j["five_hour"]),
                sevenDay = UsageWindow.fromJson(j["seven_day"]),
                modelScoped = (jsonArray(j["model_scoped"]) ?: emptyList()).take(8).mapNotNull { ModelWindow.fromJson(it) },
                useFirst = UseFirst.fromJson(j["use_first"]),
                resetCredits = ResetCredits.fromJson(j["reset_credits"]),
                quotaGroups = (jsonArray(j["quota_groups"]) ?: emptyList()).take(8).mapNotNull { QuotaGroup.fromJson(it) },
                outdatedLoginPlan = Texts0.nonEmpty(clean(j["outdated_login_plan"], 32)),
            )
        }
    }
}

/** 一周（cca 记下的每周用量） */
data class UsageWeek(
    val startEpoch: Double,
    val endEpoch: Double,
    /** 用到这一周额度的百分之几：中间重置过的把重置前的加上，可能超过 100 */
    val usedPercent: Double,
    /** 中间重置过几次 */
    val resets: Long,
    /** 还没过完的这一周 */
    val current: Boolean,
    /** 结束前一天里没查到过：实际可能更多 */
    val partial: Boolean,
) {
    val id: Double get() = endEpoch

    companion object {
        fun fromJson(x: Any?): UsageWeek? {
            val j = jsonObject(x) ?: return null
            val start = finiteNumber(j["start_epoch"]) ?: return null
            val end = finiteNumber(j["end_epoch"]) ?: return null
            val used = finiteNumber(j["used_percent"]) ?: return null
            if (!(start < end)) return null
            return UsageWeek(
                start,
                end,
                maxOf(used, 0.0),
                maxOf(roundedInt(j["resets"]) ?: 0L, 0L),
                jsonBool(j["current"]) ?: false,
                jsonBool(j["partial"]) ?: false,
            )
        }
    }
}

/** 过完的几周的统计（cca 算好的）。不带参数的 UsageWeeksSummary() 是 Swift 的 init()（都是 0、没有平均） */
data class UsageWeeksSummary(
    val weeks: Long = 0,
    val averagePercent: Long? = null,
    val maxed: Long = 0,
    val underHalf: Long = 0,
) {
    companion object {
        fun fromJson(x: Any?): UsageWeeksSummary? {
            val j = jsonObject(x) ?: return null
            return UsageWeeksSummary(
                weeks = maxOf(roundedInt(j["weeks"]) ?: 0L, 0L),
                averagePercent = roundedInt(j["average_percent"]),
                maxed = maxOf(roundedInt(j["maxed"]) ?: 0L, 0L),
                underHalf = maxOf(roundedInt(j["under_half"]) ?: 0L, 0L),
            )
        }
    }
}

/** 最近几周每周用到这一周额度的百分之几（cca 每次查用量时记下的） */
data class UsageWeeks(
    /** 从什么时候开始记的（最早一次记下的时间） */
    val sinceEpoch: Double?,
    /** 按时间排好，最后一项可能是还没过完的这一周 */
    val weeks: List<UsageWeek>,
    val summary: UsageWeeksSummary,
) {
    companion object {
        fun fromJson(x: Any?): UsageWeeks? {
            val j = jsonObject(x) ?: return null
            return UsageWeeks(
                finiteNumber(j["since_epoch"]),
                (jsonArray(j["weeks"]) ?: emptyList()).take(60).mapNotNull { UsageWeek.fromJson(it) }.sortedBy { it.endEpoch },
                UsageWeeksSummary.fromJson(j["summary"]) ?: UsageWeeksSummary(),
            )
        }
    }
}

/**
 * Antigravity 一组额度的每周用量（宿主的 weeks_groups，取自 PROTOCOL 2.2 的 usage_weeks_groups）：agy 的额度分几组，各有各的
 * 本周额度和重置时间，电脑上的 cca 每组各记一份
 */
data class GroupWeeks(
    /** 认这一组的（本周额度那个桶的 id） */
    val id: String,
    /** agy 给的组名（英文；界面上用 displayName） */
    val name: String,
    val weeks: UsageWeeks,
) {
    /** 界面上的组名（Gemini 模型、Claude、GPT 模型：和额度的组一样的译法） */
    val displayName: String get() = QuotaGroup.displayName(name)

    companion object {
        fun fromJson(x: Any?): GroupWeeks? {
            val j = jsonObject(x) ?: return null
            val w = UsageWeeks.fromJson(j) ?: return null
            val id = clean(j["id"], 64)
            if (id.isEmpty()) return null
            return GroupWeeks(id, clean(j["name"], 64), w)
        }
    }
}

/** 那台电脑上的一个账号 */
data class AccountStatus(
    /** 这个配对里认这个账号的编号（16 个十六进制字符，宿主按配对算的：换了别名也不变，别的配对、服务器看不出是哪个账号） */
    val id: String,
    /** 会话的说明里的同一个账号摘要（SessionInfo.aid）：照它把会话放到账号下面；那台电脑不在 Team 里时是空的 */
    val aid: String,
    /** claude、codex、agy */
    val tool: String,
    /** 别名（没起别名的是邮箱 @ 前面那一截：不给邮箱） */
    val name: String,
    /** oauth（官方账号）、api（第三方 API） */
    val kind: String,
    /** logged_in、logged_out、email_mismatch、api……（PROTOCOL 2.2 的 login） */
    val login: String,
    val plan: String,
    /** 套餐档位：entry、standard、advanced、premium（不知道是空的） */
    val tier: String,
    /** 在用：那台电脑上桌面 App 开着、命令行里有会话 */
    val busy: Boolean,
    /** 头像的颜色（#RRGGBB）和上面的字（启动器的那一个） */
    val color: String?,
    val badge: String,
    val usage: AccountUsage?,
    /**
     * 那台电脑上没登录它，额度照样看得到：同一个 Team 里别的设备查到的会同步过来（宿主的 usage_sync；登录着的、不经 Team 同步的、旧版的
     * 宿主是 false）
     */
    val usageSynced: Boolean,
    val weeks: UsageWeeks?,
    /** Antigravity 各组的每周用量（别的工具、还没有记录、那台电脑上的 cca 还不给、账号太多没带时是 null） */
    val weeksGroups: List<GroupWeeks>?,
    /** 在用什么（busy 时才有，旧版的宿主不给）：桌面 App 开着、命令行里几个会话、最早那个从什么时候开始的 */
    val appOpen: Boolean,
    val cliSessions: Long,
    val cliSince: Double?,
    /**
     * 命令行里这几个会话这次合计花了多少（美分；Claude Code 的状态栏记下的，PROTOCOL 2.2 的 cli.usd）：没在用、还没回复过、状态栏里不显示
     * 本次金额、旧版的宿主不给时是 null
     */
    val usdCents: Long?,
    /** 只有其中几个会话记下了时是几个（别的会话还没回复过、是旧版 cca 起的）；都记下了、没有记下的是 0（Mac App 的 cliUSDSessions） */
    val usdSessions: Long,
    /**
     * 其中放在远程会话里运行的各花了多少：会话的编号 → 美分（PROTOCOL 2.2 的 cli.hosted，status.rs 的 row_of 的 ss）。远程会话那一行照它写
     * 「本次 $x」（Mac App 的 remoteUSD）；没在用、还没记下、旧版的宿主不给是空的
     */
    val sessionCents: Map<String, Long>,
    /** 折合金额（那台电脑上的 cca 关了折合金额、还没有记录、账号太多没带时是 null） */
    val cost: AccountCost?,
    /** 最近一次的出口检测（旧版的宿主不给是 null） */
    val net: AccountNet?,
    /** 为什么用不了（PROTOCOL 2.2 的 can_why）：桌面 App（app_missing 是没装）、在终端里打开（tool_missing 是没装命令）；能用、旧版的宿主不给是 null */
    val whyApp: String?,
    val whyCLI: String?,
    /** 第三方 API 账号用的模型（官方账号、没写模型的是 null） */
    val model: String?,
    /** 哪个 Team 给的（Team 的名字）：这台设备自己的账号、旧版的宿主不给是 null */
    val team: String?,
    /**
     * 端口池的实况里这个账号的端口有问题（Mac App 的 Diagnosis）：closed 连不上、drift 路由器给它选错了节点。没问题、那台电脑的界面 App
     * 没开着（没查）、旧版的宿主不给是 null
     */
    val port: String?,
    /**
     * 「恢复默认别名」能改回哪几个 Team 给的别名（照加入 Team 的先后；ManageOp.TeamAlias 带上其中一个的 id）。那台电脑让这台手机远程管理时
     * 才给（cca 3.8.6 起）；没有 Team 给它别名、旧版的宿主是空的
     */
    val teamAliases: List<AccountTeamAlias>,
    /**
     * 时区跟出口开没开（cca tz；ManageOp.ExitTz 开关它）：那台电脑让这台手机远程管理、这个账号能切换时（Mac 上的官方账号）才给；
     * 不给是 null（不显示这个开关）
     */
    val exitTz: Boolean?,
    /**
     * 它的浏览器、App 的时区或者语言和出口对不上（宿主的 tz_diff，cca 4.1.0 起；写在「时区跟出口」的开关下面）：和 tz 一起给；对得上、说不准、
     * 没测过出口、旧版的宿主是 null
     */
    val exitDiff: AccountExitDiff? = null,
    /**
     * Team 不再给了、那台电脑本来就有、还没定删除还是保留（cca 3.9.6 起；ManageOp.TeamDropped 照它请电脑做）：那台电脑让这台手机远程管理时
     * 才给；别的账号、旧版的宿主是 null
     */
    val dropped: AccountDropped? = null,
    /** 上次模型检测的结论（cca fingerprint，查「降智」；status.rs 的 fp_of）：哪台手机都给；没检测过、旧版的宿主是 null */
    val fingerprint: AccountFingerprint? = null,
    /** 能请那台电脑检测模型（ManageOp.Fingerprint）：那台电脑让这台手机远程管理、这个账号能检测（装了工具）时才给；旧版的宿主不给 */
    val fingerprintCan: Boolean = false,
    /**
     * 为什么不能在那台电脑上检测模型（宿主的 fp_why，哪台手机都给，cca 4.0.25 起）："admin"：Team 给的账号，那台电脑是那个 Team 的成员，
     * 只在管理员设备上检测；没有、旧版的宿主是 null
     */
    val fingerprintWhy: String? = null,
    /** 正在检测这个账号（宿主的 fpb：那台电脑上的，或者登录了这个账号的别的设备）：没在检测、旧版的宿主是 null */
    val fingerprintBusy: AccountFingerprintBusy? = null,
    /**
     * 账号浏览器的资料（宿主的 browser，status.rs 的 browser_of，cca 4.0.27 起；ManageOp.BrowserBackup / BrowserRestore 照它请）：
     * 那台电脑让这台手机远程管理、这个账号能备份（Mac 上的官方账号）时才给；不给是 null（不显示这一节）
     */
    val browser: AccountBrowser? = null,
    /** 单个官方账号的风控评估（宿主的 risk，status.rs 的 acct_risk_of；第三方 API 账号与旧版宿主为 null） */
    val risk: AccountRisk? = null,
    /** 触发过几次 SafeGuard、建议停到什么时候（宿主的 sg，Safeguard.kt；没触发过的、别的工具的账号、旧版的宿主是 null） */
    val safeguard: AccountSafeguard? = null,
    /** 近 30 天这个账号的请求实际是哪些模型回答的（宿主的 act，ActualModels.kt；没有请求记录的、别的工具的账号、旧版的宿主是 null） */
    val actualModels: ActualModels? = null,
) {
    /** Team 给的账号、那台电脑是那个 Team 的成员：只在 Team 的管理员设备上检测（fp_why 是 admin） */
    val fingerprintAdminOnly: Boolean get() = fingerprintWhy == "admin"

    /** exhausted、blocking 的一项（Swift 那边是元组 (slot:, resetsEpoch:)）：用完了的窗口、它的重置时间（不知道是 null） */
    data class SlotReset(val slot: QuotaSlot, val resetsEpoch: Double?)

    /** 第三方 API 账号（没有订阅的用量） */
    val isAPI: Boolean get() = kind == "api" || login == "api"

    /** 登录着、有用量、不是登录失效：才看额度用没用完 */
    private val counts: Boolean
        get() {
            val u = usage
            if (login != "logged_in" || u == null) return false
            return u.source != "none" && u.errorCode != "auth"
        }

    /**
     * 挡住这个账号的额度窗口（5 小时在前，带着重置时间）。和 cca 的 status.rs 的 exhausted（推「额度用完了」照它）、Mac App 的
     * Diagnosis.quotaPressure 里用完的那一半是同一个规则：登录着、有用量、不是登录失效；5 小时、本周两个窗口（Antigravity 是各组里这个
     * 窗口用得最少的那个：一组用完了别的组的模型照样能用），四舍五入以后到了 100%、还没到重置时间（数据旧不旧不看）。模型级的窗口不算
     */
    fun exhausted(now: Double): List<SlotReset> {
        val u = usage
        if (!counts || u == null) return emptyList()
        return u.pressureWindows(now).mapNotNull { (slot, w) ->
            val p = w?.utilization
            if (w != null && p != null && !w.isReset(now) && roundAway(p) >= 100.0) SlotReset(slot, w.resetsEpoch) else null
        }
    }

    /** 用完了的里面最晚重置的那个（不知道什么时候重置的算最晚；一样晚时是前面的那个）：「额度用完了，16:00 恢复」照它（Mac App 的 blocking） */
    fun blocking(now: Double): SlotReset? {
        val all = exhausted(now)
        var top = all.firstOrNull() ?: return null
        for (e in all.drop(1)) {
            if ((top.resetsEpoch ?: Double.POSITIVE_INFINITY) < (e.resetsEpoch ?: Double.POSITIVE_INFINITY)) top = e
        }
        return top
    }

    /** 快用完了（90% 以上、还没用完，数据是新的）：Mac App 的小标记 nearLimit */
    fun nearLimit(now: Double): Boolean {
        val u = usage
        if (!counts || u == null || u.stale || exhausted(now).isNotEmpty()) return false
        return u.pressureWindows(now).any { (_, w) ->
            val p = w?.utilization
            w != null && p != null && !w.isReset(now) && p >= 90.0
        }
    }

    /** 5 小时的额度快用完了（90% 以上，不看数据新旧）：这时候不建议先用它（Mac App 的 Diagnosis.fiveHourPressed） */
    fun fiveHourPressed(now: Double): Boolean {
        val u = usage ?: return false
        val w = u.pressureWindows(now).firstOrNull { it.slot == QuotaSlot.FiveHour }?.window ?: return false
        val p = w.utilization ?: return false
        if (w.isReset(now)) return false
        return p >= 90.0
    }

    companion object {
        /** 最多认几个会话的金额（status.rs 的 SS_MAX） */
        const val sessionsMax = 20

        fun fromJson(x: Any?): AccountStatus? {
            val j = jsonObject(x) ?: return null
            val id = j["id"] as? String ?: return null
            if (!lowerHex(id, 16)) return null
            val cliSessions = minOf(maxOf(roundedInt(j["cli"]) ?: 0L, 0L), 999L)
            val usdCents = if (cliSessions > 0L) roundedInt(j["usd"])?.takeIf { it >= 0L } else null
            val usdN = roundedInt(j["usd_n"]) ?: 0L
            // 前 sessionsMax 项（照 JSON 里的先后；Swift 的字典照散列的先后，多出来时挑哪几项不定）里编号像样、金额不是负的
            val sessionCents = LinkedHashMap<String, Long>()
            if (cliSessions > 0L) {
                for ((k, v) in (jsonObject(j["ss"]) ?: emptyMap()).entries.take(sessionsMax)) {
                    val c = roundedInt(v)
                    if (lowerHex(k, 32) && c != null && c >= 0L) sessionCents[k] = c
                }
            }
            val why = jsonObject(j["why"])
            val p = clean(j["port"], 8)
            val teams = HashSet<String>()
            return AccountStatus(
                id = id,
                aid = (j["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: "",
                tool = clean(j["tool"], 16),
                name = clean(j["name"], 64),
                kind = clean(j["kind"], 16),
                login = clean(j["login"], 32),
                plan = clean(j["plan"], 32),
                tier = clean(j["tier"], 32),
                busy = jsonBool(j["busy"]) ?: false,
                color = (j["color"] as? String)?.takeIf { colorOK(it) },
                badge = clean(j["badge"], 8),
                usage = AccountUsage.fromJson(j["usage"]),
                usageSynced = jsonBool(j["usage_sync"]) ?: false,
                weeks = UsageWeeks.fromJson(j["weeks"]),
                weeksGroups = jsonArray(j["weeks_groups"])?.take(8)?.mapNotNull { GroupWeeks.fromJson(it) }?.takeIf { it.isNotEmpty() },
                appOpen = jsonBool(j["app"]) ?: false,
                cliSessions = cliSessions,
                cliSince = finiteNumber(j["since"]),
                usdCents = usdCents,
                usdSessions = if (usdCents != null && usdN > 0L && usdN < cliSessions) usdN else 0L,
                sessionCents = sessionCents,
                cost = AccountCost.fromJson(j["cost"]),
                net = AccountNet.fromJson(j["net"]),
                whyApp = Texts0.nonEmpty(clean(why?.get("app"), 24)),
                whyCLI = Texts0.nonEmpty(clean(why?.get("cli"), 24)),
                model = Texts0.nonEmpty(clean(j["model"], 64)),
                team = Texts0.nonEmpty(clean(j["team"], 64)),
                port = if (p == "closed" || p == "drift") p else null,
                teamAliases = (jsonArray(j["team_aliases"]) ?: emptyList()).take(AccountTeamAlias.max)
                    .mapNotNull { AccountTeamAlias.fromJson(it) }
                    .filter { teams.add(it.id) },
                exitTz = jsonBool(j["tz"]),
                exitDiff = if (jsonBool(j["tz"]) == null) null else AccountExitDiff.fromJson(j["tz_diff"]),
                dropped = AccountDropped.fromJson(j["dropped"]),
                fingerprint = AccountFingerprint.fromJson(j["fp"]),
                fingerprintCan = jsonBool(j["fp_can"]) ?: false,
                fingerprintWhy = Texts0.nonEmpty(clean(j["fp_why"], 16)),
                fingerprintBusy = AccountFingerprintBusy.fromJson(j["fpb"]),
                browser = AccountBrowser.fromJson(j["browser"]),
                risk = AccountRisk.fromJson(j["risk"]),
                safeguard = AccountSafeguard.fromJson(j["sg"]),
                actualModels = ActualModels.fromJson(j["act"]),
            )
        }

        /** #RRGGBB：一个 #、6 个十六进制字符（大小写都认，Swift 的 isxdigit） */
        private fun colorOK(c: String): Boolean =
            c.length == 7 && c[0] == '#' && c.substring(1).all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }
    }
}

/** 账号的 team_aliases 里的一项（辅助程序 status.rs 的 doc_for）：「恢复默认别名」能改回的、一个 Team 给的别名 */
data class AccountTeamAlias(
    /** 按配对算的 Team 的编号（16 个十六进制字符：别的配对、服务器看不出是哪个 Team） */
    val id: String,
    /** Team 的名字 */
    val name: String,
    val alias: String,
    /** 和那台电脑上账号表里现在的别名一样（「现在用的就是它」） */
    val same: Boolean = false,
    /** 那个 Team 的管理员锁定了别名（选了它以后在那台电脑上改不了别名） */
    val locked: Boolean = false,
) {
    companion object {
        /** 一个账号最多认这么多个 */
        const val max = 8

        /** 编号不对、没有别名的不要；没写名字的是「Team」 */
        fun fromJson(x: Any?): AccountTeamAlias? {
            val j = jsonObject(x) ?: return null
            val id = j["id"] as? String ?: return null
            if (!lowerHex(id, 16)) return null
            val alias = clean(j["alias"], 64)
            if (alias.isEmpty()) return null
            return AccountTeamAlias(
                id = id,
                name = Texts0.nonEmpty(clean(j["name"], 64)) ?: "Team",
                alias = alias,
                same = jsonBool(j["same"]) ?: false,
                locked = jsonBool(j["locked"]) ?: false,
            )
        }
    }
}

/** 账号的 tz_diff（辅助程序 status.rs 的 doc_for）：打开它的浏览器、App 会报给网站的时区或者语言，和出口所在地对不上 */
data class AccountExitDiff(
    /** 给人看的那句话（哪里对不上、打开以前会不会问：电脑上的 cca 写的） */
    val text: String,
    /** 在那台电脑上选过「以后不再问」了 */
    val muted: Boolean = false,
) {
    companion object {
        /** 没有话的不要；muted 是 true 才算不再问 */
        fun fromJson(x: Any?): AccountExitDiff? {
            val j = jsonObject(x) ?: return null
            val t = Texts0.nonEmpty(clean(j["t"], 200)) ?: return null
            return AccountExitDiff(t, jsonBool(j["muted"]) == true)
        }
    }
}

/** 账号的 dropped（辅助程序 status.rs 的 doc_for）：Team 不再给了、那台电脑本来就有、还没定删除还是保留 */
data class AccountDropped(
    /** 按配对算的 Team 的编号（16 个十六进制字符） */
    val id: String,
    /** Team 的名字（那台电脑读不出来时没有：null） */
    val name: String? = null,
    /** 那台电脑上的 cca 能删除（del，cca 3.9.18 起：ManageOp.TeamDropped 的 Delete）；旧版的只能保留、移出账号列表 */
    val canDelete: Boolean = false,
) {
    companion object {
        /** 编号不对的不要；del 是 true 才算能删除 */
        fun fromJson(x: Any?): AccountDropped? {
            val j = jsonObject(x) ?: return null
            val id = (j["id"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
            return AccountDropped(id, Texts0.nonEmpty(clean(j["name"], 64)), jsonBool(j["del"]) == true)
        }
    }
}

/**
 * 账号的 browser（辅助程序 status.rs 的 browser_of，取自 PROTOCOL 2.2 账号的 browser；cca 4.0.27 起）：这个账号专属的 Chrome 一直用的
 * 那一份资料（编号、建的时候、从哪台 Mac 导入的）、网站看到的是什么样的电脑、和 Team 定的一样不一样、还差哪一步，和那台电脑上的几份备份。
 * Mac App 账号页「浏览器」一节的那几样
 */
data class AccountBrowser(
    /** 这份资料的编号（16 个十六进制字符）：还没经 cca 打开过这个账号的浏览器是 null */
    val id: String? = null,
    /** 按账号固定的硬件档位摘要（如 "Apple M4"） */
    val chip: String? = null,
    /**
     * 还差哪一步才打得开这个账号的浏览器（need，cca 4.1.0 起）：kernel（安装）、slot（给这个账号启用）；service（激活浏览器服务）只有 4.1.0 的几个测试版有；
     * 都好了、旧版的宿主是 null。在电脑上做（cca browser setup）
     */
    val need: String? = null,
    /** 没启用独立浏览器，用的是那台电脑上的 Google Chrome（chrome，cca 4.1.0 起）：没有固定的机型，hw 是它的名字 */
    val chrome: Boolean = false,
    /** 网站看到的是什么样的电脑（hw：机型 · 芯片 · macOS 的版本，cca 4.1.0 起，版本 4.1.1 起）；还没打开过、Team 定了的是 Team 定的那一份 */
    val hardware: String? = null,
    /**
     * hardware 是那台电脑自己的真实硬件（real，cca 4.1.6 起：过验证，网站看到的和那台电脑上的 Chrome 一样）；指定了机型的、旧版的宿主是 false。
     * 这时 hardware 是「真实硬件」；旧版的宿主写得不一样（4.1.15 及以前带着芯片和系统，4.1.16 写着「过验证」），App 不看它（Texts.browserComputer）
     */
    val real: Boolean = false,
    /**
     * 和 Team 给这个账号定的配置对得怎样（cfg）：synced、first（还没打开过，第一次打开时用 Team 定的）、pending（Team 换了新的一版，下次打开时
     * 换上）、differs（用着自己的，能改用 Team 的：ManageOp.BrowserConfig）；Team 没定、旧版的宿主是 null
     */
    val config: String? = null,
    /** Team 定到第几版（rev）、定的是什么样的电脑（hwt：和正在用的不一样时才有） */
    val revision: Int? = null,
    val teamHardware: String? = null,
    /** 那台电脑自己原来的配置还留着，能换回去（own） */
    val ownKept: Boolean = false,
    /** 能给它指定机型和系统（pick，cca 4.1.0 起：ManageOp.BrowserPick，能选的在 HostStatus.macs）：现在是哪一个；不能的、旧版的宿主是 null */
    val pick: Pick? = null,
    /** 用哪一版 CCA-Chromium、跟不跟着自动更新（ker，cca 4.1.0 起：ManageOp.BrowserKernel）；用 Google Chrome 的、旧版的宿主是 null */
    val kernel: Kernel? = null,
    /** 和云端自动同步（sync，cca 4.1.1 起：ManageOp.BrowserSync）；存不了云端的（用 Google Chrome、套餐里没有云端备份）、旧版的宿主是 null */
    val sync: Sync? = null,
    /** 那台电脑给它备份（「全部备份」，cca 4.1.2 起）：Team 给的、那台电脑不是建 Team 的设备的是 false（owner），它只同步；旧版的宿主不给是 true */
    val backsUp: Boolean = true,
    /** 建的时候（Unix 秒）、在哪台设备上建的 */
    val createdEpoch: Double? = null,
    val cloudEpoch: Double? = null,
    val device: String? = null,
    val from: Origin? = null,
    /** 资料目录里有东西（打开过、导入过）：没有时「备份」灰着（电脑也会说 browser_empty） */
    val used: Boolean = false,
    /** 每个账号留几份备份 */
    val keep: Int = 5,
    /** 最新的在前 */
    val backups: List<Backup> = emptyList(),
) {
    /**
     * 指定机型和系统时从哪儿改起（pick）：现在的机型（HostMacs.Model.id；用那台电脑的真实硬件的是 HostMacs.HOST_ID）、macOS 的版本，还没定下来、认不出的是 null；team：改的是 Team 给它定的
     * 那一份，拿到这个账号的每台 Mac 下次打开时都换上，否则只改那台电脑的
     */
    data class Pick(val model: String? = null, val os: String? = null, val team: Boolean = false)

    /** 用哪一版内核（ker）：下次打开用的版本；auto：跟着自动更新，关了的停在 version；newer：停在旧版的，那台电脑上更新的是哪一版，别的是 null */
    data class Kernel(val version: String, val auto: Boolean, val newer: String? = null)

    /**
     * 和 Team 的云端自动同步（sync）：用完以后存上去，打开前换上别的设备存的新一份；why：上次为什么没存上（那台电脑上的 cca 写好的，清理过），
     * 存上了、还没存过的是 null
     */
    data class Sync(val on: Boolean, val why: String? = null)

    /** 从别的 Mac 导入的那一份（from）：导出它的设备、什么时候导出的、什么时候导入的 */
    data class Origin(val device: String? = null, val madeEpoch: Double? = null, val atEpoch: Double? = null)

    /**
     * 那台电脑上的一份备份（backups[]）：编号（20261216-121459，同一秒的第二份加 -2：恢复时交给那台电脑，ManageOp.BrowserRestore）、时间、
     * 大小（字节，缓存不算）、为什么备份的（null 是手动备份；restore、import 是恢复、导入以前自动备份的，别的词当作自动备份）
     */
    data class Backup(val id: String, val atEpoch: Double, val size: Long, val auto: String? = null)

    companion object {
        /** 最多认几份备份（status.rs 的 BROWSER_BACKUPS） */
        const val backupsMax = 8

        /** 备份的编号是不是 cca 的样子（辅助程序 browser.rs 的 stamp_ok）：YYYYmmdd-HHMMSS，后面可以有 - 和 1～3 位数字 */
        fun stampOK(s: String): Boolean {
            if (!(s.length == 15 || (s.length in 17..19 && s[15] == '-'))) return false
            val digit = { c: Char -> c in '0'..'9' }
            return s[8] == '-' && (0 until 15).all { it == 8 || digit(s[it]) } && s.drop(16).all(digit)
        }

        /** 编号不对的不要（不是对象是 null）；备份的编号不是 cca 的样子的不要，照时间最新的在前、最多 backupsMax 份 */
        fun fromJson(x: Any?): AccountBrowser? {
            val j = jsonObject(x) ?: return null
            val from = jsonObject(j["from"])?.let {
                Origin(Texts0.nonEmpty(clean(it["dev"], 64)), finiteNumber(it["made"]), finiteNumber(it["at"]))
            }
            val backups = (jsonArray(j["backups"]) ?: emptyList()).mapNotNull { e ->
                val b = jsonObject(e) ?: return@mapNotNull null
                val id = (b["id"] as? String)?.takeIf { stampOK(it) } ?: return@mapNotNull null
                val at = finiteNumber(b["at"]) ?: return@mapNotNull null
                Backup(id, at, maxOf(roundedInt(b["size"]) ?: 0L, 0L), Texts0.nonEmpty(clean(b["auto"], 16)))
            }
            val pick = jsonObject(j["pick"])?.let { p ->
                Pick(
                    (p["m"] as? String)?.takeIf { HostMacs.modelOK(it) }, (p["os"] as? String)?.takeIf { HostMacs.systemOK(it) },
                    jsonBool(p["team"]) ?: false,
                )
            }
            val kernel = jsonObject(j["ker"])?.let { k ->
                Texts0.nonEmpty(clean(k["v"], 48))?.let { Kernel(it, jsonBool(k["auto"]) ?: true, Texts0.nonEmpty(clean(k["new"], 48))) }
            }
            val sync = jsonObject(j["sync"])?.let { s -> jsonBool(s["on"])?.let { Sync(it, Texts0.nonEmpty(clean(s["why"], 200))) } }
            return AccountBrowser(
                id = (j["id"] as? String)?.takeIf { lowerHex(it, 16) },
                chip = Texts0.nonEmpty(clean(j["chip"], 48)),
                need = Texts0.nonEmpty(clean(j["need"], 16)),
                chrome = jsonBool(j["chrome"]) ?: false,
                hardware = Texts0.nonEmpty(clean(j["hw"], 100)),
                real = jsonBool(j["real"]) ?: false,
                config = Texts0.nonEmpty(clean(j["cfg"], 16)),
                revision = roundedInt(j["rev"])?.takeIf { it in 1L..Int.MAX_VALUE.toLong() }?.toInt(),
                teamHardware = Texts0.nonEmpty(clean(j["hwt"], 100)),
                ownKept = jsonBool(j["own"]) ?: false,
                pick = pick,
                kernel = kernel,
                sync = sync,
                backsUp = jsonBool(j["owner"]) ?: true,
                createdEpoch = finiteNumber(j["made"]),
                cloudEpoch = finiteNumber(j["cloud"]),
                device = Texts0.nonEmpty(clean(j["dev"], 64)),
                from = from,
                used = jsonBool(j["used"]) ?: false,
                keep = (roundedInt(j["keep"]) ?: 5L).coerceIn(1L, 99L).toInt(),
                backups = backups.sortedByDescending { it.atEpoch }.take(backupsMax),
            )
        }
    }
}

/**
 * 能给账号的浏览器指定的机型和系统（宿主的 browser_macs，辅助程序 browser/config.rs 的 catalog_doc；cca 4.1.0 起）：这个配对里有账号的 browser
 * 带着 pick 时才给，哪个账号都是这一份。systems 是 macOS 的版本，旧的在前；host：能选用那台电脑的真实硬件（过验证，cca 4.1.6 起），是它给人看的那一行
 * （Apple M4 · 10 核 · macOS 26.7.4），读不出那台的硬件、旧版的宿主是 null。选它的机型是 HOST_ID，不带系统（系统就是每台电脑自己的）
 */
data class HostMacs(val models: List<Model>, val systems: List<String>, val host: String? = null) {
    /**
     * 一款 Mac：cca 的编号（apple-m4-mbp14：请那台电脑换时交给它，ManageOp.BrowserPick）、「MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU」、最早装得上
     * systems 的第几个（从 0 数）
     */
    data class Model(val id: String, val name: String, val from: Int)

    /** 这一款装得上的系统，新的在前（没有这一款、真实硬件是空的） */
    fun systems(model: String?): List<String> = models.firstOrNull { it.id == model }?.let { systems.drop(it.from).reversed() } ?: emptyList()

    /** 换成这一款时选哪个系统：现在的装得上就还是它，不然是这一款装得上的最新一版（和电脑上的 cca 一样） */
    fun system(model: String?, now: String?): String? {
        val all = systems(model)
        return now?.takeIf { it in all } ?: all.firstOrNull()
    }

    companion object {
        /** 最多认几款、几个版本 */
        const val modelsMax = 64
        const val systemsMax = 96

        /** 用真实硬件的机型的编号（ManageOp.BrowserPick、AccountBrowser.Pick.model） */
        const val HOST_ID = "host"

        /** 机型的编号是不是 cca 的样子：小写字母或数字开头，只有小写字母、数字、「-」，最多 64 个字符 */
        fun modelOK(s: String): Boolean {
            val word = { c: Char -> c in 'a'..'z' || c in '0'..'9' }
            return s.length in 1..64 && word(s[0]) && s.all { word(it) || it == '-' }
        }

        /** macOS 的版本是不是那个样子：数字开头，只有数字和「.」，最多 16 个字符 */
        fun systemOK(s: String): Boolean = s.length in 1..16 && s[0] in '0'..'9' && s.all { it in '0'..'9' || it == '.' }

        /** 样子不对的、重复的、一个系统都装不上的机型不要；系统认到头一个样子不对的为止（机型的 from 是照先后数的）；一款都没有是 null */
        fun fromJson(x: Any?): HostMacs? {
            val j = jsonObject(x) ?: return null
            val systems = (jsonArray(j["systems"]) ?: emptyList()).take(systemsMax).map { it as? String ?: "" }.takeWhile { systemOK(it) }
            val seen = HashSet<String>()
            val models = (jsonArray(j["models"]) ?: emptyList()).take(modelsMax).mapNotNull { e ->
                val m = jsonObject(e) ?: return@mapNotNull null
                val id = (m["id"] as? String)?.takeIf { modelOK(it) } ?: return@mapNotNull null
                val name = Texts0.nonEmpty(clean(m["name"], 80)) ?: return@mapNotNull null
                val from = jsonInt(m["from"])?.takeIf { it in systems.indices } ?: return@mapNotNull null
                if (seen.add(id)) Model(id, name, from.toInt()) else null
            }
            return if (models.isEmpty()) null else HostMacs(models, systems, Texts0.nonEmpty(clean(j["host"], 100)))
        }
    }
}

/**
 * 账号上次模型检测的结论（宿主的 fp，status.rs 的 fp_of，取自 PROTOCOL 2.2 账号的 fingerprint、3.6）：旗舰、次旗舰各一项，什么时候检测的。
 * 结论是 cca 判断的，手机只照着说、上色（Mac App 的「模型检测」一节）
 */
data class AccountFingerprint(
    val models: List<Model>,
    /** 什么时候检测的（旧的结果可能没有） */
    val checkedEpoch: Double? = null,
    /** 用的参考数据是哪天的（2026-11-20：lm-detector 发布的那一份） */
    val dataDate: String? = null,
    /** 在哪台设备上检测的（登录了这个账号的设备经 Team 共用一份结论；旧的结论、旧版的宿主是 null） */
    val by: String? = null,
    /** 是自动检测的（每天 6 点、18 点以后各一次） */
    val auto: Boolean = false,
    /** 主动检测要等到这个时候（电脑上的 cca 给的：上次检测以后 2 小时；能检测了、旧版的宿主是 null。手机不自己算间隔） */
    val nextEpoch: Double? = null,
) {
    /** 一个系列。叫法空的照系列写（Swift 的 init 里补；这里 of 补，fromJson 经它） */
    data class Model(
        /** 系列（fable、opus、astra、sol、carbon、neon） */
        val series: String,
        /** 叫法（Fable） */
        val label: String,
        /**
         * 结论码：ok、downgraded、mismatch、other_vendor（3.9.19 及以前的 cca 记下的，现在也算疑似降智）、unavailable、limit、login、unscorable、
         * not_model、failed（PROTOCOL 3.6）；认不出的（更新的 cca 加的）照 failed 说
         */
        val verdict: String,
        /** 几道题答出来了 */
        val valid: Int,
        /** 问了几道 */
        val asked: Int,
        /** 回复像哪个系列：比出来的时候才有 */
        val like: String? = null,
        /** 多大把握（0～1）：比出来的时候才有 */
        val confidence: Double? = null,
        /** 参考库里最像的模型的名字：比出来的时候才有 */
        val top: String? = null,
        /** 只供参考（有效回复不到三份、没有概率、把握不大）：只在说明里注明，颜色照结论 */
        val tentative: Boolean = false,
        /** cca 的说明（额度用完、换了模型、等了多久没答完……；清理过） */
        val note: String? = null,
        /**
         * 回答像要的模型的比例（0～1，到 0.01）：比出来的才有，旧的结论（3.9.19 及以前别的设备检测的）、旧版的宿主没有
         */
        val share: Double? = null,
        /** 下结论用的阈值（百分之几：那台电脑上这种工具现在的，比例不到它算疑似降智）：同 share，比出来的才有 */
        val threshold: Int? = null,
    ) {
        val id: String get() = series

        /** 回答像要的模型的比例是百分之几（四舍五入，同电脑上的 cca、Mac App）：没有比例时是 null */
        val sharePercent: Int? get() = share?.let { roundAway(it * 100).toInt() }

        /** 照着说的结论码：认不出的当 failed（没检测成） */
        val shownVerdict: String get() = if (verdict in verdicts) verdict else "failed"

        /** 比出来了（像什么、把握、比例才有意义）：正常、疑似降智、和要的不一样（other_vendor 是旧的疑似降智） */
        val compared: Boolean get() = shownVerdict in setOf("ok", "downgraded", "mismatch", "other_vendor")

        /** 要提醒的：疑似降智（other_vendor 是旧的疑似降智） */
        val alarming: Boolean get() = shownVerdict in setOf("downgraded", "other_vendor")

        companion object {
            /** 认得的结论码（PROTOCOL 3.6） */
            val verdicts: Set<String> =
                setOf("ok", "downgraded", "mismatch", "other_vendor", "unavailable", "limit", "login", "unscorable", "not_model", "failed")

            /** 叫法空的照系列写（Foundation 的 capitalized：每个词头一个字大写、别的小写） */
            fun of(
                series: String,
                label: String,
                verdict: String,
                valid: Int,
                asked: Int,
                like: String? = null,
                confidence: Double? = null,
                top: String? = null,
                tentative: Boolean = false,
                note: String? = null,
                share: Double? = null,
                threshold: Int? = null,
            ) = Model(series, label.ifEmpty { capitalized(series) }, verdict, valid, asked, like, confidence, top, tentative, note, share, threshold)

            /** 结论码不像样（不是小写字母和下划线）、没有系列的不要 */
            fun fromJson(x: Any?): Model? {
                val j = jsonObject(x) ?: return null
                val series = clean(j["series"], 16)
                val verdict = clean(j["verdict"], 24)
                if (series.isEmpty() || verdict.isEmpty() || !verdict.all { it in 'a'..'z' || it == '_' }) return null
                fun count(k: String) = (roundedInt(j[k]) ?: 0L).coerceIn(0L, 99L).toInt()
                return of(
                    series, clean(j["label"], 16), verdict, count("valid"), count("asked"),
                    like = Texts0.nonEmpty(clean(j["like"], 32)),
                    confidence = finiteNumber(j["confidence"])?.takeIf { it in 0.0..1.0 },
                    top = Texts0.nonEmpty(clean(j["top"], 48)),
                    tentative = jsonBool(j["tentative"]) ?: false,
                    note = Texts0.nonEmpty(clean(j["note"], 120)),
                    share = finiteNumber(j["share"])?.takeIf { it in 0.0..1.0 },
                    threshold = ManageOp.threshold(j["threshold"]),
                )
            }

            /** Foundation 的 capitalized：词（空格、制表符、换行隔开的）头一个字大写，别的小写 */
            private fun capitalized(s: String): String {
                val out = StringBuilder()
                var head = true
                for (c in s) {
                    if (c == ' ' || c == '\t' || c == '\n' || c == '\r') {
                        out.append(c)
                        head = true
                    } else {
                        out.append(if (head) c.titlecase() else c.lowercase())
                        head = false
                    }
                }
                return out.toString()
            }
        }
    }

    /** 有要提醒的（疑似降智） */
    val alarming: Boolean get() = models.any { it.alarming }

    companion object {
        /** 最多认几个系列（status.rs 的 FP_MODELS） */
        const val modelsMax = 4

        /** 一个系列都认不出时是 null（同没检测过） */
        fun fromJson(x: Any?): AccountFingerprint? {
            val j = jsonObject(x) ?: return null
            val seen = HashSet<String>()
            val models = (jsonArray(j["models"]) ?: emptyList()).take(modelsMax).mapNotNull { Model.fromJson(it) }.filter { seen.add(it.series) }
            if (models.isEmpty()) return null
            val day = clean(j["data"], 10)
            val parts = day.split("-")
            val dateOK = day.length == 10 && parts.size == 3 && parts.map { it.length } == listOf(4, 2, 2) &&
                parts.all { p -> p.isNotEmpty() && p.all { it in '0'..'9' } }
            return AccountFingerprint(
                models = models,
                checkedEpoch = finiteNumber(j["at"]),
                dataDate = if (dateOK) day else null,
                by = Texts0.nonEmpty(clean(j["by"], 48)),
                auto = jsonBool(j["auto"]) ?: false,
                nextEpoch = finiteNumber(j["next"]),
            )
        }
    }
}

/**
 * 正在检测这个账号（宿主的 fpb，status.rs 取自 PROTOCOL 2.2 账号的 fingerprint_busy）：哪台设备在检测、什么时候开始的、是不是就是那台电脑、
 * 是不是还在排队
 */
data class AccountFingerprintBusy(
    /** 哪台设备（cca 给的名字；可能是空的） */
    val by: String,
    val since: Double? = null,
    /** 就是放上来这份状态的那台电脑 */
    val here: Boolean = false,
    /** 还在排队：那台电脑上一次只检测一个账号，前面有在检测的（旧版的宿主不给是 false） */
    val queued: Boolean = false,
    /** 排到了那台电脑、在等同一个 Team 里别的设备检测完（Team 里一次只有一台设备检测，cca 4.0.25 起）：等的是哪台；没在等、旧版的宿主是 null */
    val waitBy: String? = null,
) {
    companion object {
        fun fromJson(x: Any?): AccountFingerprintBusy? {
            val j = jsonObject(x) ?: return null
            val queued = jsonBool(j["queued"]) ?: false
            return AccountFingerprintBusy(
                clean(j["by"], 48), finiteNumber(j["since"]), jsonBool(j["here"]) ?: false, queued,
                if (queued) Texts0.nonEmpty(clean(j["wait_by"], 48)) else null,
            )
        }
    }
}

/** 一台电脑放上来的那一份 */
data class HostStatus(
    /** 那台电脑叫什么（它自己的主机名） */
    val machine: String,
    /** 照账号表的先后（三个工具的） */
    val accounts: List<AccountStatus>,
    /** 太多了、没放下的还有几个 */
    val more: Long,
    /** 那台电脑现在不让这台手机接入（改过）：没有账号 */
    val off: Boolean,
    /** 账号太多、放不下，没带每周用量（各个账号的 weeks 都是 null） */
    val weeksLeftOut: Boolean,
    /** 那台电脑的折合金额那几样（价格表的日期、上次统计的时间……）：cca 关了折合金额、旧版的宿主不给时是 null */
    val cost: HostCost?,
    /** 账号太多、放不下，没带折合金额（各个账号的 cost 都是 null） */
    val costLeftOut: Boolean,
    /** 这个配对所在的 Team（那台电脑上这个 Team 的状态）；旧版的宿主不给是 null */
    val team: HostTeam?,
    /** 那台电脑上 cca 的版本（旧版的宿主不给是 null） */
    val ccaVersion: String?,
    /** 那台电脑上的 cca 有新版本时是哪个（Mac App 页顶的「cca 有新版本 X」：照那台电脑最近一次检查更新查到的）；没有、旧版的宿主不给是 null */
    val update: String?,
    /**
     * Android 才有的（Swift 的 HostStatus 没有，iPhone 的 App 不经这里更新）：那台电脑上的 cca 知道的 Android App 最近一次改动的那一版
     * （cca 的 ANDROID_APP，status.rs 的 android_of：只给正式的公开版、不比那台电脑上的 cca 新的），App 比它旧时提示「App 有新版本」；
     * 旧版的宿主不给是 null
     */
    val androidApp: String?,
    /** 那台电脑的「远程会话」开关（之后在终端里启动的会话放不放进会话宿主、接不接得上）；旧版的宿主不给是 null */
    val remoteOn: Boolean?,
    /**
     * 那台电脑上在终端里启动的会话也用普通屏幕（config.json 的 remote_inline，cca remote inline on；远程启动的会话总是用）：远程管理的菜单里
     * 开关它；旧版的宿主不给是 null（不放这一项）
     */
    val inlineOn: Boolean?,
    /** 那台电脑的局域网直连（config.json 的 remote_lan，cca remote lan on|off，默认开）：远程管理的菜单里开关它；旧版的宿主不给是 null（不放这一项） */
    val lanOn: Boolean?,
    /** 这台手机在那台电脑上能做什么：control（看和操作）、view（只看）；旧版的宿主不给是 null */
    val allow: String?,
    /**
     * 那台电脑让这台手机管理它（远程管理：在手机上让它马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度，
     * Manage.kt）；没让、旧版的宿主不给是 false
     */
    val manage: Boolean,
    /**
     * 「状态栏里显示本次金额」的开关（那台电脑的 config.json 的 cost_line，PROTOCOL 2.2 的 config.cost_line）：远程管理的菜单里开关它；
     * 旧版的宿主不给是 null（不放这一项）
     */
    val costLine: Boolean?,
    /**
     * 那台电脑上 Codex 的自动审查按哪个模型的价格折算（PROTOCOL 2.2 的 config.cost_review）：远程管理的菜单里换它；旧版的宿主不给是 null
     * （不放这一项）
     */
    val costReview: HostCostReview?,
    /**
     * 那台电脑上模型检测的阈值（PROTOCOL 2.2 的 config.fingerprint_threshold）：账号页「模型检测」一节照它说，远程管理的菜单里改它；
     * 旧版的宿主不给是 null（不放这一项）
     */
    val fpThreshold: HostFpThreshold?,
    /**
     * 那台电脑上官方账号的会话限制（PROTOCOL 2.2 的 config.session_limits，cca 4.0.22 起）：远程管理的菜单里改它；旧版的宿主不给是 null
     * （不放这一项）
     */
    val sessionLimits: HostSessionLimits? = null,
    /** 那台电脑的并行评审请哪个账号（PROTOCOL 2.2 的 config.reviewer）：远程管理的菜单里换它；旧版的宿主不给是 null（不放这一项） */
    val reviewer: HostReviewer? = null,
    /** 评审用的模型、思考强度、快速模式，能换成哪些（Review.kt）：评审账号这台手机看得到时才有；旧版的宿主不给是 null（菜单里只能换账号） */
    val reviewerKnobs: HostReviewerKnobs? = null,
    /**
     * 三种工具的会话各请谁评审（宿主的 reviewers，新版的 cca 才有；照 claude、codex、agy 的先后）：远程管理的菜单里一种工具一块，MANAGE 的 reviewer
     * 带上是哪种工具的会话（`t`）。旧版的宿主不给是空的：只有 reviewer（Claude Code 的会话的），菜单照旧
     */
    val reviewers: List<HostToolReviewer> = emptyList(),
    /** 那台电脑上的 cca 能让手机续接以前的会话（宿主的 resume_launch）；旧版的宿主不给是 false：手机上什么都不说 */
    val resumeLaunch: Boolean = false,
    /**
     * 这台手机能续接那台电脑上的会话（宿主的 resume）：会话、评审导图里带着 HostResume。能操作那台电脑的手机都能；4.2.6、4.2.7 的 cca 要在电脑上
     * 另外打开
     */
    val canResume: Boolean = false,
    /**
     * 选好的只管由谁评审，启动时打开了并行评审的会话才评审（宿主的 review_launch，cca 4.1.28 起：LaunchAsk 的 review）；旧版的宿主不给是
     * false：选了以后，新启动的会话都评审。App 里的说法照它分
     */
    val reviewPerSession: Boolean = false,
    /**
     * 那台电脑上并行评审评过的会话（宿主的 reviews_doc：最多 10 个，最后评审的在前）：「评审导图」。没评过、旧版的宿主没给、太长没放
     * （reviewsLeftOut）时是空的；折合金额关着也有
     */
    val reviews: List<HostReview> = emptyList(),
    /** 太长、放不下，没带评过的会话（宿主给的 `"reviews": false`） */
    val reviewsLeftOut: Boolean = false,
    /** 能给账号的浏览器指定的机型和系统（宿主的 browser_macs，cca 4.1.0 起）：有账号能指定时才有 */
    val macs: HostMacs? = null,
    /**
     * 那台电脑能一次备份所有账号的浏览器、一起开关自动同步（宿主的 browser_all，cca 4.1.1 起：ManageOp.BrowserBackupAll、BrowserSync）：有账号带着
     * browser 时才有，App 照它给「所有账号的浏览器」那一页；旧版的宿主不给是 false
     */
    val browserAll: Boolean = false,
    /**
     * 那台电脑能「全部同步」（宿主的 browser_now，cca 4.1.2 起：ManageOp.BrowserSyncNow），「全部备份」只备份它管的账号（AccountBrowser.backsUp）；
     * 旧版的宿主不给是 false：只有「全部备份并同步」
     */
    val browserNow: Boolean = false,
    /** 那台电脑能只同步一个账号的浏览器（宿主的 browser_now_one，cca 4.1.12 起：带着账号的 ManageOp.BrowserSyncNow）：有它才给「立即同步」 */
    val browserNowOne: Boolean = false,
    /**
     * 这个配对所在的 Team 的代理中转（宿主的 relay，同 PROTOCOL 2.2 的 config.relay）：那台电脑用得着的每一边一项（Relay.kt）；Team 没定中转、
     * 旧版的宿主不给是空的
     */
    val relays: List<HostRelay> = emptyList(),
    /**
     * 那台电脑上的 cca 能开多账号协作（看板、判别器的偏好表经远程管理要，Board.kt）：1 起是能；旧版的宿主不给是 0（远程管理的菜单里不放
     * 「判别器…」）
     */
    val swarm: Long = 0,
    /** 那台电脑上的 cca 有定时任务（宿主的 schedule，cca 4.2.9 起）：经远程管理看、加、改（Schedule.kt）；旧版的宿主不给是 false（不放「定时任务」） */
    val hasSchedule: Boolean = false,
    /** 启动前风控拦截的策略设置（宿主的 risk_settings，同 PROTOCOL 2.2 的 config.risk）；旧版宿主为 null */
    val riskSettings: HostRiskSettings? = null,
    /** 按工具分域的多账号关联图谱、30 天封号墓碑与已豁免切号提醒仓库（宿主的 risk）；旧版宿主为 null */
    val risk: HostRisk? = null,
    /** 那台电脑上的 Claude 墓碑（宿主的 cemetery）；旧版宿主、没有 Claude 账号时为 null */
    val cemetery: HostCemetery? = null,
    /** 触发 SafeGuard 的次数：那台电脑整机的那几样（宿主的 safeguard，各账号的在 AccountStatus.safeguard）；旧版的宿主是 null */
    val safeguard: HostSafeguard? = null,
    /**
     * 那台电脑上无法识别账号的请求实际是哪些模型回答的（宿主的 act：Antigravity App 里的、直接运行 agy 的，各 Gemini 账号的页上是同一份；
     * 各账号的在 AccountStatus.actualModels）；没有这样的请求、旧版的宿主是 null
     */
    val actualModels: ActualModels? = null,
    /** 那台电脑上 cca 报的问题（Mac App 页顶的提示条：文件读不了、账号表校验不过、共享设置有问题） */
    val problems: List<HostProblem>,
    /** 那台电脑封它的时间（那台电脑的钟） */
    val at: Double,
    /** 查到时它在服务器上放了多久（服务器的钟，秒） */
    var age: Double,
    /** 这台手机什么时候拿到的（秒） */
    var received: Double,
) {
    /** 放到服务器上的时间（照这台手机的钟：拿到的时间减去在服务器上放了多久） */
    val putAt: Double get() = received - age

    /**
     * 同一份、换上新的 age、received（Client.kt 查到服务器上的和手里那一份一样时用）。Swift 的 HostStatus 是值，改的是一份拷贝：
     * 这里也给一份新的，不改已经交出去的那一份
     */
    fun at(age: Double, received: Double): HostStatus = copy(age = age, received = received)

    companion object {
        /** 账号最多认这么多个（宿主那边放不下的也不会更多：服务器只收 40 KB） */
        const val maxAccounts = 64

        /** 演示数据、测试用：照放上来的那份 JSON 读；不是 v1 的是 null */
        fun fromJson(j: Map<String, Any?>, age: Double, received: Double): HostStatus? {
            if (jsonInt(j["v"]) != 1L) return null
            val seen = HashSet<String>()
            val reviewer = HostReviewer.fromJson(j["reviewer"])
            return HostStatus(
                machine = clean(j["machine"], 48),
                accounts = (jsonArray(j["accounts"]) ?: emptyList()).take(maxAccounts)
                    .mapNotNull { AccountStatus.fromJson(it) }
                    .filter { seen.add(it.id) },
                more = maxOf(jsonInt(j["more"]) ?: 0L, 0L),
                off = jsonBool(j["off"]) ?: false,
                weeksLeftOut = jsonBool(j["weeks"]) == false,
                cost = HostCost.fromJson(j["cost"]),
                costLeftOut = jsonBool(j["cost"]) == false,
                team = HostTeam.fromJson(j["team"]),
                ccaVersion = Texts0.nonEmpty(clean(j["cca"], 32)),
                update = Texts0.nonEmpty(clean(j["update"], 32)),
                androidApp = Texts0.nonEmpty(clean(j["android"], 32)),
                remoteOn = jsonBool(j["remote"]),
                inlineOn = jsonBool(j["inline"]),
                lanOn = jsonBool(j["lan"]),
                allow = Texts0.nonEmpty(clean(j["allow"], 16)),
                manage = jsonBool(j["manage"]) == true,
                costLine = jsonBool(j["cost_line"]),
                costReview = HostCostReview.fromJson(j["cost_review"]),
                fpThreshold = HostFpThreshold.fromJson(j["fp_threshold"]),
                sessionLimits = HostSessionLimits.fromJson(j["session_limits"]),
                reviewer = reviewer,
                reviewerKnobs = if (reviewer?.accountID == null) null else HostReviewerKnobs.fromJson(j["reviewer"]),
                reviewers = HostToolReviewer.list(j["reviewers"]),
                resumeLaunch = (jsonInt(j["resume_launch"]) ?: 0L) > 0L,
                canResume = jsonBool(j["resume"]) == true,
                reviewPerSession = (jsonInt(j["review_launch"]) ?: 0L) > 0L,
                reviews = HostReview.list(j["reviews"]),
                reviewsLeftOut = jsonBool(j["reviews"]) == false,
                macs = HostMacs.fromJson(j["browser_macs"]),
                browserAll = jsonBool(j["browser_all"]) == true,
                browserNow = jsonBool(j["browser_now"]) == true,
                browserNowOne = jsonBool(j["browser_now_one"]) == true,
                relays = HostRelay.list(j["relay"]),
                swarm = maxOf(jsonInt(j["swarm"]) ?: 0L, 0L),
                hasSchedule = (jsonInt(j["schedule"]) ?: 0L) > 0L,
                riskSettings = HostRiskSettings.fromJson(j["risk_settings"]),
                risk = HostRisk.fromJson(j["risk"]),
                cemetery = HostCemetery.fromJson(j["cemetery"]),
                safeguard = HostSafeguard.fromJson(j["safeguard"]),
                actualModels = ActualModels.fromJson(j["act"]),
                problems = (jsonArray(j["problems"]) ?: emptyList()).take(8).mapNotNull { HostProblem.fromJson(it) },
                at = finiteNumber(j["at"]) ?: 0.0,
                age = maxOf(age, 0.0),
                received = received,
            )
        }
    }
}

/**
 * 那台电脑上模型检测的阈值（宿主的 fp_threshold，同 PROTOCOL 2.2 的 config.fingerprint_threshold）：回答像要的模型的比例不到它算疑似降智，
 * 每种工具一个（默认 60%）。改了以后已有的结果也照新的阈值说（电脑上的 cca 重新下结论，下一轮账号的状态里就是）。远程管理的菜单里改它
 * （ManageOp.FpThreshold）
 */
data class HostFpThreshold(
    /** 默认的（百分之几） */
    val defaultValue: Int,
    /** 能选的（百分之几，从小到大，都在 ManageOp.thresholdRange 里） */
    val choices: List<Int>,
    /** 各工具现在的（工具名 → 百分之几；没给的照默认） */
    val tools: Map<String, Int>,
) {
    /** 这种工具现在的阈值 */
    fun percent(tool: String): Int = tools[tool] ?: defaultValue

    /** 菜单里给选的：电脑给的，加上现在的（在电脑上改成了别的数时） */
    fun options(current: Int): List<Int> = (choices + current).distinct().sorted()

    companion object {
        /** 最多认几个选项 */
        const val choicesMax = 99

        /** 不在 1～99 的、重复的选项不要；默认的不像样时照 60 */
        fun fromJson(json: Any?): HostFpThreshold? {
            val d = jsonObject(json) ?: return null
            val picks = (jsonArray(d["choices"]) ?: emptyList()).take(choicesMax).mapNotNull { ManageOp.threshold(it) }
            val now = jsonObject(d["tools"]) ?: emptyMap()
            val tools = LinkedHashMap<String, Int>()
            for (t in LaunchTemplate.tools) {
                ManageOp.threshold(now[t])?.let { tools[t] = it }
            }
            return HostFpThreshold(ManageOp.threshold(d["default"]) ?: 60, picks.distinct().sorted(), tools)
        }
    }
}

/**
 * 那台电脑上官方账号的会话限制（宿主的 session_limits，同 PROTOCOL 2.2 的 config.session_limits）：官方账号启动会话时照它限制（第三方 API 账号不限）。
 * Claude 的账号一组（名字带 claude_ 的）、ChatGPT 和 Gemini 的账号一组，各算各的；4.1.18 及以前的 cca 只有不带 claude_ 的，三种账号一起用。
 * 每一项现在的、默认的、能设的最大的、给选的几档，0 是不限（gap 是不用隔）。远程管理的菜单里改它（ManageOp.SessionLimit）
 */
data class HostSessionLimits(
    /** 电脑给了的、认得的几项（坏掉的那一项不要） */
    val items: Map<String, Item>,
) {
    data class Item(
        val value: Int,
        val defaultValue: Int,
        /** 能设的最大的（最小是 0；不超过 ManageOp.sessionLimitRange） */
        val max: Int,
        /** 能选的（从小到大，都在 0..max 里） */
        val choices: List<Int>,
        /** 按时间窗口算的那几项：窗口多长（秒，1 秒到一天）；别的是 null */
        val window: Int? = null,
    ) {
        /** 菜单里给选的：电脑给的，加上现在的（在电脑上改成了别的数时） */
        fun options(current: Int): List<Int> = (choices + current).distinct().sorted()

        companion object {
            /** 最多认几个选项 */
            const val choicesMax = 64

            /** 现在的、默认的不是整数时整项不要；超出范围的照范围收，不在范围里的、重复的选项不要 */
            fun fromJson(json: Any?): Item? {
                val d = jsonObject(json) ?: return null
                val v = jsonInt(d["value"]) ?: return null
                val def = jsonInt(d["default"]) ?: return null
                val hi = (jsonInt(d["max"]) ?: maxOf(v, def)).coerceIn(0L, ManageOp.sessionLimitRange.last.toLong())
                val picks = (jsonArray(d["choices"]) ?: emptyList()).take(choicesMax).mapNotNull { jsonInt(it) }.filter { it in 0L..hi }
                return Item(
                    v.coerceIn(0L, hi).toInt(), def.coerceIn(0L, hi).toInt(), hi.toInt(), picks.distinct().sorted().map { it.toInt() },
                    jsonInt(d["window"])?.takeIf { it in 1L..86_400L }?.toInt(),
                )
            }
        }
    }

    /** 管哪种账号的：Claude 的，ChatGPT 和 Gemini 的，三种一起的（4.1.18 及以前的 cca） */
    enum class Who { Claude, Others, All }

    /** 菜单里的一组：管哪种账号的、给了的几项 */
    data class Group(val who: Who, val keys: List<String>)

    /** 给了的几项，照 keys 的先后 */
    val shown: List<String> get() = keys.filter { it in items }

    /** 菜单里分的组，Claude 的在前；没有 claude_ 开头的（4.1.18 及以前的 cca）是一组 */
    val groups: List<Group>
        get() {
            val (own, rest) = shown.partition { it.startsWith(claude) }
            if (own.isEmpty()) return listOf(Group(Who.All, rest))
            return listOf(Group(Who.Claude, own), Group(Who.Others, rest)).filter { it.keys.isNotEmpty() }
        }

    companion object {
        /**
         * 限制的是什么，先后是菜单里列的先后：单账号同时运行几个、同一账号两次启动隔几秒、单账号 window 秒内启动几个、
         * 这一组的所有账号 window 秒（短的、长的）内启动几个
         */
        private val whats = listOf("max", "gap", "acct", "burst", "global")
        private const val claude = "claude_"

        /** 认得的几项，先后是菜单里列的先后（和电脑上 cca 的 KNOBS、Mac App 的设置一样） */
        val keys = whats.map { claude + it } + whats

        /** 一项限制的是什么（Claude 的去掉前面的 claude_） */
        fun what(key: String): String = key.removePrefix(claude)

        /** 不是对象的、一项都认不出的是 null（旧版的宿主不给：菜单里没有这一项） */
        fun fromJson(json: Any?): HostSessionLimits? {
            val d = jsonObject(json) ?: return null
            val items = LinkedHashMap<String, Item>()
            for (k in keys) {
                Item.fromJson(d[k])?.let { items[k] = it }
            }
            return if (items.isEmpty()) null else HostSessionLimits(items)
        }
    }
}

/**
 * 那台电脑的并行评审请哪个账号（宿主的 reviewer，status.rs 的 reviewer_of，同 PROTOCOL 2.2 的 config.reviewer；三种工具的会话各一个的是 reviewers，
 * HostToolReviewer）：那种工具的会话每做完一轮，请另一种工具的那个账号在旁边看一遍。远程管理的菜单里换它（ManageOp.Reviewer）
 */
sealed class HostReviewer {
    /** 关着 */
    data object Off : HostReviewer()

    /** 这台手机看得到的账号：哪种工具、账号的编号（AccountStatus.id） */
    data class Account(val tool: String, val id: String) : HostReviewer()

    /** 这台手机看不到的账号（别的 Team 给的、那台电脑自己的）：只说有这回事 */
    data class Hidden(val tool: String) : HostReviewer()

    /** 选的账号不在那台电脑的账号表里了 */
    data class Gone(val tool: String) : HostReviewer()

    /** 选着的那个账号的编号：关着、看不到、不在了的是 null */
    val accountID: String? get() = (this as? Account)?.id

    companion object {
        /** 能当 Claude Code 的会话的评审的工具（tools(reviewing = "claude")） */
        val tools = listOf("codex", "agy")

        /** 会话被评审的工具，照 cca 的 TOOLS 的先后（远程管理的菜单一种一块） */
        val reviewed = listOf("claude", "codex", "agy")

        /** 能当这种工具的会话的评审的：另外两种（辅助程序 review.rs 的 reviewer_tool）；认不出的工具是空的 */
        fun tools(reviewing: String): List<String> = if (reviewing in reviewed) reviewed.filter { it != reviewing } else emptyList()

        /**
         * reviewing：被评审的是哪种工具的会话（宿主的 reviewer 是 Claude Code 的会话的）。不是对象的、没说开没开的、开着却说不出是哪种工具的、
         * 说的工具当不了这种会话的评审的是 null（菜单里不放这一项）；编号不像样的当看不到
         */
        fun fromJson(json: Any?, reviewing: String = "claude"): HostReviewer? {
            val d = jsonObject(json) ?: return null
            val on = jsonBool(d["on"]) ?: return null
            if (!on) return Off
            val tool = (d["tool"] as? String)?.takeIf { it in tools(reviewing) } ?: return null
            val id = d["id"] as? String
            return when {
                jsonBool(d["gone"]) == true -> Gone(tool)
                id != null && lowerHex(id, 16) -> Account(tool, id)
                else -> Hidden(tool)
            }
        }
    }
}

/**
 * 一种工具的会话请谁评审（宿主的 reviewers 里的一项，新版的 cca 才有：`{"claude": …, "codex": …, "agy": …}`，每一项和 reviewer 一个样子）：远程管理的
 * 菜单里一种工具一块。旧版的宿主只给 reviewer（Claude Code 的会话的那一块：HostStatus.reviewerBlocks）。自己拼的用 of（看不到账号的没有 knobs）
 */
data class HostToolReviewer(
    /** 被评审的是哪种工具的会话：claude、codex、agy */
    val tool: String,
    val reviewer: HostReviewer,
    /** 评审用的模型、思考强度、快速模式，能换成哪些：评审账号这台手机看得到、宿主给了 choices 时才有 */
    val knobs: HostReviewerKnobs? = null,
) {
    companion object {
        fun of(tool: String, reviewer: HostReviewer, knobs: HostReviewerKnobs? = null): HostToolReviewer =
            HostToolReviewer(tool, reviewer, if (reviewer.accountID == null) null else knobs)

        /** 宿主的 reviewers：照 HostReviewer.reviewed 的先后，认不出的工具、坏的那一项不放；不是对象的是空的 */
        fun list(json: Any?): List<HostToolReviewer> {
            val d = jsonObject(json) ?: return emptyList()
            return HostReviewer.reviewed.mapNotNull { tool ->
                HostReviewer.fromJson(d[tool], reviewing = tool)?.let { of(tool, it, HostReviewerKnobs.fromJson(d[tool])) }
            }
        }
    }
}

/**
 * 远程管理的菜单里「并行评审」的几块：新的宿主给了 reviewers 的是三种工具的会话各一块（MANAGE 的 reviewer 带 `t`）；旧版的只有 reviewer，
 * 是 Claude Code 的会话那一块（不带 `t`，和以前一样）；都没有是空的（菜单里不放这一项）
 */
val HostStatus.reviewerBlocks: List<HostToolReviewer>
    get() = reviewers.ifEmpty { listOfNotNull(reviewer?.let { HostToolReviewer.of("claude", it, reviewerKnobs) }) }

/**
 * 那台电脑上 Codex 的自动审查按哪个模型的价格折算（宿主的 cost_review，同 PROTOCOL 2.2 的 config.cost_review）：自动审查用的模型官方没有
 * 公开价格，那台电脑上的 cca 按这里的模型估算。远程管理的菜单里换它（ManageOp.CostReview）
 */
data class HostCostReview(
    /** 自动审查用的模型（会话记录里的模型名：按模型那一块里认它） */
    val model: String,
    /** 现在按哪个模型的价格折算 */
    val pricedAs: String,
    /** 默认按哪个 */
    val defaultModel: String,
    /** 能选的，照那台电脑上 cca 价格表的先后（现在按的那个一定在里面） */
    val choices: List<Choice>,
) {
    /** 能选的一项：模型名（发回去的那个）、好读的名字（那台电脑上的 cca 给的，没给时是模型名） */
    data class Choice(val id: String, val name: String)

    companion object {
        /** 最多认几项 */
        const val choicesMax = 32

        fun fromJson(x: Any?): HostCostReview? {
            val d = jsonObject(x) ?: return null
            val model = clean(d["model"], 48)
            val now = clean(d["as"], 48)
            val def = clean(d["default"], 48)
            if (!ManageOp.modelOK(model) || !ManageOp.modelOK(now)) return null
            val seen = HashSet<String>()
            val list = (jsonArray(d["choices"]) ?: emptyList()).take(choicesMax).mapNotNull { y ->
                val c = jsonObject(y) ?: return@mapNotNull null
                val id = clean(c["id"], 48)
                if (!ManageOp.modelOK(id) || !seen.add(id)) return@mapNotNull null
                Choice(id, Texts0.nonEmpty(clean(c["name"], 48)) ?: id)
            }.toMutableList()
            if (now !in seen) list.add(Choice(now, now))
            return HostCostReview(model, now, if (ManageOp.modelOK(def)) def else now, list)
        }
    }
}

/**
 * 一个账号最近一次的出口检测（宿主的 net，取自 PROTOCOL 3.3 的 health：不带出口 IP、运营商、节点、说明）：结果、为什么没成、不可用的地区、纯净度、
 * DNS / WebRTC 的泄露检测、过时了没有、是不是现在的节点测的、是不是启动时测的。从没测过时宿主放的是 {}（checked 是 false）
 */
data class AccountNet(
    /** ok、low_purity、restricted、no_exit、no_score、port_closed、api_ok、api_unreachable（PROTOCOL 3.3 的 result） */
    val result: String,
    /** 出口在不可用的地区时是哪里 */
    val region: String? = null,
    /** 纯净度（0～100）和检测网站给的说法（「极度纯净」）；没有评分是 null */
    val trust: Long? = null,
    val trustLabel: String? = null,
    /** ok、leak、failed；WebRTC 另有 note（看到的地址和出口不同、但不是中国大陆的：只作提醒）；没测是 null */
    val dns: String? = null,
    val webrtc: String? = null,
    /** 超过 6 小时了 */
    val stale: Boolean = false,
    /** 测的时候用的节点和账号现在的一样（换了节点就是旧结果） */
    val applies: Boolean = true,
    val checkedEpoch: Double? = null,
    /** 启动账号时测的（不然是在电脑上点了检测） */
    val atLaunch: Boolean = false,
    /** 拿不到出口 IP、接口连不上时的原因（cca 的一句话，没有句号，不带地址）；别的结果、旧版的宿主是 null */
    val why: String? = null,
) {
    /** 测过没有（照 result 算的：和 Swift 的 init 一样） */
    val checked: Boolean = result.isNotEmpty()

    /** 算数的那一份：测过、是现在的节点测的、没过时（Mac App 的 Diagnosis 只看这样的），不然是 null */
    val current: AccountNet? get() = if (checked && applies && !stale) this else null

    /** 出口有问题（Diagnosis.exitBad）：不可用的地区、拿不到出口 IP、端口无法连接、接口无法连接 */
    val exitBad: Boolean get() = result in listOf("restricted", "no_exit", "port_closed", "api_unreachable")

    /** DNS 或 WebRTC 有泄露风险（WebRTC 的 note 只作提醒，不算；Mac App 的 hasLeak） */
    val hasLeak: Boolean get() = dns == "leak" || webrtc == "leak"

    companion object {
        fun fromJson(x: Any?): AccountNet? {
            val j = jsonObject(x) ?: return null
            return AccountNet(
                result = clean(j["result"], 24),
                region = Texts0.nonEmpty(clean(j["region"], 32)),
                trust = roundedInt(j["trust"])?.let { minOf(maxOf(it, 0L), 100L) },
                trustLabel = Texts0.nonEmpty(clean(j["trust_label"], 16)),
                dns = Texts0.nonEmpty(clean(j["dns"], 16)),
                webrtc = Texts0.nonEmpty(clean(j["webrtc"], 16)),
                stale = jsonBool(j["stale"]) ?: false,
                applies = jsonBool(j["applies"]) ?: true,
                checkedEpoch = finiteNumber(j["at"]),
                atLaunch = clean(j["source"], 8) == "launch",
                why = Texts0.nonEmpty(clean(j["why"], 64)),
            )
        }
    }
}

/**
 * 那台电脑上 cca 报的一个问题（宿主的 problems，Mac App 页顶的提示条）：原因码、哪个工具、共享设置里的哪几项（来源和配置键，不带值）。
 * 不带说明（里面有路径、账号表的键）
 */
data class HostProblem(
    /**
     * config_unreadable、table_unreadable、account_unreadable（文件读不了，PROTOCOL 2.2 的 errors）、table_invalid（账号表校验不过：
     * 启动账号会失败）、settings_problems（共享设置里有会盖掉账号代理、接口或凭证的项）；3.8.0 起还有 usage_consent、usage_failed
     * （界面 App 后台刷新这个工具的用量要同意、没查成）、core_down（内置代理停了）；3.8.13 起还有 update_token（私有版收不到更新：
     * GitHub 不认存着的令牌、还没有令牌）。先后照 Mac App 页顶的
     */
    val code: String,
    /** claude、codex、agy；不是哪个工具的（config.json 读不了）是 null */
    val tool: String?,
    /** 共享设置里的那几项（settings.json:ANTHROPIC_BASE_URL 这样的） */
    val items: List<String>,
) {
    companion object {
        fun fromJson(x: Any?): HostProblem? {
            val j = jsonObject(x) ?: return null
            val code = clean(j["code"], 32)
            if (code.isEmpty()) return null
            return HostProblem(
                code,
                Texts0.nonEmpty(clean(j["tool"], 16)),
                (jsonArray(j["items"]) ?: emptyList()).take(6).map { clean(it, 64) }.filter { it.isNotEmpty() },
            )
        }
    }
}

/** P 派生的“账号的状态”的密钥 */
fun statusKeys(p: ByteArray): SealKeys = SealKeys(Mac(hmac(p, utf8("cca-remote/v1/status"))))

/** 解开一份：认证带着配对编号（别的配对的、别的密钥封的、会话的说明、通知都解不开）；不是 v1 的、样子不对的是 null */
fun statusOpen(keys: SealKeys, pid: String, blob: Any?, age: Double, received: Double): HostStatus? {
    val pt = unseal("cca-remote-status", keys, listOf(pid), blob) ?: return null
    val raw = statusPlain(pt) ?: return null
    val j = parsed(raw) ?: return null
    return HostStatus.fromJson(j, age, received)
}

/**
 * 解开的明文（server/README.md「账号的状态」）：3.8.0 起是用 zlib（RFC 1950）压过的 JSON，以前的 cca 放的是没压过的（第一个字节是 {）；
 * 后面补的空格不管。解出来最多 limit 个字节（正好 limit 个可以），再长的、坏了的是 null
 */
fun statusPlain(pt: ByteArray, limit: Int = 4 shl 20): ByteArray? {
    if (pt.isEmpty()) return null
    val first = pt[0].toInt() and 0xff
    if (first == '{'.code) return pt
    // zlib 的头：deflate（CM 是 8）、窗口不大于 32K、两个字节合起来是 31 的倍数、没有预设的字典
    if (pt.size <= 2) return null
    val second = pt[1].toInt() and 0xff
    if ((first and 0x0f) != 8 || (first shr 4) > 7 || ((first shl 8) or second) % 31 != 0 || (second and 0x20) != 0) return null
    // 头后面是 raw deflate（和 Swift 那边 COMPRESSION_ZLIB 解的一样）：解到最后一块结束就停，后面的校验和、补的空格不管。
    // 一块块地解：坏了的、输入完了还没到最后一块的（截短的）、什么都没解出来的、超过 limit 的是 null
    val inflater = Inflater(true)
    return try {
        inflater.setInput(pt, 2, pt.size - 2)
        val out = ByteArrayOutputStream()
        val buf = ByteArray(64 shl 10)
        while (!inflater.finished()) {
            val n = inflater.inflate(buf)
            if (n == 0 && !inflater.finished()) return null
            if (n > limit - out.size()) return null
            out.write(buf, 0, n)
        }
        if (out.size() == 0) null else out.toByteArray()
    } catch (e: DataFormatException) {
        null
    } finally {
        inflater.end()
    }
}

/** 额度的通知（宿主的 status.rs 推的，Push.kt 解开）：哪个账号的哪个窗口用完了、恢复了 */
data class UsageNote(
    val event: Event,
    /** 哪个账号（AccountStatus.id） */
    val account: String,
    /** 会话的说明里的账号摘要（没有是空的） */
    val aid: String,
    val tool: String,
    val name: String,
    val slot: QuotaSlot,
    /** 什么时候重置（恢复的那一条是恢复的时间）；不知道是 null */
    val resetsEpoch: Double?,
) {
    enum class Event(val raw: String) {
        UsedUp("used_up"),
        Back("back"),
        ;

        companion object {
            fun of(raw: String?): Event? = entries.firstOrNull { it.raw == raw }
        }
    }

    companion object {
        /** 解开的通知的明文：认不出事件、账号的编号不像、认不出窗口的是 null */
        fun fromJson(j: Map<String, Any?>): UsageNote? {
            val e = Event.of(j["event"] as? String) ?: return null
            val a = j["account"] as? String ?: return null
            if (!lowerHex(a, 16)) return null
            val s = QuotaSlot.of(j["window"] as? String) ?: return null
            return UsageNote(
                event = e,
                account = a,
                aid = (j["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: "",
                tool = clean(j["tool"], 16),
                name = clean(j["name"], 64),
                slot = s,
                resetsEpoch = finiteNumber(j["resets_epoch"]),
            )
        }
    }
}

/**
 * 额度的几句话（App 和推来的通知用同一份；说法照 Mac App 的 Texts：backTime、backAt、resetText）。Swift 那边拿 Calendar 的地方这里拿时区
 * （zone，默认这台手机的时区）
 */
object UsageText {
    val weekdays = listOf("日", "一", "二", "三", "四", "五", "六")

    /** “09:00” */
    fun clock(epoch: Double, zone: ZoneId = ZoneId.systemDefault()): String {
        val t = zoned(epoch, zone)
        return two(t.hour) + ":" + two(t.minute)
    }

    /** “周二 09:00” */
    fun weekdayTime(epoch: Double, zone: ZoneId = ZoneId.systemDefault()): String =
        "周" + weekdays[zoned(epoch, zone).dayOfWeek.value % 7] + " " + clock(epoch, zone)

    /** 额度用完的账号几点恢复：今天的“16:00”，明天的“明天 09:00”，再远“周二 16:00”；today 写在今天的时间前面 */
    fun backTime(epoch: Double, now: Double, zone: ZoneId = ZoneId.systemDefault(), today: String = ""): String {
        val d = zoned(epoch, zone).toLocalDate()
        val n = zoned(now, zone)
        if (d == n.toLocalDate()) return today + clock(epoch, zone)
        if (d == n.plusDays(1).toLocalDate()) return "明天 " + clock(epoch, zone)
        return weekdayTime(epoch, zone)
    }

    /** “16:00 恢复”；时间已经过了是“马上恢复”（等那台电脑下一次查到新的用量） */
    fun backAt(epoch: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
        if (epoch <= now) "马上恢复" else backTime(epoch, now, zone) + " 恢复"

    /** 窗口的叫法 */
    fun window(s: QuotaSlot): String = if (s == QuotaSlot.FiveHour) "5 小时" else "本周"

    /** 账号是哪个工具的（和 Mac 的 Texts.product、status.rs 写的 label 一样：Claude、ChatGPT、Gemini） */
    fun product(tool: String): String =
        when (tool) {
            "claude" -> "Claude"
            "codex" -> "ChatGPT"
            "agy" -> "Gemini"
            else -> tool
        }

    /** note 的结果（Swift 那边是元组 (title:, body:)）：通知的标题、正文 */
    data class NoteText(val title: String, val body: String)

    /**
     * 额度的通知弹出来的标题、正文（时间照 zone 写，默认这台手机的时区）：「额度用完了」「5 小时的额度用完了，16:00 恢复」；
     * 「额度恢复了」「本周的额度恢复了，可以接着用了」
     */
    fun note(u: UsageNote, now: Double, zone: ZoneId = ZoneId.systemDefault()): NoteText {
        val w = window(u.slot)
        return when (u.event) {
            UsageNote.Event.UsedUp -> {
                val at = u.resetsEpoch?.let { if (it > now) "，" + backTime(it, now, zone) + " 恢复" else null } ?: ""
                NoteText("额度用完了", w + "的额度用完了" + at)
            }
            UsageNote.Event.Back -> NoteText("额度恢复了", w + "的额度恢复了，可以接着用了")
        }
    }

    /** 副标题里机器名后面的那一段：「工作 · Claude」 */
    fun who(u: UsageNote): String = listOfNotNull(Texts0.nonEmpty(u.name), Texts0.nonEmpty(product(u.tool))).joinToString(" · ")

    private fun two(n: Int): String = n.toString().padStart(2, '0')

    /** 这个时刻在 zone 里的日期、钟点（取整到秒就够：日期、钟点的分界都在整秒上）。离谱的时间钳住，免得 java.time 抛异常 */
    private fun zoned(epoch: Double, zone: ZoneId): ZonedDateTime =
        ZonedDateTime.ofInstant(Instant.ofEpochSecond(Math.floor(epoch.coerceIn(-1e15, 1e15)).toLong()), zone)
}

/** 这里自己用的小工具（App 里的 Texts 另有一份） */
object Texts0 {
    /** 去掉两头的空格、制表符（Swift 的 .whitespaces）以后是空的、null：null；不然原样 */
    fun nonEmpty(s: String?): String? = if (s == null || trimSpaces(s).isEmpty()) null else s
}
