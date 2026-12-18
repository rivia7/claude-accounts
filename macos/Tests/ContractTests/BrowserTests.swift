import Foundation

// 账号浏览器的资料（cca 4.0.27 起，PROTOCOL 2.2 的 `browser`、`can.browser`，4.4b 的 `cca [codex|agy] browser …`）：备份、恢复是无交互命令（恢复要同意），
// 导出、导入先弹面板选文件，再开提问会话问口令。

func browserProtocolTests() {
    section("浏览器资料：命令、码、state 里的字段、说法")
    let bk = CcaCommand.browserBackup(.codex, key: "工作(bob@example.com)")
    let rs = CcaCommand.browserRestore(.agy, key: "k", backup: "20261107-083459")
    check("命令：[codex|agy] browser backup KEY、browser restore KEY 编号（跑完为止，和打开网页版同一个闸门，不是后台的活）",
          bk.arguments == ["codex", "browser", "backup", "工作(bob@example.com)"]
          && CcaCommand.browserBackup(.claude, key: "k").arguments == ["browser", "backup", "k"]
          && rs.arguments == ["agy", "browser", "restore", "k", "20261107-083459"]
          && bk.runsToCompletion && rs.runsToCompletion && bk.gate == "launch:codex:工作(bob@example.com)" && rs.gate == "launch:agy:k"
          && bk.key == "工作(bob@example.com)" && bk.tool == .codex && rs.key == "k" && rs.tool == .agy && !bk.isBackground && !rs.isBackground)
    let ex = Handoff.browserExport(prefix: ["codex"], key: "k", name: "工作", path: "/Users/me/工作 浏览器资料.ccab")
    let im = Handoff.browserImport(prefix: [], key: "k", name: "工作", path: "/Users/me/a.ccab")
    check("导出、导入在 App 里问完（口令；不要 hello.forms）：导出带 --force（保存面板问过要不要换掉已有的）",
          ex.arguments == ["codex", "browser", "export", "k", "/Users/me/工作 浏览器资料.ccab", "--force"] && ex.inApp && !ex.needsForms
          && im.arguments == ["browser", "import", "k", "/Users/me/a.ccab"] && im.inApp && !im.needsForms
          && ex.title == "导出 工作 的浏览器资料" && im.title == "导入 工作 的浏览器资料")
    check("结果码、失败码、同意项都认得",
          [ResultCode.browserBackup, .browserRestore, .browserExport, .browserImport, .browserKernel].allSatisfy(ResultCode.allKnown.contains)
          && [FailCode.browserOpen, .browserBusy, .browserEmpty, .browserNone, .browserExists, .browserShort, .browserPass, .browserForeign,
              .browserNewer, .browserMismatch, .browserNoAccount, .browserChrome].allSatisfy(FailCode.allKnown.contains)
          && ConsentItem.allKnown.contains(.browserRestore))
    let old = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["check": true]], tool: .claude)
    check("旧版 cca 没有 can.browser、browser：当作没有这一节", !old.can.browser && old.browser == nil)
    let odd = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["browser": true],
                              "browser": ["id": "", "used": true, "backups": [["id": "20261101-000000", "at_epoch": 1793500000, "size": 10, "files": 1, "auto": "zz_new"],
                                                                         ["id": "", "at_epoch": 1793600000], ["at_epoch": 1793600000],
                                                                         ["id": "20261105-000000", "at_epoch": 1793900000, "size": 20, "files": 2]]]],
                             tool: .claude)
    check("browser：空的编号当作还没有；没有编号、时间的备份丢掉，照时间排（最新的在前）；不认识的 auto 当作自动备份；没写 keep 当作 5",
          odd.can.browser && odd.browser?.id == nil && odd.browser?.backups.map(\.id) == ["20261105-000000", "20261101-000000"]
          && odd.browser?.keep == 5 && odd.browser.map { Texts.browserBackupNote($0.backups[1]) } == "自动备份 · 10 B")
    guard let s = loadFixture(StateDoc.self, "state.json") else { return }
    let all = s.tools.flatMap(\.accounts)
    let bob = all.first { $0.key == "工作(bob@example.com)" }?.browser
    let carol = all.first { $0.key == "carol@example.com" }
    let dave = all.first { $0.key == "测试(dave@example.com)" }?.browser
    check("can.browser：官方账号有、第三方 API 账号没有（也没有 browser）",
          all.filter { $0.kind == .oauth }.allSatisfy(\.can.browser) && all.filter(\.isAPI).allSatisfy { !$0.can.browser && $0.browser == nil }
          && all.contains(where: \.isAPI))
    check("state 里账号的 browser：编号、几份备份（最新的在前）、为什么备份的；还没打开过的没有编号、不能备份；导入的记着从哪来",
          bob?.id == "9f2c41d07ab35e68" && bob?.backups.map(\.id) == ["20261107-083459", "20261106-074102"] && bob?.latest?.auto == nil
          && bob?.backups.last?.auto == "restore" && bob?.used == true && bob?.keep == 5 && bob?.device == "mini"
          && carol?.can.browser == true && carol?.browser?.id == nil && carol?.browser?.used == false && carol?.browser?.backups.isEmpty == true
          && dave?.from?.device == "mac-air" && dave?.from?.madeEpoch == 1793900000 && dave?.backups.first?.auto == "import")
    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let now = 1794041000.0   // 2026-11-07 08:43（UTC），周六
    check("说法：编号取前 8 位、哪天在哪台设备上建的；还没打开过说什么时候建；从哪台 Mac 导入、哪天导出的",
          bob.map { Texts.browserProfile($0, now: now, calendar: utc) } == "编号 9f2c41d0 · 11 月 1 日在 mini 上建的"
          && Texts.browserProfile(carol?.browser, now: now, calendar: utc) == "还没有：第一次经 cca 打开这个账号的浏览器时建"
          && Texts.browserProfile(nil, now: now, calendar: utc) == "还没有：第一次经 cca 打开这个账号的浏览器时建"
          && dave?.from.map { Texts.browserOrigin($0, now: now, calendar: utc) } == "从 mac-air 导入（11 月 5 日导出）")
    check("一份备份：什么时候（今天的写几点、昨天的「昨天 几点」）、为什么、多大（和 cca 的 size_text 一样 1000 进位）",
          bob.map { Texts.browserBackupWhen($0.backups[0], now: now, calendar: utc) } == "08:34"
          && bob.map { Texts.browserBackupWhen($0.backups[1], now: now, calendar: utc) } == "昨天 07:41"
          && bob.map { Texts.browserBackupNote($0.backups[0]) } == "手动备份 · 1.0 MB"
          && bob.map { Texts.browserBackupNote($0.backups[1]) } == "恢复前自动备份 · 988 KB"
          && dave.map { Texts.browserBackupNote($0.backups[0]) } == "导入前自动备份 · 52 KB"
          && Texts.browserSize(999) == "999 B" && Texts.browserSize(1_500_000_000) == "1.5 GB")
    let withChip = Account.sample([
        "key": "chip@example.com", "kind": "oauth", "can": ["browser": true],
        "browser": [
            "id": "9f2c41d07ab35e68", "chip": "Apple M4", "created_epoch": 1793500000, "device": "mini", "used": true,
            "backups": [["id": "20261107-083459", "at_epoch": 1794040499, "size": 2048, "files": 3, "auto": "migrate"]]
        ]
    ], tool: .claude).browser
    check("CCA-Chromium 固定硬件指纹芯片档位与首次切换旧资料的自动迁移备份说法",
          withChip?.chip == "Apple M4"
          && withChip.map { Texts.browserProfile($0, now: now, calendar: utc) } == "编号 9f2c41d0 · Apple M4 · 11 月 1 日在 mini 上建的"
          && withChip.map { Texts.browserBackupNote($0.backups[0]) } == "内核迁移前自动备份 · 2 KB")
    check("导出的文件名：账号的名字（/、: 换成 -）+「 浏览器资料.ccab」",
          AppModel.browserFileName(Account.sample(["key": "a/b:c(x@example.com)", "alias": "a/b:c", "name": "a/b:c", "kind": "oauth"], tool: .claude))
              == "a-b-c 浏览器资料.ccab")
}

@MainActor func browserModelTests() async {
    section("浏览器资料：App 里的备份、恢复、导出、导入")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("读演示数据", false)
        return
    }
    let bobKey = "工作(bob@example.com)"
    let grant = "browser_restore:bob-example-com-1a2b3c:20261107-083459"
    let consent = ConsentEvent(item: .browserRestore, scope: "bob-example-com-1a2b3c:20261107-083459", grant: grant, title: "恢复 工作 的浏览器资料",
                               question: "用 2026-11-07 08:34 的这份手动备份（1.0 MB）换掉 工作 现在的浏览器资料吗？", detail: "现在的先自动备份一份",
                               severity: .warn, defaultYes: true)
    func transport() -> ScriptedTransport {
        ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a == ["browser", "backup", bobKey] {
                return response(0, [.result(ResultEvent(code: .browserBackup, message: "备份好了 工作 的浏览器资料（1.0 MB）", tool: .claude, key: bobKey))])
            }
            if a == ["browser", "backup", "carol@example.com"] {
                return response(1, [.fail(FailEvent(code: .browserOpen, message: "carol@example.com 的 Chrome 还开着：先退出它（在那个窗口里按 ⌘Q），再备份"))])
            }
            if a.prefix(2) == ["browser", "restore"] {
                guard r.grants.contains(grant) else {
                    return response(3, [.consent(consent), .fail(FailEvent(code: .error, message: "要先同意"))])
                }
                return response(0, [.result(ResultEvent(code: .browserRestore, message: "工作 的浏览器资料换成了 2026-11-07 08:34 的备份", tool: .claude, key: bobKey))])
            }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
    }
    func runs(_ t: ScriptedTransport) -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "browser" } }

    // 备份：不用同意，做完提示 cca 的那句话、再读一次 state
    let log = HookLog()
    let t = transport()
    let m = makeModel(t, log: log, prompter: ScriptedPrompter([true]))
    await m.start()
    let bobRef = AccountRef(tool: .claude, key: bobKey), carolRef = AccountRef(tool: .claude, key: "carol@example.com")
    guard let bob = m.account(bobRef), let carol = m.account(carolRef) else {
        check("演示数据里有 bob、carol", false)
        m.shutdown()
        return
    }
    let states = t.requests.filter { $0.arguments == ["_gui", "state"] }.count
    m.browserBackup(bobRef)
    check("备份：进行中时这一节说「正在备份…」", m.browserWorking[bobRef] == Texts.browserBackingUp)
    check("备份：cca browser backup KEY，提示 cca 的那句话，再读一次 state",
          await waitUntil { m.browserWorking[bobRef] == nil } && runs(t) == [["browser", "backup", bobKey]]
          && m.toast?.text == "备份好了 工作 的浏览器资料（1.0 MB）" && t.requests.filter { $0.arguments == ["_gui", "state"] }.count > states,
          "\(runs(t)) \(m.toast?.text ?? "")")
    m.browserBackup(carolRef)
    _ = await waitUntil { m.browserWorking[carolRef] == nil && m.sheet != nil }
    if case .failure(let info)? = m.sheet {
        check("Chrome 还开着：弹框说 cca 给的原因（browser_open）", info.failure.code == .browserOpen && info.failure.message.contains("先退出它"))
    } else {
        check("Chrome 还开着：弹框说 cca 给的原因（browser_open）", false)
    }
    m.dismissSheet()
    // 恢复：cca 先要同意，App 弹窗问（话都是 cca 给的），同意了带着授权重跑
    m.browserRestore(bobRef, backup: "20261106-999999")
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("恢复：没有这份备份（state 里没有）不发命令", !runs(t).contains { $0.prefix(2) == ["browser", "restore"] })
    m.browserRestore(bobRef, backup: "20261107-083459")
    check("恢复：先发一次，要同意（browser_restore）；同意了带着授权重跑，提示 cca 的那句话",
          await waitUntil { m.browserWorking[bobRef] == nil && runs(t).filter { $0.prefix(2) == ["browser", "restore"] }.count == 2 }
          && t.requests.filter { $0.arguments.prefix(2) == ["browser", "restore"] }.map(\.grants) == [[], [grant]]
          && runs(t).last == ["browser", "restore", bobKey, "20261107-083459"] && m.toast?.text == "工作 的浏览器资料换成了 2026-11-07 08:34 的备份",
          "\(runs(t)) \(m.toast?.text ?? "")")
    m.shutdown()

    let log2 = HookLog()
    let t2 = transport()
    let m2 = makeModel(t2, log: log2, prompter: ScriptedPrompter([false]))
    await m2.start()
    m2.browserRestore(bobRef, backup: "20261107-083459")
    check("恢复：不同意就不重跑（只发了要同意的那一次），说没有改动",
          await waitUntil { m2.browserWorking[bobRef] == nil } && runs(t2).count == 1 && m2.toast?.text == "没有同意，没有做任何改动", "\(runs(t2))")
    // 导出、导入：先弹面板，取消了什么都不做；选好了开提问会话（口令在 App 里问）
    m2.browserExport(bob)
    _ = await waitUntil { !log2.saveNames.isEmpty }
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("导出：保存面板先填「工作 浏览器资料.ccab」；取消了不开提问会话", log2.saveNames == ["工作 浏览器资料.ccab"] && t2.started.isEmpty)
    log2.savePath = "/Users/me/工作 浏览器资料.ccab"
    m2.browserExport(bob)
    check("导出：选好了文件：开提问会话 cca browser export KEY 文件 --force",
          await waitUntil { !t2.started.isEmpty } && t2.started == [["browser", "export", bobKey, "/Users/me/工作 浏览器资料.ccab", "--force"]], "\(t2.started)")
    m2.shutdown()

    let log3 = HookLog()
    let t3 = transport()
    let m3 = makeModel(t3, log: log3)
    await m3.start()
    m3.browserImport(carol)
    _ = await waitUntil { log3.openAsked == 1 }
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("导入：取消了不开提问会话", t3.started.isEmpty)
    log3.openPath = "/Users/me/a.ccab"
    m3.browserImport(carol)
    check("导入：选好了文件：开提问会话 cca browser import KEY 文件（还没打开过的账号也能导入）",
          await waitUntil { !t3.started.isEmpty } && t3.started == [["browser", "import", "carol@example.com", "/Users/me/a.ccab"]], "\(t3.started)")
    m3.shutdown()
}
