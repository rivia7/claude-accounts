import AVFoundation
import Foundation

// 提问会话（PROTOCOL 4.6）：ask 事件、答案的格式、流程的状态机、真进程的答案管道。

private func ask(_ seq: Int, _ fields: [PromptField]) -> CcaEvent {
    .ask(AskEvent(seq: seq, q: "t.q", title: "", message: "", fields: fields))
}

func flowProtocolTests() async {
    section("提问会话：事件和环境")
    let line = #"{"v":1,"ev":"ask","seq":3,"q":"add.node","title":"T","message":"M","zz_future":1,"fields":[{"id":"v","kind":"choice","label":"出口节点","default":"2","zz":1,"options":[{"value":"1","label":"US-A","note":"已被 x 使用"},{"value":2,"label":"US-B"}]}]}"#
    let e = EventLog.parseLine(Data(line.utf8))?.ask
    check("ask 事件解码（选项的 value 是数字也收）", e?.seq == 3 && e?.q == "add.node" && e?.fields.first?.options.map(\.value) == ["1", "2"]
          && e?.fields.first?.defaultValue == "2" && e?.isDisplayable == true)
    check("类型是 ask", EventLog.parseLine(Data(line.utf8))?.type == .ask)
    check("没有序号的 ask 当作不认识的事件", EventLog.parseLine(Data(#"{"v":1,"ev":"ask","fields":[]}"#.utf8)) == .other("ask"))
    func displayable(_ fields: [PromptField]) -> Bool { AskEvent(seq: 1, q: "x", title: "", message: "", fields: fields).isDisplayable }
    check("不认识的字段类型不能显示", !displayable([PromptField(id: "a", kind: PromptKind(rawValue: "zz_new"))]))
    check("没有选项的选择题不能显示", !displayable([PromptField(id: "a", kind: .choice)]))
    check("没有字段的一页不能显示", !displayable([]))
    let env = CcaEnvironment.make(base: ["PATH": "/usr/bin", "CCA_PROMPT": "1"], home: "/h")
    check("平时不带 CCA_PROMPT（继承来的也去掉）", env["CCA_PROMPT"] == nil)
    let env2 = CcaEnvironment.make(base: ["PATH": "/usr/bin"], home: "/h", extra: ["CCA_PROMPT": "1"])
    check("extra 里不能设 CCA_PROMPT", env2["CCA_PROMPT"] == nil)
    check("提问会话才设 CCA_PROMPT=1", CcaEnvironment.make(base: ["PATH": "/usr/bin"], home: "/h", prompt: true)["CCA_PROMPT"] == "1")
    check("hello 的 prompt", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"prompt":1}"#.utf8)))?.prompt == 1)
    check("旧版 cca 的 hello 没有 prompt", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(tinyHello.utf8)))?.prompt == nil)
    check("答案一行一个：文字去掉前后空白和换行", FlowModel.oneLine("  a\nb\r ", .text) == "a b")
    check("密文只去掉换行，空格原样", FlowModel.oneLine(" k e\ny\r\n", .secret) == " k ey")
    let handoff = Handoff.addAccount(prefix: ["codex"], product: "ChatGPT")
    check("添加账号能在 App 里问完，账号的会话不行",
          handoff.inApp && Handoff.addAPI().inApp && !Handoff.session(prefix: [], key: "k", name: "n", directory: "/").inApp)
    check("账号表、配置路由器、配置本机 Clash 能在 App 里问完，但要 cca 够新（hello.forms）",
          [Handoff.edit(prefix: []), .routerSetup, .localSetup].allSatisfy { $0.inApp && $0.needsForms } && !handoff.needsForms)
    let form = #"{"v":1,"ev":"ask","seq":1,"q":"edit.form","title":"","message":"M","submit":"保存","fields":[{"id":"n0","kind":"choice","label":"a","section":"官方账号","style":"menu","options":[{"value":"US-A","label":"US-A","note":""}]},{"id":"c","kind":"code","label":"要加的配置","value":"listeners:\n  - x"}]}"#
    let fe = EventLog.parseLine(Data(form.utf8))?.ask
    check("表单：分组、弹出菜单、提交按钮的说法解码；只显示的代码块能显示",
          fe?.submit == "保存" && fe?.fields.first?.section == "官方账号" && fe?.fields.first?.style == "menu" && fe?.fields.last?.kind == .code
          && fe?.fields.last?.value == "listeners:\n  - x" && fe?.isDisplayable == true)
    check("删除账号、换 key 的命令", Handoff.remove(prefix: ["codex"], key: "k", name: "n").arguments == ["codex", "rm", "k"]
          && Handoff.apiKey(prefix: [], key: "k", name: "n").arguments == ["key", "k"])
    let proxy = Handoff.customProxy(prefix: ["agy"], key: "k", name: "工作")
    check("换自定义代理：cca [codex|agy] node use 账号，在 App 里问完（要 hello.forms）",
          proxy.arguments == ["agy", "node", "use", "k"] && proxy.inApp && proxy.needsForms && proxy.title == "给 工作 换上自定义代理")
    if let s = loadFixture(StateDoc.self, "state.json") {
        let all = s.tools.flatMap(\.accounts)
        check("can.custom_proxy：Team 锁定了节点的官方账号不能换，别的（第三方 API 账号也算）能",
              all.contains { $0.pinned && !$0.can.customProxy } && all.filter { !($0.kind == .oauth && $0.pinned) }.allSatisfy(\.can.customProxy)
              && all.contains { $0.kind == .api && $0.can.customProxy })
    }
    check("旧版 cca 没有 can.custom_proxy：当作不能",
          !Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["check": true]], tool: .claude).can.customProxy)
    // 时区跟出口（cca 3.9.3 起）：`exit_tz`（旧版没有当作开着）、`can.exit_tz`（旧版没有当作不能）；命令不占闸门、不跑完为止
    let tz = CcaCommand.exitTz(.codex, key: "工作(bob@example.com)", on: false)
    check("命令：[codex|agy] tz KEY on|off（不占闸门、不跑完为止、60 秒）",
          tz.arguments == ["codex", "tz", "工作(bob@example.com)", "off"]
          && CcaCommand.exitTz(.claude, key: "k", on: true).arguments == ["tz", "k", "on"]
          && CcaCommand.exitTz(.agy, key: "k", on: true).arguments == ["agy", "tz", "k", "on"]
          && tz.gate == nil && !tz.runsToCompletion && tz.timeout == 60 && tz.key == "工作(bob@example.com)" && tz.tool == .codex)
    check("exit_tz 是认得的结果", ResultCode.allKnown.contains(.exitTz))
    if let s = loadFixture(StateDoc.self, "state.json") {
        let all = s.tools.flatMap(\.accounts)
        check("can.exit_tz：官方账号有、第三方 API 账号没有；exit_tz 开着的、关着的都有",
              all.filter { $0.kind == .oauth }.allSatisfy(\.can.exitTz) && all.filter(\.isAPI).allSatisfy { !$0.can.exitTz }
              && all.contains { !$0.exitTz } && all.contains { $0.exitTz && $0.can.exitTz })
    }
    let oldTz = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["check": true]], tool: .claude)
    check("旧版 cca 没有 exit_tz、can.exit_tz：当作开着、不给开关", oldTz.exitTz && !oldTz.can.exitTz)
    // 时区、语言和出口对不对得上（exit_match，cca 4.1.0 起）：照 cca 说的显示，不自己比
    check("exit_mismatch 是认得的同意项、失败原因", ConsentItem.allKnown.contains(.exitMismatch) && FailCode.allKnown.contains(.exitMismatch))
    func match(_ d: [String: Any]) -> ExitMatch? { Account.sample(["key": "a@example.com", "kind": "oauth", "exit_match": d], tool: .claude).exitMatch }
    check("exit_match：对不上的会问，选过不再问的、说不准的不算；旧版 cca 没有、没测过的是 nil",
          match(["result": "mismatch", "muted": false, "message": "M"])?.willAsk == true && match(["result": "mismatch", "muted": true, "message": "M"])?.willAsk == false
              && match(["result": "zz_new", "message": "M"])?.willAsk == false && oldTz.exitMatch == nil)
    if let s = loadFixture(StateDoc.self, "state.json") {
        let all = s.tools.flatMap(\.accounts).compactMap(\.exitMatch)
        check("state：对得上的没有话，对不上的有", all.contains { $0.result == .ok && $0.message.isEmpty } && all.contains { $0.willAsk && !$0.message.isEmpty })
    }
    check("node_pinned 是认得的失败原因", FailCode.allKnown.contains(.nodePinned))
    // 模型检测（PROTOCOL 3.6）：命令、结论的说法；旧版 cca 没有 can.fingerprint、fingerprint
    let fp = CcaCommand.fingerprint(.agy, key: "工作(bob@example.com)")
    check("命令：[codex|agy] fingerprint KEY --json（不占闸门、不跑完为止；排着队时要等前面的账号，等得很久）",
          fp.arguments == ["agy", "fingerprint", "工作(bob@example.com)", "--json"]
          && CcaCommand.fingerprint(.claude, key: "k").arguments == ["fingerprint", "k", "--json"]
          && fp.gate == nil && !fp.runsToCompletion && !fp.isBackground && fp.timeout >= 6 * 3600 && fp.key == "工作(bob@example.com)" && fp.tool == .agy)
    let ft = CcaCommand.fpThreshold(.codex, percent: 70)
    check("命令：[codex|agy] fingerprint threshold 百分比（只改 config.json：闸门 fp-threshold、等得不久）；fp_threshold 是认得的结果码",
          ft.arguments == ["codex", "fingerprint", "threshold", "70"] && CcaCommand.fpThreshold(.claude, percent: 45).arguments == ["fingerprint", "threshold", "45"]
          && ft.gate == "fp-threshold" && ft.timeout <= 60 && !ft.runsToCompletion && !ft.isBackground && ft.tool == .codex && ft.key == nil
          && ResultCode.allKnown.contains(.fpThreshold))
    let rv = CcaCommand.reviewer(.claude, .account(.agy, id: "erin-example-com-5e6f7a"))
    check("命令：reviewer 工具:账号的 id、off（只改 config.json：闸门 reviewer、等得不久）；评 Claude Code 的会话的没有前缀、和工具无关；reviewer 是认得的结果码",
          rv.arguments == ["reviewer", "agy:erin-example-com-5e6f7a"] && CcaCommand.reviewer(.claude, .off).arguments == ["reviewer", "off"]
          && rv.gate == "reviewer" && rv.timeout <= 60 && !rv.runsToCompletion && !rv.isBackground && rv.tool == nil && rv.key == nil
          && ResultCode.allKnown.contains(.reviewer))
    let cxr = CcaCommand.reviewer(.codex, .account(.claude, id: "bob-example-com-1a2b3c")), agr = CcaCommand.reviewer(.agy, .off)
    check("命令：评 Codex、Antigravity 的会话的（4.1.6 起）前缀是它们的（cca codex|agy reviewer），工具是它们（没启用时不跑），同一个闸门",
          cxr.arguments == ["codex", "reviewer", "claude:bob-example-com-1a2b3c"] && agr.arguments == ["agy", "reviewer", "off"]
          && cxr.tool == .codex && agr.tool == .agy && cxr.key == nil && cxr.gate == "reviewer" && agr.gate == "reviewer" && cxr.timeout <= 60
          && CcaCommand.reviewerKnob(.agy, .model("opus")).arguments == ["agy", "reviewer", "--model", "opus"]
          && CcaCommand.reviewerKnob(.codex, .fast(nil)).arguments == ["codex", "reviewer", "--fast", "default"]
          && CcaCommand.reviewerKnob(.codex, .effort("high")).tool == .codex)
    let knobs: [ReviewerKnob] = [.model("gpt-6.3-astra"), .model(nil), .effort("high"), .effort(nil), .fast(true), .fast(false), .fast(nil)]
    check("命令：reviewer 换模型、思考强度、快速模式（不带账号：关着的时候 cca 不收）；改回默认的写 default",
          knobs.map { CcaCommand.reviewerKnob(.claude, $0).arguments.dropFirst().joined(separator: " ") }
              == ["--model gpt-6.3-astra", "--model default", "--effort high", "--effort default", "--fast on", "--fast off", "--fast default"]
          && knobs.allSatisfy { let c = CcaCommand.reviewerKnob(.claude, $0); return c.arguments.first == "reviewer" && c.gate == "reviewer" && c.timeout <= 60
              && !c.runsToCompletion && !c.isBackground && c.tool == nil && c.key == nil })
    check("fp_data、fp_recent、fp_busy、fp_admin、fp_offline 是认得的失败原因",
          [FailCode.fpData, .fpRecent, .fpBusy, .fpAdmin, .fpOffline].allSatisfy(FailCode.allKnown.contains))
    let oldFp = Account.sample(["key": "a@example.com", "kind": "oauth", "can": ["check": true]], tool: .claude)
    check("旧版 cca 没有 can.fingerprint、fingerprint：当作不能、没检测过", !oldFp.can.fingerprint && oldFp.fingerprint == nil)
    if let s = loadFixture(StateDoc.self, "state.json") {
        let all = s.tools.flatMap(\.accounts)
        let bob = all.first { $0.key == "工作(bob@example.com)" }?.fingerprint
        check("state 里账号的 fingerprint：两个系列，旗舰在前；疑似降智的要提醒",
              bob?.models.map(\.series) == ["fable", "opus"] && bob?.alarming == true && bob?.models.first?.shownVerdict == .ok)
        let erin = all.first { $0.key == "erin@example.com" }
        var utc = Calendar(identifier: .gregorian)
        utc.timeZone = TimeZone(identifier: "UTC")!
        check("说法：比出来的写最像参考库里的哪个模型（只供参考的注明）；额度用完的写 cca 的说明（同终端里的表格）",
              bob.map { Texts.fingerprintDetail($0.models[0]) } == "像 Claude Fable 5.2"
              && erin?.fingerprint.map { Texts.fingerprintDetail($0.models[0]) } == "像 Claude Fable 5.1，仅供参考，3 道题里 1 道没答出来"
              && bob.map { Texts.fingerprintToast($0) } == "模型检测：Fable 正常 98% · Opus 疑似降智 12%"
              && erin?.fingerprint.map { Texts.fingerprintDetail($0.models[1]) } == "API Error: Rate limit reached for requests")
        check("结论带着回答像要的模型的比例（和 cca 一样四舍五入）；不正常的说阈值、另外的像什么；下面说百分比是什么、阈值多少；旧的结论没有比例：只有结论",
              bob.map { Texts.fingerprintLabel($0.models[0]) } == "正常 98%"
              && bob.map { Texts.fingerprintLabel($0.models[1]) } == "疑似降智 12%"
              && bob.map { Texts.fingerprintDetail($0.models[1]) } == "阈值 60%，另有 86% 像 Claude Sonnet 5.5"
              && bob.flatMap { Texts.fingerprintScale($0) } == "百分比是回答像要的模型的比例，不到 60% 算疑似降智（在设置里改）"
              && erin?.fingerprint.map { Texts.fingerprintLabel($0.models[0]) } == "正常"
              && erin?.fingerprint.flatMap { Texts.fingerprintScale($0) } == nil
              && FingerprintModel.sampleShare(0.625).sharePercent == 63 && FingerprintModel.sampleShare(0.6249).sharePercent == 62
              && Texts.fingerprintAbout(.claude, threshold: 70) == "看看 Fable、Opus 是否疑似降智（回答像要的模型的比例不到 70% 算）。每天自动查两次，也可以手动查；一次要几分钟，会用掉一点额度。")
        let frank = all.first { $0.key == "frank@example.com" }?.fingerprint
        check("3.9.19 及以前记下的「像别家的模型」（other_vendor）也说疑似降智、要提醒",
              frank.map { Texts.fingerprintVerdict($0.models[0].shownVerdict) } == "疑似降智" && frank?.alarming == true)
        check("总览里放的是比出了结论的系列（concluded）：额度用完了的、账号用不了这个模型的不放；没有比例的旧结论只有结论",
              bob?.concluded.map(\.series) == ["fable", "opus"] && erin?.fingerprint?.concluded.map(\.series) == ["fable"]
              && frank?.concluded.map { Texts.fingerprintGlance($0) } == ["Astra 疑似降智"]
              && erin?.fingerprint.flatMap { Texts.fingerprintGlance($0.concluded) } == "模型检测：Fable 正常")
        let thr = s.config?.fingerprintThreshold
        check("config.fingerprint_threshold：三种工具各自的阈值、默认的、能选的；设置里的选项注明默认的，终端里改成了别的数也列上",
              thr?.percent(.claude) == 60 && thr?.percent(.codex) == 70 && thr?.percent(.agy) == 60 && thr?.defaultValue == 60
              && thr?.choices.first == 30 && thr?.choices.last == 95 && thr.map { $0.options(current: 62).contains(62) && $0.options(current: 60) == $0.choices } == true
              && Texts.fingerprintThresholdChoice(60, default: 60) == "60%（默认）" && Texts.fingerprintThresholdChoice(70, default: 60) == "70%"
              && Texts.fingerprintThresholdLabel(.codex) == "ChatGPT 的阈值")
        let lim = s.config?.sessionLimits
        check("config.session_limits：认得的几项照 cca 的先后、不认得的不要，分 Claude 和 ChatGPT、Gemini 两组（4.1.18 及以前的 cca 是一组，没有组名）",
              lim?.groups == [.init(who: .claude, keys: [.claudeMax, .claudeGap, .claudeAcct, .claudeBurst, .claudeGlobal]),
                              .init(who: .others, keys: [.max, .gap, .acct, .burst, .global])]
              && lim?.keys == SessionLimitsSetting.Key.allCases && lim?.items[.claudeMax]?.value == 3 && lim?.items[.claudeMax]?.defaultValue == 5
              && lim.map { SessionLimitsSetting(items: $0.items.filter { !$0.key.isClaude }).groups } == [.init(who: .all, keys: [.max, .gap, .acct, .burst, .global])]
              && [.claude, .others, .all].map(Texts.sessionLimitsTitle) == ["Claude 的会话限制", "ChatGPT、Gemini 的会话限制", "会话限制"]
              && Texts.sessionLimitsCaption(split: true).contains("Claude 的默认更严") && !Texts.sessionLimitsCaption(split: false).contains("更严"))
        check("config.session_limits：选项照 choices、现在的不在里面也列上，0 说不限（隔几秒的说不用隔），默认的注明",
              lim?.items[.max]?.value == 5 && lim?.items[.max]?.defaultValue == 10
              && lim?.items[.burst]?.value == 0 && lim?.items[.acct]?.window == 60 && lim?.items[.burst]?.window == 10 && lim?.items[.max]?.window == nil
              && lim?.items[.acct].map { $0.options(current: 7).contains(7) && $0.options(current: 3) == $0.choices } == true
              && Texts.sessionLimitChoice(.max, 0, default: 10) == "不限" && Texts.sessionLimitChoice(.claudeGap, 0, default: 5) == "不用隔"
              && Texts.sessionLimitChoice(.claudeMax, 5, default: 5) == "最多 5 个（默认）" && Texts.sessionLimitChoice(.gap, 5, default: 3) == "5 秒"
              && Texts.sessionLimitLabel(.claudeBurst, window: 10) == "所有官方账号 10 秒内启动的会话" && Texts.sessionLimitLabel(.claudeMax, window: nil) == "单账号同时运行的会话")
        let picked = s.config?.reviewer, frankAccount = all.first { $0.key == "frank@example.com" }
        check("config.reviewer：选着的账号按工具和 id 对上账号列表里的那个；选项写哪种账号、叫什么，没登录的注明",
              picked?.choice == .account(.codex, id: "frank-example-com-2b3c4d") && frankAccount?.accountID == picked?.id && picked?.key == frankAccount?.key
              && frankAccount.map(Texts.reviewerChoice) == "ChatGPT · frank@example.com"
              && all.first { $0.key == "carol@example.com" }.map(Texts.reviewerChoice) == "Claude · carol@example.com（未登录）"
              && Texts.reviewerGone(.agy) == "Gemini 的账号（已不在列表中）")
        check("config.reviewer：现在用的、默认的、能选的；选项注明默认的；终端里设了别的模型也列上",
              picked?.knobs == ReviewerKnobs(model: "gpt-6.3-astra", effort: "high", fast: true)
              && picked?.usual == ReviewerKnobs(model: "gpt-6.3-astra", effort: "xhigh", fast: true)
              && picked?.choices?.efforts == ["low", "medium", "high", "xhigh", "max"] && picked?.choices?.fast == true
              && picked.map { $0.models == $0.choices?.models && $0.models.count == 9 } == true
              && Texts.reviewerOption("xhigh", usual: "xhigh") == "xhigh（默认）" && Texts.reviewerOption("high", usual: "xhigh") == "high"
              && Texts.reviewerFast(true, usual: true) == "开（默认）" && Texts.reviewerFast(false, usual: true) == "关"
              && picked.map { Texts.reviewerNow($0, knobs: $0.knobs) } == "现在请 ChatGPT · frank@example.com 评审，用 gpt-6.3-astra · high · Fast。")
        let per = s.config?.reviewers
        check("config.reviewers（4.1.6 起）：三种工具的会话各一份，Claude Code 的就是 config.reviewer；Codex 的会话请的是 Claude 账号，Antigravity 的会话不评审",
              per.map { Set($0.keys) == Set(ToolID.allKnown) } == true && per?[.claude]?.choice == picked?.choice && per?[.claude]?.knobs == picked?.knobs
              && per?[.codex]?.choice == .account(.claude, id: "bob-example-com-1a2b3c") && per?[.codex]?.name == "工作"
              && per?[.codex]?.knobs == ReviewerKnobs(model: "fable", effort: "high", fast: false)
              && per?[.codex]?.usual == ReviewerKnobs(model: "opus", effort: "xhigh", fast: false)
              && per?[.codex]?.models == ["fable", "opus", "sonnet", "haiku"] && per?[.agy]?.choice == .off)
        check("一份的说法：哪种工具的会话、请谁、用什么；不评审的照说；没有能请的账号时说要添加哪两种",
              per?[.codex].map { Texts.reviewerNow(for: .codex, $0, knobs: $0.knobs) } == "Codex 的会话请 Claude · 工作 评审，用 fable · high。"
              && per?[.claude].map { Texts.reviewerNow(for: .claude, $0, knobs: $0.knobs) } == "Claude Code 的会话请 ChatGPT · frank@example.com 评审，用 gpt-6.3-astra · high · Fast。"
              && per?[.agy].map { Texts.reviewerNow(for: .agy, $0, knobs: $0.knobs) } == "Antigravity 的会话不评审。"
              && Texts.reviewerFor(.agy) == "Antigravity 的会话" && Texts.reviewerOff == "不评审"
              && Texts.reviewerNeedsAccount(.claude) == "评审 Claude Code 的会话要用另一种工具的账号：先添加一个 ChatGPT 或 Gemini 账号。"
              && Texts.reviewerNeedsAccount(.agy) == "评审 Antigravity 的会话要用另一种工具的账号：先添加一个 Claude 或 ChatGPT 账号。")
        func config(_ json: String) -> StateConfig? { try? JSONDecoder().decode(StateConfig.self, from: Data(json.utf8)) }
        let odd = config(#"{"reviewers": {"claude": {"tool": "codex", "id": "x"}, "nova": {"tool": "claude", "id": "y"}, "agy": 3}}"#)
        check("config.reviewers：不认得的工具不要，不是对象的那一份当没有；旧版 cca 没有这一项：nil",
              odd?.reviewers.map { Array($0.keys) } == [.claude] && odd?.reviewers?[.claude]?.choice == .account(.codex, id: "x")
              && config("{}").map { $0.reviewers == nil } == true)
        func reviewer(_ json: String) -> ReviewerSetting? { try? JSONDecoder().decode(ReviewerSetting.self, from: Data(json.utf8)) }
        check("config.reviewer：关着时几项是 null；账号不在账号表里了时 key、name 是 null，照样认得出选的是哪一个",
              reviewer(#"{"tool": null, "id": null, "key": null, "name": null}"#)?.choice == .off
              && reviewer(#"{"tool": "agy", "id": "x-1", "key": null, "name": null}"#).map { $0.choice == .account(.agy, id: "x-1") && $0.key == nil } == true)
        check("最下面那一行：多久以前在哪台设备上（自动）检测的，2 小时内检测过的说几点以后可以再检测（cca 给的 next_epoch，App 不自己算）",
              bob.map { Texts.fingerprintFooter($0, now: 1794038400 + 180, calendar: utc) } == "3 分钟前在 mini 上检测，10:00 以后可以再检测"
              && erin?.fingerprint.map { Texts.fingerprintFooter($0, now: 1794042100, calendar: utc) } == "6 天前在 air 上自动检测"
              && bob.map { Texts.fingerprintWait($0, busy: nil, now: 1794038400 + 180, calendar: utc) } == "10:00 以后可以再检测"
              && bob.map { Texts.fingerprintWait($0, busy: nil, now: 1794045600, calendar: utc) } == .some(nil))
        check("正在别的设备上检测（fingerprint_busy）：按钮灰掉，说哪台设备在检测、检测了多久",
              erin?.fingerprintBusy == FingerprintBusy.sample(by: "mini", since: 1794041800, here: false)
              && erin?.fingerprintBusy.map { Texts.fingerprintWait(nil, busy: $0, now: 1794042100) } == "mini 正在检测这个账号"
              && erin?.fingerprintBusy.map { Texts.fingerprintBusy($0, now: Date(timeIntervalSince1970: 1794041800 + 300)) } == "mini 正在检测（已 5 分钟）…"
              && all.first { $0.key == "工作(bob@example.com)" }?.fingerprintBusy == nil && erin?.fingerprintBusy?.queued == false)
        let dave = all.first { $0.key == "测试(dave@example.com)" }
        check("这台 Mac 上排着队的检测（fingerprint_busy.queued：一次只检测一个账号）：按钮灰掉，说在排队",
              dave?.fingerprintBusy?.queued == true && dave?.fingerprintBusy?.here == true
              && dave?.fingerprintBusy.map { Texts.fingerprintWait(nil, busy: $0, now: 1794042100) } == "这个账号在排队等着检测"
              && dave?.fingerprintBusy.map { Texts.fingerprintBusy($0, now: Date(timeIntervalSince1970: 1794042100)) } == "排队等待检测（一次只检测一个账号）…")
        let waiting = FingerprintBusy.sample(by: "this-mac", since: 1794041900, here: true, queued: true, waitBy: "MacBook-Pro")
        check("排到了这台 Mac、在等同一个 Team 里别的设备检测完（fingerprint_busy.wait_by）：说在等哪台；不在这台 Mac 上排队的不认 wait_by",
              waiting.waitBy == "MacBook-Pro"
              && Texts.fingerprintBusy(waiting, now: Date(timeIntervalSince1970: 1794042100)) == "排队等待检测：MacBook-Pro 正在检测（同一个 Team 里一次只有一台设备检测）…"
              && Texts.fingerprintWait(nil, busy: waiting, now: 1794042100) == "这个账号在排队等着检测"
              && FingerprintBusy.sample(by: "mini", since: 1794041800, here: false, queued: true, waitBy: "air").waitBy == nil)
        let carol = all.first { $0.key == "carol@example.com" }
        check("Team 给的账号、这台 Mac 是那个 Team 的成员（can_why.fingerprint 是 team_admin）：不能检测，说只在管理员设备上检测",
              carol?.can.fingerprint == false && carol?.canWhy["fingerprint"] == .teamAdmin
              && Texts.canWhy(.teamAdmin, appLabel: "Claude", tool: .claude) == "只在 Team 的管理员设备上检测"
              && Texts.fingerprintAdmin(team: "书房组") == "这个账号是「书房组」给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。"
              && Texts.fingerprintAdmin(team: nil) == "这个账号是 Team 给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。")
        check("能检测模型的账号都有 can.fingerprint（Team 给的、这台 Mac 是成员的除外）",
              all.filter { $0.canWhy["fingerprint"] == nil }.allSatisfy(\.can.fingerprint))
    }
    if let d = loadFixture(FingerprintDoc.self, "fingerprint.json") {
        check("fingerprint --json：检测了的有结论，没检测的说为什么、带着上次的",
              d.accounts.count == 4 && d.accounts[0].result != nil && d.accounts[1].skipped?.text == "没登录"
              && d.accounts[2].skipped?.why == "port" && d.accounts[2].last?.models.count == 2
              && d.accounts[3].skipped?.why == "recent" && d.accounts[3].last?.models.count == 1)
    }
    let unknown = FingerprintModel.sampleVerdict("zz_future")
    check("不认识的结论当没检测成（failed）", unknown.shownVerdict == .failed && Texts.fingerprintVerdict(unknown.shownVerdict) == "没检测成"
          && !unknown.shownVerdict.alarming && !unknown.verdict.isKnown)
    let lacking = try! JSONDecoder().decode(FingerprintModel.self, from: Data(
        #"{"series":"fable","label":"Fable","verdict":"unavailable","asked":0,"valid":0,"note":"Pro 套餐不含 Fable（要另外付费），不检测","not_in_plan":"Pro"}"#.utf8))
    check("套餐不含、没有问的系列（not_in_plan）：说账号用不了这个模型，说明照 cca 的说，不提醒",
          Texts.fingerprintLabel(lacking) == "账号用不了这个模型" && Texts.fingerprintDetail(lacking) == "Pro 套餐不含 Fable（要另外付费），不检测"
          && !lacking.shownVerdict.alarming && !lacking.shownVerdict.compared)
}

extension FingerprintBusy {
    /// 测试用：照 cca 的格式解码
    static func sample(by: String, since: Double, here: Bool, queued: Bool = false, waitBy: String? = nil) -> FingerprintBusy {
        let wait = waitBy.map { #","wait_by":"\#($0)""# } ?? ""
        let d = Data(#"{"by":"\#(by)","since":\#(since),"here":\#(here),"queued":\#(queued)\#(wait)}"#.utf8)
        return try! JSONDecoder().decode(FingerprintBusy.self, from: d)
    }
}

extension FingerprintModel {
    /// 测试用：正常、只有比例的一项（照 cca 的格式解码）
    static func sampleShare(_ s: Double) -> FingerprintModel {
        let d = Data(#"{"series":"fable","label":"Fable","verdict":"ok","asked":3,"valid":3,"share":\#(s),"threshold":60}"#.utf8)
        return try! JSONDecoder().decode(FingerprintModel.self, from: d)
    }

    /// 测试用：只有结论码的一项（照 cca 的格式解码）
    static func sampleVerdict(_ v: String) -> FingerprintModel {
        let d = Data(#"{"series":"fable","label":"Fable","verdict":"\#(v)","asked":3,"valid":3}"#.utf8)
        return try! JSONDecoder().decode(FingerprintModel.self, from: d)
    }
}

@MainActor func flowModelTests() async {
    section("提问会话：流程的状态机")
    let h = Handoff.addAccount(prefix: [], product: "Claude")

    func make() -> (ScriptedSession, FlowModel, () -> [FlowModel.End]) {
        let s = ScriptedSession()
        var ends: [FlowModel.End] = []
        let f = FlowModel(handoff: h, session: s) { _, e in ends.append(e) }
        return (s, f, { ends })
    }

    do {
        let (s, f, ends) = make()
        check("一开始在等 cca", f.phase == .working)
        s.feed(ask(1, [PromptField(id: "email", kind: .text, label: "邮箱"), PromptField(id: "alias", kind: .text, optional: true),
                       PromptField(id: "key", kind: .secret)]))
        _ = await waitUntil { if case .asking = f.phase { return true }; return false }
        check("必填的没填：不能提交", !f.canSubmit)
        f.draft["email"] = " a@example.com "
        check("密文没填：不能提交", !f.canSubmit)
        f.setSecret("key", "SECRET-SENTINEL value")
        check("都填了：可以提交，可选的不用填", f.canSubmit)
        check("密文不在 draft 里", !f.draft.values.contains { $0.contains("SENTINEL") } && !"\(f.draft)".contains("SENTINEL"))
        f.submit()
        check("答案按字段顺序一行一个，带序号和字段 id", s.answers == [["1 email a@example.com", "1 alias ", "1 key SECRET-SENTINEL value"]], "\(s.answers)")
        check("交出去之后密文和草稿都清掉，等 cca", f.secret("key").isEmpty && f.draft.isEmpty && f.filledSecrets.isEmpty && f.phase == .working)
        // 校验不过：带着原因重问
        s.feed(ask(2, [PromptField(id: "email", kind: .text, value: "a@example.com", error: "重复了"), PromptField(id: "alias", kind: .text, optional: true),
                       PromptField(id: "key", kind: .secret, error: "太短")]))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 2 }; return false }
        check("重问时已填的带回来，密文要重新输入", f.draft["email"] == "a@example.com" && f.secret("key").isEmpty && !f.canSubmit)
        f.setSecret("key", "another-secret")
        f.submit()
        check("第二次的答案用新的序号", s.answers.last?.first == "2 email a@example.com")
        f.submit()
        check("等 cca 的时候再点也不会多发", s.answers.count == 2)
        s.feed(.result(ResultEvent(code: .added, route: nil, node: nil, port: nil, message: "已添加", tool: .claude, key: "k")))
        s.finish(0)
        _ = await waitUntil { !ends().isEmpty }
        check("退出码 0：成功，带结果", ends() == [.success(ResultEvent(code: .added, route: nil, node: nil, port: nil, message: "已添加", tool: .claude, key: "k"))])
    }
    do {
        let (s, f, ends) = make()
        s.feed(ask(1, [PromptField(id: "v", kind: .choice, defaultValue: "2", options: [PromptOption(value: "1", label: "A"), PromptOption(value: "2", label: "B")])]))
        _ = await waitUntil { if case .asking = f.phase { return true }; return false }
        check("选择题默认选中 cca 给的那一项，可以直接继续", f.draft["v"] == "2" && f.canSubmit)
        f.draft["v"] = "1"
        f.submit()
        check("选择题答 value", s.answers == [["1 v 1"]])
        s.feed(ask(2, [PromptField(id: "v", kind: .choice, optional: true, options: [PromptOption(value: "1", label: "A")])]))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 2 }; return false }
        check("可以不选的选择题：没有默认项，空着也能继续", f.draft["v"] == "" && f.canSubmit)
        f.submit()
        s.feed(ask(3, [PromptField(id: "v", kind: .multi, options: [PromptOption(value: "1", label: "A"), PromptOption(value: "3", label: "C"), PromptOption(value: "10", label: "J")], min: 2)]))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 3 }; return false }
        check("多选题没选够：不能继续", !f.canSubmit)
        f.toggle("v", "10")
        f.toggle("v", "3")
        check("多选的答案按编号排", f.draft["v"] == "3 10" && f.canSubmit)
        f.toggle("v", "3")
        check("再点一下取消选中", f.selected("v") == ["10"] && !f.canSubmit)
        f.toggle("v", "1")
        f.submit()
        check("多选答空格隔开的 value", s.answers.last == ["3 v 1 10"])
        s.feed(ask(4, [PromptField(id: "v", kind: .confirm, defaultValue: "n", severity: .warn)]))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 4 }; return false }
        f.confirm(true)
        check("是否题答 y", s.answers.last == ["4 v y"])
        s.feed(.fail(FailEvent(code: .syncFailed, message: "路由器同步没完成")))
        s.feed(.result(ResultEvent(code: .added, route: nil, node: nil, port: nil, message: "已添加")))
        s.finish(0)
        _ = await waitUntil { f.phase != .working }
        check("退出码 0 但有 fail：做完了，要提醒", f.phase == .warned(message: "已添加", warnings: ["路由器同步没完成"]) && ends().isEmpty)
    }
    do {
        let (s, f, ends) = make()
        s.feed(.fail(FailEvent(code: .appRunning, message: "还开着")))
        s.finish(1, stderr: "详情一\n详情二\n")
        _ = await waitUntil { f.phase != .working }
        if case .failed(let x) = f.phase {
            check("失败：原因、码、stderr 的最后几行", x.message == "还开着" && x.code == .appRunning && x.stderrTail.contains("详情二") && ends().isEmpty)
        } else {
            check("失败页", false, "\(f.phase)")
        }
    }
    do {
        let (s, _, ends) = make()
        let t = TerminalEvent(code: .routerSetup, argv: ["router", "setup"], display: nil, message: "配置路由器")
        s.feed(.terminal(t))
        s.finish(1)
        _ = await waitUntil { !ends().isEmpty }
        check("要在终端里做：交给 App 弹终端交接", ends() == [.terminal(t)])
    }
    do {
        let (s, _, ends) = make()
        s.feed(.fail(FailEvent(code: .cancelled, message: "已取消")))
        s.finish(143)
        _ = await waitUntil { !ends().isEmpty }
        check("cca 说取消了：不算失败", ends() == [.cancelled])
    }
    do {
        let (s, f, ends) = make()
        s.feed(ask(1, [PromptField(id: "x", kind: .secret)]))
        _ = await waitUntil { if case .asking = f.phase { return true }; return false }
        f.setSecret("x", "SECRET")
        f.cancel()
        check("取消：关掉答案管道，马上结束，密文清掉", s.closed == 1 && ends() == [.cancelled] && f.secret("x").isEmpty)
        f.cancel()
        s.finish(143)
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("取消之后的结果不再处理", ends() == [.cancelled] && s.closed == 1)
    }
    do {
        let (s, f, ends) = make()
        s.feed(ask(1, [PromptField(id: "x", kind: PromptKind(rawValue: "zz_new"))]))
        _ = await waitUntil { s.closed == 1 }
        check("显示不了的一页：关掉管道，不能漏掉问题", s.closed == 1 && f.phase == .working)
        s.feed(.fail(FailEvent(code: .cancelled, message: "已取消")))
        s.finish(143)
        _ = await waitUntil { f.phase != .working }
        if case .failed(let x) = f.phase {
            check("显示不了时走失败页（上面有改在终端里完成）", x.message.contains("无法显示") && ends().isEmpty)
        } else {
            check("显示不了时的失败页", false, "\(f.phase)")
        }
    }
    do {
        let (s, f, _) = make()
        f.stop()
        check("等太久可以停掉，停的时候写着正在停止", s.stopped == 1 && f.stopping)
    }
    do {
        // cca 边等边干活的一页（等别处做好一件事，状态变了带着新的说明再发；3.6.0 起 cca 没有这样的页了，以前是配置向导等维护者加公钥）：
        // 还没交答案时同一题换了说明再发一页，用户改了的选择留着；别的题、交了之后的重问照 cca 的来
        let (s, f, _) = make()
        func page(_ seq: Int, _ q: String, hint: String = "") -> CcaEvent {
            .ask(AskEvent(seq: seq, q: q, title: "", message: "", fields: [
                PromptField(id: "line", kind: .code, value: "在那边运行的一行", hint: hint),
                PromptField(id: "next", kind: .choice, defaultValue: "skip",
                            options: [PromptOption(value: "skip", label: "先跳过"), PromptOption(value: "decline", label: "不用")])]))
        }
        s.feed(page(1, "demo.wait", hint: "正在等"))
        _ = await waitUntil { if case .asking = f.phase { return true }; return false }
        f.draft["next"] = "decline"
        s.feed(page(2, "demo.wait", hint: "还没好"))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 2 }; return false }
        check("同一题换了说明再发：还没交的选择留着", f.draft["next"] == "decline")
        f.submit()
        check("答案用新的序号", s.answers.last == ["2 next decline"])
        s.feed(page(3, "demo.wait"))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 3 }; return false }
        check("交了答案之后的同一题：照 cca 给的值", f.draft["next"] == "skip")
        f.draft["next"] = "decline"
        s.feed(page(4, "onboard.net"))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 4 }; return false }
        check("换了一题：草稿不带过去", f.draft["next"] == "skip")
        f.draft["next"] = "gone"
        s.feed(page(5, "onboard.net"))
        _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 5 }; return false }
        check("留着的值在新的一页上不是选项：照 cca 的来", f.draft["next"] == "skip")
    }
    do {
        let (s, f, _) = make()
        s.feed(ask(1, [PromptField(id: "c", kind: .code, value: "a\nb"), PromptField(id: "u", kind: .text, value: "x")]))
        _ = await waitUntil { f.phase != .working }
        check("代码块不用回答：能提交，不算进必填", f.canSubmit && f.draft["c"] == nil)
        f.submit()
        _ = await waitUntil { !s.answers.isEmpty }
        check("代码块不用回答：答案里只有别的字段", s.answers.first == ["1 u x"])
    }

    section("提问会话：AppModel")
    let helloPrompt = #"{"version":1,"kind":"hello","api":1,"prompt":1,"cca_version":"9.9.9","installed":true,"home":"/nonexistent/.cca","tools":{"claude":{"enabled":true,"bin":null},"codex":{"enabled":false,"bin":null}},"gui":{"app":"/x","app_version":null,"staged_version":null}}"#
    let state = #"{"version":1,"kind":"state","generated_at":1794042000.0,"cca_version":"9.9.9","errors":[],"notices":[],"config":{},"routing":{},"tools":[{"id":"claude","label":"Claude","app_label":"Claude App","cli_prefix":[],"enabled":true,"accounts":[{"key":"k1","id":"k1","alias":"","email":"k1@example.com","name":"k1","label":"k1","kind":"oauth","login":"logged_out","can":{}}]}]}"#
    func scripted(_ hello: String, _ sessions: [ScriptedSession]) -> (ScriptedTransport, AppModel) {
        let t = ScriptedTransport { r, _ in
            if r.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
            if r.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            return response(0)
        }
        t.sessions = sessions
        return (t, makeModel(t))
    }
    do {
        let (t, m) = scripted(tinyHello, [ScriptedSession()])
        await m.connect()
        m.run(.addAPI())
        check("旧版 cca（hello 没有 prompt）：走终端", t.started.isEmpty && m.flow == nil && m.toast?.text == "找不到 cca")
    }
    do {
        let (t, m) = scripted(helloPrompt, [ScriptedSession()])
        await m.connect()
        m.run(.routerSetup)
        check("cca 支持提问会话但没有 hello.forms：配置路由器走终端（旧版问的是终端里的那一套）", t.started.isEmpty && m.flow == nil && !m.formsSupported)
    }
    let helloForms = helloPrompt.replacingOccurrences(of: #""prompt":1"#, with: #""prompt":1,"forms":1"#)
    do {
        let s = ScriptedSession()
        let (t, m) = scripted(helloForms, [s])
        await m.connect()
        m.run(.edit(prefix: []))
        check("hello.forms：编辑账号表在 App 里问", t.started == [["edit"]] && m.flow != nil && m.formsSupported)
        s.finish(0)
        _ = await waitUntil { m.flow == nil }
    }
    do {
        let s = ScriptedSession()
        let t = ScriptedTransport { r, _ in
            if r.arguments == ["_gui", "hello"] { return response(0, stdout: helloForms) }
            if r.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            if r.arguments == ["router", "sync"] {
                let line = #"{"v":1,"ev":"terminal","code":"router_setup","argv":["router","setup"],"display":"cca router setup","message":"还没配置路由器"}"#
                return CcaResponse(exitCode: 1, stdout: Data(), stderr: Data(), events: [EventLog.parseLine(Data(line.utf8))!])
            }
            return response(0)
        }
        t.sessions = [s]
        let m = makeModel(t)
        await m.connect()
        m.syncRouter()
        _ = await waitUntil { m.flow != nil }
        check("cca 说这一步要配置路由器（terminal 事件）：直接开 App 里的表单，不跳终端", t.started == [["router", "setup"]] && m.flow != nil)
        s.finish(0)
        _ = await waitUntil { m.flow == nil }
    }
    do {
        let s = ScriptedSession()
        let (t, m) = scripted(helloPrompt, [s])
        await m.connect()
        m.run(.session(prefix: [], key: "k1", name: "n", directory: "/tmp"))
        check("账号的会话一定走终端", t.started.isEmpty && m.flow == nil)
        m.run(.addAccount(prefix: [], product: "Claude"))
        check("支持时开提问会话，弹层是这个流程", t.started == [["add"]] && m.flow != nil && {
            if case .flow = m.sheet { return true }; return false }())
        let info = FailureInfo(title: "别的失败", failure: Failure(reason: .command, code: nil, message: "x", stderrTail: "", exitCode: 1, tool: nil, key: nil))
        m.present(.failure(info))
        check("流程问到一半时别的弹层排队，不顶掉它", { if case .flow = m.sheet { return true }; return false }())
        m.run(.addAPI())
        check("同一时间只开一个流程", t.started.count == 1)
        s.feed(.result(ResultEvent(code: .added, route: nil, node: nil, port: nil, message: "已添加 k1", tool: .claude, key: "k1")))
        s.finish(0)
        _ = await waitUntil { m.flow == nil }
        check("结束后关掉，排队的弹层出来，提示 cca 的原话", m.flow == nil && m.sheet == .failure(info) && m.toast?.text == "已添加 k1")
        _ = await waitUntil { m.selection == .account(AccountRef(tool: .claude, key: "k1")) }
        check("加好之后选中这个账号", m.selection == .account(AccountRef(tool: .claude, key: "k1")))
    }
    do {
        let s = ScriptedSession()
        let (_, m) = scripted(helloPrompt, [s])
        await m.connect()
        m.run(.addAPI())
        let t = TerminalEvent(code: .routerSetup, argv: ["router", "setup"], display: "cca router setup", message: "配置路由器")
        s.feed(.terminal(t))
        s.finish(1)
        _ = await waitUntil { m.flow == nil }
        check("流程要转终端：弹终端交接", m.sheet == .handoff(Handoff(event: t)))
    }
    do {
        let s = ScriptedSession()
        let (_, m) = scripted(helloPrompt, [s])
        await m.connect()
        m.run(.addAPI())
        s.feed(.result(ResultEvent(code: .added, route: nil, node: nil, port: nil, message: "已添加 k1", tool: .claude, key: "k1")))
        s.feed(.fail(FailEvent(code: .syncFailed, message: "路由器同步没完成")))
        s.finish(0)
        let flow = m.flow
        _ = await waitUntil { if let f = flow, case .warned = f.phase { return true }; return false }
        check("做完了但要提醒：留在弹层上", m.flow != nil)
        if let flow { m.closeFlow(flow) }
        _ = await waitUntil { m.selection == .account(AccountRef(tool: .claude, key: "k1")) }
        check("提醒页关掉之后也选中新账号", m.flow == nil && m.selection == .account(AccountRef(tool: .claude, key: "k1")))
    }
    do {
        let s = ScriptedSession()
        let (_, m) = scripted(helloPrompt, [s])
        await m.connect()
        m.run(.addAPI())
        s.feed(.fail(FailEvent(code: .error, message: "没存进钥匙串")))
        s.finish(1)
        let flow = m.flow
        _ = await waitUntil { if let f = flow, case .failed = f.phase { return true }; return false }
        check("失败时留在弹层上", m.flow != nil)
        if let flow { m.closeFlow(flow) }
        check("点“好”才关", m.flow == nil && m.sheet == nil)
    }
    do {
        let (t, m) = scripted(helloPrompt, [])
        await m.connect()
        m.run(.addAPI())
        check("开不了提问会话：退回终端", t.started == [["add", "api"]] && m.flow == nil && m.toast?.text == "找不到 cca")   // 测试里没有 cca 的路径，走到 runInTerminal 就说找不到
    }
    do {
        let m = makeModel(fixtureTransport())
        await m.connect()
        m.run(.addAccount(prefix: [], product: "Claude"))
        let flow = m.flow
        _ = await waitUntil { if case .asking = flow?.phase { return true }; return false }
        if case .asking(let e) = flow?.phase {
            check("演示数据也能走流程", e.q == "add.basic" && e.fields.count == 2)
        } else {
            check("演示数据也能走流程", false)
        }
    }
}

/// 回归用：App 真正的答案管道（ProcessTransport）对真的 cca（regress.sh 10h）。
/// contract-tests --session-smoke cca路径 答案表.json 命令…：按题号回答，退出码就是 cca 的。
func sessionSmoke(_ args: [String]) async -> Int32 {
    let env = ProcessInfo.processInfo.environment
    guard args.count >= 3, let data = try? Data(contentsOf: URL(fileURLWithPath: args[1])),
          let table = (try? JSONSerialization.jsonObject(with: data)) as? [String: [[String: String]]] else { return 64 }
    let t = ProcessTransport(ccaPath: args[0], baseEnvironment: env, home: env["HOME"] ?? NSHomeDirectory(),
                             eventsDirectory: tmpRoot.appendingPathComponent("smoke-events"),
                             runsDirectory: tmpRoot.appendingPathComponent("smoke-runs"))
    defer { try? FileManager.default.removeItem(at: tmpRoot) }
    guard let s = try? t.startSession(Array(args.dropFirst(2))) else { return 65 }
    var used: [String: Int] = [:]
    for await u in s.updates {
        switch u {
        case .event(.ask(let e)):
            let i = used[e.q, default: 0]
            used[e.q] = i + 1
            guard let rounds = table[e.q], i < rounds.count else {
                s.closeAnswers()
                continue
            }
            s.answer(e.fields.map { "\(e.seq) \($0.id) \(rounds[i][$0.id] ?? "")" })
        case .finished(let r):
            FileHandle.standardError.write(r.stderr)
            return r.exitCode
        default:
            break
        }
    }
    return 66
}

func flowProcessTests() async {
    section("提问会话：真的进程")
    let fm = FileManager.default
    let dir = tmpRoot.appendingPathComponent("flow-session")
    try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
    let fake = dir.appendingPathComponent("cca")
    let out = dir.appendingPathComponent("out.txt")
    let script = #"""
    #!/bin/bash
    { : <&3; } 2>/dev/null || exit 66   # 和 cca 开头判断提问会话的写法一样
    { echo "ARGS:$*"; env; [ -t 0 ] && echo STDIN-IS-TTY; head -c 1 2>/dev/null | wc -c | sed 's/^/STDIN-BYTES:/'; } >> "$CCA_TEST_OUT"
    ask() { printf '%s\n' "{\"v\":1,\"ev\":\"ask\",\"seq\":$1,\"q\":\"x.q\",\"fields\":[{\"id\":\"k\",\"kind\":\"secret\",\"label\":\"K\"}]}" >> "$CCA_EVENTS"; }
    case "$1" in
      roundtrip)
        ask 1
        IFS= read -r line <&3 || exit 7
        printf 'GOT:%s\n' "$line" >> "$CCA_TEST_OUT.answers"
        echo '进度：正在处理' >&2
        ask 2
        IFS= read -r line <&3 || exit 7
        printf 'GOT:%s\n' "$line" >> "$CCA_TEST_OUT.answers"
        printf '%s\n' '{"v":1,"ev":"result","code":"added","tool":"claude","key":"k1","message":"完成"}' >> "$CCA_EVENTS"
        echo 输出 ;;
      eof)
        ask 1
        IFS= read -r line <&3 && exit 8
        exit 7 ;;
      quick) exit 5 ;;
      login) ask 1; trap 'sleep 3.5; exit 9' TERM; sleep 30 & wait ;;
      hang) ask 1; trap 'exit 9' TERM; sleep 30 & wait ;;
    esac
    """#
    fm.createFile(atPath: fake.path, contents: Data(script.utf8), attributes: [.posixPermissions: 0o755])
    let events = dir.appendingPathComponent("events"), runs = dir.appendingPathComponent("runs")
    let t = ProcessTransport(ccaPath: fake.path, baseEnvironment: ["PATH": "/usr/bin:/bin", "CCA_TEST_OUT": out.path, "CCA_TTY": "/x", "CCA_PROMPT": "0"],
                             home: tmpRoot.path, eventsDirectory: events, runsDirectory: runs)

    /// 收集这个会话的进展，遇到 ask 按 onAsk 回答。
    func drive(_ s: CcaSession, onAsk: (AskEvent) -> Void) async -> (asks: [AskEvent], outputs: [String], response: CcaResponse?) {
        var asks: [AskEvent] = [], outputs: [String] = [], final: CcaResponse?
        for await u in s.updates {
            switch u {
            case .event(.ask(let e)):
                asks.append(e)
                onAsk(e)
            case .output(let line): outputs.append(line)
            case .finished(let r): final = r
            case .event: break
            }
        }
        return (asks, outputs, final)
    }

    let secret = "SECRET-SENTINEL-session 'x' value"
    let s1: CcaSession
    do {
        s1 = try t.startSession(["roundtrip"])
    } catch {
        check("开提问会话", false, "\(error)")
        return
    }
    let r1 = await drive(s1) { e in s1.answer(["\(e.seq) k \(secret)"]) }
    let got = (try? String(contentsOf: URL(fileURLWithPath: out.path + ".answers"), encoding: .utf8)) ?? ""
    let log = (try? String(contentsOf: out, encoding: .utf8)) ?? ""
    check("边问边答：cca 收到两页答案", got == "GOT:1 k \(secret)\nGOT:2 k \(secret)\n", got)
    check("事件按顺序交出来，退出码、stdout 都在", r1.asks.map(\.seq) == [1, 2] && r1.response?.exitCode == 0 && r1.response?.stdoutText == "输出\n")
    check("进度：最新的一行输出", r1.outputs.contains("进度：正在处理"), "\(r1.outputs)")
    check("环境：CCA_PROMPT=1，没有 CCA_TTY；stdin 是空的、不是终端", log.contains("CCA_PROMPT=1\n") && !log.contains("CCA_PROMPT=0") && !log.contains("CCA_TTY=")
          && !log.contains("STDIN-IS-TTY") && log.contains("STDIN-BYTES:       0") && log.contains("ARGS:roundtrip\n"), log)
    check("密文不进参数和环境", !log.contains("SENTINEL"))
    let runFiles = (try? fm.contentsOfDirectory(atPath: runs.path)) ?? [], eventFiles = (try? fm.contentsOfDirectory(atPath: events.path)) ?? []
    check("结束后输出文件和事件文件都删了（里面没有残留）", runFiles.isEmpty && eventFiles.isEmpty, "\(runFiles) \(eventFiles)")

    if let s2 = try? t.startSession(["eof"]) {
        let r2 = await drive(s2) { _ in s2.closeAnswers() }
        check("关掉答案管道：cca 读到 EOF", r2.response?.exitCode == 7)
    } else {
        check("开提问会话（eof）", false)
    }
    if let s3 = try? t.startSession(["quick"]) {
        let r3 = await drive(s3) { _ in }
        check("进程先退出了", r3.response?.exitCode == 5)
        s3.answer(["1 k late"])
        s3.closeAnswers()
        s3.closeAnswers()
        s3.stop()
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("进程退出后再写答案不会把 App 杀掉（SIGPIPE）", true)
    } else {
        check("开提问会话（quick）", false)
    }
    if let ios = try? t.startSession(["login", "k", "--ios"]) {
        let r = await drive(ios) { _ in ios.stop() }
        check("在 iOS 设备上登录时停掉：等 cca 收完尾（给手机锁屏要十几秒），不是 3 秒就强杀", r.response?.exitCode == 9, "\(String(describing: r.response?.exitCode))")
    } else {
        check("开提问会话（login --ios）", false)
    }
    if let s4 = try? t.startSession(["hang"]) {
        let r4 = await drive(s4) { _ in s4.stop() }
        check("步骤卡住时可以停掉（给整个进程组发 SIGTERM）", r4.response?.exitCode == 9, "\(String(describing: r4.response?.exitCode))")
    } else {
        check("开提问会话（hang）", false)
    }
}

@MainActor
func iosRemoteTests() async {
    section("iOS 登录验证：远程画面协议与 HEVC 解包")
    let rawState = #"{"version":1,"kind":"state","generated_at":1,"cca_version":"4.1.8","config":{"ios_login":{"configured":true,"auto":true,"ssh":"ops@192.0.2.10","hub_port":18923,"hub_token_file":"/etc/swipt/hub-token"}},"tools":[]}"#
    let stateDoc = try? DocumentDecoder.decode(StateDoc.self, from: Data(rawState.utf8))
    check("config.ios_login 解码可选的 hub_port 与 hub_token_file",
          stateDoc?.config?.iosLogin?.host == IOSHost(ssh: "ops@192.0.2.10", hubPort: 18923, hubTokenFile: "/etc/swipt/hub-token")
          && stateDoc?.config?.iosLogin?.teams == nil)

    // screen 事件（4.1.11 起）：开着（有 ws；轮到人操作时带 hands）、这次看不了（有 why）、结束了（都没有）
    func screen(_ json: String) -> ScreenEvent? { EventLog.parseLine(Data(json.utf8))?.screen }
    let on = screen(#"{"v":1,"ev":"screen","label":"iPhone-SE3-1","ws":"ws://127.0.0.1:51234/ws/abc123","web":"http://127.0.0.1:51234/#abc123"}"#)
    let mine = screen(#"{"v":1,"ev":"screen","label":"iPhone-SE3-1","ws":"ws://127.0.0.1:51234/ws/abc123","web":"http://127.0.0.1:51234/#abc123","hands":true}"#)
    let off = screen(#"{"v":1,"ev":"screen","label":"iPhone-SE3-1","why":"这台 Mac 上没有在跑 Device Hub（swipt-server hub）"}"#)
    let end = screen(#"{"v":1,"ev":"screen","label":"iPhone-SE3-1"}"#)
    check("screen 事件：手机的名字、本机的画面地址，轮没轮到人操作；看不了时带原因；都没有是结束了",
          on == ScreenEvent(label: "iPhone-SE3-1", ws: "ws://127.0.0.1:51234/ws/abc123", web: "http://127.0.0.1:51234/#abc123")
          && mine == ScreenEvent(label: "iPhone-SE3-1", ws: on?.ws, web: on?.web, hands: true)
          && off == ScreenEvent(label: "iPhone-SE3-1", why: "这台 Mac 上没有在跑 Device Hub（swipt-server hub）") && end == ScreenEvent(label: "iPhone-SE3-1"))

    // 流程里的画面：从开始一直到登录完，换页时还是那一条（地址不变就不重新连）；能不能操作照 cca 说的（hands），只在停下来等人验证的那一页
    let verify = AskEvent(seq: 1, q: "ios.verify", title: "验证", message: "", fields: [PromptField(id: "v", kind: .text, label: "授权码", optional: true)])
    func phoneFlow() -> (FlowModel, ScriptedSession) {
        let s = ScriptedSession()
        return (FlowModel(handoff: .iosLogin(prefix: [], key: "k", name: "工作", relogin: false), session: s) { _, _ in }, s)
    }
    let (flow, scripted) = phoneFlow()
    check("开始时没有画面、不能操作", flow.picture == nil && flow.screen == nil && !flow.handsOn)
    if let on { scripted.feed(.screen(on)) }
    check("画面开好了：cca 操作的时候只能看", await waitUntil { flow.picture == on } && !flow.handsOn && flow.phase == .working)
    scripted.feed(.ask(verify))
    if let mine { scripted.feed(.screen(mine)) }
    check("停下来等人验证：还是同一个画面，轮到人操作", await waitUntil { flow.handsOn } && flow.picture?.ws == on?.ws)
    flow.submit()
    check("交了答案：画面不断，马上又变回只能看（不等 cca 再说一声）", flow.picture?.ws == on?.ws && !flow.handsOn && scripted.answers == [["1 v "]])
    if let on { scripted.feed(.screen(on)) }
    check("cca 接着操作：还是那个画面，只能看", await waitUntil { flow.picture == on } && !flow.handsOn)
    if let end { scripted.feed(.screen(end)) }
    check("锁屏前 cca 先收掉画面", await waitUntil { flow.picture == nil && flow.screen == nil })
    if let off { scripted.feed(.screen(off)) }
    check("这次看不了：没有画面，留着原因", await waitUntil { flow.screen?.why != nil } && flow.picture == nil)
    scripted.finish(1)
    check("结束了：什么都不留", await waitUntil { flow.screen == nil })

    // 问的时候画面还没开好（控机连得慢；设置里关了画面，到要人验证时才开）：那一页先没有画面，开好了就在旁边出来，马上能操作
    let (late, lateSession) = phoneFlow()
    if let off { lateSession.feed(.screen(off)) }
    if let end { lateSession.feed(.screen(end)) }
    lateSession.feed(.ask(verify))
    check("问的时候还没有画面：照样问得出来；前面那一次为什么没看成，又去看了就不留着", await waitUntil { late.phase == .asking(verify) } && late.screen == nil && !late.handsOn)
    if let off { lateSession.feed(.screen(off)) }
    check("没连上的：那一页留着原因，还能接着答", await waitUntil { late.screen?.why != nil } && late.picture == nil && late.phase == .asking(verify))
    if let mine { lateSession.feed(.screen(mine)) }
    check("画面后来才开好：在那一页上出来，马上能操作", await waitUntil { late.handsOn } && late.picture == mine && late.phase == .asking(verify))
    late.submit()
    check("交了答案：马上又变回只能看", !late.handsOn && late.picture == mine)
    if let end { lateSession.feed(.screen(end)) }
    check("设置里关了画面的：交了答案 cca 就收走", await waitUntil { late.picture == nil })
    lateSession.finish(0)

    // 没做成时：在 iOS 设备上登录的改用这台 Mac 上的浏览器（同一条命令，--ios 换成 --local），别的流程还是它自己
    let phoneLogin = Handoff.iosLogin(prefix: ["codex"], key: "frank@example.com", name: "frank", relogin: true)
    check("失败页：手机上没登录成，改在这台 Mac 上登录",
          phoneLogin.onPhone && phoneLogin.afterFailure.arguments == ["codex", "login", "frank@example.com", "--local"] && !phoneLogin.afterFailure.onPhone
          && Handoff.addAPI().afterFailure == Handoff.addAPI() && !Handoff.localLogin(prefix: [], key: "k", name: "k", relogin: false).onPhone)

    // IOSRemoteInput 序列化
    let touchJSON = (try? JSONSerialization.jsonObject(with: Data(IOSRemoteInput.touch([IOSRemotePoint(x: 0.25, y: 0.75)]).message.utf8))) as? [String: Any]
    let pts = touchJSON?["points"] as? [[String: Double]]
    check("IOSRemoteInput 归一化触控与解锁消息格式",
          touchJSON?["type"] as? String == "touch" && pts?.first?["x"] == 0.25 && pts?.first?["y"] == 0.75
          && IOSRemoteInput.unlock.message.contains(#""type":"unlock""#))

    // IOSHEVCDepacketizer：13 字节记录流 + AP(48) 参数集 + FU(49) 分片关键帧 + 0x9000 旋转方向 + 丢包标记
    func makeRecord(rtcp: Bool = false, rtp: [UInt8]) -> Data {
        var d = Data(repeating: 0, count: 8)   // arrival_ns
        d.append(rtcp ? 1 : 0)
        var len = UInt32(rtp.count).bigEndian
        withUnsafeBytes(of: &len) { d.append(contentsOf: $0) }
        d.append(contentsOf: rtp)
        return d
    }
    func makeRTP(seq: UInt16, ts: UInt32, marker: Bool, profile: UInt16? = nil, payload: [UInt8]) -> [UInt8] {
        var p: [UInt8] = [
            profile != nil ? 0x90 : 0x80,
            marker ? 0xE0 : 0x60,
            UInt8(seq >> 8), UInt8(seq & 0xff),
            UInt8((ts >> 24) & 0xff), UInt8((ts >> 16) & 0xff), UInt8((ts >> 8) & 0xff), UInt8(ts & 0xff),
            0, 0, 0, 1,
        ]
        if let prof = profile {
            p.append(contentsOf: [UInt8(prof >> 8), UInt8(prof & 0xff), 0, 0])
        }
        p.append(contentsOf: payload)
        return p
    }

    // AP (type 48 -> byte0 = 48 << 1 = 0x60) 聚合 VPS(32=0x40)/SPS(33=0x42)/PPS(34=0x44)
    let vps: [UInt8] = [0x40, 0x01, 0xaa]
    let sps: [UInt8] = [0x42, 0x01, 0xbb]
    let pps: [UInt8] = [0x44, 0x01, 0xcc]
    var apPayload: [UInt8] = [0x60, 0x01]
    for nal in [vps, sps, pps] {
        apPayload.append(contentsOf: [UInt8(nal.count >> 8), UInt8(nal.count & 0xff)])
        apPayload.append(contentsOf: nal)
    }
    // FU (type 49 -> byte0 = 49 << 1 = 0x62) 分两片传 IDR_W_RADL (type 19): start(0x80|19=0x93) + end(0x40|19=0x53)
    let fu1: [UInt8] = [0x62, 0x01, 0x93, 0x11, 0x22]
    let fu2: [UInt8] = [0x62, 0x01, 0x53, 0x33, 0x44]

    var batch = Data()
    // 0x9200 -> (0x9200 >> 8) & 3 == 2 -> [0, 2, 3, 1][2] == 3 (顺时针 270°)
    batch.append(makeRecord(rtcp: true, rtp: [0x80, 0xc8, 0, 1, 0, 0, 0, 1]))   // RTCP 应被忽略
    batch.append(makeRecord(rtp: makeRTP(seq: 10, ts: 9000, marker: false, profile: 0x9200, payload: apPayload)))
    batch.append(makeRecord(rtp: makeRTP(seq: 11, ts: 9000, marker: false, profile: 0x9200, payload: fu1)))
    batch.append(makeRecord(rtp: makeRTP(seq: 12, ts: 9000, marker: true, profile: 0x9200, payload: fu2)))

    var depack = IOSHEVCDepacketizer()
    var units: [IOSAccessUnit] = []
    depack.extractRecords(batch, into: &units)
    check("HEVC 解包：忽略 RTCP，重组 AP 参数集与 FU 关键帧，解析旋转方向",
          units.count == 1
          && !units[0].damaged
          && units[0].isKeyframe
          && units[0].turns == 3
          && units[0].nals.count == 4
          && units[0].nals[3] == Data([19 << 1, 0x01, 0x11, 0x22, 0x33, 0x44]))

    // 序号跳变（从 12 跳到 14）标记 damaged
    var gapUnits: [IOSAccessUnit] = []
    depack.extractRecords(makeRecord(rtp: makeRTP(seq: 14, ts: 12000, marker: true, payload: [0x02, 0x01, 0x99])), into: &gapUnits)
    check("HEVC 解包：RTP 丢包序号跳变标记 damaged 以请求关键帧", gapUnits.count == 1 && gapUnits[0].damaged)

    // 真的解码器（不用窗口）：128 × 128 的一帧完整的（参数集 + 画面）和照着它变的一帧。解不了的那一帧只有一条通知，渲染器的 status 还是正常的
    let sets = ["QAEMAf//AWAAAAMAsAAAAwAAAwA8FwJA", "QgEBAWAAAAMAsAAAAwAAAwA8oBQgIHCPiBe5FkUv/Ln8T+iA", "RAHAcvRTZA=="]
    let whole = "KAGvMQ0pA0DqaxN32XYv9s0P+zGsioj/+wyJu1Z07C7cM1l/hxg4xlM85I2CgJEJFZyc4da/QAI/MkNHGiEDhlSiQEHA"
    let change = "AgHQAaxoRELo5oDmgMOvE3zk46Smypl7IOFNnTeCjGacyg+5PiadL5AgrNVSOCJO+JbMP0Ap+h+hZBA="
    let nal: (String) -> [UInt8] = { [UInt8](Data(base64Encoded: $0) ?? Data()) }
    let spoil: ([UInt8]) -> [UInt8] = { b in b.indices.map { $0 < 2 ? b[$0] : UInt8(truncatingIfNeeded: $0 &* 73 &+ 41) } }
    final class Heard: @unchecked Sendable {
        private let lock = NSLock()
        private var shown = false, asks = 0
        func hear(_ e: IOSVideoPipeline.Event) {
            lock.withLock {
                switch e {
                case .firstFrame: shown = true
                case .needKeyframe: asks += 1
                case .turns: break
                }
            }
        }
        var now: (shown: Bool, asks: Int) { lock.withLock { (shown, asks) } }
    }
    let heard = Heard(), screenLayer = AVSampleBufferDisplayLayer()
    let pipe = IOSVideoPipeline(renderer: screenLayer.sampleBufferRenderer) { heard.hear($0) }
    var seq: UInt16 = 100, ts: UInt32 = 0
    func show(_ nals: [[UInt8]]) {
        ts += 3000
        var out = Data()
        for (i, n) in nals.enumerated() {
            out.append(makeRecord(rtp: makeRTP(seq: seq, ts: ts, marker: i == nals.count - 1, payload: n)))
            seq &+= 1
        }
        pipe.feed(out)
    }
    show(sets.map(nal) + [nal(whole)])
    show([nal(change)])
    let fine = await waitUntil { heard.now.shown }
    try? await Task.sleep(for: .milliseconds(200))
    check("手机画面的解码：好好的时候不向手机要完整的画面", fine && heard.now.asks == 0)
    show([spoil(nal(change))])
    check("有一帧解不了：马上要一帧完整的，不等下一帧（屏幕不动时没有下一帧）", await waitUntil { heard.now.asks == 1 })
    show(sets.map(nal) + [spoil(nal(whole))])
    try? await Task.sleep(for: .milliseconds(200))
    let soon = heard.now.asks
    check("要来的也坏了：一秒最多要一次，到时候再要", await waitUntil { heard.now.asks == 2 } && soon == 1)
    show(sets.map(nal) + [nal(whole)])
    show([nal(change)])
    try? await Task.sleep(for: .milliseconds(1200))
    check("画面好了就不再要", heard.now.asks == 2)
    pipe.stop()
}
