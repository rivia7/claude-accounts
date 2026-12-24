import Foundation

// 邮箱助手（PROTOCOL 2.4、4.11）：命令的样子；账号页「邮箱」一节按需拉登录邮件（不随开页自动拉）；
// 打开某封进 launch 闸门；配置走提问会话（要 hello.mail）；cca 说这个账号没有（can.mail 是 false、旧版 cca）就不显示。

@MainActor func mailTests() async {
    section("邮箱助手")

    // MARK: 命令的样子
    let list = CcaCommand.mailOpen(.claude, key: "工作(bob@example.com)", msg: "[Gmail]/All Mail:12345:678")
    check("命令：mail open KEY --msg；跑完为止、进 launch 闸门、120 秒",
          list.arguments == ["mail", "open", "工作(bob@example.com)", "--msg", "[Gmail]/All Mail:12345:678"]
          && list.runsToCompletion && list.gate == "launch:claude:工作(bob@example.com)" && list.timeout == 120)
    let forgetAcct = CcaCommand.mailForget(.claude, key: "工作(bob@example.com)", scope: .account)
    let forgetDef = CcaCommand.mailForget(.claude, key: nil, scope: .default)
    check("命令：mail forget --account / --default",
          forgetAcct.arguments == ["mail", "forget", "--account", "工作(bob@example.com)"]
          && forgetDef.arguments == ["mail", "forget", "--default"] && forgetAcct.gate == nil)
    // 信任转发中转（PROTOCOL 4.11）：关闭是快速改 config.json 的普通命令（不占闸门、不跑完为止、60 秒）；
    // 开启是不安全操作，走提问会话（要问域名、要同意）。
    let trustOff = CcaCommand.mailTrustForwarderOff(.claude, key: "工作(bob@example.com)")
    check("命令：mail trust-forwarder KEY off（不占闸门、不跑完为止、60 秒）",
          trustOff.arguments == ["mail", "trust-forwarder", "工作(bob@example.com)", "off"]
          && trustOff.gate == nil && !trustOff.runsToCompletion && trustOff.timeout == 60 && trustOff.key == "工作(bob@example.com)")
    let trust = Handoff.mailTrustForwarder(account: AccountRef(tool: .claude, key: "工作(bob@example.com)"))
    check("mail trust-forwarder 开启是提问会话（要 forms）",
          trust.arguments == ["mail", "trust-forwarder", "工作(bob@example.com)"] && trust.inApp && trust.needsForms)

    // MARK: 配置的提问会话（Handoff）
    let def = Handoff.mailSetup(account: nil)
    let acct = Handoff.mailSetup(account: AccountRef(tool: .claude, key: "工作(bob@example.com)"))
    check("mail setup 是提问会话（要 forms）",
          def.arguments == ["mail", "setup"] && def.inApp && def.needsForms
          && acct.arguments == ["mail", "setup", "--account", "工作(bob@example.com)"] && acct.inApp && acct.needsForms)

    // MARK: 文档解码
    if let d = fixture("mail_list.json"), let doc = try? DocumentDecoder.decode(MailListDoc.self, from: d) {
        check("mail-list 解码：4 封，第一封 Anthropic 直签能打开、via 为空、链接只给样子",
              doc.rows.count == 4 && doc.error == nil && doc.rows[0].openable
              && doc.rows[0].msg?.argument == "[Gmail]/All Mail:12345:678"
              && doc.rows[0].linkShape != nil && doc.rows[0].verdict.ok && doc.rows[0].via == nil && !doc.rows[0].viaForwarder)
        // 经可信中转（不安全）的那封：via==forwarder、能打开、通过核对、有句柄、只给链接样子
        if let fwd = doc.rows.first(where: { $0.viaForwarder }) {
            check("mail-list：经可信中转的行 via==forwarder、可打开、通过核对、有句柄、不含真链接",
                  fwd.via == "forwarder" && fwd.openable && fwd.verdict.ok && fwd.msg != nil && fwd.linkShape != nil)
        } else {
            check("mail_list.json 里有一封经可信中转的（via==forwarder）", false)
        }
        // 标题不像登录邮件的：why==subject、App 默认折叠（isNonLogin）、不能打开
        if let nonLogin = doc.rows.first(where: { $0.isNonLogin }) {
            check("mail-list：非登录邮件 why==subject、isNonLogin、不能打开",
                  nonLogin.verdict.why == "subject" && !nonLogin.openable && nonLogin.via == nil)
        } else {
            check("mail_list.json 里有一封非登录邮件（why==subject）", false)
        }
        check("mail-list：没通过核对的说原因、不能打开",
              doc.rows.contains { !$0.openable && $0.verdict.ok == false && nonEmpty($0.verdict.whyText) != nil })
    } else {
        check("mail_list.json 夹具能解码", false)
    }

    // Team 给的账号（cca 3.7.11 起）：信任哪些转发中转照 Team 的配置，这台设备上登记的不算数
    if let st = loadFixture(StateDoc.self, "state.json") {
        func mail(_ key: String) -> MailConfig? { st.allAccounts.first { $0.key == key }?.mail }
        let bob = mail("工作(bob@example.com)"), grace = mail("grace@example.com"), dave = mail("测试(dave@example.com)"), erin = mail("erin@example.com")
        check("mail.team_forwarders：Team 给的账号带着 Team 的编号、名字和名单（forwarder 是 nil）；这台设备登记过、不算数的在 local；不是 Team 给的、旧版 cca 是 nil",
              bob?.forwarder == nil && bob?.teamForwarders?.team == "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b" && bob?.teamForwarders?.teamName == "书房组"
              && bob?.teamForwarders?.domains == ["relay.example.com"] && bob?.teamForwarders?.local == nil
              && grace?.teamForwarders?.local == "old-relay.example.net"
              && dave?.teamForwarders == nil && dave?.forwarder == "relay.example.com" && erin != nil && erin?.teamForwarders == nil)
        if let b = bob?.teamForwarders, let g = grace?.teamForwarders {
            check("「邮箱」一节：Team 给的账号说是照哪个 Team 的配置、信任哪些（不安全）、这台 Mac 上改不了；以前登记、不算数的另说一句",
                  Texts.mailTeamForwarders(b).hasPrefix("按 Team「书房组」的配置，信任来自 relay.example.com 的转发（不安全）")
                  && Texts.mailTeamForwarders(b).contains("这台 Mac 上改不了") && Texts.mailTeamForwarderStale(b) == nil
                  && Texts.mailTeamForwarderStale(g) == "这台 Mac 以前登记的 old-relay.example.net 不算数了：这个账号照 Team「书房组」的配置",
                  Texts.mailTeamForwarders(b))
        }
        check("Team 的管理员那一行：信任的转发中转（几个用顿号连起来）、一个都不信",
              Texts.teamForwarders(["b.example.net", "relay.example.com"]).hasPrefix("信任 b.example.net、relay.example.com（不安全）：经它们转来")
              && Texts.teamForwarders([]).hasPrefix("不信任："))
        check("下面还有单独给账号的：给每个账号的一个都不信时不说只认 Anthropic 的签名；单独给的那一行带着别名和邮箱",
              Texts.teamForwarders([], others: true).hasPrefix("给每个账号的：不信任")
              && Texts.teamAccountForwarders(TeamAccount(tool: .claude, email: "grace@example.com", node: "US-C", alias: "team-1"), ["b.example.net", "c.example.org"])
                == "team-1（grace@example.com）单独信任 b.example.net、c.example.org（不安全）"
              && Texts.teamAccountForwarders(TeamAccount(tool: .claude, email: "grace@example.com", node: "US-C", alias: nil), ["b.example.net"])
                == "grace@example.com 单独信任 b.example.net（不安全）")
        // Team 给的 Gmail（cca 3.8.0 起）：user 就是它、source 是 account；这台设备单独配过、不算数的在 local
        check("mail.team_gmail：Team 给的 Gmail 带着 Team 的编号、名字和地址（user 就是它、source 是 account）；这台设备单独配过、不算数的在 local；没给的、旧版 cca 是 nil",
              grace?.teamGmail?.team == "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b" && grace?.teamGmail?.teamName == "书房组"
              && grace?.teamGmail?.user == "grace-inbox@example.com" && grace?.user == "grace-inbox@example.com" && grace?.isAccountSpecific == true
              && grace?.teamGmail?.local == "grace-old@example.com" && bob?.teamGmail == nil && dave?.teamGmail == nil && erin?.teamGmail == nil)
        if let g = grace?.teamGmail {
            check("「邮箱」一节：Team 给的 Gmail 说是哪个 Team 给的、这台 Mac 上改不了；这台 Mac 以前单独配的、不算数的另说一句",
                  Texts.mailTeamGmail(g, auto: true) == "用 Team「书房组」给的 grace-inbox@example.com 收登录邮件，登录时自动打开里面的链接。这台 Mac 上改不了，要改请找 Team 的管理员"
                  && Texts.mailTeamGmailStale(g) == "这台 Mac 单独给这个账号配的 grace-old@example.com 不算数了：这个账号用 Team「书房组」给的 Gmail",
                  Texts.mailTeamGmail(g, auto: true))
        }
        check("Team 的管理员那一块：收登录邮件的 Gmail 一个账号一行（带着别名和邮箱）",
              Texts.teamAccountGmail(TeamAccount(tool: .claude, email: "grace@example.com", node: "US-C", alias: "team-1"), "grace-inbox@example.com")
                == "team-1（grace@example.com）用 grace-inbox@example.com 收登录邮件"
              && Texts.teamAccountGmail(TeamAccount(tool: .claude, email: "grace@example.com", node: "US-C", alias: nil), "grace-inbox@example.com")
                == "grace@example.com 用 grace-inbox@example.com 收登录邮件")
        check("管理员那边默认的那一行（cca 4.1.17 起）：几个账号用着它，一个都没有的照实说；没有默认的、单独说了不用默认的",
              Texts.teamDefaultGmail("team-inbox@example.com", using: 3) == "默认用 team-inbox@example.com 收登录邮件：没单独设的 3 个账号都用它"
                  && Texts.teamDefaultGmail("team-inbox@example.com", using: 0) == "默认用 team-inbox@example.com 收登录邮件：现在没有账号用它"
                  && Texts.teamDefaultGmail(nil, using: 3) == "没有默认的：没单独设的账号照各台设备自己配的"
                  && Texts.teamAccountGmail(TeamAccount(tool: .claude, email: "carol@example.com", node: "US-C", alias: nil), nil)
                      == "carol@example.com 不用默认的，照各台设备自己配的")
    }

    // MARK: 模型：按需拉、打开、gate
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let mail = fixture("mail_list.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false); return
    }
    let t = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
        if Array(request.arguments.prefix(2)) == ["_gui", "mail-list"] { return response(0, stdout: mail) }
        if Array(request.arguments.prefix(2)) == ["mail", "open"] { return response(0) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m = makeModel(t)
    await m.start()
    check("hello.mail 为真时 mailSupported", m.mailSupported)
    func askedMail() -> [[String]] { t.requests.map(\.arguments).filter { Array($0.prefix(2)) == ["_gui", "mail-list"] } }
    guard let bob = m.accounts(.claude).first(where: { $0.can.mail && $0.mail?.configured == true }) else {
        check("夹具里有配置了邮箱的 Claude 账号（can.mail）", false); return
    }
    m.setMainVisible(true)
    m.selection = .account(bob.ref)
    check("开账号页不自动拉登录邮件（翻账号不卡）", askedMail().isEmpty)
    m.refreshMail(bob.ref)
    check("点「查看」后拉到了", await waitUntil { m.mailLists[bob.ref]?.doc?.rows.count == 4 }, "\(askedMail())")
    check("问的带 --account 这个账号、24 小时", askedMail().first == ["_gui", "mail-list", "--account", bob.key, "24"])
    // 打开某封（进 launch 闸门，不该 crash）
    if let h = m.mailLists[bob.ref]?.doc?.rows.first(where: { $0.openable })?.msg {
        m.openMailMessage(bob.ref, h)
        check("打开某封：跑了 mail open", await waitUntil { t.requests.contains { Array($0.arguments.prefix(2)) == ["mail", "open"] } })
    }

    // MARK: 旧版 cca（没有 hello.mail）：不显示
    let helloOld = hello.replacingOccurrences(of: "\"mail\": 1,", with: "")
    let t2 = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: helloOld) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let m2 = makeModel(t2)
    await m2.start()
    check("旧版 cca 没有 hello.mail：mailSupported 为假", !m2.mailSupported)
    if let bob2 = m2.accounts(.claude).first(where: { $0.can.mail }) {
        m2.refreshMail(bob2.ref)
        check("mailSupported 为假时不拉登录邮件", t2.requests.allSatisfy { Array($0.arguments.prefix(2)) != ["_gui", "mail-list"] })
    }
}
