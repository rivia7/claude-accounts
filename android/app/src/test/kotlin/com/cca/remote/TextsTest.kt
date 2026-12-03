package com.cca.remote

import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.SessionInfo
import com.cca.remote.ui.Texts
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

/** 界面上的字（Texts.kt）：和 iPhone 的 Texts.swift、CostTexts.swift 同一个说法 */
class TextsTest {
    private val utc = ZoneId.of("UTC")

    private fun at(s: String) = Instant.parse(s).epochSecond.toDouble()

    @Test
    fun spans() {
        assertEquals("不到 1 分钟", Texts.span(59.0))
        assertEquals("5 分钟", Texts.span(300.0))
        assertEquals("2 小时", Texts.span(7200.0))
        assertEquals("2 小时 10 分", Texts.span(7800.0))
        assertEquals("1 天 1 小时", Texts.span(90000.0))
        assertEquals("3 天", Texts.span(3 * 86400.0))
        assertEquals("不到 1 分钟", Texts.span(-5.0))
    }

    @Test
    fun agoPhrases() {
        assertEquals("刚刚", Texts.agoPhrase(30.0))
        assertEquals("刚刚", Texts.agoPhrase(-3.0))
        assertEquals("5 分钟前", Texts.agoPhrase(300.0))
        assertEquals("2 小时前", Texts.agoPhrase(7300.0))
        assertEquals("3 天前", Texts.agoPhrase(3 * 86400.0 + 5))
    }

    @Test
    fun money() {
        assertEquals("$0", Texts.money(0))
        assertEquals("$0.05", Texts.money(5))
        assertEquals("$12.35", Texts.money(1235))
        assertEquals("$99.99", Texts.money(9999))
        assertEquals("$100", Texts.money(10000))
        assertEquals("$1,235", Texts.money(123456))
        assertEquals("$1,234,568", Texts.money(123456789))
        assertEquals("-1,000", Texts.grouped(-1000))
    }

    @Test
    fun pastTimes() {
        // 2026-12-03 是星期四
        val now = at("2026-12-03T10:00:00Z")
        assertEquals("08:05", Texts.pastTime(at("2026-12-03T08:05:00Z"), now, utc))
        assertEquals("昨天 09:12", Texts.pastTime(at("2026-12-02T09:12:00Z"), now, utc))
        assertEquals("周一 15:00", Texts.pastTime(at("2026-11-30T15:00:00Z"), now, utc))
        assertEquals("11 月 23 日", Texts.pastTime(at("2026-11-23T15:00:00Z"), now, utc))
        assertEquals("2025 年 10 月 3 日", Texts.pastTime(at("2025-10-03T15:00:00Z"), now, utc))
    }

    @Test
    fun privateVersions() {
        // 私有版是公开版的后面多一段编号（不写成四段数字的样子：tests/android_kit.rs 的 no_keys_or_addresses 当它是 IP 地址）
        for (public in listOf("3.9.4", "3.8.14-beta.1")) {
            assertFalse(Texts.isPrivateVersion(public))
            assertTrue(Texts.isPrivateVersion(public + ".1"))
        }
    }

    @Test
    fun sessionLines() {
        val now = at("2026-12-03T10:00:00Z")
        val s = RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", now - 7800, false), true, 1)
        assertEquals("Claude Code · 工作", Texts.sessionTitle(s))
        assertEquals("~/srv/api · 已运行 2 小时 10 分 · 本次 $1.25 · 另有 1 处接入", Texts.sessionDetail(s, now, 125))
        assertEquals("~/srv/api · 已运行 2 小时 10 分 · 另有 1 处接入", Texts.sessionDetail(s, now))
        val bare = RemoteSession("cd".repeat(16), SessionInfo("m", "", "", "", 0.0, false), false, 0)
        assertEquals("cdcdcdcd", Texts.sessionTitle(bare))
        assertEquals("", Texts.sessionDetail(bare, now))
        assertEquals("Antigravity", Texts.sessionTitle(SessionInfo("m", "agy", " ", "", 0.0, false)))
    }

    @Test
    fun failures() {
        assertEquals("服务器不再识别这台手机，配对可能已取消", Texts.listFailure("unknown_device"))
        assertEquals("查询失败（weird）", Texts.listFailure("weird"))
        assertEquals("无法使用系统的密钥库，请重启手机后再试", Texts.listFailure("keystore"))
        assertEquals("配对失败（weird），请重新扫码。", Texts.pairFailure("weird"))
        assertTrue(Texts.noSessions(launch = false, remoteOff = true).contains("cca remote on"))
    }
}
