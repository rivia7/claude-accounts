// 折合金额、用量统计、总览、共享与同步的文字（ios/App/CostTexts.swift）：说法照 iPhone 的（iPhone 照 Mac App 的 CostTexts.swift、Texts.swift 的同名函数），
// 照实说、不用比喻；数字都是那台电脑上的 cca 算好的（:kit 的 AccountCost、HostCost、HostTeam），这里只排版。写成 Texts 的扩展：用的时候是 Texts.xxx
package com.cca.remote.ui

import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.CostDevice
import com.cca.remote.kit.CostHitBase
import com.cca.remote.kit.CostModel
import com.cca.remote.kit.CostModelRange
import com.cca.remote.kit.CostPeriod
import com.cca.remote.kit.CostTokens
import com.cca.remote.kit.HostBrowserPlan
import com.cca.remote.kit.HostCost
import com.cca.remote.kit.HostCostReview
import com.cca.remote.kit.HostSession
import com.cca.remote.kit.HostTeam
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.UsageWeeksSummary
import com.cca.remote.model.CostDeviceEntry
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostSessionItem
import java.math.BigDecimal
import java.math.RoundingMode
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.temporal.ChronoUnit

/** 一行提示（同步的状态、哪台设备还没算进来）：warning 的用橙色，别的灰字 */
data class CostNote(val text: String, val warning: Boolean = false)

private val weekdayNames = listOf("日", "一", "二", "三", "四", "五", "六")

private fun dateAt(epoch: Double, zone: ZoneId = ZoneId.systemDefault()): LocalDate = Instant.ofEpochMilli((epoch * 1000).toLong()).atZone(zone).toLocalDate()

/** 几位小数（照 C 的 printf：二进制里正好一半时取偶数那边，和 Swift 的 String(format:) 一样） */
internal fun fixed(v: Double, decimals: Int): String = BigDecimal(v).setScale(decimals, RoundingMode.HALF_EVEN).toPlainString()

/** 纵轴的刻度（美元）：去掉末尾的 0（$0、$2.5、$0.25、$1,250） */
fun Texts.moneyAxis(v: Double): String {
    if (!v.isFinite() || v <= 0) return "$0"
    if (v >= 1000 && v == Math.rint(v)) return "$" + grouped(v.toLong())
    var s = fixed(v, 2)
    while (s.endsWith("0")) s = s.dropLast(1)
    if (s.endsWith(".")) s = s.dropLast(1)
    return "$" + s
}

/**
 * token 数（Mac App 的 tokens）：不到一千照写，再大写成 1.2K、3.4M、1.2B（100 以上不带小数：210M；四舍五入以后到一千的进一级：
 * 1M，不写 1000K）
 */
fun Texts.tokens(n: Long): String {
    if (n < 1000) return maxOf(n, 0L).toString()
    var value = n.toDouble()
    var unit = ""
    for (u in listOf("K", "M", "B")) {
        if (value < 999.5) break
        value /= 1000
        unit = u
    }
    var s = fixed(value, if (value >= 99.95) 0 else 1)
    if (s.endsWith(".0")) s = s.dropLast(2)
    return s + unit
}

/** 一段的 token（Mac App 的 costTokens）：「输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」 */
fun Texts.costTokens(t: CostTokens): String =
    "输入 " + tokens(t.input) + " · 输出 " + tokens(t.output) + " · 缓存读 " + tokens(t.cacheRead) + " · 缓存写 " + tokens(t.cacheWrite)

/**
 * 一项的 token（Mac App 显示细节时那一行）：没点柱子、点的是这一周 / 今天时「本周至今的 token：…」「今天的 token：…」，点了别的一项时
 * 前面是那一项的日期。这一项没有 token（cca 只给整个账号的：只看一台设备时没有；电脑上的账号多、没放；旧版 cca）、都是 0 时是 null
 */
fun Texts.costPeriodTokens(p: CostPeriod, picked: Boolean, days: Boolean, now: Double): String? {
    val t = p.tokens ?: return null
    if (t.total <= 0) return null
    val w = if (!picked || p.current) (if (days) "今天" else "本周至今") else costRange(p, days, now)
    return w + "的 token：" + costTokens(t)
}

/** 缓存命中率（cca 给的 0～1）：「97.3%」，千分之一往下取（没到 100% 的不写成 100%）；没有是 null */
fun Texts.costCacheHit(v: Double?): String? {
    if (v == null || !v.isFinite()) return null
    val tenths = Math.floor(minOf(maxOf(v, 0.0), 1.0) * 1000 + 1e-6).toLong()
    return (if (tenths % 10 == 0L) (tenths / 10).toString() else (tenths / 10).toString() + "." + (tenths % 10)) + "%"
}

/** 价格表的日期：「2026 年 11 月 1 日」（认不出就原样） */
fun Texts.costPricesDate(s: String): String {
    val parts = s.split("-")
    if (parts.size != 3 || parts[0].length != 4) return s
    val y = parts[0].toIntOrNull() ?: return s
    val m = parts[1].toIntOrNull() ?: return s
    val d = parts[2].toIntOrNull() ?: return s
    if (m !in 1..12 || d !in 1..31) return s
    return "$y 年 $m 月 $d 日"
}

/** 按天的一项是哪一天：cca 3.8.0 起给了那台电脑上的日期，照它；以前的照这一项的正中间、这台手机的日历算（时区差几个小时也落在同一天） */
private fun dayOf(p: CostPeriod): LocalDate {
    p.date?.let { s ->
        val parts = s.split("-").mapNotNull { it.toIntOrNull() }
        if (parts.size == 3) runCatching { return LocalDate.of(parts[0], parts[1], parts[2]) }
    }
    return dateAt((p.startEpoch + p.endEpoch) / 2)
}

/**
 * 一项的起止（点了柱子时、读屏）：「11 月 4 日–11 日」「10 月 27 日–11 月 3 日」；在本地零点结束的（按日历切的周）写到前一天。
 * 一天写「11 月 6 日 周五」。不是今年的带年份
 */
fun Texts.costRange(p: CostPeriod, days: Boolean, now: Double): String {
    val zone = ZoneId.systemDefault()
    if (days) {
        val c = dayOf(p)
        val day = c.monthValue.toString() + " 月 " + c.dayOfMonth + " 日"
        val text = if (c.year == dateAt(now).year) day else c.year.toString() + " 年 " + day
        return text + " 周" + weekdayNames[c.dayOfWeek.value % 7]
    }
    val endInstant = Instant.ofEpochMilli((p.endEpoch * 1000).toLong())
    val midnight = endInstant.atZone(zone).toLocalDate().atStartOfDay(zone).toInstant() == endInstant
    val last = if (midnight) p.endEpoch - 1 else p.endEpoch
    val start = dayText(p.startEpoch, now)
    val a = dateAt(p.startEpoch)
    val b = dateAt(last)
    if (a.year == b.year && a.monthValue == b.monthValue) return if (a.dayOfMonth == b.dayOfMonth) start else start + "–" + b.dayOfMonth + " 日"
    return start + "–" + dayText(last, now)
}

/** 柱子下面的日期：按周的是这一项从哪天开始（「11/4」），还没过完的写「本周」；按天的是那一天（「11/6」），今天写「今天」 */
fun Texts.costLabel(p: CostPeriod, days: Boolean): String {
    if (p.current) return if (days) "今天" else "本周"
    val c = if (days) dayOf(p) else dateAt(p.startEpoch)
    return c.monthValue.toString() + "/" + c.dayOfMonth
}

/**
 * 点了一根柱子时（Mac App 的 costBarDetail）：「11 月 4 日–11 日：$1,021.40 · 2,210 次请求」，还没过完的「本周至今（11 月 4 日–11 日）：…」
 * 「今天：…」。请求数 cca 只给整个账号的（all：看所有设备时的账号页；看一台设备、合计那一块没有）；这一项开始时还没有记录、
 * 有没有公开价格的模型时补一句
 */
fun Texts.costBarDetail(p: CostPeriod, days: Boolean, all: Boolean = false, now: Double): String {
    val head = if (p.current) (if (days) "今天" else "本周至今（" + costRange(p, false, now) + "）") else costRange(p, days, now)
    var s = head + "：" + money(p.cents)
    if (all && p.requests > 0) s += " · " + grouped(p.requests) + " 次请求"
    val notes = ArrayList<String>()
    if (p.partial) notes.add("这一项开始时还没有记录，可能偏小")
    if (all && p.unpricedRequests > 0) notes.add("其中 " + grouped(p.unpricedRequests) + " 次请求的模型没有公开价格，未计入金额")
    return s + notes.joinToString("") { "；$it" }
}

/**
 * 图下面那一行：按周「本周 $483.51 · 平均每周 $988.78（7 周）· 近 12 周合计 $8,052 · 缓存命中 97.3%」，
 * 按天「今天 $38.91 · 平均每天 $140.20（29 天）· 近 30 天合计 $4,200 · 缓存命中 97.5%」（平均算不出来、没有缓存命中率时不写）
 */
fun Texts.costCaption(c: AccountCost, days: Boolean): String {
    val current = (if (days) "今天 " else "本周 ") + money(c.current(days))
    val n = c.averageCount(days)
    val avg = c.average(days)?.let {
        (if (days) "平均每天 " else "平均每周 ") + money(it) + (if (n > 0) (if (days) "（" + n + " 天）" else "（" + n + " 周）") else "")
    }
    val total = (if (days) "近 30 天合计 " else "近 12 周合计 ") + money(c.total(days))
    val hit = costCacheHit(c.cacheHit(days))?.let { "缓存命中 $it" }
    return listOfNotNull(current, avg, total, hit).joinToString(" · ")
}

/** 一直显示的小字：按谁的价格折算、价格表是哪天的，不是实际花费 */
fun Texts.costFootnote(tools: List<String>, pricesDate: String?): String {
    val vendors = ArrayList<String>()
    for (t in tools) {
        val v = when (t) {
            "claude" -> "Anthropic"
            "codex" -> "OpenAI"
            "agy" -> "Google"
            else -> continue
        }
        if (v !in vendors) vendors.add(v)
    }
    val who = if (vendors.isEmpty()) "官方 API" else " " + vendors.joinToString("、") + " 官方 API"
    val date = nonEmpty(pricesDate)?.let { "（价格表 " + costPricesDate(it) + "）" } ?: ""
    return "按" + who + " 的价格折算" + date + "，不是实际花费：订阅并不按此收费。"
}

/**
 * 同步的状态、还没算进来的设备、很久没同步上来的设备（Mac App 的 costNotes；cca 给的出错说明手机上没有）。只看一台设备时只说那一台
 * 很久没同步上来（别的设备没算进来、没同步上来不影响它的数字）
 */
fun Texts.costNotes(c: AccountCost, scope: CostScope = CostScope.All, now: Double): List<CostNote> {
    scope.key?.let { k ->
        val d = c.devices.firstOrNull { it.key == k } ?: return emptyList()
        return listOfNotNull(costStale(d, now)).map { CostNote(it, warning = true) }
    }
    val out = ArrayList<CostNote>()
    when (c.sync) {
        "not_logged_in" -> out.add(CostNote("电脑未登录这个账号，显示的是上次同步的数据"))
        "pending" -> out.add(CostNote("尚未与其他设备同步"))
        "local_only" -> out.add(CostNote("只统计了一台电脑：这个账号不是 Team 分配的，或电脑无法使用那个 Team 的服务器"))
        "off" -> out.add(CostNote("只统计了一台电脑：电脑关闭了设备统计"))
        "", "ok" -> {}
        else -> out.add(CostNote("上次同步失败", warning = true))
    }
    if (c.missing > 0) {
        // 电脑只放前三台的名字（status.rs 的 COST_MISSING）：多的写「等」（和 Mac App 的 names 一样）
        val names = if (c.missingNames.isEmpty()) "" else c.missingNames.joinToString("、") + (if (c.missing > c.missingNames.size) " 等" else "") + "，"
        out.add(CostNote("还有 " + c.missing + " 台设备未统计在内（" + names + "可能 cca 版本太旧）", warning = true))
    }
    for (d in c.devices) costStale(d, now)?.let { out.add(CostNote(it, warning = true)) }
    return out
}

/** 一台很久没同步上来的设备（放上来的那台电脑自己不说）：「office-imac 周四 15:00 之后的数据还没同步过来」 */
fun Texts.costStale(d: CostDevice, now: Double): String? {
    if (!d.stale || d.me) return null
    return d.syncedEpoch?.let { d.name + " " + pastTime(it, now) + " 之后的数据还没同步过来" } ?: (d.name + " 最近的用量还没同步过来")
}

/**
 * 设备的叫法：放上来的那台电脑「studio-mac（这台电脑）」（Mac App 写「（这台）」，是那台 Mac 自己：在手机上读着像这台手机）。
 * 读屏念这一整句；界面上名字和后面的说明分开画（CostDeviceName：窄的时候只截名字）
 */
fun Texts.costDeviceName(d: CostDevice): String = d.name + (costDeviceMark(d) ?: "")

/** 名字后面的说明：只有放上来的那台电脑有 */
fun Texts.costDeviceMark(d: CostDevice): String? = if (d.me) "（这台电脑）" else null

/**
 * 账号页设备菜单里的一台（Mac App 的 costMenuName）：放上来的那台电脑「studio-mac（这台电脑）」，很久没同步上来的
 * 「office-imac（很久没同步）」（折合金额页那一行是名字后面一个橙色的钟，菜单里只能写字）
 */
fun Texts.costMenuName(d: CostDevice): String = d.name + (costDeviceMark(d) ?: (if (d.stale) "（很久没同步）" else ""))

/** 折合金额页设备菜单里的一台：配对的电脑后面写配对时的名字「studio-mac（工作室的 Mac mini）」（一样的不写），很久没同步上来的「office-imac（很久没同步）」 */
fun Texts.costMenuName(d: CostDeviceEntry): String {
    d.computer?.let { c -> return if (c == d.name) d.name else d.name + "（" + c + "）" }
    return d.name + (if (d.stale) "（很久没同步）" else "")
}

/** 读屏念的一台设备（折合金额页账号下面那几行）：「office-imac 近 12 周 $13.20」 */
fun Texts.costDeviceSpoken(d: CostDevice, days: Boolean): String =
    costDeviceName(d) + (if (days) " 近 30 天 " else " 近 12 周 ") + money(if (days) d.days else d.weeks)

/** 账号页「折合金额」一根柱子也没有时（Mac App 的 costNoUsage）：「最近 12 周没有用量。」「office-imac 最近 30 天没有用量。」 */
fun Texts.costNoUsage(device: String?, days: Boolean): String {
    val what = if (days) "最近 30 天没有用量。" else "最近 12 周没有用量。"
    return device?.let { "$it $what" } ?: what
}

/** 折合金额页看一台设备、它一个账号都没用过时（Mac App 的 costNoAccounts） */
fun Texts.costNoAccounts(device: String): String = device + " 最近没有用过这里的账号。"

/** 折合金额页合计那一块的读屏标签（Mac App 的 costTotalLabel） */
fun Texts.costTotalLabel(device: String?): String = device?.let { "所有账号在 " + it + " 上的折合金额" } ?: "所有账号的折合金额"

/** 「无法识别账号」那一组、合计里那一行的名字 */
val Texts.costOrphanName: String get() = "无法识别账号"

/**
 * 电脑放了「无法识别账号」那一组时（Mac App 的 costUnattributed，cca 3.9.13 起不算进合计时的那一句）：说不算进合计、单独列在最下面；
 * 看一台设备时说那一台的
 */
fun Texts.costOrphanNote(device: String?): String = (device?.let { "$it " } ?: "") + "无法识别账号的用量不计入合计，单独列在最下面。"

/** 以前的 cca（和 3.9.8 以前账号太多、没放那一组的电脑）只放了近 30 天认不出账号的金额：照旧说多少，没算进合计（只有这一个数） */
fun Texts.costUnattributedOld(cents: Long): String = "近 30 天另有 " + money(cents) + " 无法识别属于哪个账号，未计入。"

/** 一组最后那一行（电脑放上来的 removed）的名字（Mac App 的 costRemovedName） */
val Texts.costRemovedName: String get() = "不在列表里的账号"

/** 「不在列表里的账号」名字下面那一行：几个账号，几台电脑时后面写是哪台（Mac App 的 costRemovedEmails 写的是邮箱：电脑不放给手机） */
fun Texts.costRemovedCaption(accounts: Long, machine: String?): String = accounts.toString() + " 个账号" + (machine?.let { " · $it" } ?: "")

/**
 * 有「不在列表里的账号」那几行时合计下面那一句（Mac App 的 costRemovedNote：那边鼠标指着那一行时说，手机上写在合计下面）：哪几种账号
 * （cca 管过的）、也算进了合计（经 Team 同步过的含别的设备上的），不经 cca 登录的不计入；看一台设备时说那一台的
 */
fun Texts.costRemovedNote(device: String?): String =
    if (device == null) {
        "不在列表里的账号（删掉的、Team 不再分配而移出的，别的设备上的第三方 API 账号）的用量也计入合计（经 Team 同步过的账号含别的设备上的），列在各组最后；不经 cca 登录的账号不计入。"
    } else {
        device + " 上不在列表里的账号（删掉的、Team 不再分配而移出的，第三方 API 账号）的用量也计入合计，列在各组最后；不经 cca 登录的账号不计入。"
    }

/** 没有公开价格的模型（Mac App 显示细节时的那一句；手机上写在按模型的那一块下面）：「这些模型没有公开价格，只统计了请求数：x、y（近 12 周 4 次请求）」 */
fun Texts.costUnpriced(models: List<String>, requests: Long): String? {
    if (models.isEmpty()) return null
    return "这些模型没有公开价格，只统计了请求数：" + models.joinToString("、") + (if (requests > 0) "（近 12 周 " + grouped(requests) + " 次请求）" else "")
}

/** 多久以前统计的（账号页「折合金额」最下面）：「电脑上 4 分钟前统计。」；正在做第一次统计、还没统计过时照实说 */
fun Texts.costFreshness(h: HostCost?, now: Double): String? {
    h ?: return null
    if (h.scanning) return "电脑正在统计，首次需要读取全部会话记录。"
    return h.updatedEpoch?.let { "电脑上" + agoPhrase(now - it) + "统计。" } ?: "电脑上还没有统计过。"
}

/** 从什么时候开始有记录，哪些会话算不进来（Mac App 的 costSince，那边在「显示细节」里；手机上写在账号页「折合金额」最下面） */
fun Texts.costSince(epoch: Double, tool: String, now: Double): String {
    val since = "从 " + dayText(epoch, now) + "开始有记录。"
    return when (tool) {
        "codex" -> since + "Codex 0.157 及以后的会话才带有账号信息，更早的无法统计。"
        "agy" -> since + "只有用 cca 启动的 Antigravity 会话能识别账号，直接运行 agy 的会计入「无法识别账号」。"
        else -> since
    }
}

/** 还没有记录（这个账号在那台电脑上没用过，别的设备也没同步来） */
fun Texts.costEmpty(tool: String): String = "还没有记录：用 " + (cliProduct(tool) ?: tool) + " 工作后会显示在这里。"

// ---- 会话与评审（各台电脑放上来的 cost.sessions；Mac App 的 CostTexts.swift 的 costSession…；评审导图的字在 ReviewTexts.kt）

/** 那一页的标题、折合金额页上那一行的名字（Mac App 侧栏那一行）。不叫「会话」「最近的会话」：这里是以前的会话，免得当成「远程会话」那样能接入 */
val Texts.costSessionsTitle: String get() = "会话与评审"

/** 折合金额页上那一行的第二行（Mac App 侧栏那一行的第二行） */
val Texts.costSessionsEntry: String get() = "每个会话的内容、金额和评审"

/** 页面最上面那一句（Mac App 的 costSessionsSubtitle）：数字是什么、只记在那台电脑上、多久以前统计的（几台电脑时说最近的那一次） */
fun Texts.costSessionsSubtitle(hosts: List<HostCost>, now: Double): String {
    val what = "各台电脑上近 14 天每个会话按官方 API 价格折算的金额，不是实际花费；会话只记在那台电脑上，不和别的设备同步。"
    if (hosts.any { it.scanning }) return what + "电脑正在统计…"
    val at = hosts.mapNotNull { it.updatedEpoch }.maxOrNull() ?: return what
    return what + "电脑上" + agoPhrase(now - at) + "统计。"
}

/** 「这一页怎么看」（Mac App 的 costSessionsTip）：怎么分的组、怎么排，怎么续接；正在运行的会话在「远程会话」里接入 */
val Texts.costSessionsTip: String
    get() = "按 Claude Code、Codex、Antigravity 分组，各台电脑的会话放在一起，每个会话写着它的标题；默认最后使用的在前，选「按金额」改为近 14 天金额最多的在前。" +
        "点击一个会话查看时间、token 和模型。打开了并行评审的，切到「评审导图」看每个会话请谁评审过、结果怎样。" +
        "展开后点「续接」，用这个会话原来的账号在电脑上接着它，也可以换一个账号；正在运行的会话在「远程会话」里接入。"

// ---- 续接以前的会话（iPhone 的 CostTexts.swift 里同名的那几句，iPhone 照 Mac 的；手机上是请电脑的启动器接着它，起来了打开它的终端）

val Texts.resume: String get() = "续接"
val Texts.resumeOther: String get() = "换个账号续接"
val Texts.resumePick: String get() = "选一个账号续接"
val Texts.resumeReview: String get() = "带并行评审续接"
val Texts.resuming: String get() = "正在续接…"

/** 「选一个账号续接」下面的一句。手机分不出是哪一种：不在那台电脑的账号列表里了、Team 不再分配、认不出是谁的、会话走别的 Team 的服务器 */
val Texts.resumeWhy: String get() = "原来的账号在这里用不了，选一个账号接着它"

/** 一个能换的也没有 */
fun Texts.resumeNoAccount(tool: String): String = "电脑上没有可用的 " + toolName(tool) + " 账号（账号需要经这个配对所在的服务器中转）"

/** 「带并行评审续接」里那几个账号上面的一行：由谁评审（手机只说是哪种工具的账号） */
fun Texts.resumeReviewNote(by: String): String = "由电脑上选好的 " + toolName(by) + " 账号评审"
val Texts.resumeAsleep: String get() = "电脑暂时收不到请求（可能已休眠、断网，或远程启动的后台进程没有运行）。"

/** 菜单里原来的那个账号 */
fun Texts.resumeWith(name: String): String = "用 " + name + " 续接"

/** 那台电脑还没让这台手机续接：展开的会话下面说怎么打开 */
val Texts.resumeAsk: String
    get() = "想在手机上续接它：先在电脑上的 cca App「远程会话」页为这台手机打开「允许续接会话」（或在电脑的终端运行 cca remote allow 手机名称 resume on）。"

/** 设置里「已配对的电脑」下面那一句（和 manageHint 放在一起） */
val Texts.resumeHint: String
    get() = "电脑上的 cca App「远程会话」页为这台手机打开「允许续接会话」后，可以在「会话与评审」里续接电脑上以前的会话（或在电脑的终端运行 cca remote allow 手机名称 resume on）。"

/** 电脑说没续接：原因码同 launchFailure，和模板无关的照它说；电脑写了原因的（没有记下文件夹、文件夹不在了）照它写的。picked：换了账号 */
fun Texts.resumeFailure(code: String, text: String, picked: Boolean): String =
    when {
        code == "denied" -> "电脑不允许这台手机续接会话。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许续接会话」（或在终端运行 cca remote allow 手机名称 resume on）"
        code == "no_record" -> "电脑上已没有这个会话的记录，列表已刷新"
        code == "running" -> "这个会话在电脑上还开着。请在「远程会话」里接入它，或者先关掉它再续接"
        code == "no_dir" -> nonEmpty(text) ?: "这个会话原来的文件夹已不存在"
        code == "need_account" -> "原来的账号在这里用不了，请选一个账号续接。列表已刷新"
        code == "dropped" -> "Team 不再分配这个账号了，请换一个账号。想接着用它，先在电脑上选择保留。列表已刷新"
        code == "no_account" && !picked -> "原来的账号在电脑上已不存在，请选一个账号续接。列表已刷新"
        code == "other_hub" && !picked -> "原来的账号现在经另一个 Team 的服务器中转，无法从这里续接。请换一个账号，或使用经那个 Team 的配对"
        code == "account_busy" && !picked -> "原来的账号在电脑上打开的会话已达上限，请先结束几个或换一个账号再试"
        else -> launchFailure(code, text, picked = true)
    }

/** 没等到回话（同 launchUnreached） */
fun Texts.resumeUnreached(code: String): String =
    when (code) {
        "no_session", "nohost" -> "电脑暂时收不到请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        "bad_ask" -> "请求无法发送，请把本 App 更新到最新版"
        "refused" -> "电脑不允许这台手机续接会话"
        else -> launchUnreached(code)
    }

/**
 * 一个会话都没有时（Mac App 的 costSessionsEmpty、costSessionsOld）。手机分不出是没有会话还是电脑上的 cca 太旧（3.8.12 起才放上来；
 * 没有会话时电脑不写这一项），两样一起说
 */
val Texts.costSessionsEmpty: String get() = "近 14 天各台电脑上还没有会话（电脑上的 cca 要 3.8.12 以上才会上传会话用量）。"

/** 太长、那几台电脑没放上来（同折合金额页上「账号较多」那两句） */
fun Texts.costSessionsLeftOut(names: List<String>): String = names.joinToString("、") + " 上的账号较多，会话用量没有上传（请在电脑上的 cca App 中查看）。"

/** 按金额看时，没放上来按金额挑的那一份的电脑（Pages.costSessions 的 partial：以前的 cca、太长没放） */
fun Texts.costSessionsPartial(names: List<String>): String =
    names.joinToString("、") + " 没有上传按金额挑的会话（电脑上的 cca 较旧，或者内容太多放不下），这里只按金额排了它最后使用的几个。"

/**
 * 会话那一行的标题（Mac App 的 costSessionTitle）：内容简介（工具给会话起的标题），没有的写「（没有标题）」；评审自己的对话写评的是哪个会话。
 * 以前的 cca 不给简介：照旧写用过的账号
 */
fun Texts.costSessionTitle(x: CostSessionItem): String {
    x.session.reviewOf?.let { return if (it.isEmpty()) "评审" else "评审：$it" }
    return if (x.titled) x.session.topic ?: sessionUntitled else costSessionAccount(x)
}

/**
 * 会话用的账号（Mac App 的 costSessionAccount）：用过的账号（用过几个的是金额最多的那个）；认不出是哪个账号的写「无法识别账号」，
 * 电脑上的账号太多、这个账号没放上来的写「其他账号」
 */
fun Texts.costSessionAccount(x: CostSessionItem): String {
    if (x.session.account == null) return "无法识别账号"
    return x.account?.let { nonEmpty(it.name) } ?: "其他账号"
}

/**
 * 标题下面那一行小字（Mac App 的 costSessionLine）：「studio-mac · 工作 · ~/work/app」：几台电脑的会话放在一起时是哪台电脑、用过的账号（以前的
 * cca 标题就是它，不再写）、工作目录（电脑把主目录写成了 ~；没有的不写）；不写是哪个工具（按工具分组了）。都没有时是空的，那一行不画。
 * 手机上窄，请求数挪到展开以后的「请求」
 */
fun Texts.costSessionLine(x: CostSessionItem, machines: Boolean): String {
    // 目录里的「/」后面不断行（U+2060）：放不下时整个目录挪到第二行，不在「~/」后面断开
    val dir = x.session.dir?.replace("/", "/" + Char(0x2060))
    return listOfNotNull(if (machines) x.peer.name else null, if (x.titled) costSessionAccount(x) else null, dir).joinToString(" · ")
}

/** 展开以后的「评审的会话」：这是评审自己的对话时，它评的那个会话的标题；别的是 null */
fun Texts.costSessionReviewOf(s: HostSession): String? = s.reviewOf?.let { it.ifEmpty { sessionUntitled } }

/** 展开以后的「请求」：「186 次」；只有补上的用量、没有请求时 null */
fun Texts.costSessionRequests(s: HostSession): String? = if (s.requests > 0) grouped(s.requests) + " 次" else null

/** 金额（Mac App 的 costSessionMoney）：都没有公开价格的写「没有公开价格」，有按同系列的标价估算的新模型时前面加「≈」 */
fun Texts.costSessionMoney(s: HostSession): String = if (s.allUnpriced) "没有公开价格" else (if (s.estimated) "≈ " else "") + money(s.cents)

/** 会话里的一个时刻（Mac App 的 costSessionTime）：同 pastTime（今天的写几点，昨天、一周以内的带上是哪天），一周以前的写日期和几点（「11 月 3 日 09:05」） */
fun Texts.costSessionTime(epoch: Double, now: Double): String {
    val t = pastTime(epoch, now)
    val days = ChronoUnit.DAYS.between(dateAt(epoch), dateAt(now))
    return if (days >= 7) t + " " + UsageText.clock(epoch) else t
}

/** 展开以后的「时间」（Mac App 的 costSessionSpan）：「11 月 28 日 09:12 开始，最后使用 14:05」；开始和最后在同一分钟的只写一个 */
fun Texts.costSessionSpan(s: HostSession, now: Double): String {
    val first = costSessionTime(s.firstEpoch, now)
    val last = costSessionTime(s.lastEpoch, now)
    return if (first == last) last else first + " 开始，最后使用 " + last
}

/**
 * 展开以后的「token」（Mac App 的 costSessionTokens）：「输入 12K · 输出 3K · 缓存读 1.2M · 缓存写 40K · 缓存命中 96%」；都是 0 时 null。
 * 缓存命中率和 cca 一个算法（读缓存的 ÷ 输入的三样，CostHitBase），照电脑放上来的 token 算
 */
fun Texts.costSessionTokens(s: HostSession): String? {
    val t = s.tokens ?: return null
    if (t.total <= 0) return null
    val hit = CostHitBase(t.cacheRead, t.input + t.cacheRead + t.cacheWrite).ratio
    return costTokens(t) + (costCacheHit(hit)?.let { " · 缓存命中 $it" } ?: "")
}

/**
 * 展开以后的「模型」（Mac App 的 costSessionModels）：金额最多的几个（电脑给的，最多 3 个）：「claude-opus-5-5 $1.10（20 次）·
 * claude-haiku-4-5 $0.13（12 次）」；估算的前面加「≈」，都没算钱的写「没有公开价格」，只有补上的用量（0 次请求）的不写次数
 */
fun Texts.costSessionModels(s: HostSession): String? {
    if (s.models.isEmpty()) return null
    return s.models.joinToString(" · ") { m ->
        val name = if (m.name.isEmpty()) "未记录模型名" else m.name
        val value = if (m.allUnpriced) "没有公开价格" else (if (m.pricedAs != null) "≈ " else "") + money(m.cents)
        "$name $value" + (if (m.requests > 0) "（" + grouped(m.requests) + " 次）" else "")
    }
}

/** 展开以后下面的几句（Mac App 的 costSessionNotes）：补上的那部分、没算钱的请求、估算的模型（新模型、Codex 的自动审查分开说） */
fun Texts.costSessionNotes(s: HostSession, review: String? = null): List<String> {
    val out = ArrayList<String>()
    if (s.gapCents > 0) out.add("其中 " + money(s.gapCents) + " 是照 Claude Code 自己记的合计补上的（会话记录里没有的那部分）。")
    if (!s.allUnpriced && s.unpricedRequests > 0) out.add("其中 " + grouped(s.unpricedRequests) + " 次请求的模型没有公开价格，未计入金额。")
    val est = s.models.filter { !it.allUnpriced && it.name.isNotEmpty() }.mapNotNull { m -> m.pricedAs?.let { m.name to it } }
    val notes = estimatedNotes(est, review)
    if (notes.isNotEmpty()) out += notes else if (s.estimated) out.add("有的模型暂按别的模型的价格估算（≈）")
    return out
}

/**
 * 读屏念的一行（Mac App 的 costSessionSummary）：「Claude Code，studio-mac，工作，~/work/app，≈ $1.23，最后使用 14:05，评审 6 次」
 * （machines：几台电脑的会话放在一起，写上是哪台）
 */
fun Texts.costSessionSummary(x: CostSessionItem, now: Double, machines: Boolean = false): String {
    val s = x.session
    val parts = arrayListOf(cliProduct(s.tool) ?: s.tool)
    if (machines) parts.add(x.peer.name)
    if (x.titled) parts.add(costSessionAccount(x))
    s.dir?.let { parts.add(it) }
    parts.add(costSessionMoney(s))
    parts.add("最后使用 " + costSessionTime(s.lastEpoch, now))
    s.reviewed?.let { parts.add(reviewedMark(it)) }
    return parts.joinToString("，")
}

/** 按模型那一块的小标题：「按模型 · 近 12 周」「按模型 · 近 30 天」 */
fun Texts.costModelsTitle(days: Boolean): String = "按模型 · " + (if (days) "近 30 天" else "近 12 周")

/** 一个模型的叫法：模型名；会话记录里没写的「未记录模型名」；没有按模型记下的那一部分「未按模型记录的」 */
fun Texts.costModelName(m: CostModel): String {
    val name = m.name ?: return "未按模型记录的"
    return if (name.isEmpty()) "未记录模型名" else name
}

/** 金额那一栏（Mac App 的 costModelMoney）：都没有公开价格的写「没有公开价格」；按同系列的标价估算的新模型前面加「≈」 */
fun Texts.costModelMoney(m: CostModel, days: Boolean): String {
    val x = m.range(days)
    return if (x.allUnpriced) "没有公开价格" else (if (m.pricedAs != null) "≈ " else "") + money(x.cents)
}

/** 名字下面那一行小字（Mac App 右边的两栏：请求数、缓存命中率；手机窄，放在名字下面）：「8,804 次 · 命中 97.3%」；都没有是 null */
fun Texts.costModelSub(x: CostModelRange): String? {
    val parts = listOfNotNull(if (x.requests > 0) grouped(x.requests) + " 次" else null, costCacheHit(x.cacheHit)?.let { "命中 $it" })
    return if (parts.isEmpty()) null else parts.joinToString(" · ")
}

/**
 * 名字下面的第二行小字（Mac App 右边的输入、输出两栏和显示细节时那一行）：这一段的 token「输入 120K · 输出 802K · 缓存读 210M ·
 * 缓存写 4M」；电脑没给、都是 0 时是 null
 */
fun Texts.costModelTokens(x: CostModelRange): String? {
    val t = x.tokens ?: return null
    return if (t.total > 0) costTokens(t) else null
}

/**
 * 读屏（Mac App 的 costModelValue）：「$790，8,804 次请求，缓存命中 97.3%，输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」
 * 「没有公开价格，316 次请求」；有一部分没算钱、按别的模型的价格估算时补一句
 */
fun Texts.costModelValue(m: CostModel, days: Boolean): String {
    val x = m.range(days)
    var s = costModelMoney(m, days)
    if (x.requests > 0) s += "，" + grouped(x.requests) + " 次请求"
    costCacheHit(x.cacheHit)?.let { s += "，缓存命中 $it" }
    costModelTokens(x)?.let { s += "，$it" }
    if (!x.allUnpriced && x.unpricedRequests > 0) s += "，其中 " + grouped(x.unpricedRequests) + " 次没有公开价格、未计入金额"
    val base = m.pricedAs
    if (!x.allUnpriced && base != null) s += "，按 " + base + " 的价格估算"
    return s
}

/** 按模型那一块下面：有估算的模型时说一两句（这一段里没有用量、都没算钱的不算）：价格表里还没有的新模型、Codex 的自动审查分开说 */
fun Texts.costEstimated(rows: List<CostModel>, days: Boolean, review: String? = null): String? {
    val est = rows.filter { !it.range(days).isEmpty && !it.range(days).allUnpriced }.mapNotNull { m -> m.name?.let { n -> m.pricedAs?.let { n to it } } }
    val notes = estimatedNotes(est, review)
    return if (notes.isEmpty()) null else notes.joinToString("\n")
}

/** 估算的那几句（Mac App 的 estimatedNotes，同 cca 的 estimated_notes）：价格表里还没有的新模型一句，Codex 的自动审查另一句，说在哪换 */
private fun Texts.estimatedNotes(est: List<Pair<String, String>>, review: String?): List<String> {
    val fresh = est.filter { it.first != review }
    val out = ArrayList<String>()
    fresh.firstOrNull()?.let { first ->
        out.add(
            if (fresh.size == 1) "检测到新模型 " + first.first + "：cca 的价格表中还没有它，暂按 " + first.second + " 的价格估算（≈）"
            else "检测到新模型 " + fresh.joinToString("、") { it.first } + "：cca 的价格表中还没有，暂按同系列的价格估算（≈）",
        )
    }
    est.firstOrNull { it.first == review }?.let { r ->
        out.add("Codex 的自动审查（" + r.first + "）官方没有公开价格，按 " + r.second + " 的价格估算（≈），在电脑的设置或远程管理里可以换")
    }
    return out
}

// ---- Codex 的自动审查按哪个模型折算（那台电脑的 cost_review）

/** 远程管理菜单里那一项（Mac App 设置里那一栏的名字） */
val Texts.costReviewLabel: String get() = "Codex 自动审查的等效模型"

/** 子菜单里的一项（Mac App 的 costReviewChoice）：电脑给的好读的名字，默认的那个后面写「（默认）」 */
fun Texts.costReviewChoice(c: HostCostReview.Choice, default: String): String = if (c.id == default) c.name + "（默认）" else c.name

/** 那一项下面的小字：现在按哪个 */
fun Texts.costReviewNow(r: HostCostReview): String = "现在按 " + (r.choices.firstOrNull { it.id == r.pricedAs }?.name ?: r.pricedAs)

// ---- 用量统计

/** 平均每周用到多少：「63%」；一周都还没过完时是 null */
fun Texts.weeksAverage(s: UsageWeeksSummary): String? {
    val avg = s.averagePercent ?: return null
    return if (s.weeks > 0) "$avg%" else null
}

/** 几周用完、几周没用到一半（平均数下面那一行）；都没有时是空的 */
fun Texts.weeksNotes(s: UsageWeeksSummary): List<String> =
    (if (s.maxed > 0) listOf(s.maxed.toString() + " 周用完") else emptyList()) + (if (s.underHalf > 0) listOf(s.underHalf.toString() + " 周不到一半") else emptyList())

/** 一组的名字（Mac App 的 Texts.department） */
fun Texts.department(tool: String): String =
    when (tool) {
        "claude" -> "Claude 账号"
        "codex" -> "ChatGPT 账号"
        "agy" -> "Gemini 账号"
        else -> toolName(tool) + " 账号"
    }

// ---- 总览

/**
 * 电脑上开着什么：「Claude App 开着 · 终端里 2 个会话，已 12 分钟，本次 $3.42」（Mac App 的 Texts.working）。本次是状态栏记下的
 * 这几个会话这次合计花了多少，不是全部会话的写「其中 1 个本次 $1.25」
 */
fun Texts.working(a: AccountStatus, now: Double): String {
    val parts = ArrayList<String>()
    if (a.appOpen) parts.add(appLabel(a.tool) + " 开着")
    if (a.cliSessions > 0) {
        var s = if (a.cliSessions == 1L) "终端里在用" else "终端里 " + a.cliSessions + " 个会话"
        a.cliSince?.let { since -> s += "，" + (if (now - since < 60) "刚开始" else "已 " + span(now - since)) }
        a.usdCents?.let { c -> s += (if (a.usdSessions > 0) "，其中 " + a.usdSessions + " 个本次 " else "，本次 ") + money(c) }
        parts.add(s)
    }
    return if (parts.isEmpty()) "在用" else parts.joinToString(" · ")
}

// ---- 共享与同步（Mac App 的 teamStanding、teamState、teamServerUpdate、teamSummary、teamEntries、teamBrowser）

/** 这台电脑和这个 Team 是什么关系：身份牌上档位后面的那半句（Mac App 的 teamStanding） */
fun Texts.teamStanding(owner: Boolean, admin: Boolean): String = if (owner) "你创建的" else if (admin) "你是管理员" else "你是成员"

/** Team 那一行状态：照 cca 给的说（没同步成、被移除时 cca 给了原因） */
fun Texts.teamState(t: HostTeam): String =
    when (t.state) {
        "ok" -> if (t.seq > 0) "配置已同步" else "已同步"
        "pending" -> "配置未同步"
        "local" -> "未连接同步服务器"
        "removed" -> nonEmpty(t.error) ?: "这台电脑已被管理员移除"
        "lost" -> nonEmpty(t.error) ?: "服务器上没有这台电脑的记录：请等管理员重新登记"
        else -> nonEmpty(t.error)?.let { "配置同步失败：$it" } ?: "配置同步失败"
    }

/** Team 的服务器要更新：少了什么，谁来更新 */
fun Texts.teamServerUpdate(t: HostTeam): String? {
    val u = t.update ?: return null
    val why = nonEmpty(u)?.let { "：$it" } ?: ""
    return if (t.isOwner) "服务器需要更新" + why + "。请在这台电脑上的 cca App 中更新（数据不变，更新时服务器会暂停几秒）"
    else "服务器需要更新" + why + "。请联系创建这个 Team 的管理员更新服务器"
}

/** 这台电脑在里面叫什么、给了它几个账号、服务器（host 是 false 时不写服务器：写在 Team 那一块的标题下面了） */
fun Texts.teamSummary(t: HostTeam, host: Boolean = true): String {
    val parts = ArrayList<String>()
    nonEmpty(t.device)?.let { parts.add("设备名 $it") }
    parts.add(if (t.accounts > 0) "已分配 " + t.accounts + " 个账号" else "未分配账号")
    if (host) nonEmpty(t.host)?.let { parts.add(it) }
    return parts.joinToString(" · ")
}

/** Team 里入口的那一句（Mac App 的 teamEntries；那台电脑给了 entries、有入口时才有）：有几个、它现在经哪条路连服务器 */
fun Texts.teamEntries(t: HostTeam): String? {
    val e = t.entries?.takeIf { it.isNotEmpty() } ?: return null
    val n = "入口 " + e.size + " 个"
    nonEmpty(t.via)?.let { return n + " · 这台电脑现在经 " + it + " 连接服务器" }
    return if (t.state == "ok") n + " · 这台电脑现在直接连接服务器" else n
}

/** 管理员的标签：建 Team 的那台「管理员」，别的管理员授予的「管理员（受托）」；成员没有 */
fun Texts.teamRole(t: HostTeam): String? = if (t.isAdmin) (if (t.isOwner) "管理员" else "管理员（受托）") else null

/** Team 的「浏览器服务」那一行：给几个账号启用了、付费的什么时候到期（后面还排着别的档位时说接着用哪一档）；到期了说现在怎样（Mac 的 teamBrowser） */
fun Texts.teamBrowser(p: HostBrowserPlan, now: Double): String {
    val day = p.expiresEpoch?.let { dayText(it, now) }
    if (p.expired) {
        return "浏览器服务的 " + p.label + " 套餐" + (day?.let { " " + it } ?: "") + "到期了：启用过的照常能用，再启用账号按免费版算，云端存不了新的备份"
    }
    val then = p.laterLabel?.let { "，之后接着用 " + it } ?: ""
    return "浏览器服务：" + p.used + "/" + p.max + " 个账号用独立浏览器" + (if (p.paid) day?.let { "，" + it + "到期" + then } ?: "" else "")
}

/** 浏览器服务的档位徽章念什么：和账号自己的套餐（Claude 的 Max 这些）分清楚（Mac 的 browserPlanName） */
fun Texts.browserPlanName(label: String): String = "浏览器服务：" + label + " 套餐"
