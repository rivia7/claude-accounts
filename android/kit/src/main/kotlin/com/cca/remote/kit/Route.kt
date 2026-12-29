// 服务器有几个地址时走哪一个（Route.swift）：服务器自己的那一个，加上入口——别的机器上只转连接的小程序（cca-core team-entry），这台手机连不上
// 服务器、连得上入口时经它走（docs/dev/team.md「入口」）。证书还是服务器的那一张（入口只转字节、看不到内容），所以钉住的指纹不变；
// 没有指纹的服务器（照证书机构验的）没有入口。先后和记性照 cca 的那一份（cli/src/cmd/team/route.rs：一样的规矩、一样的数）：
//
// - 服务器自己的地址排在最前面，然后是上次通的那一个，然后是别的
// - 试过连不上的歇一阵（30 分钟起、每次加倍、最多一天），歇着的排到最后。只是排到最后：一个都不通时照样全试一遍，记错了也不会再也不试
// - 接口（HTTPS 的请求）和数据端口（远程会话的连接、直推）各记各的：防火墙可能只拦其中一个
//
// 入口是哪几个：配对时二维码里带着（PairInvite.entries），以后照电脑放上来的 Team 状态里的那一份换（HostTeam.entries）。
// 记在 RemoteStore 里（键是 "net " 加服务器的地址），只在变了的时候写
package com.cca.remote.kit

/** 各记各的两条路 */
enum class RouteLane {
    /** 接口：HTTPS 的请求（Requester.post） */
    Api,

    /** 数据端口：远程会话的连接（Link）、直推（Listener） */
    Relay,
}

/** 一条路记着的：上次通的地址、什么时候换成它的、歇着的地址（连着几次没通、最近一次是什么时候）。时间是秒（1970 年起） */
data class RouteRec(val url: String = "", val at: Long = 0L, val down: Map<String, Down> = emptyMap()) {
    data class Down(val n: Long, val at: Long)

    fun toJson(): Map<String, Any?> = mapOf("url" to url, "at" to at, "down" to down.mapValues { mapOf("n" to it.value.n, "at" to it.value.at) })

    /** 这个地址还歇着：记着没通，还没到再试的时候（钟被往回拨了的不算歇着） */
    fun resting(url: String, now: Long): Boolean {
        val d = down[url] ?: return false
        return (now - d.at) in 0L until Routes.rest(d.n)
    }

    companion object {
        /** 存着的那一份读回来：不是对象的、少了的当没记过 */
        fun fromJson(x: Any?): RouteRec {
            val j = jsonObject(x) ?: return RouteRec()
            val down = LinkedHashMap<String, Down>()
            for ((u, d) in jsonObject(j["down"]) ?: emptyMap()) {
                val o = jsonObject(d) ?: continue
                val n = roundedInt(o["n"])?.takeIf { it > 0 } ?: continue
                val at = roundedInt(o["at"]) ?: continue
                down[u] = Down(n, at)
            }
            return RouteRec(j["url"] as? String ?: "", roundedInt(j["at"]) ?: 0L, down)
        }
    }
}

object Routes {
    /** 入口最多这么多个（cca 的 ALT_MAX、服务器的 MAX_TEAM_ENTRIES 也是它） */
    const val altMax = 8

    /** 连不上的地址第一次歇多久（秒），以后每次加倍，最多 restMax */
    const val restFirst = 1800L
    const val restMax = 86400L

    /** 入口的地址（主机:端口）最多这么长 */
    const val entryMax = 80

    /** 连着 n 次没通以后歇多久 */
    fun rest(n: Long): Long = minOf(restFirst shl minOf(maxOf(n - 1, 0L), 16L).toInt(), restMax)

    /** 先后：没歇着的在前（服务器自己的、上次通的、别的），歇着的在后（都歇着时上次通的先）。urls 的第一个是服务器自己的地址 */
    fun order(urls: List<String>, rec: RouteRec, now: Long): List<String> {
        val natural = ArrayList<String>()
        val last = urls.firstOrNull { it == rec.url }
        for (u in listOfNotNull(urls.firstOrNull(), last) + urls) {
            if (u !in natural) natural.add(u)
        }
        val out = natural.filterTo(ArrayList<String>()) { !rec.resting(it, now) }
        val later = natural.filterTo(ArrayList<String>()) { rec.resting(it, now) }
        // 都歇着（断网了一阵）：上次通的那个先
        if (out.isEmpty() && last != null && later.remove(last)) later.add(0, last)
        out.addAll(later)
        return out
    }

    /** 试完一轮以后记着的该是什么样（good：通了的那个；failed：这一轮连不上的）。没变是 null */
    fun settled(urls: List<String>, rec: RouteRec, good: String?, failed: List<String>, now: Long): RouteRec? {
        val down = LinkedHashMap<String, RouteRec.Down>()
        for ((u, d) in rec.down) {
            if (u in urls) down[u] = d
        }
        for (u in failed) {
            if (u !in urls) continue
            val d = down[u]
            if (d == null) {
                down[u] = RouteRec.Down(1L, now)
            } else if ((now - d.at) !in 0L until rest(d.n)) {
                // 还歇着时又试了一次（别的都不通，轮到它）的不重复记，不然断网时每个请求都要写一次
                down[u] = RouteRec.Down(minOf(d.n, Long.MAX_VALUE - 1) + 1, now)
            }
        }
        var url = rec.url
        var at = rec.at
        if (good != null && good in urls) {
            down.remove(good)
            // 还没记过的当作一直走服务器自己的地址：它通了不用写
            val current = if (url.isEmpty()) urls.firstOrNull() ?: "" else url
            if (current != good) {
                url = good
                at = now
            }
        }
        val new = RouteRec(url, at, down)
        return if (new == rec) null else new
    }

    /**
     * 主机:端口（二维码里的 a、电脑放上来的 Team 状态里的 entries 的写法；IPv6 带方括号）拆开。主机是 IPv4、方括号里的 IPv6、
     * 域名（字母、数字、点、连字符，头尾是字母数字），端口 1～65535——和 cca 认的一样（presence.rs 的 PRESENCE_URL_RE）；不对是 null
     */
    fun entryParts(text: String): Pair<String, Int>? {
        if (text.isEmpty() || utf8(text).size > entryMax) return null
        val colon = text.lastIndexOf(':')
        if (colon < 0) return null
        val digits = text.substring(colon + 1)
        if (digits.length !in 1..5 || !digits.all { it in '0'..'9' }) return null
        val port = digits.toInt()
        if (port !in 1..65535) return null
        val h = text.substring(0, colon)
        if (h.startsWith("[")) {
            if (!h.endsWith("]") || h.length < 2) return null
            val inner = h.substring(1, h.length - 1)
            if (inner.length !in 2..39 || !inner.all { it in '0'..'9' || it in 'A'..'F' || it in 'a'..'f' || it == ':' }) return null
            return inner to port
        }
        if (h.isEmpty() || h.length > 253 || !alnum(h.first()) || !alnum(h.last()) || !h.all { alnum(it) || it == '.' || it == '-' }) return null
        return h to port
    }

    private fun alnum(c: Char): Boolean = c in '0'..'9' || c in 'A'..'Z' || c in 'a'..'z'

    /** 主机:端口 → https://主机:端口（记先后、发请求用的写法；端口前面多写的 0 去掉）；不对是 null */
    fun entryURL(text: String): String? {
        val (host, port) = entryParts(text) ?: return null
        return "https://" + (if (host.contains(':')) "[" + host + "]" else host) + ":" + port
    }

    /** https://主机:端口 → 主机（IPv6 不带方括号）和端口；没写端口的、不对的是 null */
    fun hostPort(url: String): Pair<String, Int>? {
        if (!url.startsWith("https://")) return null
        return entryParts(url.substring(8).removeSuffix("/"))
    }

    /** https://主机:端口 → 主机:端口（给人看的） */
    fun entryText(url: String): String = url.removePrefix("https://").removeSuffix("/")

    /** 一串 主机:端口 → 入口的地址：写法不对的、重复的、和服务器自己的地址一样的不要，最多 altMax 个 */
    fun entryURLs(texts: List<String>, primary: String): List<String> {
        val out = ArrayList<String>()
        for (t in texts) {
            val u = entryURL(t) ?: continue
            if (u != primary && u !in out && out.size < altMax) out.add(u)
        }
        return out
    }
}

/** 一台服务器的入口和两条路记着的：存在 RemoteStore 里的那一份（{"v": 1, "alt": [地址…], "api": 记录, "relay": 记录}） */
data class ServerNet(
    /** 入口的地址（https://主机:端口，最多 Routes.altMax 个） */
    val alt: List<String> = emptyList(),
    val api: RouteRec = RouteRec(),
    val relay: RouteRec = RouteRec(),
) {
    val data: ByteArray get() = Json.bytes(mapOf("v" to 1, "alt" to alt, "api" to api.toJson(), "relay" to relay.toJson()))

    operator fun get(lane: RouteLane): RouteRec = if (lane == RouteLane.Api) api else relay

    /** 换掉一条路记着的那一份 */
    fun with(lane: RouteLane, rec: RouteRec): ServerNet = if (lane == RouteLane.Api) copy(api = rec) else copy(relay = rec)

    /** 什么都没记（不用存） */
    val isEmpty: Boolean get() = this == ServerNet()

    companion object {
        /** 存着的读回来：没有的、坏了的当没记过 */
        fun of(data: ByteArray?): ServerNet {
            val j = data?.let { jsonObject(Json.parse(it)) } ?: return ServerNet()
            if (roundedInt(j["v"]) != 1L) return ServerNet()
            val alt = ArrayList<String>()
            for (u in jsonArray(j["alt"]) ?: emptyList()) {
                if (u is String && Routes.hostPort(u) != null && u !in alt && alt.size < Routes.altMax) alt.add(u)
            }
            return ServerNet(alt, RouteRec.fromJson(j["api"]), RouteRec.fromJson(j["relay"]))
        }
    }
}

/** 这台手机到一台服务器现在怎么走（设置页里说经哪个入口；测试也看它） */
data class ServerPaths(
    /** 这台服务器的入口（主机:端口；没有是空的） */
    val entries: List<String> = emptyList(),
    /** 请求现在经哪个入口发（主机:端口）；直接连服务器自己的地址、还没记过是 null */
    val api: String? = null,
    /** 远程会话的连接现在经哪个入口；同上 */
    val relay: String? = null,
)
