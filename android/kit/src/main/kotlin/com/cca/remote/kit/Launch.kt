// 远程启动（Launch.swift；docs/dev/ios.md「新建会话（远程启动）」）：允许远程启动的手机挑那台电脑上写好的一个模板（工具、参数）、在哪个项目里起
// （模板没写文件夹的：Projects.kt）和那台电脑上这个工具的一个账号（3.7.10 起模板不带账号：说明里的 accounts），那台电脑起一个新的会话，手机接着接入它。那台电脑上常驻的
// 启动器（cli/src/cmd/remote/launch.rs）在服务器上登记成一个“会话”，它的说明（有哪些模板）用另一把密钥封给这台手机（launchOpen：旧的 App
// 拿会话说明的密钥解不开，当它不存在）。点了模板：进启动器（和接入会话一样的票据、开场白、握手），头一帧说要起哪个（LAUNCH，不发 HELLO），
// 等它回话（LAUNCHED）。格式见 server/README.md「启动器」，和辅助程序的 launch.rs、template.rs、crypto.rs 的 launch_seal，
// tests/kit/spec.rs 的 launch_seal 是同一套
package com.cca.remote.kit

import java.util.concurrent.Future

/** 那台电脑上的一个模板（启动器的说明里的一项，清理过） */
data class LaunchTemplate(
    /** 编号（8 个小写的十六进制字符） */
    val id: String,
    /**
     * 摘要（16 个小写的十六进制字符）：工具、文件夹、参数算出来的（3.7.9 及以前还有账号），起会话时带回去；那台电脑上改过了就对不上
     * （changed）
     */
    val digest: String,
    val name: String,
    /** claude、codex、agy */
    val tool: String,
    /**
     * 账号（给人看的短名字）。3.7.10 起的电脑写的是给旧版的 App 看的：能挑的只有一个时是它，几个时是「启动时选账号」——有
     * LauncherInfo.accounts 时不用它
     */
    val account: String,
    /** 账号摘要（和账号的状态、会话的说明里的一样；那台电脑不在 Team 里时、3.7.10 起能挑的不止一个时是空的） */
    val aid: String = "",
    /** 文件夹（~/… 的样子）；要选项目的（pick）是那台电脑写的一句话（「启动时选项目」） */
    val dir: String,
    /** 参数（照 shell 的写法引起来、空格隔开；太长的截断了，最后是 …） */
    val args: String,
    /** 能不能带开场白（会话起来以后当作头一句话） */
    val line: Boolean,
    /** 那台电脑上另外设的模型、思考强度（清理过；没设的、那台电脑上的 cca 是旧版的是空的）、快速模式（没设是 null）：3.9.5 起 */
    val model: String = "",
    val effort: String = "",
    val fast: Boolean? = null,
    /** 带着「协作」的模板（说明里的 sw）：起的会话当多账号协作的领队；普通的模板、那台电脑上的 cca 是旧版的是 null */
    val swarm: LaunchSwarm? = null,
    /** 模板没写文件夹，起的时候要选一个项目（说明里的 p，4.2.8 起）：先 RemoteClient.projects 问那台电脑能选哪些，选的带回去（LAUNCH 的 d） */
    val pick: Boolean = false,
) {
    companion object {
        /** 模板的工具只能是这几个 */
        val tools: Set<String> = setOf("claude", "codex", "agy")
    }
}

/**
 * 模板的「协作」（启动器的说明里的 sw：`{"m":最多几个队员,"a":[{"k":工具,"n":短名字}…]}`）。只是给人看的：队员用哪些账号是那台电脑上的模板定的，
 * 起会话时手机挑不了（领队自己挑）。m 不在 1～maxLimit、没有 a 的当没有；a 里不认识的工具、没有名字的那一项不要，最多看 accountsMax 项
 * （和辅助程序 far.rs 的 FarSwarm 一样）
 */
data class LaunchSwarm(
    /** 同时最多几个队员 */
    val max: Int,
    /** 队员能用的账号（照那台电脑上圈的先后） */
    val accounts: List<Account>,
) {
    /** 队员能用的一个账号：工具、那台电脑上给人看的短名字 */
    data class Account(val tool: String, val name: String)

    companion object {
        /** 最多几个队员（辅助程序 swarm.rs 的 MAX_LIMIT） */
        const val maxLimit = 8

        /** 说明里最多几个账号（辅助程序 template.rs 的 ALLOW_MAX） */
        const val accountsMax = 32

        /** 说明里的那一项 */
        internal fun fromJson(j: Any?): LaunchSwarm? {
            val d = jsonObject(j) ?: return null
            val m = jsonInt(d["m"])?.takeIf { it >= 1 && it <= maxLimit } ?: return null
            val a = jsonArray(d["a"]) ?: return null
            return LaunchSwarm(
                m.toInt(),
                a.take(accountsMax).mapNotNull { x ->
                    val o = jsonObject(x) ?: return@mapNotNull null
                    val k = (o["k"] as? String)?.takeIf { it in LaunchTemplate.tools } ?: return@mapNotNull null
                    clean(o["n"], 64).takeIf { it.isNotEmpty() }?.let { Account(k, it) }
                },
            )
        }
    }
}

/** 那台电脑上起会话时能挑的一个账号（启动器的说明里的 accounts，3.7.10 起）：模板用到的工具的、会话经这台服务器中转的 */
data class LaunchAccount(
    /** 编号（16 个小写的十六进制字符，按配对算的，和账号的状态里的编号一样）：起会话时带回去（LAUNCH 的 a） */
    val id: String,
    /** claude、codex、agy */
    val tool: String,
    /** 名字（那台电脑上的别名的短名字） */
    val name: String,
    /** 账号摘要（和账号的状态、会话的说明里的一样；那台电脑不在 Team 里时是空的） */
    val aid: String = "",
)

/** 启动器的说明：那台电脑叫什么、这台手机能起的模板、说明里放不下的还有几个、起会话时能挑的账号、能不能打开并行评审 */
data class LauncherInfo(
    val machine: String,
    val templates: List<LaunchTemplate>,
    val more: Long = 0,
    /** 能挑的账号（3.7.10 起）；那台电脑上的 cca 是旧版时是 null：模板用它自己的账号，起的时候不说用哪个 */
    val accounts: List<LaunchAccount>? = null,
    /**
     * 起会话时能打开并行评审的工具，各由哪种工具评审（说明里的 rv，像 {"claude":"codex"}，4.1.28 起）：那台电脑上选好了由谁评审的才有；
     * 那台电脑上的 cca 是旧版时是 null：起的时候打不开
     */
    val reviews: Map<String, String>? = null,
    /** 这台手机能照模板起会话：只让远程管理、没让远程启动的那一份说明（3.8.0 起）里写着 "launch":false、没有模板 */
    val canLaunch: Boolean = true,
    /** 这台手机能管理那台电脑（说明里的 m，3.8.0 起；Manage.kt） */
    val canManage: Boolean = false,
    /**
     * 这台手机能续接那台电脑上以前的会话（说明里的 rs；旧版的 cca 没有这一项）：LaunchAsk 的 session。能操作那台电脑的手机都能，不用另外允许
     * （4.2.6、4.2.7 的 cca 要另外打开）
     */
    val canResume: Boolean = false,
) {
    /** 用这个模板起会话时能挑的账号（模板的那个工具的）；那台电脑上的 cca 是旧版时是 null（Swift 的 accounts(for:)） */
    fun accountsFor(t: LaunchTemplate): List<LaunchAccount>? = accounts?.filter { it.tool == t.tool }

    /** 用这个模板起会话时打开并行评审的话由哪种工具评审（claude、codex、agy）；打不开是 null（Swift 的 reviewer(for:)） */
    fun reviewerFor(t: LaunchTemplate): String? = reviews?.get(t.tool)
}

/**
 * 一台电脑上的启动器（列会话时认出来的，PeerListing.launcher）。和 Mac App 的 RemoteLauncher（这台 Mac 上的后台进程在不在跑）
 * 不是一回事：名字也分开
 */
class HostLauncher(
    /** 它在服务器上登记成的那个会话的编号：进启动器要的是它的票据 */
    val sid: String,
    val info: LauncherInfo,
    /** 启动器这会儿连着服务器 */
    val online: Boolean,
    busy: Boolean = false,
) {
    /** 连着服务器却有一阵没说话了（那台机器睡着了；3.8.0 起的服务器才给）：起不了 */
    val busy: Boolean = online && busy

    /** 起得了会话（Mac App 的 RemotePeerLauncher.online：state 是 ok） */
    val usable: Boolean get() = online && !busy

    override fun equals(other: Any?): Boolean =
        other is HostLauncher && sid == other.sid && info == other.info && online == other.online && busy == other.busy

    override fun hashCode(): Int = listOf(sid, info, online, busy).hashCode()

    override fun toString(): String = "HostLauncher(sid=$sid, info=$info, online=$online, busy=$busy)"
}

/** P 派生的“启动器的说明”的密钥（和会话的说明的不是同一把：互相解不开） */
fun launchKeys(p: ByteArray): SealKeys = SealKeys(Mac(hmac(p, utf8("cca-remote/v1/launch"))))

/**
 * 解开启动器的说明：认证带着配对编号、启动器的编号（别的配对的、别的密钥封的、会话的说明都解不开）；不是 v1 的是 null。
 * 模板：编号、摘要、工具不是那个样子的不要，编号和前面留下的重复的不要（留头一个）；字照会话的说明那样清理、限长度。另外设的
 * 模型、思考强度、快速模式（mo、ef、fa，3.9.5 起）：不是字的、不是真假的当没设。要选项目的（p）只认 true。
 * 能挑的账号（accounts）同样：编号、工具不是那个样子的、编号重复的不要；没有这一项（旧版的 cca）是 null，不是列表的当作空的
 * （和辅助程序 far.rs 的 launcher_of 一样）。能打开并行评审的工具（rv）：不认识的工具、自己评自己的不要；没有这一项是 null，不是对象的当作空的。
 * launch 是 false 的不能起会话（只让远程管理、续接会话），m 是 true 的能管理那台电脑，rs 是 true 的能续接那台电脑上以前的会话
 */
fun launchOpen(keys: SealKeys, pid: String, sid: String, blob: Any?): LauncherInfo? {
    val pt = unseal("cca-remote-launch", keys, listOf(pid, sid), blob) ?: return null
    val j = parsed(pt) ?: return null
    if (jsonInt(j["v"]) != 1L) return null
    val seen = HashSet<String>()
    val rows = ArrayList<LaunchTemplate>()
    for (x in jsonArray(j["t"]) ?: emptyList()) {
        val t = jsonObject(x) ?: continue
        val id = (t["i"] as? String)?.takeIf { lowerHex(it, 8) } ?: continue
        val h = (t["h"] as? String)?.takeIf { lowerHex(it, 16) } ?: continue
        val k = (t["k"] as? String)?.takeIf { it in LaunchTemplate.tools } ?: continue
        if (!seen.add(id)) continue
        val aid = (t["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: ""
        rows.add(
            LaunchTemplate(
                id = id, digest = h, name = clean(t["n"], 40), tool = k, account = clean(t["a"], 64), aid = aid,
                dir = clean(t["d"], 200), args = clean(t["x"], 300), line = jsonBool(t["l"]) == true,
                model = clean(t["mo"], 64), effort = clean(t["ef"], 16), fast = jsonBool(t["fa"]),
                swarm = LaunchSwarm.fromJson(t["sw"]), pick = jsonBool(t["p"]) == true,
            ),
        )
    }
    // 有这一项（JSON 的 null 也算有，和 Swift 一样：不是列表的当作空的）
    var accounts: List<LaunchAccount>? = null
    if (j.containsKey("accounts")) {
        val list = ArrayList<LaunchAccount>()
        for (x in jsonArray(j["accounts"]) ?: emptyList()) {
            val a = jsonObject(x) ?: continue
            val id = (a["i"] as? String)?.takeIf { lowerHex(it, 16) } ?: continue
            val k = (a["k"] as? String)?.takeIf { it in LaunchTemplate.tools } ?: continue
            if (list.any { it.id == id }) continue
            val aid = (a["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: ""
            list.add(LaunchAccount(id = id, tool = k, name = clean(a["n"], 64), aid = aid))
        }
        accounts = list
    }
    var reviews: Map<String, String>? = null
    if (j.containsKey("rv")) {
        val out = HashMap<String, String>()
        for ((tool, x) in jsonObject(j["rv"]) ?: emptyMap()) {
            val by = x as? String ?: continue
            if (tool in LaunchTemplate.tools && by in LaunchTemplate.tools && by != tool) out[tool] = by
        }
        reviews = out
    }
    return LauncherInfo(
        machine = clean(j["machine"], 48), templates = rows, more = maxOf(jsonInt(j["more"]) ?: 0L, 0L), accounts = accounts,
        reviews = reviews, canLaunch = jsonBool(j["launch"]) != false, canManage = jsonBool(j["m"]) == true,
        canResume = jsonBool(j["rs"]) == true,
    )
}

/**
 * 要起哪个（LAUNCH 帧的内容）：{"v":1,"t":编号,"h":摘要,"c":列,"r":行,"l":开场白,"a":账号,"d":文件夹,"rv":true}，紧凑的 JSON、非 ASCII 原样、键照这个
 * 先后，没有开场白时不带 l，不说用哪个账号（那台电脑上的 cca 是旧版）时不带 a，模板写了文件夹的不带 d，不打开并行评审时不带 rv。续接以前的会话时
 * 没有 t、h、l、d，换成 "s":会话的编号，不带 a 是用它原来的账号。和辅助程序 launch.rs 的 Ask::parse 是一对：它不认的这里就不发
 */
object LaunchAsk {
    /** 新会话的大小（列、行）的范围 */
    val cols = 20..500
    val rows = 5..300

    /** 开场白最多几个字（按 Unicode 码位数，和辅助程序的 chars().count() 一样） */
    const val lineMax = 500

    /** 选的文件夹的路径最多多少个字节（辅助程序 dirs.rs 的 PATH_MAX） */
    const val dirMax = 1024

    /** LAUNCH 的内容最长多少个字节 */
    const val payloadMax = 4096

    /** 开场白能不能发：不是空白，不超过 500 个字，没有控制字符（换行、制表符也算） */
    fun lineOK(s: String): Boolean {
        val u = scalars(s)
        return u.size <= lineMax && !u.all { isWhite(it) } && u.none { Character.getType(it) == Character.CONTROL.toInt() }
    }

    /** 选的文件夹能不能发：有字，不太长，没有控制字符这些看不见的（那台电脑列出来的都是这样的） */
    fun dirOK(s: String): Boolean = s.isNotEmpty() && utf8(s).size <= dirMax && clean(s, Int.MAX_VALUE) == s

    /** 问那台电脑能选哪些项目的那一帧（不是要起会话） */
    val projects: ByteArray get() = Frame.make(Frame.launch, utf8("{\"v\":1,\"dirs\":true}"))

    /** 远程启动的风控一次性授权能不能发（和辅助程序 launch.rs 的 Ask::parse 一样）：risk_conflict 开头，1～160 个可见 ASCII 字节（0x21～0x7E） */
    fun grantOK(s: String): Boolean {
        val b = utf8(s)
        return b.size in 1..160 && s.startsWith("risk_conflict") && b.all { (it.toInt() and 0xff) in 0x21..0x7E }
    }

    /** 大小夹到范围里（App 上次用的、照屏幕算的） */
    fun clamp(cols: Int, rows: Int): Pair<Int, Int> =
        minOf(maxOf(cols, this.cols.first), this.cols.last) to minOf(maxOf(rows, this.rows.first), this.rows.last)

    /**
     * LAUNCH 的内容。dir：选的文件夹（LaunchProjects.dirs 里的一个；模板写了文件夹的不给）。编号、摘要、账号（LaunchAccount.id）不是那个样子，大小不在
     * 范围里，开场白不能发（空的、空白、太长、有控制字符），文件夹不能发，或者风控授权不像样：null
     */
    fun payload(
        id: String,
        digest: String,
        cols: Int,
        rows: Int,
        line: String? = null,
        account: String? = null,
        dir: String? = null,
        review: Boolean = false,
        grant: String? = null,
    ): ByteArray? {
        if (!lowerHex(id, 8) || !lowerHex(digest, 16)) return null
        return payload("\"t\":\"$id\",\"h\":\"$digest\"", cols, rows, line, account, dir, review, grant)
    }

    /** 续接以前的一个会话：session 是它的编号（HostResume.id），account 是换成哪个账号（AccountStatus.id；null：用它原来的）。不能发是 null（同上） */
    fun resumePayload(
        session: String,
        cols: Int,
        rows: Int,
        account: String? = null,
        review: Boolean = false,
        grant: String? = null,
    ): ByteArray? = if (lowerHex(session, 16)) payload("\"s\":\"$session\"", cols, rows, null, account, null, review, grant) else null

    private fun payload(
        what: String,
        cols: Int,
        rows: Int,
        line: String?,
        account: String?,
        dir: String?,
        review: Boolean,
        grant: String?,
    ): ByteArray? {
        if (cols !in this.cols || rows !in this.rows) return null
        val s = StringBuilder("{\"v\":1,$what,\"c\":$cols,\"r\":$rows")
        if (line != null) {
            if (!lineOK(line)) return null
            s.append(",\"l\":").append(quoted(line))
        }
        if (account != null) {
            if (!lowerHex(account, 16)) return null
            s.append(",\"a\":\"$account\"")
        }
        if (dir != null) {
            if (!dirOK(dir)) return null
            s.append(",\"d\":").append(quoted(dir))
        }
        if (review) s.append(",\"rv\":true")
        if (grant != null) {
            if (!grantOK(grant)) return null
            s.append(",\"g\":").append(quoted(grant))
        }
        val b = utf8(s.append("}").toString())
        return if (b.size <= payloadMax) b else null
    }

    /** 整个 LAUNCH 帧（类型、4 个字节的大端长度、内容）；不能发是 null（同 payload） */
    fun frame(
        id: String,
        digest: String,
        cols: Int,
        rows: Int,
        line: String? = null,
        account: String? = null,
        dir: String? = null,
        review: Boolean = false,
        grant: String? = null,
    ): ByteArray? =
        payload(id, digest, cols, rows, line, account, dir, review, grant)?.let { Frame.make(Frame.launch, it) }

    /** 续接以前的一个会话的那一帧（Swift 的 frame(session:)） */
    fun resumeFrame(
        session: String,
        cols: Int,
        rows: Int,
        account: String? = null,
        review: Boolean = false,
        grant: String? = null,
    ): ByteArray? = resumePayload(session, cols, rows, account, review, grant)?.let { Frame.make(Frame.launch, it) }

    /** JSON 的字符串：引号、反斜杠转义，控制字符写成 4 位小写十六进制的那种（开场白里本来就不许有），别的原样（MANAGE 的别名也用它） */
    fun quoted(s: String): String {
        val out = StringBuilder("\"")
        var i = 0
        while (i < s.length) {
            val cp = s.codePointAt(i)
            i += Character.charCount(cp)
            when {
                cp == '"'.code || cp == '\\'.code -> out.append('\\').appendCodePoint(cp)
                cp < 0x20 -> out.append('\\').append('u').append(String.format("%04x", cp))
                else -> out.appendCodePoint(cp)
            }
        }
        return out.append('"').toString()
    }
}

/**
 * 远程启动命中启动前可放行风控冲突时，电脑发回的确认单（LAUNCHED 的 code == "risk_confirm" 里的 risk）：
 * 手机原样弹出选项，用户点其中一个后带上它的 grant（LAUNCH 的 g）再发一次启动请求
 */
data class LaunchRiskPrompt(
    val scope: String,
    val defaultPick: String = "no",
    val title: String,
    val text: String,
    val how: String = "",
    val choices: List<Choice>,
) {
    data class Choice(
        val grant: String,
        val label: String,
    ) {
        val id: String get() = grant

        companion object {
            fun fromJson(x: Any?): Choice? {
                val j = jsonObject(x) ?: return null
                val g = (j["grant"] as? String)?.takeIf { LaunchAsk.grantOK(it) } ?: return null
                val label = Texts0.nonEmpty(clean(j["label"], 64)) ?: return null
                return Choice(g, label)
            }
        }
    }

    companion object {
        fun fromJson(x: Any?): LaunchRiskPrompt? {
            val j = jsonObject(x) ?: return null
            val choices = (jsonArray(j["choices"]) ?: emptyList()).take(6).mapNotNull { Choice.fromJson(it) }
            val title = Texts0.nonEmpty(clean(j["title"], 80)) ?: return null
            if (choices.isEmpty()) return null
            return LaunchRiskPrompt(
                scope = clean(j["scope"], 80),
                defaultPick = Texts0.nonEmpty(clean(j["default"], 24)) ?: "no",
                title = title,
                text = clean(j["text"], 300),
                how = clean(j["how"], 240),
                choices = choices,
            )
        }
    }
}

/** 远程启动的结果（RemoteClient.launch） */
sealed class LaunchResult {
    /** 起来了：新会话的编号（接着用 Attachment 接入它，fresh） */
    data class Launched(val sid: String) : LaunchResult()

    /** 命中启动前高危风控冲突（非烧毁出口硬阻断）：需要先在手机上确认选项，再带上对应的 grant 重发一次 LAUNCH */
    data class RiskConfirm(val prompt: LaunchRiskPrompt) : LaunchResult()

    /**
     * 启动器说不起：原因码（denied、changed、need_account、bad_dir、risk_blocked……，续接会话的另有 no_record、running，App 的说法照它说）、那台电脑写的
     * 原因（清理过，可能是空的）
     */
    data class Refused(val code: String, val text: String) : LaunchResult()

    /**
     * 没等到启动器回话。原因是服务器、这一头的（RemoteFailure 的那些：unreachable、no_session……）、连接关掉的那几个词（Link：
     * nohost、lost、refused……），另有 timeout（20 秒没回话）、cancelled（调用方不等了）、bad_ask（大小、开场白、选的文件夹不能发）
     */
    data class Failed(val failure: RemoteFailure) : LaunchResult()

    companion object {
        /** LAUNCHED 帧的内容：{"v":1,"ok":true,"sid":新会话的编号} 或者 {"v":1,"ok":false,"code":原因码,"text":原因}（code 是 risk_confirm 时另有 risk）；样子不对是 null */
        fun parse(payload: ByteArray): LaunchResult? {
            val j = parsed(payload) ?: return null
            if (jsonInt(j["v"]) != 1L) return null
            val ok = jsonBool(j["ok"]) ?: return null
            if (ok) {
                val sid = (j["sid"] as? String)?.takeIf { lowerHex(it, 32) } ?: return null
                return Launched(sid)
            }
            val code = (j["code"] as? String)?.takeIf { codeWord(it) } ?: return null
            if (code == "risk_confirm") {
                LaunchRiskPrompt.fromJson(j["risk"])?.let { return RiskConfirm(it) }
            }
            return Refused(code, clean(j["text"], 300))
        }
    }
}

/** 启动器的原因码的样子：小写字母和下划线，1～32 个 */
fun codeWord(s: String): Boolean {
    val b = utf8(s)
    return b.size in 1..32 && b.all { it in 0x61..0x7A || it == 0x5F.toByte() }
}

/** 进启动器的连接上的计时 */
private val waitTimers = SerialQueue("cca.remote.wait")

/**
 * 起一条进启动器的连接（open：要票据、起 Link，头一帧是 LAUNCH 或者 MANAGE；改别名时进的是会话，头一帧是 RENAME），等它回话：
 * 先到的那一个算数——它的回话（read 读成的，
 * 读不懂是 error）、连接关了、timeout 秒到了（从调用算起）、调用的线程被打断了（cancelled）。failed：没等到时的结果
 * （Swift 的 LauncherReply.failed）。阻塞到有结果
 */
fun <R : Any> awaitReply(timeout: Double, read: (ByteArray) -> R?, failed: (RemoteFailure) -> R, open: (Link.Events) -> Link): R {
    val wait = ReplyWait<R>()
    val got: (ByteArray) -> Unit = { b -> wait.end(read(b) ?: failed(RemoteFailure("error"))) }
    val events = Link.Events(launched = got, managed = got, renamed = got, close = { why -> wait.end(failed(RemoteFailure(why))) })
    wait.begin(timeout) { wait.end(failed(RemoteFailure("timeout"))) }
    kitIO.execute {
        try {
            wait.hold(open(events))
        } catch (e: Exception) {
            wait.end(failed(e as? RemoteFailure ?: RemoteFailure("error")))
        }
    }
    return try {
        wait.await()
    } catch (e: InterruptedException) {
        wait.end(failed(RemoteFailure("cancelled")))
        Thread.currentThread().interrupt()
        wait.await()
    }
}

/** 远程启动：等 LAUNCHED（awaitReply） */
fun awaitLaunch(timeout: Double = LaunchWait.timeout, open: (Link.Events) -> Link): LaunchResult =
    awaitReply(timeout, LaunchResult::parse, { LaunchResult.Failed(it) }, open)

object LaunchWait {
    /** 起会话、问能选哪些项目：从要票据算起，最多等这么久（秒）。那台电脑读一遍授权目录最多 8 秒（dirs.rs 的 LIST_WAIT） */
    const val timeout = 20.0
}

/** 等启动器回话（awaitReply）：只认头一个结果，之后来的不理；到了就关掉连接、不再计时 */
class ReplyWait<R : Any> {
    private val lock = Object()
    private var result: R? = null
    private var link: Link? = null
    private var timer: Future<*>? = null

    fun begin(timeout: Double, onTimeout: () -> Unit) {
        val t = waitTimers.after(timeout, onTimeout)
        val over = synchronized(lock) {
            if (result == null) timer = t
            result != null
        }
        if (over) t.cancel(false)
    }

    /** 连接建好了：结束时关掉它（已经结束了的马上关） */
    fun hold(l: Link) {
        val over = synchronized(lock) {
            if (result == null) link = l
            result != null
        }
        if (over) l.lost()
    }

    fun end(r: R) {
        val l: Link?
        val t: Future<*>?
        synchronized(lock) {
            if (result != null) return
            result = r
            l = link
            t = timer
            link = null
            timer = null
            lock.notifyAll()
        }
        t?.cancel(false)
        l?.lost()
    }

    /** 等到结果（打断了抛 InterruptedException） */
    fun await(): R =
        synchronized(lock) {
            while (result == null) lock.wait()
            result!!
        }
}
