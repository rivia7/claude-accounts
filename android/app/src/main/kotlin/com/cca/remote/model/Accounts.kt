package com.cca.remote.model

import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostBrowserPlan
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.UseFirst
import com.cca.remote.ui.Texts
import com.cca.remote.ui.riskBadgeText

/** 总览推进去的一个账号（iPhone 的 AccountRef）：哪台电脑（配对编号）上的哪个账号（这个配对里认这个账号的编号，AccountStatus.id） */
data class AccountRef(val pid: String, val id: String)

/** Team 的身份牌画哪一档（Mac App 的 TeamEntry.liveTier）：到期了的按免费版 */
val HostBrowserPlan.liveTier: String get() = if (expired) "entry" else tier

/**
 * 挡住一个账号的问题（iPhone 的 AccountTrouble：Mac App 的 Employee.Mood 里放上来的状态看得出的那几个；端口池的实况——端口连不上、
 * 节点选错了——那台电脑的界面 App 开着时才放上来）
 */
sealed interface AccountTrouble {
    data object LoggedOut : AccountTrouble

    data object WrongAccount : AccountTrouble

    data object Expired : AccountTrouble

    /** 端口池里这个账号的端口连不上（Mac App 的 unwell(.portClosed)，红） */
    data object PortClosed : AccountTrouble

    /** 路由器给这个账号选错了节点（Mac App 的 unwell(.wrongNode)：同步一下路由器就好，橙） */
    data object WrongNode : AccountTrouble

    /** 出口有问题（最近一次出口检测：不可用的地区、拿不到出口 IP、端口无法连接、接口无法连接；Mac App 的 unwell(.exit)） */
    data class Exit(val result: String, val region: String?) : AccountTrouble

    /** 5 小时或本周的额度用完了：until 是用完的窗口里最晚重置的时间 */
    data class UsedUp(val until: Double?) : AccountTrouble

    /** 要人动手的（额度用完只是等） */
    val needsAttention: Boolean get() = this !is UsedUp
}

/** 头条之外还值得提一句的（卡片右上角的小标记，Mac App 的 Employee.Flag），照 Diagnosis 的先后 */
enum class AccountFlag {
    /** 额度快用完了（≥90%） */
    NearLimit,

    /** 那台电脑上没装桌面 App */
    NoApp,
    LowPurity,
    Leak,

    /** 从没检测过出口 */
    NeverChecked,
    ;

    /** 橙色的（要注意），其余只是提示 */
    val warns: Boolean get() = this == NearLimit || this == LowPurity || this == Leak
}

/**
 * 一个账号现在怎么样（iPhone 的 AccountMood），照 Mac App 的总览（Employee、Diagnosis.all，先后也照它）：登录的问题（没登录、登错号、
 * 登录失效）挡住别的一切；不然端口连不上、节点选错了、出口有问题、额度用完是问题（在用时头条总是在用，问题跟在后面；没在用时是那个问题，
 * 没有问题是空闲），快用完、没装桌面 App、纯净度偏低、可能泄露、没检测过出口是小标记，套餐过时只在账号页那句话里说；建议先用（本周额度
 * 快重置了、还剩不少）只在没有挡路的问题（端口、出口、额度、风控、触发了 SafeGuard 正建议停一停、纯净度、泄露；套餐过时、没装 App、没检测过不挡）、
 * 5 小时的额度也不紧的时候
 */
data class AccountMood(
    val busy: Boolean,
    val trouble: AccountTrouble?,
    /** 照 Diagnosis 的先后（要紧的在前） */
    val flags: List<AccountFlag>,
    /** Claude Code 登录时记下的套餐过时了：记下的那个（不改头条、不加小标记） */
    val outdatedPlan: String?,
    val useFirst: UseFirst?,
    /**
     * 总览里放的上次模型检测的结论（卡片上用量下面、紧凑的一行里状态下面；iPhone 的 AccountMood.checked）：比出了结论的系列（正常、疑似降智、
     * 和要的不一样）。没比出来的（账号用不了这个模型、额度用完了、没登录、判断不了、没检测成）是检测那一刻的事，只在账号页里说；
     * 登录有问题（没登录、登错号、登录失效）时不放：那时只说登录的事
     */
    val checked: List<AccountFingerprint.Model> = emptyList(),
    /** 总览与桌面小组件上的风控高危警示（仅高风险 ≥ 70、封禁、疑似封禁或处于 ≥ 70% 高危关联簇的官方账号展示；低中风险为 null） */
    val riskGlance: String? = null,
    /** 触发了 SafeGuard，建议停到什么时候（iPhone 的 AccountMood.safeguardUntil）：没有、过了的是 null；登录有问题时也不说 */
    val safeguardUntil: Double? = null,
) {
    val nearLimit: Boolean get() = AccountFlag.NearLimit in flags

    companion object {
        /** 登录的问题（没登录、登错号、登录失效）：有的话挡住别的一切。总览挑几台电脑上的同一个账号留哪份时也看它（Pages.overview） */
        fun loginTrouble(a: AccountStatus): AccountTrouble? =
            when {
                a.login == "logged_out" -> AccountTrouble.LoggedOut
                a.login == "email_mismatch" -> AccountTrouble.WrongAccount
                a.usage?.errorCode == "auth" -> AccountTrouble.Expired
                else -> null
            }

        operator fun invoke(a: AccountStatus, now: Double): AccountMood {
            val login = loginTrouble(a)
            if (login != null) {
                val bannedGlance = if (!a.isAPI && a.risk?.banned == true) (Texts.nonEmpty(a.risk?.glance) ?: "已封号") else null
                return AccountMood(a.busy, login, emptyList(), null, null, riskGlance = bannedGlance)
            }
            var trouble: AccountTrouble? = null
            val flags = ArrayList<AccountFlag>()
            // 端口池的实况（那台电脑的界面 App 查的）排在出口检测前面（Mac App 的 Diagnosis 一样）
            if (a.port == "closed") trouble = AccountTrouble.PortClosed else if (a.port == "drift") trouble = AccountTrouble.WrongNode
            // 出口检测只看算数的那一份（现在的节点测的、没过时：Mac App 一样）
            val net = a.net?.current
            if (trouble == null && net != null && net.exitBad) trouble = AccountTrouble.Exit(net.result, net.region)
            val b = a.blocking(now)
            if (b != null) {
                trouble = trouble ?: AccountTrouble.UsedUp(b.resetsEpoch)
            } else if (a.nearLimit(now)) {
                flags.add(AccountFlag.NearLimit)
            }
            val outdated = a.usage?.outdatedLoginPlan
            if (!a.isAPI && a.whyApp == "app_missing") flags.add(AccountFlag.NoApp)
            if (net != null) {
                if (net.result == "low_purity") flags.add(AccountFlag.LowPurity)
                if (net.hasLeak) flags.add(AccountFlag.Leak)
            }
            if (a.net?.checked == false) flags.add(AccountFlag.NeverChecked)
            val blocked = trouble != null || flags.any { it == AccountFlag.NearLimit || it == AccountFlag.LowPurity || it == AccountFlag.Leak }
            val riskWarn = !a.isAPI && a.risk?.needsWarning == true
            val riskGlance = if (riskWarn) (Texts.nonEmpty(a.risk?.glance) ?: a.risk?.let { Texts.riskBadgeText(it) }) else null
            val paused = a.safeguard?.pausedUntil(now)
            val f = a.usage?.useFirst?.takeIf { it.isActive(now) }
            val checked = a.fingerprint?.models?.filter { it.compared } ?: emptyList()
            val first = if (!blocked && !riskWarn && paused == null && !a.fiveHourPressed(now)) f else null
            return AccountMood(a.busy, trouble, flags, outdated, first, checked, riskGlance, paused)
        }
    }
}

/** 点名（总览页顶上那一行，Mac App 的 OfficeCensus）：几个账号，几个在用、几个空闲、几个额度用完…… */
data class AccountCensus(
    val total: Int = 0,
    val working: Int = 0,
    val idle: Int = 0,
    val resting: Int = 0,
    val absent: Int = 0,
    val wrongPerson: Int = 0,
    val expired: Int = 0,
    val unwell: Int = 0,
    /** 在用、同时有要用户动手的问题的（算在「在用」里，不算进上面几样） */
    val workingTroubled: Int = 0,
) {
    companion object {
        operator fun invoke(all: List<AccountStatus>, now: Double): AccountCensus {
            var working = 0
            var idle = 0
            var resting = 0
            var absent = 0
            var wrongPerson = 0
            var expired = 0
            var unwell = 0
            var workingTroubled = 0
            for (a in all) {
                val m = AccountMood(a, now)
                if (m.busy) {
                    working += 1
                    if (m.trouble?.needsAttention == true) workingTroubled += 1
                    continue
                }
                when (m.trouble) {
                    null -> idle += 1
                    is AccountTrouble.UsedUp -> resting += 1
                    AccountTrouble.LoggedOut -> absent += 1
                    AccountTrouble.WrongAccount -> wrongPerson += 1
                    AccountTrouble.Expired -> expired += 1
                    AccountTrouble.PortClosed, AccountTrouble.WrongNode, is AccountTrouble.Exit -> unwell += 1
                }
            }
            return AccountCensus(all.size, working, idle, resting, absent, wrongPerson, expired, unwell, workingTroubled)
        }
    }
}

/** 总览怎么排（Mac App 的 OfficeLayout）：卡片（每个账号一张，带插画；默认）、紧凑（每个账号一行）。值和 Mac、iPhone 的一样（记在设置里） */
enum class AccountLayout(val raw: String) {
    Cards("cards"),
    Compact("compact"),
    ;

    companion object {
        fun of(raw: String?): AccountLayout = entries.firstOrNull { it.raw == raw } ?: Cards
    }
}

/**
 * 总览上面的工具切换和按套餐筛（iPhone 的 AccountShelf，照 Mac App 侧栏、菜单栏面板的工具切换和 Team 筛选）：只看一个工具的账号，
 * 可以只看一种套餐。只管显示；选的记在 AppState（accountTool、accountPlan、accountTeam）。记着的工具、套餐已经没有账号了时照默认的看，
 * 记着的不改（账号回来了还是它）
 */
class AccountShelf(all: List<AccountStatus>, tool: String, plan: String, team: TeamPick = TeamPick.All) {
    /**
     * 按 Team 筛的一项（Mac App 的 TeamFilter）：全部账号、某个 Team 给的（照名字认：几台电脑上的同一个 Team 名字一样）、
     * 不在 Team 里的（这台设备自己的账号、第三方 API 的）
     */
    sealed interface TeamPick {
        data object All : TeamPick

        data class Team(val name: String) : TeamPick

        data object Outside : TeamPick

        /** 记在设置里的写法（和 iPhone、Mac App 的 TeamFilter.stored 一个样子，只是 Team 照名字记） */
        val stored: String
            get() = when (this) {
                All -> ""
                is Team -> "team:$name"
                Outside -> "outside"
            }

        fun includes(a: AccountStatus): Boolean =
            when (this) {
                All -> true
                is Team -> a.team == name
                Outside -> a.team == null
            }

        companion object {
            fun of(stored: String?): TeamPick {
                val s = stored ?: ""
                return when {
                    s == "outside" -> Outside
                    s.startsWith("team:") && s.length > 5 -> Team(s.substring(5))
                    else -> All
                }
            }
        }
    }

    /** 筛的一个胶囊：套餐照 cca 给的原名（Pro、Max、Plus、Ultra……），档位是前面的小徽记 */
    data class PlanChip(val plan: String, val tier: String)

    /** 按 Team 筛的几项（「全部账号」之外的）：账号里有的 Team（照出现的先后）和「不在 Team 里的」；分不出两组时是空的（没得筛，不放） */
    val teamPicks: List<TeamPick>

    /** 只看的：记着的那一项还在 teamPicks 里时是它，不然是全部（记着的不改：那个 Team 的账号回来了还是它） */
    val team: TeamPick

    /** 有账号的工具（筛着 Team 时只算这个 Team 的）：Claude、ChatGPT（codex）、Antigravity 的先后，认不出的新工具照出现的先后排在后面 */
    val tools: List<String>

    /** 现在看的工具：记着的那个还有账号就是它，不然是头一个 */
    val tool: String

    /** 只看的套餐（空的是全部）：这个工具的账号里有它、又不止一种套餐时才筛，不然算全部。换到没有这个套餐的工具时看全部，换回来还筛着 */
    val plan: String

    /** 这个工具的账号（各台电脑的接在一起，不管套餐）：各个套餐后面的个数照它数 */
    val ofTool: List<AccountStatus>

    /** 筛的胶囊（「全部」之外的）：这个工具的账号里有的套餐；只有一种套餐时是空的（没得筛，不放） */
    val planChips: List<PlanChip>

    init {
        val names = ArrayList<String>()
        for (a in all) a.team?.let { if (it !in names) names.add(it) }
        val picks: List<TeamPick> = names.map { TeamPick.Team(it) } + (if (all.any { it.team == null }) listOf(TeamPick.Outside) else emptyList())
        teamPicks = if (picks.size > 1) picks else emptyList()
        this.team = if (team in teamPicks) team else TeamPick.All
        val inTeam = all.filter { this.team.includes(it) }
        val tools = knownTools.filter { t -> inTeam.any { it.tool == t } }.toMutableList()
        for (a in inTeam) if (a.tool.isNotEmpty() && a.tool !in tools) tools.add(a.tool)
        this.tools = tools
        this.tool = if (tool in tools) tool else tools.firstOrNull() ?: ""
        ofTool = inTeam.filter { it.tool == this.tool }
        val chips = plans(ofTool)
        planChips = if (chips.size > 1) chips else emptyList()
        this.plan = if (planChips.any { it.plan == plan }) plan else ""
    }

    /** 列出来的：这个工具、这个套餐的账号（页头的点名照它数） */
    val shown: List<AccountStatus> get() = ofTool.filter { matches(it) }

    fun matches(a: AccountStatus): Boolean = team.includes(a) && a.tool == tool && (plan.isEmpty() || a.plan == plan)

    /** 这个工具里这个套餐有几个账号（空的是这个工具的全部） */
    fun count(p: String): Int = if (p.isEmpty()) ofTool.size else ofTool.count { it.plan == p }

    /** 一台电脑上要列的：这个工具、这个套餐的；官方账号在前、第三方 API 在后（和 Mac App 侧栏一样），各自照那台电脑给的先后 */
    fun rows(accounts: List<AccountStatus>): List<AccountStatus> {
        val mine = accounts.filter { matches(it) }
        return mine.filter { !it.isAPI } + mine.filter { it.isAPI }
    }

    companion object {
        /** 认得的工具（照 cca 的 TOOLS：claude、codex、agy）和档位（cca 的 plan_tier，一档比一档高：只用来给套餐排先后、画小徽记，界面上不写） */
        val knownTools = listOf("claude", "codex", "agy")
        val knownTiers = listOf("entry", "standard", "advanced", "premium")

        /**
         * 这些账号里有的套餐：档位从低到高，同一档照名字（Pro 100、Pro 200 按数字排），认不出档位的排在最后。
         * 几台电脑上的 cca 给同一个套餐的档位不一样（版本不同）时用认得的那个
         */
        fun plans(accounts: List<AccountStatus>): List<PlanChip> {
            val tiers = LinkedHashMap<String, String>()
            for (a in accounts) if (a.plan.isNotEmpty() && (tiers[a.plan] ?: "") !in knownTiers) tiers[a.plan] = a.tier
            fun rank(t: String): Int = knownTiers.indexOf(t).let { if (it < 0) knownTiers.size else it }
            return tiers.map { PlanChip(it.key, it.value) }.sortedWith { x, y ->
                if (rank(x.tier) != rank(y.tier)) rank(x.tier).compareTo(rank(y.tier)) else standardCompare(x.plan, y.plan)
            }
        }
    }
}

/** 这台电脑上用这个账号的会话（会话的说明里的账号摘要对得上；那台电脑没给摘要时照工具和名字认） */
fun PeerListing.sessionsOf(a: AccountStatus): List<RemoteSession> =
    sessions.filter { s ->
        if (a.aid.isNotEmpty() && s.info.aid.isNotEmpty()) s.info.aid == a.aid else s.info.tool == a.tool && s.info.name == a.name && a.name.isNotEmpty()
    }

/**
 * 照 Finder 的排法比两个名字（Swift 的 localizedStandardCompare）：不分大小写，连着的数字照数值比（Pro 100 在 Pro 200 前面、
 * Max 5x 在 Max 20x 前面）；数值一样时位数少的在前，都一样再照原样比
 */
fun standardCompare(a: String, b: String): Int {
    var i = 0
    var j = 0
    while (i < a.length && j < b.length) {
        val x = a[i]
        val y = b[j]
        if (x.isDigit() && y.isDigit()) {
            var ei = i
            while (ei < a.length && a[ei].isDigit()) ei++
            var ej = j
            while (ej < b.length && b[ej].isDigit()) ej++
            val nx = a.substring(i, ei).trimStart('0')
            val ny = b.substring(j, ej).trimStart('0')
            if (nx.length != ny.length) return nx.length.compareTo(ny.length)
            val c = nx.compareTo(ny)
            if (c != 0) return c
            if (ei - i != ej - j) return (ei - i).compareTo(ej - j)
            i = ei
            j = ej
            continue
        }
        val c = x.lowercaseChar().compareTo(y.lowercaseChar())
        if (c != 0) return c
        i++
        j++
    }
    val rest = (a.length - i).compareTo(b.length - j)
    return if (rest != 0) rest else a.compareTo(b)
}
