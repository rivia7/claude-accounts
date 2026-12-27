import SwiftUI

/// 「Claude 墓碑」（「账号风控」页切换过来的那一样，页头在 `RiskPage`；要 `hello.cemetery` 和 `state.cemetery`）：Claude 账号一般能用多久。
/// 从上往下：夜景（坡是存活率，碑是已封号的，灯是没被封的：`CemeteryCard`，和 iPhone App 共用）；分组对比（按套餐、按来源各一张小的，点一组整页只看它）；
/// 几格数字；已封号的、在用的、已移出或删除的各一个列表，套餐、来源在这里标，cca 说不准来自哪个 Team 的在这里选。数字都是 cca 算好的，说法在 `Texts.cemetery…`。
struct CemeteryContent: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motion
    let now: Double
    /// 滚到这一行
    let scroll: (String) -> Void
    /// 从夜景上点过来的那一行：亮一下
    private let lit = State<String?>(initialValue: nil)

    var body: some View {
        if let all = model.state?.cemetery, all.stats.totalAccounts > 0 {
            let group = model.cemeteryGroup
            let cm = group.map { all.only($0, by: model.cemeteryAxis) } ?? all
            let whole = CemeteryScene(all), longest = whole.longest
            VStack(alignment: .leading, spacing: 10) {
                CemeteryHero(cemetery: cm, scene: group == nil ? whole : CemeteryScene(cm), group: group, reveal: reveal)
                    .id(group?.id ?? "")
                    .transition(.opacity)
                CemeteryNote(Texts.cemeteryRateNote, font: .caption)
            }
            if all.grouped { CemeteryCompare(cemetery: all, whole: whole) }
            if cm.stats.bannedAccounts > 0 { CemeteryFigures(stats: cm.stats) }
            Staged(total: cm.tombs.count + cm.active.count + cm.retired.count, spacing: 24) { room in
                CemeteryTombsSection(cemetery: cm, room: room, now: now, longest: longest, lit: lit.wrappedValue)
                let active = cm.active.prefix(max(room - cm.tombs.count, 0)), retired = cm.retired.prefix(max(room - cm.tombs.count - cm.active.count, 0))
                if !active.isEmpty {
                    CemeteryListSection("在用（\(cm.active.count)）", items: Array(active)) {
                        CemeteryActiveRow(item: $0, said: Texts.cemeteryActive($0, now: now, used: false), longest: longest, markable: all.grouped)
                    }
                }
                if !retired.isEmpty {
                    CemeteryListSection("已移出或删除（\(cm.retired.count)）", note: Texts.cemeteryRetiredNote, items: Array(retired)) {
                        CemeteryGoneRow($0, in: all, now: now, longest: longest, lit: lit.wrappedValue == $0.id, action: 100)
                    }
                }
            }
        } else {
            ContentUnavailableView(Texts.cemeteryEmptyTitle, systemImage: "archivebox",
                                   description: Text(Texts.cemeteryEmptyText))
                .frame(maxWidth: .infinity)
                .padding(.vertical, 36)
        }
    }

    /// 点了夜景上的一块碑、一盏灯：在用的去它的账号页，别的滚到列表里它那一行
    private func reveal(_ id: String) {
        if model.state?.cemetery?.active.contains(where: { $0.id == id }) == true {
            return model.show(AccountRef(tool: .claude, key: id))
        }
        withMotion(motion) { scroll(id) }
        lit.wrappedValue = id
        Task {
            try? await Task.sleep(nanoseconds: 1_800_000_000)
            if lit.wrappedValue == id { withMotion(motion, .easeOut(duration: 0.5)) { lit.wrappedValue = nil } }
        }
    }
}

extension CemeteryScene {
    /// 照 cca 给的这一份画（全部的，或者选中的一组的）
    init(_ cm: StateCemetery) {
        self.init(
            stones: cm.tombs.map { t in
                Stone(id: t.id, name: t.name, secs: t.lifespanSecs.map(Double.init), spent: t.usd ?? 0,
                      span: t.lifespanSecs.map(Texts.cemeteryShortSpan) ?? "", tier: t.planTier.rawValue)
            },
            // 在用的灯飘在哪儿照整小时算：cca 每给一次状态都久了几分钟，每次都挪的话整张夜景每次都要重摆
            lanterns: cm.active.compactMap { a in a.ageSecs.map { Lantern(id: a.id, name: a.name, secs: Double($0 / 3600 * 3600), gone: false) } }
                + cm.retired.compactMap { t in t.lifespanSecs.map { Lantern(id: t.id, name: t.name, secs: Double($0), gone: true) } },
            drops: cm.stats.curve.map { Drop(secs: $0.secs, pct: $0.pct) },
            rates: cm.stats.rates)
    }
}

// MARK: 夜景

private struct CemeteryHero: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motion
    let cemetery: StateCemetery
    let scene: CemeteryScene
    let group: StateCemetery.Group?
    let reveal: (String) -> Void

    var body: some View {
        let stats = cemetery.stats, text = Texts.cemeteryAccounts(stats)
        CemeteryCard(scene: scene, words: words(stats), motion: moves, focus: start, point: point, open: open) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 10) {
                    if let group { chip(group) }
                    Text(group == nil || stats.totalAccounts > 0 ? text.0 : Texts.cemeteryGroupCounts(stats))
                        .font(.title2.weight(.semibold))
                        .monospacedDigit()
                        .accessibilityHidden(true)   // 读屏念 `spoken` 那一整句
                }
                if group == nil { Text(text.1).font(.callout).foregroundStyle(.white.opacity(0.7)).monospacedDigit().accessibilityHidden(true) }
            }
            .lineLimit(1)
            .minimumScaleFactor(0.8)
        }
        .clipShape(RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
    }

    /// 只看着哪一组；点了回到全部账号
    private func chip(_ g: StateCemetery.Group) -> some View {
        Button {
            withMotion(motion, .easeInOut(duration: 0.35)) { model.cemeteryGroupID = nil }
        } label: {
            HStack(spacing: 5) {
                CemeteryGroupMark(axis: model.cemeteryAxis, id: g.id, size: 11)
                Text(g.label).font(.callout.weight(.semibold))
                Image(systemName: "xmark").font(.system(size: 8, weight: .bold)).foregroundStyle(.white.opacity(0.7))
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(Capsule().fill(.white.opacity(0.16)))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .help(Texts.cemeteryAll)
        .accessibilityLabel(Texts.cemeteryAll)
    }

    private func words(_ s: CemeteryStats) -> CemeteryWords {
        CemeteryWords(rates: Texts.cemeteryRates(s), rate: Texts.cemeteryRateLabel, span: Texts.cemeterySpanLabel, stone: Texts.cemeteryStoneLabel,
                      lantern: Texts.cemeteryLanternLabel, gone: Texts.cemeteryGoneLabel, spoken: Texts.cemeterySceneLabel(s))
    }

    private var moves: Bool {
        #if DEBUG
        return motion && Snapshot.directory == nil   // 截图要的是展开以后的样子
        #else
        return motion
        #endif
    }

    private var start: CemeteryLayout.Focus? {
        #if DEBUG
        return Snapshot.cemeteryFocus.map { id in cemetery.tombs.contains { $0.id == id } ? .stone(id) : .lantern(id) }
        #else
        return nil
        #endif
    }

    private func point(_ f: CemeteryLayout.Focus) -> (title: String, lines: [String])? {
        switch f {
        case .ground(let secs):
            let said = Texts.cemeteryReading(secs: secs, pct: scene.pct(at: secs))
            return (said.1, [said.0])
        case .stone(let id), .lantern(let id):
            if let t = (cemetery.tombs + cemetery.retired).first(where: { $0.id == id }) { return (t.name, Texts.cemeteryPointed(t)) }
            return cemetery.active.first { $0.id == id }.map { ($0.name, Texts.cemeteryPointed($0)) }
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
    let axis: CemeteryAxis
    let id: String
    let size: CGFloat

    var body: some View {
        if let tier {
            TierMark(tier: tier, size: size)
        } else {
            Image(systemName: Self.symbol(axis, id)).font(.system(size: size * 0.92, weight: .semibold)).foregroundStyle(.secondary).accessibilityHidden(true)
        }
    }

    private var tier: PlanTier? {
        guard axis == .plan else { return nil }
        switch id {
        case "pro": return .standard
        case "max": return .advanced
        case "ultra": return .premium
        default: return nil
        }
    }

    static func symbol(_ axis: CemeteryAxis, _ id: String) -> String {
        switch id {
        case "own": return "leaf.fill"
        case "bought": return "cart.fill"
        case "unknown": return "questionmark.circle"
        default: return "ellipsis.circle"
        }
    }
}

/// 按套餐、按来源各分几组，一组一张小的夜景，横轴和碑的大小是同一个标准；点一组，整页只看它。没标记的不占一格：下面说一句还有几个，点了只看它们
private struct CemeteryCompare: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motion
    let cemetery: StateCemetery
    /// 全部账号的那一张：横轴和碑的大小照它
    let whole: CemeteryScene

    var body: some View {
        let axis = model.cemeteryAxis, all = cemetery.groups(axis), none = CemeteryPlan.unknown.rawValue
        let groups = all.filter { $0.id != none }, unmarked = all.first { $0.id == none }?.stats.totalAccounts ?? 0
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(Texts.cemeteryCompare) {
                Picker(Texts.cemeteryCompare, selection: Binding(get: { axis }, set: { a in withMotion(motion) { model.cemeteryAxis = a } })) {
                    ForEach(CemeteryAxis.allCases, id: \.self) { Text(Texts.cemeteryAxisLabel($0)).tag($0) }
                }
                .toolPickerStyle()
                .labelsHidden()
                .fixedSize()
            }
            if axis == .source && unmarked == cemetery.stats.totalAccounts {
                CemeteryNote(Texts.cemeteryNoSource)
            } else {
                EvenGrid(minWidth: 230, spacing: 12, full: true) {   // 再窄的话小图下面那四个百分数挤在一起
                    ForEach(groups) { g in
                        CemeteryGroupCard(axis: axis, group: g, scene: CemeteryScene(cemetery.only(g, by: axis)), longest: whole.longest, most: whole.most,
                                          on: model.cemeteryGroup?.id == g.id) { pick(g.id) }
                    }
                }
                if unmarked > 0 {
                    HStack(spacing: 8) {
                        CemeteryNote(Texts.cemeteryUnmarked(axis, unmarked))
                        Button(model.cemeteryGroup?.id == none ? Texts.cemeteryAll : Texts.cemeteryOnlyUnmarked) { pick(none) }
                            .buttonStyle(.link)
                            .font(.callout)
                    }
                }
            }
        }
    }

    /// 点一组只看它，再点一次看全部
    private func pick(_ id: String) {
        withMotion(motion, .easeInOut(duration: 0.35)) { model.cemeteryGroupID = model.cemeteryGroupID == id ? nil : id }
    }
}

private struct CemeteryGroupCard: View {
    let axis: CemeteryAxis
    let group: StateCemetery.Group
    let scene: CemeteryScene
    let longest: Double
    let most: Double
    let on: Bool
    let pick: () -> Void
    private let hover = State(initialValue: false)

    /// 卡片里至少这么宽（窗口窄、一行一张的时候），几个在用、几个已封号才和名字写在一行，下面两样也排一行
    private static let wide: CGFloat = 420

    var body: some View {
        let s = group.stats, empty = s.totalAccounts == 0
        let shape = RoundedRectangle(cornerRadius: Radius.tile, style: .continuous)
        Button(action: pick) {
            VStack(alignment: .leading, spacing: 9) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) {
                        name
                        Spacer(minLength: 8)
                        counts(s)
                    }
                    .frame(minWidth: Self.wide)
                    VStack(alignment: .leading, spacing: 9) {
                        name.frame(maxWidth: .infinity, alignment: .leading)
                        counts(s).minimumScaleFactor(0.85)
                    }
                }
                CemeteryMini(scene: scene, longest: longest, most: most)
                    .equatable()
                    .frame(height: 96)
                    .clipShape(RoundedRectangle(cornerRadius: Radius.inner, style: .continuous))
                    .opacity(empty ? 0.45 : 1)
                rates(s)
                Divider()
                if s.bannedAccounts == 0 && !empty { Text(Texts.cemeteryNoneBanned).font(.caption).foregroundStyle(.secondary) }
                ViewThatFits(in: .horizontal) {
                    facts(s, wide: true).frame(minWidth: Self.wide)
                    facts(s, wide: false)
                }
            }
            .padding(12)
            .background(shape.fill(Surface.tile))
            .background(shape.fill(Color.primary.opacity(hover.wrappedValue && !empty ? 0.04 : 0)))
            .overlay(shape.strokeBorder(on ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(Surface.hairline), lineWidth: on ? 2 : 0.5))
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .disabled(empty)
        .onHover { hover.wrappedValue = $0 }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(group.label)
        .accessibilityValue(Texts.cemeteryGroupLabel(s))
        .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
    }

    private var name: some View {
        HStack(spacing: 6) {
            CemeteryGroupMark(axis: axis, id: group.id, size: 12)
            Text(group.label).font(.headline)
        }
    }

    private func counts(_ s: CemeteryStats) -> some View {
        Text(Texts.cemeteryGroupCounts(s)).font(.caption).foregroundStyle(.secondary).monospacedDigit().lineLimit(1)
    }

    /// 被封前用了多久、平均花了多少：宽的排一行，窄的一样一行、数在右边对齐
    private func facts(_ s: CemeteryStats, wide: Bool) -> some View {
        let facts = Texts.cemeteryGroupFacts(s), rows = wide ? AnyLayout(HStackLayout(spacing: 12)) : AnyLayout(VStackLayout(spacing: 4))
        return rows {
            ForEach(facts, id: \.0) { name, value in
                HStack(spacing: 6) {
                    Text(name).foregroundStyle(.secondary)
                    if !wide { Spacer(minLength: 4) }
                    Text(value).fontWeight(.semibold).monospacedDigit()
                }
                if wide, name != facts.last?.0 { Spacer(minLength: 0) }
            }
        }
        .font(.caption)
        .lineLimit(1)
    }

    /// 四处的存活率，写在小图上那四个点的下面
    private func rates(_ s: CemeteryStats) -> some View {
        GeometryReader { geo in CemeteryGroupRates(stats: s, scene: scene, longest: longest, most: most, width: geo.size.width) }.frame(height: 28)
    }
}

/// 单独一个视图：页面滚动时 GeometryReader 里面每一帧都重来一遍，宽度没变就到此为止
private struct CemeteryGroupRates: View {
    let stats: CemeteryStats
    let scene: CemeteryScene
    let longest: Double
    let most: Double
    let width: CGFloat

    var body: some View {
        let l = CemeteryLayout(scene, size: CGSize(width: width, height: 96), mini: true, longest: longest, most: most)
        ZStack(alignment: .topLeading) {
            ForEach(Array(zip(CemeteryScene.marks, Texts.cemeteryRates(stats)).enumerated()), id: \.offset) { _, m in
                VStack(spacing: 2) {
                    Text(m.1.1).font(.system(size: l.zone < 42 ? 10 : 11, weight: .semibold)).monospacedDigit()
                    Text(m.1.0).font(.system(size: 9.5)).foregroundStyle(.secondary)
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
    let stats: CemeteryStats

    var body: some View {
        SectionColumns(minColumnWidth: 340, spacing: 14, evenHeights: true) {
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
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: systemImage).font(.caption.weight(.semibold))
                Text(title).font(.caption.weight(.medium))
            }
            .foregroundStyle(.secondary)
            Text(text.0)
                .font(.title3.weight(.semibold))
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.8)
            Text(text.1)
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        .overlay(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).strokeBorder(Surface.hairline, lineWidth: 0.5))
        .accessibilityElement(children: .combine)
    }
}

// MARK: 列表

/// 一节列表：标题、一句说明、几行放在一张卡片里
private struct CemeteryListSection<Item: Identifiable, Row: View>: View {
    let title: String
    let note: String?
    let items: [Item]
    let row: (Item) -> Row

    init(_ title: String, note: String? = nil, items: [Item], @ViewBuilder row: @escaping (Item) -> Row) {
        self.title = title
        self.note = note
        self.items = items
        self.row = row
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(title) { EmptyView() }
            if let note { CemeteryNote(note) }
            CemeteryRows(items: items, row: row)
        }
    }
}

private struct CemeteryNote: View {
    let text: String
    let font: Font
    init(_ text: String, font: Font = .callout) {
        self.text = text
        self.font = font
    }

    var body: some View {
        Text(text)
            .font(font)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

private struct CemeteryRows<Item: Identifiable, Row: View>: View {
    let items: [Item]
    let row: (Item) -> Row

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
        VStack(spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.element.id) { i, item in
                if i > 0 { Divider().padding(.leading, 58) }
                row(item).id(item.id)
            }
        }
        .background(shape.fill(Surface.tile))
        .clipShape(shape)
        .overlay(shape.strokeBorder(Surface.hairline, lineWidth: 0.5))
    }
}

/// 「已封号」：能换先后，没有时说怎么记
private struct CemeteryTombsSection: View {
    @Environment(AppModel.self) private var model
    let cemetery: StateCemetery
    /// 现在能建几行（见 `Staged`）
    let room: Int
    let now: Double
    let longest: Double
    let lit: String?

    var body: some View {
        let sorted = cemetery.sortedTombs(by: model.cemeterySort), undo = sorted.contains { $0.tombstoneID != nil }
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(sorted.isEmpty ? "已封号" : "已封号（\(sorted.count)）") {
                if sorted.count > 1 {
                    Menu {
                        ForEach(CemeterySortOrder.allCases, id: \.self) { order in
                            Button {
                                model.cemeterySort = order
                            } label: {
                                if model.cemeterySort == order {
                                    Label(Texts.cemeterySortLabel(order), systemImage: "checkmark")
                                } else {
                                    Text(Texts.cemeterySortLabel(order))
                                }
                            }
                        }
                    } label: {
                        Label("排序：\(Texts.cemeterySortLabel(model.cemeterySort))", systemImage: "arrow.up.arrow.down")
                    }
                    .glassMenu()
                }
            }
            if sorted.isEmpty {
                CemeteryNote(model.cemeteryGroup == nil ? Texts.cemeteryNoBans : Texts.cemeteryNoBansHere)
            } else {
                if sorted.contains(where: \.protected) { CemeteryNote(Texts.cemeteryBannedNote) }
                if cemetery.teamless > 0 { CemeteryNote(Texts.cemeteryTeamless(cemetery.teamless)) }
                CemeteryRows(items: Array(sorted.prefix(room))) {
                    CemeteryGoneRow($0, in: cemetery, now: now, longest: longest, lit: lit == $0.id, action: undo ? 34 : 0)
                }
            }
        }
    }
}

/// 不在用了的一个账号：叫什么、什么套餐、哪来的、用了多久、为什么；右边是用了多久的那一条和花了多少，能补标记的有按钮，撤销标记在「⋯」里
private struct CemeteryGoneRow: View {
    @Environment(AppModel.self) private var model
    let item: StateCemetery.TombItem
    /// 哪几天、为什么。不带着现在几点：每分钟更新一次时，话没变的行不用重画
    let said: String
    /// 能不能标套餐、来源，能选哪几个 Team 看它、选着的是哪个
    let markable: Bool
    let teams: [StateCemetery.Team]
    let picked: StateCemetery.Team?
    let longest: Double
    let lit: Bool
    /// 最右边留给按钮的（没有按钮的行也留着，前面几列才对得齐）
    let action: CGFloat

    init(_ item: StateCemetery.TombItem, in cemetery: StateCemetery, now: Double, longest: Double, lit: Bool, action: CGFloat) {
        self.item = item
        said = Texts.cemeteryGone(item, now: now, used: false)
        markable = cemetery.grouped
        teams = item.teamMarkable ? cemetery.teams : []
        picked = cemetery.pickedTeam(item)
        self.longest = longest
        self.lit = lit
        self.action = action
    }

    private var banned: Bool { item.status == .banned }

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            CemeteryRowIcon(kind: banned ? .stone : .gone, tier: item.planTier.rawValue)
            VStack(alignment: .leading, spacing: 5) {
                CemeteryRowHead(name: item.name, email: item.email) {
                    CemeteryMarks(who: item.who, name: item.name, plan: item.plan, tier: item.planTier, planGroup: item.planGroup, planMarked: item.planMarked,
                                  planMarkable: true, source: item.source, teams: teams, picked: picked, markable: markable)
                } tags: {
                    if item.protected { Tag(text: "30 天保护期内", color: .orange) }
                }
                Text(said)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 8)
            CemeteryLife(secs: item.lifespanSecs, longest: longest, color: banned ? .red : .secondary)
            CemeteryAmount(usd: item.usd, requests: item.requests)
            if action > 0 { button.frame(minWidth: action, alignment: .trailing).fixedSize() }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 11)
        .background(Color.accentColor.opacity(lit ? 0.16 : 0))
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder
    private var button: some View {
        if let id = item.tombstoneID {
            Menu {
                Button("撤销封号标记", systemImage: "arrow.uturn.backward") { model.unbanRiskTarget(tool: .claude, target: id, label: item.name) }
            } label: {
                Image(systemName: "ellipsis").accessibilityLabel("更多")
            }
            .glassMenu(arrow: false)
            .controlSize(.small)
            .disabled(model.riskBusy)
        } else if item.markable {
            Button("标记为已封号…") { model.markGoneBanned(item) }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.riskBusy)
        } else {
            Color.clear.frame(width: 1, height: 1)
        }
    }
}

/// 在用的一个账号：点了去它的账号页
private struct CemeteryActiveRow: View {
    @Environment(AppModel.self) private var model
    let item: StateCemetery.ActiveAccount
    let said: String
    let longest: Double
    let markable: Bool
    private let hover = State(initialValue: false)

    var body: some View {
        let ref = AccountRef(tool: .claude, key: item.key)
        HStack(spacing: 12) {
            Group {
                if let a = model.account(ref) {
                    AccountAvatar(account: a, size: 30, dot: 9)
                } else {
                    BadgeAvatar(badge: nil, size: 30)
                }
            }
            .frame(width: 32)
            VStack(alignment: .leading, spacing: 5) {
                CemeteryRowHead(name: item.name, email: item.email) {
                    CemeteryMarks(who: item.key, name: item.name, plan: item.plan, tier: item.planTier, planGroup: item.planGroup, planMarked: item.planMarked,
                                  planMarkable: item.planMarkable, source: item.source, markable: markable)
                } tags: { EmptyView() }
                Text(said)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            CemeteryLife(secs: item.ageSecs, longest: longest, color: .green)
            CemeteryAmount(usd: item.usd, requests: item.requests)
            Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary).accessibilityHidden(true)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 11)
        .contentShape(Rectangle())
        .onTapGesture { model.show(ref) }
        .background(hover.wrappedValue ? Color.primary.opacity(0.04) : Color.clear)
        .onHover { hover.wrappedValue = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: "打开账号") { model.show(ref) }
    }
}

/// 一行最前面的小图：夜色的底上一块碑、一盏灭了的灯
private struct CemeteryRowIcon: View {
    let kind: CemeteryPainter.Glyph
    let tier: String

    var body: some View {
        let night = LinearGradient(colors: [Color(hex: 0x141D49), Color(hex: 0x3B336F)], startPoint: .top, endPoint: .bottom)
        RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(night)
            .overlay { CemeteryGlyph(kind: kind, tier: tier, height: kind == .stone ? 25 : 21).offset(y: kind == .stone ? 2.5 : 0) }
            .clipShape(RoundedRectangle(cornerRadius: Radius.small, style: .continuous))
            .frame(width: 32, height: 32)
            .accessibilityHidden(true)
    }
}

/// 一行的开头：名字、套餐和来源、邮箱、别的标签（怎么排见 `CemeteryHeadLayout`）
private struct CemeteryRowHead<Marks: View, Tags: View>: View {
    let name: String
    let email: String
    @ViewBuilder let marks: Marks
    @ViewBuilder let tags: Tags

    var body: some View {
        CemeteryHeadLayout {
            Text(name).font(.callout.weight(.semibold)).lineLimit(1).truncationMode(.middle).help(email)
                .layoutValue(key: CemeteryHeadLayout.Key.self, value: .name)
            marks
            if !email.isEmpty && email != name {
                // 不写的时候给它的宽是 0：剪掉
                Text(email).font(.caption).foregroundStyle(.tertiary).lineLimit(1).fixedSize()
                    .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
                    .clipped()
                    .layoutValue(key: CemeteryHeadLayout.Key.self, value: .email)
            }
            tags.layoutValue(key: CemeteryHeadLayout.Key.self, value: .tag)
        }
    }
}

/// 名字、套餐和来源、邮箱、标签排一行；放不下先不写邮箱（指着名字看得到），再放不下标签另起一行，还放不下名字自己一行、别的挨着排在下面。
/// 几种排法用同一份视图、每样只量一次：`ViewThatFits` 一种排法建一份、量一遍，每行又有两三个菜单，三四十行一打开要卡大半秒
private struct CemeteryHeadLayout: PlainLayout {
    enum Part { case name, mark, email, tag }
    struct Key: LayoutValueKey { static let defaultValue = Part.mark }

    private static let gap: CGFloat = 6

    /// 每样想要多大
    func makeCache(subviews: Subviews) -> [CGSize] { subviews.map { $0.sizeThatFits(.unspecified) } }

    /// 每样放在哪（没有的是不写）、一共多大
    private func place(_ width: CGFloat, _ subviews: Subviews, _ sizes: [CGSize]) -> (at: [CGRect?], size: CGSize) {
        var parts: [Part: [Int]] = [:]
        for (i, s) in subviews.enumerated() { parts[s[Key.self], default: []].append(i) }
        let name = parts[.name] ?? [], marks = parts[.mark] ?? [], email = parts[.email] ?? [], tags = parts[.tag] ?? []
        func wide(_ row: [Int]) -> CGFloat { row.reduce(0) { $0 + sizes[$1].width } + Self.gap * CGFloat(max(row.count - 1, 0)) }
        func fits(_ rows: [Int]...) -> Bool { rows.allSatisfy { wide($0) <= width + 0.5 } }   // 正好放得下的，别因为小数的零头换行
        var rows: [[Int]]
        if fits(name + marks + email + tags) {
            rows = [name + marks + email + tags]
        } else if fits(name + marks + tags) {
            rows = [name + marks + tags]
        } else if !tags.isEmpty, fits(name + marks, tags) {
            rows = [name + marks, tags]
        } else {
            rows = [name]
            for i in marks + tags {
                if rows.count > 1, fits(rows[rows.count - 1] + [i]) { rows[rows.count - 1].append(i) } else { rows.append([i]) }
            }
        }
        var at = [CGRect?](repeating: nil, count: sizes.count), y: CGFloat = 0, most: CGFloat = 0
        for (n, row) in rows.enumerated() {
            let tall = row.map { sizes[$0].height }.max() ?? 0
            if n > 0 { y += n > 1 ? Self.gap : 5 }
            var x: CGFloat = 0
            for i in row {
                let size = CGSize(width: min(sizes[i].width, width), height: sizes[i].height)
                at[i] = CGRect(origin: CGPoint(x: x, y: y + (tall - size.height) / 2), size: size)
                x += size.width + Self.gap
            }
            (y, most) = (y + tall, max(most, x - Self.gap))
        }
        return (at, CGSize(width: most, height: y))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout [CGSize]) -> CGSize {
        place(proposal.width ?? .infinity, subviews, cache).size
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout [CGSize]) {
        for (s, r) in zip(subviews, place(proposal.width ?? .infinity, subviews, cache).at) {
            let r = r ?? CGRect(x: 0, y: 0, width: 0, height: 0)
            s.place(at: CGPoint(x: b.minX + r.minX, y: b.minY + r.minY), proposal: ProposedViewSize(r.size))
        }
    }
}

/// 用了多久：几天，下面一条分五格的（48 小时内、2～7 天、7～14 天、14～30 天、30 天以上，和夜景的横轴一样），走到哪儿填到哪儿
private struct CemeteryLife: View {
    let secs: Int?
    let longest: Double
    let color: Color

    var body: some View {
        VStack(alignment: .trailing, spacing: 5) {
            Text(secs.map(Texts.cemeteryShortSpan) ?? "—")
                .font(.callout.weight(.semibold))
                .monospacedDigit()
                .foregroundStyle(secs == nil ? .secondary : .primary)
            CemeterySpanBar(secs: secs.map(Double.init), longest: longest, color: color, gap: 2, least: 3).frame(width: 93, height: 5)
        }
        .frame(width: 93, alignment: .trailing)
        .help(Texts.cemeteryLifeHelp)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(secs.map { "用了 " + Texts.cemeteryShortSpan($0) } ?? Texts.cemeteryNoUse)
    }
}

/// 花了多少、几次请求；没有用量记录的不写
private struct CemeteryAmount: View {
    let usd: Double?
    let requests: Int?

    var body: some View {
        VStack(alignment: .trailing, spacing: 2) {
            if let usd, let requests, requests > 0 {
                Text(Texts.money(usd))
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
                Text("\(Texts.grouped(requests)) 次请求")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
        }
        .lineLimit(1)
        .frame(width: usd == nil ? 0 : 84, alignment: .trailing)
    }
}

// MARK: 标记套餐、来源、属于哪个 Team

/// 一个账号的套餐和来源：能标的点了选，标不了的（在用的，套餐照官方的账号信息）是普通的徽章。cca 说不准来自哪个 Team 的，后面再加一个
private struct CemeteryMarks: View {
    let who: String
    let name: String
    let plan: String
    let tier: PlanTier
    let planGroup: CemeteryPlan
    let planMarked: Bool
    let planMarkable: Bool
    let source: CemeterySource
    /// 能选属于哪几个 Team（空的是不用选），选着的是哪个
    var teams: [StateCemetery.Team] = []
    var picked: StateCemetery.Team?
    let markable: Bool

    var body: some View {
        if markable && planMarkable {
            CemeteryMarkMenu(mark: CemeteryMark(who: who, item: .plan), name: name, value: planGroup.rawValue, text: plan, marked: planMarked,
                             choices: CemeteryPlan.choices.map { ($0.rawValue, Texts.cemeteryGroupName(.plan, $0.rawValue)) })
        } else if let p = nonEmpty(plan) {
            PlanBadge(plan: p, tier: tier, size: .compact)
        }
        if markable {
            CemeteryMarkMenu(mark: CemeteryMark(who: who, item: .source), name: name, value: source.rawValue, text: Texts.cemeterySourceName(source),
                             marked: source != .unknown, choices: CemeterySource.choices.map { ($0.rawValue, Texts.cemeteryGroupName(.source, $0.rawValue)) })
            if !teams.isEmpty {
                CemeteryMarkMenu(mark: CemeteryMark(who: who, item: .team), name: name, value: picked?.id ?? "", text: picked?.name ?? "",
                                 marked: picked != nil, choices: teams.map { ($0.id, $0.name) })
                    .help(Texts.cemeteryTeamHelp)
            }
        }
    }
}

/// 标一项的菜单：标过的、看得出来的写着是什么，别的是虚线框的「标记套餐」「标记来源」「属于哪个 Team」
private struct CemeteryMarkMenu: View {
    @Environment(AppModel.self) private var model
    let mark: CemeteryMark
    let name: String
    let value: String
    let text: String
    /// 是人标的：能清掉
    let marked: Bool
    let choices: [(id: String, label: String)]

    var body: some View {
        // 正在标的先照选的显示
        let pending = model.cemeteryMarking[mark]
        let id = pending ?? value
        let shown = pending == nil ? text : choices.first { $0.id == id }?.label ?? ""
        Menu {
            ForEach(choices, id: \.id) { c in
                Button {
                    if c.id != value || !marked { model.markCemetery(mark, c.id, name: name) }
                } label: {
                    if c.id == id { Label(c.label, systemImage: "checkmark") } else { Text(c.label) }
                }
            }
            if marked {
                Divider()
                Button(Texts.cemeteryClearMark) { model.markCemetery(mark, "", name: name) }
            }
        } label: {
            HStack(spacing: 3) {
                if !shown.isEmpty { icon(id) }
                Text(shown.isEmpty ? Texts.cemeteryMarkLabel(mark.item) : shown)
            }
        }
        .menuStyle(.button)
        .buttonStyle(CemeteryChipStyle(empty: shown.isEmpty))
        .menuIndicator(.hidden)
        .disabled(pending != nil)
        .accessibilityLabel(shown.isEmpty ? Texts.cemeteryMarkLabel(mark.item) : "\(Texts.cemeteryMarkLabel(mark.item))，现在是\(shown)")
    }

    @ViewBuilder
    private func icon(_ id: String) -> some View {
        if let axis = CemeteryAxis(rawValue: mark.item.rawValue) {
            CemeteryGroupMark(axis: axis, id: id, size: 9)
        } else {
            Image(systemName: "person.2.fill").font(.system(size: 8, weight: .semibold)).foregroundStyle(.secondary).accessibilityHidden(true)
        }
    }
}

/// 和 `PlanBadge` 一样的小胶囊，右边一个小箭头；还没标的是虚线框
private struct CemeteryChipStyle: ButtonStyle {
    let empty: Bool

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) {
            configuration.label
            Image(systemName: "chevron.down").font(.system(size: 7, weight: .bold)).foregroundStyle(.tertiary).accessibilityHidden(true)
        }
        .font(.caption.weight(.medium))
        .foregroundStyle(.plainSecondary)
        .lineLimit(1)
        .padding(.horizontal, 6.5)
        .frame(height: 17)
        .background {
            if empty {
                Capsule().strokeBorder(Color.secondary.opacity(0.55), style: StrokeStyle(lineWidth: 0.8, dash: [3, 2]))
            } else {
                Capsule().fill(.quaternary.opacity(configuration.isPressed ? 1 : 0.7))
            }
        }
        .contentShape(Capsule())
    }
}
