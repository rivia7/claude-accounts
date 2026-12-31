import Foundation

// 界面上的文字和判断（Texts、UsageLevel、Remedy、Attention；只依赖 Foundation，方便测试）。不重算 cca 的规则：只把 cca 给的码换成中文、按时间格式化。

/// 用量的颜色档：<70 正常，70–89 偏高，≥90 快用完。
enum UsageLevel: Sendable, Equatable {
    case normal, warning, critical

    init(percent: Double) {
        if percent >= 90 {
            self = .critical
        } else if percent >= 70 {
            self = .warning
        } else {
            self = .normal
        }
    }
}

/// 失败时给的补救按钮（PROTOCOL 4.3 第 5 条）。
enum Remedy: Sendable, Equatable {
    case none
    case routerSync
    case handoff(Handoff)
    case openURL(String)

    static let claudeDownload = "https://claude.ai/download"
    /// ChatGPT App（Codex 的桌面版）的官方安装包：`codex app` 没装 App 时自己下载的就是它（codex 0.172 里写着的地址）
    static let chatgptDownload = "https://persistent.oaistatic.com/codex-app-prod/Codex.dmg"
    /// Antigravity App（Google 的 agent 桌面版，Gemini 账号用 cca agy app 打开的那个）的下载页
    static let antigravityDownload = "https://antigravity.google/download"

    /// 按 fail 的 code 给补救（prefix 默认用工具的前缀；AppModel.remedy(for:) 传 state 里的 cli_prefix）。
    static func forCode(_ code: FailCode, tool: ToolID, key: String?, prefix: [String]? = nil) -> Remedy {
        let p = prefix ?? tool.defaultPrefix
        switch code {
        case .portClosed:
            return .routerSync
        case .tableInvalid, .nodeMissing:
            return .handoff(.edit(prefix: p))
        case .noRouter:
            return .handoff(.routerSetup)
        case .localUnavailable:
            return .handoff(.localSetup)
        case .notLoggedIn, .loginMismatch:
            guard let key else { return .none }
            return .handoff(.login(prefix: p, key: key, name: key))
        case .appMissing:
            // Claude App、Antigravity App 给下载页，ChatGPT App 给官方安装包（codex app 用的那一个）
            switch tool {
            case .claude: return .openURL(claudeDownload)
            case .codex: return .openURL(chatgptDownload)
            case .agy: return .openURL(antigravityDownload)
            default: return .none
            }
        case .toolMissing:
            // 辅助安装（cca 够新时才有，AppModel.remedy(for:) 按 hello.install_cli 把关）
            return .handoff(.installCLI(prefix: p, tool: tool))
        default:
            return .none
        }
    }

    var title: String? {
        switch self {
        case .none: return nil
        case .routerSync: return "同步路由器"
        case .handoff(let h): return h.inApp ? h.title + "…" : "在终端里运行 \(h.display)"
        case .openURL: return "去下载"
        }
    }
}

enum Texts {
    static let weekdays = ["日", "一", "二", "三", "四", "五", "六"]

    /// 一段时长：不到 1 分钟 / 25 分钟 / 2 小时 13 分 / 3 天 4 小时（和 cca 的 span 一样）。
    static func span(_ seconds: Double) -> String {
        let m = Int(max(seconds, 0) / 60)
        if m < 1 { return "不到 1 分钟" }
        if m < 60 { return "\(m) 分钟" }
        let h = m / 60, mm = m % 60
        if h < 24 { return mm > 0 ? "\(h) 小时 \(mm) 分" : "\(h) 小时" }
        let d = h / 24, hh = h % 24
        return hh > 0 ? "\(d) 天 \(hh) 小时" : "\(d) 天"
    }

    /// 多久以前：3 分钟 / 2 小时 / 4 天（和 cca 的 ago 一样，至少 1 分钟）。
    static func ago(_ seconds: Double) -> String {
        let m = Int(max(seconds, 0) / 60)
        if m < 60 { return "\(max(m, 1)) 分钟" }
        if m < 1440 { return "\(m / 60) 小时" }
        return "\(m / 1440) 天"
    }

    /// “刚刚” / “3 分钟前”。
    static func agoPhrase(_ seconds: Double) -> String {
        seconds < 60 ? "刚刚" : ago(seconds) + "前"
    }

    /// 重置时间：一天以内写还有多久（2 小时 13 分后重置），再远写星期几、几点（周二 09:00 重置）。
    static func resetText(epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        if epoch <= now { return "已重置" }
        if epoch - now < 86400 { return span(epoch - now) + "后重置" }
        return weekdayTime(epoch, calendar: calendar) + " 重置"
    }

    /// “周二 09:00”
    static func weekdayTime(_ epoch: Double, calendar: Calendar) -> String {
        let c = calendar.dateComponents([.weekday], from: Date(timeIntervalSince1970: epoch))
        return "周" + weekdays[((c.weekday ?? 1) - 1 + 7) % 7] + " " + clock(epoch, calendar: calendar)
    }

    /// “09:00”
    static func clock(_ epoch: Double, calendar: Calendar) -> String {
        let c = calendar.dateComponents([.hour, .minute], from: Date(timeIntervalSince1970: epoch))
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    static func percent(_ p: Double) -> String {
        "\(Int(p.rounded()))%"
    }

    /// 过去的某个时刻：今天的写几点（14:02），昨天的写“昨天 18:40”，一周内写星期几（周二 09:05），再早写日期（11 月 3 日，不是今年的带年份）。
    static func pastTime(_ epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        let d = Date(timeIntervalSince1970: epoch), n = Date(timeIntervalSince1970: now)
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: d), to: calendar.startOfDay(for: n)).day ?? 0
        if days <= 0 { return clock(epoch, calendar: calendar) }
        if days == 1 { return "昨天 " + clock(epoch, calendar: calendar) }
        if days < 7 { return weekdayTime(epoch, calendar: calendar) }
        return dayText(epoch, now: now, calendar: calendar)
    }

    /// “11 月 3 日”（不是今年的带年份：“2025 年 10 月 3 日”）
    static func dayText(_ epoch: Double, now: Double, calendar: Calendar) -> String {
        let c = calendar.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: epoch))
        let day = "\(c.month ?? 0) 月 \(c.day ?? 0) 日"
        return c.year == calendar.component(.year, from: Date(timeIntervalSince1970: now)) ? day : "\(c.year ?? 0) 年 " + day
    }

    /// 一台设备开着什么：“命令行里 2 个会话、Claude App 开着”
    static func deviceOpen(_ d: DeviceRow, appLabel: String) -> String {
        var parts: [String] = []
        if d.cli > 0 { parts.append("终端里 \(d.cli) 个会话") }
        if d.app { parts.append("\(appLabel) 开着") }
        return parts.joined(separator: "、")
    }

    /// 账号页「设备」里一台设备的状态（和 cca devices 的说法一样）：
    /// 在用 · 命令行里 2 个会话 · 14:02 起 / 开着，闲置 23 分钟 · 命令行里 1 个会话 / 离线 · 上次使用 10:20 / 没在用 · 上次使用 昨天 18:40
    static func deviceState(_ d: DeviceRow, appLabel: String, now: Double, calendar: Calendar = .current) -> String {
        let open = deviceOpen(d, appLabel: appLabel)
        let used = d.lastUsedEpoch.map { " · 上次使用 " + pastTime($0, now: now, calendar: calendar) } ?? ""
        switch d.state {
        case .inUse:
            return "在用" + (open.isEmpty ? "" : " · " + open) + (d.sinceEpoch.map { " · " + pastTime($0, now: now, calendar: calendar) + " 起" } ?? "")
        case .idle:
            return "开着，" + (d.lastActiveEpoch.map { "闲置 " + span(now - $0) } ?? "闲置") + (open.isEmpty ? "" : " · " + open)
        case .offline:
            return "离线" + used
        default:
            return "未使用" + used
        }
    }

    /// 离线那一行的说明（悬停、读屏）：最后一次回报时还开着会话，现在不知道
    static func deviceOfflineHelp(_ d: DeviceRow, now: Double) -> String {
        let seen = d.seenEpoch.map { agoPhrase(now - $0) } ?? "很久以前"
        return "\(seen)最后一次上报时还开着会话：可能已休眠、断网或被强行结束，无法确定现在是否在用"
    }

    /// 「设备」标题右边的一句：“1 台在用 · 1 台闲置”；都没在用时“现在没有设备在用”
    static func devicesSummary(_ rows: [DeviceRow]) -> String {
        let inUse = rows.filter { $0.state == .inUse }.count, idle = rows.filter { $0.state == .idle }.count
        var parts: [String] = []
        if inUse > 0 { parts.append("\(inUse) 台在用") }
        if idle > 0 { parts.append("\(idle) 台闲置") }
        return parts.isEmpty ? "暂无设备在用" : parts.joined(separator: " · ")
    }

    // MARK: API key（PROTOCOL 2.2 的 api_key）

    /// 官方账号 API key 那一行下面的一句。只有 cca 说这把 key 会经设备统计的服务器加密同步（`shared`）时才有：
    /// 从别的设备同步来的说哪台、什么时候记下的；这台 Mac 记下的说别的设备也能看到；没同步成的照 cca 给的原因说。
    static func apiKeyShare(_ k: APIKeyInfo, now: Double, calendar: Calendar = .current) -> String? {
        guard k.shared else { return nil }
        if let err = k.syncError { return "与其他设备同步失败：\(err)" }
        guard k.saved else { return "记录后，登录了这个账号的其他设备也能看到（加密同步，Team 的服务器看不到 key）。" }
        let when = k.savedEpoch.map { " " + pastTime($0, now: now, calendar: calendar) } ?? ""
        if let from = k.fromDevice { return "\(from)\(when) 记录，已加密同步到这台 Mac。" }
        return "这台 Mac\(when) 记录，登录了这个账号的其他设备也能看到（加密同步）。"
    }

    /// 「记录…」「输入…」的说明（悬停）
    static func apiKeyRecordHelp(isAPI: Bool, shared: Bool) -> String {
        if isAPI { return "输入这个账号的 key，存进这台 Mac 的钥匙串" }
        return shared
            ? "记录一个 API key 备查（例如在控制台创建的）：存进这台 Mac 的钥匙串，并加密同步给登录了这个账号的其他设备；cca 不会用它登录或启动这个账号"
            : "记录一个 API key 备查（例如在控制台创建的）：只存进这台 Mac 的钥匙串，cca 不会用它登录或启动这个账号"
    }

    /// 分模型的每周额度（Fable）下面那句话：它和本周总额度的关系（份额是 cca 认出来给的，PROTOCOL 3.1）。Fable 用的是本周总额度的一部分，
    /// 不是另外一份：平时“Fable 最多占本周额度的 50%，已占 6%”；它那份用完了时说清楚账号没用完：“Fable 的份额用完了，别的模型还能用本周
    /// 剩下的 49%”（本周的也用完了就只说前半句）。名字写在句子里：只写“最多用本周额度的 50%”会被看成整个账号最多只能用一半。
    /// cca 没认出份额时只说它的额度单独计。
    static func modelShare(_ m: ModelWindow, weekly: UsageWindow?) -> String {
        // 剩下多少按显示出来的百分比减（本周 51% 就说剩 49%，两个数加起来是 100）
        let left = weekly.flatMap { w in w.reset ? nil : w.utilization.map { 100 - $0.rounded() } }
        return modelShare(nonEmpty(m.name) ?? "这个模型", allowance: m.allowancePercentOfWeekly, used: m.usedPercentOfWeekly,
                          full: !m.window.reset && (m.window.utilization ?? 0) >= 100, weeklyLeft: left)
    }

    static func modelShare(_ name: String, allowance: Double?, used: Double?, full: Bool = false, weeklyLeft: Double? = nil) -> String {
        guard let allowance else { return "\(name) 单独计算额度" }
        if full {
            return "\(name) 的额度已用完" + (weeklyLeft.flatMap { $0 > 0 ? "，其他模型还能用本周剩余的 \(percent($0))" : nil } ?? "")
        }
        return "\(name) 最多可用本周额度的 \(percent(allowance))" + (used.map { "，已用 \(percent($0))" } ?? "")
    }

    /// 什么时候过期（重置机会）：“11 月 20 日过期”（今年以内不写年份），一天以内写还有多久（“5 小时 3 分后过期”）。
    static func expiryText(epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        if epoch <= now { return "已过期" }
        if epoch - now < 86400 { return span(epoch - now) + "后过期" }
        return dayText(epoch, now: now, calendar: calendar) + "过期"
    }

    /// 重置机会什么时候过期：「最早一次 11 月 21 日过期」（只有一次时不说最早）；不过期、cca 没说时是 nil。
    static func resetExpiry(_ rc: ResetCredits, now: Double, calendar: Calendar = .current) -> String? {
        guard let e = rc.nextExpiresEpoch else { return nil }
        return ((rc.availableCount ?? 0) > 1 ? "最早一次 " : "") + expiryText(epoch: e, now: now, calendar: calendar)
    }

    /// 总览卡片的提示和读屏：「还能重置额度 2 次，最早一次 11 月 21 日过期」；没有重置机会时是 nil。
    static func resetSummary(_ rc: ResetCredits?, now: Double, calendar: Calendar = .current) -> String? {
        guard let rc, let n = rc.availableCount, n > 0 else { return nil }
        let count = "还能重置额度 \(n) 次"
        return resetExpiry(rc, now: now, calendar: calendar).map { count + "，" + $0 } ?? count
    }

    /// Claude Code 登录时记下的套餐过时了（cca 给的 `outdated_login_plan`）：「Claude Code 里记的套餐还是 Pro，账号现在是 Max」，
    /// 不知道账号现在的套餐时只说前半句。账号页那句话、用量下面那一行都用它。
    static func outdatedLoginPlan(_ old: String, current: String?) -> String {
        "Claude Code 记录的套餐仍是 \(old)" + (nonEmpty(current).map { "，账号现在是 \($0)" } ?? "")
    }

    // MARK: Team（PROTOCOL 4.14）

    static let sharingTitle = "共享与同步"
    /// 页上的切换：这一样和「浏览器」（browserTitle）
    static let sharingViewTeam = "Team"
    static let sharingTeamNote = "Team 给这台 Mac 的账号：管理员定好每个账号走哪个节点、给哪些设备；设备统计、折合金额经这个 Team 的服务器在几台设备之间同步。"

    /// 侧栏「共享与同步」下面那句（短写，免得截断）：在 Team 里时一个说名字、几个说几个，不在时说还没加入；页上还有「浏览器」时（browsers）一起写上，
    /// teams 是 nil：cca 没有 Team，只有「浏览器」
    static func sharingSubtitle(teams: [String]?, browsers: Bool = false) -> String {
        guard let teams else { return browserSidebarNote }
        if teams.isEmpty { return browsers ? "未加入 Team · \(browserTitle)" : "未加入 Team" }
        if teams.count == 1 {
            let name = nonEmpty(teams[0]) ?? "Team"
            return browsers ? "\(name) · \(browserTitle)" : "在「\(name)」里"
        }
        return browsers ? "\(teams.count) 个 Team · \(browserTitle)" : "在 \(teams.count) 个 Team 里"
    }

    /// 筛选菜单里一项的名字：全部账号、Team 的名字（不在了的写编号的开头）、不在 Team 里的
    static func teamFilter(_ f: TeamFilter, teams: [TeamEntry]) -> String {
        switch f {
        case .all: return "全部账号"
        case .team(let id): return teams.first { $0.id == id }.map { nonEmpty($0.name) ?? String(id.prefix(8)) } ?? String(id.prefix(8))
        case .outside: return "不在 Team 里的"
        }
    }

    /// Team 那一行状态：照 cca 给的 `config.teams[].state` 说（没同步成、被移除、记录没了时 cca 给了原因）
    static func teamState(_ t: TeamEntry) -> String {
        switch t.state {
        case .ok: return t.seq > 0 ? "配置已同步" : "已同步"
        case .pending: return "配置未同步"
        case .local: return "未连接同步服务器"
        case .removed: return nonEmpty(t.error) ?? "这台设备已被管理员移除"
        case .lost: return nonEmpty(t.error) ?? "服务器上没有这台设备的记录：请等管理员重新登记"
        default: return nonEmpty(t.error).map { "配置同步失败：\($0)" } ?? "配置同步失败"
        }
    }

    /// 这台设备和这个 Team 是什么关系：身份牌上档位后面的那半句（终端的 `cca team`、两个手机上说的是同样的话）
    static func teamStanding(owner: Bool, admin: Bool) -> String { owner ? "你创建的" : admin ? "你是管理员" : "你是成员" }

    /// Team 的服务器要更新：少了什么（cca 给的），谁来更新
    static func teamServerUpdate(_ t: TeamEntry, _ u: TeamServerUpdate) -> String {
        let why = nonEmpty(u.why).map { "：\($0)" } ?? ""
        return t.isOwner ? "服务器需要更新\(why)。数据不变，更新时服务器会暂停几秒" : "服务器需要更新\(why)。请联系创建这个 Team 的管理员更新服务器"
    }

    /// Team 的第二行：这台设备在里面叫什么、给了它几个账号、服务器
    static func teamSummary(_ t: TeamEntry) -> String {
        var parts: [String] = []
        if let d = nonEmpty(t.device) { parts.append("设备名 \(d)") }
        parts.append(t.accounts > 0 ? "已分配 \(t.accounts) 个账号" : "未分配账号")
        if let h = nonEmpty(t.host) { parts.append(h) }
        return parts.joined(separator: " · ")
    }

    /// Team 卡片上入口的那一句（cca 给了 `entries`、有入口时才有；PROTOCOL 4.14「入口」）：有几个、这台 Mac 现在经哪条路连服务器
    static func teamEntries(_ t: TeamEntry) -> String? {
        guard let e = t.entries, !e.isEmpty else { return nil }
        let n = "入口 \(e.count) 个"
        if let v = nonEmpty(t.via) { return n + " · 这台 Mac 现在经 \(v) 连接服务器" }
        return t.state == .ok ? n + " · 这台 Mac 现在直接连接服务器" : n
    }

    /// 一个入口那一行：地址，在不在转连接（建 Team 的设备问得到；和终端的 `cca team entry` 说的一样），这台 Mac 把它装在了哪台
    /// （不是地址里那一台时才说）、现在是不是经它连服务器
    static func teamEntryLine(_ e: TeamEntryPoint, now: Double) -> String {
        var parts = [e.host]
        switch e.state {
        case .ok: parts.append("在转连接")
        case .quiet: parts.append(e.seenEpoch.map { ago(now - $0) + "没连上服务器了" } ?? "有一阵没连上服务器了")
        case .never: parts.append("服务器启动以来还没连上来过")
        default: break
        }
        // 装在哪台：就是地址里的那一台时不再说一遍（这一行有「更新…」的就是这台 Mac 装的，登录哪台在它的说明里）
        if let t = e.target, !sameMachine(t, e.host) { parts.append("经 SSH 装在 \(t)") }
        if e.stale { parts.append("还指向原来的服务器") }
        if e.using { parts.append("这台 Mac 现在经它连接") }
        return parts.joined(separator: " · ")
    }

    /// SSH 的目标（[用户@]主机）和入口的地址（主机:端口）是不是同一个主机名
    private static func sameMachine(_ target: String, _ host: String) -> Bool {
        let machine = target.split(separator: "@").last.map(String.init) ?? target
        var name = host
        if !name.hasSuffix("]"), let colon = name.lastIndex(of: ":") { name = String(name[..<colon]) }
        name = name.trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
        return machine.caseInsensitiveCompare(name) == .orderedSame
    }

    /// 已经不是入口、程序还留在那台机器上的那一行
    static func teamEntryLeftover(_ l: TeamEntryLeftover) -> String {
        "\(l.host) 已经不是入口，程序还装在 \(l.target) 上"
    }

    /// 「入口」一块下面的说明：入口是什么、设备怎么挑；不是建 Team 的设备时说在哪加
    static func teamEntriesNote(owner: Bool, empty: Bool) -> String {
        let what = "入口是另一台机器上只转发连接的小程序：连不上服务器、连得上它的设备经它同步配置和用量、接远程会话，它看不到内容。"
        let pick = empty ? "" : "各台设备自己挑连得上的地址（上次连通的优先）。"
        let stuck = "已经连不上服务器的设备收不到新的配置：在那台设备上用「更多」里的「手动添加入口地址…」。"
        return what + pick + (owner ? stuck : "添加、去掉入口要在创建这个 Team 的设备上。" + stuck)
    }

    /// Team 的「浏览器服务」那一行：给几个账号启用了、付费的什么时候到期（后面还排着别的档位时说接着用哪一档）；到期了、没激活时说要做什么
    /// （PROTOCOL 4.14 的 `browser_plan`）
    static func teamBrowser(_ p: TeamBrowserPlan?, now: Double, calendar: Calendar = .current) -> String {
        guard let p, p.activated else { return "浏览器服务还没激活：激活以后，账号能用各自独立的浏览器。免费版不用注册" }
        let day = p.expiresEpoch.map { dayText($0, now: now, calendar: calendar) }
        if p.expired { return "浏览器服务的 \(p.label) 套餐\(day.map { " \($0)" } ?? "")到期了：启用过的照常能用，再启用账号按免费版算，云端存不了新的备份" }
        let then = p.later.first.map { "，之后接着用 \($0.label)" } ?? ""
        return "浏览器服务：\(p.usedProfiles)/\(p.maxProfiles) 个账号用独立浏览器" + (p.paid ? day.map { "，\($0)到期\(then)" } ?? "" : "")
    }

    /// 浏览器服务的档位徽章念什么、悬停说什么：和账号自己的套餐（Claude 的 Max 这些）分清楚
    static func browserPlanName(_ label: String) -> String { "浏览器服务：\(label) 套餐" }

    /// 鼠标指着账号旁边的 Team 标签（那里只有牌子和名字）：哪个 Team、它的浏览器服务是哪一档
    static func teamTagHelp(_ t: TeamEntry) -> String {
        let plan = t.browserPlan.flatMap { $0.activated ? "，" + browserPlanName($0.label) + ($0.expired ? "，到期了" : "") : nil } ?? ""
        return "Team「\(nonEmpty(t.name) ?? String(t.id.prefix(8)))」" + plan
    }

    /// Team 里的一个账号：有别名的「别名（邮箱）」，没有的只写邮箱；哪种工具的写在前面（菜单里用）
    static func teamAccountName(_ a: TeamAccount) -> String { nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? a.email }
    static func teamAccountItem(_ a: TeamAccount) -> String { "\(product(a.tool)) · \(teamAccountName(a))" }

    /// 给一个账号定的浏览器配置：「MacBook Air (13-inch, 2025) · Apple M4 · 第 2 版」（真实硬件是每台 Mac 用自己的）；还没定的说什么时候定
    static func teamBrowserConfig(_ c: TeamBrowserConfig?) -> String {
        guard let c else { return "还没定配置" }
        let what = c.host ? ["真实硬件（每台 Mac 用自己的）"] : [c.model, c.chip].compactMap { $0 }
        return (what + ["第 \(c.rev) 版"]).joined(separator: " · ")
    }

    /// 配置是谁定的（悬停提示）：「12 月 18 日在 studio-mac 上定的」
    static func teamBrowserConfigBy(_ c: TeamBrowserConfig?, now: Double, calendar: Calendar = .current) -> String? {
        guard let at = c?.atEpoch else { return nil }
        return dayText(at, now: now, calendar: calendar) + (c?.by.map { "在 \($0) 上" } ?? "") + "定的"
    }

    /// 管理员的「信任的转发中转」那一行：这个 Team 给的账号（cca 3.8.1 起三种工具的；3.8.0 只有 Claude 的）在各台设备上信任哪些
    /// （`team devices --json` 的 `mail_forwarders`）；others：下面还有单独给账号的（`account_forwarders`）：一个都不信时不说「只认直签的」
    static func teamForwarders(_ domains: [String], others: Bool = false) -> String {
        guard !domains.isEmpty else {
            return others ? "给每个账号的：不信任（只有下面单独设了的账号信任转发中转）" : "不信任：这个 Team 给的账号只认直签的登录邮件（Anthropic、OpenAI、Google 自己签名的）"
        }
        let it = domains.count > 1 ? "它们" : "它"
        return "信任 \(domains.joined(separator: "、"))（不安全）：经\(it)转来、标着来自 Anthropic、OpenAI、Google 的登录邮件也会认（Claude 的登录链接会打开，ChatGPT、Gemini 的验证码会复制到剪贴板）。各台设备上都关不掉"
    }

    /// 「信任的转发中转」里单独给一个账号的那一行（cca 3.8.0 起，`team devices --json` 的 `account_forwarders`）：这个账号信任的是上面给
    /// 每个账号的加上这几个
    static func teamAccountForwarders(_ a: TeamAccount, _ domains: [String]) -> String {
        let who = nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? "\(a.email) "
        return "\(who)单独信任 \(domains.joined(separator: "、"))（不安全）"
    }

    /// 账号页「邮箱」一节，Team 给的账号（cca 3.7.11 起，`mail.team_forwarders`）：信任哪些转发中转照 Team 的配置，这台 Mac 上改不了。
    /// vendor：这个账号的登录邮件是谁发的（`mailVendor`）
    static func mailTeamForwarders(_ f: TeamForwarders, vendor: String = "Anthropic") -> String {
        let team = nonEmpty(f.teamName) ?? String(f.team.prefix(8))
        guard !f.domains.isEmpty else { return "按 Team「\(team)」的配置，不信任转发中转：只认带 \(vendor) 签名的登录邮件" }
        let these = f.domains.count > 1 ? "这些" : "这个"
        return "按 Team「\(team)」的配置，信任来自 \(f.domains.joined(separator: "、")) 的转发（不安全）：\(these)中转重签了邮件，cca 没法再验 \(vendor) 的签名，"
            + "只能信\(these)域名。这台 Mac 上改不了，要改请找 Team 的管理员"
    }

    /// 这台 Mac 以前给这个账号登记的转发中转（照 Team 的配置以后不算数了）；没登记过是 nil
    static func mailTeamForwarderStale(_ f: TeamForwarders) -> String? {
        guard let local = nonEmpty(f.local) else { return nil }
        return "这台 Mac 以前登记的 \(local) 不算数了：这个账号照 Team「\(nonEmpty(f.teamName) ?? String(f.team.prefix(8)))」的配置"
    }

    /// 管理员的「登录密码」里设了的账号那一行（cca 3.8.9 起，`team devices --json` 的 `login_passwords`）
    static func teamAccountPassword(_ a: TeamAccount) -> String {
        let who = nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? a.email
        return "\(product(a.tool)) 账号 \(who)：登录时自动填密码"
    }

    /// 管理员的「登录用的 iPhone」里一个账号那一行（cca 4.1.11 起，`team devices --json` 的 `ios_login`）
    static func teamAccountIOS(_ a: TeamAccount, _ device: String) -> String {
        let who = nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? "\(a.email) "
        return "\(who)在 \(device) 上登录"
    }

    /// 管理员的「登录用的 iPhone」里怎么连那些手机那一行
    static func teamIOSHost(_ h: IOSHost) -> String {
        let more = iosHostDetail(h)
        return (h.ssh.map { "这些 iPhone 接在 \($0) 上" } ?? "没写这些 iPhone 接在哪台 Mac 上：各台设备照自己配的") + (more.isEmpty ? "" : "（\(more)）")
    }

    /// 管理员的「登录用的 iPhone」最下面那段说明里，设备解析程序在哪运行、各台设备要做什么；没写它的不说
    static func teamIOSProgram(_ h: IOSHost) -> String {
        guard h.resolver != nil else { return "" }
        return h.resolverOverSSH ? "设备解析程序在那台 Mac 上运行，各台设备不用装。"
            : "设备解析程序在各台设备上运行，那里装了、有人同意过才用；不想各自装，就放到那台 Mac 上（「修改…」里选）。"
    }

    /// 地址以外的几项，一项一截：「Swipt 配置目录 …、带着 SSH 私钥、设备解析程序 …」；都没写是空的
    private static func iosHostDetail(_ h: IOSHost) -> String {
        let carried = [h.keyFingerprint.map { _ in "SSH 私钥" }, h.hostFingerprint.map { _ in "主机密钥" }].compactMap { $0 }.joined(separator: "和")
        return [("Swipt 配置目录", h.configHome), ("带着", nonEmpty(carried)), ("SSH 私钥", h.sshKey),
                (h.resolverOverSSH ? "那台 Mac 上的设备解析程序" : "设备解析程序", h.resolver),
                ("Device Hub 端口", h.hubPort.map(String.init)), ("Device Hub 令牌文件", h.hubTokenFile)]
            .compactMap { label, v in v.map { "\(label) \($0)" } }.joined(separator: "、")
    }

    /// 账号页「iOS 登录」里 Team 写的怎么连手机那一行：还要人做点什么才照它来（cca 4.1.13 起，`config.ios_login.teams`）；照它的用着是 nil
    static func iosTeamHost(_ t: IOSTeamHost) -> String? {
        let program = t.host.resolver ?? ""
        switch t.state {
        case .used: return nil
        case .ask: return "登录前要先由「\(t.name)」的设备解析程序准备手机：它是这台 Mac 上的 \(program)，你同意了 cca 才运行它"
        case .missing: return "登录前要先由「\(t.name)」的设备解析程序准备手机，这台 Mac 上没有它，或者运行不了：\(program)。装好了再试；放在别的地方的填它的路径；不想每台都装，请管理员把它放到手机接着的那台 Mac 上"
        case .own:
            let more = iosHostDetail(t.host)
            return "这台 Mac 上自己配了怎么连手机，没用「\(t.name)」写好的：\(t.host.ssh ?? "没写接在哪台 Mac 上")" + (more.isEmpty ? "" : "（\(more)）")
        }
    }

    /// 账号页「iOS 登录」的菜单里：登录的脚本没走完时请谁看着屏幕接着做（cca 4.1.13 起，`config.ios_login.helper`）
    static let iosHelperMenu = "脚本没走完时请 Gemini 接着做（所有账号）"
    static let iosHelperNote = "它看着手机的截图一步一步操作：登录页、信箱里看得到的内容会发给 Google"
    static func iosHelper(_ who: IOSHelper, name: String? = nil) -> String {
        switch who {
        case .ask: "每次问我"
        case .off: "不请"
        case .account(let key): "请 \(name ?? key) 接着做"
        }
    }
    static func iosHelperSaved(_ who: IOSHelper, name: String?) -> String {
        switch who {
        case .ask: "以后在 iOS 设备上登录、脚本没走完时会问你"
        case .off: "以后在 iOS 设备上登录、脚本没走完时不请 Gemini"
        case .account(let key): "以后在 iOS 设备上登录、脚本没走完时请 Gemini 账号「\(name ?? key)」接着做"
        }
    }

    /// 管理员的「收登录邮件的 Gmail」里一个账号那一行（cca 3.8.0 起，`team devices --json` 的 `account_gmail`）；gmail 是 nil：默认的也不用
    static func teamAccountGmail(_ a: TeamAccount, _ gmail: String?) -> String {
        let who = nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? "\(a.email) "
        return who + (gmail.map { "用 \($0) 收登录邮件" } ?? "不用默认的，照各台设备自己配的")
    }

    /// 「收登录邮件的 Gmail」最前面那一行：默认的那个（cca 4.1.17 起，`default_gmail`），用着它的账号有几个
    static func teamDefaultGmail(_ gmail: String?, using n: Int) -> String {
        gmail.map { "默认用 \($0) 收登录邮件：" + (n == 0 ? "现在没有账号用它" : "没单独设的 \(n) 个账号都用它") }
            ?? "没有默认的：没单独设的账号照各台设备自己配的"
    }

    /// 账号页「邮箱」一节的状态行，Gmail 是 Team 给的（cca 3.8.0 起，`mail.team_gmail`）：照那个 Team 的配置，这台 Mac 上改不了
    static func mailTeamGmail(_ g: TeamGmail, auto: Bool, code: Bool = false) -> String {
        "用 Team「\(nonEmpty(g.teamName) ?? String(g.team.prefix(8)))」给的 \(g.user) 收登录邮件"
            + mailAuto(auto, code: code)
            + "。这台 Mac 上改不了，要改请找 Team 的管理员"
    }

    /// 「邮箱」一节状态行的后半句：登录时自不自动交出去（code：ChatGPT、Antigravity 的验证码是复制到剪贴板）
    static func mailAuto(_ auto: Bool, code: Bool) -> String {
        if code { return auto ? "，登录时验证码一到就复制到剪贴板" : "，登录时不自动复制（用下面的列表手动复制）" }
        return auto ? "，登录时自动打开里面的链接" : "，登录时不自动打开（用下面的列表手动打开）"
    }

    /// 邮箱助手：这种账号的登录邮件是谁发的（cca 的规则里的发件方）
    static func mailVendor(_ t: ToolID) -> String { t == .codex ? "OpenAI" : t == .agy ? "Google" : "Anthropic" }

    /// 这台 Mac 以前给这个账号单独配的 Gmail（照 Team 给的以后不算数了）；没配过是 nil
    static func mailTeamGmailStale(_ g: TeamGmail) -> String? {
        guard let local = nonEmpty(g.local) else { return nil }
        return "这台 Mac 单独给这个账号配的 \(local) 不算数了：这个账号用 Team「\(nonEmpty(g.teamName) ?? String(g.team.prefix(8)))」给的 Gmail"
    }

    /// 管理员看一台设备：状态、给了它几个账号、它手里的配置是不是最新的（不说第几版：序号只是 cca 用来比新旧的）
    static func teamDeviceDetail(_ d: TeamDevice, accounts total: Int, now: Double) -> String {
        var parts: [String] = []
        switch d.state {
        case .joined, .local:
            if let age = d.seenAge { parts.append(agoPhrase(age) + "在线") } else { parts.append(d.state == .local ? "未连接服务器" : "已加入") }
        case .invited:
            parts.append(d.expiresEpoch.map { $0 > now ? "邀请未使用（" + untilPhrase($0 - now) + "后过期）" : "邀请已过期" } ?? "邀请未使用")
        case .expired: parts.append("邀请已过期，未使用")
        default: parts.append(d.state.rawValue) // 退出了的、移除了的界面上不列（TeamDeviceState.removed），不会到这里
        }
        if d.state.active {
            parts.append(d.grantsAll ? "全部账号" : "\(d.grantCount(of: total)) 个账号")
            if let have = d.have, d.seq > 0 { parts.append(have >= d.seq ? "配置已是最新" : "配置还不是最新") }
        }
        return parts.joined(separator: " · ")
    }

    /// 还有多久（邀请多久以后过期）：几天、几小时、几分钟
    static func untilPhrase(_ seconds: Double) -> String {
        let s = max(0, seconds)
        if s >= 2 * 86400 { return "\(Int(s / 86400)) 天" }
        if s >= 2 * 3600 { return "\(Int(s / 3600)) 小时" }
        return "\(max(1, Int(s / 60))) 分钟"
    }

    // MARK: 远程会话（PROTOCOL 9）

    /// 别的机器上的程序写的一行字（终端的标题）显示之前：控制字符、看不见的排版字符（改文字方向的、零宽的、标签字符）去掉，
    /// 换行换段当空格，截短。cca 给的会话说明（机器名、文件夹）它自己过滤过了，这个是 App 直接从终端里拿到的
    static func plainLine(_ s: String, max: Int) -> String {
        var out = String.UnicodeScalarView()
        for u in s.unicodeScalars {
            switch u.properties.generalCategory {
            case .control, .format, .surrogate, .privateUse, .unassigned: continue
            case .lineSeparator, .paragraphSeparator: out.append(" ")
            default: out.append(u)
            }
        }
        return String(String(out).trimmingCharacters(in: .whitespaces).prefix(max))
    }

    /// 一个会话的名字：「Claude Code · 工作」（工具不认识、没给时只有账号的名字）
    static func remoteTitle(_ s: RemoteSession) -> String {
        [s.tool.map { cliProduct($0) }, nonEmpty(s.name)].compactMap { $0 }.joined(separator: " · ")
    }

    /// 会话叫什么：起了别名（`alias`）的是别名，没起的是 `remoteTitle`，都没有的是编号的前 8 位
    static func remoteName(_ s: RemoteSession) -> String {
        s.alias ?? nonEmpty(remoteTitle(s)) ?? s.short
    }

    /// 账号的短名字：别名；没起别名的（名字是邮箱）只要 @ 前面那一截（和 cca 给别的机器看的一样）
    static func remoteAccountName(_ s: RemoteSession) -> String? {
        guard let n = nonEmpty(s.name) else { return nil }
        if let at = n.firstIndex(of: "@"), at > n.startIndex { return String(n[..<at]) }
        return n
    }

    /// 开着的终端那一排里各个会话的名字（和 sessions 一一对应）：起了别名的写别名，没起的只写账号的短名字（「工作」）。几个开着的终端名字一样时，只给这几个
    /// 依次补上分得开它们的那一项：程序（「工作 · Codex」）、文件夹的最后一段、在哪台机器，还分不开的最后补上编号的前 8 位（这几个
    /// 都一样的那一项不补：补了也分不开）。程序、机器、文件夹、内容简介都在鼠标停上去的说明里（`remoteTabHelp`）
    static func remoteTabs(_ sessions: [RemoteSession]) -> [String] {
        var names = sessions.map { $0.alias ?? remoteAccountName($0) ?? $0.short }
        let more: [(RemoteSession) -> String?] = [
            { $0.tool.map { cliProduct($0) } },
            { s in nonEmpty(s.cwd)?.split(separator: "/").last.map(String.init).flatMap { $0 == "~" ? nil : $0 } },
            { $0.isLocal ? "这台 Mac" : nonEmpty($0.machine) },
            { $0.short },
        ]
        for add in more {
            let same = Dictionary(grouping: names.indices, by: { names[$0] }).values.filter { $0.count > 1 }
            if same.isEmpty { break }
            for group in same {
                let extra = group.map { add(sessions[$0]) }
                guard Set(extra.map { $0 ?? "" }).count > 1 else { continue }
                for (i, x) in zip(group, extra) { if let x { names[i] += " · " + x } }
            }
        }
        return names
    }

    /// 那一排里一格的说明（鼠标停上去时）：有内容简介的头一行是它；再一行是程序和账号、在哪台机器、文件夹，断开了的说一声
    static func remoteTabHelp(_ s: RemoteSession, ended: Bool) -> String {
        let place = [nonEmpty(remoteTitle(s)), s.isLocal ? "这台 Mac" : nonEmpty(s.machine) ?? "另一台机器", nonEmpty(s.cwd), ended ? "已经断开" : nil]
            .compactMap { $0 }.joined(separator: " · ")
        return [s.topic, place].compactMap { $0 }.joined(separator: "\n")
    }

    /// 「全部 N 个」里的一项：那一排里的名字，后面是内容简介，只看的、断开了的说一声
    static func remoteTabMenuItem(_ name: String, topic: String?, readOnly: Bool, ended: Bool) -> String {
        [name, topic, readOnly ? "只看" : nil, ended ? "已断开" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 会话里跑的是哪个程序（终端里的 harness：Claude Code、Codex、Antigravity）：说会话、模板、共享设置、程序本身时用；说账号、额度、套餐用 product 的模型名（docs/dev/accounts.md「叫法」）
    static func cliProduct(_ tool: ToolID) -> String {
        switch tool {
        case .claude: return "Claude Code"
        case .codex: return "Codex"
        case .agy: return "Antigravity"
        default: return tool.rawValue
        }
    }

    /// 会话的第二行：「~/srv/api · 已运行 2 小时 · 本次 $1.25 · 另有 1 处接入」。usd 是这次花了多少（`AppModel.remoteUSD`，不知道是 nil）
    static func remoteDetail(_ s: RemoteSession, now: Double, usd: Double? = nil) -> String {
        var parts: [String] = []
        if let d = nonEmpty(s.cwd) { parts.append(d) }
        if let t = s.sinceEpoch { parts.append("已运行 " + span(now - t)) }
        if let usd { parts.append("本次 " + money(usd)) }
        // 协作的队员是领队开的、本来就没有终端（这一轮怎么样了在标签上）：不说终端
        if let open = s.localTerminal, s.swarm?.isLead != false { parts.append(open ? "启动它的终端仍开着" : "启动它的终端已关闭") }
        if s.viewers > 0 { parts.append("另有 \(s.viewers) 处接入") }
        return parts.joined(separator: " · ")
    }

    /// 别的机器上的启动器起不了会话的原因（`state` 不是 ok：没有回应、没连着服务器）
    static func launcherDown(_ machine: String, _ state: RemoteSessionState) -> String {
        state == .busy ? "「\(machine)」没有回应（可能睡着了），暂时无法新建会话" : "「\(machine)」暂时未连接服务器，无法新建会话"
    }

    /// 接不上的会话为什么接不上；接得上的是 nil
    static func remoteStateNote(_ s: RemoteSession) -> String? {
        switch s.state {
        case .ok: return nil
        case .busy: return "无响应"
        case .offline: return "那台机器离线"
        default: return "暂时无法连接"
        }
    }

    static func remoteAccess(_ a: RemoteAccess) -> String {
        switch a {
        case .control: return "查看和操作"
        case .view: return "只看"
        case .none: return "禁止接入"
        default: return a.rawValue
        }
    }

    /// 配对过的机器的第二行：「11 月 3 日配对 · 配对码是这台 Mac 显示的」；手机（`web`：手机上的 cca App 扫这台 Mac 的二维码，
    /// 3.5.3 起的手机浏览器里的那一页也是它）是「11 月 3 日配对 · 用手机扫码」
    static func remotePeerDetail(_ p: RemotePeer, now: Double, calendar: Calendar = .current) -> String {
        var parts: [String] = []
        if let t = p.pairedEpoch { parts.append(pastTime(t, now: now, calendar: calendar) + " 配对") }
        parts.append(p.web ? "用手机扫码" : p.shown ? "配对码是这台 Mac 显示的" : "配对码是它显示的")
        return parts.joined(separator: " · ")
    }

    /// 界面里的终端结束以后的那句话（`cca remote attach` 的退出码，PROTOCOL 9.3）。listed：会话还在最近一次查到的列表里
    static func remoteEnded(code: Int32, closedByUser: Bool, listed: Bool) -> String {
        if closedByUser { return "已断开，会话仍在运行" }
        switch code {
        case 65: return "找不到这个会话（可能已结束）"
        case 66: return "无法经服务器连接那台机器"
        case 68: return "连接已断开，重新连接失败（原因见终端的最后一行）"
        case 64, 69: return "接入失败（退出码 \(code)）"
        case 70: return "已断开，会话仍在运行"   // 按键送不到程序时按了 Ctrl+C（多半已经照它关掉了这个终端）
        default: return listed ? "已断开，会话仍在运行" : (code == 0 ? "会话已结束" : "会话已结束（退出码 \(code)）")
        }
    }

    /// 远程启动的模板用不了的原因（PROTOCOL 9.4 的 `problem`）：标在那一行的名字后面
    static func remoteTemplateProblem(_ p: RemoteTemplateProblem) -> String {
        switch p {
        case .noAccount: return "没有账号"
        case .noDir: return "文件夹不存在"
        case .badArgs: return "参数不可用"
        case .noRelay: return "不经中转"
        case .noSwarm: return "队员的账号都不在了"
        case .noRoots: return "没有授权目录"
        default: return "暂不可用"
        }
    }

    /// 同上，长一点（鼠标停在上面时）：怎么了、怎么办
    static func remoteTemplateProblemHelp(_ p: RemoteTemplateProblem) -> String {
        switch p {
        case .noAccount: return "这台 Mac 上还没有这个工具的账号：先添加一个，模板才能用（账号在启动会话时选择）"
        case .noDir: return "文件夹不存在：请修改模板，换一个文件夹"
        case .badArgs: return "参数不可用（例如打印模式这类运行完就退出的，或未通过启动前的检查）：请修改参数"
        case .noRelay: return "这个工具的账号的会话都不经中转（这台 Mac 未加入 Team）：已配对的设备看不到这个模板"
        case .noSwarm: return "「协作」圈给队员的账号都不在账号表里了：请修改模板，重新圈几个账号"
        case .noRoots: return "这个模板在启动时选项目，但还没有授权目录：请先在下面添加一个，对方才有项目可选"
        default: return "这个模板暂不可用"
        }
    }

    /// 没写文件夹的模板：启动的那一头从授权目录里挑（和 cca 的 `ANY_DIR` 一样的说法）
    static let templateAnyDir = "启动时选项目"

    /// 能挑的项目分的组：最近用过的、哪个授权目录里的
    static func projectGroup(_ g: RemoteProjectGroup) -> String { g.root.map { $0.isEmpty ? "其他" : $0 } ?? "最近用过" }

    /// 在别的机器上启动时能挑的一个项目怎么写：在授权目录 root 那一组里的写它下面的那一截（root 自己写明是授权目录本身），
    /// 「最近用过」里的（root 是 nil）写最后一截，后面是在哪
    static func projectRow(_ dir: String, in root: String?) -> (name: String, note: String?) {
        let last = dir.split(separator: "/").last.map(String.init) ?? dir
        guard let root, !root.isEmpty else {
            let place = dir.contains("/") ? String(dir.dropLast(last.count)) : ""
            return (last, nonEmpty(place.count > 1 && place.hasSuffix("/") ? String(place.dropLast()) : place))
        }
        if dir == root { return (last, "授权目录本身") }
        return (dir.hasPrefix(root + "/") ? String(dir.dropFirst(root.count + 1)) : dir, nil)
    }

    /// 能挑的项目没列全时说一句；列全了是 nil
    static func projectsNote(_ p: RemoteProjectsDoc) -> String? {
        let parts = [p.more > 0 ? "另外 \(p.more) 个没有列出来（太多了）" : nil,
                     p.partial ? "有的授权目录没有读到，只能选它本身：那台机器可能正在询问是否允许读取" : nil].compactMap { $0 }
        return nonEmpty(parts.joined(separator: "；"))
    }

    /// 模板的第二行：「~/projects/site · --model opus」（dir 是给人看的那样；账号不在模板里：起会话时挑）；带着协作的最后是 swarm
    /// （`AppModel.remoteTemplateSwarmText`：圈的账号要照这台 Mac 上的名字说）
    static func remoteTemplateDetail(_ t: RemoteTemplate, dir: String, swarm: String? = nil) -> String {
        [nonEmpty(dir), nonEmpty(t.argsLine), nonEmpty(templateKnobs(model: t.model, effort: t.effort, fast: t.fast)), swarm.flatMap(nonEmpty)]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// 另一台机器上的模板的第二行（PROTOCOL 9.5）：那台机器上的文件夹、参数、另外设的模型这些；withAccount（那台机器上的 cca 是旧版、
    /// 模板带着账号时）前面还有账号（这台 Mac 上的名字）
    static func remotePeerTemplateDetail(_ t: RemotePeerTemplate, withAccount: Bool = true) -> String {
        let swarm = t.swarm.map { s in
            templateSwarm(names: s.accounts.map { a in [a.tool.map(product), nonEmpty(a.name)].compactMap { $0 }.joined(separator: " ") }, max: s.max)
        }
        return [withAccount ? nonEmpty(t.account) ?? t.hostAccount : nil, nonEmpty(t.dir), nonEmpty(t.args),
                nonEmpty(templateKnobs(model: t.model, effort: t.effort, fast: t.fast)), swarm].compactMap { $0 }.joined(separator: " · ")
    }

    /// 模板的「协作」（和 cca 的 `swarm_text`、iOS 的 `Texts.templateSwarm` 一样的说法）：「协作：队员用 Claude 工作、ChatGPT frank（最多 4 个）」；
    /// 圈的账号都不在了是「协作：圈的账号都不在了（最多 4 个）」
    static func templateSwarm(names: [String], max: Int) -> String {
        let who = names.isEmpty ? "圈的账号都不在了" : "队员用 " + names.joined(separator: "、")
        return "协作：\(who)（最多 \(max) 个）"
    }

    /// 模板另外设的模型、思考强度、快速模式（和 cca 的 `knobs_text`、iOS 的 `Texts.templateKnobs` 一样的说法）：
    /// 「模型 opus · 思考强度 high · 快速模式 开」；都没设是空的
    static func templateKnobs(model: String?, effort: String?, fast: Bool?) -> String {
        [model.map { "模型 \($0)" }, effort.map { "思考强度 \($0)" }, fast.map { "快速模式 \($0 ? "开" : "关")" }]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// 在别的机器上起会话时能挑的一个账号：这台 Mac 上的名字，和那台机器上叫的不一样时括号里说一声
    static func remotePeerAccount(_ a: RemotePeerAccount) -> String {
        let name = nonEmpty(a.name) ?? nonEmpty(a.hostName) ?? a.id
        guard let host = nonEmpty(a.hostName), host != name else { return name }
        return "\(name)（那台机器上叫「\(host)」）"
    }

    /// 模型的名字：说账号、额度、套餐时用（Claude、ChatGPT、Gemini，和 cca 的 `tools[].label` 一样）；说终端里的程序用 cliProduct
    static func product(_ tool: ToolID) -> String {
        switch tool {
        case .claude: return "Claude"
        case .codex: return "ChatGPT"
        case .agy: return "Gemini"
        default: return tool.rawValue
        }
    }

    static func login(_ s: LoginState, loginEmail: String?) -> String {
        switch s {
        case .loggedIn: return "已登录"
        case .loggedOut: return "未登录"
        case .emailMismatch:
            if let e = nonEmpty(loginEmail) { return "登录的是 \(e)" }
            return "登录的不是这个账号"
        case .api: return "第三方 API"
        default: return "登录状态未知"
        }
    }

    static func canWhy(_ w: CanWhy, appLabel: String, tool: ToolID) -> String {
        switch w {
        case .apiAccount: return "第三方 API 账号没有桌面 App、网页版和订阅用量"
        case .appMissing: return "未安装 \(appLabel)"
        case .noChrome: return "还没有能用的浏览器：装上 Google Chrome，或者在终端里运行 cca browser setup"
        case .notLoggedIn: return "未登录，无法查询用量"
        case .toolMissing: return "未安装 \(cliCommand(tool)) 命令"
        // 4.0.21 及以前的 cca 拿它说 Antigravity App 打不开（那时 cca 还不能按账号打开它）：现在的 cca 能，说更新 cca
        case .unsupported: return tool == .agy ? "这台电脑上的 cca 版本太旧，还没有这个功能：更新 cca 后再试" : "这种账号没有这个功能"
        case .teamAdmin: return "只在 Team 的管理员设备上检测"
        default: return "暂不可用"
        }
    }

    /// 模型检测：Team 给的账号、这台电脑是那个 Team 的成员（`can_why.fingerprint` 是 team_admin）时「模型检测」一节说的（team 是 Team 的名字，
    /// 不知道是 nil；iOS、Android 的 Texts.fingerprintAdmin 一字不差）
    static func fingerprintAdmin(team: String?) -> String {
        "这个账号是\(team.map { "「\($0)」" } ?? " Team ")给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。"
    }

    static func usageError(_ c: UsageErrorCode) -> String {
        switch c {
        case .login: return "未登录"
        case .mismatch: return "登录的不是这个账号"
        case .route: return "没有可用的出口"
        case .port: return "端口无法连接"
        case .region: return "出口位于不支持的地区"
        case .trace: return "无法检测出口"
        case .unsupported: return "当前版本不支持查询用量"
        case .timeout: return "查询超时"
        case .nolimits: return "未获取到用量数据"
        case .auth: return "登录已失效"
        case .noclient: return "没有安装对应的命令"
        default: return "查询失败"
        }
    }

    /// 用量是什么时候、在哪查的（账号页「用量」标题右边）：这台电脑刚查到的「3 分钟前查询」，缓存的「缓存，40 分钟前更新」；Team 里别的设备查到、
    /// 同步过来的「3 分钟前在 mini 上查询」。过时了的前面加一句「数据已经过时」
    static func usageFreshness(_ u: UsageEntry, now: Double) -> String {
        let ago = u.fetchedEpoch.map { agoPhrase(now - $0) }
        if let by = u.by { return (u.stale ? "数据已经过时，" : "") + "\(ago ?? "")在 \(by) 上查询" }
        if u.isFresh(now: now) { return (ago ?? "刚刚") + "查询" }
        return (u.stale ? "数据已经过时" : "缓存") + (ago.map { "，\($0)更新" } ?? "")
    }

    /// 这台电脑查不了（没登录、没装命令）的 Team 账号，还没有用量时：接在原因（canWhy）后面
    static let usageWillSync = "；Team 里别的设备查询后会显示在这里。"
    /// 「刷新用量」指着时的说明：这台电脑查不了，从 Team 拿别的设备查到的
    static let usageFromTeamHelp = "从 Team 获取别的设备最近查到的用量"
    /// 从 Team 拿了一次，别的设备也还没查到过
    static let usageNotInTeam = "Team 里别的设备还没有查到过这个账号的用量"

    static func healthResult(_ r: HealthResult, region: String?) -> String {
        switch r {
        case .ok: return "出口正常"
        case .lowPurity: return "纯净度偏低"
        case .restricted: return nonEmpty(region).map { "出口位于不支持的地区（\($0)）" } ?? "出口位于不支持的地区"
        case .noExit: return "无法获取出口 IP"
        case .noScore: return "检测网站未给出评分"
        case .portClosed: return "端口无法连接"
        case .apiOk: return "接口连接正常"
        case .apiUnreachable: return "接口无法连接"
        default: return "检测结果未知"
        }
    }

    /// 账号页「网络出口」里：出口检测为什么没成（cca 的 `why`，有多说的一句时接在后面）；别的结果是 nil
    static func healthWhy(_ h: Health) -> String? {
        nonEmpty(h.why).map { "原因：\($0)。" + (nonEmpty(h.note).map { "\($0)。" } ?? "") }
    }

    static func leak(_ s: LeakState?, what: String) -> String {
        switch s {
        case .some(.ok): return "\(what) 正常"
        case .some(.leak): return "\(what) 有泄露风险"
        case .some(.note): return "\(what) 有提示"
        case .some(.failed): return "\(what) 检测失败"
        case .none: return "\(what) 未检测"
        default: return "\(what) 未知"
        }
    }

    /// 本机 UDP 走节点那一行（节点分流页，PROTOCOL 7.1）：照 cca 给的状态说。
    static func localUDP(_ u: LocalUDP) -> String {
        let node = nonEmpty(u.node) ?? "—"
        switch u.state {
        case .off: return "本机 UDP：直连（浏览器的 WebRTC、QUIC 等不经节点）"
        case .ok:
            if let other = nonEmpty(u.otherVPN) { return "本机 UDP：交给了另一个 VPN（\(other)），它关闭后自动经 \(node) 出去" }
            if u.running { return "本机 UDP：经 \(node) 出去（TCP 仍然直连）" }
            return u.paused ? "本机 UDP：在家时由路由器处理，暂时停用（在外时自动经 \(node) 出去）" : "本机 UDP：已设为经 \(node)，但系统服务没有运行"
        case .stale: return "本机 UDP：经 \(node)，已安装的配置过旧，需要重新安装"
        case .missing: return "本机 UDP：已设为经 \(node)，但系统服务不见了，需要重新安装"
        case .undefined: return "本机 UDP：内置代理中已没有 \(node) 转发 UDP 的定义"
        default: return "本机 UDP：无法识别状态（可在终端运行 cca local udp 查看）"
        }
    }

    static func slotState(_ s: SlotState) -> String {
        switch s {
        case .ok: return "正常"
        case .drift: return "选错节点"
        case .closed: return "无法连接"
        case .unknown: return "未知"
        case .empty: return "空闲"
        default: return s.rawValue.isEmpty ? "未知" : s.rawValue
        }
    }

    static func route(_ r: Route?) -> String {
        switch r {
        case .some(.router): return "路由器"
        case .some(.local): return "本机 Clash"
        case .some(.direct): return "直连"
        case .some(.none): return "无"
        default: return "未知"
        }
    }

    /// 出口检测是经哪边测的：“经路由器” / “经本机 Clash” / “直连”；不知道时为 nil。
    static func via(_ r: Route?) -> String? {
        switch r {
        case .some(.router): return "经路由器"
        case .some(.local): return "经本机 Clash"
        case .some(.direct): return "直连"
        default: return nil
        }
    }

    static func routePref(_ r: RoutePref?) -> String {
        switch r {
        case .some(.auto): return "自动（能连接路由器时走路由器，否则走本机 Clash）"
        case .some(.router): return "只走路由器"
        case .some(.local): return "只走本机 Clash"
        default: return "未知"
        }
    }

    static func step(_ s: StepCode, appLabel: String) -> String {
        switch s {
        case .sync: return "同步路由器…"
        case .preflight: return "检测出口…"
        case .prepare: return "准备账号目录…"
        case .open: return "打开 \(appLabel)…"
        default: return "处理中…"
        }
    }

    /// 一个账号正在做的事（按钮旁边、工位上的进度）：有 step 事件时按它说，否则按是什么操作。
    static func activity(_ act: Activity, appLabel: String) -> String {
        // 「打开」那一步照是什么操作说：网页版、账单页、用量页打开的不是 App
        if let s = act.step, s != .open || act.kind == .app { return step(s, appLabel: appLabel) }
        switch act.kind {
        case .app: return "打开 \(appLabel)…"
        case .web: return "打开网页版…"
        case .billing: return "打开账单页…"
        case .limitResets: return "打开用量页…"
        case .check: return "检测出口…"
        case .sync: return "同步路由器…"
        case .rename: return "改别名…"
        case .reset: return "重置额度…"
        case .mail: return "打开登录邮件…"
        case .ios: return "连接 iOS 设备…"
        case .iosPrepare: return "准备 iOS 设备，可能要几分钟…"
        case .iosImport: return "和 Team 同步设置…"
        case .iosLogin(.working): return "在 iOS 设备上登录…"
        case .iosLogin(.waiting): return "登录停下来等你"
        case .iosLogin(.stopping): return "正在停止登录…"
        }
    }

    // MARK: 在 iOS 设备上登录（自己的窗口）

    /// 菜单栏面板里的那一行：谁在登录、走到哪了
    static func phoneLoginLine(_ name: String, _ phase: FlowModel.Phase, stopping: Bool) -> String {
        switch phase {
        case .working: return stopping ? "正在停止 \(name) 的登录…" : "\(name) 正在 iOS 设备上登录…"
        case .asking: return "\(name) 的登录停下来等你"
        case .warned: return "\(name) 登录完成，有要留意的"
        case .failed: return "\(name) 没有登录成"
        }
    }

    /// 要人过来的通知（停下来问、没登录成、做完了要提醒）；cca 还在操作的不用叫人，是 nil
    static func phoneLoginNotice(_ account: AccountRef, name: String, _ phase: FlowModel.Phase) -> PhoneLoginNotice? {
        let who = name + " · " + product(account.tool)
        switch phase {
        case .working: return nil
        case .asking(let e): return PhoneLoginNotice(account: account, title: "登录停下来等你", subtitle: who, body: nonEmpty(e.title) ?? e.message)
        case .warned(_, let warnings): return PhoneLoginNotice(account: account, title: "登录完成，有要留意的", subtitle: who, body: warnings.joined(separator: "\n"))
        case .failed(let f): return PhoneLoginNotice(account: account, title: "没有登录成", subtitle: who, body: f.message)
        }
    }

    /// 登录好了的通知
    static func phoneLoginDone(_ account: AccountRef, name: String, _ message: String) -> PhoneLoginNotice {
        PhoneLoginNotice(account: account, title: "登录完成", subtitle: name + " · " + product(account.tool), body: message)
    }

    /// 窗口左边没有手机的画面时写在那里的话。on：设置里开着实时画面；had：这一次看到过
    static func phonePictureIdle(why: String?, on: Bool, had: Bool, running: Bool) -> String {
        if !running { return had ? "登录已经结束，手机的画面关了" : "登录已经结束" }
        if let why = nonEmpty(why) { return "这次没有手机的实时画面：\(why)。登录照常进行。" }
        if !on { return "设置里没有开手机的实时画面，轮到你操作时才显示" }
        return had ? "画面已经关了，cca 在给手机锁屏" : "正在等手机的画面…"
    }

    /// 已经有一个在 iOS 设备上登录着，别的账号开不了：为什么、等到什么时候
    static func phoneLoginBusy(_ running: String, stopping: Bool, next: String) -> String {
        (stopping ? "正在停止 \(running) 的登录" : "\(running) 正在 iOS 设备上登录") + "，完成后再登录 \(next)"
    }

    // MARK: 模型检测（PROTOCOL 3.6）

    /// 结论的说法（和终端里 `cca fingerprint` 的表格一样）；不认识的结论码先换成 failed（FingerprintModel.shownVerdict）
    static func fingerprintVerdict(_ v: FingerprintVerdict) -> String {
        switch v {
        case .ok: return "正常"
        case .downgraded, .otherVendor: return "疑似降智"   // other_vendor：3.9.19 及以前的 cca 记下的「像别家的模型」，现在也算疑似降智
        case .mismatch: return "和要的不一样"
        case .unavailable: return "账号用不了这个模型"
        case .limit: return "额度用完了"
        case .login: return "没登录"
        case .unscorable, .notModel: return "判断不了"
        default: return "没检测成"
        }
    }

    /// 结论的小标签：比出来的带着回答像要的模型的比例（「正常 92%」「疑似降智 22%」，同终端里表格的 verdict_label；只供参考的也带）；没有比例的
    /// （旧的结论、参考数据的校准对不上的）只有结论
    static func fingerprintLabel(_ m: FingerprintModel) -> String {
        let v = fingerprintVerdict(m.shownVerdict)
        guard m.shownVerdict.compared, let p = m.sharePercent else { return v }
        return "\(v) \(p)%"
    }

    /// 一个系列那一行后面的说明（同终端里的表格：report.rs 的 model_line）：正常的说回答最像参考库里的哪个模型；不正常的说阈值、除了要的模型
    /// 最像什么（「阈值 60%，另有 78% 像 Claude Sonnet 5.5」）；只供参考的注明；没比出来的是 cca 的说明
    static func fingerprintDetail(_ m: FingerprintModel) -> String {
        var parts: [String] = []
        let v = m.shownVerdict
        if v.compared {
            if v != .ok, m.share != nil, let t = m.threshold { parts.append("阈值 \(t)%") }
            if let like = m.top.flatMap({ nonEmpty($0.name) }) ?? m.like {
                if v != .ok, let p = m.confidence { parts.append("另有 \(Int((p * 100).rounded()))% 像 \(like)") } else { parts.append("像 \(like)") }
            }
            if m.tentative { parts.append("仅供参考") }
        }
        if let n = m.note { parts.append(n) }
        return parts.joined(separator: "，")
    }

    /// 检测完的提示：各系列的结论（「模型检测：Fable 正常 92% · Opus 疑似降智 22%」）
    static func fingerprintToast(_ r: FingerprintResult) -> String {
        let s = r.models.map { "\($0.label) \(fingerprintLabel($0))" }.joined(separator: " · ")
        return s.isEmpty ? "模型检测完成" : "模型检测：" + s
    }

    /// 结论下面说百分比是什么、阈值多少（有比例时才有；同终端里表格最后一行）
    static func fingerprintScale(_ r: FingerprintResult) -> String? {
        guard let t = r.models.first(where: { $0.share != nil && $0.threshold != nil })?.threshold else { return nil }
        return "百分比是回答像要的模型的比例，不到 \(t)% 算疑似降智（在设置里改）"
    }

    /// 总览里一个系列的那一句（卡片上用量下面、紧凑的一行里状态下面；终端里 `cca list` 的那一格也是这个说法：report.rs 的 glance）：
    /// 「Fable 正常 92%」
    static func fingerprintGlance(_ m: FingerprintModel) -> String { "\(m.label) \(fingerprintLabel(m))" }

    /// 总览里一个账号的那几句连起来（Employee.checked 的几个系列；整张卡片的悬停提示、读屏念的）：
    /// 「模型检测：Fable 正常 92% · Opus 疑似降智 22%」；一个都没有是 nil
    static func fingerprintGlance(_ ms: [FingerprintModel]) -> String? {
        ms.isEmpty ? nil : "模型检测：" + ms.map { fingerprintGlance($0) }.joined(separator: " · ")
    }

    /// 鼠标指着总览里那几句时的说明：一个系列一行，带着账号页那一行后面的说明（「Opus 疑似降智 22%，阈值 60%，另有 78% 像 Claude Sonnet 5.5」），
    /// 最后一行是什么时候在哪台设备上检测的（总览里不写时间，旧的结论在这里看得出来）
    static func fingerprintGlanceHelp(_ r: FingerprintResult, models: [FingerprintModel], now: Double) -> String {
        var lines = models.map { m -> String in
            let detail = fingerprintDetail(m)
            return fingerprintGlance(m) + (detail.isEmpty ? "" : "，" + detail)
        }
        if let when = nonEmpty(fingerprintWhen(r, now: now)) { lines.append(when) }
        return lines.joined(separator: "\n")
    }

    /// 什么时候在哪台设备上检测的（自动检测的注明）：「3 分钟前在 mini 上检测」；cca 没给时间时是空的
    static func fingerprintWhen(_ r: FingerprintResult, now: Double) -> String {
        guard let at = r.checkedEpoch else { return "" }
        return agoPhrase(now - at) + (r.by.map { "在 \($0) 上" } ?? "") + (r.auto ? "自动检测" : "检测")
    }

    /// 「模型检测」一节最下面那一行：什么时候在哪台设备上检测的（自动检测的注明），主动检测要等到几点（「3 分钟前在 mini 上检测，13:00 以后可以再检测」）
    static func fingerprintFooter(_ r: FingerprintResult, now: Double, calendar: Calendar = .current) -> String {
        var s = fingerprintWhen(r, now: now)
        guard !s.isEmpty else { return "" }
        if let next = r.nextEpoch, next > now { s += "，" + backTime(epoch: next, now: now, calendar: calendar) + " 以后可以再检测" }
        return s
    }

    /// 检测什么（还没检测过时那一句，「检测模型」的提示）。auto：官方账号每天自动检测两次（第三方 API 账号按用量付费，不自动检测）；
    /// threshold：这种工具现在的阈值（旧版 cca 没有：不说数）
    static func fingerprintAbout(_ tool: ToolID, auto: Bool = true, threshold: Int? = nil) -> String {
        let series: String
        switch tool {
        case .codex: series = "Astra、Sol"
        case .agy: series = "Carbon、Neon"
        default: series = "Fable、Opus"
        }
        return "看看 \(series) 是否疑似降智（回答像要的模型的比例不到\(threshold.map { " \($0)% " } ?? "阈值")算）。"
            + (auto ? "每天自动查两次，也可以手动查；" : "") + "一次要几分钟，会用掉一点额度。"
    }

    /// 正在检测的那一行：检测了多久
    static func fingerprintRunning(since: Date, now: Date) -> String {
        let secs = now.timeIntervalSince(since)
        return secs < 60 ? "正在检测…" : "正在检测（已 \(Int(secs / 60)) 分钟）…"
    }

    /// 正在检测这个账号（`fingerprint_busy`：这台 Mac 上终端里的、自动检测的、App 里点的，或者登录了这个账号的别的设备）；这台 Mac 上
    /// 排着队的（一次只检测一个账号）说在排队
    static func fingerprintBusy(_ b: FingerprintBusy, now: Date) -> String {
        if b.queued, let w = b.waitBy { return "排队等待检测：\(w) 正在检测（同一个 Team 里一次只有一台设备检测）…" }
        if b.queued { return "排队等待检测（一次只检测一个账号）…" }
        let run = fingerprintRunning(since: b.since.map { Date(timeIntervalSince1970: $0) } ?? now, now: now)
        return b.here || b.by.isEmpty ? run : "\(b.by) " + run
    }

    /// 「检测模型」按不了的原因（按钮的提示）：正在检测、2 小时内检测过（cca 给的 next_epoch）；能检测是 nil
    static func fingerprintWait(_ r: FingerprintResult?, busy: FingerprintBusy?, now: Double, calendar: Calendar = .current) -> String? {
        if let b = busy {
            if b.queued { return "这个账号在排队等着检测" }
            return b.here || b.by.isEmpty ? "这个账号正在检测" : "\(b.by) 正在检测这个账号"
        }
        if let next = r?.nextEpoch, next > now { return backTime(epoch: next, now: now, calendar: calendar) + " 以后可以再检测" }
        return nil
    }

    // MARK: 模型检测的阈值（config.fingerprint_threshold，设置里的「模型检测」）

    /// 一种工具那一栏的名字（模型的名字：Claude、ChatGPT、Gemini）
    static func fingerprintThresholdLabel(_ t: ToolID) -> String { "\(product(t)) 的阈值" }

    /// 选项：默认的注明
    static func fingerprintThresholdChoice(_ p: Int, default d: Int) -> String { p == d ? "\(p)%（默认）" : "\(p)%" }

    /// 会话限制的一组管的是哪种账号（「Claude」「ChatGPT、Gemini」）；三种账号一起用一份的（4.1.18 及以前的 cca）是 nil
    static func sessionLimitWho(_ w: SessionLimitsSetting.Who) -> String? {
        switch w {
        case .claude: return product(.claude)
        case .others: return "\(product(.codex))、\(product(.agy))"
        case .all: return nil
        }
    }

    /// 设置里「会话限制」那几节的标题
    static func sessionLimitsTitle(_ w: SessionLimitsSetting.Who) -> String { sessionLimitWho(w).map { "\($0) 的会话限制" } ?? "会话限制" }

    /// 设置里「会话限制」各项的名字（PROTOCOL 2.2 的 `config.session_limits`）：后面接选项（几个、几秒、不限）
    static func sessionLimitLabel(_ k: SessionLimitsSetting.Key, window: Int?) -> String {
        let w = window.map { " \($0) 秒" } ?? "一段时间"
        switch k.what {
        case .max: return "单账号同时运行的会话"
        case .gap: return "同一账号两次启动至少隔"
        case .acct: return "单账号\(w)内启动的会话"
        case .burst, .global: return "所有官方账号\(w)内启动的会话"
        }
    }

    /// 会话限制的一个选项：0 是不限（隔几秒的是不用隔），默认的那一项后面写「（默认）」
    static func sessionLimitChoice(_ k: SessionLimitsSetting.Key, _ n: Int, default d: Int) -> String {
        let s: String
        switch (k.what, n) {
        case (.gap, 0): s = "不用隔"
        case (_, 0): s = "不限"
        case (.gap, _): s = "\(n) 秒"
        default: s = "最多 \(n) 个"
        }
        return n == d ? s + "（默认）" : s
    }

    /// 设置里「会话限制」最下面的说明。split：Claude 的和 ChatGPT、Gemini 的分开设（4.1.18 及以前的 cca 是一份）
    static func sessionLimitsCaption(split: Bool) -> String {
        "Claude、ChatGPT、Gemini 的官方账号启动 Claude Code、Codex、Antigravity 的会话时照这几项限制（远程启动的、多账号协作的队员也算），第三方 API 账号不限。"
            + (split ? "Claude 的默认更严，和 ChatGPT、Gemini 的各算各的；只算这台 Mac 上的会话。" : "")
            + "同时运行的会话满了就不让再开，启动得太勤时自动等几秒，要等得久就提示稍后再试。改了以后启动的会话照新的算，已经开着的不受影响。"
    }

    static let fingerprintThresholdCaption = "模型检测时，回答像要的模型的比例不到阈值算疑似降智（最像的是同一家更高的系列时说和要的不一样）。每种模型一个，默认 60%；改了以后已有的结果也照新的阈值说，不用重新检测。"

    // MARK: 代理中转（`config.relay`，分流页的「代理中转」；手机上的说法和这里一样）

    static let relayTitle = "代理中转"
    static let relayCaption = "从这里直接连不上的节点，先连到中转，再从中转连到节点。网站看到的出口还是账号自己的节点；换中转马上生效，开着的会话不会断。"
    static let relayDirect = "网络直连"

    /// 选单里的名字
    static func relayName(_ name: String) -> String { name == RelayTeam.direct ? relayDirect : name }

    /// 选单里的一项：走 Cloudflare 的、不经中转的各注一句
    static func relayChoice(_ r: RelayTeam.Node) -> String { "经 \(r.name)" + (r.cf ? "（Cloudflare）" : "") }
    static let relayDirectChoice = "网络直连（不经中转）"

    /// 一个 Team 那一行：它的哪些节点（这台设备的账号在用的）要经中转
    static func relayLabel(_ t: RelayTeam) -> String {
        t.nodes.isEmpty ? "「\(t.name)」的节点怎么连" : "「\(t.name)」的 " + relayNodes(t.nodes.map(\.name), "怎么连")
    }

    /// 说几个节点，后面接着 rest：三个以内都写名字，多的写前两个和一共几个
    private static func relayNodes(_ names: [String], _ rest: String) -> String {
        names.count <= 3 ? names.joined(separator: "、") + " " + rest : "\(names.prefix(2).joined(separator: "、")) 等 \(names.count) 个节点\(rest)"
    }

    /// 几个 Team 都要经中转连的节点（一个节点只能经一个 Team 的：总有 Team 没轮到，`shared` 里都有），后面接着选优先用哪个 Team 的
    static func relayPreferLabel(_ teams: [RelayTeam]) -> String {
        var names: [String] = []
        for s in teams.flatMap(\.shared) where !names.contains(s.name) { names.append(s.name) }
        return (names.isEmpty ? "有的节点" : "") + relayNodes(names, "在几个 Team 里都要经中转连，优先用")
    }

    static let relayPreferTitle = "优先用哪个 Team 的中转"
    static func relayPreferChoice(_ t: RelayTeam) -> String { "「\(t.name)」的中转" }
    /// 选单上哪个都没选中时：还没选过（现在照默认的先后用的是哪个 Team 的），或者现在用的是共用路由器的别的设备的 Team 的
    static func relayPreferNone(_ teams: [RelayTeam]) -> String {
        guard teams.contains(where: \.preferOpen) else { return "别的设备的 Team 的中转" }
        return "还没选" + (teams.first { $0.prefer == true }.map { "（现在用「\($0.name)」的）" } ?? "")
    }

    /// 它的哪几个节点现在经别的 Team 的中转连（teams：同一边的各个 Team，找名字用）
    static func relayAway(_ t: RelayTeam, _ teams: [RelayTeam]) -> String {
        let own = teams.filter { o in t.shared.contains { $0.team == o.team } }.map { "「\($0.name)」" }.joined()
        let far = t.shared.contains { $0.team == nil } ? "别的设备的 Team " : ""
        let by = own.isEmpty || far.isEmpty ? own + far : own + "和" + far
        return "「\(t.name)」的 " + relayNodes(t.shared.map(\.name), "现在经\(by.isEmpty ? "别的 Team " : by)的中转连")
    }

    static func relayDelay(_ d: RelayDelay) -> String {
        switch d {
        case .ms(let n): return "\(n) 毫秒"
        case .unreachable: return "连不上"
        }
    }

    /// 「测延迟」的结果，两行：各个中转和网络直连各要多久；账号的节点经现在的中转要多久。没测过是空的
    static func relayDelays(_ t: RelayTeam) -> [String] {
        var out: [String] = []
        var hops = t.relays.compactMap { r in r.delay.map { "\(r.name) \(relayDelay($0))" } }
        if let d = t.directDelay { hops.append("\(relayDirect) \(relayDelay(d))") }
        if !hops.isEmpty { out.append("中转的延迟：" + hops.joined(separator: "，")) }
        let land = t.nodes.compactMap { n in n.delay.map { "\(n.name) \(relayDelay($0))" } }
        let by = t.now ?? t.use
        if !land.isEmpty { out.append("节点的延迟（\(by == RelayTeam.direct ? "直连" : "经 \(by)")）：" + land.joined(separator: "，")) }
        return out
    }

    /// 一个走 Cloudflare 的中转连哪些优选 IP、什么时候定的
    static func relayIPs(_ r: RelayTeam.Node, now: Double) -> String {
        if r.ips.isEmpty { return "\(r.name) 没有优选 IP，连的是它自己的域名" }
        let when = r.ipsEpoch.map { agoPhrase(now - $0) } ?? ""
        return "\(r.name) 的优选 IP：\(r.ips.count) 个，\(when)\(r.ipsTested ? "测的" : "自己填的")"
    }

    static let relaySpeedHelp = "从几百个 Cloudflare 地址里挑最快的几个，约半分钟，最多 90 MB 流量"
    static let relaySpeeding = "正在测速，约半分钟…"
    static let relayIPsPrompt = "IP 地址，几个用空格或逗号隔开，先用前面的"

    /// 记下了、还没有生效（没同意重载路由器上的 Clash）
    static let relayLater = "已记下，路由器下次同步以后生效"
    /// 路由器上的那一份改过、还没写进去（`pending`）：手机上说「在电脑上同步路由器以后生效」
    static let relayPending = "有修改还没写到路由器上，同步路由器以后生效"
    static let relayPendingHelp = "同步时要重载路由器上的 Clash（约 20 秒，局域网的新连接会中断），会先问"

    /// 「恢复默认别名」（账号的 `team_aliases` 不是空的才有）：几个 Team 都给了别名时带省略号（cca 还要问用哪个）
    static func aliasResetTitle(_ a: Account) -> String {
        a.teamAliases.count > 1 ? "恢复默认别名…" : "恢复默认别名"
    }

    /// 「恢复默认别名」的提示：照 cca 给的 `team_aliases` 说改回哪个 Team 给的什么别名
    static func aliasResetHelp(_ a: Account) -> String {
        let ts = a.teamAliases
        if ts.count == 1 { return "改回「\(ts[0].name)」给的别名「\(ts[0].alias)」，以后跟着这个 Team 改（登录、资料和端口都不变）" }
        return "改回 Team 给的别名：这个账号在" + ts.map { "「\($0.name)」" }.joined(separator: "、")
            + "里都有别名，先选用哪个，以后跟着那个 Team 改（登录、资料和端口都不变）"
    }

    /// 页顶「另一份 cca App」提示条（AppCopies）。coreThere：内置代理的内核这时由那一份运行着（CoreHost 的 elsewhere）
    static func otherCopyTitle(_ c: OtherCopy) -> String { c.running ? "另外还开着一份 cca App" : "这台 Mac 上还有一份 cca App" }
    static func otherCopyMessage(_ c: OtherCopy, coreThere: Bool) -> String {
        // 从下载的 zip 里解开直接打开的，macOS 放在一个临时的地方运行：那个路径说了也没用
        let place = c.path.contains("/AppTranslocation/") ? "是直接从下载的地方打开的" : "在 " + (c.path as NSString).abbreviatingWithTildeInPath
        guard c.running else { return "它\(place)。cca 只更新现在这一份，那一份可以删掉。" }
        return "它\(place)。cca 只更新现在这一份，开着这一份就够了。"
            + (coreThere ? "内置代理现在由那一份运行：它退出后这一份马上接着运行，连接会断一两秒。" : "")
    }
    static let otherCopyStays = "那一份没有退出：看看它的窗口里有没有要处理的对话框，再从它的菜单栏图标里退出"
    static let otherCopyNotTrashed = "没能移到废纸篓：已经在访达里选中它，请自己删除"

    /// 页顶「Team 不再分配的账号」提示条（账号的 `team_dropped`，cca 3.9.6 起）的标题：都是一个 Team 的写它的名字
    static func droppedTitle(_ list: [Account]) -> String {
        let names = Set(list.map { $0.teamDropped?.name ?? "" })
        let who = names.count == 1 ? nonEmpty(names.first ?? "").map { "「\($0)」" } ?? "Team " : "Team "
        if list.count == 1, let a = list.first { return "\(who)不再分配 \(product(a.tool)) 账号 \(a.displayName)" }
        return "\(who)不再分配 \(list.count) 个账号"
    }

    /// 提示条的说明：几个账号时先列出来，再说删除、保留各会怎样（删除和 cca rm 一样）
    static func droppedMessage(_ list: [Account]) -> String {
        let many = list.count > 1
        let them = many ? "它们" : "它"
        let who = many ? list.map { "\(product($0.tool)) 账号 \($0.displayName)" }.joined(separator: "、") + "：" + them : them
        return who + "原本就在这台 Mac 上，所以还留在账号列表中。删除会退出登录，删掉\(them)的登录凭证和浏览器资料（共享的会话和记忆不受影响）；"
            + "保留则作为这台 Mac 自己的账号继续使用，以后不再询问。"
    }

    /// 提示条里「逐个选」的菜单项：哪个工具的哪个账号
    static func droppedItem(_ a: Account) -> String { "\(product(a.tool)) 账号 \(a.displayName)" }

    /// 「时区跟出口」（账号的 `can.exit_tz`）：右键菜单、账号页「网络出口」一节的开关和说明
    static let exitTzTitle = "时区跟出口"
    static let exitTzHelp = "开着时这个账号的浏览器和 App 用出口所在地的时区，网页里的时间和出口 IP 对得上；终端里的会话不变。改了以后，开着的要退出后再打开才换。"

    // MARK: 账号专属的浏览器（账号的 `browser`、`can.browser`，PROTOCOL 2.2、4.4b）

    static let browserTitle = "浏览器"
    static let browserSidebarNote = "机型、系统和云端同步"
    static let browserBackingUp = "正在备份…"
    static let browserRestoring = "正在恢复…"
    static let browserPushing = "正在存到云端…"
    static let browserPulling = "正在从云端恢复…"
    static let browserSyncing = "正在和云端同步…"
    static let browserSwitching = "正在换配置…"
    static let browserSavingAll = "正在备份并同步…"
    static let browserSyncingAll = "正在同步…"

    /// 还没准备好时那一行的标题：下一步是什么（下面那句为什么、怎么办是 cca 写的 `browser.setup.why`，原样显示）。
    /// 激活、续上（`service`、`renew`）是 4.1.0 的几个测试版单独的一步，现在下载时顺带做了
    static func browserStep(_ s: BrowserSetup) -> String {
        switch s.action {
        case .renew?: return "续上浏览器服务"
        case .upgrade?: return "独立浏览器的名额满了"
        case .roster?: return "和授权网关对一遍名单"
        case .sync?: return "同步 Team 的配置"
        case .ask?: return "请 Team 的管理员启用"
        default: break
        }
        switch s.step {
        case .service: return "激活浏览器服务"
        case .kernel: return "安装专属的浏览器"
        case .slot: return "给这个账号启用"
        default: return "准备专属的浏览器"
        }
    }

    /// 这一步的按钮。按了都是安装引导（`browser setup`），后面几步它接着做；认不出的写「继续…」
    static func browserStepAction(_ a: BrowserAction) -> String {
        switch a {
        case .activate: return "激活…"
        case .renew: return "续上…"
        case .install: return "安装"
        case .enable, .enroll: return "启用"
        case .upgrade: return "处理…"
        case .roster: return "再试一次"
        case .sync: return "同步"
        default: return "继续…"
        }
    }

    /// 用真实硬件的只写这四个字：网站看到的就是这台 Mac，不用再写它的芯片和系统（要和别的机型比的「机型和系统…」里才写，cca 给的那一行）
    static let browserHost = "真实硬件"

    /// 网站看到的是什么样的电脑：「MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.6.1」；真实硬件是 `browserHost`；机型、芯片都认不出时是 nil
    static func browserHardware(_ h: BrowserHardware?) -> String? {
        guard let h, h.model != nil || h.chip != nil else { return nil }
        if h.host { return browserHost }
        return [h.model, h.chip, h.os.map { "macOS \($0)" }].compactMap { $0 }.joined(separator: " · ")
    }

    /// 账号页那一行的标题：网站看到的电脑；没启用独立浏览器的是「Google Chrome」；旧版 cca 只给芯片。还没打开过的说什么时候定，Team 定了用真实硬件的直接写它
    static func browserComputer(_ b: BrowserProfile?) -> String {
        if b?.usesChrome == true { return "Google Chrome" }
        let c = b?.config
        if c?.state == .first, c?.theirs?.host == true { return browserHost }
        return browserHardware(c?.now) ?? b?.chip ?? "第一次打开时定下来"
    }

    /// 标题下面那句：它是什么，和 Team 给这个账号定的一样不一样
    static func browserComputerNote(_ b: BrowserProfile?) -> String {
        if b?.usesChrome == true { return "用这个账号自己的资料和出口打开" }
        let c = b?.config
        let team = c?.team.map { "「\($0)」" } ?? "Team "
        let host = c?.now?.host == true
        let seen = host ? "网站看到的就是这台 Mac" : "网站看到的电脑"
        let theirs = c?.theirs?.host == true ? "每台 Mac 用自己的真实硬件" : browserHardware(c?.theirs)
        switch c?.state {
        case .synced?:
            return "\(seen)，和\(team)定的一致"
        case .pending?:
            return "\(team)换了新的一版\(theirs.map { "（\($0)）" } ?? "")，下次打开时换上"
        case .differs?:
            return "\(seen)，和\(team)定的不一样\(theirs.map { "（\($0)）" } ?? "")"
        case .first?:
            if c?.theirs?.host == true { return "第一次打开时用这台 Mac 自己的硬件（\(team)定的）" }
            return theirs.map { "用\(team)定的：\($0)" } ?? "用\(team)定的那一份"
        default:
            return host ? "\(seen)，和它上面的 Chrome 一样" : "网站看到的电脑：定下来以后一直是这一台"
        }
    }

    /// 硬盘多大：cca 给的是 GB，整 TB 的说 TB（`512 GB`、`2 TB`），和终端里一样
    static func diskText(_ gb: Int) -> String {
        gb >= 1024 && gb % 1024 == 0 ? "\(gb / 1024) TB" : "\(gb) GB"
    }

    /// 那一行的悬停提示：几核、屏幕这些细节（用真实硬件的就是这台 Mac，不写），这份资料的编号、在哪建的、从哪导入的
    static func browserDetail(_ b: BrowserProfile?, now: Double, calendar: Calendar = .current) -> String {
        guard let b, let id = b.id else { return "还没打开过这个账号的浏览器" }
        var lines: [String] = []
        if let h = b.config?.now, !h.host {
            let spec = [h.cores.map { "\($0) 核" }, h.gpuCores.map { "\($0) 核 GPU" }, h.memoryGB.map { "内存 \($0) GB" }, h.storageGB.map { "硬盘 " + diskText($0) },
                        h.screen.map { "屏幕 \($0)" }, h.os.map { "macOS \($0)" }].compactMap { $0 }
            if !spec.isEmpty { lines.append(spec.joined(separator: "，")) }
        }
        var made = "资料编号 " + String(id.prefix(8))
        if let at = b.createdEpoch {
            made += "，" + dayText(at, now: now, calendar: calendar) + (b.device.map { "在 \($0) 上" } ?? "") + "建的"
        }
        lines.append(made)
        if let from = b.from {
            lines.append("从 " + (from.device ?? "另一台 Mac") + " 导入" + (from.madeEpoch.map { "（" + dayText($0, now: now, calendar: calendar) + "导出）" } ?? ""))
        }
        if let k = browserKernel(b.kernel) { lines.append(k) }
        return lines.joined(separator: "\n")
    }

    /// 「更多」里指定机型和系统的那一项：默认的是什么、改的是哪几台 Mac 的
    static let browserPickTitle = "机型和系统…"
    static func browserPickHelp(_ p: BrowserPick, team: String?) -> String {
        "默认用这台 Mac 的真实硬件，也能选网站看到的是哪种 Mac、哪一版 macOS。" + (p.team ? "这是\(team.map { "「\($0)」" } ?? "Team ")定的，拿到这个账号的 Mac 都会换" : "只换这台 Mac 上的")
    }

    /// 「更多」里的「自动更新内核」和它的说明
    static let browserKernelTitle = "自动更新内核"
    static func browserKernelHelp(_ k: BrowserKernel) -> String {
        let now = k.newer.map { "停在 \(k.version)，这台 Mac 上已经有 \($0)" } ?? "现在用 \(k.version)"
        return now + "。开着时新版在后台装好，下次打开这个账号的浏览器就用上；关了就停在一版上，也没有以后的安全修复"
    }

    /// 那一行的悬停提示里说用的是哪一版内核；用 Google Chrome 的没有
    static func browserKernel(_ k: BrowserKernel?) -> String? {
        guard let k, !k.version.isEmpty else { return nil }
        if k.auto { return "内核 CCA-Chromium \(k.version)，跟着自动更新" }
        return "内核停在 CCA-Chromium \(k.version)" + (k.newer.map { "（这台 Mac 上已经有 \($0)）" } ?? "")
    }

    /// 云端备份一栏（各档对照）：免费版没有
    static func browserCloudCopies(_ n: Int) -> String { n > 0 ? "每个账号 \(n) 份" : "没有" }

    /// 「上次备份：昨天 18:40，在这台 Mac 上」：这台 Mac 上的、云端的里面最近的一次；都没有是 nil（那一行不放）
    static func browserBackedUp(_ b: BrowserProfile?, now: Double, calendar: Calendar = .current) -> String? {
        let here = b?.latest?.atEpoch, cloud = b?.cloudSyncedEpoch
        guard let at = [here, cloud].compactMap({ $0 }).max() else { return nil }
        return "上次备份：" + pastTime(at, now: now, calendar: calendar) + (at == cloud ? "，在云端" : "，在这台 Mac 上")
    }

    /// 自动同步（`browser.sync`）的开关和它的说明
    static let browserSyncTitle = "自动同步到云端"
    static let browserSyncHelp = "退出浏览器后自动存到云端，打开前换上别的设备存的新一份；还没登录过的账号，一开始就用云端的。两台设备同时用过时，以建 Team 的设备为准。"

    /// 「更多」里的「备份」只存在这台 Mac 上，和云端来回的是「立即同步」（cca 4.1.2 起，每台设备都有）；「存到云端」（建 Team 的设备）是在云端单独留一份
    static let browserBackupTitle = "在这台 Mac 上备份"
    static let browserBackupHelp = "只存在这台 Mac 上：云端和别的设备上没有这一份"
    static let browserSyncOneTitle = "立即同步"
    static let browserSyncOneHelp = "先换上别的设备存到云端的新一份，再把这台 Mac 上的存上去。浏览器开着时只存、不换"
    static let browserPushHelp = "在云端单独留一份，不和自动同步存的合成一份。份数满了先删最旧的"

    /// 「上次备份」下面那句：自动同步现在怎么样（为什么没存是 cca 写好的，原样显示）；没有自动同步的（没有 `sync`）是 nil
    static func browserSyncNote(_ b: BrowserProfile?) -> String? {
        guard let s = b?.sync else { return nil }
        guard s.auto else { return "自动同步关着" }
        if let why = s.note?.why { return "上次没存：" + why }
        return s.pending ? "退出浏览器后自动存到云端" : "自动同步开着"
    }

    /// 「共享与同步」页「浏览器」一行里的小字：Team 换了新的一版、还没换上的先说一句（那一行写的还是网站现在看到的那一台）；上次备份；
    /// 自动同步有话要说的接在后面（开着、关着看旁边的开关）
    static func browsersNote(_ b: BrowserProfile?, now: Double, calendar: Calendar = .current) -> String {
        let change = b?.config?.state == BrowserConfigState.pending ? browserComputerNote(b) : nil
        let last = browserBackedUp(b, now: now, calendar: calendar)
        var parts = [change]
        if let b, b.used || last != nil {
            parts += [last ?? "还没备份过", b.sync.flatMap { $0.auto && ($0.pending || $0.note != nil) ? browserSyncNote(b) : nil }]
        } else {
            parts.append("还没用过")
        }
        return parts.compactMap { $0 }.joined(separator: "。")
    }

    /// 「共享与同步」页的「浏览器」：标题下面的一句、「自动同步」那张卡片的说明（有几个单独关着的、一个能存到云端的都没有的另说）
    static func browsersSummary(_ accounts: Int) -> String {
        accounts == 0 ? "还没有能用专属浏览器的账号：登录 Claude、ChatGPT、Gemini 账号后显示在这里。"
            : "这台 Mac 上 \(accounts) 个账号的浏览器：网站看到的是什么样的电脑、上次备份和同步。"
    }
    static func browsersSyncAbout(on: Int, of all: Int) -> String {
        if all == 0 { return "还没有能存到云端的账号：启用了独立浏览器、套餐里带云端备份的才有。别的账号只在这台 Mac 上备份。" }
        return browserSyncHelp + (on > 0 && on < all ? "现在 \(all) 个账号里有 \(all - on) 个关着。" : "")
    }
    /// 页头的主按钮（旧版 cca）：一个能存到云端的都没有时只是备份
    static func browsersSave(_ cloud: Bool) -> String { cloud ? "全部备份并同步" : "全部备份" }
    /// 页头的两个按钮（cca 4.1.2 起）：「全部同步」每台设备都有；「全部备份」只备份这台 Mac 管的账号，Team 给的由建 Team 的设备备份
    static let browsersSyncNow = "全部同步"
    static let browsersSyncNowHelp = "存得了云端的账号现在就和云端同步一遍：先换上别的设备存的新一份，再把这台的存上去。浏览器开着的退出以后自动存上去"
    static func browsersBackupHelp(_ cloud: Bool) -> String {
        "这台 Mac 管的账号都在这台 Mac 上备份一份" + (cloud ? "，有云端备份的也在云端单独留一份" : "") + "。Team 给的账号由建 Team 的设备备份，别的设备只同步。浏览器开着的先跳过"
    }

    /// 菜单「恢复到」里的一份：什么时候的 · 为什么备份的 · 多大（「昨天 18:40 · 手动备份 · 991 KB」；和 cca 的说法一样）
    static func browserBackupItem(_ b: BrowserBackup, now: Double, calendar: Calendar = .current) -> String {
        let why: String
        switch b.auto {
        case nil: why = "手动备份"
        case "restore": why = "恢复前自动备份"
        case "import": why = "导入前自动备份"
        case "pull": why = "从云端恢复前自动备份"
        case "migrate": why = "换浏览器前自动备份"
        default: why = "自动备份"
        }
        return [pastTime(b.atEpoch, now: now, calendar: calendar), why, browserSize(b.size)].joined(separator: " · ")
    }

    /// 大小（和 cca 的 `size_text` 一样：1000 进位，KB 取整、MB / GB 一位小数）
    static func browserSize(_ bytes: Int64) -> String {
        let n = Double(max(bytes, 0))
        if n >= 1e9 { return String(format: "%.1f GB", n / 1e9) }
        if n >= 1e6 { return String(format: "%.1f MB", n / 1e6) }
        if n >= 1e3 { return String(format: "%.0f KB", n / 1e3) }
        return String(format: "%.0f B", n)
    }

    /// 「查看 API 额度」的入口（`cca [codex|agy] billing`，`can.billing`）：Antigravity 账号打开的是 Google Builders Hub 的福利页
    /// （Google AI Pro / Ultra 附带的每月 Google Cloud 额度；原来叫 Google 开发者计划的权益页），Claude、Codex 是控制台的账单页。
    static func billingMenu(_ tool: ToolID) -> String {
        tool == .agy ? "在 Google Builders Hub 里查看 API 额度" : "在控制台查看 API 额度"
    }

    static func billingAction(_ tool: ToolID) -> String {
        tool == .agy ? "在 Builders Hub 里查看" : "在控制台查看"
    }

    static func billingHelp(_ tool: ToolID) -> String {
        let page = tool == .agy ? "Google Builders Hub 的福利页（每月的 Google Cloud 额度在那里领、看余额）" : "控制台的账单页"
        return "用这个账号自己的浏览器和出口打开\(page)；要登录时邮箱已复制好，直接粘贴"
    }

    static func liveError(_ e: LiveIssue) -> String {
        if let m = nonEmpty(e.message) { return m }
        switch e.code {
        case .unreachable: return "无法连接"
        case .statusFailed: return "无法读取状态"
        case .notConfigured: return "未配置"
        case .notRunning: return "未运行"
        default: return "出错了"
        }
    }

    /// 对账时要做的改动（`notices`）：除了 `nodes_pruned`（这台 Mac 自己清掉用不了的节点）都是照 Team 给这台设备的配置做的（cca 没说是哪个 Team，这里也不说）
    static func notice(_ n: StateNotice) -> String {
        let who = n.key ?? ""
        switch n.code {
        case .policyAdded: return "Team 的配置会加入账号 \(who)（节点 \(n.node ?? "—")）"
        case .policyAlias: return "Team 的配置会把 \(n.oldKey ?? "账号") 改名为 \(who)"
        case .policyPinned: return "Team 的配置会把 \(who) 的节点从 \(n.oldNode ?? "—") 改成 \(n.node ?? "—")"
        case .nodesFilled: return "Team 配置里的节点 \(n.node ?? "") 会加入可选节点"
        case .nodesPruned: return "节点 \(n.node ?? "") 在这台 Mac 上没有定义、也没有账号在用，会从可选节点里去掉"
        case .teamParked: return "Team 不再为这台设备分配账号 \(who)，会将它移出账号列表（登录信息仍保留，重新分配时无需再次登录）"
        case .teamBusy: return "Team 不再为这台设备分配账号 \(who)，但它还有命令行会话在运行，会话结束后再移出账号列表"
        case .teamDropped: return "Team 不再为这台设备分配账号 \(who)：它原本就在这台 Mac 上，会暂时留在账号列表中，由你决定删除还是保留"
        case .teamSorted: return "Team 分配的\(n.tool.map { " " + product($0) + " " } ?? "")账号会按 Team 的列表重新排序"
        default: return "下次运行 cca 时会有改动"
        }
    }

    static func stateError(_ e: StateIssue) -> String {
        if let m = nonEmpty(e.message) { return m }
        switch e.code {
        case .configUnreadable: return "无法读取 cca 的设置"
        case .tableUnreadable: return "无法读取账号表"
        case .accountUnreadable: return "无法读取账号的登录状态（按未登录处理）"
        case .tableInvalid: return "账号表有错误"
        default: return "cca 报告了一个问题"
        }
    }

    // MARK: 办公室

    static func department(_ d: Employee.Department) -> String {
        switch d {
        case .claude: return "Claude 账号"
        case .chatgpt: return "ChatGPT 账号"
        case .antigravity: return "Gemini 账号"
        case .contractors: return "第三方 API 账号"
        }
    }

    /// 工具自己的命令（终端里启动的那个）：claude、codex、agy
    static func cliCommand(_ tool: ToolID) -> String { tool == .claude ? "claude" : tool.rawValue }

    /// App 里不显示用量的工具（`features.usage` 是 false：3.6.10 及以前的 cca 给 Antigravity 的），用量那一节说去哪里看
    static func noUsage(_ tool: ToolID) -> String {
        tool == .agy ? "当前版本的 cca 还不能在 App 中显示 Gemini 的额度：请更新 cca，或在终端运行 cca agy usage 查看。" : "这种账号没有可查询的用量接口。"
    }

    /// 读屏念的套餐：“Ultra 套餐”。套餐照 cca 给的原名（Pro、Max、Plus……），档位不起中文的叫法：界面上靠徽章前面小徽记的样子区分。
    static func planName(_ plan: String) -> String {
        "\(plan) 套餐"
    }

    /// 额度用完的员工几点回来（显示器上写的）：今天的“16:00”，明天的“明天 09:00”，再远“周二 16:00”。
    /// today 写在今天的时间前面（周结算提醒写“今天 19:55”）。
    static func backTime(epoch: Double, now: Double, calendar: Calendar = .current, today: String = "") -> String {
        let d = Date(timeIntervalSince1970: epoch), n = Date(timeIntervalSince1970: now)
        if calendar.isDate(d, inSameDayAs: n) { return today + clock(epoch, calendar: calendar) }
        if let t = calendar.date(byAdding: .day, value: 1, to: n), calendar.isDate(d, inSameDayAs: t) {
            return "明天 " + clock(epoch, calendar: calendar)
        }
        return weekdayTime(epoch, calendar: calendar)
    }

    /// 额度的通知（UsageAlerts，CcaApp 的 UsageNotifier 弹）：和手机上的一样（CcaRemoteKit 的 UsageText.note）。标题「额度用完了」、
    /// 正文「5 小时的额度用完了，16:00 恢复」（重置时间不知道、已经过了的不说几点）；恢复的「额度恢复了」「5 小时的额度恢复了，可以接着用了」。
    /// 副标题是哪个账号：「工作 · Claude」（工具照账号的叫法：Claude、ChatGPT、Gemini，和 status.rs 写的 label 一样）
    static func usageNote(_ n: UsageAlerts.Note, now: Double, calendar: Calendar = .current) -> (title: String, subtitle: String, body: String) {
        let w = n.window == .fiveHour ? "5 小时" : "本周"
        let who = n.name + " · " + product(n.account.tool)
        switch n.event {
        case .usedUp:
            let when = n.resetsEpoch.flatMap { $0 > now ? "，" + backTime(epoch: $0, now: now, calendar: calendar) + " 恢复" : nil } ?? ""
            return ("额度用完了", who, "\(w)的额度用完了" + when)
        case .back:
            return ("额度恢复了", who, "\(w)的额度恢复了，可以接着用了")
        }
    }

    /// 周结算提醒（cca 给的 use_first）：“本周额度还剩 59%，明天 19:55 重置，建议先用这个账号”。
    /// 账号页那句话、总览卡片和侧栏 / 菜单栏沙漏的悬停说明、读屏都用这一句。
    static func useFirst(_ f: UseFirst, now: Double, calendar: Calendar = .current) -> String {
        let when = backTime(epoch: f.untilEpoch, now: now, calendar: calendar, today: "今天 ")
        return "本周额度还剩 \(f.leftPercent)%，\(when) 重置，建议先用这个账号"
    }

    // MARK: 每周用量（cca 给的 usage_weeks）

    /// 过完的几周的统计（账号页「每周用量」图下面那一行）：「记下的 8 周平均用到 63% · 2 周用完 · 3 周没用到一半」；
    /// 一周都还没过完时是 nil。
    static func weeksSummary(_ s: UsageWeeksSummary) -> String? {
        guard let avg = weeksAverage(s) else { return nil }
        return ([s.weeks == 1 ? "1 周用了 \(avg)" : "\(s.weeks) 周平均用了 \(avg)"] + weeksNotes(s)).joined(separator: " · ")
    }

    /// 平均每周用到多少：「63%」；一周都还没过完时是 nil
    static func weeksAverage(_ s: UsageWeeksSummary) -> String? {
        guard s.weeks > 0, let avg = s.averagePercent else { return nil }
        return "\(avg)%"
    }

    /// 几周用完、几周没用到一半（用量统计页平均数下面那一行）；都没有时是空的
    static func weeksNotes(_ s: UsageWeeksSummary) -> [String] {
        (s.maxed > 0 ? ["\(s.maxed) 周用完"] : []) + (s.underHalf > 0 ? ["\(s.underHalf) 周不到一半"] : [])
    }

    /// 一周的细节（鼠标指着柱子时、读屏）：「11 月 6 日–13 日：用到 87%，中间重置过 1 次」；
    /// 还没过完的这一周：「本周到现在用了 20%，周四 10:00 重置」
    static func weekDetail(_ w: UsageWeek, now: Double, calendar: Calendar = .current) -> String {
        let resets = w.resets > 0 ? "期间重置过 \(w.resets) 次" : nil
        if w.current {
            return "本周已用 \(percent(w.usedPercent))" + (resets.map { "（\($0)）" } ?? "") + "，"
                + resetText(epoch: w.endEpoch, now: now, calendar: calendar)
        }
        return weekRange(w, now: now, calendar: calendar) + "：用了 \(percent(w.usedPercent))" + (resets.map { "，" + $0 } ?? "")
            + (w.partial ? "；最后一天没有数据，实际可能更多" : "")
    }

    /// 「11 月 6 日–13 日」、「10 月 30 日–11 月 6 日」（不是今年的带年份）
    static func weekRange(_ w: UsageWeek, now: Double, calendar: Calendar = .current) -> String {
        let a = calendar.dateComponents([.year, .month], from: Date(timeIntervalSince1970: w.startEpoch))
        let b = calendar.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: w.endEpoch))
        let start = dayText(w.startEpoch, now: now, calendar: calendar)
        if a.year == b.year && a.month == b.month { return start + "–\(b.day ?? 0) 日" }
        return start + "–" + dayText(w.endEpoch, now: now, calendar: calendar)
    }

    /// 柱子下面的日期：这一周从哪天开始（「11/6」）；还没过完的写「本周」
    static func weekLabel(_ w: UsageWeek, calendar: Calendar = .current) -> String {
        if w.current { return "本周" }
        let c = calendar.dateComponents([.month, .day], from: Date(timeIntervalSince1970: w.startEpoch))
        return "\(c.month ?? 0)/\(c.day ?? 0)"
    }

    /// 从什么时候开始记的：「从 11 月 11 日开始记」
    static func weeksSince(_ epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        "从 " + dayText(epoch, now: now, calendar: calendar) + "开始记录"
    }

    /// 侧栏「客户端更新」右边的标签：有几个客户端有新版本。
    static func clientUpdatesTag(_ n: Int) -> String { "\(n) 个可更新" }

    /// 侧栏「客户端更新」右边：被 macOS 的「App管理」挡住了替换，要先去允许（代替「几个可更新」）
    static let clientUpdatesNeedsPermission = "需要权限"

    /// 「客户端更新」页最上面的提示条（PROTOCOL 8 的 `needs`）：labels 是被挡住的客户端
    static func appManagementTitle(_ labels: [String]) -> String {
        "需要「App管理」权限才能更新 " + labels.joined(separator: "、")
    }

    /// 系统设置里打开开关要输入这台 Mac 的登录密码，打开以后系统会问要不要退出 cca（权限要重新打开才生效）
    static let appManagementMessage = "macOS 不让 cca 替换别的开发者的 App。在「系统设置 › 隐私与安全性 › App管理」里打开 cca 旁边的开关，系统问时选「退出并重新打开」（选了「以后」的话，从菜单栏退出 cca 再打开），回来点「安装更新…」。"

    /// “16:00 恢复”；时间已经过了是“马上恢复”（等下一次读到新的用量）。
    static func backAt(epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        epoch <= now ? "马上恢复" : backTime(epoch: epoch, now: now, calendar: calendar) + " 恢复"
    }

    /// 在忙什么：“Claude App 开着 · 命令行里 2 个会话，已 12 分钟，本次 $3.42”。usd 是状态栏记下的这些会话这次合计花了多少
    /// （PROTOCOL 2.2 的 `cli.usd`），usdSessions 是几个会话的：不是全部时写「其中 1 个本次 $1.25」
    static func working(app: Bool, appLabel: String, sessions: Int, since: Double?, now: Double, usd: Double? = nil, usdSessions: Int = 0) -> String {
        var parts: [String] = []
        if app { parts.append("\(appLabel) 开着") }
        if sessions > 0 {
            var s = sessions == 1 ? "终端里在用" : "终端里 \(sessions) 个会话"
            if let since { s += "，" + elapsed(since: since, now: now) }
            if let usd {
                s += (usdSessions > 0 && usdSessions < sessions ? "，其中 \(usdSessions) 个本次 " : "，本次 ") + money(usd)
            }
            parts.append(s)
        }
        return parts.isEmpty ? "在用" : parts.joined(separator: " · ")
    }

    /// 这个账号在忙什么（头像绿点的悬停提示、工牌上的标签）；不给 now 就不写用了多久。
    static func working(_ a: Account, appLabel: String, now: Double? = nil) -> String {
        working(app: a.appRunning, appLabel: appLabel, sessions: a.cliSessions, since: now == nil ? nil : a.cliSince, now: now ?? 0,
                usd: a.cliUSD, usdSessions: a.cliUSDSessions)
    }

    /// “刚开始” / “已 12 分钟”
    private static func elapsed(since: Double, now: Double) -> String {
        now - since < 60 ? "刚开始" : "已 " + span(now - since)
    }

    static func ailment(_ a: Employee.Ailment) -> String {
        switch a {
        case .portClosed: return "端口无法连接"
        case .wrongNode: return "节点选错了"
        case .exit(let r, let region): return healthResult(r, region: region)
        }
    }

    /// 工位下面那一行：现在怎么样。brief：工位上的短写法（在忙什么看左上角的小图标，整句在悬停提示和读屏里）。
    /// 在用时有问题，问题跟在后面：“在用 · 端口连不上”（整句：“Claude App 开着 · 端口连不上”）。
    /// 这台 Mac 上没在用、别的设备上在用时说是哪台：「在「Mac-mini」上在用」「在「Mac-mini」等 2 台设备上在用」
    static func mood(_ e: Employee, appLabel: String, now: Double, brief: Bool = false) -> String {
        guard e.mood == .working else { return problem(e.mood, now: now, brief: brief) ?? "空闲" }
        if !e.isWorking, !e.elsewhere.isEmpty {
            let doing = elsewhere(e.elsewhere, brief: brief)
            if let t = e.trouble, let p = problem(t, now: now, brief: brief) { return doing + " · " + p }
            return doing
        }
        let doing = working(app: e.app, appLabel: appLabel, sessions: e.sessions, since: e.since, now: now, usd: e.usd, usdSessions: e.usdSessions)
        if let t = e.trouble, let p = problem(t, now: now, brief: brief) { return (brief ? "在用" : doing) + " · " + p }
        return brief ? "在用" + (e.since.map { "，" + elapsed(since: $0, now: now) } ?? "") : doing
    }

    /// 别的设备上在用：设备的名字是 Team 的管理员起的（cca 去掉了控制字符）。工位上的短写法「在用（Mac-mini）」「在用（Mac-mini 等 2 台）」，
    /// 太长的名字截短（窄的卡片上「在「Mac-mini」上在用」会在中间断行）；整句在悬停提示和读屏里
    static func elsewhere(_ names: [String], brief: Bool = false) -> String {
        guard let first = names.first else { return "在用" }
        if brief {
            let name = first.count > 14 ? String(first.prefix(13)) + "…" : first
            return names.count == 1 ? "在用（\(name)）" : "在用（\(name) 等 \(names.count) 台）"
        }
        return names.count == 1 ? "在「\(first)」上在用" : "在「\(first)」等 \(names.count) 台设备上在用"
    }

    /// 有问题时的那一句；在用、空闲是 nil
    private static func problem(_ m: Employee.Mood, now: Double, brief: Bool) -> String? {
        switch m {
        case .absent: return "未登录"
        case .wrongPerson(let email): return email.map { "登录的是 \($0)" } ?? "登录的不是这个账号"
        case .expired: return brief ? "登录已失效" : "登录已失效，请重新登录"
        case .unwell(let a): return ailment(a)
        case .resting(let until): return "额度已用完" + (until.map { "，" + backAt(epoch: $0, now: now) } ?? "")
        case .working, .idle: return nil
        }
    }

    /// 头条之外的小事（工位右上角的标记），照 Diagnosis 的顺序。
    static func flags(_ fs: [Employee.Flag], appLabel: String) -> [String] {
        fs.map { f in
            switch f {
            case .nearLimit: return "额度即将用完"
            case .noApp: return "未安装 \(appLabel)"
            case .lowPurity: return "出口 IP 的纯净度偏低"
            case .leak: return "DNS 或 WebRTC 可能泄露"
            case .neverChecked: return "尚未检测出口"
            }
        }
    }

    /// 总览顶上那一行：“8 个账号 · 2 个在用 · 1 个额度用完 · 1 个没登录”（0 的不写）；brief 只写几个账号、几个在用（侧栏）。
    static func officeSummary(_ c: OfficeCensus, brief: Bool = false) -> String {
        if c.total == 0 { return "还没有账号" }
        let rest: [(Int, String)] = brief ? [(c.working, "在用")]
            : [(c.working, "在用"), (c.idle, "空闲"), (c.resting, "额度用完"), (c.absent, "未登录"), (c.wrongPerson, "账号不符"), (c.expired, "登录失效"), (c.unwell, "有问题")]
        return (["\(c.total) 个账号"] + rest.filter { $0.0 > 0 }.map { "\($0.0) 个\($0.1)" }).joined(separator: " · ")
    }

    /// 读屏念的一整句：“工作，Claude 账号，Ultra，尊贵套餐，Claude App 开着”。最后是上次模型检测的结论（总览里画的那几个系列）
    static func deskLabel(_ e: Employee, appLabel: String, now: Double, resets: ResetCredits? = nil) -> String {
        let a = e.account
        var parts = [a.displayName, department(e.department)]
        if let p = nonEmpty(a.plan) { parts.append(planName(p)) }
        parts.append(mood(e, appLabel: appLabel, now: now))
        parts += flags(e.flags, appLabel: appLabel)
        if let f = e.useFirst { parts.append(useFirst(f, now: now)) }
        if let r = resetSummary(resets, now: now) { parts.append(r) }
        if let t = e.safeguardUntil { parts.append(safeguardGlance(until: t, now: now)) }
        if let c = fingerprintGlance(e.checked) { parts.append(c) }
        return parts.joined(separator: "，")
    }
}

enum Attention {
    /// 菜单栏图标要不要带标记：路由器待同步、有槽位选错节点、或者有账号的用量 ≥ 90%。
    static func needed(sync: SyncState?, live: LiveDoc?, usages: [UsageEntry], now: Double) -> Bool {
        if sync == .pending { return true }
        if live?.hasDrift ?? false { return true }
        return usages.contains { u in
            u.pressureWindows(now: now).map(\.window).contains { w in
                guard let w, let p = w.utilization, !w.isReset(now: now), u.source != .none else { return false }
                return p >= 90
            }
        }
    }
}

// MARK: 公开版、私有版（cca update private|public，PROTOCOL 2.1、5）

extension Texts {
    /// 设置里「cca 版本」一节的那一行：公开版 3.8.13 / 私有版 3.8.13.1
    static func editionLine(version: String?, isPrivate: Bool) -> String {
        (isPrivate ? "私有版" : "公开版") + (nonEmpty(version).map { " \($0)" } ?? "")
    }

    /// 私有仓库的 GitHub 令牌那一行：掩码；GitHub 不认它了、还没有时照实说
    static func privateTokenLine(_ t: PrivateToken?) -> String {
        guard let t, t.saved else { return "还没有" }
        let hint = nonEmpty(t.hint) ?? "已存"
        return t.bad ? "\(hint)（GitHub 不认它了）" : hint
    }

    /// 窗口顶上「私有版收不到更新」那一条的说明
    static func privateTokenTrouble(_ t: PrivateTokenTrouble) -> String {
        switch t {
        case .missing: return "还没有私有仓库的 GitHub 令牌。重新输入后照常从私有仓库更新；也可以在设置里换回公开版。"
        case .rejected: return "GitHub 不认存着的令牌（过期了、被撤销了，或者没有读私有仓库的权限）。重新输入后照常从私有仓库更新；也可以在设置里换回公开版。"
        }
    }

    static let editionCaptionPublic = "私有版是私有仓库的发布：公开版的全部内容加上私有的改动，版本号多一段编号（像 3.8.13.1）。换过去要一个能读私有仓库的 GitHub 令牌（细粒度、只选私有仓库、Contents 只读），存进钥匙串、只发给 api.github.com；以后从私有仓库自动更新，随时可以换回公开版。"
    static let editionCaptionPrivate = "私有版用钥匙串里的 GitHub 令牌从私有仓库自动更新。换回公开版：cca 和 App 换成公开仓库最新的正式版（可能比现在的旧），私有的改动就没有了。"
    static let editionPublicConfirm = "cca 和 App 换成公开仓库最新的正式版（可能比现在的私有版旧），以后从公开仓库自动更新，私有的改动就没有了。删掉令牌：钥匙串里的那一份也删掉（GitHub 上的令牌要你自己去撤销）。"
    // MARK: 多账号协作（PROTOCOL 9.1、9.6）

    /// 队员这一轮怎么样了（会话那一行、「协作」一节里的标签）
    static func swarmTurn(_ state: SwarmTurnState, limit: Bool, code: Int? = nil) -> String {
        switch state.shown {
        case .starting: return "刚起来"
        case .done: return "做完了"
        case .ask: return "在等你"
        case .failed: return limit ? "额度用完" : "出错了"
        case .ended: return code.map { "已退出（\($0)）" } ?? "已退出"
        case .stopped: return "已结束"
        case .gone: return "会话没了"
        default: return "在干活"
        }
    }

    /// 标签的悬停说明：这个状态是什么意思、该谁做什么
    static func swarmTurnHelp(_ state: SwarmTurnState, limit: Bool) -> String {
        switch state.shown {
        case .starting: return "队员刚起来，正要开始领队派的活"
        case .done: return "这一轮做完了，等领队看回复、派下一步"
        case .ask: return "在等你确认（跑命令这类）：接入它的会话去点，领队不能替你点"
        case .failed: return limit ? "这个账号的额度用完了，队员停下了：由领队决定换个账号接着做，还是等额度恢复" : "这一轮出错停下了：领队会看到，接入它的会话可以看出了什么错"
        case .ended: return "队员里的程序已经退出"
        case .stopped: return "队员被结束了：它的 worktree、分支和对话都留着"
        case .gone: return "队员的会话已经没了"
        default: return "队员在干活"
        }
    }

    /// 一次协作在「可以接入的会话」里那一块的标题后面：「3 个队员 · 1 个在等你 · 1 个额度用完」（0 的不写）
    static func swarmSummary(_ g: RemoteSwarmGroup) -> String {
        guard !g.workers.isEmpty else { return "还没有队员" }
        var parts = ["\(g.workers.count) 个队员"]
        let ask = g.count(.ask)
        if ask > 0 { parts.append("\(ask) 个在等你") }
        let limited = g.workers.filter { $0.turn?.limit == true }.count
        if limited > 0 { parts.append("\(limited) 个额度用完") }
        let failed = g.count(.failed) - limited
        if failed > 0 { parts.append("\(failed) 个出错了") }
        let done = g.count(.done)
        if done > 0 { parts.append("\(done) 个做完了") }
        return parts.joined(separator: " · ")
    }

    /// 「协作」一节里一次协作那一行下面的一句：「领队 工作（Claude Code）· 2 小时前开始 · 最多 4 个队员」
    static func swarmLine(_ s: SwarmEntry, now: Double) -> String {
        let lead = s.leadTool.map { "\(s.leadAccount)（\(cliProduct($0))）" } ?? s.leadAccount
        var parts = ["领队 " + lead]
        if let since = s.sinceEpoch { parts.append(agoPhrase(now - since) + "开始") }
        parts.append("最多 \(s.max) 个队员")
        return parts.joined(separator: " · ")
    }

    /// 那一行下面的一句：队员和它们现在怎么样（「api：Codex 备用，做完了」），没有队员时说一句
    static func swarmWorkers(_ s: SwarmEntry) -> String {
        guard !s.workers.isEmpty else { return s.active ? "领队还没开队员" : "没有开过队员" }
        return s.workers.map { w in
            let who = [w.tool.map(cliProduct), nonEmpty(w.account)].compactMap { $0 }.joined(separator: " ")
            return "\(w.name)：\(who.isEmpty ? "" : who + "，")\(swarmTurn(w.state, limit: w.limit))"
        }.joined(separator: "；")
    }

    // 看板、判别器（PROTOCOL 9.6）：iPhone、Android 的 `Texts` 里同名的几个一字不差（手机上看的是配对的电脑上的，说法不分这台、那台）

    /// 「看板」弹层开头的说明
    static let swarmBoardAbout = "领队派的活、队员每一轮的结果（cca 自动贴）、判别器的建议和成员之间说的话。每个会话里的程序都看得到别人新贴的；这里只能看，要说的跟领队说。"
    static let swarmBoardEmpty = "看板上还没有记录：领队派活、队员做完一轮时 cca 会贴上来"

    /// 看板上一条是谁的：判别器的建议写「判别器」，领队写「领队」，队员是 cca 给的叫法（名字加程序名、模型）
    static func swarmBoardWho(_ e: SwarmBoardEntry) -> String {
        if e.kind.shown == .route { return "判别器" }
        return e.byLead ? "领队" : e.who
    }

    /// 看板上一条是什么
    static func swarmBoardKind(_ k: SwarmBoardKind) -> String {
        switch k.shown {
        case .task: return "派活"
        case .result: return "结果"
        case .route: return "建议"
        default: return "留言"
        }
    }

    /// 给谁的（看板上的名字：领队是 lead）
    static func swarmBoardTo(_ name: String) -> String { name == SwarmBoardEntry.lead ? "领队" : name }

    /// 更早的没给的
    static func swarmBoardMore(_ n: Int) -> String { "更早的 \(n) 条没显示" }

    /// 「判别器」弹层开头的说明
    static let swarmRouteAbout = "领队派活时，cca 照这张表、圈定账号的套餐和额度、上次的模型检测和电脑上做过的同类活，说这件活交给哪个工具、哪个模型合适；可能被 Claude 的 safeguards 拦下的活（领队说的，或者这次协作里同一类的活被拦过）不推荐 Claude 的模型。只是建议：用哪个账号还是领队点。"
    static let swarmRouteJudge = "还设了外部判别器（config.json 的 swarm_judge，只能在电脑的终端里改）：先问它，10 秒没回、出错时照这张表。"

    /// 偏好表是谁的
    static func swarmRouteWhose(_ d: SwarmRouteDoc) -> String {
        d.custom ? "你改过的" : (d.defaultSince.map { "cca 默认的（\($0) 定的）" } ?? "cca 默认的")
    }

    /// 改一类时一个都没挑
    static let swarmRouteUnranked = "不排先后：只看能不能用、额度和电脑上做过的同类活"

    /// 一类先后列的模型：「Claude Code · Fable、Claude Code · Opus」，空的是「不排先后」
    static func swarmRouteModels(_ models: [SwarmRouteChoice]) -> String {
        models.isEmpty ? "不排先后" : models.map(\.label).joined(separator: "、")
    }

    // MARK: 账号风控（PROTOCOL 2.2 的 config.risk、account.risk、state.risk）

    static let riskTitle = "账号风控"
    /// 页上的切换：这一样和「Claude 墓碑」（cemeteryTitle）
    static let riskViewCheck = "风险检测"

    /// 页上切换的那几样
    static func riskViewName(_ v: RiskView) -> String {
        switch v {
        case .check: return riskViewCheck
        case .safeguard: return safeguardTitle
        case .cemetery: return cemeteryTitle
        }
    }

    /// 侧栏「账号风控」下面那句：有封号记录时说几条，没有时说这一页有什么（views：有哪几样）
    static func riskSidebarSubtitle(tombstones: Int, views: [RiskView]) -> String {
        if tombstones > 0 { return "\(tombstones) 条封号记录" }
        return views == [.check] ? "风险评分、账号关联" : views.map(riskViewName).joined(separator: "、")
    }

    /// `watched`：查哪几种工具的账号（`config.risk`）；nil 是旧版 cca，三种都查
    static func riskPageSubtitle(_ r: StateRisk?, watched: [ToolID]? = nil) -> String {
        guard let r else { return "根据出口、使用情况和账号之间的关联，估算每个账号被封的风险。" }
        var parts: [String] = []
        if r.highAccounts > 0 { parts.append("\(r.highAccounts) 个账号需要留意") }
        if r.highClusters > 0 { parts.append("\(r.highClusters) 组账号关联度过高") }
        if r.activeTombstones > 0 { parts.append("\(r.activeTombstones) 条封号记录生效中") }
        if parts.isEmpty {
            if let watched, watched.isEmpty { return "检测已全部关闭：不评分，启动前也不检查。已封号的账号和它用过的出口仍然不能用。" }
            let some = watched.flatMap { $0.count < ToolID.allKnown.count ? $0 : nil }
            let who = some.map { $0.map(product).joined(separator: "、") + " " } ?? "所有"
            return "\(who)账号都没有高风险。"
        }
        return parts.joined(separator: " · ") + "。第三方 API 账号不检测。"
    }

    static func riskLevelText(_ l: RiskLevel) -> String {
        switch l {
        case .high: return "高风险"
        case .medium: return "中风险"
        default: return "低风险"
        }
    }

    static func riskBadgeText(_ r: AccountRisk) -> String {
        if r.banned { return "已封号" }
        if r.suspect != nil { return "疑似封号" }
        return "\(riskLevelText(r.level)) · \(r.score) 分"
    }

    static func riskGlanceHelp(_ r: AccountRisk) -> String {
        let head = riskBadgeText(r) + (r.maxLinkPct > 0 ? "（最高关联度 \(r.maxLinkPct)%）" : "")
        let items = r.factors.prefix(3).map { "• \($0.title)" }
        return items.isEmpty ? head : ([head] + items).joined(separator: "\n")
    }

    static func riskKnobLabel(_ k: RiskSettings.KnobKey) -> String {
        switch k {
        case .cooldown: return "同一项目换账号间隔"
        case .travel: return "出口换国家间隔"
        case .quarantine: return "被封账号的项目隔离期"
        }
    }

    static func riskKnobShortLabel(_ k: RiskSettings.KnobKey) -> String {
        switch k {
        case .cooldown: return "换账号间隔"
        case .travel: return "换国家间隔"
        case .quarantine: return "项目隔离期"
        }
    }

    static func riskKnobChoice(_ k: RiskSettings.KnobKey, _ n: Int, default d: Int) -> String {
        let s: String
        switch (k, n) {
        case (_, 0): s = "不检查"
        case (.quarantine, _): s = n % 24 == 0 ? "\(n / 24) 天" : "\(n) 小时"
        default: s = n >= 60 && n % 60 == 0 ? "\(n / 60) 小时" : "\(n) 分钟"
        }
        return n == d ? s + "（默认）" : s
    }

    /// 设置里「账号风控」那一节下面的说明。`watchable`：有「检测哪几种工具的账号」的开关（4.1.20 及以前的 cca 没有：三种都查）
    static func riskSettingsCaption(watchable: Bool) -> String {
        let who = watchable ? "打开检测的账号会有风险评分，默认只检测 Claude 账号" : "每个账号都有风险评分"
        return who + "，第三方 API 账号不检测。打开「\(riskInterceptLabel)」后，发现共用出口、多台设备同时使用、出口刚换国家、"
            + "同一项目刚换账号等情况时先问你，关着也照样评分。不管开没开，已封号的账号和它用过的出口都不能用。"
    }

    /// 启动前检不检查的开关（`config.risk.intercept`）
    static let riskInterceptLabel = "启动前检查风险"

    /// 「账号风控」页里那个开关下面的说明
    static let riskInterceptAbout = "打开后，启动前发现这些情况先问你：和别的账号共用出口、另一台设备正在用、出口刚换国家、同一项目刚换账号、被封的账号刚用过这个项目、要继续的对话是别的账号的。关着也照样评分。不管开没开，已封号的账号和它用过的出口都不能用。"

    /// 设置里一种工具一个开关
    static func riskWatchLabel(_ t: ToolID) -> String { "检测 \(product(t)) 账号" }

    /// 「账号风控」页里关着检测的那一组写的
    static let riskWatchOff = "未开启检测：不评分，启动前也不检查。已封号的账号和它用过的出口仍然不能用。"

    static func tombstoneMeta(_ tb: StateRisk.Tombstone, now: Double, calendar: Calendar = .current) -> String {
        let when = tb.bannedEpoch > 0 ? pastTime(tb.bannedEpoch, now: now, calendar: calendar) + " 标记" : "已标记"
        let left = tb.expiresEpoch > now ? "还剩 " + span(tb.expiresEpoch - now) : "即将到期"
        let who = tb.by.isEmpty ? "" : "（\(tb.by)）"
        return "\(when)\(who) · 涉及 \(tb.exitsCount) 个出口 IP、\(tb.reposCount) 个项目 · \(left)"
    }

    // MARK: SafeGuard（PROTOCOL 2.2 的 safeguard；次数、建议停到什么时候都是 cca 算好的）。和 iPhone、Android 的说法一字不差

    static let safeguardTitle = "SafeGuard"
    static let safeguardIntro = "Claude 觉得内容有风险时会拦下回复，这就是触发了 SafeGuard。这里看每个 Claude 账号触发过几次：越频繁，建议停得越久。"
    /// 四列：今天、本周、本月、历史
    static let safeguardColumns = ["今天", "本周", "本月", "历史"]
    static let safeguardNone = "没有触发过"

    /// 「今天 2 次 · 本周 3 次 · 本月 5 次 · 历史 12 次」
    static func safeguardCounts(_ c: SafeguardCounts) -> String {
        zip(safeguardColumns, [c.today, c.week, c.month, c.total]).map { "\($0) \($1) 次" }.joined(separator: " · ")
    }

    /// 「15 分钟」「2 小时」
    static func safeguardMinutes(_ m: Int) -> String { m >= 60 && m % 60 == 0 ? "\(m / 60) 小时" : "\(m) 分钟" }

    /// 「建议停到 16:00」（明天的写「明天 09:30」）
    static func safeguardPause(until: Double, now: Double, calendar: Calendar = .current) -> String {
        "建议停到 " + backTime(epoch: until, now: now, calendar: calendar)
    }

    /// 总览里的短标签、读屏：「触发 SafeGuard，建议停到 16:00」
    static func safeguardGlance(until: Double, now: Double, calendar: Calendar = .current) -> String {
        "触发 SafeGuard，" + safeguardPause(until: until, now: now, calendar: calendar)
    }

    /// 「再触发一次建议停 1 小时」
    static func safeguardNext(_ minutes: Int) -> String { "再触发一次建议停 " + safeguardMinutes(minutes) }

    /// 「网络安全 9 次、没写类别 1 次」；只有没写类别的不说
    static func safeguardKinds(_ kinds: [AccountSafeguard.Kind]) -> String? {
        kinds.contains { !$0.code.isEmpty } ? kinds.map { "\($0.text) \($0.count) 次" }.joined(separator: "、") : nil
    }

    /// 一个账号下面的那一行：最近一次是什么时候、各是哪一类；没触发过的（counted：会话记录看过没有）
    static func safeguardLine(_ g: AccountSafeguard, counted: Bool, now: Double, calendar: Calendar = .current) -> String {
        guard g.counts.total > 0 else { return counted ? safeguardNone : safeguardUncounted }
        return [g.lastEpoch.map { "最近一次 " + pastTime($0, now: now, calendar: calendar) }, safeguardKinds(g.kinds)].compactMap { $0 }.joined(separator: " · ")
    }

    /// 账号页顶上的那一句
    static func safeguardAdvice(until: Double, now: Double, calendar: Calendar = .current) -> String {
        "触发了 SafeGuard，" + safeguardPause(until: until, now: now, calendar: calendar) + " 再用：别把同样的内容再发一遍，换个说法或者开一个新会话。"
    }

    /// 触发以后怎么办（和 `cca risk safeguard` 说的一样）
    static let safeguardHowTitle = "触发以后怎么办"
    static let safeguardHow = [
        "别把同样的内容再发一遍：换个说法，或者开一个新会话",
        "觉得是误判：在 Claude Code 里输入 /feedback 反馈给 Anthropic",
        "做的是正当的网络安全、生命科学研究：可以向 Anthropic 申请验证，通过后会少拦一些",
    ]

    /// 提不提醒的开关（`config.risk.safeguard`）
    static let safeguardWarnLabel = "触发 SafeGuard 后提醒"
    static let safeguardWarnAbout = "第一次触发建议停 15 分钟，每多一次翻一倍，最多 24 小时；一天没再触发就退一级。打开后会弹通知，总览、状态栏和启动前也会说一句。只是提醒，不会拦住你；关掉以后照样统计次数。"

    /// 折合金额关着：没有人读会话记录；下面还列着以前数到的时接上后一句
    static let safeguardOff = "折合金额关着，没有读会话记录，现在不计数。"
    static let safeguardOffBelow = "下面是以前数到的。"
    /// 还没统计过
    static let safeguardNever = "还没有统计过：统计好折合金额以后这里就有了，已经有的会话记录也会数上。"
    static let safeguardUncounted = "还没有统计过"

    /// 账号页上没有次数的说什么：关着、还没统计过时说不了「没有触发过」
    static func safeguardZero(on: Bool, counted: Bool) -> String { !on ? safeguardOff : counted ? safeguardNone + "。" : safeguardNever }

    /// 列表下面的说明：从什么时候起、数的是哪些
    static func safeguardScope(since: Double?, now: Double, calendar: Calendar = .current) -> String {
        (since.map { "从 " + dayText($0, now: now, calendar: calendar) + "的会话记录数起。" } ?? "") + "只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。"
    }

    static func safeguardUnattributed(_ n: Int) -> String { "另有 \(n) 次认不出是哪个账号的。" }

    /// 侧栏右边的标签：几个账号正建议停一停
    static func safeguardPausedTag(_ n: Int) -> String { "\(n) 个建议暂停" }

    /// 触发 SafeGuard 的通知（和推给手机的一样）：「触发了 SafeGuard」「工作 · Claude」「今天第 2 次，建议停到 16:00 再用」
    static func safeguardNote(_ n: SafeguardAlerts.Note, now: Double, calendar: Calendar = .current) -> (title: String, subtitle: String, body: String) {
        ("触发了 SafeGuard", n.name + " · " + product(n.account.tool),
         (n.today > 0 ? "今天第 \(n.today) 次，" : "") + safeguardPause(until: n.untilEpoch, now: now, calendar: calendar) + " 再用")
    }

    // MARK: Claude 墓碑（PROTOCOL 2.2 的 state.cemetery；数字都是 cca 算好的）

    static let cemeteryTitle = "Claude 墓碑"
    static let cemeteryIntro = "看 Claude 账号一般能用多久：哪些被封了、被封前用了多久、花了多少，不同套餐、自养和外采的差多少。第三方 API 账号不算在内。"
    static let cemeteryEmptyTitle = "还没有 Claude 账号"
    static let cemeteryEmptyText = "加上 Claude 账号以后，这里会显示它们用了多久、有没有被封。第三方 API 账号不算在内。"
    /// 几个数字是怎么算的
    static let cemeteryRateNote = "存活率按用过的天数估算：在用的账号只算已经用过的天数，移出或删除的只算到最后一次用它的时候，没有使用记录的不算。折合金额最多算 14 周的。"
    static let cemeteryNoBans = "还没有封号记录。账号被封了，在它的页面上点「标记为已封号…」，就会记到这里。"
    static let cemeteryNoBansHere = "这一组还没有账号被封。"
    static let cemeteryBannedNote = "写着「30 天保护期内」的，cca 不让别的账号用它用过的出口。"
    static let cemeteryRetiredNote = "不在账号列表里了，不算封号。其中有被封了的，点「标记为已封号…」，就会算进来。"
    static let cemeteryNoUse = "没有使用记录"

    /// 百分之几：`57.1%`、`100%`；说不准是 `—`
    static func cemeteryPct(_ pct: Double?) -> String {
        guard let pct else { return "—" }
        return String(format: pct == pct.rounded() ? "%.0f%%" : "%.1f%%", pct)
    }

    /// 夜景的左上角（全部账号的）：大字一行、小字一行
    static func cemeteryAccounts(_ cm: CemeteryStats) -> (String, String) {
        let use = "\(cm.activeAccounts) 个在用"
        let gone = cm.retiredAccounts > 0 ? "另有 \(cm.retiredAccounts) 个已移出或删除" : ""
        if cm.bannedAccounts == 0 {
            return (use, gone.isEmpty ? "还没有账号被封" : "还没有账号被封；" + gone)
        }
        return ("\(use) · \(cm.bannedAccounts) 个已封号", gone.isEmpty ? "一共 \(cm.totalAccounts) 个 Claude 账号" : gone + "，不算封号")
    }

    /// 四处的存活率：用满多久没被封的占百分之几
    static func cemeteryRates(_ cm: CemeteryStats) -> [(String, String)] {
        zip(["48 小时", "7 天", "14 天", "30 天"], cm.rates).map { ($0, cemeteryPct($1)) }
    }

    /// 「48 小时内被封」那一格（有账号被封时）。都没有使用记录时说不出来，不说「没有」
    static func cemeteryEarly(_ cm: CemeteryStats) -> (String, String) {
        guard let mid = cm.medianLifespanSecs, let lo = cm.shortestLifespanSecs, let hi = cm.longestLifespanSecs else {
            return ("—", "没有使用记录，不知道被封前用了多久")
        }
        let head = cm.earlyAccounts > 0 ? "\(cm.earlyAccounts) 个，占已封号的 \(cemeteryPct(cm.earlyPct))" : "没有"
        let used = cm.bannedAccounts - cm.unknownAccounts > 1
            ? "被封前用了多久：中位数 \(span(Double(mid)))，最短 \(span(Double(lo)))，最长 \(span(Double(hi)))"
            : "被封前用了 \(span(Double(mid)))"
        return (head, cm.unknownAccounts > 0 ? "\(used)；另有 \(cm.unknownAccounts) 个没有使用记录，不算在内" : used)
    }

    /// 「封号前的折合金额」那一格；折合金额关着、没有账号被封时没有
    static func cemeteryCost(_ cm: CemeteryStats) -> (String, String)? {
        guard cm.bannedAccounts > 0, let usd = cm.bannedUSD else { return nil }
        guard let each = cm.bannedAverageUSD, let n = cm.bannedRequests, n > 0 else { return (money(usd), "没有用量记录") }
        return (money(usd), "平均每个 \(money(each)) · 共 \(grouped(n)) 次请求")
    }

    // 最上面那张夜景：坡是存活率，碑是已封号的，灯是没被封的
    static let cemeteryRateLabel = "存活率"
    static let cemeterySpanLabel = "用满"
    static let cemeteryStoneLabel = "已封号，碑越大花得越多"
    static let cemeteryLanternLabel = "在用"
    static let cemeteryGoneLabel = "已移出或删除"
    static let cemeteryLifeHelp = "五格是 48 小时内、2～7 天、7～14 天、14～30 天、30 天以上"

    /// 刻在碑上的、分组对比里的：几天（不到一天的写几小时），不写零头
    static func cemeteryShortSpan(_ secs: Int) -> String {
        secs >= 86400 ? "\(secs / 86400) 天" : secs >= 3600 ? "\(secs / 3600) 小时" : "\(max(secs / 60, 1)) 分钟"
    }

    /// 指着坡上的一处：用满多久、还剩百分之几
    static func cemeteryReading(secs: Double, pct: Double) -> (String, String) {
        ("用满 " + cemeteryShortSpan(Int(secs)), "存活率 " + cemeteryPct((pct * 10).rounded() / 10))
    }

    /// 指着一块碑、一盏灯：名字下面的两行。套餐、来源（没标的不写），用了多久、花了多少
    static func cemeteryPointed(_ t: StateCemetery.TombItem) -> [String] {
        let kind = t.status == .banned ? "" : cemeteryGoneLabel
        return pointed([kind, t.plan, cemeterySourceName(t.source)], [t.lifespanSecs.map { "用了 " + span(Double($0)) } ?? cemeteryNoUse, spent(t.usd, t.requests)])
    }

    static func cemeteryPointed(_ a: StateCemetery.ActiveAccount) -> [String] {
        pointed([cemeteryLanternLabel, a.plan, cemeterySourceName(a.source)], [a.ageSecs.map { "已用 " + span(Double($0)) } ?? cemeteryNoUse, spent(a.usd, a.requests)])
    }

    private static func pointed(_ lines: [String]...) -> [String] {
        lines.map { $0.filter { !$0.isEmpty }.joined(separator: " · ") }.filter { !$0.isEmpty }
    }

    private static func spent(_ usd: Double?, _ requests: Int?) -> String {
        guard let usd, let requests, requests > 0 else { return "" }
        return money(usd)
    }

    /// 读屏念的：几个账号、四处的存活率
    static func cemeterySceneLabel(_ cm: CemeteryStats) -> String {
        "\(cemeteryAccounts(cm).0)。存活率：" + cemeteryRates(cm).map { "\($0.0) \($0.1)" }.joined(separator: "，")
    }

    // 分组对比、标记套餐和来源（`cca risk mark`）
    static let cemeteryCompare = "分组对比"
    static let cemeteryAll = "看全部账号"
    static let cemeteryOnlyUnmarked = "只看没标记的"
    static let cemeteryNoSource = "哪些是自养的、哪些是外采的，要你自己标：在下面每个账号的「标记来源」里选。标上以后，这里会比出哪种用得更久。"
    static let cemeteryClearMark = "清掉标记"
    /// 指着「属于哪个 Team」说的
    static let cemeteryTeamHelp = "选了以后，封号记录、套餐和来源会同步给这个 Team 的设备"

    static func cemeteryAxisLabel(_ axis: CemeteryAxis) -> String { axis == .plan ? "按套餐" : "按来源" }

    /// 还没标的写在按钮上的
    static func cemeteryMarkLabel(_ item: CemeteryMarkItem) -> String {
        switch item {
        case .plan: return "标记套餐"
        case .source: return "标记来源"
        case .team: return "属于哪个 Team"
        }
    }

    /// 已封号的里有几个不知道来自哪个 Team（`StateCemetery.teamless`）
    static func cemeteryTeamless(_ n: Int) -> String {
        "有 \(n) 个不知道来自哪个 Team，封号记录和标记只留在这台 Mac 上。选好「属于哪个 Team」，就会同步给那个 Team 的设备。"
    }

    /// 一组的叫法（`plan_group`、`source`；空的、认不出的是没标记）
    static func cemeteryGroupName(_ axis: CemeteryAxis, _ id: String) -> String {
        switch (axis, id) {
        case (.plan, "pro"): return "Pro"
        case (.plan, "max"): return "Max"
        case (.plan, "ultra"): return "Ultra"
        case (.plan, "other"): return "其他套餐"
        case (.source, "own"): return "自养"
        case (.source, "bought"): return "外采"
        default: return "没标记"
        }
    }

    /// 自养、外采；没标过是空的
    static func cemeterySourceName(_ s: CemeterySource) -> String { s == .unknown || !s.isKnown ? "" : cemeteryGroupName(.source, s.rawValue) }

    /// 一组有几个账号：“2 个在用 · 3 个已封号”
    static func cemeteryGroupCounts(_ s: CemeteryStats) -> String {
        let all = [(s.activeAccounts, "在用"), (s.bannedAccounts, "已封号"), (s.retiredAccounts, "已移出或删除")]
        return s.totalAccounts == 0 ? "还没有账号" : all.filter { $0.0 > 0 }.map { "\($0.0) 个\($0.1)" }.joined(separator: " · ")
    }

    static let cemeteryNoneBanned = "还没有账号被封"

    /// 一组的两行小字：(说的是什么, 多少)；还没有账号被封的没有，写 `cemeteryNoneBanned`
    static func cemeteryGroupFacts(_ s: CemeteryStats) -> [(String, String)] {
        guard s.bannedAccounts > 0 else { return [] }
        return [(s.bannedAccounts - s.unknownAccounts > 1 ? "被封前用了（中位数）" : "被封前用了", s.medianLifespanSecs.map(cemeteryShortSpan) ?? "—")]
            + (s.bannedUSD == nil ? [] : [("平均每个花了", s.bannedAverageUSD.map { money($0) } ?? "—")])
    }

    /// 读屏念的一组：几个账号、四处的存活率、被封前用了多久、花了多少
    static func cemeteryGroupLabel(_ s: CemeteryStats) -> String {
        ([cemeteryGroupCounts(s), "存活率"] + cemeteryRates(s).map { "\($0.0) \($0.1)" } + cemeteryGroupFacts(s).map { "\($0.0) \($0.1)" }).joined(separator: "，")
    }

    /// 还有几个没标的
    static func cemeteryUnmarked(_ axis: CemeteryAxis, _ n: Int) -> String {
        "还有 \(n) 个账号\(axis == .plan ? "看不出是什么套餐" : "没标来源")，标上以后对比才准。"
    }

    static func cemeterySortLabel(_ order: CemeterySortOrder) -> String {
        switch order {
        case .recent: return "最近封号"
        case .shortest: return "用得最短"
        case .longest: return "用得最长"
        case .usd: return "金额最高"
        }
    }

    /// 在用的一行：“已用 5 天 3 小时 · 从 12 月 1 日开始”；used 是 false 时不写用了多久（旁边另写着）：“从 12 月 1 日开始用”
    static func cemeteryActive(_ a: StateCemetery.ActiveAccount, now: Double, used: Bool = true, calendar: Calendar = .current) -> String {
        guard let age = a.ageSecs else { return cemeteryNoUse }
        let since = a.bornEpoch.map { "从 \(dayText($0, now: now, calendar: calendar))开始" } ?? ""
        if !used { return since.isEmpty ? "已用 " + span(Double(age)) : since + "用" }
        return "已用 " + span(Double(age)) + (since.isEmpty ? "" : " · " + since)
    }

    /// 给已移出或删除的补标记时问的那句下面说的：按哪天算、只算进统计
    static func cemeteryMarkDetail(_ t: StateCemetery.TombItem, now: Double, calendar: Calendar = .current) -> String {
        let when = t.endEpoch.map { "封号时间按最后一次使用（\(dayText($0, now: now, calendar: calendar))）算" } ?? "它没有使用记录，算不出用了多久"
        return when + "。只算进「Claude 墓碑」的统计，不影响其他账号。"
    }

    /// 已封号、已移出或删除的一行：“用了 3 天 4 小时 · 12 月 1 日到 12 月 4 日 · 节点 US-A · 为什么”；used 是 false 时不写用了多久（旁边另写着）
    static func cemeteryGone(_ t: StateCemetery.TombItem, now: Double, used: Bool = true, calendar: Calendar = .current) -> String {
        var parts = t.lifespanSecs == nil ? [cemeteryNoUse] : used ? ["用了 " + span(Double(t.lifespanSecs ?? 0))] : []
        let day = { (at: Double) in dayText(at, now: now, calendar: calendar) }
        switch (t.bornEpoch.map(day), t.endEpoch.map(day)) {
        case let (born?, end?): parts.append(born == end ? end : "\(born)到 \(end)")
        case let (nil, end?): parts.append(t.status == .banned ? "\(end)标记" : end)
        default: break
        }
        if !t.nodes.isEmpty { parts.append("节点 " + t.nodes.joined(separator: "、")) }
        if !t.reason.isEmpty { parts.append(t.reason) }
        return parts.joined(separator: " · ")
    }
}
