// 「共享会话」那一页（iPhone 的 Model/Share.swift，Mac App 的 RemoteShareDraft；docs/dev/remote.md「会话共享」）：经远程管理请那台电脑共享、停止共享
// （:kit 的 Share.kt），请求在 AppModel 里（openShare、fetchShare、share……）。和 AppState 一样是不变的：改的时候 copy，
// key 认是哪一次打开的（关了再开、换了一页以后回来的回话不改新的那一页）
package com.cca.remote.model

import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.SessionSharing
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.ShareMember
import com.cca.remote.kit.SharedLink
import com.cca.remote.ui.Texts
import com.cca.remote.ui.shareNoList

/** 电脑上的 cca 要先问的（让对方操作、给 Team 外面的链接）：它问的几句原样在手机上问，同意了带着同意再请一次 */
data class ShareAsk(
    /** 同意了要发的那一样（granted 是 true 的） */
    val op: ManageOp,
    val title: String,
    val question: String,
    val detail: String,
)

/** 「共享会话」那一页：哪台电脑上的哪个会话，给 Team 里的哪几台、能做什么、多久；给 Team 外面的人开的链接；正在共享给谁 */
data class SharePage(
    /** 第几次打开的（AppModel 给的，回话照它认这一页还在不在） */
    val key: Long,
    val peer: Peer,
    /** 共享哪个会话（打开这一页时列表里的那一份） */
    val session: RemoteSession,
    /** 给谁：false 是 Team 里的设备，true 是 Team 外面的人（开一个链接） */
    val outside: Boolean = false,
    /** Team 里能共享给哪几台（那台电脑问 Team 的服务器要来的）；还没要到、没要成是 null */
    val members: List<ShareMember>? = null,
    /** 还有几台没列出来（设备太多：在电脑上共享给它们） */
    val more: Long = 0,
    /** 会话走哪个 Team 的服务器（给人看的名字） */
    val team: String? = null,
    /** 设备没要到的原因 */
    val membersError: String? = null,
    val loading: Boolean = false,
    /** 挑中的设备（编号） */
    val chosen: Set<String> = emptySet(),
    /** 让它们操作（电脑上的 cca 会先问）；默认只能看 */
    val control: Boolean = false,
    val life: ShareLife = ShareLife.End,
    val linkLife: ShareLife = ShareLife.Hour,
    /** 现在共享给了谁 */
    val shares: List<SessionShare> = emptyList(),
    /** 刚开好的链接（只在内存里，关掉这一页就没有了） */
    val link: SharedLink? = null,
    /** 正在请电脑共享、停止共享（按钮先停用） */
    val busy: Boolean = false,
    /** 做成了什么（电脑上的 cca 说的那句）、没做成的原因 */
    val done: String? = null,
    val error: String? = null,
    /** 电脑说没有这个会话了；列表里看不到它了（那台电脑一时没连着服务器的话，回来了就又有） */
    val over: Boolean = false,
    val missing: Boolean = false,
    /** 电脑上的 cca 要先问的（这一页上弹出来问） */
    val ask: ShareAsk? = null,
    /** 共享给了谁改过几次：问的时候以后又改过的，问到的那一份共享是旧的（took 的 since） */
    val changes: Int = 0,
) {
    /** 会话已经结束了：共享不了了 */
    val ended: Boolean get() = over || missing

    /** 挑中的设备，照列出来的先后 */
    val picked: List<String> get() = members.orEmpty().map { it.id }.filter { it in chosen }

    fun isChosen(m: ShareMember): Boolean = m.id in chosen

    /** 挑一台、不挑了：一个会话最多共享给几个，一次挑的不超过它 */
    fun choose(m: ShareMember, on: Boolean): SharePage =
        if (!on) copy(chosen = chosen - m.id) else if (chosen.size < ManageOp.shareMax) copy(chosen = chosen + m.id) else this

    /** 这台现在有的共享（再共享一次就是换掉它） */
    fun current(m: ShareMember): SessionShare? = shares.firstOrNull { it.member == m.id }

    val canShare: Boolean get() = !busy && !ended && picked.isNotEmpty()
    val canMakeLink: Boolean get() = !busy && !ended

    /** 刚开好的链接现在怎么样了：还没人打开、打开了，或者已经没有了（到期作废、停掉了） */
    val linkShare: SessionShare? get() = link?.let { l -> shares.firstOrNull { it.id == l.id } }

    /** 问到了能共享给谁、现在共享给了谁；since：问的时候的 changes（那以后又改过的话，问到的共享是旧的，只换设备） */
    fun took(s: SessionSharing, since: Int): SharePage {
        val known = s.members
        return copy(
            members = known,
            more = s.more,
            team = s.team ?: team,
            membersError = if (known == null) s.error ?: Texts.shareNoList else null,
            chosen = chosen.filter { id -> known.orEmpty().any { it.id == id } }.toSet(),
            shares = if (since == changes) s.shares else shares,
        )
    }

    /** 共享、停止做完了：电脑说的现在共享给了谁；null 是会话已经不在了 */
    fun took(now: List<SessionShare>?): SharePage {
        val next = copy(changes = changes + 1)
        return if (now == null) next.gone() else next.copy(shares = now)
    }

    fun gone(): SharePage = copy(over = true, shares = emptyList())

    /** 收起链接（再开一个） */
    fun forgetLink(): SharePage = copy(link = null)
}
