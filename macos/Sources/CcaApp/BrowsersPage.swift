import SwiftUI

/// 「浏览器」（「共享与同步」页切换过来的那一样，页头在 `SharingPage`；cca 会自动同步、有账号能用专属浏览器时才有）：这台 Mac 上每个账号的浏览器放在一起看：
/// 网站看到的是什么样的电脑（机型、芯片、macOS 版本）、上次备份和自动同步。Claude、ChatGPT、Gemini 各一组，一个账号一行；机型和系统、自动同步各改各的，
/// 别的操作和账号页「浏览器」一节是同一个「更多」（BrowserMenu）；「自动同步」那张卡片一起开、一起关。
struct BrowsersContent: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let accounts = model.browserAccounts
            VStack(alignment: .leading, spacing: 22) {
                BrowsersSyncCard(accounts: accounts.filter { $0.browser?.sync != nil })
                ForEach(model.listedTools, id: \.self) { t in
                    BrowsersGroup(tool: t, accounts: accounts.filter { $0.tool == t }, now: ctx.date.timeIntervalSince1970)
                }
            }
        }
    }
}

/// 看「浏览器」时页头的按钮：「全部同步」请 cca 把存得了云端的账号现在就同步一遍（每台设备都有，有这样的账号时），「全部备份」把这台 Mac 管的账号
/// 一次备份完（Team 给的由建 Team 的设备备份，浏览器开着的 cca 跳过、说一声）；旧版 cca 只有一个「全部备份并同步」
struct BrowsersActions: View {
    @Environment(AppModel.self) private var model
    let accounts: [Account]

    var body: some View {
        if model.browserSyncNowAvailable {
            let mine = accounts.filter { $0.browser?.backsUp == true }
            let synced = accounts.filter { $0.browser?.sync != nil }
            HStack(spacing: 10) {
                if !mine.isEmpty { backupButton(mine, prominent: synced.isEmpty) }
                if !synced.isEmpty { syncButton(synced) }
            }
        } else {
            saveButton
        }
    }

    private var idle: Bool { model.phase == .ready && !model.browserSavingAll && !model.browserSyncingAll && model.browserWorking.isEmpty }

    private var saveButton: some View {
        let cloud = accounts.contains { $0.browser?.sync?.auto == true }
        return SectionAction(model.browserSavingAll ? Texts.browserSavingAll : Texts.browsersSave(cloud), systemImage: "externaldrive.badge.checkmark", prominent: true) {
            model.browserBackupAll()
        }
        .disabled(!idle || !accounts.contains { $0.browser?.used == true })
        .help("用过浏览器的账号都在这台 Mac 上备份一份" + (cloud ? "，开着自动同步的再和云端同步" : "") + "。浏览器开着的先跳过")
    }

    /// 「全部备份」：这台 Mac 管的账号（mine）
    private func backupButton(_ mine: [Account], prominent: Bool) -> some View {
        let cloud = mine.contains { $0.browser?.sync?.auto == true }
        return SectionAction(model.browserSavingAll ? Texts.browserBackingUp : Texts.browsersSave(false), systemImage: "externaldrive.badge.checkmark", prominent: prominent) {
            model.browserBackupAll()
        }
        .disabled(!idle || !mine.contains { $0.browser?.used == true })
        .help(Texts.browsersBackupHelp(cloud))
    }

    /// 「全部同步」：存得了云端的账号（synced）；都关了自动同步的灰着
    private func syncButton(_ synced: [Account]) -> some View {
        SectionAction(model.browserSyncingAll ? Texts.browserSyncingAll : Texts.browsersSyncNow, systemImage: "arrow.triangle.2.circlepath.icloud", prominent: true) {
            model.browserSyncNow()
        }
        .disabled(!idle || model.browserSyncAllPending != nil || !synced.contains { model.browserSyncAuto($0) })
        .help(Texts.browsersSyncNowHelp)
    }
}

/// 「自动同步」：三种工具云端存得上的账号一起开、一起关；单独关着几个时说一声（按了都打开）。一个能存的都没有时只说为什么
private struct BrowsersSyncCard: View {
    @Environment(AppModel.self) private var model
    /// 云端存得上的（有 `browser.sync`）
    let accounts: [Account]

    var body: some View {
        let on = accounts.filter { model.browserSyncAuto($0) }.count
        let about = Text(Texts.browsersSyncAbout(on: on, of: accounts.count)).font(.callout).foregroundStyle(.secondary)
        Card(Texts.browserSyncTitle, systemImage: "icloud") {
            if accounts.isEmpty {
                about
            } else {
                Toggle(isOn: Binding(get: { on == accounts.count }, set: { model.setBrowserSyncAll(on: $0) })) {
                    about.frame(maxWidth: .infinity, alignment: .leading)
                }
                .neutralSwitch()
                .accessibilityLabel(Texts.browserSyncTitle)
                .disabled(model.phase != .ready || model.browserSyncAllPending != nil || !model.browserSyncPending.isEmpty)
            }
        }
    }
}

/// 一种工具的账号：标题和一块实的底，里面一个账号一行（和用量统计一样）
private struct BrowsersGroup: View {
    let tool: ToolID
    let accounts: [Account]
    let now: Double

    var body: some View {
        if !accounts.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text(Texts.product(tool))
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                VStack(spacing: 0) {
                    ForEach(Array(accounts.enumerated()), id: \.element.stableID) { i, a in
                        if i > 0 { Divider().padding(.horizontal, 14) }
                        BrowsersRow(account: a, now: now)
                    }
                }
                .padding(.vertical, 4)
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
        }
    }
}

/// 一个账号一行：头像和名字（点了进账号页）、网站看到的是什么样的电脑、上次备份；右边是自动同步的开关、「机型和系统…」（还没准备好的是安装引导的下一步，
/// 用 Google Chrome 的是「换成独立浏览器…」）和「更多」。窄的时候操作换到下面一行
private struct BrowsersRow: View {
    @Environment(AppModel.self) private var model
    let account: Account
    let now: Double

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .center, spacing: 18) { about; actions }
            VStack(alignment: .leading, spacing: 10) { about; actions.padding(.leading, 40) }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .accessibilityElement(children: .contain)
    }

    private var about: some View {
        let a = account
        let b = a.browser
        // 还没准备好、也没打开过的：说差哪一步，不说网站看到的是什么样的电脑
        let waiting = b?.setup.flatMap { $0.ready || b?.id != nil ? nil : $0 }
        return HStack(alignment: .top, spacing: 10) {
            AccountAvatar(account: a, size: 30, dot: 9)
            VStack(alignment: .leading, spacing: 3) {
                Button { model.show(a.ref) } label: {
                    Text(a.displayName).font(.body.weight(.medium)).lineLimit(1).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("看这个账号")
                Text(waiting.map(Texts.browserStep) ?? Texts.browserComputer(b))
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
                Text(waiting.map { $0.why ?? "" } ?? Texts.browsersNote(b, now: now))
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    // 说明再长也只折行，不把右边的操作挤到下面
                    .frame(idealWidth: 220, maxWidth: .infinity, alignment: .leading)
            }
            .help(Texts.browserDetail(b, now: now))
        }
    }

    private var actions: some View {
        let a = account
        let b = a.browser
        let busy = model.browserBusy(a)
        return HStack(spacing: 12) {
            if let working = model.browserWorking[a.ref] {
                ProgressView().controlSize(.small)
                Text(working).font(.callout).foregroundStyle(.secondary)
            } else if b?.sync != nil {
                Toggle(isOn: Binding(get: { model.browserSyncAuto(a) }, set: { model.setBrowserSync(a.ref, on: $0) })) {
                    Text("自动同步").font(.callout).foregroundStyle(.secondary)
                }
                .neutralSwitch()
                .controlSize(.small)
                .disabled(model.phase != .ready || model.browserSyncPending[a.ref] != nil || model.browserSyncAllPending != nil)
                .help(Texts.browserSyncHelp)
            }
            GlassRow {
                if let s = b?.setup, !s.ready {
                    if s.canContinue, let act = s.action {
                        RowAction(Texts.browserStepAction(act), systemImage: "arrow.forward.circle") { model.browserSetup(a) }.disabled(busy)
                    }
                } else if let p = b?.config?.pick {
                    RowAction(Texts.browserPickTitle, systemImage: "laptopcomputer") { model.browserConfigSet(a) }
                        .disabled(busy)
                        .help(Texts.browserPickHelp(p, team: b?.config?.team))
                } else if b?.canSwitch == true {
                    RowAction("换成独立浏览器…", systemImage: "macwindow.badge.plus") { model.browserSetup(a) }
                        .disabled(busy)
                        .help(b?.offer?.why ?? "")
                }
                BrowserMenu(account: a, now: now, inPage: true).disabled(busy)
            }
        }
        .fixedSize()
    }
}
