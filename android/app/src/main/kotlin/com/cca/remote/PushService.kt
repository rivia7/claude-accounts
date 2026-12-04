package com.cca.remote

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import com.cca.remote.model.Prefs
import com.cca.remote.model.PushSystem
import com.cca.remote.model.Pusher
import com.cca.remote.ui.Texts
import com.cca.remote.ui.pushLink
import com.cca.remote.ui.pushTitle
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * 直推的前台服务（Pusher 有要连着的服务器时开，没有了停）：让进程在后台一直活着、连接不被系统收走，手机待机（Doze）时也照样收
 * （类型 remoteMessaging：接收别处发来的消息）。通知栏里常驻一条，说连着、正在连哪几台服务器。另外两件事：
 * - 网络换了、断了又回来（默认网络的回调）：Pusher.networkBack，连着的马上说一声、等着重连的马上连
 * - 定时叫醒（AlarmManager 的 setAndAllowWhileIdle，ELAPSED_REALTIME_WAKEUP）：手机睡着时连接自己的定时器不走，隔服务器给的 ping 秒
 *   叫醒一次（待机久了系统会推迟、合并），PushReceiver 收到 TICK 调 Pusher.tick
 * 开机、App 更新以后（PushReceiver），上次连着的接着开
 */
class PushService : Service() {
    private val app get() = application as CcaApp
    private val scope = MainScope()
    private var started = false
    private var net: ConnectivityManager.NetworkCallback? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // 先进前台（startForegroundService 以后限时要做；没做就停的话系统让 App 崩掉），已经不该连着了再停
        if (!foreground()) {
            stopSelf()
            return START_NOT_STICKY
        }
        running = true
        if (!app.pusher.wasListening()) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (!started) {
            started = true
            val nm = getSystemService(NotificationManager::class.java)
            scope.launch {
                app.pusher.state.map { Texts.pushLink(it) }.distinctUntilChanged().collect { nm.notify(ID, notification(it)) }
            }
            watchNetwork()
            schedule(this, app.pusher)
        }
        // 进程被系统收走了（内存不够）：系统再开它，CcaApp 起来时 Pusher 照记着的接着连
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        scope.cancel()
        net?.let { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(it) }
        getSystemService(AlarmManager::class.java).cancel(tick(this))
        super.onDestroy()
    }

    private fun foreground(): Boolean =
        try {
            val n = notification(Texts.pushLink(app.pusher.state.value))
            if (Build.VERSION.SDK_INT >= 34) startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING) else startForeground(ID, n)
            true
        } catch (e: RuntimeException) {
            // 在后台开不了（Android 12 起的 ForegroundServiceStartNotAllowedException）、权限不对（SecurityException）：下次 App 到前台再开
            false
        }

    /** 常驻的那一条：不响，点了打开 App */
    private fun notification(text: String): Notification {
        val open = Intent(this, MainActivity::class.java).setAction(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return Notification.Builder(this, SystemNotes.LINK)
            .setSmallIcon(R.drawable.ic_note)
            .setColor(SystemNotes.COLOR)
            .setContentTitle(Texts.pushTitle)
            .setContentText(text)
            .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setOngoing(true)
            .setShowWhen(false)
            .setCategory(Notification.CATEGORY_SERVICE)
            .build()
    }

    /** 默认网络换了（Wi-Fi 和移动数据之间）、断了又回来：旧的连接在新的网络上多半不通了，叫 Pusher 马上看一眼。刚开始看时的那一个不算 */
    private fun watchNetwork() {
        val cb = object : ConnectivityManager.NetworkCallback() {
            private var current: Network? = null
            private var lost = false

            override fun onAvailable(network: Network) {
                val back = lost || (current != null && current != network)
                current = network
                lost = false
                if (back) app.pusher.networkBack()
            }

            override fun onLost(network: Network) {
                if (network == current) {
                    current = null
                    lost = true
                }
            }
        }
        try {
            getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(cb, Handler(Looper.getMainLooper()))
            net = cb
        } catch (e: RuntimeException) {
            // 回调登记得太多了（TooManyRequestsException）：不看网络，靠定时叫醒
        }
    }

    companion object {
        /** 常驻的那一条通知的编号 */
        const val ID = 1
        const val TICK = "com.cca.remote.TICK"

        /** 进了前台、还没停（onStartCommand 到 onDestroy）：开着的不再开（AndroidPush），定时叫醒时看它还在不在 */
        @Volatile
        var running = false
            private set

        private fun tick(ctx: Context): PendingIntent =
            PendingIntent.getBroadcast(
                ctx,
                0,
                Intent(ctx, PushReceiver::class.java).setAction(TICK),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )

        /** 定下一次叫醒：隔连着的服务器说的 ping 秒（定过的换成这一次） */
        fun schedule(ctx: Context, pusher: Pusher) {
            val at = SystemClock.elapsedRealtime() + (pusher.pingSecs() * 1000).toLong()
            ctx.getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, tick(ctx))
        }
    }
}

/**
 * 开机、App 更新以后：上次连着收通知的，接着开前台服务（系统只在这两个广播里准许在后台开）。前台服务的定时叫醒（TICK）：
 * 唤醒锁在这里就拿住（闹钟只保证 onReceive 这一会儿醒着），定好下一次，等连接听到回音、重连完了放开
 */
class PushReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as CcaApp
        when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> if (app.pusher.wasListening()) app.push.startService()
            PushService.TICK -> if (PushService.running) {
                val release = app.push.hold(((Pusher.TICK_HOLD + 5) * 1000).toLong())
                PushService.schedule(context, app.pusher)
                app.pusher.tick(release)
            }
        }
    }
}

/** 推送在这台手机上要的（Pusher 的 PushSystem）：能不能发通知、省电优化、前台服务、唤醒锁 */
class AndroidPush(private val ctx: Context, private val prefs: Prefs) : PushSystem {
    /** 问过这台手机能不能发通知了（Android 13 起系统弹的那一句：MainActivity 在有配对过的电脑时问一次）：问过以后不让发就是「已关闭」 */
    fun wasAsked(): Boolean = prefs.get(ASKED) != null

    fun asked() {
        prefs.set(ASKED, "1")
    }

    override fun allowed(): Boolean? {
        if (ctx.getSystemService(NotificationManager::class.java).areNotificationsEnabled()) return true
        val ask = Build.VERSION.SDK_INT >= 33 &&
            ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        return if (ask && !wasAsked()) null else false
    }

    override fun batteryLimited(): Boolean = !ctx.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(ctx.packageName)

    override fun startService() {
        if (PushService.running) return
        try {
            ctx.startForegroundService(Intent(ctx, PushService::class.java))
        } catch (e: RuntimeException) {
            // 在后台开不了（Android 12 起）：下次 App 到前台（Pusher.foreground）再开
        }
    }

    /** 还没进前台的不停（startForegroundService 以后没进前台就停，系统让 App 崩掉）：它进了前台自己看该不该停 */
    override fun stopService() {
        if (PushService.running) ctx.stopService(Intent(ctx, PushService::class.java))
    }

    override fun hold(ms: Long): () -> Unit {
        val w = ctx.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "cca:push")
        w.setReferenceCounted(false)
        w.acquire(ms)
        return { if (w.isHeld) w.release() }
    }

    private companion object {
        /** 设置里的键（Android 才有：iPhone 问没问过由系统记着） */
        const val ASKED = "pushAsked"
    }
}
