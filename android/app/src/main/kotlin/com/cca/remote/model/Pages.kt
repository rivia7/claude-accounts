package com.cca.remote.model

import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.GroupWeeks
import com.cca.remote.kit.HostCost
import com.cca.remote.kit.HostReview
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostSession
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Peer
import com.cca.remote.kit.UsageWeeks
import com.cca.remote.kit.reviewerBlocks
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

/** 「无法识别账号」那一组的一行：一台电脑自己认不出是哪个账号的用量（cca 3.8.0 起放上来的 orphan），不算进合计 */
data class CostOrphan(
    val peer: Peer,
    /** 那台电脑在设备列表里的名字（cca 给的；没给时是配对时的名字） */
    val name: String,
    val cost: AccountCost,
)

/**
 * 「不在列表里的账号」的一份（Pages.removedShares 去好了重的）：一台电脑（peer）放上来的一种工具里一个账号（或者它并成的一项）在一台设备
 * （key）上的用量
 */
data class RemovedShare(
    val peer: Peer,
    val tool: String,
    /** 是哪一项：账号摘要；并成的一项是「#」加它在那台电脑的 removed 里排第几（算几个账号时同一项只算一次） */
    val entry: String,
    /** 这一项是几个账号 */
    val accounts: Long,
    /** 设备的编号、名字（设备菜单里列它） */
    val key: String,
    val name: String,
    val stale: Boolean,
    /** 是那台电脑自己的那一份（不是经 Team 同步来的别的设备的） */
    val own: Boolean,
    val cost: AccountCost,
)

/**
 * 一组最后的「不在列表里的账号」那一行（Mac App 的 CostRemovedRow）：一台电脑上一种工具不在账号表里、cca 管过的账号（删掉的、Team 不再
 * 分配而移出的；3.9.8～3.9.12 的 cca 还含不经 cca 登录的）的用量（cca 3.9.8 起放上来的 removed：它自己的，3.9.11 起还有以前经 Team 同步过的
 * 在别的设备上的），几个账号并成一行（Pages.costRemoved）
 */
data class CostRemoved(
    val peer: Peer,
    val tool: String,
    /** 几个账号 */
    val accounts: Long,
    val cost: AccountCost,
) {
    val id: String get() = peer.pid + ":" + tool
}

/** 「折合金额」那一页推进去的（AppState.costPath 里除了账号还有它）：「会话与评审」页 */
enum class CostPage { Sessions }

/**
 * 「会话与评审」页看哪一样（iPhone 的 SessionsMode、Mac App 的 SessionsView；AppState.sessionsMode 记着，默认用量）：每个会话在做什么、折合多少，还是并行
 * 评审评过哪些会话、各自请过谁
 */
enum class SessionsMode(val raw: String) {
    Usage("usage"),
    Map("map"),
    ;

    companion object {
        fun of(raw: String?): SessionsMode = entries.firstOrNull { it.raw == raw } ?: Usage
    }
}

/** 「账号风控」页看哪一样（iPhone 的 RiskMode、Mac App 的 RiskView；AppState.riskMode 记着，默认风险检测）：风险检测、触发 SafeGuard 的次数，还是 Claude 墓碑 */
enum class RiskMode(val raw: String) {
    Check("check"),
    Safeguard("safeguard"),
    Cemetery("cemetery"),
    ;

    companion object {
        fun of(raw: String?): RiskMode = entries.firstOrNull { it.raw == raw } ?: Check
    }
}

/**
 * 会话用量怎么排（Mac App 的 CostSessionOrder；AppState.costSessionOrder 记着，默认按时间）：按时间是各台电脑的 cost.sessions
 * （最后使用的在前），按金额是 cost.sessions_by_usd（近 14 天的会话里金额最多的在前，不只是最后使用的那些）
 */
enum class CostSessionOrder(val raw: String) {
    Time("time"),
    Usd("usd"),
    ;

    companion object {
        fun of(raw: String?): CostSessionOrder = entries.firstOrNull { it.raw == raw } ?: Time
    }
}

/**
 * 会话用量的一组（iPhone 的 CostSessionGroup、Mac App 的 CostSessionGroup）：一种工具的会话（Claude、ChatGPT、Antigravity 各一组），
 * 各台电脑放上来的放在一起，最后使用的在前（按金额时金额多的在前）
 */
data class CostSessionGroup(val tool: String, val items: List<CostSessionItem>)

/** 一个会话、它在哪台电脑上、用的账号（这个配对里编号对得上的那个；认不出是哪个账号的、电脑上的账号太多没放上来的是 null） */
data class CostSessionItem(
    val peer: Peer,
    val session: HostSession,
    val account: AccountStatus?,
    /** Codex 的自动审查用的模型（那台电脑的 cost_review 给的）：展开以后的说明里估算的说法和新模型分开 */
    val review: String? = null,
    /** 取自那台电脑按金额挑的那一份（cost.sessions_by_usd；session.index 是在那一份里第几个） */
    val byUSD: Boolean = false,
    /** 那台电脑给不给内容简介（4.1.0 以后的 cca）：不给的标题照旧写账号 */
    val titled: Boolean = false,
) {
    /**
     * 哪一行：能续接的照会话的编号（HostResume.id），列表刷新了、换了先后还是它，展开着的、开着的菜单不会变成别的会话的；没有编号的（只能看）
     * 照第几个
     */
    val id: String get() = peer.pid + (session.resume?.let { ":" + it.id } ?: ((if (byUSD) ":u" else ":") + session.index))
}

/** 「评审导图」里的一个会话、它在哪台电脑上（iPhone 的 ReviewedItem） */
data class ReviewedItem(val peer: Peer, val host: HostStatus, val review: HostReview) {
    /** 同 CostSessionItem.id */
    val id: String get() = peer.pid + ":r" + (review.resume?.id ?: review.index)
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
    fun distinct(all: List<HostedAccount>, better: (HostedAccount) -> Boolean = { true }): List<HostedAccount> =
        distinctRanked(all, rank = { if (better(it)) 1 else 0 }, newer = true)

    /** 放上来超过这么久没更新：那台电脑多半关机了、睡着了（没变的话它半小时放一次）。总览那台电脑下面说一句，挑留哪份时让给别的电脑 */
    const val staleAfter: Double = 2 * 3600.0

    /**
     * 总览列哪几份（iPhone 的 Pages.overview）：几台电脑放上来的同一个账号只列一次（distinct 的同一个认法），留下的是那台电脑最近更新过的
     * （staleAfter 以内：关了机、睡着的电脑放上来的旧状态让给别的）、正在那台电脑上用的、登录着的、有用量的、能请那台电脑检测模型的（Team 给的
     * 账号只在管理员设备上检测：成员的电脑放上来的那份没有「检测模型」），都一样时留配对在前的那台电脑的（不照放上来的先后：卡片不随各台电脑上传
     * 换来换去）。留下的照它那台电脑列（Overview），别的电脑下面只说另有几个；小组件照同样的挑
     */
    fun overview(all: List<HostedAccount>, now: Double): List<HostedAccount> =
        distinctRanked(all, rank = { r ->
            val a = r.account
            var rank = 0
            if (now - r.host.putAt <= staleAfter) rank += 16
            if (a.busy) rank += 8
            if (AccountMood.loginTrouble(a) == null) rank += 4
            if (a.usage != null) rank += 2
            if (a.fingerprintCan) rank += 1
            rank
        }, newer = false)

    /** distinct 的一般写法：留 rank 大的那份；一样大时 newer 是 true 留放上来得晚的，false 留先出现的那份（配对在前的电脑的） */
    fun distinctRanked(all: List<HostedAccount>, rank: (HostedAccount) -> Int, newer: Boolean): List<HostedAccount> {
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
            val a = rank(r)
            val b = rank(old)
            val keep = if (a != b) (if (a > b) r else old) else (if (newer && r.host.putAt > old.host.putAt) r else old)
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

    /**
     * 用量统计页的账号：官方账号（第三方 API 没有订阅的额度），Antigravity 的也在（每组额度一行：statsLines）。几台电脑上的同一个账号留有每周用量的、
     * 登录着的那份（没登录的只有同一个 Team 里别的设备同步过来的，从开始同步那天才有：记的周数少）
     */
    fun statsRows(all: List<HostedAccount>): List<HostedAccount> =
        distinctRanked(all.filter { !it.account.isAPI }, rank = { r ->
            val a = r.account
            if (a.weeks == null && a.weeksGroups == null) 0 else if (a.login == "logged_in") 2 else 1
        }, newer = true)

    /** 一个账号在用量统计页上的几行：Antigravity 有按组记的每周用量时每组一行，别的一个账号一行 */
    fun statsLines(r: HostedAccount): List<StatsLine> {
        val groups = r.account.weeksGroups
        if (groups.isNullOrEmpty()) return listOf(StatsLine(r, null))
        return groups.map { StatsLine(r, it) }
    }

    /**
     * 折合金额页的账号：那台电脑上的 cca 开着折合金额（放上来了折合金额那几样，或者账号太多没带）的官方账号，和有记录的第三方 API 账号
     * （4.0.12 以后的 cca 也算第三方 API 账号的；以前的不算，还没有记录的不列）。官方账号在前、第三方 API 账号在后（同 Mac App 的 costGroups）
     */
    fun costRows(all: List<HostedAccount>): List<HostedAccount> {
        val rows = distinct(all.filter { (it.host.cost != null || it.host.costLeftOut) && (!it.account.isAPI || it.account.cost != null) }) {
            it.account.cost != null
        }
        return rows.filter { !it.account.isAPI } + rows.filter { it.account.isAPI }
    }

    /**
     * 折合金额页的设备菜单（Mac App 的 cost_total.devices）：列出来的账号用过的设备（cca 给的编号一样的算一台），加上放了「无法识别账号」、
     * 「不在列表里的账号」的那几台电脑和「不在列表里的账号」用过的别的设备（removedShares 去好了重的）；按近 30 天的金额（「不在列表里的账号」
     * 的也算上）从多到少，一样多按名字。以前的 cca 没给编号的设备不列（认不出是哪一台）
     */
    fun costDevices(rows: List<HostedAccount>, hosts: List<Pair<Peer, HostStatus>>, removed: List<RemovedShare> = emptyList()): List<CostDeviceEntry> {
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
            if (c.orphan != null || c.removed.isNotEmpty()) {
                add(c.me, Texts.nonEmpty(c.orphanName) ?: p.name)
                fresh.add(c.me)
            }
            if (name.containsKey(c.me)) computer[c.me] = p.name
        }
        for (s in removed) {
            if (s.key.isEmpty()) continue
            add(s.key, s.name)
            days[s.key] = (days[s.key] ?: 0L) + s.cost.daysTotal
            if (!s.stale) fresh.add(s.key)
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

    /** 折合金额页的分组（Mac App 的 costGroups）：有列出来的账号、或者有「不在列表里的账号」那一行的工具，先后和 groups 一样 */
    fun costGroups(rows: List<HostedAccount>, removed: List<CostRemoved>): List<HostedGroup> {
        val tools = AccountShelf.knownTools.filter { t -> rows.any { it.account.tool == t } || removed.any { it.tool == t } }.toMutableList()
        for (t in rows.map { it.account.tool } + removed.map { it.tool }) if (t !in tools) tools.add(t)
        return tools.map { t -> HostedGroup(t, rows.filter { it.account.tool == t }) }
    }

    /**
     * 一台电脑经几个 Team 配对时放上来几份（一个配对一份）：这台电脑自己的那几样（认不出账号的用量、不在列表里的账号、认不出账号的会话、
     * 以前的 cca 给的近 30 天认不出账号的金额）每一份里都一样，一台电脑只认一份：照配对的先后取头一份有它的（HostCost.perMachine）
     */
    fun perMachine(hosts: List<Pair<Peer, HostStatus>>, has: (HostCost) -> Boolean): List<Pair<Peer, HostStatus>> =
        HostCost.perMachine(hosts, { it.second.cost }, has)

    /**
     * 「不在列表里的账号」的各份（去好了重的）：各台电脑放上来的不在它账号表里的账号，它自己的那一份（own）和以前经 Team 同步过的账号在
     * 别的设备上的那几份（宿主的 others，3.9.11 起）。去重：
     * - 一台电脑经几个 Team 配对时几份里的一样（经 Team 同步过的账号摘要照那个 Team 的盐算，3.9.13 起）：只认一份（perMachine）
     * - 已经在别的电脑列着的那个账号里的不再加（listedElsewhere：账号摘要一样、那一行的设备里有这一台）；别的设备的那几份是经 Team 同步来的，
     *   列着它的那一行没带按设备的（电脑上的账号太多）时当作已经在里面了（它自己的那一份照旧加：可能没同步上去过）
     * - 同一个账号在同一台设备上的只算一次（几台电脑都放了它：先认那台设备自己放的，再认先配对的电脑放的）
     * - 别的设备是配对着的电脑、它把这种工具不在列表里的账号并成了一项（认不出是哪几个）时，它的那一份当作在那一项里了
     *
     * all：各台电脑放上来的所有账号（去重以前的）
     */
    fun removedShares(paired: List<Pair<Peer, HostStatus>>, all: List<HostedAccount>): List<RemovedShare> {
        val hosts = perMachine(paired) { it.removed.isNotEmpty() }
        val out = ArrayList<RemovedShare>()
        val seen = HashSet<String>()
        fun first(tool: String, aid: String, key: String): Boolean = aid.isEmpty() || key.isEmpty() || seen.add(tool + Char(0) + aid + Char(0) + key)
        for ((p, st) in hosts) {
            val c = st.cost ?: continue
            for ((i, r) in c.removed.withIndex()) {
                val cost = r.cost ?: continue
                if (listedElsewhere(r.tool, r.aid, c.me, all, unknown = false) || !first(r.tool, r.aid, c.me)) continue
                val entry = if (r.aid.isEmpty()) "#" + i else r.aid
                out.add(RemovedShare(p, r.tool, entry, r.accounts, c.me, Texts.nonEmpty(c.orphanName) ?: p.name, stale = false, own = true, cost = cost))
            }
        }
        for ((p, st) in hosts) {
            val c = st.cost ?: continue
            for (r in c.removed) {
                if (r.aid.isEmpty()) continue
                for (o in r.others) {
                    if (o.key == c.me) continue
                    val merged = hosts.any { (_, h) -> h.cost?.let { hc -> hc.me == o.key && hc.removed.any { it.tool == r.tool && it.aid.isEmpty() } } == true }
                    if (merged || listedElsewhere(r.tool, r.aid, o.key, all, unknown = true) || !first(r.tool, r.aid, o.key)) continue
                    out.add(RemovedShare(p, r.tool, r.aid, r.accounts, o.key, o.name, o.stale, own = false, cost = o.cost))
                }
            }
        }
        return out
    }

    /**
     * 各组最后的「不在列表里的账号」（Mac App 的 CostChart.removed）：各台电脑放上来的不在它账号表里的账号（去好了重的各份：removedShares），
     * 一台电脑一种工具一行（几份加在一起：AccountCost.combined）；看一台设备时只有那台设备上的（它自己放的，别的电脑放的它的那一份）
     */
    fun costRemoved(shares: List<RemovedShare>, hosts: List<Pair<Peer, HostStatus>>, scope: CostScope): List<CostRemoved> {
        val k = scope.key
        val shown = shares.filter { k == null || it.key == k }
        val out = ArrayList<CostRemoved>()
        for ((p, _) in hosts) {
            val mine = shown.filter { it.peer.pid == p.pid }
            val tools = mine.map { it.tool }.distinct()
            for (t in tools) {
                val parts = mine.filter { it.tool == t }
                val cost = AccountCost.combined(parts.map { it.cost }) ?: continue
                val entries = HashMap<String, Long>()
                for (s in parts) entries[s.entry] = s.accounts
                out.add(CostRemoved(p, t, entries.values.sum(), cost))
            }
        }
        return out
    }

    /**
     * 一个账号（工具、账号摘要）在一台设备（key）上的那一份已经在别的电脑列着的那个账号里了：账号摘要一样（同一个 Team 里的电脑算的）、
     * 那一行用过它的设备里有这一台（删掉以前同步上去过）。不经 cca 登录、没同步上去过的，那一行里没有这台，照加；那一行没带按设备的
     * （电脑上的账号太多）时认不出，照 unknown
     */
    fun listedElsewhere(tool: String, aid: String, key: String, all: List<HostedAccount>, unknown: Boolean): Boolean {
        if (aid.isEmpty() || key.isEmpty()) return false
        return all.any { h ->
            val c = h.account.cost
            if (h.account.tool != tool || h.account.aid != aid || c == null) false else if (c.devices.isEmpty()) unknown else c.devices.any { it.key == key }
        }
    }

    /**
     * 「无法识别账号」那一组（Mac App 的 CostChart.orphan）：各台电脑放上来的它自己认不出账号的用量，一台电脑一行（经几个 Team 配对的
     * 只认一份：perMachine），不算进合计；看一台设备时只有那台电脑的（别的设备的这种用量电脑没有：只在它自己那里）
     */
    fun costOrphans(hosts: List<Pair<Peer, HostStatus>>, scope: CostScope): List<CostOrphan> =
        perMachine(hosts) { it.orphan != null }.mapNotNull { (p, st) ->
            val c = st.cost ?: return@mapNotNull null
            val o = c.orphan ?: return@mapNotNull null
            val k = scope.key
            if (k != null && c.me != k) null else CostOrphan(p, Texts.nonEmpty(c.orphanName) ?: p.name, o)
        }

    /** 会话用量的结果：按工具分的组、太长没放上来会话的电脑、按金额时没放上来按金额挑的那一份的电脑 */
    data class CostSessions(val groups: List<CostSessionGroup>, val leftOut: List<Peer>, val partial: List<Peer> = emptyList())

    /**
     * 会话用量（各台电脑放上来的 cost.sessions，按金额时是 cost.sessions_by_usd）：按工具分组（Claude、ChatGPT、Antigravity 的先后，
     * 认不出的新工具照出现的先后排在后面；没有会话的工具不列），各台电脑的放在一起：按时间是最后使用的在前，按金额是金额多的在前（一样多的
     * 最后使用的在前）；再一样的照配对的先后、电脑排好的先后。会话只在那台电脑上，不跟着折合金额页选的设备走（Mac App 的会话用量页也不跟）。
     * leftOut：太长、没放上来会话的电脑；partial：按金额时没放上来按金额挑的那一份的电脑（以前的 cca、太长没放）：只排得了它最后使用的那几个。
     * 认不出账号的会话（account 是 null：认不出是谁的、不经 cca 登录的）一台电脑经几个 Team 配对时每一份里都有：只认一份（perMachine）
     */
    fun costSessions(hosts: List<Pair<Peer, HostStatus>>, order: CostSessionOrder = CostSessionOrder.Time): CostSessions {
        val usd = order == CostSessionOrder.Usd
        val items = ArrayList<CostSessionItem>()
        val leftOut = ArrayList<Peer>()
        val partial = ArrayList<Peer>()
        val list = { c: HostCost -> (if (usd) c.sessionsByUSD else null) ?: c.sessions }
        val own = perMachine(hosts) { c -> list(c).any { it.account == null } }.map { it.first.pid }.toSet()
        for ((p, st) in hosts) {
            val c = st.cost ?: continue
            if (c.sessionsLeftOut) leftOut.add(p)
            val byUSD = if (usd) c.sessionsByUSD else null
            if (usd && byUSD == null && c.sessions.isNotEmpty()) partial.add(p)
            // 有一个带着简介的就是给简介的 cca（没有标题的会话那一项是空的，单看一个分不出来）
            val titled = (c.sessions + c.sessionsByUSD.orEmpty()).any { it.topic != null || it.reviewOf != null }
            for (s in list(c)) {
                if (s.account == null && p.pid !in own) continue
                val account = s.account?.let { id -> st.accounts.firstOrNull { it.id == id } }
                items.add(CostSessionItem(p, s, account, st.costReview?.model, byUSD = byUSD != null, titled = titled))
            }
        }
        val sorted = items.withIndex().sortedWith { a, b ->
            val x = a.value.session
            val y = b.value.session
            when {
                usd && x.cents != y.cents -> y.cents.compareTo(x.cents)
                x.lastEpoch != y.lastEpoch -> y.lastEpoch.compareTo(x.lastEpoch)
                else -> a.index.compareTo(b.index)
            }
        }.map { it.value }
        val tools = AccountShelf.knownTools.filter { t -> sorted.any { it.session.tool == t } }.toMutableList()
        for (x in sorted) if (x.session.tool !in tools) tools.add(x.session.tool)
        return CostSessions(tools.map { t -> CostSessionGroup(t, sorted.filter { it.session.tool == t }.distinctBy { it.id }) }, leftOut, partial)
    }

    /** 评审导图的结果（iPhone 的 Pages.reviews）：评审过的会话、太长没放上来的电脑 */
    data class Reviews(val items: List<ReviewedItem>, val leftOut: List<Peer>)

    /**
     * 评审导图（各台电脑放上来的 reviews，每台最后评审的几个）：放在一起，最后评审的在前。leftOut：太长、没放上来的电脑。账号不在账号列表里了的
     * 会话，一台电脑经几个 Team 配对时每一份里都有：只留头一份（同一种工具、同一刻评完、同一个标题和目录的）
     */
    fun reviews(hosts: List<Pair<Peer, HostStatus>>): Reviews {
        val seen = HashSet<List<Any?>>()
        val items = ArrayList<ReviewedItem>()
        for ((p, st) in hosts) {
            for (r in st.reviews) {
                if (r.account == null && !seen.add(listOf(r.atEpoch, r.tool, r.name, r.topic, r.dir))) continue
                items.add(ReviewedItem(p, st, r))
            }
        }
        // sortedByDescending 是稳定的：同一刻的照原来的先后
        return Reviews(items.sortedByDescending { it.review.atEpoch }.distinctBy { it.id }, hosts.filter { it.second.reviewsLeftOut }.map { it.first })
    }

    /**
     * 有没有评审导图可看（Mac App 的 reviewsAvailable）：电脑上的 cca 有并行评审（给了请的是哪个账号，开没开都算；三种工具的会话各一份的也算），
     * 或者有评审过的会话
     */
    fun reviewsOffered(hosts: List<Pair<Peer, HostStatus>>): Boolean =
        hosts.any { (_, st) -> st.reviewerBlocks.isNotEmpty() || st.reviews.isNotEmpty() || st.reviewsLeftOut }

    /** 选了由谁评审（哪种工具的会话都算），或者有评审过的会话：看不了折合金额时也给「会话与评审」的入口 */
    fun reviewsInUse(hosts: List<Pair<Peer, HostStatus>>): Boolean = hosts.any { (_, st) -> st.reviewerOn || st.reviews.isNotEmpty() }

    /** 评审导图顶上列哪几台电脑（现在请谁评审）：给了请的是谁的；一台电脑经几个 Team 配对时只列一次，留看得到的评审账号最多的那一份 */
    fun reviewerHosts(hosts: List<Pair<Peer, HostStatus>>): List<Pair<Peer, HostStatus>> {
        fun seen(st: HostStatus): Int = st.reviewerBlocks.count { it.reviewer.accountID != null }
        val out = ArrayList<Pair<Peer, HostStatus>>()
        for (h in hosts) {
            if (h.second.reviewerBlocks.isEmpty()) continue
            val i = out.indexOfFirst { it.first.fp == h.first.fp }
            if (i < 0) out.add(h) else if (seen(h.second) > seen(out[i].second)) out[i] = h
        }
        return out
    }

    /**
     * 会话用量给不给「按金额」：有电脑放上来了按金额挑的那一份（太长没放的也算：那几台只排得了最后使用的，页面说一声）。
     * 都是以前的 cca 时不给、按时间排（Mac App 遇到以前的 cca 也不给）
     */
    fun costSessionsOfferUSD(hosts: List<Pair<Peer, HostStatus>>): Boolean =
        hosts.any { (_, st) -> st.cost?.let { it.sessionsByUSD != null || it.sessionsByUSDLeftOut } == true }

    /** 列出来的账号里有几台电脑：两台以上时每一行写上是哪台电脑的（几台电脑上都有的那几个不写） */
    fun machines(rows: List<HostedAccount>): Int = rows.map { it.peer.pid }.toSet().size
}

/** 选了由谁评审：哪种工具的会话都算（旧版的 cca 只有 Claude Code 的那一份，选了就开着；iPhone 的 HostStatus.reviewerOn） */
val HostStatus.reviewerOn: Boolean get() = reviewerBlocks.any { it.reviewer != HostReviewer.Off }

/** 几个账号要留意（高风险、疑似封号、已封号、在关联度过高的一组里；iPhone 的 HostStatus.riskHigh） */
val HostStatus.riskHigh: Int get() = accounts.count { !it.isAPI && it.risk?.needsWarning == true }

/** 触发了 SafeGuard、正建议停一停的有几个账号（iPhone 的 HostStatus.safeguardPaused） */
fun HostStatus.safeguardPaused(now: Double): Int = accounts.count { it.safeguard?.pausedUntil(now) != null }
