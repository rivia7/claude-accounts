package com.cca.remote

import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.ActualModels
import com.cca.remote.kit.HostStatus
import com.cca.remote.model.DemoAccounts
import com.cca.remote.ui.AccountDetail
import com.cca.remote.ui.Texts
import com.cca.remote.ui.actualCaption
import com.cca.remote.ui.actualDays
import com.cca.remote.ui.actualDetail
import com.cca.remote.ui.actualFootnote
import com.cca.remote.ui.actualMore
import com.cca.remote.ui.actualNone
import com.cca.remote.ui.actualRequests
import com.cca.remote.ui.actualSource
import com.cca.remote.ui.actualSummary
import com.cca.remote.ui.actualTitle
import com.cca.remote.ui.actualUnattributed
import com.cca.remote.ui.actualUnattributedNote
import com.cca.remote.ui.actualVerdict
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZoneOffset

/** 实际模型（ui/ActualModelsSection.kt）：几句话（和 iPhone、Mac App 一字不差）、那一节出不出现、演示数据读得出来 */
class ActualModelsTest {
    /** 2026 年 11 月 7 日（星期六）09:00 UTC */
    private val now = 1_794_042_000.0
    private val utc = ZoneOffset.UTC

    private fun row(
        verdict: String,
        actual: String,
        n: Int,
        asked: String? = null,
        source: String = "cli",
        first: Double? = null,
        last: Double? = null,
    ): ActualModels.Row = ActualModels.Row(verdict = verdict, source = source, asked = asked, actual = actual, requests = n, firstEpoch = first, lastEpoch = last)

    private fun account(tool: String, act: Map<String, Any?>? = null, kind: String = "oauth"): AccountStatus =
        AccountStatus.fromJson(
            mapOf("id" to "0123456789abcdef", "tool" to tool, "name" to "x", "kind" to kind, "login" to "logged_in", "plan" to "Pro", "act" to act),
        ) ?: throw AssertionError("读不出这个账号")

    private fun host(act: Map<String, Any?>? = null): HostStatus =
        HostStatus.fromJson(mapOf("v" to 1, "machine" to "box", "accounts" to emptyList<Any?>(), "at" to now, "act" to act), age = 0.0, received = now)
            ?: throw AssertionError("读不出这台电脑")

    private val some: Map<String, Any?> = mapOf("n" to 7, "d" to 0, "days" to 30, "rows" to listOf(listOf("same", "cli", "", "gemini-4-neon", 7, now - 3600, now)))

    @Test
    fun sayings() {
        assertEquals("实际模型", Texts.actualTitle)
        assertEquals("每次请求选的模型，和服务器报的、实际回答的模型是否一致。", Texts.actualCaption)
        assertEquals("无法识别账号", Texts.actualUnattributed)
        assertEquals("Antigravity App 里的请求、直接运行 agy 的请求：各 Gemini 账号共用同一份会话库，无法识别属于哪个账号。", Texts.actualUnattributedNote)
        assertEquals(
            "只比对服务器报的模型名：名称一致不代表没有「降智」，那个用「模型检测」查。变体是名称比选的模型多出几段的版本（多半是灰度、试验中的）。",
            Texts.actualFootnote,
        )
        assertEquals(listOf("一致", "变体", "不一致", "不一致"), listOf("same", "variant", "other", "zz_new").map { Texts.actualVerdict(it) })
        assertEquals(listOf("命令行", "App", "ide"), listOf("cli", "app", "ide").map { Texts.actualSource(it) })
        val differs = ActualModels(requests = 1840, differs = 49, rows = listOf(row("other", "gemini-4-carbon", 12)))
        assertEquals("近 30 天 1,840 次请求，其中 49 次与选的模型不一致", Texts.actualSummary(differs))
        assertEquals("近 30 天 7 次请求，实际回答的都是选的模型", Texts.actualSummary(ActualModels(requests = 7, rows = listOf(row("same", "gemini-4-neon", 7)))))
        assertEquals("近 30 天没有请求记录。", Texts.actualNone(30))
        assertEquals("还有 3 种没有列出。", Texts.actualMore(3))
        assertEquals("1,503 次", Texts.actualRequests(1503))
    }

    /** 同一天只写一个，同一个月的后面只写日，跨月、跨年的两头都写全；只有一头的照那一头，都没有的不写 */
    @Test
    fun days() {
        val days = listOf(
            row("same", "m", 1, first = now - 3600, last = now),
            row("same", "m", 1, first = now - 2 * 86400, last = now - 86400),
            row("same", "m", 1, first = now - 27 * 86400, last = now),
            row("same", "m", 1, first = now - 400 * 86400, last = now),
            row("same", "m", 1, last = now),
            row("same", "m", 1),
        ).map { Texts.actualDays(it, now, utc) }
        assertEquals(listOf("11 月 7 日", "11 月 5 日–6 日", "10 月 11 日–11 月 7 日", "2025 年 10 月 3 日–11 月 7 日", "11 月 7 日", ""), days)
        val other = row("other", "gemini-4-carbon", 12, asked = "Gemini Neon (High)", source = "app", first = now - 2 * 86400, last = now - 86400)
        assertEquals("选的模型 Gemini Neon (High) · App · 11 月 5 日–6 日", Texts.actualDetail(other, source = true, now = now, zone = utc))
        assertEquals("选的模型 Gemini Neon (High) · 11 月 5 日–6 日", Texts.actualDetail(other, source = false, now = now, zone = utc))
        assertEquals("", Texts.actualDetail(row("same", "m", 1), source = false, now = now, zone = utc))
    }

    /** Gemini 的官方账号才有这一节：它自己有记录，或者那台电脑上有无法识别账号的 */
    @Test
    fun shownOnlyWhereThereIsSomething() {
        assertTrue(AccountDetail.actualShows(account("agy", some), host()))
        assertTrue(AccountDetail.actualShows(account("agy"), host(some)))
        assertFalse(AccountDetail.actualShows(account("agy"), host()))
        assertFalse(AccountDetail.actualShows(account("agy"), null))
        assertFalse("别的工具的账号没有", AccountDetail.actualShows(account("claude", some), host(some)))
        assertFalse("第三方 API 账号没有", AccountDetail.actualShows(account("agy", some, kind = "api"), host(some)))
    }

    /** 演示数据：MacBook Air 上的 Gemini 账号有自己的一份，那台电脑另有无法识别账号的一份；另一台电脑没有 */
    @Test
    fun demo() {
        val air = DemoAccounts.status("b2".repeat(16), "MacBook Air", now) ?: throw AssertionError("没有这台电脑")
        val gem = air.accounts.first { it.tool == "agy" }
        val own = gem.actualModels ?: throw AssertionError("Gemini 账号没有实际模型")
        assertEquals(listOf(1840, 49, 30, 0), listOf(own.requests, own.differs, own.days, own.more))
        assertEquals(listOf("other", "variant", "same", "same"), own.rows.map { it.verdict })
        assertEquals(own.requests, own.rows.sumOf { it.requests })
        assertFalse(own.showsSource)
        assertNull("一致的不写选的模型", own.rows.last().asked)
        val rest = air.actualModels ?: throw AssertionError("没有无法识别账号的那一份")
        assertEquals(listOf(215, 3), listOf(rest.requests, rest.differs))
        assertEquals(rest.requests, rest.rows.sumOf { it.requests })
        assertTrue(rest.showsSource)
        assertTrue(AccountDetail.actualShows(gem, air))
        assertTrue("别的账号没有这一节", air.accounts.filter { it.tool != "agy" }.none { AccountDetail.actualShows(it, air) })
        val studio = DemoAccounts.status("a1".repeat(16), "工作室的 Mac mini", now) ?: throw AssertionError("没有这台电脑")
        assertNull(studio.actualModels)
        assertTrue(studio.accounts.none { it.actualModels != null })
    }
}
