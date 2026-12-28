// 推送的通知（Push.swift）：手机锁着屏、App 没开着时，会话里说的一条通知（cca 自己带的钩子「做完了 / 在等你」、cca remote notify）
// 经 Team 的服务器送到这台手机上（iPhone 再经推送网关 cca-core team-push、Apple 的推送服务；Android 见 docs/dev/android.md 的 A2、A8）。
// 宿主把它封给这个配对（cli/src/cmd/remote/crypto.rs 的 note_seal，格式见 server/README.md「推送」），中间经手的都看不到里面；
// 解它的只要每个配对的通知密钥（P 派生的，解不了会话、做不了配对）。docs/dev/ios.md「推送」
package com.cca.remote.kit

import java.time.ZoneId

/** 一个配对的通知密钥：HMAC(P, "cca-remote/v1/note")，加密、认证的两把再从它派生（和 crypto.rs 的 note_keys 一样） */
class NoteKey(
    /** 配对编号 */
    val pid: String,
    /** 32 个字节 */
    val raw: ByteArray,
    /** 那台机器叫什么（配对表里的名字：通知的副标题写「来自「…」」） */
    val name: String,
) {
    override fun equals(other: Any?): Boolean = other is NoteKey && pid == other.pid && raw.contentEquals(other.raw) && name == other.name

    override fun hashCode(): Int = (pid.hashCode() * 31 + raw.contentHashCode()) * 31 + name.hashCode()

    /** 不写出密钥 */
    override fun toString(): String = "NoteKey(pid=$pid, raw=${raw.size} 个字节, name=$name)"

    companion object {
        /**
         * 从配对的密钥 P 派生（Swift 的 init(pid:p:name:)）：照名字传 p，NoteKey(pid = …, p = …, name = …)。
         * 按位置传三个参数用的是上面那个直接给 raw 的构造函数
         */
        operator fun invoke(pid: String, p: ByteArray, name: String): NoteKey =
            NoteKey(pid = pid, raw = hmac(p, utf8("cca-remote/v1/note")), name = name)
    }
}

/** 推来的一条通知：解开、清理过的（长度和 Note 一样） */
data class PushedNote(
    /** 哪个配对（解开它的那把通知密钥的） */
    val pid: String,
    /** 那台机器叫什么（那把通知密钥记着的名字，不是通知里写的） */
    val machine: String,
    /** 宿主给的编号：同一条经接着的会话也来了一份时照它认出来（Note.id） */
    val id: String,
    /** 说话的会话（和 relay_list 列出来的一样）：点通知接入它 */
    val sid: String,
    /** 宿主推出去的时间（秒；没写是 0） */
    val at: Double,
    val title: String,
    val subtitle: String,
    val body: String,
    /** 额度的通知（宿主的 status.rs 推的：额度用完了、恢复了）：这时没有会话，sid 是空的；会话里说的是 null */
    val usage: UsageNote?,
    /** 触发 SafeGuard 的通知（宿主的 status.rs 推的，Safeguard.kt）：同样没有会话，sid 是空的 */
    val safeguard: SafeguardNote? = null,
) {
    /** 说的是哪个账号（额度的、触发 SafeGuard 的）：点它打开那个账号；会话里说的是 null */
    val account: String? get() = usage?.account ?: safeguard?.account
}

/**
 * 推送的内容（`{"aps": …, "n": 封好的一份}`：iPhone 的通知扩展、App 拿到的 userInfo）：拿这台手机上的每把通知密钥试着解开（推送里不写
 * 配对编号：服务器、推送网关、Apple 都不知道是哪个配对）。都解不开（不是这台手机的配对、取消了的、被改过、样子不对）是 null
 */
fun openPushed(userInfo: Map<String, Any?>, keys: List<NoteKey>): PushedNote? {
    val blob = jsonObject(userInfo["n"]) ?: return null
    for (k in keys) {
        noteOpen(k, blob)?.let { return it }
    }
    return null
}

/**
 * 用一把通知密钥解：认证带着配对编号（别的配对的、别的密钥封的、会话的说明、账号的状态都解不开）；要有编号，会话里说的要有会话编号、
 * 标题和正文不能都是空的；额度的通知（`kind` 是 usage）要认得出是哪个账号的哪个窗口（字在这台手机上写，NoteCard）。别的 kind 不认。
 * 触发 SafeGuard 的没有 kind、另带 `safeguard`（没更新的 App 当成会话里说的，照宿主写的字显示）：它的会话编号是假的，不要
 */
fun noteOpen(key: NoteKey, blob: Any?): PushedNote? {
    if (key.raw.size != 32) return null
    val pt = unseal("cca-remote-note", SealKeys(Mac(key.raw)), listOf(key.pid), blob) ?: return null
    val j = parsed(pt) ?: return null
    if (jsonInt(j["v"]) != 1L) return null
    val id = j["id"] as? String ?: return null
    if (!Note.idOK(id)) return null
    val title = clean(j["title"], Note.titleMax)
    val body = clean(j["body"], Note.bodyMax)
    val subtitle = clean(j["subtitle"], Note.titleMax)
    val at = finiteNumber(j["at"]) ?: 0.0
    return when (j["kind"] as? String) {
        null -> {
            SafeguardNote.fromJson(j["safeguard"])?.let {
                return PushedNote(
                    pid = key.pid, machine = key.name, id = id, sid = "", at = at, title = title, subtitle = subtitle, body = body, usage = null, safeguard = it,
                )
            }
            val sid = j["sid"] as? String ?: return null
            if (sid.length != 32 || unhex(sid) == null || (title.isEmpty() && body.isEmpty())) return null
            PushedNote(pid = key.pid, machine = key.name, id = id, sid = sid, at = at, title = title, subtitle = subtitle, body = body, usage = null)
        }
        "usage" -> {
            val u = UsageNote.fromJson(j) ?: return null
            PushedNote(pid = key.pid, machine = key.name, id = id, sid = "", at = at, title = title, subtitle = subtitle, body = body, usage = u)
        }
        else -> null
    }
}

/**
 * 别的机器上的程序写的一行字显示之前：控制字符、看不见的排版字符去掉（行、段的分隔换成空格），去掉两头的空白，截短（按码位；
 * Swift 那份按字符：几个码位拼成的一个字正好在截断处时两份留下的不一样）
 */
fun plainLine(s: String, max: Int): String {
    val out = StringBuilder()
    var i = 0
    while (i < s.length) {
        val u = s.codePointAt(i)
        i += Character.charCount(u)
        when (Character.getType(u)) {
            Character.CONTROL.toInt(), Character.FORMAT.toInt(), Character.SURROGATE.toInt(),
            Character.PRIVATE_USE.toInt(), Character.UNASSIGNED.toInt() -> {} // 去掉
            Character.LINE_SEPARATOR.toInt(), Character.PARAGRAPH_SEPARATOR.toInt() -> out.append(' ')
            else -> out.appendCodePoint(u)
        }
    }
    return prefixScalars(trimSpaces(out.toString()), max)
}

/**
 * 弹出来的那一条通知上的字（App 的 Notifier、通知扩展用同一份，和 Mac App 的 RemoteNotifier 一样的规矩）：标题、副标题、正文是别的
 * 机器写的，过 `plainLine`、限长度；来自哪台机器写在副标题的开头（这台手机自己写的，对方在通知里改不了）；响哪一声（`NoteSound`）
 */
class NoteCard private constructor(
    val title: String,
    val subtitle: String,
    val body: String,
    val sound: NoteSound,
) {
    override fun equals(other: Any?): Boolean =
        other is NoteCard && title == other.title && subtitle == other.subtitle && body == other.body && sound == other.sound

    override fun hashCode(): Int = listOf(title, subtitle, body, sound).hashCode()

    override fun toString(): String = "NoteCard(title=$title, subtitle=$subtitle, body=$body, sound=$sound)"

    companion object {
        const val titleMax = 80
        const val bodyMax = 240

        /** 机器名：和配对表里的名字一样长（RemoteClient.peerName），Mac App 不另截 */
        const val machineMax = 48

        /**
         * machine：哪台机器（配对表里的名字、会话的说明里的机器名）；what：副标题里机器名后面的那一段（会话说的副标题，App 里没有时是
         * 会话的名字）；sound：没给时照标题挑（`NoteSound.fromTitle`）。标题、正文都是空的是 null
         */
        fun of(title: String, body: String, machine: String, what: String, sound: NoteSound? = null): NoteCard? {
            val t = plainLine(title, titleMax)
            val b = plainLine(body, bodyMax)
            if (t.isEmpty() && b.isEmpty()) return null
            val m = plainLine(machine, machineMax)
            val w = plainLine(what, titleMax)
            return NoteCard(
                title = if (t.isEmpty()) "远程会话" else t,
                subtitle = "来自「${if (m.isEmpty()) "另一台机器" else m}」" + (if (w.isEmpty()) "" else " · ${w}"),
                body = b,
                sound = sound ?: NoteSound.fromTitle(t),
            )
        }

        /**
         * 推来的那一条。额度的、触发 SafeGuard 的通知照它说的账号、窗口、时间在这里写字（时间照这台手机的时区，说法和 App 里一样：UsageText、
         * SafeguardText），不用宿主写的那几句
         */
        fun of(n: PushedNote, now: Double = System.currentTimeMillis() / 1000.0, zone: ZoneId = ZoneId.systemDefault()): NoteCard? {
            val u = n.usage
            if (u != null) {
                val (title, body) = UsageText.note(u, now, zone)
                return of(title, body, n.machine, UsageText.who(u), if (u.event == UsageNote.Event.Back) NoteSound.Done else NoteSound.Ask)
            }
            val g = n.safeguard
            if (g != null) {
                val (title, body) = SafeguardText.note(g, now, zone)
                return of(title, body, n.machine, SafeguardText.who(g), NoteSound.Ask)
            }
            return of(n.title, n.body, n.machine, n.subtitle)
        }
    }
}

/**
 * 通知响哪一声：App、通知扩展里带着的两个声音文件（ios/Sounds/，ios/tools/make-sounds 合成的；系统默认的那一声又短又轻，
 * 手机放在一边时常常听不见）。一轮做完了的（标题以「做完了」结尾：cca 自己带的钩子、Codex、Antigravity 都这么写）、额度恢复了的响
 * done，别的（在等你、要你确认、在问你、额度用完了、触发了 SafeGuard、会话里的程序自己写的）响 ask：和 Mac 上弹的（popup.rs 的 sound：做完了是 Glass，
 * 别的是 Ping）同一个分法
 */
enum class NoteSound(val raw: String) {
    Done("done"),
    Ask("ask"),
    ;

    /** 声音文件的名字（iPhone 的 UNNotificationSound(named:) 用它）。.caf 是 iPhone 上的文件名：Android App 照 raw 换成自己的声音 */
    val file: String get() = raw + ".caf"

    companion object {
        fun of(raw: String?): NoteSound? = entries.firstOrNull { it.raw == raw }

        /** 照标题挑（Swift 的 init(title:)）：以「做完了」结尾的是 done，别的是 ask */
        fun fromTitle(title: String): NoteSound = if (title.endsWith("做完了")) Done else Ask
    }
}

// NoteKeychain（iOS 的钥匙串、App 和通知扩展共用的分组）不搬：Android 没有通知扩展，直推收到的在 App 自己的进程里解开，
// 通知密钥照配对的密钥现算（RemoteClient.noteKeys）
