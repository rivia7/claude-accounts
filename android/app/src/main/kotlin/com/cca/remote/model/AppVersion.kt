package com.cca.remote.model

/**
 * 版本号 X.Y.Z 或 X.Y.Z-beta.N 的先后，和 cca 的 ver_gt、辅助程序的 ver_key、Mac App 的 AppVersion 一样：同号的测试版比正式版旧，
 * 测试版之间比 beta 后面的数。私有版（私有仓库的发布）多一段编号：X.Y.Z.P、X.Y.Z-beta.N.P（P 从 1 起），排在同号的公开版后面、
 * 下一个公开版前面（3.8.13 < 3.8.13.N < 3.8.14-beta.1 < 3.8.14-beta.1.N < 3.8.14-beta.2）。只认 ASCII 的数字，认不出的是 null（of）
 */
class AppVersion private constructor(
    /** X、Y、Z，beta 后面的数（正式版是 Long.MAX_VALUE：同号的测试版都比它旧），私有版的编号（公开版是 0） */
    private val key: List<Long>,
) : Comparable<AppVersion> {
    val isBeta: Boolean get() = key[3] != Long.MAX_VALUE

    /** 私有版：私有仓库的发布，版本号多一段编号 */
    val isPrivate: Boolean get() = key[4] > 0

    override fun compareTo(other: AppVersion): Int {
        for (i in key.indices) key[i].compareTo(other.key[i]).let { if (it != 0) return it }
        return 0
    }

    override fun equals(other: Any?): Boolean = other is AppVersion && key == other.key

    override fun hashCode(): Int = key.hashCode()

    companion object {
        fun of(s: String): AppVersion? {
            // 每一段都是数字（Swift 的 Int() 认不了的太长的也不认）
            fun numbers(t: String): List<Long>? =
                t.split(".").map { p -> if (p.isEmpty() || p.length > 18 || !p.all { it in '0'..'9' }) return null else p.toLong() }
            val parts = s.split("-beta.")
            if (parts.size > 2) return null
            val head = numbers(parts[0])?.toMutableList() ?: return null
            var beta = Long.MAX_VALUE
            var edition = 0L
            if (parts.size == 2) {
                val b = numbers(parts[1]) ?: return null
                if (head.size != 3 || b.size !in 1..2) return null
                beta = b[0]
                if (b.size == 2) {
                    edition = b[1]
                    if (edition <= 0) return null
                }
            } else {
                if (head.size !in 3..4) return null
                if (head.size == 4) {
                    edition = head.removeAt(3)
                    if (edition <= 0) return null
                }
            }
            return AppVersion(head + listOf(beta, edition))
        }
    }
}
