// 实际模型的说法（账号详情页的「实际模型」一节；iPhone 的 ActualTexts.swift）：和 Mac App 的 Texts.actual…、iPhone 的同名几个一字不差；手机上不排成表，
// 一种一行，下面一句是选的模型、来源、时间（actualDetail）
package com.cca.remote.ui

import com.cca.remote.kit.ActualModels
import java.time.Instant
import java.time.ZoneId

val Texts.actualTitle: String get() = "实际模型"

/** 这一节比的是什么 */
val Texts.actualCaption: String get() = "每次请求选的模型，和服务器报的、实际回答的模型是否一致。"

/** 无法识别账号的那一段：名字、它下面的说明 */
val Texts.actualUnattributed: String get() = "无法识别账号"
val Texts.actualUnattributedNote: String
    get() = "Antigravity App 里的请求、直接运行 agy 的请求：各 Gemini 账号共用同一份会话库，无法识别属于哪个账号。"

/** 最后那一句：只比对名字，不是模型检测 */
val Texts.actualFootnote: String
    get() = "只比对服务器报的模型名：名称一致不代表没有「降智」，那个用「模型检测」查。变体是名称比选的模型多出几段的版本（多半是灰度、试验中的）。"

/** 结论的叫法（先换成认得的：ActualModels.Row.shownVerdict；cca 以后多出的别的结论当不一致） */
fun Texts.actualVerdict(v: String): String =
    when (v) {
        "same" -> "一致"
        "variant" -> "变体"
        else -> "不一致"
    }

/** 请求是从哪来的（不认得的照 cca 给的写） */
fun Texts.actualSource(s: String): String =
    when (s) {
        "cli" -> "命令行"
        "app" -> "App"
        else -> s
    }

/** 那一句：「近 30 天 1,234 次请求，其中 12 次与选的模型不一致」「近 30 天 1,234 次请求，实际回答的都是选的模型」 */
fun Texts.actualSummary(m: ActualModels): String {
    val head = "近 " + m.days + " 天 " + grouped(m.requests.toLong()) + " 次请求，"
    return head + (if (m.differs > 0) "其中 " + grouped(m.differs.toLong()) + " 次与选的模型不一致" else "实际回答的都是选的模型")
}

/** 这个账号没有记录（无法识别账号的有） */
fun Texts.actualNone(days: Int): String = "近 $days 天没有请求记录。"

/** 没列出的还有几种 */
fun Texts.actualMore(n: Int): String = "还有 $n 种没有列出。"

/** 一种有几次请求：「1,503 次」 */
fun Texts.actualRequests(n: Int): String = grouped(n.toLong()) + " 次"

/** 头一次到最近一次（都是所在的小时）：同一天只写一个，同一个月的后面只写日（「12 月 24 日–25 日」） */
fun Texts.actualDays(r: ActualModels.Row, now: Double, zone: ZoneId = ZoneId.systemDefault()): String {
    val first = r.firstEpoch ?: r.lastEpoch ?: return ""
    val last = r.lastEpoch ?: r.firstEpoch ?: return ""
    val head = dayText(first, now, zone)
    val a = Instant.ofEpochMilli((first * 1000).toLong()).atZone(zone).toLocalDate()
    val b = Instant.ofEpochMilli((last * 1000).toLong()).atZone(zone).toLocalDate()
    if (a.year == b.year && a.monthValue == b.monthValue) {
        return if (a.dayOfMonth == b.dayOfMonth) head else head + "–" + b.dayOfMonth + " 日"
    }
    return head + "–" + dayText(last, now, zone)
}

/** 一种下面的那一句：选的模型（一致的不写）、来源（有 App 里的请求时才写）、时间：「选的模型 Gemini Carbon (High) · App · 12 月 24 日–25 日」 */
fun Texts.actualDetail(r: ActualModels.Row, source: Boolean, now: Double, zone: ZoneId = ZoneId.systemDefault()): String =
    listOfNotNull(r.asked?.let { "选的模型 $it" }, if (source) actualSource(r.source) else null, nonEmpty(actualDays(r, now, zone))).joinToString(" · ")
