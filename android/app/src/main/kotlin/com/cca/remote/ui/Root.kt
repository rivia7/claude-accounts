package com.cca.remote.ui

import androidx.compose.animation.AnimatedContentTransitionScope.SlideDirection
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.PairPhase
import com.cca.remote.model.TerminalSession

/** 导航的几页（字符串路由）：首页（没配对过是欢迎页，配对过是会话列表）、设置、开源许可。配对那一页照 AppModel.pairing 盖在上面 */
object Routes {
    const val HOME = "home"
    const val SETTINGS = "settings"
    const val LICENSES = "licenses"
}

/**
 * 最外面一层（iPhone 的 RootView）：没配对过是欢迎页，配对过是「远程会话」（账号的几页 A6 才有，那时换成底下一排）；
 * 设置、开源许可推进导航里；接入的会话的终端从右边推进来盖在上面（AppState.terminal，iPhone 是推进导航里的一页）；
 * 配对是盖在上面的一整页（iPhone 是弹出的一页）；底下浮着的提示在最上面
 */
@Composable
fun Root(model: AppModel, state: AppState, testRoute: String?, routeTaken: () -> Unit) {
    val nav = rememberNavController()
    LaunchedEffect(testRoute) {
        val r = testRoute ?: return@LaunchedEffect
        if (r == Routes.LICENSES) nav.navigate(Routes.SETTINGS)
        nav.navigate(r)
        routeTaken()
    }
    // testTag 在 uiautomator 里看得到（resource-id）：box.sh 的 drag_check 找会话那几行
    Box(Modifier.fillMaxSize().background(palette.grouped).semantics { testTagsAsResourceId = true }) {
        // 导航的几页只拿 model（各自读 state）：图里不捕获一直在变的东西，免得每次刷新都重建导航图
        // 盖着终端、配对那一页的时候下面这几页摸不到：读屏不念、键盘的焦点进不去（手指由上面那一层接住）
        val covered = state.terminal != null || state.pairing != null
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
                Settings(model, back = { nav.popBackStack() }, openLicenses = { nav.navigate(Routes.LICENSES) })
            }
            composable(Routes.LICENSES) { Licenses(back = { nav.popBackStack() }) }
        }
        // 终端：退出去的那一段动画里 terminal 已经是 null，画的还是刚才那一个（已经断开了，不会再接上）
        val lastTerm = remember { mutableStateOf<TerminalSession?>(null) }
        state.terminal?.let { lastTerm.value = it }
        AnimatedVisibility(state.terminal != null, enter = slideInHorizontally(tween(280)) { it }, exit = slideOutHorizontally(tween(280)) { it }) {
            lastTerm.value?.let { TerminalScreen(model, it, state.terminalFullScreen, state.demo) }
        }
        // 收起来的那一段动画里 pairing 已经是 null：画的还是刚才那一步
        val last = remember { mutableStateOf<PairPhase?>(null) }
        state.pairing?.let { last.value = it }
        AnimatedVisibility(state.pairing != null, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            last.value?.let { PairScreen(model, it, state.demo) }
        }
        ToastHost(state.toast) { model.dismissToast() }
    }
}

@Composable
private fun Home(model: AppModel, openSettings: () -> Unit) {
    val state by model.state.collectAsState()
    if (state.peers.isEmpty()) Welcome(model, state.demo, openSettings) else Sessions(model, state, openSettings)
}
