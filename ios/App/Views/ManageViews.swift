import CcaRemoteKit
import SwiftUI

// 远程管理（docs/dev/launch.md「远程管理」）：那台电脑让这台手机管理它时（电脑上的 cca App「远程会话」页的「允许远程管理」），手机上
// 请电脑马上刷新用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、恢复默认别名、调整顺序、重置额度、备份和同步账号的浏览器……都在电脑上运行 cca 的同一条命令（Mac App 里点的那几样），
// 要先同意的（重置额度）照电脑上的 cca 问的那几句在手机上问；结果在底下的提示里说（AppModel.manage）

/// 一节标题右边的一个操作（Mac App 的 SectionAction：刷新用量、刷新折合金额；一行信息右边的「重置额度…」也是它）：电脑正在做这一样时
/// 写「…中」、转圈；请不了（电脑离线、没回应、正在做上一样）时灰着，读屏说为什么。compact：只画图标（标题那一行放不下时）
struct ManageAction: View {
    let title: String
    let busyTitle: String
    let systemImage: String
    let busy: Bool
    let blocked: String?
    var hint: String?
    var compact = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 4) {
                if busy {
                    ProgressView().controlSize(.mini)
                } else {
                    Image(systemName: systemImage)
                }
                if !compact { Text(busy ? busyTitle : title).lineLimit(1) }
            }
            .font(.caption.weight(.medium))
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .controlSize(.small)
        .disabled(busy || blocked != nil)
        .accessibilityLabel(busy ? busyTitle : title)
        .accessibilityHint(blocked ?? hint ?? "")
    }
}

/// 一台电脑的标题右边的「⋯」（那台电脑让这台手机远程管理时才有：总览、远程会话两页）：刷新用量（这台电脑上这台手机看得到的账号）、
/// 统计折合金额、调整顺序（总览上正在看的这个工具的账号）、恢复默认别名（Team 给了别名的账号都改回 Team 给的：Mac App「共享与同步」的
/// 那一项；有 Team 给了别名的账号才有）、打开 / 关闭远程会话、打开 / 关掉状态栏里的本次金额、上下文和额度（Mac App 设置里「状态栏」的
/// 那一项）、Codex 自动审查的等效模型（同上，子菜单里挑）、判别器（多账号协作的偏好表：那台电脑上的 cca 能开协作时）、模型检测的阈值（设置里「模型检测」那几项：每种工具一个子菜单）、会话限制、并行评审；总览上最下面是「所有账号的浏览器」（Mac App 侧栏的「浏览器」：
/// 推进去一页，BrowsersView）。现在请不了时各项灰着（打开一页的那一项除外），最上面一行说为什么；电脑正在做一样时「⋯」换成转圈
struct MachineMenu: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    /// 调整哪个工具的账号的顺序（总览上正在看的那个）；nil 是不在总览上：不放这一项和「所有账号的浏览器」
    var reorderTool: String?

    var body: some View {
        let blocked = model.manageBlocked(peer)
        let st = model.status(peer)
        let running = model.managingOp(on: peer)
        let fpTools = Self.thresholdTools(st)
        Menu {
            if let blocked { Text(blocked) }
            Section {
                Button { model.manage(.usage(tool: nil, account: nil), on: peer) } label: {
                    Label("刷新用量", systemImage: "arrow.clockwise")
                }
                Button { model.manage(.cost, on: peer) } label: {
                    Label("统计折合金额", systemImage: "dollarsign.circle")
                }
                if let tool = reorderTool, Self.canReorder(st, tool: tool) {
                    Button { model.reorderFor = ReorderTarget(peer: peer, tool: tool) } label: {
                        Label("调整 \(Texts.toolName(tool)) 账号的顺序…", systemImage: "arrow.up.arrow.down")
                    }
                }
                if Self.canResetAliases(st) {
                    Button { model.resetAllAliases(on: peer) } label: {
                        Label { Text("恢复默认别名…"); Text("Team 给了别名的账号都改回 Team 给的") } icon: { Image(systemName: "arrow.uturn.backward") }
                    }
                }
                if let on = st?.remoteOn {
                    Button { model.manage(.remote(on: !on), on: peer) } label: {
                        Label(on ? "关闭远程会话" : "打开远程会话", systemImage: on ? "pause.circle" : "play.circle")
                    }
                }
                if let on = st?.inlineOn {
                    // Mac App「远程会话」页的「终端里启动的会话也用普通屏幕」
                    Button { model.manage(.inline(on: !on), on: peer) } label: {
                        Label { Text(on ? "终端里启动的会话照工具自己的设置" : "终端里启动的会话也用普通屏幕"); Text("之后启动的会话；远程启动的总是用普通屏幕") } icon: {
                            Image(systemName: on ? "rectangle.inset.filled" : "text.alignleft")
                        }
                    }
                }
                if let on = st?.lanOn {
                    // Mac App「远程会话」页的「局域网直连」
                    Button { model.manage(.lan(on: !on), on: peer) } label: {
                        Label { Text(on ? "关闭局域网直连" : "打开局域网直连"); Text("同一网络里直接连到这台电脑，不经服务器中转") } icon: {
                            Image(systemName: on ? "wifi.slash" : "wifi")
                        }
                    }
                }
                if let on = st?.costLine {
                    Button { model.manage(.costLine(on: !on), on: peer) } label: {
                        Label { Text(on ? "关掉状态栏里的本次金额、上下文和额度" : "在状态栏里显示本次金额、上下文和额度"); Text("之后启动的会话；自己设置过状态栏的工具不加") } icon: {
                            Image(systemName: on ? "eye.slash" : "eye")
                        }
                    }
                }
                if let review = st?.costReview {
                    Menu {
                        Picker(Texts.costReviewLabel, selection: Binding(get: { review.pricedAs }, set: { m in
                            if m != review.pricedAs { model.manage(.costReview(model: m), on: peer) }
                        })) {
                            ForEach(review.choices) { c in
                                Text(Texts.costReviewChoice(c, default: review.defaultModel)).tag(c.id)
                            }
                        }
                    } label: {
                        Label { Text(Texts.costReviewLabel); Text(Texts.costReviewNow(review)) } icon: { Image(systemName: "equal.circle") }
                    }
                }
                if model.canOpenRoute(peer) {
                    // 多账号协作的判别器（Mac App「协作」一节的「判别器…」）：看、改每一类活的偏好表
                    Button { model.openRoute(on: peer) } label: {
                        Label { Text("判别器…"); Text("派活时建议用哪个工具、哪个模型") } icon: { Image(systemName: "arrow.triangle.branch") }
                    }
                }
                if let fp = st?.fpThreshold, !fpTools.isEmpty {
                    // 模型检测的阈值（Mac App 设置里的「模型检测」）：这台手机看得到账号的那几种工具各一项，选了就请电脑改（cca fingerprint threshold）
                    Menu {
                        ForEach(fpTools, id: \.self) { t in
                            let now = fp.percent(t)
                            Picker(Texts.fingerprintThresholdLabel(t), selection: Binding(get: { now }, set: { p in
                                if p != now { model.manage(.fpThreshold(tool: t, percent: p), on: peer) }
                            })) {
                                ForEach(fp.options(current: now), id: \.self) { p in
                                    Text(Texts.fingerprintThresholdChoice(p, default: fp.defaultValue)).tag(p)
                                }
                            }
                            .pickerStyle(.menu)
                        }
                    } label: {
                        Label { Text("模型检测的阈值"); Text(Texts.fingerprintThresholdNow(fp, tools: fpTools)) } icon: {
                            Image(systemName: "gauge.with.dots.needle.50percent")
                        }
                    }
                }
                if let lim = st?.sessionLimits {
                    // 官方账号的会话限制（Mac App 设置里的「会话限制」）：Claude 的、ChatGPT 和 Gemini 的各一组，每一项一个选择，选了就请电脑改
                    // （cca session-limits）；4.1.18 及以前的 cca 三种账号是一组，没有组名
                    Menu {
                        ForEach(lim.groups, id: \.who) { g in
                            if let who = Texts.sessionLimitWho(g.who) {
                                Section(who) { limitPickers(lim, g.keys) }
                            } else {
                                limitPickers(lim, g.keys)
                            }
                        }
                    } label: {
                        Label { Text("会话限制"); Text(Texts.sessionLimitsNow(lim)) } icon: { Image(systemName: "hourglass") }
                    }
                }
                if let rs = st?.riskSettings {
                    // 账号风控的设置（Mac App 设置里的「账号风控」）：检测哪几种工具的账号、启动前检不检查、三项时间间隔
                    Menu {
                        ForEach(rs.watchable, id: \.self) { t in
                            Toggle(Texts.riskWatchLabel(t), isOn: Binding(get: { rs.watches(t) }, set: { v in
                                if v != rs.watches(t) { model.manage(.riskWatch(tool: t, on: v), on: peer) }
                            }))
                        }
                        Toggle(isOn: Binding(get: { rs.intercept.value }, set: { v in
                            if v != rs.intercept.value { model.manage(.riskIntercept(on: v), on: peer) }
                        })) {
                            Text(Texts.riskInterceptLabel)
                            Text(rs.intercept.value ? "发现风险先问你" : "有风险也不再提醒")
                        }
                        ForEach(rs.shown, id: \.self) { k in
                            if let item = rs.items[k] {
                                Picker(Texts.riskKnobLabel(k), selection: Binding(get: { item.value }, set: { n in
                                    if n != item.value { model.manage(.riskKnob(key: k, value: n), on: peer) }
                                })) {
                                    ForEach(item.options(current: item.value), id: \.self) { n in
                                        Text(Texts.riskKnobChoice(k, n, default: item.defaultValue)).tag(n)
                                    }
                                }
                                .pickerStyle(.menu)
                            }
                        }
                        if rs.isCustom {
                            Button("全部恢复默认") { model.manage(.riskDefault, on: peer) }
                        }
                    } label: {
                        Label { Text("账号风控设置"); Text(Texts.riskSettingsNow(rs)) } icon: { Image(systemName: "shield.lefthalf.filled") }
                    }
                }
                if let st, ReviewerMenu.offered(st) {
                    // 并行评审请哪个账号、用什么模型（Mac App 设置里的「并行评审」）：评审导图顶上的「更换」也是它。三种工具的会话各选一份的（新版的
                    // cca）下面一行说哪几种开着，旧版的说现在请的谁
                    Menu {
                        ReviewerMenu(peer: peer, host: st)
                    } label: {
                        Label {
                            Text("并行评审")
                            Text(st.reviewers.isEmpty ? Texts.reviewerNow(st.reviewer ?? .off, accounts: st.accounts, knobs: st.reviewerKnobs)
                                : Texts.reviewerSummary(st.reviewers))
                        } icon: {
                            Image(systemName: "checkmark.circle")
                        }
                    }
                }
            }
            .disabled(blocked != nil)
            if reorderTool != nil, (model.canOpenBrowsers(peer) || model.canOpenRisk(peer) || model.canOpenCemetery(peer)) {
                // 只是打开一页：电脑暂时请不了时也看得到
                Section {
                    if model.canOpenRisk(peer) {
                        Button { model.openRisk(on: peer) } label: {
                            Label { Text(Texts.riskTitle); Text("风险评分、账号关联、封号记录") } icon: { Image(systemName: "shield.lefthalf.filled") }
                        }
                    }
                    if model.canOpenCemetery(peer) {
                        Button { model.openCemetery(on: peer) } label: {
                            Label { Text(Texts.cemeteryTitle); Text("账号用了多久、哪些被封了") } icon: { Image(systemName: "archivebox") }
                        }
                    }
                    if model.canOpenBrowsers(peer) {
                        Button { model.openBrowsers(on: peer) } label: {
                            Label { Text(Texts.browsersTitle); Text("机型、系统和云端同步") } icon: { Image(systemName: "list.bullet.rectangle") }
                        }
                    }
                }
            }
        } label: {
            Group {
                if running != nil {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: "ellipsis.circle")
                }
            }
            .font(.body)
            .frame(minWidth: 32, minHeight: 32)
            .contentShape(Rectangle())
        }
        .accessibilityLabel("管理「\(peer.name)」")
        .accessibilityValue(running.map { "正在" + Texts.manageWhat($0) } ?? "")
    }

    /// 菜单里给哪几种工具改模型检测的阈值：这台手机看得到账号的（照 cca 的工具先后）
    static func thresholdTools(_ st: HostStatus?) -> [String] {
        AccountShelf.knownTools.filter { t in st?.accounts.contains { $0.tool == t } == true }
    }

    /// 能不能一起恢复默认别名：这台电脑上有 Team 给了别名的账号（那台电脑让这台手机远程管理时才给 team_aliases；旧版的 cca 不给：没有这一项）
    static func canResetAliases(_ st: HostStatus?) -> Bool {
        st?.accounts.contains { !$0.teamAliases.isEmpty } == true
    }

    /// 能不能调整顺序：这个工具在这台电脑上有两个以上的账号，账号都放上来了（有没放上来的，排出来的不是全部：电脑会说账号变过了）
    static func canReorder(_ st: HostStatus?, tool: String) -> Bool {
        guard let st, !st.off, st.more == 0 else { return false }
        return st.accounts.filter { $0.tool == tool }.count >= 2
    }

    /// 会话限制的一组：每一项一个选择，选了就请电脑改
    private func limitPickers(_ lim: HostSessionLimits, _ keys: [String]) -> some View {
        ForEach(keys, id: \.self) { k in
            if let item = lim.items[k] {
                Picker(Texts.sessionLimitLabel(k, window: item.window), selection: Binding(get: { item.value }, set: { n in
                    if n != item.value { model.manage(.sessionLimit(key: k, value: n), on: peer) }
                })) {
                    ForEach(item.options(current: item.value), id: \.self) { n in
                        Text(Texts.sessionLimitChoice(k, n, default: item.defaultValue)).tag(n)
                    }
                }
                .pickerStyle(.menu)
            }
        }
    }
}

/// 「调整顺序」（Mac App 侧栏里上下拖动账号，cca reorder）：一台电脑上一个工具的账号（这台手机看得到的那几个；订阅的账号在前、第三方 API
/// 在后，和 Mac App 一样各组里拖），点右上角的 ✓（读屏念「完成」）请电脑照这个先后写进账号表（这台手机看不到的账号不动）。总览和各页的先后都照账号表；
/// 端口、路由器、头像的颜色不变
struct ReorderSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let target: ReorderTarget
    @State private var official: [AccountStatus] = []
    @State private var api: [AccountStatus] = []
    @State private var original: [String] = []

    var body: some View {
        NavigationStack {
            List {
                if !official.isEmpty {
                    Section {
                        ForEach(official) { row($0) }
                            .onMove { official.move(fromOffsets: $0, toOffset: $1) }
                    } header: {
                        Text(Texts.toolName(target.tool))
                    }
                }
                if !api.isEmpty {
                    Section {
                        ForEach(api) { row($0) }
                            .onMove { api.move(fromOffsets: $0, toOffset: $1) }
                    } header: {
                        Text("第三方 API")
                    }
                }
                Section {
                } footer: {
                    Text("拖动右边的把手调整先后，点右上角的 ✓ 后「\(target.peer.name)」上的 cca 按这个顺序保存（和在电脑上拖动一样；端口、路由器、头像的颜色都不变）。"
                         + (model.manageBlocked(target.peer).map { "\n" + $0 } ?? ""))
                }
            }
            .environment(\.editMode, .constant(.active))
            .navigationTitle("调整顺序")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                // 系统的取消（✕）、确认（✓）；读屏照旧念「取消」「完成」
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() }
                        .accessibilityLabel("取消")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .confirm) {
                        model.manage(.reorder(tool: target.tool, order: (official + api).map(\.id)), on: target.peer)
                        dismiss()
                    }
                    .accessibilityLabel("完成")
                    .disabled((official + api).map(\.id) == original || model.manageBlocked(target.peer) != nil)
                }
            }
        }
        .onAppear {
            guard original.isEmpty else { return }
            let mine = model.status(target.peer)?.accounts.filter { $0.tool == target.tool } ?? []
            official = mine.filter { !$0.isAPI }
            api = mine.filter(\.isAPI)
            original = mine.map(\.id)
        }
    }

    private func row(_ a: AccountStatus) -> some View {
        HStack(spacing: 12) {
            AccountAvatar(account: a, size: 30)
            Text(Texts.nonEmpty(a.name) ?? "账号").lineLimit(1)
            Spacer(minLength: 6)
            if a.isAPI {
                if let m = a.model { Text(m).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
            } else if !a.plan.isEmpty {
                PlanBadge(plan: a.plan, tier: a.tier)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// 「机型和系统」（账号页「浏览器」一节的「更多」里；Mac App 的同一项由 cca 分两页问，cca browser config set）：给这个账号的浏览器选一款 Mac、一版
/// macOS，网站看到的就是它；第一项是电脑自己的真实硬件（过验证，电脑读得出时才有），选它不选系统。换了机型，现在的系统这一款装不上的换成它装得上的
/// 最新一版。点右上角的 ✓（读屏念「完成」）请电脑换：电脑上的 cca 先问一遍（换成什么样、哪几台跟着换），在这里同意了才换
struct BrowserPickSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let target: BrowserPickTarget
    @State private var mac: String?
    @State private var system: String?
    @State private var ready = false

    private var account: AccountStatus? { model.status(target.peer)?.accounts.first { $0.id == target.account } }

    var body: some View {
        let macs = model.status(target.peer)?.macs, pick = account?.browser?.pick
        let blocked = model.manageBlocked(target.peer)
        NavigationStack {
            Form {
                if let macs, let pick {
                    Section {
                        Picker(Texts.browserPickModel, selection: Binding(get: { mac }, set: { m in
                            mac = m
                            system = macs.system(for: m, now: system ?? pick.os)
                        })) {
                            if mac == nil { Text("选一款").tag(String?.none) }
                            if macs.host != nil { Text(Texts.browserPickHost).tag(String?.some(HostMacs.hostID)) }
                            ForEach(macs.models) { Text($0.name).tag(String?.some($0.id)) }
                        }
                        .pickerStyle(.navigationLink)
                        // 真实硬件的系统就是电脑自己的：不选
                        if mac != HostMacs.hostID {
                            Picker(Texts.browserPickSystem, selection: $system) {
                                ForEach(macs.systems(for: mac), id: \.self) { Text("macOS \($0)").tag(String?.some($0)) }
                            }
                            .pickerStyle(.navigationLink)
                            .disabled(mac == nil)
                        }
                    } header: {
                        if let name = account.flatMap({ Texts.nonEmpty($0.name) }) { Text("「\(name)」的浏览器").textCase(nil) }
                    } footer: {
                        Text(Texts.browserPickNote(pick, machine: target.peer.name, team: account?.team, host: macs.host) + (blocked.map { "\n" + $0 } ?? ""))
                    }
                } else {
                    // 开着这一页的时候电脑换了样子（这个账号换成了用 Google Chrome、没有了）
                    Text(Texts.manageFailure(.browserPick(account: target.account, model: "", os: "", granted: false), code: "browser_config_none", text: ""))
                        .font(.callout).foregroundStyle(.secondary)
                }
            }
            .navigationTitle(Texts.browserPickTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() }
                        .accessibilityLabel("取消")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .confirm) {
                        // 真实硬件不带系统
                        guard let mac, let os = mac == HostMacs.hostID ? "" : system else { return }
                        model.manage(.browserPick(account: target.account, model: mac, os: os, granted: false), on: target.peer)
                        dismiss()
                    }
                    .accessibilityLabel("完成")
                    .disabled(blocked != nil || !changed(from: pick))
                }
            }
        }
        .onAppear {
            // 从现在的那一个改起；现在的不在能选的里面（旧的、还没定下来）时先不选
            guard !ready, let macs, let pick else { return }
            ready = true
            let listed = (pick.model == HostMacs.hostID && macs.host != nil) || macs.models.contains { $0.id == pick.model }
            mac = listed ? pick.model : nil
            system = macs.system(for: mac, now: pick.os)
        }
    }

    /// 选好了、和现在的不一样（真实硬件不带系统：机型一样就是一样）
    private func changed(from pick: AccountBrowser.Pick?) -> Bool {
        guard let mac, let pick else { return false }
        if mac == HostMacs.hostID { return mac != pick.model }
        return system != nil && (mac != pick.model || system != pick.os)
    }
}
