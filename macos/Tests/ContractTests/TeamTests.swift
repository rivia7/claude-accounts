import Foundation

private let teamA = "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"
private let teamB = "c7e1a4b2d39f40718e5a6c7d8b9f0a1e"

/// Team（PROTOCOL 2.1 的 `hello.team`，2.2 的 `config.teams`、账号的 `team`，4.14 的 `cca team`）：只在 --full（手写的 Tests/Fixtures）里跑
func teamFixtureTests() {
    section("Team")
    if let h = loadFixture(HelloDoc.self, "hello.json") {
        check("hello：team（cca 有 Team）", h.team == 1 && h.team == TeamAPI.version)
    }
    if let h = loadFixture(HelloDoc.self, "hello_nocodex_notinstalled.json") {
        check("hello：旧版 cca 没有 team", h.team == nil)
    }
    if let s = loadFixture(StateDoc.self, "state.json") {
        let teams = s.config?.teams ?? []
        check("state：config.teams 照加入的先后，编号是空的不算", teams.map(\.name) == ["书房组", "设计组"] && teams.map(\.id) == [teamA, teamB])
        check("state：这台设备是书房组的管理员，配置同步着、给了它 3 个账号",
              teams.first?.isAdmin == true && teams.first?.state == .ok && teams.first?.state.failing == false && teams.first?.seq == 4
              && teams.first?.accounts == 3 && teams.first?.host == "team.example.com:18445" && teams.first?.device == "studio-mac"
              && teams.first?.joinedEpoch == 1793900000)
        check("state：被设计组的管理员移除了（要用户知道，有 cca 给的原因）",
              teams.last?.isAdmin == false && teams.last?.state == .removed && teams.last?.state.failing == true
              && teams.last?.error?.contains("被「设计组」的管理员移除了") == true)
        let carol = s.account(AccountRef(tool: .claude, key: "carol@example.com"))
        let bob = s.account(AccountRef(tool: .claude, key: "工作(bob@example.com)"))
        let dave = s.account(AccountRef(tool: .claude, key: "测试(dave@example.com)"))
        check("state：bob、carol 是书房组给的，经它的服务器同步；dave 不是哪个 Team 给的",
              bob?.team == teamA && bob?.hub == .team && carol?.team == teamA && carol?.hub == .team && dave != nil && dave?.team == nil)
        let quiet = Account.sample(["key": "x@example.com", "team": teamA, "hub": NSNull()])
        check("不经服务器同步的（关掉了设备统计）：hub 是 nil，team 照样有", quiet.hub == nil && quiet.team == teamA)
        check("state：carol 的别名被书房组的管理员锁定了（不能改）；dave 的没有；旧版 cca 没有这一项是没锁定",
              carol?.aliasLocked == true && dave?.aliasLocked == false
              && loadFixture(StateDoc.self, "state_cost_sync.json")?.allAccounts.allSatisfy { !$0.aliasLocked } == true)
        let all = s.allAccounts
        check("按 Team 筛选：全部、某个 Team 的、不在 Team 里的",
              all.filter(TeamFilter.all.includes).count == all.count && all.filter(TeamFilter.team(teamA).includes).map(\.key) == ["工作(bob@example.com)", "carol@example.com", "grace@example.com"]
              && all.filter(TeamFilter.team(teamB).includes).isEmpty && all.filter(TeamFilter.outside.includes).count == all.count - 3)
        check("筛选项的名字：Team 的名字；不在了的 Team 写编号的开头", Texts.teamFilter(.all, teams: teams) == "全部账号"
              && Texts.teamFilter(.team(teamA), teams: teams) == "书房组" && Texts.teamFilter(.team("0123456789abcdef"), teams: teams) == "01234567"
              && Texts.teamFilter(.outside, teams: teams) == "不在 Team 里的")
        check("Team 的状态那一句照 cca 给的说（不说第几版）", Texts.teamState(teams[0]) == "配置已同步" && Texts.teamState(teams[1]).contains("被「设计组」的管理员移除了")
              && Texts.teamSummary(teams[0]) == "设备名 studio-mac · 已分配 3 个账号 · team.example.com:18445")
        check("state：书房组有两个入口，这台设备直接连着服务器；设计组没有这一项（用不了入口、旧版 cca）：不给入口的那几样",
              teams[0].entries == ["entry.example.com:18445", "198.51.100.7:18446"] && teams[0].via == nil && teams[1].entries == nil
              && Texts.teamEntries(teams[0]) == "入口 2 个 · 这台 Mac 现在直接连接服务器" && Texts.teamEntries(teams[1]) == nil)
    }
    func teamRow(_ more: String) -> TeamEntry? {
        try? JSONDecoder().decode(TeamEntry.self, from: Data((#"{"id":"ab","name":"x","role":"member","#  + more + "}").utf8))
    }
    check("config.teams 的 entries、via：经入口连着时说经哪个；没同步成、不知道走哪条路时只说有几个；还没有入口不说（但有「手动添加入口地址…」）；null 是用不了",
          teamRow(#""state":"ok","entries":["a.example.com:1"],"via":"a.example.com:1""#).flatMap(Texts.teamEntries) == "入口 1 个 · 这台 Mac 现在经 a.example.com:1 连接服务器"
          && teamRow(#""state":"error","entries":["a.example.com:1","b.example.com:2"],"via":null"#).flatMap(Texts.teamEntries) == "入口 2 个"
          && teamRow(#""state":"ok","entries":[],"via":null"#)?.entries == [] && teamRow(#""state":"ok","entries":[],"via":null"#).flatMap(Texts.teamEntries) == nil
          && teamRow(#""state":"ok","entries":null,"via":null"#)?.entries == nil && teamRow(#""state":"ok""#)?.entries == nil)
    teamBrowserFixtureTests()
    if let s = loadFixture(StateDoc.self, "state_cost_sync.json") {
        check("旧版 cca 的 state（没有 config.teams、账号的 team）：不在任何 Team 里", s.config?.teams.isEmpty == true && s.allAccounts.allSatisfy { $0.team == nil })
    }
    check("筛选记在设置里的写法：来回不变；不认识的当全部",
          [TeamFilter.all, .team(teamA), .outside].allSatisfy { TeamFilter(stored: $0.stored) == $0 } && TeamFilter(stored: nil) == .all
          && TeamFilter(stored: "later") == .all && TeamFilter(stored: "team:") == .all)
    let twoTools = #"{"team":"ab","accounts":{"claude":{"x@example.com":"US-A"},"codex":{"x@example.com":"US-A"}},"aliases":{"x@example.com":"team-3"}"#
    let perTool = try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data((twoTools + #","tool_aliases":{"claude":{"x@example.com":"team-3"},"codex":{"x@example.com":"team-1"}}}"#).utf8))
    let flatOnly = try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data((twoTools + "}").utf8))
    check("team devices：旧版 cca 没有 alias_lock 时是 nil（App 不给锁定的开关）", flatOnly != nil && flatOnly?.aliasLock == nil && perTool?.aliasLock == nil)
    if let e = loadFixture(TeamDevicesDoc.self, "team_devices.json")?.entries, e.list.count == 2 {
        check("team devices：入口（entries）：地址、在不在转连接、这台设备把它装在了哪台；旧版 cca 没有这一项、用不了入口的 Team 是 nil（App 不给「入口」这一块）",
              e.list.map(\.host) == ["entry.example.com:18445", "198.51.100.7:18446"] && e.list[0].state == .ok && e.list[0].target == "root@entry.example.com"
              && e.list[0].key == "9f3c1a7be2d40586" && e.list[1].state == .quiet && e.list[1].target == nil && !e.list[0].using && !e.list[0].stale
              && e.max == 8 && !e.full && e.direct && e.server == "team.example.com:18445" && e.leftovers.isEmpty && e.notes.isEmpty
              && flatOnly?.entries == nil
              && (try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data(#"{"team":"ab","entries":null}"#.utf8)))?.entries == nil)
        check("入口那一行：地址、状态（和终端里说的一样）；装在地址里的那一台时不再说一遍；有一阵没连上服务器的说多久了",
              Texts.teamEntryLine(e.list[0], now: 1794042000) == "entry.example.com:18445 · 在转连接"
              && Texts.teamEntryLine(e.list[1], now: 1794042000) == "198.51.100.7:18446 · 25 分钟没连上服务器了",
              Texts.teamEntryLine(e.list[1], now: 1794042000))
    } else {
        check("team devices：夹具里有入口", false)
    }
    let oddEntries = try? JSONDecoder().decode(TeamEntries.self, from: Data(#"""
        {"server":"s.example.com:1","direct":false,"max":2,"entries":[
          {"n":1,"host":"a.example.com:1","url":"https://a.example.com:1","id":null,"state":"unknown","seen_epoch":null,"using":true,"target":null,"stale":false},
          {"n":2,"host":"b.example.com:2","url":"https://b.example.com:2","id":"00112233445566ff","state":"later-state","seen_epoch":0,"using":false,"target":"root@192.0.2.10","stale":true},
          {"n":3,"host":"","url":""}],
         "leftovers":[{"host":"c.example.com:3","id":"ffeeddccbbaa9988","target":"ops@c.example.com"}],"notes":["有入口还指着原来的服务器","",3]}
        """#.utf8))
    check("入口：成员的设备不知道编号、问不到状态（只有地址）；不认识的状态照问不到显示；没有地址的一行不要；加满了；装在别的地址上的说哪台；留在那台机器上的、提醒照 cca 给的",
          oddEntries?.list.count == 2 && oddEntries?.list[0].key == nil && oddEntries?.list[0].state == .unknown && oddEntries?.list[0].using == true && oddEntries?.direct == false
          && oddEntries?.list[1].state.isKnown == false && oddEntries?.full == true && oddEntries?.notes == ["有入口还指着原来的服务器"]
          && oddEntries.map { Texts.teamEntryLine($0.list[0], now: 0) } == "a.example.com:1 · 这台 Mac 现在经它连接"
          && oddEntries.map { Texts.teamEntryLine($0.list[1], now: 0) } == "b.example.com:2 · 经 SSH 装在 root@192.0.2.10 · 还指向原来的服务器"
          && oddEntries.map { Texts.teamEntryLeftover($0.leftovers[0]) } == "c.example.com:3 已经不是入口，程序还装在 ops@c.example.com 上")
    let noFwd = try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data((twoTools + #","mail_forwarders":[]}"#).utf8))
    check("team devices：信任的转发中转（3.7.11 起 mail_forwarders）：空的是一个都不信；旧版 cca 没有这一项是 nil（App 不给这一行）",
          flatOnly?.mailForwarders == nil && noFwd?.mailForwarders == [] && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.mailForwarders == ["relay.example.com"])
    check("team devices：单独给账号的转发中转（3.8.0 起 account_forwarders）：邮箱 → 名单；旧版 cca 没有这一项是 nil（App 不给「单独给一个账号…」）",
          flatOnly?.accountForwarders == nil && noFwd?.accountForwarders == nil
          && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.accountForwarders == ["grace@example.com": ["b.example.net"]])
    check("命令码：同意项 team_forwarders、失败原因 mail_team 是认得的", ConsentItem.allKnown.contains(.teamForwarders) && FailCode.allKnown.contains(.mailTeam))
    check("team devices：收登录邮件的 Gmail（3.8.0 起 account_gmail）：邮箱 → 地址（不带应用专用密码）；旧版 cca 没有这一项是 nil（App 不给这一块）；结果码 team_mail 是认得的",
          flatOnly?.accountGmail == nil && noFwd?.accountGmail == nil
          && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.accountGmail == ["grace@example.com": "grace-inbox@example.com"]
          && ResultCode.allKnown.contains(.teamMail))
    let noDefault = try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data((twoTools + #","account_gmail":{},"default_gmail":{"user":null,"off":[]}}"#).utf8))
    check("team devices：默认收登录邮件的 Gmail（4.1.17 起 default_gmail）：地址（没有默认的是 null）和不用它的账号；旧版 cca 没有这一项是 nil（App 不给那一行）",
          flatOnly?.defaultGmail == nil && noFwd?.defaultGmail == nil && noDefault?.defaultGmail == TeamDefaultGmail(user: nil)
          && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.defaultGmail == TeamDefaultGmail(user: "team-inbox@example.com", off: ["carol@example.com"]))
    let onlyDefault = try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data(#"{"version":1,"kind":"team_devices","team":"\#(teamA)","accounts":{},"account_gmail":{},"default_gmail":{"user":"team-inbox@example.com","off":[]}}"#.utf8))
    check("team devices：账号都去掉了、默认的那个 Gmail 还在：「收登录邮件的 Gmail」照样放（看得到、去得掉）；什么都没设过的不算",
          onlyDefault?.accountList.isEmpty == true && onlyDefault?.hasTeamGmail == true && noDefault?.hasTeamGmail == false && flatOnly?.hasTeamGmail == false
          && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.hasTeamGmail == true)
    check("team devices：登录密码（3.8.9 起 login_passwords）：工具 → 设了的邮箱（不带密码；登录用密码的工具都列上，没设的是空的）；旧版 cca 没有这一项是 nil（App 不给这一块）；结果码 team_password 是认得的",
          flatOnly?.loginPasswords == nil && noFwd?.loginPasswords == nil
          && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.loginPasswords == ["codex": ["frank@example.com"], "agy": []]
          && ResultCode.allKnown.contains(.teamPassword))
    let phoneHostSet = IOSHost(ssh: "ops@192.0.2.22", configHome: "~/.config/swipt/cli/*", resolver: "~/bin/find-phone",
                               keyFingerprint: "SHA256:7r1Zq0mVnKcXo3TtB9yLw2HsUjEaFdGpRiQxCvN5bM8", hostFingerprint: "SHA256:Qe4WkT8uYpOzA1sDfGhJ6lKxC3vBnM0rIqLw9EtXyZ2")
    check("team devices：登录用的 iPhone（4.1.11 起 ios_login）：邮箱 → 设备名、怎么连那些手机；旧版 cca 没有这一项是 nil（App 不给这一块）；结果码 team_ios 是认得的",
          flatOnly?.iosLogin == nil && loadFixture(TeamDevicesDoc.self, "team_devices.json")?.iosLogin
            == TeamIOSLogin(devices: ["grace@example.com": "iPhone-SE3-2", "frank@example.com": "iPhone-SE3-1"], host: phoneHostSet, auto: true)
          && ResultCode.allKnown.contains(.teamIOS))
    let older = #"{"devices":{"grace@example.com":"iPhone-SE3-2"},"ssh":null,"config_home":"~/x"}"#
    check("4.1.11、4.1.12 的 cca 只有地址和目录：默认走不走手机是 nil（App 不给「照这台 Mac 上的写」和那个开关）",
          (try? JSONDecoder().decode(TeamIOSLogin.self, from: Data(older.utf8))) == TeamIOSLogin(devices: ["grace@example.com": "iPhone-SE3-2"], host: IOSHost(configHome: "~/x")))
    let there = (try? JSONDecoder().decode(TeamIOSLogin.self, from: Data(#"{"devices":{},"ssh":"ops@192.0.2.22","resolver":"~/bin/find-phone","resolver_over_ssh":true,"auto":true}"#.utf8)))?.host
    check("设备解析程序在手机接着的那台 Mac 上（4.2.2 起的 resolver_over_ssh）：旧版 cca 没有这一项当作在各台设备上；怎么连那一行、最下面的说明跟着它说，没写程序的不说",
          there == IOSHost(ssh: "ops@192.0.2.22", resolver: "~/bin/find-phone", resolverOverSSH: true) && phoneHostSet.resolverOverSSH == false
          && there.map(Texts.teamIOSHost) == "这些 iPhone 接在 ops@192.0.2.22 上（那台 Mac 上的设备解析程序 ~/bin/find-phone）"
          && there.map(Texts.teamIOSProgram) == "设备解析程序在那台 Mac 上运行，各台设备不用装。"
          && Texts.teamIOSProgram(phoneHostSet).hasPrefix("设备解析程序在各台设备上运行，那里装了、有人同意过才用；") && Texts.teamIOSProgram(IOSHost(ssh: "ops@192.0.2.22")).isEmpty)
    let grace = TeamAccount(tool: .claude, email: "grace@example.com", node: "US-C", alias: "team-1")
    check("登录用的 iPhone 那几行：账号在哪台上登录；那些手机怎么连，没写地址的说清楚各台设备照自己配的",
          Texts.teamAccountIOS(grace, "iPhone-SE3-2") == "team-1（grace@example.com）在 iPhone-SE3-2 上登录"
          && Texts.teamIOSHost(phoneHostSet) == "这些 iPhone 接在 ops@192.0.2.22 上（Swipt 配置目录 ~/.config/swipt/cli/*、带着 SSH 私钥和主机密钥、设备解析程序 ~/bin/find-phone）"
          && Texts.teamIOSHost(IOSHost(ssh: "ops@192.0.2.22", keyFingerprint: "SHA256:x")) == "这些 iPhone 接在 ops@192.0.2.22 上（带着 SSH 私钥）"
          && Texts.teamIOSHost(IOSHost(ssh: "ops@192.0.2.22", sshKey: "~/.ssh/phones")) == "这些 iPhone 接在 ops@192.0.2.22 上（SSH 私钥 ~/.ssh/phones）"
          && Texts.teamIOSHost(IOSHost(hubPort: 9000)) == "没写这些 iPhone 接在哪台 Mac 上：各台设备照自己配的（Device Hub 端口 9000）"
          && Texts.teamIOSHost(IOSHost()) == "没写这些 iPhone 接在哪台 Mac 上：各台设备照自己配的")
    check("team devices：别名按工具（同一个邮箱在 Claude、Codex 里叫得不一样）；旧版 cca 没有 tool_aliases 时用按邮箱的",
          perTool?.accountList.map(\.alias) == ["team-3", "team-1"] && flatOnly?.accountList.map(\.alias) == ["team-3", "team-3"])
    let mixed = #"{"team":"ab","accounts":{"codex":{"z@example.com":"US-A"},"claude":{"a@example.com":"US-A","b@example.com":"US-B","c@example.com":"US-A","d@example.com":"US-A","e@example.com":"US-A"}},"aliases":{},"tool_aliases":{"claude":{"a@example.com":"team-10","b@example.com":"team-2","d@example.com":"Work","e@example.com":"team-1"},"codex":{"z@example.com":"team-1"}}}"#
    check("team devices：账号先照工具、再照别名排（team-2 在 team-10 前面），没有别名的在后",
          (try? JSONDecoder().decode(TeamDevicesDoc.self, from: Data(mixed.utf8)))?.accountList.map(\.spec)
            == ["claude:e@example.com", "claude:b@example.com", "claude:a@example.com", "claude:d@example.com", "claude:c@example.com", "codex:z@example.com"])
    let co = try? JSONDecoder().decode(TeamEntry.self, from: Data(#"{"id":"ab","name":"x","role":"member","coadmin":true,"state":"ok"}"#.utf8))
    check("别的管理员（3.6.15 起 coadmin）：能管理、不是建 Team 的那台；旧版 cca 没有这一项是成员",
          co?.isAdmin == true && co?.isOwner == false && loadFixture(StateDoc.self, "state.json")?.config?.teams.first?.isOwner == true
          && loadFixture(StateDoc.self, "state.json")?.config?.teams.last?.isAdmin == false)
    let fxTeams = loadFixture(StateDoc.self, "state.json")?.config?.teams
    let odd = try? JSONDecoder().decode(TeamEntry.self, from: Data(#"{"id":"ab","name":"x","role":"member","state":"ok","server_update":"x"}"#.utf8))
    // cca 要的级别是几不写死在这里（SERVER_NEED 加了一、夹具跟着改时这条不用改）：解出来比服务器的级别（夹具里是 0）高
    check("服务器要更新（3.7.1 起 server_update）：有时带着级别和原因；没有、旧版 cca、样子不对是 nil",
          fxTeams?.first?.serverUpdate.map { $0.level == 0 && $0.need > $0.level && !$0.why.isEmpty } == true
          && fxTeams?.last?.serverUpdate == nil && odd != nil && odd?.serverUpdate == nil && co?.serverUpdate == nil
          && Texts.teamServerUpdate(fxTeams!.first!, fxTeams!.first!.serverUpdate!).hasPrefix("服务器需要更新：")
          && Texts.teamServerUpdate(odd!, fxTeams!.first!.serverUpdate!).hasSuffix("请联系创建这个 Team 的管理员更新服务器"))
    check("命令：授予、收回管理员身份；同意项、结果码",
          CcaCommand.teamAdmin(team: teamA, device: "0a1b", add: true).arguments == ["team", "admin", teamA, "add", "0a1b"]
          && CcaCommand.teamAdmin(team: teamA, device: "0a1b", add: false).arguments == ["team", "admin", teamA, "remove", "0a1b"]
          && !CcaCommand.teamAdmin(team: teamA, device: "0a1b", add: true).runsToCompletion
          && ConsentItem.allKnown.contains(.teamAdminAdd) && ConsentItem.allKnown.contains(.teamAdminRemove)
          && ResultCode.allKnown.contains(.teamAdminAdded) && ResultCode.allKnown.contains(.teamAdminRemoved))
    let unknown = try? JSONDecoder().decode(TeamEntry.self, from: Data(#"{"id":"ab","name":"x","role":"later-role","state":"later-state"}"#.utf8))
    check("不认识的角色当成员，不认识的状态当出了问题", unknown?.isAdmin == false && unknown?.state.failing == true && unknown?.seq == 0 && unknown?.accounts == 0)
    if let doc = loadFixture(TeamDevicesDoc.self, "team_devices.json") {
        let now = 1794042000.0
        check("team devices：Team 的编号和名字、配置里的账号（照工具、别名排）和别名、带着定义的节点", doc.team == teamA && doc.name == "书房组"
              && doc.accountList.map(\.spec) == ["claude:grace@example.com", "claude:carol@example.com", "codex:frank@example.com"]
              && doc.accountList.map(\.alias) == ["team-1", "卡罗尔", "team-1"] && doc.accountList.first?.node == "US-C" && doc.nodes == ["US-A", "US-C"])
        let grace = doc.accountList[0], mac = ["HK-A", "US-A", "", "US-B"]
        var own = grace, bare = doc
        own.node = "HK-B"
        bare.nodes = []
        check("换节点能选哪些：现在的节点 Team 带着定义，只列 Team 的（这台 Mac 上多出来的不列）；没带定义的（靠各台设备自己的节点），接上这台 Mac 有的和现在的那个",
              doc.nodeChoices(for: grace, local: mac) == ["US-A", "US-C"]
              && doc.nodeChoices(for: own, local: mac) == ["US-A", "US-C", "HK-A", "US-B", "HK-B"]
              && bare.nodeChoices(for: grace, local: mac) == ["HK-A", "US-A", "US-B", "US-C"]
              && bare.nodeChoices(for: grace, local: []) == ["US-C"])
        let d = doc.devices
        check("team devices：这台在前；设备编号、管理员起的名字、它在服务器上的名字；别名锁定着", d.count == 6 && d[0].me && d[0].id == "0a1b2c3d4e5f6071"
              && d[1].label == "小王的 MacBook" && d[1].name == "wang-mbp" && d[2].name == nil && doc.aliasLock == true)
        check("team devices：角色（3.6.15 起）：建 Team 的那台、别的管理员、成员；旧版 cca 没有是 nil", d[0].isOwnerDevice && d[1].isAdminDevice
              && d[2].role == "member" && !d[2].isAdminDevice && d[3].role == nil)
        check("team devices：授权：全部 / 只给几个 / 一个都不给", d[0].grantsAll && d[0].has(doc.accountList[2]) && !d[1].grantsAll && d[1].has(doc.accountList[1])
              && !d[1].has(doc.accountList[0]) && d[1].grantCount(of: 3) == 1 && d[0].grantCount(of: 3) == 3 && !d[4].grantsAll && d[4].grantCount(of: 3) == 0)
        check("team devices：状态；不认识的状态不算还在的；移除了的（以前的 cca 还给）不列", d[2].state == .invited && d[2].state.active
              && d[4].state == .revoked && !d[4].state.active && d[4].state.removed && !d[2].state.removed
              && !d[5].state.isKnown && !d[5].state.active && !d[5].state.removed && d[2].expiresEpoch == 1794600000 && d[3].problem?.contains("公钥") == true)
        check("team devices：给人看的那一句", Texts.teamDeviceDetail(d[0], accounts: 3, now: now) == "刚刚在线 · 全部账号 · 配置已是最新"
              && Texts.teamDeviceDetail(d[1], accounts: 3, now: now).hasSuffix("1 个账号 · 配置还不是最新")
              && Texts.teamDeviceDetail(d[2], accounts: 3, now: now) == "邀请未使用（6 天后过期） · 全部账号"
              && Texts.teamDeviceDetail(d[5], accounts: 3, now: now) == "later-state", Texts.teamDeviceDetail(d[0], accounts: 3, now: now))
    }
    check("命令：看设备（展开时自己查的降优先级）、同步配置、退出、邀请、移除、改授权、改名字、改节点、改别名",
          CcaCommand.teamDevices(team: teamA, auto: true).arguments == ["team", "devices", teamA, "--json"] && CcaCommand.teamDevices(team: teamA, auto: true).isBackground
          && !CcaCommand.teamDevices(team: teamA, auto: false).isBackground && CcaCommand.teamSync.arguments == ["team", "sync"]
          && CcaCommand.teamLeave(team: teamA).arguments == ["team", "leave", teamA]
          && CcaCommand.teamInvite(team: teamA, label: "dan-air", accounts: "all").arguments == ["team", "invite", teamA, "dan-air", "--accounts", "all"]
          && CcaCommand.teamRevoke(team: teamA, device: "0a1b").arguments == ["team", "revoke", teamA, "0a1b"]
          && CcaCommand.teamGrant(team: teamA, device: "0a1b", changes: ["none", "+claude:a@example.com"]).arguments
            == ["team", "grant", teamA, "0a1b", "none", "+claude:a@example.com"]
          && CcaCommand.teamRename(team: teamA, device: "0a1b", name: "小王的 MacBook").arguments == ["team", "rename", teamA, "0a1b", "小王的 MacBook"]
          && CcaCommand.teamRename(team: teamA, device: "0a1b", name: "x").gate == CcaCommand.teamRevoke(team: teamA, device: "d").gate
          && !CcaCommand.teamRename(team: teamA, device: "0a1b", name: "x").runsToCompletion
          && CcaCommand.teamMap(team: teamA, tool: .codex, email: "f@example.com", node: "US-A").arguments == ["team", "map", teamA, "codex", "f@example.com", "US-A"]
          && CcaCommand.teamAlias(team: teamA, account: "codex:f@example.com", alias: "设计-1").arguments == ["team", "alias", teamA, "codex:f@example.com", "设计-1"]
          && CcaCommand.teamAlias(team: teamA, account: "codex:f@example.com", alias: "x").runsToCompletion
          && CcaCommand.teamAlias(team: teamA, account: "codex:f@example.com", alias: "x").gate == CcaCommand.routerSync.gate
          && CcaCommand.teamAliasLock(team: teamA, on: true).arguments == ["team", "alias", teamA, "--lock"]
          && CcaCommand.teamAliasLock(team: teamA, on: false).arguments == ["team", "alias", teamA, "--unlock"]
          && CcaCommand.teamAliasLock(team: teamA, on: true).runsToCompletion && CcaCommand.teamAliasLock(team: teamA, on: true).gate == CcaCommand.routerSync.gate)
    let fwdSet = CcaCommand.teamForwarders(team: teamA, domains: ["relay.example.com", "b.example.net"]), fwdOff = CcaCommand.teamForwarders(team: teamA, domains: [])
    check("命令：team forwarder（几个域名各是一个参数，一个都没有是 off）；跑完为止、和同步路由器排队；输入框里的字照空格、逗号、顿号、分号拆开",
          fwdSet.arguments == ["team", "forwarder", teamA, "relay.example.com", "b.example.net"] && fwdOff.arguments == ["team", "forwarder", teamA, "off"]
          && fwdSet.runsToCompletion && fwdSet.gate == CcaCommand.routerSync.gate && fwdSet.tool == nil && fwdSet.key == nil && fwdOff.timeout == 180
          && AppModel.forwarderDomains(" relay.example.com, b.example.net，c.example.org、d.example.org；\n e.example.org ")
            == ["relay.example.com", "b.example.net", "c.example.org", "d.example.org", "e.example.org"]
          && AppModel.forwarderDomains(" ，、 ").isEmpty)
    let fwdOwn = CcaCommand.teamForwarders(team: teamA, account: "grace@example.com", domains: ["b.example.net"])
    check("命令：team forwarder 带账号（单独给这个账号的）：邮箱接在 Team 后面，off 也一样；跑完为止、和同步路由器排队",
          fwdOwn.arguments == ["team", "forwarder", teamA, "grace@example.com", "b.example.net"]
          && CcaCommand.teamForwarders(team: teamA, account: "grace@example.com", domains: []).arguments == ["team", "forwarder", teamA, "grace@example.com", "off"]
          && fwdOwn.runsToCompletion && fwdOwn.gate == CcaCommand.routerSync.gate)
    let mailOff = CcaCommand.teamMailOff(team: teamA, account: "grace@example.com"), mailSet = Handoff.teamMail(team: teamA, account: "grace@example.com")
    check("命令：team mail … off（不再给一个账号设收登录邮件的 Gmail）跑完为止、和同步路由器排队；设、改是提问会话 team mail Team 账号（App 里一页表单）",
          mailOff.arguments == ["team", "mail", teamA, "grace@example.com", "off"] && mailOff.runsToCompletion && mailOff.gate == CcaCommand.routerSync.gate
          && mailOff.tool == nil && mailOff.key == nil && mailOff.timeout == 180
          && mailSet.arguments == ["team", "mail", teamA, "grace@example.com"] && mailSet.inApp && mailSet.needsForms)
    let mailBack = CcaCommand.teamMailDefault(team: teamA, account: "grace@example.com"), mailNone = CcaCommand.teamMailOff(team: teamA, account: nil)
    let mailAll = Handoff.teamMail(team: teamA, account: nil)
    let mailWords: [[String]] = [mailAll.arguments, mailNone.arguments, mailBack.arguments]
    let mailWant: [[String]] = [["team", "mail", teamA, "--default"], ["team", "mail", teamA, "--default", "off"],
                                ["team", "mail", teamA, "grace@example.com", "--default"]]
    let mailWhole = [mailBack, mailNone].allSatisfy { (c: CcaCommand) -> Bool in
        c.runsToCompletion && c.gate == CcaCommand.routerSync.gate && c.tool == nil && c.key == nil && c.timeout == 180
    }
    check("命令：默认收登录邮件的 Gmail 写成 --default：设它是提问会话，不要了是 --default off，一个账号改用它是 账号 --default；都跑完为止、和同步路由器排队",
          mailWords == mailWant && mailAll.inApp && mailAll.needsForms && mailWhole)
    let pwOff = CcaCommand.teamPasswordOff(team: teamA, tool: .codex, email: "frank@example.com")
    let pwSet = Handoff.teamPassword(team: teamA, tool: .agy, email: "frank@example.com")
    check("命令：team password … 工具:邮箱 off（不再给一个账号设登录密码）跑完为止、和同步路由器排队；设、改是提问会话 team password Team 工具:邮箱（App 里一页表单）",
          pwOff.arguments == ["team", "password", teamA, "codex:frank@example.com", "off"] && pwOff.runsToCompletion && pwOff.gate == CcaCommand.routerSync.gate
          && pwOff.tool == nil && pwOff.key == nil && pwOff.timeout == 180
          && pwSet.arguments == ["team", "password", teamA, "agy:frank@example.com"] && pwSet.inApp && pwSet.needsForms)
    let phoneOff = CcaCommand.teamIOS(team: teamA, .off(account: "grace@example.com"))
    let phoneSet = Handoff.teamIOS(team: teamA, account: "grace@example.com"), phoneHost = Handoff.teamIOSHost(team: teamA)
    check("同意项 team_ios_key（4.1.19 起：把 SSH 私钥放进 Team 的配置）是认得的", ConsentItem.allKnown.contains(.teamIOSKey) && ConsentItem.teamIOSKey.rawValue == "team_ios_key")
    check("命令：team ios … 邮箱 off（不再给一个账号指定登录用的 iPhone）、--from-here、--auto 跑完为止、和同步路由器排队；指定、改和自己填怎么连是提问会话（App 里各一页表单）",
          phoneOff.arguments == ["team", "ios", teamA, "grace@example.com", "off"] && phoneOff.runsToCompletion && phoneOff.gate == CcaCommand.routerSync.gate
          && phoneOff.tool == nil && phoneOff.key == nil && phoneOff.timeout == 180
          && CcaCommand.teamIOS(team: teamA, .fromHere).arguments == ["team", "ios", teamA, "--from-here"]
          && CcaCommand.teamIOS(team: teamA, .auto(false)).arguments == ["team", "ios", teamA, "--auto", "off"]
          && phoneSet.arguments == ["team", "ios", teamA, "grace@example.com"] && phoneSet.inApp && phoneSet.needsForms
          && phoneHost.arguments == ["team", "ios", teamA, "--host"] && phoneHost.inApp && phoneHost.needsForms)
    check("命令：邀请的输出只经内存里的管道（不是跑完为止的那种）；改账号表的几条跑完为止、和同步路由器排队",
          !CcaCommand.teamInvite(team: teamA, label: "x", accounts: "all").runsToCompletion && CcaCommand.teamSync.runsToCompletion
          && CcaCommand.teamLeave(team: teamA).runsToCompletion && CcaCommand.teamSync.gate == CcaCommand.routerSync.gate
          && CcaCommand.teamGrant(team: teamA, device: "d", changes: ["all"]).gate == CcaCommand.routerSync.gate
          && Handoff.teamJoin.arguments == ["team", "join"] && Handoff.teamJoin.inApp)
    check("提问会话：新建（问名字）、部署（问服务器：和自己的同步服务器同一套表单）、删除（管理员：卸载服务器时问密码、卸不掉时问要不要照样删）；结果码",
          Handoff.teamNew.arguments == ["team", "new"] && Handoff.teamNew.inApp && Handoff.teamNew.needsForms
          && Handoff.teamDeploy(team: teamA).arguments == ["team", "deploy", teamA] && Handoff.teamDeploy(team: teamA).needsForms
          && Handoff.teamDelete(team: teamA).arguments == ["team", "leave", teamA] && Handoff.teamDelete(team: teamA).inApp
          && ResultCode.allKnown.contains(.teamCreated) && ResultCode.allKnown.contains(.teamDeployed) && ResultCode.allKnown.contains(.teamLeft))
    check("入口的提问会话：添加（和部署同一套表单）、更新（带上这台 Mac 上次装到的那台：cca 预填它）、去掉（先同意，再卸载）、手动添加地址；结果码、同意项、提醒",
          Handoff.teamEntryAdd(team: teamA).arguments == ["team", "entry", teamA, "add"] && Handoff.teamEntryAdd(team: teamA).inApp
          && Handoff.teamEntryAdd(team: teamA).needsForms
          && Handoff.teamEntryAdd(team: teamA, target: "root@entry.example.com").arguments == ["team", "entry", teamA, "add", "root@entry.example.com"]
          && Handoff.teamEntryRemove(team: teamA, host: "entry.example.com:18445").arguments == ["team", "entry", teamA, "rm", "entry.example.com:18445"]
          && Handoff.teamEntryRemove(team: teamA, host: "x").inApp
          && Handoff.teamEntryUse(team: teamA).arguments == ["team", "entry", teamA, "use"] && Handoff.teamEntryUse(team: teamA).needsForms
          && ResultCode.teamEntryAdded.isKnown && ResultCode.teamEntryRemoved.isKnown && ResultCode.teamEntryUsed.isKnown
          && ConsentItem.teamEntryRm.isKnown && FailCode.teamEntryReach.isKnown && FailCode.teamEntriesStale.isKnown)
    check("hello 的 team_config；旧版 cca 没有", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"team":1,"team_config":1}"#
        .utf8)))?.teamConfig == TeamAPI.config
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"team":1}"#.utf8)))?.teamConfig == nil)
    let file = "/Users/me/书房组 Team 配置.json"
    check("命令：导出（保存面板问过覆盖：带 --force；只读配置、写一个文件）、导入（跑完为止、和同步路由器排队）、在终端里修改；结果码、同意项",
          CcaCommand.teamExport(team: teamA, path: file).arguments == ["team", "export", teamA, file, "--force"]
          && !CcaCommand.teamExport(team: teamA, path: file).runsToCompletion
          && CcaCommand.teamExport(team: teamA, path: file).gate == CcaCommand.teamRevoke(team: teamA, device: "d").gate
          && CcaCommand.teamImport(team: teamA, path: file).arguments == ["team", "import", teamA, file]
          && CcaCommand.teamImport(team: teamA, path: file).runsToCompletion && CcaCommand.teamImport(team: teamA, path: file).gate == CcaCommand.routerSync.gate
          && Handoff.teamEdit(team: teamA).arguments == ["team", "edit", teamA] && !Handoff.teamEdit(team: teamA).inApp && Handoff.teamEdit(team: teamA).systemTerminal
          && ResultCode.allKnown.contains(.teamExported) && ResultCode.allKnown.contains(.teamImported) && ConsentItem.allKnown.contains(.teamConfig))
}

/// Team 的浏览器服务（cca 4.1.0 起，`config.teams[].browser_plan`、`config.browser_plans`，PROTOCOL 4.14；docs/dev/browser.md「套餐」）
func teamBrowserFixtureTests() {
    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let now = 1794041000.0
    func plan(_ d: [String: Any]) -> TeamBrowserPlan? {
        (try? JSONSerialization.data(withJSONObject: d)).flatMap { try? JSONDecoder().decode(TeamBrowserPlan.self, from: $0) }
    }
    if let s = loadFixture(StateDoc.self, "state.json") {
        let plans = s.config?.browserPlans ?? []
        check("state：浏览器服务的几档从低到高，叫法和档次（徽记照账号套餐的那一套：圈、圆、菱形、四角星）都是 cca 给的",
              plans.map(\.label) == ["Free", "Pro", "Max", "Ultra"] && plans.map(\.tier) == [.entry, .standard, .advanced, .premium]
              && plans.map(\.paid) == [false, true, true, true] && plans.map(\.profiles) == [3, 20, 60, 200] && plans.map(\.swapHours) == [72, 0, 0, 0]
              && plans.map(\.teams) == [2, nil, nil, nil] && plans.map(\.vaultVersions) == [0, 10, 20, 20]
              && plans.map { Texts.browserCloudCopies($0.vaultVersions) } == ["没有", "每个账号 10 份", "每个账号 20 份", "每个账号 20 份"])
        let a = s.config?.teams.first, p = a?.browserPlan
        let bob = TeamAccount(tool: .claude, email: "Bob@example.com", node: "", alias: nil), carol = TeamAccount(tool: .claude, email: "carol@example.com", node: "", alias: nil)
        check("state：书房组是 Pro：用了几个名额、哪些账号启用了、给它们定的是什么样的电脑；没激活过的 Team 是 nil",
              p?.live == true && p?.label == "Pro" && p?.tier == .standard && p?.next?.label == "Max" && p?.usedProfiles == 2 && p?.maxProfiles == 20 && p?.hasRoom == true && p?.later == []
              && p?.enabled(bob) == true && p?.enabled(carol) == false && p?.config(bob)?.rev == 2 && p?.config(carol) == nil
              && p?.idleProfiles == ["claude": ["carol@example.com"], "codex": ["frank@example.com"]] && s.config?.teams.last?.browserPlan == nil)
        check("Team 那一行：几个账号用独立浏览器，付费的说哪天到期；档位不写在字里（名字旁边的徽章上）",
              Texts.teamBrowser(p, now: now, calendar: utc) == "浏览器服务：2/20 个账号用独立浏览器，2027 年 11 月 7 日到期"
              && Texts.browserPlanName("Pro") == "浏览器服务：Pro 套餐")
        let hostCfg = try? JSONDecoder().decode(TeamBrowserConfig.self, from: Data(#"{"rev":1,"model":"真实硬件","chip":null,"host":true}"#.utf8))
        check("给一个账号定的配置：机型 · 芯片 · 第几版（真实硬件说清楚每台 Mac 用自己的）；还没定的照说；谁在哪天定的在悬停里",
              Texts.teamBrowserConfig(p?.config(bob)) == "MacBook Air (13-inch, 2025) · Apple M4 · 第 2 版" && Texts.teamBrowserConfig(nil) == "还没定配置"
              && Texts.teamBrowserConfig(hostCfg) == "真实硬件（每台 Mac 用自己的） · 第 1 版"
              && Texts.teamBrowserConfigBy(p?.config(bob), now: now, calendar: utc) == "11 月 4 日在 studio-mac 上定的" && Texts.teamBrowserConfigBy(nil, now: now) == nil)
    }
    func tier(_ d: String) -> PlanTier? {
        (try? JSONDecoder().decode(TeamEntry.self, from: Data(#"{"id":"ab","name":"x","role":"admin","state":"ok","browser_plan":\#(d)}"#.utf8)))?.liveTier
    }
    check("身份牌：激活着的画它那一档，到期了的画免费版那一种，没激活的是虚线框（nil）；后面半句说这台设备是什么人（终端、两个手机上一样）",
          tier(#"{"activated":true,"plan":"ultra","tier":"premium"}"#) == .premium && tier(#"{"activated":true,"plan":"max","tier":"advanced","expired":true}"#) == .entry
          && tier(#"{"activated":false,"plan":"free","tier":"entry"}"#) == nil && tier("null") == nil
          && Texts.teamStanding(owner: true, admin: true) == "你创建的" && Texts.teamStanding(owner: false, admin: true) == "你是管理员"
          && Texts.teamStanding(owner: false, admin: false) == "你是成员")
    let tagged = loadFixture(StateDoc.self, "state.json")?.config?.teams ?? []
    check("账号旁边的 Team 标签只有牌子和名字：鼠标指着时说是哪个 Team、浏览器服务是哪一档（没激活的只说名字）",
          tagged.first.map(Texts.teamTagHelp) == "Team「书房组」，浏览器服务：Pro 套餐" && tagged.last.map(Texts.teamTagHelp) == tagged.last.map { "Team「\($0.name)」" })
    check("免费版没有到期这回事；没激活的说激活以后怎样；到期了的说现在怎样",
          Texts.teamBrowser(plan(["activated": true, "plan": "free", "label": "Free", "tier": "entry", "paid": false, "max_profiles": 3, "used_profiles": 3,
                                  "expires_epoch": NSNull(), "expired": false]), now: now, calendar: utc) == "浏览器服务：3/3 个账号用独立浏览器"
          && Texts.teamBrowser(nil, now: now) == "浏览器服务还没激活：激活以后，账号能用各自独立的浏览器。免费版不用注册"
          && Texts.teamBrowser(plan(["activated": true, "plan": "max", "label": "Max", "tier": "advanced", "paid": true, "expires_epoch": 1793500000, "expired": true]),
                               now: now, calendar: utc) == "浏览器服务的 Max 套餐 11 月 1 日到期了：启用过的照常能用，再启用账号按免费版算，云端存不了新的备份")
    let max = plan(["activated": true, "plan": "max", "label": "Max", "tier": "advanced", "paid": true, "max_profiles": 60, "used_profiles": 2, "expires_epoch": 1825578000,
                    "later": [["plan": "pro", "label": "Pro", "days": 323], ["label": "没有编号的不算"], ["plan": "galaxy", "days": 5]]])
    check("到期以后还有接着用的（换成更大的一档时原来剩下的、先买好的）：说接着用哪一档；样子不对的不算",
          max?.later.map(\.label) == ["Pro", "Galaxy"] && max?.later.map(\.days) == [323, 5]
          && Texts.teamBrowser(max, now: now, calendar: utc) == "浏览器服务：2/60 个账号用独立浏览器，2027 年 11 月 7 日到期，之后接着用 Pro")
    let old = plan(["activated": true, "plan": "business"]), later = plan(["activated": true, "plan": "galaxy", "label": "Galaxy", "tier": "cosmic"])
    check("4.1.0 的几个测试版没有叫法、档次：照编号写；以后的档位照名字显示、不画徽记",
          old?.label == "Business" && old?.tier == .unknown && old?.next == nil && later?.label == "Galaxy" && later.map { TierMarkKnown.has($0.tier) } == false)
    let bob = TeamAccount(tool: .claude, email: "bob@example.com", node: "", alias: "工作")
    let add = CcaCommand.teamBrowserProfile(team: teamA, account: bob.spec, on: true)
    check("命令：启用、移出、换名额、把这台 Mac 的配置定给 Team（跑完为止，和同步路由器排队）",
          add.arguments == ["team", "browser-profile", teamA, "add", "claude:bob@example.com"] && add.runsToCompletion
          && CcaCommand.teamBrowserProfile(team: teamA, account: bob.spec, on: false).arguments == ["team", "browser-profile", teamA, "rm", "claude:bob@example.com"]
          && CcaCommand.teamBrowserSwap(team: teamA, out: "claude:a@example.com", new: "codex:b@example.com").arguments
              == ["team", "browser-profile", teamA, "swap", "claude:a@example.com", "codex:b@example.com"]
          && CcaCommand.teamBrowserConfigSet(team: teamA, account: bob.spec).arguments == ["team", "browser-config", teamA, "set", "claude:bob@example.com"])
    let on = Handoff.teamActivate(team: teamA, code: false), code = Handoff.teamActivate(team: teamA, code: true), up = Handoff.teamUpgrade(team: teamA)
    let fresh = Handoff.teamBrowserConfigNew(team: teamA, account: bob)
    check("提问会话：激活（开免费版，到期了的续上）、输入激活码、升级和续费、重新生成配置（cca 问要什么样的电脑）；结果码",
          on.arguments == ["team", "activate", teamA] && code.arguments == ["team", "activate", teamA, "--code"] && up.arguments == ["team", "upgrade", teamA]
          && fresh.arguments == ["team", "browser-config", teamA, "new", "claude:bob@example.com"] && [on, code, up, fresh].allSatisfy { $0.inApp && $0.needsForms }
          && [ResultCode.teamActivated, .teamBrowserProfile, .teamBrowserConfig].allSatisfy(ResultCode.allKnown.contains))
}

/// 有徽记的档位（和 `TierMark` 画的一样：不认识的没有）
enum TierMarkKnown { static func has(_ t: PlanTier) -> Bool { [PlanTier.entry, .standard, .advanced, .premium].contains(t) } }

/// Team 在界面模型里：筛选（侧栏、菜单栏面板、总览共用），管理员看设备、发邀请（链接只进剪贴板）、改授权
@MainActor func teamModelTests() async {
    section("Team：界面模型")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let devices = fixture("team_devices.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("Team 的夹具都在", false)
        return
    }
    let link = "cca-team1.demo-link.0000"
    func transport(_ hello: String) -> ScriptedTransport {
        ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["team", "devices"] { return response(0, stdout: devices) }
            if a.prefix(2) == ["team", "invite"] { return response(0, stdout: link + "\n") }
            if a.first == "team" { return response(0) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
    }
    func teamRuns(_ t: ScriptedTransport) -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "team" } }

    // 旧版 cca（hello 没有 team）：没有 Team 的那一块，不筛选，不调 cca team
    do {
        let t = transport(hello.replacingOccurrences(of: #" "team": 1,"#, with: ""))
        let prefs = MemoryPrefs()
        prefs.set(TeamFilter.team(teamA).stored, forKey: AppModel.Prefs.teamFilter)
        let m = makeModel(t, prefs: prefs)
        await m.start()
        m.joinTeam()
        m.syncTeams()
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 team）：没有 Team（state 里有也不认）、不筛选（记着的选择不生效）、不调 cca team、不开会话",
              !m.teamAvailable && m.teams.isEmpty && !m.teamFilterAvailable && m.activeTeamFilter == .all
              && m.shownAccounts(.claude).count == m.arrangedAccounts(.claude).count && teamRuns(t).isEmpty && t.started.isEmpty)
        m.shutdown()
    }
    // cca 有 Team、没有导出导入（3.6.13 及以前）：不弹面板、不调 cca team export|import、不开终端
    do {
        let t = transport(hello.replacingOccurrences(of: #" "team_config": 1,"#, with: ""))
        let log = HookLog()
        log.savePath = "/Users/me/a.json"
        log.openPath = "/Users/me/a.json"
        let m = makeModel(t, log: log)
        await m.start()
        m.exportTeamConfig(m.teams[0])
        m.importTeamConfig(m.teams[0])
        m.editTeamConfig(m.teams[0])
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("cca 没有 team_config（旧版）：管理员的 Team 也不导出、不导入、不在终端里改",
              m.teamAvailable && !m.teamConfigAvailable && log.saveNames.isEmpty && log.openAsked == 0
              && !teamRuns(t).contains { ["export", "import", "edit"].contains($0.dropFirst().first ?? "") } && m.toast == nil, "\(teamRuns(t))")
        m.shutdown()
    }

    let t = transport(hello)
    let log = HookLog()
    let prefs = MemoryPrefs()
    let m = makeModel(t, log: log, prefs: prefs)
    await m.start()
    check("cca 有 Team：这台设备在两个 Team 里，能筛选；默认是全部", m.teamAvailable && m.teams.map(\.name) == ["书房组", "设计组"] && m.teamFilterAvailable
          && m.activeTeamFilter == .all && m.teamFilterOptions == [.all, .team(teamA), .team(teamB), .outside])
    let everyone = m.arrangedAccounts(.claude).map(\.key)
    m.teamFilter = .team(teamA)
    check("筛出书房组的：侧栏、菜单栏面板只列它给的账号；排序、写回账号表用的那一份还是全部",
          m.shownAccounts(.claude).map(\.key).sorted() == ["carol@example.com", "grace@example.com", "工作(bob@example.com)"]
          && m.arrangedAccounts(.claude).map(\.key) == everyone
          && m.shownGroups(.claude).count == 1, "\(m.shownAccounts(.claude).map(\.key))")
    check("筛选记进设置", prefs.string(forKey: AppModel.Prefs.teamFilter) == "team:" + teamA)
    let office = m.office(now: 1794042000)
    check("总览也只有这三个账号", office.rooms.flatMap(\.people).map(\.account.key).sorted()
          == ["carol@example.com", "grace@example.com", "工作(bob@example.com)"])
    check("侧栏「总览」那一行的统计不跟着筛选走（别的账号出了问题照样看得到）",
          m.office(now: 1794042000, filtered: false).rooms.flatMap(\.people).count == m.state?.allAccounts.count)
    check("别的工具在这个筛选下没有账号：官方账号那一组留着（标题上有添加按钮）", m.shownGroups(.codex).count == 1 && m.shownGroups(.codex)[0].accounts.isEmpty)
    m.teamFilter = .outside
    check("不在 Team 里的：别的账号都在，第三方 API 的那一组也在",
          m.shownAccounts(.claude).count == everyone.count - 3 && !m.shownAccounts(.claude).contains { $0.team != nil } && m.shownGroups(.claude).count == 2)
    m.teamFilter = .team("0123456789abcdef0123456789abcdef")
    check("选的那个 Team 已经不在了：当作全部", m.activeTeamFilter == .all && m.shownAccounts(.claude).map(\.key) == everyone)
    await m.loadState()
    check("再读到 state 时记着的也改回全部（以后重新加入同一个 Team，筛选不会自己变回去）",
          m.teamFilter == .all && prefs.string(forKey: AppModel.Prefs.teamFilter) == "")

    await teamBrowserModelTests(transport(hello))
    await teamUpgradeModelTests(transport(hello), old: transport(hello.replacingOccurrences(of: #" "team_upgrade": 1,"#, with: "")))

    // 管理员：展开时问一次设备
    let a = m.teams[0]
    check("还没展开：不问服务器", teamRuns(t).isEmpty && m.teamSnapshot(a) == nil)
    m.toggleTeam(a)
    check("展开「设备和账号」：问一次（低优先级）", await waitUntil { m.teamSnapshot(a)?.doc?.devices.count == 6 }
          && teamRuns(t) == [["team", "devices", teamA, "--json"]] && t.requests.last?.background == true)
    m.toggleTeam(m.teams[1])
    try? await Task.sleep(nanoseconds: 80_000_000)
    check("不是管理员的 Team：不问设备", teamRuns(t).count == 1 && m.teamSnapshot(m.teams[1]) == nil)
    guard let doc = m.teamSnapshot(a)?.doc else { return }
    let accounts = doc.accountList
    guard let carol = accounts.first(where: { $0.email == "carol@example.com" }), let grace = accounts.first(where: { $0.email == "grace@example.com" }) else {
        check("夹具里有 carol、grace", false)
        return
    }
    // 发邀请：链接只进剪贴板
    m.teamInvite = TeamInviteDraft(team: teamB, label: "dan-air")
    m.sendTeamInvite(a)
    try? await Task.sleep(nanoseconds: 80_000_000)
    check("正在填的是别的 Team 的邀请：不发", !teamRuns(t).contains { $0.prefix(2) == ["team", "invite"] })
    m.teamInvite = TeamInviteDraft(team: teamA, label: "  dan-air ", all: false, picked: ["codex:frank@example.com", "claude:carol@example.com"])
    m.sendTeamInvite(a)
    _ = await waitUntil { !log.copiedSecrets.isEmpty && !m.teamBusy && m.toast != nil }
    check("发邀请：名字去掉首尾空白、挑的账号排好；链接只经 copySecret（去掉换行），提示、普通的复制里都没有它；填的清掉",
          teamRuns(t).contains(["team", "invite", teamA, "dan-air", "--accounts", "claude:carol@example.com,codex:frank@example.com"])
          && log.copiedSecrets == [link] && log.copied.isEmpty && m.toast?.text.contains(link) == false && m.toast?.text.contains("dan-air") == true
          && m.teamInvite == TeamInviteDraft())
    // 改授权
    m.setTeamGrant(a, doc.devices[0], grace, on: false, all: accounts)
    _ = await waitUntil { !m.teamBusy && teamRuns(t).contains { $0.prefix(2) == ["team", "grant"] } }
    check("全部都给的设备去掉一个账号：改成只给剩下的",
          teamRuns(t).contains(["team", "grant", teamA, "0a1b2c3d4e5f6071", "none", "+claude:carol@example.com", "+codex:frank@example.com"]))
    m.setTeamGrant(a, doc.devices[1], grace, on: true, all: accounts)
    _ = await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "grant", teamA, "1b2c3d4e5f607182", "+claude:grace@example.com"]) }
    check("只给几个的设备加一个", teamRuns(t).contains(["team", "grant", teamA, "1b2c3d4e5f607182", "+claude:grace@example.com"]))
    m.mapTeamAccount(a, carol, node: "US-C")
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("节点没变：不发命令", !teamRuns(t).contains { $0.prefix(2) == ["team", "map"] })
    m.mapTeamAccount(a, carol, node: "US-A")
    check("改节点", await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "map", teamA, "claude", "carol@example.com", "US-A"]) })
    // 改名字：打开输入框时填着现在的名字；名字没变不发命令；改成了收起输入框
    let dev0 = doc.devices[0]
    m.startTeamRename(a, dev0)
    check("「改名…」：输入框里先填着现在的名字", m.teamRename == TeamRenameDraft(team: teamA, device: dev0.id, name: dev0.label))
    m.renameTeamDevice(a, dev0)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("名字没变：不发命令，输入框收起", !teamRuns(t).contains { $0.prefix(2) == ["team", "rename"] } && m.teamRename == nil)
    m.startTeamRename(a, dev0)
    m.teamRename?.name = "  书房的 Mac mini "
    m.renameTeamDevice(m.teams[1], dev0)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("输入框是别的 Team 的设备的：不发", !teamRuns(t).contains { $0.prefix(2) == ["team", "rename"] } && m.teamRename != nil)
    m.renameTeamDevice(a, dev0)
    check("改名字：去掉首尾空白，按设备编号改；改成了收起输入框",
          await waitUntil { !m.teamBusy && m.teamRename == nil } && teamRuns(t).contains(["team", "rename", teamA, dev0.id, "书房的 Mac mini"]))
    // 改别名：输入框开在点的那一行（同一个邮箱别的工具的那一行不开）；别名没变不发命令；改成了收起
    let acct = accounts[0]
    m.startTeamAlias(a, acct)
    check("「改别名…」：输入框里先填着现在的别名，开在这一行", m.teamAlias == TeamAliasDraft(team: teamA, spec: acct.spec, email: acct.email, alias: acct.alias ?? ""))
    m.teamAlias?.alias = acct.alias ?? ""
    m.setTeamAlias(a, acct)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("别名没变：不发命令，输入框收起", !teamRuns(t).contains { $0.prefix(2) == ["team", "alias"] } && m.teamAlias == nil)
    m.startTeamAlias(a, acct)
    m.teamAlias?.alias = " 书房-1 "
    m.setTeamAlias(a, acct)
    check("改别名：去掉首尾空白，按 工具:邮箱 改（只改这个工具里的）；改成了收起输入框",
          await waitUntil { !m.teamBusy && m.teamAlias == nil } && teamRuns(t).contains(["team", "alias", teamA, acct.spec, "书房-1"]))
    // 信任的转发中转（cca 3.7.11 起 team devices --json 有 mail_forwarders）：输入框里先填着现在的；名单没变不发命令；改了照拆开的域名发
    // （比现在宽了 cca 问同意）；「不再信任」是 off；输入框是别的 Team 的不发
    let fwd = doc.mailForwarders ?? []
    m.startTeamForwarders(a, current: fwd)
    check("「修改…」：输入框里先填着现在的名单", m.teamForwarders == TeamForwardersDraft(team: teamA, text: "relay.example.com"))
    m.setTeamForwarders(a, current: fwd)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("名单没变：不发命令，输入框收起", !teamRuns(t).contains { $0.prefix(2) == ["team", "forwarder"] } && m.teamForwarders == nil)
    m.startTeamForwarders(a, current: fwd)
    m.teamForwarders?.text = "relay.example.com， b.example.net"
    m.setTeamForwarders(m.teams[1], current: fwd)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("输入框是别的 Team 的：不发", !teamRuns(t).contains { $0.prefix(2) == ["team", "forwarder"] } && m.teamForwarders != nil)
    m.setTeamForwarders(a, current: fwd)
    check("改名单：照空格、逗号拆开，一个域名一个参数；改成了收起输入框",
          await waitUntil { !m.teamBusy && m.teamForwarders == nil } && teamRuns(t).contains(["team", "forwarder", teamA, "relay.example.com", "b.example.net"]))
    m.clearTeamForwarders(a)
    check("「不再信任」：cca team forwarder … off", await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "forwarder", teamA, "off"]) })
    // 单独给一个账号的（cca 3.8.0 起 account_forwarders）：「单独给一个账号…」带着账号的选单，换了账号输入框换成它现在单独信任的；改了带着
    // 邮箱发；那一行的「不再信任」是 邮箱 off
    let own = doc.accountForwarders ?? [:]
    m.startTeamForwarders(a, account: "carol@example.com", current: own["carol@example.com"] ?? [], picking: true)
    check("「单独给一个账号…」：输入框里是这个账号现在单独信任的（没有是空的）",
          m.teamForwarders == TeamForwardersDraft(team: teamA, account: "carol@example.com", text: "", picking: true))
    m.pickTeamForwarderAccount(m.teams[1], "grace@example.com", own: own)
    check("别的 Team 的选单：不动", m.teamForwarders?.account == "carol@example.com")
    m.pickTeamForwarderAccount(a, "grace@example.com", own: own)
    check("选单换成 grace：输入框换成它现在单独信任的",
          m.teamForwarders == TeamForwardersDraft(team: teamA, account: "grace@example.com", text: "b.example.net", picking: true))
    m.setTeamForwarders(a, current: own["grace@example.com"] ?? [])
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("单独给的名单没变：不发命令，输入框收起",
          !teamRuns(t).contains { $0.prefix(4) == ["team", "forwarder", teamA, "grace@example.com"] } && m.teamForwarders == nil)
    m.startTeamForwarders(a, account: "grace@example.com", current: own["grace@example.com"] ?? [])
    m.teamForwarders?.text = "b.example.net c.example.org"
    m.setTeamForwarders(a, current: own["grace@example.com"] ?? [])
    check("改单独给 grace 的：邮箱接在 Team 后面；改成了收起输入框",
          await waitUntil { !m.teamBusy && m.teamForwarders == nil }
          && teamRuns(t).contains(["team", "forwarder", teamA, "grace@example.com", "b.example.net", "c.example.org"]))
    m.clearTeamForwarders(a, account: "grace@example.com")
    check("单独给 grace 的「不再信任」：cca team forwarder … grace@example.com off",
          await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "forwarder", teamA, "grace@example.com", "off"]) })
    // 收登录邮件的 Gmail（cca 3.8.0 起 account_gmail）：「不再给」是 邮箱 off（不用同意）；不是管理员的 Team 不发
    m.clearTeamMail(m.teams[1], account: "grace@example.com")
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("不是管理员的 Team：不发 team mail", !teamRuns(t).contains { $0.prefix(2) == ["team", "mail"] })
    m.clearTeamMail(a, account: "grace@example.com")
    check("「不再给」：cca team mail … grace@example.com off",
          await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "mail", teamA, "grace@example.com", "off"]) })
    m.followTeamMail(m.teams[1], account: "grace@example.com")
    m.followTeamMail(a, account: "grace@example.com")
    check("「改用默认的」：cca team mail … grace@example.com --default（成员的 Team 不发）",
          await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "mail", teamA, "grace@example.com", "--default"]) }
          && teamRuns(t).filter { $0.last == "--default" }.count == 1)
    m.clearTeamMail(a, account: nil)
    check("「不要默认的」：cca team mail … --default off",
          await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "mail", teamA, "--default", "off"]) })
    // 登录密码（cca 3.8.9 起 login_passwords）：「不再给」是 工具:邮箱 off（不用同意）；不是管理员的 Team 不发
    if let frank = accounts.first(where: { $0.tool == .codex && $0.email == "frank@example.com" }) {
        m.clearTeamPassword(m.teams[1], account: frank)
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("不是管理员的 Team：不发 team password", !teamRuns(t).contains { $0.prefix(2) == ["team", "password"] })
        m.clearTeamPassword(a, account: frank)
        check("「不再给」：cca team password … codex:frank@example.com off",
              await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "password", teamA, "codex:frank@example.com", "off"]) })
    } else {
        check("夹具里有 Codex 的 frank@example.com", false)
    }
    // 登录用的 iPhone（cca 4.1.11 起 ios_login）：「不再指定」「照这台 Mac 上的写」「默认走 iPhone」都是一条命令（换上一把新的 SSH 私钥时由 cca 问同意）；
    // 不是管理员的 Team 不发
    m.clearTeamIOS(m.teams[1], account: "grace@example.com")
    m.setTeamIOSFromHere(m.teams[1])
    m.setTeamIOSAuto(m.teams[1], on: false)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("不是管理员的 Team：不发 team ios", !teamRuns(t).contains { $0.prefix(2) == ["team", "ios"] })
    m.clearTeamIOS(a, account: "grace@example.com")
    check("「不再指定」：cca team ios … grace@example.com off",
          await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "ios", teamA, "grace@example.com", "off"]) })
    m.setTeamIOSFromHere(a)
    check("「照这台 Mac 上的写」：cca team ios … --from-here", await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "ios", teamA, "--from-here"]) })
    m.setTeamIOSAuto(a, on: false)
    check("「默认走 iPhone」关掉：cca team ios … --auto off", await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "ios", teamA, "--auto", "off"]) })
    // 导出、导入（hello.team_config）：先弹面板，取消了不发命令；不是管理员的 Team 都不做
    check("cca 有 team_config", m.teamConfigAvailable)
    m.exportTeamConfig(a)
    _ = await waitUntil { !log.saveNames.isEmpty }
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("导出：保存面板里先填 Team 的名字；取消了不发命令", log.saveNames == ["书房组 Team 配置.json"] && !teamRuns(t).contains { $0.prefix(2) == ["team", "export"] })
    log.savePath = "/Users/me/书房组 Team 配置.json"
    m.exportTeamConfig(a)
    check("导出：选好了文件：cca team export … --force", await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "export", teamA, "/Users/me/书房组 Team 配置.json", "--force"]) })
    m.importTeamConfig(a)
    _ = await waitUntil { log.openAsked == 1 }
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("导入：取消了不发命令", log.openAsked == 1 && !teamRuns(t).contains { $0.prefix(2) == ["team", "import"] })
    log.openPath = "/Users/me/改过的.json"
    m.importTeamConfig(a)
    check("导入：选好了文件：cca team import（同意由 cca 问）", await waitUntil { !m.teamBusy && teamRuns(t).contains(["team", "import", teamA, "/Users/me/改过的.json"]) })
    let runs = teamRuns(t).count
    m.exportTeamConfig(m.teams[1])
    m.importTeamConfig(m.teams[1])
    m.editTeamConfig(m.teams[1])
    try? await Task.sleep(nanoseconds: 80_000_000)
    // 只看导出、导入、修改：导入成功后 runTeam 刷新设备列表（team devices）可能晚一点才记上，机器忙时会落在这 80 毫秒里
    let later = Array(teamRuns(t).dropFirst(runs))
    check("不是管理员的 Team：不导出、不导入、不改",
          !later.contains { ["export", "import", "edit"].contains($0.dropFirst().first ?? "") } && log.saveNames.count == 2 && log.openAsked == 2 && t.started.isEmpty, "\(later)")
    m.editTeamConfig(a)
    check("在终端里修改：不开提问会话，交给终端（测试里没有 cca 的路径：说找不到 cca）", t.started.isEmpty && m.toast?.text == "找不到 cca", "\(m.toast?.text ?? "")")
    m.joinTeam()
    check("「粘贴邀请链接…」：开提问会话 cca team join", await waitUntil { !t.started.isEmpty } && t.started == [["team", "join"]], "\(t.started)")
    m.shutdown()
    // 新建、部署各开一个提问会话；不是管理员的 Team 不部署
    for (label, want, act) in [("新建 Team…", ["team", "new"], { (m: AppModel) in m.newTeam() }),
                               ("部署到我的服务器…", ["team", "deploy", teamA], { (m: AppModel) in m.deployTeam(m.teams[0]) })] {
        let t2 = transport(hello)
        let m2 = makeModel(t2)
        await m2.start()
        m2.deployTeam(m2.teams[1])
        act(m2)
        check("\(label)：开提问会话 cca \(want.joined(separator: " "))（成员的 Team 不部署）", await waitUntil { !t2.started.isEmpty } && t2.started == [want], "\(t2.started)")
        m2.shutdown()
    }
    // 收登录邮件的 Gmail：「给一个账号设…」「修改…」开提问会话 cca team mail Team 账号（成员的 Team 不开）；做完了（team_mail）提示 cca 的原话，
    // 展开着的 Team 再问一次设备和配置
    do {
        let s = ScriptedSession()
        let t2 = transport(hello)
        t2.sessions = [s]
        let m2 = makeModel(t2)
        await m2.start()
        m2.setTeamMail(m2.teams[1], account: "carol@example.com")
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("成员的 Team：不设收登录邮件的 Gmail", t2.started.isEmpty && m2.flow == nil)
        m2.toggleTeam(m2.teams[0])
        _ = await waitUntil { m2.teamSnapshot(m2.teams[0])?.doc != nil && !m2.teamLoading.contains(teamA) }
        func devicesRuns() -> Int { teamRuns(t2).filter { $0.prefix(2) == ["team", "devices"] }.count }
        let before = devicesRuns()
        m2.setTeamMail(m2.teams[0], account: "carol@example.com")
        check("「给一个账号设…」：开提问会话 cca team mail Team 账号",
              await waitUntil { !t2.started.isEmpty } && t2.started == [["team", "mail", teamA, "carol@example.com"]] && m2.flow != nil, "\(t2.started)")
        let said = "「书房组」给的 carol@example.com 现在用 carol-inbox@example.com 收登录邮件"
        s.feed(.result(ResultEvent(code: .teamMail, route: nil, node: nil, port: nil, message: said)))
        s.finish(0)
        check("做完了：提示 cca 的原话，展开着的 Team 再问一次设备和配置",
              await waitUntil { m2.flow == nil && devicesRuns() > before } && m2.toast?.text == said, "\(teamRuns(t2)) \(m2.toast?.text ?? "")")
        m2.shutdown()
    }
    // 登录密码：「给一个账号设…」「修改…」开提问会话 cca team password Team 工具:邮箱（成员的 Team 不开）；做完了（team_password）提示 cca 的原话，
    // 展开着的 Team 再问一次设备和配置
    do {
        let s = ScriptedSession()
        let t2 = transport(hello)
        t2.sessions = [s]
        let m2 = makeModel(t2)
        await m2.start()
        let frank = TeamAccount(tool: .codex, email: "frank@example.com", node: "US-A", alias: "team-1")
        m2.setTeamPassword(m2.teams[1], account: frank)
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("成员的 Team：不设登录密码", t2.started.isEmpty && m2.flow == nil)
        m2.toggleTeam(m2.teams[0])
        _ = await waitUntil { m2.teamSnapshot(m2.teams[0])?.doc != nil && !m2.teamLoading.contains(teamA) }
        func devicesRuns() -> Int { teamRuns(t2).filter { $0.prefix(2) == ["team", "devices"] }.count }
        let before = devicesRuns()
        m2.setTeamPassword(m2.teams[0], account: frank)
        check("「给一个账号设…」：开提问会话 cca team password Team 工具:邮箱",
              await waitUntil { !t2.started.isEmpty } && t2.started == [["team", "password", teamA, "codex:frank@example.com"]] && m2.flow != nil, "\(t2.started)")
        let said = "「书房组」给的 ChatGPT 账号 frank@example.com 设好了登录密码"
        s.feed(.result(ResultEvent(code: .teamPassword, route: nil, node: nil, port: nil, message: said)))
        s.finish(0)
        check("做完了：提示 cca 的原话，展开着的 Team 再问一次设备和配置",
              await waitUntil { m2.flow == nil && devicesRuns() > before } && m2.toast?.text == said, "\(teamRuns(t2)) \(m2.toast?.text ?? "")")
        m2.shutdown()
    }
    // 登录用的 iPhone：「给一个账号指定…」「修改…」开提问会话 cca team ios Team 账号，自己填怎么连是 --host（成员的 Team 不开）；
    // 做完了（team_ios）提示 cca 的原话，展开着的 Team 再问一次设备和配置
    do {
        let s = ScriptedSession(), s2 = ScriptedSession()
        let t2 = transport(hello)
        t2.sessions = [s, s2]
        let m2 = makeModel(t2)
        await m2.start()
        m2.setTeamIOS(m2.teams[1], account: "carol@example.com")
        m2.setTeamIOS(m2.teams[1], account: nil)
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("成员的 Team：不指定登录用的 iPhone", t2.started.isEmpty && m2.flow == nil)
        m2.toggleTeam(m2.teams[0])
        _ = await waitUntil { m2.teamSnapshot(m2.teams[0])?.doc != nil && !m2.teamLoading.contains(teamA) }
        func devicesRuns() -> Int { teamRuns(t2).filter { $0.prefix(2) == ["team", "devices"] }.count }
        let before = devicesRuns()
        m2.setTeamIOS(m2.teams[0], account: "carol@example.com")
        check("「给一个账号指定…」：开提问会话 cca team ios Team 账号",
              await waitUntil { !t2.started.isEmpty } && t2.started == [["team", "ios", teamA, "carol@example.com"]] && m2.flow != nil, "\(t2.started)")
        let said = "「书房组」给的账号 carol@example.com 现在在 iPhone-SE3-3 上登录"
        s.feed(.result(ResultEvent(code: .teamIOS, route: nil, node: nil, port: nil, message: said)))
        s.finish(0)
        check("做完了：提示 cca 的原话，展开着的 Team 再问一次设备和配置",
              await waitUntil { m2.flow == nil && devicesRuns() > before } && m2.toast?.text == said, "\(teamRuns(t2)) \(m2.toast?.text ?? "")")
        m2.setTeamIOS(m2.teams[0], account: nil)
        check("自己填怎么连：开提问会话 cca team ios Team --host",
              await waitUntil { t2.started.count == 2 } && t2.started.last == ["team", "ios", teamA, "--host"], "\(t2.started)")
        s2.finish(0)
        m2.shutdown()
    }
    // 删掉（管理员）开提问会话：卸载服务器时要问密码、卸不掉时问要不要照样删。成员退出照旧是一条命令（先同意再重跑）
    let t3 = transport(hello)
    let m3 = makeModel(t3)
    await m3.start()
    m3.leaveTeam(m3.teams[1])
    check("退出这个 Team…（成员）：一条命令 cca team leave，不开会话",
          await waitUntil { teamRuns(t3).contains(["team", "leave", teamB]) && !m3.teamBusy } && t3.started.isEmpty, "\(teamRuns(t3)) \(t3.started)")
    m3.leaveTeam(m3.teams[0])
    check("删掉这个 Team…（管理员）：开提问会话 cca team leave", await waitUntil { !t3.started.isEmpty } && t3.started == [["team", "leave", teamA]]
          && !teamRuns(t3).contains(["team", "leave", teamA]), "\(t3.started)")
    m3.shutdown()
    // 入口：建 Team 的设备「添加入口…」「更新…」「去掉…」各开一个提问会话，成没成都再问一次设备和配置（入口那一块照它列）；
    // 成员的 Team、cca 没给 entries 的（旧版、用不了入口）不做
    do {
        let s = ScriptedSession(), s2 = ScriptedSession(), s3 = ScriptedSession()
        let t4 = transport(hello)
        t4.sessions = [s, s2, s3]
        let m4 = makeModel(t4)
        await m4.start()
        m4.addTeamEntry(m4.teams[1])
        m4.removeTeamEntry(m4.teams[1], host: "entry.example.com:18445")
        m4.useTeamEntry(m4.teams[1])
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("设计组（成员，cca 没给 entries）：不加、不去掉入口，也不手动添加地址", t4.started.isEmpty && m4.flow == nil)
        m4.toggleTeam(m4.teams[0])
        _ = await waitUntil { m4.teamSnapshot(m4.teams[0])?.doc != nil && !m4.teamLoading.contains(teamA) }
        check("展开书房组：问到的设备和配置带着入口", m4.teamSnapshot(m4.teams[0])?.doc?.entries?.list.count == 2)
        func devicesRuns() -> Int { teamRuns(t4).filter { $0.prefix(2) == ["team", "devices"] }.count }
        var before = devicesRuns()
        m4.addTeamEntry(m4.teams[0])
        check("「添加入口…」：开提问会话 cca team entry Team add",
              await waitUntil { !t4.started.isEmpty } && t4.started == [["team", "entry", teamA, "add"]] && m4.flow != nil, "\(t4.started)")
        let said = "「书房组」的入口装好了（entry2.example.com:18445）"
        s.feed(.result(ResultEvent(code: .teamEntryAdded, route: nil, node: nil, port: nil, message: said)))
        s.finish(0)
        check("装好了：提示 cca 的原话，展开着的 Team 再问一次设备和配置",
              await waitUntil { m4.flow == nil && devicesRuns() > before } && m4.toast?.text == said, "\(teamRuns(t4)) \(m4.toast?.text ?? "")")
        _ = await waitUntil { !m4.teamLoading.contains(teamA) }
        m4.addTeamEntry(m4.teams[0], target: "root@entry.example.com")
        check("入口那一行的「更新…」：带上这台 Mac 上次装到的那台（cca 预填它再问）",
              await waitUntil { t4.started.count == 2 } && t4.started.last == ["team", "entry", teamA, "add", "root@entry.example.com"], "\(t4.started)")
        s2.finish(0)
        _ = await waitUntil { m4.flow == nil && !m4.teamLoading.contains(teamA) }
        before = devicesRuns()
        m4.removeTeamEntry(m4.teams[0], host: "entry.example.com:18445")
        check("「去掉…」：开提问会话 cca team entry Team rm 主机:端口（同意在会话里问）",
              await waitUntil { t4.started.count == 3 } && t4.started.last == ["team", "entry", teamA, "rm", "entry.example.com:18445"], "\(t4.started)")
        s3.feed(.fail(FailEvent(code: FailCode(rawValue: "team_ssh"), message: "没卸掉 root@entry.example.com 上的入口：SSH 连不上。登记已经去掉了")))
        s3.finish(1)
        let failed = m4.flow
        _ = await waitUntil { if let f = failed, case .failed = f.phase { return true }; return false }
        check("登记去掉了、那台机器上的没卸成（失败收场）：留在失败页上，还没再问", m4.flow != nil && devicesRuns() == before)
        if let failed { m4.closeFlow(failed) }
        check("点了「好」：照样再问一次设备和配置（名单已经变了）",
              await waitUntil { devicesRuns() > before }, "\(teamRuns(t4))")
        m4.shutdown()
    }
    // 「手动添加入口地址…」：cca 给了 entries 的 Team 谁都能用（这里是成员的设备），开提问会话 cca team entry Team use；成员不能加、不能去掉
    do {
        let withEntries = state.replacingOccurrences(of: #""seq": 2, "accounts": 0, "joined_epoch": 1793000000}"#,
                                                     with: #""seq": 2, "accounts": 0, "joined_epoch": 1793000000, "entries": [], "via": null}"#)
        let t5 = ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: withEntries) }
            if a.first == "team" { return response(0) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m5 = makeModel(t5)
        await m5.start()
        m5.addTeamEntry(m5.teams[1])
        m5.removeTeamEntry(m5.teams[1], host: "entry.example.com:18445")
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("成员的设备：不加、不去掉入口", withEntries != state && m5.teams[1].entries == [] && t5.started.isEmpty)
        m5.useTeamEntry(m5.teams[1])
        check("「手动添加入口地址…」：开提问会话 cca team entry Team use（地址在会话里问）",
              await waitUntil { !t5.started.isEmpty } && t5.started == [["team", "entry", teamB, "use"]], "\(t5.started)")
        m5.shutdown()
    }
}


/// Team 不再给、这台 Mac 本来就有的账号（PROTOCOL 2.2 账号的 `team_dropped`、4.14 `cca team dropped`，cca 3.9.6 起）：页顶的提示条问
/// 删除还是保留，照着运行 `cca team dropped delete|keep 工具:邮箱…`（删除 cca 3.9.18 起：和 cca rm 一样，cca 先问同意 `dropped_delete`，
/// 范围是这几个账号目录名）；旧版 cca（没有这一项）没有提示条
@MainActor func droppedTests() async {
    section("Team：不再分配的账号删除还是保留")
    func account(_ j: String) -> Account? { try? JSONDecoder().decode(Account.self, from: Data(j.utf8)) }
    let a = account(#"{"key":"a@example.com","email":"a@example.com","kind":"oauth","login":"logged_in","team_dropped":{"team":"\#(teamA)","name":"书房组"}}"#)
    let b = account(#"{"key":"乙(b@example.com)","email":"b@example.com","name":"乙","kind":"oauth","login":"logged_in","team_dropped":{"team":"\#(teamB)"}}"#)
    let none = account(#"{"key":"c@example.com","kind":"oauth","login":"logged_in","team_dropped":{"team":""}}"#)
    let old = account(#"{"key":"d@example.com","kind":"oauth","login":"logged_in"}"#)
    check("state：team_dropped 带 Team 的编号和名字（名字读不出来时没有）；没有编号的、旧版 cca 没有这一项的是 nil",
          a?.teamDropped?.team == teamA && a?.teamDropped?.name == "书房组" && b?.teamDropped?.team == teamB && b?.teamDropped?.name == nil
          && none != nil && none?.teamDropped == nil && old?.teamDropped == nil)
    let del = CcaCommand.teamDropped(delete: true, accounts: ["claude:a@example.com", "codex:b@example.com"])
    let keep = CcaCommand.teamDropped(delete: false, accounts: ["agy:c@example.com"])
    check("命令：cca team dropped delete|keep 工具:邮箱…（跑完、和同步路由器排队）；同意项、结果码、对账的提示认得",
          del.arguments == ["team", "dropped", "delete", "claude:a@example.com", "codex:b@example.com"] && keep.arguments == ["team", "dropped", "keep", "agy:c@example.com"]
          && del.runsToCompletion && del.gate == "router-sync" && del.tool == nil && del.key == nil && keep.runsToCompletion && keep.gate == "router-sync"
          && ConsentItem.allKnown.contains(.droppedDelete) && ConsentItem.droppedDelete.rawValue == "dropped_delete"
          && ResultCode.allKnown.contains(.teamDropped) && NoticeCode.allKnown.contains(.teamDropped) && NoticeCode.allKnown.contains(.teamSorted))
    if var a, var b {
        a.tool = .claude
        b.tool = .codex
        check("提示条的字：一个账号写 Team 的名字、哪个工具的哪个账号；几个、不是一个 Team 的写个数，说明里逐个列出来，再说删除、保留各会怎样",
              Texts.droppedTitle([a]) == "「书房组」不再分配 Claude 账号 a@example.com" && Texts.droppedTitle([b]) == "Team 不再分配 ChatGPT 账号 乙"
              && Texts.droppedTitle([a, b]) == "Team 不再分配 2 个账号" && Texts.droppedMessage([a, b]).hasPrefix("Claude 账号 a@example.com、ChatGPT 账号 乙：它们原本就在这台 Mac 上")
              && Texts.droppedMessage([a, b]).contains("删掉它们的登录凭证和浏览器资料")
              && Texts.droppedMessage([a]).hasPrefix("它原本就在这台 Mac 上") && Texts.droppedMessage([a]).contains("删除会退出登录") && Texts.droppedMessage([a]).contains("保留则")
              && Texts.droppedItem(b) == "ChatGPT 账号 乙",
              Texts.droppedTitle([b]) + " / " + Texts.droppedMessage([a, b]))
    }
    func notice(_ j: String) -> StateNotice { try! JSONDecoder().decode(StateNotice.self, from: Data(j.utf8)) }
    let dn = notice(#"{"code":"team_dropped","tool":"claude","key":"carol@example.com"}"#)
    let sn = notice(#"{"code":"team_sorted","tool":"codex"}"#)
    check("对账的提示：暂时留在账号列表中、由你决定删除还是保留；按 Team 的列表重新排序", dn.code == .teamDropped && sn.code == .teamSorted
          && Texts.notice(dn) == "Team 不再为这台设备分配账号 carol@example.com：它原本就在这台 Mac 上，会暂时留在账号列表中，由你决定删除还是保留"
          && Texts.notice(sn) == "Team 分配的 ChatGPT 账号会按 Team 的列表重新排序", Texts.notice(dn) + " / " + Texts.notice(sn))

    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具都在", false)
        return
    }
    let carolRef = AccountRef(tool: .claude, key: "carol@example.com")
    let carolID = "carol-example-com-4d5e6f"
    let marked = state.replacingOccurrences(of: #""id": "\#(carolID)","#,
                                            with: #""id": "\#(carolID)", "team_dropped": {"team": "\#(teamA)", "name": "书房组"},"#)
    let current = TextBox(marked)
    let kept = "已保留 Claude 账号 carol@example.com"
    let deleted = "已删除 Claude 账号 carol@example.com"
    let t = ScriptedTransport { r, _ in
        let args = r.arguments
        if args == ["_gui", "hello"] { return response(0, stdout: hello) }
        if args == ["_gui", "state"] { return response(0, stdout: current.value) }
        if args == ["team", "dropped", "keep", "claude:carol@example.com"] {
            return response(0, [.result(ResultEvent(code: .teamDropped, route: nil, node: nil, port: nil, message: kept, tool: nil, key: nil))])
        }
        if args == ["team", "dropped", "delete", "claude:carol@example.com"] {
            // 删除先要同意（和 cca rm 一样，默认不删）：带着这个账号目录名的同意再运行才删
            guard r.grants == ["dropped_delete:\(carolID)"] else { return response(1, [consentEvent("dropped_delete", carolID, yes: false)]) }
            current.set(state)   // 删掉了：没有 team_dropped 了（夹具里账号还在，只看提示条）
            return response(0, [.result(ResultEvent(code: .teamDropped, route: nil, node: nil, port: nil, message: deleted, tool: nil, key: nil))])
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let prompter = ScriptedPrompter([false, true])
    let m = makeModel(t, prompter: prompter)
    await m.start()
    let runs = { t.requests.filter { $0.arguments.prefix(2) == ["team", "dropped"] } }
    check("有账号带着 team_dropped：提示条列它（别的账号不列）", m.droppedAccounts.map(\.ref) == [carolRef], "\(m.droppedAccounts.map(\.key))")
    m.resolveDropped([], delete: true)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("没有要定的账号：不运行", !t.requests.contains { $0.arguments.first == "team" })
    m.resolveDropped(m.droppedAccounts, delete: false)
    check("「保留」：运行 cca team dropped keep claude:邮箱（不用同意），提示 cca 的原话",
          await waitUntil { m.toast?.text == kept && !m.teamBusy }
          && runs().map(\.arguments) == [["team", "dropped", "keep", "claude:carol@example.com"]] && prompter.asked.isEmpty, m.toast?.text ?? "")
    m.resolveDropped(m.droppedAccounts, delete: true)
    check("「删除」：cca 先要同意 dropped_delete（范围是账号目录名，默认不删）；没同意：不再运行、什么都没删，提示条还在",
          await waitUntil { prompter.asked.count == 1 && !m.teamBusy && m.toast?.text == "没有同意，没有做任何改动" }
          && prompter.asked.first?.item == .droppedDelete && prompter.asked.first?.grant == "dropped_delete:\(carolID)" && prompter.asked.first?.defaultYes == false
          && runs().count == 2 && runs().last?.grants.isEmpty == true && m.droppedAccounts.map(\.ref) == [carolRef], m.toast?.text ?? "")
    m.resolveDropped(m.droppedAccounts, delete: true)
    check("「删除」同意了：带着 dropped_delete:账号目录名 再运行，提示 cca 的原话，提示条没了",
          await waitUntil { m.droppedAccounts.isEmpty && m.toast?.text == deleted }
          && runs().count == 4 && runs()[2].grants.isEmpty && runs()[3].grants == ["dropped_delete:\(carolID)"]
          && runs()[3].arguments == ["team", "dropped", "delete", "claude:carol@example.com"], m.toast?.text ?? "")
    m.shutdown()
}

/// 恢复默认别名（PROTOCOL 2.2 的 `team_aliases`、4.4、4.14，cca 3.8.6 起）：只有一个 Team 给了别名时带着它的编号直接改（选中着的跟到新的键），
/// 几个时走提问会话（cca 问用哪个），全部一起改是提问会话；旧版 cca（没有这一项）不给按钮、不运行
@MainActor func aliasResetTests() async {
    section("Team：恢复默认别名")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let doc = loadFixture(StateDoc.self, "state.json") else {
        check("恢复默认别名的夹具都在", false)
        return
    }
    let bobRef = AccountRef(tool: .claude, key: "工作(bob@example.com)")
    let graceRef = AccountRef(tool: .claude, key: "grace@example.com")
    let daveRef = AccountRef(tool: .claude, key: "测试(dave@example.com)")
    let bob = doc.account(bobRef), grace = doc.account(graceRef), dave = doc.account(daveRef)
    check("state：team_aliases 照加入 Team 的先后（编号、名字、别名、锁定了没有）；不是 Team 给了别名的是空的",
          bob?.teamAliases.map(\.team) == [teamA] && bob?.teamAliases.map(\.alias) == ["工作"] && bob?.teamAliases.map(\.name) == ["书房组"]
          && grace?.teamAliases.map(\.team) == [teamA, teamB] && grace?.teamAliases.map(\.name) == ["书房组", "设计组"]
          && grace?.teamAliases.map(\.alias) == ["书房-2", "设计-1"] && grace?.teamAliases.map(\.locked) == [false, true] && dave?.teamAliases == [])
    check("旧版 cca 的 state（没有 team_aliases）：都是空的",
          loadFixture(StateDoc.self, "state_cost_sync.json")?.allAccounts.allSatisfy { $0.teamAliases.isEmpty } == true)
    let raw = #"{"key":"k@example.com","kind":"oauth","login":"logged_in","team_aliases":[{"team":"\#(teamA)","alias":"甲"},{"team":"","alias":"乙"},{"name":"x","alias":"丙"},{"team":"\#(teamB)","name":"设计组","alias":""},42,{"team":"\#(teamB)","name":"设计组","alias":"丁"}]}"#
    let odd = try? JSONDecoder().decode(Account.self, from: Data(raw.utf8))
    check("team_aliases：没有编号、没有别名、不是对象的项跳过；没有名字时写编号的开头",
          odd?.teamAliases.map(\.alias) == ["甲", "丁"] && odd?.teamAliases.first?.name == String(teamA.prefix(8)), "\(odd?.teamAliases ?? [])")
    let one = CcaCommand.renameTeam(.codex, key: "a(x@example.com)", team: teamA)
    check("命令：一个 Team 时 cca [codex|agy] rename KEY --team 编号（无交互，和改别名同一个闸门）；几个时、全部一起改是提问会话；结果码、失败原因认得",
          one.arguments == ["codex", "rename", "a(x@example.com)", "--team", teamA] && one.tool == .codex && one.key == "a(x@example.com)"
          && !one.runsToCompletion && one.gate == CcaCommand.rename(.codex, key: "a(x@example.com)", alias: "b").gate
          && CcaCommand.renameTeam(.claude, key: "k", team: teamB).arguments == ["rename", "k", "--team", teamB]
          && Handoff.aliasTeam(prefix: ["agy"], key: "k", name: "n").arguments == ["agy", "rename", "k", "--team"] && Handoff.aliasTeam(prefix: [], key: "k", name: "n").inApp
          && Handoff.teamResetAliases.arguments == ["team", "reset-aliases"] && Handoff.teamResetAliases.inApp && !Handoff.teamResetAliases.needsForms
          && ResultCode.allKnown.contains(.aliasReset) && FailCode.allKnown.contains(.aliasNoTeam))
    if let bob, let grace {
        check("按钮的字：一个 Team 时说改回哪个 Team 给的什么别名；几个时带省略号、说在哪几个 Team 里都有别名",
              Texts.aliasResetTitle(bob) == "恢复默认别名" && Texts.aliasResetHelp(bob).hasPrefix("改回「书房组」给的别名「工作」")
              && Texts.aliasResetTitle(grace) == "恢复默认别名…" && Texts.aliasResetHelp(grace).contains("在「书房组」、「设计组」里都有别名"),
              Texts.aliasResetHelp(grace))
    }

    // 界面模型：cca 改了名，下一次读 state 时键就换了（只换键，别名、名字照旧）
    let current = TextBox(state)
    let bobNew = AccountRef(tool: .claude, key: "书房-1(bob@example.com)")
    let graceNew = AccountRef(tool: .claude, key: "设计-1(grace@example.com)")
    let bobSaid = "别名改回了「书房组」给的 书房-1：登录、资料和端口都不变"
    let t = ScriptedTransport { r, _ in
        let a = r.arguments
        if a == ["_gui", "hello"] { return response(0, stdout: hello) }
        if a == ["_gui", "state"] { return response(0, stdout: current.value) }
        if a == ["rename", bobRef.key, "--team", teamA] {
            current.set(current.value.replacingOccurrences(of: bobRef.key, with: bobNew.key))
            let e = ResultEvent(code: .aliasReset, route: nil, node: nil, port: nil, message: bobSaid, tool: .claude, key: bobNew.key)
            return response(0, [.result(e)], stdout: bobNew.key + "\n")
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m = makeModel(t)
    await m.start()
    guard let b = m.account(bobRef), let g = m.account(graceRef), let d = m.account(daveRef) else {
        check("界面模型里有 bob、grace、dave", false)
        return
    }
    check("有账号带着 team_aliases：给「恢复默认别名」（共享与同步页的那一个也给）", m.aliasResetAvailable && m.aliasResettable(b) && m.aliasResettable(g) && !m.aliasResettable(d))
    m.resetAlias(daveRef)
    try? await Task.sleep(nanoseconds: 60_000_000)
    check("没有 Team 给的别名：不运行", !t.requests.contains { $0.arguments.first == "rename" } && t.started.isEmpty)
    m.show(bobRef)
    m.beginRename(bobRef)
    m.resetAlias(bobRef)
    check("一个 Team：改别名的输入框收起，带着那个 Team 的编号直接改（不开提问会话）；选中着的跟到新的键，提示 cca 的原话",
          await waitUntil { m.activity(bobRef) == nil && m.selection == .account(bobNew) }
          && t.requests.contains { $0.arguments == ["rename", bobRef.key, "--team", teamA] } && t.started.isEmpty && m.aliasEditing == nil
          && m.toast?.text == bobSaid && m.account(bobNew) != nil, "\(String(describing: m.selection)) \(m.toast?.text ?? "")")
    let s = ScriptedSession()
    t.sessions = [s]
    m.show(graceRef)
    m.resetAlias(graceRef)
    check("几个 Team：开提问会话 cca rename KEY --team（由 cca 问用哪个），不直接运行",
          t.started == [["rename", graceRef.key, "--team"]] && m.flow != nil && !t.requests.contains { $0.arguments.first == "rename" && $0.arguments.dropFirst().first == graceRef.key },
          "\(t.started)")
    let graceSaid = "别名改回了「设计组」给的 设计-1：登录、资料和端口都不变"
    current.set(current.value.replacingOccurrences(of: #""key": "grace@example.com""#, with: #""key": "设计-1(grace@example.com)""#))
    s.feed(.result(ResultEvent(code: .aliasReset, route: nil, node: nil, port: nil, message: graceSaid, tool: .claude, key: graceNew.key)))
    s.finish(0)
    check("做完了：提示 cca 的原话，选中着的跟到新的键（不回总览）",
          await waitUntil { m.flow == nil && m.selection == .account(graceNew) } && m.toast?.text == graceSaid && m.activity(graceRef) == nil,
          "\(String(describing: m.selection)) \(m.toast?.text ?? "")")
    let s2 = ScriptedSession()
    t.sessions = [s2]
    m.selection = .sharing
    m.resetAllAliases()
    check("「恢复默认别名…」（共享与同步页标题右边）：开提问会话 cca team reset-aliases", t.started.last == ["team", "reset-aliases"] && m.flow != nil, "\(t.started)")
    let allSaid = "2 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变"
    s2.feed(.result(ResultEvent(code: .aliasReset, route: nil, node: nil, port: nil, message: allSaid)))
    s2.finish(0)
    check("做完了：提示 cca 的原话，还在这一页", await waitUntil { m.flow == nil && m.toast?.text == allSaid } && m.selection == .sharing)
    m.shutdown()

    // 改不成：失败页说 cca 给的原因，选中的不变
    do {
        let said = "「工作」加上邮箱太长了，账号表里放不下"
        let t = ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.first == "rename" { return response(3, [.fail(FailEvent(code: .aliasInvalid, message: said))]) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.show(bobRef)
        m.resetAlias(bobRef)
        check("改不成：失败页（标题「恢复默认别名失败」）说 cca 给的原因，选中的不变",
              await waitUntil { m.activity(bobRef) == nil && m.sheet != nil }
              && { if case .failure(let f)? = m.sheet { return f.title == "恢复默认别名失败" && f.failure.code == .aliasInvalid && f.failure.message == said }; return false }()
              && m.selection == .account(bobRef), "\(String(describing: m.sheet))")
        m.shutdown()
    }
    // 旧版 cca：state 里没有 team_aliases
    do {
        var old = state
        if var j = try? JSONSerialization.jsonObject(with: Data(state.utf8)) as? [String: Any], var tools = j["tools"] as? [[String: Any]] {
            for i in tools.indices {
                guard var accounts = tools[i]["accounts"] as? [[String: Any]] else { continue }
                for k in accounts.indices { accounts[k].removeValue(forKey: "team_aliases") }
                tools[i]["accounts"] = accounts
            }
            j["tools"] = tools
            if let d = try? JSONSerialization.data(withJSONObject: j) { old = String(decoding: d, as: UTF8.self) }
        }
        let t = ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: old) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.resetAlias(bobRef)
        m.resetAlias(graceRef)
        m.resetAllAliases()
        try? await Task.sleep(nanoseconds: 80_000_000)
        check("旧版 cca（state 里没有 team_aliases）：不给「恢复默认别名」，不运行、不开会话",
              old != state && !m.aliasResetAvailable && m.account(bobRef).map { m.aliasResettable($0) } == false
              && !t.requests.contains { $0.arguments.first == "rename" } && t.started.isEmpty)
        m.shutdown()
    }
}

/// 「升级、续费…」：选一种、等付款都是 cca 问的那几页；等付款的那一页没有要回答的，关掉只是先不等了。旧版 cca 没有这一条命令，还是输激活码
@MainActor func teamUpgradeModelTests(_ t: ScriptedTransport, old: ScriptedTransport) async {
    let s = ScriptedSession()
    t.sessions = [s]
    let m = makeModel(t)
    await m.start()
    let a = m.teams[0]
    m.upgradeTeam(a)
    let pay = AskEvent(seq: 2, q: "team.pay", title: "付款", message: "", fields: [
        PromptField(id: "url", kind: .code, label: "付款链接", value: "https://checkout.stripe.com/c/pay/cs_test_a1B2")])
    s.feed(.ask(pay))
    check("「升级、续费…」：提问会话 cca team upgrade <Team>；等付款的那一页只显示链接，没有要交的",
          await waitUntil { m.flow?.phase == .asking(pay) } && t.started == [["team", "upgrade", a.id]]
          && pay.isDisplayable && pay.displayOnly && m.flow?.canSubmit == false, "\(t.started)")
    m.flow?.cancel()
    check("付款的时候关掉这一页：告诉 cca 不等了，不当成出错", await waitUntil { m.flow == nil } && s.closed == 1 && m.sheet == nil && m.teamBrowserOpen.isEmpty)
    m.shutdown()

    old.sessions = [ScriptedSession()]
    let o = makeModel(old)
    await o.start()
    o.upgradeTeam(o.teams[0])
    check("旧版 cca（hello 没有 team_upgrade）：直接输激活码", !o.teamUpgradeAvailable && m.teamUpgradeAvailable && old.started == [["team", "activate", a.id, "--code"]], "\(old.started)")
    o.shutdown()
}

/// Team 的浏览器服务在界面模型里：管理员的展开、激活（提问会话）、启用 / 移出 / 换名额、定配置；成员的什么都不发
@MainActor func teamBrowserModelTests(_ t: ScriptedTransport) async {
    let s = ScriptedSession()
    t.sessions = [s]
    let m = makeModel(t)
    await m.start()
    let a = m.teams[0], member = m.teams[1]
    func runs() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "team" } }
    let on = m.teamBrowserAccounts(a.browserPlan?.browserProfiles ?? [:]), off = m.teamBrowserAccounts(a.browserPlan?.idleProfiles ?? [:])
    check("浏览器服务里的账号：照工具、别名排，别名照这台 Mac 的账号表（大小写不同的邮箱也对得上）；菜单里写是 Claude 的还是 ChatGPT 的",
          on.map(\.spec) == ["claude:bob@example.com", "claude:grace@example.com"] && on.first?.alias == "工作" && off.map(\.spec) == ["claude:carol@example.com", "codex:frank@example.com"]
          && Texts.teamAccountItem(on[0]) == "Claude · 工作（bob@example.com）" && Texts.teamAccountItem(off[1]) == "ChatGPT · frank@example.com", (on + off).map(Texts.teamAccountItem).joined(separator: " / "))
    m.toggleTeamBrowser(a)
    check("「账号和配置」展开、收起", m.teamBrowserOpen == [a.id])
    m.toggleTeamBrowser(a)
    check("再点一下收起", m.teamBrowserOpen.isEmpty)
    m.activateTeam(member)
    m.upgradeTeam(member)
    m.setTeamBrowser(member, off[0], on: true)
    check("不是管理员的 Team：不激活、不升级、不改名额", t.started.isEmpty && runs().isEmpty)
    m.activateTeam(a)
    check("「激活」「续上…」：提问会话 cca team activate <Team>", t.started == [["team", "activate", a.id]] && m.flow != nil, "\(t.started)")
    s.feed(.result(ResultEvent(code: .teamActivated, message: "激活好了「书房组」（● Pro，独立浏览器 1/20）")))
    s.finish(0)
    check("激活好了：提示 cca 的那句话，展开它的「账号和配置」接着给账号启用",
          await waitUntil { m.flow == nil && m.teamBrowserOpen == [a.id] } && m.toast?.text == "激活好了「书房组」（● Pro，独立浏览器 1/20）", "\(m.toast?.text ?? "")")
    m.setTeamBrowser(a, off[0], on: true)
    check("启用一个账号", await waitUntil { !m.teamBusy && runs().last == ["team", "browser-profile", a.id, "add", "claude:carol@example.com"] }, "\(runs())")
    m.swapTeamBrowser(a, from: on[1], to: off[1])
    check("把名额换给别的账号", await waitUntil { !m.teamBusy && runs().last == ["team", "browser-profile", a.id, "swap", "claude:grace@example.com", "codex:frank@example.com"] }, "\(runs())")
    m.setTeamBrowserConfig(a, off[0])
    check("这台 Mac 上没打开过它的浏览器：没有配置可以定给 Team，不发", m.hasBrowserConfig(on[0]) && !m.hasBrowserConfig(off[0]) && runs().count == 2)
    m.setTeamBrowserConfig(a, on[0])
    check("「用这台 Mac 现在的配置」", await waitUntil { !m.teamBusy && runs().last == ["team", "browser-config", a.id, "set", "claude:bob@example.com"] }, "\(runs())")
    m.newTeamBrowserConfig(a, on[0])
    check("「重新生成配置…」：提问会话", t.started.last == ["team", "browser-config", a.id, "new", "claude:bob@example.com"], "\(t.started)")
    m.shutdown()
}
