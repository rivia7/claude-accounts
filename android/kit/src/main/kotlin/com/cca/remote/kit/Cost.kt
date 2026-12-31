// 电脑上账号的折合金额、这个配对所在的 Team（Cost.swift；手机上的「折合金额」「共享与同步」页）：宿主的 status.rs（cost_of、cost_meta、team_of）
// 放在账号的状态里一起封好的（Status.kt 解开）。格式见 docs/dev/remote.md「手机上的账号」：金额都是美分的整数；按周、按天的只给金额，
// 起止照首尾相接推出来（最后一项结束的时间、各项有几个小时）。数字都是那台电脑上的 cca 算好的（Mac App 的折合金额也照它们），这里只读
package com.cca.remote.kit

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.Locale

/** 一项（一周、一天）的折合金额 */
data class CostPeriod(
    val startEpoch: Double,
    val endEpoch: Double,
    /** 美分 */
    val cents: Long,
    /** 最后一项：这一周（本周至今）、今天 */
    val current: Boolean,
    /** 这一项开始时还没有记录（cca 的 partial：开始有记录的时间晚于这一项开始的时间），实际可能更多 */
    val partial: Boolean,
    /** 请求数、其中没有公开价格的模型的（只计数、不算钱）：cca 只给整个账号的，一台设备的、几个账号加起来的、旧版 cca 的是 0 */
    val requests: Long = 0,
    val unpricedRequests: Long = 0,
    /** 按天的一项是那台电脑上的哪一天（cca 给的本地日期 YYYY-MM-DD，照今天的往前数：写日期、星期几照它）；按周的、旧版 cca 是 null */
    val date: String? = null,
    /** 这一项的 token（输入、输出、缓存读、缓存写）：cca 只给整个账号的；一台设备的、几个账号加起来的、电脑上的账号太多没放的、旧版 cca 是 null */
    val tokens: CostTokens? = null,
) {
    val usd: Double get() = cents / 100.0
    val id: Double get() = endEpoch
}

/** 一段的 token：输入（没走缓存的那一部分）、输出、缓存读、缓存写（cca 记的四样，PROTOCOL 2.2 的 `tokens`；Mac App 的 CostTokens）。负的算 0 */
class CostTokens(input: Long, output: Long, cacheRead: Long, cacheWrite: Long) {
    val input: Long = maxOf(input, 0L)
    val output: Long = maxOf(output, 0L)
    val cacheRead: Long = maxOf(cacheRead, 0L)
    val cacheWrite: Long = maxOf(cacheWrite, 0L)

    /** 四样加起来（每样都不到 10^15：roundedInt） */
    val total: Long get() = input + output + cacheRead + cacheWrite

    /** 几个账号的同一段加在一起（折合金额页按模型的） */
    operator fun plus(b: CostTokens): CostTokens =
        CostTokens(input + b.input, output + b.output, cacheRead + b.cacheRead, cacheWrite + b.cacheWrite)

    override fun equals(other: Any?): Boolean =
        other is CostTokens && input == other.input && output == other.output && cacheRead == other.cacheRead && cacheWrite == other.cacheWrite

    override fun hashCode(): Int = listOf(input, output, cacheRead, cacheWrite).hashCode()

    override fun toString(): String = "CostTokens(input=$input, output=$output, cacheRead=$cacheRead, cacheWrite=$cacheWrite)"

    companion object {
        /** `[输入, 输出, 缓存读, 缓存写]`（status.rs 的 tokens_of）；不是四个数是 null */
        fun fromJson(x: Any?): CostTokens? {
            val l = jsonArray(x) ?: return null
            if (l.size < 4) return null
            val i = roundedInt(l[0]) ?: return null
            val o = roundedInt(l[1]) ?: return null
            val r = roundedInt(l[2]) ?: return null
            val w = roundedInt(l[3]) ?: return null
            return CostTokens(i, o, r, w)
        }
    }
}

/**
 * 一段里读缓存的 token 和输入的 token（没走缓存的输入 + 缓存读 + 缓存写：cca 算缓存命中率的分母）：几个账号的缓存命中率照它们
 * 先加起来再算（和 cca 的 cost_total 一个算法，不是把比率平均）。负的算 0
 */
class CostHitBase(read: Long, input: Long) {
    val read: Long = maxOf(read, 0L)
    val input: Long = maxOf(input, 0L)

    /** 缓存命中率；没有输入时是 null */
    val ratio: Double? get() = if (input > 0) minOf(read.toDouble() / input.toDouble(), 1.0) else null

    operator fun plus(b: CostHitBase): CostHitBase = CostHitBase(read + b.read, input + b.input)

    override fun equals(other: Any?): Boolean = other is CostHitBase && read == other.read && input == other.input

    override fun hashCode(): Int = read.hashCode() * 31 + input.hashCode()

    override fun toString(): String = "CostHitBase(read=$read, input=$input)"

    companion object {
        /** `[读缓存的, 输入的]` */
        fun fromJson(x: Any?): CostHitBase? {
            val l = jsonArray(x) ?: return null
            if (l.size < 2) return null
            val r = roundedInt(l[0]) ?: return null
            val i = roundedInt(l[1]) ?: return null
            return CostHitBase(r, i)
        }
    }
}

/** 一个模型在一段（近 12 周、近 30 天）里的。金额、次数负的算 0 */
class CostModelRange(
    cents: Long,
    requests: Long = 0,
    unpricedRequests: Long = 0,
    /** 缓存命中率（cca 给的）；这一段没有输入、旧版 cca 是 null */
    val cacheHit: Double? = null,
    /** 读缓存的、输入的 token（几个账号加起来时用）：电脑上的 cca 给了 token 才有（3.9.1 及以前的只给整个账号的那几行） */
    val hitBase: CostHitBase? = null,
    /**
     * 这一段的 token（输入、输出、缓存读、缓存写）：整个账号的、一台设备的那几行都有（电脑上的 cca 3.9.1 及以前的只给整个账号的）；
     * 电脑上的账号太多没放的、旧版 cca 是 null。几个账号加起来的由 CostChart.combinedModels 加（有一份没有就是 null）
     */
    val tokens: CostTokens? = null,
) {
    /** 美分 */
    val cents: Long = maxOf(cents, 0L)
    val requests: Long = maxOf(requests, 0L)

    /** 其中没有公开价格的请求（只计数、不算钱） */
    val unpricedRequests: Long = maxOf(unpricedRequests, 0L)

    /** 这一段里没有用量（Mac App 的 CostModelRange.isEmpty） */
    val isEmpty: Boolean get() = requests == 0L && cents == 0L

    /** 都没有公开价格：只计了请求数（金额那一栏写「没有公开价格」） */
    val allUnpriced: Boolean get() = cents == 0L && requests > 0 && unpricedRequests >= requests

    override fun equals(other: Any?): Boolean =
        other is CostModelRange && cents == other.cents && requests == other.requests && unpricedRequests == other.unpricedRequests &&
            cacheHit == other.cacheHit && hitBase == other.hitBase && tokens == other.tokens

    override fun hashCode(): Int = listOf(cents, requests, unpricedRequests, hitBase, tokens).hashCode()

    override fun toString(): String =
        "CostModelRange(cents=$cents, requests=$requests, unpricedRequests=$unpricedRequests, cacheHit=$cacheHit, hitBase=$hitBase, tokens=$tokens)"

    companion object {
        /**
         * 同一个模型在几份（几个账号、一台电脑上的几份）里的这一段加在一起。token：用过的那几份都给了才加（有一份没给：电脑上的 cca 太旧、
         * 电脑上的账号太多没放，加出来的会偏小），不然是 null（不写）；只有 token、没有金额和请求的那几份（没有标价的模型补上的）也加上，
         * 和读缓存的、输入的一样；缓存命中率照读缓存的、输入的先加起来再算（没有时只有一份用过才照它的）
         */
        fun sum(parts: List<CostModelRange>): CostModelRange {
            val used = parts.filter { !it.isEmpty }
            val base = if (used.all { it.hitBase != null }) parts.mapNotNull { it.hitBase }.fold(CostHitBase(0, 0)) { a, b -> a + b } else null
            val hit = base?.ratio ?: if (used.size == 1) used[0].cacheHit else null
            val tokens =
                if (used.all { it.tokens != null }) parts.mapNotNull { it.tokens }.fold(CostTokens(0, 0, 0, 0)) { a, b -> a + b } else null
            return CostModelRange(
                cents = parts.sumOf { it.cents }, requests = parts.sumOf { it.requests }, unpricedRequests = parts.sumOf { it.unpricedRequests },
                cacheHit = hit, hitBase = base, tokens = tokens,
            )
        }
    }
}

/** 按模型分开的一项（cca 排在前面的几个） */
data class CostModel(
    /** 模型名；没按模型记下的那一部分（旧的记录）是 null */
    val name: String?,
    /** cca 的价格表里还没有这个新模型，暂按这个同系列的模型估算（≈）；有公开价格的是 null */
    val pricedAs: String?,
    /** 近 12 周、近 30 天的 */
    val weeks: CostModelRange,
    val days: CostModelRange,
) {
    fun range(days: Boolean): CostModelRange = if (days) this.days else weeks

    fun cents(days: Boolean): Long = range(days).cents

    companion object {
        /**
         * 一行：`[模型名或 null, 近 12 周（美分）, 近 30 天, 暂按哪个模型的价格或 null, [请求数], [其中没有公开价格的], [缓存命中率],
         * [[读缓存的, 输入的] token], [[输入, 输出, 缓存读, 缓存写] token]]`，后五样都是按周、按天两个（3.8.0 起；以前的 cca 只有前三四样，
         * 最后一样是后来加的，电脑上的账号多、放不下时也不带）。Swift 的 init?(row:)
         */
        fun of(row: Any?): CostModel? {
            val r = jsonArray(row) ?: return null
            if (r.size < 3) return null
            fun at(i: Int): Any? = if (i < r.size) r[i] else null
            fun pair(i: Int): Pair<Any?, Any?> {
                val l = jsonArray(at(i)) ?: emptyList()
                return Pair(l.firstOrNull(), if (l.size > 1) l[1] else null)
            }
            val req = pair(4)
            val unpriced = pair(5)
            val hit = pair(6)
            val base = pair(7)
            val tk = pair(8)
            fun pick(p: Pair<Any?, Any?>, i: Int): Any? = if (i == 0) p.first else p.second
            fun range(cents: Any?, i: Int): CostModelRange =
                CostModelRange(
                    cents = costCents(cents), requests = costCount(pick(req, i)), unpricedRequests = costCount(pick(unpriced, i)),
                    cacheHit = costRatio(pick(hit, i)), hitBase = CostHitBase.fromJson(pick(base, i)), tokens = CostTokens.fromJson(pick(tk, i)),
                )
            return CostModel(
                name = if (r[0] is String) clean(r[0], 48) else null,
                pricedAs = Texts0.nonEmpty(clean(at(3), 48)),
                weeks = range(r[1], 0),
                days = range(r[2], 1),
            )
        }

        /**
         * 几份按模型的加在一起（折合金额页合计那一块、「不在列表里的账号」那一行）：同一个模型名的金额、请求数、token 相加
         * （CostModelRange.sum）；暂按别的模型的价格估算的照头一个说的。没有按模型记下的那一部分（name 是 null）也加在一起、在最后；
         * 别的按近 12 周的金额、请求数从多到少
         */
        fun combined(lists: List<List<CostModel>>): List<CostModel> {
            val order = ArrayList<String>()
            val first = HashMap<String, CostModel>()
            val weeks = HashMap<String, MutableList<CostModelRange>>()
            val days = HashMap<String, MutableList<CostModelRange>>()
            val priced = HashMap<String, String>()
            for (m in lists.flatten()) {
                val k = m.name?.let { "m:$it" } ?: "-"
                if (k !in first) {
                    order.add(k)
                    first[k] = m
                }
                if (k !in priced) m.pricedAs?.let { priced[k] = it }
                weeks.getOrPut(k) { ArrayList() }.add(m.weeks)
                days.getOrPut(k) { ArrayList() }.add(m.days)
            }
            val rows = order.map { k ->
                CostModel(
                    name = first[k]?.name, pricedAs = priced[k],
                    weeks = CostModelRange.sum(weeks[k] ?: emptyList()), days = CostModelRange.sum(days[k] ?: emptyList()),
                )
            }
            val named = rows.withIndex().filter { it.value.name != null }.sortedWith { a, b ->
                val x = a.value.weeks
                val y = b.value.weeks
                when {
                    x.cents != y.cents -> y.cents.compareTo(x.cents)
                    x.requests != y.requests -> y.requests.compareTo(x.requests)
                    else -> a.index.compareTo(b.index)
                }
            }
            return named.map { it.value } + rows.filter { it.name == null }
        }
    }
}

/** 用过这个账号的一台设备（同一个 Team 里的设备经它的服务器同步过来的） */
data class CostDevice(
    val name: String,
    /** 放上来的那台电脑自己 */
    val me: Boolean,
    /** 近 12 周、近 30 天（美分） */
    val weeks: Long,
    val days: Long,
    /** 很久没同步上来了 */
    val stale: Boolean,
    /** 上次同步上来的时间 */
    val syncedEpoch: Double?,
    /**
     * 这台设备的编号（cca 给的设备 id 的摘要，16 个十六进制字符：几台电脑、几个 Team 放上来的同一台设备都一样，「看哪台设备」照它认）；
     * 以前的 cca 没给是空的
     */
    val key: String,
    /**
     * 两台以上的设备用过这个账号时这台设备上的那一份：和整个账号一样的样子（各项的起止是账号的；金额、合计、平均、缓存命中率、按模型的
     * 是这台的，没有请求数、每一项的 token；按模型的每一行带 token，电脑上的 cca 3.9.1 及以前的不带）。只有这一台用过它（那就是整个账号）、
     * 以前的 cca 是 null
     */
    val detail: AccountCost?,
)

/** 一个账号的折合金额：按官方 API 的价格把用掉的 token 折成美元（不是实际花费），几台设备加起来的（同一个 Team 里） */
class AccountCost private constructor(
    /** 开始有记录的时间 */
    val sinceEpoch: Double?,
    /** 按周：最近 12 周和这一周，按时间排（最后一项是这一周）；中间换过切法的那一项不是 7 天 */
    val weeks: List<CostPeriod>,
    /** 按天：最近 30 天（最后一项是今天） */
    val days: List<CostPeriod>,
    /** 合计（美分，cca 算好的）：列出的各周、30 天 */
    val weeksTotal: Long,
    val daysTotal: Long,
    /** 平均每周、每天（美分；一项都没过完、算不出来时是 null）和平均了几周、几天 */
    val averageWeek: Long?,
    val averageDay: Long?,
    val averageWeeks: Long,
    val averageDays: Long,
    /** 缓存命中率（0～1，cca 给的）：列出的各周、30 天；没有输入时是 null */
    val cacheHitWeeks: Double?,
    val cacheHitDays: Double?,
    /** 读缓存的、输入的 token（列出的各周、30 天加起来）：几个账号的缓存命中率照它们先加起来再算；以前的 cca、一台设备的是 null */
    val hitBaseWeeks: CostHitBase?,
    val hitBaseDays: CostHitBase?,
    /** 同步没成时 cca 给的状态（not_logged_in、pending、local_only、off、error……）；同步着、cca 没说是空的 */
    val sync: String,
    /** 还有几台设备没算进来（可能 cca 太旧）、前几台的名字（以前的 cca 没给名字） */
    val missing: Long,
    val missingNames: List<String>,
    /** 没有公开价格的模型（只计了请求数）和它们近 12 周的请求数；没有、账号太多没带时是空的、0 */
    val unpricedModels: List<String>,
    val unpricedRequests: Long,
    /** 按模型的（cca 排在前面的几个）；那台电脑的账号太多、没带时是 null */
    val models: List<CostModel>?,
    /** 用过它的各台设备（3.8.0 起总是带着，以前的 cca 只在两台以上、或者有很久没同步上来的时才有）；账号太多、没带时是空的 */
    val devices: List<CostDevice>,
) {
    /** 按周还是按天的那几项 */
    fun periods(days: Boolean): List<CostPeriod> = if (days) this.days else weeks

    /** 这一周、今天（最后一项）的金额（美分） */
    fun current(days: Boolean): Long = periods(days).lastOrNull()?.let { if (it.current) it.cents else 0L } ?: 0L

    fun total(days: Boolean): Long = if (days) daysTotal else weeksTotal

    fun average(days: Boolean): Long? = if (days) averageDay else averageWeek

    fun averageCount(days: Boolean): Long = if (days) averageDays else averageWeeks

    fun cacheHit(days: Boolean): Double? = if (days) cacheHitDays else cacheHitWeeks

    fun hitBase(days: Boolean): CostHitBase? = if (days) hitBaseDays else hitBaseWeeks

    /** 那台设备（CostDevice.key）用过这个账号 */
    fun used(by: String): Boolean = by.isNotEmpty() && devices.any { it.key == by }

    /**
     * 看一台设备（Mac App 的 CostChart.device）：null 是所有设备加起来（整个账号）；那台设备是唯一用过它的时就是整个账号；
     * 没用过它（或者电脑没带按设备的）时是 null
     */
    fun scoped(key: String?): AccountCost? {
        if (key == null) return this
        val d = devices.firstOrNull { key.isNotEmpty() && it.key == key } ?: return null
        return d.detail ?: this
    }

    override fun equals(other: Any?): Boolean =
        other is AccountCost && sinceEpoch == other.sinceEpoch && weeks == other.weeks && days == other.days &&
            weeksTotal == other.weeksTotal && daysTotal == other.daysTotal && averageWeek == other.averageWeek &&
            averageDay == other.averageDay && averageWeeks == other.averageWeeks && averageDays == other.averageDays &&
            cacheHitWeeks == other.cacheHitWeeks && cacheHitDays == other.cacheHitDays && hitBaseWeeks == other.hitBaseWeeks &&
            hitBaseDays == other.hitBaseDays && sync == other.sync && missing == other.missing && missingNames == other.missingNames &&
            unpricedModels == other.unpricedModels && unpricedRequests == other.unpricedRequests && models == other.models &&
            devices == other.devices

    override fun hashCode(): Int = listOf(weeks, days, weeksTotal, daysTotal, sync, missing, models, devices).hashCode()

    override fun toString(): String =
        "AccountCost(sinceEpoch=$sinceEpoch, weeks=$weeks, days=$days, weeksTotal=$weeksTotal, daysTotal=$daysTotal, " +
            "averageWeek=$averageWeek, averageDay=$averageDay, averageWeeks=$averageWeeks, averageDays=$averageDays, " +
            "cacheHitWeeks=$cacheHitWeeks, cacheHitDays=$cacheHitDays, hitBaseWeeks=$hitBaseWeeks, hitBaseDays=$hitBaseDays, sync=$sync, " +
            "missing=$missing, missingNames=$missingNames, unpricedModels=$unpricedModels, unpricedRequests=$unpricedRequests, " +
            "models=$models, devices=$devices)"

    companion object {
        /** 一周最多有几个小时（中间换过切法、夏令时的那一项不是 168）：认不得的长度照一周算 */
        const val maxHours = 24 * 31

        fun fromJson(x: Any?): AccountCost? {
            val j = jsonObject(x) ?: return null
            val weekEnd = finiteNumber(j["week_end"]) ?: return null
            val dayEnd = finiteNumber(j["day_end"]) ?: return null
            val since = finiteNumber(j["since"])
            fun list(k: String): List<Any?> = jsonArray(j[k]) ?: emptyList()

            /** `[按周的, 按天的]` 里的一个 */
            fun half(k: String, i: Int): List<Any?> {
                val l = list(k)
                return if (i < l.size) jsonArray(l[i]) ?: emptyList() else emptyList()
            }
            val hours = list("week_hours").map { roundedInt(it) ?: 0L }
            val weekAmounts = list("weeks").takeLast(20)
            val dayAmounts = list("days").takeLast(40)
            val weeks = periods(
                weekAmounts, end = weekEnd, since = since, requests = half("req", 0), unpriced = half("unpriced", 0), tokens = half("tk", 0),
            ) { i ->
                val h = if (i < hours.size) hours[i] else 0L
                if (h in 1L..maxHours.toLong()) h else 168L
            }
            val dayDates = dates(back = dayAmounts.size, from = j["day_date"])
            val days = periods(
                dayAmounts, end = dayEnd, since = since, requests = half("req", 1), unpriced = half("unpriced", 1), tokens = half("tk", 1),
                dates = dayDates,
            ) { 24L }
            if (weeks.isEmpty() && days.isEmpty()) return null
            val hit = list("hit_tokens")
            val models = jsonArray(j["models"])?.take(16)?.mapNotNull { CostModel.of(it) }
            val devices = list("devices").take(8).mapNotNull { row ->
                val r = jsonArray(row)
                if (r == null || r.size < 6) return@mapNotNull null
                val more = if (r.size > 6) jsonObject(r[6]) else null
                val detail = more?.let { m -> if (m["weeks"] is List<*>) forDevice(m, weeks, days, since) else null }
                CostDevice(
                    name = clean(r[0], 48), me = roundedInt(r[1]) == 1L, weeks = costCents(r[2]), days = costCents(r[3]),
                    stale = roundedInt(r[4]) == 1L, syncedEpoch = finiteNumber(r[5]), key = deviceKey(more?.get("k")), detail = detail,
                )
            }
            return build(
                since = since, weeks = weeks, days = days, figures = j,
                hitBase = Pair(CostHitBase.fromJson(hit.firstOrNull()), CostHitBase.fromJson(if (hit.size > 1) hit[1] else null)),
                sync = clean(j["sync"], 24), missing = maxOf(roundedInt(j["missing"]) ?: 0L, 0L),
                missingNames = list("missing_names").take(3).map { clean(it, 48) }.filter { it.isNotEmpty() },
                unpricedModels = list("unpriced_models").take(6).map { clean(it, 48) }.filter { it.isNotEmpty() },
                unpricedRequests = costCount(j["unpriced_n"]), models = models, devices = devices,
            )
        }

        /** 一台设备上的那一份（cost_of 给每台设备的 figures）：各项的起止照账号的，金额是这台的（和账号的各项从后往前一一对应） */
        private fun forDevice(j: Map<String, Any?>, weeks: List<CostPeriod>, days: List<CostPeriod>, since: Double?): AccountCost {
            fun mine(base: List<CostPeriod>, k: String): List<CostPeriod> {
                val amounts = (jsonArray(j[k]) ?: emptyList()).takeLast(base.size)
                val off = base.size - amounts.size
                return base.mapIndexed { i, p ->
                    CostPeriod(
                        startEpoch = p.startEpoch, endEpoch = p.endEpoch, cents = if (i >= off) costCents(amounts[i - off]) else 0L,
                        current = p.current, partial = p.partial, date = p.date,
                    )
                }
            }
            return build(
                since = since, weeks = mine(weeks, "weeks"), days = mine(days, "days"), figures = j, hitBase = Pair(null, null), sync = "",
                missing = 0L, missingNames = emptyList(), unpricedModels = emptyList(), unpricedRequests = 0L,
                models = jsonArray(j["models"])?.take(16)?.mapNotNull { CostModel.of(it) } ?: emptyList(), devices = emptyList(),
            )
        }

        /** 合计、平均、缓存命中率照 figures 里的 sum、average、average_n、cache_hit（各是 `[按周的, 按天的]`） */
        private fun build(
            since: Double?,
            weeks: List<CostPeriod>,
            days: List<CostPeriod>,
            figures: Map<String, Any?>,
            hitBase: Pair<CostHitBase?, CostHitBase?>,
            sync: String,
            missing: Long,
            missingNames: List<String>,
            unpricedModels: List<String>,
            unpricedRequests: Long,
            models: List<CostModel>?,
            devices: List<CostDevice>,
        ): AccountCost {
            fun pair(k: String): Pair<Any?, Any?> {
                val l = jsonArray(figures[k]) ?: emptyList()
                return Pair(l.firstOrNull(), if (l.size > 1) l[1] else null)
            }
            val sum = pair("sum")
            val avg = pair("average")
            val n = pair("average_n")
            val hit = pair("cache_hit")
            return AccountCost(
                sinceEpoch = since,
                weeks = weeks,
                days = days,
                weeksTotal = costCents(sum.first),
                daysTotal = costCents(sum.second),
                averageWeek = roundedInt(avg.first)?.let { maxOf(it, 0L) },
                averageDay = roundedInt(avg.second)?.let { maxOf(it, 0L) },
                averageWeeks = costCount(n.first),
                averageDays = costCount(n.second),
                cacheHitWeeks = costRatio(hit.first),
                cacheHitDays = costRatio(hit.second),
                hitBaseWeeks = hitBase.first,
                hitBaseDays = hitBase.second,
                sync = sync,
                missing = missing,
                missingNames = missingNames,
                unpricedModels = unpricedModels,
                unpricedRequests = unpricedRequests,
                models = models,
                devices = devices,
            )
        }

        /** 从最后一项结束的时间往前排：每一项接着上一项开始；请求数、token 和金额一一对应（从后往前对齐），日期照给的（按天的） */
        private fun periods(
            amounts: List<Any?>,
            end: Double,
            since: Double?,
            requests: List<Any?>,
            unpriced: List<Any?>,
            tokens: List<Any?>,
            dates: List<String?> = emptyList(),
            hours: (Int) -> Long,
        ): List<CostPeriod> {
            fun back(l: List<Any?>, i: Int): Any? {
                val j = l.size - (amounts.size - i)
                return if (j >= 0 && j < l.size) l[j] else null
            }
            val out = ArrayList<CostPeriod>()
            var t = end
            for (i in amounts.indices.reversed()) {
                val start = t - hours(i).toDouble() * 3600
                out.add(
                    CostPeriod(
                        startEpoch = start, endEpoch = t, cents = costCents(amounts[i]), current = i == amounts.size - 1,
                        partial = since?.let { it > start } ?: false, requests = costCount(back(requests, i)),
                        unpricedRequests = costCount(back(unpriced, i)), date = if (i < dates.size) dates[i] else null,
                        tokens = CostTokens.fromJson(back(tokens, i)),
                    ),
                )
                t = start
            }
            return out.reversed()
        }

        /** 按天的 back 项各是哪一天：最后一项是 cca 给的今天（YYYY-MM-DD，那台电脑上的本地日期），往前一项早一天（按公历数）；认不出是空的 */
        fun dates(back: Int, from: Any?): List<String?> {
            if (back <= 0) return emptyList()
            val s = from as? String ?: return emptyList()
            val today = costDay(s)?.atZone(ZoneOffset.UTC)?.toLocalDate() ?: return emptyList()
            return (0 until back).map { i ->
                val d = today.plusDays((i - (back - 1)).toLong())
                String.format(Locale.ROOT, "%04d-%02d-%02d", d.year, d.monthValue, d.dayOfMonth)
            }
        }

        /** 设备的编号：16 个小写十六进制字符，不是的不要 */
        fun deviceKey(x: Any?): String = (x as? String)?.takeIf { lowerHex(it, 16) } ?: ""

        /**
         * 同一台电脑上的几份加在一起（折合金额页「不在列表里的账号」那一行：宿主按账号分开放的几份里没去掉的那几份）：各项照从后往前
         * 一一对应（同一台电脑同一个时候算的，起止一样），起止、日期照项数最多的那一份；金额、请求数、token、合计、平均相加（平均算不出来的
         * 不算，都算不出来是 null），平均了几周几天照最多的，开始有记录的时间照最早的；缓存命中率照读缓存的、输入的 token 先加起来再算（有一份
         * 没给时只有一份有用量才照它的）；按模型的同名相加（CostModel.combined；有一份没带时不带）。没有同步的状态、按设备的。一份都没有是 null，
         * 只有一份就是它
         */
        fun combined(parts: List<AccountCost>): AccountCost? {
            val first = parts.firstOrNull() ?: return null
            if (parts.size == 1) return first
            val since = parts.mapNotNull { it.sinceEpoch }.minOrNull()
            fun merge(lists: List<List<CostPeriod>>): List<CostPeriod> {
                val base = lists.maxByOrNull { it.size } ?: return emptyList()
                return base.mapIndexed { i, p ->
                    val back = base.size - i
                    val same = lists.mapNotNull { l -> if (l.size >= back) l[l.size - back] else null }
                    val tokens = same.mapNotNull { it.tokens }
                    CostPeriod(
                        startEpoch = p.startEpoch, endEpoch = p.endEpoch, cents = same.sumOf { it.cents }, current = p.current,
                        partial = since?.let { it > p.startEpoch } ?: false, requests = same.sumOf { it.requests },
                        unpricedRequests = same.sumOf { it.unpricedRequests }, date = p.date,
                        tokens = if (tokens.isEmpty()) null else tokens.drop(1).fold(tokens[0]) { a, b -> a + b },
                    )
                }
            }
            fun avg(days: Boolean): Long? {
                val l = parts.mapNotNull { it.average(days) }
                return if (l.isEmpty()) null else l.sum()
            }
            fun hitOf(days: Boolean): Pair<Double?, CostHitBase?> {
                val used = parts.filter { it.total(days) > 0 || it.cacheHit(days) != null }
                val one = if (used.size == 1) used[0].cacheHit(days) else null
                if (!used.all { it.hitBase(days) != null }) return Pair(one, null)
                val base = parts.mapNotNull { it.hitBase(days) }.fold(CostHitBase(0, 0)) { a, b -> a + b }
                return Pair(base.ratio ?: one, base)
            }
            val unpriced = ArrayList<String>()
            for (m in parts.flatMap { it.unpricedModels }) if (m !in unpriced) unpriced.add(m)
            val hw = hitOf(false)
            val hd = hitOf(true)
            return AccountCost(
                sinceEpoch = since, weeks = merge(parts.map { it.weeks }), days = merge(parts.map { it.days }),
                weeksTotal = parts.sumOf { it.weeksTotal }, daysTotal = parts.sumOf { it.daysTotal },
                averageWeek = avg(false), averageDay = avg(true),
                averageWeeks = parts.maxOf { it.averageWeeks }, averageDays = parts.maxOf { it.averageDays },
                cacheHitWeeks = hw.first, cacheHitDays = hd.first, hitBaseWeeks = hw.second, hitBaseDays = hd.second,
                sync = "", missing = 0, missingNames = emptyList(),
                unpricedModels = unpriced.take(6), unpricedRequests = parts.sumOf { it.unpricedRequests },
                models = if (parts.all { it.models != null }) CostModel.combined(parts.map { it.models ?: emptyList() }) else null,
                devices = emptyList(),
            )
        }
    }
}

/** 金额（美分，不小于 0） */
fun costCents(v: Any?): Long = maxOf(roundedInt(v) ?: 0L, 0L)

/** 次数（不小于 0） */
fun costCount(v: Any?): Long = maxOf(roundedInt(v) ?: 0L, 0L)

/** 0～1 的比例；没有是 null */
fun costRatio(v: Any?): Double? = finiteNumber(v)?.let { minOf(maxOf(it, 0.0), 1.0) }

/**
 * cca 给的公历日期（YYYY-MM-DD）那一天的正午（UTC）；认不出是 null。日子照 Swift 的 Calendar 宽松地算：月份对、日子在 1～31 就认，
 * 这个月没有的那几天往后顺（2026 年的 2 月 30 日是 3 月 2 日）
 */
fun costDay(s: String): Instant? {
    val parts = s.split("-")
    if (parts.size != 3 || parts[0].length != 4 || parts[1].length != 2 || parts[2].length != 2) return null
    val y = swiftInt(parts[0]) ?: return null
    val m = swiftInt(parts[1]) ?: return null
    val d = swiftInt(parts[2]) ?: return null
    if (m !in 1..12 || d !in 1..31) return null
    return LocalDate.of(y, m, 1).plusDays((d - 1).toLong()).atTime(12, 0).toInstant(ZoneOffset.UTC)
}

/** Swift 的 Int(String)：前面可以有一个 + 或 -，后面只认 ASCII 的数字（Kotlin 的 toIntOrNull 还认别的文字里的数字） */
private fun swiftInt(s: String): Int? {
    val digits = if (s.startsWith('+') || s.startsWith('-')) s.substring(1) else s
    if (digits.isEmpty() || !digits.all { it in '0'..'9' }) return null
    return s.toIntOrNull()
}

/** 那台电脑的折合金额里不是哪个账号的那几样（cca 的 cost_total） */
class HostCost private constructor(
    /** 价格表的日期（cca 给的 YYYY-MM-DD） */
    val pricesDate: String,
    /** 上次统计的时间；还没统计过是 null */
    val updatedEpoch: Double?,
    /** 正在做第一次统计（要把会话记录全读一遍） */
    val scanning: Boolean,
    /** 那台电脑近 30 天认不出是哪个账号的（美分，只算它自己的） */
    val unattributed: Long,
    /** 账号太多、放不下：各个账号的折合金额没带按模型、按设备的（3.9.8 以前的宿主连「无法识别账号」那一份也不带；起的带着，没有按模型的） */
    val brief: Boolean,
    /** 那台电脑在设备列表里的编号（和账号的 devices 里同一台的 key 一样）；以前的 cca 没给是空的 */
    val me: String,
    /**
     * 那台电脑自己认不出是哪个账号的用量（和账号的折合金额一样的样子，按日历的周切）：「无法识别账号」那一组里一台电脑一行，不算进合计
     * （一台电脑经几个 Team 配对时每一份里都有：App 只认一份）。3.9.8 起带着读缓存的、输入的 token 和按模型的（太长时不带按模型的）。没有这种用量、以前的 cca（3.9.8 以前的账号太多时也）没带时是 null
     */
    val orphan: AccountCost?,
    /** 那台电脑在设备列表里的名字（「无法识别账号」那一行写它） */
    val orphanName: String,
    /**
     * 那台电脑上不在账号表里、cca 管过的账号的用量（3.9.8 起；3.9.8～3.9.12 的 cca 还含不经 cca 登录的；以前的 cca、没有时是空的）：它自己
     * 的那一份，以前经 Team 同步过的另带别的设备的（3.9.11 起）。各组的「不在列表里的账号」，算进合计（一台电脑经几个 Team 配对时每一份里
     * 都有：App 只认一份）
     */
    val removed: List<HostRemoved>,
    /**
     * 那台电脑上的会话（宿主的 sessions_doc：近 14 天、每种工具最多 20 个，最后一条回复新的在前，宿主排好的；App 的「会话用量」）：
     * 只在那台电脑上统计，不经 Team 同步，只经配对给这台手机。以前的 cca、一个都没有、太长没放（sessionsLeftOut）时是空的
     */
    val sessions: List<HostSession>,
    /** 太长、放不下，没带会话用量（宿主给的 `"sessions": false`）：照它说一声，不说成没有会话 */
    val sessionsLeftOut: Boolean,
    /**
     * 同上，按金额挑的（宿主给的 sessions_by_usd：近 14 天的会话里每种工具金额最多的 20 个，金额多的在前，宿主排好的；「会话用量」的
     * 「按金额」）。以前的 cca 没给、太长没放（sessionsByUSDLeftOut）、会话用量都没放时是 null：按金额看时只排得了 sessions 里的那几个
     */
    val sessionsByUSD: List<HostSession>?,
    /** 太长、放不下，没带按金额挑的那一份（宿主给的 `"sessions_by_usd": false`；最后使用的那一份还带着） */
    val sessionsByUSDLeftOut: Boolean,
) {
    override fun equals(other: Any?): Boolean =
        other is HostCost && pricesDate == other.pricesDate && updatedEpoch == other.updatedEpoch && scanning == other.scanning &&
            unattributed == other.unattributed && brief == other.brief && me == other.me && orphan == other.orphan &&
            orphanName == other.orphanName && removed == other.removed && sessions == other.sessions && sessionsLeftOut == other.sessionsLeftOut &&
            sessionsByUSD == other.sessionsByUSD && sessionsByUSDLeftOut == other.sessionsByUSDLeftOut

    override fun hashCode(): Int =
        listOf(pricesDate, scanning, unattributed, brief, me, orphan, orphanName, removed, sessions, sessionsLeftOut, sessionsByUSD).hashCode()

    override fun toString(): String =
        "HostCost(pricesDate=$pricesDate, updatedEpoch=$updatedEpoch, scanning=$scanning, unattributed=$unattributed, brief=$brief, me=$me, " +
            "orphan=$orphan, orphanName=$orphanName, removed=$removed, sessions=$sessions, sessionsLeftOut=$sessionsLeftOut, " +
            "sessionsByUSD=$sessionsByUSD, sessionsByUSDLeftOut=$sessionsByUSDLeftOut)"

    companion object {
        /** 最多认几项（三种工具各 status.rs 的 COST_REMOVED 个账号、再加记不出邮箱的那一项还有富余） */
        const val removedMax = 32

        /** 每种工具最多认几个会话（宿主的 SESS_PHONE：每种工具各算各的，App 按工具分组；3.8.13 以前的宿主是一共 20 个，照样认） */
        const val recentMax = 20

        /** 一共最多看几项（三种工具各 recentMax 个还有富余；以后多了工具也不至于没有边） */
        const val scanMax = 100

        fun fromJson(x: Any?): HostCost? {
            val j = jsonObject(x) ?: return null
            return HostCost(
                pricesDate = clean(j["prices_date"], 16),
                updatedEpoch = finiteNumber(j["updated"]),
                scanning = jsonBool(j["scanning"]) ?: false,
                unattributed = costCents(j["unattributed"]),
                brief = jsonBool(j["brief"]) ?: false,
                me = AccountCost.deviceKey(j["me"]),
                orphan = AccountCost.fromJson(j["orphan"]),
                orphanName = clean(jsonObject(j["orphan"])?.get("name"), 48),
                removed = (jsonArray(j["removed"]) ?: emptyList()).take(removedMax).mapNotNull { HostRemoved.fromJson(it) },
                sessions = sessionList(j["sessions"]) ?: emptyList(),
                sessionsLeftOut = jsonBool(j["sessions"]) == false,
                sessionsByUSD = sessionList(j["sessions_by_usd"]),
                sessionsByUSDLeftOut = jsonBool(j["sessions_by_usd"]) == false,
            )
        }

        /**
         * 一台电脑经几个 Team 配对时放上来几份（一个配对一份）：账号按 Team 分开放、各份里不重复；这台电脑自己的那几样（认不出账号的用量、
         * 不在列表里的账号、认不出账号的会话、以前的 cca 给的近 30 天认不出账号的金额）每一份里都一样，加几遍就多算几遍。这几样一台电脑
         * 只认一份：照给的先后（配对的先后）取头一份有它的（has）。me 一样的算一台电脑；以前的 cca 没给 me 的认不出，一份算一台。
         * cost 取一项的那台电脑的折合金额那几样，没有的不要
         */
        fun <T> perMachine(items: List<T>, cost: (T) -> HostCost?, has: (HostCost) -> Boolean): List<T> {
            val seen = HashSet<String>()
            return items.filter { x ->
                val c = cost(x)
                c != null && has(c) && (c.me.isEmpty() || seen.add(c.me))
            }
        }

        /** 宿主给的一份会话（sessions、sessions_by_usd）：前 scanMax 项里坏的不要，每种工具最多 recentMax 个，照宿主排好的先后；不是数组的是 null */
        fun sessionList(x: Any?): List<HostSession>? {
            val l = jsonArray(x) ?: return null
            val per = HashMap<String, Int>()
            return l.take(scanMax).withIndex().mapNotNull { (i, row) ->
                val s = HostSession.fromJson(row, i.toLong()) ?: return@mapNotNull null
                val n = (per[s.tool] ?: 0) + 1
                per[s.tool] = n
                if (n <= recentMax) s else null
            }
        }
    }
}

/**
 * 那台电脑上不在账号表里、cca 管过的账号（删掉了的、Team 不再分配而移出的；3.9.8～3.9.12 的 cca 还含不经 cca 登录的）的用量（宿主的
 * removed_doc，3.9.8 起）：一种工具里一个账号的（带 aid）或者并成的一项（不带）。cost 是那台电脑自己的那一份；以前经 Team 同步过的账号另带别的设备的那几份（others，3.9.11 起）
 */
class HostRemoved(
    /** claude、codex、agy */
    val tool: String,
    accounts: Long,
    /**
     * 账号摘要（和账号的 aid 一样算：经 Team 同步过的用那个 Team 的盐，3.9.13 起不管经哪个配对放上来；没经 Team 同步过的用这个配对的盐）：
     * 别的电脑列着这个账号、那一行用过它的设备里有这台电脑时，这台的这一份已经在那一行里了，App 不再加（Pages.costRemoved）。并成的一项、那台电脑不在 Team 里时是空的
     */
    val aid: String = "",
    /** 那台电脑自己的那一份（不带按设备的、同步的状态）；它没用过、只有别的设备用过的账号是 null（3.9.11 起；以前的 App 不认这样的项） */
    val cost: AccountCost?,
    others: List<HostRemovedShare> = emptyList(),
) {
    /** 几个账号 */
    val accounts: Long = maxOf(accounts, 1L)

    /** 别的设备经 Team 同步来的那几份（宿主的 others：以前同步过、现在不在它账号表里的账号；Brief 时不放） */
    val others: List<HostRemovedShare> = if (aid.isEmpty()) emptyList() else others

    override fun equals(other: Any?): Boolean =
        other is HostRemoved && tool == other.tool && accounts == other.accounts && aid == other.aid && cost == other.cost &&
            others == other.others

    override fun hashCode(): Int = listOf(tool, accounts, aid, cost, others).hashCode()

    override fun toString(): String = "HostRemoved(tool=$tool, accounts=$accounts, aid=$aid, cost=$cost, others=$others)"

    companion object {
        /** 最多认几台别的设备（宿主的 COST_DEVICES 还有富余） */
        const val othersMax = 16

        /**
         * {"tool", "n": 几个账号, "aid", "cost": 和账号的一样, "others": [{"k", "name", "stale", "cost"}]}：没有工具的、cost 和 others
         * 都没有的不要；aid 不是 32 个小写十六进制字符的当没有（没有 aid 的不认 others：去不了重）；others 里坏的、编号重复的不要
         */
        fun fromJson(x: Any?): HostRemoved? {
            val j = jsonObject(x) ?: return null
            val tool = clean(j["tool"], 16)
            val aid = (j["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: ""
            val others = ArrayList<HostRemovedShare>()
            if (aid.isNotEmpty()) {
                for (o in (jsonArray(j["others"]) ?: emptyList()).take(othersMax)) {
                    val s = HostRemovedShare.fromJson(o) ?: continue
                    if (others.none { it.key == s.key }) others.add(s)
                }
            }
            val cost = AccountCost.fromJson(j["cost"])
            if (tool.isEmpty() || (cost == null && others.isEmpty())) return null
            return HostRemoved(tool, roundedInt(j["n"]) ?: 1L, aid, cost, others)
        }
    }
}

/** 不在那台电脑账号表里的一个账号在别的一台设备上的那一份（宿主的 removed_doc 的 others 的一项，3.9.11 起） */
data class HostRemovedShare(
    /** 设备的编号（和账号的 devices 里同一台的 key、那台电脑的 HostCost.me 一样） */
    val key: String,
    /** 设备的名字 */
    val name: String,
    /** 很久没同步了 */
    val stale: Boolean = false,
    /** 那台设备的那一份（不带按设备的、同步的状态） */
    val cost: AccountCost,
) {
    companion object {
        /** {"k": 设备的编号, "name", "stale": true, "cost"}：编号不对、没有按周按天的不要 */
        fun fromJson(x: Any?): HostRemovedShare? {
            val j = jsonObject(x) ?: return null
            val cost = AccountCost.fromJson(j["cost"]) ?: return null
            val key = AccountCost.deviceKey(j["k"])
            if (key.isEmpty()) return null
            return HostRemovedShare(key, clean(j["name"], 48), jsonBool(j["stale"]) ?: false, cost)
        }
    }
}

/**
 * 那台电脑上最近的一个会话（宿主的 sessions_doc 给的一项：`[工具, 账号编号, 目录, 开始, 最后, 美分, 请求数, [输入, 输出, 缓存读, 缓存写],
 * 记号, 其中补上的美分, 没算钱的请求数, [模型…], 内容简介, 评审, 续接]`，取自 cca 的 cost_sessions，PROTOCOL 2.2；后面没有的几样不写）。会话的
 * id 不放上来：能续接的（HostResume）只有按配对算的编号。开始晚于最后的当作同一刻，金额、次数负的算 0，认不出的记号是 0
 */
class HostSession(
    /** claude、codex、agy */
    val tool: String,
    /** 用过的账号在这个配对里的编号（AccountStatus.id；用过几个的是头一个）；认不出是哪个账号的（不经 cca 直接登录的……）是 null */
    val account: String?,
    /** 工作目录（宿主把主目录写成了 ~）；没记下的是 null */
    val dir: String?,
    firstEpoch: Double,
    val lastEpoch: Double,
    cents: Long,
    requests: Long,
    /** token：不是四个数时是 null */
    val tokens: CostTokens?,
    mark: Long = 0,
    gapCents: Long = 0,
    unpricedRequests: Long = 0,
    /** 金额最多的几个模型（cca 给的，最多 3 个，金额多的在前） */
    val models: List<HostSessionModel> = emptyList(),
    /** 内容简介（会话的标题，没有标题的是说的头一句、最后一句）；没有的、以前的宿主没给的是 null */
    val topic: String? = null,
    /** 并行评审评过它（Claude Code 的会话）；没评过的是 null */
    val reviewed: SessionReviewed? = null,
    /** 这是评审自己的对话：评的那个会话的内容简介（说不出来的是 ""）；不是评审的对话是 null */
    val reviewOf: String? = null,
    /** 怎么续接它；这台手机续接不了那台电脑上的会话（HostStatus.canResume）、这个会话续接不了的（记录没了、评审自己的对话）是 null */
    val resume: HostResume? = null,
    /** 在那台电脑给的列表（sessions 或者 sessions_by_usd）里第几个（宿主排好的先后） */
    val index: Long,
) {
    /** 第一条、最后一条回复的时间（那台电脑的钟）；开始晚于最后的当作同一刻（Swift 的 min(firstEpoch, lastEpoch)） */
    val firstEpoch: Double = if (lastEpoch < firstEpoch) lastEpoch else firstEpoch

    /** 美分 */
    val cents: Long = maxOf(cents, 0L)
    val requests: Long = maxOf(requests, 0L)

    /**
     * 金额前面写什么（宿主的 sess_mark，Mac App 的 CostSession.allUnpriced、estimated）：2 是请求都用的没有公开价格的模型，1 是有按同系列的
     * 标价估算的新模型，0 是都照标价算的（还没给这一样的宿主也是 0）
     */
    val mark: Long = if (mark in 0L..2L) mark else 0L

    /** 其中照 Claude Code 自己记的合计补上的（美分，会话记录里没有的那部分；cca 的 gap_usd） */
    val gapCents: Long = maxOf(gapCents, 0L)

    /** 用的模型没有公开价格、没算进金额的请求数 */
    val unpricedRequests: Long = maxOf(unpricedRequests, 0L)

    val id: Long get() = index

    /** 都没有公开价格（金额写「没有公开价格」） */
    val allUnpriced: Boolean get() = mark == 2L

    /** 有按同系列的标价估算的新模型（金额前面加「≈」） */
    val estimated: Boolean get() = mark == 1L

    override fun equals(other: Any?): Boolean =
        other is HostSession && tool == other.tool && account == other.account && dir == other.dir && firstEpoch == other.firstEpoch &&
            lastEpoch == other.lastEpoch && cents == other.cents && requests == other.requests && tokens == other.tokens &&
            mark == other.mark && gapCents == other.gapCents && unpricedRequests == other.unpricedRequests && models == other.models &&
            topic == other.topic && reviewed == other.reviewed && reviewOf == other.reviewOf && resume == other.resume && index == other.index

    override fun hashCode(): Int =
        listOf(tool, account, dir, cents, requests, tokens, mark, gapCents, unpricedRequests, models, topic, reviewed, reviewOf, resume, index).hashCode()

    override fun toString(): String =
        "HostSession(tool=$tool, account=$account, dir=$dir, firstEpoch=$firstEpoch, lastEpoch=$lastEpoch, cents=$cents, requests=$requests, " +
            "tokens=$tokens, mark=$mark, gapCents=$gapCents, unpricedRequests=$unpricedRequests, models=$models, topic=$topic, " +
            "reviewed=$reviewed, reviewOf=$reviewOf, resume=$resume, index=$index)"

    companion object {
        /** 内容简介最多认几个字（宿主的 TOPIC_PHONE 还有富余） */
        const val topicMax = 80

        /** 宿主给的一项；不是数组、没有工具、没有最后的时间的不要；模型里不像样的不要。以后在后面加的几样不管 */
        fun fromJson(x: Any?, index: Long): HostSession? {
            val l = jsonArray(x) ?: return null
            if (l.size < 7) return null
            val last = finiteNumber(l[4]) ?: return null
            val tool = clean(l[0], 16)
            if (tool.isEmpty()) return null
            val account = (l[1] as? String)?.takeIf { lowerHex(it, 16) }
            return HostSession(
                tool = tool,
                account = account,
                dir = Texts0.nonEmpty(clean(l[2], 256)),
                firstEpoch = finiteNumber(l[3]) ?: last,
                lastEpoch = last,
                cents = costCents(l[5]),
                requests = costCount(l[6]),
                tokens = if (l.size > 7) CostTokens.fromJson(l[7]) else null,
                mark = if (l.size > 8) (roundedInt(l[8]) ?: 0L) else 0L,
                gapCents = if (l.size > 9) costCents(l[9]) else 0L,
                unpricedRequests = if (l.size > 10) costCount(l[10]) else 0L,
                models = if (l.size > 11) (jsonArray(l[11]) ?: emptyList()).take(3).mapNotNull { HostSessionModel.fromJson(it) } else emptyList(),
                topic = if (l.size > 12) Texts0.nonEmpty(clean(l[12], topicMax)) else null,
                reviewed = if (l.size > 13) SessionReviewed.fromJson(l[13]) else null,
                reviewOf = if (l.size > 13 && l[13] is String) clean(l[13], topicMax) else null,
                resume = if (l.size > 14) HostResume.fromJson(l[14]) else null,
                index = index,
            )
        }
    }
}

/**
 * 怎么续接以前的一个会话（宿主的 Again 给的：`[会话的编号, 用哪个账号]`；会话用量的第 15 样、评审导图的第 8 样）：那台电脑让这台手机续接会话时
 * 才有
 */
data class HostResume(
    /** 会话的编号（16 个小写的十六进制字符，按配对算的）：续接时带回去（LAUNCH 的 s） */
    val id: String,
    /**
     * 原来的账号在这个配对里的编号（AccountStatus.id）；null：它在这里用不了（不在那台电脑的账号表里了、Team 不再分配、这个配对看不到），先选一个
     */
    val account: String? = null,
) {
    companion object {
        /** 宿主给的一项；不是数组、编号不是那个样子的是 null */
        fun fromJson(x: Any?): HostResume? {
            val l = jsonArray(x) ?: return null
            val id = (l.firstOrNull() as? String)?.takeIf { lowerHex(it, 16) } ?: return null
            return HostResume(id, (l.getOrNull(1) as? String)?.takeIf { lowerHex(it, 16) })
        }
    }
}

/** 会话里的一个模型（宿主的 sess_models 给的一项：`[模型名, 美分, 请求数, 没算钱的请求数, 按谁的价格估算]`；Mac App 展开以后的「模型」） */
class HostSessionModel(
    /** 模型名；会话记录里没写的是 ""（写「未记录模型名」） */
    val name: String,
    cents: Long,
    requests: Long,
    unpricedRequests: Long = 0,
    /** 价格表里还没有、暂按哪个模型的标价估算的（金额前面加「≈」）；照标价算的是 null */
    val pricedAs: String? = null,
) {
    val cents: Long = maxOf(cents, 0L)
    val requests: Long = maxOf(requests, 0L)
    val unpricedRequests: Long = maxOf(unpricedRequests, 0L)

    /** 请求都没算钱（金额写「没有公开价格」；同 Mac App 的 allUnpriced） */
    val allUnpriced: Boolean get() = cents == 0L && requests > 0 && unpricedRequests >= requests

    override fun equals(other: Any?): Boolean =
        other is HostSessionModel && name == other.name && cents == other.cents && requests == other.requests &&
            unpricedRequests == other.unpricedRequests && pricedAs == other.pricedAs

    override fun hashCode(): Int = listOf(name, cents, requests, unpricedRequests, pricedAs).hashCode()

    override fun toString(): String =
        "HostSessionModel(name=$name, cents=$cents, requests=$requests, unpricedRequests=$unpricedRequests, pricedAs=$pricedAs)"

    companion object {
        /** 宿主给的一项；不是数组、不到四样、模型名不是字符串的不要 */
        fun fromJson(x: Any?): HostSessionModel? {
            val l = jsonArray(x) ?: return null
            if (l.size < 4 || l[0] !is String) return null
            return HostSessionModel(
                name = clean(l[0], 48), cents = costCents(l[1]), requests = costCount(l[2]), unpricedRequests = costCount(l[3]),
                pricedAs = if (l.size > 4) Texts0.nonEmpty(clean(l[4], 48)) else null,
            )
        }
    }
}

/** 这个配对所在的 Team（cca 的 config.teams 里那一项）：手机上的「共享与同步」页 */
class HostTeam private constructor(
    val name: String,
    /** 那台电脑在这个 Team 里是 admin（管理员）还是 member */
    val role: String,
    /** 别的管理员授予的管理员（不是建 Team 的那台） */
    val coadmin: Boolean,
    /** local、pending、ok、removed、lost、error……（PROTOCOL 4.14） */
    val state: String,
    /** 没同步成、被移除时 cca 给的原因 */
    val error: String,
    /** 配置同步到第几版（0 是还没同步过） */
    val seq: Long,
    /** 分给那台电脑几个账号 */
    val accounts: Long,
    /** 那台电脑在 Team 里叫什么 */
    val device: String,
    /** 服务器的地址（主机名和端口） */
    val host: String,
    val joinedEpoch: Double?,
    /** 服务器比那台电脑上的 cca 要的旧、要更新：为什么（cca 给的）；不用更新是 null */
    val update: String?,
    /** 浏览器服务是哪一档、给几个账号启用了（cca 4.1.0 起）；没激活、旧版的宿主是 null */
    val plan: HostBrowserPlan?,
    /**
     * 这台服务器的入口（主机:端口；管理员还没加过是空的）：这台手机连不上服务器自己的地址时经它们走（Route.kt）。
     * 这个 Team 用不了入口、旧版的宿主是 null
     */
    val entries: List<String>?,
    /** 那台电脑现在经哪个入口连服务器（主机:端口）；直接连的是 null */
    val via: String?,
) {
    /**
     * 能管理这个 Team：建 Team 的那台（role 是 admin）和别的管理员（role 是 member、coadmin 是 true：建 Team 的那台给的），
     * 和 Mac App 的 TeamEntry 一样
     */
    val isAdmin: Boolean get() = role == "admin" || coadmin

    /** 建 Team 的那台（拿着根密钥） */
    val isOwner: Boolean get() = role == "admin"

    /**
     * 要用户知道的（Mac App 的 TeamState.failing：侧栏「共享与同步」那一行的「Team 要处理」）：被移除了、记录没了、没同步成，
     * 和认不出的状态；ok、pending、local 不算
     */
    val failing: Boolean get() = state !in listOf("ok", "pending", "local")

    override fun equals(other: Any?): Boolean =
        other is HostTeam && name == other.name && role == other.role && coadmin == other.coadmin && state == other.state &&
            error == other.error && seq == other.seq && accounts == other.accounts && device == other.device && host == other.host &&
            joinedEpoch == other.joinedEpoch && update == other.update && plan == other.plan && entries == other.entries && via == other.via

    override fun hashCode(): Int = listOf(name, role, coadmin, state, error, seq, accounts, device, host, update, plan, entries, via).hashCode()

    override fun toString(): String =
        "HostTeam(name=$name, role=$role, coadmin=$coadmin, state=$state, error=$error, seq=$seq, accounts=$accounts, device=$device, " +
            "host=$host, joinedEpoch=$joinedEpoch, update=$update, plan=$plan, entries=$entries, via=$via)"

    companion object {
        fun fromJson(x: Any?): HostTeam? {
            val j = jsonObject(x) ?: return null
            // 入口：清理过、不重复、最多 Routes.altMax 个；via 不在里面的不算。没有 entries 这一项的两样都没有
            val entries = jsonArray(j["entries"])?.let { l ->
                val out = ArrayList<String>()
                for (e in l) {
                    val s = clean(e, Routes.entryMax)
                    if (s.isNotEmpty() && s !in out && out.size < Routes.altMax) out.add(s)
                }
                out
            }
            val via = entries?.let { all -> clean(j["via"], Routes.entryMax).takeIf { it in all } }
            return HostTeam(
                name = clean(j["name"], 64),
                role = clean(j["role"], 16),
                coadmin = jsonBool(j["coadmin"]) ?: false,
                state = clean(j["state"], 16),
                error = clean(j["error"], 160),
                seq = maxOf(roundedInt(j["seq"]) ?: 0L, 0L),
                accounts = maxOf(roundedInt(j["accounts"]) ?: 0L, 0L),
                device = clean(j["device"], 64),
                host = clean(j["host"], 128),
                joinedEpoch = finiteNumber(j["joined"]),
                update = if (j["update"] is String) clean(j["update"], 160) else null,
                plan = HostBrowserPlan.fromJson(j["plan"]),
                entries = entries,
                via = via,
            )
        }
    }
}

/**
 * 一个 Team 的浏览器服务（HostTeam 的 plan，辅助程序 status.rs 的 team_of，取自 PROTOCOL 4.14 的 browser_plan；cca 4.1.0 起）：哪一档套餐、
 * 给几个账号启用了独立浏览器。和账号自己的套餐（AccountStatus 的 plan、tier）是两回事，档次的取值和画法一样
 */
data class HostBrowserPlan(
    /** free、pro、max、ultra…… */
    val id: String,
    /** 档位的名字（原样显示）和档次（entry、standard、advanced、premium：TierMark 照它画） */
    val label: String,
    val tier: String,
    val used: Long,
    val max: Long,
    /** 付费的什么时候到期；免费的没有 */
    val expiresEpoch: Double?,
    val expired: Boolean,
    /** 到期以后接着用的那一档的名字（then）；后面没有了是 null */
    val laterLabel: String? = null,
) {
    /** 付费的（免费的没有到期这回事） */
    val paid: Boolean get() = id != "free"

    companion object {
        fun fromJson(x: Any?): HostBrowserPlan? {
            val j = jsonObject(x) ?: return null
            val id = Texts0.nonEmpty(clean(j["id"], 16)) ?: return null
            return HostBrowserPlan(
                id = id,
                label = Texts0.nonEmpty(clean(j["label"], 24)) ?: (id.take(1).uppercase(Locale.ROOT) + id.drop(1)),
                tier = clean(j["tier"], 16),
                used = maxOf(roundedInt(j["used"]) ?: 0L, 0L),
                max = maxOf(roundedInt(j["max"]) ?: 0L, 0L),
                expiresEpoch = finiteNumber(j["exp"]),
                expired = jsonBool(j["expired"]) ?: false,
                laterLabel = Texts0.nonEmpty(clean(j["then"], 24)),
            )
        }
    }
}
