import Foundation

// 多账号协作（PROTOCOL 9.1 的 `swarm`、`turn`，9.6 的 `cca swarm list|stop|clean`）在 App 里：解码、在「远程会话」页按协作分组、
// 命令和同意项、「开协作…」交给终端。

private let swarmID = "0a1b2c3d4e5f6a7b"

/// 32 位的会话 id（十进制数字也是十六进制字符）：后两位就是 n
private func sid(_ n: Int) -> String { String(format: "%032d", n) }

private func sessionsOf(_ rows: String) -> [RemoteSession] {
    let json = "{\"version\":1,\"kind\":\"remote\",\"sessions\":[" + rows + "],\"peers\":[]}"
    return (try? DocumentDecoder.decode(RemoteDoc.self, from: Data(json.utf8)))?.sessions ?? []
}

/// 一行的样子：`s12` 是一个会话，`g13:11,15` 是领队 13 带着队员 11、15 的协作（`g-` 是领队不在列表里）
private func shape(_ r: RemoteRow) -> String {
    switch r {
    case .session(let s):
        return "s" + String(s.id.suffix(2))
    case .swarm(let g):
        let lead: String = g.lead.map { String($0.id.suffix(2)) } ?? "-"
        let workers: [String] = g.workers.map { String($0.id.suffix(2)) }
        return "g\(lead):\(workers.joined(separator: ","))"
    }
}

func swarmProtocolTests() {
    section("多账号协作：会话的 swarm、turn（9.1），cca swarm list --json（9.6），命令、同意项、交给终端")
    check("hello 的 swarm；旧版 cca 没有", fixture("hello.json").flatMap { try? DocumentDecoder.decode(HelloDoc.self, from: $0) }?.swarm == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(tinyHello.utf8)))?.swarm == nil)

    guard let d = fixture("remote_list.json"), let doc = try? DocumentDecoder.decode(RemoteDoc.self, from: d) else {
        check("夹具 remote_list.json", false)
        return
    }
    let tagged = doc.sessions.filter { $0.swarm != nil }
    let lead = tagged.first { $0.swarm?.isLead == true }, workers = tagged.filter { $0.swarm?.isLead == false }
    check("夹具：这台 Mac 上一次协作，一个领队、两个队员（Codex 的 api、Claude Code 的 ui）",
          tagged.count == 3 && tagged.allSatisfy { $0.swarm?.id == swarmID && $0.isLocal } && lead?.swarm?.name == nil && lead?.turn == nil
          && workers.map { $0.swarm?.name } == ["api", "ui"] && workers.map(\.tool) == [.codex, .claude])
    check("队员这一轮：做完了、在等你（都有时间），不是额度用完、没有退出码", workers.map { $0.turn?.state } == [.done, .ask]
          && workers.allSatisfy { $0.turn?.atEpoch != nil && $0.turn?.limit == false && $0.turn?.code == nil })
    check("会话的第二行：领队照样说启动它的终端还开着没有，队员（领队开的、本来没有终端）不说",
          lead.map { Texts.remoteDetail($0, now: 1794042000).contains("启动它的终端仍开着") } == true
          && workers.allSatisfy { !Texts.remoteDetail($0, now: 1794042000).contains("终端") && Texts.remoteDetail($0, now: 1794042000).contains(".cca-swarm/") })
    check("不在协作里的会话：没有 swarm，也没有 turn", doc.sessions.count - tagged.count == 3 && doc.sessions.filter { $0.swarm == nil }.allSatisfy { $0.turn == nil })

    let odd = sessionsOf("""
        {"id":"\(sid(1))","where":"local","swarm":{"id":"0a1b2c3d","role":"worker","name":"x"},"turn":{"state":"done"}},
        {"id":"\(sid(2))","where":"local","swarm":{"id":"\(swarmID)","role":"lead","name":"lead-name"},"turn":{"state":"done","at_epoch":1}},
        {"id":"\(sid(3))","where":"local","swarm":{"id":"\(swarmID)","role":"worker","name":" a\\tb "},"turn":{"state":"failed","at_epoch":1,"limit":true,"code":3}},
        {"id":"\(sid(4))","where":"local","swarm":{"id":"\(swarmID)","role":"worker","name":"w"},"turn":{"state":"done","limit":true,"code":3}},
        {"id":"\(sid(5))","where":"local","swarm":{"id":"\(swarmID)","role":"worker","name":"w2"},"turn":{"state":"ended","code":3}},
        {"id":"\(sid(6))","where":"local","swarm":{"id":"\(swarmID)","role":"zz_new","name":"w3"},"turn":{"state":"zz_new"}},
        {"id":"\(sid(7))","where":"local","turn":{"state":"done"}},
        {"id":"\(sid(8))","where":"local","swarm":"yes"},
        {"id":"\(sid(9))","where":"local","swarm":{"id":"\(swarmID)","role":"worker","name":"w4"},"turn":"done"}
        """)
    check("swarm：编号不是 16 个十六进制字符的、不是对象的当不在协作里（也就不读 turn）；不在协作里的不读 turn",
          odd.count == 9 && odd[0].swarm == nil && odd[0].turn == nil && odd[6].swarm == nil && odd[6].turn == nil && odd[7].swarm == nil,
          String(describing: odd.map(\.swarm)))
    check("领队没有名字、没有 turn（cca 本来就不给）", odd[1].swarm?.isLead == true && odd[1].swarm?.name == nil && odd[1].turn == nil)
    check("队员的名字去掉控制字符；额度用完只在 failed 时算，退出码只在 ended 时有",
          odd[2].swarm?.name == "ab" && odd[2].turn?.limit == true && odd[2].turn?.code == nil
          && odd[3].turn?.limit == false && odd[3].turn?.code == nil && odd[4].turn?.code == 3, String(describing: odd[2].swarm?.name))
    check("不认识的角色当队员（不当领队）、不认识的状态照「在干活」说", odd[5].swarm?.isLead == false && odd[5].turn?.state.isKnown == false
          && odd[5].turn?.state.shown == .working && odd[5].turn.map { Texts.swarmTurn($0.state, limit: $0.limit) } == "在干活")
    check("turn 不是对象：当没有", odd[8].swarm?.name == "w4" && odd[8].turn == nil)

    // 分组：同一次协作放在一起，排在领队的位置；领队不在列表里时排在第一个队员的位置；队员照原来的先后
    let other = "f0e1d2c3b4a59687"
    let mix = sessionsOf("""
        {"id":"\(sid(11))","where":"local","swarm":{"id":"\(swarmID)","role":"worker","name":"api"},"turn":{"state":"done"}},
        {"id":"\(sid(12))","where":"local"},
        {"id":"\(sid(13))","where":"local","swarm":{"id":"\(swarmID)","role":"lead"}},
        {"id":"\(sid(14))","where":"peer","peer":"b1","swarm":{"id":"\(other)","role":"worker","name":"x"},"turn":{"state":"failed","limit":true}},
        {"id":"\(sid(15))","where":"local","swarm":{"id":"\(swarmID)","role":"worker","name":"ui"},"turn":{"state":"ask"}},
        {"id":"\(sid(16))","where":"peer","peer":"b1","swarm":{"id":"\(other)","role":"worker","name":"y"},"turn":{"state":"ask"}}
        """)
    let rows = RemoteRow.rows(mix)
    check("分组：协作排在领队的位置（领队不在时第一个队员的位置），队员照原来的先后", rows.map(shape) == ["s12", "g13:11,15", "g-:14,16"],
          "\(rows.map(shape))")
    check("能拖着排的：不在协作里的会话和领队（队员跟着领队走，领队不在的那一块不能拖）", RemoteRow.movable(rows).map(\.id) == [sid(12), sid(13)])
    check("行的 id 不和会话撞", Set(rows.map(\.id)).count == rows.count && rows[1].id == "swarm:" + swarmID)
    if case .swarm(let mine) = rows[1], case .swarm(let far) = rows[2] {
        check("这台 Mac 上的协作能结束整个协作，别的机器上的不能", mine.isLocal && !far.isLocal && mine.short == "0a1b2c3d")
        check("那一块标题后面的一句：几个队员、几个在等你、额度用完、做完了（0 的不写）",
              Texts.swarmSummary(mine) == "2 个队员 · 1 个在等你 · 1 个做完了" && Texts.swarmSummary(far) == "2 个队员 · 1 个在等你 · 1 个额度用完"
              && Texts.swarmSummary(RemoteSwarmGroup(id: swarmID)) == "还没有队员", Texts.swarmSummary(mine) + " / " + Texts.swarmSummary(far))
    } else {
        check("分组的样子", false)
    }
    let local = RemoteRow.rows(doc.sessions.filter(\.isLocal))
    let group: [RemoteSession] = [lead].compactMap { $0 } + workers
    check("夹具里这台 Mac 上的：一块协作（领队带两个队员）", local.count == 1 && RemoteRow.movable(local).map(\.id) == [lead?.id ?? "-"]
          && local.first.map { row -> Bool in
              guard case .swarm(let g) = row else { return false }
              return ([g.lead].compactMap { $0 } + g.workers).map(\.id) == group.map(\.id)
          } == true, "\(local.map(shape))")

    check("队员状态的说法", Texts.swarmTurn(.starting, limit: false) == "刚起来" && Texts.swarmTurn(.done, limit: true) == "做完了"
          && Texts.swarmTurn(.failed, limit: true) == "额度用完" && Texts.swarmTurn(.failed, limit: false) == "出错了"
          && Texts.swarmTurn(.ended, limit: false, code: 3) == "已退出（3）" && Texts.swarmTurn(.ended, limit: false) == "已退出"
          && Texts.swarmTurn(.stopped, limit: false) == "已结束" && Texts.swarmTurn(.gone, limit: false) == "会话没了"
          && !Texts.swarmTurnHelp(.ask, limit: false).isEmpty && Texts.swarmTurnHelp(.failed, limit: true).contains("额度"))

    // cca swarm list --json
    guard let ld = fixture("swarm_list.json"), let list = try? DocumentDecoder.decode(SwarmsDoc.self, from: ld) else {
        check("夹具 swarm_list.json", false)
        return
    }
    let live = list.swarm(swarmID), past = list.swarms.first
    check("这台 Mac 上的协作：照开的先后，结束了的也在", list.swarms.map(\.id) == ["5e5e5e5e5e5e5e5e", swarmID] && live?.active == true && past?.active == false)
    check("还在的那次：仓库、上限、领队，三个队员（做完了、在等你、被结束了），还在的两个",
          live?.repo == "/Users/me/projects/site" && live?.max == 4 && live?.leadTool == .claude && live?.leadAccount == "工作"
          && live?.workers.map(\.state) == [.done, .ask, .stopped] && live?.liveWorkers.map(\.name) == ["api", "ui"]
          && live?.workers.first?.branch == "swarm/0a1b2c3d/api" && live?.workers.first?.sid == String(repeating: "4b", count: 16))
    check("不在 git 仓库里开的：仓库、分支是 nil（cca 给空字符串），队员在开协作的文件夹里改；额度用完",
          past?.repo == nil && past?.workers.first?.branch == nil && past?.workers.first?.dir == past?.dir
          && past?.workers.first?.limit == true && past?.leadTool == .codex)
    if let live, let since = live.sinceEpoch {
        check("「协作」一节里那一行下面的两句", Texts.swarmLine(live, now: since + 7200) == "领队 工作（Claude Code） · 2 小时前开始 · 最多 4 个队员"
              && Texts.swarmWorkers(live) == "api：Codex frank@example.com，做完了；ui：Claude Code erin@example.com，在等你；docs：Claude Code grace@example.com，已结束",
              Texts.swarmLine(live, now: since + 7200) + " / " + Texts.swarmWorkers(live))
    } else {
        check("夹具里还在的那次协作", false)
    }
    let bare = SwarmEntry(id: swarmID, dir: "/a", repo: nil, active: true, max: 2, sinceEpoch: nil, leadTool: nil, leadAccount: "x", workers: [])
    check("没有队员时说一句", Texts.swarmWorkers(bare) == "领队还没开队员" && Texts.swarmWorkers(SwarmEntry(id: swarmID, dir: "/a", repo: nil, active: false, max: 2,
          sinceEpoch: nil, leadTool: nil, leadAccount: "x", workers: [])) == "没有开过队员" && Texts.swarmLine(bare, now: 0) == "领队 x · 最多 2 个队员")
    let lossy = try? DocumentDecoder.decode(SwarmsDoc.self, from: Data(#"""
        {"version":1,"kind":"swarms","swarms":[{"id":"nothex"},{"id":"0123456789abcdef","dir":"/a","repo":"","active":"yes","max":-1,"lead":{"tool":"zz_new","account":"x"},
         "workers":[{"tool":"claude"},{"name":"w","state":"done","limit":true,"branch":""},{"name":"v","state":"zz_new"}]},7]}
        """#.utf8))
    check("解不出来的协作、没名字的队员去掉，别的照样；类型不对的往保守的方向取", lossy?.swarms.count == 1 && lossy?.swarms.first.map { s in
        !s.active && s.max == 0 && s.repo == nil && s.leadTool?.isKnown == false && s.workers.map(\.name) == ["w", "v"] && !s.workers[0].limit
            && s.workers[0].branch == nil && s.workers[1].state.shown == .working && s.liveWorkers.count == 2
    } == true, String(describing: lossy))
    check("kind 不是 swarms 的不认", (try? DocumentDecoder.decode(SwarmsDoc.self, from: Data(#"{"version":1,"kind":"remote","swarms":[]}"#.utf8))) == nil)

    // 命令、同意项、结果
    let stop = CcaCommand.swarmStop(id: swarmID, worker: nil), one = CcaCommand.swarmStop(id: swarmID, worker: "api"), clean = CcaCommand.swarmClean(id: swarmID)
    check("命令：cca swarm list --json（只读）、stop <编号> [队员]、clean <编号>（和改配对表的几条一个接一个；清理半路不杀）",
          CcaCommand.swarmList.arguments == ["swarm", "list", "--json"] && stop.arguments == ["swarm", "stop", swarmID]
          && one.arguments == ["swarm", "stop", swarmID, "api"] && clean.arguments == ["swarm", "clean", swarmID]
          && CcaCommand.swarmList.gate == nil && stop.gate == CcaCommand.remoteEnd(session: "x").gate && clean.gate == stop.gate
          && !CcaCommand.swarmList.runsToCompletion && !stop.runsToCompletion && clean.runsToCompletion
          && stop.tool == nil && clean.tool == nil && CcaCommand.swarmList.timeout >= 30 && clean.timeout >= stop.timeout)
    check("同意项、结果认识", ConsentItem.swarm.rawValue == "swarm" && ConsentItem.swarmStop.rawValue == "swarm_stop"
          && ConsentItem.swarmClean.rawValue == "swarm_clean" && [ConsentItem.swarm, .swarmStop, .swarmClean].allSatisfy(\.isKnown)
          && ResultCode.swarmUpdated.rawValue == "swarm_updated" && ResultCode.swarmUpdated.isKnown)

    let h = Handoff.swarm(prefix: ["codex"], lead: "frank@example.com", name: "frank", allow: ["agy:x", "claude:bob-example-com-1a2b3c"], max: 3,
                          directory: "/Users/me/p")
    check("开协作交给系统自带的终端：cca codex swarm @领队 --allow 工具:账号的编号,… --max N，在选的文件夹里，领队退出后留在 shell 里",
          h.arguments == ["codex", "swarm", "@frank@example.com", "--allow", "agy:x,claude:bob-example-com-1a2b3c", "--max", "3"]
          && h.directory == "/Users/me/p" && h.staysOpen && h.systemTerminal && !h.inApp && h.title.contains("frank"), "\(h.arguments)")
    check("领队的会话打开并行评审：最后多一个 --review",
          Handoff.swarm(prefix: [], lead: "k", name: "n", allow: ["agy:x"], max: 2, directory: "/", review: true).arguments
              == ["swarm", "@k", "--allow", "agy:x", "--max", "2", "--review"])
}

private final class SwarmSwitch: @unchecked Sendable {
    /// 列表里没有协作的会话、这台 Mac 上没有协作
    var empty = false
}

@MainActor func swarmModelTests() async {
    section("多账号协作在「远程会话」页：跟着会话列表查、结束整个协作或一个队员、清理、开协作…")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let listData = fixture("remote_list.json"),
          let swarms = fixture("swarm_list.json").map({ String(decoding: $0, as: UTF8.self) }),
          var obj = (try? JSONSerialization.jsonObject(with: listData)) as? [String: Any],
          let rows = obj["sessions"] as? [[String: Any]] else {
        check("夹具", false)
        return
    }
    let list = String(decoding: listData, as: UTF8.self)
    obj["sessions"] = rows.filter { $0["swarm"] == nil }
    let plainList = (try? JSONSerialization.data(withJSONObject: obj)).map { String(decoding: $0, as: UTF8.self) } ?? ""
    let noSwarms = #"{"version":1,"kind":"swarms","generated_epoch":1794042000,"swarms":[]}"#
    let noTemplates = #"{"version":1,"kind":"remote_templates","templates":[]}"#

    // 旧版 cca：hello 没有 swarm
    do {
        let old = hello.replacingOccurrences(of: #""swarm": 1, "#, with: "")
        let t = ScriptedTransport { request, _ in
            let a = request.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: old) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            if a == ["remote", "template", "list", "--json"] { return response(0, stdout: noTemplates) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.refreshRemote(manual: true)
        let got = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
        m.stopSwarm(swarmID)
        m.cleanSwarm(swarmID)
        m.newSwarm()
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 swarm）：不查协作、不给结束整个协作、不开协作", old != hello && got && m.remoteAvailable && !m.swarmAvailable
              && m.sheet == nil && !t.requests.contains { $0.arguments.first == "swarm" })
        m.shutdown()
    }

    let sw = SwarmSwitch()
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: sw.empty ? plainList : list) }
        if a == ["remote", "template", "list", "--json"] { return response(0, stdout: noTemplates) }
        if a == ["swarm", "list", "--json"] { return response(0, stdout: sw.empty ? noSwarms : swarms) }
        if a.first == "swarm", a.count >= 3 {
            let item = a[1] == "stop" ? "swarm_stop" : "swarm_clean", scope = a.count > 3 ? "\(a[2]):\(a[3])" : a[2]
            if !request.grants.contains("\(item):\(scope)") { return response(3, [consentEvent(item, scope, yes: item == "swarm_clean")]) }
            let said = a[1] == "stop" ? "协作 0a1b2c3d 结束了：worktree、分支和对话都留着" : "清好了：协作 0a1b2c3d 的记录也删了"
            return response(0, [.result(ResultEvent(code: .swarmUpdated, route: nil, node: nil, port: nil, message: said))])
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let prompter = ScriptedPrompter([true, false, true])
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let m = makeModel(t, prompter: prompter, scheduler: scheduler)
    await m.start()
    func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "swarm" } }
    func lists() -> Int { t.requests.filter { $0.arguments.prefix(2) == ["remote", "list"] }.count }
    check("cca 有协作（hello.swarm）", m.swarmAvailable)
    m.setMainVisible(true)
    m.selection = .remoteSessions
    check("打开这一页：查完会话列表接着查一次协作", await waitUntil { m.swarms.doc != nil && !m.swarmsLoading } && asked() == [["swarm", "list", "--json"]]
          && m.swarms.doc?.swarms.count == 2 && m.swarms.error == nil, "\(asked())")

    m.refreshRemote(manual: false)
    check("定时查列表：有协作时协作也跟着查", await waitUntil { asked().count == 2 && !m.swarmsLoading }, "\(asked())")
    sw.empty = true
    m.refreshRemote(manual: true)
    check("点「刷新」：照样查（这台 Mac 上已经没有协作了）", await waitUntil { asked().count == 3 && !m.swarmsLoading && m.swarms.doc?.swarms.isEmpty == true })
    var n = lists()
    m.refreshRemote(manual: false)
    _ = await waitUntil { lists() > n && !m.remoteLoading }
    try? await Task.sleep(nanoseconds: 150_000_000)
    check("定时查列表：没有协作的会话、上次也没查到协作时不多跑一条命令", lists() > n && asked().count == 3, "\(asked())")
    sw.empty = false
    n = lists()
    m.refreshRemote(manual: false)
    check("列表里又有协作的会话了：接着查协作", await waitUntil { asked().count == 4 && !m.swarmsLoading && m.swarms.doc?.swarms.count == 2 })

    // 结束整个协作：cca 先要同意（swarm_stop，范围是协作的编号），同意了重跑，做完说一句、再查一次列表和协作
    var k = asked().count
    m.stopSwarm(swarmID)
    check("结束整个协作：cca swarm stop <编号>，问了同意（范围是编号）才结束，做完再查一次",
          await waitUntil { !m.remoteBusy && asked().count >= k + 3 && !m.swarmsLoading }
          && Array(asked()[k..<k + 2]) == [["swarm", "stop", swarmID], ["swarm", "stop", swarmID]] && asked().last == ["swarm", "list", "--json"]
          && prompter.asked.last?.item == .swarmStop && prompter.asked.last?.scope == swarmID, "\(asked().suffix(4))")
    check("显示 cca 说的那句话", m.toast?.text.contains("结束了") == true, "\(String(describing: m.toast))")
    k = asked().count
    m.stopSwarm(swarmID, worker: "api")
    _ = await waitUntil { !m.remoteBusy && prompter.asked.count == 2 }
    try? await Task.sleep(nanoseconds: 150_000_000)
    check("结束一个队员：范围是「编号:名字」；不同意就不重跑", prompter.asked.last?.scope == "\(swarmID):api"
          && asked().dropFirst(k).filter { $0.dropFirst().first == "stop" } == [["swarm", "stop", swarmID, "api"]], "\(asked().suffix(3))")
    k = asked().count
    m.cleanSwarm(swarmID)
    check("清理：cca swarm clean <编号>，同意了（swarm_clean）才删，说清了什么", await waitUntil { !m.remoteBusy && asked().count >= k + 3 && !m.swarmsLoading }
          && Array(asked()[k..<k + 2]) == [["swarm", "clean", swarmID], ["swarm", "clean", swarmID]] && prompter.asked.last?.item == .swarmClean
          && m.toast?.text.contains("清好了") == true, "\(asked().suffix(4)) \(String(describing: m.toast))")

    // 开协作…：弹层
    m.newSwarm()
    guard case .swarm(let d)? = m.sheet else {
        check("「开协作…」打开弹层", false)
        m.shutdown()
        return
    }
    let accounts = m.swarmAccounts
    check("领队默认是第一种工具的第一个账号；能当领队的只有 Claude Code、Codex（Antigravity 当不了）；还不能开始",
          d.leadTool == .claude && d.leadKey == "工作(bob@example.com)" && m.swarmLeadTools == [.claude, .codex] && !d.canStart && d.max == SwarmDraft.maxDefault,
          "\(d.leadTool) \(d.leadKey ?? "nil") \(m.swarmLeadTools)")
    guard let bob = accounts.first(where: { $0.key == "工作(bob@example.com)" }), let frank = accounts.first(where: { $0.tool == .codex }),
          let erin = accounts.first(where: { $0.key == "erin@example.com" }) else {
        check("圈给队员的账号", false)
        m.shutdown()
        return
    }
    check("圈给队员的账号：几种工具的都列出来；写法是「工具:账号的编号」（state 里账号的 id）",
          Set(accounts.map(\.tool)) == [.claude, .codex] && SwarmDraft.spec(frank) == "codex:frank-example-com-2b3c4d"
          && SwarmDraft.spec(erin) == "claude:erin-example-com-7a8b9c" && d.isLead(bob) && !d.isLead(erin))
    d.setAllowed(frank, true)
    d.setAllowed(erin, true)
    d.setAllowed(erin, true)
    check("勾上、再勾一次也只算一个", d.allowList == ["claude:erin-example-com-7a8b9c", "codex:frank-example-com-2b3c4d"] && d.isAllowed(frank))
    d.pickLead(frank)
    check("换领队：领队自己的账号不再圈给队员", d.leadTool == .codex && d.leadKey == "frank@example.com" && d.isLead(frank) && !d.isAllowed(frank)
          && d.allowList == ["claude:erin-example-com-7a8b9c"])
    d.setAllowed(erin, false)
    d.dir = "/Users/me/projects/site"
    check("一个账号都没圈：不能开始", !d.canStart)
    d.setAllowed(erin, true)
    check("领队、文件夹选好了，圈了账号：能开始", d.canStart)
    d.max = SwarmDraft.maxLimit + 1
    check("上限超过 8 个、少于 1 个：不能开始", !d.canStart)
    d.max = 0
    check("上限少于 1 个：不能开始", !d.canStart)
    d.max = 3
    check("和 cca 的上限一样", SwarmDraft.maxDefault == 4 && SwarmDraft.maxLimit == 8)
    m.dismissSheet()
    m.shutdown()

    // 演示模式：交给终端的那条命令（演示模式不开终端，提示里说要运行的命令）
    let demo = makeModel(fixtureTransport())
    await demo.start()
    demo.newSwarm()
    if case .swarm(let dd)? = demo.sheet, let e = demo.swarmAccounts.first(where: { $0.key == "erin@example.com" }) {
        dd.setAllowed(e, true)
        dd.dir = "/Users/me/projects/site"
        dd.max = 3
        demo.startSwarm(dd)
        let said = demo.toast?.text ?? ""
        check("在终端里开始：cca swarm @领队 --allow 工具:账号的编号 --max N；弹层关掉", demo.sheet == nil && said.contains("演示模式")
              && said.contains("cca swarm '@工作(bob@example.com)' --allow claude:erin-example-com-7a8b9c --max 3") && !said.contains("--review"), said)
        demo.newSwarm()
        if case .swarm(let dr)? = demo.sheet {
            check("再打开弹层：「并行评审」是关着的", !dr.review)
            dr.setAllowed(e, true)
            dr.dir = "/Users/me/projects/site"
            dr.review = true
            demo.startSwarm(dr)
            check("打开了「并行评审」：多一个 --review", demo.toast?.text.contains("--max 4 --review") == true, demo.toast?.text ?? "")
        } else {
            check("再打开「开协作…」", false)
        }
    } else {
        check("演示模式里打开「开协作…」", false)
    }
    demo.shutdown()
}

/// 模板的「协作」（PROTOCOL 9.4 的 `templates[].swarm`、9.1 的 `peer_launchers[].templates[].swarm`）：解码、说法、弹层、存的时候给 cca 的参数
@MainActor func swarmTemplateTests() async {
    section("模板的「协作」：解码、说法、弹层、存的时候给 cca 的参数，别的机器上的模板")
    guard let td = fixture("remote_templates.json"), let tdoc = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: td),
          let ld = fixture("remote_list.json"), let ldoc = try? DocumentDecoder.decode(RemoteDoc.self, from: ld) else {
        check("夹具 remote_templates.json、remote_list.json", false)
        return
    }
    let queue = tdoc.template("5e6f7a8b")
    check("模板的 swarm：圈给队员的账号（工具:账号的编号）、最多几个队员；没带协作的是 nil",
          queue?.swarm == RemoteTemplateSwarm(allow: ["claude:erin-example-com-7a8b9c", "claude:grace-example-com-0d1e2f"], max: 3)
          && tdoc.templates.filter { $0.id != "5e6f7a8b" }.allSatisfy { $0.swarm == nil })
    let odd = """
        {"version":1,"kind":"remote_templates","templates":[
         {"id":"0a0a0a0a","name":"a","tool":"claude","dir":"/x","args":[],"swarm":{"allow":["claude:x",7],"max":"many"}},
         {"id":"0b0b0b0b","name":"b","tool":"claude","dir":"/x","args":[],"swarm":"yes"},
         {"id":"0c0c0c0c","name":"c","tool":"claude","dir":"/x","args":[],"problem":"no_swarm"}]}
        """
    let o = (try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: Data(odd.utf8)))?.templates ?? []
    check("样子不对的：认得出的照样认（上限不对是默认的 4）；不是对象的当没带协作；no_swarm 认得", o.count == 3
          && o[0].swarm == RemoteTemplateSwarm(allow: ["claude:x"], max: SwarmDraft.maxDefault) && o[1].swarm == nil && o[2].problem == .noSwarm
          && Texts.remoteTemplateProblem(.noSwarm) == "队员的账号都不在了" && RemoteTemplateProblem.allKnown.contains(.noSwarm))
    let peer = ldoc.peerLaunchers.first?.templates.last
    check("别的机器上的模板的 swarm：最多几个队员、那台机器说的账号名字；没有的是 nil",
          peer?.swarm == RemotePeerSwarm(max: 3, accounts: [RemotePeerSwarmAccount(tool: .claude, name: "erin"), RemotePeerSwarmAccount(tool: .agy, name: "grace")])
          && ldoc.peerLaunchers.flatMap(\.templates).filter { $0.id != "4d4d4d4d" }.allSatisfy { $0.swarm == nil } && peer?.id == "4d4d4d4d")
    check("说法：和 cca 的 swarm_text 一样", Texts.templateSwarm(names: ["Claude 工作", "ChatGPT frank"], max: 4) == "协作：队员用 Claude 工作、ChatGPT frank（最多 4 个）"
          && Texts.templateSwarm(names: [], max: 2) == "协作：圈的账号都不在了（最多 2 个）"
          && peer.map { Texts.remotePeerTemplateDetail($0, withAccount: false) }
              == "~/srv/jobs · '看看昨晚失败的任务' · 模型 gpt-6.2-sol · 思考强度 xhigh · 快速模式 开 · 协作：队员用 Claude erin、Gemini grace（最多 3 个）",
          peer.map { Texts.remotePeerTemplateDetail($0, withAccount: false) } ?? "nil")

    // 存的时候给 cca 的参数：--swarm-allow 逗号连起来、--swarm-max，放在参数那一行前面；没带协作的不给
    let save = { (allow: [String]?, max: Int?) in
        CcaCommand.remoteTemplateSave(name: "n", tool: .claude, dir: "/x", argsLine: "-c", replace: nil, swarmAllow: allow, swarmMax: max).arguments
    }
    check("存模板：--swarm-allow a,b --swarm-max 3（在 --args-line 前面）；nil、空的不给",
          save(["claude:a", "codex:b"], 3) == ["remote", "template", "add", "--name", "n", "--tool", "claude", "--dir", "/x", "--swarm-allow", "claude:a,codex:b", "--swarm-max", "3", "--args-line", "-c"]
          && !save(nil, nil).contains("--swarm-allow") && !save([], 3).contains("--swarm-max"), "\(save(["claude:a", "codex:b"], 3))")

    // 弹层
    let d = RemoteTemplateDraft(original: queue, name: "n", tool: .claude, dir: "/x", args: "", swarm: RemoteTemplateSwarm(allow: ["codex:b", "claude:a"], max: 12))
    check("弹层：带着协作的模板打开时开着、圈的账号照原样、上限夹到 1～8", d.swarm && d.swarmAllowList == ["claude:a", "codex:b"] && d.swarmMax == SwarmDraft.maxLimit && d.swarmSaved && d.canSave)
    d.swarmAllow = []
    check("开着协作、一个账号都没圈：存不了", !d.canSave)
    d.tool = .agy
    check("换成 Antigravity：当不了领队，存的时候不带协作（也就不挡着存）", !d.swarmSaved && d.canSave && RemoteTemplateDraft.swarmTools == [.claude, .codex])
    let plain = RemoteTemplateDraft(original: nil, name: "n", tool: .codex, dir: "/x", args: "")
    check("新建的：默认不带协作、上限是 4", !plain.swarm && plain.swarmMax == SwarmDraft.maxDefault && !plain.swarmSaved && plain.canSave)

    // 在 App 里：改一个带协作的模板，存的时候带上；名字照这台 Mac 上的账号说
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let templates = String(decoding: td, as: UTF8.self)
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: String(decoding: ld, as: UTF8.self)) }
        if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
        if a.prefix(3) == ["remote", "template", "add"] {
            return response(0, [.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: "已存好模板「网站：修 bug」"))])
        }
        if a == ["swarm", "list", "--json"] { return response(0, stdout: #"{"version":1,"kind":"swarms","generated_epoch":1,"swarms":[]}"#) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m = makeModel(t)
    await m.start()
    m.refreshRemote(manual: true)
    let loaded = await waitUntil { m.remoteTemplates.doc != nil && !m.remoteLoading }
    guard loaded, let tpl = m.remoteTemplates.doc?.template("5e6f7a8b"), let sw = tpl.swarm else {
        check("查到模板", false)
        m.shutdown()
        return
    }
    let names = sw.allow.compactMap { spec in m.swarmAccounts.first { SwarmDraft.spec($0) == spec }.map { "\(Texts.product($0.tool)) \($0.displayName)" } }
    check("模板那一行：圈的账号照这台 Mac 上的名字说", names.count == 2 && m.remoteTemplateSwarmText(sw) == Texts.templateSwarm(names: names, max: 3)
          && Texts.remoteTemplateDetail(tpl, dir: "~/srv/jobs", swarm: m.remoteTemplateSwarmText(sw)).hasSuffix(" · " + Texts.templateSwarm(names: names, max: 3)),
          m.remoteTemplateSwarmText(sw))
    check("删掉了的账号不算", m.remoteTemplateSwarmText(RemoteTemplateSwarm(allow: ["claude:gone-example-com-000000"], max: 2)) == "协作：圈的账号都不在了（最多 2 个）")
    check("能带协作的工具：cca 认（hello.swarm）、Claude Code 和 Codex", m.remoteTemplateSwarmOffered(.claude) && m.remoteTemplateSwarmOffered(.codex) && !m.remoteTemplateSwarmOffered(.agy))
    m.editRemoteTemplate(tpl)
    guard case .remoteTemplate(let e)? = m.sheet else {
        check("「修改…」打开弹层", false)
        m.shutdown()
        return
    }
    check("修改：协作照模板填好", e.swarm && e.swarmAllowList == sw.allow && e.swarmMax == 3)
    e.swarmMax = 2
    m.saveRemoteTemplate(e)
    let add = { t.requests.map(\.arguments).first { $0.prefix(3) == ["remote", "template", "add"] } }
    check("存：带上 --swarm-allow（照编号排好）、--swarm-max", await waitUntil { add() != nil && m.sheet == nil }
          && add().map { a in a.contains("--swarm-allow") && a[a.firstIndex(of: "--swarm-allow")! + 1] == sw.allow.joined(separator: ",")
              && a[a.firstIndex(of: "--swarm-max")! + 1] == "2" } == true, "\(add() ?? [])")
    m.shutdown()
}
