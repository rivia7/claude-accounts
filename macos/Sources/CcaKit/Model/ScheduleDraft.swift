import Foundation

// 定时任务的弹层里填的东西（PROTOCOL 9.8）：加一个（从现成的来、自己写一句）、改一个。存的时候换成 `cca schedule add|edit` 的选项（`options`）：
// 照现成任务的几项没改过就不写（名字重了由 cca 另起一个），改的时候只写改了的。什么时候跑、能不能在分支里做、话对不对都由 cca 查，不行的原因写在弹层里。

/// 定时任务的会话怎么起：照一个会话模板（9.4 的 `templates[].id`），或者照一种工具自己的设置（还没有合适的模板时；cca 顺手建一个）
enum ScheduleSession: Hashable, Sendable {
    case template(String)
    case tool(ToolID)
}

/// 一天里的一个时间（时间那一排的一格）：从零点起几分钟
struct ScheduleTime: Identifiable, Equatable, Sendable {
    let id = UUID()
    var minutes: Int

    init(minutes: Int) { self.minutes = min(max(minutes, 0), 24 * 60 - 1) }

    /// `HH:MM`；看不懂是 nil
    init?(_ text: String) {
        let p = text.split(separator: ":", omittingEmptySubsequences: false).map { Int($0) }
        guard p.count == 2, let h = p[0], let m = p[1], (0..<24).contains(h), (0..<60).contains(m) else { return nil }
        self.init(minutes: h * 60 + m)
    }

    var text: String { String(format: "%02d:%02d", minutes / 60, minutes % 60) }
}

@MainActor @Observable
final class ScheduleDraft: Identifiable {
    nonisolated let id = UUID()
    /// 改的是哪一个（加的时候是 nil）
    let original: ScheduleTask?
    /// 从哪个现成的任务来的（改的时候：加它的时候照的那个，换了工具好换成给那种工具的话）；自己写的是 nil
    let preset: SchedulePreset?
    var name: String
    /// 要说的话
    var prompt: String
    private(set) var session: ScheduleSession?
    /// 那个会话用哪个工具
    private(set) var tool: ToolID?
    /// 模板写好了的文件夹；没写是 nil（在 `dir` 里做）
    private(set) var fixedDir: String?
    /// 选的文件夹（绝对路径）；还没选是空的
    var dir: String
    /// 星期几（星期一是 1、星期日是 7）、几周一轮、几点
    var days: Set<Int>
    var weeks: Int
    var times: [ScheduleTime]
    /// 用哪个账号（state 里账号的 `id`）；自动挑是 nil
    var account: String? {
        didSet { if account != oldValue { forgetPicks() } }
    }
    /// 在单独的 git 分支里做。加的时候关掉才写（不写时文件夹在 git 仓库里就是）
    var branch: Bool
    /// 「看看会用哪个」问到的
    private(set) var picks: SchedulePickDoc?
    var picksLoading = false
    var picksError: String?
    /// 没存成的原因（写在弹层里）
    var error: String?
    /// 正在存（按钮先停用）
    var saving = false

    init(original: ScheduleTask? = nil, preset: SchedulePreset? = nil, dir: String = "") {
        self.original = original
        self.preset = preset
        let when = original?.when ?? preset?.when ?? ScheduleWhen(days: ScheduleWhen.everyDay, times: ["03:00"], weeks: 1)
        name = original?.name ?? preset?.name ?? ""
        prompt = original?.prompt ?? ""
        self.dir = original?.dir ?? dir
        days = Set(when.days)
        weeks = min(max(when.weeks, 1), ScheduleWhen.weeksMax)
        times = when.times.compactMap(ScheduleTime.init)
        account = original?.account
        branch = original?.branch ?? true
    }

    /// 选会话怎么起：dir 是模板写好了的文件夹（没写是空的）。换了工具：话还是现成的那一句的跟着换成给它的，指定的账号不是这种工具的了
    func choose(_ s: ScheduleSession, tool: ToolID, dir fixed: String = "") {
        let old = self.tool
        session = s
        self.tool = tool
        fixedDir = nonEmpty(fixed)
        forgetPicks()
        if prompt.isEmpty || old.flatMap({ preset?.prompt($0) }) == prompt { prompt = preset?.prompt(tool) ?? prompt }
        if let old, old != tool { account = nil }
    }

    /// 问到了现在会用哪个账号
    func take(_ doc: SchedulePickDoc) {
        picks = doc
        picksError = nil
    }

    private func forgetPicks() {
        picks = nil
        picksError = nil
    }

    // 时间那一排

    var canAddTime: Bool { times.count < ScheduleWhen.timesMax }

    /// 再加一个时间：最后一个以后六小时（已经有了的往后挪）
    func addTime() {
        guard canAddTime else { return }
        var m = ((times.last?.minutes ?? 180 - 360) + 360 + 1440) % 1440
        while times.contains(where: { $0.minutes == m }) { m = (m + 30) % 1440 }
        times.append(ScheduleTime(minutes: m))
    }

    func removeTime(_ t: ScheduleTime) {
        guard times.count > 1 else { return }
        times.removeAll { $0.id == t.id }
    }

    /// 给 cca 的样子：几点照先后、不重复；星期几从星期一起
    var when: ScheduleWhen {
        ScheduleWhen(days: days.sorted(), times: Set(times.map(\.minutes)).sorted().map { ScheduleTime(minutes: $0).text }, weeks: weeks)
    }

    /// 在哪个文件夹里做；还没选是 nil
    var place: String? { fixedDir ?? nonEmpty(dir) }

    private var cleanName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var cleanPrompt: String { prompt.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// 都填了才能存（别的交给 cca 查）
    var canSave: Bool {
        !saving && !cleanName.isEmpty && !cleanPrompt.isEmpty && session != nil && place != nil && !days.isEmpty && !times.isEmpty
    }

    /// `cca schedule add` / `cca schedule edit <任务>` 后面的选项
    var options: [String] {
        var o: [String] = []
        let w = when
        let time = ["--days", w.days.map(String.init).joined(separator: ","), "--weeks", String(w.weeks), "--at", w.times.joined(separator: ",")]
        if let t = original {
            if cleanName != t.name { o += ["--name", cleanName] }
            if cleanPrompt != t.prompt { o += ["--prompt", cleanPrompt] }
            let moved = session != .template(t.template)
            if case .template(let id)? = session, moved { o += ["--template", id] }
            if fixedDir == nil, moved || dir != t.dir { o += ["--dir", dir] }
            if w != t.when { o += time }
            if account != t.account { o += ["--account", account ?? "auto"] }
            if branch != t.branch { o += ["--branch", branch ? "on" : "off"] }
            return o
        }
        if let p = preset { o += ["--preset", p.id] }
        if cleanName != preset?.name { o += ["--name", cleanName] }
        if preset == nil || cleanPrompt != tool.flatMap({ preset?.prompt($0) }) { o += ["--prompt", cleanPrompt] }
        switch session {
        case .template(let id)?: o += ["--template", id]
        case .tool(let t)?: o += ["--tool", t.rawValue]
        case nil: break
        }
        if fixedDir == nil { o += ["--dir", dir] }
        if w != preset?.when { o += time }
        if let account { o += ["--account", account] }
        if !branch { o += ["--branch", "off"] }
        return o
    }
}

extension ScheduleDraft: Equatable {
    nonisolated static func == (a: ScheduleDraft, b: ScheduleDraft) -> Bool { a === b }
}

/// 一次运行的「详情」弹层：列表里的那一份（说的话最多 400 个字）先显示着，全文再要一次（`cca schedule log <运行> --json`）；开着的时候记录变了跟着换。
@MainActor @Observable
final class ScheduleRunModel: Identifiable {
    nonisolated let id = UUID()
    private(set) var run: ScheduleRun
    var loading = false
    /// 查着的时候记录又变了：查完再查一次
    var again = false
    var error: String?

    init(_ run: ScheduleRun) { self.run = run }

    func take(_ r: ScheduleRun) {
        run = r
        error = nil
    }
}

extension ScheduleRunModel: Equatable {
    nonisolated static func == (a: ScheduleRunModel, b: ScheduleRunModel) -> Bool { a === b }
}
