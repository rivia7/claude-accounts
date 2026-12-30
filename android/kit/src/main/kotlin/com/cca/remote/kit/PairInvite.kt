// Mac 上「和手机配对…」那个二维码里的链接（PairInvite.swift；cca remote pair --web 给的）：
// cca-remote://pair?v=1&u=服务器的地址&p=证书公钥的指纹（0～4 个）&c=配对码&n=机器名[&t=Team 的名字][&a=入口]
// 格式见 docs/dev/ios.md「二维码里的链接」，出它的是 cli/src/cmd/remote/pair.rs 的 app_link。
// 共享一个会话的链接（「共享…」→「Team 外面的人」，cca remote share --link 给的）只有开头不一样：cca-remote://share?…（Share.kt）
package com.cca.remote.kit

import java.io.ByteArrayOutputStream
import java.net.URI
import java.net.URISyntaxException

/**
 * 一台中转服务器：地址（https://主机[:端口]，结尾不带 /）和它的证书公钥的指纹（curl 的 --pinnedpubkey 那种写法，sha256//base64）。
 * 没有指纹时照系统的证书机构验
 */
class ServerRef private constructor(val url: String, val pins: List<String>) {
    /** 主机名（IPv6 不带方括号） */
    val host: String get() = uri(url)?.let { hostOf(it) } ?: ""

    fun toJson(): Map<String, Any?> = mapOf("url" to url, "pins" to pins)

    override fun equals(other: Any?): Boolean = other is ServerRef && url == other.url && pins == other.pins

    override fun hashCode(): Int = url.hashCode() * 31 + pins.hashCode()

    override fun toString(): String = "ServerRef($url, $pins)"

    companion object {
        fun of(url: String, pins: List<String>): ServerRef? {
            val u = uri(url) ?: return null
            val path = u.rawPath ?: ""
            if (u.scheme != "https" || hostOf(u).isNullOrEmpty() || u.rawUserInfo != null || !(path.isEmpty() || path == "/") ||
                u.rawQuery != null || u.rawFragment != null || pins.size > 4 || !pins.all(::pinOK)
            ) {
                return null
            }
            return ServerRef(if (url.endsWith("/")) url.dropLast(1) else url, pins)
        }

        /** 存在配对表里的那一份（toJson）读回来 */
        fun fromJson(x: Any?): ServerRef? {
            val j = jsonObject(x) ?: return null
            return of(j["url"] as? String ?: return null, jsonStrings(j["pins"]) ?: return null)
        }
    }
}

fun pinOK(p: String): Boolean {
    if (!p.startsWith("sha256//")) return false
    val b = p.substring(8)
    return b.length == 44 && unb64(b)?.size == 32
}

class PairInvite(
    val server: ServerRef,
    /** 10 个字节的配对码 */
    val code: ByteArray,
    /** 显示配对码的那台机器自己说的名字（只是给人看的） */
    val machine: String,
    /** 配对记在哪个 Team 的服务器上（Team 的名字，给人看的；维护者的服务器没有） */
    val team: String?,
    /**
     * 这台服务器的入口（Route.kt；https://主机:端口）：链接里的 a（主机:端口，逗号隔开的一项）。写法不对的、重复的不要，最多 8 个；
     * 没有指纹的服务器（照证书机构验的）没有入口。连不上服务器自己的地址时配对的请求就经它们走
     */
    val entries: List<String> = emptyList(),
    /** 是共享一个会话的链接（cca-remote://share），不是配对的：只能看那一个会话，那台电脑不算配对过 */
    val share: Boolean = false,
) {
    override fun equals(other: Any?): Boolean =
        other is PairInvite && server == other.server && code.contentEquals(other.code) && machine == other.machine && team == other.team &&
            entries == other.entries && share == other.share

    override fun hashCode(): Int = server.hashCode() * 31 + code.contentHashCode()

    companion object {
        /** 扫到的、粘贴的文字 → 配对的邀请；不是 cca 的链接、样子不对是 null */
        fun parse(text: String): PairInvite? {
            val s = trimNL(text)
            if (scalarCount(s) > 2048) return null
            val c = uri(s) ?: return null
            val kind = hostOf(c)
            if (c.scheme != "cca-remote" || (kind != "pair" && kind != "share") || !(c.rawPath ?: "").isEmpty()) return null
            val query = c.rawQuery ?: return null
            val one = HashMap<String, String>()
            val pins = ArrayList<String>()
            for (item in query.split('&')) {
                val eq = item.indexOf('=')
                if (eq < 0) return null
                val name = item.substring(0, eq)
                val v = percentDecode(item.substring(eq + 1)) ?: return null
                if (name == "p") {
                    pins.add(v)
                } else if (!one.containsKey(name)) {
                    one[name] = v
                } else {
                    return null // 同一项写了两次：不猜是哪一个
                }
            }
            if (one["v"] != "1") return null
            val server = ServerRef.of(one["u"] ?: return null, pins) ?: return null
            val code = codeBytes(one["c"] ?: return null) ?: return null
            val entries = if (server.pins.isEmpty()) emptyList() else Routes.entryURLs((one["a"] ?: "").split(','), server.url)
            val team = one["t"]?.let { clean(it, 64) }?.takeIf { it.isNotEmpty() }
            return PairInvite(server, code, clean(one["n"], 48), team, entries, share = kind == "share")
        }
    }
}

/** 网址（Swift 的 URLComponents(string:)）；不是是 null */
internal fun uri(s: String): URI? =
    try {
        URI(s)
    } catch (e: URISyntaxException) {
        null
    }

/** 网址里的主机名：IPv6 去掉方括号；Java 认不出的主机名（像带下划线的）从 authority 里拿 */
internal fun hostOf(u: URI): String? {
    val h = u.host ?: u.rawAuthority?.substringAfterLast('@')?.let { a ->
        if (a.startsWith("[")) a.substringBefore(']') + "]" else a.substringBefore(':')
    }
    return h?.removePrefix("[")?.removeSuffix("]")
}

/** %XX 换回字节、整个当 UTF-8 读（Swift 的 removingPercentEncoding：% 后面不是两个十六进制字符、不是 UTF-8 的是 null；+ 不当空格） */
internal fun percentDecode(s: String): String? {
    val out = ByteArrayOutputStream()
    var i = 0
    while (i < s.length) {
        val c = s[i]
        if (c == '%') {
            if (i + 2 >= s.length) return null
            val hi = hexValue(s[i + 1])
            val lo = hexValue(s[i + 2])
            if (hi < 0 || lo < 0) return null
            out.write(hi * 16 + lo)
            i += 3
        } else {
            val cp = s.codePointAt(i)
            val b = utf8(String(Character.toChars(cp)))
            out.write(b, 0, b.size)
            i += Character.charCount(cp)
        }
    }
    val bytes = out.toByteArray()
    val text = String(bytes, Charsets.UTF_8)
    return if (utf8(text).contentEquals(bytes)) text else null
}
