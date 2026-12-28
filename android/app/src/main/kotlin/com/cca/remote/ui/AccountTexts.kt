// 账号的几页（总览、账号页、用量统计）上的字（ios/App/Texts.swift 里的同名几个）：说法照 iPhone 的（iPhone 照 Mac App），照实说、不用比喻；
// 改了这里对着 iPhone 的同名函数看（.claude/rules/android-app.md）。写成 Texts 的扩展：用的时候和 iPhone 一样是 Texts.xxx
package com.cca.remote.ui

import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountFingerprintBusy
import com.cca.remote.kit.AccountRisk
import com.cca.remote.kit.AccountSafeguard
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.AccountTeamAlias
import com.cca.remote.kit.AccountUsage
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostFpThreshold
import com.cca.remote.kit.HostProblem
import com.cca.remote.kit.HostRisk
import com.cca.remote.kit.HostRiskSettings
import com.cca.remote.kit.HostSessionLimits
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ModelWindow
import com.cca.remote.kit.ResetCredits
import com.cca.remote.kit.SafeguardCounts
import com.cca.remote.kit.SafeguardText
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.UsageWeek
import com.cca.remote.kit.UsageWeeksSummary
import com.cca.remote.kit.UsageWindow
import com.cca.remote.kit.UseFirst
import com.cca.remote.kit.roundAway
import com.cca.remote.model.AccountCensus
import com.cca.remote.model.AccountFlag
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.RiskMode
import com.cca.remote.model.riskHigh
import java.time.Instant
import java.time.ZoneId

private fun localDate(epoch: Double, zone: ZoneId = ZoneId.systemDefault()) = Instant.ofEpochMilli((epoch * 1000).toLong()).atZone(zone).toLocalDate()

/** 账号是哪个工具的：总览上面的工具切换、页头那一句（和 Mac App 侧栏的工具切换一样叫法：Claude、ChatGPT、Gemini） */
fun Texts.toolName(tool: String): String =
    when (tool) {
        "claude" -> "Claude"
        "codex" -> "ChatGPT"
        "agy" -> "Gemini"
        else -> tool
    }

/** 百分比：四舍五入到整数（iPhone 的 GlanceText.percent） */
fun Texts.percent(p: Double): String = roundAway(p).toLong().toString() + "%"

/** 读屏念的套餐：「Ultra 套餐」。套餐照 cca 给的原名（Pro、Max、Plus……），档位不起中文的叫法：界面上靠徽记的样子区分 */
fun Texts.planName(plan: String): String = "$plan 套餐"

/** 工具的桌面 App 的叫法（Mac App 的 appLabel 没有 cca 给的名字时的那几个；iPhone 的在 CostTexts.swift） */
fun Texts.appLabel(tool: String): String = if (tool == "codex") "ChatGPT App" else if (tool == "agy") "Antigravity App" else "Claude App"

/** 那台电脑上为什么用不了（Mac App 的 Texts.canWhy 里手机上说的那两样：没装桌面 App、没装这个工具的命令） */
fun Texts.canWhy(code: String, tool: String): String =
    when (code) {
        "app_missing" -> "那台电脑上未安装 " + appLabel(tool)
        "tool_missing" -> "那台电脑上未安装 " + (if (tool.isEmpty() || tool == "claude") "claude" else tool) + " 命令"
        else -> "那台电脑上暂不可用"
    }

/**
 * 总览页顶上那一行（Mac App 的 officeSummary）：列着的这些账号（这个工具的，筛着套餐时只算这个套餐的）
 * 「4 个 Claude 账号 · 1 个在用 · 2 个空闲 · 1 个登录失效」（0 的不写）
 */
fun Texts.census(c: AccountCensus, tool: String): String {
    if (c.total == 0) return "还没有账号"
    val rest = listOf(
        c.working to "在用", c.idle to "空闲", c.resting to "额度用完", c.absent to "未登录", c.wrongPerson to "账号不符",
        c.expired to "登录失效", c.unwell to "有问题",
    )
    return (listOf(c.total.toString() + " 个 " + toolName(tool) + " 账号") + rest.filter { it.first > 0 }.map { it.first.toString() + " 个" + it.second })
        .joinToString(" · ")
}

/**
 * 「总览」一台电脑下面那一句（iPhone 的 Texts.accountsElsewhere）：它放上来的这个工具（这个套餐）的账号里，有几个在别的电脑下面列着
 * （几台电脑上的同一个账号只列一次，Pages.overview）；only：这台电脑下面一个也没列
 */
fun Texts.accountsElsewhere(n: Int, only: Boolean): String =
    (if (only) "这台电脑上的 $n 个账号" else "另有 $n 个账号") + "已在其他电脑下显示（几台电脑上的同一个账号只显示一次）"

private fun commandPrefix(tool: String): String = if (tool == "codex") "cca codex" else if (tool == "agy") "cca agy" else "cca"

private val shellSpecial: Set<Char> = ("'" + '"' + '\\' + '$' + '`' + "!&|;<>()*?[]{}#~").toSet()

/** 命令里的一个词：带空格、引号这些 shell 认的字符的加上单引号 */
private fun shellWord(s: String): String {
    if (s.none { it.isWhitespace() || it in shellSpecial }) return s
    return "'" + s.replace("'", "'\\''") + "'"
}

/** 在那台电脑上检测这个账号的出口的命令（Mac App 的「检测出口」「检测连接」跑的就是它） */
fun Texts.checkCommand(a: AccountStatus): String = commandPrefix(a.tool) + " check " + shellWord(nonEmpty(a.name) ?: "账号")

/** 在那台电脑上用这个账号开一个会话的命令 */
fun Texts.launchCommand(a: AccountStatus): String = commandPrefix(a.tool) + " " + shellWord("@" + (nonEmpty(a.name) ?: "账号"))

/** 在那台电脑上登录、重新登录这个账号的命令（Mac App 的「登录…」「重新登录…」在终端里跑的就是它；cca login 认别名） */
fun Texts.loginCommand(a: AccountStatus): String = commandPrefix(a.tool) + " login " + shellWord(nonEmpty(a.name) ?: "账号")

/** 什么时候过期（重置额度的机会）：「11 月 20 日过期」，一天以内写还有多久（「5 小时 3 分后过期」） */
fun Texts.expiryText(epoch: Double, now: Double): String {
    if (epoch <= now) return "已过期"
    if (epoch - now < 86400) return span(epoch - now) + "后过期"
    return dayText(epoch, now) + "过期"
}

/** 头条之外的小事（卡片右上角的标记），照 Diagnosis 的先后（Mac App 的 Texts.flags） */
fun Texts.flags(fs: List<AccountFlag>, tool: String): List<String> =
    fs.map { f ->
        when (f) {
            AccountFlag.NearLimit -> "额度即将用完"
            AccountFlag.NoApp -> "未安装 " + appLabel(tool)
            AccountFlag.LowPurity -> "出口 IP 的纯净度偏低"
            AccountFlag.Leak -> "DNS 或 WebRTC 可能泄露"
            AccountFlag.NeverChecked -> "尚未检测出口"
        }
    }

/**
 * 用量是什么时候、在哪查的（账号页「用量」那一节，和 Mac App 的 Texts.usageFreshness 一样）：10 分钟内查到的写「3 分钟前查询」，否则
 * 「缓存，2 小时前更新」；同一个 Team 里别的设备查到、同步过来的「3 分钟前在 mini 上查询」；过时了的前面加一句「数据已经过时」。
 * second：是不是刚查的
 */
fun Texts.freshness(u: AccountUsage, now: Double): Pair<String, Boolean> {
    val ago = u.fetchedEpoch?.let { agoPhrase(now - it) }
    val fresh = u.isFresh(now)
    u.by?.let { by -> return ((if (u.stale) "数据已经过时，" else "") + (ago ?: "") + "在 " + by + " 上查询") to fresh }
    if (fresh) return ((ago ?: "刚刚") + "查询") to true
    return ((if (u.stale) "数据已经过时" else "缓存") + (ago?.let { "，" + it + "更新" } ?: "")) to false
}

/** 那台电脑上没登录的 Team 账号，还没有用量时：接在原因后面（Mac App 的 Texts.usageWillSync） */
val Texts.usageWillSync: String get() = "；Team 里别的设备查询后会显示在这里。"

/** 「刷新用量」读屏念的说明：那台电脑上没登录它，从 Team 拿别的设备查到的（Mac App 的 Texts.usageFromTeamHelp） */
val Texts.usageFromTeamHint: String get() = "请电脑从 Team 获取别的设备最近查到的用量"

/** 出口检测的结果（Mac App 的 Texts.healthResult） */
fun Texts.healthResult(r: String, region: String?): String =
    when (r) {
        "ok" -> "出口正常"
        "low_purity" -> "纯净度偏低"
        "restricted" -> nonEmpty(region)?.let { "出口位于不支持的地区（$it）" } ?: "出口位于不支持的地区"
        "no_exit" -> "无法获取出口 IP"
        "no_score" -> "检测网站未给出评分"
        "port_closed" -> "端口无法连接"
        "api_ok" -> "接口连接正常"
        "api_unreachable" -> "接口无法连接"
        else -> "检测结果未知"
    }

/**
 * 那台电脑上 cca 报的问题（Mac App 页顶的提示条，说法照它：账号表校验不过、共享设置里有会盖掉账号代理 / 接口 / 凭证的项、
 * 文件读不了、后台刷新用量要同意 / 没查成、内置代理停了）。账号表校验的说明、失败的原因里有账号表的键、路径，电脑不放上来；
 * 改要在电脑上改（写上命令、点哪个）
 */
fun Texts.hostProblem(p: HostProblem): String {
    val product = p.tool?.let { toolName(it) }
    val lead = product?.let { "$it：" } ?: ""
    return when (p.code) {
        "table_invalid" ->
            if (product == null) "账号表有错误" else product + " 的账号表校验未通过：启动账号会失败。请在电脑上编辑账号表（" + commandPrefix(p.tool ?: "") + " edit）。"
        "settings_problems" ->
            (p.tool?.let { cliProduct(it) } ?: "cca") + " 的共享设置中有会覆盖账号代理、接口或凭证的项" +
                (if (p.items.isEmpty()) "" else "（" + p.items.joinToString("、") + "）") + "。启动账号前 cca 会检查，可能需要先在电脑的终端中处理。"
        "config_unreadable" -> lead + "无法读取 cca 的设置"
        "table_unreadable" -> lead + "无法读取账号表"
        "account_unreadable" -> lead + "无法读取账号的登录状态（按未登录处理）"
        "usage_consent" -> "刷新 " + (product ?: "cca") + " 的用量需要你的同意：请在电脑上的 cca App 里点「现在刷新」。"
        "usage_failed" -> "后台刷新 " + (product ?: "cca") + " 的用量失败：可以在电脑上的 cca App 里点「重试」查看原因。"
        "core_down" -> "内置代理停了，稍后自动重启。"
        "update_token" ->
            "私有版收不到更新：GitHub 不认那台电脑存着的令牌（过期了、被撤销了，或者没有读私有仓库的权限），或者还没有令牌。" +
                "请在电脑上的 cca App 的设置里点「重新输入令牌…」（或在终端运行 cca update private --token）；也可以在那里换回公开版。"
        else -> lead + "cca 报告了一个问题"
    }
}

/**
 * 那台电脑上的 cca 有新版本（Mac App 页顶的 UpdateBanner：「cca 有新版本 X」「cca 有新的测试版 X」「cca 有新的私有版 X」）：更新要在电脑上做。
 * 电脑只放同一种的（私有版上只说私有版的，status.rs 的 update_in）
 */
fun Texts.hostUpdate(v: String): String {
    val beta = v.contains("-beta.")
    return (if (isPrivateVersion(v)) "cca 有新的私有版 $v" else if (beta) "cca 有新的测试版 $v" else "cca 有新版本 $v") +
        "：请在电脑上的 cca App 里点「更新并重新打开」（或在终端运行 cca update" + (if (beta) " $v" else "") + "）。"
}

/** DNS / WebRTC 的泄露检测（Mac App 的 Texts.leak） */
fun Texts.leak(s: String?, what: String): String =
    when (s) {
        "ok" -> "$what 正常"
        "leak" -> "$what 有泄露风险"
        "note" -> "$what 有提示"
        "failed" -> "$what 检测失败"
        null -> "$what 未检测"
        else -> "$what 未知"
    }

/**
 * 分模型的每周额度下面那句话（Mac App 的 Texts.modelShare）：「Fable 最多可用本周额度的 50%，已用 9%」；它那份用完了：
 * 「Fable 的额度已用完，其他模型还能用本周剩余的 49%」；cca 没认出份额时只说它单独计算额度
 */
fun Texts.modelShare(m: ModelWindow, weekly: UsageWindow?): String {
    val name = nonEmpty(m.name) ?: "这个模型"
    val allowance = m.allowancePercentOfWeekly ?: return "$name 单独计算额度"
    if (!m.window.reset && (m.window.utilization ?: 0.0) >= 100) {
        val left = weekly?.let { w -> if (w.reset) null else w.utilization?.let { 100 - roundAway(it) } }
        return "$name 的额度已用完" + (left?.let { if (it > 0) "，其他模型还能用本周剩余的 " + percent(it) else null } ?: "")
    }
    return "$name 最多可用本周额度的 " + percent(allowance) + (m.usedPercentOfWeekly?.let { "，已用 " + percent(it) } ?: "")
}

/** 一个问题的说法（brief：卡片上的短的；账号页上登录失效多说一句） */
fun Texts.trouble(t: AccountTrouble, now: Double, brief: Boolean = true): String =
    when (t) {
        AccountTrouble.LoggedOut -> "未登录"
        AccountTrouble.WrongAccount -> "登录的不是这个账号"
        AccountTrouble.Expired -> if (brief) "登录已失效" else "登录已失效，请在电脑上重新登录"
        AccountTrouble.PortClosed -> "端口无法连接"
        AccountTrouble.WrongNode -> "节点选错了"
        is AccountTrouble.Exit -> healthResult(t.result, t.region)
        is AccountTrouble.UsedUp -> "额度已用完" + (t.until?.let { "，" + UsageText.backAt(it, now) } ?: "")
    }

/** 一个账号的那句话（Mac App 的 Texts.mood）：在用时有问题，问题跟在后面（「在用 · 额度已用完，16:00 恢复」） */
fun Texts.mood(m: AccountMood, now: Double, brief: Boolean = true): String {
    val problem = m.trouble?.let { trouble(it, now, brief) }
    if (m.busy) return "在用" + (problem?.let { " · $it" } ?: "")
    return problem ?: "空闲"
}

/** Claude Code 记下的套餐过时了（Mac App 的 Texts.outdatedLoginPlan） */
fun Texts.outdatedLoginPlan(old: String, current: String): String =
    "Claude Code 记录的套餐仍是 $old" + (nonEmpty(current)?.let { "，账号现在是 $it" } ?: "")

/** 还能重置几次额度（Codex）：「还能重置额度 2 次 · 最早一次 11 月 24 日过期」（只有一次时不说最早） */
fun Texts.resetCredits(rc: ResetCredits, now: Double): String {
    val n = rc.availableCount ?: 0L
    var s = "还能重置额度 $n 次"
    val e = rc.nextExpiresEpoch
    if (n > 0 && e != null) s += " · " + (if (n > 1) "最早一次 " else "") + expiryText(e, now)
    return s
}

/** 重置时间：一天以内写还有多久（2 小时 13 分后重置），再远写星期几、几点（周二 09:00 重置） */
fun Texts.resetText(epoch: Double, now: Double): String {
    if (epoch <= now) return "已重置"
    if (epoch - now < 86400) return span(epoch - now) + "后重置"
    return UsageText.weekdayTime(epoch) + " 重置"
}

/** 「恢复默认别名」：几个 Team 都给了别名时一个 Team 那一项下面的一行（和电脑上的 cca 问用哪个 Team 时一样） */
fun Texts.teamAliasNote(t: AccountTeamAlias): String =
    "别名 " + t.alias + (if (t.same) "（现在用的就是它）" else "") + (if (t.locked) "，管理员锁定了别名" else "")

/** 「恢复默认别名」：只有一个 Team 给了别名时那一项下面的一行（改回谁给的什么） */
fun Texts.teamAliasOne(t: AccountTeamAlias): String =
    "「" + t.name + "」给的 " + t.alias + (if (t.same) "（现在用的就是它）" else "") + (if (t.locked) "，管理员锁定了别名" else "")

/** 按 Team 筛的一项（Mac App 的 Texts.teamFilter） */
fun Texts.teamPick(p: AccountShelf.TeamPick): String =
    when (p) {
        AccountShelf.TeamPick.All -> "全部账号"
        is AccountShelf.TeamPick.Team -> p.name
        AccountShelf.TeamPick.Outside -> "不在 Team 里的"
    }

/** 查用量没成的原因码（PROTOCOL 3.1 的 error_code）→ 一句话（和 Mac App 的 Texts.usageError 一样） */
fun Texts.usageError(code: String): String =
    when (code) {
        "login" -> "未登录"
        "mismatch" -> "登录的不是这个账号"
        "noclient" -> "没有安装对应的命令"
        "route" -> "没有可用的出口"
        "port" -> "端口无法连接"
        "region" -> "出口位于不支持的地区"
        "trace" -> "无法检测出口"
        "unsupported" -> "当前版本不支持查询用量"
        "timeout" -> "查询超时"
        "nolimits" -> "未获取到用量数据"
        "auth" -> "登录已失效"
        else -> "查询失败"
    }

/** 建议先用（cca 给的 use_first）：「本周额度还剩 59%，明天 19:55 重置，建议先用这个账号」 */
fun Texts.useFirst(f: UseFirst, now: Double): String =
    "本周额度还剩 " + f.leftPercent + "%，" + UsageText.backTime(f.untilEpoch, now, today = "今天 ") + " 重置，建议先用这个账号"

/** 「11 月 6 日–13 日」、「10 月 30 日–11 月 6 日」 */
fun Texts.weekRange(w: UsageWeek, now: Double): String {
    val a = localDate(w.startEpoch)
    val b = localDate(w.endEpoch)
    val start = dayText(w.startEpoch, now)
    if (a.year == b.year && a.monthValue == b.monthValue) return start + "–" + b.dayOfMonth + " 日"
    return start + "–" + dayText(w.endEpoch, now)
}

/** 一周的细节（点了那根柱子、读屏）：「11 月 6 日–13 日：用了 87%，期间重置过 1 次」；还没过完的这一周：「本周已用 20%，周四 10:00 重置」 */
fun Texts.weekDetail(w: UsageWeek, now: Double): String {
    val resets = if (w.resets > 0) "期间重置过 " + w.resets + " 次" else null
    if (w.current) return "本周已用 " + percent(w.usedPercent) + (resets?.let { "（$it）" } ?: "") + "，" + resetText(w.endEpoch, now)
    return weekRange(w, now) + "：用了 " + percent(w.usedPercent) + (resets?.let { "，$it" } ?: "") +
        (if (w.partial) "；最后一天没有数据，实际可能更多" else "")
}

/** 柱子下面的日期：这一周从哪天开始（「11/6」）；还没过完的写「本周」 */
fun Texts.weekLabel(w: UsageWeek): String {
    if (w.current) return "本周"
    val d = localDate(w.startEpoch)
    return d.monthValue.toString() + "/" + d.dayOfMonth
}

/** 「从 11 月 11 日开始记录」 */
fun Texts.weeksSince(epoch: Double, now: Double): String = "从 " + dayText(epoch, now) + "开始记录"

/** 「8 周平均用了 63% · 2 周用完 · 3 周不到一半」；一周都还没过完时是 null */
fun Texts.weeksSummary(s: UsageWeeksSummary): String? {
    val avg = s.averagePercent
    if (s.weeks <= 0 || avg == null) return null
    val head = if (s.weeks == 1L) "1 周用了 $avg%" else s.weeks.toString() + " 周平均用了 $avg%"
    val notes = (if (s.maxed > 0) listOf(s.maxed.toString() + " 周用完") else emptyList()) + (if (s.underHalf > 0) listOf(s.underHalf.toString() + " 周不到一半") else emptyList())
    return (listOf(head) + notes).joinToString(" · ")
}

// ---- 模型检测（Mac App 账号页的「模型检测」一节：说法和 Mac 的 Texts.fingerprint… 一样）

/** 结论的说法（不认识的结论码先换成 failed：AccountFingerprint.Model.shownVerdict） */
fun Texts.fingerprintVerdict(v: String): String =
    when (v) {
        "ok" -> "正常"
        "downgraded", "other_vendor" -> "疑似降智" // other_vendor：3.9.19 及以前的 cca 记下的「像别家的模型」，现在也算疑似降智
        "mismatch" -> "和要的不一样"
        "unavailable" -> "账号用不了这个模型"
        "limit" -> "额度用完了"
        "login" -> "没登录"
        "unscorable", "not_model" -> "判断不了"
        else -> "没检测成"
    }

/**
 * 结论的小标签：比出来的带着回答像要的模型的比例（「正常 92%」「疑似降智 22%」，Mac 的 Texts.fingerprintLabel；只供参考的也带）；没有比例的
 * （旧的结论、参考数据的校准对不上的、旧版的宿主）只有结论
 */
fun Texts.fingerprintLabel(m: AccountFingerprint.Model): String {
    val v = fingerprintVerdict(m.shownVerdict)
    val p = m.sharePercent
    return if (m.compared && p != null) "$v $p%" else v
}

/**
 * 一个系列下面的说明（Mac 的 Texts.fingerprintDetail）：正常的说回答最像参考库里的哪个模型；不正常的说阈值、除了要的模型最像什么
 * （「阈值 60%，另有 78% 像 Claude Sonnet 5.5」）；只供参考的注明；没比出来的是 cca 的说明
 */
fun Texts.fingerprintDetail(m: AccountFingerprint.Model): String {
    val parts = ArrayList<String>()
    if (m.compared) {
        val ok = m.shownVerdict == "ok"
        val t = m.threshold
        if (!ok && m.share != null && t != null) parts.add("阈值 $t%")
        (m.top ?: m.like)?.let { like ->
            val p = m.confidence
            parts.add(if (!ok && p != null) "另有 " + roundAway(p * 100).toInt() + "% 像 " + like else "像 " + like)
        }
        if (m.tentative) parts.add("仅供参考")
    }
    m.note?.let { parts.add(it) }
    return parts.joinToString("，")
}

/**
 * 总览里一个系列的那一句（卡片上用量下面、紧凑的一行里状态下面；Mac 的 Texts.fingerprintGlance，终端里 `cca list` 的那一格也是这个说法）：
 * 「Fable 正常 92%」
 */
fun Texts.fingerprintGlance(m: AccountFingerprint.Model): String = m.label + " " + fingerprintLabel(m)

/** 总览里一个账号的那几句连起来（AccountMood.checked 的几个系列；读屏念的）：「模型检测：Fable 正常 92% · Opus 疑似降智 22%」；一个都没有是 null */
fun Texts.fingerprintGlance(ms: List<AccountFingerprint.Model>): String? =
    if (ms.isEmpty()) null else "模型检测：" + ms.joinToString(" · ") { fingerprintGlance(it) }

/** 结论下面说百分比是什么、阈值多少（有比例时才有；Mac 的 Texts.fingerprintScale）。manage：这台手机能远程管理那台电脑（菜单里能改阈值） */
fun Texts.fingerprintScale(f: AccountFingerprint, manage: Boolean): String? {
    val t = f.models.firstOrNull { it.share != null && it.threshold != null }?.threshold ?: return null
    return "百分比是回答像要的模型的比例，不到 $t% 算疑似降智（" + (if (manage) "可在电脑名字右边的「⋯」里改" else "在电脑上的 cca 设置里改") + "）"
}

/** 最下面那一行：什么时候在哪台设备上检测的（自动检测的注明），主动检测要等到几点（「3 分钟前在 mini 上检测，13:00 以后可以再检测」） */
fun Texts.fingerprintFooter(f: AccountFingerprint, now: Double, zone: ZoneId = ZoneId.systemDefault()): String {
    val at = f.checkedEpoch ?: return ""
    var s = agoPhrase(now - at) + (f.by?.let { "在 " + it + " 上" } ?: "") + (if (f.auto) "自动检测" else "检测")
    val next = f.nextEpoch
    if (next != null && next > now) s += "，" + UsageText.backTime(next, now, zone) + " 以后可以再检测"
    return s
}

/**
 * 检测什么（还没检测过时那一句，Mac 的 Texts.fingerprintAbout）。auto：官方账号每天自动检测两次（第三方 API 账号按用量付费，不自动检测）；
 * threshold：那台电脑上这种工具现在的阈值（旧版的宿主不给：不说数）
 */
fun Texts.fingerprintAbout(tool: String, auto: Boolean = true, threshold: Int? = null): String {
    val series = when (tool) {
        "codex" -> "Astra、Sol"
        "agy" -> "Carbon、Neon"
        else -> "Fable、Opus"
    }
    return "看看 " + series + " 是否疑似降智（回答像要的模型的比例不到" + (threshold?.let { " $it% " } ?: "阈值") + "算）。" +
        (if (auto) "每天自动查两次，也可以手动查；" else "") + "一次要几分钟，会用掉一点额度。"
}

/** 在电脑上检测的命令（不能请电脑做时，尚未检测那一句里说） */
fun Texts.fingerprintCommand(a: AccountStatus): String = commandPrefix(a.tool) + " fingerprint " + shellWord(nonEmpty(a.name) ?: "账号")

/** 正在检测的那一行：检测了多久（请电脑检测了、还没等到结论时也这么说） */
fun Texts.fingerprintRunning(since: Double, now: Double): String {
    val secs = now - since
    return if (secs < 60) "正在检测…" else "正在检测（已 " + (secs / 60).toInt() + " 分钟）…"
}

/** 正在检测这个账号（宿主的 fpb：那台电脑上的，或者登录了这个账号的别的设备）；那台电脑上排着队的（一次只检测一个账号）说在排队 */
fun Texts.fingerprintBusy(b: AccountFingerprintBusy, now: Double): String {
    val w = b.waitBy
    if (b.queued && w != null) return "排队等待检测：$w 正在检测（同一个 Team 里一次只有一台设备检测）…"
    if (b.queued) return "排队等待检测（一次只检测一个账号）…"
    val run = fingerprintRunning(b.since ?: now, now)
    return if (b.here || b.by.isEmpty()) run else b.by + " " + run
}

/** 模型检测：Team 给的账号、那台电脑是那个 Team 的成员（fp_why 是 admin）时「模型检测」一节说的（team 是 Team 的名字；iPhone 的同名的一字不差） */
fun Texts.fingerprintAdmin(team: String?): String =
    "这个账号是" + (nonEmpty(team)?.let { "「$it」" } ?: " Team ") + "给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。"

/** 「检测模型」按不了的原因：正在检测、排着队、2 小时内检测过（电脑上的 cca 给的 next）；能检测是 null */
fun Texts.fingerprintWait(f: AccountFingerprint?, busy: AccountFingerprintBusy?, now: Double, zone: ZoneId = ZoneId.systemDefault()): String? {
    if (busy != null) {
        if (busy.queued) return "这个账号在排队等着检测"
        return if (busy.here || busy.by.isEmpty()) "这个账号正在检测" else busy.by + " 正在检测这个账号"
    }
    val next = f?.nextEpoch
    if (next != null && next > now) return UsageText.backTime(next, now, zone) + " 以后可以再检测"
    return null
}

// ---- 模型检测的阈值（宿主的 fp_threshold，远程管理的菜单里改；Mac App 设置里的「模型检测」）

/** 一种工具那一项的名字（模型的名字：Claude、ChatGPT、Gemini） */
fun Texts.fingerprintThresholdLabel(tool: String): String = toolName(tool) + " 的阈值"

/** 选项：默认的注明（Mac 的 Texts.fingerprintThresholdChoice） */
fun Texts.fingerprintThresholdChoice(p: Int, default: Int): String = if (p == default) "$p%（默认）" else "$p%"

/** 菜单里「模型检测的阈值」下面那一行：这几种工具现在各是多少（「Claude 60%、ChatGPT 70%」） */
fun Texts.fingerprintThresholdNow(t: HostFpThreshold, tools: List<String>): String = tools.joinToString("、") { toolName(it) + " " + t.percent(it) + "%" }

// ---- 会话限制（宿主的 session_limits，远程管理的菜单里改；Mac App 设置里的「会话限制」）

/** 一组管的是哪种账号（「Claude」「ChatGPT、Gemini」）；三种账号一起用一份的（4.1.18 及以前的 cca）是 null（Mac 的 Texts.sessionLimitWho） */
fun Texts.sessionLimitWho(w: HostSessionLimits.Who): String? = when (w) {
    HostSessionLimits.Who.Claude -> toolName("claude")
    HostSessionLimits.Who.Others -> toolName("codex") + "、" + toolName("agy")
    HostSessionLimits.Who.All -> null
}

/** 一项的名字，后面接选项（Mac 的 Texts.sessionLimitLabel） */
fun Texts.sessionLimitLabel(key: String, window: Int?): String {
    val w = window?.let { " $it 秒" } ?: "一段时间"
    return when (HostSessionLimits.what(key)) {
        "max" -> "单账号同时运行的会话"
        "gap" -> "同一账号两次启动至少隔"
        "acct" -> "单账号" + w + "内启动的会话"
        else -> "所有官方账号" + w + "内启动的会话"
    }
}

/** 一个选项：0 是不限（gap 是不用隔），默认的那一项后面写「（默认）」（Mac 的 Texts.sessionLimitChoice） */
fun Texts.sessionLimitChoice(key: String, n: Int, default: Int): String {
    val gap = HostSessionLimits.what(key) == "gap"
    val s = when {
        gap && n == 0 -> "不用隔"
        n == 0 -> "不限"
        gap -> "$n 秒"
        else -> "最多 $n 个"
    }
    return if (n == default) s + "（默认）" else s
}

/** 一项设成 n 是什么样（和电脑上的 cca 改完说的一样：session/limit.rs 的 describe；window 没给时照 cca 默认的窗口） */
fun Texts.sessionLimitSaid(key: String, n: Int, window: Int?): String {
    val what = HostSessionLimits.what(key)
    val who = sessionLimitWho(if (what == key) HostSessionLimits.Who.Others else HostSessionLimits.Who.Claude) ?: ""
    val w = window ?: if (what == "burst") 10 else 60
    return when {
        what == "max" && n == 0 -> "$who 单账号同时运行的会话不限个数"
        what == "max" -> "$who 单账号同时运行的会话最多 $n 个"
        what == "gap" && n == 0 -> "$who 同一账号两次启动会话不用隔"
        what == "gap" -> "$who 同一账号两次启动会话至少隔 $n 秒"
        what == "acct" && n == 0 -> "$who 单账号 $w 秒内启动的会话不限个数"
        what == "acct" -> "$who 单账号 $w 秒内最多启动 $n 个会话"
        n == 0 -> "所有 $who 官方账号 $w 秒内启动的会话不限个数"
        else -> "所有 $who 官方账号 $w 秒内最多启动 $n 个会话"
    }
}

/**
 * 菜单里「会话限制」下面那一行：单账号同时最多几个（「单账号同时最多：Claude 5 个，ChatGPT、Gemini 10 个」；4.1.18 及以前的 cca 三种账号
 * 是一个数：「单账号同时最多 10 个会话」）
 */
fun Texts.sessionLimitsNow(l: HostSessionLimits): String {
    val now = l.groups.mapNotNull { g ->
        g.keys.firstOrNull { HostSessionLimits.what(it) == "max" }?.let { l.items[it] }?.let { sessionLimitWho(g.who) to it.value }
    }
    val (who, n) = now.firstOrNull() ?: return "官方账号启动会话的限制"
    if (who == null) return if (n == 0) "单账号同时运行的会话不限个数" else "单账号同时最多 $n 个会话"
    return "单账号同时最多：" + now.joinToString("，") { (w, m) -> (w ?: "") + " " + if (m == 0) "不限" else "$m 个" }
}

// ---- 账号风控（Mac App 的 Texts.risk…；叫法见 docs/dev/risk.md）

val Texts.riskTitle: String get() = "账号风控"

/** 「账号风控」页的切换（Mac App 的 riskViewName） */
val Texts.riskViewCheck: String get() = "风险检测"

fun Texts.riskModeName(m: RiskMode): String =
    when (m) {
        RiskMode.Check -> riskViewCheck
        RiskMode.Safeguard -> safeguardTitle
        RiskMode.Cemetery -> cemeteryTitle
    }

/** 总览里「账号风控」那一行下面那句（Mac App 的 riskSidebarSubtitle）：有封号记录时说几条，没有时说这一页有什么（modes：有哪几样） */
fun Texts.riskEntry(tombstones: Int, modes: List<RiskMode>): String =
    when {
        tombstones > 0 -> "$tombstones 条封号记录"
        modes == listOf(RiskMode.Check) -> "风险评分、账号关联"
        else -> modes.joinToString("、") { riskModeName(it) }
    }

/**
 * 那一行右边的标签（Mac App 侧栏的同一个）：几个账号要留意（true：红的），没有时是几个触发了 SafeGuard、建议停一停，再没有是几个封号（橙的），
 * 都没有时不放
 */
fun Texts.riskEntryTag(high: Int, paused: Int, tombstones: Int): Pair<String, Boolean>? =
    when {
        high > 0 -> "$high 个需留意" to true
        paused > 0 -> safeguardPausedTag(paused) to false
        tombstones > 0 -> "$tombstones 个封号" to false
        else -> null
    }

fun Texts.riskLevelText(l: AccountRisk.Level): String =
    when (l) {
        AccountRisk.Level.High -> "高风险"
        AccountRisk.Level.Medium -> "中风险"
        AccountRisk.Level.Low -> "低风险"
    }

fun Texts.riskBadgeText(r: AccountRisk): String =
    when {
        r.banned -> "已封号"
        r.suspect != null -> "疑似封号"
        else -> "${riskLevelText(r.level)} · ${r.score} 分"
    }

fun Texts.riskKnobLabel(key: String): String =
    when (key) {
        "cooldown" -> "同一项目换账号间隔"
        "travel" -> "出口换国家间隔"
        "quarantine" -> "被封账号的项目隔离期"
        else -> key
    }

fun Texts.riskKnobShortLabel(key: String): String =
    when (key) {
        "cooldown" -> "换账号间隔"
        "travel" -> "换国家间隔"
        "quarantine" -> "项目隔离期"
        else -> key
    }

fun Texts.riskKnobChoice(key: String, n: Int, default: Int): String {
    val s = when {
        n == 0 -> "不检查"
        key == "quarantine" -> if (n % 24 == 0) "${n / 24} 天" else "$n 小时"
        else -> if (n >= 60 && n % 60 == 0) "${n / 60} 小时" else "$n 分钟"
    }
    return if (n == default) s + "（默认）" else s
}

/** 启动前检不检查的开关 */
val Texts.riskInterceptLabel: String get() = "启动前检查风险"

/** 「账号风控」页里那个开关下面的说明（Mac App 的同一句） */
val Texts.riskInterceptAbout: String
    get() = "打开后，启动前发现这些情况先问你：和别的账号共用出口、另一台设备正在用、出口刚换国家、同一项目刚换账号、被封的账号刚用过这个项目、要继续的对话是别的账号的。" +
        "关着也照样评分。不管开没开，已封号的账号和它用过的出口都不能用。"

/** 一种工具一个开关（「账号风控设置」的菜单、「账号风控」页的那一组） */
fun Texts.riskWatchLabel(tool: String): String = "检测 " + toolName(tool) + " 账号"

/** 「账号风控」页里关着检测的那一组写的 */
val Texts.riskWatchOff: String get() = "未开启检测：不评分，启动前也不检查。已封号的账号和它用过的出口仍然不能用。"

/** 标记为已封号之前问的（页里的那一行、账号页各有一处） */
fun Texts.riskBanAsk(tool: String, name: String): String {
    val label = toolName(tool)
    return "确认 $label 账号「${nonEmpty(name) ?: "账号"}」已经被封了吗？标记后 30 天内：它不能再启动，其他 $label 账号不能用它用过的出口，" +
        "和它关联深的账号会提高风险分。"
}

/** 检测哪几种工具的账号：三种都检测的（旧版的 cca 也是）不说 */
fun Texts.riskWatchNow(s: HostRiskSettings): String? {
    val on = s.watchable.filter { s.watches(it) }
    if (on.size == s.watchable.size) return null
    return if (on.isEmpty()) "检测已关闭" else "只检测 " + on.joinToString("、") { toolName(it) }
}

fun Texts.riskSettingsNow(s: HostRiskSettings): String {
    val who = riskWatchNow(s)
    if (s.watchable.isNotEmpty() && s.watchable.none { s.watches(it) }) return who.orEmpty()
    return listOfNotNull(who, if (s.intercept.value) "启动前检查" else "启动前不检查").joinToString(" · ")
}

fun Texts.riskPageSubtitle(host: HostStatus, machine: String): String {
    val high = host.riskHigh
    val clusters = host.risk?.highClusters ?: 0
    val tombs = host.risk?.activeTombstones ?: 0
    val parts = ArrayList<String>()
    if (high > 0) parts += "$high 个账号需要留意"
    if (clusters > 0) parts += "$clusters 组账号关联度过高"
    if (tombs > 0) parts += "$tombs 条封号记录生效中"
    if (parts.isEmpty()) {
        val s = host.riskSettings
        val on = if (s == null) emptyList() else s.watchable.filter { s.watches(it) }
        val all = s == null || on.size == s.watchable.size
        if (!all && on.isEmpty()) return "「$machine」上的检测已全部关闭：不评分，启动前也不检查。已封号的账号和它用过的出口仍然不能用。"
        val who = if (all) "所有" else "的 " + on.joinToString("、") { toolName(it) } + " "
        return "「$machine」上${who}账号都没有高风险。"
    }
    return "「$machine」：" + parts.joinToString(" · ") + "。第三方 API 账号不检测。"
}

fun Texts.tombstoneMeta(tb: HostRisk.Tombstone, now: Double): String {
    val whenText = tb.bannedEpoch?.let { pastTime(it, now) + " 标记" } ?: "已标记"
    val left = tb.expiresEpoch?.let { if (it > now) "还剩 " + span(it - now) else "即将到期" } ?: "保留 30 天"
    val who = if (tb.by.isEmpty()) "" else "（${tb.by}）"
    return "$whenText$who · 涉及 ${tb.exitsCount} 个出口 IP、${tb.reposCount} 个项目 · $left"
}

// ---- SafeGuard（宿主的 safeguard、sg；次数、建议停到什么时候都是电脑上的 cca 算好的）。和 Mac、iPhone 的说法一字不差

val Texts.safeguardTitle: String get() = "SafeGuard"

val Texts.safeguardIntro: String
    get() = "Claude 觉得内容有风险时会拦下回复，这就是触发了 SafeGuard。这里看每个 Claude 账号触发过几次：越频繁，建议停得越久。"

/** 四个数：今天、本周、本月、历史 */
val Texts.safeguardColumns: List<String> get() = listOf("今天", "本周", "本月", "历史")
val Texts.safeguardNone: String get() = "没有触发过"

/** 「今天 2 次 · 本周 3 次 · 本月 5 次 · 历史 12 次」 */
fun Texts.safeguardCounts(c: SafeguardCounts): String =
    safeguardColumns.zip(listOf(c.today, c.week, c.month, c.total)) { name, n -> "$name $n 次" }.joinToString(" · ")

/** 「15 分钟」「2 小时」 */
fun Texts.safeguardMinutes(m: Int): String = if (m >= 60 && m % 60 == 0) "${m / 60} 小时" else "$m 分钟"

/** 「建议停到 16:00」（明天的写「明天 09:30」） */
fun Texts.safeguardPause(until: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String = SafeguardText.pause(until, now, zone)

/** 总览里的短标签、读屏：「触发 SafeGuard，建议停到 16:00」 */
fun Texts.safeguardGlance(until: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
    "触发 SafeGuard，" + safeguardPause(until, now, zone)

/** 「再触发一次建议停 1 小时」 */
fun Texts.safeguardNext(minutes: Int): String = "再触发一次建议停 " + safeguardMinutes(minutes)

/** 「网络安全 9 次、没写类别 1 次」；只有没写类别的不说 */
fun Texts.safeguardKinds(kinds: List<AccountSafeguard.Kind>): String? =
    if (kinds.any { it.code.isNotEmpty() }) kinds.joinToString("、") { "${it.text} ${it.count} 次" } else null

/** 一个账号下面的那一行：最近一次是什么时候、各是哪一类；没触发过的（counted：会话记录看过没有） */
fun Texts.safeguardLine(g: AccountSafeguard?, counted: Boolean, now: Double, zone: ZoneId = ZoneId.systemDefault()): String {
    if (g == null || g.counts.total <= 0) return if (counted) safeguardNone else safeguardUncounted
    return listOfNotNull(g.lastEpoch?.let { "最近一次 " + pastTime(it, now, zone) }, safeguardKinds(g.kinds)).joinToString(" · ")
}

/** 账号页顶上的那一句 */
fun Texts.safeguardAdvice(until: Double, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
    "触发了 SafeGuard，" + safeguardPause(until, now, zone) + " 再用：别把同样的内容再发一遍，换个说法或者开一个新会话。"

/** 触发以后怎么办（和电脑上 `cca risk safeguard` 说的一样） */
val Texts.safeguardHowTitle: String get() = "触发以后怎么办"
val Texts.safeguardHow: List<String>
    get() = listOf(
        "别把同样的内容再发一遍：换个说法，或者开一个新会话",
        "觉得是误判：在 Claude Code 里输入 /feedback 反馈给 Anthropic",
        "做的是正当的网络安全、生命科学研究：可以向 Anthropic 申请验证，通过后会少拦一些",
    )

/** 提不提醒的开关（宿主的 risk_settings.safeguard） */
val Texts.safeguardWarnLabel: String get() = "触发 SafeGuard 后提醒"
val Texts.safeguardWarnAbout: String
    get() = "第一次触发建议停 15 分钟，每多一次翻一倍，最多 24 小时；一天没再触发就退一级。打开后会弹通知，总览、状态栏和启动前也会说一句。" +
        "只是提醒，不会拦住你；关掉以后照样统计次数。"

/** 不能远程管理那台电脑时，开关的位置上写的 */
fun Texts.safeguardWarnNow(on: Boolean): String = if (on) "触发 SafeGuard 后会提醒" else "触发 SafeGuard 后不提醒"

/** 折合金额关着：没有人读会话记录；下面还列着以前数到的时接上后一句 */
val Texts.safeguardOff: String get() = "折合金额关着，没有读会话记录，现在不计数。"
val Texts.safeguardOffBelow: String get() = "下面是以前数到的。"

/** 还没统计过 */
val Texts.safeguardNever: String get() = "还没有统计过：统计好折合金额以后这里就有了，已经有的会话记录也会数上。"
val Texts.safeguardUncounted: String get() = "还没有统计过"

/** 账号页上没有次数的说什么：关着、还没统计过时说不了「没有触发过」 */
fun Texts.safeguardZero(on: Boolean, counted: Boolean): String = if (!on) safeguardOff else if (counted) "$safeguardNone。" else safeguardNever

/** 列表下面的说明：从什么时候起、数的是哪些 */
fun Texts.safeguardScope(since: Double?, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
    (since?.let { "从 " + dayText(it, now, zone) + "的会话记录数起。" } ?: "") + "只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。"

fun Texts.safeguardUnattributed(n: Int): String = "另有 $n 次认不出是哪个账号的。"

/** 总览里「账号风控」那一行右边的标签：几个账号正建议停一停 */
fun Texts.safeguardPausedTag(n: Int): String = "$n 个建议暂停"

// ---- Claude 墓碑（iPhone 的 Texts.cemetery…，一字不差；数字都是电脑上算好的，只有在用的账号用了多久照现在的时间算）

val Texts.cemeteryTitle: String get() = "Claude 墓碑"

/** grouped：能分组对比的（旧版的电脑没有） */
fun Texts.cemeteryIntro(grouped: Boolean): String =
    "看 Claude 账号一般能用多久：哪些被封了、被封前用了多久、花了多少" + (if (grouped) "，不同套餐、自养和外采的差多少" else "") + "。第三方 API 账号不算在内。"

/** 几个数字是怎么算的 */
val Texts.cemeteryRateNote: String
    get() = "存活率按用过的天数估算：在用的账号只算已经用过的天数，移出或删除的只算到最后一次用它的时候，没有使用记录的不算。折合金额最多算 14 周的。"
val Texts.cemeteryNoBans: String get() = "还没有封号记录。账号被封了，在它的页面上点「标记为已封号…」，就会记到这里。"
val Texts.cemeteryNoBansHere: String get() = "这一组还没有账号被封。"
val Texts.cemeteryBannedNote: String get() = "写着「30 天保护期内」的，cca 不让别的账号用它用过的出口。"
val Texts.cemeteryRetiredNote: String get() = "不在账号列表里了，不算封号。"

/** 能管理那台电脑时接在上面那句后面 */
val Texts.cemeteryRetiredMark: String get() = "其中有被封了的，点「标记为已封号…」，就会算进来。"
val Texts.cemeteryNoUse: String get() = "没有使用记录"

/** 百分之几：`57.1%`、`100%`；说不准是 `—` */
fun Texts.cemeteryPct(pct: Double?): String = pct?.let { fixed(it, if (it % 1.0 == 0.0) 0 else 1) + "%" } ?: "—"

/** 夜景的左上角（全部账号的）：大字一行、小字一行 */
fun Texts.cemeteryAccounts(cm: HostCemetery.Stats): Pair<String, String> {
    val use = "${cm.activeAccounts} 个在用"
    val gone = if (cm.retiredAccounts > 0) "另有 ${cm.retiredAccounts} 个已移出或删除" else ""
    if (cm.bannedAccounts == 0) return use to if (gone.isEmpty()) "还没有账号被封" else "还没有账号被封；$gone"
    return "$use · ${cm.bannedAccounts} 个已封号" to if (gone.isEmpty()) "一共 ${cm.totalAccounts} 个 Claude 账号" else "$gone，不算封号"
}

/** 四处的存活率：用满多久没被封的占百分之几 */
fun Texts.cemeteryRates(cm: HostCemetery.Stats): List<Pair<String, String>> = listOf("48 小时", "7 天", "14 天", "30 天").zip(cm.rates) { span, pct -> span to cemeteryPct(pct) }

/** 「48 小时内被封」那一格（有账号被封时）。都没有使用记录时说不出来，不说「没有」 */
fun Texts.cemeteryEarly(cm: HostCemetery.Stats): Pair<String, String> {
    val mid = cm.medianLifespanSecs
    val lo = cm.shortestLifespanSecs
    val hi = cm.longestLifespanSecs
    if (mid == null || lo == null || hi == null) return "—" to "没有使用记录，不知道被封前用了多久"
    val head = if (cm.earlyAccounts > 0) "${cm.earlyAccounts} 个，占已封号的 ${cemeteryPct(cm.earlyPct)}" else "没有"
    val used = if (cm.bannedAccounts - cm.unknownAccounts > 1) {
        "被封前用了多久：中位数 ${span(mid.toDouble())}，最短 ${span(lo.toDouble())}，最长 ${span(hi.toDouble())}"
    } else {
        "被封前用了 ${span(mid.toDouble())}"
    }
    return head to if (cm.unknownAccounts > 0) "$used；另有 ${cm.unknownAccounts} 个没有使用记录，不算在内" else used
}

/** 「封号前的折合金额」那一格；折合金额关着、没有账号被封时没有 */
fun Texts.cemeteryCost(cm: HostCemetery.Stats): Pair<String, String>? {
    val cents = cm.bannedCents?.takeIf { cm.bannedAccounts > 0 } ?: return null
    val each = cm.bannedAverageCents
    val n = cm.bannedRequests ?: 0
    if (each == null || n == 0) return money(cents.toLong()) to "没有用量记录"
    return money(cents.toLong()) to "平均每个 ${money(each.toLong())} · 共 ${grouped(n.toLong())} 次请求"
}

// 最上面那张夜景：坡是存活率，碑是已封号的，灯是没被封的
val Texts.cemeteryRateLabel: String get() = "存活率"
val Texts.cemeterySpanLabel: String get() = "用满"
val Texts.cemeteryStoneLabel: String get() = "已封号，碑越大花得越多"
val Texts.cemeteryLanternLabel: String get() = "在用"
val Texts.cemeteryGoneLabel: String get() = "已移出或删除"

/** 列表里一行一条的「用了多久」 */
val Texts.cemeteryLifeHelp: String get() = "五格是 48 小时内、2～7 天、7～14 天、14～30 天、30 天以上"

/** 点了一块碑、一盏灯以后，说明的最后一行 */
val Texts.cemeteryTapAgain: String get() = "再点一下查看"

/** 刻在碑上的、分组对比里的：几天（不到一天的写几小时），不写零头 */
fun Texts.cemeteryShortSpan(secs: Int): String =
    if (secs >= 86400) "${secs / 86400} 天" else if (secs >= 3600) "${secs / 3600} 小时" else "${maxOf(secs / 60, 1)} 分钟"

/** 指着坡上的一处：用满多久、还剩百分之几 */
fun Texts.cemeteryReading(secs: Double, pct: Double): Pair<String, String> =
    ("用满 " + cemeteryShortSpan(secs.toInt())) to ("存活率 " + cemeteryPct(Math.round(pct * 10) / 10.0))

/** 指着一块碑、一盏灯：名字下面的两行。套餐、来源（没标的不写），用了多久、花了多少 */
fun Texts.cemeteryPointed(t: HostCemetery.TombItem): List<String> =
    pointed(
        listOf(if (t.status == "banned") "" else cemeteryGoneLabel, t.plan, cemeterySourceName(t.source)),
        listOf(t.lifespanSecs?.let { "用了 " + span(it.toDouble()) } ?: cemeteryNoUse, spent(t.cents, t.requests)),
    )

fun Texts.cemeteryPointed(a: HostCemetery.ActiveAccount, now: Double): List<String> =
    pointed(
        listOf(cemeteryLanternLabel, a.plan, cemeterySourceName(a.source)),
        listOf(a.bornEpoch?.let { "已用 " + span(now - it) } ?: cemeteryNoUse, spent(a.cents, a.requests)),
    )

private fun pointed(vararg lines: List<String>): List<String> =
    lines.map { l -> l.filter { it.isNotEmpty() }.joinToString(" · ") }.filter { it.isNotEmpty() }

private fun spent(cents: Int, requests: Int): String = if (requests > 0) Texts.money(cents.toLong()) else ""

/** 读屏念的：几个账号、四处的存活率 */
fun Texts.cemeterySceneLabel(cm: HostCemetery.Stats): String =
    cemeteryAccounts(cm).first + "。存活率：" + cemeteryRates(cm).joinToString("，") { (span, pct) -> "$span $pct" }

// 分组对比，标记套餐、来源、属于哪个 Team（ManageOp.RiskMark）
val Texts.cemeteryCompare: String get() = "分组对比"
val Texts.cemeteryAll: String get() = "看全部账号"
val Texts.cemeteryOnlyUnmarked: String get() = "只看没标记的"
val Texts.cemeteryClearMark: String get() = "清掉标记"
val Texts.cemeteryNoneBanned: String get() = "还没有账号被封"

/** 来源一个都没标过；markable：这台手机能标（允许远程管理） */
fun Texts.cemeteryNoSource(markable: Boolean): String =
    "哪些是自养的、哪些是外采的，要你自己标：" + (if (markable) "在下面每个账号的「标记来源」里选" else "在电脑上的「Claude 墓碑」页选") + "。标上以后，这里会比出哪种用得更久。"

fun Texts.cemeteryAxisLabel(axis: HostCemetery.Axis): String = if (axis == HostCemetery.Axis.Plan) "按套餐" else "按来源"

/** 还没标的写在按钮上的 */
fun Texts.cemeteryMarkLabel(item: HostCemetery.MarkItem): String =
    when (item) {
        HostCemetery.MarkItem.Plan -> "标记套餐"
        HostCemetery.MarkItem.Source -> "标记来源"
        HostCemetery.MarkItem.Team -> "属于哪个 Team"
    }

/** 能标的一样叫什么；team：配对的那个 Team 的名字 */
fun Texts.cemeteryMarkName(item: HostCemetery.MarkItem, value: String, team: String = ""): String =
    when (item) {
        HostCemetery.MarkItem.Plan -> cemeteryGroupName(HostCemetery.Axis.Plan, value)
        HostCemetery.MarkItem.Source -> cemeteryGroupName(HostCemetery.Axis.Source, value)
        HostCemetery.MarkItem.Team -> team.ifEmpty { "这个 Team" }
    }

/** 已封号的里有几个不知道来自哪个 Team（`HostCemetery.teamless`）；能管理那台电脑时才说 */
fun Texts.cemeteryTeamless(n: Int): String =
    "有 $n 个不知道来自哪个 Team，封号记录和标记只留在电脑上。选好「属于哪个 Team」，就会同步给那个 Team 的设备。别的 Team 到电脑上选。"

/** 一组的叫法（`plan_group`、`source`；空的、认不出的是没标记） */
fun Texts.cemeteryGroupName(axis: HostCemetery.Axis, id: String): String =
    when (axis) {
        HostCemetery.Axis.Plan -> mapOf("pro" to "Pro", "max" to "Max", "ultra" to "Ultra", "other" to "其他套餐")
        HostCemetery.Axis.Source -> mapOf("own" to "自养", "bought" to "外采")
    }[id] ?: "没标记"

/** 自养、外采；没标过是空的 */
fun Texts.cemeterySourceName(s: String): String =
    if (s in HostCemetery.MarkItem.Source.choices) cemeteryGroupName(HostCemetery.Axis.Source, s) else ""

/** 一组有几个账号：“2 个在用 · 3 个已封号” */
fun Texts.cemeteryGroupCounts(s: HostCemetery.Stats): String {
    if (s.totalAccounts == 0) return "还没有账号"
    val all = listOf(s.activeAccounts to "在用", s.bannedAccounts to "已封号", s.retiredAccounts to "已移出或删除")
    return all.filter { it.first > 0 }.joinToString(" · ") { (n, what) -> "$n 个$what" }
}

/** 一组的两行小字：(说的是什么, 多少)；还没有账号被封的没有，写 `cemeteryNoneBanned` */
fun Texts.cemeteryGroupFacts(s: HostCemetery.Stats): List<Pair<String, String>> {
    if (s.bannedAccounts == 0) return emptyList()
    val used = (if (s.bannedAccounts - s.unknownAccounts > 1) "被封前用了（中位数）" else "被封前用了") to (s.medianLifespanSecs?.let { cemeteryShortSpan(it) } ?: "—")
    return if (s.bannedCents == null) listOf(used) else listOf(used, "平均每个花了" to (s.bannedAverageCents?.let { money(it.toLong()) } ?: "—"))
}

/** 读屏念的一组：几个账号、四处的存活率、被封前用了多久、花了多少 */
fun Texts.cemeteryGroupLabel(s: HostCemetery.Stats): String =
    (listOf(cemeteryGroupCounts(s), "存活率") + (cemeteryRates(s) + cemeteryGroupFacts(s)).map { (what, n) -> "$what $n" }).joinToString("，")

/** 还有几个没标的 */
fun Texts.cemeteryUnmarked(axis: HostCemetery.Axis, n: Int): String =
    "还有 $n 个账号" + (if (axis == HostCemetery.Axis.Plan) "看不出是什么套餐" else "没标来源") + "，标上以后对比才准。"

fun Texts.cemeterySortLabel(order: HostCemetery.SortOrder): String =
    when (order) {
        HostCemetery.SortOrder.Recent -> "最近封号"
        HostCemetery.SortOrder.Shortest -> "用得最短"
        HostCemetery.SortOrder.Longest -> "用得最长"
        HostCemetery.SortOrder.Cents -> "金额最高"
    }

/** 在用的一行（用了多久旁边另写着）：“从 12 月 1 日开始用” */
fun Texts.cemeteryActive(a: HostCemetery.ActiveAccount, now: Double): String = a.bornEpoch?.let { "从 ${dayText(it, now)}开始用" } ?: cemeteryNoUse

/** 给已移出或删除的补标记之前问的：按哪天算、只算进统计 */
fun Texts.cemeteryMarkAsk(t: HostCemetery.TombItem, now: Double): String {
    val whenText = t.endEpoch?.let { "封号时间按最后一次使用（${dayText(it, now)}）算" } ?: "它没有使用记录，算不出用了多久"
    return "确认 Claude 账号「${t.name}」已经被封了吗？$whenText。只算进「Claude 墓碑」的统计，不影响其他账号。"
}

/** 已封号、已移出或删除的一行（用了多久旁边另写着）：“12 月 1 日到 12 月 4 日 · 节点 US-A · 为什么” */
fun Texts.cemeteryGone(t: HostCemetery.TombItem, now: Double): String {
    val parts = ArrayList<String>()
    if (t.lifespanSecs == null) parts += cemeteryNoUse
    val born = t.bornEpoch?.let { dayText(it, now) }
    val end = t.endEpoch?.let { dayText(it, now) }
    if (end != null) {
        parts += when {
            born != null -> if (born == end) end else "${born}到 $end"
            t.status == "banned" -> "${end}标记"
            else -> end
        }
    }
    if (t.node.isNotEmpty()) parts += "节点 " + t.node
    if (t.reason.isNotEmpty()) parts += t.reason
    return parts.joinToString(" · ")
}

/** 列表里没放全（手机上只放一部分，别的 Team 的账号这里也看不到）：还差几个 */
fun Texts.cemeteryRest(all: Int, shown: Int): String? = if (all > shown) "另有 ${all - shown} 个没列出来，在电脑上看。" else null
