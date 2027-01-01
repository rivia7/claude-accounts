package com.cca.remote

import com.cca.remote.kit.HostSchedule
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleCandidate
import com.cca.remote.kit.ScheduleChange
import com.cca.remote.kit.ScheduleFate
import com.cca.remote.kit.SchedulePick
import com.cca.remote.kit.SchedulePreset
import com.cca.remote.kit.ScheduleRunState
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.ScheduleWhen
import com.cca.remote.kit.ServerRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppTab
import com.cca.remote.model.Backend
import com.cca.remote.model.RemoteMode
import com.cca.remote.model.ScheduleAccount
import com.cca.remote.model.ScheduleDraft
import com.cca.remote.model.ScheduleShelf
import com.cca.remote.model.ScheduleTime
import com.cca.remote.ui.Texts
import com.cca.remote.ui.manageFailure
import com.cca.remote.ui.scheduleAccount
import com.cca.remote.ui.scheduleCandidate
import com.cca.remote.ui.scheduleFacts
import com.cca.remote.ui.scheduleFailure
import com.cca.remote.ui.scheduleLacks
import com.cca.remote.ui.scheduleNext
import com.cca.remote.ui.schedulePreset
import com.cca.remote.ui.schedulePromptNote
import com.cca.remote.ui.scheduleRun
import com.cca.remote.ui.scheduleSaid
import com.cca.remote.ui.scheduleViewOnly
import com.cca.remote.ui.scheduleWeeks
import com.cca.remote.ui.scheduleWhen
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDateTime
import java.time.ZoneId
import java.util.concurrent.Executors

/**
 * 定时任务（model/Schedule.kt、ui/ScheduleTexts.kt、AppModel 的那一段）：同一台电脑的几个配对合成一组；编辑页填的东西变成发给电脑的哪几项；说法；照演示的
 * 那台电脑（当成真的：和真的启动器一样回话、先问）走一遍：要列表、关一个、照推荐的加一个、重名的写在那一页上、看一次运行的全文、不要了先问、删掉
 */
class ScheduleTest {
    private val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
    private val one = Peer("a".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, "示例 Team")
    private val two = one.copy(pid = "b".repeat(32), team = "另一个 Team")
    private val air = one.copy(pid = "c".repeat(32), name = "MacBook Air")

    private val simplify = SchedulePreset(
        "simplify", "简化新代码", "把新提交里重复、绕弯的代码理顺，不改行为", true, ScheduleWhen(ScheduleWhen.workdays, listOf("03:10")), "工作日 03:10",
        mapOf("claude" to "/simplify {新提交} 这些提交改到的代码", "codex" to "把 {新提交} 这些提交改到的代码理顺"), null,
    )

    private fun template(id: String, tool: String, dir: String = "", pick: Boolean = true) =
        LaunchTemplate(id = id, digest = "0".repeat(16), name = "模板 " + id, tool = tool, account = "", dir = dir, args = "", line = true, pick = pick)

    private val claude = template("0a1b2c3d", "claude")
    private val codex = template("1b2c3d4e", "codex")
    private val fixed = template("2c3d4e5f", "claude", "~/srv/api", pick = false)

    /** 那台电脑回的一份（和真的一样经 kit 读一遍） */
    private fun doc(add: Boolean, tasks: List<Map<String, Any?>>, runs: List<Map<String, Any?>> = emptyList()): HostSchedule =
        HostSchedule.fromJson(mapOf("h" to "0".repeat(16), "add" to add, "tasks" to tasks, "runs" to runs, "more" to 0L, "presets" to emptyList<Any?>()))
            ?: throw AssertionError("读不出来")

    private fun taskDoc(id: String, vararg more: Pair<String, Any?>): Map<String, Any?> =
        mapOf(
            "id" to id, "name" to "任务 " + id.take(2), "prompt" to "看一遍 TODO.md", "template" to claude.id, "template_name" to claude.name, "tool" to "claude",
            "dir" to "~/Projects/site", "days" to listOf(1L, 2L, 3L, 4L, 5L), "times" to listOf("03:10"), "weeks" to 1L, "when" to "工作日 03:10", "branch" to true, "on" to true,
        ) + more

    private fun task(vararg more: Pair<String, Any?>): ScheduleTask = doc(true, listOf(taskDoc("a1b2c3d4", *more))).tasks.single()

    private fun runDoc(id: String, vararg more: Pair<String, Any?>): Map<String, Any?> =
        mapOf("id" to id, "task" to "a1b2c3d4", "name" to "简化新代码", "state" to "done", "live" to false, "manual" to false, "at_epoch" to 1000L, "result" to "做完了") + more

    /** 等到 get 回的不是 null（最多 20 秒：请电脑做几样要一样一样隔开 3.2 秒） */
    private fun <T> waitFor(what: String, get: () -> T?): T {
        val end = System.nanoTime() + 20_000_000_000
        while (System.nanoTime() < end) {
            get()?.let { return it }
            Thread.sleep(20)
        }
        throw AssertionError("等不到：" + what)
    }

    /** 一个查过一次列表的 AppModel（界面的线程换成一条普通的线程 main），做完关掉那条线程 */
    private fun withModel(b: Backend, body: (AppModel, CoroutineDispatcher) -> Unit) {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            body(model, main)
        } finally {
            main.close()
        }
    }

    /** 一台电脑一组（认 me）：有哪些任务、运行照最后要到的那一份，每一个用看得到它的账号的那个配对给的；认不出是哪台的各是各的 */
    @Test
    fun oneGroupForEachComputer() {
        val a = "0".repeat(15) + "a"
        val b = "0".repeat(15) + "b"
        // 刚在 one 上删掉了 c3：two 手里的是旧的。a1 自动挑的账号、第二次运行的账号只有 two 看得到；b2 指定的账号只有 one 看得到
        val newer = doc(
            false,
            listOf(taskDoc("a1a1a1a1", "pick" to mapOf("hidden" to true)), taskDoc("b2b2b2b2", "fixed" to true, "account" to a, "account_name" to "工作")),
            listOf(runDoc("1".repeat(16), "account" to a), runDoc("2".repeat(16), "hidden" to true)),
        )
        val older = doc(
            true,
            listOf(
                taskDoc("a1a1a1a1", "pick" to mapOf("account" to b, "account_name" to "个人", "why" to "本周还剩 41%")), taskDoc("b2b2b2b2", "fixed" to true),
                taskDoc("c3c3c3c3", "preset" to "simplify"),
            ),
            listOf(runDoc("1".repeat(16), "hidden" to true), runDoc("2".repeat(16), "account" to b), runDoc("3".repeat(16))),
        )
        val shelves = ScheduleShelf.make(
            listOf(
                ScheduleShelf.Source(one, "m1", doc = newer, at = 20.0), ScheduleShelf.Source(air, "m2", manageable = false),
                ScheduleShelf.Source(two, "m1", doc = older, at = 10.0),
            ),
        )
        assertEquals(listOf(one.pid, air.pid), shelves.map { it.id })
        val s = shelves[0]
        assertEquals(listOf(one, two), s.peers)
        assertEquals("新建用加得了的那个配对", two, s.peer)
        assertTrue(s.canAdd && s.loaded && s.manageable)
        assertEquals(listOf("a1a1a1a1" to two, "b2b2b2b2" to one), s.tasks.map { it.item.id to it.peer })
        assertEquals("个人", s.tasks[0].item.pick?.name)
        assertEquals(listOf("1".repeat(16) to one, "2".repeat(16) to two), s.runs.map { it.item.id to it.peer })
        assertEquals("删掉了的不算加过", 0, s.added(simplify))
        assertFalse("没要到的那台", shelves[1].loaded || shelves[1].manageable || shelves[1].canAdd)
        assertEquals("认不出是哪台的不合", 2, ScheduleShelf.make(listOf(ScheduleShelf.Source(one), ScheduleShelf.Source(two))).size)
    }

    /** 时间那几行：照先后、不重复地交给电脑；再加一个是六小时以后，撞上已经有的往后挪；至少留一个，最多六个 */
    @Test
    fun times() {
        assertEquals(listOf("03:05", "23:59", "00:00"), listOf(185, 1439, 0).map { ScheduleTime(it).text })
        assertEquals(listOf(190, 0, null, null, null, null), listOf("03:10", "00:00", "24:00", "3", "03:60", "03:10:00").map { ScheduleTime.of(it)?.minutes })
        var d = ScheduleDraft.of(1, one)
        assertEquals("自己写的先填每天 03:00", ScheduleWhen(ScheduleWhen.everyDay, listOf("03:00")), d.whenRuns)
        d = d.addTime().addTime().addTime()
        assertEquals(listOf("03:00", "09:00", "15:00", "21:00"), d.times.map { it.text })
        d = d.addTime()
        assertEquals("03:00 有了，往后挪半小时", "03:30", d.times.last().text)
        d = d.addTime()
        assertFalse(d.canAddTime)
        assertEquals("六个了不再加", d, d.addTime())
        d = d.setTime(0, 15 * 60).setTime(1, 5)
        assertEquals("照先后、不重复", listOf("00:05", "03:30", "09:30", "15:00", "21:00"), d.whenRuns.times)
        repeat(9) { d = d.removeTime(0) }
        assertEquals("至少留一个", listOf("09:30"), d.times.map { it.text })
        d = d.toggleDay(3).toggleDay(1).toggleDay(3)
        assertEquals(listOf(2, 3, 4, 5, 6, 7), d.whenRuns.days)
    }

    /** 加一个：照推荐的填好，只发不一样的；换了工具，没改过的话、指定的账号跟着换；文件夹照能选的 */
    @Test
    fun addingSendsWhatDiffers() {
        var d = ScheduleDraft.of(1, one, preset = simplify).choose(claude)
        assertEquals("/simplify {新提交} 这些提交改到的代码", d.prompt)
        assertFalse("没写过字", d.typed)
        assertEquals("选择在哪个项目里做", d.lacks)
        assertEquals("能选的不止一个：不替人选", "", d.settle(listOf("~/a", "~/b")).dir)
        d = d.settle(listOf("~/a"))
        assertNull(d.lacks)
        assertEquals(ScheduleChange(template = claude.id, preset = "simplify", dir = "~/a"), d.change)
        // 换成 Codex 的模板：话换成给它的，指定的账号不算了；自己改过的话不动
        val other = d.use(ScheduleAccount.One("0".repeat(16))).choose(codex)
        assertEquals("把 {新提交} 这些提交改到的代码理顺", other.prompt)
        assertEquals(d.reworded + 1, other.reworded)
        assertEquals(ScheduleAccount.Auto, other.account)
        assertFalse(other.typed)
        val mine = d.copy(prompt = "  只整理测试  ").choose(codex)
        assertEquals("  只整理测试  ", mine.prompt)
        assertTrue(mine.typed)
        assertEquals("头尾的空白不发", "只整理测试", mine.change.prompt)
        // 模板写好了文件夹的：不选、不发
        val there = d.choose(fixed)
        assertEquals("~/srv/api" to "~/srv/api", there.fixedDir to there.place)
        assertNull(there.change.dir)
        assertEquals("选着的不动，换回来还在", "~/a", there.settle(listOf("~/b")).choose(claude).dir)
        // 都改了
        val all = d.copy(name = "夜里整理", days = setOf(6, 7), weeks = 2, branch = false).use(ScheduleAccount.One("0".repeat(16)))
        assertEquals(
            ScheduleChange(
                template = claude.id, preset = "simplify", name = "夜里整理", dir = "~/a", whenRuns = ScheduleWhen(listOf(6, 7), listOf("03:10"), 2),
                account = "0".repeat(16), branch = false,
            ),
            all.change,
        )
        // 自己写的：名字、话总要发
        val own = ScheduleDraft.of(2, one).choose(claude).copy(name = "看一遍", prompt = "看一遍 TODO.md", dir = "~/a")
        assertEquals(ScheduleChange(template = claude.id, name = "看一遍", prompt = "看一遍 TODO.md", dir = "~/a", whenRuns = own.whenRuns), own.change)
    }

    /** 改一个：没动的不发；文件夹在授权目录外面的不换模板就照原来的；电脑上指定的账号这台手机看不到：不动它就还是它 */
    @Test
    fun editingSendsWhatChanged() {
        val t = task("fixed" to true)
        val d = ScheduleDraft.of(1, one, original = t).choose(claude)
        assertEquals(ScheduleAccount.Unseen, d.account)
        assertFalse(d.moved)
        assertEquals("什么都没动", ScheduleChange(), d.change)
        assertEquals("授权目录外面的照原来的", "~/Projects/site", d.settle(listOf("~/a")).dir)
        val moved = d.choose(template("3d4e5f60", "claude"))
        assertEquals("换了模板：要在能选的里面，只有一个时替人选上", "~/a", moved.settle(listOf("~/a")).dir)
        assertEquals(ScheduleChange(template = "3d4e5f60", dir = "~/a"), moved.settle(listOf("~/a")).change)
        assertEquals("改成自动挑", ScheduleChange(account = ""), d.use(ScheduleAccount.Auto).change)
        assertEquals(ScheduleChange(account = "1".repeat(16)), d.use(ScheduleAccount.One("1".repeat(16))).change)
        assertEquals("换回来", ScheduleChange(), d.use(ScheduleAccount.Auto).use(ScheduleAccount.Unseen).change)
        assertEquals(ScheduleChange(name = "整理", branch = false), d.copy(name = " 整理 ", branch = false).change)
        assertEquals(ScheduleChange(whenRuns = ScheduleWhen(ScheduleWhen.workdays, listOf("04:00"))), d.setTime(0, 240).change)
        assertTrue(d.copy(name = "整理").typed)
        assertFalse("别的点一点就改得回来，不算写过字", d.setTime(0, 240).typed)
        // 「看看会用哪个」问到的：换了模板、账号就不算了
        val seen = d.use(ScheduleAccount.Auto).copy(picks = SchedulePick(emptyList(), "没有"))
        assertEquals("没有", seen.setTime(0, 1).picks?.none)
        assertNull(seen.choose(codex).picks)
        assertNull(seen.use(ScheduleAccount.Unseen).picks)
    }

    @Test
    fun words() {
        val zone = ZoneId.systemDefault()
        // 一个星期三的 10:00
        val now = LocalDateTime.of(2027, 1, 6, 10, 0).atZone(zone).toEpochSecond().toDouble()
        val night = now + 17 * 3600 + 600
        assertEquals("今天 11:00" to "明天 03:10", Texts.scheduleNext(now + 3600, now) to Texts.scheduleNext(night, now))
        assertEquals("周五 10:00", Texts.scheduleNext(now + 2 * 86400, now))
        assertTrue("一周以后的写日期", Texts.scheduleNext(now + 8 * 86400, now).let { "14" in it && it.endsWith(" 10:00") })
        assertEquals("工作日 03:10 · 下一次 明天 03:10", Texts.scheduleWhen(task("next_epoch" to night), now))
        assertEquals("工作日 03:10 · 已关闭", Texts.scheduleWhen(task("on" to false), now))
        val work = mapOf("account" to "0".repeat(16), "account_name" to "工作", "plan" to "Ultra", "why" to "本周还剩 37%")
        assertEquals("账号：自动挑，现在会用 工作（Ultra），本周还剩 37%", Texts.scheduleAccount(task("pick" to work)))
        assertEquals("账号：自动挑，现在没有能用的：没登录", Texts.scheduleAccount(task("pick" to mapOf("none" to "没登录"))))
        assertEquals("账号：自动挑，现在会用的这台手机看不到", Texts.scheduleAccount(task("pick" to mapOf("hidden" to true))))
        assertEquals("账号：这台手机看不到", Texts.scheduleAccount(task("fixed" to true)))
        assertEquals("账号：个人", Texts.scheduleAccount(task("fixed" to true, "account" to "0".repeat(16), "account_name" to "个人")))

        fun run(vararg more: Pair<String, Any?>) = doc(true, emptyList(), listOf(runDoc("1".repeat(16), *more))).runs.single()
        val at = now - 3600
        val done = run(
            "at_epoch" to at, "began_epoch" to at + 9, "over_epoch" to at + 9 + 612, "tool" to "claude", "account" to "0".repeat(16), "account_name" to "工作", "plan" to "Ultra",
            "why" to "本周还剩 41%", "dir" to "~/Projects/site", "branch" to "cca-schedule/simplify-20270106-0310", "onto" to "main", "files" to 3L, "decide" to true,
            "said" to "\n整理了 3 处，相关的测试都过了：\n\n1. src/cart.ts", "manual" to true,
        )
        assertTrue(Texts.scheduleRun(done, now).endsWith(" · 工作（Ultra） · 手动运行"))
        assertEquals("头一段", "整理了 3 处，相关的测试都过了：", Texts.scheduleSaid(done))
        val facts = Texts.scheduleFacts(done, now)
        assertEquals(4, facts.size)
        assertTrue(facts[0], facts[0].startsWith("时间：") && facts[0].endsWith("，手动运行") && "用了 10 分" in facts[0])
        assertEquals("账号：工作（Ultra），Claude Code，本周还剩 41%", facts[1])
        assertEquals("文件夹：~/Projects/site", facts[2])
        assertEquals("分支：cca-schedule/simplify-20270106-0310，改了 3 个文件", facts[3])
        val quick = run("began_epoch" to at, "over_epoch" to at + 40)
        assertTrue("数字前面才空一格", Texts.scheduleFacts(quick, now).first().endsWith("，用了不到 1 分钟"))
        val hidden = run("hidden" to true)
        assertTrue(Texts.scheduleRun(hidden, now).endsWith(" · 用的账号这台手机看不到"))
        assertNull(Texts.scheduleSaid(hidden))
        assertEquals("没做成的写为什么", "额度用完了", Texts.scheduleSaid(run("state" to "failed", "text" to "额度用完了", "said" to "做到一半")))

        assertEquals("工作日 03:10 · 只有 Claude Code、Codex 能做", Texts.schedulePreset(simplify))
        assertEquals(listOf("每周", "每两周", "每三周", "每四周"), (1..4).map { Texts.scheduleWeeks(it) })
        assertEquals("{新提交} 会换成上次以来的提交，没有新提交这一次就不开会话", Texts.schedulePromptNote(simplify.prompt("claude") ?: "", "claude"))
        assertTrue(Texts.schedulePromptNote(" /simplify", "codex").orEmpty().startsWith("Codex 不认 / 开头的命令"))
        assertNull(Texts.schedulePromptNote("看一遍", "codex"))
        assertEquals("写一个名字", Texts.scheduleLacks("", "", template = false, place = false, days = false))
        assertEquals("选择星期几", Texts.scheduleLacks("a", "b", template = true, place = true, days = false))
        assertEquals("名字太长了：41 个字（最多 40 个）", Texts.scheduleLacks("字".repeat(41), "b", template = true, place = true, days = true))
        assertTrue(Texts.scheduleLacks("a", "字".repeat(4001), template = true, place = true, days = true).orEmpty().startsWith("交给会话的话太长了：4001 个字"))
        val c = ScheduleCandidate("0".repeat(16), "工作", "Ultra", true, null, "本周还剩 37%")
        assertEquals("会用：工作（Ultra），本周还剩 37%" to "其次：工作（Ultra），本周还剩 37%", Texts.scheduleCandidate(c, true) to Texts.scheduleCandidate(c, false))
        assertEquals("会用：一个这台手机看不到的账号", Texts.scheduleCandidate(ScheduleCandidate("", "", null, true, null, ""), true))
        // 没做成的：cca 自己说的原因照它说；不让远程启动的说去哪打开；别的和远程管理一样
        val turn = ScheduleAsk.Turn("a1b2c3d4", true)
        assertEquals("「整理笔记」正在跑", Texts.scheduleFailure(turn, "error", "「整理笔记」正在跑"))
        assertEquals("打开定时任务失败，请稍后再试", Texts.scheduleFailure(turn, "error", ""))
        assertEquals(Texts.scheduleViewOnly, Texts.scheduleFailure(turn, "no_launch", ""))
        assertEquals(Texts.manageFailure(ManageOp.Schedule(turn), "denied", ""), Texts.scheduleFailure(turn, "denied", ""))
    }

    /** 切换到「定时任务」，要列表；关一个；照推荐的加一个，重名的写在那一页上，改了名字就加好了、那一页关掉；删掉 */
    @Test
    fun planningTasks() =
        withModel(Listed()) { model, main ->
            val s = model.state.value
            val (studio, other) = s.peers
            assertTrue("工作室的 Mac mini 有，MacBook Air 的 cca 旧一些", s.hasSchedule(studio) && !s.hasSchedule(other))
            assertTrue(s.scheduleOffered)
            assertEquals(listOf(other.name), s.scheduleMissing)
            runBlocking(main) {
                model.setTab(AppTab.Sessions)
                model.setRemoteMode(RemoteMode.Schedule)
                model.loadSchedule(studio)
            }
            fun shelf() = model.state.value.scheduleShelves.single()
            waitFor("任务的列表") { shelf().takeIf { it.loaded } }
            assertEquals(listOf("简化新代码", "整理待办", "整理笔记", "检查提示词"), shelf().tasks.map { it.item.name })
            assertEquals(listOf(true, true, true, false), shelf().tasks.map { it.item.on })
            assertEquals(ScheduleRunState.Ask, shelf().runs.first().item.state)
            assertEquals("照「简化新代码」加过一个", 1, shelf().added(shelf().presets.first { it.id == "simplify" }))

            // 关掉：马上就照要改成的样子写，那台电脑做完了换成新的一份
            val first = shelf().tasks.first()
            runBlocking(main) { model.schedule(ScheduleAsk.Turn(first.item.id, false), first.peer) }
            assertFalse(model.state.value.scheduleOn(first.item, first.peer))
            waitFor("关掉了") { shelf().tasks.firstOrNull { it.item.id == first.item.id && !it.item.on } }
            assertTrue(waitFor("提示") { model.state.value.toast }.text, "不再自动开始" in model.state.value.toast?.text.orEmpty())

            // 照「文档和代码对一遍」加一个：模板先选上头一个做得了的；没写文件夹的要选项目
            val docs = shelf().presets.first { it.id == "docs" }
            runBlocking(main) { model.newScheduleTask(docs, shelf().peer) }
            val key = model.state.value.scheduleDraft?.key ?: throw AssertionError("没打开「新建定时任务」")
            assertTrue("盖着别的几页", model.state.value.overlaid)
            runBlocking(main) { model.updateScheduleDraft(key) { it.copy(name = "整理待办", dir = it.dir.ifEmpty { "~/Projects/docs" }) } }
            assertNull(model.state.value.scheduleDraft?.lacks)
            runBlocking(main) { model.saveScheduleTask(key) }
            assertEquals("重名的写在那一页上", "已经有叫「整理待办」的定时任务了", waitFor("没加成的原因") { model.state.value.scheduleDraft?.error })
            assertEquals(false, model.state.value.scheduleDraft?.saving)
            runBlocking(main) {
                model.updateScheduleDraft(key) { it.copy(name = docs.name) }
                model.saveScheduleTask(key)
            }
            val added = waitFor("加好了") { shelf().tasks.firstOrNull { it.item.preset == "docs" } }
            assertNull("那一页关掉了", model.state.value.scheduleDraft)
            assertEquals(docs.prompts[added.item.tool], added.item.prompt)
            assertEquals(1, shelf().added(docs))

            runBlocking(main) { model.schedule(ScheduleAsk.Remove(added.item.id), added.peer) }
            waitFor("删掉了") { shelf().takeIf { x -> x.tasks.none { it.item.id == added.item.id } } }
            assertEquals(0, shelf().added(docs))
        }

    /** 一次运行的详情：先是列表里的那一份，再要到全文；不要了先问，不同意什么都没变，同意了那一页上就是没要的样子 */
    @Test
    fun lookingAtARun() =
        withModel(Listed()) { model, main ->
            val p = model.state.value.peers.first()
            runBlocking(main) { model.loadSchedule(p) }
            val row = waitFor("改动还没定的那一次") { model.state.value.scheduleShelves.single().runs.firstOrNull { it.item.decide } }
            assertTrue("列表里的不全、没有交给它的话", row.item.prompt == null)
            runBlocking(main) { model.openScheduleRun(row.item, row.peer) }
            fun page() = model.state.value.scheduleRunFor ?: throw AssertionError("那一页关掉了")
            val key = page().key
            waitFor("全文") { page().run.prompt }
            assertTrue("交给它的话里换成了真的提交", "1a2b3c4..9d8c7b6" in page().run.prompt.orEmpty())
            assertTrue("npm test 212 个全过" in page().run.said && !page().run.more)

            runBlocking(main) { model.schedule(ScheduleAsk.Drop(row.item.id, granted = false), row.peer, key) }
            val ask = waitFor("先问一句") { page().ask }
            assertEquals("删掉这一次的改动吗？", ask.question)
            assertTrue(ask.detail, "3 个文件" in ask.detail && ask.detail.endsWith("删掉以后找不回来。"))
            runBlocking(main) { model.answerScheduleDrop(key, yes = false) }
            assertNull(page().ask)
            assertTrue(page().run.decide)
            runBlocking(main) { model.answerScheduleDrop(key, yes = true) }
            waitFor("没要") { page().run.takeIf { it.fate == ScheduleFate.Dropped } }
            assertFalse(page().run.decide)
            runBlocking(main) { model.closeScheduleRun() }
            assertNull(model.state.value.scheduleRunFor)
        }

    /** 现在就跑：记录里马上有它（在启动），几秒以后会话起来了、接得进去；接进去是它的终端 */
    @Test
    fun runningNow() =
        withModel(Listed()) { model, main ->
            val p = model.state.value.peers.first()
            runBlocking(main) { model.loadSchedule(p) }
            val t = waitFor("任务的列表") { model.state.value.scheduleShelves.single().tasks.firstOrNull() }
            runBlocking(main) { model.schedule(ScheduleAsk.Run(t.item.id), t.peer) }
            val started = waitFor("记录里有它") { model.state.value.scheduleShelves.single().runs.firstOrNull { it.item.live && it.item.manual && it.item.task == t.item.id } }
            assertEquals(ScheduleRunState.Starting, started.item.state)
            assertNull("还没起来", started.item.sid)
            val up = waitFor("起来了") {
                runBlocking(main) { model.fetchSchedule(p) }
                model.state.value.schedules[p.pid]?.run(started.item.id)?.takeIf { it.sid != null }
            }
            assertEquals(ScheduleRunState.Working, up.state)
            runBlocking(main) { model.openScheduleSession(up, p) }
            val term = waitFor("它的终端") { model.state.value.terminal }
            assertEquals(up.sid, term.session.sid)
            assertFalse(term.readOnly)
        }
}
