import CcaRemoteKit
import Foundation

/// 演示的定时任务（工作室的 Mac mini 上的；MacBook Air 的 cca 旧一些，没有）：四个任务（平常的、一周一次的、指定了账号在等额度的、关着又跑不了的）、几次运行
/// （在等你的、改了文件等你定的、没开始的、没做成的、这台手机看不到账号的），和几个现成的任务。加、改、开关、删除、合并、不要了照着改，现在就跑的过一会儿
/// 自己做完；说的话、问的那几句和真的 cca 一样。Android 的 model/DemoSchedule.kt 照这一份
struct DemoSchedule {
    private struct Job {
        var id: String
        var name: String
        var preset: String?
        var prompt: String
        var template: String
        /// 模板写好了文件夹的是它的
        var dir: String
        var when: ScheduleWhen
        /// 空的是自动挑
        var account = ""
        var branch = true
        var on = true
        /// 文件夹没有了：跑不了
        var lost = false
    }

    private struct Turn {
        var id: String
        var job: String
        var name: String
        var at: Double
        var manual = false
        var state = "done"
        var code: String?
        var text: String?
        var spent = 0.0
        var tool = "claude"
        var account = ""
        var why = ""
        var hidden = false
        var dir = ""
        var what = ""
        var files = 0
        var fate: String?
        var said = ""
        var prompt = ""
        var sid: String?
        /// 刚点了「现在运行」的：照过了多久算到哪了，做完了会话还开着；ended 是在终端页上点了「结束会话」
        var fresh = false
        var ended = false
    }

    private var jobs: [Job]
    private var turns: [Turn]

    /// t：演示开始的时候
    init(_ t: Double) {
        let site = "~/Projects/site", main = DemoAccounts.id(1), codex = DemoAccounts.id(2)
        let simplify = Self.presets[1], audit = Self.presets[0]
        // 前几天凌晨的那几次：从最近的一个 03:10 往前数
        let night = Self.clock("03:10", before: t)
        let done = """
            整理了 3 处，相关的测试都过了：

            1. src/cart.ts：三个地方各写了一遍的满减计算合成 applyDiscount()，行为没变。
            2. src/api/orders.ts：两层只转发的函数去掉一层，调用的地方直接调里面那个。
            3. src/utils/date.ts：formatDay() 换成已经有的 dayText()，删掉没人用的 padZero()。

            没动的：src/checkout.ts 里那段重复是故意的（两种税率以后要分开改），注释里写着。

            测试：npm test 212 个全过。
            """
        let todo = "看一遍 TODO.md：做完了的划掉，过期的标出来，每一条写一句现在到哪了。只改这一个文件"
        let notes = "把昨天记的几条笔记归到各自的主题下面，重复的合成一条，拿不准的列在最后"
        jobs = [
            Job(id: "a1b2c3d4", name: simplify.name, preset: simplify.id, prompt: simplify.claude, template: "0a1b2c3d", dir: site,
                when: ScheduleWhen(days: ScheduleWhen.workdays, times: ["03:10"])),
            Job(id: "b2c3d4e5", name: "整理待办", prompt: todo, template: "0a1b2c3d", dir: "~/Projects/docs",
                when: ScheduleWhen(days: [6], times: ["09:00", "16:50"])),
            Job(id: "c3d4e5f6", name: "整理笔记", prompt: notes, template: "1b2c3d4e", dir: "~/notes",
                when: ScheduleWhen(days: ScheduleWhen.everyDay, times: [Self.half(t)]), account: codex),
            Job(id: "d4e5f6a7", name: audit.name, preset: audit.id, prompt: audit.claude, template: "0a1b2c3d", dir: "~/Projects/old-blog",
                when: ScheduleWhen(days: audit.days, times: audit.times, weeks: audit.weeks), on: false, lost: true),
        ]
        turns = [
            Turn(id: "0b0b0b0b0b0b0b02", job: "b2c3d4e5", name: "整理待办", at: t - 26 * 60, manual: true, state: "ask", text: "要运行 git push origin main",
                 account: main, why: "本周还剩 37%", dir: "~/Projects/docs", what: "b2c3d4e5", prompt: todo, sid: String(repeating: "9", count: 32)),
            Turn(id: "0c0c0c0c0c0c0c03", job: "a1b2c3d4", name: simplify.name, at: night, spent: 612, account: main, why: "本周还剩 41%", dir: site,
                 what: simplify.id, files: 3, said: done, prompt: simplify.claude.replacingOccurrences(of: "{新提交}", with: "1a2b3c4..9d8c7b6")),
            Turn(id: "0d0d0d0d0d0d0d04", job: "c3d4e5f6", name: "整理笔记", at: Self.clock(Self.half(t), before: night), spent: 245, tool: "codex", account: codex,
                 why: "你指定的", dir: "~/notes", said: "昨天的 6 条笔记归到了 3 个主题下面，重复的 2 条合成了一条。\n\n拿不准的：「周五之前问一下」没写问谁，先留在收件箱里。",
                 prompt: notes),
            Turn(id: "0e0e0e0e0e0e0e05", job: "a1b2c3d4", name: simplify.name, at: night - 86400, state: "skipped", code: "nothing_new", text: "上次以来没有新提交"),
            Turn(id: "1010101010101007", job: "a1b2c3d4", name: simplify.name, at: night - 2 * 86400, spent: 530, hidden: true, files: 1, fate: "merged"),
            Turn(id: "0f0f0f0f0f0f0f06", job: "b2c3d4e5", name: "整理待办", at: night - 3 * 86400 + 6 * 3600, state: "failed", code: "quota", text: "额度用完了，停在了一半",
                 spent: 1870, account: main, why: "本周还剩 12%", dir: "~/Projects/docs", what: "b2c3d4e5", prompt: todo),
        ]
    }

    // MARK: 回话

    /// 照请求答一句。host、launcher：那台电脑现在的账号、模板；made：刚点了「现在运行」、会话起来了的（会话列表里也要有它）
    mutating func answer(_ ask: ScheduleAsk, host: HostStatus?, launcher: HostLauncher, now: Double) -> ScheduleReply {
        func bad(_ text: String) -> ScheduleReply { .refused(code: "error", text: text) }
        switch ask {
        case .list(let have):
            let doc = self.doc(host, launcher, now)
            return doc["h"] as? String == have ? .same : reply(["schedule": doc])
        case .log(let run):
            guard let t = turns.first(where: { $0.id == run }) else { return .refused(code: "no_run", text: "") }
            var d = self.run(t, host, now)
            if !t.hidden {
                d["said"] = Self.said(t, now)
                d["prompt"] = t.prompt
                d["more"] = nil
            }
            return reply(["run": d])
        case .pick(let template):
            guard let t = launcher.info.templates.first(where: { $0.id == template }) else { return .refused(code: "no_template", text: "") }
            return reply(["pick": picked(t.tool, host)])
        case .add(let c):
            guard let t = launcher.info.templates.first(where: { $0.id == c.template }) else { return .refused(code: "no_template", text: "") }
            let p = Self.presets.first { $0.id == c.preset }
            let name = c.name ?? p?.name ?? "", when = c.when ?? p.map { ScheduleWhen(days: $0.days, times: $0.times, weeks: $0.weeks) }
            guard let prompt = c.prompt ?? p?.prompt(t.tool), let when else { return .refused(code: "bad", text: "") }
            guard !jobs.contains(where: { $0.name == name }) else { return bad("已经有叫「\(name)」的定时任务了") }
            jobs.append(Job(id: Self.hex(4), name: name, preset: p?.id, prompt: prompt, template: t.id, dir: t.pick ? c.dir ?? "" : t.dir, when: when,
                            account: c.account ?? "", branch: c.branch ?? true))
            return done("加好了：「\(name)」，\(Self.text(when))", host, launcher, now)
        case .edit(let id, let c):
            guard let i = jobs.firstIndex(where: { $0.id == id }) else { return .refused(code: "no_task", text: "") }
            if let n = c.name, jobs.contains(where: { $0.name == n && $0.id != id }) { return bad("已经有叫「\(n)」的定时任务了") }
            var j = jobs[i]
            if let n = c.name { j.name = n }
            if let p = c.prompt { j.prompt = p }
            if let d = c.dir { j.dir = d }
            if let w = c.when { j.when = w }
            if let a = c.account { j.account = a }
            if let b = c.branch { j.branch = b }
            if let to = c.template {
                guard let t = launcher.info.templates.first(where: { $0.id == to }) else { return .refused(code: "no_template", text: "") }
                j.template = to
                if !t.pick { j.dir = t.dir }
            }
            if c.dir != nil || c.template != nil { j.lost = false }
            jobs[i] = j
            return done("改好了：「\(j.name)」，\(Self.text(j.when))", host, launcher, now)
        case .turn(let id, let on):
            guard let i = jobs.firstIndex(where: { $0.id == id }) else { return .refused(code: "no_task", text: "") }
            jobs[i].on = on
            let n = jobs[i].name
            return done(on ? "打开了：「\(n)」，下一次 \(Self.moment(Self.next(jobs[i].when, now), now))" : "关掉了：「\(n)」不再自动开始", host, launcher, now)
        case .remove(let id):
            guard let j = jobs.first(where: { $0.id == id }) else { return .refused(code: "no_task", text: "") }
            guard !turns.contains(where: { $0.job == id && Self.busy(Self.state($0, now)) }) else {
                return bad("「\(j.name)」正在跑：等它做完，或者先结束那个会话，再删")
            }
            jobs.removeAll { $0.id == id }
            turns.removeAll { $0.job == id }
            return done("删掉了：「\(j.name)」", host, launcher, now)
        case .run(let id):
            guard let j = jobs.first(where: { $0.id == id }) else { return .refused(code: "no_task", text: "") }
            guard !j.lost else { return bad("「\(j.name)」跑不了：文件夹没有了：\(j.dir)") }
            let tool = launcher.info.templates.first { $0.id == j.template }?.tool ?? "claude"
            let who = j.account.isEmpty ? Self.auto(tool) : (id: j.account, why: "你指定的")
            var t = Turn(id: Self.hex(8), job: id, name: j.name, at: now, manual: true, tool: tool, dir: j.dir, what: j.preset ?? j.id,
                         said: "（演示）这里是它最后说的话。真的任务做完后，这里是它的报告。", prompt: j.prompt)
            if let who {
                (t.account, t.why, t.fresh, t.sid) = (who.id, who.why, true, Self.hex(16))
            } else {
                (t.state, t.code, t.text) = ("skipped", "no_account", Self.nobody)
            }
            turns.insert(t, at: 0)
            return done("开始了：「\(j.name)」", host, launcher, now, started: t.id)
        case .merge(let run):
            guard let i = turns.firstIndex(where: { $0.id == run }) else { return .refused(code: "no_run", text: "") }
            turns[i].fate = "merged"
            return done("合并进 main 了：\(change(turns[i], now))。只在这台电脑上，没有推送", host, launcher, now)
        case .drop(let run, let granted):
            guard let i = turns.firstIndex(where: { $0.id == run }) else { return .refused(code: "no_run", text: "") }
            guard granted else {
                return .consent(title: "不要这次的改动", question: "删掉这一次的改动吗？", detail: change(turns[i], now) + "。删掉以后找不回来。")
            }
            turns[i].fate = "dropped"
            return done("删掉了：\(change(turns[i], now))", host, launcher, now)
        }
    }

    /// 刚点了「现在运行」的那几次的会话（起来了的）：会话列表里也有它
    func sessions(_ machine: String, host: HostStatus?, now: Double) -> [(session: RemoteSession, line: String)] {
        turns.compactMap { t in
            guard t.fresh, !t.ended, let sid = t.sid, Self.state(t, now) != "starting", let a = host?.accounts.first(where: { $0.id == t.account }) else { return nil }
            return (RemoteSession(sid: sid, info: SessionInfo(machine: machine, tool: t.tool, name: a.name, cwd: t.dir, since: t.at, viewOnly: false, aid: a.aid,
                                                              canEnd: true, topic: t.name), online: true, viewers: 0), t.prompt)
        }
    }

    /// 一次运行的会话在终端页上结束了（点了「结束会话」）
    mutating func end(_ sid: String, now: Double) {
        guard let i = turns.firstIndex(where: { $0.sid == sid && !$0.ended }) else { return }
        let state = Self.state(turns[i], now)
        turns[i].ended = true
        turns[i].fresh = false
        turns[i].spent = now - turns[i].at - 9
        if Self.busy(state) {
            turns[i].state = "failed"
            (turns[i].code, turns[i].text) = state == "ask" ? ("unanswered", "在等你，会话先结束了") : ("ended", "还没做完，会话就被结束了")
        }
    }

    /// 结束了的一次运行的会话：请电脑续接时照它起
    func past(_ id: String) -> (tool: String, account: String?, dir: String?, topic: String?)? {
        turns.first { $0.id == id }.map { ($0.tool, $0.account, $0.dir, $0.name) }
    }

    private func done(_ text: String, _ host: HostStatus?, _ launcher: HostLauncher, _ now: Double, started: String? = nil) -> ScheduleReply {
        var d: [String: Any] = ["text": text, "schedule": doc(host, launcher, now)]
        d["started"] = started
        return reply(d)
    }

    /// 和真的一样经 JSON 读一遍
    private func reply(_ d: [String: Any]) -> ScheduleReply {
        guard let data = try? JSONSerialization.data(withJSONObject: d.merging(["v": 1, "ok": true]) { $1 }), let r = ScheduleReply.parse(Bytes(data)) else {
            return .failed(RemoteFailure("bad_reply"))
        }
        return r
    }

    private func doc(_ host: HostStatus?, _ launcher: HostLauncher, _ now: Double) -> [String: Any] {
        var d: [String: Any] = ["add": launcher.info.canManage, "tasks": jobs.map { task($0, host, launcher, now) }, "runs": turns.map { run($0, host, now) },
                                "more": 0, "presets": Self.presets.map(\.doc)]
        // 摘要：里面的变了就不一样（真的那台电脑用的是 SHA-256）
        var h: UInt64 = 0xcbf29ce484222325
        for b in (try? JSONSerialization.data(withJSONObject: d, options: .sortedKeys)) ?? Data() { h = (h ^ UInt64(b)) &* 0x100000001b3 }
        d["h"] = String(format: "%016llx", h)
        return d
    }

    private func task(_ j: Job, _ host: HostStatus?, _ launcher: HostLauncher, _ now: Double) -> [String: Any] {
        let tpl = launcher.info.templates.first { $0.id == j.template }
        var d = Self.when(j.when).merging(["id": j.id, "name": j.name, "prompt": j.prompt, "template": j.template, "dir": j.dir, "branch": j.branch, "on": j.on]) { $1 }
        d["preset"] = j.preset
        d["template_name"] = tpl?.name
        d["tool"] = tpl?.tool
        if j.account.isEmpty {
            d["pick"] = tpl.map { choice(for: $0.tool, host) }
        } else {
            d["fixed"] = true
            d["account"] = j.account
            d["account_name"] = name(j.account, host)
            // 「个人」5 小时的额度用完了（它的用量就是这样的）：等它重置
            if j.on, j.account == DemoAccounts.id(2) {
                d["retry"] = ["at_epoch": (now / 1200).rounded(.up) * 1200, "code": "quota", "text": "「\(name(j.account, host))」5 小时的额度用完了"] as [String: Any]
            }
        }
        if j.lost {
            d["problem"] = "no_dir"
            d["problem_text"] = "文件夹没有了：\(j.dir)"
        }
        if j.on { d["next_epoch"] = Self.next(j.when, now) }
        return d
    }

    private func choice(for tool: String, _ host: HostStatus?) -> [String: Any] {
        guard let a = Self.auto(tool) else { return ["none": Self.nobody] }
        var d: [String: Any] = ["account": a.id, "account_name": name(a.id, host), "why": a.why]
        d["plan"] = host?.accounts.first { $0.id == a.id }?.plan
        return d
    }

    private func run(_ t: Turn, _ host: HostStatus?, _ now: Double) -> [String: Any] {
        let state = Self.state(t, now), live = Self.busy(state) || t.fresh
        var d: [String: Any] = ["id": t.id, "task": t.job, "name": t.name, "state": state, "live": live, "manual": t.manual, "at_epoch": t.at.rounded(),
                                "result": Self.result(t, state)]
        d["code"] = t.code
        if state != "skipped", state != "starting" { d["began_epoch"] = (t.at + 9).rounded() }
        if !live { d["over_epoch"] = (t.at + (state == "skipped" ? 0 : 9 + t.spent)).rounded() }
        guard !t.hidden else {
            d["hidden"] = true
            return d
        }
        d["text"] = t.text
        d["dir"] = t.dir.isEmpty ? nil : t.dir
        if !t.account.isEmpty {
            d["tool"] = t.tool
            d["account"] = t.account
            d["account_name"] = name(t.account, host)
            d["plan"] = host?.accounts.first { $0.id == t.account }?.plan
            d["why"] = t.why
        }
        if !t.what.isEmpty, t.tool == "claude", !t.account.isEmpty {
            d["branch"] = branch(t)
            d["onto"] = "main"
        }
        d["files"] = t.files
        d["fate"] = t.fate
        d["decide"] = t.files > 0 && t.fate == nil
        let said = Self.said(t, now)
        d["said"] = String(said.prefix(400))
        d["more"] = said.count > 400
        if live, state != "starting" { d["sid"] = t.sid }
        if !live, !t.account.isEmpty { d["resume"] = [t.id, t.account] }
        return d
    }

    private func picked(_ tool: String, _ host: HostStatus?) -> [String: Any] {
        let rows = (host?.accounts ?? []).filter { $0.tool == tool }.map { a -> [String: Any] in
            var d: [String: Any] = ["account": a.id, "account_name": a.name, "plan": a.plan]
            if let x = Self.auto(tool), x.id == a.id {
                d["usable"] = true
                d["why"] = x.why
            } else {
                d["usable"] = false
                d["code"] = a.kind == "api" ? "api" : "basic"
                d["why"] = a.kind == "api" ? "第三方 API 账号：要指定它才用" : "基础套餐（\(a.plan)）"
            }
            return d
        }
        var out: [String: Any] = ["accounts": rows.filter { $0["usable"] as? Bool == true } + rows.filter { $0["usable"] as? Bool != true }]
        if Self.auto(tool) == nil { out["none"] = Self.nobody }
        return out
    }

    // MARK: 说法（照辅助程序的 schedule/）

    /// 自动挑的话用哪个：只有「工作」（Ultra）能用，别的 Claude 是基础套餐、第三方 API；ChatGPT 的那个是基础套餐
    private static func auto(_ tool: String) -> (id: String, why: String)? { tool == "claude" ? (DemoAccounts.id(1), "本周还剩 37%") : nil }

    private static let nobody = "只有基础套餐的账号：自动挑不用它们，要用就指定一个"

    private func name(_ id: String, _ host: HostStatus?) -> String { host?.accounts.first { $0.id == id }?.name ?? "" }

    private func branch(_ t: Turn) -> String { "cca-schedule/\(t.what)-" + Self.local(t.at, "yyyyMMdd-HHmm") }

    private func change(_ t: Turn, _ now: Double) -> String { "「\(t.name)」\(Self.moment(t.at, now)) 那一次改的 \(t.files) 个文件（分支 \(branch(t))）" }

    private static func state(_ t: Turn, _ now: Double) -> String {
        guard t.fresh else { return t.state }
        return now - t.at < 4 ? "starting" : now - t.at < 20 ? "working" : "done"
    }

    private static func busy(_ state: String) -> Bool { ["starting", "working", "ask"].contains(state) }

    private static func said(_ t: Turn, _ now: Double) -> String { t.fresh && state(t, now) != "done" ? "" : t.said }

    private static func result(_ t: Turn, _ state: String) -> String {
        switch state {
        case "starting": return "在启动"
        case "working": return "在做"
        case "ask": return "在等你"
        case "failed": return "没做成"
        case "skipped": return "没开始"
        default:
            guard t.files > 0 else { return "做完了" }
            return "做完了，改了 \(t.files) 个文件" + (t.fate == nil ? "（还没合并）" : t.fate == "merged" ? "（合并了）" : "（没要）")
        }
    }

    private static func when(_ w: ScheduleWhen) -> [String: Any] { ["days": w.days, "times": w.times, "weeks": w.weeks, "when": text(w)] }

    private static func text(_ w: ScheduleWhen) -> String {
        let names = w.days.compactMap { (1...7).contains($0) ? Texts.scheduleWeekdays[$0 - 1] : nil }.joined(separator: "、")
        let days = w.days.count == 7 ? "每天" : w.days == ScheduleWhen.workdays ? "工作日" : w.days == [6, 7] ? "周末" : "每周" + names
        let which = w.weeks < 2 ? days : Texts.scheduleWeeks(w.weeks) + "的" + (w.days.count == 7 ? "每一天" : days.hasPrefix("每") ? String(days.dropFirst()) : days)
        return which + " " + w.times.joined(separator: "、")
    }

    /// 下一次（演示的不算隔几周一轮）
    private static func next(_ w: ScheduleWhen, _ now: Double) -> Double {
        let cal = Calendar.current, today = cal.startOfDay(for: Date(timeIntervalSince1970: now))
        for n in 0...7 {
            guard let day = cal.date(byAdding: .day, value: n, to: today) else { continue }
            let weekday = (cal.component(.weekday, from: day) + 5) % 7 + 1
            guard w.days.contains(weekday) else { continue }
            let at = w.times.compactMap { Self.at($0, on: day)?.timeIntervalSince1970 }.filter { $0 > now }.min()
            if let at { return at }
        }
        return now + 7 * 86400
    }

    private static func at(_ clock: String, on day: Date) -> Date? {
        ScheduleTime(clock).flatMap { Calendar.current.date(bySettingHour: $0.minutes / 60, minute: $0.minutes % 60, second: 0, of: day) }
    }

    /// t 以前最近的一个几点
    private static func clock(_ clock: String, before t: Double) -> Double {
        let day = Date(timeIntervalSince1970: t)
        guard let at = at(clock, on: day) else { return t }
        return at.timeIntervalSince1970 < t ? at.timeIntervalSince1970 : at.timeIntervalSince1970 - 86400
    }

    /// 刚过去的那个整点、半点（等额度的那个任务到点没多久）
    private static func half(_ t: Double) -> String { local(((t - 600) / 1800).rounded(.down) * 1800, "HH:mm") }

    private static func moment(_ t: Double, _ now: Double) -> String {
        let cal = Calendar.current, a = cal.startOfDay(for: Date(timeIntervalSince1970: t)), b = cal.startOfDay(for: Date(timeIntervalSince1970: now))
        let n = cal.dateComponents([.day], from: b, to: a).day ?? 9
        return ([0: "今天", 1: "明天", -1: "昨天"][n] ?? local(t, "M 月 d 日")) + " " + local(t, "HH:mm")
    }

    private static func local(_ epoch: Double, _ format: String) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = format
        return f.string(from: Date(timeIntervalSince1970: epoch))
    }

    private static func hex(_ bytes: Int) -> String { (0..<bytes).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined() }

    // MARK: 现成的任务（照辅助程序的 schedule/preset.rs，演示里只有前后八个）

    private struct Preset {
        let id: String, name: String, about: String
        let edits: Bool
        let days: [Int], times: [String]
        var weeks = 1
        let claude: String
        /// 给 Codex、Antigravity 的；它们做不了的是空的
        var other = ""
        var needs: String?

        func prompt(_ tool: String) -> String? { tool == "claude" ? claude : Texts.nonEmpty(other) }

        var doc: [String: Any] {
            var said = ["claude": claude]
            if !other.isEmpty { (said["codex"], said["agy"]) = (other, other) }
            var d = DemoSchedule.when(ScheduleWhen(days: days, times: times, weeks: weeks))
                .merging(["id": id, "name": name, "about": about, "edits": edits, "prompts": said]) { $1 }
            d["needs"] = needs
            return d
        }
    }

    private static let presets: [Preset] = {
        let work = ScheduleWhen.workdays
        let docs = "把 README 和 docs 里的文档和代码对一遍，直接改好：先看 {新提交} 这些提交改到的地方，再看别处。命令、参数、配置项、路径、默认值，和现在的代码不一样的改成一样；已经没有的功能删掉，新加的功能缺了说明的补上。以代码为准，只改文档，不改代码；拿不准的不改，列在最后"
        let tests = "看 {新提交} 这些提交改过的代码，挑出最该测、现在还没测到的，最多 3 处，照这个项目现有测试的写法补上。只加测试，不改被测的代码。每个新测试都要跑过，再故意改坏被测的那一处，确认它会失败，然后改回来"
        let digest = "写一页给我早上看的：{上次} 以来合进来的提交，还开着的分支和 PR 走到哪一步，CI 过没过，代码里新加的 TODO。用 git，有 gh 就用 gh，都只读：不改文件，不推送，不发评论。照「做完的、卡住的、今天该接着做的」三段写，每段最多五条，写清楚提交号或者 PR 号；没有的那一段就不写"
        return [
            Preset(id: "prompt-audit", name: "检查提示词", about: "找提示词、规则、skill 里过时和互相矛盾的地方，只报告", edits: false, days: [7], times: ["03:30"], weeks: 2,
                   claude: "/doctor prompt-audit",
                   other: "把会带进会话的说明都看一遍：AGENTS.md、GEMINI.md（包括子目录和家目录里的）、skills。找过时的、互相矛盾的、提到的文件和命令已经没有了的。只报告，不改文件：每一条写清楚在哪个文件哪一行、为什么、建议改成什么，最要紧的在前面"),
            Preset(id: "simplify", name: "简化新代码", about: "把新提交里重复、绕弯的代码理顺，不改行为", edits: true, days: work, times: ["03:10"],
                   claude: "/simplify {新提交} 这些提交改到的代码。只整理，不改行为。改完把相关的测试跑一遍，跑不过的那一处退回去",
                   other: "把 {新提交} 这些提交改到的代码理顺：重复的合成一处，有现成的就用现成的，绕弯的写直，没用的删掉。只整理，不改行为，不加新功能。改完把相关的测试跑一遍，跑不过的那一处退回去"),
            Preset(id: "docs", name: "文档和代码对一遍", about: "README 和文档里跟代码对不上的地方改过来", edits: true, days: [3], times: ["03:30"], claude: docs, other: docs),
            Preset(id: "review", name: "检查新提交", about: "找新提交里真的会出错的地方，只报告", edits: false, days: work, times: ["04:10"],
                   claude: "/code-review high {新提交} 这些提交。只报告，不改文件，最要紧的在前面",
                   other: "把 {新提交} 这些提交逐个看一遍，找真的会出错的地方：逻辑错误、漏掉的情况、和别处对不上的改动。每一条自己先顺着代码核实，写清楚文件和行号、什么情况下会错、怎么改；拿不准的单独列。只报告，不改文件，最要紧的在前面"),
            Preset(id: "claude-md", name: "维护 CLAUDE.md", about: "对照代码更新 CLAUDE.md（Codex、Antigravity 是 AGENTS.md、GEMINI.md）", edits: true, days: [6], times: ["03:30"], weeks: 4,
                   claude: "/claude-md-management:claude-md-improver 查这个仓库里的 CLAUDE.md。我已经同意你改：写完报告不用再问，直接改好。过时的、和代码对不上的先改掉或者删掉，再补缺的；只写从代码里看不出来的，总长度别比现在长",
                   other: "把这个仓库里的 AGENTS.md、GEMINI.md（包括子目录里的）和代码对一遍，直接改好：命令、路径、文件还在不在，说的做法和代码一不一样；过时的改掉或者删掉，再补缺的。只写从代码里看不出来的，总长度别比现在长",
                   needs: "Claude Code 要先装插件 claude-md-management：在会话里输入 /plugin，搜它的名字"),
            Preset(id: "tests", name: "补测试", about: "给最近改过、还没测到的代码补上测试", edits: true, days: [5], times: ["03:50"], claude: tests, other: tests),
            Preset(id: "digest", name: "昨天做了什么", about: "早上看一页：新提交、PR、CI，还有什么没做完", edits: false, days: work, times: ["08:30"], claude: digest, other: digest),
            Preset(id: "permissions", name: "少问几次权限", about: "把常用的只读命令加进项目的允许名单（只有 Claude Code 有）", edits: true, days: [7], times: ["04:50"], weeks: 4,
                   claude: "/fewer-permission-prompts"),
        ]
    }()
}
