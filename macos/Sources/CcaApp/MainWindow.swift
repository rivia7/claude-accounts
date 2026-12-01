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
        .overlay(alignment: .bottom) {
            if let t = model.toast {
                ToastView(toast: t)
                    .padding(.bottom, 84)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .id(t.id)
            }
        }
        .animation(.snappy, value: model.toast)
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

    var body: some View {
        NavigationSplitView {
            Sidebar()
                .navigationSplitViewColumnWidth(min: 250, ideal: 290, max: 380)
        } detail: {
            DetailColumn()
        }
        .toolbar { MainToolbar() }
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
            case .account(let ref)?:
                AccountDetail(ref: ref)
            case .routing?:
                RoutingPage()
            case .remoteSessions?:
                RemoteSessionsPage()
            case .sharing?:
                SharingPage()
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
        .safeAreaInset(edge: .top, spacing: 0) {
            TopBanners()
        }
    }
}

/// 详情上方的提示条：有新版本（检查更新找到的）、版本不同、账号表校验不过、共享设置有问题、文件读不了、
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
            ForEach(model.visibleTools, id: \.self) { t in
                if let problems = model.toolState(t)?.settingsProblems, !problems.isEmpty {
                    Banner(systemImage: "gearshape.2", tint: .orange,
                                title: "\(Texts.product(t)) 的共享设置中有会覆盖账号代理、接口或凭证的项",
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
        .padding(.top, hasBanners ? 14 : 0)
        .padding(.bottom, hasBanners ? 2 : 0)
        .pageColumn()
    }

    private var hasBanners: Bool {
        model.availableUpdate != nil || model.versionMismatch || model.privateTokenTrouble != nil || !model.invalidTables.isEmpty
            || !(model.state?.errors ?? []).isEmpty
            || !model.usageNeedsConsent.isEmpty || !model.usageFailure.isEmpty || model.stateError != nil || model.coreTrouble != nil
            || model.visibleTools.contains { !(model.toolState($0)?.settingsProblems ?? []).isEmpty }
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

/// 工具栏：刷新、同步路由器（配置了路由器才有）、“＋”菜单、新手教程。
struct MainToolbar: ToolbarContent {
    @Environment(AppModel.self) private var model
    @Environment(Guide.self) private var guide

    var body: some ToolbarContent {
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
                        .background(RoundedRectangle(cornerRadius: 8).fill(.quaternary.opacity(0.6)))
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
