import Foundation

// 账号专属的浏览器（cca 4.0.27 起，PROTOCOL 2.2 的 `browser`、`can.browser`，4.4b 的 `cca [codex|agy] browser …`）：备份、恢复是无交互命令（恢复要同意），
// 导出、导入先弹面板选文件，再开提问会话问口令；安装引导（4.1.0 起）、还没准备好时打开网页版是提问会话，换配置要同意。

func browserProtocolTests() {
    section("账号专属的浏览器：命令、码、state 里的字段、说法")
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
    let team = CcaCommand.browserConfig(.codex, key: "k", team: true), own = CcaCommand.browserConfig(.claude, key: "k", team: false)
    check("命令：[codex|agy] browser config team|own KEY（改用 Team 定的、换回自己的）：只改一个文件，不用等它跑完；和打开网页版同一个闸门",
          team.arguments == ["codex", "browser", "config", "team", "k"] && own.arguments == ["browser", "config", "own", "k"]
          && !team.runsToCompletion && team.gate == "launch:codex:k" && team.key == "k" && team.tool == .codex && !team.isBackground)
    let stay = CcaCommand.browserKernelAuto(.agy, key: "k", on: false), follow = CcaCommand.browserKernelAuto(.claude, key: "k", on: true)
    check("命令：[codex|agy] browser kernel auto on|off KEY（这个账号跟不跟着自动更新内核）：只改一个文件，不用等它跑完；和打开网页版同一个闸门",
          stay.arguments == ["agy", "browser", "kernel", "auto", "off", "k"] && follow.arguments == ["browser", "kernel", "auto", "on", "k"]
          && !stay.runsToCompletion && stay.gate == "launch:agy:k" && stay.key == "k" && stay.tool == .agy && !stay.isBackground)
    let setup = Handoff.browserSetup(prefix: ["agy"], key: "k", name: "工作"), web = Handoff.webSetup(prefix: [], key: "k", name: "工作")
    let pick = Handoff.browserConfigSet(prefix: ["codex"], key: "k", name: "工作")
    check("安装引导、还没准备好时打开网页版、指定机型和系统：提问会话（要 hello.forms）",
          setup.arguments == ["agy", "browser", "setup", "k"] && setup.inApp && setup.needsForms
          && web.arguments == ["web", "k"] && web.inApp && web.needsForms
          && pick.arguments == ["codex", "browser", "config", "set", "k"] && pick.inApp && pick.needsForms && pick.title == "指定 工作 的机型和系统")
    let sync = CcaCommand.browserSync(.codex, key: "k", on: false), every = CcaCommand.browserBackupAll
    check("命令：[codex|agy] browser sync on|off KEY（这个账号自动和云端同步没有）：只改一个文件，不用等它跑完；和打开网页版同一个闸门",
          sync.arguments == ["codex", "browser", "sync", "off", "k"] && CcaCommand.browserSync(.claude, key: "k", on: true).arguments == ["browser", "sync", "on", "k"]
          && !sync.runsToCompletion && sync.gate == "launch:codex:k" && sync.key == "k" && sync.tool == .codex && !sync.isBackground)
    check("命令：所有账号一起的没有工具的前缀：browser sync on|off --all、browser backup --all（备份跑完为止），一次只跑一个",
          CcaCommand.browserSyncAll(on: true).arguments == ["browser", "sync", "on", "--all"]
          && CcaCommand.browserSyncAll(on: false).arguments == ["browser", "sync", "off", "--all"] && !CcaCommand.browserSyncAll(on: true).runsToCompletion
          && every.arguments == ["browser", "backup", "--all"] && every.runsToCompletion && every.tool == nil && every.key == nil && !every.isBackground
          && every.gate == CcaCommand.browserSyncAll(on: true).gate && every.gate != nil)
    let syncNow = CcaCommand.browserSyncNow
    check("命令：「全部同步」browser sync now --all：没有工具的前缀，跑完为止，和一起备份同一个闸门",
          syncNow.arguments == ["browser", "sync", "now", "--all"] && syncNow.runsToCompletion && syncNow.tool == nil && syncNow.key == nil && !syncNow.isBackground
          && syncNow.gate == every.gate)
    let syncOne = CcaCommand.browserSyncOne(.codex, key: "k")
    check("命令：「立即同步」[codex|agy] browser sync now KEY：跑完为止，和打开网页版同一个闸门",
          syncOne.arguments == ["codex", "browser", "sync", "now", "k"] && CcaCommand.browserSyncOne(.claude, key: "k").arguments == ["browser", "sync", "now", "k"]
          && syncOne.runsToCompletion && syncOne.gate == "launch:codex:k" && syncOne.key == "k" && syncOne.tool == .codex && !syncOne.isBackground)
    check("结果码、失败码、同意项都认得",
          [ResultCode.browserBackup, .browserRestore, .browserExport, .browserImport, .browserKernel, .browserSetup, .browserConfig, .browserBackupAll, .browserSync, .browserSyncNow]
              .allSatisfy(ResultCode.allKnown.contains)
          && [FailCode.browserOpen, .browserBusy, .browserEmpty, .browserNone, .browserExists, .browserShort, .browserPass, .browserForeign,
              .browserNewer, .browserMismatch, .browserNoAccount, .browserChrome, .browserSetup, .browserServiceOff, .browserDownload,
              .browserKernelBusy, .browserKernelBad, .browserConfigNone, .browserConfigBad, .browserBackupPart, .browserSyncPart, .browserLicense].allSatisfy(FailCode.allKnown.contains)
          && [ConsentItem.browserRestore, .browserConfig].allSatisfy(ConsentItem.allKnown.contains)
          && TerminalCode.allKnown.contains(.browserSetup))
    let old = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["check": true]], tool: .claude)
    check("旧版 cca 没有 can.browser、browser：当作没有这一节", !old.can.browser && old.browser == nil)
    let member = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["browser": true], "browser": ["used": true, "owner": false]], tool: .claude)
    let older = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["browser": true], "browser": ["used": true]], tool: .claude)
    check("browser.owner：Team 给的、这台不是建 Team 的设备的是 false（不备份、没有「存到云端」）；旧版 cca 没有这一项当作是",
          member.browser?.owner == false && member.browser?.backsUp == false && older.browser?.owner == nil && older.browser?.backsUp == true)
    let odd = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["browser": true],
                              "browser": ["id": "", "used": true, "backups": [["id": "20261101-000000", "at_epoch": 1793500000, "size": 10, "files": 1, "auto": "zz_new"],
                                                                         ["id": "", "at_epoch": 1793600000], ["at_epoch": 1793600000],
                                                                         ["id": "20261105-000000", "at_epoch": 1793900000, "size": 20, "files": 2]]]],
                             tool: .claude)
    check("browser：空的编号当作还没有；没有编号、时间的备份丢掉，照时间排（最新的在前）；不认识的 auto 当作自动备份；没写 keep 当作 5",
          odd.can.browser && odd.browser?.id == nil && odd.browser?.backups.map(\.id) == ["20261105-000000", "20261101-000000"]
          && odd.browser?.keep == 5 && odd.browser.map { Texts.browserBackupItem($0.backups[1], now: 1793500060) }?.hasSuffix(" · 自动备份 · 10 B") == true)
    let newer = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["browser": true],
                                "browser": ["setup": ["ready": false, "step": "zz_step", "action": "zz_do", "why": "以后的 cca 才有的一步",
                                                      "steps": [["id": "service", "done": true], ["done": true], ["id": "zz_step", "done": false]]],
                                            "config": ["state": "zz_state", "now": ["model": "", "chip": "Apple M9"]]]], tool: .claude).browser
    check("以后的 cca 加了步骤、动作、配置的状态：照样能接着做（按钮「继续…」），标题照说；认不出的状态当没有",
          newer?.setup?.ready == false && newer?.setup?.canContinue == true && newer?.setup?.steps.count == 2 && newer?.setup?.left == 1
          && newer?.setup.map(Texts.browserStep) == "准备专属的浏览器" && newer?.setup?.action.map(Texts.browserStepAction) == "继续…"
          && newer?.config?.state == BrowserConfigState.none && Texts.browserComputer(newer) == "Apple M9")
    func browser(_ d: [String: Any]) -> BrowserProfile? {
        Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["browser": true], "browser": d], tool: .claude).browser
    }
    check("云端备份：付费的套餐存得上（save），到期了的只能取回以前存的（load），免费版没有；4.1.0 的几个测试版没有这一项：启用了的都能存",
          browser(["cloud": "save", "team_profile": true])?.cloud == .save && browser(["cloud": "load", "team_profile": true])?.cloud == .load
          && browser(["cloud": NSNull(), "team_profile": true])?.cloud == nil && browser(["cloud": "zz_new", "team_profile": true])?.cloud == nil
          && browser(["team_profile": true])?.cloud == .save && browser(["team_profile": false])?.cloud == nil
          && Texts.browserCloudCopies(10) == "每个账号 10 份" && Texts.browserCloudCopies(0) == "没有")
    let off = browser(["cloud": "save", "sync": ["auto": false, "pending": true]]), bare = browser(["cloud": "save", "sync": [:]])
    let stuck = browser(["cloud": "save", "used": true, "sync": ["auto": true, "pending": true, "note": ["code": "zz_new", "why": "以后的 cca 才有的原因", "at_epoch": 1793500000]]])
    let blank = browser(["cloud": "save", "sync": ["auto": true, "pending": false, "note": ["code": "newer", "why": ""]]])
    check("自动同步：默认开着；没存上的照 cca 说的原样显示（不认识的原因也一样），没写原因的当没有；关着的只说关着；云端存不了的、旧版 cca 没有这一项",
          bare?.sync?.auto == true && bare?.sync?.pending == false && Texts.browserSyncNote(bare) == "自动同步开着"
          && Texts.browserSyncNote(off) == "自动同步关着" && stuck?.sync?.note?.atEpoch == 1793500000
          && Texts.browserSyncNote(stuck) == "上次没存：以后的 cca 才有的原因" && blank?.sync?.note == nil && Texts.browserSyncNote(blank) == "自动同步开着"
          && browser(["cloud": "load", "sync": NSNull()])?.sync == nil && browser(["cloud": "save"])?.sync == nil && Texts.browserSyncNote(nil) == nil)
    let kept = browser(["id": "0123456789abcdef", "kernel": ["version": "1.0-cca.1", "auto": false, "newer": "1.0-cca.2"]])?.kernel
    check("自动更新内核：默认跟着；关了的说停在哪一版、这台 Mac 上已经有哪一版；用 Google Chrome 的、旧版 cca 没有这一项",
          kept?.auto == false && kept?.newer == "1.0-cca.2" && browser(["kernel": ["version": "1.0-cca.2", "newer": ""]])?.kernel?.auto == true
          && browser(["kernel": ["version": "1.0-cca.2", "newer": ""]])?.kernel?.newer == nil && browser(["kernel": NSNull()])?.kernel == nil && browser([:])?.kernel == nil
          && Texts.browserKernel(kept) == "内核停在 CCA-Chromium 1.0-cca.1（这台 Mac 上已经有 1.0-cca.2）" && Texts.browserKernel(nil) == nil
          && kept.map(Texts.browserKernelHelp)?.hasPrefix("停在 1.0-cca.1，这台 Mac 上已经有 1.0-cca.2。") == true)
    let mine = browser(["config": ["state": "none", "pick": ["model": "", "os": "15.6.1"]]])?.config?.pick
    check("指定机型和系统：改的是这台 Mac 的还是 Team 定的；还没定下来、认不出的是 nil；没有独立浏览器的、旧版 cca 没有这一项",
          mine?.model == nil && mine?.os == "15.6.1" && mine?.team == false && browser(["config": ["state": "none", "pick": NSNull()]])?.config?.pick == nil
          && browser(["config": ["state": "none"]])?.config?.pick == nil
          && mine.map { Texts.browserPickHelp($0, team: "书房组") } == "默认用这台 Mac 的真实硬件，也能选网站看到的是哪种 Mac、哪一版 macOS。只换这台 Mac 上的")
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
          && bob?.cloudSyncedEpoch == 1793990000 && bob?.teamProfile == true && carol?.browser?.teamProfile == false
          && dave?.from?.device == "mac-air" && dave?.from?.madeEpoch == 1793900000 && dave?.backups.first?.auto == "import")
    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let now = 1794041000.0   // 2026-11-07 08:43（UTC），周六
    let cloudOnly = Account.sample(["key": "c@example.com", "kind": "oauth", "can": ["browser": true],
                                    "browser": ["cloud_synced_epoch": 1793990000,
                                                "backups": [["id": "20261101-022640", "at_epoch": 1793500000, "size": 2048, "files": 3, "auto": "migrate"]]]],
                                   tool: .claude).browser
    func setupDoc(_ step: String, _ action: String) -> BrowserSetup? {
        Account.sample(["key": "s@example.com", "kind": "oauth", "can": ["browser": true],
                        "browser": ["setup": ["ready": false, "step": step, "action": action, "steps": [["id": step, "done": false]]]]], tool: .claude).browser?.setup
    }
    let grace = all.first { $0.key == "grace@example.com" }?.browser, erin = all.first { $0.key == "erin@example.com" }?.browser
    let offer = carol?.browser?.offer
    check("启用了独立浏览器的用 CCA-Chromium；没启用的用这台 Mac 上的 Google Chrome，也打得开，另外说换过去差哪一步、为什么（cca 写的那句原样显示）；旧版 cca 没有这几项",
          bob?.kind == .ccaChromium && bob?.setup?.ready == true && bob?.setup?.canContinue == false && bob?.canSwitch == false
          && bob?.setup?.team == "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"
          && carol?.browser?.usesChrome == true && carol?.browser?.setup?.ready == true && carol?.browser?.canSwitch == true && carol?.browser?.config == nil
          && offer?.left == 1 && offer?.admin == true && offer.map(Texts.browserStep) == "给这个账号启用" && offer?.action.map(Texts.browserStepAction) == "启用"
          && offer?.why == "「书房组」的 Pro 套餐还有 18 个名额（已用 2/20）" && dave?.offer?.action == .enroll && dave?.canSwitch == true
          && erin?.kind == nil && erin?.setup == nil && erin?.config == nil && erin?.canSwitch == false && erin?.usesChrome == false)
    check("state 里启用了的有云端、内核、能指定机型和系统（管理员的改 Team 定的那一份，说清楚别的 Mac 也会换）；用 Google Chrome 的都没有",
          bob?.cloud == .save && bob?.kernel?.auto == true && bob?.kernel?.version == "159.0.8154.108-cca.3" && bob?.kernel?.newer == nil
          && bob?.config?.pick?.model == "apple-m4-air13-8g" && bob?.config?.pick?.os == "15.8.4" && bob?.config?.pick?.team == true
          && grace?.kernel?.auto == false && grace?.kernel?.newer == "159.0.8154.108-cca.3" && grace?.config?.pick?.team == false
          && grace?.config?.pick?.model == "host" && grace?.config?.pick?.os == "26.7.4"
          && carol?.browser?.cloud == nil && carol?.browser?.kernel == nil && carol?.browser?.config?.pick == nil && dave?.cloud == nil && erin?.kernel == nil
          && bob?.config?.pick.map { Texts.browserPickHelp($0, team: "书房组") }
              == "默认用这台 Mac 的真实硬件，也能选网站看到的是哪种 Mac、哪一版 macOS。这是「书房组」定的，拿到这个账号的 Mac 都会换")
    check("每一步的标题和按钮：安装、启用、名额满了、对名单、同步，4.1.0 的几个测试版的激活、续上都有；要请管理员做的没有按钮",
          [("service", "activate", "激活浏览器服务", "激活…"), ("service", "renew", "续上浏览器服务", "续上…"), ("kernel", "install", "安装专属的浏览器", "安装"),
           ("slot", "enable", "给这个账号启用", "启用"), ("slot", "enroll", "给这个账号启用", "启用"), ("slot", "upgrade", "独立浏览器的名额满了", "处理…"),
           ("slot", "roster", "和授权网关对一遍名单", "再试一次"), ("slot", "sync", "同步 Team 的配置", "同步")].allSatisfy { step, act, title, button in
              let s = setupDoc(step, act)
              return s.map(Texts.browserStep) == title && s?.action.map(Texts.browserStepAction) == button && s?.canContinue == true
          } && setupDoc("slot", "ask").map(Texts.browserStep) == "请 Team 的管理员启用" && setupDoc("slot", "ask")?.canContinue == false)
    check("网站看到的是什么样的电脑：机型 · 芯片 · macOS 的版本（用真实硬件的只写真实硬件，不写芯片和系统）；用 Google Chrome 的就写它；还没打开过的说什么时候定；旧版 cca 只有芯片",
          Texts.browserComputer(bob) == "MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.4" && Texts.browserComputer(grace) == "真实硬件"
          && Texts.browserComputer(carol?.browser) == "Google Chrome" && Texts.browserComputerNote(carol?.browser) == "用这个账号自己的资料和出口打开"
          && Texts.browserComputer(nil) == "第一次打开时定下来" && Texts.browserHardware(nil) == nil)
    func sample(_ state: String, theirs: Bool = true, nowHost: Bool = false, theirsHost: Bool = false) -> BrowserProfile? {
        var config: [String: Any] = ["state": state, "team": "书房组"]
        if nowHost { config["now"] = ["model": "真实硬件", "chip": "Apple M4", "os": "26.7.4", "host": true] }
        if theirs {
            config["theirs"] = theirsHost ? ["model": "真实硬件", "chip": "Apple M4", "os": "26.7.4", "host": true]
                : ["model": "MacBook Air (13-inch, 2025)", "chip": "Apple M4"]
        }
        return Account.sample(["key": "x@example.com", "kind": "oauth", "can": ["browser": true], "browser": ["config": config]], tool: .claude).browser
    }
    func note(_ state: String, theirs: Bool = true, nowHost: Bool = false, theirsHost: Bool = false) -> String {
        Texts.browserComputerNote(sample(state, theirs: theirs, nowHost: nowHost, theirsHost: theirsHost))
    }
    check("还没打开过的：Team 定了用真实硬件的直接写它，指定了机型的在下面那句里说",
          Texts.browserComputer(sample("first", theirsHost: true)) == "真实硬件" && Texts.browserComputer(sample("first")) == "第一次打开时定下来")
    check("和 Team 定的一样不一样：一句话说清楚；不一样的说 Team 定的是什么",
          Texts.browserComputerNote(bob) == "网站看到的电脑，和「书房组」定的一致"
          && Texts.browserComputerNote(grace) == "网站看到的就是这台 Mac，和「书房组」定的不一样（MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.3）"
          && note("synced", theirs: false, nowHost: true) == "网站看到的就是这台 Mac，和「书房组」定的一致"
          && note("pending") == "「书房组」换了新的一版（MacBook Air (13-inch, 2025) · Apple M4），下次打开时换上"
          && note("pending", theirsHost: true) == "「书房组」换了新的一版（每台 Mac 用自己的真实硬件），下次打开时换上"
          && note("differs", theirsHost: true) == "网站看到的电脑，和「书房组」定的不一样（每台 Mac 用自己的真实硬件）"
          && note("first") == "用「书房组」定的：MacBook Air (13-inch, 2025) · Apple M4" && note("first", theirs: false) == "用「书房组」定的那一份"
          && note("first", theirsHost: true) == "第一次打开时用这台 Mac 自己的硬件（「书房组」定的）"
          && note("none") == "网站看到的电脑：定下来以后一直是这一台" && Texts.browserComputerNote(nil) == "网站看到的电脑：定下来以后一直是这一台")
    let real = Account.sample(["key": "x@example.com", "kind": "oauth", "can": ["browser": true],
                               "browser": ["config": ["state": "none", "now": ["model": "真实硬件", "chip": "Apple M4", "cores": 10, "gpu_cores": NSNull(), "memory_gb": 16,
                                                                               "screen": NSNull(), "os": "26.7.4", "storage_gb": 512, "host": true],
                                                      "pick": ["model": "host", "os": "26.7.4", "team": false]]]], tool: .claude).browser
    check("用这台 Mac 的真实硬件（过验证，4.1.6 起的默认）：网站看到的是它，不写它的芯片和系统；没有屏幕、GPU 的核数；旧版 cca 不给 host 的当不是",
          real?.config?.now?.host == true && real?.config?.now?.screen == nil && real?.config?.now?.gpuCores == nil && real?.config?.pick?.model == "host"
          && Texts.browserComputer(real) == "真实硬件"
          && Texts.browserComputerNote(real) == "网站看到的就是这台 Mac，和它上面的 Chrome 一样"
          && grace?.config?.now?.host == true && bob?.config?.now?.host == false
          && Texts.browserDetail(real, now: 1794041000, calendar: utc) == "还没打开过这个账号的浏览器")
    check("悬停说细节：几核、内存、屏幕、系统（用真实硬件的不写），编号的前 8 位、哪天在哪台设备上建的、用的哪一版内核；导入的说从哪来；还没打开过的照说",
          Texts.browserDetail(bob, now: now, calendar: utc)
              == "10 核，8 核 GPU，内存 16 GB，硬盘 512 GB，屏幕 1470×956，macOS 15.8.4\n资料编号 9f2c41d0，11 月 1 日在 mini 上建的\n内核 CCA-Chromium 159.0.8154.108-cca.3，跟着自动更新"
          && Texts.browserDetail(grace, now: now, calendar: utc).hasPrefix("资料编号 ")
          && Texts.browserDetail(grace, now: now, calendar: utc).hasSuffix("\n内核停在 CCA-Chromium 159.0.8154.108-cca.2（这台 Mac 上已经有 159.0.8154.108-cca.3）")
          && Texts.browserDetail(dave, now: now, calendar: utc).hasSuffix("在 mac-air 上建的\n从 mac-air 导入（11 月 5 日导出）")
          && Texts.browserDetail(carol?.browser, now: now, calendar: utc) == "还没打开过这个账号的浏览器")
    check("硬盘整 TB 的说 TB，和终端里一样",
          Texts.diskText(512) == "512 GB" && Texts.diskText(1024) == "1 TB" && Texts.diskText(8192) == "8 TB" && Texts.diskText(1536) == "1536 GB")
    check("上次备份：这台 Mac 上的、云端的里面最近的一次（今天的写几点、昨天的「昨天 几点」）；都没有就没有这一行",
          Texts.browserBackedUp(bob, now: now, calendar: utc) == "上次备份：08:34，在这台 Mac 上"
          && Texts.browserBackedUp(dave, now: now, calendar: utc) == "上次备份：昨天 18:33，在这台 Mac 上"
          && Texts.browserBackedUp(cloudOnly, now: now, calendar: utc) == "上次备份：昨天 18:33，在云端"
          && Texts.browserBackedUp(carol?.browser, now: now, calendar: utc) == nil && Texts.browserBackedUp(nil, now: now, calendar: utc) == nil)
    check("上次备份下面说自动同步怎么样：用过、还没存的说退出后存；关着的照说；用 Google Chrome 的没有这一句",
          bob?.sync?.auto == true && bob?.sync?.pending == true && Texts.browserSyncNote(bob) == "退出浏览器后自动存到云端"
          && grace?.sync?.auto == false && Texts.browserSyncNote(grace) == "自动同步关着" && carol?.browser?.sync == nil && Texts.browserSyncNote(dave) == nil)
    check("「浏览器」那一页一行里的小字：上次备份，自动同步有话要说的接在后面；没用过、没备份过的照说",
          Texts.browsersNote(bob, now: now, calendar: utc) == "上次备份：08:34，在这台 Mac 上。退出浏览器后自动存到云端"
          && Texts.browsersNote(grace, now: now, calendar: utc) == "还没备份过" && Texts.browsersNote(carol?.browser, now: now, calendar: utc) == "还没用过"
          && Texts.browsersNote(dave, now: now, calendar: utc) == "上次备份：昨天 18:33，在这台 Mac 上" && Texts.browsersNote(nil, now: now, calendar: utc) == "还没用过")
    func row(_ state: String) -> String {
        let config: [String: Any] = ["state": state, "team": "书房组", "theirs": ["model": "MacBook Air (13-inch, 2025)", "chip": "Apple M4"]]
        return Texts.browsersNote(Account.sample(["key": "x@example.com", "kind": "oauth", "can": ["browser": true],
                                                  "browser": ["used": true, "config": config]], tool: .claude).browser, now: now, calendar: utc)
    }
    check("「浏览器」那一页一行：Team 换了新的一版、还没换上的先说一句（那一行写的还是网站现在看到的那一台），再说上次备份；别的不说",
          row("pending") == "「书房组」换了新的一版（MacBook Air (13-inch, 2025) · Apple M4），下次打开时换上。还没备份过"
          && row("synced") == "还没备份过" && row("differs") == "还没备份过" && row("first") == "还没备份过")
    check("「自动同步」那张卡片：都开着、都关着只说它做什么，有几个单独关着的数出来，一个能存的都没有时说为什么；页头的按钮照有没有要同步的写",
          Texts.browsersSyncAbout(on: 2, of: 2) == Texts.browserSyncHelp && Texts.browsersSyncAbout(on: 0, of: 2) == Texts.browserSyncHelp
          && Texts.browsersSyncAbout(on: 1, of: 3) == Texts.browserSyncHelp + "现在 3 个账号里有 2 个关着。" && Texts.browsersSyncAbout(on: 0, of: 0).hasPrefix("还没有能存到云端的账号")
          && Texts.browsersSave(true) == "全部备份并同步" && Texts.browsersSave(false) == "全部备份")
    check("「恢复到」里的一份：什么时候、为什么、多大（和 cca 的 size_text 一样 1000 进位）",
          bob.map { Texts.browserBackupItem($0.backups[0], now: now, calendar: utc) } == "08:34 · 手动备份 · 1.0 MB"
          && bob.map { Texts.browserBackupItem($0.backups[1], now: now, calendar: utc) } == "昨天 07:41 · 恢复前自动备份 · 988 KB"
          && dave.map { Texts.browserBackupItem($0.backups[0], now: now, calendar: utc) } == "昨天 18:33 · 导入前自动备份 · 52 KB"
          && cloudOnly.map { Texts.browserBackupItem($0.backups[0], now: now, calendar: utc) } == "周日 02:26 · 换浏览器前自动备份 · 2 KB"
          && Texts.browserSize(999) == "999 B" && Texts.browserSize(1_500_000_000) == "1.5 GB",
          ([bob?.backups.first, bob?.backups.last, dave?.backups.first, cloudOnly?.backups.first].compactMap { $0 }
              .map { Texts.browserBackupItem($0, now: now, calendar: utc) }).joined(separator: " / "))
    check("导出的文件名：账号的名字（/、: 换成 -）+「 浏览器资料.ccab」",
          AppModel.browserFileName(Account.sample(["key": "a/b:c(x@example.com)", "alias": "a/b:c", "name": "a/b:c", "kind": "oauth"], tool: .claude))
              == "a-b-c 浏览器资料.ccab")
}

@MainActor func browserModelTests() async {
    section("账号专属的浏览器：App 里的备份、恢复、导出、导入、安装引导、换配置")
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
                return response(0, [.result(ResultEvent(code: .browserBackup, message: "在这台 Mac 上备份好了 工作 的浏览器资料（1.0 MB）", tool: .claude, key: bobKey))])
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
          && m.toast?.text == "在这台 Mac 上备份好了 工作 的浏览器资料（1.0 MB）" && t.requests.filter { $0.arguments == ["_gui", "state"] }.count > states,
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

    // 还没准备好的账号（carol 启用了独立浏览器，这台 Mac 还没拿到它的配置）：「网页版」照样点得了，cca 先一步步弄好再接着打开；账号页上的按钮从差的那一步开始
    let waiting = fixtureState(state, "carol@example.com", browser: [
        "setup": ["ready": false, "step": "slot", "action": "sync", "why": "这台 Mac 还没有拿到它的配置：同步一次 Team 就好",
                  "steps": [["id": "kernel", "done": true], ["id": "slot", "done": false]]], "used": false, "keep": 5, "backups": []])
    let cfgGrant = "browser_config:grace-example-com-0d1e2f:team"
    let cfgAsk = ConsentEvent(item: .browserConfig, scope: "grace-example-com-0d1e2f:team", grant: cfgGrant, title: "更换 grace@example.com 的浏览器配置",
                              question: "让 grace@example.com 的浏览器改用「书房组」定的配置吗？", detail: "网站会当成换了一台电脑", severity: .warn, defaultYes: true)
    func setupTransport(_ hello: String, _ state: String) -> ScriptedTransport {
        ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(3) == ["browser", "config", "team"] {
                guard r.grants.contains(cfgGrant) else { return response(3, [.consent(cfgAsk), .fail(FailEvent(code: .error, message: "要先同意"))]) }
                return response(0, [.result(ResultEvent(code: .browserConfig, message: "换成了「书房组」定的配置，下次打开时生效", tool: .claude, key: a.last))])
            }
            if a.prefix(3) == ["browser", "kernel", "auto"] {
                return response(0, [.result(ResultEvent(code: .browserKernel, message: "工作 停在 1.0 这一版内核", tool: .claude, key: a.last))])
            }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
    }
    let t4 = setupTransport(hello, waiting)
    let m4 = makeModel(t4, prompter: ScriptedPrompter([true]))
    await m4.start()
    guard let carol4 = m4.account(carolRef), let bob4 = m4.account(bobRef) else {
        check("演示数据里有 bob、carol", false)
        m4.shutdown()
        return
    }
    m4.openWeb(carolRef)
    check("还没准备好时点「网页版」：提问会话 cca web KEY（弄好了接着打开），不是直接打开",
          m4.webReachable(carol4) && t4.started == [["web", "carol@example.com"]] && m4.activity(carolRef) == nil, "\(t4.started)")
    m4.dismissSheet()
    m4.browserSetup(carol4)
    m4.browserSetup(bob4)
    check("「同步」：提问会话 cca browser setup KEY；都好了的账号不开", t4.started.last == ["browser", "setup", "carol@example.com"] && t4.started.count == 2, "\(t4.started)")
    m4.dismissSheet()
    m4.openWeb(bobRef)
    check("都好了的账号照旧直接打开", await waitUntil { t4.requests.contains { $0.arguments == ["web", bobKey] } } && t4.started.count == 2)
    let graceRef = AccountRef(tool: .claude, key: "grace@example.com")
    m4.browserConfig(graceRef, team: true)
    let switching = m4.browserWorking[graceRef]
    check("「改用 Team 的…」：进行中说「正在换配置…」；cca 先要同意，同意了带着授权重跑，提示 cca 的那句话",
          await waitUntil { m4.browserWorking[graceRef] == nil } && switching == Texts.browserSwitching
          && t4.requests.filter { $0.arguments == ["browser", "config", "team", "grace@example.com"] }.map(\.grants) == [[], [cfgGrant]]
          && m4.toast?.text == "换成了「书房组」定的配置，下次打开时生效", "\(m4.toast?.text ?? "")")
    let asked = t4.started.count
    m4.browserConfigSet(bob4)
    m4.dismissSheet()
    m4.browserConfigSet(carol4)
    check("「机型和系统…」：提问会话 cca browser config set KEY（cca 问哪一款、哪一版）；没有独立浏览器的账号不开",
          t4.started.count == asked + 1 && t4.started.last == ["browser", "config", "set", bobKey], "\(t4.started)")
    let kernelRuns = { t4.requests.map(\.arguments).filter { $0.prefix(3) == ["browser", "kernel", "auto"] } }
    check("「自动更新内核」照 cca 的：bob 跟着，grace 停着", m4.browserKernelAuto(bob4) && m4.account(graceRef).map(m4.browserKernelAuto) == false)
    m4.setBrowserKernelAuto(bobRef, on: true)
    m4.setBrowserKernelAuto(carolRef, on: false)
    m4.setBrowserKernelAuto(bobRef, on: false)
    let shown = !m4.browserKernelAuto(bob4) && m4.browserKernelPending[bobRef] == false
    check("关掉「自动更新内核」：cca browser kernel auto off KEY，进行中先显示成关着，提示 cca 的那句话；本来就是这样的、用 Google Chrome 的不发命令",
          await waitUntil { m4.browserKernelPending[bobRef] == nil } && shown && kernelRuns() == [["browser", "kernel", "auto", "off", bobKey]]
          && m4.toast?.text == "工作 停在 1.0 这一版内核", "\(kernelRuns()) \(m4.toast?.text ?? "")")
    m4.shutdown()

    // 「浏览器」那一页：所有账号放在一起，各自开关自动同步、一起开关、一起备份
    func pageTransport(_ hello: String, part: Bool = false) -> ScriptedTransport {
        ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a == ["browser", "backup", "--all"] {
                return part ? response(1, [.fail(FailEvent(code: .browserBackupPart, message: "备份好了 1 个账号的浏览器。没备份成的：grace@example.com（空间不够）"))])
                    : response(0, [.result(ResultEvent(code: .browserBackupAll, message: "备份好了 3 个账号的浏览器，1 个在云端也有了"))])
            }
            if a == ["browser", "sync", "now", "--all"] {
                return response(0, [.result(ResultEvent(code: .browserSyncNow, message: "2 个账号的浏览器和云端同步好了"))])
            }
            if a.prefix(3) == ["browser", "sync", "now"] {
                return part ? response(1, [.fail(FailEvent(code: .browserSyncPart, message: "没同步成。工作：云端连不上"))])
                    : response(0, [.result(ResultEvent(code: .browserSyncNow, message: "工作：存到云端了", tool: .claude, key: a.last))])
            }
            if a.contains("sync") {
                return response(0, [.result(ResultEvent(code: .browserSync, message: a.last == "--all" ? "2 个账号一起改了" : "改了一个账号", tool: a.last == "--all" ? nil : .claude))])
            }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
    }
    let t7 = pageTransport(hello)
    let m7 = makeModel(t7)
    await m7.start()
    check("这一页列用得了专属浏览器的账号，照侧栏里工具和账号的先后；cca 会自动同步时才有",
          m7.browsersAvailable && m7.browserAccounts.allSatisfy(\.can.browser) && Set(m7.browserAccounts.map(\.ref)).isSuperset(of: [bobRef, carolRef, graceRef])
          && m7.browserAccounts.map(\.ref) == m7.listedTools.flatMap { m7.accounts($0) }.filter(\.can.browser).map(\.ref))
    if let b7 = m7.account(bobRef), let g7 = m7.account(graceRef), let c7 = m7.account(carolRef) {
        check("自动同步照 cca 的：bob 开着，grace 关着，用 Google Chrome 的没有", m7.browserSyncAuto(b7) && !m7.browserSyncAuto(g7) && !m7.browserSyncAuto(c7))
        m7.setBrowserSync(bobRef, on: true)
        m7.setBrowserSync(carolRef, on: true)
        m7.setBrowserSync(bobRef, on: false)
        let flipped = !m7.browserSyncAuto(b7) && m7.browserSyncPending[bobRef] == false
        check("关掉一个账号的：cca browser sync off KEY，进行中先显示成关着，提示 cca 的那句话；本来就是这样的、没有这一项的不发命令",
              await waitUntil { m7.browserSyncPending[bobRef] == nil } && flipped && runs(t7) == [["browser", "sync", "off", bobKey]] && m7.toast?.text == "改了一个账号",
              "\(runs(t7)) \(m7.toast?.text ?? "")")
        m7.setBrowserSyncAll(on: true)
        m7.setBrowserSyncAll(on: false)
        m7.setBrowserSync(graceRef, on: true)
        let all = m7.browserSyncAuto(g7) && m7.browserSyncAllPending == true
        check("总开关：cca browser sync on --all，进行中每一行都先显示成开着，这中间别的开关不再发命令",
              await waitUntil { m7.browserSyncAllPending == nil } && all && runs(t7).suffix(1) == [["browser", "sync", "on", "--all"]] && runs(t7).count == 2
              && m7.toast?.text == "2 个账号一起改了", "\(runs(t7))")
        m7.browserBackupAll()
        m7.browserBackupAll()
        let saving = m7.browserSavingAll && m7.browserBusy(b7)
        check("「全部备份并同步」：cca browser backup --all 只发一次，做的时候各个账号的浏览器先别动，提示 cca 的那句话",
              await waitUntil { !m7.browserSavingAll } && saving && runs(t7).filter { $0 == ["browser", "backup", "--all"] }.count == 1
              && m7.toast?.text == "备份好了 3 个账号的浏览器，1 个在云端也有了" && !m7.browserBusy(b7), "\(runs(t7)) \(m7.toast?.text ?? "")")
        m7.browserSyncNow()
        m7.browserSyncNow()
        m7.browserBackupAll()
        let syncing = m7.browserSyncingAll && m7.browserBusy(b7)
        check("「全部同步」：cca browser sync now --all 只发一次，做的时候各个账号的浏览器先别动、不再一起备份，提示 cca 的那句话",
              await waitUntil { !m7.browserSyncingAll } && syncing && runs(t7).filter { $0 == ["browser", "sync", "now", "--all"] }.count == 1
              && runs(t7).filter { $0 == ["browser", "backup", "--all"] }.count == 1 && m7.toast?.text == "2 个账号的浏览器和云端同步好了" && !m7.browserBusy(b7),
              "\(runs(t7)) \(m7.toast?.text ?? "")")
        m7.browserSyncOne(bobRef)
        m7.browserSyncOne(bobRef)
        m7.browserSyncOne(graceRef)
        m7.browserSyncOne(carolRef)
        let one = m7.browserWorking == [bobRef: Texts.browserSyncing]
        check("「立即同步」：cca browser sync now KEY 只发一次，进行中说「正在和云端同步…」，提示 cca 的那句话；关了自动同步的、存不了云端的不发",
              await waitUntil { m7.browserWorking.isEmpty } && one && runs(t7).suffix(1) == [["browser", "sync", "now", bobKey]]
              && runs(t7).filter { $0.prefix(3) == ["browser", "sync", "now"] }.count == 2 && m7.toast?.text == "工作：存到云端了",
              "\(runs(t7)) \(m7.toast?.text ?? "")")
    } else { check("演示数据里有 bob、carol、grace", false) }
    m7.shutdown()
    let t8 = pageTransport(hello, part: true)
    let m8 = makeModel(t8)
    await m8.start()
    m8.browserBackupAll()
    _ = await waitUntil { !m8.browserSavingAll && m8.sheet != nil }
    if case .failure(let info)? = m8.sheet {
        check("有的账号没备份成：弹框说 cca 给的是哪几个、为什么", info.failure.code == .browserBackupPart && info.failure.message.contains("grace@example.com") && info.title == "有的账号没备份成")
    } else { check("有的账号没备份成：弹框说 cca 给的是哪几个、为什么", false) }
    m8.dismissSheet()
    m8.browserSyncOne(bobRef)
    _ = await waitUntil { m8.browserWorking.isEmpty && m8.sheet != nil }
    if case .failure(let info)? = m8.sheet {
        check("「立即同步」没同步成：弹框说 cca 给的原因", info.failure.code == .browserSyncPart && info.failure.message.contains("云端连不上") && info.title == "和云端同步失败")
    } else { check("「立即同步」没同步成：弹框说 cca 给的原因", false) }
    m8.shutdown()
    let t9 = pageTransport(hello.replacingOccurrences(of: #" "browser_sync": 1,"#, with: ""))
    let m9 = makeModel(t9)
    await m9.start()
    m9.openSharing(.browsers)
    m9.browserBackupAll()
    m9.setBrowserSyncAll(on: true)
    await m9.loadState()
    check("旧版 cca（hello 没有 browser_sync）：「共享与同步」页没有「浏览器」，要看它的看到 Team，不发命令",
          !m9.browsersAvailable && !m9.sharingViewSwitchable && m9.selection == .sharing && m9.sharingViewShown == .team && runs(t9).isEmpty, "\(runs(t9))")
    m9.shutdown()
    let t10 = pageTransport(hello.replacingOccurrences(of: #" "browser_sync_now": 1,"#, with: ""))
    let m10 = makeModel(t10)
    await m10.start()
    m10.browserSyncNow()
    m10.browserSyncOne(bobRef)
    await m10.loadState()
    check("4.1.1 的 cca（hello 没有 browser_sync_now）：只有「全部备份并同步」，不发 browser sync now（一起的、一个账号的）",
          m10.browsersAvailable && !m10.browserSyncNowAvailable && !runs(t10).contains { $0.prefix(3) == ["browser", "sync", "now"] }, "\(runs(t10))")
    m10.shutdown()

    // 没启用独立浏览器的账号（carol 用着 Google Chrome）：「网页版」直接打开；「更多」里的「换成独立浏览器…」是同一条安装引导
    let t6 = setupTransport(hello, state)
    let m6 = makeModel(t6)
    await m6.start()
    if let c6 = m6.account(carolRef) {
        m6.openWeb(carolRef)
        check("用 Google Chrome 的账号：「网页版」直接打开，不先装什么", await waitUntil { t6.requests.contains { $0.arguments == ["web", "carol@example.com"] } } && t6.started.isEmpty)
        m6.browserSetup(c6)
        check("「换成独立浏览器…」：提问会话 cca browser setup KEY", t6.started == [["browser", "setup", "carol@example.com"]], "\(t6.started)")
    } else { check("演示数据里有 carol", false) }
    m6.shutdown()

    // 旧版 cca（没有表单）：还没准备好的账号不开提问会话
    let t5 = setupTransport(tinyHello, waiting)
    let m5 = makeModel(t5)
    await m5.start()
    if let c5 = m5.account(carolRef) {
        m5.openWeb(carolRef)
        check("cca 不支持表单时：「网页版」照旧直接打开，由 cca 说差什么",
              await waitUntil { t5.requests.contains { $0.arguments == ["web", "carol@example.com"] } }
              && m5.webReachable(c5) == c5.can.web && t5.started.isEmpty)
    } else { check("演示数据里有 carol", false) }
    m5.shutdown()
}

/// 演示数据里换掉一个账号的 `browser`（state.json 里的账号都打得开）
private func fixtureState(_ state: String, _ key: String, browser: [String: Any]) -> String {
    guard var doc = (try? JSONSerialization.jsonObject(with: Data(state.utf8))) as? [String: Any], var tools = doc["tools"] as? [[String: Any]] else { return state }
    for i in tools.indices {
        guard var accounts = tools[i]["accounts"] as? [[String: Any]], let at = accounts.firstIndex(where: { $0["key"] as? String == key }) else { continue }
        accounts[at]["browser"] = browser
        tools[i]["accounts"] = accounts
    }
    doc["tools"] = tools
    return (try? JSONSerialization.data(withJSONObject: doc)).map { String(decoding: $0, as: UTF8.self) } ?? state
}
