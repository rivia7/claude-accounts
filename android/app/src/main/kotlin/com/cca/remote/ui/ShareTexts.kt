// 会话共享的说法（iPhone 的 ShareTexts.swift，一字不差）：上面一半和 Mac App 的 ShareTexts.swift 同名（能做什么照 cca 的说法：只能看、能操作），
// 下面是手机上才有的（会话那一行里的一句、打开别人给的链接那几页）
package com.cca.remote.ui

import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.Peer
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.UsageText

val Texts.shareMenu: String get() = "共享…"
val Texts.shareTitle: String get() = "共享会话"
val Texts.shareAbout: String
    get() = "对方看到的就是这个会话的终端，看不到别的会话。内容端到端加密，服务器看不到；随时可以停止，会话结束后也就没有了。"
val Texts.shareInside: String get() = "Team 里的设备"
val Texts.shareOutside: String get() = "Team 外面的人"
val Texts.shareOutsideAbout: String
    get() = "给一个链接，对方只能看，打不了字。10 分钟内有效，只能一台设备打开：手机用 cca App 扫码，电脑在 cca 里粘贴链接，都不用加入 Team。"
val Texts.shareNoMembers: String get() = "这个 Team 里还没有别的设备"
val Texts.shareViewNote: String get() = "看得到终端里的内容，打不了字"
val Texts.shareControlNote: String get() = "对方打的字和你自己打的一样，能让它改文件、跑命令；共享前会先问你一次"
val Texts.shareNow: String get() = "正在共享"
val Texts.shareStop: String get() = "停止共享"
val Texts.shareGroup: String get() = "共享给你的"
val Texts.shareHide: String get() = "不再显示"
val Texts.shareLinkGone: String get() = "这个链接已经作废了"

fun Texts.shareAccess(control: Boolean): String = if (control) "能操作" else "只能看"

fun Texts.shareLife(l: ShareLife): String =
    when (l) {
        ShareLife.End -> "到会话结束"
        ShareLife.HalfHour -> "30 分钟"
        ShareLife.Hour -> "1 小时"
        ShareLife.Workday -> "8 小时"
        ShareLife.Day -> "1 天"
        ShareLife.Week -> "7 天"
    }

/** Team 里一台设备多久前来过：「在线」「3 小时前在线」「还没来过」 */
fun Texts.shareSeen(age: Double?): String =
    when {
        age == null -> "还没来过"
        age < 180 -> "在线"
        else -> agoPhrase(age) + "在线"
    }

/** 到什么时候：「到 15:30」「到 明天 09:00」「到会话结束」 */
fun Texts.shareUntil(epoch: Double?, now: Double): String = if (epoch == null) "到会话结束" else "到 " + UsageText.backTime(epoch, now)

/** 共享给了谁：设备的名字；链接还没人打开的说一声 */
fun Texts.shareName(s: SessionShare): String = if (s.waiting) "还没人打开的链接" else nonEmpty(s.name) ?: s.id.take(8)

/** 它的第二行：「能操作 · 到会话结束 · 正在看」「Team 外面的 · 只能看 · 到 15:30」「只能看 · 15:30 以前有效」 */
fun Texts.shareDetail(s: SessionShare, now: Double): String {
    if (s.waiting) {
        return listOfNotNull(shareAccess(false), s.until?.let { UsageText.backTime(it, now) + " 以前有效" }).joinToString(" · ")
    }
    return listOfNotNull(
        if (s.outside) "Team 外面的" else null,
        shareAccess(s.control),
        shareUntil(s.until, now),
        if (s.watching) "正在看" else null,
    ).joinToString(" · ")
}

/** 别人共享给你的那一行：在哪台机器上、共享到什么时候：「小王的 MacBook · 共享到 15:30」 */
fun Texts.sharedDetail(p: Peer, now: Double): String =
    listOf(nonEmpty(p.name) ?: "另一台机器", "共享" + shareUntil(p.share?.until, now)).joinToString(" · ")

/** 刚开好的链接下面那一句：还没人打开 / 谁打开了 / 作废了 */
fun Texts.shareLinkState(s: SessionShare?, now: Double): String {
    if (s == null) return shareLinkGone
    if (s.waiting) return "还没人打开" + (s.until?.let { "，" + UsageText.backTime(it, now) + " 以前有效" } ?: "")
    return "「" + shareName(s) + "」打开了：只能看，" + shareUntil(s.until, now)
}

// ---- 手机上才有的

val Texts.shareNoList: String get() = "无法获取 Team 里的设备"

/** 电脑回的看不懂（两边的版本对不上） */
val Texts.shareUnreadable: String get() = "电脑回的内容无法识别，请把本 App 和电脑上的 cca 都更新到最新版"
val Texts.shareEnded: String get() = "这个会话已经结束了"

/** 复制了链接 */
val Texts.shareCopied: String get() = "链接已复制：只发给要看的那个人"

/** 设备太多，没都列出来 */
fun Texts.shareMore(n: Long): String = "还有 " + n + " 台没列出来：要共享给它们，请在电脑上操作"

/** 会话那一行里（共享着的）：给了几个（含还没人打开的链接） */
fun Texts.shareRow(n: Long): String = if (n > 1) "正在共享（" + n + " 个）" else "正在共享"

/** 会话列表里只有别人共享来的（没配对过电脑）时底下那一句 */
val Texts.sharedOnlyFooter: String
    get() = "这里是别人共享给你的会话：只能看，到时间或者对方停止共享后就没有了。要看自己电脑上的会话，先和那台电脑配对。"

/** 欢迎页、扫码那一页说的 */
val Texts.sharedScanHint: String get() = "别人把会话共享给你时，也是扫描对方的二维码，或者粘贴对方发来的链接。"

/** 共享来的会话还没查到（正在查、没连上服务器）时的名字 */
val Texts.sharedSession: String get() = "共享的会话"

val Texts.openShareTitle: String get() = "打开共享的会话"

fun Texts.openShareAsk(machine: String?): String = nonEmpty(machine)?.let { "打开「" + it + "」共享给你的会话？" } ?: "打开别人共享给你的会话？"

val Texts.openShareNote: String get() = "只能看，打不了字。这个链接只能一台设备打开：打开以后，别的手机、电脑就不能再用它了。"

/** 正在打开的那一页：谁共享的、经哪台服务器 */
fun Texts.openShareFrom(inv: PairInvite): String = "「" + (nonEmpty(inv.machine) ?: "对方") + "」共享的会话，经 " + inv.server.host + " 中转"

fun Texts.openShareDone(p: Peer): String = "已打开「" + p.name + "」共享的会话"

/** 打开好了的那一页的说明：到什么时候、以后在哪里看 */
fun Texts.openShareDoneNote(p: Peer, now: Double): String =
    "只能看，共享" + shareUntil(p.share?.until, now) + "。之后在「远程会话」的「" + shareGroup + "」里可以再打开。"

val Texts.openShareFailed: String get() = "没能打开"

/** 「不再显示」以后底下说的 */
fun Texts.sharedHidden(p: Peer): String = "已去掉「" + p.name + "」共享给你的会话"
