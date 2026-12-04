// 加小组件、改小组件时选看哪个工具的账号（iPhone 的 GlanceConfig：「工具」，默认 Claude）。docs/dev/android.md「小组件」
package com.cca.remote.widget

import android.app.Activity
import android.app.AlertDialog
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import androidx.datastore.preferences.core.Preferences
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.state.getAppWidgetState
import androidx.glance.appwidget.state.updateAppWidgetState
import androidx.glance.state.PreferencesGlanceStateDefinition
import com.cca.remote.model.AccountShelf
import com.cca.remote.ui.Texts
import com.cca.remote.ui.toolName
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Android 12 起可以不选（configuration_optional：先照默认的放上去，长按小组件再改），更早的加的时候先问这一句。对外开放：桌面（别的 App）
 * 要能打开它；带的小组件编号不是这个 App 的小组件就什么都不做，直接关掉
 */
class WidgetSetup : Activity() {
    private val scope = MainScope()
    private var id = AppWidgetManager.INVALID_APPWIDGET_ID
    private var picked = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 没选就退出：桌面照「没加成」办（Android 12 以前的不加这个小组件，之后的改小组件照旧）
        setResult(RESULT_CANCELED)
        id = intent?.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID) ?: AppWidgetManager.INVALID_APPWIDGET_ID
        val mine = ComponentName(this, AccountsWidgetReceiver::class.java)
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID || getSystemService(AppWidgetManager::class.java)?.getAppWidgetInfo(id)?.provider != mine) {
            finish()
            return
        }
        val glanceId = GlanceAppWidgetManager(this).getGlanceIdBy(id)
        scope.launch {
            val now = getAppWidgetState<Preferences>(this@WidgetSetup, PreferencesGlanceStateDefinition, glanceId)[AccountsWidget.TOOL]
            val tools = AccountShelf.knownTools
            val dark = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
            val theme = if (dark) android.R.style.Theme_DeviceDefault_Dialog_Alert else android.R.style.Theme_DeviceDefault_Light_Dialog_Alert
            AlertDialog.Builder(this@WidgetSetup, theme)
                .setTitle(PICK)
                .setSingleChoiceItems(tools.map { Texts.toolName(it) }.toTypedArray(), tools.indexOf(now ?: AccountsWidget.DEFAULT_TOOL)) { d, i ->
                    picked = true
                    d.dismiss()
                    pick(glanceId, tools[i])
                }
                .setNegativeButton("取消", null)
                .setOnDismissListener { if (!picked) finish() }
                .show()
        }
    }

    private fun pick(glanceId: androidx.glance.GlanceId, tool: String) {
        scope.launch {
            updateAppWidgetState(this@WidgetSetup, glanceId) { it[AccountsWidget.TOOL] = tool }
            AccountsWidget().update(this@WidgetSetup, glanceId)
            setResult(RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
            finish()
        }
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    private companion object {
        /** iPhone 的 GlanceConfig 的说明（「选显示哪个工具的账号。」）当标题 */
        const val PICK = "选显示哪个工具的账号"
    }
}
