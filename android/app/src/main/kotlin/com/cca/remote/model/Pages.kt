package com.cca.remote.model

import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.GroupWeeks
import com.cca.remote.kit.HostSession
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Peer
import com.cca.remote.kit.UsageWeeks
import com.cca.remote.ui.Texts
import com.cca.remote.ui.costMenuName

/** 一台电脑放上来的一个账号（iPhone 的 HostedAccount；用量统计、折合金额页的一行）：哪台电脑、它放上来的那一份、账号 */
data class HostedAccount(
    val peer: Peer,
    val host: HostStatus,
    val account: AccountStatus,
    /** 几台电脑上都有它（同一个 Team 里的电脑给的账号摘要一样），只列了这一份 */
    val shared: Boolean = false,
) {
    val ref: AccountRef get() = AccountRef(peer.pid, account.id)
}

/**
 * 用量统计页的一行（iPhone 的 StatsLine、Mac App 的 StatsLine）：一个账号；Antigravity 的账号是它的一组额度（电脑上的 cca 每组各记一份
 * 每周用量），还没有记录时也是一行
 */
data class StatsLine(
    val row: HostedAccount,
    /** Antigravity 的一组；别的工具、还没有记录的 Antigravity 账号是 null */
    val group: GroupWeeks?,
) {
    val weeks: UsageWeeks? get() = group?.weeks ?: row.account.weeks
    val id: String get() = row.peer.pid + "/" + row.account.id + "#" + (group?.id ?: "")
}

/**
 * 折合金额看谁的（iPhone 的 CostScope、Mac App 的 CostScope）：所有设备加起来（整个账号），或者其中一台设备（cca 给的设备编号
 * CostDevice.key：几台电脑放上来的同一台设备一样）。手机不用账号，没有 Mac 上的「本机」。账号页的「折合金额」、折合金额页共用，记在设置里：
 * all、d:编号（认不出的当作所有设备）
 */
sealed interface CostScope {
    data object All : CostScope

    data class Device(val id: String) : CostScope

    val raw: String
        get() = when (this) {
            All -> "all"
            is Device -> "d:$id"
        }

    /** 看一台设备时它的编号；所有设备是 null */
    val key: String? get() = (this as? Device)?.id

    companion object {
        fun of(raw: String?): CostScope? =
            when {
                raw == "all" -> All
                raw != null && raw.startsWith("d:") && raw.length > 2 -> Device(raw.substring(2))
                else -> null
            }
    }
}

/** 设备菜单里的一台（CostScopePicker）：编号、菜单里写的（带说明）、按钮上写的（只有名字） */
data class CostScopeOption(val key: String, val label: String, val short: String)

/** 折合金额页设备菜单里的一台（iPhone 的 CostDeviceEntry、Mac App 的 CostTotalDevice）：各台电脑放上来的账号里用过的设备，同一台（编号一样）只列一次 */
data class CostDeviceEntry(
    val key: String,
    val name: String,
    /** 它就是配对的那台电脑（放上来的那台自己）时配对时的名字：菜单里写在后面，认得出是哪台 */
    val computer: String?,
    /** 用过的几个账号里都很久没同步上来了 */
    val stale: Boolean,
    /** 近 30 天（美分，它用过的各个账号加起来：排先后用） */
    val days: Long,
) {
    val option: CostScopeOption get() = CostScopeOption(key, Texts.costMenuName(this), name)
}

/** 「无法识别账号」那一组的一行：一台电脑自己认不出是哪个账号的用量（cca 3.8.0 起放上来的 orphan） */
data class CostOrphan(
    val peer: Peer,
    /** 那台电脑在设备列表里的名字（cca 给的；没给时是配对时的名字） */
    val name: String,
    val cost: AccountCost,
)

/** 「折合金额」那一页推进去的（AppState.costPath 里除了账号还有它）：会话用量页 */
enum class CostPage { Sessions }

/**
 * 会话用量页的一组（iPhone 的 CostSessionGroup、Mac App 的 CostSessionGroup）：一种工具的会话（Claude、ChatGPT、Antigravity 各一组），
 * 各台电脑放上来的放在一起，最后使用的在前
 */
data class CostSessionGroup(val tool: String, val items: List<CostSessionItem>)

/** 一个会话、它在哪台电脑上、用的账号（这个配对里编号对得上的那个；认不出是哪个账号的、电脑上的账号太多没放上来的是 null） */
data class CostSessionItem(
    val peer: Peer,
    val session: HostSession,
    val account: AccountStatus?,
    /** Codex 的自动审查用的模型（那台电脑的 cost_review 给的）：展开以后的说明里估算的说法和新模型分开 */
    val review: String? = null,
) {
    val id: String get() = peer.pid + ":" + session.index
}

/** 一组：一个工具的账号（Mac App 的 AccountGroup：Claude、ChatGPT、Antigravity 各一组） */
data class HostedGroup(val tool: String, val rows: List<HostedAccount>)

/** 各台电脑放上来的账号：照配对的先后、各台电脑给的先后（取消了配对、不让看的电脑没有） */
fun AppState.hostedAccounts(): List<HostedAccount> =
    peers.flatMap { p ->
        val l = listing(p)
        val st = l?.status
        if (l == null || l.gone || st == null || st.off) emptyList() else st.accounts.map { HostedAccount(p, st, it) }
    }

/** 各台电脑放上来的那一份（照配对的先后；取消了配对、不让看的电脑没有） */
fun AppState.hostStatuses(): List<Pair<Peer, HostStatus>> =
    peers.mapNotNull { p ->
        val l = listing(p)
        val st = l?.status
        if (l == null || l.gone || st == null || st.off) null else p to st
    }

/** 折合金额页实际看的（Mac App 的 costScopeShown）：选的那台设备这次没列出来时是所有设备 */
fun AppState.costScopeShown(devices: List<CostDeviceEntry>): CostScope {
    val k = costScope.key ?: return CostScope.All
    return if (devices.any { it.key == k }) costScope else CostScope.All
}

/** 账号页实际看的（Mac App 的 costScopeShown(for:)）：选的那台设备没用过这个账号时是所有设备 */
fun AppState.costScopeShownFor(c: AccountCost?): CostScope {
    val k = costScope.key ?: return CostScope.All
    return if (c?.used(k) == true) costScope else CostScope.All
}

/** 账号页上画的那一份：看所有设备时是整个账号，看一台设备时是那一台的（只有它用过这个账号时就是整个账号） */
fun AppState.costShown(c: AccountCost?): AccountCost? = c?.let { it.scoped(costScopeShownFor(it).key) ?: it }

/** 用量统计、折合金额页列哪些账号、怎么分组（纯函数，iPhone 的 Pages） */
object Pages {
    /**
     * 几台电脑上的同一个账号只留一份（会话说明里的账号摘要 aid 一样：同一个 Team 里的电脑算的；没有摘要的认不出，照留）：
     * 留 better 认为更好的那份（一样好时留放上来得晚的），位置照头一次出现的
     */
    fun distinct(all: List<HostedAccount>, better: (HostedAccount) -> Boolean = { true }): List<HostedAccount> {
        val out = ArrayList<HostedAccount>()
        val at = HashMap<String, Int>()
        for (r in all) {
            if (r.account.aid.isEmpty()) {
                out.add(r)
                continue
            }
            val key = r.account.tool + Char(0) + r.account.aid
            val i = at[key]
            if (i == null) {
                at[key] = out.size
                out.add(r)
                continue
            }
            val old = out[i]
            val a = better(r)
            val b = better(old)
            val keep = if (a != b) (if (a) r else old) else (if (r.host.putAt > old.host.putAt) r else old)
            out[i] = keep.copy(shared = true)
        }
        return out
    }

    /** 按工具分组：Claude、ChatGPT、Antigravity 的先后（cca 的 TOOLS），认不出的新工具照出现的先后排在后面；没有账号的组不列 */
    fun groups(rows: List<HostedAccount>): List<HostedGroup> {
        val tools = AccountShelf.knownTools.filter { t -> rows.any { it.account.tool == t } }.toMutableList()
        for (r in rows) if (r.account.tool !in tools) tools.add(r.account.tool)
        return tools.map { t -> HostedGroup(t, rows.filter { it.account.tool == t }) }
    }

    /** 用量统计页的账号：官方账号（第三方 API 没有订阅的额度），Antigravity 的也在（每组额度一行：statsLines） */
    fun statsRows(all: List<HostedAccount>): List<HostedAccount> =
        distinct(all.filter { !it.account.isAPI }) { it.account.weeks != null || it.account.weeksGroups != null }

    /** 一个账号在用量统计页上的几行：Antigravity 有按组记的每周用量时每组一行，别的一个账号一行 */
    fun statsLines(r: HostedAccount): List<StatsLine> {
        val groups = r.account.weeksGroups
        if (groups.isNullOrEmpty()) return listOf(StatsLine(r, null))
        return groups.map { StatsLine(r, it) }
    }

    /** 折合金额页的账号：官方账号，那台电脑上的 cca 开着折合金额（放上来了折合金额那几样，或者账号太多没带） */
    fun costRows(all: List<HostedAccount>): List<HostedAccount> =
        distinct(all.filter { !it.account.isAPI && (it.host.cost != null || it.host.costLeftOut) }) { it.account.cost != null }

    /**
     * 折合金额页的设备菜单（Mac App 的 cost_total.devices）：列出来的账号用过的设备（cca 给的编号一样的算一台），加上放了「无法识别账号」的
     * 那几台电脑；按近 30 天的金额从多到少，一样多按名字。以前的 cca 没给编号的设备不列（认不出是哪一台）
     */
    fun costDevices(rows: List<HostedAccount>, hosts: List<Pair<Peer, HostStatus>>): List<CostDeviceEntry> {
        val order = ArrayList<String>()
        val name = HashMap<String, String>()
        val computer = HashMap<String, String>()
        val days = HashMap<String, Long>()
        val fresh = HashSet<String>()
        fun add(key: String, n: String) {
            if (key.isEmpty() || name.containsKey(key)) return
            order.add(key)
            name[key] = n
        }
        for (r in rows) {
            for (d in r.account.cost?.devices ?: emptyList()) {
                if (d.key.isEmpty()) continue
                add(d.key, d.name)
                days[d.key] = (days[d.key] ?: 0L) + d.days
                if (d.me) computer[d.key] = r.peer.name
                if (!d.stale || d.me) fresh.add(d.key)
            }
        }
        for ((p, st) in hosts) {
            val c = st.cost ?: continue
            if (c.me.isEmpty()) continue
            if (c.orphan != null) {
                add(c.me, Texts.nonEmpty(c.orphanName) ?: p.name)
                fresh.add(c.me)
            }
            if (name.containsKey(c.me)) computer[c.me] = p.name
        }
        return order.mapIndexed { i, k -> i to CostDeviceEntry(k, name[k] ?: "", computer[k], k !in fresh, days[k] ?: 0L) }
            .sortedWith { (ia, a), (ib, b) ->
                when {
                    a.days != b.days -> b.days.compareTo(a.days)
                    a.name != b.name -> a.name.compareTo(b.name)
                    else -> ia.compareTo(ib)
                }
            }
            .map { it.second }
    }

    /** 看一台设备时列哪些账号（Mac App 的 CostChart.listed）：那台设备用过的；看所有设备时都列 */
    fun costListed(rows: List<HostedAccount>, scope: CostScope): List<HostedAccount> {
        val k = scope.key ?: return rows
        return rows.filter { it.account.cost?.used(k) == true }
    }

    /**
     * 「无法识别账号」那一组（Mac App 的 CostChart.orphan）：各台电脑放上来的它自己认不出账号的用量，一台电脑一行；看一台设备时只有
     * 那台电脑的（别的设备的这种用量电脑没有：只在它自己那里）
     */
    fun costOrphans(hosts: List<Pair<Peer, HostStatus>>, scope: CostScope): List<CostOrphan> =
        hosts.mapNotNull { (p, st) ->
            val c = st.cost ?: return@mapNotNull null
            val o = c.orphan ?: return@mapNotNull null
            val k = scope.key
            if (k != null && c.me != k) null else CostOrphan(p, Texts.nonEmpty(c.orphanName) ?: p.name, o)
        }

    /** 会话用量页的结果：按工具分的组、太长没放上来会话的电脑 */
    data class CostSessions(val groups: List<CostSessionGroup>, val leftOut: List<Peer>)

    /**
     * 会话用量页（各台电脑放上来的 cost.sessions）：按工具分组（Claude、ChatGPT、Antigravity 的先后，认不出的新工具照出现的先后排在后面；
     * 没有会话的工具不列），各台电脑的放在一起、最后使用的在前（一样新的照配对的先后、电脑排好的先后）。会话只在那台电脑上，不跟着折合金额页
     * 选的设备走（Mac App 的会话用量页也不跟）。leftOut：太长、没放上来会话的电脑
     */
    fun costSessions(hosts: List<Pair<Peer, HostStatus>>): CostSessions {
        val items = ArrayList<CostSessionItem>()
        val leftOut = ArrayList<Peer>()
        for ((p, st) in hosts) {
            val c = st.cost ?: continue
            if (c.sessionsLeftOut) leftOut.add(p)
            for (s in c.sessions) {
                items.add(CostSessionItem(p, s, s.account?.let { id -> st.accounts.firstOrNull { it.id == id } }, st.costReview?.model))
            }
        }
        val sorted = items.withIndex().sortedWith { a, b ->
            if (a.value.session.lastEpoch != b.value.session.lastEpoch) b.value.session.lastEpoch.compareTo(a.value.session.lastEpoch) else a.index.compareTo(b.index)
        }.map { it.value }
        val tools = AccountShelf.knownTools.filter { t -> sorted.any { it.session.tool == t } }.toMutableList()
        for (x in sorted) if (x.session.tool !in tools) tools.add(x.session.tool)
        return CostSessions(tools.map { t -> CostSessionGroup(t, sorted.filter { it.session.tool == t }) }, leftOut)
    }

    /** 列出来的账号里有几台电脑：两台以上时每一行写上是哪台电脑的（几台电脑上都有的那几个不写） */
    fun machines(rows: List<HostedAccount>): Int = rows.map { it.peer.pid }.toSet().size
}
