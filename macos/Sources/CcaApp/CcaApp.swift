import AppKit
import SwiftUI

/// 入口：`--self-check` 在 NSApplication 启动之前处理（build.sh 用它确认编出来的程序能用）。
@main
enum Main {
    static func main() {
        let arguments = Array(CommandLine.arguments.dropFirst())
        if arguments.contains(ClientUpdateSignature.option) {
            exit(ClientUpdateSignature.run(arguments: arguments))
        }
        if CommandLine.arguments.contains("--self-check") {
            SelfCheck.run()
        }
        if CopyWatch.handOver() { exit(0) }   // 同一时间只开一份
        CcaApp.main()
    }
}

enum SelfCheck {
    static func run() -> Never {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "unknown"
        do {
            try SampleDocs.verify()
            print("ok \(version)")
            exit(0)
        } catch {
            FileHandle.standardError.write(Data("self-check failed: \(error)\n".utf8))
            exit(1)
        }
    }
}

struct CcaApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    /// cca 在后台打开的（`open -g … --args --core`，内置代理要内核，PROTOCOL 7）：什么情况下都不自己弹主窗口。
    static let launchedForCore = CommandLine.arguments.contains("--core")
    /// 启动时就开主窗口：`cca gui`、“更新并重新打开”（`--window`）和演示模式。平时启动只留菜单栏图标，
    /// 点“打开主窗口”才有窗口和 Dock 图标（WindowOpener）。
    static let opensWindowAtLaunch = CommandLine.arguments.contains("--window")
        || !(ProcessInfo.processInfo.environment["CCA_GUI_FIXTURES"] ?? "").isEmpty

    var body: some Scene {
        Window("cca", id: "main") {
            MainWindow()
                .environment(delegate.model)
                .environment(delegate.guide)
                .environment(delegate.appearance)
        }
        .defaultSize(width: 1080, height: 720)
        .defaultLaunchBehavior(Self.opensWindowAtLaunch ? .automatic : .suppressed)
        // 启动时不恢复上次开着的主窗口（恢复出来的窗口不经过 showMain，没有 Dock 图标和菜单栏）
        .restorationBehavior(.disabled)
        .commands {
            // ⌘Q 和 Dock 里的“退出”一样只是回到后台（内置代理、用量更新不停）；真要退出在这里和菜单栏面板
            CommandGroup(replacing: .appTermination) {
                Button("关闭窗口，留在后台") { WindowOpener.shared.toBackground() }
                    .keyboardShortcut("q", modifiers: .command)
                Button("退出 cca") { AppExit.quit() }
                    .keyboardShortcut("q", modifiers: [.command, .option])
            }
            CommandGroup(after: .appInfo) {
                Button("检查 cca 更新…") {
                    WindowOpener.shared.showMain()
                    delegate.model.checkForUpdates(manual: true)
                }
                .disabled(delegate.model.phase != .ready)
                Button("客户端更新…") {
                    WindowOpener.shared.showMain()
                    delegate.model.selection = .clientUpdates
                }
                .disabled(delegate.model.phase != .ready)
            }
            CommandGroup(replacing: .newItem) {}
            CommandGroup(after: .toolbar) {
                Button("刷新") { delegate.model.refreshAll() }
                    .keyboardShortcut("r", modifiers: .command)
                Picker("外观", selection: delegate.appearance.binding) {
                    ForEach(AppearanceMode.allCases) { m in
                        Text(m.title).tag(m)
                    }
                }
                // 「远程会话」页里开着几个终端时在它们之间换（连同会话列表那一格，到头了转回来）；在别的页时先换到那一页
                Divider()
                Button("下一个远程会话") { delegate.model.cycleRemote(by: 1) }
                    .keyboardShortcut("]", modifiers: [.command, .shift])
                    .disabled(delegate.model.remoteTerminals.isEmpty)
                Button("上一个远程会话") { delegate.model.cycleRemote(by: -1) }
                    .keyboardShortcut("[", modifiers: [.command, .shift])
                    .disabled(delegate.model.remoteTerminals.isEmpty)
                // 只留正显示的这个终端，主窗口进入系统的全屏（AppModel.remoteFullScreen）；全屏时换成「退出全屏显示」。
                // SwiftTerm 的视图不接带 ⌘ 的键，焦点在终端里时也到得了这里
                Button(delegate.model.remoteFullScreenShown ? "退出全屏显示" : "全屏显示远程会话") { delegate.model.toggleRemoteFullScreen() }
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(!delegate.model.canRemoteFullScreen)
                // 远程会话的终端里触控板上下滑的统计（DragPace，默认关）：开着时终端上面那一行写着上一次的几个数，还能固定帧率
                Divider()
                Toggle("显示拖动统计", isOn: Binding(get: { DragPace.shared.showStats }, set: { DragPace.shared.showStats = $0 }))
                if DragPace.shared.showStats {
                    Picker("拖动帧率", selection: Binding(get: { DragPace.shared.choice }, set: { DragPace.shared.choice = $0 })) {
                        ForEach(FramePacer.Choice.allCases, id: \.self) { c in
                            Text(c.title).tag(c)
                        }
                    }
                }
            }
            CommandGroup(replacing: .help) {
                Button("新手教程") {
                    WindowOpener.shared.showMain()
                    delegate.guide.openTutorial()
                }
                .keyboardShortcut("/", modifiers: [.command, .shift])
                Button("更新说明") {
                    WindowOpener.shared.showMain()
                    delegate.guide.openWhatsNew()
                }
                Button("重新显示提示卡片") { delegate.guide.resetTips() }
            }
        }

        Settings {
            SettingsView()
                .environment(delegate.model)
                .environment(delegate.guide)
                .environment(delegate.appearance)
        }

        MenuBarExtra {
            MenuBarContent()
                .environment(delegate.model)
        } label: {
            MenuBarLabel(model: delegate.model)
        }
        .menuBarExtraStyle(.window)
    }
}

/// App 的生命周期：平时在后台运行（只有菜单栏图标），开着主窗口时才有 Dock 图标，关掉主窗口、Dock 里的“退出”、⌘Q 都只是回到后台
/// （AppExit、WindowOpener）；Claude App / ChatGPT App 启动、退出时重新读 state，Gemini App 退出时只看有没有客户端更新在等它；
/// App 被激活时重新跑 hello 和 state；
/// 真的退出时取消 usage / check / live / 检查更新 / 更新的子进程（app、web、router sync、重置额度跑完为止）。
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let model: AppModel
    /// 新手教程、提示卡片、显示技术细节（记在 App 的设置里；演示模式只记在内存里）
    let guide: Guide
    /// 外观：跟随系统 / 浅色 / 深色
    let appearance: AppearanceSetting
    private var observers: [(NotificationCenter, NSObjectProtocol)] = []
    /// 看着别处有没有另一份 cca App（开发、演示用的不看）
    private var copies: CopyWatch?
    /// 账号会开的桌面 App（Claude App、ChatGPT App、Gemini 账号的 Antigravity App）：启动、退出时重新读 state（也可能有客户端更新在等它退出）
    nonisolated private static let desktopApps: Set<String> = ["com.anthropic.claudefordesktop", "com.openai.codex", "com.google.antigravity"]
    /// 只有客户端更新关心的桌面 App：Gemini，退出了 cca 才装得上（它菜单栏里的启动器开着不碍事）
    nonisolated private static let updateOnlyApps: Set<String> = ["com.google.GeminiMacOS"]

    override init() {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        // 演示模式（CCA_GUI_FIXTURES）：选择只记在内存里，不写进真正的 App 设置
        let demo = !(ProcessInfo.processInfo.environment["CCA_GUI_FIXTURES"] ?? "").isEmpty
        model = AppModel(appVersion: version, defaults: demo ? MemoryPrefs() : UserDefaults.standard,
                         hooks: AppHooks(prompter: AlertPrompter()))
        guide = Guide(prefs: demo ? MemoryPrefs() : UserDefaults.standard, appVersion: version)
        appearance = AppearanceSetting(prefs: demo ? MemoryPrefs() : UserDefaults.standard)
        super.init()
        RemoteNotifier.model = model
        RemoteNotifier.installDelegate()
        UsageNotifier.shared.model = model
        SafeguardNotifier.shared.model = model
        PhoneLoginWindow.shared.model = model
        model.hooks.accountsChanged = {
            UsageNotifier.shared.check()
            SafeguardNotifier.shared.check()
        }
        model.hooks.openInTerminal = { Platform.open($0, in: $1, done: $2) }
        model.hooks.openTerminalApp = { Platform.open($0, done: $1) }
        model.hooks.installedTerminals = { Platform.installedTerminals() }
        model.hooks.systemConditions = { Platform.systemConditions() }
        model.hooks.chooseDirectory = { await Platform.chooseDirectory(startingAt: $0) }
        model.hooks.chooseTemplateDirectory = {
            await Platform.chooseDirectory(startingAt: $0, prompt: "选这个文件夹", message: "手机用这个模板启动的会话会在这个文件夹中运行")
        }
        model.hooks.chooseScheduleDirectory = {
            await Platform.chooseDirectory(startingAt: $0, prompt: "选这个文件夹", message: "选择定时任务在哪个文件夹中运行，例如一个项目")
        }
        model.hooks.chooseRemoteDir = {
            await Platform.chooseDirectory(startingAt: $0, prompt: "授权这个文件夹",
                                           message: "选择一个授权目录，例如存放项目的文件夹：允许远程启动的设备可以在它和它里面的文件夹中启动会话")
        }
        model.hooks.chooseSaveFile = { await Platform.chooseSaveFile(suggestedName: $0) }
        model.hooks.chooseOpenFile = { await Platform.chooseOpenFile() }
        model.hooks.chooseBrowserSaveFile = { await Platform.chooseBrowserSaveFile(suggestedName: $0) }
        model.hooks.chooseBrowserOpenFile = { await Platform.chooseBrowserOpenFile() }
        model.hooks.openURL = { NSWorkspace.shared.open($0) }
        model.hooks.copy = { Platform.copy($0) }
        model.hooks.copySecret = { Platform.secrets.copy($0) }
        model.hooks.showMainWindow = { WindowOpener.shared.showMain() }
        model.hooks.phoneLogin = { PhoneLoginWindow.shared.handle($0) }
        model.hooks.terminate = { AppExit.quit() }
        // 提示条出现时让读屏软件播报
        model.hooks.announce = { text in
            NSAccessibility.post(element: NSApp as Any, notification: .announcementRequested,
                                 userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
        }
    }

    func applicationWillFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(CcaApp.opensWindowAtLaunch ? .regular : .accessory)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        appearance.apply()
        let ws = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.didLaunchApplicationNotification, NSWorkspace.didTerminateApplicationNotification] {
            let token = ws.addObserver(forName: name, object: nil, queue: .main) { [weak self] note in
                let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
                guard let id = app?.bundleIdentifier else { return }
                let accountApp = AppDelegate.desktopApps.contains(id)
                guard accountApp || AppDelegate.updateOnlyApps.contains(id) else { return }
                let terminated = note.name == NSWorkspace.didTerminateApplicationNotification
                MainActor.assumeIsolated { self?.model.desktopAppsChanged(terminated: terminated, accountApps: accountApp) }
            }
            observers.append((ws, token))
        }
        observers.append((ws, ws.addObserver(forName: NSWorkspace.willPowerOffNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { AppExit.systemEnding = true }
        }))
        let nc = NotificationCenter.default
        let token = nc.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.model.becameActive()
                self?.copies?.refresh()
            }
        }
        observers.append((nc, token))
        observers.append((nc, nc.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.model.resignedActive() }
        }))
        observers.append((nc, nc.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { note in
            guard let window = note.object as? NSWindow else { return }
            MainActor.assumeIsolated { WindowOpener.shared.windowWillClose(window) }
        }))
        if CopyWatch.applies { copies = CopyWatch(model: model) }
        Task { [self] in
            await model.start()
            // 刚为了让「App管理」的权限生效退出过（系统设置重新打开的）：回到「客户端更新」页接着装
            let reopen = !model.isFixtureMode && AppExit.takeReopen()
            // 第一次打开、cca 没准备好：只有菜单栏图标的话用户不知道该做什么（教程和引导都在主窗口里）
            if !CcaApp.launchedForCore, reopen || model.phase != .ready || !guide.tutorialDone { WindowOpener.shared.showMain() }
            if reopen, model.phase == .ready { model.selection = .clientUpdates }
        }
        #if DEBUG
        if let dir = Snapshot.directory {
            Task { await Snapshot.run(model: model, guide: guide, into: dir) }
        } else if let dir = ScrollCheck.directory {
            Task { await ScrollCheck.run(into: dir) }
        }
        #endif
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    /// 不是真的要退出（Dock 里的“退出”）：回到后台继续运行。等着「App管理」的权限时系统设置要 cca 退出：照办，重新打开以后回到「客户端更新」页。
    /// 有账号正在 iOS 设备上登录时先问（注销、关机的不问）
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let event = NSAppleEventManager.shared().currentAppleEvent
        let pending = model.waitingForAppManagement
        if AppExit.shouldExit(policy: sender.activationPolicy(), event: event, permissionPending: pending) {
            guard AppExit.systemEnding || AppExit.systemQuit(event) || PhoneLoginWindow.confirmQuit(model) else { return .terminateCancel }
            if pending && AppExit.quitFromElsewhere(event) { AppExit.markReopen() }
            return .terminateNow
        }
        WindowOpener.shared.toBackground()
        return .terminateCancel
    }

    /// 只开着在 iOS 设备上登录的窗口也算没有：再打开 App（Dock、访达、`cca gui`）是要用主窗口
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag || PhoneLoginWindow.shared.window != nil && WindowOpener.shared.main == nil { WindowOpener.shared.showMain() }
        return true
    }

    func applicationWillTerminate(_ notification: Notification) {
        Platform.secrets.flush()   // 复制的 API key 还在剪贴板上就清掉
        model.shutdown()
        for (center, token) in observers { center.removeObserver(token) }
    }
}
