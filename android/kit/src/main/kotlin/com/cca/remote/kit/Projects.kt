// 远程启动时选项目（Projects.swift；docs/dev/launch.md「在哪个文件夹里启动」）：模板没写文件夹的（LaunchTemplate.pick，cca 4.2.8 起），起之前先进启动器问那台
// 电脑能选哪些——它的主人授权的目录本身和里面的文件夹，手机上加不了、改不了——选一个，起的时候带回去（LAUNCH 的 d）。问的也是 LAUNCH 帧
// （{"v":1,"dirs":true}），不算起会话。格式见 server/README.md「启动器」，和辅助程序的 dirs.rs（那台电脑说的）、start.rs 的 FarProjects（别的电脑上读的）
// 是同一套
package com.cca.remote.kit

/** 那台电脑上能选的项目。路径是那台电脑上的，它的主目录写成 ~；选好的原样带回去 */
data class LaunchProjects(
    /** 授权目录，照那台电脑上加的先后 */
    val roots: List<String>,
    /** 能选的文件夹：前 recent 个是近 30 天在里面开过会话的（最近的在最前面），后面照授权目录的先后、按名字排（授权目录本身在它里面那些的前面） */
    val dirs: List<String>,
    val recent: Int = 0,
    /** 太多了、没列出来的有几个 */
    val more: Long = 0,
    /** 有的授权目录没读到（那台电脑的系统在问要不要允许读，或者读得太慢）：只列了它本身 */
    val partial: Boolean = false,
) {
    /** 摆出来的一组 */
    data class Group(
        /** 哪个授权目录里的；null 是最近用过的，空的是哪个授权目录里的都不是（那台电脑不会这样说） */
        val root: String?,
        val dirs: List<String>,
    ) {
        val id: String get() = root ?: "recent"
    }

    /**
     * 分好组的：最近用过的一组，再照授权目录的先后一个一组（在几个授权目录里的算最里面那个的），空的组不要。filter：只要路径里有这几个字的
     * （不分大小写）。和 Mac App 的 RemoteProjectsDoc.groups 一样
     */
    fun groups(filter: String = ""): List<Group> {
        val want = filter.trim().lowercase()
        val hit = dirs.indices.filter { want.isEmpty() || want in dirs[it].lowercase() }
        val home = { d: String -> roots.filter { d == it || d.startsWith("$it/") }.maxByOrNull { it.length } ?: "" }
        val rest = hit.filter { it >= recent }.map { dirs[it] }.groupBy(home)
        val first = Group(null, hit.filter { it < recent }.map { dirs[it] })
        return (listOf(first) + (roots + "").map { Group(it, rest[it].orEmpty()) }).filter { it.dirs.isNotEmpty() }
    }

    companion object {
        /** 最多认多少个（那台电脑自己最多列 400 个） */
        const val listMax = 1000

        /**
         * LAUNCHED 里的那几项；没有这两张单子的是 null。不是路径的、带不回去的（LaunchAsk.dirOK）不要：显示的和带回去的要一样
         */
        fun fromJson(j: Map<String, Any?>): LaunchProjects? {
            val tops = jsonArray(j["roots"]) ?: return null
            val all = jsonArray(j["dirs"]) ?: return null
            val path = { x: Any? -> (x as? String)?.takeIf { (it == "~" || it.startsWith("~/") || it.startsWith("/")) && LaunchAsk.dirOK(it) } }
            val first = jsonInt(j["recent"]) ?: 0L
            val kept = all.take(listMax).mapIndexedNotNull { i, x -> path(x)?.let { i to it } }
            return LaunchProjects(
                roots = tops.take(listMax).mapNotNull(path), dirs = kept.map { it.second }, recent = kept.count { it.first < first },
                more = maxOf(jsonInt(j["more"]) ?: 0L, 0L), partial = jsonBool(j["part"]) == true,
            )
        }
    }
}

/** 问那台电脑能选哪些项目的结果（RemoteClient.projects） */
sealed class ProjectsResult {
    data class Listed(val projects: LaunchProjects) : ProjectsResult()

    /** 启动器说不行：原因码（denied、rate、no_roots，App 的 Texts.launchFailure 照它说）、那台电脑写的原因（清理过，可能是空的） */
    data class Refused(val code: String, val text: String) : ProjectsResult()

    /** 没等到启动器回话：同 LaunchResult 的 */
    data class Failed(val failure: RemoteFailure) : ProjectsResult()

    companion object {
        /**
         * LAUNCHED 帧的内容：{"v":1,"ok":true,"roots":[…],"dirs":[…],"recent":几个,"more":几个,"part":true}（part 可以没有），或者说不行
         * （同 LaunchResult.parse）；样子不对是 null
         */
        fun parse(payload: ByteArray): ProjectsResult? {
            val j = parsed(payload) ?: return null
            if (jsonInt(j["v"]) != 1L) return null
            val ok = jsonBool(j["ok"]) ?: return null
            if (ok) return LaunchProjects.fromJson(j)?.let { Listed(it) }
            val code = (j["code"] as? String)?.takeIf { codeWord(it) } ?: return null
            return Refused(code, clean(j["text"], 300))
        }
    }
}
