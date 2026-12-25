import Foundation

@MainActor
func riskTests() async {
    section("账号风控与防连坐")

    check("风控相关的结果码、失败码、同意项都登记在 allKnown",
          [ResultCode.riskSettings, .riskUnmute, .riskBanned, .riskUnban].allSatisfy(ResultCode.allKnown.contains)
          && [FailCode.riskBurnedExit, .riskAccountBanned, .riskExitCollision, .riskCrossDevice,
              .riskImpossibleTravel, .riskDeadRepo, .riskRepoHandoff, .riskSessionPollution].allSatisfy(FailCode.allKnown.contains)
          && ConsentItem.allKnown.contains(.riskConflict))

    check("CcaWatcher 识别 risk/ 下的状态与同步缓存，忽略锁文件",
          CcaWatcher.classify(relative: "risk/local.json") == .state
          && CcaWatcher.classify(relative: "risk/sync.json") == .state
          && CcaWatcher.classify(relative: "risk/team.0123456789abcdef0123456789abcdef.remote.json") == .state
          && CcaWatcher.classify(relative: "risk/risk.lock") == nil)

    check("风控命令参数拼装",
          CcaCommand.riskIntercept(on: false).arguments == ["risk", "set", "intercept", "off"]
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
          "intercept": {"value": true, "default": true},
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
                       "reasons": [{"code": "same_exit_ip", "pct": 92, "text": "当前落地到同一公网出口 IP"}]}],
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
            "suspect": {"code": "account_on_hold", "detail": "检测到 OAuthAccountOnHoldError", "at_epoch": 1794041800.0},
            "hard_conflict": true, "high_cluster": true, "max_link_pct": 92, "glance": "风控 疑似封禁",
            "factors": [{"code": "suspect_ban", "category": "feedback", "points": 85, "hard": true, "title": "疑似封禁", "advice": "确认立碑"}],
            "linked": [{"key": "bob@example.com", "name": "bob", "pct": 92, "high": true, "summary": "当前落地到同一公网出口 IP"}]
          }
        }]
      }]
    }
    """#
    let doc = try? DocumentDecoder.decode(StateDoc.self, from: Data(stateJSON.utf8))
    let alice = doc?.allAccounts.first
    check("state 的 config.risk、account.risk 与顶层 risk 完整解码",
          doc?.config?.risk?.intercept.value == true
          && doc?.config?.risk?.knobs[.quarantine]?.value == 48
          && doc?.risk?.highAccounts == 1
          && doc?.risk?.tools[.claude]?.tombstones.first?.shortID == "deadbeef"
          && doc?.risk?.tools[.claude]?.mutedRepos.first?.label == "my-app"
          && alice?.risk?.score == 88 && alice?.risk?.suspect?.code == "account_on_hold" && alice?.risk?.linked.first?.pct == 92)

    if let a = alice {
        let diags = Diagnosis.all(a, usage: a.usage, live: nil, now: 1794042000.0)
        check("高风险 / 疑似封禁账号自动阻断 useFirst 推荐",
              diags.contains(where: { if case .highRisk = $0 { return true }; return false })
              && !diags.contains(where: { if case .useFirst = $0 { return true }; return false }))
        let emp = Employee.make(a, usage: a.usage, live: nil, now: 1794042000.0)
        check("总览 Employee 带出高信噪比风控短标签且没有 useFirst", emp.riskGlance?.glance == "风控 疑似封禁" && emp.useFirst == nil)
    }

    // 启动前多选拦截（risk_conflict）选 sanitize 后带授权重跑放行
    let scope = "pollute:alice:s1"
    let line = #"{"v":1,"ev":"consent","item":"risk_conflict","scope":"\#(scope)","grant":"risk_conflict:\#(scope)","title":"跨号会话记录续接风险","question":"仍然启动吗？","detail":"检测到跨号会话","severity":"warn","default":"no","refuse":"不启动","choices":[{"grant":"risk_conflict:\#(scope)","label":"派生脱敏副本并启动（推荐）"},{"grant":"risk_conflict.once:\#(scope)","label":"这次原样续接"}]}"#
    if let ask = EventLog.parseLine(Data(line.utf8)) {
        let t = ScriptedTransport { req, _ in req.grants.isEmpty ? response(2, [ask]) : response(0) }
        let p = ScriptedPrompter([], picks: [1])
        let r = await CcaClient(transport: t).execute(.app(.claude, key: "alice@example.com"), prompter: p)
        check("risk_conflict 多按钮同意按用户选项带 CCA_GRANT 重跑",
              r.status == .success && t.requests.last?.grants == ["risk_conflict.once:\(scope)"])
    }
}
