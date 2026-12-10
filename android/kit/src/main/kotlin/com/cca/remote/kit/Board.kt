// 多账号协作的看板和判别器的偏好表（Board.swift；docs/dev/swarm.md「共享看板和判别器」）：手机经远程管理要（MANAGE 的 swarm_board、
// swarm_route，server/README.md「启动器」），那台电脑的启动器自己答、不起 cca。看板只能看（领队派的活、队员每一轮的结果、判别器的建议、
// 成员之间说的话）；偏好表能改（那台电脑上的 ~/.cca/swarm-route.json，和 Mac App「协作」一节的「判别器…」一样，cca swarm route --set|--reset）。
// 字段和 macos/PROTOCOL.md 9.6 的 swarm board --json、swarm route --show --json 一样，和辅助程序的 ops.rs（swarm_reply）是一对
package com.cca.remote.kit

/** 看板上的一条（PROTOCOL 9.6 的 entries[]）。自己拼的用 of（who 空的照 by） */
data class BoardEntry(
    /** 编号（这次协作里从 1 起，越新越大） */
    val n: Long,
    /** 贴的时间（Unix 时间，秒；不是数、不在 0～1e11 里的是 0） */
    val at: Double,
    /** 谁贴的：领队是 lead，队员是它的名字 */
    val by: String,
    /** 贴的成员用的工具（claude、codex、agy；判别器的是空的） */
    val tool: String,
    /** 模型（cca 记下的原名；不知道是空的） */
    val model: String,
    val kind: Kind,
    /** 给谁的：lead、队员的名字；给大家的是空的 */
    val to: String,
    /** 那一行（最多 textMax 个字，没有换行） */
    val text: String,
    /** 另存了全文（队员这一轮的整段回复这类）：要的时候经 RemoteClient.swarm 的 entry 要（fullText） */
    val full: Boolean,
    /** cca 给的叫法：领队是 lead，队员是「名字（程序名 · 模型）」 */
    val who: String,
    /** 全文（只在要这一条的回话里有；可能有换行，最多 fullMax 个字） */
    val fullText: String?,
) {
    /** 派活（领队给队员的）、结果（队员这一轮做完的，cca 自动贴）、建议（判别器的）、留言（成员之间说的）；认不出的当留言 */
    enum class Kind(val raw: String) {
        Task("task"),
        Result("result"),
        Route("route"),
        Post("post"),
        ;

        companion object {
            fun of(raw: String?): Kind = entries.firstOrNull { it.raw == raw } ?: Post
        }
    }

    val byLead: Boolean get() = by == lead

    companion object {
        /** 领队在看板上的名字 */
        const val lead = "lead"

        /** 一行最多几个字（辅助程序 board.rs 的 LINE_MAX） */
        const val textMax = 200

        /** 全文最多几个字节（辅助程序 board.rs 的 FULL_MAX；这里按字数截，不会更长） */
        const val fullMax = 65536

        fun of(
            n: Long, at: Double, by: String, tool: String = "", model: String = "", kind: Kind, to: String = "", text: String,
            full: Boolean = false, who: String = "", fullText: String? = null,
        ): BoardEntry = BoardEntry(n, at, by, tool, model, kind, to, text, full, who.ifEmpty { by }, fullText)

        /** 回话里的一条；withText：要的是这一条的全文（full_text）。编号不是正整数的不认 */
        internal fun fromJson(x: Any?, withText: Boolean = false): BoardEntry? {
            val d = jsonObject(x) ?: return null
            val n = jsonInt(d["n"])?.takeIf { it >= 1 } ?: return null
            return of(
                n, finiteNumber(d["at_epoch"])?.takeIf { it in 0.0..1e11 } ?: 0.0, clean(d["by"], 24),
                tool = clean(d["tool"], 16), model = clean(d["model"], 64), kind = Kind.of(d["kind"] as? String), to = clean(d["to"], 24),
                text = clean(d["text"], textMax), full = jsonBool(d["full"]) == true, who = clean(d["who"], 120),
                fullText = if (withText) cleanLines(d["full_text"], fullMax) else null,
            )
        }
    }
}

/** 看板（回话里的 board：最新的最多 60 条，照编号从小到大）。自己拼的用 of */
data class SwarmBoard(
    /** 最新一条的编号（没有是 0） */
    val latest: Long,
    /** 更早的、这次没给的有几条 */
    val more: Long,
    val entries: List<BoardEntry>,
) {
    companion object {
        fun of(latest: Long, more: Long, entries: List<BoardEntry>): SwarmBoard {
            val sorted = entries.sortedBy { it.n }
            return SwarmBoard(maxOf(latest, sorted.lastOrNull()?.n ?: 0), maxOf(more, 0), sorted)
        }

        internal fun fromJson(x: Any?): SwarmBoard? {
            val d = jsonObject(x) ?: return null
            val list = jsonArray(d["entries"]) ?: return null
            val seen = HashSet<Long>()
            val entries = list.take(200).mapNotNull { BoardEntry.fromJson(it) }.filter { seen.add(it.n) }
            return of(jsonInt(d["latest"]) ?: 0, jsonInt(d["more"]) ?: 0, entries)
        }
    }
}

/** 判别器的偏好表（回话里的 route，同 PROTOCOL 9.6 的 swarm route --show --json）：每一类活先后列着哪几个工具的哪个模型。自己拼的用 of */
data class SwarmRoute(
    /** 是那台电脑上改过的（不是就是 cca 默认的） */
    val custom: Boolean,
    /** cca 默认的那一份是哪天定的（YYYY-MM-DD；没给是 null） */
    val defaultSince: String?,
    /** 还设了外部判别器（config.json 的 swarm_judge：只能在电脑的终端里改） */
    val judge: Boolean,
    /** 几类活（认得的，照 kindIDs 的先后） */
    val kinds: List<SwarmRouteKind>,
    /** 能选的模型（三种工具各自的） */
    val choices: List<SwarmRouteChoice>,
) {
    fun kind(id: String): SwarmRouteKind? = kinds.firstOrNull { it.kind == id }

    companion object {
        /** 认得的几类（辅助程序 route.rs 的 KINDS） */
        val kindIDs = listOf("code", "review", "text", "research", "vision", "reason")

        /** 一类最多列几个模型（ops.rs 的 ROUTE_MODELS_MAX） */
        const val modelsMax = 8

        fun of(custom: Boolean, defaultSince: String?, judge: Boolean, kinds: List<SwarmRouteKind>, choices: List<SwarmRouteChoice>): SwarmRoute =
            SwarmRoute(custom, defaultSince, judge, kindIDs.mapNotNull { k -> kinds.firstOrNull { it.kind == k } }, choices)

        internal fun fromJson(x: Any?): SwarmRoute? {
            val d = jsonObject(x) ?: return null
            val ks = jsonArray(d["kinds"]) ?: return null
            val since = clean(d["default_since"], 10)
            val dated = since.length == 10 && since.all { it in '0'..'9' || it == '-' }
            return of(
                jsonBool(d["custom"]) == true, if (dated) since else null, jsonBool(d["judge"]) == true,
                ks.take(16).mapNotNull { SwarmRouteKind.fromJson(it) }, SwarmRouteChoice.list(d["choices"], 64),
            )
        }

        /** 改偏好表时发的一个「工具:模型」能不能发（SwarmRouteChoice.spec 那样） */
        fun specOK(s: String): Boolean {
            val i = s.indexOf(':')
            if (i < 0) return false
            return SwarmRouteChoice.of(s.substring(0, i), s.substring(i + 1)) != null
        }
    }
}

/** 偏好表里的一类。自己拼的用 of（text 空的照 kind） */
data class SwarmRouteKind(
    /** code、review、text、research、vision、reason */
    val kind: String,
    /** 那台电脑上的 cca 给的说法（「改代码、跑测试」这样的） */
    val text: String,
    /** 先后列的模型（空的是不排先后） */
    val models: List<SwarmRouteChoice>,
) {
    companion object {
        fun of(kind: String, text: String, models: List<SwarmRouteChoice>): SwarmRouteKind = SwarmRouteKind(kind, text.ifEmpty { kind }, models)

        internal fun fromJson(x: Any?): SwarmRouteKind? {
            val d = jsonObject(x) ?: return null
            val k = (d["kind"] as? String)?.takeIf { it in SwarmRoute.kindIDs } ?: return null
            return of(k, clean(d["text"], 40), SwarmRouteChoice.list(d["models"], SwarmRoute.modelsMax))
        }
    }
}

/** 一个工具的一个模型（偏好表里列的、能选的）。样子不对的不认：用 of */
data class SwarmRouteChoice(
    /** claude、codex、agy */
    val tool: String,
    /** 模型名（cca 认的写法） */
    val model: String,
    /** 给人看的「程序名 · 模型名」 */
    val label: String,
) {
    /** 改偏好表时发的「工具:模型」 */
    val spec: String get() = "$tool:$model"

    companion object {
        fun of(tool: String, model: String, label: String = ""): SwarmRouteChoice? {
            if (tool !in LaunchTemplate.tools || !modelOK(model)) return null
            return SwarmRouteChoice(tool, model, label.ifEmpty { model })
        }

        internal fun fromJson(x: Any?): SwarmRouteChoice? {
            val d = jsonObject(x) ?: return null
            val t = d["tool"] as? String ?: return null
            val m = d["model"] as? String ?: return null
            return of(t, m, clean(d["label"], 64))
        }

        /** 一串，去掉重复的、认不出的，最多 max 个 */
        internal fun list(x: Any?, max: Int): List<SwarmRouteChoice> {
            val seen = HashSet<String>()
            return (jsonArray(x) ?: emptyList()).mapNotNull { fromJson(it) }.filter { seen.add(it.spec) }.take(max)
        }

        /**
         * 模型名能不能发（和 cca 的 template::model_ok 一样，再加上不带逗号：cca 拿逗号分开几个）：1～64 个字，两头没有空白，不以 - 开头，
         * 没有控制字符、看不见的字符（辅助程序 far.rs 的 clean 去掉的那些：软连字符、零宽的、改变文字方向的、BOM、标签字符）
         */
        fun modelOK(m: String): Boolean {
            val u = scalars(m)
            val f = u.firstOrNull() ?: return false
            if (u.size > 64 || f == '-'.code || isWhite(f) || isWhite(u.last())) return false
            return u.none {
                it == ','.code || it <= 0x1F || it in 0x7F..0x9F || it == 0xAD || it == 0x61C || it in 0x200B..0x200F || it in 0x2028..0x202E ||
                    it in 0x2060..0x2069 || it == 0xFEFF || it in 0xE0000..0xE007F
            }
        }
    }
}

/** 判别器的偏好表要怎么样（ManageOp.SwarmRoute） */
sealed class SwarmRouteChange {
    /** 只看 */
    data object Show : SwarmRouteChange()

    /** 改一类的先后：kind 是 SwarmRoute.kindIDs 里的一个，models 是「工具:模型」（SwarmRouteChoice.spec，0～8 个、不重复；空的是不排先后） */
    data class Set(val kind: String, val models: List<String>) : SwarmRouteChange()

    /** 回到 cca 默认的 */
    data object Reset : SwarmRouteChange()
}

/** 要看板、偏好表的回话（RemoteClient.swarm） */
sealed class SwarmReply {
    /** 看板（要的是最新的那些） */
    data class Board(val board: SwarmBoard) : SwarmReply()

    /** 一条和它的全文（要的是这一条） */
    data class Entry(val entry: BoardEntry) : SwarmReply()

    /** 偏好表（看、改完的那一份） */
    data class Route(val route: SwarmRoute) : SwarmReply()

    /** 那台电脑说不做：原因码（no_swarm、no_entry、bad_route、denied、rate、bad……）、那台电脑写的原因 */
    data class Refused(val code: String, val text: String) : SwarmReply()

    /** 没等到回话（同 ManageResult.Failed） */
    data class Failed(val failure: RemoteFailure) : SwarmReply()

    companion object {
        /**
         * MANAGED 帧的内容：{"v":1,"ok":true,"board":{…}}、{"v":1,"ok":true,"entry":{…}}、{"v":1,"ok":true,"route":{…}}、
         * {"v":1,"ok":false,"code":…,"text":…}；样子不对是 null
         */
        fun parse(payload: ByteArray): SwarmReply? {
            val j = parsed(payload) ?: return null
            if (jsonInt(j["v"]) != 1L) return null
            val ok = jsonBool(j["ok"]) ?: return null
            if (!ok) {
                val code = (j["code"] as? String)?.takeIf { codeWord(it) } ?: return null
                return Refused(code, clean(j["text"], 200))
            }
            SwarmBoard.fromJson(j["board"])?.let { return Board(it) }
            BoardEntry.fromJson(j["entry"], withText = true)?.let { return Entry(it) }
            SwarmRoute.fromJson(j["route"])?.let { return Route(it) }
            return null
        }
    }
}

/**
 * 对方写的、能有几行的文字（看板一条的全文）：和 clean 一样去掉控制字符、双向控制字符，只留下换行（\r\n、\r 当 \n）和 tab；按字数截，
 * 去掉两头的空白（Swift 的 trimmingCharacters(in: .whitespacesAndNewlines)：trimNL）
 */
fun cleanLines(s: Any?, max: Int): String {
    val str = (s as? String ?: return "").replace("\r\n", "\n").replace("\r", "\n")
    val out = StringBuilder()
    var kept = 0
    var i = 0
    while (i < str.length && kept < max) {
        val v = str.codePointAt(i)
        i += Character.charCount(v)
        val drop = v != 0x0A && v != 0x09 &&
            (v <= 0x1F || v in 0x7F..0x9F || v == 0x200E || v == 0x200F || v in 0x202A..0x202E || v in 0x2066..0x2069)
        if (drop) continue
        out.appendCodePoint(v)
        kept++
    }
    return trimNL(out.toString())
}
