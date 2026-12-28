package com.cca.remote

import com.cca.remote.kit.AccountSafeguard
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.SafeguardCounts
import com.cca.remote.model.AccountMood
import com.cca.remote.model.safeguardPaused
import com.cca.remote.ui.Advice
import com.cca.remote.ui.Texts
import com.cca.remote.ui.deskLabel
import com.cca.remote.ui.safeguardCounts
import com.cca.remote.ui.safeguardGlance
import com.cca.remote.ui.safeguardKinds
import com.cca.remote.ui.safeguardLine
import com.cca.remote.ui.safeguardMinutes
import com.cca.remote.ui.safeguardNext
import com.cca.remote.ui.safeguardOrder
import com.cca.remote.ui.safeguardPause
import com.cca.remote.ui.safeguardScope
import com.cca.remote.ui.safeguardZero
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZoneOffset

/** 触发 SafeGuard 的次数（ui/Safeguard.kt）：几句话（和 iPhone、Mac App 一字不差）、那一页的先后、总览和账号页说什么；「建议先用」让着它 */
class SafeguardTest {
    /** 2026 年 11 月 7 日（星期六）09:00 UTC */
    private val now = 1_794_042_000.0
    private val utc = ZoneOffset.UTC

    /** 本周的额度快重置了、还剩不少（平时建议先用）的一个账号；sg：触发过几次 */
    private fun account(name: String, sg: Map<String, Any?>? = null, tool: String = "claude", login: String = "logged_in"): AccountStatus =
        AccountStatus.fromJson(
            mapOf(
                "id" to "0123456789abcdef", "tool" to tool, "name" to name, "kind" to "oauth", "login" to login, "plan" to "Pro", "sg" to sg,
                "usage" to mapOf(
                    "five_hour" to mapOf("utilization" to 8, "resets_epoch" to now + 9000), "seven_day" to mapOf("utilization" to 41, "resets_epoch" to now + 72000),
                    "use_first" to mapOf("left_percent" to 59, "from_epoch" to now - 3600, "until_epoch" to now + 72000),
                ),
            ),
        ) ?: throw AssertionError("读不出这个账号")

    private fun hits(total: Int, until: Double? = null, last: Double? = null): Map<String, Any?> =
        mapOf("d" to 0, "w" to 0, "m" to 0, "t" to total, "until" to until, "mins" to 30, "next" to 60, "last" to last)

    @Test
    fun sayings() {
        assertEquals("今天 2 次 · 本周 3 次 · 本月 5 次 · 历史 12 次", Texts.safeguardCounts(SafeguardCounts(2, 3, 5, 12)))
        assertEquals(listOf("15 分钟", "1 小时", "90 分钟", "24 小时"), listOf(15, 60, 90, 1440).map { Texts.safeguardMinutes(it) })
        assertEquals("建议停到 09:25", Texts.safeguardPause(now + 1500, now, utc))
        assertEquals("建议停到 明天 09:00", Texts.safeguardPause(now + 86400, now, utc))
        assertEquals("触发 SafeGuard，建议停到 09:25", Texts.safeguardGlance(now + 1500, now, utc))
        assertEquals("再触发一次建议停 1 小时", Texts.safeguardNext(60))
        val kinds = listOf(AccountSafeguard.Kind("cyber", "网络安全", 9), AccountSafeguard.Kind("", "没写类别", 3))
        assertEquals("网络安全 9 次、没写类别 3 次", Texts.safeguardKinds(kinds))
        assertNull("只有没写类别的不说", Texts.safeguardKinds(kinds.takeLast(1)))
        val g = AccountSafeguard(SafeguardCounts(2, 3, 5, 12), lastEpoch = now - 300, kinds = kinds)
        assertEquals("最近一次 08:55 · 网络安全 9 次、没写类别 3 次", Texts.safeguardLine(g, counted = true, now = now, zone = utc))
        assertEquals("最近一次 08:55", Texts.safeguardLine(g.copy(kinds = kinds.takeLast(1)), counted = true, now = now, zone = utc))
        assertEquals(listOf("没有触发过", "还没有统计过"), listOf(true, false).map { Texts.safeguardLine(null, counted = it, now = now, zone = utc) })
        assertEquals("没有触发过。", Texts.safeguardZero(on = true, counted = true))
        assertTrue(Texts.safeguardZero(on = true, counted = false).startsWith("还没有统计过："))
        assertTrue("折合金额关着：说不了没有触发过", Texts.safeguardZero(on = false, counted = true).startsWith("折合金额关着"))
        assertEquals(
            listOf("从 8 月 31 日的会话记录数起。只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。", "只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。"),
            listOf(now - 68 * 86400, null).map { Texts.safeguardScope(it, now, utc) },
        )
    }

    @Test
    fun whoComesFirst() {
        val rows = listOf(
            account("没有"), account("ChatGPT", hits(20), tool = "codex"), account("过了", hits(3, until = now - 1, last = now - 60)),
            account("早一点", hits(3, last = now - 600)), account("最多", hits(9)), account("停得短", hits(1, until = now + 60)), account("停得久", hits(1, until = now + 600)),
        )
        assertEquals(listOf("停得久", "停得短", "最多", "过了", "早一点", "没有"), safeguardOrder(rows, now).map { it.name })
        val host = HostStatus.fromJson(mapOf("v" to 1L, "machine" to "m", "accounts" to emptyList<Any?>()), 0.0, now)!!.copy(accounts = rows)
        assertEquals(2 to 1, host.safeguardPaused(now) to host.safeguardPaused(now + 60))
    }

    @Test
    fun whileAPauseRuns() {
        val a = account("工作", hits(12, until = now + 1500))
        val m = AccountMood(a, now)
        assertEquals(now + 1500, m.safeguardUntil)
        assertNull("正建议停一停：不建议先用", m.useFirst)
        assertTrue(deskLabel(a, m, now), deskLabel(a, m, now).contains("，触发 SafeGuard，建议停到 "))
        val said = Advice.make(a, m, now)
        assertEquals(Advice.Level.Warn, said.level)
        assertTrue(said.text, said.text.startsWith("触发了 SafeGuard，建议停到 ") && said.text.endsWith(" 再用：别把同样的内容再发一遍，换个说法或者开一个新会话。"))
        // 过了就没有了，又建议先用
        val later = AccountMood(a, now + 1500)
        assertNull(later.safeguardUntil)
        assertTrue(later.useFirst != null)
        assertFalse(deskLabel(a, later, now + 1500).contains("SafeGuard"))
        // 登录有问题的只说登录的事
        assertNull(AccountMood(account("工作", hits(12, until = now + 1500), login = "logged_out"), now).safeguardUntil)
    }
}
