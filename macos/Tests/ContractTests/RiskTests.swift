import Foundation

/// 只解一个账号的 `risk`
private func scored(_ json: String) -> AccountRisk? { try? JSONDecoder().decode(AccountRisk.self, from: Data(json.utf8)) }

@MainActor
func riskTests() async {
    section("账号风控")

    check("风控相关的结果码、失败码、同意项都登记在 allKnown",
          [ResultCode.riskSettings, .riskUnmute, .riskBanned, .riskUnban, .riskMark].allSatisfy(ResultCode.allKnown.contains)
          && [FailCode.riskBurnedExit, .riskAccountBanned, .riskExitCollision, .riskCrossDevice,
              .riskImpossibleTravel, .riskDeadRepo, .riskRepoHandoff, .riskSessionPollution].allSatisfy(FailCode.allKnown.contains)
          && ConsentItem.allKnown.contains(.riskConflict))

    check("CcaWatcher 识别 risk/ 下的记录和同步来的，忽略锁文件、每同步一次都改写的 sync.json",
          CcaWatcher.classify(relative: "risk/local.json") == .state
          && CcaWatcher.classify(relative: "risk/sync.json") == nil
          && CcaWatcher.classify(relative: "risk/team.0123456789abcdef0123456789abcdef.remote.json") == .state
          && CcaWatcher.classify(relative: "risk/risk.lock") == nil)

    check("风控命令参数拼装",
          CcaCommand.riskIntercept(on: false).arguments == ["risk", "set", "intercept", "off"]
          && CcaCommand.riskWatch(.codex, on: true).arguments == ["risk", "set", "codex", "on"]
          && CcaCommand.riskWatch(.claude, on: false).arguments == ["risk", "set", "claude", "off"]
          && CcaCommand.riskKnob(key: "cooldown", value: 15).arguments == ["risk", "set", "cooldown", "15"]
          && CcaCommand.riskBan(.codex, key: "工作(bob@example.com)").arguments == ["codex", "risk", "banned", "工作(bob@example.com)"]
          && CcaCommand.riskUnban(.agy, target: "11223344").arguments == ["agy", "risk", "unban", "11223344"]
          && CcaCommand.riskUnmute(.claude, target: "aabbccdd").arguments == ["risk", "unmute", "aabbccdd"]
          && CcaCommand.riskUnmute(nil, target: "all").arguments == ["risk", "unmute", "all", "--all"])

    let stateJSON = #"""
    {
      "version": 1, "kind": "state", "generated_at": 1794042000.0, "errors": [], "notices": [],
      "config": {
        "risk": {
          "intercept": {"value": true, "default": false},
          "cooldown": {"value": 5, "default": 5, "max": 120, "choices": [0, 3, 5, 10, 15, 30, 60]},
          "travel": {"value": 60, "default": 60, "max": 1440, "choices": [0, 30, 60, 120, 240]},
          "quarantine": {"value": 48, "default": 48, "max": 168, "choices": [0, 12, 24, 48, 72]}
        }
      },
      "risk": {
        "high_accounts": 1,
        "high_clusters": 1,
        "active_tombstones": 1,
        "tools": {
          "claude": {
            "custom_items": 2,
            "edges": [{"a": "alice@example.com", "b": "bob@example.com", "a_name": "alice", "b_name": "bob", "pct": 92, "high": true,
                       "reasons": [{"code": "same_exit_ip", "pct": 92, "text": "现在的出口 IP 相同"}]}],
            "clusters": [{"keys": ["alice@example.com", "bob@example.com"], "names": ["alice", "bob"]}],
            "tombstones": [{"id": "deadbeef12345678", "hint": "old", "by": "Mac-Studio", "banned_epoch": 1794000000.0, "expires_epoch": 1796592000.0,
                            "nodes": ["US-Burn"], "exits_count": 2, "repos_count": 1}],
            "muted_repos": [{"repo": "9988776655443322", "label": "my-app", "at_epoch": 1794040000.0}]
          }
        }
      },
      "tools": [{
        "id": "claude", "cli_prefix": [], "enabled": true, "chrome": true, "settings_problems": [], "errors": [],
        "accounts": [{
          "key": "alice@example.com", "kind": "oauth", "login": "logged_in", "plan": "Max", "plan_tier": "advanced",
          "can": {"app": true, "web": true, "usage": true, "check": true, "cli": true},
          "usage": {"key": "alice@example.com", "source": "live", "fetched_epoch": 1794041900.0, "stale": false,
                    "five_hour": {"utilization": 10.0, "resets_epoch": 1794050000.0, "reset": false},
                    "seven_day": {"utilization": 50.0, "resets_epoch": 1794080000.0, "reset": false},
                    "use_first": {"left_percent": 50, "from_epoch": 1794000000.0, "until_epoch": 1794080000.0}},
          "risk": {
            "score": 88, "level": "high", "banned": false,
            "suspect": {"code": "account_on_hold", "detail": "官方返回 OAuthAccountOnHoldError（账号被冻结）", "at_epoch": 1794041800.0},
            "hard_conflict": true, "high_cluster": true, "max_link_pct": 92, "glance": "疑似封号",
            "factors": [{"code": "suspect_ban", "category": "feedback", "points": 85, "hard": true, "title": "疑似封号：官方返回 OAuthAccountOnHoldError（账号被冻结）", "advice": "确认被封就标记，误报就撤销"}],
            "linked": [{"key": "bob@example.com", "name": "bob", "pct": 92, "high": true, "summary": "现在的出口 IP 相同"}]
          }
        }]
      }]
    }
    """#
    let doc = try? DocumentDecoder.decode(StateDoc.self, from: Data(stateJSON.utf8))
    let alice = doc?.allAccounts.first
    check("state 的 config.risk、account.risk 与顶层 risk 完整解码",
          doc?.config?.risk?.intercept == .init(value: true, defaultValue: false)
          && doc?.config?.risk?.knobs[.quarantine]?.value == 48
          && doc?.risk?.highAccounts == 1
          && doc?.risk?.tools[.claude]?.tombstones.first?.shortID == "deadbeef"
          && doc?.risk?.tools[.claude]?.mutedRepos.first?.label == "my-app"
          && alice?.risk?.score == 88 && alice?.risk?.suspect?.code == "account_on_hold" && alice?.risk?.linked.first?.pct == 92)

    if let a = alice {
        let diags = Diagnosis.all(a, usage: a.usage, live: nil, now: 1794042000.0)
        check("高风险 / 疑似封号的账号不建议先用",
              diags.contains(where: { if case .highRisk = $0 { return true }; return false })
              && !diags.contains(where: { if case .useFirst = $0 { return true }; return false }))
        let emp = Employee.make(a, usage: a.usage, live: nil, now: 1794042000.0)
        check("总览 Employee 带出账号风控的短标签且没有 useFirst", emp.riskGlance?.glance == "疑似封号" && emp.useFirst == nil)
        check("标记上写的：疑似封号、已封号不带分数，别的写等级和分数",
              a.risk.map(Texts.riskBadgeText) == "疑似封号"
              && scored(#"{"score": 100, "level": "high", "banned": true}"#).map(Texts.riskBadgeText) == "已封号"
              && scored(#"{"score": 75, "level": "high"}"#).map(Texts.riskBadgeText) == "高风险 · 75 分"
              && scored(#"{"score": 12, "level": "low"}"#).map(Texts.riskBadgeText) == "低风险 · 12 分")
    }

    // 哪种工具的账号查：新版 cca 的 config.risk 有 claude、codex、agy 三项（默认只有 Claude），旧版没有：三种都查、没有开关
    let intercept = #""intercept": {"value": true, "default": false},"#
    let split = stateJSON.replacingOccurrences(of: intercept, with: intercept
        + #""claude": {"value": true, "default": true}, "codex": {"value": false, "default": false}, "agy": {"value": false, "default": false},"#)
    let now = try? DocumentDecoder.decode(StateDoc.self, from: Data(split.utf8)).config?.risk
    let old = doc?.config?.risk
    check("config.risk 的 claude、codex、agy：哪种工具的账号查；旧版 cca 没有这三项，三种都查",
          now.map { s in ToolID.allKnown.map(s.watches) } == [true, false, false] && now?.watch.count == 3 && now?.knobs.count == 3
          && old.map { s in ToolID.allKnown.map(s.watches) } == [true, true, true] && old?.watch.isEmpty == true)
    let calm = try? JSONDecoder().decode(StateRisk.self, from: Data(#"{"high_accounts": 0, "high_clusters": 0, "active_tombstones": 0, "tools": {}}"#.utf8))
    check("「账号风控」页上面那句：没有要看的时候说查的是哪几种工具的账号",
          Texts.riskPageSubtitle(calm) == "所有账号都没有高风险。"
          && Texts.riskPageSubtitle(calm, watched: ToolID.allKnown) == "所有账号都没有高风险。"
          && Texts.riskPageSubtitle(calm, watched: [.claude]) == "Claude 账号都没有高风险。"
          && Texts.riskPageSubtitle(calm, watched: [.claude, .codex]) == "Claude、ChatGPT 账号都没有高风险。"
          && Texts.riskPageSubtitle(calm, watched: []).hasPrefix("检测已全部关闭")
          && Texts.riskPageSubtitle(doc?.risk, watched: [.claude]) == "1 个账号需要留意 · 1 组账号关联度过高 · 1 条封号记录生效中。第三方 API 账号不检测。")
    check("设置里的说明：有开关的说默认只检测 Claude，旧版 cca 的不提；启动前检查打开后才问，关着也照样评分",
          Texts.riskSettingsCaption(watchable: true).contains("默认只检测 Claude 账号") && !Texts.riskSettingsCaption(watchable: false).contains("默认")
          && [Texts.riskSettingsCaption(watchable: true), Texts.riskSettingsCaption(watchable: false), Texts.riskInterceptAbout].allSatisfy {
              $0.contains("打开") && $0.contains("关着也照样评分") && $0.hasSuffix("已封号的账号和它用过的出口都不能用。")
          })
    check("三项时间间隔：0 是不检查，整小时、整天的只写一个单位",
          Texts.riskKnobChoice(.cooldown, 0, default: 5) == "不检查" && Texts.riskKnobChoice(.cooldown, 5, default: 5) == "5 分钟（默认）"
          && Texts.riskKnobChoice(.travel, 60, default: 60) == "1 小时（默认）" && Texts.riskKnobChoice(.travel, 90, default: 60) == "90 分钟"
          && Texts.riskKnobChoice(.quarantine, 48, default: 48) == "2 天（默认）" && Texts.riskKnobChoice(.quarantine, 12, default: 48) == "12 小时")

    if let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }) {
        let t = ScriptedTransport { request, _ in
            switch request.arguments {
            case ["_gui", "hello"]: return response(0, stdout: hello)
            case ["_gui", "state"]: return response(0, stdout: split)
            case let a where a.first == "risk": return response(0, [.result(ResultEvent(code: .riskSettings, message: "ChatGPT 账号的风控检测已打开：显示风险评分，启动前先检查"))])
            default: return response(0, stdout: SampleDocs.clientUpdates)
            }
        }
        let m = makeModel(t)
        await m.start()
        let before = (m.riskWatchedTools, m.riskWatchable(.agy))
        m.setRiskWatch(.claude, true)
        m.setRiskWatch(.codex, true)
        let pending = m.riskWatchedTools
        m.setRiskWatch(.codex, false)
        _ = await waitUntil { m.riskWatchPending.isEmpty }
        let asked = t.requests.map(\.arguments).filter { $0.first == "risk" }
        check("开关一种工具的检测：已经是这样的不跑，正在改的先照要改成的显示、不再收",
              before == ([.claude], true) && pending == [.claude, .codex] && asked == [["risk", "set", "codex", "on"]], "\(asked)")
        m.shutdown()
    }

    // 启动前多选拦截（risk_conflict）选 sanitize 后带授权重跑放行
    let scope = "pollute:alice:s1"
    let line = #"{"v":1,"ev":"consent","item":"risk_conflict","scope":"\#(scope)","grant":"risk_conflict:\#(scope)","title":"要继续的是另一个账号的对话","question":"仍然启动吗？","detail":"这个对话是用另一个 Claude 账号创建的","severity":"warn","default":"no","refuse":"不启动","choices":[{"grant":"risk_conflict:\#(scope)","label":"复制一份再继续"},{"grant":"risk_conflict.once:\#(scope)","label":"直接继续"}]}"#
    if let ask = EventLog.parseLine(Data(line.utf8)) {
        let t = ScriptedTransport { req, _ in req.grants.isEmpty ? response(2, [ask]) : response(0) }
        let p = ScriptedPrompter([], picks: [1])
        let r = await CcaClient(transport: t).execute(.app(.claude, key: "alice@example.com"), prompter: p)
        check("risk_conflict 多按钮同意按用户选项带 CCA_GRANT 重跑",
              r.status == .success && t.requests.last?.grants == ["risk_conflict.once:\(scope)"])
    }

    await cemeteryTests()
    await riskPageTests()
}

/// 「账号风控」页：三样，风险检测（`hello.risk`、`state.risk`）、触发 SafeGuard 的次数（`hello.safeguard`、`state.safeguard`）和 Claude 墓碑
/// （`hello.cemetery`、`state.cemetery`），有一样就有这一页
@MainActor private func riskPageTests() async {
    check("侧栏那一行：有封号记录时说几条，没有时说这一页有什么",
          Texts.riskSidebarSubtitle(tombstones: 2, views: [.check, .safeguard, .cemetery]) == "2 条封号记录"
          && Texts.riskSidebarSubtitle(tombstones: 0, views: [.check, .safeguard, .cemetery]) == "风险检测、SafeGuard、Claude 墓碑"
          && Texts.riskSidebarSubtitle(tombstones: 0, views: [.check, .cemetery]) == "风险检测、Claude 墓碑"
          && Texts.riskSidebarSubtitle(tombstones: 0, views: [.check]) == "风险评分、账号关联"
          && Texts.riskSidebarSubtitle(tombstones: 0, views: [.cemetery]) == "Claude 墓碑")

    // 页上切换看哪一样：记在设置里，下次打开还是它
    let prefs = MemoryPrefs()
    let m = makeModel(fixtureTransport(), prefs: prefs)
    await m.start()
    check("三样都有：能切换，默认看风险检测", m.riskPageAvailable && m.riskViewSwitchable && m.riskViews == [.check, .safeguard, .cemetery]
          && m.riskViewShown == .check && prefs.string(forKey: "risk.view") == nil)
    m.riskView = .cemetery
    check("切到 Claude 墓碑，记下来", m.riskViewShown == .cemetery && prefs.string(forKey: "risk.view") == "cemetery")
    m.shutdown()
    let again = makeModel(fixtureTransport(), prefs: prefs)
    await again.start()
    check("下次打开还看着 Claude 墓碑", again.riskViewShown == .cemetery)
    again.openRisk(.check)
    check("账号页的「查看全部账号」：打开这一页、看着风险检测", again.selection == .risk && again.riskViewShown == .check && prefs.string(forKey: "risk.view") == "check")
    again.shutdown()

    // 只有一样的（旧版 cca）：不给切换，看的就是它，设置里的不改；都没有的没有这一页
    guard let newer = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let hello = newer.replacingOccurrences(of: #" "safeguard": 1,"#, with: "")
    let noCemetery = hello.replacingOccurrences(of: #" "cemetery": 1,"#, with: "")
    let noRisk = hello.replacingOccurrences(of: #" "risk": 1,"#, with: "")
    let neither = noCemetery.replacingOccurrences(of: #" "risk": 1,"#, with: "")
    func shown(_ hello: String, _ kept: RiskView) async -> (page: Bool, switchable: Bool, view: RiskView, kept: RiskView) {
        let t = ScriptedTransport { r, _ in
            if r.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
            if r.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.connect()
        m.openRisk(kept)
        await m.loadState()
        defer { m.shutdown() }
        return (m.selection == .risk, m.riskViewSwitchable, m.riskViewShown, m.riskView)
    }
    let check1 = await shown(noCemetery, .cemetery), tombs = await shown(noRisk, .check), none = await shown(neither, .check)
    check("4.1.19～4.1.21 的 cca（没有 Claude 墓碑）：只看风险检测", check1 == (true, false, .check, .cemetery), "\(check1)")
    check("只有 Claude 墓碑的：只看它", tombs == (true, false, .cemetery, .check), "\(tombs)")
    check("都没有的旧版 cca：没有这一页，回到总览", !none.page && !none.switchable, "\(none)")
    let two = await shown(hello, .safeguard)
    check("4.1.22～4.1.30 的 cca（没有 SafeGuard 的次数）：两样，设置里留着的那一样没有时看风险检测", two == (true, true, .check, .safeguard), "\(two)")
}
