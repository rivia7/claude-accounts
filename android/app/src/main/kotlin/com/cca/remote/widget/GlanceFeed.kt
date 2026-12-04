// 小组件的数据和重画（iPhone 上 WidgetKit 管的那一半）：App 写好的那一份（model/Glance.kt 的 GlanceStore）读进来放在进程里，写了新的、
// 到了时间线上的下一个时候（Ticks：闹钟）让所有小组件重画；加小组件时的预览。docs/dev/android.md「小组件」
package com.cca.remote.widget

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.updateAll
import com.cca.remote.BuildConfig
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.GlanceSink
import com.cca.remote.model.GlanceSnapshot
import com.cca.remote.model.GlanceStore
import com.cca.remote.model.GlanceTimeline
import com.cca.remote.model.Prefs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * 整个进程一份（CcaApp.glance）：AppModel 经它写（GlanceSink），小组件经它读（feed：那一份和现在的时间，开着的小组件跟着它重组）。
 * 进程刚起来（桌面叫小组件更新、闹钟到了）时从 GlanceStore 读一次
 */
class GlanceFeed(private val app: Context, private val store: GlanceStore) : GlanceSink {
    data class Feed(val snapshot: GlanceSnapshot?, val now: Double)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val lock = Mutex()
    private var loaded = false
    private val mutable = MutableStateFlow(Feed(null, nowEpoch()))
    val feed: StateFlow<Feed> = mutable.asStateFlow()

    /** 小组件开始画之前（AccountsWidget.provideGlance）：没读过就读一次、时间换成现在，定好下一次的闹钟 */
    suspend fun prepare() {
        fresh()
        schedule()
    }

    /** 没读过就读一次，时间换成现在（读到了才记着：没有、密钥库一时出错的下次再读，不当成没配对一直画下去） */
    private suspend fun fresh(): Feed =
        lock.withLock {
            val s = if (loaded) mutable.value.snapshot else withContext(Dispatchers.IO) { store.read() }.also { loaded = it != null }
            Feed(s, nowEpoch()).also { mutable.value = it }
        }

    /** 换成这一份（null：没有配对的电脑了）：存好、让小组件重画 */
    override suspend fun write(s: GlanceSnapshot?): Boolean {
        val ok = lock.withLock {
            withContext(Dispatchers.IO) { store.write(s) }.also {
                if (it) {
                    loaded = true
                    mutable.value = Feed(s, nowEpoch())
                }
            }
        }
        if (ok) scope.launch { redraw() }
        return ok
    }

    /** 照现在的时间重画（闹钟到了：AccountsWidgetReceiver；Android 12 以前换了深浅色：CcaApp）；做完了叫 done（接收器的 goAsync） */
    fun refresh(done: () -> Unit = {}) {
        scope.launch {
            try {
                fresh()
                redraw()
            } finally {
                done()
            }
        }
    }

    /** 让所有小组件照 feed 重画，再定下一次的闹钟 */
    private suspend fun redraw() {
        try {
            AccountsWidget().updateAll(app)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // 桌面那头出了错（系统的小组件服务不在）：这一次不画，下次写、闹钟到了再画
            Log.w(TAG, "updateAll: " + e)
        }
        schedule()
    }

    /** 定下一次的闹钟：时间线上现在以后的下一个时候（没有小组件时取消） */
    private fun schedule() = Ticks.schedule(app, GlanceTimeline.next(mutable.value.snapshot, nowEpoch()))

    /**
     * 加小组件时的预览（Android 15 起由 App 交画好的，更早的只有名字、说明和图标）：画说明用的那几个账号（GlanceSample），每一版 App 交一次；
     * 系统限了次数，没交成的下次启动再交
     */
    fun previews(prefs: Prefs) {
        if (Build.VERSION.SDK_INT < 35 || prefs.get(PREVIEWS) == BuildConfig.VERSION_NAME) return
        scope.launch {
            val r = try {
                GlanceAppWidgetManager(app).setWidgetPreviews(AccountsWidgetReceiver::class)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w(TAG, "setWidgetPreviews: " + e)
                return@launch
            }
            if (r == GlanceAppWidgetManager.SET_WIDGET_PREVIEWS_RESULT_SUCCESS) prefs.set(PREVIEWS, BuildConfig.VERSION_NAME)
        }
    }

    private companion object {
        const val TAG = "cca-widget"

        /** 设置里记着交过预览的那一版 */
        const val PREVIEWS = "widgetPreviews"
    }
}

/**
 * 时间线上的下一个时候叫小组件重画（iPhone 上 WidgetKit 自己照时间线换）：不叫醒手机的闹钟（RTC），屏幕亮着、手机醒着时才到；没有小组件时不定。
 * 不要精确闹钟的权限：系统给不精确的闹钟最多晚等待的四分之三，近的照它，远的给 10 分钟的窗口（Android 12 起窗口至少 10 分钟）：
 * 到点换字（额度恢复了、用量重置了）最多晚 10 分钟
 */
internal object Ticks {
    const val ACTION = "com.cca.remote.widget.TICK"
    private const val WINDOW_MS = 600_000L

    /** 不到它的照系统的估计（最多晚它的四分之三，正好是 WINDOW_MS） */
    private const val NEAR_MS = WINDOW_MS * 4 / 3

    fun schedule(context: Context, at: Double?) {
        val am = context.getSystemService(AlarmManager::class.java) ?: return
        val pi = PendingIntent.getBroadcast(
            context, 0, Intent(context, AccountsWidgetReceiver::class.java).setAction(ACTION),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val widgets = context.getSystemService(AppWidgetManager::class.java)
        if (at == null || widgets == null || widgets.getAppWidgetIds(ComponentName(context, AccountsWidgetReceiver::class.java)).isEmpty()) {
            am.cancel(pi)
            return
        }
        val ms = (at * 1000).toLong()
        if (ms - System.currentTimeMillis() > NEAR_MS) am.setWindow(AlarmManager.RTC, ms, WINDOW_MS, pi) else am.set(AlarmManager.RTC, ms, pi)
    }
}
