import Foundation

// MARK: - 以下只在 --full（手写的 Tests/Fixtures）里跑

func loadFixture<T: CcaDocument>(_ type: T.Type, _ name: String) -> T? {
    guard let d = fixture(name) else {
        check("有 \(name)", false)
        return nil
    }
    return try? DocumentDecoder.decode(T.self, from: d)
}

func fixtureAssertions() {
    section("手写数据")
    let bobRef = AccountRef(tool: .claude, key: "工作(bob@example.com)")
    if let h = loadFixture(HelloDoc.self, "hello.json") {
        check("hello：启用了 Codex、已安装", h.codexEnabled && h.installed && h.api == 1 && h.ccaVersion == "2.9.0")
        check("hello：gui", h.gui?.appVersion == "2.9.0" && h.gui?.stagedVersion == nil)
        check("hello：dock（cca 能整理程序坞，终端交接的脚本退出系统终端后调 _dock-tidy）", h.dock == 1)
        check("hello：install_cli（cca 能用官方安装脚本装 claude / codex / agy 命令）", h.installCLI == 1)
        check("hello：cost（cca 有折合金额）", h.cost == 1 && h.cost == CostAPI.version)
        check("hello：cost_line（状态栏里的本次金额的开关）", h.costLine == 1)
        check("hello：公开版（edition），能在 App 里换成私有版（edition_switch）", h.edition == "public" && !h.isPrivate && h.editionSwitch == 1)
        check("hello：风控、Claude 墓碑、触发 SafeGuard 的次数（risk、cemetery、safeguard）", h.risk == 1 && h.cemetery == 1 && h.safeguard == 1)
    }
    if let h = loadFixture(HelloDoc.self, "hello_nocodex_notinstalled.json") {
        check("hello_nocodex_notinstalled：没安装、没启用 Codex", !h.installed && !h.codexEnabled && h.tools[.claude]?.bin == nil)
        check("hello_nocodex_notinstalled：gui.app_version 为 null", h.gui?.appVersion == nil)
        check("hello_nocodex_notinstalled：没有 dock（旧版 cca）", h.dock == nil)
        check("hello_nocodex_notinstalled：没有 install_cli（旧版 cca）", h.installCLI == nil)
        check("hello_nocodex_notinstalled：没有 cost（旧版 cca）", h.cost == nil)
        check("hello_nocodex_notinstalled：没有 cost_line（旧版 cca）", h.costLine == nil)
        check("hello_nocodex_notinstalled：没有 edition、edition_switch（旧版 cca：当作公开版，不给换版本的入口）",
              h.edition == nil && !h.isPrivate && h.editionSwitch == nil && h.cemetery == nil && h.safeguard == nil)
    }
    if let s = loadFixture(StateDoc.self, "state.json") {
        let c = s.tool(.claude), x = s.tool(.codex)
        check("state：Claude 5 个官方账号 + 2 个 API 账号", c?.accounts.filter { !$0.isAPI }.count == 5 && c?.accounts.filter(\.isAPI).count == 2)
        let bob = s.account(bobRef)
        check("state：官方账号有账单页入口，第三方 API 账号没有", c?.accounts.allSatisfy { $0.can.billing == !$0.isAPI } == true)
        check("state：用量页入口只给 Claude 的官方账号", c?.accounts.allSatisfy { $0.can.limitResets == !$0.isAPI } == true
              && x?.accounts.allSatisfy { !$0.can.limitResets } == true)
        check("state：bob 的节点被 Team 锁定、登录着、上次用的、App 开着", bob?.pinned == true && bob?.pinnedNode == "US-B" && bob?.login == .loggedIn
              && bob?.isLast == true && bob?.appRunning == true && bob?.app?.pid == 4242)
        check("state：bob 的缓存用量", bob?.usage?.fiveHour?.utilization == 92 && bob?.usage?.source == .cache
              && bob?.usage?.sevenDaySonnet?.utilization == 60 && bob?.usage?.modelScoped.first?.name == "Sonnet")
        check("state：bob 的 DNS 泄露", bob?.health?.leak?.dns == .leak && bob?.health?.leak?.webrtc == .ok && bob?.health?.leak?.hasLeak == true
              && bob?.health?.trust == 97 && bob?.health?.tags == ["住宅IP"])
        let noteLeak = try? JSONDecoder().decode(Leak.self, from: Data(#"{"dns":"ok","webrtc":"note","line":"x","dns_message":"","webrtc_message":"只作提醒"}"#.utf8))
        check("WebRTC 备注（不是中国大陆的地址）：不算泄露，说明给界面看", noteLeak?.webrtc == .note && noteLeak?.hasLeak == false && noteLeak?.webrtcMessage == "只作提醒" && Texts.leak(.note, what: "WebRTC") == "WebRTC 有提示")
        let carol = s.account(AccountRef(tool: .claude, key: "carol@example.com"))
        check("state：carol 没登录、查不了用量", carol?.login == .loggedOut && carol?.can.usage == false && carol?.canWhy["usage"] == .notLoggedIn)
        check("state：carol 的额度是 Team 里别的设备查到的（by），自己查到的没有 by", carol?.usage?.by == "alice-mini" && carol?.usage?.fiveHour?.utilization == 34
              && carol?.usage?.source == .cache && bob?.usage?.by == nil)
        let dave = s.account(AccountRef(tool: .claude, key: "测试(dave@example.com)"))
        check("state：dave 登错号", dave?.login == .emailMismatch && dave?.loginEmail == "eve@example.com")
        let direct = s.account(AccountRef(tool: .claude, key: "直连接口"))
        check("state：直连的 API 账号", direct?.isAPI == true && direct?.port == nil && direct?.api?.host == "api.example.com"
              && direct?.health?.kind == .api && direct?.health?.port == nil && direct?.health?.route == .direct
              && direct?.loginEmail == "")
        let hk = s.account(AccountRef(tool: .claude, key: "香港接口"))
        check("state：走节点的 API 账号", hk?.isAPI == true && hk?.port == 7904 && hk?.node == "HK-A" && hk?.badge == nil)
        check("state：Codex 启用、1 个账号", x?.enabled == true && x?.accounts.count == 1 && x?.cliPrefix == ["codex"])
        let frank = x?.accounts.first
        check("state：frank 的 credits", frank?.usage?.credits?.balance == "12.5" && frank?.usage?.credits?.hasCredits == true
              && frank?.usage?.resetCredits?.availableCount == 2 && frank?.usage?.stale == true)
        check("state：frank 换了节点的旧检测结果", frank?.health?.applies == false && frank?.health?.stale == true
              && frank?.health?.result == .lowPurity && frank?.health?.leak == nil)
        check("state：frank（ChatGPT）有「邮箱」一节，交出去的是验证码（can.mail_code、mail.gives，cca 3.8.1 起）",
              frank?.can.mailCode == true && frank?.can.mail == false && frank?.can.mailSection == true && frank?.mail?.givesCode == true
              && bob?.can.mail == true && bob?.can.mailCode == false && bob?.can.mailSection == true)
        check("state：8 个槽位、1 个空的", s.routing?.slots.count == 8 && s.routing?.slots.filter(\.isEmpty).count == 1)
        check("state：套餐档位（bob 是 Ultra / premium，frank 是 Pro 500 / premium；没登录的 carol 照别的设备上看到的；登错号、API 账号是空的）",
              bob?.plan == "Ultra" && bob?.planTier == .premium && frank?.plan == "Pro 500" && frank?.planTier == .premium
              && carol?.plan == "Max" && carol?.planTier == .advanced && dave?.plan == "" && dave?.planTier == .unknown && direct?.planTier == .unknown
              && s.account(AccountRef(tool: .claude, key: "erin@example.com"))?.planTier == .advanced
              && s.account(AccountRef(tool: .claude, key: "grace@example.com"))?.planTier == .standard)
        check("state：命令行会话（bob 两个、香港接口一个，别的没有）", bob?.cliSessions == 2 && bob?.cli?.sinceEpoch == 1794041280
              && bob?.isWorking == true && hk?.cliSessions == 1 && hk?.isWorking == true && carol?.cli?.running == false
              && frank?.cliSessions == 0 && frank?.isWorking == false)
        check("state：bob 的两个会话这次合计 $3.42（状态栏记下的），香港接口（第三方 API）没有", bob?.cliUSD == 3.42 && bob?.cliUSDSessions == 2
              && hk?.cliUSD == nil && hk?.cliUSDSessions == 0 && carol?.cliUSD == nil
              && Texts.working(bob!, appLabel: "Claude App") == "Claude App 开着 · 终端里 2 个会话，本次 $3.42")
        check("state：bob 放在远程会话里的那一个本次 $1.25（cli.hosted），别的会话、香港接口没有", bob?.hostedUSD("3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a") == 1.25
              && bob?.hostedUSD("5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c") == nil && hk?.hostedUSD("3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a") == nil)
        check("state：路由器待同步", s.routing?.sync == .pending && s.routing?.localSync == .ok)
        check("state：notices", s.notices.count == 2 && s.notices[0].code == .policyPinned && s.notices[0].oldNode == "US-A"
              && s.notices[1].code == .nodesFilled && s.notices[1].tool == nil && s.notices[1].node == "HK-A")
        check("state：config", s.config?.routerConfigured == true && s.config?.localConfigured == false && s.config?.minTrust == 50
              && s.config?.leakCheck == true && s.config?.update == "auto" && s.config?.costLine == true)
        let review = s.config?.costReview
        check("state：config.cost_review（Codex 的自动审查按哪个模型折算：默认 GPT-6 Luna，能选的照 cca 价格表的先后，名字是 cca 给的）",
              review?.model == "codex-auto-review" && review?.pricedAs == "gpt-6-luna" && review?.defaultModel == "gpt-6-luna"
              && review?.choices.count == 11 && review?.choices.first == CostReviewSetting.Choice(id: "gpt-6.2-astra", name: "GPT-6.2 Astra")
              && review.map { Texts.costReviewChoice($0.choices[6], default: $0.defaultModel) } == "GPT-6 Luna（默认）")
        check("state：bob 的 Claude Code 还记着 Pro（账号现在是 Ultra），别的账号没有（null、Codex 没这个字段）",
              bob?.usage?.outdatedLoginPlan == "Pro" && s.account(AccountRef(tool: .claude, key: "erin@example.com"))?.usage?.outdatedLoginPlan == nil
              && frank?.usage?.outdatedLoginPlan == nil)
    }
    if let s = loadFixture(StateDoc.self, "state_nocodex.json") {
        let c = s.tool(.claude)
        check("state_nocodex：Codex 没启用", s.tool(.codex)?.enabled == false && s.tool(.codex)?.accounts.isEmpty == true)
        check("state_nocodex：没有 config.cost_review（旧版 cca：设置里不给自动审查的等效模型那一栏）", s.config != nil && s.config?.costReview == nil)
        check("state_nocodex：账号表校验不过", c?.tableInvalid.count == 1 && c?.tableInvalid.first?.message.isEmpty == false)
        check("state_nocodex：settings_problems", c?.settingsProblems == ["settings.json:ANTHROPIC_BASE_URL"] && c?.chrome == false)
        let alice = c?.accounts.first
        check("state_nocodex：alice 没缓存、没装 App 和 Chrome", alice?.usage == nil && alice?.canWhy["app"] == .appMissing
              && alice?.canWhy["web"] == .noChrome && alice?.plan == "Pro 200")
        check("state_nocodex：没装 Chrome 时没有账单页入口", alice?.can.billing == false)
        check("state_nocodex：policy_alias", s.notices.contains { $0.code == .policyAlias && $0.oldKey == "alice@example.com" })
    }
    if let u = loadFixture(UsageDoc.self, "usage_claude.json") {
        let bob = u.accounts.first { $0.key == bobRef.key }
        check("usage_claude：bob 实时", bob?.source == .live && bob?.fiveHour?.utilization == 92 && bob?.errorCode == nil)
        check("usage_claude：带小数的 resets_epoch", abs((bob?.fiveHour?.resetsEpoch ?? 0) - 1794050010.12) < 0.001)
        check("usage_claude：额外用量", bob?.extraUsage?.isEnabled == true && bob?.extraUsage?.utilization == 12.5)
        check("usage_claude：Claude Code 记的套餐过时了（bob 是 Pro，别的是 null）", bob?.outdatedLoginPlan == "Pro"
              && u.accounts.filter { $0.outdatedLoginPlan != nil }.count == 1)
        let carol = u.accounts.first { $0.key == "carol@example.com" }
        check("usage_claude：carol 没登录，用的是别的设备查到的，带出错原因", carol?.source == .cache && carol?.errorCode == .login && carol?.stale == true
              && carol?.fiveHour?.reset == true && carol?.by == "alice-mini" && bob?.by == nil)
        let dave = u.accounts.first { $0.key == "测试(dave@example.com)" }
        check("usage_claude：dave 没数据、登错号", dave?.source == UsageSource.none && dave?.errorCode == .mismatch
              && dave?.errorDetail == "eve@example.com" && dave?.fetchedEpoch == nil)
        check("usage_claude：跳过的 API 账号", u.skippedAPIAccounts == ["直连接口", "香港接口"] && u.tool == nil)
        check("usage_claude：generated_epoch", u.generatedEpoch == 1794042000)
    }
    if let u = loadFixture(UsageDoc.self, "usage_codex.json") {
        let f = u.accounts.first
        check("usage_codex：tool、credits", u.tool == .codex && f?.credits?.balance == "12.5" && f?.credits?.unlimited == false)
        check("usage_codex：reset_credits", f?.resetCredits?.availableCount == 2)
        check("usage_codex：整数的 resets_at", f?.fiveHour?.resetsEpoch == 1794049200 && f?.sevenDay?.resetsEpoch == 1794114000)
        check("usage_codex：本周额度 20 小时后重置、还剩 24%：建议先用（区间是重置前 24 小时到重置）",
              f?.useFirst == UseFirst(leftPercent: 24, fromEpoch: 1794027600, untilEpoch: 1794114000))
    }
    if let l = loadFixture(LiveDoc.self, "live_router.json") {
        let states = Set(l.slots.map(\.state))
        check("live_router：ok、drift、closed、unknown、empty 都有", states == [.ok, .drift, .closed, .unknown, .empty])
        check("live_router：路由器", l.route == .router && l.router?.backend == .openClash && l.router?.hook == true
              && l.router?.cron == true && l.atHome == true && l.hasDrift)
        check("live_router：drift 的槽位", l.slot(2)?.expected == "US-C" && l.slot(2)?.selected == "US-A")
    }
    if let l = loadFixture(LiveDoc.self, "live_router.json") {
        check("live_router：proxy_host", l.proxyHost == "192.0.2.10")
    }
    if let s = loadFixture(StateDoc.self, "state_account_unreadable.json") {
        check("state_account_unreadable：读不了的账号当作没登录", s.errors.first?.code == .accountUnreadable && s.errors.first?.tool == .claude
              && s.tool(.claude)?.accounts.first?.login == .loggedOut)
    }
    if let l = loadFixture(LiveDoc.self, "live_router_drift.json") {
        check("live_router_drift：有 drift", l.hasDrift && l.summary?.drift == 2)
    }
    if let l = loadFixture(LiveDoc.self, "live_local.json") {
        check("live_local：在外面（还没配置本机出口）", l.route == .local && l.local?.configured == false && l.router?.reachable == false
              && l.router?.error == nil && l.proxyHost == "127.0.0.1")
    }
    if let l = loadFixture(LiveDoc.self, "live_unreachable.json") {
        check("live_unreachable：已分配的槽位都 closed", l.slots.filter { $0.tool != nil }.allSatisfy { $0.state == .closed }
              && l.router?.reachable == false && l.router?.error?.code == .unreachable && l.summary?.closed == 7
              && l.proxyHost == "192.0.2.10")
    }
    if let c = loadFixture(CheckDoc.self, "check.json") {
        check("check：3 个账号、共用出口", c.accounts.count == 3 && c.sharedExitIPs == ["203.0.113.7"] && c.route == .router)
        check("check：直连的 API 账号没有端口", c.accounts.last?.port == nil && c.accounts.last?.node == nil
              && c.accounts.last?.health?.result == .apiUnreachable && c.accounts.last?.health?.route == .direct)
        let r = c.accounts[1].health
        check("check：受限地区（纯净度按 0 算）", r?.result == .restricted && r?.restrictedRegion == "中国大陆" && r?.trust == 0
              && r?.trustLabel == "可疑" && r?.leak == nil)
        check("check：check 的 health 不带 age_seconds / stale / applies", c.accounts.allSatisfy { $0.health?.ageSeconds == nil })
    }
    let consent = fixture("events_consent.jsonl").map(EventLog.parse) ?? []
    check("events_consent：低纯度要同意、默认不同意", consent.compactMap(\.consent).first.map {
        $0.item == .lowPurity && !$0.defaultYes && $0.grant == "low_purity:203.0.113.20" && $0.severity == .warn
    } ?? false)
    let exit = fixture("events_exit_mismatch.jsonl").map(EventLog.parse) ?? []
    check("events_exit_mismatch：和出口对不上，默认不打开；同意的三种办法各有各的授权，平常的那种也在里面", exit.compactMap(\.consent).first.map { c in
        c.item == .exitMismatch && !c.defaultYes && c.severity == .warn && c.refuse == "不打开" && c.choices.count == 3
            && c.grant == "exit_mismatch:\(c.scope)" && c.choices.map(\.grant) == ["exit_mismatch.follow:\(c.scope)", c.grant, "exit_mismatch.keep:\(c.scope)"]
            && c.choices.allSatisfy { !$0.label.isEmpty }
    } ?? false)
    check("events_exit_mismatch：没同意时的失败原因", exit.compactMap(\.fail).last?.code == .exitMismatch)
    let far = fixture("events_remote_launch.jsonl").map(EventLog.parse) ?? []
    check("events_remote_launch：在别的机器上起会话，那台机器发现了风险：默认不启动，照样启动的两种办法各有各的授权", far.compactMap(\.consent).first.map { c in
        c.item == .riskConflict && !c.defaultYes && c.severity == .warn && c.refuse == "不启动" && c.choices.map(\.grant) == [c.grant, "risk_conflict.mute:\(c.scope)"]
            && c.choices.allSatisfy { !$0.label.isEmpty }
    } ?? false)
    let open = fixture("events_open.jsonl").map(EventLog.parse) ?? []
    check("events_open：四步和结果", open.compactMap(\.step).map(\.code) == [.sync, .preflight, .prepare, .open]
          && open.last?.result?.code == .opened && open.last?.result?.port == 7901)
    let fail = fixture("events_fail.jsonl").map(EventLog.parse) ?? []
    check("events_fail：最后一条是 port_closed", fail.compactMap(\.fail).last?.code == .portClosed && fail.compactMap(\.fail).count == 2)
    let term = fixture("events_terminal.jsonl").map(EventLog.parse) ?? []
    check("events_terminal：在终端里登录", term.compactMap(\.terminal).first.map {
        $0.code == .login && $0.argv == ["login", "carol@example.com"] && $0.display == "cca login carol@example.com"
    } ?? false)
    let sync = fixture("events_sync.jsonl").map(EventLog.parse) ?? []
    check("events_sync：重载 OpenClash 默认同意", sync.compactMap(\.consent).first.map {
        $0.item == .routerReload && $0.defaultYes && $0.grant == "router_reload:OpenClash"
    } ?? false)

    // 时间只用 *_epoch：旧字段 resets_at / fetched_at 不解析（*_epoch 为 null 就不显示）
    let w1 = try? JSONDecoder().decode(UsageWindow.self, from: Data(#"{"utilization": 1, "resets_at": 1794049200}"#.utf8))
    check("只用 resets_epoch：缺它时没有重置时间", w1 != nil && w1?.resetsEpoch == nil)
    let w2 = try? JSONDecoder().decode(UsageWindow.self, from: Data(#"{"utilization": 1, "resets_at": "2026-11-07T11:13:30+00:00", "resets_epoch": null}"#.utf8))
    check("只用 resets_epoch：为 null 时没有重置时间", w2 != nil && w2?.resetsEpoch == nil && w2?.isReset(now: 1e10) == false)
    let e1 = try? JSONDecoder().decode(UsageEntry.self, from: Data(#"{"key": "k", "source": "cache", "fetched_at": "2026-11-07T08:56:00Z"}"#.utf8))
    check("只用 fetched_epoch", e1 != nil && e1?.fetchedEpoch == nil)
    // 文档种类不对
    let wrongKind = try? DocumentDecoder.decode(HelloDoc.self, from: fixture("state.json") ?? Data())
    check("kind 不对时不收", wrongKind == nil)
    check("stdout 前面混了别的行也能解码", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(("提示\n" + String(decoding: fixture("hello.json") ?? Data(), as: UTF8.self).replacingOccurrences(of: "\n", with: " ")).utf8))) != nil)
    check("空输出报错", (try? DocumentDecoder.decode(HelloDoc.self, from: Data("  \n".utf8))) == nil)
    // 缺 key 的账号丢掉，别的照样
    if let d = fixture("state.json"), var obj = jsonObject(d) as? [String: Any], var tools = obj["tools"] as? [[String: Any]],
       var accounts = tools[0]["accounts"] as? [[String: Any]] {
        accounts[1].removeValue(forKey: "key")
        tools[0]["accounts"] = accounts
        obj["tools"] = tools
        let s = (try? JSONSerialization.data(withJSONObject: obj)).flatMap { try? DocumentDecoder.decode(StateDoc.self, from: $0) }
        check("缺 key 的账号丢掉、别的照样", s?.tool(.claude)?.accounts.count == 6)
    }
}
