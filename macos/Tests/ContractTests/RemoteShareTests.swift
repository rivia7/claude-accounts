import Foundation

// 会话共享（PROTOCOL 9.7、9.1 的 can_share / shares / shared、1 的 remote/share/shares.json）在 App 里：解码、说法、命令，「共享…」弹层，
// 会话底下那一行的「停止共享」，别人共享给这台 Mac 的那一组的「不再显示」。

private let shareSid = String(repeating: "3a", count: 16)
private let teamShare = String(repeating: "a7", count: 16), guestShare = String(repeating: "b8", count: 16), waitingShare = String(repeating: "f7", count: 16)
private let homeMini = "1f2e3d4c5b6a7988", buildMac = "2a3b4c5d6e7f8091", labServer = "3c4d5e6f708192a3"

private func remoteDoc(_ sessions: String) -> RemoteDoc? {
    try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","sessions":[\#(sessions)],"peers":[]}"#.utf8))
}

func remoteShareProtocolTests() {
    section("会话共享：解码（9.1、9.7）、说法、命令、文件（1）")
    guard let ld = fixture("remote_list.json"), let list = try? DocumentDecoder.decode(RemoteDoc.self, from: ld),
          let sd = fixture("remote_share.json"), let share = try? DocumentDecoder.decode(RemoteShareDoc.self, from: sd) else {
        check("夹具 remote_list.json、remote_share.json", false)
        return
    }
    let mine = list.session(shareSid)
    check("这台 Mac 上的会话：共享得了、共享给了谁（一台设备、一个打开了的链接、一个还没人打开的），不是别人共享来的",
          mine?.canShare == true && mine?.shared == nil && mine?.shares.map(\.id) == [teamShare, guestShare, waitingShare]
          && mine?.shares.map(\.kind) == [.team, .link, .link] && mine?.shares.map(\.access) == [.control, .view, .view]
          && mine?.shares.map(\.waiting) == [false, false, true] && mine?.shares.map(\.watching) == [true, false, false]
          && mine?.shares.first?.member == homeMini && mine?.shares.first?.untilEpoch == nil && mine?.shares.last?.untilEpoch == 1794042480)
    let lent = list.sessions.filter { $0.shared != nil }
    check("别人共享给这台 Mac 的：谁的机器、怎么来的、到什么时候；打开链接来的只看、不是哪个 Team 的；都不能再从这里共享出去",
          lent.map(\.machine) == ["build-mac", "lucy-laptop"] && lent.map(\.shared?.kind) == [.team, .link] && lent.map(\.shared?.untilEpoch) == [nil, 1794045600]
          && lent.map(\.access) == [.control, .view] && lent.last?.team == nil && lent.first?.team != nil && lent.allSatisfy { !$0.canShare && $0.shares.isEmpty && !$0.isLocal })
    let old = remoteDoc(#"{"id":"aa","where":"local","access":"control"}"#)
    check("旧版 cca 没有这几项：共享不了、没有共享", old?.sessions.first.map { !$0.canShare && $0.shares.isEmpty && $0.shared == nil } == true)
    let odd = remoteDoc(#"""
        {"id":"aa","where":"local","access":"control","can_share":"yes","shares":"x"},
        {"id":"bb","where":"peer","access":"control","can_share":true,"can_rename":true,"can_image":true,"can_end":true,"shares":[{"id":"c1","kind":"team","access":"control"}],
         "shared":{"id":"d1","kind":"link"},"review":{"to":"ChatGPT","n":1,"items":[{"id":1,"text":"x"}]}},
        {"id":"cc","where":"local","access":"control","can_share":true,"shares":[{"id":"c1","kind":"link","access":"control","name":"a\tb"},{"kind":"team"},{"id":"c2","kind":"zz","access":"control"},
         {"id":"c3","kind":"team","access":7,"state":7,"until_epoch":"x","watching":"x"}]},
        {"id":"dd","where":"peer","access":"control","shared":{"kind":"team"}},
        {"id":"ee","where":"peer","access":"control","shared":{"id":"d2","kind":"zz","until_epoch":-1}}
        """#)
    check("类型不对的当没有；别的机器上的不管写着什么都共享不了、没有共享给了谁",
          odd?.sessions.map(\.canShare) == [false, false, true, false, false] && odd?.sessions.map(\.shares.count) == [0, 0, 3, 0, 0], "\(String(describing: odd?.sessions.map(\.shares.count)))")
    let forced = odd?.session("bb")
    check("打开链接来的只看：写着能操作也当只看，改名、贴图片、结束、定评审的意见都没有；不认识的来路也当外面来的",
          forced?.access == .view && forced?.shared?.kind == .link && forced?.canRename == false && forced?.canImage == false && forced?.canEnd == false && forced?.review == nil
          && odd?.session("ee")?.access == .view && odd?.session("dd")?.shared == nil)
    let rows = odd?.session("cc")?.shares ?? []
    check("给链接的、来路不认识的共享一律当只看；没有编号的那一行去掉；类型不对的不当能操作、不当没人打开，名字去掉控制字符",
          rows.map(\.id) == ["c1", "c2", "c3"] && rows.prefix(2).map(\.access) == [.view, .view] && rows.first?.name == "ab"
          && rows.last.map { Texts.shareAccess($0.access) == "只能看" && !$0.waiting && $0.untilEpoch == nil && !$0.watching } == true, "\(rows)")

    // 9.7 的两份
    check("能共享给谁：Team 的名字、设备（多久前来过，没来过是 nil），现在共享给了谁", share.session == shareSid && share.teamName == "研发组"
          && share.members?.map(\.id) == [homeMini, buildMac, labServer] && share.members?.map(\.seenAge) == [42, 12600, nil] && share.error == nil
          && share.shares == mine?.shares)
    let asked = try? DocumentDecoder.decode(RemoteShareDoc.self, from: Data(#"{"version":1,"kind":"remote_share","session":"\#(shareSid)","team_name":null,"members":null,"shares":[],"error":"连不上"}"#.utf8))
    check("没问到服务器：设备是 nil（不是没有设备）、原因照给", asked?.members == nil && asked?.error == "连不上" && asked?.teamName == nil)
    let url = RemoteShareLinkDoc.scheme + "v=1&c=x"
    func link(_ body: String) -> RemoteShareLinkDoc? {
        try? DocumentDecoder.decode(RemoteShareLinkDoc.self, from: Data((#"{"version":1,"kind":"remote_share_link","session":"\#(shareSid)","# + body + "}").utf8))
    }
    check("共享链接：编号、链接、作废的时刻；没有编号、不是共享链接的不认",
          link(#""id":"\#(waitingShare)","url":"\#(url)","expires_epoch":1794042480,"seconds":3600"#).map { $0.id == waitingShare && $0.url == url && $0.expiresEpoch == 1794042480 && $0.seconds == 3600 } == true
          && link(#""url":"\#(url)""#) == nil && link(#""id":"a","url":"cca-remote://pair?v=1""#) == nil && link(#""id":"a","url":"https://example.com/""#) == nil)
    check("hello 的 remote_share；4.2.4 及更早的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_share":1}"#.utf8)))?.remoteShare == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8))).map { $0.remoteShare == nil } == true)
    check("同意项认识", ConsentItem.remoteShare.isKnown && ConsentItem.remoteShare.rawValue == "remote_share")

    // 命令
    let ask = CcaCommand.remoteShares(session: shareSid), view = CcaCommand.remoteShare(session: shareSid, to: [homeMini, buildMac], life: .end, control: false)
    let control = CcaCommand.remoteShare(session: shareSid, to: [homeMini], life: .workday, control: true), open = CcaCommand.remoteShareLink(session: shareSid, life: .hour)
    let stop = CcaCommand.remoteUnshare(id: teamShare)
    check("命令：看能共享给谁、共享给几台（能操作的多一个 --control）、开链接（没有 --control 的写法）、停止",
          ask.arguments == ["remote", "share", shareSid, "--json"] && view.arguments == ["remote", "share", shareSid, homeMini, buildMac, "--for", "end"]
          && control.arguments == ["remote", "share", shareSid, homeMini, "--for", "8h", "--control"]
          && open.arguments == ["remote", "share", shareSid, "--link", "--for", "1h", "--json"] && stop.arguments == ["remote", "unshare", teamShare])
    check("改共享的几条和改配对表的一个接一个，看的那条不排队；和工具无关，不在后台跑；等得比问一次服务器长",
          [view, control, open, stop].allSatisfy { $0.gate == CcaCommand.remoteUnpair(peer: "x").gate && $0.gate != nil } && ask.gate == nil
          && [ask, view, control, open, stop].allSatisfy { $0.tool == nil && $0.key == nil && !$0.runsToCompletion && !$0.isBackground && $0.timeout >= 40 })
    check("多久：Team 的默认到会话结束、最长 7 天，链接最长 1 天、没有「到会话结束」", RemoteShareLife.team.first == .end && RemoteShareLife.team.last == .week
          && RemoteShareLife.link.map(\.rawValue) == ["30m", "1h", "8h", "1d"] && !RemoteShareLife.link.contains(.end))

    // 说法
    var cal = Calendar(identifier: .gregorian)
    cal.timeZone = TimeZone(identifier: "Asia/Shanghai") ?? .current
    let now = 1794042000.0   // 2026-11-07 17:00（上海）
    check("到什么时候：当天的写几点，明天的说明天，再远说星期几；没有的是到会话结束",
          Texts.shareUntil(now + 5400, now: now, calendar: cal) == "到 18:30" && Texts.shareUntil(now + 57600, now: now, calendar: cal) == "到 明天 09:00"
          && Texts.shareUntil(now + 3 * 86400, now: now, calendar: cal) == "到 周二 17:00" && Texts.shareUntil(nil, now: now, calendar: cal) == "到会话结束"
          && Texts.shareUntil(now - 60, now: now, calendar: cal) == "到 16:59",
          "\(Texts.shareUntil(now + 5400, now: now, calendar: cal)) \(Texts.shareUntil(now + 57600, now: now, calendar: cal)) \(Texts.shareUntil(now + 3 * 86400, now: now, calendar: cal))")
    let all = mine?.shares ?? []
    check("一个共享的说明：能做什么、到什么时候、正在看；外面的说一声；还没人打开的说几点以前有效",
          all.map(Texts.shareName) == ["home-mini", "小王的 iPhone", "还没人打开的链接"]
          && all.map { Texts.shareDetail($0, now: now, calendar: cal) } == ["能操作 · 到会话结束 · 正在看", "Team 外面的 · 只能看 · 到 18:10", "只能看 · 17:08 以前有效"],
          "\(all.map { Texts.shareDetail($0, now: now, calendar: cal) })")
    check("会话底下那一行：给了谁、能做什么、谁正在看，还有几个链接没人打开；只有没人打开的链接时只说它",
          Texts.shareLine(all) == "共享给「home-mini」（能操作，正在看）、「小王的 iPhone」（只能看），另有 1 个链接还没人打开"
          && Texts.shareLine(Array(all.prefix(1))) == "共享给「home-mini」（能操作，正在看）" && Texts.shareLine(Array(all.suffix(1))) == "共享链接还没人打开",
          Texts.shareLine(all))
    check("刚开好的链接下面那一句：还没人打开、谁打开了、作废了",
          Texts.shareLinkState(all.last, now: now, calendar: cal) == "还没人打开，17:08 以前有效"
          && Texts.shareLinkState(all.dropFirst().first, now: now, calendar: cal) == "「小王的 iPhone」打开了：只能看，到 18:10"
          && Texts.shareLinkState(nil, now: now, calendar: cal) == "这个链接已经作废了")
    check("别人共享给这台 Mac 的那一行：哪台机器、到什么时候", lent.compactMap { s in s.shared.map { Texts.sharedDetail(s, $0, now: now, calendar: cal) } }
          == ["build-mac · 共享到会话结束", "lucy-laptop · 共享到 18:00"])
    check("设备多久前来过", [42, 12600, nil].map(Texts.shareSeen) == ["在线", "3 小时前在线", "还没来过"], "\([42, 12600, nil].map(Texts.shareSeen))")

    // 文件：有人打开了链接、到期了、在终端里改了
    let homes = ["/Users/me/.cca"]
    check("remote/share/shares.json 变了：再查一次列表（不读 state）；临时文件、访客的钥匙、配对表都不看",
          CcaWatcher.classify(path: "/Users/me/.cca/remote/share/shares.json", homes: homes) == .share
          && ["remote/share/shares.json.cca-9.tmp", "remote/share/guest_ed25519", "remote/share", "remote/peers.json", "share/shares.json"]
              .allSatisfy { CcaWatcher.classify(path: "/Users/me/.cca/" + $0, homes: homes) == nil }
          && CcaWatcher.Trigger.share.rank < CcaWatcher.Trigger.state.rank)
}

@MainActor func remoteShareModelTests() async {
    section("会话共享：「共享…」弹层、停止共享、别人共享给你的")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let list = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }), let shares = fixture("remote_share.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let templates = #"{"version":1,"kind":"remote_templates","templates":[]}"#
    let url = RemoteShareLinkDoc.scheme + "v=1&u=https%3A%2F%2Fhub.example.com&c=" + String(repeating: "0", count: 16)

    // 旧版 cca（hello 没有 remote_share）：没有「共享…」，配对码那一项只收配对码
    do {
        let old = hello.replacingOccurrences(of: #""remote_share": 1, "#, with: "")
        let t = ScriptedTransport { request, _ in
            let a = request.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: old) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            if a.prefix(3) == ["remote", "template", "list"] { return response(0, stdout: templates) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.selection = .remoteSessions
        let got = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
        if let s = m.remote.doc?.session(shareSid) {
            m.openRemoteShare(s)
            m.stopRemoteShares(s)
        }
        if let s = m.remote.doc?.sessions.first(where: { $0.shared != nil }) { m.hideSharedSession(s) }
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca：没有「共享…」，不调 cca remote share / unshare", got && old != hello && !m.remoteShareAvailable && m.sheet == nil
              && !t.requests.contains { $0.arguments.contains("share") || $0.arguments.contains("unshare") })
        m.shutdown()
    }

    let now = TextBox(list), asked = TextBox(shares)
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: now.value) }
        if a.prefix(3) == ["remote", "template", "list"] { return response(0, stdout: templates) }
        if a.prefix(2) == ["remote", "share"] {
            if a.contains("--link") {
                if !request.grants.contains("remote_share:" + shareSid + ":link") {
                    return response(1, [consentEvent("remote_share", shareSid + ":link", yes: false), .fail(FailEvent(code: .error, message: "要先同意"))])
                }
                return response(0, stdout: #"{"version":1,"kind":"remote_share_link","session":"\#(shareSid)","id":"\#(waitingShare)","url":"\#(url)","expires_epoch":1794042480,"seconds":3600}"#)
            }
            if a.contains("--json") { return response(0, stdout: asked.value) }
            if a.contains(labServer) { return response(1, [.fail(FailEvent(code: .error, message: "没有共享给「lab-server」：对方的共享满了；「build-mac」的共享好了"))]) }
            if a.contains("--control"), !request.grants.contains("remote_share:" + shareSid + ":" + homeMini + ":control") {
                return response(1, [consentEvent("remote_share", shareSid + ":" + homeMini + ":control", yes: false), .fail(FailEvent(code: .error, message: "要先同意"))])
            }
            return response(0, [.result(ResultEvent(code: ResultCode(rawValue: "remote_updated"), message: "已经共享给「build-mac」（只能看）"))])
        }
        if a.prefix(2) == ["remote", "unshare"] { return response(0, [.result(ResultEvent(code: ResultCode(rawValue: "remote_updated"), message: "已经停止共享"))]) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let prompter = ScriptedPrompter([false, true, true])
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let log = HookLog()
    let m = makeModel(t, log: log, prompter: prompter, scheduler: scheduler)
    await m.start()
    m.setMainVisible(true)
    m.selection = .remoteSessions
    func ran(_ verb: String) -> [CcaRequest] { t.requests.filter { $0.arguments.prefix(2) == ["remote", verb] } }
    func changes() -> [[String]] { ran("share").map(\.arguments).filter { !$0.contains("--json") || $0.contains("--link") } }
    _ = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
    guard let doc = m.remote.doc, let s = doc.session(shareSid), let far = doc.sessions.first(where: { !$0.isLocal && $0.shared == nil }) else {
        check("夹具里有这台 Mac 上的、别的机器上的会话", false)
        return
    }
    check("cca 能共享会话（hello.remote_share）；共享得了的只有 cca 说行的那几个", m.remoteShareAvailable
          && doc.sessions.filter(m.canShareRemote).map(\.short) == ["3a3a3a3a", "4b4b4b4b"])
    m.openRemoteShare(far)
    check("别的机器上的不弹", m.sheet == nil)
    m.openRemoteShare(s)
    guard case .remoteShare(let d)? = m.sheet else {
        check("打开「共享…」", false)
        return
    }
    check("打开「共享…」：先弹出来（现在共享给了谁照列表里的），再问能共享给谁", d.shares.count == 3 && d.members == nil && d.loading && !d.canShare && !d.outside)
    check("问到了：Team 的名字、设备；一台都没挑时共享不了，默认只能看、到会话结束", await waitUntil { d.members?.count == 3 && !d.loading }
          && d.team == "研发组" && !d.canShare && !d.control && d.life == .end && ran("share").map(\.arguments) == [["remote", "share", shareSid, "--json"]])
    guard let mini = d.members?.first, let build = d.members?.dropFirst().first, let lab = d.members?.last else { return }
    check("已经共享给它的认得出来", d.current(mini)?.id == teamShare && d.current(build) == nil)

    // 只能看：马上就好，不用同意
    d.choose(build, true)
    m.shareRemote(d)
    check("共享给一台（只能看）：不用同意；做完 cca 说的那句写在弹层里，勾选清掉，列表再查一次",
          await waitUntil { !d.busy && d.done != nil && !m.remoteLoading } && changes() == [["remote", "share", shareSid, buildMac, "--for", "end"]]
          && prompter.asked.isEmpty && d.done == "已经共享给「build-mac」（只能看）" && d.error == nil && d.picked.isEmpty
          && ran("list").contains { $0.arguments == ["remote", "list", "--local", "--json"] }, "\(changes()) \(String(describing: d.done))")

    // 能操作：cca 先要同意；不同意就什么都没改、不当错误
    d.choose(mini, true)
    d.control = true
    d.life = .workday
    m.shareRemote(d)
    let control = ["remote", "share", shareSid, homeMini, "--for", "8h", "--control"]
    check("能操作的先问：不同意就停下，挑着的留着，不当没做成", await waitUntil { !d.busy && prompter.asked.count == 1 } && changes().last == control
          && d.error == nil && d.done == nil && d.picked == [homeMini] && m.sheet == .remoteShare(d))
    m.shareRemote(d)
    check("同意了带着授权重跑（范围写着哪个会话、哪几台、能操作）", await waitUntil { !d.busy && d.done != nil }
          && t.requests.filter { $0.arguments == control }.map(\.grants) == [[], [], ["remote_share:" + shareSid + ":" + homeMini + ":control"]] && d.picked.isEmpty)

    // 几台里有没成的：原因写在弹层里
    d.control = false
    d.choose(build, true)
    d.choose(lab, true)
    check("几台照列出来的先后", d.picked == [buildMac, labServer])
    m.shareRemote(d)
    check("有没成的：cca 说的原因写在弹层里，弹层不关，不另外弹窗", await waitUntil { !d.busy && d.error != nil }
          && d.error?.contains("lab-server") == true && d.done == nil && m.sheet == .remoteShare(d))

    // 给 Team 外面的：先问，链接只在弹层里，复制时照密文
    d.outside = true
    m.makeRemoteShareLink(d)
    check("开链接先问；开好了照列表说还没人打开", await waitUntil { !d.busy && d.link != nil } && prompter.asked.map(\.grant).last == "remote_share:" + shareSid + ":link"
          && d.link?.url == url && d.linkShare?.waiting == true && d.error == nil)
    check("链接不进命令行、不进提示", !t.requests.contains { $0.arguments.contains { $0.contains("cca-remote") } } && m.toast?.text.contains("cca-remote") != true)
    m.copyRemoteShareLink(d)
    check("复制走密文那条路（剪贴板标成机密、过一会儿清掉）", log.copiedSecrets == [url] && log.copied.isEmpty && d.done?.contains("60 秒") == true)
    // 有人打开了：文件变了，列表再查一次，弹层里跟着换
    let n = ran("list").count
    _ = await waitUntil { !m.remoteLoading }
    now.set(list.replacingOccurrences(of: #""kind": "link", "name": "", "access": "view", "state": "waiting", "since_epoch": 1794041880, "until_epoch": 1794042480"#,
                                      with: #""kind": "link", "name": "小李的 Pixel", "access": "view", "state": "ok", "since_epoch": 1794041880, "until_epoch": 1794045900"#))
    m.watcherFired(.share)
    check("有人打开了链接（shares.json 变了）：再查一次列表，弹层里说是谁", await waitUntil { ran("list").count > n && d.linkShare?.waiting == false }
          && d.linkShare?.name == "小李的 Pixel" && d.shares.count == 3)

    // 停止其中一个：弹层不关
    m.stopRemoteShare(d, d.shares[0])
    check("停止其中一个：cca remote unshare 共享的编号，说做成了什么", await waitUntil { !d.busy && d.done == "已经停止共享" }
          && ran("unshare").map(\.arguments) == [["remote", "unshare", teamShare]] && m.sheet == .remoteShare(d))
    // 会话没有了：弹层里说结束了，不能再共享
    _ = await waitUntil { !m.remoteLoading }
    now.set(#"{"version":1,"kind":"remote","enabled":true,"relay":{"available":true,"message":null},"sessions":[],"peers":[],"errors":[]}"#)
    m.refreshRemote(manual: true)
    check("会话结束了：弹层里说一声，不能再共享、开链接", await waitUntil { d.ended } && d.shares.isEmpty && !d.canMakeLink && !d.canShare)
    m.dismissSheet()
    now.set(list)
    _ = await waitUntil { !m.remoteLoading }
    m.refreshRemote(manual: true)
    _ = await waitUntil { m.remote.doc?.sessions.count == doc.sessions.count && !m.remoteLoading }

    // 会话底下那一行：整个会话的都停；别人共享给这台 Mac 的：不再显示，它开着的终端先关掉
    m.stopRemoteShares(s)
    check("会话那一行的「停止共享」：这个会话的全部（会话的编号）", await waitUntil { !m.remoteBusy && ran("unshare").last?.arguments == ["remote", "unshare", shareSid] }
          && m.toast?.text == "已经停止共享")
    _ = await waitUntil { !m.remoteLoading && !m.remoteBusy }
    if let lent = m.remote.doc?.sessions.first(where: { $0.shared?.kind == .link }) {
        m.attachRemote(lent, readOnly: false)
        check("接入别人用链接共享的：只看", m.remoteTerminal?.readOnly == true)
        m.hideSharedSession(lent)
        check("「不再显示」：先关掉它的终端，再 cca remote unshare 共享的编号", await waitUntil { !m.remoteBusy && ran("unshare").last?.arguments == ["remote", "unshare", lent.shared?.id ?? ""] }
              && m.remoteTerminals.isEmpty)
    } else {
        check("夹具里有别人用链接共享的", false)
    }

    // 没问到设备：说原因，能再问
    asked.set(#"{"version":1,"kind":"remote_share","session":"\#(shareSid)","team_name":null,"members":null,"shares":[],"error":"连不上「研发组」的服务器"}"#)
    _ = await waitUntil { !m.remoteLoading }
    m.openRemoteShare(s)
    if case .remoteShare(let e)? = m.sheet {
        check("没问到 Team 的服务器：说原因", await waitUntil { !e.loading && e.membersError == "连不上「研发组」的服务器" } && e.members == nil && !e.canShare && e.canMakeLink)
        asked.set(shares)
        m.loadRemoteShare(e)
        check("重试问到了：原因去掉", await waitUntil { e.members?.count == 3 } && e.membersError == nil)
        for x in e.members ?? [] { e.choose(x, true) }
        check("一次最多挑几台", e.picked.count == 3 && RemoteShareDraft.limit == 8)
    } else {
        check("再打开「共享…」", false)
    }
    m.dismissSheet()
    m.pairRemote(show: false)
    check("「输入配对码或共享链接…」：还是 cca remote join，标题跟着换", Handoff.remoteJoinOrShare.arguments == ["remote", "join"] && Handoff.remoteJoinOrShare.inApp
          && Handoff.remoteJoinOrShare.title.contains("共享链接"))
    m.shutdown()

    // 演示模式：夹具
    let demo = makeModel(fixtureTransport(), prompter: ScriptedPrompter([true]))
    await demo.start()
    demo.setMainVisible(true)
    demo.selection = .remoteSessions
    _ = await waitUntil { demo.remote.doc != nil }
    if let ds = demo.remote.doc?.session(shareSid) { demo.openRemoteShare(ds) }
    if case .remoteShare(let dd)? = demo.sheet {
        check("演示模式：能共享给谁", await waitUntil { dd.members?.count == 3 })
        demo.makeRemoteShareLink(dd)
        check("演示模式：开链接（假的）", await waitUntil { dd.link != nil } && dd.linkShare?.waiting == true && dd.link?.url.hasPrefix(RemoteShareLinkDoc.scheme) == true)
    } else {
        check("演示模式里打开「共享…」", false)
    }
    demo.shutdown()
}
