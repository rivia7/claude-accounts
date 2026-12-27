import SwiftUI

/// 管理这台 Mac 上的 Claude、ChatGPT、Gemini 桌面客户端和终端里的 Claude Code、Codex、Antigravity（没装的不显示）。版本、安装资格和原因均来自 cca，不在界面重算校验规则。
struct ClientUpdatesPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center) { heading; Spacer(minLength: 20); checkButton }
                    VStack(alignment: .leading, spacing: 14) { heading; checkButton }
                }
                // 被 macOS 的「App管理」挡住了（PROTOCOL 8 的 `needs`）：放在最上面，按钮直接打开系统设置的那一页
                if let labels = model.clientUpdates?.appManagementLabels, !labels.isEmpty {
                    Banner(systemImage: "lock.shield", tint: .orange, title: Texts.appManagementTitle(labels), message: Texts.appManagementMessage) {
                        Button("打开系统设置…") { model.openAppManagementSettings() }
                            .buttonStyle(.borderedProminent)
                    }
                }
                Card("自动检查", systemImage: "arrow.clockwise.circle") {
                    Toggle(isOn: Binding(get: { model.clientUpdates?.mode == "auto" },
                                         set: { model.setClientUpdateAutomatic($0) })) {
                        VStack(alignment: .leading, spacing: 5) {
                            Text("自动检查更新")
                            Text("定期检查新版本，桌面 App 的更新会先下载好；客户端打开时不会替换。")
                                .font(.callout).foregroundStyle(.secondary)
                        }
                        // 说明占满一行：两个开关都靠右、上下对齐
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .neutralSwitch()
                    .disabled(model.clientUpdates == nil || model.clientUpdatesBusy)
                    // 旧版 cca 没有 auto_install：没有这个开关
                    if model.clientUpdates?.autoInstall != nil {
                        Divider()
                        Toggle(isOn: Binding(get: { model.clientUpdates?.autoInstall == true },
                                             set: { model.setClientUpdateAutoInstall($0) })) {
                            VStack(alignment: .leading, spacing: 5) {
                                Text("允许自动更新")
                                Text(model.clientUpdates?.mode == "auto"
                                     ? "发现新版本后直接安装，不再询问。桌面 App 打开时不替换，等你退出后再安装；终端里的 Claude Code、Codex、Antigravity 只自动更新用官方安装器安装的，已打开的会话不受影响。"
                                     : "需要先打开自动检查。打开后发现新版本会直接安装，不再询问。")
                                    .font(.callout).foregroundStyle(.secondary)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .neutralSwitch()
                        .disabled(model.clientUpdates?.mode != "auto" || model.clientUpdatesBusy)
                    }
                    if model.hello?.devMode == true || model.isFixtureMode {
                        Text(model.isFixtureMode ? "演示数据：不会自动检查或安装。" : "开发模式：只在手动操作时检查。")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                if let error = model.clientUpdatesError {
                    Banner(systemImage: "exclamationmark.triangle", tint: .orange,
                           title: "无法读取客户端的更新状态", message: error) {
                        Button("重新读取") { model.refreshClientUpdates() }
                            .buttonStyle(.borderedProminent).disabled(model.clientUpdatesBusy)
                    }
                }
                ForEach(Array(installed.enumerated()), id: \.offset) { _, entry in
                    ClientUpdateCard(entry: entry)
                }
                if model.clientUpdates != nil && installed.isEmpty {
                    ContentUnavailableView("这台 Mac 上还没有客户端", systemImage: "shippingbox",
                                           description: Text("安装 Claude、ChatGPT、Gemini 桌面 App，或 Claude Code、Codex、Antigravity（agy）命令后，这里会显示它们的版本和更新。"))
                }
                Text("安装桌面 App 的更新前，请先保存工作，再按 ⌘Q 退出它（只关窗口不算退出，各账号分别打开的都要退出）。更新只替换程序，不影响账号资料。终端里的 Claude Code、Codex、Antigravity 更新后，已打开的会话仍是旧版本，新打开的才是新版本。")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .padding(.top, 24).padding(.bottom, 36).pageColumn()
        }
        .navigationTitle("客户端更新")
    }

    /// 这台 Mac 上装了的客户端。
    private var installed: [ClientUpdateEntry] {
        (model.clientUpdates?.clients ?? []).filter { $0.status != "missing" }
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("客户端更新").font(.system(size: 24, weight: .semibold))
                if model.clientUpdatesBusy { ProgressView().controlSize(.small) }
            }
            Text(model.clientUpdates?.autoInstall == true
                 ? "这台 Mac 上的桌面 App、浏览器内核（CCA-Chromium），以及终端里的 Claude Code、Codex、Antigravity。有新版本时自动安装，桌面 App 打开时会等你退出后再安装（CCA-Chromium 支持零停机热升级）。"
                 : "这台 Mac 上的桌面 App、浏览器内核（CCA-Chromium），以及终端里的 Claude Code、Codex、Antigravity。有新版本时由你决定何时安装。")
                .font(.callout).foregroundStyle(.secondary)
        }
    }

    private var checkButton: some View {
        SectionAction(model.clientUpdateActivity == .check ? "正在检查…" : "立即检查", systemImage: "arrow.clockwise") {
            model.checkClientUpdates(manual: true)
        }
        .disabled(model.clientUpdatesBusy)
    }
}

private struct ClientUpdateCard: View {
    @Environment(AppModel.self) private var model
    let entry: ClientUpdateEntry

    var body: some View {
        Card(nonEmpty(entry.label) ?? entry.id, systemImage: entry.isCLI ? "terminal" : "macwindow") {
            VStack(alignment: .leading, spacing: 16) {
                HStack(alignment: .top, spacing: 24) {
                    version("当前版本", entry.installedVersion)
                    Spacer(minLength: 8)
                    version(entry.stagedVersion == nil ? "最新版本" : "已下载的版本",
                            entry.stagedVersion ?? entry.availableVersion)
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text(entry.statusText).font(.headline).foregroundStyle(statusColor)
                    Text(entry.detail).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                    if let build = nonEmpty(entry.packageBuild) {
                        Text("安装包 \(entry.packageVersion ?? "") · 构建 \(build)")
                            .font(.caption).foregroundStyle(.secondary).monospacedDigit()
                    }
                    if let path = nonEmpty(entry.path) {
                        Text(path).font(.caption).foregroundStyle(.tertiary).textSelection(.enabled)
                    }
                    if let checked = entry.checkedEpoch {
                        Text("上次检查：\(Date(timeIntervalSince1970: checked).formatted(date: .abbreviated, time: .shortened))")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                // 能装的才有「安装更新…」（已是最新、npm / Homebrew 装的不能在这里装，原因在上面那句话里）；要重新检查时才有「重新检查」
                if entry.readyToInstall || entry.status == "needs_recheck" {
                    GlassRow(spacing: 10) {
                        if entry.readyToInstall {
                            SectionAction(model.clientUpdateActivity == .install ? "正在安装…" : "安装更新…", systemImage: "arrow.down.to.line",
                                          prominent: true) { model.installClientUpdate(entry) }
                                .disabled(model.clientUpdatesBusy)
                        }
                        if entry.status == "needs_recheck" {
                            SectionAction("重新检查", systemImage: "arrow.clockwise") { model.checkClientUpdates(manual: true) }
                                .disabled(model.clientUpdatesBusy)
                        }
                    }
                }
            }
        }
    }

    private func version(_ title: String, _ value: String?) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(.caption).foregroundStyle(.secondary)
            Text(nonEmpty(value) ?? "—").font(.title2.weight(.medium)).monospacedDigit().textSelection(.enabled)
        }
    }

    private var statusColor: Color {
        if entry.needsAppManagement { return .orange }
        switch entry.status {
        case "error": return .red
        case "blocked", "unverified", "needs_recheck", "unsupported": return .orange
        case "busy": return .secondary
        default: return .primary
        }
    }
}
