import CcaRemoteKit
import Foundation

/// 一台电脑放上来的一个账号（用量统计、折合金额页的一行）：哪台电脑、它放上来的那一份、账号
struct HostedAccount: Identifiable {
    let peer: Peer
    let host: HostStatus
    let account: AccountStatus
    /// 几台电脑上都有它（同一个 Team 里的电脑给的账号摘要一样），只列了这一份
    var shared = false

    var ref: AccountRef { AccountRef(pid: peer.pid, id: account.id) }
    var id: AccountRef { ref }
}

/// 用量统计页的一行（Mac App 的 StatsLine）：一个账号；Antigravity 的账号是它的一组额度（电脑上的 cca 每组各记一份每周用量），
/// 还没有记录时也是一行
struct StatsLine: Identifiable {
    let row: HostedAccount
    /// Antigravity 的一组；别的工具、还没有记录的 Antigravity 账号是 nil
    let group: GroupWeeks?

    var weeks: UsageWeeks? { group?.weeks ?? row.account.weeks }
    var id: String { row.peer.pid + "/" + row.account.id + "#" + (group?.id ?? "") }
}

/// 折合金额看谁的（Mac App 的 CostScope）：所有设备加起来（整个账号），或者其中一台设备（cca 给的设备编号 CostDevice.key：几台电脑放上来的
/// 同一台设备一样）。手机不用账号，没有 Mac 上的「本机」。账号页的「折合金额」、折合金额页共用，记在设置里：`all`、`d:编号`（认不出的当作所有设备）
enum CostScope: Hashable {
    case all
    case device(String)

    var rawValue: String {
        switch self {
        case .all: return "all"
        case .device(let k): return "d:" + k
        }
    }

    init?(rawValue: String) {
        if rawValue == "all" {
            self = .all
        } else if rawValue.hasPrefix("d:"), rawValue.count > 2 {
            self = .device(String(rawValue.dropFirst(2)))
        } else {
            return nil
        }
    }

    /// 看一台设备时它的编号；所有设备是 nil
    var key: String? {
        if case .device(let k) = self { return k }
        return nil
    }
}

/// 设备菜单里的一台（CostScopePicker）：编号、菜单里写的（带说明）、按钮上写的（只有名字）
struct CostScopeOption: Identifiable, Equatable {
    let key: String
    let label: String
    let short: String
    var id: String { key }
}

/// 折合金额页设备菜单里的一台（Mac App 的 CostTotalDevice）：各台电脑放上来的账号里用过的设备，同一台（编号一样）只列一次
struct CostDeviceEntry: Identifiable, Equatable {
    let key: String
    let name: String
    /// 它就是配对的那台电脑（放上来的那台自己）时配对时的名字：菜单里写在后面，认得出是哪台
    let computer: String?
    /// 用过的几个账号里都很久没同步上来了
    let stale: Bool
    /// 近 30 天（美分，它用过的各个账号加起来：排先后用）
    let days: Int

    var id: String { key }
    var option: CostScopeOption { CostScopeOption(key: key, label: Texts.costMenuName(self), short: name) }
}

/// 「无法识别账号」那一组的一行：一台电脑自己认不出是哪个账号的用量（cca 3.8.0 起放上来的 orphan），不算进合计
struct CostOrphan: Identifiable {
    let peer: Peer
    /// 那台电脑在设备列表里的名字（cca 给的；没给时是配对时的名字）
    let name: String
    let cost: AccountCost
    var id: String { peer.pid }
}

/// 「不在列表里的账号」的一份（Pages.removedShares 去好了重的）：一台电脑（peer）放上来的一种工具里一个账号（或者它并成的一项）在一台设备
/// （key）上的用量
struct RemovedShare {
    let peer: Peer
    let tool: String
    /// 是哪一项：账号摘要；并成的一项是「#」加它在那台电脑的 removed 里排第几（算几个账号时同一项只算一次）
    let entry: String
    /// 这一项是几个账号
    let accounts: Int
    /// 设备的编号、名字（设备菜单里列它）
    let key: String
    let name: String
    let stale: Bool
    /// 是那台电脑自己的那一份（不是经 Team 同步来的别的设备的）
    let own: Bool
    let cost: AccountCost
}

/// 一组最后的「不在列表里的账号」那一行（Mac App 的 CostRemovedRow）：一台电脑上一种工具不在账号表里、cca 管过的账号（删掉的、Team 不再分配而移出的；
/// 3.9.8～3.9.12 的 cca 还含不经 cca 登录的）的用量（cca 3.9.8 起放上来的 removed：它自己的，3.9.11 起还有以前经 Team 同步过的在别的设备
/// 上的），几个账号并成一行（Pages.costRemoved）
struct CostRemoved: Identifiable {
    let peer: Peer
    let tool: String
    /// 几个账号
    let accounts: Int
    let cost: AccountCost
    var id: String { peer.pid + ":" + tool }
}

/// 「折合金额」那一页推进去的（AppModel.costPath 里除了账号还有它）：「会话与评审」页
enum CostPage: Hashable {
    case sessions
}

/// 推进去的一台电脑上所有账号的浏览器（Mac App「共享与同步」页的「浏览器」；AppModel.openBrowsers）：那台电脑的配对编号
struct BrowsersRef: Hashable {
    let pid: String
}

/// 推进去的一台电脑上的账号风控（Mac App 侧栏的「账号风控」；AppModel.openRisk）：那台电脑的配对编号
struct RiskRef: Hashable {
    let pid: String
}

/// 「账号风控」页看哪一样（Mac App 的 RiskView；这里的 RiskView 是那一页。AppModel.riskMode 记着，默认风险检测）：风险检测、触发 SafeGuard 的次数，
/// 还是 Claude 墓碑
enum RiskMode: String {
    case check, safeguard, cemetery
}

/// 「会话与评审」页看哪一样（Mac App 的 SessionsView；这里的 SessionsView 是「远程会话」页。AppModel.sessionsMode 记着，默认用量）：每个会话在做什么、折合多少，还是并行评审评过哪些会话、
/// 各自请过谁
enum SessionsMode: String {
    case usage, map
}

/// 会话用量怎么排（Mac App 的 CostSessionOrder；AppModel.costSessionOrder 记着，默认按时间）：按时间是各台电脑的 cost.sessions
/// （最后使用的在前），按金额是 cost.sessions_by_usd（近 14 天的会话里金额最多的在前，不只是最后使用的那些）
enum CostSessionOrder: String {
    case time, usd
}

/// 会话用量的一组（Mac App 的 CostSessionGroup）：一种工具的会话（Claude、ChatGPT、Antigravity 各一组），各台电脑放上来的放在一起，
/// 最后使用的在前（按金额时金额多的在前）
struct CostSessionGroup: Identifiable {
    let tool: String
    let items: [CostSessionItem]
    var id: String { tool }
}

/// 一个会话、它在哪台电脑上、用的账号（这个配对里编号对得上的那个；认不出是哪个账号的、电脑上的账号太多没放上来的是 nil）
struct CostSessionItem: Identifiable {
    let peer: Peer
    let session: HostSession
    let account: AccountStatus?
    /// Codex 的自动审查用的模型（那台电脑的 cost_review 给的）：展开以后的说明里估算的说法和新模型分开
    var review: String? = nil
    /// 取自那台电脑按金额挑的那一份（cost.sessions_by_usd；session.index 是在那一份里第几个）
    var byUSD = false
    /// 那台电脑给不给内容简介（4.1.0 以后的 cca）：不给的标题照旧写账号
    var titled = false
    /// 哪一行：能续接的照会话的编号（HostResume.id），列表刷新了、换了先后还是它，展开着的、开着的菜单不会变成别的会话的；没有编号的（只能看）
    /// 照第几个
    var id: String { peer.pid + (session.resume.map { ":" + $0.id } ?? (byUSD ? ":u" : ":") + String(session.index)) }
}

/// 「评审导图」里的一个会话、它在哪台电脑上
struct ReviewedItem: Identifiable {
    let peer: Peer
    let host: HostStatus
    let review: HostReview
    /// 同 CostSessionItem.id
    var id: String { peer.pid + ":r" + (review.resume?.id ?? String(review.index)) }
}

/// 一组：一个工具的账号（Mac App 的 AccountGroup：Claude、ChatGPT、Antigravity 各一组）
struct HostedGroup: Identifiable {
    let tool: String
    let rows: [HostedAccount]
    var id: String { tool }
}

extension AppModel {
    /// 各台电脑放上来的账号：照配对的先后、各台电脑给的先后（取消了配对、不让看的电脑没有）
    func hostedAccounts() -> [HostedAccount] {
        peers.flatMap { p -> [HostedAccount] in
            guard let l = listing(p), !l.gone, let st = l.status, !st.off else { return [] }
            return st.accounts.map { HostedAccount(peer: p, host: st, account: $0) }
        }
    }

    /// 各台电脑放上来的那一份（照配对的先后；取消了配对、不让看的电脑没有）
    func hostStatuses() -> [(peer: Peer, host: HostStatus)] {
        peers.compactMap { p in
            guard let l = listing(p), !l.gone, let st = l.status, !st.off else { return nil }
            return (p, st)
        }
    }

    /// 折合金额页实际看的（Mac App 的 costScopeShown）：选的那台设备这次没列出来时是所有设备
    func costScopeShown(_ devices: [CostDeviceEntry]) -> CostScope {
        guard let k = costScope.key, devices.contains(where: { $0.key == k }) else { return .all }
        return costScope
    }

    /// 账号页实际看的（Mac App 的 costScopeShown(for:)）：选的那台设备没用过这个账号时是所有设备
    func costScopeShown(for c: AccountCost?) -> CostScope {
        guard let k = costScope.key, c?.used(by: k) == true else { return .all }
        return costScope
    }

    /// 账号页上画的那一份：看所有设备时是整个账号，看一台设备时是那一台的（只有它用过这个账号时就是整个账号）
    func costShown(_ c: AccountCost?) -> AccountCost? {
        c.flatMap { $0.scoped(costScopeShown(for: $0).key) ?? $0 }
    }
}

/// 用量统计、折合金额页列哪些账号、怎么分组（纯函数）
enum Pages {
    /// 几台电脑上的同一个账号只留一份（会话说明里的账号摘要 aid 一样：同一个 Team 里的电脑算的；没有摘要的认不出，照留）：
    /// 留 better 认为更好的那份（一样好时留放上来得晚的），位置照头一次出现的
    static func distinct(_ all: [HostedAccount], better: (HostedAccount) -> Bool = { _ in true }) -> [HostedAccount] {
        distinctRanked(all, rank: { better($0) ? 1 : 0 }, newer: true)
    }

    /// 放上来超过这么久没更新：那台电脑多半关机了、睡着了（没变的话它半小时放一次）。总览那台电脑下面说一句，挑留哪份时让给别的电脑
    static let staleAfter: Double = 2 * 3600

    /// 总览列哪几份：几台电脑放上来的同一个账号只列一次（distinct 的同一个认法），留下的是那台电脑最近更新过的（staleAfter 以内：关了机、
    /// 睡着的电脑放上来的旧状态让给别的）、正在那台电脑上用的、登录着的、有用量的、能请那台电脑检测模型的（Team 给的账号只在管理员设备上
    /// 检测：成员的电脑放上来的那份没有「检测模型」），都一样时留配对在前的那台电脑的（不照放上来的先后：卡片不随各台电脑上传换来换去）。
    /// 留下的照它那台电脑列（AccountsView），别的电脑下面只说另有几个；小组件照同样的挑
    static func overview(_ all: [HostedAccount], now: Double) -> [HostedAccount] {
        distinctRanked(all, rank: { r in
            let a = r.account
            var rank = 0
            if now - r.host.putAt <= staleAfter { rank += 16 }
            if a.busy { rank += 8 }
            if AccountMood.loginTrouble(a) == nil { rank += 4 }
            if a.usage != nil { rank += 2 }
            if a.fingerprintCan { rank += 1 }
            return rank
        }, newer: false)
    }

    /// distinct 的一般写法：留 rank 大的那份；一样大时 newer 是 true 留放上来得晚的，false 留先出现的那份（配对在前的电脑的）
    static func distinctRanked(_ all: [HostedAccount], rank: (HostedAccount) -> Int, newer: Bool) -> [HostedAccount] {
        var out: [HostedAccount] = []
        var at: [String: Int] = [:]
        for r in all {
            guard !r.account.aid.isEmpty else {
                out.append(r)
                continue
            }
            let key = r.account.tool + "\u{0}" + r.account.aid
            guard let i = at[key] else {
                at[key] = out.count
                out.append(r)
                continue
            }
            let old = out[i]
            let (a, b) = (rank(r), rank(old))
            var keep = a != b ? (a > b ? r : old) : (newer && r.host.putAt > old.host.putAt ? r : old)
            keep.shared = true
            out[i] = keep
        }
        return out
    }

    /// 按工具分组：Claude、ChatGPT、Antigravity 的先后（cca 的 TOOLS），认不出的新工具照出现的先后排在后面；没有账号的组不列
    static func groups(_ rows: [HostedAccount]) -> [HostedGroup] {
        var tools = AccountShelf.knownTools.filter { t in rows.contains { $0.account.tool == t } }
        for r in rows where !tools.contains(r.account.tool) { tools.append(r.account.tool) }
        return tools.map { t in HostedGroup(tool: t, rows: rows.filter { $0.account.tool == t }) }
    }

    /// 用量统计页的账号：官方账号（第三方 API 没有订阅的额度），Antigravity 的也在（每组额度一行：statsLines）。几台电脑上的同一个账号留有每周用量的、
    /// 登录着的那份（没登录的只有同一个 Team 里别的设备同步过来的，从开始同步那天才有：记的周数少）
    static func statsRows(_ all: [HostedAccount]) -> [HostedAccount] {
        distinctRanked(all.filter { !$0.account.isAPI }, rank: { r in
            let a = r.account
            return a.weeks == nil && a.weeksGroups == nil ? 0 : a.login == "logged_in" ? 2 : 1
        }, newer: true)
    }

    /// 一个账号在用量统计页上的几行：Antigravity 有按组记的每周用量时每组一行，别的一个账号一行
    static func statsLines(_ r: HostedAccount) -> [StatsLine] {
        guard let groups = r.account.weeksGroups, !groups.isEmpty else { return [StatsLine(row: r, group: nil)] }
        return groups.map { StatsLine(row: r, group: $0) }
    }

    /// 折合金额页的账号：那台电脑上的 cca 开着折合金额（放上来了折合金额那几样，或者账号太多没带）的官方账号，和有记录的第三方 API 账号
    /// （4.0.12 以后的 cca 也算第三方 API 账号的；以前的不算，还没有记录的不列）。官方账号在前、第三方 API 账号在后（同 Mac App 的 costGroups）
    static func costRows(_ all: [HostedAccount]) -> [HostedAccount] {
        let rows = distinct(all.filter { ($0.host.cost != nil || $0.host.costLeftOut) && (!$0.account.isAPI || $0.account.cost != nil) }) {
            $0.account.cost != nil
        }
        return rows.filter { !$0.account.isAPI } + rows.filter(\.account.isAPI)
    }

    /// 折合金额页的设备菜单（Mac App 的 cost_total.devices）：列出来的账号用过的设备（cca 给的编号一样的算一台），加上放了「无法识别账号」、
    /// 「不在列表里的账号」的那几台电脑和「不在列表里的账号」用过的别的设备（removedShares 去好了重的）；按近 30 天的金额（「不在列表里的账号」
    /// 的也算上）从多到少，一样多按名字。以前的 cca 没给编号的设备不列（认不出是哪一台）
    static func costDevices(_ rows: [HostedAccount], hosts: [(peer: Peer, host: HostStatus)], removed: [RemovedShare] = []) -> [CostDeviceEntry] {
        var order: [String] = []
        var name: [String: String] = [:], computer: [String: String] = [:], days: [String: Int] = [:]
        var fresh = Set<String>()
        func add(_ key: String, _ n: String) {
            guard !key.isEmpty, name[key] == nil else { return }
            order.append(key)
            name[key] = n
        }
        for r in rows {
            for d in r.account.cost?.devices ?? [] where !d.key.isEmpty {
                add(d.key, d.name)
                days[d.key, default: 0] += d.days
                if d.me { computer[d.key] = r.peer.name }
                if !d.stale || d.me { fresh.insert(d.key) }
            }
        }
        for (p, st) in hosts {
            guard let c = st.cost, !c.me.isEmpty else { continue }
            if c.orphan != nil || !c.removed.isEmpty {
                add(c.me, Texts.nonEmpty(c.orphanName) ?? p.name)
                fresh.insert(c.me)
            }
            if name[c.me] != nil { computer[c.me] = p.name }
        }
        for s in removed where !s.key.isEmpty {
            add(s.key, s.name)
            days[s.key, default: 0] += s.cost.daysTotal
            if !s.stale { fresh.insert(s.key) }
        }
        return order.enumerated().map { i, k in
            (i, CostDeviceEntry(key: k, name: name[k] ?? "", computer: computer[k], stale: !fresh.contains(k), days: days[k] ?? 0))
        }
        .sorted { a, b in
            if a.1.days != b.1.days { return a.1.days > b.1.days }
            if a.1.name != b.1.name { return a.1.name < b.1.name }
            return a.0 < b.0
        }
        .map(\.1)
    }

    /// 看一台设备时列哪些账号（Mac App 的 CostChart.listed）：那台设备用过的；看所有设备时都列
    static func costListed(_ rows: [HostedAccount], scope: CostScope) -> [HostedAccount] {
        guard let k = scope.key else { return rows }
        return rows.filter { $0.account.cost?.used(by: k) == true }
    }

    /// 折合金额页的分组（Mac App 的 costGroups）：有列出来的账号、或者有「不在列表里的账号」那一行的工具，先后和 groups 一样
    static func costGroups(_ rows: [HostedAccount], removed: [CostRemoved]) -> [HostedGroup] {
        var tools = AccountShelf.knownTools.filter { t in rows.contains { $0.account.tool == t } || removed.contains { $0.tool == t } }
        for t in rows.map(\.account.tool) + removed.map(\.tool) where !tools.contains(t) { tools.append(t) }
        return tools.map { t in HostedGroup(tool: t, rows: rows.filter { $0.account.tool == t }) }
    }

    /// 一台电脑经几个 Team 配对时放上来几份（一个配对一份）：这台电脑自己的那几样（认不出账号的用量、不在列表里的账号、认不出账号的会话、
    /// 以前的 cca 给的近 30 天认不出账号的金额）每一份里都一样，一台电脑只认一份：照配对的先后取头一份有它的（HostCost.perMachine）
    static func perMachine(_ hosts: [(peer: Peer, host: HostStatus)], has: (HostCost) -> Bool) -> [(peer: Peer, host: HostStatus)] {
        HostCost.perMachine(hosts, cost: { $0.host.cost }, has: has)
    }

    /// 「不在列表里的账号」的各份（去好了重的）：各台电脑放上来的不在它账号表里的账号，它自己的那一份（own）和以前经 Team 同步过的账号在
    /// 别的设备上的那几份（宿主的 others，3.9.11 起）。去重：
    /// - 一台电脑经几个 Team 配对时几份里的一样（经 Team 同步过的账号摘要照那个 Team 的盐算，3.9.13 起）：只认一份（perMachine）
    /// - 已经在别的电脑列着的那个账号里的不再加（listedElsewhere：账号摘要一样、那一行的设备里有这一台）；别的设备的那几份是经 Team 同步来的，
    ///   列着它的那一行没带按设备的（电脑上的账号太多）时当作已经在里面了（它自己的那一份照旧加：可能没同步上去过）
    /// - 同一个账号在同一台设备上的只算一次（几台电脑都放了它：先认那台设备自己放的，再认先配对的电脑放的）
    /// - 别的设备是配对着的电脑、它把这种工具不在列表里的账号并成了一项（认不出是哪几个）时，它的那一份当作在那一项里了
    /// all：各台电脑放上来的所有账号（去重以前的）
    static func removedShares(_ hosts: [(peer: Peer, host: HostStatus)], all: [HostedAccount]) -> [RemovedShare] {
        let hosts = perMachine(hosts) { !$0.removed.isEmpty }
        var out: [RemovedShare] = []
        var seen = Set<String>()
        func first(_ tool: String, _ aid: String, _ key: String) -> Bool {
            aid.isEmpty || key.isEmpty || seen.insert(tool + "\u{0}" + aid + "\u{0}" + key).inserted
        }
        for (p, st) in hosts {
            guard let c = st.cost else { continue }
            for (i, r) in c.removed.enumerated() {
                guard let cost = r.cost, !listedElsewhere(r.tool, aid: r.aid, key: c.me, in: all, unknown: false),
                      first(r.tool, r.aid, c.me) else { continue }
                out.append(RemovedShare(peer: p, tool: r.tool, entry: r.aid.isEmpty ? "#\(i)" : r.aid, accounts: r.accounts, key: c.me,
                                        name: Texts.nonEmpty(c.orphanName) ?? p.name, stale: false, own: true, cost: cost))
            }
        }
        for (p, st) in hosts {
            guard let c = st.cost else { continue }
            for r in c.removed where !r.aid.isEmpty {
                for o in r.others where o.key != c.me {
                    let merged = hosts.contains { h in
                        h.host.cost.map { $0.me == o.key && $0.removed.contains { $0.tool == r.tool && $0.aid.isEmpty } } ?? false
                    }
                    guard !merged, !listedElsewhere(r.tool, aid: r.aid, key: o.key, in: all, unknown: true), first(r.tool, r.aid, o.key) else { continue }
                    out.append(RemovedShare(peer: p, tool: r.tool, entry: r.aid, accounts: r.accounts, key: o.key, name: o.name, stale: o.stale,
                                            own: false, cost: o.cost))
                }
            }
        }
        return out
    }

    /// 各组最后的「不在列表里的账号」（Mac App 的 CostChart.removed）：各台电脑放上来的不在它账号表里的账号（去好了重的各份：removedShares），
    /// 一台电脑一种工具一行（几份加在一起：AccountCost.combined）；看一台设备时只有那台设备上的（它自己放的，别的电脑放的它的那一份）
    static func costRemoved(_ shares: [RemovedShare], hosts: [(peer: Peer, host: HostStatus)], scope: CostScope) -> [CostRemoved] {
        let shown = shares.filter { s in scope.key.map { s.key == $0 } ?? true }
        var out: [CostRemoved] = []
        for (p, _) in hosts {
            let mine = shown.filter { $0.peer.pid == p.pid }
            var tools: [String] = []
            for s in mine where !tools.contains(s.tool) { tools.append(s.tool) }
            for t in tools {
                let parts = mine.filter { $0.tool == t }
                guard let cost = AccountCost.combined(parts.map(\.cost)) else { continue }
                var entries: [String: Int] = [:]
                for s in parts { entries[s.entry] = s.accounts }
                out.append(CostRemoved(peer: p, tool: t, accounts: entries.values.reduce(0, +), cost: cost))
            }
        }
        return out
    }

    /// 一个账号（工具、账号摘要）在一台设备（key）上的那一份已经在别的电脑列着的那个账号里了：账号摘要一样（同一个 Team 里的电脑算的）、
    /// 那一行用过它的设备里有这一台（删掉以前同步上去过）。不经 cca 登录、没同步上去过的，那一行里没有这台，照加；那一行没带按设备的
    /// （电脑上的账号太多）时认不出，照 unknown
    static func listedElsewhere(_ tool: String, aid: String, key: String, in all: [HostedAccount], unknown: Bool) -> Bool {
        guard !aid.isEmpty, !key.isEmpty else { return false }
        return all.contains { h in
            guard h.account.tool == tool, h.account.aid == aid, let c = h.account.cost else { return false }
            return c.devices.isEmpty ? unknown : c.devices.contains { $0.key == key }
        }
    }

    /// 「无法识别账号」那一组（Mac App 的 CostChart.orphan）：各台电脑放上来的它自己认不出账号的用量，一台电脑一行（经几个 Team 配对的
    /// 只认一份：perMachine），不算进合计；看一台设备时只有那台电脑的（别的设备的这种用量电脑没有：只在它自己那里）
    static func costOrphans(_ hosts: [(peer: Peer, host: HostStatus)], scope: CostScope) -> [CostOrphan] {
        perMachine(hosts) { $0.orphan != nil }.compactMap { p, st in
            guard let c = st.cost, let o = c.orphan else { return nil }
            if let k = scope.key, c.me != k { return nil }
            return CostOrphan(peer: p, name: Texts.nonEmpty(c.orphanName) ?? p.name, cost: o)
        }
    }

    /// 会话用量（各台电脑放上来的 cost.sessions，按金额时是 cost.sessions_by_usd）：按工具分组（Claude、ChatGPT、Antigravity 的先后，
    /// 认不出的新工具照出现的先后排在后面；没有会话的工具不列），各台电脑的放在一起：按时间是最后使用的在前，按金额是金额多的在前（一样多的
    /// 最后使用的在前）；再一样的照配对的先后、电脑排好的先后。会话只在那台电脑上，不跟着折合金额页选的设备走（Mac App 的会话用量页也不跟）。
    /// leftOut：太长、没放上来会话的电脑；partial：按金额时没放上来按金额挑的那一份的电脑（以前的 cca、太长没放）：只排得了它最后使用的那几个。
    /// 认不出账号的会话（account 是 nil：认不出是谁的、不经 cca 登录的）一台电脑经几个 Team 配对时每一份里都有：只认一份（perMachine）
    static func costSessions(_ hosts: [(peer: Peer, host: HostStatus)], order: CostSessionOrder = .time)
        -> (groups: [CostSessionGroup], leftOut: [Peer], partial: [Peer]) {
        var items: [CostSessionItem] = []
        var leftOut: [Peer] = []
        var partial: [Peer] = []
        let list = { (c: HostCost) in (order == .usd ? c.sessionsByUSD : nil) ?? c.sessions }
        let own = Set(perMachine(hosts) { list($0).contains { $0.account == nil } }.map(\.peer.pid))
        for (p, st) in hosts {
            guard let c = st.cost else { continue }
            if c.sessionsLeftOut { leftOut.append(p) }
            let byUSD = order == .usd ? c.sessionsByUSD : nil
            if order == .usd, byUSD == nil, !c.sessions.isEmpty { partial.append(p) }
            // 有一个带着简介的就是给简介的 cca（没有标题的会话那一项是空的，单看一个分不出来）
            let titled = (c.sessions + (c.sessionsByUSD ?? [])).contains { $0.topic != nil || $0.reviewOf != nil }
            items += list(c).filter { $0.account != nil || own.contains(p.pid) }.map { s in
                CostSessionItem(peer: p, session: s, account: s.account.flatMap { id in st.accounts.first { $0.id == id } },
                                review: st.costReview?.model, byUSD: byUSD != nil, titled: titled)
            }
        }
        let sorted = items.enumerated().sorted { a, b in
            let (x, y) = (a.element.session, b.element.session)
            if order == .usd, x.cents != y.cents { return x.cents > y.cents }
            return x.lastEpoch != y.lastEpoch ? x.lastEpoch > y.lastEpoch : a.offset < b.offset
        }.map(\.element)
        var tools = AccountShelf.knownTools.filter { t in sorted.contains { $0.session.tool == t } }
        for x in sorted where !tools.contains(x.session.tool) { tools.append(x.session.tool) }
        return (tools.map { t in CostSessionGroup(tool: t, items: unique(sorted.filter { $0.session.tool == t })) }, leftOut, partial)
    }

    /// 编号一样的只留头一个（cca 放上来的不会有）
    private static func unique<T: Identifiable>(_ items: [T]) -> [T] {
        var seen = Set<T.ID>()
        return items.filter { seen.insert($0.id).inserted }
    }

    /// 评审导图（各台电脑放上来的 reviews，每台最后评审的几个）：放在一起，最后评审的在前。leftOut：太长、没放上来的电脑。账号不在账号列表里了的
    /// 会话，一台电脑经几个 Team 配对时每一份里都有：只留头一份（同一种工具、同一刻评完、同一个标题和目录的）
    static func reviews(_ hosts: [(peer: Peer, host: HostStatus)]) -> (items: [ReviewedItem], leftOut: [Peer]) {
        var seen = Set<String>()
        var items: [ReviewedItem] = []
        for (p, st) in hosts {
            for r in st.reviews {
                if r.account == nil, !seen.insert([String(r.atEpoch), r.tool, r.name ?? "", r.topic ?? "", r.dir ?? ""].joined(separator: "\u{0}")).inserted {
                    continue
                }
                items.append(ReviewedItem(peer: p, host: st, review: r))
            }
        }
        let sorted = items.enumerated().sorted { a, b in
            let (x, y) = (a.element.review.atEpoch, b.element.review.atEpoch)
            return x != y ? x > y : a.offset < b.offset
        }.map(\.element)
        return (unique(sorted), hosts.filter(\.host.reviewsLeftOut).map(\.peer))
    }

    /// 有没有评审导图可看（Mac App 的 reviewsAvailable）：电脑上的 cca 有并行评审（给了请的是哪个账号，开没开都算；三种工具的会话各一份的也算），
    /// 或者有评审过的会话
    static func reviewsOffered(_ hosts: [(peer: Peer, host: HostStatus)]) -> Bool {
        hosts.contains { !$0.host.reviewerBlocks.isEmpty || !$0.host.reviews.isEmpty || $0.host.reviewsLeftOut }
    }

    /// 选了由谁评审（哪种工具的会话都算），或者有评审过的会话：看不了折合金额时也给「会话与评审」的入口
    static func reviewsInUse(_ hosts: [(peer: Peer, host: HostStatus)]) -> Bool {
        hosts.contains { $0.host.reviewerOn || !$0.host.reviews.isEmpty }
    }

    /// 评审导图顶上列哪几台电脑（现在请谁评审）：给了请的是谁的；一台电脑经几个 Team 配对时只列一次，留看得到的评审账号最多的那一份
    static func reviewerHosts(_ hosts: [(peer: Peer, host: HostStatus)]) -> [(peer: Peer, host: HostStatus)] {
        func seen(_ st: HostStatus) -> Int { st.reviewerBlocks.filter { $0.reviewer.accountID != nil }.count }
        var out: [(peer: Peer, host: HostStatus)] = []
        for h in hosts where !h.host.reviewerBlocks.isEmpty {
            guard let i = out.firstIndex(where: { $0.peer.fp == h.peer.fp }) else {
                out.append(h)
                continue
            }
            if seen(h.host) > seen(out[i].host) { out[i] = h }
        }
        return out
    }

    /// 会话用量给不给「按金额」：有电脑放上来了按金额挑的那一份（太长没放的也算：那几台只排得了最后使用的，页面说一声）。
    /// 都是以前的 cca 时不给、按时间排（Mac App 遇到以前的 cca 也不给）
    static func costSessionsOfferUSD(_ hosts: [(peer: Peer, host: HostStatus)]) -> Bool {
        hosts.contains { $0.host.cost.map { $0.sessionsByUSD != nil || $0.sessionsByUSDLeftOut } ?? false }
    }

    /// 列出来的账号里有几台电脑：两台以上时每一行写上是哪台电脑的（几台电脑上都有的那几个不写）
    static func machines(_ rows: [HostedAccount]) -> Int {
        Set(rows.map(\.peer.pid)).count
    }
}

extension HostStatus {
    /// 选了由谁评审：哪种工具的会话都算（旧版的 cca 只有 Claude Code 的那一份，选了就开着）
    var reviewerOn: Bool { reviewerBlocks.contains { $0.reviewer != .off } }

    /// 几个账号要留意（高风险、疑似封号、已封号、在关联度过高的一组里）
    var riskHigh: Int { accounts.filter { !$0.isAPI && $0.risk?.needsWarning == true }.count }

    /// 触发了 SafeGuard、正建议停一停的有几个账号
    func safeguardPaused(now: Double) -> Int { accounts.filter { $0.safeguard?.pausedUntil(now: now) != nil }.count }
}
