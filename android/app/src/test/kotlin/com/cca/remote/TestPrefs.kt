package com.cca.remote

import com.cca.remote.model.Prefs

/** 内存里的设置（AppModel、Pusher 的单元测试用） */
internal class MemPrefs : Prefs {
    private val m = HashMap<String, String>()

    override fun get(key: String): String? = m[key]

    override fun set(key: String, value: String?) {
        if (value == null) m.remove(key) else m[key] = value
    }
}
