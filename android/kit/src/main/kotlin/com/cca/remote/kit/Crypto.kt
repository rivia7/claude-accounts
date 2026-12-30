// 配对、会话的说明用到的密码学（Crypto.swift）。格式照 server/README.md「远程会话的中转」，和 cca 的辅助程序（cli/src/cmd/remote/crypto.rs）、
// tests/kit/spec.rs、ios/CcaRemoteKit 是同一套：几份实现要能互相配对、握手、收发。只用 HMAC-SHA256、SHA-256（Java 自带的），PBKDF2 自己算
// （Java 的 PBKDF2 只收字符的密码，配对码是任意的字节）；打开共享的链接时另掺一把只用一次的 X25519（BouncyCastle，LinkKey）
package com.cca.remote.kit

import java.security.MessageDigest
import javax.crypto.spec.SecretKeySpec
import org.bouncycastle.crypto.params.X25519PrivateKeyParameters
import org.bouncycastle.crypto.params.X25519PublicKeyParameters

/** 一个 0 字节（Swift 里写成 "\0" 的） */
internal val NUL: String = Char(0).toString()

/** 一把 HMAC-SHA256 的密钥：初始化好的状态留着，每次接着算（doFinal 以后又回到刚初始化的样子）。几处一起用时一个个来 */
class Mac(key: ByteArray) {
    private val base: javax.crypto.Mac =
        javax.crypto.Mac.getInstance("HmacSHA256").apply {
            // 空的密钥和一个 0 字节的一样（HMAC 拿 0 把密钥补到 64 个字节）：Java 不收空的
            init(SecretKeySpec(if (key.isEmpty()) ByteArray(1) else key, "HmacSHA256"))
        }

    fun mac(vararg parts: ByteArray): ByteArray =
        synchronized(base) {
            for (p in parts) base.update(p)
            base.doFinal()
        }
}

fun hmac(key: ByteArray, msg: ByteArray): ByteArray = Mac(key).mac(msg)

fun sha256(b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(b)

/** 加密和认证各一把 */
class SealKeys(val enc: Mac, val mac: Mac) {
    /** 从一把密钥派生：HMAC(k, "enc")、HMAC(k, "mac") */
    constructor(from: Mac) : this(Mac(from.mac(utf8("enc"))), Mac(from.mac(utf8("mac"))))
}

/** 密钥流：HMAC(enc, nonce + 8 字节大端的块号)，一块 32 个字节，和 data 异或（原地改） */
fun xorStream(enc: Mac, nonce: ByteArray, data: ByteArray) {
    var at = 0
    var i = 0L
    while (at < data.size) {
        val ks = enc.mac(nonce, u64be(i))
        val n = minOf(32, data.size - at)
        for (j in 0 until n) data[at + j] = (data[at + j].toInt() xor ks[j].toInt()).toByte()
        at += 32
        i++
    }
}

// ---- 封好的一份（{n, c, t}：配对时交换的、会话的说明）

private fun sealTag(label: String, mac: Mac, ad: List<String>, n: ByteArray, c: ByteArray): ByteArray =
    mac.mac(utf8((listOf(label) + ad).joinToString("") { it + NUL }), n, c)

fun seal(label: String, keys: SealKeys, ad: List<String>, pt: ByteArray, nonce: ByteArray? = null): Map<String, String> {
    val n = nonce ?: random(16)
    val c = pt.copyOf()
    xorStream(keys.enc, n, c)
    return mapOf("n" to n.b64, "c" to c.b64, "t" to sealTag(label, keys.mac, ad, n, c).b64)
}

/** 认证过的明文；认证不过、样子不对是 null */
fun unseal(label: String, keys: SealKeys, ad: List<String>, blob: Any?): ByteArray? {
    val b = jsonObject(blob) ?: return null
    val n = (b["n"] as? String)?.let { unb64(it) } ?: return null
    val c = (b["c"] as? String)?.let { unb64(it) } ?: return null
    val t = (b["t"] as? String)?.let { unb64(it) } ?: return null
    if (n.size != 16 || !same(t, sealTag(label, keys.mac, ad, n, c))) return null
    xorStream(keys.enc, n, c)
    return c
}

/** JSON，用空格补齐到 256 的整数倍（密文的长短不透露名字有多长） */
fun padded(obj: Map<String, Any?>): ByteArray {
    val pt = Json.bytes(obj)
    return pt + ByteArray((256 - pt.size % 256) % 256) { 0x20 }
}

fun parsed(pt: ByteArray): Map<String, Any?>? = jsonObject(Json.parse(pt))

/** JSON 里的一个数（true / false 不算） */
fun jsonNumber(x: Any?): Double? = (x as? Number)?.toDouble()

/** JSON 里的一个整数（绝对值小于 10^15） */
fun jsonInt(x: Any?): Long? {
    val d = jsonNumber(x) ?: return null
    return if (d.isFinite() && d == Math.floor(d) && Math.abs(d) < 1e15) d.toLong() else null
}

// ---- 配对码

/** Crockford base32 */
private const val B32 = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"

/** 输入的配对码（大小写、横线、空格随意；I L 当 1、O 当 0）→ 10 个字节；不对是 null */
fun codeBytes(input: String): ByteArray? {
    val digits = ArrayList<Int>()
    val up = input.uppercase()
    var i = 0
    while (i < up.length) {
        val cp = up.codePointAt(i)
        i += Character.charCount(cp)
        when (cp) {
            '-'.code, ' '.code, '\t'.code, '\n'.code, '\r'.code -> continue
            'I'.code, 'L'.code -> digits.add(1)
            'O'.code -> digits.add(0)
            else -> {
                val v = if (cp < 128) B32.indexOf(cp.toChar()) else -1
                if (v < 0) return null
                digits.add(v)
            }
        }
    }
    if (digits.size != 16) return null
    val out = ByteArray(10)
    var n = 0
    var acc = 0
    var bits = 0
    for (d in digits) {
        acc = (acc shl 5) or d
        bits += 5
        if (bits >= 8) {
            bits -= 8
            out[n++] = (acc ushr bits).toByte()
            acc = acc and ((1 shl bits) - 1)
        }
    }
    return out
}

/** 10 个字节 → XXXX-XXXX-XXXX-XXXX */
fun codeText(c: ByteArray): String {
    val out = StringBuilder()
    var acc = 0
    var bits = 0
    for (b in c) {
        acc = (acc shl 8) or (b.toInt() and 0xff)
        bits += 8
        while (bits >= 5) {
            bits -= 5
            out.append(B32[(acc ushr bits) and 31])
            acc = acc and ((1 shl bits) - 1)
        }
    }
    return out.chunked(4).joinToString("-")
}

// ---- 配对

class PairKeys(val kc: Mac, val keys: SealKeys, val rid: String)

/** PBKDF2-HMAC-SHA256 */
fun pbkdf2(password: ByteArray, salt: ByteArray, rounds: Int, length: Int): ByteArray {
    val prf = javax.crypto.Mac.getInstance("HmacSHA256")
    prf.init(SecretKeySpec(if (password.isEmpty()) ByteArray(1) else password, "HmacSHA256"))
    val out = ByteArray(length)
    var at = 0
    var block = 1
    while (at < length) {
        prf.update(salt)
        prf.update(u32be(block))
        var u = prf.doFinal()
        val t = u.copyOf()
        for (r in 1 until rounds) {
            u = prf.doFinal(u)
            for (j in t.indices) t[j] = (t[j].toInt() xor u[j].toInt()).toByte()
        }
        val n = minOf(t.size, length - at)
        System.arraycopy(t, 0, out, at, n)
        at += n
        block++
    }
    return out
}

/** 配对码 → {kc, keys, rid}。配对码只有 80 位，所以这一步故意算得慢（PBKDF2 65536 轮）：别在界面的线程上调 */
fun pairKeys(code: ByteArray): PairKeys {
    val kc = Mac(pbkdf2(code, utf8("cca-remote/v1/pair"), 65536, 32))
    return PairKeys(kc, SealKeys(kc), kc.mac(utf8("rid")).hex.take(32))
}

/** 配对时放到服务器上的那一份。role："a" 显示配对码的 / "b" 输入的 */
fun pairMsg(keys: SealKeys, rid: String, role: String, fp: String, nonce: ByteArray, name: String, x: ByteArray? = null): Map<String, String> {
    val doc = LinkedHashMap<String, Any?>()
    doc["v"] = 1
    doc["fp"] = fp
    doc["n"] = nonce.hex
    doc["name"] = name
    if (x != null) doc["x"] = x.hex
    return seal("cca-remote-pair", keys, listOf(rid, role), padded(doc))
}

class PairOpened(
    val fp: String,
    val n: ByteArray,
    val name: String,
    /** 是共享一个会话的（宿主在里面多写一项 share）：给看哪一个会话、看多少秒。普通的配对没有 */
    val share: ShareOffer? = null,
)

/** 共享的链接里宿主说的：给看哪一个会话、从配成时算起看多少秒，和它那一把一次性公钥（LinkKey 拿它算密钥） */
class ShareOffer(val sid: String, val ttl: Double, val x: ByteArray) {
    companion object {
        internal fun fromJson(s: Any?, x: Any?): ShareOffer? {
            val d = jsonObject(s) ?: return null
            val sid = (d["sid"] as? String)?.takeIf { lowerHex(it, 32) } ?: return null
            val ttl = jsonInt(d["ttl"])?.takeIf { it > 0 } ?: return null
            val pub = (x as? String)?.let { unhex(it) }?.takeIf { it.size == 32 } ?: return null
            return ShareOffer(sid, ttl.toDouble(), pub)
        }
    }
}

/**
 * 打开共享的链接时这台手机出的一把只用这一次的 X25519 密钥：和宿主的那一把算出来的掺进密钥里。链接是经聊天软件发来的，原文日后给别人看到了，
 * 光凭它（连同服务器上的密文）也算不出这一次的密钥
 */
class LinkKey {
    private val key = X25519PrivateKeyParameters(random(32), 0)

    val pub: ByteArray = key.generatePublicKey().encoded

    /** p0：照配对算出来的（pairSecret）；host：宿主的那一把公钥，不像样（长短不对、算出来全是零）是 null。回这一次的密钥 P 和它的编号 */
    fun secret(p0: ByteArray, host: ByteArray): Pair<ByteArray, String>? {
        if (host.size != 32) return null
        val z = ByteArray(32)
        try {
            key.generateSecret(X25519PublicKeyParameters(host, 0), z, 0)
        } catch (e: IllegalStateException) {
            return null
        }
        if (z.all { it.toInt() == 0 }) return null
        val p = Mac(p0).mac(utf8("cca-remote/v1/share-dh$NUL"), z, host, pub)
        return p to pairID(p)
    }
}

fun pairOpen(keys: SealKeys, rid: String, role: String, blob: Any?): PairOpened? {
    val pt = unseal("cca-remote-pair", keys, listOf(rid, role), blob) ?: return null
    val j = parsed(pt) ?: return null
    if (jsonInt(j["v"]) != 1L) return null
    val fp = j["fp"] as? String ?: return null
    val n = (j["n"] as? String)?.let { unhex(it) } ?: return null
    if (n.size != 32) return null
    // 写着 share、样子又不对的（没带那一把一次性公钥的也是）：不猜它是配对还是共享，当解不开
    val share = if (j.containsKey("share")) ShareOffer.fromJson(j["share"], j["x"]) ?: return null else null
    return PairOpened(fp, n, j["name"] as? String ?: "", share)
}

/** 两台设备之间的密钥 P 和它的编号（服务器只知道编号）。a 是显示配对码的那台 */
fun pairSecret(kc: Mac, na: ByteArray, nb: ByteArray, fpa: String, fpb: String): Pair<ByteArray, String> {
    val p = kc.mac(utf8("secret$NUL"), na, nb, utf8(fpa + NUL + fpb + NUL))
    return p to pairID(p)
}

/** 一把密钥 P 的编号 */
private fun pairID(p: ByteArray): String = hmac(p, utf8("cca-remote/v1/pid")).hex.take(32)

/** 对方写的、服务器转交的文字，显示之前：去掉控制字符、双向控制字符，限制长度（按 Unicode 码位数），去掉两头的空白 */
fun clean(s: Any?, max: Int): String {
    val str = s as? String ?: return ""
    val out = StringBuilder()
    var kept = 0
    var i = 0
    while (i < str.length && kept < max) {
        val v = str.codePointAt(i)
        i += Character.charCount(v)
        if (v <= 0x1F || v in 0x7F..0x9F || v == 0x200E || v == 0x200F || v in 0x202A..0x202E || v in 0x2066..0x2069) continue
        out.appendCodePoint(v)
        kept++
    }
    return out.toString().trim()
}

/**
 * Unicode 的空白（Swift 的 Unicode.Scalar.Properties.isWhitespace：White_Space 这个属性，照 Unicode 的表写死）。
 * Java 的 Character.isWhitespace 不一样：多算了 U+001C–U+001F，不算不断行的空格
 */
fun isWhite(cp: Int): Boolean =
    cp in 0x09..0x0D || cp == 0x20 || cp == 0x85 || cp == 0xA0 || cp == 0x1680 || cp in 0x2000..0x200A ||
        cp == 0x2028 || cp == 0x2029 || cp == 0x202F || cp == 0x205F || cp == 0x3000

/**
 * 去掉两头的空白和换行（Swift 的 trimmingCharacters(in: .whitespacesAndNewlines)：Z* 这几类、U+0009–U+000D、U+0085）。
 * Kotlin 的 trim() 多去掉 U+001C–U+001F、不去掉 U+0085：没清理过的字用这个
 */
fun trimNL(s: String): String {
    fun white(c: Char): Boolean =
        c in '\t'..'\r' || c.code == 0x85 || Character.getType(c).let {
            it == Character.SPACE_SEPARATOR.toInt() || it == Character.LINE_SEPARATOR.toInt() || it == Character.PARAGRAPH_SEPARATOR.toInt()
        }
    var a = 0
    var b = s.length
    while (a < b && white(s[a])) a++
    while (b > a && white(s[b - 1])) b--
    return s.substring(a, b)
}

/** 有几个码位（Swift 的 unicodeScalars.count；Kotlin 的 length 是 UTF-16 的个数） */
fun scalarCount(s: String): Int = s.codePointCount(0, s.length)

/** 前 n 个码位（Swift 的 String(s.unicodeScalars.prefix(n))） */
fun prefixScalars(s: String, n: Int): String =
    if (scalarCount(s) <= n) s else s.substring(0, s.offsetByCodePoints(0, maxOf(n, 0)))

/** 码位（Swift 的 s.unicodeScalars） */
fun scalars(s: String): List<Int> = s.codePoints().toArray().toList()

/** 去掉两头的空格和制表符（Swift 的 trimmingCharacters(in: .whitespaces)：Zs 和 \t；换行不算） */
fun trimSpaces(s: String): String {
    fun sp(c: Char) = c == '\t' || Character.getType(c) == Character.SPACE_SEPARATOR.toInt()
    var a = 0
    var b = s.length
    while (a < b && sp(s[a])) a++
    while (b > a && sp(s[b - 1])) b--
    return s.substring(a, b)
}

/** 会话的说明（宿主封给这个配对的） */
class SessionInfo(
    val machine: String,
    val tool: String,
    val name: String,
    val cwd: String,
    val since: Double,
    /** 只看（宿主那边定的） */
    val viewOnly: Boolean,
    /** 会话用的是哪个账号（账号摘要，和账号的状态里的 AccountStatus.aid 一样）；那台电脑不在 Team 里、旧版的宿主没给是空的 */
    val aid: String = "",
    canEnd: Boolean = false,
    /** 会话的内容简介（会话的标题）：一行、最多 topicMax 个字；还没有、旧版的宿主不给是空的 */
    val topic: String = "",
    /**
     * 会话的别名（在电脑上 cca remote rename、Mac App 和这台手机上改的，宿主记着，变了再报一次说明）：一行、最多 aliasMax 个字；没起过、
     * 旧版的宿主不给是空的。列表、终端的标题先写它
     */
    val alias: String = "",
    canRename: Boolean = false,
    canImage: Boolean = false,
    lan: List<String> = emptyList(),
    /** 在哪一次多账号协作里（说明里的 swarm）：领队，还是哪个队员。列表照它把队员放到领队下面；不在协作里、旧版的宿主不给是 null */
    val swarm: SwarmTag? = null,
    /** 协作的队员这一轮怎么样了（说明里的 turn，只有队员有）：旧版的宿主不给、状态认不出是 null（当在干活） */
    val turn: SwarmTurn? = null,
    review: Review? = null,
    canShare: Boolean = false,
    shared: Long = 0,
) {
    /**
     * 并行评审有等着定交不交给会话里的模型的意见（说明里的 review：只给能操作的配对，只有 Codex、Antigravity 的会话有；Review.kt）：会话列表里
     * 说一句。没有、只让看的、旧版的宿主不给是 null；接着的终端照宿主说的 REVIEW 帧（Attachment.onReview）
     */
    val review: Review? = if (viewOnly) null else review

    /** 这台手机结束得了它（宿主说的 end：能操作的配对，远程启动的、终端里起的会话都算；4.0.17 及以前的宿主只给远程启动的；只看的总是不能） */
    val canEnd: Boolean = canEnd && !viewOnly

    /** 这台手机改得了它的别名（宿主说的 rename：能操作的配对、cca 3.9.5 起的宿主） */
    val canRename: Boolean = canRename && !viewOnly

    /** 这台手机贴得了图片（宿主说的 image：能操作的配对、会话里的程序收图片——Claude Code、Codex、Antigravity 都收，cca 3.9.5 起的宿主） */
    val canImage: Boolean = canImage && !viewOnly

    /**
     * 这个会话共享得了（宿主说的 share：能操作的配对、能共享会话的那一版 cca 起的宿主）：给 Team 里的设备，或者给 Team 外面的人一个只能看的链接。共享经远程管理
     * 请那台电脑做（ManageOp.Share……），要它让这台手机管理
     */
    val canShare: Boolean = canShare && !viewOnly

    /** 现在共享着几个（宿主说的 shared：给了 Team 里的几台、开着几个链接） */
    val shared: Long = if (viewOnly) 0 else maxOf(shared, 0)

    /**
     * 宿主在局域网里的地址（`a.b.c.d:端口`，照说明里的先后，最多 lanMax 个）：这台手机和它在同一个网段里时，接入先直接连过去（局域网直连，
     * Lan.kt）。那台电脑关了局域网直连、开着防火墙、不在局域网里，旧版的宿主不给，都是空的
     */
    val lan: List<String> = lan.filter { Lan.parse(it) != null }.take(lanMax)

    /** 别人只共享给这台手机看的那个会话的说明：是哪个程序、哪台机器、别名、什么时候起的，别的都不要（宿主本来就不写，也不认） */
    val watched: SessionInfo
        get() = SessionInfo(machine = machine, tool = tool, name = "", cwd = "", since = since, viewOnly = true, alias = alias)

    override fun equals(other: Any?): Boolean =
        other is SessionInfo && machine == other.machine && tool == other.tool && name == other.name && cwd == other.cwd &&
            since == other.since && viewOnly == other.viewOnly && aid == other.aid && canEnd == other.canEnd && topic == other.topic &&
            alias == other.alias && canRename == other.canRename && canImage == other.canImage && lan == other.lan && swarm == other.swarm &&
            turn == other.turn && review == other.review && canShare == other.canShare && shared == other.shared

    override fun hashCode(): Int = listOf(machine, name, cwd, since).hashCode()

    override fun toString(): String =
        "SessionInfo(machine=$machine, tool=$tool, name=$name, cwd=$cwd, since=$since, viewOnly=$viewOnly, aid=$aid, canEnd=$canEnd, topic=$topic, " +
            "alias=$alias, canRename=$canRename, canImage=$canImage, lan=$lan, swarm=$swarm, turn=$turn, review=$review, canShare=$canShare, " +
            "shared=$shared)"

    companion object {
        /** 内容简介最多几个字（辅助程序的 TOPIC_MAX） */
        const val topicMax = 80

        /** 宿主说的内容简介（TOPIC 帧的内容，UTF-8）照说明里的 topic 那样整理：换行、几个空白并成一个空格，去掉控制字符，最多 topicMax 个字 */
        fun topicText(payload: ByteArray): String = clean(words(String(payload, Charsets.UTF_8)).joinToString(" "), topicMax)

        /** 别名最多几个字（辅助程序的 ALIAS_MAX） */
        const val aliasMax = 40

        /** 说明里最多几个地址（辅助程序 lan.rs 的 MAX_ADDRS） */
        const val lanMax = 4
    }
}

/** P 派生的“会话的说明”的密钥 */
fun dirKeys(p: ByteArray): SealKeys = SealKeys(Mac(hmac(p, utf8("cca-remote/v1/dir"))))

fun dirOpen(keys: SealKeys, pid: String, sid: String, blob: Any?): SessionInfo? {
    val pt = unseal("cca-remote-dir", keys, listOf(pid, sid), blob) ?: return null
    return dirInfo(parsed(pt) ?: return null)
}

/** 解开的说明（JSON）读成 SessionInfo：不是 v1 的是 null */
fun dirInfo(j: Map<String, Any?>): SessionInfo? {
    if (jsonInt(j["v"]) != 1L) return null
    val since = jsonNumber(j["since"])?.takeIf { it.isFinite() } ?: 0.0
    val aid = (j["aid"] as? String)?.takeIf { lowerHex(it, 32) } ?: ""
    // 内容简介、别名：换行、几个空白并成一个空格（宿主那边也这样做过；别的宿主送来的照样整理）
    val line = { v: Any? -> (v as? String)?.let { words(it).joinToString(" ") } }
    val topic = line(j["topic"])
    return SessionInfo(
        machine = clean(j["machine"], 48),
        tool = clean(j["tool"], 16),
        name = clean(j["name"], 48),
        cwd = clean(j["cwd"], 200),
        since = since,
        viewOnly = j["access"] as? String == "view",
        aid = aid,
        canEnd = jsonBool(j["end"]) == true,
        topic = clean(topic, SessionInfo.topicMax),
        alias = clean(line(j["alias"]), SessionInfo.aliasMax),
        canRename = jsonBool(j["rename"]) == true,
        canImage = jsonBool(j["image"]) == true,
        lan = jsonArray(j["lan"])?.mapNotNull { it as? String } ?: emptyList(),
        swarm = SwarmTag.fromJson(j["swarm"]),
        turn = SwarmTurn.fromJson(j["turn"]),
        review = Review.fromJson(j["review"]),
        canShare = jsonBool(j["share"]) == true,
        shared = jsonInt(j["shared"]) ?: 0,
    )
}

/**
 * 会话在哪一次多账号协作里（说明里的 swarm：`{"id":协作的编号,"role":"lead"|"worker","name":队员的名字}`，名字只有队员有）。编号不是
 * 16 个小写的十六进制字符、队员的名字样子不对、role 认不出的不认：这个会话当不在协作里（和辅助程序 local.rs 的 SwarmTag::from_dict 一样）。
 * 照着认的做出来用 of（Swift 的 init?(id:worker:name:)）
 */
data class SwarmTag(
    /** 协作的编号：同一次协作的领队、队员一样 */
    val id: String,
    /** 是队员（不是就是领队） */
    val worker: Boolean,
    /** 队员的名字（1～nameMax 个小写字母、数字、-，不以 - 开头；它的分支名、文件夹名里也用它）；领队的是空的 */
    val name: String = "",
    /**
     * 领队的：这次协作的看板最新一条的编号（说明里的 board，正整数；还没有、队员的、旧版的宿主不给是 0）。变了再经远程管理要看板
     * （ManageOp.SwarmBoard）
     */
    val board: Long = 0,
) {
    companion object {
        /** 队员的名字最多几个字（辅助程序的 SwarmTag::name_ok） */
        const val nameMax = 24

        /** 样子不对的是 null */
        fun of(id: String, worker: Boolean, name: String = "", board: Long = 0): SwarmTag? {
            if (!lowerHex(id, 16)) return null
            if (worker && (name.length !in 1..nameMax || name[0] == '-' || !name.all { it in 'a'..'z' || it in '0'..'9' || it == '-' })) return null
            return SwarmTag(id, worker, if (worker) name else "", if (worker) 0 else maxOf(board, 0))
        }

        /** 说明里的那一项 */
        internal fun fromJson(j: Any?): SwarmTag? {
            val d = jsonObject(j) ?: return null
            val id = d["id"] as? String ?: return null
            return when (d["role"] as? String) {
                "lead" -> of(id, false, board = jsonInt(d["board"]) ?: 0)
                "worker" -> of(id, true, d["name"] as? String ?: "")
                else -> null
            }
        }
    }
}

/**
 * 协作的队员这一轮怎么样了（说明里的 turn：`{"state":…,"at":Unix 时间,"limit":true,"code":退出码}`，limit、code 只在有的时候写）。
 * 状态认不出的不认（和辅助程序 local.rs 的 Turn::from_dict 一样）
 */
data class SwarmTurn(
    val state: State,
    /** 什么时候变成这样的（Unix 时间，秒）；不是数、不在 0～1e11 里的是 0 */
    val at: Double = 0.0,
    /** failed：是额度用完了（只认 true） */
    val limit: Boolean = false,
    /** ended：程序的退出码 */
    val code: Long? = null,
) {
    /** 刚起来（还没交过话）、在干活、做完了、在等用户（确认、回答）、出错停下了（额度用完、登录失效……）、程序已经退出了 */
    enum class State(val raw: String) {
        Starting("starting"),
        Working("working"),
        Done("done"),
        Ask("ask"),
        Failed("failed"),
        Ended("ended"),
        ;

        companion object {
            fun of(raw: String?): State? = entries.firstOrNull { it.raw == raw }
        }
    }

    companion object {
        /** 说明里的那一项 */
        internal fun fromJson(j: Any?): SwarmTurn? {
            val d = jsonObject(j) ?: return null
            val state = State.of(d["state"] as? String) ?: return null
            val at = jsonNumber(d["at"])?.takeIf { it.isFinite() && it > 0 && it < 1e11 } ?: 0.0
            return SwarmTurn(state, at, jsonBool(d["limit"]) == true, jsonInt(d["code"]))
        }
    }
}

/** 按 Unicode 的空白切开（Swift 的 split(whereSeparator: \.isWhitespace)：空的段不要） */
internal fun words(s: String): List<String> {
    val out = ArrayList<String>()
    val cur = StringBuilder()
    var i = 0
    while (i < s.length) {
        val cp = s.codePointAt(i)
        i += Character.charCount(cp)
        if (isWhite(cp)) {
            if (cur.isNotEmpty()) out.add(cur.toString())
            cur.setLength(0)
        } else {
            cur.appendCodePoint(cp)
        }
    }
    if (cur.isNotEmpty()) out.add(cur.toString())
    return out
}
