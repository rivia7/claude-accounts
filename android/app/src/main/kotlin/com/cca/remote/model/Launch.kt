// 远程启动、远程管理在 App 这一层用的（iPhone 的 AppModel.swift 里同名的几样、LaunchSheet 的 same / opening、TerminalGrid）：
// 「新建会话」那一页开在哪台电脑上，电脑上的 cca 要先问的，一起恢复默认别名之前问优先用哪个 Team 的，「调整顺序」那一页，新会话照多大起
package com.cca.remote.model

import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostResume
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.LaunchRiskPrompt
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer

/**
 * 「新建会话」那一页在哪台电脑上起；account：先选上的账号（账号页里点的「新建会话」：那个账号的编号，只列用得了它的模板）；template：先选上的模板的
 * 编号，choosing：直接打开「选择项目」那一页（这两样截图用：TestDriver 的 --es screen launch-project、launch-projects）
 */
data class LaunchTarget(val peer: Peer, val account: String? = null, val template: String? = null, val choosing: Boolean = false)

/**
 * 电脑上的 cca 要先问的（远程管理的重置额度：会用掉一次重置机会；一起恢复默认别名：要改的那张单子；删除 Team 不再分配的账号：和 cca rm
 * 一样）：它问的几句原样在手机上问，同意了带上同意再请一次。op：同意了要发的那一样（重置额度、删除账号：granted 是 true 的；恢复默认别名：
 * 带着那张单子的编号）；confirm、destructive：同意的那个按钮怎么写、是不是红的（重置额度用掉的机会回不来，删了的账号要重新登录）
 */
data class ManageAsk(
    val peer: Peer,
    val op: ManageOp,
    val title: String,
    val question: String,
    val detail: String,
    val confirm: String = "重置",
    val destructive: Boolean = true,
)

/** 一起恢复默认别名之前问优先用哪个 Team 给的（有账号在几个 Team 里都有别名：和电脑上的 cca 问的一样，alias.team_all）。teams：先出现的在前 */
data class AliasResetAsk(val peer: Peer, val teams: List<AliasResetTeam>, val message: String)

/** 一个 Team：按配对算的编号（AccountTeamAlias.id）、名字、给了其中几个（在几个 Team 里都有别名的那几个账号里） */
data class AliasResetTeam(val id: String, val name: String, val count: Int)

/** 「调整顺序」那一页开着的：哪台电脑上哪个工具的账号 */
data class ReorderTarget(val peer: Peer, val tool: String)

/** 「机型和系统」那一页开着的：给哪台电脑上哪个账号（编号：AccountStatus.id）的浏览器选（BrowserPickScreen） */
data class BrowserPickTarget(val peer: Peer, val account: String)

/** 「Claude 墓碑」页上标的一项：哪台电脑上的哪个账号（那一页上的编号）的套餐、来源、属于哪个 Team（iPhone 的 CemeteryMark；AppModel.markCemetery） */
data class CemeteryMark(val pid: String, val account: String, val item: HostCemetery.MarkItem)

/** 标成了什么（空的是清掉标记），电脑标好了没有（done：标好的时候，null 是还排着队、正在请） */
data class CemeteryMarked(val value: String, val done: Double? = null)

/**
 * 「会话与评审」里以前的一个会话，要续接它（用量的一行、评审导图的一张卡片；iPhone 的 PastSession）。topic、dir：内容简介、在哪个目录，刚打开的
 * 终端上先写着，接上以后照电脑说的
 */
data class PastSession(val peer: Peer, val tool: String, val resume: HostResume, val topic: String?, val dir: String?)

/**
 * 请电脑的启动器做的：照模板起一个新的（dir：选的项目，模板写了文件夹的是 null），或者续接以前的一个（account：换成的账号，null 是它原来的）；
 * iPhone 的 LaunchRiskAsk.What
 */
sealed interface LaunchWhat {
    data class Template(val template: LaunchTemplate, val account: LaunchAccount?, val dir: String?, val line: String?) : LaunchWhat

    data class Session(val past: PastSession, val account: AccountStatus?) : LaunchWhat
}

/** 远程启动、续接会话命中启动前风控拦截（LAUNCHED 的 risk_confirm）：在手机上弹出风险说明与放行方式，确认后带 grant 再请一次 */
data class LaunchRiskAsk(
    val peer: Peer,
    val what: LaunchWhat,
    /** 打开了并行评审（确认以后照样带上） */
    val review: Boolean,
    val prompt: LaunchRiskPrompt,
)

/** 能挑的账号是不是「账号」页里的这一个：编号是同一个（都按这个配对算），对不上的再照账号摘要找（iPhone 的 LaunchSheet.same） */
fun sameAccount(a: LaunchAccount, s: AccountStatus): Boolean = a.id == s.id || (a.aid.isNotEmpty() && a.aid == s.aid)

/** 开场白：换行、制表符这些控制字符换成空格，去掉两头的空白；什么都没写是不带（iPhone 的 LaunchSheet.opening） */
fun openingLine(s: String): String? {
    val out = StringBuilder()
    var i = 0
    while (i < s.length) {
        val cp = s.codePointAt(i)
        i += Character.charCount(cp)
        if (Character.getType(cp) == Character.CONTROL.toInt()) out.append(' ') else out.appendCodePoint(cp)
    }
    return out.toString().trim().ifEmpty { null }
}

/** 开场白有几个字（按 Unicode 码位，和 LaunchAsk.lineMax 一样算） */
fun lineLength(s: String): Int = s.codePointCount(0, s.length)

/**
 * 新会话（远程启动）照多大起（iPhone 的 TerminalGrid）：这台手机上次在会话里打字时的终端大小（新的宿主那时照它排会话；记在设置里，键和
 * iPhone 的一样）。还没打过字的照屏幕算（guess：界面照窗口和终端的字号算好告诉的，Root）：宽是放得下的列数，高只算一半（终端打开时键盘
 * 弹出来，差不多占掉下面一半：宁可矮一点，高了的话新会话开头的那几行在屏幕上面、看到的是下面空着的那一截）。夹到 LaunchAsk 的范围里。
 * 只管起的时候：起来以后手机上一打字，会话就照这块屏幕排
 */
class TerminalGrid(private val prefs: Prefs) {
    /** 照屏幕算的（列、行）：还没告诉过是 80×24 */
    var guess: Pair<Int, Int> = 80 to 24

    /** 打了字（TerminalSession.send）：记下这块屏幕排得下的大小 */
    fun remember(cols: Int, rows: Int) {
        val v = cols.toString() + "," + rows
        if (prefs.get(KEY) != v) prefs.set(KEY, v)
    }

    val forLaunch: Pair<Int, Int>
        get() {
            val last = prefs.get(KEY)?.split(',')?.mapNotNull { it.trim().toIntOrNull() }?.takeIf { it.size == 2 }?.let { it[0] to it[1] }
            val (c, r) = last ?: guess
            return LaunchAsk.clamp(c, r)
        }

    companion object {
        const val KEY = "terminalGrid"

        /**
         * 照窗口算（Root）：width、height 是去掉系统栏的窗口（dp），cellW、cellH 是终端的一格（dp）。顶上那一栏（64）不算，高再减半；
         * 一格是 0 的照 80×24
         */
        fun guessOf(width: Float, height: Float, cellW: Float, cellH: Float): Pair<Int, Int> {
            if (cellW <= 0f || cellH <= 0f) return 80 to 24
            return (width / cellW).toInt() to ((height - 64f) / cellH).toInt() / 2
        }
    }
}
