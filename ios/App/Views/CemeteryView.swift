import CcaRemoteKit
import SwiftUI

/// 一台电脑上的 Claude 墓碑（Mac App 的 CemeteryContent；「账号风控」页切换过来的那一样，说明、切换在 RiskView）：Claude 账号一般能用多久。
/// 从上往下：夜景（坡是存活率，碑是已封号的，灯是没被封的：`CemeteryCard`，和 Mac App 共用）；分组对比（按套餐、按来源各一张小的，点一组整页只看它）；
/// 几格数字；已封号的、在用的、已移出或删除的各一个列表，允许远程管理时套餐、来源、属于哪个 Team 在这里标。数字都是电脑上算好的，说法在 `Texts.cemetery…`，和 Mac 的一样。
struct CemeteryContent: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    let peer: Peer
    let host: HostStatus
    let cemetery: HostCemetery
    let now: Double
    /// 滚到页上的这一样：夜景（`scene`）、列表里的一行（账号的编号）
    let scroll: (String, UnitPoint) -> Void
    /// 从夜景上点过来的那一行：亮一下
    @State private var lit: String?

    /// 夜景在页上的编号
    static let scene = "cemetery-scene"

    var body: some View {
        let all = cemetery, axis = model.cemeteryAxis
        let group = model.cemeteryGroupID.flatMap { id in all.groups(axis).first { $0.id == id } }
        let cm = group.map { all.only($0, by: axis) } ?? all, markable = all.grouped && model.manageable(peer)
        // 在用的灯飘在哪儿照现在的时间算，一小时挪一次：页面每分钟更新一次，每次都挪的话整张夜景每次都要重摆
        let hour = (now / 3600).rounded(.down) * 3600, whole = CemeteryScene(all, now: hour), longest = whole.longest
        VStack(alignment: .leading, spacing: 10) {
            CemeteryHero(cemetery: cm, scene: group == nil ? whole : CemeteryScene(cm, now: hour), group: group, now: now, reveal: reveal)
                .id(group?.id ?? "")
                .transition(.opacity)
            Text(Texts.cemeteryRateNote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .id(Self.scene)
        .task {
            guard let to = model.cemeteryScroll else { return }
            model.cemeteryScroll = nil
            try? await Task.sleep(for: .milliseconds(800))   // 等列表补齐
            scroll(to, to == "end" ? .bottom : .top)
        }
        if all.grouped { CemeteryCompare(cemetery: all, whole: whole, group: group, now: hour, markable: markable, pick: pick).id("compare") }
        if cm.stats.bannedAccounts > 0 { CemeteryFigures(stats: cm.stats) }
        Staged(total: cm.tombs.count + cm.active.count + cm.retired.count, spacing: 22) { room in
            CemeteryTombsSection(peer: peer, cemetery: cm, room: room, whole: group == nil, now: now, longest: longest, markable: markable, lit: lit)
                .id("tombs")
            let active = cm.active.prefix(max(room - cm.tombs.count, 0)), retired = cm.retired.prefix(max(room - cm.tombs.count - cm.active.count, 0))
            if cm.stats.activeAccounts > 0, !active.isEmpty {
                CemeteryListSection("在用（\(cm.stats.activeAccounts)）", rest: Texts.cemeteryRest(cm.stats.activeAccounts, cm.active.count), items: Array(active)) { item in
                    CemeteryActiveRow(item, on: peer, account: host.accounts.first { $0.id == item.id }, now: now, longest: longest, markable: markable)
                }
            }
            if !retired.isEmpty {
                CemeteryListSection("已移出或删除（\(cm.stats.retiredAccounts)）",
                                    note: Texts.cemeteryRetiredNote + (model.manageable(peer) ? Texts.cemeteryRetiredMark : ""),
                                    rest: Texts.cemeteryRest(cm.stats.retiredAccounts, cm.retired.count), items: Array(retired)) {
                    CemeteryGoneRow($0, on: peer, now: now, longest: longest, markable: markable, lit: lit == $0.id)
                }
            }
        }
        Color.clear.frame(height: 0).padding(.top, -22).id("end")
    }

    /// 点一组只看它，再点一次看全部；换了哪一组在最上面看，滚回去
    private func pick(_ id: String) {
        withAnimation(motion(.easeInOut(duration: 0.35))) {
            model.cemeteryGroupID = model.cemeteryGroupID == id ? nil : id
            scroll(Self.scene, .top)
        }
    }

    /// 点了夜景上的一块碑、一盏灯：在用的去它的账号页，别的滚到列表里它那一行
    private func reveal(_ id: String) {
        if cemetery.active.contains(where: { $0.id == id }) { return model.showAccount(AccountRef(pid: peer.pid, id: id)) }
        withAnimation(motion(.snappy)) { scroll(id, .center) }
        lit = id
        Task {
            try? await Task.sleep(for: .seconds(1.8))
            if lit == id { withAnimation(motion(.easeOut(duration: 0.5))) { lit = nil } }
        }
    }
}

extension CemeteryScene {
    /// 照电脑给的这一份画（全部的，或者选中的一组的）；在用的用了多久照现在的时间算
    init(_ cm: HostCemetery, now: Double) {
        self.init(
            stones: cm.tombs.map { t in
                Stone(id: t.id, name: t.name, secs: t.lifespanSecs.map(Double.init), spent: Double(t.cents),
                      span: t.lifespanSecs.map(Texts.cemeteryShortSpan) ?? "", tier: t.planTier)
            },
            lanterns: cm.active.compactMap { a in a.bornEpoch.map { Lantern(id: a.id, name: a.name, secs: max(now - $0, 0), gone: false) } }
                + cm.retired.compactMap { t in t.lifespanSecs.map { Lantern(id: t.id, name: t.name, secs: Double($0), gone: true) } },
            drops: cm.stats.curve.map { Drop(secs: $0.secs, pct: $0.pct) },
            rates: cm.stats.rates)
    }
}

// MARK: 夜景

private struct CemeteryHero: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let cemetery: HostCemetery
    let scene: CemeteryScene
    let group: HostCemetery.Group?
    let now: Double
    let reveal: (String) -> Void

    var body: some View {
        let stats = cemetery.stats, text = Texts.cemeteryAccounts(stats)
        let moves = !reduceMotion && !ProcessInfo.processInfo.isLowPowerModeEnabled
        CemeteryCard(scene: scene, words: words(stats), motion: moves, point: point, open: open) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 8) {
                    if let group { chip(group) }
                    Text(group == nil || stats.totalAccounts > 0 ? text.0 : Texts.cemeteryGroupCounts(stats))
                        .font(.title3.weight(.semibold))
                        .monospacedDigit()
                        .accessibilityHidden(true)   // 读屏念 `spoken` 那一整句
                }
                if group == nil { Text(text.1).font(.footnote).foregroundStyle(.white.opacity(0.7)).monospacedDigit().accessibilityHidden(true) }
            }
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .dynamicTypeSize(...DynamicTypeSize.xLarge)   // 上面写字的那一段就这么高
        }
        .clipShape(RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
    }

    /// 只看着哪一组；点了回到全部账号
    private func chip(_ g: HostCemetery.Group) -> some View {
        Button {
            withAnimation(motion(.easeInOut(duration: 0.35))) { model.cemeteryGroupID = nil }
        } label: {
            HStack(spacing: 5) {
                CemeteryGroupMark(axis: model.cemeteryAxis, id: g.id, size: 11)
                Text(g.label).font(.subheadline.weight(.semibold))
                Image(systemName: "xmark").font(.system(size: 9, weight: .bold)).foregroundStyle(.white.opacity(0.7))
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .background(Capsule().fill(.white.opacity(0.16)))
            .padding(.vertical, 6)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.vertical, -6)
        .accessibilityLabel(Texts.cemeteryAll)
    }

    private func words(_ s: HostCemetery.Stats) -> CemeteryWords {
        CemeteryWords(rates: Texts.cemeteryRates(s), rate: Texts.cemeteryRateLabel, span: Texts.cemeterySpanLabel, stone: Texts.cemeteryStoneLabel,
                      lantern: Texts.cemeteryLanternLabel, gone: Texts.cemeteryGoneLabel, spoken: Texts.cemeterySceneLabel(s))
    }

    private func point(_ f: CemeteryLayout.Focus) -> (title: String, lines: [String])? {
        switch f {
        case .ground(let secs):
            let said = Texts.cemeteryReading(secs: secs, pct: scene.pct(at: secs))
            return (said.1, [said.0])
        case .stone(let id), .lantern(let id):
            if let t = (cemetery.tombs + cemetery.retired).first(where: { $0.id == id }) { return (t.name, Texts.cemeteryPointed(t) + [Texts.cemeteryTapAgain]) }
            return cemetery.active.first { $0.id == id }.map { ($0.name, Texts.cemeteryPointed($0, now: now) + [Texts.cemeteryTapAgain]) }
        }
    }

    private func open(_ f: CemeteryLayout.Focus) {
        switch f {
        case .stone(let id), .lantern(let id): reveal(id)
        case .ground: break
        }
    }
}

// MARK: 分组对比

/// 一组的记号：套餐是档位的小徽记，来源是一个图标；没标记的是问号
private struct CemeteryGroupMark: View {
    let axis: HostCemetery.Axis
    let id: String
    let size: CGFloat

    var body: some View {
        if let tier {
            TierMark(tier: tier, size: size)
        } else {
            Image(systemName: Self.symbol(id)).font(.system(size: size * 0.92, weight: .semibold)).foregroundStyle(.secondary).accessibilityHidden(true)
        }
    }

    private var tier: String? { axis == .plan ? ["pro": "standard", "max": "advanced", "ultra": "premium"][id] : nil }

    static func symbol(_ id: String) -> String {
        switch id {
        case "own": return "leaf.fill"
        case "bought": return "cart.fill"
        case HostCemetery.unmarked: return "questionmark.circle"
        default: return "ellipsis.circle"
        }
    }
}

/// 按套餐、按来源各分几组，一组一张小的夜景，横轴和碑的大小是同一个标准；点一组，整页只看它。没标记的不占一格：下面说一句还有几个，点了只看它们
private struct CemeteryCompare: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    @Environment(\.dynamicTypeSize) private var size
    let cemetery: HostCemetery
    /// 全部账号的那一张：横轴和碑的大小照它
    let whole: CemeteryScene
    let group: HostCemetery.Group?
    /// 照哪一刻画（一小时换一次）
    let now: Double
    let markable: Bool
    let pick: (String) -> Void

    var body: some View {
        let axis = model.cemeteryAxis, all = cemetery.groups(axis), none = HostCemetery.unmarked
        let unmarked = all.first { $0.id == none }?.stats.totalAccounts ?? 0
        VStack(alignment: .leading, spacing: 12) {
            SideOrBelow(gap: 8, below: 10) {
                Text(Texts.cemeteryCompare)
                    .font(.title3.weight(.semibold))
                    .oneLine()
                    .accessibilityAddTraits(.isHeader)
            } right: {
                Picker(Texts.cemeteryCompare, selection: Binding(get: { axis }, set: { a in withAnimation(motion(.snappy)) { model.cemeteryAxis = a } })) {
                    ForEach(HostCemetery.Axis.allCases, id: \.self) { Text(Texts.cemeteryAxisLabel($0)).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
            }
            if axis == .source && unmarked == cemetery.stats.totalAccounts {
                CemeteryNote(Texts.cemeteryNoSource(markable: markable))
            } else {
                // 再窄的话小图下面那四个百分数挤在一起；字调大以后一张要宽些
                EvenGrid(minWidth: 130 + 100 * size.scale(.caption1), spacing: 12, full: true) {
                    ForEach(all.filter { $0.id != none }) { g in
                        CemeteryGroupCard(axis: axis, group: g, scene: CemeteryScene(cemetery.only(g, by: axis), now: now), longest: whole.longest, most: whole.most,
                                          on: group?.id == g.id) { pick(g.id) }
                    }
                }
                if unmarked > 0 {
                    VStack(alignment: .leading, spacing: 6) {
                        CemeteryNote(Texts.cemeteryUnmarked(axis, unmarked))
                        Button(group?.id == none ? Texts.cemeteryAll : Texts.cemeteryOnlyUnmarked) { pick(none) }
                            .font(.callout)
                    }
                }
            }
        }
    }
}

private struct CemeteryGroupCard: View {
    let axis: HostCemetery.Axis
    let group: HostCemetery.Group
    let scene: CemeteryScene
    let longest: Double
    let most: Double
    let on: Bool
    let pick: () -> Void

    /// 小图多高
    private static let hill: CGFloat = 84
    /// 卡片里至少这么宽，几个在用、几个已封号才和名字写在一行，下面两样也排一行：两张一排时都竖着排，不会一张一个样
    private static let wide: CGFloat = 300

    var body: some View {
        let s = group.stats, empty = s.totalAccounts == 0
        let shape = RoundedRectangle(cornerRadius: Radius.tile, style: .continuous)
        Button(action: pick) {
            VStack(alignment: .leading, spacing: 9) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) {
                        name.ownWidth()
                        Spacer(minLength: 8)
                        counts(s).ownWidth()
                    }
                    .frame(minWidth: Self.wide)
                    VStack(alignment: .leading, spacing: 5) {
                        name
                        counts(s).minimumScaleFactor(0.8)
                    }
                }
                CemeteryMini(scene: scene, longest: longest, most: most)
                    .equatable()
                    .frame(height: Self.hill)
                    .clipShape(RoundedRectangle(cornerRadius: Radius.inner, style: .continuous))
                    .opacity(empty ? 0.45 : 1)
                rates(s)
                facts(s, empty: empty)
            }
            .padding(12)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)   // 一排几张时一样高
            .background(shape.fill(Surface.tile))
            .overlay(shape.strokeBorder(Color.accentColor, lineWidth: on ? 2 : 0))
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .disabled(empty)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(group.label)
        .accessibilityValue(Texts.cemeteryGroupLabel(s))
        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
    }

    private var name: some View {
        HStack(spacing: 6) {
            CemeteryGroupMark(axis: axis, id: group.id, size: 12)
            Text(group.label).font(.headline).oneLine()
        }
    }

    private func counts(_ s: HostCemetery.Stats) -> some View {
        Text(Texts.cemeteryGroupCounts(s)).font(.caption).foregroundStyle(.secondary).monospacedDigit().oneLine()
    }

    /// 四处的存活率，写在小图上那四个点的下面
    private func rates(_ s: HostCemetery.Stats) -> some View {
        GeometryReader { geo in
            CemeteryGroupRates(stats: s, scene: scene, longest: longest, most: most, size: CGSize(width: geo.size.width, height: Self.hill))
        }
        .frame(height: 30)
    }

    /// 被封前用了多久、平均花了多少：放得下就排一行
    @ViewBuilder
    private func facts(_ s: HostCemetery.Stats, empty: Bool) -> some View {
        let facts = Texts.cemeteryGroupFacts(s)
        if s.bannedAccounts == 0 {
            if !empty { Text(Texts.cemeteryNoneBanned).font(.caption).foregroundStyle(.secondary) }
        } else {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 12) {
                    ForEach(facts, id: \.0) { f in
                        fact(f).ownWidth()
                        if f.0 != facts.last?.0 { Spacer(minLength: 0) }
                    }
                }
                .frame(minWidth: Self.wide)
                VStack(alignment: .leading, spacing: 4) { ForEach(facts, id: \.0) { fact($0) } }
            }
        }
    }

    private func fact(_ f: (String, String)) -> some View {
        Text("\(Text(f.0).foregroundStyle(.secondary)) \(Text(f.1).fontWeight(.semibold).monospacedDigit())").font(.caption).oneLine()
    }
}

/// 单独一个视图：页面滚动时 GeometryReader 里面每一帧都重来一遍，宽度没变就到此为止
private struct CemeteryGroupRates: View {
    let stats: HostCemetery.Stats
    let scene: CemeteryScene
    let longest: Double
    let most: Double
    /// 上面那张小图多大
    let size: CGSize

    var body: some View {
        let l = CemeteryLayout(scene, size: size, mini: true, longest: longest, most: most)
        ZStack(alignment: .topLeading) {
            ForEach(Array(zip(CemeteryScene.marks, Texts.cemeteryRates(stats)).enumerated()), id: \.offset) { _, m in
                VStack(spacing: 2) {
                    Text(m.1.1).font(.system(size: l.zone < 48 ? 10 : 13, weight: .semibold)).monospacedDigit()
                    Text(m.1.0).font(.system(size: l.zone < 48 ? 9 : 10)).foregroundStyle(.secondary)
                }
                .fixedSize()
                .frame(width: 0)
                .offset(x: l.x(m.0))
            }
        }
    }
}

// MARK: 几格数字

/// 有账号被封了才有：「48 小时内被封」和「封号前的折合金额」
private struct CemeteryFigures: View {
    let stats: HostCemetery.Stats

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            CemeteryTile("48 小时内被封", systemImage: "bolt.fill", text: Texts.cemeteryEarly(stats))
            if let cost = Texts.cemeteryCost(stats) {
                CemeteryTile("封号前的折合金额", systemImage: "dollarsign.circle.fill", text: cost)
            }
        }
    }
}

/// 一格：标题、大字一行、小字一行
private struct CemeteryTile: View {
    let title: String
    let systemImage: String
    let text: (String, String)

    init(_ title: String, systemImage: String, text: (String, String)) {
        self.title = title
        self.systemImage = systemImage
        self.text = text
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: systemImage).font(.caption.weight(.semibold))
                Text(title).font(.caption.weight(.medium))
            }
            .foregroundStyle(.secondary)
            Text(text.0)
                .font(.title3.weight(.semibold))
                .monospacedDigit()
                .fixedSize(horizontal: false, vertical: true)
            Text(text.1)
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        .accessibilityElement(children: .combine)
    }
}

// MARK: 列表

private struct CemeteryNote: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.callout)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// 一节列表：标题、一句说明、几行放在一张卡片里、没列全的说一句
private struct CemeteryListSection<Item: Identifiable, Row: View>: View where Item.ID == String {
    let title: String
    let note: String?
    let rest: String?
    let items: [Item]
    let row: (Item) -> Row

    init(_ title: String, note: String? = nil, rest: String? = nil, items: [Item], @ViewBuilder row: @escaping (Item) -> Row) {
        self.title = title
        self.note = note
        self.rest = rest
        self.items = items
        self.row = row
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            if let note { CemeteryNote(note) }
            CemeteryRows(items: items, rest: rest, row: row)
        }
    }
}

private struct CemeteryRows<Item: Identifiable, Row: View>: View where Item.ID == String {
    let items: [Item]
    let rest: String?
    let row: (Item) -> Row

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.tile, style: .continuous)
        VStack(alignment: .leading, spacing: 10) {
            if !items.isEmpty {
                VStack(spacing: 0) {
                    ForEach(Array(items.enumerated()), id: \.element.id) { i, item in
                        if i > 0 { Divider().padding(.leading, 56) }
                        row(item).id(item.id)
                    }
                }
                .background(shape.fill(Surface.tile))
                .clipShape(shape)
            }
            if let rest {
                Text(rest).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// 「已封号」：能换先后，没有时说怎么记
private struct CemeteryTombsSection: View {
    let peer: Peer
    let cemetery: HostCemetery
    /// 现在能建几行（见 `Staged`）
    let room: Int
    /// 是全部账号的，不是选中的一组的
    let whole: Bool
    let now: Double
    let longest: Double
    let markable: Bool
    let lit: String?
    @State private var order: HostCemetery.SortOrder = .recent

    var body: some View {
        let sorted = cemetery.sortedTombs(by: order), n = cemetery.stats.bannedAccounts
        VStack(alignment: .leading, spacing: 10) {
            SideOrBelow(spacing: nil, gap: 8, alignment: .firstTextBaseline) {
                Text(n == 0 ? "已封号" : "已封号（\(n)）")
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
            } right: {
                if sorted.count > 1 {
                    Menu {
                        Picker("排序", selection: $order) {
                            ForEach(HostCemetery.SortOrder.allCases, id: \.self) { Text(Texts.cemeterySortLabel($0)).tag($0) }
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(Texts.cemeterySortLabel(order))
                            Image(systemName: "chevron.up.chevron.down").imageScale(.small)
                        }
                        .font(.caption.weight(.medium))
                    }
                    .buttonStyle(.bordered)
                    .buttonBorderShape(.capsule)
                    .controlSize(.small)
                }
            }
            if n == 0 {
                CemeteryNote(whole ? Texts.cemeteryNoBans : Texts.cemeteryNoBansHere)
            } else {
                if sorted.contains(where: \.protected) { CemeteryNote(Texts.cemeteryBannedNote) }
                if markable, cemetery.teamless > 0 { CemeteryNote(Texts.cemeteryTeamless(cemetery.teamless)) }
                CemeteryRows(items: Array(sorted.prefix(room)), rest: Texts.cemeteryRest(n, sorted.count)) {
                    CemeteryGoneRow($0, on: peer, now: now, longest: longest, markable: markable, lit: lit == $0.id)
                }
                if sorted.contains(where: { $0.lifespanSecs != nil }) {
                    Text(Texts.cemeteryLifeHelp).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }
}

/// 不在用了的一个账号：叫什么、什么套餐、哪来的、花了多少、用了多久、为什么；允许远程管理时，在那台电脑上标记的封号能撤销（「⋯」里），
/// 已移出或删除的能补标记
private struct CemeteryGoneRow: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let item: HostCemetery.TombItem
    /// 哪几天、为什么；补标记之前问的那句。不带着现在几点：每分钟更新一次时，话没变的行不用重画
    let said: String
    let ask: String
    let longest: Double
    let markable: Bool
    let lit: Bool
    @State private var marking = false

    init(_ item: HostCemetery.TombItem, on peer: Peer, now: Double, longest: Double, markable: Bool, lit: Bool) {
        self.peer = peer
        self.item = item
        said = Texts.cemeteryGone(item, now: now)
        ask = Texts.cemeteryMarkAsk(item, now: now)
        self.longest = longest
        self.markable = markable
        self.lit = lit
    }

    var body: some View {
        let banned = item.status == "banned", able = model.manageable(peer)
        VStack(alignment: .leading, spacing: 9) {
            CemeteryRowTop(name: item.name, cents: item.cents, requests: item.requests) {
                CemeteryRowIcon(kind: banned ? .stone : .gone, tier: item.planTier)
            } marks: {
                CemeteryMarks(peer: peer, account: item.id, plan: item.plan, tier: item.planTier, planGroup: item.planGroup, planMarked: item.planMarked,
                              planMarkable: true, source: item.source, team: item.team, markable: markable)
            } last: {
                if able, let undo = item.tombstoneID { more(undo) }
            }
            CemeteryLife(secs: item.lifespanSecs, longest: longest, color: banned ? .red : .secondary)
            Text(said)
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .fixedSize(horizontal: false, vertical: true)
            if item.protected || (able && !banned) {
                SideOrBelow {
                    if item.protected { Tag(text: "30 天保护期内", color: .orange) }
                } right: {
                    if able && !banned {
                        Button("标记为已封号…") { marking = true }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .disabled(model.manageBlocked(peer) != nil)
                    }
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(Color.accentColor.opacity(lit ? 0.16 : 0))
        .accessibilityElement(children: .contain)
        .alert("标记为已封号", isPresented: $marking) {
            Button("标记为已封号", role: .destructive) { model.manage(.riskBan(account: item.id), on: peer) }
            Button("取消", role: .cancel) {}
        } message: {
            Text(ask)
        }
    }

    private func more(_ undo: String) -> some View {
        Menu {
            Button("撤销封号标记", systemImage: "arrow.uturn.backward") { model.manage(.riskUnbanTomb(tool: "claude", tomb: undo), on: peer) }
        } label: {
            Image(systemName: "ellipsis")
                .font(.callout.weight(.semibold))
                .foregroundStyle(.secondary)
                .frame(minWidth: 24, minHeight: 24)
                .contentShape(Rectangle().inset(by: -8))
                .accessibilityLabel("更多")
        }
        .rowMenu()
        .disabled(model.manageBlocked(peer) != nil)
    }
}

/// 在用的一个账号：点了去它的账号页
private struct CemeteryActiveRow: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let item: HostCemetery.ActiveAccount
    let account: AccountStatus?
    /// 从哪天开始用、用了多久（满一小时的只数整小时，写出来的也只到小时）。不带着现在几点，同上
    let said: String
    let used: Int?
    let longest: Double
    let markable: Bool

    init(_ item: HostCemetery.ActiveAccount, on peer: Peer, account: AccountStatus?, now: Double, longest: Double, markable: Bool) {
        self.peer = peer
        self.item = item
        self.account = account
        said = Texts.cemeteryActive(item, now: now)
        used = item.bornEpoch.map { born in
            let secs = Int(max(now - born, 0))
            return secs < 3600 ? secs : secs / 3600 * 3600
        }
        self.longest = longest
        self.markable = markable
    }

    var body: some View {
        let open = { model.showAccount(AccountRef(pid: peer.pid, id: item.id)) }
        VStack(alignment: .leading, spacing: 9) {
            CemeteryRowTop(name: item.name, cents: item.cents, requests: item.requests) {
                if let account {
                    AccountAvatar(account: account, size: 32)
                } else {
                    Circle().fill(Color.secondary.opacity(0.2)).frame(width: 32, height: 32)
                }
            } marks: {
                CemeteryMarks(peer: peer, account: item.id, plan: item.plan, tier: item.planTier, planGroup: item.planGroup, planMarked: item.planMarked,
                              planMarkable: item.planMarkable, source: item.source, markable: markable)
            } last: {
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .cappedSize()
                    .frame(width: 24, height: 24)
                    .accessibilityHidden(true)
            }
            CemeteryLife(secs: used, longest: longest, color: .green)
            Text(said)
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: "打开账号", open)
    }
}

/// 一行最前面的小图：夜色的底上一块碑、一盏灭了的灯
private struct CemeteryRowIcon: View {
    let kind: CemeteryPainter.Glyph
    let tier: String

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.small, style: .continuous)
        shape.fill(LinearGradient(colors: [Color(hex: 0x141D49), Color(hex: 0x3B336F)], startPoint: .top, endPoint: .bottom))
            .overlay { CemeteryGlyph(kind: kind, tier: tier, height: kind == .stone ? 25 : 21).offset(y: kind == .stone ? 2.5 : 0) }
            .clipShape(shape)
            .frame(width: 32, height: 32)
            .accessibilityHidden(true)
    }
}

/// 一行的上半：图标；名字，下面是套餐、来源、属于哪个 Team（一行排不下的换行）；花了多少；最右边的「⋯」、箭头。系统的字号调大以后，
/// 花了多少写到名字下面
private struct CemeteryRowTop<Icon: View, Marks: View, Last: View>: View {
    let name: String
    let cents: Int
    let requests: Int
    @ViewBuilder let icon: Icon
    @ViewBuilder let marks: Marks
    @ViewBuilder let last: Last

    var body: some View {
        RoomFor(fixed: 80, text: 200) { tall in
            HStack(alignment: .top, spacing: 6) {
                icon
                VStack(alignment: .leading, spacing: 6) {
                    Text(name).font(.callout.weight(.semibold)).oneLine().truncationMode(.middle)
                    ChipFlow(spacing: 6) { marks }
                    if tall { CemeteryAmount(cents: cents, requests: requests, below: true) }
                }
                .padding(.leading, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                if !tall { CemeteryAmount(cents: cents, requests: requests) }
                last
            }
        }
    }
}

/// 用了多久：几天，右边一条分五格的（48 小时内、2～7 天、7～14 天、14～30 天、30 天以上，和夜景的横轴一样），走到哪儿填到哪儿
private struct CemeteryLife: View {
    let secs: Int?
    let longest: Double
    let color: Color
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 10) {
            Text(secs.map(Texts.cemeteryShortSpan) ?? "—")
                .font(.callout.weight(.semibold))
                .monospacedDigit()
                .lineLimit(1)
                .foregroundStyle(secs == nil ? .secondary : .primary)
                .frame(minWidth: 58 * size.scale(.callout), alignment: .leading)
            CemeterySpanBar(secs: secs.map(Double.init), longest: longest, color: color, gap: 3, least: 5).frame(height: 6)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(secs.map { "用了 " + Texts.cemeteryShortSpan($0) } ?? Texts.cemeteryNoUse)
    }
}

/// 花了多少、几次请求；没有用量记录的不写
private struct CemeteryAmount: View {
    let cents: Int
    let requests: Int
    /// 写在名字下面：靠左，比这一块宽的缩小一点
    var below = false

    var body: some View {
        if requests > 0 {
            VStack(alignment: below ? .leading : .trailing, spacing: 3) {
                Text(Texts.money(cents: cents))
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
                Text("\(Texts.grouped(requests)) 次请求")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
            .lineLimit(1)
            .minimumScaleFactor(below ? 0.6 : 1)
            .fixedSize(horizontal: !below, vertical: true)
        }
    }
}

// MARK: 标记套餐、来源、属于哪个 Team

/// 一个账号的套餐和来源：能标的点了选，标不了的（在用的，套餐照官方的账号信息；只看的手机）是普通的徽章。电脑上的 cca 说不准来自哪个 Team 的，
/// 能标时后面再加一个
private struct CemeteryMarks: View {
    let peer: Peer
    let account: String
    let plan: String
    let tier: String
    let planGroup: String
    let planMarked: Bool
    let planMarkable: Bool
    let source: String
    var team: HostCemetery.TeamPick?
    let markable: Bool

    var body: some View {
        if markable && planMarkable {
            CemeteryMarkMenu(peer: peer, account: account, item: .plan, value: planGroup, text: plan, marked: planMarked)
        } else if !plan.isEmpty {
            PlanBadge(plan: plan, tier: tier)
        }
        let from = Texts.cemeterySourceName(source)
        if markable {
            CemeteryMarkMenu(peer: peer, account: account, item: .source, value: source, text: from, marked: source != HostCemetery.unmarked)
        } else if !from.isEmpty {
            CemeteryChip(item: .source, id: source, text: from)
        }
        if markable, let team {
            CemeteryMarkMenu(peer: peer, account: account, item: .team, value: team == .this ? team.rawValue : "", text: nil, marked: team == .this)
        }
    }
}

/// 标一项的菜单：标过的、看得出来的写着是什么，别的是虚线框的「标记套餐」「标记来源」「属于哪个 Team」
private struct CemeteryMarkMenu: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let account: String
    let item: HostCemetery.MarkItem
    let value: String
    /// 官方的账号信息里看得出来的写法（Max 5x）；nil 照选的那一样叫什么写
    let text: String?
    /// 是人标的：能清掉
    let marked: Bool

    var body: some View {
        // 刚标的、排着队的先照选的显示
        let mine = model.cemeteryMarked(account, item, on: peer)
        let id = mine ?? value, team = Texts.nonEmpty(model.status(peer)?.team?.name) ?? peer.team ?? ""
        let name = { (c: String) in Texts.cemeteryMarkName(item, c, team: team) }
        let shown = (mine == nil ? text : nil) ?? (item.choices.contains(id) ? name(id) : "")
        let clearable = mine.map { !$0.isEmpty } ?? marked
        Menu {
            ForEach(item.choices, id: \.self) { c in
                Button {
                    if c != id || !clearable { model.markCemetery(account, item, c, on: peer) }
                } label: {
                    if c == id { Label(name(c), systemImage: "checkmark") } else { Text(name(c)) }
                }
            }
            if clearable {
                Divider()
                Button(Texts.cemeteryClearMark, role: .destructive) { model.markCemetery(account, item, "", on: peer) }
            }
        } label: {
            CemeteryChip(item: item, id: id, text: shown.isEmpty ? Texts.cemeteryMarkLabel(item) : shown, empty: shown.isEmpty, menu: true)
                .padding(.vertical, 9)
                .contentShape(Rectangle())
        }
        .rowMenu()
        .padding(.vertical, -9)
        .disabled(!model.canMark(peer))
        .accessibilityLabel(shown.isEmpty ? Texts.cemeteryMarkLabel(item) : "\(Texts.cemeteryMarkLabel(item))，现在是\(shown)")
    }
}

/// 和 `PlanBadge` 一样的小胶囊；能点开的右边一个小箭头，还没标的是虚线框
private struct CemeteryChip: View {
    let item: HostCemetery.MarkItem
    let id: String
    let text: String
    var empty = false
    var menu = false
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 4) {
            if !empty {
                if let axis = HostCemetery.Axis(rawValue: item.rawValue) {
                    CemeteryGroupMark(axis: axis, id: id, size: 9)
                } else {
                    Image(systemName: "person.2.fill").font(.system(size: 8, weight: .semibold)).foregroundStyle(.secondary)
                }
            }
            Text(text).font(.caption.weight(.medium)).foregroundStyle(.secondary).oneLine(2)
            if menu { Image(systemName: "chevron.down").font(.system(size: 7, weight: .bold)).foregroundStyle(.tertiary) }
        }
        .padding(.horizontal, 7)
        .frame(minHeight: 18)
        .background {
            if empty {
                PillShape(size).strokeBorder(Color.secondary.opacity(0.55), style: StrokeStyle(lineWidth: 0.8, dash: [3, 2]))
            } else {
                PillShape(size).fill(.quaternary.opacity(0.7))
            }
        }
        .accessibilityElement(children: .combine)
    }
}
