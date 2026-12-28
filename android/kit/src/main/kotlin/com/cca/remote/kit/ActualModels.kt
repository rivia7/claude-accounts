// 实际模型：每次请求选的模型，和服务器报的、实际回答的模型是否一致（ActualModels.swift；宿主的 status.rs 放上来的 accounts[].act，和整机的 act：
// 那台电脑上无法识别账号的那一份；Mac App 的是 PROTOCOL 2.2 的 actual_models）。读的是 Antigravity 自己的会话库，结论是电脑上的 cca 判的，
// 手机只照着说、上色，不重算。docs/dev/cost.md「实际模型」
package com.cca.remote.kit

/** 次数、天数：没有、是负数的当 0 */
private fun countOf(x: Any?): Int = (roundedInt(x) ?: 0L).coerceIn(0L, Int.MAX_VALUE.toLong()).toInt()

/**
 * 近多少天的请求实际是哪些模型回答的（宿主的 act，status.rs 的 act_of）：一个 Gemini 账号的，或者那台电脑上无法识别账号的那一份
 * （Antigravity App 里的、直接运行 agy 的）。没有请求记录的、别的工具的账号、旧版的宿主不给：null
 */
data class ActualModels(
    /** 近多少天的 */
    val days: Int = 30,
    /** 一共几次请求 */
    val requests: Int,
    /** 其中几次与选的模型不一致（变体也算） */
    val differs: Int = 0,
    /** 不一致的在前，再是变体（最近的在前）、一致的（多的在前）：照电脑给的先后 */
    val rows: List<Row>,
    /** 没放上来的还有几种 */
    val more: Int = 0,
) {
    /** 一种：来源、选的模型、实际模型都一样的请求合成一行 */
    data class Row(
        /** 结论码：same（一致）、variant（变体：名称比选的模型多出几段）、other（不一致）；认不出的（更新的 cca 加的）照 other 说 */
        val verdict: String,
        /** 来源：cli（命令行）、app（Antigravity App）；认不出的照原样写 */
        val source: String = "cli",
        /** 选的模型（界面上的叫法，Gemini Carbon (High)）；一致的那几行没有（几种写法、几档并成了一行） */
        val asked: String? = null,
        /** 服务器报的模型名 */
        val actual: String,
        val requests: Int,
        /** 头一次（所在的小时） */
        val firstEpoch: Double? = null,
        /** 最近一次（所在的小时） */
        val lastEpoch: Double? = null,
    ) {
        val id: String get() = source + "|" + (asked ?: "") + "|" + actual

        /** 照着说的结论码：认不出的当 other（不一致） */
        val shownVerdict: String get() = if (verdict in verdicts) verdict else "other"

        companion object {
            /** 认得的结论码 */
            val verdicts: Set<String> = setOf("same", "variant", "other")

            /**
             * [结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]（以后的 cca 可能在后面再加）：没有实际模型的、结论码不像样（不是小写字母和
             * 下划线）的不要；没写来源的算命令行
             */
            fun fromJson(x: Any?): Row? {
                val j = jsonArray(x)?.takeIf { it.size >= 5 } ?: return null
                val verdict = clean(j[0], 8)
                val actual = clean(j[3], 64)
                if (actual.isEmpty() || verdict.isEmpty() || !verdict.all { it in 'a'..'z' || it == '_' }) return null
                return Row(
                    verdict = verdict,
                    source = Texts0.nonEmpty(clean(j[1], 8)) ?: "cli",
                    asked = Texts0.nonEmpty(clean(j[2], 48)),
                    actual = actual,
                    requests = countOf(j[4]),
                    firstEpoch = finiteNumber(j.getOrNull(5)),
                    lastEpoch = finiteNumber(j.getOrNull(6)),
                )
            }
        }
    }

    /** 有不是命令行里的请求（Antigravity App 里的）：每一行都写来源 */
    val showsSource: Boolean get() = rows.any { it.source != "cli" }

    companion object {
        /** 最多认几行（status.rs 的 ACT_ROWS） */
        const val rowsMax = 8

        /** 一行都认不出时是 null（同没有记录）；没写一共几次的照各行的加起来，不一致的不会比一共的多 */
        fun fromJson(x: Any?): ActualModels? {
            val j = jsonObject(x) ?: return null
            val seen = HashSet<String>()
            val rows = (jsonArray(j["rows"]) ?: emptyList()).take(rowsMax).mapNotNull { Row.fromJson(it) }.filter { seen.add(it.id) }
            if (rows.isEmpty()) return null
            val requests =
                if (roundedInt(j["n"]) != null) countOf(j["n"]) else rows.sumOf { it.requests.toLong() }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
            return ActualModels(
                days = (roundedInt(j["days"]) ?: 30L).coerceIn(1L, Int.MAX_VALUE.toLong()).toInt(),
                requests = requests,
                differs = minOf(countOf(j["d"]), requests),
                rows = rows,
                more = countOf(j["more"]),
            )
        }
    }
}
