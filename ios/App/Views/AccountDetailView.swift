import CcaRemoteKit
import SwiftUI

/// 一个账号的那一页（照 Mac App 的账号页，只能看）：头像、名字、套餐、在哪台电脑、现在怎么样；用量（5 小时、本周、分模型的，
/// Antigravity 的几组）；每周用量的图（Antigravity 每组一张）；折合金额；这个账号在那台电脑上的会话，点一个接入。从折合金额页点进来的（focus 是 cost）
/// 打开时滚到「折合金额」那一节
struct AccountDetailView: View {
    enum Focus { case cost, fingerprint, actual }

    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    let ref: AccountRef
    var focus: Focus?
    /// 滚过了（只在头一次打开时滚：从终端返回时不再滚）
    @State private var focused = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let now = context.date.timeIntervalSince1970
            if let found = model.account(ref) {
                let host = model.status(found.peer)
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 26) {
                            TipCard(id: .account, message: Self.tip(found.account, manage: model.manageable(found.peer)))
                            AccountHeader(peer: found.peer, account: found.account, now: now)
                            // Team 不再分配、还没定删除还是保留（Mac App 页顶的提示条）：那台电脑让这台手机远程管理时才有
                            if model.manageable(found.peer), let d = found.account.dropped {
                                DroppedSection(peer: found.peer, account: found.account, dropped: d)
                            }
                            UsageSection(account: found.account, now: now, peer: found.peer)
                            // Antigravity 的额度分几组：每组一节（电脑上的 cca 每组各记一份，和 Mac App 一样）
                            if !found.account.isAPI {
                                if let groups = found.account.weeksGroups, !groups.isEmpty {
                                    ForEach(groups) { g in
                                        WeeklySection(weeks: g.weeks, title: g.displayName, leftOut: host?.weeksLeftOut ?? false, now: now)
                                    }
                                } else {
                                    WeeklySection(weeks: found.account.weeks, leftOut: host?.weeksLeftOut ?? false, now: now)
                                }
                            }
                            if CostSection.shows(found.account, host: host) {
                                CostSection(account: found.account, host: host, now: now, peer: found.peer).id(Focus.cost)
                            }
                            // 出口检测（Mac App 账号页的「网络出口」；旧版的 cca 不放上来，没有这一节）
                            if let net = found.account.net {
                                NetSection(account: found.account, net: net, now: now)
                            }
                            // 账号风控（Mac App 账号页的同一节：官方账号、电脑放上来 risk 时有）
                            if !found.account.isAPI, found.account.risk != nil {
                                AccountRiskSection(peer: found.peer, account: found.account)
                            }
                            // SafeGuard：触发过几次、建议停到什么时候（Mac App 账号页的同一节：Claude 的账号，第三方 API 账号也有；电脑放上来 safeguard 时有）
                            if found.account.tool == "claude", let sg = host?.safeguard {
                                SafeguardSection(peer: found.peer, account: found.account, total: sg, now: now)
                            }
                            // 模型检测（Mac App 账号页的「模型检测」一节）：检测过的哪台手机都看得到；那台电脑让这台手机远程管理、这个账号能检测时
                            // （fp_can）还能请电脑检测；Team 给的账号、那台电脑是成员的（fp_why 是 admin）说只在管理员设备上检测
                            if found.account.fingerprint != nil || found.account.fingerprintBusy != nil || found.account.fingerprintAdminOnly
                                || (model.manageable(found.peer) && found.account.fingerprintCan) {
                                FingerprintSection(peer: found.peer, account: found.account, now: now).id(Focus.fingerprint)
                            }
                            // 实际模型（Mac App 账号页的「实际模型」一节）：Gemini 的官方账号，电脑放上来 act 时有
                            if ActualModelsSection.shows(found.account, host: host) {
                                ActualModelsSection(account: found.account, unattributed: host?.actualModels, now: now).id(Focus.actual)
                            }
                            // 时区跟出口（Mac App 账号页的同一个开关）：那台电脑让这台手机远程管理、这个账号能切换时才有
                            if model.manageable(found.peer), found.account.exitTz != nil {
                                ExitTzSection(peer: found.peer, account: found.account)
                            }
                            // 浏览器（Mac App 账号页的「浏览器」一节）：那台电脑让这台手机远程管理、这个账号能备份时才有
                            if model.manageable(found.peer), let b = found.account.browser {
                                BrowserSection(peer: found.peer, account: found.account, browser: b, now: now)
                            }
                            AccountSessions(peer: found.peer, account: found.account, now: now)
                        }
                        .padding(.horizontal, 20)
                        .padding(.top, 8)
                        .padding(.bottom, 30)
                        .pageColumn()
                        // 每周用量的图右边留出和下面折合金额的纵轴一样宽的一栏：同一周的柱子上下对齐（和 Mac App 一样）
                        .environment(\.weeklyGutter, CostChart.gutterLabels(model.costShown(found.account.cost), days: model.costDays))
                    }
                    .task {
                        // 演示模式截图（-screen account-fp、account-actual）：滚到「模型检测」「实际模型」那一节
                        if let to = model.accountScrollTo {
                            model.accountScrollTo = nil
                            focused = true
                            try? await Task.sleep(for: .milliseconds(250))
                            withAnimation(motion(.default)) { proxy.scrollTo(to, anchor: .top) }
                            return
                        }
                        guard focus == .cost, !focused, CostSection.shows(found.account, host: host) else { return }
                        focused = true
                        try? await Task.sleep(for: .milliseconds(250))
                        withAnimation(motion(.default)) { proxy.scrollTo(Focus.cost, anchor: .top) }
                    }
                }
                .navigationTitle(Texts.nonEmpty(found.account.name) ?? "账号")
            } else if let p = model.peers.first(where: { $0.pid == ref.pid }), model.listing(p) == nil {
                ProgressView("正在查询…")
            } else {
                ContentUnavailableView("找不到这个账号", systemImage: "person.crop.circle.badge.questionmark",
                                       description: Text("电脑上已没有这个账号，或已取消与这台手机的配对。"))
            }
        }
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await model.fetch() }
    }

    /// 顶上的提示卡片（Mac App 账号页的「这一页怎么看」）：登录这类要在电脑上做；电脑让这台手机远程管理时（manage），刷新用量、改别名、
    /// 重置额度、备份和恢复浏览器资料能在这一页请电脑做
    static func tip(_ a: AccountStatus, manage: Bool = false) -> String {
        let net = a.net != nil
        return "名字下方的提示说明这个账号现在能否使用，以及下一步该做什么（登录、检测出口这类操作要在电脑上做"
            + (manage ? "；刷新用量、改别名" + (a.tool == "codex" ? "、重置额度" : "") + (a.exitTz != nil ? "、时区跟出口" : "") + (a.fingerprintCan ? "、检测模型" : "")
                + (a.browser != nil ? "、备份和恢复浏览器资料" : "") + "可以在这一页请电脑做" : "") + "）。"
            + (a.isAPI ? (a.cost != nil ? "下方是折合金额（点图上的一根柱子，下面那一行说那一项的细节）" + (net ? "和接口的连接检测" : "") + "；"
                          : net ? "下方是接口的连接检测；" : "")
                + "最下面是这个账号在电脑上的会话，点击一个接入。"
               : "下方是用量、折合金额（点图上的一根柱子，下面那一行说那一项的细节）" + (net ? "和网络出口" : "")
                 + "；最下面是这个账号在电脑上的会话，点击一个接入。")
    }
}

/// 头像、名字、标签（工具、套餐，登录有问题时是登录状态：和 Mac App 账号页名字下面那一行一样）、哪台电脑；在用时下面一行说在用什么；
/// 再下面是「下一步」那句话（Advice）。那台电脑让这台手机远程管理时右边是改别名的笔（Mac App 上点名字改：交给 cca rename，规则由 cca
/// 判断，Team 锁定了别名这类不行的照 cca 说的那句话说）；Team 给了别名的账号（teamAliases 不是空的）这支笔是一个菜单：改别名、恢复默认别名
/// （Mac App 账号页“更多”里、改别名旁边的那一项）
private struct AccountHeader: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let now: Double
    @State private var renaming = false
    @State private var draft = ""
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let a = account
        let m = AccountMood(a, now: now)
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                HStack(spacing: 14) {
                    AccountAvatar(account: a, size: 58)
                    VStack(alignment: .leading, spacing: 6) {
                        // 字大了长的别名折行；下面两排放不下一行的（字大、名字长）换到下一行，不挤成「…」
                        Text(Texts.nonEmpty(a.name) ?? "账号").font(.title2.weight(.semibold)).lineLimit(size > .large ? 3 : 1)
                        if !size.isAccessibilitySize {
                            ChipFlow(spacing: 6) { tags(a, m) }
                            place
                        }
                    }
                }
                .accessibilityElement(children: .combine)
                if model.manageable(peer) {
                    Spacer(minLength: 0)
                    let blocked = model.manageBlocked(peer)
                    if a.teamAliases.isEmpty {
                        Button { beginRename() } label: { pencil }
                            .buttonStyle(.bordered)
                            .buttonBorderShape(.circle)
                            .disabled(blocked != nil)
                            .accessibilityLabel("改别名")
                            .accessibilityHint(blocked ?? "请电脑修改这个账号的别名")
                    } else {
                        Menu {
                            Button { beginRename() } label: { Label("改别名…", systemImage: "pencil") }
                            AliasResetItems(peer: peer, account: a)
                        } label: {
                            pencil
                        }
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.circle)
                        .disabled(blocked != nil)
                        .accessibilityLabel("改别名")
                        .accessibilityHint(blocked ?? "请电脑修改这个账号的别名，或者改回 Team 给的别名")
                    }
                }
            }
            // 「辅助功能」里的那几档：头像和笔的中间太窄（「ChatGPT」都要拆成两行），写在它们下面
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 6) {
                    ChipFlow(spacing: 6) { tags(a, m) }
                    place
                }
                .accessibilityElement(children: .combine)
            }
            if m.busy {
                // 绿只表示在用（和 Mac App 的「在用」标签一样）
                Label(Texts.working(a, now: now), systemImage: "bolt.circle.fill")
                    .font(.callout)
                    .foregroundStyle(.green)
                    .fixedSize(horizontal: false, vertical: true)
            }
            AdviceLine(advice: Advice.make(a, mood: m, now: now))
        }
        .alert("改别名", isPresented: $renaming) {
            TextField("别名", text: $draft)
            Button("保存") { model.manage(.rename(account: a.id, alias: draft), on: peer) }
            Button("取消", role: .cancel) {}
        } message: {
            Text("请「\(peer.name)」修改这个账号的别名：登录、资料和端口都不变。留空则去掉别名。")
        }
    }

    /// 哪台电脑；Team 给的账号后面是哪个 Team（总览按 Team 筛照它）
    private var place: some View {
        ChipFlow(spacing: 10, lines: 6) {
            Label(peer.name, systemImage: "desktopcomputer").lineLimit(3)
            if let team = account.team { TeamTag(name: team, tier: model.teamTier(team, on: peer)) }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }

    private var pencil: some View {
        Image(systemName: "pencil").font(.body.weight(.medium)).frame(minWidth: 22, minHeight: 22)
    }

    private func beginRename() {
        draft = account.name
        renaming = true
    }

    /// 哪个工具（Claude、ChatGPT、Antigravity）、套餐（第三方 API 账号写「第三方 API」和它的模型）；登录有问题时说登录状态
    @ViewBuilder
    private func tags(_ a: AccountStatus, _ m: AccountMood) -> some View {
        Tag(text: Texts.toolName(a.tool))
        if a.isAPI {
            Tag(text: "第三方 API", color: .blue, systemImage: "key.horizontal")
            if let model = a.model { Tag(text: model) }
        } else if !a.plan.isEmpty {
            PlanBadge(plan: a.plan, tier: a.tier)
        }
        switch m.trouble {
        case .loggedOut?: Tag(text: "未登录", color: .gray)
        case .wrongAccount?: Tag(text: "登录的不是这个账号", color: .orange)
        case .expired?: Tag(text: Texts.usageError("auth"), color: .orange)
        default: EmptyView()
        }
    }
}

/// 「恢复默认别名」（账号的 teamAliases 不是空的才有；Mac App 的 AliasResetItem）：只有一个 Team 给了它别名时直接改回它；几个时先选用哪个
/// Team 给的（和电脑上的 cca 问的一样：Team 的名字、别名、现在用的是不是它、锁定了没有）。都请电脑运行 cca rename --team（ManageOp.teamAlias），
/// 改回以后那台电脑跟着这个 Team 改别名；结果在底下的提示里说（AppModel.manage）
private struct AliasResetItems: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus

    var body: some View {
        let ts = account.teamAliases
        if ts.count == 1, let t = ts.first {
            Button { model.manage(.teamAlias(account: account.id, team: t.id), on: peer) } label: {
                MenuLabel("恢复默认别名", note: Texts.teamAliasOne(t), systemImage: "arrow.uturn.backward")
            }
        } else if ts.count > 1 {
            Menu {
                Section("用哪个 Team 给的别名？以后跟着它改") {
                    ForEach(ts) { t in
                        Button { model.manage(.teamAlias(account: account.id, team: t.id), on: peer) } label: {
                            MenuLabel(t.name, note: Texts.teamAliasNote(t), systemImage: t.same ? "checkmark" : "person.3")
                        }
                    }
                }
            } label: {
                Label("恢复默认别名…", systemImage: "arrow.uturn.backward")
            }
        }
    }
}

/// 账号页顶上那句话（Mac App 的 Advice）：这个账号现在能不能用、下一步做什么。只照 AccountMood 说，不重算规则；先后照 Mac App 的
/// Diagnosis.all（取最要紧的那一条）：登录的问题、建议先用（只在没有挡路的问题时有）、出口有问题、额度用完（哪个窗口、几点恢复）、
/// 快用完（哪个窗口、用了多少、几点重置）、套餐过时、没装桌面 App、纯净度偏低、可能泄露、没检测过出口。登录、检测出口、同步路由器
/// 要在电脑上做（手机上做不了：写上在电脑上点哪个、运行哪条命令）；端口池的实况（端口连不上、节点选错了）排在出口前面，那台电脑的界面
/// App 开着时才有
struct Advice: Equatable {
    /// suggest：建议（建议先用），不是问题；info：只是提示（套餐过时、没装桌面 App、没检测过出口）；bad：用不了（出口有问题）
    enum Level { case ok, suggest, info, warn, bad }

    let level: Level
    let text: String

    static func make(_ a: AccountStatus, mood m: AccountMood, now: Double) -> Advice {
        switch m.trouble {
        case .loggedOut?:
            return Advice(level: .warn, text: "这个账号未登录：请在电脑上运行 \(Texts.loginCommand(a))，按提示登录。")
        case .wrongAccount?:
            return Advice(level: .warn, text: "登录的不是这个账号：请在电脑上运行 \(Texts.loginCommand(a))，换成这个账号重新登录。")
        case .expired?:
            return Advice(level: .warn, text: "登录已失效（比如改过密码）：请在电脑上运行 \(Texts.loginCommand(a))，按提示重新登录。")
        default:
            break
        }
        // 建议先用只在没有挡路的问题时有（AccountMood），有就排最前（Mac App 一样）
        if let f = m.useFirst { return Advice(level: .suggest, text: Texts.useFirst(f, now: now) + "。") }
        let check = "在电脑上点「\(a.isAPI ? "检测连接" : "检测出口")」（或运行 \(Texts.checkCommand(a))）"
        switch m.trouble {
        case .portClosed?:
            return Advice(level: .bad, text: "这个账号的端口无法连接：请在电脑上点「同步路由器」（或运行 cca router sync），仍不行请检查路由器。")
        case .wrongNode?:
            return Advice(level: .warn, text: "路由器给这个账号选错了节点：在电脑上点「同步路由器」（或运行 cca router sync）就能修好。")
        case .exit(let r, let region)?:
            let why = a.net?.why.map { "（\($0)）" } ?? ""
            return Advice(level: .bad, text: "出口有问题：\(Texts.healthResult(r, region: region))\(why)。\(check)重新检测。")
        case .usedUp?:
            let b = a.blocking(now: now)
            let name = b.map { UsageText.window($0.slot) + "的" } ?? ""
            let back = b?.resetsEpoch.map { "，" + UsageText.backAt(epoch: $0, now: now) } ?? ""
            return Advice(level: .warn, text: "\(name)额度已用完\(back)。可以先换个账号。")
        default:
            break
        }
        if m.nearLimit, let (slot, w, p) = Self.pressed(a, now: now) {
            let when = w.resetsEpoch.map { "，" + Texts.resetText(epoch: $0, now: now) } ?? ""
            return Advice(level: .warn, text: "\(UsageText.window(slot))的额度即将用完（\(Texts.percent(p))\(when)）。可以先换个账号。")
        }
        if let until = m.safeguardUntil { return Advice(level: .warn, text: Texts.safeguardAdvice(until: until, now: now)) }
        if let old = m.outdatedPlan {
            return Advice(level: .info, text: Texts.outdatedLoginPlan(old, current: a.plan) + "：在电脑上运行 \(Texts.loginCommand(a)) 重新登录后会更新。")
        }
        for f in m.flags {
            switch f {
            case .nearLimit:
                continue
            case .noApp:
                return Advice(level: .info, text: Texts.canWhy("app_missing", tool: a.tool) + "：可以先在电脑上用网页版。")
            case .lowPurity:
                return Advice(level: .warn, text: "出口 IP 的纯净度偏低，用的时候注意风险。")
            case .leak:
                return Advice(level: .warn, text: "DNS 或 WebRTC 可能泄露，详情看下面的网络出口。")
            case .neverChecked:
                return Advice(level: .info, text: a.isAPI ? "第一次使用这个接口？\(check)检查能否连接。"
                              : "第一次使用这个账号？先\(check)，查看出口位置和纯净度。")
            }
        }
        return Advice(level: .ok, text: "一切正常。")
    }

    /// 快用完了的那个窗口（90% 以上、还没重置，5 小时在前：和 AccountStatus.nearLimit 同一个规则）
    private static func pressed(_ a: AccountStatus, now: Double) -> (QuotaSlot, UsageWindow, Double)? {
        for (slot, w) in a.usage?.pressureWindows(now: now) ?? [] {
            if let w, let p = w.utilization, !w.isReset(now: now), p >= 90 { return (slot, w, p) }
        }
        return nil
    }
}

/// 「下一步」那句话：图标、颜色跟着轻重（和 Mac App 的 AdviceLine 一样：正常是绿的勾，建议先用是强调色的沙漏，提示是强调色的 i，
/// 要处理的是橙色的叹号，用不了的是红色的八角形）
struct AdviceLine: View {
    let advice: Advice

    var body: some View {
        let (icon, color): (String, Color) = {
            switch advice.level {
            case .ok: return ("checkmark.circle.fill", .green)
            case .suggest: return ("hourglass.circle.fill", .accentColor)
            case .info: return ("info.circle.fill", .accentColor)
            case .warn: return ("exclamationmark.circle.fill", .orange)
            case .bad: return ("xmark.octagon.fill", .red)
            }
        }()
        let shape = RoundedRectangle(cornerRadius: Radius.medium, style: .continuous)
        HStack(alignment: .firstTextBaseline, spacing: 9) {
            Image(systemName: icon).foregroundStyle(color)
            Text(advice.text).foregroundStyle(.primary).fixedSize(horizontal: false, vertical: true)
        }
        .font(.callout)
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(shape.fill(color.opacity(0.08)))
        .accessibilityElement(children: .combine)
    }
}

/// 这个账号在那台电脑上开着的会话（照会话说明里的账号摘要认）：点一个接入，终端推到这一页上面，返回时回到这里。那台电脑让这台手机
/// 远程启动、有用得了这个账号的模板时，下面是「新建会话」（先选好这个账号，LaunchSheet）
private struct AccountSessions: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let now: Double

    var body: some View {
        let sessions = model.listing(peer)?.sessions(of: account) ?? []
        let launcher = model.launcher(peer)
        let templates = model.launchTemplates(on: peer, for: account)
        VStack(alignment: .leading, spacing: 12) {
            Text("会话").font(.headline)
            if sessions.isEmpty {
                Text(Self.empty(account, launch: launcher != nil && !templates.isEmpty, remoteOff: model.status(peer)?.remoteOn == false))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(sessions.enumerated()), id: \.element.id) { i, s in
                        if i > 0 { Divider().padding(.leading, 36) }
                        SessionRow(peer: peer, session: s, now: now)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 11)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
            if let launcher, !templates.isEmpty {
                Button {
                    model.launchFor = LaunchTarget(peer: peer, account: account.id)
                } label: {
                    Label("新建会话", systemImage: "plus.circle")
                }
                .buttonStyle(.glass)
                .disabled(!launcher.usable)
                .accessibilityHint(launcher.usable ? "用这个账号在电脑上启动一个新会话" : launcher.busy ? "电脑没有回应（可能已休眠）" : "电脑暂时没有连接服务器")
                if !launcher.usable {
                    Text("电脑暂时收不到启动请求（可能已休眠、断网，或远程启动的后台进程没有运行）。")
                        .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// 没有会话时那句话：怎么启动一个。那台电脑上没装这个工具的命令时终端里起不来；「远程会话」的开关关着时终端里启动的接不上
    /// （远程启动的照样接得上：它总是放进宿主里）
    static func empty(_ a: AccountStatus, launch: Bool, remoteOff: Bool) -> String {
        let none = "电脑上暂无这个账号可接入的会话。"
        let launchHint = launch ? "点「新建会话」在电脑上启动一个" : ""
        if a.whyCLI == "tool_missing" {
            return none + Texts.canWhy("tool_missing", tool: a.tool) + "，无法在终端里启动这个账号" + (launch ? "；可以" + launchHint : "") + "。"
        }
        if remoteOff {
            return none + (launch ? launchHint + "；" : "")
                + "电脑上「远程会话」的开关关着，在终端里启动的会话接不上：先在电脑上打开它（或运行 cca remote on）。"
        }
        return none + (launch ? launchHint + "，或在电脑的终端里运行 \(Texts.launchCommand(a))。"
                       : "在电脑的终端里运行 \(Texts.launchCommand(a)) 启动一个，就会显示在这里。")
    }
}

/// Team 不再分配、那台电脑本来就有、还没定删除还是保留的账号（账号的 dropped，cca 3.9.6 起；Mac App 页顶的那一条提示）：「保留」「删除…」
/// 请电脑做（ManageOp.teamDropped，cca team dropped keep|delete；删除先照电脑上的 cca 问一句，和 cca rm 一样：AppModel.manage 的 dropped_delete；
/// 结果在底下的提示里说），做完了下一轮账号的状态里就没有这一块了。电脑上的 cca 还不能删除（3.9.17 以前，dropped 的 canDelete 是 false）
/// 时是「保留」「移出账号列表」。电脑在做别的（manageBlocked）时不能点
private struct DroppedSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let dropped: AccountDropped

    var body: some View {
        let blocked = model.manageBlocked(peer)
        let busy: Bool = {
            if case .teamDropped(let a, _)? = model.managingOp(on: peer) { return a == account.id }
            return false
        }()
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: "person.crop.circle.badge.minus").foregroundStyle(.orange)
                Text(Texts.droppedTitle(dropped)).font(.callout.weight(.semibold))
                if busy { ProgressView().controlSize(.small) }
            }
            Text(Texts.droppedNote(dropped))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            TagLine(spacing: 10) {
                // 醒目的放在后面（和 Mac App 一样）：能删除时是「保留」（不丢东西的那一个；「删除…」是红字、不醒目，点了先问），
                // 还不能删除时是「移出账号列表」
                if dropped.canDelete {
                    Button("删除…", role: .destructive) {
                        model.manage(.teamDropped(account: account.id, choice: .delete(granted: false)), on: peer)
                    }
                    .buttonStyle(.bordered)
                    Button("保留") { model.manage(.teamDropped(account: account.id, choice: .keep), on: peer) }
                        .buttonStyle(.borderedProminent)
                } else {
                    Button("保留") { model.manage(.teamDropped(account: account.id, choice: .keep), on: peer) }
                        .buttonStyle(.bordered)
                    Button("移出账号列表") { model.manage(.teamDropped(account: account.id, choice: .park), on: peer) }
                        .buttonStyle(.borderedProminent)
                }
            }
            .disabled(blocked != nil || busy)
            .accessibilityHint(blocked ?? (dropped.canDelete ? "让电脑删除或保留这个账号" : "让电脑把这个账号移出账号列表或保留"))
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }
}

/// 浏览器（Mac App 账号页的「浏览器」一节；账号的状态里的 browser：那台电脑让这台手机远程管理、这个账号能备份时才有）。平时只有一两行：网站看到的是
/// 什么样的电脑（机型、芯片、macOS 的版本）、上次备份的时间和自动同步现在怎么样；备份、恢复、自动同步、指定机型和系统、换回电脑自己原来的配置、跟不跟着自动更新内核、
/// 所有账号放在一起的那一页收在标题右边的「更多」里，要同意的由电脑上的 cca 说清楚、在这里问。只在和 Team 给这个账号定的配置不一样时多一个「改用 Team 的…」；
/// 还没准备好的（差安装、启用哪一步）只说差什么：那几步和换一台 Mac 的导出、导入在电脑上做
struct BrowserSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let browser: AccountBrowser
    let now: Double

    var body: some View {
        let a = account, b = browser
        let blocked = model.manageBlocked(peer)
        let working = Self.working(model.managingOp(on: peer), account: a.id)
        VStack(alignment: .leading, spacing: 12) {
            SideOrBelow(spacing: nil, gap: 8, alignment: .firstTextBaseline) {
                Text(Texts.browserTitle).font(.headline)
            } right: {
                BrowserMenu(peer: peer, account: a, browser: b, now: now, blocked: blocked, working: working)
            }
            VStack(alignment: .leading, spacing: 12) {
                if let step = b.need {
                    BrowserLine(title: Texts.browserNeed(step), note: Texts.browserNeedNote, systemImage: step == "kernel" ? "arrow.down.circle" : "key") {}
                }
                // 还没准备好、也没打开过的：不说网站看到的是什么样的电脑
                if b.need == nil || b.id != nil {
                    BrowserLine(title: Texts.browserComputer(b), note: Texts.browserComputerNote(b, team: a.team),
                                systemImage: b.chrome ? "globe" : "laptopcomputer") {
                        if b.config == "differs" {
                            ManageAction(title: "改用 Team 的…", busyTitle: Texts.browserSwitching, systemImage: "arrow.triangle.2.circlepath",
                                         busy: working == Texts.browserSwitching, blocked: blocked, hint: "电脑先问一遍，下次打开这个账号的浏览器时生效") {
                                model.manage(.browserConfig(account: a.id, team: true, granted: false), on: peer)
                            }
                            .padding(.top, 4)
                        }
                    }
                }
                let last = Texts.browserBackedUp(b, now: now)
                if last != nil || (b.used && b.sync != nil) {
                    BrowserLine(title: last ?? "还没备份过", note: Texts.browserSyncNote(b), systemImage: "externaldrive") {}
                }
            }
            .font(.callout)
            .fixedSize(horizontal: false, vertical: true)
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }

    /// 电脑正在给这个账号的浏览器做的那一样怎么写（「更多」那里转圈）；没在做、做的是别的是 nil
    static func working(_ op: ManageOp?, account id: String) -> String? {
        switch op {
        case .browserBackup(let a)? where a == id: return Texts.browserBackingUp
        case .browserRestore(let a, _, _)? where a == id: return Texts.browserRestoring
        case .browserConfig(let a, _, _)? where a == id: return Texts.browserSwitching
        case .browserPick(let a, _, _, _)? where a == id: return Texts.browserSwitching
        case .browserSyncNow(let a)? where a == id: return Texts.browserSyncing
        default: return nil
        }
    }
}

/// 一行：图标（占固定的宽度，上下几行的字从同一个位置开始）、主要的那句、下面一句灰的说明，再下面最多一个按钮
private struct BrowserLine<Action: View>: View {
    let title: String
    var note: String?
    let systemImage: String
    @ViewBuilder let action: Action
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                if let note { Text(note).font(.caption).foregroundStyle(.secondary) }
                action
            }
        } icon: {
            Image(systemName: systemImage).foregroundStyle(.secondary).cappedSize().frame(width: 22 * min(size, .accessibility1).scale(.callout))
        }
    }
}

/// 「更多」：在电脑上备份、恢复到哪一份；立即和云端同步、自动同步；指定机型和系统（另开一页选）、换回电脑自己原来的配置；跟不跟着自动更新内核；所有账号放在一起的那一页
/// （Mac App 的 BrowserMenu；导出、导入，自己挑云端的哪一份在电脑上做）。请不了时各项灰着，最上面一行说为什么
struct BrowserMenu: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let browser: AccountBrowser
    let now: Double
    let blocked: String?
    let working: String?
    /// 在所有账号的那一页（BrowsersView）的一行里：自动同步的开关、「机型和系统…」已经放在行里了
    var inPage = false

    var body: some View {
        let a = account, b = browser
        Menu {
            if let blocked { Text(blocked) }
            Section {
                Button { model.manage(.browserBackup(account: a.id), on: peer) } label: {
                    MenuLabel(Texts.browserBackupTitle, note: Texts.browserBackupNote, systemImage: "externaldrive.badge.plus")
                }
                .disabled(!b.used)
                if !b.backups.isEmpty {
                    Menu {
                        ForEach(b.backups) { bk in
                            Button(Texts.browserBackupItem(bk, now: now) + "…") {
                                model.manage(.browserRestore(account: a.id, backup: bk.id, granted: false), on: peer)
                            }
                        }
                    } label: {
                        Label("恢复到", systemImage: "clock.arrow.circlepath")
                    }
                }
            }
            .disabled(blocked != nil)
            if let on = model.browserSyncOn(peer, a) {
                Section {
                    // 每台电脑都有；那台电脑上还没用过的也能按：换上云端的那一份
                    if model.status(peer)?.browserNowOne == true {
                        Button { model.manage(.browserSyncNow(account: a.id), on: peer) } label: {
                            Label(Texts.browserSyncOneTitle, systemImage: "arrow.triangle.2.circlepath.icloud")
                        }
                        .disabled(!on)
                    }
                    if !inPage {
                        // 拨一下请电脑改（结果在底下的提示里说）；之后照下一轮账号的状态
                        Toggle(isOn: Binding(get: { on }, set: { model.manage(.browserSync(account: a.id, on: $0), on: peer) })) {
                            Text(Texts.browserSyncTitle)
                            Text(Texts.browserSyncShort)
                        }
                    }
                }
                .disabled(blocked != nil)
            }
            Section {
                if !inPage, b.pick != nil, model.status(peer)?.macs != nil {
                    Button { model.browserPickFor = BrowserPickTarget(peer: peer, account: a.id) } label: {
                        Label(Texts.browserPick, systemImage: "laptopcomputer")
                    }
                }
                if inPage, b.config == "differs" {
                    Button { model.manage(.browserConfig(account: a.id, team: true, granted: false), on: peer) } label: {
                        Label("改用 Team 的…", systemImage: "arrow.triangle.2.circlepath")
                    }
                }
                if b.ownKept {
                    Button { model.manage(.browserConfig(account: a.id, team: false, granted: false), on: peer) } label: {
                        Label("换回电脑自己原来的配置…", systemImage: "arrow.uturn.backward")
                    }
                }
            }
            .disabled(blocked != nil)
            if let k = b.kernel {
                // 拨一下请电脑改（结果在底下的提示里说）；之后照下一轮账号的状态
                Section {
                    Toggle(isOn: Binding(get: { k.auto }, set: { model.manage(.browserKernel(account: a.id, on: $0), on: peer) })) {
                        Text(Texts.browserKernelAuto)
                        Text(Texts.browserKernelNow(k))
                    }
                }
                .disabled(blocked != nil)
            }
            if !inPage, model.canOpenBrowsers(peer) {
                // 只是打开一页：电脑暂时请不了时也看得到
                Section {
                    Button { model.openBrowsers(on: peer) } label: { Label(Texts.browsersTitle, systemImage: "list.bullet.rectangle") }
                }
            }
        } label: {
            HStack(spacing: 4) {
                if working != nil {
                    ProgressView().controlSize(.mini)
                } else {
                    Image(systemName: "ellipsis")
                }
                Text(working ?? "更多").oneLine(2)
            }
            .font(.caption.weight(.medium))
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .controlSize(.small)
        .disabled(working != nil)
        .accessibilityHint(inPage ? "备份、恢复、同步这个账号的浏览器" : "备份、恢复、同步这个账号的浏览器，指定机型和系统")
    }
}

/// 时区跟出口（Mac App 账号页的同一个开关，cca tz 账号 on|off）：开着时那台电脑给这个账号开的浏览器和桌面 App 用出口所在地的时区。
/// 拨一下请电脑改（ManageOp.exitTz，结果在底下的提示里说：AppModel.manage）；等电脑回话时开关显示要改成的样子、转圈，之后照下一轮
/// 账号的状态。电脑在做别的（manageBlocked）时不能拨。和出口对不上时下面写着哪里对不上（exitDiff，Mac App 上同一句）
private struct ExitTzSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus

    var body: some View {
        let blocked = model.manageBlocked(peer)
        // 正在改这个账号的：显示要改成的样子
        let pending: Bool? = {
            if case .exitTz(let a, let on)? = model.managingOp(on: peer), a == account.id { return on }
            return nil
        }()
        let on = pending ?? account.exitTz ?? true
        VStack(alignment: .leading, spacing: 8) {
            Toggle(isOn: Binding(get: { on }, set: { v in
                if v != on { model.manage(.exitTz(account: account.id, on: v), on: peer) }
            })) {
                HStack(spacing: 8) {
                    Text("时区跟出口")
                    if pending != nil { ProgressView().controlSize(.small) }
                }
            }
            .toggleStyle(.roomy)
            .disabled(blocked != nil)
            .accessibilityHint(blocked ?? "请电脑切换这个账号的浏览器和 App 用不用出口所在地的时区")
            Text(Texts.exitTzNote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let d = account.exitDiff, pending == nil {
                Label(d.text, systemImage: d.muted ? "info.circle" : "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(d.muted ? Color.secondary : Color.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .font(.callout)
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }
}

/// 模型检测（Mac App 账号页的「模型检测」一节，查「降智」）：旗舰、次旗舰各一项（结论和回答像要的模型的比例的小标签，下面是阈值、像什么），
/// 再下面是百分比是什么、什么时候在哪台设备上检测的、几点以后可以再检测。那台电脑让这台手机远程管理、这个账号能检测时（fp_can）标题旁边是
/// 「检测模型」：请电脑做（ManageOp.fingerprint，几分钟；那台电脑上一次只检测一个账号，前面有在检测的要排队；电脑先回「开始做了」，这一节说
/// 「正在检测」，结论在之后的账号状态里）；正在检测、排着队（fpb，在等同一个 Team 里别的设备时说是哪台）、2 小时内检测过（fp 的 next）时灰着。
/// Team 给的账号、那台电脑是那个 Team 的成员时（fp_why 是 admin）只在管理员设备上检测：没有「检测模型」，说是哪个 Team 给的、结论经 Team 同步过来。
/// 结论、阈值、间隔都是电脑上的 cca 定的，这里只照着说、上色
private struct FingerprintSection: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: AccountStatus
    let now: Double

    var body: some View {
        let a = account
        let canRun = model.manageable(peer) && a.fingerprintCan
        let sending: Bool = {
            if case .fingerprint(let id)? = model.managingOp(on: peer) { return id == a.id }
            return false
        }()
        let asked = model.fingerprintAsked(peer, a, now: now)
        let busy = a.fingerprintBusy
        // 电脑说了的（排着队、在检测）以它为准；还没说的（刚请）照请的时候
        let wait = busy == nil && asked != nil ? "这个账号正在检测" : Texts.fingerprintWait(a.fingerprint, busy: busy, now: now)
        let threshold = model.status(peer)?.fpThreshold?.percent(a.tool)
        VStack(alignment: .leading, spacing: 12) {
            SideOrBelow(spacing: nil, gap: 8, alignment: .firstTextBaseline) {
                Text("模型检测").font(.headline)
            } right: {
                if canRun {
                    ManageAction(title: busy?.queued == true ? "排队中…" : asked != nil || busy != nil ? "检测中…" : "检测模型", busyTitle: "请求中…",
                                 systemImage: "brain.head.profile",
                                 busy: sending, blocked: wait ?? model.manageBlocked(peer), hint: "请电脑检测这个账号的模型，要几分钟") {
                        model.manage(.fingerprint(account: a.id), on: peer)
                    }
                }
            }
            VStack(alignment: .leading, spacing: 12) {
                if let busy {
                    Label(Texts.fingerprintBusy(busy, now: now), systemImage: busy.queued ? "clock" : "hourglass").foregroundStyle(.secondary)
                } else if let asked {
                    Label(Texts.fingerprintRunning(since: asked, now: now), systemImage: "hourglass").foregroundStyle(.secondary)
                }
                if let f = a.fingerprint {
                    ForEach(f.models) { m in
                        VStack(alignment: .leading, spacing: 4) {
                            TagLine(spacing: 8) {
                                Text(m.label).font(.callout.weight(.medium))
                                Tag(text: Texts.fingerprintLabel(m), color: Palette.fingerprint(m.shownVerdict))
                            }
                            let detail = Texts.fingerprintDetail(m)
                            if !detail.isEmpty {
                                Text(detail).font(.caption).foregroundStyle(.secondary)
                            }
                        }
                        .accessibilityElement(children: .combine)
                    }
                    if let scale = Texts.fingerprintScale(f, manage: model.manageable(peer) && model.status(peer)?.fpThreshold != nil) {
                        Text(scale).font(.caption).foregroundStyle(.secondary)
                    }
                    Text(Texts.fingerprintFooter(f, now: now)).font(.caption).foregroundStyle(.secondary)
                    if a.fingerprintAdminOnly {
                        Text(Texts.fingerprintAdmin(team: a.team)).font(.caption).foregroundStyle(.secondary)
                    }
                } else if asked == nil && busy == nil {
                    Text("还没检测过。" + (a.fingerprintAdminOnly ? Texts.fingerprintAdmin(team: a.team)
                                          : Texts.fingerprintAbout(a.tool, auto: !a.isAPI, threshold: threshold)
                                          + (canRun ? "" : "要马上检测，在电脑上点「检测模型」或运行 \(Texts.fingerprintCommand(a))。")))
                        .foregroundStyle(.secondary)
                }
            }
            .font(.callout)
            .fixedSize(horizontal: false, vertical: true)
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }
}

/// 网络出口（Mac App 账号页「网络出口」一节里出口检测的那一部分，HealthSummary）：最近一次检测的结果（标题旁边）、纯净度、DNS / WebRTC 的
/// 泄露检测、什么时候测的、过时了没有。线路（端口、节点、出口 IP、运营商）手机上没有：电脑不放上来（remote.md「手机上的账号」）；
/// 检测要在电脑上做（「检测出口」，或者运行 cca check 账号）
private struct NetSection: View {
    let account: AccountStatus
    let net: AccountNet
    let now: Double

    var body: some View {
        let a = account
        // 旧结果（过时、换了节点）是灰的：它说的不是现在的出口（和 Mac App 一样）
        let dim = net.stale || !net.applies
        VStack(alignment: .leading, spacing: 12) {
            SideOrBelow(gap: 6, alignment: .firstTextBaseline) {
                Text("网络出口").font(.headline)
            } right: {
                if net.checked {
                    Tag(text: Texts.healthResult(net.result, region: net.region), color: dim ? .gray : Palette.health(net.result))
                }
            }
            VStack(alignment: .leading, spacing: 10) {
                if !net.checked {
                    Text(a.isAPI ? "尚未检测。在电脑上点「检测连接」（或运行 \(Texts.checkCommand(a))），检查接口能否连接。"
                         : "尚未检测。在电脑上点「检测出口」（或运行 \(Texts.checkCommand(a))），查看这个账号的出口 IP、地区、纯净度，以及 DNS / WebRTC 是否有泄露风险。")
                        .foregroundStyle(.secondary)
                } else {
                    if !net.applies {
                        Label("节点已更换：这是旧节点的结果，请在电脑上重新检测新的出口。", systemImage: "arrow.triangle.swap")
                    }
                    if !a.isAPI, net.trust != nil || net.dns != nil || net.webrtc != nil {
                        // 一行放不下时纯净度单独一行、DNS 和 WebRTC 一行，再放不下才一个一行
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: 6) { trustTag(dim); leakTags(dim) }.ownWidth()
                            VStack(alignment: .leading, spacing: 6) { trustTag(dim); HStack(spacing: 6) { leakTags(dim) } }.ownWidth()
                            VStack(alignment: .leading, spacing: 6) { trustTag(dim); leakTags(dim) }
                        }
                    }
                    if let why = net.why {
                        Text("原因：\(why)。").foregroundStyle(.secondary)
                    }
                    TagLine(spacing: 8) {
                        if let at = net.checkedEpoch {
                            Text(Texts.agoPhrase(now - at) + (net.atLaunch ? "启动时检测" : "检测"))
                        }
                        if net.stale {
                            Label("结果已经过时", systemImage: "clock.badge.exclamationmark").foregroundStyle(.orange)
                        }
                    }
                    .font(.caption)
                    .foregroundStyle(.secondary)
                }
            }
            .font(.callout)
            .fixedSize(horizontal: false, vertical: true)
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }

    /// 纯净度的小标签（Mac App 的 HealthSummary：颜色跟着检测的结果）
    @ViewBuilder
    private func trustTag(_ dim: Bool) -> some View {
        if let t = net.trust {
            Tag(text: "纯净度 \(t)" + (net.trustLabel.map { " · \($0)" } ?? ""), color: dim ? .gray : Palette.health(net.result))
        }
    }

    /// 泄露检测的小标签（Mac App 的 HealthSummary：有泄露检测时 DNS、WebRTC 两个都放）
    @ViewBuilder
    private func leakTags(_ dim: Bool) -> some View {
        if net.dns != nil || net.webrtc != nil {
            Tag(text: Texts.leak(net.dns, what: "DNS"), color: dim ? .gray : Palette.leak(net.dns))
            Tag(text: Texts.leak(net.webrtc, what: "WebRTC"), color: dim ? .gray : Palette.leak(net.webrtc))
        }
    }
}
