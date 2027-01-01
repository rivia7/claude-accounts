package com.cca.remote.model

import com.cca.remote.BuildConfig
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.BoardEntry
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.FramePacer
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostSchedule
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.Json
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchProjects
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleChange
import com.cca.remote.kit.SchedulePreset
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ScheduleRun
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.ServerPaths
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SessionOrder
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SwarmReply
import com.cca.remote.kit.SwarmRoute
import com.cca.remote.kit.SwarmRouteChange
import com.cca.remote.kit.nowEpoch
import com.cca.remote.ui.Texts
import com.cca.remote.ui.aliasTeamsMessage
import com.cca.remote.ui.launchFailure
import com.cca.remote.ui.launchUnreached
import com.cca.remote.ui.manageDone
import com.cca.remote.ui.manageFailure
import com.cca.remote.ui.managePending
import com.cca.remote.ui.manageUnreached
import com.cca.remote.ui.manageWhat
import com.cca.remote.ui.projectsFailure
import com.cca.remote.ui.projectsUnreached
import com.cca.remote.ui.relayDelays
import com.cca.remote.ui.resumeFailure
import com.cca.remote.ui.resumeUnreached
import com.cca.remote.ui.scheduleFailure
import com.cca.remote.ui.scheduleNotSaved
import com.cca.remote.ui.schedulePicksPending
import com.cca.remote.ui.scheduleViewOnly
import com.cca.remote.ui.shareEnded
import com.cca.remote.ui.shareUnreadable
import com.cca.remote.ui.sharedHidden
import com.cca.remote.ui.toolName
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** 外观：跟随系统、浅色、深色（和 iPhone、Mac App 一样三种）。key 是存着的值（和 iPhone 的一样） */
enum class Appearance(val key: String, val title: String) {
    System("system", "跟随系统"),
    Light("light", "浅色"),
    Dark("dark", "深色"),
    ;

    companion object {
        fun of(key: String?): Appearance = entries.firstOrNull { it.key == key } ?: System
    }
}

/**
 * 底下的几页（iPhone 的 AppTab，和 Mac App 侧栏的先后、叫法一样）：总览（各台电脑上的账号，一个账号一张卡片）、用量统计、折合金额、
 * 远程会话（可以接入的会话）、共享与同步（这些电脑所在的 Team）。raw 是记在设置里的值（和 iPhone 的一样：总览以前叫「账号」，记的还是 accounts）
 */
enum class AppTab(val raw: String, val title: String) {
    Overview("accounts", "总览"),
    Stats("stats", "用量统计"),
    Cost("cost", "折合金额"),
    Sessions("sessions", "远程会话"),
    Sharing("sharing", "共享与同步"),
    ;

    companion object {
        fun of(raw: String?): AppTab = entries.firstOrNull { it.raw == raw } ?: Overview
    }
}

/**
 * 总览、用量统计、折合金额、共享与同步那几页推进去的一页（iPhone 的 accountPath、statsPath、costPath、sharingPath 里的）：一个账号、一台电脑的账号风控、
 * 一台电脑上所有账号的浏览器，或者「会话与评审」页
 */
sealed interface PageRoute {
    /**
     * 一个账号的那一页；cost：从折合金额页点进来的（滚到折合金额那一块）；fingerprint、actual：截图用的（调试版 TestDriver 的 account-fp、
     * account-actual：滚到模型检测、实际模型那一节）
     */
    data class Account(val ref: AccountRef, val cost: Boolean = false, val fingerprint: Boolean = false, val actual: Boolean = false) : PageRoute

    /** 「会话与评审」页（折合金额页上那一行点进来的） */
    data object CostSessions : PageRoute

    /** 一台电脑上所有账号的浏览器（iPhone 的 BrowsersRef；「共享与同步」页上那台电脑、账号页「浏览器」一节的「更多」点进来的）：那台电脑的配对编号 */
    data class Browsers(val pid: String) : PageRoute

    /** 一台电脑上的账号风控（iPhone 的 RiskRef；总览那台电脑的「⋯」、账号页「账号风控」一节的「更多」点进来的） */
    data class Risk(val pid: String) : PageRoute
}

/** 配对的那一页现在到哪了（iPhone 的 PairPhase） */
sealed interface PairPhase {
    /** 扫码或者粘贴 */
    data object Choosing : PairPhase

    /** 经链接打开的（系统相机扫的、点的链接）：先问一句 */
    data class Confirm(val invite: PairInvite) : PairPhase

    data class Working(val invite: PairInvite, val step: PairStep) : PairPhase

    data class Done(val peer: Peer) : PairPhase

    data class Failed(val invite: PairInvite?, val message: String) : PairPhase
}

/** 浮在底下的一句提示（iPhone 的 Toast）：几秒后自己消失 */
data class Toast(val id: Long, val text: String, val style: Style) {
    enum class Style { Info, Success, Warning }

    /** 停多久再自己消失（iPhone 的 Toast.stay）：照字数，每 8 个字 1 秒，至少 5 秒（两行以内的都是）、最多 15 秒（换了评审账号的那一句，一百三四十个字） */
    val stayMs: Long get() = (text.length * 1000L / 8).coerceIn(5_000L, 15_000L)
}

/** 界面看到的一切：界面只读它、调 AppModel 的方法 */
data class AppState(
    val demo: Boolean = false,
    val peers: List<Peer> = emptyList(),
    /**
     * 别人只共享给这台手机看的会话（一个会话一项，Peer.share）：不算配对的电脑，列在「远程会话」的「共享给你的」里；到点、对方停了就没有了
     */
    val shares: List<Peer> = emptyList(),
    /** 配对编号 → 这次查到的 */
    val listings: Map<String, PeerListing> = emptyMap(),
    val loading: Boolean = false,
    /** 下拉刷新的那一次还没查完 */
    val refreshing: Boolean = false,
    /** 上次查到的时间（秒） */
    val fetchedAt: Double? = null,
    /** 配对的那一页（null 是没开） */
    val pairing: PairPhase? = null,
    /** 「排序」：拖动右边的把手调整会话的先后 */
    val sorting: Boolean = false,
    /** 截图（调试版 TestDriver 的 cost-sessions、review-map）：「会话与评审」那一页打开时展开一个（iPhone 的 costSessionsOpenOne） */
    val costSessionsOpenOne: Boolean = false,
    /** 拖动排过的会话的先后（SessionOrder 的 ids） */
    val order: List<String> = emptyList(),
    val toast: Toast? = null,
    val appearance: Appearance = Appearance.System,
    /** 设置里正在改的名字（原样，可能是空的；用的时候空的换成默认的） */
    val deviceName: String = "",
    /**
     * 接着的终端：就是显示着的那几个（iPhone 的 terminals：离开终端就断开，会话在电脑上照常运行，没有「已打开的终端」那一组）。手机上最多一个
     * （盖在上面的那一页）；平板分栏时（wide）是「远程会话」右边的那几格（先后就是位置：两个是左、右，四个是左上、右上、左下、右下；最多
     * deckCells 个），换下来、断开的那一格拿掉，换到别的页时都断开（AppModel.setTab）。切到别的 App、锁屏不算离开：照样接着（setForeground）
     */
    val terminals: List<TerminalSession> = emptyList(),
    /** 显示着的那个终端（手机上盖在上面的那一页；平板分栏时是正在用的那一格，键盘打的字进它）；null 是没在看终端 */
    val terminal: TerminalSession? = null,
    /**
     * 全屏显示终端（Mac App 的「全屏显示远程会话」）：手机上顶上那一栏、系统的状态栏和导航栏收起来；平板分栏时左边的会话列表、旁边那一排页、
     * 终端上面那一栏也收起来，几格铺满屏幕。只在看着终端时算数（terminalFullScreenShown）
     */
    val terminalFullScreen: Boolean = false,
    /**
     * 平板上够宽（iPad 横着竖着够宽时的 regular：Root 照窗口设，ui 的 isWide）：「远程会话」一页分栏，左边会话列表，右边同时显示几个终端
     * （terminals）；从别的页接入的终端也放到这里（和 Mac App 一样，终端都在「远程会话」那一页里），列表照样定时查
     */
    val wide: Boolean = false,
    /** 分栏里最多同时显示几个终端（1、2、4：右上角选，记着） */
    val deckCells: Int = 2,
    /**
     * 「一直显示按键条」（终端的菜单里，默认开，记着；iPhone 的 keysPinned）：按键条一直在终端下面，软键盘收起来以后也在（不弹键盘也按得到
     * 方向键、Esc、Tab、回车）；关掉以后和以前一样，要了键盘、软键盘出来了（或者接着实体键盘）才有（TermInput.keyBar）
     */
    val keysPinned: Boolean = true,
    /**
     * 「显示拖动统计」（终端的菜单里，默认关，记着；iPhone 的 DragPace.showStats）：开着时菜单里写着上一次拖动的几个数（DragPace.last），
     * 还能固定「拖动帧率」（dragRate，记着；关着时照自动）
     */
    val dragStats: Boolean = false,
    val dragRate: FramePacer.Choice = FramePacer.Choice.Auto,
    /** 这个 App 的版本（BuildConfig.VERSION_NAME）：和配对的电脑说的新版本比（appUpdate） */
    val appVersion: String = "",
    /** 点过「以后再说」的那个新版本（记在设置里）：会话列表上面不再提示它，有更新的再提示 */
    val appUpdateSeen: String? = null,
    /** 调试版的 TestDriver 截图用：当成配对的电脑说了有这个新版本 */
    val appUpdateShown: String? = null,
    /** 底下选着的那一页（记着，下次打开还是它；没选过时打开总览，和 Mac App 一样是首页） */
    val tab: AppTab = AppTab.Overview,
    /** 总览、用量统计、折合金额、共享与同步各自推进去的那几页（返回一页去掉最后一个） */
    val paths: Map<AppTab, List<PageRoute>> = emptyMap(),
    /** 折合金额按天看（不然按周）：账号页的「折合金额」、折合金额页共用（Mac App 的 costGranularity），记着 */
    val costDays: Boolean = false,
    /** 折合金额看哪台设备（所有设备，或者其中一台：CostScope）：账号页的「折合金额」、折合金额页共用（Mac App 的 costScope），记着 */
    val costScope: CostScope = CostScope.All,
    /** 「会话与评审」页看用量还是评审导图（Mac App 的 sessionsView，默认用量），记着；电脑上的 cca 都没有并行评审时只有用量（Pages.reviewsOffered） */
    val sessionsMode: SessionsMode = SessionsMode.Usage,
    /** 「远程会话」页看会话还是定时任务（Mac App 的 remoteView，默认会话），记着；没有一台电脑有定时任务时只有会话（remoteModeShown） */
    val remoteMode: RemoteMode = RemoteMode.Sessions,
    /** 「账号风控」页看哪一样（Mac App 的 riskView，默认风险检测），记着；那台电脑没有这一样时看第一样（riskModeShown） */
    val riskMode: RiskMode = RiskMode.Check,
    /**
     * 「Claude 墓碑」页的「分组对比」按什么分、整页只看哪一组（null 是全部账号；iPhone 的 cemeteryAxis、cemeteryGroupID）：换了分法、打开那一页时
     * 从全部的看起
     */
    val cemeteryAxis: HostCemetery.Axis = HostCemetery.Axis.Plan,
    val cemeteryGroupID: String? = null,
    /** 在那一页上标的套餐、来源、属于哪个 Team（AppModel.markCemetery）：电脑放上来新的状态以前，界面先照它显示（cemeteryMarked） */
    val cemeteryMarks: Map<CemeteryMark, CemeteryMarked> = emptyMap(),
    /** 截图用的（调试版 TestDriver 的 --es scroll）：「Claude 墓碑」页一出来就滚到哪一节（CemeteryPage 的编号） */
    val cemeteryScroll: String? = null,
    /** 评审导图顶上的「并行评审怎么用」点开、收起过（Mac App 的 reviewGuideOpen），记着；null 是没点过：还没有评过的会话时展开着，有了就收起 */
    val reviewGuideOpen: Boolean? = null,
    /**
     * 会话用量按时间还是按金额排（Mac App 的 costSessionOrder，默认按时间），记着；电脑都没放上来按金额挑的那一份时照样按时间
     * （Pages.costSessionsOfferUSD）
     */
    val costSessionOrder: CostSessionOrder = CostSessionOrder.Time,
    /**
     * 总览看哪个工具的账号（claude、codex、agy）、只看哪种套餐（cca 给的原名，如 Pro、Max、Plus，空的是全部）、按 Team 筛：记着，
     * 下次打开还是它们。记着的已经没有账号了时照默认的看（AccountShelf）
     */
    val accountTool: String = "claude",
    val accountPlan: String = "",
    val accountTeam: AccountShelf.TeamPick = AccountShelf.TeamPick.All,
    /** 总览怎么排：卡片（默认）还是紧凑（一个账号一行；Mac App 的 officeLayout），右上角换，记着 */
    val accountLayout: AccountLayout = AccountLayout.Cards,
    /** 「新建会话」那一页（null 是没开） */
    val launchFor: LaunchTarget? = null,
    /** 正在等启动器回话的几台电脑（配对编号）：「启动」转圈；那一页关了也照样等（AppModel.startLaunch） */
    val launching: Set<String> = emptySet(),
    /** 上次没起成的原因（配对编号 → 那一句）：「新建会话」那一页上说，换了选择就不说了 */
    val launchFailure: Map<String, String> = emptyMap(),
    /** 各台电脑上起会话时能选的项目（配对编号），「新建会话」里选了要选项目的模板时问的：问到的留着，下次先看着它、再问一遍（AppModel.fetchProjects） */
    val projects: Map<String, LaunchProjects> = emptyMap(),
    /** 正在问的那几台、没问到的原因（配对编号；上次问到的照样留着） */
    val projectsAsking: Set<String> = emptySet(),
    val projectsFailure: Map<String, String> = emptyMap(),
    /** 等着回话的那几台里，请它续接的是哪个会话（配对编号 → HostResume.id）：那一行写「正在续接…」 */
    val resuming: Map<String, String> = emptyMap(),
    /** 正在结束的会话（编号）：列表里那一行转圈、写「正在结束…」 */
    val endingSessions: Set<String> = emptySet(),
    /** 正在等电脑回话的改名（会话编号，AppModel.rename） */
    val renamingSessions: Set<String> = emptySet(),
    /** 正在等电脑做完的那一样（配对编号 → 哪一样）：按钮转圈，同一台电脑一次只请一样 */
    val managingOps: Map<String, ManageOp> = emptyMap(),
    /** 代理中转「测延迟」的结果（配对编号|哪一边 → 电脑上的 cca 说的那句，AppModel.noteRelay） */
    val relayTested: Map<String, String> = emptyMap(),
    /** 请电脑检测模型、它回了「开始做了」的时候（配对编号/账号的编号 → 那时的时间，秒）：检测要几分钟，账号页那一节照它说「正在检测」 */
    val fingerprintAsks: Map<String, Double> = emptyMap(),
    /** 电脑上的 cca 要先问的（重置额度、一起恢复默认别名、删除 Team 不再分配的账号）：弹出来问 */
    val manageAsk: ManageAsk? = null,
    /** 一起恢复默认别名之前问优先用哪个 Team 给的 */
    val aliasResetAsk: AliasResetAsk? = null,
    /** 远程启动命中启动前风控拦截时弹出的确认框 */
    val launchRiskAsk: LaunchRiskAsk? = null,
    /** 「调整顺序」那一页（null 是没开） */
    val reorderFor: ReorderTarget? = null,
    /** 「机型和系统」那一页（null 是没开） */
    val browserPickFor: BrowserPickTarget? = null,
    /** 「看板」那一页（多账号协作的看板，null 是没开；Swarm.kt） */
    val boardFor: SwarmBoardPage? = null,
    /** 「判别器」那一页（偏好表，null 是没开） */
    val routeFor: SwarmRoutePage? = null,
    /** 「共享会话」那一页（null 是没开；Share.kt） */
    val shareFor: SharePage? = null,
    /**
     * 各台电脑的定时任务（配对编号；Schedule.kt）：「定时任务」看得见时向它的启动器要，要到的留着，下次先看着它。什么时候要到的（秒；没有的是要重新要）、
     * 正在要的、没要到的原因
     */
    val schedules: Map<String, HostSchedule> = emptyMap(),
    val schedulesAt: Map<String, Double> = emptyMap(),
    val schedulesAsking: Set<String> = emptySet(),
    val scheduleFailures: Map<String, String> = emptyMap(),
    /** 「新建定时任务」「修改定时任务」那一页、一次运行的详情那一页（null 是没开） */
    val scheduleDraft: ScheduleDraft? = null,
    val scheduleRunFor: ScheduleRunPage? = null,
    /** 新手教程、更新说明弹着（AppModel.guide 说的）：和配对、新建会话那几页一样盖在上面 */
    val guideOpen: Boolean = false,
) {
    /** 有可看的了：配对过电脑，或者有别人共享来的会话（正看着的那个刚到点也算，看完了再回欢迎页）；都没有时是欢迎页 */
    val started: Boolean get() = peers.isNotEmpty() || shares.isNotEmpty() || terminals.isNotEmpty()

    /** 没配对过电脑，只有别人共享来的会话：没有账号那几页，只有「远程会话」 */
    val sharedOnly: Boolean get() = peers.isEmpty() && started

    fun listing(p: Peer): PeerListing? = listings[p.pid]

    /** 那台电脑放上来的账号的状态（还没放、解不开是 null） */
    fun status(p: Peer): HostStatus? = listings[p.pid]?.status

    /**
     * 叫这个名字的 Team 的浏览器服务是哪一档（它的牌子照着画，HostBrowserPlan.liveTier）：先看 peer 这台电脑说的，再看别的电脑说的。账号、配对里
     * 只有 Team 的名字：几个同名的 Team 说的不一样时分不清，和没激活、还没问到一样是 null（不画牌子）
     */
    fun teamTier(name: String?, peer: Peer? = null): String? {
        if (name == null) return null
        fun told(p: Peer): String? = status(p)?.team?.takeIf { it.name == name }?.plan?.liveTier
        return peer?.let { told(it) } ?: peers.mapNotNull { told(it) }.distinct().singleOrNull()
    }

    /**
     * 一台电脑的启动器：那台电脑让这台手机远程启动会话、它的启动器在服务器上登记着时才有（只让远程管理、续接会话的那一份不算：它没有模板、
     * 起不了新的会话，见 manageable、resumer）
     */
    fun launcher(p: Peer): HostLauncher? = listings[p.pid]?.launcher?.takeIf { it.info.canLaunch }

    /** 一台电脑的启动器：这台手机能续接那台电脑上的会话（能操作它的都能）、它的启动器在服务器上登记着时才有 */
    fun resumer(p: Peer): HostLauncher? = listings[p.pid]?.launcher?.takeIf { it.info.canResume }

    /** 这会儿能不能请那台电脑续接：它的启动器在、没在等它回话 */
    fun resumeReady(s: PastSession): Boolean = resumer(s.peer)?.usable == true && s.peer.pid !in launching

    /** 这个会话原来的账号（这台手机看得到、还用得了的）；null：先选一个 */
    fun resumeAccount(s: PastSession): AccountStatus? =
        s.resume.account?.let { id -> status(s.peer)?.accounts?.firstOrNull { it.id == id && it.tool == s.tool } }

    /** 能换成的账号：那台电脑上这种工具的，去掉它原来的那个（那是「续接」）和 Team 不再分配、还没定删除还是保留的，照总览里的先后 */
    fun resumeAccounts(s: PastSession): List<AccountStatus> =
        (status(s.peer)?.accounts ?: emptyList()).filter { it.tool == s.tool && it.id != s.resume.account && it.dropped == null }

    /** 续接时能打开并行评审的，由哪种工具的账号评审（那台电脑上选好的）；没选、旧版的 cca 是 null */
    fun resumeReviewer(s: PastSession): String? {
        val host = status(s.peer)?.takeIf { it.reviewPerSession } ?: return null
        return when (val r = host.reviewers.firstOrNull { it.tool == s.tool }?.reviewer) {
            is HostReviewer.Account -> r.tool
            is HostReviewer.Hidden -> r.tool
            else -> null
        }
    }

    /** 用得了这个账号的模板（账号页的「新建会话」）：3.7.10 起的 cca 看模板能挑的账号，旧版的看模板自己定的账号 */
    fun launchTemplates(p: Peer, account: AccountStatus): List<LaunchTemplate> {
        val l = launcher(p) ?: return emptyList()
        return l.info.templates.filter { t ->
            val list = l.info.accountsFor(t)
            if (list != null) list.any { sameAccount(it, account) } else t.aid.isNotEmpty() && t.aid == account.aid
        }
    }

    /**
     * 那台电脑让这台手机管理它（电脑上的 cca App「远程会话」页的「允许远程管理」，或者 cca remote allow 手机 manage on）：账号的状态里的
     * manage（启动器暂时不在线时也知道），或者启动器的说明里的 m。没让的电脑上不放这几样操作（设置里说怎么打开）
     */
    fun manageable(p: Peer): Boolean = status(p)?.manage == true || listings[p.pid]?.launcher?.info?.canManage == true

    /**
     * 那台电脑有没有「所有账号的浏览器」那一页（iPhone 的 AppModel.canOpenBrowsers；ui/Browsers.kt）：它让这台手机管理，能一次备份所有账号的浏览器、
     * 一起开关自动同步（账号的状态里的 browser_all，cca 4.1.1 起，有账号能备份时才有）
     */
    fun canOpenBrowsers(p: Peer): Boolean = manageable(p) && status(p)?.browserAll == true

    /** 那台电脑有没有放上来风险检测的（评分、设置、关联和封号记录）：「账号风控」页的「风险检测」（iPhone 的 AppModel.hasRiskCheck） */
    fun hasRiskCheck(p: Peer): Boolean =
        status(p)?.let { !it.off && (it.risk != null || it.riskSettings != null || it.accounts.any { a -> a.risk != null }) } == true

    /** 那台电脑有没有放上来 Claude 墓碑：「账号风控」页的「Claude 墓碑」（iPhone 的 AppModel.hasCemetery） */
    fun hasCemetery(p: Peer): Boolean = status(p)?.let { !it.off && it.cemetery != null } == true

    /** 那台电脑有没有放上来触发 SafeGuard 的次数：「账号风控」页的「SafeGuard」（iPhone 的 AppModel.hasSafeguard） */
    fun hasSafeguard(p: Peer): Boolean = status(p)?.let { !it.off && it.safeguard != null } == true

    /** 那台电脑的「账号风控」页现在有哪几样（照切换上的先后，iPhone 的 AppModel.riskModes）：旧版的 cca 少几样 */
    fun riskModes(p: Peer): List<RiskMode> =
        listOfNotNull(
            RiskMode.Check.takeIf { hasRiskCheck(p) }, RiskMode.Safeguard.takeIf { hasSafeguard(p) }, RiskMode.Cemetery.takeIf { hasCemetery(p) },
        )

    /** 那台电脑有没有「账号风控」那一页（iPhone 的 AppModel.canOpenRisk；ui/Risk.kt）：几样里有一样就有 */
    fun canOpenRisk(p: Peer): Boolean = riskModes(p).isNotEmpty()

    /** 那台电脑的「账号风控」页实际显示的（iPhone 的 AppModel.riskModeShown；记着的那一样没有时是第一样）；记着的（riskMode）不改 */
    fun riskModeShown(p: Peer): RiskMode = riskModes(p).let { all -> if (riskMode in all) riskMode else all.firstOrNull() ?: RiskMode.Check }

    /** 这个账号的浏览器和云端自动同步没有：正在请电脑改的（这一个、一起的）是要改成的样子，别的照账号的状态；存不了云端的是 null（没有开关） */
    fun browserSyncOn(p: Peer, a: AccountStatus): Boolean? {
        val s = a.browser?.sync ?: return null
        val op = managingOps[p.pid] as? ManageOp.BrowserSync
        return if (op != null && (op.account == null || op.account == a.id)) op.on else s.on
    }

    /** 能看这次协作的看板（iPhone 的 AppModel.canOpenBoard）：领队的会话（说明里的 swarm）、电脑让这台手机管理它（看板经远程管理要，启动器自己答） */
    fun canOpenBoard(s: RemoteSession, p: Peer): Boolean = s.info.swarm?.worker == false && manageable(p)

    /**
     * 能把这个会话共享给别人（iPhone 的 AppModel.canOpenShare）：电脑说它能共享（会话的说明里的 share，只给能操作的配对），那台电脑让这台手机
     * 管理它（共享经远程管理请它做）
     */
    fun canOpenShare(s: RemoteSession, p: Peer): Boolean = s.info.canShare && manageable(p)

    /** 能看、改判别器的偏好表：电脑让这台手机管理它，那台电脑上的 cca 能开协作（账号的状态里的 swarm） */
    fun canOpenRoute(p: Peer): Boolean = manageable(p) && (status(p)?.swarm ?: 0) >= 1

    /** 那台电脑上的 cca 有定时任务（账号的状态里的 schedule） */
    fun hasSchedule(p: Peer): Boolean = status(p)?.hasSchedule == true

    /** 有电脑有定时任务（新版的 cca）：「远程会话」页上才有「会话」「定时任务」的切换 */
    val scheduleOffered: Boolean get() = peers.any { hasSchedule(it) }

    /** 「远程会话」页现在看的（没有定时任务时是会话）；记着的（remoteMode）不改 */
    val remoteModeShown: RemoteMode get() = if (scheduleOffered) remoteMode else RemoteMode.Sessions

    /** 「定时任务」页上的几组：一台电脑一组（同一台电脑经几个 Team 配对的合成一组） */
    val scheduleShelves: List<ScheduleShelf>
        get() = ScheduleShelf.make(
            peers.filter { hasSchedule(it) }.map { p ->
                ScheduleShelf.Source(p, me = status(p)?.cost?.me ?: "", manageable = manageable(p), doc = schedules[p.pid], at = schedulesAt[p.pid] ?: 0.0)
            },
        )

    /** 查到了状态、上面的 cca 还没有定时任务的电脑 */
    val scheduleMissing: List<String> get() = peers.filter { p -> status(p)?.let { !it.off && !it.hasSchedule } == true }.map { it.name }

    /** 正在请那台电脑改的定时任务的哪一样 */
    fun scheduleAsked(p: Peer): ScheduleAsk? = (managingOps[p.pid] as? ManageOp.Schedule)?.ask

    /** 一个任务开着没有：正在请电脑打开、关掉的是要改成的样子 */
    fun scheduleOn(t: ScheduleTask, p: Peer): Boolean = (scheduleAsked(p) as? ScheduleAsk.Turn)?.takeIf { it.task == t.id }?.on ?: t.on

    /** 那一页上能选的模板：能带一句话的，照现成的任务加的只列做得了它的工具的；改的时候原来的那个总列着 */
    fun scheduleTemplates(d: ScheduleDraft, l: HostLauncher): List<LaunchTemplate> =
        l.info.templates.filter { t -> t.id == d.original?.template || (t.line && (d.original != null || d.preset == null || d.preset.prompt(t.tool) != null)) }

    /** 结束了的会话请电脑续接（「会话与评审」里的「续接」同一路）；接不了的是 null */
    fun scheduleSession(r: ScheduleRun, p: Peer): PastSession? {
        val resume = r.resume ?: return null
        val tool = r.tool ?: return null
        return if (resumer(p) != null) PastSession(p, tool, resume, r.name, r.dir) else null
    }

    /** 现在请不了的原因（按钮灰着，读屏说这一句）：启动器不在线、没回应，正在等它做上一样；null 是请得了 */
    fun manageBlocked(p: Peer): String? = manageOffline(p) ?: if (managingOps.containsKey(p.pid)) "正在等电脑完成上一项操作" else null

    /** 启动器不在线、没回应时是为什么 */
    fun manageOffline(p: Peer): String? {
        val l = listings[p.pid]?.launcher?.takeIf { it.info.canManage } ?: return Texts.manageUnreached("no_session")
        return if (l.usable) null else if (l.busy) "电脑没有回应（可能已休眠）" else "电脑暂时没有连接服务器"
    }

    /** 能在「Claude 墓碑」页上标套餐、来源、属于哪个 Team：那台电脑让这台手机管理它，启动器在线（正在做别的也能标，排着队） */
    fun canMark(p: Peer): Boolean = manageable(p) && manageOffline(p) == null

    /** 刚标的那一项先照它显示（空的是清掉了）：还排着、正在请的，电脑标好了、新的状态还没放上来的（最多等一分钟）；null 照电脑放上来的 */
    fun cemeteryMarked(p: Peer, account: String, item: HostCemetery.MarkItem, now: Double): String? {
        val m = cemeteryMarks[CemeteryMark(p.pid, account, item)] ?: return null
        val done = m.done ?: return m.value
        return if (now - done < 60 && (status(p)?.at ?: 0.0) < done) m.value else null
    }

    /** 这台电脑正在做的那一样（按钮上写「刷新中…」这类） */
    fun managingOp(p: Peer): ManageOp? = managingOps[p.pid]

    /** 那台电脑那一边「测延迟」测出来的几行（没测过、之后换过的是空的） */
    fun relayDelays(p: Peer, place: HostRelay.Place): List<String> = Texts.relayDelays(relayTested[p.pid + "|" + place.raw] ?: "")

    /**
     * 这个账号请电脑检测了、还没等到新的结论时是请的时间（iPhone 的 AppModel.fingerprintAsked）：账号的状态里的结论比请的时候新了、过了
     * FINGERPRINT_ASK_FOR 都算等到了；请了 FINGERPRINT_START_IN 以后电脑封的状态里没在检测（fpb）、也没有新的结论的，是电脑这次没检测
     * （同一时刻别的设备先开始了……）
     */
    fun fingerprintAsked(p: Peer, a: AccountStatus, now: Double): Double? {
        val at = fingerprintAsks[p.pid + "/" + a.id] ?: return null
        if (now - at >= AppModel.FINGERPRINT_ASK_FOR) return null
        val done = a.fingerprint?.checkedEpoch
        if (done != null && done >= at) return null
        val st = status(p)
        if (a.fingerprintBusy == null && st != null && st.at >= at + AppModel.FINGERPRINT_START_IN) return null
        return at
    }

    /** 这个 App 有新版本时是哪个（配对的电脑上的 cca 说的，appUpdateOf）；没有是 null。设置的「关于」里一直说 */
    val appUpdate: String? get() = appUpdateShown ?: appUpdateOf(listings.values, appVersion)

    /** 会话列表上面的提示条「App 有新版本」：有新版本、没点过「以后再说」 */
    val appUpdateBanner: String? get() = appUpdate?.takeIf { it != appUpdateSeen }

    /**
     * 一台电脑的会话，照拖动排过的先后（排过的在前，新起的照列表原来的先后接在后面）；同一次多账号协作的放在一起
     * （SessionOrder.swarmed：领队在前、队员接在后面）
     */
    fun sessions(l: PeerListing): List<RemoteSession> = SessionOrder.swarmed(SessionOrder(order).sorted(l.sessions) { it.sid }) { it.info.swarm }

    /** 有一台电脑上不止一个会话时才排得了 */
    val sortable: Boolean get() = peers.any { (listings[it.pid]?.sessions?.size ?: 0) > 1 }

    /** 那台电脑上的一个会话这次花了多少（美分）：照它放上来的账号的状态；没记下、没放上来的是 null */
    fun sessionCents(s: RemoteSession, p: Peer): Long? = listings[p.pid]?.status?.accounts?.firstNotNullOfOrNull { it.sessionCents[s.sid] }

    /** 一页推进去的那几页 */
    fun path(t: AppTab): List<PageRoute> = paths[t] ?: emptyList()

    /** 正看着终端：平板分栏时是在「远程会话」页、右边有终端 */
    val viewingTerminal: Boolean get() = if (wide) tab == AppTab.Sessions && terminals.isNotEmpty() else terminal != null

    /** 现在全屏显示着终端：界面照它收起别的 */
    val terminalFullScreenShown: Boolean get() = terminalFullScreen && viewingTerminal

    /**
     * 盖在最上面的一整页（配对、新建会话、调整顺序、浏览器的机型和系统、看板、判别器、共享会话、定时任务的两页、新手引导）：下面的终端不收按键（TermView.covered：实体键盘打的字
     * 不进被盖住的会话）
     */
    val overlaid: Boolean
        get() = pairing != null || launchFor != null || reorderFor != null || browserPickFor != null || boardFor != null || routeFor != null ||
            shareFor != null || scheduleDraft != null || scheduleRunFor != null || guideOpen

    /**
     * 盖在底下那几页上面的（手机上的终端、配对、新建会话、调整顺序、浏览器的机型和系统、看板、判别器、共享会话、定时任务的两页、新手引导那一整页）：底下那几页摸不到（Root），设置、新手教程的快捷键
     * 不管用（KeyCommand）
     */
    val covered: Boolean get() = (!wide && terminal != null) || overlaid

    /**
     * 能自己弹新手教程、更新了什么了（iPhone RootView 的 guideReady）：底下那几页出来了（配对过；home：不在设置那一页），上面没盖着别的
     * （配对、新建会话、调整顺序、浏览器的机型和系统、看板、判别器、共享会话、定时任务的两页、已经弹着的引导），没在问电脑上的 cca 要先问的，没在看终端（点了通知进来的先看会话）
     */
    fun guideReady(home: Boolean): Boolean =
        peers.isNotEmpty() && home && !overlaid && manageAsk == null && aliasResetAsk == null && launchRiskAsk == null && !viewingTerminal

    /** 有可换的终端（下一个 / 上一个远程会话）：平板分栏里显示着不止一个；手机上只接着显示着的那一个，没得换 */
    val canCycleTerminals: Boolean get() = wide && terminals.size > 1

    /** 这个会话在 App 里开着的终端（断开了、结束了但还显示着的也算） */
    fun openTerminal(sid: String, pid: String): TerminalSession? = terminals.firstOrNull { it.peer.pid == pid && it.session.sid == sid }

    /** 底下「共享与同步」的角标（Mac App 侧栏的「Team 要处理」）：在 Team 里被移除、记录没了、没同步成的电脑有几台 */
    val teamsNeedingAttention: Int
        get() = peers.count { p -> listings[p.pid]?.status?.let { !it.off && it.team?.failing == true } ?: false }

    /** 推进去的那个账号：哪台电脑、账号现在的状态（那台电脑后来没放它了是 null） */
    fun account(ref: AccountRef): Pair<Peer, AccountStatus>? {
        val p = peers.firstOrNull { it.pid == ref.pid } ?: return null
        val a = listings[p.pid]?.status?.accounts?.firstOrNull { it.id == ref.id } ?: return null
        return p to a
    }
}

/** 记在 App 自己的设置里的（SharedPreferences；演示模式不写） */
interface Prefs {
    fun get(key: String): String?

    fun set(key: String, value: String?)
}

/**
 * App 的状态（iPhone 的 AppModel）：配对过的电脑、它们上面的会话、配对。整个进程一份（CcaApp），界面经 state 看、调这里的方法；
 * 都在主线程上调，联网、算密钥、读写文件在 Dispatchers.IO 上。看得见时（MainActivity 在前台）每 15 秒查一次
 */
class AppModel(
    private val prefs: Prefs,
    makeLive: (String) -> Backend,
    private val defaultName: String,
    private val main: CoroutineDispatcher = Dispatchers.Main.immediate,
    private val appVersion: String = BuildConfig.VERSION_NAME,
    /** 接着的会话推来的通知交给它弹（CcaApp 给；单元测试里不给就不弹） */
    private val notifier: Notifier? = null,
    /** 写给小组件的那一份交给它（CcaApp 给的是 widget 的 GlanceFeed；单元测试里不给就不写） */
    private val glance: GlanceSink? = null,
) {
    private val scope = CoroutineScope(SupervisorJob() + main)
    private val live: Backend
    private var backend: Backend
    private val mutable: MutableStateFlow<AppState>
    val state: StateFlow<AppState>

    private var poll: Job? = null
    private var inflight: Job? = null
    private var pairJob: Job? = null
    private var toastJob: Job? = null
    private var foreground = false
    private var toastSeq = 0L

    /** 到了后台以后过一会儿断开开着的终端（setForeground） */
    private var parkJob: Job? = null

    /** 用户自己要打开的（点了通知、小组件、配对的链接：reopen、open、openAccount、openOverview）有几次：restore 只在这以前接回 */
    private var asked = 0

    /** 接回过了：restore 只在打开以后头一次 */
    private var restoreTried = false

    /** 同一台手机进同一个启动器的上一次（配对编号 → System.nanoTime；排着的是轮到它进的时候）：两次要隔 3 秒（joinGap） */
    private val launcherJoined = HashMap<String, Long>()

    /** 看板、判别器、共享会话那几页打开过几次（SwarmBoardPage.key、SwarmRoutePage.key、SharePage.key） */
    private var pageSeq = 0L

    /** 远程启动的新会话照多大起 */
    val grid = TerminalGrid(prefs)

    /** 在「Claude 墓碑」页上标了、还没请的，照点的先后（markCemetery） */
    private val markQueue = ArrayList<CemeteryMark>()

    /** 刚断开了终端：这之前不查列表（System.nanoTime；detach） */
    private var settleUntil: Long? = null

    /** 上次写给小组件的（updateGlance）；查完列表、取消配对的几次一个一个写 */
    private var glanceWritten: GlanceSnapshot? = null
    private val glanceLock = Mutex()

    init {
        val name = Texts.nonEmpty(prefs.get(NAME)) ?: defaultName
        live = makeLive(name)
        backend = live
        mutable = MutableStateFlow(
            AppState(
                peers = peersOf(live), shares = sharesOf(live), order = storedOrder(), appearance = Appearance.of(prefs.get(APPEARANCE)), deviceName = name,
                appVersion = appVersion, appUpdateSeen = prefs.get(UPDATE_SEEN),
                tab = AppTab.of(prefs.get(TAB)), costDays = prefs.get(COST_DAYS) == "1", costScope = CostScope.of(prefs.get(COST_SCOPE)) ?: CostScope.All,
                sessionsMode = SessionsMode.of(prefs.get(SESSIONS_MODE)), costSessionOrder = CostSessionOrder.of(prefs.get(COST_SESSION_ORDER)),
                remoteMode = RemoteMode.of(prefs.get(REMOTE_MODE)),
                riskMode = RiskMode.of(prefs.get(RISK_MODE)), reviewGuideOpen = guideOpenOf(prefs.get(REVIEW_GUIDE)),
                accountTool = prefs.get(ACCOUNT_TOOL) ?: "claude", accountPlan = prefs.get(ACCOUNT_PLAN) ?: "",
                accountTeam = AccountShelf.TeamPick.of(prefs.get(ACCOUNT_TEAM)), accountLayout = AccountLayout.of(prefs.get(ACCOUNT_LAYOUT)),
                deckCells = prefs.get(DECK_CELLS)?.toIntOrNull()?.takeIf { it in DECK_CHOICES } ?: 2,
                keysPinned = prefs.get(KEYS_PINNED) != "0",
                dragStats = prefs.get(DRAG_STATS) == "1",
                dragRate = FramePacer.Choice.of(prefs.get(DRAG_RATE)),
            ),
        )
        state = mutable.asStateFlow()
        paceDrags()
    }

    /** 新手引导（新手教程、更新了什么、提示卡片）：弹着时 AppState.guideOpen；演示模式里另一份，只记在内存里（switchBackend） */
    val guide = Guide(prefs, appVersion) { open -> mutable.update { it.copy(guideOpen = open) } }

    val isDemo: Boolean get() = backend.isDemo

    /** 直推（Pusher）用的：总是真的那一头（演示模式里推送照真的配对一直收） */
    val pushLink: PushLink? get() = live.push

    // ---- 演示

    fun enterDemo() = switchBackend(DemoBackend(main))

    fun leaveDemo() = switchBackend(live)

    private fun switchBackend(b: Backend) {
        pairJob?.cancel()
        pairJob = null
        inflight = null
        toastJob?.cancel()
        for (t in state.value.terminals) t.close()
        launcherJoined.clear()
        markQueue.clear()
        backend = b
        guide.reset(b.isDemo)
        // 选着的那一页、筛选、折合金额怎么看照旧（iPhone 也只清掉推进去的那几页）
        mutable.update {
            AppState(
                demo = b.isDemo, peers = peersOf(b), shares = sharesOf(b), order = if (b.isDemo) emptyList() else storedOrder(), appearance = it.appearance,
                deviceName = it.deviceName, appVersion = it.appVersion, appUpdateSeen = it.appUpdateSeen, appUpdateShown = it.appUpdateShown,
                tab = it.tab, costDays = it.costDays, costScope = it.costScope, sessionsMode = it.sessionsMode, costSessionOrder = it.costSessionOrder,
                remoteMode = it.remoteMode, riskMode = it.riskMode, cemeteryAxis = it.cemeteryAxis, reviewGuideOpen = it.reviewGuideOpen, accountTool = it.accountTool, accountPlan = it.accountPlan,
                accountTeam = it.accountTeam, accountLayout = it.accountLayout, wide = it.wide, deckCells = it.deckCells,
                keysPinned = it.keysPinned, dragStats = it.dragStats, dragRate = it.dragRate,
            )
        }
        updatePolling()
        refresh()
    }

    // ---- 查列表

    /**
     * MainActivity 到前台、回到后台（iPhone 的 becameActive、wentBackground）：开着的终端看一眼（回到前台时断了的马上重新接上，
     * 接上之前的几秒不说断了）；没在看终端时马上查一次列表，之后每 15 秒一次（和 iPhone、Mac App 一样：服务器给每台设备限了流）
     */
    fun setForeground(on: Boolean) {
        foreground = on
        parkJob?.cancel()
        parkJob = null
        val open = state.value.terminals
        if (on) {
            for (t in open) t.nudge()
        } else if (open.isNotEmpty()) {
            for (t in open) t.asleep()
            // 在后台待久了断开（TerminalSession.park）：iPhone 上切到后台系统给 30 秒上下，之后挂起 App、收走连接
            parkJob = scope.launch {
                delay(PARK_AFTER_MS)
                for (t in state.value.terminals) t.park()
            }
        }
        updatePolling()
        syncFill()
    }

    /**
     * 在前台、没在看终端时定时查列表（手机上看着终端时不查，和 iPhone 上一样；平板分栏时列表一直在旁边，看着终端也查）。刚断开终端的头一次
     * 等一会儿再查（fetch）
     */
    private fun updatePolling() {
        val s = state.value
        if (foreground && (s.terminal == null || s.wide)) {
            if (poll == null) {
                poll = scope.launch {
                    while (isActive) {
                        fetch()
                        delay(REFRESH_EVERY_MS)
                    }
                }
            }
        } else {
            poll?.cancel()
            poll = null
        }
    }

    fun refresh() {
        scope.launch { fetch() }
    }

    /** 下拉刷新：转圈转到这一次查完（正在查的那一次也算）；看着「定时任务」时连它们一起 */
    fun pullRefresh() {
        if (state.value.refreshing) return
        mutable.update { it.copy(refreshing = true) }
        scope.launch {
            try {
                if (scheduleVisible) refreshSchedules() else fetch()
            } finally {
                mutable.update { it.copy(refreshing = false) }
            }
        }
    }

    /** 查一次（正在查的话等它查完）。中途切了演示的，查到的不要 */
    suspend fun fetch() {
        // 刚断开了终端：等服务器看到这一头断开了再查（detach）
        settleUntil?.let {
            val wait = it - System.nanoTime()
            if (wait > 0) delay(wait / 1_000_000)
        }
        val b = backend
        val (peers, shares) = withContext(Dispatchers.IO) { peersOf(b) to sharesOf(b) }
        if (b !== backend) return
        mutable.update { it.copy(peers = peers, shares = shares) }
        if (peers.isEmpty() && shares.isEmpty()) return
        inflight?.let {
            if (it.isActive) {
                it.join()
                return
            }
        }
        val job = scope.launch {
            mutable.update { it.copy(loading = true) }
            val got = try {
                // 到点的、对方停了的共享，查的时候去掉了：再读一次
                withContext(Dispatchers.IO) { b.list() to sharesOf(b) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                null
            }
            if (b !== backend) return@launch
            mutable.update { s ->
                if (got == null) {
                    s.copy(loading = false)
                } else {
                    val by = LinkedHashMap<String, PeerListing>()
                    for (r in got.first) by.putIfAbsent(r.peer.pid, r)
                    s.copy(loading = false, listings = by, shares = got.second, fetchedAt = nowEpoch())
                }
            }
            // 开着的终端照新查到的说明更新（像能不能结束：刚远程启动的会话起的时候还不知道）
            val s = state.value
            for (t in s.terminals) s.listings[t.peer.pid]?.sessions?.firstOrNull { it.sid == t.session.sid }?.let { t.adopt(it) }
            // 开着的「看板」：领队的说明里看板的编号比看到的新了，再要一次
            s.boardFor?.let { page ->
                val n = boardMark(s, page)
                if (n != null && n > (page.board?.latest ?: 0L)) loadBoard(page.key)
            }
            s.shareFor?.let { followShare(it) }
            followSchedules()
            updateGlance()
        }
        inflight = job
        job.join()
    }

    /**
     * 小组件的那一份照现在查到的重写，写了让小组件重画（iPhone 的 updateGlance，docs/dev/android.md「小组件」）：和上次写的一样、上次写的不到 5 分钟时
     * 不写（小组件写着「几分钟前更新」，差几分钟不要紧；不然每 15 秒重画一次）；一台都没问到（没网）时不写，留着上次的和它的时间；
     * 没有配对的电脑了就删掉。演示模式不碰
     */
    private suspend fun updateGlance() {
        val sink = glance ?: return
        glanceLock.withLock {
            if (isDemo) return
            val s = state.value
            if (s.peers.isEmpty()) {
                if (sink.write(null)) glanceWritten = null
                return
            }
            if (s.peers.none { p -> s.listing(p)?.let { it.failure == null } == true }) return
            val snap = GlanceSnapshot.of(s.hostedAccounts(), s.fetchedAt ?: nowEpoch())
            val old = glanceWritten
            if (old != null && old.accounts == snap.accounts && snap.taken - old.taken < GLANCE_SAME_S) return
            if (sink.write(snap)) glanceWritten = snap
        }
    }

    // ---- 会话的先后

    fun setSorting(on: Boolean) = mutable.update { it.copy(sorting = on) }

    fun setCostSessionsOpenOne(on: Boolean) = mutable.update { it.copy(costSessionsOpenOne = on) }

    /**
     * 拖完一台电脑的会话（iPhone 的 moveSessions(of:from:to:)）：next 是拖完的那一组（开始拖时照 sessions 排的、挪过的），对上现在的列表
     * （settled）整组记下来（排过的在最前面）。没挪动的不记；演示模式的不写进设置
     */
    fun moveSessions(l: PeerListing, next: List<String>) {
        val s = state.value
        val now = s.sessions(s.listings[l.peer.pid] ?: l).map { it.sid }
        val group = settled(next, now)
        if (group == now) return
        val o = SessionOrder(s.order)
        o.record(group)
        mutable.update { it.copy(order = o.ids) }
        if (!isDemo) prefs.set(ORDER, Json.encode(o.ids))
    }

    private fun storedOrder(): List<String> =
        (prefs.get(ORDER)?.let { Json.parse(it) } as? List<*>)?.filterIsInstance<String>()?.let { SessionOrder(it).ids } ?: emptyList()

    // ---- 配对

    fun startPairing() = setPairing(PairPhase.Choosing)

    /** 经链接打开 App（系统相机扫了二维码、在别处点了链接、点了小组件）：小组件的（GlanceLink）打开账号的那一页、总览；配对的先问一句再配，正在配对时不打断 */
    fun open(link: String) {
        asked++
        when (val t = GlanceLink.parse(link)) {
            is GlanceLink.Target.Account -> return openAccount(t.pid, t.account)
            is GlanceLink.Target.Overview -> return openOverview(t.tool)
            null -> Unit
        }
        val inv = PairInvite.parse(link)
        if (inv == null) {
            setPairing(PairPhase.Failed(null, Texts.notPairLink))
            return
        }
        if (state.value.pairing is PairPhase.Working) return
        setPairing(PairPhase.Confirm(inv))
    }

    /** 扫到的、粘贴的文字 */
    fun scanned(text: String) {
        val inv = PairInvite.parse(text)
        if (inv == null) {
            setPairing(PairPhase.Failed(null, Texts.notPairCode))
            return
        }
        pair(inv)
    }

    /** 和一台电脑配对，或者打开别人共享的会话（PairInvite.share：只多出那一个会话，不登记推送） */
    fun pair(inv: PairInvite) {
        setPairing(PairPhase.Working(inv, PairStep.Deriving))
        val b = backend
        pairJob?.cancel()
        pairJob = scope.launch {
            try {
                // 取消（关掉这一页、换了演示）时中断那条线程：kit 的 pair 每次联网回来看一眼，不再往下配（不存配对），告诉服务器这次作废
                val peer = runInterruptible(Dispatchers.IO) {
                    b.pair(inv) { step ->
                        scope.launch {
                            val now = state.value.pairing
                            if (now is PairPhase.Working && now.invite == inv) setPairing(PairPhase.Working(inv, step))
                        }
                    }
                }
                if (b !== backend) return@launch
                mutable.update { it.copy(pairing = PairPhase.Done(peer), peers = peersOf(b), shares = sharesOf(b)) }
                fetch()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (b !== backend) return@launch
                setPairing(PairPhase.Failed(inv, Texts.pairFailure((e as? RemoteFailure)?.code ?: "error", share = inv.share)))
            }
        }
    }

    fun cancelPairing() {
        pairJob?.cancel()
        pairJob = null
        setPairing(null)
    }

    /** 调试版的 TestDriver 截图用：直接摆出配对那一页的某一步 */
    internal fun showPairing(p: PairPhase?) = setPairing(p)

    private fun setPairing(p: PairPhase?) = mutable.update { it.copy(pairing = p) }

    fun unpair(p: Peer) {
        // 接着这台电脑上的会话的终端先断开（iPhone 也这样），开着的「新建会话」、定时任务那几页关掉
        detach(state.value.terminals.filter { it.peer.pid == p.pid })
        mutable.update {
            var next = it
            if (next.launchFor?.peer?.pid == p.pid) next = next.copy(launchFor = null)
            if (next.launchRiskAsk?.peer?.pid == p.pid) next = next.copy(launchRiskAsk = null)
            if (next.scheduleDraft?.peer?.pid == p.pid) next = next.copy(scheduleDraft = null)
            if (next.scheduleRunFor?.peer?.pid == p.pid) next = next.copy(scheduleRunFor = null)
            next.copy(schedules = next.schedules - p.pid, schedulesAt = next.schedulesAt - p.pid, scheduleFailures = next.scheduleFailures - p.pid)
        }
        val b = backend
        scope.launch {
            withContext(Dispatchers.IO) {
                try {
                    b.unpair(p)
                } catch (e: Exception) {
                    false
                }
            }
            if (b !== backend) return@launch
            mutable.update { it.copy(peers = peersOf(b), listings = it.listings - p.pid) }
            showToast("已取消和「" + p.name + "」的配对", Toast.Style.Success)
            updateGlance()
        }
    }

    /** 打开好了别人共享的会话，点了「查看会话」：关掉配对那一页，接上它（只看） */
    fun watchShared(p: Peer) {
        val sid = p.share?.sid ?: return
        cancelPairing()
        setTab(AppTab.Sessions)
        reopen(p.pid, sid, readOnly = true)
    }

    /** 别人共享给这台手机的一个会话不再显示（和 Mac App 的「不再显示」一样）：开着的它的终端先断开，共享也就没有了（对方那边看得到） */
    fun hideShared(p: Peer) {
        if (p.share == null) return
        detach(state.value.terminals.filter { it.peer.pid == p.pid })
        val b = backend
        scope.launch {
            withContext(Dispatchers.IO) {
                try {
                    b.unpair(p)
                } catch (e: Exception) {
                    false
                }
            }
            if (b !== backend) return@launch
            mutable.update { it.copy(shares = sharesOf(b), listings = it.listings - p.pid) }
            showToast(Texts.sharedHidden(p), Toast.Style.Success)
        }
    }

    /** 这台手机在这台服务器上的指纹（电脑那头 cca remote peers 看得到同一个）：要读密钥库，在后台算 */
    suspend fun fingerprint(server: ServerRef): String? {
        val b = backend
        return withContext(Dispatchers.IO) {
            try {
                b.fingerprint(server)
            } catch (e: Exception) {
                null
            }
        }
    }

    /** 这台手机到这几台服务器现在怎么走（键是服务器的地址；设置页里说经哪个入口）：头一次要读密钥库，在后台算。读不出来的当直接连着 */
    suspend fun paths(servers: List<ServerRef>): Map<String, ServerPaths> {
        val b = backend
        return withContext(Dispatchers.IO) {
            val out = HashMap<String, ServerPaths>()
            for (s in servers) {
                try {
                    out[s.url] = b.paths(s)
                } catch (e: Exception) {
                    continue
                }
            }
            out
        }
    }

    // ---- 终端

    /**
     * 接入一个会话，显示它的终端（iPhone 的 attach，和 Mac App 的 attachRemote 一样）：这个会话已经有一个还接着的终端（平板分栏里显示着的）、
     * 要的又是同一种接法（操作 / 只看）的，用它就行，不再接一次；它的终端已经断开、结束了，或者要换一种接法：原地换成新的（原来的断开）。
     * 别的照 present：手机上显示着的那个断开，平板分栏满了换掉正在用的那一格。会话说了只让看的照只看接
     */
    fun attach(s: RemoteSession, p: Peer, readOnly: Boolean) {
        val viewing = readOnly || s.info.viewOnly
        val old = state.value.openTerminal(s.sid, p.pid)
        if (old != null && !old.isClosed && old.readOnly == viewing) {
            old.adopt(s)
            show(old)
            return
        }
        present(TerminalSession(backend, p, s, viewing, scope, grid = grid, notes = notifier), replacing = old)
    }

    /**
     * 点了通知：回到那个会话的终端（iPhone 的 reopen）。正开着它（还没断的）就是它；不然等列表查到它（点通知打开的 App 刚启动，列表还没查过、
     * 正在查），接上（会话还在、那台电脑在线时）
     */
    fun reopen(pid: String, sid: String, readOnly: Boolean) {
        asked++
        bring(pid, sid, readOnly)
    }

    /**
     * 回到一个会话的终端（reopen、restore）：正开着它（还没断的）就是它；不然等列表查到它，接上（会话还在、那台电脑在线时）。
     * restoring：每一步先看用户这期间自己打开了别的没有（untouched），打开了就不接了
     */
    private fun bring(pid: String, sid: String, readOnly: Boolean, restoring: Boolean = false) {
        val t = state.value.openTerminal(sid, pid)
        if (t != null && !t.isClosed) {
            show(t)
            return
        }
        val b = backend
        scope.launch {
            for (i in 0 until 5) {
                if (b !== backend || restoring && !untouched()) return@launch
                val s = state.value
                val p = (s.peers + s.shares).firstOrNull { it.pid == pid }
                val r = s.listings[pid]?.sessions?.firstOrNull { it.sid == sid }
                if (p != null && r != null) {
                    if (r.attachable) attach(r, p, readOnly)
                    return@launch
                }
                if (i > 0) delay(1_000)
                fetch()
            }
        }
    }

    // ---- 被系统关掉以后

    /**
     * 正看着的终端（配对的编号、会话、只看）：MainActivity 记进系统替它留着的状态（onSaveInstanceState，iPhone 的 @SceneStorage）。App 在后台
     * 被系统关掉（内存紧张时；用户自己从「最近任务」里划掉、强行停止的，系统不留这一份）、下次打开时照它接上、显示出来（restore），像没关过一样。
     * 没在看终端、演示模式里是空的
     */
    val viewedTerminalMark: String
        get() {
            val s = state.value
            val t = s.terminal
            if (s.demo || !s.viewingTerminal || t == null || t.isClosed) return ""
            return listOf(t.peer.pid, t.session.sid, if (t.readOnly) "1" else "0").joinToString(" ")
        }

    /**
     * 打开以后头一次到前台（MainActivity.onResume）：上次被系统关掉以前正看着的那个终端（viewedTerminalMark）照样接上、显示出来（和点了通知
     * 一样等列表：bring；会话已经不在了就算了）。用户先自己打开了别的（点了通知、小组件、会话）就不接，等列表的那几秒里点了的也照用户点的
     */
    fun restore(mark: String) {
        if (restoreTried) return
        restoreTried = true
        val f = mark.split(' ')
        if (state.value.demo || f.size != 3 || !untouched()) return
        bring(f[0], f[1], f[2] == "1", restoring = true)
    }

    /** 打开以后用户还没自己打开什么：没点过通知、小组件、链接（asked），也没开着终端 */
    private fun untouched(): Boolean = asked == 0 && state.value.terminals.isEmpty()

    /**
     * 显示新接的一个终端（attach、launch）：手机上换掉显示着的那个；平板分栏时放进「远程会话」右边，没满接在后面，满了换掉正在用的那一格
     * （没有正在用的换最后一格）。replacing：这个会话原来的终端（换一种接法、断了以后再点）：原地换上。换下来的都断开
     */
    private fun present(t: TerminalSession, replacing: TerminalSession? = null) {
        // 贴图片的结果（没贴上的原因）在底下的提示里说
        t.onPasted = { pasted(it) }
        // 按键送不到程序时按了 Ctrl+C（只看的、断着、结束了）：关掉它，和菜单里的「断开」「关闭」一样
        t.onCtrlC = { closeTerminal(t) }
        val s = state.value
        val next = s.terminals.toMutableList()
        val at = replacing?.let { r -> next.indexOfFirst { it === r } } ?: -1
        when {
            at >= 0 -> next[at] = t
            !s.wide || next.isEmpty() -> {
                next.clear()
                next.add(t)
            }
            next.size < s.deckCells -> next.add(t)
            else -> next[next.indexOfFirst { it === s.terminal }.takeIf { it >= 0 } ?: next.lastIndex] = t
        }
        val gone = s.terminals.filter { o -> next.none { it === o } }
        mutable.update { it.copy(terminals = next) }
        show(t)
        detach(gone)
    }

    /**
     * 结束一个会话（列表里的「结束会话」，先问过一句；能操作的配对，远程启动的、终端里起的都行）：开着它能操作、接着的终端时用那个终端结束；不然在后台接上它（不显示，
     * 照远程启动的大小），接上了就结束、断开。20 秒还没结束成（电脑没回应、接不上）说一声
     */
    fun end(s: RemoteSession, peer: Peer) {
        if (!s.info.canEnd || s.sid in state.value.endingSessions) return
        val open = state.value.openTerminal(s.sid, peer.pid)
        if (open != null && open.canEnd && open.isOpen) {
            open.end()
            return
        }
        mutable.update { it.copy(endingSessions = it.endingSessions + s.sid) }
        val b = backend
        val t = TerminalSession(b, peer, s, false, scope)
        val (cols, rows) = grid.forLaunch
        t.sized(cols, rows)
        scope.launch {
            for (i in 0 until 100) {
                if (!t.ending && t.isOpen) t.end()
                if (t.isClosed || b !== backend) break
                delay(200)
            }
            val why = (t.state as? Attachment.State.Closed)?.why
            val done = t.ending || why == "ended" || why == "gone"
            t.close()
            if (b !== backend) return@launch
            mutable.update { it.copy(endingSessions = it.endingSessions - s.sid) }
            refresh()
            if (done) {
                showToast("已结束「" + Texts.sessionName(s) + "」", Toast.Style.Success)
            } else {
                showToast("没能结束「" + Texts.sessionName(s) + "」：" + (why?.let { Texts.closed(it) } ?: "电脑没有响应，请稍后再试"), Toast.Style.Warning)
            }
        }
    }

    /**
     * 给会话起别名（列表里长按的「重命名…」，和 Mac App 的 renameRemote、iPhone 一样）：经服务器接上它那台电脑上的宿主说一句（不接进会话），
     * 宿主改好了回话；别名记在会话里，电脑上的列表、Mac App、别的手机都照它显示。空的是去掉别名。改好了再查一次列表（宿主那头的说明
     * 一秒以内重新放上来）
     */
    fun rename(s: RemoteSession, peer: Peer, alias: String) {
        if (!s.info.canRename || s.sid in state.value.renamingSessions) return
        mutable.update { it.copy(renamingSessions = it.renamingSessions + s.sid) }
        val b = backend
        scope.launch {
            val r = withContext(Dispatchers.IO) { b.rename(peer, s, alias) }
            if (b !== backend) return@launch
            mutable.update { it.copy(renamingSessions = it.renamingSessions - s.sid) }
            when (r) {
                is RenameResult.Done -> {
                    showToast(if (r.alias.isEmpty()) "已去掉「" + Texts.sessionTitle(s) + "」的别名" else "已改名为「" + r.alias + "」", Toast.Style.Success)
                    delay(RENAME_SETTLE_MS)
                    if (b === backend) refresh()
                }
                is RenameResult.Failed -> showToast("没能改名：" + Texts.renameFailure(r.failure.code), Toast.Style.Warning)
            }
        }
    }

    /** 宿主说贴来的图片怎么样了、这一头没送出去的原因：贴上了不说（会话里的程序自己显示贴了一张图），没贴上的说为什么（和 Mac App 一样） */
    fun pasted(r: ImagePaste) {
        if (r == ImagePaste.Pasted) return
        showToast(Texts.pasteFailure(r), Toast.Style.Warning)
    }

    /**
     * 显示一个接着的终端（iPhone 的 show）：手机上盖在上面（点了通知回到它时就是它）；平板分栏时用它那一格（键盘打的字进它），换到「远程会话」。
     * 看一眼连接（回来时断了的马上重新接上）；手机上看着终端时列表不再定时查，全屏的照这块屏幕排
     */
    fun show(t: TerminalSession) {
        val s = state.value
        if (s.terminals.none { it === t }) return
        if (s.wide && s.tab != AppTab.Sessions) setTab(AppTab.Sessions)
        mutable.update { it.copy(terminal = t) }
        t.nudge()
        // 已经显示着的那一格接键盘（刚放进去的那一格出来时自己接）
        if (s.wide) t.showKeyboard()
        updatePolling()
        syncFill()
    }

    /**
     * 从终端返回（手机：左上角的返回、系统的返回手势；点了额度的通知要换到总览）：断开它（会话在电脑上照常运行），回到列表。平板分栏时终端
     * 一直在右边，不用返回
     */
    fun leaveTerminal() {
        val s = state.value
        if (s.wide) return
        s.terminal?.let { detach(listOf(it)) }
    }

    /** 平板分栏里点了一格（或者它接了键盘）：键盘打的字进它，算正在用的那一格 */
    fun focus(t: TerminalSession) {
        val s = state.value
        if (!s.wide || s.terminal === t || s.terminals.none { it === t }) return
        mutable.update { it.copy(terminal = t) }
    }

    /** 下一个 / 上一个远程会话（Mac App 的 cycleRemote；接着键盘时的快捷键）：平板分栏时换正在用的那一格（到头了转回来）；手机上没得换 */
    fun cycleTerminals(step: Int) {
        val s = state.value
        if (!s.canCycleTerminals) return
        val n = s.terminals.size
        val now = s.terminals.indexOfFirst { it === s.terminal }
        show(s.terminals[if (now >= 0) ((now + step) % n + n) % n else if (step > 0) 0 else n - 1])
    }

    /**
     * 平板分栏里两格对调位置（按住一格的标题栏拖到另一格上；Mac App 是在页顶那一排里拖着换位置）：先后就是位置，正在用的那一格照旧是它、
     * 照样接着。只在分栏时有（手机上只有一个）
     */
    fun swapTerminals(a: TerminalSession, b: TerminalSession) {
        val s = state.value
        val i = s.terminals.indexOfFirst { it === a }
        val j = s.terminals.indexOfFirst { it === b }
        if (!s.wide || a === b || i < 0 || j < 0) return
        val next = s.terminals.toMutableList()
        next[i] = b
        next[j] = a
        mutable.update { it.copy(terminals = next) }
    }

    /**
     * 和前一格（-1）、后一格（+1）对调（每一格的菜单里的「往前挪一格」「往后挪一格」：不用拖也排得了，和 Mac App 的「左移」「右移」一样）；
     * 到头了不动
     */
    fun stepTerminal(t: TerminalSession, step: Int) {
        val ts = state.value.terminals
        val i = ts.indexOfFirst { it === t }
        if (step == 0 || i < 0 || i + step !in ts.indices) return
        swapTerminals(t, ts[i + step])
    }

    /** 分栏里最多同时显示几个（1、2、4，右上角选的）：记着。格子少了留下正在用的那一格和前面的几格，别的断开 */
    fun setDeckCells(n: Int) {
        if (n !in DECK_CHOICES || n == state.value.deckCells) return
        prefs.set(DECK_CELLS, n.toString())
        mutable.update { it.copy(deckCells = n) }
        val s = state.value
        if (s.terminals.size <= n) return
        val keep = s.terminals.take(n).toMutableList()
        s.terminal?.let { f -> if (keep.none { it === f }) keep[keep.lastIndex] = f }
        detach(s.terminals.filter { t -> keep.none { it === t } })
    }

    /** 断开并关掉一个终端（菜单里的「断开」、断了以后的「关闭」；会话在电脑上照常运行）：手机上回到列表，平板分栏里拿掉那一格 */
    fun closeTerminal(t: TerminalSession) {
        if (state.value.terminals.any { it === t }) detach(listOf(t))
    }

    /**
     * 断开这几个终端（会话在电脑上照常运行），拿掉：正在用的在里面时，平板分栏换成剩下的头一格，手机上回到列表（回到列表就接着定时查）。
     * 之后的头一次查列表等一会儿（settleUntil，fetch 里等）：马上查的话服务器可能还没看到这一头断开，列表上还算着这台手机的那一处接入
     * （「另有 1 处接入」）；结束了的会话也是那时不再列。平板分栏时列表一直在查，这里另查一次
     */
    private fun detach(gone: List<TerminalSession>) {
        if (gone.isEmpty()) return
        for (t in gone) t.close()
        settleUntil = System.nanoTime() + DETACH_SETTLE_MS * 1_000_000
        mutable.update { s ->
            val left = s.terminals.filter { t -> gone.none { it === t } }
            val f = s.terminal
            val focused = if (f != null && gone.any { it === f }) (if (s.wide) left.firstOrNull() else null) else f
            val n = s.copy(terminals = left, terminal = focused)
            if (n.viewingTerminal) n else n.copy(terminalFullScreen = false)
        }
        if (state.value.wide) refresh()
        updatePolling()
        syncFill()
    }

    /** 全屏显示看着的终端，或者退出全屏。没在看终端时不能全屏 */
    fun setTerminalFullScreen(on: Boolean) {
        mutable.update { it.copy(terminalFullScreen = on && it.viewingTerminal) }
        syncFill()
    }

    /**
     * 接着键盘时按了快捷键（KeyCommand，MainActivity 已经看过能不能用）：设置是 MainActivity 打开的那一页，这里不管；换页时回到底下那几页
     * 也是 MainActivity 管
     */
    fun run(c: KeyCommand) {
        when (c) {
            KeyCommand.Settings -> Unit
            KeyCommand.Refresh -> refresh()
            KeyCommand.NextTerminal -> cycleTerminals(1)
            KeyCommand.PreviousTerminal -> cycleTerminals(-1)
            KeyCommand.FullScreen -> toggleTerminalFullScreen()
            KeyCommand.Tutorial -> guide.openTutorial()
            else -> c.tab?.let { setTab(it) }
        }
    }

    /** 终端的菜单、接着键盘时的快捷键：全屏显示 / 退出全屏 */
    fun toggleTerminalFullScreen() = setTerminalFullScreen(!state.value.terminalFullScreenShown)

    /**
     * 全屏显示着的终端（手机上那一个，平板分栏里的每一格）叫会话照这块屏幕排（PROTOCOL 9.3「全屏」）：铺得满，不管电脑上的终端画不画得下；
     * 退出全屏、切到后台了照旧。只看的不叫（TerminalSession.fill）
     */
    private fun syncFill() {
        val s = state.value
        val on = s.terminalFullScreenShown && foreground
        for (t in s.terminals) t.fill(on)
    }

    /**
     * Root 照窗口设（平板上够宽：ui 的 isWide）：变宽时盖在上面看着的那个放进分栏（就它一格），换到「远程会话」；变窄时只留正在用的那一格
     * （盖在上面接着看），别的几格断开；人在别的页时一个都不留（换页时已经断开了）
     */
    fun setWide(on: Boolean) {
        val s = state.value
        if (s.wide == on) return
        if (on) {
            mutable.update { it.copy(wide = true) }
            if (s.terminal != null) setTab(AppTab.Sessions)
        } else {
            val keep = if (s.tab == AppTab.Sessions) s.terminal ?: s.terminals.firstOrNull() else null
            mutable.update { it.copy(wide = false) }
            detach(s.terminals.filter { it !== keep })
            if (state.value.terminal !== keep) mutable.update { it.copy(terminal = keep) }
        }
        updatePolling()
        syncFill()
    }

    // ---- 新建会话（远程启动）

    /** 打开「新建会话」那一页（会话列表里那一行、账号页里的按钮）；null 是关掉它：还在等回话的照样等，起来了打开它的终端 */
    fun openLaunch(t: LaunchTarget?) = mutable.update { it.copy(launchFor = t) }

    /**
     * 「新建会话」那一页点了「启动」：在 App 这里等回话（那一页关了也照样等，见 launching），没起成的原因交给那一页；那一页已经关了的
     * 弹出来说（和 Mac App 的 startRemoteLaunch 一样）。选的项目用不了了：再问一遍能选哪些
     */
    fun startLaunch(
        t: LaunchTemplate,
        peer: Peer,
        account: LaunchAccount?,
        dir: String?,
        line: String?,
        review: Boolean = false,
        grant: String? = null,
    ) {
        if (peer.pid in state.value.launching) return
        mutable.update { it.copy(launching = it.launching + peer.pid, launchFailure = it.launchFailure - peer.pid) }
        val b = backend
        scope.launch {
            val why = launch(t, peer, account, dir, line, review, grant)
            if (b !== backend) return@launch
            mutable.update { it.copy(launching = it.launching - peer.pid) }
            if (why == null) return@launch
            if (state.value.launchFor?.peer?.pid == peer.pid) {
                mutable.update { it.copy(launchFailure = it.launchFailure + (peer.pid to why.second)) }
                if (dir != null && (why.first == "bad_dir" || why.first == "no_dir")) loadProjects(peer)
            } else {
                showToast("没能在「" + peer.name + "」上新建会话：" + why.second, Toast.Style.Warning)
            }
        }
    }

    /** 远程启动风控拦截确认：选了放行方式（grant != null）带上授权重新请电脑启动；选了不启动（null）只收起确认框 */
    fun answerLaunchRisk(ask: LaunchRiskAsk, grant: String?) {
        mutable.update { it.copy(launchRiskAsk = null) }
        if (grant == null) return
        when (val w = ask.what) {
            is LaunchWhat.Template -> startLaunch(w.template, ask.peer, w.account, w.dir, w.line, ask.review, grant)
            is LaunchWhat.Session -> startResume(w.past, w.account, ask.review, grant)
        }
    }

    /** 「新建会话」那一页换了选择：上次没起成的原因不说了 */
    fun clearLaunchFailure(peer: Peer) = mutable.update { if (peer.pid in it.launchFailure) it.copy(launchFailure = it.launchFailure - peer.pid) else it }

    /** 问那台电脑起会话时能选哪些项目（要进它的启动器，几秒钟）：「新建会话」里选了要选项目的模板、点了「重新读取」、下拉、选的那个用不了了时 */
    fun loadProjects(peer: Peer) {
        scope.launch { fetchProjects(peer) }
    }

    /** 同上，等到问完。问到的换掉上次的；没问到的记下原因，上次的留着 */
    internal suspend fun fetchProjects(peer: Peer) {
        val l = state.value.launcher(peer) ?: return
        val pid = peer.pid
        if (pid in state.value.projectsAsking) return
        mutable.update { it.copy(projectsAsking = it.projectsAsking + pid, projectsFailure = it.projectsFailure - pid) }
        val b = backend
        joinGap(peer)
        val r = withContext(Dispatchers.IO) {
            try {
                b.projects(peer, l)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ProjectsResult.Failed((e as? RemoteFailure) ?: RemoteFailure("error"))
            }
        }
        if (b !== backend) return // 中途切了演示
        val why = when (r) {
            is ProjectsResult.Listed -> null
            is ProjectsResult.Refused -> Texts.projectsFailure(r.code, r.text)
            is ProjectsResult.Failed -> Texts.projectsUnreached(r.failure.code)
        }
        mutable.update {
            it.copy(
                projectsAsking = it.projectsAsking - pid,
                projects = if (r is ProjectsResult.Listed) it.projects + (pid to r.projects) else it.projects,
                projectsFailure = if (why != null) it.projectsFailure + (pid to why) else it.projectsFailure,
            )
        }
        // 不让启动了、授权目录都没了、启动器不在了：列表过时了
        val code = (r as? ProjectsResult.Refused)?.code ?: (r as? ProjectsResult.Failed)?.failure?.code
        if (code in setOf("denied", "no_roots", "no_session", "nohost")) refresh()
    }

    /**
     * 请那台电脑照模板起一个会话（多大见 TerminalGrid）；account：挑的账号（那台电脑的 cca 让挑时，见 LaunchSheet；旧版的 cca 是 null：用模板
     * 自己定的）；dir：选的项目（要选的模板才有）；review：打开并行评审（那台电脑说能打开时：LauncherInfo.reviewerFor）。起来了：关掉「新建会话」
     * 那一页，打开新会话的终端（fresh：服务器上可能还没有它），回 null；没起成：回原因码和要说的那句话，列表过时了的（LAUNCH_STALE，
     * 启动器不在了）顺手刷新
     */
    internal suspend fun launch(
        t: LaunchTemplate,
        peer: Peer,
        account: LaunchAccount?,
        dir: String?,
        line: String?,
        review: Boolean = false,
        grant: String? = null,
    ): Pair<String, String>? {
        val l = state.value.launcher(peer) ?: return "no_session" to Texts.launchUnreached("no_session")
        val b = backend
        val r = askLauncher(peer) { cols, rows -> b.launch(peer, l, t, account, dir, cols, rows, line, review, grant) }
        if (b !== backend) return null // 中途切了演示
        return when (r) {
            is LaunchResult.Launched -> {
                val info = SessionInfo(l.info.machine, t.tool, account?.name ?: t.account, dir ?: t.dir, nowEpoch(), false, account?.aid ?: t.aid)
                mutable.update { if (it.launchFor?.peer?.pid == peer.pid) it.copy(launchFor = null) else it }
                openFresh(r.sid, info, peer)
                null
            }
            is LaunchResult.RiskConfirm -> {
                mutable.update { it.copy(launchRiskAsk = LaunchRiskAsk(peer, LaunchWhat.Template(t, account, dir, line), review, r.prompt)) }
                null
            }
            is LaunchResult.Refused -> {
                if (r.code in LAUNCH_STALE) refresh()
                r.code to Texts.launchFailure(r.code, r.text, picked = account != null, project = dir != null)
            }
            is LaunchResult.Failed -> {
                val code = r.failure.code
                if (code == "no_session" || code == "nohost") refresh()
                code to Texts.launchUnreached(code)
            }
        }
    }

    /** 请那台电脑的启动器（远程启动、续接会话）：离上一次进它的启动器隔一会儿，新会话的大小见 TerminalGrid */
    private suspend fun askLauncher(peer: Peer, ask: (cols: Int, rows: Int) -> LaunchResult): LaunchResult {
        val (cols, rows) = grid.forLaunch
        joinGap(peer)
        return withContext(Dispatchers.IO) {
            try {
                ask(cols, rows)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                LaunchResult.Failed((e as? RemoteFailure) ?: RemoteFailure("error"))
            }
        }
    }

    /** 那台电脑刚起来的会话（远程启动、续接会话）：打开它的终端（fresh：服务器上可能还没有它） */
    private fun openFresh(sid: String, info: SessionInfo, peer: Peer) {
        mutable.update { it.copy(scheduleRunFor = null) } // 在一次定时任务的详情里点的：那一页收起来，不盖着终端
        val b = backend
        val s = TerminalSession(b, peer, RemoteSession(sid, info, online = true, viewers = 0), false, scope, fresh = true, grid = grid, notes = notifier)
        present(s)
        // 起的时候还不知道宿主给这个会话的说明（能不能在手机上结束：说明里的 end）：接上以后查一次列表（看着终端时不定时查）
        scope.launch {
            for (i in 0 until 90) {
                if (s.isOpen || s.isClosed) break
                delay(500)
            }
            if (s.isOpen && b === backend) fetch()
        }
    }

    // ---- 续接以前的会话（「会话与评审」里点的；Mac App 在终端里续接，这里请电脑的启动器）

    /** 点了「续接」、选了换成的账号：在 App 这里等回话，起来了打开它的终端，没起成在底下的提示里说 */
    fun startResume(s: PastSession, account: AccountStatus? = null, review: Boolean = false, grant: String? = null) {
        val pid = s.peer.pid
        if (pid in state.value.launching) return
        mutable.update { it.copy(launching = it.launching + pid, resuming = it.resuming + (pid to s.resume.id)) }
        val b = backend
        scope.launch {
            val why = resume(s, account, review, grant)
            if (b !== backend) return@launch
            mutable.update { it.copy(launching = it.launching - pid, resuming = it.resuming - pid) }
            if (why != null) showToast("没能续接「" + s.peer.name + "」上的会话：" + why.second, Toast.Style.Warning)
        }
    }

    /** 请那台电脑接着以前的一个会话再起一次：account 是换成的账号，null 是它原来的；文件夹、参数由那台电脑照记录定。回的同 launch */
    internal suspend fun resume(s: PastSession, account: AccountStatus? = null, review: Boolean = false, grant: String? = null): Pair<String, String>? {
        val l = state.value.resumer(s.peer) ?: return "no_session" to Texts.resumeUnreached("no_session")
        val b = backend
        val r = askLauncher(s.peer) { cols, rows -> b.resume(s.peer, l, s.resume.id, account?.id, cols, rows, review, grant) }
        if (b !== backend) return null // 中途切了演示
        return when (r) {
            is LaunchResult.Launched -> {
                val who = account ?: state.value.resumeAccount(s)
                val info = SessionInfo(l.info.machine, s.tool, who?.name ?: "", s.dir ?: "", nowEpoch(), false, who?.aid ?: "", topic = s.topic ?: "")
                openFresh(r.sid, info, s.peer)
                null
            }
            is LaunchResult.RiskConfirm -> {
                mutable.update { it.copy(launchRiskAsk = LaunchRiskAsk(s.peer, LaunchWhat.Session(s, account), review, r.prompt)) }
                null
            }
            is LaunchResult.Refused -> {
                if (r.code in RESUME_STALE) refresh()
                r.code to Texts.resumeFailure(r.code, r.text, picked = account != null)
            }
            is LaunchResult.Failed -> {
                val code = r.failure.code
                if (code == "no_session" || code == "nohost") refresh()
                code to Texts.resumeUnreached(code)
            }
        }
    }

    // ---- 远程管理

    /**
     * 请那台电脑做一样（远程管理）：在 App 这里等回话（那一页关了也照样等），结果在底下的提示里说；要先同意的（重置额度、删除账号）弹出来问。
     * 做完了、开始做了的过一会儿多查几次列表：电脑做完会马上放一轮账号的状态（放上来要几秒）。和 Mac App 里点的是同一条 cca 命令
     */
    fun manage(op: ManageOp, peer: Peer) {
        state.value.manageBlocked(peer)?.let {
            showToast(it, Toast.Style.Warning)
            return
        }
        val l = state.value.listing(peer)?.launcher ?: return
        mutable.update { it.copy(managingOps = it.managingOps + (peer.pid to op)) }
        val b = backend
        val account = manageAccountName(op, peer)
        // 恢复默认别名：选的那个 Team 给的（做完了照它说改回了谁给的什么）
        val teamAlias = (op as? ManageOp.TeamAlias)?.let { o ->
            state.value.status(peer)?.accounts?.firstOrNull { it.id == o.account }?.teamAliases?.firstOrNull { it.id == o.team }
        }
        scope.launch {
            joinGap(peer)
            val r = withContext(Dispatchers.IO) {
                try {
                    b.manage(peer, l, op)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    ManageResult.Failed((e as? RemoteFailure) ?: RemoteFailure("error"))
                }
            }
            if (b !== backend) return@launch // 中途切了演示
            mutable.update { it.copy(managingOps = it.managingOps - peer.pid) }
            noteMark(op, peer, r)
            when (r) {
                is ManageResult.Done -> {
                    noteRelay(op, peer, r.text)
                    showToast(Texts.manageDone(op, peer.name, account, teamAlias, r.text), Toast.Style.Success)
                    // 还排着几个要标的（套餐、来源）：都标完了再多查几次
                    if (markQueue.none { it.pid == peer.pid }) followUp(2_000, 8_000)
                }
                ManageResult.Pending -> {
                    noteRelay(op, peer, "")
                    // 模型检测要几分钟：先记下请了（账号页那一节说「正在检测」，等到新的结论为止；那一句弹出来时已经记着），过几分钟多查几次
                    if (op is ManageOp.Fingerprint) {
                        mutable.update { it.copy(fingerprintAsks = it.fingerprintAsks + (peer.pid + "/" + op.account to nowEpoch())) }
                    }
                    showToast(Texts.managePending(op, peer.name), Toast.Style.Info)
                    if (op is ManageOp.Fingerprint) followUp(15_000, 40_000, 120_000, 240_000, 420_000) else followUp(15_000, 40_000)
                }
                is ManageResult.Consent -> {
                    val ask = when {
                        r.item == "reset_credit" && op is ManageOp.Reset && !op.granted ->
                            ManageAsk(peer, ManageOp.Reset(op.account, true), r.title, r.question, r.detail)
                        // 删除 Team 不再分配的账号：和电脑上的 cca rm 一样先问（默认不删），同意了带着同意再请一次（启动器自己算这个账号的范围）
                        r.item == "dropped_delete" && op is ManageOp.TeamDropped && op.choice == DroppedChoice.Delete(false) ->
                            ManageAsk(peer, ManageOp.TeamDropped(op.account, DroppedChoice.Delete(true)), r.title, r.question, r.detail, confirm = "删除")
                        // 电脑上的 cca 列出的要改的那张单子：同意了带着它的编号再请一次（单子变了的话电脑回 changed）
                        r.item == "alias_reset" && op is ManageOp.TeamAliasAll && op.scope == null && r.scope.isNotEmpty() ->
                            ManageAsk(peer, ManageOp.TeamAliasAll(op.team, r.scope), r.title, r.question, r.detail, confirm = "改回", destructive = false)
                        // 用一份备份换掉账号浏览器现在的资料：和电脑上的 cca 一样先问（默认恢复：现在的先自动备份一份，换错了还能换回来），同意了带着
                        // 同意再请一次（启动器自己算这个账号和这一份备份的范围）
                        r.item == "browser_restore" && op is ManageOp.BrowserRestore && !op.granted ->
                            ManageAsk(peer, ManageOp.BrowserRestore(op.account, op.backup, true), r.title, r.question, r.detail, confirm = "恢复", destructive = false)
                        // 浏览器改用 Team 定的配置、换回电脑自己原来的：网站会当成换了一台电脑，和电脑上的 cca 一样先问，同意了带着同意再请一次
                        r.item == "browser_config" && op is ManageOp.BrowserConfig && !op.granted ->
                            ManageAsk(peer, ManageOp.BrowserConfig(op.account, op.team, true), r.title, r.question, r.detail, confirm = "更换", destructive = false)
                        // 给浏览器指定机型和系统：同上（电脑说清楚换成什么样、哪几台跟着换）
                        r.item == "browser_config" && op is ManageOp.BrowserPick && !op.granted ->
                            ManageAsk(peer, op.copy(granted = true), r.title, r.question, r.detail, confirm = "更换", destructive = false)
                        else -> null
                    }
                    if (ask != null) mutable.update { it.copy(manageAsk = ask) } else showToast(Texts.manageFailure(op, "host_consent", ""), Toast.Style.Warning)
                }
                is ManageResult.Refused -> {
                    // 列表过时了的（账号没了、变了，不让管理了）顺手刷新
                    if (r.code in MANAGE_STALE) refresh()
                    // 一键备份、全部同步有没做成的：别的账号做好了，等电脑放上来
                    if (r.code == "browser_backup_part" || r.code == "browser_sync_part") followUp(2_000, 8_000)
                    showToast(Texts.manageFailure(op, r.code, r.text), Toast.Style.Warning)
                }
                is ManageResult.Failed -> {
                    val code = r.failure.code
                    if (code == "no_session" || code == "nohost") refresh()
                    showToast(Texts.manageUnreached(code), Toast.Style.Warning)
                }
            }
            nextMark(peer)
        }
    }

    // 「Claude 墓碑」页的分组，标记套餐、来源、属于哪个 Team（iPhone 的同名几个，Mac App 的 markCemetery）

    /** 「分组对比」换一种分法：从全部的看起 */
    fun setCemeteryAxis(a: HostCemetery.Axis) = mutable.update { if (it.cemeteryAxis == a) it else it.copy(cemeteryAxis = a, cemeteryGroupID = null) }

    /** 整页只看哪一组；null 是全部账号 */
    fun setCemeteryGroup(id: String?) = mutable.update { it.copy(cemeteryGroupID = id) }

    /** 截图用的（TestDriver）：那一页一出来就滚到哪一节；页面滚过了自己清掉 */
    fun setCemeteryScroll(to: String?) = mutable.update { it.copy(cemeteryScroll = to) }

    /**
     * 标一个 Claude 账号的套餐、来源、是不是配对的这个 Team 给的；account 是它在「Claude 墓碑」页上的编号，value 空的是清掉标记。电脑一次只做一样、
     * 同一台手机两次要隔几秒（joinGap）：接着标几个的排着队，一个一个请，不用等上一个
     */
    fun markCemetery(account: String, item: HostCemetery.MarkItem, value: String, p: Peer) {
        val mark = CemeteryMark(p.pid, account, item)
        mutable.update { it.copy(cemeteryMarks = it.cemeteryMarks + (mark to CemeteryMarked(value))) }
        if (mark !in markQueue) markQueue += mark
        nextMark(p)
    }

    /** 那台电脑没在做别的了：请排着队的下一个 */
    private fun nextMark(p: Peer) {
        val s = state.value
        if (s.managingOps.containsKey(p.pid)) return
        val mark = markQueue.firstOrNull { it.pid == p.pid } ?: return
        val m = s.cemeteryMarks[mark] ?: return
        val why = s.manageOffline(p)
        if (why != null) {
            dropMarks(p)
            showToast(why, Toast.Style.Warning)
            return
        }
        markQueue -= mark
        manage(ManageOp.RiskMark(mark.account, mark.item, m.value), p)
    }

    /** 标的那一项有结果了：标好的记下时候，没标成的不照它显示了。连不上电脑的，后面排着的也不标了 */
    private fun noteMark(op: ManageOp, p: Peer, r: ManageResult) {
        if (op !is ManageOp.RiskMark) return
        val mark = CemeteryMark(p.pid, op.account, op.item)
        val again = mark in markQueue // 又改了主意、还排着的先不算
        when (r) {
            is ManageResult.Done, ManageResult.Pending -> if (!again) {
                mutable.update { s -> s.cemeteryMarks[mark]?.let { s.copy(cemeteryMarks = s.cemeteryMarks + (mark to it.copy(done = nowEpoch()))) } ?: s }
            }
            is ManageResult.Failed -> dropMarks(p)
            is ManageResult.Refused, is ManageResult.Consent -> if (!again) mutable.update { it.copy(cemeteryMarks = it.cemeteryMarks - mark) }
        }
    }

    private fun dropMarks(p: Peer) {
        markQueue.removeAll { it.pid == p.pid }
        mutable.update { s -> s.copy(cemeteryMarks = s.cemeteryMarks.filter { (k, m) -> k.pid != p.pid || m.done != null }) }
    }

    /**
     * 一起恢复默认别名（Mac App「共享与同步」的「恢复默认别名…」，cca team reset-aliases）：这台电脑上这台手机看得到的、Team 给了别名的账号
     * 都改回 Team 给的，以后跟着 Team 改。有账号在几个 Team 里都有别名时先问优先用哪个 Team 的（和电脑上的 cca 问的一样）；要改哪些由电脑上的
     * cca 列出来、在这里问过才改（manage 收到 alias_reset 的同意）
     */
    fun resetAllAliases(peer: Peer) {
        val st = state.value.status(peer) ?: return
        val multi = st.accounts.filter { it.teamAliases.size >= 2 }
        if (multi.isEmpty()) {
            manage(ManageOp.TeamAliasAll(null, null), peer)
            return
        }
        val teams = ArrayList<AliasResetTeam>()
        for (a in multi) {
            for (t in a.teamAliases) {
                val i = teams.indexOfFirst { it.id == t.id }
                if (i >= 0) teams[i] = teams[i].copy(count = teams[i].count + 1) else teams += AliasResetTeam(t.id, t.name, 1)
            }
        }
        val who = multi.take(3).joinToString("、") { Texts.toolName(it.tool) + " 账号 " + it.name } + (if (multi.size > 3) "等" else "")
        mutable.update { it.copy(aliasResetAsk = AliasResetAsk(peer, teams, Texts.aliasTeamsMessage(multi.size, who))) }
    }

    /** 优先用哪个 Team 给的别名：选了一个照它一起恢复（电脑上的 cca 列出要改的，再问一次），取消（null）就算了 */
    fun answerAliasTeams(ask: AliasResetAsk, team: String?) {
        mutable.update { it.copy(aliasResetAsk = null) }
        if (team != null) manage(ManageOp.TeamAliasAll(team, null), ask.peer)
    }

    /** 电脑上问的那一句答了：同意了照它问的再请一次（这一次带着同意：启动器自己算这个账号的范围），不同意就算了 */
    fun answer(ask: ManageAsk, yes: Boolean) {
        mutable.update { it.copy(manageAsk = null) }
        if (yes) manage(ask.op, ask.peer)
    }

    /** 打开「调整顺序」那一页；null 是关掉 */
    fun openReorder(t: ReorderTarget?) = mutable.update { it.copy(reorderFor = t) }

    /** 打开「机型和系统」那一页；null 是关掉 */
    fun openBrowserPick(t: BrowserPickTarget?) = mutable.update { it.copy(browserPickFor = t) }

    /** 提示里说的账号名字（改别名、恢复默认别名、重置额度、时区跟出口、Team 不再分配的、检测模型、浏览器资料、查一个账号的用量）：手机上看到的那个 */
    /** 代理中转的几样做完了：测出来的延迟记下（「代理中转」那一块照着写）；换了中转、优选 IP 的，以前测的不算数了 */
    private fun noteRelay(op: ManageOp, p: Peer, text: String) {
        val place = when (op) {
            is ManageOp.RelayTest -> op.place
            is ManageOp.RelayUse -> op.place
            is ManageOp.RelayPrefer -> op.place
            is ManageOp.RelaySpeed -> op.place
            is ManageOp.RelayIPs -> op.place
            else -> return
        }
        val key = p.pid + "|" + place.raw
        val said = if (op is ManageOp.RelayTest) Texts.nonEmpty(text) else null
        mutable.update { it.copy(relayTested = if (said != null) it.relayTested + (key to said) else it.relayTested - key) }
    }

    /** 提示里说的账号名字：手机上看到的那个；补标记为已封号、标记套餐和来源的在「Claude 墓碑」页上 */
    private fun manageAccountName(op: ManageOp, p: Peer): String? {
        val id = when (op) {
            is ManageOp.Usage -> op.account
            is ManageOp.Rename -> op.account
            is ManageOp.Reset -> op.account
            is ManageOp.TeamAlias -> op.account
            is ManageOp.ExitTz -> op.account
            is ManageOp.TeamDropped -> op.account
            is ManageOp.Fingerprint -> op.account
            is ManageOp.BrowserBackup -> op.account
            is ManageOp.BrowserRestore -> op.account
            is ManageOp.BrowserConfig -> op.account
            is ManageOp.BrowserPick -> op.account
            is ManageOp.BrowserKernel -> op.account
            is ManageOp.BrowserSync -> op.account
            is ManageOp.BrowserSyncNow -> op.account
            is ManageOp.Reviewer -> op.account
            is ManageOp.ReviewerKnob -> op.account
            is ManageOp.RiskBan -> op.account
            is ManageOp.RiskUnbanAccount -> op.account
            is ManageOp.RiskMark -> op.account
            else -> null
        } ?: return null
        val st = state.value.status(p) ?: return null
        val gone = st.cemetery?.let { it.tombs + it.retired }.orEmpty()
        val name = st.accounts.firstOrNull { it.id == id }?.name ?: gone.firstOrNull { it.id == id }?.name
        return name?.let { Texts.nonEmpty(it) }
    }

    /** 隔几秒多查几次列表（delays：从现在算起的毫秒数） */
    private fun followUp(vararg delays: Long) {
        val b = backend
        scope.launch {
            var waited = 0L
            for (d in delays) {
                delay(d - waited)
                waited = d
                if (b !== backend) return@launch
                fetch()
            }
        }
    }

    /** 同一台手机两次进同一个启动器要隔 3 秒（启动器的 JOIN_GAP）：不够就先等一会儿（远程启动、远程管理都经它） */
    private suspend fun joinGap(p: Peer) {
        // 先占下自己进的时候再等：几样一起请（看板、远程管理）时一个接一个隔开，不会等完了同时进
        val now = System.nanoTime()
        val at = launcherJoined[p.pid]?.let { maxOf(now, it + JOIN_GAP_MS * 1_000_000) } ?: now
        launcherJoined[p.pid] = at
        val wait = (at - now) / 1_000_000
        if (wait > 0) delay(wait)
    }

    // ---- 定时任务（Schedule.kt；iPhone AppModel 的同名几个，Mac App「远程会话」页的「定时任务」）

    /** 看得见「定时任务」：平板分栏时列表一直在旁边，看着终端也算 */
    private val scheduleVisible: Boolean
        get() {
            val s = state.value
            return foreground && s.tab == AppTab.Sessions && s.remoteModeShown == RemoteMode.Schedule && (s.terminal == null || s.wide)
        }

    /** 看得见时跟着列表一起要（fetch）；刚换过来的马上要 */
    private fun followSchedules() {
        if (!scheduleVisible) return
        val s = state.value
        val now = nowEpoch()
        for (p in s.peers) {
            if (!s.hasSchedule(p) || !s.manageable(p)) continue
            val live = s.schedules[p.pid]?.runs?.any { it.live } == true
            val at = s.schedulesAt[p.pid]
            if (at != null && now - at < (if (live) SCHEDULE_LIVE_S else SCHEDULE_EVERY_S)) continue
            loadSchedule(p)
        }
    }

    fun loadSchedule(p: Peer) {
        scope.launch { fetchSchedule(p) }
    }

    /** 「定时任务」下拉：列表和各台电脑的定时任务都再问一遍 */
    suspend fun refreshSchedules() {
        fetch()
        val s = state.value
        coroutineScope {
            for (p in s.peers) if (s.hasSchedule(p) && s.manageable(p)) launch { fetchSchedule(p) }
        }
    }

    /** 要一台电脑的定时任务。没要到的记下原因，上次要到的照样留着 */
    suspend fun fetchSchedule(p: Peer) {
        val pid = p.pid
        val s = state.value
        if (pid in s.schedulesAsking) return
        val l = s.listing(p)?.launcher?.takeIf { it.info.canManage && it.usable }
        if (l == null) {
            scheduleAnswered(pid, s.manageOffline(p))
            return
        }
        mutable.update { it.copy(schedulesAsking = it.schedulesAsking + pid) }
        val ask = ScheduleAsk.Listed(s.schedules[pid]?.digest)
        val r = scheduleOp(p, l, ask) ?: return // 中途切了演示
        mutable.update { it.copy(schedulesAsking = it.schedulesAsking - pid) }
        scheduleAnswered(pid, null)
        val doc = (r as? ScheduleReply.Done)?.schedule
        if (doc != null) take(doc, p) else scheduleWhy(ask, r, p)?.let { why -> mutable.update { it.copy(scheduleFailures = it.scheduleFailures + (pid to why)) } }
    }

    /** 记下这一次问过了（没问到的原因，问到了的是 null） */
    private fun scheduleAnswered(pid: String, why: String?) = mutable.update {
        it.copy(
            schedulesAt = it.schedulesAt + (pid to nowEpoch()),
            scheduleFailures = if (why != null) it.scheduleFailures + (pid to why) else it.scheduleFailures - pid,
        )
    }

    /** 换成新的一份；正开着的那一次运行变了的，全文再要一次 */
    private fun take(doc: HostSchedule, p: Peer) {
        val old = state.value.schedules[p.pid]
        mutable.update { it.copy(schedules = it.schedules + (p.pid to doc)) }
        scheduleAnswered(p.pid, null)
        val page = state.value.scheduleRunFor?.takeIf { it.peer.pid == p.pid } ?: return
        val now = doc.run(page.run.id)
        if (now != null && now != old?.run(page.run.id)) loadScheduleRun(page.key)
    }

    /** 请那台电脑做定时任务的一样（在 IO 上等它回话；出了错当没等到）；中途切了演示是 null */
    private suspend fun scheduleOp(p: Peer, l: HostLauncher, ask: ScheduleAsk): ScheduleReply? {
        val b = backend
        joinGap(p)
        val r = withContext(Dispatchers.IO) {
            try {
                b.schedule(p, l, ask)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ScheduleReply.Failed((e as? RemoteFailure) ?: RemoteFailure("error"))
            }
        }
        return if (b === backend) r else null
    }

    /** 没做成的原因；列表过时了的（任务、运行、模板没了，不让管理、不让启动了）顺手刷新。做成了的是 null */
    private fun scheduleWhy(ask: ScheduleAsk, r: ScheduleReply, p: Peer): String? =
        when (r) {
            is ScheduleReply.Refused -> {
                if (r.code in setOf("no_template", "no_account", "denied", "no_launch")) refresh()
                if (r.code in setOf("no_task", "no_run", "no_launch")) mutable.update { it.copy(schedulesAt = it.schedulesAt - p.pid) }
                Texts.scheduleFailure(ask, r.code, r.text)
            }
            is ScheduleReply.Failed -> {
                val code = r.failure.code
                if (code == "no_session" || code == "nohost") refresh()
                Texts.manageUnreached(code)
            }
            is ScheduleReply.Consent -> Texts.manageFailure(ManageOp.Schedule(ask), "host_consent", "")
            ScheduleReply.Same, is ScheduleReply.Done, is ScheduleReply.Run, is ScheduleReply.Picked, ScheduleReply.Pending -> null
        }

    /**
     * 请那台电脑改（打开、关掉、现在就跑、删除、合并、不要了）：和别的远程管理一样一次一样，结果在底下的提示里说。page：在一次运行的详情那一页上点的
     * （ScheduleRunPage.key），cca 要先问的在那一页上问
     */
    fun schedule(ask: ScheduleAsk, p: Peer, page: Long? = null) {
        val s = state.value
        s.manageBlocked(p)?.let {
            showToast(it, Toast.Style.Warning)
            return
        }
        val l = s.listing(p)?.launcher ?: return
        mutable.update { it.copy(managingOps = it.managingOps + (p.pid to ManageOp.Schedule(ask))) }
        scope.launch {
            val r = scheduleOp(p, l, ask) ?: return@launch // 中途切了演示
            mutable.update { it.copy(managingOps = it.managingOps - p.pid) }
            if (r is ScheduleReply.Done) {
                scheduleDone(ask, r.text, r.schedule, p, soon = r.started != null)
            } else if (r is ScheduleReply.Pending) {
                showToast(Texts.managePending(ManageOp.Schedule(ask), p.name), Toast.Style.Info)
                scheduleSoon(p, 8_000, 20_000)
            } else if (r is ScheduleReply.Consent && page != null && scheduleRun(page) != null) {
                updateScheduleRun(page) { it.copy(ask = ScheduleDropAsk(r.title, r.question, r.detail)) }
            } else {
                scheduleWhy(ask, r, p)?.let { showToast(it, Toast.Style.Warning) }
                if (state.value.schedulesAt[p.pid] == null) loadSchedule(p)
            }
            nextMark(p)
        }
    }

    /** 做完了：换成新的一份，底下说一句；现在就跑的过一会儿再看几次（会话要几秒才起来） */
    private fun scheduleDone(ask: ScheduleAsk, text: String, doc: HostSchedule?, p: Peer, soon: Boolean) {
        if (doc != null) take(doc, p) else loadSchedule(p)
        // 同一台电脑的别的配对手里的那一份旧了
        val shelf = state.value.scheduleShelves.firstOrNull { x -> x.peers.any { it.pid == p.pid } }
        val others = shelf?.peers.orEmpty().map { it.pid }.filter { it != p.pid }
        if (others.isNotEmpty()) mutable.update { it.copy(schedulesAt = it.schedulesAt - others.toSet()) }
        followSchedules()
        showToast(Texts.manageDone(ManageOp.Schedule(ask), p.name, null, null, text), Toast.Style.Success)
        if (soon) scheduleSoon(p, 5_000, 15_000)
    }

    /** 过几秒再要几次（delays：从现在算起的毫秒数）；多出来、结束了的会话列表里也看得到 */
    private fun scheduleSoon(p: Peer, vararg delays: Long) {
        val b = backend
        scope.launch {
            var waited = 0L
            for (d in delays) {
                delay(d - waited)
                waited = d
                if (b !== backend || !(scheduleVisible || state.value.scheduleRunFor != null)) return@launch
                fetchSchedule(p)
                fetch()
            }
        }
    }

    /** 打开「新建定时任务」：preset 是照着加的现成任务，自己写的是 null。先选上头一个合适的模板（和 Mac App 一样：话照它的工具填好），可以换 */
    fun newScheduleTask(preset: SchedulePreset?, p: Peer) {
        val s = state.value
        val l = s.launcher(p)
        if (l == null) {
            showToast(Texts.scheduleViewOnly, Toast.Style.Warning)
            return
        }
        val d = ScheduleDraft.of(++pageSeq, p, preset = preset)
        openDraft(s.scheduleTemplates(d, l).firstOrNull()?.let { d.choose(it) } ?: d)
    }

    /** 打开「修改定时任务」 */
    fun editScheduleTask(t: ScheduleTask, p: Peer) {
        val s = state.value
        val d = ScheduleDraft.of(++pageSeq, p, original = t, preset = t.preset?.let { s.schedules[p.pid]?.preset(it) })
        openDraft(s.launcher(p)?.info?.templates?.firstOrNull { it.id == t.template }?.let { d.choose(it) } ?: d)
    }

    private fun openDraft(d: ScheduleDraft) {
        mutable.update { it.copy(scheduleDraft = d, projectsFailure = it.projectsFailure - d.peer.pid) }
        if (d.fixedDir == null && state.value.launcher(d.peer) != null) loadProjects(d.peer)
    }

    fun closeScheduleDraft() = mutable.update { it.copy(scheduleDraft = null) }

    /** 改开着的那一页（填的东西；关掉了、换了一页的不改） */
    fun updateScheduleDraft(key: Long, f: (ScheduleDraft) -> ScheduleDraft) =
        mutable.update { s -> s.scheduleDraft?.takeIf { it.key == key }?.let { s.copy(scheduleDraft = f(it)) } ?: s }

    private fun draft(key: Long): ScheduleDraft? = state.value.scheduleDraft?.takeIf { it.key == key }

    /** 「看看会用哪个」：照选着的模板、现在的额度排一遍（太旧的那台电脑先重新查，要等一会儿）；等着的时候换了模板的，回来的不要 */
    fun loadSchedulePicks(key: Long) {
        val d = draft(key)?.takeIf { !it.picksLoading } ?: return
        val t = d.template ?: return
        val l = state.value.listing(d.peer)?.launcher?.takeIf { it.info.canManage }
        if (l == null) {
            updateScheduleDraft(key) { it.copy(picksError = Texts.manageUnreached("no_session")) }
            return
        }
        updateScheduleDraft(key) { it.copy(picksLoading = true, picksError = null) }
        val ask = ScheduleAsk.Pick(t.id)
        scope.launch {
            val r = scheduleOp(d.peer, l, ask) ?: return@launch
            updateScheduleDraft(key) { it.copy(picksLoading = false) }
            if (draft(key)?.template?.id != t.id) return@launch
            if (r is ScheduleReply.Picked) {
                updateScheduleDraft(key) { it.take(r.pick) }
            } else {
                val why = if (r is ScheduleReply.Pending) Texts.schedulePicksPending else scheduleWhy(ask, r, d.peer) ?: Texts.manageUnreached("timeout")
                updateScheduleDraft(key) { it.copy(picksError = why) }
            }
        }
    }

    /** 存好那一页上的任务。那台电脑说不行时把原因写在那一页上，接着改；存好了关掉那一页、底下说一句 */
    fun saveScheduleTask(key: Long) {
        val d = draft(key)?.takeIf { !it.saving && it.lacks == null } ?: return
        val c = d.change
        if (d.original != null && c == ScheduleChange()) {
            closeScheduleDraft()
            return
        }
        val p = d.peer
        val s = state.value
        s.manageBlocked(p)?.let { why ->
            updateScheduleDraft(key) { it.copy(error = why) }
            return
        }
        val l = s.listing(p)?.launcher ?: return
        val ask = if (d.original != null) ScheduleAsk.Edit(d.original.id, c) else ScheduleAsk.Add(c)
        updateScheduleDraft(key) { it.copy(saving = true, error = null) }
        mutable.update { it.copy(managingOps = it.managingOps + (p.pid to ManageOp.Schedule(ask))) }
        scope.launch {
            val r = scheduleOp(p, l, ask) ?: return@launch // 中途切了演示
            mutable.update { it.copy(managingOps = it.managingOps - p.pid) }
            updateScheduleDraft(key) { it.copy(saving = false) }
            val open = draft(key) != null
            if (r is ScheduleReply.Done) {
                if (open) closeScheduleDraft()
                scheduleDone(ask, r.text, r.schedule, p, soon = false)
            } else if (r is ScheduleReply.Pending) {
                if (open) closeScheduleDraft()
                showToast(Texts.managePending(ManageOp.Schedule(ask), p.name), Toast.Style.Info)
                scheduleSoon(p, 8_000, 20_000)
            } else {
                val why = scheduleWhy(ask, r, p) ?: Texts.manageUnreached("timeout")
                // 那一页已经关了的在底下说
                if (open) updateScheduleDraft(key) { it.copy(error = why) } else showToast(Texts.scheduleNotSaved(d.name) + why, Toast.Style.Warning)
            }
            nextMark(p)
        }
    }

    /** 打开一次运行的详情：先显示列表里的那一份，全文再要一次 */
    fun openScheduleRun(r: ScheduleRun, p: Peer) {
        val page = ScheduleRunPage(++pageSeq, p, r)
        mutable.update { it.copy(scheduleRunFor = page) }
        loadScheduleRun(page.key)
    }

    fun closeScheduleRun() = mutable.update { it.copy(scheduleRunFor = null) }

    private fun scheduleRun(key: Long): ScheduleRunPage? = state.value.scheduleRunFor?.takeIf { it.key == key }

    private fun updateScheduleRun(key: Long, f: (ScheduleRunPage) -> ScheduleRunPage) =
        mutable.update { s -> s.scheduleRunFor?.takeIf { it.key == key }?.let { s.copy(scheduleRunFor = f(it)) } ?: s }

    fun loadScheduleRun(key: Long) {
        scope.launch { fetchScheduleRun(key) }
    }

    /** 要全文（打开时、这一次又变了、下拉）；正在要的时候又要了，这一次回来再要一次。看不到账号的那几次只有列表里的那些 */
    suspend fun fetchScheduleRun(key: Long) {
        val page = scheduleRun(key) ?: return
        if (page.run.hidden) {
            state.value.schedules[page.peer.pid]?.run(page.run.id)?.let { now -> updateScheduleRun(key) { it.take(now) } }
            return
        }
        if (page.loading) {
            updateScheduleRun(key) { it.copy(again = true) }
            return
        }
        updateScheduleRun(key) { it.copy(loading = true) }
        try {
            do {
                updateScheduleRun(key) { it.copy(again = false) }
                val l = state.value.listing(page.peer)?.launcher?.takeIf { it.info.canManage }
                if (l == null) {
                    updateScheduleRun(key) { it.copy(error = Texts.manageUnreached("no_session")) }
                    return
                }
                val ask = ScheduleAsk.Log(page.run.id)
                val r = scheduleOp(page.peer, l, ask) ?: return // 中途切了演示
                if (r is ScheduleReply.Run) {
                    updateScheduleRun(key) { it.take(r.run) }
                } else {
                    scheduleWhy(ask, r, page.peer)?.let { why -> updateScheduleRun(key) { it.copy(error = why) } }
                }
            } while (scheduleRun(key)?.again == true)
        } finally {
            updateScheduleRun(key) { it.copy(loading = false) }
        }
    }

    /** 详情那一页上 cca 问的（不要这些改动了）：同意了带着同意再请一次 */
    fun answerScheduleDrop(key: Long, yes: Boolean) {
        val page = scheduleRun(key) ?: return
        updateScheduleRun(key) { it.copy(ask = null) }
        if (yes) schedule(ScheduleAsk.Drop(page.run.id, granted = true), page.peer, key)
    }

    /** 接着看一次运行的会话（还开着的）：打开它的终端。列表里还没有它的（刚起来）照刚启动的那样接 */
    fun openScheduleSession(r: ScheduleRun, p: Peer) {
        val sid = r.sid ?: return
        closeScheduleRun()
        val s = state.value.listing(p)?.sessions?.firstOrNull { it.sid == sid }
        if (s != null) {
            attach(s, p, readOnly = false)
            return
        }
        openFresh(sid, SessionInfo(p.name, r.tool ?: "", r.accountName ?: "", r.dir ?: "", r.beganEpoch ?: nowEpoch(), false, "", topic = r.name), p)
    }

    // ---- 多账号协作的看板、判别器（Swarm.kt；iPhone AppModel 的同名几个，Mac App「协作」一节的「看板」「判别器…」）

    /** 打开「看板」那一页（领队那一行的长按菜单、右滑的「看板」） */
    fun openBoard(s: RemoteSession, p: Peer) {
        val tag = s.info.swarm ?: return
        if (!state.value.canOpenBoard(s, p)) return
        val page = SwarmBoardPage(++pageSeq, p, tag.id, Texts.sessionName(s))
        mutable.update { it.copy(boardFor = page) }
        loadBoard(page.key)
    }

    fun closeBoard() = mutable.update { it.copy(boardFor = null) }

    /** 改开着的那一页（关掉了、换了一页的不改） */
    private fun updateBoard(key: Long, f: (SwarmBoardPage) -> SwarmBoardPage) =
        mutable.update { s -> s.boardFor?.takeIf { it.key == key }?.let { s.copy(boardFor = f(it)) } ?: s }

    private fun boardPage(key: Long): SwarmBoardPage? = state.value.boardFor?.takeIf { it.key == key }

    /** 领队的说明里这次协作的看板最新一条的编号（领队不在列表里了是 null） */
    private fun boardMark(s: AppState, page: SwarmBoardPage): Long? =
        s.listings[page.peer.pid]?.sessions?.firstOrNull { it.info.swarm?.id == page.swarm && it.info.swarm?.worker == false }?.info?.swarm?.board

    /** 要看板（打开时、领队的说明里看板的编号变了、下拉刷新）：最新的最多 60 条；正在要的时候又要了，这一次回来再要一次 */
    fun loadBoard(key: Long) {
        scope.launch { fetchBoard(key) }
    }

    suspend fun fetchBoard(key: Long) {
        val first = boardPage(key) ?: return
        if (first.loading) {
            updateBoard(key) { it.copy(again = true) }
            return
        }
        updateBoard(key) { it.copy(loading = true) }
        try {
            do {
                updateBoard(key) { it.copy(again = false) }
                val page = boardPage(key) ?: return
                val l = state.value.listing(page.peer)?.launcher?.takeIf { it.info.canManage }
                if (l == null) {
                    updateBoard(key) { it.copy(error = Texts.manageUnreached("no_session")) }
                    return
                }
                val b = backend
                joinGap(page.peer)
                val op = ManageOp.SwarmBoard(page.swarm, null, null)
                val r = swarmAsk(b, page.peer, l, op)
                if (b !== backend) return // 中途切了演示
                updateBoard(key) { x ->
                    when (r) {
                        is SwarmReply.Board -> x.copy(board = r.board, error = null)
                        is SwarmReply.Refused -> x.copy(error = Texts.manageFailure(op, r.code, r.text))
                        is SwarmReply.Failed -> x.copy(error = Texts.manageUnreached(r.failure.code))
                        else -> x.copy(error = Texts.swarmUnreadable)
                    }
                }
            } while (boardPage(key)?.again == true)
        } finally {
            updateBoard(key) { it.copy(loading = false) }
        }
    }

    /** 看板上一条的全文：展开（向电脑要这一条）、收起 */
    fun toggleBoardEntry(key: Long, e: BoardEntry) {
        val page = boardPage(key) ?: return
        if (page.opened.containsKey(e.n)) {
            updateBoard(key) { it.copy(opened = it.opened - e.n) }
            return
        }
        if (!e.full || e.n in page.fetching) return
        val l = state.value.listing(page.peer)?.launcher?.takeIf { it.info.canManage }
        if (l == null) {
            updateBoard(key) { it.copy(fullErrors = it.fullErrors + (e.n to Texts.manageUnreached("no_session"))) }
            return
        }
        updateBoard(key) { it.copy(fetching = it.fetching + e.n, fullErrors = it.fullErrors - e.n) }
        val b = backend
        val op = ManageOp.SwarmBoard(page.swarm, null, e.n)
        scope.launch {
            joinGap(page.peer)
            val r = swarmAsk(b, page.peer, l, op)
            if (b !== backend) return@launch
            updateBoard(key) { x ->
                val y = x.copy(fetching = x.fetching - e.n)
                val failed: String? = when {
                    r is SwarmReply.Entry && r.entry.n == e.n -> null
                    r is SwarmReply.Refused -> Texts.manageFailure(op, r.code, r.text)
                    r is SwarmReply.Failed -> Texts.manageUnreached(r.failure.code)
                    else -> Texts.swarmUnreadable
                }
                if (failed != null) {
                    y.copy(fullErrors = y.fullErrors + (e.n to failed))
                } else {
                    val got = (r as SwarmReply.Entry).entry
                    y.copy(opened = y.opened + (e.n to (Texts.nonEmpty(got.fullText) ?: got.text)))
                }
            }
        }
    }

    /** 打开「判别器」那一页（那台电脑的「⋯」菜单里的「判别器…」） */
    fun openRoute(p: Peer) {
        if (!state.value.canOpenRoute(p)) return
        val page = SwarmRoutePage(++pageSeq, p)
        mutable.update { it.copy(routeFor = page) }
        loadRoute(page.key)
    }

    fun closeRoute() = mutable.update { it.copy(routeFor = null) }

    /** 改开着的那一页（挑模型、挪先后……；关掉了、换了一页的不改） */
    fun updateRoute(key: Long, f: (SwarmRoutePage) -> SwarmRoutePage) =
        mutable.update { s -> s.routeFor?.takeIf { it.key == key }?.let { s.copy(routeFor = f(it)) } ?: s }

    private fun routePage(key: Long): SwarmRoutePage? = state.value.routeFor?.takeIf { it.key == key }

    /** 要偏好表（打开时） */
    fun loadRoute(key: Long) {
        val page = routePage(key) ?: return
        if (page.loading || page.saving) return
        updateRoute(key) { it.copy(loading = true) }
        scope.launch {
            try {
                routeOp(key, SwarmRouteChange.Show)
            } finally {
                updateRoute(key) { it.copy(loading = false) }
            }
        }
    }

    /** 保存正在改的那一类（cca swarm route --set）：做完照电脑回的那一份显示，底下说改成了什么；没改成的原因写在这一页上，接着改 */
    fun saveRoute(key: Long) {
        val page = routePage(key) ?: return
        val k = page.editing ?: return
        if (!page.changed || page.saving) return
        val models = page.picked.map { it.spec }
        updateRoute(key) { it.copy(saving = true) }
        scope.launch {
            try {
                val r = routeOp(key, SwarmRouteChange.Set(k, models)) ?: return@launch
                updateRoute(key) { it.cancel() }
                r.kind(k)?.let { showToast(Texts.swarmRouteSaved(it), Toast.Style.Success) }
            } finally {
                updateRoute(key) { it.copy(saving = false) }
            }
        }
    }

    /** 回到 cca 默认的（cca swarm route --reset） */
    fun resetRoute(key: Long) {
        val page = routePage(key) ?: return
        if (page.route?.custom != true || page.saving) return
        updateRoute(key) { it.copy(saving = true) }
        scope.launch {
            try {
                val r = routeOp(key, SwarmRouteChange.Reset) ?: return@launch
                updateRoute(key) { it.cancel() }
                showToast(Texts.swarmRouteReset(r), Toast.Style.Success)
            } finally {
                updateRoute(key) { it.copy(saving = false) }
            }
        }
    }

    /** 请电脑看、改偏好表：要到了换上、清掉原因，交出那一份；没要到的原因写在这一页上 */
    private suspend fun routeOp(key: Long, change: SwarmRouteChange): SwarmRoute? {
        val page = routePage(key) ?: return null
        val l = state.value.listing(page.peer)?.launcher?.takeIf { it.info.canManage }
        if (l == null) {
            updateRoute(key) { it.copy(error = Texts.manageUnreached("no_session")) }
            return null
        }
        val b = backend
        joinGap(page.peer)
        val op = ManageOp.SwarmRoute(change)
        val r = swarmAsk(b, page.peer, l, op)
        if (b !== backend) return null
        return when (r) {
            is SwarmReply.Route -> {
                updateRoute(key) { it.copy(route = r.route, error = null) }
                r.route
            }
            is SwarmReply.Refused -> {
                updateRoute(key) { it.copy(error = Texts.manageFailure(op, r.code, r.text)) }
                null
            }
            is SwarmReply.Failed -> {
                updateRoute(key) { it.copy(error = Texts.manageUnreached(r.failure.code)) }
                null
            }
            else -> {
                updateRoute(key) { it.copy(error = Texts.swarmUnreadable) }
                null
            }
        }
    }

    /** 向那台电脑要看板、偏好表（在 IO 上等它回话；出了错当没等到） */
    private suspend fun swarmAsk(b: Backend, p: Peer, l: HostLauncher, op: ManageOp): SwarmReply =
        withContext(Dispatchers.IO) {
            try {
                b.swarm(p, l, op)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                SwarmReply.Failed((e as? RemoteFailure) ?: RemoteFailure("error"))
            }
        }

    // ---- 会话共享（Share.kt；iPhone AppModel 的同名几个，Mac App 的「共享…」）

    /** 打开「共享会话」那一页（会话那一行的长按菜单、终端的菜单） */
    fun openShare(s: RemoteSession, p: Peer) {
        if (!state.value.canOpenShare(s, p)) return
        val page = SharePage(++pageSeq, p, s)
        mutable.update { it.copy(shareFor = page) }
        loadShare(page.key)
    }

    fun closeShare() = mutable.update { it.copy(shareFor = null) }

    /** 改开着的那一页（挑设备、能做什么、多久……；关掉了、换了一页的不改） */
    fun updateShare(key: Long, f: (SharePage) -> SharePage) =
        mutable.update { s -> s.shareFor?.takeIf { it.key == key }?.let { s.copy(shareFor = f(it)) } ?: s }

    private fun sharePage(key: Long): SharePage? = state.value.shareFor?.takeIf { it.key == key }

    fun loadShare(key: Long) {
        scope.launch { fetchShare(key) }
    }

    /** 问一次能共享给谁、共享给了谁：打开时、改了以后、会话的说明里给了几个变了、下拉刷新、开着这一页时隔一会儿（有人打开了链接、开始看了） */
    suspend fun fetchShare(key: Long) {
        val page = sharePage(key) ?: return
        if (page.loading || page.ended) return
        updateShare(key) { it.copy(loading = true) }
        try {
            val op = ManageOp.ShareList(page.session.sid)
            val r = shareOp(page.peer, op) ?: return // 中途切了演示
            updateShare(key) { x ->
                when (r) {
                    is ShareReply.Listed -> x.took(r.sharing, page.changes)
                    is ShareReply.Refused -> if (r.code == "no_session") x.gone() else x.copy(membersError = Texts.manageFailure(op, r.code, r.text))
                    is ShareReply.Failed -> x.copy(membersError = Texts.manageUnreached(r.failure.code))
                    is ShareReply.Done, ShareReply.Pending, is ShareReply.Consent -> x.copy(membersError = Texts.shareUnreadable)
                }
            }
        } finally {
            updateShare(key) { it.copy(loading = false) }
        }
    }

    /** 共享给挑中的几台：只能看的马上就好；让它们操作的，电脑上的 cca 先问（SharePage.ask），点了同意才做 */
    fun share(key: Long) {
        val page = sharePage(key) ?: return
        if (page.canShare) changeShare(page, ManageOp.Share(page.session.sid, page.picked, page.control, page.life, granted = false))
    }

    /** 给 Team 外面的人开一个只能看的链接（电脑上的 cca 先问）。链接只在内存里，关掉这一页就没有了 */
    fun makeShareLink(key: Long) {
        val page = sharePage(key) ?: return
        if (page.canMakeLink) changeShare(page, ManageOp.ShareLink(page.session.sid, page.linkLife, granted = false))
    }

    /** 停止其中一个：对方正看着的马上断开，还没人打开的链接马上作废 */
    fun stopShare(key: Long, s: SessionShare) {
        sharePage(key)?.let { changeShare(it, ManageOp.Unshare(s.id)) }
    }

    /** 电脑上问的那一句答了：同意了带着同意再请一次，不同意就算了 */
    fun answerShare(key: Long, ask: ShareAsk, yes: Boolean) {
        val page = sharePage(key) ?: return
        updateShare(key) { it.copy(ask = null) }
        if (yes) changeShare(page, ask.op)
    }

    /** 请电脑共享、停止共享：做成了什么、没做成的原因写在那一页上（那一页已经关了的在底下的提示里说） */
    private fun changeShare(page: SharePage, op: ManageOp) {
        if (page.busy || page.ended) return
        updateShare(page.key) { it.copy(busy = true, done = null, error = null) }
        scope.launch {
            val r = shareOp(page.peer, op) ?: return@launch // 中途切了演示：那一页已经没有了
            updateShare(page.key) { it.copy(busy = false) }
            when (r) {
                is ShareReply.Done -> {
                    val link = r.link
                    updateShare(page.key) { x ->
                        val now = x.took(r.shares)
                        if (link != null) now.copy(link = link) else if (op is ManageOp.Share) now.copy(chosen = emptySet()) else now
                    }
                    if (link == null) sayShare(page, Texts.nonEmpty(r.text) ?: ("已" + Texts.manageWhat(op)), ok = true)
                }
                is ShareReply.Consent -> {
                    val granted = when {
                        op is ManageOp.Share && !op.granted -> op.copy(granted = true)
                        op is ManageOp.ShareLink && !op.granted -> op.copy(granted = true)
                        else -> null
                    }
                    if (granted == null) {
                        sayShare(page, Texts.manageFailure(op, "host_consent", ""), ok = false)
                    } else {
                        updateShare(page.key) { it.copy(ask = ShareAsk(granted, r.title, r.question, r.detail)) }
                    }
                    return@launch // 还没做，不用再查
                }
                is ShareReply.Refused ->
                    if (r.code == "no_session") {
                        // 那一页上写着结束了
                        updateShare(page.key) { it.gone() }
                        if (sharePage(page.key) == null) sayShare(page, Texts.shareEnded, ok = false)
                    } else {
                        sayShare(page, Texts.manageFailure(op, r.code, r.text), ok = false)
                        // 几台里有没成的，别的已经好了；已经没有了的那一个：都再看一遍
                        loadShare(page.key)
                    }
                ShareReply.Pending -> sayShare(page, Texts.managePending(op, page.peer.name), ok = true)
                is ShareReply.Failed -> {
                    sayShare(page, Texts.manageUnreached(r.failure.code), ok = false)
                    loadShare(page.key)
                }
                is ShareReply.Listed -> sayShare(page, Texts.shareUnreadable, ok = false)
            }
            followUp(2_000, 8_000) // 会话那一行里的「正在共享」跟着变
        }
    }

    /** 做成了什么、没做成的原因：写在那一页上；那一页已经关了的在底下的提示里说 */
    private fun sayShare(page: SharePage, text: String, ok: Boolean) {
        if (sharePage(page.key) == null) {
            showToast(if (ok) "「" + page.peer.name + "」：" + text else text, if (ok) Toast.Style.Success else Toast.Style.Warning)
        } else {
            updateShare(page.key) { if (ok) it.copy(done = text) else it.copy(error = text) }
        }
    }

    /** 请那台电脑做共享的一样（在 IO 上等它回话；出了错当没等到）；中途切了演示是 null */
    private suspend fun shareOp(p: Peer, op: ManageOp): ShareReply? {
        val l = state.value.listing(p)?.launcher?.takeIf { it.info.canManage } ?: return ShareReply.Failed(RemoteFailure("no_session"))
        val b = backend
        joinGap(p)
        val r = withContext(Dispatchers.IO) {
            try {
                b.sharing(p, l, op)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ShareReply.Failed((e as? RemoteFailure) ?: RemoteFailure("error"))
            }
        }
        return if (b === backend) r else null
    }

    /** 开着的「共享会话」那一页跟着刚查到的列表：会话不在了就是结束了；说明里给了几个和看到的不一样，再问一次 */
    private fun followShare(page: SharePage) {
        val l = state.value.listing(page.peer)?.takeIf { it.failure == null } ?: return
        val s = l.sessions.firstOrNull { it.sid == page.session.sid }
        updateShare(page.key) { it.copy(missing = s == null) }
        if (s != null && s.info.shared != page.shares.size.toLong() && !page.busy) loadShare(page.key)
    }

    // ---- 底下的几页（iPhone 的 tab、accountPath、statsPath、costPath）

    /**
     * 换一页（底下那一排、平板上旁边那一排点的，接着键盘时的快捷键）：记着，下次打开还是它。换到别的页时看不见的终端断开：平板分栏的终端都在
     * 「远程会话」页里；手机上盖在上面的终端是从这一页接入的（iPhone 推在这一页的导航里），换页（接着键盘时的快捷键、点了额度的通知）也断开
     */
    fun setTab(t: AppTab) {
        val s = state.value
        prefs.set(TAB, t.raw)
        mutable.update { it.copy(tab = t) }
        if (s.tab != t && (!s.wide || t != AppTab.Sessions)) detach(s.terminals)
        syncFill()
        if (s.tab != t) followSchedules()
    }

    /** 在一页里推进去一页（点了一个账号、会话与评审那一行）；最上面已经是它时不再推一份（转场的那一下又点了一次，不然要返回两次） */
    fun push(t: AppTab, r: PageRoute) = mutable.update { s -> if (s.path(t).lastOrNull() == r) s else s.copy(paths = s.paths + (t to (s.path(t) + r))) }

    /** 推进当时看着的那一页里，返回时回到点它的地方（iPhone 的 push）；「远程会话」页不推这几页，换到总览 */
    private fun pushHere(r: PageRoute) {
        val tab = state.value.tab
        val t = if (tab == AppTab.Sessions) AppTab.Overview else tab
        if (tab != t) setTab(t)
        push(t, r)
    }

    /** 打开一台电脑上所有账号的浏览器（iPhone 的 openBrowsers）：「共享与同步」页上那台电脑的那一行、账号页「浏览器」一节的「更多」 */
    fun openBrowsers(p: Peer) {
        if (state.value.canOpenBrowsers(p)) pushHere(PageRoute.Browsers(p.pid))
    }

    /** 打开一台电脑的账号风控（iPhone 的 openRisk；总览那台电脑名字下面那一行：看上次看的那一样；账号页「账号风控」「SafeGuard」两节的「查看全部账号」：看那一样） */
    fun openRisk(p: Peer, mode: RiskMode? = null) {
        if (!state.value.canOpenRisk(p)) return
        mode?.let { setRiskMode(it) }
        setCemeteryGroup(null)
        pushHere(PageRoute.Risk(p.pid))
    }

    fun setRiskMode(m: RiskMode) {
        prefs.set(RISK_MODE, m.raw)
        mutable.update { it.copy(riskMode = m) }
    }

    /** 返回一页（左上角的返回、系统的返回手势） */
    fun pop(t: AppTab) = mutable.update { s -> if (s.path(t).isEmpty()) s else s.copy(paths = s.paths + (t to s.path(t).dropLast(1))) }

    /** 再点一下底下选着的那一页：退回那一页的最上面（iPhone 上点标签栏也是） */
    fun popToRoot(t: AppTab) = mutable.update { s -> if (s.path(t).isEmpty()) s else s.copy(paths = s.paths - t) }

    /**
     * 打开一个账号的那一页（iPhone 的 openAccount：点了额度的通知、小组件）：从显示着的终端退回来（断开它），换到「总览」；返回时列表里要有它：
     * 换到它的工具，筛着的套餐、Team 不是它的就不筛了（还没查到它的照上次的选择）
     */
    fun openAccount(pid: String, id: String) {
        asked++
        leaveTerminal()
        setTab(AppTab.Overview)
        val ref = AccountRef(pid, id)
        mutable.update { it.copy(paths = it.paths + (AppTab.Overview to listOf(PageRoute.Account(ref)))) }
        state.value.account(ref)?.second?.let { a ->
            setAccountTool(a.tool)
            val s = state.value
            if (s.accountPlan.isNotEmpty() && a.plan != s.accountPlan) setAccountPlan("")
            if (!s.accountTeam.includes(a)) setAccountTeam(AccountShelf.TeamPick.All)
        }
        refresh()
    }

    /** 打开总览（点了小组件上账号以外的地方，iPhone 的 openOverview）：从显示着的终端退回来（断开它），换到小组件的那个工具 */
    fun openOverview(tool: String?) {
        asked++
        leaveTerminal()
        setTab(AppTab.Overview)
        popToRoot(AppTab.Overview)
        if (tool != null && tool in AccountShelf.knownTools) setAccountTool(tool)
        refresh()
    }

    fun setCostDays(on: Boolean) {
        prefs.set(COST_DAYS, if (on) "1" else "0")
        mutable.update { it.copy(costDays = on) }
    }

    fun setCostScope(s: CostScope) {
        prefs.set(COST_SCOPE, s.raw)
        mutable.update { it.copy(costScope = s) }
    }

    fun setSessionsMode(m: SessionsMode) {
        prefs.set(SESSIONS_MODE, m.raw)
        mutable.update { it.copy(sessionsMode = m) }
    }

    /** 「远程会话」页看会话还是定时任务：记着；换到定时任务的马上要一遍 */
    fun setRemoteMode(m: RemoteMode) {
        prefs.set(REMOTE_MODE, m.raw)
        val changed = m != state.value.remoteMode
        mutable.update { it.copy(remoteMode = m, sorting = false) }
        if (changed) followSchedules()
    }

    /** 点开、收起了「并行评审怎么用」（null：照没点过的，截图用） */
    fun setReviewGuideOpen(open: Boolean?) {
        prefs.set(REVIEW_GUIDE, open?.let { if (it) "open" else "closed" })
        mutable.update { it.copy(reviewGuideOpen = open) }
    }

    fun setCostSessionOrder(o: CostSessionOrder) {
        prefs.set(COST_SESSION_ORDER, o.raw)
        mutable.update { it.copy(costSessionOrder = o) }
    }

    fun setAccountTool(t: String) {
        prefs.set(ACCOUNT_TOOL, t)
        mutable.update { it.copy(accountTool = t) }
    }

    fun setAccountPlan(p: String) {
        prefs.set(ACCOUNT_PLAN, p)
        mutable.update { it.copy(accountPlan = p) }
    }

    fun setAccountTeam(t: AccountShelf.TeamPick) {
        prefs.set(ACCOUNT_TEAM, t.stored)
        mutable.update { it.copy(accountTeam = t) }
    }

    fun setAccountLayout(l: AccountLayout) {
        prefs.set(ACCOUNT_LAYOUT, l.raw)
        mutable.update { it.copy(accountLayout = l) }
    }

    /** 「一直显示按键条」开、关（终端的菜单里）：记着，显示着的几个终端一起换 */
    fun setKeysPinned(on: Boolean) {
        prefs.set(KEYS_PINNED, if (on) "1" else "0")
        mutable.update { it.copy(keysPinned = on) }
    }

    /** 「显示拖动统计」开、关（终端的菜单里）：记着；关着时拖动的帧率照自动 */
    fun setDragStats(on: Boolean) {
        prefs.set(DRAG_STATS, if (on) "1" else "0")
        mutable.update { it.copy(dragStats = on) }
        paceDrags()
    }

    /** 「拖动帧率」（显示拖动统计时，终端的菜单里）：记着 */
    fun setDragRate(c: FramePacer.Choice) {
        prefs.set(DRAG_RATE, c.raw)
        mutable.update { it.copy(dragRate = c) }
        paceDrags()
    }

    /** 拖动的帧率照设置定（DragPace：显示统计时照选的，关着时照自动） */
    private fun paceDrags() {
        val s = state.value
        DragPace.shared.choice = if (s.dragStats) s.dragRate else FramePacer.Choice.Auto
    }

    // ---- 提示

    /** 底下浮出一句提示：停一会儿自己消失（Toast.stayMs） */
    fun showToast(text: String, style: Toast.Style) {
        val t = Toast(++toastSeq, text, style)
        mutable.update { it.copy(toast = t) }
        toastJob?.cancel()
        toastJob = scope.launch {
            delay(t.stayMs)
            mutable.update { s -> if (s.toast?.id == t.id) s.copy(toast = null) else s }
        }
    }

    fun dismissToast() {
        toastJob?.cancel()
        mutable.update { it.copy(toast = null) }
    }

    // ---- 设置

    fun setAppearance(a: Appearance) {
        prefs.set(APPEARANCE, a.key)
        mutable.update { it.copy(appearance = a) }
    }

    /** 这台手机在电脑那头叫什么（配对时告诉对方；改了只影响以后的配对）。改成空的时用默认的 */
    fun setDeviceName(v: String) {
        prefs.set(NAME, v)
        live.deviceName = Texts.nonEmpty(v) ?: defaultName
        mutable.update { it.copy(deviceName = v) }
    }

    /** 改完名字（输入法上点了完成、离开设置）：空的换成默认的 */
    fun finishDeviceName() {
        if (Texts.nonEmpty(state.value.deviceName) == null) setDeviceName(defaultName)
    }

    // ---- 新版本（docs/dev/android.md「新版本的提示」）

    /** 「以后再说」：会话列表上面不再提示这个新版本（设置的「关于」里照样有；有更新的再提示）。演示模式不写进设置 */
    fun dismissAppUpdate() {
        val v = state.value.appUpdate ?: return
        if (!isDemo) prefs.set(UPDATE_SEEN, v)
        mutable.update { it.copy(appUpdateSeen = v) }
    }

    /** 调试版的 TestDriver 截图用：当成配对的电脑说了有这个新版本 */
    internal fun showAppUpdate(v: String?) = mutable.update { it.copy(appUpdateShown = v) }

    /** 配对表读不了的（文件坏了）当作没有配对 */
    private fun peersOf(b: Backend): List<Peer> =
        try {
            b.peers()
        } catch (e: Exception) {
            emptyList()
        }

    /** 配对表里别人共享来的那几项（读不了的当作没有） */
    private fun sharesOf(b: Backend): List<Peer> =
        try {
            b.shares()
        } catch (e: Exception) {
            emptyList()
        }

    companion object {
        const val REFRESH_EVERY_MS = 15_000L

        /** 断开终端以后等多久再查列表（detach）：服务器要看到这一头的连接关了，才不再算它那一处接入 */
        const val DETACH_SETTLE_MS = 1_000L

        /** 改好了别名以后等多久再查列表（rename）：宿主那头的说明一秒以内重新放上来 */
        const val RENAME_SETTLE_MS = 1_500L

        /** 到了后台多久以后断开开着的终端（iPhone 切到后台时向系统多要的那一会儿，30 秒上下） */
        const val PARK_AFTER_MS = 30_000L

        /** 两次进同一个启动器至少隔多久（iPhone 的 AppModel.joinGap：比电脑上 launch.rs 的 JOIN_GAP 长一点） */
        const val JOIN_GAP_MS = 3_200L

        /** 定时任务隔多久再要一次（秒；跟着列表一起，iPhone 的 scheduleEvery）：带着手里那一份的摘要，没变的电脑不再给一遍。有任务在跑的隔 SCHEDULE_LIVE_S */
        const val SCHEDULE_EVERY_S = 28.0
        const val SCHEDULE_LIVE_S = 10.0

        /** 写给小组件的和上次的一样时，隔多久才再写（秒；updateGlance） */
        const val GLANCE_SAME_S = 300.0

        /**
         * 启动器说不起、说明列表过时了的（顺手刷新）：模板变了、没了，改成要选项目了，授权目录都没了，不让启动了，改走别的 Team 了，账号没了，
         * 要挑账号了，评审账号没了
         */
        val LAUNCH_STALE =
            setOf("changed", "no_template", "denied", "other_hub", "no_account", "need_account", "need_dir", "no_roots", "swarm", "no_reviewer")

        /** 同上，没续接成的 */
        val RESUME_STALE = setOf("denied", "no_record", "other_hub", "no_account", "need_account", "dropped", "no_reviewer")

        /** sessions 排好的会话里第 i 个所在的那一块（iPhone 的 AppModel.sessionBlock）：同一次协作的几行（挨着的）；不在协作里的就是它自己 */
        fun sessionBlock(list: List<RemoteSession>, i: Int): IntRange {
            val id = list[i].info.swarm?.id ?: return i..i
            var lo = i
            var hi = i
            while (lo > 0 && list[lo - 1].info.swarm?.id == id) lo -= 1
            while (hi + 1 < list.size && list[hi + 1].info.swarm?.id == id) hi += 1
            return lo..hi
        }

        /** sessions 排好的会话分成一块一块（sessionBlock）：会话列表照块拖、「上移」「下移」 */
        fun sessionBlocks(list: List<RemoteSession>): List<List<RemoteSession>> {
            val out = ArrayList<List<RemoteSession>>()
            var i = 0
            while (i < list.size) {
                val b = sessionBlock(list, i)
                out.add(list.subList(b.first, b.last + 1))
                i = b.last + 1
            }
            return out
        }

        /**
         * 请了检测模型多久也没等到新的结论就不再说「正在检测」（秒；电脑那头一道题最多等几分钟，几道题加起来也到不了。前面有别的账号在检测、
         * 排着队的，电脑封的状态里有 fpb，这一节照它说，不看这个）
         */
        const val FINGERPRINT_ASK_FOR = 1800.0

        /** 请了检测模型这么久以后电脑封的状态里还没在检测（秒；电脑上可能先要下参考数据才开始） */
        const val FINGERPRINT_START_IN = 300.0

        /** 电脑说不做、列表过时了的（顺手刷新）：账号没了、变了，不让管理了、要恢复的那份备份没了、云端存不了了 */
        val MANAGE_STALE = setOf(
            "changed", "no_account", "denied", "unsupported", "alias_no_team", "browser_none", "browser_config_none", "browser_config_bad", "browser_no_cloud", "relay_gone",
        )
        const val APPEARANCE = "appearance"
        const val NAME = "deviceName"
        const val ORDER = "sessionOrder"
        const val UPDATE_SEEN = "appUpdateSeen"

        // 底下的几页、总览的筛选、折合金额怎么看、分栏里最多几格（键和 iPhone 的 UserDefaults 一样）
        const val TAB = "tab"
        const val DECK_CELLS = "deckCells"
        const val KEYS_PINNED = "keysPinned"
        const val DRAG_STATS = "dragStats"
        const val DRAG_RATE = "dragRate"

        /** 分栏里最多同时显示几个终端可以选的（iPhone 的 deckChoices） */
        val DECK_CHOICES = listOf(1, 2, 4)
        const val COST_DAYS = "costDays"
        const val COST_SCOPE = "costScope"
        const val SESSIONS_MODE = "sessionsMode"
        const val REMOTE_MODE = "remoteMode"
        const val RISK_MODE = "riskMode"
        const val REVIEW_GUIDE = "reviewGuide"

        /** 记着的「并行评审怎么用」：open、closed，别的是没点过 */
        fun guideOpenOf(raw: String?): Boolean? =
            when (raw) {
                "open" -> true
                "closed" -> false
                else -> null
            }
        const val COST_SESSION_ORDER = "costSessionOrder"
        const val ACCOUNT_TOOL = "accountTool"
        const val ACCOUNT_PLAN = "accountPlan"
        const val ACCOUNT_TEAM = "accountTeam"
        const val ACCOUNT_LAYOUT = "accountLayout"

        /**
         * 新版本的安装包：每次发布附在 GitHub Release 上的 cca-android.apk（release.sh），这个链接固定指向最新的正式版
         * （仓库是 cca 的 UPDATE_REPO；tests/android_kit.rs 对着它查）
         */
        const val APK_URL = "https://github.com/rivia7/claude-accounts/releases/latest/download/cca-android.apk"
    }
}

/**
 * 这个 App 的新版本：配对的电脑上的 cca 说的（状态里的 android：App 最近一次改动的那一版，docs/dev/android.md「新版本的提示」）里最新的，
 * 比这个 App 新才算。只认正式的公开版（测试版、私有版的发布不带安装包，下载的固定链接只指向最新的正式版）；这个 App 的版本号认不出时不说
 */
internal fun appUpdateOf(listings: Collection<PeerListing>, current: String): String? {
    val cur = AppVersion.of(current) ?: return null
    return listings.mapNotNull { l -> l.status?.androidApp?.let { v -> AppVersion.of(v)?.let { v to it } } }
        .filter { (_, k) -> !k.isBeta && !k.isPrivate && k > cur }
        .maxByOrNull { it.second }?.first
}

/**
 * 拖完的那一组（开始拖时的先后、挪过的）对上现在的列表（拖的时候又查了一次：会话多了、少了）：没了的去掉，新来的照它在现在的列表里的位置插回去
 */
internal fun settled(dragged: List<String>, now: List<String>): List<String> {
    val here = now.toSet()
    val known = dragged.toSet()
    val out = dragged.filter { it in here }.toMutableList()
    for ((i, id) in now.withIndex()) if (id !in known) out.add(minOf(i, out.size), id)
    return out
}
