// 会话共享（Share.swift；server/README.md「会话共享」「启动器」），两头都在这里：
// 一、别人只把一个会话共享给这台手机：打开 cca-remote://share 的链接（PairInvite.share）来的，只能看，只有那一个会话，到点就没有了。记在配对表里
//    （Peer.share），却不算配对的电脑：RemoteClient.peers 里没有它，在 shares 里；没有账号的状态、启动器、推送
// 二、把配对的电脑上的一个会话共享给别人：经远程管理请那台电脑做（ManageOp 的 ShareList、Share、ShareLink、Unshare，要那台电脑让这台手机管理、
//    会话的说明里有 share），回话是 ShareReply。和辅助程序的 ops.rs（share_reply、share_done）、share.rs（Given::row、phone_doc）是一对
package com.cca.remote.kit

/** 配对表里的这一项不是配对，是别人只共享给这台手机的一个会话 */
data class PeerShare(
    /** 哪个会话（32 个小写的十六进制字符） */
    val sid: String,
    /** 到什么时候（Unix 时间，秒，照这台手机的钟） */
    val until: Double,
) {
    /** 存进配对表的那一份（和 Swift 的 Codable 一样的键） */
    fun toJson(): Map<String, Any?> = mapOf("sid" to sid, "until" to until)

    companion object {
        /** 链接最多能给多久（辅助程序 share.rs 的 LINK_MAX：1 天）：对方说得更久的照它 */
        const val ttlMax = 86400.0

        fun fromJson(x: Any?): PeerShare? {
            val j = jsonObject(x) ?: return null
            return PeerShare(j["sid"] as? String ?: return null, jsonNumber(j["until"]) ?: return null)
        }
    }
}

/**
 * 共享多久（cca remote share --for 的值，挑几个常用的，和 Mac App 的 RemoteShareLife 一样；最长多久由电脑守着：链接 1 天，Team 里的设备 7 天）
 */
enum class ShareLife(val raw: String) {
    /** 到会话结束（只给 Team 里的设备） */
    End("end"),
    HalfHour("30m"),
    Hour("1h"),
    Workday("8h"),
    Day("1d"),
    Week("7d"),
    ;

    companion object {
        /** 给 Team 里的设备能选的、给 Team 外面的链接能选的 */
        val team = listOf(End, Hour, Workday, Day, Week)
        val link = listOf(HalfHour, Hour, Workday, Day)

        fun of(raw: String?): ShareLife? = entries.firstOrNull { it.raw == raw }
    }
}

/** 一个会话现在共享给了谁的一项：Team 里的一台设备，或者一个给 Team 外面的链接 */
class SessionShare(
    /** 共享的编号（32 个小写的十六进制字符）：停止共享用它 */
    val id: String,
    /** 经链接给 Team 外面的（不是就是 Team 里的设备） */
    val outside: Boolean,
    /** 给人看的名字：Team 里那台设备的；链接的是打开它的那台设备自己说的，还没人打开时是空的 */
    val name: String,
    control: Boolean = false,
    waiting: Boolean = false,
    /** 到什么时候：链接还没人打开时是它什么时候作废；到会话结束的是 null */
    val until: Double? = null,
    /** 正接着这个会话 */
    val watching: Boolean = false,
    member: String? = null,
) {
    /** 能操作（不是就是只能看；给 Team 外面的总是只能看） */
    val control: Boolean = control && !outside

    /** 链接还没人打开 */
    val waiting: Boolean = waiting && outside

    /** Team 里那台设备的编号（ShareMember.id）；链接的是 null */
    val member: String? = if (outside) null else member

    override fun equals(other: Any?): Boolean =
        other is SessionShare && id == other.id && outside == other.outside && name == other.name && control == other.control &&
            waiting == other.waiting && until == other.until && watching == other.watching && member == other.member

    override fun hashCode(): Int = listOf(id, name, control, waiting, until, watching).hashCode()

    override fun toString(): String =
        "SessionShare(id=$id, outside=$outside, name=$name, control=$control, waiting=$waiting, until=$until, watching=$watching, member=$member)"

    companion object {
        /** 设备的名字最多显示几个字（服务器记的最长 64） */
        const val nameMax = 64

        /** 电脑说的那一项；没有编号的不要。不是 team 的（认不出来的也算）都当外面的：只能看 */
        fun fromJson(x: Any?): SessionShare? {
            val d = jsonObject(x) ?: return null
            val id = (d["id"] as? String)?.takeIf { lowerHex(it, 32) } ?: return null
            return SessionShare(
                id = id,
                outside = d["kind"] as? String != "team",
                name = clean(d["name"], nameMax),
                control = d["access"] as? String == "control",
                waiting = d["state"] as? String == "waiting",
                until = epochOf(d["until_epoch"]),
                watching = jsonBool(d["watching"]) == true,
                member = (d["member"] as? String)?.takeIf { lowerHex(it, 16) },
            )
        }

        internal fun list(x: Any?): List<SessionShare>? = jsonArray(x)?.mapNotNull { fromJson(it) }
    }
}

/** Team 里能共享给的一台设备（没有那台电脑自己） */
data class ShareMember(
    /** 设备的编号（16 个小写的十六进制字符） */
    val id: String,
    val name: String,
    /** 多少秒以前连过 Team 的服务器；还没来过是 null */
    val seenAge: Double? = null,
) {
    companion object {
        internal fun fromJson(x: Any?): ShareMember? {
            val d = jsonObject(x) ?: return null
            val id = (d["id"] as? String)?.takeIf { lowerHex(it, 16) } ?: return null
            return ShareMember(id, clean(d["name"], SessionShare.nameMax).ifEmpty { id }, finiteNumber(d["seen_age"])?.let { maxOf(it, 0.0) })
        }
    }
}

/** 一个会话的共享（share_list 的回话） */
class SessionSharing(
    /** 会话走哪个 Team 的服务器（给人看的名字） */
    val team: String?,
    /** 能共享给 Team 里的哪几台（最近来过的在前）；电脑没问到服务器是 null，原因在 error 里 */
    val members: List<ShareMember>?,
    more: Long = 0,
    val shares: List<SessionShare>,
    val error: String? = null,
) {
    /** 还有几台没列出来（设备太多：在电脑上共享给它们） */
    val more: Long = maxOf(more, 0)

    override fun equals(other: Any?): Boolean =
        other is SessionSharing && team == other.team && members == other.members && more == other.more && shares == other.shares && error == other.error

    override fun hashCode(): Int = listOf(team, members, more, shares, error).hashCode()

    override fun toString(): String = "SessionSharing(team=$team, members=$members, more=$more, shares=$shares, error=$error)"

    companion object {
        internal fun fromJson(x: Any?): SessionSharing? {
            val d = jsonObject(x) ?: return null
            val shares = SessionShare.list(d["shares"]) ?: return null
            val word = { k: String, max: Int -> clean(d[k], max).takeIf { it.isNotEmpty() } }
            return SessionSharing(
                team = word("team", 64),
                members = jsonArray(d["members"])?.mapNotNull { ShareMember.fromJson(it) },
                more = jsonInt(d["more"]) ?: 0,
                shares = shares,
                error = word("error", 200),
            )
        }
    }
}

/** 开好的一个链接：给 Team 外面的人，只能一台设备打开一次。只在内存里，只给人复制、画成二维码 */
data class SharedLink(
    /** 共享的编号（SessionShare.id）：有人打开以后那一项不再是 waiting */
    val id: String,
    val url: String,
    /** 这时候以前没人打开就作废 */
    val until: Double?,
) {
    companion object {
        /** 电脑回的那几样；不是共享链接的（样子不对、解不开）不要 */
        internal fun fromJson(d: Map<String, Any?>): SharedLink? {
            val id = (d["id"] as? String)?.takeIf { lowerHex(it, 32) } ?: return null
            val url = (d["link"] as? String)?.takeIf { PairInvite.parse(it)?.share == true } ?: return null
            return SharedLink(id, url, epochOf(d["until"]))
        }
    }
}

/** 共享的几样的回话（RemoteClient.sharing） */
sealed class ShareReply {
    /** 共享给了谁、能共享给谁（ShareList） */
    data class Listed(val sharing: SessionSharing) : ShareReply()

    /** 做完了：电脑上的 cca 说的那句、现在共享给了谁（会话已经不在了是 null）、开好的链接（只有 ShareLink 有） */
    data class Done(val text: String, val shares: List<SessionShare>?, val link: SharedLink?) : ShareReply()

    /** 那台电脑开始做了，一时没做完：过一会儿再看共享给了谁 */
    data object Pending : ShareReply()

    /** 要先同意（remote_share：让对方操作、给 Team 外面的链接）：那台电脑上的 cca 问的几句，同意了带着 granted 再请一次 */
    data class Consent(val title: String, val question: String, val detail: String) : ShareReply()

    /** 那台电脑说不做：原因码（no_session、no_share、denied、rate、running、bad、failed……）、那台电脑写的原因 */
    data class Refused(val code: String, val text: String) : ShareReply()

    /** 没等到回话（同 ManageResult.Failed） */
    data class Failed(val failure: RemoteFailure) : ShareReply()

    companion object {
        /**
         * MANAGED 帧的内容：share_list 的 {"v":1,"ok":true,"share":{…}}，别的 {"v":1,"ok":true,"text":…,"shares":[…]}（share_link 另有 link、id、
         * until），没做的和 ManageResult.parse 一样；样子不对是 null
         */
        fun parse(payload: ByteArray): ShareReply? {
            val j = parsed(payload) ?: return null
            return when (val r = ManageResult.parse(payload) ?: return null) {
                is ManageResult.Done -> when {
                    j.containsKey("share") -> SessionSharing.fromJson(j["share"])?.let { Listed(it) }
                    j.containsKey("link") -> SharedLink.fromJson(j)?.let { Done(r.text, SessionShare.list(j["shares"]), it) }
                    else -> Done(r.text, SessionShare.list(j["shares"]), null)
                }
                ManageResult.Pending -> Pending
                is ManageResult.Consent ->
                    if (r.item == "remote_share") Consent(r.title, r.question, r.detail) else Refused("host_consent", "")
                is ManageResult.Refused -> Refused(r.code, r.text)
                is ManageResult.Failed -> Failed(r.failure)
            }
        }
    }
}

/** 一个 Unix 时间（秒）：不是数、不在 0～1e11 里的是 null */
internal fun epochOf(x: Any?): Double? = finiteNumber(x)?.takeIf { it > 0 && it < 1e11 }
