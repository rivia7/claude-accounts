// 测试用的手机那一头（JVM 上的命令行程序，和 App 编进同一份协议核心 :kit）：tests/android_kit.rs（经 kit::phone）拿它和真的服务器、
// 真的 cca 对着测。命令、参数、输出、退出码和 ios/tools/ccaguest 一模一样（说明见那一份开头），另有 Android 才有的几条：
//   kit-tests 输入 输出      对照 kit::spec（不要 --store）：照 ios/Tests/KitTests 逐项核对（KitTests.kt），说「通过 N，失败 M」
//   push-set direct [--only 会话,…] [--usage]   登记直推（不经推送服务，Listen.kt），说的和 push-set 的一样
//   listen                   连着每台服务器收直推的通知（说的见 listen 那里）
// 密钥存在目录里的文件里（只给测试用；App 里存 Android 的密钥库）。stdout、stderr 一律按 UTF-8 写，不看 locale
package com.cca.remote.guest

import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountFingerprintBusy
import com.cca.remote.kit.AccountNet
import com.cca.remote.kit.AccountRisk
import com.cca.remote.kit.AccountSafeguard
import com.cca.remote.kit.ActualModels
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.BoardEntry
import com.cca.remote.kit.CostHitBase
import com.cca.remote.kit.CostModelRange
import com.cca.remote.kit.CostPeriod
import com.cca.remote.kit.CostTokens
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostCostReview
import com.cca.remote.kit.HostFpThreshold
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.HostMacs
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostResume
import com.cca.remote.kit.HostReview
import com.cca.remote.kit.HostReviewer
import com.cca.remote.kit.HostReviewerKnobs
import com.cca.remote.kit.HostRisk
import com.cca.remote.kit.HostRiskSettings
import com.cca.remote.kit.HostSafeguard
import com.cca.remote.kit.HostSchedule
import com.cca.remote.kit.HostSession
import com.cca.remote.kit.HostSessionLimits
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostToolReviewer
import com.cca.remote.kit.Json
import com.cca.remote.kit.Listener
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchSwarm
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.NoteCard
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.PushSetResult
import com.cca.remote.kit.PushedNote
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteStore
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.Review
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.ReviewerKnobs
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleChange
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ScheduleRun
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.ScheduleWhen
import com.cca.remote.kit.SerialQueue
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SwarmReply
import com.cca.remote.kit.SwarmRouteChange
import com.cca.remote.kit.SwarmTag
import com.cca.remote.kit.SwarmTurn
import com.cca.remote.kit.UsageWindow
import com.cca.remote.kit.hex
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.mainExecutor
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.openPushed
import com.cca.remote.kit.sha256
import com.cca.remote.kit.utf8
import java.io.File
import java.io.FileDescriptor
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.PrintStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.concurrent.CountDownLatch
import kotlin.concurrent.thread
import kotlin.system.exitProcess

/** 存在目录里：文件名和 ccaguest 的一样（secret- 加上键的 SHA-256 的前 24 个十六进制字符；peers.json） */
class DirStore(private val dir: File) : RemoteStore {
    private fun file(key: String) = File(dir, "secret-" + sha256(utf8(key)).hex.take(24))

    override fun secret(key: String): ByteArray? = file(key).takeIf { it.isFile }?.readBytes()

    override fun setSecret(key: String, value: ByteArray?) {
        if (value != null) atomic(file(key), value) else file(key).delete()
    }

    override fun peersData(): ByteArray? = File(dir, "peers.json").takeIf { it.isFile }?.readBytes()

    override fun setPeersData(data: ByteArray) = atomic(File(dir, "peers.json"), data)

    /** 先写在旁边再换过去（同 Data.write(options: .atomic)） */
    private fun atomic(f: File, data: ByteArray) {
        val tmp = File(dir, "." + f.name + ".tmp")
        tmp.writeBytes(data)
        Files.move(tmp.toPath(), f.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
    }
}

private val out = PrintStream(FileOutputStream(FileDescriptor.out), false, Charsets.UTF_8)
private val err = PrintStream(FileOutputStream(FileDescriptor.err), true, Charsets.UTF_8)

/** stdout 的一行（finish 时才冲出去） */
fun put(s: String) = out.print(s + "\n")

/** stderr 的一行 */
fun say(s: String) {
    err.print(s + "\n")
    err.flush()
}

fun finish(code: Int): Nothing {
    out.flush()
    exitProcess(code)
}

/** 键排好的紧凑 JSON（同 JSONSerialization 的 .sortedKeys） */
fun jsonLine(j: Any?): String = Json.encode(j, sorted = true)

/**
 * 一个账号的折合金额：读成模型以后的样子（按周、按天的每一项是 [开始, 结束, 美分, 是不是这一项, 开始时还没有记录, 请求数,
 * 其中没有公开价格的, 日期, [输入, 输出, 缓存读, 缓存写]]；按模型的一段是 [美分, 请求数, 其中没有公开价格的, 缓存命中率, [读缓存的, 输入的],
 * [输入, 输出, 缓存读, 缓存写]]；设备最后是编号和它自己的那一份）
 */
fun costJSON(c: AccountCost?): Any? {
    if (c == null) return null
    fun tokens(t: CostTokens?): Any? = t?.let { listOf(it.input, it.output, it.cacheRead, it.cacheWrite) }
    fun periods(l: List<CostPeriod>): List<List<Any?>> =
        l.map { listOf(it.startEpoch, it.endEpoch, it.cents, it.current, it.partial, it.requests, it.unpricedRequests, it.date, tokens(it.tokens)) }
    fun base(b: CostHitBase?): Any? = b?.let { listOf(it.read, it.input) }
    fun range(r: CostModelRange): List<Any?> = listOf(r.cents, r.requests, r.unpricedRequests, r.cacheHit, base(r.hitBase), tokens(r.tokens))
    val models = c.models?.map { m -> listOf(m.name, m.pricedAs, range(m.weeks), range(m.days)) }
    return mapOf(
        "since" to c.sinceEpoch, "weeks" to periods(c.weeks), "days" to periods(c.days), "sum" to listOf(c.weeksTotal, c.daysTotal),
        "average" to listOf(c.averageWeek, c.averageDay), "average_n" to listOf(c.averageWeeks, c.averageDays),
        "cache_hit" to listOf(c.cacheHitWeeks, c.cacheHitDays), "hit_base" to listOf(base(c.hitBaseWeeks), base(c.hitBaseDays)),
        "sync" to c.sync, "missing" to c.missing, "missing_names" to c.missingNames, "unpriced_models" to c.unpricedModels,
        "unpriced_n" to c.unpricedRequests, "models" to models,
        "devices" to c.devices.map { d -> listOf(d.name, d.me, d.weeks, d.days, d.stale, d.syncedEpoch, d.key, costJSON(d.detail)) },
    )
}

/** list 里一台机器放上来的账号的状态：解开、读成模型以后的样子（测试照它核对） */
fun statusJSON(s: HostStatus, now: Double): Map<String, Any?> {
    fun win(w: UsageWindow?): Any? = w?.let { mapOf("utilization" to it.utilization, "resets_epoch" to it.resetsEpoch, "reset" to it.reset) }
    val accounts = s.accounts.map { a ->
        val used = a.exhausted(now).map { listOf(it.slot.raw, it.resetsEpoch) }
        mapOf(
            "id" to a.id, "aid" to a.aid, "tool" to a.tool, "name" to a.name, "kind" to a.kind, "login" to a.login, "plan" to a.plan, "tier" to a.tier,
            "busy" to a.busy, "color" to a.color, "badge" to a.badge, "source" to a.usage?.source,
            "five_hour" to win(a.usage?.fiveHour), "seven_day" to win(a.usage?.sevenDay), "weeks" to a.weeks?.weeks?.size,
            "by" to a.usage?.by, "usage_sync" to a.usageSynced,
            "exhausted" to used, "app" to a.appOpen, "cli" to a.cliSessions, "since" to a.cliSince, "usd" to a.usdCents, "usd_n" to a.usdSessions,
            "ss" to a.sessionCents, "cost" to costJSON(a.cost),
            "net" to netJSON(a.net), "why" to mapOf("app" to a.whyApp, "cli" to a.whyCLI), "model" to a.model,
            "team" to a.team, "outdated_login_plan" to a.usage?.outdatedLoginPlan, "port" to a.port,
            "team_aliases" to a.teamAliases.map { mapOf("id" to it.id, "name" to it.name, "alias" to it.alias, "same" to it.same, "locked" to it.locked) },
            "tz" to a.exitTz, "tz_diff" to a.exitDiff?.let { mapOf("t" to it.text, "muted" to it.muted) },
            "dropped" to a.dropped?.let { mapOf("id" to it.id, "name" to it.name, "del" to it.canDelete) },
            "fp" to fingerprintJSON(a.fingerprint), "fp_can" to a.fingerprintCan, "fp_why" to a.fingerprintWhy,
            "fpb" to busyJSON(a.fingerprintBusy), "browser" to browserJSON(a.browser), "risk" to accountRiskJSON(a.risk),
            "safeguard" to safeguardJSON(a.safeguard), "act" to actualJSON(a.actualModels),
        )
    }
    fun sessions(l: List<HostSession>): List<List<Any?>> =
        l.map { x ->
            listOf(
                x.tool, x.account, x.dir, x.firstEpoch, x.lastEpoch, x.cents, x.requests,
                x.tokens?.let { listOf(it.input, it.output, it.cacheRead, it.cacheWrite) }, x.mark, x.gapCents, x.unpricedRequests,
                x.models.map { listOf(it.name, it.cents, it.requests, it.unpricedRequests, it.pricedAs) },
                x.topic, x.reviewed?.let { listOf(it.count, it.found, it.last.raw) }, x.reviewOf, resumeJSON(x.resume),
            )
        }
    val cost = s.cost?.let { c ->
        mapOf(
            "prices_date" to c.pricesDate, "updated" to c.updatedEpoch, "scanning" to c.scanning, "unattributed" to c.unattributed, "brief" to c.brief,
            "me" to c.me, "orphan" to costJSON(c.orphan), "orphan_name" to c.orphanName,
            "removed" to c.removed.map { r ->
                mapOf(
                    "tool" to r.tool, "n" to r.accounts, "aid" to r.aid, "cost" to costJSON(r.cost),
                    "others" to r.others.map { mapOf("k" to it.key, "name" to it.name, "stale" to it.stale, "cost" to costJSON(it.cost)) },
                )
            },
            "sessions" to sessions(c.sessions), "sessions_left_out" to c.sessionsLeftOut,
            "sessions_by_usd" to c.sessionsByUSD?.let { sessions(it) }, "sessions_by_usd_left_out" to c.sessionsByUSDLeftOut,
        )
    }
    val team = s.team?.let { t ->
        mapOf(
            "name" to t.name, "role" to t.role, "coadmin" to t.coadmin, "state" to t.state, "error" to t.error, "seq" to t.seq, "accounts" to t.accounts,
            "device" to t.device, "host" to t.host, "joined" to t.joinedEpoch, "update" to t.update,
            "entries" to t.entries, "via" to t.via,
            "plan" to t.plan?.let {
                mapOf("id" to it.id, "label" to it.label, "tier" to it.tier, "used" to it.used, "max" to it.max, "exp" to it.expiresEpoch, "expired" to it.expired,
                    "then" to it.laterLabel)
            },
        )
    }
    val problems = s.problems.map { mapOf("code" to it.code, "tool" to it.tool, "items" to it.items) }
    return mapOf(
        "machine" to s.machine, "off" to s.off, "more" to s.more, "at" to s.at, "age" to s.age, "accounts" to accounts, "weeks_left_out" to s.weeksLeftOut,
        "cost" to cost, "cost_left_out" to s.costLeftOut, "team" to team, "cca" to s.ccaVersion, "remote" to s.remoteOn,
        "inline" to s.inlineOn, "lan" to s.lanOn,
        "allow" to s.allow, "problems" to problems, "update" to s.update, "android" to s.androidApp, "manage" to s.manage,
        "cost_line" to s.costLine, "cost_review" to reviewJSON(s.costReview), "fp_threshold" to thresholdJSON(s.fpThreshold),
        "session_limits" to limitsJSON(s.sessionLimits), "reviewer" to reviewerJSON(s.reviewer), "reviewer_knobs" to knobsJSON(s.reviewerKnobs),
        "reviewers" to reviewersJSON(s.reviewers), "review_launch" to s.reviewPerSession, "resume_launch" to s.resumeLaunch, "resume" to s.canResume,
        "reviews" to s.reviews.map(::reviewedJSON), "reviews_left_out" to s.reviewsLeftOut, "browser_macs" to macsJSON(s.macs),
        "browser_all" to s.browserAll, "browser_now" to s.browserNow, "browser_now_one" to s.browserNowOne,
        "relay" to s.relays.map(::relayJSON), "swarm" to s.swarm, "schedule" to s.hasSchedule,
        "risk_settings" to riskSettingsJSON(s.riskSettings), "risk" to hostRiskJSON(s.risk),
        "cemetery" to hostCemeteryJSON(s.cemetery), "safeguard" to hostSafeguardJSON(s.safeguard), "act" to actualJSON(s.actualModels),
    )
}

/** 怎么续接一个会话：[会话的编号, 用哪个账号（要先选一个的是 null）]，不能续接是 null */
fun resumeJSON(r: HostResume?): Any? = r?.let { listOf(it.id, it.account) }

/**
 * 实际模型（一个账号的，或者整机里无法识别账号的那一份）：解开、清理以后的样子（rows 是 [结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]，
 * 一致的那几行选的模型是 null；没有请求记录、旧版的宿主不给是 null）
 */
fun actualJSON(m: ActualModels?): Any? =
    m?.let {
        mapOf(
            "n" to it.requests, "d" to it.differs, "days" to it.days, "more" to it.more,
            "rows" to it.rows.map { r -> listOf(r.verdict, r.source, r.asked, r.actual, r.requests, r.firstEpoch, r.lastEpoch) },
        )
    }

/** 一个账号触发 SafeGuard 的次数：解开、清理以后的样子（n 是今天、本周、本月、一共，kinds 是 [编号, 说法, 几次]；没触发过、旧版的宿主不给是 null） */
fun safeguardJSON(g: AccountSafeguard?): Any? =
    g?.let {
        mapOf(
            "n" to listOf(it.counts.today, it.counts.week, it.counts.month, it.counts.total), "last" to it.lastEpoch,
            "kinds" to it.kinds.map { k -> listOf(k.code, k.text, k.count) }, "until" to it.untilEpoch, "mins" to it.minutes, "next" to it.nextMinutes,
        )
    }

/** 触发 SafeGuard 的次数，整机的那几样（ends 是今天、这一周、这个月到什么时候；旧版的宿主不给是 null） */
fun hostSafeguardJSON(g: HostSafeguard?): Any? =
    g?.let {
        mapOf(
            "on" to it.on, "warn" to it.warn, "since" to it.sinceEpoch, "ends" to listOf(it.dayEndsEpoch, it.weekEndsEpoch, it.monthEndsEpoch),
            "none" to it.unattributed,
        )
    }

/** 那台电脑上一边的代理中转：解开、清理以后的样子（中转是 [代号, 名字, 走不走 Cloudflare, 几个优选 IP, 什么时候定的, 是不是测速挑的]） */
fun relayJSON(r: HostRelay): Map<String, Any?> =
    mapOf(
        "w" to r.place.raw, "use" to r.use, "relays" to r.hops.map { listOf(it.id, it.name, it.cf, it.ips, it.at, it.tested) },
        "nodes" to r.nodes, "count" to r.count, "wait" to r.waiting, "away" to r.away, "away_count" to r.awayCount, "away_by" to r.awayBy,
    )

/**
 * 账号上次模型检测的结论：读成模型以后的样子（每个系列是 [系列, 叫法, 结论, 照着说的结论, 有效, 问了, 像什么, 把握, 最像的, 只供参考, 说明,
 * 比例, 阈值, 百分之几]；没检测过是 null）
 */
fun fingerprintJSON(f: AccountFingerprint?): Any? {
    if (f == null) return null
    return mapOf(
        "at" to f.checkedEpoch, "data" to f.dataDate, "alarming" to f.alarming, "by" to f.by, "auto" to f.auto, "next" to f.nextEpoch,
        "models" to f.models.map { m ->
            listOf(
                m.series, m.label, m.verdict, m.shownVerdict, m.valid, m.asked, m.like, m.confidence, m.top, m.tentative, m.note, m.share, m.threshold,
                m.sharePercent,
            )
        },
    )
}

/** 正在检测这个账号：解开、清理以后的样子（没在检测是 null） */
fun busyJSON(b: AccountFingerprintBusy?): Any? =
    b?.let { mapOf("by" to it.by, "since" to it.since, "here" to it.here, "queued" to it.queued, "wait_by" to it.waitBy) }

/**
 * 账号浏览器的资料：解开、清理以后的样子（不给是 null；pick 是 [机型, 系统, 是不是 Team 定的那一份]，ker 是 [版本, 跟不跟着自动更新, 更新的一版]，sync 是
 * [自动同步开没开, 上次为什么没存上]，备份是 [编号, 时间, 大小, 为什么]，最新的在前）
 */
fun browserJSON(b: AccountBrowser?): Any? =
    b?.let {
        mapOf(
            "id" to it.id, "need" to it.need, "chrome" to it.chrome, "hw" to it.hardware, "real" to it.real, "cfg" to it.config, "rev" to it.revision,
            "hwt" to it.teamHardware, "own" to it.ownKept,
            "pick" to it.pick?.let { p -> listOf(p.model, p.os, p.team) }, "ker" to it.kernel?.let { k -> listOf(k.version, k.auto, k.newer) },
            "sync" to it.sync?.let { s -> listOf(s.on, s.why) }, "owner" to it.backsUp, "made" to it.createdEpoch, "dev" to it.device,
            "from" to it.from?.let { o -> mapOf("dev" to o.device, "made" to o.madeEpoch, "at" to o.atEpoch) },
            "used" to it.used, "keep" to it.keep, "backups" to it.backups.map { k -> listOf(k.id, k.atEpoch, k.size, k.auto) },
        )
    }

/**
 * 能给账号的浏览器指定的机型和系统：解开、清理以后的样子（机型是 [编号, 名字, 从第几个系统起]，host 是那台电脑的真实硬件，读不出、旧版的宿主是 null；
 * 没有账号能指定、旧版的宿主不给是 null）
 */
fun macsJSON(m: HostMacs?): Any? =
    m?.let { mapOf("models" to it.models.map { x -> listOf(x.id, x.name, x.from) }, "systems" to it.systems, "host" to it.host) }

/** 那台电脑上模型检测的阈值：解开、清理以后的样子（旧版的宿主不给是 null） */
fun thresholdJSON(t: HostFpThreshold?): Any? = t?.let { mapOf("default" to it.defaultValue, "choices" to it.choices, "tools" to it.tools) }

fun accountRiskJSON(r: AccountRisk?): Any? =
    r?.let {
        mapOf(
            "score" to it.score, "level" to it.level.raw, "banned" to it.banned, "hard" to it.hardConflict,
            "cluster" to it.highCluster, "max_link" to it.maxLinkPct, "glance" to it.glance,
            "suspect" to it.suspect?.let { s -> mapOf("code" to s.code, "detail" to s.detail, "at" to s.atEpoch) },
            "factors" to it.factors.map { f ->
                mapOf("code" to f.code, "cat" to f.category, "pts" to f.points, "hard" to f.hard, "title" to f.title, "advice" to f.advice)
            },
            "linked" to it.linked.map { l -> mapOf("name" to l.name, "pct" to l.pct, "high" to l.high, "summary" to l.summary) },
        )
    }

fun riskSettingsJSON(r: HostRiskSettings?): Any? =
    r?.let {
        val out = LinkedHashMap<String, Any?>()
        out["intercept"] = listOf(it.intercept.value, it.intercept.defaultValue)
        for ((k, item) in it.items) {
            out[k] = listOf(item.value, item.defaultValue, item.max, item.choices)
        }
        for ((k, item) in it.watch) {
            out[k] = listOf(item.value, item.defaultValue)
        }
        it.safeguard?.let { g -> out["safeguard"] = listOf(g.value, g.defaultValue) }
        out
    }

fun hostRiskJSON(r: HostRisk?): Any? =
    r?.let {
        val tools = LinkedHashMap<String, Any?>()
        for ((t, rep) in it.tools) {
            tools[t] = mapOf(
                "custom" to rep.customItems,
                "edges" to rep.edges.map { e ->
                    mapOf(
                        "a" to e.a, "b" to e.b, "a_name" to e.aName, "b_name" to e.bName, "pct" to e.pct, "high" to e.high,
                        "reasons" to e.reasons.map { rs -> mapOf("code" to rs.code, "pct" to rs.pct, "text" to rs.text) },
                    )
                },
                "clusters" to rep.clusters.map { cl -> mapOf("ids" to cl.ids, "names" to cl.names) },
                "tombstones" to rep.tombstones.map { tb ->
                    mapOf(
                        "id" to tb.id, "hint" to tb.hint, "by" to tb.by, "exits" to tb.exitsCount, "repos" to tb.reposCount,
                        "banned" to tb.bannedEpoch, "expires" to tb.expiresEpoch,
                    )
                },
                "muted" to rep.mutedRepos.map { m -> mapOf("repo" to m.repo, "label" to m.label, "at" to m.atEpoch) },
            )
        }
        mapOf("tools" to tools)
    }

/** 那台电脑上的 Claude 墓碑：解开、清理以后的样子（旧版的宿主、没有 Claude 账号的不给是 null） */
fun hostCemeteryJSON(cm: HostCemetery?): Any? {
    fun gone(t: HostCemetery.TombItem) = mapOf(
        "id" to t.id, "tomb_id" to t.tombstoneID, "status" to t.status, "reason" to t.reason, "name" to t.name, "plan" to t.plan,
        "plan_tier" to t.planTier, "plan_group" to t.planGroup, "plan_marked" to t.planMarked, "source" to t.source,
        "node" to t.node, "born" to t.bornEpoch, "end" to t.endEpoch, "life" to t.lifespanSecs,
        "early" to t.under48h, "cents" to t.cents, "reqs" to t.requests, "protected" to t.protected, "team" to t.team?.raw,
    )
    fun stats(s: HostCemetery.Stats): Map<String, Any?> = mapOf(
        "total" to s.totalAccounts, "active_n" to s.activeAccounts, "banned_n" to s.bannedAccounts, "retired_n" to s.retiredAccounts,
        "unknown_n" to s.unknownAccounts, "early_n" to s.earlyAccounts, "early_pct" to s.earlyPct,
        "s48h" to s.survival48hPct, "s7d" to s.survival7dPct, "s14d" to s.survival14dPct,
        "s30d" to s.survival30dPct, "median" to s.medianLifespanSecs, "shortest" to s.shortestLifespanSecs,
        "longest" to s.longestLifespanSecs, "cents" to s.bannedCents, "avg_cents" to s.bannedAverageCents,
        "reqs" to s.bannedRequests, "curve" to s.curve.map { listOf(it.secs, it.pct) },
    )
    fun groups(l: List<HostCemetery.Group>) = l.map { stats(it.stats) + mapOf("id" to it.id, "label" to it.label) }
    return cm?.let {
        stats(it.stats) + mapOf(
            "buckets" to it.buckets.map { b -> mapOf("id" to b.id, "label" to b.label, "banned" to b.banned, "active" to b.active) },
            "plans" to groups(it.plans), "sources" to groups(it.sources),
            "active" to it.active.map { a ->
                mapOf(
                    "id" to a.id, "name" to a.name, "plan" to a.plan, "plan_tier" to a.planTier, "plan_group" to a.planGroup, "plan_marked" to a.planMarked,
                    "source" to a.source, "node" to a.node, "born" to a.bornEpoch, "early" to a.under48h, "cents" to a.cents, "reqs" to a.requests,
                )
            },
            "tombs" to it.tombs.map(::gone), "retired" to it.retired.map(::gone),
        )
    }
}

/** 那台电脑上官方账号的会话限制：解开、清理以后的样子（每一项 [现在的, 默认的, 最大的, 能选的, 窗口]；旧版的宿主不给是 null） */
fun limitsJSON(l: HostSessionLimits?): Any? = l?.items?.mapValues { (_, i) -> listOf(i.value, i.defaultValue, i.max, i.choices, i.window) }

/** 那台电脑的并行评审请哪个账号：解开、清理以后的样子（[状态, 工具, 账号的编号]；旧版的宿主不给是 null） */
fun reviewerJSON(r: HostReviewer?): Any? =
    when (r) {
        null -> null
        is HostReviewer.Off -> listOf("off", null, null)
        is HostReviewer.Account -> listOf("account", r.tool, r.id)
        is HostReviewer.Hidden -> listOf("hidden", r.tool, null)
        is HostReviewer.Gone -> listOf("gone", r.tool, null)
    }

/** 三种工具的会话各请谁（宿主的 reviewers）：{被评审的工具: {"reviewer": reviewerJSON, "knobs": knobsJSON}}；旧版的宿主不给是 null */
fun reviewersJSON(l: List<HostToolReviewer>): Any? =
    if (l.isEmpty()) null else l.associate { it.tool to mapOf("reviewer" to reviewerJSON(it.reviewer), "knobs" to knobsJSON(it.knobs)) }

/** 评审用的模型、思考强度、快速模式，默认的，能选的：解开、清理以后的样子（没有的是 null） */
fun knobsJSON(k: HostReviewerKnobs?): Any? {
    if (k == null) return null
    fun one(x: ReviewerKnobs): List<Any?> = listOf(x.model, x.effort, x.fast)
    return mapOf("now" to one(k.now), "default" to one(k.usual), "models" to k.models, "efforts" to k.efforts, "fast" to k.hasFast)
}

/**
 * 评过的一个会话：解开、清理以后的样子（[账号编号, 名字, 内容简介, 目录, 时间, [评审…], 会话的工具, 怎么续接]；评审是 [工具, 账号编号, 名字, 模型, 思考强度,
 * 快速模式, 几次, 几次有问题, [[时间, 结果, 确凿, 待核实]…]]）
 */
fun reviewedJSON(r: HostReview): List<Any?> =
    listOf(
        r.account, r.name, r.topic, r.dir, r.atEpoch,
        r.by.map { t ->
            listOf(
                t.tool, t.account, t.name, t.model, t.effort, t.fast, t.count, t.found,
                t.rounds.map { listOf(it.atEpoch, it.result.raw, it.confirmed, it.suspects) },
            )
        },
        r.tool, resumeJSON(r.resume),
    )

/** 并行评审等着定交不交的意见（REVIEW 帧、会话的说明里的 review）：解开、清理以后的样子（没有是 null） */
fun waitingJSON(r: Review?): Any? =
    r?.let {
        val j = mutableMapOf<String, Any?>("to" to it.to, "n" to it.n, "items" to it.items.map { x -> mapOf("id" to x.id, "text" to x.text) })
        it.by?.let { by -> j["by"] = by }
        j
    }

/** 那台电脑上 Codex 的自动审查按哪个模型折算：解开、清理以后的样子（旧版的宿主不给是 null） */
fun reviewJSON(r: HostCostReview?): Any? =
    r?.let { mapOf("model" to it.model, "as" to it.pricedAs, "default" to it.defaultModel, "choices" to it.choices.map { c -> mapOf("id" to c.id, "name" to c.name) }) }

/** 一个账号的出口检测：解开、清理以后的样子，再加上 App 照它算的那几样（current、exit_bad、leak） */
fun netJSON(n: AccountNet?): Any? {
    if (n == null) return null
    return mapOf(
        "checked" to n.checked, "result" to n.result, "region" to n.region, "trust" to n.trust, "trust_label" to n.trustLabel,
        "dns" to n.dns, "webrtc" to n.webrtc, "stale" to n.stale, "applies" to n.applies, "at" to n.checkedEpoch,
        "launch" to n.atLaunch, "why" to n.why, "current" to (n.current != null), "exit_bad" to n.exitBad, "leak" to n.hasLeak,
    )
}

/** list 里一台机器的启动器：解开、清理以后的样子（测试照它核对） */
fun launcherJSON(l: HostLauncher): Map<String, Any?> {
    val t = l.info.templates.map { x ->
        mapOf(
            "i" to x.id, "h" to x.digest, "n" to x.name, "k" to x.tool, "a" to x.account, "aid" to x.aid, "d" to x.dir, "x" to x.args, "l" to x.line,
            "mo" to x.model, "ef" to x.effort, "fa" to x.fast, "sw" to x.swarm?.let { swarmJSON(it) }, "p" to x.pick,
        )
    }
    val accounts = l.info.accounts?.map { a -> mapOf("i" to a.id, "k" to a.tool, "n" to a.name, "aid" to a.aid) }
    return mapOf(
        "sid" to l.sid, "online" to l.online, "busy" to l.busy, "machine" to l.info.machine, "more" to l.info.more, "t" to t, "accounts" to accounts,
        "rv" to l.info.reviews, "launch" to l.info.canLaunch, "m" to l.info.canManage, "rs" to l.info.canResume,
    )
}

/** 模板的「协作」：照说明里的样子（m、a 里的 k、n） */
fun swarmJSON(s: LaunchSwarm): Map<String, Any?> = mapOf("m" to s.max, "a" to s.accounts.map { mapOf("k" to it.tool, "n" to it.name) })

/** 会话在哪一次协作里、队员这一轮怎么样了：照说明里的样子（role 是 lead、worker，名字只有队员有；turn 的 code 没有是 null） */
fun swarmTagJSON(t: SwarmTag?): Map<String, Any?>? =
    t?.let { if (it.worker) mapOf("id" to it.id, "role" to "worker", "name" to it.name) else mapOf("id" to it.id, "role" to "lead", "board" to it.board) }

/** 看板上的一条：读成模型以后的样子（要的是这一条时带着 full_text） */
fun boardEntryJSON(e: BoardEntry): Map<String, Any?> {
    val j = linkedMapOf<String, Any?>(
        "n" to e.n, "at" to e.at, "by" to e.by, "tool" to e.tool, "model" to e.model, "kind" to e.kind.raw, "to" to e.to,
        "text" to e.text, "full" to e.full, "who" to e.who,
    )
    e.fullText?.let { j["full_text"] = it }
    return j
}

/** 一个共享（SessionShare）读成模型以后的样子 */
fun shareJSON(s: SessionShare): Map<String, Any?> = mapOf(
    "id" to s.id, "outside" to s.outside, "name" to s.name, "control" to s.control, "waiting" to s.waiting, "until" to s.until,
    "watching" to s.watching, "member" to s.member,
)

/** 一个定时任务、一次运行、那一份（Schedule.kt）读成模型以后的样子 */
fun scheduleTaskJSON(t: ScheduleTask): Map<String, Any?> = mapOf(
    "id" to t.id, "name" to t.name, "preset" to t.preset, "prompt" to t.prompt, "template" to t.template, "template_name" to t.templateName,
    "tool" to t.tool, "dir" to t.dir, "days" to t.whenRuns.days, "times" to t.whenRuns.times, "weeks" to t.whenRuns.weeks, "when" to t.whenText,
    "fixed" to t.fixed, "account" to t.account, "account_name" to t.accountName,
    "pick" to t.pick?.let {
        mapOf("account" to it.account, "name" to it.name, "plan" to it.plan, "why" to it.why, "none" to it.none, "hidden" to it.hidden)
    },
    "branch" to t.branch, "on" to t.on, "by" to t.by, "next" to t.nextEpoch,
    "retry" to t.retry?.let { mapOf("at" to it.atEpoch, "code" to it.code, "text" to it.text) }, "problem" to t.problem,
    "problem_text" to t.problemText,
)

fun scheduleRunJSON(r: ScheduleRun): Map<String, Any?> = mapOf(
    "id" to r.id, "task" to r.task, "name" to r.name, "state" to r.state.raw, "live" to r.live, "manual" to r.manual, "due" to r.dueEpoch,
    "at" to r.atEpoch, "began" to r.beganEpoch, "over" to r.overEpoch, "code" to r.code, "text" to r.text, "result" to r.result, "tool" to r.tool,
    "hidden" to r.hidden, "account" to r.account, "account_name" to r.accountName, "plan" to r.plan, "why" to r.why, "dir" to r.dir,
    "branch" to r.branch, "onto" to r.onto, "files" to r.files, "fate" to r.fate?.raw, "decide" to r.decide, "said" to r.said, "more" to r.more,
    "sid" to r.sid, "resume" to resumeJSON(r.resume), "prompt" to r.prompt,
)

fun scheduleJSON(s: HostSchedule): Map<String, Any?> = mapOf(
    "digest" to s.digest, "can_add" to s.canAdd, "more" to s.more, "tasks" to s.tasks.map(::scheduleTaskJSON), "runs" to s.runs.map(::scheduleRunJSON),
    "presets" to s.presets.map {
        mapOf(
            "id" to it.id, "name" to it.name, "about" to it.about, "edits" to it.edits, "days" to it.whenRuns.days, "times" to it.whenRuns.times,
            "weeks" to it.whenRuns.weeks, "when" to it.whenText, "prompts" to it.prompts, "needs" to it.needs,
        )
    },
)

fun turnJSON(t: SwarmTurn?): Map<String, Any?>? = t?.let { mapOf("state" to it.state.raw, "at" to it.at, "limit" to it.limit, "code" to it.code) }

/** --size 列x行（没有、不对是 80x24） */
fun sizeArg(args: List<String>): Pair<Int, Int> {
    val i = args.indexOf("--size")
    if (i < 0 || i + 1 >= args.size) return 80 to 24
    val p = args[i + 1].split("x").mapNotNull { it.toIntOrNull() }
    return if (p.size == 2) p[0] to p[1] else 80 to 24
}

/** 解开的一条通知：读成模型以后的样子（push-open、listen 说的；测试照它核对）。通知扩展写不出卡片的是 null */
fun pushedJSON(n: PushedNote): Map<String, Any?>? {
    val card = NoteCard.of(n) ?: return null
    val j = mutableMapOf<String, Any?>(
        "pid" to n.pid, "machine" to n.machine, "id" to n.id, "sid" to n.sid, "at" to n.at, "title" to n.title,
        "subtitle" to n.subtitle, "body" to n.body, "card" to listOf(card.title, card.subtitle, card.body), "sound" to card.sound.raw,
    )
    n.usage?.let { u ->
        j["usage"] = mapOf(
            "event" to u.event.raw, "account" to u.account, "aid" to u.aid, "tool" to u.tool, "name" to u.name, "window" to u.slot.raw,
            "resets_epoch" to u.resetsEpoch,
        )
    }
    n.safeguard?.let { g ->
        j["safeguard"] = mapOf("account" to g.account, "aid" to g.aid, "tool" to g.tool, "name" to g.name, "today" to g.today, "until_epoch" to g.untilEpoch)
    }
    return j
}

/**
 * listen（Android 才有：直推，Listen.kt）：连着每台服务器收通知，一行一件事——listen 服务器 open 信箱里有几条；note {和 push-open 说的
 * 一样，另有 age：在服务器上放了几秒}（回执了再说）；skip 配对编号 通知编号（解不开：没有这个配对了，照样回执）；listen 服务器 closed 原因
 * （Listener 说的那几个词）；换不到票据的说 listen 服务器 fail 原因（no_direct：没登记直推）。标准输入读到头时说 BYE、断开；都断了就
 * 退出：都是自己关的退出码 0，不然 1
 */
fun listen(client: RemoteClient, main: SerialQueue): Nothing {
    fun line(s: String) {
        put(s)
        out.flush()
    }
    val keys = client.noteKeys()
    val seen = HashSet<String>()
    val all = ArrayList<Listener>()
    var left = 0
    var clean = true
    for (s in client.servers()) {
        var me: Listener? = null
        val events = Listener.Events(
            open = { n -> line("listen ${s.url} open ${n}") },
            note = { got ->
                // 先回执再说：说了以后测试可能马上关上标准输入，回执要排在 BYE 前面
                me?.ack(listOf(got.id))
                // 换了连接时服务器会再发一遍还没回执的：照编号去重
                if (seen.add(got.pid + " " + got.id)) {
                    val j = got.open(keys)?.let { pushedJSON(it) }
                    line(if (j == null) "skip ${got.pid} ${got.id}" else "note " + jsonLine(j + ("age" to got.age)))
                }
            },
            close = { why ->
                line("listen ${s.url} closed ${why}")
                if (why != "closed") clean = false
                left -= 1
                // 刚交给连接的回执、BYE 发出去再退出
                if (left == 0) main.after(0.4) { finish(if (clean) 0 else 1) }
            },
        )
        val l = try {
            client.listen(s, main, events)
        } catch (e: Exception) {
            line("listen ${s.url} fail " + ((e as? RemoteFailure)?.code ?: "error"))
            clean = false
            continue
        }
        me = l
        all.add(l)
        left += 1
    }
    if (all.isEmpty()) finish(if (clean) 0 else 1)
    main.execute { for (l in all) l.start() }
    // 标准输入读到头：不收了
    thread(isDaemon = true, name = "ccaguest.stdin") {
        val input = FileInputStream(FileDescriptor.`in`)
        val buf = ByteArray(4096)
        while (input.read(buf) > 0) {
            // 读到的不管
        }
        main.execute { for (l in all) l.close() }
    }
    CountDownLatch(1).await()
    finish(0)
}

/** 参数里 k 后面的那一个 */
fun optAfter(args: List<String>, k: String): String? = args.indexOf(k).takeIf { it >= 0 && it + 1 < args.size }?.let { args[it + 1] }

fun main(argv: Array<String>) {
    if (argv.size == 3 && argv[0] == "kit-tests") finish(kitTests(File(argv[1]), File(argv[2])))
    val args = argv.toMutableList()
    var store = ""
    var name = "Android"
    while (args.size >= 2 && args[0].startsWith("--")) {
        if (args[0] == "--store") store = args[1] else if (args[0] == "--name") name = args[1]
        args.removeAt(0)
        args.removeAt(0)
    }
    val cmd = args.firstOrNull()
    if (store.isEmpty() || cmd == null) {
        say("用法：ccaguest --store 目录 [--name 名字] pair|list|attach|launch|manage|share|unpair|push-set|push-open|listen …（或者 ccaguest kit-tests 输入 输出）")
        exitProcess(64)
    }
    // 回调都在这条线上（同 DispatchQueue.main）
    val main = SerialQueue("ccaguest.main")
    mainExecutor = main
    val client = RemoteClient(DirStore(File(store)), name)
    fun peerOf(pid: String): Peer = client.peers().firstOrNull { it.pid == pid } ?: run {
        put("fail no_peer")
        finish(1)
    }
    // 配对的机器，或者别人共享来的那个会话（attach、unpair 两种都收）
    fun peerOrShare(pid: String): Peer = client.shares().firstOrNull { it.pid == pid } ?: peerOf(pid)
    when (cmd) {
        "pair" -> {
            val inv = if (args.size == 2) PairInvite.parse(args[1]) else null
            if (inv == null) {
                put("fail link")
                finish(1)
            }
            try {
                val peer = client.pair(inv)
                put(peer.share?.let { "share ${peer.pid} ${it.sid} ${peer.name}" } ?: "peer ${peer.pid} ${peer.name}")
                finish(0)
            } catch (e: Exception) {
                put("fail " + ((e as? RemoteFailure)?.code ?: "error"))
                finish(1)
            }
        }
        "list" -> {
            val now = nowEpoch()
            for (row in client.list()) {
                val share = row.peer.share?.let { mapOf("sid" to it.sid, "left" to Math.round(it.until - now)) }
                val base = mapOf(
                    "pid" to row.peer.pid, "peer" to row.peer.name, "gone" to row.gone, "failure" to row.failure?.code, "share" to share,
                )
                val head = base + mapOf(
                    "served" to row.statusServed, "status" to row.status?.let { statusJSON(it, now) }, "launcher" to row.launcher?.let { launcherJSON(it) },
                )
                put(jsonLine(head))
                for (s in row.sessions) {
                    val j = base + mapOf(
                        "sid" to s.sid, "machine" to s.info.machine, "tool" to s.info.tool, "name" to s.info.name, "cwd" to s.info.cwd,
                        "online" to s.online, "busy" to s.busy, "view" to s.info.viewOnly, "viewers" to s.viewers, "aid" to s.info.aid,
                        "end" to s.info.canEnd, "topic" to s.info.topic, "alias" to s.info.alias, "rename" to s.info.canRename,
                        "image" to s.info.canImage, "lan" to s.info.lan, "swarm" to swarmTagJSON(s.info.swarm), "turn" to turnJSON(s.info.turn),
                        "review" to waitingJSON(s.info.review), "can_share" to s.info.canShare, "shared" to s.info.shared,
                    )
                    put(jsonLine(j))
                }
            }
            finish(0)
        }
        "unpair" -> {
            if (args.size != 2) {
                put("fail no_peer")
                finish(1)
            }
            val peer = peerOrShare(args[1])
            put(if (client.unpair(peer)) "unpaired" else "told-no")
            finish(0)
        }
        "paths" -> {
            for (s in client.servers()) {
                val p = client.paths(s)
                put(jsonLine(mapOf("server" to s.url, "entries" to p.entries, "api" to p.api, "relay" to p.relay)))
            }
            finish(0)
        }
        "push-set" -> {
            val usage = args.last() == "--usage"
            if (usage) args.removeAt(args.size - 1)
            // push-set 令牌 环境 [--only …]；Android 才有的 push-set direct [--only …]
            val direct = args.getOrNull(1) == "direct"
            val n = if (direct) 2 else 3
            if (!(args.size == n || (args.size == n + 2 && args[n] == "--only"))) {
                put("fail usage")
                finish(1)
            }
            // 同 Swift 的 split：空的几段不算（"" 是一个都不推）
            val sids = if (args.size == n + 2) args[n + 1].split(",").filter { it.isNotEmpty() } else null
            val wantUsage = if (usage) true else null
            var all = true
            for (s in client.servers()) {
                val r = if (direct) client.pushDirect(s, sids, wantUsage) else client.pushSet(s, args[1], args[2], sids, wantUsage)
                when (r) {
                    is PushSetResult.Ok -> put(
                        "push ${s.url} ok" + (if (sids == null) "" else if (r.filtered) " only" else " all") +
                            (if (usage) (if (r.usage) " usage" else " no-usage") else ""),
                    )
                    is PushSetResult.Failed -> {
                        put("push ${s.url} fail ${r.failure.code}")
                        all = false
                    }
                }
            }
            finish(if (all) 0 else 1)
        }
        "push-open" -> {
            val raw = if (args.size == 2) File(args[1]).takeIf { it.isFile }?.readBytes() else null
            val info = raw?.let { runCatching { jsonObject(Json.parse(it)) }.getOrNull() }
            if (info == null) {
                put("fail usage")
                finish(1)
            }
            val j = openPushed(info, client.noteKeys())?.let { pushedJSON(it) }
            if (j == null) {
                put("fail")
                finish(1)
            }
            put(jsonLine(j))
            finish(0)
        }
        "listen" -> listen(client, main)
        "attach" -> {
            if (args.size < 3) {
                put("fail no_peer")
                finish(1)
            }
            val peer = peerOrShare(args[1])
            // --review 只认 pass、decline、new
            args.indexOf("--review").takeIf { it >= 0 }?.let { i ->
                if (args.getOrNull(i + 1) !in listOf("pass", "decline", "new")) {
                    put("fail usage")
                    finish(1)
                }
            }
            val (cols, rows) = sizeArg(args)
            val att = Attachment(client, peer, args[2], cols, rows, readOnly = "--view" in args, fresh = "--fresh" in args)
            att.onOutput = { b ->
                out.write(b)
                out.flush()
            }
            att.onSize = { c, r -> say("size ${c} ${r}") }
            att.onTopic = { say("topic $it") }
            if ("--fill" in args) att.fill(true)
            att.onExit = { say("exit ${it}") }
            att.onPasted = { say("pasted ${it.raw}") }
            att.onNote = { n ->
                val j = mutableMapOf("title" to n.title, "subtitle" to n.subtitle, "body" to n.body)
                if (n.id.isNotEmpty()) j["id"] = n.id
                say("note " + jsonLine(j))
            }
            // --review pass|decline [--ids 3,4]：定交不交（带了 --ids 的接上就送，不然等头一次收到等着的意见）；--review new：接上就请评审从头开始
            val decide = args.indexOf("--review").takeIf { it >= 0 }?.let { args.getOrNull(it + 1) }
            val decideIDs = args.indexOf("--ids").takeIf { it >= 0 }?.let { args.getOrNull(it + 1) }?.split(",")?.mapNotNull { it.toLongOrNull() }
            var decided = false
            fun decideReview(ids: List<Long>) {
                if (decide == null || decided) return
                decided = true
                if (decide == "new") {
                    att.restartReview { say("reviewed ${it.raw}") }
                } else {
                    att.decideReview(decide == "pass", ids) { say("reviewed ${it.raw}") }
                }
            }
            att.onReview = { r ->
                say("review " + (if (r == null) "null" else jsonLine(waitingJSON(r))))
                if (r != null && r.pending && decideIDs == null && decide != "new") decideReview(r.ids)
            }
            // --image：要贴的图片（stdin 头一块送出去以后贴）；读不出的当作空的（送不出去：不是图片）
            var image: ByteArray? = args.indexOf("--image").takeIf { it >= 0 }?.let { i ->
                if (i + 1 < args.size) runCatching { File(args[i + 1]).readBytes() }.getOrNull() ?: ByteArray(0) else null
            }
            var reading = false
            att.onState = { st ->
                when (st) {
                    Attachment.State.Open -> {
                        say("state open")
                        if (att.direct) say("direct")
                        if (!reading) {
                            reading = true
                            if ("--end" in args) say(if (att.end()) "end sent" else "end not_sent")
                            if (decideIDs != null) decideReview(decideIDs) else if (decide == "new") decideReview(emptyList())
                            // 敲的键：stdin 读到什么送什么，读到头就断开
                            thread(isDaemon = true, name = "ccaguest.stdin") {
                                val input = FileInputStream(FileDescriptor.`in`)
                                val buf = ByteArray(65536)
                                while (true) {
                                    val k = input.read(buf)
                                    if (k <= 0) break
                                    val d = buf.copyOf(k)
                                    main.execute {
                                        att.input(d)
                                        image?.let { img ->
                                            image = null
                                            say(att.pasteImage(img)?.let { "image not_sent ${it.raw}" } ?: "image sent")
                                        }
                                    }
                                }
                                main.execute { att.detach() }
                            }
                        }
                    }
                    Attachment.State.Connecting -> say("state connecting")
                    Attachment.State.Retrying -> say("state retrying")
                    is Attachment.State.Closed -> {
                        say("closed ${st.why}")
                        finish(if (st.why == "detached" || st.why == "ended") 0 else 1)
                    }
                }
            }
            // --lan：先列一遍所有配对的会话（像 App 那样；不带时接入只列这一台，RemoteClient.link）
            if ("--lan" in args) client.list()
            main.execute { att.start() }
            CountDownLatch(1).await()
        }
        "rename" -> {
            val peer = client.peers().firstOrNull { it.pid == args.getOrNull(1) }
            if (args.size != 4 || peer == null) {
                put("fail usage")
                finish(1)
            }
            when (val r = client.rename(peer, args[2], args[3])) {
                is RenameResult.Done -> {
                    put("renamed ${r.alias}")
                    finish(0)
                }
                is RenameResult.Failed -> {
                    put("fail ${r.failure.code}")
                    finish(1)
                }
            }
        }
        "launch", "resume" -> {
            if (args.size < 3) {
                put("fail no_peer")
                finish(1)
            }
            val peer = peerOf(args[1])
            val (cols, rows) = sizeArg(args)
            val l = client.list().firstOrNull { it.peer.pid == peer.pid }?.launcher ?: run {
                put("fail no_launcher")
                finish(1)
            }
            val review = "--review" in args
            val account = optAfter(args, "--account")
            val grant = optAfter(args, "--grant")
            val got = if (args[0] == "resume") {
                client.resume(peer, l.sid, args[2], cols, rows, account, review, grant)
            } else {
                val t = l.info.templates.firstOrNull { it.id == args[2] } ?: run {
                    put("fail no_template")
                    finish(1)
                }
                client.launch(peer, l.sid, t, cols, rows, optAfter(args, "--line"), account, optAfter(args, "--dir"), review, grant)
            }
            when (val r = got) {
                is LaunchResult.Launched -> {
                    put("launched ${r.sid}")
                    finish(0)
                }
                is LaunchResult.RiskConfirm -> {
                    val p = r.prompt
                    val cs = p.choices.joinToString(",") { "${it.grant}=${it.label}" }
                    put("risk_confirm ${p.scope}\t${p.title}\t${p.text}\t${p.how}\t$cs")
                    finish(2)
                }
                is LaunchResult.Refused -> {
                    put("refused ${r.code} ${r.text}")
                    finish(1)
                }
                is LaunchResult.Failed -> {
                    put("fail ${r.failure.code}")
                    finish(1)
                }
            }
        }
        // projects 配对编号：问那台机器起会话时能选哪些项目（RemoteClient.projects），说一行 JSON：{roots, dirs, recent, more, part}
        "projects" -> {
            if (args.size != 2) {
                put("fail no_peer")
                finish(1)
            }
            val peer = peerOf(args[1])
            val l = client.list().firstOrNull { it.peer.pid == peer.pid }?.launcher ?: run {
                put("fail no_launcher")
                finish(1)
            }
            when (val r = client.projects(peer, l.sid)) {
                is ProjectsResult.Listed -> {
                    val p = r.projects
                    put(jsonLine(mapOf("roots" to p.roots, "dirs" to p.dirs, "recent" to p.recent, "more" to p.more, "part" to p.partial)))
                    finish(0)
                }
                is ProjectsResult.Refused -> {
                    put("refused ${r.code} ${r.text}")
                    finish(1)
                }
                is ProjectsResult.Failed -> {
                    put("fail ${r.failure.code}")
                    finish(1)
                }
            }
        }
        "manage" -> manage(client, args, ::peerOf)
        "swarm" -> swarm(client, args, ::peerOf)
        "share" -> share(client, args, ::peerOf)
        "schedule" -> schedule(client, args, ::peerOf)
        else -> {
            say("不认识的命令 ${cmd}")
            exitProcess(64)
        }
    }
}

/**
 * manage 配对编号 usage [--tool 工具] [--account 编号] | cost | remote on|off | inline on|off | lan on|off | cost_line on|off | cost_review 模型 |
 *   rename 编号 别名 |
 *   team_alias 编号 Team 的编号 | team_alias_all [--team Team 的编号] [--scope 单子的编号] | reorder 工具 编号… | reset 编号 [--granted] |
 *   exit_tz 编号 on|off | fingerprint 编号 | fp_threshold 工具 百分比 | session_limit 项 数 |
 *   reviewer 编号|off [--model 模型|default | --effort 强度|default | --fast on|off|default] | team_rm 编号 [--granted] | team_keep 编号 |
 *   team_park 编号 | browser_backup 编号 | browser_restore 编号 备份的编号 [--granted] | browser_config 编号 team|own|set [机型 系统] [--granted] |
 *   browser_kernel 编号 on|off | browser_sync [编号] on|off | browser_backup_all | browser_sync_now [编号] |
 *   relay router|local 代号|direct |
 *   relay_prefer router|local | relay_speed router|local 代号 | relay_ip router|local 代号 [IP…] | relay_test router|local
 * 远程管理（Manage.kt）：进那台机器的启动器、说做哪一样、等它回话。说：done [cca 说的那句]、pending、
 * consent 项<TAB>标题<TAB>问题<TAB>说明[<TAB>范围]（退出码 2）、refused 原因码 原因、fail 原因
 */
/**
 * swarm 配对编号 board 协作编号 [--since N] [--entry N] | route [--set 类 工具:模型,…] [--reset]
 * 多账号协作的看板、判别器的偏好表（Board.kt，RemoteClient.swarm）：进那台机器的启动器要、改，它自己答。说（一行）：
 * board {latest, more, entries: [条]}、entry {条, full_text}（条：n, at, by, tool, model, kind, to, text, full, who）、
 * route {custom, default_since, judge, kinds: [{kind, text, models: [工具:模型]}], choices: [{tool, model, label}]}，
 * refused 原因码 原因、fail 原因（退出码 1）。--set 后面不给模型是不排先后
 */
fun swarm(client: RemoteClient, args: List<String>, peerOf: (String) -> Peer): Nothing {
    if (args.size < 3) {
        put("fail no_peer")
        finish(1)
    }
    val peer = peerOf(args[1])
    val rest = args.drop(3)
    val opt = { k: String -> optAfter(rest, k) }
    val op: ManageOp? = when (args[2]) {
        "board" -> rest.firstOrNull()?.let { ManageOp.SwarmBoard(it, opt("--since")?.toLongOrNull(), opt("--entry")?.toLongOrNull()) }
        "route" -> {
            val i = rest.indexOf("--set")
            when {
                "--reset" in rest -> ManageOp.SwarmRoute(SwarmRouteChange.Reset)
                i >= 0 && i + 1 < rest.size -> {
                    val models = if (i + 2 < rest.size) rest[i + 2].split(",").filter { it.isNotEmpty() } else emptyList()
                    ManageOp.SwarmRoute(SwarmRouteChange.Set(rest[i + 1], models))
                }
                else -> ManageOp.SwarmRoute(SwarmRouteChange.Show)
            }
        }
        else -> null
    }
    if (op == null) {
        say("用法：ccaguest swarm 配对编号 board 协作编号 [--since N] [--entry N] | route [--set 类 工具:模型,…] [--reset]")
        exitProcess(64)
    }
    val l = client.list().firstOrNull { it.peer.pid == peer.pid }?.launcher ?: run {
        put("fail no_launcher")
        finish(1)
    }
    when (val r = client.swarm(peer, l.sid, op)) {
        is SwarmReply.Board -> {
            put("board " + jsonLine(mapOf("latest" to r.board.latest, "more" to r.board.more, "entries" to r.board.entries.map(::boardEntryJSON))))
            finish(0)
        }
        is SwarmReply.Entry -> {
            put("entry " + jsonLine(boardEntryJSON(r.entry)))
            finish(0)
        }
        is SwarmReply.Route -> {
            val t = r.route
            put(
                "route " + jsonLine(
                    mapOf(
                        "custom" to t.custom, "default_since" to t.defaultSince, "judge" to t.judge,
                        "kinds" to t.kinds.map { mapOf("kind" to it.kind, "text" to it.text, "models" to it.models.map { m -> m.spec }) },
                        "choices" to t.choices.map { mapOf("tool" to it.tool, "model" to it.model, "label" to it.label) },
                    ),
                ),
            )
            finish(0)
        }
        is SwarmReply.Refused -> {
            put("refused ${r.code} ${r.text}")
            finish(1)
        }
        is SwarmReply.Failed -> {
            put("fail ${r.failure.code}")
            finish(1)
        }
    }
}

/**
 * share 配对编号 list 会话编号 | to 会话编号 设备编号,… 多久 [--control] [--granted] | link 会话编号 多久 [--granted] | stop 共享编号
 * 把那台机器上的会话共享出去（Share.kt，RemoteClient.sharing）：经那台机器的启动器。说（一行）：
 * list {team, members: [{id, name, seen_age}]（没问到服务器是 null）, more, shares: [共享], error}、
 * done {text, shares: [共享]（会话已经不在了是 null）, link: {id, url, until}（只有 link 有，别的是 null）}
 * （共享：id, outside, name, control, waiting, until, watching, member）、pending、consent 标题<TAB>问题<TAB>说明（退出码 2）、
 * refused 原因码 原因、fail 原因（退出码 1）
 */
fun share(client: RemoteClient, args: List<String>, peerOf: (String) -> Peer): Nothing {
    if (args.size < 4) {
        put("fail no_peer")
        finish(1)
    }
    val peer = peerOf(args[1])
    val granted = "--granted" in args
    val rest = args.drop(3).filter { !it.startsWith("--") }
    val sid = rest.firstOrNull() ?: ""
    val life = ShareLife.of(rest.lastOrNull())
    val op: ManageOp? = when (args[2]) {
        "list" -> ManageOp.ShareList(sid)
        "to" ->
            if (rest.size == 3 && life != null) {
                ManageOp.Share(sid, rest[1].split(",").filter { it.isNotEmpty() }, "--control" in args, life, granted)
            } else {
                null
            }
        "link" -> if (rest.size == 2 && life != null) ManageOp.ShareLink(sid, life, granted) else null
        "stop" -> ManageOp.Unshare(sid)
        else -> null
    }
    if (op == null) {
        say("用法：ccaguest share 配对编号 list 会话编号 | to 会话编号 设备编号,… 多久 [--control] [--granted] | link 会话编号 多久 [--granted] | stop 共享编号")
        exitProcess(64)
    }
    val l = client.list().firstOrNull { it.peer.pid == peer.pid }?.launcher ?: run {
        put("fail no_launcher")
        finish(1)
    }
    when (val r = client.sharing(peer, l.sid, op)) {
        is ShareReply.Listed -> {
            val s = r.sharing
            val members = s.members?.map { mapOf("id" to it.id, "name" to it.name, "seen_age" to it.seenAge) }
            put(
                "list " + jsonLine(
                    mapOf("team" to s.team, "members" to members, "more" to s.more, "shares" to s.shares.map(::shareJSON), "error" to s.error),
                ),
            )
            finish(0)
        }
        is ShareReply.Done -> {
            val link = r.link?.let { mapOf("id" to it.id, "url" to it.url, "until" to it.until) }
            put("done " + jsonLine(mapOf("text" to r.text, "shares" to r.shares?.map(::shareJSON), "link" to link)))
            finish(0)
        }
        ShareReply.Pending -> {
            put("pending")
            finish(0)
        }
        is ShareReply.Consent -> {
            put("consent ${r.title}\t${r.question}\t${r.detail}")
            finish(2)
        }
        is ShareReply.Refused -> {
            put("refused ${r.code} ${r.text}")
            finish(1)
        }
        is ShareReply.Failed -> {
            put("fail ${r.failure.code}")
            finish(1)
        }
    }
}

/**
 * schedule 配对编号 list [--have 摘要] | log 运行 | pick 模板 | add 选项… | edit 任务 选项… | on|off|rm|run 任务 | merge 运行 | drop 运行 [--granted]
 * 那台机器上的定时任务（Schedule.kt，RemoteClient.schedule）：经那台机器的启动器。选项：--template 模板 --preset 现成的任务 --name 名字 --prompt 话
 * --dir 文件夹 --at 03:10,… [--days 1,3,…] [--weeks 几周] --account 编号|auto --branch on|off。说（一行）：
 * same、done {text, started, schedule: {digest, can_add, more, tasks, runs, presets}（没带列表是 null）}、run {一次运行}、
 * picked {none, accounts: [{id, name, plan, usable, code, why, hidden}]}、pending、consent 标题<TAB>问题<TAB>说明（退出码 2）、
 * refused 原因码 原因、fail 原因（退出码 1）
 */
fun schedule(client: RemoteClient, args: List<String>, peerOf: (String) -> Peer): Nothing {
    if (args.size < 3) {
        put("fail no_peer")
        finish(1)
    }
    val peer = peerOf(args[1])
    val rest = args.drop(3)
    val opt = { k: String -> optAfter(rest, k) }
    val whenRuns = opt("--at")?.let { at ->
        ScheduleWhen(
            opt("--days")?.split(",")?.mapNotNull { it.toIntOrNull() } ?: ScheduleWhen.everyDay, at.split(",").filter { it.isNotEmpty() },
            opt("--weeks")?.toIntOrNull() ?: 1,
        )
    }
    val change = ScheduleChange(
        opt("--template"), opt("--preset"), opt("--name"), opt("--prompt"), opt("--dir"), whenRuns,
        opt("--account")?.let { if (it == "auto") "" else it }, opt("--branch")?.let { it == "on" },
    )
    val id = rest.firstOrNull()
    val ask: ScheduleAsk? = when (args[2]) {
        "list" -> ScheduleAsk.Listed(opt("--have"))
        "log" -> id?.let { ScheduleAsk.Log(it) }
        "pick" -> id?.let { ScheduleAsk.Pick(it) }
        "add" -> ScheduleAsk.Add(change)
        "edit" -> id?.let { ScheduleAsk.Edit(it, change) }
        "on", "off" -> id?.let { ScheduleAsk.Turn(it, args[2] == "on") }
        "rm" -> id?.let { ScheduleAsk.Remove(it) }
        "run" -> id?.let { ScheduleAsk.Run(it) }
        "merge" -> id?.let { ScheduleAsk.Merge(it) }
        "drop" -> id?.let { ScheduleAsk.Drop(it, "--granted" in rest) }
        else -> null
    }
    if (ask == null) {
        say("用法：ccaguest schedule 配对编号 list [--have 摘要] | log 运行 | pick 模板 | add … | edit 任务 … | on|off|rm|run 任务 | merge 运行 | drop 运行 [--granted]")
        exitProcess(64)
    }
    val l = client.list().firstOrNull { it.peer.pid == peer.pid }?.launcher ?: run {
        put("fail no_launcher")
        finish(1)
    }
    when (val r = client.schedule(peer, l.sid, ask)) {
        ScheduleReply.Same -> {
            put("same")
            finish(0)
        }
        is ScheduleReply.Done -> {
            put("done " + jsonLine(mapOf("text" to r.text, "started" to r.started, "schedule" to r.schedule?.let(::scheduleJSON))))
            finish(0)
        }
        is ScheduleReply.Run -> {
            put("run " + jsonLine(scheduleRunJSON(r.run)))
            finish(0)
        }
        is ScheduleReply.Picked -> {
            val accounts = r.pick.accounts.map {
                mapOf(
                    "id" to it.id, "name" to it.name, "plan" to it.plan, "usable" to it.usable, "code" to it.code, "why" to it.why, "hidden" to it.hidden,
                )
            }
            put("picked " + jsonLine(mapOf("none" to r.pick.none, "accounts" to accounts)))
            finish(0)
        }
        ScheduleReply.Pending -> {
            put("pending")
            finish(0)
        }
        is ScheduleReply.Consent -> {
            put("consent ${r.title}\t${r.question}\t${r.detail}")
            finish(2)
        }
        is ScheduleReply.Refused -> {
            put("refused ${r.code} ${r.text}")
            finish(1)
        }
        is ScheduleReply.Failed -> {
            put("fail ${r.failure.code}")
            finish(1)
        }
    }
}

fun manage(client: RemoteClient, args: List<String>, peerOf: (String) -> Peer): Nothing {
    if (args.size < 3) {
        put("fail no_peer")
        finish(1)
    }
    val peer = peerOf(args[1])
    val rest = args.drop(3)
    val opt = { k: String -> optAfter(rest, k) }
    val op: ManageOp? = when (args[2]) {
        "usage" -> ManageOp.Usage(opt("--tool"), opt("--account"))
        "cost" -> ManageOp.Cost
        "remote" -> rest.firstOrNull()?.let { ManageOp.Remote(it == "on") }
        "inline" -> rest.firstOrNull()?.let { ManageOp.Inline(it == "on") }
        "lan" -> rest.firstOrNull()?.let { ManageOp.Lan(it == "on") }
        "cost_line" -> rest.firstOrNull()?.let { ManageOp.CostLine(it == "on") }
        "cost_review" -> rest.firstOrNull()?.let { ManageOp.CostReview(it) }
        "rename" -> if (rest.size >= 2) ManageOp.Rename(rest[0], rest[1]) else null
        "team_alias" -> if (rest.size >= 2) ManageOp.TeamAlias(rest[0], rest[1]) else null
        "team_alias_all" -> ManageOp.TeamAliasAll(opt("--team"), opt("--scope"))
        "reorder" -> if (rest.size >= 2) ManageOp.Reorder(rest[0], rest.drop(1)) else null
        "reset" -> rest.firstOrNull()?.let { ManageOp.Reset(it, "--granted" in rest) }
        "exit_tz" -> if (rest.size >= 2 && rest[1] in listOf("on", "off")) ManageOp.ExitTz(rest[0], rest[1] == "on") else null
        "team_rm" -> rest.firstOrNull()?.let { ManageOp.TeamDropped(it, DroppedChoice.Delete("--granted" in rest)) }
        "team_keep" -> rest.firstOrNull()?.let { ManageOp.TeamDropped(it, DroppedChoice.Keep) }
        "team_park" -> rest.firstOrNull()?.let { ManageOp.TeamDropped(it, DroppedChoice.Park) }
        "fingerprint" -> rest.firstOrNull()?.let { ManageOp.Fingerprint(it) }
        "fp_threshold" -> if (rest.size >= 2) rest[1].toIntOrNull()?.let { ManageOp.FpThreshold(rest[0], it) } else null
        "session_limit" -> if (rest.size >= 2) rest[1].toIntOrNull()?.let { ManageOp.SessionLimit(rest[0], it) } else null
        "reviewer" -> {
            fun usual(s: String): String? = if (s == "default") null else s
            val knob: ReviewerKnob? = opt("--model")?.let { ReviewerKnob.Model(usual(it)) } ?: opt("--effort")?.let { ReviewerKnob.Effort(usual(it)) }
                ?: opt("--fast")?.let { s -> ReviewerKnob.Fast(usual(s)?.let { it == "on" }) }
            // --tool：哪种工具的会话（不写是 Claude Code 的，MANAGE 里不带 t）
            val tool = opt("--tool") ?: "claude"
            rest.firstOrNull()?.let { a -> if (knob != null) ManageOp.ReviewerKnob(a, knob, tool) else ManageOp.Reviewer(if (a == "off") null else a, tool) }
        }
        "browser_backup" -> rest.firstOrNull()?.let { ManageOp.BrowserBackup(it) }
        "browser_restore" -> if (rest.size >= 2) ManageOp.BrowserRestore(rest[0], rest[1], "--granted" in rest) else null
        "browser_config" -> {
            val ok = "--granted" in rest
            when {
                // 用那台电脑的真实硬件：不带系统（写了的照样交给协议核心，它不发）
                rest.size >= 3 && rest[1] == "set" && rest[2] == HostMacs.HOST_ID ->
                    ManageOp.BrowserPick(rest[0], rest[2], if (rest.size >= 4 && rest[3] != "--granted") rest[3] else "", ok)
                rest.size >= 4 && rest[1] == "set" -> ManageOp.BrowserPick(rest[0], rest[2], rest[3], ok)
                rest.size >= 2 && rest[1] in listOf("team", "own") -> ManageOp.BrowserConfig(rest[0], rest[1] == "team", ok)
                else -> null
            }
        }
        "browser_kernel" -> if (rest.size >= 2 && rest[1] in listOf("on", "off")) ManageOp.BrowserKernel(rest[0], rest[1] == "on") else null
        "browser_sync" -> rest.lastOrNull()?.takeIf { it == "on" || it == "off" }?.let { ManageOp.BrowserSync(if (rest.size >= 2) rest[0] else null, it == "on") }
        "browser_backup_all" -> ManageOp.BrowserBackupAll
        "browser_sync_now" -> ManageOp.BrowserSyncNow(rest.firstOrNull())
        "relay" -> if (rest.size >= 2) HostRelay.Place.of(rest[0])?.let { ManageOp.RelayUse(it, rest[1]) } else null
        "relay_prefer" -> HostRelay.Place.of(rest.firstOrNull())?.let { ManageOp.RelayPrefer(it) }
        "relay_speed" -> if (rest.size >= 2) HostRelay.Place.of(rest[0])?.let { ManageOp.RelaySpeed(it, rest[1]) } else null
        "relay_ip" -> if (rest.size >= 2) HostRelay.Place.of(rest[0])?.let { ManageOp.RelayIPs(it, rest[1], rest.drop(2)) } else null
        "relay_test" -> HostRelay.Place.of(rest.firstOrNull())?.let { ManageOp.RelayTest(it) }
        "risk_set" -> when {
            rest.firstOrNull() == "default" -> ManageOp.RiskDefault
            rest.size >= 2 && rest[0] == "intercept" && rest[1] in listOf("on", "off") -> ManageOp.RiskIntercept(rest[1] == "on")
            rest.size >= 2 && rest[0] == "safeguard" && rest[1] in listOf("on", "off") -> ManageOp.RiskSafeguard(rest[1] == "on")
            rest.size >= 2 && rest[0] in HostRiskSettings.watchKeys && rest[1] in listOf("on", "off") -> ManageOp.RiskWatch(rest[0], rest[1] == "on")
            rest.size >= 2 -> rest[1].toIntOrNull()?.let { ManageOp.RiskKnob(rest[0], it) }
            else -> null
        }
        "risk_unmute" -> ManageOp.RiskUnmute(opt("--tool"), opt("--repo"))
        "risk_ban" -> rest.firstOrNull()?.let { ManageOp.RiskBan(it) }
        "risk_unban" -> {
            val t = opt("--tool")
            val tb = opt("--tomb")
            if (t != null && tb != null) ManageOp.RiskUnbanTomb(t, tb) else rest.firstOrNull()?.let { ManageOp.RiskUnbanAccount(it) }
        }
        "risk_mark" -> if (rest.size < 3) null else HostCemetery.MarkItem.entries.firstOrNull { it.raw == rest[1] }?.let { ManageOp.RiskMark(rest[0], it, rest[2].takeIf { v -> v != "default" } ?: "") }
        else -> null
    }
    if (op == null) {
        say("用法：ccaguest manage 配对编号 usage|cost|remote|inline|lan|cost_line|cost_review|rename|team_alias|team_alias_all|reorder|reset|exit_tz|team_rm|team_keep|team_park|fingerprint|fp_threshold|session_limit|reviewer|browser_backup|browser_restore|browser_config|browser_kernel|browser_sync|browser_backup_all|browser_sync_now|relay|relay_prefer|relay_speed|relay_ip|relay_test …")
        exitProcess(64)
    }
    val l = client.list().firstOrNull { it.peer.pid == peer.pid }?.launcher ?: run {
        put("fail no_launcher")
        finish(1)
    }
    when (val r = client.manage(peer, l.sid, op)) {
        is ManageResult.Done -> {
            put(if (r.text.isEmpty()) "done" else "done ${r.text}")
            finish(0)
        }
        ManageResult.Pending -> {
            put("pending")
            finish(0)
        }
        is ManageResult.Consent -> {
            put("consent ${r.item}\t${r.title}\t${r.question}\t${r.detail}" + (if (r.scope.isEmpty()) "" else "\t${r.scope}"))
            finish(2)
        }
        is ManageResult.Refused -> {
            put("refused ${r.code} ${r.text}")
            finish(1)
        }
        is ManageResult.Failed -> {
            put("fail ${r.failure.code}")
            finish(1)
        }
    }
}
