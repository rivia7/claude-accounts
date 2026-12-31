import Foundation

// 远程启动（PROTOCOL 9.4）：模板的命令和文档、App 里查模板、新建 / 修改 / 删掉模板（平常不写文件夹；参数那一行原样交给 cca）、授权目录、
// 「允许远程启动」的开关；用配对过的另一台机器上的模板在那台机器上新建会话（PROTOCOL 9.5）：`peer_launchers`（3.7.10 起带能挑的账号，4.2.8 起说
// 要不要挑项目）、`cca remote projects … --json`、`cca remote launch … --json`、弹层（挑模板、项目、账号）、起好了接入。

/// 测试里 cca 那一头：模板列表（可以换）、查模板查不成、存模板时 cca 说的不行（线程安全）
private final class LaunchScript: @unchecked Sendable {
    private let lock = NSLock()
    private var _templates: String
    private var _failList = false
    private var _saveError: String?
    init(templates: String) { _templates = templates }
    var templates: String {
        get { lock.withLock { _templates } }
        set { lock.withLock { _templates = newValue } }
    }
    var failList: Bool {
        get { lock.withLock { _failList } }
        set { lock.withLock { _failList = newValue } }
    }
    var saveError: String? {
        get { lock.withLock { _saveError } }
        set { lock.withLock { _saveError = newValue } }
    }
}

/// 一台配对过的机器（夹具里没有的样子）
private func remotePeer(_ json: String) -> RemotePeer? {
    (try? DocumentDecoder.decode(RemoteDoc.self, from: Data((#"{"version":1,"kind":"remote","sessions":[],"peers":["# + json + "]}").utf8)))?.peers.first
}

private func launchUpdated(_ text: String) -> CcaResponse {
    response(0, [.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: text))])
}

func remoteLaunchProtocolTests() {
    section("远程启动：命令和文档")
    let pid = String(repeating: "e4", count: 16)
    let list = CcaCommand.remoteTemplates
    check("查模板：cca remote template list --json；只读，不和改东西的排队", list.arguments == ["remote", "template", "list", "--json"] && list.gate == nil
          && !list.runsToCompletion && list.tool == nil && list.key == nil)
    let add = CcaCommand.remoteTemplateSave(name: "网站", tool: .claude, dir: "/Users/me/projects/site", argsLine: "--model opus 'a b'", replace: nil)
    check("存模板：都给全（cca 不在终端里问），参数那一行原样放在 --args-line 后面（cca 拆）；账号不在模板里：不带 --account",
          add.arguments == ["remote", "template", "add", "--name", "网站", "--tool", "claude",
                            "--dir", "/Users/me/projects/site", "--args-line", "--model opus 'a b'"], "\(add.arguments)")
    let replace = CcaCommand.remoteTemplateSave(name: "队列", tool: .codex, dir: "/Users/me/srv/jobs", argsLine: "", replace: "5e6f7a8b")
    check("没写文件夹的（启动时从授权目录里挑一个项目，平常都这样）：不带 --dir",
          CcaCommand.remoteTemplateSave(name: "修 bug", tool: .claude, dir: "", argsLine: "--model opus", replace: nil).arguments
              == ["remote", "template", "add", "--name", "修 bug", "--tool", "claude", "--args-line", "--model opus"])
    check("改模板：带 --replace <编号>；没有参数也有 --args-line（空的）",
          replace.arguments == ["remote", "template", "add", "--name", "队列", "--tool", "codex",
                                "--dir", "/Users/me/srv/jobs", "--replace", "5e6f7a8b", "--args-line", ""], "\(replace.arguments)")
    check("参数那一行是 --、以 - 开头的也原样是 --args-line 的值",
          CcaCommand.remoteTemplateSave(name: "n", tool: .claude, dir: "/d", argsLine: "-- -x", replace: nil).arguments.suffix(2) == ["--args-line", "-- -x"])
    let knobbed = CcaCommand.remoteTemplateSave(name: "队列", tool: .codex, dir: "/x", argsLine: "--search", replace: "5e6f7a8b", model: "gpt-6.2-sol",
                                                effort: "high", fast: false)
    check("另外设的模型、思考强度、快速模式：在 --args-line 前面，快速模式是 on / off；没设的不带",
          knobbed.arguments == ["remote", "template", "add", "--name", "队列", "--tool", "codex", "--dir", "/x", "--replace", "5e6f7a8b",
                                "--model", "gpt-6.2-sol", "--effort", "high", "--fast", "off", "--args-line", "--search"]
          && CcaCommand.remoteTemplateSave(name: "n", tool: .claude, dir: "/d", argsLine: "", replace: nil, fast: true).arguments.suffix(4)
              == ["--fast", "on", "--args-line", ""], "\(knobbed.arguments)")
    check("删模板：按编号", CcaCommand.remoteTemplateRemove(id: "1a2b3c4d").arguments == ["remote", "template", "rm", "1a2b3c4d"])
    check("允许、不允许远程启动：按配对的 id", CcaCommand.remoteLaunch(peer: pid, on: true).arguments == ["remote", "allow", pid, "launch", "on"]
          && CcaCommand.remoteLaunch(peer: pid, on: false).arguments == ["remote", "allow", pid, "launch", "off"])
    let dirs = [CcaCommand.remoteDirs(add: true, path: "/Users/me/projects"), .remoteDirs(add: false, path: "/Users/me/old")]
    check("添加、去掉授权目录：cca remote dirs add|rm <绝对路径>",
          dirs.map(\.arguments) == [["remote", "dirs", "add", "/Users/me/projects"], ["remote", "dirs", "rm", "/Users/me/old"]])
    let changes = [add, replace, CcaCommand.remoteTemplateRemove(id: "1a2b3c4d"), CcaCommand.remoteLaunch(peer: pid, on: true)] + dirs
    check("改模板、授权目录、远程启动的开关和改配对表的几条一个接一个；都不是哪个账号的",
          changes.allSatisfy { $0.gate != nil && $0.gate == CcaCommand.remoteUnpair(peer: pid).gate && !$0.runsToCompletion && $0.tool == nil && $0.key == nil })
    check("同意项认识", ConsentItem.remoteLaunch.isKnown && ConsentItem.remoteLaunch.rawValue == "remote_launch")
    let start = CcaCommand.remoteStart(peer: pid, template: "2b2b2b2b", digest: "0a1b2c3d4e5f6a7b", cols: 132, rows: 40, line: "先跑一遍测试",
                                       account: "a1a1a1a1a1a1a1a1")
    check("在别的机器上新建会话：cca remote launch <配对的 id> <模板的编号> --digest <摘要> --size 列x行 --account 挑的账号 --line 开场白 --json",
          start.arguments == ["remote", "launch", pid, "2b2b2b2b", "--digest", "0a1b2c3d4e5f6a7b", "--size", "132x40", "--account", "a1a1a1a1a1a1a1a1",
                              "--line", "先跑一遍测试", "--json"], "\(start.arguments)")
    let bare = CcaCommand.remoteStart(peer: pid, template: "2b2b2b2b", digest: "0a1b2c3d4e5f6a7b", cols: 120, rows: 36, line: nil)
    check("没有开场白、不用挑账号（那台机器上的 cca 是旧版）：不带 --line、--account；一个接一个，不和改配对表的排队，不是哪个账号的；要等那台机器起好、登记好（超时比问一次服务器长得多）",
          bare.arguments == ["remote", "launch", pid, "2b2b2b2b", "--digest", "0a1b2c3d4e5f6a7b", "--size", "120x36", "--json"]
          && bare.gate != nil && bare.gate != CcaCommand.remoteUnpair(peer: pid).gate && !bare.runsToCompletion && bare.tool == nil && bare.key == nil
          && bare.timeout >= 90 && !bare.isBackground, "\(bare.arguments)")
    check("这个会话打开并行评审：--review 在开场白前面",
          CcaCommand.remoteStart(peer: pid, template: "2b2b2b2b", digest: "0a1b2c3d4e5f6a7b", cols: 80, rows: 24, line: "好", review: true).arguments.suffix(5)
              == ["80x24", "--review", "--line", "好", "--json"])
    let ask = CcaCommand.remoteProjects(peer: pid)
    check("那台机器上能挑哪些项目：cca remote projects <配对的 id> --json；和新建会话的一个接一个（那台机器 3 秒内只认同一台的一次），等得比它回话久",
          ask.arguments == ["remote", "projects", pid, "--json"] && ask.gate != nil && ask.gate == bare.gate && ask.timeout >= 60 && ask.timeout < bare.timeout
          && !ask.runsToCompletion && !ask.isBackground && ask.tool == nil && ask.key == nil)
    check("在挑的项目里新建会话：--dir 在 --account 前面，原样带上",
          CcaCommand.remoteStart(peer: pid, template: "2b2b2b2b", digest: "0a1b2c3d4e5f6a7b", cols: 80, rows: 24, line: nil, account: "a1a1a1a1a1a1a1a1",
                                 dir: "~/srv/my api").arguments.suffix(6) == ["80x24", "--dir", "~/srv/my api", "--account", "a1a1a1a1a1a1a1a1", "--json"])
    check("hello 的 remote_dirs；4.2.7 及更早的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote_launch":1,"remote_dirs":1}"#.utf8)))?.remoteDirs == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote_launch":1}"#.utf8)))?.remoteDirs == nil)
    check("hello 的 remote_launch_machines；3.7.6 的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_launch":1,"remote_launch_machines":1}"#.utf8)))?.remoteLaunchMachines == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_launch":1}"#.utf8)))?.remoteLaunchMachines == nil)
    check("hello 的 remote_launch；旧版 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_launch":1}"#.utf8)))?.remoteLaunch == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8)))?.remoteLaunch == nil)

    // 模板的文档
    guard let d = fixture("remote_templates.json"), let doc = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: d) else {
        check("夹具 remote_templates.json", false)
        return
    }
    let t = doc.templates
    check("模板：编号、名字、工具、文件夹（空的是启动时再挑）、参数（账号不在模板里）", t.map(\.id) == ["1a2b3c4d", "5e6f7a8b", "9c0d1e2f"] && t.map(\.tool) == [.claude, .codex, .claude]
          && t[0].name == "修 bug" && t.map(\.dir) == ["", "/Users/me/srv/jobs", "/Users/me/notes"]
          && t[0].args == ["--model", "opus", "--append-system-prompt", "说中文，改完跑一遍测试"] && t[1].args.isEmpty && t.allSatisfy(\.line))
    check("用不了的说原因：文件夹不在了", t[2].problem == .noDir && t.prefix(2).allSatisfy { $0.problem == nil })
    check("参数拼成的那一行：cca 给的",
          t.map(\.argsLine) == ["--model opus --append-system-prompt '说中文，改完跑一遍测试'", "", "--permission-mode plan"], "\(t.map(\.argsLine))")
    check("授权目录：路径、还在不在", doc.dirs.map(\.path) == ["/Users/me/projects", "/Volumes/Work/clients"] && doc.dirs.map(\.exists) == [true, false])
    check("启动器：在跑、几个模板、几台手机", doc.launcher == RemoteLauncher(running: true, templates: 3, peers: 1))
    check("按编号找", doc.template("5e6f7a8b")?.name == "任务队列" && doc.template("nope") == nil)
    check("另外设的模型、思考强度、快速模式：没设的是 nil", t[0].model == nil && t[0].effort == nil && t[0].fast == nil
          && t[1].model == "gpt-6.2-sol" && t[1].effort == "high" && t[1].fast == false && t[2].model == "sonnet" && t[2].effort == nil && t[2].fast == true)
    check("各个工具能另外设的（choices）：常用的模型、思考强度的档位、有没有快速模式（Antigravity 没有）",
          doc.choices(.claude)?.models.first == "fable" && doc.choices(.claude)?.efforts == ["low", "medium", "high", "xhigh", "max"]
          && doc.choices(.claude)?.fast == true && doc.choices(.codex)?.fast == true && doc.choices(.agy)?.fast == false
          && doc.choices(.agy)?.models == ["gemini-4-neon"])
    check("另外设的说法和 cca 的 knobs_text 一样", Texts.templateKnobs(model: "opus", effort: "high", fast: true) == "模型 opus · 思考强度 high · 快速模式 开"
          && Texts.templateKnobs(model: nil, effort: nil, fast: nil).isEmpty)
    let odd = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: Data(#"""
        {"version":1,"kind":"remote_templates","templates":[{"id":"aa","name":"x","tool":"zz_new","account":"a@example.com","dir":"/x",
         "args":["--a",1,"b"],"problem":"zz_new"},{"name":"没有编号"}],"dirs":[{"path":"/a"},{"exists":true},7,{"path":"/b","exists":"yes"}]}
        """#.utf8))
    check("授权目录：没有路径的丢掉，没说在不在的当还在", odd?.dirs.map(\.path) == ["/a", "/b"] && odd?.dirs.allSatisfy(\.exists) == true)
    check("没有编号的丢掉；不认识的工具、原因留着；参数里不是字符串的丢掉；没有 launcher 是 nil",
          odd?.templates.count == 1 && odd?.templates.first?.tool?.isKnown == false && odd?.templates.first?.problem?.isKnown == false
          && odd?.templates.first?.args == ["--a", "b"] && odd?.templates.first?.line == false && odd?.launcher == nil)
    let older = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: Data(#"""
        {"version":1,"kind":"remote_templates","templates":[{"id":"0a0b0c0d","name":"x","tool":"claude","account":"a@example.com",
         "account_name":"a","dir":"/x","args":["--append-system-prompt","it's 中文",""]}]}
        """#.utf8))
    let perTeam = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: Data(#"""
        {"version":1,"kind":"remote_templates","templates":[{"id":"0a0b0c0d","name":"x","tool":"claude","dir":"/x","args":[],"args_line":"",
         "team":"0123456789abcdef0123456789abcdef","team_name":"研发组","problem":"no_team"}],
         "teams":[{"id":"0123456789abcdef0123456789abcdef","name":"研发组","default":true}]}
        """#.utf8))
    check("3.7.12～3.9.0 的 cca 写的（模板归属一个 Team，有 teams、no_team）：照样读，Team 不理，no_team 当不认识的原因",
          perTeam?.templates.first?.id == "0a0b0c0d" && perTeam?.templates.first?.problem?.isKnown == false)
    check("3.7.9 及以前的 cca 写的（模板带着账号、缺了 args_line）：照样读；参数照 shell 的写法拼（要引的才引，不然改模板时参数会被清空）",
          older?.templates.first?.argsLine == #"--append-system-prompt 'it'\''s 中文' ''"# && older?.templates.first?.dir == "/x",
          older?.templates.first?.argsLine ?? "nil")
    check("4.2.7 及以前的 cca 写的：没有 dirs", older != nil && older?.dirs.isEmpty == true)
    check("3.9.4 及以前的 cca 写的：没有 choices（弹层里不给模型这几项：它不认 --model 这几个），模板没有另外设的",
          older?.choices.isEmpty == true && older?.choices(.claude) == nil && older?.templates.first?.model == nil && older?.templates.first?.fast == nil)

    // 列表里的：哪台手机能远程启动、启动器
    guard let ld = fixture("remote_list.json"), let rl = try? DocumentDecoder.decode(RemoteDoc.self, from: ld) else {
        check("夹具 remote_list.json", false)
        return
    }
    check("列表：哪台手机能远程启动、启动器", rl.peers.map(\.launch) == [false, false, true, false] && rl.launcher == RemoteLauncher(running: true, templates: 3, peers: 1))
    let old = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","sessions":[],"peers":[{"id":"aa","web":true,"incoming":"control"}]}"#.utf8))
    check("旧版 cca 没有这两项：不算能远程启动，没有启动器", old?.peers.first?.launch == false && old?.launcher == nil && old?.peerLaunchers.isEmpty == true)

    // 别的机器上允许这台 Mac 远程启动的（9.5）
    let pl = rl.peerLaunchers
    check("peer_launchers：哪个配对、机器的名字、连没连着、模板（编号、摘要、名字、工具、账号、那台机器上的名字、文件夹、参数、能不能带开场白）",
          pl.map(\.machine) == ["office-linux", "home-mini"] && pl.map(\.online) == [true, false] && pl[0].peer == "b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1"
          && pl[0].templates.map(\.id) == ["2b2b2b2b", "4d4d4d4d"] && pl[0].templates.map(\.line) == [true, false] && pl[0].templates.map(\.tool) == [.claude, .codex]
          && pl[0].templates[0].digest == "0a1b2c3d4e5f6a7b" && pl[0].templates[0].account == "启动时选账号" && pl[1].templates[0].account == "个人"
          && pl[0].templates[0].dir == Texts.templateAnyDir && pl[0].templates[0].args == "--model opus" && pl[1].more == 2 && pl[0].more == 0
          && rl.peerLauncher("c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2")?.machine == "home-mini" && rl.peerLauncher("zz") == nil)
    check("要不要挑项目（pick，4.2.8 起）：没写文件夹的要；写了的、旧版 cca 的不用", pl.map { $0.templates.map(\.pick) } == [[true, false], [false]])
    let far = pl[0].templates
    check("那台机器上另外设的模型、思考强度、快速模式（3.9.5 起）：没设是 nil；第二行里照样写出来",
          far[0].model == nil && far[0].effort == nil && far[0].fast == nil && far[1].model == "gpt-6.2-sol" && far[1].effort == "xhigh" && far[1].fast == true
          && Texts.remotePeerTemplateDetail(far[1], withAccount: false) == "~/srv/jobs · '看看昨晚失败的任务' · 模型 gpt-6.2-sol · 思考强度 xhigh · 快速模式 开 · 协作：队员用 Claude erin、Gemini grace（最多 3 个）",
          Texts.remotePeerTemplateDetail(far[1], withAccount: false))
    check("peer_launchers 的 accounts（3.7.10 起：起会话时挑）：编号、工具、这台 Mac 上的名字、那台机器上的名字；那台机器上的 cca 是旧版时是 null",
          pl[0].accounts?.map(\.id) == ["a1a1a1a1a1a1a1a1", "a2a2a2a2a2a2a2a2", "a3a3a3a3a3a3a3a3"] && pl[0].accounts?.map(\.tool) == [.claude, .claude, .codex]
          && pl[0].accounts?.first?.name == "工作" && pl[0].accounts?.first?.hostName == "主力" && pl[1].accounts == nil)
    check("按模板的工具挑：claude 的模板两个、codex 的一个；那台机器上的 cca 是旧版：nil（模板用它自己的账号）",
          pl[0].accounts(for: pl[0].templates[0])?.map(\.id) == ["a1a1a1a1a1a1a1a1", "a2a2a2a2a2a2a2a2"]
          && pl[0].accounts(for: pl[0].templates[1])?.map(\.id) == ["a3a3a3a3a3a3a3a3"] && pl[1].accounts(for: pl[1].templates[0]) == nil)
    check("peer_launchers 的 reviews（4.1.28 起：起会话时能打开并行评审的工具，各由哪种工具评审）：没有的工具打不开；那台机器上的 cca 是旧版时是 null",
          pl[0].reviews == [.claude: .codex] && pl[0].reviewer(for: pl[0].templates[0]) == .codex && pl[0].reviewer(for: pl[0].templates[1]) == nil
          && pl[1].reviews == nil && pl[1].reviewer(for: pl[1].templates[0]) == nil)
    let oddL = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"""
        {"version":1,"kind":"remote","sessions":[],"peers":[],"peer_launchers":[{"peer":"b1"},{"id":"aa","peer":"b1","state":"zz_new","more":-3,
         "templates":[{"id":"0a0b0c0d","name":"没有摘要"},{"id":"1a1b1c1d","digest":"0011223344556677","tool":"zz_new"}],
         "accounts":[{"tool":"claude","name":"没有编号"},{"id":"b1b2b3b4b5b6b7b8","tool":"zz_new","name":"新工具的"},{"id":"c1c2c3c4c5c6c7c8","name":"没有工具"},
          {"id":"d1d2d3d4d5d6d7d8","tool":"claude","name":"x"}],
         "reviews":{"claude":"zz_new","zz_new":"codex","codex":"claude","agy":"agy","nope":7}}]}
        """#.utf8))
    let oddA = oddL?.peerLaunchers.first
    check("reviews：不认识的工具、自己评自己的不要", oddA?.reviews == [.codex: .claude], "\(String(describing: oddA?.reviews))")
    check("没有编号、配对的启动器丢掉；没有摘要的模板丢掉；不认识的状态、工具留着（不算连着）；more 不是负的",
          oddL?.peerLaunchers.count == 1 && oddA?.online == false && oddA?.more == 0
          && oddA?.templates.map(\.id) == ["1a1b1c1d"] && oddA?.templates.first?.tool?.isKnown == false && oddA?.templates.first?.line == false)
    check("能挑的账号：没有编号的丢掉；没有那台机器上的名字时就是名字；没有工具的哪个模板都挑不了，不认识的工具只给同一个工具的模板",
          oddA?.accounts?.map(\.id) == ["b1b2b3b4b5b6b7b8", "c1c2c3c4c5c6c7c8", "d1d2d3d4d5d6d7d8"] && oddA?.accounts?.first?.hostName == "新工具的"
          && oddA.flatMap { a in a.templates.first.flatMap { a.accounts(for: $0) } }?.map(\.id) == ["b1b2b3b4b5b6b7b8"])
    // 那台机器上能挑的项目（cca remote projects … --json）
    guard let pd = fixture("remote_projects.json"), let projects = try? DocumentDecoder.decode(RemoteProjectsDoc.self, from: pd) else {
        check("夹具 remote_projects.json", false)
        return
    }
    check("能挑的项目：授权目录、文件夹、前面几个是最近用过的", projects.roots == ["~/srv", "~/work"] && projects.dirs.count == 11 && projects.recent == 2
          && projects.more == 0 && !projects.partial)
    let groups = projects.groups()
    check("分组：最近用过的在前，再照授权目录一组一组，一个都不少、不重复；说法", groups.map(\.root) == [nil, "~/srv", "~/work"] && groups[0].dirs == ["~/srv/api", "~/work/site"]
          && groups[1].dirs.first == "~/srv" && groups[2].dirs.first == "~/work" && groups.flatMap(\.dirs).sorted() == projects.dirs.sorted()
          && groups.map(Texts.projectGroup) == ["最近用过", "~/srv", "~/work"], "\(groups)")
    check("找：路径里带这几个字的，不分大小写、不管两头的空白；空的组不要", projects.groups(filter: " LOG ").map(\.dirs) == [["~/srv/tools/log-viewer"]]
          && projects.groups(filter: "work/").map(\.root) == [nil, "~/work"] && projects.groups(filter: "没有").isEmpty)
    func listed(_ json: String) -> RemoteProjectsDoc? { try? DocumentDecoder.decode(RemoteProjectsDoc.self, from: Data(json.utf8)) }
    let nested = listed(#"{"version":1,"kind":"remote_projects","roots":["~/a","~/a/b"],"dirs":["~/a/b/c","~/a","~/a/b","~/ab","~/a/x"],"recent":9,"more":-1,"partial":true}"#)
    check("授权目录在另一个里面的，算里面那个的；不在哪个里面的归「其他」；recent 不多过列出来的、more 不是负的",
          nested?.recent == 5 && nested?.more == 0 && nested?.partial == true
          && listed(#"{"version":1,"kind":"remote_projects","roots":["~/a","~/a/b"],"dirs":["~/a","~/a/b","~/a/b/c","~/ab","~/a/x"]}"#)?.groups()
              == [RemoteProjectGroup(root: "~/a", dirs: ["~/a", "~/a/x"]), RemoteProjectGroup(root: "~/a/b", dirs: ["~/a/b", "~/a/b/c"]), RemoteProjectGroup(root: "", dirs: ["~/ab"])]
          && Texts.projectGroup(RemoteProjectGroup(root: "", dirs: [])) == "其他")
    check("一个项目怎么写：在授权目录那一组里的写它下面的那一截，授权目录本身说明；最近用过的写名字和在哪",
          [Texts.projectRow("~/srv/tools/log-viewer", in: "~/srv").name, Texts.projectRow("~/srv", in: "~/srv").name, Texts.projectRow("~/srv/api", in: nil).name, Texts.projectRow("/data", in: nil).name]
              == ["tools/log-viewer", "srv", "api", "data"]
          && [Texts.projectRow("~/srv/tools/log-viewer", in: "~/srv").note, Texts.projectRow("~/srv", in: "~/srv").note, Texts.projectRow("~/srv/api", in: nil).note, Texts.projectRow("/data", in: nil).note]
              == [nil, "授权目录本身", "~/srv", "/"])
    check("没列全时说一句", Texts.projectsNote(projects) == nil && nested.flatMap(Texts.projectsNote) == "有的授权目录没有读到，只能选它本身：那台机器可能正在询问是否允许读取"
          && listed(#"{"version":1,"kind":"remote_projects","roots":["~/a"],"dirs":["~/a"],"more":12}"#).flatMap(Texts.projectsNote) == "另外 12 个没有列出来（太多了）")
    let sid = String(repeating: "f7", count: 16)
    let started = try? DocumentDecoder.decode(RemoteLaunchStartDoc.self, from: Data(#"""
        {"version":1,"kind":"remote_launch","id":"\#(sid)","session":{"id":"\#(sid)","short":"f7f7f7f7","where":"peer","peer":"b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1",
         "machine":"office-linux","tool":"claude","name":"工作","host_name":"主力","cwd":"~/srv/api","since_epoch":1794042000,"viewers":0,
         "local_terminal":null,"state":"ok","access":"control","team":"5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"}}
        """#.utf8))
    check("remote launch --json：新会话的编号、它在列表里的那一项（接得上）", started?.id == sid && started?.session?.id == sid
          && started?.session?.place == .peer && started?.session?.attachable == true && started?.session?.machine == "office-linux")
    let unlisted = try? DocumentDecoder.decode(RemoteLaunchStartDoc.self, from: Data(#"{"version":1,"kind":"remote_launch","id":"\#(sid)","session":null}"#.utf8))
    check("还没登记好：session 是 null；没有编号的不算", unlisted?.id == sid && unlisted?.session == nil
          && (try? DocumentDecoder.decode(RemoteLaunchStartDoc.self, from: Data(#"{"version":1,"kind":"remote_launch","session":null}"#.utf8))) == nil
          && (try? DocumentDecoder.decode(RemoteLaunchStartDoc.self, from: Data(#"{"version":1,"kind":"remote","id":"\#(sid)"}"#.utf8))) == nil)
    check("另一台机器上的模板的第二行：文件夹（要挑的说一声）、参数；那台机器上的 cca 是旧版时前面还有模板的账号",
          Texts.remotePeerTemplateDetail(pl[0].templates[0], withAccount: false) == "启动时选项目 · --model opus"
          && Texts.remotePeerTemplateDetail(pl[1].templates[0]) == "个人 · ~/notes")
    check("能挑的账号：这台 Mac 上的名字，和那台机器上叫的不一样时括号里说一声",
          pl[0].accounts?.map(Texts.remotePeerAccount) == ["工作（那台机器上叫「主力」）", "carol", "dave"], "\(pl[0].accounts?.map(Texts.remotePeerAccount) ?? [])")

    // 文字
    check("模板的第二行：文件夹、参数（照 shell 的写法）、另外设的模型这些",
          Texts.remoteTemplateDetail(t[0], dir: Texts.templateAnyDir) == "启动时选项目 · --model opus --append-system-prompt '说中文，改完跑一遍测试'"
          && Texts.remoteTemplateDetail(t[1], dir: "~/srv/jobs") == "~/srv/jobs · 模型 gpt-6.2-sol · 思考强度 high · 快速模式 关"
          && Texts.remoteTemplateDetail(t[2], dir: "~/notes") == "~/notes · --permission-mode plan · 模型 sonnet · 快速模式 开",
          Texts.remoteTemplateDetail(t[2], dir: "~/notes"))
    check("用不了的原因：短的标在名字后面，不认识的也有一句", Texts.remoteTemplateProblem(.noAccount) == "没有账号" && Texts.remoteTemplateProblem(.noRelay) == "不经中转"
          && Texts.remoteTemplateProblem(RemoteTemplateProblem(rawValue: "zz_new")) == "暂不可用"
          && RemoteTemplateProblem.allKnown.allSatisfy { !Texts.remoteTemplateProblemHelp($0).isEmpty && Texts.remoteTemplateProblem($0) != "现在用不了" })
}

/// 新建、修改模板的弹层里的模型、思考强度、快速模式（草稿）
@MainActor func remoteTemplateDraftTests() {
    section("远程启动：模板另外设的模型、思考强度、快速模式")
    guard let d = fixture("remote_templates.json"), let doc = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: d) else {
        check("夹具 remote_templates.json", false)
        return
    }
    let draft = RemoteTemplateDraft(original: doc.template("5e6f7a8b"), name: "x", tool: .codex, dir: "/x", args: "", model: " gpt-6.2-sol ",
                                    effort: "xhigh", fast: true)
    check("草稿：存的时候模型去掉前后的空白，空的是不设", draft.modelToSave == "gpt-6.2-sol"
          && RemoteTemplateDraft(original: nil, name: "x", tool: .claude, dir: "/x", args: "", model: "  ").modelToSave == nil)
    draft.switchTool(.agy, choices: doc.choices(.agy))
    check("换工具：模型清掉；思考强度新的工具也有就留着；新的工具没有快速模式就不设",
          draft.tool == .agy && draft.model.isEmpty && draft.effort == "xhigh" && draft.fast == nil)
    draft.effort = "ultra"
    draft.fast = true
    draft.switchTool(.claude, choices: doc.choices(.claude))
    check("换工具：新的工具没有这一档的思考强度不设；有快速模式的留着", draft.effort == nil && draft.fast == true)
    draft.switchTool(.codex, choices: nil)
    check("换工具：cca 是旧版（没有 choices）：都不设", draft.effort == nil && draft.fast == nil && draft.model.isEmpty)
    let any = RemoteTemplateDraft(original: nil, name: "x", tool: .claude, fixed: false, dir: "", args: "")
    check("启动时选项目的：不用选文件夹就能存，存的时候不给文件夹（选过一个也不给）", any.canSave && any.dirToSave.isEmpty)
    any.fixed = true
    check("固定一个文件夹的：没选不能存", !any.canSave)
    any.dir = "/x"
    let fixedDir = any.dirToSave
    any.fixed = false
    check("选了就能存；换回启动时选，选过的不带", fixedDir == "/x" && any.dirToSave.isEmpty && any.canSave)
}

@MainActor func remoteLaunchModelTests() async {
    remoteTemplateDraftTests()
    section("远程启动：模板和「允许远程启动」")
    guard let helloData = fixture("hello.json"), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let list = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }),
          let templates = fixture("remote_templates.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let hello = String(decoding: helloData, as: UTF8.self)

    // 旧版 cca（hello 没有 remote_launch）：有远程会话，没有远程启动
    do {
        let old = hello.replacingOccurrences(of: #""remote_launch": 1,"#, with: "")
        let t = ScriptedTransport { request, _ in
            if request.arguments == ["_gui", "hello"] { return response(0, stdout: old) }
            if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            if request.arguments.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.selection = .remoteSessions
        let got = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
        m.refreshRemote(manual: true)
        m.refreshRemoteTemplates()
        m.editRemoteTemplate()
        if let phone = m.remote.doc?.peers.first(where: \.web) { m.setRemoteLaunch(phone, false) }
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 remote_launch）：不查模板、不弹模板、不调远程启动的命令、不说启动器",
              got && old != hello && m.remoteAvailable && !m.remoteLaunchAvailable && m.remoteTemplates.doc == nil && m.sheet == nil
              && m.remoteLauncherRunning == nil && !t.requests.contains { $0.arguments.prefix(2) == ["remote", "template"] || $0.arguments.contains("launch") })
        m.shutdown()
    }

    // 3.7.6 的 cca（hello 有 remote_launch、没有 remote_launch_machines）：只有手机能远程启动，没有「新建会话…」
    do {
        let older = hello.replacingOccurrences(of: #""remote_launch_machines": 1,"#, with: "")
        let t = ScriptedTransport { request, _ in
            let a = request.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: older) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.selection = .remoteSessions
        let got = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
        let mini = m.remote.doc?.peers.first { !$0.web && $0.incoming == .control }
        if let mini { m.setRemoteLaunch(mini, true) }
        if let l = m.remote.doc?.peerLaunchers.first { m.newRemoteSession(on: l) }
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("3.7.6 的 cca（hello 没有 remote_launch_machines）：配对过的电脑不能开「允许远程启动」，不给「新建会话…」，不调这两种命令",
              got && older != hello && m.remoteLaunchAvailable && !m.remoteLaunchMachinesAvailable && m.remotePeerLaunchers.isEmpty
              && mini.map { m.remoteLaunchBlocked($0) == "只有手机能远程启动会话" && !m.remoteLaunchOffered($0) } == true && m.sheet == nil
              && !t.requests.contains { $0.arguments.contains("launch") })
        m.shutdown()
    }

    // 4.2.7 及更早的 cca（hello 没有 remote_dirs）：模板必须写文件夹，没有授权目录
    do {
        let older = hello.replacingOccurrences(of: #""remote_dirs": 1,"#, with: "")
        let t = ScriptedTransport { request, _ in
            let a = request.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: older) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.selection = .remoteSessions
        let got = await waitUntil { m.remoteTemplates.doc != nil && !m.remoteLoading && !m.remoteTemplatesLoading }
        m.addRemoteDir()
        m.editRemoteTemplate()
        try? await Task.sleep(nanoseconds: 100_000_000)
        if case .remoteTemplate(let d)? = m.sheet {
            d.name = "网站"
            d.dir = ""
            let empty = d.canSave
            d.dir = "/Users/me/projects/site"
            check("旧版 cca（hello 没有 remote_dirs）：没有授权目录、不调 cca remote dirs；新建的模板要选文件夹才能存",
                  got && older != hello && m.remoteLaunchAvailable && !m.remoteDirsAvailable && m.remoteDirs.isEmpty && d.fixed && !empty && d.canSave
                  && d.dirToSave == "/Users/me/projects/site" && !t.requests.contains { $0.arguments.prefix(2) == ["remote", "dirs"] })
        } else {
            check("旧版 cca：新建模板的弹层", false)
        }
        m.shutdown()
    }

    let box = LaunchScript(templates: templates)
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
        if a.prefix(2) == ["remote", "dirs"], a.count == 4 { return launchUpdated(a[2] == "add" ? "~/work 是授权目录了" : "/Volumes/Work/clients 不是授权目录了") }
        if a == ["remote", "template", "list", "--json"] {
            return box.failList ? response(1, stderr: "读不了模板\n") : response(0, stdout: box.templates)
        }
        if a.prefix(3) == ["remote", "template", "add"], a.count > 4 {
            if let e = box.saveError { return response(1, [.fail(FailEvent(code: .error, message: e))], stderr: e) }
            return launchUpdated("已存好模板「\(a[4])」")
        }
        if a.prefix(3) == ["remote", "template", "rm"] { return launchUpdated("已删掉模板「旧笔记」") }
        if a.count == 5, a.prefix(2) == ["remote", "allow"], a[3] == "launch" {
            if a[4] == "on", !request.grants.contains("remote_launch:" + a[2]) {
                return response(1, [consentEvent("remote_launch", a[2], yes: false), .fail(FailEvent(code: .error, message: "要先同意"))])
            }
            return launchUpdated(a[4] == "on" ? "「备用 iPhone」可以用这台机器上的模板新建会话了" : "「我的 iPhone」不能再用模板新建会话了")
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let prompter = ScriptedPrompter([true])
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let m = makeModel(t, prompter: prompter, scheduler: scheduler)
    await m.start()
    func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "remote" } }
    func templateLists() -> Int { asked().filter { $0 == ["remote", "template", "list", "--json"] }.count }
    func settled() -> Bool { !m.remoteBusy && !m.remoteLoading && !m.remoteTemplatesLoading }
    check("cca 有远程启动（hello.remote_launch）", m.remoteLaunchAvailable)
    check("这一页看不见时不查模板", templateLists() == 0 && m.remoteTemplates.doc == nil)
    m.setMainVisible(true)
    m.selection = .remoteSessions
    check("打开这一页：模板也查一次（cca remote template list --json）",
          await waitUntil { m.remoteTemplates.doc?.templates.count == 3 && m.remote.doc != nil && settled() }, "\(asked())")
    check("列表里说的模板个数对得上：不再查", templateLists() == 1, "\(asked())")
    check("有允许远程启动的手机：说启动器在跑", m.remoteLauncherRunning == true && m.remoteLauncher?.peers == 1)

    // 列表里说的模板个数和手里的对不上（在终端里加过、删过）：跟着列表再查一次模板
    box.templates = templates.replacingOccurrences(of: #""name": "旧笔记""#, with: #""name": "旧笔记（改过）""#)
    m.refreshRemote(manual: false)
    _ = await waitUntil { settled() }
    check("对得上时定时查列表不查模板", templateLists() == 1 && m.remoteTemplates.doc?.template("9c0d1e2f")?.name == "旧笔记", "\(asked())")
    box.templates = #"{"version":1,"kind":"remote_templates","templates":[],"launcher":{"running":true,"templates":0,"peers":1}}"#
    m.refreshRemoteTemplates()
    _ = await waitUntil { settled() && m.remoteTemplates.doc?.templates.isEmpty == true }
    m.refreshRemote(manual: false)
    check("对不上：再查一次模板", await waitUntil { settled() && templateLists() == 3 }, "\(asked())")
    box.templates = templates
    box.failList = true
    m.refreshRemote(manual: true)
    check("查模板查不成：上次查到的照样显示，旁边说原因", await waitUntil { settled() && m.remoteTemplates.error != nil }
          && m.remoteTemplates.doc?.templates.isEmpty == true, m.remoteTemplates.error ?? "nil")
    let failed = templateLists()
    m.refreshRemote(manual: false)
    _ = await waitUntil { settled() }
    check("上次没查成：定时查列表时不跟着一遍遍查模板", templateLists() == failed, "\(asked())")
    box.failList = false
    m.refreshRemote(manual: true)
    check("点「刷新」：又查成了，原因去掉", await waitUntil { settled() && m.remoteTemplates.error == nil && m.remoteTemplates.doc?.templates.count == 3 })

    // 「允许远程启动」
    guard let doc = m.remote.doc, let phone = doc.peers.first(where: \.web), let mini = doc.peers.first(where: { !$0.web && $0.incoming == .control }),
          let spare = remotePeer(#"{"id":"f5f5f5f5f5f5f5f5f5f5f5f5f5f5f5f5","name":"备用 iPhone","incoming":"control","shown":true,"web":true}"#),
          let viewer = remotePeer(#"{"id":"a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6","name":"只看的 iPhone","incoming":"view","shown":true,"web":true}"#) else {
        check("夹具里有手机、别的机器", false)
        return
    }
    check("开关：开着的、能开的不拦；只让看的说原因（cca 也这么查）；cca 有 remote_launch_machines：配对过的电脑也能开",
          phone.launch && m.remoteLaunchBlocked(phone) == nil && m.remoteLaunchBlocked(spare) == nil
          && m.remoteLaunchBlocked(mini) == nil && m.remoteLaunchOffered(mini) && m.remoteLaunchBlocked(viewer)?.contains("看和操作") == true)
    var n = asked().count
    m.setRemoteLaunch(phone, true)
    m.setRemoteLaunch(viewer, true)
    check("没变的、拦着的：不调命令", asked().count == n && !m.remoteBusy)
    m.setRemoteLaunch(phone, false)
    check("关掉：cca remote allow <配对的 id> launch off，不用同意；做完再查一次列表和模板",
          await waitUntil { settled() && asked().count >= n + 3 } && asked()[n] == ["remote", "allow", phone.id, "launch", "off"] && prompter.asked.isEmpty
          && asked()[(n + 1)...].contains(["remote", "list", "--json"]) && asked()[(n + 1)...].contains(["remote", "template", "list", "--json"]),
          "\(asked().suffix(4))")
    check("显示 cca 说的那句话", m.toast?.text.contains("不能再用模板新建会话了") == true, "\(String(describing: m.toast))")
    let on = ["remote", "allow", spare.id, "launch", "on"]
    m.setRemoteLaunch(spare, true)
    check("打开：cca 先要同意（范围是配对的 id），同意了带着授权重跑",
          await waitUntil { settled() && t.requests.filter { $0.arguments == on }.count == 2 }
          && t.requests.filter { $0.arguments == on }.map(\.grants) == [[], ["remote_launch:" + spare.id]]
          && prompter.asked.map(\.grant) == ["remote_launch:" + spare.id], "\(t.requests.filter { $0.arguments == on }.map(\.grants))")
    check("打开了：显示 cca 说的那句话", m.toast?.text.contains("可以用这台机器上的模板新建会话了") == true, "\(String(describing: m.toast))")

    // 新建模板
    m.editRemoteTemplate()
    guard case .remoteTemplate(let draft)? = m.sheet else {
        check("新建模板：弹层", false)
        return
    }
    check("新建：选上现在的工具（账号不在模板里：起会话时挑；模板不分 Team，不选）、启动时选项目；名字空着不能存",
          draft.original == nil && draft.tool == .claude && draft.name.isEmpty && draft.args.isEmpty && !draft.fixed
          && !draft.canSave && m.remoteTemplateTools == [.claude, .codex])
    m.setRemoteTemplateTool(draft, .codex)
    check("换工具", draft.tool == .codex)
    m.setRemoteTemplateTool(draft, .claude)
    draft.name = "  网站：写文档  "
    check("有了名字就能存：不用选文件夹", draft.canSave && draft.dirToSave.isEmpty)
    draft.dir = ""
    draft.fixed = true
    check("换成固定一个文件夹：没选它不能存", !draft.canSave)
    m.hooks.chooseTemplateDirectory = { _ in "/Users/me/projects/docs" }
    m.chooseRemoteTemplateDirectory(draft)
    check("选文件夹", await waitUntil { draft.dir == "/Users/me/projects/docs" } && draft.canSave)
    draft.args = "--model opus --append-system-prompt '说中文"
    box.saveError = "参数里的引号没有配对：拆不开"
    m.saveRemoteTemplate(draft)
    check("参数那一行原样交给 cca 拆；拆不开：cca 说的原因写在弹层里，接着改",
          await waitUntil { !draft.saving && draft.error != nil } && asked().last?.suffix(2) == ["--args-line", "--model opus --append-system-prompt '说中文"]
          && draft.error == "参数里的引号没有配对：拆不开" && m.sheet == .remoteTemplate(draft), "\(asked().suffix(2)) \(draft.error ?? "nil")")
    draft.args = "--model opus --append-system-prompt '说中文，别改测试'"
    box.saveError = "已经有叫「网站：写文档」的模板了"
    m.saveRemoteTemplate(draft)
    let added = ["remote", "template", "add", "--name", "网站：写文档", "--tool", "claude",
                 "--dir", "/Users/me/projects/docs",
                 "--args-line", "--model opus --append-system-prompt '说中文，别改测试'"]
    check("存：名字去掉两头的空白，不带 --team，参数那一行原样放在 --args-line 后面；cca 说不行：原因写在弹层里，接着改",
          await waitUntil { !draft.saving && draft.error == "已经有叫「网站：写文档」的模板了" } && asked().last == added
          && m.sheet == .remoteTemplate(draft), "\(asked().suffix(2)) \(draft.error ?? "nil")")
    box.saveError = nil
    let lists = templateLists()
    m.saveRemoteTemplate(draft)
    check("存好了：弹层关上，说 cca 说的那句话，再查一次列表和模板",
          await waitUntil { m.sheet == nil && !draft.saving && settled() && templateLists() > lists } && draft.error == nil
          && m.toast?.text == "已存好模板「网站：写文档」", "\(asked().suffix(3)) \(String(describing: m.toast))")

    // 授权目录：没写文件夹的模板，对方启动时从它们里面选一个项目
    check("授权目录跟着模板查：路径、还在不在", m.remoteDirsAvailable && m.remoteDirs.map(\.path) == ["/Users/me/projects", "/Volumes/Work/clients"]
          && m.remoteDirs.map(\.exists) == [true, false])
    n = asked().count
    m.addRemoteDir()
    try? await Task.sleep(nanoseconds: 100_000_000)
    check("选文件夹时取消了：不调命令", asked().count == n && !m.remoteBusy, "\(asked().suffix(2))")
    m.hooks.chooseRemoteDir = { _ in "/Users/me/work" }
    m.addRemoteDir()
    check("添加：cca remote dirs add <选的>，做完说一句、再查一次模板", await waitUntil { settled() && asked().count >= n + 3 }
          && asked()[n] == ["remote", "dirs", "add", "/Users/me/work"] && asked()[(n + 1)...].contains(["remote", "template", "list", "--json"])
          && m.toast?.text == "~/work 是授权目录了", "\(asked().suffix(3)) \(String(describing: m.toast))")
    n = asked().count
    if let lost = m.remoteDirs.last { m.removeRemoteDir(lost) }
    check("去掉：cca remote dirs rm <那一个>（不在了的也能去掉）", await waitUntil { settled() && asked().count >= n + 3 }
          && asked()[n] == ["remote", "dirs", "rm", "/Volumes/Work/clients"] && m.toast?.text == "/Volumes/Work/clients 不是授权目录了", "\(asked().suffix(3))")

    // 修改模板
    guard let site = m.remoteTemplates.doc?.template("1a2b3c4d"), let gone = m.remoteTemplates.doc?.template("9c0d1e2f") else {
        check("查到的模板", false)
        return
    }
    m.editRemoteTemplate(site)
    guard case .remoteTemplate(let e)? = m.sheet else {
        check("修改模板：弹层", false)
        return
    }
    check("修改：填好原来的；参数是 cca 拼好的那一行（args_line）",
          e.original?.id == "1a2b3c4d" && e.name == "修 bug" && e.tool == .claude
          && !e.fixed && e.dir.isEmpty && e.args == "--model opus --append-system-prompt '说中文，改完跑一遍测试'" && e.canSave, e.args)
    e.args += " --verbose"
    m.saveRemoteTemplate(e)
    let replaced = ["remote", "template", "add", "--name", "修 bug", "--tool", "claude", "--replace", "1a2b3c4d", "--args-line",
                    "--model opus --append-system-prompt '说中文，改完跑一遍测试' --verbose"]
    check("存修改：带 --replace <编号>，没写文件夹的不带 --dir", await waitUntil { m.sheet == nil && !e.saving && settled() } && asked().contains(replaced), "\(asked().suffix(3))")
    m.editRemoteTemplate(gone)
    if case .remoteTemplate(let g)? = m.sheet {
        check("修改用不了的模板（文件夹不在了）：照样填好原来的，能存（cca 校验，说原因）",
              g.tool == .claude && g.original?.id == "9c0d1e2f" && g.fixed && g.dir == "/Users/me/notes" && g.args == "--permission-mode plan" && g.canSave)
    } else {
        check("修改用不了的模板：弹层", false)
    }
    m.dismissSheet()
    let agyDoc = try? DocumentDecoder.decode(RemoteTemplatesDoc.self, from: Data(
        #"{"version":1,"kind":"remote_templates","templates":[{"id":"0a0b0c0d","name":"agy","tool":"agy","account":"carol@example.com","dir":"/x","args":[]}]}"#.utf8))
    if let agy = agyDoc?.templates.first {
        m.editRemoteTemplate(agy)
        if case .remoteTemplate(let g)? = m.sheet {
            check("模板的工具没启用：换成能选的", g.tool == .claude && g.dir == "/x")
        } else {
            check("模板的工具没启用：弹层", false)
        }
        m.dismissSheet()
    }

    // 删模板
    n = asked().count
    m.removeRemoteTemplate(gone)
    check("删模板：cca remote template rm <编号>，做完说一句、再查一次",
          await waitUntil { settled() && asked().count >= n + 3 } && asked()[n] == ["remote", "template", "rm", "9c0d1e2f"]
          && asked()[(n + 1)...].contains(["remote", "template", "list", "--json"]) && m.toast?.text == "已删掉模板「旧笔记」", "\(asked().suffix(3))")
    m.shutdown()
}

/// 测试里 cca 那一头的 `remote launch`：起不成时说的话、要先问用户的几样（一次问一样：给了几个授权就问到第几样）、起好了给不给新会话（线程安全）
private final class StartScript: @unchecked Sendable {
    private let lock = NSLock()
    private var _fail: String?
    private var _asks: [CcaEvent] = []
    private var _unlisted = false
    private var _noProjects: String?
    /// 问不到能挑哪些项目时说的话
    var noProjects: String? {
        get { lock.withLock { _noProjects } }
        set { lock.withLock { _noProjects = newValue } }
    }
    var asks: [CcaEvent] {
        get { lock.withLock { _asks } }
        set { lock.withLock { _asks = newValue } }
    }
    var fail: String? {
        get { lock.withLock { _fail } }
        set { lock.withLock { _fail = newValue } }
    }
    var unlisted: Bool {
        get { lock.withLock { _unlisted } }
        set { lock.withLock { _unlisted = newValue } }
    }
}

@MainActor func remoteLaunchGuestTests() async {
    section("在配对过的另一台机器上新建会话（9.5）")
    guard let helloData = fixture("hello.json"), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let list = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }),
          let templates = fixture("remote_templates.json").map({ String(decoding: $0, as: UTF8.self) }),
          let projects = fixture("remote_projects.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let hello = String(decoding: helloData, as: UTF8.self)
    let sid = String(repeating: "f7", count: 16)
    let session = #"{"id":"\#(sid)","short":"f7f7f7f7","where":"peer","peer":"b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1","machine":"office-linux","tool":"claude","name":"工作","host_name":"主力","cwd":"~/srv/api","since_epoch":1794042000,"viewers":0,"local_terminal":null,"state":"ok","access":"control","team":"5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"}"#
    let box = StartScript()
    let t = ScriptedTransport { request, _ in
        let a = request.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: state) }
        if a.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
        if a == ["remote", "template", "list", "--json"] { return response(0, stdout: templates) }
        if a.prefix(2) == ["remote", "projects"] {
            guard let e = box.noProjects else { return response(0, stdout: projects) }
            return response(67, [.fail(FailEvent(code: .error, message: e))], stderr: e + "\n")
        }
        if a.prefix(2) == ["remote", "launch"] {
            if let e = box.fail { return response(67, [.fail(FailEvent(code: .error, message: e))], stderr: e + "\n") }
            if box.asks.indices.contains(request.grants.count) {
                let e = "没有启动，要你先确认"
                return response(2, [box.asks[request.grants.count], .fail(FailEvent(code: .error, message: e))], stderr: e + "\n")
            }
            return response(0, stdout: #"{"version":1,"kind":"remote_launch","id":"\#(sid)","session":"# + (box.unlisted ? "null" : session) + "}")
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let p = ScriptedPrompter([], picks: [nil, 0, 1])
    let m = makeModel(t, prompter: p, scheduler: scheduler)
    await m.start()
    func launches() -> [[String]] { t.requests.map(\.arguments).filter { $0.prefix(2) == ["remote", "launch"] } }
    func listings() -> [[String]] { t.requests.map(\.arguments).filter { $0.prefix(2) == ["remote", "projects"] } }
    func lists() -> Int { t.requests.filter { $0.arguments.prefix(2) == ["remote", "list"] }.count }
    m.setMainVisible(true)
    m.selection = .remoteSessions
    check("列表里有别的机器上允许这台 Mac 远程启动的（cca 有 remote_launch_machines）",
          await waitUntil { m.remote.doc != nil && !m.remoteLoading } && m.remoteLaunchMachinesAvailable
          && m.remotePeerLaunchers.map(\.machine) == ["office-linux", "home-mini"])
    guard let office = m.remotePeerLaunchers.first, let home = m.remotePeerLaunchers.last else {
        check("启动器", false)
        return
    }
    m.newRemoteSession(on: home)
    check("那台机器暂时没连着服务器：不开弹层", m.sheet == nil)
    m.newRemoteSession(on: office)
    guard case .remoteLaunch(let d)? = m.sheet else {
        check("新建会话：弹层", false)
        return
    }
    check("弹层：那台机器的模板；有两个时不先选，选了才能起；还没选模板时没有账号可挑", d.launcher == office && d.template == nil && !d.canStart
          && d.choices?.isEmpty == true && d.account == nil)
    m.chooseRemoteTemplate(d, "4d4d4d4d")
    d.line = "顺便看看日志"
    check("写了文件夹的模板：不用挑项目，不去问那台机器", !d.picksProject && !d.projectsLoading && d.sentDir == nil && listings().isEmpty)
    check("选了 codex 的模板：那台机器上 codex 的账号只有一个，先选上；不能带开场白的模板：写了也不带",
          d.choices?.map(\.id) == ["a3a3a3a3a3a3a3a3"] && d.account == "a3a3a3a3a3a3a3a3" && d.sentAccount == "a3a3a3a3a3a3a3a3" && d.canStart && d.sentLine == nil)
    let noReviewer = d.reviewer == nil
    d.review = true
    check("codex 的模板：那台机器上还没选 Codex 的会话由谁评审，不给「并行评审」，打开着也不带", noReviewer && !d.sentReview)
    d.review = false
    box.noProjects = "没问到：那台机器上还没有授权目录"
    m.chooseRemoteTemplate(d, "2b2b2b2b")
    check("换成 claude 的模板：codex 的账号不要了；claude 的账号有两个，不先选，选了才能起",
          d.choices?.map(\.id) == ["a1a1a1a1a1a1a1a1", "a2a2a2a2a2a2a2a2"] && d.account == nil && !d.canStart)
    let asking = d.picksProject && d.projectsLoading
    check("这个模板没写文件夹：去问那台机器有哪些项目（cca remote projects <配对的 id> --json）；问不到：原因写在弹层里",
          await waitUntil { !d.projectsLoading } && asking && listings() == [["remote", "projects", office.peer, "--json"]]
          && d.projects == nil && d.projectsError == "没问到：那台机器上还没有授权目录" && m.sheet == .remoteLaunch(d), "\(listings()) \(d.projectsError ?? "nil")")
    box.noProjects = nil
    m.loadRemoteProjects(d)
    check("再问一次：问到了，好几个时不先选", await waitUntil { !d.projectsLoading && d.projects != nil } && d.projectsError == nil && d.projects?.dirs.count == 11
          && d.project == nil && listings().count == 2)
    d.account = "a2a2a2a2a2a2a2a2"
    let withoutProject = d.canStart
    d.project = "~/srv/api"
    check("没选项目不能起，选了才能；起的时候带上选的", !withoutProject && d.canStart && d.sentDir == "~/srv/api")
    m.chooseRemoteTemplate(d, "4d4d4d4d")
    let fixedOne = d.sentDir
    m.chooseRemoteTemplate(d, "2b2b2b2b")
    check("换成写了文件夹的模板：不带项目；换回来：选的还在，不再问一遍", fixedOne == nil && d.sentDir == "~/srv/api" && listings().count == 2 && d.account == nil)
    check("claude 的模板能打开并行评审（由那台机器上选好的 ChatGPT 账号），默认关着；下面一句说对话会发给谁", d.reviewer == .codex && !d.sentReview
          && Texts.reviewLaunchNote(.codex) == "每做完一轮，请那台机器上选好的 ChatGPT 账号看一遍，做很久的一轮中途也看：对话会发给它，用这个账号的额度。只对这次启动的会话生效。")
    d.account = "a3a3a3a3a3a3a3a3"
    check("选的不是这个模板能挑的：不能起", !d.canStart)
    d.account = "a2a2a2a2a2a2a2a2"
    d.choose(template: "2b2b2b2b")
    check("选了账号，再选一次同一个模板：账号留着", d.account == "a2a2a2a2a2a2a2a2" && d.canStart)
    d.account = "a1a1a1a1a1a1a1a1"
    d.line = "  先跑一遍测试 "
    check("能带开场白的：去掉两头的空白", d.sentLine == "先跑一遍测试" && d.sentAccount == "a1a1a1a1a1a1a1a1")
    box.fail = "没起成：模板在那台机器上改过了：刷新一下再起"
    let before = lists()
    m.startRemoteLaunch(d)
    let want = ["remote", "launch", office.peer, "2b2b2b2b", "--digest", "0a1b2c3d4e5f6a7b", "--size", "120x36", "--dir", "~/srv/api",
                "--account", "a1a1a1a1a1a1a1a1", "--line", "先跑一遍测试", "--json"]
    check("起：带着列表里的摘要、终端的大小（还没开过终端：120x36）、挑的项目和账号、开场白；起不成：cca 说的原因写在弹层里，列表再查一次，不开终端",
          await waitUntil { !d.starting && d.error != nil && lists() > before && !m.remoteLoading } && launches() == [want]
          && d.error == "没起成：模板在那台机器上改过了：刷新一下再起" && m.sheet == .remoteLaunch(d) && m.remoteTerminals.isEmpty,
          "\(launches()) \(d.error ?? "nil")")
    check("那台机器不起：再问一遍有哪些项目（选的可能不在了），选着的还在就留着，原因照样写着",
          await waitUntil { listings().count == 3 && !d.projectsLoading } && d.project == "~/srv/api" && d.error != nil && d.projectsError == nil, "\(listings().count)")
    box.fail = nil
    m.startRemoteLaunch(d)
    check("起好了：弹层关上，在这一页里开一个终端接入新会话（能操作）",
          await waitUntil { m.sheet == nil && !d.starting && m.remoteTerminals.count == 1 } && d.error == nil && !launches().contains { $0.contains("--review") }
          && m.remoteTerminal?.session.id == sid && m.remoteTerminal?.readOnly == false && m.selection == .remoteSessions && launches().count == 2,
          "\(launches())")
    // 起好了，45 秒里服务器上一直没有它（cca 给的 session 是 null）：说一句，不接
    box.unlisted = true
    m.newRemoteSession(on: office)
    if case .remoteLaunch(let d2)? = m.sheet {
        d2.choose(template: "4d4d4d4d")
        m.startRemoteLaunch(d2)
        check("起好了但还没在服务器上登记好：弹层关上、说一句，不开终端",
              await waitUntil { m.sheet == nil && !d2.starting } && m.remoteTerminals.count == 1 && m.toast?.text.contains("还没在服务器上完成登记") == true
              && launches().last == ["remote", "launch", office.peer, "4d4d4d4d", "--digest", "1122334455667788", "--size", "120x36",
                                     "--account", "a3a3a3a3a3a3a3a3", "--json"],
              "\(launches().last ?? []) \(String(describing: m.toast))")
    } else {
        check("再开一次弹层", false)
    }
    // 正在起的时候关掉了弹层：照样起完；没起成就弹一条提示说原因（弹层没了）
    box.fail = "没起成：那台机器上开着的会话太多了：先结束几个"
    m.newRemoteSession(on: office)
    if case .remoteLaunch(let d3)? = m.sheet {
        m.chooseRemoteTemplate(d3, "2b2b2b2b")
        _ = await waitUntil { d3.projects != nil }
        d3.project = "~/work/site"
        d3.account = "a2a2a2a2a2a2a2a2"
        check("再开一次弹层：「并行评审」是关着的（不记）", !d3.review)
        d3.review = true
        m.startRemoteLaunch(d3)
        m.dismissSheet()
        check("正在起的时候关掉了弹层：没起成弹一条提示，说 cca 给的原因",
              await waitUntil { !d3.starting } && m.sheet == nil && m.toast?.text == "没起成：那台机器上开着的会话太多了：先结束几个"
              && m.toast?.style == .warning && m.remoteTerminals.count == 1 && launches().count == 4,
              "\(String(describing: m.toast)) \(launches().count)")
        check("打开了「并行评审」：带 --review", launches().last?.suffix(4) == ["--account", "a2a2a2a2a2a2a2a2", "--review", "--json"], "\(launches().last ?? [])")
    } else {
        check("再开一次弹层（中途关掉的）", false)
    }
    // 那台机器启动前发现了可以照样启动的风险：弹对话框问。不启动的弹层留着、不算失败；照样启动的带着授权重跑，几样一样一样地问
    box.fail = nil
    box.unlisted = false
    let shared = #"{"v":1,"ev":"consent","item":"risk_conflict","scope":"0a0b0c0d","grant":"risk_conflict:0a0b0c0d","title":"两个账号共用一个出口","question":"仍然启动吗？","detail":"","severity":"warn","default":"no","refuse":"不启动","choices":[{"grant":"risk_conflict:0a0b0c0d","label":"这次照样启动"}]}"#
    box.asks = [EventLog.parseLine(Data(shared.utf8))].compactMap { $0 } + (fixture("events_remote_launch.jsonl").map(EventLog.parse) ?? []).prefix(1)
    m.newRemoteSession(on: office)
    if case .remoteLaunch(let d4)? = m.sheet, box.asks.compactMap(\.consent).count == 2 {
        d4.choose(template: "4d4d4d4d")
        let toast = m.toast, n = launches().count
        m.startRemoteLaunch(d4)
        check("那台机器启动前发现了风险：弹对话框问；选「不启动」：弹层留着（能换一个账号），不写原因、不弹提示",
              await waitUntil { !d4.starting } && p.asked.map(\.title) == ["两个账号共用一个出口"] && m.sheet == .remoteLaunch(d4) && d4.error == nil && d4.canStart
              && (m.toast == nil || m.toast == toast) && launches().count == n + 1, "\(p.asked.map(\.title)) \(d4.error ?? "nil")")
        m.closeAllRemoteTerminals()
        m.startRemoteLaunch(d4)
        check("照样启动：带着选的那一种授权重跑，接着问下一样，都同意了就起、接进去",
              await waitUntil { m.sheet == nil && !d4.starting && m.remoteTerminals.count == 1 } && d4.error == nil
              && p.asked.map(\.title) == ["两个账号共用一个出口", "两个账号共用一个出口", "这个项目刚换过账号"]
              && t.requests.filter { $0.arguments.prefix(2) == ["remote", "launch"] }.suffix(3).map(\.grants)
                 == [[], ["risk_conflict:0a0b0c0d"], ["risk_conflict:0a0b0c0d", "risk_conflict.mute:1a2b3c4d"]],
              "\(p.asked.map(\.title)) \(t.requests.suffix(4).map(\.grants)) \(d4.error ?? "nil")")
    } else {
        check("再开一次弹层（要先问的）", false)
    }
    // 那台机器上的 cca 是旧版（peer_launchers 里没有 accounts）：模板用它自己的账号，不用挑、不带 --account
    let oldHost = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"""
        {"version":1,"kind":"remote","sessions":[],"peers":[],"peer_launchers":[{"id":"6a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6b","peer":"b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1",
         "machine":"office-linux","state":"ok","more":0,"accounts":null,"templates":[{"id":"2b2b2b2b","digest":"0a1b2c3d4e5f6a7b","name":"修 bug","tool":"claude",
         "account":"工作","host_account":"主力","dir":"~/srv/api","args":"","line":true}]}]}
        """#.utf8))
    if let l = oldHost?.peerLaunchers.first {
        let od = RemoteLaunchDraft(launcher: l, template: "2b2b2b2b")
        check("那台机器上的 cca 是旧版：不用挑账号（模板用它自己的），选了模板就能起，不带 --account",
              od.choices == nil && od.account == nil && od.sentAccount == nil && od.canStart)
    } else {
        check("旧版的启动器", false)
    }
    // 只有一个项目能挑时先选上；刷新以后选着的没有了就不要了
    let one = RemoteLaunchDraft(launcher: office, template: "2b2b2b2b")
    func offer(_ dirs: String) -> RemoteProjectsDoc? {
        try? DocumentDecoder.decode(RemoteProjectsDoc.self, from: Data(#"{"version":1,"kind":"remote_projects","roots":["~/srv"],"dirs":[\#(dirs)]}"#.utf8))
    }
    if let single = offer(#""~/srv""#), let two = offer(#""~/srv","~/srv/api""#) {
        one.take(single)
        let first = one.project
        one.take(two)
        let kept = one.project
        one.project = "~/srv/api"
        one.take(single)
        check("只有一个能挑时先选上；刷新：还在的留着，没有了的不要", first == "~/srv" && kept == "~/srv" && one.project == "~/srv")
        one.project = "~/srv/gone"
        one.take(two)
        check("选着的没有了、又有好几个能挑：要重新选", one.project == nil && !one.canStart)
    } else {
        check("能挑的项目", false)
    }
    m.shutdown()
}
