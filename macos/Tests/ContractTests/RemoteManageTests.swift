import Foundation

// 远程管理（PROTOCOL 9.2）：「已配对的机器」里手机那一行的「允许远程管理」——只给手机、要它能看和操作这台 Mac、打开时先同意。
// 手机那头怎么让这台 Mac 做事（启动器替它运行同样的 cca 命令）在 tests/remote_launch.rs 的 a_phone_manages_the_host

private func managedPeer(_ json: String) -> RemotePeer? {
    (try? DocumentDecoder.decode(RemoteDoc.self, from: Data((#"{"version":1,"kind":"remote","sessions":[],"peers":["# + json + "]}").utf8)))?.peers.first
}

private func manageUpdated(_ text: String) -> CcaResponse {
    response(0, [.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: text))])
}

func remoteManageProtocolTests() {
    section("远程管理：命令和文档")
    let pid = String(repeating: "e4", count: 16)
    let on = CcaCommand.remoteManage(peer: pid, on: true), off = CcaCommand.remoteManage(peer: pid, on: false)
    check("允许、不允许远程管理：cca remote allow <配对的 id> manage on|off",
          on.arguments == ["remote", "allow", pid, "manage", "on"] && off.arguments == ["remote", "allow", pid, "manage", "off"])
    let launch = CcaCommand.remoteLaunch(peer: pid, on: true)
    let unpairGate = CcaCommand.remoteUnpair(peer: pid).gate
    func likeLaunch(_ c: CcaCommand) -> Bool {
        guard c.gate != nil, c.gate == unpairGate, !c.runsToCompletion, c.tool == nil, c.key == nil else { return false }
        return c.timeout == launch.timeout && !c.isBackground
    }
    check("和改配对表的几条一个接一个；不是哪个账号的；超时和远程启动的开关一样（改配对表，再装上 / 卸掉后台进程）", likeLaunch(on) && likeLaunch(off))
    check("同意项认识", ConsentItem.remoteManage.isKnown && ConsentItem.remoteManage.rawValue == "remote_manage")
    check("hello 的 remote_manage；3.8.0-beta.6 及更早的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_launch":1,"remote_manage":1}"#.utf8)))?.remoteManage == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_launch":1}"#.utf8)))?.remoteManage == nil)
    let phone = #"{"id":"\#(pid)","name":"我的 iPhone","incoming":"control","shown":true,"web":true"#
    check("peers[].manage：有就照它；旧版 cca 没有、类型不对：当成 false",
          managedPeer(phone + #","manage":true}"#)?.manage == true && managedPeer(phone + "}")?.manage == false
          && managedPeer(phone + #","manage":"yes"}"#)?.manage == false)
    guard let d = fixture("remote_list.json"), let doc = try? DocumentDecoder.decode(RemoteDoc.self, from: d) else {
        check("夹具 remote_list.json", false)
        return
    }
    check("夹具：手机那一行 manage 是 true，电脑的都是 false", doc.peers.filter(\.manage).map(\.id) == [pid] && doc.peers.filter { !$0.web }.allSatisfy { !$0.manage })
}

@MainActor func remoteManageModelTests() async {
    section("远程管理：「允许远程管理」")
    guard let helloData = fixture("hello.json"), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let list = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }),
          let templates = fixture("remote_templates.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let hello = String(decoding: helloData, as: UTF8.self)

    // 旧版 cca（hello 没有 remote_manage）：手机那一行没有这一项，不调这条命令
    do {
        let old = hello.replacingOccurrences(of: #""remote_manage": 1,"#, with: "")
        let t = ScriptedTransport { request, _ in
            let a = request.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: old) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.selection = .remoteSessions
        let got = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
        let phone = m.remote.doc?.peers.first(where: \.web)
        if let phone { m.setRemoteManage(phone, false) }
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 remote_manage）：没有「允许远程管理」，不调 cca remote allow … manage",
              got && old != hello && m.remoteAvailable && m.remoteLaunchAvailable && !m.remoteManageAvailable
              && phone.map { !m.remoteManageOffered($0) } == true && !t.requests.contains { $0.arguments.contains("manage") })
        m.shutdown()
    }

    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
        if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
        if a.count == 5, a.prefix(2) == ["remote", "allow"], a[3] == "manage" {
            if a[4] == "on", !request.grants.contains("remote_manage:" + a[2]) {
                return response(1, [consentEvent("remote_manage", a[2], yes: false), .fail(FailEvent(code: .error, message: "要先同意"))])
            }
            return manageUpdated(a[4] == "on" ? "「备用 iPhone」可以在手机上管理这台机器了" : "「我的 iPhone」不能再在手机上管理这台机器了")
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let prompter = ScriptedPrompter([true])
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let m = makeModel(t, prompter: prompter, scheduler: scheduler)
    await m.start()
    func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "remote" } }
    func settled() -> Bool { !m.remoteBusy && !m.remoteLoading && !m.remoteTemplatesLoading }
    m.setMainVisible(true)
    m.selection = .remoteSessions
    _ = await waitUntil { m.remote.doc != nil && settled() }
    check("cca 有远程管理（hello.remote_manage）", m.remoteManageAvailable)
    guard let doc = m.remote.doc, let phone = doc.peers.first(where: \.web), let mini = doc.peers.first(where: { !$0.web && $0.incoming == .control }),
          let spare = managedPeer(#"{"id":"f5f5f5f5f5f5f5f5f5f5f5f5f5f5f5f5","name":"备用 iPhone","incoming":"control","shown":true,"web":true}"#),
          let viewer = managedPeer(#"{"id":"a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6","name":"只看的 iPhone","incoming":"view","shown":true,"web":true}"#) else {
        check("夹具里有手机、别的机器", false)
        return
    }
    check("只有手机那一行有「允许远程管理」（电脑上的 cca App 只管它自己那一台）；开着的、能开的不拦，只让看的说原因（cca 也这么查）",
          m.remoteManageOffered(phone) && m.remoteManageOffered(spare) && m.remoteManageOffered(viewer) && !m.remoteManageOffered(mini)
          && phone.manage && m.remoteManageBlocked(phone) == nil && m.remoteManageBlocked(spare) == nil
          && m.remoteManageBlocked(viewer)?.contains("查看和操作") == true)
    let n = asked().count
    m.setRemoteManage(phone, true)
    m.setRemoteManage(viewer, true)
    m.setRemoteManage(mini, true)
    check("没变的、拦着的、不是手机的：不调命令", asked().count == n && !m.remoteBusy, "\(asked().suffix(3))")
    m.setRemoteManage(phone, false)
    check("关掉：cca remote allow <配对的 id> manage off，不用同意；做完再查一次列表",
          await waitUntil { settled() && asked().count >= n + 2 } && asked()[n] == ["remote", "allow", phone.id, "manage", "off"] && prompter.asked.isEmpty
          && asked()[(n + 1)...].contains(["remote", "list", "--json"]), "\(asked().suffix(4))")
    check("显示 cca 说的那句话", m.toast?.text.contains("不能再在手机上管理这台机器了") == true, "\(String(describing: m.toast))")
    let on = ["remote", "allow", spare.id, "manage", "on"]
    m.setRemoteManage(spare, true)
    check("打开：cca 先要同意（范围是配对的 id），同意了带着授权重跑",
          await waitUntil { settled() && t.requests.filter { $0.arguments == on }.count == 2 }
          && t.requests.filter { $0.arguments == on }.map(\.grants) == [[], ["remote_manage:" + spare.id]]
          && prompter.asked.map(\.grant) == ["remote_manage:" + spare.id], "\(t.requests.filter { $0.arguments == on }.map(\.grants))")
    check("打开了：显示 cca 说的那句话", m.toast?.text.contains("可以在手机上管理这台机器了") == true, "\(String(describing: m.toast))")
    m.shutdown()
}
