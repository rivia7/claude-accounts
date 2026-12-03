package com.cca.remote

import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.PeerListing
import com.cca.remote.model.AppVersion
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.appUpdateOf
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 版本号的先后（和 cca 的 ver_gt、辅助程序的 ver_key、Mac App 的 AppVersion 用同样的例子：macos/Tests 的 FeatureTests、gui.rs 的测试）、新版本的提示 */
class AppVersionTest {
    private fun v(s: String): AppVersion = AppVersion.of(s) ?: throw AssertionError("认不出 $s")

    @Test
    fun ordersLikeVerGt() {
        val order = listOf(
            "2.8.9", "2.9.0-beta.1", "2.9.0-beta.1.1", "2.9.0-beta.1.2", "2.9.0-beta.2", "2.9.0-beta.10", "2.9.0", "2.9.0.1", "2.9.0.2",
            "2.9.0.10", "2.9.1", "2.10.0", "10.0.0",
        ).map { v(it) }
        assertTrue("同号的测试版比正式版旧，beta 后面按数比，每一位按数比；私有版排在同号的公开版后面、下一个公开版前面", order.zipWithNext().all { (a, b) -> a < b })
        assertTrue(v("3.4.1") > v("3.4.1-beta.9") && v("3.4.1-beta.10") > v("3.4.1-beta.9") && v("3.10.0") > v("3.9.9"))
        assertTrue(v("3.4.1-beta.1") > v("3.4.0") && v("10.0.0") > v("9.99.99") && v("03.4.1") == v("3.04.1"))
        assertTrue(v("3.8.14-beta.1") > v("3.8.13.99") && v("3.8.14") > v("3.8.13.1") && v("3.8.14-beta.2") > v("3.8.14-beta.1.1"))
        assertEquals(v("3.9.4").hashCode(), v("3.9.4").hashCode())
    }

    @Test
    fun rejectsWhatIsNotAVersion() {
        for (bad in listOf(
            "", "2.9", "2.9.0.0", "2.9.0.1.1", "2.9.0.", "2.9.0-beta", "2.9.0-beta.x", "v2.9.0", "2.9.0-rc.1", "2.+9.0", "2.9.0-beta.-1",
            "2.9.0-beta.1-beta.2", "2.9.0-beta.1.0", "2.9.0-beta.1.1.1", "2.9.0.1-beta.1", "2.9.0-beta.1.", "２.9.0", "2.9.0 ",
        )) {
            assertNull("认不出的版本号：\"$bad\"", AppVersion.of(bad))
        }
    }

    @Test
    fun betaAndPrivate() {
        assertTrue(v("2.9.0-beta.3").isBeta && !v("2.9.0").isBeta)
        assertTrue(v("2.9.0.1").isPrivate && !v("2.9.0.1").isBeta && v("2.9.0-beta.3.2").isPrivate && v("2.9.0-beta.3.2").isBeta)
        assertFalse(v("2.9.0").isPrivate || v("2.9.0-beta.3").isPrivate)
    }

    private val demo = DemoBackend(Dispatchers.Unconfined).list().first()

    /** 一台电脑（演示的那一台）放上来的状态里 android 是这个（null：旧版的宿主不给） */
    private fun listing(android: String?): PeerListing =
        demo.copy(status = android?.let { HostStatus.fromJson(mapOf("v" to 1L, "machine" to "box", "android" to it), 0.0, 0.0) })

    /** 配对的电脑上的 cca 说的里最新的、比这个 App 新的正式公开版；测试版、私有版、认不出的不算；这个 App 的版本号认不出时不说 */
    @Test
    fun updateComesFromTheComputers() {
        val ls = listOf(listing("3.9.6"), listing("3.10.0"), listing("3.11.0-beta.1"), listing("3.12.0.1"), listing("坏的"), listing(null))
        assertEquals("3.10.0", appUpdateOf(ls, "3.9.5"))
        assertEquals("3.10.0", appUpdateOf(ls, "3.10.0-beta.2"))
        assertNull("一样新的不说", appUpdateOf(ls, "3.10.0"))
        assertNull("比电脑说的还新（这台装的是后来的版本）", appUpdateOf(ls, "3.10.1"))
        assertNull("这个 App 的版本号认不出", appUpdateOf(ls, "dev"))
        assertNull("旧版的宿主不给", appUpdateOf(listOf(listing(null)), "3.9.5"))
        assertEquals("同号的测试版比正式版旧", "3.9.6", appUpdateOf(listOf(listing("3.9.6")), "3.9.6-beta.1"))
    }
}
