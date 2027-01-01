import Foundation

// 定时任务（PROTOCOL 9.8，要 `hello.schedule`）：定好的一句话 + 会话模板（9.4）+ 什么时候 + 用哪个账号，到点了 cca 的启动器自己开一个会话去做。
// `cca schedule list --json`（ScheduleDoc）：任务、每个任务最近几次、现成的任务；`cca schedule log <运行> --json`（ScheduleLogDoc）：一次的全文；
// `cca schedule pick <模板>|--tool <工具> --json`（SchedulePickDoc）：现在会用哪个账号。什么时候跑、挑哪个账号、做得怎么样都是 cca 说的，App 不重算。

/// `cca schedule list --json`：只读、不联网、不查额度。
struct ScheduleDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "schedule"

    var version: Int?
    var kind: String?
    /// 后台的启动器在运行（有开着的任务它却没在运行：到点不会开始）；没说是 nil
    var running: Bool?
    var tasks: [ScheduleTask]
    /// 跑过的、正在跑的，最近的在前
    var runs: [ScheduleRun]
    /// 现成的任务，照值不值得排的
    var presets: [SchedulePreset]

    enum CodingKeys: String, CodingKey { case version, kind, running, tasks, runs, presets }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        running = c.bool(.running)
        tasks = c.lossyArray(ScheduleTask.self, .tasks) ?? []
        runs = c.lossyArray(ScheduleRun.self, .runs) ?? []
        presets = c.lossyArray(SchedulePreset.self, .presets) ?? []
    }

    func task(_ id: String) -> ScheduleTask? { tasks.first { $0.id == id } }
    func run(_ id: String) -> ScheduleRun? { runs.first { $0.id == id } }
    func preset(_ id: String) -> SchedulePreset? { presets.first { $0.id == id } }
    /// 一个任务跑过的，最近的在前
    func runs(of task: String) -> [ScheduleRun] { runs.filter { $0.task == task } }
}

/// 什么时候跑（任务的、现成任务建议的都是这几项）：星期几（星期一是 1、星期日是 7）、几点（`HH:MM`）、几周一轮
struct ScheduleWhen: Equatable, Sendable {
    var days: [Int]
    var times: [String]
    var weeks: Int

    static let everyDay = Array(1...7)
    static let workdays = Array(1...5)
    static let weeksMax = 4
    static let timesMax = 6
}

/// 一个定时任务（`tasks[]`）。
struct ScheduleTask: Decodable, Sendable, Equatable, Identifiable {
    /// 任务的编号（8 个十六进制字符）：`cca schedule edit|on|off|rm|run` 的参数
    var id: String
    var name: String
    /// 从哪个现成的任务来的；自己写的是 nil
    var preset: String?
    /// 交给会话的话，原样（`{新提交}` 这些到时候才换）
    var prompt: String
    /// 照哪个会话模板启动；模板没有了，名字和工具是 nil
    var template: String
    var templateName: String?
    var tool: ToolID?
    /// 在哪个文件夹里做；不知道（模板没有了）是 nil
    var dir: String?
    var when: ScheduleWhen
    /// 什么时候跑，给人看的（cca 说的，原样显示）
    var whenText: String
    /// 指定的账号的编号和现在的名字；自动挑的是 nil
    var account: String?
    var accountName: String?
    /// 自动挑的现在会用哪个；指定了账号的是 nil
    var pick: ScheduleNow?
    /// 在单独的 git 分支里做
    var branch: Bool
    var on: Bool
    /// 在哪台手机上建的；这台 Mac 上建的是 nil
    var by: String?
    /// 下一次；关着的是 nil
    var nextEpoch: Double?
    /// 到点了没起成，过一会儿再试
    var retry: ScheduleRetry?
    /// 现在跑不了的原因（cca 的说法，原样显示）；跑得了是 nil
    var problem: String?
    var problemText: String?

    enum CodingKeys: String, CodingKey {
        case id, name, preset, prompt, template, tool, dir, days, times, weeks, when, account, pick, branch, on, by, retry, problem
        case templateName = "template_name"
        case accountName = "account_name"
        case nextEpoch = "next_epoch"
        case problemText = "problem_text"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = nonEmpty(c.string(.id)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "schedule task without id"))
        }
        self.id = id
        name = nonEmpty(c.string(.name)) ?? id
        preset = nonEmpty(c.string(.preset))
        prompt = c.string(.prompt) ?? ""
        template = c.string(.template) ?? ""
        templateName = nonEmpty(c.string(.templateName))
        tool = c.lossy(ToolID.self, .tool)
        dir = nonEmpty(c.string(.dir))
        when = ScheduleWhen(days: c.lossyArray(Int.self, .days) ?? [], times: c.lossyArray(String.self, .times) ?? [], weeks: c.int(.weeks) ?? 1)
        whenText = c.string(.when) ?? ""
        account = nonEmpty(c.string(.account))
        accountName = nonEmpty(c.string(.accountName))
        pick = c.lossy(ScheduleNow.self, .pick)
        branch = c.bool(.branch) ?? false
        on = c.bool(.on) ?? false
        by = nonEmpty(c.string(.by))
        nextEpoch = c.double(.nextEpoch)
        retry = c.lossy(ScheduleRetry.self, .retry)
        problem = nonEmpty(c.string(.problem))
        problemText = nonEmpty(c.string(.problemText))
    }
}

/// 自动挑的任务现在会用哪个账号（`tasks[].pick`：只看 cca 记着的额度）：有能用的时前三项有值，没有时 `none` 说为什么。
struct ScheduleNow: Decodable, Sendable, Equatable {
    var account: String?
    var plan: String?
    var why: String?
    var none: String?

    enum CodingKeys: String, CodingKey { case account, plan, why, none }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        account = nonEmpty(c.string(.account))
        plan = nonEmpty(c.string(.plan))
        why = nonEmpty(c.string(.why))
        none = nonEmpty(c.string(.none))
    }
}

/// 到点了没起成、过一会儿再试的那一次（`tasks[].retry`）。
struct ScheduleRetry: Decodable, Sendable, Equatable {
    var atEpoch: Double?
    var code: String?
    var text: String?

    enum CodingKeys: String, CodingKey {
        case code, text
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        atEpoch = c.double(.atEpoch)
        code = nonEmpty(c.string(.code))
        text = nonEmpty(c.string(.text))
    }
}

/// 一次运行到哪了（`runs[].state`）。
struct ScheduleRunState: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let starting = ScheduleRunState(rawValue: "starting")
    static let working = ScheduleRunState(rawValue: "working")
    static let ask = ScheduleRunState(rawValue: "ask")
    static let done = ScheduleRunState(rawValue: "done")
    static let failed = ScheduleRunState(rawValue: "failed")
    static let skipped = ScheduleRunState(rawValue: "skipped")
    static let allKnown: [ScheduleRunState] = [.starting, .working, .ask, .done, .failed, .skipped]

    /// 界面照它说话：认不出的当在做
    var shown: ScheduleRunState { isKnown ? self : .working }
}

/// 单独的分支里的改动后来怎么了（`runs[].fate`）：合并了、不要了、分支没有了。
struct ScheduleFate: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let merged = ScheduleFate(rawValue: "merged")
    static let dropped = ScheduleFate(rawValue: "dropped")
    static let gone = ScheduleFate(rawValue: "gone")
    static let allKnown: [ScheduleFate] = [.merged, .dropped, .gone]
}

/// 这一次的会话怎么打开（`runs[].open`）：还开着的接入，结束了的续接。
struct ScheduleOpen: KnownValues {
    let rawValue: String
    init(rawValue: String) { self.rawValue = rawValue }
    static let attach = ScheduleOpen(rawValue: "attach")
    static let resume = ScheduleOpen(rawValue: "resume")
    static let allKnown: [ScheduleOpen] = [.attach, .resume]
}

/// 一次运行（`runs[]`）。
struct ScheduleRun: Decodable, Sendable, Equatable, Identifiable {
    /// 运行的编号（16 个十六进制字符）：`cca schedule log|merge|drop|open` 的参数
    var id: String
    /// 哪个任务、它那时叫什么
    var task: String
    var name: String
    var state: ScheduleRunState
    /// 会话还开着
    var live: Bool
    /// 手动跑的
    var manual: Bool
    var dueEpoch: Double?
    var atEpoch: Double?
    var beganEpoch: Double?
    var overEpoch: Double?
    /// 没做成、没开始的原因码和说法；在等你的那一句；做完了但有话要说的
    var code: String?
    var text: String?
    /// 做得怎么样，几个字（cca 说的，原样显示）
    var result: String
    /// 这一次实际交给它的话
    var prompt: String
    var tool: ToolID?
    var accountKey: String?
    var account: String?
    var plan: String?
    /// 为什么是这个账号
    var why: String?
    /// 会话的编号（9.1 的 `sessions[].id`）
    var sid: String?
    var dir: String?
    var repo: String?
    var branch: String?
    var onto: String?
    /// 改了几个文件
    var files: Int
    var fate: ScheduleFate?
    /// 改动等人定要不要
    var decide: Bool
    /// 它最后说的话（列表里最多 400 个字，`more` 是还有）
    var said: String
    var more: Bool
    var open: ScheduleOpen?

    enum CodingKeys: String, CodingKey {
        case id, task, name, state, live, manual, code, text, result, prompt, tool, account, plan, why, sid, dir, repo, branch, onto, files, fate, decide,
             said, more, open
        case dueEpoch = "due_epoch"
        case atEpoch = "at_epoch"
        case beganEpoch = "began_epoch"
        case overEpoch = "over_epoch"
        case accountKey = "account_key"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.string(.id), ScheduleRun.idOK(id) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "schedule run without id"))
        }
        self.id = id
        task = c.string(.task) ?? ""
        name = nonEmpty(c.string(.name)) ?? id
        state = c.lossy(ScheduleRunState.self, .state) ?? .working
        live = c.bool(.live) ?? false
        manual = c.bool(.manual) ?? false
        dueEpoch = c.double(.dueEpoch)
        atEpoch = c.double(.atEpoch)
        beganEpoch = c.double(.beganEpoch)
        overEpoch = c.double(.overEpoch)
        code = nonEmpty(c.string(.code))
        text = nonEmpty(c.string(.text))
        result = c.string(.result) ?? ""
        prompt = c.string(.prompt) ?? ""
        tool = c.lossy(ToolID.self, .tool)
        accountKey = nonEmpty(c.string(.accountKey))
        account = nonEmpty(c.string(.account))
        plan = nonEmpty(c.string(.plan))
        why = nonEmpty(c.string(.why))
        sid = nonEmpty(c.string(.sid))
        dir = nonEmpty(c.string(.dir))
        repo = nonEmpty(c.string(.repo))
        branch = nonEmpty(c.string(.branch))
        onto = nonEmpty(c.string(.onto))
        files = max(c.int(.files) ?? 0, 0)
        fate = c.lossy(ScheduleFate.self, .fate).flatMap { $0.rawValue.isEmpty ? nil : $0 }
        decide = c.bool(.decide) ?? false
        said = c.string(.said) ?? ""
        more = c.bool(.more) ?? false
        open = c.lossy(ScheduleOpen.self, .open).flatMap { $0.isKnown ? $0 : nil }
    }

    /// 运行的编号：16 个小写的十六进制字符（记录的文件名也是它）
    static func idOK(_ s: String) -> Bool { s.utf8.count == 16 && s.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) } }
}

/// `cca schedule log <运行> --json`：一次运行，`said` 是全文。
struct ScheduleLogDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "schedule_log"

    var run: ScheduleRun

    init(from decoder: Decoder) throws { run = try ScheduleRun(from: decoder) }
}

/// 一个现成的任务（`presets[]`）。
struct SchedulePreset: Decodable, Sendable, Equatable, Identifiable {
    /// `cca schedule add --preset` 的参数
    var id: String
    var name: String
    /// 做什么，一句话
    var about: String
    /// 会改文件；不改的只报告
    var edits: Bool
    var when: ScheduleWhen
    var whenText: String
    /// 交给各种工具的话；没有的那种工具做不了
    var prompts: [String: String]
    /// 还要先做什么才用得了；没有是 nil
    var needs: String?

    enum CodingKeys: String, CodingKey { case id, name, about, edits, days, times, weeks, when, prompts, needs }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = nonEmpty(c.string(.id)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "schedule preset without id"))
        }
        self.id = id
        name = nonEmpty(c.string(.name)) ?? id
        about = c.string(.about) ?? ""
        edits = c.bool(.edits) ?? false
        when = ScheduleWhen(days: c.lossyArray(Int.self, .days) ?? [], times: c.lossyArray(String.self, .times) ?? [], weeks: c.int(.weeks) ?? 1)
        whenText = c.string(.when) ?? ""
        prompts = (c.lossyDictionary(String.self, .prompts) ?? [:]).filter { ToolID(rawValue: $0.key).isKnown }
        needs = nonEmpty(c.string(.needs))
    }

    /// 交给这种工具的话；它做不了是 nil
    func prompt(_ tool: ToolID) -> String? { prompts[tool.rawValue].flatMap(nonEmpty) }
}

/// `cca schedule pick <模板>|--tool <工具> [--account <账号>] --json`：现在会用哪个账号（太旧的额度先重新查），照会用的先后，用不了的在后面。
struct SchedulePickDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "schedule_pick"

    var version: Int?
    var kind: String?
    var accounts: [ScheduleCandidate]
    /// 一个能用的都没有时说为什么；有是 nil
    var none: String?

    enum CodingKeys: String, CodingKey { case version, kind, accounts, none }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.int(.version)
        kind = c.string(.kind)
        accounts = c.lossyArray(ScheduleCandidate.self, .accounts) ?? []
        none = nonEmpty(c.string(.none))
    }
}

/// 一个账号能不能用、为什么（`accounts[]`）。
struct ScheduleCandidate: Decodable, Sendable, Equatable, Identifiable {
    var key: String
    var account: String
    var plan: String?
    var usable: Bool
    /// 用不了的原因码（`basic` 基础套餐这些）；能用的是 nil
    var code: String?
    /// 能用的：为什么先用它；用不了的：为什么不用
    var why: String

    var id: String { key }

    enum CodingKeys: String, CodingKey { case key, account, plan, usable, code, why }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let key = nonEmpty(c.string(.key)) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "schedule candidate without key"))
        }
        self.key = key
        account = nonEmpty(c.string(.account)) ?? key
        plan = nonEmpty(c.string(.plan))
        usable = c.bool(.usable) ?? false
        code = nonEmpty(c.string(.code))
        why = c.string(.why) ?? ""
    }
}

/// App 里记着的定时任务（只在内存里）：最近一次查到的，和最近一次没查成的原因。
struct ScheduleSnapshot: Equatable, Sendable {
    var doc: ScheduleDoc?
    /// 最近一次没查成的原因；查成了是 nil（上次查到的照样显示）
    var error: String?
}
