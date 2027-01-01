package com.cca.remote.model

import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostMacs
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostSessionLimits
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.Json
import com.cca.remote.kit.ReviewerKnobs
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.roundAway
import com.cca.remote.ui.Texts
import com.cca.remote.ui.cemeteryGroupName
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.TemporalAdjusters
import java.util.Locale
import kotlin.math.sin

/**
 * 演示模式里两台电脑放上来的账号（ios/App/Model/Demo.swift 的 DemoAccounts）：数据和 iPhone 的一样（截图、文档照它），
 * 和真的一样经 JSON 读一遍（数、true / false 的样子和服务器给的一样）。工作室的 Mac mini 有一些认不出是哪个账号的用量（「无法识别账号」）
 * 和一个不在它账号列表里的 Claude 账号（「不在列表里的账号」），备用（Claude）是书房组以前给过、现在不给了的
 */
object DemoAccounts {
    /** 第 n 个账号的编号、会话说明里的账号摘要 */
    fun id(n: Int): String = "%x".format(n).repeat(16)

    fun aid(n: Int): String = "c%x".format(n).repeat(16)

    /** 第 n 个 Team 按配对算的编号（账号的 team_aliases 里的 id） */
    fun team(n: Int): String = "e%x".format(n).repeat(8)

    /** 以前的第 n 个会话按配对算的编号（会话、评审导图里的「续接」） */
    fun past(n: Int): String = "d%x".format(n).repeat(8)

    /**
     * 演示里的几台设备的编号（cca 给的设备 id 的摘要：16 个十六进制字符）。工作室的 Mac mini 是 studio-mac，MacBook Air 是 macbook-air；
     * lab-studio、office-imac 是同一个 Team 里没和这台手机配对的设备
     */
    const val STUDIO = "5e1f0a2b3c4d6e7f"
    const val LAB = "6f2a1b3c4d5e7f80"
    const val AIR = "7a3b2c4d5e6f8091"
    const val OFFICE = "8b4c3d5e6f7a91a2"

    fun status(pid: String, machine: String, now: Double, tweaks: DemoTweaks = DemoTweaks()): HostStatus? {
        val first = pid.startsWith("a1")
        val accounts = tweaks.apply(
            when (pid.take(2)) {
                "a1" -> listOf(work(now), personal(now), spare(now), api(now))
                "b2" -> listOf(second(now), go(now), gemini(now))
                else -> return null
            },
            pid,
            machine,
            now,
        )
        val kept = tweaks.dropped[id(3)] == false // 「备用」选了保留
        val doc = linkedMapOf<String, Any?>("v" to 1, "machine" to machine, "accounts" to accounts, "at" to now - 180)
        val host = "team.example.com:18445"
        val entry = "entry.example.com:18445"
        if (first) {
            // 这台电脑在设备列表里的编号、它自己认不出是哪个账号的用量（「无法识别账号」那一组；unattributed 是它近 30 天的）
            val o = orphan(now, "studio-mac")
            doc["cost"] = mapOf(
                "prices_date" to "2026-11-01", "updated" to roundAway(now - 240), "unattributed" to ((o["sum"] as? List<*>)?.lastOrNull() ?: 0),
                "me" to STUDIO, "orphan" to o, "removed" to removed(now), "sessions" to sessions(pid, now, kept),
                "sessions_by_usd" to sessionsByUSD(pid, now, kept),
            )
            // Team 有一个入口：这台直接连着服务器，另一台经入口连
            doc["team"] = mapOf(
                "name" to "示例 Team", "role" to "admin", "state" to "ok", "seq" to 12, "accounts" to 3, "device" to "studio-mac", "host" to host,
                "joined" to roundAway(now - 40 * 86400), "plan" to plan(now), "entries" to listOf(entry),
            )
            // 电脑上 cca 的版本、「远程会话」的开关开着、这台手机能操作、能远程管理
            doc["cca"] = "3.8.1"
            doc["remote"] = tweaks.remote[pid] ?: true
            doc["inline"] = tweaks.inline[pid] ?: false
            doc["lan"] = tweaks.lan[pid] ?: true
            doc["allow"] = "control"
            doc["manage"] = true
            doc["cost_line"] = tweaks.costLine[pid] ?: true
            doc["cost_review"] = tweaks.reviewDoc(pid)
            doc["fp_threshold"] = tweaks.thresholdDoc(pid)
            doc["session_limits"] = tweaks.limitsDoc(pid)
            // 并行评审：旧版的 cca 只有 reviewer（Claude Code 的会话那一份），新版的三种工具的会话各一份（reviewers），启动时打开了的会话才评审（review_launch）
            doc["review_launch"] = 1
            // 这台手机能续接它上面以前的会话（另一台的 cca 旧一些，还不能）
            doc["resume_launch"] = 1
            doc["resume"] = true
            doc["reviewer"] = tweaks.reviewerDoc(pid, "claude", accounts)
            doc["reviewers"] = HostReviewer.reviewed.associateWith { tweaks.reviewerDoc(pid, it, accounts) }
            doc["reviews"] = reviews(now, kept)
            doc["browser_macs"] = macsDoc()
            // 能一键备份、一起开关自动同步（「共享与同步」页有「所有账号的浏览器」）；备份、同步分开（「全部备份」「全部同步」：这台是建 Team 的设备，账号都由它备份），
            // 能只同步一个账号（「更多」里的「立即同步」）
            doc["browser_all"] = true
            doc["browser_now"] = true
            doc["browser_now_one"] = true
            doc["relay"] = tweaks.relayDoc(pid, now)
            // 能开多账号协作（「⋯」里有「判别器…」）
            doc["swarm"] = 1
            // 有定时任务（「远程会话」页上多一个切换）：DemoSchedule
            doc["schedule"] = 1
            // 启动前风控设置与账号关联图谱、30 天封号防连坐墓碑、Claude 墓碑
            doc["risk_settings"] = tweaks.riskSettingsDoc(pid)
            doc["risk"] = tweaks.hostRiskDoc(pid, accounts, now)
            doc["cemetery"] = tweaks.hostCemeteryDoc(accounts, now)
            doc["safeguard"] = safeguardDoc(now, tweaks.safeguardWarns(pid))
        } else {
            doc["cost"] = mapOf(
                "prices_date" to "2026-11-01", "updated" to roundAway(now - 3600), "me" to AIR, "sessions" to sessions(pid, now, kept),
                "sessions_by_usd" to sessionsByUSD(pid, now, kept),
            )
            doc["team"] = mapOf(
                "name" to "示例 Team", "role" to "member", "state" to "pending", "seq" to 11, "accounts" to 3, "device" to "macbook-air",
                "host" to host, "joined" to roundAway(now - 9 * 86400), "plan" to plan(now), "entries" to listOf(entry), "via" to entry,
            )
            // 旧一点的 cca（有新版本：总览上一条提示）；「远程会话」的开关关着（之前起的会话照样接得上）；共享设置里有一项会盖掉账号的
            // 接口、后台刷新 ChatGPT 的用量失败了（各在那个工具的总览上一条提示）
            doc["cca"] = "3.8.0"
            doc["update"] = "3.8.1"
            doc["remote"] = tweaks.remote[pid] ?: false
            doc["allow"] = "control"
            doc["problems"] = listOf(
                mapOf("code" to "settings_problems", "tool" to "claude", "items" to listOf("settings.json:ANTHROPIC_BASE_URL")),
                mapOf("code" to "usage_failed", "tool" to "codex"),
            )
            doc["fp_threshold"] = tweaks.thresholdDoc(pid)
            doc["relay"] = tweaks.relayDoc(pid, now)
            // 实际模型里这台电脑上无法识别账号的那一份（Antigravity App 里的、直接运行 agy 的；写在 Gemini 账号的那一节下面）
            doc["act"] = actualDoc(now, own = false)
        }
        val j = jsonObject(Json.parse(Json.encode(doc))) ?: return null
        return HostStatus.fromJson(j, age = 175.0, received = now)
    }

    /**
     * 实际模型（宿主的 act）：Gemini 账号的那一份（有两种与选的模型不一致），和那台电脑上无法识别账号的那一份（多半是 Antigravity App 里的）。
     * 每一行是 [结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]；时间落在整点上（电脑记的是所在的小时）
     */
    private fun actualDoc(now: Double, own: Boolean): Map<String, Any?> {
        fun ago(hours: Double): Double = Math.floor((now - hours * 3600) / 3600) * 3600
        return if (own) {
            mapOf(
                "n" to 1840, "d" to 49, "days" to 30,
                "rows" to listOf(
                    listOf("other", "cli", "Gemini Neon (High)", "gemini-4-carbon", 12, ago(52.0), ago(51.0)),
                    listOf("variant", "cli", "Gemini Carbon (High)", "gemini-4-carbon-ultra-b", 37, ago(96.0), ago(72.0)),
                    listOf("same", "cli", "", "gemini-4-carbon", 1503, ago(29 * 24.0), ago(1.0)),
                    listOf("same", "cli", "", "gemini-4-neon", 288, ago(21 * 24.0), ago(12.0)),
                ),
            )
        } else {
            mapOf(
                "n" to 215, "d" to 3, "days" to 30,
                "rows" to listOf(
                    listOf("variant", "app", "Gemini Carbon (High)", "gemini-4-carbon-ultra-b", 3, ago(72.0), ago(72.0)),
                    listOf("same", "app", "", "gemini-4-carbon", 180, ago(21 * 24.0), ago(2.0)),
                    listOf("same", "cli", "", "gemini-4-neon", 32, ago(96.0), ago(96.0)),
                ),
            )
        }
    }

    /** 触发 SafeGuard 的次数，整机的那几样：从 68 天前的会话记录数起；今天、这一周、这个月到什么时候照这台手机的日历算；有一次认不出是哪个账号的 */
    private fun safeguardDoc(now: Double, warn: Boolean): Map<String, Any?> {
        val zone = ZoneId.systemDefault()
        val today = Instant.ofEpochMilli((now * 1000).toLong()).atZone(zone).toLocalDate()
        fun start(d: LocalDate): Double = d.atStartOfDay(zone).toEpochSecond().toDouble()
        return mapOf(
            "on" to true, "warn" to warn, "since" to roundAway(now - 68 * 86400),
            "ends" to listOf(start(today.plusDays(1)), calendarWeekEnd(now), start(today.plusMonths(1).withDayOfMonth(1))), "none" to 1,
        )
    }

    private fun window(used: Double, seconds: Double, now: Double): Map<String, Any?> =
        mapOf("utilization" to used, "resets_epoch" to roundAway(now + seconds), "reset" to false)

    /**
     * 模型检测的结论（宿主的 fp，status.rs 的 fp_of）：一个系列是 DemoFp（系列、叫法、结论、像什么、把握、最像的模型）；答出来的照 3/3 算，
     * 额度用完的是 0/1，tentative 里的系列只供参考（2/3）；by 是在哪台设备上检测的，auto 是自动检测的，next 是主动检测要等到的时候。
     * 比出来的带着回答像要的模型的比例（shares 里的，没写的正常的照把握）和阈值（默认 60%；改过的 DemoTweaks.apply 照改过的重新下结论）
     */
    fun fp(
        models: List<DemoFp>,
        at: Double,
        tentative: Set<String> = emptySet(),
        by: String? = null,
        auto: Boolean = false,
        next: Double? = null,
        shares: Map<String, Double> = emptyMap(),
    ): Map<String, Any?> {
        val d = linkedMapOf<String, Any?>(
            "at" to roundAway(at), "data" to "2026-11-20",
            "models" to models.map { m ->
                val limit = m.verdict == "limit"
                val unsure = m.series in tentative
                val e = linkedMapOf<String, Any?>(
                    "series" to m.series, "label" to m.label, "verdict" to m.verdict, "valid" to (if (limit) 0 else if (unsure) 2 else 3),
                    "asked" to (if (limit) 1 else 3),
                )
                m.like?.let { e["like"] = it }
                m.confidence?.let { e["confidence"] = it }
                m.top?.let { e["top"] = it }
                (shares[m.series] ?: if (m.verdict == "ok") m.confidence else null)?.let {
                    e["share"] = it
                    e["threshold"] = 60
                }
                if (unsure) {
                    e["tentative"] = true
                    e["note"] = "3 道题里 1 道没答出来"
                }
                if (limit) e["note"] = "API Error: Rate limit reached for requests"
                e
            },
        )
        by?.let { d["by"] = it }
        if (auto) d["auto"] = true
        next?.let { d["next"] = roundAway(it) }
        return d
    }

    /** 模型检测里的一个系列（fp）：系列、叫法、结论、像什么、把握、最像的模型 */
    data class DemoFp(val series: String, val label: String, val verdict: String, val like: String? = null, val confidence: Double? = null, val top: String? = null)

    /**
     * 演示的浏览器资料（建的、导入的、几份备份的时候）照这个时候往前数：头一次用到演示数据的时候，之后不动（iPhone 的 browserSince）。备份的编号
     * 是照时间起的，跟着现在走的话每次重新算账号的状态都变一次，手机拿着刚列出来的那一份请电脑恢复时就对不上（电脑说没有这一份）
     */
    val browserSince: Double = nowEpoch()

    /** 备份的编号（cca 的样子：那台电脑的本地时间 YYYYmmdd-HHMMSS） */
    fun stamp(epoch: Double): String = local(epoch, "yyyyMMdd-HHmmss")

    /** cca 说时间的样子（恢复以前问的那一句里的：2026-12-16 12:14） */
    fun minute(epoch: Double): String = local(epoch, "yyyy-MM-dd HH:mm")

    private fun local(epoch: Double, pattern: String): String =
        DateTimeFormatter.ofPattern(pattern, Locale.ROOT).format(Instant.ofEpochMilli((epoch * 1000).toLong()).atZone(ZoneId.systemDefault()))

    /** 演示的 Team 的浏览器服务是哪一档（status.rs 的 team_of 的 plan）：Pro，2/20 个账号，明年到期 */
    private fun plan(now: Double): Map<String, Any?> =
        mapOf("id" to "pro", "label" to "Pro", "tier" to "standard", "used" to 2, "max" to 20, "exp" to roundAway(now + 323 * 86400))

    /** 电脑自己的真实硬件（过验证：status.rs 放上来的 browser_macs 的 host，和它的 macOS）：选机型的那一页才写 */
    const val HOST_LINE = "Apple M4 Pro · 14 核 · macOS 26.7.4"
    const val HOST_OS = "26.7.4"

    /** 演示里这台电脑自己原来的浏览器配置（换回它以后网站看到的电脑）：真实硬件，不写芯片和系统 */
    const val OWN_HARDWARE = "真实硬件"

    /** 浏览器的配置换过了的样子（DemoTweaks.browserConfigs）：改用 Team 的以后一致、自己原来的留着；换回自己的以后不一样 */
    fun switched(old: Map<String, Any?>, team: Boolean): Map<String, Any?> {
        val b = LinkedHashMap(old)
        if (team && b["cfg"] == "differs" && b["hwt"] != null) {
            b["hw"] = b.remove("hwt")
            b["cfg"] = "synced"
            b["own"] = true
        } else if (!team && b["cfg"] == "synced") {
            b["hwt"] = b["hw"]
            b["hw"] = OWN_HARDWARE
            b["cfg"] = "differs"
            b.remove("own")
        }
        // 「机型和系统…」从换成的那一款、那一版改起（真实硬件的是 host）
        val p = jsonObject(b["pick"])
        if (p != null) {
            val parts = b["hw"].toString().split(" · ")
            val m = if (b["hw"] == OWN_HARDWARE) {
                HostMacs.HOST_ID
            } else {
                macs.firstOrNull { it.second.startsWith(parts.take(2).joinToString(" · ") + " · ") }?.first
            }
            val v = if (m == HostMacs.HOST_ID) HOST_OS else parts.last().takeIf { it.startsWith("macOS ") }?.removePrefix("macOS ")
            b["pick"] = p + listOfNotNull(m?.let { "m" to it }, v?.let { "os" to it })
        }
        if (b["hw"] == OWN_HARDWARE) b["real"] = true else b.remove("real")
        return b
    }

    /** 给浏览器指定过机型和系统的样子（DemoTweaks.browserPicks）：改的是 Team 定的那一份时版本加一、照样一致；改的是这台电脑自己的，和 Team 定的不一样 */
    fun picked(old: Map<String, Any?>, model: String, system: String): Map<String, Any?> {
        val b = LinkedHashMap(old)
        val p = jsonObject(b["pick"]) ?: emptyMap()
        if (p["team"] == true) b["rev"] = ((b["rev"] as? Number)?.toInt() ?: 0) + 1
        if (model == HostMacs.HOST_ID) {
            // 真实硬件：网站看到的是电脑自己的，系统也是
            b["hw"] = OWN_HARDWARE
            b["real"] = true
            b["pick"] = p + mapOf("m" to model, "os" to HOST_OS)
        } else {
            val name = macs.firstOrNull { it.first == model }?.second ?: ""
            b["hw"] = (name.split(" · ").take(2) + ("macOS " + system)).joinToString(" · ")
            b.remove("real")
            b["pick"] = p + mapOf("m" to model, "os" to system)
        }
        return b
    }

    /** 开关过「自动更新内核」的样子（DemoTweaks.browserKernels）：打开的用电脑上最新的那一版，关掉的停在现在这一版 */
    fun followed(old: Map<String, Any?>, on: Boolean): Map<String, Any?> {
        val k = LinkedHashMap(jsonObject(old["ker"]) ?: return old)
        if (on) k.remove("new")?.let { k["v"] = it }
        k["auto"] = on
        return old + ("ker" to k)
    }

    /** 能指定的机型和系统（status.rs 放上来的 browser_macs，照 cca 内置的那份目录）：机型是（编号、名字、从第几个系统起装得上），系统旧的在前 */
    val macs: List<Triple<String, String, Int>> = listOf(
        Triple("apple-m6-mini-12c", "Mac mini (2026) · Apple M6 · 12 核 · 12 核 GPU", 10),
        Triple("apple-m6-mbp14", "MacBook Pro (14-inch, M6) · Apple M6 · 12 核 · 12 核 GPU", 12),
        Triple("apple-m6-imac24-12c", "iMac (24-inch, 2026) · Apple M6 · 12 核 · 12 核 GPU", 12),
        Triple("apple-m6-imac24-10c", "iMac (24-inch, 2026) · Apple M6 · 10 核 · 10 核 GPU", 12),
        Triple("apple-m5-max-studio-32g", "Mac Studio (2026) · Apple M5 Max · 18 核 · 32 核 GPU", 10),
        Triple("apple-m5-max-studio-40g", "Mac Studio (2026) · Apple M5 Max · 18 核 · 40 核 GPU", 10),
        Triple("apple-m5-ultra-studio", "Mac Studio (2026) · Apple M5 Ultra · 36 核 · 80 核 GPU", 10),
        Triple("apple-m5-max-mbp16", "MacBook Pro (16-inch, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 3),
        Triple("apple-m5-max-mbp16-32g", "MacBook Pro (16-inch, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 3),
        Triple("apple-m5-max-mbp16-oled-32g", "MacBook Pro (16-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 12),
        Triple("apple-m5-max-mbp16-oled-40g", "MacBook Pro (16-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 12),
        Triple("apple-m5-ultra-studio-30c", "Mac Studio (2026) · Apple M5 Ultra · 30 核 · 64 核 GPU", 10),
        Triple("apple-m5-max-mbp14-40g", "MacBook Pro (14-inch, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 3),
        Triple("apple-m5-max-mbp14-32g", "MacBook Pro (14-inch, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 3),
        Triple("apple-m5-pro-mbp16", "MacBook Pro (16-inch, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 3),
        Triple("apple-m5-pro-mbp14-oled-18c", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 12),
        Triple("apple-m5-pro-mbp14-15c", "MacBook Pro (14-inch, 2026) · Apple M5 Pro · 15 核 · 16 核 GPU", 3),
        Triple("apple-m5-pro-mini-15c", "Mac mini (2026) · Apple M5 Pro · 15 核 · 16 核 GPU", 10),
        Triple("apple-m5-pro-mbp16-oled", "MacBook Pro (16-inch PROLED XDR, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 12),
        Triple("apple-m5-pro-mbp14-18c", "MacBook Pro (14-inch, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 3),
        Triple("apple-m5-pro-mbp14-oled-15c", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Pro · 15 核 · 16 核 GPU", 12),
        Triple("apple-m5-max-mbp14-oled-40g", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 12),
        Triple("apple-m5-max-mbp14-oled-32g", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 12),
        Triple("apple-m5-pro-mini-18c", "Mac mini (2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 10),
        Triple("apple-m5-mbp14", "MacBook Pro (14-inch, 2025) · Apple M5 · 10 核 · 10 核 GPU", 3),
        Triple("apple-m5-air15", "MacBook Air (15-inch, 2026) · Apple M5 · 10 核 · 10 核 GPU", 3),
        Triple("apple-m5-air13", "MacBook Air (13-inch, 2026) · Apple M5 · 10 核 · 10 核 GPU", 3),
        Triple("apple-m5-air13-8g", "MacBook Air (13-inch, 2026) · Apple M5 · 10 核 · 8 核 GPU", 3),
        Triple("apple-m4-max-studio-16c", "Mac Studio (2025) · Apple M4 Max · 16 核 · 40 核 GPU", 0),
        Triple("apple-m4-max-studio-14c", "Mac Studio (2025) · Apple M4 Max · 14 核 · 32 核 GPU", 0),
        Triple("apple-m4-max-mbp16-14c", "MacBook Pro (16-inch, 2024) · Apple M4 Max · 14 核 · 32 核 GPU", 0),
        Triple("apple-m4-max-mbp16", "MacBook Pro (16-inch, 2024) · Apple M4 Max · 16 核 · 40 核 GPU", 0),
        Triple("apple-m4-pro-mbp16", "MacBook Pro (16-inch, 2024) · Apple M4 Pro · 14 核 · 20 核 GPU", 0),
        Triple("apple-m4-max-mbp14-16c", "MacBook Pro (14-inch, 2024) · Apple M4 Max · 16 核 · 40 核 GPU", 0),
        Triple("apple-m4-max-mbp14-14c", "MacBook Pro (14-inch, 2024) · Apple M4 Max · 14 核 · 32 核 GPU", 0),
        Triple("apple-m4-pro-mbp14", "MacBook Pro (14-inch, 2024) · Apple M4 Pro · 14 核 · 20 核 GPU", 0),
        Triple("apple-m4-pro-mbp14-12c", "MacBook Pro (14-inch, 2024) · Apple M4 Pro · 12 核 · 16 核 GPU", 0),
        Triple("apple-m4-pro-mini-12c", "Mac mini (2024) · Apple M4 Pro · 12 核 · 16 核 GPU", 0),
        Triple("apple-m4-pro-mini-14c", "Mac mini (2024) · Apple M4 Pro · 14 核 · 20 核 GPU", 0),
        Triple("apple-m4-mini", "Mac mini (2024) · Apple M4 · 10 核 · 10 核 GPU", 0),
        Triple("apple-m4-mbp14", "MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU", 0),
        Triple("apple-m4-imac24-10c", "iMac (24-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU", 0),
        Triple("apple-m4-air15", "MacBook Air (15-inch, 2025) · Apple M4 · 10 核 · 10 核 GPU", 0),
        Triple("apple-m4-air13-8g", "MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU", 0),
        Triple("apple-m4-air13-10g", "MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 10 核 GPU", 0),
        Triple("apple-m4-imac24-8c", "iMac (24-inch, 2024) · Apple M4 · 8 核 · 8 核 GPU", 0),
        Triple("apple-a18-pro-neo", "MacBook Neo · Apple A18 Pro · 6 核 · 5 核 GPU", 3),
        Triple("apple-m3-ultra-studio-28c", "Mac Studio (2025) · Apple M3 Ultra · 28 核 · 60 核 GPU", 0),
        Triple("apple-m3-ultra-studio-32c", "Mac Studio (2025) · Apple M3 Ultra · 32 核 · 80 核 GPU", 0),
        Triple("apple-m3-max-mbp16-16c", "MacBook Pro (16-inch, Nov 2023) · Apple M3 Max · 16 核 · 40 核 GPU", 0),
    )
    val macSystems = listOf(
        "15.7.9", "15.8.3", "15.8.4", "26.5.1", "26.5.2", "26.6.0", "26.6.2", "26.7.2", "26.7.3", "26.7.4", "27.0.0", "27.0.1", "27.2.0",
        "27.2.1", "27.3.0",
    )

    private fun macsDoc(): Map<String, Any?> =
        mapOf("models" to macs.map { (id, name, from) -> mapOf("id" to id, "name" to name, "from" to from) }, "systems" to macSystems, "host" to HOST_LINE)

    /**
     * 账号浏览器的资料（status.rs 的 browser_of 放上来的样子）：这份资料的编号（还没打开过的没有）、建的时候和设备、从哪台 Mac 导入的
     * （导出它的设备、导出的时候、导入的时候），几份备份；extra：还差哪一步（need）、网站看到的是什么样的电脑和 Team 定的对得怎样
     * （hw、cfg、rev、hwt、own）、能指定机型和系统的现在是哪一个（pick）、用哪一版内核（ker）、和云端自动同步（cloud：云端最近的一份是什么时候的，sync：开没开）
     */
    fun browser(
        id: String?, made: Double?, dev: String?, from: Triple<String, Double, Double>? = null, backups: List<DemoBrowserBackup>,
        extra: Map<String, Any?> = emptyMap(),
    ): Map<String, Any?> {
        val b = linkedMapOf<String, Any?>("keep" to 5, "backups" to backups.map { browserBackup(it) })
        b += extra
        if (id != null) {
            b["id"] = id
            b["used"] = true
        }
        made?.let { b["made"] = roundAway(it) }
        dev?.let { b["dev"] = it }
        from?.let { (d, m, at) -> b["from"] = mapOf("dev" to d, "made" to roundAway(m), "at" to roundAway(at)) }
        return b
    }

    /** 一份备份（browser 的 backups 里的一项） */
    fun browserBackup(b: DemoBrowserBackup): Map<String, Any?> {
        val d = linkedMapOf<String, Any?>("id" to stamp(b.at), "at" to roundAway(b.at), "size" to b.size)
        b.auto?.let { d["auto"] = it }
        return d
    }

    private fun usage(now: Double, extra: Map<String, Any?>): Map<String, Any?> =
        mapOf<String, Any?>("source" to "live", "fetched_epoch" to now - 200, "stale" to false) + extra

    /** 最近几周的用量：最后一周是还没过完的这一周（到 end 为止） */
    private fun weeks(used: List<Double>, current: Double, end: Double, partial: Set<Int> = emptySet(), resets: Map<Int, Int> = emptyMap()): Map<String, Any?> {
        val week = 7 * 86400.0
        val out = ArrayList<Map<String, Any?>>()
        for ((i, p) in used.withIndex()) {
            val e = end - (used.size - i) * week
            out += mapOf(
                "start_epoch" to e - week, "end_epoch" to e, "used_percent" to p, "resets" to (resets[i] ?: 0), "current" to false,
                "partial" to (i in partial),
            )
        }
        out += mapOf("start_epoch" to end - week, "end_epoch" to end, "used_percent" to current, "resets" to 0, "current" to true, "partial" to false)
        val avg = if (used.isEmpty()) 0L else roundAway(used.sum() / used.size).toLong()
        return mapOf(
            "since_epoch" to end - (used.size + 1) * week + 2 * 86400, "weeks" to out,
            "summary" to mapOf("weeks" to used.size, "average_percent" to avg, "maxed" to used.count { it >= 100 }, "under_half" to used.count { it < 50 }),
        )
    }

    private fun ds(vararg v: Int): List<Double> = v.map { it.toDouble() }

    /**
     * 在用（Claude App 开着、终端里两个会话），Ultra：5 小时 42%，本周 63%（Fable 另外计），记了 11 周；折合金额用了两台设备，
     * 有一个新模型暂按同系列的价格估算；Team 给的，启动时测过出口（正常）；Claude Code 记下的套餐还是升级前的 Max
     */
    private fun work(now: Double): Map<String, Any?> {
        val weekly = now + 3 * 86400 + 4 * 3600
        return mapOf(
            "id" to id(1), "aid" to aid(1), "tool" to "claude", "name" to "工作", "kind" to "oauth", "login" to "logged_in", "plan" to "Ultra",
            "tier" to "premium", "busy" to true, "app" to true, "cli" to 2, "since" to roundAway(now - 2 * 3600 - 640), "usd" to 1286,
            "color" to "#8E4EC6", "badge" to "工",
            // 「工作」那个远程会话（Demo 的会话列表里编号全是 1 的）这次花了多少
            "ss" to mapOf("1".repeat(32) to 905),
            "team" to "示例 Team",
            // 两个 Team 都给了它别名（恢复默认别名时先选用哪个）
            "team_aliases" to listOf(
                mapOf("id" to team(1), "name" to "示例 Team", "alias" to "示例 Team-1"),
                mapOf("id" to team(2), "name" to "书房组", "alias" to "书房-1"),
            ),
            // 时区跟出口开着（能远程管理的电脑上的官方账号才有）
            "tz" to true,
            // 浏览器：41 天前在这台电脑上建的，用的是 Team 定的配置（自己原来的还留着），两份备份（昨天手动备份的、9 天前恢复以前自动备份的）
            "browser" to browser(
                "9f2c41d07ab35e68", browserSince - 41 * 86400, "studio-mac",
                backups = listOf(DemoBrowserBackup(browserSince - 26 * 3600, 1_014_784), DemoBrowserBackup(browserSince - 9 * 86400 - 5400, 986_112, "restore")),
                // 这台电脑管得了示例 Team：指定机型和系统改的是 Team 定的那一份；内核跟着自动更新；和云端自动同步：两小时前用完存了一份
                extra = mapOf(
                    "hw" to "MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.4", "cfg" to "synced", "rev" to 2, "own" to true,
                    "pick" to mapOf("m" to "apple-m4-air13-8g", "os" to "15.8.4", "team" to true), "ker" to mapOf("v" to "159.0.8154.108-cca.3", "auto" to true),
                    "cloud" to roundAway(browserSince - 2 * 3600), "sync" to mapOf("on" to true),
                ),
            ),
            // 昨天在这台电脑上自动检测过模型：Fable 正常，Opus 疑似降智（回复像 Sonnet）；能请电脑再检测
            "fp_can" to true,
            "fp" to fp(
                listOf(DemoFp("fable", "Fable", "ok", "Fable", 0.98, "Claude Fable 5.2"), DemoFp("opus", "Opus", "downgraded", "Sonnet", 0.86, "Claude Sonnet 5.5")),
                at = now - 26 * 3600, by = "工作室的 Mac mini", auto = true, shares = mapOf("opus" to 0.12),
            ),
            // 5 分钟前触发了今天的第 2 次 SafeGuard：建议停 30 分钟（关了提醒的不建议：DemoTweaks.apply）
            "sg" to mapOf(
                "d" to 2, "w" to 3, "m" to 5, "t" to 12, "next" to 60, "last" to roundAway(now - 5 * 60), "until" to roundAway(now + 25 * 60), "mins" to 30,
                "k" to listOf(listOf("cyber", "网络安全", 9), listOf("", "没写类别", 3)),
            ),
            "net" to mapOf(
                "result" to "ok", "trust" to 97, "trust_label" to "极度纯净", "dns" to "ok", "webrtc" to "ok", "at" to roundAway(now - 25 * 60),
                "source" to "launch",
            ),
            "cost" to cost(
                160.0, 11, weekly, now, 0.3, listOf(0.9741, 0.9752),
                models = listOf(DemoModel("claude-opus-5-5", 0.66), DemoModel("claude-sonnet-5-5", 0.30), DemoModel("claude-haiku-5-6", 0.04, "claude-haiku-5-5")),
                devices = listOf(DemoDevice("studio-mac", STUDIO, true, 0.82, false, now - 240), DemoDevice("lab-studio", LAB, false, 0.18, false, now - 1800)),
            ),
            "usage" to usage(
                now,
                mapOf(
                    "five_hour" to window(42.0, 2 * 3600 + 13 * 60.0, now), "seven_day" to window(63.0, weekly - now, now),
                    "model_scoped" to listOf(
                        window(18.0, weekly - now, now) + mapOf("name" to "Fable", "allowance_percent_of_weekly" to 50, "used_percent_of_weekly" to 9),
                    ),
                    "outdated_login_plan" to "Max",
                ),
            ),
            "weeks" to weeks(ds(58, 74, 112, 81, 66, 47, 95, 70, 39, 88, 77), 63.0, roundAway(weekly), partial = setOf(8), resets = mapOf(2 to 1)),
        )
    }

    /** Codex，5 小时的额度用完了；还能重置额度 2 次；Team 给的 */
    private fun personal(now: Double): Map<String, Any?> {
        val weekly = now + 4 * 86400 + 7 * 3600
        return mapOf(
            "id" to id(2), "aid" to aid(2), "tool" to "codex", "name" to "个人", "kind" to "oauth", "login" to "logged_in", "plan" to "Plus",
            "tier" to "standard", "busy" to false, "color" to "#30A46C", "badge" to "个", "team" to "示例 Team",
            // 时区跟出口关着，和出口对不上（打开它就对得上了：DemoTweaks.apply）
            "tz" to false, "tz_diff" to mapOf("t" to "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上，打开浏览器和 App 前会先问"),
            // 浏览器：在 MacBook Air 上建的，5 天前导出、导入到这台电脑上（导入以前自动备份了一份），前天又手动备份了一份；Team 后来定了一份
            // 别的配置，还用着自己的（能改用 Team 的；指定机型和系统只改这台电脑的）；内核停在旧的一版，不跟着自动更新；自动同步关着
            "browser" to browser(
                "3b7e90c2d14f6a85", browserSince - 30 * 86400, "macbook-air", Triple("macbook-air", browserSince - 5 * 86400 - 1800, browserSince - 5 * 86400),
                listOf(DemoBrowserBackup(browserSince - 2 * 86400, 1_286_144), DemoBrowserBackup(browserSince - 5 * 86400 - 60, 402_653, "import")),
                extra = mapOf(
                    "hw" to OWN_HARDWARE, "real" to true, "cfg" to "differs", "rev" to 1, "hwt" to "MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.3",
                    "pick" to mapOf("m" to HostMacs.HOST_ID, "os" to HOST_OS), "sync" to mapOf("on" to false),
                    "ker" to mapOf("v" to "159.0.8154.108-cca.2", "auto" to false, "new" to "159.0.8154.108-cca.3"),
                ),
            ),
            // 40 分钟前在别的设备上（同一个 Team 里登录了这个账号的 MacBook Air）检测过模型：都正常；2 小时内不能再检测
            "fp_can" to true,
            "fp" to fp(
                listOf(DemoFp("astra", "Astra", "ok", "Astra", 0.95, "GPT-6.2 Astra"), DemoFp("sol", "Sol", "ok", "Sol", 0.91, "GPT-6.1 Sol")),
                at = now - 40 * 60, by = "MacBook Air", next = now - 40 * 60 + 7200,
            ),
            "team_aliases" to listOf(mapOf("id" to team(1), "name" to "示例 Team", "alias" to "示例 Team-1")),
            "net" to mapOf(
                "result" to "ok", "trust" to 88, "trust_label" to "纯净", "dns" to "ok", "webrtc" to "ok", "at" to roundAway(now - 3 * 3600 - 600),
                "source" to "check",
            ),
            "cost" to cost(
                22.0, 6, weekly, now, 1.1, listOf(0.9093, 0.9107),
                models = listOf(DemoModel("gpt-6.2-astra", 0.74), DemoModel("gpt-6.1-sol", 0.26)),
                devices = listOf(DemoDevice("studio-mac", STUDIO, true, 1.0, false, now - 240)),
                unpriced = DemoUnpriced("codex-auto-review", listOf(9, 14, 11), listOf(2, 0, 3, 1)),
            ),
            "usage" to usage(
                now,
                mapOf(
                    "five_hour" to window(100.0, 65 * 60.0, now), "seven_day" to window(71.0, weekly - now, now),
                    "reset_credits" to mapOf("availableCount" to 2, "next_expires_epoch" to roundAway(now + 9 * 86400)),
                ),
            ),
            "weeks" to weeks(ds(45, 62, 80, 57, 91), 71.0, roundAway(weekly)),
        )
    }

    /**
     * 空闲，本周快重置了、还剩不少：建议先用；这台电脑自己的（不是 Team 给的：书房组以前给过它，现在不给了，还没定删除还是保留），
     * 还没检测过出口
     */
    private fun spare(now: Double): Map<String, Any?> {
        val weekly = now + 20 * 3600
        return mapOf(
            "id" to id(3), "aid" to aid(3), "tool" to "claude", "name" to "备用", "kind" to "oauth", "login" to "logged_in", "plan" to "Pro",
            "tier" to "standard", "busy" to false, "color" to "#0A84FF", "badge" to "备", "net" to emptyMap<String, Any?>(),
            // 书房组不再给了（能远程管理的电脑上才有：账号页问删除还是保留；这台电脑上的 cca 能删除）
            "dropped" to mapOf("id" to team(2), "name" to "书房组", "del" to true),
            // 时区跟出口关着；还没检测过模型（能请电脑检测）
            "tz" to false,
            // 没启用独立浏览器：用电脑上的 Google Chrome；还没打开过（没有资料、没有备份：「备份」灰着）
            "browser" to browser(null, null, null, backups = emptyList(), extra = mapOf("chrome" to true, "hw" to "Google Chrome")),
            "fp_can" to true,
            // 触发过 3 次 SafeGuard，最近一次是 12 天前：早就退到头了，不建议停
            "sg" to mapOf(
                "d" to 0, "w" to 0, "m" to 1, "t" to 3, "next" to 15, "last" to roundAway(now - 12 * 86400), "k" to listOf(listOf("bio", "生物", 3)),
            ),
            "cost" to cost(
                7.5, 3, weekly, now, 2.0, listOf(0.968, 0.9702),
                models = listOf(DemoModel("claude-sonnet-5-5", 0.81), DemoModel("claude-opus-5-5", 0.19)),
                devices = listOf(DemoDevice("studio-mac", STUDIO, true, 1.0, false, now - 240)),
            ),
            "usage" to usage(
                now,
                mapOf(
                    "five_hour" to window(8.0, 4 * 3600 + 20 * 60.0, now), "seven_day" to window(41.0, weekly - now, now),
                    "use_first" to mapOf("left_percent" to 59, "from_epoch" to now - 3600, "until_epoch" to roundAway(weekly)),
                ),
            ),
            "weeks" to weeks(ds(33, 52), 41.0, roundAway(weekly)),
        )
    }

    /** 登录失效了（用的是以前查到的）；Team 给的，出口是两天前测的（过时了） */
    private fun second(now: Double): Map<String, Any?> {
        val weekly = now + 2 * 86400
        return mapOf(
            "id" to id(4), "aid" to aid(4), "tool" to "claude", "name" to "账号 2", "kind" to "oauth", "login" to "logged_in", "plan" to "Max",
            "tier" to "advanced", "busy" to false, "color" to "#E5484D", "badge" to "2", "team" to "示例 Team",
            "net" to mapOf(
                "result" to "ok", "trust" to 90, "trust_label" to "纯净", "dns" to "ok", "webrtc" to "ok", "stale" to true,
                "at" to roundAway(now - 2 * 86400),
            ),
            // 工作室的 Mac mini（Team 的管理员）检测过模型，经 Team 同步过来：Fable 只有两道题答出来（仅供参考），Opus 额度用完了；
            // MacBook Air 是 Team 的成员：Team 给的账号只在管理员设备上检测（fp_why）
            "fp" to fp(
                listOf(DemoFp("fable", "Fable", "ok", "Fable", 0.72, "Claude Fable 5.1"), DemoFp("opus", "Opus", "limit")),
                at = now - 5 * 86400, tentative = setOf("fable"), by = "工作室的 Mac mini",
            ),
            "fp_why" to "admin",
            "cost" to cost(
                48.0, 4, weekly, now, 2.7, listOf(0.9712, 0.9718),
                models = listOf(DemoModel("claude-opus-5-5", 0.58), DemoModel("claude-sonnet-5-5", 0.42)),
                devices = listOf(
                    DemoDevice("macbook-air", AIR, true, 0.64, false, now - 600),
                    DemoDevice("office-imac", OFFICE, false, 0.36, true, now - 3 * 86400 - 5 * 3600),
                ),
            ),
            "usage" to mapOf(
                "source" to "cache", "fetched_epoch" to now - 5 * 3600, "stale" to true, "error_code" to "auth",
                "five_hour" to window(12.0, -3600.0, now), "seven_day" to window(35.0, weekly - now, now),
            ),
            "weeks" to weeks(ds(60, 44, 71), 35.0, roundAway(weekly)),
        )
    }

    /** 一台设备：名字、编号、是不是放上来的那台电脑、占多少、很久没同步上来、上次同步上来的时间 */
    private data class DemoDevice(val name: String, val key: String, val me: Boolean, val share: Double, val stale: Boolean, val synced: Double?)

    /** 一个模型：名字、占多少、暂按哪个模型的价格 */
    private data class DemoModel(val name: String?, val share: Double, val pricedAs: String? = null)

    /** 没有公开价格的模型：名字、按周、按天最后几项各几次 */
    private data class DemoUnpriced(val name: String, val weeks: List<Long>, val days: List<Long>)

    /**
     * 折合金额（美元换成美分，和 cca 放上来的一样；docs/dev/remote.md「手机上的账号」）：按周 13 项（最后一项是这一周，到 weekEnd 为止）、
     * 按天 30 项（最后一项是今天）。base 是工作日平均每天多少美元（周末少一些），有记录的是最近 n 周（头一周只记了后几天：颜色浅的那一项）；
     * 合计、平均照 cca 的算法（平均算过完的、开始有记录以后的那几项）。请求数差不多 4 美分一次，读缓存的 token 照 hit（每一项、每个模型的
     * 四样 token 也照它）。models 是各占多少；unpriced 是没有公开价格的模型（只计请求数：按周、按天最后几项各几次）；devices 是用过它的设备
     * （3.8.0 起总是带着：只有一台时没有它自己的那一份，两台以上时每台带它的金额、平均、缓存命中率、按模型的，各项围着给的比例上下摆一点）
     */
    private fun cost(
        base: Double, n: Int, weekEnd: Double, now: Double, seed: Double, hit: List<Double>,
        models: List<DemoModel> = emptyList(), devices: List<DemoDevice> = emptyList(), unpriced: DemoUnpriced? = null,
    ): MutableMap<String, Any?> {
        val week = 7 * 86400.0
        val zone = ZoneId.systemDefault()
        val today = Instant.ofEpochMilli((now * 1000).toLong()).atZone(zone).toLocalDate()
        fun startOf(d: LocalDate): Double = d.atStartOfDay(zone).toEpochSecond().toDouble()
        val dayEnd = startOf(today.plusDays(1))
        val since = weekEnd - n * week + 2 * 86400
        fun cents(usd: Double): Long = roundAway(usd * 100).toLong()
        val weekStarts = (0 until 13).map { weekEnd - (13 - it) * week }
        val weeks = weekStarts.mapIndexed { i, start ->
            if (start + week <= since) return@mapIndexed 0L
            var usd = base * 5.9 * (1 + 0.18 * sin(i * 1.9 + seed))
            if (start < since) usd *= (start + week - since) / week
            if (i == 12) usd *= minOf(maxOf((now - start) / week, 0.05), 1.0)
            cents(usd)
        }
        val dayList = (0 until 30).map { today.plusDays((it - 29).toLong()) }
        val dayStarts = dayList.map { startOf(it) }
        val days = dayList.mapIndexed { i, day ->
            val start = dayStarts[i]
            if (start + 86400 <= since) return@mapIndexed 0L
            val weekend = day.dayOfWeek == DayOfWeek.SUNDAY || day.dayOfWeek == DayOfWeek.SATURDAY
            var usd = base * (1 + 0.25 * sin(i * 1.3 + seed)) * (if (weekend) 0.45 else 1.0)
            if (start < since) usd *= maxOf(start + 86400 - since, 0.0) / 86400
            if (i == 29) usd *= minOf(maxOf((now - start) / 86400, 0.15), 1.0)
            cents(usd)
        }
        fun average(v: List<Long>, starts: List<Double>): Pair<Long?, Int> {
            val done = v.indices.toList().dropLast(1).filter { starts[it] >= since }
            if (done.isEmpty()) return null to 0
            return roundAway(done.sumOf { v[it] }.toDouble() / done.size).toLong() to done.size
        }

        /** 每一项的请求数；没有公开价格的那几次接在最后几项上 */
        fun requests(v: List<Long>, tail: List<Long>): List<Long> =
            v.mapIndexed { i, c ->
                val j = i - (v.size - tail.size)
                roundAway(c / 4.0).toLong() + (if (j >= 0) tail[j] else 0L)
            }
        fun onlyTail(count: Int, tail: List<Long>): List<Long> = requests(List(count) { 0L }, tail)

        /** 读缓存的、输入的 token（一美分差不多 2,000 个输入的 token） */
        fun tokens(c: Long, h: Double): List<Long> = listOf(roundAway(c * 2000 * h).toLong(), c * 2000)

        /** 一项的四样 token（输入、输出、缓存读、缓存写）：读缓存的和上面一样，没走缓存的那一部分大多是缓存写，输出差不多是输入的百分之一 */
        fun four(c: Long, h: Double): List<Long> {
            val all = (c * 2000).toDouble()
            val read = roundAway(all * h)
            val rest = all - read
            return listOf(roundAway(rest * 0.2).toLong(), roundAway(all * 0.012).toLong(), read.toLong(), roundAway(rest * 0.8).toLong())
        }
        val (wAvg, wN) = average(weeks, weekStarts)
        val (dAvg, dN) = average(days, dayStarts)
        val wSum = weeks.sum()
        val dSum = days.sum()
        val uw = unpriced?.weeks ?: emptyList()
        val ud = unpriced?.days ?: emptyList()
        val out = linkedMapOf<String, Any?>(
            "since" to roundAway(since), "weeks" to weeks, "week_end" to roundAway(weekEnd), "week_hours" to List(13) { 168 },
            "days" to days, "day_end" to roundAway(dayEnd), "sum" to listOf(wSum, dSum), "average" to listOf(wAvg, dAvg),
            "average_n" to listOf(wN, dN), "cache_hit" to hit,
            "day_date" to "%04d-%02d-%02d".format(today.year, today.monthValue, today.dayOfMonth),
            "req" to listOf(requests(weeks, uw), requests(days, ud)), "hit_tokens" to listOf(tokens(wSum, hit[0]), tokens(dSum, hit[1])),
            "tk" to listOf(weeks.map { four(it, hit[0]) }, days.map { four(it, hit[1]) }),
        )

        /** 一个模型一行（占这个账号的 share、这台设备占 part）：金额、请求数、缓存命中率（围着账号的上下摆一点）、token（整个账号的、设备的都带） */
        fun modelRow(i: Int, m: DemoModel, part: Pair<Double, Double> = 1.0 to 1.0): List<Any?> {
            val wc = roundAway(wSum * m.share * part.first).toLong()
            val dc = roundAway(dSum * m.share * part.second).toLong()
            val h = listOf(minOf(hit[0] + (if (i % 2 == 0) 0.004 else -0.011), 1.0), minOf(hit[1] + (if (i % 2 == 0) 0.003 else -0.009), 1.0))
            return listOf(
                m.name, wc, dc, m.pricedAs, listOf(roundAway(wc / 4.0).toLong(), roundAway(dc / 4.0).toLong()), listOf(0, 0), h,
                listOf(tokens(wc, h[0]), tokens(dc, h[1])), listOf(four(wc, h[0]), four(dc, h[1])),
            )
        }
        if (models.isNotEmpty() || unpriced != null) {
            val rows = models.mapIndexed { i, m -> modelRow(i, m) }.toMutableList()
            if (unpriced != null) {
                val w = unpriced.weeks.sum()
                val d = unpriced.days.sum()
                rows += listOf(unpriced.name, 0, 0, null, listOf(w, d), listOf(w, d), listOf(null, null))
                out["unpriced"] = listOf(onlyTail(13, uw), onlyTail(30, ud))
                out["unpriced_models"] = listOf(unpriced.name)
                out["unpriced_n"] = w
            }
            out["models"] = rows
        }
        if (devices.isNotEmpty()) {
            // 各台设备在每一项里各占多少：围着给的比例上下摆一点（各台的图不一样），加起来是这一项的
            fun split(v: List<Long>, k: Double): List<List<Long>> =
                v.mapIndexed { i, total ->
                    val w = devices.mapIndexed { j, d -> d.share * (1 + 0.35 * sin(i * k + seed + j * 2.1)) }
                    val sum = w.sum()
                    w.map { if (sum > 0) roundAway(total * it / sum).toLong() else 0L }
                }
            val ws = split(weeks, 1.7)
            val dsplit = split(days, 0.9)
            out["devices"] = devices.mapIndexed { j, d ->
                val w = ws.map { it[j] }
                val dd = dsplit.map { it[j] }
                val sw = w.sum()
                val sd = dd.sum()
                val more = linkedMapOf<String, Any?>("k" to d.key)
                if (devices.size >= 2) {
                    val (wa, wn) = average(w, weekStarts)
                    val (da, dn) = average(dd, dayStarts)
                    val part = (if (wSum > 0) sw.toDouble() / wSum else 0.0) to (if (dSum > 0) sd.toDouble() / dSum else 0.0)
                    more += mapOf(
                        "weeks" to w, "days" to dd, "sum" to listOf(sw, sd), "average" to listOf(wa, da), "average_n" to listOf(wn, dn),
                        "cache_hit" to listOf(hit[0] - 0.006 * j, hit[1] - 0.006 * j),
                        "models" to models.mapIndexed { i, m -> modelRow(i, m, part) },
                    )
                }
                listOf(d.name, if (d.me) 1 else 0, sw, sd, if (d.stale) 1 else 0, d.synced?.let { roundAway(it) }, more)
            }
        }
        return out
    }

    /**
     * 那台电脑上的会话（宿主的 sessions_doc：[工具, 账号编号, 目录, 开始, 最后, 美分, 请求数, token, 记号, 补上的美分, 没算钱的请求数,
     * 模型, 内容简介, 评审]，最后使用的在前；「会话与评审」页按工具分组、两台电脑的放在一起）：工作室的 Mac mini 上六个（有一个按同系列估算的新模型、
     * 一个认不出是哪个账号的也没有标题，最早的那个金额最多：按金额排在最前面；三个评审过，Codex 的一个是评审自己的对话），MacBook Air 上三个
     * （Antigravity 的一个，一个补上了一部分、一个都没有公开价格）
     */
    private fun sessions(pid: String, now: Double, kept: Boolean): List<List<Any?>> {
        fun row(
            tool: String, account: Int?, dir: String?, first: Double, last: Double, cents: Int, requests: Int, tokens: List<Int>,
            mark: Int = 0, gap: Int = 0, unpriced: Int = 0, models: List<List<Any?>>, topic: String? = null, review: Any? = null, again: Int? = null,
        ): List<Any?> =
            listOf(
                tool, account?.let { id(it) }, dir, roundAway(now - first), roundAway(now - last), cents, requests, tokens, mark, gap, unpriced, models,
                topic, review, again?.let { resumed(it, account, kept) },
            )
        fun model(name: String, cents: Int, requests: Int, unpriced: Int = 0, pricedAs: String? = null): List<Any?> =
            listOf(name, cents, requests, unpriced, pricedAs)
        if (pid.startsWith("a1")) {
            return listOf(
                row(
                    "claude", 1, "~/srv/api", 2 * 3600 + 640.0, 90.0, 1243, 186, listOf(41230, 98211, 8_233_190, 412_003),
                    models = listOf(model("claude-opus-5-5", 1190, 160), model("claude-haiku-4-5", 53, 26)),
                    topic = "给订单接口加幂等键", review = listOf(6, 2, "o"), again = 1,
                ),
                row(
                    "codex", 2, "~/srv/api", 2 * 3600 + 600.0, 95.0, 412, 58, listOf(96000, 21000, 1_140_000, 0),
                    models = listOf(model("gpt-6.3-astra", 412, 58)), review = "给订单接口加幂等键",
                ),
                row(
                    "codex", 2, "~/notes", 25 * 60.0, 300.0, 186, 40, listOf(30000, 12000, 50000, 0), models = listOf(model("gpt-6-astra", 186, 40)),
                    topic = "整理上周的会议记录", again = 2,
                ),
                row(
                    "claude", 3, "~/Projects/docs", 50 * 60.0, 1200.0, 320, 54, listOf(120_000, 45000, 2_400_000, 160_000), mark = 1,
                    models = listOf(model("claude-sonnet-5-6", 300, 50, pricedAs = "claude-sonnet-5-5"), model("claude-haiku-4-5", 20, 4)),
                    topic = "把安装说明改成三步，配上截图", review = listOf(5, 1, "s"), again = 3,
                ),
                row(
                    "claude", null, null, 9 * 86400.0, 9 * 86400 - 300.0, 2, 3, listOf(3000, 300, 0, 0), models = listOf(model("claude-haiku-4-5", 2, 3)),
                    again = 4,
                ),
                row(
                    "claude", 1, "~/srv/migrate", 10 * 86400 + 5400.0, 10 * 86400.0, 4820, 412, listOf(120_400, 301_822, 30_210_988, 1_288_410),
                    models = listOf(model("claude-opus-5-5", 4710, 380), model("claude-haiku-4-5", 110, 32)),
                    topic = "把用户表拆成两张，迁移数据", review = listOf(14, 5, "x"), again = 5,
                ),
            )
        }
        return listOf(
            row(
                "agy", 5, null, 6 * 3600.0, 5 * 3600.0, 640, 18, listOf(210_000, 9000, 1_300_000, 0),
                models = listOf(model("gemini-3-pro", 590, 14), model("gemini-3-flash", 50, 4)), topic = "画登录流程的示意图",
            ),
            row(
                "claude", 4, "~/Projects/site", 86400 + 3600.0, 86400 - 1800.0, 905, 120, listOf(88000, 61000, 5_100_000, 230_000), gap = 120,
                models = listOf(model("claude-opus-5-5", 905, 120)), topic = "首页改版：导航和页脚",
            ),
            row(
                "codex", 6, "~/scratch", 3 * 86400.0, 3 * 86400 - 2400.0, 0, 2, listOf(2000, 400, 0, 0), mark = 2, unpriced = 2,
                models = listOf(model("gpt-new-9", 0, 2, unpriced = 2)), topic = "试试新模型",
            ),
        )
    }

    /** 续接那一项（宿主的 Again::row）：[会话的编号, 用哪个账号]。认不出是哪个账号的只有前一样；「备用」是 Team 不再分配的，选了保留（kept）才接着用它 */
    private fun resumed(n: Int, account: Int?, kept: Boolean): List<String> = listOfNotNull(past(n), account?.takeIf { it != 3 || kept }?.let { id(it) })

    /**
     * 工作室的 Mac mini 上评审过的会话（宿主的 reviews_doc：[账号编号, 名字, 内容简介, 目录, 最后评审的时间, [[工具, 账号编号, 名字, 模型,
     * 思考强度, 快速模式, 评了几次, 几次有问题, [[时间, 结果, 确凿几条, 待核实几条]…]]…], 会话的工具（Claude Code 的不写）, 续接]）：最前面是那个 Codex 的会话
     * （DemoReview：请的是 Claude 的「工作」，上一轮的 2 条正等着定交不交；刚开始评，会话用量里还没统计到它），后面三个是 Claude Code 的、和上面评审过的
     * 三个会话对得上；中间那个先请的是已经不在列表里的 Antigravity 账号，后来换成了「个人」
     */
    private fun reviews(now: Double, kept: Boolean): List<List<Any?>> {
        fun round(ago: Double, r: String, confirmed: Int = 0, suspects: Int = 0): List<Any?> = listOf(roundAway(now - ago), r, confirmed, suspects)
        fun codex(count: Int, found: Int, rounds: List<List<Any?>>): List<Any?> =
            listOf("codex", id(2), null, "gpt-6.3-astra", "xhigh", 1, count, found, rounds)
        fun again(n: Int, account: Int): List<Any?> = resumed(n, account, kept)
        return listOf(
            listOf(
                id(2), null, "账单导出改成按月分文件", "~/srv/billing", roundAway(now - 60),
                listOf(listOf("claude", id(1), null, "opus", "high", 0, 3, 2, listOf(round(2400.0, "o"), round(1300.0, "f", 1), round(60.0, "f", 2)))),
                "codex", again(9, 2),
            ),
            listOf(
                id(1), null, "给订单接口加幂等键", "~/srv/api", roundAway(now - 95),
                listOf(
                    codex(6, 2, listOf(round(7800.0, "o"), round(6100.0, "f", 2, 1), round(4300.0, "f", 1), round(2700.0, "s", 0, 1), round(1300.0, "o"), round(95.0, "o"))),
                ),
                null, again(1, 1),
            ),
            listOf(
                id(3), null, "把安装说明改成三步，配上截图", "~/Projects/docs", roundAway(now - 1240),
                listOf(
                    listOf("agy", null, "旧的 Gemini", "gemini-4-carbon", "high", 0, 2, 1, listOf(round(2900.0, "o"), round(2500.0, "f", 1))),
                    codex(3, 0, listOf(round(2100.0, "o"), round(1700.0, "o"), round(1240.0, "s", 0, 2))),
                ),
                null, again(3, 3),
            ),
            listOf(
                id(1), null, "把用户表拆成两张，迁移数据", "~/srv/migrate", roundAway(now - 10 * 86400 - 120),
                listOf(
                    codex(
                        14, 5,
                        listOf("o", "f", "o", "o", "f", "s", "o", "x").zip(listOf(0, 1, 0, 0, 3, 0, 0, 0)).mapIndexed { i, (r, n) ->
                            round(10 * 86400 + 120 + (7 - i) * 640.0, r, n, if (i == 5) 1 else 0)
                        },
                    ),
                ),
                null, again(5, 1),
            ),
        )
    }

    /**
     * 同上，按金额挑的（宿主的 sessions_by_usd：近 14 天的会话里每种工具金额最多的 20 个）：演示的都不到 20 个，是同样那几个，金额多的在前
     * （一样多的最后使用的在前）
     */
    private fun sessionsByUSD(pid: String, now: Double, kept: Boolean): List<List<Any?>> =
        sessions(pid, now, kept).sortedWith(
            compareByDescending<List<Any?>> { (it[5] as Number).toLong() }.thenByDescending { (it[4] as Number).toDouble() },
        )

    /**
     * 那台电脑自己认不出是哪个账号的用量（cca 的 cost_meta 给的 orphan：按日历的周切，没有请求数、每一项的 token；3.9.8 起带着读缓存的、
     * 输入的 token 和按模型的）
     */
    private fun orphan(now: Double, name: String): Map<String, Any?> {
        val o = cost(1.4, 7, calendarWeekEnd(now), now, 5.3, listOf(0.71, 0.69), models = listOf(DemoModel("claude-sonnet-5-5", 0.8), DemoModel(null, 0.2)))
        o.remove("req")
        o.remove("tk")
        o["name"] = name
        return o
    }

    /**
     * 那台电脑上不在账号表里的账号的用量（cca 的 removed_doc：一个账号一项、带账号摘要；按日历的周切，没有按设备的）：工作室的
     * Mac mini 上一个删掉了的 Claude 账号（别的电脑上没有列着它，算进合计），以前经 Team 同步过：还有 office-imac 上的那一份（others）
     */
    private fun removed(now: Double): List<Map<String, Any?>> =
        listOf(
            mapOf(
                "tool" to "claude", "n" to 1, "aid" to aid(9),
                "cost" to cost(0.9, 9, calendarWeekEnd(now), now, 2.2, listOf(0.93, 0.91), models = listOf(DemoModel("claude-opus-5-5", 1.0))),
                "others" to listOf(
                    mapOf(
                        "k" to OFFICE, "name" to "office-imac", "stale" to true,
                        "cost" to cost(0.4, 6, calendarWeekEnd(now), now, 4.1, listOf(0.9, 0.88), models = listOf(DemoModel("claude-opus-5-5", 1.0))),
                    ),
                ),
            ),
        )

    /** 按日历切的周（周一 0 点开始）这一周的结束：Antigravity 没有本周的额度，折合金额按日历的周算 */
    private fun calendarWeekEnd(now: Double): Double {
        val zone = ZoneId.systemDefault()
        val today = Instant.ofEpochMilli((now * 1000).toLong()).atZone(zone).toLocalDate()
        return today.with(TemporalAdjusters.next(DayOfWeek.MONDAY)).atStartOfDay(zone).toEpochSecond().toDouble()
    }

    /**
     * 第三方 API 账号：没有套餐、订阅的用量（头像是钥匙），卡片上写它的模型；接口连得上。折合金额（4.0.12 以后的 cca 才算）：经这个接口用的
     * Claude 模型照官方 API 的价格折算，按日历的周算；4.0.25 起经电脑的第一个 Team 同步（名字一样的算一个账号），演示里只有这台电脑用过
     */
    private fun api(now: Double): Map<String, Any?> =
        mapOf(
            "id" to id(7), "tool" to "claude", "name" to "API", "kind" to "api", "login" to "api", "plan" to "", "tier" to "", "busy" to false,
            "model" to "claude-sonnet-5-5", "net" to mapOf("result" to "api_ok", "at" to roundAway(now - 2 * 3600), "source" to "launch"),
            "cost" to cost(
                2.2, 2, calendarWeekEnd(now), now, 4.6, listOf(0.912, 0.918),
                models = listOf(DemoModel("claude-sonnet-5-5", 1.0)),
                devices = listOf(DemoDevice("studio-mac", STUDIO, true, 1.0, false, now - 240)),
            ),
        )

    /** ChatGPT 的 Go 套餐（entry），这台电脑自己的；出口有问题（在不支持的地区，WebRTC 也可能泄露） */
    private fun go(now: Double): Map<String, Any?> {
        val weekly = now + 6 * 86400 + 2 * 3600
        return mapOf(
            "id" to id(6), "aid" to aid(6), "tool" to "codex", "name" to "副号", "kind" to "oauth", "login" to "logged_in", "plan" to "Go",
            "tier" to "entry", "busy" to false, "color" to "#12A594", "badge" to "副",
            "net" to mapOf(
                "result" to "restricted", "region" to "中国大陆", "trust" to 12, "trust_label" to "受限", "dns" to "ok", "webrtc" to "leak",
                "at" to roundAway(now - 40 * 60), "source" to "launch",
            ),
            "cost" to cost(
                2.4, 3, weekly, now, 3.5, listOf(0.9001, 0.9023), models = listOf(DemoModel("gpt-6.1-sol", 1.0)),
                devices = listOf(DemoDevice("macbook-air", AIR, true, 1.0, false, now - 600)),
            ),
            "usage" to usage(now, mapOf("five_hour" to window(23.0, 3 * 3600 + 40 * 60.0, now), "seven_day" to window(18.0, weekly - now, now))),
            "weeks" to weeks(ds(26, 41), 18.0, roundAway(weekly)),
        )
    }

    /**
     * Antigravity：两组额度，是同一个 Team 里别的设备（lab-studio）查到、同步过来的；Team 给的，出口的纯净度偏低；路由器给它选错了节点
     * （电脑上的界面 App 查到的）
     */
    private fun gemini(now: Double): Map<String, Any?> {
        fun bucket(used: Double, seconds: Double, slot: String): Map<String, Any?> = window(used, seconds, now) + ("slot" to slot)
        val end = roundAway(now + 5 * 86400)
        return mapOf(
            "id" to id(5), "tool" to "agy", "name" to "Gemini", "kind" to "oauth", "login" to "logged_in", "plan" to "Pro",
            "tier" to "standard", "busy" to false, "color" to "#F76B15", "badge" to "G", "team" to "示例 Team", "port" to "drift",
            // 还没检测过模型；MacBook Air 是 Team 的成员：Team 给的账号只在管理员设备上检测
            "fp_why" to "admin",
            // 实际模型：近 30 天有两种与选的模型不一致
            "act" to actualDoc(now, own = true),
            "net" to mapOf(
                "result" to "low_purity", "trust" to 45, "trust_label" to "一般", "dns" to "ok", "webrtc" to "ok", "at" to roundAway(now - 5 * 3600),
                "source" to "check",
            ),
            "cost" to cost(
                9.0, 6, calendarWeekEnd(now), now, 4.2, listOf(0.95, 0.9521),
                models = listOf(DemoModel("gemini-3-pro", 0.78), DemoModel("gemini-3-flash", 0.22)),
                devices = listOf(DemoDevice("macbook-air", AIR, true, 1.0, false, now - 600)),
            ),
            "usage" to usage(
                now,
                mapOf(
                    "source" to "cache", "by" to "lab-studio",
                    "quota_groups" to listOf(
                        mapOf("name" to "Gemini models", "buckets" to listOf(bucket(35.0, 3 * 3600.0, "five_hour"), bucket(52.0, 5 * 86400.0, "seven_day"))),
                        mapOf(
                            "name" to "Claude and GPT models",
                            "buckets" to listOf(bucket(86.0, 90 * 60.0, "five_hour"), bucket(64.0, 5 * 86400.0, "seven_day")),
                        ),
                    ),
                ),
            ),
            // 每组额度各记一份每周用量（本周的和上面的本周额度一样）
            "weeks_groups" to listOf(
                weeks(ds(44, 58, 71, 63), 52.0, end) + mapOf("id" to "gemini-weekly", "name" to "Gemini models"),
                weeks(ds(20, 35, 90, 61), 64.0, end, partial = setOf(0)) + mapOf("id" to "3p-weekly", "name" to "Claude and GPT models"),
            ),
        )
    }
}

/** 演示里请电脑新备份的一份浏览器资料（DemoTweaks.browserBackups；iPhone 的 DemoBrowserBackup）：什么时候、多大（字节）、为什么备份的（null 是手动的） */
data class DemoBrowserBackup(val at: Double, val size: Long, val auto: String? = null)

/** 演示里一个中转的优选 IP（DemoTweaks.relayIPs）：几个、什么时候定的、是不是测速挑的 */
data class DemoRelayIPs(val count: Int, val at: Double?, val tested: Boolean)

/** 示例 Team 定的一个中转（代号是演示的） */
data class DemoRelayHop(val id: String, val name: String, val cf: Boolean)

/**
 * 演示里远程管理改过的（iPhone 的 DemoTweaks）：别名（账号的编号 → 新名字；去掉别名的回到原来的名字）、排序（电脑|工具 →
 * 编号的先后）、重置过额度的（编号 → 什么时候：用量清零、次数减一）、「远程会话」的开关、普通屏幕、局域网直连、状态栏里的本次金额的开关（电脑 → 开没开）、
 * 自动审查的等效模型（电脑 → 模型名）、时区跟出口（账号的编号 → 开没开）、Team 不再分配的账号定了的（账号的编号 → 从列表里拿掉了没有：
 * 删了、移出了的拿掉，保留的不再问）、请电脑检测模型的时候（账号的编号 → 什么时候请的：和真的 cca 一样一台电脑上一次只检测一个账号，
 * 前面有在检测的先排队，apply）、模型检测的阈值（电脑|工具 → 百分之几；没改过的是默认的 60%）、请电脑备份的浏览器资料、换过的浏览器配置、
 * 代理中转（用哪个、优选 IP、路由器上有没写进去的）
 */
class DemoTweaks {
    val names = HashMap<String, String>()
    val order = HashMap<String, List<String>>()
    val resets = HashMap<String, Double>()
    val remote = HashMap<String, Boolean>()
    val inline = HashMap<String, Boolean>()
    val lan = HashMap<String, Boolean>()
    val costLine = HashMap<String, Boolean>()
    val costReview = HashMap<String, String>()
    val exitTz = HashMap<String, Boolean>()
    val dropped = HashMap<String, Boolean>()
    val fingerprint = HashMap<String, Double>()
    val fpThreshold = HashMap<String, Int>()

    /** 会话限制（电脑|项 → 数；没改过的是 cca 默认的） */
    val sessionLimits = HashMap<String, Int>()

    /**
     * 并行评审三种工具的会话各请哪个账号（电脑|被评审的工具 → 账号的编号；没有是没选，cca 默认的）：演示里工作室的 Mac mini 上 Claude Code 的会话
     * 请着「个人」（ChatGPT），Codex 的会话请着「工作」（Claude），Antigravity 的会话不评审
     */
    val reviewer = hashMapOf("a1".repeat(16) + "|claude" to DemoAccounts.id(2), "a1".repeat(16) + "|codex" to DemoAccounts.id(1))

    /** 评审用的模型、思考强度、快速模式（电脑|被评审的工具|评审的工具；没改过的照 reviewerUsual） */
    val reviewerKnobs = HashMap<String, ReviewerKnobs>()

    /** 判别器的偏好表（电脑 → 类 → 「工具:模型」；没改过的是 cca 默认的） */
    val route = HashMap<String, Map<String, List<String>>>()

    /** 请电脑备份、恢复过的浏览器资料（账号的编号 → 新备份的几份：手动备份的、恢复前自动备份的）：和原来的几份合起来照时间排，留最新的 keep 份 */
    val browserBackups = HashMap<String, MutableList<DemoBrowserBackup>>()

    /** 账号的编号 → 浏览器改用 Team 定的配置了（true）、换回自己的了（false） */
    val browserConfigs = HashMap<String, Boolean>()

    /** 账号的编号 → 给它的浏览器指定的机型、系统；跟不跟着自动更新内核（改过的） */
    val browserPicks = HashMap<String, Pair<String, String>>()
    val browserKernels = HashMap<String, Boolean>()

    /** 账号的编号 → 和云端自动同步没有（改过的）、一键备份时存到云端的那一份是什么时候的 */
    val browserSyncs = HashMap<String, Boolean>()
    val browserClouds = HashMap<String, Double>()

    /**
     * 代理中转换成了哪个（电脑|哪一边 → 中转的代号或者 direct）、优先用示例 Team 的中转的（电脑|哪一边）、改过的优选 IP（电脑|哪一边|中转的代号 →
     * 几个、什么时候、是不是测速挑的）、路由器上有没写进去的（电脑）
     */
    val relayUse = HashMap<String, String>()
    val relayPrefer = HashSet<String>()
    val relayIPs = HashMap<String, DemoRelayIPs>()
    val relayWait = HashSet<String>()
    /** 检测哪种工具的账号（电脑|工具，改过的）：默认只有 Claude */
    val riskWatch = HashMap<String, Boolean>()
    val riskIntercept = HashMap<String, Boolean>()

    /** 触发 SafeGuard 以后提不提醒（电脑，改过的）：默认提醒 */
    val riskSafeguard = HashMap<String, Boolean>()
    val riskKnobs = HashMap<String, Int>()
    val riskBanned = HashSet<String>()
    val riskUnbannedTombs = HashSet<String>()
    val riskUnmuted = HashSet<String>()

    /** 「Claude 墓碑」页上标过的套餐、来源、属于哪个 Team（账号的编号|plan、source、team → 标成了什么，空的是清掉了标记） */
    val cemeteryMarks = HashMap<String, String>()

    fun riskWatched(pid: String, tool: String): Boolean = riskWatch[pid + "|" + tool] ?: (tool == "claude")

    /** 启动前检不检查：默认不检查，只评分 */
    fun riskAsks(pid: String): Boolean = riskIntercept[pid] ?: false

    fun safeguardWarns(pid: String): Boolean = riskSafeguard[pid] ?: true

    fun riskSettingsDoc(pid: String): Map<String, Any?> = mapOf(
        "claude" to mapOf("value" to riskWatched(pid, "claude"), "default" to true),
        "codex" to mapOf("value" to riskWatched(pid, "codex"), "default" to false),
        "agy" to mapOf("value" to riskWatched(pid, "agy"), "default" to false),
        "intercept" to mapOf("value" to riskAsks(pid), "default" to false),
        "safeguard" to mapOf("value" to safeguardWarns(pid), "default" to true),
        "cooldown" to mapOf("value" to (riskKnobs[pid + "|cooldown"] ?: 5), "default" to 5, "max" to 1440, "choices" to listOf(0, 2, 5, 10, 15, 30, 60)),
        "travel" to mapOf("value" to (riskKnobs[pid + "|travel"] ?: 60), "default" to 60, "max" to 1440, "choices" to listOf(0, 15, 30, 60, 120, 240)),
        "quarantine" to mapOf("value" to (riskKnobs[pid + "|quarantine"] ?: 48), "default" to 48, "max" to 720, "choices" to listOf(0, 12, 24, 48, 72, 168)),
    )

    fun hostRiskDoc(pid: String, accounts: List<Map<String, Any?>>, now: Double): Map<String, Any?> {
        val a1 = DemoAccounts.id(1)
        val a3 = DemoAccounts.id(3)
        val n1 = (accounts.firstOrNull { it["id"] == a1 }?.get("name") as? String) ?: "工作"
        val n3 = (accounts.firstOrNull { it["id"] == a3 }?.get("name") as? String) ?: "备用"
        val muted = if (pid in riskUnmuted) {
            emptyList()
        } else {
            listOf(mapOf("repo" to "9f8e7d6c5b4a3210", "label" to "docs", "at" to roundAway(now - 7200)))
        }
        val tombs = if ("c0ffee1234567890" in riskUnbannedTombs) {
            emptyList()
        } else {
            listOf(
                mapOf(
                    "id" to "c0ffee1234567890", "hint" to "旧测试号", "by" to "studio-mac", "exits" to 1, "repos" to 1,
                    "banned" to roundAway(now - 5 * 86400), "expires" to roundAway(now + 25 * 86400),
                ),
            )
        }
        val watched = riskWatched(pid, "claude")
        val edges = if (watched) {
            listOf(
                mapOf(
                    "a" to a1, "b" to a3, "a_name" to n1, "b_name" to n3, "pct" to 24, "high" to false,
                    "reasons" to listOf(mapOf("code" to "custom_ext", "pct" to 24, "text" to "共用 2 个自定义 MCP / 插件 / 技能")),
                ),
            )
        } else {
            emptyList()
        }
        return mapOf(
            "tools" to mapOf(
                "claude" to mapOf(
                    "custom" to if (watched) 2 else 0,
                    "edges" to edges,
                    "clusters" to emptyList<Map<String, Any?>>(),
                    "tombstones" to tombs,
                    "muted" to muted,
                ),
            ),
        )
    }

    /** 演示里已移出或删除的一个账号：叫什么、最后一次用它是哪一天（补标记为已封号时说的）；不是的（还在账号列表里、已经标记过）是 null */
    fun riskGone(id: String, now: Double): Pair<String, String>? {
        val x = (hostCemeteryDoc(emptyList(), now)["retired"] as List<*>).firstNotNullOfOrNull { r -> (r as? Map<*, *>)?.takeIf { it["id"] == id } }
        val end = x?.get("end") as? Double ?: return null
        val day = Instant.ofEpochSecond(end.toLong()).atZone(ZoneId.systemDefault()).toLocalDate()
        return (x["name"] as String) to day.toString()
    }

    /**
     * 那台电脑的 Claude 墓碑（iPhone 的 hostCemeteryDoc；宿主的 cemetery，照 cca 的 cemetery.rs 算）：在用的是它上面的 Claude 账号，标记过已封号的在「已封号」里；
     * 另有六条封号记录（5 天前的那条就是账号风控页上的那条，撤销了的算已删除的；一条是别的电脑标记的，没有使用记录）和一个移出了账号列表的。
     * 移出、删除的补标记了也在「已封号」里，没有 30 天保护期。套餐、来源照标过的（cemeteryMarks）；「老主力」不知道来自哪个 Team，能选
     */
    fun hostCemeteryDoc(accounts: List<Map<String, Any?>>, now: Double): Map<String, Any?> {
        val day = 86400.0
        val tiers = mapOf("pro" to "standard", "max" to "advanced", "ultra" to "premium")
        val here = "在「studio-mac」上标记"

        // days：用了几天，null 是没有使用记录
        class Row(val list: String, val days: Double?, val plan: String, val source: String, val doc: Map<String, Any?>)
        val rows = ArrayList<Row>()

        // plan：官方的账号信息里看得出来的套餐，空的看不出来；mark：早先标过的套餐、来源；ago：几天前最后一次用；days：用了几天
        fun add(
            list: String, id: String, name: String, plan: String, mark: Pair<String, String>, node: String, ago: Double, days: Double?, cents: Int, reqs: Int,
            more: Map<String, Any?> = emptyMap(),
        ) {
            val said = if (list == "active") "" else cemeteryMarks["$id|plan"] ?: mark.first
            val mine = said.ifEmpty { plan }
            val source = cemeteryMarks["$id|source"] ?: mark.second
            val d = linkedMapOf<String, Any?>(
                "id" to id, "name" to name, "plan" to if (mine.isEmpty()) "" else Texts.cemeteryGroupName(HostCemetery.Axis.Plan, mine),
                "plan_tier" to tiers[mine].orEmpty(), "plan_group" to mine.ifEmpty { HostCemetery.unmarked }, "node" to node, "cents" to cents, "reqs" to reqs,
            )
            if (said.isNotEmpty()) d["plan_marked"] = true
            if (source.isNotEmpty()) d["source"] = source
            if (name == "老主力") d["team"] = cemeteryMarks["$id|team"]?.ifEmpty { null } ?: HostCemetery.TeamPick.Unknown.raw
            if (days != null) {
                d["born"] = roundAway(now - (ago + days + (if (list == "active") 0.1 else 0.0)) * day)
                if (days < 2) d["early"] = true
            }
            if (list != "active") {
                d["end"] = roundAway(now - ago * day)
                d["life"] = days?.let { (it * day).toInt() }
            }
            rows += Row(list, days, mine, source, d + more)
        }

        // 已移出或删除的；补标记过的在「已封号」里
        fun gone(
            id: String, name: String, plan: String, mark: Pair<String, String>, node: String, ago: Double, days: Double?, cents: Int, reqs: Int,
            status: String, reason: String,
        ) {
            if (id in riskBanned) {
                add("tombs", id, name, plan, mark, node, ago, days, cents, reqs, mapOf("status" to "banned", "tomb_id" to id, "reason" to here))
            } else {
                add("retired", id, name, plan, mark, node, ago, days, cents, reqs, mapOf("status" to status, "reason" to reason))
            }
        }

        fun mine(n: Int, plan: String, node: String, days: Double, cents: Int, reqs: Int) {
            val id = DemoAccounts.id(n)
            val name = accounts.firstOrNull { it["id"] == id }?.get("name") as? String ?: return
            val banned = if (id in riskBanned) mapOf("status" to "banned", "tomb_id" to id, "protected" to true, "reason" to here) else emptyMap()
            add(if (id in riskBanned) "tombs" else "active", id, name, plan, "" to "own", node, 0.0, days, cents, reqs, banned)
        }
        mine(1, "ultra", "US-B", 41.0, 138536, 6304)
        mine(3, "pro", "US-A", 21.0, 15750, 412)

        fun stone(id: String, name: String, plan: String, mark: Pair<String, String>, ago: Double, days: Double, cents: Int, reqs: Int, node: String, reason: String) {
            if (id in riskUnbannedTombs) {
                gone(id, name, plan, mark, "", ago, days, cents, reqs, "removed", "已从账号列表删除")
            } else {
                val held = if (ago < 30) mapOf("protected" to true) else emptyMap()
                add("tombs", id, name, plan, mark, node, ago, days, cents, reqs, mapOf("status" to "banned", "tomb_id" to id, "reason" to reason) + held)
            }
        }
        stone("c0ffee1234567890", "旧测试号", "", "max" to "bought", 5.0, 1.0, 64280, 3120, "US-Burn", "官方返回 OAuthAccountOnHoldError（账号被冻结）")
        stone("aa10bb20cc30dd40", "小号", "", "max" to "bought", 31.0, 5.0, 21450, 1020, "US-C", here)
        stone("aa11bb21cc31dd41", "小号 2", "", "pro" to "bought", 37.0, 3.0, 3890, 260, "US-C", here)
        stone("2233445566778899", "老主力", "ultra", "" to "own", 40.0, 25.0, 328030, 15820, "US-A", here)
        stone("aa12bb22cc32dd42", "写作号", "max", "" to "own", 43.0, 12.0, 48620, 2310, "US-A", here)
        add("tombs", "aa13bb23cc33dd43", "w***", "", "" to "", "", 48.0, null, 0, 0, mapOf("status" to "banned", "reason" to "在「macbook-air」上标记"))
        gone("1122334455667788", "示例 Team-2", "pro", "" to "", "US-C", 4.0, 10.0, 1850, 94, "parked", "Team「示例 Team」不再分配，已移出账号列表")

        // 几个账号合起来的统计：全部的、每一组的都是这几样
        fun stats(rows: List<Row>): Map<String, Any?> {
            val tombs = rows.filter { it.list == "tombs" }
            val seen = rows.mapNotNull { it.days }
            val lives = tombs.mapNotNull { it.days }.sorted()
            val n = lives.size
            fun pct(x: Double): Double = roundAway(x * 1000) / 10
            // 存活率：每次有账号被封掉一级
            var left = 1.0
            val curve = lives.distinct().map { at ->
                val risk = seen.count { it >= at }
                left *= (risk - lives.count { it == at }).toDouble() / risk
                at to left
            }
            // 用满几天还没被封的占百分之几；没有用到过那么久、又没有全部被封的说不准
            fun alive(days: Double): Double? =
                if (seen.none { it >= days } && (n == 0 || n != seen.size)) null else pct(curve.lastOrNull { it.first <= days }?.second ?: 1.0)
            fun sum(k: String) = tombs.sumOf { it.doc[k] as? Int ?: 0 }
            fun secs(d: Double?): Int? = d?.let { (it * day).toInt() }
            val early = lives.count { it < 2 }
            val spent = tombs.count { (it.doc["reqs"] as? Int ?: 0) > 0 }
            return mapOf(
                "total" to rows.size, "active_n" to rows.count { it.list == "active" }, "banned_n" to tombs.size,
                "retired_n" to rows.count { it.list == "retired" }, "unknown_n" to tombs.size - n,
                "early_n" to early, "early_pct" to if (n == 0) null else pct(early.toDouble() / n),
                "s48h" to alive(2.0), "s7d" to alive(7.0), "s14d" to alive(14.0), "s30d" to alive(30.0),
                "curve" to curve.map { (days, left) -> listOf((days * day).toInt(), pct(left)) },
                "median" to secs(if (n == 0) null else (lives[(n - 1) / 2] + lives[n / 2]) / 2),
                "shortest" to secs(lives.firstOrNull()), "longest" to secs(lives.lastOrNull()),
                "cents" to sum("cents"), "avg_cents" to if (spent == 0) null else sum("cents") / spent, "reqs" to sum("reqs"),
            )
        }

        // 分组：头几个（keep）一直有，别的有账号才有
        fun split(axis: HostCemetery.Axis, ids: List<String>, keep: Int): List<Map<String, Any?>> =
            ids.mapIndexedNotNull { i, id ->
                val mine = rows.filter { (if (axis == HostCemetery.Axis.Plan) it.plan else it.source) == (if (id == HostCemetery.unmarked) "" else id) }
                if (i < keep || mine.isNotEmpty()) stats(mine) + mapOf("id" to id, "label" to Texts.cemeteryGroupName(axis, id)) else null
            }

        fun list(k: String) = rows.filter { it.list == k }.map { it.doc }.sortedByDescending { it["end"] as? Double ?: 0.0 }
        val spans = listOf(
            Triple("under_48h", "48 小时内", 0.0..<2.0), Triple("d2_7", "2～7 天", 2.0..<7.0), Triple("d7_14", "7～14 天", 7.0..<14.0),
            Triple("d14_30", "14～30 天", 14.0..<30.0), Triple("over_30d", "30 天以上", 30.0..<9999.0),
        )
        return stats(rows) + mapOf(
            "buckets" to spans.map { (id, label, span) ->
                fun within(k: String) = rows.count { r -> r.list == k && r.days?.let { it in span } == true }
                mapOf("id" to id, "label" to label, "banned" to within("tombs"), "active" to within("active"))
            },
            "plans" to split(HostCemetery.Axis.Plan, listOf("pro", "max", "ultra", HostCemetery.unmarked), 3),
            "sources" to split(HostCemetery.Axis.Source, listOf("own", "bought", HostCemetery.unmarked), 2),
            "active" to list("active"), "tombs" to list("tombs"), "retired" to list("retired"),
        )
    }

    /**
     * 那台电脑上示例 Team 的代理中转（宿主的 relay，status.rs 的 relay_of）：工作室的 Mac mini 在家走路由器（经 SG-CF，5 个测出来的优选 IP；US-D 书房组
     * 也要经中转连，现在经书房组的），MacBook Air 走内置代理（网络直连）；演示里换过、测过速、自己填过的照改过的
     */
    fun relayDoc(pid: String, now: Double): List<Map<String, Any?>> {
        val router = pid.startsWith("a1")
        val w = if (router) "router" else "local"
        val key = pid + "|" + w
        val hops = relayHops.map { h ->
            val one = linkedMapOf<String, Any?>("id" to h.id, "name" to h.name)
            if (h.cf) {
                one["cf"] = true
                val ips = relayIPs[key + "|" + h.id] ?: if (router) DemoRelayIPs(5, now - 3 * 86400 - 3600, true) else DemoRelayIPs(0, null, false)
                if (ips.count > 0) {
                    one["ips"] = ips.count
                    one["at"] = ips.at?.let { roundAway(it) }
                    one["test"] = ips.tested
                }
            }
            one
        }
        val mine = key in relayPrefer
        val doc = linkedMapOf<String, Any?>(
            "w" to w, "use" to (relayUse[key] ?: if (router) "9e6c92" else "direct"), "relays" to hops,
            "nodes" to (if (router) listOf("US-A", "US-B", "US-C") else listOf("US-A", "US-B")), "count" to (if (!router) 2 else if (mine) 5 else 4),
        )
        if (router && !mine) doc += mapOf("away" to listOf("US-D"), "away_count" to 1, "away_by" to "书房组")
        if (pid in relayWait) doc["wait"] = true
        return listOf(doc)
    }

    /** 那台电脑上模型检测的阈值（宿主的 fp_threshold，同 cca 的 config.fingerprint_threshold），演示里改过的照改过的 */
    fun thresholdDoc(pid: String): Map<String, Any?> =
        mapOf(
            "default" to 60, "min" to 1, "max" to 99, "choices" to (30..95 step 5).toList(),
            "tools" to AccountShelf.knownTools.associateWith { fpThreshold[pid + "|" + it] ?: 60 },
        )

    /** 评哪种工具的会话（reviewed）的评审用 tool 的账号时用的模型等 */
    fun reviewerUsed(pid: String, reviewed: String, tool: String): ReviewerKnobs = reviewerKnobs[pid + "|" + reviewed + "|" + tool] ?: reviewerUsual(tool)

    /** 那台电脑上评哪种工具的会话（reviewed）请哪个账号、用什么模型、能换成哪些（宿主的 reviewer、reviewers 里的一份，status.rs 的 reviewer_of） */
    fun reviewerDoc(pid: String, reviewed: String, accounts: List<Map<String, Any?>>): Map<String, Any?> {
        val id = reviewer[pid + "|" + reviewed] ?: return mapOf("on" to false)
        val tool = accounts.firstOrNull { it["id"] == id }?.get("tool") as? String ?: return mapOf("on" to false)
        fun doc(k: ReviewerKnobs): Map<String, Any?> = mapOf("model" to k.model, "effort" to k.effort, "fast" to k.fast)
        val models = when (tool) {
            "agy" -> listOf("gemini-4-neon", "gemini-4-hydrogen", "gemini-4-carbon", "gemini-4-argon")
            "claude" -> listOf("fable", "opus", "sonnet", "haiku")
            else -> listOf("gpt-6.3-astra", "gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6.1-sol")
        }
        return doc(reviewerUsed(pid, reviewed, tool)) + mapOf(
            "on" to true, "tool" to tool, "id" to id, "default" to doc(reviewerUsual(tool)),
            "choices" to mapOf("models" to models, "efforts" to listOf("low", "medium", "high", "xhigh", "max"), "fast" to (tool != "agy")),
        )
    }

    /** 那台电脑上官方账号的会话限制（宿主的 session_limits，同 cca 的 config.session_limits），演示里改过的照改过的 */
    fun limitsDoc(pid: String): Map<String, Any?> {
        val doc = LinkedHashMap<String, Any?>()
        // 两组一样的五项（Claude 的名字前面带 claude_）：限制的是什么、最大的、能选的、窗口
        fun knob(what: String, max: Int, choices: List<Int>, window: Int?) {
            for ((k, d) in limitDefaults.filterKeys { HostSessionLimits.what(it) == what }) {
                val one = linkedMapOf<String, Any?>("value" to (sessionLimits[pid + "|" + k] ?: d), "default" to d, "max" to max, "choices" to choices)
                if (window != null) one["window"] = window
                doc[k] = one
            }
        }
        knob("max", 99, listOf(0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30, 50), null)
        knob("gap", 60, listOf(0, 1, 2, 3, 5, 10, 15, 30), null)
        knob("acct", 99, listOf(0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20), 60)
        knob("burst", 99, listOf(0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20), 10)
        knob("global", 999, listOf(0, 2, 3, 4, 6, 8, 10, 12, 15, 20, 30, 50, 100), 60)
        return doc
    }

    /** 那台电脑上 Codex 的自动审查按哪个模型折算（宿主的 cost_review；能选的照 cca 的价格表），演示里换过的照换过的 */
    fun reviewDoc(pid: String): Map<String, Any?> {
        val ids = listOf(
            "gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-sol", "gpt-6-astra", "gpt-6.1-terra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-sol",
            "gpt-5.6-terra", "gpt-5.6-luna", "gpt-5.3-codex",
        )
        val names = listOf(
            "GPT-6.2 Astra", "GPT-6.2 Sol", "GPT-6.1 Sol", "GPT-6 Astra", "GPT-6.1 Terra", "GPT-6 Sol", "GPT-6 Luna", "GPT-5.6 Sol",
            "GPT-5.6 Terra", "GPT-5.6 Luna", "GPT-5.3 Codex",
        )
        return mapOf(
            "model" to "codex-auto-review", "as" to (costReview[pid] ?: "gpt-6-luna"), "default" to "gpt-6-luna",
            "choices" to ids.zip(names).map { (i, n) -> mapOf("id" to i, "name" to n) },
        )
    }

    fun apply(accounts: List<Map<String, Any?>>, pid: String, machine: String, now: Double): List<Map<String, Any?>> {
        // 这台电脑上请检测的账号照请的先后排队：一个检测完、隔一会儿才开始下一个（账号的编号 → 开始、检测完的时候）
        val slots = HashMap<String, Pair<Double, Double>>()
        var free = Double.NEGATIVE_INFINITY
        val asks = accounts.mapNotNull { a -> (a["id"] as? String)?.let { i -> fingerprint[i]?.let { i to it } } }.sortedBy { it.second }
        for ((id, asked) in asks) {
            val start = maxOf(asked, free)
            slots[id] = start to start + fpTakes
            free = start + fpTakes + fpPause
        }
        var out = accounts.map { a0 ->
            val a = LinkedHashMap(a0)
            val id = a["id"] as? String ?: ""
            val tool = a["tool"] as? String ?: "claude"
            names[id]?.let { a["name"] = it }
            if (a["tz"] != null) exitTz[id]?.let { on ->
                a["tz"] = on
                if (on) a.remove("tz_diff")
            }
            if (dropped[id] != null) a.remove("dropped")
            browserConfigs[id]?.let { team ->
                val b = a["browser"] as? Map<*, *>
                if (b != null) a["browser"] = DemoAccounts.switched(b.entries.associate { it.key as String to it.value }, team)
            }
            browserPicks[id]?.let { (mac, system) -> jsonObject(a["browser"])?.let { a["browser"] = DemoAccounts.picked(it, mac, system) } }
            browserKernels[id]?.let { on -> jsonObject(a["browser"])?.let { a["browser"] = DemoAccounts.followed(it, on) } }
            browserSyncs[id]?.let { on -> jsonObject(a["browser"])?.let { if (it["sync"] != null) a["browser"] = it + ("sync" to mapOf("on" to on)) } }
            browserClouds[id]?.let { at -> jsonObject(a["browser"])?.let { a["browser"] = it + ("cloud" to roundAway(at)) } }
            val more = browserBackups[id]
            val b0 = a["browser"] as? Map<*, *>
            if (more != null && b0 != null) {
                // 新备份的几份和原来的合起来，最新的在前，留最新的 keep 份（和 cca 一样手动的、自动的一起算）
                val b = LinkedHashMap<String, Any?>(b0.entries.associate { it.key as String to it.value })
                val all = more.map { DemoAccounts.browserBackup(it) } + (b["backups"] as? List<*>).orEmpty().mapNotNull { x ->
                    (x as? Map<*, *>)?.entries?.associate { it.key as String to it.value }
                }
                b["backups"] = all.sortedByDescending { (it["at"] as? Number)?.toDouble() ?: 0.0 }.take((b["keep"] as? Number)?.toInt() ?: 5)
                a["browser"] = b
            }
            val slot = slots[id]
            val asked = fingerprint[id]
            if (slot != null && now >= slot.second) {
                val series = when (tool) {
                    "codex" -> listOf("astra" to "Astra", "sol" to "Sol")
                    "agy" -> listOf("carbon" to "Carbon", "neon" to "Neon")
                    else -> listOf("fable" to "Fable", "opus" to "Opus")
                }
                a["fp"] = DemoAccounts.fp(
                    series.map { DemoAccounts.DemoFp(it.first, it.second, "ok", it.second, 0.97) }, at = slot.second, by = machine, next = slot.second + 7200,
                )
            } else if (slot != null && asked != null) {
                // 还没轮到的在排队（since 是请的时候），轮到了的正在检测（since 是开始的时候）
                a["fpb"] = if (now < slot.first) {
                    mapOf("by" to machine, "since" to roundAway(asked), "here" to true, "queued" to true)
                } else {
                    mapOf("by" to machine, "since" to roundAway(slot.first), "here" to true)
                }
            }
            (a["fp"] as? Map<*, *>)?.let { fp -> a["fp"] = rejudge(fp.entries.associate { it.key as String to it.value }, fpThreshold[pid + "|" + tool] ?: 60) }
            // 和现在的别名一样的那个 Team 给的：「现在用的就是它」（电脑上照账号表算的）
            (a["team_aliases"] as? List<*>)?.let { ts ->
                val name = a["name"] as? String
                a["team_aliases"] = ts.map { t -> (t as Map<*, *>).entries.associate { it.key as String to it.value } + ("same" to (t["alias"] == name)) }
            }
            val at = resets[id]
            val u0 = a["usage"] as? Map<*, *>
            if (at != null && u0 != null) {
                val u = LinkedHashMap<String, Any?>(u0.entries.associate { it.key as String to it.value })
                for (k in listOf("five_hour", "seven_day")) {
                    (u[k] as? Map<*, *>)?.let { w -> u[k] = w.entries.associate { it.key as String to it.value } + ("utilization" to 0) }
                }
                (u["reset_credits"] as? Map<*, *>)?.let { rc ->
                    val left = maxOf(((rc["availableCount"] as? Number)?.toInt() ?: 1) - 1, 0)
                    u["reset_credits"] = rc.entries.associate { it.key as String to it.value } + ("availableCount" to left)
                }
                u["fetched_epoch"] = at
                a["usage"] = u
            }
            // 关了提醒的只剩次数（电脑上的 cca 也不放停到什么时候）
            if (!safeguardWarns(pid)) jsonObject(a["sg"])?.let { a["sg"] = it - listOf("until", "mins") }
            if (a["kind"] == "oauth") {
                if (id in riskBanned) {
                    a["risk"] = mapOf(
                        "score" to 100, "level" to "high", "banned" to true, "hard" to true, "glance" to "已封号",
                        "factors" to listOf(
                            mapOf(
                                "code" to "banned_tombstone", "cat" to "ban", "pts" to 100, "hard" to true,
                                "title" to "已标记为封号（记录保留 30 天）",
                                "advice" to "其他账号不要再用它的出口和项目；已经解封就撤销标记",
                            ),
                        ),
                    )
                } else if (!riskWatched(pid, a["tool"] as? String ?: "")) {
                    a["risk"] = null
                } else if (id == DemoAccounts.id(1)) {
                    a["risk"] = mapOf(
                        "score" to 18, "level" to "low", "max_link" to 24, "glance" to "",
                        "factors" to listOf(
                            mapOf(
                                "code" to "downgraded_opus", "cat" to "feedback", "pts" to 18,
                                "title" to "模型检测有异常（Opus 疑似降智 22%）",
                                "advice" to "换一个更干净的节点，少用一阵再检测",
                            ),
                        ),
                        "linked" to listOf(
                            mapOf("name" to (names[DemoAccounts.id(3)] ?: "备用"), "pct" to 24, "high" to false, "summary" to "共用 2 个自定义 MCP / 插件 / 技能"),
                        ),
                    )
                } else if (a["risk"] == null) {
                    a["risk"] = mapOf("score" to 0, "level" to "low", "glance" to "")
                }
            }
            a as Map<String, Any?>
        }.filter { dropped[it["id"] as? String ?: ""] != true }
        // 排过的工具：照排好的先后，没排到的接在后面（和 cca reorder 一样）
        for ((key, ids) in order) {
            if (!key.startsWith("$pid|")) continue
            val tool = key.drop(pid.length + 1)
            val mine = out.filter { it["tool"] == tool }
            val sorted = ids.mapNotNull { i -> mine.firstOrNull { it["id"] == i } } + mine.filter { (it["id"] as? String ?: "") !in ids }
            val it = sorted.iterator()
            out = out.map { a -> if (a["tool"] == tool && it.hasNext()) it.next() else a }
        }
        return out
    }

    companion object {
        /** 一个账号检测要多久、检测完到下一个开始隔多久（秒：演示里缩短了） */
        const val fpTakes = 20.0
        const val fpPause = 5.0

        /** 评审默认用的模型、思考强度、快速模式（和 cca 的 review.rs 一样） */
        fun reviewerUsual(tool: String): ReviewerKnobs =
            when (tool) {
                "agy" -> ReviewerKnobs("gemini-4-neon", "xhigh")
                "claude" -> ReviewerKnobs("opus", "xhigh")
                else -> ReviewerKnobs("gpt-6.3-astra", "xhigh", fast = true)
            }

        /** 会话限制每一项默认的（和 cca 的 session/limit.rs 的 KNOBS 一样） */
        val limitDefaults = mapOf(
            "claude_max" to 5, "claude_gap" to 5, "claude_acct" to 2, "claude_burst" to 2, "claude_global" to 6,
            "max" to 10, "gap" to 3, "acct" to 3, "burst" to 4, "global" to 12,
        )

        /** 示例 Team 定的两个中转（代号是演示的） */
        val relayHops = listOf(DemoRelayHop("2890d7", "HK-A", false), DemoRelayHop("9e6c92", "SG-CF", true))

        /** 照阈值重新下结论（和真的 cca 一样：改了阈值已有的结果也照新的说）：比例到了阈值的正常，不到的疑似降智 */
        fun rejudge(fp: Map<String, Any?>, threshold: Int): Map<String, Any?> {
            val out = LinkedHashMap(fp)
            out["models"] = (fp["models"] as? List<*>).orEmpty().map { x ->
                val m0 = (x as? Map<*, *>)?.entries?.associate { it.key as String to it.value } ?: return@map x
                val share = m0["share"] as? Double
                val v = m0["verdict"] as? String
                if (share == null || v == null || v !in setOf("ok", "downgraded")) return@map m0
                val m = LinkedHashMap(m0)
                m["threshold"] = threshold
                val now = if (roundAway(share * 100).toInt() >= threshold) "ok" else "downgraded"
                if (now == v) return@map m
                m["verdict"] = now
                if (now == "ok") {
                    // 正常了：最像的就是要的模型
                    m["like"] = m["label"]
                    m["confidence"] = share
                } else {
                    // 不正常了：演示里不编别的模型像什么
                    m.remove("like")
                    m.remove("confidence")
                }
                m.remove("top")
                m
            }
            return out
        }
    }
}
