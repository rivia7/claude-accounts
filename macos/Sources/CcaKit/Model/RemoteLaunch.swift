import Foundation

// 远程启动（PROTOCOL 9.4）：新建、修改模板的弹层（RemoteTemplateDraft）。模板的参数在 App 里是一行字：cca 拼好的 `args_line`，
// 存的时候原样交给 cca 拆（`--args-line`），App 不自己拆、拼。
// 用配对过的另一台机器上的模板在那台机器上新建会话（PROTOCOL 9.5）：挑模板、项目、账号的弹层（RemoteLaunchDraft）。账号不在模板里（3.7.10 起），
// 文件夹平常也不在（4.2.8 起）：起的时候挑那台机器上这个工具的一个账号、它的授权目录里的一个项目。

/// 新建、修改一个模板的弹层里填的东西（这套工具链里 @State 用不了：放在被观察的对象里）。存的时候交给 cca 拆参数、校验，
/// 不行的原因（cca 说的）写在弹层里，接着改。
@MainActor @Observable
final class RemoteTemplateDraft: Identifiable {
    nonisolated let id = UUID()
    /// 改的是哪一个（新建时是 nil）：存的时候带 `--replace <编号>`
    let original: RemoteTemplate?
    var name: String
    var tool: ToolID
    /// 总在 `dir` 里启动；不是的话启动的那一头从授权目录里挑一个项目（平常都这样；cca 没有 `hello.remote_dirs` 时只能是 true）
    var fixed: Bool
    /// 固定的那个文件夹（绝对路径）；还没选是空的
    var dir: String
    /// 参数：一行字，照 shell 的写法（cca 拆）
    var args: String
    /// 另外设的模型（空的是不设，照工具自己的）、思考强度、快速模式（nil 是不设）：cca 给了 `choices` 时才有这几项（PROTOCOL 9.4）
    var model: String
    var effort: String?
    var fast: Bool?
    /// 「协作」（要 `hello.swarm`，PROTOCOL 9.4）：起的会话当领队；swarmAllow 是圈给队员的账号（`工具:账号的编号`，同 `SwarmDraft.allow`），
    /// swarmMax 是同时最多几个队员。只有 Claude Code、Codex 的模板带得了（`swarmTools`）
    var swarm: Bool
    var swarmAllow: Set<String>
    var swarmMax: Int
    /// 没存成的原因（写在弹层里）
    var error: String?
    /// 正在存（按钮先停用）
    var saving = false

    init(original: RemoteTemplate?, name: String, tool: ToolID, fixed: Bool = true, dir: String, args: String, model: String = "",
         effort: String? = nil, fast: Bool? = nil, swarm: RemoteTemplateSwarm? = nil) {
        self.original = original
        self.name = name
        self.tool = tool
        self.fixed = fixed
        self.dir = dir
        self.args = args
        self.model = model
        self.effort = effort
        self.fast = fast
        self.swarm = swarm != nil
        swarmAllow = Set(swarm?.allow ?? [])
        swarmMax = swarm.map { min(max($0.max, 1), SwarmDraft.maxLimit) } ?? SwarmDraft.maxDefault
    }

    /// 能当领队的工具（Antigravity 不从启动参数加载 MCP 服务：当不了）
    static let swarmTools: [ToolID] = [.claude, .codex]

    /// 这一份存的时候带不带协作：开着、工具当得了领队
    var swarmSaved: Bool { swarm && RemoteTemplateDraft.swarmTools.contains(tool) }

    func isAllowed(_ a: Account) -> Bool { SwarmDraft.spec(a).map { swarmAllow.contains($0) } ?? false }

    func setAllowed(_ a: Account, _ on: Bool) {
        guard let s = SwarmDraft.spec(a) else { return }
        if on { swarmAllow.insert(s) } else { swarmAllow.remove(s) }
    }

    /// 给 cca 的 `--swarm-allow`：照工具、账号的编号排好（cca 也这样存）
    var swarmAllowList: [String] { swarmAllow.sorted() }

    /// 换了工具：模型各个工具不一样（清掉），思考强度新的工具没有这一档的、快速模式新的工具没有的不设
    func switchTool(_ tool: ToolID, choices: RemoteTemplateChoices?) {
        guard self.tool != tool else { return }
        self.tool = tool
        model = ""
        if let e = effort, choices?.efforts.contains(e) != true { effort = nil }
        if choices?.fast != true { fast = nil }
    }

    /// 存的时候给 cca 的模型（前后的空白去掉，空的是不设）
    var modelToSave: String? { nonEmpty(model.trimmingCharacters(in: .whitespacesAndNewlines)) }

    /// 存的时候给 cca 的文件夹：启动时再挑的是空的
    var dirToSave: String { fixed ? dir : "" }

    /// 名字有了、固定在一个文件夹里的选好了它，才能存（别的交给 cca 校验）；带协作的至少圈了一个账号。模板不分 Team：哪个 Team 配对的设备都看得到
    var canSave: Bool {
        !saving && !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && (!fixed || !dir.isEmpty) && (!swarmSaved || !swarmAllow.isEmpty)
    }
}

extension RemoteTemplateDraft: Equatable {
    nonisolated static func == (a: RemoteTemplateDraft, b: RemoteTemplateDraft) -> Bool { a === b }
}

/// 在配对过的另一台机器上新建会话的弹层里选的（PROTOCOL 9.5）：哪个模板、哪个项目、哪个账号、开场白。起不成的原因（cca 说的）写在弹层里，可以再起。
@MainActor @Observable
final class RemoteLaunchDraft: Identifiable {
    nonisolated let id = UUID()
    /// 那台机器的启动器：打开弹层时列表里的那一份（列表刷新了照这一份起；模板改过了 cca 说，再打开就是新的）
    let launcher: RemotePeerLauncher
    /// 选的模板的编号；还没选是 nil。换模板用 `choose(template:)`：账号跟着换成那个工具的
    private(set) var template: String?
    /// 选的账号（`RemotePeerAccount.id`）；还没选、那台机器上的 cca 是旧版（不用挑）是 nil
    var account: String?
    /// 选的项目（`projects.dirs` 里的一个；选的模板要挑时才用）；还没选是 nil
    var project: String?
    /// 找项目时填的字
    var projectFilter = ""
    /// 那台机器上能挑的项目；还没问到是 nil（`AppModel.loadRemoteProjects`）
    private(set) var projects: RemoteProjectsDoc?
    var projectsLoading = false
    /// 没问到的原因（cca 说的）
    var projectsError: String?
    /// 开场白（模板能带时才用）：起会话时交给那边的工具的第一句话
    var line = ""
    /// 这个会话打开并行评审（选的模板能打开时才用）：每次打开弹层都是关着的，不记
    var review = false
    /// 没起成的原因（写在弹层里）
    var error: String?
    /// 正在起（按钮先停用）：要等那台机器起好、新会话在服务器上登记好，可能要几十秒
    var starting = false

    init(launcher: RemotePeerLauncher, template: String?) {
        self.launcher = launcher
        choose(template: template)
    }

    var chosen: RemotePeerTemplate? { template.flatMap { launcher.template($0) } }
    /// 选的模板能挑的账号：还没选模板是空的；那台机器上的 cca 是旧版时是 nil（模板用它自己的账号）
    var choices: [RemotePeerAccount]? {
        guard let t = chosen else { return launcher.accounts == nil ? nil : [] }
        return launcher.accounts(for: t)
    }

    /// 换模板：选的账号不是这个工具的就不要了；只有一个能挑时先选上
    func choose(template: String?) {
        self.template = template
        let list = choices ?? []
        if let a = account, !list.contains(where: { $0.id == a }) { account = nil }
        if account == nil, list.count == 1 { account = list[0].id }
    }

    /// 问到了那台机器上能挑的项目：选着的已经没有了就不要了；只有一个能挑时先选上
    func take(_ doc: RemoteProjectsDoc) {
        projects = doc
        if let p = project, !doc.dirs.contains(p) { project = nil }
        if project == nil, doc.dirs.count == 1 { project = doc.dirs[0] }
    }

    /// 选的模板要挑一个项目（没写文件夹）
    var picksProject: Bool { chosen?.pick == true }
    /// 要交给 cca 的项目（`--dir`）：要挑的时候才有
    var sentDir: String? { picksProject ? project : nil }
    /// 选的模板打开并行评审的话由哪种工具评审（那台机器上选好的）；还没选模板、打不开的是 nil
    var reviewer: ToolID? { chosen.flatMap { launcher.reviewer(for: $0) } }
    /// 要不要交给 cca（`--review`）：打开了、选的模板能打开
    var sentReview: Bool { review && reviewer != nil }
    /// 要交给 cca 的账号（`--account`）：要挑的时候才有
    var sentAccount: String? { choices == nil ? nil : account }
    /// 要交给 cca 的开场白：模板能带、写了（不是空白）才有
    var sentLine: String? {
        guard chosen?.line == true else { return nil }
        return nonEmpty(line.trimmingCharacters(in: .whitespacesAndNewlines))
    }
    /// 选好了：模板、项目和账号（要挑的时候）；那台机器连着服务器
    var canStart: Bool {
        guard !starting, chosen != nil, launcher.online, !picksProject || project != nil else { return false }
        guard let list = choices else { return true }
        return account.map { a in list.contains { $0.id == a } } ?? false
    }
}

extension RemoteLaunchDraft: Equatable {
    nonisolated static func == (a: RemoteLaunchDraft, b: RemoteLaunchDraft) -> Bool { a === b }
}
