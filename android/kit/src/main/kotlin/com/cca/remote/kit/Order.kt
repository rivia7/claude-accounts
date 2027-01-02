// 会话列表里会话的先后（Order.swift；App 的「远程会话」页拖动排的）：会话编号排成一列，App 记下来。各台电脑的会话各排各的：
// 记着的照记着的先后，没记着的（新起的会话）照原来的先后接在后面。会话结束了编号不会再出现：刚排过的那一组写在最前面，最多记
// limit 个，多了的从最后去掉（早就结束了的会话）。和 Mac App 的 RemoteOrder、iPhone 的 SessionOrder 是同一个规矩
package com.cca.remote.kit

class SessionOrder(ids: List<String> = emptyList()) {
    /** 记着的那一列：重复的、空的去掉，最多 limit 个 */
    var ids: List<String> =
        run {
            val seen = HashSet<String>()
            ids.filter { it.isNotEmpty() && seen.add(it) }.take(limit)
        }
        private set

    /** 照记着的先后排：记着的在前、照记着的先后，没记着的接在后面、照原来的先后 */
    fun <T> sorted(items: List<T>, id: (T) -> String): List<T> {
        val rank = HashMap<String, Int>()
        for ((i, k) in ids.withIndex()) rank.putIfAbsent(k, i)
        return items.withIndex()
            .sortedWith(compareBy({ rank[id(it.value)] ?: Int.MAX_VALUE }, { it.index }))
            .map { it.value }
    }

    /** 一台电脑的会话排好的先后（拖完以后的整组）：写在最前面，别的照旧 */
    fun record(group: List<String>) {
        val mine = group.toSet()
        ids = (group + ids.filter { it !in mine }).take(limit)
    }

    override fun equals(other: Any?): Boolean = other is SessionOrder && ids == other.ids

    override fun hashCode(): Int = ids.hashCode()

    companion object {
        /** 最多记几个会话编号（一台电脑最多 100 个会话，几台加起来也够） */
        const val limit = 400
    }
}
