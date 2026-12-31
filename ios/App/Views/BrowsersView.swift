import CcaRemoteKit
import SwiftUI

/// 一台电脑上所有账号的浏览器（Mac App「共享与同步」页的「浏览器」；从「共享与同步」页上那台电脑、账号页「浏览器」一节的「更多」推进来）：每个账号的浏览器在网站
/// 看来是什么样的电脑（机型、芯片、macOS 的版本）、上次备份和自动同步，各自能改；「全部备份」「全部同步」（旧版的电脑是一个「全部备份并同步」）请电脑
/// 一次做完（浏览器开着的它跳过、说一声），「自动同步到云端」一起开、一起关。列的是这台手机看得到、那台电脑能备份的账号（账号的状态里有 browser）。那台电脑能一起做（browser_all，cca 4.1.1 起）
/// 才有这一页（AppModel.canOpenBrowsers）；要同意的由电脑上的 cca 说清楚、在这里问，和账号页一样
struct BrowsersView: View {
    @Environment(AppModel.self) private var model
    let ref: BrowsersRef

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            if let peer = model.peers.first(where: { $0.pid == ref.pid }), let host = model.status(peer), model.canOpenBrowsers(peer) {
                page(peer, host, now: ctx.date.timeIntervalSince1970)
            } else if let p = model.peers.first(where: { $0.pid == ref.pid }), model.listing(p) == nil {
                ProgressView("正在查询…")
            } else {
                ContentUnavailableView("看不到这台电脑的浏览器", systemImage: "globe",
                                       description: Text("电脑不让这台手机远程管理了，或已取消与这台手机的配对。"))
            }
        }
        .navigationTitle(Texts.browserTitle)
        .refreshable { await model.fetch() }
    }

    private func page(_ peer: Peer, _ host: HostStatus, now: Double) -> some View {
        let accounts = host.accounts.filter { $0.browser != nil }
        let known = AccountShelf.knownTools
        let tools = known + Set(accounts.map(\.tool)).subtracting(known).sorted()
        return ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                VStack(alignment: .leading, spacing: 14) {
                    Text(Texts.browsersSummary(accounts.count, machine: peer.name))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    if host.browserNow {
                        BrowsersActions(peer: peer, accounts: accounts)
                    } else {
                        BrowsersSaveButton(peer: peer, accounts: accounts)
                    }
                }
                BrowsersSyncCard(peer: peer, accounts: accounts.filter { $0.browser?.sync != nil })
                ForEach(tools, id: \.self) { t in
                    BrowsersGroup(peer: peer, tool: t, accounts: accounts.filter { $0.tool == t }, now: now)
                }
                // 还没准备好的各说差哪一步，怎么做在这里说一次
                if accounts.contains(where: { $0.browser?.need != nil }) {
                    Label(Texts.browserNeedNote, systemImage: "info.circle")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                UploadedLine(now: now, only: peer.pid)
            }
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .padding(.bottom, 30)
            .pageColumn()
        }
    }
}

/// 「全部备份并同步」（旧版的电脑，cca browser backup --all）：用过浏览器的账号都在电脑上备份一份，开着自动同步的再存到云端。电脑请不了时灰着，下面一句说为什么
private struct BrowsersSaveButton: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let accounts: [AccountStatus]

    var body: some View {
        let blocked = model.manageBlocked(peer)
        let running = model.managingOp(on: peer)
        let saving = running == .browserBackupAll
        let cloud = accounts.contains { $0.browser?.sync?.on == true }
        VStack(alignment: .leading, spacing: 8) {
            Button { model.manage(.browserBackupAll, on: peer) } label: {
                HStack(spacing: 8) {
                    if saving { ProgressView().controlSize(.small) } else { Image(systemName: "externaldrive.badge.checkmark") }
                    Text(saving ? Texts.browserSavingAll : Texts.browsersSave(cloud))
                }
            }
            .glassButton(prominent: true)
            .disabled(blocked != nil || !accounts.contains { $0.browser?.used == true })
            .accessibilityHint(blocked ?? Texts.browsersSaveHint(cloud))
            if running == nil, let blocked {
                Text(blocked).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// 备份、同步分开的两个按钮（电脑是 cca 4.1.2 起：HostStatus.browserNow；Mac 的 BrowsersPage.actions）：「全部备份」只备份电脑管的账号（AccountBrowser.backsUp：
/// Team 给的由建 Team 的设备备份，cca browser backup --all），「全部同步」让存得了云端、开着自动同步的现在就和云端同步一遍（cca browser sync now --all），
/// 都关着自动同步时灰着。电脑请不了时都灰着，下面一句说为什么
private struct BrowsersActions: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let accounts: [AccountStatus]

    var body: some View {
        let blocked = model.manageBlocked(peer)
        let running = model.managingOp(on: peer)
        let mine = accounts.filter { $0.browser?.backsUp == true }
        let synced = accounts.filter { $0.browser?.sync != nil }
        VStack(alignment: .leading, spacing: 8) {
            TagLine(spacing: 10) {
                if !mine.isEmpty {
                    let saving = running == .browserBackupAll
                    Button { model.manage(.browserBackupAll, on: peer) } label: {
                        label(saving ? Texts.browserBackingUp : Texts.browsersSave(false), icon: "externaldrive.badge.checkmark", busy: saving)
                    }
                    .glassButton(prominent: synced.isEmpty)
                    .disabled(blocked != nil || !mine.contains { $0.browser?.used == true })
                    .accessibilityHint(blocked ?? Texts.browsersBackupHint(mine.contains { $0.browser?.sync?.on == true }))
                }
                if !synced.isEmpty {
                    let syncing = running == .browserSyncNow(account: nil)
                    Button { model.manage(.browserSyncNow(account: nil), on: peer) } label: {
                        label(syncing ? Texts.browserSyncingAll : Texts.browsersSyncNow, icon: "arrow.triangle.2.circlepath.icloud", busy: syncing)
                    }
                    .glassButton(prominent: true)
                    .disabled(blocked != nil || !synced.contains { model.browserSyncOn(peer, $0) == true })
                    .accessibilityHint(blocked ?? Texts.browsersSyncNowHint)
                }
            }
            if running == nil, let blocked {
                Text(blocked).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func label(_ title: String, icon: String, busy: Bool) -> some View {
        HStack(spacing: 8) {
            if busy { ProgressView().controlSize(.small) } else { Image(systemName: icon) }
            Text(title)
        }
    }
}

/// 「自动同步到云端」：云端存得上的账号一起开、一起关（cca browser sync on|off --all）；单独关着几个时说一声（拨一下都打开）。一个能存的都没有时只说为什么。
/// 拨一下请电脑改，等它回话时开关显示要改成的样子，之后照下一轮账号的状态
private struct BrowsersSyncCard: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    /// 云端存得上的（有 browser 的 sync）
    let accounts: [AccountStatus]

    var body: some View {
        let on = accounts.filter { model.browserSyncOn(peer, $0) == true }.count
        let pending = model.managingOp(on: peer).map { if case .browserSync(nil, _) = $0 { true } else { false } } == true
        VStack(alignment: .leading, spacing: 8) {
            if accounts.isEmpty {
                title(pending: false)
            } else {
                Toggle(isOn: Binding(get: { on == accounts.count }, set: { v in
                    if v != (on == accounts.count) { model.manage(.browserSync(account: nil, on: v), on: peer) }
                })) {
                    title(pending: pending)
                }
                .toggleStyle(.roomy)
                .disabled(model.manageBlocked(peer) != nil)
                .accessibilityHint(model.manageBlocked(peer) ?? "请电脑把能存到云端的账号一起打开或关掉")
            }
            Text(Texts.browsersSyncAbout(on: on, of: accounts.count))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .font(.callout)
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }

    private func title(pending: Bool) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "icloud").foregroundStyle(.secondary).cappedSize()
            Text(Texts.browserSyncTitle)
            if pending { ProgressView().controlSize(.small) }
        }
    }
}

/// 一种工具的账号：标题和一块底色，里面一个账号一行（和会话用量页的分组一样）
private struct BrowsersGroup: View {
    let peer: Peer
    let tool: String
    let accounts: [AccountStatus]
    let now: Double

    var body: some View {
        if !accounts.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text(Texts.toolName(tool))
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                VStack(spacing: 0) {
                    ForEach(Array(accounts.enumerated()), id: \.element.id) { i, a in
                        if i > 0 { Divider().padding(.leading, BrowsersRow.inset + BrowsersRow.lead) }
                        if let b = a.browser { BrowsersRow(peer: peer, account: a, browser: b, now: now) }
                    }
                }
                .padding(.vertical, 4)
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
        }
    }
}

/// 一个账号一行：头像和名字（点了推进它的账号页）、网站看到的是什么样的电脑（还没准备好的说差哪一步）、上次备份，右边是「更多」；下面一排是
/// 「机型和系统…」和「自动同步」的开关（没有独立浏览器、存不了云端的没有）
private struct BrowsersRow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    let account: AccountStatus
    let browser: AccountBrowser
    let now: Double
    static let inset: CGFloat = 14
    /// 头像和它右边的空：下面一排、分隔线从名字的位置开始
    static let lead: CGFloat = 42

    var body: some View {
        let a = account, b = browser
        let blocked = model.manageBlocked(peer)
        let op = model.managingOp(on: peer)
        let picks = b.pick != nil && model.status(peer)?.macs != nil
        let menu = BrowserMenu(peer: peer, account: a, browser: b, now: now, blocked: blocked, working: BrowserSection.working(op, account: a.id), inPage: true)
        // 字大到一行只有几个字时，「更多」也放到下面
        let below = size.isAccessibilitySize
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 8) {
                NavigationLink(value: AccountRef(pid: peer.pid, id: a.id)) { about }
                    .buttonStyle(.plain)
                    .accessibilityHint("打开这个账号")
                if !below { menu }
            }
            if picks || b.sync != nil || below {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 0) {
                        if picks { pickButton(blocked).fixedSize() }
                        Spacer(minLength: 8)
                        syncToggle(blocked).fixedSize()
                        if below { menu.fixedSize().padding(.leading, 8) }
                    }
                    VStack(alignment: .leading, spacing: 10) {
                        if picks { pickButton(blocked) }
                        ViewThatFits(in: .horizontal) {
                            syncToggle(blocked).fixedSize()
                            syncToggle(blocked)
                        }
                        if below { menu }
                    }
                }
                .padding(.leading, below ? 0 : Self.lead)
            }
        }
        .padding(.horizontal, Self.inset)
        .padding(.vertical, 10)
        .accessibilityElement(children: .contain)
    }

    private var about: some View {
        let a = account, b = browser
        // 还没准备好、也没打开过的：说差哪一步，不说网站看到的是什么样的电脑
        let waiting = b.id == nil ? b.need : nil
        return HStack(alignment: .top, spacing: 12) {
            AccountAvatar(account: a, size: 30)
            VStack(alignment: .leading, spacing: 3) {
                Text(Texts.nonEmpty(a.name) ?? "账号").font(.body.weight(.medium)).oneLine()
                Text(waiting.map(Texts.browserNeed) ?? Texts.browserComputer(b))
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
                if waiting == nil {
                    Text(Texts.browsersNote(b, team: a.team, now: now))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
        }
        .multilineTextAlignment(.leading)
        .contentShape(Rectangle())
    }

    private func pickButton(_ blocked: String?) -> some View {
        ManageAction(title: Texts.browserPick, busyTitle: Texts.browserSwitching, systemImage: "laptopcomputer", busy: false, blocked: blocked,
                     hint: "给这个账号的浏览器选一款 Mac 和一版 macOS") {
            model.browserPickFor = BrowserPickTarget(peer: peer, account: account.id)
        }
    }

    @ViewBuilder
    private func syncToggle(_ blocked: String?) -> some View {
        if let on = model.browserSyncOn(peer, account) {
            Toggle(isOn: Binding(get: { on }, set: { v in
                if v != on { model.manage(.browserSync(account: account.id, on: v), on: peer) }
            })) {
                Text("自动同步").font(.callout).foregroundStyle(.secondary)
            }
            .disabled(blocked != nil)
            .accessibilityHint(blocked ?? Texts.browserSyncHelp)
        }
    }
}
