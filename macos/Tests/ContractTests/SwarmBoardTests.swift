import Foundation

// 多账号协作的看板和判别器（PROTOCOL 9.6 的 `swarm board`、`swarm route`，1 的看板文件）在 App 里：解码、说法、命令、看板文件的盯法、
// 「看板」「判别器…」两个弹层。

private let boardSwarm = "0a1b2c3d4e5f6a7b"

func swarmBoardProtocolTests() {
    section("多账号协作的看板、判别器：解码（9.6）、说法、命令、看板文件（1）")
    guard let bd = fixture("swarm_board.json"), let board = try? DocumentDecoder.decode(SwarmBoardDoc.self, from: bd),
          let ed = fixture("swarm_board_entry.json"), let entry = try? DocumentDecoder.decode(SwarmBoardEntryDoc.self, from: ed),
          let rd = fixture("swarm_route.json"), let route = try? DocumentDecoder.decode(SwarmRouteDoc.self, from: rd),
          let ld = fixture("swarm_list.json"), let list = try? DocumentDecoder.decode(SwarmsDoc.self, from: ld) else {
        check("夹具 swarm_board.json、swarm_board_entry.json、swarm_route.json、swarm_list.json", false)
        return
    }
    let live = list.swarm(boardSwarm)
    check("swarm list：看板最新的编号、看板文件；队员的模型、类（空字符串是 nil）",
          live?.board == 9 && live?.boardFile == "/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board.jsonl" && list.swarms.first?.board == 0
          && live?.workers.map(\.model) == ["gpt-6.2-sol", "opus", nil] && live?.workers.map(\.kind) == [.code, .code, .text]
          && list.swarms.first?.workers.first?.kind == nil && list.swarms.first?.workers.first?.model == nil)
    let old = try? DocumentDecoder.decode(SwarmsDoc.self, from: Data(#"""
        {"version":1,"kind":"swarms","swarms":[{"id":"0123456789abcdef","dir":"/a","board":"x","board_file":"board.jsonl","workers":[{"name":"w","model":7}]}]}
        """#.utf8))
    check("没有这几项、样子不对的：看板是 0、看板文件不是绝对路径的不认、模型是 nil", old?.swarms.first.map { s in
        s.board == 0 && s.boardFile == nil && s.workers.first?.model == nil && s.workers.first?.kind == nil
    } == true, String(describing: old))

    // 看板
    check("看板：编号照先后，最新的是 9，没有更早的", board.id == boardSwarm && board.latest == 9 && board.more == 0 && board.entries.map(\.n) == Array(1...9))
    let e1 = board.entries.first, e8 = board.entries.first { $0.n == 8 }, e9 = board.entries.last
    check("一条：谁、工具、模型、是什么、给谁、另存了全文", e8?.by == "api" && e8?.tool == .codex && e8?.model == "gpt-6.2-sol" && e8?.kind == .result
          && e8?.to == nil && e8?.full == true && e9?.byLead == true && e9?.to == "ui" && e9?.model == nil && e1?.kind == .route && e1?.full == false)
    check("说法：判别器的、领队的、队员的（cca 给的叫法）；派活、结果、建议、留言（认不出的当留言）；给领队的写「领队」",
          e1.map(Texts.swarmBoardWho) == "判别器" && e9.map(Texts.swarmBoardWho) == "领队" && e8.map(Texts.swarmBoardWho) == "api（Codex · gpt-6.2-sol）"
          && [SwarmBoardKind.task, .result, .route, .post, SwarmBoardKind(rawValue: "zz")].map(Texts.swarmBoardKind) == ["派活", "结果", "建议", "留言", "留言"]
          && Texts.swarmBoardTo("lead") == "领队" && Texts.swarmBoardTo("ui") == "ui" && Texts.swarmBoardMore(3) == "更早的 3 条没显示")
    check("一条的全文：包着一层（kind 是 swarm_board_entry），全文有换行", entry.id == boardSwarm && entry.entry?.n == 8
          && entry.entry?.fullText?.contains("\n- src/error.rs") == true && entry.entry?.kind == .result && board.entries.allSatisfy { $0.fullText == nil })
    check("一条自己的 kind 不当文档的 kind：没包着的一条不认", (try? DocumentDecoder.decode(SwarmBoardEntryDoc.self,
          from: Data(#"{"n":1,"kind":"result","text":"x"}"#.utf8))) == nil
          && (try? DocumentDecoder.decode(SwarmBoardDoc.self, from: Data(#"{"version":1,"kind":"swarms","entries":[]}"#.utf8))) == nil)
    let odd = try? DocumentDecoder.decode(SwarmBoardDoc.self, from: Data(#"""
        {"version":1,"kind":"swarm_board","id":"0a1b2c3d4e5f6a7b","latest":2,"more":-3,"entries":[
         {"n":3,"by":"w1","kind":"zz_new","text":"a\u0007b","full":"yes"},{"n":0,"by":"lead","kind":"post","text":"x"},{"by":"lead","text":"no number"},
         {"n":1,"by":"lead","tool":"","model":"","kind":"task","to":"","text":"t"},7]}
        """#.utf8))
    check("样子不对的：没编号、编号不到 1 的去掉，照编号排，latest 不比最后一条小，more 不为负；认不出的种类当留言，控制字符去掉，空的当没有",
          odd?.entries.map(\.n) == [1, 3] && odd?.latest == 3 && odd?.more == 0 && odd?.entries.last?.kind.shown == .post
          && odd?.entries.last?.full == false && odd?.entries.last?.text.contains("\u{7}") == false && odd?.entries.first?.tool == nil
          && odd?.entries.first?.to == nil && odd?.entries.first?.model == nil && odd?.entries.first?.who == "lead", String(describing: odd))

    // 判别器的偏好表
    check("偏好表：六类照先后，用户改过的，默认的哪天定的，没设外部判别器，能选的模型", route.custom && route.defaultSince == "2026-12-10" && !route.judge
          && route.shownKinds.map(\.kind) == SwarmKind.allKnown && route.kind(.code)?.models.map(\.spec) == ["claude:fable", "claude:opus"]
          && route.kind(.research)?.models.isEmpty == true && route.choices.count == 17 && route.kind(.text)?.text == "纯文字（写、改、翻译、总结、抽取）")
    check("说法", Texts.swarmRouteWhose(route) == "你改过的" && Texts.swarmRouteModels(route.kind(.code)?.models ?? []) == "Claude Code · Fable、Claude Code · Opus"
          && Texts.swarmRouteModels([]) == "不排先后"
          && Texts.swarmRouteWhose(SwarmRouteDoc(custom: false, defaultSince: "2026-12-10", judge: false, kinds: [], choices: [])) == "cca 默认的（2026-12-10 定的）"
          && Texts.swarmRouteWhose(SwarmRouteDoc(custom: false, defaultSince: nil, judge: true, kinds: [], choices: [])) == "cca 默认的")
    let rodd = try? DocumentDecoder.decode(SwarmRouteDoc.self, from: Data(#"""
        {"version":1,"kind":"swarm_route","custom":"yes","judge":1,"kinds":[{"kind":"zz_new","text":"x","models":[]},
          {"kind":"code","text":"t","models":[{"tool":"claude","model":"fable"},{"tool":"claude"},{"model":"x"},{"tool":"codex","model":"-x"},
           {"tool":"codex","model":"a,b"}]}],
         "choices":[{"tool":"zz","model":"m","label":42}]}
        """#.utf8))
    check("样子不对的：认不出的类留着但不列；没工具、没模型、模型名用不了的去掉；没 label 的照模型名；类型不对的往保守的方向取",
          rodd?.kinds.count == 2 && rodd?.shownKinds.map(\.kind) == [.code] && rodd?.kind(.code)?.models.map(\.label) == ["fable"]
          && rodd?.custom == false && rodd?.judge == false && rodd?.choices.first?.tool.isKnown == false && rodd?.choices.first?.label == "m",
          String(describing: rodd))
    check("模型名能不能交给 cca（同 cca 的 model_ok，另外不能带逗号）", SwarmRouteChoice.modelOK("gemini-4-carbon") && SwarmRouteChoice.modelOK("claude-opus-5-5[1m]")
          && !SwarmRouteChoice.modelOK("") && !SwarmRouteChoice.modelOK("-x") && !SwarmRouteChoice.modelOK("a,b") && !SwarmRouteChoice.modelOK(" a")
          && !SwarmRouteChoice.modelOK("a\u{7}") && !SwarmRouteChoice.modelOK(String(repeating: "a", count: 65)) && SwarmRouteChoice.max == 8)

    // 命令
    let set = CcaCommand.swarmRouteSet(kind: "review", models: ["codex:gpt-6.2-sol", "claude:opus"]), none = CcaCommand.swarmRouteSet(kind: "review", models: [])
    let all: [CcaCommand] = [.swarmBoard(id: boardSwarm), .swarmBoardEntry(id: boardSwarm, n: 1), .swarmRoute, set, .swarmRouteReset]
    check("命令：swarm board <编号> --json、--entry N、route --show --json、--set 类 a,b（空的不写模型）、--reset；只读的不占闸门，改的一个接一个",
          CcaCommand.swarmBoard(id: boardSwarm).arguments == ["swarm", "board", boardSwarm, "--json"]
          && CcaCommand.swarmBoardEntry(id: boardSwarm, n: 8).arguments == ["swarm", "board", boardSwarm, "--entry", "8", "--json"]
          && CcaCommand.swarmRoute.arguments == ["swarm", "route", "--show", "--json"]
          && set.arguments == ["swarm", "route", "--set", "review", "codex:gpt-6.2-sol,claude:opus"] && none.arguments == ["swarm", "route", "--set", "review"]
          && CcaCommand.swarmRouteReset.arguments == ["swarm", "route", "--reset"]
          && CcaCommand.swarmBoard(id: boardSwarm).gate == nil && CcaCommand.swarmRoute.gate == nil && set.gate == "swarm-route"
          && CcaCommand.swarmRouteReset.gate == set.gate
          && all.allSatisfy { $0.timeout == 15 && !$0.runsToCompletion && $0.tool == nil && $0.key == nil && !$0.isBackground })

    // 看板文件
    let homes = ["/Users/me/.cca"]
    let cases: [(String, CcaWatcher.Trigger?)] = [
        ("/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board.jsonl", .swarm),
        ("/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board/8.txt", nil), ("/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board/seen/lead", nil),
        ("/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board.lock", nil), ("/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/swarm.json", nil),
        ("/Users/me/.cca/swarm/0A1B2C3D4E5F6A7B/board.jsonl", nil), ("/Users/me/.cca/swarm/0a1b2c3d/board.jsonl", nil),
        ("/Users/me/.cca/swarm/route-history.jsonl", nil), ("/Users/me/.cca/swarm-route.json", nil),
        ("/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board.jsonl.tmp", nil), ("/Users/me/.cca/x/swarm/0a1b2c3d4e5f6a7b/board.jsonl", nil),
    ]
    let wrong = cases.filter { CcaWatcher.classify(path: $0.0, homes: homes) != $0.1 }.map(\.0)
    check("看板文件：swarm/<16 个小写十六进制字符>/board.jsonl 才算（全文、谁看到哪、锁、协作的记录、判别器的历史不算）；不和读 state 的合并",
          wrong.isEmpty && CcaWatcher.Trigger.swarm.rank < CcaWatcher.Trigger.state.rank, wrong.joined(separator: ", "))
}

/// 换着给的一份输出（测试里改它，transport 的回调照它回）
private final class Box: @unchecked Sendable {
    private let lock = NSLock()
    private var value: String
    init(_ v: String) { value = v }
    var get: String { lock.withLock { value } }
    func set(_ v: String) { lock.withLock { value = v } }
}

/// 看板加一条（n）给的那一份
private func boardWith(_ json: String, adding n: Int) -> String {
    guard var root = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any], var entries = root["entries"] as? [[String: Any]] else { return json }
    entries.append(["n": n, "at_epoch": 1794041600, "by": "ui", "tool": "claude", "model": "opus", "kind": "post", "to": "", "text": "第 \(n) 条",
                    "full": false, "who": "ui（Claude Code · opus）"])
    root["entries"] = entries
    root["latest"] = n
    return String(decoding: (try? JSONSerialization.data(withJSONObject: root)) ?? Data(), as: UTF8.self)
}

@MainActor func swarmBoardModelTests() async {
    section("「看板」「判别器…」两个弹层：要、跟着看板文件刷新、全文，改偏好表、回到默认")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let boardJSON = fixture("swarm_board.json").map({ String(decoding: $0, as: UTF8.self) }),
          let entryJSON = fixture("swarm_board_entry.json").map({ String(decoding: $0, as: UTF8.self) }),
          let routeJSON = fixture("swarm_route.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let board = Box(boardJSON)
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a == ["swarm", "board", boardSwarm, "--json"] { return response(0, stdout: board.get) }
        if a.prefix(4) == ["swarm", "board", boardSwarm, "--entry"] {
            if a.dropFirst(4).first == "8" { return response(0, stdout: entryJSON) }
            return response(1, [.fail(FailEvent(code: FailCode(rawValue: "error"), message: "看板上没有 #\(a.dropFirst(4).first ?? "")"))])
        }
        if a == ["swarm", "route", "--show", "--json"] { return response(0, stdout: routeJSON) }
        if a.prefix(3) == ["swarm", "route", "--set"] {
            if a.count > 4, a[4].contains("haiku") {
                return response(1, [.fail(FailEvent(code: FailCode(rawValue: "error"), message: "认不出 haiku 这个模型：写成「工具:模型」"))])
            }
            return response(0, [.result(ResultEvent(code: .swarmUpdated, route: nil, node: nil, port: nil, message: "判别器的偏好表：review（只读代码（审查、找问题））改好了"))])
        }
        if a == ["swarm", "route", "--reset"] {
            return response(0, [.result(ResultEvent(code: .swarmUpdated, route: nil, node: nil, port: nil, message: "判别器的偏好表回到 cca 默认的了（2026-12-10 定的）"))])
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m = makeModel(t)
    await m.start()
    func asked(_ prefix: [String]) -> [[String]] { t.requests.map(\.arguments).filter { Array($0.prefix(prefix.count)) == prefix } }

    m.openSwarmBoard("nothex")
    check("编号不对的不开", m.sheet == nil)
    m.openSwarmBoard(boardSwarm)
    guard case .swarmBoard(let b)? = m.sheet else {
        check("「看板」打开弹层", false)
        m.shutdown()
        return
    }
    check("打开看板：要一次（cca swarm board <编号> --json）", await waitUntil { b.doc != nil && !b.loading }
          && asked(["swarm", "board"]) == [["swarm", "board", boardSwarm, "--json"]] && b.doc?.entries.count == 9 && b.error == nil && b.swarm == boardSwarm)

    board.set(boardWith(boardJSON, adding: 10))
    m.watcherFired(.swarm)
    check("看板文件变了：开着的看板再要一次（不读 state）", await waitUntil { b.doc?.latest == 10 && !b.loading } && asked(["swarm", "board"]).count == 2)
    let states = t.requests.filter { $0.arguments == ["_gui", "state"] }.count
    board.set(boardWith(boardWith(boardJSON, adding: 10), adding: 11))
    m.watcherFired(.swarm)
    m.watcherFired(.swarm)
    check("要着的时候又变了：要完再要一次，最后一次是最新的", await waitUntil { b.doc?.latest == 11 && !b.loading && !b.again }
          && asked(["swarm", "board"]).count <= 4 && t.requests.filter { $0.arguments == ["_gui", "state"] }.count == states, "\(asked(["swarm", "board"]).count)")

    guard let e8 = b.doc?.entries.first(where: { $0.n == 8 }), let e1 = b.doc?.entries.first else {
        check("看板上的第 1、8 条", false)
        m.shutdown()
        return
    }
    m.toggleSwarmBoardEntry(b, e8)
    check("全文：要 --entry 8，展开", await waitUntil { b.opened[8] != nil && b.fetching.isEmpty }
          && asked(["swarm", "board", boardSwarm, "--entry"]) == [["swarm", "board", boardSwarm, "--entry", "8", "--json"]]
          && b.opened[8]?.hasPrefix("摘要：") == true)
    m.toggleSwarmBoardEntry(b, e8)
    check("再点收起，不再要", b.opened[8] == nil && asked(["swarm", "board", boardSwarm, "--entry"]).count == 1)
    m.toggleSwarmBoardEntry(b, e1)
    try? await Task.sleep(nanoseconds: 100_000_000)
    check("没另存全文的不要", asked(["swarm", "board", boardSwarm, "--entry"]).count == 1 && b.opened[1] == nil)
    var gone = e1
    gone.full = true
    m.toggleSwarmBoardEntry(b, gone)
    check("没要到：原因写在那一条下面", await waitUntil { b.fullErrors[1] != nil && b.fetching.isEmpty } && b.fullErrors[1] == "看板上没有 #1" && b.opened[1] == nil)

    m.dismissSheet()
    let n = asked(["swarm", "board"]).count
    m.watcherFired(.swarm)
    try? await Task.sleep(nanoseconds: 100_000_000)
    check("看板关了：看板文件变了也不要", asked(["swarm", "board"]).count == n && m.sheet == nil)

    // 判别器…
    m.openSwarmRoute()
    guard case .swarmRoute(let d)? = m.sheet else {
        check("「判别器…」打开弹层", false)
        m.shutdown()
        return
    }
    check("打开判别器：要一次偏好表（cca swarm route --show --json）", await waitUntil { d.doc != nil && !d.loading }
          && asked(["swarm", "route"]) == [["swarm", "route", "--show", "--json"]] && d.editing == nil)
    guard let review = d.doc?.kind(.review), let carbon = d.doc?.choices.first(where: { $0.model == "gemini-4-carbon" }),
          let haiku = d.doc?.choices.first(where: { $0.model == "haiku" }) else {
        check("偏好表里的 review、能选的模型", false)
        m.shutdown()
        return
    }
    d.edit(review)
    check("改一类：照现在的先后；没改不能保存；能加的不含已经排上的", d.editing == .review && d.picked == review.models && !d.changed
          && d.addable.count == 15 && !d.addable.contains(review.models[0]) && d.canAdd)
    m.saveSwarmRoute(d)
    try? await Task.sleep(nanoseconds: 100_000_000)
    check("没改：保存不跑命令", asked(["swarm", "route", "--set"]).isEmpty)
    d.move(review.models[1], by: -1)
    d.move(review.models[1], by: -1)
    check("挪前：到头了不动", d.specs == ["claude:opus", "codex:gpt-6.2-sol"] && d.changed)
    d.remove(review.models[0])
    d.add(carbon)
    d.add(carbon)
    check("去掉、加（加过的不重复，加在最后）", d.specs == ["claude:opus", "agy:gemini-4-carbon"])
    for c in d.addable.prefix(10) { d.add(c) }
    check("一类最多排 8 个", d.picked.count == SwarmRouteChoice.max && !d.canAdd)
    d.cancel()
    check("取消：不在改了", d.editing == nil && d.picked.isEmpty)

    d.edit(review)
    d.remove(review.models[1])
    m.saveSwarmRoute(d)
    check("保存：cca swarm route --set review codex:gpt-6.2-sol；做完说 cca 的话、收起，再读一次偏好表",
          await waitUntil { !d.saving && d.editing == nil && asked(["swarm", "route", "--show"]).count == 2 && !d.loading }
          && asked(["swarm", "route", "--set"]) == [["swarm", "route", "--set", "review", "codex:gpt-6.2-sol"]]
          && m.toast?.text.contains("改好了") == true && d.error == nil, "\(asked(["swarm", "route"]))")
    d.edit(review)
    d.picked = []
    m.saveSwarmRoute(d)
    check("一个都不留：不排先后（--set 后面不写模型）", await waitUntil { !d.saving && d.editing == nil }
          && asked(["swarm", "route", "--set"]).last == ["swarm", "route", "--set", "review"])
    d.edit(review)
    d.add(haiku)
    m.saveSwarmRoute(d)
    check("没改成：cca 说的原因写在弹层里，弹层不关、接着改", await waitUntil { !d.saving && d.error != nil }
          && d.error == "认不出 haiku 这个模型：写成「工具:模型」" && m.sheet == .swarmRoute(d) && d.editing == .review
          && asked(["swarm", "route", "--show"]).count == 3, "\(asked(["swarm", "route"]))")
    d.cancel()
    m.resetSwarmRoute(d)
    check("回到默认：cca swarm route --reset，再读一次", await waitUntil { !d.saving && asked(["swarm", "route", "--reset"]).count == 1 && !d.loading }
          && m.toast?.text.contains("默认") == true)
    m.dismissSheet()
    m.shutdown()

    // 旧版 cca（hello 没有 swarm）：不开
    let oldHello = hello.replacingOccurrences(of: #""swarm": 1, "#, with: "")
    let o = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: oldHello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let om = makeModel(o)
    await om.start()
    om.openSwarmBoard(boardSwarm)
    om.openSwarmRoute()
    try? await Task.sleep(nanoseconds: 100_000_000)
    check("旧版 cca：不开看板、判别器，不调 cca swarm", oldHello != hello && om.sheet == nil && !o.requests.contains { $0.arguments.first == "swarm" })
    om.shutdown()

    // 演示模式：夹具
    let demo = makeModel(fixtureTransport())
    await demo.start()
    demo.openSwarmBoard(boardSwarm)
    if case .swarmBoard(let db)? = demo.sheet {
        check("演示模式：看板", await waitUntil { db.doc?.entries.count == 9 })
        if let e = db.doc?.entries.first(where: \.full) {
            demo.toggleSwarmBoardEntry(db, e)
            check("演示模式：全文", await waitUntil { db.opened[e.n] != nil })
        }
    } else {
        check("演示模式里打开「看板」", false)
    }
    demo.openSwarmRoute()
    if case .swarmRoute(let dd)? = demo.sheet {
        check("演示模式：偏好表", await waitUntil { dd.doc?.shownKinds.count == 6 })
        if let k = dd.doc?.kind(.reason) { dd.edit(k) }
        if let c = dd.addable.first { dd.add(c) }
        demo.saveSwarmRoute(dd)
        check("演示模式：保存直接成功（没有真的改）", await waitUntil { !dd.saving && dd.editing == nil } && demo.toast?.text.contains("演示数据") == true)
    } else {
        check("演示模式里打开「判别器…」", false)
    }
    demo.shutdown()
}
