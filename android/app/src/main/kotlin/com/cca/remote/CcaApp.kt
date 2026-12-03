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
import com.cca.remote.model.Prefs
import java.io.File
import java.util.concurrent.Executor

/**
 * 进程里只有一份的东西：AppModel（配对、会话列表），界面换来换去（转屏、深色）它不跟着重建。
 * 密钥、配对表存在 App 自己的、不备份的目录（noBackupFilesDir/remote，Store.kt），设置存在 SharedPreferences「cca」
 */
class CcaApp : Application() {
    lateinit var model: AppModel
        private set

    override fun onCreate() {
        super.onCreate()
        // :kit 的事件（Attachment 的回调）交到主线程；它算多久没听到对面用开机以来的时间（睡着时也走、不受改系统时间影响）
        val main = Handler(Looper.getMainLooper())
        com.cca.remote.kit.mainExecutor = Executor { main.post(it) }
        com.cca.remote.kit.monotonicClock = { SystemClock.elapsedRealtimeNanos() / 1e9 }
        val store = FileStore(File(noBackupFilesDir, "remote"), KeystoreBox())
        model = AppModel(SharedPrefs(getSharedPreferences("cca", Context.MODE_PRIVATE)), { name -> LiveBackend(store, name) }, defaultName())
    }

    /** 没改过时这台手机在电脑那头的名字（iPhone 的是「我的 iPhone」「我的 iPad」）：不取系统里的设备名（可能带着人名） */
    private fun defaultName(): String = if (resources.configuration.smallestScreenWidthDp >= 600) "我的 Android 平板" else "我的 Android 手机"
}

private class SharedPrefs(private val p: SharedPreferences) : Prefs {
    override fun get(key: String): String? = p.getString(key, null)

    override fun set(key: String, value: String?) {
        val e = p.edit()
        if (value == null) e.remove(key) else e.putString(key, value)
        e.apply()
    }
}
