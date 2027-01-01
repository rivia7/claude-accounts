import Foundation

/// 演示 / 测试：不运行 cca，按命令从一个目录里取固定的输出（环境变量 CCA_GUI_FIXTURES=<目录> 时 App 用它）。
///
/// | 命令 | 文件 | 换成别的文件 |
/// |---|---|---|
/// | `_gui hello` | hello.json | CCA_GUI_FIXTURE_HELLO |
/// | `_gui state` | state.json | CCA_GUI_FIXTURE_STATE |
/// | `_gui live` | live_router.json（CCA_ROUTE=local 时 live_local.json） | CCA_GUI_FIXTURE_LIVE |
/// | `usage --json` | usage_claude.json / usage_codex.json | — |
/// | `check KEY --json` | check.json | — |
/// | `app KEY` / `web KEY` / `billing KEY` / `limit-resets KEY` | events_open.jsonl | CCA_GUI_FIXTURE_APP / CCA_GUI_FIXTURE_WEB |
/// | `router sync` | events_sync.jsonl（同意后成功） | CCA_GUI_FIXTURE_SYNC |
/// | `codex reset KEY --json` | events_reset_consent.jsonl（要同意），同意后 reset.json | — |
/// | `update --check --json` | update.json | — |
/// | `clients status/check --json` | client_updates.json | — |
/// | `devices KEY --json` | devices.json（键换成这次问的账号） | — |
/// | `cost sync [--now] --json` | cost_sync.json | — |
/// | `mail trust-forwarder KEY off` | 直接成功 | — |
/// | `[codex|agy] tz KEY on|off` | 直接成功（没有真的改） | — |
/// | `relay test --json` | relay_router.json（`--local` 时 relay_local.json） | — |
/// | `relay use` / `prefer` / `speedtest` / `ip` | 直接成功（没有真的改） | — |
/// | `mail trust-forwarder KEY`（提问会话） | flow_mail_trust-forwarder.flow | — |
/// | `_onboard`（配置向导，提问会话） | flow__onboard.flow | — |
/// | `browser setup KEY`（安装引导，提问会话） | flow_browser_setup.flow（哪个账号都用它） | — |
/// | `browser config set KEY`（指定机型和系统，提问会话） | flow_browser_config_set.flow（哪个账号都用它） | — |
/// | `team activate <Team> [--code]`（提问会话） | flow_team_activate.flow（哪个 Team 都用它） | — |
/// | `team upgrade <Team>`（提问会话） | flow_team_upgrade.flow（哪个 Team 都用它） | — |
/// | `team devices <Team> --json` | team_devices.json | — |
/// | `team invite …` | 演示用的邀请链接（运行时拼出来） | — |
/// | `team sync` / `leave` / `revoke` / `grant` / `map` / `alias` / `forwarder` / `export` / `import` | 直接成功（没有真的改、没有写文件） | — |
/// | `team new`（提问会话） | flow_team_new.flow | — |
/// | `team deploy <Team>`（提问会话） | flow_team_deploy.flow（哪个 Team 都用它） | — |
/// | `team entry <Team> add` / `rm` / `use`（提问会话） | flow_team_entry_add.flow / flow_team_entry_rm.flow / flow_team_entry_use.flow（哪个 Team、哪个入口都用它） | — |
/// | `remote list --json` | remote_list.json | — |
/// | `remote template list --json` | remote_templates.json | — |
/// | `remote projects <配对> --json` | remote_projects.json（哪台机器都用它） | — |
/// | `remote on` / `off` / `allow` / `unpair` / `end`、`remote template add` / `rm`、`remote dirs add` / `rm` | 直接成功（没有真的改） | — |
/// | `remote share <会话> --json` | remote_share.json（哪个会话都用它） | — |
/// | `remote share <会话> --link …` | 演示用的共享链接（运行时拼出来） | — |
/// | `remote share <会话> <设备…>` / `remote unshare …` | 直接成功（没有真的改） | — |
/// | `swarm list --json` | swarm_list.json | — |
/// | `swarm stop` / `clean` | 直接成功（没有真的改） | — |
/// | `swarm board <编号> --json` | swarm_board.json（哪次协作都用它） | — |
/// | `swarm board <编号> --entry <N> --json` | swarm_board_entry.json（哪一条都用它） | — |
/// | `swarm route --show --json` | swarm_route.json | — |
/// | `swarm route --set` / `--reset` | 直接成功（没有真的改） | — |
/// | `schedule list --json` | schedule_list.json | — |
/// | `schedule log <运行> --json` | schedule_run.json（哪一次都用它） | — |
/// | `schedule pick … --json` | schedule_pick.json | — |
/// | `schedule` 的别的（add、edit、on、off、rm、run、merge、drop） | 直接成功（没有真的改） | — |
///
/// 事件文件的退出码：有没授权的 consent → 3；有 fail / terminal → 1；否则 0。consent 都授权了就当作成功
/// （去掉 consent 和 fail）。`update 版本号` 什么都不做（`gui update` 演示模式下 App 不会调用）。
///
/// 演示模式（App 用 CCA_GUI_FIXTURES 打开）传 rebaseTo = 现在：夹具里的时间（`generated_at`、`checked_at`、`*_epoch`）
/// 一起平移，让 state.json 的 generated_at 落在“现在”——几点重置、几点回来、多久前检测的，永远像刚生成的一样。
/// 折合金额里每一天的本地日期（`date`）跟着挪整天：最后一天还是“今天”。测试不传，读到的是原样的文件。
struct FixtureTransport: Transport {
    let directory: URL
    let stepDelay: TimeInterval
    let overrides: [String: String]
    /// 时间平移多少秒（不平移是 0）
    let shift: Double
    /// 本地日期（`date`）挪几天：generated_at 那天到平移以后那天
    let dayShift: Int

    var isFixture: Bool { true }

    init(directory: URL, environment: [String: String] = [:], stepDelay: TimeInterval = 0.35, rebaseTo now: Double? = nil,
         calendar: Calendar = .current) {
        self.directory = directory
        self.stepDelay = stepDelay
        var o: [String: String] = [:]
        for (name, v) in [("hello", "CCA_GUI_FIXTURE_HELLO"), ("state", "CCA_GUI_FIXTURE_STATE"), ("live", "CCA_GUI_FIXTURE_LIVE"),
                          ("app", "CCA_GUI_FIXTURE_APP"), ("web", "CCA_GUI_FIXTURE_WEB"), ("sync", "CCA_GUI_FIXTURE_SYNC")] {
            if let f = environment[v], !f.isEmpty { o[name] = f }
        }
        overrides = o
        let anchor = (try? Data(contentsOf: directory.appendingPathComponent(o["state"] ?? "state.json")))
            .flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
            .flatMap { ($0["generated_at"] as? NSNumber)?.doubleValue }
        let delta = now.flatMap { n in anchor.map { n - $0 } } ?? 0
        shift = delta
        dayShift = anchor.map { Self.days(from: $0, to: $0 + delta, calendar: calendar) } ?? 0
    }

    /// 两个时刻之间隔了几个本地日历日（按零点数）
    static func days(from a: Double, to b: Double, calendar: Calendar) -> Int {
        let start = calendar.startOfDay(for: Date(timeIntervalSince1970: a))
        let end = calendar.startOfDay(for: Date(timeIntervalSince1970: b))
        return calendar.dateComponents([.day], from: start, to: end).day ?? 0
    }

    /// 把 JSON 里的时间平移 by 秒：`generated_at`、`checked_at` 和以 `_epoch` 结尾的数字（ISO 写法的 `*_at` 字符串、
    /// `age_seconds` 不动）；本地日期 `date`（`YYYY-MM-DD`，折合金额的每一天）挪 days 天（`prices_date` 这些不动）。读不懂就原样返回。
    static func rebase(_ data: Data, by delta: Double, days: Int = 0) -> Data {
        guard delta != 0 || days != 0, let obj = try? JSONSerialization.jsonObject(with: data) else { return data }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC") ?? cal.timeZone
        func moved(_ s: String) -> String? {
            guard let p = Texts.costDateParts(s),
                  let d = cal.date(from: DateComponents(year: p.year, month: p.month, day: p.day, hour: 12)),
                  let m = cal.date(byAdding: .day, value: days, to: d) else { return nil }
            let c = cal.dateComponents([.year, .month, .day], from: m)
            return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
        }
        func walk(_ x: Any) -> Any {
            if let d = x as? [String: Any] {
                var out: [String: Any] = [:]
                for (k, v) in d {
                    if k == "generated_at" || k == "checked_at" || k.hasSuffix("_epoch"), let n = v as? NSNumber,
                       CFGetTypeID(n) != CFBooleanGetTypeID() {
                        out[k] = n.doubleValue + delta
                    } else if k == "date", days != 0, let s = v as? String, let m = moved(s) {
                        out[k] = m
                    } else {
                        out[k] = walk(v)
                    }
                }
                return out
            }
            if let a = x as? [Any] { return a.map(walk) }
            return x
        }
        return (try? JSONSerialization.data(withJSONObject: walk(obj))) ?? data
    }

    private func read(_ name: String) -> Data? {
        guard let d = try? Data(contentsOf: directory.appendingPathComponent(name)) else { return nil }
        return name.hasSuffix(".json") ? Self.rebase(d, by: shift, days: dayShift) : d
    }

    /// 演示时假装慢一点（看得到“刷新中…”这些进度）；测试里 stepDelay 是 0，不等
    private func pause(_ steps: Double) async {
        if stepDelay > 0 { try? await Task.sleep(nanoseconds: UInt64(stepDelay * steps * 1_000_000_000)) }
    }

    private func missing(_ name: String) -> CcaResponse {
        CcaResponse(exitCode: 1, stdout: Data(), stderr: Data("演示数据里没有 \(name)\n".utf8), events: [])
    }

    private func json(_ name: String, exitCode: Int32 = 0) -> CcaResponse {
        guard let d = read(name) else { return missing(name) }
        return CcaResponse(exitCode: exitCode, stdout: d, stderr: Data(), events: [])
    }

    private func events(_ name: String, grants: [String], onEvent: (@Sendable (CcaEvent) -> Void)?) async -> CcaResponse {
        guard let d = read(name) else { return missing(name) }
        var evs = EventLog.parse(d)
        let consents = evs.compactMap(\.consent)
        let granted = !consents.isEmpty && consents.allSatisfy { c in grants.contains(c.grant) || c.choices.contains { grants.contains($0.grant) } }
        if granted {
            evs.removeAll { $0.consent != nil || $0.fail != nil }
        }
        for e in evs {
            await pause(1)
            onEvent?(e)
        }
        let code: Int32
        if !granted && !consents.isEmpty {
            code = 3
        } else if evs.contains(where: { $0.fail != nil || $0.terminal != nil }) {
            code = 1
        } else {
            code = 0
        }
        let stderr = evs.compactMap { $0.fail?.message ?? $0.terminal?.message ?? $0.result?.message }.joined(separator: "\n")
        return CcaResponse(exitCode: code, stdout: Data(), stderr: Data(stderr.utf8), events: evs)
    }

    func send(_ request: CcaRequest, onEvent: (@Sendable (CcaEvent) -> Void)?) async throws -> CcaResponse {
        var args = request.arguments
        var tool = ToolID.claude
        if let first = args.first, first == "codex" || first == "agy" {
            tool = ToolID(rawValue: first)
            args.removeFirst()
        }
        let verb = args.first ?? "", sub = args.dropFirst().first ?? ""
        switch (verb, sub) {
        case ("_gui", "hello"):
            return json(overrides["hello"] ?? "hello.json")
        case ("_gui", "state"):
            return json(overrides["state"] ?? "state.json")
        case ("_gui", "live"):
            let local = request.extraEnvironment["CCA_ROUTE"] == "local"
            return json(overrides["live"] ?? (local ? "live_local.json" : "live_router.json"))
        case ("_gui", "mail-list"):
            await pause(2)
            return json("mail_list.json")
        case ("mail", "open"):
            await pause(2)
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data("已在账号的浏览器里打开登录邮件里的链接\n".utf8), events: [])
        case ("mail", "forget"):
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data("已移除邮箱助手的设置\n".utf8), events: [])
        case ("mail", "trust-forwarder") where args.last == "off":
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data("已关掉信任转发中转\n".utf8), events: [])
        case ("tz", _):
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data((args.last == "off" ? "已关掉时区跟出口\n" : "已打开时区跟出口\n").utf8), events: [])
        case ("relay", "test"):
            await pause(2)
            return json(args.contains("--local") ? "relay_local.json" : "relay_router.json")
        case ("relay", _):
            await pause(sub == "speedtest" ? 6 : 2)
            let e = CcaEvent.result(ResultEvent(code: .relay, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: nil, key: nil))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("browser", "backup") where args.last == "--all", ("browser", "sync"):
            await pause(2)
            let one = args.last == "--all" ? nil : args.last
            let code: ResultCode = sub != "sync" ? .browserBackupAll : args.dropFirst(2).first == "now" ? .browserSyncNow : .browserSync
            let e = CcaEvent.result(ResultEvent(code: code, route: nil, node: nil, port: nil, message: "演示数据：没有真的改",
                                                tool: one == nil ? nil : tool, key: one))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("browser", "backup"):
            await pause(2)
            let e = CcaEvent.result(ResultEvent(code: .browserBackup, route: nil, node: nil, port: nil, message: "演示数据：没有真的备份", tool: tool, key: args.dropFirst(2).first))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("browser", "restore"):
            return await events(overrides["browser"] ?? "events_browser_restore.jsonl", grants: request.grants, onEvent: onEvent)
        case ("browser", "push"), ("browser", "pull"), ("browser", "config"):
            await pause(2)
            let code: ResultCode = sub == "push" ? .browserPush : sub == "pull" ? .browserPull : .browserConfig
            let e = CcaEvent.result(ResultEvent(code: code, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: tool, key: args.last))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("browser", "kernel"):
            await pause(2)
            let e = CcaEvent.result(ResultEvent(code: .browserKernel, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: tool, key: args.last))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("usage", _):
            await pause(3)
            let name = tool == .claude ? "usage_claude.json" : "usage_\(tool.rawValue).json"
            guard let d = read(name) else { return missing(name) }
            let doc = try? DocumentDecoder.decode(UsageDoc.self, from: d)
            let any = doc?.accounts.contains { $0.source != .none } ?? false
            return CcaResponse(exitCode: any ? 0 : 1, stdout: d, stderr: Data(), events: [])
        case ("check", _):
            await pause(3)
            return json("check.json")
        case ("app", _):
            return await events(overrides["app"] ?? "events_open.jsonl", grants: request.grants, onEvent: onEvent)
        case ("web", _), ("billing", _), ("limit-resets", _):
            return await events(overrides["web"] ?? "events_open.jsonl", grants: request.grants, onEvent: onEvent)
        case ("router", "sync"):
            return await events(overrides["sync"] ?? "events_sync.jsonl", grants: request.grants, onEvent: onEvent)
        case ("reset", _):
            let asked = await events("events_reset_consent.jsonl", grants: request.grants, onEvent: onEvent)
            guard asked.exitCode == 0 else { return asked }
            await pause(3)
            return json("reset.json")
        case ("update", "--check"):
            return json("update.json")
        case ("clients", "status"), ("clients", "check"):
            return json("client_updates.json")
        case ("devices", "--json"):   // 不写账号：全部（演示数据只有一个账号）
            return json("devices.json")
        case ("devices", let key):
            guard let d = read("devices.json") else { return missing("devices.json") }
            return CcaResponse(exitCode: 0, stdout: Self.devicesFor(key, d), stderr: Data(), events: [])
        case ("cost", "sync"):
            await pause(3)
            return json("cost_sync.json")
        case ("update", _):
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [])
        case ("key", _) where args.contains("--show"):
            // 演示用的假 key：运行时拼出来（仓库里不放长得像真 key 的字符串）
            return CcaResponse(exitCode: 0, stdout: Data(("sk-demo-" + String(repeating: "0", count: 24) + "Demo").utf8), stderr: Data(), events: [])
        case ("key", _) where args.contains("--forget"):
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [])
        case ("remote", "list"):
            return json("remote_list.json")
        case ("remote", "template") where args.dropFirst(2).first == "list":
            return json("remote_templates.json")
        case ("remote", "projects"):
            await pause(1)
            return json("remote_projects.json")
        case ("remote", "template"):   // add、rm
            let e = CcaEvent.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: "演示数据：模板没有真的改", tool: .claude, key: nil))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("remote", "share") where args.contains("--link"):
            await pause(2)
            // 演示用的假链接：运行时拼出来（仓库里不放长得像真的配对码）；编号是夹具里那个还没人打开的链接的
            let code = String(repeating: "0", count: 16)
            let now = Date().timeIntervalSince1970
            let doc: [String: Any] = ["version": 1, "kind": "remote_share_link", "session": args.dropFirst(2).first ?? "", "id": String(repeating: "f7", count: 16),
                                      "url": RemoteShareLinkDoc.scheme + "v=1&u=https%3A%2F%2Fhub.example.com%3A8787&p=SHA256%3Ademo&c=\(code)&n=MacBook&t=Demo",
                                      "expires_epoch": now + 600, "seconds": 3600]
            return CcaResponse(exitCode: 0, stdout: (try? JSONSerialization.data(withJSONObject: doc)) ?? Data(), stderr: Data(), events: [])
        case ("remote", "share") where args.contains("--json"):
            await pause(1)
            return json("remote_share.json")
        case ("remote", "on"), ("remote", "off"), ("remote", "allow"), ("remote", "dirs"), ("remote", "unpair"), ("remote", "end"), ("remote", "review"), ("remote", "share"),
             ("remote", "unshare"):
            let e = CcaEvent.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: .claude, key: nil))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("swarm", "list"):
            return json("swarm_list.json")
        case ("swarm", "board"):
            return json(args.contains("--entry") ? "swarm_board_entry.json" : "swarm_board.json")
        case ("swarm", "route") where args.contains("--show"):
            return json("swarm_route.json")
        case ("swarm", "stop"), ("swarm", "clean"), ("swarm", "route"):
            let e = CcaEvent.result(ResultEvent(code: .swarmUpdated, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: nil, key: nil))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("schedule", "list"):
            return json("schedule_list.json")
        case ("schedule", "log"):
            return json("schedule_run.json")
        case ("schedule", "pick"):
            await pause(2)
            return json("schedule_pick.json")
        case ("schedule", _):
            let e = CcaEvent.result(ResultEvent(code: .scheduleUpdated, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: nil, key: nil))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        case ("team", "devices"):
            await pause(1)
            return json("team_devices.json")
        case ("team", "invite"):
            // 演示用的假邀请：运行时拼出来（仓库里不放长得像真邀请的字符串）
            return CcaResponse(exitCode: 0, stdout: Data(("cca-team1.demo-" + String(repeating: "0", count: 24) + ".0000").utf8), stderr: Data(), events: [])
        case ("team", "sync"), ("team", "leave"), ("team", "revoke"), ("team", "grant"), ("team", "rename"), ("team", "map"), ("team", "alias"),
             ("team", "forwarder"), ("team", "export"), ("team", "import"), ("team", "admin"), ("team", "browser-profile"), ("team", "browser-config"):
            let code: ResultCode = sub == "leave" ? .teamLeft : sub == "revoke" ? .teamRevoked : sub == "export" ? .teamExported
                : sub == "import" ? .teamImported : sub == "admin" ? (request.arguments.contains("add") ? .teamAdminAdded : .teamAdminRemoved)
                : sub == "browser-profile" ? .teamBrowserProfile : sub == "browser-config" ? .teamBrowserConfig : .opened
            let e = CcaEvent.result(ResultEvent(code: code, route: nil, node: nil, port: nil, message: "演示数据：没有真的改", tool: nil, key: nil))
            return CcaResponse(exitCode: 0, stdout: Data(), stderr: Data(), events: [e])
        default:
            let cmd = (["cca"] + request.arguments).joined(separator: " ")
            return CcaResponse(exitCode: 2, stdout: Data(), stderr: Data("演示模式不支持：\(cmd)\n".utf8), events: [])
        }
    }

    func spawnDetached(_ request: CcaRequest) throws {}

    /// 演示数据里只有一个账号的设备：换成这次问的账号（每个账号页都有东西看）
    static func devicesFor(_ key: String, _ data: Data) -> Data {
        guard var j = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              var accounts = j["accounts"] as? [[String: Any]], !accounts.isEmpty else { return data }
        accounts = [accounts[0].merging(["key": key]) { $1 }]
        j["accounts"] = accounts
        return (try? JSONSerialization.data(withJSONObject: j)) ?? data
    }

    /// 提问会话的演示：按 `flow_<参数用 _ 连起来>.flow` 回放（没有这个文件就和不支持一样）。
    func startSession(_ arguments: [String]) throws -> CcaSession {
        var args = arguments
        if args.first == "codex" || args.first == "agy" { args.removeFirst() }
        if args.first == "key" || args.first == "rm" { args = [args[0]] }
        if args.first == "mail", args.dropFirst().first == "setup" { args = ["mail", "setup"] }   // 默认 / --account 都用同一个演示流程
        if args.first == "mail", args.dropFirst().first == "trust-forwarder" { args = ["mail", "trust-forwarder"] }   // 不管哪个账号都用同一个演示流程
        if args.first == "team", args.dropFirst().first == "deploy" { args = ["team", "deploy"] }   // 哪个 Team 都用同一个演示流程
        if args.first == "team", args.dropFirst().first == "leave" { args = ["team", "leave"] }   // 删除 Team（管理员）：同上
        if args.starts(with: ["team", "entry"]), args.count >= 4 { args = ["team", "entry", args[3]] }   // 入口的添加、去掉、手动添加地址：同上
        if args.first == "browser", args.dropFirst().first == "setup" { args = ["browser", "setup"] }   // 哪个账号都用同一个演示流程
        if args.starts(with: ["browser", "config", "set"]) { args = ["browser", "config", "set"] }   // 指定机型和系统：同上
        if args.first == "team", let verb = args.dropFirst().first, ["activate", "upgrade"].contains(verb) { args = ["team", verb] }   // 输激活码、付款：哪个 Team 都用同一个演示流程
        if args.starts(with: ["team", "ios"]) { args = args.contains("--host") ? ["team", "ios", "--host"] : ["team", "ios"] }   // 登录用的 iPhone：同上
        if args.first == "login", args.last == "--ios" {   // 在 iOS 设备上登录：哪个账号都用同一个演示流程（demo- 开头的是截图用的另外几种）
            args = args[1].hasPrefix("demo-") ? [args[1]] : ["login", "--ios"]
        }
        let name = "flow_" + args.joined(separator: "_") + ".flow"
        guard let d = read(name) else { throw SessionUnsupported() }
        return DemoSession(data: d)
    }

    /// 界面里的终端的演示：显示 `remote_terminal.txt` 里的那一屏（没有这个文件就和不支持一样），按键不管，断开就结束。
    func startTerminal(_ arguments: [String], cols: Int, rows: Int, onEvent: @escaping @Sendable (PtyEvent) -> Void) throws -> TerminalHandle {
        guard let d = read("remote_terminal.txt") else { throw TerminalUnsupported() }
        // 文件里是普通的换行（git 会把 CR LF 换掉），终端要的是 CR LF
        let text = String(decoding: d, as: UTF8.self).replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\n", with: "\r\n")
        return DemoTerminal(screen: Data(text.utf8), onEvent: onEvent)
    }
}

/// 演示用的终端：给一屏固定的内容。
final class DemoTerminal: TerminalHandle, @unchecked Sendable {
    private let lock = NSLock()
    private var ended = false
    private let onEvent: @Sendable (PtyEvent) -> Void

    init(screen: Data, onEvent: @escaping @Sendable (PtyEvent) -> Void) {
        self.onEvent = onEvent
        DispatchQueue.global().async { onEvent(.output(screen)) }
    }

    func write(_ data: Data) {}

    func resize(cols: Int, rows: Int) {}

    var inputIsRaw: Bool { false }

    func close() {
        let first = lock.withLock { () -> Bool in
            defer { ended = true }
            return !ended
        }
        if first { DispatchQueue.global().async { [onEvent] in onEvent(.exited(0)) } }
    }
}

/// 演示用的提问会话：一行一个事件，`ask` 之后等答案；`{"pause":true}` 停在那里，`{"exit":N}` 记下退出码。
final class DemoSession: CcaSession, @unchecked Sendable {
    let updates: AsyncStream<SessionUpdate>
    private let continuation: AsyncStream<SessionUpdate>.Continuation
    private let lock = NSLock()
    private var rows: [Data]
    private var exitCode: Int32 = 0
    private var ended = false

    init(data: Data) {
        var c: AsyncStream<SessionUpdate>.Continuation!
        updates = AsyncStream(bufferingPolicy: .unbounded) { c = $0 }
        continuation = c
        rows = data.split(separator: 0x0A, omittingEmptySubsequences: true).map { Data($0) }
        play()
    }

    private func play() {
        lock.lock()
        defer { lock.unlock() }
        while !ended, !rows.isEmpty {
            let row = rows.removeFirst()
            let obj = try? JSONSerialization.jsonObject(with: row) as? [String: Any]
            if obj?["pause"] != nil { return }
            if let code = obj?["exit"] as? Int {
                exitCode = Int32(code)
                continue
            }
            guard let e = EventLog.parseLine(row) else { continue }
            continuation.yield(.event(e))
            if case .ask = e { return }
        }
        if !ended { finish(exitCode) }
    }

    private func finish(_ code: Int32) {
        ended = true
        continuation.yield(.finished(CcaResponse(exitCode: code, stdout: Data(), stderr: Data(), events: [])))
        continuation.finish()
    }

    func answer(_ lines: [String]) { play() }

    func closeAnswers() {
        lock.withLock {
            guard !ended else { return }
            finish(143)
        }
    }

    func stop() { closeAnswers() }
}
