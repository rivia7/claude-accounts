import Foundation

/// 「Claude 墓碑」（`state.cemetery`，PROTOCOL 2.2）：排序、界面上的说法、分组、标记套餐和来源，和那张夜景的排法（`CemeteryScene`，和 iPhone App 共用）
@MainActor
func cemeteryTests() async {
    guard let cm = loadFixture(StateDoc.self, "state.json")?.cemetery else {
        check("state.json 含 cemetery", false)
        return
    }
    words(cm)
    groups(cm)
    placing(cm)
    await marking()
    sceneLayout()
}

private func words(_ cm: StateCemetery) {
    let first = { (o: CemeterySortOrder) in cm.sortedTombs(by: o).map(\.name) }
    check("已封号的排序：最近、用得最短、最长、金额；不知道用了多久的排在按时长的最后",
          first(.recent) == ["主力二号", "w***@example.com", "老主力"] && first(.shortest) == ["主力二号", "老主力", "w***@example.com"]
          && first(.longest) == ["老主力", "主力二号", "w***@example.com"] && first(.usd) == ["老主力", "主力二号", "w***@example.com"])
    let accounts = Texts.cemeteryAccounts(cm.stats), early = Texts.cemeteryEarly(cm.stats), cost = Texts.cemeteryCost(cm.stats)
    check("「账号」：移出、删除的说清楚不算封号",
          accounts == ("5 个在用 · 3 个已封号", "另有 2 个已移出或删除，不算封号"), "\(accounts)")
    check("「存活率」四段", Texts.cemeteryRates(cm.stats).map(\.1) == ["83.3%", "83.3%", "83.3%", "41.7%"])
    check("「48 小时内被封」", early == ("1 个，占已封号的 50%", "被封前用了多久：中位数 13 天，最短 1 天，最长 25 天；另有 1 个没有使用记录，不算在内"), "\(early)")
    check("「封号前的折合金额」", cost.map { $0 == ("$3,923", "平均每个 $1,962 · 共 18,940 次请求") } == true, "\(String(describing: cost))")

    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let now = 1_794_042_000.0
    let gone = (cm.tombs + cm.retired).map { Texts.cemeteryGone($0, now: now, calendar: utc) }
    check("已封号、已移出的一行：用了多久、从哪天到哪天、节点、为什么",
          gone[0] == "用了 1 天 · 11 月 5 日到 11 月 6 日 · 节点 US-Burn · 官方返回 OAuthAccountOnHoldError（账号被冻结）"
          && gone[1] == "没有使用记录 · 10 月 31 日标记 · 节点 US-D · 在「studio-mac」上标记"
          && gone[3] == "用了 10 小时 · 11 月 4 日 · 节点 US-C · Team「书房组」不再分配，已移出账号列表"
          && gone[4] == "用了 10 天 · 10 月 19 日到 10 月 29 日 · Team「书房组」给的，已从账号列表删除",
          gone.joined(separator: "\n"))
    let short = (cm.tombs + cm.retired).map { Texts.cemeteryGone($0, now: now, used: false, calendar: utc) }
    check("旁边另写着用了多久的：这一行不重复，没有使用记录的照样说",
          short[0].hasPrefix("11 月 5 日到 11 月 6 日 · ") && short[1] == gone[1] && short[3].hasPrefix("11 月 4 日 · "), short.joined(separator: "\n"))
    // 已移出或删除的补标记：写全邮箱（不在账号列表里，没有别的叫法）；说清楚按哪天算、只算进统计。已封号的不再标记
    check("能补标记的只有已移出、删除的", cm.retired.allSatisfy(\.markable) && !cm.tombs.contains(where: \.markable))
    check("补标记的命令", CcaCommand.riskBan(.claude, key: cm.retired[1].email).arguments == ["risk", "banned", "judy@example.com"])
    var unused = cm.retired[0]
    (unused.bornEpoch, unused.endEpoch, unused.lifespanSecs) = (nil, nil, nil)
    let ask = [cm.retired[0], unused].map { Texts.cemeteryMarkDetail($0, now: now, calendar: utc) }
    check("补标记时问的那几句", ask == ["封号时间按最后一次使用（11 月 4 日）算。只算进「Claude 墓碑」的统计，不影响其他账号。",
                                "它没有使用记录，算不出用了多久。只算进「Claude 墓碑」的统计，不影响其他账号。"], ask.joined(separator: "\n"))
    let use = cm.active.map { Texts.cemeteryActive($0, now: now, calendar: utc) }
    check("在用的一行", use[1] == "已用 18 天 · 从 10 月 20 日开始" && use[4] == "没有使用记录"
          && Texts.cemeteryActive(cm.active[1], now: now, used: false, calendar: utc) == "从 10 月 20 日开始用", use.joined(separator: "\n"))

    // 一个都没封：不说占百分之几，也没有封号前的金额；折合金额关着时没有那一格
    var none = cm.stats
    none.bannedAccounts = 0
    check("没有账号被封",
          Texts.cemeteryAccounts(none) == ("5 个在用", "还没有账号被封；另有 2 个已移出或删除") && Texts.cemeteryCost(none) == nil)
    none.retiredAccounts = 0
    check("也没有移出、删除的", Texts.cemeteryAccounts(none).1 == "还没有账号被封")
    var blank = cm.stats
    (blank.unknownAccounts, blank.earlyAccounts, blank.earlyPct) = (3, 0, nil)
    (blank.medianLifespanSecs, blank.shortestLifespanSecs, blank.longestLifespanSecs) = (nil, nil, nil)
    check("被封的都没有使用记录：不说「没有」", Texts.cemeteryEarly(blank) == ("—", "没有使用记录，不知道被封前用了多久"))
    var off = cm.stats
    off.bannedUSD = nil
    check("折合金额关着：没有金额那一格", Texts.cemeteryCost(off) == nil)
    check("百分比：整数不带小数，说不准写 —", [100, 57.1, 0, nil].map { Texts.cemeteryPct($0) } == ["100%", "57.1%", "0%", "—"])

    // 夜景上：碑上刻的、指着哪一样说的
    check("碑上刻的：几天、几小时，不写零头", [86_400 * 24 + 40_000, 86_399, 3_600, 840, 5].map(Texts.cemeteryShortSpan) == ["24 天", "23 小时", "1 小时", "14 分钟", "1 分钟"])
    check("指着坡", Texts.cemeteryReading(secs: 10.4 * 86_400, pct: 83.3) == ("用满 10 天", "存活率 83.3%"))
    let said = [Texts.cemeteryPointed(cm.tombs[0]), Texts.cemeteryPointed(cm.tombs[1]), Texts.cemeteryPointed(cm.retired[0]), Texts.cemeteryPointed(cm.active[1])]
    check("指着碑、灯：是什么、套餐、来源，用了多久、花了多少；没标的、没有的不写",
          said[0] == ["Ultra · 外采", "用了 1 天 · $643"] && said[1] == ["没有使用记录"] && said[2].first == "已移出或删除 · Pro · 自养"
          && said[3].first == "在用 · Max · 外采" && said[3].last?.hasPrefix("已用 18 天") == true, "\(said)")
    check("读屏念的", Texts.cemeterySceneLabel(cm.stats) == "5 个在用 · 3 个已封号。存活率：48 小时 83.3%，7 天 83.3%，14 天 83.3%，30 天 41.7%")
}

private func groups(_ cm: StateCemetery) {
    check("按套餐、按来源分组：Pro、Max、Ultra，自养、外采一直有，别的有账号才有",
          cm.grouped && cm.groups(.plan).map(\.label) == ["Pro", "Max", "Ultra", "其他套餐", "没标记"] && cm.groups(.source).map(\.label) == ["自养", "外采", "没标记"])
    check("App 里的叫法和 cca 给的一样", CemeteryAxis.allCases.allSatisfy { a in cm.groups(a).allSatisfy { Texts.cemeteryGroupName(a, $0.id) == $0.label } })
    guard cm.byPlan.count == 5, cm.bySource.count == 3 else { return }
    let ultra = cm.only(cm.byPlan[2], by: .plan), bought = cm.only(cm.bySource[1], by: .source)
    check("只看一组：统计、三个列表都是这一组的",
          ultra.active.map(\.name) == ["工作"] && ultra.tombs.map(\.name) == ["主力二号", "老主力"] && ultra.retired.isEmpty && ultra.stats == cm.byPlan[2].stats
          && bought.active.map(\.name) == ["erin@example.com", "测试"] && bought.tombs.map(\.name) == ["主力二号"] && bought.retired.isEmpty,
          "\(ultra.active.map(\.name)) \(bought.active.map(\.name))")
    check("一组有几个账号",
          cm.byPlan.map { Texts.cemeteryGroupCounts($0.stats) } == ["1 个在用 · 1 个已移出或删除", "1 个在用", "1 个在用 · 2 个已封号", "1 个已移出或删除", "2 个在用 · 1 个已封号"])
    let facts = { (g: StateCemetery.Group) in Texts.cemeteryGroupFacts(g.stats).map { "\($0.0) \($0.1)" } }
    check("一组的两行小字：不止一个说是中位数，没有账号被封的没有，说不出来的写 —",
          facts(cm.byPlan[2]) == ["被封前用了（中位数） 13 天", "平均每个花了 $1,962"] && facts(cm.byPlan[0]).isEmpty && facts(cm.bySource[1]) == ["被封前用了 1 天", "平均每个花了 $643"]
          && facts(cm.byPlan[4]) == ["被封前用了 —", "平均每个花了 —"], "\(facts(cm.byPlan[2])) \(facts(cm.bySource[1])) \(facts(cm.byPlan[4]))")
    check("还有几个没标的", Texts.cemeteryUnmarked(.plan, 3) == "还有 3 个账号看不出是什么套餐，标上以后对比才准。" && Texts.cemeteryUnmarked(.source, 3).hasPrefix("还有 3 个账号没标来源，"))
    // 套餐：不在用的都能标，在用的只有官方的账号信息里看不出来的能标；来源都能标
    check("在用的能不能标套餐", cm.active.map(\.planMarkable) == [false, false, false, true, true], "\(cm.active.map(\.planMarkable))")
    check("标记时说的是哪个账号：账号表的键、邮箱，都没有的写封号记录的编号",
          cm.tombs.map(\.who) == cm.tombs.map { $0.key ?? ($0.email.isEmpty ? $0.id : $0.email) } && cm.retired.map(\.who) == ["ivan@example.com", "judy@example.com"])
    check("标记的命令",
          CcaCommand.riskMark("ken@example.com", .plan, "max").arguments == ["risk", "mark", "ken@example.com", "plan", "max"]
          && CcaCommand.riskMark("ken@example.com", .team, "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b").arguments == ["risk", "mark", "ken@example.com", "team", "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"]
          && CcaCommand.riskMark("ken@example.com", .team, "").arguments == ["risk", "mark", "ken@example.com", "team", "default"]
          && CcaCommand.riskMark("工作(bob@example.com)", .source, "bought").arguments == ["risk", "mark", "工作(bob@example.com)", "source", "bought"]
          && CcaCommand.riskMark("0badc0de12345678", .source, "").arguments == ["risk", "mark", "0badc0de12345678", "source", "default"])
}

/// 属于哪个 Team：cca 说不准的才能选，照它给的几个 Team；说有几个没选的只数已封号的
private func placing(_ cm: StateCemetery) {
    let ken = cm.tombs[2], all = cm.tombs + cm.retired
    check("能选属于哪个 Team 的只有 cca 说不准的", all.filter(\.teamMarkable).map(\.name) == ["老主力"] && cm.teams.map(\.name) == ["书房组"] && cm.pickedTeam(ken) == nil && cm.teamless == 1)
    check("cca 自己知道的不算人选的", cm.tombs[0].team == cm.teams[0].id && cm.pickedTeam(cm.tombs[0]) == nil)
    var picked = cm, left = cm, none = cm, out = cm
    picked.tombs[2].team = cm.teams[0].id
    check("选了", picked.pickedTeam(picked.tombs[2])?.name == "书房组" && picked.teamless == 0)
    left.tombs[2].team = "00000000000000000000000000000000"
    check("选的那个 Team 这台设备已经不在里面了：当作没选", left.pickedTeam(left.tombs[2]) == nil && left.teamless == 1)
    none.teams = []
    check("没有同步着的 Team、旧版 cca：不说", none.teamless == 0)
    (out.tombs, out.retired) = ([], cm.tombs)
    check("已移出或删除的不算在那句话里", out.teamless == 0)
    check("说的是只留在这台 Mac 上", Texts.cemeteryTeamless(2) == "有 2 个不知道来自哪个 Team，封号记录和标记只留在这台 Mac 上。选好「属于哪个 Team」，就会同步给那个 Team 的设备。"
          && CemeteryMarkItem.allCases.map(Texts.cemeteryMarkLabel) == ["标记套餐", "标记来源", "属于哪个 Team"])
}

@MainActor
private func marking() async {
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }) else { return }
    let old = (try? JSONSerialization.jsonObject(with: Data(state.utf8)) as? [String: Any]).map { root in
        var root = root, c = root["cemetery"] as? [String: Any] ?? [:]
        for k in ["curve", "by_plan", "by_source"] { c[k] = nil }
        root["cemetery"] = c
        return String(decoding: (try? JSONSerialization.data(withJSONObject: root)) ?? Data(), as: UTF8.self)
    } ?? ""
    func model(_ state: String) async -> (AppModel, ScriptedTransport) {
        let t = ScriptedTransport { request, _ in
            switch request.arguments {
            case ["_gui", "hello"]: return response(0, stdout: hello)
            case ["_gui", "state"]: return response(0, stdout: state)
            case let a where a.starts(with: ["risk", "mark"]): return response(0, [.result(ResultEvent(code: .riskMark, message: "已把「老主力」标记为 Max"))])
            default: return response(0, stdout: SampleDocs.clientUpdates)
            }
        }
        let m = makeModel(t)
        await m.start()
        return (m, t)
    }
    let (m, t) = await model(state)
    m.cemeteryGroupID = "ultra"
    let ultra = m.cemeteryGroup?.id
    m.cemeteryAxis = .source
    check("换一种分法就回到全部账号；没有的一组当作没选", ultra == "ultra" && m.cemeteryGroupID == nil && m.cemeteryGroup == nil)
    m.cemeteryGroupID = "gone"
    check("选着的那一组没有了：看全部账号", m.cemeteryGroup == nil)
    let a = CemeteryMark(who: "ken@example.com", item: .plan), b = CemeteryMark(who: "ken@example.com", item: .source)
    m.markCemetery(a, "max", name: "老主力")
    m.markCemetery(a, "pro", name: "老主力")
    m.markCemetery(b, "own", name: "老主力")
    let pending = m.cemeteryMarking
    _ = await waitUntil { m.cemeteryMarking.isEmpty }
    let asked = t.requests.map(\.arguments).filter { $0.first == "risk" }
    check("标记：正在标的先照选的显示、不再收，别的能接着标；标完重新读状态",
          pending == [a: "max", b: "own"] && asked == [["risk", "mark", "ken@example.com", "plan", "max"], ["risk", "mark", "ken@example.com", "source", "own"]]
          && t.requests.filter { $0.arguments == ["_gui", "state"] }.count >= 3, "\(pending) \(asked)")
    m.shutdown()
    let (n, u) = await model(old)
    n.markCemetery(a, "max", name: "老主力")
    check("旧版 cca 没有分组：照样有这一页，不能标", n.state?.cemetery?.grouped == false && n.state?.cemetery?.stats.totalAccounts == 10 && n.cemeteryMarking.isEmpty
          && !u.requests.contains { $0.arguments.first == "risk" })
    n.shutdown()
}

// MARK: 夜景的排法

/// 看着随机、每次一样的数
private struct Dice {
    var seed: UInt64
    mutating func next(_ lo: Double, _ hi: Double) -> Double {
        seed = seed &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return lo + (hi - lo) * Double(seed >> 33) / Double(1 << 31)
    }
}

private func randomScene(_ d: inout Dice) -> CemeteryScene {
    let day = CemeteryScene.day, dead = Int(d.next(0, 40)), alive = Int(d.next(0, 14)), lost = Int(d.next(0, 9))
    var secs: [Double] = [], spent: [Double] = []
    for _ in 0..<dead {
        secs.append(pow(d.next(0, 1), 2) * 70 * day)
        spent.append(d.next(0, 5000))
    }
    var lanterns: [CemeteryScene.Lantern] = []
    for i in 0..<alive { lanterns.append(.init(id: "a\(i)", name: "a", secs: d.next(0, 90) * day, gone: d.next(0, 1) < 0.3)) }
    // 存活率照先后往下掉
    var left = 100.0, drops: [CemeteryScene.Drop] = []
    for s in secs.sorted() {
        left *= d.next(0.7, 0.98)
        drops.append(.init(secs: s, pct: left))
    }
    let rates = CemeteryScene.marks.map { at in Optional(drops.last { $0.secs <= at }?.pct ?? 100) }
    let stones = secs.enumerated().map { CemeteryScene.Stone(id: "t\($0)", name: "t", secs: $1, spent: spent[$0], span: "1 天") }
        + (0..<lost).map { CemeteryScene.Stone(id: "u\($0)", name: "u", secs: nil, spent: 0, span: "") }
    return CemeteryScene(stones: stones, lanterns: lanterns, drops: drops, rates: rates)
}

private func sceneLayout() {
    var dice = Dice(seed: 20_261_226), bad: Set<String> = [], tried = 0, plain = 0, carved = 0
    for (w, h, mini) in [(700.0, 250.0, false), (1_340, 250, false), (361, 200, false), (320, 200, false), (210, 96, true), (106, 66, true)] {
        for _ in 0..<60 {
            tried += 1
            let scene = randomScene(&dice), moon = mini ? CGRect.zero : CGRect(x: w * 0.82, y: -40, width: 80, height: 90)   // 小图上没有月亮
            let l = CemeteryLayout(scene, size: CGSize(width: w, height: h), mini: mini, avoid: moon)
            // 坡只往下走，不出上下两条线
            var y = 0.0
            for x in stride(from: 0, through: Double(l.axisEnd), by: 3) {
                let g = Double(l.ground(CGFloat(x)))
                if g < y - 0.01 { bad.insert("坡往上走") }
                if g < Double(l.top) - 0.01 || g > Double(l.base) + 0.01 { bad.insert("坡出了线") }
                y = g
            }
            for s in [0, 0.4, 1.9, 2, 6, 13, 29, 30, 44, 59].map({ $0 * CemeteryScene.day }) where s <= l.end {
                if abs((l.secs(at: l.x(s)) ?? -1) - s) > 1 { bad.insert("横轴换过去再换回来不一样") }
            }
            for (i, m) in CemeteryScene.marks.enumerated() where abs(Double(l.x(m) - l.lead - l.zone * CGFloat(i + 1))) > 0.01 { bad.insert("四处的记号不是一样宽") }
            // 每一块都摆了，不出边，同一排不叠在一起，照用了多久的先后
            let known = l.stones.filter { $0.stone.secs != nil }, lost = l.stones.count - known.count
            if known.count != scene.stones.count - scene.unknown.count || lost != (mini ? 0 : min(scene.unknown.count, 6)) { bad.insert("少摆了碑") }
            for row in 0..<3 {
                let line = known.filter { $0.row == row }
                for (a, b) in zip(line, line.dropFirst()) {
                    if b.rect.minX < a.rect.maxX - 0.01 { bad.insert("碑叠在一起") }
                    if (b.stone.secs ?? 0) < (a.stone.secs ?? 0) { bad.insert("碑的先后不对") }
                }
            }
            if l.stones.contains(where: { $0.rect.minX < 0 || $0.rect.maxX > CGFloat(w) || $0.rect.minY < 0 || $0.rect.maxY > CGFloat(h) }) { bad.insert("碑出了边") }
            // 刻着字的，那一行字（头、中间、尾）不会被后画的碑盖住（先画坡后面的，再画坡前面的）
            for (i, s) in l.stones.enumerated() where !mini && s.stone.secs != nil {
                if s.carved { carved += 1 } else { plain += 1 }
                let later = l.stones.enumerated().filter { j, b in b.front == s.front ? j > i : b.front }.map(\.element.rect)
                for u in [0.16, 0.5, 0.84] where s.carved {
                    let at = CGPoint(x: s.rect.minX + s.rect.width * u, y: s.rect.minY + s.rect.height * 0.45)
                    if later.contains(where: { CGRect(x: $0.minX, y: $0.minY + $0.width * 0.2, width: $0.width * 1.1, height: $0.height).contains(at) }) { bad.insert("刻的字被挡住了 \(w)") }
                }
            }
            if l.lanterns.map(\.lantern.secs) != scene.lanterns.map(\.secs).sorted() { bad.insert("少摆了灯") }
            for x in l.lanterns {
                if x.rect.intersects(moon) { bad.insert("灯挡着月亮") }
                if x.rect.minX < -4 || x.rect.maxX > CGFloat(w) + 4 || x.rect.minY < 0 { bad.insert("灯出了边 \(w) \(x.rect)") }
                if x.center.y > x.foot { bad.insert("灯埋在土里 \(w) \(x.rect) \(x.foot)") }
                // 挪到月亮下面去的那几盏顾不上
                let moved = abs(x.center.y - moon.maxY - x.size.height / 2 - 6) < 0.01
                if !moved, l.stones.contains(where: { $0.rect.intersects(x.rect) }) { bad.insert("灯挡着碑 \(w)") }
            }
        }
    }
    check("夜景：随便多少个账号、多宽，坡只往下、碑和灯不叠不出边（\(tried) 种）", bad.isEmpty, bad.sorted().joined(separator: "；"))
    check("夜景：大多数碑刻着字，会被前面的挡住的才不刻", plain > 0 && carved > plain, "刻字的 \(carved) 块，不刻的 \(plain) 块")

    check("挤在一起的整块挪到它们想要的位置的正中间，不出两头",
          CemeteryLayout.spread([10, 12, 50], widths: [10, 10, 10], gap: 2, lo: 0, hi: 100) == [5, 17, 50]
          && CemeteryLayout.spread([98, 99], widths: [10, 10], gap: 2, lo: 0, hi: 100) == [83, 95] && CemeteryLayout.spread([], widths: [], gap: 2, lo: 0, hi: 100).isEmpty)
    let day = CemeteryScene.day
    let old = CemeteryScene(stones: [], lanterns: [], drops: [], rates: [83.3, 83.3, nil, nil])
    check("旧版 cca 只有四处的存活率：每一处掉一级，说到哪儿为止", old.drops == [.init(secs: 2 * day, pct: 83.3)] && old.pct(at: day) == 100 && old.pct(at: 3 * day) == 83.3 && old.known == 7 * day)
    let dead = CemeteryScene(stones: [.init(id: "a", name: "a", secs: 3 * day, spent: 1, span: "3 天")], lanterns: [], drops: [.init(secs: 3 * day, pct: 0)], rates: [100, 0, 0, 0])
    check("都被封了：往后一直是 0", dead.known == .infinity && dead.pct(at: 40 * day) == 0)
    let l = CemeteryLayout(dead, size: CGSize(width: 700, height: 250)), at = l.stones[0].rect
    check("指着碑是碑，指着别处读坡上那一处，坡以外的没有",
          l.focus(at: CGPoint(x: at.midX, y: at.midY), slack: 4) == .stone("a") && l.focus(at: CGPoint(x: l.x(20 * day), y: 20), slack: 4).map { if case .ground(let s) = $0 { return abs(s - 20 * day) < 60 }; return false } == true
          && l.focus(at: CGPoint(x: 2, y: 20), slack: 4) == nil)
    check("用了多久的那一条：填到哪儿", [0, 1, 2, 3, 4].map { CemeteryScene.part(10.5 * day, of: $0, longest: 40 * day) } == [1, 1, 0.5, 0, 0]
          && CemeteryScene.part(60 * day, of: 4, longest: 40 * day) == 1 && CemeteryScene.part(45 * day, of: 4, longest: 40 * day) == 0.5)
}
