import Foundation

/// 触发 SafeGuard 的次数和按次数退避的提醒（PROTOCOL 2.2 的 `safeguard`，docs/dev/risk.md「SafeGuard」）：解码、过了零点的次数、说法、
/// 总览和账号页的提醒、通知什么时候弹、提醒的开关、「账号风控」页的第三样。怎么数、怎么退避在 cca（cli/src/cmd/risk/safeguard.rs 的测试）。

private let t0 = 1794042000.0   // 2026-11-07 17:00（上海）
private let bobRef = AccountRef(tool: .claude, key: "工作(bob@example.com)")

private func guarded(today: Int = 1, week: Int = 1, month: Int = 1, total: Int = 1, level: Int = 1, until: Double? = t0 + 900,
                     alert: Double? = t0 - 60, last: Double? = t0 - 60, next: Int = 30) -> [String: Any] {
    ["today": today, "week": week, "month": month, "total": total, "last_epoch": last ?? NSNull(), "kinds": [["code": "cyber", "text": "网络安全", "count": total]],
     "level": level, "pause": until.map { ["minutes": 15, "until_epoch": $0] as [String: Any] } ?? NSNull(), "next_minutes": next, "alert_epoch": alert ?? NSNull()]
}

private func acct(_ g: [String: Any]?, key: String = "工作(bob@example.com)", login: String = "logged_in", kind: String = "oauth") -> Account {
    var d: [String: Any] = ["key": key, "id": "bob-1", "name": "工作", "kind": kind, "login": login, "plan": "Max", "plan_tier": "advanced",
                            "health": ["version": 1, "checked_at": t0 - 600, "age_seconds": 600, "stale": false, "applies": true, "result": "ok"]]
    if let g { d["safeguard"] = g }
    return Account.sample(d, tool: .claude)
}

private func total(warn: Bool = true, on: Bool = true, day: Double = t0 + 7 * 3600) -> StateSafeguard {
    let d: [String: Any] = ["on": on, "warn": warn, "since_epoch": t0 - 86400 * 60, "day_ends_epoch": day, "week_ends_epoch": day + 86400,
                            "month_ends_epoch": day + 86400 * 23, "unattributed": ["today": 0, "week": 0, "month": 0, "total": 0]]
    return try! JSONDecoder().decode(StateSafeguard.self, from: JSONSerialization.data(withJSONObject: d))
}

func safeguardTests() async {
    section("SafeGuard")
    var sh = Calendar(identifier: .gregorian)
    sh.timeZone = TimeZone(identifier: "Asia/Shanghai")!

    // 夹具：bob 今天 2 次、正建议停一停，erin 这个月 1 次，没触发过的都是 0；第三方 API 账号也有，ChatGPT 的没有
    guard let s = loadFixture(StateDoc.self, "state.json"), let all = s.safeguard, let bob = s.account(bobRef)?.safeguard else {
        check("state.json 含 safeguard", false)
        return
    }
    let of = { (k: String) in s.account(AccountRef(tool: .claude, key: k))?.safeguard }
    check("各账号的次数", bob.counts == SafeguardCounts(today: 2, week: 3, month: 5, total: 12) && of("erin@example.com")?.counts == SafeguardCounts(month: 1, total: 3)
          && of("carol@example.com")?.counts == SafeguardCounts() && of("直连接口")?.counts.total == 1 && s.tool(.codex)?.accounts.allSatisfy { $0.safeguard == nil } == true)
    check("建议停到什么时候：过了就没有", bob.pausedUntil(now: t0) == t0 + 1500.46 && bob.pausedUntil(now: t0 + 1501) == nil && of("erin@example.com")?.pausedUntil(now: t0) == nil)
    check("过了今天、这一周、这个月：状态没重读也归零，一共的不变",
          all.counts(bob.counts, now: t0) == bob.counts
          && all.counts(bob.counts, now: all.dayEndsEpoch!) == SafeguardCounts(week: 3, month: 5, total: 12)
          && all.counts(bob.counts, now: all.weekEndsEpoch!) == SafeguardCounts(month: 5, total: 12)
          && all.counts(bob.counts, now: all.monthEndsEpoch!) == SafeguardCounts(total: 12))
    let odd = Account.sample(["key": "a@example.com", "safeguard": ["today": 1]], tool: .claude), old = Account.sample(["key": "a@example.com"], tool: .claude)
    check("缺了一共几次的当作没有；旧版 cca 没有这一项", odd.safeguard == nil && old.safeguard == nil)

    // 说法（iPhone、Android 一字不差）
    check("次数那一句", Texts.safeguardCounts(bob.counts) == "今天 2 次 · 本周 3 次 · 本月 5 次 · 历史 12 次")
    check("停到什么时候：今天的只写几点，明天的说明天",
          Texts.safeguardPause(until: t0 + 1500, now: t0, calendar: sh) == "建议停到 17:25" && Texts.safeguardPause(until: t0 + 9 * 3600, now: t0, calendar: sh) == "建议停到 明天 02:00"
          && Texts.safeguardGlance(until: t0 + 1500, now: t0, calendar: sh) == "触发 SafeGuard，建议停到 17:25")
    check("停多久", [15, 30, 60, 120, 1440].map(Texts.safeguardMinutes) == ["15 分钟", "30 分钟", "1 小时", "2 小时", "24 小时"] && Texts.safeguardNext(bob.nextMinutes) == "再触发一次建议停 1 小时")
    check("最近一次和类别：不认得的类别写原名；都没写类别的不说",
          Texts.safeguardLine(bob, counted: true, now: t0, calendar: sh) == "最近一次 16:55 · 网络安全 9 次、zz_new 1 次、没写类别 1 次"
          && of("直连接口").map { Texts.safeguardLine($0, counted: true, now: t0, calendar: sh) } == "最近一次 10 月 20 日",
          Texts.safeguardLine(bob, counted: true, now: t0, calendar: sh))
    check("没有次数的：看过会话记录才说没有触发过", of("carol@example.com").map { [Texts.safeguardLine($0, counted: true, now: t0), Texts.safeguardLine($0, counted: false, now: t0)] } == ["没有触发过", "还没有统计过"]
          && Texts.safeguardZero(on: true, counted: true) == "没有触发过。" && Texts.safeguardZero(on: true, counted: false) == Texts.safeguardNever
          && Texts.safeguardZero(on: false, counted: true) == Texts.safeguardOff)
    check("从什么时候数起、数的是哪些", Texts.safeguardScope(since: all.sinceEpoch, now: t0, calendar: sh) == "从 9 月 1 日的会话记录数起。只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。"
          && Texts.safeguardScope(since: nil, now: t0).hasPrefix("只数 Claude Code"), Texts.safeguardScope(since: all.sinceEpoch, now: t0, calendar: sh))
    // 官方没说过触发多了会怎样：不吓唬人；也不劝人换个账号接着发
    let said = Texts.safeguardHow + [Texts.safeguardIntro, Texts.safeguardWarnAbout, Texts.safeguardOff, Texts.safeguardNever, Texts.safeguardAdvice(until: t0 + 60, now: t0, calendar: sh)]
    check("不说会封号，不建议换账号", !said.contains { $0.contains("封") || $0.contains("换个账号") || $0.contains("换一个账号") || $0.contains("别的账号") })

    // Diagnosis、总览：正建议停的提醒一句，也不建议先用它；没登录的只说登录的事
    let paused = acct(guarded())
    check("账号页那句话", Diagnosis.all(paused, usage: nil, live: nil, now: t0) == [.safeguard(until: t0 + 900)] && Diagnosis.safeguard(until: 0).blocksUseFirst)
    check("过了、关着提醒（没有 pause）、没登录的不提", Diagnosis.all(paused, usage: nil, live: nil, now: t0 + 901).isEmpty
          && Diagnosis.all(acct(guarded(until: nil)), usage: nil, live: nil, now: t0).isEmpty
          && Diagnosis.all(acct(guarded(), login: "logged_out"), usage: nil, live: nil, now: t0) == [.loggedOut])
    let desk = Employee.make(paused, usage: nil, live: nil, now: t0)
    check("总览：头条不变，多一句提醒，读屏也念", desk.mood == .idle && desk.flags.isEmpty && desk.safeguardUntil == t0 + 900
          && Texts.deskLabel(desk, appLabel: "", now: t0).hasSuffix("空闲，" + Texts.safeguardGlance(until: t0 + 900, now: t0)), Texts.deskLabel(desk, appLabel: "", now: t0))
    let api = Employee.make(acct(guarded(), key: "直连接口", login: "api", kind: "api"), usage: nil, live: nil, now: t0)
    check("第三方 API 账号也提醒", api.safeguardUntil == t0 + 900)

    // 通知：该弹的那一次弹一条，同一次只弹一次；下一次该弹的才再弹
    var a = SafeguardAlerts()
    let first = a.update([paused], total: total(), now: t0)
    check("通知：到了该弹的那一次弹一条", first == [.init(account: paused.ref, stable: paused.stableID, name: "工作", today: 1, untilEpoch: t0 + 900, alertEpoch: t0 - 60)], "\(first)")
    check("通知：同一次不再弹（建议停的时候过了以后又触发、但不到该弹的那一级也不弹）",
          a.update([paused], total: total(), now: t0 + 60).isEmpty && a.update([acct(guarded(today: 3, level: 3, until: t0 + 7200, last: t0 + 1800))], total: total(), now: t0 + 1800).isEmpty)
    let next = a.update([acct(guarded(today: 4, level: 4, until: t0 + 9000, alert: t0 + 2000, last: t0 + 2000))], total: total(), now: t0 + 2000)
    check("通知：下一次该弹的再弹", next.map(\.today) == [4] && next.first?.identifier == first.first?.identifier)
    var b = SafeguardAlerts()
    check("通知：关着提醒、已经过了、没有该弹的、旧版 cca 的不弹，也不记",
          b.update([paused], total: total(warn: false), now: t0).isEmpty && b.update([paused], total: nil, now: t0).isEmpty
          && b.update([paused], total: total(), now: t0 + 901).isEmpty && b.update([acct(guarded(alert: nil))], total: total(), now: t0).isEmpty
          && b.update([acct(nil)], total: total(), now: t0).isEmpty && b.memo.isEmpty)
    check("通知：记着的存得下、读得回", (try? JSONDecoder().decode(SafeguardAlerts.self, from: JSONEncoder().encode(a))) == a)
    let note = Texts.safeguardNote(first[0], now: t0, calendar: sh)
    check("通知的字", note == ("触发了 SafeGuard", "工作 · Claude", "今天第 1 次，建议停到 17:15 再用"), "\(note)")
    var c = SafeguardAlerts()
    let night = c.update([paused], total: total(day: t0 - 1), now: t0)
    check("通知：零点以前触发的不说今天第几次", night.first.map { Texts.safeguardNote($0, now: t0, calendar: sh).body } == "建议停到 17:15 再用")

    await safeguardModelTests()
}

@MainActor private func safeguardModelTests() async {
    let t = ScriptedTransport { r, _ in
        switch r.arguments {
        case ["_gui", "hello"]: return response(0, stdout: fixture("hello.json").map { String(decoding: $0, as: UTF8.self) } ?? "")
        case ["_gui", "state"]: return response(0, stdout: fixture("state.json").map { String(decoding: $0, as: UTF8.self) } ?? "")
        case let a where a.first == "risk": return response(0, [.result(ResultEvent(code: .riskSettings, message: "触发 SafeGuard 后不提醒了"))])
        default: return response(0, stdout: SampleDocs.clientUpdates)
        }
    }
    let m = makeModel(t)
    await m.start()
    check("有几个账号正建议停一停（侧栏右边的标签）", m.safeguardAvailable && m.safeguardPaused(now: t0) == 1 && m.safeguardPaused(now: t0 + 86400) == 0
          && Texts.safeguardPausedTag(1) == "1 个建议暂停")
    let before = m.safeguardWarnOn && m.state?.safeguard?.warn == true
    m.setSafeguardWarn(true)
    m.setSafeguardWarn(false)
    let pending = m.safeguardWarnOn
    m.setSafeguardWarn(true)
    _ = await waitUntil { m.safeguardWarnPending == nil }
    let asked = t.requests.map(\.arguments).filter { $0.first == "risk" }
    check("提醒的开关：已经是这样的不跑，正在改的先照要改成的显示、不再收", before && !pending && asked == [["risk", "set", "safeguard", "off"]], "\(asked)")
    m.shutdown()
}
