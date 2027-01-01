// 测试用的手机那一头（macOS 上的命令行程序，和 App 编进同一份 CcaRemoteKit）：tests/ios_kit.rs 拿它和真的服务器、真的 cca 对着测。
// 用法：ccaguest --store 目录 --name 名字 <命令>
//   pair <链接>             配对；stdout：peer 配对编号 名字，没成是 fail 原因（退出码 1）。共享一个会话的链接（cca-remote://share）也是它：
//                           stdout：share 编号 会话编号 名字
//   list                    一行一个 JSON：配对过的机器（没有 sid；served：服务器转不转账号的状态，status：那台机器放上来的账号的状态，
//                           没有是 null；launcher：那台机器的启动器 {sid, online, machine, more, t: [模板 {i, h, n, k, a, aid, d, x, l, p}],
//                           accounts: [能挑的账号 {i, k, n, aid}]（旧版的 cca 没有：null）}，没有是 null）、它上面的会话（有 sid；
//                           end：这台手机结束得了它；alias：别名；rename、image：这台手机改得了名、贴得了图片；lan：宿主在局域网里的地址；
//                           review：并行评审等着定的意见、谁在评，同 attach 说的那个 JSON，没有是 null；can_share、shared：这台手机共享得了它、现在
//                           共享着几个）。别人只共享给这台手机看的会话（RemoteClient.shares）也列在后面，各是一台「机器」：每一行都有
//                           share（{sid, left：还剩多少秒}，配对的机器是 null）
//   attach 配对编号 会话编号 [--view] [--size 列x行] [--fill] [--fresh] [--end] [--lan]   接入（窗口大小默认 80x24）：stdin 是敲的键（读到头就断开），stdout 是终端的
//                           字节；stderr：state open|retrying（接上时直接连着宿主的，后面一行 direct）、size 会话的列 行（宿主说的）、exit 退出码、
//                           note 通知的 JSON、closed 原因。--lan：先列一遍所有配对的会话（像 App 那样；不带时接入只列这一台，RemoteClient.link）。
//                           detached、ended 退出码 0，别的 1。--fresh：刚远程启动的会话（服务器说没有它时 45 秒里接着问）。
//                           --end：头一次接上就请宿主结束会话（不看说明里说没说结束得了：宿主那头不理的照样接着），stderr 说 end sent|end not_sent。
//                           --fill：像全屏时一样叫会话照这块屏幕排（Attachment.fill，接上之前就说）
//                           --image 文件：stdin 头一块送出去以后（测试先敲一行的开头），把这个文件当成图片贴过去（Attachment.pasteImage，
//                           不看说明里说没说收图片），stderr 说 image sent|image not_sent 原因；宿主回了是 pasted 结果（ImagePaste 的名字）
//                           宿主说的并行评审：stderr 一行 review 加 JSON（{"items":[{"id":编号,"text":头一行}…],"n":一共几条,"to":交给谁}，开着评审的
//                           还有 "by":谁在评；没有了是 review null）。--review pass|decline：定交不交（Attachment.decideReview），头一次收到等着的意见
//                           （n 不是 0）时送出去，定的是那几条；带 --ids 3,4 的接上就送，定的是这几条。--review new：接上就请评审从头开始
//                           （Attachment.restartReview）。stderr 说 reviewed 结果（ok|stale|off|offline：ReviewDecision 的名字；没回话以前 stdin
//                           读到头断开了的是 off）。--review 后面不是 pass、decline、new 的：stdout fail usage（退出码 1）
//   rename 配对编号 会话编号 别名   给会话起别名（RemoteClient.rename；空的是去掉）：stdout renamed 宿主回的别名，没成是 fail 原因（退出码 1）
//   launch 配对编号 模板编号 [--size 列x行] [--line 开场白] [--account 账号的编号] [--dir 文件夹] [--review]   远程启动（大小默认 80x24）：
//                           先列一遍找那台机器的启动器；--account、--dir（选的项目）、--review（这个会话打开并行评审）原样放进 LAUNCH（不查是不是
//                           能挑的、能选的、打不打得开）。
//                           stdout：launched 新会话的编号，没起是 refused 原因码
//                           原因、没问到是 fail 原因（退出码 1）
//   projects 配对编号        问那台机器起会话时能选哪些项目（RemoteClient.projects）：stdout 一行 JSON：{roots: [授权目录], dirs: [能选的文件夹],
//                           recent, more, part}，没让、没有是 refused 原因码 原因，没问到是 fail 原因（退出码 1）
//   resume 配对编号 会话的编号 [--size 列x行] [--account 账号的编号] [--review] [--grant 授权]   续接那台机器上以前的一个会话（会话的编号是 list 里
//                           sessions、reviews 每一项的 resume 给的）：参数、stdout 同 launch
//   share 配对编号 list 会话编号 | to 会话编号 设备编号,… 多久 [--control] [--granted] | link 会话编号 多久 [--granted] | stop 共享编号
//                           把那台机器上的会话共享出去（Share.swift，RemoteClient.sharing）：经那台机器的启动器。stdout 一行：
//                           list {team, members: [{id, name, seen_age}]（没问到服务器是 null）, more, shares: [共享], error}、
//                           done {text, shares: [共享]（会话已经不在了是 null）, link: {id, url, until}（只有 link 有，别的是 null）}
//                           （共享：id, outside, name, control, waiting, until, watching, member）、pending、
//                           consent 标题<TAB>问题<TAB>说明（退出码 2）、refused 原因码 原因、fail 原因（退出码 1）
//   schedule 配对编号 list [--have 摘要] | log 运行 | pick 模板 | on|off|rm|run 任务 | merge 运行 | drop 运行 [--granted] |
//     add 选项… | edit 任务 选项…   那台机器上的定时任务（Schedule.swift，RemoteClient.schedule）：经那台机器的启动器。选项：--template 模板、--preset 现成的任务、
//                           --name 名字、--prompt 话、--dir 文件夹、--at 03:10,12:00 [--days 1,3] [--weeks 2]、--account 账号的编号|auto、--branch on|off。
//                           stdout 一行：same、done {text, started, schedule: {digest, can_add, more, tasks, runs, presets}（没给是 null）}、
//                           run {一次运行}、picked {none, accounts: [账号]}、pending、consent 标题<TAB>问题<TAB>说明（退出码 2）、refused 原因码 原因、
//                           fail 原因（退出码 1）
//   unpair 配对编号          取消配对，或者不再要别人共享来的那个会话；stdout：unpaired（服务器没问到也删本地的：told-no）
//   paths                   这台手机到配对的机器所在的每台服务器现在怎么走（RemoteClient.paths），一台一行 JSON：{"server": 服务器的地址,
//                           "entries": [入口 主机:端口…], "api": 请求经哪个入口发（直接连服务器的是 null）, "relay": 远程会话的连接经哪个入口}
//   push-set 令牌 环境 [--only 会话编号,…] [--usage]   在配对的机器所在的每台服务器上登记推送（令牌空的是拿掉；--only：只推这几个
//                           会话，空的是一个都不推；--usage：也推额度的通知）；stdout 一台一行：push 服务器 ok|fail 原因（带了 --only 时
//                           ok 后面是 only：服务器认了，all：旧的服务器不认、照旧都推；带了 --usage 时再跟 usage：服务器认了，no-usage：不认）
//   push-open 文件           文件里是推来的内容（推送服务收到的那份 JSON）：像通知扩展那样拿每个配对的通知密钥试着解开（连响哪一声）；
//                           stdout：解开的通知和弹出来的字（一行 JSON），解不开是 fail（退出码 1）
// 密钥存在目录里的文件里（只给测试用；App 里存钥匙串）
import Foundation

final class DirStore: RemoteStore {
    let dir: URL

    init(_ dir: URL) {
        self.dir = dir
    }

    private func file(_ key: String) -> URL {
        dir.appendingPathComponent("secret-" + sha256(Bytes(utf8: key)).hex.prefix(24))
    }

    func secret(_ key: String) -> Bytes? {
        (try? Data(contentsOf: file(key))).map { Bytes($0) }
    }

    func setSecret(_ key: String, _ value: Bytes?) throws {
        if let value {
            try Data(value).write(to: file(key), options: .atomic)
        } else {
            try? FileManager.default.removeItem(at: file(key))
        }
    }

    func peersData() -> Data? {
        try? Data(contentsOf: dir.appendingPathComponent("peers.json"))
    }

    func setPeersData(_ data: Data) throws {
        try data.write(to: dir.appendingPathComponent("peers.json"), options: .atomic)
    }
}

func say(_ s: String) {
    FileHandle.standardError.write(Data((s + "\n").utf8))
}

/// 一个账号的折合金额：读成模型以后的样子（按周、按天的每一项是 [开始, 结束, 美分, 是不是这一项, 开始时还没有记录, 请求数,
/// 其中没有公开价格的, 日期, [输入, 输出, 缓存读, 缓存写]]；按模型的一段是 [美分, 请求数, 其中没有公开价格的, 缓存命中率, [读缓存的, 输入的],
/// [输入, 输出, 缓存读, 缓存写]]；设备最后是编号和它自己的那一份）
func costJSON(_ c: AccountCost?) -> Any {
    guard let c else { return NSNull() }
    func tokens(_ t: CostTokens?) -> Any { t.map { [$0.input, $0.output, $0.cacheRead, $0.cacheWrite] } ?? NSNull() }
    func periods(_ l: [CostPeriod]) -> [[Any]] {
        l.map { [$0.startEpoch, $0.endEpoch, $0.cents, $0.current, $0.partial, $0.requests, $0.unpricedRequests, $0.date ?? NSNull(), tokens($0.tokens)] }
    }
    func base(_ b: CostHitBase?) -> Any { b.map { [$0.read, $0.input] } ?? NSNull() }
    func range(_ r: CostModelRange) -> [Any] {
        [r.cents, r.requests, r.unpricedRequests, r.cacheHit ?? NSNull(), base(r.hitBase), tokens(r.tokens)]
    }
    let models: Any = c.models.map { $0.map { m -> [Any] in [m.name ?? NSNull(), m.pricedAs ?? NSNull(), range(m.weeks), range(m.days)] } } ?? NSNull()
    return ["since": c.sinceEpoch ?? NSNull(), "weeks": periods(c.weeks), "days": periods(c.days), "sum": [c.weeksTotal, c.daysTotal],
            "average": [c.averageWeek ?? NSNull(), c.averageDay ?? NSNull()] as [Any], "average_n": [c.averageWeeks, c.averageDays],
            "cache_hit": [c.cacheHitWeeks ?? NSNull(), c.cacheHitDays ?? NSNull()] as [Any], "hit_base": [base(c.hitBaseWeeks), base(c.hitBaseDays)],
            "sync": c.sync, "missing": c.missing, "missing_names": c.missingNames, "unpriced_models": c.unpricedModels,
            "unpriced_n": c.unpricedRequests, "models": models,
            "devices": c.devices.map { d -> [Any] in [d.name, d.me, d.weeks, d.days, d.stale, d.syncedEpoch ?? NSNull(), d.key, costJSON(d.detail)] }]
        as [String: Any]
}

/// list 里一台机器放上来的账号的状态：解开、读成模型以后的样子（测试照它核对）
func statusJSON(_ s: HostStatus, now: Double) -> [String: Any] {
    let accounts: [[String: Any]] = s.accounts.map { a in
        func win(_ w: UsageWindow?) -> Any {
            guard let w else { return NSNull() }
            return ["utilization": w.utilization ?? NSNull(), "resets_epoch": w.resetsEpoch ?? NSNull(), "reset": w.reset] as [String: Any]
        }
        let used = a.exhausted(now: now).map { [$0.slot.rawValue, $0.resetsEpoch ?? NSNull()] as [Any] }
        return ["id": a.id, "aid": a.aid, "tool": a.tool, "name": a.name, "kind": a.kind, "login": a.login, "plan": a.plan, "tier": a.tier,
                "busy": a.busy, "color": a.color ?? NSNull(), "badge": a.badge, "source": a.usage?.source ?? NSNull(),
                "five_hour": win(a.usage?.fiveHour), "seven_day": win(a.usage?.sevenDay), "weeks": a.weeks?.weeks.count ?? NSNull(),
                "by": a.usage?.by ?? NSNull(), "usage_sync": a.usageSynced,
                "exhausted": used, "app": a.appOpen, "cli": a.cliSessions, "since": a.cliSince ?? NSNull(), "usd": a.usdCents ?? NSNull(), "usd_n": a.usdSessions, "ss": a.sessionCents, "cost": costJSON(a.cost),
                "net": netJSON(a.net), "why": ["app": a.whyApp ?? NSNull(), "cli": a.whyCLI ?? NSNull()] as [String: Any], "model": a.model ?? NSNull(),
                "team": a.team ?? NSNull(), "outdated_login_plan": a.usage?.outdatedLoginPlan ?? NSNull(), "port": a.port ?? NSNull(),
                "team_aliases": a.teamAliases.map { ["id": $0.id, "name": $0.name, "alias": $0.alias, "same": $0.same, "locked": $0.locked] as [String: Any] },
                "tz": a.exitTz ?? NSNull(), "tz_diff": a.exitDiff.map { ["t": $0.text, "muted": $0.muted] as [String: Any] } ?? NSNull(),
                "dropped": a.dropped.map { ["id": $0.id, "name": $0.name ?? NSNull(), "del": $0.canDelete] as [String: Any] } ?? NSNull(),
                "fp": fingerprintJSON(a.fingerprint), "fp_can": a.fingerprintCan, "fp_why": a.fingerprintWhy ?? NSNull(),
                "fpb": busyJSON(a.fingerprintBusy), "browser": browserJSON(a.browser), "risk": accountRiskJSON(a.risk),
                "safeguard": safeguardJSON(a.safeguard), "act": actualJSON(a.actualModels)]
    }
    func sessions(_ l: [HostSession]) -> [[Any]] {
        l.map { x -> [Any] in
            [x.tool, x.account ?? NSNull(), x.dir ?? NSNull(), x.firstEpoch, x.lastEpoch, x.cents, x.requests,
             x.tokens.map { [$0.input, $0.output, $0.cacheRead, $0.cacheWrite] } ?? NSNull(), x.mark, x.gapCents, x.unpricedRequests,
             x.models.map { [$0.name, $0.cents, $0.requests, $0.unpricedRequests, $0.pricedAs ?? NSNull()] as [Any] },
             x.topic ?? NSNull(), x.reviewed.map { [$0.count, $0.found, $0.last.rawValue] as [Any] } ?? NSNull(), x.reviewOf ?? NSNull(),
             resumeJSON(x.resume)]
        }
    }
    let cost: Any = s.cost.map { c -> [String: Any] in
        ["prices_date": c.pricesDate, "updated": c.updatedEpoch ?? NSNull(), "scanning": c.scanning, "unattributed": c.unattributed, "brief": c.brief,
         "me": c.me, "orphan": costJSON(c.orphan), "orphan_name": c.orphanName,
         "removed": c.removed.map { r -> [String: Any] in
             ["tool": r.tool, "n": r.accounts, "aid": r.aid, "cost": costJSON(r.cost),
              "others": r.others.map { ["k": $0.key, "name": $0.name, "stale": $0.stale, "cost": costJSON($0.cost)] as [String: Any] }]
         },
         "sessions": sessions(c.sessions), "sessions_left_out": c.sessionsLeftOut,
         "sessions_by_usd": c.sessionsByUSD.map(sessions) ?? NSNull(), "sessions_by_usd_left_out": c.sessionsByUSDLeftOut]
    } ?? NSNull()
    let team: Any = s.team.map { t -> [String: Any] in
        ["name": t.name, "role": t.role, "coadmin": t.coadmin, "state": t.state, "error": t.error, "seq": t.seq, "accounts": t.accounts,
         "device": t.device, "host": t.host, "joined": t.joinedEpoch ?? NSNull(), "update": t.update ?? NSNull(),
         "entries": t.entries ?? NSNull(), "via": t.via ?? NSNull(),
         "plan": t.plan.map { ["id": $0.id, "label": $0.label, "tier": $0.tier, "used": $0.used, "max": $0.max, "exp": $0.expiresEpoch ?? NSNull(),
                               "expired": $0.expired, "then": $0.laterLabel ?? NSNull()] as [String: Any] } ?? NSNull()]
    } ?? NSNull()
    let problems: [[String: Any]] = s.problems.map { ["code": $0.code, "tool": $0.tool ?? NSNull(), "items": $0.items] }
    return ["machine": s.machine, "off": s.off, "more": s.more, "at": s.at, "age": s.age, "accounts": accounts, "weeks_left_out": s.weeksLeftOut,
            "cost": cost, "cost_left_out": s.costLeftOut, "team": team, "cca": s.ccaVersion ?? NSNull(), "remote": s.remoteOn ?? NSNull(),
            "inline": s.inlineOn ?? NSNull(), "lan": s.lanOn ?? NSNull(),
            "allow": s.allow ?? NSNull(), "problems": problems, "update": s.update ?? NSNull(), "manage": s.manage,
            "cost_line": s.costLine ?? NSNull(), "cost_review": reviewJSON(s.costReview), "fp_threshold": thresholdJSON(s.fpThreshold),
            "session_limits": limitsJSON(s.sessionLimits), "reviewer": reviewerJSON(s.reviewer), "reviewer_knobs": knobsJSON(s.reviewerKnobs),
            "reviewers": reviewersJSON(s.reviewers), "review_launch": s.reviewPerSession, "resume_launch": s.resumeLaunch, "resume": s.canResume,
            "reviews": s.reviews.map(reviewedJSON), "reviews_left_out": s.reviewsLeftOut, "browser_macs": macsJSON(s.macs), "browser_all": s.browserAll,
            "browser_now": s.browserNow, "browser_now_one": s.browserNowOne,
            "relay": s.relays.map(relayJSON), "swarm": s.swarm, "schedule": s.hasSchedule,
            "risk_settings": riskSettingsJSON(s.riskSettings), "risk": hostRiskJSON(s.risk),
            "cemetery": hostCemeteryJSON(s.cemetery), "safeguard": hostSafeguardJSON(s.safeguard), "act": actualJSON(s.actualModels)]
}

/// 怎么续接一个会话：[会话的编号, 用哪个账号（要先选一个的是 null）]，不能续接是 null
func resumeJSON(_ r: HostResume?) -> Any { r.map { [$0.id, $0.account ?? NSNull()] as [Any] } ?? NSNull() }

/// 实际模型（一个账号的，或者整机里无法识别账号的那一份）：解开、清理以后的样子（rows 是 [结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]，
/// 一致的那几行选的模型是 null；没有请求记录、旧版的宿主不给是 null）
func actualJSON(_ m: ActualModels?) -> Any {
    guard let m else { return NSNull() }
    return ["n": m.requests, "d": m.differs, "days": m.days, "more": m.more,
            "rows": m.rows.map { [$0.verdict, $0.source, $0.asked ?? NSNull(), $0.actual, $0.requests, $0.firstEpoch ?? NSNull(), $0.lastEpoch ?? NSNull()] as [Any] }]
        as [String: Any]
}

/// 一个账号触发 SafeGuard 的次数：解开、清理以后的样子（n 是今天、本周、本月、一共，kinds 是 [编号, 说法, 几次]；没触发过、旧版的宿主不给是 null）
func safeguardJSON(_ g: AccountSafeguard?) -> Any {
    guard let g else { return NSNull() }
    return ["n": [g.counts.today, g.counts.week, g.counts.month, g.counts.total], "last": g.lastEpoch ?? NSNull(),
            "kinds": g.kinds.map { [$0.code, $0.text, $0.count] as [Any] }, "until": g.untilEpoch ?? NSNull(), "mins": g.minutes,
            "next": g.nextMinutes] as [String: Any]
}

/// 触发 SafeGuard 的次数，整机的那几样（ends 是今天、这一周、这个月到什么时候；旧版的宿主不给是 null）
func hostSafeguardJSON(_ g: HostSafeguard?) -> Any {
    guard let g else { return NSNull() }
    return ["on": g.on, "warn": g.warn, "since": g.sinceEpoch ?? NSNull(),
            "ends": [g.dayEndsEpoch ?? NSNull(), g.weekEndsEpoch ?? NSNull(), g.monthEndsEpoch ?? NSNull()] as [Any], "none": g.unattributed] as [String: Any]
}

/// 那台电脑的并行评审请哪个账号：解开、清理以后的样子（[状态, 工具, 账号的编号]；旧版的宿主不给是 null）
func reviewerJSON(_ r: HostReviewer?) -> Any {
    switch r {
    case nil: return NSNull()
    case .off: return ["off", NSNull(), NSNull()] as [Any]
    case .account(let tool, let id): return ["account", tool, id] as [Any]
    case .hidden(let tool): return ["hidden", tool, NSNull()] as [Any]
    case .gone(let tool): return ["gone", tool, NSNull()] as [Any]
    }
}

/// 三种工具的会话各请谁（宿主的 reviewers）：{被评审的工具: {"reviewer": reviewerJSON, "knobs": knobsJSON}}；旧版的宿主不给是 null
func reviewersJSON(_ l: [HostToolReviewer]) -> Any {
    guard !l.isEmpty else { return NSNull() }
    return Dictionary(uniqueKeysWithValues: l.map { ($0.tool, ["reviewer": reviewerJSON($0.reviewer), "knobs": knobsJSON($0.knobs)] as [String: Any]) })
}

/// 评审用的模型、思考强度、快速模式，默认的，能选的：解开、清理以后的样子（没有的是 null）
func knobsJSON(_ k: HostReviewerKnobs?) -> Any {
    guard let k else { return NSNull() }
    let one = { (x: ReviewerKnobs) in [x.model ?? NSNull(), x.effort ?? NSNull(), x.fast] as [Any] }
    return ["now": one(k.now), "default": one(k.usual), "models": k.models, "efforts": k.efforts, "fast": k.hasFast] as [String: Any]
}

/// 评过的一个会话：解开、清理以后的样子（[账号编号, 名字, 内容简介, 目录, 时间, [评审…], 会话的工具, 怎么续接]；评审是 [工具, 账号编号, 名字, 模型, 思考强度,
/// 快速模式, 几次, 几次有问题, [[时间, 结果, 确凿, 待核实]…]]）
func reviewedJSON(_ r: HostReview) -> [Any] {
    [r.account ?? NSNull(), r.name ?? NSNull(), r.topic ?? NSNull(), r.dir ?? NSNull(), r.atEpoch, r.by.map { t in
        [t.tool, t.account ?? NSNull(), t.name ?? NSNull(), t.model ?? NSNull(), t.effort ?? NSNull(), t.fast, t.count, t.found,
         t.rounds.map { [$0.atEpoch, $0.result.rawValue, $0.confirmed, $0.suspects] as [Any] }] as [Any]
    }, r.tool, resumeJSON(r.resume)]
}

/// 并行评审等着定交不交的意见（REVIEW 帧、会话的说明里的 review）：解开、清理以后的样子（没有是 null）
func waitingJSON(_ r: Review?) -> Any {
    guard let r else { return NSNull() }
    var j: [String: Any] = ["to": r.to, "n": r.n, "items": r.items.map { ["id": $0.id, "text": $0.text] as [String: Any] }]
    if let by = r.by { j["by"] = by }
    return j
}

/// 那台电脑上一边的代理中转：解开、清理以后的样子（中转是 [代号, 名字, 走不走 Cloudflare, 几个优选 IP, 什么时候定的, 是不是测速挑的]）
func relayJSON(_ r: HostRelay) -> [String: Any] {
    ["w": r.place.rawValue, "use": r.use, "relays": r.hops.map { [$0.id, $0.name, $0.cf, $0.ips, $0.at ?? NSNull(), $0.tested] as [Any] },
     "nodes": r.nodes, "count": r.count, "wait": r.waiting, "away": r.away, "away_count": r.awayCount, "away_by": r.awayBy ?? NSNull()]
}

/// 账号上次模型检测的结论：读成模型以后的样子（每个系列是 [系列, 叫法, 结论, 照着说的结论, 有效, 问了, 像什么, 把握, 最像的, 只供参考, 说明,
/// 比例, 阈值, 百分之几]；没检测过是 null）
func fingerprintJSON(_ f: AccountFingerprint?) -> Any {
    guard let f else { return NSNull() }
    return ["at": f.checkedEpoch ?? NSNull(), "data": f.dataDate ?? NSNull(), "alarming": f.alarming, "by": f.by ?? NSNull(), "auto": f.auto,
            "next": f.nextEpoch ?? NSNull(),
            "models": f.models.map { m -> [Any] in
                [m.series, m.label, m.verdict, m.shownVerdict, m.valid, m.asked, m.like ?? NSNull(), m.confidence ?? NSNull(), m.top ?? NSNull(),
                 m.tentative, m.note ?? NSNull(), m.share ?? NSNull(), m.threshold ?? NSNull(), m.sharePercent ?? NSNull()]
            }] as [String: Any]
}

/// 正在检测这个账号：解开、清理以后的样子（没在检测是 null）
func busyJSON(_ b: AccountFingerprintBusy?) -> Any {
    b.map { ["by": $0.by, "since": $0.since ?? NSNull(), "here": $0.here, "queued": $0.queued, "wait_by": $0.waitBy ?? NSNull()] as [String: Any] } ?? NSNull()
}

/// 账号浏览器的资料：解开、清理以后的样子（不给是 null；pick 是 [机型, 系统, 是不是 Team 定的那一份]，ker 是 [版本, 跟不跟着自动更新, 更新的一版]，sync 是
/// [自动同步开没开, 上次为什么没存上]，owner 是电脑给不给它备份，备份是 [编号, 时间, 大小, 为什么]，最新的在前）
func browserJSON(_ b: AccountBrowser?) -> Any {
    b.map { b -> [String: Any] in
        ["id": b.id ?? NSNull(), "need": b.need ?? NSNull(), "chrome": b.chrome, "hw": b.hardware ?? NSNull(), "real": b.real, "cfg": b.config ?? NSNull(), "rev": b.revision ?? NSNull(),
         "hwt": b.teamHardware ?? NSNull(), "own": b.ownKept,
         "pick": b.pick.map { [$0.model ?? NSNull(), $0.os ?? NSNull(), $0.team] as [Any] } ?? NSNull(),
         "ker": b.kernel.map { [$0.version, $0.auto, $0.newer ?? NSNull()] as [Any] } ?? NSNull(),
         "sync": b.sync.map { [$0.on, $0.why ?? NSNull()] as [Any] } ?? NSNull(), "owner": b.backsUp, "made": b.createdEpoch ?? NSNull(), "dev": b.device ?? NSNull(),
         "from": b.from.map { ["dev": $0.device ?? NSNull(), "made": $0.madeEpoch ?? NSNull(), "at": $0.atEpoch ?? NSNull()] as [String: Any] } ?? NSNull(),
         "used": b.used, "keep": b.keep, "backups": b.backups.map { [$0.id, $0.atEpoch, $0.size, $0.auto ?? NSNull()] as [Any] }]
    } ?? NSNull()
}

/// 能给账号的浏览器指定的机型和系统：解开、清理以后的样子（机型是 [编号, 名字, 从第几个系统起]，host 是那台电脑的真实硬件，读不出、旧版的宿主是 null；
/// 没有账号能指定、旧版的宿主不给是 null）
func macsJSON(_ m: HostMacs?) -> Any {
    m.map { ["models": $0.models.map { [$0.id, $0.name, $0.from] as [Any] }, "systems": $0.systems, "host": $0.host ?? NSNull()] as [String: Any] } ?? NSNull()
}

/// 那台电脑上模型检测的阈值：解开、清理以后的样子（旧版的宿主不给是 null）
func thresholdJSON(_ t: HostFpThreshold?) -> Any {
    t.map { ["default": $0.defaultValue, "choices": $0.choices, "tools": $0.tools] as [String: Any] } ?? NSNull()
}

func accountRiskJSON(_ r: AccountRisk?) -> Any {
    guard let r else { return NSNull() }
    return [
        "score": r.score, "level": r.level.rawValue, "banned": r.banned, "hard": r.hardConflict,
        "cluster": r.highCluster, "max_link": r.maxLinkPct, "glance": r.glance,
        "suspect": r.suspect.map { ["code": $0.code, "detail": $0.detail, "at": $0.atEpoch ?? NSNull()] as [String: Any] } ?? NSNull(),
        "factors": r.factors.map { ["code": $0.code, "cat": $0.category, "pts": $0.points, "hard": $0.hard, "title": $0.title, "advice": $0.advice] as [String: Any] },
        "linked": r.linked.map { ["name": $0.name, "pct": $0.pct, "high": $0.high, "summary": $0.summary] as [String: Any] },
    ] as [String: Any]
}

func riskSettingsJSON(_ r: HostRiskSettings?) -> Any {
    guard let r else { return NSNull() }
    var out: [String: Any] = ["intercept": [r.intercept.value, r.intercept.defaultValue] as [Any]]
    for (k, item) in r.items {
        out[k] = [item.value, item.defaultValue, item.max, item.choices] as [Any]
    }
    for (k, item) in r.watch {
        out[k] = [item.value, item.defaultValue] as [Any]
    }
    if let g = r.safeguard { out["safeguard"] = [g.value, g.defaultValue] as [Any] }
    return out
}

func hostRiskJSON(_ r: HostRisk?) -> Any {
    guard let r else { return NSNull() }
    var tools: [String: Any] = [:]
    for (t, rep) in r.tools {
        tools[t] = [
            "custom": rep.customItems,
            "edges": rep.edges.map { e -> [String: Any] in
                ["a": e.a, "b": e.b, "a_name": e.aName, "b_name": e.bName, "pct": e.pct, "high": e.high,
                 "reasons": e.reasons.map { ["code": $0.code, "pct": $0.pct, "text": $0.text] as [String: Any] }]
            },
            "clusters": rep.clusters.map { ["ids": $0.ids, "names": $0.names] as [String: Any] },
            "tombstones": rep.tombstones.map { tb -> [String: Any] in
                ["id": tb.id, "hint": tb.hint, "by": tb.by, "exits": tb.exitsCount, "repos": tb.reposCount,
                 "banned": tb.bannedEpoch ?? NSNull(), "expires": tb.expiresEpoch ?? NSNull()]
            },
            "muted": rep.mutedRepos.map { ["repo": $0.repo, "label": $0.label, "at": $0.atEpoch ?? NSNull()] as [String: Any] },
        ] as [String: Any]
    }
    return ["tools": tools] as [String: Any]
}

/// 那台电脑上的 Claude 墓碑：解开、清理以后的样子（旧版的宿主、没有 Claude 账号的不给是 null）
func hostCemeteryJSON(_ cm: HostCemetery?) -> Any {
    guard let cm else { return NSNull() }
    let gone = { (t: HostCemetery.TombItem) -> [String: Any] in
        ["id": t.id, "tomb_id": t.tombstoneID ?? NSNull(), "status": t.status, "reason": t.reason, "name": t.name, "plan": t.plan,
         "plan_tier": t.planTier, "plan_group": t.planGroup, "plan_marked": t.planMarked, "source": t.source, "node": t.node, "born": t.bornEpoch ?? NSNull(), "end": t.endEpoch ?? NSNull(), "life": t.lifespanSecs ?? NSNull(),
         "early": t.under48h, "cents": t.cents, "reqs": t.requests, "protected": t.protected, "team": t.team?.rawValue ?? NSNull()]
    }
    let stats = { (s: HostCemetery.Stats) -> [String: Any] in
        ["total": s.totalAccounts, "active_n": s.activeAccounts, "banned_n": s.bannedAccounts, "retired_n": s.retiredAccounts,
         "unknown_n": s.unknownAccounts, "early_n": s.earlyAccounts, "early_pct": s.earlyPct ?? NSNull(),
         "s48h": s.survival48hPct ?? NSNull(), "s7d": s.survival7dPct ?? NSNull(), "s14d": s.survival14dPct ?? NSNull(),
         "s30d": s.survival30dPct ?? NSNull(), "median": s.medianLifespanSecs ?? NSNull(), "shortest": s.shortestLifespanSecs ?? NSNull(),
         "longest": s.longestLifespanSecs ?? NSNull(), "cents": s.bannedCents ?? NSNull(), "avg_cents": s.bannedAverageCents ?? NSNull(),
         "reqs": s.bannedRequests ?? NSNull(), "curve": s.curve.map { [$0.secs, $0.pct] }]
    }
    let groups = { (gs: [HostCemetery.Group]) in gs.map { g in stats(g.stats).merging(["id": g.id, "label": g.label]) { $1 } } }
    let rest: [String: Any] = [
        "buckets": cm.buckets.map { ["id": $0.id, "label": $0.label, "banned": $0.banned, "active": $0.active] as [String: Any] },
        "plans": groups(cm.plans), "sources": groups(cm.sources),
        "active": cm.active.map { a -> [String: Any] in
            ["id": a.id, "name": a.name, "plan": a.plan, "plan_tier": a.planTier, "plan_group": a.planGroup, "plan_marked": a.planMarked, "source": a.source,
             "node": a.node, "born": a.bornEpoch ?? NSNull(), "early": a.under48h, "cents": a.cents, "reqs": a.requests]
        },
        "tombs": cm.tombs.map(gone), "retired": cm.retired.map(gone),
    ]
    return stats(cm.stats).merging(rest) { $1 }
}

/// 那台电脑上官方账号的会话限制：解开、清理以后的样子（每一项 [现在的, 默认的, 最大的, 能选的, 窗口]；旧版的宿主不给是 null）
func limitsJSON(_ l: HostSessionLimits?) -> Any {
    guard let l else { return NSNull() }
    var out: [String: Any] = [:]
    for (k, i) in l.items {
        out[k] = [i.value, i.defaultValue, i.max, i.choices, i.window ?? NSNull()] as [Any]
    }
    return out
}

/// 那台电脑上 Codex 的自动审查按哪个模型折算：解开、清理以后的样子（旧版的宿主不给是 null）
func reviewJSON(_ r: HostCostReview?) -> Any {
    r.map { r -> [String: Any] in
        ["model": r.model, "as": r.pricedAs, "default": r.defaultModel, "choices": r.choices.map { ["id": $0.id, "name": $0.name] }]
    } ?? NSNull()
}

/// 一个账号的出口检测：解开、清理以后的样子，再加上 App 照它算的那几样（current、exit_bad、leak：AccountMood 用的）
func netJSON(_ n: AccountNet?) -> Any {
    guard let n else { return NSNull() }
    return ["checked": n.checked, "result": n.result, "region": n.region ?? NSNull(), "trust": n.trust ?? NSNull(), "trust_label": n.trustLabel ?? NSNull(),
            "dns": n.dns ?? NSNull(), "webrtc": n.webrtc ?? NSNull(), "stale": n.stale, "applies": n.applies, "at": n.checkedEpoch ?? NSNull(),
            "launch": n.atLaunch, "why": n.why ?? NSNull(), "current": n.current != nil, "exit_bad": n.exitBad, "leak": n.hasLeak] as [String: Any]
}

var args = Array(CommandLine.arguments.dropFirst())
var store = "", name = "iPhone"
while args.count >= 2, args[0].hasPrefix("--") {
    if args[0] == "--store" { store = args[1] } else if args[0] == "--name" { name = args[1] }
    args.removeFirst(2)
}
guard !store.isEmpty, let cmd = args.first else {
    say("用法：ccaguest --store 目录 [--name 名字] pair|list|attach|launch|manage|unpair|push-set|push-open …")
    exit(64)
}
let client = RemoteClient(store: DirStore(URL(fileURLWithPath: store)), deviceName: name)

/// list 里一台机器的启动器：解开、清理以后的样子（测试照它核对）
func launcherJSON(_ l: HostLauncher) -> [String: Any] {
    let t: [[String: Any]] = l.info.templates.map { x in
        ["i": x.id, "h": x.digest, "n": x.name, "k": x.tool, "a": x.account, "aid": x.aid, "d": x.dir, "x": x.args, "l": x.line,
         "mo": x.model, "ef": x.effort, "fa": x.fast.map { $0 as Any } ?? NSNull(), "sw": x.swarm.map(swarmJSON) ?? NSNull(), "p": x.pick]
    }
    let accounts: Any = l.info.accounts.map { list in
        list.map { a -> [String: Any] in ["i": a.id, "k": a.tool, "n": a.name, "aid": a.aid] }
    } ?? NSNull()
    return ["sid": l.sid, "online": l.online, "busy": l.busy, "machine": l.info.machine, "more": l.info.more, "t": t, "accounts": accounts,
            "rv": l.info.reviews.map { $0 as Any } ?? NSNull(), "launch": l.info.canLaunch, "m": l.info.canManage, "rs": l.info.canResume]
}

/// 模板的「协作」：照说明里的样子（m、a 里的 k、n）
func swarmJSON(_ s: LaunchSwarm) -> [String: Any] {
    ["m": s.max, "a": s.accounts.map { ["k": $0.tool, "n": $0.name] }]
}

/// 会话在哪一次协作里、队员这一轮怎么样了：照说明里的样子（role 是 lead、worker，名字只有队员有；turn 的 code 没有是 null）
func swarmTagJSON(_ t: SwarmTag?) -> Any {
    guard let t else { return NSNull() }
    return t.worker ? ["id": t.id, "role": "worker", "name": t.name] : ["id": t.id, "role": "lead", "board": t.board]
}

/// 看板上的一条：读成模型以后的样子（要的是这一条时带着 full_text）
func boardEntryJSON(_ e: BoardEntry) -> [String: Any] {
    var j: [String: Any] = ["n": e.n, "at": e.at, "by": e.by, "tool": e.tool, "model": e.model, "kind": e.kind.rawValue, "to": e.to,
                            "text": e.text, "full": e.full, "who": e.who]
    if let t = e.fullText { j["full_text"] = t }
    return j
}

/// 一个共享（SessionShare）读成模型以后的样子
func shareJSON(_ s: SessionShare) -> [String: Any] {
    ["id": s.id, "outside": s.outside, "name": s.name, "control": s.control, "waiting": s.waiting, "until": s.until ?? NSNull(),
     "watching": s.watching, "member": s.member ?? NSNull()]
}

/// 一个定时任务、一次运行、一个现成的任务、挑账号时的一个（Schedule.swift）读成模型以后的样子
func scheduleTaskJSON(_ t: ScheduleTask) -> [String: Any] {
    let pick: Any = t.pick.map { ["account": $0.account ?? NSNull(), "name": $0.name ?? NSNull(), "plan": $0.plan ?? NSNull(), "why": $0.why ?? NSNull(),
                                  "none": $0.none ?? NSNull(), "hidden": $0.hidden] as [String: Any] } ?? NSNull()
    let retry: Any = t.retry.map { ["at": $0.atEpoch ?? NSNull(), "code": $0.code ?? NSNull(), "text": $0.text ?? NSNull()] as [String: Any] } ?? NSNull()
    let what: [String: Any] = ["id": t.id, "name": t.name, "preset": t.preset ?? NSNull(), "prompt": t.prompt, "template": t.template, "template_name": t.templateName ?? NSNull(),
                               "tool": t.tool ?? NSNull(), "dir": t.dir ?? NSNull()]
    let how: [String: Any] = ["days": t.when.days, "times": t.when.times, "weeks": t.when.weeks, "when": t.whenText, "fixed": t.fixed, "account": t.account ?? NSNull(),
                              "account_name": t.accountName ?? NSNull(), "pick": pick, "branch": t.branch]
    return what.merging(how) { $1 }.merging(["on": t.on, "by": t.by ?? NSNull(), "next": t.nextEpoch ?? NSNull(), "retry": retry, "problem": t.problem ?? NSNull(),
                                             "problem_text": t.problemText ?? NSNull()]) { $1 }
}

func scheduleRunJSON(_ r: ScheduleRun) -> [String: Any] {
    let what: [String: Any] = ["id": r.id, "task": r.task, "name": r.name, "state": r.state.rawValue, "live": r.live, "manual": r.manual, "due": r.dueEpoch ?? NSNull(),
                               "at": r.atEpoch ?? NSNull(), "began": r.beganEpoch ?? NSNull(), "over": r.overEpoch ?? NSNull(), "code": r.code ?? NSNull(), "text": r.text ?? NSNull()]
    let who: [String: Any] = ["result": r.result, "tool": r.tool ?? NSNull(), "hidden": r.hidden, "account": r.account ?? NSNull(), "account_name": r.accountName ?? NSNull(),
                              "plan": r.plan ?? NSNull(), "why": r.why ?? NSNull(), "dir": r.dir ?? NSNull()]
    return what.merging(who) { $1 }.merging(["branch": r.branch ?? NSNull(), "onto": r.onto ?? NSNull(), "files": r.files, "fate": r.fate?.rawValue ?? NSNull(), "decide": r.decide,
                                             "said": r.said, "more": r.more, "sid": r.sid ?? NSNull(), "resume": resumeJSON(r.resume), "prompt": r.prompt ?? NSNull()]) { $1 }
}

func scheduleJSON(_ s: HostSchedule) -> [String: Any] {
    let presets = s.presets.map { p -> [String: Any] in
        ["id": p.id, "name": p.name, "about": p.about, "edits": p.edits, "days": p.when.days, "times": p.when.times, "weeks": p.when.weeks, "when": p.whenText,
         "prompts": p.prompts, "needs": p.needs ?? NSNull()]
    }
    return ["digest": s.digest, "can_add": s.canAdd, "more": s.more, "tasks": s.tasks.map(scheduleTaskJSON), "runs": s.runs.map(scheduleRunJSON), "presets": presets]
}

func turnJSON(_ t: SwarmTurn?) -> Any {
    guard let t else { return NSNull() }
    return ["state": t.state.rawValue, "at": t.at, "limit": t.limit, "code": t.code.map { $0 as Any } ?? NSNull()]
}

/// --size 列x行（没有、不对是 80x24）
func sizeArg(_ args: [String]) -> (Int, Int) {
    guard let i = args.firstIndex(of: "--size"), i + 1 < args.count else { return (80, 24) }
    let p = args[i + 1].split(separator: "x").compactMap { Int($0) }
    return p.count == 2 ? (p[0], p[1]) : (80, 24)
}

func finish(_ code: Int32) -> Never {
    fflush(stdout)
    exit(code)
}

switch cmd {
case "pair":
    guard args.count == 2, let inv = PairInvite(args[1]) else {
        print("fail link")
        finish(1)
    }
    Task {
        do {
            let peer = try await client.pair(inv)
            print(peer.share.map { "share \(peer.pid) \($0.sid) \(peer.name)" } ?? "peer \(peer.pid) \(peer.name)")
            finish(0)
        } catch {
            print("fail \((error as? RemoteFailure)?.code ?? "error")")
            finish(1)
        }
    }
case "list":
    Task {
        let now = Date().timeIntervalSince1970
        for row in await client.list() {
            let share: Any = row.peer.share.map { ["sid": $0.sid, "left": Int(($0.until - now).rounded())] as [String: Any] } ?? NSNull()
            let base: [String: Any] = ["pid": row.peer.pid, "peer": row.peer.name, "gone": row.gone, "failure": row.failure?.code ?? NSNull(),
                                       "share": share]
            let head = base.merging(["served": row.statusServed, "status": row.status.map { statusJSON($0, now: now) } ?? NSNull(),
                                     "launcher": row.launcher.map(launcherJSON) ?? NSNull()]) { $1 }
            print(String(decoding: try! JSONSerialization.data(withJSONObject: head, options: [.sortedKeys]), as: UTF8.self))
            for s in row.sessions {
                let j = base.merging(["sid": s.sid, "machine": s.info.machine, "tool": s.info.tool, "name": s.info.name, "cwd": s.info.cwd,
                                      "online": s.online, "busy": s.busy, "view": s.info.viewOnly, "viewers": s.viewers, "aid": s.info.aid,
                                      "end": s.info.canEnd, "topic": s.info.topic, "alias": s.info.alias, "rename": s.info.canRename,
                                      "image": s.info.canImage, "lan": s.info.lan, "swarm": swarmTagJSON(s.info.swarm), "turn": turnJSON(s.info.turn),
                                      "review": waitingJSON(s.info.review), "can_share": s.info.canShare, "shared": s.info.shared]) { $1 }
                print(String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
            }
        }
        finish(0)
    }
case "unpair":
    guard args.count == 2, let peer = (client.peers() + client.shares()).first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    Task {
        print(await client.unpair(peer) ? "unpaired" : "told-no")
        finish(0)
    }
case "paths":
    for s in client.servers() {
        let p = client.paths(on: s)
        let j: [String: Any] = ["server": s.url, "entries": p.entries, "api": p.api ?? NSNull(), "relay": p.relay ?? NSNull()]
        print(String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
    }
    finish(0)
case "push-set":
    let usage = args.last == "--usage"
    if usage { args.removeLast() }
    guard args.count == 3 || (args.count == 5 && args[3] == "--only") else {
        print("fail usage")
        finish(1)
    }
    let sids: [String]? = args.count == 5 ? args[4].split(separator: ",").map(String.init) : nil
    Task {
        var all = true
        for s in client.servers() {
            switch await client.pushSet(on: s, token: args[1], env: args[2], sids: sids, usage: usage ? true : nil) {
            case .ok(let filtered, let usageOK):
                print("push \(s.url) ok" + (sids == nil ? "" : filtered ? " only" : " all") + (usage ? usageOK ? " usage" : " no-usage" : ""))
            case .failed(let f):
                print("push \(s.url) fail \(f.code)")
                all = false
            }
        }
        finish(all ? 0 : 1)
    }
case "push-open":
    guard args.count == 2, let raw = FileManager.default.contents(atPath: args[1]),
          let info = (try? JSONSerialization.jsonObject(with: raw)) as? [String: Any]
    else {
        print("fail usage")
        finish(1)
    }
    guard let n = openPushed(info, keys: client.noteKeys()), let card = NoteCard(n) else {
        print("fail")
        finish(1)
    }
    var j: [String: Any] = ["pid": n.pid, "machine": n.machine, "id": n.id, "sid": n.sid, "at": n.at, "title": n.title,
                            "subtitle": n.subtitle, "body": n.body, "card": [card.title, card.subtitle, card.body], "sound": card.sound.rawValue]
    if let u = n.usage {
        j["usage"] = ["event": u.event.rawValue, "account": u.account, "aid": u.aid, "tool": u.tool, "name": u.name, "window": u.slot.rawValue,
                      "resets_epoch": u.resetsEpoch ?? NSNull()] as [String: Any]
    }
    if let g = n.safeguard {
        j["safeguard"] = ["account": g.account, "aid": g.aid, "tool": g.tool, "name": g.name, "today": g.today, "until_epoch": g.untilEpoch] as [String: Any]
    }
    print(String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
    finish(0)
case "attach":
    guard args.count >= 3, let peer = (client.peers() + client.shares()).first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    // --review 只认 pass、decline、new
    if let i = args.firstIndex(of: "--review"), !(i + 1 < args.count && ["pass", "decline", "new"].contains(args[i + 1])) {
        print("fail usage")
        finish(1)
    }
    let (cols, rows) = sizeArg(args)
    let att = Attachment(client: client, peer: peer, sid: args[2], cols: cols, rows: rows, readOnly: args.contains("--view"),
                         fresh: args.contains("--fresh"))
    att.onOutput = { b in
        FileHandle.standardOutput.write(Data(b))
    }
    att.onSize = { c, r in say("size \(c) \(r)") }
    att.onTopic = { say("topic \($0)") }
    if args.contains("--fill") { att.fill(true) }
    att.onExit = { say("exit \($0)") }
    att.onPasted = { say("pasted \($0.rawValue)") }
    att.onNote = { n in
        var j = ["title": n.title, "subtitle": n.subtitle, "body": n.body]
        if !n.id.isEmpty { j["id"] = n.id }
        say("note " + String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
    }
    // --review pass|decline [--ids 3,4]：定交不交（带了 --ids 的接上就送，不然等头一次收到等着的意见）；--review new：接上就请评审从头开始
    let decide = args.firstIndex(of: "--review").flatMap { i in i + 1 < args.count ? args[i + 1] : nil }
    let decideIDs = args.firstIndex(of: "--ids").flatMap { i in i + 1 < args.count ? args[i + 1] : nil }
        .map { $0.split(separator: ",").compactMap { Int($0) } }
    var decided = false
    func decideReview(_ ids: [Int]) {
        guard let decide, !decided else { return }
        decided = true
        if decide == "new" {
            att.restartReview { say("reviewed \($0.rawValue)") }
        } else {
            att.decideReview(send: decide == "pass", ids: ids) { say("reviewed \($0.rawValue)") }
        }
    }
    att.onReview = { r in
        let j = waitingJSON(r)
        say("review " + (r == nil ? "null" : String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self)))
        if let r, r.pending, decideIDs == nil, decide != "new" { decideReview(r.ids) }
    }
    // --image：要贴的图片（stdin 头一块送出去以后贴）
    var image: Bytes? = args.firstIndex(of: "--image").flatMap { i in
        i + 1 < args.count ? FileManager.default.contents(atPath: args[i + 1]).map { Bytes($0) } ?? [] : nil
    }
    var reading = false
    att.onState = { st in
        switch st {
        case .open:
            say("state open")
            if att.direct { say("direct") }
            guard !reading else { return }
            reading = true
            if args.contains("--end") { say(att.end() ? "end sent" : "end not_sent") }
            if let decideIDs { decideReview(decideIDs) } else if decide == "new" { decideReview([]) }
            // 敲的键：stdin 读到什么送什么，读到头就断开
            Thread.detachNewThread {
                while true {
                    let d = FileHandle.standardInput.availableData
                    if d.isEmpty { break }
                    DispatchQueue.main.async {
                        _ = att.input(Bytes(d))
                        if let img = image {
                            image = nil
                            say(att.pasteImage(img).map { "image not_sent \($0.rawValue)" } ?? "image sent")
                        }
                    }
                }
                DispatchQueue.main.async { att.detach() }
            }
        case .connecting:
            say("state connecting")
        case .retrying:
            say("state retrying")
        case .closed(let why):
            say("closed \(why)")
            finish(why == "detached" || why == "ended" ? 0 : 1)
        }
    }
    if args.contains("--lan") {
        Task {
            _ = await client.list()
            att.start()
        }
    } else {
        att.start()
    }
case "rename":
    guard args.count == 4, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail usage")
        finish(1)
    }
    Task {
        switch await client.rename(peer, sid: args[2], alias: args[3]) {
        case .done(let alias):
            print("renamed \(alias)")
            finish(0)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
case "launch", "resume":
    guard args.count >= 3, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    let (cols, rows) = sizeArg(args)
    let line = args.firstIndex(of: "--line").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
    let account = args.firstIndex(of: "--account").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
    let grant = args.firstIndex(of: "--grant").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
    let dir = args.firstIndex(of: "--dir").flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil }
    Task {
        guard let l = await client.list().first(where: { $0.peer.pid == peer.pid })?.launcher else {
            print("fail no_launcher")
            finish(1)
        }
        let review = args.contains("--review")
        let got: LaunchResult
        if cmd == "resume" {
            got = await client.resume(peer, launcher: l.sid, session: args[2], cols: cols, rows: rows, account: account, review: review, grant: grant)
        } else {
            guard let t = l.info.templates.first(where: { $0.id == args[2] }) else {
                print("fail no_template")
                finish(1)
            }
            got = await client.launch(peer, launcher: l.sid, template: t, cols: cols, rows: rows, line: line, account: account, dir: dir,
                                      review: review, grant: grant)
        }
        switch got {
        case .launched(let sid):
            print("launched \(sid)")
            finish(0)
        case .riskConfirm(let p):
            let cs = p.choices.map { "\($0.grant)=\($0.label)" }.joined(separator: ",")
            print("risk_confirm \(p.scope)\t\(p.title)\t\(p.text)\t\(p.how)\t\(cs)")
            finish(2)
        case .refused(let code, let text):
            print("refused \(code) \(text)")
            finish(1)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
case "projects":
    guard args.count == 2, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    Task {
        guard let l = await client.list().first(where: { $0.peer.pid == peer.pid })?.launcher else {
            print("fail no_launcher")
            finish(1)
        }
        switch await client.projects(peer, launcher: l.sid) {
        case .listed(let p):
            let j: [String: Any] = ["roots": p.roots, "dirs": p.dirs, "recent": p.recent, "more": p.more, "part": p.partial]
            print(String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
            finish(0)
        case .refused(let code, let text):
            print("refused \(code) \(text)")
            finish(1)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
case "manage":
    // manage 配对编号 usage [--tool 工具] [--account 编号] | cost | remote on|off | inline on|off | lan on|off | cost_line on|off | cost_review 模型 | rename 编号 别名 | team_alias 编号 Team 的编号 |
    //   team_alias_all [--team Team 的编号] [--scope 单子的编号] | reorder 工具 编号… | reset 编号 [--granted] | exit_tz 编号 on|off | fingerprint 编号 |
    //   fp_threshold 工具 百分比 | session_limit 项 数 | reviewer 编号|off [--tool codex|agy] [--model 模型|default | --effort 强度|default | --fast on|off|default] |
    //   team_rm 编号 [--granted] | team_keep 编号 | team_park 编号 | browser_backup 编号 |
    //   browser_restore 编号 备份的编号 [--granted] | browser_config 编号 team|own|set [机型 系统] [--granted] |
    //   browser_kernel 编号 on|off | browser_sync [编号] on|off | browser_backup_all | browser_sync_now [编号] |
    //   relay router|local 代号|direct | relay_prefer router|local | relay_speed router|local 代号 |
    //   relay_ip router|local 代号 [IP…] | relay_test router|local | risk_set 工具|intercept|safeguard on|off | risk_set 项 数 | risk_set default
    // 远程管理（Manage.swift）：进那台机器的启动器、说做哪一样、等它回话。说：done [cca 说的那句]、pending、
    // consent 项<TAB>标题<TAB>问题<TAB>说明[<TAB>范围]（退出码 2）、refused 原因码 原因、fail 原因
    guard args.count >= 3, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    let rest = Array(args[3...])
    let opt = { (k: String) -> String? in rest.firstIndex(of: k).flatMap { $0 + 1 < rest.count ? rest[$0 + 1] : nil } }
    var op: ManageOp?
    switch args[2] {
    case "usage": op = .usage(tool: opt("--tool"), account: opt("--account"))
    case "cost": op = .cost
    case "remote": op = rest.first.map { .remote(on: $0 == "on") }
    case "inline": op = rest.first.map { .inline(on: $0 == "on") }
    case "lan": op = rest.first.map { .lan(on: $0 == "on") }
    case "cost_line": op = rest.first.map { .costLine(on: $0 == "on") }
    case "cost_review": op = rest.first.map { .costReview(model: $0) }
    case "rename": op = rest.count >= 2 ? .rename(account: rest[0], alias: rest[1]) : nil
    case "team_alias": op = rest.count >= 2 ? .teamAlias(account: rest[0], team: rest[1]) : nil
    case "team_alias_all": op = .teamAliasAll(team: opt("--team"), scope: opt("--scope"))
    case "reorder": op = rest.count >= 2 ? .reorder(tool: rest[0], order: Array(rest[1...])) : nil
    case "reset": op = rest.first.map { .reset(account: $0, granted: rest.contains("--granted")) }
    case "exit_tz": op = rest.count >= 2 && ["on", "off"].contains(rest[1]) ? .exitTz(account: rest[0], on: rest[1] == "on") : nil
    case "team_rm": op = rest.first.map { .teamDropped(account: $0, choice: .delete(granted: rest.contains("--granted"))) }
    case "team_keep": op = rest.first.map { .teamDropped(account: $0, choice: .keep) }
    case "team_park": op = rest.first.map { .teamDropped(account: $0, choice: .park) }
    case "fingerprint": op = rest.first.map { .fingerprint(account: $0) }
    case "fp_threshold": op = rest.count >= 2 ? Int(rest[1]).map { .fpThreshold(tool: rest[0], percent: $0) } : nil
    case "session_limit": op = rest.count >= 2 ? Int(rest[1]).map { .sessionLimit(key: rest[0], value: $0) } : nil
    case "reviewer":
        let usual = { (s: String) -> String? in s == "default" ? nil : s }
        let knob: ReviewerKnob? = opt("--model").map { .model(usual($0)) } ?? opt("--effort").map { .effort(usual($0)) }
            ?? opt("--fast").map { .fast(usual($0).map { $0 == "on" }) }
        // --tool：哪种工具的会话（不写是 Claude Code 的，MANAGE 里不带 t）
        let tool = opt("--tool") ?? "claude"
        op = rest.first.map { a in knob.map { .reviewerKnob(account: a, $0, tool: tool) } ?? .reviewer(account: a == "off" ? nil : a, tool: tool) }
    case "browser_backup": op = rest.first.map { .browserBackup(account: $0) }
    case "browser_restore": op = rest.count >= 2 ? .browserRestore(account: rest[0], backup: rest[1], granted: rest.contains("--granted")) : nil
    case "browser_config":
        let ok = rest.contains("--granted")
        if rest.count >= 3, rest[1] == "set", rest[2] == HostMacs.hostID {
            // 用那台电脑的真实硬件：不带系统（写了的照样交给 CcaRemoteKit，它不发）
            op = .browserPick(account: rest[0], model: rest[2], os: rest.count >= 4 && rest[3] != "--granted" ? rest[3] : "", granted: ok)
        } else if rest.count >= 4, rest[1] == "set" {
            op = .browserPick(account: rest[0], model: rest[2], os: rest[3], granted: ok)
        } else {
            op = rest.count >= 2 && ["team", "own"].contains(rest[1]) ? .browserConfig(account: rest[0], team: rest[1] == "team", granted: ok) : nil
        }
    case "browser_kernel": op = rest.count >= 2 && ["on", "off"].contains(rest[1]) ? .browserKernel(account: rest[0], on: rest[1] == "on") : nil
    case "browser_sync": op = rest.last.flatMap { ["on", "off"].contains($0) ? $0 : nil }.map { .browserSync(account: rest.count >= 2 ? rest[0] : nil, on: $0 == "on") }
    case "browser_backup_all": op = .browserBackupAll
    case "browser_sync_now": op = .browserSyncNow(account: rest.first)
    case "relay": op = rest.count >= 2 ? HostRelay.Place(rawValue: rest[0]).map { .relayUse(place: $0, relay: rest[1]) } : nil
    case "relay_prefer": op = rest.first.flatMap { HostRelay.Place(rawValue: $0) }.map { .relayPrefer(place: $0) }
    case "relay_speed": op = rest.count >= 2 ? HostRelay.Place(rawValue: rest[0]).map { .relaySpeed(place: $0, relay: rest[1]) } : nil
    case "relay_ip": op = rest.count >= 2 ? HostRelay.Place(rawValue: rest[0]).map { .relayIPs(place: $0, relay: rest[1], ips: Array(rest[2...])) } : nil
    case "relay_test": op = rest.first.flatMap { HostRelay.Place(rawValue: $0) }.map { .relayTest(place: $0) }
    case "risk_set":
        if rest.first == "default" {
            op = .riskDefault
        } else if rest.count >= 2, rest[0] == "intercept", ["on", "off"].contains(rest[1]) {
            op = .riskIntercept(on: rest[1] == "on")
        } else if rest.count >= 2, rest[0] == "safeguard", ["on", "off"].contains(rest[1]) {
            op = .riskSafeguard(on: rest[1] == "on")
        } else if rest.count >= 2, HostRiskSettings.watchKeys.contains(rest[0]), ["on", "off"].contains(rest[1]) {
            op = .riskWatch(tool: rest[0], on: rest[1] == "on")
        } else if rest.count >= 2, let n = Int(rest[1]) {
            op = .riskKnob(key: rest[0], value: n)
        }
    case "risk_unmute":
        op = .riskUnmute(tool: opt("--tool"), repo: opt("--repo"))
    case "risk_ban":
        op = rest.first.map { .riskBan(account: $0) }
    case "risk_unban":
        if let t = opt("--tool"), let tb = opt("--tomb") {
            op = .riskUnbanTomb(tool: t, tomb: tb)
        } else {
            op = rest.first.map { .riskUnbanAccount(account: $0) }
        }
    case "risk_mark":
        op = rest.count >= 3 ? HostCemetery.MarkItem(rawValue: rest[1]).map { .riskMark(account: rest[0], item: $0, value: rest[2] == "default" ? "" : rest[2]) } : nil
    default: op = nil
    }
    guard let op else {
        say("用法：ccaguest manage 配对编号 usage|cost|remote|inline|lan|cost_line|cost_review|rename|team_alias|team_alias_all|reorder|reset|exit_tz|team_rm|team_keep|team_park|fingerprint|fp_threshold|session_limit|reviewer|browser_backup|browser_restore|browser_config|browser_kernel|browser_sync|browser_backup_all|browser_sync_now|relay|relay_prefer|relay_speed|relay_ip|relay_test …")
        exit(64)
    }
    Task {
        guard let l = await client.list().first(where: { $0.peer.pid == peer.pid })?.launcher else {
            print("fail no_launcher")
            finish(1)
        }
        switch await client.manage(peer, launcher: l.sid, op: op) {
        case .done(let text):
            print(text.isEmpty ? "done" : "done \(text)")
            finish(0)
        case .pending:
            print("pending")
            finish(0)
        case .consent(let item, let title, let question, let detail, let scope):
            print("consent \(item)\t\(title)\t\(question)\t\(detail)" + (scope.isEmpty ? "" : "\t\(scope)"))
            finish(2)
        case .refused(let code, let text):
            print("refused \(code) \(text)")
            finish(1)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
case "swarm":
    // swarm 配对编号 board 协作编号 [--since N] [--entry N] | route [--set 类 工具:模型,…] [--reset]
    // 多账号协作的看板、判别器的偏好表（Board.swift，RemoteClient.swarm）：进那台机器的启动器要、改，它自己答。说（一行）：
    // board {latest, more, entries: [条]}、entry {条, full_text}（条：n, at, by, tool, model, kind, to, text, full, who）、
    // route {custom, default_since, judge, kinds: [{kind, text, models: [工具:模型]}], choices: [{tool, model, label}]}，
    // refused 原因码 原因、fail 原因（退出码 1）。--set 后面不给模型是不排先后
    guard args.count >= 3, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    let rest = Array(args[3...])
    let opt = { (k: String) -> String? in rest.firstIndex(of: k).flatMap { $0 + 1 < rest.count ? rest[$0 + 1] : nil } }
    var op: ManageOp?
    switch args[2] {
    case "board":
        op = rest.first.map { .swarmBoard(swarm: $0, since: opt("--since").flatMap { Int($0) }, entry: opt("--entry").flatMap { Int($0) }) }
    case "route":
        if rest.contains("--reset") {
            op = .swarmRoute(.reset)
        } else if let i = rest.firstIndex(of: "--set"), i + 1 < rest.count {
            let models = i + 2 < rest.count ? rest[i + 2].split(separator: ",").map(String.init) : []
            op = .swarmRoute(.set(kind: rest[i + 1], models: models))
        } else {
            op = .swarmRoute(.show)
        }
    default: op = nil
    }
    guard let op else {
        say("用法：ccaguest swarm 配对编号 board 协作编号 [--since N] [--entry N] | route [--set 类 工具:模型,…] [--reset]")
        exit(64)
    }
    Task {
        guard let l = await client.list().first(where: { $0.peer.pid == peer.pid })?.launcher else {
            print("fail no_launcher")
            finish(1)
        }
        let line = { (head: String, j: [String: Any]) in
            print(head + " " + String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
        }
        switch await client.swarm(peer, launcher: l.sid, op: op) {
        case .board(let b):
            line("board", ["latest": b.latest, "more": b.more, "entries": b.entries.map(boardEntryJSON)])
            finish(0)
        case .entry(let e):
            line("entry", boardEntryJSON(e))
            finish(0)
        case .route(let r):
            line("route", ["custom": r.custom, "default_since": r.defaultSince ?? NSNull(), "judge": r.judge,
                           "kinds": r.kinds.map { ["kind": $0.kind, "text": $0.text, "models": $0.models.map(\.spec)] },
                           "choices": r.choices.map { ["tool": $0.tool, "model": $0.model, "label": $0.label] }])
            finish(0)
        case .refused(let code, let text):
            print("refused \(code) \(text)")
            finish(1)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
case "share":
    guard args.count >= 4, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    let ok = args.contains("--granted")
    let rest = Array(args[3...]).filter { !$0.hasPrefix("--") }
    var op: ManageOp?
    switch args[2] {
    case "list": op = .shareList(session: rest[0])
    case "to":
        op = rest.count == 3 ? ShareLife(rawValue: rest[2]).map {
            .share(session: rest[0], to: rest[1].split(separator: ",").map(String.init), control: args.contains("--control"), life: $0, granted: ok)
        } : nil
    case "link": op = rest.count == 2 ? ShareLife(rawValue: rest[1]).map { .shareLink(session: rest[0], life: $0, granted: ok) } : nil
    case "stop": op = .unshare(id: rest[0])
    default: op = nil
    }
    guard let op else {
        say("用法：ccaguest share 配对编号 list 会话编号 | to 会话编号 设备编号,… 多久 [--control] [--granted] | link 会话编号 多久 [--granted] | stop 共享编号")
        exit(64)
    }
    Task {
        guard let l = await client.list().first(where: { $0.peer.pid == peer.pid })?.launcher else {
            print("fail no_launcher")
            finish(1)
        }
        let line = { (head: String, j: [String: Any]) in
            print(head + " " + String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
        }
        switch await client.sharing(peer, launcher: l.sid, op: op) {
        case .list(let s):
            let members: Any = s.members.map { $0.map { ["id": $0.id, "name": $0.name, "seen_age": $0.seenAge ?? NSNull()] as [String: Any] } } ?? NSNull()
            line("list", ["team": s.team ?? NSNull(), "members": members, "more": s.more, "shares": s.shares.map(shareJSON), "error": s.error ?? NSNull()])
            finish(0)
        case .done(let text, let shares, let link):
            line("done", ["text": text, "shares": shares.map { $0.map(shareJSON) } ?? NSNull(),
                          "link": link.map { ["id": $0.id, "url": $0.url, "until": $0.until ?? NSNull()] as [String: Any] } ?? NSNull()])
            finish(0)
        case .pending:
            print("pending")
            finish(0)
        case .consent(let title, let question, let detail):
            print("consent \(title)\t\(question)\t\(detail)")
            finish(2)
        case .refused(let code, let text):
            print("refused \(code) \(text)")
            finish(1)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
case "schedule":
    guard args.count >= 3, let peer = client.peers().first(where: { $0.pid == args[1] }) else {
        print("fail no_peer")
        finish(1)
    }
    let rest = Array(args[3...])
    let opt = { (k: String) -> String? in rest.firstIndex(of: k).flatMap { $0 + 1 < rest.count ? rest[$0 + 1] : nil } }
    let when = opt("--at").map { at in
        ScheduleWhen(days: opt("--days")?.split(separator: ",").compactMap { Int($0) } ?? ScheduleWhen.everyDay, times: at.split(separator: ",").map(String.init),
                     weeks: opt("--weeks").flatMap { Int($0) } ?? 1)
    }
    let change = ScheduleChange(template: opt("--template"), preset: opt("--preset"), name: opt("--name"), prompt: opt("--prompt"), dir: opt("--dir"), when: when,
                                account: opt("--account").map { $0 == "auto" ? "" : $0 }, branch: opt("--branch").map { $0 == "on" })
    var ask: ScheduleAsk?
    switch args[2] {
    case "list": ask = .list(have: opt("--have"))
    case "log": ask = rest.first.map { .log(run: $0) }
    case "pick": ask = rest.first.map { .pick(template: $0) }
    case "add": ask = .add(change)
    case "edit": ask = rest.first.map { .edit(task: $0, change) }
    case "on", "off": ask = rest.first.map { .turn(task: $0, on: args[2] == "on") }
    case "rm": ask = rest.first.map { .remove(task: $0) }
    case "run": ask = rest.first.map { .run(task: $0) }
    case "merge": ask = rest.first.map { .merge(run: $0) }
    case "drop": ask = rest.first.map { .drop(run: $0, granted: rest.contains("--granted")) }
    default: ask = nil
    }
    guard let ask else {
        say("用法：ccaguest schedule 配对编号 list [--have 摘要] | log 运行 | pick 模板 | add … | edit 任务 … | on|off|rm|run 任务 | merge 运行 | drop 运行 [--granted]")
        exit(64)
    }
    Task {
        guard let l = await client.list().first(where: { $0.peer.pid == peer.pid })?.launcher else {
            print("fail no_launcher")
            finish(1)
        }
        let line = { (head: String, j: [String: Any]) in
            print(head + " " + String(decoding: try! JSONSerialization.data(withJSONObject: j, options: [.sortedKeys]), as: UTF8.self))
        }
        switch await client.schedule(peer, launcher: l.sid, ask) {
        case .same:
            print("same")
            finish(0)
        case .done(let text, let schedule, let started):
            line("done", ["text": text, "started": started ?? NSNull(), "schedule": schedule.map { scheduleJSON($0) as Any } ?? NSNull()])
            finish(0)
        case .run(let r):
            line("run", scheduleRunJSON(r))
            finish(0)
        case .picked(let p):
            line("picked", ["none": p.none ?? NSNull(),
                            "accounts": p.accounts.map { ["id": $0.id, "name": $0.name, "plan": $0.plan ?? NSNull(), "usable": $0.usable, "code": $0.code ?? NSNull(), "why": $0.why,
                                                          "hidden": $0.hidden] as [String: Any] }])
            finish(0)
        case .pending:
            print("pending")
            finish(0)
        case .consent(let title, let question, let detail):
            print("consent \(title)\t\(question)\t\(detail)")
            finish(2)
        case .refused(let code, let text):
            print("refused \(code) \(text)")
            finish(1)
        case .failed(let f):
            print("fail \(f.code)")
            finish(1)
        }
    }
default:
    say("不认识的命令 \(cmd)")
    exit(64)
}
dispatchMain()
