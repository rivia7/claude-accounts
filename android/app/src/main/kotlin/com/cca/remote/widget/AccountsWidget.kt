// 「账号额度」小组件（iPhone 的 ios/Widgets/CcaWidgets.swift）：主屏幕上一眼看到各个账号现在怎样（Mac App 菜单栏面板的那一份）。只读 App 写好的
// 那一份（GlanceFeed），不联网、拿不到配对的密钥。docs/dev/android.md「小组件」
package com.cca.remote.widget

import android.content.Context
import android.content.Intent
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.glance.GlanceId
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.PreviewSizeMode
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.provideContent
import androidx.glance.currentState
import com.cca.remote.CcaApp
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.GlanceSample

/** 一个工具（加小组件时选，默认 Claude：WidgetSetup）的账号，每个一行；照桌面给的大小排（SizeMode.Exact，GlanceView） */
class AccountsWidget : GlanceAppWidget() {
    override val sizeMode: SizeMode = SizeMode.Exact

    /** 预览照「小的」「宽的」各画一份（桌面照预览框的大小挑） */
    override val previewSizeMode: PreviewSizeMode = SizeMode.Responsive(setOf(DpSize(170.dp, 170.dp), DpSize(350.dp, 170.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val glance = (context.applicationContext as CcaApp).glance
        glance.prepare()
        provideContent {
            val feed by glance.feed.collectAsState()
            GlanceView(feed.snapshot, currentState(TOOL) ?: DEFAULT_TOOL, feed.now)
        }
    }

    /** 加小组件时的预览（Android 15 起）：说明用的那几个账号 */
    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        val now = nowEpoch()
        provideContent { GlanceView(GlanceSample.snapshot(now), DEFAULT_TOOL, now) }
    }

    companion object {
        /** 这个小组件看哪个工具（Glance 给每个小组件存的那一份里） */
        val TOOL = stringPreferencesKey("tool")
        const val DEFAULT_TOOL = "claude"
    }
}

/**
 * 小组件的接收器：桌面叫它更新、改大小、删掉（Glance 处理），闹钟叫它照现在的时间重画（Ticks）。不对外开放：系统的小组件服务照样发得进来，
 * 别的 App 发不进来
 */
class AccountsWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = AccountsWidget()

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Ticks.ACTION) return super.onReceive(context, intent)
        val pending = goAsync()
        (context.applicationContext as CcaApp).glance.refresh { pending.finish() }
    }

    /** 最后一个小组件也删掉了：不再定闹钟 */
    override fun onDisabled(context: Context) {
        super.onDisabled(context)
        Ticks.schedule(context, null)
    }
}
