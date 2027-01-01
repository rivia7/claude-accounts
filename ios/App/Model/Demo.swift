import CcaRemoteKit
import Foundation

/// 演示模式（App 审核、没有电脑时自己看看）：本地模拟两台电脑、它们上面的账号和几个会话，终端里放一段预先写好的输出，敲的字只在
/// 这台手机上回显；「新建会话」挑的模板一下就“起来”，接着列在会话里。不联网、不碰钥匙串；退出演示时全丢掉
@MainActor
final class DemoBackend: Backend {
    private var all: [Peer]
    private let started = Date().timeIntervalSince1970
    /// 「新建会话」起的会话：在哪台电脑上、开场白（接入时那一屏照它放）
    private var launched: [(pid: String, session: RemoteSession, line: String?)] = []
    /// 在终端页点了「结束会话」的：不再列出来
    private var ended: Set<String> = []
    /// 远程管理改过的（改别名、恢复默认别名、排序、重置额度、远程会话的开关）：列出来的账号状态照它改
    private var tweaks = DemoTweaks()
    /// 在列表里给会话起的别名（会话编号 → 别名，空的是去掉了）：列出来的会话照它
    private var aliases: [String: String] = [:]
    /// 在终端里定过评审的意见交不交的会话：不再列它等着的意见
    private var reviewed: Set<String> = []
    /// 工作室的 Mac mini 上的定时任务
    private var schedule: DemoSchedule
    /// 别人只共享给这台手机看的会话（一个会话一项）；这台手机请电脑共享出去的（会话编号 → 现在给了谁）
    private var incoming: [Peer]
    private var given: [String: [SessionShare]]

    init() {
        let server = ServerRef(url: "https://demo.example.com", pins: [])!
        let now = Date().timeIntervalSince1970
        incoming = [DemoShares.incoming(server, now: now)]
        schedule = DemoSchedule(now)
        given = [DemoShares.sid: [DemoShares.first(now: now)]]
        all = [
            Peer(pid: String(repeating: "a1", count: 16), fp: "SHA256:demo-studio", name: "工作室的 Mac mini", at: now - 86400 * 9, server: server,
                 team: "示例 Team"),
            Peer(pid: String(repeating: "b2", count: 16), fp: "SHA256:demo-laptop", name: "MacBook Air", at: now - 86400 * 2, server: server,
                 team: "示例 Team"),
        ]
    }

    var isDemo: Bool { true }
    func peers() -> [Peer] { all }

    func shares() -> [Peer] {
        let now = Date().timeIntervalSince1970
        return incoming.filter { ($0.share?.until ?? 0) > now }
    }

    func list() async -> [PeerListing] {
        try? await Task.sleep(for: .milliseconds(350))
        let t = started
        return all.map { p in
            let sessions: [RemoteSession]
            switch p.pid.prefix(2) {
            case "a1":
                sessions = [
                    // 照模板远程启动的（这台手机结束得了）
                    RemoteSession(sid: String(repeating: "1", count: 32),
                                  info: SessionInfo(machine: p.name, tool: "claude", name: "工作", cwd: "~/srv/api", since: t - 2 * 3600 - 640, viewOnly: false,
                                                    aid: DemoAccounts.aid(1), canEnd: true, topic: "看部署脚本为什么失败", alias: "部署排查"),
                                  online: true, viewers: 0),
                    RemoteSession(sid: String(repeating: "2", count: 32),
                                  info: SessionInfo(machine: p.name, tool: "codex", name: "个人", cwd: "~/notes", since: t - 25 * 60, viewOnly: true,
                                                    aid: DemoAccounts.aid(2), topic: "整理这周的读书笔记"),
                                  online: true, viewers: 1),
                    // Codex 的会话，请了 Claude 的「工作」评审（DemoTweaks.reviewer）：评审有 2 条意见等着定交不交给 ChatGPT（列表里一行字，终端上面
                    // 「交给 ChatGPT」「不交」；定了以后就没有了）
                    RemoteSession(sid: DemoReview.sid,
                                  info: SessionInfo(machine: p.name, tool: "codex", name: "个人", cwd: "~/srv/billing", since: t - 70 * 60, viewOnly: false,
                                                    aid: DemoAccounts.aid(2), canEnd: true, topic: "账单导出改成按月分文件", review: DemoReview.waiting),
                                  online: true, viewers: 0),
                    // 电脑连着服务器，这个会话的宿主却没有回应（终端里被挂起了）：「无响应」，接不上
                    RemoteSession(sid: String(repeating: "5", count: 32),
                                  info: SessionInfo(machine: p.name, tool: "claude", name: "备用", cwd: "~/Projects/docs", since: t - 50 * 60, viewOnly: false,
                                                    aid: DemoAccounts.aid(3)),
                                  online: true, viewers: 0, busy: true),
                    // 一次多账号协作（终端里 cca swarm 开的）：Claude 的领队，ChatGPT、Gemini 的两个队员（一个做完了，一个在等你确认），
                    // 队员在仓库里各自的 worktree 里；这台电脑让这台手机管理它，领队那一行看得了看板（DemoSwarm.board）
                    RemoteSession(sid: DemoSwarm.lead,
                                  info: SessionInfo(machine: p.name, tool: "claude", name: "工作", cwd: "~/Projects/site", since: t - 40 * 60, viewOnly: false,
                                                    aid: DemoAccounts.aid(1), canEnd: true, topic: "把登录页改成新的设计",
                                                    swarm: SwarmTag(id: DemoSwarm.id, worker: false, board: DemoSwarm.entries(t).count)),
                                  online: true, viewers: 0),
                    RemoteSession(sid: DemoSwarm.workers[0],
                                  info: SessionInfo(machine: p.name, tool: "codex", name: "个人", cwd: "~/Projects/site/.cca-swarm/5a1c2e3f-api",
                                                    since: t - 32 * 60, viewOnly: false, aid: DemoAccounts.aid(2), canEnd: true, topic: "登录接口加上「记住我」",
                                                    swarm: SwarmTag(id: DemoSwarm.id, worker: true, name: "api"), turn: SwarmTurn(state: .done, at: t - 3 * 60)),
                                  online: true, viewers: 0),
                    RemoteSession(sid: DemoSwarm.workers[1],
                                  info: SessionInfo(machine: p.name, tool: "agy", name: "Gemini", cwd: "~/Projects/site/.cca-swarm/5a1c2e3f-copy",
                                                    since: t - 31 * 60, viewOnly: false, canEnd: true, topic: "照新设计改登录页的文案",
                                                    swarm: SwarmTag(id: DemoSwarm.id, worker: true, name: "copy"), turn: SwarmTurn(state: .ask, at: t - 60)),
                                  online: true, viewers: 0),
                ]
            case "b2":
                sessions = [
                    RemoteSession(sid: String(repeating: "3", count: 32),
                                  info: SessionInfo(machine: p.name, tool: "claude", name: "账号 2", cwd: "~/Projects/site", since: t - 86400 - 3600, viewOnly: false,
                                                    aid: DemoAccounts.aid(4), topic: "修复登录超时"),
                                  online: false, viewers: 0),
                ]
            default:
                sessions = []
            }
            let status = DemoAccounts.status(p.pid, machine: p.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            takeScheduled(p, status)
            let listed = sessions + launched.filter { $0.pid == p.pid }.map(\.session)
            return PeerListing(peer: p, gone: false, sessions: listed.filter { !ended.contains($0.sid) }.map(dressed), failure: nil,
                               status: status, statusServed: true, launcher: DemoLaunch.launcher(p, reviews: status.flatMap(DemoLaunch.reviews)))
        } + shares().map { PeerListing(peer: $0, gone: false, sessions: DemoShares.sessions($0, started: t), failure: nil) }
    }

    func launch(peer: Peer, launcher: HostLauncher, template: LaunchTemplate, account: LaunchAccount?, dir: String?, cols: Int, rows: Int,
                line: String?, review: Bool, grant: String?) async -> LaunchResult {
        try? await Task.sleep(for: .milliseconds(900))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        if let aid = account?.id, tweaks.riskBanned.contains(aid) {
            return .refused(code: "risk_blocked", text: "没有启动：这个账号已标记为封号，继续用会牵连其他账号。已经解封的话，先撤销标记")
        }
        let sid = (0..<16).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined()
        // 带着「协作」的模板：起的会话是领队（还没有队员）。打开了并行评审的：说谁在评（终端的菜单里有「评审从头开始」）
        let by = review ? launcher.info.reviewer(for: template) : nil
        let info = SessionInfo(machine: peer.name, tool: template.tool, name: account?.name ?? template.account, cwd: dir ?? template.dir,
                               since: Date().timeIntervalSince1970, viewOnly: false, aid: account?.aid ?? template.aid, canEnd: true,
                               swarm: template.swarm == nil ? nil : SwarmTag(id: String(sid.prefix(16)), worker: false),
                               review: by.flatMap { Review(to: Texts.toolName(template.tool), n: 0, items: [], by: Texts.toolName($0)) })
        launched.append((peer.pid, RemoteSession(sid: sid, info: info, online: true, viewers: 0), line))
        return .launched(sid: sid)
    }

    /// 起会话时能选的项目：工作室的 Mac mini 上的两个授权目录
    func projects(peer: Peer, launcher: HostLauncher) async -> ProjectsResult {
        try? await Task.sleep(for: .milliseconds(700))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        return .listed(DemoLaunch.projects)
    }

    /// 续接以前的会话（只有工作室的 Mac mini 能，另一台的 cca 旧）：导图里那个还开着的 Codex 会话说还开着，没记下文件夹的说不行，别的照样起来
    func resume(peer: Peer, launcher: HostLauncher, session: String, account: String?, cols: Int, rows: Int, review: Bool, grant: String?) async -> LaunchResult {
        try? await Task.sleep(for: .milliseconds(900))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        let now = Date().timeIntervalSince1970
        guard let host = DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks) else { return .refused(code: "no_record", text: "") }
        if session == DemoAccounts.past(9) { return .refused(code: "running", text: "这个会话还开着：先关掉那一边的，再续接") }
        // 「会话与评审」里列的，或者定时任务的一次运行
        let listed = host.cost?.sessions.first { $0.resume?.id == session }
        guard let old = listed.map({ (tool: $0.tool, account: $0.resume?.account, dir: $0.dir, topic: $0.topic) }) ?? schedule.past(session) else {
            return .refused(code: "no_record", text: "")
        }
        guard let id = account ?? old.account, let who = host.accounts.first(where: { $0.id == id }) else { return .refused(code: "need_account", text: "") }
        guard who.dropped == nil else { return .refused(code: "dropped", text: "") }
        guard let dir = old.dir else {
            return .refused(code: "no_dir", text: "没有记下这个会话原来在哪个文件夹：只能在电脑的终端里续接（cca resume）")
        }
        if tweaks.riskBanned.contains(id) {
            return .refused(code: "risk_blocked", text: "没有启动：这个账号已标记为封号，继续用会牵连其他账号。已经解封的话，先撤销标记")
        }
        let sid = (0..<16).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined()
        let by = review ? launcher.info.reviews?[old.tool] : nil
        let info = SessionInfo(machine: peer.name, tool: old.tool, name: who.name, cwd: dir, since: now, viewOnly: false, aid: who.aid, canEnd: true,
                               topic: old.topic ?? "", review: by.flatMap { Review(to: Texts.toolName(old.tool), n: 0, items: [], by: Texts.toolName($0)) })
        launched.append((peer.pid, RemoteSession(sid: sid, info: info, online: true, viewers: 0), nil))
        return .launched(sid: sid)
    }

    /// 远程管理：工作室的 Mac mini 让这台手机管理它（MacBook Air 没让：看不到这几样操作）。查用量、统计一下就“做完了”；改别名、恢复默认别名
    /// （改成那个 Team 给的）、排序、远程会话和状态栏里的本次金额的开关、模型检测的阈值、代理中转照着改；重置额度、一起恢复默认别名、恢复浏览器资料、换浏览器的配置先问一句
    /// （和真的 cca 问的一样），同意了才做；备份浏览器资料照做（新的一份排在最前）；检测模型先回「开始做了」，排一会儿队（前面有在检测的话）、
    /// 过一会儿换上新的结论
    func manage(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> ManageResult {
        try? await Task.sleep(for: .milliseconds(800))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        guard launcher.info.canManage else { return .refused(code: "denied", text: "") }
        guard op.payload != nil else { return .failed(RemoteFailure("bad_ask")) }
        switch op {
        case .usage, .cost:
            break
        case .swarmBoard, .swarmRoute, .shareList, .share, .shareLink, .unshare, .schedule:
            // 看板、偏好表、会话共享、定时任务回的是数据，经 swarm(peer:launcher:op:)、sharing(peer:launcher:op:)、schedule(peer:launcher:ask:)
            return .refused(code: "bad", text: "")
        case .remote(let on):
            tweaks.remote[peer.pid] = on
        case .inline(let on):
            tweaks.inline[peer.pid] = on
        case .lan(let on):
            tweaks.lan[peer.pid] = on
        case .costLine(let on):
            tweaks.costLine[peer.pid] = on
        case .costReview(let m):
            tweaks.costReview[peer.pid] = m
        case .fpThreshold(let tool, let p):
            // 和真的 cca 一样说一句（改回默认的 60% 说「已改回默认」，本来就是的只说一句）
            let key = peer.pid + "|" + tool, before = tweaks.fpThreshold[key] ?? 60
            guard before != p else { return .done(text: "\(Texts.toolName(tool)) 的阈值本来就是 \(p)%") }
            tweaks.fpThreshold[key] = p == 60 ? nil : p
            return .done(text: (p == 60 ? "已改回默认" : "已改好") + "：\(Texts.toolName(tool)) 的回答像要的模型的比例不到 \(p)% 算疑似降智，已有的结果也照这个说")
        case .sessionLimit(let k, let n):
            // 和真的 cca 一样说一句（改回默认的说「已改回默认」，本来就是的只说「本来就是」）
            let key = peer.pid + "|" + k, d = DemoTweaks.limitDefaults[k] ?? 0, before = tweaks.sessionLimits[key] ?? d
            guard before != n else { return .done(text: "本来就是：" + Texts.sessionLimitSaid(k, n, window: nil)) }
            tweaks.sessionLimits[key] = n == d ? nil : n
            return .done(text: (n == d ? "已改回默认" : "已改好") + "：" + Texts.sessionLimitSaid(k, n, window: nil))
        case .reviewer(let a, let reviewed):
            // 和真的 cca 一样说一句（本来就是的只说「本来就是」）：哪种工具的会话各是一份（cca [codex|agy] reviewer）
            let key = peer.pid + "|" + reviewed, before = tweaks.reviewer[key]
            let program = Texts.cliProduct(reviewed) ?? reviewed
            guard let a else {
                tweaks.reviewer[key] = nil
                return .done(text: before == nil ? "本来就是：没选" : "\(program) 的会话不请评审了：正在评审的会话也停下")
            }
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard HostReviewer.tools(reviewing: reviewed).contains(x.tool) else { return .refused(code: "unsupported", text: "") }
            let used = tweaks.reviewerUsed(peer.pid, reviewed, x.tool)
            let who = "\(Texts.toolName(x.tool))（\(x.name)）", what = "用 " + Texts.reviewerKnobs(model: used.model, effort: used.effort, fast: used.fast)
            guard before != a else { return .done(text: "本来就是：\(who)，\(what)") }
            tweaks.reviewer[key] = a
            let sent = x.tool == "agy" ? "Google" : x.tool == "claude" ? "Anthropic" : "OpenAI"
            let open = reviewed == "claude" ? "cca --review" : "cca \(reviewed) --review"
            return .done(text: "\(program) 的会话由 \(who)评审，\(what)。启动时打开了的会话才评审（终端里是 \(open)）：每一轮的对话会发给 \(sent)，用这个账号的额度"
                + (before == nil ? "" : "。正在评审的会话从下一次起换成它"))
        case .reviewerKnob(let a, let k, let reviewed):
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }), tweaks.reviewer[peer.pid + "|" + reviewed] == a else {
                return .refused(code: "no_account", text: "")
            }
            let usual = DemoTweaks.reviewerUsual(x.tool)
            var used = tweaks.reviewerUsed(peer.pid, reviewed, x.tool)
            switch k {
            case .model(let m): used.model = m ?? usual.model
            case .effort(let e): used.effort = e ?? usual.effort
            case .fast(let f): used.fast = f ?? usual.fast
            }
            tweaks.reviewerKnobs[peer.pid + "|" + reviewed + "|" + x.tool] = used
            return .done(text: "评审改用 " + Texts.reviewerKnobs(model: used.model, effort: used.effort, fast: used.fast) + "：正在评审的会话从下一次起用它")
        case .rename(let a, let alias):
            let t = ManageOp.trimmed(alias)
            tweaks.names[a] = t.isEmpty ? nil : t
        case .teamAlias(let a, let team):
            let now = Date().timeIntervalSince1970
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks)
            guard let t = st?.accounts.first(where: { $0.id == a })?.teamAliases.first(where: { $0.id == team }) else {
                return .refused(code: "alias_no_team", text: "")
            }
            tweaks.names[a] = t.alias
        case .reorder(let tool, let order):
            tweaks.order[peer.pid + "|" + tool] = order
        case .reset(let a, let granted):
            guard a == DemoAccounts.id(2) else { return .refused(code: "unsupported", text: "") }
            guard tweaks.resets[a] == nil else { return .refused(code: "no_reset_credit", text: "个人 没有能用的重置机会") }
            guard granted else {
                return .consent(item: "reset_credit", title: "重置 个人 的额度", question: "现在用掉一次重置机会吗？",
                                detail: "会用掉一次（现在还剩 2 次），把 5 小时和每周的用量清零。用量还不需要重置时不扣次数。", scope: "")
            }
            tweaks.resets[a] = Date().timeIntervalSince1970
        case .teamAliasAll(let team, let scope):
            return aliasResetAll(peer: peer, team: team, scope: scope)
        case .teamDropped(let a, let choice):
            // 还没定的才能定（和真的 cca team dropped 一样：别的回 no_account）；删除和真的一样先问（默认不删），删了、移出了的从列表里拿掉
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }), x.dropped != nil else { return .refused(code: "no_account", text: "") }
            let who = "\(Texts.toolName(x.tool)) 账号 \(x.name)"
            switch choice {
            case .delete(let granted):
                guard granted else {
                    return .consent(item: "dropped_delete", title: "删除账号", question: "删除 \(who)？",
                                    detail: "会退出登录，删除它的登录凭证、浏览器资料等账号专属的数据；共享的会话、记忆和设置不受影响。以后 Team 再分配时需要重新登录。",
                                    scope: "")
                }
                tweaks.dropped[a] = true
                return .done(text: "已删除 \(who)")
            case .keep:
                tweaks.dropped[a] = false
                return .done(text: "已保留 \(who)")
            case .park:
                tweaks.dropped[a] = true
                return .done(text: "已将 1 个账号移出账号列表（登录信息仍保留，Team 重新分配时无需再次登录）")
            }
        case .exitTz(let a, let on):
            // 能切换的才有 tz（第三方 API 账号没有）：和真的启动器一样回 unsupported
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard x.exitTz != nil else { return .refused(code: "unsupported", text: "") }
            tweaks.exitTz[a] = on
        case .fingerprint(let a):
            // 要几分钟：和真的启动器一样先回「开始做了」，过一会儿账号的状态里换上新的结论（DemoTweaks.apply）
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard x.fingerprintCan else { return .refused(code: "unsupported", text: "") }
            // 正在检测、2 小时内检测过的和真的 cca 一样不检测（回 cca 的原因码和那句话）
            let now = Date().timeIntervalSince1970
            if let b = x.fingerprintBusy { return .refused(code: "fp_busy", text: b.queued ? "这个账号在排队等着检测" : "这个账号正在检测") }
            if let f = x.fingerprint, let next = f.nextEpoch, next > now {
                let at = UsageText.clock(f.checkedEpoch ?? now) + (f.by.map { " 在 \($0) 上" } ?? " ")
                return .refused(code: "fp_recent", text: at + "检测过，" + UsageText.clock(next) + " 以后可以再检测")
            }
            tweaks.fingerprint[a] = now
            return .pending
        case .browserBackup(let a):
            // 和真的 cca 一样：能备份的账号才有 browser（第三方 API 账号回 unsupported），浏览器还没打开过的没有要备份的（browser_empty）
            let now = Date().timeIntervalSince1970
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
            guard b.used else { return .refused(code: "browser_empty", text: "\(x.name) 的浏览器还没打开过，没有要备份的") }
            let size = (b.backups.first?.size ?? 1_000_000) + 12_288
            tweaks.browserBackups[a, default: []].append(DemoBrowserBackup(at: now, size: size, auto: nil))
            return .done(text: "在这台 Mac 上备份好了 \(x.name) 的浏览器资料（\(Texts.browserSize(size))）")
        case .relayUse, .relayPrefer, .relaySpeed, .relayIPs, .relayTest:
            return await relay(peer: peer, op: op)
        case .browserRestore(let a, let bk, let granted):
            // 和真的 cca 一样先问（用哪一天的哪一份换掉现在的，默认恢复），同意了才换：现在的先自动备份一份（恢复前自动备份）
            let now = Date().timeIntervalSince1970
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
            guard let one = b.backups.first(where: { $0.id == bk }) else { return .refused(code: "browser_none", text: "\(x.name) 没有 \(bk) 这份备份") }
            let at = DemoAccounts.minute(one.atEpoch)
            guard granted else {
                return .consent(item: "browser_restore", title: "恢复 \(x.name) 的浏览器资料",
                                question: "用 \(at) 的这份\(Texts.browserBackupWhy(one.auto))（\(Texts.browserSize(one.size))）换掉 \(x.name) 现在的浏览器资料吗？",
                                detail: "登录状态、Local Storage、书签、历史都换成那时候的；现在的先自动备份一份，换错了还能换回来。这个账号的 Chrome 要关着", scope: "")
            }
            tweaks.browserBackups[a, default: []].append(DemoBrowserBackup(at: now, size: b.backups.first?.size ?? one.size, auto: "restore"))
            return .done(text: "\(x.name) 的浏览器资料换成了 \(at) 的备份")
        case .browserConfig(let a, let team, let granted):
            // 和真的 cca 一样：先问（从什么样的电脑换成什么样的），同意了才换；Team 没定过、没留着自己原来的回 browser_config_none
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
            guard team ? b.config == "differs" : b.ownKept, let now = b.hardware else { return .refused(code: "browser_config_none", text: "") }
            let dst = team ? b.teamHardware ?? "" : DemoAccounts.ownHardware
            let what = team ? "「\(x.team ?? "示例 Team")」定的配置" : "这台 Mac 自己原来的配置"
            guard granted else {
                return .consent(item: "browser_config", title: "更换 \(x.name) 的浏览器配置", question: "让 \(x.name) 的浏览器\(team ? "改用" : "换回")\(what)吗？",
                                detail: "从 \(now) 换成 \(dst)。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动，以后能换回来", scope: "")
            }
            tweaks.browserConfigs[a] = team
            tweaks.browserPicks[a] = nil
            return .done(text: "\(x.name) 的浏览器换成了\(what)，下次打开时生效")
        case .browserPick(let a, let mac, let system, let granted):
            // 和真的 cca 一样：先问（换成什么样的、哪几台跟着换），同意了才换；没有独立浏览器的回 browser_config_none，本来就是这样的不问
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
            guard let p = b.pick, let macs = st?.macs else { return .refused(code: "browser_config_none", text: "") }
            // 真实硬件（HostMacs.hostID）不带系统：系统就是电脑自己的
            let host = mac == HostMacs.hostID
            if host {
                guard macs.host != nil else { return .refused(code: "browser_config_bad", text: "读不出这台电脑的硬件，用不了真实硬件：选一款机型") }
                guard system.isEmpty else {
                    return .refused(code: "browser_config_bad", text: "用真实硬件时系统就是每台 Mac 自己的，不能指定 macOS \(system)：要指定系统，先选一款机型")
                }
            } else {
                guard let m = macs.models.first(where: { $0.id == mac }) else { return .refused(code: "browser_config_bad", text: "没有「\(mac)」这个机型") }
                guard macs.systems(for: mac).contains(system) else { return .refused(code: "browser_config_bad", text: "\(m.name) 装不了 macOS \(system)：它最早的是 macOS \(macs.systems(for: mac).last ?? "")") }
            }
            func name(_ id: String?, _ os: String?) -> String {
                if id == HostMacs.hostID { return DemoAccounts.ownHardware }
                return macs.models.first { $0.id == id }.map { $0.name + (os.map { " · macOS \($0)" } ?? "") } ?? b.hardware ?? ""
            }
            let dst = name(mac, system)
            if p.model == mac, host || p.os == system { return .done(text: "\(x.name) 的浏览器本来就是这样：\(dst)") }
            guard granted else {
                return .consent(item: "browser_config", title: "指定 \(x.name) 的浏览器", question: "把 \(x.name) 的浏览器换成 \(dst) 吗？",
                                detail: "现在是 \(name(p.model, p.os))。" + (p.model == mac ? "网站看着像是这台电脑换了系统的版本" : "网站会当成换了一台电脑，可能要重新验证登录")
                                    + "；Cookie、书签这些不动。" + (p.team ? "改的是「\(x.team ?? "示例 Team")」给它定的那一份：拿到这个账号的每台 Mac 下次打开它时都换上" : "只改这台 Mac"),
                                scope: "")
            }
            tweaks.browserPicks[a] = (mac, system)
            // Team 定的真实硬件是每台 Mac 用自己的
            let said = host && p.team ? dst + "（每台 Mac 用自己的）" : dst
            return .done(text: p.team ? "\(x.name) 的浏览器定成了 \(said)，下次打开时换上" : "\(x.name) 的浏览器换成了 \(said)，下次打开时生效")
        case .browserKernel(let a, let on):
            // 和真的 cca 一样：关掉的停在现在这一版，打开的下次打开时用电脑上最新的那一版；用 Google Chrome 的没有这回事
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
            guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
            guard let k = b.kernel else { return .refused(code: "browser_config_none", text: "\(x.name) 用的是 Google Chrome，它由 Google 更新") }
            tweaks.browserKernels[a] = on
            return .done(text: on ? "\(x.name) 的浏览器跟着自动更新内核" : "\(x.name) 的浏览器停在 CCA-Chromium \(k.version)，不跟着自动更新")
        case .browserSync(let a, let on):
            // 和真的 cca 一样：存得了云端的账号才有自动同步（别的回 browser_no_cloud）；没说哪个账号的，存得了的一起开、关
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
            if let a {
                guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
                guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
                guard b.sync != nil else { return .refused(code: "browser_no_cloud", text: "\(x.name) 存不了云端：启用了独立浏览器、套餐里带云端备份的账号才有自动同步") }
                tweaks.browserSyncs[a] = on
                return .done(text: "\(x.name) 的浏览器" + (on ? "和云端自动同步：用完就存上去，打开前换上别的设备存的新一份" : "在这台 Mac 上不自动同步：要存、要取回时自己来"))
            }
            let all = (st?.accounts ?? []).filter { $0.browser?.sync != nil }
            guard !all.isEmpty else { return .refused(code: "browser_no_cloud", text: "没有存得了云端的账号：启用了独立浏览器、套餐里带云端备份的账号才有自动同步") }
            for x in all { tweaks.browserSyncs[x.id] = on }
            return .done(text: "\(all.count) 个账号的浏览器" + (on ? "和云端自动同步：用完就存上去，打开前换上别的设备存的新一份" : "在这台 Mac 上不自动同步了"))
        case .browserBackupAll:
            // 和真的 cca 一样：用过浏览器的账号各备份一份，开着自动同步的在云端也有了
            let now = Date().timeIntervalSince1970
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks)
            let used = (st?.accounts ?? []).filter { $0.browser?.used == true && $0.browser?.backsUp == true }
            guard !used.isEmpty else { return .done(text: "这台 Mac 上的账号都还没用过浏览器，没什么要备份的") }
            for x in used {
                tweaks.browserBackups[x.id, default: []].append(DemoBrowserBackup(at: now, size: (x.browser?.backups.first?.size ?? 1_000_000) + 12_288, auto: nil))
            }
            let cloud = used.filter { $0.browser?.sync?.on == true }
            for x in cloud { tweaks.browserClouds[x.id] = now }
            return .done(text: "备份好了 \(used.count) 个账号的浏览器" + (cloud.isEmpty ? "" : "，\(cloud.count) 个在云端也有了"))
        case .browserSyncNow(let a):
            // 和真的 cca 一样：存得了云端、开着自动同步的现在就和云端同步一遍，关着的不动；一个存得了的都没有回 browser_no_cloud。一个账号的说它做成了什么
            let now = Date().timeIntervalSince1970
            let st = DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks)
            if let a {
                guard let x = st?.accounts.first(where: { $0.id == a }) else { return .refused(code: "no_account", text: "") }
                guard let b = x.browser else { return .refused(code: "unsupported", text: "") }
                guard let s = b.sync else { return .refused(code: "browser_no_cloud", text: "\(x.name) 存不了云端：启用了独立浏览器、套餐里带云端备份的账号才和云端同步") }
                guard s.on else { return .done(text: "\(x.name)：在这台 Mac 上关了自动同步，没动它") }
                tweaks.browserClouds[a] = now
                return .done(text: "\(x.name)：存到云端了（12 条 Cookie，\(Texts.browserSize(b.backups.first?.size ?? 1_000_000))）")
            }
            let able = (st?.accounts ?? []).filter { $0.browser?.sync != nil }
            guard !able.isEmpty else { return .refused(code: "browser_no_cloud", text: "没有存得了云端的账号：启用了独立浏览器、套餐里带云端备份的账号才和云端同步") }
            let on = able.filter { $0.browser?.sync?.on == true }
            for x in on { tweaks.browserClouds[x.id] = now }
            let said = [on.isEmpty ? nil : "\(on.count) 个账号的浏览器和云端同步好了",
                        on.count == able.count ? nil : "\(able.count - on.count) 个在这台 Mac 上关了自动同步，没动"].compactMap { $0 }
            return .done(text: said.joined(separator: "；"))
        case .riskWatch(let t, let on):
            tweaks.riskWatch[peer.pid + "|" + t] = on
            let first = tweaks.riskAsks(peer.pid) ? "，启动前先检查" : ""
            return .done(text: on ? "\(Texts.toolName(t)) 账号的风控检测已打开：显示风险评分\(first)"
                : "\(Texts.toolName(t)) 账号的风控检测已关闭：不评分，启动前也不检查（已封号的账号和它用过的出口仍然不能用）")
        case .riskIntercept(let on):
            tweaks.riskIntercept[peer.pid] = on
            return .done(text: on ? "启动前会检查风险，发现问题先问你" : "启动前不再检查风险（已封号的账号和它用过的出口仍然不能用）")
        case .riskSafeguard(let on):
            tweaks.riskSafeguard[peer.pid] = on
            return .done(text: on ? "触发 SafeGuard 后会提醒：越频繁，建议停得越久" : "触发 SafeGuard 后不再提醒，次数照样统计")
        case .riskKnob(let k, let n):
            tweaks.riskKnobs[peer.pid + "|" + k] = n
            return .done(text: "已修改\(Texts.riskKnobLabel(k))")
        case .riskDefault:
            tweaks.riskIntercept[peer.pid] = nil
            tweaks.riskSafeguard[peer.pid] = nil
            for k in HostRiskSettings.knobKeys { tweaks.riskKnobs[peer.pid + "|" + k] = nil }
            for t in HostRiskSettings.watchKeys { tweaks.riskWatch[peer.pid + "|" + t] = nil }
            return .done(text: "账号风控的设置已恢复默认（只检测 Claude 账号，启动前不检查）")
        case .riskUnmute:
            tweaks.riskUnmuted.insert(peer.pid)
            return .done(text: "已恢复 1 个项目的换账号提醒")
        case .riskBan(let a):
            // 「Claude 墓碑」页上已移出或删除的：只算进那一页的统计（hostCemeteryDoc）
            if let gone = tweaks.riskGone(a, now: Date().timeIntervalSince1970) {
                tweaks.riskBanned.insert(a)
                return .done(text: "已把「\(gone.name)」标记为封号，封号时间按最后一次使用（\(gone.day)）算。只算进「Claude 墓碑」的统计，不影响其他账号")
            }
            tweaks.riskBanned.insert(a)
            return .done(text: "已标记为封号，记录保留 30 天：期间其他账号不能用它的出口，和它关联深的账号会提高风险分")
        case .riskUnbanAccount(let a):
            tweaks.riskBanned.remove(a)
            return .done(text: "已撤销封号标记")
        case .riskUnbanTomb(_, let tb):
            // 「Claude 墓碑」页上还在账号列表里的、移出或删除以后补标记的，记录的编号用的是账号的（hostCemeteryDoc）
            if tweaks.riskBanned.remove(tb) == nil { tweaks.riskUnbannedTombs.insert(tb) }
            return .done(text: "已撤销封号记录 #\(String(tb.prefix(8)))")
        case .riskMark(let a, let item, let value):
            // 「Claude 墓碑」页上标记套餐、来源、属于哪个 Team（hostCemeteryDoc），和真的 cca risk mark 一样说
            let cm = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)?.cemetery
            let live = cm?.active.first { $0.id == a }
            guard let name = live?.name ?? cm.flatMap({ cm in (cm.tombs + cm.retired).first { $0.id == a }?.name }) else {
                return .refused(code: "no_account", text: "")
            }
            if item == .plan, !value.isEmpty, live?.planMarkable == false {
                return .refused(code: "unsupported", text: "「\(name)」还在用，套餐照官方的账号信息显示，不用标记")
            }
            tweaks.cemeteryMarks[a + "|" + item.rawValue] = value
            switch item {
            case .team where value.isEmpty: return .done(text: "已清掉「\(name)」的 Team 标记，它的封号记录、套餐和来源以后只留在这台设备上")
            case .team: return .done(text: "已把「\(name)」归到 Team「\(peer.team ?? "")」，它的封号记录、套餐和来源会同步给这个 Team 的设备")
            case _ where value.isEmpty: return .done(text: "已清掉「\(name)」的\(item == .plan ? "套餐" : "来源")标记")
            default: return .done(text: "已把「\(name)」标记为\(item == .plan ? " " : "")\(Texts.cemeteryMarkName(item, value))")
            }
        }
        return .done(text: "")
    }

    /// 代理中转（和真的 cca relay 一样说）：换中转马上换；测速等几秒、换上 5 个；自己填的换上；路由器上的优选 IP 变了、优先用哪个 Team 的变了要重载
    /// 路由器上的 Clash，手机上不重载：和真的一样只记下（「有修改还没写到路由器上」）；测延迟回几个中转、节点的延迟
    private func relay(peer: Peer, op: ManageOp) async -> ManageResult {
        let now = Date().timeIntervalSince1970
        guard let doc = tweaks.relayDoc(peer.pid, now: now).first, let w = (doc["w"] as? String).flatMap(HostRelay.Place.init(rawValue:)) else {
            return .refused(code: "relay_gone", text: "")
        }
        let key = peer.pid + "|" + w.rawValue
        let side = "（\(Texts.relayPlace(w))）"
        let later = "已记下，路由器下次同步以后生效：同步要重载路由器上的 Clash，请在电脑上操作"
        func hop(_ id: String) -> (id: String, name: String, cf: Bool)? { DemoTweaks.relayHops.first { $0.id == id } }
        switch op {
        case .relayUse(let p, let r):
            guard p == w, r == HostRelay.direct || hop(r) != nil else { return .refused(code: "relay_gone", text: "") }
            tweaks.relayUse[key] = r
            return .done(text: "「示例 Team」的账号" + (hop(r).map { "经 \($0.name) 连" } ?? "不经中转，直接连") + side)
        case .relayPrefer(let p):
            guard p == w, doc["away_count"] != nil else { return .refused(code: "error", text: "这个 Team 没有和别的 Team 共用的节点") }
            tweaks.relayPrefer.insert(key)
            if w == .router {
                tweaks.relayWait.insert(peer.pid)
                return .done(text: later)
            }
            return .done(text: "几个 Team 都有的节点优先用「示例 Team」的中转" + side)
        case .relaySpeed(let p, let r):
            guard p == w, let h = hop(r), h.cf else { return .refused(code: "relay_gone", text: "") }
            try? await Task.sleep(for: .seconds(3))
            tweaks.relayIPs[key + "|" + r] = DemoRelayIPs(count: 5, at: now, tested: true)
            if w == .router {
                tweaks.relayWait.insert(peer.pid)
                return .done(text: later)
            }
            return .done(text: "「\(h.name)」换成了测出来最快的几个优选 IP" + side)
        case .relayIPs(let p, let r, let ips):
            guard p == w, let h = hop(r), h.cf else { return .refused(code: "relay_gone", text: "") }
            tweaks.relayIPs[key + "|" + r] = DemoRelayIPs(count: ips.count, at: ips.isEmpty ? nil : now, tested: false)
            if w == .router {
                tweaks.relayWait.insert(peer.pid)
                return .done(text: later)
            }
            return .done(text: (ips.isEmpty ? "「\(h.name)」不用优选 IP，连它自己的域名" : "「\(h.name)」换成了填的 \(ips.count) 个优选 IP") + side)
        case .relayTest(let p):
            guard p == w else { return .refused(code: "relay_gone", text: "") }
            try? await Task.sleep(for: .seconds(2))
            let by = hop(tweaks.relayUse[key] ?? (doc["use"] as? String ?? "")).map { "经 \($0.name)" } ?? "直连"
            let nodes = zip(doc["nodes"] as? [String] ?? [], ["240 毫秒", "251 毫秒", "连不上"]).map { "\($0.0) \($0.1)" }
            return .done(text: "中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上；节点的延迟（\(by)）：" + nodes.joined(separator: "，"))
        default:
            return .refused(code: "bad", text: "")
        }
    }

    /// 多账号协作的看板、判别器的偏好表（工作室的 Mac mini 让这台手机管理它）：看板是 DemoSwarm 写好的几条，一条的全文照 DemoSwarm.full；
    /// 偏好表照 cca 默认的那一份，改了照改（和真的 cca 一样回改完的那一份）
    func swarm(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> SwarmReply {
        try? await Task.sleep(for: .milliseconds(600))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        guard launcher.info.canManage else { return .refused(code: "denied", text: "") }
        guard op.payload != nil else { return .failed(RemoteFailure("bad_ask")) }
        switch op {
        case .swarmBoard(let id, let since, let entry):
            guard id == DemoSwarm.id, !ended.contains(DemoSwarm.lead) else { return .refused(code: "no_swarm", text: "那台电脑上没有这次协作了：刷新一下") }
            let all = DemoSwarm.entries(started)
            if let n = entry {
                guard let e = all.first(where: { $0.n == n }) else { return .refused(code: "no_entry", text: "看板上没有这一条了：刷新一下") }
                return .entry(BoardEntry(n: e.n, at: e.at, by: e.by, tool: e.tool, model: e.model, kind: e.kind, to: e.to, text: e.text, full: e.full,
                                         who: e.who, fullText: DemoSwarm.full[n] ?? e.text))
            }
            return .board(SwarmBoard(latest: all.count, more: 0, entries: all.filter { $0.n > (since ?? 0) }))
        case .swarmRoute(let change):
            switch change {
            case .show: break
            case .set(let k, let ms): tweaks.route[peer.pid, default: DemoSwarm.defaultRoute][k] = ms
            case .reset: tweaks.route[peer.pid] = nil
            }
            return .route(DemoSwarm.route(tweaks.route[peer.pid]))
        default:
            return .failed(RemoteFailure("bad_ask"))
        }
    }

    /// 会话共享（工作室的 Mac mini 让这台手机管理它）：Team 里的几台设备照 DemoShares 写好的；共享、停止照着改，让对方操作、给 Team 外面的链接
    /// 先问一句（和真的 cca 问的一样），同意了才做。链接是演示的，扫了打不开
    func sharing(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> ShareReply {
        try? await Task.sleep(for: .milliseconds(600))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        guard launcher.info.canManage else { return .refused(code: "denied", text: "") }
        guard op.payload != nil else { return .failed(RemoteFailure("bad_ask")) }
        let now = Date().timeIntervalSince1970
        let gone = ShareReply.refused(code: "no_session", text: "那台电脑上没有这个会话了：刷新一下")
        switch op {
        case .shareList(let s):
            guard !ended.contains(s) else { return gone }
            return .list(SessionSharing(team: peer.team, members: DemoShares.members, shares: current(s, now)))
        case .share(let s, let to, let control, let life, let granted):
            guard !ended.contains(s) else { return gone }
            let picked = DemoShares.members.filter { to.contains($0.id) }
            let who = picked.map { "「\($0.name)」" }.joined(separator: "、")
            guard granted || !control else {
                return .consent(title: "让 Team 里的设备操作会话", question: "让\(who)操作这个会话吗？", detail: DemoShares.controlDetail(picked, Texts.shareLife(life)))
            }
            let until = DemoShares.seconds(life).map { now + $0 }
            given[s] = current(s, now).filter { x in !picked.contains { $0.id == x.member } }
                + picked.map { SessionShare(id: Self.newID(), outside: false, name: $0.name, control: control, until: until, member: $0.id) }
            return .done(text: "已经共享给\(who)（\(Texts.shareAccess(control: control))）", shares: current(s, now), link: nil)
        case .shareLink(let s, let life, let granted):
            guard !ended.contains(s) else { return gone }
            guard granted else {
                return .consent(title: "共享给 Team 外面的人", question: "给一个只能看的链接吗？", detail: DemoShares.linkDetail(Texts.shareLife(life)))
            }
            let link = SharedLink(id: Self.newID(), url: DemoShares.url(peer), until: now + 600)
            given[s] = current(s, now) + [SessionShare(id: link.id, outside: true, name: "", waiting: true, until: link.until)]
            return .done(text: "共享链接好了：10 分钟内有效，只能一台设备打开", shares: current(s, now), link: link)
        case .unshare(let id):
            guard let s = given.first(where: { $0.value.contains { $0.id == id } })?.key else {
                return .refused(code: "no_share", text: "这个共享已经没有了：刷新一下")
            }
            given[s] = current(s, now).filter { $0.id != id }
            return .done(text: "已经停止共享", shares: current(s, now), link: nil)
        default:
            return .failed(RemoteFailure("bad_ask"))
        }
    }

    /// 定时任务（工作室的 Mac mini 让这台手机管理它）：DemoSchedule 照请求改、照真的 cca 说；刚点了「现在运行」的，它的会话过几秒也列在会话里
    func schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk) async -> ScheduleReply {
        try? await Task.sleep(for: .milliseconds(600))
        guard launcher.usable else { return .failed(RemoteFailure("nohost")) }
        guard launcher.info.canManage else { return .refused(code: "denied", text: "") }
        guard ManageOp.schedule(ask).payload != nil else { return .failed(RemoteFailure("bad_ask")) }
        let now = Date().timeIntervalSince1970
        return schedule.answer(ask, host: DemoAccounts.status(peer.pid, machine: peer.name, now: now, tweaks: tweaks), launcher: launcher, now: now)
    }

    private func takeScheduled(_ p: Peer, _ host: HostStatus?) {
        guard p.pid.hasPrefix("a1") else { return }
        for x in schedule.sessions(p.name, host: host, now: Date().timeIntervalSince1970) where !launched.contains(where: { $0.session.sid == x.session.sid }) {
            launched.append((p.pid, x.session, x.line))
        }
    }

    /// 一个会话现在共享给了谁：到点了的、没人打开的链接过了 10 分钟的不算
    private func current(_ sid: String, _ now: Double) -> [SessionShare] {
        (given[sid] ?? []).filter { ($0.until ?? .infinity) > now }
    }

    private static func newID() -> String { (0..<16).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined() }

    /// 一起恢复默认别名（和真的 cca team reset-aliases 一样算、一样说）：优先 team 给的，它没给的照第一个；有要改的先问（单子的编号是演示的），
    /// 同意了照改
    private func aliasResetAll(peer: Peer, team: String?, scope: String?) -> ManageResult {
        let st = DemoAccounts.status(peer.pid, machine: peer.name, now: Date().timeIntervalSince1970, tweaks: tweaks)
        let rows = (st?.accounts ?? []).filter { !$0.teamAliases.isEmpty }
        guard !rows.isEmpty else { return .refused(code: "alias_no_team", text: "") }
        if team == nil, rows.contains(where: { $0.teamAliases.count >= 2 }) { return .refused(code: "changed", text: "") }
        let picks = rows.map { a in (a, a.teamAliases.first { $0.id == team } ?? a.teamAliases[0]) }
        let moving = picks.filter { $0.0.name != $0.1.alias }
        let same = picks.count - moving.count
        if !moving.isEmpty && scope == nil {
            let list = moving.map { "\(Texts.toolName($0.0.tool)) 账号 \($0.0.name) → \($0.1.alias)" }.joined(separator: "；")
            return .consent(item: "alias_reset", title: "恢复默认别名", question: "把这 \(moving.count) 个账号的别名改回 Team 给的？",
                            detail: "要改的：\(list)。以后跟着 Team 改别名；登录、资料和端口都不变。", scope: "d0d0d0d0d0d0d0d0")
        }
        for (a, t) in moving { tweaks.names[a.id] = t.alias }
        guard !moving.isEmpty else { return .done(text: "\(same) 个账号的别名本来就是 Team 给的：以后跟着 Team 改") }
        return .done(text: "\(moving.count) 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变"
                     + (same > 0 ? "（另有 \(same) 个本来就是）" : ""))
    }

    func pair(_ invite: PairInvite, progress: @escaping @Sendable (PairStep) -> Void) async throws -> Peer {
        progress(.deriving)
        try await Task.sleep(for: .milliseconds(600))
        progress(.asking)
        try await Task.sleep(for: .milliseconds(500))
        progress(.confirming)
        try await Task.sleep(for: .milliseconds(400))
        // 共享的链接：多出一个只能看的会话，1 小时后就没有了
        let now = Date().timeIntervalSince1970
        let p = Peer(pid: Self.newID(), fp: "SHA256:demo", name: Texts.nonEmpty(invite.machine) ?? "演示的电脑", at: now,
                     server: invite.server, team: invite.team, share: invite.share ? PeerShare(sid: Self.newID(), until: now + 3600) : nil)
        if invite.share { incoming.append(p) } else { all.append(p) }
        return p
    }

    func unpair(_ peer: Peer) async -> Bool {
        all.removeAll { $0.pid == peer.pid }
        incoming.removeAll { $0.pid == peer.pid }
        return true
    }

    /// 列出来的会话换上在列表里改过的别名、现在共享给了几个；能操作的都改得了名、共享得了、贴得了图片（演示的终端里贴了只显示一行字）；
    /// 评审的意见在终端里定过了的不再列（只剩谁在评）
    private func dressed(_ s: RemoteSession) -> RemoteSession {
        let i = s.info
        let info = SessionInfo(machine: i.machine, tool: i.tool, name: i.name, cwd: i.cwd, since: i.since, viewOnly: i.viewOnly, aid: i.aid,
                               canEnd: i.canEnd, topic: i.topic, alias: aliases[s.sid] ?? i.alias, canRename: true, canImage: true,
                               swarm: i.swarm, turn: i.turn, review: reviewed.contains(s.sid) ? DemoReview.decided(i.review) : i.review,
                               canShare: true, shared: current(s.sid, Date().timeIntervalSince1970).count)
        return RemoteSession(sid: s.sid, info: info, online: s.online, viewers: s.viewers, busy: s.busy)
    }

    /// 起别名：和宿主一样清理（空白并成一个、去掉控制字符、最多 40 个字），一下就改好
    func rename(peer: Peer, session: RemoteSession, alias: String) async -> RenameResult {
        try? await Task.sleep(for: .milliseconds(500))
        guard session.attachable else { return .failed(RemoteFailure("nohost")) }
        let clean = CcaRemoteKit.clean(alias.split(whereSeparator: \.isWhitespace).joined(separator: " "), SessionInfo.aliasMax)
        aliases[session.sid] = clean
        return .done(alias: clean)
    }

    func link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Bool, fresh: Bool) -> TerminalLink {
        let mine = launched.first { $0.session.sid == session.sid }
        let l = DemoLink(session: session, readOnly: readOnly || session.info.viewOnly, launched: mine != nil, line: mine?.line)
        let sid = session.sid
        let lead = session.info.swarm?.worker == false
        l.ended = { [weak self] in
            self?.ended.insert(sid)
            self?.schedule.end(sid, now: Date().timeIntervalSince1970)
            // 结束领队就是结束整个协作：队员一起结束（和电脑上的 cca 一样）
            if lead { self?.ended.formUnion(DemoSwarm.workers) }
        }
        l.decided = { [weak self] in _ = self?.reviewed.insert(sid) }
        // 定过了的不再说等着的（重新接入也一样），还说谁在评
        if reviewed.contains(sid) { l.review = DemoReview.decided(l.review) }
        return l
    }

    func fingerprint(on server: ServerRef) -> String? { "SHA256:demo" }

    // 演示模式不登记推送、不碰钥匙串
    func servers() -> [ServerRef] { [] }
    func paths(on server: ServerRef) -> ServerPaths { ServerPaths() }
    func pushSet(on server: ServerRef, token: String, env: String, sids: [String]?, usage: Bool?) async -> PushSetResult {
        .failed(RemoteFailure("demo"))
    }
    func syncNoteKeys() {}
}

/// 演示的那个 Codex 会话（工作室的 Mac mini 上的「个人」，请了 Claude 的「工作」评审）里评审等着定的意见：2 条，定交不交给 ChatGPT（会话里的模型）。
/// 会话的说明里有（列表里那一行），接上以后终端上面那一排；定了以后只剩谁在评（DemoBackend 的 reviewed：终端的菜单里照样有「评审从头开始」）
enum DemoReview {
    static let sid = String(repeating: "9", count: 32)
    static let waiting = Review(to: "ChatGPT", n: 2, items: [
        Review.Item(id: 7, text: "按月切文件用的是服务器的时区：月底最后几个小时的账单会落进下个月的文件"),
        Review.Item(id: 8, text: "新加的 splitByMonth 没有测试；文件名改了格式，旧的导入脚本读不到"),
    ], by: "Claude")

    /// 定了以后：没有等着定的，还开着评审（宿主说的就是这样）
    static func decided(_ r: Review?) -> Review? {
        r.flatMap { r in r.by.flatMap { Review(to: r.to, n: 0, items: [], by: $0) } }
    }
}

/// 演示的会话共享：Team 里的几台设备；工作室的 Mac mini 上「部署排查」已经共享给了其中一台；别人共享给这台手机的一个会话（小李的，Codex）
enum DemoShares {
    /// 已经共享着的那个会话（「部署排查」）
    static let sid = String(repeating: "1", count: 32)
    static let members = [
        ShareMember(id: "b2b2b2b2b2b2b2b2", name: "MacBook Air", seenAge: 40),
        ShareMember(id: "d4d4d4d4d4d4d4d4", name: "小王的 MacBook Pro", seenAge: 20),
        ShareMember(id: "e5e5e5e5e5e5e5e5", name: "机房的 Linux", seenAge: 3 * 3600),
    ]

    static func first(now: Double) -> SessionShare {
        SessionShare(id: String(repeating: "d4", count: 16), outside: false, name: members[1].name, until: now + 5 * 3600, watching: true, member: members[1].id)
    }

    static func incoming(_ server: ServerRef, now: Double) -> Peer {
        Peer(pid: String(repeating: "c3", count: 16), fp: "SHA256:demo-shared", name: "小李的 Mac Studio", at: now - 600, server: server, team: nil,
             share: PeerShare(sid: String(repeating: "4", count: 32), until: now + 50 * 60))
    }

    /// 共享来的那一个会话（和真的一样：只说得出是哪个程序、别名、什么时候起的）
    static func sessions(_ p: Peer, started t: Double) -> [RemoteSession] {
        guard let s = p.share else { return [] }
        return [RemoteSession(sid: s.sid, info: SessionInfo(machine: p.name, tool: "codex", name: "", cwd: "", since: t - 35 * 60, viewOnly: true, alias: "数据迁移"),
                              online: true, viewers: 1)]
    }

    static func seconds(_ l: ShareLife) -> Double? {
        switch l {
        case .end: return nil
        case .halfHour: return 1800
        case .hour: return 3600
        case .workday: return 8 * 3600
        case .day: return 86400
        case .week: return 7 * 86400
        }
    }

    /// 演示的链接：样子和真的一样，服务器是演示的
    static func url(_ p: Peer) -> String {
        let name = p.name.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? ""
        return "cca-remote://share?v=1&u=https%3A%2F%2Fdemo.example.com&c=DEMO-DEMO-DEMO-DEMO&n=\(name)"
    }

    // 电脑上的 cca 问的那两句的说明（和 bash 的 remote_share 一样）
    static func controlDetail(_ to: [ShareMember], _ life: String) -> String {
        let who = to.map { "「\($0.name)」" }.joined(separator: "、")
        let ids = to.map { "「\($0.name)」是 \($0.id)" }.joined(separator: "、")
        return "\(who)能接进这一个会话，看得到它最近留着的输出和之后屏幕上的一切，还能往里打字：等于能在这台机器上用这个账号让会话里的工具执行命令、改文件。"
            + "改不了名、结束不了会话，看不到这台机器上别的会话。多久：\(life)，随时能停止共享。只想让对方看的话，共享成「只能看」。"
            + "有哪些设备是 Team 的服务器说的，要确认没弄错，就和对方对一下核对码：\(ids)（对方运行 cca remote share 看得到自己的）。"
    }

    static func linkDetail(_ life: String) -> String {
        "10 分钟内第一台打开链接的设备（手机上的 cca App、装了 cca 的电脑）能看这一个会话 \(life)：它最近留着的输出和之后屏幕上的一切，里面有密钥、私人信息的话对方也看得到。"
            + "对方只能看：打不了字、改不了名、结束不了会话，看不到这台机器上别的会话。到时间、会话结束或者你停止共享就断开。谁先打开就是谁的，只发给要给看的人。"
    }
}

/// 演示的多账号协作（工作室的 Mac mini 上的）：协作的编号、领队和两个队员（api、copy）的会话编号，看板上的几条，判别器的偏好表
enum DemoSwarm {
    static let id = "5a1c2e3f4b6d7e80"
    static let lead = String(repeating: "6", count: 32)
    static let workers = [String(repeating: "7", count: 32), String(repeating: "8", count: 32)]

    /// 看板（时间照演示开始的时候 t 算，和几个会话的时间对得上）：判别器的建议、领队派的活、队员说的、api 这一轮的结果（另存了全文）
    static func entries(_ t: Double) -> [BoardEntry] {
        let api = "api（Codex · gpt-6.2-sol）", copy = "copy（Antigravity · gemini-4-carbon）"
        return [
            BoardEntry(n: 1, at: t - 33 * 60, by: "lead", tool: "claude", kind: .route,
                       text: "api 的活归为「改代码、跑测试」（code）：建议 Claude Code · Fable，其次 Claude Code · Opus；适合 Claude Code"),
            BoardEntry(n: 2, at: t - 32 * 60, by: "lead", tool: "claude", kind: .task, to: "api", text: "登录接口加上「记住我」：remember 参数、30 天的令牌，测试一起补"),
            BoardEntry(n: 3, at: t - 32 * 60 + 20, by: "lead", tool: "claude", kind: .route,
                       text: "copy 的活归为「纯文字」（text）：建议 Antigravity · Gemini 4 Carbon；不一定要 Claude Code"),
            BoardEntry(n: 4, at: t - 31 * 60, by: "lead", tool: "claude", kind: .task, to: "copy", text: "照新设计稿改登录页的文案：标题、按钮、出错时的提示"),
            BoardEntry(n: 5, at: t - 20 * 60, by: "copy", tool: "agy", model: "gemini-4-carbon", kind: .post, text: "文案放在 src/i18n/login.json 里了，按钮的字比以前短",
                       who: copy),
            BoardEntry(n: 6, at: t - 3 * 60, by: "api", tool: "codex", model: "gpt-6.2-sol", kind: .result,
                       text: "做完了：登录接口加了 remember，令牌 30 天；改了 api/login.ts、api/token.ts，测试全过", full: true, who: api),
            BoardEntry(n: 7, at: t - 2 * 60, by: "lead", tool: "claude", kind: .post, to: "copy", text: "出错提示照 #6 的接口说，别写死「7 天」"),
        ]
    }

    /// 另存了全文的那几条（编号 → 全文）
    static let full: [Int: String] = [
        6: "摘要：登录接口加上了「记住我」\n\n改动：\n- api/login.ts：remember 为 true 时发 30 天的令牌\n- api/token.ts：令牌带上过期时间\n- tests/login.test.ts：加了 4 个用例\n\nnpm test：58 passed",
    ]

    /// 判别器能选的模型（和真的 cca 列的一样：三种工具各自的）
    static let choices: [(String, String, String)] = [
        ("claude", "fable", "Claude Code · Fable"), ("claude", "opus", "Claude Code · Opus"), ("claude", "sonnet", "Claude Code · Sonnet"),
        ("claude", "haiku", "Claude Code · Haiku"), ("codex", "gpt-6.2-sol", "Codex · GPT-6.2 Sol"), ("codex", "gpt-6.2-astra", "Codex · GPT-6.2 Astra"),
        ("codex", "gpt-6.1-terra", "Codex · GPT-6.1 Terra"), ("codex", "gpt-6.1-sol", "Codex · GPT-6.1 Sol"), ("codex", "gpt-6-astra", "Codex · GPT-6 Astra"),
        ("codex", "gpt-6-sol", "Codex · GPT-6 Sol"), ("codex", "gpt-6-luna", "Codex · GPT-6 Luna"), ("agy", "gemini-4-neon", "Antigravity · Gemini 4 Neon"),
        ("agy", "gemini-4-hydrogen", "Antigravity · Gemini 4 Hydrogen"), ("agy", "gemini-4-carbon", "Antigravity · Gemini 4 Carbon"),
        ("agy", "gemini-4-argon", "Antigravity · Gemini 4 Argon"), ("agy", "claude-opus-5-5", "Antigravity · Claude Opus 5.5"),
        ("agy", "claude-sonnet-5-5", "Antigravity · Claude Sonnet 5.5"),
    ]

    /// 几类和 cca 给的说法（route.rs 的 KINDS）
    static let kinds: [(String, String)] = [
        ("code", "改代码、跑测试"), ("review", "只读代码（审查、找问题）"), ("text", "纯文字（写、改、翻译、总结、抽取）"),
        ("research", "要联网查"), ("vision", "看图、读 PDF"), ("reason", "推理、算法"),
    ]

    /// cca 默认的偏好表（2026-12-10 定的：改代码先 Fable、Opus，纯文字先 Gemini 4 Carbon）
    static let defaultRoute: [String: [String]] = ["code": ["claude:fable", "claude:opus"], "text": ["agy:gemini-4-carbon"]]

    /// 偏好表（mine：演示里改过的，nil 是 cca 默认的）
    static func route(_ mine: [String: [String]]?) -> SwarmRoute {
        let all = choices.compactMap { SwarmRouteChoice(tool: $0.0, model: $0.1, label: $0.2) }
        let table = mine ?? defaultRoute
        return SwarmRoute(custom: mine != nil, defaultSince: "2026-12-10", judge: false,
                          kinds: kinds.map { k in SwarmRouteKind(kind: k.0, text: k.1, models: (table[k.0] ?? []).compactMap { s in all.first { $0.spec == s } }) },
                          choices: all)
    }
}

/// 演示的「新建会话」：工作室的 Mac mini 上写好了三个模板（两个能带开场白，第一个带着「协作」；Codex 的那个写了文件夹，另外两个起的时候选项目），
/// 起的时候挑账号（Claude Code 的有工作、备用、API 三个，Codex 的只有个人：替人选好），选好了由谁评审的能打开「并行评审」，MacBook Air 的启动器不在线、
/// cca 是旧版的
enum DemoLaunch {
    /// 起的时候能选的项目：两个授权目录，近来开过会话的四个在前（和演示的会话、用量里的那几个目录对得上）
    static let projects = LaunchProjects(
        roots: ["~/Projects", "~/srv"],
        dirs: ["~/Projects/site", "~/srv/billing", "~/srv/api", "~/Projects/docs",
               "~/Projects", "~/Projects/blog", "~/Projects/design", "~/Projects/ios-app", "~/Projects/playground", "~/Projects/scripts",
               "~/srv", "~/srv/deploy", "~/srv/migrate", "~/srv/search"],
        recent: 4)

    /// 起会话时能打开并行评审的（启动器的说明里的 rv）：照这台电脑的状态里选着的，换了、去掉了跟着变；旧版的 cca 没有
    static func reviews(_ st: HostStatus) -> [String: String]? {
        guard st.reviewPerSession else { return nil }
        var out: [String: String] = [:]
        for b in st.reviewers {
            if case .account(let by, _) = b.reviewer { out[b.tool] = by }
        }
        return out
    }

    static func launcher(_ p: Peer, reviews: [String: String]? = nil) -> HostLauncher? {
        switch p.pid.prefix(2) {
        case "a1":
            let t = [
                LaunchTemplate(id: "0a1b2c3d", digest: "0123456789abcdef", name: "修 bug", tool: "claude", account: "启动时选账号",
                               aid: "", dir: "启动时选项目", args: "--append-system-prompt '说中文'", line: true,
                               model: "opus", effort: "high",
                               swarm: LaunchSwarm(max: 3, accounts: [.init(tool: "codex", name: "个人"), .init(tool: "claude", name: "备用"),
                                                                     .init(tool: "claude", name: "API")]), pick: true),
                LaunchTemplate(id: "1b2c3d4e", digest: "123456789abcdef0", name: "整理笔记", tool: "codex", account: "个人",
                               aid: DemoAccounts.aid(2), dir: "~/notes", args: "", line: true, fast: true),
                LaunchTemplate(id: "2c3d4e5f", digest: "23456789abcdef01", name: "先写方案", tool: "claude", account: "启动时选账号",
                               aid: "", dir: "启动时选项目", args: "--permission-mode plan", line: false, pick: true),
            ]
            let a = [
                LaunchAccount(id: DemoAccounts.id(1), tool: "claude", name: "工作", aid: DemoAccounts.aid(1)),
                LaunchAccount(id: DemoAccounts.id(3), tool: "claude", name: "备用", aid: DemoAccounts.aid(3)),
                LaunchAccount(id: DemoAccounts.id(7), tool: "claude", name: "API"),
                LaunchAccount(id: DemoAccounts.id(2), tool: "codex", name: "个人", aid: DemoAccounts.aid(2)),
            ]
            return HostLauncher(sid: String(repeating: "f1", count: 16),
                                info: LauncherInfo(machine: p.name, templates: t, accounts: a, reviews: reviews, canManage: true, canResume: true),
                                online: true)
        case "b2":
            let t = [
                LaunchTemplate(id: "3d4e5f60", digest: "3456789abcdef012", name: "写周报", tool: "claude", account: "账号 2",
                               aid: DemoAccounts.aid(4), dir: "~/Documents", args: "", line: true),
            ]
            let a = [LaunchAccount(id: DemoAccounts.id(4), tool: "claude", name: "账号 2", aid: DemoAccounts.aid(4))]
            return HostLauncher(sid: String(repeating: "f2", count: 16), info: LauncherInfo(machine: p.name, templates: t, accounts: a),
                                online: false)
        default:
            return nil
        }
    }
}

/// 演示的账号（总览、用量统计、折合金额、共享与同步）：两台电脑上的几个账号，用量、重置时间、折合金额照现在算。在用的、额度用完了的、
/// 建议先用的、登录失效的、Antigravity 的几组额度、Codex 还能重置额度、第三方 API 的，各有一个；四个档位的套餐都有（按套餐筛：Claude 有
/// Pro、Max、Ultra），ChatGPT 的两台电脑上都有。两台电脑在同一个 Team 里（工作室的 Mac mini 是建 Team 的管理员，MacBook Air 的配置
/// 还没同步）；折合金额：每个账号带着用过它的设备（编号是 studio、lab、air、office），用过两台设备的两个账号各台分开（有一台很久没同步上来），
/// 个人（ChatGPT）有一个没有公开价格的模型，工作室的 Mac mini 有一些认不出是哪个账号的用量（「无法识别账号」）和一个不在它账号列表里的
/// Claude 账号（「不在列表里的账号」）
enum DemoAccounts {
    /// 第 n 个账号的编号、会话说明里的账号摘要
    static func id(_ n: Int) -> String { String(repeating: String(format: "%x", n), count: 16) }
    static func aid(_ n: Int) -> String { String(repeating: String(format: "c%x", n), count: 16) }
    /// 第 n 个 Team 按配对算的编号（账号的 team_aliases 里的 id）
    static func team(_ n: Int) -> String { String(repeating: String(format: "e%x", n), count: 8) }
    /// 以前的第 n 个会话按配对算的编号（会话、评审导图里的「续接」）
    static func past(_ n: Int) -> String { String(repeating: String(format: "d%x", n), count: 8) }

    static func status(_ pid: String, machine: String, now: Double, tweaks: DemoTweaks = DemoTweaks()) -> HostStatus? {
        var accounts: [[String: Any]]
        switch pid.prefix(2) {
        case "a1": accounts = [work(now), personal(now), spare(now), api(now)]
        case "b2": accounts = [second(now), go(now), gemini(now)]
        default: return nil
        }
        accounts = tweaks.apply(accounts, pid: pid, machine: machine, now: now)
        let kept = tweaks.dropped[id(3)] == false   // 「备用」选了保留
        // 和真的一样经 JSON 读一遍（数、true / false 的样子和服务器给的一样）
        var doc: [String: Any] = ["v": 1, "machine": machine, "accounts": accounts, "at": now - 180]
        let host = "team.example.com:18445", entry = "entry.example.com:18445"
        switch pid.prefix(2) {
        case "a1":
            // 这台电脑在设备列表里的编号、它自己认不出是哪个账号的用量（「无法识别账号」那一组；unattributed 是它近 30 天的）
            let o = orphan(now, name: "studio-mac")
            doc["cost"] = ["prices_date": "2026-11-01", "updated": (now - 240).rounded(), "unattributed": (o["sum"] as? [Int])?.last ?? 0,
                           "me": studio, "orphan": o, "removed": removed(now), "sessions": sessions(pid, now: now, kept: kept),
                           "sessions_by_usd": sessionsByUSD(pid, now: now, kept: kept)]
            // Team 有一个入口：这台直接连着服务器，另一台经入口连
            doc["team"] = ["name": "示例 Team", "role": "admin", "state": "ok", "seq": 12, "accounts": 3, "device": "studio-mac", "host": host,
                           "joined": (now - 40 * 86400).rounded(), "plan": plan(now), "entries": [entry]]
            // 电脑上 cca 的版本、「远程会话」的开关开着、这台手机能操作、能远程管理
            doc["cca"] = "3.8.1"
            doc["remote"] = tweaks.remote[pid] ?? true
            doc["inline"] = tweaks.inline[pid] ?? false
            doc["lan"] = tweaks.lan[pid] ?? true
            doc["allow"] = "control"
            doc["manage"] = true
            doc["cost_line"] = tweaks.costLine[pid] ?? true
            doc["cost_review"] = tweaks.reviewDoc(pid)
            doc["fp_threshold"] = tweaks.thresholdDoc(pid)
            doc["session_limits"] = tweaks.limitsDoc(pid)
            // 并行评审：旧版的 cca 只有 reviewer（Claude Code 的会话那一份），新版的三种工具的会话各一份（reviewers），启动时打开了的会话才评审（review_launch）
            doc["review_launch"] = 1
            // 这台手机能续接它上面以前的会话（另一台的 cca 旧一些，还不能）
            doc["resume_launch"] = 1
            doc["resume"] = true
            let listed = doc["accounts"] as? [[String: Any]] ?? []
            doc["reviewer"] = tweaks.reviewerDoc(pid, reviewed: "claude", accounts: listed)
            doc["reviewers"] = Dictionary(uniqueKeysWithValues: HostReviewer.reviewed.map { ($0, tweaks.reviewerDoc(pid, reviewed: $0, accounts: listed)) })
            doc["reviews"] = reviews(now, kept: kept)
            doc["browser_macs"] = macsDoc()
            // 能一键备份、一起开关自动同步（「共享与同步」页有「所有账号的浏览器」）；备份、同步分开（「全部备份」「全部同步」：这台是建 Team 的设备，账号都由它备份），
            // 能只同步一个账号（「更多」里的「立即同步」）
            doc["browser_all"] = true
            doc["browser_now"] = true
            doc["browser_now_one"] = true
            doc["relay"] = tweaks.relayDoc(pid, now: now)
            // 能开多账号协作（「⋯」里有「判别器…」）
            doc["swarm"] = 1
            // 有定时任务（「远程会话」页上多一个切换）：DemoSchedule
            doc["schedule"] = 1
            doc["risk_settings"] = tweaks.riskSettingsDoc(pid)
            doc["risk"] = tweaks.hostRiskDoc(pid, accounts: listed, now: now)
            doc["cemetery"] = tweaks.hostCemeteryDoc(accounts: listed, now: now)
            doc["safeguard"] = safeguardDoc(now, warn: tweaks.safeguardWarns(pid))
        default:
            doc["cost"] = ["prices_date": "2026-11-01", "updated": (now - 3600).rounded(), "me": air, "sessions": sessions(pid, now: now, kept: kept),
                           "sessions_by_usd": sessionsByUSD(pid, now: now, kept: kept)]
            doc["team"] = ["name": "示例 Team", "role": "member", "state": "pending", "seq": 11, "accounts": 3, "device": "macbook-air",
                           "host": host, "joined": (now - 9 * 86400).rounded(), "plan": plan(now), "entries": [entry], "via": entry]
            // 旧一点的 cca（有新版本：总览上一条提示）；「远程会话」的开关关着（之前起的会话照样接得上）；共享设置里有一项会盖掉账号的
            // 接口、后台刷新 ChatGPT 的用量失败了（各在那个工具的总览上一条提示）
            doc["cca"] = "3.8.0"
            doc["update"] = "3.8.1"
            doc["remote"] = tweaks.remote[pid] ?? false
            doc["allow"] = "control"
            doc["problems"] = [["code": "settings_problems", "tool": "claude", "items": ["settings.json:ANTHROPIC_BASE_URL"]],
                               ["code": "usage_failed", "tool": "codex"]]
            doc["fp_threshold"] = tweaks.thresholdDoc(pid)
            doc["relay"] = tweaks.relayDoc(pid, now: now)
            // 实际模型里这台电脑上无法识别账号的那一份（Antigravity App 里的、直接运行 agy 的；写在 Gemini 账号的那一节下面）
            doc["act"] = actualDoc(now, own: false)
        }
        guard let d = try? JSONSerialization.data(withJSONObject: doc),
              let j = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any] else { return nil }
        return HostStatus(json: j, age: 175, received: now)
    }

    /// 实际模型（宿主的 act）：Gemini 账号的那一份（有两种与选的模型不一致），和那台电脑上无法识别账号的那一份（多半是 Antigravity App 里的）。
    /// 每一行是 [结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]；时间落在整点上（电脑记的是所在的小时）
    private static func actualDoc(_ now: Double, own: Bool) -> [String: Any] {
        let ago = { (hours: Double) in ((now - hours * 3600) / 3600).rounded(.down) * 3600 }
        if own {
            return ["n": 1840, "d": 49, "days": 30, "rows": [
                ["other", "cli", "Gemini Neon (High)", "gemini-4-carbon", 12, ago(52), ago(51)] as [Any],
                ["variant", "cli", "Gemini Carbon (High)", "gemini-4-carbon-ultra-b", 37, ago(96), ago(72)] as [Any],
                ["same", "cli", "", "gemini-4-carbon", 1503, ago(29 * 24), ago(1)] as [Any],
                ["same", "cli", "", "gemini-4-neon", 288, ago(21 * 24), ago(12)] as [Any],
            ]]
        }
        return ["n": 215, "d": 3, "days": 30, "rows": [
            ["variant", "app", "Gemini Carbon (High)", "gemini-4-carbon-ultra-b", 3, ago(72), ago(72)] as [Any],
            ["same", "app", "", "gemini-4-carbon", 180, ago(21 * 24), ago(2)] as [Any],
            ["same", "cli", "", "gemini-4-neon", 32, ago(96), ago(96)] as [Any],
        ]]
    }

    /// 触发 SafeGuard 的次数，整机的那几样：从 68 天前的会话记录数起；今天、这一周、这个月到什么时候照这台手机的日历算；有一次认不出是哪个账号的
    private static func safeguardDoc(_ now: Double, warn: Bool) -> [String: Any] {
        let d = Date(timeIntervalSince1970: now)
        let end = { (c: Calendar.Component) in (Calendar.current.dateInterval(of: c, for: d)?.end ?? d.addingTimeInterval(86400)).timeIntervalSince1970 }
        return ["on": true, "warn": warn, "since": (now - 68 * 86400).rounded(), "ends": [end(.day), calendarWeekEnd(now), end(.month)], "none": 1]
    }

    private static func window(_ used: Double, in seconds: Double, _ now: Double) -> [String: Any] {
        ["utilization": used, "resets_epoch": (now + seconds).rounded(), "reset": false]
    }

    /// 模型检测的结论（宿主的 fp，status.rs 的 fp_of）：一个系列是（系列、叫法、结论、像什么、把握、最像的模型）；答出来的照 3/3 算，
    /// 额度用完的是 0/1，tentative 里的系列只供参考（2/3）；by 是在哪台设备上检测的，auto 是自动检测的，next 是主动检测要等到的时候。
    /// 比出来的带着回答像要的模型的比例（shares 里的，没写的正常的照把握）和阈值（默认 60%；改过的 DemoTweaks.apply 照改过的重新下结论）
    static func fp(_ models: [(String, String, String, String?, Double?, String?)], at: Double, tentative: Set<String> = [], by: String? = nil,
                   auto: Bool = false, next: Double? = nil, shares: [String: Double] = [:]) -> [String: Any] {
        var d: [String: Any] = ["at": at.rounded(), "data": "2026-11-20", "models": models.map { m -> [String: Any] in
            let limit = m.2 == "limit", unsure = tentative.contains(m.0)
            var e: [String: Any] = ["series": m.0, "label": m.1, "verdict": m.2, "valid": limit ? 0 : unsure ? 2 : 3, "asked": limit ? 1 : 3]
            if let like = m.3 { e["like"] = like }
            if let c = m.4 { e["confidence"] = c }
            if let top = m.5 { e["top"] = top }
            if let s = shares[m.0] ?? (m.2 == "ok" ? m.4 : nil) {
                e["share"] = s
                e["threshold"] = 60
            }
            if unsure { e["tentative"] = true; e["note"] = "3 道题里 1 道没答出来" }
            if limit { e["note"] = "API Error: Rate limit reached for requests" }
            return e
        }]
        if let by { d["by"] = by }
        if auto { d["auto"] = true }
        if let next { d["next"] = next.rounded() }
        return d
    }

    /// 演示的浏览器资料（建的、导入的、几份备份的时候）照这个时候往前数：头一次用到演示数据的时候，之后不动。备份的编号是照时间起的，
    /// 跟着现在走的话每次重新算账号的状态都变一次，手机拿着刚列出来的那一份请电脑恢复时就对不上（电脑说没有这一份）
    static let browserSince = Date().timeIntervalSince1970

    /// 备份的编号（cca 的样子：那台电脑的本地时间 YYYYmmdd-HHMMSS）
    static func stamp(_ epoch: Double) -> String { local(epoch, "yyyyMMdd-HHmmss") }

    /// cca 说时间的样子（恢复以前问的那一句里的：2026-12-16 12:14）
    static func minute(_ epoch: Double) -> String { local(epoch, "yyyy-MM-dd HH:mm") }

    private static func local(_ epoch: Double, _ format: String) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = format
        return f.string(from: Date(timeIntervalSince1970: epoch))
    }

    /// 演示的 Team 的浏览器服务是哪一档（status.rs 的 team_of 的 plan）：Pro，2/20 个账号，明年到期
    private static func plan(_ now: Double) -> [String: Any] {
        ["id": "pro", "label": "Pro", "tier": "standard", "used": 2, "max": 20, "exp": (now + 323 * 86400).rounded()]
    }

    /// 电脑自己的真实硬件（过验证：status.rs 放上来的 browser_macs 的 host，和它的 macOS）：选机型的那一页才写
    static let hostLine = "Apple M4 Pro · 14 核 · macOS 26.7.4", hostOS = "26.7.4"
    /// 演示里这台电脑自己原来的浏览器配置（换回它以后网站看到的电脑）：真实硬件，不写芯片和系统
    static let ownHardware = "真实硬件"

    /// 浏览器的配置换过了的样子（DemoTweaks.browserConfigs）：改用 Team 的以后一致、自己原来的留着；换回自己的以后不一样
    static func switched(_ b: [String: Any], team: Bool) -> [String: Any] {
        var b = b
        if team, b["cfg"] as? String == "differs", let theirs = b.removeValue(forKey: "hwt") {
            b["hw"] = theirs
            b["cfg"] = "synced"
            b["own"] = true
        } else if !team, b["cfg"] as? String == "synced" {
            b["hwt"] = b["hw"]
            b["hw"] = ownHardware
            b["cfg"] = "differs"
            b["own"] = nil
        }
        // 「机型和系统…」从换成的那一款、那一版改起（真实硬件的是 host）
        if var p = b["pick"] as? [String: Any], let hw = b["hw"] as? String {
            let parts = hw.components(separatedBy: " · ")
            if hw == ownHardware {
                p["m"] = HostMacs.hostID
                p["os"] = hostOS
            } else if let m = macs.first(where: { $0.1.hasPrefix(parts.prefix(2).joined(separator: " · ") + " · ") }) {
                p["m"] = m.0
            }
            if let v = parts.last, v.hasPrefix("macOS ") { p["os"] = String(v.dropFirst("macOS ".count)) }
            b["pick"] = p
        }
        if b["hw"] as? String == ownHardware { b["real"] = true } else { b.removeValue(forKey: "real") }
        return b
    }

    /// 给浏览器指定过机型和系统的样子（DemoTweaks.browserPicks）：改的是 Team 定的那一份时版本加一、照样一致；改的是这台电脑自己的，和 Team 定的不一样
    static func picked(_ b: [String: Any], model: String, system: String) -> [String: Any] {
        var b = b
        var p = b["pick"] as? [String: Any] ?? [:]
        if p["team"] as? Bool == true { b["rev"] = (b["rev"] as? Int ?? 0) + 1 }
        p["m"] = model
        if model == HostMacs.hostID {
            // 真实硬件：网站看到的是电脑自己的，系统也是
            b["hw"] = ownHardware
            b["real"] = true
            p["os"] = hostOS
        } else {
            let name = macs.first { $0.0 == model }?.1 ?? ""
            b["hw"] = (name.components(separatedBy: " · ").prefix(2) + ["macOS \(system)"]).joined(separator: " · ")
            b.removeValue(forKey: "real")
            p["os"] = system
        }
        b["pick"] = p
        return b
    }

    /// 开关过「自动更新内核」的样子（DemoTweaks.browserKernels）：打开的用电脑上最新的那一版，关掉的停在现在这一版
    static func followed(_ b: [String: Any], on: Bool) -> [String: Any] {
        guard var k = b["ker"] as? [String: Any] else { return b }
        var b = b
        if on, let new = k.removeValue(forKey: "new") { k["v"] = new }
        k["auto"] = on
        b["ker"] = k
        return b
    }

    /// 能指定的机型和系统（status.rs 放上来的 browser_macs，照 cca 内置的那份目录）：机型是（编号、名字、从第几个系统起装得上），系统旧的在前
    static let macs: [(String, String, Int)] = [
        ("apple-m6-mini-12c", "Mac mini (2026) · Apple M6 · 12 核 · 12 核 GPU", 10),
        ("apple-m6-mbp14", "MacBook Pro (14-inch, M6) · Apple M6 · 12 核 · 12 核 GPU", 12),
        ("apple-m6-imac24-12c", "iMac (24-inch, 2026) · Apple M6 · 12 核 · 12 核 GPU", 12),
        ("apple-m6-imac24-10c", "iMac (24-inch, 2026) · Apple M6 · 10 核 · 10 核 GPU", 12),
        ("apple-m5-max-studio-32g", "Mac Studio (2026) · Apple M5 Max · 18 核 · 32 核 GPU", 10),
        ("apple-m5-max-studio-40g", "Mac Studio (2026) · Apple M5 Max · 18 核 · 40 核 GPU", 10),
        ("apple-m5-ultra-studio", "Mac Studio (2026) · Apple M5 Ultra · 36 核 · 80 核 GPU", 10),
        ("apple-m5-max-mbp16", "MacBook Pro (16-inch, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 3),
        ("apple-m5-max-mbp16-32g", "MacBook Pro (16-inch, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 3),
        ("apple-m5-max-mbp16-oled-32g", "MacBook Pro (16-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 12),
        ("apple-m5-max-mbp16-oled-40g", "MacBook Pro (16-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 12),
        ("apple-m5-ultra-studio-30c", "Mac Studio (2026) · Apple M5 Ultra · 30 核 · 64 核 GPU", 10),
        ("apple-m5-max-mbp14-40g", "MacBook Pro (14-inch, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 3),
        ("apple-m5-max-mbp14-32g", "MacBook Pro (14-inch, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 3),
        ("apple-m5-pro-mbp16", "MacBook Pro (16-inch, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 3),
        ("apple-m5-pro-mbp14-oled-18c", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 12),
        ("apple-m5-pro-mbp14-15c", "MacBook Pro (14-inch, 2026) · Apple M5 Pro · 15 核 · 16 核 GPU", 3),
        ("apple-m5-pro-mini-15c", "Mac mini (2026) · Apple M5 Pro · 15 核 · 16 核 GPU", 10),
        ("apple-m5-pro-mbp16-oled", "MacBook Pro (16-inch PROLED XDR, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 12),
        ("apple-m5-pro-mbp14-18c", "MacBook Pro (14-inch, 2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 3),
        ("apple-m5-pro-mbp14-oled-15c", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Pro · 15 核 · 16 核 GPU", 12),
        ("apple-m5-max-mbp14-oled-40g", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 40 核 GPU", 12),
        ("apple-m5-max-mbp14-oled-32g", "MacBook Pro (14-inch PROLED XDR, 2026) · Apple M5 Max · 18 核 · 32 核 GPU", 12),
        ("apple-m5-pro-mini-18c", "Mac mini (2026) · Apple M5 Pro · 18 核 · 20 核 GPU", 10),
        ("apple-m5-mbp14", "MacBook Pro (14-inch, 2025) · Apple M5 · 10 核 · 10 核 GPU", 3),
        ("apple-m5-air15", "MacBook Air (15-inch, 2026) · Apple M5 · 10 核 · 10 核 GPU", 3),
        ("apple-m5-air13", "MacBook Air (13-inch, 2026) · Apple M5 · 10 核 · 10 核 GPU", 3),
        ("apple-m5-air13-8g", "MacBook Air (13-inch, 2026) · Apple M5 · 10 核 · 8 核 GPU", 3),
        ("apple-m4-max-studio-16c", "Mac Studio (2025) · Apple M4 Max · 16 核 · 40 核 GPU", 0),
        ("apple-m4-max-studio-14c", "Mac Studio (2025) · Apple M4 Max · 14 核 · 32 核 GPU", 0),
        ("apple-m4-max-mbp16-14c", "MacBook Pro (16-inch, 2024) · Apple M4 Max · 14 核 · 32 核 GPU", 0),
        ("apple-m4-max-mbp16", "MacBook Pro (16-inch, 2024) · Apple M4 Max · 16 核 · 40 核 GPU", 0),
        ("apple-m4-pro-mbp16", "MacBook Pro (16-inch, 2024) · Apple M4 Pro · 14 核 · 20 核 GPU", 0),
        ("apple-m4-max-mbp14-16c", "MacBook Pro (14-inch, 2024) · Apple M4 Max · 16 核 · 40 核 GPU", 0),
        ("apple-m4-max-mbp14-14c", "MacBook Pro (14-inch, 2024) · Apple M4 Max · 14 核 · 32 核 GPU", 0),
        ("apple-m4-pro-mbp14", "MacBook Pro (14-inch, 2024) · Apple M4 Pro · 14 核 · 20 核 GPU", 0),
        ("apple-m4-pro-mbp14-12c", "MacBook Pro (14-inch, 2024) · Apple M4 Pro · 12 核 · 16 核 GPU", 0),
        ("apple-m4-pro-mini-12c", "Mac mini (2024) · Apple M4 Pro · 12 核 · 16 核 GPU", 0),
        ("apple-m4-pro-mini-14c", "Mac mini (2024) · Apple M4 Pro · 14 核 · 20 核 GPU", 0),
        ("apple-m4-mini", "Mac mini (2024) · Apple M4 · 10 核 · 10 核 GPU", 0),
        ("apple-m4-mbp14", "MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU", 0),
        ("apple-m4-imac24-10c", "iMac (24-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU", 0),
        ("apple-m4-air15", "MacBook Air (15-inch, 2025) · Apple M4 · 10 核 · 10 核 GPU", 0),
        ("apple-m4-air13-8g", "MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU", 0),
        ("apple-m4-air13-10g", "MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 10 核 GPU", 0),
        ("apple-m4-imac24-8c", "iMac (24-inch, 2024) · Apple M4 · 8 核 · 8 核 GPU", 0),
        ("apple-a18-pro-neo", "MacBook Neo · Apple A18 Pro · 6 核 · 5 核 GPU", 3),
        ("apple-m3-ultra-studio-28c", "Mac Studio (2025) · Apple M3 Ultra · 28 核 · 60 核 GPU", 0),
        ("apple-m3-ultra-studio-32c", "Mac Studio (2025) · Apple M3 Ultra · 32 核 · 80 核 GPU", 0),
        ("apple-m3-max-mbp16-16c", "MacBook Pro (16-inch, Nov 2023) · Apple M3 Max · 16 核 · 40 核 GPU", 0),
    ]
    static let macSystems = [
        "15.7.9", "15.8.3", "15.8.4", "26.5.1", "26.5.2", "26.6.0", "26.6.2", "26.7.2", "26.7.3", "26.7.4", "27.0.0", "27.0.1", "27.2.0",
        "27.2.1", "27.3.0",
    ]

    private static func macsDoc() -> [String: Any] {
        ["models": macs.map { ["id": $0.0, "name": $0.1, "from": $0.2] as [String: Any] }, "systems": macSystems, "host": hostLine]
    }

    /// 账号浏览器的资料（status.rs 的 browser_of 放上来的样子）：这份资料的编号（还没打开过的没有）、建的时候和设备、从哪台 Mac 导入的
    /// （导出它的设备、导出的时候、导入的时候），几份备份（时间、大小、为什么备份的：nil 是手动的）；extra：还差哪一步（need）、网站看到的是什么样的
    /// 电脑和 Team 定的对得怎样（hw、cfg、rev、hwt、own），和云端自动同步（cloud：云端最近的一份是什么时候的，sync：开没开）
    static func browser(id: String?, made: Double?, dev: String?, from: (dev: String, made: Double, at: Double)? = nil,
                        backups: [(at: Double, size: Int, auto: String?)], extra: [String: Any] = [:]) -> [String: Any] {
        var b: [String: Any] = ["keep": 5, "backups": backups.map { browserBackup(at: $0.at, size: $0.size, auto: $0.auto) }].merging(extra) { $1 }
        if let id {
            b["id"] = id
            b["used"] = true
        }
        if let made { b["made"] = made.rounded() }
        if let dev { b["dev"] = dev }
        if let from { b["from"] = ["dev": from.dev, "made": from.made.rounded(), "at": from.at.rounded()] }
        return b
    }

    /// 一份备份（browser 的 backups 里的一项）
    static func browserBackup(at: Double, size: Int, auto: String?) -> [String: Any] {
        var d: [String: Any] = ["id": stamp(at), "at": at.rounded(), "size": size]
        if let auto { d["auto"] = auto }
        return d
    }

    private static func usage(_ now: Double, _ extra: [String: Any]) -> [String: Any] {
        ["source": "live", "fetched_epoch": now - 200, "stale": false].merging(extra) { $1 }
    }

    /// 最近几周的用量：最后一周是还没过完的这一周（到 end 为止）
    private static func weeks(_ used: [Double], current: Double, end: Double, partial: Set<Int> = [], resets: [Int: Int] = [:]) -> [String: Any] {
        let week = 7 * 86400.0
        var out: [[String: Any]] = []
        for (i, p) in used.enumerated() {
            let e = end - Double(used.count - i) * week
            out.append(["start_epoch": e - week, "end_epoch": e, "used_percent": p, "resets": resets[i] ?? 0, "current": false,
                        "partial": partial.contains(i)])
        }
        out.append(["start_epoch": end - week, "end_epoch": end, "used_percent": current, "resets": 0, "current": true, "partial": false])
        let avg = used.isEmpty ? 0 : Int((used.reduce(0, +) / Double(used.count)).rounded())
        return ["since_epoch": end - Double(used.count + 1) * week + 2 * 86400, "weeks": out,
                "summary": ["weeks": used.count, "average_percent": avg, "maxed": used.filter { $0 >= 100 }.count,
                            "under_half": used.filter { $0 < 50 }.count]]
    }

    /// 在用（Claude App 开着、终端里两个会话），Ultra：5 小时 42%，本周 63%（Fable 另外计），记了 11 周；折合金额用了两台设备，
    /// 有一个新模型暂按同系列的价格估算；Team 给的，启动时测过出口（正常）；Claude Code 记下的套餐还是升级前的 Max
    private static func work(_ now: Double) -> [String: Any] {
        let weekly = now + 3 * 86400 + 4 * 3600
        return ["id": id(1), "aid": aid(1), "tool": "claude", "name": "工作", "kind": "oauth", "login": "logged_in", "plan": "Ultra",
                "tier": "premium", "busy": true, "app": true, "cli": 2, "since": (now - 2 * 3600 - 640).rounded(), "usd": 1286, "color": "#8E4EC6", "badge": "工",
                // 「工作」那个远程会话（Demo 的会话列表里编号全是 1 的）这次花了多少
                "ss": [String(repeating: "1", count: 32): 905],
                "team": "示例 Team",
                // 两个 Team 都给了它别名（恢复默认别名时先选用哪个）
                "team_aliases": [["id": team(1), "name": "示例 Team", "alias": "示例 Team-1"], ["id": team(2), "name": "书房组", "alias": "书房-1"]],
                // 时区跟出口开着（能远程管理的电脑上的官方账号才有）
                "tz": true,
                // 浏览器：41 天前在这台电脑上建的，用的是 Team 定的配置（自己原来的还留着），两份备份（昨天手动备份的、9 天前恢复以前自动备份的）
                "browser": browser(id: "9f2c41d07ab35e68", made: browserSince - 41 * 86400, dev: "studio-mac",
                                   backups: [(browserSince - 26 * 3600, 1_014_784, nil), (browserSince - 9 * 86400 - 5400, 986_112, "restore")],
                                   // 这台电脑管得了示例 Team：指定机型和系统改的是 Team 定的那一份；内核跟着自动更新
                                   // 和云端自动同步：两小时前用完存了一份
                                   extra: ["hw": "MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.4", "cfg": "synced", "rev": 2, "own": true,
                                           "pick": ["m": "apple-m4-air13-8g", "os": "15.8.4", "team": true], "ker": ["v": "159.0.8154.108-cca.3", "auto": true],
                                           "cloud": (browserSince - 2 * 3600).rounded(), "sync": ["on": true]]),
                // 昨天在这台电脑上自动检测过模型：Fable 正常，Opus 疑似降智（回复像 Sonnet）；能请电脑再检测
                "fp_can": true,
                "fp": fp([("fable", "Fable", "ok", "Fable", 0.98, "Claude Fable 5.2"), ("opus", "Opus", "downgraded", "Sonnet", 0.86, "Claude Sonnet 5.5")],
                         at: now - 26 * 3600, by: "工作室的 Mac mini", auto: true, shares: ["opus": 0.12]),
                // 5 分钟前触发了今天的第 2 次 SafeGuard：建议停 30 分钟（关了提醒的不建议：DemoTweaks.apply）
                "sg": ["d": 2, "w": 3, "m": 5, "t": 12, "next": 60, "last": (now - 5 * 60).rounded(), "until": (now + 25 * 60).rounded(), "mins": 30,
                       "k": [["cyber", "网络安全", 9], ["", "没写类别", 3]]],
                "net": ["result": "ok", "trust": 97, "trust_label": "极度纯净", "dns": "ok", "webrtc": "ok", "at": (now - 25 * 60).rounded(), "source": "launch"],
                "cost": cost(160, weeks: 11, weekEnd: weekly, now: now, seed: 0.3, hit: [0.9741, 0.9752],
                             models: [("claude-opus-5-5", 0.66, nil), ("claude-sonnet-5-5", 0.30, nil), ("claude-haiku-5-6", 0.04, "claude-haiku-5-5")],
                             devices: [("studio-mac", studio, true, 0.82, false, now - 240), ("lab-studio", lab, false, 0.18, false, now - 1800)]),
                "usage": usage(now, ["five_hour": window(42, in: 2 * 3600 + 13 * 60, now), "seven_day": window(63, in: weekly - now, now),
                                     "model_scoped": [window(18, in: weekly - now, now).merging(["name": "Fable", "allowance_percent_of_weekly": 50,
                                                                                                 "used_percent_of_weekly": 9]) { $1 }],
                                     "outdated_login_plan": "Max"]),
                "weeks": weeks([58, 74, 112, 81, 66, 47, 95, 70, 39, 88, 77], current: 63, end: weekly.rounded(), partial: [8], resets: [2: 1])]
    }

    /// Codex，5 小时的额度用完了；还能重置额度 2 次；Team 给的
    private static func personal(_ now: Double) -> [String: Any] {
        let weekly = now + 4 * 86400 + 7 * 3600
        return ["id": id(2), "aid": aid(2), "tool": "codex", "name": "个人", "kind": "oauth", "login": "logged_in", "plan": "Plus",
                "tier": "standard", "busy": false, "color": "#30A46C", "badge": "个", "team": "示例 Team",
                // 时区跟出口关着，和出口对不上（打开它就对得上了：DemoTweaks.apply）
                "tz": false, "tz_diff": ["t": "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上，打开浏览器和 App 前会先问"],
                // 浏览器：在 MacBook Air 上建的，5 天前导出、导入到这台电脑上（导入以前自动备份了一份），前天又手动备份了一份；Team 后来定了一份
                // 别的配置，还用着自己的（能改用 Team 的；指定机型和系统只改这台电脑的）；内核停在旧的一版，不跟着自动更新；自动同步关着
                "browser": browser(id: "3b7e90c2d14f6a85", made: browserSince - 30 * 86400, dev: "macbook-air",
                                   from: ("macbook-air", browserSince - 5 * 86400 - 1800, browserSince - 5 * 86400),
                                   backups: [(browserSince - 2 * 86400, 1_286_144, nil), (browserSince - 5 * 86400 - 60, 402_653, "import")],
                                   extra: ["hw": ownHardware, "real": true, "cfg": "differs", "rev": 1, "hwt": "MacBook Air (13-inch, 2025) · Apple M4 · macOS 15.8.3",
                                           "pick": ["m": HostMacs.hostID, "os": hostOS], "sync": ["on": false],
                                           "ker": ["v": "159.0.8154.108-cca.2", "auto": false, "new": "159.0.8154.108-cca.3"]]),
                // 40 分钟前在别的设备上（同一个 Team 里登录了这个账号的 MacBook Air）检测过模型：都正常；2 小时内不能再检测
                "fp_can": true,
                "fp": fp([("astra", "Astra", "ok", "Astra", 0.95, "GPT-6.2 Astra"), ("sol", "Sol", "ok", "Sol", 0.91, "GPT-6.1 Sol")], at: now - 40 * 60,
                         by: "MacBook Air", next: now - 40 * 60 + 7200),
                "team_aliases": [["id": team(1), "name": "示例 Team", "alias": "示例 Team-1"]],
                "net": ["result": "ok", "trust": 88, "trust_label": "纯净", "dns": "ok", "webrtc": "ok", "at": (now - 3 * 3600 - 600).rounded(), "source": "check"],
                "cost": cost(22, weeks: 6, weekEnd: weekly, now: now, seed: 1.1, hit: [0.9093, 0.9107],
                             models: [("gpt-6.2-astra", 0.74, nil), ("gpt-6.1-sol", 0.26, nil)], devices: [("studio-mac", studio, true, 1, false, now - 240)],
                             unpriced: ("codex-auto-review", [9, 14, 11], [2, 0, 3, 1])),
                "usage": usage(now, ["five_hour": window(100, in: 65 * 60, now), "seven_day": window(71, in: weekly - now, now),
                                     "reset_credits": ["availableCount": 2, "next_expires_epoch": (now + 9 * 86400).rounded()]]),
                "weeks": weeks([45, 62, 80, 57, 91], current: 71, end: weekly.rounded())]
    }

    /// 空闲，本周快重置了、还剩不少：建议先用；这台电脑自己的（不是 Team 给的：书房组以前给过它，现在不给了，还没定删除还是保留），
    /// 还没检测过出口
    private static func spare(_ now: Double) -> [String: Any] {
        let weekly = now + 20 * 3600
        return ["id": id(3), "aid": aid(3), "tool": "claude", "name": "备用", "kind": "oauth", "login": "logged_in", "plan": "Pro",
                "tier": "standard", "busy": false, "color": "#0A84FF", "badge": "备", "net": [String: Any](),
                // 书房组不再给了（能远程管理的电脑上才有：账号页问删除还是保留；这台电脑上的 cca 能删除）
                "dropped": ["id": team(2), "name": "书房组", "del": true],
                // 时区跟出口关着；还没检测过模型（能请电脑检测）
                "tz": false,
                // 没启用独立浏览器：用电脑上的 Google Chrome；还没打开过（没有资料、没有备份：「备份」灰着）
                "browser": browser(id: nil, made: nil, dev: nil, backups: [], extra: ["chrome": true, "hw": "Google Chrome"]),
                "fp_can": true,
                // 触发过 3 次 SafeGuard，最近一次是 12 天前：早就退到头了，不建议停
                "sg": ["d": 0, "w": 0, "m": 1, "t": 3, "next": 15, "last": (now - 12 * 86400).rounded(), "k": [["bio", "生物", 3]]],
                "cost": cost(7.5, weeks: 3, weekEnd: weekly, now: now, seed: 2.0, hit: [0.968, 0.9702],
                             models: [("claude-sonnet-5-5", 0.81, nil), ("claude-opus-5-5", 0.19, nil)], devices: [("studio-mac", studio, true, 1, false, now - 240)]),
                "usage": usage(now, ["five_hour": window(8, in: 4 * 3600 + 20 * 60, now), "seven_day": window(41, in: weekly - now, now),
                                     "use_first": ["left_percent": 59, "from_epoch": now - 3600, "until_epoch": weekly.rounded()]]),
                "weeks": weeks([33, 52], current: 41, end: weekly.rounded())]
    }

    /// 登录失效了（用的是以前查到的）；Team 给的，出口是两天前测的（过时了）
    private static func second(_ now: Double) -> [String: Any] {
        let weekly = now + 2 * 86400
        return ["id": id(4), "aid": aid(4), "tool": "claude", "name": "账号 2", "kind": "oauth", "login": "logged_in", "plan": "Max",
                "tier": "advanced", "busy": false, "color": "#E5484D", "badge": "2", "team": "示例 Team",
                "net": ["result": "ok", "trust": 90, "trust_label": "纯净", "dns": "ok", "webrtc": "ok", "stale": true, "at": (now - 2 * 86400).rounded()],
                // 工作室的 Mac mini（Team 的管理员）检测过模型，经 Team 同步过来：Fable 只有两道题答出来（仅供参考），Opus 额度用完了；
                // MacBook Air 是 Team 的成员：Team 给的账号只在管理员设备上检测（fp_why）
                "fp": fp([("fable", "Fable", "ok", "Fable", 0.72, "Claude Fable 5.1"), ("opus", "Opus", "limit", nil, nil, nil)], at: now - 5 * 86400, tentative: ["fable"],
                         by: "工作室的 Mac mini"),
                "fp_why": "admin",
                "cost": cost(48, weeks: 4, weekEnd: weekly, now: now, seed: 2.7, hit: [0.9712, 0.9718],
                             models: [("claude-opus-5-5", 0.58, nil), ("claude-sonnet-5-5", 0.42, nil)],
                             devices: [("macbook-air", air, true, 0.64, false, now - 600),
                                       ("office-imac", office, false, 0.36, true, now - 3 * 86400 - 5 * 3600)]),
                "usage": ["source": "cache", "fetched_epoch": now - 5 * 3600, "stale": true, "error_code": "auth",
                          "five_hour": window(12, in: -3600, now), "seven_day": window(35, in: weekly - now, now)],
                "weeks": weeks([60, 44, 71], current: 35, end: weekly.rounded())]
    }

    /// 演示里的几台设备的编号（cca 给的设备 id 的摘要：16 个十六进制字符；截图时 `-scope d:编号` 看其中一台）。工作室的 Mac mini 是
    /// studio-mac，MacBook Air 是 macbook-air；lab-studio、office-imac 是同一个 Team 里没和这台手机配对的设备
    static let studio = "5e1f0a2b3c4d6e7f", lab = "6f2a1b3c4d5e7f80", air = "7a3b2c4d5e6f8091", office = "8b4c3d5e6f7a91a2"

    /// 一台设备：名字、编号、是不是放上来的那台电脑、占多少、很久没同步上来、上次同步上来的时间
    typealias DemoDevice = (name: String, key: String, me: Bool, share: Double, stale: Bool, synced: Double?)

    /// 折合金额（美元换成美分，和 cca 放上来的一样；docs/dev/remote.md「手机上的账号」）：按周 13 项（最后一项是这一周，到 weekEnd 为止）、
    /// 按天 30 项（最后一项是今天）。base 是工作日平均每天多少美元（周末少一些），有记录的是最近 n 周（头一周只记了后几天：颜色浅的那一项）；
    /// 合计、平均照 cca 的算法（平均算过完的、开始有记录以后的那几项）。请求数差不多 4 美分一次，读缓存的 token 照 hit（每一项、每个模型的
    /// 四样 token 也照它）。models 是各占多少
    /// （模型、占多少、暂按哪个模型的价格）；unpriced 是没有公开价格的模型（只计请求数：按周、按天最后几项各几次）；devices 是用过它的设备
    /// （3.8.0 起总是带着：只有一台时没有它自己的那一份，两台以上时每台带它的金额、平均、缓存命中率、按模型的，各项围着给的比例上下摆一点）
    private static func cost(_ base: Double, weeks n: Int, weekEnd: Double, now: Double, seed: Double, hit: [Double],
                             models: [(String?, Double, String?)] = [], devices: [DemoDevice] = [],
                             unpriced: (name: String, weeks: [Int], days: [Int])? = nil) -> [String: Any] {
        let week = 7 * 86400.0
        let cal = Calendar.current
        let today = cal.startOfDay(for: Date(timeIntervalSince1970: now))
        let dayEnd = (cal.date(byAdding: .day, value: 1, to: today) ?? today.addingTimeInterval(86400)).timeIntervalSince1970
        let since = weekEnd - Double(n) * week + 2 * 86400
        func cents(_ usd: Double) -> Int { Int((usd * 100).rounded()) }
        let weekStarts = (0..<13).map { weekEnd - Double(13 - $0) * week }
        let weeks: [Int] = weekStarts.enumerated().map { i, start in
            guard start + week > since else { return 0 }
            var usd = base * 5.9 * (1 + 0.18 * sin(Double(i) * 1.9 + seed))
            if start < since { usd *= (start + week - since) / week }
            if i == 12 { usd *= min(max((now - start) / week, 0.05), 1) }
            return cents(usd)
        }
        let dayList = (0..<30).map { cal.date(byAdding: .day, value: $0 - 29, to: today) ?? today }
        let dayStarts = dayList.map(\.timeIntervalSince1970)
        let days: [Int] = dayList.enumerated().map { i, day in
            let start = day.timeIntervalSince1970
            guard start + 86400 > since else { return 0 }
            let wd = cal.component(.weekday, from: day)
            var usd = base * (1 + 0.25 * sin(Double(i) * 1.3 + seed)) * (wd == 1 || wd == 7 ? 0.45 : 1)
            if start < since { usd *= max(start + 86400 - since, 0) / 86400 }
            if i == 29 { usd *= min(max((now - start) / 86400, 0.15), 1) }
            return cents(usd)
        }
        func average(_ v: [Int], _ starts: [Double]) -> (Any, Int) {
            let done = v.indices.dropLast().filter { starts[$0] >= since }
            guard !done.isEmpty else { return (NSNull(), 0) }
            return (Int((Double(done.map { v[$0] }.reduce(0, +)) / Double(done.count)).rounded()), done.count)
        }
        /// 每一项的请求数；没有公开价格的那几次接在最后几项上
        func requests(_ v: [Int], _ tail: [Int]) -> [Int] {
            v.enumerated().map { i, c in
                let j = i - (v.count - tail.count)
                return Int((Double(c) / 4).rounded()) + (j >= 0 ? tail[j] : 0)
            }
        }
        func onlyTail(_ count: Int, _ tail: [Int]) -> [Int] { requests(Array(repeating: 0, count: count), tail) }
        /// 读缓存的、输入的 token（一美分差不多 2,000 个输入的 token）
        func tokens(_ c: Int, _ h: Double) -> [Int] { [Int((Double(c * 2000) * h).rounded()), c * 2000] }
        /// 一项的四样 token（输入、输出、缓存读、缓存写）：读缓存的和上面一样，没走缓存的那一部分大多是缓存写，输出差不多是输入的百分之一
        func four(_ c: Int, _ h: Double) -> [Int] {
            let all = Double(c * 2000), read = (all * h).rounded(), rest = all - read
            return [Int((rest * 0.2).rounded()), Int((all * 0.012).rounded()), Int(read), Int((rest * 0.8).rounded())]
        }
        let (wAvg, wN) = average(weeks, weekStarts), (dAvg, dN) = average(days, dayStarts)
        let wSum = weeks.reduce(0, +), dSum = days.reduce(0, +)
        let c = Calendar.current.dateComponents([.year, .month, .day], from: today)
        let uw = unpriced?.weeks ?? [], ud = unpriced?.days ?? []
        var out: [String: Any] = [
            "since": since.rounded(), "weeks": weeks, "week_end": weekEnd.rounded(), "week_hours": Array(repeating: 168, count: 13),
            "days": days, "day_end": dayEnd.rounded(), "sum": [wSum, dSum], "average": [wAvg, dAvg], "average_n": [wN, dN], "cache_hit": hit,
            "day_date": String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0),
            "req": [requests(weeks, uw), requests(days, ud)], "hit_tokens": [tokens(wSum, hit[0]), tokens(dSum, hit[1])],
            "tk": [weeks.map { four($0, hit[0]) }, days.map { four($0, hit[1]) }],
        ]
        /// 一个模型一行（占这个账号的 share、这台设备占 part）：金额、请求数、缓存命中率（围着账号的上下摆一点）、token（整个账号的、设备的都带：
        /// 电脑上的 cca 3.9.1 及以前只给整个账号的）
        func modelRow(_ i: Int, _ m: (String?, Double, String?), part: (Double, Double) = (1, 1)) -> [Any] {
            let (name, share, priced) = m
            let wc = Int((Double(wSum) * share * part.0).rounded()), dc = Int((Double(dSum) * share * part.1).rounded())
            let h = [min(hit[0] + (i % 2 == 0 ? 0.004 : -0.011), 1), min(hit[1] + (i % 2 == 0 ? 0.003 : -0.009), 1)]
            var row: [Any] = [name ?? NSNull(), wc, dc, priced ?? NSNull(), [Int((Double(wc) / 4).rounded()), Int((Double(dc) / 4).rounded())],
                              [0, 0], h]
            row.append(contentsOf: [[tokens(wc, h[0]), tokens(dc, h[1])], [four(wc, h[0]), four(dc, h[1])]] as [Any])
            return row
        }
        if !models.isEmpty || unpriced != nil {
            var rows = models.enumerated().map { modelRow($0, $1) }
            if let u = unpriced {
                let w = u.weeks.reduce(0, +), d = u.days.reduce(0, +)
                rows.append([u.name, 0, 0, NSNull(), [w, d], [w, d], [NSNull(), NSNull()]])
                out["unpriced"] = [onlyTail(13, uw), onlyTail(30, ud)]
                out["unpriced_models"] = [u.name]
                out["unpriced_n"] = w
            }
            out["models"] = rows
        }
        if !devices.isEmpty {
            // 各台设备在每一项里各占多少：围着给的比例上下摆一点（各台的图不一样），加起来是这一项的
            func split(_ v: [Int], _ k: Double) -> [[Int]] {
                v.enumerated().map { i, total in
                    let w = devices.enumerated().map { j, d in d.share * (1 + 0.35 * sin(Double(i) * k + seed + Double(j) * 2.1)) }
                    let sum = w.reduce(0, +)
                    return w.map { sum > 0 ? Int((Double(total) * $0 / sum).rounded()) : 0 }
                }
            }
            let ws = split(weeks, 1.7), ds = split(days, 0.9)
            out["devices"] = devices.enumerated().map { j, d -> [Any] in
                let w = ws.map { $0[j] }, dd = ds.map { $0[j] }
                let (sw, sd) = (w.reduce(0, +), dd.reduce(0, +))
                var more: [String: Any] = ["k": d.key]
                if devices.count >= 2 {
                    let (wa, wn) = average(w, weekStarts), (da, dn) = average(dd, dayStarts)
                    let part = (wSum > 0 ? Double(sw) / Double(wSum) : 0, dSum > 0 ? Double(sd) / Double(dSum) : 0)
                    more.merge(["weeks": w, "days": dd, "sum": [sw, sd], "average": [wa, da], "average_n": [wn, dn],
                                "cache_hit": [hit[0] - 0.006 * Double(j), hit[1] - 0.006 * Double(j)],
                                "models": models.enumerated().map { modelRow($0, $1, part: part) }]) { $1 }
                }
                return [d.name, d.me ? 1 : 0, sw, sd, d.stale ? 1 : 0, d.synced.map { $0.rounded() } ?? NSNull(), more]
            }
        }
        return out
    }

    /// 那台电脑上的会话（宿主的 sessions_doc：[工具, 账号编号, 目录, 开始, 最后, 美分, 请求数, token, 记号, 补上的美分, 没算钱的请求数,
    /// 模型, 内容简介, 评审]，最后使用的在前；「会话与评审」页按工具分组、两台电脑的放在一起）：工作室的 Mac mini 上六个（有一个按同系列估算的新模型、
    /// 一个认不出是哪个账号的也没有标题，最早的那个金额最多：按金额排在最前面；三个评审过，Codex 的一个是评审自己的对话），MacBook Air 上三个
    /// （Antigravity 的一个，一个补上了一部分、一个都没有公开价格）
    private static func sessions(_ pid: String, now: Double, kept: Bool) -> [[Any]] {
        func row(_ tool: String, _ account: Int?, _ dir: String?, _ first: Double, _ last: Double, _ cents: Int, _ requests: Int,
                 _ tokens: [Int], mark: Int = 0, gap: Int = 0, unpriced: Int = 0, models: [[Any]], topic: String? = nil, review: Any? = nil,
                 again: Int? = nil) -> [Any] {
            [tool, account.map { id($0) as Any } ?? NSNull(), dir ?? NSNull(), (now - first).rounded(), (now - last).rounded(), cents, requests,
             tokens, mark, gap, unpriced, models, topic ?? NSNull(), review ?? NSNull(),
             again.map { resumed($0, account, kept: kept) as Any } ?? NSNull()]
        }
        func model(_ name: String, _ cents: Int, _ requests: Int, unpriced: Int = 0, pricedAs: String? = nil) -> [Any] {
            [name, cents, requests, unpriced, pricedAs ?? NSNull()]
        }
        if pid.hasPrefix("a1") {
            return [
                row("claude", 1, "~/srv/api", 2 * 3600 + 640, 90, 1243, 186, [41230, 98211, 8_233_190, 412_003],
                    models: [model("claude-opus-5-5", 1190, 160), model("claude-haiku-4-5", 53, 26)],
                    topic: "给订单接口加幂等键", review: [6, 2, "o"] as [Any], again: 1),
                row("codex", 2, "~/srv/api", 2 * 3600 + 600, 95, 412, 58, [96000, 21000, 1_140_000, 0], models: [model("gpt-6.3-astra", 412, 58)],
                    review: "给订单接口加幂等键"),
                row("codex", 2, "~/notes", 25 * 60, 300, 186, 40, [30000, 12000, 50000, 0], models: [model("gpt-6-astra", 186, 40)],
                    topic: "整理上周的会议记录", again: 2),
                row("claude", 3, "~/Projects/docs", 50 * 60, 1200, 320, 54, [120_000, 45000, 2_400_000, 160_000], mark: 1,
                    models: [model("claude-sonnet-5-6", 300, 50, pricedAs: "claude-sonnet-5-5"), model("claude-haiku-4-5", 20, 4)],
                    topic: "把安装说明改成三步，配上截图", review: [5, 1, "s"] as [Any], again: 3),
                row("claude", nil, nil, 9 * 86400, 9 * 86400 - 300, 2, 3, [3000, 300, 0, 0], models: [model("claude-haiku-4-5", 2, 3)], again: 4),
                row("claude", 1, "~/srv/migrate", 10 * 86400 + 5400, 10 * 86400, 4820, 412, [120_400, 301_822, 30_210_988, 1_288_410],
                    models: [model("claude-opus-5-5", 4710, 380), model("claude-haiku-4-5", 110, 32)],
                    topic: "把用户表拆成两张，迁移数据", review: [14, 5, "x"] as [Any], again: 5),
            ]
        }
        return [
            row("agy", 5, nil, 6 * 3600, 5 * 3600, 640, 18, [210_000, 9000, 1_300_000, 0],
                models: [model("gemini-3-pro", 590, 14), model("gemini-3-flash", 50, 4)], topic: "画登录流程的示意图"),
            row("claude", 4, "~/Projects/site", 86400 + 3600, 86400 - 1800, 905, 120, [88000, 61000, 5_100_000, 230_000], gap: 120,
                models: [model("claude-opus-5-5", 905, 120)], topic: "首页改版：导航和页脚"),
            row("codex", 6, "~/scratch", 3 * 86400, 3 * 86400 - 2400, 0, 2, [2000, 400, 0, 0], mark: 2, unpriced: 2,
                models: [model("gpt-new-9", 0, 2, unpriced: 2)], topic: "试试新模型"),
        ]
    }

    /// 续接那一项（宿主的 Again::row）：[会话的编号, 用哪个账号]。认不出是哪个账号的只有前一样；「备用」是 Team 不再分配的，选了保留（kept）才接着用它
    private static func resumed(_ n: Int, _ account: Int?, kept: Bool) -> [String] {
        guard let account, account != 3 || kept else { return [past(n)] }
        return [past(n), id(account)]
    }

    /// 工作室的 Mac mini 上评审过的会话（宿主的 reviews_doc：[账号编号, 名字, 内容简介, 目录, 最后评审的时间, [[工具, 账号编号, 名字, 模型,
    /// 思考强度, 快速模式, 评了几次, 几次有问题, [[时间, 结果, 确凿几条, 待核实几条]…]]…], 会话的工具（Claude Code 的不写）, 续接]）：最前面是那个 Codex 的会话
    /// （DemoReview：请的是 Claude 的「工作」，上一轮的 2 条正等着定交不交；刚开始评，会话用量里还没统计到它），后面三个是 Claude Code 的、和上面评审过的
    /// 三个会话对得上；中间那个先请的是已经不在列表里的 Antigravity 账号，后来换成了「个人」
    private static func reviews(_ now: Double, kept: Bool) -> [[Any]] {
        func round(_ ago: Double, _ r: String, _ confirmed: Int = 0, _ suspects: Int = 0) -> [Any] { [(now - ago).rounded(), r, confirmed, suspects] }
        func codex(_ count: Int, _ found: Int, _ rounds: [[Any]]) -> [Any] {
            ["codex", id(2), NSNull(), "gpt-6.3-astra", "xhigh", 1, count, found, rounds]
        }
        func again(_ n: Int, _ account: Int) -> [Any] { resumed(n, account, kept: kept) }
        return [
            [id(2), NSNull(), "账单导出改成按月分文件", "~/srv/billing", (now - 60).rounded(),
             [["claude", id(1), NSNull(), "opus", "high", 0, 3, 2, [round(2400, "o"), round(1300, "f", 1), round(60, "f", 2)]]], "codex", again(9, 2)],
            [id(1), NSNull(), "给订单接口加幂等键", "~/srv/api", (now - 95).rounded(),
             [codex(6, 2, [round(7800, "o"), round(6100, "f", 2, 1), round(4300, "f", 1), round(2700, "s", 0, 1), round(1300, "o"), round(95, "o")])],
             NSNull(), again(1, 1)],
            [id(3), NSNull(), "把安装说明改成三步，配上截图", "~/Projects/docs", (now - 1240).rounded(),
             [["agy", NSNull(), "旧的 Gemini", "gemini-4-carbon", "high", 0, 2, 1, [round(2900, "o"), round(2500, "f", 1)]],
              codex(3, 0, [round(2100, "o"), round(1700, "o"), round(1240, "s", 0, 2)])], NSNull(), again(3, 3)],
            [id(1), NSNull(), "把用户表拆成两张，迁移数据", "~/srv/migrate", (now - 10 * 86400 - 120).rounded(),
             [codex(14, 5, (0..<8).map { i in
                 round(10 * 86400 + 120 + Double(7 - i) * 640, ["o", "f", "o", "o", "f", "s", "o", "x"][i], [0, 1, 0, 0, 3, 0, 0, 0][i], i == 5 ? 1 : 0)
             })], NSNull(), again(5, 1)],
        ]
    }

    /// 同上，按金额挑的（宿主的 sessions_by_usd：近 14 天的会话里每种工具金额最多的 20 个）：演示的都不到 20 个，是同样那几个，金额多的在前
    /// （一样多的最后使用的在前）
    private static func sessionsByUSD(_ pid: String, now: Double, kept: Bool) -> [[Any]] {
        sessions(pid, now: now, kept: kept).sorted { a, b in
            let (x, y) = (a[5] as? Int ?? 0, b[5] as? Int ?? 0)
            return x != y ? x > y : (a[4] as? Double ?? 0) > (b[4] as? Double ?? 0)
        }
    }

    /// 那台电脑自己认不出是哪个账号的用量（cca 的 cost_meta 给的 orphan：按日历的周切，没有请求数、每一项的 token；3.9.8 起带着读缓存的、
    /// 输入的 token 和按模型的）
    private static func orphan(_ now: Double, name: String) -> [String: Any] {
        var o = cost(1.4, weeks: 7, weekEnd: calendarWeekEnd(now), now: now, seed: 5.3, hit: [0.71, 0.69],
                     models: [("claude-sonnet-5-5", 0.8, nil), (nil, 0.2, nil)])
        o["req"] = nil
        o["tk"] = nil
        o["name"] = name
        return o
    }

    /// 那台电脑上不在账号表里的账号的用量（cca 的 removed_doc：一个账号一项、带账号摘要；按日历的周切，没有按设备的）：工作室的
    /// Mac mini 上一个删掉了的 Claude 账号（别的电脑上没有列着它，算进合计），以前经 Team 同步过：还有 office-imac 上的那一份（others）
    private static func removed(_ now: Double) -> [[String: Any]] {
        [["tool": "claude", "n": 1, "aid": aid(9),
          "cost": cost(0.9, weeks: 9, weekEnd: calendarWeekEnd(now), now: now, seed: 2.2, hit: [0.93, 0.91], models: [("claude-opus-5-5", 1, nil)]),
          "others": [["k": office, "name": "office-imac", "stale": true,
                      "cost": cost(0.4, weeks: 6, weekEnd: calendarWeekEnd(now), now: now, seed: 4.1, hit: [0.9, 0.88],
                                   models: [("claude-opus-5-5", 1, nil)])]]]]
    }

    /// 按日历切的周（周一 0 点开始）这一周的结束：Antigravity 没有本周的额度，折合金额按日历的周算
    private static func calendarWeekEnd(_ now: Double) -> Double {
        var cal = Calendar.current
        cal.firstWeekday = 2
        let d = Date(timeIntervalSince1970: now)
        return (cal.dateInterval(of: .weekOfYear, for: d)?.end ?? d.addingTimeInterval(7 * 86400)).timeIntervalSince1970
    }

    /// 第三方 API 账号：没有套餐、订阅的用量（头像是钥匙），卡片上写它的模型；接口连得上。折合金额（4.0.12 以后的 cca 才算）：经这个接口用的
    /// Claude 模型照官方 API 的价格折算，按日历的周算；4.0.25 起经电脑的第一个 Team 同步（名字一样的算一个账号），演示里只有这台电脑用过
    private static func api(_ now: Double) -> [String: Any] {
        ["id": id(7), "tool": "claude", "name": "API", "kind": "api", "login": "api", "plan": "", "tier": "", "busy": false,
         "model": "claude-sonnet-5-5", "net": ["result": "api_ok", "at": (now - 2 * 3600).rounded(), "source": "launch"],
         "cost": cost(2.2, weeks: 2, weekEnd: calendarWeekEnd(now), now: now, seed: 4.6, hit: [0.912, 0.918],
                      models: [("claude-sonnet-5-5", 1, nil)], devices: [("studio-mac", studio, true, 1, false, now - 240)])]
    }

    /// ChatGPT 的 Go 套餐（entry），这台电脑自己的；出口有问题（在不支持的地区，WebRTC 也可能泄露）
    private static func go(_ now: Double) -> [String: Any] {
        let weekly = now + 6 * 86400 + 2 * 3600
        return ["id": id(6), "aid": aid(6), "tool": "codex", "name": "副号", "kind": "oauth", "login": "logged_in", "plan": "Go",
                "tier": "entry", "busy": false, "color": "#12A594", "badge": "副",
                "net": ["result": "restricted", "region": "中国大陆", "trust": 12, "trust_label": "受限", "dns": "ok", "webrtc": "leak",
                        "at": (now - 40 * 60).rounded(), "source": "launch"],
                "cost": cost(2.4, weeks: 3, weekEnd: weekly, now: now, seed: 3.5, hit: [0.9001, 0.9023], models: [("gpt-6.1-sol", 1, nil)],
                             devices: [("macbook-air", air, true, 1, false, now - 600)]),
                "usage": usage(now, ["five_hour": window(23, in: 3 * 3600 + 40 * 60, now), "seven_day": window(18, in: weekly - now, now)]),
                "weeks": weeks([26, 41], current: 18, end: weekly.rounded())]
    }

    /// Antigravity：两组额度，是同一个 Team 里别的设备（lab-studio）查到、同步过来的；Team 给的，出口的纯净度偏低；路由器给它选错了节点
    /// （电脑上的界面 App 查到的）
    private static func gemini(_ now: Double) -> [String: Any] {
        func bucket(_ used: Double, _ seconds: Double, _ slot: String) -> [String: Any] {
            window(used, in: seconds, now).merging(["slot": slot]) { $1 }
        }
        return ["id": id(5), "tool": "agy", "name": "Gemini", "kind": "oauth", "login": "logged_in", "plan": "Pro",
                "tier": "standard", "busy": false, "color": "#F76B15", "badge": "G", "team": "示例 Team", "port": "drift",
                // 还没检测过模型；MacBook Air 是 Team 的成员：Team 给的账号只在管理员设备上检测
                "fp_why": "admin",
                // 实际模型：近 30 天有两种与选的模型不一致
                "act": actualDoc(now, own: true),
                "net": ["result": "low_purity", "trust": 45, "trust_label": "一般", "dns": "ok", "webrtc": "ok", "at": (now - 5 * 3600).rounded(), "source": "check"],
                "cost": cost(9, weeks: 6, weekEnd: calendarWeekEnd(now), now: now, seed: 4.2, hit: [0.95, 0.9521],
                             models: [("gemini-3-pro", 0.78, nil), ("gemini-3-flash", 0.22, nil)], devices: [("macbook-air", air, true, 1, false, now - 600)]),
                "usage": usage(now, ["source": "cache", "by": "lab-studio", "quota_groups": [
                    ["name": "Gemini models", "buckets": [bucket(35, 3 * 3600, "five_hour"), bucket(52, 5 * 86400, "seven_day")]],
                    ["name": "Claude and GPT models", "buckets": [bucket(86, 90 * 60, "five_hour"), bucket(64, 5 * 86400, "seven_day")]],
                ]]),
                // 每组额度各记一份每周用量（本周的和上面的本周额度一样）
                "weeks_groups": [
                    weeks([44, 58, 71, 63], current: 52, end: (now + 5 * 86400).rounded())
                        .merging(["id": "gemini-weekly", "name": "Gemini models"]) { $1 },
                    weeks([20, 35, 90, 61], current: 64, end: (now + 5 * 86400).rounded(), partial: [0])
                        .merging(["id": "3p-weekly", "name": "Claude and GPT models"]) { $1 },
                ]]
    }
}

/// 演示里一个中转的优选 IP（DemoTweaks.relayIPs）：几个、什么时候定的、是不是测速挑的
struct DemoRelayIPs {
    let count: Int
    let at: Double?
    let tested: Bool
}

/// 演示里请电脑新备份的一份浏览器资料（DemoTweaks.browserBackups）：什么时候、多大（字节）、为什么备份的（nil 是手动的）
struct DemoBrowserBackup {
    let at: Double
    let size: Int64
    let auto: String?
}

/// 演示里远程管理改过的：别名（账号的编号 → 新名字；去掉别名的回到原来的名字）、排序（电脑|工具 → 编号的先后）、重置过额度的
/// （编号 → 什么时候：用量清零、次数减一）、「远程会话」的开关、普通屏幕、局域网直连、状态栏里的本次金额的开关（电脑 → 开没开）、自动审查的等效模型（电脑 → 模型名）、
/// 时区跟出口（账号的编号 → 开没开）、请电脑检测模型的时候、请电脑备份的浏览器资料、换过的浏览器配置、指定过的机型和系统、开关过的自动更新内核和自动同步
struct DemoTweaks {
    var names: [String: String] = [:]
    var order: [String: [String]] = [:]
    var resets: [String: Double] = [:]
    var remote: [String: Bool] = [:]
    var inline: [String: Bool] = [:]
    var lan: [String: Bool] = [:]
    var costLine: [String: Bool] = [:]
    var costReview: [String: String] = [:]
    /// 时区跟出口（账号的编号 → 开没开）
    var exitTz: [String: Bool] = [:]
    /// Team 不再给的账号定了的（账号的编号 → 从列表里拿掉了没有：删了、移出了的拿掉，保留的不再问）
    var dropped: [String: Bool] = [:]
    /// 请电脑检测过模型的（账号的编号 → 什么时候请的）：和真的 cca 一样一台电脑上一次只检测一个账号，前面有在检测的先排队（DemoTweaks.apply）
    var fingerprint: [String: Double] = [:]
    /// 模型检测的阈值（电脑|工具 → 百分之几；没改过的是默认的 60%）
    var fpThreshold: [String: Int] = [:]
    /// 会话限制（电脑|项 → 数；没改过的是 cca 默认的）
    var sessionLimits: [String: Int] = [:]
    /// 并行评审三种工具的会话各请哪个账号（电脑|被评审的工具 → 账号的编号；没有是没选，cca 默认的）：演示里工作室的 Mac mini 上 Claude Code 的会话
    /// 请着「个人」（ChatGPT），Codex 的会话请着「工作」（Claude），Antigravity 的会话不评审
    var reviewer: [String: String] = [String(repeating: "a1", count: 16) + "|claude": DemoAccounts.id(2),
                                      String(repeating: "a1", count: 16) + "|codex": DemoAccounts.id(1)]
    /// 评审用的模型、思考强度、快速模式（电脑|被评审的工具|评审的工具；没改过的照 reviewerUsual）
    var reviewerKnobs: [String: ReviewerKnobs] = [:]
    /// 判别器的偏好表（电脑 → 类 → 「工具:模型」；没改过的是 cca 默认的）
    var route: [String: [String: [String]]] = [:]
    /// 请电脑备份、恢复过的浏览器资料（账号的编号 → 新备份的几份：手动备份的、恢复前自动备份的）：和原来的几份合起来照时间排，留最新的 keep 份
    var browserBackups: [String: [DemoBrowserBackup]] = [:]
    /// 账号 → 浏览器改用 Team 定的配置了（true）、换回自己的了（false）
    var browserConfigs: [String: Bool] = [:]
    /// 账号 → 给它的浏览器指定的机型、系统；跟不跟着自动更新内核（改过的）
    var browserPicks: [String: (model: String, system: String)] = [:]
    var browserKernels: [String: Bool] = [:]
    /// 账号 → 和云端自动同步没有（改过的）、一键备份时存到云端的那一份是什么时候的
    var browserSyncs: [String: Bool] = [:]
    var browserClouds: [String: Double] = [:]
    /// 代理中转换成了哪个（电脑|哪一边 → 中转的代号或者 direct）、优先用示例 Team 的中转的（电脑|哪一边）、改过的优选 IP（电脑|哪一边|中转的代号 →
    /// 几个、什么时候、是不是测速挑的）、路由器上有没写进去的（电脑）
    var relayUse: [String: String] = [:]
    var relayPrefer: Set<String> = []
    var relayIPs: [String: DemoRelayIPs] = [:]
    var relayWait: Set<String> = []
    /// 检测哪种工具的账号（电脑|工具，改过的）：默认只有 Claude
    var riskWatch: [String: Bool] = [:]
    var riskIntercept: [String: Bool] = [:]
    /// 触发 SafeGuard 以后提不提醒（电脑，改过的）：默认提醒
    var riskSafeguard: [String: Bool] = [:]
    var riskKnobs: [String: Int] = [:]
    var riskBanned: Set<String> = []
    var riskUnbannedTombs: Set<String> = []
    var riskUnmuted: Set<String> = []
    /// 「Claude 墓碑」页上标过的套餐、来源、属于哪个 Team（账号的编号|plan、source、team → 标成了什么，空的是清掉了标记）
    var cemeteryMarks: [String: String] = [:]

    func riskWatched(_ pid: String, _ tool: String) -> Bool { riskWatch[pid + "|" + tool] ?? (tool == "claude") }
    /// 启动前检不检查：默认不检查，只评分
    func riskAsks(_ pid: String) -> Bool { riskIntercept[pid] ?? false }
    func safeguardWarns(_ pid: String) -> Bool { riskSafeguard[pid] ?? true }

    func riskSettingsDoc(_ pid: String) -> [String: Any] {
        [
            "claude": ["value": riskWatched(pid, "claude"), "default": true],
            "codex": ["value": riskWatched(pid, "codex"), "default": false],
            "agy": ["value": riskWatched(pid, "agy"), "default": false],
            "intercept": ["value": riskAsks(pid), "default": false],
            "safeguard": ["value": safeguardWarns(pid), "default": true],
            "cooldown": ["value": riskKnobs[pid + "|cooldown"] ?? 5, "default": 5, "max": 1440, "choices": [0, 2, 5, 10, 15, 30, 60]],
            "travel": ["value": riskKnobs[pid + "|travel"] ?? 60, "default": 60, "max": 1440, "choices": [0, 15, 30, 60, 120, 240]],
            "quarantine": ["value": riskKnobs[pid + "|quarantine"] ?? 48, "default": 48, "max": 720, "choices": [0, 12, 24, 48, 72, 168]],
        ]
    }

    func hostRiskDoc(_ pid: String, accounts: [[String: Any]], now: Double) -> [String: Any] {
        let a1 = DemoAccounts.id(1), a3 = DemoAccounts.id(3)
        let n1 = (accounts.first { $0["id"] as? String == a1 }?["name"] as? String) ?? "工作"
        let n3 = (accounts.first { $0["id"] as? String == a3 }?["name"] as? String) ?? "备用"
        let muted: [[String: Any]] = riskUnmuted.contains(pid) ? [] : [
            ["repo": "9f8e7d6c5b4a3210", "label": "docs", "at": (now - 7200).rounded()]
        ]
        var tombs: [[String: Any]] = []
        if !riskUnbannedTombs.contains("c0ffee1234567890") {
            tombs.append(["id": "c0ffee1234567890", "hint": "旧测试号", "by": "studio-mac", "exits": 1, "repos": 1,
                          "banned": (now - 5 * 86400).rounded(), "expires": (now + 25 * 86400).rounded()])
        }
        let edges: [[String: Any]] = riskWatched(pid, "claude") ? [
            ["a": a1, "b": a3, "a_name": n1, "b_name": n3, "pct": 24, "high": false,
             "reasons": [["code": "custom_ext", "pct": 24, "text": "共用 2 个自定义 MCP / 插件 / 技能"]]]
        ] : []
        return [
            "tools": [
                "claude": [
                    "custom": riskWatched(pid, "claude") ? 2 : 0,
                    "edges": edges,
                    "clusters": [] as [[String: Any]],
                    "tombstones": tombs,
                    "muted": muted,
                ] as [String: Any]
            ]
        ]
    }

    /// 演示里已移出或删除的一个账号：叫什么、最后一次用它是哪一天（补标记为已封号时说的）；不是的（还在账号列表里、已经标记过）是 nil
    func riskGone(_ id: String, now: Double) -> (name: String, day: String)? {
        let gone = hostCemeteryDoc(accounts: [], now: now)["retired"] as? [[String: Any]] ?? []
        guard let x = gone.first(where: { $0["id"] as? String == id }), let name = x["name"] as? String, let end = x["end"] as? Double else { return nil }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        return (name, f.string(from: Date(timeIntervalSince1970: end)))
    }

    /// 那台电脑的 Claude 墓碑（宿主的 cemetery，照 cca 的 cemetery.rs 算）：在用的是它上面的 Claude 账号，标记过已封号的在「已封号」里；另有六条
    /// 封号记录（5 天前的那条就是账号风控页上的那条，撤销了的算已删除的；一条是别的电脑标记的，没有使用记录）和一个移出了账号列表的。移出、删除的
    /// 补标记了也在「已封号」里，没有 30 天保护期。套餐、来源照标过的（cemeteryMarks）；「老主力」不知道来自哪个 Team，能选
    func hostCemeteryDoc(accounts: [[String: Any]], now: Double) -> [String: Any] {
        struct Row {
            let list: String
            /// 用了几天；nil 是没有使用记录
            let days: Double?
            let plan: String
            let source: String
            let doc: [String: Any]
        }
        let day = 86400.0, tiers = ["pro": "standard", "max": "advanced", "ultra": "premium"]
        var rows: [Row] = []
        // plan：官方的账号信息里看得出来的套餐，空的看不出来；mark：早先标过的套餐、来源；ago：几天前最后一次用；days：用了几天
        func add(_ list: String, _ id: String, _ name: String, _ plan: String, mark: (plan: String, source: String), _ node: String, ago: Double, days: Double?,
                 _ cents: Int, _ reqs: Int, _ more: [String: Any] = [:]) {
            let said = list == "active" ? "" : cemeteryMarks[id + "|plan"] ?? mark.plan, mine = said.isEmpty ? plan : said
            let source = cemeteryMarks[id + "|source"] ?? mark.source
            var d: [String: Any] = ["id": id, "name": name, "plan": mine.isEmpty ? "" : Texts.cemeteryGroupName(.plan, mine), "plan_tier": tiers[mine] ?? "",
                                    "plan_group": mine.isEmpty ? HostCemetery.unmarked : mine, "node": node, "cents": cents, "reqs": reqs]
            if !said.isEmpty { d["plan_marked"] = true }
            if !source.isEmpty { d["source"] = source }
            if name == "老主力" { d["team"] = Texts.nonEmpty(cemeteryMarks[id + "|team"]) ?? HostCemetery.TeamPick.unknown.rawValue }
            if let days {
                d["born"] = (now - (ago + days + (list == "active" ? 0.1 : 0)) * day).rounded()
                if days < 2 { d["early"] = true }
            }
            if list != "active" {
                d["end"] = (now - ago * day).rounded()
                d["life"] = days.map { Int($0 * day) }
            }
            rows.append(Row(list: list, days: days, plan: mine, source: source, doc: d.merging(more) { $1 }))
        }
        // 已移出或删除的；补标记过的在「已封号」里
        func gone(_ id: String, _ name: String, _ plan: String, mark: (plan: String, source: String), _ node: String, ago: Double, days: Double?,
                  _ cents: Int, _ reqs: Int, _ status: String, _ reason: String) {
            if riskBanned.contains(id) {
                add("tombs", id, name, plan, mark: mark, node, ago: ago, days: days, cents, reqs, ["status": "banned", "tomb_id": id, "reason": "在「studio-mac」上标记"])
            } else {
                add("retired", id, name, plan, mark: mark, node, ago: ago, days: days, cents, reqs, ["status": status, "reason": reason])
            }
        }
        for (id, plan, node, days, cents, reqs) in [(DemoAccounts.id(1), "ultra", "US-B", 41.0, 138536, 6304), (DemoAccounts.id(3), "pro", "US-A", 21.0, 15750, 412)] {
            guard let name = accounts.first(where: { $0["id"] as? String == id })?["name"] as? String else { continue }
            let banned: [String: Any] = ["status": "banned", "tomb_id": id, "protected": true, "reason": "在「studio-mac」上标记"]
            add(riskBanned.contains(id) ? "tombs" : "active", id, name, plan, mark: ("", "own"), node, ago: 0, days: days, cents, reqs, riskBanned.contains(id) ? banned : [:])
        }
        let here = "在「studio-mac」上标记"
        for (id, name, plan, mark, ago, days, cents, reqs, node, reason) in [
            ("c0ffee1234567890", "旧测试号", "", ("max", "bought"), 5.0, 1.0, 64280, 3120, "US-Burn", "官方返回 OAuthAccountOnHoldError（账号被冻结）"),
            ("aa10bb20cc30dd40", "小号", "", ("max", "bought"), 31, 5, 21450, 1020, "US-C", here),
            ("aa11bb21cc31dd41", "小号 2", "", ("pro", "bought"), 37, 3, 3890, 260, "US-C", here),
            ("2233445566778899", "老主力", "ultra", ("", "own"), 40, 25, 328030, 15820, "US-A", here),
            ("aa12bb22cc32dd42", "写作号", "max", ("", "own"), 43, 12, 48620, 2310, "US-A", here),
        ] {
            if riskUnbannedTombs.contains(id) {
                gone(id, name, plan, mark: mark, "", ago: ago, days: days, cents, reqs, "removed", "已从账号列表删除")
            } else {
                add("tombs", id, name, plan, mark: mark, node, ago: ago, days: days, cents, reqs,
                    ["status": "banned", "tomb_id": id, "reason": reason].merging(ago < 30 ? ["protected": true] : [:]) { $1 })
            }
        }
        add("tombs", "aa13bb23cc33dd43", "w***", "", mark: ("", ""), "", ago: 48, days: nil, 0, 0, ["status": "banned", "reason": "在「macbook-air」上标记"])
        gone("1122334455667788", "示例 Team-2", "pro", mark: ("", ""), "US-C", ago: 4, days: 10, 1850, 94, "parked", "Team「示例 Team」不再分配，已移出账号列表")

        // 几个账号合起来的统计：全部的、每一组的都是这几样
        func stats(_ rows: [Row]) -> [String: Any] {
            let tombs = rows.filter { $0.list == "tombs" }, seen = rows.compactMap(\.days), lives = tombs.compactMap(\.days).sorted(), n = lives.count
            // 存活率：每次有账号被封掉一级
            var left = 1.0, curve: [(days: Double, left: Double)] = []
            for at in Set(lives).sorted() {
                let risk = seen.filter { $0 >= at }.count
                left *= Double(risk - lives.filter { $0 == at }.count) / Double(risk)
                curve.append((at, left))
            }
            let pct = { (x: Double) in (x * 1000).rounded() / 10 }
            // 用满几天还没被封的占百分之几；没有用到过那么久、又没有全部被封的说不准
            let alive = { (days: Double) -> Any in
                guard seen.contains(where: { $0 >= days }) || (n > 0 && n == seen.count) else { return NSNull() }
                return pct(curve.last { $0.days <= days }?.left ?? 1)
            }
            let early = lives.filter { $0 < 2 }.count, sum = { (k: String) in tombs.compactMap { $0.doc[k] as? Int }.reduce(0, +) }
            let secs = { (d: Double?) -> Any in d.map { Int($0 * day) } ?? NSNull() }
            let spent = tombs.filter { ($0.doc["reqs"] as? Int ?? 0) > 0 }.count
            return [
                "total": rows.count, "active_n": rows.filter { $0.list == "active" }.count, "banned_n": tombs.count,
                "retired_n": rows.filter { $0.list == "retired" }.count, "unknown_n": tombs.count - n,
                "early_n": early, "early_pct": n == 0 ? NSNull() : pct(Double(early) / Double(n)) as Any,
                "s48h": alive(2), "s7d": alive(7), "s14d": alive(14), "s30d": alive(30), "curve": curve.map { [Int($0.days * day), pct($0.left)] as [Any] },
                "median": secs(n == 0 ? nil : (lives[(n - 1) / 2] + lives[n / 2]) / 2), "shortest": secs(lives.first), "longest": secs(lives.last),
                "cents": sum("cents"), "avg_cents": spent == 0 ? NSNull() : sum("cents") / spent as Any, "reqs": sum("reqs"),
            ]
        }
        // 分组：头几个（keep）一直有，别的有账号才有
        func split(_ axis: HostCemetery.Axis, _ ids: [String], keep: Int) -> [[String: Any]] {
            ids.enumerated().compactMap { i, id in
                let mine = rows.filter { r in (axis == .plan ? r.plan : r.source) == (id == HostCemetery.unmarked ? "" : id) }
                return i < keep || !mine.isEmpty ? stats(mine).merging(["id": id, "label": Texts.cemeteryGroupName(axis, id)]) { $1 } : nil
            }
        }
        func list(_ k: String) -> [[String: Any]] {
            rows.filter { $0.list == k }.map(\.doc).sorted { ($0["end"] as? Double ?? 0) > ($1["end"] as? Double ?? 0) }
        }
        let spans: [(String, String, Range<Double>)] = [
            ("under_48h", "48 小时内", 0..<2), ("d2_7", "2～7 天", 2..<7), ("d7_14", "7～14 天", 7..<14), ("d14_30", "14～30 天", 14..<30),
            ("over_30d", "30 天以上", 30..<9999),
        ]
        func within(_ k: String, _ days: Range<Double>) -> Int { rows.filter { $0.list == k && $0.days.map(days.contains) == true }.count }
        let rest: [String: Any] = [
            "buckets": spans.map { id, label, days in
                ["id": id, "label": label, "banned": within("tombs", days), "active": within("active", days)] as [String: Any]
            },
            "plans": split(.plan, ["pro", "max", "ultra", HostCemetery.unmarked], keep: 3), "sources": split(.source, ["own", "bought", HostCemetery.unmarked], keep: 2),
            "active": list("active"), "tombs": list("tombs"), "retired": list("retired"),
        ]
        return stats(rows).merging(rest) { $1 }
    }

    /// 示例 Team 定的两个中转（代号是演示的）
    static let relayHops: [(id: String, name: String, cf: Bool)] = [("2890d7", "HK-A", false), ("9e6c92", "SG-CF", true)]

    /// 那台电脑上示例 Team 的代理中转（宿主的 relay，status.rs 的 relay_of）：工作室的 Mac mini 在家走路由器（经 SG-CF，5 个测出来的优选 IP；US-D 书房组
    /// 也要经中转连，现在经书房组的），MacBook Air 走内置代理（网络直连）；演示里换过、测过速、自己填过的照改过的
    func relayDoc(_ pid: String, now: Double) -> [[String: Any]] {
        let router = pid.hasPrefix("a1")
        let w = router ? "router" : "local"
        let key = pid + "|" + w
        let hops = Self.relayHops.map { h -> [String: Any] in
            var one: [String: Any] = ["id": h.id, "name": h.name]
            guard h.cf else { return one }
            one["cf"] = true
            let ips = relayIPs[key + "|" + h.id] ?? (router ? DemoRelayIPs(count: 5, at: now - 3 * 86400 - 3600, tested: true) : DemoRelayIPs(count: 0, at: nil, tested: false))
            if ips.count > 0 {
                one["ips"] = ips.count
                one["at"] = ips.at.map { $0.rounded() }
                one["test"] = ips.tested
            }
            return one
        }
        let mine = relayPrefer.contains(key)
        var doc: [String: Any] = ["w": w, "use": relayUse[key] ?? (router ? "9e6c92" : HostRelay.direct), "relays": hops,
                                  "nodes": router ? ["US-A", "US-B", "US-C"] : ["US-A", "US-B"], "count": router ? (mine ? 5 : 4) : 2]
        if router, !mine { doc.merge(["away": ["US-D"], "away_count": 1, "away_by": "书房组"]) { $1 } }
        if relayWait.contains(pid) { doc["wait"] = true }
        return [doc]
    }

    /// 一个账号检测要多久、检测完到下一个开始隔多久（秒：演示里缩短了）
    static let fpTakes = 20.0, fpPause = 5.0

    /// 那台电脑上模型检测的阈值（宿主的 fp_threshold，同 cca 的 config.fingerprint_threshold），演示里改过的照改过的
    func thresholdDoc(_ pid: String) -> [String: Any] {
        ["default": 60, "min": 1, "max": 99, "choices": Array(stride(from: 30, through: 95, by: 5)),
         "tools": Dictionary(uniqueKeysWithValues: AccountShelf.knownTools.map { ($0, fpThreshold[pid + "|" + $0] ?? 60) })]
    }

    /// 评审默认用的模型、思考强度、快速模式（和 cca 的 review.rs 一样）
    static func reviewerUsual(_ tool: String) -> ReviewerKnobs {
        switch tool {
        case "agy": return ReviewerKnobs(model: "gemini-4-neon", effort: "xhigh")
        case "claude": return ReviewerKnobs(model: "opus", effort: "xhigh")
        default: return ReviewerKnobs(model: "gpt-6.3-astra", effort: "xhigh", fast: true)
        }
    }

    /// 评哪种工具的会话（reviewed）的评审用 tool 的账号时用的模型等
    func reviewerUsed(_ pid: String, _ reviewed: String, _ tool: String) -> ReviewerKnobs {
        reviewerKnobs[pid + "|" + reviewed + "|" + tool] ?? Self.reviewerUsual(tool)
    }

    /// 那台电脑上评哪种工具的会话（reviewed）请哪个账号、用什么模型、能换成哪些（宿主的 reviewer、reviewers 里的一份，status.rs 的 reviewer_of）
    func reviewerDoc(_ pid: String, reviewed: String, accounts: [[String: Any]]) -> [String: Any] {
        guard let id = reviewer[pid + "|" + reviewed], let a = accounts.first(where: { $0["id"] as? String == id }), let tool = a["tool"] as? String else {
            return ["on": false]
        }
        func doc(_ k: ReviewerKnobs) -> [String: Any] { ["model": k.model ?? NSNull(), "effort": k.effort ?? NSNull(), "fast": k.fast] }
        let models: [String]
        switch tool {
        case "agy": models = ["gemini-4-neon", "gemini-4-hydrogen", "gemini-4-carbon", "gemini-4-argon"]
        case "claude": models = ["fable", "opus", "sonnet", "haiku"]
        default: models = ["gpt-6.3-astra", "gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6.1-sol"]
        }
        let used = doc(reviewerUsed(pid, reviewed, tool))
        return used.merging(["on": true, "tool": tool, "id": id, "default": doc(Self.reviewerUsual(tool)),
                             "choices": ["models": models, "efforts": ["low", "medium", "high", "xhigh", "max"], "fast": tool != "agy"]]) { $1 }
    }

    /// 会话限制每一项默认的（和 cca 的 session/limit.rs 的 KNOBS 一样）
    static let limitDefaults = ["claude_max": 5, "claude_gap": 5, "claude_acct": 2, "claude_burst": 2, "claude_global": 6,
                                "max": 10, "gap": 3, "acct": 3, "burst": 4, "global": 12]

    /// 那台电脑上官方账号的会话限制（宿主的 session_limits，同 cca 的 config.session_limits），演示里改过的照改过的
    func limitsDoc(_ pid: String) -> [String: Any] {
        // 两组一样的五项：限制的是什么、最大的、能选的、窗口
        let knobs: [String: (Int, [Int], Int?)] = [
            "max": (99, [0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30, 50], nil),
            "gap": (60, [0, 1, 2, 3, 5, 10, 15, 30], nil),
            "acct": (99, [0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20], 60),
            "burst": (99, [0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20], 10),
            "global": (999, [0, 2, 3, 4, 6, 8, 10, 12, 15, 20, 30, 50, 100], 60),
        ]
        var doc: [String: Any] = [:]
        for (k, d) in Self.limitDefaults {
            guard let (hi, choices, window) = knobs[HostSessionLimits.what(k)] else { continue }
            var one: [String: Any] = ["value": sessionLimits[pid + "|" + k] ?? d, "default": d, "max": hi, "choices": choices]
            if let window { one["window"] = window }
            doc[k] = one
        }
        return doc
    }

    /// 照阈值重新下结论（和真的 cca 一样：改了阈值已有的结果也照新的说）：比例到了阈值的正常，不到的疑似降智
    static func rejudge(_ fp: [String: Any], threshold: Int) -> [String: Any] {
        var fp = fp
        fp["models"] = (fp["models"] as? [[String: Any]] ?? []).map { m -> [String: Any] in
            guard let share = m["share"] as? Double, let v = m["verdict"] as? String, ["ok", "downgraded"].contains(v) else { return m }
            var m = m
            m["threshold"] = threshold
            let now = Int((share * 100).rounded()) >= threshold ? "ok" : "downgraded"
            guard now != v else { return m }
            m["verdict"] = now
            if now == "ok" {
                // 正常了：最像的就是要的模型
                m["like"] = m["label"]
                m["confidence"] = share
                m["top"] = nil
            } else {
                // 不正常了：演示里不编别的模型像什么
                m["like"] = nil
                m["confidence"] = nil
                m["top"] = nil
            }
            return m
        }
        return fp
    }

    /// 那台电脑上 Codex 的自动审查按哪个模型折算（宿主的 cost_review；能选的照 cca 的价格表），演示里换过的照换过的
    func reviewDoc(_ pid: String) -> [String: Any] {
        let ids = ["gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-sol", "gpt-6-astra", "gpt-6.1-terra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-sol",
                   "gpt-5.6-terra", "gpt-5.6-luna", "gpt-5.3-codex"]
        let names = ["GPT-6.2 Astra", "GPT-6.2 Sol", "GPT-6.1 Sol", "GPT-6 Astra", "GPT-6.1 Terra", "GPT-6 Sol", "GPT-6 Luna", "GPT-5.6 Sol",
                     "GPT-5.6 Terra", "GPT-5.6 Luna", "GPT-5.3 Codex"]
        return ["model": "codex-auto-review", "as": costReview[pid] ?? "gpt-6-luna", "default": "gpt-6-luna",
                "choices": zip(ids, names).map { ["id": $0, "name": $1] }]
    }

    func apply(_ accounts: [[String: Any]], pid: String, machine: String, now: Double) -> [[String: Any]] {
        // 这台电脑上请检测的账号照请的先后排队：一个检测完、隔一会儿才开始下一个（账号的编号 → 开始、检测完的时候）
        var slots: [String: (start: Double, end: Double)] = [:]
        var free = -Double.infinity
        for (id, asked) in accounts.compactMap({ a in (a["id"] as? String).flatMap { i in fingerprint[i].map { (i, $0) } } }).sorted(by: { $0.1 < $1.1 }) {
            let start = max(asked, free)
            slots[id] = (start, start + Self.fpTakes)
            free = start + Self.fpTakes + Self.fpPause
        }
        var out = accounts.map { a -> [String: Any] in
            var a = a
            let id = a["id"] as? String ?? ""
            let tool = a["tool"] as? String ?? "claude"
            if let n = names[id] { a["name"] = n }
            if a["tz"] != nil, let on = exitTz[id] {
                a["tz"] = on
                if on { a["tz_diff"] = nil }
            }
            if dropped[id] != nil { a["dropped"] = nil }
            if let team = browserConfigs[id], let b = a["browser"] as? [String: Any] { a["browser"] = DemoAccounts.switched(b, team: team) }
            if let p = browserPicks[id], let b = a["browser"] as? [String: Any] { a["browser"] = DemoAccounts.picked(b, model: p.model, system: p.system) }
            if let on = browserKernels[id], let b = a["browser"] as? [String: Any] { a["browser"] = DemoAccounts.followed(b, on: on) }
            if let on = browserSyncs[id], var b = a["browser"] as? [String: Any], b["sync"] != nil {
                b["sync"] = ["on": on]
                a["browser"] = b
            }
            if let at = browserClouds[id], var b = a["browser"] as? [String: Any] {
                b["cloud"] = at.rounded()
                a["browser"] = b
            }
            if let more = browserBackups[id], var b = a["browser"] as? [String: Any] {
                // 新备份的几份和原来的合起来，最新的在前，留最新的 keep 份（和 cca 一样手动的、自动的一起算）
                let all = more.map { DemoAccounts.browserBackup(at: $0.at, size: Int($0.size), auto: $0.auto) } + (b["backups"] as? [[String: Any]] ?? [])
                b["backups"] = Array(all.sorted { ($0["at"] as? Double ?? 0) > ($1["at"] as? Double ?? 0) }.prefix(b["keep"] as? Int ?? 5))
                a["browser"] = b
            }
            if let s = slots[id], now >= s.end {
                let series = tool == "codex" ? [("astra", "Astra"), ("sol", "Sol")] : tool == "agy" ? [("carbon", "Carbon"), ("neon", "Neon")]
                    : [("fable", "Fable"), ("opus", "Opus")]
                a["fp"] = DemoAccounts.fp(series.map { ($0.0, $0.1, "ok", $0.1, 0.97, nil) }, at: s.end, by: machine, next: s.end + 7200)
            } else if let s = slots[id], let asked = fingerprint[id] {
                // 还没轮到的在排队（since 是请的时候），轮到了的正在检测（since 是开始的时候）
                a["fpb"] = now < s.start ? ["by": machine, "since": asked.rounded(), "here": true, "queued": true]
                    : ["by": machine, "since": s.start.rounded(), "here": true]
            }
            if let fp = a["fp"] as? [String: Any] {
                a["fp"] = Self.rejudge(fp, threshold: fpThreshold[pid + "|" + tool] ?? 60)
            }
            // 和现在的别名一样的那个 Team 给的：「现在用的就是它」（电脑上照账号表算的）
            if let ts = a["team_aliases"] as? [[String: Any]] {
                let name = a["name"] as? String
                a["team_aliases"] = ts.map { t -> [String: Any] in
                    var t = t
                    t["same"] = t["alias"] as? String == name
                    return t
                }
            }
            if let at = resets[id], var u = a["usage"] as? [String: Any] {
                for k in ["five_hour", "seven_day"] {
                    if var w = u[k] as? [String: Any] {
                        w["utilization"] = 0
                        u[k] = w
                    }
                }
                if var rc = u["reset_credits"] as? [String: Any] {
                    rc["availableCount"] = max((rc["availableCount"] as? Int ?? 1) - 1, 0)
                    u["reset_credits"] = rc
                }
                u["fetched_epoch"] = at
                a["usage"] = u
            }
            // 关了提醒：次数照样有，不建议停
            if !safeguardWarns(pid), var g = a["sg"] as? [String: Any] {
                g["until"] = nil
                g["mins"] = nil
                a["sg"] = g
            }
            if (a["kind"] as? String) == "oauth" {
                if riskBanned.contains(id) {
                    a["risk"] = ["score": 100, "level": "high", "banned": true, "hard": true, "glance": "已封号",
                                 "factors": [["code": "banned_tombstone", "cat": "ban", "pts": 100, "hard": true,
                                              "title": "已标记为封号（记录保留 30 天）",
                                              "advice": "其他账号不要再用它的出口和项目；已经解封就撤销标记"]]] as [String: Any]
                } else if !riskWatched(pid, a["tool"] as? String ?? "") {
                    a["risk"] = nil
                } else if id == DemoAccounts.id(1) {
                    a["risk"] = ["score": 18, "level": "low", "max_link": 24, "glance": "",
                                 "factors": [["code": "downgraded_opus", "cat": "feedback", "pts": 18,
                                              "title": "模型检测有异常（Opus 疑似降智 22%）",
                                              "advice": "换一个更干净的节点，少用一阵再检测"]],
                                 "linked": [["name": names[DemoAccounts.id(3)] ?? "备用", "pct": 24, "high": false,
                                             "summary": "共用 2 个自定义 MCP / 插件 / 技能"]]] as [String: Any]
                } else if a["risk"] == nil {
                    a["risk"] = ["score": 0, "level": "low", "glance": ""] as [String: Any]
                }
            }
            return a
        }
        out.removeAll { dropped[$0["id"] as? String ?? ""] == true }
        // 排过的工具：照排好的先后，没排到的接在后面（和 cca reorder 一样）
        for (key, ids) in order where key.hasPrefix(pid + "|") {
            let tool = String(key.dropFirst(pid.count + 1))
            let mine = out.filter { $0["tool"] as? String == tool }
            let sorted = ids.compactMap { i in mine.first { $0["id"] as? String == i } } + mine.filter { !ids.contains($0["id"] as? String ?? "") }
            var it = sorted.makeIterator()
            out = out.map { $0["tool"] as? String == tool ? (it.next() ?? $0) : $0 }
        }
        return out
    }
}

/// 演示的终端：一段预先写好的输出（一点一点放出来），之后是一个提示符，敲的字回显，回车后答一句“这是演示”。「新建会话」起的
/// 会话是刚起来的样子（有开场白的先放它）
@MainActor
final class DemoLink: TerminalLink {
    var onOutput: (Bytes) -> Void = { _ in }
    var onSize: (Int, Int) -> Void = { _, _ in }
    var onPast: ((Int, Int, Bytes) -> Void)?
    var onState: (Attachment.State) -> Void = { _ in }
    var onExit: (Int32) -> Void = { _ in }
    var onNote: (Note) -> Void = { _ in }
    var onTopic: (String) -> Void = { _ in }
    var onPasted: (ImagePaste) -> Void = { _ in }
    var onReview: (Review?) -> Void = { _ in }
    /// 评审等着定的意见（会话说明里的 review：DemoReview）：接上时说；定下了只剩谁在评
    var review: Review?
    /// 定下了评审的意见交不交：演示的那一头不再列它等着的意见
    var decided: () -> Void = {}
    /// 贴了几张图片（演示的那一行照它编号，像 Claude Code 写的「[Image #1]」）
    private var images = 0
    private let session: RemoteSession
    private let readOnly: Bool
    private let launched: Bool
    private let opening: String?
    private var line = ""
    private var closed = false
    private var opened = false
    /// 结束了（点了「结束会话」）：演示的那一头不再列它
    var ended: () -> Void = {}
    /// 演示的不连电脑：总是「经服务器中转」那样
    var direct: Bool { false }

    init(session: RemoteSession, readOnly: Bool, launched: Bool = false, line: String? = nil) {
        self.session = session
        self.readOnly = readOnly
        self.launched = launched
        opening = line
        review = session.info.review
    }

    func start() {
        onState(.connecting)
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(500))
            guard !closed else { return }
            if !session.attachable {
                onState(.closed("nohost"))
                return
            }
            opened = true
            onState(.open)
            // 和真的宿主一样：接上以后先说等着定的意见
            if let review { onReview(review) }
            for chunk in launched ? Self.fresh(session, line: opening) : Self.script(session) {
                try? await Task.sleep(for: .milliseconds(chunk.delay))
                guard !closed else { return }
                say(chunk.text)
            }
        }
    }

    private func say(_ s: String) {
        onOutput(Bytes(s.utf8))
    }

    private static let prompt = "\r\n\u{1b}[38;5;141m›\u{1b}[0m "

    private static func script(_ s: RemoteSession) -> [(delay: Int, text: String)] {
        let dim = "\u{1b}[2m", off = "\u{1b}[0m", green = "\u{1b}[32m", violet = "\u{1b}[38;5;141m", bold = "\u{1b}[1m"
        let tool = Texts.cliProduct(s.info.tool) ?? "会话"
        return [
            (80, "\u{1b}[2J\u{1b}[H\(dim)演示：这是示意画面，不是真实的会话。输入的内容只在这台手机上显示，不会发送到任何地方。\(off)\r\n\r\n"),
            (250, "\(violet)\(bold)● \(tool)\(off)  \(dim)\(s.info.cwd)\(off)\r\n\r\n"),
            (300, "\(violet)›\(off) 把 api 的单元测试跑一遍，挂了的修好\r\n\r\n"),
            (500, "  先跑一遍看看现在的情况。\r\n\r\n"),
            (350, "  \(green)⏺\(off) \(bold)Bash\(off)(npm test)\r\n"),
            (600, "    \(dim)⎿  Tests: 2 failed, 46 passed, 48 total\(off)\r\n\r\n"),
            (500, "  两个挂的都在 \(bold)src/date.ts\(off)：时区换算少算了夏令时。改一下：\r\n\r\n"),
            (400, "  \(green)⏺\(off) \(bold)Update\(off)(src/date.ts)\r\n"),
            (300, "    \(dim)⎿  改了 1 处，加了 3 行、删了 1 行\(off)\r\n\r\n"),
            (500, "  \(green)⏺\(off) \(bold)Bash\(off)(npm test)\r\n"),
            (700, "    \(dim)⎿  Tests: 48 passed, 48 total\(off)\r\n\r\n"),
            (300, "  全部通过了。\r\n"),
            (200, s.info.viewOnly ? "\r\n\(dim)（只看：电脑只允许查看这个会话）\(off)\r\n" : prompt),
        ]
    }

    /// 「新建会话」刚起的会话：工具、文件夹，有开场白的先放它，然后是提示符
    private static func fresh(_ s: RemoteSession, line: String?) -> [(delay: Int, text: String)] {
        let dim = "\u{1b}[2m", off = "\u{1b}[0m", violet = "\u{1b}[38;5;141m", bold = "\u{1b}[1m"
        let tool = Texts.cliProduct(s.info.tool) ?? "会话"
        var out: [(delay: Int, text: String)] = [
            (80, "\u{1b}[2J\u{1b}[H\(dim)演示：这是示意画面，不是真实的会话。输入的内容只在这台手机上显示，不会发送到任何地方。\(off)\r\n\r\n"),
            (400, "\(violet)\(bold)● \(tool)\(off)  \(dim)\(s.info.cwd)\(off)\r\n\r\n"),
        ]
        if let line {
            out.append((300, "\(violet)›\(off) \(line)\r\n\r\n"))
            out.append((600, "  \(dim)（演示）在真实的会话中，开场白是会话启动后收到的第一句话，\(tool) 会接着开始处理。\(off)\r\n"))
        }
        out.append((200, prompt))
        return out
    }

    func nudge() {}

    func input(_ data: Bytes) -> Bool {
        guard opened, !closed, !readOnly else { return false }
        for b in String(decoding: Self.plain(data), as: UTF8.self) {
            switch b {
            case "\n":
                // 换行（键盘上面那一排的「换行」、实体键盘的 ⇧⏎）：另起一行接着打，不发出去（和三个工具一样）
                line.append(" ")
                say("\r\n  ")
            case "\r", "\r\n":
                let said = line.trimmingCharacters(in: .whitespaces)
                line = ""
                say(said.isEmpty ? Self.prompt
                    : "\r\n\r\n  \u{1b}[2m（演示）在真实的会话中，这句话会发送给电脑上的 \(Texts.cliProduct(session.info.tool) ?? "程序")。\u{1b}[0m\r\n" + Self.prompt)
            case "\u{7f}", "\u{8}":
                if !line.isEmpty {
                    line.removeLast()
                    say("\u{8} \u{8}")
                }
            default:
                guard let a = b.unicodeScalars.first, a.value >= 0x20 else { continue }
                line.append(b)
                say(String(b))
            }
        }
        return true
    }

    /// 贴图片：和真的一样先看是不是认得的图片、大不大，一会儿以后「贴上了」，在打的这一行里接上一个记号（演示不送到任何地方）
    func pasteImage(_ data: Bytes) -> ImagePaste? {
        guard opened, !closed else { return .offline }
        guard !readOnly else { return .tool }
        if let bad = ImagePaste.check(data) { return bad }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(400))
            guard !closed else { return }
            images += 1
            let mark = "[Image #\(images)] "
            line += mark
            say(mark)
            onPasted(.pasted)
        }
        return nil
    }

    /// 键盘上面那一排、「快捷键」菜单发来的转义序列（Esc、⇧Tab、方向键、Alt 加字……）演示里不理，不把后半截当成字显示出来
    private static func plain(_ data: Bytes) -> Bytes {
        var out = Bytes(), i = 0
        while i < data.count {
            guard data[i] == 0x1b else {
                out.append(data[i])
                i += 1
                continue
            }
            i += 1
            guard i < data.count else { break }
            if data[i] == 0x5b {   // CSI：到 0x40–0x7e 的那一个为止
                i += 1
                while i < data.count, !(0x40...0x7e).contains(data[i]) { i += 1 }
                i += 1
            } else {   // SS3（ESC O 再一个）、Alt 加一个字
                i += data[i] == 0x4f ? 2 : 1
            }
        }
        return out
    }

    func resize(cols: Int, rows: Int) {}

    func fill(_ on: Bool) {}

    func detach() {
        guard !closed else { return }
        closed = true
        onState(.closed("detached"))
    }

    /// 定评审的意见交不交：和真的一样过一会儿回话，定下了就没有等着的了（宿主接着说只剩谁在评）；说的不是还等着的那几条（定过了）是 stale
    func decideReview(send: Bool, ids: [Int]) async -> ReviewDecision {
        guard opened, !closed, !readOnly else { return .offline }
        try? await Task.sleep(for: .milliseconds(600))
        guard !closed else { return .off }
        guard let r = review, r.pending, !ids.isEmpty, Set(ids).isSubset(of: Set(r.ids)) else { return .stale }
        review = DemoReview.decided(r)
        decided()
        onReview(review)
        return .ok
    }

    /// 评审从头开始：和真的一样过一会儿回话；没开评审的是 off
    func restartReview() async -> ReviewDecision {
        guard opened, !closed, !readOnly else { return .offline }
        try? await Task.sleep(for: .milliseconds(600))
        guard !closed else { return .off }
        return review?.by == nil ? .off : .ok
    }

    /// 结束会话：和真的一样，里面的程序收到 SIGHUP 退出（128 + 1），一会儿以后连接关上
    func end() -> Bool {
        guard opened, !closed, !readOnly, session.info.canEnd else { return false }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(400))
            guard !closed else { return }
            closed = true
            say("\r\n")
            ended()
            onExit(129)
            onState(.closed("ended"))
        }
        return true
    }
}
