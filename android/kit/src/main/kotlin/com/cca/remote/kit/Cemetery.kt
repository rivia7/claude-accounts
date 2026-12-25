// 那台电脑上的 Claude 墓碑（Cemetery.swift；宿主的 cemetery，status.rs 的 host_cemetery_of；Mac App 的是 PROTOCOL 2.2 的 state.cemetery）：Claude 账号用了多久、哪些被封了。
// 数字都是电脑上算好的，手机不重算；没有邮箱、账号表的键：账号是按配对算的 16 位编号，金额是美分
package com.cca.remote.kit

data class HostCemetery(
    /** 那台电脑上的个数；列表里可能少几个（别的 Team 的账号这个配对看不到，太多的只放前面几个） */
    val totalAccounts: Int,
    val activeAccounts: Int,
    val bannedAccounts: Int,
    /** 已移出或删除的：不算封号 */
    val retiredAccounts: Int,
    /** 已封号里说不出用了多久的（没有使用记录）：下面几项都没算它们 */
    val unknownAccounts: Int,
    /** 48 小时内被封的几个、占已封号的百分之几 */
    val earlyAccounts: Int,
    val earlyPct: Double?,
    val survival48hPct: Double?,
    val survival7dPct: Double?,
    val survival14dPct: Double?,
    val survival30dPct: Double?,
    /** 被封前用了多久 */
    val medianLifespanSecs: Int?,
    val shortestLifespanSecs: Int?,
    val longestLifespanSecs: Int?,
    /** 封号前的折合金额（已封号的加起来，美分）；折合金额关着是 null */
    val bannedCents: Int?,
    val bannedAverageCents: Int?,
    val bannedRequests: Int?,
    val buckets: List<Bucket>,
    val active: List<ActiveAccount>,
    val tombs: List<TombItem>,
    val retired: List<TombItem>,
) {
    /** 「已封号」那个列表怎么排 */
    enum class SortOrder { Recent, Shortest, Longest, Cents }

    /** 「账号用了多久」的一段 */
    data class Bucket(val id: String, val label: String, val banned: Int, val active: Int) {
        val total: Int get() = banned + active

        companion object {
            fun fromJson(x: Any?): Bucket? {
                val j = jsonObject(x) ?: return null
                val id = Texts0.nonEmpty(clean(j["id"], 24)) ?: return null
                return Bucket(id, Texts0.nonEmpty(clean(j["label"], 32)) ?: id, count(j["banned"]), count(j["active"]))
            }
        }
    }

    /** 在用的一个账号 */
    data class ActiveAccount(
        /** 账号的编号（和账号列表里的一样：点了去它的账号页） */
        val id: String,
        val name: String,
        val plan: String = "",
        val planTier: String = "",
        val node: String = "",
        /** 第一次用它的时间；没有使用记录是 null。用了多久照它和现在的时间算 */
        val bornEpoch: Double? = null,
        /** 用了还不到 48 小时 */
        val under48h: Boolean = false,
        /** 折合金额（美分）、请求数：没有用量记录、折合金额关着是 0 */
        val cents: Int = 0,
        val requests: Int = 0,
    ) {
        companion object {
            fun fromJson(x: Any?): ActiveAccount? {
                val j = jsonObject(x) ?: return null
                val id = (j["id"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
                return ActiveAccount(
                    id = id,
                    name = Texts0.nonEmpty(clean(j["name"], 48)) ?: "Claude 账号",
                    plan = clean(j["plan"], 24),
                    planTier = clean(j["plan_tier"], 16),
                    node = clean(j["node"], 48),
                    bornEpoch = finiteNumber(j["born"]),
                    under48h = jsonBool(j["early"]) == true,
                    cents = count(j["cents"]),
                    requests = count(j["reqs"]),
                )
            }
        }
    }

    /** 不在用了的一个账号：已封号的（tombs）、已移出或删除的（retired） */
    data class TombItem(
        val id: String,
        /** 封号记录的编号：在那台电脑上标记的才有（远程管理的 `risk_unban` 只撤得掉这种） */
        val tombstoneID: String? = null,
        /** banned | parked（移出了账号列表，登录信息还留着）| removed（从账号列表删掉了） */
        val status: String = "removed",
        val reason: String = "",
        val name: String,
        val plan: String = "",
        val planTier: String = "",
        val node: String = "",
        val bornEpoch: Double? = null,
        /** 用到什么时候；没有使用记录的，封了的是标记的时间，别的是 null */
        val endEpoch: Double? = null,
        /** 用了多久；没有使用记录是 null */
        val lifespanSecs: Int? = null,
        /** 用了不到 48 小时 */
        val under48h: Boolean = false,
        val cents: Int = 0,
        val requests: Int = 0,
        /** 封号还不到 30 天：它用过的出口，别的账号还不能用（移出、删除以后才标记的不算） */
        val protected: Boolean = false,
    ) {
        companion object {
            fun fromJson(x: Any?): TombItem? {
                val j = jsonObject(x) ?: return null
                val id = (j["id"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
                return TombItem(
                    id = id,
                    tombstoneID = (j["tomb_id"] as? String)?.takeIf { HostRisk.tombIDOK(it) },
                    status = Texts0.nonEmpty(clean(j["status"], 16)) ?: "removed",
                    reason = clean(j["reason"], 120),
                    name = Texts0.nonEmpty(clean(j["name"], 48)) ?: "Claude 账号",
                    plan = clean(j["plan"], 24),
                    planTier = clean(j["plan_tier"], 16),
                    node = clean(j["node"], 64),
                    bornEpoch = finiteNumber(j["born"]),
                    endEpoch = finiteNumber(j["end"]),
                    lifespanSecs = roundedInt(j["life"])?.let { small(it) },
                    under48h = jsonBool(j["early"]) == true,
                    cents = count(j["cents"]),
                    requests = count(j["reqs"]),
                    protected = jsonBool(j["protected"]) == true,
                )
            }
        }
    }

    /** 已封号的照选的先后排：说不出用了多久的排在按时长的最后，一样的照最近封号的在前（和 Mac App 一样） */
    fun sortedTombs(order: SortOrder): List<TombItem> {
        val recent = compareByDescending<TombItem> { it.endEpoch ?: 0.0 }.thenBy { it.id }
        return tombs.sortedWith(
            when (order) {
                SortOrder.Recent -> recent
                SortOrder.Shortest -> compareBy<TombItem> { it.lifespanSecs ?: Int.MAX_VALUE }.then(recent)
                SortOrder.Longest -> compareByDescending<TombItem> { it.lifespanSecs ?: -1 }.then(recent)
                SortOrder.Cents -> compareByDescending<TombItem> { it.cents }.then(recent)
            },
        )
    }

    companion object {
        const val bucketsMax = 8
        const val itemsMax = 48

        private fun small(n: Long): Int = n.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt()

        /** 个数、美分：没有、是负数的当 0 */
        private fun count(x: Any?): Int = small(roundedInt(x) ?: 0L)

        fun fromJson(x: Any?): HostCemetery? {
            val j = jsonObject(x) ?: return null
            if (count(j["total"]) == 0) return null
            fun pct(k: String): Double? = finiteNumber(j[k])?.takeIf { it in 0.0..100.0 }
            fun some(k: String): Int? = roundedInt(j[k])?.takeIf { it >= 0L }?.let { small(it) }
            fun list(k: String): List<Any?> = (jsonArray(j[k]) ?: emptyList()).take(itemsMax)
            val seen = HashSet<String>()
            return HostCemetery(
                totalAccounts = count(j["total"]),
                activeAccounts = count(j["active_n"]),
                bannedAccounts = count(j["banned_n"]),
                retiredAccounts = count(j["retired_n"]),
                unknownAccounts = count(j["unknown_n"]),
                earlyAccounts = count(j["early_n"]),
                earlyPct = pct("early_pct"),
                survival48hPct = pct("s48h"),
                survival7dPct = pct("s7d"),
                survival14dPct = pct("s14d"),
                survival30dPct = pct("s30d"),
                medianLifespanSecs = some("median"),
                shortestLifespanSecs = some("shortest"),
                longestLifespanSecs = some("longest"),
                bannedCents = some("cents"),
                bannedAverageCents = some("avg_cents"),
                bannedRequests = some("reqs"),
                buckets = (jsonArray(j["buckets"]) ?: emptyList()).take(bucketsMax).mapNotNull { Bucket.fromJson(it) },
                active = list("active").mapNotNull { ActiveAccount.fromJson(it) }.filter { seen.add(it.id) },
                tombs = list("tombs").mapNotNull { TombItem.fromJson(it) }.filter { seen.add(it.id) },
                retired = list("retired").mapNotNull { TombItem.fromJson(it) }.filter { seen.add(it.id) },
            )
        }
    }
}
