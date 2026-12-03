// 会话推来的通知（Note.swift；NOTIFY 帧）：和辅助程序的 cli/src/cmd/remote/local.rs（Note、NoteBudget）同样的规矩
package com.cca.remote.kit

/**
 * 会话推来的一条通知：会话里的钩子（cca remote notify、cca 自己带的「做完了 / 在等你」）经宿主发给接着的每一处。标题、副标题、
 * 正文都是别的机器写的字：parse 去掉控制字符、限长度（长度和辅助程序的 Note::parse 一样）；显示之前 App 再清理一遍
 */
data class Note(
    val title: String,
    val subtitle: String = "",
    val body: String,
    /**
     * 宿主推出去时给它的编号（16 个小写的十六进制字符）：同一条经推送（Push.kt）、经接着的会话各收到一份时照它认出来，
     * 只弹一次。旧版的宿主推来的没有（空的）
     */
    val id: String = "",
) {
    companion object {
        /** local.rs 的 TITLE_MAX、BODY_MAX（按码位数）、ID_LEN */
        const val titleMax = 64
        const val bodyMax = 240
        const val idLen = 16

        /** 帧里的 JSON（{"title", "subtitle", "body", "id"}）→ 通知；不是 JSON 对象、什么字都没有的不算。编号不是那个样子的当没有 */
        fun parse(payload: ByteArray): Note? {
            val d = jsonObject(Json.parse(payload)) ?: return null
            val id = (d["id"] as? String)?.takeIf { idOK(it) } ?: ""
            val n = Note(clean(d["title"], titleMax), clean(d["subtitle"], titleMax), clean(d["body"], bodyMax), id)
            return if (n.title.isEmpty() && n.body.isEmpty()) null else n
        }

        /** 编号的样子（local.rs 的 Note::id_ok）：16 个小写的十六进制字符 */
        fun idOK(s: String): Boolean = lowerHex(s, idLen)
    }
}

/**
 * 通知的限流（辅助程序的 NoteBudget，数也一样：host.rs 的 NOTE_BURST、NOTE_GAP）：攒得下 5 条、每 3 秒回一条。
 * 会话里的程序、别的机器一个劲地发，也只弹这么多
 */
class NoteBudget(now: Double = monotonic()) {
    private var left = burst
    private var at = now

    fun take(now: Double = monotonic()): Boolean {
        left = minOf(left + (now - at) / gap, burst)
        at = now
        if (left < 1) return false
        left -= 1
        return true
    }

    companion object {
        const val burst = 5.0
        const val gap = 3.0
    }
}
