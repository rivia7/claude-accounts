import AppKit
import SwiftUI

/// 主窗口：按连接状态显示引导卡片，或者侧栏 + 详情。终端交接和失败说明是这个窗口上的弹层。
struct MainWindow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        @Bindable var model = model
        Group {
            switch model.phase {
            case .ready:
                SplitView()
            case .starting:
                VStack(spacing: 12) {
                    ProgressView()
                    Text("正在连接 cca…").foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            default:
                OnboardingView()
            }
        }
        .frame(minWidth: 860, minHeight: 560)
        // 浮着的提示：连上 cca 以后在详情那一栏底下（DetailColumn），还在引导页时在整个窗口底下
        .overlay {
            if model.phase != .ready { ToastHost() }
        }
        .sheet(item: $model.sheet) { s in
            SheetView(sheet: s).environment(model)
        }
        .background(WindowObserver(onClose: { model.mainWindowClosed() }) { visible in model.setMainVisible(visible) })
        .motionScope(\.mainVisible)
        .onAppear {
            WindowOpener.shared.open = { openWindow(id: "main") }
            // 主窗口出来了就是普通 App：在后台时是 .accessory（没有 Dock 图标和菜单栏），不管是从哪里打开的都换回来
            if NSApp.activationPolicy() != .regular { NSApp.setActivationPolicy(.regular) }
        }
    }
}

struct SplitView: View {
    @Environment(AppModel.self) private var model
    @Environment(Guide.self) private var guide
    /// 侧栏开着还是收着（用户自己点的）。全屏显示远程会话时只显示右边那一栏，退出全屏照这个放回来
    private let columns = State(initialValue: NavigationSplitViewVisibility.automatic)

    var body: some View {
        // 全屏显示远程会话（AppModel.remoteFullScreenShown）：侧栏收起、工具栏上收起侧栏的按钮拿掉，主窗口进入系统的全屏，工具栏要把
        // 鼠标移到屏幕顶上才出来（FullScreenWindow）
        let full = model.remoteFullScreenShown
        NavigationSplitView(columnVisibility: Binding(get: { full ? .detailOnly : columns.wrappedValue },
                                                      set: { if !full { columns.wrappedValue = $0 } })) {
            Sidebar()
                .navigationSplitViewColumnWidth(min: 250, ideal: 290, max: 380)
                .toolbar(removing: full ? .sidebarToggle : nil)
        } detail: {
            DetailColumn()
        }
        .toolbar { MainToolbar() }
        .windowToolbarFullScreenVisibility(full ? .onHover : .automatic)
        .background(FullScreenWindow(on: full) { model.setRemoteFullScreen(false) })
        // 第一次连上 cca 时打开卡片教程（按 Esc 关掉也算看过，以后从“帮助”菜单、工具栏的问号再看）；
        // 升级后第一次打开时给这几个版本更新了什么（“帮助”菜单的「更新说明」能再看）
        .sheet(item: Binding(get: { guide.sheet }, set: { if $0 == nil { guide.dismissSheet() } })) { s in
            switch s {
            case .tutorial: TutorialSheet().environment(guide)
            case .whatsNew: WhatsNewSheet().environment(guide)
            }
        }
        // 等 cca 连上、读到 state 再决定弹不弹教程：还没配置过时（首页正给配置向导的欢迎）先不弹，让欢迎卡片带头；配好之后再弹
        .task {
            var tries = 0
            while model.state == nil, model.phase == .ready, tries < 40 {
                tries += 1
                try? await Task.sleep(for: .milliseconds(50))
            }
            guide.startIfNeeded(skip: model.needsOnboarding)
        }
    }
}

struct DetailColumn: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Group {
            switch model.selection {
            case .office?:
                OfficePage()
            case .usageStats?:
                UsageStatsPage()
            case .costStats?:
                CostStatsPage()
            case .costSessions?:
                CostSessionsPage()
            case .account(let ref)?:
                AccountDetail(ref: ref)
            case .routing?:
                RoutingPage()
            case .remoteSessions?:
                RemoteSessionsPage()
            case .sharing?:
                SharingPage()
            case .browsers?:
                BrowsersPage()
            case .risk?:
                RiskPage()
            case .cemetery?:
                CemeteryPage()
            case .clientUpdates?:
                ClientUpdatesPage()
            case nil:
                if model.accounts(model.tool).isEmpty {
                    ContentUnavailableView("还没有 \(Texts.product(model.tool)) 账号", systemImage: "person.crop.circle.badge.plus",
                                           description: Text("点左边账号列表上的「＋」添加。"))
                } else {
                    ContentUnavailableView("选一个账号", systemImage: "person.2", description: Text("左边列出了这台 Mac 上的账号。"))
                }
            }
        }
        // 页顶的提示条：放在系统的边栏位置（safeAreaBar），下面的内容滚上来时系统给它画滚动边缘的效果，不从提示条底下透出来。
        // 全屏显示远程会话时只有终端：提示条退出全屏再看
        .safeAreaBar(edge: .top, spacing: 0) {
            if !model.remoteFullScreenShown, TopBanners.any(model) { TopBanners() }
        }
        // 浮着的提示在底下；显示着还接着的远程终端时浮在终端上（那一份在 RemoteTerminalPane，这一份让开）
        .overlay { if !ToastHost.overTerminal(model) { ToastHost() } }
    }
}

/// 全屏显示远程会话时主窗口进出系统的全屏（AppModel.remoteFullScreenShown）。要全屏时窗口还不是全屏才进，记着是这里进的；
/// 不要了只退出这里进的那一次（用户先点了绿色按钮自己进的全屏，收起来的东西放回来就行，窗口还是全屏）。用户自己退出了系统的全屏
/// （绿色按钮、⌃⌘F、显示菜单）：全屏显示也跟着退出（`exited`）。窗口正在进出全屏的动画里时不动，动画完了再照现在要的对一遍
struct FullScreenWindow: NSViewRepresentable {
    /// 截图模式（Snapshot）不进系统的全屏：窗口在别的窗口后面截，进了全屏就到另一个桌面去了
    static var native = true
    let on: Bool
    let exited: () -> Void

    func makeNSView(context: Context) -> FullScreenView {
        let v = FullScreenView()
        v.exited = exited
        return v
    }

    func updateNSView(_ v: FullScreenView, context: Context) {
        v.exited = exited
        v.want(on && FullScreenWindow.native)
    }

    static func dismantleNSView(_ v: FullScreenView, coordinator: ()) {
        v.stop()
    }
}

final class FullScreenView: NSView {
    var exited: (() -> Void)?
    /// 现在要不要全屏
    private var wanted = false
    /// 系统的全屏是这里进的（退出全屏显示时要退出来）
    private var ours = false
    /// 这一回要全屏时已经让窗口进过一次（进不去就不再试，只在窗口里收起别的）
    private var tried = false
    /// 这里正让窗口退出系统的全屏（退出来的不是用户自己点的）
    private var leaving = false
    /// 正在进出全屏的动画里；进出失败时系统不发通知，过一会儿自己不等了（movement）
    private var moving = false
    private var movement = 0
    private var tokens: [NSObjectProtocol] = []

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stop()
        guard let w = window else { return }
        let nc = NotificationCenter.default
        let events: [(Notification.Name, (FullScreenView) -> Void)] = [
            (NSWindow.willEnterFullScreenNotification, { $0.began() }),
            (NSWindow.willExitFullScreenNotification, { $0.began() }),
            (NSWindow.didEnterFullScreenNotification, { $0.moving = false; $0.settle() }),
            (NSWindow.didExitFullScreenNotification, { $0.left() }),
        ]
        for (name, act) in events {
            tokens.append(nc.addObserver(forName: name, object: w, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { if let self { act(self) } }
            })
        }
        settle()
    }

    func want(_ on: Bool) {
        guard on != wanted else { return }
        wanted = on
        settle()
    }

    func stop() {
        for t in tokens { NotificationCenter.default.removeObserver(t) }
        tokens.removeAll()
    }

    private var isFull: Bool { window?.styleMask.contains(.fullScreen) == true }

    private func settle() {
        guard let w = window, !moving else { return }
        if wanted {
            guard !isFull, !tried else { return }
            tried = true
            ours = true
            w.toggleFullScreen(nil)
        } else {
            tried = false
            if ours, isFull {
                leaving = true
                w.toggleFullScreen(nil)
            }
            ours = false
        }
    }

    private func began() {
        moving = true
        movement += 1
        let n = movement
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in
            guard let self, self.moving, self.movement == n else { return }
            self.moving = false
            self.settle()
        }
    }

    /// 退出了系统的全屏：不是这里让退的、这里还要全屏，就是用户自己退出来的（绿色按钮、⌃⌘F），全屏显示也不要了
    private func left() {
        moving = false
        ours = false
        let byUser = !leaving
        leaving = false
        if wanted, byUser {
            exited?()
        } else {
            settle()
        }
    }

    deinit {
        for t in tokens { NotificationCenter.default.removeObserver(t) }
    }
}

/// 详情上方的提示条：有新版本（检查更新找到的）、版本不同、别处还有一份 cca App、账号表校验不过、共享设置有问题、文件读不了、
/// 后台刷新用量要同意或失败了、读 state 出错。
/// 提示条是内容层（实的，见 Glass.swift 的 Banner），里面的按钮用 .bordered / .borderedProminent。
struct TopBanners: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        BannerStack {
            if let u = model.availableUpdate {
                UpdateBanner(update: u)
            } else if model.versionMismatch, let v = model.hello?.ccaVersion {
                Banner(systemImage: "arrow.down.app", tint: .accentColor,
                            title: model.hello?.gui?.stagedVersion == v ? "新版本的 cca App 已经下载好" : "cca 已经更新到 \(v)",
                            message: model.updating ? "正在下载和 cca 同版本的 App…" : "这个 App 是 \(model.appVersion)。更新后会自动重新打开。") {
                    if model.updating { ProgressView().controlSize(.small) }
                    Button("更新并重新打开") { model.updateAndRelaunch() }
                        .buttonStyle(.borderedProminent)
                        .disabled(model.updating)
                }
            }
            ForEach(model.otherCopies) { c in
                Banner(systemImage: "macwindow.on.rectangle", tint: .orange, title: Texts.otherCopyTitle(c),
                       message: Texts.otherCopyMessage(c, coreThere: model.coreStatus == .elsewhere)) {
                    if model.copyBusy { ProgressView().controlSize(.small) }
                    if c.running {
                        Button("退出那一份") { model.quitOtherCopy(c) }
                            .buttonStyle(.borderedProminent)
                            .disabled(model.copyBusy)
                    } else {
                        Button("保留") { model.keepOtherCopy(c) }
                            .buttonStyle(.bordered)
                            .disabled(model.copyBusy)
                        Button("移到废纸篓") { model.trashOtherCopy(c) }
                            .buttonStyle(.borderedProminent)
                            .disabled(model.copyBusy)
                    }
                }
            }
            if let t = model.privateTokenTrouble {
                Banner(systemImage: "key", tint: .orange, title: "私有版收不到更新", message: Texts.privateTokenTrouble(t)) {
                    Button("重新输入令牌…") { model.reenterUpdateToken() }
                        .buttonStyle(.borderedProminent)
                        .disabled(model.updating)
                }
            }
            ForEach(model.invalidTables, id: \.tool) { item in
                Banner(systemImage: "tablecells.badge.ellipsis", tint: .red,
                            title: "\(Texts.product(item.tool)) 的账号表校验未通过：启动账号会失败",
                            message: item.issues.map(\.message).filter { !$0.isEmpty }.joined(separator: "\n")) {
                    Button(model.formsSupported ? "编辑账号表…" : "在终端里编辑…") { model.run(.edit(prefix: model.prefix(item.tool))) }
                        .buttonStyle(.bordered)
                }
            }
            if !model.droppedAccounts.isEmpty {
                DroppedBanner(accounts: model.droppedAccounts)
            }
            ForEach(model.visibleTools, id: \.self) { t in
                if let problems = model.toolState(t)?.settingsProblems, !problems.isEmpty {
                    Banner(systemImage: "gearshape.2", tint: .orange,
                                title: "\(Texts.cliProduct(t)) 的共享设置中有会覆盖账号代理、接口或凭证的项",
                                message: problems.joined(separator: "、") + "。启动账号前 cca 会检查，可能需要先在终端中处理。")
                }
            }
            ForEach(Array((model.state?.errors ?? []).enumerated()), id: \.offset) { _, e in
                Banner(systemImage: "exclamationmark.octagon", tint: .red,
                            title: (e.tool.map { Texts.product($0) + "：" } ?? "") + Texts.stateError(e),
                            message: nonEmpty(e.message) == nil || e.message == Texts.stateError(e) ? "" : e.message)
            }
            ForEach(model.visibleTools, id: \.self) { t in
                if let cs = model.usageNeedsConsent[t], let first = cs.first {
                    Banner(systemImage: "hand.raised", tint: .orange, title: "刷新 \(Texts.product(t)) 的用量需要你的同意",
                                message: first.title) {
                        Button("现在刷新") { model.refreshUsage(tool: t, manual: true) }
                            .buttonStyle(.bordered)
                    }
                } else if let f = model.usageFailure[t] {
                    Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: "后台刷新 \(Texts.product(t)) 的用量失败",
                                message: f.message) {
                        Button("重试") { model.refreshUsage(tool: t, manual: true) }
                            .buttonStyle(.bordered)
                    }
                }
            }
            if let e = model.stateError {
                Banner(systemImage: "exclamationmark.triangle", tint: .red, title: "无法读取账号状态", message: e) {
                    Button("重试") { Task { await model.connect() } }.buttonStyle(.bordered)
                }
            }
            if let t = model.coreTrouble {
                Banner(systemImage: "exclamationmark.arrow.triangle.2.circlepath", tint: .orange,
                       title: "内置代理停了，稍后自动重启",
                       message: [t.code >= 0 ? "退出码 \(t.code)" : nil, nonEmpty(t.detail)].compactMap { $0 }.joined(separator: "：")) {
                    Button("现在重启") { model.retryCore() }
                        .buttonStyle(.bordered)
                }
            }
        }
        .padding(.top, 14)
        .padding(.bottom, 2)
        .pageColumn()
    }

    /// 有没有要显示的提示条（没有时页顶不放这一栏）
    static func any(_ model: AppModel) -> Bool {
        model.availableUpdate != nil || model.versionMismatch || !model.otherCopies.isEmpty || model.privateTokenTrouble != nil || !model.invalidTables.isEmpty
            || !model.droppedAccounts.isEmpty || !(model.state?.errors ?? []).isEmpty
            || !model.usageNeedsConsent.isEmpty || !model.usageFailure.isEmpty || model.stateError != nil || model.coreTrouble != nil
            || model.visibleTools.contains { !(model.toolState($0)?.settingsProblems ?? []).isEmpty }
    }
}

/// Team 不再分配、这台 Mac 本来就有、还没定删除还是保留的账号（账号的 `team_dropped`，cca 3.9.6 起）：「保留」「删除…」照全部的做，
/// 几个账号时另有「逐个选择」的菜单（`cca team dropped delete|keep 工具:邮箱…`；删除 cca 先弹框问）。终端里是 cca team sync、退出 Team 后、
/// 选账号以前问的那一题
struct DroppedBanner: View {
    @Environment(AppModel.self) private var model
    let accounts: [Account]

    var body: some View {
        let many = accounts.count > 1
        Banner(systemImage: "person.crop.circle.badge.minus", tint: .orange,
               title: Texts.droppedTitle(accounts), message: Texts.droppedMessage(accounts)) {
            if many {
                Menu("逐个选择") {
                    ForEach(accounts) { a in
                        Menu(Texts.droppedItem(a)) {
                            Button("保留") { model.resolveDropped([a], delete: false) }
                            Button("删除…", role: .destructive) { model.resolveDropped([a], delete: true) }
                        }
                    }
                }
                .menuStyle(.button)
                .fixedSize()
                .disabled(model.teamBusy)
            }
            // 删除的不当主按钮（要删掉账号的登录和数据，cca 还会再问一次）：主按钮是保留，和 iPhone、Android 一样
            Button(many ? "全部删除…" : "删除…", role: .destructive) { model.resolveDropped(accounts, delete: true) }
                .buttonStyle(.bordered)
                .disabled(model.teamBusy)
            Button(many ? "全部保留" : "保留") { model.resolveDropped(accounts, delete: false) }
                .buttonStyle(.borderedProminent)
                .disabled(model.teamBusy)
        }
    }
}

/// 检查更新找到的新版本：版本号、更新说明的前几行（「更新说明」打开 GitHub 上的发布页），「更新并重新打开」先把 cca 换成它、
/// 再换上同版本的 App；「以后再说」这个版本不再提示。测试版上也会提示更新的测试版（跟着现在装的版本）。
struct UpdateBanner: View {
    @Environment(AppModel.self) private var model
    let update: UpdateDoc

    private var version: String { update.latest ?? "" }

    var body: some View {
        let v = AppVersion(version)
        Banner(systemImage: "arrow.down.circle", tint: .accentColor,
               title: v?.isPrivate == true ? "cca 有新的私有版 \(version)" : v?.isBeta == true ? "cca 有新的测试版 \(version)" : "cca 有新版本 \(version)",
               message: message, messageLines: 2) {
            if model.updating { ProgressView().controlSize(.small) }
            if let s = update.url, let url = URL(string: s) {
                Button("更新说明") { model.hooks.openURL(url) }
                    .buttonStyle(.bordered)
            }
            Button("以后再说") { model.dismissUpdate() }
                .buttonStyle(.bordered)
                .disabled(model.updating)
            Button("更新并重新打开") { model.installUpdate() }
                .buttonStyle(.borderedProminent)
                .disabled(model.updating)
        }
    }

    private var message: String {
        switch model.updateStep {
        case .cca?: return "正在把 cca 更新到 \(version)…"
        case .app?: return "正在下载和 cca 同版本的 App…"
        case nil:
            let lines = (update.notes ?? "").split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }
                .filter { !$0.isEmpty }
            let head = lines.prefix(2).joined(separator: "\n")
            return head.isEmpty ? "当前版本 \(model.hello?.ccaVersion ?? model.appVersion)。更新后会自动重新打开。" : head
        }
    }
}

/// 工具栏：刷新、同步路由器（配置了路由器才有）、“＋”菜单、新手教程；全屏显示远程会话时前面多一个「退出全屏」
/// （工具栏这时收着，鼠标移到屏幕顶上才出来）。
struct MainToolbar: ToolbarContent {
    @Environment(AppModel.self) private var model
    @Environment(Guide.self) private var guide

    var body: some ToolbarContent {
        if model.remoteFullScreenShown {
            ToolbarItem(placement: .primaryAction) {
                Button {
                    model.setRemoteFullScreen(false)
                } label: {
                    Label("退出全屏", systemImage: "arrow.down.right.and.arrow.up.left")
                }
                .help("退出全屏显示（⌘⏎）")
            }
        }
        ToolbarItemGroup(placement: .primaryAction) {
            Button {
                model.refreshAll()
            } label: {
                Label("刷新", systemImage: "arrow.clockwise")
            }
            .help("重新读取账号状态，并经各账号的出口查用量")
            .disabled(model.phase != .ready)
            if model.routerConfigured {
                Button {
                    model.syncRouter()
                } label: {
                    Label("同步路由器", systemImage: "wifi.router")
                }
                .help("把这台 Mac 的账号表同步到路由器（可能要重载 OpenClash / ShellCrash，会先问你）")
                .disabled(model.syncActivity != nil)
            }
        }
        ToolbarItem(placement: .primaryAction) {
            Menu {
                // 各组的「添加 X 账号…」：cca 有的工具都列，Antigravity 没装 agy 命令、还没启用也列（AppModel.addMenuDepartments）
                ForEach(model.addMenuDepartments, id: \.self) { d in
                    let add = model.addHandoff(d)
                    Button(add.title + "…") { model.run(add) }
                }
                Divider()
                Button("编辑 \(Texts.product(model.tool)) 账号表…") { model.run(.edit(prefix: model.prefix(model.tool))) }
                Divider()
                Button("配置路由器…") { model.run(.routerSetup) }
                Button("配置本机 Clash…") { model.run(.localSetup) }
            } label: {
                Label("添加", systemImage: "plus")
            }
            .help("添加账号、编辑账号表、配置路由器")
        }
        ToolbarItem(placement: .primaryAction) {
            Button {
                guide.openTutorial()
            } label: {
                Label("新手教程", systemImage: "questionmark.circle")
            }
            .help("新手教程：几张卡片讲清楚怎么用（⇧⌘/）")
        }
    }
}

/// 还不能用时的引导：找不到 cca、cca 没装好、接口版本不对、出错了。
struct OnboardingView: View {
    @Environment(AppModel.self) private var model

    static let installCommand = "curl -fsSL https://github.com/rivia7/claude-accounts/releases/latest/download/install.sh | bash"

    var body: some View {
        VStack(spacing: 18) {
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 96, height: 96)
            card
                .frame(maxWidth: 560)
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder
    private var card: some View {
        switch model.phase {
        case .missingCca:
            Card("先安装 cca", systemImage: "shippingbox") {
                VStack(alignment: .leading, spacing: 12) {
                    Text("这个 App 是 cca 的图形界面，需要先安装 cca。请在「终端」中运行：")
                    Text(Self.installCommand)
                        .font(.system(.callout, design: .monospaced))
                        .textSelection(.enabled)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(.quaternary.opacity(0.6)))
                    GlassRow(spacing: 10) {
                        Button("复制命令") { model.copy(Self.installCommand) }
                            .buttonStyle(.glassProminent)
                        Button("已安装，重新查找") { Task { await model.connect() } }
                            .buttonStyle(.glass)
                    }
                    Text("会装到 ~/.local/bin/cca（或 ~/.cca/bin/cca）。").font(.caption).foregroundStyle(.secondary)
                }
            }
        case .notInstalled:
            Card("先在终端里运行 cca install", systemImage: "wrench.and.screwdriver") {
                VStack(alignment: .leading, spacing: 12) {
                    Text("cca 尚未完成安装（还没有设置和账号表）。安装需要在终端里回答几个问题。")
                    GlassRow(spacing: 10) {
                        Button("在终端里运行 cca install") { model.runInTerminal(.install) }
                            .buttonStyle(.glassProminent)
                        Button("重新检查") { Task { await model.connect() } }
                            .buttonStyle(.glass)
                    }
                }
            }
        case .unsupported(let api):
            Card("请更新 cca", systemImage: "arrow.triangle.2.circlepath.circle") {
                VStack(alignment: .leading, spacing: 12) {
                    if let api, api > GUIAPI.supported.upperBound {
                        Text("cca 比这个 App 新（接口版本 \(api)，App 支持 \(GUIAPI.supported.lowerBound)–\(GUIAPI.supported.upperBound)）。更新 App 后会自动重新打开。")
                        HStack(spacing: 10) {
                            Button("更新并重新打开") { model.updateAndRelaunch() }
                                .buttonStyle(.glassProminent)
                                .disabled(model.updating)
                            if model.updating {
                                ProgressView().controlSize(.small)
                                Text("正在下载…").font(.callout).foregroundStyle(.secondary)
                            }
                        }
                    } else {
                        Text(api == nil ? "当前版本的 cca 还不支持 cca App，请在终端运行 cca update 更新到最新版本。"
                             : "cca 版本过旧（接口版本 \(api!)），请在终端运行 cca update 更新。")
                        GlassRow(spacing: 10) {
                            Button("在终端里运行 cca update") { model.runInTerminal(.update) }
                                .buttonStyle(.glassProminent)
                            Button("重新检查") { Task { await model.connect() } }
                                .buttonStyle(.glass)
                        }
                    }
                }
            }
        case .failed(let msg):
            Card("无法连接 cca", systemImage: "exclamationmark.triangle") {
                VStack(alignment: .leading, spacing: 12) {
                    Text(msg).textSelection(.enabled)
                    Button("重试") { Task { await model.connect() } }
                        .buttonStyle(.glassProminent)
                }
            }
        default:
            EmptyView()
        }
    }
}
