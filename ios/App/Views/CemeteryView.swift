import CcaRemoteKit
import SwiftUI

/// 一台电脑上的 Claude 墓碑（Mac App 侧栏的「Claude 墓碑」；从总览那台电脑的「⋯」或「账号风控」页推进来）：Claude 账号一般能用多久——
/// 几个在用、几个被封了、存活率、各用了多久；下面是已封号的、在用的、已移出或删除的各一个列表。说法在 `Texts.cemetery…`，和 Mac 的一样。
struct CemeteryView: View {
    @Environment(AppModel.self) private var model
    let ref: CemeteryRef

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let peer = model.peers.first { $0.pid == ref.pid }
            if let peer, let host = model.status(peer), !host.off, let cm = host.cemetery {
                page(peer, host, cm, now: ctx.date.timeIntervalSince1970)
            } else if let peer, model.listing(peer) == nil {
                ProgressView("正在查询…")
            } else {
                ContentUnavailableView(Texts.cemeteryEmptyTitle, systemImage: "archivebox", description: Text(Texts.cemeteryEmptyText))
            }
        }
        .navigationTitle(Texts.cemeteryTitle)
        .refreshable { await model.fetch() }
    }

    private func page(_ peer: Peer, _ host: HostStatus, _ cm: HostCemetery, now: Double) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                CemeteryNote(Texts.cemeteryIntro)
                CemeterySummary(cemetery: cm)
                if cm.buckets.contains(where: { $0.total > 0 }) {
                    CemeteryBucketsCard(cemetery: cm)
                }
                CemeteryTombsSection(peer: peer, cemetery: cm, now: now)
                if !cm.active.isEmpty {
                    CemeteryListSection("在用（\(cm.activeAccounts)）", rest: Texts.cemeteryRest(cm.activeAccounts, cm.active.count), items: cm.active) { item in
                        NavigationLink(value: AccountRef(pid: peer.pid, id: item.id)) {
                            CemeteryActiveRow(item: item, account: host.accounts.first { $0.id == item.id }, now: now)
                        }
                        .buttonStyle(.plain)
                    }
                }
                if !cm.retired.isEmpty {
                    CemeteryListSection("已移出或删除（\(cm.retiredAccounts)）",
                                        note: Texts.cemeteryRetiredNote + (model.manageable(peer) ? Texts.cemeteryRetiredMark : ""),
                                        rest: Texts.cemeteryRest(cm.retiredAccounts, cm.retired.count), items: cm.retired) {
                        CemeteryGoneRow(peer: peer, item: $0, now: now)
                    }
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

/// 最上面那几格：几个账号、存活率；有账号被封了才有「48 小时内被封」和「封号前的折合金额」
private struct CemeterySummary: View {
    let cemetery: HostCemetery

    var body: some View {
        let cm = cemetery
        VStack(alignment: .leading, spacing: 12) {
            CemeteryTile("账号", systemImage: "person.2.fill", text: Texts.cemeteryAccounts(cm))
            CemeteryRateTile(rates: Texts.cemeteryRates(cm))
            if cm.bannedAccounts > 0 {
                CemeteryTile("48 小时内被封", systemImage: "bolt.fill", text: Texts.cemeteryEarly(cm))
                if let cost = Texts.cemeteryCost(cm) {
                    CemeteryTile("封号前的折合金额", systemImage: "dollarsign.circle.fill", text: cost)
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
        VStack(alignment: .leading, spacing: 6) {
            CemeteryTileTitle(title, systemImage: systemImage)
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
        .cemeteryTile()
    }
}

/// 「存活率」：四段并排，上面百分之几、下面用满多久
private struct CemeteryRateTile: View {
    let rates: [(String, String)]

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            CemeteryTileTitle("存活率", systemImage: "waveform.path.ecg")
            HStack(alignment: .top, spacing: 8) {
                ForEach(rates, id: \.0) { span, pct in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(pct)
                            .font(.title3.weight(.semibold))
                            .monospacedDigit()
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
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
        padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            .accessibilityElement(children: .combine)
    }
}

/// 「账号用了多久」：一段一行，已封号的红、在用的绿
private struct CemeteryBucketsCard: View {
    let cemetery: HostCemetery

    var body: some View {
        let rows = cemetery.buckets
        let top = max(rows.map(\.total).max() ?? 1, 1)
        Card("账号用了多久", systemImage: "chart.bar.xaxis") {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 14) {
                    legend(.red, "已封号（\(rows.map(\.banned).reduce(0, +))）")
                    legend(.green, "在用（\(rows.map(\.active).reduce(0, +))）")
                    Spacer(minLength: 4)
                }
                VStack(spacing: 10) {
                    ForEach(rows) { b in
                        HStack(spacing: 10) {
                            Text(b.label)
                                .font(.footnote)
                                .frame(width: 76, alignment: .leading)
                            CemeteryBucketBar(banned: b.banned, active: b.active, scaleTop: top)
                            Text("封号 \(b.banned) · 在用 \(b.active)")
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                                .monospacedDigit()
                                .lineLimit(1)
                                .fixedSize()
                                .frame(width: 92, alignment: .trailing)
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
                Capsule().fill(Color.primary.opacity(0.08))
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
        .frame(height: 9)
        .accessibilityHidden(true)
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

/// 一节列表：标题、一句说明、几行放在一张卡片里、没列全的说一句
private struct CemeteryListSection<Item: Identifiable, Row: View>: View {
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

private struct CemeteryRows<Item: Identifiable, Row: View>: View {
    let items: [Item]
    let rest: String?
    let row: (Item) -> Row

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !items.isEmpty {
                VStack(spacing: 0) {
                    ForEach(Array(items.enumerated()), id: \.element.id) { i, item in
                        if i > 0 { Divider().padding(.leading, 16) }
                        row(item)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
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
    let now: Double
    @State private var order: HostCemetery.SortOrder = .recent

    var body: some View {
        let sorted = cemetery.sortedTombs(by: order)
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(cemetery.bannedAccounts == 0 ? "已封号" : "已封号（\(cemetery.bannedAccounts)）")
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 8)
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
            if cemetery.bannedAccounts == 0 {
                CemeteryNote(Texts.cemeteryNoBans)
            } else {
                if sorted.contains(where: \.protected) { CemeteryNote(Texts.cemeteryBannedNote) }
                CemeteryRows(items: sorted, rest: Texts.cemeteryRest(cemetery.bannedAccounts, sorted.count)) {
                    CemeteryGoneRow(peer: peer, item: $0, now: now)
                }
            }
        }
    }
}

/// 不在用了的一个账号：叫什么、花了多少、用了多久、为什么；允许远程管理时，在那台电脑上标记的封号能撤销，已移出或删除的能补标记
private struct CemeteryGoneRow: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let item: HostCemetery.TombItem
    let now: Double
    @State private var marking = false

    var body: some View {
        let banned = item.status == "banned"
        let early = banned && item.under48h
        let undo = model.manageable(peer) ? item.tombstoneID : nil
        let mark = !banned && model.manageable(peer)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(item.name).font(.callout.weight(.semibold)).lineLimit(1)
                if !item.plan.isEmpty { PlanBadge(plan: item.plan, tier: item.planTier) }
                Spacer(minLength: 4)
                CemeteryAmount(cents: item.cents, requests: item.requests)
            }
            Text(Texts.cemeteryGone(item, now: now))
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .fixedSize(horizontal: false, vertical: true)
            if early || item.protected || undo != nil || mark {
                HStack(spacing: 8) {
                    if early { Tag(text: "48 小时内被封", color: .red) }
                    if item.protected { Tag(text: "30 天保护期内", color: .orange) }
                    Spacer(minLength: 4)
                    if let undo {
                        action("撤销封号标记") { model.manage(.riskUnbanTomb(tool: "claude", tomb: undo), on: peer) }
                    } else if mark {
                        action("标记为已封号…") { marking = true }
                    }
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 11)
        .alert("标记为已封号", isPresented: $marking) {
            Button("标记为已封号", role: .destructive) { model.manage(.riskBan(account: item.id), on: peer) }
            Button("取消", role: .cancel) {}
        } message: {
            Text(Texts.cemeteryMarkAsk(item, now: now))
        }
    }

    private func action(_ title: String, _ run: @escaping () -> Void) -> some View {
        Button(title, action: run)
            .buttonStyle(.bordered)
            .controlSize(.small)
            .disabled(model.manageBlocked(peer) != nil)
    }
}

/// 花了多少、几次请求；没有用量记录的不写
private struct CemeteryAmount: View {
    let cents: Int
    let requests: Int

    var body: some View {
        if requests > 0 {
            VStack(alignment: .trailing, spacing: 2) {
                Text(Texts.money(cents: cents))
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
    let item: HostCemetery.ActiveAccount
    let account: AccountStatus?
    let now: Double

    var body: some View {
        HStack(spacing: 12) {
            if let account {
                AccountAvatar(account: account, size: 32)
            } else {
                Circle().fill(Color.secondary.opacity(0.2)).frame(width: 32, height: 32)
            }
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(item.name).font(.callout.weight(.semibold)).lineLimit(1)
                    if !item.plan.isEmpty { PlanBadge(plan: item.plan, tier: item.planTier) }
                    if item.under48h { Tag(text: "不到 48 小时", color: .orange) }
                }
                Text(Texts.cemeteryActive(item, now: now))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 4)
            CemeteryAmount(cents: item.cents, requests: item.requests)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .contentShape(Rectangle())
    }
}
