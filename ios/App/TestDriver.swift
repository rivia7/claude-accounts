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
///   一个时挑它，挑不出来是 `launch fail no_pick`
/// - `-test-restore`（不带 -test-pair、-test-attach）：当成被系统关掉以后再打开，照场景里记着的接上（AppModel.restore；别的 -test- 开关在时
///   不接），等它把终端接上、显示出来 → `restored 会话编号` / `restore fail none`（60 秒没有），接着像 -test-attach 那样（`state open` …，后面几项照样）
/// - `-test-type <文字>`：接上以后敲进去（\r 结尾）
/// - `-test-keys`：（敲完以后）点软键盘上面那一排的 Esc、⇧Tab、/、↑，「快捷键」菜单里的「选模型」（Claude Code 的 Alt+P），再点「换行」→
///   `keys legacy`；然后敲 `kitty`（\r 结尾：假的客户端照它开 kitty 键盘协议），等终端开了，点 Esc、⇧Tab、换行再敲一个 \r → `keys kitty`
/// - `-test-note`：会话推来的通知不真的弹（不要权限），说出来 → `note 标题|副标题|正文`
/// - `-test-wheel`：（敲完以后）等会话开了鼠标上报，当成手指往下拖了三行 → `wheel`（会话那头收到三格往上的滚轮）
/// - `-test-sizes`：终端照多大排了 → `shown 列 行`；报给会话的这台手机的窗口大小 → `natural 列 行`
/// - `-test-push-only`：「已关闭的会话也推送」关掉（只推 App 里开着的会话）
/// - `-test-push-token <十六进制>`：不向 Apple 要推送令牌，用这个；当作允许发通知、不弹那一问。配好以后在服务器上登记 →
///   `push 服务器 ok|原因`（只推开着的会话时 ok 后面是 only：服务器认了，all：旧的服务器不认；要额度的通知时最后是 usage：服务器认了，
///   no-usage：旧的服务器推不了），通知扩展读得到的通知密钥 → `keys 几把 配对编号…`；最后等 App 的临时目录里出现 pushed.json（测试放进来的
///   推送服务收到的那一份），像通知扩展那样解开 → `pushed 标题|副标题|正文|会话编号`（解不开是 `pushed fail`）
/// - `-test-glance`：配好以后（或者本来就配过）每秒取一次，等写给小组件的那一份里有账号，像小组件那样读（GlanceStore：只在共用的
///   分组里找）→ `glance 几个账号 工具:名字:标签=百分比,…`（头一个账号；60 秒还没有是 `glance none`）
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
        let t: TerminalSession
        if let id = value("-test-launch") {
            guard let launched = await launch(model, id) else { return }
            t = launched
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
                for p in model.peers {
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
        if value("-test-push-token") != nil {
            await openPushed()
        }
        if args.contains("-test-watch") {
            await watch(t)
        }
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

    /// 软键盘上面那一排、「快捷键」菜单：照会话里的程序现在要的写法发（宿主那头的终端把收到的回显出来，测试照它对）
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
        // 开了 kitty 键盘协议的换行不是 LF：再敲一个回车把这一行交出去（不然留在那头的行缓冲里，后面敲的命令就对不上了）
        t.send(Bytes("\r".utf8))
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
        let size = TerminalGrid.forLaunch
        say("launch size \(size.cols) \(size.rows)")
        if let why = await model.launch(template, on: peer, as: account, line: value("-test-line")) {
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

    private static func say(_ s: String) {
        print("cca-test: " + s)
        fflush(stdout)
    }
}
#endif
