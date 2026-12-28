package com.cca.remote

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.net.Uri
import com.cca.remote.kit.NoteSound
import com.cca.remote.model.NoteShown
import com.cca.remote.model.NoteSink

/**
 * 会话里的通知弹到系统的通知栏（iPhone 交给 UNUserNotificationCenter 的那一半；字、限流、去重在 Notifier）。照响哪一声分两类
 * （通知渠道建好以后声音改不了：渠道的编号带着声音的指纹，换了声音编号跟着换），声音是 App 带着的那两个（res/raw，和 iPhone 的
 * ios/Sounds 同样的采样）。
 * 点了打开 App、回到那个会话的终端，额度的通知打开那个账号的那一页（MainActivity.noteTapped）。点了带着的暗号（secret）只有这个 App
 * 知道：MainActivity 对外开放（配对链接），别的 App 不能冒充通知叫它去接哪个会话
 */
class SystemNotes(private val ctx: Context, private val secret: () -> String) : NoteSink {
    private val nm = ctx.getSystemService(NotificationManager::class.java)

    /** 没有编号的通知（旧版的宿主、会话里的程序自己写的）各占一个号，轮着用 */
    private var untagged = 0

    override fun show(n: NoteShown) {
        val tap = Intent(ctx, MainActivity::class.java)
            .setAction(ACTION)
            // 一个会话（账号）一个：系统照 action、data 认 PendingIntent，不同会话的不混在一起
            .setData(Uri.Builder().scheme("cca-note").authority(n.peer).appendPath(n.sid).appendPath(n.account ?: "").build())
            .putExtra(PEER, n.peer)
            .putExtra(SID, n.sid)
            .putExtra(VIEW, n.readOnly)
            .putExtra(ACCOUNT, n.account)
            .putExtra(SECRET, secret())
        val open = PendingIntent.getActivity(ctx, 0, tap, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val note = Notification.Builder(ctx, if (n.sound == NoteSound.Done) DONE else ASK)
            .setSmallIcon(R.drawable.ic_note)
            .setColor(COLOR)
            .setContentTitle(n.title)
            .setContentText(n.body)
            // 来自哪台机器、哪个会话（iPhone 的副标题）：写在通知的抬头里
            .setSubText(n.subtitle)
            .setStyle(Notification.BigTextStyle().bigText(n.body))
            .setContentIntent(open)
            .setAutoCancel(true)
            .setShowWhen(true)
            .setWhen(System.currentTimeMillis())
            .build()
        // 宿主给了编号的照它认（同一条只留一个）
        if (n.id.isNotEmpty()) {
            nm.notify(n.id, NOTE_ID, note)
        } else {
            nm.notify(UNTAGGED + untagged, note)
            untagged = (untagged + 1) % UNTAGGED_MAX
        }
    }

    companion object {
        /** 点了通知打开 App 的 intent */
        const val ACTION = "com.cca.remote.NOTE"
        // 点了带回来的（带包名的前缀：不和别处认的键撞，像调试版 TestDriver 的 account）
        const val PEER = "com.cca.remote.note.peer"
        const val SID = "com.cca.remote.note.sid"
        const val VIEW = "com.cca.remote.note.view"
        const val ACCOUNT = "com.cca.remote.note.account"
        const val SECRET = "com.cca.remote.note.secret"

        /**
         * 通知渠道：做完了、在等你（照响哪一声分）；后台连接（PushService 常驻的那一条，不响）。前两个的编号带着声音的指纹（采样的
         * SHA-256 的前 8 个十六进制字，tests/android_kit.rs 的 same_sounds 查、说该是什么）：渠道建好以后系统记着它的声音，换了声音
         * 编号跟着换，系统才用新的
         */
        const val DONE = "note_done_df4c01c5"
        const val ASK = "note_ask_992474d6"
        const val LINK = "push_link"

        /** 小图标、App 名字的颜色：Logo 根上那一段的蓝 */
        const val COLOR = 0xFF3B7BFF.toInt()

        /** 通知的编号：前台服务那一条是 PushService.ID（1）；有编号的通知都用这一个（靠标签分开）；没编号的从这里往后轮着用 */
        private const val NOTE_ID = 2
        private const val UNTAGGED = 100
        private const val UNTAGGED_MAX = 50

        /** 建好三类通知（App 每次启动时；已经有了的系统不改：用户在系统设置里改过的照用户的） */
        fun channels(ctx: Context) {
            val attrs = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build()

            // 照名字（res/raw/note_done）认，不照资源的编号：系统记着渠道的声音，编号换一次编译可能就变了
            fun sound(id: Int): Uri =
                Uri.Builder()
                    .scheme(ContentResolver.SCHEME_ANDROID_RESOURCE)
                    .authority(ctx.packageName)
                    .appendPath("raw")
                    .appendPath(ctx.resources.getResourceEntryName(id))
                    .build()
            val done = NotificationChannel(DONE, "做完了", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "会话做完了、额度恢复了（响「做完了」那一声）"
                setSound(sound(R.raw.note_done), attrs)
            }
            val ask = NotificationChannel(ASK, "在等你", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "会话在等你确认、在问你，额度用完了，账号触发了 SafeGuard，会话里的程序自己发的通知（响「在等你」那一声）"
                setSound(sound(R.raw.note_ask), attrs)
            }
            val link = NotificationChannel(LINK, "后台连接", NotificationManager.IMPORTANCE_LOW).apply {
                description = "App 在后台连着服务器接收会话里的通知时，通知栏里常驻的那一条（关掉这一类不影响接收）"
                setShowBadge(false)
            }
            val nm = ctx.getSystemService(NotificationManager::class.java)
            val all = listOf(done, ask, link)
            // 换了声音以后旧编号的渠道删掉：系统设置里不留两个「做完了」（系统自己的默认渠道删不得）
            val ids = all.map { it.id }.toSet() + NotificationChannel.DEFAULT_CHANNEL_ID
            for (c in nm.notificationChannels) if (c.id !in ids) nm.deleteNotificationChannel(c.id)
            nm.createNotificationChannels(all)
        }
    }
}
