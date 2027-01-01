import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// 要用户同意的事（PROTOCOL 4.2）：先把 App 切到前面，再弹原生对话框。对话框只用事件里的
/// title / question / detail / severity / default / choices / refuse：warn → 警告样式；default 决定哪个是默认按钮（回车）；
/// 有 choices 时不同意的在最前面（回车是它），同意的办法一种一个按钮。
final class AlertPrompter: Prompter, @unchecked Sendable {
    @MainActor
    static func alert(_ consent: ConsentEvent) -> NSAlert {
        let alert = NSAlert()
        alert.messageText = consent.title.isEmpty ? "需要你的同意" : consent.title
        var info = consent.question
        if !consent.detail.isEmpty { info += (info.isEmpty ? "" : "\n\n") + consent.detail }
        alert.informativeText = info
        alert.alertStyle = consent.severity == .warn ? .warning : .informational
        if !consent.choices.isEmpty {
            alert.addButton(withTitle: consent.refuse.isEmpty ? "否" : consent.refuse)
            for c in consent.choices { alert.addButton(withTitle: c.label).keyEquivalent = "" }
        }
        return alert
    }

    func choose(_ consent: ConsentEvent) async -> String? {
        await MainActor.run {
            NSApp.activate()
            let at = Self.alert(consent).runModal().rawValue - NSApplication.ModalResponse.alertSecondButtonReturn.rawValue
            return consent.choices.indices.contains(at) ? consent.choices[at].grant : nil
        }
    }

    func confirm(_ consent: ConsentEvent) async -> Bool {
        await MainActor.run {
            NSApp.activate()
            let alert = Self.alert(consent)
            if consent.defaultYes {
                alert.addButton(withTitle: "是")
                let no = alert.addButton(withTitle: "否")
                no.keyEquivalent = "\u{1b}"
                return alert.runModal() == .alertFirstButtonReturn
            } else {
                alert.addButton(withTitle: "否")
                alert.addButton(withTitle: "是")
                return alert.runModal() == .alertSecondButtonReturn
            }
        }
    }
}

/// 主窗口上的弹层：终端交接、失败说明。
struct SheetView: View {
    let sheet: Sheet

    var body: some View {
        switch sheet {
        case .handoff(let h): HandoffSheet(handoff: h)
        case .failure(let f): FailureSheet(info: f)
        case .flow(let f): FlowSheet(flow: f)
        case .remoteTemplate(let d): RemoteTemplateSheet(draft: d)
        case .remoteLaunch(let d): RemoteLaunchSheet(draft: d)
        case .swarm(let d): SwarmSheet(draft: d)
        case .swarmBoard(let b): SwarmBoardSheet(board: b)
        case .swarmRoute(let d): SwarmRouteSheet(draft: d)
        case .remoteShare(let d): RemoteShareSheet(draft: d)
        case .scheduleTask(let d): ScheduleTaskSheet(draft: d)
        case .scheduleRun(let m): ScheduleRunSheet(shown: m)
        }
    }
}

/// “需要在终端里完成”：【在终端里运行】【复制命令】【取消】（PROTOCOL 4.3 第 4 条）。
struct HandoffSheet: View {
    @Environment(AppModel.self) private var model
    let handoff: Handoff

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                Image(systemName: "terminal.fill")
                    .font(.system(size: 26))
                    .foregroundStyle(.tint)
                VStack(alignment: .leading, spacing: 2) {
                    Text(handoff.title).font(.title3.weight(.semibold))
                    Text("这一步要在「终端」里完成，完成后回到 cca 会自动刷新。").font(.callout).foregroundStyle(.secondary)
                }
            }
            if !handoff.message.isEmpty {
                Text(handoff.message).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            }
            Text(handoff.display)
                .font(.system(.body, design: .monospaced))
                .textSelection(.enabled)
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(.quaternary.opacity(0.6)))
            HStack {
                Spacer()
                SheetButtons {
                    Button("取消") { model.dismissSheet() }
                        .keyboardShortcut(.cancelAction)
                    Button("复制命令") { model.copy(handoff.display) }
                    Button(handoff.systemTerminal || model.terminalChoice.isAutomatic ? "在终端里运行" : "打开 \(model.terminalChoice.name) 并复制命令") {
                        model.runInTerminal(handoff)
                        model.dismissSheet()
                    }
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
                }
            }
        }
        .padding(22)
        .frame(width: 480)
    }
}

/// 失败：最后一条 fail 的 message，按 code 给补救按钮，stderr 的最后几行放在“详情”里（PROTOCOL 4.3 第 5 条）。
struct FailureSheet: View {
    @Environment(AppModel.self) private var model
    let info: FailureInfo

    var body: some View {
        FailureContent(title: info.title, failure: info.failure) { model.dismissSheet() }
            .padding(22)
            .frame(width: 500)
    }
}

/// 失败页的内容（失败弹层、流程的失败页共用）。terminal：还可以改在终端里做这件事。
struct FailureContent: View {
    @Environment(AppModel.self) private var model
    let title: String
    let failure: Failure
    var terminal: Handoff?
    var terminalTitle = "改在终端里完成"
    let done: () -> Void

    var body: some View {
        let f = failure
        let remedy = model.remedy(for: f)
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 26))
                    .foregroundStyle(.orange)
                Text(title).font(.title3.weight(.semibold))
            }
            Text(f.message)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            if !f.stderrTail.isEmpty {
                DisclosureGroup("详情") {
                    ScrollView {
                        Text(f.stderrTail)
                            .font(.system(.caption, design: .monospaced))
                            .textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(8)
                    }
                    .frame(maxHeight: 180)
                    .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(.quaternary.opacity(0.6)))
                }
            }
            // 左边一个、右边一组：一排玻璃从头到尾（中间隔得远，不会连在一起）
            SheetButtons {
                if let terminal {
                    Button(terminalTitle) {
                        done()
                        model.runInTerminal(terminal)
                    }
                }
                Spacer()
                if let title = remedy.title {
                    Button(title) {
                        done()
                        model.apply(remedy)
                    }
                }
                Button("好", action: done)
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
            }
        }
    }
}

enum Platform {
    /// 这台 Mac 上装了哪些认识的终端（系统自带的一定有）。
    @MainActor
    /// 后台干活之前看的系统状态。读键盘鼠标的空闲时间不需要任何权限。
    static func systemConditions() -> SystemConditions {
        let info = ProcessInfo.processInfo
        return SystemConditions(idleSeconds: CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!),
                                lowPower: info.isLowPowerModeEnabled,
                                thermalPressure: info.thermalState == .serious || info.thermalState == .critical)
    }

    static func installedTerminals() -> [TerminalApp] {
        TerminalApp.known.filter { $0 == .system || NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0.id) != nil }
    }

    /// 用选好的终端打开交接文件（都不需要“自动化”权限）；打不开时回调 false。
    @MainActor
    static func open(_ script: URL, in terminal: TerminalApp, done: @escaping @MainActor (Bool) -> Void) {
        guard let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: terminal.id) else {
            done(false)
            return
        }
        let finish: (Error?) -> Void = { error in
            DispatchQueue.main.async { MainActor.assumeIsolated { done(error == nil) } }
        }
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.activates = true
        switch terminal.launch {
        case .openFile:
            NSWorkspace.shared.open([script], withApplicationAt: app, configuration: cfg) { _, error in finish(error) }
        case .arguments(let arguments):
            // 相当于 open -na 终端 --args …：它已经开着时，普通的打开不会把参数带过去
            cfg.createsNewApplicationInstance = true
            cfg.arguments = arguments.map { $0 == TerminalApp.scriptToken ? script.path : $0 }
            NSWorkspace.shared.openApplication(at: app, configuration: cfg) { _, error in finish(error) }
        case .paste:   // 半自动的不写交接文件，走下面的 open(_:done:)
            done(false)
        }
    }

    /// 打开这个终端，不运行什么（半自动：命令在剪贴板里）；打不开时回调 false。
    @MainActor
    static func open(_ terminal: TerminalApp, done: @escaping @MainActor (Bool) -> Void) {
        guard let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: terminal.id) else {
            done(false)
            return
        }
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.activates = true
        NSWorkspace.shared.openApplication(at: app, configuration: cfg) { _, error in
            DispatchQueue.main.async { MainActor.assumeIsolated { done(error == nil) } }
        }
    }

    /// 选一个文件夹；取消时是 nil。prompt、message：按钮上的字、面板上面的说明（默认是账号的终端会话用的）
    @MainActor
    static func chooseDirectory(startingAt path: String?, prompt: String = "在这里打开",
                                message: String = "选择在哪个文件夹里打开（下次默认还是这里）") async -> String? {
        NSApp.activate()
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.canCreateDirectories = true
        panel.prompt = prompt
        panel.message = message
        if let path { panel.directoryURL = URL(fileURLWithPath: path, isDirectory: true) }
        return await panel.begin() == .OK ? panel.url?.path : nil
    }

    /// 选导出到哪个文件（Team 的配置）；取消时是 nil。已经有这个文件时面板自己问要不要换掉
    @MainActor
    static func chooseSaveFile(suggestedName: String) async -> String? {
        NSApp.activate()
        let panel = NSSavePanel()
        panel.nameFieldStringValue = suggestedName
        panel.allowedContentTypes = [.json]
        panel.canCreateDirectories = true
        panel.prompt = "导出"
        panel.message = "文件里有节点的密钥（密码、uuid）：别放进会同步、会分享出去的文件夹"
        return await panel.begin() == .OK ? panel.url?.path : nil
    }

    /// 选一个要导入的文件（Team 的配置）；取消时是 nil
    @MainActor
    static func chooseOpenFile() async -> String? {
        NSApp.activate()
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.prompt = "导入"
        panel.message = "选一份 Team 的配置（导出的、改过的）：换之前先列出会改什么，问过你再换"
        return await panel.begin() == .OK ? panel.url?.path : nil
    }

    /// 选把账号浏览器的资料导出到哪个文件；取消时是 nil。已经有这个文件时面板自己问要不要换掉
    @MainActor
    static func chooseBrowserSaveFile(suggestedName: String) async -> String? {
        NSApp.activate()
        let panel = NSSavePanel()
        panel.nameFieldStringValue = suggestedName
        panel.canCreateDirectories = true
        panel.prompt = "导出"
        panel.message = "文件里有这个账号的登录状态（用口令加密）：和密码一样保管，口令别和文件放在一起"
        return await panel.begin() == .OK ? panel.url?.path : nil
    }

    /// 选一份要导入的账号浏览器资料（另一台 Mac 导出的）；取消时是 nil
    @MainActor
    static func chooseBrowserOpenFile() async -> String? {
        NSApp.activate()
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.prompt = "导入"
        panel.message = "选另一台 Mac 导出的这个账号的浏览器资料：输入口令以后先说是哪台设备什么时候导出的，问过你再换"
        return await panel.begin() == .OK ? panel.url?.path : nil
    }

    @MainActor
    static func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    /// 复制密文（API key）：标成机密，60 秒后剪贴板还是它就清掉；退出 App 前也清（applicationWillTerminate 调 flush）。
    @MainActor static let secrets = SecretClipboard(board: GeneralPasteboard())
}

/// 系统的剪贴板。密文除了普通的文字，再带上 org.nspasteboard.ConcealedType（nspasteboard.org 的约定：剪贴板管理器看到它就不记）。
@MainActor
final class GeneralPasteboard: SecretPasteboard {
    private let board = NSPasteboard.general
    private static let concealed = NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType")

    var changeCount: Int { board.changeCount }

    func writeSecret(_ s: String) -> Int {
        board.clearContents()
        board.setString(s, forType: .string)
        board.setString("", forType: Self.concealed)
        return board.changeCount
    }

    func clear() {
        board.clearContents()
    }
}
