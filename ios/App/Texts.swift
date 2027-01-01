import CcaRemoteKit
import Foundation

/// 界面上的文字：说法照 Mac App（macos/Sources/CcaKit/Model/Texts.swift 的「远程会话」那一段）：照实说、不用比喻，简短，
/// 用常见 App 的说法（未登录、无法连接、已断开）；套餐、产品名这些专有名词照原来的英文（Pro、Max、Team、API key）
enum Texts {
    static func nonEmpty(_ s: String?) -> String? {
        guard let s, !s.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        return s
    }

    /// 别的机器上的程序写的一行字（终端的标题）显示之前：控制字符、看不见的排版字符去掉，截短（CcaRemoteKit 的 plainLine：
    /// 通知扩展弹推来的通知也用它）
    static func plainLine(_ s: String, max: Int) -> String {
        CcaRemoteKit.plainLine(s, max: max)
    }

    /// 会话里跑的是哪个程序（Mac App 的 cliProduct：终端里的 harness，Claude Code、Codex、Antigravity）；说账号、额度、套餐用 toolName 的模型名
    static func cliProduct(_ tool: String) -> String? {
        switch tool {
        case "claude": return "Claude Code"
        case "codex": return "Codex"
        case "agy": return "Antigravity"
        case "": return nil
        default: return tool
        }
    }

    /// 一个会话的名字：「Claude Code · 工作」
    static func sessionTitle(_ s: SessionInfo) -> String {
        [cliProduct(s.tool), nonEmpty(s.name)].compactMap { $0 }.joined(separator: " · ")
    }

    /// 说明里什么都没写的：会话编号的前 8 位（和 Mac App 的 short 一样）
    static func sessionTitle(_ s: RemoteSession) -> String {
        nonEmpty(sessionTitle(s.info)) ?? String(s.sid.prefix(8))
    }

    /// 会话叫什么（Mac App 的 remoteName）：起了别名的是别名，没起的是 sessionTitle（程序 · 账号，都没有的是编号的前 8 位）
    static func sessionName(_ s: RemoteSession) -> String {
        nonEmpty(s.info.alias) ?? sessionTitle(s)
    }

    /// 起了别名的会话名字后面再写的那一截：是哪个程序、哪个账号（Mac App 列表里别名后面灰着的那一段）；没起别名的是 nil
    static func sessionAside(_ s: RemoteSession) -> String? {
        nonEmpty(s.info.alias) == nil ? nil : nonEmpty(sessionTitle(s.info))
    }

    /// 终端标题下面那一行（和 Mac App 终端上面那一行一样）：哪台电脑、哪个 Team、文件夹、会话的内容简介（三种工具一样：TerminalSession.topic）；
    /// 演示模式时最前面写着「演示模式」（终端那一页的标题是自己画的，demoSubtitle 不管用）。起了别名的（标题写的是别名）先写是哪个程序、哪个账号
    @MainActor
    static func terminalPlace(_ t: TerminalSession, demo: Bool) -> String {
        [demo ? "演示模式" : nil, sessionAside(t.session), t.peer.name, t.peer.team.map { "「\($0)」" }, nonEmpty(t.session.info.cwd), nonEmpty(t.topic)]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// 会话的第二行：「~/srv/api · 已运行 2 小时 · 另有 1 处接入」
    /// 会话的第二行：「~/srv/api · 已运行 2 小时 · 本次 $1.25 · 另有 1 处接入」（Mac App 的 remoteDetail）。cents 是这次花了多少
    /// （AppModel.sessionCents：那台电脑放上来的账号的状态里记着的），不知道是 nil
    static func sessionDetail(_ s: RemoteSession, now: Double, cents: Int? = nil) -> String {
        var parts: [String] = []
        if let d = nonEmpty(s.info.cwd) { parts.append(d) }
        if s.info.since > 0 { parts.append("已运行 " + span(now - s.info.since)) }
        if let cents { parts.append("本次 " + money(cents: cents)) }
        if s.viewers > 0 { parts.append("另有 \(s.viewers) 处接入") }
        return parts.joined(separator: " · ")
    }

    static func span(_ seconds: Double) -> String {
        let m = Int(max(seconds, 0) / 60)
        if m < 1 { return "不到 1 分钟" }
        if m < 60 { return "\(m) 分钟" }
        let h = m / 60, mm = m % 60
        if h < 24 { return mm > 0 ? "\(h) 小时 \(mm) 分" : "\(h) 小时" }
        let d = h / 24, hh = h % 24
        return hh > 0 ? "\(d) 天 \(hh) 小时" : "\(d) 天"
    }

    static func agoPhrase(_ seconds: Double) -> String {
        let m = Int(max(seconds, 0) / 60)
        if seconds < 60 { return "刚刚" }
        if m < 60 { return "\(m) 分钟前" }
        if m < 1440 { return "\(m / 60) 小时前" }
        return "\(m / 1440) 天前"
    }

    /// 配对过的电脑的第三行：「cca 3.8.0（有新版本 3.8.1）· 只看」，私有版「cca 3.8.13.1 · 私有版 · 只看」（Mac App 侧栏底下那一行的说法）
    /// （那台电脑放上来的；旧版的 cca 不放版本、权限，是 nil）
    static func peerHost(_ st: HostStatus?) -> String? {
        guard let st else { return nil }
        var parts: [String] = []
        if let v = st.ccaVersion {
            parts.append("cca " + v + (st.update.map { $0.contains("-beta.") ? "（有新的测试版 \($0)）" : "（有新版本 \($0)）" } ?? ""))
            if isPrivateVersion(v) { parts.append("私有版") }
        }
        if st.allow == "view" { parts.append("只看") } else if st.allow == "control" { parts.append("可以操作") }
        if st.manage { parts.append("可以远程管理") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// 配对过的电脑那一行下面：这台手机现在经服务器的哪个入口连它（请求走的那个，还没记过就看远程会话的连接走的）；直接连着的不说
    static func peerEntry(_ p: ServerPaths) -> String? {
        guard let v = p.api ?? p.relay else { return nil }
        return "这台手机现在经入口 \(v) 连接服务器"
    }

    /// 配对过的电脑的第二行（时间照 Mac App 的 remotePeerDetail 写：今天的只写钟点，昨天、周几、再早的写日期）：「昨天 09:12 配对 · 示例 Team」
    static func peerDetail(_ p: Peer, now: Double) -> String {
        [pastTime(p.at, now: now) + " 配对", p.team].compactMap { $0 }.joined(separator: " · ")
    }

    // MARK: 账号（说法照 Mac App 的总览、账号页：macos/Sources/CcaKit/Model/Texts.swift，照实说、不用比喻）

    static func percent(_ p: Double) -> String { GlanceText.percent(p) }

    /// 重置时间：一天以内写还有多久（2 小时 13 分后重置），再远写星期几、几点（周二 09:00 重置）
    static func resetText(epoch: Double, now: Double) -> String {
        if epoch <= now { return "已重置" }
        if epoch - now < 86400 { return span(epoch - now) + "后重置" }
        return UsageText.weekdayTime(epoch) + " 重置"
    }

    /// “11 月 3 日”（不是今年的带年份：“2025 年 10 月 3 日”）
    static func dayText(_ epoch: Double, now: Double) -> String {
        let cal = Calendar.current
        let c = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: epoch))
        let year = cal.component(.year, from: Date(timeIntervalSince1970: now))
        let day = "\(c.month ?? 0) 月 \(c.day ?? 0) 日"
        return c.year == year ? day : "\(c.year ?? 0) 年 " + day
    }

    /// 什么时候过期（重置额度的机会）：“11 月 20 日过期”，一天以内写还有多久（“5 小时 3 分后过期”）
    static func expiryText(epoch: Double, now: Double) -> String {
        if epoch <= now { return "已过期" }
        if epoch - now < 86400 { return span(epoch - now) + "后过期" }
        return dayText(epoch, now: now) + "过期"
    }

    /// 还能重置几次额度（Codex）：「还能重置额度 2 次 · 最早一次 11 月 24 日过期」（只有一次时不说最早）
    static func resetCredits(_ rc: ResetCredits, now: Double) -> String {
        let n = rc.availableCount ?? 0
        var s = "还能重置额度 \(n) 次"
        if n > 0, let e = rc.nextExpiresEpoch { s += " · " + (n > 1 ? "最早一次 " : "") + expiryText(epoch: e, now: now) }
        return s
    }

    /// 分模型的每周额度下面那句话（Mac App 的 Texts.modelShare）：「Fable 最多可用本周额度的 50%，已用 9%」；它那份用完了：
    /// 「Fable 的额度已用完，其他模型还能用本周剩余的 49%」；cca 没认出份额时只说它单独计算额度
    static func modelShare(_ m: ModelWindow, weekly: UsageWindow?) -> String {
        let name = nonEmpty(m.name) ?? "这个模型"
        guard let allowance = m.allowancePercentOfWeekly else { return "\(name) 单独计算额度" }
        if !m.window.reset, (m.window.utilization ?? 0) >= 100 {
            let left = weekly.flatMap { w in w.reset ? nil : w.utilization.map { 100 - $0.rounded() } }
            return "\(name) 的额度已用完" + (left.flatMap { $0 > 0 ? "，其他模型还能用本周剩余的 \(percent($0))" : nil } ?? "")
        }
        return "\(name) 最多可用本周额度的 \(percent(allowance))" + (m.usedPercentOfWeekly.map { "，已用 \(percent($0))" } ?? "")
    }

    /// 建议先用（cca 给的 use_first）：「本周额度还剩 59%，明天 19:55 重置，建议先用这个账号」
    static func useFirst(_ f: UseFirst, now: Double) -> String {
        let when = UsageText.backTime(epoch: f.untilEpoch, now: now, today: "今天 ")
        return "本周额度还剩 \(f.leftPercent)%，\(when) 重置，建议先用这个账号"
    }

    /// 读屏念的套餐：“Ultra 套餐”。套餐照 cca 给的原名（Pro、Max、Plus……），档位不起中文的叫法：界面上靠徽记的样子区分
    static func planName(_ plan: String) -> String {
        "\(plan) 套餐"
    }

    /// 查用量没成的原因码（PROTOCOL 3.1 的 error_code）→ 一句话（和 Mac App 的 Texts.usageError 一样）
    static func usageError(_ code: String) -> String {
        switch code {
        case "login": return "未登录"
        case "mismatch": return "登录的不是这个账号"
        case "noclient": return "没有安装对应的命令"
        case "route": return "没有可用的出口"
        case "port": return "端口无法连接"
        case "region": return "出口位于不支持的地区"
        case "trace": return "无法检测出口"
        case "unsupported": return "当前版本不支持查询用量"
        case "timeout": return "查询超时"
        case "nolimits": return "未获取到用量数据"
        case "auth": return "登录已失效"
        default: return "查询失败"
        }
    }

    /// 用量是什么时候、在哪查的（账号页「用量」那一节，和 Mac App 的 Texts.usageFreshness 一样）：10 分钟内查到的写「3 分钟前查询」，否则
    /// 「缓存，2 小时前更新」；同一个 Team 里别的设备查到、同步过来的「3 分钟前在 mini 上查询」；过时了的前面加一句「数据已经过时」
    static func freshness(_ u: AccountUsage, now: Double) -> (text: String, fresh: Bool) {
        let ago = u.fetchedEpoch.map { agoPhrase(now - $0) }, fresh = u.isFresh(now: now)
        if let by = u.by { return ((u.stale ? "数据已经过时，" : "") + "\(ago ?? "")在 \(by) 上查询", fresh) }
        if fresh { return ((ago ?? "刚刚") + "查询", true) }
        return ((u.stale ? "数据已经过时" : "缓存") + (ago.map { "，\($0)更新" } ?? ""), false)
    }

    /// 那台电脑上没登录的 Team 账号，还没有用量时：接在原因后面（Mac App 的 Texts.usageWillSync）
    static let usageWillSync = "；Team 里别的设备查询后会显示在这里。"
    /// 「刷新用量」读屏念的说明：那台电脑上没登录它，从 Team 拿别的设备查到的（Mac App 的 Texts.usageFromTeamHelp）
    static let usageFromTeamHint = "请电脑从 Team 获取别的设备最近查到的用量"

    /// 一个账号的那句话（Mac App 的 Texts.mood）：在用时有问题，问题跟在后面（「在用 · 额度已用完，16:00 恢复」）
    static func mood(_ m: AccountMood, now: Double, brief: Bool = true) -> String {
        let problem = m.trouble.map { trouble($0, now: now, brief: brief) }
        if m.busy { return "在用" + (problem.map { " · " + $0 } ?? "") }
        return problem ?? "空闲"
    }

    static func trouble(_ t: AccountTrouble, now: Double, brief: Bool = true) -> String {
        switch t {
        case .loggedOut: return "未登录"
        case .wrongAccount: return "登录的不是这个账号"
        case .expired: return brief ? "登录已失效" : "登录已失效，请在电脑上重新登录"
        case .portClosed: return "端口无法连接"
        case .wrongNode: return "节点选错了"
        case .exit(let r, let region): return healthResult(r, region: region)
        case .usedUp(let until): return "额度已用完" + (until.map { "，" + UsageText.backAt(epoch: $0, now: now) } ?? "")
        }
    }

    /// 出口检测的结果（Mac App 的 Texts.healthResult）
    static func healthResult(_ r: String, region: String?) -> String {
        switch r {
        case "ok": return "出口正常"
        case "low_purity": return "纯净度偏低"
        case "restricted": return nonEmpty(region).map { "出口位于不支持的地区（\($0)）" } ?? "出口位于不支持的地区"
        case "no_exit": return "无法获取出口 IP"
        case "no_score": return "检测网站未给出评分"
        case "port_closed": return "端口无法连接"
        case "api_ok": return "接口连接正常"
        case "api_unreachable": return "接口无法连接"
        default: return "检测结果未知"
        }
    }

    /// DNS / WebRTC 的泄露检测（Mac App 的 Texts.leak）
    static func leak(_ s: String?, what: String) -> String {
        switch s {
        case "ok"?: return "\(what) 正常"
        case "leak"?: return "\(what) 有泄露风险"
        case "note"?: return "\(what) 有提示"
        case "failed"?: return "\(what) 检测失败"
        case nil: return "\(what) 未检测"
        default: return "\(what) 未知"
        }
    }

    /// 头条之外的小事（卡片右上角的标记），照 Diagnosis 的先后（Mac App 的 Texts.flags）
    static func flags(_ fs: [AccountFlag], tool: String) -> [String] {
        fs.map { f in
            switch f {
            case .nearLimit: return "额度即将用完"
            case .noApp: return "未安装 " + appLabel(tool)
            case .lowPurity: return "出口 IP 的纯净度偏低"
            case .leak: return "DNS 或 WebRTC 可能泄露"
            case .neverChecked: return "尚未检测出口"
            }
        }
    }

    /// Claude Code 记下的套餐过时了（Mac App 的 Texts.outdatedLoginPlan）
    static func outdatedLoginPlan(_ old: String, current: String) -> String {
        "Claude Code 记录的套餐仍是 \(old)" + (nonEmpty(current).map { "，账号现在是 \($0)" } ?? "")
    }

    /// 那台电脑上为什么用不了（Mac App 的 Texts.canWhy 里手机上说的那两样：没装桌面 App、没装这个工具的命令）
    static func canWhy(_ code: String, tool: String) -> String {
        switch code {
        case "app_missing": return "那台电脑上未安装 " + appLabel(tool)
        case "tool_missing": return "那台电脑上未安装 \(tool.isEmpty || tool == "claude" ? "claude" : tool) 命令"
        default: return "那台电脑上暂不可用"
        }
    }

    /// 按 Team 筛的一项（Mac App 的 Texts.teamFilter）
    static func teamPick(_ p: AccountShelf.TeamPick) -> String {
        switch p {
        case .all: return "全部账号"
        case .team(let name): return name
        case .outside: return "不在 Team 里的"
        }
    }

    /// 那台电脑上 cca 报的问题（Mac App 页顶的提示条，说法照它：账号表校验不过、共享设置里有会盖掉账号代理 / 接口 / 凭证的项、
    /// 文件读不了、后台刷新用量要同意 / 没查成、内置代理停了）。账号表校验的说明、失败的原因里有账号表的键、路径，电脑不放上来；
    /// 改要在电脑上改（写上命令、点哪个）
    static func hostProblem(_ p: HostProblem) -> String {
        let product = p.tool.map { toolName($0) }
        let lead = product.map { $0 + "：" } ?? ""
        switch p.code {
        case "table_invalid":
            guard let product else { return "账号表有错误" }
            return "\(product) 的账号表校验未通过：启动账号会失败。请在电脑上编辑账号表（\(commandPrefix(p.tool ?? "")) edit）。"
        case "settings_problems":
            return "\(p.tool.flatMap { cliProduct($0) } ?? "cca") 的共享设置中有会覆盖账号代理、接口或凭证的项" + (p.items.isEmpty ? "" : "（" + p.items.joined(separator: "、") + "）")
                + "。启动账号前 cca 会检查，可能需要先在电脑的终端中处理。"
        case "config_unreadable": return lead + "无法读取 cca 的设置"
        case "table_unreadable": return lead + "无法读取账号表"
        case "account_unreadable": return lead + "无法读取账号的登录状态（按未登录处理）"
        case "usage_consent": return "刷新 \(product ?? "cca") 的用量需要你的同意：请在电脑上的 cca App 里点「现在刷新」。"
        case "usage_failed": return "后台刷新 \(product ?? "cca") 的用量失败：可以在电脑上的 cca App 里点「重试」查看原因。"
        case "core_down": return "内置代理停了，稍后自动重启。"
        case "update_token":
            return "私有版收不到更新：GitHub 不认那台电脑存着的令牌（过期了、被撤销了，或者没有读私有仓库的权限），或者还没有令牌。"
                + "请在电脑上的 cca App 的设置里点「重新输入令牌…」（或在终端运行 cca update private --token）；也可以在那里换回公开版。"
        default: return lead + "cca 报告了一个问题"
        }
    }

    /// 那台电脑上的 cca 有新版本（Mac App 页顶的 UpdateBanner：「cca 有新版本 X」「cca 有新的测试版 X」「cca 有新的私有版 X」）：更新要在电脑上做。
    /// 电脑只放同一种的（私有版上只说私有版的，status.rs 的 update_in）
    static func hostUpdate(_ v: String) -> String {
        let beta = v.contains("-beta.")
        return (isPrivateVersion(v) ? "cca 有新的私有版 \(v)" : beta ? "cca 有新的测试版 \(v)" : "cca 有新版本 \(v)")
            + "：请在电脑上的 cca App 里点「更新并重新打开」（或在终端运行 cca update\(beta ? " " + v : "")）。"
    }

    /// 私有版的版本号（私有仓库的发布，多一段编号：3.8.13.1、3.8.14-beta.1.1；PROTOCOL 5.1）。版本号是那台电脑上的 cca 核对过的，这里只看样子
    static func isPrivateVersion(_ v: String) -> Bool {
        let parts = v.components(separatedBy: "-beta.")
        return parts.count == 2 ? parts[1].contains(".") : parts[0].split(separator: ".").count == 4
    }

    /// 账号是哪个工具的：「账号」页上面的工具切换、页头那一句（和 Mac App 侧栏的工具切换一样叫法：Claude、ChatGPT、Gemini）
    /// 工具的叫法（小组件也用：在 ios/Glance 的 GlanceText 里）
    static func toolName(_ tool: String) -> String { GlanceText.toolName(tool) }

    /// 「账号」页顶上那一行（Mac App 的 officeSummary）：列着的这些账号（这个工具的，筛着套餐时只算这个套餐的）
    /// 「4 个 Claude 账号 · 1 个在用 · 2 个空闲 · 1 个登录失效」（0 的不写）
    static func census(_ c: AccountCensus, tool: String) -> String {
        if c.total == 0 { return "还没有账号" }
        let rest = [(c.working, "在用"), (c.idle, "空闲"), (c.resting, "额度用完"), (c.absent, "未登录"), (c.wrongPerson, "账号不符"),
                    (c.expired, "登录失效"), (c.unwell, "有问题")]
        return (["\(c.total) 个 \(toolName(tool)) 账号"] + rest.filter { $0.0 > 0 }.map { "\($0.0) 个\($0.1)" }).joined(separator: " · ")
    }

    /// 「总览」一台电脑下面那一句：它放上来的这个工具（这个套餐）的账号里，有几个在别的电脑下面列着（几台电脑上的同一个账号只列一次，
    /// Pages.overview）；only：这台电脑下面一个也没列
    static func accountsElsewhere(_ n: Int, only: Bool) -> String {
        (only ? "这台电脑上的 \(n) 个账号" : "另有 \(n) 个账号") + "已在其他电脑下显示（几台电脑上的同一个账号只显示一次）"
    }

    /// 在那台电脑上用这个账号开一个会话的命令
    static func launchCommand(_ a: AccountStatus) -> String {
        commandPrefix(a.tool) + " " + shellWord("@" + (nonEmpty(a.name) ?? "账号"))
    }

    /// 在那台电脑上登录、重新登录这个账号的命令（Mac App 的「登录…」「重新登录…」在终端里跑的就是它；cca login 认别名）
    static func loginCommand(_ a: AccountStatus) -> String {
        commandPrefix(a.tool) + " login " + shellWord(nonEmpty(a.name) ?? "账号")
    }

    /// 在那台电脑上检测这个账号的出口的命令（Mac App 的「检测出口」「检测连接」跑的就是它）
    static func checkCommand(_ a: AccountStatus) -> String {
        commandPrefix(a.tool) + " check " + shellWord(nonEmpty(a.name) ?? "账号")
    }

    private static func commandPrefix(_ tool: String) -> String {
        tool == "codex" ? "cca codex" : tool == "agy" ? "cca agy" : "cca"
    }

    /// 命令里的一个词：带空格、引号这些 shell 认的字符的加上单引号
    private static func shellWord(_ s: String) -> String {
        let special = CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "'\"\\$`!&|;<>()*?[]{}#~"))
        guard s.unicodeScalars.contains(where: special.contains) else { return s }
        return "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    // MARK: 每周用量（cca 给的 usage_weeks，说法和 Mac App 的一样）

    /// 「8 周平均用了 63% · 2 周用完 · 3 周不到一半」；一周都还没过完时是 nil
    static func weeksSummary(_ s: UsageWeeksSummary) -> String? {
        guard s.weeks > 0, let avg = s.averagePercent else { return nil }
        let head = s.weeks == 1 ? "1 周用了 \(avg)%" : "\(s.weeks) 周平均用了 \(avg)%"
        let notes = (s.maxed > 0 ? ["\(s.maxed) 周用完"] : []) + (s.underHalf > 0 ? ["\(s.underHalf) 周不到一半"] : [])
        return ([head] + notes).joined(separator: " · ")
    }

    /// 一周的细节（点了那根柱子、读屏）：「11 月 6 日–13 日：用了 87%，期间重置过 1 次」；还没过完的这一周：「本周已用 20%，周四 10:00 重置」
    static func weekDetail(_ w: UsageWeek, now: Double) -> String {
        let resets = w.resets > 0 ? "期间重置过 \(w.resets) 次" : nil
        if w.current {
            return "本周已用 \(percent(w.usedPercent))" + (resets.map { "（\($0)）" } ?? "") + "，" + resetText(epoch: w.endEpoch, now: now)
        }
        return weekRange(w, now: now) + "：用了 \(percent(w.usedPercent))" + (resets.map { "，" + $0 } ?? "")
            + (w.partial ? "；最后一天没有数据，实际可能更多" : "")
    }

    /// 「11 月 6 日–13 日」、「10 月 30 日–11 月 6 日」
    static func weekRange(_ w: UsageWeek, now: Double) -> String {
        let cal = Calendar.current
        let a = cal.dateComponents([.year, .month], from: Date(timeIntervalSince1970: w.startEpoch))
        let b = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: w.endEpoch))
        let start = dayText(w.startEpoch, now: now)
        if a.year == b.year && a.month == b.month { return start + "–\(b.day ?? 0) 日" }
        return start + "–" + dayText(w.endEpoch, now: now)
    }

    /// 柱子下面的日期：这一周从哪天开始（「11/6」）；还没过完的写「本周」
    static func weekLabel(_ w: UsageWeek) -> String {
        if w.current { return "本周" }
        let c = Calendar.current.dateComponents([.month, .day], from: Date(timeIntervalSince1970: w.startEpoch))
        return "\(c.month ?? 0)/\(c.day ?? 0)"
    }

    /// 「从 11 月 11 日开始记录」
    static func weeksSince(_ epoch: Double, now: Double) -> String {
        "从 " + dayText(epoch, now: now) + "开始记录"
    }

    // MARK: 出了什么事

    /// 配对没成：RemoteFailure 的 code → 一句话。share：打开的是别人共享会话的链接
    static func pairFailure(_ code: String, share: Bool = false) -> String {
        if share { return openShareFailure(code) }
        switch code {
        case "pin": return "服务器证书与二维码不符，可能连到了其他服务器。请换个网络重新扫码；如果仍然不行，请联系服务器的管理员。"
        case "unreachable": return "无法连接服务器。请检查网络后重新扫码。"
        case "no_pairing": return "二维码已使用或已过期。请在电脑上重新点「和手机配对…」，扫描新的二维码。"
        case "no_answer": return "电脑无响应。请确认电脑上的配对窗口仍然开着，然后重新点「和手机配对…」并扫码。"
        case "bad_peer": return "验证失败，未完成配对。请重新扫码。"
        case "rate", "busy": return "服务器繁忙，请稍后再试。"
        case "clock": return "手机时间与服务器相差太多。请在「设置」→「通用」→「日期与时间」中打开「自动设置」。"
        case "edges": return "配对的设备已达上限（每台最多 16 个）。请先在电脑上取消不用的配对。"
        case "mismatch": return "两端的配对信息不一致，未完成配对。请在电脑上重新点「和手机配对…」并扫码。"
        case "full": return "服务器存储已满，请联系服务器的管理员。"
        default: return "配对失败（\(code)），请重新扫码。"
        }
    }

    /// 共享的链接没能打开：一个链接只能用一次，失败了大多要请对方再给一个
    private static func openShareFailure(_ code: String) -> String {
        switch code {
        case "pin": return "服务器证书与链接里的不符，可能连到了其他服务器。请换个网络再试；如果仍然不行，请让对方联系服务器的管理员。"
        case "unreachable": return "无法连接服务器。请检查网络后重新扫码。"
        case "no_pairing": return "链接已使用或已过期（10 分钟内有效，只能一台设备打开）。请让对方再给一个。"
        case "no_answer": return "对方的电脑无响应。请让对方再给一个链接。"
        case "bad_peer", "mismatch": return "验证失败，没有打开。请让对方再给一个链接。"
        case "shares": return "对方共享的已达上限。请让对方先停止几个，再给一个链接。"
        case "their_shares": return "共享给这台手机的会话已达上限。请先去掉几个不看的，再让对方给一个链接。"
        case "full": return "服务器存储已满，请让对方联系服务器的管理员。"
        case "rate", "busy", "clock": return pairFailure(code)
        default: return "没能打开（\(code)）。请让对方再给一个链接。"
        }
    }

    /// 没列出会话：一台电脑所在的服务器没问到
    static func listFailure(_ code: String) -> String {
        switch code {
        case "pin": return "服务器证书与配对时的不一致"
        case "unreachable": return "无法连接服务器"
        case "denied", "unknown_device": return "服务器不再识别这台手机，配对可能已取消"
        case "no_key": return "手机上缺少这个配对的密钥，请重新配对"
        case "rate", "busy": return "服务器繁忙"
        case "clock": return "手机时间与服务器相差太多"
        case "old_server": return "对方的服务器版本太旧，看不了共享的会话"
        default: return "查询失败（\(code)）"
        }
    }

    /// 没改成名（RemoteClient.rename 的 RemoteFailure）：等不到回话多半是电脑上的 cca 还是旧版、会话刚结束
    static func renameFailure(_ code: String) -> String {
        switch code {
        case "timeout": return "电脑没有回应。会话可能刚结束，或电脑上的 cca 需要更新到最新版"
        case "bad_ask": return "别名太长了"
        case "cancelled": return "已取消等待"
        case "pin", "unreachable", "denied", "unknown_device", "no_key", "rate", "busy", "clock": return listFailure(code)
        default: return closed(code)
        }
    }

    /// 图片没贴上（ImagePaste：这一头没送出去的、宿主说没贴上的），和电脑上 cca remote attach 弹的那一条说法一样
    static func pasteFailure(_ r: ImagePaste) -> String {
        switch r {
        case .pasted: return "已贴上图片"
        case .big: return "图片太大了（最大 10 MB）"
        case .kind: return "只能贴 PNG、JPEG、GIF、WebP 的图片"
        case .tool: return "这个会话里的程序不收图片"
        case .save: return "那台机器上存不下这张图片"
        case .offline: return "这个终端现在贴不了图片"
        }
    }

    /// 结束会话之前问的那一句的说明
    static func endSessionWarning(_ s: RemoteSession) -> String {
        let what = cliProduct(s.info.tool).map { "电脑上的 \($0) 会被关掉" } ?? "电脑上的这个程序会被关掉"
        // 多账号协作：结束领队就是结束整个协作（cca 结束它的全部队员），队员的改动都留着
        let swarm = s.info.swarm.map {
            $0.worker ? "它是多账号协作的队员：它的 worktree、分支和对话都留着，领队会看到它结束了。"
                : "它是多账号协作的领队：队员会一起结束，它们的 worktree、分支和对话都留着。"
        } ?? ""
        return what + "，和关掉它的终端一样；没有保存的内容会丢失。" + swarm
    }

    // MARK: 多账号协作（说法照 Mac App 的 swarmTurn、swarmTurnHelp、swarmSummary）

    /// 队员这一轮怎么样了（会话那一行里的标签）；宿主没说的（旧版的）、认不出的当在干活
    static func swarmTurn(_ t: SwarmTurn?) -> String {
        switch t?.state {
        case .starting?: return "刚起来"
        case .done?: return "做完了"
        case .ask?: return "在等你"
        case .failed?: return t?.limit == true ? "额度用完" : "出错了"
        case .ended?: return t?.code.map { "已退出（\($0)）" } ?? "已退出"
        case .working?, nil: return "在干活"
        }
    }

    /// 读屏念的：这个状态是什么意思、该谁做什么（Mac App 标签的悬停说明）
    static func swarmTurnHelp(_ t: SwarmTurn?) -> String {
        switch t?.state {
        case .starting?: return "队员刚起来，正要开始领队派的活"
        case .done?: return "这一轮做完了，等领队看回复、派下一步"
        case .ask?: return "在等你确认（跑命令这类）：接入它的会话去点，领队不能替你点"
        case .failed?:
            return t?.limit == true ? "这个账号的额度用完了，队员停下了：由领队决定换个账号接着做，还是等额度恢复"
                : "这一轮出错停下了：领队会看到，接入它的会话可以看出了什么错"
        case .ended?: return "队员里的程序已经退出"
        case .working?, nil: return "队员在干活"
        }
    }

    /// 一次协作的第一行（领队；领队不在列表里时是第一个队员）里的那一句（Mac App 的 swarmSummary）：「2 个队员 · 1 个在等你 · 1 个做完了」
    /// （0 的不写）；领队不在列表里（它只在电脑上启动它的终端里，或者经别的配对）时先说一句
    static func swarmSummary(_ workers: [SwarmTurn?], lead: Bool = true) -> String {
        var parts = lead ? [] : ["领队不在列表里"]
        guard !workers.isEmpty else { return (parts + ["还没有队员"]).joined(separator: " · ") }
        parts.append("\(workers.count) 个队员")
        let ask = workers.filter { $0?.state == .ask }.count
        if ask > 0 { parts.append("\(ask) 个在等你") }
        let limited = workers.filter { $0?.limit == true }.count
        if limited > 0 { parts.append("\(limited) 个额度用完") }
        let failed = workers.filter { $0?.state == .failed && $0?.limit != true }.count
        if failed > 0 { parts.append("\(failed) 个出错了") }
        let done = workers.filter { $0?.state == .done }.count
        if done > 0 { parts.append("\(done) 个做完了") }
        return parts.joined(separator: " · ")
    }

    // MARK: 多账号协作的看板、判别器（说法照 Mac App 的 swarmBoard…、swarmRoute…，一字不差）

    /// 「看板」那一页开头的说明
    static let swarmBoardAbout = "领队派的活、队员每一轮的结果（cca 自动贴）、判别器的建议和成员之间说的话。每个会话里的程序都看得到别人新贴的；这里只能看，要说的跟领队说。"
    static let swarmBoardEmpty = "看板上还没有记录：领队派活、队员做完一轮时 cca 会贴上来"

    /// 看板上一条是谁的：判别器的建议写「判别器」，领队写「领队」，队员是 cca 给的叫法（名字加程序名、模型）
    static func swarmBoardWho(_ e: BoardEntry) -> String {
        if e.kind == .route { return "判别器" }
        return e.byLead ? "领队" : e.who
    }

    /// 看板上一条是什么
    static func swarmBoardKind(_ k: BoardEntry.Kind) -> String {
        switch k {
        case .task: return "派活"
        case .result: return "结果"
        case .route: return "建议"
        case .post: return "留言"
        }
    }

    /// 给谁的（看板上的名字：领队是 lead）
    static func swarmBoardTo(_ name: String) -> String { name == BoardEntry.lead ? "领队" : name }

    /// 长按菜单里「看板」下面那一句：有几条
    static func swarmBoardHint(_ n: Int) -> String {
        n > 0 ? "\(n) 条：派的活、每一轮的结果、判别器的建议" : "派的活、每一轮的结果、判别器的建议"
    }

    /// 更早的没给的（手机上一次最多给最新的 60 条）
    static func swarmBoardMore(_ n: Int) -> String { "更早的 \(n) 条没显示" }

    /// 电脑回的看板、偏好表看不懂（两边的版本对不上）
    static let swarmUnreadable = "电脑回的内容无法识别，请把本 App 和电脑上的 cca 都更新到最新版"

    /// 「判别器」那一页开头的说明
    static let swarmRouteAbout = "领队派活时，cca 照这张表、圈定账号的套餐和额度、上次的模型检测和电脑上做过的同类活，说这件活交给哪个工具、哪个模型合适；可能被 Claude 的 safeguards 拦下的活（领队说的，或者这次协作里同一类的活被拦过）不推荐 Claude 的模型。只是建议：用哪个账号还是领队点。"
    static let swarmRouteJudge = "还设了外部判别器（config.json 的 swarm_judge，只能在电脑的终端里改）：先问它，10 秒没回、出错时照这张表。"

    /// 偏好表是谁的
    static func swarmRouteWhose(_ r: SwarmRoute) -> String {
        r.custom ? "你改过的" : (r.defaultSince.map { "cca 默认的（\($0) 定的）" } ?? "cca 默认的")
    }

    /// 改一类时一个都没挑
    static let swarmRouteUnranked = "不排先后：只看能不能用、额度和电脑上做过的同类活"

    /// 一类先后列的模型：「Claude Code · Fable、Claude Code · Opus」，空的是「不排先后」
    static func swarmRouteModels(_ models: [SwarmRouteChoice]) -> String {
        models.isEmpty ? "不排先后" : models.map(\.label).joined(separator: "、")
    }

    /// 改好了一类（和电脑上 cca swarm route --set 说的一样）：「判别器的偏好表：「只读代码（审查、找问题）」（review）先 Codex · GPT-6.2 Sol、Claude Code · Opus」
    static func swarmRouteSaved(_ k: SwarmRouteKind) -> String {
        "判别器的偏好表：「\(k.text)」（\(k.kind)）" + (k.models.isEmpty ? "不排先后" : "先 " + k.models.map(\.label).joined(separator: "、"))
    }

    /// 回到 cca 默认的了（和 cca swarm route --reset 说的一样）
    static func swarmRouteReset(_ r: SwarmRoute) -> String {
        "判别器的偏好表回到 cca 默认的了" + (r.defaultSince.map { "（\($0) 定的）" } ?? "")
    }

    /// 终端那一页顶上的那句话：连接的状态
    static func linkState(_ s: Attachment.State) -> String? {
        switch s {
        case .connecting: return "正在接入…"
        case .open: return nil
        case .retrying: return "连接已断开，正在重新连接…"
        case .closed(let why): return closed(why)
        }
    }

    static func closed(_ why: String) -> String {
        switch why {
        case "detached": return "已断开，会话仍在电脑上运行"
        case "ended": return "会话已结束"
        case "gone": return "找不到这个会话（可能已结束）"
        case "unpaired": return "对方已取消配对，无法接入"
        case "unshared": return "对方不再共享这个会话了（停止了、到时间了，或者会话结束了）"
        case "gave_up": return "连接已断开，重新连接失败"
        case "refused": return "电脑不允许这台手机接入这个会话"
        case "version": return "两边的 cca 版本不兼容，请都更新到最新版"
        case "auth": return "无法确认对方是配对的电脑，已断开（未发送任何内容）"
        case "nohost": return "电脑暂时没有连接服务器"
        case "unreachable": return "无法连接服务器的数据端口"
        case "busy", "rate", "sessions": return "服务器繁忙，请稍后再试"
        case "ticket": return "服务器拒绝了这次接入，请重试"
        default: return "接入失败（\(why)）"
        }
    }

    // MARK: 新建会话（远程启动）

    /// 模板的第二行：「Claude Code · 工作」；withAccount 是 false（那台电脑的 cca 让起的时候挑账号）时只写工具
    static func templateTool(_ t: LaunchTemplate, withAccount: Bool = true) -> String {
        [cliProduct(t.tool), withAccount ? nonEmpty(t.account) : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 模板另外设的模型、思考强度、快速模式（和 Mac App 的 `Texts.templateKnobs`、cca 的 `knobs_text` 一样的说法）：
    /// 「模型 opus · 思考强度 high · 快速模式 开」；都没设是空的
    static func templateKnobs(_ t: LaunchTemplate) -> String {
        [nonEmpty(t.model).map { "模型 \($0)" }, nonEmpty(t.effort).map { "思考强度 \($0)" }, t.fast.map { "快速模式 \($0 ? "开" : "关")" }]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// 模板的「协作」（和 cca 的 `swarm_text`、Mac App 的 `Texts.templateSwarm` 一样的说法）：「协作：队员用 ChatGPT 个人、Gemini 工作（最多 4 个）」；
    /// 圈的账号在那台电脑上都没了时说一句
    static func templateSwarm(_ s: LaunchSwarm) -> String {
        let who = s.accounts.isEmpty ? "圈的账号都不在了" : "队员用 " + s.accounts.map { "\(toolName($0.tool)) \($0.name)" }.joined(separator: "、")
        return "协作：\(who)（最多 \(s.max) 个）"
    }

    /// 能选的项目分的组（和 Mac App 的 `Texts.projectGroup` 一样的说法）：最近用过的、哪个授权目录里的
    static func projectGroup(_ g: LaunchProjects.Group) -> String { g.root.map { $0.isEmpty ? "其他" : $0 } ?? "最近用过" }

    /// 能选的一个项目怎么写（和 Mac App 的 `Texts.projectRow` 一样）：在授权目录 root 那一组里的写它下面的那一截（root 自己写明是授权目录本身），
    /// 「最近用过」里的、选好的（root 是 nil）写最后一截，后面是在哪
    static func projectRow(_ dir: String, in root: String?) -> (name: String, note: String?) {
        let last = dir.split(separator: "/").last.map(String.init) ?? dir
        guard let root, !root.isEmpty else {
            let place = dir.contains("/") ? String(dir.dropLast(last.count)) : ""
            return (last, nonEmpty(place.count > 1 && place.hasSuffix("/") ? String(place.dropLast()) : place))
        }
        if dir == root { return (last, "授权目录本身") }
        return (dir.hasPrefix(root + "/") ? String(dir.dropFirst(root.count + 1)) : dir, nil)
    }

    /// 能选的项目没列全时说一句；列全了是 nil
    static func projectsNote(_ p: LaunchProjects) -> String? {
        let parts = [p.more > 0 ? "另外 \(p.more) 个没有列出来（太多了）" : nil,
                     p.partial ? "有的授权目录没有读到，只能选它本身：电脑可能正在询问是否允许读取" : nil].compactMap { $0 }
        return nonEmpty(parts.joined(separator: "；"))
    }

    /// 「选择项目」那一页最下面：没列全的说一句，再说授权目录在哪里加（手机上加不了）
    static func projectsFooter(_ p: LaunchProjects?) -> String {
        [p.flatMap(projectsNote), "授权目录在电脑上添加：打开 cca App 的「远程会话」，在「远程启动」中点「添加…」（或在终端运行 cca remote dirs add 文件夹）。"]
            .compactMap { $0 }.joined(separator: "\n")
    }

    /// 没问到能选哪些项目：那台电脑说的原因码（同 launchFailure）
    static func projectsFailure(code: String, text: String) -> String {
        code == "rate" ? "读取太频繁，请过几秒再试" : launchFailure(code: code, text: text)
    }

    /// 没问到能选哪些项目：没等到回话（同 launchUnreached；只是读一下，没有启动什么）
    static func projectsUnreached(_ code: String) -> String {
        switch code {
        case "no_session", "nohost": return "电脑暂时收不到请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        case "timeout", "lost": return "电脑没有响应，请稍后再试"
        default: return launchUnreached(code)
        }
    }

    /// 选着的模板没有能挑的账号（那台电脑上这个工具的账号都不经这个配对所在的服务器中转，或者都删了）
    static func launchNoAccount(_ tool: String) -> String {
        "电脑上没有可用于这个模板的 \(toolName(tool)) 账号（账号需要经这个配对所在的服务器中转）。请在电脑上添加账号后再试"
    }

    /// 那台电脑的启动器说没起：原因码（server/README.md「启动器」）→ App 自己的一句话；不认识的原因码照那台电脑写的原因说，
    /// 它也没写的说一句通用的。picked：挑了账号（3.7.10 起的 cca）：说账号的那几个照挑的账号说，不是模板的；project：文件夹是选的项目，不是模板写的
    static func launchFailure(code: String, text: String, picked: Bool = false, project: Bool = false) -> String {
        switch code {
        case "denied": return "电脑不允许这台手机远程启动会话。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许远程启动」（或在终端运行 cca remote allow 手机名称 launch on）"
        case "no_template": return "这个模板已被删除。列表已刷新，请重新选择"
        case "changed": return "这个模板已被修改。列表已刷新，请确认后再启动"
        case "no_account":
            return picked ? "选择的账号在电脑上已不存在（可能已删除或改了登录）。列表已刷新，请重新选择" : "模板使用的账号已不存在，请在电脑上修改这个模板"
        case "need_account": return "电脑上的 cca 已更新，启动时要选择账号。列表已刷新，请选择账号后再启动"
        case "no_dir": return project ? "选择的项目在电脑上已不存在。列表已刷新，请重新选择" : "模板的文件夹已不存在，请在电脑上修改这个模板"
        case "need_dir": return "启动时要选择一个项目。列表已刷新，请选择项目后再启动"
        case "bad_dir": return "选择的项目已不在电脑的授权目录中。列表已刷新，请重新选择"
        case "no_roots": return "电脑上没有授权目录，没有项目可选。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中添加授权目录（或在终端运行 cca remote dirs add 文件夹）"
        case "bad_args": return "模板的参数无法使用（未通过启动前的检查），请在电脑上修改这个模板"
        case "other_hub":
            return picked ? "这个账号现在经另一个 Team 的服务器中转，无法从这里启动。请换一个账号，或使用经那个 Team 的配对"
                : "模板的账号现在经另一个 Team 的服务器中转，无法从这里启动，请使用经那个 Team 的配对"
        case "account_busy":
            return picked ? "这个账号在电脑上打开的会话已达上限，请先结束几个或换一个账号再试"
                : "模板使用的账号在电脑上打开的会话已达上限，请先结束几个再试"
        case "busy": return "电脑上打开的会话太多，请先结束几个再试"
        case "rate": return "启动太频繁，请稍后再试"
        case "spawn": return "会话启动失败。可在电脑上运行 cca remote launcher log 查看原因"
        case "swarm":
            return picked ? "模板圈给队员的账号在电脑上都已不存在，或只剩选择的这个账号（领队的账号不能当队员）。请换一个账号，或在电脑上修改这个模板"
                : "模板圈给队员的账号在电脑上都已不存在，或只剩模板自己的账号（领队的账号不能当队员）。请在电脑上修改这个模板"
        case "no_reviewer": return "电脑上还没选由谁评审，或选的账号已不存在，没有启动。列表已刷新：可以不打开「并行评审」再启动，或先在电脑上选好评审账号"
        case "risk_blocked":
            return nonEmpty(text) ?? "这个账号或它的出口涉及封号，电脑没有启动。请先换个节点或撤销封号标记"
        case "risk_confirm":
            return nonEmpty(text) ?? "启动前发现风险，需要确认后才能启动"
        case "bad": return "电脑无法识别这个请求，请把本 App 和电脑上的 cca 都更新到最新版"
        default: return nonEmpty(text) ?? "启动失败（\(code)）"
        }
    }

    /// 没等到启动器回话：原因码（RemoteFailure 的、连接关掉的那几个词，另有 timeout、bad_ask，CcaRemoteKit 的 LaunchResult）→
    /// 一句话。请求发出去以后断了、没等到回话的，会话可能已经起来了
    static func launchUnreached(_ code: String) -> String {
        switch code {
        case "no_session", "nohost": return "电脑暂时收不到启动请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        case "timeout", "lost": return "电脑没有响应。会话可能已经启动，请稍后在列表中查看"
        case "bad_ask": return "开场白无法发送：不能只有空白，最多 500 个字"
        case "cancelled": return "已取消等待"
        case "refused": return "电脑不允许这台手机远程启动会话"
        case "pin", "unreachable", "denied", "unknown_device", "no_key", "rate", "busy", "clock": return listFailure(code)
        default: return closed(code)
        }
    }

    // MARK: 远程管理（手机上让电脑做：在电脑上运行 cca 的同一条命令，说法照 Mac App 里那几个按钮）

    /// 一样操作叫什么（按钮、「…失败」）
    static func manageWhat(_ op: ManageOp) -> String {
        switch op {
        case .usage: return "刷新用量"
        case .cost: return "统计折合金额"
        case .remote(let on): return on ? "打开远程会话" : "关闭远程会话"
        case .inline(let on): return on ? "打开普通屏幕" : "关闭普通屏幕"
        case .lan(let on): return on ? "打开局域网直连" : "关闭局域网直连"
        case .costLine(let on): return on ? "打开状态栏里的本次金额、上下文和额度" : "关掉状态栏里的本次金额、上下文和额度"
        case .costReview: return "更换自动审查的等效模型"
        case .rename: return "改别名"
        case .teamAlias, .teamAliasAll: return "恢复默认别名"
        case .teamDropped(_, let choice):
            switch choice {
            case .delete: return "删除账号"
            case .keep: return "保留账号"
            case .park: return "移出账号列表"
            }
        case .reorder: return "调整顺序"
        case .reset: return "重置额度"
        case .exitTz(_, let on): return on ? "打开时区跟出口" : "关掉时区跟出口"
        case .fingerprint: return "检测模型"
        case .fpThreshold: return "改模型检测的阈值"
        case .sessionLimit: return "改会话限制"
        case .reviewer(let a, _): return a == nil ? "关闭并行评审" : "更换评审账号"
        case .reviewerKnob(_, let k, _):
            switch k {
            case .model: return "更换评审的模型"
            case .effort: return "更换评审的思考强度"
            case .fast: return "更改评审的快速模式"
            }
        case .browserBackup: return "备份浏览器资料"
        case .browserRestore: return "恢复浏览器资料"
        case .browserConfig: return "换浏览器的配置"
        case .browserPick: return "指定浏览器的机型和系统"
        case .browserKernel(_, let on): return on ? "打开自动更新内核" : "关掉自动更新内核"
        case .browserSync(_, let on): return on ? "打开浏览器的自动同步" : "关掉浏览器的自动同步"
        case .browserBackupAll: return "备份所有账号的浏览器"
        case .browserSyncNow(let a): return a == nil ? "同步所有账号的浏览器" : "同步浏览器"
        case .relayUse: return "换中转"
        case .relayPrefer: return "换成优先用这个 Team 的中转"
        case .relaySpeed: return "测速"
        case .relayIPs: return "修改优选 IP"
        case .relayTest: return "测延迟"
        case .swarmBoard: return "看看板"
        case .swarmRoute(let c): return c == .show ? "看判别器的偏好表" : "改判别器的偏好表"
        case .shareList: return "查看共享"
        case .share: return "共享会话"
        case .shareLink: return "生成共享链接"
        case .unshare: return shareStop
        case .riskWatch(let t, let on): return (on ? "打开" : "关闭") + " \(toolName(t)) 账号的风控检测"
        case .riskIntercept(let on): return on ? "打开启动前检查" : "关闭启动前检查"
        case .riskSafeguard(let on): return on ? "打开触发 SafeGuard 后的提醒" : "关闭触发 SafeGuard 后的提醒"
        case .riskKnob(let k, _): return "修改\(riskKnobShortLabel(k))"
        case .riskDefault: return "恢复账号风控的默认设置"
        case .riskUnmute: return "恢复换账号提醒"
        case .riskBan: return "标记为已封号"
        case .riskUnbanAccount, .riskUnbanTomb: return "撤销封号标记"
        case .riskMark(_, let item, _): return item == .team ? "标记是哪个 Team 给的" : cemeteryMarkLabel(item)
        case .schedule(let ask): return scheduleWhat(ask)
        }
    }

    /// 电脑做完了（底下的提示）：结果要等电脑放上来的下一轮账号的状态（几秒）。teamAlias：恢复默认别名时选的那个 Team 给的（和 cca 做完说的一样）；
    /// text：电脑上的 cca 做完说的那句（一起恢复默认别名：改了几个、这次没改的）
    static func manageDone(_ op: ManageOp, machine: String, account: String?, teamAlias: AccountTeamAlias? = nil, text: String = "") -> String {
        let who = "「\(account ?? "这个账号")」"
        switch op {
        case .usage(_, let a): return (a == nil ? "「\(machine)」" : who) + "已刷新用量，稍后更新"
        case .cost: return "「\(machine)」已统计折合金额，稍后更新"
        case .remote(let on):
            return on ? "已打开「\(machine)」的远程会话：之后在终端里启动的会话可以接入" : "已关闭「\(machine)」的远程会话：已经开着的会话不受影响"
        case .inline(let on):
            // cca 说的那句；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? (on ? "之后在终端里启动的会话也用普通屏幕" : "之后在终端里启动的会话照各工具自己的设置"))
        case .lan(let on):
            return "「\(machine)」：" + (nonEmpty(text) ?? (on ? "已打开局域网直连" : "已关闭局域网直连"))
        case .costLine(let on):
            // cca 说的那句（折合金额关着时打开了照样不显示）；没说的照这里
            let said = on ? "已打开：之后启动的会话在状态栏里显示本次金额、上下文和额度（自己设置过状态栏的工具不加）" : "已关掉：之后启动的会话的状态栏不再加本次金额、上下文和额度"
            return "「\(machine)」" + (nonEmpty(text) ?? said)
        case .costReview(let m):
            // cca 说的那句（换了、正在后台重新统计）；没说的照这里
            return "「\(machine)」" + (nonEmpty(text) ?? "已改成按 \(m) 的价格折算，重新统计完金额照新的算")
        case .rename(_, let alias):
            let t = ManageOp.trimmed(alias)
            return t.isEmpty ? "已去掉\(who)的别名" : "已把\(who)改名为「\(t)」"
        case .teamAlias:
            guard let t = teamAlias else { return "\(who)的别名改回了 Team 给的：登录、资料和端口都不变" }
            return t.same ? "\(who)的别名本来就是「\(t.name)」给的，以后跟着它改"
                : "\(who)的别名改回了「\(t.name)」给的「\(t.alias)」：登录、资料和端口都不变，以后跟着这个 Team 改"
        case .teamAliasAll:
            return "「\(machine)」：" + (nonEmpty(text) ?? "账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变")
        case .teamDropped(_, let choice):
            // cca 说的那句（已删除、已保留、已移出账号列表、还有命令行会话在运行的会话结束后再移出）；没说的照这里
            let said: String
            switch choice {
            case .delete: said = "已删除\(who)：已退出登录，登录凭证和浏览器资料已删除"
            case .keep: said = "已保留\(who)，以后作为这台电脑自己的账号"
            case .park: said = "已将\(who)移出账号列表，登录信息仍保留，Team 重新分配时无需再次登录"
            }
            return "「\(machine)」：" + (nonEmpty(text) ?? said)
        case .reorder: return "已调整「\(machine)」上账号的顺序"
        case .reset: return "已重置\(who)的额度（用量本来不需要重置时不扣次数），稍后更新"
        case .exitTz(_, let on):
            return (on ? "已打开\(who)的时区跟出口：之后打开的浏览器和 App 用出口所在地的时区" : "已关掉\(who)的时区跟出口：之后打开的浏览器和 App 用电脑的时区")
                + "，开着的要退出后再打开才换"
        case .fingerprint: return "\(who)的模型检测做完了，结论稍后更新"
        case .fpThreshold(let tool, let p):
            // cca 说的那句（改好了、改回默认了、本来就是）；没说的照这里
            return "「\(machine)」" + (nonEmpty(text) ?? "已改好：\(toolName(tool)) 的回答像要的模型的比例不到 \(p)% 算疑似降智，已有的结果也照这个说")
        case .sessionLimit(let key, let n):
            // cca 说的那句（改好了、改回默认了、本来就是）；没说的照这里
            return "「\(machine)」" + (nonEmpty(text) ?? "已改好：" + sessionLimitSaid(key, n, window: nil))
        case .reviewer(let a, let tool):
            // cca 说的那句（由谁评审、对话发给谁，不请评审了，本来就是）；没说的照这里（哪种工具的会话：旧版 cca 只有 Claude Code 的）
            let program = cliProduct(tool) ?? tool
            return "「\(machine)」：" + (nonEmpty(text) ?? (a == nil ? "\(program) 的会话不请评审了" : "\(program) 的会话由\(who)评审"))
        case .reviewerKnob:
            // cca 说的那句（改成用什么、本来就是）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "评审的设置已改好：正在评审的会话从下一次起用它")
        case .browserBackup:
            // cca 说的那句（备份好了谁的、多大）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "在电脑上备份好了\(who)的浏览器资料")
        case .browserRestore:
            // cca 说的那句（换成了哪一天的备份）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "\(who)的浏览器资料换成了那一份备份，原来的先自动备份了一份")
        case .browserConfig(_, let team, _):
            // cca 说的那句（换成了谁定的）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "\(who)的浏览器\(team ? "改用 Team 定的配置" : "换回了电脑自己原来的配置")，下次打开时生效")
        case .browserPick:
            // cca 说的那句（换成了哪一款、哪一版）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "\(who)的浏览器换成了选的机型和系统，下次打开时生效")
        case .browserKernel(_, let on):
            // cca 说的那句（停在哪一版、下次打开用哪一版）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? (on ? "\(who)的浏览器跟着自动更新内核" : "\(who)的浏览器停在现在这一版内核"))
        case .browserSync(let a, let on):
            // cca 说的那句（谁的、以后怎么同步，一起的是几个账号）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? (a == nil ? "账号的浏览器" : "\(who)的浏览器") + (on ? "和云端自动同步" : "不自动同步了"))
        case .browserBackupAll:
            // cca 说的那句（备份好了几个、几个在云端也有了、几个开着的先跳过了）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "用过的浏览器都备份好了")
        case .browserSyncNow(let a):
            // cca 说的那句（一个账号的是存上去了、换上了哪台设备的还是云端已经是最新的；一起的是同步好了几个、几个开着的退出以后存、几个关了自动同步）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? (a == nil ? "能同步的浏览器都和云端同步好了" : "\(who)的浏览器和云端同步好了"))
        case .relayUse, .relayPrefer, .relaySpeed, .relayIPs:
            // cca 说的那句（换成了哪个、要等路由器下次同步才生效）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "已\(manageWhat(op))")
        case .relayTest: return "「\(machine)」的中转测好了延迟"
        case .swarmBoard, .swarmRoute, .shareList, .share, .shareLink, .unshare:
            // 看板、偏好表、会话共享回的是数据（RemoteClient.swarm、sharing），不经这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "已\(manageWhat(op))")
        case .riskIntercept(let on):
            return "「\(machine)」：" + (nonEmpty(text) ?? (on ? "启动前会检查风险，发现问题先问你" : "启动前不再检查风险（已封号的账号和它用过的出口仍然不能用）"))
        case .riskSafeguard(let on):
            return "「\(machine)」：" + (nonEmpty(text) ?? (on ? "触发 SafeGuard 后会提醒：越频繁，建议停得越久" : "触发 SafeGuard 后不再提醒，次数照样统计"))
        case .riskWatch, .riskKnob, .riskDefault, .riskUnmute:
            return "「\(machine)」：" + (nonEmpty(text) ?? "已\(manageWhat(op))")
        case .riskBan:
            return "「\(machine)」：" + (nonEmpty(text) ?? "已把\(who)标记为封号")
        case .riskUnbanAccount:
            return "「\(machine)」：" + (nonEmpty(text) ?? "已撤销\(who)的封号标记")
        case .riskUnbanTomb(_, let tb):
            return "「\(machine)」：" + (nonEmpty(text) ?? "已撤销封号记录 #\(String(tb.prefix(8)))")
        case .riskMark(_, let item, let value):
            let said = value.isEmpty ? "已清掉\(who)的标记" : item == .team ? "已把\(who)归到这个 Team" : "已把\(who)标记为\(cemeteryMarkName(item, value))"
            return "「\(machine)」：" + (nonEmpty(text) ?? said)
        case .schedule(let ask):
            // cca 说的那句（加好了、下一次什么时候，合并进哪个分支了）；没说的照这里
            return "「\(machine)」：" + (nonEmpty(text) ?? "已\(scheduleWhat(ask))")
        }
    }

    /// 电脑开始做了、一时没做完（MANAGED 的 pending）：它照样做完，结果在之后的账号状态里
    static func managePending(_ op: ManageOp, machine: String) -> String {
        if case .relayTest = op { return "「\(machine)」还没测完延迟，请稍后再试" }   // 结果只在回话里
        return "「\(machine)」正在\(manageWhat(op))，完成后会自动更新"
    }

    /// 电脑说不做（MANAGED 的 code，server/README.md「启动器」）；cca 自己的原因（像 alias_locked）用电脑写的那句话
    static func manageFailure(_ op: ManageOp, code: String, text: String) -> String {
        let what = manageWhat(op)
        switch code {
        case "denied":
            return "电脑不允许这台手机远程管理。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许远程管理」（或在终端运行 cca remote allow 手机名称 manage on）"
        case "rate": return "操作太频繁，请稍后再试"
        case "running": return "电脑上还有一项操作没有完成，请稍后再试"
        case "no_account":
            if case .teamDropped = op { return "这个账号已经处理过了（Team 重新分配了它，或者已在电脑上选择过），列表已刷新" }
            return "电脑上已没有这个账号，列表已刷新"
        case "changed":
            if case .teamAliasAll = op { return "电脑上的账号有变化，列表已刷新，请重新选择" }
            return "电脑上的账号有变化，列表已刷新，请重新调整"
        case "unsupported":
            if case .reset = op { return "这个账号不能重置额度（只有 ChatGPT 账号可以）" }
            if case .exitTz = op { return "这个账号不能切换时区（第三方 API 账号没有自己的浏览器和 App）" }
            if case .browserBackup = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .browserRestore = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .browserConfig = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .browserPick = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .browserKernel = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .browserSync = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .browserSyncNow = op { return "这个账号没有自己的浏览器资料（第三方 API 账号没有自己的浏览器）" }
            if case .reviewer(_, let tool) = op { return reviewerUnsupported(tool) }
            if case .reviewerKnob(_, _, let tool) = op { return reviewerUnsupported(tool) }
            return "这个账号不能\(what)"
        case "alias_no_team":
            if case .teamAliasAll = op { return "电脑上已没有 Team 给了别名的账号（这台手机看得到的），列表已刷新" }
            return "电脑上这个 Team 已没有给这个账号别名，列表已刷新"
        case "fp_recent", "fp_busy":
            // 2 小时内检测过、正在检测：电脑上的 cca 说的那句（「11:00 在 mini 上检测过，13:00 以后可以再检测」，和 Mac App 的提示一样）
            return nonEmpty(text) ?? (code == "fp_busy" ? "这个账号正在检测" : "这个账号刚检测过")
        case "fp_admin", "fp_offline":
            // Team 给的账号、那台电脑是成员（只在管理员设备上检测）；连不上 Team 的同步服务器（不知道别的设备是不是正在检测）：cca 说的那句
            return nonEmpty(text) ?? (code == "fp_admin" ? "这个账号只在 Team 的管理员设备上检测" : "连不上 Team 的同步服务器：不检测")
        case "browser_open", "browser_busy", "browser_empty":
            // 账号的 Chrome 开着、正在启动，资料目录是空的：电脑上的 cca 说的那句（和 Mac App 的提示一样）
            if let t = nonEmpty(text) { return t }
            switch code {
            case "browser_open": return "这个账号的 Chrome 还开着：先在电脑上退出它，再\(what)"
            case "browser_busy": return "这个账号的浏览器正在启动，请稍后再试"
            default: return browserNotUsed
            }
        case "browser_none": return "电脑上已没有这份备份（每个账号只留最新的几份），列表已刷新"
        case "browser_config_none":
            // 换成了用 Google Chrome 的没有固定的机型、内核由 Google 更新：cca 说的那句
            if case .browserKernel = op { return nonEmpty(text) ?? "这个账号用的是电脑上的 Google Chrome，列表已刷新" }
            return "电脑上已没有能换的配置，列表已刷新"
        case "browser_config_bad": return nonEmpty(text) ?? "电脑上不能换成这个机型和系统，列表已刷新"
        // 存不了云端（没启用独立浏览器、套餐里没有云端备份）；一键备份、全部同步时有的账号没做成（别的做好了），一个账号的没同步成：cca 说的那句
        case "browser_no_cloud": return nonEmpty(text) ?? "存不了云端：启用了独立浏览器、套餐里带云端备份的账号才有自动同步"
        case "browser_backup_part": return nonEmpty(text) ?? "有的账号没备份成，请在电脑上查看"
        case "browser_sync_part":
            if case .browserSyncNow(_?) = op { return nonEmpty(text) ?? "没和云端同步成，请在电脑上查看" }
            return nonEmpty(text) ?? "有的账号没同步成，请在电脑上查看"
        case "relay_gone": return "Team 已没有这个中转，列表已刷新"
        case "host_consent": return "\(what)需要在电脑上确认，请在电脑上操作"
        case "spawn": return "电脑上没能开始\(what)。可在电脑上运行 cca remote launcher log 查看原因"
        case "bad": return "电脑无法识别这个请求，请把本 App 和电脑上的 cca 都更新到最新版"
        // 多账号协作的看板、偏好表（启动器自己答的，ops.rs 的 swarm_reply）
        case "no_swarm": return "电脑上没有这次协作了（结束后清理掉了），或者这台手机看不到它的领队"
        case "no_entry": return "看板上没有这一条了"
        case "bad_route": return nonEmpty(text) ?? "电脑上的 cca 认不出这个模型，请把本 App 和电脑上的 cca 都更新到最新版"
        // 会话共享（启动器查过，或者电脑上的 cca 说的：ops.rs 的 share_reply、answer）
        case "no_session": return shareEnded
        case "no_share": return "这个共享已经没有了"
        case "failed" where shareOp(op): return nonEmpty(text) ?? "\(what)失败，请稍后再试"
        default:
            // 模型检测没检测（没登录、端口连不上……）：电脑上的 cca 说的那句（Mac App 的「模型检测没做成」）
            if case .fingerprint = op, let t = nonEmpty(text) { return "这次没有检测：\(t)" }
            return nonEmpty(text).map { "\(what)失败：\($0)" } ?? "\(what)失败（\(code)）"
        }
    }

    /// 会话共享的几样：电脑上的 cca 说的原因本身就说全了（「没有共享给「X」：…；「Y」的共享好了」）
    private static func shareOp(_ op: ManageOp) -> Bool {
        switch op {
        case .shareList, .share, .shareLink, .unshare: return true
        default: return false
        }
    }

    /// 没等到电脑回话：原因码（RemoteFailure 的、连接关掉的那几个词，另有 timeout、bad_ask）→ 一句话。请求发出去以后没等到回话的，
    /// 电脑可能已经做了
    static func manageUnreached(_ code: String) -> String {
        switch code {
        case "no_session", "nohost": return "电脑暂时收不到请求：可能已休眠、断网，或远程启动的后台进程没有运行"
        case "timeout", "lost": return "电脑没有响应。操作可能已经完成，请稍后刷新查看"
        case "bad_ask": return "这个请求无法发送：别名最多 64 个字、不能有换行、不能以「-」开头"
        case "cancelled": return "已取消等待"
        case "refused": return "电脑不允许这台手机远程管理"
        case "pin", "unreachable", "denied", "unknown_device", "no_key", "rate", "busy", "clock": return listFailure(code)
        default: return closed(code)
        }
    }

    /// 账号页「Team 不再分配」那一块（账号的 dropped，cca 3.9.6 起；Mac App 页顶的提示条）的标题和说明
    static func droppedTitle(_ d: AccountDropped) -> String {
        (d.name.map { "「\($0)」" } ?? "Team ") + "不再分配这个账号"
    }

    /// 说明：删除和电脑上的 cca rm 一样（Mac App 提示条的那句）；电脑上的 cca 还不能删除（canDelete 是 false）时说移出账号列表
    static func droppedNote(_ d: AccountDropped) -> String {
        let keep = "保留则作为这台电脑自己的账号继续使用，以后不再询问。"
        guard d.canDelete else {
            return "它原本就在这台电脑上，所以还留在账号列表中。移出账号列表后登录信息仍保留，Team 重新分配时无需再次登录；" + keep
                + "电脑上的 cca 更新后可以直接删除。"
        }
        return "它原本就在这台电脑上，所以还留在账号列表中。删除会退出登录，删掉它的登录凭证和浏览器资料（共享的会话和记忆不受影响）；" + keep
    }

    /// 「恢复默认别名」：只有一个 Team 给了别名时那一项下面的一行（改回谁给的什么）
    static func teamAliasOne(_ t: AccountTeamAlias) -> String {
        "「\(t.name)」给的 \(t.alias)" + (t.same ? "（现在用的就是它）" : "") + (t.locked ? "，管理员锁定了别名" : "")
    }

    /// 「恢复默认别名」：几个 Team 都给了别名时一个 Team 那一项下面的一行（和电脑上的 cca 问用哪个 Team 时一样）
    static func teamAliasNote(_ t: AccountTeamAlias) -> String {
        "别名 \(t.alias)" + (t.same ? "（现在用的就是它）" : "") + (t.locked ? "，管理员锁定了别名" : "")
    }

    /// 账号页「时区跟出口」开关下面那一句（Mac App 账号页的同一个开关）
    static let exitTzNote = "开着时这个账号的浏览器和 App 用出口所在地的时区，网页里的时间和出口 IP 对得上；终端里的会话不变。改了以后，开着的要退出后再打开才换。"

    // MARK: 浏览器（Mac App 账号页的「浏览器」一节：说法和 Mac 的 Texts.browser… 一样；安装、给账号启用，换一台 Mac 的导出、导入只在电脑上做）

    static let browserTitle = "浏览器"
    static let browserNotUsed = "这个账号的浏览器还没打开过，没有要备份的"
    static let browserBackingUp = "正在备份…"
    static let browserRestoring = "正在恢复…"
    static let browserSwitching = "正在换配置…"
    static let browserSavingAll = "正在备份并同步…"
    static let browserSyncingAll = "正在同步…"
    static let browserSyncing = "正在和云端同步…"

    /// 「更多」里的「备份」只存在电脑上，和云端来回的是「立即同步」（每台电脑都有；Mac 的 browserBackupTitle、browserBackupHelp、browserSyncOneTitle）
    static let browserBackupTitle = "在电脑上备份"
    static let browserBackupNote = "只存在电脑上，云端没有这一份"
    static let browserSyncOneTitle = "立即同步"

    /// 还没准备好时那一行的标题：差哪一步（账号的 browser 的 need；Mac 的 browserStep；service 只有 cca 4.1.0 的几个测试版有）；怎么做在下面那一句
    static func browserNeed(_ step: String) -> String {
        switch step {
        case "service": return "浏览器服务还没激活"
        case "kernel": return "专属的浏览器还没安装"
        case "slot": return "还没给这个账号启用"
        default: return "专属的浏览器还没准备好"
        }
    }

    static let browserNeedNote = "在电脑上的 cca App 里打开这个账号，按「浏览器」一节里的按钮一步步做完（或在终端运行 cca browser setup）"

    /// 网站看到的是什么样的电脑：「MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.4」（Mac 的 browserComputer；macOS 的版本 cca 4.1.1 起才给）；用电脑自己的真实硬件的只写「真实硬件」，
    /// 不看电脑放上来的那几个字（旧版 cca 的带着芯片和系统，4.1.16 的写着「过验证」）；没启用独立浏览器的是「Google Chrome」；旧版 cca 只给芯片，还没打开过的说什么时候定
    static func browserComputer(_ b: AccountBrowser) -> String { b.real ? browserPickHost : b.hardware ?? b.chip ?? "第一次打开时定下来" }

    /// 标题下面那句：它是什么，和 Team 给这个账号定的一样不一样（Mac 的 browserComputerNote）；team：这个账号是哪个 Team 给的
    static func browserComputerNote(_ b: AccountBrowser, team: String?) -> String {
        if b.chrome { return "用这个账号自己的资料和出口打开" }
        let who = team.map { "「\($0)」" } ?? "Team "
        let seen = b.real ? "网站看到的就是这台电脑" : "网站看到的电脑"
        let theirs = b.teamHardware.map { "（\($0)）" } ?? ""
        switch b.config {
        case "synced": return "\(seen)，和\(who)定的一致"
        case "pending": return "\(who)换了新的一版\(theirs)，下次打开时换上"
        case "differs": return "\(seen)，和\(who)定的不一样\(theirs)"
        case "first": return b.real ? "第一次打开时用这台电脑自己的硬件（\(who)定的）" : "\(who)定的，第一次打开时用这一份"
        default: return b.real ? "\(seen)，和它上面的 Chrome 一样" : "网站看到的电脑：定下来以后一直是这一台"
        }
    }

    /// 「更多」里指定机型和系统的那一项、那一页的标题和两个选择
    static let browserPick = "机型和系统…"
    static let browserPickTitle = "机型和系统"
    static let browserPickModel = "机型"
    static let browserPickSystem = "系统"
    /// 「机型」的第一项：用电脑自己的真实硬件（HostMacs.hostID，过验证；系统就是那台的，不另外选）
    static let browserPickHost = "真实硬件"

    /// 那一页下面的说明：换了会怎样（和电脑上的 cca 问的时候说的一样）、改的是哪几台的；team：这个账号是哪个 Team 给的；host：那台电脑的真实硬件
    /// （HostMacs.host：能选它时先说它）
    static func browserPickNote(_ p: AccountBrowser.Pick, machine: String, team: String?, host: String? = nil) -> String {
        (host.map { "默认用每台电脑自己的真实硬件（「\(machine)」的是 \($0)），网站看到的和那台电脑上的 Chrome 一样，最少被要求做人机验证；也能指定一款 Mac，" } ?? "")
            + "网站看到的就是这样一台电脑。换了机型，网站会当成换了一台电脑，可能要重新验证登录；只换系统，看着像是升级了系统。Cookie、书签这些不动。\n"
            + (p.team ? "这是\(team.map { "「\($0)」" } ?? "Team ")给它定的：拿到这个账号的电脑下次打开它的浏览器时都换上。" : "只换「\(machine)」上的。")
            + "点右上角的 ✓ 后电脑先问一遍。"
    }

    /// 「更多」里的「自动更新内核」，下面一行说现在用哪一版（停着的说电脑上已经有更新的一版）
    static let browserKernelAuto = "自动更新内核"
    static func browserKernelNow(_ k: AccountBrowser.Kernel) -> String {
        k.auto ? "现在用 \(k.version)" : "停在 \(k.version)" + (k.newer.map { "，电脑上已经有 \($0)" } ?? "")
    }

    /// 「上次备份：昨天 18:40，在电脑上」：电脑上的、云端的里面最近的一次（Mac 的 browserBackedUp）；都没有是 nil（那一行不放）
    static func browserBackedUp(_ b: AccountBrowser, now: Double) -> String? {
        guard let at = [b.backups.first?.atEpoch, b.cloudEpoch].compactMap({ $0 }).max() else { return nil }
        return "上次备份：" + pastTime(at, now: now) + (at == b.cloudEpoch ? "，在云端" : "，在电脑上")
    }

    /// 和云端自动同步（账号的 browser 的 sync）的开关、它的说明，菜单里那一项下面的一行
    static let browserSyncTitle = "自动同步到云端"
    static let browserSyncHelp = "退出浏览器后自动存到云端，打开前换上别的设备存的新一份；还没登录过的账号，一开始就用云端的。两台设备同时用过时，以建 Team 的设备为准。"
    static let browserSyncShort = "退出后存上去，打开前换上别的设备存的"

    /// 「上次备份」下面那句：自动同步现在怎么样（Mac 的 browserSyncNote；为什么没存上是电脑上的 cca 写好的，原样显示）；存不了云端的（没有 sync）是 nil
    static func browserSyncNote(_ b: AccountBrowser) -> String? {
        guard let s = b.sync else { return nil }
        guard s.on else { return "自动同步关着" }
        return s.why.map { "上次没存：" + $0 } ?? "自动同步开着"
    }

    /// 一台电脑上所有账号的浏览器那一页（Mac App「共享与同步」页的「浏览器」）：打开它的那一行（「共享与同步」页那台电脑里的、账号页菜单里的）
    static let browsersTitle = "所有账号的浏览器"
    static let browsersEntry = "机型、系统和云端同步"

    /// 那一页一行里的小字（Mac 的 browsersNote）：Team 换了新的一版、还没换上的先说一句（那一行写的还是网站现在看到的那一台）；上次备份；
    /// 自动同步有话要说的接在后面（开着、关着看旁边的开关）。team：这个账号是哪个 Team 给的
    static func browsersNote(_ b: AccountBrowser, team: String?, now: Double) -> String {
        let change = b.config == "pending" ? browserComputerNote(b, team: team) : nil
        let last = browserBackedUp(b, now: now)
        var parts = [change]
        if b.used || last != nil {
            parts += [last ?? "还没备份过", b.sync?.on == true && b.sync?.why != nil ? browserSyncNote(b) : nil]
        } else {
            parts.append("还没用过")
        }
        return parts.compactMap { $0 }.joined(separator: "。")
    }

    /// 那一页标题下面的一句、「自动同步」那张卡片的说明（有几个单独关着的、一个能存到云端的都没有的另说；Mac 的 browsersSummary、browsersSyncAbout）
    static func browsersSummary(_ accounts: Int, machine: String) -> String {
        "「\(machine)」上 \(accounts) 个账号的浏览器：网站看到的是什么样的电脑、上次备份和同步。"
    }
    static func browsersSyncAbout(on: Int, of all: Int) -> String {
        if all == 0 { return "还没有能存到云端的账号：启用了独立浏览器、套餐里带云端备份的才有。别的账号只在电脑上备份。" }
        return browserSyncHelp + (on > 0 && on < all ? "现在 \(all) 个账号里有 \(all - on) 个关着。" : "")
    }

    /// 主按钮（旧版的电脑）：一个能存到云端的都没有时只是备份（Mac 的 browsersSave）；读屏说它做什么
    static func browsersSave(_ cloud: Bool) -> String { cloud ? "全部备份并同步" : "全部备份" }
    static func browsersSaveHint(_ cloud: Bool) -> String {
        "用过浏览器的账号都在电脑上备份一份" + (cloud ? "，开着自动同步的再和云端同步" : "") + "。浏览器开着的先跳过"
    }
    /// 两个按钮（电脑是 cca 4.1.2 起，Mac 的 browsersSyncNow、browsersBackupHelp）：「全部同步」每台设备都有；「全部备份」只备份电脑管的账号，Team 给的由建 Team 的设备备份
    static let browsersSyncNow = "全部同步"
    static let browsersSyncNowHint = "存得了云端的账号现在就和云端同步一遍：先换上别的设备存的新一份，再把电脑上的存上去。浏览器开着的退出以后自动存上去"
    static func browsersBackupHint(_ cloud: Bool) -> String {
        "电脑管的账号都在电脑上备份一份" + (cloud ? "，有云端备份的也在云端单独留一份" : "") + "。Team 给的账号由建 Team 的设备备份，别的设备只同步。浏览器开着的先跳过"
    }

    /// 为什么备份的（和 cca 的说法一样：电脑上的 cca 恢复前问的那一句里也是它）
    static func browserBackupWhy(_ auto: String?) -> String {
        switch auto {
        case nil: return "手动备份"
        case "restore": return "恢复前自动备份"
        case "import": return "导入前自动备份"
        case "pull": return "从云端恢复前自动备份"
        case "migrate": return "换浏览器前自动备份"
        default: return "自动备份"
        }
    }

    /// 菜单「恢复到」里的一份：什么时候的 · 为什么备份的 · 多大（「昨天 18:40 · 手动备份 · 991 KB」；Mac 的 browserBackupItem）
    static func browserBackupItem(_ b: AccountBrowser.Backup, now: Double) -> String {
        [pastTime(b.atEpoch, now: now), browserBackupWhy(b.auto), browserSize(b.size)].joined(separator: " · ")
    }

    /// 大小（和 cca 的 size_text、Mac 的 browserSize 一样：1000 进位，KB 取整、MB / GB 一位小数）
    static func browserSize(_ bytes: Int64) -> String {
        let n = Double(max(bytes, 0))
        if n >= 1e9 { return String(format: "%.1f GB", n / 1e9) }
        if n >= 1e6 { return String(format: "%.1f MB", n / 1e6) }
        if n >= 1e3 { return String(format: "%.0f KB", n / 1e3) }
        return String(format: "%.0f B", n)
    }

    // MARK: 模型检测（Mac App 账号页的「模型检测」一节：说法和 Mac 的 Texts.fingerprint… 一样）

    /// 结论的说法（不认识的结论码先换成 failed：AccountFingerprint.Model.shownVerdict）
    static func fingerprintVerdict(_ v: String) -> String {
        switch v {
        case "ok": return "正常"
        case "downgraded", "other_vendor": return "疑似降智"   // other_vendor：3.9.19 及以前的 cca 记下的「像别家的模型」，现在也算疑似降智
        case "mismatch": return "和要的不一样"
        case "unavailable": return "账号用不了这个模型"
        case "limit": return "额度用完了"
        case "login": return "没登录"
        case "unscorable", "not_model": return "判断不了"
        default: return "没检测成"
        }
    }

    /// 结论的小标签：比出来的带着回答像要的模型的比例（「正常 92%」「疑似降智 22%」，Mac 的 Texts.fingerprintLabel）；没有比例的（旧的结论、
    /// 旧版的宿主）只有结论
    static func fingerprintLabel(_ m: AccountFingerprint.Model) -> String {
        let v = fingerprintVerdict(m.shownVerdict)
        guard m.compared, let p = m.sharePercent else { return v }
        return "\(v) \(p)%"
    }

    /// 一个系列下面的说明（Mac 的 Texts.fingerprintDetail）：正常的说回答最像参考库里的哪个模型；不正常的说阈值、除了要的模型最像什么
    /// （「阈值 60%，另有 78% 像 Claude Sonnet 5.5」）；只供参考的注明；没比出来的是 cca 的说明
    static func fingerprintDetail(_ m: AccountFingerprint.Model) -> String {
        var parts: [String] = []
        if m.compared {
            let ok = m.shownVerdict == "ok"
            if !ok, m.share != nil, let t = m.threshold { parts.append("阈值 \(t)%") }
            if let like = m.top ?? m.like {
                if !ok, let p = m.confidence { parts.append("另有 \(Int((p * 100).rounded()))% 像 \(like)") } else { parts.append("像 \(like)") }
            }
            if m.tentative { parts.append("仅供参考") }
        }
        if let n = m.note { parts.append(n) }
        return parts.joined(separator: "，")
    }

    /// 总览里一个系列的那一句（卡片上用量下面、紧凑的一行里状态下面；Mac 的 Texts.fingerprintGlance，终端里 `cca list` 的那一格也是这个说法）：
    /// 「Fable 正常 92%」
    static func fingerprintGlance(_ m: AccountFingerprint.Model) -> String { "\(m.label) \(fingerprintLabel(m))" }

    /// 总览里一个账号的那几句连起来（AccountMood.checked 的几个系列；读屏念的）：「模型检测：Fable 正常 92% · Opus 疑似降智 22%」；一个都没有是 nil
    static func fingerprintGlance(_ ms: [AccountFingerprint.Model]) -> String? {
        ms.isEmpty ? nil : "模型检测：" + ms.map { fingerprintGlance($0) }.joined(separator: " · ")
    }

    /// 结论下面说百分比是什么、阈值多少（有比例时才有；Mac 的 Texts.fingerprintScale）。manage：这台手机能远程管理那台电脑（菜单里能改阈值）
    static func fingerprintScale(_ f: AccountFingerprint, manage: Bool) -> String? {
        guard let t = f.models.first(where: { $0.share != nil && $0.threshold != nil })?.threshold else { return nil }
        return "百分比是回答像要的模型的比例，不到 \(t)% 算疑似降智（" + (manage ? "可在电脑名字右边的「⋯」里改" : "在电脑上的 cca 设置里改") + "）"
    }

    /// 最下面那一行：什么时候在哪台设备上检测的（自动检测的注明），主动检测要等到几点（「3 分钟前在 mini 上检测，13:00 以后可以再检测」）
    static func fingerprintFooter(_ f: AccountFingerprint, now: Double, calendar: Calendar = .current) -> String {
        guard let at = f.checkedEpoch else { return "" }
        var s = agoPhrase(now - at) + (f.by.map { "在 \($0) 上" } ?? "") + (f.auto ? "自动检测" : "检测")
        if let next = f.nextEpoch, next > now { s += "，" + UsageText.backTime(epoch: next, now: now, calendar: calendar) + " 以后可以再检测" }
        return s
    }

    /// 检测什么（还没检测过时那一句，Mac 的 Texts.fingerprintAbout）。auto：官方账号每天自动检测两次（第三方 API 账号按用量付费，不自动检测）；
    /// threshold：那台电脑上这种工具现在的阈值（旧版的宿主不给：不说数）
    static func fingerprintAbout(_ tool: String, auto: Bool = true, threshold: Int? = nil) -> String {
        let series: String
        switch tool {
        case "codex": series = "Astra、Sol"
        case "agy": series = "Carbon、Neon"
        default: series = "Fable、Opus"
        }
        return "看看 \(series) 是否疑似降智（回答像要的模型的比例不到\(threshold.map { " \($0)% " } ?? "阈值")算）。"
            + (auto ? "每天自动查两次，也可以手动查；" : "") + "一次要几分钟，会用掉一点额度。"
    }

    /// 在电脑上检测的命令（不能请电脑做时，尚未检测那一句里说）
    static func fingerprintCommand(_ a: AccountStatus) -> String {
        commandPrefix(a.tool) + " fingerprint " + shellWord(nonEmpty(a.name) ?? "账号")
    }

    /// 正在检测的那一行：检测了多久（请电脑检测了、还没等到结论时也这么说）
    static func fingerprintRunning(since: Double, now: Double) -> String {
        let secs = now - since
        return secs < 60 ? "正在检测…" : "正在检测（已 \(Int(secs / 60)) 分钟）…"
    }

    /// 正在检测这个账号（宿主的 fpb：那台电脑上的，或者登录了这个账号的别的设备）；那台电脑上排着队的（一次只检测一个账号）说在排队
    static func fingerprintBusy(_ b: AccountFingerprintBusy, now: Double) -> String {
        if b.queued, let w = b.waitBy { return "排队等待检测：\(w) 正在检测（同一个 Team 里一次只有一台设备检测）…" }
        if b.queued { return "排队等待检测（一次只检测一个账号）…" }
        let run = fingerprintRunning(since: b.since ?? now, now: now)
        return b.here || b.by.isEmpty ? run : "\(b.by) " + run
    }

    /// 模型检测：Team 给的账号、那台电脑是那个 Team 的成员（fp_why 是 admin）时「模型检测」一节说的（team 是 Team 的名字；Mac 的同名的一字不差）
    static func fingerprintAdmin(team: String?) -> String {
        "这个账号是\(nonEmpty(team).map { "「\($0)」" } ?? " Team ")给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。"
    }

    /// 「检测模型」按不了的原因：正在检测、排着队、2 小时内检测过（电脑上的 cca 给的 next）；能检测是 nil
    static func fingerprintWait(_ f: AccountFingerprint?, busy: AccountFingerprintBusy?, now: Double, calendar: Calendar = .current) -> String? {
        if let b = busy {
            if b.queued { return "这个账号在排队等着检测" }
            return b.here || b.by.isEmpty ? "这个账号正在检测" : "\(b.by) 正在检测这个账号"
        }
        if let next = f?.nextEpoch, next > now { return UsageText.backTime(epoch: next, now: now, calendar: calendar) + " 以后可以再检测" }
        return nil
    }

    // MARK: 模型检测的阈值（宿主的 fp_threshold，远程管理的菜单里改；Mac App 设置里的「模型检测」）

    /// 一种工具那一项的名字（模型的名字：Claude、ChatGPT、Gemini）
    static func fingerprintThresholdLabel(_ tool: String) -> String { "\(toolName(tool)) 的阈值" }

    /// 选项：默认的注明（Mac 的 Texts.fingerprintThresholdChoice）
    static func fingerprintThresholdChoice(_ p: Int, default d: Int) -> String { p == d ? "\(p)%（默认）" : "\(p)%" }

    /// 菜单里「模型检测的阈值」下面那一行：这几种工具现在各是多少（「Claude 60%、ChatGPT 70%」）
    static func fingerprintThresholdNow(_ t: HostFpThreshold, tools: [String]) -> String {
        tools.map { "\(toolName($0)) \(t.percent($0))%" }.joined(separator: "、")
    }

    // MARK: 会话限制（宿主的 session_limits，远程管理的菜单里改；Mac App 设置里的「会话限制」）

    /// 一组管的是哪种账号（「Claude」「ChatGPT、Gemini」）；三种账号一起用一份的（4.1.18 及以前的 cca）是 nil（Mac 的 Texts.sessionLimitWho）
    static func sessionLimitWho(_ w: HostSessionLimits.Who) -> String? {
        switch w {
        case .claude: return toolName("claude")
        case .others: return "\(toolName("codex"))、\(toolName("agy"))"
        case .all: return nil
        }
    }

    /// 一项的名字，后面接选项（Mac 的 Texts.sessionLimitLabel）
    static func sessionLimitLabel(_ key: String, window: Int?) -> String {
        let w = window.map { " \($0) 秒" } ?? "一段时间"
        switch HostSessionLimits.what(key) {
        case "max": return "单账号同时运行的会话"
        case "gap": return "同一账号两次启动至少隔"
        case "acct": return "单账号\(w)内启动的会话"
        default: return "所有官方账号\(w)内启动的会话"
        }
    }

    /// 一个选项：0 是不限（gap 是不用隔），默认的那一项后面写「（默认）」（Mac 的 Texts.sessionLimitChoice）
    static func sessionLimitChoice(_ key: String, _ n: Int, default d: Int) -> String {
        let s: String
        switch (HostSessionLimits.what(key), n) {
        case ("gap", 0): s = "不用隔"
        case (_, 0): s = "不限"
        case ("gap", _): s = "\(n) 秒"
        default: s = "最多 \(n) 个"
        }
        return n == d ? s + "（默认）" : s
    }

    /// 一项设成 n 是什么样（和电脑上的 cca 改完说的一样：session/limit.rs 的 describe；window 没给时照 cca 默认的窗口）
    static func sessionLimitSaid(_ key: String, _ n: Int, window: Int?) -> String {
        let what = HostSessionLimits.what(key), who = sessionLimitWho(what == key ? .others : .claude) ?? ""
        let w = window ?? (what == "burst" ? 10 : 60)
        switch (what, n) {
        case ("max", 0): return "\(who) 单账号同时运行的会话不限个数"
        case ("max", _): return "\(who) 单账号同时运行的会话最多 \(n) 个"
        case ("gap", 0): return "\(who) 同一账号两次启动会话不用隔"
        case ("gap", _): return "\(who) 同一账号两次启动会话至少隔 \(n) 秒"
        case ("acct", 0): return "\(who) 单账号 \(w) 秒内启动的会话不限个数"
        case ("acct", _): return "\(who) 单账号 \(w) 秒内最多启动 \(n) 个会话"
        case (_, 0): return "所有 \(who) 官方账号 \(w) 秒内启动的会话不限个数"
        default: return "所有 \(who) 官方账号 \(w) 秒内最多启动 \(n) 个会话"
        }
    }

    /// 菜单里「会话限制」下面那一行：单账号同时最多几个（「单账号同时最多：Claude 5 个，ChatGPT、Gemini 10 个」；4.1.18 及以前的 cca 三种账号
    /// 是一个数：「单账号同时最多 10 个会话」）
    static func sessionLimitsNow(_ l: HostSessionLimits) -> String {
        let now = l.groups.compactMap { g -> (who: String?, n: Int)? in
            guard let k = g.keys.first(where: { HostSessionLimits.what($0) == "max" }), let i = l.items[k] else { return nil }
            return (sessionLimitWho(g.who), i.value)
        }
        guard let one = now.first else { return "官方账号启动会话的限制" }
        guard one.who != nil else { return one.n == 0 ? "单账号同时运行的会话不限个数" : "单账号同时最多 \(one.n) 个会话" }
        return "单账号同时最多：" + now.map { "\($0.who ?? "") " + ($0.n == 0 ? "不限" : "\($0.n) 个") }.joined(separator: "，")
    }

    /// 一起恢复默认别名之前问优先用哪个 Team 的（和电脑上的 cca 问的一样：alias.team_all）
    static let aliasTeamsTitle = "优先用哪个 Team 给的别名？"

    static func aliasTeamsMessage(count: Int, who: String) -> String {
        "有 \(count) 个账号（\(who)）在几个 Team 里都有别名。选的那个 Team 给的优先，以后跟着它改；它没给别名的账号照原来的。"
    }

    /// 一个 Team 那一项：名字和给了其中几个
    static func aliasTeamOption(_ t: AliasResetTeam) -> String {
        "\(t.name)（给了其中 \(t.count) 个别名）"
    }

    /// 设置里「已配对的电脑」下面那一句：怎么让手机管理电脑
    static let manageHint = "电脑上的 cca App「远程会话」页为这台手机打开「允许远程管理」后，可以在手机上让电脑刷新用量、统计折合金额、改别名和顺序、恢复默认别名、删除或保留 Team 不再分配的账号、重置额度、开关远程会话和状态栏里的本次金额、改会话限制、换评审账号、换代理中转、安排定时任务（或在电脑的终端运行 cca remote allow 手机名称 manage on）。"

    // MARK: 代理中转（账号的状态里的 relay；说法照 Mac App 的节点分流页，Mac 的「从这里」在这里是那台电脑）

    static let relayTitle = "代理中转"
    static let relayCaption = "电脑直接连不上的节点，先连到中转，再从中转连到节点。网站看到的出口还是账号自己的节点；换中转马上生效，开着的会话不会断。"
    static let relayDirectChoice = "网络直连（不经中转）"
    /// 没让这台手机远程管理的电脑：在哪儿换
    static let relayOnComputer = "换中转、测速请在电脑上的 cca App 的「节点分流」页操作（或在终端运行 cca relay）。"

    static func relayPlace(_ p: HostRelay.Place) -> String { p == .router ? "路由器" : "内置代理" }

    /// 选单里的一项：走 Cloudflare 的注一句
    static func relayChoice(_ h: HostRelay.Hop) -> String { "经 \(h.name)" + (h.cf ? "（Cloudflare）" : "") }

    /// 哪些节点要经中转
    static func relayLabel(_ r: HostRelay) -> String { relayNodes(r.nodes, r.count, "怎么连") }

    /// 说几个节点，后面接着 rest：名字给全了的都写，多的写前两个和一共几个
    private static func relayNodes(_ names: [String], _ count: Int, _ rest: String) -> String {
        if names.isEmpty { return (count > 0 ? "\(count) 个节点" : "节点") + rest }
        if count <= names.count { return names.joined(separator: "、") + " " + rest }
        return names.prefix(2).joined(separator: "、") + " 等 \(count) 个节点" + rest
    }

    /// 在几个 Team 里都要经中转连、现在经别的 Team 的中转连的节点（一个节点只能经一个 Team 的）
    static func relayAway(_ r: HostRelay) -> String {
        relayNodes(r.away, r.awayCount, "在几个 Team 里都要经中转连，现在经" + (r.awayBy.map { "「\($0)」" } ?? "别的 Team ") + "的中转连")
    }

    static let relayPreferThis = "优先用这个 Team 的中转"
    static let relayPreferHelp = "这几个节点改成经这个 Team 的中转连"

    /// 一个走 Cloudflare 的中转连哪些优选 IP、什么时候定的
    static func relayIPs(_ h: HostRelay.Hop, now: Double) -> String {
        if h.ips == 0 { return "\(h.name) 没有优选 IP，连的是它自己的域名" }
        return "\(h.name) 的优选 IP：\(h.ips) 个，\(h.at.map { agoPhrase(now - $0) } ?? "")\(h.tested ? "测的" : "自己填的")"
    }

    static func relayIPsTitle(_ h: HostRelay.Hop) -> String { "\(h.name) 的优选 IP" }

    /// 自己填优选 IP 时的说明（手机上没有现在的地址）
    static func relayIPsMessage(_ h: HostRelay.Hop) -> String {
        "IP 地址，几个用空格或逗号隔开，先用前面的。" + (h.ips > 0 ? "保存后换掉现在的 \(h.ips) 个。" : "")
    }

    static let relayIPsBad = "没有修改：只能填 IP 地址，最多 \(HostRelay.ipsMax) 个"
    static let relaySpeedHelp = "从几百个 Cloudflare 地址里挑最快的几个，约半分钟，最多 90 MB 流量"
    static let relaySpeeding = "正在测速，约半分钟…"
    static let relayTestHelp = "经每个中转连一次海外，再经现在的中转连一次账号的节点"

    /// 「测延迟」的结果：cca 说的那句里中转的、节点的各一行
    static func relayDelays(_ text: String) -> [String] { text.split(separator: "；").map(String.init) }

    /// 换过的还没写到路由器上（要重载路由器上的 Clash 才生效：不从手机上点）
    static let relayWaiting = "有修改还没写到路由器上，在电脑上同步路由器以后生效"

    // MARK: 账号风控（Mac App 的 Texts.risk…；叫法见 docs/dev/risk.md）

    static let riskTitle = "账号风控"
    /// 「账号风控」页的切换（Mac App 的 riskViewName）
    static let riskViewCheck = "风险检测"

    static func riskModeName(_ m: RiskMode) -> String {
        switch m {
        case .check: return riskViewCheck
        case .safeguard: return safeguardTitle
        case .cemetery: return cemeteryTitle
        }
    }

    /// 总览里「账号风控」那一行下面那句（Mac App 的 riskSidebarSubtitle）：有封号记录时说几条，没有时说这一页有什么（modes：有哪几样）
    static func riskEntry(tombstones: Int, modes: [RiskMode]) -> String {
        if tombstones > 0 { return "\(tombstones) 条封号记录" }
        return modes == [.check] ? "风险评分、账号关联" : modes.map(riskModeName).joined(separator: "、")
    }

    /// 那一行右边的标签（Mac App 侧栏的同一个）：几个账号要留意（urgent：红的），没有时是几个触发了 SafeGuard、建议停一停，再没有是几个封号（橙的），
    /// 都没有时不放
    static func riskEntryTag(high: Int, paused: Int, tombstones: Int) -> (text: String, urgent: Bool)? {
        if high > 0 { return ("\(high) 个需留意", true) }
        if paused > 0 { return (safeguardPausedTag(paused), false) }
        return tombstones > 0 ? ("\(tombstones) 个封号", false) : nil
    }

    static func riskLevelText(_ l: AccountRisk.Level) -> String {
        switch l {
        case .high: return "高风险"
        case .medium: return "中风险"
        case .low: return "低风险"
        }
    }

    static func riskBadgeText(_ r: AccountRisk) -> String {
        if r.banned { return "已封号" }
        if r.suspect != nil { return "疑似封号" }
        return "\(riskLevelText(r.level)) · \(r.score) 分"
    }

    static func riskKnobLabel(_ key: String) -> String {
        switch key {
        case "cooldown": return "同一项目换账号间隔"
        case "travel": return "出口换国家间隔"
        case "quarantine": return "被封账号的项目隔离期"
        default: return key
        }
    }

    static func riskKnobShortLabel(_ key: String) -> String {
        switch key {
        case "cooldown": return "换账号间隔"
        case "travel": return "换国家间隔"
        case "quarantine": return "项目隔离期"
        default: return key
        }
    }

    static func riskKnobChoice(_ key: String, _ n: Int, default d: Int) -> String {
        let s: String
        switch (key, n) {
        case (_, 0): s = "不检查"
        case ("quarantine", _): s = n % 24 == 0 ? "\(n / 24) 天" : "\(n) 小时"
        default: s = n >= 60 && n % 60 == 0 ? "\(n / 60) 小时" : "\(n) 分钟"
        }
        return n == d ? s + "（默认）" : s
    }

    /// 启动前检不检查的开关
    static let riskInterceptLabel = "启动前检查风险"

    /// 「账号风控」页里那个开关下面的说明（Mac App 的同一句）
    static let riskInterceptAbout = "打开后，启动前发现这些情况先问你：和别的账号共用出口、另一台设备正在用、出口刚换国家、同一项目刚换账号、被封的账号刚用过这个项目、要继续的对话是别的账号的。关着也照样评分。不管开没开，已封号的账号和它用过的出口都不能用。"

    /// 一种工具一个开关（「账号风控设置」的菜单、「账号风控」页的那一组）
    static func riskWatchLabel(_ tool: String) -> String { "检测 \(toolName(tool)) 账号" }

    /// 「账号风控」页里关着检测的那一组写的
    static let riskWatchOff = "未开启检测：不评分，启动前也不检查。已封号的账号和它用过的出口仍然不能用。"

    /// 标记为已封号之前问的（页里的那一行、账号页各有一处）
    static func riskBanAsk(tool: String, name: String) -> String {
        let label = toolName(tool)
        return "确认 \(label) 账号「\(nonEmpty(name) ?? "账号")」已经被封了吗？标记后 30 天内：它不能再启动，其他 \(label) 账号不能用它用过的出口，和它关联深的账号会提高风险分。"
    }

    /// 检测哪几种工具的账号：三种都检测的（旧版的 cca 也是）不说
    static func riskWatchNow(_ s: HostRiskSettings) -> String? {
        let on = s.watchable.filter { s.watches($0) }
        if on.count == s.watchable.count { return nil }
        return on.isEmpty ? "检测已关闭" : "只检测 " + on.map(toolName).joined(separator: "、")
    }

    static func riskSettingsNow(_ s: HostRiskSettings) -> String {
        let who = riskWatchNow(s)
        if !s.watchable.isEmpty, !s.watchable.contains(where: { s.watches($0) }) { return who ?? "" }
        return [who, s.intercept.value ? "启动前检查" : "启动前不检查"].compactMap { $0 }.joined(separator: " · ")
    }

    static func riskPageSubtitle(_ host: HostStatus, machine: String) -> String {
        let high = host.riskHigh
        let clusters = host.risk?.highClusters ?? 0
        let tombs = host.risk?.activeTombstones ?? 0
        var parts: [String] = []
        if high > 0 { parts.append("\(high) 个账号需要留意") }
        if clusters > 0 { parts.append("\(clusters) 组账号关联度过高") }
        if tombs > 0 { parts.append("\(tombs) 条封号记录生效中") }
        if parts.isEmpty {
            let on = host.riskSettings.map { s in s.watchable.filter { s.watches($0) } } ?? []
            let all = host.riskSettings.map { on.count == $0.watchable.count } ?? true
            if !all, on.isEmpty { return "「\(machine)」上的检测已全部关闭：不评分，启动前也不检查。已封号的账号和它用过的出口仍然不能用。" }
            let who = all ? "所有" : "的 " + on.map(toolName).joined(separator: "、") + " "
            return "「\(machine)」上\(who)账号都没有高风险。"
        }
        return "「\(machine)」：" + parts.joined(separator: " · ") + "。第三方 API 账号不检测。"
    }

    static func tombstoneMeta(_ tb: HostRisk.Tombstone, now: Double) -> String {
        let when = tb.bannedEpoch.map { pastTime($0, now: now) + " 标记" } ?? "已标记"
        let left: String = {
            guard let exp = tb.expiresEpoch else { return "保留 30 天" }
            return exp > now ? "还剩 " + span(exp - now) : "即将到期"
        }()
        let who = tb.by.isEmpty ? "" : "（\(tb.by)）"
        return "\(when)\(who) · 涉及 \(tb.exitsCount) 个出口 IP、\(tb.reposCount) 个项目 · \(left)"
    }

    // MARK: SafeGuard（宿主的 safeguard、sg；次数、建议停到什么时候都是电脑上的 cca 算好的）。和 Mac、Android 的说法一字不差

    static let safeguardTitle = "SafeGuard"
    static let safeguardIntro = "Claude 觉得内容有风险时会拦下回复，这就是触发了 SafeGuard。这里看每个 Claude 账号触发过几次：越频繁，建议停得越久。"
    /// 四个数：今天、本周、本月、历史
    static let safeguardColumns = ["今天", "本周", "本月", "历史"]
    static let safeguardNone = "没有触发过"

    /// 「今天 2 次 · 本周 3 次 · 本月 5 次 · 历史 12 次」
    static func safeguardCounts(_ c: SafeguardCounts) -> String {
        zip(safeguardColumns, [c.today, c.week, c.month, c.total]).map { "\($0) \($1) 次" }.joined(separator: " · ")
    }

    /// 「15 分钟」「2 小时」
    static func safeguardMinutes(_ m: Int) -> String { m >= 60 && m % 60 == 0 ? "\(m / 60) 小时" : "\(m) 分钟" }

    /// 「建议停到 16:00」（明天的写「明天 09:30」）
    static func safeguardPause(until: Double, now: Double) -> String { SafeguardText.pause(until: until, now: now) }

    /// 总览里的短标签、读屏：「触发 SafeGuard，建议停到 16:00」
    static func safeguardGlance(until: Double, now: Double) -> String { "触发 SafeGuard，" + safeguardPause(until: until, now: now) }

    /// 「再触发一次建议停 1 小时」
    static func safeguardNext(_ minutes: Int) -> String { "再触发一次建议停 " + safeguardMinutes(minutes) }

    /// 「网络安全 9 次、没写类别 1 次」；只有没写类别的不说
    static func safeguardKinds(_ kinds: [AccountSafeguard.Kind]) -> String? {
        kinds.contains { !$0.code.isEmpty } ? kinds.map { "\($0.text) \($0.count) 次" }.joined(separator: "、") : nil
    }

    /// 一个账号下面的那一行：最近一次是什么时候、各是哪一类；没触发过的（counted：会话记录看过没有）
    static func safeguardLine(_ g: AccountSafeguard?, counted: Bool, now: Double) -> String {
        guard let g, g.counts.total > 0 else { return counted ? safeguardNone : safeguardUncounted }
        return [g.lastEpoch.map { "最近一次 " + pastTime($0, now: now) }, safeguardKinds(g.kinds)].compactMap { $0 }.joined(separator: " · ")
    }

    /// 账号页顶上的那一句
    static func safeguardAdvice(until: Double, now: Double) -> String {
        "触发了 SafeGuard，" + safeguardPause(until: until, now: now) + " 再用：别把同样的内容再发一遍，换个说法或者开一个新会话。"
    }

    /// 触发以后怎么办（和电脑上 `cca risk safeguard` 说的一样）
    static let safeguardHowTitle = "触发以后怎么办"
    static let safeguardHow = [
        "别把同样的内容再发一遍：换个说法，或者开一个新会话",
        "觉得是误判：在 Claude Code 里输入 /feedback 反馈给 Anthropic",
        "做的是正当的网络安全、生命科学研究：可以向 Anthropic 申请验证，通过后会少拦一些",
    ]

    /// 提不提醒的开关（宿主的 risk_settings.safeguard）
    static let safeguardWarnLabel = "触发 SafeGuard 后提醒"
    static let safeguardWarnAbout = "第一次触发建议停 15 分钟，每多一次翻一倍，最多 24 小时；一天没再触发就退一级。打开后会弹通知，总览、状态栏和启动前也会说一句。只是提醒，不会拦住你；关掉以后照样统计次数。"
    /// 不能远程管理那台电脑时，开关的位置上写的
    static func safeguardWarnNow(_ on: Bool) -> String { on ? "触发 SafeGuard 后会提醒" : "触发 SafeGuard 后不提醒" }

    /// 折合金额关着：没有人读会话记录；下面还列着以前数到的时接上后一句
    static let safeguardOff = "折合金额关着，没有读会话记录，现在不计数。"
    static let safeguardOffBelow = "下面是以前数到的。"
    /// 还没统计过
    static let safeguardNever = "还没有统计过：统计好折合金额以后这里就有了，已经有的会话记录也会数上。"
    static let safeguardUncounted = "还没有统计过"

    /// 账号页上没有次数的说什么：关着、还没统计过时说不了「没有触发过」
    static func safeguardZero(on: Bool, counted: Bool) -> String { !on ? safeguardOff : counted ? safeguardNone + "。" : safeguardNever }

    /// 列表下面的说明：从什么时候起、数的是哪些
    static func safeguardScope(since: Double?, now: Double) -> String {
        (since.map { "从 " + dayText($0, now: now) + "的会话记录数起。" } ?? "") + "只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。"
    }

    static func safeguardUnattributed(_ n: Int) -> String { "另有 \(n) 次认不出是哪个账号的。" }

    /// 总览里「账号风控」那一行右边的标签：几个账号正建议停一停
    static func safeguardPausedTag(_ n: Int) -> String { "\(n) 个建议暂停" }

    // MARK: Claude 墓碑（Mac App 的 Texts.cemetery…；数字都是电脑上算好的，只有在用的账号用了多久照现在的时间算）

    static let cemeteryTitle = "Claude 墓碑"
    /// grouped：能分组对比的（旧版的电脑没有）
    static func cemeteryIntro(grouped: Bool) -> String {
        "看 Claude 账号一般能用多久：哪些被封了、被封前用了多久、花了多少" + (grouped ? "，不同套餐、自养和外采的差多少" : "") + "。第三方 API 账号不算在内。"
    }
    /// 几个数字是怎么算的
    static let cemeteryRateNote = "存活率按用过的天数估算：在用的账号只算已经用过的天数，移出或删除的只算到最后一次用它的时候，没有使用记录的不算。折合金额最多算 14 周的。"
    static let cemeteryNoBans = "还没有封号记录。账号被封了，在它的页面上点「标记为已封号…」，就会记到这里。"
    static let cemeteryNoBansHere = "这一组还没有账号被封。"
    static let cemeteryBannedNote = "写着「30 天保护期内」的，cca 不让别的账号用它用过的出口。"
    static let cemeteryRetiredNote = "不在账号列表里了，不算封号。"
    /// 能管理那台电脑时接在上面那句后面
    static let cemeteryRetiredMark = "其中有被封了的，点「标记为已封号…」，就会算进来。"
    static let cemeteryNoUse = "没有使用记录"

    /// 百分之几：`57.1%`、`100%`；说不准是 `—`
    static func cemeteryPct(_ pct: Double?) -> String {
        guard let pct else { return "—" }
        return String(format: pct == pct.rounded() ? "%.0f%%" : "%.1f%%", pct)
    }

    /// 夜景的左上角（全部账号的）：大字一行、小字一行
    static func cemeteryAccounts(_ cm: HostCemetery.Stats) -> (String, String) {
        let use = "\(cm.activeAccounts) 个在用"
        let gone = cm.retiredAccounts > 0 ? "另有 \(cm.retiredAccounts) 个已移出或删除" : ""
        if cm.bannedAccounts == 0 {
            return (use, gone.isEmpty ? "还没有账号被封" : "还没有账号被封；" + gone)
        }
        return ("\(use) · \(cm.bannedAccounts) 个已封号", gone.isEmpty ? "一共 \(cm.totalAccounts) 个 Claude 账号" : gone + "，不算封号")
    }

    /// 四处的存活率：用满多久没被封的占百分之几
    static func cemeteryRates(_ cm: HostCemetery.Stats) -> [(String, String)] {
        zip(["48 小时", "7 天", "14 天", "30 天"], cm.rates).map { ($0, cemeteryPct($1)) }
    }

    /// 「48 小时内被封」那一格（有账号被封时）。都没有使用记录时说不出来，不说「没有」
    static func cemeteryEarly(_ cm: HostCemetery.Stats) -> (String, String) {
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
    static func cemeteryCost(_ cm: HostCemetery.Stats) -> (String, String)? {
        guard cm.bannedAccounts > 0, let cents = cm.bannedCents else { return nil }
        guard let each = cm.bannedAverageCents, let n = cm.bannedRequests, n > 0 else { return (money(cents: cents), "没有用量记录") }
        return (money(cents: cents), "平均每个 \(money(cents: each)) · 共 \(grouped(n)) 次请求")
    }

    // 最上面那张夜景：坡是存活率，碑是已封号的，灯是没被封的
    static let cemeteryRateLabel = "存活率"
    static let cemeterySpanLabel = "用满"
    static let cemeteryStoneLabel = "已封号，碑越大花得越多"
    static let cemeteryLanternLabel = "在用"
    static let cemeteryGoneLabel = "已移出或删除"
    /// 列表里一行一条的「用了多久」
    static let cemeteryLifeHelp = "五格是 48 小时内、2～7 天、7～14 天、14～30 天、30 天以上"
    /// 点了一块碑、一盏灯以后，说明的最后一行
    static let cemeteryTapAgain = "再点一下查看"

    /// 刻在碑上的、分组对比里的：几天（不到一天的写几小时），不写零头
    static func cemeteryShortSpan(_ secs: Int) -> String {
        secs >= 86400 ? "\(secs / 86400) 天" : secs >= 3600 ? "\(secs / 3600) 小时" : "\(max(secs / 60, 1)) 分钟"
    }

    /// 指着坡上的一处：用满多久、还剩百分之几
    static func cemeteryReading(secs: Double, pct: Double) -> (String, String) {
        ("用满 " + cemeteryShortSpan(Int(secs)), "存活率 " + cemeteryPct((pct * 10).rounded() / 10))
    }

    /// 指着一块碑、一盏灯：名字下面的两行。套餐、来源（没标的不写），用了多久、花了多少
    static func cemeteryPointed(_ t: HostCemetery.TombItem) -> [String] {
        let kind = t.status == "banned" ? "" : cemeteryGoneLabel
        return pointed([kind, t.plan, cemeterySourceName(t.source)], [t.lifespanSecs.map { "用了 " + span(Double($0)) } ?? cemeteryNoUse, spent(t.cents, t.requests)])
    }

    static func cemeteryPointed(_ a: HostCemetery.ActiveAccount, now: Double) -> [String] {
        pointed([cemeteryLanternLabel, a.plan, cemeterySourceName(a.source)], [a.bornEpoch.map { "已用 " + span(now - $0) } ?? cemeteryNoUse, spent(a.cents, a.requests)])
    }

    private static func pointed(_ lines: [String]...) -> [String] {
        lines.map { $0.filter { !$0.isEmpty }.joined(separator: " · ") }.filter { !$0.isEmpty }
    }

    private static func spent(_ cents: Int, _ requests: Int) -> String { requests > 0 ? money(cents: cents) : "" }

    /// 读屏念的：几个账号、四处的存活率
    static func cemeterySceneLabel(_ cm: HostCemetery.Stats) -> String {
        "\(cemeteryAccounts(cm).0)。存活率：" + cemeteryRates(cm).map { "\($0.0) \($0.1)" }.joined(separator: "，")
    }

    // 分组对比，标记套餐、来源、属于哪个 Team（ManageOp.riskMark）
    static let cemeteryCompare = "分组对比"
    static let cemeteryAll = "看全部账号"
    static let cemeteryOnlyUnmarked = "只看没标记的"
    static let cemeteryClearMark = "清掉标记"
    static let cemeteryNoneBanned = "还没有账号被封"

    /// 来源一个都没标过；markable：这台手机能标（允许远程管理）
    static func cemeteryNoSource(markable: Bool) -> String {
        "哪些是自养的、哪些是外采的，要你自己标：" + (markable ? "在下面每个账号的「标记来源」里选" : "在电脑上的「Claude 墓碑」页选") + "。标上以后，这里会比出哪种用得更久。"
    }

    static func cemeteryAxisLabel(_ axis: HostCemetery.Axis) -> String { axis == .plan ? "按套餐" : "按来源" }

    /// 还没标的写在按钮上的
    static func cemeteryMarkLabel(_ item: HostCemetery.MarkItem) -> String {
        switch item {
        case .plan: return "标记套餐"
        case .source: return "标记来源"
        case .team: return "属于哪个 Team"
        }
    }

    /// 能标的一样叫什么；team：配对的那个 Team 的名字
    static func cemeteryMarkName(_ item: HostCemetery.MarkItem, _ value: String, team: String = "") -> String {
        switch item {
        case .plan: return cemeteryGroupName(.plan, value)
        case .source: return cemeteryGroupName(.source, value)
        case .team: return nonEmpty(team) ?? "这个 Team"
        }
    }

    /// 已封号的里有几个不知道来自哪个 Team（`HostCemetery.teamless`）；能管理那台电脑时才说
    static func cemeteryTeamless(_ n: Int) -> String {
        "有 \(n) 个不知道来自哪个 Team，封号记录和标记只留在电脑上。选好「属于哪个 Team」，就会同步给那个 Team 的设备。别的 Team 到电脑上选。"
    }

    /// 一组的叫法（`plan_group`、`source`；空的、认不出的是没标记）
    static func cemeteryGroupName(_ axis: HostCemetery.Axis, _ id: String) -> String {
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
    static func cemeterySourceName(_ s: String) -> String { HostCemetery.MarkItem.source.choices.contains(s) ? cemeteryGroupName(.source, s) : "" }

    /// 一组有几个账号：“2 个在用 · 3 个已封号”
    static func cemeteryGroupCounts(_ s: HostCemetery.Stats) -> String {
        let all = [(s.activeAccounts, "在用"), (s.bannedAccounts, "已封号"), (s.retiredAccounts, "已移出或删除")]
        return s.totalAccounts == 0 ? "还没有账号" : all.filter { $0.0 > 0 }.map { "\($0.0) 个\($0.1)" }.joined(separator: " · ")
    }

    /// 一组的两行小字：(说的是什么, 多少)；还没有账号被封的没有，写 `cemeteryNoneBanned`
    static func cemeteryGroupFacts(_ s: HostCemetery.Stats) -> [(String, String)] {
        guard s.bannedAccounts > 0 else { return [] }
        return [(s.bannedAccounts - s.unknownAccounts > 1 ? "被封前用了（中位数）" : "被封前用了", s.medianLifespanSecs.map(cemeteryShortSpan) ?? "—")]
            + (s.bannedCents == nil ? [] : [("平均每个花了", s.bannedAverageCents.map { money(cents: $0) } ?? "—")])
    }

    /// 读屏念的一组：几个账号、四处的存活率、被封前用了多久、花了多少
    static func cemeteryGroupLabel(_ s: HostCemetery.Stats) -> String {
        ([cemeteryGroupCounts(s), "存活率"] + cemeteryRates(s).map { "\($0.0) \($0.1)" } + cemeteryGroupFacts(s).map { "\($0.0) \($0.1)" }).joined(separator: "，")
    }

    /// 还有几个没标的
    static func cemeteryUnmarked(_ axis: HostCemetery.Axis, _ n: Int) -> String {
        "还有 \(n) 个账号\(axis == .plan ? "看不出是什么套餐" : "没标来源")，标上以后对比才准。"
    }

    static func cemeterySortLabel(_ order: HostCemetery.SortOrder) -> String {
        switch order {
        case .recent: return "最近封号"
        case .shortest: return "用得最短"
        case .longest: return "用得最长"
        case .cents: return "金额最高"
        }
    }

    /// 在用的一行（用了多久旁边另写着）：“从 12 月 1 日开始用”
    static func cemeteryActive(_ a: HostCemetery.ActiveAccount, now: Double) -> String {
        a.bornEpoch.map { "从 \(dayText($0, now: now))开始用" } ?? cemeteryNoUse
    }

    /// 给已移出或删除的补标记之前问的：按哪天算、只算进统计
    static func cemeteryMarkAsk(_ t: HostCemetery.TombItem, now: Double) -> String {
        let when = t.endEpoch.map { "封号时间按最后一次使用（\(dayText($0, now: now))）算" } ?? "它没有使用记录，算不出用了多久"
        return "确认 Claude 账号「\(t.name)」已经被封了吗？\(when)。只算进「Claude 墓碑」的统计，不影响其他账号。"
    }

    /// 已封号、已移出或删除的一行（用了多久旁边另写着）：“12 月 1 日到 12 月 4 日 · 节点 US-A · 为什么”
    static func cemeteryGone(_ t: HostCemetery.TombItem, now: Double) -> String {
        var parts = t.lifespanSecs == nil ? [cemeteryNoUse] : []
        let day = { (at: Double) in dayText(at, now: now) }
        switch (t.bornEpoch.map(day), t.endEpoch.map(day)) {
        case let (born?, end?): parts.append(born == end ? end : "\(born)到 \(end)")
        case let (nil, end?): parts.append(t.status == "banned" ? "\(end)标记" : end)
        default: break
        }
        if !t.node.isEmpty { parts.append("节点 " + t.node) }
        if !t.reason.isEmpty { parts.append(t.reason) }
        return parts.joined(separator: " · ")
    }

    /// 列表里没放全（手机上只放一部分，别的 Team 的账号这里也看不到）：还差几个
    static func cemeteryRest(_ all: Int, _ shown: Int) -> String? {
        all > shown ? "另有 \(all - shown) 个没列出来，在电脑上看。" : nil
    }
}
