// 多账号协作的看板、判别器的偏好表那两页（iPhone 的 Model/Swarm.swift；docs/dev/swarm.md「共享看板和判别器」）：经远程管理向那台电脑要
// （:kit 的 Board.kt），请求在 AppModel 里（openBoard、loadBoard、openRoute……）。和 AppState 一样是不变的：改的时候 copy，
// key 认是哪一次打开的（关了再开、换了一页以后回来的回话不改新的那一页）
package com.cca.remote.model

import com.cca.remote.kit.Peer
import com.cca.remote.kit.SwarmBoard
import com.cca.remote.kit.SwarmRoute
import com.cca.remote.kit.SwarmRouteChoice
import com.cca.remote.kit.SwarmRouteKind

/** 「看板」那一页：哪台电脑上的哪次协作、要到的看板、展开看的全文 */
data class SwarmBoardPage(
    /** 第几次打开的（AppModel 给的，回话照它认这一页还在不在） */
    val key: Long,
    val peer: Peer,
    /** 协作的编号（领队的 SwarmTag.id） */
    val swarm: String,
    /** 领队的会话的叫法（标题下面写它） */
    val lead: String,
    /** 要到的看板（还没要到是 null） */
    val board: SwarmBoard? = null,
    /** 没要到的原因（有看板时也可能有：这一次没刷新成） */
    val error: String? = null,
    val loading: Boolean = false,
    /** 正在要的时候又要了一次（看板又变了、下拉刷新）：这一次回来再要一次 */
    val again: Boolean = false,
    /** 展开着的全文（编号 → 全文）、正在要全文的、没要到的原因 */
    val opened: Map<Long, String> = emptyMap(),
    val fetching: Set<Long> = emptySet(),
    val fullErrors: Map<Long, String> = emptyMap(),
) {
    /** 协作编号的头 8 位（终端里 cca swarm board 认它） */
    val short: String get() = swarm.take(8)
}

/** 「判别器」那一页：那台电脑上的偏好表，正在改的那一类和挑的模型 */
data class SwarmRoutePage(
    val key: Long,
    val peer: Peer,
    val route: SwarmRoute? = null,
    val error: String? = null,
    val loading: Boolean = false,
    val saving: Boolean = false,
    /** 正在改的那一类（SwarmRoute.kindIDs 里的；null 是没在改）、挑好的先后 */
    val editing: String? = null,
    val picked: List<SwarmRouteChoice> = emptyList(),
) {
    /** 改这一类：从它现在的先后开始 */
    fun edit(k: SwarmRouteKind): SwarmRoutePage = copy(editing = k.kind, picked = k.models, error = null)

    fun cancel(): SwarmRoutePage = copy(editing = null, picked = emptyList())

    /** 还能加的（能选的里面没挑的，照电脑给的先后） */
    val addable: List<SwarmRouteChoice> get() = route?.choices.orEmpty().filter { it !in picked }
    val canAdd: Boolean get() = picked.size < SwarmRoute.modelsMax && addable.isNotEmpty()

    fun add(c: SwarmRouteChoice): SwarmRoutePage = if (!canAdd || c in picked) this else copy(picked = picked + c)

    fun remove(c: SwarmRouteChoice): SwarmRoutePage = copy(picked = picked - c)

    /** 往前（by -1）、往后（by 1）挪一个 */
    fun move(c: SwarmRouteChoice, by: Int): SwarmRoutePage {
        val i = picked.indexOf(c)
        if (i < 0 || i + by !in picked.indices) return this
        val next = picked.toMutableList()
        next[i] = next[i + by]
        next[i + by] = c
        return copy(picked = next)
    }

    /** 和电脑上现在的不一样（保存才有用） */
    val changed: Boolean
        get() {
            val k = editing ?: return false
            val now = route?.kind(k) ?: return false
            return now.models != picked
        }
}
