import Foundation

// 续接以前的会话（PROTOCOL 2.2 的 `resume`、6 的 `cca resume`）：用哪个账号、什么时候要先选一个，在终端里打开的命令。
// cca 那头怎么认会话、文件夹和参数在回归 10f2.resume，手机上续接在 tests/remote_launch.rs、tests/kit/phone.rs

private let sms = "5f3c2a10-8d4e-4b7a-9c21-0e6f1a2b3c4d"

/// `_gui state` 现在回什么（测试中途换）
private final class Box: @unchecked Sendable {
    var value: String
    init(_ value: String) { self.value = value }
}

private func fixtureText(_ name: String) -> String? { fixture(name).map { String(decoding: $0, as: UTF8.self) } }

private func how(_ json: String) -> SessionResume? { try? JSONDecoder().decode(SessionResume.self, from: Data(json.utf8)) }

private func pastSession(_ json: String) -> CostSession? { try? JSONDecoder().decode(CostSession.self, from: Data(json.utf8)) }

func resumeProtocolTests() {
    section("续接会话：文档和命令")
    guard let s = loadFixture(StateDoc.self, "state.json"), let list = s.costSessions, let reviews = s.reviews, list.count == 7, reviews.count == 4 else {
        check("夹具 state.json", false)
        return
    }
    check("用哪个账号：最后用它的那个（用过两个的不一定是金额多的）；评审自己的对话、会话记录没了的续接不了",
          list.map { $0.resume?.account } == ["工作(bob@example.com)", nil, "测试(dave@example.com)", "frank@example.com", nil, nil, nil]
          && list.indices.filter { list[$0].resume == nil } == [1, 6] && list[1].reviewOf != nil && list[6].reviewOf == nil)
    check("要先选一个的说为什么；正在开着的认得出", list[4].resume?.why == .unknown && list[4].resume?.was == nil
          && list[5].resume?.why == .gone && list[5].resume?.was == "heidi@example.com" && list.filter { $0.resume?.running == true }.map(\.id) == [list[3].id])
    check("评审导图里的同一个会话说的一样；用量里没有的也有", reviews.allSatisfy { r in list.first { $0.id == r.id }.map { $0.resume == r.resume } ?? true }
          && reviews[3].resume?.why == .gone && reviews[3].resume?.was == "judy@example.com")
    let bare = [pastSession(#"{"tool":"claude","id":"a","last_epoch":1}"#), pastSession(#"{"tool":"claude","id":"a","last_epoch":1,"resume":null}"#)]
    check("旧版 cca 没有这一项；null 是续接不了", bare.allSatisfy { $0.map { $0.resume == nil } == true })
    let odd = [how(#"{"account":null}"#), how(#"{"account":""}"#), how(#"{"why":"later"}"#)]
    check("没有账号、没说为什么的当认不出；不认识的原因照样要选一个；有账号的不管 why",
          odd.map { $0?.account } == [nil, nil, nil] && odd.map { $0?.why } == [.unknown, .unknown, ResumeWhy(rawValue: "later")]
          && how(#"{"account":"a@example.com","why":"gone","was":"x"}"#).map { $0.why == nil && $0.was == nil && !$0.running } == true)

    check("在终端里续接：cca resume <会话的 id>；换了账号的加 @账号，带并行评审的加 --review；完了留在 shell 里，用选好的终端，文件夹由 cca 定",
          [Handoff.resume(sms, title: ""), .resume(sms, key: "工作(bob@example.com)", title: ""), .resume(sms, key: "k", title: "", review: true)].map(\.arguments)
              == [["resume", sms], ["resume", sms, "@工作(bob@example.com)"], ["resume", sms, "@k", "--review"]]
          && Handoff.resume(sms, title: "").staysOpen && !Handoff.resume(sms, title: "").systemTerminal && Handoff.resume(sms, title: "").directory == nil
          && !Handoff.resume(sms, title: "").inApp && Handoff.resume(sms, title: "").loginAccount == nil)
    check("hello 的 resume；4.2.5 及更早的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"resume":1}"#.utf8)))?.resume == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1}"#.utf8)))?.resume == nil)

    section("续接会话：说法")
    func note(_ json: String, others: Int = 2) -> String? { how(json).flatMap { Texts.resumeNote($0, tool: .codex, others: others) } }
    check("还开着的、没有能选的账号的、要先选一个的各说一句；用原来的账号的不用说（没有别的可换也一样）",
          note(#"{"account":"a","running":true}"#) == "这个会话还开着：关掉它以后才能续接" && note(#"{"account":"a"}"#) == nil
          && note(#"{"account":"a"}"#, others: 0) == nil && note(#"{"why":"gone"}"#, others: 0) == "没有能选的 ChatGPT 账号，添加一个后再续接"
          && note(#"{"why":"gone","was":"judy@example.com"}"#) == "原来的账号 judy@example.com 不在账号列表里了，选一个账号接着它"
          && note(#"{"why":"dropped","was":"judy@example.com"}"#) == "Team 不再分配原来的账号 judy@example.com 了，选一个账号接着它"
          && note(#"{"why":"gone"}"#) == "原来的账号不在账号列表里了，选一个账号接着它"
          && note(#"{"why":"unknown"}"#) == "认不出这个会话原来用的是哪个账号，选一个账号接着它" && note(#"{"why":"later"}"#) == note(#"{"why":"unknown"}"#))
    check("按钮的说明：用哪个账号、在哪个文件夹（不知道的说在终端里）、哪个程序的会话；菜单里原来的那一个",
          Texts.resumeHelp("工作", tool: .claude, directory: "~/work/app") == "用 工作 在 ~/work/app 里接着这个 Claude Code 会话"
          && Texts.resumeHelp("工作", tool: .agy, directory: nil) == "用 工作 在终端里接着这个 Antigravity 会话" && Texts.resumeWith("工作") == "用 工作 续接")
}

@MainActor func resumeModelTests() async {
    section("续接会话：「续接」「换个账号续接」")
    let log = HookLog()
    let m = makeModel(fixtureTransport(), log: log)
    await m.start()
    guard let list = m.state?.costSessions, list.count == 7, let own = list[0].resume, let open = list[3].resume, let gone = list[5].resume,
          let mine = m.account(AccountRef(tool: .claude, key: own.account ?? "")) else {
        check("夹具里有这几个会话", false)
        return
    }
    let other = AccountRef(tool: .claude, key: "carol@example.com")
    /// 续接一下，终端里会运行什么（演示模式：不打开终端，说出那条命令；什么也没做是空的）
    func ran(_ go: () -> Void) -> String {
        let n = log.announced.count
        go()
        return log.announced.dropFirst(n).joined(separator: "|")
    }
    check("cca 能续接（hello.resume）", m.resumeAvailable && mine.can.cli)
    check("用原来的账号：不写是哪个账号，由 cca 认（App 手里的可能旧了）；这一次不记文件夹",
          ran { m.resumeSession(.claude, sms, own) }.contains("cca resume \(sms)）") && m.terminalDirectories.isEmpty, m.toast?.text ?? "")
    check("换一个账号：写明是哪个", ran { m.resumeSession(.claude, sms, own, with: other) }.contains("cca resume \(sms) @carol@example.com）"), m.toast?.text ?? "")
    check("带并行评审：选好了由谁评审的才加 --review", m.sessionReviewer(.claude) != nil
          && ran { m.resumeSession(.claude, sms, own, review: true) }.contains("cca resume \(sms) --review）")
          && ran { m.resumeSession(.claude, sms, own, with: other, review: true) }.contains("@carol@example.com --review）"), m.toast?.text ?? "")
    check("原来的账号没了：没选的不打开，选了的打开", ran { m.resumeSession(.claude, list[5].sessionID, gone) }.isEmpty
          && ran { m.resumeSession(.claude, list[5].sessionID, gone, with: other) }.contains("@carol@example.com"))
    check("还开着的不打开；选的账号不在了也不打开", ran { m.resumeSession(.codex, list[3].sessionID, open) }.isEmpty
          && ran { m.resumeSession(.claude, sms, own, with: AccountRef(tool: .claude, key: "nobody@example.com")) }.isEmpty)
    let keys = m.accounts(.claude).map(\.key)
    check("能换成的：这种工具的账号去掉原来的那个，第三方 API 账号也在；要先选一个的是全部", keys.count > 2
          && m.resumeAccounts(.claude, own).map(\.key) == keys.filter { $0 != own.account } && m.resumeAccounts(.claude, own).contains { $0.isAPI }
          && m.resumeAccounts(.claude, gone).map(\.key) == keys && m.resumeAccounts(.codex, open).isEmpty)
    m.shutdown()
}

/// Team 不再分配、还没定删除还是保留的账号：原来用它的要先选一个（cca 的 why 是 dropped），能选的里也没有它；定了保留的照旧能选
@MainActor func resumeDroppedTests() async {
    section("续接会话：Team 不再分配的账号")
    guard let hello = fixtureText("hello.json"), let state = fixtureText("state.json") else {
        check("夹具", false)
        return
    }
    let carol = "carol@example.com"
    /// 夹具里的 Claude 账号，照 dropped 说的几个标成 Team 不再分配的
    func marked(_ dropped: Set<String>) -> String {
        guard var doc = (try? JSONSerialization.jsonObject(with: Data(state.utf8))) as? [String: Any], var tools = doc["tools"] as? [[String: Any]],
              let accounts = tools[0]["accounts"] as? [[String: Any]] else { return "" }
        tools[0]["accounts"] = accounts.map { a -> [String: Any] in
            guard dropped.contains(a["key"] as? String ?? "") else { return a }
            return a.merging(["team_dropped": ["team": "ab12", "name": "书房组"]]) { $1 }
        }
        doc["tools"] = tools
        return (try? JSONSerialization.data(withJSONObject: doc)).map { String(decoding: $0, as: UTF8.self) } ?? ""
    }
    let box = Box(marked([carol]))
    let t = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: box.value) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m = makeModel(t)
    await m.start()
    guard let gone = how(#"{"why":"dropped","was":"\#(carol)"}"#), let own = m.state?.costSessions?.first?.resume else {
        check("夹具里有会话", false)
        return
    }
    let all = m.accounts(.claude).map(\.key)
    func offered(_ r: SessionResume) -> [String] { m.resumeAccounts(.claude, r).map(\.key) }
    check("还没定的：换个账号、选一个账号里都不列它", all.contains(carol) && m.droppedAccounts.map(\.key) == [carol]
          && offered(gone) == all.filter { $0 != carol } && offered(own) == all.filter { $0 != carol && $0 != own.account })
    box.value = marked(Set(all))
    await m.loadState()
    check("只剩这样的账号：说没有能选的", offered(gone).isEmpty
          && Texts.resumeNote(gone, tool: .claude, others: offered(gone).count) == "没有能选的 Claude 账号，添加一个后再续接")
    box.value = state
    await m.loadState()
    check("定了保留的照旧能选", offered(gone) == all && offered(own).contains(carol))
    m.shutdown()
}

/// 旧版 cca（hello 没有 resume）：没有「续接」
@MainActor func resumeOldCcaTests() async {
    section("续接会话：旧版 cca")
    guard let hello = fixtureText("hello.json"), let state = fixtureText("state.json") else {
        check("夹具", false)
        return
    }
    let old = hello.replacingOccurrences(of: #""resume": 1,"#, with: "")
    let t = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: old) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let log = HookLog()
    let m = makeModel(t, log: log)
    await m.start()
    let s = m.state?.costSessions?.first
    if let s, let r = s.resume { m.resumeSession(s.tool, s.sessionID, r) }
    check("旧版 cca（hello 没有 resume）：不续接", old != hello && s?.resume != nil && !m.resumeAvailable && log.announced.isEmpty)
    m.shutdown()
}
