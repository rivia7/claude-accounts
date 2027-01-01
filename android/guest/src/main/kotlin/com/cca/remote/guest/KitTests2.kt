// 协议核心的对照测试的后一半：ios/Tests/KitTests/main.swift 里推送的通知、账号的状态、额度的通知、账号的 tz、按键那几段，一项对一项。
// KitTests.kt 的 kitTests 照 Swift 里的先后调这几个（v 是 kit::spec 出的输入）
package com.cca.remote.guest

import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountDropped
import com.cca.remote.kit.Frame
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.HostResume
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Review
import com.cca.remote.kit.ReviewDecision
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.dirInfo
import com.cca.remote.kit.reviewerBlocks
import com.cca.remote.kit.scalarCount
import com.cca.remote.kit.AccountExitDiff
import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountFingerprintBusy
import com.cca.remote.kit.AccountNet
import com.cca.remote.kit.AccountSafeguard
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.AccountTeamAlias
import com.cca.remote.kit.ActualModels
import com.cca.remote.kit.CostHitBase
import com.cca.remote.kit.CostModelRange
import com.cca.remote.kit.CostTokens
import com.cca.remote.kit.HostBrowserPlan
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostCost
import com.cca.remote.kit.HostFpThreshold
import com.cca.remote.kit.HostMacs
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostReview
import com.cca.remote.kit.HostReviewRound
import com.cca.remote.kit.HostReviewTalk
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostReviewerKnobs
import com.cca.remote.kit.HostSafeguard
import com.cca.remote.kit.HostSessionLimits
import com.cca.remote.kit.HostRemovedShare
import com.cca.remote.kit.HostSession
import com.cca.remote.kit.HostSessionModel
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostTeam
import com.cca.remote.kit.KeyEncoder
import com.cca.remote.kit.KeyMode
import com.cca.remote.kit.NoteCard
import com.cca.remote.kit.NoteKey
import com.cca.remote.kit.NoteSound
import com.cca.remote.kit.QuotaSlot
import com.cca.remote.kit.ReviewResult
import com.cca.remote.kit.ReviewerKnobs
import com.cca.remote.kit.SafeguardCounts
import com.cca.remote.kit.SessionReviewed
import com.cca.remote.kit.Shortcut
import com.cca.remote.kit.Shortcuts
import com.cca.remote.kit.TermKey
import com.cca.remote.kit.Texts0
import com.cca.remote.kit.UsageNote
import com.cca.remote.kit.UsageWindow
import com.cca.remote.kit.hmac
import com.cca.remote.kit.jsonArray
import com.cca.remote.kit.jsonInt
import com.cca.remote.kit.jsonNumber
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.jsonStrings
import com.cca.remote.kit.openPushed
import com.cca.remote.kit.plainLine
import com.cca.remote.kit.statusKeys
import com.cca.remote.kit.statusOpen
import com.cca.remote.kit.utf8
import java.time.ZoneOffset

/** 推送的通知：kit::spec 封的（和辅助程序的 note_seal 一样），这边拿通知密钥解（像通知扩展那样每一把都试）；弹出来的字、提示音 */
internal fun pushChecks(v: Map<String, Any?>) {
    val nt = jsonObject(v["note"])
    if (nt != null) {
        val p = hx(nt["p"])
        val pid = nt["pid"] as? String ?: ""
        val box = "box\u202e"
        val key = NoteKey(pid = pid, p = p, name = box)
        check(key.raw.contentEquals(hx(nt["key"])), "通知密钥：HMAC(P, cca-remote/v1/note)")
        val stranger = NoteKey(pid = nt["other_pid"] as? String ?: "", p = hx(nt["other_p"]), name = "别的")
        val w = jsonObject(nt["want"]) ?: emptyMap()
        val n = openPushed(mapOf("aps" to mapOf("mutable-content" to 1L), "n" to nt["blob"]), listOf(stranger, key))
        check(
            n?.pid == pid && n?.machine == box && n?.id == w["id"] as? String && n?.sid == w["sid"] as? String &&
                n?.at == jsonNumber(w["at"]) && n?.title == w["title"] as? String && n?.subtitle == w["subtitle"] as? String &&
                n?.body == w["body"] as? String,
            "解开推送的通知：${n}",
        )
        val card = n?.let { NoteCard.of(it) }
        val what = w["subtitle"] as? String ?: ""
        check(
            card == NoteCard.of(w["title"] as? String ?: "", w["body"] as? String ?: "", "box", what) && card?.subtitle == "来自「box」 · " + what,
            "弹出来的字：${card}",
        )
        check(openPushed(mapOf("n" to nt["blob"]), listOf(stranger)) == null, "别的配对的密钥解不开")
        check(
            openPushed(mapOf("n" to nt["blob"]), listOf(NoteKey(pid = nt["other_pid"] as? String ?: "", raw = key.raw, name = ""))) == null,
            "配对编号不对解不开",
        )
        for (bad in listOf("forged", "no_id", "bad_id", "bad_sid", "empty", "v2", "dir")) {
            check(openPushed(mapOf("n" to nt[bad]), listOf(key)) == null, "不认：${bad}")
        }
        check(
            openPushed(mapOf("aps" to emptyMap<String, Any?>()), listOf(key)) == null && openPushed(mapOf("n" to "x"), listOf(key)) == null,
            "推送里没有封好的那一份",
        )
    }
    check(NoteCard.of("", "", "m", "w") == null, "弹出来的字：标题、正文都是空的不弹")
    check(
        NoteCard.of("", "改好了", "", "")?.title == "远程会话" && NoteCard.of("", "改好了", "", "")?.subtitle == "来自「另一台机器」",
        "弹出来的字：没写标题、不知道哪台机器",
    )
    check(
        NoteCard.of("Claude Code 做完了", "", "", "")?.sound == NoteSound.Done && NoteCard.of("Codex 在等你", "改好了", "", "")?.sound == NoteSound.Ask &&
            NoteCard.of("", "改好了", "", "")?.sound == NoteSound.Ask && NoteCard.of("做完了", "", "", "", NoteSound.Ask)?.sound == NoteSound.Ask &&
            NoteSound.Done.file == "done.caf",
        "提示音：标题以「做完了」结尾的响 done，别的响 ask",
    )
    check(plainLine("a\u001bb\u2028c\u202ed  ", 4) == "ab c", "plainLine：控制字符、看不见的排版字符去掉，截短")
}

/**
 * 账号的状态：kit::spec 封的（和辅助程序的 status_seal 一样），这边解开、读成模型；额度用完的规则和辅助程序 status.rs 的 exhausted 一样。
 * 还有在用什么、折合金额、出口检测、那台电脑那几样、会话用量、Team、放不下时不带的
 */
internal fun statusChecks(v: Map<String, Any?>) {
    val st = jsonObject(v["status"]) ?: return
    val p = hx(st["p"])
    val pid = st["pid"] as? String ?: ""
    val now = jsonNumber(st["now"]) ?: 0.0
    val w = jsonObject(st["want"]) ?: emptyMap()
    check(hmac(p, utf8("cca-remote/v1/status")).contentEquals(hx(st["key"])), "账号的状态的密钥：HMAC(P, cca-remote/v1/status)")
    val s = statusOpen(statusKeys(p), pid, st["blob"], 12.0, now)
    check(
        s?.machine == w["machine"] as? String && s?.more == jsonInt(w["more"]) && s?.at == jsonNumber(w["at"]) && s?.off == false &&
            s?.age == 12.0 && s?.putAt == now - 12,
        "账号的状态：${s?.machine} ${s?.more}",
    )
    check(s?.accounts?.map { it.name } == jsonStrings(w["names"]), "账号（编号不对的不要）：${s?.accounts?.map { it.name }}")
    val used = jsonObject(w["exhausted"]) ?: emptyMap()
    for (a in s?.accounts ?: emptyList()) {
        val got = a.exhausted(now)
        val want = (jsonArray(used[a.id]) ?: emptyList()).map { jsonArray(it) ?: emptyList() }
        check(
            got.size == want.size &&
                got.zip(want).all { (g, x) -> g.slot.raw == x.getOrNull(0) as? String && g.resetsEpoch == jsonNumber(x.getOrNull(1)) },
            "额度用完：${a.name} ${got}",
        )
    }
    check(s?.accounts?.filter { it.nearLimit(now) }?.map { it.name } == jsonStrings(w["near"]), "快用完了（数据旧的不算）")
    val a0 = s?.accounts?.firstOrNull()
    val f = jsonObject(w["first"])
    if (a0 != null && f != null) {
        check(
            a0.aid == f["aid"] as? String && a0.color == f["color"] as? String && a0.badge == f["badge"] as? String && a0.plan == f["plan"] as? String &&
                a0.tier == f["tier"] as? String && a0.busy && a0.kind == "oauth" && a0.tool == "claude",
            "第一个账号：${a0}",
        )
        val u = a0.usage
        check(
            u?.fiveHour == UsageWindow(utilization = 100.0, resetsEpoch = jsonNumber(f["five_resets"]), reset = false) && u?.sevenDay?.utilization == 41.0 &&
                u?.modelScoped?.firstOrNull()?.name == "Fable" && u?.modelScoped?.firstOrNull()?.allowancePercentOfWeekly == 50.0 && u?.source == "live",
            "第一个账号的用量：${u}",
        )
        val wk = a0.weeks
        check(
            wk?.weeks?.size == 2 && wk?.weeks?.lastOrNull()?.current == true && wk?.weeks?.firstOrNull()?.usedPercent == 63.0 &&
                wk?.summary?.averagePercent == 63L && wk?.summary?.weeks == 1L,
            "每周用量按时间排好：${wk}",
        )
    }
    val gem = s?.accounts?.firstOrNull { it.tool == "agy" }
    check(
        gem?.usage?.quotaGroups?.map { it.displayName } == jsonStrings(w["groups"]) && gem?.usage?.hasQuota == true &&
            gem?.usage?.quotaMost(QuotaSlot.FiveHour, now)?.group == "Gemini 模型",
        "Antigravity 的几组：${gem?.usage?.quotaGroups?.map { it.displayName }}",
    )
    val gw = gem?.weeksGroups
    check(
        gw?.map { it.displayName } == jsonStrings(w["group_weeks"]) && gw?.map { it.id } == listOf("gemini-weekly", "3p-weekly") &&
            gw?.firstOrNull()?.weeks?.weeks?.firstOrNull()?.usedPercent == 52.0 && gw?.firstOrNull()?.weeks?.weeks?.firstOrNull()?.current == true &&
            gw?.lastOrNull()?.weeks?.weeks?.isEmpty() == true && s?.accounts?.firstOrNull()?.weeksGroups == null,
        "Antigravity 每组的每周用量（没有 id 的不要，别的工具没有）：${gw}",
    )
    // 在用什么、折合金额（status.rs 的 row_of、cost_of）：按周、按天的起止照最后一项结束的时间和各项的小时数首尾相接推出来
    val wc = jsonObject(w["cost"]) ?: emptyMap()
    val we = jsonNumber(wc["week_end"]) ?: 0.0
    val de = jsonNumber(wc["day_end"]) ?: 0.0
    val first = s?.accounts?.firstOrNull()
    check(first?.appOpen == true && first?.cliSessions == 2L && first?.cliSince == jsonNumber(wc["cli_since"]), "在用什么：${first}")
    check(
        first?.usdCents == 342L && first?.usdSessions == 1L && s?.costLine == true,
        "本次金额（分）、两个会话里一个记下了，状态栏金额的开关：${first?.usdCents} ${s?.costLine}",
    )
    // 触发 SafeGuard 的次数（Safeguard.kt；status.rs 的 guard_of、host_of 的 safeguard）
    val sg = first?.safeguard
    val hg = s?.safeguard
    val past = s?.accounts?.firstOrNull { it.name == "carol" }?.safeguard
    val hits = sg?.counts ?: SafeguardCounts()
    check(
        hits == SafeguardCounts(today = 2, week = 3, month = 5, total = 12) && sg?.lastEpoch == now - 300 && sg?.minutes == 30 && sg?.nextMinutes == 60 &&
            sg?.kinds == listOf(AccountSafeguard.Kind("cyber", "网络安全", 9), AccountSafeguard.Kind("zz_new", "zz_new", 2), AccountSafeguard.Kind("", "没写类别", 1)) &&
            sg?.pausedUntil(now) == now + 1500 && sg?.pausedUntil(now + 1500) == null &&
            past?.counts == SafeguardCounts(total = 4) && past?.kinds?.isEmpty() == true && past?.lastEpoch == null && past?.pausedUntil(now) == null &&
            s?.accounts?.firstOrNull { it.name == "bob" }?.safeguard == null && s?.accounts?.firstOrNull { it.name == "dave" }?.safeguard == null,
        "触发 SafeGuard 的次数（一共 0 次、没给的没有；负数照 0；不认得的类别没有说法时用编号，不是一类几次的不要；建议停的时候过了就没有）：${sg}",
    )
    check(
        hg?.on == true && hg?.warn == false && hg?.sinceEpoch == now - 2592000 && hg?.unattributed == 2 &&
            hg?.counts(hits, now) == hits && hg?.counts(hits, now + 3600) == SafeguardCounts(week = 3, month = 5, total = 12) &&
            hg?.counts(hits, now + 172800) == SafeguardCounts(month = 5, total = 12) &&
            HostSafeguard.fromJson(mapOf("warn" to true)) == null && HostSafeguard.fromJson("x") == null && HostSafeguard.fromJson(null) == null &&
            HostSafeguard.fromJson(mapOf("on" to false)) == HostSafeguard(on = false),
        "触发 SafeGuard 的次数：今天、这一周过了的是 0，没说这个月到什么时候的照原样；没说数着没有的、旧版的宿主没有：${hg}",
    )
    // 实际模型（ActualModels.kt；status.rs 的 act_of、host_of 的 act）：Gemini 账号的那一份，和整机里无法识别账号的那一份
    val act = gem?.actualModels
    val rest = s?.actualModels
    check(
        act?.days == 30 && act?.requests == 1840 && act?.differs == 49 && act?.more == 2 &&
            act?.rows?.map { it.verdict } == listOf("other", "variant", "zz_new", "same") &&
            act?.rows?.map { it.shownVerdict } == listOf("other", "variant", "other", "same") &&
            act?.rows?.firstOrNull() == ActualModels.Row(
                verdict = "other", asked = "Gemini Neon (High)", actual = "gemini-4-carbon", requests = 12, firstEpoch = now - 7200, lastEpoch = now - 3600,
            ) &&
            act?.rows?.getOrNull(1)?.asked == "Gemini Carbon (High)" && act?.rows?.getOrNull(1)?.requests == 37 &&
            act?.rows?.getOrNull(2)?.firstEpoch == null && act?.rows?.getOrNull(2)?.lastEpoch == now &&
            act?.rows?.lastOrNull() == ActualModels.Row(verdict = "same", actual = "gemini-4-neon", requests = 1790) && act?.showsSource == false &&
            first?.actualModels == null,
        "实际模型（结论码不像样的、没有实际模型的、重复的不要；认不出的结论照不一致说；一致的没有选的模型；别的账号没有）：${act}",
    )
    check(
        rest?.requests == 3 && rest?.differs == 3 && rest?.days == 1 && rest?.more == 0 && rest?.rows?.map { it.source } == listOf("app", "cli", "ide") &&
            rest?.showsSource == true &&
            rest?.rows?.map { it.id } == listOf("app|Gemini Carbon (High)|gemini-4-carbon-ultra-b", "cli||gemini-4-neon", "ide||gemini-4-neon") &&
            ActualModels.fromJson(mapOf("n" to 5, "rows" to emptyList<Any?>())) == null && ActualModels.fromJson("x") == null &&
            ActualModels.fromJson(null) == null &&
            ActualModels.fromJson(mapOf("rows" to listOf(listOf("same", "", "", "m", 4)))) ==
            ActualModels(requests = 4, rows = listOf(ActualModels.Row(verdict = "same", actual = "m", requests = 4))),
        "无法识别账号的实际模型（不一致的不比一共的多；没写来源的算命令行；一行都认不出的、旧版的宿主没有；没写一共几次的照各行加起来）：${rest}",
    )
    val rv = s?.costReview
    check(
        rv?.model == "codex-auto-review" && rv?.pricedAs == "gpt-6-astra" && rv?.defaultModel == "gpt-6-luna" &&
            rv?.choices?.map { it.id } == listOf("gpt-6.2-astra", "gpt-6-luna", "gpt-6-astra") && rv?.choices?.firstOrNull()?.name == "GPT-6.2 Astra" &&
            rv?.choices?.getOrNull(1)?.name == "gpt-6-luna" && rv?.let { Texts0.nonEmpty(it.choices.getOrNull(2)?.name) } == "gpt-6-astra",
        "自动审查的等效模型（不像模型名的、重复的不要；没写名字的用模型名；现在按的那个不在能选的里面时补上）：${rv}",
    )
    val ft = s?.fpThreshold
    check(
        ft != null && ft.defaultValue == 60 && ft.choices == listOf(30, 60, 70, 95) && ft.tools == mapOf("claude" to 70) && ft.percent("claude") == 70 &&
            ft.percent("codex") == 60 && ft.options(72) == listOf(30, 60, 70, 72, 95) && ft.options(60) == ft.choices,
        "模型检测的阈值（不在 1～99 的、重复的、不是数的不要，四舍五入；不认得的工具、样子不对的照默认）：${ft}",
    )
    check(
        HostFpThreshold.fromJson(mapOf("default" to 0L, "choices" to "x"))?.defaultValue == 60 &&
            HostFpThreshold.fromJson(mapOf("default" to 0L))?.choices == emptyList<Int>() &&
            HostFpThreshold.fromJson("x") == null && HostFpThreshold.fromJson(null) == null,
        "模型检测的阈值：默认的不像样时照 60；不是对象的不认（旧版的宿主不给：菜单里没有这一项）",
    )
    val sl = s?.sessionLimits
    check(
        sl != null && sl.shown == listOf("claude_max", "max", "gap", "acct") &&
            sl.groups == listOf(
                HostSessionLimits.Group(HostSessionLimits.Who.Claude, listOf("claude_max")),
                HostSessionLimits.Group(HostSessionLimits.Who.Others, listOf("max", "gap", "acct")),
            ) &&
            sl.items["claude_max"] == HostSessionLimits.Item(3, 5, 99, listOf(0, 3, 5)) && sl.items["max"] == HostSessionLimits.Item(5, 10, 99, listOf(0, 5, 10)) &&
            sl.items["gap"] == HostSessionLimits.Item(3, 3, 60, listOf(0, 3)) && sl.items["acct"] == HostSessionLimits.Item(99, 3, 99, listOf(3), 60) &&
            sl.items["acct"]?.options(7) == listOf(3, 7) && sl.items["max"]?.options(5) == listOf(0, 5, 10),
        "会话限制（认得的几项照先后，Claude 的一组在前；现在的、默认的不是整数的整项不要，超出范围的照范围收，不在范围里的、重复的、不是整数的选项不要，不认得的项不要）：${sl}",
    )
    check(
        HostSessionLimits.fromJson("x") == null && HostSessionLimits.fromJson(emptyMap<String, Any?>()) == null &&
            HostSessionLimits.fromJson(mapOf("later" to mapOf("value" to 1L, "default" to 1L))) == null &&
            HostSessionLimits.fromJson(mapOf("max" to mapOf("value" to 5L, "default" to 10L, "max" to 5000L)))?.items?.get("max")?.max == 999 &&
            HostSessionLimits.fromJson(mapOf("max" to mapOf("value" to 5L, "default" to 10L)))?.groups ==
            listOf(HostSessionLimits.Group(HostSessionLimits.Who.All, listOf("max"))) &&
            HostSessionLimits.fromJson(mapOf("claude_gap" to mapOf("value" to 5L, "default" to 5L)))?.groups ==
            listOf(HostSessionLimits.Group(HostSessionLimits.Who.Claude, listOf("claude_gap"))) &&
            listOf("claude_burst", "burst").map { HostSessionLimits.what(it) } == listOf("burst", "burst") &&
            HostSessionLimits.fromJson(mapOf("gap" to mapOf("value" to -2L, "default" to 3L, "max" to 60L, "window" to 0L)))?.items?.get("gap") ==
            HostSessionLimits.Item(0, 3, 60, emptyList()),
        "会话限制：不是对象的、一项都认不出的不认（旧版的宿主不给：菜单里没有这一项）；没有 claude_ 开头的（4.1.18 及以前的 cca）是一组；最大的不超过 999，负数照 0，窗口不是正数的不要",
    )
    check(
        s?.reviewer == HostReviewer.Account("codex", "0011223344556677") && s?.reviewer?.accountID == "0011223344556677",
        "并行评审请哪个账号：${s?.reviewer}",
    )
    check(
        HostReviewer.fromJson(mapOf("on" to false)) == HostReviewer.Off &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "agy", "hidden" to true)) == HostReviewer.Hidden("agy") &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "codex", "gone" to true)) == HostReviewer.Gone("codex") && HostReviewer.Off.accountID == null &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "codex", "id" to "x")) == HostReviewer.Hidden("codex") &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "claude", "id" to "0011223344556677")) == null &&
            HostReviewer.fromJson(mapOf("on" to true)) == null && HostReviewer.fromJson(emptyMap<String, Any?>()) == null &&
            HostReviewer.fromJson("x") == null && HostReviewer.fromJson(null) == null,
        "并行评审：关着、看不到的账号、不在了的账号各说各的，编号不像样的当看不到；说不出是哪种工具的、不是对象的不认（旧版的宿主不给：菜单里没有这一项）",
    )
    // 评审用的模型、思考强度、快速模式（reviewer 里的 choices）：发不了的名字、重复的、不是字符串的不要；旧版的宿主（没有 choices）、看不到的账号没有
    val knobs = s?.reviewerKnobs
    check(
        knobs == HostReviewerKnobs(
            now = ReviewerKnobs("gpt-6.3-astra", "high", true), usual = ReviewerKnobs("gpt-6.3-astra", "xhigh", true),
            models = listOf("gpt-6.3-astra", "gpt-6.2-sol"), efforts = listOf("low", "high", "xhigh"), hasFast = true,
        ),
        "评审用的模型：${knobs}",
    )
    fun reviewer(vararg more: Pair<String, Any?>): HostReviewerKnobs? =
        HostStatus.fromJson(mapOf("v" to 1L, "reviewer" to mapOf("on" to true, "tool" to "codex", "id" to "0011223344556677") + more), 0.0, now)?.reviewerKnobs
    check(
        reviewer() == null && reviewer("hidden" to true, "id" to "x", "choices" to emptyMap<String, Any?>()) == null &&
            reviewer("model" to "my-model", "choices" to mapOf("efforts" to listOf("high"))) ==
            HostReviewerKnobs(ReviewerKnobs("my-model"), ReviewerKnobs(), listOf("my-model"), listOf("high"), false) &&
            reviewer("model" to null, "effort" to null, "choices" to mapOf("models" to emptyList<Any?>(), "efforts" to listOf("high")))?.models == emptyList<String>(),
        "评审用的模型：旧版的宿主、看不到的账号没有；现在用的不在能选的里面时也列上；第三方 API 账号没另外设过的是 null（照账号自己的设置）",
    )
    // 评过的会话（reviews_doc）
    val wantReviews = listOf(
        HostReview(
            account = "a".repeat(16), topic = "改登录", dir = "~/work/app", atEpoch = now - 60, index = 0,
            by = listOf(
                HostReviewTalk.of(
                    tool = "codex", account = "b".repeat(16), model = "gpt-6.3-astra", effort = "xhigh", fast = true, count = 9, found = 2,
                    rounds = listOf(HostReviewRound(now - 900, ReviewResult.Ok), HostReviewRound(now - 60, ReviewResult.Found, confirmed = 2, suspects = 1)),
                ),
                HostReviewTalk.of(
                    tool = "agy", account = null, name = "旧账号", count = 1, found = 1, rounds = listOf(HostReviewRound(now - 3000, ReviewResult.Failed)),
                ),
            ),
            resume = HostResume("7".repeat(16)),
        ),
        HostReview(
            account = null, name = "以前的", topic = null, dir = null, atEpoch = now - 7000, index = 1,
            by = listOf(HostReviewTalk.of(tool = "codex", account = null, model = "m", effort = "high", count = 1, found = 0, rounds = emptyList())),
        ),
    )
    check(s?.reviews == wantReviews && s?.reviewsLeftOut == false, "评过的会话：${s?.reviews}")
    fun noReviews(x: Any?): HostStatus? = HostStatus.fromJson(mapOf("v" to 1L, "reviews" to x), 0.0, now)
    check(
        noReviews(false)?.reviewsLeftOut == true && noReviews(false)?.reviews == emptyList<HostReview>() && noReviews("x")?.reviews == emptyList<HostReview>() &&
            noReviews("x")?.reviewsLeftOut == false && HostStatus.fromJson(mapOf("v" to 1L), 0.0, now)?.reviews == emptyList<HostReview>(),
        "评过的会话：太长没放（false）的说一声；旧版的宿主不给、不是数组的是空的",
    )
    val rl = s?.relays ?: emptyList()
    check(
        rl.map { it.id } == listOf("router", "local") && rl.firstOrNull()?.use == "9e6c92" && rl.firstOrNull()?.current?.name == "SG-CF" &&
            rl.firstOrNull()?.waiting == true &&
            rl.firstOrNull()?.hops == listOf(HostRelay.Hop("2890d7", "HK-A"), HostRelay.Hop("9e6c92", "SG-CF", true, 5, now - 3600, true)) &&
            rl.firstOrNull()?.nodes == listOf("US-A", "US-B") && rl.firstOrNull()?.count == 5 && rl.lastOrNull()?.use == HostRelay.direct &&
            rl.lastOrNull()?.current == null && rl.lastOrNull()?.hops == listOf(HostRelay.Hop("2890d7", "2890d7")) && rl.lastOrNull()?.nodes == emptyList<String>() &&
            rl.lastOrNull()?.count == 0 && rl.lastOrNull()?.waiting == false &&
            rl.firstOrNull()?.away == listOf("US-C", "US-D") && rl.firstOrNull()?.awayCount == 4 && rl.firstOrNull()?.awayBy == "备用组" &&
            rl.firstOrNull()?.allAway == false && rl.lastOrNull()?.away == listOf("US-E") && rl.lastOrNull()?.awayCount == 1 &&
            rl.lastOrNull()?.awayBy == null && rl.lastOrNull()?.allAway == true,
        "代理中转（认不出是哪一边的、重复的一边不要；代号不像样的、重复的中转不要，没写名字的用代号，不走 Cloudflare 的没有优选 IP；用的不在里面时当网络直连；经别的 Team 的中转连的节点另列）：${rl}",
    )
    val lone = HostRelay.fromJson(mapOf("w" to "router", "relays" to listOf(mapOf("id" to "2890d7")), "away_by" to "备用组"))
    check(
        HostRelay.fromJson("x") == null && HostRelay.fromJson(mapOf("w" to "router", "relays" to emptyList<Any?>())) == null &&
            HostRelay.list(null).isEmpty() && HostRelay.list("x").isEmpty() && lone?.away == emptyList<String>() && lone?.awayCount == 0 &&
            lone?.awayBy == null && lone?.allAway == false,
        "代理中转：不是对象的、一个中转都没有的不认（Team 没定中转、旧版的宿主不给：没有这一块）；没有经别的 Team 的节点时不说经谁的",
    )
    val c = first?.cost
    if (c != null) {
        check(
            c.weeks.map { it.cents } == listOf(0L, 1250L, 4800L, 483L) && c.weeks.map { it.partial } == listOf(true, true, false, false) &&
                c.weeks.map { it.current } == listOf(false, false, false, true) && c.weeks.lastOrNull()?.endEpoch == we &&
                c.weeks.getOrNull(2)?.startEpoch == we - 288 * 3600 && c.weeks.getOrNull(2)?.endEpoch == we - 168 * 3600 &&
                c.weeks.getOrNull(0)?.startEpoch == we - 624 * 3600,
            "按周的几项（有一项是 120 小时）：${c.weeks}",
        )
        check(
            c.days.map { it.cents } == listOf(120L, 0L, 377L) && c.days.firstOrNull()?.startEpoch == de - 72 * 3600 && c.days.lastOrNull()?.current == true &&
                c.days.none { it.partial },
            "按天的几项：${c.days}",
        )
        check(
            c.weeksTotal == 6533L && c.daysTotal == 497L && c.averageWeek == 4800L && c.averageDay == null && c.averageWeeks == 1L && c.averageDays == 0L &&
                c.cacheHitWeeks == 0.973 && c.cacheHitDays == null && c.current(days = false) == 483L && c.current(days = true) == 377L,
            "合计、平均、缓存命中：${c}",
        )
        check(c.sync == "error" && c.missing == 2L && c.missingNames == listOf("mini", "air"), "同步的状态、没算进来的设备（名字清理过，空的不要）")
        check(
            c.weeks.map { it.requests } == listOf(1L, 2L, 3L, 4L) && c.weeks.map { it.unpricedRequests } == listOf(0L, 0L, 1L, 0L) &&
                c.days.map { it.requests } == listOf(0L, 5L, 6L) && c.days.map { it.date } == listOf("2026-10-30", "2026-10-31", "2026-11-01") &&
                c.weeks.all { it.date == null },
            "每一项的请求数（从后往前对齐）、按天的日期（照今天往前数）：${c.days}",
        )
        val big = CostTokens(input = 120334, output = 802112, cacheRead = 210334112, cacheWrite = 4011223)
        check(
            c.weeks.map { it.tokens } == listOf(null, CostTokens(input = 10, output = 20, cacheRead = 30, cacheWrite = 40), null, big) &&
                c.days.map { it.tokens } == listOf(CostTokens(input = 5, output = 6, cacheRead = 7, cacheWrite = 8), null, null) && big.total == 215_267_781L,
            "每一项的 token（从后往前对齐；不是四个数的不要）：${c.weeks.map { it.tokens }} ${c.days.map { it.tokens }}",
        )
        check(
            CostTokens.fromJson(listOf(-3L, 1.6, 2L, 0L)) == CostTokens(input = 0, output = 2, cacheRead = 2, cacheWrite = 0) &&
                CostTokens.fromJson(listOf(1L, 2L, 3L)) == null && CostTokens.fromJson(listOf(1L, 2L, 3L, "x")) == null &&
                CostTokens.fromJson(listOf(1e16, 0L, 0L, 0L)) == null,
            "四样 token：负的算 0、四舍五入，太大、不是数的不要",
        )
        check(
            c.hitBaseWeeks == CostHitBase(read = 973, input = 1000) && c.hitBaseDays == null && c.hitBase(days = false)?.ratio == 0.973 &&
                c.unpricedModels == listOf("codex-auto-review") && c.unpricedRequests == 1L,
            "token 的底数、没有公开价格的模型",
        )
        val m0 = c.models?.firstOrNull()
        val m2 = c.models?.lastOrNull()
        check(
            c.models?.map { it.name } == listOf("claude-opus-5-5", null, "claude-haiku-5-6") && c.models?.map { it.pricedAs } == listOf(null, null, "claude-haiku-5-5") &&
                m0?.weeks == CostModelRange(
                    cents = 5000, requests = 30, cacheHit = 0.97, hitBase = CostHitBase(read = 97, input = 100),
                    tokens = CostTokens(input = 20, output = 5, cacheRead = 80, cacheWrite = 1),
                ) &&
                m0?.days == CostModelRange(
                    cents = 400, requests = 4, cacheHit = 0.5, hitBase = CostHitBase(read = 1, input = 2),
                    tokens = CostTokens(input = 1, output = 2, cacheRead = 3, cacheWrite = 4),
                ) &&
                c.models?.getOrNull(1)?.weeks == CostModelRange(cents = 1533) && m2?.weeks?.allUnpriced == true && m2?.days?.isEmpty == true &&
                m2?.weeks?.tokens == null,
            "按模型的（以前的 cca 给的三样也认）：${c.models}",
        )
        check(
            c.devices.map { it.name } == listOf("studio-mac", "office-imac") && c.devices.map { it.me } == listOf(true, false) &&
                c.devices.map { it.stale } == listOf(false, true) && c.devices.firstOrNull()?.syncedEpoch == now - 60 &&
                c.devices.lastOrNull()?.syncedEpoch == null && c.devices.map { it.key } == listOf("0123456789abcdef", ""),
            "按设备的（少几项的不要，名字清理过，编号不对的不要）：${c.devices}",
        )
        val dd = c.devices.firstOrNull()?.detail
        val dm = dd?.models?.firstOrNull()
        check(
            dd?.weeks?.map { it.cents } == listOf(0L, 0L, 1250L, 3750L) && dd?.weeks?.map { it.startEpoch } == c.weeks.map { it.startEpoch } &&
                dd?.days?.map { it.cents } == listOf(0L, 0L, 400L) && dd?.days?.map { it.date } == c.days.map { it.date } && dd?.weeksTotal == 5000L &&
                dd?.averageWeek == 3750L && dd?.cacheHitWeeks == 0.9 && dd?.hitBaseWeeks == null && dm?.weeks?.requests == 20L &&
                dd?.weeks?.all { it.requests == 0L && it.tokens == null } == true &&
                dm?.weeks?.tokens == CostTokens(input = 10, output = 2, cacheRead = 90, cacheWrite = 0) &&
                dm?.weeks?.hitBase == CostHitBase(read = 90, input = 100) && dm?.days?.tokens == null && c.devices.lastOrNull()?.detail == null,
            "一台设备上的那一份（起止照账号的，金额从后往前对齐；按模型的带 token）：${dd}",
        )
        check(
            c.scoped(null) == c && c.scoped("0123456789abcdef") == dd && c.scoped("ffffffffffffffff") == null && c.used(by = "0123456789abcdef") &&
                !c.used(by = ""),
            "看一台设备",
        )
    } else {
        check(false, "第一个账号带着折合金额")
    }
    val bob = s?.accounts?.firstOrNull { it.name == "bob" }
    check(bob != null && bob.cost == null && !bob.appOpen && bob.cliSessions == 0L && bob.cliSince == null, "没有折合金额、没在用的账号")
    check(bob?.usdCents == null && bob?.usdSessions == 0L, "没在用的不认 usd：${bob?.usdCents}")
    check(
        first?.sessionCents == mapOf("ab".repeat(16) to 125L) && bob?.sessionCents?.isEmpty() == true,
        "远程会话各花了多少（分；编号不像、负的不要）：${first?.sessionCents}",
    )
    // 出口检测、为什么用不了、第三方 API 的模型、哪个 Team 给的、套餐过时（status.rs 的 net_of、why_of、row_of、usage_of）：清理过的样子，
    // App 照它算的那几样（AccountMood 用的：算数的那一份、出口有问题、可能泄露）
    val wm = jsonObject(st["want_more"]) ?: emptyMap()
    val an = first?.net
    val wantNet = AccountNet(
        result = "restricted", region = wm["region"] as? String, trust = 40L, trustLabel = "可疑", dns = "leak", webrtc = "note",
        checkedEpoch = now - 101, atLaunch = true, why = wm["why"] as? String,
    )
    check(an == wantNet && an?.why != null && an?.current != null && an?.exitBad == true && an?.hasLeak == true, "出口检测：${an}")
    // 「恢复默认别名」能改回哪几个 Team 给的别名（status.rs 的 doc_for）：编号不对、没有别名的、重复的不要，名字清理过，没写名字的是「Team」
    val wantTA = listOf(
        AccountTeamAlias(id = "1234567890abcdef", name = "示例 Team", alias = "alice", same = true),
        AccountTeamAlias(id = "fedcba0987654321", name = "设计组", alias = "设计-1", locked = true),
        AccountTeamAlias(id = "0f0f0f0f0f0f0f0f", name = "Team", alias = "没名字"),
    )
    check(first?.teamAliases == wantTA && bob?.teamAliases == emptyList<AccountTeamAlias>(), "team_aliases：${first?.teamAliases}")
    check(
        first?.whyApp == "app_missing" && first?.whyCLI == "tool_missing" && first?.team == wm["team"] as? String &&
            first?.usage?.outdatedLoginPlan == wm["outdated"] as? String && first?.model == null,
        "为什么用不了、Team、套餐过时：${first}",
    )
    check(
        bob?.net == AccountNet(result = "") && bob?.net?.checked == false && bob?.net?.current == null && bob?.model == wm["model"] as? String &&
            bob?.team == null && bob?.whyApp == null && bob?.whyCLI == null,
        "从没测过出口（{}）、第三方 API 的模型：${bob?.net}",
    )
    val carol = s?.accounts?.firstOrNull { it.name == "carol" }
    check(first?.port == "closed" && bob?.port == null && carol?.port == null, "端口池的实况：只认 closed、drift（${first?.port}）")
    // 同一个 Team 里别的设备查到、同步来的额度（usage_of 的 by、row_of 的 usage_sync）：那台设备的名字清理过，那台电脑上没登录的账号也有；刚查到的不算旧
    check(
        carol?.usage?.by == "mini" && carol?.usageSynced == true && carol?.usage?.isFresh(now) == true && carol?.usage?.isOld == false &&
            first?.usage != null && first?.usage?.by == null && first?.usageSynced == false && first?.usage?.isFresh(now) == true &&
            first?.usage?.isFresh(now + 600) == false,
        "别的设备查到的额度：${carol?.usage}",
    )
    check(
        carol?.net?.checked == true && carol?.net?.stale == true && carol?.net?.applies == false && carol?.net?.current == null &&
            carol?.net?.trust == 100L && carol?.net?.exitBad == false,
        "过时的、换了节点测的不算数（纯净度到 100 为止）：${carol?.net}",
    )
    check(s?.accounts?.firstOrNull { it.name == "dave" }?.net == null, "旧版的宿主不给 net")
    // 那台电脑：cca 的版本、「远程会话」的开关、这台手机能不能操作、页顶的提示（host_of）
    val probs = s?.problems ?: emptyList()
    check(
        s?.inlineOn == true && s?.lanOn == false && s?.reviewPerSession == true,
        "那台电脑的普通屏幕、局域网直连开关，并行评审启动时才打开：${s?.inlineOn} ${s?.lanOn} ${s?.reviewPerSession}",
    )
    val oldHostStatus = HostStatus.fromJson(mapOf("v" to 1L), 0.0, now)
    check(
        s?.resumeLaunch == true && s.canResume && s.hasSchedule &&
            oldHostStatus?.resumeLaunch == false && !oldHostStatus.canResume && !oldHostStatus.hasSchedule,
        "那台电脑能让手机续接会话、让这台手机续接，有定时任务；旧版的宿主不给",
    )
    check(
        s?.ccaVersion == wm["cca"] as? String && s?.update == wm["update"] as? String && s?.androidApp == wm["android"] as? String &&
            s?.remoteOn == true && s?.allow == "view" &&
            probs.map { it.code } == listOf("table_invalid", "settings_problems", "usage_consent", "core_down", "update_token") &&
            probs.map { it.tool } == listOf("claude", "codex", "codex", null, null) && probs.firstOrNull()?.items == emptyList<String>() &&
            probs.drop(1).firstOrNull()?.items == jsonStrings(wm["items"]),
        "那台电脑那几样：${s?.ccaVersion} ${s?.update} ${s?.androidApp} ${probs}",
    )
    // 那台电脑的折合金额那几样（cost_meta）、这个配对所在的 Team（team_of）；放不下时不带的
    check(
        s?.cost?.pricesDate == "2026-11-01" && s?.cost?.updatedEpoch == now - 240 && s?.cost?.unattributed == 312L && s?.cost?.brief == true &&
            s?.cost?.scanning == false && s?.costLeftOut == false && s?.weeksLeftOut == false,
        "折合金额那几样：${s?.cost}",
    )
    val orphan = s?.cost?.orphan
    check(
        s?.cost?.me == "fedcba9876543210" && s?.cost?.orphanName == "studio-mac" && orphan?.weeks?.map { it.cents } == listOf(0L, 0L, 0L, 312L) &&
            orphan?.days?.map { it.cents } == listOf(0L, 12L, 300L) && orphan?.days?.lastOrNull()?.date == "2026-11-01" && orphan?.averageDay == 6L &&
            orphan?.devices?.isEmpty() == true,
        "这台电脑的编号、它自己认不出账号的用量：${s?.cost}",
    )
    // 不在账号表里的账号（removed_doc，3.9.8 起）：没有工具、没有按周按天的不要；aid 不像的当没有，没有 n 的算一个。3.9.11 起的 others：
    // 只有别的设备用过的那个没有 cost；编号不像的、没有按周按天的、编号重复的不要，名字清理过；没有 aid 的不认 others；cost、others 都没有的不要
    val rm = s?.cost?.removed ?: emptyList()
    check(
        rm.map { it.tool } == listOf("claude", "claude", "codex") && rm.map { it.accounts } == listOf(1L, 2L, 1L) &&
            rm.map { it.aid } == listOf("c9".repeat(16), "d8".repeat(16), "") &&
            rm.firstOrNull()?.cost?.weeks?.map { it.cents } == listOf(0L, 0L, 0L, 312L) &&
            rm.firstOrNull()?.cost?.hitBaseWeeks == CostHitBase(10, 20) && rm.map { it.cost == null } == listOf(false, true, false) &&
            rm.firstOrNull()?.others == emptyList<HostRemovedShare>() && rm.lastOrNull()?.others == emptyList<HostRemovedShare>(),
        "不在列表里的账号：${rm}",
    )
    val shares = rm.drop(1).firstOrNull()?.others ?: emptyList()
    check(
        shares.map { it.key } == listOf("0123456789abcdef", "2123456789abcdef") && shares.map { it.name } == listOf("old-air", "lab") &&
            shares.map { it.stale } == listOf(true, false) && shares.firstOrNull()?.cost?.weeks?.map { it.cents } == listOf(0L, 0L, 0L, 312L) &&
            shares.all { it.cost.devices.isEmpty() },
        "不在列表里的账号在别的设备上的：${shares}",
    )
    // 一台电脑上的几份加在一起（「不在列表里的账号」那一行）：各项从后往前一一对应相加，合计、平均相加（算不出来的还是 nil），缓存命中率照
    // 读缓存的、输入的 token 先加起来再算；只有一份就是它，没有是 nil
    val ra = rm.firstOrNull()?.cost
    val rb = rm.lastOrNull()?.cost
    if (ra != null && rb != null) {
        val c = AccountCost.combined(listOf(ra, rb))
        check(
            c?.weeks?.map { it.cents } == listOf(0L, 0L, 0L, 624L) && c?.days?.map { it.cents } == listOf(0L, 24L, 600L) && c?.weeksTotal == 624L &&
                c?.averageDay == 12L && c?.averageWeek == null && c?.hitBaseWeeks == CostHitBase(20, 40) && c?.cacheHitWeeks == 0.5 &&
                c?.weeks?.lastOrNull()?.endEpoch == ra.weeks.lastOrNull()?.endEpoch && c?.devices?.isEmpty() == true &&
                AccountCost.combined(listOf(ra)) == ra && AccountCost.combined(emptyList()) == null,
            "几份加在一起：${c}",
        )
    } else {
        check(false, "不在列表里的账号：没读出来")
    }
    // 这台电脑的会话用量（sessions_doc）：坏的不要；账号编号不像的当作认不出，目录清理过，开始晚于最后的当作同一刻，负的金额是 0，
    // token 不是四个数的不要，没有记号、认不出的记号是 0；模型只看前 3 项、不像样的不要（"bad"、["x", 1]），名字清理过；补上的、没算钱的
    // 不是数、负的是 0。太长时最先去掉（"sessions": false：手机说一声，不说成没有会话）
    val wantSessions = listOf(
        HostSession(
            tool = "claude", account = "a".repeat(16), dir = "~/work/app", firstEpoch = now - 7200, lastEpoch = now - 60, cents = 1243, requests = 186,
            tokens = CostTokens(input = 41230, output = 98211, cacheRead = 8233190, cacheWrite = 412003), mark = 1, gapCents = 41, unpricedRequests = 2,
            models = listOf(HostSessionModel(name = "claude-sonnet-5-6", cents = 900, requests = 20, pricedAs = "claude-sonnet-5-5")),
            topic = "改登录", reviewed = SessionReviewed(count = 9, found = 2, last = ReviewResult.Found),
            resume = HostResume("5".repeat(16), "a".repeat(16)), index = 0,
        ),
        HostSession(
            tool = "codex", account = null, dir = null, firstEpoch = now - 90000, lastEpoch = now - 86400, cents = 185, requests = 40,
            tokens = CostTokens(input = 30000, output = 12000, cacheRead = 50000, cacheWrite = 0), reviewOf = "改登录", index = 1,
        ),
        HostSession(
            tool = "agy", account = null, dir = null, firstEpoch = now - 100, lastEpoch = now - 100, cents = 0, requests = 2, tokens = null, mark = 2,
            resume = HostResume("6".repeat(16)), index = 5,
        ),
        HostSession(
            tool = "claude", account = null, dir = "~/y", firstEpoch = now - 300, lastEpoch = now - 200, cents = 7, requests = 1,
            tokens = CostTokens(input = 0, output = 0, cacheRead = 0, cacheWrite = 0), index = 6,
        ),
    )
    val gotSessions = s?.cost?.sessions ?: emptyList()
    check(
        gotSessions == wantSessions && s?.cost?.sessionsLeftOut == false && gotSessions.map { it.estimated } == listOf(true, false, false, false) &&
            gotSessions.map { it.allUnpriced } == listOf(false, false, true, false),
        "会话用量：${gotSessions}",
    )
    check(
        HostResume.fromJson(listOf("5".repeat(16))) == HostResume("5".repeat(16)) && HostResume.fromJson(listOf("5555", "a".repeat(16))) == null &&
            HostResume.fromJson(emptyList<Any?>()) == null && HostResume.fromJson("x") == null,
        "怎么续接一个会话：没说账号的是要先选一个，编号不像的、不是数组的不能续接",
    )
    // 会话里的一个模型：没写名字的（""）照样要，请求都没算钱的是 allUnpriced；名字不是字符串、不到四样的不要
    val unpricedModel = HostSessionModel.fromJson(listOf("", 0L, 2L, 2L, null))
    check(
        unpricedModel == HostSessionModel(name = "", cents = 0, requests = 2, unpricedRequests = 2) && unpricedModel?.allUnpriced == true &&
            HostSessionModel.fromJson(listOf(1L, 0L, 2L, 2L)) == null && HostSessionModel.fromJson(listOf("m", 0L, 2L)) == null &&
            HostSessionModel.fromJson(listOf("m", 3L, 2L, 2L))?.allUnpriced == false,
        "会话里的模型：${unpricedModel}",
    )
    // 每种工具各算各的（宿主的 SESS_PHONE）：用得多的工具不把别的挤掉，编号还是在那台电脑给的列表里第几个
    val manyRows: List<Any?> =
        (0 until 25).map { i -> listOf("agy", null, null, now - 200 - i, now - 100 - i, 1L, 1L, listOf(0L, 0L, 0L, 0L)) } +
            listOf(listOf("claude", null, "~/a", now - 9000, now - 8000, 3L, 2L, listOf(1L, 1L, 0L, 0L)))
    val many = HostCost.fromJson(mapOf("prices_date" to "2026-11-01", "sessions" to manyRows))?.sessions ?: emptyList()
    check(
        many.count { it.tool == "agy" } == HostCost.recentMax && many.lastOrNull()?.tool == "claude" && many.lastOrNull()?.index == 25L && many.size == 21,
        "每种工具最多 ${HostCost.recentMax} 个：${many.map { it.tool }}",
    )
    val nosess = statusOpen(statusKeys(p), pid, st["nosess"], 0.0, now)
    check(
        nosess != null && nosess.cost?.sessions == emptyList<HostSession>() && nosess.cost?.sessionsLeftOut == true &&
            nosess.cost?.pricesDate == "2026-11-01" && nosess.cost?.sessionsByUSD == null && nosess.cost?.sessionsByUSDLeftOut == false,
        "太长时不带会话用量：${nosess?.cost?.sessionsLeftOut}",
    )
    // 按金额挑的那一份（sessions_by_usd）：同样的一项、同样的规矩，编号是在这一份里第几个；以前的宿主没给是 null；太长时比最后使用的那一份先去掉
    // （"sessions_by_usd": false）
    val wantByUSD = listOf(
        HostSession(
            tool = "claude", account = "b".repeat(16), dir = "~/old", firstEpoch = now - 9 * 86400 - 600, lastEpoch = now - 9 * 86400, cents = 4200,
            requests = 300, tokens = CostTokens(input = 1, output = 2, cacheRead = 3, cacheWrite = 4), index = 0,
        ),
        HostSession(
            tool = "claude", account = "a".repeat(16), dir = "~/work/app", firstEpoch = now - 7200, lastEpoch = now - 60, cents = 1243, requests = 186,
            tokens = CostTokens(input = 41230, output = 98211, cacheRead = 8233190, cacheWrite = 412003), mark = 1, gapCents = 41, unpricedRequests = 2,
            models = listOf(HostSessionModel(name = "claude-sonnet-5-6", cents = 900, requests = 20, pricedAs = "claude-sonnet-5-5")), index = 1,
        ),
        HostSession(
            tool = "codex", account = null, dir = null, firstEpoch = now - 90000, lastEpoch = now - 86400, cents = 185, requests = 40,
            tokens = CostTokens(input = 30000, output = 12000, cacheRead = 50000, cacheWrite = 0), index = 3,
        ),
    )
    check(s?.cost?.sessionsByUSD == wantByUSD && s?.cost?.sessionsByUSDLeftOut == false, "按金额的会话：${s?.cost?.sessionsByUSD}")
    val nousd = statusOpen(statusKeys(p), pid, st["nousd"], 0.0, now)
    check(
        nousd != null && nousd.cost?.sessions == wantSessions && nousd.cost?.sessionsByUSD == null && nousd.cost?.sessionsByUSDLeftOut == true,
        "太长时先不带按金额的那一份：${nousd?.cost?.sessionsByUSDLeftOut}",
    )
    val oldHost = HostCost.fromJson(mapOf("prices_date" to "2026-11-01", "sessions" to manyRows))
    val usdMany =
        HostCost.fromJson(mapOf("prices_date" to "2026-11-01", "sessions" to emptyList<Any?>(), "sessions_by_usd" to manyRows))?.sessionsByUSD
    check(
        oldHost?.sessionsByUSD == null && oldHost?.sessionsByUSDLeftOut == false &&
            usdMany?.count { it.tool == "agy" } == HostCost.recentMax && usdMany?.lastOrNull()?.index == 25L,
        "以前的宿主没给按金额的：nil；按金额的也是每种工具最多 ${HostCost.recentMax} 个",
    )
    // 以前的 cca 放的没压过的照样认；解出来超过 4 MiB 的不要
    val plain = statusOpen(statusKeys(p), pid, st["plain"], 0.0, now)
    check(plain != null && plain.accounts.map { it.name } == s?.accounts?.map { it.name } && plain.cost == s?.cost, "没压过的：${plain?.machine}")
    check(statusOpen(statusKeys(p), pid, st["bomb"], 0.0, now) == null, "解出来太长的不要")
    val team = s?.team
    check(
        team?.name == "示例 Team" && team?.isAdmin == true && team?.isOwner == false && team?.state == "error" && team?.error == "连不上服务器" &&
            team?.seq == 12L && team?.accounts == 3L && team?.device == "studio-mac" && team?.host == "team.example.com:18445" &&
            team?.joinedEpoch == now - 86400 && team?.update == "服务器不认 status_put" &&
            team?.entries == listOf("entry.example.com:18445", "192.0.2.20:443") && team?.via == "192.0.2.20:443",
        "Team：${team}",
    )
    val lean = statusOpen(statusKeys(p), pid, st["lean"], 0.0, now)
    check(lean != null && lean.cost == null && lean.costLeftOut && lean.weeksLeftOut && lean.team == null, "放不下时不带折合金额、每周用量：${lean?.costLeftOut}")
    check(
        lean?.ccaVersion == wm["cca"] as? String && lean?.update == wm["update"] as? String && lean?.androidApp == wm["android"] as? String &&
            lean?.remoteOn == true && lean?.allow == "view" &&
            lean?.problems?.size == 5 && lean?.costLine == true && lean?.costReview != null && lean?.costReview == s?.costReview &&
            lean?.fpThreshold != null && lean?.fpThreshold == s?.fpThreshold && lean?.sessionLimits != null && lean?.sessionLimits == s?.sessionLimits &&
            lean?.reviewer != null && lean?.reviewer == s?.reviewer &&
            lean?.relays?.size == 2 && lean?.relays == s?.relays && lean?.safeguard != null && lean?.safeguard == s?.safeguard,
        "放不下时那台电脑那几样照样带着",
    )
    check(statusOpen(statusKeys(p), st["other_pid"] as? String ?: "", st["blob"], 0.0, now) == null, "配对编号不对解不开")
    for (bad in listOf("forged", "dir", "note", "v2")) {
        check(statusOpen(statusKeys(p), pid, st[bad], 0.0, now) == null, "账号的状态不认：${bad}")
    }
}

/** 额度的通知：kit::spec 封的（和辅助程序的 usage_note 一样，kind 是 usage）；字在这里照窗口、重置时间写（时间用 UTC） */
internal fun usageChecks(v: Map<String, Any?>) {
    val un = jsonObject(v["usage"]) ?: return
    val p = hx(un["p"])
    val pid = un["pid"] as? String ?: ""
    val now = jsonNumber(un["now"]) ?: 0.0
    val key = NoteKey(pid = pid, p = p, name = "Mac mini")
    val utc = ZoneOffset.UTC
    val want = jsonObject(un["want"]) ?: emptyMap()
    for (k in listOf("used", "used_tomorrow", "back")) {
        val n = openPushed(mapOf("n" to un[k]), listOf(key))
        val card = n?.let { NoteCard.of(it, now = now, zone = utc) }
        check(
            n?.sid == "" && n?.usage != null && card?.let { listOf(it.title, it.subtitle, it.body) } == jsonStrings(want[k]),
            "额度的通知 ${k}：${card}",
        )
        check(card?.sound == (if (k == "back") NoteSound.Done else NoteSound.Ask), "额度的通知 ${k} 的提示音：${card?.sound}")
    }
    val u = openPushed(mapOf("n" to un["used"]), listOf(key))?.usage
    check(
        u?.event == UsageNote.Event.UsedUp && u?.account == un["account"] as? String && u?.aid == un["aid"] as? String && u?.slot == QuotaSlot.FiveHour &&
            u?.tool == "claude" && u?.name == "alice" && u?.resetsEpoch == jsonNumber(un["resets"]),
        "额度的通知：${u}",
    )
    check(openPushed(mapOf("n" to un["back"]), listOf(key))?.usage?.event == UsageNote.Event.Back, "恢复的那一条")
    for (bad in listOf("bad_window", "other_kind", "bad_account", "no_event")) {
        check(openPushed(mapOf("n" to un[bad]), listOf(key)) == null, "额度的通知不认：${bad}")
    }
}

/** 触发 SafeGuard 的通知：kit::spec 封的（和辅助程序的 slow_note 一样：没有 kind，会话编号是假的）；字在这里照次数、建议停到什么时候写（时间用 UTC） */
internal fun safeguardChecks(v: Map<String, Any?>) {
    val gn = jsonObject(v["safeguard"]) ?: return
    val now = jsonNumber(gn["now"]) ?: 0.0
    val key = NoteKey(pid = gn["pid"] as? String ?: "", p = hx(gn["p"]), name = "Mac mini")
    val want = jsonObject(gn["want"]) ?: emptyMap()
    for (k in listOf("note", "tomorrow", "late", "bare")) {
        val n = openPushed(mapOf("n" to gn[k]), listOf(key))
        val card = n?.let { NoteCard.of(it, now = now, zone = ZoneOffset.UTC) }
        check(
            n?.sid == "" && n?.usage == null && n?.account == gn["account"] as? String && card?.sound == NoteSound.Ask &&
                card?.let { listOf(it.title, it.subtitle, it.body) } == jsonStrings(want[k]),
            "触发 SafeGuard 的通知 ${k}：${card}",
        )
    }
    val g = openPushed(mapOf("n" to gn["note"]), listOf(key))?.safeguard
    check(
        g?.account == gn["account"] as? String && g?.aid == gn["aid"] as? String && g?.tool == "claude" && g?.name == "alice" && g?.today == 2 &&
            g?.untilEpoch == jsonNumber(gn["until"]) && openPushed(mapOf("n" to gn["bare"]), listOf(key))?.safeguard?.aid == "",
        "触发 SafeGuard 的通知：${g}",
    )
    for (bad in listOf("bad_account", "no_until")) {
        val n = openPushed(mapOf("n" to gn[bad]), listOf(key))
        check(
            n?.safeguard == null && n?.account == null && n?.let { NoteCard.of(it, now = now, zone = ZoneOffset.UTC) }?.body == "宿主写的",
            "说不清是哪个账号、停到什么时候的，照宿主写的字弹：${bad}",
        )
    }
}

/** 账号的状态里的 tz（status.rs 的 doc_for：只给能远程管理的手机、能切换的账号）：true / false 才认，没有、不是布尔的是 null（不显示开关） */
internal fun exitTzChecks(macc: String) {
    fun row(tz: Any?, has: Boolean = true): AccountStatus? {
        val j = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a")
        if (has) j["tz"] = tz
        return AccountStatus.fromJson(j)
    }
    check(
        row(true)?.exitTz == true && row(false)?.exitTz == false && row(null, has = false)?.exitTz == null && row(1L)?.exitTz == null &&
            row("on")?.exitTz == null && row(null)?.exitTz == null,
        "账号的 tz：true / false 才认，没有、不是布尔的是 nil（不显示开关）",
    )
    fun diff(d: Any?, tz: Boolean? = false): AccountExitDiff? {
        val j = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a", "tz_diff" to d)
        if (tz != null) j["tz"] = tz
        return AccountStatus.fromJson(j)?.exitDiff
    }
    val said = "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上"
    check(
        diff(mapOf("t" to said)) == AccountExitDiff(said) && diff(mapOf("t" to said, "muted" to true), true) == AccountExitDiff(said, true) &&
            diff(mapOf("t" to said, "muted" to 1L))?.muted == false && diff(mapOf("t" to "")) == null && diff(said) == null && diff(null) == null &&
            diff(mapOf("t" to said), null) == null,
        "账号的 tz_diff：有话的才认，muted 是 true 才算不再问；没有开关的不要",
    )
}

/** 账号的状态里的 dropped（Team 不再给、还没定删除还是保留；status.rs 的 doc_for：只给能远程管理的手机） */
internal fun droppedChecks(macc: String) {
    fun row(d: Any?): AccountStatus? {
        val j = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a")
        if (d != null) j["dropped"] = d
        return AccountStatus.fromJson(j)
    }
    check(
        row(mapOf("id" to "1234567890abcdef", "name" to " 书房\u0007组 "))?.dropped == AccountDropped("1234567890abcdef", "书房组") &&
            row(mapOf("id" to "1234567890abcdef"))?.dropped == AccountDropped("1234567890abcdef") &&
            row(mapOf("id" to "1234567890abcdef", "del" to true))?.dropped == AccountDropped("1234567890abcdef", canDelete = true) &&
            row(mapOf("id" to "1234567890abcdef", "del" to 1L))?.dropped?.canDelete == false &&
            row(mapOf("id" to "1234567890abcdef", "del" to "true"))?.dropped?.canDelete == false &&
            row(mapOf("id" to "1234567890ABCDEF"))?.dropped == null && row(mapOf("name" to "x"))?.dropped == null && row(true)?.dropped == null &&
            row(null)?.dropped == null,
        "账号的 dropped：编号对的才认（名字清理过，没有名字是 nil；del 是 true 才算能删除）；没有、样子不对的是 nil",
    )
}

/** 账号的状态里的 browser（账号浏览器的资料；status.rs 的 browser_of：只给能远程管理的手机、能备份的账号） */
internal fun browserChecks(macc: String) {
    fun row(b: Any?): AccountStatus? {
        val j = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a")
        if (b != null) j["browser"] = b
        return AccountStatus.fromJson(j)
    }
    val full = mapOf(
        "id" to "9f2c41d07ab35e68", "chip" to " Apple M4\u0007 ", "made" to 1794041000L, "dev" to " mini\u0007 ", "used" to true, "keep" to 5L,
        "from" to mapOf("dev" to "mac-air", "made" to 1793900000L, "at" to 1794000000L),
        "backups" to listOf(
            mapOf("id" to "20261216-121459", "at" to 1794100499L, "size" to 1014784L),
            mapOf("id" to "20261217-090000", "at" to 1794171600L, "size" to 2048L, "auto" to "restore"),
            mapOf("id" to "../x", "at" to 1794200000L, "size" to 1L),
            mapOf("id" to "20261216-121459-2", "size" to 1L),
        ),
    )
    val want = AccountBrowser(
        id = "9f2c41d07ab35e68", chip = "Apple M4", createdEpoch = 1794041000.0, device = "mini",
        from = AccountBrowser.Origin("mac-air", 1793900000.0, 1794000000.0), used = true, keep = 5,
        backups = listOf(
            AccountBrowser.Backup("20261217-090000", 1794171600.0, 2048L, "restore"),
            AccountBrowser.Backup("20261216-121459", 1794100499.0, 1014784L),
        ),
    )
    check(
        row(full)?.browser == want && row(mapOf("keep" to 5L, "backups" to emptyList<Any?>()))?.browser == AccountBrowser() &&
            row(mapOf("id" to "9F2C41D07AB35E68"))?.browser?.id == null && row(null)?.browser == null && row(true)?.browser == null,
        "账号的 browser：编号对的才认（设备名清理过），备份的编号不是 cca 的样子、没有时间的不要，最新的在前；没有、不是对象的是 nil",
    )
    val cfg = mapOf(
        "keep" to 5L, "backups" to emptyList<Any?>(), "need" to "slot", "hw" to " MacBook Air 13\" · Apple M3\u0007 ", "cfg" to "differs", "rev" to 2L,
        "hwt" to "MacBook Pro 14\" · Apple M4 Pro", "own" to true,
    )
    check(
        row(cfg)?.browser == AccountBrowser(
            need = "slot", hardware = "MacBook Air 13\" · Apple M3", config = "differs", revision = 2, teamHardware = "MacBook Pro 14\" · Apple M4 Pro",
            ownKept = true,
        ) && row(mapOf("rev" to 0L, "own" to "yes", "need" to 3L, "hw" to "", "chrome" to 1L, "real" to 1L))?.browser == AccountBrowser() &&
            row(mapOf("chrome" to true, "hw" to "Google Chrome"))?.browser == AccountBrowser(chrome = true, hardware = "Google Chrome") &&
            row(mapOf("hw" to "真实硬件", "real" to true))?.browser == AccountBrowser(hardware = "真实硬件", real = true),
        "账号的 browser：还差哪一步、网站看到的是什么样的电脑（是不是那台电脑的真实硬件）、和 Team 定的对得怎样、用的是不是电脑上的 Google Chrome（清理过；样子不对的当没有）",
    )
    val stays = mapOf(
        "pick" to mapOf("m" to "apple-m3-air13", "os" to "15.6.1", "team" to true),
        "ker" to mapOf("v" to " 159.0.8154.108-cca.2\u0007", "auto" to false, "new" to "159.0.8154.108-cca.3"),
    )
    check(
        row(stays)?.browser == AccountBrowser(
            pick = AccountBrowser.Pick("apple-m3-air13", "15.6.1", true), kernel = AccountBrowser.Kernel("159.0.8154.108-cca.2", false, "159.0.8154.108-cca.3"),
        ) && row(mapOf("pick" to emptyMap<String, Any?>(), "ker" to mapOf("v" to "1.0")))?.browser ==
            AccountBrowser(pick = AccountBrowser.Pick(), kernel = AccountBrowser.Kernel("1.0", true)) &&
            row(mapOf("pick" to mapOf("m" to "Apple M3", "os" to "Sonoma", "team" to 1L), "ker" to mapOf("auto" to false)))?.browser ==
            AccountBrowser(pick = AccountBrowser.Pick()) && row(mapOf("pick" to true, "ker" to "1.0"))?.browser == AccountBrowser(),
        "账号的 browser：能指定机型和系统的现在是哪一个、改的是不是 Team 定的，用哪一版内核、跟不跟着自动更新（没写跟不跟着的算跟着；样子不对的当没有）",
    )
    fun sync(x: Any?): AccountBrowser? = row(mapOf("sync" to x))?.browser
    check(
        sync(mapOf("on" to true, "why" to " 连不上…\b")) == AccountBrowser(sync = AccountBrowser.Sync(true, "连不上…")) &&
            sync(mapOf("on" to false, "why" to "")) == AccountBrowser(sync = AccountBrowser.Sync(false)) &&
            sync(mapOf("on" to 1L)) == AccountBrowser() && sync(mapOf("why" to "x")) == AccountBrowser() && sync(true) == AccountBrowser() &&
            row(mapOf("owner" to false))?.browser == AccountBrowser(backsUp = false) && row(mapOf("owner" to true))?.browser == AccountBrowser() &&
            row(mapOf("owner" to 0L))?.browser == AccountBrowser(),
        "账号的 browser：和云端自动同步开没开、上次为什么没存上（清理过；没说开没开的、样子不对的当没有），电脑给不给它备份（owner：没说、样子不对的算给）",
    )
    macsChecks()
}

/** 账号的状态里的 browser_macs（能给账号的浏览器指定的机型和系统；status.rs 的 browser_macs：有账号能指定时才给） */
private fun macsChecks() {
    fun macs(x: Any?): HostMacs? {
        val j = hashMapOf<String, Any?>("v" to 1L, "machine" to "m", "accounts" to emptyList<Any?>(), "at" to 1L)
        if (x != null) j["browser_macs"] = x
        return HostStatus.fromJson(j, 0.0, 1.0)?.macs
    }
    val m = macs(
        mapOf(
            "models" to listOf(
                mapOf("id" to "apple-m4-mbp14", "name" to " MacBook Pro 14\" · Apple M4\u0007 ", "from" to 0L),
                mapOf("id" to "apple-m6-mini", "name" to "Mac mini · Apple M6", "from" to 2L), mapOf("id" to "apple-m6-mini", "name" to "重复的", "from" to 0L),
                mapOf("id" to "Apple M9", "name" to "编号不对", "from" to 0L), mapOf("id" to "x", "name" to "", "from" to 0L),
                mapOf("id" to "y", "name" to "装不上", "from" to 3L), mapOf("id" to "z", "name" to "没说从哪个起"),
            ),
            "systems" to listOf("15.2.0", "26.4.1", "27.0.0", "Tahoe", "28.0.0"), "host" to " Apple M4 · 10 核 · macOS 26.7.4\u0007 ",
        ),
    )
    check(
        m == HostMacs(
            listOf(HostMacs.Model("apple-m4-mbp14", "MacBook Pro 14\" · Apple M4", 0), HostMacs.Model("apple-m6-mini", "Mac mini · Apple M6", 2)),
            listOf("15.2.0", "26.4.1", "27.0.0"), "Apple M4 · 10 核 · macOS 26.7.4",
        ) && macs(null) == null && macs(mapOf("models" to emptyList<Any?>(), "systems" to listOf("15.2.0"))) == null &&
            macs(mapOf("models" to listOf(mapOf("id" to "a", "name" to "a", "from" to 0L)))) == null &&
            macs(mapOf("models" to listOf(mapOf("id" to "a", "name" to "a", "from" to 0L)), "systems" to listOf("15.2.0"), "host" to ""))?.host == null,
        "能指定的机型和系统（browser_macs）：样子不对的、重复的、一个系统都装不上的机型不要，系统认到头一个样子不对的为止；一款都没有、旧版的宿主是 nil；" +
            "能选那台电脑的真实硬件的带着它给人看的那一行（清理过，空的、旧版的宿主是 nil）",
    )
    check(
        m != null && m.systems("apple-m4-mbp14") == listOf("27.0.0", "26.4.1", "15.2.0") && m.systems("apple-m6-mini") == listOf("27.0.0") &&
            m.systems("x").isEmpty() && m.systems(null).isEmpty() && m.system("apple-m4-mbp14", "26.4.1") == "26.4.1" &&
            m.system("apple-m6-mini", "26.4.1") == "27.0.0" && m.system("apple-m4-mbp14", null) == "27.0.0" &&
            m.system("apple-m4-mbp14", "14.0.0") == "27.0.0" && m.system("x", "26.4.1") == null && m.systems(HostMacs.HOST_ID).isEmpty() &&
            m.system(HostMacs.HOST_ID, "26.4.1") == null,
        "一款装得上的系统新的在前；换机型时现在的系统装得上就还是它，不然是这一款装得上的最新一版；真实硬件不选系统",
    )
    fun all(x: Any?): Boolean? {
        val j = hashMapOf<String, Any?>("v" to 1L, "machine" to "m", "accounts" to emptyList<Any?>(), "at" to 1L)
        if (x != null) j["browser_all"] = x
        return HostStatus.fromJson(j, 0.0, 1.0)?.browserAll
    }
    fun syncNow(x: Any?): Boolean? {
        val j = hashMapOf<String, Any?>("v" to 1L, "machine" to "m", "accounts" to emptyList<Any?>(), "at" to 1L)
        if (x != null) j["browser_now"] = x
        return HostStatus.fromJson(j, 0.0, 1.0)?.browserNow
    }
    fun syncOne(x: Any?): Boolean? {
        val j = hashMapOf<String, Any?>("v" to 1L, "machine" to "m", "accounts" to emptyList<Any?>(), "at" to 1L, "browser_now" to true)
        if (x != null) j["browser_now_one"] = x
        return HostStatus.fromJson(j, 0.0, 1.0)?.browserNowOne
    }
    check(
        all(true) == true && all(false) == false && all(1L) == false && all(null) == false &&
            syncNow(true) == true && syncNow(false) == false && syncNow(1L) == false && syncNow(null) == false &&
            syncOne(true) == true && syncOne(false) == false && syncOne(1L) == false && syncOne(null) == false,
        "那台电脑能一键备份、一起开关自动同步（browser_all），备份、同步分开（browser_now），能只同步一个账号（browser_now_one）：旧版的宿主不给是 false",
    )
}

/** 账号的状态里 Team 的 plan（浏览器服务是哪一档；status.rs 的 team_of） */
internal fun teamPlanChecks() {
    fun team(p: Any?): HostTeam? {
        val j = hashMapOf<String, Any?>("name" to "T", "role" to "member", "state" to "ok")
        if (p != null) j["plan"] = p
        return HostTeam.fromJson(j)
    }
    val p = team(
        mapOf("id" to "max", "label" to " Max\u0007", "tier" to "advanced", "used" to 12L, "max" to 200L, "exp" to 1825578000L, "expired" to true,
            "then" to " Pro\u0007"),
    )?.plan
    val free = team(mapOf("id" to "free", "used" to -1L))?.plan
    check(
        p == HostBrowserPlan("max", "Max", "advanced", 12L, 200L, 1825578000.0, true, "Pro") && p.paid &&
            free != null && free.label == "Free" && free.used == 0L && !free.paid && free.expiresEpoch == null && free.laterLabel == null &&
            team(mapOf("label" to "Pro"))?.plan == null && team(null)?.plan == null && team("pro")?.plan == null,
        "Team 的 plan（浏览器服务是哪一档）：没有名字的照编号写，数不能是负的；没有编号、不是对象的是 nil",
    )
}

/** 模型检测：账号的状态里的 fp（结论，哪台手机都给）、fp_can（status.rs 的 doc_for：只给能远程管理的手机）、fpb（正在检测） */
internal fun fingerprintChecks(macc: String) {
    fun row(fp: Any?, can: Any?): AccountStatus? {
        val j = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a")
        if (fp != null) j["fp"] = fp
        if (can != null) j["fp_can"] = can
        return AccountStatus.fromJson(j)
    }
    val good = mapOf(
        "at" to 1794000100L,
        "data" to "2026-11-20",
        "models" to listOf(
            mapOf(
                "series" to "fable", "label" to "Fable", "verdict" to "ok", "valid" to 3L, "asked" to 3L, "like" to "Fable", "confidence" to 0.99,
                "top" to "Claude Fable 5.2", "share" to 0.99, "threshold" to 60L,
            ),
            mapOf(
                "series" to "opus", "label" to "Opus", "verdict" to "downgraded", "valid" to 3L, "asked" to 3L, "like" to "Sonnet", "confidence" to 0.86,
                "tentative" to true, "share" to 0.125, "threshold" to 70.4,
            ),
            mapOf(
                "series" to "neo", "label" to "\u0007Neo ", "verdict" to "zz_future", "valid" to 500L, "asked" to -2L, "note" to " 新的\u001b结论 ",
                "share" to 1.5, "threshold" to 0L,
            ),
            mapOf("series" to "bad", "verdict" to "Not OK"), mapOf("verdict" to "ok"), mapOf("series" to "fable", "verdict" to "ok"),
        ),
    )
    val f = row(good, true)?.fingerprint
    check(
        f != null && f.models.map { it.series } == listOf("fable", "opus", "neo") && f.checkedEpoch == 1794000100.0 && f.dataDate == "2026-11-20" &&
            f.models[0] == AccountFingerprint.Model(
                "fable", "Fable", "ok", 3, 3, like = "Fable", confidence = 0.99, top = "Claude Fable 5.2", share = 0.99, threshold = 60,
            ) &&
            f.models[1].tentative && f.alarming,
        "账号的 fp：每个系列的结论、像什么、把握、最像的模型；结论码不像样、没有系列、重复的系列不认",
    )
    val neo = f?.models?.getOrNull(2)
    check(
        neo != null && neo.label == "Neo" && neo.verdict == "zz_future" && neo.shownVerdict == "failed" && !neo.compared && !neo.alarming &&
            neo.valid == 99 && neo.asked == 0 && neo.note == "新的结论",
        "账号的 fp：认不出的结论照没检测成说（不提醒），个数夹在 0～99，字清理过",
    )
    val lackingModel = mapOf(
        "series" to "fable", "label" to "Fable", "verdict" to "unavailable", "valid" to 0L, "asked" to 0L,
        "note" to "Pro 套餐不含 Fable（要另外付费），不检测", "not_in_plan" to "Pro",
    )
    val lacking = row(mapOf("models" to listOf(lackingModel)), null)?.fingerprint?.models?.firstOrNull()
    check(
        lacking != null && lacking.shownVerdict == "unavailable" && lacking.asked == 0 && !lacking.compared && !lacking.alarming &&
            lacking.note == "Pro 套餐不含 Fable（要另外付费），不检测",
        "账号的 fp：套餐不含、没有问的系列（not_in_plan）照账号用不了这个模型说，说明照 cca 的，不提醒",
    )
    val oddShare = listOf(mapOf("series" to "fable", "verdict" to "ok", "share" to "x", "threshold" to 100L))
    check(
        f != null && f.models.map { it.sharePercent } == listOf(99, 13, null) && f.models.map { it.threshold } == listOf(60, 70, null) &&
            f.models[1].share == 0.125 &&
            row(mapOf("models" to oddShare), null)?.fingerprint?.models?.firstOrNull()?.let { listOf(it.share == null, it.threshold == null) } == listOf(true, true),
        "账号的 fp：回答像要的模型的比例（0～1，百分之几四舍五入）、阈值（1～99，四舍五入）；不在范围里、不是数的照没有（旧版的宿主不给）",
    )
    val one = listOf(mapOf("series" to "fable", "verdict" to "ok"))
    check(
        row(mapOf("models" to emptyList<Any?>()), null)?.fingerprint == null &&
            row(mapOf("models" to listOf(mapOf("series" to "x", "verdict" to "BAD"))), null)?.fingerprint == null &&
            row(true, null)?.fingerprint == null && row(null, null)?.fingerprint == null &&
            row(mapOf("models" to one, "data" to "2026-1-20", "at" to "x"), null)?.fingerprint?.dataDate == null,
        "账号的 fp：一个系列都认不出、样子不对的是 nil（同没检测过）；参考数据的日期样子不对的不认",
    )
    check(
        row(null, true)?.fingerprintCan == true && row(null, null)?.fingerprintCan == false && row(null, 1L)?.fingerprintCan == false,
        "账号的 fp_can：true 才认（能请电脑检测模型）",
    )
    val shared = row(mapOf("at" to 1794000100L, "by" to " mini\u0007 ", "auto" to true, "next" to 1794007300L, "models" to one), null)?.fingerprint
    val odd = row(mapOf("by" to "", "auto" to "yes", "next" to "x", "models" to one), null)?.fingerprint
    check(
        shared != null && shared.by == "mini" && shared.auto && shared.nextEpoch == 1794007300.0 &&
            f != null && f.by == null && !f.auto && f.nextEpoch == null &&
            odd?.let { listOf(it.by == null, !it.auto, it.nextEpoch == null) } == listOf(true, true, true),
        "账号的 fp：在哪台设备上检测的（清理过）、自动检测的、几点以后可以再检测；没有、样子不对的照没有",
    )
    val busy = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a", "fpb" to mapOf("by" to "air", "since" to 1794000000L, "here" to true))
    check(
        AccountStatus.fromJson(busy)?.fingerprintBusy == AccountFingerprintBusy("air", 1794000000.0, true) && row(null, null)?.fingerprintBusy == null,
        "账号的 fpb：正在检测（哪台设备、什么时候开始的、是不是就是那台电脑）；没有是 nil",
    )
    busy["fpb"] = mapOf("by" to "mini", "since" to 1794000000L, "here" to true, "queued" to true)
    val queued = AccountStatus.fromJson(busy)?.fingerprintBusy
    busy["fpb"] = mapOf("by" to "mini", "queued" to "yes")
    check(
        queued != null && queued.queued && queued.here && AccountStatus.fromJson(busy)?.fingerprintBusy?.queued == false,
        "账号的 fpb：还在排队（那台电脑上一次只检测一个账号）；不是 true 的照没在排队",
    )
    busy["fpb"] = mapOf("by" to "mini", "since" to 1794000000L, "here" to true, "queued" to true, "wait_by" to " air\u0007 ")
    val waitingFor = AccountStatus.fromJson(busy)?.fingerprintBusy
    busy["fpb"] = mapOf("by" to "mini", "here" to true, "wait_by" to "air")
    check(
        waitingFor?.waitBy == "air" && AccountStatus.fromJson(busy)?.fingerprintBusy?.waitBy == null,
        "账号的 fpb：排到了那台电脑、在等同一个 Team 里别的设备检测完（wait_by，清理过）；没在排队的不认",
    )
    val why = hashMapOf<String, Any?>("id" to macc, "tool" to "claude", "name" to "a", "fp_why" to "admin")
    val adminOnly = AccountStatus.fromJson(why)
    why["fp_why"] = 1L
    check(
        adminOnly?.fingerprintWhy == "admin" && adminOnly?.fingerprintAdminOnly == true &&
            AccountStatus.fromJson(why)?.fingerprintWhy == null && row(null, null)?.fingerprintAdminOnly == false,
        "账号的 fp_why：admin 是 Team 给的账号、那台电脑是那个 Team 的成员（只在管理员设备上检测）；没有、不是字的照没有",
    )
}

/**
 * 一台电脑经几个 Team 配对时放上来几份（HostCost.perMachine）：这台电脑自己的那几样（认不出账号的、不在列表里的账号……）一台电脑只认
 * 一份——me 一样的算一台，照给的先后取头一份有它的；以前的 cca 没给 me 的认不出，一份算一台；没有折合金额的不要
 */
internal fun perMachineChecks() {
    fun host(me: String?, cents: Long): HostCost? {
        val j = hashMapOf<String, Any?>("prices_date" to "2026-11-01", "unattributed" to cents)
        if (me != null) j["me"] = me
        return HostCost.fromJson(j)
    }
    val a = "0123456789abcdef"
    val b = "fedcba9876543210"
    val hosts: List<Pair<String, HostCost?>> = listOf(
        "a1" to host(a, 0), "a2" to host(a, 312), "b1" to host(b, 5), "a3" to host(a, 312), "x1" to host(null, 7), "x2" to host("不像编号", 7), "n" to null,
    )
    val picked = HostCost.perMachine(hosts, { it.second }, { it.unattributed > 0 }).map { it.first }
    check(picked == listOf("a2", "b1", "x1", "x2"), "一台电脑经几个 Team 配对：同一台只认头一份有它的，没给 me 的一份算一台：${picked}")
}

/**
 * 按键（Keys.kt）：手机键盘上那一排、「快捷键」菜单发的字节照 SwiftTerm 的 KittyKeyboardEncoder 编（iPhone 上实体键盘的键走它）。
 * 传统的写法、开了 kitty 键盘协议的几种标志各举几个；和 SwiftTerm 逐个对照过（docs/dev/ios.md「按键」）
 */
internal fun keyChecks() {
    val e = "\u001b"
    fun k(key: TermKey, m: KeyMode = KeyMode.legacy): String = String(KeyEncoder.bytes(key, m), Charsets.UTF_8)
    val kitty = KeyMode(kitty = 1)
    val codex = KeyMode(kitty = 1 or 2 or 4)
    val every = KeyMode(kitty = 8)
    val everyText = KeyMode(kitty = 8 or 16)
    val up = TermKey(TermKey.Base.Up)
    val shiftUp = TermKey(TermKey.Base.Up, TermKey.Mods.shift)
    val enter = TermKey.Base.Enter
    val q = TermKey(TermKey.Base.Char('?'.code))
    val ctrlO = TermKey.ctrl('o'.code)
    check(k(TermKey.esc) == e && k(TermKey.esc, kitty) == "${e}[27u" && k(TermKey(TermKey.Base.Escape, TermKey.Mods.alt), kitty) == "${e}[27;3u", "按键：Esc")
    check(k(TermKey.shiftTab) == "${e}[Z" && k(TermKey.shiftTab, kitty) == "${e}[9;2u" && k(TermKey.shiftTab, codex) == "${e}[9;2u", "按键：Shift+Tab")
    check(k(TermKey.tab) == "\t" && k(TermKey.tab, kitty) == "\t" && k(TermKey.tab, every) == "${e}[9u", "按键：Tab（所有键都用转义序列时才是 CSI u）")
    check(k(TermKey.newline) == "\n" && k(TermKey.newline, kitty) == "${e}[106;5u", "按键：换行是 Ctrl+J（传统的写法是 LF）")
    check(
        k(TermKey(enter)) == "\r" && k(TermKey(enter, TermKey.Mods.shift)) == "\r" && k(TermKey(enter, TermKey.Mods.shift), kitty) == "${e}[13;2u" &&
            k(TermKey(enter, TermKey.Mods.alt)) == "${e}\r",
        "按键：回车（传统的写法 Shift+回车还是 CR）",
    )
    check(k(ctrlO) == "\u000f" && k(TermKey.ctrl('O'.code)) == "\u000f" && k(ctrlO, kitty) == "${e}[111;5u", "按键：Ctrl+O")
    check(
        k(TermKey.ctrl('_'.code)) == "\u001f" && k(TermKey.ctrl('/'.code)) == "\u001f" && k(TermKey.ctrl('?'.code)) == "\u007f" &&
            k(TermKey.ctrl(' '.code)) == "\u0000" && k(TermKey.ctrl('['.code)) == e,
        "按键：Ctrl 加符号（SwiftTerm 的那张表）",
    )
    check(
        k(TermKey.alt('p'.code)) == "${e}p" && k(TermKey.alt('p'.code), kitty) == "${e}[112;3u" && k(TermKey.alt(','.code), codex) == "${e}[44;3u",
        "按键：Alt+字",
    )
    check(k(TermKey(TermKey.Base.Char('b'.code), TermKey.Mods.ctrl + TermKey.Mods.shift)) == "${e}[98;6u", "按键：Ctrl+Shift+字传统的写法表示不了，用 CSI u")
    check(
        k(up) == "${e}[A" && k(up, KeyMode(appCursor = true)) == "${e}OA" && k(up, KeyMode(kitty = 1, appCursor = true)) == "${e}[A" &&
            k(up, KeyMode(kitty = 2, appCursor = true)) == "${e}OA",
        "按键：方向键（DECCKM 用 SS3，要消除歧义时总是 CSI）",
    )
    check(
        k(shiftUp) == "${e}[1;2A" && k(shiftUp, kitty) == "${e}[1;2A" && k(TermKey(TermKey.Base.Left, TermKey.Mods.ctrl)) == "${e}[1;5D",
        "按键：方向键加修饰键",
    )
    check(
        k(TermKey(TermKey.Base.Backspace)) == "\u007f" && k(TermKey(TermKey.Base.Backspace, TermKey.Mods.ctrl)) == "\u0008" &&
            k(TermKey(TermKey.Base.Backspace), every) == "${e}[127u",
        "按键：退格",
    )
    check(
        k(q) == "?" && k(q, kitty) == "?" && k(q, every) == "${e}[63u" && k(q, everyText) == "${e}[63;;63u" && k(ctrlO, everyText) == "${e}[111;5u",
        "按键：字（带不带上字）",
    )
    check(k(TermKey.esc, KeyMode(kitty = 2)) == e && k(ctrlO, KeyMode(kitty = 2)) == "\u000f", "按键：开了 kitty 却没要消除歧义的照传统的写法")
    val none = TermKey.Mods.none
    val shift = TermKey.Mods.shift
    check(
        KeyEncoder.hardware(enter, shift, false, KeyMode.legacy) == TermKey.newline && KeyEncoder.hardware(enter, shift, false, kitty) == null &&
            KeyEncoder.hardware(enter, none, false, KeyMode.legacy) == null && KeyEncoder.hardware(enter, shift + TermKey.Mods.alt, false, KeyMode.legacy) == null &&
            KeyEncoder.hardware(enter, shift, true, KeyMode.legacy) == null,
        "实体键盘：传统的写法里 ⇧⏎ 换成换行，开了 kitty 的照协议",
    )
    val dot = TermKey.Base.Char('.'.code)
    check(
        KeyEncoder.hardware(dot, none, true, KeyMode.legacy) == TermKey.esc && KeyEncoder.hardware(dot, none, true, kitty) == TermKey.esc &&
            KeyEncoder.hardware(dot, none, false, KeyMode.legacy) == null && KeyEncoder.hardware(dot, shift, true, KeyMode.legacy) == null &&
            KeyEncoder.hardware(TermKey.Base.Char(','.code), none, true, KeyMode.legacy) == null,
        "实体键盘：⌘. 是 Esc",
    )
    // Ctrl+C（按键送不到程序时 App 照它关掉终端）：编出来的几种写法都认，和 cca remote attach 的 keys.rs 一样
    val ctrlC = TermKey.ctrl('c'.code)
    val ctrlCs = listOf(
        KeyEncoder.bytes(ctrlC, KeyMode.legacy), KeyEncoder.bytes(TermKey.ctrl('C'.code), KeyMode.legacy), KeyEncoder.bytes(ctrlC, kitty),
        KeyEncoder.bytes(ctrlC, codex), KeyEncoder.bytes(ctrlC, everyText), utf8("${e}[99;5:1u"), utf8("${e}[99;69u"), utf8("${e}[27;5;99~"),
    )
    check(ctrlCs.all { KeyEncoder.isCtrlC(it) }, "Ctrl+C：传统的、kitty 的几种、modifyOtherKeys 的都认 " + ctrlCs.map { String(it, Charsets.UTF_8) })
    val notCtrlCs = listOf(
        utf8("c"), utf8("${e}[99;5:3u"), utf8("${e}[99;6u"), utf8("${e}[99;3u"), utf8("${e}[100;5u"), utf8("${e}[99u"), byteArrayOf(3, 3),
        KeyEncoder.bytes(TermKey.ctrl('d'.code), KeyMode.legacy),
        KeyEncoder.bytes(TermKey(TermKey.Base.Char('c'.code), TermKey.Mods.ctrl + TermKey.Mods.shift), KeyMode.legacy), utf8("${e}[27;5;100~"),
    )
    check(notCtrlCs.none { KeyEncoder.isCtrlC(it) }, "Ctrl+C：松开的、Ctrl+Shift+C、Alt+C、别的键、两下连在一起的都不算")
    check(
        TermKey.shiftTab.label == "Shift+Tab" && TermKey.newline.label == "Ctrl+J" && TermKey.alt('p'.code).label == "Alt+P" && shiftUp.label == "Shift+↑" &&
            TermKey.esc.label == "Esc" && q.label == "?",
        "按键：写出来的样子",
    )
    // 「快捷键」菜单：三个工具都先是切换模式、中断、换行；一个工具里不重复；不放会退出、挂起程序的键（Ctrl+C、Ctrl+D、Ctrl+Z）
    val quit = listOf(TermKey.ctrl('c'.code), TermKey.ctrl('d'.code), TermKey.ctrl('z'.code))
    for (tool in listOf("claude", "codex", "agy", "未来的工具")) {
        val groups = Shortcuts.groups(tool)
        val items = groups.flatMap { it.items }
        check(items.take(3).map { it.key } == listOf(TermKey.shiftTab, TermKey.esc, TermKey.newline), "快捷键 ${tool}：先是切换模式、中断、换行")
        check(items.map { it.title }.toSet().size == items.size && items.map { it.key }.toSet().size == items.size, "快捷键 ${tool}：不重复")
        check(items.none { it.key in quit }, "快捷键 ${tool}：不放 Ctrl+C、Ctrl+D、Ctrl+Z")
        check(groups.all { it.items.isNotEmpty() } && groups.drop(1).all { it.title != null }, "快捷键 ${tool}：每组有东西，第一组以外有标题")
    }
    check(Shortcuts.groups("claude").flatMap { it.items }.contains(Shortcut("展开详情", ctrlO)), "快捷键 claude：Ctrl+O 展开详情")
    check(Shortcuts.groups("codex").flatMap { it.items }.contains(Shortcut("完整记录", TermKey.ctrl('t'.code))), "快捷键 codex：Ctrl+T 完整记录")
    check(Shortcuts.groups("agy").flatMap { it.items }.contains(Shortcut("展开工具详情", ctrlO)), "快捷键 agy：Ctrl+O 展开工具详情")
    check(Shortcuts.groups("").flatMap { it.items }.size == 3, "快捷键：认不出的工具只有三个都认的那几个")
}

/** 并行评审等着定交不交的意见（和辅助程序 local.rs 的 REVIEW、REVIEW_SET、REVIEWED、Review::from_dict 一样）：KitTests.kt 在 PASTED 那一项后面调 */
internal fun reviewWaitChecks() {
    check(
        Frame.review == 0x22 && Frame.reviewSet == 0x10 && Frame.reviewed == 0x23 && Review.itemsMax == 4 && Review.textMax == 100,
        "并行评审的帧的类型，最多几条、每条最多几个字",
    )
    fun rj(s: String): Review? = Review.parse(utf8(s))
    val r1 = rj("""{"to":"ChatGPT","n":2,"items":[{"id":3,"text":" 改了\n登录\u0007 的\t超时 "},{"id":5,"text":"第二条"}]}""")
    check(
        r1 == Review.of("ChatGPT", 2, listOf(Review.Item(3, "改了 登录 的 超时"), Review.Item(5, "第二条"))) && r1?.ids == listOf(3L, 5L),
        "REVIEW：交给谁、一共几条、前几条（每条一行：换行、几个空白并成一个空格，看不见的字符去掉）：$r1",
    )
    check(
        rj("""{"to":"Gemini","n":1,"items":[{"id":-1,"text":"负的"},{"text":"没有编号"},{"id":"4","text":"编号是字"},{"id":2.5,"text":"不是整数"},{"id":6,"text":"第五项"}]}""") ==
            Review.of("Gemini", 1, emptyList()) &&
            rj("""{"to":"Gemini","n":3,"items":[{"id":7},"x",{"id":8,"text":5},{"id":9,"text":"留下"}]}""")?.items == listOf(Review.Item(9, "留下")),
        "REVIEW：编号是负的、不是整数的、没有编号的，没有字的、不是对象的那一条不要；只看前 4 项",
    )
    check(
        rj("""{"to":"ChatGPT","n":1,"items":[{"id":1,"text":"a"},{"id":2,"text":"b"}]}""")?.n == 2L && rj("""{"to":"ChatGPT","n":5000}""")?.n == 999L &&
            rj("""{"to":"ChatGPT","items":[{"id":1,"text":"a"}]}""")?.n == 1L && rj("""{"to":"ChatGPT","n":-4,"items":[{"id":1,"text":"a"}]}""")?.n == 1L &&
            rj("""{"to":"ChatGPT","n":"3"}""") == null,
        "REVIEW：一共几条不比给的少、最多 999；不是整数的当 0",
    )
    check(
        rj("""{"to":"ChatGPT","n":0,"items":[]}""") == null && rj("""{"to":" \t ","n":3}""") == null && rj("""{"n":3,"items":[{"id":1,"text":"a"}]}""") == null &&
            rj("""{"to":5,"n":3}""") == null && Review.parse(ByteArray(0)) == null && rj("[1]") == null && rj("x") == null && rj("null") == null,
        "REVIEW：空的、交给谁是空的或者不是字、一条都没有的、不是对象的是没有等着的",
    )
    val rlong = rj("{\"to\":\"ChatGPT ChatGPT ChatGPT\",\"n\":1,\"items\":[{\"id\":1,\"text\":\"" + "长".repeat(150) + "\"}]}")
    check(
        rlong?.to == "ChatGPT ChatGPT" && rlong?.items?.firstOrNull()?.text?.let { scalarCount(it) } == Review.textMax &&
            Review.of("ChatGPT", 0, listOf(Review.Item(1, "a"), Review.Item(-2, "b")))?.items == listOf(Review.Item(1, "a")),
        "REVIEW：交给谁最多 16 个字、每条最多 100 个字：${rlong?.to}",
    )
    val rby = rj("""{"to":"Claude","n":0,"items":[],"by":" Gemini\n"}""")
    check(
        rby == Review.of("Claude", 0, emptyList(), "Gemini") && rby?.pending == false && rby?.by == "Gemini" &&
            rj("""{"to":"ChatGPT","n":2}""")?.by == null && rj("""{"to":"ChatGPT","n":2}""")?.pending == true &&
            rj("""{"to":"ChatGPT","n":0,"by":" "}""") == null && rj("""{"to":"ChatGPT","n":0,"by":5}""") == null && rj("""{"n":0,"by":"Gemini"}""") == null,
        "REVIEW：开着评审、没有等着定的（n 是 0）说谁在评（by，一行）；旧版的宿主不说 by；by 是空的、不是字的当没说：$rby",
    )
    check(
        (0..3).map { ReviewDecision.reply(it) } == listOf(ReviewDecision.Ok, ReviewDecision.Stale, ReviewDecision.Off, ReviewDecision.Off) &&
            ReviewDecision.wait == 15.0,
        "REVIEWED 的那个字节；最多等 15 秒",
    )
    check(
        String(ReviewDecision.payload(true, listOf(3L, 4L, 3L, -1L)), Charsets.UTF_8) == """{"send":true,"ids":[3,4]}""" &&
            String(ReviewDecision.payload(false, emptyList()), Charsets.UTF_8) == """{"send":false,"ids":[]}""",
        "REVIEW_SET：交不交、定的是哪几条（负的、重复的不要；空的是现在等着的全部）",
    )
    check(String(ReviewDecision.anew, Charsets.UTF_8) == """{"anew":true}""", "REVIEW_SET：评审从头开始只说 anew（不带 send）")
    // 会话的说明里的 review（far.rs 的 dir_doc：只给能操作的配对）
    val dirReview = mapOf<String, Any?>(
        "v" to 1L, "machine" to "m", "tool" to "codex", "name" to "个人", "cwd" to "~/notes", "since" to 1L,
        "review" to mapOf("to" to "ChatGPT", "n" to 2L, "items" to listOf(mapOf("id" to 3L, "text" to "改登录"))),
    )
    check(
        dirInfo(dirReview)?.review == Review.of("ChatGPT", 2, listOf(Review.Item(3, "改登录"))) &&
            dirInfo(dirReview + ("access" to "view"))?.review == null &&
            dirInfo(dirReview + ("review" to mapOf("to" to "ChatGPT", "n" to 0L)))?.review == null &&
            dirInfo(dirReview + ("review" to mapOf("to" to "Claude", "n" to 0L, "by" to "ChatGPT")))?.review == Review.of("Claude", 0, emptyList(), "ChatGPT") &&
            dirInfo(dirReview + ("review" to "x"))?.review == null && dirInfo(mapOf("v" to 1L))?.review == null &&
            dirInfo(dirReview + ("v" to 2L)) == null &&
            SessionInfo("m", "codex", "n", "~", 0.0, true, review = Review.of("ChatGPT", 1, emptyList())).review == null,
        "会话的说明里等着定的意见、谁在评：只让看的写了也不算，没有等着的又没说谁在评的、样子不对的当没有",
    )
}

/** 三种工具的会话各请谁评审（宿主的 reviewers，status.rs 的 reviewer_of；MANAGE 的 reviewer 带 `t`：ops.rs 的 Op::parse）：KitTests.kt 在换评审的模型那一项后面调 */
internal fun reviewerToolChecks(macc: String, macc2: String) {
    fun mp(op: ManageOp): String? = op.payload?.let { String(it, Charsets.UTF_8) }
    check(
        mp(ManageOp.Reviewer(macc, "codex")) == """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","t":"codex"}""" &&
            mp(ManageOp.Reviewer(null, "agy")) == """{"v":1,"op":"reviewer","on":false,"t":"agy"}""" &&
            mp(ManageOp.Reviewer(macc, "claude")) == mp(ManageOp.Reviewer(macc)) && mp(ManageOp.Reviewer(null, "claude")) == mp(ManageOp.Reviewer(null)) &&
            mp(ManageOp.Reviewer(macc, "gemini")) == null && mp(ManageOp.Reviewer(null, "")) == null &&
            mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Model("opus"), "agy")) ==
            """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","t":"agy","m":"opus"}""" &&
            mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Fast(true), "x")) == null,
        "MANAGE：哪种工具的会话（Claude Code 的不写 t，和以前一样；认不得的不发）",
    )
    check(
        HostReviewer.tools == HostReviewer.tools("claude") && HostReviewer.tools("codex") == listOf("claude", "agy") &&
            HostReviewer.tools("agy") == listOf("claude", "codex") && HostReviewer.tools("gemini").isEmpty() &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "claude", "id" to macc), "codex") == HostReviewer.Account("claude", macc) &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "agy", "gone" to true), "codex") == HostReviewer.Gone("agy") &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "codex", "id" to macc), "codex") == null &&
            HostReviewer.fromJson(mapOf("on" to true, "tool" to "agy", "id" to macc), "agy") == null,
        "能当评审的是另外两种工具：评不了自己这一种的会话",
    )
    val rnow = 1_800_000_000.0
    val rvs = HostStatus.fromJson(
        mapOf(
            "v" to 1L, "reviewer" to mapOf("on" to true, "tool" to "codex", "id" to macc),
            "reviewers" to mapOf(
                "agy" to mapOf(
                    "on" to true, "tool" to "claude", "id" to macc2, "model" to "opus",
                    "choices" to mapOf("models" to listOf("opus", "sonnet"), "efforts" to listOf("high"), "fast" to true),
                ),
                "claude" to mapOf("on" to true, "tool" to "codex", "id" to macc), "codex" to mapOf("on" to false), "gemini" to mapOf("on" to false),
            ),
        ),
        0.0, rnow,
    )
    val rl = rvs?.reviewers ?: emptyList()
    check(
        rl.map { it.tool } == listOf("claude", "codex", "agy") && rl.getOrNull(0)?.reviewer == HostReviewer.Account("codex", macc) &&
            rl.getOrNull(1)?.reviewer == HostReviewer.Off && rl.getOrNull(2)?.reviewer == HostReviewer.Account("claude", macc2) &&
            rl.getOrNull(2)?.knobs?.models == listOf("opus", "sonnet") && rl.getOrNull(2)?.knobs?.now?.model == "opus" && rl.getOrNull(0)?.knobs == null &&
            rvs?.reviewerBlocks == rl && rvs?.reviewer == HostReviewer.Account("codex", macc),
        "三种工具的会话各请谁：照 claude、codex、agy 的先后，认不得的工具不要：$rl",
    )
    val rvsOdd = HostStatus.fromJson(
        mapOf("v" to 1L, "reviewers" to mapOf("codex" to mapOf("on" to true, "tool" to "codex", "id" to macc), "agy" to "x", "claude" to mapOf("on" to true))),
        0.0, rnow,
    )
    val rvsOld = HostStatus.fromJson(mapOf("v" to 1L, "reviewer" to mapOf("on" to true, "tool" to "agy", "hidden" to true)), 0.0, rnow)
    val none = emptyList<HostToolReviewer>()
    check(
        rvsOdd?.reviewers == none && rvsOdd?.reviewerBlocks == none && HostStatus.fromJson(mapOf("v" to 1L, "reviewers" to "x"), 0.0, rnow)?.reviewers == none &&
            rvsOld?.reviewers == none && rvsOld?.reviewerBlocks == listOf(HostToolReviewer.of("claude", HostReviewer.Hidden("agy"))) &&
            rvsOld?.reviewPerSession == false &&
            HostStatus.fromJson(mapOf("v" to 1L), 0.0, rnow)?.reviewerBlocks == none &&
            HostToolReviewer.of("codex", HostReviewer.Hidden("agy"), rl.getOrNull(2)?.knobs).knobs == null,
        "三种工具的会话各请谁：评自己这一种的、坏的那一项不要；旧版的宿主只有 Claude Code 的会话那一块；看不到的账号没有模型",
    )
    val toolReviews = HostReview.list(
        listOf(
            listOf(
                "c".repeat(16), null, "修登录", "~/w", rnow - 5,
                listOf(listOf("claude", macc2, null, "opus", "high", 0L, 1L, 0L, listOf(listOf(rnow - 5, "o", 0L, 0L)))), "codex",
            ),
            listOf(null, "旧的", null, null, rnow - 9, listOf(listOf("codex", null, null, null, null, 0L, 1L, 0L, emptyList<Any?>())), 7L),
            listOf(null, "空的", null, null, rnow - 9, listOf(listOf("agy", null, null, null, null, 0L, 1L, 0L, emptyList<Any?>())), " "),
            listOf(null, "以前的", null, null, rnow - 9, listOf(listOf("agy", null, null, null, null, 0L, 1L, 0L, emptyList<Any?>()))),
        ),
    )
    check(
        toolReviews.map { it.tool } == listOf("codex", "claude", "claude", "claude") && toolReviews.firstOrNull()?.by?.firstOrNull()?.tool == "claude" &&
            toolReviews.firstOrNull()?.by?.firstOrNull()?.account == macc2 && toolReviews.firstOrNull()?.account == "c".repeat(16),
        "评过的会话是哪种工具的（第 7 样；不是字、空的、没写的是 Claude Code 的），评审可以是 Claude：${toolReviews.map { it.tool }}",
    )
}

/** 账号风控、多账号关联与 30 天封号防连坐墓碑（Risk.kt、Manage.kt、Launch.kt、Status.kt）：和 Swift 的 KitTests 一项对一项 */
internal fun riskChecks(macc: String, macc2: String) {
    fun mp(op: ManageOp): String? = op.payload?.let { String(it, Charsets.UTF_8) }
    check(
        mp(ManageOp.RiskIntercept(true)) == """{"v":1,"op":"risk_set","i":"intercept","on":true}""" &&
            mp(ManageOp.RiskIntercept(false)) == """{"v":1,"op":"risk_set","i":"intercept","on":false}""" &&
            mp(ManageOp.RiskWatch("codex", true)) == """{"v":1,"op":"risk_set","i":"codex","on":true}""" &&
            mp(ManageOp.RiskWatch("claude", false)) == """{"v":1,"op":"risk_set","i":"claude","on":false}""" &&
            mp(ManageOp.RiskWatch("vim", true)) == null &&
            mp(ManageOp.RiskSafeguard(true)) == """{"v":1,"op":"risk_set","i":"safeguard","on":true}""" &&
            mp(ManageOp.RiskSafeguard(false)) == """{"v":1,"op":"risk_set","i":"safeguard","on":false}""" &&
            mp(ManageOp.RiskKnob("cooldown", 5)) == """{"v":1,"op":"risk_set","i":"cooldown","x":5}""" &&
            mp(ManageOp.RiskKnob("quarantine", 0)) == """{"v":1,"op":"risk_set","i":"quarantine","x":0}""" &&
            mp(ManageOp.RiskKnob("unknown", 5)) == null &&
            mp(ManageOp.RiskKnob("travel", -1)) == null &&
            mp(ManageOp.RiskKnob("travel", 10_001)) == null &&
            mp(ManageOp.RiskDefault) == """{"v":1,"op":"risk_set","i":"default"}""" &&
            mp(ManageOp.RiskUnmute(null, null)) == """{"v":1,"op":"risk_unmute"}""" &&
            mp(ManageOp.RiskUnmute("claude", "all")) == """{"v":1,"op":"risk_unmute","k":"claude","n":"all"}""" &&
            mp(ManageOp.RiskUnmute("codex", "9f8e7d6c5b4a3210")) == """{"v":1,"op":"risk_unmute","k":"codex","n":"9f8e7d6c5b4a3210"}""" &&
            mp(ManageOp.RiskUnmute("vim", null)) == null &&
            mp(ManageOp.RiskUnmute("claude", "BAD")) == null &&
            mp(ManageOp.RiskBan(macc)) == """{"v":1,"op":"risk_ban","a":"0011223344556677"}""" &&
            mp(ManageOp.RiskBan("x")) == null &&
            mp(ManageOp.RiskUnbanAccount(macc)) == """{"v":1,"op":"risk_unban","a":"0011223344556677"}""" &&
            mp(ManageOp.RiskUnbanAccount("x")) == null &&
            mp(ManageOp.RiskUnbanTomb("agy", "c0ffee12")) == """{"v":1,"op":"risk_unban","k":"agy","n":"c0ffee12"}""" &&
            mp(ManageOp.RiskUnbanTomb("agy", "xyz")) == null,
        "MANAGE：风控拦截设置、恢复切号提醒、标记封号与撤销墓碑",
    )
    check(
        mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Plan, "ultra")) == """{"v":1,"op":"risk_mark","a":"0011223344556677","i":"plan","m":"ultra"}""" &&
            mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Source, "bought")) == """{"v":1,"op":"risk_mark","a":"0011223344556677","i":"source","m":"bought"}""" &&
            mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Source, "")) == """{"v":1,"op":"risk_mark","a":"0011223344556677","i":"source","m":"default"}""" &&
            mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Team, "this")) == """{"v":1,"op":"risk_mark","a":"0011223344556677","i":"team","m":"this"}""" &&
            mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Team, "")) == """{"v":1,"op":"risk_mark","a":"0011223344556677","i":"team","m":"default"}""" &&
            mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Plan, "own")) == null && mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Plan, "default")) == null &&
            mp(ManageOp.RiskMark(macc, HostCemetery.MarkItem.Team, "unknown")) == null && mp(ManageOp.RiskMark("x", HostCemetery.MarkItem.Plan, "pro")) == null,
        "MANAGE：标记 Claude 账号的套餐、来源",
    )

    fun lp(g: String?): String? = LaunchAsk.payload("01234567", "0123456789abcdef", 80, 24, grant = g)?.let { String(it, Charsets.UTF_8) }
    val confirmJSON =
        """{"v":1,"ok":false,"code":"risk_confirm","text":"命中高危冲突","risk":{"scope":"risk_exit_collision:claude","default":"no","title":"出口撞车",""" +
            """"text":"共用同一节点","how":"建议换节点","choices":[{"grant":"risk_conflict:once","label":"这次照样启动"},{"grant":"bad","label":"无效"}]}}"""
    val badConfirmJSON = """{"v":1,"ok":false,"code":"risk_confirm","text":"缺选项","risk":{"title":"出口撞车","choices":[]}}"""
    check(
        com.cca.remote.kit.LaunchAsk.grantOK("risk_conflict:claude:a1b2c3d4") &&
            !com.cca.remote.kit.LaunchAsk.grantOK("other") &&
            !com.cca.remote.kit.LaunchAsk.grantOK("risk_conflict bad") &&
            lp("risk_conflict:once") == """{"v":1,"t":"01234567","h":"0123456789abcdef","c":80,"r":24,"g":"risk_conflict:once"}""" &&
            lp("bad") == null &&
            com.cca.remote.kit.LaunchResult.parse(utf8(confirmJSON)) == com.cca.remote.kit.LaunchResult.RiskConfirm(
                com.cca.remote.kit.LaunchRiskPrompt(
                    scope = "risk_exit_collision:claude", defaultPick = "no", title = "出口撞车", text = "共用同一节点", how = "建议换节点",
                    choices = listOf(com.cca.remote.kit.LaunchRiskPrompt.Choice("risk_conflict:once", "这次照样启动")),
                ),
            ) &&
            com.cca.remote.kit.LaunchResult.parse(utf8(badConfirmJSON)) == com.cca.remote.kit.LaunchResult.Refused("risk_confirm", "缺选项"),
        "LAUNCH / LAUNCHED：风控一次性授权与 risk_confirm 确认单",
    )

    val rsHost = HostStatus.fromJson(
        mapOf(
            "v" to 1L, "machine" to "m",
            "risk_settings" to mapOf(
                "intercept" to mapOf("value" to true, "default" to true),
                "cooldown" to mapOf("value" to 10L, "default" to 5L, "max" to 1440L, "choices" to listOf(0L, 5L, 10L, 30L, 9999L)),
                "travel" to mapOf("value" to 60L, "default" to 60L, "max" to 1440L, "choices" to listOf(0L, 30L, 60L)),
                "quarantine" to mapOf("value" to 48L, "default" to 48L, "max" to 720L, "choices" to listOf(0L, 24L, 48L)),
            ),
        ),
        0.0, 0.0,
    )?.riskSettings
    check(
        rsHost?.intercept == com.cca.remote.kit.HostRiskSettings.BoolItem(true, true) &&
            rsHost.shown == listOf("cooldown", "travel", "quarantine") &&
            rsHost.isCustom &&
            rsHost.items["cooldown"]?.options(12) == listOf(0, 5, 10, 12, 30) &&
            HostStatus.fromJson(mapOf("v" to 1L, "machine" to "m", "risk_settings" to mapOf("cooldown" to mapOf("value" to 5L, "default" to 5L))), 0.0, 0.0)?.riskSettings == null,
        "HostStatus.riskSettings：启动前风控拦截策略",
    )
    // 哪种工具查：新版的 cca 一种工具一项（默认只有 Claude）；旧版的没有，三种都查、没有开关
    val on = mapOf("value" to true, "default" to true)
    val off = mapOf("value" to false, "default" to false)
    val rsWatch = com.cca.remote.kit.HostRiskSettings.fromJson(
        mapOf("intercept" to on, "claude" to on, "codex" to off, "agy" to mapOf("value" to true, "default" to false), "vim" to on),
    )
    check(
        rsWatch?.watchable == listOf("claude", "codex", "agy") && rsWatch.watches("claude") && !rsWatch.watches("codex") &&
            rsWatch.watches("agy") && rsWatch.isCustom &&
            com.cca.remote.kit.HostRiskSettings.fromJson(mapOf("intercept" to on, "claude" to on, "codex" to off, "agy" to off))?.isCustom == false &&
            rsHost?.watchable == emptyList<String>() && rsHost.watches("codex"),
        "HostRiskSettings.watch：哪种工具的账号查",
    )
    // 触发 SafeGuard 以后提不提醒：旧版的没有这一项、没有开关
    fun warns(x: Any?) = com.cca.remote.kit.HostRiskSettings.fromJson(mapOf("intercept" to off, "safeguard" to x))
    check(
        warns(on)?.safeguard == com.cca.remote.kit.HostRiskSettings.BoolItem(true, true) && warns(on)?.isCustom == false &&
            warns(mapOf("value" to false, "default" to true))?.isCustom == true && rsWatch?.safeguard == null && warns("x") != null && warns("x")?.safeguard == null,
        "HostRiskSettings.safeguard：触发 SafeGuard 以后提不提醒",
    )

    val ar = AccountStatus.fromJson(
        mapOf(
            "id" to macc, "tool" to "claude", "name" to "a",
            "risk" to mapOf(
                "score" to 85L, "level" to "high", "banned" to false, "hard" to true, "cluster" to true, "max_link" to 78L,
                "glance" to "疑似封禁 · 85分",
                "suspect" to mapOf("code" to "oauth_hold", "detail" to "OAuthAccountOnHoldError", "at" to 1794000100.0),
                "factors" to listOf(
                    mapOf("code" to "exit_collision", "cat" to "env", "pts" to 45L, "hard" to true, "title" to "同工具共用出口", "advice" to "更换独立节点"),
                ),
                "linked" to listOf(mapOf("name" to "备用", "pct" to 78L, "high" to true, "summary" to "共用静态出口")),
            ),
        ),
    )?.risk
    check(
        ar?.score == 85 && ar.level == com.cca.remote.kit.AccountRisk.Level.High && !ar.banned && ar.hardConflict && ar.highCluster &&
            ar.maxLinkPct == 78 && ar.glance == "疑似封禁 · 85分" && ar.needsWarning &&
            ar.suspect == com.cca.remote.kit.AccountRisk.Suspect("oauth_hold", "OAuthAccountOnHoldError", 1794000100.0) &&
            ar.factors == listOf(com.cca.remote.kit.AccountRisk.Factor("exit_collision", "env", 45, true, "同工具共用出口", "更换独立节点")) &&
            ar.linked == listOf(com.cca.remote.kit.AccountRisk.Linked("备用", 78, true, "共用静态出口")) &&
            AccountStatus.fromJson(mapOf("id" to macc, "tool" to "claude", "name" to "a", "risk" to mapOf("score" to 10L, "level" to "weird")))?.risk == null,
        "AccountStatus.risk：单号风控评估与疑似封禁特征",
    )

    val hr = HostStatus.fromJson(
        mapOf(
            "v" to 1L, "machine" to "m",
            "risk" to mapOf(
                "tools" to mapOf(
                    "claude" to mapOf(
                        "custom" to 2L,
                        "edges" to listOf(
                            mapOf(
                                "a" to macc, "b" to macc2, "a_name" to "主力", "b_name" to "备用", "pct" to 78L, "high" to true,
                                "reasons" to listOf(mapOf("code" to "same_exit", "pct" to 78L, "text" to "共用同一出口节点")),
                            ),
                            mapOf("a" to macc, "b" to macc, "pct" to 50L),
                        ),
                        "clusters" to listOf(
                            mapOf("ids" to listOf(macc, macc2, macc), "names" to listOf("主力", "备用")),
                            mapOf("ids" to listOf(macc), "names" to listOf("单号")),
                        ),
                        "tombstones" to listOf(
                            mapOf("id" to "C0FFEE1234567890", "hint" to "死号A", "by" to "mini", "exits" to 2L, "repos" to 1L, "banned" to 1794000000.0, "expires" to 1796592000.0),
                            mapOf("id" to "bad", "hint" to "坏编号"),
                        ),
                        "muted" to listOf(
                            mapOf("repo" to "9F8E7D6C5B4A3210", "label" to "docs", "at" to 1794000200.0),
                            mapOf("repo" to "all", "label" to "全部"),
                        ),
                    ),
                    "vim" to mapOf("custom" to 1L),
                ),
            ),
        ),
        0.0, 0.0,
    )?.risk
    check(
        hr?.highClusters == 1 && hr.activeTombstones == 1 && hr.tools["vim"] == null &&
            hr.tools["claude"]?.customItems == 2 &&
            hr.tools["claude"]?.edges?.size == 1 && hr.tools["claude"]?.edges?.firstOrNull()?.pct == 78 &&
            hr.tools["claude"]?.clusters == listOf(com.cca.remote.kit.HostRisk.Cluster(listOf(macc, macc2), listOf("主力", "备用"))) &&
            hr.tools["claude"]?.tombstones?.firstOrNull()?.id == "c0ffee1234567890" && hr.tools["claude"]?.tombstones?.firstOrNull()?.shortID == "c0ffee12" &&
            hr.tools["claude"]?.mutedRepos == listOf(com.cca.remote.kit.HostRisk.MutedRepo("9f8e7d6c5b4a3210", "docs", 1794000200.0)) &&
            com.cca.remote.kit.HostRisk.tombIDOK("c0ffee12") && !com.cca.remote.kit.HostRisk.tombIDOK("c0f") &&
            com.cca.remote.kit.HostRisk.repoOK("all") && !com.cca.remote.kit.HostRisk.repoOK("ALL"),
        "HostStatus.risk：多账号关联图谱、30 天封号墓碑与已豁免仓库",
    )

    val cm = HostStatus.fromJson(
        mapOf(
            "v" to 1L, "machine" to "m",
            "cemetery" to mapOf(
                "total" to 6L, "active_n" to 2L, "banned_n" to 3L, "retired_n" to 1L, "unknown_n" to 1L,
                "early_n" to 1L, "early_pct" to 50.0, "s48h" to 75.0, "s7d" to 75.0, "s14d" to 50.0, "s30d" to null,
                "median" to 450000L, "shortest" to 36000L, "longest" to 864000L, "cents" to 176320L, "avg_cents" to 88160L, "reqs" to 8530L,
                "buckets" to listOf(mapOf("id" to "under_48h", "label" to "48 小时内", "banned" to 1L, "active" to 1L)),
                "curve" to listOf(listOf(36000L, 75.0), listOf(864000L, 50.0), listOf(900000L), listOf("x", 40.0), listOf(950000L, 140.0)),
                "plans" to listOf(
                    mapOf("id" to "pro", "label" to "Pro", "total" to 1L, "retired_n" to 1L, "s48h" to 100.0),
                    mapOf(
                        "id" to "max", "label" to "Max", "total" to 1L, "banned_n" to 1L, "s48h" to 100.0, "s7d" to 100.0, "s14d" to 0.0,
                        "curve" to listOf(listOf(864000L, 0.0)), "median" to 864000L, "cents" to 112040L,
                    ),
                    mapOf(
                        "id" to "ultra", "label" to "Ultra", "total" to 2L, "active_n" to 1L, "banned_n" to 1L, "early_n" to 1L, "early_pct" to 100.0, "s48h" to 50.0,
                        "curve" to listOf(listOf(36000L, 50.0)),
                    ),
                    mapOf("label" to "没有编号"),
                    mapOf("id" to "unknown", "label" to "没标记", "total" to 2L, "active_n" to 1L, "banned_n" to 1L, "unknown_n" to 1L),
                ),
                "sources" to listOf(
                    mapOf("id" to "own", "label" to "自养", "total" to 2L), mapOf("id" to "bought", "label" to "外采", "total" to 1L),
                    mapOf("id" to "unknown", "label" to "没标记", "total" to 3L),
                ),
                "active" to listOf(
                    mapOf(
                        "id" to macc, "name" to "工作", "plan" to "Ultra", "plan_tier" to "premium", "plan_group" to "ultra", "source" to "own",
                        "node" to "US-B", "born" to 1790000000.0, "cents" to 138536L, "reqs" to 6304L,
                    ),
                    mapOf("id" to macc2, "name" to "备用", "plan" to "", "plan_tier" to "", "node" to "", "early" to true),
                    mapOf("id" to "不是编号", "name" to "无效"),
                ),
                "tombs" to listOf(
                    mapOf(
                        "id" to "c0ffee1234567890", "tomb_id" to "deadbeef", "status" to "banned", "reason" to "官方提示账号已停用",
                        "name" to "主力二号", "plan" to "Ultra", "plan_tier" to "premium", "plan_group" to "ultra", "plan_marked" to true,
                        "source" to "bought", "node" to "US-Burn",
                        "born" to 1793900000.0, "end" to 1793936000.0, "life" to 36000L, "early" to true, "cents" to 64280L, "reqs" to 3120L, "protected" to true,
                    ),
                    mapOf(
                        "id" to "1122334455667788", "status" to "banned", "reason" to "在「mini」上标记", "name" to "书房-1", "plan" to "Max", "plan_tier" to "advanced",
                        "plan_group" to "max",
                        "node" to "US-B", "born" to 1792400000.0, "end" to 1793264000.0, "life" to 864000L, "cents" to 112040L, "reqs" to 5410L,
                    ),
                    mapOf(
                        "id" to "2233445566778899", "status" to "banned", "reason" to "", "name" to "w***", "plan" to "", "plan_tier" to "", "node" to "",
                        "end" to 1793800000.0, "team" to "unknown",
                    ),
                    mapOf("id" to "bad@email", "name" to "无效"),
                ),
                "retired" to listOf(
                    mapOf(
                        "id" to "3344556677889900", "status" to "parked", "reason" to "已移出账号列表，登录信息还留着", "name" to "书房-2", "plan" to "Pro",
                        "plan_tier" to "standard", "plan_group" to "pro", "source" to "own", "node" to "US-C", "born" to 1793000000.0, "end" to 1793500000.0, "life" to 500000L, "cents" to 990L, "reqs" to 12L,
                        "team" to "this",
                    ),
                    mapOf("id" to "4455667788990011", "status" to "removed", "name" to "书房-3", "team" to "以后的写法"),
                ),
            ),
        ),
        0.0, 0.0,
    )?.cemetery
    fun order(o: HostCemetery.SortOrder) = cm?.sortedTombs(o)?.map { it.name }
    val cs = cm?.stats
    check(
        cm != null && cs != null && cs.totalAccounts == 6 && cs.activeAccounts == 2 && cs.bannedAccounts == 3 && cs.retiredAccounts == 1 && cs.unknownAccounts == 1 &&
            cs.earlyAccounts == 1 && cs.earlyPct == 50.0 && cs.survival14dPct == 50.0 && cs.survival30dPct == null &&
            cs.medianLifespanSecs == 450000 && cs.bannedCents == 176320 && cs.bannedAverageCents == 88160 && cs.bannedRequests == 8530 &&
            cm.buckets == listOf(HostCemetery.Bucket("under_48h", "48 小时内", 1, 1)) &&
            cm.active.map { it.id } == listOf(macc, macc2) && cm.active.first().bornEpoch == 1790000000.0 && !cm.active.first().under48h &&
            cm.active.last().bornEpoch == null && cm.active.last().under48h && cm.active.last().requests == 0 &&
            cm.tombs.first().tombstoneID == "deadbeef" && cm.tombs.first().protected && cm.tombs.first().lifespanSecs == 36000 &&
            cm.tombs.last().lifespanSecs == null && cm.tombs.last().tombstoneID == null && !cm.tombs.last().protected &&
            cm.retired.map { it.status } == listOf("parked", "removed") &&
            order(HostCemetery.SortOrder.Recent) == listOf("主力二号", "w***", "书房-1") &&
            order(HostCemetery.SortOrder.Shortest) == listOf("主力二号", "书房-1", "w***") &&
            order(HostCemetery.SortOrder.Longest) == listOf("书房-1", "主力二号", "w***") &&
            order(HostCemetery.SortOrder.Cents) == listOf("书房-1", "主力二号", "w***") &&
            HostStatus.fromJson(mapOf("v" to 1L, "machine" to "m", "cemetery" to mapOf("total" to 0L, "active_n" to 0L)), 0.0, 0.0)?.cemetery == null,
        "HostStatus.cemetery：Claude 墓碑：三个列表、说不出用了多久的、几种先后",
    )
    fun group(axis: HostCemetery.Axis, id: String) = cm?.groups(axis)?.firstOrNull { it.id == id }?.let { cm.only(it, axis) }
    val byPlan = HostCemetery.Axis.Plan
    val bySource = HostCemetery.Axis.Source
    val old = HostStatus.fromJson(
        mapOf("v" to 1L, "machine" to "m", "cemetery" to mapOf("total" to 1L, "active_n" to 1L, "active" to listOf(mapOf("id" to macc, "name" to "工作", "plan" to "Max")))),
        0.0, 0.0,
    )?.cemetery
    check(
        cm != null && cs != null && cs.curve == listOf(HostCemetery.Drop(36000.0, 75.0), HostCemetery.Drop(864000.0, 50.0)) && cs.rates == listOf(75.0, 75.0, 50.0, null) && cm.grouped &&
            cm.plans.map { it.label } == listOf("Pro", "Max", "Ultra", "没标记") && cm.sources.map { it.id } == listOf("own", "bought", "unknown") &&
            cm.plans[1].stats.survival14dPct == 0.0 && cm.plans[1].stats.survival30dPct == null && cm.plans[1].stats.curve == listOf(HostCemetery.Drop(864000.0, 0.0)) &&
            cm.active.map { it.planGroup } == listOf("ultra", "unknown") && cm.active.map { it.source } == listOf("own", "unknown") &&
            cm.active.map { it.planMarkable } == listOf(false, true) &&
            cm.tombs.map { it.planMarked } == listOf(true, false, false) && cm.tombs.map { it.source } == listOf("bought", "unknown", "unknown") &&
            group(byPlan, "ultra")?.active?.map { it.name } == listOf("工作") && group(byPlan, "ultra")?.tombs?.map { it.name } == listOf("主力二号") &&
            group(byPlan, "ultra")?.retired?.isEmpty() == true && group(byPlan, "ultra")?.stats?.bannedAccounts == 1 &&
            group(bySource, "own")?.retired?.map { it.name } == listOf("书房-2") && group(bySource, "unknown")?.tombs?.size == 2 &&
            old?.grouped == false && old.stats.curve.isEmpty() && old.active.first().planGroup == "unknown",
        "HostStatus.cemetery：存活率的曲线、按套餐和按来源分的几组、人标的套餐和来源",
    )
    check(
        cm != null && cm.tombs.map { it.team } == listOf(null, null, HostCemetery.TeamPick.Unknown) && cm.retired.map { it.team } == listOf(HostCemetery.TeamPick.This, null) &&
            cm.teamless == 1 && old?.teamless == 0 &&
            HostCemetery.MarkItem.entries.map { it.choices } == listOf(listOf("pro", "max", "ultra"), listOf("own", "bought"), listOf("this")),
        "HostStatus.cemetery：不知道来自哪个 Team 的",
    )
}
