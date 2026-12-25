import SwiftUI

/// 账号页「浏览器」一节（`can.browser`：macOS 上的官方账号，PROTOCOL 2.2、4.4b）。平时只有一两行：网站看到的是什么样的电脑（机型、芯片、macOS 版本；没启用独立浏览器的是
/// Google Chrome）、上次备份的时间和自动同步现在怎么样；换成独立浏览器、备份、恢复、云端、自动同步、换一台 Mac、指定机型和系统、跟不跟着自动更新内核都收在标题右边的「更多」里，要同意的、要输口令的由 cca 在对话框里说清楚，这里不写说明。只在要用户做点什么时多一个按钮：
/// 还没准备好（差下载、启用哪一步：`browser.setup`，按了走安装引导），和 Team 给这个账号定的配置不一样（「改用 Team 的…」）。
struct BrowserSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let a = account
        let b = a.browser
        let working = model.browserWorking[a.ref]
        let busy = model.browserBusy(a)
        let now = Date().timeIntervalSince1970
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(Texts.browserTitle) {
                if let working {
                    HStack(spacing: 6) {
                        ProgressView().controlSize(.small)
                        Text(working).font(.callout).foregroundStyle(.secondary)
                    }
                }
                BrowserMenu(account: a, now: now).disabled(busy)
            }
            let waiting = b?.setup.flatMap { $0.ready ? nil : $0 }
            if let s = waiting {
                BrowserLine(title: Texts.browserStep(s), detail: s.why, systemImage: Self.symbol(s.step)) {
                    if s.canContinue, let act = s.action {
                        RowAction(Texts.browserStepAction(act), systemImage: "arrow.forward.circle") { model.browserSetup(a) }
                            .disabled(busy)
                            .help("一步步做完：下载安装、给这个账号启用")
                    }
                }
            }
            // 还没准备好、也没打开过的：不说网站看到的是什么样的电脑
            if waiting == nil || b?.id != nil {
                BrowserLine(title: Texts.browserComputer(b), detail: Texts.browserComputerNote(b), systemImage: b?.usesChrome == true ? "globe" : "laptopcomputer") {
                    if b?.config?.state == .differs {
                        RowAction("改用 Team 的…", systemImage: "arrow.triangle.2.circlepath") { model.browserConfig(a.ref, team: true) }
                            .disabled(busy)
                    }
                }
                .help(Texts.browserDetail(b, now: now))
            }
            let last = Texts.browserBackedUp(b, now: now)
            if last != nil || (b?.used == true && b?.sync != nil) {
                BrowserLine(title: last ?? "还没备份过", detail: Texts.browserSyncNote(b), systemImage: "externaldrive") { EmptyView() }
            }
        }
    }

    static func symbol(_ s: BrowserStep) -> String {
        switch s {
        case .service: return "key.horizontal"
        case .kernel: return "arrow.down.circle"
        default: return "globe"
        }
    }
}

/// 一行：图标、主要的那句、下面一句灰的说明（太长会折行），右边最多一个按钮
struct BrowserLine<Action: View>: View {
    let title: String
    var detail: String?
    let systemImage: String
    @ViewBuilder let action: Action

    var body: some View {
        HStack(spacing: 10) {
            Label {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).fixedSize(horizontal: false, vertical: true)
                    if let detail {
                        Text(detail).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
            } icon: {
                Image(systemName: systemImage).foregroundStyle(.secondary)
            }
            .labelStyle(FixedIconLabelStyle(iconWidth: 20, spacing: 8))
            Spacer(minLength: 8)
            GlassRow { action }
        }
        .font(.callout)
        .frame(minHeight: 28)
        .contentShape(Rectangle())
        .accessibilityElement(children: .contain)
    }
}

/// 「更多」：换成独立浏览器；在这台 Mac 上备份、恢复到哪一份；Team 的云端（付费的套餐才有；到期了的只能取回以前存的）、立即同步和自动同步；换一台 Mac 的导出、导入；指定机型和系统、换回这台
/// Mac 自己原来的配置；跟不跟着自动更新内核；所有账号放在一起的那一页。要先退出这个账号的浏览器的，开着时 cca 说
struct BrowserMenu: View {
    @Environment(AppModel.self) private var model
    let account: Account
    let now: Double
    /// 在「共享与同步」页「浏览器」的一行里：自动同步的开关、「机型和系统…」已经放在行里了
    var inPage = false

    var body: some View {
        let a = account
        let b = a.browser
        let used = b?.used == true
        Menu {
            if let b, b.canSwitch {
                Button("换成独立浏览器…", systemImage: "macwindow.badge.plus") { model.browserSetup(a) }
                    .help(b.offer?.why ?? "")
                Divider()
            }
            Button(Texts.browserBackupTitle, systemImage: "externaldrive.badge.plus") { model.browserBackup(a.ref) }
                .disabled(!used)
                .help(Texts.browserBackupHelp)
            if let backups = b?.backups, !backups.isEmpty {
                Menu("恢复到", systemImage: "clock.arrow.circlepath") {
                    ForEach(backups) { bk in
                        Button(Texts.browserBackupItem(bk, now: now) + "…") { model.browserRestore(a.ref, backup: bk.id) }
                    }
                }
            }
            if let cloud = b?.cloud {
                Divider()
                // 每台设备都有；这台 Mac 上还没用过的也能按：换上云端的那一份
                if b?.sync != nil, model.browserSyncNowAvailable {
                    Button(Texts.browserSyncOneTitle, systemImage: "arrow.triangle.2.circlepath.icloud") { model.browserSyncOne(a.ref) }
                        .disabled(!model.browserSyncAuto(a))
                        .help(Texts.browserSyncOneHelp)
                }
                // 在云端单独留一份：只有这台 Mac 管的账号（Team 给的由建 Team 的设备存，别的设备只同步）
                if cloud == .save, b?.backsUp != false {
                    Button("存到云端", systemImage: "icloud.and.arrow.up") { model.browserPush(a.ref) }
                        .disabled(!used)
                        .help(Texts.browserPushHelp)
                }
                Button("从云端恢复…", systemImage: "icloud.and.arrow.down") { model.browserPull(a.ref) }
                if b?.sync != nil, !inPage {
                    Toggle(Texts.browserSyncTitle, isOn: Binding(get: { model.browserSyncAuto(a) }, set: { model.setBrowserSync(a.ref, on: $0) }))
                        .disabled(model.browserSyncPending[a.ref] != nil || model.browserSyncAllPending != nil)
                        .help(Texts.browserSyncHelp)
                }
            }
            Divider()
            Button("导出，给另一台 Mac…", systemImage: "square.and.arrow.up") { model.browserExport(a) }
                .disabled(!used)
            Button("导入另一台 Mac 的…", systemImage: "square.and.arrow.down") { model.browserImport(a) }
            if let c = b?.config, inPage ? c.ownKept || c.state == .differs : c.ownKept || c.pick != nil {
                Divider()
                if let p = c.pick, !inPage {
                    Button(Texts.browserPickTitle, systemImage: "laptopcomputer") { model.browserConfigSet(a) }
                        .help(Texts.browserPickHelp(p, team: c.team))
                }
                if inPage, c.state == .differs {
                    Button("改用 Team 的…", systemImage: "arrow.triangle.2.circlepath") { model.browserConfig(a.ref, team: true) }
                }
                if c.ownKept {
                    Button("换回这台 Mac 自己原来的配置…", systemImage: "arrow.uturn.backward") { model.browserConfig(a.ref, team: false) }
                }
            }
            if let k = b?.kernel {
                Divider()
                Toggle(Texts.browserKernelTitle, isOn: Binding(get: { model.browserKernelAuto(a) }, set: { model.setBrowserKernelAuto(a.ref, on: $0) }))
                    .disabled(model.browserKernelPending[a.ref] != nil)
                    .help(Texts.browserKernelHelp(k))
            }
            if !inPage, model.browsersAvailable {
                Divider()
                Button("所有账号的浏览器", systemImage: "list.bullet.rectangle") { model.openSharing(.browsers) }
            }
        } label: {
            Label("更多", systemImage: "ellipsis.circle")
        }
        .glassMenu()
        .help("备份、恢复，和云端同步，搬到另一台 Mac，指定机型和系统")
    }
}
