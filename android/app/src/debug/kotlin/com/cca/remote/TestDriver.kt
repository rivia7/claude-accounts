package com.cca.remote

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.util.Log
import com.cca.remote.kit.Json
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.random
import com.cca.remote.model.AppModel
import com.cca.remote.model.FileStore
import com.cca.remote.model.KeystoreBox
import com.cca.remote.model.PairPhase
import com.cca.remote.ui.Texts
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.security.KeyStore

/**
 * 只在调试版里（发布版的那一份在 src/release，什么都不做）：android/box.sh 截图、tests/android_kit.rs 的 in_the_emulator 用 am start 带的参数
 * 让 App 自己摆好界面、走一遍（不点界面），结果一行一行打到 logcat（标签 cca-test）：
 * - --es run 记号：先说一句 run 记号，读 logcat 的从这一句往后认（不靠清掉 logcat：有的系统上 logcat -c 时不时清不掉）
 * - --ez demo true：进演示模式；--es screen pair|pair-confirm|pair-done|pair-failed|sorting|sessions|settings|licenses：摆出那一页
 *   （sorting 是会话列表在排序，sessions 是不在排序）
 * - --es name 名字：这台手机的名称（配对时告诉电脑）
 * - --es pair 链接：直接配对（不问那一句）→ pair ok 配对编号 / pair fail App 说的那句话
 * - --ez list true：（配好以后）查到每台电脑的会话 → list 配对编号 几个 会话编号:on|busy|off,… / list 配对编号 gone / list 配对编号 fail 原因；
 *   一台都没查到是 list fail none
 * - --ez unpair true：取消和第一台电脑的配对 → unpaired 配对编号
 * - --es selftest store：密钥库、封好的密钥文件自己试一遍（Store.kt）→ selftest store ok / selftest store fail 哪一步
 * - --ez order true：第一台电脑的会话现在的先后（拖动排过的）→ order 会话编号,…（等查到，最多五秒；没查到是 order fail none）。
 *   box.sh 的 drag_check 拖完以后不停掉 App、再开一次带它
 * - --ez phase true：（上面的都做完以后）说配对那一页在哪一步 → phase none|choosing|confirm 机器名|working|done 配对编号|failed 那句话。
 *   经链接打开（am start -a android.intent.action.VIEW -d 链接 --es run 记号 --ez phase true）时看清单里的 intent-filter 把它交给了 App
 */
object TestDriver {
    private const val TAG = "cca-test"
    private val keys = setOf("run", "demo", "screen", "name", "pair", "list", "unpair", "selftest", "order", "phase")
    private val scope = MainScope()
    private var job: Job? = null

    fun handle(activity: Activity, intent: Intent, model: AppModel): String? {
        val e = intent.extras ?: return null
        if (e.keySet().none { it in keys }) return null
        e.getString("run")?.let { say("run " + it) }
        e.getString("name")?.let { model.setDeviceName(it) }
        if (e.getBoolean("demo")) model.enterDemo()
        val ctx = activity.applicationContext
        job?.cancel()
        job = scope.launch { run(ctx, e, model) }
        return e.getString("screen")?.takeIf { it == "settings" || it == "licenses" }
    }

    private fun say(line: String) {
        Log.i(TAG, line)
    }

    private suspend fun run(ctx: Context, e: Bundle, model: AppModel) {
        e.getString("selftest")?.let { what ->
            val result = if (what == "store") withContext(Dispatchers.IO) { storeTest(ctx) } else "fail unknown"
            say("selftest " + what + " " + result)
        }
        when (e.getString("screen")) {
            "pair" -> model.startPairing()
            "pair-confirm" -> model.open(demoLink())
            "pair-done" -> model.state.value.peers.firstOrNull()?.let { model.showPairing(PairPhase.Done(it)) }
            "pair-failed" -> model.showPairing(PairPhase.Failed(null, Texts.pairFailure("no_pairing")))
            "sorting" -> model.setSorting(true)
            "sessions" -> model.setSorting(false)
        }
        e.getString("pair")?.let { link ->
            val inv = PairInvite.parse(link) ?: return say("pair fail link")
            model.pair(inv)
            while (true) {
                delay(100)
                when (val p = model.state.value.pairing) {
                    is PairPhase.Done -> say("pair ok " + p.peer.pid)
                    is PairPhase.Failed -> return say("pair fail " + p.message)
                    else -> continue
                }
                break
            }
            model.cancelPairing()
        }
        if (e.getBoolean("list")) list(model)
        if (e.getBoolean("unpair")) {
            val p = model.state.value.peers.firstOrNull() ?: return say("unpair fail none")
            model.unpair(p)
            repeat(100) {
                if (model.state.value.peers.none { it.pid == p.pid }) return say("unpaired " + p.pid)
                delay(100)
            }
            say("unpair fail still")
        }
        if (e.getBoolean("order")) order(model)
        if (e.getBoolean("phase")) say("phase " + phase(model.state.value.pairing))
    }

    private fun phase(p: PairPhase?): String =
        when (p) {
            null -> "none"
            PairPhase.Choosing -> "choosing"
            is PairPhase.Confirm -> "confirm " + p.invite.machine
            is PairPhase.Working -> "working"
            is PairPhase.Done -> "done " + p.peer.pid
            is PairPhase.Failed -> "failed " + p.message
        }

    /** 等每台配对的电脑都查到（最多一分钟），一台一行 */
    private suspend fun list(model: AppModel) {
        repeat(120) {
            model.fetch()
            val s = model.state.value
            if (s.peers.isNotEmpty() && s.peers.all { s.listings.containsKey(it.pid) }) {
                for (p in s.peers) say("list " + p.pid + " " + describe(s.listings.getValue(p.pid)))
                return
            }
            delay(500)
        }
        say("list fail none")
    }

    /** 第一台电脑的会话照现在的先后（拖动排过的） */
    private suspend fun order(model: AppModel) {
        repeat(50) {
            val s = model.state.value
            val l = s.peers.firstOrNull()?.let { s.listings[it.pid] }
            if (l != null) {
                say("order " + s.sessions(l).joinToString(",") { it.sid })
                return
            }
            delay(100)
        }
        say("order fail none")
    }

    private fun describe(l: PeerListing): String {
        l.failure?.let { return "fail " + it.code }
        if (l.gone) return "gone"
        val rows = l.sessions.joinToString(",") { it.sid + ":" + if (it.attachable) "on" else if (it.busy) "busy" else "off" }
        return (l.sessions.size.toString() + " " + rows).trim()
    }

    /** 确认那一页（经链接打开时）截图用的链接：演示的服务器、随便的指纹和配对码 */
    private fun demoLink(): String {
        fun pct(s: String) = s.toByteArray().joinToString("") { b ->
            val c = b.toInt() and 0xff
            if (c in 0x30..0x39 || c in 0x41..0x5a || c in 0x61..0x7a || c == 0x2d || c == 0x2e || c == 0x5f || c == 0x7e) c.toChar().toString() else "%%%02X".format(c)
        }
        val pin = "sha256//" + "A".repeat(43) + "="
        return "cca-remote://pair?v=1&u=" + pct("https://demo.example.com") + "&p=" + pct(pin) + "&c=ABCD-EFGH-JKMN-PQRS&n=" + pct("工作室的 Mac mini") + "&t=" + pct("示例 Team")
    }

    /**
     * 密钥库和封好的密钥文件（Store.kt）在这台机器上真的用得了：封了能开、换了实例（重新从密钥库取钥匙、从文件读）还能开、文件里两项对调了
     * 开不了、上面的 RemoteClient 重开以后还是同一个身份。用一把单独的钥匙、一个临时目录，试完删掉
     */
    private fun storeTest(ctx: Context): String {
        val alias = "cca.remote.selftest"
        val dir = File(ctx.cacheDir, "selftest")
        dir.deleteRecursively()
        try {
            val idKey = "id https://example.com"
            val pKey = "p " + "ab".repeat(16)
            val secret = random(32)
            FileStore(dir, KeystoreBox(alias)).apply {
                setSecret(idKey, secret)
                setSecret(pKey, random(32))
            }
            val again = FileStore(dir, KeystoreBox(alias))
            if (again.secret(idKey)?.contentEquals(secret) != true) return "fail reopen"
            again.setSecret(pKey, null)
            if (FileStore(dir, KeystoreBox(alias)).secret(pKey) != null) return "fail delete"
            FileStore(dir, KeystoreBox(alias)).setSecret(pKey, random(32))
            val f = File(dir, "secrets.json")
            val m = jsonObject(Json.parse(f.readBytes())) ?: return "fail file"
            f.writeBytes(Json.bytes(mapOf(idKey to m[pKey], pKey to m[idKey])))
            val swapped = FileStore(dir, KeystoreBox(alias))
            if (swapped.secret(idKey) != null || swapped.secret(pKey) != null) return "fail swapped"
            val server = ServerRef.of("https://example.com", emptyList()) ?: return "fail server"
            val ids = File(dir, "client")
            val one = RemoteClient(FileStore(ids, KeystoreBox(alias)), "x").fingerprint(server)
            val two = RemoteClient(FileStore(ids, KeystoreBox(alias)), "x").fingerprint(server)
            if (one == null || one != two) return "fail identity"
            return "ok"
        } catch (e: Exception) {
            return "fail " + e.javaClass.simpleName + " " + e.message
        } finally {
            dir.deleteRecursively()
            try {
                KeyStore.getInstance(KeystoreBox.PROVIDER).apply { load(null) }.deleteEntry(alias)
            } catch (e: Exception) {
                say("selftest cleanup " + e.javaClass.simpleName)
            }
        }
    }
}
