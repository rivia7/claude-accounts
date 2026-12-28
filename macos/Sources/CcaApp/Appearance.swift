import AppKit
import SwiftUI

/// 外观：跟随系统、浅色、深色。
enum AppearanceMode: String, CaseIterable, Identifiable {
    case system, light, dark

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return "跟随系统"
        case .light: return "浅色"
        case .dark: return "深色"
        }
    }

    var symbol: String {
        switch self {
        case .system: return "circle.lefthalf.filled"
        case .light: return "sun.max"
        case .dark: return "moon"
        }
    }
}

/// 外观的设置：记在 App 的设置里（演示模式只记在内存里），用 NSApp.appearance 套到所有窗口（主窗口、菜单栏面板、弹框）。
@MainActor
@Observable
final class AppearanceSetting {
    @ObservationIgnored private let prefs: PrefsStore
    private(set) var mode: AppearanceMode

    init(prefs: PrefsStore) {
        self.prefs = prefs
        mode = AppearanceMode(rawValue: prefs.string(forKey: "appearance") ?? "") ?? .system
    }

    func set(_ m: AppearanceMode) {
        mode = m
        prefs.set(m.rawValue, forKey: "appearance")
        apply()
    }

    func apply() {
        switch mode {
        case .system: NSApp.appearance = nil
        case .light: NSApp.appearance = NSAppearance(named: .aqua)
        case .dark: NSApp.appearance = NSAppearance(named: .darkAqua)
        }
    }

    var binding: Binding<AppearanceMode> {
        Binding(get: { self.mode }, set: { self.set($0) })
    }
}

/// 侧栏底部的外观按钮：图标是现在的外观，点开选跟随系统 / 浅色 / 深色。
struct AppearanceMenu: View {
    @Environment(AppearanceSetting.self) private var appearance

    var body: some View {
        Menu {
            Picker("外观", selection: appearance.binding) {
                ForEach(AppearanceMode.allCases) { m in
                    Label(m.title, systemImage: m.symbol).tag(m)
                }
            }
            .pickerStyle(.inline)
            .labelsHidden()
        } label: {
            Image(systemName: appearance.mode.symbol)
        }
        .menuStyle(.button)
        .buttonStyle(.borderless)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("外观：\(appearance.mode.title)（浅色 / 深色 / 跟随系统）")
        .accessibilityLabel("外观：\(appearance.mode.title)")
    }
}

/// 设置窗口（⌘,）：外观、终端、状态栏、折合金额、模型检测、会话限制、并行评审、通知、cca 版本、新手引导。几节都有时比屏幕还高：窗口最高 `maxHeight`，多出来的在窗口里滚着看。
struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @Environment(AppearanceSetting.self) private var appearance
    @Environment(Guide.self) private var guide
    /// 「换回公开版…」的确认
    private let confirmPublic = State(initialValue: false)

    /// 窗口里放内容的那一块最高多少。几节都有时整个设置有一千多点高，照它开窗口的话下半截到了屏幕外面：最高 720，屏幕矮的再让一些——
    /// 比最矮的那块屏幕能用的高度（`visible`：去掉菜单栏、程序坞的）少 100，留给标题栏和上下的空。内容没这么高时窗口照内容
    static func maxHeight(visible: CGFloat?) -> CGFloat {
        min(720, max(320, (visible ?? 800) - 100))
    }

    var body: some View {
        Form {
            Section("外观") {
                Picker("外观", selection: appearance.binding) {
                    ForEach(AppearanceMode.allCases) { m in
                        Label(m.title, systemImage: m.symbol).tag(m)
                    }
                }
                .pickerStyle(.segmented)
            }
            Section("终端") {
                LabeledContent("默认终端") {
                    Menu(TerminalMenuItems.label(model.terminalChoice, installed: true)) { TerminalMenuItems() }
                        .fixedSize()
                }
                Text(terminalCaption)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if model.costLineAvailable {
                Section {
                    Toggle("在状态栏里显示本次金额、上下文和额度", isOn: Binding(get: { model.costLineOn }, set: { model.setCostLine($0) }))
                        .neutralSwitch()
                        .disabled(model.costLinePending != nil)
                    Text("cca 启动的会话（官方账号）在状态栏里显示这次花了多少（按 API 标价折算）、上下文用了多少和 5 小时、每周额度的用量：Claude Code、Antigravity 在状态栏里，Codex 在底栏里（Codex 0.172 起；更早的版本只有上下文和额度）。账号的模型检测疑似降智时，最前面还会提醒一句（像「Opus 疑似降智」）。你自己设置过状态栏的工具不加，照你自己的（这时 Claude Code 的会话不记本次金额）。会话结束时终端里也会说一句。之后启动的会话生效。")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                } header: {
                    Text("状态栏")
                }
            }
            if let review = model.costReview {
                Section {
                    Picker(Texts.costReviewLabel, selection: Binding(get: { model.costReviewAs ?? review.pricedAs },
                                                                   set: { model.setCostReview($0) })) {
                        ForEach(review.choices) { c in
                            Text(Texts.costReviewChoice(c, default: review.defaultModel)).tag(c.id)
                        }
                    }
                    .disabled(model.costReviewPending != nil)
                    Text(Texts.costReviewCaption(review))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                } header: {
                    Text("折合金额")
                }
            }
            if let fp = model.fingerprintThreshold {
                Section {
                    ForEach(model.visibleTools, id: \.rawValue) { t in
                        let now = model.fingerprintThresholdValue(t) ?? fp.percent(t)
                        Picker(Texts.fingerprintThresholdLabel(t), selection: Binding(get: { model.fingerprintThresholdValue(t) ?? fp.percent(t) },
                                                                                     set: { model.setFingerprintThreshold(t, percent: $0) })) {
                            ForEach(fp.options(current: now), id: \.self) { p in
                                Text(Texts.fingerprintThresholdChoice(p, default: fp.defaultValue)).tag(p)
                            }
                        }
                        .disabled(model.fingerprintThresholdPending[t] != nil)
                    }
                    Text(Texts.fingerprintThresholdCaption)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                } header: {
                    Text("模型检测")
                }
            }
            SessionLimitsSection()
            RiskSettingsSection()
            ReviewerSection()
            Section {
                Toggle("额度用完、恢复时通知", isOn: Binding(get: { UsageNotifier.shared.enabled }, set: { UsageNotifier.shared.enabled = $0 }))
                    .neutralSwitch()
                Text("账号的 5 小时或本周额度用完时提醒一次，到重置时间再提醒一次（App 没打开也会提醒）。点击通知可打开那个账号。")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            } header: {
                Text("通知")
            }
            if model.editionSwitchAvailable {
                editionSection
            }
            Section("新手引导") {
                Toggle("显示细节（端口、纯净度等）",
                       isOn: Binding(get: { guide.showDetails }, set: { if $0 != guide.showDetails { guide.toggleDetails() } }))
                    .neutralSwitch()
                HStack {
                    Button("查看新手教程") {
                        WindowOpener.shared.showMain()
                        guide.openTutorial()
                    }
                    Button("重新显示提示卡片") { guide.resetTips() }
                }
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        // 先限高、再照自己要的高度定窗口（`fixedSize`）：内容矮就照内容，高过上限的在里面滚。不限的话窗口照整个内容那么高
        .frame(maxHeight: Self.maxHeight(visible: NSScreen.screens.map(\.visibleFrame.height).min()))
        .onAppear { model.refreshTerminals() }
        .fixedSize(horizontal: false, vertical: true)
        .confirmationDialog("换回公开版？", isPresented: Binding(get: { confirmPublic.wrappedValue }, set: { confirmPublic.wrappedValue = $0 }),
                            titleVisibility: .visible) {
            Button("换回公开版") { model.switchToPublic(forget: false) }
            Button("换回公开版并删掉令牌", role: .destructive) { model.switchToPublic(forget: true) }
            Button("取消", role: .cancel) {}
        } message: {
            Text(Texts.editionPublicConfirm)
        }
    }

    /// cca 是公开版还是私有版（hello 的 `edition`），换成私有版、换回公开版、重新输入私有仓库的 GitHub 令牌（PROTOCOL 2.1、5）
    private var editionSection: some View {
        Section {
            LabeledContent("当前版本", value: Texts.editionLine(version: model.hello?.ccaVersion, isPrivate: model.isPrivateEdition))
            if model.isPrivateEdition {
                LabeledContent("GitHub 令牌", value: Texts.privateTokenLine(model.privateToken))
            }
            HStack {
                if model.isPrivateEdition {
                    Button("重新输入令牌…") { model.reenterUpdateToken() }
                    Button("换回公开版…") { confirmPublic.wrappedValue = true }
                } else {
                    Button("换成私有版…") { model.switchToPrivate() }
                }
            }
            .disabled(model.updating || model.phase != .ready)
            Text(model.isPrivateEdition ? Texts.editionCaptionPrivate : Texts.editionCaptionPublic)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        } header: {
            Text("cca 版本")
        }
    }

    private var terminalCaption: String {
        let t = model.terminalChoice
        guard t.isAutomatic else {
            return "其他 App 无法让 \(t.name) 直接运行命令：点账号页的「终端」会打开它并复制好命令，在其中粘贴运行即可。登录、添加账号始终使用系统自带的终端。"
        }
        return (["账号页的「终端」用它打开；登录、添加账号等命令始终使用系统自带的终端。"] + [t.note].compactMap { $0 }).joined(separator: "")
    }
}

/// 设置里的「会话限制」（state 的 `config.session_limits`；旧版 cca 没有这个字段：不给）：Claude 的账号、ChatGPT 和 Gemini 的账号各一节，最下面一段说明；
/// 4.1.18 及以前的 cca 三种账号一起用一份，就一节
struct SessionLimitsSection: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if let lim = model.sessionLimits {
            let groups = lim.groups
            ForEach(groups, id: \.who) { g in
                Section {
                    ForEach(g.keys, id: \.rawValue) { k in
                        if let item = lim.items[k] { row(k, item) }
                    }
                    if g == groups.last {
                        Text(Texts.sessionLimitsCaption(split: g.who != .all))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                } header: {
                    Text(Texts.sessionLimitsTitle(g.who))
                }
            }
        }
    }

    private func row(_ k: SessionLimitsSetting.Key, _ item: SessionLimitsSetting.Item) -> some View {
        let now = model.sessionLimitValue(k) ?? item.value
        return Picker(Texts.sessionLimitLabel(k, window: item.window),
                      selection: Binding(get: { model.sessionLimitValue(k) ?? item.value }, set: { model.setSessionLimit(k, to: $0) })) {
            ForEach(item.options(current: now), id: \.self) { n in
                Text(Texts.sessionLimitChoice(k, n, default: item.defaultValue)).tag(n)
            }
        }
        .disabled(model.sessionLimitPending[k] != nil)
    }
}

/// 设置里的「账号风控」（state 的 `config.risk`；旧版 cca 没有这个字段：不给）：检测哪几种工具的账号（默认只有 Claude；4.1.20 及以前的 cca
/// 三种都检测、没有这几个开关）、启动前检不检查（默认不检查），开着时还有三项时间间隔；触发 SafeGuard 以后提不提醒（默认提醒）
struct RiskSettingsSection: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if let rk = model.riskSettings {
            Section {
                ForEach(model.visibleTools.filter(model.riskWatchable), id: \.rawValue) { t in
                    Toggle(Texts.riskWatchLabel(t), isOn: Binding(get: { model.riskWatched(t) }, set: { model.setRiskWatch(t, $0) }))
                        .neutralSwitch()
                        .disabled(model.riskWatchPending[t] != nil || model.riskBusy)
                }
                Toggle(Texts.riskInterceptLabel, isOn: Binding(get: { model.riskInterceptOn }, set: { model.setRiskIntercept($0) }))
                    .neutralSwitch()
                    .disabled(model.riskInterceptPending != nil || model.riskBusy)
                if model.riskInterceptOn {
                    ForEach(rk.knobKeys, id: \.rawValue) { k in
                        if let item = rk.knobs[k] { RiskKnobPicker(knob: k, item: item, label: Texts.riskKnobLabel(k)) }
                    }
                }
                Text(Texts.riskSettingsCaption(watchable: !rk.watch.isEmpty))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if rk.safeguard != nil {
                    SafeguardWarnToggle()
                    Text(Texts.safeguardWarnAbout)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } header: {
                Text(Texts.riskTitle)
            }
        }
    }
}

/// 账号风控的一项时间间隔：设置里和「账号风控」页上的是同一个，正在改的时候先照选的显示、不能再动
struct RiskKnobPicker: View {
    @Environment(AppModel.self) private var model
    let knob: RiskSettings.KnobKey
    let item: RiskSettings.IntItem
    let label: String

    var body: some View {
        let value = Binding(get: { model.riskKnobValue(knob) ?? item.value }, set: { model.setRiskKnob(knob, to: $0) })
        Picker(label, selection: value) {
            ForEach(item.options(current: value.wrappedValue), id: \.self) { n in
                Text(Texts.riskKnobChoice(knob, n, default: item.defaultValue)).tag(n)
            }
        }
        .disabled(model.riskKnobPending[knob] != nil || model.riskBusy)
    }
}

/// 选默认终端的菜单项：认识的都列出来，没装的灰着不能选，半自动的写明。
/// 用 Toggle 不用 Picker：Picker 的选项不认 .disabled（实测菜单里全是可选的）。
struct TerminalMenuItems: View {
    @Environment(AppModel.self) private var model

    static func label(_ t: TerminalApp, installed: Bool) -> String {
        guard installed else { return "\(t.name)（未安装）" }
        return t.isAutomatic ? t.name : "\(t.name)（半自动）"
    }

    var body: some View {
        ForEach(TerminalApp.known) { t in
            let installed = model.isInstalled(t)
            Toggle(Self.label(t, installed: installed), isOn: Binding(get: { model.terminalChoice == t }, set: { if $0 { model.chooseTerminal(t.id) } }))
                .disabled(!installed)
        }
    }
}
