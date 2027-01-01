import Foundation

// MARK: - 通用不变量（两种模式都跑）

@discardableResult
func genericHello(_ name: String, _ d: Data) -> HelloDoc? {
    guard let doc = decodeOrFail(HelloDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1, "\(String(describing: doc.version))")
    check("\(name) kind hello", doc.kind == "hello", doc.kind ?? "nil")
    check("\(name) api 在 App 支持的范围", GUIAPI.isSupported(doc.api), "api=\(String(describing: doc.api))")
    check("\(name) cca_version 不为空", !(doc.ccaVersion ?? "").isEmpty)
    check("\(name) home 不为空", !(doc.home ?? "").isEmpty)
    check("\(name) installed 是布尔", isBool(raw["installed"]))
    check("\(name) dev_mode 是布尔", isBool(raw["dev_mode"]))
    check("\(name) tools.claude.enabled 恒为 true", doc.tools[.claude]?.enabled == true)
    let codex = (raw["tools"] as? [String: Any])?["codex"] as? [String: Any]
    check("\(name) tools.codex.enabled 是布尔", isBool(codex?["enabled"]))
    if let agy = (raw["tools"] as? [String: Any])?["agy"] as? [String: Any] {   // 旧版 cca 没有 tools.agy
        check("\(name) tools.agy.enabled 是布尔", isBool(agy["enabled"]))
    }
    if let v = raw["cost"] {   // 有折合金额（PROTOCOL 2.1）；旧版 cca 没有这个字段
        check("\(name) cost 是 1", (v as? NSNumber)?.intValue == 1 && doc.cost == 1, "\(v)")
    }
    if let v = raw["install_cli"] {   // 有辅助安装（cca install-cli）；旧版 cca 没有这个字段
        check("\(name) install_cli 是 1", (v as? NSNumber)?.intValue == 1 && doc.installCLI == 1, "\(v)")
    }
    if let v = raw["edition"] {   // cca 3.8.13 起：公开版还是私有版（PROTOCOL 2.1）；旧版 cca 没有这个字段
        check("\(name) edition 是 public 或 private，和版本号一致（私有版多一段编号）",
              (v as? String) == ((AppVersion(doc.ccaVersion ?? "")?.isPrivate ?? false) ? "private" : "public"), "\(v)")
    }
    if let v = raw["edition_switch"] {
        check("\(name) edition_switch 是 1", (v as? NSNumber)?.intValue == 1 && doc.editionSwitch == 1, "\(v)")
    }
    if let v = raw["risk"] {
        check("\(name) risk 是 1", (v as? NSNumber)?.intValue == 1 && doc.risk == 1, "\(v)")
    }
    if let v = raw["cemetery"] {
        check("\(name) cemetery 是 1", (v as? NSNumber)?.intValue == 1 && doc.cemetery == 1, "\(v)")
    }
    if let v = raw["safeguard"] {
        check("\(name) safeguard 是 1", (v as? NSNumber)?.intValue == 1 && doc.safeguard == 1, "\(v)")
    }
    if let v = raw["usage_sync"] {
        check("\(name) usage_sync 是 1", (v as? NSNumber)?.intValue == 1 && doc.usageSync == 1, "\(v)")
    }
    let gui = raw["gui"] as? [String: Any]
    check("\(name) gui.app 是 ~/Applications/cca.app", (gui?["app"] as? String)?.hasSuffix("/Applications/cca.app") == true,
          "\(String(describing: gui?["app"]))")
    knownEnums(name, auditHello(doc))
    return doc
}

/// usage_weeks（PROTOCOL 2.2）：数字都是 cca 算的，App 只排版；这里核对 cca 给的东西自洽
func usageWeeksInvariants(_ n: String, _ raw: [String: Any], _ uw: UsageWeeks?) {
    guard let uw else {
        check("\(n) 解码", false)
        return
    }
    let rawWeeks = raw["weeks"] as? [[String: Any]]
    check("\(n) weeks 是对象数组，每一周都解码了", rawWeeks?.count == uw.weeks.count,
          "\(rawWeeks?.count ?? -1) vs \(uw.weeks.count)")
    check("\(n) since_epoch 是数字", isNumber(raw["since_epoch"]) && uw.sinceEpoch != nil)
    let ends = (rawWeeks ?? []).compactMap { ($0["end_epoch"] as? NSNumber)?.doubleValue }
    check("\(n) 按时间排好", ends.count == uw.weeks.count && ends == ends.sorted())
    check("\(n) 字段的类型", (rawWeeks ?? []).allSatisfy {
        isNumber($0["used_percent"]) && isNumber($0["resets"]) && isBool($0["current"]) && isBool($0["partial"]) && isNumber($0["last_epoch"])
    })
    check("\(n) 一周不超过 7 天", uw.weeks.allSatisfy { $0.endEpoch - $0.startEpoch <= 7 * 86400 })
    let current = uw.weeks.filter(\.current)
    check("\(n) 还没过完的最多一周，是最后一项", current.count <= 1 && (current.isEmpty || uw.weeks.last?.current == true))
    check("\(n) 还没过完的不算没记全", uw.weeks.allSatisfy { !($0.current && $0.partial) })
    let s = uw.summary
    check("\(n) summary 统计的是 weeks 里过完的那几周", s.weeks == uw.weeks.count - current.count, "\(s.weeks)")
    check("\(n) 用完的、没用到一半的加起来不超过总数", s.maxed + s.underHalf <= s.weeks)
    check("\(n) 有过完的周才有平均", (s.weeks == 0) == (s.averagePercent == nil) && isNumber((raw["summary"] as? [String: Any])?["weeks"]))
}

func usageEntryInvariants(_ n: String, _ ru: [String: Any], _ u: UsageEntry?) {
    guard let u else {
        check("\(n) 解码", false)
        return
    }
    check("\(n) key 不为空", !(u.key ?? "").isEmpty)
    check("\(n) error 和 error_code 同时有或同时没有", (u.error == nil) == (u.errorCode == nil),
          "error=\(String(describing: u.error)) code=\(String(describing: u.errorCode))")
    check("\(n) stale 是布尔", isBool(ru["stale"]))
    if let p = ru["outdated_login_plan"], !isNull(p) {
        check("\(n) outdated_login_plan 不是 null 时是不为空的文字", (p as? String).map { !$0.isEmpty } == true, "\(p)")
    }
    if let f = ru["use_first"], !isNull(f) {
        // 周结算提醒：区间到本周的重置时间为止，还剩至少 20%（规则在 cca：24 小时、20%）
        check("\(n) use_first 解码", u.useFirst != nil, "\(f)")
        if let uf = u.useFirst {
            // 本周的窗口：Claude、Codex 是 seven_day；agy 是各组的本周额度里用得最少的那个（cca 的 agy_week，同一条规则）
            let week = u.pressureWindows(now: uf.fromEpoch).first { $0.slot == .sevenDay }?.window
            check("\(n) use_first 区间到本周的重置时间为止", uf.fromEpoch < uf.untilEpoch && uf.untilEpoch == week?.resetsEpoch,
                  "\(uf) \(String(describing: week?.resetsEpoch))")
            check("\(n) use_first 还剩至少 20%", (20...100).contains(uf.leftPercent), "\(uf.leftPercent)")
        }
    }
    if let by = ru["by"], !isNull(by) {   // Team 里别的设备查到、同步过来的（只有它们有这个字段）
        check("\(n) by 是不空的文字，这时的 source 是 cache", u.by != nil && u.by == by as? String && u.source == .cache, "\(by) \(u.source.rawValue)")
    }
    if u.source == .none {
        check("\(n) source none 没有窗口", u.fiveHour == nil && u.sevenDay == nil)
    }
    if ru["fetched_at"] is String {
        check("\(n) 有 fetched_at 就有数字 fetched_epoch", isNumber(ru["fetched_epoch"]))
    }
    var windows: [(String, [String: Any])] = []
    for (k, v) in ru where k == "five_hour" || k.hasPrefix("seven_day") {
        if let w = v as? [String: Any] { windows.append((k, w)) }
    }
    for (i, m) in ((ru["model_scoped"] as? [Any]) ?? []).enumerated() {
        if let w = m as? [String: Any] { windows.append(("model_scoped[\(i)]", w)) }
    }
    for (k, w) in windows {
        if !isNull(w["resets_at"]) {
            check("\(n) \(k) 有 resets_at 时 resets_epoch 是数字（cca 认不出的时间写法是 null）", isNumber(w["resets_epoch"]) || isNull(w["resets_epoch"]))
        }
        check("\(n) \(k) reset 是布尔", isBool(w["reset"]))
        if let p = (w["utilization"] as? NSNumber)?.doubleValue {
            check("\(n) \(k) utilization 合理", p.isFinite && p >= 0, "\(p)")
        }
    }
}

/// 一个数是不是不小于 0 的数字
private func nonNegative(_ x: Any?) -> Bool {
    guard isNumber(x), let v = (x as? NSNumber)?.doubleValue else { return false }
    return v.isFinite && v >= 0
}

/// 不小于 0 的整数
private func wholeCount(_ x: Any?) -> Bool {
    guard nonNegative(x), let v = (x as? NSNumber)?.doubleValue else { return false }
    return v == v.rounded()
}

/// 金额加起来的误差：cca 每一项各自四舍五入，加起来以后再四舍五入（按分算也够宽）
private func near(_ a: Double, _ b: Double, terms: Int) -> Bool {
    abs(a - b) <= 0.01 * Double(max(terms, 1)) + 0.001
}

/// 按模型的各项按 id（模型名；没按模型记下的那一项）加起来：列出的周期的金额、请求数、没有公开价格的请求数，30 天的同样三项
private func modelTotals(_ lists: [[CostModelRow]]) -> [String: [Double]] {
    var out: [String: [Double]] = [:]
    let tk = { (t: CostTokens?) -> [Double] in [t?.input ?? 0, t?.output ?? 0, t?.cacheRead ?? 0, t?.cacheWrite ?? 0].map { Double($0) } }
    for rows in lists {
        for r in rows {
            let v = [r.weeks.usd, Double(r.weeks.requests), Double(r.weeks.unpricedRequests),
                     r.days.usd, Double(r.days.requests), Double(r.days.unpricedRequests)] + tk(r.weeks.tokens) + tk(r.days.tokens)
            out[r.id] = zip(out[r.id] ?? Array(repeating: 0, count: v.count), v).map { $0 + $1 }
        }
    }
    return out
}

/// rows 是不是 parts 按模型加起来的（金额差在四舍五入以内，请求数、token 一样）
private func sameModels(_ rows: [CostModelRow], _ parts: [[CostModelRow]]) -> Bool {
    let a = modelTotals([rows]), b = modelTotals(parts), zero = Array(repeating: 0.0, count: 14)
    return Set(a.keys).union(b.keys).allSatisfy { k in
        let x = a[k] ?? zero, y = b[k] ?? zero
        return near(x[0], y[0], terms: parts.count + 1) && near(x[3], y[3], terms: parts.count + 1)
            && x[1] == y[1] && x[2] == y[2] && x[4] == y[4] && x[5] == y[5] && Array(x[6...]) == Array(y[6...])
    }
}

/// 缓存命中率（PROTOCOL 2.2，3.7.6 起；旧版 cca 没有）：没有、null，或者 0～1 的数
private func hitValue(_ x: Any?) -> Bool {
    guard let x, !(x is NSNull) else { return true }
    guard isNumber(x), let v = (x as? NSNumber)?.doubleValue else { return false }
    return v >= 0 && v <= 1
}

/// 照 token 算的缓存命中率：读缓存的 ÷（没读缓存的输入 + 读缓存 + 写缓存）；1 只给全读缓存的，别的最多 0.9999；没有输入是 nil
private func expectedHit(_ list: [CostTokens]) -> Double? {
    let read = list.map(\.cacheRead).reduce(0, +), all = list.map { $0.input + $0.cacheRead + $0.cacheWrite }.reduce(0, +)
    guard all > 0 else { return nil }
    return read >= all ? 1 : min(Double(read) / Double(all), 0.9999)
}

/// cca 给的缓存命中率（四位小数）和照 token 算的一样
private func sameHit(_ hit: Double?, _ list: [CostTokens]) -> Bool {
    guard let e = expectedHit(list) else { return hit == nil }
    guard let hit else { return false }
    return e == 1 ? hit == 1 : abs(hit - e) <= 0.00006
}

/// 几部分加起来算的缓存命中率（按输入加权的平均）在各部分的之间；各部分都没有时它也没有
private func hitBetween(_ hit: Double?, _ parts: [Double?]) -> Bool {
    let p = parts.compactMap { $0 }
    guard let lo = p.min(), let hi = p.max() else { return hit == nil }
    guard let hit else { return false }
    return hit >= lo - 0.00011 && hit <= hi + 0.00011
}

/// 按模型分开的（PROTOCOL 2.2 的 `models[]`，3.6.8 起）：每一项的样子、排法；各项加起来是 s 的金额（withRequests：还有请求数）。
/// 每一段都带 tokens（账号的、设备的、合计的；3.9.1 及以前的 cca 只有账号的带）
private func modelInvariants(_ n: String, _ raw: Any?, _ rows: [CostModelRow]?, summary s: CostSummary, withRequests: Bool) {
    guard let list = raw as? [[String: Any]], let rows else {
        check("\(n) 是对象数组", false)
        return
    }
    check("\(n) 每一项都解码了，model 是字符串或 null", list.count == rows.count && list.allSatisfy { $0["model"] is String || $0["model"] is NSNull },
          "\(list.count) vs \(rows.count)")
    let named = rows.filter { $0.model != nil }
    check("\(n) 模型名不重复，没按模型记下的最多一项、在最后", Set(named.map(\.id)).count == named.count && rows.dropLast().allSatisfy { $0.model != nil })
    let ranges = list.flatMap { r in ["weeks", "days"].map { r[$0] as? [String: Any] } }
    check("\(n) weeks、days 的金额、请求数不小于 0", ranges.allSatisfy { r in
        guard let r else { return false }
        return nonNegative(r["usd"]) && wholeCount(r["requests"]) && wholeCount(r["unpriced_requests"])
    })
    check("\(n) tokens 是四个不小于 0 的整数", ranges.allSatisfy { r in
        guard let o = r?["tokens"] as? [String: Any] else { return false }
        return ["input", "output", "cache_read", "cache_write"].allSatisfy { wholeCount(o[$0]) }
    })
    check("\(n) cache_hit（3.7.6 起）没有、null 或者 0～1", ranges.allSatisfy { hitValue($0?["cache_hit"]) })
    check("\(n) cache_hit 是这一段的 token 算的", zip(list, rows).allSatisfy { r, row in
        [("weeks", row.weeks), ("days", row.days)].allSatisfy { k, x in
            guard (r[k] as? [String: Any])?["cache_hit"] != nil, let t = x.tokens else { return true }
            return sameHit(x.cacheHit, [t])
        }
    })
    check("\(n) priced_as（3.6.14 起）没有，或者是模型名（只在有名字的模型上）", list.allSatisfy { r in
        guard let p = r["priced_as"] else { return true }
        return (p as? String).map { !$0.isEmpty } == true && r["model"] is String
    })
    check("\(n) 没有公开价格的请求不多于请求数", rows.allSatisfy {
        $0.weeks.unpricedRequests <= $0.weeks.requests && $0.days.unpricedRequests <= $0.days.requests
    })
    // 只有 token 的那一行（没有标价的模型只补上了 token：金额、请求数都是 0）也列，App 照没有用量不显示（CostChart.modelRows）
    check("\(n) 两段里都没有请求、没有金额、没有 token 的不列", rows.allSatisfy { r in
        [r.weeks, r.days].contains { !$0.isEmpty || ($0.tokens?.total ?? 0) > 0 }
    })
    check("\(n) 按列出的周期的金额从多到少", zip(named, named.dropFirst()).allSatisfy { $0.weeks.usd >= $1.weeks.usd })
    check("\(n) 各项加起来是列出的周期、30 天的金额", near(rows.map(\.weeks.usd).reduce(0, +), s.weeksUSD, terms: rows.count + 1)
          && near(rows.map(\.days.usd).reduce(0, +), s.daysUSD, terms: rows.count + 1),
          "\(rows.map(\.weeks.usd).reduce(0, +)) vs \(s.weeksUSD), \(rows.map(\.days.usd).reduce(0, +)) vs \(s.daysUSD)")
    if withRequests {
        check("\(n) 各项的请求数加起来是 summary 的", rows.map(\.weeks.requests).reduce(0, +) == s.requests
              && rows.map(\.weeks.unpricedRequests).reduce(0, +) == s.unpricedRequests,
              "\(rows.map(\.weeks.requests).reduce(0, +)) vs \(s.requests)")
    }
}

/// 周期、天（PROTOCOL 2.2 的 cost.weeks / days、cost_total.days）：首尾相接
private func contiguous(_ list: [CostPeriod]) -> Bool {
    zip(list, list.dropFirst()).allSatisfy { $0.endEpoch == $1.startEpoch }
}

/// 最近 30 个本地日历日：30 项、首尾相接、一天 23 到 25 小时（夏令时）、最后一项是今天（只有它是 current）、日期按顺序
private func thirtyDays(_ n: String, _ days: [CostPeriod], _ raw: [[String: Any]]?, now: Double?) {
    check("\(n) days 是对象数组，每一天都解码了", raw?.count == days.count, "\(raw?.count ?? -1) vs \(days.count)")
    check("\(n) days 是最近 30 天", days.count == 30, "\(days.count)")
    check("\(n) days 首尾相接", contiguous(days))
    check("\(n) 一天 23 到 25 小时", days.allSatisfy { (82800...90000).contains($0.endEpoch - $0.startEpoch) })
    check("\(n) 最后一天是今天，只有它是 current", days.last?.current == true && days.filter(\.current).count == 1)
    if let now, let today = days.last {
        check("\(n) 今天包含 generated_at", today.startEpoch <= now && now < today.endEpoch, "\(today.startEpoch)…\(today.endEpoch) vs \(now)")
    }
    let dates = days.compactMap(\.date)
    check("\(n) 每一天都有 YYYY-MM-DD 的 date，按顺序、不重复", dates.count == days.count
          && dates.allSatisfy { Texts.costDateParts($0) != nil } && zip(dates, dates.dropFirst()).allSatisfy { $0 < $1 })
    check("\(n) days 的 current、usd 的类型", (raw ?? []).allSatisfy { isBool($0["current"]) && nonNegative($0["usd"]) })
}

/// 折合金额（PROTOCOL 2.2 的账号 `cost`）：数字都是 cca 算的，App 只排版；这里核对 cca 给的东西自洽（只查 PROTOCOL 写明的）
func costInvariants(_ n: String, _ raw: [String: Any], _ c: AccountCost?, now: Double?) {
    guard let c else {
        check("\(n) 解码", false)
        return
    }
    check("\(n) currency 是 USD", raw["currency"] as? String == "USD", "\(String(describing: raw["currency"]))")
    check("\(n) prices_date 是 YYYY-MM-DD", (raw["prices_date"] as? String).flatMap { Texts.costDateParts($0) } != nil,
          "\(String(describing: raw["prices_date"]))")
    check("\(n) since_epoch 是数字或 null", isNumber(raw["since_epoch"]) || isNull(raw["since_epoch"]))
    let rawWeeks = raw["weeks"] as? [[String: Any]], rawDays = raw["days"] as? [[String: Any]]
    let w = c.weeks, d = c.days
    // 周期
    check("\(n) weeks 是对象数组，每一项都解码了", rawWeeks?.count == w.count, "\(rawWeeks?.count ?? -1) vs \(w.count)")
    let ends = (rawWeeks ?? []).compactMap { ($0["end_epoch"] as? NSNumber)?.doubleValue }
    check("\(n) weeks 按时间排好、首尾相接", ends.count == w.count && ends == ends.sorted() && contiguous(w))
    check("\(n) weeks 最多 13 项", w.count <= 13, "\(w.count)")
    if let now {
        check("\(n) weeks 只列结束在最近 12 周里的", w.allSatisfy { $0.endEpoch >= now - 12 * 7 * 86400 - 3601 })
    }
    check("\(n) 不到一天的零头并进了相邻的那一项", w.count < 2 || w.allSatisfy { $0.endEpoch - $0.startEpoch >= 86400 })
    let current = w.filter(\.current)
    check("\(n) 还没过完的最多一项，是最后一项", current.count <= 1 && (current.isEmpty || w.last?.current == true))
    if let now {
        check("\(n) 还没过完的还没结束，别的都结束了", w.allSatisfy { $0.current ? $0.endEpoch > now : $0.endEpoch <= now })
    }
    check("\(n) weeks 的 basis 是字符串", (rawWeeks ?? []).allSatisfy { $0["basis"] is String })
    thirtyDays(n, d, rawDays, now: now)
    let rawPeriods = (rawWeeks ?? []) + (rawDays ?? [])
    check("\(n) 金额、请求数不小于 0", rawPeriods.allSatisfy {
        nonNegative($0["usd"]) && wholeCount($0["requests"]) && wholeCount($0["unpriced_requests"]) && isBool($0["current"]) && isBool($0["partial"])
    })
    check("\(n) 没有公开价格的请求不多于请求数", (w + d).allSatisfy { $0.unpricedRequests <= $0.requests })
    check("\(n) tokens 是四个不小于 0 的整数", rawPeriods.allSatisfy { p in
        guard let t = p["tokens"] else { return true }
        guard let o = t as? [String: Any] else { return false }
        return ["input", "output", "cache_read", "cache_write"].allSatisfy { wholeCount(o[$0]) }
    })
    // partial：since_epoch 落在这一项里面或者后面（正好是开始的那一刻两种都可以）
    if let since = c.sinceEpoch {
        check("\(n) partial 和 since_epoch 一致", (w + d).allSatisfy { p in
            since > p.startEpoch ? p.partial : since < p.startEpoch ? !p.partial : true
        }, "since=\(since)")
    }
    // 统计
    let s = c.summary, rs = raw["summary"] as? [String: Any] ?? [:]
    check("\(n) summary 的字段类型", ["weeks_usd", "current_usd", "days_usd", "today_usd"].allSatisfy { nonNegative(rs[$0]) }
          && ["average_weeks", "average_days", "requests", "unpriced_requests"].allSatisfy { wholeCount(rs[$0]) }
          && (nonNegative(rs["average_usd"]) || isNull(rs["average_usd"])) && (nonNegative(rs["average_day_usd"]) || isNull(rs["average_day_usd"])))
    check("\(n) weeks_usd 是列出的周期加起来", near(s.weeksUSD, w.map(\.usd).reduce(0, +), terms: w.count), "\(s.weeksUSD)")
    check("\(n) current_usd 是当前那一项", near(s.currentUSD, current.first?.usd ?? 0, terms: 1), "\(s.currentUSD)")
    check("\(n) days_usd 是 30 天加起来", near(s.daysUSD, d.map(\.usd).reduce(0, +), terms: d.count), "\(s.daysUSD)")
    check("\(n) today_usd 是今天", near(s.todayUSD, d.last(where: \.current)?.usd ?? 0, terms: 1), "\(s.todayUSD)")
    check("\(n) requests、unpriced_requests 是列出的周期加起来", s.requests == w.map(\.requests).reduce(0, +)
          && s.unpricedRequests == w.map(\.unpricedRequests).reduce(0, +))
    // 平均：过完的、不是 partial、至少 6 天的周期（夏令时差一小时的两种都可以）
    func eligible(_ minLength: Double) -> [Int] {
        w.indices.filter { !w[$0].current && !w[$0].partial && w[$0].endEpoch - w[$0].startEpoch >= minLength }
    }
    let strict = eligible(6 * 86400 + 3601), loose = eligible(6 * 86400 - 3601)
    check("\(n) average_weeks 是过完的、不是 partial、至少 6 天的几项", strict.count <= s.averageWeeks && s.averageWeeks <= loose.count,
          "\(s.averageWeeks) vs \(strict.count)…\(loose.count)")
    check("\(n) 一项都没有时 average_usd 为 null", (s.averageUSD == nil) == (s.averageWeeks == 0))
    if strict == loose, !strict.isEmpty, let avg = s.averageUSD {
        check("\(n) average_usd 是这几项的平均", near(avg, strict.map { w[$0].usd }.reduce(0, +) / Double(strict.count), terms: strict.count),
              "\(avg)")
    }
    // 按天的平均：过完的、不是 partial 的那几天（今天不算）
    let goodDays = d.indices.filter { !d[$0].current && !d[$0].partial }
    check("\(n) average_days 是过完的、不是 partial 的几天", s.averageDays == goodDays.count, "\(s.averageDays) vs \(goodDays.count)")
    check("\(n) 一天都没有时 average_day_usd 为 null", (s.averageDayUSD == nil) == goodDays.isEmpty)
    if let avg = s.averageDayUSD, !goodDays.isEmpty {
        check("\(n) average_day_usd 是这几天的平均", near(avg, goodDays.map { d[$0].usd }.reduce(0, +) / Double(goodDays.count), terms: goodDays.count),
              "\(avg)")
    }
    // 缓存命中率（3.7.6 起；旧版 cca 没有）：列出的周期、30 天的 token 加起来算的
    let rawSummary = raw["summary"] as? [String: Any] ?? [:]
    check("\(n) weeks_cache_hit、days_cache_hit 没有、null 或者 0～1", hitValue(rawSummary["weeks_cache_hit"]) && hitValue(rawSummary["days_cache_hit"]))
    if rawSummary["weeks_cache_hit"] != nil, w.allSatisfy({ $0.tokens != nil }) {
        check("\(n) weeks_cache_hit 是列出的周期的 token 算的", sameHit(s.weeksCacheHit, w.compactMap(\.tokens)), "\(String(describing: s.weeksCacheHit))")
    }
    if rawSummary["days_cache_hit"] != nil, d.allSatisfy({ $0.tokens != nil }) {
        check("\(n) days_cache_hit 是 30 天的 token 算的", sameHit(s.daysCacheHit, d.compactMap(\.tokens)), "\(String(describing: s.daysCacheHit))")
    }
    // 设备
    let rawDevices = raw["devices"] as? [[String: Any]]
    check("\(n) devices 是对象数组，每一台都解码了", rawDevices?.count == c.devices.count, "\(rawDevices?.count ?? -1) vs \(c.devices.count)")
    let ids = c.devices.map(\.id)
    check("\(n) 设备的 id、名字不为空，id 不重复", ids.allSatisfy { !$0.isEmpty } && Set(ids).count == ids.count
          && (rawDevices ?? []).allSatisfy { !(($0["name"] as? String) ?? "").isEmpty })
    check("\(n) 这台设备最多一台，排在最前", c.devices.dropFirst().allSatisfy { !$0.isMe })
    check("\(n) id 是 local 的只能是这台设备", c.devices.allSatisfy { $0.id != "local" || $0.isMe })
    let others = c.devices.filter { !$0.isMe }
    check("\(n) 别的设备按 30 天的金额从多到少", zip(others, others.dropFirst()).allSatisfy { $0.summary.daysUSD + 0.005 >= $1.summary.daysUSD })
    for (j, rd) in (rawDevices ?? []).enumerated() {
        let dn = "\(n) 设备[\(j)]"
        check("\(dn) me、revoked、stale 是布尔，synced_epoch 是数字或 null", isBool(rd["me"]) && isBool(rd["revoked"]) && isBool(rd["stale"])
              && (isNumber(rd["synced_epoch"]) || isNull(rd["synced_epoch"])))
        let rw = rd["weeks_usd"] as? [Any], rdy = rd["days_usd"] as? [Any]
        check("\(dn) weeks_usd、days_usd 和 weeks、days 一一对应", rw?.count == rawWeeks?.count && rdy?.count == rawDays?.count,
              "\(rw?.count ?? -1)/\(rawWeeks?.count ?? -1) \(rdy?.count ?? -1)/\(rawDays?.count ?? -1)")
        check("\(dn) 金额不小于 0", ((rw ?? []) + (rdy ?? [])).allSatisfy { nonNegative($0) })
        let ds = rd["summary"] as? [String: Any] ?? [:]
        check("\(dn) summary 的字段类型", ["weeks_usd", "current_usd", "days_usd", "today_usd"].allSatisfy { nonNegative(ds[$0]) }
              && ["average_weeks", "average_days"].allSatisfy { wholeCount(ds[$0]) }
              && (nonNegative(ds["average_usd"]) || isNull(ds["average_usd"])) && (nonNegative(ds["average_day_usd"]) || isNull(ds["average_day_usd"]))
              && hitValue(ds["weeks_cache_hit"]) && hitValue(ds["days_cache_hit"]))
    }
    check("\(n) 每一项是各台设备加起来", w.indices.allSatisfy { i in
        near(c.devices.map { $0.weeksUSD[i] }.reduce(0, +), w[i].usd, terms: c.devices.count + 1)
    } && d.indices.allSatisfy { i in near(c.devices.map { $0.daysUSD[i] }.reduce(0, +), d[i].usd, terms: c.devices.count + 1) })
    check("\(n) 缓存命中率在各台设备的之间（整个账号的 token 是各台加起来的），都没有时没有",
          hitBetween(s.weeksCacheHit, c.devices.map(\.summary.weeksCacheHit)) && hitBetween(s.daysCacheHit, c.devices.map(\.summary.daysCacheHit)),
          "\(String(describing: s.weeksCacheHit)) \(String(describing: s.daysCacheHit))")
    let currentIndex = w.lastIndex(where: \.current), todayIndex = d.lastIndex(where: \.current)
    for dv in c.devices {
        let ds = dv.summary, dn = "\(n) \(dv.name)"
        check("\(dn) 的 summary 和它的数组一致", near(ds.weeksUSD, dv.weeksUSD.reduce(0, +), terms: w.count)
              && near(ds.daysUSD, dv.daysUSD.reduce(0, +), terms: d.count)
              && near(ds.currentUSD, currentIndex.map { dv.weeksUSD[$0] } ?? 0, terms: 1)
              && near(ds.todayUSD, todayIndex.map { dv.daysUSD[$0] } ?? 0, terms: 1), "\(ds)")
        check("\(dn) 有没有平均和整个账号一样（算的是同样几项、几天）", (ds.averageUSD == nil) == (s.averageUSD == nil)
              && (ds.averageDayUSD == nil) == (s.averageDayUSD == nil) && ds.averageWeeks == s.averageWeeks && ds.averageDays == s.averageDays)
        if strict == loose, !strict.isEmpty, let avg = ds.averageUSD {
            check("\(dn) 的平均是同样几项的平均", near(avg, strict.map { dv.weeksUSD[$0] }.reduce(0, +) / Double(strict.count), terms: strict.count),
                  "\(avg)")
        }
        if let avg = ds.averageDayUSD, !goodDays.isEmpty {
            check("\(dn) 的平均每天是同样几天的平均", near(avg, goodDays.map { dv.daysUSD[$0] }.reduce(0, +) / Double(goodDays.count), terms: goodDays.count),
                  "\(avg)")
        }
    }
    let devAvg = c.devices.compactMap(\.summary.averageUSD), devDay = c.devices.compactMap(\.summary.averageDayUSD)
    check("\(n) 各台设备的平均加起来是整个账号的", (s.averageUSD.map { near($0, devAvg.reduce(0, +), terms: devAvg.count + 1) } ?? devAvg.isEmpty)
          && (s.averageDayUSD.map { near($0, devDay.reduce(0, +), terms: devDay.count + 1) } ?? devDay.isEmpty))
    // 按模型（3.6.8 起；旧版 cca 没有）：每台设备都有自己的，加起来是账号的（金额、请求数、token）
    if raw["models"] != nil {
        modelInvariants(n + " models", raw["models"], c.models, summary: s, withRequests: true)
        check("\(n) 有 models 时每台设备都有", (rawDevices ?? []).allSatisfy { $0["models"] != nil } && c.devices.allSatisfy { $0.models != nil })
        var parts: [[CostModelRow]] = []
        for (j, rd) in (rawDevices ?? []).enumerated() where j < c.devices.count && rd["models"] != nil {
            let dv = c.devices[j]
            modelInvariants("\(n) \(dv.name) models", rd["models"], dv.models, summary: dv.summary, withRequests: false)
            parts.append(dv.models ?? [])
        }
        check("\(n) models 是各台设备的加起来", sameModels(c.models ?? [], parts))
    }
    // 没有公开价格的模型、同步
    check("\(n) unpriced_models 是字符串数组", (raw["unpriced_models"] as? [Any])?.allSatisfy { $0 is String } == true)
    check("\(n) 有没有公开价格的请求就列出模型", s.unpricedRequests == 0 || !c.unpricedModels.isEmpty)
    guard let sync = raw["sync"] as? [String: Any] else {
        check("\(n) 有 sync", false)
        return
    }
    check("\(n) sync 的字段类型", sync["state"] is String && (sync["message"] is String || isNull(sync["message"]))
          && (isNumber(sync["checked_epoch"]) || isNull(sync["checked_epoch"])))
    let missing = sync["missing"] as? [[String: Any]]
    check("\(n) sync.missing 是对象数组，都有名字", missing != nil && (missing ?? []).allSatisfy {
        !(($0["name"] as? String) ?? "").isEmpty && (isNumber($0["used_epoch"]) || isNull($0["used_epoch"]))
    } && missing?.count == c.sync?.missing.count)
    if c.sync?.state == .ok { check("\(n) 同步过（ok）就有 checked_epoch", c.sync?.checkedEpoch != nil) }
    if c.sync?.state == .error { check("\(n) 没同步成（error）就有原因", c.sync?.message != nil) }
}

/// costTotalInvariants 里一份的一项：工具（认不出是哪个账号的那一份不分工具，是 nil）、几项统计、30 天
private typealias CostTotalRow = (tool: ToolID?, s: CostSummary, days: [CostPeriod])

/// `cost_total`（PROTOCOL 2.2）：所有账号加起来（按 start_epoch 对上每一天），by_tool 只列启用了的工具，加起来是总数。3.9.8 起还加上
/// 不在账号表里的账号（`removed`：算进它那个工具和用过它们的那几台设备）、认不出是哪个账号的（`unattributed.counted` 时的 `unattributed.cost`：
/// 不分工具，by_tool 里没有它，by_tool 加上它才是总数）
func costTotalInvariants(_ n: String, _ raw: [String: Any], _ doc: StateDoc, now: Double?) {
    guard let t = doc.costTotal else {
        check("\(n) 解码", false)
        return
    }
    check("\(n) currency 是 USD", raw["currency"] as? String == "USD", "\(String(describing: raw["currency"]))")
    check("\(n) prices_date 是 YYYY-MM-DD", (raw["prices_date"] as? String).flatMap { Texts.costDateParts($0) } != nil)
    let accounts = doc.tools.flatMap(\.accounts)
    let enabled = Set(doc.tools.filter(\.enabled).map(\.id.rawValue))
    /// 一份（顶层：所有设备；me：这台设备）：rows 是各账号的那一份（工具、统计、30 天；3.9.8 起还有不在账号表里的、认不出账号的），
    /// 加起来应该是 part
    func part(_ label: String, _ raw: [String: Any], _ p: CostTotalPart, _ rows: [CostTotalRow]) {
        check("\(label) 金额的类型", ["current_usd", "weeks_usd", "days_usd", "today_usd"].allSatisfy { nonNegative(raw[$0]) }
              && (nonNegative(raw["average_usd"]) || isNull(raw["average_usd"])) && (nonNegative(raw["average_day_usd"]) || isNull(raw["average_day_usd"])))
        thirtyDays(label, p.days, raw["days"] as? [[String: Any]], now: now)
        check("\(label) 缓存命中率（3.7.6 起）没有、null 或者 0～1", hitValue(raw["weeks_cache_hit"]) && hitValue(raw["days_cache_hit"])
              && ((raw["by_tool"] as? [String: Any]) ?? [:]).values.allSatisfy { x in
                  let o = x as? [String: Any] ?? [:]
                  return hitValue(o["weeks_cache_hit"]) && hitValue(o["days_cache_hit"])
              })
        func sums(_ list: [CostSummary], _ s: CostSummary, _ label: String) {
            check("\(label) current、weeks、days、today 是各账号加起来",
                  near(s.currentUSD, list.map(\.currentUSD).reduce(0, +), terms: list.count)
                  && near(s.weeksUSD, list.map(\.weeksUSD).reduce(0, +), terms: list.count)
                  && near(s.daysUSD, list.map(\.daysUSD).reduce(0, +), terms: list.count)
                  && near(s.todayUSD, list.map(\.todayUSD).reduce(0, +), terms: list.count), "\(s)")
            let avgs = list.compactMap(\.averageUSD), days = list.compactMap(\.averageDayUSD)
            check("\(label) average_usd、average_day_usd 是有平均值的账号的平均加起来，一个都没有为 null",
                  (s.averageUSD == nil) == avgs.isEmpty && (s.averageUSD.map { near($0, avgs.reduce(0, +), terms: avgs.count) } ?? true)
                  && (s.averageDayUSD == nil) == days.isEmpty && (s.averageDayUSD.map { near($0, days.reduce(0, +), terms: days.count) } ?? true),
                  "\(String(describing: s.averageUSD)) \(String(describing: s.averageDayUSD))")
            check("\(label) 缓存命中率在各账号的之间（token 加起来算的），都没有时没有", hitBetween(s.weeksCacheHit, list.map(\.weeksCacheHit))
                  && hitBetween(s.daysCacheHit, list.map(\.daysCacheHit)), "\(String(describing: s.weeksCacheHit)) \(String(describing: s.daysCacheHit))")
        }
        sums(rows.map(\.s), p.summary, label)
        check("\(label) 每一天是各账号那一天加起来", p.days.allSatisfy { day in
            let parts = rows.compactMap { r in r.days.first { $0.startEpoch == day.startEpoch }?.usd }
            return near(day.usd, parts.reduce(0, +), terms: parts.count)
        })
        let rawByTool = raw["by_tool"] as? [String: Any]
        check("\(label) by_tool 是对象，只列启用了的工具", rawByTool != nil && Set(rawByTool?.keys.map { $0 } ?? []).isSubset(of: enabled),
              (rawByTool?.keys.sorted() ?? []).joined(separator: ","))
        for (tool, s) in p.byTool {
            sums(rows.filter { $0.tool == tool }.map(\.s), s, "\(label) by_tool.\(tool.rawValue)")
        }
        if !p.byTool.isEmpty {
            let parts = Array(p.byTool.values) + rows.filter { $0.tool == nil }.map(\.s)
            check("\(label) by_tool（和认不出账号的）加起来是总数", near(p.summary.currentUSD, parts.map(\.currentUSD).reduce(0, +), terms: parts.count)
                  && near(p.summary.weeksUSD, parts.map(\.weeksUSD).reduce(0, +), terms: parts.count)
                  && near(p.summary.daysUSD, parts.map(\.daysUSD).reduce(0, +), terms: parts.count)
                  && near(p.summary.todayUSD, parts.map(\.todayUSD).reduce(0, +), terms: parts.count))
        }
    }
    /// 按模型（3.6.8 起；旧版 cca 没有）：各项加起来是这一份的金额，是 parts（各账号的那一份）按模型加起来的
    func models(_ label: String, _ raw: [String: Any], _ p: CostTotalPart, _ parts: [[CostModelRow]]) {
        guard raw["models"] != nil else { return }
        modelInvariants(label + " models", raw["models"], p.models, summary: p.summary, withRequests: false)
        check("\(label) models 是各账号按模型加起来", sameModels(p.models ?? [], parts))
    }
    // 3.9.8 起：不在账号表里的账号（removed：这台设备的；3.9.11 起还有以前经 Team 同步过的那几个在别的设备上的）、算进了合计的
    // 认不出账号的（counted；以前的 cca 没算进）
    let removed = t.removed
    let orphan = t.unattributed?.counted == true ? t.unattributed?.cost : nil
    if let rr = raw["removed"] {
        check("\(n) removed 是数组、每一项都解码了", (rr as? [Any])?.count == removed.count, "\((rr as? [Any])?.count ?? -1) vs \(removed.count)")
    }
    check("\(n) removed：一个工具一项、是启用了的工具，有设备、设备不重复、这台设备（有的话）在最前，邮箱排好序、不重复、不比账号多",
          Set(removed.map(\.tool)).count == removed.count && removed.allSatisfy { r in
              enabled.contains(r.tool.rawValue) && !r.cost.devices.isEmpty && Set(r.cost.devices.map(\.id)).count == r.cost.devices.count
                  && !r.cost.devices.dropFirst().contains(where: \.isMe)
                  && r.emails == r.emails.sorted() && Set(r.emails).count == r.emails.count && r.accounts >= max(r.emails.count, 1)
          }, removed.map(\.tool.rawValue).joined(separator: ","))
    var whole: [CostTotalRow] = []
    for a in accounts { if let c = a.cost { whole.append((a.tool, c.summary, c.days)) } }
    for r in removed { whole.append((r.tool, r.cost.summary, r.cost.days)) }
    if let o = orphan { whole.append((nil, o.summary, o.days)) }
    part(n, raw, t.all, whole)
    models(n, raw, t.all, accounts.compactMap { $0.cost?.models } + removed.compactMap(\.cost.models) + ((orphan?.models).map { [$0] } ?? []))
    // me：各账号里这台设备的那一份加起来（这台设备没有记录的账号不算）；按工具分开的工具和顶层一样
    guard let rawMe = raw["me"] as? [String: Any], let me = t.me else {
        check("\(n) 有 me", false)
        return
    }
    /// 一个账号里一台设备的 30 天（日期是账号的，金额是那台设备的 days_usd）
    func deviceDays(_ c: AccountCost, _ d: CostDevice) -> [CostPeriod] {
        c.days.enumerated().map { i, p in
            CostPeriod(startEpoch: p.startEpoch, endEpoch: p.endEpoch, date: p.date, current: p.current, usd: i < d.daysUSD.count ? d.daysUSD[i] : 0)
        }
    }
    var mine: [CostTotalRow] = []
    for a in accounts { if let c = a.cost, let d = c.me { mine.append((a.tool, d.summary, deviceDays(c, d))) } }
    for r in removed { if let d = r.cost.me { mine.append((r.tool, d.summary, deviceDays(r.cost, d))) } }
    if let o = orphan, let d = o.me { mine.append((nil, d.summary, deviceDays(o, d))) }
    part(n + " me", rawMe, me, mine)
    models(n + " me", rawMe, me, accounts.compactMap { $0.cost?.me?.models } + removed.compactMap { $0.cost.me?.models }
           + ((orphan?.me?.models).map { [$0] } ?? []))
    check("\(n) me 和顶层的工具一样、天一样", Set(me.byTool.keys) == Set(t.all.byTool.keys) && me.days.map(\.startEpoch) == t.all.days.map(\.startEpoch))
    check("\(n) 这台设备的不比所有设备的多", me.summary.weeksUSD <= t.all.summary.weeksUSD + 0.01 && me.summary.daysUSD <= t.all.summary.daysUSD + 0.01
          && zip(me.days, t.all.days).allSatisfy { $0.usd <= $1.usd + 0.01 })
    // devices：按设备分开加起来（旧版 cca 没有，是空的）。这台设备在第一项、和 me 一样；别的设备按 id 归到一起（只算账号里 used 的那一份，
    // 3.9.8 起还有它认不出账号的那一份），按 30 天的金额从多到少；用过账号的设备都在里面，各台加起来是顶层的
    if raw["devices"] != nil {
        let rawDevices = raw["devices"] as? [[String: Any]]
        check("\(n) devices 是对象数组，每一台都解码了", rawDevices?.count == t.devices.count, "\(rawDevices?.count ?? -1) vs \(t.devices.count)")
        check("\(n) devices 的 id 不重复，这台设备在第一项、只有它是 me", Set(t.devices.map(\.id)).count == t.devices.count
              && t.devices.first?.isMe == true && t.devices.filter(\.isMe).count == 1, t.devices.map(\.name).joined(separator: ","))
        if let first = t.devices.first {
            let mine = accounts.compactMap { $0.cost?.me }
            check("\(n) devices 的这台设备：和 me 一样，id 和账号里的一样", first.part == me
                  && mine.allSatisfy { $0.id == first.id } && !first.revoked && !first.stale, first.id)
        }
        let others = Array(t.devices.dropFirst())
        check("\(n) 别的设备按 30 天的金额从多到少", zip(others, others.dropFirst()).allSatisfy { $0.part.summary.daysUSD >= $1.part.summary.daysUSD - 0.001 })
        for (i, d) in t.devices.enumerated() where !d.isMe {
            // 3.9.11 起：不在账号表里的账号（removed）在这台设备上的那一份也算在里面
            let shares = accounts.compactMap { a in a.cost.flatMap { c in c.device(d.id).flatMap { x in x.used ? (a.tool, c, x) : nil } } }
                + removed.compactMap { r in r.cost.device(d.id).map { x in (r.tool, r.cost, x) } }
            // 3.9.8 起：它认不出账号的那一份也算在这台设备里
            let own = orphan?.device(d.id)
            var rows: [CostTotalRow] = []
            for (tool, c, x) in shares { rows.append((tool, x.summary, deviceDays(c, x))) }
            if let o = orphan, let x = own { rows.append((nil, x.summary, deviceDays(o, x))) }
            part("\(n) devices[\(i)]", rawDevices?[i] ?? [:], d.part, rows)
            models("\(n) devices[\(i)]", rawDevices?[i] ?? [:], d.part, shares.map { $0.2.models ?? [] } + ((own?.models).map { [$0] } ?? []))
            if shares.isEmpty, let o = t.unattributed?.cost?.device(d.id) {
                // 3.6.8 起：只有认不出是哪个账号的用量的设备（3.9.8 以前账号的几项都是 0）
                check("\(n) devices[\(i)] 只有认不出账号的用量：没撤销，很久没同步和它传来的那一份一样", !d.revoked && d.stale == o.stale, d.name)
            } else {
                check("\(n) devices[\(i)] 用过账号，撤销了（哪个账号里说了就算）、很久没同步（每个账号里都是，算进了合计的认不出账号的那一份也是）",
                      !shares.isEmpty && d.revoked == shares.contains { $0.2.revoked }
                          && d.stale == (shares.allSatisfy { $0.2.stale } && (own?.stale ?? true)), d.name)
            }
            check("\(n) devices[\(i)] 和顶层的工具一样、天一样", Set(d.part.byTool.keys) == Set(t.all.byTool.keys)
                  && d.part.days.map(\.startEpoch) == t.all.days.map(\.startEpoch))
        }
        // 以前的 cca 没把认不出账号的算进合计：只有这种用量的设备（几项都是 0）排在最后；3.9.8 起它们照金额排（上面查过）
        if orphan == nil {
            let orphanOnly = t.devices.map { d in !d.isMe && !accounts.contains { $0.cost?.device(d.id)?.used == true } }
            check("\(n) 只有认不出账号的用量的设备排在最后", !zip(orphanOnly, orphanOnly.dropFirst()).contains { $0 && !$1 },
                  t.devices.map(\.name).joined(separator: ","))
        }
        let listed = Set(t.devices.map(\.id))
        check("\(n) 在账号里用过（used）的设备都在 devices 里", accounts.allSatisfy { a in a.cost?.devices.allSatisfy { !$0.used || listed.contains($0.id) } ?? true })
        let parts = t.devices.map(\.part.summary)
        check("\(n) 各台设备加起来是顶层的", near(t.all.summary.currentUSD, parts.map(\.currentUSD).reduce(0, +), terms: parts.count)
              && near(t.all.summary.weeksUSD, parts.map(\.weeksUSD).reduce(0, +), terms: parts.count)
              && near(t.all.summary.daysUSD, parts.map(\.daysUSD).reduce(0, +), terms: parts.count)
              && near(t.all.summary.todayUSD, parts.map(\.todayUSD).reduce(0, +), terms: parts.count), "\(parts.map(\.weeksUSD))")
    }
    let scan = raw["scan"] as? [String: Any]
    check("\(n) scan 的字段类型", scan?["state"] is String && (isNumber(scan?["updated_epoch"]) || isNull(scan?["updated_epoch"])))
    if t.scan.state == .ready { check("\(n) 统计过（ready）就有 updated_epoch", t.scan.updatedEpoch != nil) }
    if let u = raw["unattributed"], !isNull(u) {
        let o = u as? [String: Any]
        check("\(n) unattributed 是不小于 0 的金额和请求数", nonNegative(o?["days_usd"]) && wholeCount(o?["requests"]))
        // 3.6.9 起：app_hook 是 on / off，不是 macOS 时 null（旧版 cca 没有）
        check("\(n) unattributed.app_hook 是字符串或 null", o?["app_hook"] == nil || isNull(o?["app_hook"]) || o?["app_hook"] is String)
        // 3.6.8 起：所有设备的（和账号的 cost 一样的样子，按日历周切），设备菜单里还没传过它的设备
        if let rc = o?["cost"], !isNull(rc) {
            let c = t.unattributed?.cost
            costInvariants(n + " unattributed.cost", rc as? [String: Any] ?? [:], c, now: now)
            if let c {
                check("\(n) unattributed.cost 按日历周切，sync.missing 是空的", c.weeks.allSatisfy { $0.basis == .calendar }
                      && (c.sync?.missing.isEmpty ?? true))
                if raw["devices"] != nil {
                    let listed = Set(t.devices.map(\.id))
                    check("\(n) unattributed.cost 里的设备都在 devices 里（这台设备的 id 一样）", c.devices.allSatisfy { listed.contains($0.id) }
                          && (c.me.map { $0.id == t.devices.first?.id } ?? true), c.devices.map(\.name).joined(separator: ","))
                }
            }
        }
        if let ru = o?["unsynced"] {
            let list = ru as? [[String: Any]], ids = t.unattributed?.unsynced.map(\.id) ?? []
            check("\(n) unattributed.unsynced 是对象数组，都有 id、名字", list != nil && list?.count == ids.count && (list ?? []).allSatisfy {
                !(($0["id"] as? String) ?? "").isEmpty && !(($0["name"] as? String) ?? "").isEmpty
            })
            let sent = Set(t.unattributed?.cost?.devices.map(\.id) ?? [])
            check("\(n) unsynced 是设备菜单里别的设备，不重复，不在 unattributed.cost 里", Set(ids).count == ids.count && ids.allSatisfy { id in
                !sent.contains(id) && (raw["devices"] == nil || t.devices.contains { $0.id == id && !$0.isMe })
            }, ids.joined(separator: ","))
        }
    }
}

/// `cost_sessions`（PROTOCOL 2.2）：这台设备的会话用量，`cost_total` 是 null 时也是 null。cca 排好的（最后一条回复新的在前），
/// 最多 100 个、不重复，工具是启用了的；数字自洽：开始不晚于最后，没算钱的请求不比请求多，补上的不比金额多，账号的请求加起来是会话的、
/// 金额（各自四舍五入到 4 位）对得上；账号、模型都是金额多的在前，模型最多 3 个；账号表里的键是这个工具的官方账号，有键的有邮箱
func costSessionsInvariants(_ n: String, _ raw: Any, _ doc: StateDoc) {
    if isNull(raw) {
        check("\(n) 是 null 时 cost_total 也是 null", doc.costTotal == nil)
        return
    }
    let list = raw as? [Any]
    let s = doc.costSessions ?? []
    check("\(n) 是对象数组、都解码了，每种工具最多 100 个", list != nil && list?.count == s.count
          && Dictionary(grouping: s, by: \.tool).values.allSatisfy { $0.count <= 100 }, "\(list?.count ?? -1) vs \(s.count)")
    check("\(n) 不是 null 时 cost_total 也不是", doc.costTotal != nil)
    check("\(n) 最后一条回复新的在前、不重复", zip(s, s.dropFirst()).allSatisfy { $0.lastEpoch >= $1.lastEpoch } && Set(s.map(\.id)).count == s.count)
    for x in s { costSessionInvariants("\(n) \(x.id)", x, doc) }
}

/// `cost_sessions_by_usd`（PROTOCOL 2.2）：同一个窗口里每种工具金额最多的 100 个，金额多的在前；和 `cost_sessions` 一起是 null。
/// 每一项同 cost_sessions 的（costSessionInvariants），两份里都有的会话一模一样；一种工具两份一样多（不到 100 个时是同样几个会话）
func costSessionsByUSDInvariants(_ n: String, _ raw: Any, _ doc: StateDoc) {
    if isNull(raw) {
        check("\(n) 是 null 时 cost_sessions 也是 null", doc.costSessions == nil)
        return
    }
    let list = raw as? [Any]
    let s = doc.costSessionsByUSD ?? [], recent = doc.costSessions ?? []
    check("\(n) 是对象数组、都解码了，每种工具最多 100 个", list != nil && list?.count == s.count
          && Dictionary(grouping: s, by: \.tool).values.allSatisfy { $0.count <= 100 }, "\(list?.count ?? -1) vs \(s.count)")
    check("\(n) 不是 null 时 cost_sessions 也不是", doc.costSessions != nil)
    check("\(n) 金额多的在前、不重复", zip(s, s.dropFirst()).allSatisfy { $0.usd >= $1.usd } && Set(s.map(\.id)).count == s.count)
    let same = Dictionary(recent.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
    check("\(n) 两份里都有的会话一模一样", s.allSatisfy { x in same[x.id].map { $0 == x } ?? true })
    for t in Set(s.map(\.tool)).union(recent.map(\.tool)) {
        let a = Set(recent.filter { $0.tool == t }.map(\.id)), b = Set(s.filter { $0.tool == t }.map(\.id))
        check("\(n) \(t.rawValue) 两份一样多，不到 100 个时是同样几个会话", a.count == b.count && (a.count >= 100 || a == b), "\(a.count) vs \(b.count)")
    }
    for x in s where same[x.id] == nil { costSessionInvariants("\(n) \(x.id)", x, doc) }
}

/// 会话用量里的一项（cost_sessions、cost_sessions_by_usd 的）：数字自洽、账号和模型的先后、账号表里的键；内容简介最多 80 个字；
/// 评过几次（reviewed）三种工具的会话都可能有（4.1.6 起；以前只有 Claude Code 的），「评的是哪个」（review_of）评的是另一种工具的会话，这时没有自己的内容简介
private func costSessionInvariants(_ p: String, _ x: CostSession, _ doc: StateDoc) {
    check("\(p) 工具是启用了的", doc.tool(x.tool)?.enabled == true)
    check("\(p) 开始不晚于最后，没算钱的请求不比请求多，补上的不比金额多",
          x.firstEpoch <= x.lastEpoch && x.unpricedRequests <= x.requests && x.gapUSD <= x.usd + 0.0001)
    check("\(p) 账号的请求加起来是会话的，金额对得上", x.accounts.map(\.requests).reduce(0, +) == x.requests
          && abs(x.accounts.map(\.usd).reduce(0, +) - x.usd) <= 0.0001 * Double(x.accounts.count + 1), "\(x.accounts)")
    check("\(p) 账号、模型都是金额多的在前，模型最多 3 个", x.models.count <= 3
          && zip(x.accounts, x.accounts.dropFirst()).allSatisfy { $0.usd >= $1.usd } && zip(x.models, x.models.dropFirst()).allSatisfy { $0.usd >= $1.usd })
    check("\(p) 账号表里的键是这个工具的官方账号，有键的有邮箱", x.accounts.allSatisfy { a in
        (a.account.map { k in doc.account(AccountRef(tool: x.tool, key: k)).map { !$0.isAPI } ?? false } ?? true) && (a.account == nil || a.email != nil)
    })
    check("\(p) 内容简介最多 80 个字", (x.topic?.count ?? 0) <= 80, x.topic ?? "")
    check("\(p) 评审自己的对话续接不了；续接用的账号是用过它的里面的一个", (x.reviewOf == nil || x.resume == nil)
          && (x.resume?.account.map { key in x.accounts.contains { $0.account == key } } ?? true), "\(String(describing: x.resume))")
    if let r = x.resume { resumeInvariants(p, x.tool, r, doc) }
    check("\(p) 评过几次的会话是认得的工具的，「评的是哪个」是另一种工具的会话、自己没有内容简介；两样不会都有",
          (x.reviewed == nil || x.tool.isKnown)
          && (x.reviewOf.map { o in o.tool.isKnown && reviewerTools(for: o.tool).contains(x.tool) && x.topic == nil } ?? true)
          && (x.reviewed == nil || x.reviewOf == nil))
    if let reviews = doc.reviews, reviews.count < 50 {
        // 导图没截过：两边说的是同一件事（工具和会话的 id 都对上）
        let of = reviews.first { $0.id == x.id }
        check("\(p) 评过的会话在 reviews 里，最后一次的结果一样", (x.reviewed == nil) == (of == nil) && of.map { r in
            r.by.flatMap(\.rounds).max { $0.atEpoch < $1.atEpoch }?.result == x.reviewed?.last && r.atEpoch == x.reviewed?.atEpoch
        } ?? true)
        check("\(p) 评审自己的对话评的那个会话在 reviews 里", x.reviewOf.map { o in reviews.contains { $0.id == o.id && $0.topic == o.topic } } ?? true)
    }
}

/// `cost_sessions[].resume`、`reviews[].resume`（PROTOCOL 2.2）：用哪个账号和为什么要先选一个正好有一样；账号是这种工具的账号表里的键；
/// 原来的账号怎么叫只在要先选一个时说，认不出的不说
private func resumeInvariants(_ p: String, _ tool: ToolID, _ r: SessionResume, _ doc: StateDoc) {
    check("\(p) 续接：有账号的在账号表里，没有的说了为什么（认得的原因）", r.account.map { doc.account(AccountRef(tool: tool, key: $0)) != nil } ?? (r.why?.isKnown == true)
          && (r.account == nil) == (r.why != nil) && (r.was == nil || (r.why != nil && r.why != .unknown)), "\(r)")
}

/// 能当这种工具的会话的评审的（`reviewer_tool`）：另外两种工具（同一种工具自己评自己不行）
private func reviewerTools(for reviewed: ToolID) -> [ToolID] { ToolID.allKnown.filter { $0 != reviewed } }

/// `reviews`（PROTOCOL 2.2）：总是数组，最多 50 个会话、最后评的在前、不重复（工具和会话的 id 一起算）；一个会话最多 6 个评审、各自最多 20 次，先评的在前；
/// 次数不比列出来的少、有问题的不比次数多；结果和几条对得上；被评的会话是认得的工具的（4.1.6 以前没有 `tool`：都是 Claude Code 的），账号表里的键是那个工具的账号，
/// 评审是另外两种工具的
func reviewsInvariants(_ n: String, _ raw: Any, _ doc: StateDoc) {
    let list = raw as? [Any], s = doc.reviews ?? []
    check("\(n) 是对象数组、都解码了，最多 50 个", list != nil && list?.count == s.count && s.count <= 50, "\(list?.count ?? -1) vs \(s.count)")
    check("\(n) 最后评的在前、不重复", zip(s, s.dropFirst()).allSatisfy { $0.atEpoch >= $1.atEpoch } && Set(s.map(\.id)).count == s.count)
    for (i, x) in s.enumerated() {
        let p = "\(n) \(x.id)"
        let tool = (list?[i] as? [String: Any])?["tool"]
        check("\(p) tool 是字符串（旧版 cca 没有这一项），是认得的工具", (tool == nil || tool is String) && x.tool.isKnown, "\(tool ?? "nil")")
        check("\(p) 账号表里的键是 \(x.tool.rawValue) 的账号", x.account.map { doc.account(AccountRef(tool: x.tool, key: $0)) != nil } ?? true, x.account ?? "")
        check("\(p) 请过的评审 1 到 6 个，都是另外两种工具的、账号表里有的账号", (1...6).contains(x.by.count) && x.by.allSatisfy { t in
            reviewerTools(for: x.tool).contains(t.tool) && (t.account.map { doc.account(AccountRef(tool: t.tool, key: $0)) != nil } ?? true)
        })
        check("\(p) 每个评审最多 20 次、先评的在前，次数、有问题的次数对得上", x.by.allSatisfy { t in
            (1...20).contains(t.rounds.count) && t.count >= t.rounds.count && t.found >= t.rounds.filter { $0.result == .found }.count
                && zip(t.rounds, t.rounds.dropFirst()).allSatisfy { $0.atEpoch <= $1.atEpoch }
        })
        check("\(p) 结果和几条对得上", x.by.flatMap(\.rounds).allSatisfy { r in
            switch r.result {
            case .found: return r.confirmed > 0
            case .suspect: return r.confirmed == 0 && r.suspects > 0
            default: return r.confirmed == 0 && r.suspects == 0
            }
        })
        check("\(p) at_epoch 是最后一次的", x.by.flatMap(\.rounds).map(\.atEpoch).max() == x.atEpoch)
        if let r = x.resume { resumeInvariants(p, x.tool, r, doc) }
        check("\(p) 续接：和用量里的同一个会话说的一样", doc.costSessions?.first { $0.id == x.id }.map { $0.resume == x.resume } ?? true, "\(String(describing: x.resume))")
    }
}

/// `config.reviewers`（PROTOCOL 2.2，4.1.6 起）：三种工具各一份（照 `TOOLS` 的先后，没启用的也有），每一份和 `config.reviewer` 一样的样子；
/// Claude Code 的会话那一份就是 `config.reviewer`（旧版 App 读它）
func reviewersInvariants(_ n: String, _ raw: [String: Any], _ doc: StateDoc) {
    let all = doc.config?.reviewers ?? [:]
    check("\(n) 是对象，三种工具各一份", Set(raw.keys) == Set(ToolID.allKnown.map(\.rawValue)) && Set(all.keys) == Set(ToolID.allKnown), "\(raw.keys.sorted())")
    for t in ToolID.allKnown {
        guard let one = raw[t.rawValue] as? [String: Any], let r = all[t] else {
            check("\(n).\(t.rawValue) 是对象", false)
            continue
        }
        reviewerInvariants("\(n).\(t.rawValue)", one, r, reviewed: t, doc)
    }
    if let r = all[.claude], let old = doc.config?.reviewer {
        check("\(n).claude 和 config.reviewer 一样", r.choice == old.choice && r.key == old.key && r.name == old.name && r.knobs == old.knobs && r.usual == old.usual
              && r.choices?.models == old.choices?.models && r.choices?.efforts == old.choices?.efforts)
    }
}

/// `config.reviewer`、`config.reviewers` 的一份（PROTOCOL 2.2）：关着时几项都是 null；开着时是另外两种工具的（评 reviewed 那种工具的会话），现在用的、默认的、能选的都有
func reviewerInvariants(_ n: String, _ raw: [String: Any], _ r: ReviewerSetting, reviewed: ToolID, _ doc: StateDoc) {
    let choices = raw["choices"] as? [String: Any]
    if r.choice == .off {
        check("\(n) 关着时几项都是 null", raw.values.allSatisfy(isNull), "\(raw)")
        return
    }
    check("\(n) 是另外两种工具的，账号还在时 key、name 都有", r.tool.map(reviewerTools(for: reviewed).contains) == true && (r.key == nil) == (r.name == nil))
    // 2026-12-21 起有模型的几项
    guard raw.keys.contains("choices") else { return }
    check("\(n) fast、默认的 fast 是布尔值，默认的、能选的是对象", isBool(raw["fast"]) && isBool((raw["default"] as? [String: Any])?["fast"])
          && choices?["models"] is [String] && choices?["efforts"] is [String] && isBool(choices?["fast"]))
    let api = r.tool.flatMap { t in r.key.flatMap { doc.account(AccountRef(tool: t, key: $0)) } }?.isAPI ?? false
    check("\(n) 官方账号有模型、思考强度，默认的在能选的里面", api || (r.knobs.model != nil && r.knobs.effort != nil
          && r.usual.model.map { r.choices?.models.contains($0) ?? false } ?? false && r.usual.effort.map { r.choices?.efforts.contains($0) ?? false } ?? false))
    check("\(n) 不能用快速模式的不会开着", r.choices?.fast == true || (!r.knobs.fast && !r.usual.fast))
}

/// `cca cost sync --json`（PROTOCOL 3.5）：统计和同步得怎么样（金额本身在 `_gui state` 里）
@discardableResult
func genericCostSync(_ name: String, _ d: Data) -> CostSyncDoc? {
    guard let doc = decodeOrFail(CostSyncDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind cost_sync", doc.kind == "cost_sync")
    check("\(name) generated_epoch 是数字", isNumber(raw["generated_epoch"]))
    let scan = raw["scan"] as? [String: Any], sync = raw["sync"] as? [String: Any]
    check("\(name) 有 scan、sync", scan != nil && sync != nil)
    if let scan {
        check("\(name) scan 的字段类型", scan["state"] is String && (isNumber(scan["updated_epoch"]) || isNull(scan["updated_epoch"]))
              && wholeCount(scan["files"]) && wholeCount(scan["read_bytes"]) && wholeCount(scan["records"]) && isBool(scan["first"]))
        if doc.scan?.state == .ready { check("\(name) 统计好了（ready）就有 updated_epoch", doc.scan?.updatedEpoch != nil) }
    }
    if let sync {
        check("\(name) sync 的字段类型", sync["state"] is String && (sync["message"] is String || isNull(sync["message"]))
              && (isNumber(sync["checked_epoch"]) || isNull(sync["checked_epoch"])))
        if doc.sync?.state == .error { check("\(name) 没同步成（error）就有原因", doc.sync?.message != nil) }
        if doc.sync?.state == .ok { check("\(name) 同步成了（ok）就有 checked_epoch", doc.sync?.checkedEpoch != nil) }
    }
    if let rawHubs = sync?["hubs"] {
        let rh = rawHubs as? [[String: Any]] ?? []
        check("\(name) sync.hubs 都解码了、各有 kind", rh.count == doc.sync?.hubs.count && doc.sync?.hubs.allSatisfy { $0.kind != nil } == true)
        if let s = doc.sync, !s.hubs.isEmpty {
            check("\(name) 顶层的 sync 是 hubs 里的一台的", s.hubs.contains { $0.state == s.state && $0.message == s.message })
        }
    }
    let a = EnumAudit()
    a.add("scan.state", doc.scan?.state)
    a.add("sync.state", doc.sync?.state)
    for (i, h) in (doc.sync?.hubs ?? []).enumerated() {
        a.add("sync.hubs[\(i)].kind", h.kind)
        a.add("sync.hubs[\(i)].state", h.state)
    }
    knownEnums(name, a.unknown)
    return doc
}

/// 3.6.0 起 `config.policy` 固定是这一份（PROTOCOL 2.2）：`{"configured": false, "repo": null, "next_check_epoch": null, "state": "off", "accounts": 0, "parked": 0}`
func isConstantPolicy(_ v: Any) -> Bool {
    guard let p = v as? [String: Any] else { return false }
    return ["configured", "repo", "next_check_epoch", "state", "accounts", "parked"].allSatisfy { p[$0] != nil }
        && isBool(p["configured"]) && p["configured"] as? Bool == false && isNull(p["repo"]) && isNull(p["next_check_epoch"])
        && p["state"] as? String == "off" && isNumber(p["accounts"]) && (p["accounts"] as? NSNumber)?.doubleValue == 0
        && isNumber(p["parked"]) && (p["parked"] as? NSNumber)?.doubleValue == 0
}

/// `config.hubs[]`（PROTOCOL 2.2）
func hubEntryInvariants(_ n: String, _ h: HubEntry, _ raw: [String: Any]) {
    check("\(n) 字段类型", raw["kind"] is String && raw["url"] is String && raw["host"] is String && raw["state"] is String
          && (raw["error"] is String || isNull(raw["error"])) && (isNumber(raw["checked_epoch"]) || isNull(raw["checked_epoch"]))
          && wholeCount(raw["accounts"]) && (raw["name"] is String || isNull(raw["name"]))
          && (raw["team"] is String || isNull(raw["team"])) && (raw["team_name"] is String || isNull(raw["team_name"])))
    check("\(n) 地址是 https，host 是它的主机和端口", h.url.hasPrefix("https://") && h.url.hasSuffix(h.host) && !h.host.isEmpty)
    check("\(n) 没同步成的有原因，别的没有", (h.state == .error) == (h.error != nil))
    check("\(n) 成了就有时间", h.state != .ok || h.checkedEpoch != nil)
    check("\(n) 是哪个 Team 的服务器：有 Team 的编号和名字", h.kind == .team && h.team?.count == 32 && h.teamName != nil)
    // 以前只有自己的同步服务器才有值的几项：接口只加不删，cca 照旧给空的（PROTOCOL 2.2）
    check("\(n) members、joined_epoch、pinned 是 null，can_invite 是 false", isNull(raw["members"]) && isNull(raw["joined_epoch"])
          && isNull(raw["pinned"]) && isBool(raw["can_invite"]) && raw["can_invite"] as? Bool == false)
}

func accountInvariants(_ name: String, _ t: ToolState, _ a: Account, _ ra: [String: Any], now: Double? = nil) {
    let n = "\(name) \(t.id.rawValue)/\(a.key)"
    check("\(n) tool 填对了", a.tool == t.id)
    check("\(n) check 总是可用", a.can.check)
    for k in a.canWhy.keys {
        let off = (k == "app" && !a.can.app) || (k == "web" && !a.can.web) || (k == "usage" && !a.can.usage)
            || (k == "fingerprint" && !a.can.fingerprint)
        check("\(n) can_why.\(k) 对应一个不可用的按钮", off)
    }
    if let can = ra["can"] as? [String: Any], can["billing"] != nil {
        // Antigravity 的（Google Builders Hub 的福利页）3.8.0-beta.3 起才有：以前的 cca 给的总是 false
        check("\(n) 账单页的条件和网页版一样", a.can.billing == a.can.web || (t.id == .agy && !a.can.billing))
    }
    if let can = ra["can"] as? [String: Any], can["limit_resets"] != nil {
        check("\(n) 用量页只有 Claude 账号有，其余条件和网页版一样", a.can.limitResets == (t.id == .claude && a.can.web))
    }
    if let can = ra["can"] as? [String: Any], can["gemini"] != nil {
        // Gemini 的 App 窗口（4.0.23 的 cca agy gemini，4.0.24 去掉了）：接口只加不删，cca 照旧给 false（PROTOCOL 2.2）
        check("\(n) can.gemini 总是 false", isBool(can["gemini"]) && can["gemini"] as? Bool == false)
    }
    if let can = ra["can"] as? [String: Any], can["policy_lock"] != nil {
        // 请求维护者锁定节点（3.6.0 去掉了）：接口只加不删，cca 照旧给 false（PROTOCOL 2.2）
        check("\(n) can.policy_lock 总是 false", isBool(can["policy_lock"]) && can["policy_lock"] as? Bool == false)
    }
    if let raw = ra["api_key"], !isNull(raw) {
        // API key 只给掩码：前缀（最多 8 个字符）+ … + 最后 4 个字符，短的 key 没有掩码；没存的掩码、来源都是空的
        let k = a.apiKey
        check("\(n) api_key 解码", k != nil, "\(raw)")
        if let k {
            check("\(n) api_key 的掩码不是 key", k.hint.isEmpty || k.hint.range(of: "^[!-~]{0,8}…[!-~]{4}$", options: .regularExpression) != nil, k.hint)
            check("\(n) 没存的 api_key 没有掩码和来源", k.saved || (k.hint.isEmpty && k.source == .none))
            check("\(n) api_key 的来源认得", k.source.isKnown, k.source.rawValue)
            check("\(n) 账号表里写的 key 只有第三方 API 账号有", k.source != .table || a.kind == .api)
            if let rk = raw as? [String: Any], rk["shared"] != nil {
                // 同步（PROTOCOL 2.2）：Team 给的官方账号、这台设备用得了那个 Team 的服务器（和「设备」一样），Antigravity 不同步；来源、时间只给记下的
                check("\(n) 会同步的和有「设备」的是同一批账号（Antigravity 除外）", k.shared == (a.can.devices && t.id != .agy))
                check("\(n) 同步来源、记下的时间只给存着的 key", k.saved || (k.fromDevice == nil && k.savedEpoch == nil))
                check("\(n) 同步的原因只给会同步的账号", k.shared || k.syncError == nil)
                check("\(n) 第三方 API 账号不同步", a.kind != .api || (!k.shared && k.fromDevice == nil))
            }
        }
    }
    if let can = ra["can"] as? [String: Any], can["browser"] != nil {
        // 账号浏览器的资料（4.0.27 起，PROTOCOL 2.2、4.4b）：只有 macOS 上的官方账号有；有 can.browser 才有 browser 对象
        check("\(n) 第三方 API 账号没有账号专属的浏览器", a.kind != .api || !a.can.browser)
        check("\(n) can.browser 和 browser 对象一起有", a.can.browser == !isNull(ra["browser"]))
        if let b = a.browser {
            let rb = ra["browser"] as? [String: Any] ?? [:]
            check("\(n) browser 的备份都解码了，最新的在前、编号不重复", (rb["backups"] as? [Any])?.count == b.backups.count
                  && b.backups.map(\.atEpoch) == b.backups.map(\.atEpoch).sorted(by: >) && Set(b.backups.map(\.id)).count == b.backups.count)
            check("\(n) browser 的编号是 16 个十六进制字符，没用过的没有编号", b.id.map { $0.range(of: "^[0-9a-f]{16}$", options: .regularExpression) != nil }
                  ?? true)
            check("\(n) 只有用 Google Chrome 打开的才说能换成独立浏览器；它没有固定的配置", b.kind.map(\.isKnown) ?? true && (b.usesChrome ? b.config == nil && b.chip == nil : b.offer == nil))
            check("\(n) browser 的备份不超过 keep + 1 份（刚恢复的那一份不清）", b.backups.count <= b.keep + 1, "\(b.backups.count)")
            check("\(n) browser 的备份为什么做的认得（null、restore、import、pull、migrate）", b.backups.allSatisfy { $0.auto.map(["restore", "import", "pull", "migrate"].contains) ?? true })
            check("\(n) 云端、内核、指定机型和系统只有启用了独立浏览器的才有；停在旧版的才说这台 Mac 上更新的是哪一版",
                  !b.usesChrome || (b.cloud == nil && b.kernel == nil) , "\(b.cloud?.rawValue ?? "-")")
            check("\(n) browser 的 cloud、kernel、config.pick 都认得", isNull(rb["cloud"]) || b.cloud != nil || rb["cloud"] as? String == "zz_future_value")
            if rb["sync"] != nil {
                check("\(n) 自动同步只有云端存得上的才有；关着的不说上次为什么没存", (b.sync != nil) == (b.cloud == .save) && (b.sync?.auto != false || b.sync?.note == nil))
            }
            if let k = b.kernel {
                check("\(n) browser.kernel 有版本；跟着自动更新的没有「更新的一版」", !k.version.isEmpty && (!k.auto || k.newer == nil) && k.newer != k.version, "\(k)")
            }
            if let p = b.config?.pick { check("\(n) 能指定机型和系统的：改 Team 定的那一份时说得出是哪个 Team", !p.team || b.config?.team != nil) }
        }
    }
    if a.kind == .api {
        check("\(n) API 账号 login 为 api", a.login == .api, a.login.rawValue)
        check("\(n) API 账号 badge 为 null", a.badge == nil && isNull(ra["badge"]))
        check("\(n) API 账号 usage 为 null", a.usage == nil && isNull(ra["usage"]))
        check("\(n) API 账号 email、plan 为空", (a.email ?? "").isEmpty && (a.plan ?? "").isEmpty)
        let api = ra["api"] as? [String: Any]
        check("\(n) API 账号有 api 对象", api != nil)
        let bad = (api ?? [:]).keys.filter {
            $0.range(of: "key|secret|token|password|env", options: [.regularExpression, .caseInsensitive]) != nil
        }
        check("\(n) api 对象绝不带 key", bad.isEmpty, bad.joined(separator: ","))
        if a.port == nil {
            check("\(n) 直连的 API 账号 node/slot/group 为 null", a.node == nil && a.slot == nil && a.group == nil)
        }
    } else {
        check("\(n) 官方账号 api 为 null", a.api == nil && isNull(ra["api"]))
        check("\(n) 官方账号有 badge", a.badge != nil && !(a.badge?.label.isEmpty ?? true))
        check("\(n) badge 颜色是 #RRGGBB", a.badge?.rgb != nil, a.badge?.color ?? "nil")
        check("\(n) 官方账号的 email 是字符串（键只写别名时为空）", a.email != nil)
    }
    if let mail = ra["mail"] as? [String: Any] {
        // 邮箱助手的状态只读 config.json 和 Team 的配置：绝不带应用专用密码（Team 给的 Gmail 也只有地址，3.8.0 起）
        let keys = Array(mail.keys) + Array((mail["team_gmail"] as? [String: Any] ?? [:]).keys)
        let bad = keys.filter { $0.range(of: "secret|token|password", options: [.regularExpression, .caseInsensitive]) != nil }
        check("\(n) mail 绝不带应用专用密码", bad.isEmpty, bad.joined(separator: ","))
        if let tg = a.mail?.teamGmail {
            check("\(n) mail.team_gmail：user 就是 Team 给的地址、source 是 account、configured", !tg.team.isEmpty && a.mail?.user == tg.user
                  && a.mail?.source == "account" && a.mail?.configured == true)
        }
    }
    if !isNull(ra["usage"]) {
        check("\(n) usage 只给官方账号；没登录的只有别的设备查到、经 Team 同步过来的（by），不建议先用",
              a.kind != .api && (a.login == .loggedIn || (a.can.devices && a.usage?.by != nil && a.usage?.useFirst == nil)), a.login.rawValue)
        check("\(n) state 里 usage 的 source 是 cache 或 none", a.usage?.source == .cache || a.usage?.source == UsageSource.none,
              a.usage?.source.rawValue ?? "nil")
        usageEntryInvariants(n + " usage", ra["usage"] as? [String: Any] ?? [:], a.usage)
    }
    if a.kind == .api {
        check("\(n) API 账号没有 usage_weeks", a.usageWeeks == nil && isNull(ra["usage_weeks"]))
    }
    if let raw = ra["usage_weeks"], !isNull(raw) {
        usageWeeksInvariants(n + " usage_weeks", raw as? [String: Any] ?? [:], a.usageWeeks)
    }
    if let raw = ra["usage_weeks_groups"], !isNull(raw) {
        // Antigravity 各组的每周用量：只给 agy 的官方账号；不空，每组有不重复的 id、组名，其余和 usage_weeks 一样
        let list = raw as? [[String: Any]] ?? []
        let groups = a.usageWeeksGroups ?? []
        check("\(n) usage_weeks_groups 是不空的对象数组，每组都解码了", !list.isEmpty && list.count == groups.count, "\(list.count) vs \(groups.count)")
        check("\(n) usage_weeks_groups 只给 Antigravity 的官方账号", t.id == .agy && a.kind != .api)
        check("\(n) usage_weeks_groups 的 id 不空、不重复", Set(groups.map(\.id)).count == groups.count && groups.allSatisfy { !$0.id.isEmpty })
        check("\(n) usage_weeks_groups 的组名是字符串", list.allSatisfy { $0["name"] is String })
        for (i, g) in zip(list, groups).enumerated() {
            usageWeeksInvariants("\(n) usage_weeks_groups[\(i)]", g.0, g.1.weeks)
        }
    }
    // 折合金额（PROTOCOL 2.2）：只给 can.cost 为真的账号（工具的 features.cost：Claude、Codex、Antigravity；官方账号和第三方 API 账号
    // 都有，cca 4.0.12 及以前第三方 API 账号没有），没有记录时为 null。第三方 API 账号的经这台设备的第一个 Team 同步（cca 4.0.25 起；
    // 以前的只有这台设备的）：不在 Team 里、关了设备统计时只有这台设备的
    if let can = ra["can"] as? [String: Any], can["cost"] != nil {
        check("\(n) can.cost 是布尔", isBool(can["cost"]))
        if a.can.cost { check("\(n) 有折合金额的账号所在的工具有折合金额", t.features.cost) }
    }
    if !a.can.cost {
        check("\(n) 不能看折合金额的账号没有 cost", a.cost == nil && isNull(ra["cost"]))
    }
    if a.kind == .api, let c = a.cost, [CostSyncState.localOnly, .off].contains(c.sync?.state ?? .localOnly) {
        check("\(n) 不经 Team 同步的第三方 API 账号的折合金额只有这台设备的", c.devices.allSatisfy(\.isMe), "\(c.devices.map(\.id))")
    }
    // 邮箱助手（PROTOCOL 2.2、4.11）：can.mail 只给 Claude 官方账号（有邮箱），can.mail_code（cca 3.8.1 起）只给 ChatGPT、Antigravity 的
    // 官方账号（有邮箱）；有 mail 的账号两者有一个为真，mail.gives 和它对得上；第三方 API 账号都没有
    if let can = ra["can"] as? [String: Any], can["mail"] != nil {
        check("\(n) can.mail 是布尔", isBool(can["mail"]))
        if a.can.mail { check("\(n) 有「邮箱」的是 Claude 官方账号、有邮箱", t.id == .claude && !a.isAPI && nonEmpty(a.email) != nil) }
    }
    if let can = ra["can"] as? [String: Any], can["mail_code"] != nil {
        check("\(n) can.mail_code 是布尔", isBool(can["mail_code"]))
        if a.can.mailCode { check("\(n) 有「邮箱」（验证码）的是 ChatGPT、Antigravity 的官方账号、有邮箱", t.id != .claude && !a.isAPI && nonEmpty(a.email) != nil) }
        check("\(n) can.mail、can.mail_code 不会都是真的", !(a.can.mail && a.can.mailCode))
    }
    if a.kind == .api {
        check("\(n) API 账号没有邮箱助手", a.mail == nil && isNull(ra["mail"]) && !a.can.mail && !a.can.mailCode)
    }
    if let can = ra["can"] as? [String: Any], can["ios_login"] != nil {
        check("\(n) can.ios_login 是布尔且只给官方账号", isBool(can["ios_login"]) && a.can.iosLogin == !a.isAPI)
    }
    if let raw = ra["ios_login"], !isNull(raw) {
        check("\(n) 有 ios_login 的是官方账号且 can.ios_login 为真", !a.isAPI && a.can.iosLogin)
        check("\(n) ios_login.source 是 account / team / resolver / none", ["account", "team", "resolver", "none"].contains(a.iosLogin?.source ?? ""))
        check("\(n) ios_login.browser 是 safari / chrome", ["safari", "chrome"].contains(a.iosLogin?.browser ?? ""))
        // Team 指定的手机（4.1.11 起）：source 是 team 时用的就是它；单独绑定了的也告诉 App 盖住了哪一台
        if let t = a.iosLogin?.team { check("\(n) ios_login.team 有名字、设备名", !t.name.isEmpty && !t.device.isEmpty && ["account", "team"].contains(a.iosLogin?.source)) }
        if a.iosLogin?.source == "team" { check("\(n) source 是 team 时照 Team 指定的那一台", a.iosLogin?.device == a.iosLogin?.team?.device && a.iosLogin?.ready == (a.iosLogin?.held != .missing)) }
        // 设备解析程序（4.1.13 起）：现在就由它准备（prepares）、还用不了（held）不会都是；单独绑定了设备的账号不经它。held 是 cca 现在给的那两种
        if let r = raw as? [String: Any], r["prepares"] != nil {
            check("\(n) ios_login.prepares 是布尔，held 是 ask / missing / null", isBool(r["prepares"]) && (isNull(r["held"]) || a.iosLogin?.held == .ask || a.iosLogin?.held == .missing))
            check("\(n) ios_login：要等设备解析程序、它还用不了不会都是，单独绑定了设备的都不是", !(a.iosLogin?.prepares == true && a.iosLogin?.held != nil)
                  && (a.iosLogin?.source != "account" || a.iosLogin?.prepares == false && a.iosLogin?.held == nil))
        }
    }
    if let raw = ra["mail"], !isNull(raw) {
        check("\(n) 有 mail 的账号 can.mail 或 can.mail_code 为真", a.can.mailSection)
        check("\(n) mail.gives 是 link（Claude）/ code（ChatGPT、Antigravity）/ 缺省", a.mail?.gives == nil || a.mail?.gives == (a.can.mailCode ? "code" : "link"))
        check("\(n) mail.source 是 account / default / 空", [nil, "account", "default", ""].contains(a.mail?.source))
        // 信任转发中转（PROTOCOL 4.11）：forwarder 可缺省 / null / 字符串；有值时 trustsForwarder 为真（不安全开关）
        if let mraw = raw as? [String: Any] {
            check("\(n) mail.forwarder 是字符串或缺省", mraw["forwarder"] == nil || isNull(mraw["forwarder"]) || mraw["forwarder"] is String)
        }
        if let f = a.mail?.forwarder {
            check("\(n) mail.forwarder 非空、trustsForwarder 为真", !f.isEmpty && a.mail?.trustsForwarder == true)
        } else {
            check("\(n) 没登记中转时 trustsForwarder 为假", a.mail?.trustsForwarder == false)
        }
    }
    if let raw = ra["cost"], !isNull(raw) {
        check("\(n) 有 cost 的账号 can.cost 为真", a.can.cost)
        costInvariants(n + " cost", raw as? [String: Any] ?? [:], a.cost, now: now)
    }
    if a.login == .emailMismatch {
        check("\(n) email_mismatch 带 login_email", !(a.loginEmail ?? "").isEmpty)
    }
    if a.pinned {
        check("\(n) pinned 带 pinned_node", !(a.pinnedNode ?? "").isEmpty)
    }
    if a.port != nil {
        check("\(n) 有端口就有 slot、group、node", a.slot != nil && a.group != nil && a.node != nil)
    }
    check("\(n) app.running 是布尔", isBool((ra["app"] as? [String: Any])?["running"]))
    if let tier = ra["plan_tier"] {   // 旧版 cca 没有（当作不知道）
        check("\(n) plan_tier 是字符串", tier is String)
        if a.kind == .api || (a.login != .loggedIn && a.usage?.by == nil) || (a.plan ?? "").isEmpty {
            check("\(n) API 账号、没套餐、没登录（登错号）又没有别的设备查到的额度时 plan_tier 为空", a.planTier == .unknown, a.planTier.rawValue)
        }
    }
    if let cli = ra["cli"] as? [String: Any] {   // 旧版 cca 没有（当作没有会话）
        let running = cli["running"] as? Bool, sessions = (cli["sessions"] as? NSNumber)?.intValue ?? -1
        check("\(n) cli.running 是布尔", isBool(cli["running"]))
        check("\(n) cli.sessions 是不小于 0 的整数", isNumber(cli["sessions"]) && sessions >= 0)
        check("\(n) cli.running 等于 sessions > 0", running == (sessions > 0))
        check("\(n) cli.since_epoch 只在有会话时是数字", running == true ? isNumber(cli["since_epoch"]) : isNull(cli["since_epoch"]))
        check("\(n) cli 解码", a.cli?.running == running && a.cliSessions == max(sessions, 0))
    }
    if let h = ra["health"] as? [String: Any] {
        for k in ["version", "checked_at", "age_seconds", "stale", "applies"] {
            check("\(n) health.\(k) 有值", !isNull(h[k]))
        }
        check("\(n) health.checked_at 是数字", isNumber(h["checked_at"]))
        check("\(n) health 解码", a.health != nil)
        healthWhy(n, h, a.health)
    }
}

/// 为什么没测成（health.why）：只有拿不到出口 IP、接口连不上时有；一句话，不带句号（App 自己接），不带地址
func healthWhy(_ n: String, _ raw: [String: Any]?, _ h: Health?) {
    guard let why = raw?["why"] as? String else {
        check("\(n) health.why 没有时是 null", isNull(raw?["why"]) && h?.why == nil)
        return
    }
    check("\(n) health.why 只在没测成时有，解码了", h?.why == why && (h?.result == .noExit || h?.result == .apiUnreachable))
    check("\(n) health.why 是一句话：没有句号、换行、地址", !why.isEmpty && !why.contains("。") && !why.contains("\n") && !why.contains("://"), why)
}

func routingInvariants(_ name: String, _ r: Routing, _ doc: StateDoc, _ raw: [String: Any]) {
    let n = "\(name) routing"
    let pool = r.poolSize ?? -1
    check("\(n) pool_size 是 8 的倍数", pool > 0 && pool % 8 == 0, "\(pool)")
    check("\(n) 槽位数等于 pool_size", r.slots.count == pool, "\(r.slots.count) vs \(pool)")
    check("\(n) 槽位都解码了", ((raw["slots"] as? [Any])?.count ?? -1) == r.slots.count)
    if pool > 0 { check("\(n) 槽位号是 1…pool_size", r.slots.map(\.slot) == Array(1...pool)) }
    check("\(n) sync 是字符串", raw["sync"] is String)
    check("\(n) local_sync 是字符串", raw["local_sync"] is String)
    let first = r.firstPort ?? 7901
    for s in r.slots {
        let sn = "\(n) 槽位 \(s.slot)"
        check("\(sn) 端口 = 7900 + 槽位", s.port == first - 1 + s.slot && first == 7901,
              "port=\(String(describing: s.port)) first=\(first)")
        check("\(sn) 组名 CCA-\(s.slot)", s.group == "CCA-\(s.slot)", s.group ?? "nil")
        check("\(sn) tool/key 同时为空或同时有", (s.tool == nil) == (s.key == nil))
        if s.isEmpty {
            check("\(sn) 空槽位的 node 是 REJECT", s.node == "REJECT", s.node ?? "nil")
        } else if let ref = s.ref {
            let a = doc.account(ref)
            check("\(sn) 的账号存在", a != nil, ref.description)
            if let a {
                check("\(sn) 和账号的端口、槽位、组、节点一致",
                      a.port == s.port && a.slot == s.slot && a.group == s.group && a.node == s.node,
                      "account port=\(String(describing: a.port)) slot=\(String(describing: a.slot)) node=\(String(describing: a.node))")
            }
        }
    }
    for a in doc.allAccounts {
        if let n2 = a.slot {
            check("\(n) \(a.tool.rawValue)/\(a.key) 的槽位指回它", r.slot(n2)?.ref == a.ref)
        }
    }
    let names = r.nodes.map(\.name)
    check("\(n) 节点不重复", Set(names).count == names.count)
    for node in r.nodes {
        for u in node.users {
            let a = doc.account(u)
            check("\(n) 节点 \(node.name) 的用户存在", a != nil, u.description)
            if let a { check("\(n) 节点 \(node.name) 的用户确实用它", a.node == node.name, a.node ?? "nil") }
        }
    }
}

@discardableResult
func genericState(_ name: String, _ d: Data) -> StateDoc? {
    guard let doc = decodeOrFail(StateDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind state", doc.kind == "state")
    check("\(name) generated_at 是数字", isNumber(raw["generated_at"]))
    check("\(name) cca_version 不为空", !(doc.ccaVersion ?? "").isEmpty)
    check("\(name) errors 是数组", raw["errors"] is [Any])
    check("\(name) notices 是数组", raw["notices"] is [Any])
    check("\(name) errors、notices 都解码了",
          (raw["errors"] as? [Any])?.count == doc.errors.count && (raw["notices"] as? [Any])?.count == doc.notices.count)
    check("\(name) 有 config", doc.config != nil)
    let ids = doc.tools.map(\.id)
    check("\(name) 工具不重复", Set(ids).count == ids.count)
    check("\(name) 有 claude 且启用", doc.tool(.claude)?.enabled == true)
    let rawTools = raw["tools"] as? [[String: Any]] ?? []
    check("\(name) tools 都解码了", rawTools.count == doc.tools.count)
    for (i, t) in doc.tools.enumerated() {
        let rt = i < rawTools.count ? rawTools[i] : [:]
        let rawAccounts = rt["accounts"] as? [[String: Any]] ?? []
        check("\(name) \(t.id.rawValue) 账号都解码了", rawAccounts.count == t.accounts.count,
              "\(rawAccounts.count) vs \(t.accounts.count)")
        let keys = t.accounts.map(\.key)
        check("\(name) \(t.id.rawValue) 账号键不重复", Set(keys).count == keys.count)
        check("\(name) \(t.id.rawValue) chrome 是布尔", isBool(rt["chrome"]))
        check("\(name) \(t.id.rawValue) settings_problems 是字符串数组",
              (rt["settings_problems"] as? [Any])?.allSatisfy { $0 is String } ?? false)
        check("\(name) \(t.id.rawValue) errors 是对象数组", (rt["errors"] as? [Any])?.allSatisfy { $0 is [String: Any] } ?? false)
        if t.id == .claude { check("\(name) claude 的 cli_prefix 是空的", t.cliPrefix.isEmpty) }
        if t.id == .codex { check("\(name) codex 的 cli_prefix 是 [codex]", t.cliPrefix == ["codex"]) }
        if let f = rt["features"] as? [String: Any] {   // 旧版 cca 没有 features
            check("\(name) \(t.id.rawValue) features 都是布尔", ["app", "api", "usage"].allSatisfy { isBool(f[$0]) }
                  && (f["cost"] == nil || isBool(f["cost"])) && (f["actual_models"] == nil || isBool(f["actual_models"])))
        }
        if t.id == .agy {
            check("\(name) agy 的 cli_prefix 是 [agy]", t.cliPrefix == ["agy"])
            // 3.6.10 及以前的 cca 给的 features.usage 是 false（查不了用量：unsupported、usage 是 null），以后的是 true
            check("\(name) agy 没有第三方 API 账号", t.features.api == false)
            check("\(name) agy 的账号都是官方账号，没有用量页；每周用量按组记（usage_weeks_groups），usage_weeks 是 null",
                  t.accounts.allSatisfy { !$0.isAPI && !$0.can.limitResets && $0.usageWeeks == nil })
            // 4.0.21 及以前的 cca 不按账号打开 Antigravity App（features.app 是 false），以后的能打开（没装时 app_missing）
            check("\(name) agy 的桌面 App：features.app 是 false 时都开不了（unsupported）；是 true 时不说 unsupported",
                  t.features.app
                      ? t.accounts.allSatisfy { $0.canWhy["app"] != .unsupported }
                      : t.accounts.allSatisfy { !$0.can.app && $0.canWhy["app"] == .unsupported })
            check("\(name) agy 的用量：features.usage 是 false 时都查不了（unsupported）；是 true 时不说 unsupported，有的话是几组额度（没有 5 小时、本周这些窗口）",
                  t.features.usage
                      ? t.accounts.allSatisfy { $0.canWhy["usage"] != .unsupported && ($0.usage.map { $0.fiveHour == nil && $0.sevenDay == nil } ?? true) }
                      : t.accounts.allSatisfy { !$0.can.usage && $0.canWhy["usage"] == .unsupported && $0.usage == nil })
        }
        if let last = t.last { check("\(name) \(t.id.rawValue) last 是表里的账号", t.accounts.contains { $0.key == last }, last) }
        for (j, a) in t.accounts.enumerated() {
            accountInvariants(name, t, a, j < rawAccounts.count ? rawAccounts[j] : [:], now: (raw["generated_at"] as? NSNumber)?.doubleValue)
        }
    }
    if let r = doc.routing {
        routingInvariants(name, r, doc, raw["routing"] as? [String: Any] ?? [:])
    } else {
        check("\(name) 有 routing", false)
    }
    // config.teams（PROTOCOL 2.2、4.14）：一个 Team 都不在时没有这个字段。账号的 team 是其中一个；第三方 API 账号不是谁给的
    let rawTeamConfig = raw["config"] as? [String: Any] ?? [:]
    let teams = doc.config?.teams ?? []
    if let rt = rawTeamConfig["teams"] {
        let rawTeams = (rt as? [[String: Any]] ?? []).filter { ($0["id"] as? String)?.isEmpty == false }
        check("\(name) config.teams 是对象数组，有编号的都解码了，编号不重复", rt is [Any] && rawTeams.count == teams.count
              && Set(teams.map(\.id)).count == teams.count)
    }
    // config.ios_login.helper（4.1.13 起）：登录的脚本没走完时请谁接着做。选着账号的带着它的键和名字，在这台设备上
    if let ios = rawTeamConfig["ios_login"] as? [String: Any], let raw = ios["helper"] {
        let h = raw as? [String: Any] ?? [:], key = h["key"] as? String, who = h["name"] as? String, got = doc.config?.iosLogin?.helper
        let ok = switch h["mode"] as? String {
        case "ask": got == .ask && key == nil && who == nil
        case "off": got == .off && key == nil && who == nil
        case "account": key.map { k in got == .account(k) && doc.tools.first { $0.id == .agy }?.accounts.contains { $0.key == k } == true } == true && who?.isEmpty == false
        default: false
        }
        check("\(name) config.ios_login.helper：ask / off 时没有账号；account 时是在的 Gemini 账号，带着名字", ok && Set(h.keys) == ["mode", "key", "name"], "\(raw)")
    }
    // config.ios_login.teams（4.1.13 起）：哪几个 Team 写了怎么连手机，在这台设备上用得怎么样。都是地址、端口和路径
    if let ios = rawTeamConfig["ios_login"] as? [String: Any], let rows = ios["teams"] {
        let raws = rows as? [[String: Any]] ?? [], keys: Set<String> = ["id", "name", "ssh", "ssh_key", "config_home", "resolver", "hub_port", "hub_token_file", "key_fingerprint", "host_fingerprint", "resolver_over_ssh", "auto", "state"]
        let got = doc.config?.iosLogin?.teams ?? []
        check("\(name) config.ios_login.teams：每一项都是在的 Team，带着怎么连的几项（私钥、主机密钥只有指纹）、auto 和 state",
              rows is [Any] && raws.count == got.count && raws.allSatisfy { keys.isSubset(of: $0.keys) && isPhoneKeys($0) && isBool($0["auto"]) && isBool($0["resolver_over_ssh"]) && ["used", "ask", "missing", "own"].contains($0["state"] as? String) }
              && got.allSatisfy { row in !row.host.isEmpty && teams.contains { $0.id == row.id && $0.name == row.name } }, "\(raws)")
        check("\(name) 设备解析程序在手机接着的那台 Mac 上的（resolver_over_ssh）：说了是哪台、哪个程序，这台设备上不用同意、不用有它", got.allSatisfy { row in
            !row.host.resolverOverSSH || row.host.ssh != nil && row.host.resolver != nil && [.used, .own].contains(row.state)
        })
        check("\(name) 账号还用不了 Team 的设备解析程序：那个 Team 写了它，说的是一样的", doc.tools.flatMap(\.accounts).allSatisfy { a in
            guard let held = a.iosLogin?.held else { return true }
            return got.first { $0.id == a.team }?.host.resolver != nil && got.first { $0.id == a.team }.map { $0.state == held || $0.state == .own } == true
        })
    }
    for t in doc.tools {
        for a in t.accounts where a.team != nil {
            check("\(name) \(t.id.rawValue)/\(a.key) 是哪个 Team 给的：那个 Team 在 config.teams 里；不是第三方 API 账号",
                  teams.contains { $0.id == a.team } && !a.isAPI)
        }
    }
    // config.policy（PROTOCOL 2.2）：维护者的共享 3.6.0 去掉了，接口只加不删，cca 照旧给固定的「关着」那一份（已经发出去的 App 照它有没有
    // state 显示「共享与同步」页）
    let rawConfig = raw["config"] as? [String: Any] ?? [:]
    if let pt = rawConfig["private_token"] as? [String: Any] {   // cca 3.8.13 起（PROTOCOL 2.2）：只有记下的，令牌本身不在这里
        check("\(name) config.private_token：saved、bad 是布尔，hint 是字符串或 null（没存时是 null），saved_epoch 是数字或 null",
              isBool(pt["saved"]) && isBool(pt["bad"]) && (isNull(pt["hint"]) || pt["hint"] is String)
                && ((pt["saved"] as? Bool) == true || isNull(pt["hint"])) && (isNull(pt["saved_epoch"]) || isNumber(pt["saved_epoch"]))
                && doc.config?.privateToken != nil, "\(pt)")
        check("\(name) config.private_token 里只有掩码（没有像令牌的整串）",
              !((pt["hint"] as? String) ?? "").contains { $0 == " " } && ((pt["hint"] as? String).map { $0.contains("…") } ?? true))
    }
    if let p = rawConfig["policy"] {
        check("\(name) config.policy 是固定的关着（configured false，state off，accounts、parked 是 0，repo、next_check_epoch 是 null）", isConstantPolicy(p), "\(p)")
    }
    // config.relay（PROTOCOL 2.2）：没有 Team 定中转、旧版 cca 没有；用得着哪一边（路由器、内置代理）给哪一边
    if let rr = rawConfig["relay"] as? [String: Any] {
        check("\(name) config.relay 里是 router、local，至少一边", !rr.isEmpty && Set(rr.keys).isSubset(of: ["router", "local"]))
        for p in RelayPlace.allCases {
            let teams = (rr[p.rawValue] as? [[String: Any]] ?? []).filter { nonEmpty($0["team"] as? String) != nil && !(($0["relays"] as? [Any] ?? []).isEmpty) }
            let got = doc.config?.relay?.teams(p) ?? []
            check("\(name) config.relay.\(p.rawValue) 的各个 Team 都解码了", teams.count == got.count)
            for (t, r) in zip(got, teams) { relayTeamInvariants("\(name) config.relay.\(p.rawValue) \(t.name)", t, r) }
            relayRivalInvariants("\(name) config.relay.\(p.rawValue)", got, teams)
        }
    }
    // config.hubs（PROTOCOL 2.2）：旧版 cca 没有；有的话是各个 Team 的（每个 Team 最多一台，照编号分），账号走的那一台在里面
    if let rh = rawConfig["hubs"] {
        let rawHubs = rh as? [[String: Any]] ?? []
        let rawKnown = rawHubs.filter { HubKind(rawValue: $0["kind"] as? String ?? "").isKnown }
        check("\(name) config.hubs 是对象数组，认识的都解码了（不认识的 kind 去掉）", rh is [Any] && rawKnown.count == doc.config?.hubs.count)
        check("\(name) config.hubs 里没有维护者的服务器（3.6.0 去掉了）", !rawHubs.contains { $0["kind"] as? String == "maintainer" })
        let hubs = doc.config?.hubs ?? []
        check("\(name) config.hubs 每个 Team 最多一台（照编号算）", Set(hubs.map { $0.kind.rawValue + "/" + ($0.team ?? "") }).count == hubs.count
              && hubs.allSatisfy { ($0.kind == .team) == ($0.team?.isEmpty == false) })
        for (i, h) in hubs.enumerated() {
            hubEntryInvariants("\(name) config.hubs[\(i)]", h, i < rawKnown.count ? rawKnown[i] : [:])
        }
        for t in doc.tools {
            for a in t.accounts {
                check("\(name) \(t.id.rawValue)/\(a.key) 走的那台服务器在 config.hubs 里，有「设备」一节的才走",
                      a.hub == nil ? !a.can.devices : hubs.contains { $0.kind == a.hub && (a.hub != .team || $0.team == a.team) } && a.can.devices)
                check("\(name) \(t.id.rawValue)/\(a.key) 第三方 API 账号不经服务器同步", !a.isAPI || a.hub == nil)
                if let s = a.cost?.sync, s.state == .localOnly || s.state == .off {
                    check("\(name) \(t.id.rawValue)/\(a.key) 只在这台设备上的折合金额不说经哪台服务器", s.hub == nil)
                }
            }
        }
    }
    // cost_total（PROTOCOL 2.2）：旧版 cca 没有；关掉了、没有能算的账号时为 null（不是 null 时一定有 can.cost 的账号）
    if let rt = raw["cost_total"], !isNull(rt) {
        check("\(name) cost_total 不是 null 时有能算折合金额的账号", doc.tools.contains { $0.accounts.contains { $0.can.cost } })
        costTotalInvariants(name + " cost_total", rt as? [String: Any] ?? [:], doc, now: (raw["generated_at"] as? NSNumber)?.doubleValue)
    }
    // cost_sessions（PROTOCOL 2.2）：旧版 cca 没有
    if let rs = raw["cost_sessions"] {
        costSessionsInvariants(name + " cost_sessions", rs, doc)
    }
    // cost_sessions_by_usd（PROTOCOL 2.2）：旧版 cca 没有
    if let ru = raw["cost_sessions_by_usd"] {
        costSessionsByUSDInvariants(name + " cost_sessions_by_usd", ru, doc)
    }
    // reviews、config.reviewer（PROTOCOL 2.2）：旧版 cca 没有
    if let rr = raw["reviews"] {
        reviewsInvariants(name + " reviews", rr, doc)
    }
    if let rv = (raw["config"] as? [String: Any])?["reviewer"] as? [String: Any] {
        if let r = doc.config?.reviewer { reviewerInvariants(name + " config.reviewer", rv, r, reviewed: .claude, doc) } else { check(name + " config.reviewer 是对象", false) }
    }
    // config.reviewers（4.1.6 起）
    if let rs = (raw["config"] as? [String: Any])?["reviewers"] {
        reviewersInvariants(name + " config.reviewers", rs as? [String: Any] ?? [:], doc)
    }
    if let rc = raw["cemetery"], !isNull(rc) {
        cemeteryInvariants(name + " cemetery", rc as? [String: Any] ?? [:], doc)
    }
    if let rg = raw["safeguard"] {
        safeguardInvariants(name + " safeguard", rg as? [String: Any] ?? [:], doc, now: (raw["generated_at"] as? NSNumber)?.doubleValue ?? 0)
    }
    // actual_models（PROTOCOL 2.2）：旧版 cca 没有
    actualModelsInvariants(name + " actual_models", raw, doc, now: (raw["generated_at"] as? NSNumber)?.doubleValue ?? 0)
    var secrets: [String] = []
    walkStrings(raw) { if looksSecret($0) { secrets.append($0) } }
    check("\(name) 没有像密钥的字符串", secrets.isEmpty, secrets.joined(separator: ", "))
    knownEnums(name, auditState(doc))
    return doc
}

@discardableResult
func genericLive(_ name: String, _ d: Data) -> LiveDoc? {
    guard let doc = decodeOrFail(LiveDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind live", doc.kind == "live")
    check("\(name) generated_at 是数字", isNumber(raw["generated_at"]))
    check("\(name) route 是字符串", raw["route"] is String)
    check("\(name) 槽位都解码了", ((raw["slots"] as? [Any])?.count ?? -1) == doc.slots.count)
    let nums = doc.slots.map(\.slot)
    check("\(name) 槽位号不重复", Set(nums).count == nums.count)
    for s in doc.slots {
        let sn = "\(name) 槽位 \(s.slot)"
        check("\(sn) 端口 = 7900 + 槽位", s.port == 7900 + s.slot, "\(String(describing: s.port))")
        check("\(sn) tool/key 同时为空或同时有", (s.tool == nil) == (s.key == nil))
        check("\(sn) 空槽位才是 empty", (s.state == .empty) == (s.tool == nil), s.state.rawValue)
    }
    if let sum = doc.summary {
        let count = { (st: SlotState) in doc.slots.filter { $0.state == st }.count }
        check("\(name) summary 和槽位一致",
              sum.ok == count(.ok) && sum.drift == count(.drift) && sum.closed == count(.closed)
                && sum.unknown == count(.unknown) && sum.empty == count(.empty),
              "\(sum)")
    }
    let assigned = doc.slots.filter { $0.tool != nil }
    if doc.route == .router && doc.router?.reachable == false {
        check("\(name) 路由器连不上时已分配的槽位是 closed / unknown",
              assigned.allSatisfy { $0.state == .closed || $0.state == .unknown })
        check("\(name) 路由器连不上时 router.error 是 unreachable", doc.router?.error?.code == .unreachable)
    }
    if doc.route == Route.none {
        check("\(name) route none 时已分配的槽位是 unknown", assigned.allSatisfy { $0.state == .unknown })
    }
    if let e = doc.router?.error { check("\(name) router.error.code 不为空", !e.code.rawValue.isEmpty) }
    if let e = doc.local?.error { check("\(name) local.error.code 不为空", !e.code.rawValue.isEmpty) }
    // proxy_host（新字段，旧版没有）：看本机时是 127.0.0.1，route none 时为 null
    if raw.keys.contains("proxy_host") {
        check("\(name) proxy_host 是字符串或 null", isNull(raw["proxy_host"]) || raw["proxy_host"] is String)
        if doc.route == .local { check("\(name) 看本机时 proxy_host 是 127.0.0.1", doc.proxyHost == "127.0.0.1", doc.proxyHost ?? "nil") }
        if doc.route == Route.none { check("\(name) route none 时 proxy_host 为 null", doc.proxyHost == nil) }
        if doc.route == .router { check("\(name) 看路由器时有 proxy_host", !(doc.proxyHost ?? "").isEmpty) }
    }
    knownEnums(name, auditLive(doc))
    return doc
}

@discardableResult
func genericUsage(_ name: String, _ d: Data) -> UsageDoc? {
    guard let doc = decodeOrFail(UsageDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind usage", doc.kind == "usage", doc.kind ?? "nil")
    let rawAccounts = raw["accounts"] as? [[String: Any]] ?? []
    check("\(name) 账号都解码了", rawAccounts.count == doc.accounts.count)
    let keys = doc.accounts.compactMap(\.key)
    check("\(name) 账号键不重复", Set(keys).count == keys.count && keys.count == doc.accounts.count)
    for (i, u) in doc.accounts.enumerated() {
        usageEntryInvariants("\(name) [\(u.key ?? String(i))]", i < rawAccounts.count ? rawAccounts[i] : [:], u)
    }
    check("\(name) skipped_api_accounts 是字符串数组", (raw["skipped_api_accounts"] as? [Any])?.allSatisfy { $0 is String } ?? false)
    if name.contains("codex") {
        check("\(name) Codex 的输出带 tool: codex", doc.tool == .codex)
    }
    if name.contains("agy") {
        check("\(name) Antigravity 的输出带 tool: agy，额度在 quota_groups 里、没有用量窗口", doc.tool == .agy
              && doc.accounts.allSatisfy { $0.fiveHour == nil && $0.sevenDay == nil && $0.modelScoped.isEmpty })
    }
    check("\(name) 有 generated_epoch", isNumber(raw["generated_epoch"]))
    knownEnums(name, auditUsage(doc))
    return doc
}

@discardableResult
func genericCheck(_ name: String, _ d: Data) -> CheckDoc? {
    guard let doc = decodeOrFail(CheckDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind check", doc.kind == "check")
    check("\(name) generated_at 是数字", isNumber(raw["generated_at"]))
    check("\(name) route 是字符串或 null", isNull(raw["route"]) || raw["route"] is String)
    let rawAccounts = raw["accounts"] as? [[String: Any]] ?? []
    check("\(name) 账号都解码了", rawAccounts.count == doc.accounts.count)
    for (i, a) in doc.accounts.enumerated() {
        let ra = i < rawAccounts.count ? rawAccounts[i] : [:]
        check("\(name) \(a.key) 有 health", a.health != nil)
        let h = ra["health"] as? [String: Any]
        check("\(name) \(a.key) health 带 version、checked_at", !isNull(h?["version"]) && isNumber(h?["checked_at"]))
        healthWhy("\(name) \(a.key)", h, a.health)
    }
    check("\(name) shared_exit_ips 是字符串数组", (raw["shared_exit_ips"] as? [Any])?.allSatisfy { $0 is String } ?? false)
    knownEnums(name, auditCheck(doc))
    return doc
}

/// `cca [codex|agy] fingerprint --json`（PROTOCOL 3.6）：每个账号要么有结论、要么说了为什么没检测；结论里每个系列都有名字，像什么、把握只在比出来的时候有
@discardableResult
func genericFingerprint(_ name: String, _ d: Data) -> FingerprintDoc? {
    guard let doc = decodeOrFail(FingerprintDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind fingerprint", doc.kind == "fingerprint")
    let rawAccounts = raw["accounts"] as? [[String: Any]] ?? []
    // 都没检测（2 小时内检测过、正在检测……）、这台设备还没有参考数据时 data 是 null
    let checked = doc.accounts.contains { $0.result != nil }
    check("\(name) 有 generated_epoch；检测了的有参考数据的日期和模型数", isNumber(raw["generated_epoch"])
          && (doc.data.map { $0.builtAt != nil && ($0.models ?? 0) > 0 } ?? (!checked && isNull(raw["data"]))))
    check("\(name) 账号都解码了", rawAccounts.count == doc.accounts.count && !doc.accounts.isEmpty)
    for a in doc.accounts {
        check("\(name) \(a.key) 有结论和没检测的原因正好一个", (a.result == nil) != (a.skipped == nil))
        if let s = a.skipped { check("\(name) \(a.key) 没检测的原因有给人看的话", nonEmpty(s.text) != nil && !s.why.isEmpty) }
        for r in [a.result, a.last].compactMap({ $0 }) {
            check("\(name) \(a.key) 结论有检测的时间、至少一个系列", r.checkedEpoch != nil && !r.models.isEmpty)
            check("\(name) \(a.key) 每个系列都有名字，问了几道、有效几道说得通", r.models.allSatisfy { !$0.series.isEmpty && !$0.label.isEmpty && $0.valid <= $0.asked })
            check("\(name) \(a.key) 像什么、把握只在比出来的时候有", r.models.allSatisfy { $0.shownVerdict.compared || ($0.like == nil && $0.confidence == nil && $0.top == nil) })
            check("\(name) \(a.key) 比例、阈值只在比出来的时候有；有比例的照阈值下结论（够阈值的正常，不够的疑似降智或和要的不一样）",
                  r.models.allSatisfy { m in
                      guard let p = m.sharePercent, let t = m.threshold else { return m.shownVerdict.compared || (m.share == nil && m.threshold == nil) }
                      return p >= t ? m.shownVerdict == .ok : [.downgraded, .mismatch].contains(m.shownVerdict)
                  })
        }
    }
    // 套餐不含、没有问的系列（not_in_plan，PROTOCOL 3.6）：一道都没问，账号用不了这个模型，说明里说是哪个套餐不含
    for (i, a) in doc.accounts.enumerated() {
        let ra = i < rawAccounts.count ? rawAccounts[i] : [:]
        for (r, rr) in [(a.result, ra["result"]), (a.last, ra["last"])] {
            guard let r, let rawModels = (rr as? [String: Any])?["models"] as? [[String: Any]] else { continue }
            for m in rawModels {
                guard let plan = m["not_in_plan"] as? String else { continue }
                let got = r.models.first { $0.series == m["series"] as? String }
                check("\(name) \(a.key) 套餐不含的 \(got?.label ?? "?")（not_in_plan）一道都没问，说账号用不了这个模型、是哪个套餐不含",
                      got.map { $0.asked == 0 && $0.shownVerdict == .unavailable && ($0.note ?? "").hasPrefix("\(plan) 套餐不含") } ?? false)
            }
        }
    }
    knownEnums(name, auditFingerprint(doc))
    return doc
}

/// 一个 Team 的代理中转（`config.relay` 的一项、`cca relay --json` 的 `teams[]`，PROTOCOL 2.5）：选的是列出来的中转或者网络直连，走 Cloudflare 的才有优选 IP，
/// 延迟是毫秒数或 null（连不上）
func relayTeamInvariants(_ label: String, _ t: RelayTeam, _ raw: [String: Any]) {
    let names = t.relays.map(\.name) + [RelayTeam.direct]
    check("\(label) 选的是列出来的中转或者 direct；中转的名字不重复", names.contains(raw["use"] as? String ?? "") && Set(names).count == names.count, "\(raw["use"] ?? "")")
    let nodes = (raw["relays"] as? [[String: Any]] ?? []).filter { nonEmpty($0["name"] as? String) != nil }
    for (r, n) in zip(nodes, t.relays) {
        let ips = r["ips"] as? [String], by = r["ips_by"] as? String
        check("\(label) \(n.name)：kind 是 proxy 或 cf，走 Cloudflare 的才有 ips；定过的有 ips_epoch 和 ips_by（test | hand）",
              ["proxy", "cf"].contains(r["kind"] as? String ?? "") && (ips != nil) == n.cf && n.ips == ips ?? []
              && (by == nil ? r["ips_epoch"] == nil : isNumber(r["ips_epoch"]) && ["test", "hand"].contains(by!)))
        if let each = r["ips_ms"] as? [String: Any] {
            check("\(label) \(n.name)：ips_ms 的 IP 都在 ips 里，值是数或 null", Set(each.keys).isSubset(of: ips ?? []) && each.values.allSatisfy { isNumber($0) || isNull($0) })
        }
    }
    let ms = nodes.map { $0["ms"] } + [raw["direct_ms"]] + (raw["nodes"] as? [[String: Any]] ?? []).map { $0["ms"] }
    check("\(label) 测过的延迟是毫秒数或 null", ms.compactMap { $0 }.allSatisfy { isNumber($0) || isNull($0) })
}

/// 同一边的几个 Team 都要经中转连同一个节点时（PROTOCOL 2.5）：共用着节点的 Team 才有 prefer，优先的只有一个；经别的 Team 连的在 shared 里，
/// 它就在那个 Team 的 nodes 里（一个节点只经一个 Team 的）
func relayRivalInvariants(_ label: String, _ teams: [RelayTeam], _ raw: [[String: Any]]) {
    for (t, r) in zip(teams, raw) {
        let shared = r["shared"] as? [[String: Any]]
        check("\(label) \(t.name)：prefer 是布尔；prefer_open 只写 true；shared 不空，每一项是 name、team；没有 prefer 时这两个也没有",
              (r["prefer"] == nil ? r["prefer_open"] == nil && r["shared"] == nil : isBool(r["prefer"]))
              && (r["prefer_open"] == nil || t.preferOpen) && (r["shared"] == nil || shared?.isEmpty == false && shared?.count == t.shared.count), "\(r)")
        check("\(label) \(t.name)：shared 里的经的是列出来的别的 Team（别的设备的 Team 是 null），在它的 nodes 里，不在自己的 nodes 里",
              t.shared.allSatisfy { s in
                  s.team != t.team && !t.nodes.contains { $0.name == s.name }
                      && (s.team == nil || teams.count == 1 || teams.contains { $0.team == s.team && $0.prefer != nil && $0.nodes.contains { $0.name == s.name } })
              }, "\(t.shared)")
    }
    let rivals = teams.filter { $0.prefer != nil }
    if rivals.count > 1 {
        let far = rivals.contains { $0.shared.contains { $0.team == nil } }, first = rivals.filter { $0.prefer == true }.count
        check("\(label)：优先的只有一个 Team（别的设备的 Team 排在前面时可以没有）；共用着节点的总有一个没轮到",
              (first == 1 || far && first == 0) && rivals.contains { !$0.shared.isEmpty })
    }
}

/// `cca relay [test] --json`（PROTOCOL 2.5）
@discardableResult
func genericRelay(_ name: String, _ d: Data) -> RelayDoc? {
    guard let doc = decodeOrFail(RelayDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    let teams = raw["teams"] as? [[String: Any]] ?? []
    check("\(name) version 1，kind relay，place 是 router 或 local，running 是布尔", (raw["version"] as? Int) == 1 && raw["kind"] as? String == "relay"
          && doc.place != nil && isBool(raw["running"]))
    check("\(name) 各个 Team 都解码了", teams.count == doc.teams.count)
    for (t, r) in zip(doc.teams, teams) {
        relayTeamInvariants("\(name) \(t.name)", t, r)
        check("\(name) \(t.name) 有 now：内核里现在用的（列出来的中转、direct），问不到是 null；没在运行时没有延迟",
              (isNull(r["now"]) || t.relays.contains { $0.name == t.now } || t.now == RelayTeam.direct)
              && (doc.running || (t.now == nil && t.directDelay == nil && t.relays.allSatisfy { $0.delay == nil })))
    }
    relayRivalInvariants(name, doc.teams, teams)
    return doc
}

@discardableResult
func genericReset(_ name: String, _ d: Data) -> ResetDoc? {
    guard let doc = decodeOrFail(ResetDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind reset", doc.kind == "reset")
    check("\(name) 有 generated_epoch", isNumber(raw["generated_epoch"]))
    check("\(name) key、message 不为空", !(doc.key ?? "").isEmpty && !(doc.message ?? "").isEmpty)
    check("\(name) outcome 是重置成了的几种（没有重置机会时 cca 不输出文档）",
          doc.outcome.map { [.reset, .alreadyRedeemed, .nothingToReset].contains($0) } ?? false, doc.outcome?.rawValue ?? "nil")
    if let ru = raw["usage"] as? [String: Any] {
        usageEntryInvariants("\(name) usage", ru, doc.usage)
        let rc = ru["reset_credits"] as? [String: Any] ?? [:]
        let credits = rc["credits"] as? [[String: Any]] ?? []
        check("\(name) 每一次重置机会都有 expires_epoch（数字或 null）", credits.allSatisfy { isNumber($0["expires_epoch"]) || isNull($0["expires_epoch"]) })
        check("\(name) cca 给了最早过期的 next_expires_epoch（数字或 null）", rc.keys.contains("next_expires_epoch")
              && (isNumber(rc["next_expires_epoch"]) || isNull(rc["next_expires_epoch"])))
    }
    let a = EnumAudit()
    a.add("tool", doc.tool)
    a.add("outcome", doc.outcome)
    a.usage("usage", doc.usage)
    knownEnums(name, a.unknown)
    return doc
}

/// `devices KEY --json`（PROTOCOL 3.4）：账号连着的设备，时间是 *_epoch，这台 Mac 排第一。
@discardableResult
func genericDevices(_ name: String, _ d: Data) -> DevicesDoc? {
    guard let doc = decodeOrFail(DevicesDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind devices", doc.kind == "devices")
    check("\(name) generated_epoch 是数字", isNumber(raw["generated_epoch"]))
    let rawAccounts = raw["accounts"] as? [[String: Any]] ?? []
    check("\(name) 账号都解码了", rawAccounts.count == doc.accounts.count)
    for (i, a) in doc.accounts.enumerated() {
        let rd = (i < rawAccounts.count ? rawAccounts[i]["devices"] as? [[String: Any]] : nil) ?? []
        check("\(name) \(a.key) 的设备都解码了", rd.count == a.devices.count)
        check("\(name) \(a.key) 这台 Mac 排第一", a.devices.dropFirst().allSatisfy { !$0.isMe })
        if raw["hubs"] != nil {
            check("\(name) \(a.key) 问的那台服务器在 hubs 里（Team 的照编号认）", a.hub == nil || doc.hubs.contains { $0.kind == a.hub && $0.team == a.team })
        }
        for (j, dev) in a.devices.enumerated() {
            let r = j < rd.count ? rd[j] : [:]
            check("\(name) \(dev.name) 的时间是数字或 null", ["since_epoch", "last_active_epoch", "last_used_epoch", "seen_epoch"]
                .allSatisfy { isNull(r[$0]) || isNumber(r[$0]) })
            check("\(name) \(dev.name) 开着会话的才有开始时间", dev.state == .none || dev.state == .offline || dev.sinceEpoch != nil)
        }
    }
    if let rh = raw["hubs"] {
        check("\(name) hubs 都解码了，每类最多一台（Team 的照编号算）", (rh as? [Any])?.count == doc.hubs.count
              && Set(doc.hubs.map { $0.kind.rawValue + "/" + ($0.team ?? "") }).count == doc.hubs.count)
    }
    knownEnums(name, auditDevices(doc))
    return doc
}

/// `remote list --json`（PROTOCOL 9.1）：可以接入的会话、配对过的机器；没问到服务器的原因在 errors 里。
@discardableResult
func genericRemote(_ name: String, _ d: Data) -> RemoteDoc? {
    guard let doc = decodeOrFail(RemoteDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind remote", doc.kind == "remote")
    check("\(name) generated_epoch 是数字", isNumber(raw["generated_epoch"]))
    check("\(name) enabled 是布尔", raw["enabled"] is Bool)
    let relay = raw["relay"] as? [String: Any]
    check("\(name) relay.available 是布尔，用不了时有原因", relay?["available"] is Bool && (doc.relayAvailable || nonEmpty(doc.relayMessage) != nil))
    if let rh = relay?["hubs"] {
        // 3.6.0 起只有各个 Team 的服务器（维护者的那一台去掉了：没有 team 的解不出来）
        check("\(name) relay.hubs 都解码了：都是某个 Team 的（编号 32 个十六进制字符、不重复）", (rh as? [Any])?.count == doc.relayHubs.count
              && doc.relayHubs.allSatisfy { $0.team.count == 32 && $0.team.allSatisfy(\.isHexDigit) } && Set(doc.relayHubs.map(\.team)).count == doc.relayHubs.count)
    }
    let rawSessions = raw["sessions"] as? [[String: Any]] ?? [], rawPeers = raw["peers"] as? [[String: Any]] ?? []
    check("\(name) 会话、配对过的机器、原因都解码了", rawSessions.count == doc.sessions.count && rawPeers.count == doc.peers.count
          && (raw["errors"] as? [[String: Any]])?.count == doc.errors.count)
    check("\(name) 会话的 id 是 32 个十六进制字符、不重复，short 是它的前 8 位",
          doc.sessions.allSatisfy { $0.id.count == 32 && $0.id.allSatisfy(\.isHexDigit) && $0.short == String($0.id.prefix(8)) }
          && Set(doc.sessions.map(\.id)).count == doc.sessions.count)
    check("\(name) 配对的 id 是 32 个十六进制字符、不重复", doc.peers.allSatisfy { $0.id.count == 32 && $0.id.allSatisfy(\.isHexDigit) }
          && Set(doc.peers.map(\.id)).count == doc.peers.count)
    for (i, s) in doc.sessions.enumerated() {
        let r = i < rawSessions.count ? rawSessions[i] : [:]
        check("\(name) \(s.short) 的 since_epoch 是数字或 null、viewers 是数字", (isNull(r["since_epoch"]) || isNumber(r["since_epoch"])) && isNumber(r["viewers"]))
        if s.isLocal {
            check("\(name) \(s.short) 这台 Mac 上的：没有 peer、machine，知道启动它的终端在不在，能看和操作",
                  isNull(r["peer"]) && isNull(r["machine"]) && r["local_terminal"] is Bool && s.access == .control && s.state != .offline)
        } else {
            // 别人共享给这台 Mac 的（9.7）不是经配对看到的：peer 是共享的编号
            check("\(name) \(s.short) 别的机器上的：peer 是配对过的机器（共享来的是共享的编号），有机器名，不知道那边的终端，账号只有短名字（没有邮箱）",
                  (s.shared.map { $0.id == s.peer } ?? doc.peers.contains { $0.id == s.peer }) && nonEmpty(s.machine) != nil && isNull(r["local_terminal"]) && s.state != .busy
                  && !s.name.contains("@"))
        }
        if let c = r["can_share"] {
            // 会话共享（9.7）：共享得了、共享给了谁只有这台 Mac 上的会话有；给链接的、打开链接来的只能看
            check("\(name) \(s.short) 的 can_share 是布尔、shares 是数组，别的机器上的共享不了、没有共享给谁", isBool(c) && (r["shares"] as? [Any])?.count == s.shares.count
                  && (s.isLocal || ((c as? Bool) == false && s.shares.isEmpty)))
            genericShares("\(name) \(s.short)", r["shares"])
            if let x = r["shared"], !isNull(x) {
                check("\(name) \(s.short) 是共享来的：编号 32 个十六进制字符，怎么来的认识，到什么时候是数字或 null；打开链接来的只能看、不是哪个 Team 的", !s.isLocal
                      && s.shared.map { $0.id.count == 32 && $0.id.allSatisfy(\.isHexDigit) && $0.kind.isKnown } == true
                      && { let u = (x as? [String: Any])?["until_epoch"]; return isNull(u) || isNumber(u) }()
                      && (s.shared?.kind != .link || (r["access"] as? String == "view" && isNull(r["team"]))))
            }
        }
        check("\(name) \(s.short) 的 access 是 control 或 view", s.access == .control || s.access == .view)
        if let sw = r["swarm"], !isNull(sw) {
            // 多账号协作（9.1）：领队没有名字、没有 turn；队员有名字和这一轮（状态、时间、额度用完没有、退出码）
            let turn = r["turn"] as? [String: Any]
            check("\(name) \(s.short) 在协作里：编号是 16 个十六进制字符，领队没有名字和 turn，队员有名字和 turn（state、at_epoch、limit、code）",
                  s.swarm.map { tag in
                      tag.isLead ? tag.name == nil && isNull(r["turn"])
                          : tag.name != nil && s.turn != nil && turn?["state"] is String && isNumber(turn?["at_epoch"]) && turn?["limit"] is Bool
                          && (isNull(turn?["code"]) || isNumber(turn?["code"]))
                  } == true)
        } else {
            check("\(name) \(s.short) 不在协作里：没有 turn", r["turn"] == nil || isNull(r["turn"]))
        }
        if let t = r["team"], !isNull(t) {
            // 会话属于哪个 Team：别的机器上的就是经它看到的那个配对记在的那一台
            check("\(name) \(s.short) 的 team 是 Team 的编号\(s.isLocal ? "" : "，和它的配对记在同一台上")", s.team?.count == 32
                  && (s.isLocal || doc.peers.first { $0.id == s.peer }?.team == nil || doc.peers.first { $0.id == s.peer }?.team == s.team))
        }
    }
    for (i, p) in doc.peers.enumerated() {
        let r = i < rawPeers.count ? rawPeers[i] : [:]
        check("\(name) \(p.short) 有名字，shown 是布尔，paired_epoch 是数字或 null",
              !p.name.isEmpty && r["shown"] is Bool && (isNull(r["paired_epoch"]) || isNumber(r["paired_epoch"])))
        if r["team"] != nil {
            // 3.6.0 起配对都记在某个 Team 的服务器上（以前经维护者的服务器配的，cca 读配对表时去掉了）
            check("\(name) \(p.short) 记在某个 Team 的服务器上", p.team?.count == 32)
        }
        if let l = r["launch"] {
            // 远程启动（9.4）：能看和操作的才开得了（3.7.6 只给手机，之后配对过的电脑也行）
            check("\(name) \(p.short) 的 launch 是布尔，开着的能看和操作", isBool(l) && (!p.launch || p.incoming == .control))
        }
        if let g = r["manage"] {
            // 远程管理（9.2）：只给手机，能看和操作的才开得了
            check("\(name) \(p.short) 的 manage 是布尔，开着的是能看和操作的手机", isBool(g) && (!p.manage || (p.incoming == .control && p.web)))
        }
        if let g = r["resume"] {
            // 续接会话（9.1）：能看和操作的手机都能（4.2.6、4.2.7 要另外打开；App 不读它）
            check("\(name) \(p.short) 的 resume 是布尔：能看和操作的手机是 true，别的是 false", (g as? Bool) == (p.incoming == .control && p.web))
        }
    }
    if let l = raw["launcher"] as? [String: Any] {
        check("\(name) launcher：running 是布尔，模板个数是数字，能远程启动的就是 launch 开着的那几台",
              isBool(l["running"]) && wholeCount(l["templates"]) && doc.launcher?.peers == doc.peers.filter(\.launch).count)
    }
    if let rl = raw["peer_launchers"] {
        // 别的机器上允许这台 Mac 远程启动的（9.1、9.5）：一个配对一个，不算会话；模板的编号 8 个、摘要 16 个十六进制字符
        let hex = { (s: String, n: Int) in s.count == n && s.allSatisfy { $0.isHexDigit && !$0.isUppercase } }
        let ls = doc.peerLaunchers
        check("\(name) peer_launchers 都解码了：编号 32 个十六进制字符，是配对过的机器（一台一个），不是会话", (rl as? [Any])?.count == ls.count
              && ls.allSatisfy { l in hex(l.id, 32) && doc.peers.contains { $0.id == l.peer } && nonEmpty(l.machine) != nil }
              && Set(ls.map(\.peer)).count == ls.count && ls.allSatisfy { l in !doc.sessions.contains { $0.id == l.id } })
        let rows = rl as? [[String: Any]] ?? []
        for l in ls {
            check("\(name) peer_launchers[\(l.machine)]：state 是 ok 或 offline，more 不是负的，模板的编号、摘要对、编号不重复，有名字",
                  (l.state == .ok || l.state == .offline) && l.more >= 0 && l.templates.allSatisfy { hex($0.id, 8) && hex($0.digest, 16) && !$0.name.isEmpty }
                  && Set(l.templates.map(\.id)).count == l.templates.count)
            // pick（4.2.8 起：启动时要挑一个项目）：要挑的文件夹那一栏是给人看的一句话，不是路径
            let rt = rows.first { $0["id"] as? String == l.id }?["templates"] as? [[String: Any]] ?? []
            check("\(name) peer_launchers[\(l.machine)] 的模板：pick 是布尔（旧版 cca 没有），要挑的 dir 不是路径",
                  rt.allSatisfy { $0["pick"] == nil || isBool($0["pick"]) } && l.templates.allSatisfy { !$0.pick || !($0.dir.hasPrefix("/") || $0.dir.hasPrefix("~")) })
            // accounts（3.7.10 起：起会话时挑的账号）：那台机器上的 cca 是旧版时是 null
            let ra = rows.first { $0["id"] as? String == l.id }?["accounts"]
            if let accts = l.accounts {
                check("\(name) peer_launchers[\(l.machine)].accounts 都解码了：编号 16 个十六进制字符、不重复，有名字",
                      (ra as? [Any])?.count == accts.count && accts.allSatisfy { hex($0.id, 16) && !$0.name.isEmpty && !$0.hostName.isEmpty }
                      && Set(accts.map(\.id)).count == accts.count)
            } else {
                check("\(name) peer_launchers[\(l.machine)] 没有能挑的账号（旧版的 cca）：accounts 是 null", ra == nil || isNull(ra))
            }
            // reviews（4.1.28 起：起会话时能打开并行评审的工具，各由哪种工具评审）：那台机器上的 cca 是旧版时是 null
            let rr = rows.first { $0["id"] as? String == l.id }?["reviews"]
            if let rv = l.reviews {
                check("\(name) peer_launchers[\(l.machine)].reviews 都认识：评审是另外两种工具的", (rr as? [String: Any])?.count == rv.count)
            } else {
                check("\(name) peer_launchers[\(l.machine)] 打不开并行评审（旧版的 cca）：reviews 是 null", rr == nil || isNull(rr))
            }
        }
    }
    check("\(name) 用不了中转时不列别的机器上的会话（别人用链接共享的不用这台 Mac 在哪个 Team 里）",
          doc.relayAvailable || doc.sessions.allSatisfy { $0.isLocal || $0.shared?.kind == .link })
    knownEnums(name, auditRemote(doc))
    return doc
}

/// `cca remote projects <配对的 id> --json`（PROTOCOL 9.5）：至少一个授权目录，都不重复；能挑的都在哪个授权目录里、不重复，授权目录本身也在里面；
/// 最近用过的不多过列出来的
func genericRemoteProjects(_ name: String, _ d: Data) {
    guard let doc = decodeOrFail(RemoteProjectsDoc.self, name, d) else { return }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1、kind remote_projects，哪个配对、机器的名字", doc.version == 1 && doc.kind == "remote_projects"
          && (raw["peer"] as? String)?.count == 32 && nonEmpty(raw["machine"] as? String) != nil)
    check("\(name) roots、dirs 都是路径（主目录写成 ~），不重复，都解码了", (doc.roots + doc.dirs).allSatisfy { $0.hasPrefix("/") || $0 == "~" || $0.hasPrefix("~/") }
          && raw["roots"] is [String] && raw["dirs"] is [String] && Set(doc.roots).count == doc.roots.count && Set(doc.dirs).count == doc.dirs.count
          && (raw["dirs"] as? [String])?.count == doc.dirs.count)
    check("\(name) recent、more 是个数，partial 是布尔", wholeCount(raw["recent"]) && doc.recent == raw["recent"] as? Int && wholeCount(raw["more"]) && isBool(raw["partial"]))
    let groups = doc.groups()
    check("\(name) 能挑的都在哪个授权目录里；没有列不下的时候授权目录本身都在里面", !doc.roots.isEmpty && !groups.contains { $0.root == "" }
          && groups.reduce(0) { $0 + $1.dirs.count } == doc.dirs.count && (doc.more > 0 || Set(doc.roots).isSubset(of: doc.dirs)), "\(groups)")
}

/// `cca remote template list --json`（PROTOCOL 9.4）：模板的编号是 8 个十六进制字符、不重复，名字不空不重复，文件夹是绝对路径（空的是启动时挑），
/// 参数都是字符串、拼成的那一行（`args_line`）有参数才不空；账号不在模板里（3.7.10 起），给 3.7.9 及以前的 App 看的 `account`、`account_key`、
/// `account_name` 照旧有；启动器的模板个数就是列出来的这几个
@discardableResult
func genericRemoteTemplates(_ name: String, _ d: Data) -> RemoteTemplatesDoc? {
    guard let doc = decodeOrFail(RemoteTemplatesDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind remote_templates", doc.kind == "remote_templates")
    let rows = raw["templates"] as? [[String: Any]] ?? []
    check("\(name) 模板都解码了", raw["templates"] is [Any] && rows.count == doc.templates.count)
    check("\(name) 编号是 8 个十六进制字符、不重复", doc.templates.allSatisfy { $0.id.count == 8 && $0.id.allSatisfy(\.isHexDigit) }
          && Set(doc.templates.map(\.id)).count == doc.templates.count)
    check("\(name) 名字不空、不重复", doc.templates.allSatisfy { !$0.name.isEmpty } && Set(doc.templates.map(\.name)).count == doc.templates.count)
    for (i, t) in doc.templates.enumerated() {
        let r = i < rows.count ? rows[i] : [:]
        check("\(name) \(t.id) 文件夹是绝对路径，或者空的（启动时挑）；没有授权目录、文件夹不在了各是各的原因", (t.dir.isEmpty || t.dir.hasPrefix("/"))
              && (t.problem != .noRoots || t.dir.isEmpty) && (t.problem != .noDir || !t.dir.isEmpty), "\(t.dir) \(String(describing: t.problem))")
        check("\(name) \(t.id) 的参数都是字符串，line 是布尔，problem 是 null 或字符串", (r["args"] as? [Any])?.count == t.args.count && r["args"] is [String]
              && isBool(r["line"]) && (isNull(r["problem"]) || r["problem"] is String))
        check("\(name) \(t.id) 给 3.7.9 及以前的 App 看的：account 是字符串，account_key、account_name 是 null 或字符串（3.7.9 及以前的 App 读不到 account_key 就让人重选账号）",
              r["account"] is String && r.keys.contains("account_key") && (isNull(r["account_key"]) || r["account_key"] is String)
              && r.keys.contains("account_name") && (isNull(r["account_name"]) || r["account_name"] is String))
        check("\(name) \(t.id) 的 args_line 是字符串，有参数才不空", r["args_line"] is String && t.argsLine.isEmpty == t.args.isEmpty, t.argsLine)
        if let h = r["digest"] {
            check("\(name) \(t.id) 的摘要是 16 个十六进制字符", (h as? String).map { $0.count == 16 && $0.allSatisfy(\.isHexDigit) } == true)
        }
        // 另外设的模型、思考强度、快速模式（3.9.5 起；没有这几项的是旧版 cca）：没设是 null，设了的在这个工具能挑的里面
        if r.keys.contains("model") || r.keys.contains("effort") || r.keys.contains("fast") {
            check("\(name) \(t.id) 的 model、effort 是 null 或不空的字符串，fast 是 null 或布尔",
                  (isNull(r["model"]) || (r["model"] as? String)?.isEmpty == false) && (isNull(r["effort"]) || (r["effort"] as? String)?.isEmpty == false)
                  && (isNull(r["fast"]) || isBool(r["fast"])))
            if let tool = t.tool, let c = doc.choices(tool) {
                check("\(name) \(t.id) 的思考强度是这个工具的一档，快速模式只有有它的工具才设",
                      (t.effort.map { c.efforts.contains($0) } ?? true) && (t.fast == nil || c.fast), "\(t.effort ?? "-") \(String(describing: t.fast))")
            }
        }
    }
    if let c = raw["choices"] as? [String: Any] {
        check("\(name) choices：三种工具都有，常用的模型、思考强度是字符串的列表，fast 是布尔",
              ToolID.allKnown.allSatisfy { c[$0.rawValue] != nil } && c.values.allSatisfy { v in
                  let o = v as? [String: Any] ?? [:]
                  return o["models"] is [String] && (o["efforts"] as? [String])?.isEmpty == false && isBool(o["fast"])
              })
    } else {
        check("\(name) choices 没有（旧版 cca）或是对象", raw["choices"] == nil || isNull(raw["choices"]))
    }
    if let ds = raw["dirs"] as? [[String: Any]] {
        // 授权目录（4.2.8 起）：一个都不在时，没写文件夹的模板用不了
        check("\(name) dirs：绝对路径、不重复，exists 是布尔", ds.count == doc.dirs.count && doc.dirs.allSatisfy { $0.path.hasPrefix("/") }
              && Set(doc.dirs.map(\.path)).count == doc.dirs.count && ds.allSatisfy { isBool($0["exists"]) })
        check("\(name) no_roots：没写文件夹、又没有授权目录的才是", doc.templates.allSatisfy { $0.problem != .noRoots || !doc.dirs.contains(where: \.exists) })
    } else {
        check("\(name) dirs 没有（旧版 cca）或是数组", raw["dirs"] == nil)
    }
    // 模板不分 Team：3.7.12～3.9.0 的 cca 给的 teams、team、team_name，现在的总是 null（App 不读）
    check("\(name) teams 是 null（模板不分 Team）", isNull(raw["teams"]) || raw["teams"] == nil)
    check("\(name) 模板的 team、team_name 是 null", rows.allSatisfy { (isNull($0["team"]) || $0["team"] == nil) && (isNull($0["team_name"]) || $0["team_name"] == nil) })
    if let l = raw["launcher"] as? [String: Any] {
        check("\(name) launcher：running 是布尔，模板个数就是列出来的这几个，手机的台数是数字",
              isBool(l["running"]) && (l["templates"] == nil || doc.launcher?.templates == doc.templates.count) && wholeCount(l["peers"]))
    } else {
        check("\(name) 有 launcher", false)
    }
    knownEnums(name, auditRemoteTemplates(doc))
    return doc
}

@discardableResult
func genericMailList(_ name: String, _ d: Data) -> MailListDoc? {
    guard let doc = decodeOrFail(MailListDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind mail-list", doc.kind == "mail-list")
    check("\(name) generated_at 是数字", isNumber(raw["generated_at"]))
    let rawRows = raw["rows"] as? [[String: Any]] ?? []
    check("\(name) 有 error 时 rows 空", doc.error == nil || doc.rows.isEmpty)
    check("\(name) 行都解码了", rawRows.count == doc.rows.count)
    for row in doc.rows {
        // 通过核对的才有句柄和链接样子；没通过的说原因
        if row.verdict.ok {
            check("\(name) 通过核对的没有 why", row.verdict.why == nil)
        } else {
            check("\(name) 没通过核对的有原因", nonEmpty(row.verdict.whyText) != nil && nonEmpty(row.verdict.why) != nil)
            check("\(name) 没通过核对的不能打开、没有句柄", !row.openable && row.msg == nil)
        }
        // openable 必有句柄；句柄才是回传给 cca 的东西
        check("\(name) openable 的有句柄", !row.openable || row.msg != nil)
        // via（PROTOCOL 2.4）：nil = 发件方直签（安全）；"forwarder" = 经可信中转认的（不安全），只会落在能打开、通过核对的行上
        check("\(name) via 是 forwarder 或缺省", row.via == nil || row.via == "forwarder")
        // gives（cca 3.8.1 起）：link（登录链接）| code（验证码：样子只说几位数字）| 缺省
        check("\(name) gives 是 link / code / 缺省", row.gives == nil || row.gives == "link" || row.gives == "code")
        if row.givesCode, let shape = row.linkShape {
            check("\(name) 验证码的样子只说几位数字", shape.range(of: #"^验证码，[6-8] 位数字（不显示）$"#, options: .regularExpression) != nil, shape)
        }
        if row.viaForwarder {
            check("\(name) 经可信中转的行通过核对、可打开", row.verdict.ok && row.openable)
        }
        // 绝不含真链接：只有 link_shape 这一个和链接有关的字段
        let r = rawRows.first { ($0["got_epoch"] as? NSNumber)?.doubleValue == row.gotEpoch }
        check("\(name) 行里只有 link_shape、没有真链接、验证码的字段", r == nil || (r!["link"] == nil && r!["url"] == nil && r!["magic_link"] == nil && r!["code"] == nil))
        check("\(name) via 字段是 forwarder / null / 缺省", r == nil || r!["via"] == nil || isNull(r!["via"]) || (r!["via"] as? String) == "forwarder")
    }
    return doc
}

@discardableResult
func genericUpdate(_ name: String, _ d: Data) -> UpdateDoc? {
    guard let doc = decodeOrFail(UpdateDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind update", doc.kind == "update")
    check("\(name) 有 generated_epoch", isNumber(raw["generated_epoch"]))
    check("\(name) cca_version、latest 是版本号", AppVersion(doc.ccaVersion ?? "") != nil && AppVersion(doc.latest ?? "") != nil,
          "\(doc.ccaVersion ?? "nil") \(doc.latest ?? "nil")")
    check("\(name) available 是布尔", isBool(raw["available"]))
    check("\(name) source 是 releases 或 latest（latest 时没有更新说明）", doc.source == .releases || (doc.source == .latest && doc.notes == nil))
    if let c = doc.ccaVersion.flatMap(AppVersion.init), let l = doc.latest.flatMap(AppVersion.init) {
        check("\(name) available 和版本号的先后一致（同号的测试版比正式版旧）", doc.available == (l > c))
    }
    check("\(name) 测试版的 channel 是 beta，正式版是 stable",
          doc.channel == ((AppVersion(doc.ccaVersion ?? "")?.isBeta ?? false) ? .beta : .stable))
    if let v = raw["edition"] {   // cca 3.8.13 起（PROTOCOL 5.1）：私有版只看私有版，公开版只看公开版
        let cur = AppVersion(doc.ccaVersion ?? ""), latest = AppVersion(doc.latest ?? "")
        check("\(name) edition 和现在的版本一致，latest 是同一种的",
              (v as? String) == ((cur?.isPrivate ?? false) ? "private" : "public") && latest?.isPrivate == cur?.isPrivate, "\(v)")
    }
    check("\(name) notes、url、published_epoch 是字符串 / 数字或 null",
          (isNull(raw["notes"]) || raw["notes"] is String) && (isNull(raw["url"]) || raw["url"] is String)
          && (isNull(raw["published_epoch"]) || isNumber(raw["published_epoch"])))
    let a = EnumAudit()
    a.add("channel", doc.channel)
    a.add("source", doc.source)
    knownEnums(name, a.unknown)
    return doc
}

@discardableResult
func genericEvents(_ name: String, _ d: Data) -> [CcaEvent] {
    let lines = String(decoding: d, as: UTF8.self).split(separator: "\n", omittingEmptySubsequences: true).map(String.init)
        .filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
    check("\(name) 不是空的", !lines.isEmpty)
    var evs: [CcaEvent] = []
    for (i, line) in lines.enumerated() {
        let ln = "\(name):\(i + 1)"
        let raw = jsonObject(Data(line.utf8)) as? [String: Any]
        check("\(ln) 是 JSON 对象", raw != nil)
        check("\(ln) v = 1", (raw?["v"] as? NSNumber)?.intValue == 1)
        check("\(ln) 有 ev", !((raw?["ev"] as? String) ?? "").isEmpty)
        guard let e = EventLog.parseLine(Data(line.utf8)) else {
            check("\(ln) 能解析", false)
            continue
        }
        evs.append(e)
        switch e {
        case .consent(let c):
            let item = raw?["item"] as? String ?? "", scope = raw?["scope"] as? String ?? ""
            check("\(ln) consent 的 grant 是 item:scope", c.grant == (scope.isEmpty ? item : "\(item):\(scope)"), c.grant)
            check("\(ln) consent 有 title、question", !c.title.isEmpty && !c.question.isEmpty)
            let def = raw?["default"] as? String
            check("\(ln) consent 的 default 是 yes / no", def == "yes" || def == "no", def ?? "nil")
            check("\(ln) consent 的 severity 是字符串", raw?["severity"] is String)
        case .terminal(let t):
            check("\(ln) terminal 的 argv 不为空", !t.argv.isEmpty && (raw?["argv"] as? [Any])?.allSatisfy { $0 is String } == true)
            check("\(ln) terminal 有 display", !((raw?["display"] as? String) ?? "").isEmpty)
            check("\(ln) terminal 有 code", !((raw?["code"] as? String) ?? "").isEmpty)
        case .fail(let f):
            check("\(ln) fail 有 code", !((raw?["code"] as? String) ?? "").isEmpty)
            check("\(ln) fail 有 message", !f.message.isEmpty)
        case .result(let r):
            check("\(ln) result 有 code", !r.code.rawValue.isEmpty)
        case .step(let s):
            check("\(ln) step 有 code", !s.code.rawValue.isEmpty)
        case .ask(let q):
            check("\(ln) ask 有序号和题号", q.seq > 0 && !q.q.isEmpty, q.q)
            check("\(ln) ask 的字段 App 都能显示", q.isDisplayable)
            check("\(ln) 同一页的字段 id 不重复", Set(q.fields.map(\.id)).count == q.fields.count)
            check("\(ln) 密文字段不带默认值和旧值", q.fields.allSatisfy { $0.kind != .secret || ($0.defaultValue.isEmpty && $0.value.isEmpty) })
        case .screen(let s):
            check("\(ln) screen 的画面只在本机，看不了时没有地址", s.why == nil ? [s.ws, s.web].allSatisfy { $0?.contains("://127.0.0.1:") != false } : s.ws == nil && s.web == nil)
        case .other:
            break
        }
    }
    check("\(name) 整份解析和逐行一致", EventLog.parse(d) == evs)
    knownEnums(name, auditEvents(evs))
    return evs
}

// MARK: 容错（两种模式都跑：改动文档后照样解码）

/// 给每个对象加不认识的字段（can_why、hello 的 tools 是字典：键就是数据，不往里加）。
/// 键是数据（邮箱、工具名）的那几个对象：往里塞一个键就成了一条数据，不塞（连它里面的也不塞）。只认值是对象的：别处同名的数组照塞
private let dataKeyedObjects: Set<String> = ["accounts", "aliases", "tool_aliases", "grants", "account_gmail", "choices",
                                             "browser_profiles", "browser_configs", "idle_profiles",
                                             "devices"]   // team devices 的 ios_login.devices：邮箱 → 设备名

func injectUnknown(_ x: Any, parentKey: String? = nil, inData: Bool = false) -> Any {
    if var d = x as? [String: Any] {
        for (k, v) in d { d[k] = injectUnknown(v, parentKey: k, inData: inData || (dataKeyedObjects.contains(k) && v is [String: Any])) }
        if parentKey != "can_why" && parentKey != "tools" && !inData {
            d["zz_unknown_object"] = ["nested": [1, 2.5, "x", NSNull()] as [Any], "flag": true] as [String: Any]
            d["zz_unknown_text"] = "future"
        }
        return d
    }
    if let a = x as? [Any] { return a.map { injectUnknown($0, parentKey: parentKey == "tools" ? "tool" : nil, inData: inData) } }
    return x
}

private let enumKeys: Set<String> = ["login", "source", "error_code", "result", "state", "sync", "local_sync", "route", "route_pref",
                                     "client", "backend", "dns", "webrtc", "severity", "default", "item", "plan_tier", "basis", "problem"]

/// 把枚举字段换成不认识的值（顶层的 kind 不动）。
func futureEnums(_ x: Any, depth: Int = 0) -> Any {
    if var d = x as? [String: Any] {
        for (k, v) in d {
            if v is String && (enumKeys.contains(k) || (depth > 0 && (k == "kind" || k == "code"))) {
                d[k] = "zz_future_value"
            } else {
                d[k] = futureEnums(v, depth: depth + 1)
            }
        }
        return d
    }
    if let a = x as? [Any] { return a.map { futureEnums($0, depth: depth + 1) } }
    return x
}

/// 类型不对的字段：数字字段给字符串，布尔字段给字符串，字符串字段给数字。
func wrongTypes(_ x: Any) -> Any {
    let numeric: Set<String> = ["port", "pid", "trust", "age_seconds", "utilization", "min_trust", "ssh_port", "availableCount",
                                "sessions", "since_epoch", "last_used_epoch", "seen_epoch", "left_percent", "from_epoch", "until_epoch",
                                "usd", "requests", "unpriced_requests", "weeks_usd", "days_usd", "synced_epoch", "average_usd", "files"]
    let boolean: Set<String> = ["stale", "pinned", "is_last", "running", "applies", "reset", "reachable", "hook", "cron", "listening", "saved",
                                "me", "revoked", "partial", "current", "first", "alias_locked", "alias_lock", "launch", "manage", "pick", "exists"]
    let text: Set<String> = ["plan", "plan_tier", "label", "message", "org", "trust_label", "balance", "error", "local_node", "selected",
                             "currency", "prices_date", "date"]
    if var d = x as? [String: Any] {
        for (k, v) in d {
            if v is [String: Any] || v is [Any] {   // 同一个名字的对象、数组（cost_total 的 me，设备的 me 是布尔；远程会话的 sessions 是数组，cli 的是个数）不是这里说的字段
                d[k] = wrongTypes(v)
            } else if numeric.contains(k) {
                d[k] = "abc"
            } else if boolean.contains(k) {
                d[k] = "yes"
            } else if text.contains(k) {
                d[k] = 42
            } else {
                d[k] = wrongTypes(v)
            }
        }
        return d
    }
    if let a = x as? [Any] { return a.map(wrongTypes) }
    return x
}

/// 文本层面把整数写成浮点数（7901 → 7901.0）、把 .0 结尾的浮点数写成整数（字符串里的不动）。
func flipNumbers(_ text: String) -> String {
    var out = ""
    var i = text.startIndex
    var inString = false
    while i < text.endIndex {
        let c = text[i]
        if inString {
            out.append(c)
            if c == "\\" {
                i = text.index(after: i)
                if i < text.endIndex { out.append(text[i]) }
            } else if c == "\"" {
                inString = false
            }
            i = text.index(after: i)
            continue
        }
        if c == "\"" {
            inString = true
            out.append(c)
            i = text.index(after: i)
            continue
        }
        if c == "-" || c.isNumber {
            var j = i
            while j < text.endIndex, "-+0123456789.eE".contains(text[j]) { j = text.index(after: j) }
            let tok = String(text[i..<j])
            if tok.range(of: #"^-?\d+\.0+$"#, options: .regularExpression) != nil {
                out += String(tok[..<tok.firstIndex(of: ".")!])
            } else if tok.range(of: #"^-?\d+$"#, options: .regularExpression) != nil {
                out += tok + ".0"
            } else {
                out += tok
            }
            i = j
            continue
        }
        out.append(c)
        i = text.index(after: i)
    }
    return out
}

func tolerance<T: CcaDocument & Equatable>(_ type: T.Type, _ name: String, _ d: Data, counts: (T) -> [Int]) {
    guard let orig = try? DocumentDecoder.decode(T.self, from: d), let obj = jsonObject(d) else { return }
    if let d1 = try? JSONSerialization.data(withJSONObject: injectUnknown(obj)) {
        let v1 = try? DocumentDecoder.decode(T.self, from: d1)
        check("\(name) 加了不认识的字段照样解码、结果不变", v1 == orig)
    }
    let v2 = try? DocumentDecoder.decode(T.self, from: Data(flipNumbers(String(decoding: d, as: UTF8.self)).utf8))
    check("\(name) 整数、浮点数互换结果不变", v2 == orig)
    if let d3 = try? JSONSerialization.data(withJSONObject: futureEnums(obj)) {
        let v3 = try? DocumentDecoder.decode(T.self, from: d3)
        check("\(name) 不认识的枚举值照样解码", v3 != nil)
        if let v3 { check("\(name) 不认识的枚举值不丢元素", counts(v3) == counts(orig), "\(counts(v3)) vs \(counts(orig))") }
    }
    if let d4 = try? JSONSerialization.data(withJSONObject: wrongTypes(obj)) {
        let v4 = try? DocumentDecoder.decode(T.self, from: d4)
        check("\(name) 类型不对的字段照样解码", v4 != nil)
        if let v4 { check("\(name) 类型不对的字段不丢元素", counts(v4) == counts(orig), "\(counts(v4)) vs \(counts(orig))") }
    }
}

func eventsTolerance(_ name: String, _ d: Data) {
    let orig = EventLog.parse(d)
    var lines = String(decoding: d, as: UTF8.self).split(separator: "\n").map(String.init)
    lines.insert("not json at all", at: 0)
    lines.append(#"{"v":1,"ev":"zz_future_event","code":"x","payload":{"a":[1,2]}}"#)
    lines.append(#"{"v":1,"ev":"step","code":"zz_future_step","extra":{"a":1}}"#)
    lines.append("{")
    lines.append("")
    let evs = EventLog.parse(Data(lines.joined(separator: "\n").utf8))
    check("\(name) 坏行跳过、新事件类型收成 other", evs.count == orig.count + 2 && Array(evs.prefix(orig.count)) == orig)
    check("\(name) 不认识的事件类型", evs.dropLast().last == .other("zz_future_event"))
    check("\(name) 不认识的 step code", evs.last?.step?.code.rawValue == "zz_future_step" && evs.last?.step?.code.isKnown == false)
    var same = true
    for line in String(decoding: d, as: UTF8.self).split(separator: "\n") {
        guard var obj = jsonObject(Data(line.utf8)) as? [String: Any] else { continue }
        let before = EventLog.parseLine(Data(line.utf8))
        obj["zz_unknown"] = ["x": 1]
        obj["zz_more"] = "future"
        let after = (try? JSONSerialization.data(withJSONObject: obj)).flatMap { EventLog.parseLine($0) }
        if before != after { same = false }
    }
    check("\(name) 事件加了不认识的字段结果不变", same)
}

func stateCounts(_ s: StateDoc) -> [Int] {
    let costs = s.tools.flatMap(\.accounts).compactMap(\.cost)
    var out: [Int] = [s.tools.count, s.routing?.slots.count ?? -1, s.routing?.nodes.count ?? -1, s.notices.count, s.errors.count]
    out += s.tools.map(\.accounts.count)
    out += [costs.count, costs.map(\.weeks.count).reduce(0, +), costs.map(\.days.count).reduce(0, +), costs.map(\.devices.count).reduce(0, +),
            s.costTotal?.all.days.count ?? -1, s.costTotal?.all.byTool.count ?? -1, s.costTotal?.me?.days.count ?? -1, s.costTotal?.me?.byTool.count ?? -1,
            costs.map { $0.models?.count ?? -1 }.reduce(0, +), s.costTotal?.all.models?.count ?? -1,
            s.costTotal?.unattributed?.cost?.devices.count ?? -1, s.costTotal?.unattributed?.unsynced.count ?? -1]
    out += sessionCounts(s)
    out += [s.tools.flatMap(\.accounts).reduce(0) { $0 + ($1.fingerprint?.models.count ?? 0) },
            s.cemetery?.buckets.count ?? -1, s.cemetery?.active.count ?? -1, s.cemetery?.tombs.count ?? -1, s.cemetery?.retired.count ?? -1]
    out += [s.cemetery?.stats.curve.count ?? -1, s.cemetery?.byPlan.count ?? -1, s.cemetery?.bySource.count ?? -1, s.cemetery?.teams.count ?? -1]
    let guards = s.tools.flatMap(\.accounts).compactMap(\.safeguard)
    out += [guards.count, guards.map(\.counts.total).reduce(0, +), guards.map(\.kinds.count).reduce(0, +), s.safeguard?.unattributed.total ?? -1]
    let actuals = s.tools.flatMap(\.accounts).compactMap(\.actualModels)
    out += [actuals.count, actuals.map(\.rows.count).reduce(0, +), s.actualModels?.unattributed?.rows.count ?? -1]
    return out
}

/// 实际模型（PROTOCOL 2.2 的 `actual_models`）：只有工具的 features.actual_models 为真的官方账号有；顶层的在有这个功能的工具启用着时才有；
/// 数字对得上，不一致的在前
func actualModelsInvariants(_ n: String, _ raw: [String: Any], _ doc: StateDoc, now: Double) {
    for t in doc.tools {
        for a in t.accounts {
            guard let m = a.actualModels else { continue }
            check("\(n) \(t.id.rawValue)/\(a.key)：工具有实际模型、是官方账号", t.features.actualModels && !a.isAPI)
            actualModelsBlock("\(n) \(t.id.rawValue)/\(a.key)", m, now: now)
        }
    }
    if isNull(raw["actual_models"]) { return }   // 折合金额用不了、没启用 Antigravity；旧版 cca 没有
    guard let top = doc.actualModels, let rt = raw["actual_models"] as? [String: Any] else {
        check("\(n) 解码", false)
        return
    }
    check("\(n) 顶层的：有这个功能的工具启用着，days 是正整数", doc.tools.contains { $0.features.actualModels && $0.enabled } && isNumber(rt["days"]) && top.days >= 1)
    check("\(n) unattributed 是对象或者 null，解码了", isNull(rt["unattributed"]) ? top.unattributed == nil : top.unattributed != nil)
    if let u = top.unattributed { actualModelsBlock("\(n) unattributed", u, now: now) }
}

private func actualModelsBlock(_ n: String, _ m: ActualModels, now: Double) {
    let listed = m.rows.reduce(0) { $0 + $1.requests }, off = m.rows.filter { $0.verdict != .same }.reduce(0) { $0 + $1.requests }
    check("\(n) 有记录才有：至少一行、最多 12 行，每行至少一次", !m.rows.isEmpty && m.rows.count <= 12 && m.rows.allSatisfy { $0.requests >= 1 })
    check("\(n) 次数：各行加起来是一共的（有没列出的时少于），不一致的也是",
          m.differs <= m.requests && (m.more == 0 ? listed == m.requests && off == m.differs : listed < m.requests && off <= m.differs),
          "\(listed) / \(m.requests)，\(off) / \(m.differs)，more \(m.more)")
    let rank = m.rows.map { $0.verdict == .same ? 2 : $0.verdict == .variant ? 1 : 0 }
    check("\(n) 先后：不是选的模型、变体、一致；前两种最近的在前，一致的次数多的在前", rank == rank.sorted()
          && zip(m.rows, m.rows.dropFirst()).allSatisfy { a, b in
              a.verdict != b.verdict || (a.verdict == .same ? a.requests >= b.requests : (a.lastEpoch ?? 0) >= (b.lastEpoch ?? 0)) })
    check("\(n) 一致的那几行不写选的模型，别的都写", m.rows.allSatisfy { ($0.asked == nil) == ($0.verdict == .same) })
    check("\(n) 时间：头一次不晚于最近一次，最近一次在近 \(m.days) 天里、不在将来", m.rows.allSatisfy { r in
        guard let f = r.firstEpoch, let l = r.lastEpoch else { return false }
        return f <= l && l <= now + 3600 && l + 3600 > now - Double(m.days) * 86400
    })
    check("\(n) 同一种只有一行", Set(m.rows.map(\.id)).count == m.rows.count)
}

/// 触发 SafeGuard 的次数（PROTOCOL 2.2 的 `safeguard`）：顶层的有，Claude 的账号就个个都有，别的工具的是 null；数字和建议停的时间对得上
func safeguardInvariants(_ n: String, _ raw: [String: Any], _ doc: StateDoc, now: Double) {
    guard let g = doc.safeguard else {
        check("\(n) 解码", false)
        return
    }
    check("\(n) 字段的类型", isBool(raw["on"]) && isBool(raw["warn"]) && (isNumber(raw["since_epoch"]) || isNull(raw["since_epoch"] ?? 0))
          && ["day_ends_epoch", "week_ends_epoch", "month_ends_epoch"].allSatisfy { isNumber(raw[$0]) })
    let day = g.dayEndsEpoch ?? 0, week = g.weekEndsEpoch ?? 0, month = g.monthEndsEpoch ?? 0
    check("\(n) 今天、这一周、这个月都还没过，今天最先过", day > now && day <= now + 25 * 3600 && week >= day && week <= now + 7 * 86400 + 3600 && month >= day && month <= now + 31 * 86400 + 3600)
    // 平常两边一样；回归里带着 CCA_RISK=off，设置里开着也不提醒
    check("\(n) 提醒着的，设置里也开着", doc.config?.risk?.safeguard.map { $0.value || !g.warn } == true)
    let sane = { (c: SafeguardCounts) in c.today >= 0 && c.today <= min(c.week, c.month) && max(c.week, c.month) <= c.total }
    check("\(n) 认不出账号的次数", sane(g.unattributed))
    for t in doc.tools {
        check("\(n) \(t.id.rawValue)：只有 Claude 的账号有", t.accounts.allSatisfy { ($0.safeguard != nil) == (t.id == .claude) })
        for a in t.accounts {
            guard let x = a.safeguard else { continue }
            let an = "\(n) \(a.key)", kinds = x.kinds.reduce(0) { $0 + $1.count }
            check("\(an) 次数：今天的在这一周、这个月里，都在一共里", sane(x.counts), "\(x.counts)")
            check("\(an) 触发过的才有最近一次，不在将来", (x.lastEpoch != nil) == (x.counts.total > 0) && (x.lastEpoch ?? 0) <= now + 60 && (x.alertEpoch ?? 0) <= (x.lastEpoch ?? 0))
            check("\(an) 类别：加起来不多于一共，没写类别的在最后，都有说法", kinds <= x.counts.total && !x.kinds.dropLast().contains { $0.code.isEmpty } && x.kinds.allSatisfy { !$0.text.isEmpty })
            check("\(an) 退避：停 15 分钟到 24 小时，还没过；安静下来以后就没有", (15...1440).contains(x.nextMinutes) && (x.pause == nil || (x.level > 0 && g.warn)))
            if let p = x.pause { check("\(an) 建议停的时间", (15...1440).contains(p.minutes) && p.untilEpoch > now && p.untilEpoch <= (x.lastEpoch ?? 0) + Double(p.minutes) * 60 + 1) }
            check("\(an) 正建议停的不建议先用", x.pause == nil || a.usage?.useFirst == nil)
        }
    }
}

func cemeteryInvariants(_ n: String, _ raw: [String: Any], _ doc: StateDoc) {
    guard let cm = doc.cemetery else {
        check("\(n) 解码", false)
        return
    }
    let listed = Set((doc.tool(.claude)?.accounts ?? []).filter { !$0.isAPI }.map(\.key))
    let gone = cm.tombs + cm.retired
    cemeteryStatsInvariants(n, cm)
    if raw["by_plan"] != nil || raw["by_source"] != nil { cemeteryGroupInvariants(n, raw, cm) }
    let keys = cm.active.map(\.key) + gone.compactMap(\.key)
    check("\(n) 账号列表里的 Claude 账号各在一处（在用或者已封号），第三方 API 账号不在里面", keys.count == listed.count && Set(keys) == listed)
    check("\(n) 已封号的都标记过，移出、删除的不算封号",
          cm.tombs.allSatisfy { $0.status == .banned } && cm.retired.allSatisfy { $0.status != .banned && $0.tombstoneID == nil && !$0.protected })
    check("\(n) 编号不重复", Set(gone.map(\.id)).count == gone.count)
    check("\(n) 「账号用了多久」几段加起来是有使用记录的",
          cm.buckets.map(\.banned).reduce(0, +) == cm.tombs.filter { $0.lifespanSecs != nil }.count
          && cm.buckets.map(\.active).reduce(0, +) == cm.active.filter { $0.ageSecs != nil }.count)
    check("\(n) 用了多久和从什么时候开始用一起有、一起没有",
          cm.active.allSatisfy { ($0.ageSecs == nil) == ($0.bornEpoch == nil) } && gone.allSatisfy { ($0.lifespanSecs == nil) == ($0.bornEpoch == nil) })
    check("\(n) 能选属于哪个 Team 的：不在账号列表里、知道是哪个账号，有 Team 可选；cca 知道的写着是哪个",
          gone.filter(\.teamMarkable).allSatisfy { $0.key == nil && !$0.email.isEmpty && !cm.teams.isEmpty })
    check("\(n) 同步着的 Team 都解码了，编号不重复",
          cm.teams.count == (raw["teams"] as? [[String: Any]])?.count ?? 0 && Set(cm.teams.map(\.id)).count == cm.teams.count)
    let cost = cm.stats.bannedUSD != nil
    check("\(n) 金额、请求数一起有、一起没有（折合金额关着）",
          (cost || doc.costTotal == nil)
          && cm.active.allSatisfy { ($0.usd != nil) == cost && ($0.requests != nil) == cost }
          && gone.allSatisfy { ($0.usd != nil) == cost && ($0.requests != nil) == cost })
    check("\(n) 每一项都解码了", ["active", "tombs", "retired", "buckets"].map { (raw[$0] as? [[String: Any]])?.count ?? -1 }
          == [cm.active.count, cm.tombs.count, cm.retired.count, 5])
}

/// 一份统计（全部的，或者一组的）和它的那几个列表对得上
private func cemeteryStatsInvariants(_ n: String, _ cm: StateCemetery) {
    let s = cm.stats, known = cm.tombs.filter { $0.lifespanSecs != nil }, dead = known.compactMap(\.lifespanSecs)
    check("\(n) 几类账号的个数和列表对得上",
          s.activeAccounts == cm.active.count && s.bannedAccounts == cm.tombs.count && s.retiredAccounts == cm.retired.count
          && s.totalAccounts == cm.active.count + cm.tombs.count + cm.retired.count,
          "total=\(s.totalAccounts) active=\(s.activeAccounts) banned=\(s.bannedAccounts) retired=\(s.retiredAccounts)")
    check("\(n) 说不出用了多久的不算进时长的几项",
          s.unknownAccounts == cm.tombs.count - known.count && s.earlyAccounts == known.filter(\.under48h).count
          && known.isEmpty == (s.earlyPct == nil) && known.isEmpty == (s.medianLifespanSecs == nil)
          && s.shortestLifespanSecs == dead.min() && s.longestLifespanSecs == dead.max())
    let rates = s.rates.compactMap { $0 }
    check("\(n) 百分比在 0～100 之间，存活率越往后越低", (rates + [s.earlyPct ?? 0]).allSatisfy { $0 >= 0 && $0 <= 100 } && rates.isDescending)
    check("\(n) 金额和请求数一起有", (s.bannedUSD != nil) == (s.bannedRequests != nil))
    guard cm.grouped else { return }
    // 曲线：被封的每一种时长掉一级，在四处的高度就是那四个存活率
    let at = { (day: Double) in s.curve.last { $0.secs <= day * 86_400 }?.pct ?? 100 }
    check("\(n) 存活率曲线",
          s.curve.map(\.secs) == Set(dead).sorted().map(Double.init) && zip([100] + s.curve.map(\.pct), s.curve.map(\.pct)).allSatisfy { $0 >= $1 }
          && zip([2.0, 7, 14, 30], s.rates).allSatisfy { d, pct in pct.map { abs($0 - at(d)) < 0.05 } ?? true },
          "\(s.curve.map { "\($0.secs) \($0.pct)" }) \(s.rates)")
}

/// 按套餐、按来源：几组加起来是全部的，每一组都和自己的账号对得上
private func cemeteryGroupInvariants(_ n: String, _ raw: [String: Any], _ cm: StateCemetery) {
    check("\(n) 分组、曲线都解码了",
          ["by_plan", "by_source", "curve"].map { (raw[$0] as? [[String: Any]])?.count ?? -1 } == [cm.byPlan.count, cm.bySource.count, cm.stats.curve.count] && cm.grouped)
    let all = { (list: [StateCemetery.Group], must: [String], maybe: [String]) in
        list.prefix(must.count).map(\.id) == must && list.dropFirst(must.count).map(\.id) == maybe.filter { id in list.contains { $0.id == id } }
            && list.dropFirst(must.count).allSatisfy { $0.stats.totalAccounts > 0 }
    }
    check("\(n) 有哪几组", all(cm.byPlan, ["pro", "max", "ultra"], ["other", "unknown"]) && all(cm.bySource, ["own", "bought"], ["unknown"]),
          "\(cm.byPlan.map(\.id)) \(cm.bySource.map(\.id))")
    for axis in CemeteryAxis.allCases {
        let list = cm.groups(axis), sum = { (k: KeyPath<CemeteryStats, Int>) in list.map { $0.stats[keyPath: k] }.reduce(0, +) == cm.stats[keyPath: k] }
        check("\(n) \(axis.rawValue) 几组加起来是全部的",
              sum(\.totalAccounts) && sum(\.activeAccounts) && sum(\.bannedAccounts) && sum(\.retiredAccounts) && sum(\.unknownAccounts) && sum(\.earlyAccounts)
              && abs(list.compactMap(\.stats.bannedUSD).reduce(0, +) - (cm.stats.bannedUSD ?? 0)) < 0.05)
        for g in list { cemeteryStatsInvariants("\(n) \(axis.rawValue)=\(g.id)", cm.only(g, by: axis)) }
    }
    let marked = cm.active.filter(\.planMarked).map(\.planGroup) + (cm.tombs + cm.retired).filter(\.planMarked).map(\.planGroup)
    check("\(n) 人标的套餐只有 Pro、Max、Ultra", marked.allSatisfy(CemeteryPlan.choices.contains))
}

private extension Array where Element == Double {
    var isDescending: Bool { zip(self, dropFirst()).allSatisfy { $0 >= $1 } }
}

/// 每个会话的用量（cost_sessions）：几个会话，账号、模型一共几项；评审过的会话（reviews）：几个、几个评审、几次
/// （拆出来：一个式子里太多，编译器推不动类型）
private func sessionCounts(_ s: StateDoc) -> [Int] {
    let parts: [Int] = (s.costSessions ?? []).map { $0.accounts.count + $0.models.count }
    let talks = (s.reviews ?? []).flatMap(\.by)
    return [s.costSessions?.count ?? -1, parts.reduce(0, +), s.costSessionsByUSD?.count ?? -1,
            s.reviews?.count ?? -1, talks.count, talks.map(\.rounds.count).reduce(0, +)]
}

/// `cca swarm list --json`（PROTOCOL 9.6）：协作的编号是 16 个十六进制字符、不重复，照开的先后；文件夹是绝对路径，仓库是空字符串或绝对路径；
/// 上限在 1 到 8 之间，领队是能当领队的工具（Claude Code、Codex）；队员的名字一次协作里不重复，会话的 id 是 32 个十六进制字符，在仓库里的有分支
/// `swarm/<编号的前 8 位>/<名字>`、在仓库的 .cca-swarm 下改，不在仓库里的没有分支、在开协作的文件夹里改；额度用完只在 failed 时
@discardableResult
func genericSwarms(_ name: String, _ d: Data) -> SwarmsDoc? {
    guard let doc = decodeOrFail(SwarmsDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1", doc.version == 1)
    check("\(name) kind swarms", doc.kind == "swarms")
    check("\(name) generated_epoch 是数字", isNumber(raw["generated_epoch"]))
    let rows = raw["swarms"] as? [[String: Any]] ?? []
    check("\(name) 协作都解码了", raw["swarms"] is [Any] && rows.count == doc.swarms.count)
    check("\(name) 编号是 16 个十六进制字符、不重复", doc.swarms.allSatisfy { RemoteSwarmTag.idOK($0.id) } && Set(doc.swarms.map(\.id)).count == doc.swarms.count)
    let since = doc.swarms.compactMap(\.sinceEpoch)
    check("\(name) 照开的先后", since == since.sorted())
    for (i, s) in doc.swarms.enumerated() {
        let r = i < rows.count ? rows[i] : [:]
        check("\(name) \(s.short) 文件夹是绝对路径，仓库是空字符串或绝对路径，active 是布尔，上限在 1 到 8 之间",
              s.dir.hasPrefix("/") && r["repo"] is String && (s.repo?.hasPrefix("/") ?? true) && r["active"] is Bool && (1...8).contains(s.max))
        check("\(name) \(s.short) 领队：Claude Code 或 Codex 的账号", (s.leadTool == .claude || s.leadTool == .codex) && !s.leadAccount.isEmpty)
        let ws = r["workers"] as? [[String: Any]] ?? []
        check("\(name) \(s.short) 队员都解码了、名字不重复", ws.count == s.workers.count && Set(s.workers.map(\.name)).count == s.workers.count)
        for (j, w) in s.workers.enumerated() {
            let wr = j < ws.count ? ws[j] : [:]
            check("\(name) \(s.short)/\(w.name) 会话的 id 是 32 个十六进制字符，limit 是布尔、只在 failed 时为 true",
                  w.sid.count == 32 && w.sid.allSatisfy(\.isHexDigit) && wr["limit"] is Bool && (wr["limit"] as? Bool != true || w.state == .failed))
            check("\(name) \(s.short)/\(w.name) 在仓库里的有分支、在 .cca-swarm 下改；不在仓库里的没有分支、在开协作的文件夹里改",
                  s.repo.map { w.branch == "swarm/\(s.short)/\(w.name)" && w.dir.hasPrefix($0 + "/.cca-swarm/") } ?? (w.branch == nil && w.dir == s.dir),
                  "\(w.branch ?? "nil") \(w.dir)")
        }
    }
    knownEnums(name, auditSwarms(doc))
    return doc
}

/// 定时任务的一次运行（PROTOCOL 9.8 的 `runs[]`，`schedule log <运行> --json` 也是它）：编号是 16 个十六进制字符；布尔、数字照文档；在单独的分支里做的才有仓库、分支；
/// 改动等人定的都改了文件、还没处理；还开着的给 attach，没开始的不给
private func genericScheduleRun(_ name: String, _ r: ScheduleRun, _ raw: [String: Any]) {
    check("\(name) \(r.id) 编号是 16 个十六进制字符，live、manual、decide、more 是布尔，files、at_epoch 是数字",
          ScheduleRun.idOK(r.id) && ["live", "manual", "decide", "more"].allSatisfy { isBool(raw[$0]) } && isNumber(raw["files"]) && isNumber(raw["at_epoch"]))
    check("\(name) \(r.id) 做得怎么样有给人看的说法", !r.result.isEmpty)
    check("\(name) \(r.id) 改动等人定的：改了文件、有分支、还没处理", !r.decide || (r.files > 0 && r.branch != nil && r.repo != nil && r.fate == nil))
    check("\(name) \(r.id) 没做成、没开始的都说原因", ![.failed, .skipped].contains(r.state) || (r.code != nil && r.text != nil))
    check("\(name) \(r.id) 还开着的能接入，没开始的打不开", (r.open == .attach) == (r.live && r.sid != nil) && (r.state != .skipped || r.open == nil))
    check("\(name) \(r.id) 用了账号的说为什么是它", r.account == nil || (r.why != nil && r.accountKey != nil && r.tool != nil))
}

private func auditScheduleRun(_ a: EnumAudit, _ r: ScheduleRun) {
    a.add("runs[\(r.id)].state", r.state)
    a.add("runs[\(r.id)].tool", r.tool)
    a.add("runs[\(r.id)].fate", r.fate)
    a.add("runs[\(r.id)].open", r.open)
}

/// `cca schedule list --json`（PROTOCOL 9.8）：任务的编号是 8 个十六进制字符、不重复，几点是 HH:MM，关着的没有下一次，指定了账号的没有 `pick`；运行最近的在前；
/// 现成的任务至少有一种工具做得了
@discardableResult
func genericSchedule(_ name: String, _ d: Data) -> ScheduleDoc? {
    guard let doc = decodeOrFail(ScheduleDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    let tasks = raw["tasks"] as? [[String: Any]] ?? [], runs = raw["runs"] as? [[String: Any]] ?? [], presets = raw["presets"] as? [[String: Any]] ?? []
    check("\(name) version 1、kind schedule，running 是布尔", doc.version == 1 && doc.kind == "schedule" && isBool(raw["running"]))
    check("\(name) 任务、运行、现成的任务都解码了", tasks.count == doc.tasks.count && runs.count == doc.runs.count && presets.count == doc.presets.count)
    check("\(name) 任务的编号是 8 个十六进制字符、不重复", doc.tasks.allSatisfy { $0.id.count == 8 && $0.id.allSatisfy(\.isHexDigit) } && Set(doc.tasks.map(\.id)).count == tasks.count)
    for (t, r) in zip(doc.tasks, tasks) {
        check("\(name) \(t.name) on、branch 是布尔，有话、有模板，什么时候跑读得懂",
              isBool(r["on"]) && isBool(r["branch"]) && !t.prompt.isEmpty && !t.template.isEmpty && whenOK(t.when) && !t.whenText.isEmpty, "\(t.when)")
        check("\(name) \(t.name) 关着的没有下一次，指定了账号的没有 pick，跑不了的说原因",
              (t.on || t.nextEpoch == nil) && (t.account == nil || t.pick == nil) && (t.problem == nil) == (t.problemText == nil))
        if let p = t.pick { check("\(name) \(t.name) 自动挑：有账号就说为什么，没有就说为什么没有", (p.account != nil && p.why != nil) != (p.none != nil), "\(p)") }
    }
    let at = doc.runs.compactMap(\.atEpoch)
    check("\(name) 运行：最近的在前，编号不重复", at == at.sorted(by: >) && Set(doc.runs.map(\.id)).count == runs.count)
    for (r, x) in zip(doc.runs, runs) {
        genericScheduleRun(name, r, x)
        check("\(name) \(r.id) 列表里的话最多 400 个字", r.said.count <= 400)
    }
    for p in doc.presets {
        check("\(name) 现成的「\(p.name)」：说得出做什么、什么时候跑，至少一种工具做得了",
              !p.about.isEmpty && !p.whenText.isEmpty && whenOK(p.when) && ToolID.allKnown.contains { p.prompt($0) != nil })
    }
    let a = EnumAudit()
    for t in doc.tasks { a.add("tasks[\(t.id)].tool", t.tool) }
    for r in doc.runs { auditScheduleRun(a, r) }
    knownEnums(name, a.unknown)
    return doc
}

private func whenOK(_ w: ScheduleWhen) -> Bool {
    !w.days.isEmpty && w.days == Array(Set(w.days)).sorted() && w.days.allSatisfy { (1...7).contains($0) } && (1...ScheduleWhen.weeksMax).contains(w.weeks)
        && (1...ScheduleWhen.timesMax).contains(w.times.count) && w.times.allSatisfy { ScheduleTime($0)?.text == $0 }
}

@discardableResult
func genericScheduleLog(_ name: String, _ d: Data) -> ScheduleRun? {
    guard let doc = decodeOrFail(ScheduleLogDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:], r = doc.run
    check("\(name) version 1、kind schedule_log，全文没有截断", raw["version"] as? Int == 1 && raw["kind"] as? String == "schedule_log" && !r.more)
    genericScheduleRun(name, r, raw)
    let a = EnumAudit()
    auditScheduleRun(a, r)
    knownEnums(name, a.unknown)
    return r
}

/// `cca schedule pick … --json`（PROTOCOL 9.8）：能用的在前面，都说为什么；用不了的有原因码，一个能用的都没有时说为什么
@discardableResult
func genericSchedulePick(_ name: String, _ d: Data) -> SchedulePickDoc? {
    guard let doc = decodeOrFail(SchedulePickDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    let rows = raw["accounts"] as? [[String: Any]] ?? []
    check("\(name) version 1、kind schedule_pick，账号都解码了", doc.version == 1 && doc.kind == "schedule_pick" && rows.count == doc.accounts.count)
    let usable = doc.accounts.map(\.usable)
    check("\(name) 能用的在前面；一个能用的都没有时才说为什么没有", usable == usable.sorted { $0 && !$1 } && (doc.none != nil) == !usable.contains(true), "\(usable) \(doc.none ?? "nil")")
    check("\(name) 每个都有键、名字、为什么，usable 是布尔，用不了的有原因码",
          rows.allSatisfy { isBool($0["usable"]) } && doc.accounts.allSatisfy { !$0.key.isEmpty && !$0.account.isEmpty && !$0.why.isEmpty && ($0.code == nil) == $0.usable })
    return doc
}

/// `cca swarm board <协作> --json`（PROTOCOL 9.6）：编号从 1 起、不重复、照先后，latest 不比最后一条小；谁贴的是 lead 或者队员的名字（队员的规矩），
/// 给谁是空的、lead 或者队员的名字；一行最多 200 个字；at_epoch 是数字；叫法里没有 @（不带账号、邮箱）
@discardableResult
func genericSwarmBoard(_ name: String, _ d: Data) -> SwarmBoardDoc? {
    guard let doc = decodeOrFail(SwarmBoardDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    let rows = raw["entries"] as? [[String: Any]] ?? []
    check("\(name) version 1、kind swarm_board，协作的编号是 16 个十六进制字符", doc.version == 1 && doc.kind == "swarm_board" && RemoteSwarmTag.idOK(doc.id))
    check("\(name) 条目都解码了，编号从 1 起、不重复、照先后，latest、more 是整数", rows.count == doc.entries.count && doc.entries.allSatisfy { $0.n >= 1 }
          && doc.entries.map(\.n) == rows.compactMap { $0["n"] as? Int } && Set(doc.entries.map(\.n)).count == doc.entries.count
          && raw["latest"] is Int && raw["more"] is Int && (doc.entries.last?.n ?? 0) <= doc.latest)
    let member = { (s: String) in s == "lead" || (s.count <= RemoteSwarmTag.nameMax && !s.hasPrefix("-") && s.allSatisfy { $0.isASCII && ($0.isLowercase || $0.isNumber || $0 == "-") }) }
    for (i, e) in doc.entries.enumerated() {
        let r = i < rows.count ? rows[i] : [:]
        check("\(name) #\(e.n) 谁、给谁是成员的名字，一行不超过 200 个字、没有换行，at_epoch 是数字，full 是布尔，叫法里没有邮箱",
              member(e.by) && (e.to.map(member) ?? true) && r["to"] is String && e.text.count <= SwarmBoardEntry.textMax && !e.text.contains("\n")
              && isNumber(r["at_epoch"]) && r["full"] is Bool && !e.who.contains("@") && !e.text.isEmpty, "\(e.by) → \(e.to ?? "") \(e.who)")
    }
    knownEnums(name, auditBoardEntries(doc.entries))
    return doc
}

/// `cca swarm route --show --json`（PROTOCOL 9.6）：六类照先后都在、不重复，每一类的模型都在能选的里面、不重复、最多 8 个；能选的不重复，
/// label 是「程序名 · 模型名」；custom、judge 是布尔，default_since 是日期
@discardableResult
func genericSwarmRoute(_ name: String, _ d: Data) -> SwarmRouteDoc? {
    guard let doc = decodeOrFail(SwarmRouteDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1、kind swarm_route，custom、judge 是布尔，default_since 是日期", doc.version == 1 && doc.kind == "swarm_route"
          && raw["custom"] is Bool && raw["judge"] is Bool && (doc.defaultSince?.count == 10))
    check("\(name) 六类照先后都在", doc.kinds.map(\.kind) == SwarmKind.allKnown && doc.kinds.allSatisfy { !$0.text.isEmpty })
    let choices = Set(doc.choices.map(\.spec))
    check("\(name) 能选的不重复，三种工具都有，label 是「程序名 · 模型名」", choices.count == doc.choices.count
          && Set(doc.choices.map(\.tool)) == Set(ToolID.allKnown) && doc.choices.allSatisfy { $0.label.hasPrefix(Texts.cliProduct($0.tool) + " · ") })
    check("\(name) 每一类的模型都在能选的里面、不重复、最多 8 个", doc.kinds.allSatisfy { k in
        k.models.count <= SwarmRouteChoice.max && Set(k.models.map(\.spec)).count == k.models.count && k.models.allSatisfy { choices.contains($0.spec) }
    })
    knownEnums(name, auditSwarmRoute(doc))
    return doc
}

/// 目录里每个文件按 kind（usage 旧版没有 kind 时看文件名）分派。
func runGeneric() -> (hello: [String: HelloDoc], state: [String: StateDoc]) {
    var hellos: [String: HelloDoc] = [:]
    var states: [String: StateDoc] = [:]
    let files = ((try? FileManager.default.contentsOfDirectory(atPath: fixtureDir.path)) ?? []).sorted()
    check("目录里有文件", !files.isEmpty, fixtureDir.path)
    for f in files where f.hasSuffix(".json") {
        section(f)
        guard let d = fixture(f) else { continue }
        let env = try? JSONDecoder().decode(Envelope.self, from: d)
        let kind = env?.kind ?? (f.hasPrefix("usage") ? "usage" : "?")
        switch kind {
        case "hello":
            if let h = genericHello(f, d) { hellos[f] = h }
            tolerance(HelloDoc.self, f, d) { [$0.tools.count] }
        case "state":
            if let s = genericState(f, d) { states[f] = s }
            tolerance(StateDoc.self, f, d, counts: stateCounts)
        case "live":
            genericLive(f, d)
            tolerance(LiveDoc.self, f, d) { [$0.slots.count] }
        case "usage":
            genericUsage(f, d)
            tolerance(UsageDoc.self, f, d) { [$0.accounts.count, $0.accounts.reduce(0) { $0 + $1.modelScoped.count }] }
        case "check":
            genericCheck(f, d)
            tolerance(CheckDoc.self, f, d) { [$0.accounts.count, $0.sharedExitIPs.count] }
        case "fingerprint":
            genericFingerprint(f, d)
            tolerance(FingerprintDoc.self, f, d) { [$0.accounts.count, $0.accounts.reduce(0) { $0 + ($1.result?.models.count ?? 0) + ($1.last?.models.count ?? 0) }] }
        case "relay":
            genericRelay(f, d)
            tolerance(RelayDoc.self, f, d) { [$0.teams.count, $0.teams.reduce(0) { $0 + $1.relays.count }, $0.teams.reduce(0) { $0 + $1.nodes.count }] }
        case "reset":
            genericReset(f, d)
            tolerance(ResetDoc.self, f, d) { [$0.usage == nil ? 0 : 1, $0.usage?.modelScoped.count ?? 0] }
        case "devices":
            genericDevices(f, d)
            tolerance(DevicesDoc.self, f, d) { [$0.accounts.count, $0.accounts.reduce(0) { $0 + $1.devices.count }] }
        case "remote":
            genericRemote(f, d)
            tolerance(RemoteDoc.self, f, d) { [$0.sessions.count, $0.peers.count, $0.errors.count, $0.launcher == nil ? 0 : 1] }
        case "remote_share":
            genericRemoteShare(f, d)
            tolerance(RemoteShareDoc.self, f, d) { [$0.members?.count ?? -1, $0.shares.count] }
        case "remote_share_link":
            // cca remote share <会话> --link --json（9.7）：链接里有一次性的配对码，失败时不打印它
            if let doc = decodeOrFail(RemoteShareLinkDoc.self, f, d) {
                check("\(f) version 1，会话、共享的编号是 32 个十六进制字符，链接是共享链接，几点作废、能看多久是数字", doc.version == 1 && doc.session.count == 32
                      && doc.id.count == 32 && doc.url.hasPrefix(RemoteShareLinkDoc.scheme) && doc.expiresEpoch != nil && (doc.seconds ?? 0) >= 60)
            }
        case "swarms":
            genericSwarms(f, d)
            tolerance(SwarmsDoc.self, f, d) { [$0.swarms.count, $0.swarms.reduce(0) { $0 + $1.workers.count }] }
        case "schedule":
            genericSchedule(f, d)
            tolerance(ScheduleDoc.self, f, d) { [$0.tasks.count, $0.runs.count, $0.presets.count] }
        case "schedule_log":
            genericScheduleLog(f, d)
            tolerance(ScheduleLogDoc.self, f, d) { [$0.run.id.count] }
        case "schedule_pick":
            genericSchedulePick(f, d)
            tolerance(SchedulePickDoc.self, f, d) { [$0.accounts.count] }
        case "swarm_board":
            genericSwarmBoard(f, d)
            tolerance(SwarmBoardDoc.self, f, d) { [$0.entries.count] }
        case "swarm_board_entry":
            if let doc = decodeOrFail(SwarmBoardEntryDoc.self, f, d) {
                check("\(f) version 1，协作的编号是 16 个十六进制字符，有那一条和它的全文", doc.version == 1 && RemoteSwarmTag.idOK(doc.id)
                      && doc.entry.map { $0.n >= 1 && $0.fullText != nil } == true)
                if let e = doc.entry { knownEnums(f, auditBoardEntries([e])) }
            }
            tolerance(SwarmBoardEntryDoc.self, f, d) { [$0.entry == nil ? 0 : 1] }
        case "swarm_route":
            genericSwarmRoute(f, d)
            tolerance(SwarmRouteDoc.self, f, d) { [$0.kinds.count, $0.kinds.reduce(0) { $0 + $1.models.count }, $0.choices.count] }
        case "remote_templates":
            genericRemoteTemplates(f, d)
            tolerance(RemoteTemplatesDoc.self, f, d) { [$0.templates.count, $0.templates.reduce(0) { $0 + $1.args.count }, $0.launcher == nil ? 0 : 1, $0.dirs.count] }
        case "remote_projects":
            genericRemoteProjects(f, d)
            tolerance(RemoteProjectsDoc.self, f, d) { [$0.roots.count, $0.dirs.count] }
        case "mail-list":
            genericMailList(f, d)
            tolerance(MailListDoc.self, f, d) { [$0.rows.count, $0.folders.count] }
        case "update":
            genericUpdate(f, d)
            tolerance(UpdateDoc.self, f, d) { [$0.latest == nil ? 0 : 1] }
        case "cost_sync":
            genericCostSync(f, d)
            tolerance(CostSyncDoc.self, f, d) { [$0.scan == nil ? 0 : 1, $0.sync == nil ? 0 : 1] }
        case "team_devices":
            // cca team devices <Team> --json（PROTOCOL 4.14）：设备编号不空不重复，这台设备最多一台，授权里的账号都在这个 Team 的配置里
            if let doc = decodeOrFail(TeamDevicesDoc.self, f, d) {
                check("\(f) version 1，有 Team 的编号", doc.version == 1 && doc.team.count == 32)
                check("\(f) 设备编号不为空且不重复，这台设备最多一台", doc.devices.allSatisfy { !$0.id.isEmpty }
                      && Set(doc.devices.map(\.id)).count == doc.devices.count && doc.devices.filter(\.me).count <= 1)
                let known = Set(doc.accountList.map(\.spec))
                check("\(f) 只给几个账号的设备：这些账号都在配置里", doc.devices.allSatisfy { dev in
                    dev.grantsAll || dev.grants.allSatisfy { tool, emails in emails.allSatisfy { known.contains("\(tool):\($0)") } }
                })
                check("\(f) 配置里的账号都有节点", doc.accountList.allSatisfy { !$0.node.isEmpty && !$0.email.isEmpty })
                if let raw = (jsonObject(d) as? [String: Any])?["account_gmail"] {
                    check("\(f) account_gmail 只有地址（邮箱 → 字符串），不带应用专用密码", (raw as? [String: Any])?.values.allSatisfy { $0 is String } == true
                          && doc.accountGmail?.keys.allSatisfy { e in doc.accountList.contains { $0.email == e } } == true)
                }
                if let raw = (jsonObject(d) as? [String: Any])?["default_gmail"] as? [String: Any] {
                    check("\(f) default_gmail 只有地址和不用它的账号（不带应用专用密码）；没有默认的时没有不用它的，不用它的都在配置里、没单独设",
                          Set(raw.keys) == ["user", "off"] && (raw["user"] is String || raw["user"] is NSNull) && doc.defaultGmail != nil
                          && (doc.defaultGmail?.user != nil || doc.defaultGmail?.off.isEmpty == true)
                          && doc.defaultGmail?.off.allSatisfy { e in doc.accountGmail?[e] == nil && doc.accountList.contains { $0.email == e } } == true)
                }
                if let raw = (jsonObject(d) as? [String: Any])?["login_passwords"] {
                    check("\(f) login_passwords 只有邮箱（工具 → [邮箱]），不带密码；列着的账号都在配置里",
                          (raw as? [String: Any])?.values.allSatisfy { ($0 as? [Any])?.allSatisfy { $0 is String } == true } == true
                          && doc.loginPasswords?.allSatisfy { tool, es in es.allSatisfy { known.contains("\(tool):\($0)") } } == true)
                }
                if let raw = (jsonObject(d) as? [String: Any])?["ios_login"] as? [String: Any] {
                    check("\(f) ios_login 只有设备名、地址、端口、路径和指纹（不带密钥、令牌本身）；指定了的账号都在配置里",
                          Set(raw.keys) == ["devices", "ssh", "ssh_key", "config_home", "resolver", "hub_port", "hub_token_file", "key_fingerprint", "host_fingerprint", "resolver_over_ssh", "auto"] && isPhoneKeys(raw) && isBool(raw["auto"]) && isBool(raw["resolver_over_ssh"])
                          && doc.iosLogin?.devices.keys.allSatisfy { e in doc.accountList.contains { $0.email == e } } == true)
                }
                if let e = doc.entries {
                    check("\(f) entries（入口）：地址不空不重复，状态都认识，不超过上限，这台设备最多经一个走", entriesSane(e))
                }
            }
            tolerance(TeamDevicesDoc.self, f, d) { [$0.devices.count, $0.accountList.count] }
        case "team_entries":
            // cca team entry <Team> ls --json（PROTOCOL 4.14「入口」）：和 team devices --json 的 entries 一个样子，外面多 team、name、role
            if let e = try? JSONDecoder().decode(TeamEntries.self, from: d), let obj = jsonObject(d) as? [String: Any] {
                check("\(f) version 1，有 Team 的编号，角色是认识的", (obj["version"] as? Int) == 1 && (obj["team"] as? String)?.count == 32
                      && ["owner", "admin", "member"].contains(obj["role"] as? String ?? ""))
                check("\(f) 入口的地址不空不重复，状态都认识，不超过上限，这台设备最多经一个走", entriesSane(e))
            } else {
                check("\(f) 解码了", false)
            }
        case "team_list":
            // cca team ls --json：teams[] 和 state 的 config.teams 一个样子
            if let obj = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any], let rows = obj["teams"] as? [[String: Any]] {
                let teams = rows.compactMap { try? JSONDecoder().decode(TeamEntry.self, from: JSONSerialization.data(withJSONObject: $0)) }
                check("\(f) teams 都解码了，编号不空不重复", teams.count == rows.count && teams.allSatisfy { $0.id.count == 32 }
                      && Set(teams.map(\.id)).count == teams.count)
                check("\(f) 角色、状态都是认识的", teams.allSatisfy { $0.role.isKnown && $0.state.isKnown })
            } else {
                check("\(f) 有 teams 数组", false)
            }
        case "client_updates":
            if let doc = decodeOrFail(ClientUpdatesDoc.self, f, d) {
                check("\(f) version 1", doc.version == 1)
                check("\(f) 客户端 ID 不为空且不重复", doc.clients.allSatisfy { !$0.id.isEmpty }
                      && Set(doc.clients.map(\.id)).count == doc.clients.count)
                check("\(f) 可安装时有绑定检查结果的 token", doc.clients.allSatisfy { !$0.canInstall || nonEmpty($0.installToken) != nil })
                check("\(f) 允许自动更新只在自动检查开着时；等客户端退出的都能装", (doc.autoInstall != true || doc.mode == "auto")
                      && doc.clients.allSatisfy { !$0.autoInstallPending || ($0.canInstall && doc.autoInstall == true) })
            }
            tolerance(ClientUpdatesDoc.self, f, d) { [$0.clients.count] }
        default:
            check("\(f) 是认识的文档", false, "kind=\(kind)")
        }
    }
    for f in files where f.hasSuffix(".jsonl") {
        section(f)
        guard let d = fixture(f) else { continue }
        genericEvents(f, d)
        eventsTolerance(f, d)
    }
    return (hellos, states)
}

/// 入口的那一份（`team devices --json` 的 entries、`team entry ls --json`）说得通：地址不空不重复、是 https 的，状态都认识，不超过上限，
/// 这台设备直接连着服务器时没有哪个是「经它走」，不是时正好有一个
func entriesSane(_ e: TeamEntries) -> Bool {
    e.list.allSatisfy { !$0.host.isEmpty && $0.url.hasPrefix("https://") && $0.state.isKnown && $0.n > 0 }
        && Set(e.list.map(\.host)).count == e.list.count && (e.max == 0 || e.list.count <= e.max)
        && e.list.filter(\.using).count == (e.direct ? 0 : 1)
        && e.leftovers.allSatisfy { !$0.target.isEmpty }
}

// MARK: 枚举值都认识（防漂移：cca 加了新值而 App 的已知列表没跟上时，这里先报出来）

final class EnumAudit {
    private(set) var unknown: [String] = []

    func add<E: KnownValues>(_ path: String, _ v: E?) {
        if let v, !v.isKnown { unknown.append("\(path)=\(v.rawValue)") }
    }

    func health(_ p: String, _ h: Health?) {
        guard let h else { return }
        add(p + ".source", h.source)
        add(p + ".kind", h.kind)
        add(p + ".route", h.route)
        add(p + ".result", h.result)
        add(p + ".leak.dns", h.leak?.dns)
        add(p + ".leak.webrtc", h.leak?.webrtc)
    }

    func usage(_ p: String, _ u: UsageEntry?) {
        guard let u else { return }
        add(p + ".source", u.source)
        add(p + ".error_code", u.errorCode)
    }
}

func knownEnums(_ name: String, _ unknown: [String]) {
    check("\(name) 枚举值都认识", unknown.isEmpty, unknown.joined(separator: ", "))
}

func auditHello(_ h: HelloDoc) -> [String] {
    let a = EnumAudit()
    for t in h.tools.keys { a.add("tools", t) }
    return a.unknown
}

func auditState(_ s: StateDoc) -> [String] {
    let a = EnumAudit()
    for (i, e) in s.errors.enumerated() {
        a.add("errors[\(i)].code", e.code)
        a.add("errors[\(i)].tool", e.tool)
    }
    for (i, n) in s.notices.enumerated() {
        a.add("notices[\(i)].code", n.code)
        a.add("notices[\(i)].tool", n.tool)
    }
    a.add("config.route_pref", s.config?.routePref)
    a.add("config.local.client", s.config?.local?.client)
    a.add("config.local.udp.state", s.config?.local?.udp?.state)
    // config.hubs[].kind、账号的 hub、cost.sync.hub 不认识的在解码时就去掉了（PROTOCOL：当作没有 / null），这里看不到
    for (i, h) in (s.config?.hubs ?? []).enumerated() {
        a.add("config.hubs[\(i)].state", h.state)
    }
    if let r = s.routing {
        a.add("routing.sync", r.sync)
        a.add("routing.local_sync", r.localSync)
        for sl in r.slots { a.add("slots[\(sl.slot)].tool", sl.tool) }
        for n in r.nodes { for u in n.users { a.add("nodes[\(n.name)].users.tool", u.tool) } }
    }
    for t in s.tools {
        a.add("tools.id", t.id)
        for (i, e) in t.errors.enumerated() {
            a.add("tools[\(t.id)].errors[\(i)].code", e.code)
            a.add("tools[\(t.id)].errors[\(i)].tool", e.tool)
        }
        for acc in t.accounts {
            let p = "\(t.id.rawValue)/\(acc.key)"
            a.add(p + ".kind", acc.kind)
            a.add(p + ".login", acc.login)
            a.add(p + ".plan_tier", acc.planTier)
            for (k, w) in acc.canWhy { a.add(p + ".can_why." + k, w) }
            a.usage(p + ".usage", acc.usage)
            a.health(p + ".health", acc.health)
            for (i, m) in (acc.fingerprint?.models ?? []).enumerated() { a.add(p + ".fingerprint.models[\(i)].verdict", m.verdict) }
            for (i, r) in (acc.actualModels?.rows ?? []).enumerated() {
                a.add(p + ".actual_models.rows[\(i)].verdict", r.verdict)
                a.add(p + ".actual_models.rows[\(i)].source", r.source)
            }
            if let c = acc.cost {
                for (i, w) in c.weeks.enumerated() { a.add(p + ".cost.weeks[\(i)].basis", w.basis) }
                a.add(p + ".cost.sync.state", c.sync?.state)
            }
        }
    }
    a.add("cost_total.scan.state", s.costTotal?.scan.state)
    for (i, x) in (s.costSessions ?? []).enumerated() {
        a.add("cost_sessions[\(i)].tool", x.tool)
        a.add("cost_sessions[\(i)].reviewed.last", x.reviewed?.last)
    }
    for (i, x) in (s.costSessionsByUSD ?? []).enumerated() {
        a.add("cost_sessions_by_usd[\(i)].tool", x.tool)
        a.add("cost_sessions_by_usd[\(i)].reviewed.last", x.reviewed?.last)
    }
    for (i, x) in (s.reviews ?? []).enumerated() {
        for (j, t) in x.by.enumerated() {
            a.add("reviews[\(i)].by[\(j)].tool", t.tool)
            for (k, r) in t.rounds.enumerated() { a.add("reviews[\(i)].by[\(j)].rounds[\(k)].result", r.result) }
        }
    }
    for (i, r) in (s.actualModels?.unattributed?.rows ?? []).enumerated() {
        a.add("actual_models.unattributed.rows[\(i)].verdict", r.verdict)
        a.add("actual_models.unattributed.rows[\(i)].source", r.source)
    }
    a.add("cost_total.unattributed.app_hook", s.costTotal?.unattributed?.appHook)
    if let c = s.costTotal?.unattributed?.cost {
        for (i, w) in c.weeks.enumerated() { a.add("cost_total.unattributed.cost.weeks[\(i)].basis", w.basis) }
        a.add("cost_total.unattributed.cost.sync.state", c.sync?.state)
    }
    if let cm = s.cemetery {
        for (i, x) in cm.active.enumerated() {
            a.add("cemetery.active[\(i)].plan_tier", x.planTier)
            a.add("cemetery.active[\(i)].plan_group", x.planGroup)
            a.add("cemetery.active[\(i)].source", x.source)
        }
        for (k, list) in [("tombs", cm.tombs), ("retired", cm.retired)] {
            for (i, x) in list.enumerated() {
                a.add("cemetery.\(k)[\(i)].status", x.status)
                a.add("cemetery.\(k)[\(i)].plan_tier", x.planTier)
                a.add("cemetery.\(k)[\(i)].plan_group", x.planGroup)
                a.add("cemetery.\(k)[\(i)].source", x.source)
            }
        }
    }
    return a.unknown
}

func auditLive(_ l: LiveDoc) -> [String] {
    let a = EnumAudit()
    a.add("route", l.route)
    a.add("route_pref", l.routePref)
    a.add("router.backend", l.router?.backend)
    a.add("router.error.code", l.router?.error?.code)
    a.add("local.client", l.local?.client)
    a.add("local.error.code", l.local?.error?.code)
    for s in l.slots {
        a.add("slots[\(s.slot)].tool", s.tool)
        a.add("slots[\(s.slot)].state", s.state)
    }
    return a.unknown
}

func auditUsage(_ u: UsageDoc) -> [String] {
    let a = EnumAudit()
    a.add("tool", u.tool)
    for e in u.accounts { a.usage("[\(e.key ?? "?")]", e) }
    return a.unknown
}

func auditDevices(_ doc: DevicesDoc) -> [String] {
    let a = EnumAudit()
    a.add("tool", doc.tool)
    for (i, h) in doc.hubs.enumerated() { a.add("hubs[\(i)].kind", h.kind) }
    for acc in doc.accounts {
        a.add("[\(acc.key)].hub", acc.hub)
        for dev in acc.devices { a.add("[\(acc.key)].\(dev.name).state", dev.state) }
    }
    return a.unknown
}

func auditRemote(_ doc: RemoteDoc) -> [String] {
    let a = EnumAudit()
    for s in doc.sessions {
        a.add("sessions[\(s.short)].where", s.place)
        a.add("sessions[\(s.short)].tool", s.tool)
        a.add("sessions[\(s.short)].state", s.state)
        a.add("sessions[\(s.short)].access", s.access)
        a.add("sessions[\(s.short)].swarm.role", s.swarm?.role)
        a.add("sessions[\(s.short)].turn.state", s.turn?.state)
        a.add("sessions[\(s.short)].shared.kind", s.shared?.kind)
        auditShares(a, "sessions[\(s.short)].shares", s.shares)
    }
    for p in doc.peers {
        a.add("peers[\(p.short)].incoming", p.incoming)
        a.add("peers[\(p.short)].state", p.state)
    }
    for (i, e) in doc.errors.enumerated() { a.add("errors[\(i)].code", e.code) }
    for l in doc.peerLaunchers {
        a.add("peer_launchers[\(l.machine)].state", l.state)
        for t in l.templates { a.add("peer_launchers[\(l.machine)].templates[\(t.id)].tool", t.tool) }
        for x in l.accounts ?? [] { a.add("peer_launchers[\(l.machine)].accounts[\(x.id)].tool", x.tool) }
    }
    return a.unknown
}

private func auditShares(_ a: EnumAudit, _ at: String, _ shares: [RemoteShare]) {
    for x in shares {
        a.add("\(at)[\(x.id.prefix(8))].kind", x.kind)
        a.add("\(at)[\(x.id.prefix(8))].access", x.access)
        a.add("\(at)[\(x.id.prefix(8))].state", x.state)
    }
}

/// 共享给了谁的每一行（9.1 的 `shares[]`、9.7）：编号 32 个十六进制字符、不重复；给链接的只能看、没有设备的编号，还没人打开的没有名字、几点作废是数字；
/// 给 Team 里的设备的有名字、有编号
func genericShares(_ name: String, _ raw: Any?) {
    let rows = raw as? [[String: Any]] ?? []
    let hex = { (v: Any?, n: Int) in (v as? String).map { $0.count == n && $0.allSatisfy(\.isHexDigit) } == true }
    check("\(name) 的 shares：编号对、不重复，watching 是布尔，时间是数字（到会话结束的 until_epoch 是 null）", rows.allSatisfy { r in
        hex(r["id"], 32) && isBool(r["watching"]) && isNumber(r["since_epoch"]) && (isNull(r["until_epoch"]) || isNumber(r["until_epoch"]))
    } && Set(rows.compactMap { $0["id"] as? String }).count == rows.count)
    check("\(name) 的 shares：给 Team 外面的只能看、总有个到期的时候，没人打开的没有名字；给 Team 里的有设备的编号和名字", rows.allSatisfy { r in
        r["kind"] as? String == "link"
            ? r["access"] as? String == "view" && isNumber(r["until_epoch"]) && r["member"] == nil && (r["state"] as? String != "waiting" || r["name"] as? String == "")
            : hex(r["member"], 16) && nonEmpty(r["name"] as? String) != nil && r["state"] as? String == "ok"
    })
}

/// `cca remote share <会话的 id> --json`（PROTOCOL 9.7）：设备的编号 16 个十六进制字符、不重复，有名字；没问到时 members 是 null、有原因
@discardableResult
func genericRemoteShare(_ name: String, _ d: Data) -> RemoteShareDoc? {
    guard let doc = decodeOrFail(RemoteShareDoc.self, name, d) else { return nil }
    let raw = jsonObject(d) as? [String: Any] ?? [:]
    check("\(name) version 1、kind remote_share，会话的编号是 32 个十六进制字符", doc.version == 1 && doc.kind == "remote_share"
          && doc.session.count == 32 && doc.session.allSatisfy(\.isHexDigit))
    check("\(name) 问到了设备就没有原因，没问到的 members 是 null、有原因", raw.keys.contains("members") && raw.keys.contains("error")
          && (doc.members == nil) == isNull(raw["members"]) && (doc.members == nil) == (doc.error != nil))
    if let ms = doc.members {
        check("\(name) 设备都解码了：编号 16 个十六进制字符、不重复，有名字，多久前来过是数字或 null", (raw["members"] as? [Any])?.count == ms.count
              && ms.allSatisfy { $0.id.count == 16 && $0.id.allSatisfy(\.isHexDigit) && !$0.name.isEmpty } && Set(ms.map(\.id)).count == ms.count
              && (raw["members"] as? [[String: Any]] ?? []).allSatisfy { isNull($0["seen_age"]) || isNumber($0["seen_age"]) })
    }
    check("\(name) 共享给了谁都解码了", (raw["shares"] as? [Any])?.count == doc.shares.count)
    genericShares(name, raw["shares"])
    let a = EnumAudit()
    auditShares(a, "shares", doc.shares)
    knownEnums(name, a.unknown)
    return doc
}

func auditSwarms(_ doc: SwarmsDoc) -> [String] {
    let a = EnumAudit()
    for s in doc.swarms {
        a.add("swarms[\(s.short)].lead.tool", s.leadTool)
        for w in s.workers {
            a.add("swarms[\(s.short)].workers[\(w.name)].tool", w.tool)
            a.add("swarms[\(s.short)].workers[\(w.name)].state", w.state)
        }
    }
    return a.unknown
}

func auditBoardEntries(_ entries: [SwarmBoardEntry]) -> [String] {
    let a = EnumAudit()
    for e in entries {
        a.add("entries[\(e.n)].kind", e.kind)
        a.add("entries[\(e.n)].tool", e.tool)
    }
    return a.unknown
}

func auditSwarmRoute(_ doc: SwarmRouteDoc) -> [String] {
    let a = EnumAudit()
    for k in doc.kinds {
        a.add("kinds[\(k.id)].kind", k.kind)
        for m in k.models { a.add("kinds[\(k.id)].models[\(m.model)].tool", m.tool) }
    }
    for m in doc.choices { a.add("choices[\(m.model)].tool", m.tool) }
    return a.unknown
}

func auditRemoteTemplates(_ doc: RemoteTemplatesDoc) -> [String] {
    let a = EnumAudit()
    for t in doc.templates {
        a.add("templates[\(t.id)].tool", t.tool)
        a.add("templates[\(t.id)].problem", t.problem)
    }
    return a.unknown
}

func auditFingerprint(_ doc: FingerprintDoc) -> [String] {
    let a = EnumAudit()
    a.add("tool", doc.tool)
    for acc in doc.accounts {
        for (i, m) in (acc.result?.models ?? []).enumerated() { a.add("[\(acc.key)].result.models[\(i)].verdict", m.verdict) }
        for (i, m) in (acc.last?.models ?? []).enumerated() { a.add("[\(acc.key)].last.models[\(i)].verdict", m.verdict) }
    }
    return a.unknown
}

func auditCheck(_ c: CheckDoc) -> [String] {
    let a = EnumAudit()
    a.add("tool", c.tool)
    a.add("route", c.route)
    for acc in c.accounts { a.health("[\(acc.key)].health", acc.health) }
    return a.unknown
}

func auditEvents(_ evs: [CcaEvent]) -> [String] {
    let a = EnumAudit()
    for (i, e) in evs.enumerated() {
        let p = "[\(i + 1)]"
        a.add(p + ".ev", e.type)
        switch e {
        case .step(let x): a.add(p + ".code", x.code)
        case .consent(let x):
            a.add(p + ".item", x.item)
            a.add(p + ".severity", x.severity)
        case .terminal(let x): a.add(p + ".code", x.code)
        case .fail(let x): a.add(p + ".code", x.code)
        case .result(let x):
            a.add(p + ".code", x.code)
            a.add(p + ".route", x.route)
        case .ask(let x):
            for f in x.fields {
                a.add(p + ".\(f.id).kind", f.kind)
                a.add(p + ".\(f.id).severity", f.severity)
            }
        case .screen, .other: break
        }
    }
    return a.unknown
}
