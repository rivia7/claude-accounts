import Foundation

// 定时任务（PROTOCOL 9.8，要 `hello.schedule`）在 App 里：解码、说法、弹层里填的换成 `cca schedule add|edit` 的选项、命令和同意项，
// 「远程会话」页换到「定时任务」以后什么时候查、改了什么再查、一次运行的详情和它的会话怎么打开。

private let runID = "0c0c0c0c0c0c0c03"
/// 夹具的「现在」（state.json 的 generated_at：周六 17:00，东八区）
private let fixtureNow = 1794042000.0

private var shanghai: Calendar {
    var c = Calendar(identifier: .gregorian)
    c.timeZone = TimeZone(identifier: "Asia/Shanghai") ?? c.timeZone
    return c
}

private func list(_ json: String) -> ScheduleDoc? { try? DocumentDecoder.decode(ScheduleDoc.self, from: Data(json.utf8)) }

@MainActor func scheduleProtocolTests() {
    section("定时任务：cca schedule list|log|pick --json（9.8）、说法、选项、命令、同意项、文件监视")
    check("hello 的 schedule；旧版 cca 没有", fixture("hello.json").flatMap { try? DocumentDecoder.decode(HelloDoc.self, from: $0) }?.schedule == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(tinyHello.utf8)))?.schedule == nil)
    guard let doc = fixture("schedule_list.json").flatMap({ try? DocumentDecoder.decode(ScheduleDoc.self, from: $0) }) else {
        check("夹具 schedule_list.json", false)
        return
    }
    check("夹具：五个任务、八次运行、十七个现成的任务，照值不值得排的先后",
          doc.tasks.map(\.name) == ["简化新代码", "昨天做了什么", "整理待办", "清掉警告", "查依赖和漏洞"] && doc.runs.count == 8 && doc.running == true
          && doc.presets.prefix(3).map(\.id) == ["prompt-audit", "simplify", "docs"] && doc.presets.count == 17)
    guard let done = doc.run(runID) else {
        check("夹具里做完了的那一次", false)
        return
    }
    check("一个任务跑过的，最近的在前", doc.runs(of: "1a2b3c4d").map(\.state) == [.working, .done, .skipped, .done] && doc.task("1a2b3c4d")?.preset == "simplify"
          && done.decide)

    // 说法
    let cal = shanghai
    check("任务的第二行：什么时候、下一次（一周以内写周几，正好一周的写日期）；关着的说已关闭",
          doc.tasks.map { Texts.scheduleWhen($0, now: fixtureNow, calendar: cal) }
          == ["工作日 03:10 · 下一次 周一 03:10", "工作日 08:30 · 下一次 周一 08:30", "每周六 09:00、16:50 · 下一次 11 月 14 日 09:00", "每周二 03:30 · 已关闭",
              "每两周的周六 16:30 · 下一次 11 月 21 日 16:30"],
          "\(doc.tasks.map { Texts.scheduleWhen($0, now: fixtureNow, calendar: cal) })")
    check("下一次：今天、明天写出来，一周以后的写日期", Texts.scheduleNext(fixtureNow + 600, now: fixtureNow, calendar: cal) == "今天 17:10"
          && Texts.scheduleNext(fixtureNow + 11 * 3600, now: fixtureNow, calendar: cal) == "明天 04:00"
          && Texts.scheduleNext(fixtureNow + 8 * 86400, now: fixtureNow, calendar: cal) == "11 月 15 日 17:00",
          "\(Texts.scheduleNext(fixtureNow + 8 * 86400, now: fixtureNow, calendar: cal))")
    let carol = "账号：自动挑，现在会用 carol@example.com（Max），本周的额度 9 小时 20 分后重置，还剩 64%"
    check("用哪个账号：自动挑的写现在会用哪个、为什么，没有能用的说为什么；指定的写名字",
          doc.tasks.map(Texts.scheduleAccount) == [carol, "账号：frank@example.com", carol, carol, "账号：自动挑，现在没有能用的：额度都不够了（「frank@example.com」：5 小时的额度只剩 3%）"],
          "\(doc.tasks.map(Texts.scheduleAccount))")
    check("没起成、过一会儿再试的那一句", doc.tasks[4].retry.map { Texts.scheduleRetry($0, now: fixtureNow, calendar: cal) }
          == "这一次还没开始：额度都不够了（「frank@example.com」：5 小时的额度只剩 3%）。今天 17:10 再试")
    check("运行的第二行：什么时候、哪个账号，手动的说一声", Texts.scheduleRun(doc.runs[0], now: fixtureNow, calendar: cal) == "16:55 · carol@example.com（Max） · 手动运行"
          && Texts.scheduleRun(doc.runs[5], now: fixtureNow, calendar: cal) == "周四 03:10", "\(doc.runs.map { Texts.scheduleRun($0, now: fixtureNow, calendar: cal) })")
    check("运行下面的那一句：在等你、没做成的写为什么，做完了的写它说的头一段", Texts.scheduleSaid(doc.runs[2]) == "要运行 git push origin main"
          && Texts.scheduleSaid(doc.runs[1]) == "上一次停下来在等你"
          && Texts.scheduleSaid(done) == "整理了 3 处，相关的测试都过了：" && Texts.scheduleSaid(doc.runs[0]) == nil)
    check("详情的几行：时间和用了多久、账号和为什么、文件夹、分支和改动", Texts.scheduleFacts(done, now: fixtureNow, calendar: cal) { $0.replacingOccurrences(of: "/Users/me", with: "~") }
          == ["时间：昨天 03:10，用了 9 分钟", "账号：carol@example.com（Max），Claude Code，本周的额度 47 小时后重置，还剩 71%", "文件夹：~/projects/site",
              "分支：cca-schedule/simplify-20261106-0310，改了 3 个文件"], "\(Texts.scheduleFacts(done, now: fixtureNow, calendar: cal) { $0 })")
    let quick = list(#"{"version":1,"kind":"schedule","runs":[{"id":"00000000000000ac","began_epoch":\#(fixtureNow - 3600),"over_epoch":\#(fixtureNow - 3560)}]}"#)?.runs.first
    check("不到一分钟的：数字前面才空一格", quick.map { Texts.scheduleFacts($0, now: fixtureNow, calendar: cal) { $0 } }?.first == "时间：16:00，用了不到 1 分钟",
          "\(quick.map { Texts.scheduleFacts($0, now: fixtureNow, calendar: cal) { $0 } } ?? [])")
    let merged = doc.runs.first { $0.fate == .merged }
    check("改动合并了的写在分支那一行", merged.map { Texts.scheduleFacts($0, now: fixtureNow, calendar: cal) { $0 } }?.last?.hasSuffix("改了 1 个文件，已经合并") == true
          && Texts.scheduleDecide(done).contains("还没有合并到 main"))
    let md = doc.preset("claude-md")
    check("现成的任务：会不会改文件、什么时候跑、还要先做什么", doc.preset("simplify").map { Texts.scheduleEdits($0.edits) } == "会改文件" && doc.preset("prompt-audit")?.edits == false
          && md?.needs != nil && md.map(Texts.schedulePreset)?.hasSuffix(md?.needs ?? "?") == true, "\(md.map(Texts.schedulePreset) ?? "nil")")
    let onlyClaude = doc.presets.first { $0.prompt(.codex) == nil }
    check("只有一部分工具做得了的说是哪种", onlyClaude.map { Texts.schedulePreset($0).contains("只有 ") } ?? true)
    check("话里会换的两处、Codex 不认 / 开头的命令", Texts.schedulePromptNote("/simplify {新提交}", tool: .claude)?.contains("没有新提交这一次就不开会话") == true
          && Texts.schedulePromptNote("看 {last} 以来的", tool: .agy)?.contains("上次运行的时间") == true
          && Texts.schedulePromptNote(" /review", tool: .codex)?.contains("写 $ 加技能的名字") == true && Texts.schedulePromptNote("看一遍", tool: .codex) == nil)

    // 认不出的、缺了的
    let odd = list(#"""
        {"version":1,"kind":"schedule","tasks":[{"name":"没有编号"},{"id":"0a0b0c0d"}],"presets":[{"id":"x"},{}],
         "runs":[{"id":"zz"},{"id":"00000000000000aa","state":"zz_new","open":"zz_new","fate":"zz_new","files":-3},{"id":"00000000000000ab"}]}
        """#)
    check("没有编号的不要，缺了的照默认；认不出的状态当在做，认不出的打开办法不给", odd?.tasks.map(\.name) == ["0a0b0c0d"] && odd?.running == nil
          && odd?.runs.map(\.state.shown) == [.working, .working] && odd?.runs.allSatisfy { $0.open == nil && $0.files == 0 } == true
          && odd?.presets.map(\.name) == ["x"], "\(String(describing: odd))")

    // 几点
    check("HH:MM：看不懂的不要", ScheduleTime("03:10")?.minutes == 190 && ScheduleTime("3:5")?.text == "03:05" && ScheduleTime("24:00") == nil && ScheduleTime("0310") == nil)

    scheduleDraftTests(doc)

    // 命令
    let list = CcaCommand.scheduleList, save = CcaCommand.scheduleSave(task: "1a2b3c4d", options: ["--name", "x"])
    check("命令", list.arguments == ["schedule", "list", "--json"] && CcaCommand.scheduleLog(run: runID).arguments == ["schedule", "log", runID, "--json"]
          && CcaCommand.schedulePick(.template("1a2b3c4d"), account: nil).arguments == ["schedule", "pick", "1a2b3c4d", "--json"]
          && CcaCommand.schedulePick(.tool(.codex), account: "frank-example-com-2b3c4d").arguments == ["schedule", "pick", "--tool", "codex", "--account", "frank-example-com-2b3c4d", "--json"]
          && CcaCommand.scheduleSave(task: nil, options: ["--preset", "docs"]).arguments == ["schedule", "add", "--preset", "docs"] && save.arguments == ["schedule", "edit", "1a2b3c4d", "--name", "x"]
          && CcaCommand.scheduleSwitch(task: "1a2b3c4d", on: false).arguments == ["schedule", "off", "1a2b3c4d"] && CcaCommand.scheduleRemove(task: "1a2b3c4d").arguments == ["schedule", "rm", "1a2b3c4d"]
          && CcaCommand.scheduleRun(task: "1a2b3c4d").arguments == ["schedule", "run", "1a2b3c4d"] && CcaCommand.scheduleMerge(run: runID).arguments == ["schedule", "merge", runID]
          && CcaCommand.scheduleDrop(run: runID).arguments == ["schedule", "drop", runID])
    check("和工具无关；只读的不排队，改东西的和改模板的排一个队；合并、删分支要跑完", [list, save, .scheduleDrop(run: runID)].allSatisfy { $0.tool == nil && $0.key == nil && !$0.isBackground }
          && list.gate == nil && CcaCommand.scheduleLog(run: runID).gate == nil && save.gate == CcaCommand.remoteTemplateRemove(id: "x").gate && CcaCommand.scheduleRun(task: "x").gate == save.gate
          && !save.runsToCompletion && CcaCommand.scheduleMerge(run: runID).runsToCompletion && CcaCommand.scheduleDrop(run: runID).runsToCompletion
          && CcaCommand.schedulePick(.tool(.claude), account: nil).timeout >= 150)
    let evs = EventLog.parse(fixture("events_schedule_drop.jsonl") ?? Data())
    check("不要改动：先要同意，范围是运行的编号，默认不删", evs.first?.consent?.item == .scheduleDrop && evs.first?.consent?.scope == runID && evs.first?.consent?.defaultYes == false
          && ConsentItem.scheduleDrop.isKnown && ResultCode.scheduleUpdated.isKnown)
    let open = Handoff.scheduleOpen(runID, title: "「简化新代码」的会话")
    check("续接：在选好的终端里 cca schedule open <运行>", open.arguments == ["schedule", "open", runID] && open.staysOpen && !open.systemTerminal && !open.inApp)

    // 文件监视
    let seen = ["remote/schedule/tasks.json", "remote/schedule/runs/\(runID).json", "remote/schedule/runs/x.json", "remote/schedule/runs/\(runID).json.tmp", "remote/schedule/1a2b3c4d.start",
                "remote/schedule/tasks.json.lock", "remote/schedule/runs"].map { CcaWatcher.classify(relative: $0) }
    check("任务、每一次运行的记录变了是 schedule；锁、正在起的标记、临时文件不算", seen == [.schedule, .schedule, nil, nil, nil, nil, nil], "\(seen)")
}

/// 弹层里填的换成选项
@MainActor private func scheduleDraftTests(_ doc: ScheduleDoc) {
    guard let docs = doc.preset("docs"), let audit = doc.preset("prompt-audit"), let site = doc.task("1a2b3c4d") else {
        check("夹具里的现成任务", false)
        return
    }
    let a = ScheduleDraft(preset: docs, dir: "/Users/me/projects/site")
    check("从现成的加：名字、时间照它的；没选会话以前不能存", a.name == docs.name && a.when == docs.when && a.branch && a.account == nil && a.prompt.isEmpty && !a.canSave)
    a.choose(.template("1a2b3c4d"), tool: .claude)
    check("选了会话：话是给这个工具的，能存；没改过的几项不写", a.prompt == docs.prompt(.claude) && a.canSave
          && a.options == ["--preset", "docs", "--template", "1a2b3c4d", "--dir", "/Users/me/projects/site"], "\(a.options)")
    a.account = "carol-example-com-4d5e6f"
    a.choose(.tool(.codex), tool: .codex)
    check("换了工具：没改过的话换成给它的，指定的账号不要了", a.prompt == docs.prompt(.codex) && a.account == nil
          && a.options == ["--preset", "docs", "--tool", "codex", "--dir", "/Users/me/projects/site"], "\(a.options)")
    a.prompt = "  只看 README  "
    a.name = "看 README"
    a.days = [5, 1]
    a.weeks = 2
    a.addTime()
    a.addTime()
    a.account = "frank-example-com-2b3c4d"
    a.branch = false
    a.choose(.template("5e6f7a8b"), tool: .codex, dir: "/Users/me/srv/jobs")
    check("改过的都写；话改过了换会话不动它；模板写好了文件夹的不写 --dir；同一种工具的指定的账号还在", a.place == "/Users/me/srv/jobs" && a.options
          == ["--preset", "docs", "--name", "看 README", "--prompt", "只看 README", "--template", "5e6f7a8b", "--days", "1,5", "--weeks", "2", "--at", "03:30,09:30,15:30",
              "--account", "frank-example-com-2b3c4d", "--branch", "off"], "\(a.options)")

    let b = ScheduleDraft()
    b.choose(.tool(.claude), tool: .claude)
    check("自己写一句：先是每天 03:00；名字、话、文件夹都要填", b.when == ScheduleWhen(days: ScheduleWhen.everyDay, times: ["03:00"], weeks: 1) && !b.canSave)
    b.name = "x"
    b.prompt = "y"
    check("差文件夹时不能存", !b.canSave)
    b.dir = "/x"
    check("填齐了能存：几项都写", b.canSave && b.options == ["--name", "x", "--prompt", "y", "--tool", "claude", "--dir", "/x", "--days", "1,2,3,4,5,6,7", "--weeks", "1", "--at", "03:00"], "\(b.options)")
    b.days = []
    check("一天都没选时不能存", !b.canSave)
    while b.canAddTime { b.addTime() }
    check("一天最多六个时间，不重复；只剩一个时去不掉", b.times.count == ScheduleWhen.timesMax && Set(b.times.map(\.minutes)).count == b.times.count)
    for t in b.times { b.removeTime(t) }
    check("至少留一个时间", b.times.count == 1)

    let c = ScheduleDraft(original: site, preset: doc.preset("simplify"))
    c.choose(.template("1a2b3c4d"), tool: .claude)
    check("改：填好原来的，什么都没动时没有选项", c.canSave && c.options.isEmpty && c.dir == "/Users/me/projects/site" && c.prompt == site.prompt, "\(c.options)")
    c.times[0].minutes = 12 * 60 + 5
    c.branch = false
    check("只写改了的：时间那几项一起写", c.options == ["--days", "1,2,3,4,5", "--weeks", "1", "--at", "12:05", "--branch", "off"], "\(c.options)")
    c.choose(.template("5e6f7a8b"), tool: .codex, dir: "/Users/me/srv/jobs")
    check("换成写好了文件夹的模板：不写 --dir，没改过的话跟着换成给那种工具的",
          c.options.contains("--template") && !c.options.contains("--dir") && c.prompt == doc.preset("simplify")?.prompt(.codex), "\(c.options)")
    c.choose(.template("0a0a0a0a"), tool: .claude)
    check("换成没写文件夹的模板：--dir 一起写", c.options.contains("--dir") && !c.options.contains("--prompt"), "\(c.options)")

    let fixed = ScheduleDraft(original: doc.tasks[1])
    fixed.choose(.template("5e6f7a8b"), tool: .codex, dir: "/Users/me/srv/jobs")
    fixed.account = nil
    check("指定的账号改回自动挑：--account auto", fixed.options == ["--account", "auto"], "\(fixed.options)")
    check("还没选会话时没有要换的话", ScheduleDraft(preset: audit).prompt.isEmpty)
}

/// 测试里会换的几样
private final class ScheduleBox: @unchecked Sendable {
    private let lock = NSLock()
    private var _saveError: String?
    var saveError: String? {
        get { lock.withLock { _saveError } }
        set { lock.withLock { _saveError = newValue } }
    }
}

@MainActor func scheduleModelTests() async {
    section("定时任务在「远程会话」页：换过去才查、加、改、开关、现在运行、删、详情、合并、不要了、续接")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let remote = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }), let templates = fixture("remote_templates.json").map({ String(decoding: $0, as: UTF8.self) }),
          let tasks = fixture("schedule_list.json").map({ String(decoding: $0, as: UTF8.self) }), let one = fixture("schedule_run.json").map({ String(decoding: $0, as: UTF8.self) }),
          let picks = fixture("schedule_pick.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    // 旧版 cca：hello 没有 schedule
    do {
        let old = hello.replacingOccurrences(of: #""schedule": 1, "#, with: "")
        let t = ScriptedTransport { request, _ in
            let a = request.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: old) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["remote", "list"] { return response(0, stdout: remote) }
            if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.remoteView = .schedule
        m.openSchedule()
        m.newScheduleTask()
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 schedule）：这一页照旧是会话，不查、不给加", old != hello && m.remoteAvailable && !m.scheduleAvailable && m.remoteViewShown == .sessions
              && m.sheet == nil && !t.requests.contains { $0.arguments.first == "schedule" })
        m.shutdown()
    }

    let box = ScheduleBox()
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: remote) }
        if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
        guard a.first == "schedule", a.count >= 2 else { return response(0, stdout: SampleDocs.clientUpdates) }
        func said(_ s: String) -> CcaResponse { response(0, [.result(ResultEvent(code: .scheduleUpdated, route: nil, node: nil, port: nil, message: s))]) }
        switch a[1] {
        case "list": return response(0, stdout: tasks)
        case "log": return response(0, stdout: one)
        case "pick": return response(0, stdout: picks)
        case "add", "edit":
            if let e = box.saveError { return response(1, [.fail(FailEvent(code: .error, message: e))]) }
            return said(a[1] == "add" ? "加好了「文档和代码对一遍」" : "改好了")
        case "drop":
            if !request.grants.contains("schedule_drop:\(a[2])") { return response(3, [consentEvent("schedule_drop", a[2], yes: false)]) }
            return said("不要了")
        default: return said("\(a[1]) 好了")
        }
    }
    let prompter = ScriptedPrompter([false, true])
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let prefs = MemoryPrefs()
    let m = makeModel(t, prompter: prompter, prefs: prefs, scheduler: scheduler)
    await m.start()
    func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "schedule" } }
    func settled() -> Bool { !m.remoteBusy && !m.scheduleLoading && !m.remoteLoading }
    m.setMainVisible(true)
    m.selection = .remoteSessions
    _ = await waitUntil { m.remote.doc != nil && m.remoteTemplates.doc != nil && settled() }
    check("看着会话时不查定时任务", m.scheduleAvailable && m.remoteViewShown == .sessions && asked().isEmpty)
    m.remoteView = .schedule
    check("换过去：查一次；记在设置里", await waitUntil { m.schedule.doc != nil && !m.scheduleLoading } && asked() == [["schedule", "list", "--json"]] && m.scheduleVisible
          && prefs.string(forKey: "remote.view") == "schedule", "\(asked())")
    m.watcherFired(.schedule)
    check("到点开始了、做完了（记录变了）：看得见时再查一次，不读 state", await waitUntil { asked().count == 2 && !m.scheduleLoading })
    m.selection = .office
    m.watcherFired(.schedule)
    try? await Task.sleep(nanoseconds: 80_000_000)
    check("看不见时不查", asked().count == 2)
    m.openSchedule()
    check("打开「定时任务」：换到那一页，再查一次", await waitUntil { asked().count == 3 && settled() } && m.scheduleVisible)

    // 加一个
    m.newScheduleTask(m.schedule.doc?.preset("docs"))
    guard case .scheduleTask(let d)? = m.sheet else {
        check("「添加…」打开弹层", false)
        m.shutdown()
        return
    }
    check("会话先选第一个用得了的模板；用不了的（文件夹没有了）不列", d.session == .template("1a2b3c4d") && d.tool == .claude && d.preset?.id == "docs"
          && m.scheduleTemplates(d.preset).map(\.id) == ["1a2b3c4d", "5e6f7a8b"] && m.scheduleTemplates(keep: "9c0d1e2f").count == 3 && m.scheduleTools(d.preset) == [.claude, .codex])
    m.hooks.chooseScheduleDirectory = { _ in "/Users/me/projects/docs" }
    m.chooseScheduleDirectory(d)
    check("选文件夹", await waitUntil { d.dir == "/Users/me/projects/docs" } && d.canSave)
    m.loadSchedulePicks(d)
    check("看看会用哪个：照选好的会话问，能用的在前面", await waitUntil { d.picks != nil && !d.picksLoading } && asked().last == ["schedule", "pick", "1a2b3c4d", "--json"]
          && d.picks?.accounts.map(\.usable) == [true, true, false, false]
          && d.picks.map { Texts.scheduleCandidate($0.accounts[0], first: true) } == "会用：carol@example.com（Max），本周的额度 9 小时 20 分后重置，还剩 64%")
    m.chooseScheduleSession(d, .template("5e6f7a8b"))
    check("换了会话：查过的不算了；写好了文件夹的模板用它自己的", d.picks == nil && d.tool == .codex && d.place == "/Users/me/srv/jobs")
    m.chooseScheduleSession(d, .template("1a2b3c4d"))
    box.saveError = "已经有叫「文档和代码对一遍」的定时任务了"
    m.saveScheduleTask(d)
    check("cca 说不行：原因写在弹层里，接着改", await waitUntil { !d.saving && d.error != nil } && d.error == box.saveError && m.sheet == .scheduleTask(d)
          && asked().last == ["schedule", "add", "--preset", "docs", "--template", "1a2b3c4d", "--dir", "/Users/me/projects/docs"], "\(asked().suffix(2))")
    box.saveError = nil
    var n = asked().count
    m.saveScheduleTask(d)
    check("存好了：弹层关上，说 cca 说的那句话，再查一次", await waitUntil { m.sheet == nil && settled() && asked().count >= n + 2 }
          && m.toast?.text == "加好了「文档和代码对一遍」" && asked().last == ["schedule", "list", "--json"], "\(asked().suffix(3))")

    // 改
    guard let task = m.schedule.doc?.task("1a2b3c4d"), let lost = m.schedule.doc?.task("4d5e6f7a"), let run = m.schedule.doc?.run(runID), let live = m.schedule.doc?.runs.first else {
        check("夹具里的任务和运行", false)
        m.shutdown()
        return
    }
    m.editScheduleTask(task)
    n = asked().count
    if case .scheduleTask(let e)? = m.sheet {
        m.saveScheduleTask(e)
        check("什么都没改：关掉就行，不调命令", m.sheet == nil && asked().count == n)
    } else {
        check("「修改…」打开弹层", false)
    }
    m.editScheduleTask(lost)
    if case .scheduleTask(let e)? = m.sheet {
        check("改用不了的任务：模板还列着，账号、时间照原来的", e.session == .template("9c0d1e2f") && e.place == "/Users/me/notes" && e.days == [2])
        e.name = "清警告"
        m.saveScheduleTask(e)
        check("只写改了的", await waitUntil { m.sheet == nil && settled() } && asked().contains(["schedule", "edit", "4d5e6f7a", "--name", "清警告"]), "\(asked().suffix(3))")
    } else {
        check("改用不了的任务：弹层", false)
    }

    // 开关、现在运行、删掉
    for (what, act) in [(["off", "1a2b3c4d"], { m.setScheduleTask(task, on: false) }), (["run", "1a2b3c4d"], { m.runScheduleTask(task) }), (["rm", "4d5e6f7a"], { m.removeScheduleTask(lost) }),
                        (["merge", runID], { m.mergeSchedule(run) })] as [([String], () -> Void)] {
        n = asked().count
        act()
        check("cca schedule \(what[0])：不用同意，说 cca 说的那句话，再查一次", await waitUntil { settled() && asked().count >= n + 2 } && asked()[n] == ["schedule"] + what
              && prompter.asked.isEmpty && m.toast?.text == "\(what[0]) 好了", "\(asked().suffix(3)) \(String(describing: m.toast))")
    }

    // 详情：列表里的先显示着，再要全文；不要改动先要同意
    m.openScheduleRun(run)
    guard case .scheduleRun(let r)? = m.sheet else {
        check("「详情」打开弹层", false)
        m.shutdown()
        return
    }
    check("详情：要一次全文", await waitUntil { !r.loading && !r.run.more } && asked().last == ["schedule", "log", runID, "--json"] && r.run.said.contains("212 个全过") && r.error == nil)
    n = asked().count
    m.watcherFired(.schedule)
    check("记录变了：开着的详情再要一次，列表也再查一次", await waitUntil { asked().count >= n + 2 && !r.loading && settled() } && asked().dropFirst(n).contains(["schedule", "log", runID, "--json"]))
    n = asked().count
    m.dropSchedule(run)
    check("不要了：cca 先要同意，不同意就不删", await waitUntil { settled() && prompter.asked.count == 1 && asked().count >= n + 2 } && prompter.asked.last?.scope == runID
          && asked().dropFirst(n).filter { $0[1] == "drop" }.count == 1, "\(asked().suffix(4))")
    m.dropSchedule(run)
    check("同意了才删，详情跟着再要一次", await waitUntil { settled() && prompter.asked.count == 2 && m.toast?.text == "不要了" }
          && t.requests.last { $0.arguments == ["schedule", "drop", runID] }?.grants == ["schedule_drop:\(runID)"] && m.sheet == .scheduleRun(r))

    // 会话：还开着的在这一页里接入，结束了的交给终端续接
    m.openScheduleSession(live)
    check("还开着的：在这一页里接入它的会话（照编号认），弹层关上", m.sheet == nil && m.remoteTerminals.map(\.session.id) == [live.sid ?? ""] && !m.scheduleVisible)
    m.closeAllRemoteTerminals()
    m.shutdown()

    // 演示数据
    let demo = makeModel(fixtureTransport())
    await demo.start()
    demo.setMainVisible(true)
    demo.openSchedule()
    check("演示数据：任务、运行、现成的任务都有", await waitUntil { demo.schedule.doc?.tasks.count == 5 && demo.schedule.doc?.runs.count == 8 && demo.schedule.doc?.presets.count == 17 })
    if let t = demo.schedule.doc?.tasks.first { demo.setScheduleTask(t, on: false) }
    check("演示数据：改东西说没有真的改", await waitUntil { demo.toast?.text == "演示数据：没有真的改" }, "\(String(describing: demo.toast))")
    demo.openScheduleSession(run)
    check("结束了的会话：在终端里 cca schedule open <运行>（演示模式不开终端）", demo.remoteTerminals.isEmpty && demo.toast?.text.contains("cca schedule open \(runID)") == true, "\(String(describing: demo.toast))")
    demo.shutdown()
}
