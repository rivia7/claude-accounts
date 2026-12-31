package com.cca.remote

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import com.cca.remote.model.AppModel
import com.cca.remote.model.FileStore
import com.cca.remote.model.GlanceStore
import com.cca.remote.model.KeystoreBox
import com.cca.remote.model.LiveBackend
import com.cca.remote.model.Notifier
import com.cca.remote.model.Prefs
import com.cca.remote.model.Pusher
import com.cca.remote.widget.GlanceFeed
import java.io.File
import java.security.SecureRandom
import java.util.concurrent.Executor

/**
 * 进程里只有一份的东西：AppModel（配对、会话列表），界面换来换去（转屏、深色）它不跟着重建；会话里的通知（Notifier）、直推（Pusher：
 * 在后台连着服务器收通知，PushService 让进程一直活着）、小组件的数据（GlanceFeed）。密钥、配对表存在 App 自己的、不备份的目录
 * （noBackupFilesDir/remote，Store.kt），小组件的那一份在旁边的 glance.bin（同一把钥匙封着，GlanceStore），设置存在 SharedPreferences「cca」
 */
class CcaApp : Application() {
    lateinit var model: AppModel
        private set

    /** 会话里的通知弹成系统的通知（接着的会话推来的、直推收到的都经它） */
    lateinit var notifier: Notifier
        private set

    /** 直推：连着配对的电脑所在的服务器收通知 */
    lateinit var pusher: Pusher
        private set

    /** 前台服务、唤醒锁、通知的权限（Pusher、PushService、PushReceiver 用） */
    lateinit var push: AndroidPush
        private set

    /** 小组件的数据：AppModel 写、小组件读（widget/） */
    lateinit var glance: GlanceFeed
        private set

    /** 局域网直连要的权限（Android 17 起）：kit 照它决定直不直接连，MainActivity 照它问 */
    lateinit var localNetwork: LocalNetwork
        private set

    /** 现在是不是深色（换了的话 Android 12 以前的小组件要重画） */
    private var night = 0

    /** 系统的字号是平常的几倍（换了的话小组件要重画） */
    private var fontScale = 1f

    /** 点通知打开 App 时带的暗号（SystemNotes）：头一次启动时随机生成，存在 App 自己的设置里 */
    lateinit var noteSecret: String
        private set

    override fun onCreate() {
        super.onCreate()
        // :kit 的事件（Attachment 的回调）交到主线程；它算多久没听到对面用开机以来的时间（睡着时也走、不受改系统时间影响）
        val main = Handler(Looper.getMainLooper())
        com.cca.remote.kit.mainExecutor = Executor { main.post(it) }
        com.cca.remote.kit.monotonicClock = { SystemClock.elapsedRealtimeNanos() / 1e9 }
        val box = KeystoreBox()
        val store = FileStore(File(noBackupFilesDir, "remote"), box)
        val prefs = SharedPrefs(getSharedPreferences("cca", Context.MODE_PRIVATE))
        noteSecret = prefs.get(NOTE_SECRET) ?: ByteArray(16).also { SecureRandom().nextBytes(it) }
            .joinToString("") { b -> "%02x".format(b) }
            .also { prefs.set(NOTE_SECRET, it) }
        SystemNotes.channels(this)
        notifier = Notifier(SystemNotes(this) { noteSecret })
        glance = GlanceFeed(this, GlanceStore(noBackupFilesDir, box))
        glance.previews(prefs)
        night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        fontScale = resources.configuration.fontScale
        localNetwork = LocalNetwork(this, prefs)
        val lan = localNetwork
        val backend = { name: String ->
            LiveBackend(store, name).also {
                it.client.lanAllowed = lan::allowed
                it.client.lanWanted = lan::want
            }
        }
        model = AppModel(prefs, backend, defaultName(), notifier = notifier, glance = glance)
        push = AndroidPush(this, prefs)
        pusher = Pusher(prefs, checkNotNull(model.pushLink), push, notifier)
        pusher.follow(model.state)
    }

    /**
     * 换了深浅色：Android 12 以前小组件的颜色是 Glance 画的时候照当时的深浅色定下的，进程在就马上重画（不在时等下一次重画：
     * docs/dev/android.md「小组件」）；12 起两套颜色都交给了桌面，它自己换。换了系统的字号：放几个账号、右边那句话折不折行是照字的大小量好的，
     * 也马上重画
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        val n = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK
        val dayNight = n != night
        val text = newConfig.fontScale != fontScale
        night = n
        fontScale = newConfig.fontScale
        if (text || (dayNight && Build.VERSION.SDK_INT < 31)) glance.refresh()
    }

    /** 没改过时这台手机在电脑那头的名字（iPhone 的是「我的 iPhone」「我的 iPad」）：不取系统里的设备名（可能带着人名） */
    private fun defaultName(): String = if (resources.configuration.smallestScreenWidthDp >= 600) "我的 Android 平板" else "我的 Android 手机"

    private companion object {
        const val NOTE_SECRET = "noteSecret"
    }
}

private class SharedPrefs(private val p: SharedPreferences) : Prefs {
    override fun get(key: String): String? = p.getString(key, null)

    override fun set(key: String, value: String?) {
        val e = p.edit()
        if (value == null) e.remove(key) else e.putString(key, value)
        e.apply()
    }
}
