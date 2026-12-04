package com.cca.remote

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import com.cca.remote.model.AppModel
import com.cca.remote.model.FileStore
import com.cca.remote.model.KeystoreBox
import com.cca.remote.model.LiveBackend
import com.cca.remote.model.Notifier
import com.cca.remote.model.Prefs
import com.cca.remote.model.Pusher
import java.io.File
import java.security.SecureRandom
import java.util.concurrent.Executor

/**
 * 进程里只有一份的东西：AppModel（配对、会话列表），界面换来换去（转屏、深色）它不跟着重建；会话里的通知（Notifier）、直推（Pusher：
 * 在后台连着服务器收通知，PushService 让进程一直活着）。密钥、配对表存在 App 自己的、不备份的目录（noBackupFilesDir/remote，Store.kt），
 * 设置存在 SharedPreferences「cca」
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

    /** 点通知打开 App 时带的暗号（SystemNotes）：头一次启动时随机生成，存在 App 自己的设置里 */
    lateinit var noteSecret: String
        private set

    override fun onCreate() {
        super.onCreate()
        // :kit 的事件（Attachment 的回调）交到主线程；它算多久没听到对面用开机以来的时间（睡着时也走、不受改系统时间影响）
        val main = Handler(Looper.getMainLooper())
        com.cca.remote.kit.mainExecutor = Executor { main.post(it) }
        com.cca.remote.kit.monotonicClock = { SystemClock.elapsedRealtimeNanos() / 1e9 }
        val store = FileStore(File(noBackupFilesDir, "remote"), KeystoreBox())
        val prefs = SharedPrefs(getSharedPreferences("cca", Context.MODE_PRIVATE))
        noteSecret = prefs.get(NOTE_SECRET) ?: ByteArray(16).also { SecureRandom().nextBytes(it) }
            .joinToString("") { b -> "%02x".format(b) }
            .also { prefs.set(NOTE_SECRET, it) }
        SystemNotes.channels(this)
        notifier = Notifier(SystemNotes(this) { noteSecret })
        model = AppModel(prefs, { name -> LiveBackend(store, name) }, defaultName(), notifier = notifier)
        push = AndroidPush(this, prefs)
        pusher = Pusher(prefs, checkNotNull(model.pushLink), push, notifier)
        pusher.follow(model.state)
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
