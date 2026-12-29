import AppKit
import SwiftUI

/// 菜单栏图标：模板图（跟着菜单栏变色）；路由器待同步、有槽位选错节点、或者有账号用量 ≥ 90% 时右上角带个点。
struct MenuBarLabel: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        let attention = model.needsAttention
        Image(nsImage: MenuBarIcon.image(attention: attention))
            .accessibilityLabel(attention ? "cca（有需要注意的事）" : "cca")
            // 菜单栏图标启动时就有：在这里登记“打开主窗口”。--core 启动时主窗口和面板都还没建，Finder、cca gui 再打开 App
            // （applicationShouldHandleReopen → showMain）也能把主窗口开出来
            .onAppear { WindowOpener.shared.open = { openWindow(id: "main") } }
    }
}

enum MenuBarIcon {
    private static var cache: [Bool: NSImage] = [:]

    @MainActor
    static func image(attention: Bool) -> NSImage {
        if let img = cache[attention] { return img }
        let size = NSSize(width: 20, height: 16)
        let config = NSImage.SymbolConfiguration(pointSize: 13, weight: .medium)
        let symbol = NSImage(systemSymbolName: "point.3.connected.trianglepath.dotted", accessibilityDescription: "cca")?
            .withSymbolConfiguration(config)
        let img = NSImage(size: size, flipped: false) { rect in
            if let symbol {
                let s = symbol.size
                let origin = NSPoint(x: (rect.width - s.width) / 2 - (attention ? 1 : 0), y: (rect.height - s.height) / 2)
                symbol.draw(in: NSRect(origin: origin, size: s))
            }
            if attention {
                let dot = NSRect(x: rect.width - 7, y: rect.height - 7, width: 6, height: 6)
                NSGraphicsContext.current?.compositingOperation = .clear
                NSBezierPath(ovalIn: dot.insetBy(dx: -1.5, dy: -1.5)).fill()
                NSGraphicsContext.current?.compositingOperation = .sourceOver
                NSColor.black.setFill()
                NSBezierPath(ovalIn: dot).fill()
            }
            return true
        }
        img.isTemplate = true
        cache[attention] = img
        return img
    }
}

/// 菜单栏面板（约 340 pt 宽）：品牌标记和现在走哪边（待同步时右边是“同步”）、工具切换、
/// 每个账号一行（头像、名字、第二行、几行小用量、【打开】），底部是刷新用量、打开主窗口、退出。
struct MenuBarContent: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                BrandMark(size: 28)
                VStack(alignment: .leading, spacing: 1) {
                    Text("cca").font(.headline)
                    HStack(spacing: 5) {
                        if let issue = model.routeIssue {
                            Circle().fill(issue.1).frame(width: 6, height: 6)
                            Text(model.routeSummary + "，" + issue.0)
                        } else {
                            Text(model.routeSummary)
                        }
                    }
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                }
                Spacer(minLength: 6)
                if model.state?.routing?.sync == .pending, model.routerConfigured {
                    Button {
                        model.syncRouter()
                    } label: {
                        Label(model.syncActivity == nil ? "同步路由器" : "同步中…", systemImage: "wifi.router")
                    }
                        // 面板本身是系统画的玻璃，里面的按钮不再用玻璃（玻璃上不叠玻璃）：系统的 bordered 按钮。
                        // 待同步时它是这一块唯一要做的事，和提示条里解决问题的那个一样用 .borderedProminent
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                        .disabled(model.syncActivity != nil)
                        .help("把这台 Mac 的账号表同步到路由器（可能要重载 OpenClash / ShellCrash，会先问你）")
                }
            }
            // 在 iOS 设备上登录：窗口关掉了、压在下面时从这里找回来
            if let login = model.phoneLogin {
                HStack(spacing: 8) {
                    ActivityMark(kind: .iosLogin(login.step ?? .waiting))
                    Text(Texts.phoneLoginLine(model.accountName(login.ref), login.flow.phase, stopping: login.flow.stopping))
                        .font(.callout).lineLimit(2)
                    Spacer(minLength: 6)
                    Button("显示窗口") { model.showPhoneLogin() }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                }
            }
            if model.listedTools.count > 1 {
                ToolPicker()
                    .pickerStyle(.segmented)
            }
            if model.teamFilterAvailable {
                HStack(spacing: 6) {
                    TeamFilterIcon()
                    TeamFilterMenu()
                    Spacer(minLength: 0)
                }
            }
            content
            if let t = model.toast {
                Text(t.text).font(.caption).foregroundStyle(.secondary).lineLimit(2)
            }
            Divider()
            HStack(spacing: 14) {
                Button {
                    model.refreshUsage(manual: true)
                } label: {
                    Label(model.usageRefreshing.isEmpty ? "刷新用量" : "刷新中…", systemImage: "arrow.clockwise")
                }
                .disabled(!model.usageRefreshing.isEmpty || model.phase != .ready)
                Spacer()
                Button {
                    WindowOpener.shared.showMain()   // 平时在后台：这时才有 Dock 图标
                } label: {
                    Label("打开主窗口", systemImage: "macwindow")
                }
                Button {
                    AppExit.quit()
                } label: {
                    Label("退出", systemImage: "power")
                }
                .help("退出 cca：用量和出口不再自动更新，内置代理也会停")
            }
            .buttonStyle(.borderless)
            .font(.callout)
        }
        .padding(14)
        .frame(width: 340)
        .plainTextOnDarkGlass()
        .background(WindowObserver(onWindow: { WindowOpener.shared.panel = $0 }) { visible in model.setPanelVisible(visible) })
        .motionScope(\.panelVisible)
        .onAppear {
            WindowOpener.shared.open = { openWindow(id: "main") }
            WindowOpener.shared.dismissPanel = { dismiss() }
        }
    }

    @ViewBuilder
    private var content: some View {
        switch model.phase {
        case .ready:
            let accounts = model.shownAccounts(model.tool)
            if accounts.isEmpty {
                Text(model.state == nil ? "正在读取…" : model.activeTeamFilter == .all ? "还没有账号" : "这个筛选下没有账号")
                    .foregroundStyle(.secondary).font(.callout)
            } else {
                VStack(spacing: 10) {
                    ForEach(accounts) { a in MenuRow(account: a) }
                }
            }
        case .starting:
            HStack(spacing: 6) {
                ProgressView().controlSize(.small)
                Text("正在连接 cca…").foregroundStyle(.secondary)
            }
        default:
            Text("cca 尚未就绪：请打开主窗口查看。").foregroundStyle(.secondary).font(.callout)
        }
    }
}

/// 面板里的一行：和侧栏同一套（头像、名字、第二行、几行小用量：5 小时、本周、Claude 的 Fable），右边是【打开】；有问题时名字后面一个橙色的点，
/// 本周额度快重置了还剩不少时是沙漏（建议先用）。两样都有时照 Diagnosis 的先后：挡得住提醒的问题（没登录、登错号……）
/// 本来就不会有沙漏，挡不住的（比如上次查用量超时，用的是缓存的数）让沙漏在前，和侧栏、总览一样。
struct MenuRow: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let a = account
        let u = model.usage(for: a)
        let act = model.activity(a.ref)
        let issue = problem(a, u)
        HStack(spacing: 10) {
            AccountAvatar(account: a, size: 28, dot: 9)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 4) {
                    Text(a.displayName).font(.callout.weight(.medium)).lineLimit(1)
                    if let issue, model.useFirst(for: a, now: Date().timeIntervalSince1970) == nil {
                        Image(systemName: "exclamationmark.circle.fill")
                            .font(.system(size: 10))
                            .foregroundStyle(.orange)
                            .help(issue)
                            .accessibilityLabel(issue)
                    } else {
                        UseFirstMark(account: a)
                    }
                }
                AccountSubtitle(account: a, expired: model.loginExpired(a))
            }
            Spacer(minLength: 6)
            if let u, u.source != .none {
                UsageStack(usage: u, width: 26)
            }
            if let act {
                ActivityMark(kind: act.kind).frame(width: 44)
            } else if !a.isAPI {
                // 第三方 API 账号没有桌面 App：不放按钮
                // 面板是玻璃：小的 bordered 按钮，不用玻璃按钮
                Button("打开") { model.openApp(a.ref) }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(!a.can.app)
                    .accessibilityLabel("打开 \(a.displayName) 的 \(model.appLabel(a.tool))")
                    .help(a.can.app ? "打开 \(model.appLabel(a.tool))" : (a.canWhy["app"].map {
                        Texts.canWhy($0, appLabel: model.appLabel(a.tool), tool: a.tool)
                    } ?? "不能打开"))
            }
        }
    }

    /// 出错点：没登录、登错号、查用量出错。
    private func problem(_ a: Account, _ u: UsageEntry?) -> String? {
        switch a.login {
        case .loggedOut: return "未登录"
        case .emailMismatch: return Texts.login(a.login, loginEmail: a.loginEmail)
        default: break
        }
        if let code = u?.errorCode { return nonEmpty(u?.error) ?? Texts.usageError(code) }
        return nil
    }
}
