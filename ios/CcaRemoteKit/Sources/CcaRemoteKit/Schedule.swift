// 定时任务（docs/dev/schedule.md「手机上」）：那台电脑到点自己照会话模板开一个会话去做定好的事。手机经远程管理看有哪些、最近几次怎么样，加、改、现在就跑，
// 合并或者不要它在单独的分支里改的（MANAGE 的 schedule_…，server/README.md「启动器」）：列表、一次运行的全文由那台电脑的启动器自己答，别的它运行
// cca schedule 的同一条命令，做完了带上新的列表。什么时候跑、挑哪个账号、做得怎么样都是那台电脑说的，手机不重算。
// 字段和 macos/PROTOCOL.md 9.8 的 schedule list --json 一样，照这个配对看得到的账号改过；和辅助程序的 schedule/phone.rs 是一对
import Foundation

/// 什么时候跑：星期几（1 是星期一）、几点（`HH:MM`）、几周一轮
public struct ScheduleWhen: Equatable, Sendable {
    public var days: [Int]
    public var times: [String]
    public var weeks: Int

    public static let everyDay = Array(1...7)
    public static let workdays = Array(1...5)
    public static let weeksMax = 4
    public static let timesMax = 6

    public init(days: [Int], times: [String], weeks: Int = 1) {
        self.days = days
        self.times = times
        self.weeks = weeks
    }

    /// 任务、现成任务里的那三项；不像样的那一天、那个时间不要
    init(json d: [String: Any]) {
        let days = (d["days"] as? [Any] ?? []).prefix(7).compactMap { jsonInt($0) }.filter { (1...7).contains($0) }
        let times = (d["times"] as? [Any] ?? []).prefix(Self.timesMax).compactMap { $0 as? String }.filter(Self.timeOK)
        self.init(days: Array(Set(days)).sorted(), times: times, weeks: min(max(jsonInt(d["weeks"]) ?? 1, 1), Self.weeksMax))
    }

    /// 是不是 `03:10` 这样的
    public static func timeOK(_ s: String) -> Bool {
        let u = Array(s.utf8)
        guard u.count == 5, u[2] == 0x3A, [0, 1, 3, 4].allSatisfy({ (0x30...0x39).contains(u[$0]) }) else { return false }
        return (u[0] - 0x30) * 10 + (u[1] - 0x30) < 24 && u[3] < 0x36
    }

    /// 能不能发
    var ok: Bool {
        (1...7).contains(days.count) && Set(days).count == days.count && days.allSatisfy { (1...7).contains($0) }
            && (1...Self.timesMax).contains(times.count) && times.allSatisfy(Self.timeOK) && (1...Self.weeksMax).contains(weeks)
    }
}

/// 一个定时任务
public struct ScheduleTask: Equatable, Sendable, Identifiable {
    /// 任务的编号（8 个小写的十六进制字符）
    public let id: String
    public let name: String
    /// 从哪个现成的任务来的；自己写的是 nil
    public let preset: String?
    /// 交给会话的话，原样（`{新提交}` 这些到时候才换；可能有换行）
    public let prompt: String
    /// 照哪个会话模板启动（启动器的说明里模板的编号）；模板没有了，名字和工具是 nil
    public let template: String
    public let templateName: String?
    public let tool: String?
    /// 在哪个文件夹里做（那台电脑上的，它的主目录写成 `~`）；不知道（模板没有了）是 nil
    public let dir: String?
    public let when: ScheduleWhen
    /// 什么时候跑，给人看的（cca 说的，原样显示）
    public let whenText: String
    /// 指定了账号（不是自动挑）。这个配对看不到那个账号、它不在账号表里了时 account、accountName 是 nil
    public let fixed: Bool
    public let account: String?
    public let accountName: String?
    /// 自动挑的现在会用哪个；指定了账号的是 nil
    public let pick: ScheduleNow?
    /// 在单独的 git 分支里做
    public let branch: Bool
    public let on: Bool
    /// 在哪台手机上建的；那台电脑上建的是 nil
    public let by: String?
    /// 下一次（Unix 时间，秒）；关着的是 nil
    public let nextEpoch: Double?
    /// 到点了没起成，过一会儿再试
    public let retry: ScheduleRetry?
    /// 现在跑不了的原因（cca 的说法，原样显示）；跑得了是 nil
    public let problem: String?
    public let problemText: String?

    public static let nameMax = 40
    /// 交给会话的话最多几个字、几个字节（辅助程序 task.rs 的 PROMPT_MAX、PROMPT_BYTES）
    public static let promptMax = 4000
    public static let promptBytes = 12000

    /// 编号不是那个样子的不要
    init?(json x: Any?) {
        guard let d = x as? [String: Any], let id = d["id"] as? String, lowerHex(id, 8) else { return nil }
        let word = { (k: String, max: Int) in Texts0.nonEmpty(clean(d[k], max)) }
        self.id = id
        name = word("name", 64) ?? id
        preset = word("preset", 32)
        prompt = cleanLines(d["prompt"], Self.promptMax)
        template = (d["template"] as? String).flatMap { lowerHex($0, 8) ? $0 : nil } ?? ""
        templateName = word("template_name", 64)
        tool = word("tool", 16)
        dir = word("dir", 1024)
        when = ScheduleWhen(json: d)
        whenText = clean(d["when"], 120)
        fixed = jsonBool(d["fixed"]) == true
        account = (d["account"] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
        accountName = word("account_name", 64)
        pick = ScheduleNow(json: d["pick"])
        branch = jsonBool(d["branch"]) == true
        on = jsonBool(d["on"]) == true
        by = word("by", 64)
        nextEpoch = epochOf(d["next_epoch"])
        retry = ScheduleRetry(json: d["retry"])
        problem = word("problem", 32)
        problemText = word("problem_text", 300)
    }
}

/// 自动挑的任务现在会用哪个账号（只看那台电脑记着的额度）：有能用的时前三项有值，会用一个这个配对看不到的是 hidden，没有能用的时 none 说为什么
public struct ScheduleNow: Equatable, Sendable {
    /// 账号在这个配对里的编号（AccountStatus.id）、短名字
    public let account: String?
    public let name: String?
    public let plan: String?
    public let why: String?
    public let none: String?
    public let hidden: Bool

    init?(json x: Any?) {
        guard let d = x as? [String: Any] else { return nil }
        account = (d["account"] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
        name = Texts0.nonEmpty(clean(d["account_name"], 64))
        plan = Texts0.nonEmpty(clean(d["plan"], 32))
        why = Texts0.nonEmpty(clean(d["why"], 120))
        none = Texts0.nonEmpty(clean(d["none"], 300))
        hidden = jsonBool(d["hidden"]) == true
    }
}

/// 到点了没起成、过一会儿再试的那一次
public struct ScheduleRetry: Equatable, Sendable {
    public let atEpoch: Double?
    public let code: String?
    public let text: String?

    init?(json x: Any?) {
        guard let d = x as? [String: Any] else { return nil }
        atEpoch = epochOf(d["at_epoch"])
        code = Texts0.nonEmpty(clean(d["code"], 32))
        text = Texts0.nonEmpty(clean(d["text"], 300))
    }
}

/// 一次运行到哪了；认不出的当在做
public enum ScheduleRunState: String, Sendable, CaseIterable {
    case starting, working, ask, done, failed, skipped
}

/// 单独的分支里的改动后来怎么了：合并了、不要了、分支没有了
public enum ScheduleFate: String, Sendable, CaseIterable {
    case merged, dropped, gone
}

/// 一次运行
public struct ScheduleRun: Equatable, Sendable, Identifiable {
    /// 运行的编号（16 个小写的十六进制字符）
    public let id: String
    /// 哪个任务、它那时叫什么
    public let task: String
    public let name: String
    public let state: ScheduleRunState
    /// 会话还开着
    public let live: Bool
    /// 手动跑的
    public let manual: Bool
    public let dueEpoch: Double?
    public let atEpoch: Double?
    public let beganEpoch: Double?
    public let overEpoch: Double?
    /// 没做成、没开始的原因码和说法；在等你的那一句；做完了但有话要说的
    public let code: String?
    public let text: String?
    /// 做得怎么样，几个字（cca 说的，原样显示）
    public let result: String
    public let tool: String?
    /// 用的账号这个配对看不到：只有上面那几样
    public let hidden: Bool
    /// 账号在这个配对里的编号（AccountStatus.id）、短名字
    public let account: String?
    public let accountName: String?
    public let plan: String?
    /// 为什么是这个账号
    public let why: String?
    /// 在哪个仓库（不是仓库时是文件夹）里做的
    public let dir: String?
    public let branch: String?
    public let onto: String?
    /// 改了几个文件
    public let files: Int
    public let fate: ScheduleFate?
    /// 改动等人定要不要
    public let decide: Bool
    /// 它最后说的话（列表里最多 400 个字，more 是还有；可能有换行）
    public let said: String
    public let more: Bool
    /// 会话还开着：它的编号（照它接入）
    public let sid: String?
    /// 会话结束了：照这个续接
    public let resume: HostResume?
    /// 这一次实际交给它的话（只在要这一次的全部时有）
    public let prompt: String?

    /// 它最后说的话最多多长（辅助程序 record.rs 的 SAID_MAX）
    static let saidMax = 16000

    /// 编号不是那个样子的不要
    init?(json x: Any?) {
        guard let d = x as? [String: Any], let id = d["id"] as? String, lowerHex(id, 16) else { return nil }
        let word = { (k: String, max: Int) in Texts0.nonEmpty(clean(d[k], max)) }
        self.id = id
        task = (d["task"] as? String).flatMap { lowerHex($0, 8) ? $0 : nil } ?? ""
        name = word("name", 64) ?? id
        state = (d["state"] as? String).flatMap(ScheduleRunState.init(rawValue:)) ?? .working
        live = jsonBool(d["live"]) == true
        manual = jsonBool(d["manual"]) == true
        dueEpoch = epochOf(d["due_epoch"])
        atEpoch = epochOf(d["at_epoch"])
        beganEpoch = epochOf(d["began_epoch"])
        overEpoch = epochOf(d["over_epoch"])
        code = word("code", 32)
        text = word("text", 300)
        result = clean(d["result"], 80)
        tool = word("tool", 16)
        hidden = jsonBool(d["hidden"]) == true
        account = (d["account"] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
        accountName = word("account_name", 64)
        plan = word("plan", 32)
        why = word("why", 120)
        dir = word("dir", 1024)
        branch = word("branch", 200)
        onto = word("onto", 200)
        files = max(jsonInt(d["files"]) ?? 0, 0)
        fate = (d["fate"] as? String).flatMap(ScheduleFate.init(rawValue:))
        decide = jsonBool(d["decide"]) == true
        said = cleanLines(d["said"], Self.saidMax)
        more = jsonBool(d["more"]) == true
        sid = (d["sid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil }
        resume = HostResume(json: d["resume"])
        prompt = d["prompt"] is String ? cleanLines(d["prompt"], Self.saidMax) : nil
    }
}

/// 一个现成的任务
public struct SchedulePreset: Equatable, Sendable, Identifiable {
    public let id: String
    public let name: String
    /// 做什么，一句话
    public let about: String
    /// 会改文件；不改的只报告
    public let edits: Bool
    public let when: ScheduleWhen
    public let whenText: String
    /// 交给各种工具的话；没有的那种工具做不了
    public let prompts: [String: String]
    /// 还要先做什么才用得了；没有是 nil
    public let needs: String?

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let id = d["id"] as? String, Self.idOK(id) else { return nil }
        self.id = id
        name = Texts0.nonEmpty(clean(d["name"], 64)) ?? id
        about = clean(d["about"], 300)
        edits = jsonBool(d["edits"]) == true
        when = ScheduleWhen(json: d)
        whenText = clean(d["when"], 120)
        let all = d["prompts"] as? [String: Any] ?? [:]
        prompts = Dictionary(uniqueKeysWithValues: LaunchTemplate.tools.compactMap { t in
            Texts0.nonEmpty(cleanLines(all[t], ScheduleTask.promptMax)).map { (t, $0) }
        })
        needs = Texts0.nonEmpty(clean(d["needs"], 200))
    }

    /// 编号：小写字母、数字、「-」，最多 32 个
    static func idOK(_ s: String) -> Bool {
        (1...32).contains(s.utf8.count) && s.utf8.allSatisfy { (0x61...0x7A).contains($0) || (0x30...0x39).contains($0) || $0 == 0x2D }
    }

    /// 交给这种工具的话；它做不了是 nil
    public func prompt(_ tool: String) -> String? { prompts[tool] }
}

/// 那台电脑上的定时任务（回话里的 schedule）
public struct HostSchedule: Equatable, Sendable {
    /// 这一份的摘要：再要时带上它，没变就不再给一遍
    public let digest: String
    /// 这台手机加得了、改得了、能现在就跑（那台电脑还要允许它远程启动）；不能时只能看、关、删、合并
    public let canAdd: Bool
    public let tasks: [ScheduleTask]
    /// 跑过的、正在跑的，最近的在前（最近的 60 次和改动还等着决定的）
    public let runs: [ScheduleRun]
    /// 更早的、没给的有几次
    public let more: Int
    /// 现成的任务，照值不值得排的
    public let presets: [SchedulePreset]

    public init?(json x: Any?) {
        guard let d = x as? [String: Any], let h = d["h"] as? String, lowerHex(h, 16), let tasks = d["tasks"] as? [Any] else { return nil }
        digest = h
        canAdd = jsonBool(d["add"]) == true
        var seen = Set<String>()
        self.tasks = tasks.prefix(100).compactMap { ScheduleTask(json: $0) }.filter { seen.insert($0.id).inserted }
        runs = (d["runs"] as? [Any] ?? []).prefix(1000).compactMap { ScheduleRun(json: $0) }.filter { seen.insert($0.id).inserted }
        more = max(jsonInt(d["more"]) ?? 0, 0)
        var ids = Set<String>()
        presets = (d["presets"] as? [Any] ?? []).prefix(100).compactMap { SchedulePreset(json: $0) }.filter { ids.insert($0.id).inserted }
    }

    public func task(_ id: String) -> ScheduleTask? { tasks.first { $0.id == id } }
    public func run(_ id: String) -> ScheduleRun? { runs.first { $0.id == id } }
    public func preset(_ id: String) -> SchedulePreset? { presets.first { $0.id == id } }
    /// 一个任务跑过的，最近的在前
    public func runs(of task: String) -> [ScheduleRun] { runs.filter { $0.task == task } }
}

/// 「看看会用哪个」里的一个账号
public struct ScheduleCandidate: Equatable, Sendable, Identifiable {
    /// 在这个配对里的编号（AccountStatus.id）、短名字；会用一个这个配对看不到的时是空的
    public let id: String
    public let name: String
    public let plan: String?
    public let usable: Bool
    /// 用不了的原因码（basic 是基础套餐）；能用的是 nil
    public let code: String?
    /// 能用的：为什么先用它；用不了的：为什么不用
    public let why: String

    /// 这个配对看不到的（那台电脑只说头一个会用的是这样的）
    public var hidden: Bool { id.isEmpty }

    init?(json x: Any?) {
        guard let d = x as? [String: Any] else { return nil }
        let id = d["account"] as? String ?? ""
        guard lowerHex(id, 16) || jsonBool(d["hidden"]) == true else { return nil }
        self.id = lowerHex(id, 16) ? id : ""
        name = Texts0.nonEmpty(clean(d["account_name"], 64)) ?? self.id
        plan = Texts0.nonEmpty(clean(d["plan"], 32))
        usable = jsonBool(d["usable"]) == true
        code = Texts0.nonEmpty(clean(d["code"], 32))
        why = clean(d["why"], 120)
    }
}

/// 照一个模板自动挑的话现在会用哪个账号（回话里的 pick）：照会用的先后，用不了的在后面
public struct SchedulePick: Equatable, Sendable {
    public let accounts: [ScheduleCandidate]
    /// 一个能用的都没有时说为什么；有是 nil
    public let none: String?

    init?(json x: Any?) {
        guard let d = x as? [String: Any], let list = d["accounts"] as? [Any] else { return nil }
        var seen = Set<String>()
        accounts = list.prefix(200).compactMap { ScheduleCandidate(json: $0) }.filter { seen.insert($0.id).inserted }
        none = Texts0.nonEmpty(clean(d["none"], 300))
    }
}

/// 要加的、要改的：没写的是 nil（改的时候不动，加的时候照现成的任务、默认的来）
public struct ScheduleChange: Equatable, Sendable {
    /// 照哪个会话模板（启动器的说明里的编号）
    public var template: String?
    /// 现成的任务的编号（只有加的时候有）
    public var preset: String?
    public var name: String?
    public var prompt: String?
    /// 在哪个文件夹（那台电脑的授权目录里的，照它列的写法）
    public var dir: String?
    public var when: ScheduleWhen?
    /// 用哪个账号（AccountStatus.id）；空的是自动挑
    public var account: String?
    public var branch: Bool?

    public init(template: String? = nil, preset: String? = nil, name: String? = nil, prompt: String? = nil, dir: String? = nil,
                when: ScheduleWhen? = nil, account: String? = nil, branch: Bool? = nil) {
        self.template = template
        self.preset = preset
        self.name = name
        self.prompt = prompt
        self.dir = dir
        self.when = when
        self.account = account
        self.branch = branch
    }

    /// 名字能不能发（去掉首尾的空白以后）：有、最多 40 个字、没有控制字符
    public static func nameOK(_ s: String) -> Bool {
        let u = ManageOp.trimmed(s).unicodeScalars
        return (1...ScheduleTask.nameMax).contains(u.count) && !u.contains { $0.properties.generalCategory == .control }
    }

    /// 交给会话的话能不能发（去掉首尾的空白以后）：有、不太长；换行、tab 可以有，别的控制字符不行
    public static func promptOK(_ s: String) -> Bool {
        let t = ManageOp.trimmed(s)
        return (1...ScheduleTask.promptMax).contains(t.unicodeScalars.count) && t.utf8.count <= ScheduleTask.promptBytes
            && !t.unicodeScalars.contains { $0.properties.generalCategory == .control && $0 != "\n" && $0 != "\t" }
    }

    /// 那几项，照固定的先后；有一样不像样是 nil
    var fields: String? {
        var s = ""
        if let template {
            guard lowerHex(template, 8) else { return nil }
            s += ",\"t\":\"\(template)\""
        }
        if let preset {
            guard SchedulePreset.idOK(preset) else { return nil }
            s += ",\"p\":\"\(preset)\""
        }
        if let name {
            guard Self.nameOK(name) else { return nil }
            s += ",\"n\":" + LaunchAsk.quoted(ManageOp.trimmed(name))
        }
        if let prompt {
            guard Self.promptOK(prompt) else { return nil }
            s += ",\"l\":" + Self.quoted(ManageOp.trimmed(prompt))
        }
        if let dir {
            guard LaunchAsk.dirOK(dir) else { return nil }
            s += ",\"d\":" + LaunchAsk.quoted(dir)
        }
        if let when {
            guard when.ok else { return nil }
            s += ",\"days\":[" + when.days.map(String.init).joined(separator: ",") + "],\"at\":["
                + when.times.map { "\"\($0)\"" }.joined(separator: ",") + "],\"w\":\(when.weeks)"
        }
        if let account {
            guard account.isEmpty || lowerHex(account, 16) else { return nil }
            s += ",\"a\":\"\(account.isEmpty ? "auto" : account)\""
        }
        if let branch { s += ",\"br\":\(branch)" }
        return s
    }

    /// 同 LaunchAsk.quoted，换行、tab 写成两个字符的：最长的话加上它们也放得下（ManageOp.payloadMax）
    static func quoted(_ s: String) -> String {
        "\"" + s.split(omittingEmptySubsequences: false) { $0 == "\n" }.map { line in
            line.split(separator: "\t", omittingEmptySubsequences: false).map { String(LaunchAsk.quoted(String($0)).dropFirst().dropLast()) }
                .joined(separator: "\\t")
        }.joined(separator: "\\n") + "\""
    }
}

/// 请那台电脑做定时任务的哪一样（ManageOp.schedule，cca schedule …）：那台电脑的账号的状态里有 schedule（HostStatus.hasSchedule）、让这台手机管理它时才有，
/// 回话经 RemoteClient.schedule 读。加、改、打开、现在就跑另要那台电脑允许它远程启动（HostSchedule.canAdd；不能是 no_launch）
public enum ScheduleAsk: Equatable, Sendable {
    /// 有哪些、最近几次怎么样；have：手里那一份的摘要（HostSchedule.digest），没变回 same
    case list(have: String?)
    /// 一次运行的全部：它最后说的全文、交给它的话
    case log(run: String)
    /// 照这个模板自动挑的话现在会用哪个账号（太旧的额度那台电脑先重新查，要等一会儿）
    case pick(template: String)
    /// 加一个：照哪个模板、做什么（现成的任务，或者名字和要说的话）都要有
    case add(ScheduleChange)
    /// 改一个：只写改了的
    case edit(task: String, ScheduleChange)
    case turn(task: String, on: Bool)
    case remove(task: String)
    /// 现在就跑一次（关着的也行）
    case run(task: String)
    /// 把一次运行在单独的分支里改的合进仓库现在的分支（只在那台电脑上，不推送）
    case merge(run: String)
    /// 那些改动不要了：那台电脑先要同意（schedule_drop），granted 是手机上已经同意了它问的那几句（启动器自己算这一次运行的范围）
    case drop(run: String, granted: Bool)

    /// MANAGE 里 `"op":` 后面的；编号不是那个样子、缺了要有的是 nil
    var fields: String? {
        switch self {
        case .list(let have):
            guard let have else { return "\"schedule_list\"" }
            return lowerHex(have, 16) ? "\"schedule_list\",\"h\":\"\(have)\"" : nil
        case .log(let run): return Self.about("log", run, 16)
        case .pick(let template): return lowerHex(template, 8) ? "\"schedule_pick\",\"t\":\"\(template)\"" : nil
        case .add(let c):
            guard c.template != nil, c.preset != nil || (c.name != nil && c.prompt != nil) else { return nil }
            return c.fields.map { "\"schedule_add\"" + $0 }
        case .edit(let task, let c):
            guard c.preset == nil, let head = Self.about("edit", task, 8), let rest = c.fields, !rest.isEmpty else { return nil }
            return head + rest
        case .turn(let task, let on): return Self.about(on ? "on" : "off", task, 8)
        case .remove(let task): return Self.about("rm", task, 8)
        case .run(let task): return Self.about("run", task, 8)
        case .merge(let run): return Self.about("merge", run, 16)
        case .drop(let run, let granted): return Self.about("drop", run, 16).map { $0 + (granted ? ",\"g\":\"schedule_drop\"" : "") }
        }
    }

    private static func about(_ verb: String, _ id: String, _ n: Int) -> String? {
        lowerHex(id, n) ? "\"schedule_\(verb)\",\"id\":\"\(id)\"" : nil
    }

    /// 那台电脑要多等一会儿的（重新查几个账号的额度，先结束那个会话再合并、删掉：phone.rs 的 slow）
    var slow: Bool {
        switch self {
        case .pick, .merge, .drop: return true
        default: return false
        }
    }
}

/// 定时任务的回话（RemoteClient.schedule）
public enum ScheduleReply: Equatable, Sendable {
    /// 手里的那一份还是新的
    case same
    /// 现在的那一份（没列出来是 nil：再要一次）；text：做完了说的那句（只是看的是空的）；started：现在就跑的是哪一次运行
    case done(text: String, schedule: HostSchedule?, started: String?)
    /// 一次运行的全部
    case run(ScheduleRun)
    /// 现在会用哪个账号
    case picked(SchedulePick)
    /// 那台电脑开始做了，一时没做完：过一会儿再看
    case pending
    /// 要先同意（schedule_drop）：那台电脑上的 cca 问的几句，同意了带着 granted 再请一次
    case consent(title: String, question: String, detail: String)
    /// 那台电脑说不做：原因码（no_launch、no_task、no_run、no_template、no_account、denied、rate、running、error、bad……）、那台电脑写的原因
    case refused(code: String, text: String)
    /// 没等到回话（同 ManageResult.failed）
    case failed(RemoteFailure)

    /// MANAGED 帧的内容：看的 `{"v":1,"ok":true,"schedule":{…}}`、`{"v":1,"ok":true,"same":true}`、`"run":{…}`、`"pick":{…}`，改的另有 `text`、
    /// 现在就跑的另有 `started`；没做的和 ManageResult.parse 一样；样子不对是 nil
    public static func parse(_ payload: Bytes) -> ScheduleReply? {
        guard let j = parsed(payload), let r = ManageResult.parse(payload) else { return nil }
        switch r {
        case .done(let text):
            if jsonBool(j["same"]) == true { return .same }
            if j["run"] != nil { return ScheduleRun(json: j["run"]).map { .run($0) } }
            if j["pick"] != nil { return SchedulePick(json: j["pick"]).map { .picked($0) } }
            let started = (j["started"] as? String).flatMap { lowerHex($0, 16) ? $0 : nil }
            return .done(text: text, schedule: HostSchedule(json: j["schedule"]), started: started)
        case .pending: return .pending
        case .consent(let item, let title, let question, let detail, _):
            return item == "schedule_drop" ? .consent(title: title, question: question, detail: detail) : .refused(code: "host_consent", text: "")
        case .refused(let code, let text): return .refused(code: code, text: text)
        case .failed(let f): return .failed(f)
        }
    }
}

extension ScheduleReply: LauncherReply {}
