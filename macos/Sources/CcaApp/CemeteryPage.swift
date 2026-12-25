import SwiftUI

/// 「Claude 墓碑」（侧栏独立的一页，要 `hello.cemetery` 和 `state.cemetery`）：Claude 账号一般能用多久——几个在用、几个被封了、存活率、
/// 各用了多久；下面是已封号的、在用的、已移出或删除的各一个列表。数字都是 cca 算好的，说法在 `Texts.cemetery…`。
struct CemeteryPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollView {
            let cm = model.state?.cemetery
            let now = Date().timeIntervalSince1970
            VStack(alignment: .leading, spacing: 24) {
                header
                if model.state == nil {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text("正在读取…").foregroundStyle(.secondary)
                    }
                } else if let cm, cm.totalAccounts > 0 {
                    CemeterySummary(cemetery: cm)
                    if cm.buckets.contains(where: { $0.total > 0 }) {
                        CemeteryBucketsCard(cemetery: cm)
                    }
                    CemeteryTombsSection(cemetery: cm, now: now)
                    if !cm.active.isEmpty {
                        CemeteryListSection("在用（\(cm.active.count)）", items: cm.active) {
                            CemeteryActiveRow(item: $0, now: now)
                        }
                    }
                    if !cm.retired.isEmpty {
                        CemeteryListSection("已移出或删除（\(cm.retired.count)）", note: Texts.cemeteryRetiredNote, items: cm.retired) {
                            CemeteryGoneRow(item: $0, now: now)
                        }
                    }
                } else {
                    ContentUnavailableView(Texts.cemeteryEmptyTitle, systemImage: "archivebox",
                                           description: Text(Texts.cemeteryEmptyText))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 36)
                }
            }
            .padding(.top, 24)
            .padding(.bottom, 36)
            .pageColumn()
        }
        .navigationTitle(Texts.cemeteryTitle)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                StatsPageTitle(text: Texts.cemeteryTitle)
                Spacer(minLength: 8)
                if model.riskAvailable {
                    SectionAction(Texts.riskTitle, systemImage: "shield.lefthalf.filled") {
                        model.selection = .risk
                    }
                }
            }
            Text(Texts.cemeteryIntro)
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 最上面那几格：几个账号、存活率；有账号被封了才有「48 小时内被封」和「封号前的折合金额」
private struct CemeterySummary: View {
    let cemetery: StateCemetery

    var body: some View {
        let cm = cemetery
        VStack(alignment: .leading, spacing: 14) {
            SectionColumns(minColumnWidth: 340, spacing: 14, evenHeights: true) {
                CemeteryTile("账号", systemImage: "person.2.fill", text: Texts.cemeteryAccounts(cm))
                CemeteryRateTile(rates: Texts.cemeteryRates(cm))
            }
            if cm.bannedAccounts > 0 {
                SectionColumns(minColumnWidth: 340, spacing: 14, evenHeights: true) {
                    CemeteryTile("48 小时内被封", systemImage: "bolt.fill", text: Texts.cemeteryEarly(cm))
                    if let cost = Texts.cemeteryCost(cm) {
                        CemeteryTile("封号前的折合金额", systemImage: "dollarsign.circle.fill", text: cost)
                    }
                }
            }
            Text(Texts.cemeteryRateNote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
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
            CemeteryTileTitle(title, systemImage: systemImage)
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
        .cemeteryTile()
    }
}

/// 「存活率」：四段并排，上面百分之几、下面用满多久
private struct CemeteryRateTile: View {
    let rates: [(String, String)]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            CemeteryTileTitle("存活率", systemImage: "waveform.path.ecg")
            HStack(alignment: .top, spacing: 8) {
                ForEach(rates, id: \.0) { span, pct in
                    VStack(alignment: .leading, spacing: 8) {
                        Text(pct)
                            .font(.title3.weight(.semibold))
                            .monospacedDigit()
                            .lineLimit(1)
                            .minimumScaleFactor(0.8)
                        Text(span)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
        .cemeteryTile()
    }
}

private struct CemeteryTileTitle: View {
    let title: String
    let systemImage: String

    init(_ title: String, systemImage: String) {
        self.title = title
        self.systemImage = systemImage
    }

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: systemImage).font(.caption.weight(.semibold))
            Text(title).font(.caption.weight(.medium))
        }
        .foregroundStyle(.secondary)
    }
}

private extension View {
    func cemeteryTile() -> some View {
        padding(16)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            .overlay(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).strokeBorder(Surface.hairline, lineWidth: 0.5))
            .accessibilityElement(children: .combine)
    }

    /// 一个列表（几行放在一张卡片里）
    func cemeteryList() -> some View {
        background(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).fill(Surface.tile))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Surface.hairline, lineWidth: 0.5))
    }
}

/// 「账号用了多久」：一段一行，已封号的红、在用的绿
private struct CemeteryBucketsCard: View {
    let cemetery: StateCemetery

    var body: some View {
        let rows = cemetery.buckets
        let top = max(rows.map(\.total).max() ?? 1, 1)
        Card("账号用了多久", systemImage: "chart.bar.xaxis") {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 16) {
                    legend(.red, "已封号（\(rows.map(\.banned).reduce(0, +))）")
                    legend(.green, "在用（\(rows.map(\.active).reduce(0, +))）")
                    Spacer(minLength: 8)
                }
                VStack(spacing: 10) {
                    ForEach(rows) { b in
                        HStack(spacing: 12) {
                            Text(b.label)
                                .font(.callout)
                                .frame(width: 84, alignment: .leading)
                            CemeteryBucketBar(banned: b.banned, active: b.active, scaleTop: top)
                            Text("封号 \(b.banned) · 在用 \(b.active)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .monospacedDigit()
                                .frame(width: 104, alignment: .trailing)
                        }
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("用了 \(b.label)：已封号 \(b.banned) 个，在用 \(b.active) 个")
                    }
                }
            }
        }
    }

    private func legend(_ color: Color, _ text: String) -> some View {
        HStack(spacing: 5) {
            Circle().fill(color).frame(width: 7, height: 7)
            Text(text).font(.caption).foregroundStyle(.secondary).monospacedDigit()
        }
    }
}

private struct CemeteryBucketBar: View {
    let banned: Int
    let active: Int
    let scaleTop: Int

    var body: some View {
        GeometryReader { g in
            let gap: Double = banned > 0 && active > 0 ? 2 : 0
            let w = g.size.width - gap
            let red = banned > 0 ? max(w * Double(banned) / Double(scaleTop), 6) : 0
            let green = active > 0 ? max(w * Double(active) / Double(scaleTop), 6) : 0
            ZStack(alignment: .leading) {
                Capsule().fill(Surface.track)
                HStack(spacing: gap) {
                    if banned > 0 {
                        Capsule().fill(Color.red.opacity(0.85)).frame(width: min(red, w))
                    }
                    if active > 0 {
                        Capsule().fill(Color.green.opacity(0.85)).frame(width: min(green, max(w - red, 6)))
                    }
                }
            }
        }
        .frame(height: 10)
        .accessibilityHidden(true)
    }
}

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
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.callout)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

private struct CemeteryRows<Item: Identifiable, Row: View>: View {
    let items: [Item]
    let row: (Item) -> Row

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.element.id) { i, item in
                if i > 0 { Divider().padding(.leading, 54) }
                row(item)
            }
        }
        .cemeteryList()
    }
}

/// 「已封号」：能换先后，没有时说怎么记
private struct CemeteryTombsSection: View {
    @Environment(AppModel.self) private var model
    let cemetery: StateCemetery
    let now: Double

    var body: some View {
        let sorted = cemetery.sortedTombs(by: model.cemeterySort)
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
                CemeteryNote(Texts.cemeteryNoBans)
            } else {
                if sorted.contains(where: \.protected) { CemeteryNote(Texts.cemeteryBannedNote) }
                CemeteryRows(items: sorted) { CemeteryGoneRow(item: $0, now: now) }
            }
        }
    }
}

/// 不在用了的一个账号：叫什么、用了多久、为什么；右边是花了多少，能撤销、补标记的有按钮
private struct CemeteryGoneRow: View {
    @Environment(AppModel.self) private var model
    let item: StateCemetery.TombItem
    let now: Double

    private var banned: Bool { item.status == .banned }

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            ZStack {
                Circle().fill(Color.primary.opacity(0.07))
                Image(systemName: banned ? "exclamationmark.shield.fill" : "archivebox.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(banned ? Color.red : Color.secondary)
            }
            .frame(width: 30, height: 30)
            .accessibilityHidden(true)

            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(item.name)
                        .font(.callout.weight(.semibold))
                        .lineLimit(1)
                    if let p = nonEmpty(item.plan) {
                        PlanBadge(plan: p, tier: item.planTier, size: .compact)
                    }
                    if !item.email.isEmpty && item.email != item.name {
                        Text(item.email)
                            .font(.caption)
                            .foregroundStyle(.tertiary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    if banned && item.under48h {
                        Tag(text: "48 小时内被封", color: .red)
                    }
                    if item.protected {
                        Tag(text: "30 天保护期内", color: .orange)
                    }
                }
                Text(Texts.cemeteryGone(item, now: now))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Spacer(minLength: 8)
            CemeteryAmount(usd: item.usd, requests: item.requests)
            if let id = item.tombstoneID {
                action("撤销封号标记") { model.unbanRiskTarget(tool: .claude, target: id, label: item.name) }
            } else if item.markable {
                action("标记为已封号…") { model.markGoneBanned(item) }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 11)
        .accessibilityElement(children: .contain)
    }

    private func action(_ title: String, _ run: @escaping () -> Void) -> some View {
        Button(title, action: run)
            .buttonStyle(.bordered)
            .controlSize(.small)
            .disabled(model.riskBusy)
    }
}

/// 花了多少、几次请求；没有用量记录的不写
private struct CemeteryAmount: View {
    let usd: Double?
    let requests: Int?

    var body: some View {
        if let usd, let requests, requests > 0 {
            VStack(alignment: .trailing, spacing: 2) {
                Text(Texts.money(usd))
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
                Text("\(Texts.grouped(requests)) 次请求")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
        }
    }
}

/// 在用的一个账号：点了去它的账号页
private struct CemeteryActiveRow: View {
    @Environment(AppModel.self) private var model
    let item: StateCemetery.ActiveAccount
    let now: Double
    private let hover = State(initialValue: false)

    var body: some View {
        let ref = AccountRef(tool: .claude, key: item.key)
        Button {
            model.show(ref)
        } label: {
            HStack(spacing: 12) {
                if let a = model.account(ref) {
                    AccountAvatar(account: a, size: 30, dot: 9)
                } else {
                    BadgeAvatar(badge: nil, size: 30)
                }
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(item.name).font(.callout.weight(.semibold)).lineLimit(1)
                        if let p = nonEmpty(item.plan) {
                            PlanBadge(plan: p, tier: item.planTier, size: .compact)
                        }
                        if let n = nonEmpty(item.node) {
                            Text(n).font(.caption).foregroundStyle(.tertiary)
                        }
                        if item.under48h {
                            Tag(text: "不到 48 小时", color: .orange)
                        }
                    }
                    Text(Texts.cemeteryActive(item, now: now))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                        .lineLimit(1)
                }
                Spacer(minLength: 8)
                CemeteryAmount(usd: item.usd, requests: item.requests)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .background(hover.wrappedValue ? Color.primary.opacity(0.04) : Color.clear)
        .onHover { hover.wrappedValue = $0 }
    }
}

/// 侧栏的「Claude 墓碑」行：几个在用、几个已封号
struct CemeterySidebarRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 10) {
            CemeteryMark(size: 23).frame(width: 30, height: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text(Texts.cemeteryTitle).font(.body.weight(.medium))
                Text(Texts.cemeterySidebarSubtitle(model.state?.cemetery))
                    .font(.caption).foregroundStyle(.plainSecondary).lineLimit(1)
            }
            Spacer(minLength: 4)
        }
        .sidebarRowPadding()
        .accessibilityElement(children: .combine)
    }
}
