import CcaRemoteKit
import SwiftUI

/// 「总览」（Mac App 的总览，首页）：上面切看哪个工具的账号（Claude、ChatGPT、Antigravity；只有一个工具有账号时不放），可以只看一种
/// 套餐（AccountShelf，选的记着），下面一句点名；配对过的每台电脑一组，一个账号一张卡片（几台电脑上的同一个账号只列一次：Pages.overview
/// 挑的那台电脑下面列，别的电脑下面说另有几个；插画是它此刻的状态：在打字是在用，趴在桌上是
/// 额度用完、显示器上写几点恢复，椅子空着是未登录，灰色的人是登录的不是这个账号），点一张看它的详情。右上角能换成紧凑的样子（一个账号一行，
/// 不画插画：AccountLayout，选的记着）。电脑名字下面的「账号风控」（MachineRisk）点进它的那一页。只能看，不在这里操作。
/// 账号的状态和会话列表是同一次查到的（AppModel 15 秒查一次，下拉也查）
struct AccountsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let now = context.date.timeIntervalSince1970
            let listed = Pages.overview(model.hostedAccounts(), now: now)
            let kept = Set(listed.map(\.ref))
            let all = listed.map(\.account)
            let shelf = AccountShelf(all, tool: model.accountTool, plan: model.accountPlan, team: model.accountTeam)
            let animate = !reduceMotion && !ProcessInfo.processInfo.isLowPowerModeEnabled
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    if model.isDemo {
                        Banner(systemImage: "sparkles", tint: .accentColor, title: "演示模式", message: "这里的电脑和账号是模拟的，不联网。") {
                            Button("退出演示") { model.leaveDemo() }.buttonStyle(.bordered)
                        }
                    }
                    if !all.isEmpty { ShelfHeader(shelf: shelf, now: now) }
                    TipCard(id: .office, message: model.accountLayout == .compact ? Self.compactTip : Self.cardsTip)
                    ForEach(model.peers) { p in
                        MachineAccounts(peer: p, listing: model.listing(p), shelf: shelf, kept: kept, now: now, animate: animate)
                    }
                    Text("电脑上的 cca 每次查询用量后，会把账号状态加密上传，只有这台手机能解密（不含邮箱）。额度用完或恢复、账号触发 SafeGuard 时会通知你（可在设置中关闭）。")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 20)
                .padding(.top, 8)
                .padding(.bottom, 30)
                .pageColumn()
            }
        }
        .navigationTitle("总览")
        .refreshable { await model.fetch() }
        .toolbar { PageToolbar(mark: { OverviewMark(size: 22) }, extra: { LayoutMenu() }) }
    }

    /// 顶上的提示卡片：两种样子各说各的（点过「知道了」两种都不再出现）
    private static let cardsTip = "每台电脑一组，每个账号一张卡片，图中是它当前的状态：屏幕在动表示在用；趴在桌上表示额度已用完，屏幕上显示几点恢复；"
        + "椅子空着表示未登录，灰色的人表示登录的不是这个账号。左下角的小票是还能重置额度的次数，右下角的沙漏表示建议先用（本周额度即将重置、"
        + "还剩不少）。用量下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。点击卡片查看详情。账号多时，可以在右上角换成紧凑的列表。"
    private static let compactTip = "每台电脑一组，每个账号一行：名字和套餐、当前的状态，右边是 5 小时和本周的用量；头像右下角有绿点表示在用。"
        + "状态下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。"
        + "小票是还能重置额度的次数，沙漏表示建议先用（本周额度即将重置、还剩不少）。点击一行查看详情，右上角可以换回卡片。"
}

/// 总览怎么排（Mac App 总览标题右边的「卡片 | 紧凑」）：右上角的菜单，图标是现在的样子；选的记着（AppModel.accountLayout）
private struct LayoutMenu: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let compact = model.accountLayout == .compact
        Menu {
            Picker("显示方式", selection: Binding(get: { model.accountLayout }, set: { model.accountLayout = $0 })) {
                Label("卡片", systemImage: "square.grid.2x2").tag(AccountLayout.cards)
                Label("紧凑", systemImage: "list.bullet").tag(AccountLayout.compact)
            }
        } label: {
            Image(systemName: compact ? "list.bullet" : "square.grid.2x2")
        }
        .accessibilityLabel("显示方式")
        .accessibilityValue(compact ? "紧凑" : "卡片")
    }
}

/// 各页左上角的图标（和 Mac App 侧栏里这一页的图标一样，不点、不放在玻璃上）、右上角的配对和设置（各是一个按钮，弹出的那一页从它放大出来：
/// SheetSource，几页各有一份，照 pageTab 区分）
struct PageToolbar<Mark: View, Extra: View>: ToolbarContent {
    @Environment(AppModel.self) private var model
    @Environment(\.sheetZoom) private var zoom
    @Environment(\.pageTab) private var tab
    @ViewBuilder let mark: () -> Mark
    /// 这一回放不放下面那个按钮（会话列表里每台电脑都不到两个会话时没有「排序」）。不放时那一块玻璃和后面的间隔都不放，
    /// 配对前面不空出一截（和终端页右上角一样：组里的按钮在 if 里，条件不成立时还会剩一块空的玻璃）
    var extraShown = true
    /// 这一页自己的按钮，放在配对、设置前面（会话列表的「排序」），自己一块玻璃、和它们隔开一点；别的页没有
    @ViewBuilder let extra: () -> Extra

    var body: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            mark().accessibilityHidden(true)
        }
        .sharedBackgroundVisibility(.hidden)
        if extraShown {
            ToolbarItemGroup(placement: .topBarTrailing) {
                extra()
            }
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
        }
        ToolbarItem(placement: .topBarTrailing) {
            Button {
                model.sheetSource = .pairing(tab)
                model.startPairing()
            } label: {
                Image(systemName: "qrcode.viewfinder")
            }
            .accessibilityLabel("和另一台电脑配对")
        }
        .zoomSource(.pairing(tab), in: zoom)
        ToolbarItem(placement: .topBarTrailing) {
            Button {
                model.sheetSource = .settings(tab)
                model.showSettings = true
            } label: {
                Image(systemName: "gearshape")
            }
            .accessibilityLabel("设置")
        }
        .zoomSource(.settings(tab), in: zoom)
    }
}

extension PageToolbar where Extra == EmptyView {
    init(@ViewBuilder mark: @escaping () -> Mark) {
        self.init(mark: mark, extraShown: false, extra: { EmptyView() })
    }
}

/// 页头：工具切换（分段，几个工具有账号时才放）、按套餐筛（这个工具的账号里有两种以上套餐时才放），下面一句点名（列着的这些账号：几个，几个在用……）
private struct ShelfHeader: View {
    @Environment(AppModel.self) private var model
    let shelf: AccountShelf
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if shelf.tools.count > 1 {
                Picker("选择工具", selection: Binding(get: { shelf.tool }, set: { model.accountTool = $0 })) {
                    ForEach(shelf.tools, id: \.self) { t in Text(Texts.toolName(t)).tag(t) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
            }
            if !shelf.planChips.isEmpty {
                PlanFilter(shelf: shelf) { model.accountPlan = $0 }
            }
            if shelf.teamPicks.isEmpty {
                census
            } else {
                // 字调大以后，这一句和筛选挤在一行里就一行只有几个字了：筛选放到下面
                RoomFor(fixed: 50, text: 210) { tall in
                    let filter = TeamFilter(shelf: shelf) { model.accountTeam = $0 }
                    if tall {
                        VStack(alignment: .leading, spacing: 10) { census; filter }
                    } else {
                        HStack(alignment: .firstTextBaseline, spacing: 8) { census; filter }
                    }
                }
            }
        }
        .padding(.vertical, 2)
    }

    private var census: some View {
        Text(Texts.census(AccountCensus(shelf.shown, now: now), tool: shelf.tool))
            .font(.footnote)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 按 Team 筛（Mac App 侧栏的「按 Team 筛选」：只管显示）：全部账号、账号里有的各个 Team、不在 Team 里的；分不出两组时不放（AccountShelf.teamPicks）
private struct TeamFilter: View {
    @Environment(AppModel.self) private var model
    let shelf: AccountShelf
    let pick: (AccountShelf.TeamPick) -> Void

    var body: some View {
        Menu {
            Picker("按 Team 筛选", selection: Binding(get: { shelf.team }, set: pick)) {
                ForEach([AccountShelf.TeamPick.all] + shelf.teamPicks, id: \.self) { Text(Texts.teamPick($0)).tag($0) }
            }
        } label: {
            FilterChipLabel(title: Texts.teamPick(shelf.team), systemImage: "person.3", seal: model.teamTier(picked), on: shelf.team != .all)
        }
        .tint(.primary)
        // 一行里先照顾它（旁边那句话换行，它不挤成省略号）
        .layoutPriority(1)
        .accessibilityLabel("按 Team 筛选账号")
        .accessibilityValue(Texts.teamPick(shelf.team))
    }

    /// 筛着哪个 Team（它的牌子放在前面）
    private var picked: String? {
        if case .team(let name) = shelf.team { return name }
        return nil
    }
}

/// 按套餐筛（照 Mac App 侧栏的 Team 筛选，只管显示）：「全部」和这个工具的账号里有的那几种套餐（AccountShelf.planChips，档位从低到高），
/// 一种一个胶囊：档位的小徽记（和套餐徽章上的一样）、套餐的原名（Pro、Max、Plus……）、这个工具里有几个。选着的那个底色深一些、带边。
/// 放不下时先不写个数，再放不下左右划
private struct PlanFilter: View {
    let shelf: AccountShelf
    let pick: (String) -> Void

    var body: some View {
        ViewThatFits(in: .horizontal) {
            chips(counts: true)
            chips(counts: false)
            ScrollView(.horizontal) { chips(counts: false) }
                .scrollIndicators(.hidden)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("按套餐筛选")
    }

    private func chips(counts: Bool) -> some View {
        HStack(spacing: 8) {
            chip(nil, counts: counts)
            ForEach(shelf.planChips, id: \.self) { chip($0, counts: counts) }
        }
        .ownWidth()
    }

    private func chip(_ c: AccountShelf.PlanChip?, counts: Bool) -> some View {
        let p = c?.plan ?? ""
        let on = shelf.plan == p
        let n = shelf.count(p)
        let name = c?.plan ?? "全部"
        return Button { pick(p) } label: {
            HStack(spacing: 5) {
                if let c, AccountShelf.knownTiers.contains(c.tier) { TierMark(tier: c.tier, size: 10) }
                Text(name).foregroundStyle(on ? Color.primary : Color.secondary)
                if counts { Text("\(n)").monospacedDigit().foregroundStyle(.tertiary) }
            }
            .font(.footnote.weight(on ? .semibold : .medium))
            .lineLimit(1)
            .padding(.horizontal, 11)
            .padding(.vertical, 3)
            .frame(minHeight: 30)
            .chipBackground(on: on)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(c.map { Texts.planName($0.plan) } ?? "全部套餐")
        .accessibilityValue("\(n) 个账号")
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// 一台电脑：标题行和会话那一页的一样（电脑图标、名字、Team），下面是它放上来的这个工具（这个套餐）的账号，一个一张卡片；
/// 下面一行说是多久以前放上来的。别的电脑下面已经列了的（kept 里没有的：几台电脑上的同一个账号只列一次）不列，说另有几个。
/// 放上来的账号里一个也不是这个工具（这个套餐）的电脑不列；那台电脑本身有要说的（还在查、取消了配对、没问到、还没放、不让看）照样列
private struct MachineAccounts: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    let listing: PeerListing?
    let shelf: AccountShelf
    /// 总览列的那几份（Pages.overview 挑的）
    let kept: Set<AccountRef>
    let now: Double
    let animate: Bool

    /// 放上来超过这么久没更新：那台电脑多半关机了、睡着了（没变的话它半小时放一次）
    static let oldAfter: Double = Pages.staleAfter

    var body: some View {
        let mine = listing?.status.map { shelf.rows($0.accounts) } ?? []
        let rows = mine.filter { kept.contains(AccountRef(pid: peer.pid, id: $0.id)) }
        if !Self.skipped(listing, rows: mine, tool: shelf.tool) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    MachineHeader(peer: peer).layoutPriority(1)
                    Spacer(minLength: 6)
                    // 那台电脑让这台手机远程管理时：刷新用量、统计折合金额、调整这个工具的账号的顺序、恢复默认别名、开关远程会话和状态栏里的本次金额
                    if model.manageable(peer) { MachineMenu(peer: peer, reorderTool: shelf.tool) }
                }
                if let l = listing {
                    if l.gone {
                        note("对方已取消配对，需要重新配对才能继续使用。", systemImage: "info.circle")
                        Button("移除", role: .destructive) { model.unpair(peer) }.buttonStyle(.bordered)
                    } else {
                        if let f = l.failure {
                            note(Texts.listFailure(f.code), systemImage: "exclamationmark.triangle", tint: .orange)
                        }
                        content(l, rows: rows, elsewhere: mine.count - rows.count)
                    }
                } else {
                    HStack(spacing: 8) { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }.font(.callout)
                }
                if let st = listing?.status, !st.off {
                    let age = max(now - st.putAt, 0)
                    Text(Texts.agoPhrase(age) + "更新" + (age > Self.oldAfter ? "：电脑可能已关机或休眠，唤醒并查询用量后会再更新" : ""))
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// 这一组不列：那台电脑放上来了账号，可是没有这个工具（这个套餐、这个 Team）的，也没报这个工具的问题、没有新版本（报了的照列：
    /// Mac App 页顶的提示条不跟着筛选走，一直看得到）
    static func skipped(_ l: PeerListing?, rows: [AccountStatus], tool: String) -> Bool {
        guard let l, !l.gone, l.failure == nil, let st = l.status, !st.off, !st.accounts.isEmpty else { return false }
        return rows.isEmpty && relevantProblems(st, tool: tool).isEmpty && st.update == nil
    }

    /// 那台电脑报的问题里要在这一页列的：不分工具的和这个工具的；tool 是 nil 时全列（那台电脑一个账号也没放上来：没有别的可看）
    static func relevantProblems(_ st: HostStatus, tool: String?) -> [HostProblem] {
        st.problems.filter { p in tool == nil || p.tool == nil || p.tool == tool }
    }

    private func note(_ text: String, systemImage: String, tint: Color = .secondary) -> some View {
        Label(text, systemImage: systemImage)
            .font(.callout)
            .foregroundStyle(tint)
            .fixedSize(horizontal: false, vertical: true)
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }

    /// 那台电脑上的 cca 有新版本（Mac App 页顶最上面那一条）、cca 报的问题（Mac App 页顶的提示条：账号表校验不过、文件读不了是红的，
    /// 共享设置有问题、后台刷新用量要同意 / 没查成、内置代理停了、私有版收不到更新是橙的，记号照 Mac 的）：问题只列不分工具的和正在看的这个工具的（Mac App
    /// 的提示条在窗口顶上，不分工具；这里每个工具一页），见 relevantProblems
    @ViewBuilder
    private func problems(_ st: HostStatus, tool: String?) -> some View {
        if let v = st.update {
            note(Texts.hostUpdate(v), systemImage: "arrow.down.circle", tint: .accentColor)
        }
        ForEach(Array(Self.relevantProblems(st, tool: tool).enumerated()), id: \.offset) { _, p in
            let (image, tint) = Self.problemLook(p.code)
            note(Texts.hostProblem(p), systemImage: image, tint: tint)
        }
    }

    /// 一条提示的记号和颜色（Mac App 的 TopBanners）
    static func problemLook(_ code: String) -> (String, Color) {
        switch code {
        case "settings_problems": return ("gearshape.2", .orange)
        case "table_invalid": return ("tablecells.badge.ellipsis", .red)
        case "usage_consent": return ("hand.raised", .orange)
        case "usage_failed": return ("exclamationmark.triangle", .orange)
        case "core_down": return ("exclamationmark.arrow.triangle.2.circlepath", .orange)
        case "update_token": return ("key", .orange)
        default: return ("exclamationmark.octagon", .red)
        }
    }

    /// elsewhere：这台电脑上这个工具（这个套餐）的账号里在别的电脑下面列了的有几个
    @ViewBuilder
    private func content(_ l: PeerListing, rows: [AccountStatus], elsewhere: Int) -> some View {
        if let st = l.status {
            if st.off {
                note("电脑已不允许这台手机接入，账号也不再显示。", systemImage: "hand.raised")
            } else if st.accounts.isEmpty {
                problems(st, tool: nil)
                MachineRisk(peer: peer, host: st, now: now)
                note("电脑上没有可以显示的账号（只显示经同一台服务器中转的账号）。", systemImage: "person.crop.circle.badge.questionmark")
            } else {
                problems(st, tool: shelf.tool)
                MachineRisk(peer: peer, host: st, now: now)
                if rows.isEmpty {
                    EmptyView()
                } else if model.accountLayout == .compact {
                    // 紧凑：一块底色上的几行（Mac App 紧凑的总览）
                    VStack(spacing: 0) {
                        ForEach(Array(rows.enumerated()), id: \.element.id) { i, a in
                            if i > 0 { Divider().padding(.leading, DeskRow.dividerInset) }
                            DeskRow(peer: peer, account: a, now: now)
                        }
                    }
                    .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
                } else {
                    // 不用 LazyVGrid：它滚到哪儿才建哪儿的卡片，一张要画一幅插画，正滚着的时候就一顿一顿的
                    Staged(total: rows.count, key: [shelf.tool, shelf.plan, "\(shelf.team)"], spacing: 0) { built in
                        // 字调大以后一张要宽些才写得下
                        EvenGrid(minWidth: 60 + 90 * size.scale(.caption1), maxWidth: 300 * size.scale(.caption1), spacing: 12) {
                            ForEach(rows.prefix(built)) { a in
                                DeskCard(peer: peer, account: a, now: now, animate: animate)
                            }
                        }
                    }
                }
                if elsewhere > 0 {
                    Text(Texts.accountsElsewhere(elsewhere, only: rows.isEmpty)).font(.footnote).foregroundStyle(.secondary)
                }
                if st.more > 0 {
                    Text("另有 \(st.more) 个账号未显示（每台电脑最多显示 \(HostStatus.maxAccounts) 个）")
                        .font(.footnote).foregroundStyle(.secondary)
                }
            }
        } else if l.failure == nil {
            note(l.statusServed
                 ? "电脑还没上传账号状态：把电脑上的 cca 更新到最新版并查询一次用量后就会显示。"
                 : "这台电脑使用的服务器还不支持在手机上查看账号，需要管理员更新服务器。", systemImage: "clock")
        }
    }
}

/// 去一台电脑的账号风控（RiskView）的那一行（Mac App 侧栏的「账号风控」那一行：底下只有五个位置，放在这台电脑的账号前面，不用往下滚）：
/// 图标、几条封号记录，右边是几个账号要留意、几个建议停一停。没放上来风险检测、触发 SafeGuard 的次数，也没有 Claude 墓碑的电脑没有这一行
private struct MachineRisk: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let host: HostStatus
    let now: Double

    var body: some View {
        if model.canOpenRisk(peer) {
            Button { model.openRisk(on: peer) } label: {
                EntryTile {
                    RiskMark()
                    // 字很大、一行放不下时标签放到下面
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 10) {
                            words.ownWidth()
                            Spacer(minLength: 0)
                            tag.ownWidth()
                        }
                        VStack(alignment: .leading, spacing: 6) {
                            words
                            tag
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
            .accessibilityHint("打开这台电脑的账号风控")
        }
    }

    private var tombs: Int { host.risk?.activeTombstones ?? 0 }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(Texts.riskTitle).font(.callout.weight(.semibold))
            Text(Texts.riskEntry(tombstones: tombs, modes: model.riskModes(peer)))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder private var tag: some View {
        if let t = Texts.riskEntryTag(high: host.riskHigh, paused: host.safeguardPaused(now: now), tombstones: tombs) { Tag(text: t.text, color: t.urgent ? .red : .orange) }
    }
}

/// 一台电脑的标题行（各页、新建会话那一页共用）：电脑图标、名字、Team。右边还有菜单的地方带上 .layoutPriority(1)：不然 HStack 先只给它平分的
/// 那么宽（见 ownWidth），明明放得下，名字也写成「工作室的…」
struct MachineHeader: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    /// 那台电脑只让这台手机看、不让操作（会话那一页才写）
    var viewOnly = false

    var body: some View {
        TagLine(spacing: 8) {
            HStack(spacing: 8) {
                HeadIcon(systemName: "desktopcomputer")
                Text(peer.name).font(.subheadline.weight(.semibold)).foregroundStyle(.primary).oneLine()
            }
            if let team = peer.team { TeamTag(name: team, tier: model.teamTier(team, on: peer)) }
            if viewOnly { Tag(text: "只看", systemImage: "eye") }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// 一个账号的卡片（Mac App 总览的 DeskCard）：插画、名字和套餐（第三方 API 账号是它的模型）、现在怎么样、5 小时和本周的小条，下面是上次模型
/// 检测的结论（DeskCheckMark）。整张卡片点了进这个账号的那一页。
/// 插画的左上角是在用什么（桌面 App、命令行里几个会话），右上角是头条之外的小事（额度即将用完、纯净度偏低、可能泄露是
/// 橙色的叹号，没装桌面 App、没检测过出口是灰色的提示：和 Mac App 一样），左下角是还能重置几次额度和最早什么时候过期，右下角是建议先用
private struct DeskCard: View {
    let peer: Peer
    let account: AccountStatus
    let now: Double
    let animate: Bool

    var body: some View {
        let a = account
        let m = AccountMood(a, now: now)
        let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
        NavigationLink(value: AccountRef(pid: peer.pid, id: a.id)) {
            VStack(alignment: .leading, spacing: 8) {
                DeskScene(account: a, look: DeskLook(a, mood: m), animate: animate, now: now)
                    .overlay(alignment: .topLeading) { DeskWorkMark(account: a, mood: m, place: .scene) }
                    .overlay(alignment: .topTrailing) { DeskFlagMark(mood: m, place: .scene) }
                    .overlay(alignment: .bottomLeading) { DeskResetMark(account: a, now: now, place: .scene) }
                    .overlay(alignment: .bottomTrailing) { DeskUseFirstMark(mood: m, place: .scene) }
                info(a, m)
            }
            .padding(10)
            .frame(maxHeight: .infinity, alignment: .top)
            .background(shape.fill(Surface.tile))
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(deskLabel(a, m, now: now))
        .accessibilityHint("打开这个账号的页面")
    }

    private func info(_ a: AccountStatus, _ m: AccountMood) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            DeskNameLine(account: a)
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                DeskMoodMark(mood: m)
                // 灰字（和 Mac 一样：颜色只在前面的小记号上）；快用完了、建议先用是插画角上的标记
                Text(Texts.mood(m, now: now))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .twoLines()
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let u = a.usage, !MiniUsage.rows(u, now: now).isEmpty {
                MiniUsage(usage: u, now: now)
            }
            if let rg = m.riskGlance {
                DeskRiskMark(text: rg)
            }
            DeskSafeguardMark(mood: m, now: now)
            DeskCheckMark(models: m.checked)
        }
    }
}

/// 紧凑的总览里的一个账号（Mac App 的 DeskRow）：头像（在用时右下角有绿点）、名字和套餐、现在怎么样（和卡片上同一句），卡片插画角上的那几样
/// （在用什么、头条之外的小标记、还能重置几次、建议先用）有的话在下面一行，再下面是上次模型检测的结论（DeskCheckMark），右边是 5 小时、
/// 本周的小条。整行点了进这个账号的那一页
private struct DeskRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    let account: AccountStatus
    let now: Double

    /// 头像的大小、行的左右内边距：行之间的分隔线从名字那里开始
    private static let avatar: CGFloat = 34
    private static let inset: CGFloat = 14
    static let dividerInset: CGFloat = inset + avatar + 12
    /// 那一句前面的记号占多宽、和那一句隔多远：下面一行的小标记跟那一句的字对齐
    private static let mark: CGFloat = 10
    private static let markGap: CGFloat = 5

    var body: some View {
        let a = account
        let m = AccountMood(a, now: now)
        let marked = (m.busy && (a.appOpen || a.cliSessions > 0)) || !m.flags.isEmpty || m.useFirst != nil
            || (a.usage?.resetCredits?.availableCount ?? 0) > 0
        let used = a.usage.flatMap { MiniUsage.rows($0, now: now).isEmpty ? nil : $0 }
        NavigationLink(value: AccountRef(pid: peer.pid, id: a.id)) {
            // 字调大以后，用量的小条放到那几句的下面
            RoomFor(fixed: 98, text: used == nil ? 0 : 165) { tall in
                HStack(alignment: tall || size.isAccessibilitySize ? .top : .center, spacing: 12) {
                    AccountAvatar(account: a, size: Self.avatar)
                    VStack(alignment: .leading, spacing: 4) {
                        words(a, m, marked: marked)
                        if tall, let used { MiniUsage(usage: used, now: now).padding(.leading, Self.mark + Self.markGap).padding(.top, 2) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    if !tall, let used { MiniUsage(usage: used, now: now).fixedSize() }
                }
            }
            .padding(.horizontal, Self.inset)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(deskLabel(a, m, now: now))
        .accessibilityHint("打开这个账号的页面")
    }

    /// 名字和套餐、现在怎么样、那几样小标记和几句结论
    @ViewBuilder
    private func words(_ a: AccountStatus, _ m: AccountMood, marked: Bool) -> some View {
        DeskNameLine(account: a, packed: true)
        HStack(alignment: .firstTextBaseline, spacing: Self.markGap) {
            // 记号占着固定的宽，空闲时没有记号也占着（各行的那一句从同一处开始），和那一句的第一行对齐
            Text(verbatim: " ").font(.caption).frame(width: Self.mark).overlay { DeskMoodMark(mood: m) }
            Text(Texts.mood(m, now: now))
                .font(.caption)
                .foregroundStyle(.secondary)
                .twoLines()
                .fixedSize(horizontal: false, vertical: true)
        }
        if marked {
            TagLine(spacing: 8) {
                DeskWorkMark(account: a, mood: m, place: .inline)
                DeskFlagMark(mood: m, place: .inline)
                DeskResetMark(account: a, now: now, place: .inline)
                DeskUseFirstMark(mood: m, place: .inline)
            }
            .padding(.leading, Self.mark + Self.markGap)
        }
        if let rg = m.riskGlance {
            DeskRiskMark(text: rg).padding(.leading, Self.mark + Self.markGap)
        }
        DeskSafeguardMark(mood: m, now: now).padding(.leading, Self.mark + Self.markGap)
        DeskCheckMark(models: m.checked).padding(.leading, Self.mark + Self.markGap)
    }
}

/// 名字和套餐（第三方 API 账号是它的模型）：放不下套餐的徽章时只放档位的小徽记（卡片、紧凑的一行共用）
private struct DeskNameLine: View {
    let account: AccountStatus
    /// 紧凑的一行里：套餐紧跟在名字后面（卡片上靠右；一行里靠右就挨着右边的用量了）
    var packed = false
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let a = account
        if size > .large {
            // 字调大以后放不下的换到下一行，都写全
            TagLine {
                name(a)
                plan(a)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) {
                    name(a)
                    if !packed { Spacer(minLength: 4) }
                    plan(a).ownWidth()
                    if packed { Spacer(minLength: 0) }
                }
                HStack(spacing: 6) {
                    name(a)
                    if !packed { Spacer(minLength: 4) }
                    if !a.isAPI, AccountShelf.knownTiers.contains(a.tier) { TierMark(tier: a.tier, size: 10) }
                    if packed { Spacer(minLength: 0) }
                }
            }
        }
    }

    private func name(_ a: AccountStatus) -> some View {
        Text(Texts.nonEmpty(a.name) ?? "账号").font(.callout.weight(.semibold)).oneLine().truncationMode(.middle)
    }

    @ViewBuilder
    private func plan(_ a: AccountStatus) -> some View {
        if a.isAPI {
            Text(a.model ?? "第三方 API").font(.caption).foregroundStyle(.secondary).oneLine()
        } else if !a.plan.isEmpty {
            PlanBadge(plan: a.plan, tier: a.tier)
        }
    }
}

/// 上次模型检测的结论（AccountMood.checked：比出了结论的系列，登录有问题时没有；Mac App 的 DeskCheckMark）：一个系列一句「Fable 正常 92%」，
/// 前面的小圆点是结论的颜色（Palette.fingerprint：正常绿、疑似降智红、和要的不一样橙；字照旧是灰的，颜色只在圆点上）。卡片上在用量下面、
/// 紧凑的一行里在状态下面：几个系列排成一行，放不下时一个系列一行。细节（像什么、阈值、什么时候在哪台设备上检测的）在账号页里
private struct DeskCheckMark: View {
    let models: [AccountFingerprint.Model]

    var body: some View {
        if !models.isEmpty {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) { items }.ownWidth()
                VStack(alignment: .leading, spacing: 2) { items }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
    }

    private var items: some View {
        ForEach(models) { m in
            HStack(spacing: 5) {
                Circle().fill(Palette.fingerprint(m.shownVerdict)).frame(width: 6, height: 6)
                Text(Texts.fingerprintGlance(m)).oneLine().fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// 总览高信噪比风控短标签（仅高风险、疑似封禁、已封禁或高危关联簇时出现，和 Mac App 的 DeskCard 一样：红点加灰字，平时零噪音）
private struct DeskRiskMark: View {
    let text: String

    var body: some View {
        HStack(spacing: 5) {
            Circle().fill(Color.red).frame(width: 6, height: 6)
            Text(text).oneLine().fixedSize(horizontal: false, vertical: true)
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }
}

/// 触发了 SafeGuard、正建议停一停的（AccountMood.safeguardUntil；Mac App 的同一个）：「触发 SafeGuard，建议停到 16:00」。过了就没有
private struct DeskSafeguardMark: View {
    let mood: AccountMood
    let now: Double

    var body: some View {
        if let until = mood.safeguardUntil {
            HStack(spacing: 5) {
                Circle().fill(Color.orange).frame(width: 6, height: 6)
                Text(Texts.safeguardGlance(until: until, now: now)).twoLines().fixedSize(horizontal: false, vertical: true)
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
    }
}

/// 状态前面的小记号（和 Mac App 的一样）：颜色只表达状态（在用是绿点；在用、又有问题时是问题的记号）；账号不符、登录失效、节点选错了
/// 是橙点，端口连不上、出口有问题是红点，未登录是灰点，额度用完是灰色的月亮，空闲不画
private struct DeskMoodMark: View {
    let mood: AccountMood

    var body: some View {
        switch mood.trouble {
        case .usedUp?: Image(systemName: "moon.zzz.fill").font(.caption2).foregroundStyle(.secondary)
        case .loggedOut?: Circle().fill(Color.gray).frame(width: 6, height: 6)
        case .wrongAccount?, .expired?, .wrongNode?: Circle().fill(Color.orange).frame(width: 6, height: 6)
        case .exit?, .portClosed?: Circle().fill(Color.red).frame(width: 6, height: 6)
        case nil: if mood.busy { Circle().fill(Color.green).frame(width: 6, height: 6) }
        }
    }
}

/// 卡片插画角上的几样小标记画在哪：插画的角上（小胶囊），还是紧凑的一行里（不带底的灰字）
private enum DeskMarkPlace { case scene, inline }

/// 左上角：在用什么（桌面 App、命令行里几个会话）
private struct DeskWorkMark: View {
    let account: AccountStatus
    let mood: AccountMood
    let place: DeskMarkPlace

    var body: some View {
        let a = account
        if mood.busy, a.appOpen || a.cliSessions > 0 {
            HStack(spacing: 4) {
                if a.appOpen { Image(systemName: "macwindow") }
                if a.cliSessions > 0 {
                    Image(systemName: "terminal")
                    if a.cliSessions > 1 { Text("\(a.cliSessions)").monospacedDigit() }
                }
            }
            .markStyle(place)
        }
    }
}

/// 右上角：头条之外还要提一句的（额度快用完、泄露、纯净度低是橙色的叹号；没装 App、没检测过只是灰色的提示：和 Mac App 的 DeskFlagMark 一样）
private struct DeskFlagMark: View {
    let mood: AccountMood
    let place: DeskMarkPlace

    var body: some View {
        if !mood.flags.isEmpty {
            let warn = mood.flags.contains(where: \.warns)
            let icon = Image(systemName: warn ? "exclamationmark.circle.fill" : "info.circle")
                .foregroundStyle(warn ? Color.orange : Color.secondary)
            switch place {
            case .scene: icon.font(.callout).background(Circle().fill(.background).padding(1)).padding(4)
            case .inline: icon.font(.caption)
            }
        }
    }
}

/// 左下角：还能重置几次额度，一张小票一次（太多了写 +N），旁边是最早什么时候过期（和 Mac App 一样）
private struct DeskResetMark: View {
    let account: AccountStatus
    let now: Double
    let place: DeskMarkPlace

    var body: some View {
        if let rc = account.usage?.resetCredits, let n = rc.availableCount, n > 0 {
            let drawn = min(n, 5)
            HStack(spacing: 3) {
                ForEach(0..<drawn, id: \.self) { _ in Image(systemName: "ticket.fill") }
                if n > drawn { Text("+\(n - drawn)").monospacedDigit() }
                if let epoch = rc.nextExpiresEpoch {
                    Text(Texts.expiryText(epoch: epoch, now: now)).oneLine(2).padding(.leading, 2)
                }
            }
            .markStyle(place)
        }
    }
}

/// 右下角：本周额度快重置了、还剩不少，建议先用（沙漏是强调色：提示，不是警告）
private struct DeskUseFirstMark: View {
    let mood: AccountMood
    let place: DeskMarkPlace

    var body: some View {
        if mood.useFirst != nil {
            HStack(spacing: 3) {
                Image(systemName: "hourglass").foregroundStyle(Color.accentColor)
                Text("建议先用")
            }
            .markStyle(place)
        }
    }
}

/// 读屏念的一整句（卡片、紧凑的一行）：「工作，Claude 账号，Ultra 套餐，在用，Claude App 开着 · 终端里在用，已 2 小时」
private func deskLabel(_ a: AccountStatus, _ m: AccountMood, now: Double) -> String {
    var parts = [Texts.nonEmpty(a.name) ?? "账号", a.isAPI ? "第三方 API" : Texts.department(a.tool)]
    if !a.plan.isEmpty { parts.append(Texts.planName(a.plan)) }
    if a.isAPI, let model = a.model { parts.append(model) }
    parts.append(Texts.mood(m, now: now))
    parts += Texts.flags(m.flags, tool: a.tool)
    if m.busy, a.appOpen || a.cliSessions > 0 { parts.append(Texts.working(a, now: now)) }
    if let f = m.useFirst { parts.append(Texts.useFirst(f, now: now)) }
    // 一次都不能重置的不念（Mac App 的 resetSummary 也不说）
    if let rc = a.usage?.resetCredits, (rc.availableCount ?? 0) > 0 { parts.append(Texts.resetCredits(rc, now: now)) }
    if let rg = m.riskGlance { parts.append("\(Texts.riskTitle)：\(rg)") }
    if let t = m.safeguardUntil { parts.append(Texts.safeguardGlance(until: t, now: now)) }
    // 上次模型检测的结论（和 Mac App 的 deskLabel 一样放在最后）
    if let c = Texts.fingerprintGlance(m.checked) { parts.append(c) }
    return parts.joined(separator: "，")
}

private extension View {
    /// 插画角上的小胶囊：文字灰色，不抢插画（颜色只表达状态）
    func sceneBadge() -> some View {
        font(.caption2.weight(.semibold))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Capsule().fill(.background.opacity(0.85)))
            .overlay(Capsule().strokeBorder(Surface.hairline, lineWidth: 0.5))
            .padding(4)
    }

    /// 卡片上是插画角上的小胶囊，紧凑的一行里是不带底的灰字（不为装饰画框）
    @ViewBuilder
    func markStyle(_ place: DeskMarkPlace) -> some View {
        switch place {
        case .scene: sceneBadge()
        case .inline: font(.caption2.weight(.medium)).foregroundStyle(.secondary)
        }
    }
}

/// 「额度用完了，16:00 恢复 · 即将用完」（新建会话里挑账号的那一行）：灰字，和 Mac App 一样不给状态上色（绿只表示在用，
/// 颜色在头像、记号上）；给了 prefix 的（第三方 API 账号）前面是「第三方 API · 」
struct MoodLine: View {
    let mood: AccountMood
    var prefix: String?
    let now: Double

    var body: some View {
        let state = Text(Self.text(mood, now: now)).foregroundStyle(.secondary)
        Group {
            if let prefix {
                Text("\(Text(prefix).foregroundStyle(.secondary))\(Text(" · ").foregroundStyle(.tertiary))\(state)")
            } else {
                state
            }
        }
        .font(.caption)
        .twoLines()
    }

    static func text(_ m: AccountMood, now: Double) -> String {
        var s = Texts.mood(m, now: now)
        if m.nearLimit { s += " · 即将用完" }
        if m.useFirst != nil { s += " · 建议先用" }
        return s
    }

}
