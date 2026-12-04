package com.cca.remote

import android.app.Activity
import android.content.Intent
import com.cca.remote.model.AppModel
import com.cca.remote.model.KeyCommand

/** 发布版：什么都不做（调试版的那一份在 src/debug：截图、模拟器里的端到端用它摆界面），intent 里带什么都不认 */
object TestDriver {
    @Suppress("UNUSED_PARAMETER")
    fun handle(activity: Activity, intent: Intent, model: AppModel): String? = null

    @Suppress("UNUSED_PARAMETER")
    fun keyCommand(c: KeyCommand) = Unit
}
