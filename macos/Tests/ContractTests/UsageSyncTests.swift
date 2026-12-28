import Foundation

// 额度在 Team 的设备之间同步（PROTOCOL 3.1 的 `by`，docs/dev/usage.md「额度同步」）：没登录的 Team 账号显示别的设备查到的；登录着的取新的那一份，
// 这台电脑上出的错照样说；从 Team 拿、什么时候自己再查。

private final class Box: @unchecked Sendable {
    var value: String
    init(_ value: String) { self.value = value }
}

private func fixtureText(_ name: String) -> String? { fixture(name).map { String(decoding: $0, as: UTF8.self) } }

/// 改过的 state：edit 拿到每个账号的字典（和它的键），改完放回去；sync 是 routing.sync
private func edited(_ state: String, sync: String? = nil, _ edit: (String, inout [String: Any]) -> Void) -> String {
    guard var doc = (try? JSONSerialization.jsonObject(with: Data(state.utf8))) as? [String: Any], var tools = doc["tools"] as? [[String: Any]] else { return state }
    for i in tools.indices {
        var accounts = tools[i]["accounts"] as? [[String: Any]] ?? []
        for j in accounts.indices { edit(accounts[j]["key"] as? String ?? "", &accounts[j]) }
        tools[i]["accounts"] = accounts
    }
    doc["tools"] = tools
    if let sync, var routing = doc["routing"] as? [String: Any] {
        routing["sync"] = sync
        doc["routing"] = routing
    }
    return (try? JSONSerialization.data(withJSONObject: doc)).map { String(decoding: $0, as: UTF8.self) } ?? state
}

@MainActor func usageSyncTests() async {
    section("Team 里别的设备查到的额度")
    let now = 1_794_042_000.0
    func entry(_ by: String?, _ age: Double, source: String = "cache", stale: Bool = false, error: String? = nil) -> UsageEntry {
        var d: [String: Any] = ["key": "k", "source": source, "stale": stale, "fetched_epoch": now - age,
                                "five_hour": ["utilization": 10, "reset": false], "seven_day": ["utilization": 20, "reset": false]]
        if let by { d["by"] = by }
        if let error { d["error_code"] = error }
        return try! JSONDecoder().decode(UsageEntry.self, from: JSONSerialization.data(withJSONObject: d))
    }
    func said(_ u: UsageEntry) -> String { Texts.usageFreshness(u, now: now) }
    check("在哪台设备上、多久以前查的", said(entry("mini", 200)) == "3 分钟前在 mini 上查询" && said(entry("mini", 5)) == "刚刚在 mini 上查询"
          && said(entry("mini", 7300, stale: true)) == "数据已经过时，2 小时前在 mini 上查询")
    check("这台电脑自己查到的照旧", said(entry(nil, 200, source: "live")) == "3 分钟前查询" && said(entry(nil, 200)) == "缓存，3 分钟前更新"
          && said(entry(nil, 7300, stale: true)) == "数据已经过时，2 小时前更新" && said(entry(nil, 700, source: "live")) == "缓存，11 分钟前更新")
    check("绿点：10 分钟内查到的，在哪台设备上都算", entry("mini", 599).isFresh(now: now) && !entry("mini", 601).isFresh(now: now)
          && entry(nil, 599, source: "live").isFresh(now: now) && !entry(nil, 5).isFresh(now: now))
    check("这次没查到：自己以前的缓存画成灰的，别的设备刚查到的不灰", entry(nil, 5, error: "timeout").isOld && !entry("mini", 5, error: "timeout").isOld
          && entry("mini", 5, stale: true).isOld && !entry(nil, 5).isOld)
    check("空的、类型不对的 by 当作没有", entry("", 5).by == nil
          && (try? JSONDecoder().decode(UsageEntry.self, from: Data(#"{"key":"k","source":"cache","by":3}"#.utf8)))?.by == nil)

    guard let hello = fixtureText("hello.json"), let state = fixtureText("state.json") else {
        check("夹具", false)
        return
    }
    let helloBox = Box(hello), stateBox = Box(state), usageBox = Box("")
    let t = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: helloBox.value) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: stateBox.value) }
        if request.arguments.contains("usage") { return response(1, stdout: usageBox.value) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m = makeModel(t, prefs: MemoryPrefs())
    await m.start()
    defer { m.shutdown() }
    let carolRef = AccountRef(tool: .claude, key: "carol@example.com"), frankRef = AccountRef(tool: .codex, key: "frank@example.com")
    func carol() -> Account { m.account(carolRef)! }
    guard m.account(carolRef) != nil, let frank = m.account(frankRef) else {
        check("夹具里有 carol、frank", false)
        return
    }

    // 没登录的
    check("没登录的 Team 账号：显示别的设备查到的", m.usage(for: carol())?.by == "alice-mini" && m.usage(for: carol())?.sevenDay?.utilization == 48)
    check("账号的问题还是只说没登录", Diagnosis.all(carol(), usage: m.usage(for: carol()), live: nil, now: now) == [.loggedOut])
    check("「刷新用量」点得了：从 Team 拿", !carol().can.usage && m.usageFromTeam(carol()) && m.usageRefreshable(carol()))
    let bob = m.account(AccountRef(tool: .claude, key: "工作(bob@example.com)"))!, dave = m.account(AccountRef(tool: .claude, key: "测试(dave@example.com)"))!
    check("登录着的自己查；不是 Team 给的没有可拿的", !m.usageFromTeam(bob) && m.usageRefreshable(bob) && !m.usageShared(dave) && !m.usageFromTeam(dave))

    func with(_ key: String, _ patch: [String: Any]) -> String { edited(state) { k, a in if k == key { a.merge(patch) { $1 } } } }
    let missing = ["usage": "tool_missing", "cli": "tool_missing"]
    stateBox.value = with(carolRef.key, ["can_why": missing])
    await m.loadState()
    check("没装命令、有别的设备查到的：也能再拿一次", m.usageFromTeam(carol()))
    stateBox.value = with(carolRef.key, ["can_why": missing, "usage": NSNull()])
    await m.loadState()
    check("没装命令、一份都没有：说没装", !m.usageFromTeam(carol()) && m.usageShared(carol()))

    stateBox.value = with(carolRef.key, ["usage": NSNull(), "plan": "", "plan_tier": ""])
    await m.loadState()
    usageBox.value = #"{"version":1,"kind":"usage","generated_epoch":\#(now),"accounts":[{"account":"\#(carolRef.key)","key":"\#(carolRef.key)","source":"none","error":"还没登录","error_code":"login"}]}"#
    m.refreshUsage(tool: .claude, key: carolRef.key, manual: true)
    check("别的设备也没查到过：说一句，不弹出错的框", await waitUntil { m.toast?.text == Texts.usageNotInTeam } && m.sheet == nil && m.usageFailure[.claude] == nil)
    check("跑的是 cca usage 账号 --json", t.requests.last { $0.arguments.contains("usage") }?.arguments == ["usage", carolRef.key, "--json"])
    check("拿完了还是没有", m.usage(for: carol()) == nil)

    // 额度用完、快用完：没登录的账号这台电脑上用不了，不提醒
    func full(_ key: String) -> String {
        edited(state, sync: "ok") { k, a in
            guard k == key else { a["usage"] = NSNull(); return }
            var u = a["usage"] as? [String: Any] ?? [:]
            u["five_hour"] = ["utilization": 100, "resets_epoch": Date().timeIntervalSince1970 + 3600, "reset": false]
            a["usage"] = u
        }
    }
    stateBox.value = full(carolRef.key)
    await m.loadState()
    var alerts = UsageAlerts()
    let quiet = alerts.update(m.usageAlertItems(), now: Date().timeIntervalSince1970)
    check("没登录的账号额度用完了：菜单栏不带标记，不弹通知", m.usage(for: carol())?.fiveHour?.utilization == 100 && !m.needsAttention && quiet.isEmpty)
    stateBox.value = full(bob.key)
    await m.loadState()
    check("登录着的照旧", m.needsAttention && !alerts.update(m.usageAlertItems(), now: Date().timeIntervalSince1970).isEmpty)

    // 登录着的：这台电脑上登录失效了，别的设备后来又查到了
    stateBox.value = state
    await m.loadState()
    let cached = frank.usage?.fetchedEpoch ?? 0
    func frankUsage(_ by: String?, _ at: Double) -> String {
        with(frankRef.key, ["usage": ["key": frankRef.key, "source": "cache", "fetched_epoch": at, "stale": false, "by": by ?? NSNull(),
                                      "seven_day": ["utilization": 77, "reset": false],
                                      "use_first": ["left_percent": 23, "from_epoch": at, "until_epoch": at + 7200]] as [String: Any]])
    }
    usageBox.value = #"{"version":1,"kind":"usage","tool":"codex","generated_epoch":\#(now),"accounts":[{"account":"\#(frankRef.key)","key":"\#(frankRef.key)","source":"cache","fetched_epoch":\#(cached),"stale":true,"error":"登录已失效","error_code":"auth","error_detail":"x"}]}"#
    m.refreshUsage(tool: .codex, key: frankRef.key, manual: false)
    _ = await waitUntil { m.usageRefreshingKeys.isEmpty && m.usage(for: frank)?.errorCode == .auth }
    stateBox.value = frankUsage("mini", cached + 600)
    await m.loadState()
    let shared = m.usage(for: m.account(frankRef)!)
    check("登录失效以后别的设备查到了：数字换成新的，登录失效照样说，不建议先用", shared?.by == "mini" && shared?.sevenDay?.utilization == 77
          && shared?.errorCode == .auth && shared?.error == "登录已失效" && shared?.useFirst == nil && m.loginExpired(m.account(frankRef)!))
    stateBox.value = frankUsage(nil, cached + 900)
    await m.loadState()
    let own = m.usage(for: m.account(frankRef)!)
    check("这台电脑自己又查到了（在终端里查的）：不再说失效", own?.by == nil && own?.errorCode == nil && own?.useFirst != nil && !m.loginExpired(m.account(frankRef)!))

    // 旧版 cca：没有 usage_sync
    helloBox.value = hello.replacingOccurrences(of: #""usage_sync": 1,"#, with: "")
    let old = makeModel(t, prefs: MemoryPrefs())
    await old.start()
    defer { old.shutdown() }
    let c = old.account(carolRef)!
    check("旧版 cca：没登录的不能刷新", old.hello?.usageSync == nil && !old.usageFromTeam(c) && !old.usageRefreshable(c) && !old.usageShared(c))
}
