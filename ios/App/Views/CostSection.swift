import CcaRemoteKit
import SwiftUI

/// 账号页的「折合金额」（Mac App 的 CostSection）：按官方 API 的价格把这个账号用掉的 token 折成美元（不是实际花费）：所有设备加起来，
/// 或者只算设备菜单里选的那一台（用过它的有两台以上时才有菜单；和折合金额页共用一个设置）。按周还是按天（也和折合金额页共用），
/// 一张柱状图（右边是纵轴的刻度；点一根柱子，下面那一行换成那一项的金额、请求数），图下面一行是本周 / 平均 / 合计 / 缓存命中，再下面
/// 是这一周 / 今天（点了柱子时是那一项）的 token（看所有设备时；Mac App 显示细节时那一行）；开始时还没有记录的那一项颜色浅（图例）；按模型的（cca 排在前面的几个，其余的算「其他」：金额、请求数、缓存命中率）、没有公开价格的模型；
/// 账号太多、电脑没放按模型、按设备的时说一句；同步的状态。从几月几日开始有记录、按谁的价格折算、价格表的日期、多久以前统计的一直写在最下面
struct CostSection: View {
    @Environment(AppModel.self) private var model
    let account: AccountStatus
    let host: HostStatus?
    let now: Double
    /// 账号在哪台电脑上：那台电脑让这台手机远程管理时标题右边是「刷新」（Mac App 的同一个：立即统计，并与这个账号的其他设备同步；第三方 API 账号 cca 4.0.25 起也同步）
    var peer: Peer?
    @State private var picked: Double?

    /// 这个账号的那一页有没有这一节：有数据（第三方 API 账号只在有数据时有：cca 4.0.12 及以前不算它们的）；或者那台电脑开着折合金额
    /// （官方账号），只是没放上来、还没有记录
    static func shows(_ a: AccountStatus, host: HostStatus?) -> Bool {
        a.cost != nil || (!a.isAPI && (host?.cost != nil || host?.costLeftOut == true))
    }

    /// 设备菜单里的几台：用过这个账号的（cca 排好的：放上来的那台在前，别的按 30 天的金额从多到少）；以前的 cca 没给编号的不列
    static func options(_ c: AccountCost) -> [CostScopeOption] {
        c.devices.filter { !$0.key.isEmpty }.map { CostScopeOption(key: $0.key, label: Texts.costMenuName($0), short: $0.name) }
    }

    var body: some View {
        let days = model.costDays
        let c = account.cost
        let scope = model.costScopeShown(for: c)
        let options = c.map(Self.options) ?? []
        VStack(alignment: .leading, spacing: 12) {
            // 一行放不下时「刷新」只画图标；还放不下（设备的名字长、手机窄）时选设备、按周按日换到第二行，再放不下（系统的字号大）时一样一行：
            // 不把它们挤成省略号
            ViewThatFits(in: .horizontal) {
                header(c, scope: scope, options: options, compact: false)
                header(c, scope: scope, options: options, compact: true)
                VStack(alignment: .trailing, spacing: 8) {
                    HStack(alignment: .center, spacing: 10) {
                        title
                        Spacer(minLength: 8)
                        refresh(compact: false).ownWidth()
                    }
                    HStack(alignment: .center, spacing: 10) { pickers(c, scope: scope, options: options) }
                }
                VStack(alignment: .leading, spacing: 8) {
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .center, spacing: 10) {
                            title
                            Spacer(minLength: 8)
                            refresh(compact: false).ownWidth()
                        }
                        VStack(alignment: .leading, spacing: 8) {
                            title
                            refresh(compact: false)
                        }
                    }
                    pickers(c, scope: scope, options: options)
                }
            }
            if let c {
                chartTile(c, scope: scope, days: days)
            } else {
                Text(host?.costLeftOut == true ? "电脑上的账号较多，折合金额没有上传（请在电脑上的 cca App 中查看）。" : Texts.costEmpty(account.tool))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
            Text([account.cost?.sinceEpoch.map { Texts.costSince($0, tool: account.tool, now: now) },
                  Texts.costFootnote([account.tool], pricesDate: host?.cost?.pricesDate), Texts.costFreshness(host?.cost, now: now)]
                    .compactMap { $0 }.joined(separator: ""))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .onChange(of: days) { picked = nil }
        .onChange(of: scope) { picked = nil }
    }

    private func header(_ c: AccountCost?, scope: CostScope, options: [CostScopeOption], compact: Bool) -> some View {
        HStack(alignment: .center, spacing: 10) {
            title
            Spacer(minLength: 8)
            pickers(c, scope: scope, options: options)
            refresh(compact: compact).ownWidth()
        }
    }

    private var title: some View {
        Text("折合金额").font(.headline).accessibilityAddTraits(.isHeader)
    }

    /// 选设备（用过它的有两台以上时）、按周还是按天（有数据时）
    @ViewBuilder
    private func pickers(_ c: AccountCost?, scope: CostScope, options: [CostScopeOption]) -> some View {
        if options.count >= 2 { CostScopePicker(options: options, shown: scope) }
        if c != nil { CostGranularityPicker() }
    }

    /// 那台电脑让这台手机远程管理时的「刷新」
    @ViewBuilder
    private func refresh(compact: Bool) -> some View {
        if let peer, model.manageable(peer) {
            ManageAction(title: "刷新", busyTitle: "刷新中…", systemImage: "arrow.clockwise", busy: model.managingOp(on: peer) == .cost,
                         blocked: model.manageBlocked(peer),
                         hint: "请电脑立即统计，并与这个账号的其他设备同步",
                         compact: compact) {
                model.manage(.cost, on: peer)
            }
        }
    }

    /// full 是整个账号的；看一台设备时画那一台的（各项的起止、颜色浅不浅照账号的）。请求数、没有公开价格的模型 cca 只给整个账号的
    private func chartTile(_ full: AccountCost, scope: CostScope, days: Bool) -> some View {
        let c = full.scoped(scope.key) ?? full
        let all = scope == .all
        let device = scope.key.flatMap { k in full.devices.first { $0.key == k }?.name }
        let bars = c.periods(days: days)
        let hit = bars.first { $0.id == picked }
        let notes = Texts.costNotes(full, scope: scope, now: now)
        return VStack(alignment: .leading, spacing: 12) {
            if bars.contains(where: { $0.cents > 0 }) {
                CostBarChart(bars: bars, days: days, domain: CostChart.domain([full.periods(days: days)], days: days, now: now),
                             top: CostChart.niceTop(CostChart.maxUSD([bars])), requests: all, now: now, picked: $picked)
                    .chartHeight(150)
                Text(hit.map { Texts.costBarDetail($0, days: days, all: all, now: now) } ?? Texts.costCaption(c, days: days))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if all, let p = hit ?? bars.last(where: \.current), let line = Texts.costPeriodTokens(p, picked: hit != nil, days: days, now: now) {
                    Text(line)
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if bars.contains(where: { $0.partial && $0.cents > 0 }) { CostPartialLegend() }
            } else {
                Text(Texts.costNoUsage(device, days: days))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            if let models = c.models, models.contains(where: { !$0.range(days: days).isEmpty }) {
                Divider()
                CostModelList(models: models, days: days, other: CostChart.modelOther(c, days: days), review: host?.costReview?.model)
            }
            if all, let u = Texts.costUnpriced(full.unpricedModels, requests: full.unpricedRequests) {
                Text(u)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if full.models == nil, host?.cost?.brief == true {
                Text("电脑上的账号较多，按模型、按设备的金额没有上传（请在电脑上的 cca App 中查看）。")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if !notes.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(notes.enumerated()), id: \.offset) { _, n in CostNoteLine(note: n) }
                }
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }
}
