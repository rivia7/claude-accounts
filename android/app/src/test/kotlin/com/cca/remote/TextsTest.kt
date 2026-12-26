package com.cca.remote

import com.cca.remote.kit.AccountDropped
import com.cca.remote.kit.AccountFingerprint
import com.cca.remote.kit.AccountFingerprintBusy
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostFpThreshold
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.LaunchSwarm
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SwarmTag
import com.cca.remote.kit.SwarmTurn
import com.cca.remote.model.AppModel
import com.cca.remote.ui.Texts
import com.cca.remote.ui.cemeteryAccounts
import com.cca.remote.ui.cemeteryActive
import com.cca.remote.ui.cemeteryCost
import com.cca.remote.ui.cemeteryEarly
import com.cca.remote.ui.cemeteryGone
import com.cca.remote.ui.cemeteryGroupFacts
import com.cca.remote.ui.cemeteryMarkAsk
import com.cca.remote.ui.cemeteryMarkLabel
import com.cca.remote.ui.cemeteryMarkName
import com.cca.remote.ui.cemeteryNoSource
import com.cca.remote.ui.cemeteryPct
import com.cca.remote.ui.cemeteryPointed
import com.cca.remote.ui.cemeteryReading
import com.cca.remote.ui.cemeteryRest
import com.cca.remote.ui.cemeterySceneLabel
import com.cca.remote.ui.cemeteryShortSpan
import com.cca.remote.ui.cemeteryTeamless
import com.cca.remote.ui.cemeteryUnmarked
import com.cca.remote.ui.droppedNote
import com.cca.remote.ui.droppedTitle
import com.cca.remote.ui.fingerprintAbout
import com.cca.remote.ui.fingerprintAdmin
import com.cca.remote.ui.fingerprintBusy
import com.cca.remote.ui.fingerprintDetail
import com.cca.remote.ui.fingerprintFooter
import com.cca.remote.ui.fingerprintLabel
import com.cca.remote.ui.fingerprintRunning
import com.cca.remote.ui.fingerprintScale
import com.cca.remote.ui.fingerprintThresholdChoice
import com.cca.remote.ui.fingerprintThresholdLabel
import com.cca.remote.ui.fingerprintThresholdNow
import com.cca.remote.ui.fingerprintVerdict
import com.cca.remote.ui.fingerprintWait
import com.cca.remote.ui.launchFailure
import com.cca.remote.ui.swarmNote
import com.cca.remote.ui.templateKnobs
import com.cca.remote.ui.templateSwarm
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

/** 界面上的字（Texts.kt）：和 iPhone 的 Texts.swift、CostTexts.swift 同一个说法 */
class TextsTest {
    private val utc = ZoneId.of("UTC")

    private fun at(s: String) = Instant.parse(s).epochSecond.toDouble()

    @Test
    fun terminalTexts() {
        val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
        val p = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, "示例 Team")
        val s = RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false), true, 0)
        assertEquals("工作室的 Mac · 「示例 Team」 · ~/srv/api · 跑测试", Texts.terminalPlace(p, s, "跑测试", demo = false))
        assertEquals("演示模式 · 工作室的 Mac · 「示例 Team」 · ~/srv/api", Texts.terminalPlace(p, s, " ", demo = true))
        assertEquals("工作室的 Mac", Texts.terminalPlace(p.copy(team = null), RemoteSession("cd".repeat(16), SessionInfo("m", "", "", "", 0.0, false), true, 0), "", false))
        assertEquals("电脑上的 Claude Code 会被关掉，和关掉它的终端一样；没有保存的内容会丢失。", Texts.endSessionWarning(s))
        val bare = RemoteSession("cd".repeat(16), SessionInfo("m", "", "", "", 0.0, false), true, 0)
        assertEquals("电脑上的这个程序会被关掉，和关掉它的终端一样；没有保存的内容会丢失。", Texts.endSessionWarning(bare))
        assertEquals("正在接入…", Texts.linkState(Attachment.State.Connecting))
        assertNull(Texts.linkState(Attachment.State.Open))
        assertEquals("连接已断开，正在重新连接…", Texts.linkState(Attachment.State.Retrying))
        assertEquals("已断开，会话仍在电脑上运行", Texts.linkState(Attachment.State.Closed("detached")))
        assertEquals("服务器繁忙，请稍后再试", Texts.closed("sessions"))
        assertEquals("接入失败（weird）", Texts.closed("weird"))
        assertEquals("会话已结束（退出码 2）", Texts.exited(2))
    }

    /**
     * 多账号协作（和 iPhone 的 Texts.swarmTurn、swarmSummary、endSessionWarning、templateSwarm 一样的说法）：队员这一轮怎么样了、
     * 一次协作的那一句、结束领队 / 队员之前说的、模板的「协作」、起不来的原因；会话列表里同一次协作的放在一起、分成一块一块
     */
    @Test
    fun swarm() {
        val id = "0123456789abcdef"
        fun session(n: Int, tag: SwarmTag?, turn: SwarmTurn? = null) =
            RemoteSession(n.toString().repeat(32), SessionInfo("m", "codex", "账号 $n", "~/srv/api", 0.0, false, swarm = tag, turn = turn), true, 0)
        assertEquals("在干活", Texts.swarmTurn(null))
        assertEquals("额度用完", Texts.swarmTurn(SwarmTurn(SwarmTurn.State.Failed, limit = true)))
        assertEquals("出错了", Texts.swarmTurn(SwarmTurn(SwarmTurn.State.Failed)))
        assertEquals("已退出（3）", Texts.swarmTurn(SwarmTurn(SwarmTurn.State.Ended, code = 3)))
        assertEquals("已退出", Texts.swarmTurn(SwarmTurn(SwarmTurn.State.Ended)))
        assertEquals("在等你确认（跑命令这类）：接入它的会话去点，领队不能替你点", Texts.swarmTurnHelp(SwarmTurn(SwarmTurn.State.Ask)))
        val turns = listOf(
            SwarmTurn(SwarmTurn.State.Ask), SwarmTurn(SwarmTurn.State.Failed, limit = true), SwarmTurn(SwarmTurn.State.Failed),
            SwarmTurn(SwarmTurn.State.Done), null,
        )
        assertEquals("5 个队员 · 1 个在等你 · 1 个额度用完 · 1 个出错了 · 1 个做完了", Texts.swarmSummary(turns))
        assertEquals("还没有队员", Texts.swarmSummary(emptyList()))
        assertEquals("领队不在列表里 · 1 个队员", Texts.swarmSummary(listOf(null), lead = false))
        val lead = session(1, SwarmTag.of(id, false))
        val worker = session(2, SwarmTag.of(id, true, "api"), SwarmTurn(SwarmTurn.State.Done))
        assertEquals(
            "电脑上的 Codex 会被关掉，和关掉它的终端一样；没有保存的内容会丢失。它是多账号协作的领队：队员会一起结束，它们的 worktree、分支和对话都留着。",
            Texts.endSessionWarning(lead),
        )
        assertEquals(
            "电脑上的 Codex 会被关掉，和关掉它的终端一样；没有保存的内容会丢失。它是多账号协作的队员：它的 worktree、分支和对话都留着，领队会看到它结束了。",
            Texts.endSessionWarning(worker),
        )
        assertEquals(
            "协作：队员用 ChatGPT 个人、Gemini 工作（最多 4 个）",
            Texts.templateSwarm(LaunchSwarm(4, listOf(LaunchSwarm.Account("codex", "个人"), LaunchSwarm.Account("agy", "工作")))),
        )
        assertEquals("协作：圈的账号都不在了（最多 2 个）", Texts.templateSwarm(LaunchSwarm(2, emptyList())))
        assertTrue(Texts.launchFailure("swarm", "", picked = true).startsWith("模板圈给队员的账号在电脑上都已不存在"))
        assertEquals(
            "这个账号在电脑上打开的会话已达上限，请先结束几个或换一个账号再试",
            Texts.launchFailure("account_busy", "", picked = true),
        )
        assertEquals(
            "模板使用的账号在电脑上打开的会话已达上限，请先结束几个再试",
            Texts.launchFailure("account_busy", "", picked = false),
        )
        // 一块一块：不在协作里的自己一块，同一次协作的几行一块（AppModel.sessionBlocks）；块里第一行后面的那一句
        val solo = session(3, null)
        val blocks = AppModel.sessionBlocks(listOf(solo, lead, worker))
        assertEquals(listOf(listOf(solo), listOf(lead, worker)), blocks)
        assertEquals(1..2, AppModel.sessionBlock(listOf(solo, lead, worker), 2))
        assertEquals("1 个队员 · 1 个做完了", swarmNote(listOf(lead, worker)))
        assertEquals("领队不在列表里 · 1 个队员 · 1 个做完了", swarmNote(listOf(worker)))
        assertNull(swarmNote(listOf(solo)))
    }

    /** 起了别名的会话：列表、终端的标题写别名，后面灰着写是哪个程序、哪个账号（和 Mac App 一样）；改名、贴图片没成的说法 */
    @Test
    fun aliasesAndImages() {
        val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
        val p = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, null)
        val plain = RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false), true, 0)
        val named = RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false, alias = "修登录超时"), true, 0)
        assertEquals("Claude Code · 工作", Texts.sessionName(plain))
        assertNull(Texts.sessionAside(plain))
        assertEquals("修登录超时", Texts.sessionName(named))
        assertEquals("Claude Code · 工作", Texts.sessionAside(named))
        assertEquals("Claude Code · 工作 · 工作室的 Mac · ~/srv/api", Texts.terminalPlace(p, named, "", demo = false))
        assertEquals("电脑没有回应。会话可能刚结束，或电脑上的 cca 需要更新到最新版", Texts.renameFailure("timeout"))
        assertEquals("别名太长了", Texts.renameFailure("bad_ask"))
        assertEquals("图片太大了（最大 10 MB）", Texts.pasteFailure(ImagePaste.Big))
        assertEquals("这个会话里的程序不收图片", Texts.pasteFailure(ImagePaste.Tool))
        val t = LaunchTemplate("1".repeat(8), "2".repeat(16), "修 bug", "claude", "工作", dir = "~/srv", args = "", line = false, model = "opus", effort = "high", fast = true)
        assertEquals("模型 opus · 思考强度 high · 快速模式 开", Texts.templateKnobs(t))
        assertEquals("", Texts.templateKnobs(LaunchTemplate("1".repeat(8), "2".repeat(16), "x", "codex", "", dir = "", args = "", line = false)))
        assertEquals("「书房组」不再分配这个账号", Texts.droppedTitle(AccountDropped("3".repeat(16), "书房组")))
        assertEquals("Team 不再分配这个账号", Texts.droppedTitle(AccountDropped("3".repeat(16))))
        // 说明：电脑上的 cca 能删除时说删除会怎样；还不能（3.9.17 以前）时说移出账号列表、更新后能删除
        val keep = "保留则作为这台电脑自己的账号继续使用，以后不再询问。"
        assertEquals(
            "它原本就在这台电脑上，所以还留在账号列表中。删除会退出登录，删掉它的登录凭证和浏览器资料（共享的会话和记忆不受影响）；" + keep,
            Texts.droppedNote(AccountDropped("3".repeat(16), "书房组", canDelete = true)),
        )
        assertEquals(
            "它原本就在这台电脑上，所以还留在账号列表中。移出账号列表后登录信息仍保留，Team 重新分配时无需再次登录；" + keep + "电脑上的 cca 更新后可以直接删除。",
            Texts.droppedNote(AccountDropped("3".repeat(16), "书房组")),
        )
    }

    /**
     * 模型检测那一节的字（照 iPhone、Mac App 的 Texts.fingerprint…）：结论（带比例）、阈值、像什么、百分比是什么、什么时候在哪检测的、
     * 几点以后可以再检测、正在检测、排着队
     */
    @Test
    fun fingerprintTexts() {
        assertEquals("正常", Texts.fingerprintVerdict("ok"))
        assertEquals("疑似降智", Texts.fingerprintVerdict("downgraded"))
        assertEquals("旧的「像别家的模型」也算疑似降智", "疑似降智", Texts.fingerprintVerdict("other_vendor"))
        assertEquals("判断不了", Texts.fingerprintVerdict("not_model"))
        assertEquals("没检测成", Texts.fingerprintVerdict("failed"))
        fun model(
            verdict: String,
            like: String? = null,
            top: String? = null,
            tentative: Boolean = false,
            note: String? = null,
            confidence: Double? = null,
            share: Double? = null,
            threshold: Int? = null,
        ) = AccountFingerprint.Model(
            "opus", "Opus", verdict, 3, 3, like = like, confidence = confidence, top = top, tentative = tentative, note = note, share = share, threshold = threshold,
        )
        assertEquals("像 Claude Sonnet 5.5，仅供参考", Texts.fingerprintDetail(model("downgraded", like = "Sonnet", top = "Claude Sonnet 5.5", tentative = true)))
        assertEquals("像 Sonnet", Texts.fingerprintDetail(model("mismatch", like = "Sonnet")))
        assertEquals("比不出来的不说像什么", "API Error", Texts.fingerprintDetail(model("limit", like = "Sonnet", note = "API Error")))
        // 比出来的：标签带比例；不正常的说阈值、另有多少像别的
        val low = model("downgraded", like = "Sonnet", top = "Claude Sonnet 5.5", confidence = 0.78, share = 0.22, threshold = 60)
        assertEquals("疑似降智 22%", Texts.fingerprintLabel(low))
        assertEquals("阈值 60%，另有 78% 像 Claude Sonnet 5.5", Texts.fingerprintDetail(low))
        val fine = model("ok", like = "Opus", top = "Claude Opus 5.5", confidence = 0.92, share = 0.92, threshold = 60)
        assertEquals("正常 92%", Texts.fingerprintLabel(fine))
        assertEquals("像 Claude Opus 5.5", Texts.fingerprintDetail(fine))
        assertEquals("没有比例的（旧的结论）只有结论", "疑似降智", Texts.fingerprintLabel(model("downgraded", like = "Sonnet")))
        assertEquals("没比出来的不带比例", "额度用完了", Texts.fingerprintLabel(model("limit", share = 0.5, threshold = 60)))
        // 套餐不含、没有问的系列（not_in_plan）：说账号用不了这个模型，说明照 cca 的说（Mac 的 FlowTests 同一条）
        val lacking = AccountFingerprint.Model("fable", "Fable", "unavailable", 0, 0, note = "Pro 套餐不含 Fable（要另外付费），不检测")
        assertEquals("账号用不了这个模型", Texts.fingerprintLabel(lacking))
        assertEquals("Pro 套餐不含 Fable（要另外付费），不检测", Texts.fingerprintDetail(lacking))
        assertEquals(
            "百分比是回答像要的模型的比例，不到 60% 算疑似降智（可在电脑名字右边的「⋯」里改）",
            Texts.fingerprintScale(AccountFingerprint(listOf(model("limit"), fine)), manage = true),
        )
        assertEquals(
            "百分比是回答像要的模型的比例，不到 60% 算疑似降智（在电脑上的 cca 设置里改）",
            Texts.fingerprintScale(AccountFingerprint(listOf(low)), manage = false),
        )
        assertNull("没有比例的不说", Texts.fingerprintScale(AccountFingerprint(listOf(model("downgraded", like = "Sonnet"))), manage = true))
        val now = at("2026-12-05T10:00:00Z")
        val f = AccountFingerprint(listOf(model("ok")), checkedEpoch = now - 180, by = "mini", nextEpoch = now + 3 * 3600)
        assertEquals("3 分钟前在 mini 上检测，13:00 以后可以再检测", Texts.fingerprintFooter(f, now, utc))
        assertEquals("3 分钟前自动检测", Texts.fingerprintFooter(f.copy(by = null, auto = true, nextEpoch = now - 1), now, utc))
        assertEquals("", Texts.fingerprintFooter(f.copy(checkedEpoch = null), now, utc))
        assertEquals("看看 Astra、Sol 是否疑似降智（回答像要的模型的比例不到阈值算）。每天自动查两次，也可以手动查；一次要几分钟，会用掉一点额度。", Texts.fingerprintAbout("codex"))
        assertEquals("看看 Fable、Opus 是否疑似降智（回答像要的模型的比例不到阈值算）。一次要几分钟，会用掉一点额度。", Texts.fingerprintAbout("claude", auto = false))
        assertEquals(
            "看看 Carbon、Neon 是否疑似降智（回答像要的模型的比例不到 70% 算）。每天自动查两次，也可以手动查；一次要几分钟，会用掉一点额度。",
            Texts.fingerprintAbout("agy", threshold = 70),
        )
        assertEquals("正在检测…", Texts.fingerprintRunning(now - 30, now))
        assertEquals("正在检测（已 2 分钟）…", Texts.fingerprintRunning(now - 150, now))
        assertEquals("正在检测…", Texts.fingerprintBusy(AccountFingerprintBusy("mini", now - 10, here = true), now))
        assertEquals("MacBook Air 正在检测（已 4 分钟）…", Texts.fingerprintBusy(AccountFingerprintBusy("MacBook Air", now - 250), now))
        assertEquals("排队等待检测（一次只检测一个账号）…", Texts.fingerprintBusy(AccountFingerprintBusy("mini", now - 10, here = true, queued = true), now))
        // 排到了那台电脑、在等同一个 Team 里别的设备检测完（wait_by）：说在等哪台
        assertEquals(
            "排队等待检测：MacBook Air 正在检测（同一个 Team 里一次只有一台设备检测）…",
            Texts.fingerprintBusy(AccountFingerprintBusy("mini", now - 10, here = true, queued = true, waitBy = "MacBook Air"), now),
        )
        // Team 给的账号、那台电脑是那个 Team 的成员（fp_why 是 admin）：只在管理员设备上检测（Mac、iPhone 的同名的一字不差）
        assertEquals("这个账号是「示例 Team」给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。", Texts.fingerprintAdmin("示例 Team"))
        assertEquals("这个账号是 Team 给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。", Texts.fingerprintAdmin(null))
        assertEquals("这个账号在排队等着检测", Texts.fingerprintWait(f, AccountFingerprintBusy("mini", here = true, queued = true), now, utc))
        assertEquals("这个账号正在检测", Texts.fingerprintWait(f, AccountFingerprintBusy("mini", here = true), now, utc))
        assertEquals("MacBook Air 正在检测这个账号", Texts.fingerprintWait(null, AccountFingerprintBusy("MacBook Air"), now, utc))
        assertEquals("13:00 以后可以再检测", Texts.fingerprintWait(f, null, now, utc))
        assertNull("能检测", Texts.fingerprintWait(f.copy(nextEpoch = now - 1), null, now, utc))
        // 远程管理的菜单里的阈值（模型的名字；默认的注明；现在各是多少）
        assertEquals("ChatGPT 的阈值", Texts.fingerprintThresholdLabel("codex"))
        assertEquals("60%（默认）", Texts.fingerprintThresholdChoice(60, 60))
        assertEquals("70%", Texts.fingerprintThresholdChoice(70, 60))
        assertEquals("Claude 60%、ChatGPT 70%", Texts.fingerprintThresholdNow(HostFpThreshold(60, listOf(30, 60, 70), mapOf("codex" to 70)), listOf("claude", "codex")))
    }

    @Test
    fun spans() {
        assertEquals("不到 1 分钟", Texts.span(59.0))
        assertEquals("5 分钟", Texts.span(300.0))
        assertEquals("2 小时", Texts.span(7200.0))
        assertEquals("2 小时 10 分", Texts.span(7800.0))
        assertEquals("1 天 1 小时", Texts.span(90000.0))
        assertEquals("3 天", Texts.span(3 * 86400.0))
        assertEquals("不到 1 分钟", Texts.span(-5.0))
    }

    @Test
    fun agoPhrases() {
        assertEquals("刚刚", Texts.agoPhrase(30.0))
        assertEquals("刚刚", Texts.agoPhrase(-3.0))
        assertEquals("5 分钟前", Texts.agoPhrase(300.0))
        assertEquals("2 小时前", Texts.agoPhrase(7300.0))
        assertEquals("3 天前", Texts.agoPhrase(3 * 86400.0 + 5))
    }

    @Test
    fun money() {
        assertEquals("$0", Texts.money(0))
        assertEquals("$0.05", Texts.money(5))
        assertEquals("$12.35", Texts.money(1235))
        assertEquals("$99.99", Texts.money(9999))
        assertEquals("$100", Texts.money(10000))
        assertEquals("$1,235", Texts.money(123456))
        assertEquals("$1,234,568", Texts.money(123456789))
        assertEquals("-1,000", Texts.grouped(-1000))
    }

    @Test
    fun pastTimes() {
        // 2026-12-03 是星期四
        val now = at("2026-12-03T10:00:00Z")
        assertEquals("08:05", Texts.pastTime(at("2026-12-03T08:05:00Z"), now, utc))
        assertEquals("昨天 09:12", Texts.pastTime(at("2026-12-02T09:12:00Z"), now, utc))
        assertEquals("周一 15:00", Texts.pastTime(at("2026-11-30T15:00:00Z"), now, utc))
        assertEquals("11 月 23 日", Texts.pastTime(at("2026-11-23T15:00:00Z"), now, utc))
        assertEquals("2025 年 10 月 3 日", Texts.pastTime(at("2025-10-03T15:00:00Z"), now, utc))
    }

    @Test
    fun privateVersions() {
        // 私有版是公开版的后面多一段编号（不写成四段数字的样子：tests/android_kit.rs 的 no_keys_or_addresses 当它是 IP 地址）
        for (public in listOf("3.9.4", "3.8.14-beta.1")) {
            assertFalse(Texts.isPrivateVersion(public))
            assertTrue(Texts.isPrivateVersion(public + ".1"))
        }
    }

    @Test
    fun sessionLines() {
        val now = at("2026-12-03T10:00:00Z")
        val s = RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", now - 7800, false), true, 1)
        assertEquals("Claude Code · 工作", Texts.sessionTitle(s))
        assertEquals("~/srv/api · 已运行 2 小时 10 分 · 本次 $1.25 · 另有 1 处接入", Texts.sessionDetail(s, now, 125))
        assertEquals("~/srv/api · 已运行 2 小时 10 分 · 另有 1 处接入", Texts.sessionDetail(s, now))
        val bare = RemoteSession("cd".repeat(16), SessionInfo("m", "", "", "", 0.0, false), false, 0)
        assertEquals("cdcdcdcd", Texts.sessionTitle(bare))
        assertEquals("", Texts.sessionDetail(bare, now))
        assertEquals("Antigravity", Texts.sessionTitle(SessionInfo("m", "agy", " ", "", 0.0, false)))
    }

    @Test
    fun failures() {
        assertEquals("服务器不再识别这台手机，配对可能已取消", Texts.listFailure("unknown_device"))
        assertEquals("查询失败（weird）", Texts.listFailure("weird"))
        assertEquals("无法使用系统的密钥库，请重启手机后再试", Texts.listFailure("keystore"))
        assertEquals("配对失败（weird），请重新扫码。", Texts.pairFailure("weird"))
        assertTrue(Texts.noSessions(launch = false, remoteOff = true).contains("cca remote on"))
    }

    /** Claude 墓碑那一页（和 iPhone 的 Texts.cemetery…、Mac App 的一样的说法；算好的数在 LaunchManageTest 的演示里比） */
    @Test
    fun cemeteryTexts() {
        val now = at("2026-11-07T12:00:00Z")
        val item = HostCemetery.TombItem(
            id = "c0ffee1234567890", status = "banned", reason = "官方提示账号已停用", name = "主力二号", node = "US-Burn",
            bornEpoch = at("2026-11-05T12:00:00Z"), endEpoch = at("2026-11-06T12:00:00Z"), lifespanSecs = 86400,
        )
        // 用了多久旁边另写着，这一行不重复；没有使用记录的照样说
        assertEquals("11 月 5 日到 11 月 6 日 · 节点 US-Burn · 官方提示账号已停用", Texts.cemeteryGone(item, now))
        val unknown = item.copy(bornEpoch = null, lifespanSecs = null, node = "", reason = "")
        assertEquals("没有使用记录 · 11 月 6 日标记", Texts.cemeteryGone(unknown, now))
        assertEquals("没有使用记录", Texts.cemeteryGone(unknown.copy(status = "removed", endEpoch = null), now))
        val short = item.copy(status = "removed", bornEpoch = at("2026-11-06T10:00:00Z"), lifespanSecs = 7200, node = "", reason = "已从账号列表删除")
        assertEquals("11 月 6 日 · 已从账号列表删除", Texts.cemeteryGone(short, now))
        assertEquals(
            "确认 Claude 账号「主力二号」已经被封了吗？封号时间按最后一次使用（11 月 6 日）算。只算进「Claude 墓碑」的统计，不影响其他账号。",
            Texts.cemeteryMarkAsk(short, now),
        )
        assertEquals(
            "确认 Claude 账号「主力二号」已经被封了吗？它没有使用记录，算不出用了多久。只算进「Claude 墓碑」的统计，不影响其他账号。",
            Texts.cemeteryMarkAsk(unknown.copy(status = "removed", endEpoch = null), now),
        )

        val use = HostCemetery.ActiveAccount(id = "11".repeat(8), name = "工作", bornEpoch = at("2026-10-20T10:00:00Z"))
        assertEquals("从 10 月 20 日开始用", Texts.cemeteryActive(use, now))
        assertEquals("没有使用记录", Texts.cemeteryActive(use.copy(bornEpoch = null), now))

        // 夜景上：碑上刻的不写零头；点着碑、灯、坡说的那几行，没标的、没有的不写
        assertEquals(listOf("24 天", "23 小时", "1 小时", "14 分钟", "1 分钟"), listOf(86400 * 24 + 40000, 86399, 3600, 840, 5).map { Texts.cemeteryShortSpan(it) })
        assertEquals("用满 10 天" to "存活率 83.3%", Texts.cemeteryReading(10.4 * 86400, 83.3))
        val marked = item.copy(plan = "Ultra", source = "bought", cents = 64280, requests = 3120)
        assertEquals(listOf("Ultra · 外采", "用了 1 天 · $643"), Texts.cemeteryPointed(marked))
        assertEquals(listOf("没有使用记录"), Texts.cemeteryPointed(unknown))
        assertEquals(listOf("已移出或删除 · 自养", "用了 2 小时"), Texts.cemeteryPointed(short.copy(source = "own")))
        assertEquals(listOf("在用 · Max", "已用 18 天 2 小时"), Texts.cemeteryPointed(use.copy(plan = "Max"), now))

        fun cm(vararg more: Pair<String, Any?>) = HostStatus.fromJson(
            mapOf("v" to 1L, "machine" to "m", "cemetery" to mapOf("total" to 5L, "active_n" to 5L) + more), 0.0, 0.0,
        )!!.cemetery!!.stats
        assertEquals("5 个在用" to "还没有账号被封", Texts.cemeteryAccounts(cm()))
        assertEquals("5 个在用" to "还没有账号被封；另有 2 个已移出或删除", Texts.cemeteryAccounts(cm("retired_n" to 2L)))
        assertEquals("5 个在用 · 1 个已封号" to "一共 6 个 Claude 账号", Texts.cemeteryAccounts(cm("total" to 6L, "banned_n" to 1L)))
        assertNull("没有账号被封", Texts.cemeteryCost(cm("cents" to 0L)))
        assertNull("折合金额关着", Texts.cemeteryCost(cm("banned_n" to 1L)))
        val blank = cm("banned_n" to 1L, "unknown_n" to 1L, "cents" to 0L, "reqs" to 0L)
        assertEquals("$0" to "没有用量记录", Texts.cemeteryCost(blank))
        assertEquals("都没有使用记录：不说「没有」", "—" to "没有使用记录，不知道被封前用了多久", Texts.cemeteryEarly(blank))
        val two = cm("banned_n" to 2L, "unknown_n" to 1L, "early_n" to 1L, "early_pct" to 100.0, "median" to 7200L, "shortest" to 7200L, "longest" to 7200L)
        assertEquals("1 个，占已封号的 100%" to "被封前用了 2 小时；另有 1 个没有使用记录，不算在内", Texts.cemeteryEarly(two))
        assertEquals(listOf("100%", "57.1%", "0%", "—"), listOf(100.0, 57.1, 0.0, null).map { Texts.cemeteryPct(it) })
        assertEquals("另有 3 个没列出来，在电脑上看。", Texts.cemeteryRest(5, 2))
        assertNull(Texts.cemeteryRest(2, 2))
        assertEquals(
            "5 个在用 · 1 个已封号。存活率：48 小时 83.3%，7 天 50%，14 天 —，30 天 —",
            Texts.cemeterySceneLabel(cm("banned_n" to 1L, "s48h" to 83.3, "s7d" to 50.0)),
        )

        // 一组的两行小字：不止一个说是中位数，没有账号被封的没有，说不出来的写 —，折合金额关着的不写
        assertEquals(emptyList<Pair<String, String>>(), Texts.cemeteryGroupFacts(cm()))
        assertEquals(listOf("被封前用了" to "—", "平均每个花了" to "—"), Texts.cemeteryGroupFacts(blank))
        assertEquals(listOf("被封前用了" to "2 小时"), Texts.cemeteryGroupFacts(two))
        assertEquals(listOf("被封前用了（中位数）" to "2 小时"), Texts.cemeteryGroupFacts(two.copy(bannedAccounts = 3)))
        assertEquals("还有 3 个账号看不出是什么套餐，标上以后对比才准。", Texts.cemeteryUnmarked(HostCemetery.Axis.Plan, 3))
        assertEquals("还有 3 个账号没标来源，标上以后对比才准。", Texts.cemeteryUnmarked(HostCemetery.Axis.Source, 3))
        assertEquals(listOf("标记套餐", "标记来源", "属于哪个 Team"), HostCemetery.MarkItem.entries.map { Texts.cemeteryMarkLabel(it) })
        assertEquals(listOf("甲队", "这个 Team"), listOf("甲队", "").map { Texts.cemeteryMarkName(HostCemetery.MarkItem.Team, "this", it) })
        assertEquals(
            "有 2 个不知道来自哪个 Team，封号记录和标记只留在电脑上。选好「属于哪个 Team」，就会同步给那个 Team 的设备。别的 Team 到电脑上选。", Texts.cemeteryTeamless(2),
        )
        assertTrue(Texts.cemeteryNoSource(true).contains("在下面每个账号的「标记来源」里选") && Texts.cemeteryNoSource(false).contains("在电脑上的「Claude 墓碑」页选"))
    }
}
