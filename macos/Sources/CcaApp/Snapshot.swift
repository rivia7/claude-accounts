#if DEBUG
import AppKit
import ScreenCaptureKit
import SwiftUI

/// 只在调试版里（build.sh --debug）：演示模式下设了 CCA_GUI_SNAPSHOT=<目录> 时，依次切到几个场景，
/// 把主窗口和菜单栏面板截成 PNG（浅色、深色各一张）后退出。看界面改得怎么样用，不进发布版。
///
///     CCA_GUI_FIXTURES=macos/Tests/Fixtures CCA_GUI_SNAPSHOT=/tmp/shots macos/build/cca.app/Contents/MacOS/cca
///
/// 只截自己的窗口（SCShareableContent.currentProcess），不用录屏权限；窗口放到别的窗口后面，不抢焦点。
/// CCA_GUI_SNAPSHOT_SCENES=claude,routing 只截这几个场景；CCA_GUI_SNAPSHOT_TIPS=0 把页面上的提示卡片都关掉（像点过“知道了”）。
@MainActor
enum Snapshot {
    static var directory: URL? {
        let env = ProcessInfo.processInfo.environment
        guard let dir = env["CCA_GUI_SNAPSHOT"], !dir.isEmpty, !(env["CCA_GUI_FIXTURES"] ?? "").isEmpty else { return nil }
        return URL(fileURLWithPath: dir)
    }

    /// 「Claude 墓碑」的夜景一出来就指着哪一样（账号的 id）：说明框要指着才有
    private(set) static var cemeteryFocus: String?

    private struct Scene {
        let name: String
        let apply: @MainActor (AppModel) -> Void
    }

    static func run(model: AppModel, guide: Guide, into dir: URL) async {
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        NSApp.setActivationPolicy(.accessory)
        // 等连上（演示数据）、读到 state
        for _ in 0..<100 where !(model.phase == .ready && model.state != nil) {
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
        guard let window = await mainWindow() else {
            FileHandle.standardError.write(Data("snapshot: 没找到主窗口\n".utf8))
            exit(1)
        }
        let size = sizeFromEnvironment() ?? NSSize(width: 1080, height: 720)
        window.setContentSize(size)
        window.orderBack(nil)
        FullScreenWindow.native = false   // 全屏显示远程会话的场景只看排版：窗口进了系统的全屏就到另一个桌面去了
        PhoneLoginWindow.shared.quiet = true
        model.refreshUsage(manual: false)
        model.refreshLive()
        // 第一次打开时的卡片教程先关掉（它自己有场景 tutorial）
        guide.finishTutorial()
        if ProcessInfo.processInfo.environment["CCA_GUI_SNAPSHOT_TIPS"] == "0" {
            for tip in TipCard.ID.allCases { guide.dismiss(tip) }
        }
        try? await Task.sleep(nanoseconds: 2_500_000_000)
        // 演示模式的引导只记在内存里：连上时自己弹的（教程、更新了什么，看 SplitView 的 .task 和上面 finishTutorial 谁先）都关掉，
        // 不然每张都盖着它（教程、更新了什么各有自己的场景）
        guide.sheet = nil

        func first(_ t: ToolID, _ match: (Account) -> Bool) -> AccountRef? {
            model.accounts(t).first(where: match)?.ref
        }
        let scenes: [Scene] = [
            Scene(name: "claude") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.login == .loggedIn && !$0.isAPI }.map { .account($0) }
                if let r = m.selection?.account { m.refreshDevices(r, manual: true) }   // 窗口在后面，不算看得见：「设备」自己查一次
            },
            Scene(name: "claude-loggedout") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.login != .loggedIn && !$0.isAPI }.map { .account($0) }
            },
            Scene(name: "account-mail") { m in
                m.tool = .claude
                if let r = first(.claude, { $0.can.mail && $0.mail?.configured == true }) {
                    m.selection = .account(r)
                    m.refreshMail(r)   // 拉一次登录邮件，列表展开（窗口在后面，不自动拉）
                }
            },
            Scene(name: "account-mail-forwarder") { m in
                m.tool = .claude
                if let r = first(.claude, { $0.mail?.trustsForwarder == true }) {
                    m.selection = .account(r)   // 开了「信任转发中转」：警示行 + 列表里「经可信中转（不安全）」的那封
                    m.refreshMail(r)
                }
            },
            Scene(name: "account-mail-team") { m in
                m.tool = .claude
                if let r = first(.claude, { $0.mail?.teamForwarders?.local != nil }) {
                    m.selection = .account(r)   // Team 给的账号：照 Team 的名单信任转发中转（没有开关）+ 这台 Mac 以前登记、不算数了的那一行
                }
            },
            // 账号页最下面的「浏览器」（看滚到底的那张）：启用了独立浏览器、和 Team 定的一致；没启用、用着 Google Chrome；在用自己的配置、和 Team 定的不一样
            Scene(name: "account-browser") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.browser?.config?.state == .synced }.map { .account($0) }
            },
            Scene(name: "account-browser-chrome") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.browser?.usesChrome == true }.map { .account($0) }
            },
            Scene(name: "account-browser-differs") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.browser?.config?.state == .differs }.map { .account($0) }
            },
            // 账号页的「iOS 登录」：手机是 Team 指定的（看滚到底的那张）
            Scene(name: "account-ios") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.iosLogin?.isTeamPhone == true }.map { .account($0) }
            },
            Scene(name: "claude-api") { m in
                m.tool = .claude
                m.selection = first(.claude) { $0.isAPI && $0.health != nil }.map { .account($0) }
            },
            Scene(name: "routing") { m in
                m.selection = .routing
            },
            // 同一页下面的「代理中转」（PROTOCOL 2.5）：窗口高一些才看得到，测过延迟、正在填优选 IP
            Scene(name: "routing-relay") { m in
                window.setContentSize(NSSize(width: 1080, height: 1400))
                m.selection = .routing
                if let t = m.relayTeams(.router).first, let n = t.relays.last(where: \.cf) {
                    m.relayDraft = .init(team: t.team, place: .router, node: n.name, text: n.ips.prefix(2).joined(separator: " "))
                }
                m.testRelays(.router)
            },
            Scene(name: "codex") { m in
                guard m.visibleTools.contains(.codex) else { return }
                m.tool = .codex
                m.selection = first(.codex) { _ in true }.map { .account($0) }
            },
            // Antigravity：CCA_GUI_FIXTURE_HELLO=hello_agy.json CCA_GUI_FIXTURE_STATE=state_agy.json 时才有
            Scene(name: "agy") { m in
                guard m.visibleTools.contains(.agy) else { return }
                m.tool = .agy
                m.selection = first(.agy) { $0.login == .loggedIn }.map { .account($0) }
            },
            Scene(name: "empty") { m in
                m.tool = .claude
                m.selection = nil
            },
            Scene(name: "office") { m in
                m.selection = .office
            },
            // 紧凑的总览（一个账号一行）：截完改回卡片（见下面），后面的场景照旧
            Scene(name: "office-compact") { m in
                m.officeLayout = .compact
                m.selection = .office
            },
            // 「共享与同步」页的「浏览器」：所有账号的浏览器，网站看到的是什么样的电脑、上次备份和自动同步
            Scene(name: "browsers") { m in
                m.openSharing(.browsers)
            },
            // 「账号风控」页的「风险检测」「SafeGuard」和「Claude 墓碑」
            Scene(name: "risk") { m in
                m.openRisk(.check)
            },
            Scene(name: "safeguard") { m in
                m.openRisk(.safeguard)
            },
            Scene(name: "cemetery") { m in
                m.openRisk(.cemetery)
            },
            // 只看一组，夜景上指着一块碑；按来源的
            Scene(name: "cemetery-ultra") { m in
                cemeteryFocus = m.state?.cemetery?.tombs.first { $0.planGroup == .ultra }?.id
                m.openRisk(.cemetery)
                m.cemeteryGroupID = CemeteryPlan.ultra.rawValue
            },
            Scene(name: "cemetery-source") { m in
                m.openRisk(.cemetery)
                m.cemeteryAxis = .source
            },
            Scene(name: "client-updates") { m in
                m.selection = .clientUpdates
            },
            Scene(name: "stats") { m in
                m.selection = .usageStats
            },
            // 折合金额：侧栏的「折合金额」页（所有设备按周、宽窗口、按日、本机、另一台设备），账号页的「折合金额」（按周、按日、本机、
            // 另一台设备、还没有记录、ChatGPT 账号）。看哪台设备、按周 / 按日是两页共用的设置，每个场景都自己设好
            Scene(name: "cost") { m in
                m.costScope = .all
                m.costGranularity = .week
                m.selection = .costStats
            },
            Scene(name: "cost-wide") { m in
                window.setContentSize(NSSize(width: 1680, height: 1000))
                m.costScope = .all
                m.costGranularity = .week
                m.selection = .costStats
            },
            Scene(name: "cost-day") { m in
                m.costScope = .all
                m.costGranularity = .day
                m.selection = .costStats
            },
            Scene(name: "cost-me") { m in
                m.costScope = .me
                m.costGranularity = .week
                m.selection = .costStats
            },
            // 另一台设备：设备菜单里本机下面的第一台（演示数据里是 alice-mini，只用过一个账号）
            Scene(name: "cost-device") { m in
                m.costScope = m.state?.costTotal?.otherDevices.first.map { .device($0.id) } ?? .all
                m.costGranularity = .day
                m.selection = .costStats
            },
            // 只有认不出账号的用量的那台设备（演示数据里是 lab-studio，设备菜单里的最后一台）：一个账号都不列，只有「认不出账号」那一组
            Scene(name: "cost-orphan-device") { m in
                m.costScope = m.state?.costTotal?.otherDevices.last.map { .device($0.id) } ?? .all
                m.costGranularity = .week
                m.selection = .costStats
            },
            // 「会话与评审」页的用量（侧栏「折合金额」下面那一页，按工具分组）：展开第一个评审过的会话和两个账号用过的那个（补上的、估算的都有）
            Scene(name: "cost-sessions") { m in
                let list = m.state?.costSessions ?? []
                CostSessionsPage.openAtStart = Set([list.first { $0.reviewed != nil }, list.first { $0.accounts.count > 1 }].compactMap { $0?.id })
                m.sessionsView = .usage
                m.costSessionOrder = .time
                m.selection = .costSessions
            },
            // 同一页按金额排（cca 给的 cost_sessions_by_usd：演示数据里最前面是 20 天以前的一个会话，按时间排在最后）
            Scene(name: "cost-sessions-usd") { m in
                m.sessionsView = .usage
                m.costSessionOrder = .usd
                m.selection = .costSessions
            },
            // 同一页的评审导图：一个会话请过两个评审、一个的对话在账号列表里找不到账号了、一个 Codex 的会话请的是 Claude 账号、一个没评成；
            // 顶上的「并行评审怎么用」收着（有评过的会话）
            Scene(name: "review-map") { m in
                m.sessionsView = .map
                m.selection = .costSessions
            },
            // 同一页，「并行评审怎么用」展开着（截完改回没点过）
            Scene(name: "review-map-guide") { m in
                m.sessionsView = .map
                m.selection = .costSessions
                m.reviewGuideOpen = true
            },
            Scene(name: "account-cost") { m in
                m.costScope = .all
                m.costGranularity = .week
                if let r = first(.claude, { ($0.cost?.devices.count ?? 0) >= 2 }) { m.showCost(r) }
            },
            Scene(name: "account-cost-day") { m in
                m.costScope = .all
                m.costGranularity = .day
                if let r = first(.claude, { ($0.cost?.devices.count ?? 0) >= 2 }) { m.showCost(r) }
            },
            Scene(name: "account-cost-me") { m in
                m.costScope = .me
                m.costGranularity = .week
                if let r = first(.claude, { ($0.cost?.devices.count ?? 0) >= 2 }) { m.showCost(r) }
            },
            // 很久没同步上来的那台设备（演示数据里是 office-imac）：账号页说它哪天以后的还没同步上来
            Scene(name: "account-cost-device") { m in
                m.costScope = m.state?.costTotal?.otherDevices.first(where: { $0.stale && !$0.revoked }).map { .device($0.id) } ?? .all
                m.costGranularity = .week
                if let r = first(.claude, { ($0.cost?.devices.count ?? 0) >= 2 }) { m.showCost(r) }
            },
            Scene(name: "account-cost-empty") { m in
                m.costScope = .all
                if let r = first(.claude, { $0.can.cost && $0.cost == nil }) { m.showCost(r) }
            },
            Scene(name: "account-cost-codex") { m in
                guard m.visibleTools.contains(.codex) else { return }
                m.costScope = .all
                m.costGranularity = .week
                if let r = first(.codex, { $0.cost != nil }) { m.showCost(r) }
            },
            // 远程会话：列表（这台 Mac 上的、配对过的机器上的、配对过的机器）；接入一个会话（页顶多出一排：会话列表、这个终端）；
            // 再接入一个只看的（两个终端都接着，显示的是新的）；回到会话列表（两个照样接着：那两行是「已接入」「切换」）。演示数据是一屏示意
            Scene(name: "remote") { m in
                m.closeAllRemoteTerminals()
                m.selection = .remoteSessions
                m.refreshRemote(manual: true)   // 窗口在后面，不算看得见：自己查一次
            },
            Scene(name: "remote-terminal") { m in
                m.selection = .remoteSessions
                if let s = m.remote.doc?.sessions.first(where: { !$0.isLocal && $0.attachable && $0.access == .control }) {
                    m.attachRemote(s, readOnly: false)
                }
            },
            Scene(name: "remote-terminal-view") { m in
                m.selection = .remoteSessions
                if let s = m.remote.doc?.sessions.first(where: { $0.attachable && $0.access == .view }) {
                    m.attachRemote(s, readOnly: true)
                }
            },
            Scene(name: "remote-tabs-list") { m in
                m.selection = .remoteSessions
                m.showRemoteList()
            },
            // 开着的终端多得一排放不下：会话列表钉在最左边，终端那几格横着滚、被挡住的一头淡出去，正显示的（最后接入的）滚到看得见的地方，
            // 最右边多出「全部 N 个」。演示数据里只有几个会话：照着它们再编出十来个（只在截图里）
            Scene(name: "remote-tabs-many") { m in
                m.selection = .remoteSessions
                let base = (m.remote.doc?.sessions ?? []).filter(\.attachable)
                guard !base.isEmpty else { return }
                for i in 1...12 {
                    var s = base[i % base.count]
                    s.id = String(repeating: "d", count: 24) + String(format: "%08d", i)
                    s.short = String(s.id.suffix(8))
                    s.cwd = "~/projects/app-\(i)"
                    m.attachRemote(s, readOnly: false)
                }
            },
            // 还是那一排，换到第一个终端：正显示的那一格（背后那块玻璃）在左头，右头淡出去
            Scene(name: "remote-tabs-many-first") { m in
                if let t = m.remoteTerminals.first { m.showRemoteTerminal(t) }
            },
            // 全屏显示一个终端（只看排版：截图时窗口不进系统的全屏，工具栏照常在），再让它断开（终端上面浮着的一排：重新接入、关闭、退出全屏）
            Scene(name: "remote-terminal-full") { m in
                if let t = m.remoteTerminals.first { m.showRemoteTerminal(t) }
                m.setRemoteFullScreen(true)
            },
            Scene(name: "remote-terminal-full-ended") { m in
                m.remoteTerminal?.close()
            },
            // 评审有意见等着定的 Codex 会话（演示数据里这台 Mac 上的那个队员）：接着它的终端上面那一排「交给 ChatGPT」「不交」；
            // 再全屏：浮在终端上面的那一排（「按 ⌘⏎ 退出全屏」的提示接在它下面）。会话那一行底下的那一排在 remote 场景里
            Scene(name: "remote-review") { m in
                m.closeAllRemoteTerminals()
                m.selection = .remoteSessions
                if let s = m.remote.doc?.sessions.first(where: { m.remoteReview($0) != nil && $0.attachable }) { m.attachRemote(s, readOnly: false) }
            },
            Scene(name: "remote-review-full") { m in
                m.setRemoteFullScreen(true)
            },
            // 接着一个正共享着的会话（演示数据里这台 Mac 上的领队）：终端上面多一行共享给了谁。会话那一行底下的在 remote 场景里
            Scene(name: "remote-shared") { m in
                m.closeAllRemoteTerminals()
                m.selection = .remoteSessions
                if let s = m.remote.doc?.sessions.first(where: { !$0.shares.isEmpty && $0.attachable }) { m.attachRemote(s, readOnly: false) }
            },
            // 「远程会话」页的「定时任务」（PROTOCOL 9.8）
            Scene(name: "schedule") { m in
                m.remoteView = .schedule
                m.selection = .remoteSessions
                m.refreshSchedule()
            },
            Scene(name: "remote-off") { m in
                m.closeAllRemoteTerminals()
                m.selection = .office
            },
            // 共享与同步：Team（书房组的管理员、被设计组移除了）
            Scene(name: "sharing") { m in
                m.openSharing(.team)
            },
            // Team：这台设备在两个 Team 里（一个是管理员：展开着设备和账号；一个被管理员移除了）
            Scene(name: "teams") { m in
                m.teamFilter = .all
                m.openSharing(.team)
                if let t = m.teams.first(where: \.isAdmin), !m.teamExpanded.contains(t.id) { m.toggleTeam(t) }
            },
            // 浏览器服务展开着（哪些账号用独立浏览器、给它们定的配置），各档的对照弹出来
            Scene(name: "teams-browser") { m in
                m.openSharing(.team)
                for t in m.teams where m.teamExpanded.contains(t.id) { m.toggleTeam(t) }
                if let t = m.teams.first(where: \.isAdmin), !m.teamBrowserOpen.contains(t.id) { m.toggleTeamBrowser(t) }
            },
            Scene(name: "teams-browser-plans") { m in
                m.browserPlansShown = m.teams.first(where: \.isAdmin)?.id
            },
            // 按 Team 筛选：侧栏和总览只剩这个 Team 给的账号（截完改回全部，见下面）
            Scene(name: "team-filter") { m in
                m.tool = .claude
                if let t = m.teams.first { m.teamFilter = .team(t.id) }
                m.selection = .office
            },
            // 页顶「另一份 cca App」的提示条：开着的（内置代理的内核在那边）、没开着还留在那里的；截完去掉，见下面
            Scene(name: "other-copy") { m in
                m.selection = .office
                m.otherCopies = [OtherCopy(path: "/Applications/cca.app", running: true),
                                 OtherCopy(path: NSHomeDirectory() + "/Downloads/cca.app", running: false)]
            },
            // 置顶（演示模式不存进设置）：放在最后，别的场景不受影响
            Scene(name: "pinned") { m in
                m.tool = .claude
                if let a = m.accounts(.claude).last(where: { !$0.isAPI && $0.login == .loggedIn }), !m.isOnTop(a) { m.setOnTop(a, true) }
                m.selection = .office
            },
        ]
        /// 按名字找场景（别按下标：中间加了场景，下标就对不上了）
        func scene(_ name: String) -> @MainActor (AppModel) -> Void {
            guard let s = scenes.first(where: { $0.name == name }) else { fatalError("snapshot: 没有场景 \(name)") }
            return s.apply
        }
        let only = Set((ProcessInfo.processInfo.environment["CCA_GUI_SNAPSHOT_SCENES"] ?? "")
            .split(separator: ",").map(String.init))
        let appearances: [(String, NSAppearance.Name)] = [("light", .aqua), ("dark", .darkAqua)]
        for scene in scenes where only.isEmpty || only.contains(scene.name) {
            window.setContentSize(size)   // 宽窗口的场景自己再放大
            scene.apply(model)
            if scene.name == "routing" || scene.name.hasPrefix("office") { model.refreshLive() }
            // 换掉前面开着的终端（标签淡出淡入、新终端写出演示的那一屏）、全屏时浮出「按 ⌘⏎ 退出全屏」：等动画走完再截
            if scene.name.hasPrefix("remote-review") { try? await Task.sleep(nanoseconds: 1_000_000_000) }
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                try? await Task.sleep(nanoseconds: 900_000_000)
                await capture(window, to: dir.appendingPathComponent("\(scene.name)-\(label).png"))
                // 代理中转在分流页最下面，「浏览器」「iOS 登录」在账号页最下面，管理员的「登录用的 iPhone」在共享页的下半页，别人共享给你的会话、配对过的机器
                // 在远程会话页的下半页，窗口又高不过屏幕（再高系统会压回来）：再截一张滚到底的（…-more），截完滚回顶上。「Claude 墓碑」有好几屏，一屏一屏地截（…-more、…-more2）；「定时任务」、Gemini 的账号页也是
                // （「模型检测」「实际模型」在中间）
                let pages = scene.name.hasPrefix("cemetery") || scene.name == "schedule" || (scene.name == "agy" && model.visibleTools.contains(.agy))
                if pages || ["routing-relay", "account-ios", "teams", "remote"].contains(scene.name) || scene.name.hasPrefix("account-browser"), let scroll = tallestScroll(in: window.contentView), let doc = scroll.documentView {
                    let step = scroll.contentView.bounds.height - 200, far = doc.frame.height - scroll.contentView.bounds.height, start = scroll.contentView.bounds.origin
                    let stops = (pages ? Array(stride(from: step, to: far, by: step)) : []) + [far]
                    for (i, y) in stops.enumerated() {
                        doc.scroll(NSPoint(x: 0, y: doc.isFlipped ? y : far - y))
                        try? await Task.sleep(nanoseconds: 600_000_000)
                        await capture(window, to: dir.appendingPathComponent("\(scene.name)-more\(i > 0 ? "\(i + 1)" : "")-\(label).png"))
                    }
                    scroll.contentView.scroll(to: start)
                }
            }
            if scene.name.hasPrefix("cemetery") {
                cemeteryFocus = nil
                model.cemeteryAxis = .plan
                model.cemeteryGroupID = nil
            }
            if scene.name == "team-filter" { model.teamFilter = .all }
            if scene.name == "teams-browser-plans" { model.browserPlansShown = nil }
            if scene.name == "other-copy" { model.otherCopies = [] }
            if scene.name == "routing-relay" { model.relayDraft = nil }
            if scene.name == "cost-sessions" { CostSessionsPage.openAtStart = [] }
            if scene.name == "cost-sessions-usd" { model.costSessionOrder = .time }
            if scene.name == "review-map" || scene.name == "review-map-guide" { model.sessionsView = .usage }
            if scene.name == "review-map-guide" { model.reviewGuideOpen = nil }
            if scene.name == "office-compact" { model.officeLayout = .cards }
        }
        // 显示细节时的账号页、分流页
        if only.isEmpty || only.contains("details") {
            guide.toggleDetails()
            let costDetails: @MainActor (AppModel) -> Void = { m in
                m.costScope = .all
                m.costGranularity = .week
                if let r = first(.claude, { ($0.cost?.devices.count ?? 0) >= 2 }) { m.showCost(r) }
            }
            for (scene, apply) in [("claude-details", scene("claude")), ("routing-details", scene("routing")),
                                   ("account-cost-details", costDetails)] {
                apply(model)
                NSApp.appearance = NSAppearance(named: .aqua)
                try? await Task.sleep(nanoseconds: 900_000_000)
                await capture(window, to: dir.appendingPathComponent("\(scene)-light.png"))
            }
            guide.toggleDetails()
        }
        // 直接改别名：名字变成输入框
        if only.isEmpty || only.contains("rename"), let ref = first(.claude, { $0.login == .loggedIn && !$0.isAPI }) {
            model.beginRename(ref)
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                await capture(window, to: dir.appendingPathComponent("rename-\(label).png"))
            }
            model.cancelRename()
            try? await Task.sleep(nanoseconds: 600_000_000)
        }
        // 在配对过的另一台机器上新建会话（PROTOCOL 9.5）：那台机器那一组的「新建会话…」打开的弹层（选上第一个能带开场白的模板、
        // 最近用过的第一个项目、能挑的第一个账号，写了一句开场白）
        if only.isEmpty || only.contains("remote-launch") {
            model.selection = .remoteSessions
            if model.remote.doc == nil { model.refreshRemote(manual: true) }
            for _ in 0..<30 where model.remote.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
            if let l = model.remotePeerLaunchers.first(where: \.online) {
                model.newRemoteSession(on: l)
                if case .remoteLaunch(let d)? = model.sheet {
                    if d.template == nil { model.chooseRemoteTemplate(d, l.templates.first(where: \.line)?.id) }
                    for _ in 0..<30 where d.picksProject && d.projects == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
                    if d.project == nil { d.project = d.projects?.dirs.first }
                    if d.account == nil { d.account = d.choices?.first?.id }
                    d.line = "先跑一遍测试"
                }
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("remote-launch-\(label).png"))
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
        }
        // 会话共享（PROTOCOL 9.7）：「共享…」弹层。给 Team 里的设备（挑了一台、能操作），给 Team 外面的人（还没开链接、开好了）
        if only.isEmpty || only.contains("remote-share") {
            model.selection = .remoteSessions
            if model.remote.doc == nil { model.refreshRemote(manual: true) }
            for _ in 0..<30 where model.remote.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
            if let s = model.remote.doc?.sessions.first(where: { model.canShareRemote($0) }) {
                model.openRemoteShare(s)
                if case .remoteShare(let d)? = model.sheet {
                    for _ in 0..<30 where d.members == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
                    for step in ["remote-share", "remote-share-outside", "remote-share-link"] {
                        switch step {
                        case "remote-share":
                            if let m = d.members?.dropFirst().first { d.choose(m, true) }
                            d.control = true
                        case "remote-share-outside": d.outside = true
                        default:
                            model.makeRemoteShareLink(d)
                            for _ in 0..<50 where d.link == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
                        }
                        for (label, appearance) in appearances {
                            NSApp.appearance = NSAppearance(named: appearance)
                            try? await Task.sleep(nanoseconds: 1_000_000_000)
                            if let sheet = window.attachedSheet {
                                await capture(sheet, to: dir.appendingPathComponent("\(step)-\(label).png"))
                            }
                        }
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
        }
        // 改远程启动的模板（PROTOCOL 9.4）：另外设了模型、思考强度、快速模式的那一个（没有就第一个）的「修改…」弹层
        if only.isEmpty || only.contains("remote-template") {
            model.selection = .remoteSessions
            if model.remoteTemplates.doc == nil { model.refreshRemoteTemplates() }
            for _ in 0..<30 where model.remoteTemplates.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
            let templates = model.remoteTemplates.doc?.templates ?? []
            if let t = templates.first(where: { $0.model != nil && $0.effort != nil }) ?? templates.first {
                model.editRemoteTemplate(t)
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("remote-template-\(label).png"))
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
        }
        // 定时任务（PROTOCOL 9.8）：从现成的加一个（「看看会用哪个」问好了）、改一个、一次运行的详情（改动还没定）
        if only.isEmpty || only.contains("schedule-sheets") {
            model.remoteView = .schedule
            model.selection = .remoteSessions
            model.refreshSchedule()
            if model.remoteTemplates.doc == nil { model.refreshRemoteTemplates() }
            for _ in 0..<50 where model.schedule.doc == nil || model.remoteTemplates.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
            for step in ["schedule-new", "schedule-edit", "schedule-run"] {
                if step == "schedule-new" {
                    model.newScheduleTask(model.schedule.doc?.preset("docs"))
                    if case .scheduleTask(let d)? = model.sheet {
                        d.dir = "/Users/me/projects/site"
                        model.loadSchedulePicks(d)
                        for _ in 0..<50 where d.picks == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
                    }
                } else if step == "schedule-edit" {
                    if let t = model.schedule.doc?.task("3c4d5e6f") { model.editScheduleTask(t) }
                } else if let r = model.schedule.doc?.runs.first(where: \.decide) {
                    model.openScheduleRun(r)
                }
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("\(step)-\(label).png"))
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
            model.remoteView = .sessions
        }
        // 开协作（PROTOCOL 9.6）：「开协作…」的弹层，领队是第一个账号，圈了两个登录着的账号
        if only.isEmpty || only.contains("swarm") {
            model.selection = .remoteSessions
            model.newSwarm()
            if case .swarm(let d)? = model.sheet {
                if d.dir.isEmpty { d.dir = "/Users/me/projects/site" }
                for a in model.swarmAccounts.filter({ !d.isLead($0) && $0.login == .loggedIn }).prefix(2) { d.setAllowed(a, true) }
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("swarm-\(label).png"))
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
        }
        // 协作的看板（PROTOCOL 9.6）：夹具里那次协作的「看板」，展开第一条另存了全文的
        if only.isEmpty || only.contains("swarm-board") {
            model.selection = .remoteSessions
            model.openSwarmBoard("0a1b2c3d4e5f6a7b")
            if case .swarmBoard(let b)? = model.sheet {
                for _ in 0..<30 where b.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
                if let e = b.doc?.entries.first(where: \.full) { model.toggleSwarmBoardEntry(b, e) }
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("swarm-board-\(label).png"))
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
        }
        // 判别器的偏好表（PROTOCOL 9.6）：「判别器…」，在改「只读代码」那一类
        if only.isEmpty || only.contains("swarm-route") {
            model.selection = .remoteSessions
            model.openSwarmRoute()
            if case .swarmRoute(let d)? = model.sheet {
                for _ in 0..<30 where d.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
                if let k = d.doc?.kind(.review) { d.edit(k) }
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("swarm-route-\(label).png"))
                    }
                }
                model.dismissSheet()
                try? await Task.sleep(nanoseconds: 600_000_000)
            }
        }
        // 卡片教程：每一步截一张弹层（浅色、深色）
        if only.isEmpty || only.contains("tutorial") {
            for step in 0..<TutorialCard.all.count {
                guide.openTutorial()
                guide.step = step
                for (label, name) in appearances {
                    NSApp.appearance = NSAppearance(named: name)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("tutorial-\(step + 1)-\(label).png"))
                    }
                }
            }
            guide.sheet = nil
            try? await Task.sleep(nanoseconds: 600_000_000)
        }
        // 在 App 里问完的流程（提问会话）：每一页截一张弹层，在 iOS 设备上登录的截它自己的窗口（CCA_GUI_FIXTURES 里的 flow_*.flow）。写 flow 是
        // 全部，也能只写其中几个的名字
        if only.isEmpty || only.contains(where: { $0.hasPrefix("flow") }) {
            func demo(_ name: String, _ title: String) -> Handoff { Handoff(arguments: [name], title: title, inApp: true) }
            func ios(_ key: String) -> Handoff { .iosLogin(prefix: [], key: key, name: "grace@example.com", relogin: true) }
            let add = Handoff.addAccount(prefix: [], product: "Claude")
            let flows: [(String, Handoff, Int)] = [
                ("flow-add", add, 0), ("flow-add-error", add, 1), ("flow-add-node", add, 2),
                ("flow-api", .addAPI(), 0), ("flow-api-node", .addAPI(), 1),
                ("flow-key", .apiKey(prefix: [], key: "kimi", name: "kimi"), 0),
                ("flow-router", .routerSetup, 0), ("flow-router-password", .routerSetup, 1), ("flow-router-nodes", .routerSetup, 2),
                ("flow-local", .localSetup, 0),
                ("flow-onboard", .onboard, 0), ("flow-onboard-join", .onboard, 1), ("flow-onboard-net", .onboard, 2),
                ("flow-onboard-add", .onboard, 3),
                ("flow-edit", .edit(prefix: []), 0),
                ("flow-rm", .remove(prefix: [], key: "bob", name: "工作"), 0),
                ("flow-remote-pair", .remotePair, 0), ("flow-remote-pair-code", .remotePair, 1), ("flow-remote-join", .remoteJoin, 0),
                ("flow-remote-pair-web", .remotePairWeb, 1),
                ("flow-team-new", .teamNew, 0), ("flow-team-accounts", .teamNew, 1),
                ("flow-team-deploy", .teamDeploy(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 0),
                ("flow-team-password", .teamDeploy(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 1),
                ("flow-team-entry-add", .teamEntryAdd(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 0),
                ("flow-team-entry-rm", .teamEntryRemove(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", host: "entry.example.com:18445"), 0),
                ("flow-team-entry-use", .teamEntryUse(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 0),
                ("flow-browser-setup", .browserSetup(prefix: [], key: "bob", name: "工作"), 0),
                ("flow-browser-config", .browserConfigSet(prefix: [], key: "bob", name: "工作"), 0),
                ("flow-browser-config-os", .browserConfigSet(prefix: [], key: "bob", name: "工作"), 1),
                ("flow-team-activate", .teamActivate(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", code: true), 0),
                ("flow-team-upgrade", .teamUpgrade(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 0),
                ("flow-team-pay", .teamUpgrade(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 1),
                ("flow-team-ios", .teamIOS(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", account: "grace@example.com"), 0),
                ("flow-team-ios-host", .teamIOSHost(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 0),
                ("flow-team-ios-resolver", .teamIOSHost(team: "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"), 1),
                // 在 iOS 设备上登录：停下来要人验证（画面里能操作）、cca 在操作（只能看）、这次没有画面、没登录成
                ("flow-ios-verify", ios("grace@example.com"), 0), ("flow-ios", ios("grace@example.com"), 1),
                ("flow-ios-nopicture", ios("demo-ios-nopicture"), 0), ("flow-ios-failed", ios("demo-ios-failed"), 0),
                ("flow-working", demo("demo-working", "添加 Claude 账号"), 0),
                ("flow-warned", demo("demo-warned", "添加 Claude 账号"), 0),
                ("flow-failed", demo("demo-failed", "添加第三方 API 账号"), 0),
            ]
            for (name, handoff, pages) in flows where only.isEmpty || only.contains("flow") || only.contains(name) {
                model.run(handoff)
                try? await Task.sleep(nanoseconds: 500_000_000)
                for _ in 0..<pages {
                    guard let f = handoff.onPhone ? model.phoneLogin?.flow : model.flow, case .asking(let e) = f.phase else { break }
                    for x in e.fields {
                        if x.kind == .secret { f.setSecret(x.id, "demo-demo") } else if (f.draft[x.id] ?? "").isEmpty { f.draft[x.id] = "demo" }
                    }
                    f.submit()
                    try? await Task.sleep(nanoseconds: 400_000_000)
                }
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let shown = handoff.onPhone ? PhoneLoginWindow.shared.window : window.attachedSheet {
                        await capture(shown, to: dir.appendingPathComponent("\(name)-\(label).png"))
                    }
                }
                model.flow?.cancel()
                model.closePhoneLogin()
                model.phoneLogin?.flow.stop()
                try? await Task.sleep(nanoseconds: 700_000_000)
            }
            // 在 iOS 设备上登录着：别的照常用。停下来等人时那个账号的页面、总览，cca 在操作时的菜单栏面板
            if only.isEmpty || only.contains("flow") || only.contains("flow-ios-main"), let a = first(.claude, { $0.can.iosLogin && !$0.isAPI }) {
                model.tool = .claude
                model.run(.iosLogin(prefix: [], key: a.key, name: model.accountName(a), relogin: true))
                try? await Task.sleep(nanoseconds: 500_000_000)
                for (name, item) in [("flow-ios-account", SidebarItem.account(a)), ("flow-ios-office", .office)] {
                    model.selection = item
                    for (label, appearance) in appearances {
                        NSApp.appearance = NSAppearance(named: appearance)
                        try? await Task.sleep(nanoseconds: 1_000_000_000)
                        await capture(window, to: dir.appendingPathComponent("\(name)-\(label).png"))
                    }
                }
                model.phoneLogin?.flow.submit()
                try? await Task.sleep(nanoseconds: 400_000_000)
                for (label, appearance) in appearances {
                    NSApp.appearance = NSAppearance(named: appearance)
                    let panel = menuPanel(model: model)
                    try? await Task.sleep(nanoseconds: 900_000_000)
                    await capture(panel, to: dir.appendingPathComponent("flow-ios-menubar-\(label).png"))
                    panel.close()
                }
                model.phoneLogin?.flow.stop()
                try? await Task.sleep(nanoseconds: 700_000_000)
            }
        }
        // 更新了什么：每个版本一张（WhatsNew.all：开发版里还没发布的那一版也截）
        if only.isEmpty || only.contains("whatsnew") {
            guide.showWhatsNew(WhatsNew.all)
            for i in WhatsNew.all.indices {
                guide.step = i
                for (label, name) in appearances {
                    NSApp.appearance = NSAppearance(named: name)
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    if let sheet = window.attachedSheet {
                        await capture(sheet, to: dir.appendingPathComponent("whatsnew-\(i + 1)-\(label).png"))
                    }
                }
            }
            guide.sheet = nil
            try? await Task.sleep(nanoseconds: 600_000_000)
        }
        // 检查更新找到新版本：窗口顶上的提示条（演示数据的 update.json；放在后面，前面的场景不带它）
        if only.isEmpty || only.contains("update") {
            model.selection = .office
            model.checkForUpdates(manual: false)
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                await capture(window, to: dir.appendingPathComponent("update-\(label).png"))
            }
        }
        // 工位画廊：每种状态 × 几种档位（调插画用，不依赖演示数据）
        if only.isEmpty || only.contains("gallery") {
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                let panel = galleryPanel(model: model, guide: guide)
                try? await Task.sleep(nanoseconds: 1_200_000_000)
                await capture(panel, to: dir.appendingPathComponent("gallery-\(label).png"))
                panel.close()
            }
        }
        if only.isEmpty || only.contains("menubar") {
            model.tool = .claude
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                let panel = menuPanel(model: model)
                try? await Task.sleep(nanoseconds: 900_000_000)
                await capture(panel, to: dir.appendingPathComponent("menubar-\(label).png"))
                panel.close()
            }
        }
        // 设置窗口（外观、终端、状态栏里的本次金额、Codex 自动审查的等效模型、模型检测的阈值、通知……）。比窗口高的那一截在里面滚着看：
        // 再截一张滚到底的（settings-more）
        if only.isEmpty || only.contains("settings") {
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                let panel = settingsPanel(model: model, guide: guide)
                try? await Task.sleep(nanoseconds: 900_000_000)
                await capture(panel, to: dir.appendingPathComponent("settings-\(label).png"))
                if let scroll = panel.contentView.flatMap(scrollView(in:)), let doc = scroll.documentView,
                   doc.frame.height > scroll.contentView.bounds.height + 1 {
                    doc.scroll(NSPoint(x: 0, y: doc.isFlipped ? doc.frame.height - scroll.contentView.bounds.height : 0))
                    try? await Task.sleep(nanoseconds: 600_000_000)
                    await capture(panel, to: dir.appendingPathComponent("settings-more-\(label).png"))
                }
                panel.close()
            }
        }
        // 在设置窗口的中间、上面两张都看不全的三节，各另截一张：「并行评审」（导图顶上「评审设置…」弹出来的那一块，和设置窗口里的是同一个）、「会话限制」、
        // 「账号风控」
        let sections: [(name: String, panel: () -> NSPanel)] = [
            ("settings-review", { sectionPanel("评审设置", model: model) { ReviewerSection() } }),
            ("settings-limits", { sectionPanel("会话限制", model: model) { SessionLimitsSection() } }),
            ("settings-risk", { sectionPanel("账号风控", model: model) { RiskSettingsSection() } }),
        ]
        for one in sections where only.isEmpty || only.contains("settings") || only.contains(one.name) {
            for (label, name) in appearances {
                NSApp.appearance = NSAppearance(named: name)
                let panel = one.panel()
                try? await Task.sleep(nanoseconds: 900_000_000)
                await capture(panel, to: dir.appendingPathComponent("\(one.name)-\(label).png"))
                panel.close()
            }
        }
        // 「增强对比度」（系统的辅助功能设置）：几页换成高对比度的外观再截（自己画的淡底、细线、提示条的边要更清楚；玻璃由系统处理）
        if only.isEmpty || only.contains("contrast") {
            let contrast: [(String, NSAppearance.Name)] = [("light", .accessibilityHighContrastAqua), ("dark", .accessibilityHighContrastDarkAqua)]
            for name in ["claude", "routing", "office", "remote-tabs-many"] {
                scene(name)(model)
                for (label, appearance) in contrast {
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 900_000_000)
                    await capture(window, to: dir.appendingPathComponent("\(name)-contrast-\(label).png"))
                }
            }
        }
        // 浮着的提示（内容区底部的一块玻璃）：成功的、要注意的各一张。放在最后：它 5 秒后才自己收起，免得盖住别的场景
        if only.isEmpty || only.contains("toast") {
            model.closeAllRemoteTerminals()
            scene("claude")(model)
            let toasts: [(String, String, Toast.Style)] = [("toast", "别名已修改：登录、资料和端口都不变", .success),
                                                           ("toast-warning", "无法打开 Ghostty，命令已复制，可以粘贴到其他终端中运行", .warning)]
            for (name, text, style) in toasts {
                for (label, appearance) in appearances {
                    model.showToast(text, style)
                    NSApp.appearance = NSAppearance(named: appearance)
                    try? await Task.sleep(nanoseconds: 900_000_000)
                    await capture(window, to: dir.appendingPathComponent("\(name)-\(label).png"))
                }
            }
            // 显示着还接着的远程终端（没全屏）时：浮在终端那一块的顶上，不压着上面的标签条、最下面的输入框（ToastHost.overTerminal）
            scene("remote")(model)
            for _ in 0..<30 where model.remote.doc == nil { try? await Task.sleep(nanoseconds: 100_000_000) }
            scene("remote-terminal")(model)
            try? await Task.sleep(nanoseconds: 1_000_000_000)
            for (label, appearance) in appearances {
                model.showToast(toasts[0].1, toasts[0].2)
                NSApp.appearance = NSAppearance(named: appearance)
                try? await Task.sleep(nanoseconds: 900_000_000)
                await capture(window, to: dir.appendingPathComponent("toast-terminal-\(label).png"))
            }
            model.closeAllRemoteTerminals()
        }
        exit(0)
    }

    private static func sizeFromEnvironment() -> NSSize? {
        let parts = (ProcessInfo.processInfo.environment["CCA_GUI_SNAPSHOT_SIZE"] ?? "").split(separator: "x").compactMap { Double($0) }
        return parts.count == 2 ? NSSize(width: parts[0], height: parts[1]) : nil
    }

    private static func mainWindow() async -> NSWindow? {
        for _ in 0..<50 {
            if let w = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !($0 is NSPanel) }) { return w }
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
        return nil
    }

    /// 菜单栏面板的近似：圆角的毛玻璃面板里放 MenuBarContent（真正的面板由系统在点图标时弹出，没法直接截）。
    private static func menuPanel(model: AppModel) -> NSPanel {
        let host = NSHostingView(rootView: MenuBarContent().environment(model))
        let fit = host.fittingSize
        let panel = NSPanel(contentRect: NSRect(x: 260, y: 240, width: fit.width, height: fit.height),
                            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        let glass = NSGlassEffectView()
        glass.cornerRadius = 18
        glass.contentView = host
        panel.contentView = glass
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.orderBack(nil)
        return panel
    }

    /// 设置窗口的近似：SettingsView 放进一个有标题栏的面板，多高照它自己要的（`SettingsView.maxHeight` 以内；真正的设置窗口由 SwiftUI 的
    /// Settings 场景开，也是照这个高度；外观的设置用演示的那种，不碰用户的）
    private static func settingsPanel(model: AppModel, guide: Guide) -> NSPanel {
        let view = SettingsView().environment(model).environment(guide).environment(AppearanceSetting(prefs: MemoryPrefs()))
        let host = NSHostingView(rootView: view)
        let fit = host.fittingSize
        let panel = NSPanel(contentRect: NSRect(x: 60, y: 60, width: fit.width, height: fit.height),
                            styleMask: [.titled, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.title = "设置"
        panel.contentView = host
        panel.orderBack(nil)
        return panel
    }

    /// 设置窗口里的一节单独放一块（「评审设置…」弹出来的那一块也是这样写的：ReviewerLine 的弹层）
    private static func sectionPanel(_ title: String, model: AppModel, @ViewBuilder _ section: () -> some View) -> NSPanel {
        let view = Form(content: section)
            .formStyle(.grouped)
            .frame(width: 440)
            .fixedSize(horizontal: false, vertical: true)
            .environment(model)
        let host = NSHostingView(rootView: view)
        let fit = host.fittingSize
        let panel = NSPanel(contentRect: NSRect(x: 60, y: 60, width: fit.width, height: fit.height),
                            styleMask: [.titled, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.title = title
        panel.contentView = host
        panel.orderBack(nil)
        return panel
    }

    /// view 里能滚得最远的那个滚动视图（主窗口里是右边的那一页；边栏的列表放得下，滚不了多少）
    private static func tallestScroll(in view: NSView?) -> NSScrollView? {
        var best: (scroll: NSScrollView, far: CGFloat)?
        func walk(_ v: NSView) {
            if let s = v as? NSScrollView, let doc = s.documentView {
                let far = doc.frame.height - s.contentView.bounds.height
                if far > (best?.far ?? 1) { best = (s, far) }
            }
            v.subviews.forEach(walk)
        }
        if let view { walk(view) }
        return best?.scroll
    }

    /// view 里头一个滚动视图（设置窗口里是那个 Form）
    private static func scrollView(in view: NSView) -> NSScrollView? {
        if let found = view as? NSScrollView { return found }
        for sub in view.subviews {
            if let found = scrollView(in: sub) { return found }
        }
        return nil
    }

    private static func galleryPanel(model: AppModel, guide: Guide) -> NSPanel {
        let host = NSHostingView(rootView: DeskGallery().environment(model).environment(guide))
        let fit = host.fittingSize
        let panel = NSPanel(contentRect: NSRect(x: 40, y: 40, width: fit.width, height: fit.height),
                            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.contentView = host
        panel.backgroundColor = .windowBackgroundColor
        panel.orderBack(nil)
        return panel
    }

    /// 截一个窗口存成 PNG（ScrollCheck 也用）
    static func capture(_ window: NSWindow, to url: URL) async {
        do {
            let content = try await SCShareableContent.currentProcess
            guard let sw = content.windows.first(where: { $0.windowID == CGWindowID(window.windowNumber) }) else {
                FileHandle.standardError.write(Data("snapshot: 截不到窗口 \(window.windowNumber)\n".utf8))
                return
            }
            let filter: SCContentFilter
            let cfg = SCStreamConfiguration()
            if let parent = window.sheetParent,
               let ps = content.windows.first(where: { $0.windowID == CGWindowID(parent.windowNumber) }),
               let display = content.displays.first(where: { $0.frame.intersects(ps.frame) }) {
                // 弹层：单截弹层的窗口，macOS 27 给的是主窗口连同弹层、缩成弹层那么大（约 0.75 倍，字是糊的）。改成截屏幕上
                // 弹层四周各多 24 点的那一块，只合成这个 App 的这两个窗口（别的 App 的窗口挡着也不碍事），屏幕原样的分辨率
                let rect = sw.frame.insetBy(dx: -24, dy: -24).intersection(ps.frame)
                filter = SCContentFilter(display: display, including: [ps, sw])
                cfg.sourceRect = rect.offsetBy(dx: -display.frame.minX, dy: -display.frame.minY)
                cfg.width = Int(rect.width * CGFloat(filter.pointPixelScale))
                cfg.height = Int(rect.height * CGFloat(filter.pointPixelScale))
            } else {
                filter = SCContentFilter(desktopIndependentWindow: sw)
                cfg.width = Int(filter.contentRect.width * CGFloat(filter.pointPixelScale))
                cfg.height = Int(filter.contentRect.height * CGFloat(filter.pointPixelScale))
                cfg.ignoreShadowsSingleWindow = true
            }
            cfg.showsCursor = false
            let img = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: cfg)
            let rep = NSBitmapImageRep(cgImage: img)
            try rep.representation(using: .png, properties: [:])?.write(to: url)
            print(url.path)
        } catch {
            // 屏幕睡着时系统不给截屏（SCStreamErrorDomain -3811）：退一步，让窗口自己把内容画进位图。玻璃、材质这些合成出来的效果
            // 画不出来（发灰、发白），版面、文字、控件看得到——够查「放得下吗、说的是什么」，要看最终的样子还得屏幕醒着时截
            if let view = window.contentView?.superview ?? window.contentView, let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
                view.cacheDisplay(in: view.bounds, to: rep)
                if let png = rep.representation(using: .png, properties: [:]), (try? png.write(to: url)) != nil {
                    print(url.path + "（截屏不成：窗口自己画的，没有玻璃效果）")
                    return
                }
            }
            FileHandle.standardError.write(Data("snapshot: \(url.lastPathComponent) 截图失败：\(error)\n".utf8))
        }
    }
}
/// 工位画廊：一行一种账号（几种账号色、第三方 API 的笔记本；套餐档位不进插画），一列一种状态。
private struct DeskGallery: View {
    private struct Look { let caption: String; let mood: Employee.Mood; let app: Bool; let sessions: Int; var flags: [Employee.Flag] = [] }
    private struct Tier { let caption: String; let plan: String; let tier: PlanTier; let api: Bool; let color: String }

    private static let looks = [
        Look(caption: "App + 命令行", mood: .working, app: true, sessions: 2), Look(caption: "命令行", mood: .working, app: false, sessions: 1),
        Look(caption: "App", mood: .working, app: true, sessions: 0), Look(caption: "空闲", mood: .idle, app: false, sessions: 0),
        Look(caption: "快用完 · 命令行", mood: .working, app: false, sessions: 1, flags: [.nearLimit]),
        Look(caption: "快用完 · 空闲", mood: .idle, app: false, sessions: 0, flags: [.nearLimit]),
        Look(caption: "额度用完", mood: .resting(until: Date().timeIntervalSince1970 + 7800), app: false, sessions: 0),
        Look(caption: "未登录", mood: .absent, app: false, sessions: 0),
        Look(caption: "账号不符", mood: .wrongPerson(loginEmail: "eve@example.com"), app: false, sessions: 0),
        Look(caption: "端口不通", mood: .unwell(.portClosed), app: true, sessions: 0),
        Look(caption: "选错节点", mood: .unwell(.wrongNode), app: false, sessions: 0),
    ]
    private static let tiers = [
        Tier(caption: "绿色", plan: "Max", tier: .advanced, api: false, color: "#30A46C"),
        Tier(caption: "紫色", plan: "Max", tier: .advanced, api: false, color: "#8E4EC6"),
        Tier(caption: "蓝色", plan: "Pro", tier: .standard, api: false, color: "#0A84FF"),
        Tier(caption: "第三方 API", plan: "", tier: .unknown, api: true, color: ""),
    ]

    var body: some View {
        let now = Date().timeIntervalSince1970
        Grid(horizontalSpacing: 10, verticalSpacing: 10) {
            ForEach(Self.tiers, id: \.caption) { t in
                GridRow {
                    Text(t.caption).font(.caption.weight(.semibold))
                    ForEach(Self.looks, id: \.caption) { l in
                        VStack(spacing: 4) {
                            DeskScene(employee: Self.employee(t, l, now: now), animate: false, now: now).frame(width: 168)
                            Text(l.caption).font(.caption2).foregroundStyle(.secondary)
                        }
                        .padding(6)
                        .background(RoundedRectangle(cornerRadius: Radius.medium, style: .continuous).fill(Surface.tile))
                    }
                }
            }
        }
        .padding(16)
    }

    private static func employee(_ t: Tier, _ l: Look, now: Double) -> Employee {
        var d: [String: Any] = ["key": t.api ? "接口" : "demo@example.com", "kind": t.api ? "api" : "oauth",
                                "login": t.api ? "api" : "logged_in", "plan": t.plan, "plan_tier": t.tier.rawValue,
                                "app": ["running": l.app], "cli": ["running": l.sessions > 0, "sessions": l.sessions, "since_epoch": now - 600]]
        if !t.api { d["badge"] = ["label": "工", "color": t.color] }
        return Employee(account: Account.sample(d), mood: l.mood, flags: l.flags)
    }
}
#endif
