import Foundation

/// 实际模型（PROTOCOL 2.2 的 `actual_models`，docs/dev/cost.md「实际模型」）：解码、说法、账号页什么时候有这一节。怎么数、怎么判在 cca
/// （cli/src/cmd/cost/actual.rs 的测试）；说法和 `cca agy cost actual` 的表格一字不差（cli/src/cmd/cost/table.rs 的测试钉着同样的句子）。

private let t0 = 1794042000.0   // 2026-11-07 17:00（上海）
private let ginaRef = AccountRef(tool: .agy, key: "工作(gina@example.com)")
private let henryRef = AccountRef(tool: .agy, key: "henry@example.com")

private func text(_ name: String) -> String? { fixture(name).map { String(decoding: $0, as: UTF8.self) } }

private func models(_ d: [String: Any]) -> ActualModels? {
    try? JSONDecoder().decode(ActualModels.self, from: JSONSerialization.data(withJSONObject: d))
}

private func row(_ verdict: String, _ actual: String, asked: String? = nil, source: String = "cli", n: Int = 1,
                 first: Double = t0 - 86400, last: Double = t0 - 3600) -> [String: Any] {
    ["source": source, "asked": asked ?? NSNull(), "actual": actual, "verdict": verdict, "requests": n, "first_epoch": first, "last_epoch": last]
}

@MainActor func actualModelsTests() async {
    section("实际模型")
    var sh = Calendar(identifier: .gregorian)
    sh.timeZone = TimeZone(identifier: "Asia/Shanghai")!

    // 夹具：gina 有四种（不是选的模型、变体、两种一致的），henry 没有记录；无法识别账号的里有 Antigravity App 的
    guard let s = loadFixture(StateDoc.self, "state_agy.json"), let gina = s.account(ginaRef)?.actualModels, let rest = s.actualModels?.unattributed else {
        check("state_agy.json 含 actual_models", false)
        return
    }
    check("夹具：gina 近 30 天 1840 次请求、49 次不一致，四种；henry 没有；无法识别账号的 215 次",
          gina.days == 30 && gina.requests == 1840 && gina.differs == 49 && gina.rows.count == 4 && gina.more == 0
          && s.account(henryRef)?.actualModels == nil && s.actualModels?.days == 30 && rest.requests == 215 && rest.differs == 3)
    check("一行：来源、选的模型、实际模型、结论、次数、头一次和最近一次",
          gina.rows.first.map { $0.source == .cli && $0.asked == "Gemini Neon (High)" && $0.actual == "gemini-4-carbon" && $0.verdict == .other
              && $0.requests == 12 && $0.firstEpoch == 1794031200 && $0.lastEpoch == 1794034800 } == true)
    check("不一致的在前，一致的不写选的模型", gina.rows.map(\.verdict) == [.other, .variant, .same, .same] && gina.rows.suffix(2).allSatisfy { $0.asked == nil })
    check("有 App 里的请求时才写来源", !gina.showsSource && rest.showsSource && rest.rows.map(\.source) == [.app, .app, .cli])
    check("只有 Antigravity 有（features.actual_models）；Claude、没给 features 的旧版 cca 没有",
          s.tool(.agy)?.features.actualModels == true && s.tool(.claude)?.features.actualModels == false && !ToolFeatures.defaults(.agy).actualModels
          && loadFixture(StateDoc.self, "state.json").map { $0.actualModels == nil && $0.allAccounts.allSatisfy { $0.actualModels == nil } } == true)

    // 说法（和 cca agy cost actual 的表格一字不差）
    check("结论、来源的叫法：不认识的结论当不一致，不认识的来源照 cca 给的写",
          [ActualVerdict.same, .variant, .other, ActualVerdict(rawValue: "zz_new")].map(Texts.actualVerdict) == ["一致", "变体", "不一致", "不一致"]
          && [ActualSource.cli, .app, ActualSource(rawValue: "ide")].map(Texts.actualSource) == ["命令行", "App", "ide"])
    check("那一句", Texts.actualSummary(gina) == "近 30 天 1,840 次请求，其中 49 次与选的模型不一致"
          && models(["days": 30, "requests": 7, "differs": 0, "rows": [row("same", "gemini-4-neon", n: 7)]]).map(Texts.actualSummary) == "近 30 天 7 次请求，实际回答的都是选的模型",
          Texts.actualSummary(gina))
    let days = gina.rows.map { Texts.actualDays($0, now: t0, calendar: sh) }
    check("哪几天：同一天只写一个，同一个月的后面只写日，跨月的两头都写",
          days == ["11 月 7 日", "11 月 5 日–6 日", "10 月 11 日–11 月 7 日", "10 月 19 日–11 月 7 日"], "\(days)")
    check("没有记录的那一句、没列出的", Texts.actualNone(days: 30) == "近 30 天没有请求记录。" && Texts.actualMore(3) == "还有 3 种没有列出。")
    check("几句说明", Texts.actualTitle == "实际模型" && Texts.actualCaption == "每次请求选的模型，和服务器报的、实际回答的模型是否一致。"
          && Texts.actualUnattributed == "无法识别账号"
          && Texts.actualUnattributedNote == "Antigravity App 里的请求、直接运行 agy 的请求：各 Gemini 账号共用同一份会话库，无法识别属于哪个账号。"
          && Texts.actualFootnote == "只比对服务器报的模型名：名称一致不代表没有「降智」，那个用「模型检测」查。变体是名称比选的模型多出几段的版本（多半是灰度、试验中的）。")

    // 解码：缺的、不认识的、类型不对的
    let odd = models(["requests": 5, "rows": [row("zz_new", "gemini-9", asked: "Gemini 9", source: "ide", n: 5), ["verdict": "same"], row("same", "", n: 1)]])
    check("不认识的结论、来源照样解码（结论照不一致说），没有实际模型名的那一行不要",
          odd?.rows.count == 1 && odd?.rows.first?.verdict.isKnown == false && odd?.rows.first?.verdict.shown == .other
          && odd?.rows.first?.source.rawValue == "ide" && odd?.days == 30 && odd?.differs == 0 && odd?.more == 0)
    let loose = models(["days": "x", "requests": "abc", "differs": 99, "more": -1,
                        "rows": [row("variant", "gemini-4-neon-b", asked: "Gemini Neon", n: 3), row("same", "gemini-4-neon", n: 4)]])
    check("数字不对的：一共几次照各行加，不一致的不多于一共的", loose?.requests == 7 && loose?.differs == 7 && loose?.days == 30 && loose?.more == 0)
    let none = Account.sample(["key": "a@example.com", "actual_models": ["days": 30, "requests": 0, "differs": 0, "rows": [] as [Any], "more": 0] as [String: Any]], tool: .agy)
    check("一行都没有的当作没有；旧版 cca 没有这一项", none.actualModels == nil && Account.sample(["key": "a@example.com"], tool: .agy).actualModels == nil)

    // 账号页什么时候有这一节：cca 说这个工具有、是官方账号，这个账号或者无法识别账号的有记录
    guard let hello = text("hello_agy.json"), let state = text("state_agy.json") else {
        check("夹具", false)
        return
    }
    func changed(_ change: (inout [String: Any]) -> Void) -> String {
        var d = (jsonObject(Data(state.utf8)) as? [String: Any]) ?? [:]
        change(&d)
        return String(decoding: (try? JSONSerialization.data(withJSONObject: d)) ?? Data(), as: UTF8.self)
    }
    func shown(_ state: String) async -> [Bool] {
        let t = ScriptedTransport { request, _ in
            if request.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
            if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            if request.arguments.contains("usage") { return response(0, stdout: tinyUsage) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t, prefs: MemoryPrefs())
        await m.start()
        return [ginaRef, henryRef].map { m.account($0).map(m.actualModelsShown) ?? false } + [m.accounts(.claude).contains(where: m.actualModelsShown)]
    }
    let all = await shown(state)
    check("有记录的账号有这一节；自己没有记录、无法识别账号的有记录时也有；Claude 的账号没有", all == [true, true, false], "\(all)")
    let own = await shown(changed { $0["actual_models"] = ["days": 30, "unattributed": NSNull()] as [String: Any] })
    check("无法识别账号的没有记录：只有自己有记录的账号有这一节", own == [true, false, false], "\(own)")
    let off = await shown(changed { d in
        d["tools"] = (d["tools"] as? [[String: Any]] ?? []).map { t -> [String: Any] in
            var t = t
            if t["id"] as? String == "agy", var f = t["features"] as? [String: Any] {
                f["actual_models"] = nil
                t["features"] = f
            }
            return t
        }
    })
    check("cca 没说这个工具有（旧版）：都没有这一节", off == [false, false, false], "\(off)")
}
