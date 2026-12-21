// 并行评审放在账号的状态里的（Review.swift；docs/dev/review.md）：请的那个账号用什么模型评审（宿主的 `reviewer` 里，status.rs 的 reviewer_of），
// 评审过的会话、各自请过谁、结果怎样（宿主的 `reviews`，reviews_doc）。格式见 docs/dev/remote.md「手机上的账号」。「会话与评审」页和远程管理的
// 菜单用它；请的是哪个账号在 Status.kt 的 HostReviewer
package com.cca.remote.kit

/** 一次评审的结果（宿主的 outcome_of 给的一个字母；Mac App 的 ReviewResult） */
enum class ReviewResult(val raw: String) {
    /** 没问题 */
    Ok("o"),

    /** 有确凿的问题 */
    Found("f"),

    /** 只有待核实的 */
    Suspect("s"),

    /** 没评成 */
    Failed("x"),
    ;

    companion object {
        /** 认不出的是 null（以后的 cca 加了别的结果：那一次不画） */
        fun fromJson(x: Any?): ReviewResult? = entries.firstOrNull { it.raw == x }
    }
}

/** 会话用量的一项里「评审」那一样（宿主的 sess_review：`[评了几次, 几次有问题, 最后一次的结果]`）：这个 Claude Code 会话请别的账号评过几次。自己拼的用 of */
data class SessionReviewed(val count: Long, val found: Long, val last: ReviewResult) {
    companion object {
        fun of(count: Long, found: Long, last: ReviewResult): SessionReviewed =
            maxOf(count, 1L).let { n -> SessionReviewed(n, minOf(maxOf(found, 0L), n), last) }

        /** 不是三样的、一次都没评的、结果认不出的不要 */
        fun fromJson(x: Any?): SessionReviewed? {
            val l = jsonArray(x) ?: return null
            if (l.size < 3) return null
            val n = roundedInt(l[0])?.takeIf { it > 0 } ?: return null
            return of(n, costCount(l[1]), ReviewResult.fromJson(l[2]) ?: return null)
        }
    }
}

/** 一次评审（宿主给的一项：`[时间, 结果, 确凿几条, 待核实几条]`） */
data class HostReviewRound(
    /** 什么时候评完的（那台电脑的钟） */
    val atEpoch: Double,
    val result: ReviewResult,
    val confirmed: Long = 0,
    val suspects: Long = 0,
) {
    companion object {
        fun fromJson(x: Any?): HostReviewRound? {
            val l = jsonArray(x) ?: return null
            if (l.size < 4) return null
            return HostReviewRound(finiteNumber(l[0]) ?: return null, ReviewResult.fromJson(l[1]) ?: return null, costCount(l[2]), costCount(l[3]))
        }
    }
}

/**
 * 请过的一个评审：一个对话一项（换了账号、对话太长换一个新的，各是一项）。宿主给的是 `[工具, 账号编号, 名字, 模型, 思考强度, 快速模式 1|0, 评了几次,
 * 几次有问题, [[时间, 结果, 确凿几条, 待核实几条]…]]`。自己拼的用 of
 */
data class HostReviewTalk(
    /** codex、agy */
    val tool: String,
    /** 账号在这个配对里的编号（AccountStatus.id）；不在那台电脑的账号表里了的（name 是那时的名字）、别的 Team 的（两样都没有）是 null */
    val account: String?,
    val name: String?,
    /** 用的模型、思考强度；没记下的是 null */
    val model: String?,
    val effort: String?,
    val fast: Boolean,
    /** 一共评了几次、几次有问题；rounds 只有最后的几次，先评的在前 */
    val count: Long,
    val found: Long,
    val rounds: List<HostReviewRound>,
) {
    companion object {
        /** 最多认几次（宿主的 REVIEWS_PHONE_ROUNDS 还有富余） */
        const val roundsMax = 32

        fun of(
            tool: String,
            account: String?,
            name: String? = null,
            model: String? = null,
            effort: String? = null,
            fast: Boolean = false,
            count: Long,
            found: Long,
            rounds: List<HostReviewRound>,
        ): HostReviewTalk {
            val n = maxOf(count, rounds.size.toLong())
            return HostReviewTalk(tool, account, name, model, effort, fast, n, minOf(maxOf(found, 0L), n), rounds)
        }

        /** 不是九样的、没有工具的不要；rounds 里坏的不要 */
        fun fromJson(x: Any?): HostReviewTalk? {
            val l = jsonArray(x) ?: return null
            if (l.size < 9) return null
            val tool = clean(l[0], 16)
            if (tool.isEmpty()) return null
            return of(
                tool = tool, account = (l[1] as? String)?.takeIf { lowerHex(it, 16) }, name = Texts0.nonEmpty(clean(l[2], 64)),
                model = Texts0.nonEmpty(clean(l[3], 64)), effort = Texts0.nonEmpty(clean(l[4], 16)), fast = roundedInt(l[5]) == 1L,
                count = costCount(l[6]), found = costCount(l[7]),
                rounds = (jsonArray(l[8]) ?: emptyList()).takeLast(roundsMax).mapNotNull { HostReviewRound.fromJson(it) },
            )
        }
    }
}

/**
 * 那台电脑上评审过的一个 Claude Code 会话（宿主的 reviews_doc 给的一项：`[Claude 账号编号, 名字, 内容简介, 目录, 最后评审的时间, [评审…]]`，取自
 * `_gui state` 的 reviews，PROTOCOL 2.2）：「评审导图」里的一棵。不带会话的编号（同 HostSession）
 */
data class HostReview(
    /** Claude 账号在这个配对里的编号（AccountStatus.id）；不在那台电脑的账号表里了的是 null（name 是那时的名字） */
    val account: String?,
    val name: String? = null,
    /** 内容简介（会话的标题）；还没有标题的是 null */
    val topic: String?,
    /** 工作目录（宿主把主目录写成了 ~）；没记下的是 null */
    val dir: String?,
    /** 最后一次评审 */
    val atEpoch: Double,
    /** 请过的评审，先请的在前；太多时只有最后的几个 */
    val by: List<HostReviewTalk>,
    /** 在那台电脑给的列表里第几个（最后评审的在前） */
    val index: Long,
) {
    companion object {
        /** 最多认几项、一项最多认几个评审（宿主的 REVIEWS_PHONE、REVIEWS_PHONE_TALKS 还有富余） */
        const val scanMax = 50
        const val talksMax = 12

        /** 不是六样的、没有时间的、一个评审都没有的不要 */
        fun fromJson(x: Any?, index: Long): HostReview? {
            val l = jsonArray(x) ?: return null
            if (l.size < 6) return null
            val at = finiteNumber(l[4]) ?: return null
            val by = (jsonArray(l[5]) ?: emptyList()).takeLast(talksMax).mapNotNull { HostReviewTalk.fromJson(it) }
            if (by.isEmpty()) return null
            return HostReview(
                account = (l[0] as? String)?.takeIf { lowerHex(it, 16) }, name = Texts0.nonEmpty(clean(l[1], 64)),
                topic = Texts0.nonEmpty(clean(l[2], HostSession.topicMax)), dir = Texts0.nonEmpty(clean(l[3], 256)), atEpoch = at, by = by, index = index,
            )
        }

        /** 宿主给的那一串；不是数组的是空的 */
        fun list(x: Any?): List<HostReview> = (jsonArray(x) ?: emptyList()).take(scanMax).mapIndexedNotNull { i, y -> fromJson(y, i.toLong()) }
    }
}

/** 评审用的模型、思考强度、快速模式。model、effort 是 null：照账号自己的设置（第三方 API 账号没另外设过的）（Mac App 的 ReviewerKnobs） */
data class ReviewerKnobs(val model: String? = null, val effort: String? = null, val fast: Boolean = false) {
    companion object {
        /** 不能发的名字当没有（发回去那台电脑也不认） */
        fun fromJson(d: Map<String, Any?>?): ReviewerKnobs = ReviewerKnobs(
            model = Texts0.nonEmpty(clean(d?.get("model"), 64))?.takeIf { ReviewerKnob.modelOK(it) },
            effort = Texts0.nonEmpty(clean(d?.get("effort"), 16))?.takeIf { ReviewerKnob.effortOK(it) },
            fast = jsonBool(d?.get("fast")) ?: false,
        )
    }
}

/**
 * 那台电脑上评审用什么模型、能换成哪些（宿主的 reviewer 里的 model、effort、fast、default、choices，同 PROTOCOL 2.2 的 config.reviewer）：评审账号这台
 * 手机看得到时才有；旧版的宿主不给，菜单里就只能换账号。自己拼的用 of
 */
data class HostReviewerKnobs(
    /** 现在用的 */
    val now: ReviewerKnobs,
    /** 没另外设过时用的 */
    val usual: ReviewerKnobs,
    /** 能选的模型；第三方 API 账号的是空的（不知道它有哪些） */
    val models: List<String>,
    /** 能选的思考强度 */
    val efforts: List<String>,
    /** 这种工具有没有快速模式（Antigravity 没有） */
    val hasFast: Boolean,
) {
    companion object {
        /** 最多认几个选项 */
        const val choicesMax = 64

        /** 现在用的、默认的不在能选的里面时（在电脑的终端里设的别的）也列上 */
        fun of(now: ReviewerKnobs, usual: ReviewerKnobs, models: List<String>, efforts: List<String>, hasFast: Boolean): HostReviewerKnobs =
            HostReviewerKnobs(now, usual, models + listOfNotNull(now.model, usual.model).distinct().filter { it !in models }, efforts, hasFast)

        /** json 是整个 reviewer 那一项；没有 choices 的（旧版的宿主、看不到的账号）是 null */
        fun fromJson(json: Any?): HostReviewerKnobs? {
            val d = jsonObject(json)?.takeIf { jsonBool(it["on"]) == true } ?: return null
            val c = jsonObject(d["choices"]) ?: return null
            fun list(k: String, max: Int, ok: (String) -> Boolean) =
                (jsonArray(c[k]) ?: emptyList()).take(choicesMax).map { clean(it, max) }.filter(ok).distinct()
            return of(
                now = ReviewerKnobs.fromJson(d), usual = ReviewerKnobs.fromJson(jsonObject(d["default"])),
                models = list("models", 64) { ReviewerKnob.modelOK(it) }, efforts = list("efforts", 16) { ReviewerKnob.effortOK(it) },
                hasFast = jsonBool(c["fast"]) ?: false,
            )
        }
    }
}

/** 换一项（ManageOp.ReviewerKnob；cca reviewer --model …、--effort …、--fast …）；null 是改回默认的（Mac App 的 ReviewerKnob） */
sealed class ReviewerKnob {
    data class Model(val value: String?) : ReviewerKnob()

    data class Effort(val value: String?) : ReviewerKnob()

    data class Fast(val on: Boolean?) : ReviewerKnob()

    /** MANAGE 里的那一项（`,"m":"…"`）；名字发不了的是 null */
    val field: String?
        get() = when (this) {
            is Model -> if (value != null && !modelOK(value)) null else ",\"m\":" + LaunchAsk.quoted(value ?: USUAL)
            is Effort -> if (value != null && !effortOK(value)) null else ",\"e\":" + LaunchAsk.quoted(value ?: USUAL)
            is Fast -> ",\"f\":" + (on?.toString() ?: LaunchAsk.quoted(USUAL))
        }

    companion object {
        /** 改回默认的写法 */
        private const val USUAL = "default"

        /** 模型名能不能发：同判别器的（SwarmRouteChoice.modelOK），再加上中间没有空白（辅助程序 review.rs 的 model_ok） */
        fun modelOK(m: String): Boolean = SwarmRouteChoice.modelOK(m) && scalars(m).none { isWhite(it) }

        /** 思考强度能不能发：小写字母、数字，1～16 个（那台电脑还会照工具有的那几档查一遍） */
        fun effortOK(e: String): Boolean = e.length in 1..16 && e.all { it in 'a'..'z' || it in '0'..'9' }
    }
}
