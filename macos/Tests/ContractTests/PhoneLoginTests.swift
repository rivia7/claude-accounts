import Foundation

// MARK: 在 iOS 设备上登录：自己的窗口，不占着主窗口（PROTOCOL 4.15）

/// cca 停下来问的一页
private func askPage(_ seq: Int, _ q: String = "ios.verify", title: String = "在 iOS 设备上完成验证", message: String = "") -> CcaEvent {
    .ask(AskEvent(seq: seq, q: q, title: title, message: message, fields: [PromptField(id: "v", kind: .text, label: "授权码", optional: true)]))
}

/// 几个账号：Claude 的 k1（能在 iOS 设备上登录）、k2，ChatGPT 的 c1、c2
private let phoneState: String = {
    func row(_ key: String, _ email: String, _ name: String, login: String) -> String {
        #"{"key":"\#(key)","id":"\#(email)","alias":"\#(name)","email":"\#(email)","name":"\#(name)","label":"\#(name)","kind":"oauth","login":"\#(login)","can":{"app":true,"web":true,"cli":true,"check":true,"mail":true,"ios_login":true},"ios_login":{"ready":true,"source":"account","device":"iPhone-A","browser":"chrome","browser_mode":"auto","auto":false}}"#
    }
    func tool(_ id: String, _ prefix: String, _ rows: [String]) -> String {
        #"{"id":"\#(id)","label":"\#(id)","app_label":"App","cli_prefix":[\#(prefix)],"enabled":true,"accounts":[\#(rows.joined(separator: ","))]}"#
    }
    return #"{"version":1,"kind":"state","generated_at":1794042000.0,"cca_version":"9.9.9","errors":[],"notices":[],"config":{"ios_login":{"configured":true,"auto":false,"screen":true}},"routing":{},"tools":["#
        + tool("claude", "", [row("work(k1@example.com)", "k1@example.com", "work", login: "logged_out"), row("k2@example.com", "k2@example.com", "", login: "logged_in")]) + ","
        + tool("codex", #""codex""#, [row("c1@example.com", "c1@example.com", "", login: "logged_in"), row("c2@example.com", "c2@example.com", "", login: "logged_in")]) + "]}"
}()

private let phoneHello = #"{"version":1,"kind":"hello","api":1,"prompt":1,"forms":1,"ios_login":1,"resume":1,"cca_version":"9.9.9","installed":true,"home":"/nonexistent/.cca","tools":{"claude":{"enabled":true,"bin":null},"codex":{"enabled":true,"bin":null}},"gui":{"app":"/x","app_version":null,"staged_version":null}}"#

@MainActor func phoneLoginTests() async {
    section("在 iOS 设备上登录：流程的停、叫人")
    let k1 = AccountRef(tool: .claude, key: "work(k1@example.com)"), k2 = AccountRef(tool: .claude, key: "k2@example.com")
    let c1 = AccountRef(tool: .codex, key: "c1@example.com"), c2 = AccountRef(tool: .codex, key: "c2@example.com")
    func login(_ r: AccountRef) -> Handoff { .iosLogin(prefix: r.tool == .codex ? ["codex"] : [], key: r.key, name: r.key, relogin: false) }

    // 哪一条命令是登录、登录的是谁：在哪登录都算
    check("登录的是哪个账号：在手机上、在这台 Mac 上、三种工具",
          login(k1).loginAccount == k1 && login(c1).loginAccount == c1
          && Handoff.localLogin(prefix: ["codex"], key: c1.key, name: "", relogin: true).loginAccount == c1
          && Handoff.login(prefix: [], key: k2.key, name: "").loginAccount == k2
          && Handoff.iosLogin(prefix: ["agy"], key: "a@example.com", name: "", relogin: true).loginAccount == AccountRef(tool: .agy, key: "a@example.com"))
    check("别的命令不算登录", Handoff.addAPI().loginAccount == nil && Handoff.addAccount(prefix: ["codex"], product: "ChatGPT").loginAccount == nil
          && Handoff.session(prefix: [], key: "k", name: "k", directory: "/tmp").loginAccount == nil && Handoff.iosSetup().loginAccount == nil)

    @MainActor final class Seen {
        var ends: [FlowModel.End] = []
        var moves: [FlowModel.Phase] = []
    }
    func make(_ h: Handoff? = nil) -> (ScriptedSession, FlowModel, Seen) {
        let s = ScriptedSession(), seen = Seen()
        let f = FlowModel(handoff: h ?? login(k1), session: s, onMove: { f, _ in seen.moves.append(f.phase) }) { _, e in seen.ends.append(e) }
        return (s, f, seen)
    }
    func asking(_ f: FlowModel?, _ seq: Int = 1) async -> Bool {
        await waitUntil { if case .asking(let e) = f?.phase { return e.seq == seq }; return false }
    }

    do {
        let (s, f, seen) = make()
        s.feed(askPage(1))
        _ = await asking(f)
        check("停下来问：换了一步就说一声", f.isRunning && seen.moves.count == 1)
        f.draft["v"] = "CODE"
        f.cancel()
        check("问着的时候停掉：不再答，等 cca 给手机锁屏，还没有结束", s.closed == 1 && s.stopped == 0 && seen.ends.isEmpty && f.stopping
              && f.phase == .working && f.isRunning && f.draft.isEmpty)
        s.feed(askPage(2))
        try? await Task.sleep(nanoseconds: 60_000_000)
        check("收尾时再来的问题不显示", f.phase == .working)
        f.stop()
        check("已经在停：再点没有用", s.stopped == 0 && s.closed == 1)
        s.feed(.fail(FailEvent(code: .cancelled, message: "已取消")))
        s.finish(143)
        check("cca 退出了才算完：是停掉的，不是没做成", await waitUntil { seen.ends == [.cancelled] } && f.phase == .working)
    }
    do {
        let (s, f, seen) = make()
        f.stop()
        check("cca 在操作时停掉：发停止，等它收尾", s.stopped == 1 && f.stopping && seen.ends.isEmpty && f.isRunning)
        s.finish(143, stderr: "terminated")
        check("停掉的不是没做成：没有失败页", await waitUntil { seen.ends == [.cancelled] } && f.phase == .working)
    }
    do {
        let (s, f, seen) = make()
        f.stop()
        let r = ResultEvent(code: .iosLoggedIn, route: nil, node: nil, port: nil, message: "已登录", tool: .claude, key: k1.key)
        s.feed(.result(r))
        s.finish(0)
        check("停的那一下正好登录完了：照登录好了算", await waitUntil { seen.ends == [.success(r)] })
    }
    do {
        let (s, f, seen) = make(.addAPI())
        s.feed(askPage(1))
        _ = await asking(f)
        f.cancel()
        check("别的流程取消还是马上结束", seen.ends == [.cancelled] && !f.stopping)
        s.finish(143)
    }
    do {
        let (s, f, _) = make()
        check("还没看到过画面", !f.hadPicture)
        s.feed(.screen(ScreenEvent(label: "iPhone-A", why: "没有在跑 Device Hub")))
        _ = await waitUntil { f.screen != nil }
        check("看不了的不算看到过", !f.hadPicture)
        s.feed(.screen(ScreenEvent(label: "iPhone-A", ws: "ws://127.0.0.1:1/ws/x")))
        s.feed(.screen(ScreenEvent(label: "iPhone-A")))
        check("画面收走了：记得看到过", await waitUntil { f.hadPicture && f.screen == nil })
        s.finish(1)
        check("没登录成：不在跑了", await waitUntil { !f.isRunning })
    }

    section("在 iOS 设备上登录：App 照常用")
    func open(_ sessions: [ScriptedSession], hello: String = phoneHello) async -> (ScriptedTransport, AppModel, HookLog) {
        let t = ScriptedTransport { r, _ in
            if r.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
            if r.arguments == ["_gui", "state"] { return response(0, stdout: phoneState) }
            return response(0)
        }
        t.sessions = sessions
        let log = HookLog()
        let m = makeModel(t, log: log)
        await m.connect()
        return (t, m, log)
    }
    func states(_ t: ScriptedTransport) -> Int { t.requests.filter { $0.arguments == ["_gui", "state"] }.count }
    func kind(_ m: AppModel, _ r: AccountRef) -> ActivityKind? { m.activity(r)?.kind }

    do {
        let s = ScriptedSession(), other = ScriptedSession()
        let (t, m, log) = await open([s, other])
        guard let a = m.account(k1), let b = m.account(k2) else {
            check("数据里有这几个账号", false)
            return
        }
        m.reloginOnIOS(a)
        check("登录开在自己的窗口里：主窗口上没有弹层，不占别的流程", t.started == [["login", k1.key, "--ios"]] && m.flow == nil && m.sheet == nil
              && m.phoneLogin?.ref == k1 && log.phone == [.show])
        check("只有这个账号在忙", kind(m, k1) == .iosLogin(.working) && kind(m, k2) == nil && kind(m, c1) == nil && m.phoneLoginRunning(k1) && !m.phoneLoginRunning(k2)
              && !m.phoneLoginWaiting && !m.needsAttention)
        check("登录要验证码：这个账号的登录邮件照样打得开", !m.mailBusy(k1))

        m.checkExit(k2)
        check("别的账号照常：检测出口", kind(m, k2) == .check && m.mailBusy(k2))
        m.checkExit(k1)
        m.openApp(k1)
        _ = await waitUntil { kind(m, k2) == nil }
        check("在登录的账号：检测、打开 App 等它完", t.requests.contains { $0.arguments.contains("check") && $0.arguments.contains(k2.key) }
              && !t.requests.contains { $0.arguments.contains(k1.key) } && kind(m, k1) == .iosLogin(.working))
        if let r = try? JSONDecoder().decode(SessionResume.self, from: Data(#"{"account":"\#(k1.key)"}"#.utf8)) { m.resumeSession(.claude, "s1", r) }
        check("它以前的会话也先不续接，说等登录完", m.toast?.text == "work 正在 iOS 设备上登录，完成后再续接", m.toast?.text ?? "")
        m.run(.addAPI())
        check("别的流程照常在主窗口上问", t.started.last == ["add", "api"] && m.flow != nil && m.phoneLogin?.ref == k1)
        other.finish(0)
        _ = await waitUntil { m.flow == nil }
        check("那个流程完了，登录还在", m.phoneLoginRunning(k1) && log.phone == [.show])

        // 要人过来：窗口出来（不抢键盘），菜单栏图标带标记
        s.feed(askPage(1))
        _ = await asking(m.phoneLogin?.flow)
        check("停下来等人：叫一声，菜单栏图标带标记", kind(m, k1) == .iosLogin(.waiting) && m.phoneLoginWaiting && m.needsAttention
              && log.phone == [.show, .attention(PhoneLoginNotice(account: k1, title: "登录停下来等你", subtitle: "work · Claude", body: "在 iOS 设备上完成验证"))], "\(log.phone)")
        s.feed(askPage(2, message: "画面开好了"))
        _ = await asking(m.phoneLogin?.flow, 2)
        check("同一题换了说明再发：不重复叫", log.phone.count == 2)
        m.closePhoneLogin()
        check("关掉窗口：登录照常进行", m.phoneLoginRunning(k1) && log.phone.count == 2)
        m.showPhoneLogin()
        check("要看的时候再打开", log.phone.last == .show)
        m.phoneLogin?.flow.submit()
        check("交了答案：又是 cca 在操作", kind(m, k1) == .iosLogin(.working) && !m.needsAttention)
        s.feed(askPage(3))
        _ = await asking(m.phoneLogin?.flow, 3)
        check("又停下来：再叫一次", log.phone.count == 4 && { if case .attention = log.phone.last { return true }; return false }())
        m.phoneLogin?.flow.submit()

        // 登录好了：窗口自己关，主窗口上说一声，重新读账号的状态
        let before = states(t)
        s.feed(.result(ResultEvent(code: .iosLoggedIn, route: nil, node: nil, port: nil, message: "work 已登录", tool: .claude, key: k1.key)))
        s.finish(0)
        _ = await waitUntil { m.phoneLogin == nil }
        check("登录好了：窗口关掉，带着一句给通知用的，主窗口上也说一声", m.phoneLogin == nil && m.toast?.text == "work 已登录" && m.toast?.style == .success && kind(m, k1) == nil
              && log.phone.last == .close(PhoneLoginNotice(account: k1, title: "登录完成", subtitle: "work · Claude", body: "work 已登录")))
        check("重新读账号的状态", await waitUntil { states(t) > before })
        check("登录着的账号在这台 Mac 上重新登录还是先问", { m.relogin(b); if case .handoff = m.sheet { return true }; return false }())
        m.shutdown()
    }
    do {
        // 同一时间一个：同一个账号再点是把窗口叫出来，别的账号等它完
        let s = ScriptedSession()
        let (t, m, log) = await open([s, ScriptedSession(), ScriptedSession()])
        guard let a = m.account(k1), let b = m.account(k2), let d = m.account(c2) else { return check("数据里有这几个账号", false) }
        m.run(login(k1))
        m.relogin(a)
        m.reloginLocal(a)
        m.reloginOnIOS(a)
        check("同一个账号再点登录（在哪登录都一样）：叫出那个窗口，不再开一次", t.started.count == 1 && log.phone == [.show, .show, .show, .show] && m.sheet == nil && m.toast == nil)
        m.reloginOnIOS(b)
        check("别的账号也要在手机上登录：说在等谁", t.started.count == 1 && m.toast?.text == "work 正在 iOS 设备上登录，完成后再登录 k2@example.com" && log.phone.count == 5)
        m.relogin(b)
        check("在这台 Mac 上登录别的账号：不挡", { if case .handoff = m.sheet { return true }; return false }() && log.phone.count == 5)
        m.dismissSheet()
        m.reloginLocal(d)
        check("手机上登录的是 Claude 账号：ChatGPT 账号在这台 Mac 上照样登录", { if case .handoff = m.sheet { return true }; return false }())
        m.dismissSheet()

        m.showToast("", .info)
        m.beginRename(k1)
        check("在登录的账号先不改别名", m.aliasEditing == nil && m.toast?.text.contains("完成后再改别名") == true)
        m.openSession(k1, directory: "/tmp")
        check("也先不开终端", log.opened.isEmpty && m.toast?.text.contains("完成后再打开") == true)
        m.updateAndRelaunch()
        check("更新要重新打开 App：等登录完", !m.updating && m.toast?.text == "work 正在 iOS 设备上登录，完成后再更新" && log.phone.count == 6)

        m.phoneLogin?.flow.stop()
        m.reloginOnIOS(b)
        check("停的时候在收尾：手机还没锁屏，还是等它", kind(m, k1) == .iosLogin(.stopping) && t.started.count == 1 && m.toast?.text == "正在停止 work 的登录，完成后再登录 k2@example.com")
        s.finish(143)
        _ = await waitUntil { m.phoneLogin == nil }
        check("停好了：窗口关掉，不是没做成", m.phoneLogin == nil && log.phone.last == .close(nil) && m.toast?.text == "已停止登录 work" && m.sheet == nil)
        m.reloginOnIOS(b)
        check("这时别的账号就能登录了", t.started.count == 2 && m.phoneLogin?.ref == k2)
        m.shutdown()
        check("退出 App：正在登录的停掉", m.phoneLogin?.flow.stopping == true)
    }
    do {
        // ChatGPT 账号在哪登录都一次一个：都用这台 Mac 的 1455 端口
        let (t, m, log) = await open([ScriptedSession()])
        guard let d = m.account(c2), let a = m.account(k1) else { return check("数据里有这几个账号", false) }
        m.run(login(c1))
        check("ChatGPT 账号的命令带 codex", t.started == [["codex", "login", c1.key, "--ios"]] && m.phoneLogin?.ref == c1)
        m.reloginLocal(d)
        check("ChatGPT 账号正在手机上登录：另一个在这台 Mac 上也等它", m.sheet == nil && log.phone == [.show, .show]
              && m.toast?.text == "c1@example.com 正在 iOS 设备上登录，完成后再登录 c2@example.com")
        m.reloginLocal(a)
        check("Claude 账号在这台 Mac 上照样登录（没登录的不用先问）", log.phone.count == 2 && m.toast?.text == "找不到 cca")   // 测试里没有 cca 的路径，走到 runInTerminal 就说找不到
        m.shutdown()
    }
    do {
        // 没登录成：那一页留着，看过了才没有；换一个登录就换成新的
        let s = ScriptedSession(), next = ScriptedSession(), last = ScriptedSession()
        let (t, m, log) = await open([s, next, last])
        m.run(login(k1))
        let before = states(t)
        s.feed(.fail(FailEvent(code: .error, message: "连不上控机")))
        s.finish(1)
        _ = await waitUntil { !m.phoneLoginRunning() }
        check("没登录成：叫一声，窗口里留着为什么", m.phoneLogin != nil && log.phone == [.show, .attention(PhoneLoginNotice(account: k1, title: "没有登录成", subtitle: "work · Claude", body: "连不上控机"))])
        check("账号不忙了，菜单栏图标还带着标记", kind(m, k1) == nil && m.needsAttention)
        check("原来的登录可能已经退出了：重新读账号的状态", await waitUntil { states(t) > before })
        m.run(login(k2))
        check("接着登录别的：那一页换成新的", t.started.count == 2 && m.phoneLogin?.ref == k2 && m.phoneLoginRunning(k2) && log.phone.last == .show && !m.needsAttention)
        next.feed(.result(ResultEvent(code: .iosLoggedIn, route: nil, node: nil, port: nil, message: "已登录", tool: .claude, key: k2.key)))
        next.feed(.fail(FailEvent(code: .syncFailed, message: "路由器同步没完成")))
        next.finish(0)
        _ = await waitUntil { !m.phoneLoginRunning() }
        check("登录好了但有要留意的：留着，叫一声", m.phoneLogin != nil
              && log.phone.last == .attention(PhoneLoginNotice(account: k2, title: "登录完成，有要留意的", subtitle: "k2@example.com · Claude", body: "路由器同步没完成")))
        m.closePhoneLogin()
        check("看过了：没有了", m.phoneLogin == nil && log.phone.last == .close(nil) && !m.needsAttention)
        m.run(login(k1))
        let t1 = TerminalEvent(code: .browserSetup, argv: ["browser", "setup"], display: "cca browser setup", message: "准备浏览器")
        last.feed(.terminal(t1))
        last.finish(1)
        _ = await waitUntil { m.phoneLogin == nil }
        check("cca 说这一步要在终端里做：窗口关掉，主窗口弹终端交接", log.phone.last == .close(nil) && m.sheet == .handoff(Handoff(event: t1)))
        m.shutdown()
    }
    do {
        let (t, m, log) = await open([ScriptedSession()])
        m.updateAndRelaunch()
        m.run(login(k1))
        check("正在更新 App：先不登录（更新完要重新打开）", m.updating && t.started.isEmpty && m.phoneLogin == nil && log.phone.isEmpty && m.toast?.text == "正在更新 cca App，更新完再登录")
        m.shutdown()
    }
    do {
        let (t, m, log) = await open([ScriptedSession()])
        m.iosTest(k1)
        m.run(login(k1))
        check("正在测试这个账号的手机：等它测完", t.started.isEmpty && log.phone.isEmpty && m.toast?.text == "正在连接 work 的 iOS 设备，完成后再登录")
        _ = await waitUntil { m.activity(k1) == nil }
        m.run(login(k1))
        check("测完了就能登录", t.started.count == 1 && m.phoneLoginRunning(k1))
        m.shutdown()
    }
    do {
        let (t, m, log) = await open([ScriptedSession()], hello: phoneHello.replacingOccurrences(of: #""prompt":1,"#, with: ""))
        m.run(login(k1))
        check("cca 太旧、不能在 App 里问：照旧在终端里", t.started.isEmpty && m.phoneLogin == nil && log.phone.isEmpty && m.toast?.text == "找不到 cca")
        m.shutdown()
    }

    section("在 iOS 设备上登录：说法、窗口放在哪")
    func act(_ s: PhoneLogin.Step) -> String { Texts.activity(Activity(kind: .iosLogin(s)), appLabel: "Claude App") }
    check("账号旁边写着在做什么", act(.working) == "在 iOS 设备上登录…" && act(.waiting) == "登录停下来等你" && act(.stopping) == "正在停止登录…")
    let failure = Failure(reason: .command, code: nil, message: "连不上", stderrTail: "", exitCode: 1, tool: nil, key: nil)
    check("菜单栏面板里的那一行", Texts.phoneLoginLine("工作", .working, stopping: false) == "工作 正在 iOS 设备上登录…"
          && Texts.phoneLoginLine("工作", .working, stopping: true) == "正在停止 工作 的登录…" && Texts.phoneLoginLine("工作", .failed(failure), stopping: false) == "工作 没有登录成"
          && Texts.phoneLoginLine("工作", .warned(message: "", warnings: []), stopping: false) == "工作 登录完成，有要留意的")
    check("cca 在操作时不用叫人", Texts.phoneLoginNotice(k1, name: "工作", .working) == nil)
    func idle(_ why: String? = nil, on: Bool = true, had: Bool = false, running: Bool = true) -> String { Texts.phonePictureIdle(why: why, on: on, had: had, running: running) }
    check("没有画面时写着为什么", idle() == "正在等手机的画面…" && idle("没有在跑 Device Hub") == "这次没有手机的实时画面：没有在跑 Device Hub。登录照常进行。"
          && idle(on: false) == "设置里没有开手机的实时画面，轮到你操作时才显示" && idle(had: true) == "画面已经关了，cca 在给手机锁屏"
          && idle(had: true, running: false) == "登录已经结束，手机的画面关了" && idle(running: false) == "登录已经结束")

    let size = PhoneLogin.windowSize, room = CGRect(x: 0, y: 40, width: 1920, height: 1015)
    func place(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat = 1080, _ h: CGFloat = 720, _ r: CGRect? = nil) -> CGPoint {
        PhoneLogin.place(size, beside: CGRect(x: x, y: y, width: w, height: h), in: r ?? room)
    }
    check("放在主窗口右边，顶上对齐", place(60, 200) == CGPoint(x: 1152, y: 920 - size.height))
    check("右边放不下：放左边", place(800, 200) == CGPoint(x: 800 - 12 - size.width, y: 920 - size.height))
    let shifted = place(400, 200, 1200)
    check("两边都放不下：靠右边、往下错开，主窗口的标题露着", shifted.x == 1920 - size.width && shifted.y == 920 - size.height - 44)
    check("没有主窗口：屏幕中间", PhoneLogin.place(size, beside: nil, in: room) == CGPoint(x: 960 - size.width / 2, y: 547.5 - size.height / 2))
    let small = CGRect(x: -1280, y: 0, width: 1280, height: 700)
    let inside = place(-1270, 0, 1260, 700, small)
    check("不出屏幕（副屏的坐标是负的也一样）", inside.x >= small.minX && inside.x + size.width <= small.maxX && inside.y >= small.minY && inside.y + size.height <= small.maxY)
}
