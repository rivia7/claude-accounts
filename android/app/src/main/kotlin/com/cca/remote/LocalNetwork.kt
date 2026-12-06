package com.cca.remote

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import com.cca.remote.model.Prefs
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * 局域网直连要的权限（docs/dev/android.md「终端」的「局域网直连」）：Android 17 起（targetSdk 37）连局域网里的地址要用户同意
 * ACCESS_LOCAL_NETWORK（「附近的设备」那一组，运行时问）；没同意的连接等满了才放弃，所以没同意时不直接连，照旧经服务器中转
 * （RemoteClient.lanAllowed；iPhone 上没同意「本地网络」也是经服务器）。有能直接连的会话（说明里有和这台手机在同一个网段里的地址）
 * 而没同意时问一次（RemoteClient.lanWanted → wanted，MainActivity 问）：问过了不再问，用户可以在系统设置里打开。Android 16 以前不用问
 */
class LocalNetwork(private val ctx: Context, private val prefs: Prefs) {
    private val asking = MutableStateFlow(false)

    /** 要问用户了：MainActivity 看着它，问一次 */
    val wanted: StateFlow<Boolean> = asking.asStateFlow()

    /** 让不让直接连（kit 在后台线程上调） */
    fun allowed(): Boolean = Build.VERSION.SDK_INT < SDK || ctx.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED

    /** 有能直接连的而没同意（kit 在后台线程上调）：没问过才要问 */
    fun want() {
        if (!asked()) asking.value = true
    }

    /** 问过了没有（问过一次就不再问，不管答的是什么） */
    fun asked(): Boolean = prefs.get(ASKED) != null

    /** 要问了：先记下来，以后不再问 */
    fun markAsked() {
        prefs.set(ASKED, "1")
        asking.value = false
    }

    companion object {
        /** Android 17 的本地网络权限（用字面量：编译用的 SDK 里不一定有这个常量） */
        const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"

        /** 从哪一版起要问（Android 17，API 37） */
        private const val SDK = 37

        /** 设置里记「问过了」的键 */
        private const val ASKED = "localNetworkAsked"
    }
}
