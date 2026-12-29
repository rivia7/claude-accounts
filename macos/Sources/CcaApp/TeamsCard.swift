import SwiftUI

/// 按 Team 筛选账号的菜单：侧栏、总览、菜单栏面板各放一个，改的是同一个选择（`AppModel.teamFilter`）。只在加入了 Team 时放出来；
/// 只管显示，账号表、启动器、排序都不跟着变。
struct TeamFilterMenu: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker(selection: Binding(get: { model.activeTeamFilter }, set: { model.teamFilter = $0 })) {
            ForEach(model.teamFilterOptions, id: \.self) { f in
                Text(model.teamFilterTitle(f)).tag(f)
            }
        } label: {
            Text("按 Team 筛选")
        }
        .pickerStyle(.menu)
        .labelsHidden()
        .fixedSize()
        .help("只显示这个 Team 给的账号（只管显示：账号表和启动器不变）")
        .accessibilityLabel("按 Team 筛选账号")
    }
}

/// 「Team」（PROTOCOL 4.14）：这台设备在的 Team 一个一张卡片（`TeamBlock`：状态、给了它几个账号；管理员的展开是设备——发邀请、定它能用哪些账号、
/// 移除——和各个账号走哪个节点），最后一张是加入、新建。状态、设备、账号都照 cca 给的（`config.teams`、`team devices --json`），
/// 不在界面里重算；加入是提问会话，退出、移除由 cca 先问同意（对话框里的话是 cca 给的）。管所有 Team 的操作（同步配置、恢复默认别名）在页标题右边
struct TeamsCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            ForEach(model.teams) { TeamBlock(team: $0) }
            Card("加入或新建 Team", systemImage: "person.3") {
                VStack(alignment: .leading, spacing: 14) {
                    Text("一个 Team 是一组设备和一份共享配置（有哪些账号、各走哪个节点），由管理员的设备维护，保存在这个 Team 的同步服务器上。管理员给每台设备发送邀请链接，并决定它能用哪些账号；加入后这些账号会自动加入账号表，出口节点由管理员固定。服务器上只保存密文。自己的几台设备也可以建一个 Team，经它同步自己的账号。")
                        .font(.callout).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    GlassRow {
                        SectionAction("粘贴邀请链接…", systemImage: "link", prominent: model.teams.isEmpty) { model.joinTeam() }
                            .help("管理员给这台设备发的邀请链接，贴到这里加入（一个邀请只能加入一台设备）")
                        SectionAction("新建 Team…", systemImage: "plus") { model.newTeam() }
                            .help("在这台 Mac 上创建一个 Team，这台 Mac 就是管理员（根密钥只保存在这台 Mac 上）。创建后部署同步服务器，再邀请其他设备")
                    }
                    .disabled(model.flow != nil || model.teamBusy)
                    Text("新建的 Team 要先部署它的同步服务器（经 SSH 装到你自己的 Linux 服务器上；没有服务器的，在终端里运行 cca team hosted 部署到托管平台）。一台服务器上可以装几个 Team，各是一个服务。")
                        .font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }
}

/// 一个 Team 一张卡片，和别的卡片一个样子（中性的底，颜色只在身份牌上）：标题是它的身份，右边是管它的操作；下面是状态、给了这台设备几个账号、
/// 浏览器服务；管理员的能展开「设备和账号」
private struct TeamBlock: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry

    private var expanded: Bool { model.teamExpanded.contains(team.id) }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                TeamIdentity(team: team)
                Spacer(minLength: 8)
                GlassRow { actions }
            }
            VStack(alignment: .leading, spacing: 8) {
                InfoRow(Text(Texts.teamState(team)), systemImage: Self.symbol(team.state), tint: Self.tint(team.state)) { EmptyView() }
                if let u = team.serverUpdate {
                    // 服务器比这一版 cca 要的旧（cca 同步时问到的）：建 Team 的设备就地更新，别的设备只说一声
                    InfoRow(Text(Texts.teamServerUpdate(team, u)), systemImage: "arrow.up.circle", tint: .orange) {
                        if team.isOwner {
                            RowAction("更新服务器…", systemImage: "server.rack") { model.deployTeam(team) }
                                .disabled(model.flow != nil || model.teamBusy)
                                .help("经 SSH 照上次部署的那台更新这个 Team 的同步服务器：数据、端口、证书都不变，更新时它停几秒")
                        }
                    }
                }
                InfoRow(Text(Texts.teamSummary(team)), systemImage: "person.crop.circle") { EmptyView() }
                if let entries = Texts.teamEntries(team) {
                    // 入口（服务器之外的地址）：有几个、这台 Mac 现在经哪条路连服务器
                    InfoRow(Text(entries), systemImage: "arrow.triangle.branch") { EmptyView() }
                }
                TeamBrowserRow(team: team)
            }
            if expanded {
                Divider()
                TeamAdminSection(team: team)
            }
        }
        .cardSurface()
    }

    /// 标题右边的操作（和一节标题上的一样是 SectionAction）：平时用的两个放出来，别的在「更多」里
    @ViewBuilder
    private var actions: some View {
        if team.isAdmin, team.state != .local {
            SectionAction(expanded ? "收起" : "设备和账号", systemImage: expanded ? "chevron.up" : "person.2.badge.gearshape") {
                model.toggleTeam(team)
            }
            .help("这个 Team 里的设备（发邀请、定它能用哪些账号、移除）和各个账号走哪个节点")
        }
        if team.isOwner, team.state == .local {
            SectionAction("部署到我的服务器…", systemImage: "server.rack") { model.deployTeam(team) }
                .disabled(model.flow != nil || model.teamBusy)
                .help("经 SSH 把这个 Team 的同步服务器安装到你自己的 Linux 服务器上（root 登录；有 Docker 时用 Docker，否则用 systemd），安装后自动连接")
        }
        Menu {
            if team.isOwner, team.state != .local {
                Button("更新服务器、迁移到其他服务器…") { model.deployTeam(team) }
                Divider()
            }
            if team.isAdmin, model.teamConfigAvailable {
                Button("导出配置…") { model.exportTeamConfig(team) }
                Button("导入配置…") { model.importTeamConfig(team) }
                Button("在终端里修改配置…") { model.editTeamConfig(team) }
                Divider()
            }
            if !model.browserPlans.isEmpty, team.isAdmin || team.browserPlan != nil {
                if team.isAdmin {
                    Button(model.teamUpgradeAvailable ? "升级、续费…" : "输入激活码…") { model.upgradeTeam(team) }
                }
                Button("浏览器服务各档对照") { model.browserPlansShown = team.id }
                Divider()
            }
            if team.entries != nil, !team.isOwner {
                // 这台 Mac 连不上服务器、手里的配置里又还没有入口时：填管理员告诉的入口地址（建 Team 的设备加入口时自己就记下了）
                Button("手动添加入口地址…") { model.useTeamEntry(team) }
                Divider()
            }
            Button(team.isOwner ? "删除这个 Team…" : "退出这个 Team…", role: .destructive) { model.leaveTeam(team) }
        } label: {
            Label("更多", systemImage: "ellipsis.circle")
        }
        .glassMenu()
        .disabled(model.flow != nil || model.teamBusy)
        .help(team.isOwner ? "删除：如果部署过同步服务器，会先经 SSH 卸载它；这台设备上的根密钥会一并删除，之后没有人能再管理这个 Team（会先确认）"
              : "退出：这个 Team 分配的账号会移出账号表，登录状态保留（会先确认）")
    }

    static func symbol(_ s: TeamState) -> String {
        switch s {
        case .ok: return "checkmark.circle"
        case .pending, .local: return "clock"
        default: return "exclamationmark.triangle"
        }
    }

    static func tint(_ s: TeamState) -> Color? {
        switch s {
        case .ok: return .green
        case .pending, .local: return nil
        default: return .orange
        }
    }
}

/// 一个 Team 的身份（它那张卡片的标题）：牌子、名字，下面一句是哪一档、这台设备在里面是什么。颜色只在牌子上（像账号的头像），字都是中性的
struct TeamIdentity: View {
    let team: TeamEntry

    var body: some View {
        HStack(spacing: 12) {
            TierSeal(tier: team.liveTier)
            VStack(alignment: .leading, spacing: 1) {
                Text(nonEmpty(team.name) ?? String(team.id.prefix(8))).font(.title3.weight(.semibold)).textSelection(.enabled)
                HStack(spacing: 5) {
                    if let p = team.browserPlan, p.activated {
                        Text(p.expired ? "\(p.label) 到期了" : p.label).fontWeight(.medium)
                            .foregroundStyle(p.expired ? Color.orange : Color.primary)
                            .help(Texts.browserPlanName(p.label)).accessibilityLabel(Texts.browserPlanName(p.label) + (p.expired ? "，到期了" : ""))
                    } else {
                        Text("浏览器服务没激活").foregroundStyle(.secondary)
                    }
                    Text("· " + Texts.teamStanding(owner: team.isOwner, admin: team.isAdmin)).foregroundStyle(.secondary)
                }
                .font(.callout)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// 「按 Team 筛选」前面的图标：筛着一个 Team 时是它的牌子
struct TeamFilterIcon: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if case .team(let id) = model.activeTeamFilter, let t = model.teams.first(where: { $0.id == id }) {
            TierSeal(tier: t.liveTier, size: 17)
        } else {
            Image(systemName: "person.3").font(.callout).foregroundStyle(.plainSecondary)
        }
    }
}

/// 账号、会话、配对的电脑旁边说是哪个 Team 的：小牌子加 Team 的名字，不写档位的字（不然和账号自己的套餐「Max」分不清）
struct TeamTag: View {
    let team: TeamEntry

    var body: some View {
        HStack(spacing: 5) {
            TierSeal(tier: team.liveTier, size: 13)
            Text(nonEmpty(team.name) ?? String(team.id.prefix(8))).foregroundStyle(.secondary)
        }
        .font(.caption.weight(.medium))
        .lineLimit(1)
        .padding(.leading, 5).padding(.trailing, 8).padding(.vertical, 3)
        .background(Capsule().fill(.quaternary.opacity(0.7)))
        .help(Texts.teamTagHelp(team))
        .accessibilityElement(children: .combine)
    }
}

/// 一个 Team 的浏览器服务（`config.teams[].browser_plan`，PROTOCOL 4.14；哪一档在名字旁边的徽章上）：几个账号用独立浏览器、付费的什么时候到期。
/// 管理员的展开是各个账号和给它们定的配置，没激活、到期了时是「激活」「续上…」；成员的只说一声。「升级、续费…」「各档对照」在「更多」里（对照从这一行弹出来）
private struct TeamBrowserRow: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry

    var body: some View {
        let plan = team.browserPlan
        let open = model.teamBrowserOpen.contains(team.id)
        if plan != nil || (team.isAdmin && !model.browserPlans.isEmpty) {
            InfoRow(Text(Texts.teamBrowser(plan, now: Date().timeIntervalSince1970)), systemImage: "globe", tint: plan?.expired == true ? .orange : nil) {
                if team.isAdmin {
                    if plan?.live == true {
                        RowAction(open ? "收起" : "账号和配置", systemImage: open ? "chevron.up" : "list.bullet.rectangle") { model.toggleTeamBrowser(team) }
                            .help("哪些账号用独立浏览器、网站看到的是什么样的电脑")
                    } else {
                        RowAction(plan?.activated == true ? "续上…" : "激活", systemImage: "key.horizontal") { model.activateTeam(team) }
                            .disabled(model.flow != nil || model.teamBusy)
                            .help(plan?.activated == true ? "付款续上，或者输入激活码；在别的设备上续过的，会直接换上" : "马上开通免费版，不用注册；要更多名额的，在「更多」里升级")
                    }
                }
            }
            .popover(isPresented: Binding(get: { model.browserPlansShown == team.id },
                                          set: { if !$0, model.browserPlansShown == team.id { model.browserPlansShown = nil } }), arrowEdge: .bottom) {
                BrowserPlansTable(plans: model.browserPlans, current: plan?.activated == true ? plan?.plan : nil).padding(18)
            }
            if open, team.isAdmin, let plan, plan.live { TeamBrowserAccounts(team: team, plan: plan) }
        }
    }
}

/// 浏览器服务的各档对照：一档一列，现在的那一档标出来。数字都是 cca 给的（`config.browser_plans`）
struct BrowserPlansTable: View {
    let plans: [BrowserPlan]
    /// 这个 Team 现在是哪一档；没激活是 nil
    var current: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("浏览器服务").font(.headline)
            Grid(alignment: .leading, horizontalSpacing: 24, verticalSpacing: 8) {
                GridRow {
                    Text("")
                    ForEach(plans) { p in
                        HStack(spacing: 5) {
                            TierMark(tier: p.tier, size: 11)
                            Text(p.label).fontWeight(.semibold)
                            if p.id == current { Text("现在").font(.caption).foregroundStyle(.secondary) }
                        }
                    }
                }
                Divider()
                row("独立浏览器") { "\($0.profiles) 个账号" }
                row("云端备份") { Texts.browserCloudCopies($0.vaultVersions) }
                row("换一个账号") { $0.swapHours > 0 ? "等 \($0.swapHours) 小时" : "马上能换" }
                row("怎么激活") { $0.paid ? "付款或激活码" : "不用注册" }
            }
            .font(.callout)
            .monospacedDigit()
        }
        .fixedSize()
    }

    private func row(_ name: String, _ value: @escaping (BrowserPlan) -> String) -> some View {
        GridRow {
            Text(name).foregroundStyle(.secondary)
            ForEach(plans) { Text(value($0)) }
        }
    }
}

/// 管理员展开的「浏览器服务」：用独立浏览器的账号一个一行（网站看到的是什么样的电脑、第几版），操作在每行的「更多」里；标题上是「启用账号」
private struct TeamBrowserAccounts: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let plan: TeamBrowserPlan

    var body: some View {
        let on = model.teamBrowserAccounts(plan.browserProfiles), off = model.teamBrowserAccounts(plan.idleProfiles)
        let busy = model.teamBusy || model.flow != nil
        let now = Date().timeIntervalSince1970
        // 免费版移出的名额要过几个小时才空出来：菜单里说清楚，也不给「换给」（当场换不了）
        let wait = model.browserPlans.first { $0.id == plan.plan }?.swapHours ?? 0
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("用独立浏览器的账号").font(.headline)
                Spacer(minLength: 8)
                if !off.isEmpty {
                    Menu {
                        ForEach(off) { a in Button(Texts.teamAccountItem(a)) { model.setTeamBrowser(team, a, on: true) } }
                    } label: {
                        Label("启用账号", systemImage: "plus")
                    }
                    .glassMenu()
                    .disabled(busy || !plan.hasRoom)
                    .help(plan.hasRoom ? "给一个账号启用独立浏览器，占一个名额" : "名额满了（\(plan.usedProfiles)/\(plan.maxProfiles)）：先移出一个，或者升级")
                }
            }
            if on.isEmpty {
                InfoRow(Text("还没有账号启用"), systemImage: "globe") { EmptyView() }
            }
            ForEach(on) { a in
                let c = plan.config(a)
                InfoRow(Text(Texts.teamAccountItem(a)), systemImage: "laptopcomputer", value: {
                    Text(Texts.teamBrowserConfig(c)).foregroundStyle(c == nil ? .secondary : .primary)
                        .help(Texts.teamBrowserConfigBy(c, now: now) ?? "打开过这个账号的浏览器以后，cca 把它的配置定给 Team")
                }) {
                    Menu {
                        Button("重新生成配置…") { model.newTeamBrowserConfig(team, a) }
                        Button("用这台 Mac 现在的配置") { model.setTeamBrowserConfig(team, a) }
                            .disabled(!model.hasBrowserConfig(a))
                        Divider()
                        if wait == 0, !off.isEmpty {
                            Menu("把名额换给") {
                                ForEach(off) { b in Button(Texts.teamAccountItem(b)) { model.swapTeamBrowser(team, from: a, to: b) } }
                            }
                        }
                        Button(wait > 0 ? "移出（名额 \(wait) 小时后空出来）" : "移出") { model.setTeamBrowser(team, a, on: false) }
                    } label: {
                        Image(systemName: "ellipsis")
                    }
                    .glassMenu(arrow: false)
                    .disabled(busy)
                    .help("换配置、移出")
                    .accessibilityLabel("管理 \(a.email) 的独立浏览器")
                }
            }
            Text("配置跟着 Team 同步：一个账号在每台 Mac 上都像同一台电脑。已经在用自己那一份的 Mac 不会悄悄换，在它的账号页里改。")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.top, 4)
    }
}

/// 管理员展开的那一块：设备（这台在前）、发邀请、账号走哪个节点。问到的是 `team devices --json`（先和服务器对一遍）
private struct TeamAdminSection: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let now = context.date.timeIntervalSince1970
            let snap = model.teamSnapshot(team)
            let loading = model.teamLoading.contains(team.id)
            let accounts = snap?.doc?.accountList ?? []
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    Text(snap?.doc.map { "设备（\($0.devices.filter(\.state.active).count) 台）" } ?? "设备").font(.headline)
                    Spacer(minLength: 8)
                    if loading, snap?.fetchedEpoch == nil {
                        ProgressView().controlSize(.small)
                    } else if let at = snap?.fetchedEpoch {
                        Text(Texts.agoPhrase(now - at) + "查询").font(.caption).foregroundStyle(.secondary).monospacedDigit()
                    }
                    SectionAction(loading ? "刷新中…" : "刷新", systemImage: "arrow.clockwise") { model.refreshTeamDevices(team, manual: true) }
                        .disabled(loading)
                        .help("和服务器对一遍：谁加入了、各台设备的配置是不是最新的")
                }
                if let e = snap?.error {
                    Label(e, systemImage: "exclamationmark.triangle")
                        .font(.callout).foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let doc = snap?.doc {
                    ForEach(doc.devices.filter(\.state.active)) { d in
                        TeamDeviceLine(team: team, device: d, accounts: accounts, now: now)
                    }
                    // 只说没用上就过期了的邀请（和不认得的状态）：退出了的、移除了的不列（3.6.6 起 cca 也不再给）
                    let unused = doc.devices.filter { !$0.state.active && !$0.state.removed }
                    if !unused.isEmpty {
                        Text("已经不在的：" + unused.map { "\($0.label)（\(Texts.teamDeviceDetail($0, accounts: accounts.count, now: now))）" }.joined(separator: "、"))
                            .font(.caption).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    TeamInviteForm(team: team, accounts: accounts)
                    if !accounts.isEmpty {
                        Divider()
                        HStack(spacing: 10) {
                            Text("账号的别名和节点").font(.headline)
                            Spacer(minLength: 8)
                            if let locked = doc.aliasLock {
                                Toggle("锁定别名", isOn: Binding(get: { locked }, set: { model.setTeamAliasLock(team, $0) }))
                                    .neutralSwitch().controlSize(.small)
                                    .disabled(model.teamBusy || model.flow != nil)
                                    .help("锁定后：各设备统一使用这里的别名，自行改过的会恢复，设备上无法修改（不影响这台 Mac 的账号表）")
                            }
                        }
                        ForEach(accounts) { a in
                            TeamAccountLine(team: team, account: a, nodes: doc.nodeChoices(for: a, local: model.state?.config?.nodes ?? []),
                                            locked: doc.aliasLock == true)
                        }
                        Text("改了以后，各台设备下次同步配置时跟着换（每小时自动同步一次，或者在那台设备上点「同步配置」）。加账号在终端里：cca team map，或者 cca team import <Team> --mine 把这台设备上自己的账号一起导进来。")
                            .font(.caption).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    // 信任的转发中转（cca 3.7.11 起才给 mail_forwarders）、收登录邮件的 Gmail（cca 3.8.0 起才给 account_gmail）：只管有邮箱助手的
                    // 账号（teamMailAccounts：cca 3.8.1 起三种工具的都有，以前只有 Claude 的），一个都没有、也没设过时不放
                    let mailAccts = teamMailAccounts(accounts, allTools: model.mailCodeSupported)
                    if let fwd = doc.mailForwarders, !fwd.isEmpty || !mailAccts.isEmpty {
                        Divider()
                        TeamForwardersBlock(team: team, domains: fwd, own: doc.accountForwarders, accounts: mailAccts)
                    }
                    if let gmail = doc.accountGmail, doc.hasTeamGmail || !mailAccts.isEmpty {
                        Divider()
                        TeamGmailBlock(team: team, gmail: gmail, standard: doc.defaultGmail, accounts: mailAccts)
                    }
                    // 登录密码（cca 3.8.9 起才给 login_passwords）：只列登录用密码的那几种账号（login_passwords 里列着的工具），一个都没有时不放
                    if let pws = doc.loginPasswords {
                        let pwAccts = accounts.filter { pws[$0.tool.rawValue] != nil }
                        if !pwAccts.isEmpty {
                            Divider()
                            TeamPasswordBlock(team: team, set: pws, accounts: pwAccts)
                        }
                    }
                    // 登录用的 iPhone（cca 4.1.11 起才给 ios_login）：三种工具的账号都能在手机上登录，同一个邮箱共用一台
                    if let ios = doc.iosLogin, !accounts.isEmpty {
                        Divider()
                        TeamIOSBlock(team: team, ios: ios, accounts: oncePerEmail(accounts))
                    }
                    // 入口（cca 给了 entries 时才有：旧版 cca、用不了入口的 Team 没有这一块）
                    if let entries = doc.entries {
                        Divider()
                        TeamEntriesBlock(team: team, entries: entries, now: now)
                    }
                } else if !loading, snap?.error == nil {
                    Text("尚未查询服务器").font(.callout).foregroundStyle(.secondary)
                }
            }
            .padding(.top, 4)
        }
    }
}

/// 一台设备：名字（管理员起的：一台设备只有这一个名字，服务器上的 cca 对一遍时照它改）、状态、给了它几个账号；右边改它能用哪些账号、
/// 改名字、移除（管理员自己这台、建 Team 的那台、别的管理员不能移除）；建 Team 的设备还能授予、收回管理员身份。「改名…」在这一行下面打开输入框（`AppModel.teamRename`）
private struct TeamDeviceLine: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let device: TeamDevice
    let accounts: [TeamAccount]
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            MachineLine(name: device.label, detail: Texts.teamDeviceDetail(device, accounts: accounts.count, now: now)) {
                if device.me { Tag(text: "这台 Mac") }
                if device.isOwnerDevice { Tag(text: "建 Team 的设备") }
                if device.isAdminDevice { Tag(text: "管理员") }
                if device.problem != nil { Tag(text: "要处理", color: .orange) }
            } trailing: {
                HStack(spacing: 8) {
                    Menu {
                        Toggle("全部账号（以后加进 Team 的也给）", isOn: Binding(get: { device.grantsAll }, set: { model.setTeamGrantAll(team, device, $0) }))
                        if !accounts.isEmpty { Divider() }
                        ForEach(accounts) { a in
                            Toggle("\(Texts.product(a.tool)) · \(a.email)",
                                   isOn: Binding(get: { device.has(a) }, set: { model.setTeamGrant(team, device, a, on: $0, all: accounts) }))
                        }
                    } label: {
                        Label("账号", systemImage: "person.crop.circle.badge.checkmark")
                    }
                    .glassMenu()
                    .help("这台设备能用这个 Team 里的哪些账号：改了马上发布，它下次同步配置时生效")
                    RowAction("改名…", systemImage: "pencil") { model.startTeamRename(team, device) }
                        .disabled(renaming)
                        .help("给这台设备换个名字：加入了的，它在服务器上的名字跟着改")
                    if team.isOwner, !device.me, device.state == .joined, device.role != nil {
                        RowAction(device.isAdminDevice ? "收回管理员…" : "设为管理员…", systemImage: "person.badge.key") {
                            model.setTeamAdmin(team, device, add: !device.isAdminDevice)
                        }
                        .help(device.isAdminDevice ? "收回它的管理员身份：服务器不再接受它的管理员操作，管理员密钥会更换；它已看过的设置无法收回（会先确认）"
                              : "让它也能管理这个 Team（邀请、移除设备，修改账号、节点）：它会获得这个 Team 的全部设置，包括节点密码；但不能删除 Team 或部署服务器（会先确认）")
                    }
                    if !device.me, !device.isOwnerDevice, !device.isAdminDevice {
                        RowAction(device.state == .invited ? "撤回…" : "移除…", systemImage: "xmark.circle") { model.revokeTeamDevice(team, device) }
                            .help(device.state == .invited ? "撤回这个未使用的邀请（会先确认）"
                                  : "从这个 Team 中移除这台设备：它的密钥作废，分配给它的配置和它同步过的折合金额会被删除，不再列出；它已拿到的节点凭证无法收回（会先确认）")
                    }
                }
                .disabled(model.teamBusy || model.flow != nil)
            }
            if renaming { renameField }
            if let p = device.problem {
                Label(p, systemImage: "exclamationmark.triangle")
                    .font(.caption).foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var renaming: Bool { model.teamRename.map { $0.team == team.id && $0.device == device.id } ?? false }

    private var renameField: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 10) {
                TextField("新名字", text: Binding(get: { model.teamRename?.name ?? "" }, set: { model.teamRename?.name = $0 }))
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 300)
                    .onSubmit { model.renameTeamDevice(team, device) }
                GlassRow(spacing: 10) {
                    SectionAction("改好", systemImage: "checkmark", prominent: true) { model.renameTeamDevice(team, device) }
                        .disabled((model.teamRename?.name ?? "").trimmingCharacters(in: .whitespaces).isEmpty)
                    SectionAction("取消", systemImage: "xmark") { model.teamRename = nil }
                }
            }
            .disabled(model.teamBusy || model.flow != nil)
            Text(device.state == .joined
                 ? "它在服务器上的名称会同步修改，下次同步配置时那台设备也会换成新名称。远程会话中已配对的设备仍显示配对时的名称（重新配对后才会更新）。"
                 : "只修改这里记录的名称（它还没加入：加入时会上报它自己的名称）。")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 发邀请：给设备起个名字、定它能用哪些账号（默认全部），邀请链接复制到剪贴板（不显示在界面上：它是那台设备的密钥）
private struct TeamInviteForm: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let accounts: [TeamAccount]

    private var draft: TeamInviteDraft { model.teamInvite.team == team.id ? model.teamInvite : TeamInviteDraft(team: team.id) }

    private func edit(_ change: (inout TeamInviteDraft) -> Void) {
        var d = draft
        change(&d)
        model.teamInvite = d
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Divider()
            Text("邀请一台设备").font(.headline)
            // 一排玻璃（GlassRow）：后面两个按钮挨着
            GlassRow(spacing: 10) {
                TextField("给这台设备起个名字（比如 小王的 MacBook）", text: Binding(get: { draft.label }, set: { v in edit { $0.label = v } }))
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 300)
                Menu {
                    Toggle("全部账号（以后加进 Team 的也给）", isOn: Binding(get: { draft.all }, set: { v in edit { $0.all = v } }))
                    if !accounts.isEmpty { Divider() }
                    ForEach(accounts) { a in
                        Toggle("\(Texts.product(a.tool)) · \(a.email)", isOn: Binding(get: { draft.all || draft.picked.contains(a.spec) }, set: { v in
                            edit { d in
                                if d.all { d.picked = Set(accounts.map(\.spec)) }   // 从全部里去掉一个：改成只给剩下的
                                d.all = false
                                if v { d.picked.insert(a.spec) } else { d.picked.remove(a.spec) }
                            }
                        }))
                    }
                } label: {
                    Label(draft.all ? "全部账号" : "\(draft.picked.count) 个账号", systemImage: "person.crop.circle.badge.checkmark")
                }
                .glassMenu()
                .help("这台设备能用哪些账号（之后还能改）")
                SectionAction("复制邀请链接", systemImage: "doc.on.doc", prominent: true) { model.sendTeamInvite(team) }
                    .disabled(draft.label.trimmingCharacters(in: .whitespaces).isEmpty)
                    .help("生成一个邀请，链接会复制到剪贴板（60 秒后清除）：发给那台设备的主人，对方通过「粘贴邀请链接…」加入")
            }
            .disabled(model.teamBusy || model.flow != nil)
            Text("一个邀请只能加入一台设备，7 天后过期。链接就是那台设备的密钥：当密码传，别贴到群里。")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Team 的配置里的一个账号：别名、走哪个节点（管理员定的）。「改别名…」在这一行下面打开输入框（`AppModel.teamAlias`）。
/// locked：别名锁定着（各台设备上都换成这里的）
private struct TeamAccountLine: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let account: TeamAccount
    let nodes: [String]
    let locked: Bool

    private var editing: Bool { model.teamAlias.map { $0.team == team.id && $0.spec == account.spec } ?? false }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(nonEmpty(account.alias).map { "\($0)（\(account.email)）" } ?? account.email).lineLimit(1).truncationMode(.middle)
                    Text(Texts.product(account.tool)).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 8)
                RowAction("改别名…", systemImage: "pencil") { model.startTeamAlias(team, account) }
                    .disabled(editing || model.teamBusy || model.flow != nil)
                    .help("这个账号在各台设备上叫什么（没起过的默认是 Team 的名字加上编号）")
                Picker("节点", selection: Binding(get: { account.node }, set: { model.mapTeamAccount(team, account, node: $0) })) {
                    ForEach(nodes, id: \.self) { Text($0).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
                .disabled(model.teamBusy || model.flow != nil)
                .help("这个账号在各台设备上走哪个节点")
            }
            if editing {
                HStack(spacing: 10) {
                    TextField("新别名", text: Binding(get: { model.teamAlias?.alias ?? "" }, set: { model.teamAlias?.alias = $0 }))
                        .textFieldStyle(.roundedBorder)
                        .frame(maxWidth: 220)
                        .onSubmit { model.setTeamAlias(team, account) }
                    GlassRow(spacing: 10) {
                        SectionAction("改好", systemImage: "checkmark", prominent: true) { model.setTeamAlias(team, account) }
                            .disabled((model.teamAlias?.alias ?? "").trimmingCharacters(in: .whitespaces).isEmpty)
                        SectionAction("取消", systemImage: "xmark") { model.teamAlias = nil }
                    }
                }
                .disabled(model.teamBusy || model.flow != nil)
                Text(locked ? "别名锁定着：各台设备下次同步配置时都换成这个；这台 Mac 的账号表不动。"
                            : "各台设备上照 Team 给的名字用着的，下次同步配置时跟着改；自己改过名字的不动，这台 Mac 的账号表也不动。")
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// Team 的「信任的转发中转」「收登录邮件的 Gmail」列哪些账号：有邮箱助手的（cca 3.8.1 起三种工具的都有：allTools 是 `hello.mail_code`；
/// 以前只有 Claude 的）。这两样都按邮箱记，同一个邮箱只留最前面那个（照 Claude、ChatGPT、Antigravity 的先后）
fileprivate func teamMailAccounts(_ accounts: [TeamAccount], allTools: Bool) -> [TeamAccount] {
    oncePerEmail(accounts.filter { $0.tool == .claude || allTools })
}

/// 同一个邮箱只留最前面那个账号（按邮箱记的设置列账号时）
fileprivate func oncePerEmail(_ accounts: [TeamAccount]) -> [TeamAccount] {
    var seen = Set<String>()
    return accounts.filter { seen.insert($0.email.lowercased()).inserted }
}

/// 这个 Team 给的账号（cca 3.8.1 起三种工具的，按邮箱记）在各台设备上用哪个 Gmail 收登录邮件（`cca team mail`，cca 3.8.0 起）：最前面是默认的那个
/// （cca 4.1.17 起：没单独设的都用它），单独设了的、默认的也不用的账号一个一行，标题上的「给一个账号设…」列出别的。设、改是提问会话（Gmail 地址和
/// 它的应用专用密码，cca 登录一次核对过才存）；`team devices --json` 只给地址，应用专用密码不到 App 里
private struct TeamGmailBlock: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    /// 单独设了的：邮箱 → Gmail 地址
    let gmail: [String: String]
    /// 默认的那个（nil：cca 太旧，没有默认的这回事）
    let standard: TeamDefaultGmail?
    /// 这个 Team 里有邮箱助手的账号（排好的，同一个邮箱只有一个：teamMailAccounts）
    let accounts: [TeamAccount]

    /// 有默认的那个
    private var hasDefault: Bool { standard?.user != nil }
    /// 单独设了的、说了不用默认的（gmail 是 nil）账号，照账号的先后（Team 里已经没有的不列）
    private var rows: [(account: TeamAccount, gmail: String?)] {
        accounts.compactMap { a in
            if let g = nonEmpty(gmail[a.email]) { return (a, g) }
            return hasDefault && standard?.off.contains(a.email) == true ? (a, nil) : nil
        }
    }

    var body: some View {
        let rows = rows
        let rest = accounts.filter { a in !rows.contains { $0.account.id == a.id } }
        let busy = model.teamBusy || model.flow != nil
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("收登录邮件的 Gmail").font(.headline)
                Spacer(minLength: 8)
                if !rest.isEmpty {
                    Menu {
                        ForEach(rest) { a in Button(name(a)) { model.setTeamMail(team, account: a.email) } }
                        if hasDefault {
                            Divider()
                            Menu("不用默认的") {
                                ForEach(rest) { a in Button(name(a)) { model.clearTeamMail(team, account: a.email) } }
                            }
                        }
                    } label: {
                        Label(standard == nil ? "给一个账号设…" : "单独给一个账号设…", systemImage: "envelope.badge.person.crop")
                    }
                    .glassMenu()
                    .disabled(busy)
                    .help("给这个 Team 的一个账号定收登录邮件的 Gmail：各台设备上照它（要这个 Gmail 的应用专用密码；同一个邮箱的几种账号共用）")
                }
            }
            if let standard {
                InfoRow(Text(Texts.teamDefaultGmail(standard.user, using: rest.count)), systemImage: "envelope") {
                    RowAction(hasDefault ? "修改…" : "设默认的…", systemImage: "pencil") { model.setTeamMail(team, account: nil) }
                        .help("没单独设的账号都用它收登录邮件，以后加进这个 Team 的也是（要这个 Gmail 的应用专用密码）")
                    if hasDefault {
                        RowAction("不要默认的", systemImage: "xmark.circle") { model.clearTeamMail(team, account: nil) }
                            .help("用着它的账号改回各台设备自己配的 Gmail（单独设了的不变）")
                    }
                }
                .disabled(busy)
            } else if rows.isEmpty {
                InfoRow(Text("没给哪个账号设：各台设备上照它们自己配的 Gmail"), systemImage: "envelope") { EmptyView() }
            }
            ForEach(rows, id: \.account.id) { row in
                InfoRow(Text(Texts.teamAccountGmail(row.account, row.gmail)), systemImage: "envelope") {
                    RowAction(row.gmail == nil ? "单独设…" : "修改…", systemImage: "pencil") { model.setTeamMail(team, account: row.account.email) }
                        .help("换一个 Gmail，或者换它的应用专用密码")
                    if hasDefault {
                        RowAction("改用默认的", systemImage: "arrow.uturn.backward") { model.followTeamMail(team, account: row.account.email) }
                            .help("和没单独设的账号一样用默认的那个 Gmail")
                    } else {
                        RowAction("不再给", systemImage: "xmark.circle") { model.clearTeamMail(team, account: row.account.email) }
                            .help("拿到这个账号的设备改回它们自己配的 Gmail")
                    }
                }
                .disabled(busy)
            }
            Text("应用专用密码跟着配置加密发给拿到账号的设备，只在那里用，那台设备的用户读得到它，也就读得到这个 Gmail 里的所有邮件："
                 + "几个账号共用一个 Gmail 时，只拿到其中一个账号的设备也看得到别的账号的登录邮件，设备不都信得过就给账号单独设一个。"
                 + "移除设备收不回已经发出去的密码，要在 Google 账号里撤销它、建一个新的再设。设备上自己配的不再算数；还没更新的旧版本 cca 不认得（那里照它自己配的）。")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func name(_ a: TeamAccount) -> String { nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? a.email }
}

/// 这个 Team 给的 ChatGPT、Antigravity 账号的登录密码（`cca team password`，cca 3.8.9 起）：设了的账号一个一行（「修改…」「不再给」），
/// 标题上的「给一个账号设…」列出还没设的。设、改是提问会话（输两遍密码）；`team devices --json` 只给设了哪些账号，密码不到 App 里
private struct TeamPasswordBlock: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    /// 工具 → 设了登录密码的邮箱
    let set: [String: [String]]
    /// 这个 Team 里登录用密码的那几种账号（排好的）
    let accounts: [TeamAccount]

    private func has(_ a: TeamAccount) -> Bool { set[a.tool.rawValue]?.contains(a.email) == true }

    var body: some View {
        let unset = accounts.filter { !has($0) }
        let rows = accounts.filter { has($0) }
        let busy = model.teamBusy || model.flow != nil
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("登录密码").font(.headline)
                Spacer(minLength: 8)
                if !unset.isEmpty {
                    Menu {
                        ForEach(unset) { a in
                            Button("\(Texts.product(a.tool))：" + (nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? a.email)) {
                                model.setTeamPassword(team, account: a)
                            }
                        }
                    } label: {
                        Label("给一个账号设…", systemImage: "key")
                    }
                    .glassMenu()
                    .disabled(busy)
                    .help("给这个 Team 的一个 ChatGPT、Gemini 账号设登录密码：拿到这个账号的设备登录它时，在它专属的 Chrome 里自动填好、提交")
                }
            }
            if rows.isEmpty {
                InfoRow(Text("没给哪个账号设：各台设备上登录时自己输密码"), systemImage: "key") { EmptyView() }
            }
            ForEach(rows) { a in
                InfoRow(Text(Texts.teamAccountPassword(a)), systemImage: "key.fill") {
                    RowAction("修改…", systemImage: "pencil") { model.setTeamPassword(team, account: a) }
                        .help("这个账号改了密码以后，在这里换成新的")
                    RowAction("不再给", systemImage: "xmark.circle") { model.clearTeamPassword(team, account: a) }
                        .help("拿到这个账号的设备登录时改回自己输密码")
                }
                .disabled(busy)
            }
            Text("密码跟着配置加密发给拿到这个账号的设备，那台设备的用户读得到它：只把这个账号给信得过的设备。登录时只填在 OpenAI、Google 的登录页上、"
                 + "页面上是这个账号时；那台 Mac 要在「系统设置 › 隐私与安全性 › 辅助功能」里允许运行 cca 的终端（App 里点「登录」用的是「终端」）。"
                 + "这里不核对密码：输错了，登录时对方不认，那台设备上会说、改成自己输。还没更新的旧版本 cca 不认得（那里照旧自己输）。")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 这个 Team 给的账号在哪台 iPhone 上登录、怎么连那些手机（`cca team ios`，cca 4.1.11 起，按邮箱记）：第一行是怎么连（「照这台 Mac 上的写」「修改…」），
/// 指定了的账号一个一行（「修改…」「不再指定」），标题上的「给一个账号指定…」列出还没指定的。指定、自己填怎么连是提问会话
private struct TeamIOSBlock: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let ios: TeamIOSLogin
    /// 这个 Team 里的账号（排好的，同一个邮箱只有一个）
    let accounts: [TeamAccount]

    /// 这台 Mac 上配了怎么连手机，Team 里还没写、写的和它不一样（cca 4.1.13 起）
    private var canCopy: Bool {
        guard ios.auto != nil, let mine = model.state?.config?.iosLogin, !mine.host.isEmpty else { return false }
        let state = mine.teams?.first { $0.id == team.id }?.state
        return state == nil || state == .own
    }

    var body: some View {
        let unset = accounts.filter { ios.devices[$0.email] == nil }
        let rows = accounts.compactMap { a in ios.devices[a.email].map { (account: a, device: $0) } }
        let busy = model.teamBusy || model.flow != nil
        let host = ios.host
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("登录用的 iPhone").font(.headline)
                Spacer(minLength: 8)
                if let auto = ios.auto, !rows.isEmpty || !host.isEmpty {
                    Toggle("默认走 iPhone", isOn: Binding(get: { auto }, set: { model.setTeamIOSAuto(team, on: $0) }))
                        .neutralSwitch().controlSize(.small)
                        .disabled(busy)
                        .help("各台设备点「登录…」时默认在 iPhone 上登录；关掉以后，选「在 iOS 设备上登录…」才走。设备上自己说过的照自己的")
                }
                if !unset.isEmpty {
                    Menu {
                        ForEach(unset) { a in
                            Button(nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? a.email) { model.setTeamIOS(team, account: a.email) }
                        }
                    } label: {
                        Label("给一个账号指定…", systemImage: "iphone")
                    }
                    .glassMenu()
                    .disabled(busy)
                    .help("这个 Team 的一个账号在哪台 iPhone 上登录：写 Swipt 里的设备名（同一个邮箱的几种账号共用一台）")
                }
            }
            // 4.1.11、4.1.12 的 cca：指定了手机以后才说接在哪
            if !rows.isEmpty || !host.isEmpty || ios.auto != nil {
                InfoRow(Text(Texts.teamIOSHost(host)), systemImage: "macmini", tint: host.ssh == nil && !rows.isEmpty ? .orange : nil) {
                    if canCopy {
                        RowAction("照这台 Mac 上的写", systemImage: "square.and.arrow.up") { model.setTeamIOSFromHere(team) }
                            .help("把这台 Mac 上「iOS 登录」里配的整份写进来（SSH 地址和私钥、几个路径，不带 Swipt 的令牌）：别的设备就不用各自填、各自备私钥了")
                    }
                    RowAction(host.isEmpty ? "填写…" : "修改…", systemImage: "pencil") { model.setTeamIOS(team, account: nil) }
                        .help("手机接着的那台 Mac 的 SSH 地址、登录它的私钥、它的 Swipt 配置目录，设备解析程序和它在哪台机器上")
                }
                .disabled(busy)
            }
            if rows.isEmpty {
                InfoRow(Text(host.resolver == nil ? "没给哪个账号指定：各台设备照自己配的" : "没给哪个账号指定：由设备解析程序按账号找手机"),
                        systemImage: host.resolver == nil ? "iphone.slash" : "iphone") { EmptyView() }
            }
            ForEach(rows, id: \.account.id) { row in
                InfoRow(Text(Texts.teamAccountIOS(row.account, row.device)), systemImage: "iphone") {
                    RowAction("修改…", systemImage: "pencil") { model.setTeamIOS(team, account: row.account.email) }
                        .help("换一台 iPhone")
                    RowAction("不再指定", systemImage: "xmark.circle") { model.clearTeamIOS(team, account: row.account.email) }
                        .help("拿到这个账号的设备改回照自己配的")
                }
                .disabled(busy)
            }
            Text("拿到账号的设备登录它时，cca 经 Swipt 操控指定的这一台，登录时看得到手机的实时画面；设备上自己绑定了的照自己的。这里带着 SSH 私钥时，各台设备用它连那台 Mac"
                 + "（新设备不用自己备），没带的用自己的；连不上的改用自己的浏览器登录。" + Texts.teamIOSProgram(host) + "还没更新的旧版本 cca 不认得这一项。")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 入口（PROTOCOL 4.14「入口」）：服务器之外的地址——另一台机器上只转连接的小程序，连不上服务器、连得上它的设备经它同步配置、接远程会话。
/// 一个入口一行：地址、在不在转连接（建 Team 的设备问得到）、这台 Mac 把它装在了哪台。建 Team 的设备能加、更新（这台 Mac 装的）、
/// 去掉——都是提问会话，去掉由 cca 先问同意（对话框里的话是 cca 给的）
private struct TeamEntriesBlock: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let entries: TeamEntries
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text(entries.list.isEmpty ? "入口" : "入口（\(entries.list.count) 个）").font(.headline)
                Spacer(minLength: 8)
                if team.isOwner {
                    SectionAction("添加入口…", systemImage: "plus") { model.addTeamEntry(team) }
                        .disabled(model.flow != nil || model.teamBusy || entries.full)
                        .help(entries.full ? "一个 Team 最多 \(entries.max) 个入口"
                              : "经 SSH 在另一台 Linux 机器上安装一个入口并登记：它要连得上服务器，连不上服务器的设备要连得上它")
                }
            }
            ForEach(entries.list) { e in
                InfoRow(Text(Texts.teamEntryLine(e, now: now)), systemImage: Self.symbol(e), tint: Self.tint(e)) {
                    if team.isOwner {
                        if let target = e.target {
                            RowAction("更新…", systemImage: "arrow.triangle.2.circlepath") { model.addTeamEntry(team, target: target) }
                                .help(e.stale ? "服务器换过了：经 SSH 再安装一次，让它转到现在的服务器" : "经 SSH 把 \(target) 上的入口换成这一版 cca 带的")
                        }
                        RowAction("去掉…", systemImage: "minus.circle") { model.removeTeamEntry(team, host: e.host) }
                            .help("服务器不再接受它转来的连接，各台设备同步后不再经它连接；这台 Mac 安装的会经 SSH 卸载（会先确认）")
                    }
                }
                .disabled(model.teamBusy || model.flow != nil)
            }
            ForEach(entries.leftovers) { l in
                InfoRow(Text(Texts.teamEntryLeftover(l)), systemImage: "exclamationmark.triangle", tint: .orange) {
                    if team.isOwner {
                        RowAction("卸载…", systemImage: "trash") { model.removeTeamEntry(team, host: l.host) }
                            .help("经 SSH 卸载 \(l.target) 上留着的入口程序（会先确认）")
                    }
                }
                .disabled(model.teamBusy || model.flow != nil)
            }
            ForEach(entries.notes, id: \.self) { n in
                Label(n, systemImage: "exclamationmark.triangle")
                    .font(.callout).foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Text(Texts.teamEntriesNote(owner: team.isOwner, empty: entries.list.isEmpty))
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    static func symbol(_ e: TeamEntryPoint) -> String {
        if e.stale { return "exclamationmark.triangle" }
        switch e.state {
        case .ok: return "checkmark.circle"
        case .quiet, .never: return "exclamationmark.triangle"
        default: return "arrow.triangle.branch"
        }
    }

    static func tint(_ e: TeamEntryPoint) -> Color? {
        if e.stale { return .orange }
        switch e.state {
        case .ok: return .green
        case .quiet, .never: return .orange
        default: return nil
        }
    }
}

/// 这个 Team 给的账号（cca 3.8.1 起三种工具的，按邮箱记）在各台设备上信任哪些转发中转（`cca team forwarder`）：各台设备照这里的，设备上关不掉、自己登记的不算数。
/// 「修改…」在那一行下面开一个输入框（`AppModel.teamForwarders`），比现在宽了 cca 先问同意；「不再信任」去掉（不用同意）。cca 3.8.0 起
/// （有 `account_forwarders`）还能单独给一个账号（它信任的是给每个账号的加上单独给它的）：单独设了的账号一个一行，「单独给一个账号…」
/// 在最后开一个前面带账号选单的输入框
private struct TeamForwardersBlock: View {
    @Environment(AppModel.self) private var model
    let team: TeamEntry
    let domains: [String]
    /// 单独给账号的：邮箱 → 名单（nil：cca 太旧，没有这一块）
    let own: [String: [String]]?
    /// 这个 Team 里有邮箱助手的账号（排好的，同一个邮箱只有一个：teamMailAccounts）
    let accounts: [TeamAccount]

    private var draft: TeamForwardersDraft? { model.teamForwarders.flatMap { $0.team == team.id ? $0 : nil } }
    /// 单独设了的账号，照账号的先后（Team 里已经没有的不列）
    private var ownRows: [(account: TeamAccount, domains: [String])] {
        accounts.compactMap { a in own?[a.email].flatMap { $0.isEmpty ? nil : (a, $0) } }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("信任的转发中转").font(.headline)
                Spacer(minLength: 8)
                if own != nil, let first = accounts.first(where: { (own?[$0.email] ?? []).isEmpty }) ?? accounts.first {
                    SectionAction("单独给一个账号…", systemImage: "person.badge.shield.checkmark") {
                        model.startTeamForwarders(team, account: first.email, current: own?[first.email] ?? [], picking: true)
                    }
                    .disabled(draft != nil || model.teamBusy || model.flow != nil)
                    .help("只让这个 Team 的一个账号信任转发中转（不安全）：它信任的是给每个账号的加上单独给它的（同一个邮箱的几种账号共用）")
                }
            }
            InfoRow(Text(Texts.teamForwarders(domains, others: !ownRows.isEmpty)),
                    systemImage: domains.isEmpty ? "checkmark.shield" : "exclamationmark.shield", tint: domains.isEmpty ? nil : .orange) {
                RowAction("修改…", systemImage: "pencil") { model.startTeamForwarders(team, current: domains) }
                    .disabled(draft != nil)
                    .help("登录邮件经隐私邮箱、转发服务重签以后才要信任它（不安全）：写上它的域名")
                if !domains.isEmpty {
                    RowAction("不再信任", systemImage: "xmark.circle") { model.clearTeamForwarders(team) }
                        .help(ownRows.isEmpty ? "这个 Team 给的账号改回只认直签的登录邮件（Anthropic、OpenAI、Google 自己签名的）"
                                              : "这个 Team 给的账号改回只认直签的登录邮件（单独设了的账号还信任单独给它的）")
                }
            }
            .disabled(model.teamBusy || model.flow != nil)
            if let d = draft, d.account == nil { editor(current: domains) }
            ForEach(ownRows, id: \.account.id) { row in
                InfoRow(Text(Texts.teamAccountForwarders(row.account, row.domains)), systemImage: "exclamationmark.shield", tint: .orange) {
                    RowAction("修改…", systemImage: "pencil") { model.startTeamForwarders(team, account: row.account.email, current: row.domains) }
                        .disabled(draft != nil)
                        .help("改单独给这个账号的转发中转")
                    RowAction("不再信任", systemImage: "xmark.circle") { model.clearTeamForwarders(team, account: row.account.email) }
                        .help("去掉单独给这个账号的（它还信任给每个账号的）")
                }
                .disabled(model.teamBusy || model.flow != nil)
                if let d = draft, !d.picking, d.account == row.account.email { editor(current: row.domains) }
            }
            if let d = draft, d.picking, let email = d.account { editor(current: own?[email] ?? []) }
            Text("只在登录邮件经隐私邮箱、转发服务重签、你清楚这个中转可信时才加：经它转来的登录邮件 cca 没法再验发件方（Anthropic、OpenAI、Google）的签名。改了马上发布，各台设备下次同步配置时照它，设备上自己登记的不再算数。"
                 + (own == nil ? "" : "单独给一个账号的只对这个账号算数；还没更新的旧版本 cca 不认得单独给的（那里只照给每个账号的）。"))
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// 输入框（current：改的那一份现在的名单）；「单独给一个账号…」开的上面另有一行账号的选单，换了账号输入框换成它现在单独信任的
    private func editor(current: [String]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if draft?.picking == true {
                HStack(spacing: 8) {
                    Text("单独给").foregroundStyle(.secondary)
                    Picker("账号", selection: Binding(get: { draft?.account ?? "" },
                                                    set: { model.pickTeamForwarderAccount(team, $0, own: own ?? [:]) })) {
                        ForEach(accounts) { a in Text(nonEmpty(a.alias).map { "\($0)（\(a.email)）" } ?? a.email).tag(a.email) }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .help("单独给哪个账号（同一个邮箱的几种账号共用）")
                }
            }
            HStack(spacing: 10) {
                TextField("中转的域名，几个用空格或逗号隔开（比如 relay.example.com）",
                          text: Binding(get: { model.teamForwarders?.text ?? "" }, set: { model.teamForwarders?.text = $0 }))
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 360)
                    .onSubmit { model.setTeamForwarders(team, current: current) }
                GlassRow(spacing: 10) {
                    SectionAction("改好", systemImage: "checkmark", prominent: true) { model.setTeamForwarders(team, current: current) }
                        .disabled(AppModel.forwarderDomains(model.teamForwarders?.text ?? "").isEmpty)
                    SectionAction("取消", systemImage: "xmark") { model.teamForwarders = nil }
                }
            }
        }
        .disabled(model.teamBusy || model.flow != nil)
    }
}
