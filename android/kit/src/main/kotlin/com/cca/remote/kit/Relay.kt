// 代理中转（Relay.swift；docs/dev/relay.md）：从那台电脑上直接连不上的节点，先连到一个中转，再从中转连到节点。有哪些中转是 Team 的管理员定的，
// 用哪个、走 Cloudflare 的连哪些优选 IP 是每台电脑自己的：账号的状态里带着（宿主的 relay，status.rs 的 relay_of），远程管理能换、能测速
// （Manage.kt 的 Relay…）。只有这个配对所在的 Team 的
package com.cca.remote.kit

/** 那台电脑上一边的代理中转 */
data class HostRelay(
    val place: Place,
    /** 有哪些中转（照 Team 定的先后） */
    val hops: List<Hop>,
    /** 用的是哪个：一个中转的 id，或者 direct */
    val use: String,
    /** 要经它连的节点：前几个的名字、一共几个 */
    val nodes: List<String> = emptyList(),
    val count: Int = 0,
    /** 改过的还没同步到路由器上：要在那台电脑上同步（会重载路由器上的 Clash）以后才生效 */
    val waiting: Boolean = false,
    /**
     * 在几个 Team 里都要经中转连、现在经别的 Team 的中转连的节点（一个节点只能经一个 Team 的）：前几个的名字、一共几个。远程管理能改成优先用
     * 这个配对的 Team 的（ManageOp.RelayPrefer）
     */
    val away: List<String> = emptyList(),
    val awayCount: Int = 0,
    /** 经哪个 Team 的；经几个的、那台电脑没让这台手机远程管理的不说（null） */
    val awayBy: String? = null,
) {
    /** 哪一边：路由器上的账号、走内置代理的账号，各用各的 */
    enum class Place(val raw: String) {
        Router("router"),
        Local("local"),
        ;

        companion object {
            fun of(raw: String?): Place? = entries.firstOrNull { it.raw == raw }
        }
    }

    /** 一个中转 */
    data class Hop(
        /** 代号（6 个小写十六进制字符）：远程管理用它说是哪个（名字里什么字都可能有） */
        val id: String,
        val name: String,
        /** 走 Cloudflare 的：能测速、能填优选 IP */
        val cf: Boolean = false,
        /** 有几个优选 IP（地址不给手机）；0 是没有，连的是它自己的域名 */
        val ips: Int = 0,
        /** 优选 IP 什么时候定的（没定过是 null）、是不是测速挑的（不是的话是自己填的） */
        val at: Double? = null,
        val tested: Boolean = false,
    ) {
        companion object {
            fun fromJson(x: Any?): Hop? {
                val j = jsonObject(x) ?: return null
                val id = j["id"] as? String ?: return null
                if (!idOK(id)) return null
                val cf = jsonBool(j["cf"]) ?: false
                val name = clean(j["name"], 64)
                return Hop(
                    id, name.ifEmpty { id }, cf, if (cf) (jsonInt(j["ips"]) ?: 0L).coerceIn(0L, 99L).toInt() else 0,
                    if (cf) finiteNumber(j["at"]) else null, cf && jsonBool(j["test"]) == true,
                )
            }
        }
    }

    val id: String get() = place.raw

    /** 用着的那个中转；网络直连是 null */
    val current: Hop? get() = hops.firstOrNull { it.id == use }

    /** 要经中转的节点现在都经别的 Team 的：换这个 Team 的中转不起作用，先要改成优先用它的 */
    val allAway: Boolean get() = count == 0 && awayCount > 0

    companion object {
        /** 网络直连（不经中转）：use、ManageOp.RelayUse 里的 */
        const val direct = "direct"

        /** 最多认几个中转（辅助程序 core/relay.rs 的 RELAY_MAX）、几个优选 IP（IPS_MAX） */
        const val hopsMax = 16
        const val ipsMax = 10

        /** 认不出是哪一边的、一个中转都没有的不要；用的那个不在里面时当网络直连 */
        fun fromJson(x: Any?): HostRelay? {
            val j = jsonObject(x) ?: return null
            val w = Place.of(j["w"] as? String) ?: return null
            val seen = HashSet<String>()
            val hops = (jsonArray(j["relays"]) ?: emptyList()).take(hopsMax).mapNotNull { Hop.fromJson(it) }.filter { seen.add(it.id) }
            if (hops.isEmpty()) return null
            val (nodes, count) = names(j["nodes"], j["count"])
            val (away, awayCount) = names(j["away"], j["away_count"])
            val by = clean(j["away_by"], 64)
            val use = j["use"] as? String ?: ""
            return HostRelay(
                w, hops, if (use in seen) use else direct, nodes, count, jsonBool(j["wait"]) ?: false,
                away, awayCount, if (awayCount > 0 && by.isNotEmpty()) by else null,
            )
        }

        /** 前几个节点的名字、一共几个（不比名字少） */
        private fun names(x: Any?, n: Any?): Pair<List<String>, Int> {
            val names = (jsonArray(x) ?: emptyList()).take(8).map { clean(it, 64) }.filter { it.isNotEmpty() }
            return names to maxOf((jsonInt(n) ?: 0L).coerceIn(0L, 1_000_000L).toInt(), names.size)
        }

        /** 账号的状态里的 relay：一边一项，重复的不要；没有（Team 没定中转、旧版的宿主不给）是空的 */
        fun list(x: Any?): List<HostRelay> {
            val seen = HashSet<String>()
            return (jsonArray(x) ?: emptyList()).take(4).mapNotNull { fromJson(it) }.filter { seen.add(it.id) }
        }

        /** 中转的代号能不能发：6 个小写十六进制字符 */
        fun idOK(s: String): Boolean = lowerHex(s, 6)

        /** 手机上填的优选 IP（空白、逗号、顿号、分号隔开，重复的只留一个）；一个不像 IP 地址、超过 10 个时是 null。空的是没填 */
        fun ips(text: String): List<String>? {
            val out = ArrayList<String>()
            val cur = StringBuilder()
            fun take(): Boolean {
                val p = cur.toString()
                cur.setLength(0)
                if (p.isEmpty() || p in out) return true
                if (!ipOK(p)) return false
                out.add(p)
                return true
            }
            for (cp in scalars(text)) {
                if (isWhite(cp) || cp in seps) {
                    if (!take()) return null
                } else {
                    cur.appendCodePoint(cp)
                }
            }
            if (!take()) return null
            return if (out.size <= ipsMax) out else null
        }

        private val seps = setOf(','.code, '，'.code, '、'.code, ';'.code, '；'.code)

        /** 能不能当优选 IP：IPv4、IPv6 地址，不是组播、不是 0.0.0.0（同辅助程序 core/relay.rs 的 ip_ok；那台电脑上的 cca 还会再查一遍） */
        fun ipOK(s: String): Boolean {
            if (!s.contains(':')) {
                val v4 = s.split('.')
                fun ok(p: String) = p.length in 1..3 && p.all { it in '0'..'9' } && (p.length == 1 || p[0] != '0') && p.toInt() <= 255
                return v4.size == 4 && v4.all { ok(it) } && s != "0.0.0.0" && v4[0].toInt() !in 224..239
            }
            // IPv6：几组 1～4 位十六进制，最多一个 ::
            val halves = s.split("::")
            val groups = halves.flatMap { if (it.isEmpty()) emptyList() else it.split(':') }
            val sized = if (halves.size == 2) groups.size <= 7 else groups.size == 8
            if (halves.size > 2 || !sized || !groups.all { g -> g.length in 1..4 && g.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' } }) {
                return false
            }
            val multicast = groups.firstOrNull()?.let { it.length == 4 && it.lowercase().startsWith("ff") } ?: false
            return !multicast && groups.any { g -> g.any { it != '0' } }
        }
    }
}
