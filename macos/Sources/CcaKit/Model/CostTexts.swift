import Foundation

// 折合金额（cca 给的 cost、cost_total，PROTOCOL 2.2）的文字：金额、token 数、日期和提示。数字都照 cca 给的，不重算平均、合计。

extension Texts {
    // MARK: 数字

    /// 金额：0 写 `$0`，不到一分写 `<$0.01`，不到 100 带两位小数（`$12.35`），再大取整、加千分位（`$123`、`$1,235`）。
    /// 不是美元的（cca 现在只给 USD）前面写货币代码：`EUR 12.35`。
    static func money(_ v: Double, currency: String = "USD") -> String {
        let sign = moneySign(currency)
        guard v.isFinite, v > 0 else { return sign + "0" }
        if v < 0.01 { return "<" + sign + "0.01" }
        let cents = (v * 100).rounded()
        if cents < 10000 { return sign + String(format: "%.2f", cents / 100) }
        return sign + grouped(Int(v.rounded()))
    }

    /// 纵轴的刻度：去掉末尾的 0（`$0`、`$2.5`、`$0.25`、`$1,250`）
    static func moneyAxis(_ v: Double, currency: String = "USD") -> String {
        let sign = moneySign(currency)
        guard v.isFinite, v > 0 else { return sign + "0" }
        if v >= 1000, v == v.rounded() { return sign + grouped(Int(v)) }
        var s = String(format: "%.2f", v)
        while s.hasSuffix("0") { s.removeLast() }
        if s.hasSuffix(".") { s.removeLast() }
        return sign + s
    }

    private static func moneySign(_ currency: String) -> String {
        currency.uppercased() == "USD" || currency.isEmpty ? "$" : currency + " "
    }

    /// 整数加千分位：`1,234,567`
    static func grouped(_ n: Int) -> String {
        let digits = String(n.magnitude)
        var out = ""
        for (i, ch) in digits.enumerated() {
            if i > 0, (digits.count - i) % 3 == 0 { out.append(",") }
            out.append(ch)
        }
        return (n < 0 ? "-" : "") + out
    }

    /// token 数：不到一千照写，再大写成 `1.2K`、`3.4M`、`1.2B`（100 以上不带小数：`210M`；四舍五入以后到一千的进一级：`1M`，不写 `1000K`）
    static func tokens(_ n: Int) -> String {
        guard n >= 1000 else { return "\(max(n, 0))" }
        var value = Double(n), unit = ""
        for u in ["K", "M", "B"] where value >= 999.5 {
            value /= 1000
            unit = u
        }
        var s = String(format: value >= 99.95 ? "%.0f" : "%.1f", value)
        if s.hasSuffix(".0") { s.removeLast(2) }
        return s + unit
    }

    /// 一项的 token：「输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」
    static func costTokens(_ t: CostTokens) -> String {
        "输入 \(tokens(t.input)) · 输出 \(tokens(t.output)) · 缓存读 \(tokens(t.cacheRead)) · 缓存写 \(tokens(t.cacheWrite))"
    }

    // MARK: 日期

    /// cca 给的本地日期（`2026-11-07`）：年、月、日；格式不对是 nil
    static func costDateParts(_ s: String) -> (year: Int, month: Int, day: Int)? {
        let parts = s.split(separator: "-", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0].count == 4, let y = Int(parts[0]), let m = Int(parts[1]), let d = Int(parts[2]),
              (1...12).contains(m), (1...31).contains(d) else { return nil }
        return (y, m, d)
    }

    /// 价格表的日期：「2026 年 11 月 1 日」（认不出就原样）
    static func costPricesDate(_ s: String) -> String {
        guard let p = costDateParts(s) else { return s }
        return "\(p.year) 年 \(p.month) 月 \(p.day) 日"
    }

    /// 一天在本地的哪个时刻（取正午，算星期几、写日期用）：有 `date` 用它（cca 按本地日期给的公历 YYYY-MM-DD），没有用这一项的正中间。
    /// 按公历解析（系统的日历设成佛历、和历时，calendar 里的“2026 年”是另一年），时区跟着 calendar
    private static func costDayEpoch(_ p: CostPeriod, calendar: Calendar) -> Double {
        var gregorian = Calendar(identifier: .gregorian)
        gregorian.timeZone = calendar.timeZone
        if let s = p.date, let d = costDateParts(s),
           let t = gregorian.date(from: DateComponents(year: d.year, month: d.month, day: d.day, hour: 12)) {
            return t.timeIntervalSince1970
        }
        return (p.startEpoch + p.endEpoch) / 2
    }

    /// 一项的起止（鼠标指着柱子时、读屏）：「11 月 4 日–11 日」「10 月 27 日–11 月 3 日」；在本地零点结束的（按日历切的周）写到前一天：
    /// 「11 月 3 日–9 日」。一天写「11 月 6 日 周五」。不是今年的带年份
    static func costRange(_ p: CostPeriod, granularity g: CostGranularity, now: Double, calendar: Calendar = .current) -> String {
        if g == .day {
            let t = costDayEpoch(p, calendar: calendar)
            let wd = calendar.component(.weekday, from: Date(timeIntervalSince1970: t))
            return dayText(t, now: now, calendar: calendar) + " 周" + weekdays[((wd - 1) % 7 + 7) % 7]
        }
        let end = Date(timeIntervalSince1970: p.endEpoch)
        let last = calendar.startOfDay(for: end) == end ? p.endEpoch - 1 : p.endEpoch
        let start = dayText(p.startEpoch, now: now, calendar: calendar)
        let a = calendar.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: p.startEpoch))
        let b = calendar.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: last))
        if a.year == b.year && a.month == b.month {
            return a.day == b.day ? start : start + "–\(b.day ?? 0) 日"
        }
        return start + "–" + dayText(last, now: now, calendar: calendar)
    }

    /// 柱子下面的日期：按周的是这一项从哪天开始（「11/4」），还没过完的写「本周」；按天的是那一天（「11/6」），今天写「今天」
    static func costLabel(_ p: CostPeriod, granularity g: CostGranularity, calendar: Calendar = .current) -> String {
        if p.current { return g == .week ? "本周" : "今天" }
        if g == .day, let s = p.date, let d = costDateParts(s) { return "\(d.month)/\(d.day)" }
        let t = g == .day ? costDayEpoch(p, calendar: calendar) : p.startEpoch
        let c = calendar.dateComponents([.month, .day], from: Date(timeIntervalSince1970: t))
        return "\(c.month ?? 0)/\(c.day ?? 0)"
    }

    // MARK: 句子

    /// 鼠标指着一根柱子时（和读屏）：「11 月 4 日–11 日：$1,021.40 · 2,210 次请求」，还没过完的「本周到现在（11 月 4 日–11 日）：…」
    /// 「今天到现在：…」；只看一台设备（本机、另一台）时没有请求数（cca 只给整个账号的）。这一项开始时还没有记录、有没有公开价格的模型时补一句
    static func costBarDetail(_ bar: CostBar, granularity g: CostGranularity, scope: CostScope, currency: String,
                              now: Double, calendar: Calendar = .current) -> String {
        let p = bar.period
        let head: String
        if p.current {
            head = g == .week ? "本周至今（" + costRange(p, granularity: g, now: now, calendar: calendar) + "）" : "今天"
        } else {
            head = costRange(p, granularity: g, now: now, calendar: calendar)
        }
        var s = head + "：" + money(bar.usd, currency: currency)
        if scope == .all, p.requests > 0 { s += " · " + grouped(p.requests) + " 次请求" }
        var notes: [String] = []
        if p.partial { notes.append("这一项开始时还没有记录，可能偏小") }
        if scope == .all, p.unpricedRequests > 0 { notes.append("其中 \(grouped(p.unpricedRequests)) 次请求的模型没有公开价格，未计入金额") }
        return s + notes.map { "；" + $0 }.joined()
    }

    /// 图下面那一行（鼠标没指着柱子时）：按周「本周 $483.51 · 平均每周 $988.78（7 周）· 近 12 周合计 $8,052 · 缓存命中 97.3%」，
    /// 按天「今天 $38.91 · 平均每天 $140.20（29 天）· 近 30 天合计 $4,200 · 缓存命中 97.5%」。都是 cca 给的 summary，平均算不出来（一项都没过完）时不写，
    /// 缓存命中率 cca 没给（没有输入、旧版 cca）时不写
    static func costCaption(_ s: CostSummary, granularity g: CostGranularity, currency: String) -> String {
        let (current, average, count, total): (String, Double?, String?, String)
        switch g {
        case .week:
            (current, average, total) = ("本周 " + money(s.currentUSD, currency: currency), s.averageUSD,
                                         "近 12 周合计 " + money(s.weeksUSD, currency: currency))
            count = s.averageWeeks > 0 ? "（\(s.averageWeeks) 周）" : nil
        case .day:
            (current, average, total) = ("今天 " + money(s.todayUSD, currency: currency), s.averageDayUSD,
                                         "近 30 天合计 " + money(s.daysUSD, currency: currency))
            count = s.averageDays > 0 ? "（\(s.averageDays) 天）" : nil
        }
        let avg = average.map { (g == .week ? "平均每周 " : "平均每天 ") + money($0, currency: currency) + (count ?? "") }
        let hit = costCacheHit(s.cacheHit(g)).map { "缓存命中 " + $0 }
        return ([current] + (avg.map { [$0] } ?? []) + [total] + (hit.map { [$0] } ?? [])).joined(separator: " · ")
    }

    /// 缓存命中率（cca 给的 0～1）：「97.3%」，千分之一往下取（没到 100% 的不写成 100%）；cca 没给（没有输入、旧版 cca）时是 nil
    static func costCacheHit(_ v: Double?) -> String? {
        guard let v, v.isFinite else { return nil }
        let tenths = Int((min(max(v, 0), 1) * 1000 + 1e-6).rounded(.down))
        return (tenths % 10 == 0 ? "\(tenths / 10)" : "\(tenths / 10).\(tenths % 10)") + "%"
    }

    /// 一直显示的小字：按谁的价格折算、价格表是哪天的，不是实际花费
    static func costFootnote(_ tools: [ToolID], pricesDate: String?) -> String {
        var vendors: [String] = []
        for t in tools {
            let v: String
            switch t {
            case .claude: v = "Anthropic"
            case .codex: v = "OpenAI"
            case .agy: v = "Google"
            default: continue
            }
            if !vendors.contains(v) { vendors.append(v) }
        }
        let who = vendors.isEmpty ? "官方 API" : " " + vendors.joined(separator: "、") + " 官方 API"
        return "按\(who) 的价格折算" + (pricesDate.map { "（价格表 \(costPricesDate($0))）" } ?? "") + "，不是实际花费：订阅并不按此收费。"
    }

    /// 同步的状态、还没算进来的设备（看所有设备时，只在要说的时候有）：
    /// not_logged_in、pending、local_only、off 说一句（灰字）；error（和不认识的状态）、30 天内用过却没同步过金额的设备（missing）、
    /// 很久没同步上来的设备说一句（橙色）。ok 不说。撤销了的设备不提醒（数字本来就是撤销前同步来的）。cca 给的诊断（diag）不说。
    /// 只看一台设备时只说那一台的：本机什么都不说（这台设备自己的数字不经同步，别的设备没算进来、没同步上来不影响它），
    /// 另一台设备说它很久没同步上来
    static func costNotes(_ c: AccountCost, scope: CostScope = .all, now: Double, calendar: Calendar = .current) -> [CostNote] {
        guard scope == .all else {
            guard let d = CostChart.device(c, scope: scope) else { return [] }
            return [costStale(d, now: now, calendar: calendar)].compactMap { $0 }.map { CostNote(text: $0, warning: true) }
        }
        var out: [CostNote] = []
        // cca 没给 sync 时（syncState 当作 local_only）不知道为什么只有这台设备，不说
        switch c.sync?.state.shown {
        case .notLoggedIn?: out.append(CostNote(text: "这台设备未登录这个账号，显示的是上次同步的数据"))
        case .pending?: out.append(CostNote(text: "尚未与其他设备同步"))
        case .localOnly?: out.append(CostNote(text: "只统计了这台设备：这个账号不是 Team 分配的，或这台设备无法使用那个 Team 的服务器"))
        case .off?: out.append(CostNote(text: "只统计了这台设备：这台设备关闭了设备统计"))
        case .error?: out.append(CostNote(text: "上次同步失败" + (c.sync?.message.map { "：" + $0 } ?? ""), warning: true))
        default: break
        }
        let missing = c.sync?.missing ?? []
        if !missing.isEmpty {
            out.append(CostNote(text: "还有 \(missing.count) 台设备未统计在内（\(names(missing.map(\.name)))，可能 cca 版本太旧）", warning: true))
        }
        for d in c.devices {
            if let text = costStale(d, now: now, calendar: calendar) { out.append(CostNote(text: text, warning: true)) }
        }
        return out
    }

    /// 一台很久没同步上来的设备（cca 标的 `stale`；这台设备自己、撤销了的不说）：「office-imac 周四 15:00 以后的还没同步上来」
    static func costStale(_ d: CostDevice, now: Double, calendar: Calendar = .current) -> String? {
        guard d.stale, !d.revoked, !d.isMe else { return nil }
        return d.syncedEpoch.map { spaced(d.name, pastTime($0, now: now, calendar: calendar)) + " 之后的数据还没同步过来" }
            ?? d.name + " 最近的用量还没同步过来"
    }

    /// 「a、b、c」，再多写「a、b、c 等」（几台前面已经说了）
    private static func names(_ list: [String]) -> String {
        list.count <= 3 ? list.joined(separator: "、") : list.prefix(3).joined(separator: "、") + " 等"
    }

    private static func spaced(_ a: String, _ b: String) -> String { a + " " + b }

    /// 还没有记录（这个账号在这台设备上没用过，别的设备也没同步来）
    static func costEmpty(_ tool: ToolID) -> String {
        "还没有记录：用 \(cliProduct(tool)) 工作后会显示在这里。"
    }

    /// 还没统计过，现在也没在统计（上次没统计成，或者用户走开了）：App 过一会儿自己再试
    static let costNotScanned = "尚未统计：稍后会自动统计，也可以点「刷新」。"

    /// 从什么时候开始有记录，哪些会话算不进来（显示细节时）
    static func costSince(_ epoch: Double, tool: ToolID, now: Double, calendar: Calendar = .current) -> String {
        let since = "从 " + dayText(epoch, now: now, calendar: calendar) + "开始有记录。"
        switch tool {
        case .codex: return since + "Codex 0.157 及以后的会话才带有账号信息，更早的无法统计。"
        case .agy: return since + "只有用 cca 启动的 Antigravity 会话能识别账号，直接运行 agy 的会计入「无法识别账号」。"
        default: return since
        }
    }

    /// 没有公开价格的模型（显示细节时）：「这些模型没有公开价格，只计了请求数：x、y（近 12 周 4 次请求）」
    static func costUnpriced(_ models: [String], requests: Int) -> String? {
        guard !models.isEmpty else { return nil }
        return "这些模型没有公开价格，只统计了请求数：" + models.joined(separator: "、") + (requests > 0 ? "（近 12 周 \(grouped(requests)) 次请求）" : "")
    }

    /// 上次和别的设备同步成功（显示细节时）
    static func costSynced(_ epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        "上次与其他设备同步：" + pastTime(epoch, now: now, calendar: calendar)
    }

    /// 设备的叫法（折合金额页各台设备那一行）：这台设备「studio-mac（这台）」，撤销了的「old-mini（已撤销）」
    static func costDeviceName(_ d: CostDevice) -> String {
        d.name + (d.isMe ? "（这台）" : d.revoked ? "（已撤销）" : "")
    }

    /// 设备菜单里的一台（cost_total.devices 里别的设备）：撤销了的「old-mini（已撤销）」，很久没同步上来的「office-imac（很久没同步）」
    /// （折合金额页那一行是名字后面一个橙色的钟，菜单里只能写字）
    static func costMenuName(_ d: CostTotalDevice) -> String {
        d.name + (d.revoked ? "（已撤销）" : d.stale ? "（很久没同步）" : "")
    }

    /// 账号页「折合金额」一根柱子也没有时：「最近 12 周没有用量。」「这台设备最近 30 天没有用量。」「bob-mini 最近 12 周没有用量。」
    /// （设备名和后面的中文之间空一格；cca 没列那台设备时不说是谁）
    static func costNoUsage(_ scope: CostScope, total: CostTotal?, granularity g: CostGranularity) -> String {
        let what = g == .week ? "最近 12 周没有用量。" : "最近 30 天没有用量。"
        switch scope {
        case .all: return what
        case .me: return "这台设备" + what
        case .device(let id): return total?.device(id).map { spaced($0.name, what) } ?? what
        }
    }

    /// 折合金额页一个账号都不列时：看另一台设备时说它最近没用过这里的账号（启用的工具里没有它用过的），别的时候是还没有账号
    static func costNoAccounts(_ scope: CostScope, total: CostTotal?) -> String {
        if case .device(let id) = scope {
            return (total?.device(id).map { $0.name + " " } ?? "那台设备") + "最近没有用过这里的账号。"
        }
        return "还没有 Claude、ChatGPT、Gemini 账号。"
    }

    /// 折合金额页合计那一块的读屏标签
    static func costTotalLabel(_ scope: CostScope, total: CostTotal?) -> String {
        switch scope {
        case .all: return "所有账号的折合金额"
        case .me: return "所有账号在这台设备上的折合金额"
        case .device(let id): return "所有账号在 " + (total?.device(id)?.name ?? "另一台设备") + " 上的折合金额"
        }
    }

    /// 多久以前统计的（标题右边）：cca 正在做第一次统计时「正在统计…」，还没统计过、也没在统计时「还没统计」
    static func costFreshness(_ scan: CostScan?, now: Double) -> String? {
        guard let scan else { return nil }
        if scan.state == .scanning { return "正在统计…" }
        if scan.state == .never { return "尚未统计" }
        return scan.updatedEpoch.map { agoPhrase(now - $0) + "统计" }
    }

    /// 认不出是哪个账号的用量（折合金额页的合计下面）。cca 给了所有设备的（`unattributed.cost`，3.6.8 起）：说算没算进合计（3.9.8～3.9.12
    /// 的 cca 算进了：`counted`；3.9.13 起不算）、单独列在最下面（本机、另一台设备时说那一台的；它没有这种用量时不说）。旧版 cca 只有这台设备
    /// 近 30 天的：照旧说这台设备的金额，看另一台设备时不说。不说为什么认不出（cca 给的原因不显示）。没有时是 nil
    static func costUnattributed(_ u: CostUnattributed?, scope: CostScope = .me, total: CostTotal? = nil, currency: String) -> String? {
        guard let u else { return nil }
        if let c = u.cost {
            guard scope == .all || CostChart.device(c, scope: scope) != nil else { return nil }
            let who: String
            switch scope {
            case .all: who = ""
            case .me: who = "这台设备"
            case .device: who = costOrphanRowName(scope, total: total) + " "
            }
            return who + (u.counted ? "无法识别账号的用量也计入合计，单独列在最下面。" : "无法识别账号的用量不计入合计，单独列在最下面。")
        }
        guard !scope.isOtherDevice else { return nil }
        let what: String
        if u.daysUSD > 0 {
            what = money(u.daysUSD, currency: currency) + " "
        } else if u.requests > 0 {
            what = "\(grouped(u.requests)) 次请求"
        } else {
            return nil
        }
        return "近 30 天另有 \(what)无法识别属于哪个账号，未计入。"
    }

    /// 还没传认不出的用量的设备（cca 给的 `unattributed.unsynced`，3.6.8 起）：看所有设备时
    /// 「还有 2 台设备没传认不出账号的用量（a、b），可能 cca 太旧。」，看其中一台时「office-imac 还没传认不出账号的用量，可能 cca 太旧。」；
    /// 本机、都传了时是 nil
    static func costUnsynced(_ u: CostUnattributed?, scope: CostScope) -> String? {
        guard let list = u?.unsynced, !list.isEmpty else { return nil }
        switch scope {
        case .all: return "还有 \(list.count) 台设备没有上传无法识别账号的用量（\(names(list.map(\.name)))），可能 cca 版本太旧。"
        case .me: return nil
        case .device(let id): return list.first { $0.id == id }.map { $0.name + " 还没有上传无法识别账号的用量，可能 cca 版本太旧。" }
        }
    }

    /// 一组最后那一行（cca 给的 `removed`）的名字
    static let costRemovedName = "不在列表里的账号"

    /// 「不在列表里的账号」名字下面那一行：认得出的邮箱，一个就写它，几个「a@example.com 等 3 个」；都记不出邮箱时「2 个账号」
    static func costRemovedEmails(_ r: CostRemoved) -> String {
        guard let first = r.emails.first else { return "\(r.accounts) 个账号" }
        return r.accounts > 1 ? first + " 等 \(r.accounts) 个" : first
    }

    /// 「不在列表里的账号」那一行是什么（悬停提示、读屏；命令行 `cca cost` 表下面那一句是「不在列表里的账号：」接着它，table.rs 的
    /// removed_note）：哪几种账号（cca 管过的：删掉的、Team 不再分配而移出的）、计入了合计、经 Team 同步过的含别的设备上的，后面列出认得出的邮箱（以前的
    /// cca 还有记不出邮箱的时写一共几个），再说别的设备上的第三方 API 账号也在这里（cca 4.0.25 起经 Team 同步），最后说不经 cca 登录的账号不计入（3.9.13 起）
    static func costRemovedNote(_ r: CostRemoved) -> String {
        let who = r.emails.isEmpty ? "" : "：" + r.emails.joined(separator: "、") + (r.accounts > r.emails.count ? " 等 \(r.accounts) 个" : "")
        return "删掉的、Team 不再分配而移出的账号的用量也计入合计（经 Team 同步过的账号含别的设备上的）" + who
            + "。别的设备上有、这台设备没有的第三方 API 账号也算在这里。不经 cca 登录的账号不计入。"
    }

    /// 「认不出账号」那一行的名字：看所有设备时「所有设备」，本机「这台设备」，另一台设备是它的名字
    static func costOrphanRowName(_ scope: CostScope, total: CostTotal?) -> String {
        switch scope {
        case .all: return "所有设备"
        case .me: return "这台设备"
        case .device(let id): return total?.device(id)?.name ?? total?.unattributed?.cost?.device(id)?.name ?? "那台设备"
        }
    }

    // MARK: 按模型

    /// 按模型那一块的小标题：「按模型 · 近 12 周」「按模型 · 近 30 天」
    static func costModelsTitle(_ g: CostGranularity) -> String {
        "按模型 · " + (g == .week ? "近 12 周" : "近 30 天")
    }

    /// 一个模型的叫法：模型名；会话记录里没写的「没写模型名」；没有按模型记下的那一部分「没按模型记下的」
    static func costModelName(_ r: CostModelRow) -> String {
        guard let m = r.model else { return "未按模型记录的" }
        return m.isEmpty ? "未记录模型名" : m
    }

    /// 金额那一栏：都没有公开价格的写「没有公开价格」；按同系列的标价估算的新模型（cca 给的 priced_as）前面加「≈」
    static func costModelMoney(_ x: CostModelRange, currency: String, estimated: Bool = false) -> String {
        x.allUnpriced ? "没有公开价格" : (estimated ? "≈ " : "") + money(x.usd, currency: currency)
    }

    /// 请求数那一栏：「8,804 次」；没有请求时空着（只有照 Claude Code 写的合计补上的用量的模型，docs/dev/cost.md「补缺口」）
    static func costModelRequests(_ x: CostModelRange) -> String {
        x.requests > 0 ? grouped(x.requests) + " 次" : ""
    }

    /// 缓存命中率那一栏：「命中 97.3%」；cca 没给（这一段没有输入、旧版 cca）时空着
    static func costModelHit(_ x: CostModelRange) -> String {
        costCacheHit(x.cacheHit).map { "命中 " + $0 } ?? ""
    }

    /// 读屏：「$790，8,804 次请求，缓存命中 97.3%，输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」「没有公开价格，316 次请求」（没有请求时
    /// 不说请求数，没有 token 时不说 token）；有一部分没算钱时补一句
    static func costModelValue(_ r: CostModelRow, granularity g: CostGranularity, currency: String) -> String {
        let x = r.range(g)
        var s = costModelMoney(x, currency: currency, estimated: r.pricedAs != nil)
        if x.requests > 0 { s += "，" + grouped(x.requests) + " 次请求" }
        if let hit = costCacheHit(x.cacheHit) { s += "，缓存命中 " + hit }
        if let t = costModelTokens(x) { s += "，" + t }
        if !x.allUnpriced, x.unpricedRequests > 0 { s += "，其中 \(grouped(x.unpricedRequests)) 次没有公开价格、未计入金额" }
        if !x.allUnpriced, let base = r.pricedAs { s += "，按 \(base) 的价格估算" }
        return s
    }

    /// 按模型那一行的 token（读屏、悬停提示说的；排不下输入、输出两栏又显示细节时名字下面那一行）：
    /// 「输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」；cca 没给（3.9.1 及以前的 cca 只给账号的：几个账号加起来的、一台设备的没有）、
    /// 都是 0 时是 nil
    static func costModelTokens(_ x: CostModelRange) -> String? {
        guard let t = x.tokens, t.total > 0 else { return nil }
        return costTokens(t)
    }

    /// 按模型那一行的输入、输出两栏（放得下时一直显示）：「输入 120K」「输出 802K」；cca 没给、都是 0 时空着
    static func costModelInput(_ x: CostModelRange) -> String {
        x.tokens.flatMap { $0.total > 0 ? "输入 " + tokens($0.input) : nil } ?? ""
    }

    static func costModelOutput(_ x: CostModelRange) -> String {
        x.tokens.flatMap { $0.total > 0 ? "输出 " + tokens($0.output) : nil } ?? ""
    }

    /// 按模型那一行名字下面那一行小字：输入、输出排成了两栏（columns）时只在显示细节时写，是缓存读、缓存写；排不下两栏（窗口窄）时写输入、
    /// 输出，显示细节时四样都写。cca 没给、都是 0 时是 nil
    static func costModelTokenLine(_ x: CostModelRange, columns: Bool, details: Bool) -> String? {
        guard let t = x.tokens, t.total > 0 else { return nil }
        switch (columns, details) {
        case (true, false): return nil
        case (true, true): return "缓存读 \(tokens(t.cacheRead)) · 缓存写 \(tokens(t.cacheWrite))"
        case (false, false): return "输入 \(tokens(t.input)) · 输出 \(tokens(t.output))"
        case (false, true): return costTokens(t)
        }
    }

    /// 悬停提示：读屏那一句；没按模型记下的那一行再说为什么，估算的说按什么估的（review：Codex 的自动审查用的模型，state 的
    /// `config.cost_review.model`：官方没有公开价格，按设置里选的模型估算）
    static func costModelHelp(_ r: CostModelRow, granularity g: CostGranularity, currency: String, review: String? = nil) -> String {
        let value = costModelValue(r, granularity: g, currency: currency)
        if r.model == nil { return value + "\n旧版本统计的、或旧版 cca 设备上传的数据只有合计，没有按模型区分" }
        if r.pricedAs != nil, r.model == review { return value + "\n" + costReviewHelp }
        if r.pricedAs != nil { return value + "\ncca 的价格表中还没有这个新模型：暂按同系列的价格估算，收录价格后会自动重算" }
        return value
    }

    /// 按模型那一块下面：有估算的模型（cca 给的 priced_as）时说一两句（这一段里没有用量、都没算钱的不算）：价格表里还没有的新模型、
    /// Codex 的自动审查（review 是它的模型名）分开说
    static func costEstimated(_ rows: [CostModelRow], granularity g: CostGranularity, review: String? = nil) -> String? {
        let est = rows.filter { $0.pricedAs != nil && $0.model != nil && !$0.range(g).isEmpty && !$0.range(g).allUnpriced }
        let notes = estimatedNotes(est.compactMap { r in r.model.flatMap { m in r.pricedAs.map { (m, $0) } } }, review: review)
        return notes.isEmpty ? nil : notes.joined(separator: "\n")
    }

    /// 估算的那几句（同 cca 的 estimated_notes）：价格表里还没有的新模型一句（一个时说按哪个模型的价格，几个时说按同系列的）；
    /// Codex 的自动审查另一句，说在哪换
    private static func estimatedNotes(_ est: [(model: String, base: String)], review: String?) -> [String] {
        let new = est.filter { $0.model != review }
        var out: [String] = []
        if let first = new.first {
            out.append(new.count == 1 ? "检测到新模型 \(first.model)：cca 的价格表中还没有它，暂按 \(first.base) 的价格估算（≈）"
                       : "检测到新模型 " + new.map(\.model).joined(separator: "、") + "：cca 的价格表中还没有，暂按同系列的价格估算（≈）")
        }
        if let r = est.first(where: { $0.model == review }) {
            out.append("Codex 的自动审查（\(r.model)）官方没有公开价格，按 \(r.base) 的价格估算（≈），可以在设置的「折合金额」里换")
        }
        return out
    }

    // MARK: Codex 的自动审查按哪个模型折算（config.cost_review）

    /// 设置里那一栏的名字
    static let costReviewLabel = "Codex 自动审查的等效模型"

    /// 按模型那一块里自动审查那一行的悬停提示（接在读屏那一句后面）
    static let costReviewHelp = "Codex 的自动审查官方没有公开价格：按设置里选的模型的价格估算，可以在设置的「折合金额」里换"

    /// 选择栏里的一项：cca 给的好读的名字，默认的那个后面写「（默认）」
    static func costReviewChoice(_ c: CostReviewSetting.Choice, default d: String) -> String {
        c.id == d ? c.name + "（默认）" : c.name
    }

    /// 选择栏下面那一句
    static func costReviewCaption(_ r: CostReviewSetting) -> String {
        "Codex 的自动审查（\(r.model)）官方没有公开价格，折合金额按这里选的模型的 API 标价估算，金额前面带「≈」。换了以后这台 Mac 在后台从头重新统计一遍；别的设备上的会话照那台设备的设置算。"
    }

    // MARK: 会话与评审（cost_sessions；评审导图的字在 ReviewTexts）

    /// 侧栏里「折合金额」下面那一页的名字，也是页面的标题。不叫「会话」「最近的会话」：这一页是以前的会话，
    /// 免得当成「远程会话」那样能接入（iPhone、Android 上的同一页也叫这个）
    static let costSessionsTitle = "会话与评审"

    /// 侧栏那一行的第二行
    static let costSessionsSidebar = "每个会话的内容、金额和评审"

    /// 页面标题下面那一句：数字是什么、只记在这台 Mac 上（带着工作目录，不和别的设备同步）、多久以前统计的
    /// （scanning：第一次统计还没做完，AppModel.costScanning）
    static func costSessionsSubtitle(_ scan: CostScan?, scanning: Bool, now: Double) -> String {
        let what = "这台 Mac 上近 30 天每个会话按官方 API 价格折算的金额，不是实际花费；会话只记在这台 Mac 上，不和别的设备同步。"
        guard let scan else { return what }
        if scanning { return what + "正在统计…" }
        return what + (costFreshness(scan, now: now).map { $0 + "。" } ?? "")
    }

    /// 「这一页怎么看」：怎么分的组、怎么排，怎么续接；正在运行的会话在「远程会话」里接入
    static let costSessionsTip = "按 Claude Code、Codex、Antigravity 分组，每个会话写着它的标题；默认最后使用的在前，选「按金额」改为近 30 天金额最多的在前。"
        + "点击一个会话查看 token、模型和用过的账号。打开了并行评审的，切到「评审导图」看每个会话请谁评审过、结果怎样。"
        + "展开后点「续接」，用这个会话原来的账号在终端里接着它，也可以换一个账号；正在运行的会话在「远程会话」里接入。"

    // MARK: 续接以前的会话（「续接」「换个账号续接」「选一个账号续接」三端一样）

    static let resume = "续接"
    static let resumeOther = "换个账号续接"
    /// 原来的账号用不了：没有「续接」，只有这个
    static let resumePick = "选一个账号续接"
    /// 菜单里带上并行评审的那一项（要选好由谁评审，同「带并行评审打开」）
    static let resumeReview = "带并行评审续接"
    static let resumeRunning = "这个会话还开着：关掉它以后才能续接"

    static let resumeOtherHelp = "用别的账号接着这个会话：以前的对话都在，接下来用新账号的额度"
    /// 评审导图里「续接」的说明（点了是菜单）
    static let resumeMenuHelp = "在终端里接着这个会话，可以换一个账号"
    /// 菜单里原来的那个账号
    static func resumeWith(_ name: String) -> String { "用 \(name) 续接" }

    /// 按钮下面的一句：还开着、要先选一个账号（为什么）、一个能选的账号都没有（others：能换成的几个）；不用说的是 nil
    static func resumeNote(_ r: SessionResume, tool: ToolID, others: Int) -> String? {
        if r.running { return resumeRunning }
        if r.account == nil, others == 0 { return "没有能选的 \(product(tool)) 账号，添加一个后再续接" }
        return resumeWhy(r)
    }

    /// 为什么要先选一个账号
    static func resumeWhy(_ r: SessionResume) -> String? {
        guard r.account == nil else { return nil }
        let who = r.was.map { " \($0) " } ?? ""
        switch r.why {
        case .gone?: return "原来的账号\(who)不在账号列表里了，选一个账号接着它"
        case .dropped?: return "Team 不再分配原来的账号\(who)了，选一个账号接着它"
        default: return "认不出这个会话原来用的是哪个账号，选一个账号接着它"
        }
    }

    /// 「续接」的说明：用哪个账号、在哪个文件夹（会话记录里没写文件夹的不说）
    static func resumeHelp(_ account: String, tool: ToolID, directory: String?) -> String {
        "用 \(account) 在\(directory.map { " \($0) " } ?? "终端")里接着这个 \(cliProduct(tool)) 会话"
    }

    /// 有折合金额、cca 却没给会话（`cost_sessions`，3.8.12 起才有）时
    static let costSessionsOld = "这一版 cca 还不能按会话统计：更新 cca 后再看。"

    /// 一个会话都没有时：统计好了才说（还没统计过、正在统计时 nil：页头已经说了）
    static func costSessionsEmpty(_ scan: CostScan?) -> String? {
        guard let scan, scan.state != .never, scan.state != .scanning else { return nil }
        return "近 30 天这台 Mac 上还没有会话。"
    }

    /// 会话里的一个账号：账号表里的写显示用的名字（`name` 给：别名，没有别名是邮箱），不在账号表里的写邮箱，认不出的写「无法识别账号」
    static func costSessionAccountName(_ a: CostSessionAccount, name: (String) -> String?) -> String {
        a.account.flatMap(name) ?? a.email ?? "无法识别账号"
    }

    /// 会话那一行的名字：用过的账号；用过几个时「工作 等 2 个」（cca 排好的：金额最多的在前）。同 cca cost sessions 的账号那一栏
    static func costSessionAccount(_ s: CostSession, name: (String) -> String?) -> String {
        let names = s.accounts.map { costSessionAccountName($0, name: name) }
        guard let first = names.first else { return "无法识别账号" }
        return names.count > 1 ? "\(first) 等 \(names.count) 个" : first
    }

    /// 会话那一行的标题：内容简介（工具给会话起的标题），没有的写「（没有标题）」；评审自己的对话写评的是哪个会话。
    /// 旧版 cca 不给简介：照旧写用过的账号
    static func costSessionTitle(_ s: CostSession, name: (String) -> String?) -> String {
        if let of = s.reviewOf { return of.topic.map { "评审：" + $0 } ?? "评审" }
        return s.hasTopic ? s.topic ?? sessionUntitled : costSessionAccount(s, name: name)
    }

    /// 标题下面那一行小字：「工作 · ~/work/app · 32 次请求」：用过的账号（旧版 cca 的标题就是它，不再写）、工作目录（`path` 把主目录写成 ~；
    /// 没有的不写）、请求数（只有补上的用量、没有请求时不写）。不写是哪个工具：这一页按工具分组，组的标题就是
    static func costSessionLine(_ s: CostSession, name: (String) -> String?, path: (String) -> String) -> String {
        var parts = s.hasTopic ? [costSessionAccount(s, name: name)] : []
        if let d = s.cwd { parts.append(path(d)) }
        if s.requests > 0 { parts.append(grouped(s.requests) + " 次请求") }
        return parts.joined(separator: " · ")
    }

    /// 金额：都没有公开价格的写「没有公开价格」，有按同系列的标价估算的新模型时前面加「≈」（同 cca cost sessions）
    static func costSessionMoney(_ s: CostSession, currency: String) -> String {
        s.allUnpriced ? "没有公开价格" : (s.estimated ? "≈ " : "") + money(s.usd, currency: currency)
    }

    /// 会话里的一个时刻：同 pastTime（今天的写几点，昨天、一周以内的带上是哪天），一周以前的写日期和几点（「11 月 3 日 09:05」）
    static func costSessionTime(_ epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        let t = pastTime(epoch, now: now, calendar: calendar)
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: Date(timeIntervalSince1970: epoch)),
                                           to: calendar.startOfDay(for: Date(timeIntervalSince1970: now))).day ?? 0
        return days >= 7 ? t + " " + clock(epoch, calendar: calendar) : t
    }

    /// 展开以后的「时间」：「11 月 28 日 09:12 开始，最后使用 14:05」；开始和最后在同一分钟的只写一个
    static func costSessionSpan(_ s: CostSession, now: Double, calendar: Calendar = .current) -> String {
        let first = costSessionTime(s.firstEpoch, now: now, calendar: calendar)
        let last = costSessionTime(s.lastEpoch, now: now, calendar: calendar)
        return first == last ? last : "\(first) 开始，最后使用 \(last)"
    }

    /// 展开以后的「token」：「输入 12K · 输出 3K · 缓存读 1.2M · 缓存写 40K · 缓存命中 96%」；都是 0 时 nil
    static func costSessionTokens(_ s: CostSession) -> String? {
        guard s.tokens.total > 0 else { return nil }
        return costTokens(s.tokens) + (costCacheHit(s.cacheHit).map { " · 缓存命中 " + $0 } ?? "")
    }

    /// 展开以后的「模型」：金额最多的几个（cca 给的，最多 3 个）：「claude-opus-5-5 $1.10（20 次）· claude-haiku-4-5 $0.13（12 次）」；
    /// 估算的前面加「≈」，都没算钱的写「没有公开价格」，只有补上的用量（0 次请求）的不写次数
    static func costSessionModels(_ s: CostSession, currency: String) -> String? {
        guard !s.models.isEmpty else { return nil }
        return s.models.map { m in
            let name = m.model.isEmpty ? "未记录模型名" : m.model
            let value = m.allUnpriced ? "没有公开价格" : (m.pricedAs != nil ? "≈ " : "") + money(m.usd, currency: currency)
            return "\(name) \(value)" + (m.requests > 0 ? "（\(grouped(m.requests)) 次）" : "")
        }.joined(separator: " · ")
    }

    /// 展开以后的「账号」：用过两个以上账号时各是多少：「工作 $1.00（20 次）· 个人 $0.23（12 次）」；只用过一个时 nil
    static func costSessionAccounts(_ s: CostSession, currency: String, name: (String) -> String?) -> String? {
        guard s.accounts.count > 1 else { return nil }
        return s.accounts.map { a in
            costSessionAccountName(a, name: name) + " " + money(a.usd, currency: currency) + (a.requests > 0 ? "（\(grouped(a.requests)) 次）" : "")
        }.joined(separator: " · ")
    }

    /// 展开以后下面的几句：补上的那部分、没算钱的请求、估算的新模型
    static func costSessionNotes(_ s: CostSession, currency: String, review: String? = nil) -> [String] {
        var out: [String] = []
        if s.gapUSD > 0 { out.append("其中 \(money(s.gapUSD, currency: currency)) 是照 Claude Code 自己记的合计补上的（会话记录里没有的那部分）。") }
        if !s.allUnpriced, s.unpricedRequests > 0 { out.append("其中 \(grouped(s.unpricedRequests)) 次请求的模型没有公开价格，未计入金额。") }
        out += estimatedNotes(s.models.filter { !$0.allUnpriced }.compactMap { m in m.pricedAs.map { (m.model, $0) } }, review: review)
        return out
    }

    /// 读屏念的一行：「Claude Code，工作，~/work/app，≈ $1.23，32 次请求，最后使用 14:05」
    static func costSessionSummary(_ s: CostSession, currency: String, now: Double, name: (String) -> String?, path: (String) -> String,
                                   calendar: Calendar = .current) -> String {
        var parts = [cliProduct(s.tool)] + (s.hasTopic ? [costSessionAccount(s, name: name)] : [])
        if let d = s.cwd { parts.append(path(d)) }
        parts.append(costSessionMoney(s, currency: currency))
        if s.requests > 0 { parts.append(grouped(s.requests) + " 次请求") }
        parts.append("最后使用 " + costSessionTime(s.lastEpoch, now: now, calendar: calendar))
        if let r = s.reviewed { parts.append(reviewedHelp(r, now: now, calendar: calendar)) }
        return parts.joined(separator: "，")
    }

}
