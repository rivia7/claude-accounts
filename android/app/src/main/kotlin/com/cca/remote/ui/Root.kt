package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentTransitionScope.SlideDirection
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.systemBarsIgnoringVisibility
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.modifiers.TextAutoSizeLayoutScope
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.BrowserPickTarget
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.PageRoute
import com.cca.remote.model.PairPhase
import com.cca.remote.model.Pusher
import com.cca.remote.model.ReorderTarget
import com.cca.remote.model.ScheduleDraft
import com.cca.remote.model.ScheduleRunPage
import com.cca.remote.model.SharePage
import com.cca.remote.model.SwarmBoardPage
import com.cca.remote.model.SwarmRoutePage
import com.cca.remote.model.TerminalGrid
import com.cca.remote.model.TerminalSession
import kotlinx.coroutines.delay

/** 导航的几页（字符串路由）：首页（没配对过是欢迎页，只有别人共享来的会话时是「远程会话」那一页，配对过是底下五页）、设置、开源许可。配对那一页照 AppModel.pairing 盖在上面 */
object Routes {
    const val HOME = "home"
    const val SETTINGS = "settings"
    const val LICENSES = "licenses"
}

/**
 * 最外面一层（iPhone 的 RootView）：没配对过是欢迎页（只有别人共享来的会话时只有「远程会话」那一页，没有底下那一排），配对过是底下五页（Tabs）；设置、开源许可推进导航里；接入的会话的终端从右边推进来
 * 盖在上面（AppState.terminal，iPhone 是推进当时那一页的导航里：底下那一排也收起来；平板分栏时终端在「远程会话」右边：SessionsSplit）；
 * 配对、新建会话、调整顺序、看板、判别器、共享会话、定时任务的两页是盖在上面的一整页（iPhone 是弹出的一页）；新手教程、更新说明盖在最上面（ui/Guide.kt：底下那几页出来了、上面没有别的、
 * 没在看终端时自己弹，guideReady）；底下浮着的提示在最上面（有底下那一排时浮在它上面）。
 * routeAsk：要打开的那一页（接着键盘时的快捷键要设置、换页时回到底下那几页；调试版的 TestDriver 要设置、开源许可），打开了 routeTaken；
 * onRoute：现在在哪一页（快捷键照它看能不能用）
 */
@Composable
fun Root(model: AppModel, pusher: Pusher, state: AppState, routeAsk: String?, routeTaken: () -> Unit, onRoute: (String) -> Unit) {
    val nav = rememberNavController()
    val route by nav.currentBackStackEntryAsState()
    val at = route?.destination?.route ?: Routes.HOME
    LaunchedEffect(at) { onRoute(at) }
    LaunchedEffect(routeAsk) {
        val r = routeAsk ?: return@LaunchedEffect
        when (r) {
            Routes.HOME -> nav.popBackStack(Routes.HOME, inclusive = false)
            else -> {
                // 设置只有一层：已经在设置、开源许可那一页的回到设置
                nav.navigate(Routes.SETTINGS) {
                    popUpTo(Routes.HOME)
                    launchSingleTop = true
                }
                if (r != Routes.SETTINGS) nav.navigate(r)
            }
        }
        routeTaken()
    }
    // testTag 在 uiautomator 里看得到（resource-id）：box.sh 的 drag_check 找会话那几行
    Box(Modifier.fillMaxSize().background(palette.grouped).semantics { testTagsAsResourceId = true }) {
        GridGuess(model)
        // 导航的几页只拿 model（各自读 state）：图里不捕获一直在变的东西，免得每次刷新都重建导航图
        // 盖着终端、配对那一页的时候下面这几页摸不到：读屏不念、键盘的焦点进不去（手指由上面那一层接住）
        val covered = state.covered
        NavHost(
            nav,
            startDestination = Routes.HOME,
            modifier = Modifier
                .then(if (covered) Modifier.clearAndSetSemantics {} else Modifier)
                .focusProperties { onEnter = { if (covered) cancelFocusChange() } }
                .focusGroup(),
            enterTransition = { slideIntoContainer(SlideDirection.Start, tween(280)) },
            exitTransition = { slideOutOfContainer(SlideDirection.Start, tween(280)) { it / 4 } },
            popEnterTransition = { slideIntoContainer(SlideDirection.End, tween(280)) { it / 4 } },
            popExitTransition = { slideOutOfContainer(SlideDirection.End, tween(280)) },
        ) {
            composable(Routes.HOME) { Home(model, openSettings = { nav.navigate(Routes.SETTINGS) }) }
            composable(Routes.SETTINGS) {
                Settings(model, pusher, back = { nav.popBackStack() }, openLicenses = { nav.navigate(Routes.LICENSES) })
            }
            composable(Routes.LICENSES) { Licenses(back = { nav.popBackStack() }) }
        }
        // 终端（手机上；平板分栏时在「远程会话」右边）：退出去的那一段动画里 terminal 已经是 null，画的还是刚才那一个（已经断开了，
        // 不会再接上；变宽时放进了分栏，那边另开一个画面）
        val lastTerm = remember { mutableStateOf<TerminalSession?>(null) }
        val overlay = if (state.wide) null else state.terminal
        overlay?.let { lastTerm.value = it }
        AnimatedVisibility(overlay != null, enter = slideInHorizontally(tween(280)) { it }, exit = slideOutHorizontally(tween(280)) { it }) {
            lastTerm.value?.let { TerminalScreen(model, it, state.terminalFullScreenShown, state.demo, state.overlaid, state.keysPinned) }
        }
        // 新建会话、调整顺序：盖在上面的一整页（iPhone 是弹出的一页），收起来的那一段动画里画的还是刚才那一页
        val lastLaunch = remember { mutableStateOf<LaunchTarget?>(null) }
        state.launchFor?.let { lastLaunch.value = it }
        AnimatedVisibility(state.launchFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastLaunch.value?.let { LaunchSheet(model, state, it) }
        }
        val lastReorder = remember { mutableStateOf<ReorderTarget?>(null) }
        state.reorderFor?.let { lastReorder.value = it }
        AnimatedVisibility(state.reorderFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastReorder.value?.let { ReorderScreen(model, state, it) }
        }
        // 给账号的浏览器指定机型和系统（账号页「浏览器」一节的「更多」里）
        val lastPick = remember { mutableStateOf<BrowserPickTarget?>(null) }
        state.browserPickFor?.let { lastPick.value = it }
        AnimatedVisibility(state.browserPickFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastPick.value?.let { BrowserPickScreen(model, state, it) }
        }
        // 多账号协作的看板、判别器（领队那一行的「看板」、电脑的「⋯」里的「判别器…」）
        val lastBoard = remember { mutableStateOf<SwarmBoardPage?>(null) }
        state.boardFor?.let { lastBoard.value = it }
        AnimatedVisibility(state.boardFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastBoard.value?.let { SwarmBoardScreen(model, state, it) }
        }
        val lastRoute = remember { mutableStateOf<SwarmRoutePage?>(null) }
        state.routeFor?.let { lastRoute.value = it }
        AnimatedVisibility(state.routeFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastRoute.value?.let { SwarmRouteScreen(model, state, it) }
        }
        // 会话共享（会话那一行长按菜单、终端菜单里的「共享…」；ShareViews.kt）
        val lastShare = remember { mutableStateOf<SharePage?>(null) }
        state.shareFor?.let { lastShare.value = it }
        AnimatedVisibility(state.shareFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastShare.value?.let { ShareScreen(model, state, it) }
        }
        // 定时任务：加一个（改一个）、一次运行的详情（ScheduleViews.kt）
        val lastDraft = remember { mutableStateOf<ScheduleDraft?>(null) }
        state.scheduleDraft?.let { lastDraft.value = it }
        AnimatedVisibility(state.scheduleDraft != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastDraft.value?.let { ScheduleTaskScreen(model, state, it) }
        }
        val lastRun = remember { mutableStateOf<ScheduleRunPage?>(null) }
        state.scheduleRunFor?.let { lastRun.value = it }
        AnimatedVisibility(state.scheduleRunFor != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            lastRun.value?.let { ScheduleRunScreen(model, state, it) }
        }
        // 收起来的那一段动画里 pairing 已经是 null：画的还是刚才那一步
        val last = remember { mutableStateOf<PairPhase?>(null) }
        state.pairing?.let { last.value = it }
        AnimatedVisibility(state.pairing != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            last.value?.let { PairScreen(model, it, state.demo) }
        }
        // 第一次进来是新手教程，更新以后是更新了什么：等底下那几页出来、上面别的都关了、没在看终端（AppState.guideReady），再等一会儿
        // （上面那一页收起来的动画）；进出演示也再看一次（Guide.reset）
        val guide by model.guide.state.collectAsState()
        val guideReady = state.guideReady(home = at == Routes.HOME)
        LaunchedEffect(guideReady, state.demo) {
            if (!guideReady) return@LaunchedEffect
            delay(700)
            model.guide.startIfNeeded()
        }
        GuideOverlay(model, guide)
        // 底下那一排（NavigationBar 高 80）露着的时候浮在它上面（iPhone 的 toastOverlay(bottom: 64)）；平板分栏时那一排在旁边
        val tabsShown = state.peers.isNotEmpty() && !covered && at == Routes.HOME && !state.wide
        ToastHost(state.toast, lift = if (tabsShown) 80.dp else 0.dp) { model.dismissToast() }
        // 电脑上的 cca 要先问的（重置额度、一起恢复默认别名）、一起恢复默认别名之前先选用哪个 Team 给的、远程启动前高危风控拦截确认
        state.manageAsk?.let { ManageAskDialog(model, it) }
        state.aliasResetAsk?.let { AliasTeamsDialog(model, it) }
        state.launchRiskAsk?.let { LaunchRiskDialog(model, it) }
    }
}

/**
 * 新会话（远程启动）没打过字时照多大起（TerminalGrid.guess）：这个窗口去掉系统栏、挖孔的宽高，一格多大照终端的字号估（xterm.js 的等宽字：
 * 宽约 0.6 个字号、高约 1.2 个；字号和终端的一样：termFontSize）
 */
@Composable
private fun GridGuess(model: AppModel) {
    val config = LocalConfiguration.current
    val density = LocalDensity.current
    val dir = LocalLayoutDirection.current
    val bars = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    val fs = termFontSize(config.isTablet).toFloat()
    Box(
        Modifier.fillMaxSize().onSizeChanged { size ->
            with(density) {
                val w = (size.width - bars.getLeft(this, dir) - bars.getRight(this, dir)).toDp().value
                val h = (size.height - bars.getTop(this) - bars.getBottom(this)).toDp().value
                model.grid.guess = TerminalGrid.guessOf(w, h, fs * 0.6f, fs * 1.2f)
            }
        },
    )
}

@Composable
private fun Home(model: AppModel, openSettings: () -> Unit) {
    val state by model.state.collectAsState()
    // 只有共享来的会话时只有「远程会话」那一页：选着的那一页跟着换过去（平板分栏、全屏显示终端都照选着的是哪一页）
    LaunchedEffect(state.sharedOnly) { if (state.sharedOnly) model.setTab(AppTab.Sessions) }
    when {
        !state.started -> Welcome(model, state.demo, openSettings)
        !state.sharedOnly -> Tabs(model, state, openSettings)
        state.wide -> SessionsSplit(model, state, openSettings)
        else -> Sessions(model, state, openSettings)
    }
}

/** 底下那一排里显示着的：哪一页、推进去了几页、最上面那一页（没推进去是 null） */
private data class TabTop(val tab: AppTab, val depth: Int, val route: PageRoute?) {
    /** 记滚动位置这些的键：同一页里推进去的同一个账号在第几层 */
    val key: String get() = pageKey(tab, depth, route)
}

private fun pageKey(tab: AppTab, depth: Int, route: PageRoute?): String = tab.raw + "/" + depth + "/" + (route?.toString() ?: "")

/**
 * 配对过：底下五页（iPhone 的 TabView，和 Mac App 侧栏的先后、叫法一样）：总览、用量统计、折合金额、远程会话、共享与同步。前三页点一个账号
 * 推进它的那一页（AppState.paths），折合金额页上还点得进「会话与评审」，总览那台电脑名字下面的「账号风控」点得进它的那一页，共享与同步页上那台电脑的
 * 「所有账号的浏览器」点得进它上面所有账号的浏览器；返回（系统的返回手势、左上角的返回）退一页，再点一下底下选着的那一页
 * 退回它的最上面。换页、推进去再回来，每一页滚到哪儿都留着（SaveableStateHolder）；退出去的那一页不留（下次推进去是新的一页）。
 * 「共享与同步」的角标照 Mac App 侧栏的「Team 要处理」（几台电脑）。平板分栏时那一排在左边竖着（iPad 是侧栏、上面的标签栏），全屏显示终端时收起来
 */
@Composable
private fun Tabs(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val tab = state.tab
    val path = state.path(tab)
    BackHandler(path.isNotEmpty()) { model.pop(tab) }
    val holder = rememberSaveableStateHolder()
    // 退出去、换掉的那几页：忘掉它们记着的（滚到哪儿、点过哪根柱子）
    val seen = remember { HashMap<AppTab, List<PageRoute>>() }
    LaunchedEffect(state.paths) {
        for (t in AppTab.entries) {
            val before = seen[t] ?: emptyList()
            val now = state.path(t)
            for (i in before.indices) if (i >= now.size || now[i] != before[i]) holder.removeState(pageKey(t, i + 1, before[i]))
            seen[t] = now
        }
    }
    val pages: @Composable (Modifier) -> Unit = { m -> TabPages(model, state, tab, path, holder, openSettings, m) }
    if (state.wide) {
        val full = state.terminalFullScreenShown
        // 全屏显示终端时旁边那一排跟着动画滑出去，右边的几页一下子换成新的宽度（Motion.kt 的 SlideAway）
        SlideAway(!full, BarSide.Start, Modifier.fillMaxSize(), bar = { TabRail(model, state) }) {
            pages(Modifier.fillMaxSize().then(if (full) Modifier else Modifier.consumeWindowInsets(RAIL_INSETS.only(WindowInsetsSides.Start))))
        }
    } else {
        Scaffold(containerColor = Color.Transparent, contentWindowInsets = WindowInsets(0, 0, 0, 0), bottomBar = { TabBar(model, state) }) { pad ->
            pages(Modifier.fillMaxSize().padding(bottom = pad.calculateBottomPadding()).consumeWindowInsets(pad))
        }
    }
}

/** 选着的那一页（推进去的最上面那一层）：换页不动，推进去从右边进来，退出去往右边出去 */
@Composable
private fun TabPages(
    model: AppModel,
    state: AppState,
    tab: AppTab,
    path: List<PageRoute>,
    holder: SaveableStateHolder,
    openSettings: () -> Unit,
    modifier: Modifier,
) {
    AnimatedContent(
        TabTop(tab, path.size, path.lastOrNull()),
        modifier = modifier,
        transitionSpec = {
            // 换页不动（和 iPhone 一样）；推进去从右边进来，退出去往右边出去（盖在上面的是层数深的那一页）
            when {
                initialState.tab != targetState.tab -> EnterTransition.None togetherWith ExitTransition.None
                targetState.depth > initialState.depth ->
                    slideIntoContainer(SlideDirection.Start, tween(280)) togetherWith slideOutOfContainer(SlideDirection.Start, tween(280)) { it / 4 }
                else -> slideIntoContainer(SlideDirection.End, tween(280)) { it / 4 } togetherWith slideOutOfContainer(SlideDirection.End, tween(280))
            }.apply { targetContentZIndex = targetState.depth.toFloat() }
        },
        contentKey = { it.key },
        label = "tabs",
    ) { top ->
        holder.SaveableStateProvider(top.key) { TabScreen(model, state, top, openSettings) }
    }
}

@Composable
private fun TabScreen(model: AppModel, state: AppState, top: TabTop, openSettings: () -> Unit) {
    val back = { model.pop(top.tab) }
    when (val r = top.route) {
        is PageRoute.Account -> AccountDetail(model, state, r.ref, r.cost, back, focusFingerprint = r.fingerprint, focusActual = r.actual)
        PageRoute.CostSessions -> CostSessionsPage(model, state, back)
        is PageRoute.Browsers -> BrowsersPage(model, state, r.pid, top.tab, back)
        is PageRoute.Risk -> RiskPage(model, state, r.pid, top.tab, back)
        null -> when (top.tab) {
            AppTab.Overview -> Overview(model, state, openSettings)
            AppTab.Stats -> UsageStats(model, state, openSettings)
            AppTab.Cost -> CostStats(model, state, openSettings)
            AppTab.Sessions -> if (state.wide) SessionsSplit(model, state, openSettings) else Sessions(model, state, openSettings)
            AppTab.Sharing -> Sharing(model, state, openSettings)
        }
    }
}

/** 底下那一排（iPhone 的标签栏：没有 Material 的那一块底色，选着的是强调色），上面一条细线 */
@Composable
private fun TabBar(model: AppModel, state: AppState) {
    val p = palette
    val measurer = rememberTextMeasurer()
    val labelSize = remember(measurer) { TabLabelSize(measurer) }
    Column(Modifier.keptLayer()) {
        HorizontalDivider(thickness = 0.5.dp, color = p.hairline)
        NavigationBar(containerColor = p.card, tonalElevation = 0.dp) {
            for (t in AppTab.entries) {
                val selected = state.tab == t
                val badge = if (t == AppTab.Sharing) state.teamsNeedingAttention else 0
                NavigationBarItem(
                    selected = selected,
                    onClick = { if (selected) model.popToRoot(t) else model.setTab(t) },
                    icon = {
                        BadgedBox(badge = {
                            if (badge > 0) Badge(Modifier.semantics { contentDescription = badge.toString() + " 台电脑的 Team 要处理" }) { Text(badge.toString()) }
                        }) { GlyphIcon(tabGlyph(t)) }
                    },
                    label = { Text(t.title, Modifier.padding(horizontal = 2.dp), autoSize = labelSize, style = Type.caption2, maxLines = 1) },
                    colors = NavigationBarItemDefaults.colors(
                        selectedIconColor = p.accent,
                        selectedTextColor = p.accent,
                        indicatorColor = Color.Transparent,
                        unselectedIconColor = p.secondary,
                        unselectedTextColor = p.secondary,
                    ),
                )
            }
        }
    }
}

/**
 * 底下那一排的字多大：跟着系统的字号放大，最大到最长的那一个（「共享与同步」）一格里放得下；窗口窄得照平常的大小也放不下时一样缩小。五格一样宽，
 * 都照最长的那一个定，出来是一样大的（各照各的会一个大一个小）。旁边竖着的那一排会跟着字变宽，不用缩；iPhone 的标签栏不跟着系统的字号放大
 */
private data class TabLabelSize(private val measurer: TextMeasurer) : TextAutoSize {
    override fun TextAutoSizeLayoutScope.getFontSize(constraints: Constraints, text: AnnotatedString): TextUnit {
        var size = Type.caption2.fontSize
        if (!constraints.hasBoundedWidth || constraints.maxWidth == 0) return size
        // 照这一行现在的字号量，不照 measurer 记着的：App 开着时改了系统的字号，Text 用的还是头一次给它的这一个，measurer 记着的是那时候的
        // （Compose 看一段文字变没变时不比 autoSize，换了新的也不认：foundation 1.13.1）
        val now = Density(density, fontScale)
        while (true) {
            // 这里自带的 performLayout 只量这一格自己的字，不管传给它的是哪一段：最长的那一个另外量
            val wide = measurer.measure(longest, Type.caption2.copy(fontSize = size), softWrap = false, maxLines = 1, density = now).size.width
            if (wide <= constraints.maxWidth) return size
            size = (size.toPx() * constraints.maxWidth / wide * 0.99f).toSp() // 多缩一点点：每个字的宽各自取整，正好的可能还差一个像素
        }
    }

    private companion object {
        /** 都是汉字，一样宽：照字数挑 */
        val longest = AppTab.entries.maxBy { it.title.length }.title
    }
}

/**
 * 平板分栏时旁边那一排（iPad 的侧栏）让开的系统栏、挖孔：上下、左边。照系统栏在的时候让：退出全屏时这一排滑进来、状态栏和导航栏还在动画里出来，
 * 这一排、右边的几页不跟着一帧一帧变（Motion.kt）
 */
@OptIn(ExperimentalLayoutApi::class)
private val RAIL_INSETS: WindowInsets
    @Composable get() = WindowInsets.systemBarsIgnoringVisibility.union(WindowInsets.displayCutout)

/** 平板分栏时左边竖着的那一排（iPad 是侧栏、上面的标签栏）：和底下那一排一样的几页、图标、角标，右边一条细线 */
@Composable
private fun TabRail(model: AppModel, state: AppState) {
    val p = palette
    Row(Modifier.fillMaxHeight().keptLayer()) {
        NavigationRail(
            containerColor = p.card,
            windowInsets = RAIL_INSETS.only(WindowInsetsSides.Vertical + WindowInsetsSides.Start),
        ) {
            Spacer(Modifier.height(8.dp))
            for (t in AppTab.entries) {
                val selected = state.tab == t
                val badge = if (t == AppTab.Sharing) state.teamsNeedingAttention else 0
                NavigationRailItem(
                    selected = selected,
                    onClick = { if (selected) model.popToRoot(t) else model.setTab(t) },
                    icon = {
                        BadgedBox(badge = {
                            if (badge > 0) Badge(Modifier.semantics { contentDescription = badge.toString() + " 台电脑的 Team 要处理" }) { Text(badge.toString()) }
                        }) { GlyphIcon(tabGlyph(t)) }
                    },
                    label = { Text(t.title, Modifier.padding(horizontal = 4.dp), style = Type.caption2, maxLines = 1) },
                    colors = NavigationRailItemDefaults.colors(
                        selectedIconColor = p.accent,
                        selectedTextColor = p.accent,
                        indicatorColor = Color.Transparent,
                        unselectedIconColor = p.secondary,
                        unselectedTextColor = p.secondary,
                    ),
                    modifier = Modifier.padding(vertical = 4.dp),
                )
            }
        }
        VerticalDivider(thickness = 0.5.dp, color = p.hairline)
    }
}

/** 和 iPhone 标签栏的图标一样：square.grid.2x2、chart.bar、dollarsign.circle、terminal、person.3 */
private fun tabGlyph(t: AppTab): Glyph = when (t) {
    AppTab.Overview -> Glyph.Grid
    AppTab.Stats -> Glyph.ChartBar
    AppTab.Cost -> Glyph.Dollar
    AppTab.Sessions -> Glyph.Terminal
    AppTab.Sharing -> Glyph.People
}
