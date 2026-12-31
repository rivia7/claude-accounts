// 电脑上账号的折合金额、这个配对所在的 Team（手机上的「折合金额」「共享与同步」页）：宿主的 status.rs（cost_of、cost_meta、team_of）
// 放在账号的状态里一起封好的（Status.swift 解开）。格式见 docs/dev/remote.md「手机上的账号」：金额都是美分的整数；按周、按天的只给金额，
// 起止照首尾相接推出来（最后一项结束的时间、各项有几个小时）。数字都是那台电脑上的 cca 算好的（Mac App 的折合金额也照它们），这里只读
import Foundation

/// 一项（一周、一天）的折合金额
public struct CostPeriod: Sendable, Equatable, Identifiable {
    public let startEpoch: Double
    public let endEpoch: Double
    /// 美分
    public let cents: Int
    /// 最后一项：这一周（本周至今）、今天
    public let current: Bool
    /// 这一项开始时还没有记录（cca 的 partial：开始有记录的时间晚于这一项开始的时间），实际可能更多
    public let partial: Bool
    /// 请求数、其中没有公开价格的模型的（只计数、不算钱）：cca 只给整个账号的，一台设备的、几个账号加起来的、旧版 cca 的是 0
    public let requests: Int
    public let unpricedRequests: Int
    /// 按天的一项是那台电脑上的哪一天（cca 给的本地日期 YYYY-MM-DD，照今天的往前数：写日期、星期几照它）；按周的、旧版 cca 是 nil
    public let date: String?
    /// 这一项的 token（输入、输出、缓存读、缓存写）：cca 只给整个账号的；一台设备的、几个账号加起来的、电脑上的账号太多没放的、旧版 cca 是 nil
    public let tokens: CostTokens?

    public var usd: Double { Double(cents) / 100 }
    public var id: Double { endEpoch }

    public init(startEpoch: Double, endEpoch: Double, cents: Int, current: Bool, partial: Bool, requests: Int = 0, unpricedRequests: Int = 0,
                date: String? = nil, tokens: CostTokens? = nil) {
        self.startEpoch = startEpoch
        self.endEpoch = endEpoch
        self.cents = cents
        self.current = current
        self.partial = partial
        self.requests = requests
        self.unpricedRequests = unpricedRequests
        self.date = date
        self.tokens = tokens
    }
}

/// 一段的 token：输入（没走缓存的那一部分）、输出、缓存读、缓存写（cca 记的四样，PROTOCOL 2.2 的 `tokens`；Mac App 的 CostTokens）
public struct CostTokens: Sendable, Equatable {
    public let input: Int
    public let output: Int
    public let cacheRead: Int
    public let cacheWrite: Int

    public init(input: Int, output: Int, cacheRead: Int, cacheWrite: Int) {
        self.input = max(input, 0)
        self.output = max(output, 0)
        self.cacheRead = max(cacheRead, 0)
        self.cacheWrite = max(cacheWrite, 0)
    }

    /// `[输入, 输出, 缓存读, 缓存写]`（status.rs 的 tokens_of）；不是四个数是 nil
    init?(json x: Any?) {
        guard let l = x as? [Any], l.count >= 4, let i = roundedInt(l[0]), let o = roundedInt(l[1]), let r = roundedInt(l[2]),
              let w = roundedInt(l[3]) else { return nil }
        self.init(input: i, output: o, cacheRead: r, cacheWrite: w)
    }

    /// 四样加起来（每样都不到 10^15：roundedInt）
    public var total: Int { input + output + cacheRead + cacheWrite }

    /// 几个账号的同一段加在一起（折合金额页按模型的）
    public static func + (a: CostTokens, b: CostTokens) -> CostTokens {
        CostTokens(input: a.input + b.input, output: a.output + b.output, cacheRead: a.cacheRead + b.cacheRead, cacheWrite: a.cacheWrite + b.cacheWrite)
    }
}

/// 一段里读缓存的 token 和输入的 token（没走缓存的输入 + 缓存读 + 缓存写：cca 算缓存命中率的分母）：几个账号的缓存命中率照它们
/// 先加起来再算（和 cca 的 cost_total 一个算法，不是把比率平均）
public struct CostHitBase: Sendable, Equatable {
    public let read: Int
    public let input: Int

    public init(read: Int, input: Int) {
        self.read = max(read, 0)
        self.input = max(input, 0)
    }

    /// `[读缓存的, 输入的]`
    init?(json x: Any?) {
        guard let l = x as? [Any], l.count >= 2, let r = roundedInt(l[0]), let i = roundedInt(l[1]) else { return nil }
        self.init(read: r, input: i)
    }

    /// 缓存命中率；没有输入时是 nil
    public var ratio: Double? { input > 0 ? min(Double(read) / Double(input), 1) : nil }

    public static func + (a: CostHitBase, b: CostHitBase) -> CostHitBase { CostHitBase(read: a.read + b.read, input: a.input + b.input) }
}

/// 一个模型在一段（近 12 周、近 30 天）里的
public struct CostModelRange: Sendable, Equatable {
    /// 美分
    public let cents: Int
    public let requests: Int
    /// 其中没有公开价格的请求（只计数、不算钱）
    public let unpricedRequests: Int
    /// 缓存命中率（cca 给的）；这一段没有输入、旧版 cca 是 nil
    public let cacheHit: Double?
    /// 读缓存的、输入的 token（几个账号加起来时用）：电脑上的 cca 给了 token 才有（3.9.1 及以前的只给整个账号的那几行）
    public let hitBase: CostHitBase?
    /// 这一段的 token（输入、输出、缓存读、缓存写）：整个账号的、一台设备的那几行都有（电脑上的 cca 3.9.1 及以前的只给整个账号的）；
    /// 电脑上的账号太多没放的、旧版 cca 是 nil。几个账号加起来的由 CostChart.combinedModels 加（有一份没有就是 nil）
    public let tokens: CostTokens?

    public init(cents: Int, requests: Int = 0, unpricedRequests: Int = 0, cacheHit: Double? = nil, hitBase: CostHitBase? = nil,
                tokens: CostTokens? = nil) {
        self.cents = max(cents, 0)
        self.requests = max(requests, 0)
        self.unpricedRequests = max(unpricedRequests, 0)
        self.cacheHit = cacheHit
        self.hitBase = hitBase
        self.tokens = tokens
    }

    /// 这一段里没有用量（Mac App 的 CostModelRange.isEmpty）
    public var isEmpty: Bool { requests == 0 && cents == 0 }
    /// 都没有公开价格：只计了请求数（金额那一栏写「没有公开价格」）
    public var allUnpriced: Bool { cents == 0 && requests > 0 && unpricedRequests >= requests }

    /// 同一个模型在几份（几个账号、一台电脑上的几份）里的这一段加在一起。token：用过的那几份都给了才加（有一份没给：电脑上的 cca 太旧、
    /// 电脑上的账号太多没放，加出来的会偏小），不然是 nil（不写）；只有 token、没有金额和请求的那几份（没有标价的模型补上的）也加上，
    /// 和读缓存的、输入的一样；缓存命中率照读缓存的、输入的先加起来再算（没有时只有一份用过才照它的）
    public static func sum(_ parts: [CostModelRange]) -> CostModelRange {
        let used = parts.filter { !$0.isEmpty }
        let base = used.allSatisfy { $0.hitBase != nil } ? parts.compactMap(\.hitBase).reduce(CostHitBase(read: 0, input: 0), +) : nil
        let hit = base?.ratio ?? (used.count == 1 ? used[0].cacheHit : nil)
        let tokens = used.allSatisfy { $0.tokens != nil }
            ? parts.compactMap(\.tokens).reduce(CostTokens(input: 0, output: 0, cacheRead: 0, cacheWrite: 0), +) : nil
        return CostModelRange(cents: parts.reduce(0) { $0 + $1.cents }, requests: parts.reduce(0) { $0 + $1.requests },
                              unpricedRequests: parts.reduce(0) { $0 + $1.unpricedRequests }, cacheHit: hit, hitBase: base, tokens: tokens)
    }
}

/// 按模型分开的一项（cca 排在前面的几个）
public struct CostModel: Sendable, Equatable {
    /// 模型名；没按模型记下的那一部分（旧的记录）是 nil
    public let name: String?
    /// cca 的价格表里还没有这个新模型，暂按这个同系列的模型估算（≈）；有公开价格的是 nil
    public let pricedAs: String?
    /// 近 12 周、近 30 天的
    public let weeks: CostModelRange
    public let days: CostModelRange

    public init(name: String?, pricedAs: String?, weeks: CostModelRange, days: CostModelRange) {
        self.name = name
        self.pricedAs = pricedAs
        self.weeks = weeks
        self.days = days
    }

    /// 一行：`[模型名或 null, 近 12 周（美分）, 近 30 天, 暂按哪个模型的价格或 null, [请求数], [其中没有公开价格的], [缓存命中率],
    /// [[读缓存的, 输入的] token], [[输入, 输出, 缓存读, 缓存写] token]]`，后五样都是按周、按天两个（3.8.0 起；以前的 cca 只有前三四样，
    /// 最后一样是后来加的，电脑上的账号多、放不下时也不带）
    init?(row x: Any?) {
        guard let r = x as? [Any], r.count >= 3 else { return nil }
        func at(_ i: Int) -> Any? { i < r.count ? r[i] : nil }
        func pair(_ i: Int) -> (Any?, Any?) {
            let l = at(i) as? [Any] ?? []
            return (l.first, l.count > 1 ? l[1] : nil)
        }
        let req = pair(4), unpriced = pair(5), hit = pair(6), base = pair(7), tk = pair(8)
        func pick(_ p: (Any?, Any?), _ i: Int) -> Any? { i == 0 ? p.0 : p.1 }
        func range(_ cents: Any?, _ i: Int) -> CostModelRange {
            CostModelRange(cents: costCents(cents), requests: costCount(pick(req, i)), unpricedRequests: costCount(pick(unpriced, i)),
                           cacheHit: costRatio(pick(hit, i)), hitBase: CostHitBase(json: pick(base, i)), tokens: CostTokens(json: pick(tk, i)))
        }
        name = r[0] is String ? clean(r[0], 48) : nil
        pricedAs = Texts0.nonEmpty(clean(at(3), 48))
        weeks = range(r[1], 0)
        days = range(r[2], 1)
    }

    public func range(days: Bool) -> CostModelRange { days ? self.days : weeks }
    public func cents(days: Bool) -> Int { range(days: days).cents }

    /// 几份按模型的加在一起（折合金额页合计那一块、「不在列表里的账号」那一行）：同一个模型名的金额、请求数、token 相加
    /// （CostModelRange.sum）；暂按别的模型的价格估算的照头一个说的。没有按模型记下的那一部分（name 是 nil）也加在一起、在最后；
    /// 别的按近 12 周的金额、请求数从多到少
    public static func combined(_ lists: [[CostModel]]) -> [CostModel] {
        var order: [String] = []
        var first: [String: CostModel] = [:], weeks: [String: [CostModelRange]] = [:], days: [String: [CostModelRange]] = [:]
        var priced: [String: String] = [:]
        for m in lists.joined() {
            let k = m.name.map { "m:" + $0 } ?? "-"
            if first[k] == nil {
                order.append(k)
                first[k] = m
            }
            if priced[k] == nil, let p = m.pricedAs { priced[k] = p }
            weeks[k, default: []].append(m.weeks)
            days[k, default: []].append(m.days)
        }
        let rows = order.map { k in
            CostModel(name: first[k]?.name, pricedAs: priced[k], weeks: CostModelRange.sum(weeks[k] ?? []), days: CostModelRange.sum(days[k] ?? []))
        }
        let named = rows.enumerated().filter { $0.element.name != nil }.sorted { a, b in
            let x = a.element.weeks, y = b.element.weeks
            if x.cents != y.cents { return x.cents > y.cents }
            if x.requests != y.requests { return x.requests > y.requests }
            return a.offset < b.offset
        }
        return named.map(\.element) + rows.filter { $0.name == nil }
    }
}

/// 用过这个账号的一台设备（同一个 Team 里的设备经它的服务器同步过来的）
public struct CostDevice: Sendable, Equatable {
    public let name: String
    /// 放上来的那台电脑自己
    public let me: Bool
    /// 近 12 周、近 30 天（美分）
    public let weeks: Int
    public let days: Int
    /// 很久没同步上来了
    public let stale: Bool
    /// 上次同步上来的时间
    public let syncedEpoch: Double?
    /// 这台设备的编号（cca 给的设备 id 的摘要，16 个十六进制字符：几台电脑、几个 Team 放上来的同一台设备都一样，「看哪台设备」照它认）；
    /// 以前的 cca 没给是空的
    public let key: String
    /// 两台以上的设备用过这个账号时这台设备上的那一份：和整个账号一样的样子（各项的起止是账号的；金额、合计、平均、缓存命中率、按模型的
    /// 是这台的，没有请求数、每一项的 token；按模型的每一行带 token，电脑上的 cca 3.9.1 及以前的不带）。只有这一台用过它（那就是整个账号）、
    /// 以前的 cca 是 nil
    public let detail: AccountCost?
}

/// 一个账号的折合金额：按官方 API 的价格把用掉的 token 折成美元（不是实际花费），几台设备加起来的（同一个 Team 里）
public struct AccountCost: Sendable, Equatable {
    /// 开始有记录的时间
    public let sinceEpoch: Double?
    /// 按周：最近 12 周和这一周，按时间排（最后一项是这一周）；中间换过切法的那一项不是 7 天
    public let weeks: [CostPeriod]
    /// 按天：最近 30 天（最后一项是今天）
    public let days: [CostPeriod]
    /// 合计（美分，cca 算好的）：列出的各周、30 天
    public let weeksTotal: Int
    public let daysTotal: Int
    /// 平均每周、每天（美分；一项都没过完、算不出来时是 nil）和平均了几周、几天
    public let averageWeek: Int?
    public let averageDay: Int?
    public let averageWeeks: Int
    public let averageDays: Int
    /// 缓存命中率（0～1，cca 给的）：列出的各周、30 天；没有输入时是 nil
    public let cacheHitWeeks: Double?
    public let cacheHitDays: Double?
    /// 读缓存的、输入的 token（列出的各周、30 天加起来）：几个账号的缓存命中率照它们先加起来再算；以前的 cca、一台设备的是 nil
    public let hitBaseWeeks: CostHitBase?
    public let hitBaseDays: CostHitBase?
    /// 同步没成时 cca 给的状态（not_logged_in、pending、local_only、off、error……）；同步着、cca 没说是空的
    public let sync: String
    /// 还有几台设备没算进来（可能 cca 太旧）、前几台的名字（以前的 cca 没给名字）
    public let missing: Int
    public let missingNames: [String]
    /// 没有公开价格的模型（只计了请求数）和它们近 12 周的请求数；没有、账号太多没带时是空的、0
    public let unpricedModels: [String]
    public let unpricedRequests: Int
    /// 按模型的（cca 排在前面的几个）；那台电脑的账号太多、没带时是 nil
    public let models: [CostModel]?
    /// 用过它的各台设备（3.8.0 起总是带着，以前的 cca 只在两台以上、或者有很久没同步上来的时才有）；账号太多、没带时是空的
    public let devices: [CostDevice]

    /// 一周最多有几个小时（中间换过切法、夏令时的那一项不是 168）：认不得的长度照一周算
    static let maxHours = 24 * 31

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let weekEnd = finiteNumber(j["week_end"]), let dayEnd = finiteNumber(j["day_end"]) else { return nil }
        let since = finiteNumber(j["since"])
        func list(_ k: String) -> [Any] { j[k] as? [Any] ?? [] }
        /// `[按周的, 按天的]` 里的一个
        func half(_ k: String, _ i: Int) -> [Any] {
            let l = list(k)
            return i < l.count ? l[i] as? [Any] ?? [] : []
        }
        let hours = list("week_hours").map { roundedInt($0) ?? 0 }
        let weekAmounts = Array(list("weeks").suffix(20)), dayAmounts = Array(list("days").suffix(40))
        let weeks = Self.periods(weekAmounts, end: weekEnd, since: since, requests: half("req", 0), unpriced: half("unpriced", 0),
                                 tokens: half("tk", 0)) { i in
            let h = i < hours.count ? hours[i] : 0
            return (1...Self.maxHours).contains(h) ? h : 168
        }
        let dates = Self.dates(back: dayAmounts.count, from: j["day_date"])
        let days = Self.periods(dayAmounts, end: dayEnd, since: since, requests: half("req", 1), unpriced: half("unpriced", 1), tokens: half("tk", 1),
                                dates: dates) { _ in 24 }
        guard !weeks.isEmpty || !days.isEmpty else { return nil }
        let hit = list("hit_tokens")
        let models = (j["models"] as? [Any]).map { $0.prefix(16).compactMap { CostModel(row: $0) } }
        let devices = list("devices").prefix(8).compactMap { r -> CostDevice? in
            guard let r = r as? [Any], r.count >= 6 else { return nil }
            let more = r.count > 6 ? r[6] as? [String: Any] : nil
            let detail = more.flatMap { m in m["weeks"] is [Any] ? AccountCost(device: m, weeks: weeks, days: days, since: since) : nil }
            return CostDevice(name: clean(r[0], 48), me: roundedInt(r[1]) == 1, weeks: costCents(r[2]), days: costCents(r[3]),
                              stale: roundedInt(r[4]) == 1, syncedEpoch: finiteNumber(r[5]), key: Self.deviceKey(more?["k"]), detail: detail)
        }
        self.init(since: since, weeks: weeks, days: days, figures: j, hitBase: (CostHitBase(json: hit.first), CostHitBase(json: hit.count > 1 ? hit[1] : nil)),
                  sync: clean(j["sync"], 24), missing: max(roundedInt(j["missing"]) ?? 0, 0),
                  missingNames: list("missing_names").prefix(3).map { clean($0, 48) }.filter { !$0.isEmpty },
                  unpricedModels: list("unpriced_models").prefix(6).map { clean($0, 48) }.filter { !$0.isEmpty },
                  unpricedRequests: costCount(j["unpriced_n"]), models: models, devices: Array(devices))
    }

    /// 一台设备上的那一份（cost_of 给每台设备的 figures）：各项的起止照账号的，金额是这台的（和账号的各项从后往前一一对应）
    private init(device j: [String: Any], weeks: [CostPeriod], days: [CostPeriod], since: Double?) {
        func mine(_ base: [CostPeriod], _ k: String) -> [CostPeriod] {
            let amounts = (j[k] as? [Any] ?? []).suffix(base.count)
            let off = base.count - amounts.count
            return base.enumerated().map { i, p in
                CostPeriod(startEpoch: p.startEpoch, endEpoch: p.endEpoch, cents: i >= off ? costCents(amounts[amounts.startIndex + i - off]) : 0,
                           current: p.current, partial: p.partial, date: p.date)
            }
        }
        self.init(since: since, weeks: mine(weeks, "weeks"), days: mine(days, "days"), figures: j, hitBase: (nil, nil), sync: "", missing: 0,
                  missingNames: [], unpricedModels: [], unpricedRequests: 0,
                  models: (j["models"] as? [Any]).map { $0.prefix(16).compactMap { CostModel(row: $0) } } ?? [], devices: [])
    }

    private init(since: Double?, weeks: [CostPeriod], days: [CostPeriod], figures j: [String: Any], hitBase: (CostHitBase?, CostHitBase?),
                 sync: String, missing: Int, missingNames: [String], unpricedModels: [String], unpricedRequests: Int, models: [CostModel]?,
                 devices: [CostDevice]) {
        func pair(_ k: String) -> (Any?, Any?) {
            let l = j[k] as? [Any] ?? []
            return (l.first, l.count > 1 ? l[1] : nil)
        }
        let sum = pair("sum"), avg = pair("average"), n = pair("average_n"), hit = pair("cache_hit")
        sinceEpoch = since
        self.weeks = weeks
        self.days = days
        weeksTotal = costCents(sum.0)
        daysTotal = costCents(sum.1)
        averageWeek = roundedInt(avg.0).map { max($0, 0) }
        averageDay = roundedInt(avg.1).map { max($0, 0) }
        averageWeeks = costCount(n.0)
        averageDays = costCount(n.1)
        cacheHitWeeks = costRatio(hit.0)
        cacheHitDays = costRatio(hit.1)
        hitBaseWeeks = hitBase.0
        hitBaseDays = hitBase.1
        self.sync = sync
        self.missing = missing
        self.missingNames = missingNames
        self.unpricedModels = unpricedModels
        self.unpricedRequests = unpricedRequests
        self.models = models
        self.devices = devices
    }

    /// 从最后一项结束的时间往前排：每一项接着上一项开始；请求数、token 和金额一一对应（从后往前对齐），日期照给的（按天的）
    private static func periods(_ amounts: [Any], end: Double, since: Double?, requests: [Any], unpriced: [Any], tokens: [Any], dates: [String?] = [],
                                hours: (Int) -> Int) -> [CostPeriod] {
        func back(_ l: [Any], _ i: Int) -> Any? {
            let j = l.count - (amounts.count - i)
            return j >= 0 && j < l.count ? l[j] : nil
        }
        var out: [CostPeriod] = []
        var t = end
        for i in amounts.indices.reversed() {
            let start = t - Double(hours(i)) * 3600
            out.append(CostPeriod(startEpoch: start, endEpoch: t, cents: costCents(amounts[i]), current: i == amounts.count - 1,
                                  partial: since.map { $0 > start } ?? false, requests: costCount(back(requests, i)),
                                  unpricedRequests: costCount(back(unpriced, i)), date: i < dates.count ? dates[i] : nil,
                                  tokens: CostTokens(json: back(tokens, i))))
            t = start
        }
        return out.reversed()
    }

    /// 按天的 n 项各是哪一天：最后一项是 cca 给的今天（YYYY-MM-DD，那台电脑上的本地日期），往前一项早一天（按公历数）；认不出是空的
    static func dates(back n: Int, from x: Any?) -> [String?] {
        guard n > 0, let s = x as? String, let today = costDay(s) else { return [] }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC") ?? .current
        return (0..<n).map { i in
            cal.date(byAdding: .day, value: i - (n - 1), to: today).map { d in
                let c = cal.dateComponents([.year, .month, .day], from: d)
                return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
            }
        }
    }

    /// 设备的编号：16 个小写十六进制字符，不是的不要
    static func deviceKey(_ x: Any?) -> String {
        guard let s = x as? String, s.count == 16, s.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) else { return "" }
        return s
    }

    /// 按周还是按天的那几项
    public func periods(days: Bool) -> [CostPeriod] { days ? self.days : weeks }

    /// 这一周、今天（最后一项）的金额（美分）
    public func current(days: Bool) -> Int { periods(days: days).last.map { $0.current ? $0.cents : 0 } ?? 0 }

    public func total(days: Bool) -> Int { days ? daysTotal : weeksTotal }
    public func average(days: Bool) -> Int? { days ? averageDay : averageWeek }
    public func averageCount(days: Bool) -> Int { days ? averageDays : averageWeeks }
    public func cacheHit(days: Bool) -> Double? { days ? cacheHitDays : cacheHitWeeks }
    public func hitBase(days: Bool) -> CostHitBase? { days ? hitBaseDays : hitBaseWeeks }

    /// 那台设备（CostDevice.key）用过这个账号
    public func used(by key: String) -> Bool { !key.isEmpty && devices.contains { $0.key == key } }

    /// 看一台设备（Mac App 的 CostChart.device）：nil 是所有设备加起来（整个账号）；那台设备是唯一用过它的时就是整个账号；
    /// 没用过它（或者电脑没带按设备的）时是 nil
    public func scoped(_ key: String?) -> AccountCost? {
        guard let key else { return self }
        guard let d = devices.first(where: { !key.isEmpty && $0.key == key }) else { return nil }
        return d.detail ?? self
    }

    /// 几份加在一起的（combined）：不带同步的状态、按设备的
    private init(since: Double?, weeks: [CostPeriod], days: [CostPeriod], totals: (Int, Int), averages: (Int?, Int?), averageCounts: (Int, Int),
                 cacheHits: (Double?, Double?), hitBases: (CostHitBase?, CostHitBase?), unpricedModels: [String], unpricedRequests: Int,
                 models: [CostModel]?) {
        sinceEpoch = since
        self.weeks = weeks
        self.days = days
        weeksTotal = totals.0
        daysTotal = totals.1
        averageWeek = averages.0
        averageDay = averages.1
        averageWeeks = averageCounts.0
        averageDays = averageCounts.1
        cacheHitWeeks = cacheHits.0
        cacheHitDays = cacheHits.1
        hitBaseWeeks = hitBases.0
        hitBaseDays = hitBases.1
        sync = ""
        missing = 0
        missingNames = []
        self.unpricedModels = unpricedModels
        self.unpricedRequests = unpricedRequests
        self.models = models
        devices = []
    }

    /// 同一台电脑上的几份加在一起（折合金额页「不在列表里的账号」那一行：宿主按账号分开放的几份里没去掉的那几份）：各项照从后往前
    /// 一一对应（同一台电脑同一个时候算的，起止一样），起止、日期照项数最多的那一份；金额、请求数、token、合计、平均相加（平均算不出来的
    /// 不算，都算不出来是 nil），平均了几周几天照最多的，开始有记录的时间照最早的；缓存命中率照读缓存的、输入的 token 先加起来再算（有一份
    /// 没给时只有一份有用量才照它的）；按模型的同名相加（CostModel.combined；有一份没带时不带）。没有同步的状态、按设备的。一份都没有是 nil，
    /// 只有一份就是它
    public static func combined(_ parts: [AccountCost]) -> AccountCost? {
        guard let first = parts.first else { return nil }
        guard parts.count > 1 else { return first }
        let since = parts.compactMap(\.sinceEpoch).min()
        func merge(_ lists: [[CostPeriod]]) -> [CostPeriod] {
            guard let base = lists.max(by: { $0.count < $1.count }) else { return [] }
            return base.enumerated().map { i, p in
                let back = base.count - i
                let same = lists.compactMap { l in l.count >= back ? l[l.count - back] : nil }
                let tokens = same.compactMap(\.tokens)
                return CostPeriod(startEpoch: p.startEpoch, endEpoch: p.endEpoch, cents: same.reduce(0) { $0 + $1.cents }, current: p.current,
                                  partial: since.map { $0 > p.startEpoch } ?? false, requests: same.reduce(0) { $0 + $1.requests },
                                  unpricedRequests: same.reduce(0) { $0 + $1.unpricedRequests }, date: p.date,
                                  tokens: tokens.isEmpty ? nil : tokens.dropFirst().reduce(tokens[0], +))
            }
        }
        func average(_ days: Bool) -> Int? {
            let l = parts.compactMap { $0.average(days: days) }
            return l.isEmpty ? nil : l.reduce(0, +)
        }
        func hit(_ days: Bool) -> (Double?, CostHitBase?) {
            let used = parts.filter { $0.total(days: days) > 0 || $0.cacheHit(days: days) != nil }
            let one = used.count == 1 ? used[0].cacheHit(days: days) : nil
            guard used.allSatisfy({ $0.hitBase(days: days) != nil }) else { return (one, nil) }
            let base = parts.compactMap { $0.hitBase(days: days) }.reduce(CostHitBase(read: 0, input: 0), +)
            return (base.ratio ?? one, base)
        }
        var unpriced: [String] = []
        for m in parts.flatMap(\.unpricedModels) where !unpriced.contains(m) { unpriced.append(m) }
        let (hw, hd) = (hit(false), hit(true))
        return AccountCost(since: since, weeks: merge(parts.map(\.weeks)), days: merge(parts.map(\.days)),
                           totals: (parts.reduce(0) { $0 + $1.weeksTotal }, parts.reduce(0) { $0 + $1.daysTotal }),
                           averages: (average(false), average(true)),
                           averageCounts: (parts.map(\.averageWeeks).max() ?? 0, parts.map(\.averageDays).max() ?? 0),
                           cacheHits: (hw.0, hd.0), hitBases: (hw.1, hd.1), unpricedModels: Array(unpriced.prefix(6)),
                           unpricedRequests: parts.reduce(0) { $0 + $1.unpricedRequests },
                           models: parts.allSatisfy({ $0.models != nil }) ? CostModel.combined(parts.map { $0.models ?? [] }) : nil)
    }
}

/// 金额（美分，不小于 0）
func costCents(_ v: Any?) -> Int { max(roundedInt(v) ?? 0, 0) }

/// 次数（不小于 0）
func costCount(_ v: Any?) -> Int { max(roundedInt(v) ?? 0, 0) }

/// 0～1 的比例；没有是 nil
func costRatio(_ v: Any?) -> Double? { finiteNumber(v).map { min(max($0, 0), 1) } }

/// cca 给的公历日期（YYYY-MM-DD）那一天的正午（UTC）；认不出是 nil
func costDay(_ s: String) -> Date? {
    let parts = s.split(separator: "-", omittingEmptySubsequences: false)
    guard parts.count == 3, parts[0].count == 4, parts[1].count == 2, parts[2].count == 2, let y = Int(parts[0]), let m = Int(parts[1]),
          let d = Int(parts[2]), (1...12).contains(m), (1...31).contains(d) else { return nil }
    var cal = Calendar(identifier: .gregorian)
    cal.timeZone = TimeZone(identifier: "UTC") ?? .current
    return cal.date(from: DateComponents(year: y, month: m, day: d, hour: 12))
}

/// 那台电脑的折合金额里不是哪个账号的那几样（cca 的 cost_total）
public struct HostCost: Sendable, Equatable {
    /// 价格表的日期（cca 给的 YYYY-MM-DD）
    public let pricesDate: String
    /// 上次统计的时间；还没统计过是 nil
    public let updatedEpoch: Double?
    /// 正在做第一次统计（要把会话记录全读一遍）
    public let scanning: Bool
    /// 那台电脑近 30 天认不出是哪个账号的（美分，只算它自己的）
    public let unattributed: Int
    /// 账号太多、放不下：各个账号的折合金额没带按模型、按设备的（3.9.8 以前的宿主连「无法识别账号」那一份也不带；起的带着，没有按模型的）
    public let brief: Bool
    /// 那台电脑在设备列表里的编号（和账号的 devices 里同一台的 key 一样）；以前的 cca 没给是空的
    public let me: String
    /// 那台电脑自己认不出是哪个账号的用量（和账号的折合金额一样的样子，按日历的周切）：「无法识别账号」那一组里一台电脑一行，不算进合计
    /// （一台电脑经几个 Team 配对时每一份里都有：App 只认一份）。
    /// 3.9.8 起带着读缓存的、输入的 token 和按模型的（太长时不带按模型的）。没有这种用量、以前的 cca（3.9.8 以前的账号太多时也）没带时是 nil
    public let orphan: AccountCost?
    /// 那台电脑在设备列表里的名字（「无法识别账号」那一行写它）
    public let orphanName: String
    /// 那台电脑上不在账号表里、cca 管过的账号的用量（3.9.8 起；3.9.8～3.9.12 的 cca 还含不经 cca 登录的；以前的 cca、没有时是空的）：它自己
    /// 的那一份，以前经 Team 同步过的另带别的设备的（3.9.11 起）。各组的「不在列表里的账号」，算进合计（一台电脑经几个 Team 配对时每一份里
    /// 都有：App 只认一份）
    public let removed: [HostRemoved]
    /// 最多认几项（三种工具各 status.rs 的 COST_REMOVED 个账号、再加记不出邮箱的那一项还有富余）
    static let removedMax = 32
    /// 那台电脑上的会话（宿主的 sessions_doc：近 14 天、每种工具最多 20 个，最后一条回复新的在前，宿主排好的；App 的「会话用量」）：
    /// 只在那台电脑上统计，不经 Team 同步，只经配对给这台手机。以前的 cca、一个都没有、太长没放（sessionsLeftOut）时是空的
    public let sessions: [HostSession]
    /// 太长、放不下，没带会话用量（宿主给的 `"sessions": false`）：照它说一声，不说成没有会话
    public let sessionsLeftOut: Bool
    /// 同上，按金额挑的（宿主给的 `sessions_by_usd`：近 14 天的会话里每种工具金额最多的 20 个，金额多的在前，宿主排好的；「会话用量」的
    /// 「按金额」）。以前的 cca 没给、太长没放（sessionsByUSDLeftOut）、会话用量都没放时是 nil：按金额看时只排得了 sessions 里的那几个
    public let sessionsByUSD: [HostSession]?
    /// 太长、放不下，没带按金额挑的那一份（宿主给的 `"sessions_by_usd": false`；最后使用的那一份还带着）
    public let sessionsByUSDLeftOut: Bool
    /// 每种工具最多认几个会话（宿主的 SESS_PHONE：每种工具各算各的，App 按工具分组；3.8.13 以前的宿主是一共 20 个，照样认）
    public static let recentMax = 20
    /// 一共最多看几项（三种工具各 recentMax 个还有富余；以后多了工具也不至于没有边）
    static let scanMax = 100

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        pricesDate = clean(j["prices_date"], 16)
        updatedEpoch = finiteNumber(j["updated"])
        scanning = jsonBool(j["scanning"]) ?? false
        unattributed = costCents(j["unattributed"])
        brief = jsonBool(j["brief"]) ?? false
        me = AccountCost.deviceKey(j["me"])
        orphan = AccountCost(json: j["orphan"])
        orphanName = clean((j["orphan"] as? [String: Any])?["name"], 48)
        removed = (j["removed"] as? [Any] ?? []).prefix(Self.removedMax).compactMap { HostRemoved(json: $0) }
        sessions = Self.sessionList(j["sessions"]) ?? []
        sessionsLeftOut = jsonBool(j["sessions"]) == false
        sessionsByUSD = Self.sessionList(j["sessions_by_usd"])
        sessionsByUSDLeftOut = jsonBool(j["sessions_by_usd"]) == false
    }

    /// 宿主给的一份会话（sessions、sessions_by_usd）：前 scanMax 项里坏的不要，每种工具最多 recentMax 个，照宿主排好的先后；不是数组的是 nil
    static func sessionList(_ x: Any?) -> [HostSession]? {
        guard let l = x as? [Any] else { return nil }
        var per: [String: Int] = [:]
        return l.prefix(scanMax).enumerated().compactMap { i, x in
            guard let s = HostSession(json: x, index: i) else { return nil }
            per[s.tool, default: 0] += 1
            return per[s.tool, default: 0] <= recentMax ? s : nil
        }
    }
}

extension HostCost {
    /// 一台电脑经几个 Team 配对时放上来几份（一个配对一份）：账号按 Team 分开放、各份里不重复；这台电脑自己的那几样（认不出账号的用量、
    /// 不在列表里的账号、认不出账号的会话、以前的 cca 给的近 30 天认不出账号的金额）每一份里都一样，加几遍就多算几遍。这几样一台电脑
    /// 只认一份：照给的先后（配对的先后）取头一份有它的（has）。me 一样的算一台电脑；以前的 cca 没给 me 的认不出，一份算一台。
    /// cost 取一项的那台电脑的折合金额那几样，没有的不要
    public static func perMachine<T>(_ items: [T], cost: (T) -> HostCost?, has: (HostCost) -> Bool) -> [T] {
        var seen = Set<String>()
        return items.filter { x in
            guard let c = cost(x), has(c) else { return false }
            return c.me.isEmpty || seen.insert(c.me).inserted
        }
    }
}

/// 那台电脑上不在账号表里、cca 管过的账号（删掉了的、Team 不再分配而移出的；3.9.8～3.9.12 的 cca 还含不经 cca 登录的）的用量（宿主的 removed_doc，
/// 3.9.8 起）：一种工具里一个账号的
/// （带 aid）或者并成的一项（不带）。cost 是那台电脑自己的那一份；以前经 Team 同步过的账号另带别的设备的那几份（others，3.9.11 起）
public struct HostRemoved: Sendable, Equatable {
    /// claude、codex、agy
    public let tool: String
    /// 几个账号
    public let accounts: Int
    /// 账号摘要（和账号的 aid 一样算：经 Team 同步过的用那个 Team 的盐，3.9.13 起不管经哪个配对放上来；没经 Team 同步过的用这个配对的盐）：
    /// 别的电脑列着这个账号、那一行用过它的设备里有这台电脑时，这台的这一份已经在
    /// 那一行里了，App 不再加（Pages.costRemoved）。并成的一项、那台电脑不在 Team 里时是空的
    public let aid: String
    /// 那台电脑自己的那一份（不带按设备的、同步的状态）；它没用过、只有别的设备用过的账号是 nil（3.9.11 起；以前的 App 不认这样的项）
    public let cost: AccountCost?
    /// 别的设备经 Team 同步来的那几份（宿主的 others：以前同步过、现在不在它账号表里的账号；Brief 时不放）
    public let others: [HostRemovedShare]
    /// 最多认几台别的设备（宿主的 COST_DEVICES 还有富余）
    static let othersMax = 16

    public init(tool: String, accounts: Int, aid: String = "", cost: AccountCost?, others: [HostRemovedShare] = []) {
        self.tool = tool
        self.accounts = max(accounts, 1)
        self.aid = aid
        self.cost = cost
        self.others = aid.isEmpty ? [] : others
    }

    /// `{"tool", "n": 几个账号, "aid", "cost": 和账号的一样, "others": [{"k", "name", "stale", "cost"}]}`：没有工具的、cost 和 others
    /// 都没有的不要；aid 不是 32 个小写十六进制字符的当没有（没有 aid 的不认 others：去不了重）；others 里坏的、编号重复的不要
    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        let tool = clean(j["tool"], 16)
        let aid = (j["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
        var others: [HostRemovedShare] = []
        if !aid.isEmpty {
            for o in (j["others"] as? [Any] ?? []).prefix(Self.othersMax) {
                guard let s = HostRemovedShare(json: o), !others.contains(where: { $0.key == s.key }) else { continue }
                others.append(s)
            }
        }
        let cost = AccountCost(json: j["cost"])
        guard !tool.isEmpty, cost != nil || !others.isEmpty else { return nil }
        self.init(tool: tool, accounts: roundedInt(j["n"]) ?? 1, aid: aid, cost: cost, others: others)
    }
}

/// 不在那台电脑账号表里的一个账号在别的一台设备上的那一份（宿主的 removed_doc 的 others 的一项，3.9.11 起）
public struct HostRemovedShare: Sendable, Equatable {
    /// 设备的编号（和账号的 devices 里同一台的 key、那台电脑的 HostCost.me 一样）
    public let key: String
    /// 设备的名字
    public let name: String
    /// 很久没同步了
    public let stale: Bool
    /// 那台设备的那一份（不带按设备的、同步的状态）
    public let cost: AccountCost

    public init(key: String, name: String, stale: Bool = false, cost: AccountCost) {
        self.key = key
        self.name = name
        self.stale = stale
        self.cost = cost
    }

    /// `{"k": 设备的编号, "name", "stale": true, "cost"}`：编号不对、没有按周按天的不要
    init?(json x: Any?) {
        guard let j = x as? [String: Any], let cost = AccountCost(json: j["cost"]) else { return nil }
        let key = AccountCost.deviceKey(j["k"])
        guard !key.isEmpty else { return nil }
        self.init(key: key, name: clean(j["name"], 48), stale: jsonBool(j["stale"]) ?? false, cost: cost)
    }
}

/// 那台电脑上最近的一个会话（宿主的 sessions_doc 给的一项：`[工具, 账号编号, 目录, 开始, 最后, 美分, 请求数, [输入, 输出, 缓存读, 缓存写],
/// 记号, 其中补上的美分, 没算钱的请求数, [模型…], 内容简介, 评审, 续接]`，取自 cca 的 cost_sessions，PROTOCOL 2.2；后面没有的几样不写）。会话的
/// id 不放上来：能续接的（HostResume）只有按配对算的编号
public struct HostSession: Sendable, Equatable, Identifiable {
    /// claude、codex、agy
    public let tool: String
    /// 用过的账号在这个配对里的编号（AccountStatus.id；用过几个的是头一个）；认不出是哪个账号的（不经 cca 直接登录的……）是 nil
    public let account: String?
    /// 工作目录（宿主把主目录写成了 ~）；没记下的是 nil
    public let dir: String?
    /// 第一条、最后一条回复的时间（那台电脑的钟）；开始晚于最后的当作同一刻
    public let firstEpoch: Double
    public let lastEpoch: Double
    /// 美分
    public let cents: Int
    public let requests: Int
    /// token：不是四个数时是 nil
    public let tokens: CostTokens?
    /// 金额前面写什么（宿主的 sess_mark，Mac App 的 CostSession.allUnpriced、estimated）：2 是请求都用的没有公开价格的模型，1 是有按同系列的
    /// 标价估算的新模型，0 是都照标价算的（还没给这一样的宿主也是 0）
    public let mark: Int
    /// 其中照 Claude Code 自己记的合计补上的（美分，会话记录里没有的那部分；cca 的 gap_usd）
    public let gapCents: Int
    /// 用的模型没有公开价格、没算进金额的请求数
    public let unpricedRequests: Int
    /// 金额最多的几个模型（cca 给的，最多 3 个，金额多的在前）
    public let models: [HostSessionModel]
    /// 内容简介（会话的标题，没有标题的是说的头一句、最后一句）；没有的、以前的宿主没给的是 nil
    public let topic: String?
    /// 并行评审评过它（Claude Code 的会话）；没评过的是 nil
    public let reviewed: SessionReviewed?
    /// 这是评审自己的对话：评的那个会话的内容简介（说不出来的是 ""）；不是评审的对话是 nil
    public let reviewOf: String?
    /// 怎么续接它；这台手机续接不了那台电脑上的会话（HostStatus.canResume）、这个会话续接不了的（记录没了、评审自己的对话）是 nil
    public let resume: HostResume?
    /// 在那台电脑给的列表（sessions 或者 sessions_by_usd）里第几个（宿主排好的先后）
    public let index: Int

    /// 内容简介最多认几个字（宿主的 TOPIC_PHONE 还有富余）
    static let topicMax = 80

    public var id: Int { index }
    /// 都没有公开价格（金额写「没有公开价格」）
    public var allUnpriced: Bool { mark == 2 }
    /// 有按同系列的标价估算的新模型（金额前面加「≈」）
    public var estimated: Bool { mark == 1 }

    public init(tool: String, account: String?, dir: String?, firstEpoch: Double, lastEpoch: Double, cents: Int, requests: Int,
                tokens: CostTokens?, mark: Int = 0, gapCents: Int = 0, unpricedRequests: Int = 0, models: [HostSessionModel] = [],
                topic: String? = nil, reviewed: SessionReviewed? = nil, reviewOf: String? = nil, resume: HostResume? = nil, index: Int) {
        self.tool = tool
        self.account = account
        self.dir = dir
        self.firstEpoch = min(firstEpoch, lastEpoch)
        self.lastEpoch = lastEpoch
        self.cents = max(cents, 0)
        self.requests = max(requests, 0)
        self.tokens = tokens
        self.mark = (0...2).contains(mark) ? mark : 0
        self.gapCents = max(gapCents, 0)
        self.unpricedRequests = max(unpricedRequests, 0)
        self.models = models
        self.topic = topic
        self.reviewed = reviewed
        self.reviewOf = reviewOf
        self.resume = resume
        self.index = index
    }

    /// 宿主给的一项；不是数组、没有工具、没有最后的时间的不要；模型里不像样的不要。以后在后面加的几样不管
    init?(json x: Any?, index: Int) {
        guard let l = x as? [Any], l.count >= 7, let last = finiteNumber(l[4]) else { return nil }
        let tool = clean(l[0], 16)
        guard !tool.isEmpty else { return nil }
        let account = (l[1] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
        self.init(tool: tool, account: account, dir: Texts0.nonEmpty(clean(l[2], 256)), firstEpoch: finiteNumber(l[3]) ?? last, lastEpoch: last,
                  cents: costCents(l[5]), requests: costCount(l[6]), tokens: l.count > 7 ? CostTokens(json: l[7]) : nil,
                  mark: l.count > 8 ? roundedInt(l[8]) ?? 0 : 0, gapCents: l.count > 9 ? costCents(l[9]) : 0,
                  unpricedRequests: l.count > 10 ? costCount(l[10]) : 0,
                  models: l.count > 11 ? (l[11] as? [Any] ?? []).prefix(3).compactMap(HostSessionModel.init(json:)) : [],
                  topic: l.count > 12 ? Texts0.nonEmpty(clean(l[12], Self.topicMax)) : nil,
                  reviewed: l.count > 13 ? SessionReviewed(json: l[13]) : nil,
                  reviewOf: l.count > 13 && l[13] is String ? clean(l[13], Self.topicMax) : nil,
                  resume: l.count > 14 ? HostResume(json: l[14]) : nil, index: index)
    }
}

/// 怎么续接以前的一个会话（宿主的 Again 给的：`[会话的编号, 用哪个账号]`；会话用量的第 15 样、评审导图的第 8 样）：那台电脑让这台手机续接会话时才有
public struct HostResume: Sendable, Equatable {
    /// 会话的编号（16 个小写的十六进制字符，按配对算的）：续接时带回去（LAUNCH 的 s）
    public let id: String
    /// 原来的账号在这个配对里的编号（AccountStatus.id）；nil：它在这里用不了（不在那台电脑的账号表里了、Team 不再分配、这个配对看不到），先选一个
    public let account: String?

    public init(id: String, account: String? = nil) {
        self.id = id
        self.account = account
    }

    /// 宿主给的一项；不是数组、编号不是那个样子的是 nil
    init?(json x: Any?) {
        guard let l = x as? [Any], let id = l.first as? String, lowerHex(id, 16) else { return nil }
        self.init(id: id, account: l.count > 1 ? (l[1] as? String).flatMap { lowerHex($0, 16) ? $0 : nil } : nil)
    }
}

/// 会话里的一个模型（宿主的 sess_models 给的一项：`[模型名, 美分, 请求数, 没算钱的请求数, 按谁的价格估算]`；Mac App 展开以后的「模型」）
public struct HostSessionModel: Sendable, Equatable {
    /// 模型名；会话记录里没写的是 ""（写「未记录模型名」）
    public let name: String
    public let cents: Int
    public let requests: Int
    public let unpricedRequests: Int
    /// 价格表里还没有、暂按哪个模型的标价估算的（金额前面加「≈」）；照标价算的是 nil
    public let pricedAs: String?

    public init(name: String, cents: Int, requests: Int, unpricedRequests: Int = 0, pricedAs: String? = nil) {
        self.name = name
        self.cents = max(cents, 0)
        self.requests = max(requests, 0)
        self.unpricedRequests = max(unpricedRequests, 0)
        self.pricedAs = pricedAs
    }

    /// 宿主给的一项；不是数组、不到四样、模型名不是字符串的不要
    init?(json x: Any?) {
        guard let l = x as? [Any], l.count >= 4, l[0] is String else { return nil }
        self.init(name: clean(l[0], 48), cents: costCents(l[1]), requests: costCount(l[2]), unpricedRequests: costCount(l[3]),
                  pricedAs: l.count > 4 ? Texts0.nonEmpty(clean(l[4], 48)) : nil)
    }

    /// 请求都没算钱（金额写「没有公开价格」；同 Mac App 的 allUnpriced）
    public var allUnpriced: Bool { cents == 0 && requests > 0 && unpricedRequests >= requests }
}

/// 这个配对所在的 Team（cca 的 config.teams 里那一项）：手机上的「共享与同步」页
public struct HostTeam: Sendable, Equatable {
    public let name: String
    /// 那台电脑在这个 Team 里是 admin（管理员）还是 member
    public let role: String
    /// 别的管理员授予的管理员（不是建 Team 的那台）
    public let coadmin: Bool
    /// local、pending、ok、removed、lost、error……（PROTOCOL 4.14）
    public let state: String
    /// 没同步成、被移除时 cca 给的原因
    public let error: String
    /// 配置同步到第几版（0 是还没同步过）
    public let seq: Int
    /// 分给那台电脑几个账号
    public let accounts: Int
    /// 那台电脑在 Team 里叫什么
    public let device: String
    /// 服务器的地址（主机名和端口）
    public let host: String
    public let joinedEpoch: Double?
    /// 服务器比那台电脑上的 cca 要的旧、要更新：为什么（cca 给的）；不用更新是 nil
    public let update: String?
    /// 浏览器服务是哪一档、给几个账号启用了（cca 4.1.0 起）；没激活、旧版的宿主是 nil
    public let plan: HostBrowserPlan?
    /// 这台服务器的入口（主机:端口；管理员还没加过是空的）：这台手机连不上服务器自己的地址时经它们走（Route.swift）。
    /// 这个 Team 用不了入口、旧版的宿主是 nil
    public let entries: [String]?
    /// 那台电脑现在经哪个入口连服务器（主机:端口）；直接连的是 nil
    public let via: String?

    init?(json x: Any?) {
        guard let j = x as? [String: Any] else { return nil }
        name = clean(j["name"], 64)
        role = clean(j["role"], 16)
        coadmin = jsonBool(j["coadmin"]) ?? false
        state = clean(j["state"], 16)
        error = clean(j["error"], 160)
        seq = max(roundedInt(j["seq"]) ?? 0, 0)
        accounts = max(roundedInt(j["accounts"]) ?? 0, 0)
        device = clean(j["device"], 64)
        host = clean(j["host"], 128)
        joinedEpoch = finiteNumber(j["joined"])
        update = j["update"] is String ? clean(j["update"], 160) : nil
        plan = HostBrowserPlan(json: j["plan"])
        if let l = j["entries"] as? [Any] {
            var out = [String]()
            for e in l {
                let s = clean(e, Routes.entryMax)
                if !s.isEmpty, !out.contains(s), out.count < Routes.altMax { out.append(s) }
            }
            entries = out
            let v = clean(j["via"], Routes.entryMax)
            via = out.contains(v) ? v : nil
        } else {
            entries = nil
            via = nil
        }
    }

    /// 能管理这个 Team：建 Team 的那台（role 是 admin）和别的管理员（role 是 member、coadmin 是 true：建 Team 的那台给的），
    /// 和 Mac App 的 TeamEntry 一样
    public var isAdmin: Bool { role == "admin" || coadmin }
    /// 建 Team 的那台（拿着根密钥）
    public var isOwner: Bool { role == "admin" }
    /// 要用户知道的（Mac App 的 TeamState.failing：侧栏「共享与同步」那一行的「Team 要处理」）：被移除了、记录没了、没同步成，
    /// 和认不出的状态；ok、pending、local 不算
    public var failing: Bool { !["ok", "pending", "local"].contains(state) }
}

/// 一个 Team 的浏览器服务（HostTeam 的 plan，辅助程序 status.rs 的 team_of，取自 PROTOCOL 4.14 的 browser_plan；cca 4.1.0 起）：哪一档套餐、
/// 给几个账号启用了独立浏览器。和账号自己的套餐（AccountStatus 的 plan、tier）是两回事，档次的取值和画法一样
public struct HostBrowserPlan: Sendable, Equatable {
    /// free、pro、max、ultra……
    public let id: String
    /// 档位的名字（原样显示）和档次（entry、standard、advanced、premium：TierMark 照它画）
    public let label: String
    public let tier: String
    public let used: Int
    public let max: Int
    /// 付费的什么时候到期；免费的没有
    public let expiresEpoch: Double?
    public let expired: Bool
    /// 到期以后接着用的那一档的名字（`then`）；后面没有了是 nil
    public let laterLabel: String?

    init?(json x: Any?) {
        guard let j = x as? [String: Any], let id = Texts0.nonEmpty(clean(j["id"], 16)) else { return nil }
        self.id = id
        label = Texts0.nonEmpty(clean(j["label"], 24)) ?? id.capitalized
        tier = clean(j["tier"], 16)
        used = Swift.max(roundedInt(j["used"]) ?? 0, 0)
        max = Swift.max(roundedInt(j["max"]) ?? 0, 0)
        expiresEpoch = finiteNumber(j["exp"])
        expired = jsonBool(j["expired"]) ?? false
        laterLabel = Texts0.nonEmpty(clean(j["then"], 24))
    }

    /// 付费的（免费的没有到期这回事）
    public var paid: Bool { id != "free" }
}
