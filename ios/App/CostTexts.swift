import CcaRemoteKit
import Foundation

// 折合金额、用量统计、总览、共享与同步的文字。说法照 Mac App（macos/Sources/CcaKit/Model/CostTexts.swift、Texts.swift 的同名函数）：
// 照实说、不用比喻；数字都是那台电脑上的 cca 算好的（CcaRemoteKit 的 AccountCost、HostCost、HostTeam），这里只排版

/// 一行提示（同步的状态、哪台设备还没算进来）：warning 的用橙色，别的灰字
struct CostNote: Equatable {
    let text: String
    var warning = false
}

extension Texts {
    private static let weekdays = ["日", "一", "二", "三", "四", "五", "六"]

    // MARK: 金额

    /// 金额（美分）：0 写 `$0`，不到 100 美元带两位小数（`$12.35`），再大取整、加千分位（`$123`、`$1,235`）
    static func money(cents: Int) -> String {
        guard cents > 0 else { return "$0" }
        if cents < 10000 { return String(format: "$%.2f", Double(cents) / 100) }
        return "$" + grouped(Int((Double(cents) / 100).rounded()))
    }

    /// 纵轴的刻度（美元）：去掉末尾的 0（`$0`、`$2.5`、`$0.25`、`$1,250`）
    static func moneyAxis(_ v: Double) -> String {
        guard v.isFinite, v > 0 else { return "$0" }
        if v >= 1000, v == v.rounded() { return "$" + grouped(Int(v)) }
        var s = String(format: "%.2f", v)
        while s.hasSuffix("0") { s.removeLast() }
        if s.hasSuffix(".") { s.removeLast() }
        return "$" + s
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

    /// token 数（Mac App 的 tokens）：不到一千照写，再大写成 `1.2K`、`3.4M`、`1.2B`（100 以上不带小数：`210M`；四舍五入以后到一千的进一级：
    /// `1M`，不写 `1000K`）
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

    /// 一段的 token（Mac App 的 costTokens）：「输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」
    static func costTokens(_ t: CostTokens) -> String {
        "输入 \(tokens(t.input)) · 输出 \(tokens(t.output)) · 缓存读 \(tokens(t.cacheRead)) · 缓存写 \(tokens(t.cacheWrite))"
    }

    /// 一项的 token（Mac App 显示细节时那一行）：没点柱子、点的是这一周 / 今天时「本周至今的 token：…」「今天的 token：…」，点了别的一项时
    /// 前面是那一项的日期。这一项没有 token（cca 只给整个账号的：只看一台设备时没有；电脑上的账号多、没放；旧版 cca）、都是 0 时是 nil
    static func costPeriodTokens(_ p: CostPeriod, picked: Bool, days: Bool, now: Double) -> String? {
        guard let t = p.tokens, t.total > 0 else { return nil }
        let when = !picked || p.current ? (days ? "今天" : "本周至今") : costRange(p, days: days, now: now)
        return when + "的 token：" + costTokens(t)
    }

    /// 缓存命中率（cca 给的 0～1）：「97.3%」，千分之一往下取（没到 100% 的不写成 100%）；没有是 nil
    static func costCacheHit(_ v: Double?) -> String? {
        guard let v, v.isFinite else { return nil }
        let tenths = Int((min(max(v, 0), 1) * 1000 + 1e-6).rounded(.down))
        return (tenths % 10 == 0 ? "\(tenths / 10)" : "\(tenths / 10).\(tenths % 10)") + "%"
    }

    // MARK: 日期

    /// 价格表的日期：「2026 年 11 月 1 日」（认不出就原样）
    static func costPricesDate(_ s: String) -> String {
        let parts = s.split(separator: "-", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0].count == 4, let y = Int(parts[0]), let m = Int(parts[1]), let d = Int(parts[2]),
              (1...12).contains(m), (1...31).contains(d) else { return s }
        return "\(y) 年 \(m) 月 \(d) 日"
    }

    /// 一天取它的正中间算日期（按天的一项是那一天的 0 点到 24 点；那台电脑和这台手机的时区不一样时差几个小时也落在同一天）
    private static func dayMid(_ p: CostPeriod) -> Double { (p.startEpoch + p.endEpoch) / 2 }

    /// 按天的一项是哪一天（年、月、日、星期几）：cca 3.8.0 起给了那台电脑上的日期，照它；以前的照这一项的正中间、这台手机的日历算
    private static func dayOf(_ p: CostPeriod) -> DateComponents {
        let want: Set<Calendar.Component> = [.year, .month, .day, .weekday]
        if let s = p.date {
            let parts = s.split(separator: "-").compactMap { Int($0) }
            var utc = Calendar(identifier: .gregorian)
            utc.timeZone = TimeZone(identifier: "UTC") ?? .current
            if parts.count == 3, let d = utc.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: 12)) {
                return utc.dateComponents(want, from: d)
            }
        }
        return Calendar.current.dateComponents(want, from: Date(timeIntervalSince1970: dayMid(p)))
    }

    /// 一项的起止（点了柱子时、读屏）：「11 月 4 日–11 日」「10 月 27 日–11 月 3 日」；在本地零点结束的（按日历切的周）写到前一天。
    /// 一天写「11 月 6 日 周五」。不是今年的带年份
    static func costRange(_ p: CostPeriod, days: Bool, now: Double) -> String {
        let cal = Calendar.current
        if days {
            let c = dayOf(p)
            let day = "\(c.month ?? 0) 月 \(c.day ?? 0) 日"
            let text = c.year == cal.component(.year, from: Date(timeIntervalSince1970: now)) ? day : "\(c.year ?? 0) 年 " + day
            return text + " 周" + weekdays[(((c.weekday ?? 1) - 1) % 7 + 7) % 7]
        }
        let end = Date(timeIntervalSince1970: p.endEpoch)
        let last = cal.startOfDay(for: end) == end ? p.endEpoch - 1 : p.endEpoch
        let start = dayText(p.startEpoch, now: now)
        let a = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: p.startEpoch))
        let b = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: last))
        if a.year == b.year && a.month == b.month {
            return a.day == b.day ? start : start + "–\(b.day ?? 0) 日"
        }
        return start + "–" + dayText(last, now: now)
    }

    /// 柱子下面的日期：按周的是这一项从哪天开始（「11/4」），还没过完的写「本周」；按天的是那一天（「11/6」），今天写「今天」
    static func costLabel(_ p: CostPeriod, days: Bool) -> String {
        if p.current { return days ? "今天" : "本周" }
        let c = days ? dayOf(p) : Calendar.current.dateComponents([.month, .day], from: Date(timeIntervalSince1970: p.startEpoch))
        return "\(c.month ?? 0)/\(c.day ?? 0)"
    }

    /// 过去的一个时刻：今天的写钟点，昨天的「昨天 15:00」，一周以内「周四 15:00」，再早写日期
    static func pastTime(_ epoch: Double, now: Double) -> String {
        let cal = Calendar.current
        let d = Date(timeIntervalSince1970: epoch), n = Date(timeIntervalSince1970: now)
        let days = cal.dateComponents([.day], from: cal.startOfDay(for: d), to: cal.startOfDay(for: n)).day ?? 0
        if days <= 0 { return UsageText.clock(epoch) }
        if days == 1 { return "昨天 " + UsageText.clock(epoch) }
        if days < 7 { return UsageText.weekdayTime(epoch) }
        return dayText(epoch, now: now)
    }

    // MARK: 折合金额的句子

    /// 点了一根柱子时（Mac App 的 costBarDetail）：「11 月 4 日–11 日：$1,021.40 · 2,210 次请求」，还没过完的「本周至今（11 月 4 日–11 日）：…」
    /// 「今天：…」。请求数 cca 只给整个账号的（all：看所有设备时的账号页；看一台设备、合计那一块没有）；这一项开始时还没有记录、
    /// 有没有公开价格的模型时补一句
    static func costBarDetail(_ p: CostPeriod, days: Bool, all: Bool = false, now: Double) -> String {
        let head = p.current ? (days ? "今天" : "本周至今（" + costRange(p, days: false, now: now) + "）") : costRange(p, days: days, now: now)
        var s = head + "：" + money(cents: p.cents)
        if all, p.requests > 0 { s += " · " + grouped(p.requests) + " 次请求" }
        var notes: [String] = []
        if p.partial { notes.append("这一项开始时还没有记录，可能偏小") }
        if all, p.unpricedRequests > 0 { notes.append("其中 \(grouped(p.unpricedRequests)) 次请求的模型没有公开价格，未计入金额") }
        return s + notes.map { "；" + $0 }.joined()
    }

    /// 图下面那一行：按周「本周 $483.51 · 平均每周 $988.78（7 周）· 近 12 周合计 $8,052 · 缓存命中 97.3%」，
    /// 按天「今天 $38.91 · 平均每天 $140.20（29 天）· 近 30 天合计 $4,200 · 缓存命中 97.5%」（平均算不出来、没有缓存命中率时不写）
    static func costCaption(_ c: AccountCost, days: Bool) -> String {
        let current = (days ? "今天 " : "本周 ") + money(cents: c.current(days: days))
        let n = c.averageCount(days: days)
        let avg = c.average(days: days).map {
            (days ? "平均每天 " : "平均每周 ") + money(cents: $0) + (n > 0 ? (days ? "（\(n) 天）" : "（\(n) 周）") : "")
        }
        let total = (days ? "近 30 天合计 " : "近 12 周合计 ") + money(cents: c.total(days: days))
        let hit = costCacheHit(c.cacheHit(days: days)).map { "缓存命中 " + $0 }
        return ([current, avg, total, hit] as [String?]).compactMap { $0 }.joined(separator: " · ")
    }

    /// 一直显示的小字：按谁的价格折算、价格表是哪天的，不是实际花费
    static func costFootnote(_ tools: [String], pricesDate: String?) -> String {
        var vendors: [String] = []
        for t in tools {
            let v: String
            switch t {
            case "claude": v = "Anthropic"
            case "codex": v = "OpenAI"
            case "agy": v = "Google"
            default: continue
            }
            if !vendors.contains(v) { vendors.append(v) }
        }
        let who = vendors.isEmpty ? "官方 API" : " " + vendors.joined(separator: "、") + " 官方 API"
        let date = pricesDate.flatMap(nonEmpty).map { "（价格表 \(costPricesDate($0))）" } ?? ""
        return "按\(who) 的价格折算" + date + "，不是实际花费：订阅并不按此收费。"
    }

    /// 同步的状态、还没算进来的设备、很久没同步上来的设备（Mac App 的 costNotes；cca 给的出错说明手机上没有）。只看一台设备时只说那一台
    /// 很久没同步上来（别的设备没算进来、没同步上来不影响它的数字）
    static func costNotes(_ c: AccountCost, scope: CostScope = .all, now: Double) -> [CostNote] {
        if let k = scope.key {
            guard let d = c.devices.first(where: { $0.key == k }) else { return [] }
            return [costStale(d, now: now)].compactMap { $0 }.map { CostNote(text: $0, warning: true) }
        }
        var out: [CostNote] = []
        switch c.sync {
        case "not_logged_in": out.append(CostNote(text: "电脑未登录这个账号，显示的是上次同步的数据"))
        case "pending": out.append(CostNote(text: "尚未与其他设备同步"))
        case "local_only": out.append(CostNote(text: "只统计了一台电脑：这个账号不是 Team 分配的，或电脑无法使用那个 Team 的服务器"))
        case "off": out.append(CostNote(text: "只统计了一台电脑：电脑关闭了设备统计"))
        case "", "ok": break
        default: out.append(CostNote(text: "上次同步失败", warning: true))
        }
        if c.missing > 0 {
            // 电脑只放前三台的名字（status.rs 的 COST_MISSING）：多的写「等」（和 Mac App 的 names 一样）
            let names = c.missingNames.isEmpty ? "" : c.missingNames.joined(separator: "、") + (c.missing > c.missingNames.count ? " 等" : "") + "，"
            out.append(CostNote(text: "还有 \(c.missing) 台设备未统计在内（\(names)可能 cca 版本太旧）", warning: true))
        }
        for d in c.devices {
            if let text = costStale(d, now: now) { out.append(CostNote(text: text, warning: true)) }
        }
        return out
    }

    /// 一台很久没同步上来的设备（放上来的那台电脑自己不说）：「office-imac 周四 15:00 之后的数据还没同步过来」
    static func costStale(_ d: CostDevice, now: Double) -> String? {
        guard d.stale, !d.me else { return nil }
        return d.syncedEpoch.map { d.name + " " + pastTime($0, now: now) + " 之后的数据还没同步过来" } ?? d.name + " 最近的用量还没同步过来"
    }

    /// 设备的叫法：放上来的那台电脑「studio-mac（这台电脑）」（Mac App 写「（这台）」，是那台 Mac 自己：在手机上读着像这台手机）。
    /// 读屏念这一整句；界面上名字和后面的说明分开画（`CostDeviceName`：窄的时候只截名字）
    static func costDeviceName(_ d: CostDevice) -> String {
        d.name + (costDeviceMark(d) ?? "")
    }

    /// 名字后面的说明：只有放上来的那台电脑有
    static func costDeviceMark(_ d: CostDevice) -> String? {
        d.me ? "（这台电脑）" : nil
    }

    /// 账号页设备菜单里的一台（Mac App 的 costMenuName）：放上来的那台电脑「studio-mac（这台电脑）」，很久没同步上来的
    /// 「office-imac（很久没同步）」（折合金额页那一行是名字后面一个橙色的钟，菜单里只能写字）
    static func costMenuName(_ d: CostDevice) -> String {
        d.name + (costDeviceMark(d) ?? (d.stale ? "（很久没同步）" : ""))
    }

    /// 折合金额页设备菜单里的一台：配对的电脑后面写配对时的名字「studio-mac（工作室的 Mac mini）」（一样的不写），
    /// 很久没同步上来的「office-imac（很久没同步）」
    static func costMenuName(_ d: CostDeviceEntry) -> String {
        if let c = d.computer { return c == d.name ? d.name : d.name + "（\(c)）" }
        return d.name + (d.stale ? "（很久没同步）" : "")
    }

    /// 读屏念的一台设备（折合金额页账号下面那几行）：「office-imac 近 12 周 $13.20」
    static func costDeviceSpoken(_ d: CostDevice, days: Bool) -> String {
        costDeviceName(d) + (days ? " 近 30 天 " : " 近 12 周 ") + money(cents: days ? d.days : d.weeks)
    }

    /// 账号页「折合金额」一根柱子也没有时（Mac App 的 costNoUsage）：「最近 12 周没有用量。」「office-imac 最近 30 天没有用量。」
    static func costNoUsage(_ device: String?, days: Bool) -> String {
        let what = days ? "最近 30 天没有用量。" : "最近 12 周没有用量。"
        return device.map { $0 + " " + what } ?? what
    }

    /// 折合金额页看一台设备、它一个账号都没用过时（Mac App 的 costNoAccounts）
    static func costNoAccounts(_ device: String) -> String {
        device + " 最近没有用过这里的账号。"
    }

    /// 折合金额页合计那一块的读屏标签（Mac App 的 costTotalLabel）
    static func costTotalLabel(_ device: String?) -> String {
        device.map { "所有账号在 " + $0 + " 上的折合金额" } ?? "所有账号的折合金额"
    }

    /// 「无法识别账号」那一组、合计里那一行的名字
    static let costOrphanName = "无法识别账号"

    /// 电脑放了「无法识别账号」那一组时（Mac App 的 costUnattributed，cca 3.9.13 起不算进合计时的那一句）：说不算进合计、单独列在最下面；
    /// 看一台设备时说那一台的
    static func costOrphanNote(_ device: String?) -> String {
        (device.map { $0 + " " } ?? "") + "无法识别账号的用量不计入合计，单独列在最下面。"
    }

    /// 以前的 cca（和 3.9.8 以前账号太多、没放那一组的电脑）只放了近 30 天认不出账号的金额：照旧说多少，没算进合计（只有这一个数）
    static func costUnattributedOld(_ cents: Int) -> String {
        "近 30 天另有 \(money(cents: cents)) 无法识别属于哪个账号，未计入。"
    }

    /// 一组最后那一行（电脑放上来的 removed）的名字（Mac App 的 costRemovedName）
    static let costRemovedName = "不在列表里的账号"

    /// 「不在列表里的账号」名字下面那一行：几个账号，几台电脑时后面写是哪台（Mac App 的 costRemovedEmails 写的是邮箱：电脑不放给手机）
    static func costRemovedCaption(_ accounts: Int, machine: String?) -> String {
        "\(accounts) 个账号" + (machine.map { " · " + $0 } ?? "")
    }

    /// 有「不在列表里的账号」那几行时合计下面那一句（Mac App 的 costRemovedNote：那边鼠标指着那一行时说，手机上写在合计下面）：
    /// 哪几种账号（cca 管过的）、也算进了合计（经 Team 同步过的含别的设备上的），不经 cca 登录的不计入；看一台设备时说那一台的
    static func costRemovedNote(_ device: String?) -> String {
        guard let device else {
            return "不在列表里的账号（删掉的、Team 不再分配而移出的，别的设备上的第三方 API 账号）的用量也计入合计（经 Team 同步过的账号含别的设备上的），列在各组最后；不经 cca 登录的账号不计入。"
        }
        return device + " 上不在列表里的账号（删掉的、Team 不再分配而移出的，第三方 API 账号）的用量也计入合计，列在各组最后；不经 cca 登录的账号不计入。"
    }

    /// 没有公开价格的模型（Mac App 显示细节时的那一句；手机上写在按模型的那一块下面）：
    /// 「这些模型没有公开价格，只统计了请求数：x、y（近 12 周 4 次请求）」
    static func costUnpriced(_ models: [String], requests: Int) -> String? {
        guard !models.isEmpty else { return nil }
        return "这些模型没有公开价格，只统计了请求数：" + models.joined(separator: "、") + (requests > 0 ? "（近 12 周 \(grouped(requests)) 次请求）" : "")
    }

    /// 多久以前统计的（账号页「折合金额」最下面）：「电脑上 4 分钟前统计。」；正在做第一次统计、还没统计过时照实说
    static func costFreshness(_ h: HostCost?, now: Double) -> String? {
        guard let h else { return nil }
        if h.scanning { return "电脑正在统计，首次需要读取全部会话记录。" }
        return h.updatedEpoch.map { "电脑上" + agoPhrase(now - $0) + "统计。" } ?? "电脑上还没有统计过。"
    }

    /// 从什么时候开始有记录，哪些会话算不进来（Mac App 的 costSince，那边在「显示细节」里；手机上写在账号页「折合金额」最下面）
    static func costSince(_ epoch: Double, tool: String, now: Double) -> String {
        let since = "从 " + dayText(epoch, now: now) + "开始有记录。"
        switch tool {
        case "codex": return since + "Codex 0.157 及以后的会话才带有账号信息，更早的无法统计。"
        case "agy": return since + "只有用 cca 启动的 Antigravity 会话能识别账号，直接运行 agy 的会计入「无法识别账号」。"
        default: return since
        }
    }

    /// 还没有记录（这个账号在那台电脑上没用过，别的设备也没同步来）
    static func costEmpty(_ tool: String) -> String {
        "还没有记录：用 \(cliProduct(tool) ?? tool) 工作后会显示在这里。"
    }

    // MARK: 会话与评审（各台电脑放上来的 cost.sessions；Mac App 的 CostTexts.swift 的 costSession…；评审导图的字在 ReviewTexts）

    /// 那一页的标题、折合金额页上那一行的名字（Mac App 侧栏那一行）。不叫「会话」「最近的会话」：这里是以前的会话，免得当成「远程会话」那样能接入
    static let costSessionsTitle = "会话与评审"
    /// 折合金额页上那一行的第二行（Mac App 侧栏那一行的第二行）
    static let costSessionsEntry = "每个会话的内容、金额和评审"
    /// 页面最上面那一句（Mac App 的 costSessionsSubtitle）：数字是什么、只记在那台电脑上、多久以前统计的（几台电脑时说最近的那一次）
    static func costSessionsSubtitle(_ hosts: [HostCost], now: Double) -> String {
        let what = "各台电脑上近 14 天每个会话按官方 API 价格折算的金额，不是实际花费；会话只记在那台电脑上，不和别的设备同步。"
        if hosts.contains(where: \.scanning) { return what + "电脑正在统计…" }
        guard let at = hosts.compactMap(\.updatedEpoch).max() else { return what }
        return what + "电脑上" + agoPhrase(now - at) + "统计。"
    }
    /// 「这一页怎么看」（Mac App 的 costSessionsTip）：怎么分的组、怎么排，怎么续接；正在运行的会话在「远程会话」里接入
    static let costSessionsTip = "按 Claude Code、Codex、Antigravity 分组，各台电脑的会话放在一起，每个会话写着它的标题；默认最后使用的在前，选「按金额」改为近 14 天金额最多的在前。"
        + "点击一个会话查看时间、token 和模型。打开了并行评审的，切到「评审导图」看每个会话请谁评审过、结果怎样。"
        + "展开后点「续接」，用这个会话原来的账号在电脑上接着它，也可以换一个账号；正在运行的会话在「远程会话」里接入。"
    /// 一个会话都没有时（Mac App 的 costSessionsEmpty、costSessionsOld）。手机分不出是没有会话还是电脑上的 cca 太旧（3.8.12 起才放上来；
    /// 没有会话时电脑不写这一项），两样一起说
    static let costSessionsEmpty = "近 14 天各台电脑上还没有会话（电脑上的 cca 要 3.8.12 以上才会上传会话用量）。"
    /// 太长、那几台电脑没放上来（同折合金额页上「账号较多」那两句）
    static func costSessionsLeftOut(_ names: [String]) -> String {
        names.joined(separator: "、") + " 上的账号较多，会话用量没有上传（请在电脑上的 cca App 中查看）。"
    }
    /// 按金额看时，没放上来按金额挑的那一份的电脑（Pages.costSessions 的 partial：以前的 cca、太长没放）
    static func costSessionsPartial(_ names: [String]) -> String {
        names.joined(separator: "、") + " 没有上传按金额挑的会话（电脑上的 cca 较旧，或者内容太多放不下），这里只按金额排了它最后使用的几个。"
    }

    // MARK: 续接以前的会话（Mac App 的 CostTexts.swift 里同名的那几句；手机上是请电脑的启动器接着它，起来了打开它的终端）

    static let resume = "续接"
    static let resumeOther = "换个账号续接"
    static let resumePick = "选一个账号续接"
    static let resumeReview = "带并行评审续接"
    static let resuming = "正在续接…"
    /// 「选一个账号续接」下面的一句。手机分不出是哪一种：不在那台电脑的账号列表里了、Team 不再分配、认不出是谁的、会话走别的 Team 的服务器
    static let resumeWhy = "原来的账号在这里用不了，选一个账号接着它"
    /// 一个能换的也没有
    static func resumeNoAccount(_ tool: String) -> String { "电脑上没有可用的 \(toolName(tool)) 账号（账号需要经这个配对所在的服务器中转）" }
    /// 「带并行评审续接」里那几个账号上面的一行：由谁评审（手机只说是哪种工具的账号）
    static func resumeReviewNote(_ by: String) -> String { "由电脑上选好的 \(toolName(by)) 账号评审" }
    static let resumeAsleep = "电脑暂时收不到请求（可能已休眠、断网，或远程启动的后台进程没有运行）。"
    /// 菜单里原来的那个账号
    static func resumeWith(_ name: String) -> String { "用 \(name) 续接" }
    /// 那台电脑还没让这台手机续接：展开的会话下面说怎么打开
    static let resumeAsk = "想在手机上续接它：先在电脑上的 cca App「远程会话」页为这台手机打开「允许续接会话」（或在电脑的终端运行 cca remote allow 手机名称 resume on）。"
    /// 设置里「已配对的电脑」下面那一句（和 manageHint 放在一起）
    static let resumeHint = "电脑上的 cca App「远程会话」页为这台手机打开「允许续接会话」后，可以在「会话与评审」里续接电脑上以前的会话（或在电脑的终端运行 cca remote allow 手机名称 resume on）。"

    /// 电脑说没续接：原因码同 launchFailure，和模板无关的照它说；电脑写了原因的（没有记下文件夹、文件夹不在了）照它写的。picked：换了账号
    static func resumeFailure(code: String, text: String, picked: Bool) -> String {
        switch code {
        case "denied": return "电脑不允许这台手机续接会话。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许续接会话」（或在终端运行 cca remote allow 手机名称 resume on）"
        case "no_record": return "电脑上已没有这个会话的记录，列表已刷新"
        case "running": return "这个会话在电脑上还开着。请在「远程会话」里接入它，或者先关掉它再续接"
        case "no_dir": return nonEmpty(text) ?? "这个会话原来的文件夹已不存在"
        case "need_account": return "原来的账号在这里用不了，请选一个账号续接。列表已刷新"
        case "dropped": return "Team 不再分配这个账号了，请换一个账号。想接着用它，先在电脑上选择保留。列表已刷新"
        case "no_account" where !picked: return "原来的账号在电脑上已不存在，请选一个账号续接。列表已刷新"
        case "other_hub" where !picked: return "原来的账号现在经另一个 Team 的服务器中转，无法从这里续接。请换一个账号，或使用经那个 Team 的配对"
        case "account_busy" where !picked: return "原来的账号在电脑上打开的会话已达上限，请先结束几个或换一个账号再试"
        default: return launchFailure(code: code, text: text, picked: true)
        }
    }

    /// 没等到回话（同 launchUnreached）
    static func resumeUnreached(_ code: String) -> String {
        switch code {
        case "no_session", "nohost": return "电脑暂时收不到请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        case "bad_ask": return "请求无法发送，请把本 App 更新到最新版"
        case "refused": return "电脑不允许这台手机续接会话"
        default: return launchUnreached(code)
        }
    }

    /// 会话那一行的标题（Mac App 的 costSessionTitle）：内容简介（工具给会话起的标题），没有的写「（没有标题）」；评审自己的对话写评的是哪个会话。
    /// 以前的 cca 不给简介：照旧写用过的账号
    static func costSessionTitle(_ x: CostSessionItem) -> String {
        if let of = x.session.reviewOf { return of.isEmpty ? "评审" : "评审：" + of }
        return x.titled ? x.session.topic ?? sessionUntitled : costSessionAccount(x)
    }

    /// 会话用的账号（Mac App 的 costSessionAccount）：用过的账号（用过几个的是金额最多的那个）；认不出是哪个账号的写「无法识别账号」，
    /// 电脑上的账号太多、这个账号没放上来的写「其他账号」
    static func costSessionAccount(_ x: CostSessionItem) -> String {
        guard x.session.account != nil else { return "无法识别账号" }
        return x.account.flatMap { nonEmpty($0.name) } ?? "其他账号"
    }

    /// 标题下面那一行小字（Mac App 的 costSessionLine）：「studio-mac · 工作 · ~/work/app」：几台电脑的会话放在一起时是哪台电脑、用过的账号（以前的
    /// cca 标题就是它，不再写）、工作目录（电脑把主目录写成了 ~；没有的不写）；不写是哪个工具（按工具分组了）。都没有时是空的，那一行不画。
    /// 手机上窄，请求数挪到展开以后的「请求」（costSessionRequests），不然目录总被挤掉。huge：见 wholeDir
    static func costSessionLine(_ x: CostSessionItem, machines: Bool, huge: Bool) -> String {
        let dir = x.session.dir.map { wholeDir($0, huge: huge) }
        return [machines ? x.peer.name : nil, x.titled ? costSessionAccount(x) : nil, dir].compactMap { $0 }.joined(separator: " · ")
    }

    /// 和别的写在一行里的目录：「/」后面不断行（U+2060），放不下时整个目录挪到第二行，不在「~/」后面断开。最大的三档字号（huge）一行只有十来个
    /// 字母，整个目录一行也写不下、会从词中间断开：只管「~/」，别的「/」后面照系统的断（Android 的字最多两倍，用不着）
    static func wholeDir(_ dir: String, huge: Bool) -> String {
        dir.replacingOccurrences(of: huge ? "~/" : "/", with: huge ? "~/\u{2060}" : "/\u{2060}")
    }

    /// 展开以后的「评审的会话」：这是评审自己的对话时，它评的那个会话的标题；别的是 nil
    static func costSessionReviewOf(_ s: HostSession) -> String? {
        s.reviewOf.map { $0.isEmpty ? sessionUntitled : $0 }
    }

    /// 展开以后的「请求」：「186 次」；只有补上的用量、没有请求时 nil
    static func costSessionRequests(_ s: HostSession) -> String? {
        s.requests > 0 ? grouped(s.requests) + " 次" : nil
    }

    /// 金额（Mac App 的 costSessionMoney）：都没有公开价格的写「没有公开价格」，有按同系列的标价估算的新模型时前面加「≈」
    static func costSessionMoney(_ s: HostSession) -> String {
        s.allUnpriced ? "没有公开价格" : (s.estimated ? "≈ " : "") + money(cents: s.cents)
    }

    /// 会话里的一个时刻（Mac App 的 costSessionTime）：同 pastTime（今天的写几点，昨天、一周以内的带上是哪天），一周以前的写日期和几点
    /// （「11 月 3 日 09:05」）
    static func costSessionTime(_ epoch: Double, now: Double) -> String {
        let cal = Calendar.current
        let t = pastTime(epoch, now: now)
        let days = cal.dateComponents([.day], from: cal.startOfDay(for: Date(timeIntervalSince1970: epoch)),
                                      to: cal.startOfDay(for: Date(timeIntervalSince1970: now))).day ?? 0
        return days >= 7 ? t + " " + UsageText.clock(epoch) : t
    }

    /// 展开以后的「时间」（Mac App 的 costSessionSpan）：「11 月 28 日 09:12 开始，最后使用 14:05」；开始和最后在同一分钟的只写一个
    static func costSessionSpan(_ s: HostSession, now: Double) -> String {
        let first = costSessionTime(s.firstEpoch, now: now), last = costSessionTime(s.lastEpoch, now: now)
        return first == last ? last : "\(first) 开始，最后使用 \(last)"
    }

    /// 展开以后的「token」（Mac App 的 costSessionTokens）：「输入 12K · 输出 3K · 缓存读 1.2M · 缓存写 40K · 缓存命中 96%」；都是 0 时 nil。
    /// 缓存命中率和 cca 一个算法（读缓存的 ÷ 输入的三样，CostHitBase），照电脑放上来的 token 算
    static func costSessionTokens(_ s: HostSession) -> String? {
        guard let t = s.tokens, t.total > 0 else { return nil }
        let hit = CostHitBase(read: t.cacheRead, input: t.input + t.cacheRead + t.cacheWrite).ratio
        return costTokens(t) + (costCacheHit(hit).map { " · 缓存命中 " + $0 } ?? "")
    }

    /// 展开以后的「模型」（Mac App 的 costSessionModels）：金额最多的几个（电脑给的，最多 3 个）：「claude-opus-5-5 $1.10（20 次）·
    /// claude-haiku-4-5 $0.13（12 次）」；估算的前面加「≈」，都没算钱的写「没有公开价格」，只有补上的用量（0 次请求）的不写次数
    static func costSessionModels(_ s: HostSession) -> String? {
        guard !s.models.isEmpty else { return nil }
        return s.models.map { m in
            let name = m.name.isEmpty ? "未记录模型名" : m.name
            let value = m.allUnpriced ? "没有公开价格" : (m.pricedAs != nil ? "≈ " : "") + money(cents: m.cents)
            return "\(name) \(value)" + (m.requests > 0 ? "（\(grouped(m.requests)) 次）" : "")
        }.joined(separator: " · ")
    }

    /// 展开以后下面的几句（Mac App 的 costSessionNotes）：补上的那部分、没算钱的请求、估算的模型（新模型、Codex 的自动审查分开说，review 是
    /// 自动审查的模型名；电脑给的模型里没有时照记号说一句）
    static func costSessionNotes(_ s: HostSession, review: String? = nil) -> [String] {
        var out: [String] = []
        if s.gapCents > 0 { out.append("其中 \(money(cents: s.gapCents)) 是照 Claude Code 自己记的合计补上的（会话记录里没有的那部分）。") }
        if !s.allUnpriced, s.unpricedRequests > 0 { out.append("其中 \(grouped(s.unpricedRequests)) 次请求的模型没有公开价格，未计入金额。") }
        let est = s.models.filter { !$0.allUnpriced && !$0.name.isEmpty }.compactMap { m in m.pricedAs.map { (model: m.name, base: $0) } }
        let notes = estimatedNotes(est, review: review)
        if !notes.isEmpty {
            out += notes
        } else if s.estimated {
            out.append("有的模型暂按别的模型的价格估算（≈）")
        }
        return out
    }

    /// 读屏念的一行（Mac App 的 costSessionSummary；请求数同上挪到了展开以后）：「Claude Code，studio-mac，工作，~/work/app，≈ $1.23，
    /// 最后使用 14:05，评审 6 次」（machines：几台电脑的会话放在一起，写上是哪台）
    static func costSessionSummary(_ x: CostSessionItem, now: Double, machines: Bool = false) -> String {
        let s = x.session
        var parts = [cliProduct(s.tool) ?? s.tool]
        if machines { parts.append(x.peer.name) }
        if x.titled { parts.append(costSessionAccount(x)) }
        if let d = s.dir { parts.append(d) }
        parts.append(costSessionMoney(s))
        parts.append("最后使用 " + costSessionTime(s.lastEpoch, now: now))
        if let r = s.reviewed { parts.append(reviewedMark(r)) }
        return parts.joined(separator: "，")
    }

    /// 按模型那一块的小标题：「按模型 · 近 12 周」「按模型 · 近 30 天」
    static func costModelsTitle(days: Bool) -> String {
        "按模型 · " + (days ? "近 30 天" : "近 12 周")
    }

    /// 一个模型的叫法：模型名；会话记录里没写的「未记录模型名」；没有按模型记下的那一部分「未按模型记录的」
    static func costModelName(_ m: CostModel) -> String {
        guard let name = m.name else { return "未按模型记录的" }
        return name.isEmpty ? "未记录模型名" : name
    }

    /// 金额那一栏（Mac App 的 costModelMoney）：都没有公开价格的写「没有公开价格」；按同系列的标价估算的新模型前面加「≈」
    static func costModelMoney(_ m: CostModel, days: Bool) -> String {
        let x = m.range(days: days)
        return x.allUnpriced ? "没有公开价格" : (m.pricedAs != nil ? "≈ " : "") + money(cents: x.cents)
    }

    /// 名字下面那一行小字（Mac App 右边的两栏：请求数、缓存命中率；手机窄，放在名字下面）：「8,804 次 · 命中 97.3%」；
    /// 以前的 cca 没给请求数、这一段没有输入时不写那一样，都没有是 nil
    static func costModelSub(_ x: CostModelRange) -> String? {
        let parts = [x.requests > 0 ? grouped(x.requests) + " 次" : nil, costCacheHit(x.cacheHit).map { "命中 " + $0 }].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// 名字下面的第二行小字（Mac App 右边的输入、输出两栏和显示细节时那一行）：这一段的 token「输入 120K · 输出 802K · 缓存读 210M ·
    /// 缓存写 4M」；电脑没给（电脑上的账号多没放的、旧版 cca；电脑上的 cca 3.9.1 及以前的不给一台设备的，几个账号加起来时有一份没给）、
    /// 都是 0 时是 nil
    static func costModelTokens(_ x: CostModelRange) -> String? {
        guard let t = x.tokens, t.total > 0 else { return nil }
        return costTokens(t)
    }

    /// 读屏（Mac App 的 costModelValue）：「$790，8,804 次请求，缓存命中 97.3%，输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」
    /// 「没有公开价格，316 次请求」；有一部分没算钱、按别的模型的价格估算时补一句
    static func costModelValue(_ m: CostModel, days: Bool) -> String {
        let x = m.range(days: days)
        var s = costModelMoney(m, days: days)
        if x.requests > 0 { s += "，" + grouped(x.requests) + " 次请求" }
        if let hit = costCacheHit(x.cacheHit) { s += "，缓存命中 " + hit }
        if let t = costModelTokens(x) { s += "，" + t }
        if !x.allUnpriced, x.unpricedRequests > 0 { s += "，其中 \(grouped(x.unpricedRequests)) 次没有公开价格、未计入金额" }
        if !x.allUnpriced, let base = m.pricedAs { s += "，按 \(base) 的价格估算" }
        return s
    }

    /// 按模型那一块下面：有估算的模型时说一两句（这一段里没有用量、都没算钱的不算）：价格表里还没有的新模型、Codex 的自动审查（review 是
    /// 它的模型名，那台电脑的 cost_review 给的）分开说
    static func costEstimated(_ rows: [CostModel], days: Bool, review: String? = nil) -> String? {
        let notes = estimatedNotes(rows.filter { !$0.range(days: days).isEmpty && !$0.range(days: days).allUnpriced }
            .compactMap { m in m.name.flatMap { name in m.pricedAs.map { (model: name, base: $0) } } }, review: review)
        return notes.isEmpty ? nil : notes.joined(separator: "\n")
    }

    /// 估算的那几句（Mac App 的 estimatedNotes，同 cca 的 estimated_notes）：价格表里还没有的新模型一句（一个时说按哪个模型的价格，几个时
    /// 说按同系列的）；Codex 的自动审查另一句，说在哪换
    private static func estimatedNotes(_ est: [(model: String, base: String)], review: String?) -> [String] {
        let new = est.filter { $0.model != review }
        var out: [String] = []
        if let first = new.first {
            out.append(new.count == 1 ? "检测到新模型 \(first.model)：cca 的价格表中还没有它，暂按 \(first.base) 的价格估算（≈）"
                       : "检测到新模型 " + new.map(\.model).joined(separator: "、") + "：cca 的价格表中还没有，暂按同系列的价格估算（≈）")
        }
        if let r = est.first(where: { $0.model == review }) {
            out.append("Codex 的自动审查（\(r.model)）官方没有公开价格，按 \(r.base) 的价格估算（≈），在电脑的设置或远程管理里可以换")
        }
        return out
    }

    // MARK: Codex 的自动审查按哪个模型折算（那台电脑的 cost_review）

    /// 远程管理菜单里那一项（Mac App 设置里那一栏的名字）
    static let costReviewLabel = "Codex 自动审查的等效模型"

    /// 子菜单里的一项（Mac App 的 costReviewChoice）：电脑给的好读的名字，默认的那个后面写「（默认）」
    static func costReviewChoice(_ c: HostCostReview.Choice, default d: String) -> String {
        c.id == d ? c.name + "（默认）" : c.name
    }

    /// 那一项下面的小字：现在按哪个
    static func costReviewNow(_ r: HostCostReview) -> String {
        "现在按 " + (r.choices.first { $0.id == r.pricedAs }?.name ?? r.pricedAs)
    }

    // MARK: 用量统计

    /// 平均每周用到多少：「63%」；一周都还没过完时是 nil
    static func weeksAverage(_ s: UsageWeeksSummary) -> String? {
        guard s.weeks > 0, let avg = s.averagePercent else { return nil }
        return "\(avg)%"
    }

    /// 几周用完、几周没用到一半（平均数下面那一行）；都没有时是空的
    static func weeksNotes(_ s: UsageWeeksSummary) -> [String] {
        (s.maxed > 0 ? ["\(s.maxed) 周用完"] : []) + (s.underHalf > 0 ? ["\(s.underHalf) 周不到一半"] : [])
    }

    /// 一组的名字（Mac App 的 Texts.department）
    static func department(_ tool: String) -> String {
        switch tool {
        case "claude": return "Claude 账号"
        case "codex": return "ChatGPT 账号"
        case "agy": return "Gemini 账号"
        default: return toolName(tool) + " 账号"
        }
    }

    // MARK: 总览

    /// 电脑上开着什么：「Claude App 开着 · 终端里 2 个会话，已 12 分钟，本次 $3.42」（Mac App 的 Texts.working）。本次是状态栏记下的
    /// 这几个会话这次合计花了多少，不是全部会话的写「其中 1 个本次 $1.25」
    static func working(_ a: AccountStatus, now: Double) -> String {
        var parts: [String] = []
        if a.appOpen { parts.append(appLabel(a.tool) + " 开着") }
        if a.cliSessions > 0 {
            var s = a.cliSessions == 1 ? "终端里在用" : "终端里 \(a.cliSessions) 个会话"
            if let since = a.cliSince { s += "，" + (now - since < 60 ? "刚开始" : "已 " + span(now - since)) }
            if let c = a.usdCents { s += (a.usdSessions > 0 ? "，其中 \(a.usdSessions) 个本次 " : "，本次 ") + money(cents: c) }
            parts.append(s)
        }
        return parts.isEmpty ? "在用" : parts.joined(separator: " · ")
    }

    /// 工具的桌面 App 的叫法（Mac App 的 appLabel 没有 cca 给的名字时的那几个）
    static func appLabel(_ tool: String) -> String {
        tool == "codex" ? "ChatGPT App" : tool == "agy" ? "Antigravity App" : "Claude App"
    }

    // MARK: 共享与同步（Mac App 的 teamState、teamServerUpdate、teamSummary、teamEntries、teamBrowser）

    /// Team 那一行状态：照 cca 给的说（没同步成、被移除时 cca 给了原因）
    static func teamState(_ t: HostTeam) -> String {
        switch t.state {
        case "ok": return t.seq > 0 ? "配置已同步" : "已同步"
        case "pending": return "配置未同步"
        case "local": return "未连接同步服务器"
        case "removed": return nonEmpty(t.error) ?? "这台电脑已被管理员移除"
        case "lost": return nonEmpty(t.error) ?? "服务器上没有这台电脑的记录：请等管理员重新登记"
        default: return nonEmpty(t.error).map { "配置同步失败：\($0)" } ?? "配置同步失败"
        }
    }

    /// Team 的服务器要更新：少了什么，谁来更新
    static func teamServerUpdate(_ t: HostTeam) -> String? {
        guard let u = t.update else { return nil }
        let why = nonEmpty(u).map { "：\($0)" } ?? ""
        return t.isOwner ? "服务器需要更新\(why)。请在这台电脑上的 cca App 中更新（数据不变，更新时服务器会暂停几秒）"
            : "服务器需要更新\(why)。请联系创建这个 Team 的管理员更新服务器"
    }

    /// 这台电脑在里面叫什么、给了它几个账号、服务器（host 是 false 时不写服务器：写在 Team 那一块的标题下面了）
    static func teamSummary(_ t: HostTeam, host: Bool = true) -> String {
        var parts: [String] = []
        if let d = nonEmpty(t.device) { parts.append("设备名 \(d)") }
        parts.append(t.accounts > 0 ? "已分配 \(t.accounts) 个账号" : "未分配账号")
        if host, let h = nonEmpty(t.host) { parts.append(h) }
        return parts.joined(separator: " · ")
    }

    /// Team 里入口的那一句（Mac App 的 teamEntries；那台电脑给了 entries、有入口时才有）：有几个、它现在经哪条路连服务器
    static func teamEntries(_ t: HostTeam) -> String? {
        guard let e = t.entries, !e.isEmpty else { return nil }
        let n = "入口 \(e.count) 个"
        if let v = nonEmpty(t.via) { return n + " · 这台电脑现在经 \(v) 连接服务器" }
        return t.state == "ok" ? n + " · 这台电脑现在直接连接服务器" : n
    }

    /// 这台电脑和这个 Team 是什么关系：身份牌上档位后面的那半句（Mac App 的 teamStanding）
    static func teamStanding(owner: Bool, admin: Bool) -> String { owner ? "你创建的" : admin ? "你是管理员" : "你是成员" }

    /// 管理员的标签：建 Team 的那台「管理员」，别的管理员授予的「管理员（受托）」；成员没有
    static func teamRole(_ t: HostTeam) -> String? {
        t.isAdmin ? (t.isOwner ? "管理员" : "管理员（受托）") : nil
    }

    /// Team 的「浏览器服务」那一行：给几个账号启用了、付费的什么时候到期（后面还排着别的档位时说接着用哪一档）；到期了说现在怎样（Mac 的 teamBrowser）
    static func teamBrowser(_ p: HostBrowserPlan, now: Double) -> String {
        let day = p.expiresEpoch.map { dayText($0, now: now) }
        if p.expired { return "浏览器服务的 \(p.label) 套餐\(day.map { " \($0)" } ?? "")到期了：启用过的照常能用，再启用账号按免费版算，云端存不了新的备份" }
        let then = p.laterLabel.map { "，之后接着用 \($0)" } ?? ""
        return "浏览器服务：\(p.used)/\(p.max) 个账号用独立浏览器" + (p.paid ? day.map { "，\($0)到期\(then)" } ?? "" : "")
    }

    /// 浏览器服务的档位徽章念什么：和账号自己的套餐（Claude 的 Max 这些）分清楚（Mac 的 browserPlanName）
    static func browserPlanName(_ label: String) -> String { "浏览器服务：\(label) 套餐" }
}