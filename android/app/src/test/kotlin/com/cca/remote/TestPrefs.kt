package com.cca.remote

import com.cca.remote.model.Backend
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.Prefs
import kotlinx.coroutines.Dispatchers

/** 内存里的设置（AppModel、Pusher 的单元测试用） */
internal class MemPrefs : Prefs {
    private val m = HashMap<String, String>()

    override fun get(key: String): String? = m[key]

    override fun set(key: String, value: String?) {
        if (value == null) m.remove(key) else m[key] = value
    }
}

/** 演示的数据，当成真的（不是演示模式：拖完的先后、关掉的提示卡片写进设置） */
internal class Listed : Backend by DemoBackend(Dispatchers.Unconfined) {
    override val isDemo = false
}
