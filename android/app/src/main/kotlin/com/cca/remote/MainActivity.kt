package com.cca.remote

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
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
import com.cca.remote.ui.CcaTheme
import com.cca.remote.ui.Root

/**
 * 只有这一个 Activity：界面都在 Compose 里（ui/Root.kt）。经链接（cca-remote://pair?…）打开时交给 AppModel.open：先问一句再配；
 * 点了通知（SystemNotes）回到那个会话的终端。singleTask：已经开着时再点链接、通知，送到这一个（onNewIntent），不另开一个
 */
class MainActivity : ComponentActivity() {
    private val app get() = application as CcaApp
    private val model get() = app.model

    /** Android 13 起发通知要先问：有配对过的电脑（不在演示模式）、还没问过时问一次（iPhone 的 askIfNeeded），答了以后对一遍登记 */
    private val askNotes = registerForActivityResult(ActivityResultContracts.RequestPermission()) { app.pusher.sync() }

    /** 调试版的 TestDriver 要打开的那一页（设置、开源许可）；发布版总是 null */
    private var testRoute by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 内容画到状态栏、导航栏底下（Android 15 起不由 App 选），各页自己让开
        enableEdgeToEdge()
        // 转屏、换深色时重建的，从「最近任务」里重开的（系统带着上一次的 intent），都不再处理同一个 intent（不然又弹一次配对）
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) handle(intent)
        setContent {
            val state by model.state.collectAsState()
            val system = isSystemInDarkTheme()
            val dark = when (state.appearance) {
                Appearance.System -> system
                Appearance.Light -> false
                Appearance.Dark -> true
            }
            // 状态栏、导航栏上的图标照 App 的深浅色（设置里选了和系统不一样的也对）；终端那一页总是深色
            val term = state.terminal != null
            LaunchedEffect(dark, term) {
                val bars = dark || term
                enableEdgeToEdge(
                    statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { bars },
                    navigationBarStyle = SystemBarStyle.auto(LIGHT_SCRIM, DARK_SCRIM) { bars },
                )
            }
            // 全屏显示终端：状态栏、导航栏收起来（从边上划一下暂时出来）
            val full = term && state.terminalFullScreen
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
            CcaTheme(state.appearance) {
                Root(model, app.pusher, state, testRoute) { testRoute = null }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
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

    private fun handle(intent: Intent?) {
        intent ?: return
        if (intent.action == Intent.ACTION_VIEW) intent.dataString?.let { model.open(it) }
        if (intent.action == SystemNotes.ACTION) noteTapped(intent)
        TestDriver.handle(this, intent, model)?.let { testRoute = it }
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

    private companion object {
        // 三键导航时导航栏的底色（和 enableEdgeToEdge 默认的一样）
        val LIGHT_SCRIM = Color.argb(0xe6, 0xFF, 0xFF, 0xFF)
        val DARK_SCRIM = Color.argb(0x80, 0x1b, 0x1b, 0x1b)
    }
}
