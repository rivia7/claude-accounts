#if DEBUG
import CcaRemoteKit
import Foundation
import UIKit

/// 只在调试版里：tests/ios_kit.rs 的 in_the_simulator 在模拟器里开 App，用启动参数让它自己走一遍（不点界面），结果一行一行打到 stdout：
/// - `-test-pair <链接>`：直接配对（不问那一句）→ `pair ok <配对编号>` / `pair fail <原因>`
/// - `-test-attach`：配好以后（或者本来就配过）等会话列出来，接入第一个在线的 → `state open` …
/// - `-test-launch <模板编号>`（可以再给 `-test-line <开场白>`）：配好以后（或者本来就配过）等启动器列出这个模板，照「新建会话」那样启动 →
///   `launch size 列 行`（新会话照多大起）、`launch ok <新会话的编号>` / `launch fail <原因码> <App 说的那句话>`；起来了接着像 -test-attach 那样
///   接入它（`state open` …，后面几项照样）。那台电脑的 cca 让挑账号时（3.7.10 起）挑 `-test-account <名字>` 给的那个，没给的话能挑的只有
///   一个时挑它，挑不出来是 `launch fail no_pick`。模板没写文件夹的先问那台电脑能选哪些项目 → `launch projects 几个`（没问到是
///   `launch fail no_projects <App 说的那句话>`），选 `-test-dir <路径>` 给的那个，没给的话只有一个时选它，选不出来是 `launch fail no_project`
/// - `-test-resume <会话的编号>`（HostResume.id；可以再给 `-test-account <名字>`）：同上，等「会话与评审」里有这个以前的会话，照「续接」那样请电脑
///   接着它（给了名字的照「换个账号续接」）→ `resume ok <新会话的编号>` / `resume fail <原因码> <App 说的那句话>`（列表里没有它是 no_past，
///   没有叫这个名字、能换成的账号是 no_pick）；起来了接着像 -test-attach 那样
/// - `-test-schedule <模板编号>`（`-test-line <让它做什么>`、`-test-then <改成什么>`，里面的 \n 是换行）：配好以后（或者本来就配过）换到「定时任务」，等 App 自己要到
///   那台电脑的 → `schedule list 几个任务 几个推荐的`；照按钮做的那几样走，每做成一样说一句：照这个模板加一个 → `schedule added 名字 会用哪个账号`，现在就跑、收场以后点开详情
///   → `schedule ran 结果 改了几个文件 它说的`（停 4 秒，让测试截一张），合并 → `schedule merged`，改成 -test-then 的那一句 → `schedule edited`，再跑一次
///   （又是 ran），不要了 → 电脑上的 cca 先问的 `schedule asks 那一句`，同意了 → `schedule dropped`，删掉 → `schedule removed`；哪一步没成是 `schedule fail 哪一步 App 说的那句话`
/// - `-test-restore`（不带 -test-pair、-test-attach）：当成被系统关掉以后再打开，照场景里记着的接上（AppModel.restore；别的 -test- 开关在时
///   不接，-test-open 除外），等它把终端接上、显示出来 → `restored 会话编号` / `restore fail none`（60 秒没有），接着像 -test-attach 那样（`state open` …，后面几项照样）
/// - `-test-open <链接>`：当成点了小组件、别处的链接（AppModel.open），再看 10 秒有没有终端显示出来 → `opened 会话编号` / `opened none`
///   （被系统关掉以后再打开时先点了链接的：照用户点的，不接回记着的终端）
/// - `-test-type <文字>`：接上以后敲进去（\r 结尾）
/// - `-test-keys`：（敲完以后）点按键条（「一直显示按键条」默认开着：终端下面的那一条）的 Esc、⇧Tab、/、↑，「快捷键」菜单里的「选模型」
///   （Claude Code 的 Alt+P），再点「换行」→ `keys legacy`；然后敲 `kitty`（\r 结尾：假的客户端照它开 kitty 键盘协议），等终端开了，
///   点 Esc、⇧Tab、换行；接着键盘时那一条没有回车（`keys fail enter_shown`），收起键盘以后才有：点它把这一行交出去 → `keys kitty`
///   （收起键盘以后还点不到是 `keys fail no_enter`）
/// - `-test-note`：会话推来的通知不真的弹（不要权限），说出来 → `note 标题|副标题|正文`
/// - `-test-wheel`：（敲完以后）等会话开了鼠标上报，当成手指往下拖了三行 → `wheel`（会话那头收到三格往上的滚轮，一次写过去）
/// - `-test-swipe`：（滚轮以后）等会话里的程序（假的客户端的 scroll：第 0 行是「scroll ready」）画出来，当成手指在当中往下拖 12 行
///   （0.4 秒）、松手时每秒还走 40 行（SizedTerminalView.testSwipe，和手势走的同一路：照节奏发滚轮、拼传回来的几帧、惯性、停稳）；
///   松手的那一刻、停稳以后各截一张（App 临时目录里的 swipe-1.png、swipe-2.png）→ `swiped 那头翻了几行 frames 几帧 rendered 其中自己画的
///   veil 盖着的那一层摆了几次 …`（后面几项见 SizedTerminalView 的 Roll.metrics）。接着等第 0 行换成另一个（测试退出那个程序、再开一个
///   画面晚 80 毫秒传回来的），往下拖 24 行（0.8 秒）、松手时每秒还走 30 行 → `swiped …`。再等第 0 行换成只比一屏多 9 行、像 less 那样收方向键的，
///   手机上打一个空格（会话照手机排），往下拖 12 行、松手时每秒 60 行（甩到顶）→ `swiped …`，马上往上拖 20 行、每秒 60 行（甩回最下面）→
///   `swiped …`。最后等第 0 行换成画在普通屏幕上的一块：像 Claude Code 的 /btw 那样一下方向键翻 3 行的、像评审的窗口那样一下翻几行写在
///   修饰里的（画面晚 80 毫秒），各先打一个空格、往下拖 12 行（0.5 秒）、松手时每秒 30 行，松手的那一刻各截一张（swipe-btw.png、swipe-pane.png）→
///   `swiped …`（头一个不是滚轮是 `swiped fail not-wheel`，没等到是 `not-ready` / `not-lagged` / `not-again` / `not-sized` / `not-btw` /
///   `not-pane`，后面是那时的样子）
/// - `-test-sizes`：终端照多大排了 → `shown 列 行`；报给会话的这台手机的窗口大小 → `natural 列 行`
/// - `-test-push-only`：「已关闭的会话也推送」关掉（只推 App 里开着的会话）
/// - `-test-push-token <十六进制>`：不向 Apple 要推送令牌，用这个；当作允许发通知、不弹那一问。配好以后在服务器上登记 →
///   `push 服务器 ok|原因`（只推开着的会话时 ok 后面是 only：服务器认了，all：旧的服务器不认；要额度的通知时最后是 usage：服务器认了，
///   no-usage：旧的服务器推不了），通知扩展读得到的通知密钥 → `keys 几把 配对编号…`；最后等 App 的临时目录里出现 pushed.json（测试放进来的
///   推送服务收到的那一份），像通知扩展那样解开 → `pushed 标题|副标题|正文|会话编号`（解不开是 `pushed fail`）
/// - `-test-glance`：配好以后（或者本来就配过）每秒取一次，等写给小组件的那一份里有账号，像小组件那样读（GlanceStore：只在共用的
///   分组里找）→ `glance 几个账号 工具:名字:标签=百分比,…`（头一个账号；60 秒还没有是 `glance none`）
/// - `-test-leave`：（上面几项做完以后）先自己查一次列表 → `attached viewers 几处`（服务器数的接入：接着时算着这台手机）；再像点了左上角的
///   返回那样退出终端页（导航退一页，SwiftUI 照它改：AppModel.leaveTerminal）→ App 不再留着接着的终端：`left ok`（还留着是 `left fail 几个`，
///   找不到推着终端页的导航是 `left fail no_nav`）；回到列表以后 App 自己再查到的 → `left viewers 几处`（不是 0 时后面另说返回后几秒查到的、
///   几秒时没了；tests/ios_kit.rs 的 in_the_simulator）
/// - `-test-watch`：（接上、上面几项做完以后）一直看着：会话的状态变了 → `state …`；App 到了后台 → `phase background 还能在后台运行几秒`
///   （AppModel.wentBackground 向系统要的那一会儿；没要到是 -1）；回到前台 → `phase active 在后台时最长停了几秒`（挂起过的话就是
///   挂起了多久），再等 4 秒（Attachment.nudge 看连接还活不活着要 3 秒）、等会话接着（最多 60 秒）→ `back open 回来以后过了几秒` /
///   `back fail 状态`；带了 `-test-again <文字>` 时接着敲进去（\r 结尾）→ `typed again`（tests/ios_kit.rs 的 back_from_the_background）。
///   App 的状态（UIApplication.applicationState）每变一次另说一句 `app active|inactive|background`；连接的事（CcaRemoteKit 的
///   `Attachment.spy`）另说 `link drop 原因`、`link wake 回到前台时多久没听到对面`、`link grace 等了一会儿再看`（查问题用）
/// 正式版没有这些（`#if DEBUG`）
@MainActor
enum TestDriver {
    private static var args: [String] { ProcessInfo.processInfo.arguments }

    private static func value(_ k: String) -> String? {
        guard let i = args.firstIndex(of: k), i + 1 < args.count else { return nil }
        return args[i + 1]
    }

    /// Pusher 起来之前
    static func prepare() {
        // 只看着连接的（-test-watch）也不弹「能不能发通知」：弹着的时候 App 一直是 inactive，回到前台也到不了 active
        if value("-test-schedule") != nil { Pusher.shared.testing = true }   // 同上：弹着的时候「定时任务」不算看得见，App 不去要
        if args.contains("-test-watch") {
            Pusher.shared.testing = true
            // 连接的事（查问题用：断开的原因、回到前台时多久没听到对面）
            Attachment.spy = { w in Task { @MainActor in say("link " + w) } }
        }
        guard value("-test-push-token") != nil else { return }
        Pusher.shared.testing = true
        Pusher.shared.spy = { say($0) }
        Pusher.shared.closedToo = !args.contains("-test-push-only")
    }

    static func run(_ model: AppModel) async {
        if args.contains("-test-sizes") {
            TerminalSurface.sizeSpy = { say($0) }
        }
        if args.contains("-test-note") {
            Notifier.spy = { say("note \($0)|\($1)|\($2)") }
        }
        if let token = value("-test-push-token") {
            Pusher.shared.testToken(token)
        }
        if let link = value("-test-pair") {
            guard let inv = PairInvite(link) else { return say("pair fail link") }
            model.pair(inv)
            while true {
                try? await Task.sleep(for: .milliseconds(100))
                switch model.pairing {
                case .done(let p): say("pair ok \(p.pid)")
                case .failed(_, let m): return say("pair fail \(m)")
                default: continue
                }
                break
            }
            model.cancelPairing()
            if value("-test-push-token") != nil {
                // 通知扩展那样读（只在共用的分组里找）
                let keys = NoteKeychain.read(group: NoteKeychain.group)
                say("keys \(keys.count) " + keys.map(\.pid).sorted().joined(separator: " "))
            }
        }
        if args.contains("-test-glance") {
            Task { await glance(model) }
        }
        if let link = value("-test-open") {
            guard let url = URL(string: link) else { return say("opened fail link") }
            model.open(url)
            for _ in 0..<100 {
                if let t = model.terminal { return say("opened \(t.session.sid)") }
                try? await Task.sleep(for: .milliseconds(100))
            }
            return say("opened none")
        }
        if let id = value("-test-schedule") { return await schedule(model, id) }
        let t: TerminalSession
        if let id = value("-test-launch") {
            guard let launched = await launch(model, id) else { return }
            t = launched
        } else if let id = value("-test-resume") {
            guard let resumed = await resume(model, id) else { return }
            t = resumed
        } else if args.contains("-test-restore") {
            var restored: TerminalSession?
            for _ in 0..<600 where restored == nil {
                restored = model.terminal
                if restored == nil { try? await Task.sleep(for: .milliseconds(100)) }
            }
            guard let restored else { return say("restore fail none") }
            say("restored \(restored.session.sid)")
            t = restored
        } else {
            guard args.contains("-test-attach") else { return }
            var target: (Peer, RemoteSession)?
            for _ in 0..<60 where target == nil {
                await model.fetch()
                for p in model.peers + model.shares {
                    if let s = model.listing(p)?.sessions.first(where: \.attachable) {
                        target = (p, s)
                        break
                    }
                }
                if target == nil { try? await Task.sleep(for: .milliseconds(500)) }
            }
            guard let (peer, session) = target else { return say("attach fail no_session") }
            say("session \(session.sid)")
            model.attach(session, on: peer, readOnly: false)
            guard let attached = model.terminal else { return }
            t = attached
        }
        var last = ""
        for _ in 0..<300 {
            let now = "\(t.state)"
            if now != last {
                say("state \(stateWord(t.state))")
                last = now
            }
            if t.isOpen { break }
            if t.isClosed { return }
            try? await Task.sleep(for: .milliseconds(100))
        }
        if let text = value("-test-type") {
            try? await Task.sleep(for: .milliseconds(300))
            t.send(Bytes((text + "\r").utf8))
            say("typed")
        }
        if args.contains("-test-keys") {
            guard await keys(t) else { return }
        }
        if args.contains("-test-wheel") {
            var rolled = false
            for _ in 0..<300 {
                if TerminalSurface.of(t).testDrag(rows: 3) {
                    rolled = true
                    break
                }
                try? await Task.sleep(for: .milliseconds(100))
            }
            say(rolled ? "wheel" : "wheel fail")
            guard rolled else { return }
        }
        if args.contains("-test-swipe") {
            guard await swipe(t) else { return }
        }
        if value("-test-push-token") != nil {
            await openPushed()
        }
        if args.contains("-test-leave") {
            await leave(model, t)
        }
        if args.contains("-test-watch") {
            await watch(t)
        }
    }

    /// -test-schedule（见最上面）：列表、任务、运行记录都等 App 自己去要（不替它刷新），改的都经按钮做的那几样（AppModel 的 saveScheduleTask、schedule……）
    private static func schedule(_ model: AppModel, _ template: String) async {
        func fail(_ step: String, _ why: String? = nil) { say("schedule fail \(step) \(why ?? model.toast?.text ?? "")") }
        func words(_ k: String) -> String { (value(k) ?? "").replacingOccurrences(of: #"\n"#, with: "\n") }
        func shelf() -> ScheduleShelf? { model.scheduleShelves.first(where: \.canAdd) }
        func listed() -> LaunchTemplate? { shelf().flatMap { model.launcher($0.peer) }?.info.templates.first { $0.id == template } }
        /// 填好开着的那一页、存：存好了它自己关掉，给出列表里新的那一份
        func save(_ prompt: String) async -> ScheduleTask? {
            guard let d = model.scheduleDraft else {
                fail("page")
                return nil
            }
            d.prompt = prompt
            model.saveScheduleTask(d)
            guard await until(60, { model.scheduleDraft == nil || d.error != nil }), d.error == nil,
                  let now = shelf()?.tasks.first(where: { $0.item.prompt == prompt })?.item else {
                fail("save", d.error ?? d.lacks)
                return nil
            }
            return now
        }
        /// 现在就跑，等它收场，点开详情（全文要到了才有交给它的话）
        func run(_ task: ScheduleTask, on p: Peer) async -> ScheduleRunPage? {
            let before = Set(shelf()?.runs.map(\.id) ?? [])
            func over() -> ScheduleRun? { shelf()?.runs.first { !before.contains($0.id) && !$0.item.live }?.item }
            model.schedule(.run(task: task.id), on: p)
            guard await until(90, { over() != nil }), let r = over() else {
                fail("run")
                return nil
            }
            model.openScheduleRun(r, on: p)
            guard let page = model.scheduleRunFor, await until(30, { page.run.prompt != nil }) else {
                fail("log", model.scheduleRunFor?.error)
                return nil
            }
            say("schedule ran \(page.run.state.rawValue) \(page.run.files) \(page.run.said)")
            return page
        }
        model.tab = .sessions
        model.remoteMode = .schedule
        guard await until(90, { listed() != nil }), let all = shelf(), let t = listed() else { return fail("list") }
        let p = all.peer
        say("schedule list \(all.tasks.count) \(all.presets.count)")
        model.newScheduleTask(on: p)
        model.scheduleDraft?.choose(t)
        model.scheduleDraft?.name = "整理"
        guard let task = await save(words("-test-line")) else { return }
        say("schedule added \(task.name) \(task.pick?.name ?? "-")")
        guard let one = await run(task, on: p) else { return }
        try? await Task.sleep(for: .seconds(4))
        model.schedule(.merge(run: one.run.id), on: p, page: one)
        guard await until(60, { one.run.fate == .merged }) else { return fail("merge") }
        say("schedule merged")
        model.scheduleRunFor = nil
        model.editScheduleTask(task, on: p)
        guard let changed = await save(words("-test-then")) else { return }
        say("schedule edited")
        guard let two = await run(changed, on: p) else { return }
        model.schedule(.drop(run: two.run.id, granted: false), on: p, page: two)
        guard await until(60, { two.ask != nil }), let ask = two.ask else { return fail("ask") }
        say("schedule asks \(ask.title)")
        model.answerScheduleDrop(two, yes: true)
        guard await until(60, { two.run.fate == .dropped }) else { return fail("drop") }
        say("schedule dropped")
        model.scheduleRunFor = nil
        model.schedule(.remove(task: task.id), on: p)
        guard await until(60, { shelf()?.tasks.isEmpty == true }) else { return fail("remove") }
        say("schedule removed")
    }

    /// -test-swipe（见最上面）
    private static func swipe(_ t: TerminalSession) async -> Bool {
        let v = TerminalSurface.of(t).view
        // native：画在普通屏幕上的（不开鼠标上报、不进备用屏幕）
        func ready(_ native: Bool = false) -> Bool {
            v.testRows().first?.contains("scroll ready") == true && (v.scrollTarget == .native) == native
        }
        guard await until(30, { ready() }) else {
            say("swiped fail not-ready")
            return false
        }
        try? await Task.sleep(for: .milliseconds(300))
        guard v.scrollTarget == .wheel else {
            say("swiped fail not-wheel \(v.scrollTarget)")
            return false
        }
        // 测试那头退出、马上再开下一个（第 0 行写着，和这一个不一样）
        func next(_ why: String, native: Bool = false) async -> Bool {
            let first = v.testRows().first
            guard await until(30, { ready(native) && v.testRows().first != first }) else {
                say("swiped fail \(why) \(v.scrollTarget) [\(v.testRows().first ?? "")]")
                return false
            }
            return true
        }
        guard await swiped(v, rows: 12, seconds: 0.4, fling: 40, shots: true) else { return false }
        // 画面晚 80 毫秒传回来的：认出过会挪的那一块，一按下就盖上
        guard await next("not-lagged") else { return false }
        try? await Task.sleep(for: .milliseconds(300))
        guard await swiped(v, rows: 24, seconds: 0.8, fling: 30, shots: false) else { return false }
        // 再一个短的（中间那一下不一定看得到）
        guard await next("not-again") else { return false }
        // 方向键算打字（会话照最后打字的那一处排：列数照手机的，测试那头每开一个程序又照它的）：手机上先打一个空格（那个程序不理它），
        // 等会话照手机排好、照新的大小画好（最后有字的那一行是 last）再拖
        let surface = TerminalSurface.of(t)
        func sized(_ last: String, native: Bool = false) async -> Bool {
            t.send([0x20])
            guard await until(30, {
                v.testSize().cols == surface.size.cols && ready(native) && v.testRows().last(where: { !$0.isEmpty })?.contains(last) == true
            }) else {
                say("swiped fail not-sized \(v.testSize().cols)x\(v.testSize().rows) [\(v.testRows().last ?? "")]")
                return false
            }
            try? await Task.sleep(for: .milliseconds(300))
            return true
        }
        guard await sized("offset") else { return false }
        guard await swiped(v, rows: 12, seconds: 0.3, fling: 60, shots: false) else { return false }
        guard await swiped(v, rows: -20, seconds: 0.3, fling: -60, shots: false) else { return false }
        // 普通屏幕上自己滚的一块：像 Claude Code 的 /btw（一下方向键 3 行），像评审的窗口（一下几行写在键的修饰里，画面晚 80 毫秒）
        guard await next("not-btw", native: true), await sized("to scroll", native: true) else { return false }
        guard await swiped(v, rows: 12, seconds: 0.5, fling: 30, shots: false, name: "swipe-btw") else { return false }
        guard await next("not-pane", native: true), await sized("╰", native: true) else { return false }
        return await swiped(v, rows: 12, seconds: 0.5, fling: 30, shots: false, name: "swipe-pane")
    }

    /// 拖一下（SizedTerminalView.testSwipe），停稳了说出来
    private static func swiped(_ v: SizedTerminalView, rows: Double, seconds: Double, fling: Double, shots: Bool, name: String? = nil) async -> Bool {
        let got: String = await withCheckedContinuation { c in
            v.testSwipe(rows: rows, seconds: seconds, fling: fling, halfway: {
                if shots { shot("swipe-1") }
                if let name { shot(name) }
            }, done: { c.resume(returning: $0) })
        }
        if shots { shot("swipe-2") }
        say(got.hasPrefix("no") ? "swiped fail " + got : "swiped " + got)
        return !got.hasPrefix("no")
    }

    /// 等到 ok（每 0.1 秒看一次），最多等 seconds 秒
    private static func until(_ seconds: Double, _ ok: () -> Bool) async -> Bool {
        let end = Date().addingTimeInterval(seconds)
        while Date() < end {
            if ok() { return true }
            try? await Task.sleep(for: .milliseconds(100))
        }
        return ok()
    }

    /// 截整个窗口（照图层画：盖在终端上的那一层也在）放进 App 的临时目录
    private static func shot(_ name: String) {
        guard let w = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first else { return }
        let img = UIGraphicsImageRenderer(bounds: w.bounds).image { ctx in w.layer.render(in: ctx.cgContext) }
        try? img.pngData()?.write(to: FileManager.default.temporaryDirectory.appendingPathComponent(name + ".png"))
    }

    /// -test-watch（见最上面）：每 0.1 秒看一眼；App 挂起时这里也停着，回来以后最长的那一段间隔就是挂起了多久
    private static func watch(_ t: TerminalSession) async {
        var state = "\(t.state)"
        func report() {
            let now = "\(t.state)"
            guard now != state else { return }
            state = now
            say("state \(stateWord(t.state))")
        }
        var away = false
        var seen = UIApplication.shared.applicationState
        var tick = Date(), longest = 0.0
        while !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(100))
            let now = Date()
            longest = max(longest, now.timeIntervalSince(tick))
            tick = now
            report()
            let app = UIApplication.shared.applicationState
            if app != seen {
                seen = app
                say("app " + (app == .active ? "active" : app == .inactive ? "inactive" : "background"))
            }
            switch app {
            case .background where !away:
                away = true
                longest = 0
                // 等 AppModel.wentBackground 要到那一会儿（场景的 phase 变了以后 onChange 才到）
                try? await Task.sleep(for: .milliseconds(500))
                tick = Date()
                // 没要到时系统说的是最大的那个数（Int 装不下）：说 -1
                let left = UIApplication.shared.backgroundTimeRemaining
                say("phase background \(left < 1e6 ? Int(left.rounded()) : -1)")
            case .active where away:
                away = false
                say(String(format: "phase active %.0f", longest))
                let back = Date()
                while !Task.isCancelled, Date().timeIntervalSince(back) < 4 || (!t.isOpen && !t.isClosed && Date().timeIntervalSince(back) < 60) {
                    try? await Task.sleep(for: .milliseconds(100))
                    report()
                }
                guard t.isOpen else {
                    say("back fail \(stateWord(t.state))")
                    continue
                }
                say(String(format: "back open %.1f", Date().timeIntervalSince(back)))
                if let text = value("-test-again") {
                    t.send(Bytes((text + "\r").utf8))
                    say("typed again")
                }
                tick = Date()
            default:
                break
            }
        }
    }

    /// -test-leave（见最上面）：返回会话列表就断开（2026-11-29 维护者定的），服务器上这台手机的那一处接入跟着没了
    private static func leave(_ model: AppModel, _ t: TerminalSession) async {
        let sid = t.session.sid
        func viewers() -> String {
            model.listing(t.peer)?.sessions.first { $0.sid == sid }.map { String($0.viewers) } ?? "none"
        }
        // 先查一次（别处正在查的话等它查完）：接着时服务器数的接入
        let before = model.fetchedAt
        for _ in 0..<50 {
            await model.fetch()
            if model.fetchedAt != before { break }
            try? await Task.sleep(for: .milliseconds(200))
        }
        say("attached viewers " + viewers())
        guard popNavigation() else { return say("left fail no_nav") }
        for _ in 0..<100 where !model.terminals.isEmpty || model.terminal != nil {
            try? await Task.sleep(for: .milliseconds(100))
        }
        guard model.terminals.isEmpty, model.terminal == nil else { return say("left fail \(model.terminals.count)") }
        say("left ok")
        let left = Date()
        var first: (n: String, at: Double)?
        for _ in 0..<300 where first == nil {
            if let at = model.fetchedAt, at > left {
                first = (viewers(), at.timeIntervalSince(left))
            } else {
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        guard let first else { return say("left viewers fail") }
        guard first.n != "0" else { return say("left viewers 0") }
        // 还算着：接着查，看多久以后才没了（失败时一起说出来：是等得不够，还是别的）
        var gone: Double?
        for _ in 0..<40 where gone == nil {
            try? await Task.sleep(for: .milliseconds(250))
            await model.fetch()
            if viewers() == "0" { gone = Date().timeIntervalSince(left) }
        }
        say("left viewers \(first.n)（返回后 " + String(format: "%.2f", first.at) + " 秒查到；"
            + (gone.map { String(format: "%.2f", $0) + " 秒时没了" } ?? "10 秒内一直在") + "）")
    }

    /// 像点了左上角的返回：推着终端页的那个导航（SwiftUI 的 NavigationStack 底下是 UINavigationController）退一页
    private static func popNavigation() -> Bool {
        let roots = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).compactMap(\.rootViewController)
        guard let nav = roots.flatMap({ navigations($0) }).first(where: { $0.viewControllers.count > 1 }) else { return false }
        nav.popViewController(animated: true)
        return true
    }

    /// 一个视图控制器和它下面的（子的、弹出来的）里的导航
    private static func navigations(_ vc: UIViewController) -> [UINavigationController] {
        var out = (vc as? UINavigationController).map { [$0] } ?? []
        for c in vc.children { out += navigations(c) }
        if let p = vc.presentedViewController { out += navigations(p) }
        return out
    }

    /// 按键条、「快捷键」菜单：照会话里的程序现在要的写法发（宿主那头的终端把收到的回显出来，测试照它对）
    private static func keys(_ t: TerminalSession) async -> Bool {
        let s = TerminalSurface.of(t)
        guard ["Esc", "Shift Tab", "/", "上"].allSatisfy({ s.testTap($0) }), s.testShortcut("选模型"), s.testTap("换行") else {
            say("keys fail no_key")
            return false
        }
        say("keys legacy")
        t.send(Bytes("kitty\r".utf8))
        var on = false
        for _ in 0..<300 where !on {
            try? await Task.sleep(for: .milliseconds(100))
            on = s.testKitty
        }
        guard on else {
            say("keys fail no_kitty")
            return false
        }
        guard ["Esc", "Shift Tab", "换行"].allSatisfy({ s.testTap($0) }) else {
            say("keys fail no_key")
            return false
        }
        // 开了 kitty 键盘协议的换行不是 LF：再按一下回车把这一行交出去（不然留在那头的行缓冲里，后面敲的命令就对不上了）。回车在终端下面的
        // 那一条按键条上（「一直显示按键条」，默认开着）：接着键盘时没有（键盘上有），收起键盘以后才有
        t.showKeyboard()
        try? await Task.sleep(for: .milliseconds(300))
        guard s.keysPinned, t.typing, !s.testTap("回车") else {
            say("keys fail enter_shown")
            return false
        }
        t.hideKeyboard()
        var entered = false
        for _ in 0..<30 where !entered {
            try? await Task.sleep(for: .milliseconds(100))
            entered = !t.typing && s.testTap("回车")
        }
        guard entered else {
            say("keys fail no_enter")
            return false
        }
        say("keys kitty")
        return true
    }

    /// 写给小组件的那一份（AppModel.updateGlance）：自己每秒取一次（接上终端以后 App 不再隔一阵取），直到里面有账号
    private static func glance(_ model: AppModel) async {
        for _ in 0..<60 {
            await model.fetch()
            if let s = GlanceStore.read(), let a = s.accounts.first {
                let meters = a.meters.map { m in "\(m.label)=" + (m.percent.map { String(Int($0.rounded())) } ?? "-") }
                return say("glance \(s.accounts.count) \(a.tool):\(a.name):" + meters.joined(separator: ","))
            }
            try? await Task.sleep(for: .seconds(1))
        }
        say("glance none")
    }

    /// 等启动器列出这个模板，照「新建会话」那一页那样启动（AppModel.launch），起来了是新会话的终端
    private static func launch(_ model: AppModel, _ id: String) async -> TerminalSession? {
        var found: (Peer, LaunchTemplate)?
        for _ in 0..<60 where found == nil {
            await model.fetch()
            for p in model.peers {
                if let x = model.launcher(p)?.info.templates.first(where: { $0.id == id }) {
                    found = (p, x)
                    break
                }
            }
            if found == nil { try? await Task.sleep(for: .milliseconds(500)) }
        }
        guard let (peer, template) = found else {
            say("launch fail no_template")
            return nil
        }
        var account: LaunchAccount?
        if let list = model.launcher(peer)?.info.accounts(for: template) {
            if let n = value("-test-account") {
                account = list.first { $0.name == n }
            } else if list.count == 1 {
                account = list.first
            }
            guard account != nil else {
                say("launch fail no_pick")
                return nil
            }
        }
        var dir: String?
        if template.pick {
            await model.fetchProjects(peer)
            guard let all = model.projects[peer.pid]?.dirs else {
                say("launch fail no_projects \(model.projectsFailure[peer.pid] ?? "")")
                return nil
            }
            say("launch projects \(all.count)")
            dir = value("-test-dir").map { d in all.first { $0 == d } } ?? (all.count == 1 ? all[0] : nil)
            guard dir != nil else {
                say("launch fail no_project")
                return nil
            }
        }
        let size = TerminalGrid.forLaunch
        say("launch size \(size.cols) \(size.rows)")
        if let why = await model.launch(template, on: peer, as: account, dir: dir, line: value("-test-line")) {
            say("launch fail \(why.code) \(why.text)")
            return nil
        }
        guard let t = model.terminal else {
            say("launch fail no_terminal")
            return nil
        }
        say("launch ok \(t.session.sid)")
        return t
    }

    /// 等电脑列出这个以前的会话（用量里的、评审导图上的），照「续接」那样请它接着（AppModel.resume），起来了是新会话的终端
    private static func resume(_ model: AppModel, _ id: String) async -> TerminalSession? {
        var found: PastSession?
        for _ in 0..<60 where found == nil {
            await model.fetch()
            for p in model.peers {
                guard let h = model.status(p) else { continue }
                if let s = h.cost?.sessions.first(where: { $0.resume?.id == id }), let r = s.resume {
                    found = PastSession(peer: p, tool: s.tool, resume: r, topic: s.topic, dir: s.dir)
                } else if let s = h.reviews.first(where: { $0.resume?.id == id }), let r = s.resume {
                    found = PastSession(peer: p, tool: s.tool, resume: r, topic: s.topic, dir: s.dir)
                }
                if found != nil { break }
            }
            if found == nil { try? await Task.sleep(for: .milliseconds(500)) }
        }
        guard let past = found else {
            say("resume fail no_past")
            return nil
        }
        var account: AccountStatus?
        if let n = value("-test-account") {
            account = model.resumeAccounts(past).first { $0.name == n }
            guard account != nil else {
                say("resume fail no_pick")
                return nil
            }
        }
        if let why = await model.resume(past, as: account) {
            say("resume fail \(why.code) \(why.text)")
            return nil
        }
        guard let t = model.terminal else {
            say("resume fail no_terminal")
            return nil
        }
        say("resume ok \(t.session.sid)")
        return t
    }

    /// 测试把推送服务收到的那一份放进 App 的临时目录：像通知扩展那样拿通知密钥解开、做成要弹的字
    private static func openPushed() async {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("pushed.json")
        for _ in 0..<600 {
            if let d = try? Data(contentsOf: file), let info = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any] {
                guard let n = CcaRemoteKit.openPushed(info, keys: NoteKeychain.read(group: NoteKeychain.group)), let c = NoteCard(n) else {
                    return say("pushed fail")
                }
                return say("pushed \(c.title)|\(c.subtitle)|\(c.body)|\(n.sid)")
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
        say("pushed fail no_file")
    }

    private static func stateWord(_ s: Attachment.State) -> String {
        switch s {
        case .connecting: return "connecting"
        case .open: return "open"
        case .retrying: return "retrying"
        case .closed(let why): return "closed " + why
        }
    }

    /// 截图用（-down 900，CcaApp.openScreen）：最上面那一页往下滚这么多点，看长的一页的下半截
    static func scroll(down points: Double) async {
        try? await Task.sleep(for: .milliseconds(900))   // 弹出来的一页还在往上滑
        let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        var top = window?.rootViewController
        while let next = top?.presentedViewController { top = next }
        func longest(_ v: UIView) -> UIScrollView? {
            let mine = (v as? UIScrollView).map { [$0] } ?? []
            return (mine + v.subviews.compactMap(longest)).max { $0.contentSize.height < $1.contentSize.height }
        }
        guard let v = top?.view.flatMap(longest) else { return }
        // 一段一段滚：列表里还没排到的行先照估的高，滚到了才是真的
        var left = points
        while left > 0 {
            let most = v.contentSize.height + v.adjustedContentInset.bottom - v.bounds.height
            v.setContentOffset(CGPoint(x: 0, y: min(v.contentOffset.y + min(left, 300), max(most, -v.adjustedContentInset.top))), animated: false)
            left -= 300
            try? await Task.sleep(for: .milliseconds(60))
        }
    }

    private static func say(_ s: String) {
        print("cca-test: " + s)
        fflush(stdout)
    }
}
#endif
