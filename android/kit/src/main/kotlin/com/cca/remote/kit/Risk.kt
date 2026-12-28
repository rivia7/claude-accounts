// 账号风控、多账号关联与 30 天封号墓碑（Risk.swift：宿主的 status.rs 放上来的 risk_settings、risk 和每个官方账号的 risk；
// 远程启动 LAUNCHED 的 risk_confirm / risk_blocked；远程管理 MANAGE 的 risk_set / risk_unmute / risk_ban / risk_unban）。
// 邮箱、原始 IP、网段、仓库完整路径与内部账号键都不会放到手机端：账号用按配对派生的 16 位十六进制编号，墓碑与仓库用脱敏短摘要
package com.cca.remote.kit

/**
 * 那台电脑上启动前风控拦截的策略设置（宿主的 risk_settings，同 PROTOCOL 2.2 的 config.risk）：
 * 远程管理的菜单与「账号风控」页里改它（ManageOp.RiskWatch、RiskIntercept、RiskSafeguard、RiskKnob、RiskDefault）
 */
data class HostRiskSettings(
    /** 启动前检不检查、有风险先问（默认不检查；4.1.24 及以前的 cca 默认检查）。评分不看它，三项间隔只在它开着时用 */
    val intercept: BoolItem,
    val items: Map<String, IntItem>,
    /** 哪种工具的官方账号查（键是工具；默认只有 Claude）。4.1.20 及以前的 cca 没有这几项：空的，三种都查、没有开关 */
    val watch: Map<String, BoolItem> = emptyMap(),
    /** Claude 账号触发 SafeGuard 以后提不提醒（默认提醒；和检测、启动前的检查无关）。旧版的 cca 没有这一项：null，也不给开关 */
    val safeguard: BoolItem? = null,
) {
    data class BoolItem(
        val value: Boolean,
        val defaultValue: Boolean,
    ) {
        companion object {
            fun fromJson(x: Any?): BoolItem? {
                val d = jsonObject(x) ?: return null
                val v = jsonBool(d["value"]) ?: return null
                val def = jsonBool(d["default"]) ?: return null
                return BoolItem(v, def)
            }
        }
    }

    data class IntItem(
        val value: Int,
        val defaultValue: Int,
        val max: Int,
        val choices: List<Int>,
    ) {
        fun options(current: Int): List<Int> = (choices + current).distinct().sorted()

        companion object {
            const val choicesMax = 64

            fun fromJson(x: Any?): IntItem? {
                val d = jsonObject(x) ?: return null
                val v = jsonInt(d["value"]) ?: return null
                val def = jsonInt(d["default"]) ?: return null
                val hi = (jsonInt(d["max"]) ?: maxOf(v, def)).coerceIn(0L, knobMax.toLong())
                val picks = (jsonArray(d["choices"]) ?: emptyList()).take(choicesMax).mapNotNull { jsonInt(it) }.filter { it in 0L..hi }
                return IntItem(
                    v.coerceIn(0L, hi).toInt(),
                    def.coerceIn(0L, hi).toInt(),
                    hi.toInt(),
                    picks.distinct().sorted().map { it.toInt() },
                )
            }
        }
    }

    val shown: List<String> get() = knobKeys.filter { it in items }

    /** 有开关的工具 */
    val watchable: List<String> get() = watchKeys.filter { it in watch }

    /** 这种工具的账号查不查：关着的不打分、不标，启动前也不问 */
    fun watches(tool: String): Boolean = watch[tool]?.value ?: true

    val isCustom: Boolean
        get() = intercept.value != intercept.defaultValue || items.values.any { it.value != it.defaultValue } ||
            watch.values.any { it.value != it.defaultValue } || safeguard?.let { it.value != it.defaultValue } == true

    companion object {
        /** 哪种工具的官方账号查：一种工具一个开关，照界面上列工具的先后 */
        val watchKeys = listOf("claude", "codex", "agy")

        /** 认得的几项整数窗口，照界面上列的先后：同仓切号冷却（分钟）、跨国跳变拦截（分钟）、死号活跃仓库替身隔离期（小时） */
        val knobKeys = listOf("cooldown", "travel", "quarantine")

        /** 整数窗口允许发送的上限（电脑那头还会按每一项自己的 max 校验） */
        const val knobMax = 10_000

        fun fromJson(x: Any?): HostRiskSettings? {
            val d = jsonObject(x) ?: return null
            val ic = BoolItem.fromJson(d["intercept"]) ?: return null
            val items = LinkedHashMap<String, IntItem>()
            for (k in knobKeys) {
                IntItem.fromJson(d[k])?.let { items[k] = it }
            }
            val watch = LinkedHashMap<String, BoolItem>()
            for (k in watchKeys) {
                BoolItem.fromJson(d[k])?.let { watch[k] = it }
            }
            return HostRiskSettings(ic, items, watch, BoolItem.fromJson(d["safeguard"]))
        }
    }
}

/** 单个官方账号的风控评估（宿主的 accounts[].risk，status.rs 的 acct_risk_of；第三方 API 账号与旧版宿主为 null） */
data class AccountRisk(
    val score: Int,
    val level: Level,
    val banned: Boolean = false,
    val hardConflict: Boolean = false,
    val highCluster: Boolean = false,
    val maxLinkPct: Int = 0,
    /** 总览高信噪比短标签（仅高风险、已封禁、疑似封禁或高关联簇时非空；低/中风险为空串） */
    val glance: String = "",
    val suspect: Suspect? = null,
    val factors: List<Factor> = emptyList(),
    val linked: List<Linked> = emptyList(),
) {
    enum class Level(val raw: String) {
        Low("low"),
        Medium("medium"),
        High("high"),
        ;

        companion object {
            fun of(raw: String?): Level? = entries.firstOrNull { it.raw == raw }
        }
    }

    /** 会话或用量查询捕获到的结构化疑似封禁特征（确认后立下 30 天墓碑，误报可消除） */
    data class Suspect(
        val code: String,
        val detail: String,
        val atEpoch: Double? = null,
    ) {
        companion object {
            fun fromJson(x: Any?): Suspect? {
                val j = jsonObject(x) ?: return null
                val code = Texts0.nonEmpty(clean(j["code"], 32)) ?: "suspect_ban"
                val detail = Texts0.nonEmpty(clean(j["detail"], 160)) ?: "官方返回了账号被停用的报错"
                return Suspect(code, detail, finiteNumber(j["at"]))
            }
        }
    }

    /** 单项风险加分因子与整改建议 */
    data class Factor(
        val code: String,
        val category: String,
        val points: Int,
        val hard: Boolean = false,
        val title: String,
        val advice: String,
    ) {
        val id: String get() = "$code:$title"

        companion object {
            fun fromJson(x: Any?): Factor? {
                val j = jsonObject(x) ?: return null
                val title = clean(j["title"], 180)
                if (title.isEmpty()) return null
                return Factor(
                    code = Texts0.nonEmpty(clean(j["code"], 32)) ?: "risk",
                    category = clean(j["cat"], 16),
                    points = (roundedInt(j["pts"]) ?: 0L).coerceIn(0L, 100L).toInt(),
                    hard = jsonBool(j["hard"]) == true,
                    title = title,
                    advice = clean(j["advice"], 180),
                )
            }
        }
    }

    /** 同工具下有关联边的其他官方账号摘要 */
    data class Linked(
        val name: String,
        val pct: Int,
        val high: Boolean = pct >= 70,
        val summary: String,
    ) {
        val id: String get() = "$name:$pct"

        companion object {
            fun fromJson(x: Any?): Linked? {
                val j = jsonObject(x) ?: return null
                val name = Texts0.nonEmpty(clean(j["name"], 48)) ?: return null
                val pct = (roundedInt(j["pct"]) ?: 0L).coerceIn(0L, 100L).toInt()
                return Linked(
                    name = name,
                    pct = pct,
                    high = jsonBool(j["high"]) ?: (pct >= 70),
                    summary = clean(j["summary"], 160),
                )
            }
        }
    }

    /** 是否需要显著警示（总览卡片展示短标签、阻断 useFirst 推荐、账号页顶部提醒） */
    val needsWarning: Boolean get() = banned || suspect != null || level == Level.High || highCluster

    companion object {
        const val factorsMax = 8
        const val linkedMax = 5

        fun fromJson(x: Any?): AccountRisk? {
            val j = jsonObject(x) ?: return null
            val lv = Level.of(j["level"] as? String) ?: return null
            val score = (roundedInt(j["score"]) ?: 0L).coerceIn(0L, 100L).toInt()
            val factors = (jsonArray(j["factors"]) ?: emptyList()).take(factorsMax).mapNotNull { Factor.fromJson(it) }
            val linked = (jsonArray(j["linked"]) ?: emptyList()).take(linkedMax).mapNotNull { Linked.fromJson(it) }
            return AccountRisk(
                score = score,
                level = lv,
                banned = jsonBool(j["banned"]) == true,
                hardConflict = jsonBool(j["hard"]) == true,
                highCluster = jsonBool(j["cluster"]) == true,
                maxLinkPct = (roundedInt(j["max_link"]) ?: 0L).coerceIn(0L, 100L).toInt(),
                glance = clean(j["glance"], 64),
                suspect = Suspect.fromJson(j["suspect"]),
                factors = factors,
                linked = linked,
            )
        }
    }
}

/** 那台电脑按工具分域的多账号关联图谱、30 天封号墓碑与已豁免切号提醒仓库（宿主的 risk，status.rs 的 host_risk_of） */
data class HostRisk(
    val tools: Map<String, ToolReport>,
) {
    data class EdgeReason(
        val code: String,
        val pct: Int,
        val text: String,
    ) {
        val id: String get() = "$code:$text"

        companion object {
            fun fromJson(x: Any?): EdgeReason? {
                val j = jsonObject(x) ?: return null
                val text = clean(j["text"], 160)
                if (text.isEmpty()) return null
                return EdgeReason(
                    code = Texts0.nonEmpty(clean(j["code"], 32)) ?: "link",
                    pct = (roundedInt(j["pct"]) ?: 0L).coerceIn(0L, 100L).toInt(),
                    text = text,
                )
            }
        }
    }

    data class Edge(
        val a: String,
        val b: String,
        val aName: String,
        val bName: String,
        val pct: Int,
        val high: Boolean = pct >= 70,
        val reasons: List<EdgeReason> = emptyList(),
    ) {
        val id: String get() = "$a<->$b"

        companion object {
            fun fromJson(x: Any?): Edge? {
                val j = jsonObject(x) ?: return null
                val a = (j["a"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
                val b = (j["b"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
                if (a == b) return null
                val pct = (roundedInt(j["pct"]) ?: 0L).coerceIn(0L, 100L).toInt()
                val reasons = (jsonArray(j["reasons"]) ?: emptyList()).take(5).mapNotNull { EdgeReason.fromJson(it) }
                return Edge(
                    a = a,
                    b = b,
                    aName = Texts0.nonEmpty(clean(j["a_name"], 64)) ?: a,
                    bName = Texts0.nonEmpty(clean(j["b_name"], 64)) ?: b,
                    pct = pct,
                    high = jsonBool(j["high"]) ?: (pct >= 70),
                    reasons = reasons,
                )
            }
        }
    }

    data class Cluster(
        val ids: List<String>,
        val names: List<String>,
    ) {
        val id: String get() = ids.joinToString("+")

        companion object {
            fun fromJson(x: Any?): Cluster? {
                val j = jsonObject(x) ?: return null
                val rawIDs = jsonArray(j["ids"]) ?: return null
                val seen = HashSet<String>()
                val ids = ArrayList<String>()
                for (e in rawIDs.take(HostStatus.maxAccounts)) {
                    val id = e as? String
                    if (id != null && lowerHex(id, 16) && seen.add(id)) ids.add(id)
                }
                if (ids.size < 2) return null
                val rawNames = (jsonArray(j["names"]) ?: emptyList()).take(ids.size).map { clean(it, 64) }
                val names = ids.mapIndexed { i, id ->
                    if (i < rawNames.size) (Texts0.nonEmpty(rawNames[i]) ?: id.take(8)) else id.take(8)
                }
                return Cluster(ids, names)
            }
        }
    }

    data class Tombstone(
        val id: String,
        val hint: String,
        val by: String = "",
        val exitsCount: Int = 0,
        val reposCount: Int = 0,
        val bannedEpoch: Double? = null,
        val expiresEpoch: Double? = null,
    ) {
        val shortID: String get() = id.take(8)

        companion object {
            fun fromJson(x: Any?): Tombstone? {
                val j = jsonObject(x) ?: return null
                val rawID = (j["id"] as? String)?.lowercase()?.takeIf { tombIDOK(it) } ?: return null
                return Tombstone(
                    id = rawID,
                    hint = Texts0.nonEmpty(clean(j["hint"], 48)) ?: "已封号的账号",
                    by = clean(j["by"], 48),
                    exitsCount = maxOf(roundedInt(j["exits"]) ?: 0L, 0L).toInt(),
                    reposCount = maxOf(roundedInt(j["repos"]) ?: 0L, 0L).toInt(),
                    bannedEpoch = finiteNumber(j["banned"]),
                    expiresEpoch = finiteNumber(j["expires"]),
                )
            }
        }
    }

    data class MutedRepo(
        val repo: String,
        val label: String,
        val atEpoch: Double? = null,
    ) {
        val id: String get() = repo

        companion object {
            fun fromJson(x: Any?): MutedRepo? {
                val j = jsonObject(x) ?: return null
                val rawRepo = (j["repo"] as? String)?.lowercase()?.takeIf { it != "all" && repoOK(it) } ?: return null
                return MutedRepo(
                    repo = rawRepo,
                    label = Texts0.nonEmpty(clean(j["label"], 64)) ?: ("项目 #" + rawRepo.take(8)),
                    atEpoch = finiteNumber(j["at"]),
                )
            }
        }
    }

    data class ToolReport(
        val customItems: Int = 0,
        val edges: List<Edge> = emptyList(),
        val clusters: List<Cluster> = emptyList(),
        val tombstones: List<Tombstone> = emptyList(),
        val mutedRepos: List<MutedRepo> = emptyList(),
    ) {
        companion object {
            fun fromJson(x: Any?): ToolReport? {
                val j = jsonObject(x) ?: return null
                val edges = (jsonArray(j["edges"]) ?: emptyList()).take(16).mapNotNull { Edge.fromJson(it) }
                val clusters = (jsonArray(j["clusters"]) ?: emptyList()).take(8).mapNotNull { Cluster.fromJson(it) }
                val tombs = (jsonArray(j["tombstones"]) ?: emptyList()).take(16).mapNotNull { Tombstone.fromJson(it) }
                val muted = (jsonArray(j["muted"]) ?: emptyList()).take(16).mapNotNull { MutedRepo.fromJson(it) }
                return ToolReport(
                    customItems = maxOf(roundedInt(j["custom"]) ?: 0L, 0L).toInt(),
                    edges = edges,
                    clusters = clusters,
                    tombstones = tombs,
                    mutedRepos = muted,
                )
            }
        }
    }

    val highClusters: Int get() = tools.values.sumOf { it.clusters.size }
    val activeTombstones: Int get() = tools.values.sumOf { it.tombstones.size }

    companion object {
        /** 墓碑编号：4～32 位小写十六进制（MANAGE 的 risk_unban 也照它验） */
        fun tombIDOK(s: String): Boolean = s.length in 4..32 && s.all { it in '0'..'9' || it in 'a'..'f' }

        /** 仓库摘要或 "all"（MANAGE 的 risk_unmute 照它验）："all" 或 4～16 位小写十六进制 */
        fun repoOK(s: String): Boolean = s == "all" || (s.length in 4..16 && s.all { it in '0'..'9' || it in 'a'..'f' })

        fun fromJson(x: Any?): HostRisk? {
            val j = jsonObject(x) ?: return null
            val rawTools = jsonObject(j["tools"]) ?: return null
            val out = LinkedHashMap<String, ToolReport>()
            for (t in LaunchTemplate.tools) {
                ToolReport.fromJson(rawTools[t])?.let { out[t] = it }
            }
            return HostRisk(out)
        }
    }
}
