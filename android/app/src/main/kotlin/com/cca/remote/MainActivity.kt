package com.cca.remote

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import android.view.KeyboardShortcutGroup
import android.view.KeyboardShortcutInfo
import android.view.Menu
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.cca.remote.model.Appearance
import com.cca.remote.model.KeyCommand
import com.cca.remote.ui.CcaTheme
import com.cca.remote.ui.Root
import com.cca.remote.ui.Routes
import com.cca.remote.ui.isWide

/**
 * 只有这一个 Activity：界面都在 Compose 里（ui/Root.kt）。经链接（配对的 cca-remote://pair?…、别人共享会话的 cca-remote://share?…）打开时交给 AppModel.open：先问一句再配、再打开；
 * 点了通知（SystemNotes）回到那个会话的终端。singleTask：已经开着时再点链接、通知，送到这一个（onNewIntent），不另开一个。
 * 转屏、改窗口大小不重建（清单的 configChanges）：照窗口设平板分栏（AppState.wide）。接着键盘时的快捷键（KeyCommand）在这里先看
 */
class MainActivity : ComponentActivity() {
    private val app get() = application as CcaApp
    private val model get() = app.model

    /** Android 13 起发通知要先问：有配对过的电脑（不在演示模式）、还没问过时问一次（iPhone 的 askIfNeeded），答了以后对一遍登记 */
    private val askNotes = registerForActivityResult(ActivityResultContracts.RequestPermission()) { app.pusher.sync() }

    /** 局域网直连要的权限（LocalNetwork，Android 17 起）：答了什么都不用马上做，下次接入时照新的权限 */
    private val askLan = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    /** 要打开的那一页（快捷键：设置、换页时回到底下那几页；调试版的 TestDriver：设置、开源许可）：Root 打开了置回 null */
    private var routeAsk by mutableStateOf<String?>(null)

    /** 现在在哪一页（Root 说的）：快捷键照它看能不能用；全屏显示终端只在底下那几页 */
    private var route by mutableStateOf(Routes.HOME)

    /** 吞掉了按下去的这个键（快捷键）：它按住连发的、抬起来的那一下也吞掉，不交给终端、系统 */
    private var swallowed: Int? = null

    /** 上次在后台被系统关掉以前正看着的终端（AppModel.viewedTerminalMark）：到前台时（onResume）交给 AppModel.restore，之后是 null */
    private var restoring: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 内容画到状态栏、导航栏底下（Android 15 起不由 App 选），各页自己让开
        enableEdgeToEdge()
        // 平板上够宽的分栏：先照现在的窗口设好，头一帧就是对的
        model.setWide(resources.configuration.isWide)
        // 系统重建的（换了语言这些；转屏、改窗口大小、换深色不重建），从「最近任务」里重开的（系统带着上一次的 intent），都不再处理
        // 同一个 intent（不然又弹一次配对）
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) handle(intent)
        // 系统在后台关掉 App 以前记下的（onSaveInstanceState）：等到了前台再接回。这期间来的（点了通知、小组件：onNewIntent 在 onResume
        // 以前到）先算，照用户点的
        restoring = savedInstanceState?.getString(VIEWED).orEmpty()
        setContent {
            val state by model.state.collectAsState()
            val system = isSystemInDarkTheme()
            val dark = when (state.appearance) {
                Appearance.System -> system
                Appearance.Light -> false
                Appearance.Dark -> true
            }
            // 全屏显示终端（平板分栏时也是：和 iPad 不一样，iPad 留着状态栏）：状态栏、导航栏收起来（从边上划一下暂时出来）。
            // 平板在设置、开源许可那一页时不算（分栏在底下那几页里）；手机上整页的终端盖在最上面，盖着设置时也算
            val full = state.terminalFullScreenShown && (route == Routes.HOME || !state.wide)
            // 状态栏、导航栏上的图标照 App 的深浅色（设置里选了和系统不一样的也对）；手机上终端那一页、全屏的分栏（黑底）总是深色
            val term = full || (!state.wide && state.terminal != null)
            LaunchedEffect(dark, term) {
                val bars = dark || term
                enableEdgeToEdge(
                    statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { bars },
                    navigationBarStyle = SystemBarStyle.auto(LIGHT_SCRIM, DARK_SCRIM) { bars },
                )
            }
            LaunchedEffect(full) {
                val bars = WindowCompat.getInsetsController(window, window.decorView)
                if (full) {
                    bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                    bars.hide(WindowInsetsCompat.Type.systemBars())
                } else {
                    bars.show(WindowInsetsCompat.Type.systemBars())
                }
            }
            val paired = !state.demo && state.peers.isNotEmpty()
            LaunchedEffect(paired) { if (paired) askIfNeeded() }
            // 有能局域网直连的会话、还没问过本地网络的权限（LocalNetwork）：问一次
            val lanWanted by app.localNetwork.wanted.collectAsState()
            LaunchedEffect(lanWanted) { if (lanWanted) askLanIfNeeded() }
            CcaTheme(state.appearance) {
                Root(model, app.pusher, state, routeAsk, routeTaken = { routeAsk = null }, onRoute = { route = it })
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        model.setWide(newConfig.isWide)
    }

    /**
     * 接着键盘时的快捷键（KeyCommand）：在终端、别的控件之前先看，用得了的做掉、吞掉（连同按住连发的、抬起来的那一下）；用不了的照常往下交
     */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val held = swallowed
        if (held != null && event.keyCode == held) {
            if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount > 0) {
                if (event.action == KeyEvent.ACTION_UP) swallowed = null
                return true
            }
            swallowed = null
        }
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
            val c = KeyCommand.of(event.keyCode, event.isMetaPressed, event.isShiftPressed, event.isCtrlPressed, event.isAltPressed)
            if (c != null && c.enabled(model.state.value, route == Routes.HOME)) {
                swallowed = event.keyCode
                command(c)
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    /** 做一个快捷键：设置推进导航里；换页时在设置那一页的先回到底下那几页 */
    private fun command(c: KeyCommand) {
        TestDriver.keyCommand(c)
        when {
            c == KeyCommand.Settings -> routeAsk = Routes.SETTINGS
            c.tab != null -> {
                if (route != Routes.HOME) routeAsk = Routes.HOME
                model.run(c)
            }
            else -> model.run(c)
        }
    }

    /** 系统的快捷键列表（Meta+/）里列上这几个：现在用不了的也列（那里看不出哪几个是灰的） */
    override fun onProvideKeyboardShortcuts(data: MutableList<KeyboardShortcutGroup>?, menu: Menu?, deviceId: Int) {
        super.onProvideKeyboardShortcuts(data, menu, deviceId)
        val s = model.state.value
        val items = KeyCommand.entries.map { c ->
            KeyboardShortcutInfo(c.title(s), c.keyCode, KeyEvent.META_CTRL_ON or KeyEvent.META_ALT_ON or (if (c.shift) KeyEvent.META_SHIFT_ON else 0))
        }
        data?.add(KeyboardShortcutGroup(getString(R.string.app_name), items))
        // 终端里的（TermView.key 管的）：粘贴（iPad 上 ⌘V 在系统的「编辑」里）
        if (s.viewingTerminal) {
            val paste = KeyboardShortcutInfo("粘贴", KeyEvent.KEYCODE_V, KeyEvent.META_CTRL_ON or KeyEvent.META_ALT_ON)
            data?.add(KeyboardShortcutGroup("终端", listOf(paste)))
        }
    }

    override fun onStart() {
        super.onStart()
        model.setForeground(true)
        // 系统设置里的通知开关、省电优化可能改过：对一遍登记，断了等着重连的马上连
        app.pusher.foreground()
    }

    override fun onStop() {
        model.setForeground(false)
        super.onStop()
    }

    /** 打开以后头一次到前台（iPhone 的头一次 .active）：上次被系统关掉以前正看着的终端照样接上（AppModel.restore，一个进程里只接一次） */
    override fun onResume() {
        super.onResume()
        restoring?.let {
            restoring = null
            model.restore(it)
        }
    }

    /**
     * 正看着的终端（AppModel.viewedTerminalMark）：系统在后台关掉 App 时随着这一页留着，下次打开照它接上（iPhone 的 @SceneStorage）；
     * 用户自己从「最近任务」里划掉、强行停止的，系统不留
     */
    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(VIEWED, model.viewedTerminalMark)
    }

    private fun handle(intent: Intent?) {
        intent ?: return
        if (intent.action == Intent.ACTION_VIEW) intent.dataString?.let { model.open(it) }
        if (intent.action == SystemNotes.ACTION) noteTapped(intent)
        TestDriver.handle(this, intent, model)?.let { routeAsk = it }
    }

    /** 点了通知：暗号对得上才认（别的 App 冒充不了），回到那个会话的终端；额度的通知打开那个账号的那一页 */
    private fun noteTapped(i: Intent) {
        if (i.getStringExtra(SystemNotes.SECRET) != app.noteSecret) return
        val peer = i.getStringExtra(SystemNotes.PEER) ?: return
        val account = i.getStringExtra(SystemNotes.ACCOUNT)
        if (account != null) {
            model.openAccount(peer, account)
        } else {
            val sid = i.getStringExtra(SystemNotes.SID) ?: return
            model.reopen(peer, sid, i.getBooleanExtra(SystemNotes.VIEW, false))
        }
    }

    private fun askIfNeeded() {
        if (Build.VERSION.SDK_INT < 33 || app.push.wasAsked()) return
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        app.push.asked()
        askNotes.launch(Manifest.permission.POST_NOTIFICATIONS)
    }

    private fun askLanIfNeeded() {
        val lan = app.localNetwork
        lan.markAsked()
        if (!lan.allowed()) askLan.launch(LocalNetwork.PERMISSION)
    }

    private companion object {
        /** onSaveInstanceState 里记正看着的终端的键（iPhone 的 @SceneStorage("viewedTerminal")） */
        const val VIEWED = "viewedTerminal"

        // 三键导航时导航栏的底色（和 enableEdgeToEdge 默认的一样）
        val LIGHT_SCRIM = Color.argb(0xe6, 0xFF, 0xFF, 0xFF)
        val DARK_SCRIM = Color.argb(0x80, 0x1b, 0x1b, 0x1b)
    }
}
