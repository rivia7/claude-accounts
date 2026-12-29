import SwiftUI
import UniformTypeIdentifiers

/// 办公室（App 的首页）：每个账号是一位员工，坐在自己的工位上，按组排好（Claude 组、ChatGPT 组、外包）。
/// 一眼看出谁在忙、谁在休息、谁没来、谁出了毛病；点工位进这个账号的页面，右键和侧栏的账号一样，拖到别的工位上调整顺序。
/// 紧凑的样子（OfficeLayout.compact，标题右边换，记在 App 的设置里）一个账号一行、不画插画：分组、顺序、点、右键、拖动都一样。
/// 状态全按 cca 给的（Office / Employee，和账号页那句话同一份优先级），“休息到几点”到点就醒：每 30 秒按时间重算。
struct OfficePage: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motionAllowed
    /// 内容有多宽（命令行工具编不了 @State 宏：State 类型直接用）：紧凑时名字那一栏跟着它定（DeskRow.nameWidth）
    private let listWidth = State<CGFloat?>(initialValue: nil)

    var body: some View {
        ScrollView {
            TimelineView(.periodic(from: .now, by: 30)) { ctx in
                let now = ctx.date.timeIntervalSince1970
                let office = model.office(now: now)
                let compact = model.officeLayout == .compact, filter = model.activeTeamFilter
                // 按 Team 筛选着：没有账号的组不摆「还没有账号、去添加」的空位（那是说这台 Mac 上没有，不是这个筛选下没有）
                let rooms = filter == .all ? office.rooms : office.rooms.filter { !$0.people.isEmpty }
                Staged(total: rooms.reduce(0) { $0 + max(1, $1.people.count) }, first: compact ? 15 : 9, key: [compact ? "compact" : "cards", "\(filter)"], spacing: 26) { room in
                    header(office)
                    if model.showWelcome {
                        WelcomeBanner()
                    }
                    TipCard(id: .office, title: "这一页怎么看", message: compact ? Self.compactTip : Self.cardsTip)
                    if model.state == nil {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.small)
                            Text("正在读取账号…").foregroundStyle(.secondary)
                        }
                    } else {
                        ForEach(Self.built(rooms, room), id: \.room.id) { r in
                            RoomSection(room: r.room, built: r.count, now: now, animate: motionAllowed, compact: compact, listWidth: listWidth.wrappedValue)
                        }
                        if rooms.isEmpty {
                            Text("「\(model.teamFilterTitle(filter))」这个筛选下没有账号。")
                                .font(.callout).foregroundStyle(.secondary)
                        }
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { listWidth.wrappedValue = $0 }
                .padding(.top, 24)
                .padding(.bottom, 36)
                .pageColumn()
            }
        }
        .navigationTitle("总览")
    }

    /// 现在一共能建 `n` 张卡片（见 `Staged`）：一组一组往下分，还没轮到的组先不建
    private static func built(_ rooms: [Office.Room], _ n: Int) -> [(room: Office.Room, count: Int)] {
        var left = n
        return rooms.compactMap { r in
            guard left > 0 else { return nil }
            defer { left -= max(1, r.people.count) }
            return (r, min(left, r.people.count))
        }
    }

    /// 页顶的提示卡片：两种样子各说各的（点过「知道了」两种都不再出现）
    private static let cardsTip = "每个账号一张卡片，图中是它当前的状态：屏幕在动表示在用；趴在桌上表示额度已用完，屏幕上显示几点恢复；椅子空着表示未登录，灰色的人表示登录的不是这个账号。左下角的小票是还能重置额度的次数，右下角的沙漏表示建议先用（本周额度即将重置、还剩不少）。用量下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。点击卡片查看详情，右键直接打开，拖动可调整顺序。账号多时，可以在标题右边换成紧凑的列表。"
    private static let compactTip = "每个账号一行：名字和套餐、当前的状态，右边是 5 小时和本周的用量；头像右下角有绿点表示在用。状态下面是上次模型检测的结论：绿点表示正常，红点表示疑似降智。小票是还能重置额度的次数，沙漏表示建议先用（本周额度即将重置、还剩不少）。点击一行查看详情，右键直接打开，拖动可调整顺序。标题右边可以换回卡片。"

    private func header(_ o: Office) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("总览").font(.system(size: 24, weight: .semibold))
                if model.stateLoading { ProgressView().controlSize(.small) }
                Spacer(minLength: 8)
                if model.teamFilterAvailable { TeamFilterMenu() }
                OfficeLayoutPicker()
            }
            Text(Texts.officeSummary(o.census))
                .font(.callout)
                .foregroundStyle(.secondary)
        }
    }
}

/// 一个组：标题（几个人、添加账号）和一排排工位；紧凑时是一块底色上的几行（和用量统计页的一组一样）。
private struct RoomSection: View {
    @Environment(AppModel.self) private var model
    let room: Office.Room
    /// 这一组现在建几张（见 `Staged`）
    let built: Int
    let now: Double
    let animate: Bool
    /// 紧凑：一个账号一行（OfficeLayout.compact）
    let compact: Bool
    /// 内容有多宽（紧凑时名字那一栏跟着它定）；还没量到是 nil
    let listWidth: CGFloat?
    /// 各张卡片（各行）排在哪儿、拖着的账号正在哪一张上面
    private let cells = State(initialValue: GridCells())
    private let over = State<Int?>(initialValue: nil)

    var body: some View {
        let add = model.addHandoff(room.department)
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(Texts.department(room.department)) {
                if !room.people.isEmpty {
                    Text("\(room.people.count) 个").font(.callout).foregroundStyle(.secondary)
                }
                SectionAction(add.title + "…", systemImage: "plus") { model.run(add) }
            }
            let people = Array(room.people.prefix(built).enumerated())
            if compact {
                if room.people.isEmpty {
                    EmptyDesk(title: emptyTitle, action: add.title + "…", compact: true) { model.run(add) }
                } else {
                    let nameWidth = DeskRow.nameWidth(listWidth: listWidth)
                    EvenGrid(minWidth: 300, spacing: 0, most: 1, cells: cells.wrappedValue) {
                        ForEach(people, id: \.element.id) { i, e in
                            VStack(spacing: 0) {
                                if i > 0 { Divider().padding(.horizontal, DeskRow.inset) }
                                DeskRow(employee: e, now: now, nameWidth: nameWidth, targeted: over.wrappedValue == i)
                            }
                        }
                    }
                    .onDrop(of: DeskDrop.types, delegate: drop)
                    .padding(.vertical, 4)
                    .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
                }
            } else {
                EvenGrid(minWidth: 228, maxWidth: 340, spacing: 16, cells: cells.wrappedValue) {
                    ForEach(people, id: \.element.id) { i, e in
                        DeskCard(employee: e, now: now, animate: animate, targeted: over.wrappedValue == i)
                    }
                    if room.people.isEmpty {
                        EmptyDesk(title: emptyTitle, action: add.title + "…") {
                            model.run(add)
                        }
                    }
                }
                .onDrop(of: DeskDrop.types, delegate: drop)
            }
        }
    }

    private var drop: DeskDrop {
        DeskDrop(cells: cells.wrappedValue, over: over) { id, i in
            if i < room.people.count { model.dropAccount(id, onto: room.people[i].account) }
        }
    }

    private var emptyTitle: String { "还没有 \(Texts.product(room.department.tool ?? .claude)) 账号" }
}

/// 拖着账号换位置：一组只有这一处接着，鼠标在哪一张上照 `cells` 找。每张卡片各挂一个 `.dropDestination` 的话，滚动时每一张都要跟着重算自己在哪儿，
/// 放在 LazyVGrid 里还会整张重画（16 个账号时滚一步要 12 毫秒，现在 3 毫秒）
private struct DeskDrop: DropDelegate {
    /// `.draggable` 给的是账号的 stableID，一段文字
    static let types: [UTType] = [.utf8PlainText]

    let cells: GridCells
    let over: State<Int?>
    let drop: @MainActor (String, Int) -> Void

    func dropUpdated(info: DropInfo) -> DropProposal? {
        let i = cells.cell(at: info.location)
        if over.wrappedValue != i { over.wrappedValue = i }
        return DropProposal(operation: i == nil ? .cancel : .copy)
    }

    func dropExited(info: DropInfo) { over.wrappedValue = nil }

    func performDrop(info: DropInfo) -> Bool {
        over.wrappedValue = nil
        guard let i = cells.cell(at: info.location), let item = info.itemProviders(for: Self.types).first else { return false }
        _ = item.loadObject(ofClass: String.self) { id, _ in
            if let id { Task { @MainActor in drop(id, i) } }
        }
        return true
    }
}

/// 一个工位：插画、名字和套餐徽章、现在怎么样、几行小用量（5 小时、本周、Claude 的 Fable），下面是上次模型检测的结论（DeskCheckMark）。
/// 整张卡片是按钮（打开账号页），右键和侧栏一样。
private struct DeskCard: View {
    @Environment(AppModel.self) private var model
    @Environment(Guide.self) private var guide
    @Environment(\.motionAllowed) private var motionAllowed
    let employee: Employee
    let now: Double
    let animate: Bool
    /// 别的卡片正拖到这张上面
    let targeted: Bool
    /// 悬停（命令行工具编不了 @State 宏：State 类型直接用）
    private let hover = State(initialValue: false)

    var body: some View {
        let e = employee, a = employee.account
        let resets = model.usage(for: a)?.resetCredits
        let label = Texts.deskLabel(e, appLabel: model.appLabel(a.tool), now: now, resets: resets)
        let on = hover.wrappedValue
        let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
        Button {
            model.show(a.ref)
        } label: {
            VStack(alignment: .leading, spacing: 10) {
                DeskScene(employee: e, animate: animate, now: now)
                    .overlay(alignment: .topLeading) { DeskWorkMark(employee: e, now: now, place: .scene) }
                    .overlay(alignment: .topTrailing) { DeskFlagMark(employee: e, place: .scene) }
                    .overlay(alignment: .bottomLeading) { DeskResetMark(credits: resets, now: now, place: .scene) }
                    .overlay(alignment: .bottomTrailing) { DeskUseFirstMark(employee: e, now: now, place: .scene) }
                info(a, e)
            }
            .padding(12)
            // 同一排的卡片一样高：有 Fable 的多一行小条，比没登录的高一截；矮的撑到这一排最高的，多出来的空在下面
            .frame(maxHeight: .infinity, alignment: .top)
            .background(shape.fill(on ? AnyShapeStyle(Color.primary.opacity(0.08)) : AnyShapeStyle(Surface.tile)))
            .overlay(shape.strokeBorder(targeted ? Color.accentColor : Color.primary.opacity(on ? 0.16 : 0), lineWidth: targeted ? 2 : 1))
            .contentShape(shape)
            // 指着时稍微放大一点（只在能动的时候：motionAllowed）
            .scaleEffect(on && motionAllowed ? 1.01 : 1)
            .motionAnimation(.snappy(duration: 0.18), value: on)
        }
        .buttonStyle(.plain)
        .onHover { hover.wrappedValue = $0 }
        .contextMenu { AccountMenu(account: a) }
        .draggable(a.stableID) { DeskDragPreview(account: a) }
        .help(label)
        .accessibilityLabel(label)
        .accessibilityHint("打开这个账号的页面")
    }

    @ViewBuilder
    private func info(_ a: Account, _ e: Employee) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Text(a.displayName).font(.callout.weight(.semibold)).lineLimit(1).truncationMode(.middle)
                if model.isOnTop(a) { OnTopMark() }
                Spacer(minLength: 4)
                if a.isAPI {
                    Text(nonEmpty(a.api?.model) ?? "第三方 API").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                } else if let p = nonEmpty(a.plan) {
                    PlanBadge(plan: p, tier: a.planTier, size: .compact)
                }
            }
            HStack(alignment: .center, spacing: 6) {
                if let act = model.activity(a.ref) {
                    ActivityMark(kind: act.kind, size: .mini)
                    Text(Texts.activity(act, appLabel: model.appLabel(a.tool))).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                } else {
                    DeskMoodMark(employee: e)
                    Text(deskMood(e, appLabel: model.appLabel(a.tool), now: now)).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 4)
                if let u = model.usage(for: a), u.source != .none {
                    UsageStack(usage: u, width: 26)
                }
            }
            .frame(minHeight: 28)
            DeskCheckMark(employee: e, now: now)
            DeskRiskMark(employee: e)
            DeskSafeguardMark(employee: e, now: now)
            if guide.showDetails, let n = a.node {
                Text([n, a.port.map { "端口 \($0)" }, a.group].compactMap { $0 }.joined(separator: " · "))
                    .font(.caption2).foregroundStyle(.tertiary).lineLimit(1)
            }
        }
    }
}

/// 上次模型检测的结论（Employee.checked：比出了结论的系列，登录有问题时没有）：一个系列一句「Fable 正常 92%」，前面的小圆点是结论的颜色
/// （Palette.fingerprint：正常绿、疑似降智红、和要的不一样橙；字照旧是灰的，颜色只在圆点上）。卡片上在用量下面、紧凑的一行里在状态
/// 下面：几个系列排成一行，放不下时一个系列一行。鼠标指着说各系列的细节、什么时候在哪台设备上检测的
private struct DeskCheckMark: View {
    let employee: Employee
    let now: Double

    var body: some View {
        let shown = employee.checked
        if !shown.isEmpty, let result = employee.account.fingerprint {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) { items(shown) }
                VStack(alignment: .leading, spacing: 2) { items(shown) }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            .help(Texts.fingerprintGlanceHelp(result, models: shown, now: now))
        }
    }

    private func items(_ shown: [FingerprintModel]) -> some View {
        ForEach(shown) { m in
            HStack(spacing: 5) {
                Circle().fill(Palette.fingerprint(m.shownVerdict)).frame(width: 6, height: 6)
                Text(Texts.fingerprintGlance(m)).lineLimit(1)
            }
        }
    }
}

/// 总览高信噪比风控短警示（仅高风险、已封禁、疑似封禁或处于高危关联簇时展示；低/中风险完全不占位置）
private struct DeskRiskMark: View {
    let employee: Employee

    var body: some View {
        if let rk = employee.riskGlance {
            HStack(spacing: 5) {
                Circle().fill(Palette.risk(rk)).frame(width: 6, height: 6)
                Text(rk.glance).lineLimit(1)
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            .help(Texts.riskGlanceHelp(rk))
        }
    }
}

/// 触发了 SafeGuard、正建议停一停的（Employee.safeguardUntil）：「触发 SafeGuard，建议停到 16:00」。过了就没有
private struct DeskSafeguardMark: View {
    let employee: Employee
    let now: Double

    var body: some View {
        if let until = employee.safeguardUntil {
            HStack(spacing: 5) {
                Circle().fill(Color.orange).frame(width: 6, height: 6)
                Text(Texts.safeguardGlance(until: until, now: now)).lineLimit(1)
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            .help(Texts.safeguardAdvice(until: until, now: now))
        }
    }
}

private extension View {
    /// 插画角上的小胶囊：文字灰色，不抢插画（颜色只表达状态）。
    func sceneBadge() -> some View {
        font(.caption2.weight(.semibold))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Capsule().fill(.background.opacity(0.85)))
            .overlay(Capsule().strokeBorder(Surface.hairline, lineWidth: 0.5))
    }

    /// 工位上的小标记：卡片上是插画角上的小胶囊，紧凑的一行里是不带底的灰字（不为装饰画框）
    @ViewBuilder
    func markStyle(_ place: DeskMarkPlace) -> some View {
        switch place {
        case .scene: sceneBadge()
        case .inline: font(.caption.weight(.medium)).foregroundStyle(.secondary)
        }
    }
}

/// 卡片下面那一行、紧凑的一行里的那一句：现在怎么样（短写法，在用什么看小图标，整句在悬停提示和读屏里）；外包的写上是哪个程序用的接口（Claude Code、Codex：第三方 API 的模型不是 Claude、ChatGPT）
private func deskMood(_ e: Employee, appLabel: String, now: Double) -> String {
    let m = Texts.mood(e, appLabel: appLabel, now: now, brief: true)
    return e.account.isAPI ? Texts.cliProduct(e.account.tool) + " · " + m : m
}

/// 工位上的小标记画在哪：卡片插画的角上，还是紧凑的一行里状态后面
private enum DeskMarkPlace { case scene, inline }

/// 状态前面的小记号：颜色只表达状态（正常时不出现绿色以外的；在用、又有问题时是问题的颜色，文字照样以“在用”开头）
private struct DeskMoodMark: View {
    let employee: Employee

    var body: some View {
        let e = employee
        switch e.mood == .working ? e.trouble ?? .working : e.mood {
        case .working: Circle().fill(Color.green).frame(width: 6, height: 6)
        case .absent: Circle().fill(Color.gray).frame(width: 6, height: 6)
        case .wrongPerson, .expired: Circle().fill(Color.orange).frame(width: 6, height: 6)
        case .unwell(let a): Circle().fill(a.severe ? Color.red : Color.orange).frame(width: 6, height: 6)
        case .resting: Image(systemName: "moon.zzz.fill").font(.caption2).foregroundStyle(.secondary)
        case .idle: EmptyView()
        }
    }
}

/// 在用什么（桌面 App、命令行会话几个）：卡片插画的左上角
private struct DeskWorkMark: View {
    @Environment(AppModel.self) private var model
    let employee: Employee
    let now: Double
    let place: DeskMarkPlace

    var body: some View {
        let e = employee
        if e.isWorking {
            HStack(spacing: 4) {
                if e.app { Image(systemName: "macwindow") }
                if e.sessions > 0 {
                    Image(systemName: "terminal")
                    if e.sessions > 1 { Text("\(e.sessions)").monospacedDigit() }
                }
            }
            .markStyle(place)
            .help(Texts.working(app: e.app, appLabel: model.appLabel(e.account.tool), sessions: e.sessions, since: e.since, now: now,
                                usd: e.usd, usdSessions: e.usdSessions))
        }
    }
}

/// 头条之外还要提一句的（额度快用完、泄露、纯净度低是橙色；没装 App、没检测过只是提示）：卡片插画的右上角
private struct DeskFlagMark: View {
    @Environment(AppModel.self) private var model
    let employee: Employee
    let place: DeskMarkPlace

    var body: some View {
        let e = employee
        let notes = Texts.flags(e.flags, appLabel: model.appLabel(e.account.tool))
        if !notes.isEmpty {
            let warn = e.flags.contains(where: \.warns)
            Image(systemName: warn ? "exclamationmark.circle.fill" : "info.circle")
                .font(.callout)
                .foregroundStyle(warn ? Color.orange : Color.secondary)
                .background(Circle().fill(.background).padding(1).opacity(place == .scene ? 1 : 0))
                .help(notes.joined(separator: "；"))
        }
    }
}

/// 还能重置几次额度，一张小票一次（太多了写 +N），旁边是最早什么时候过期。没有机会时不画：卡片插画的左下角
private struct DeskResetMark: View {
    let credits: ResetCredits?
    let now: Double
    let place: DeskMarkPlace

    var body: some View {
        if let rc = credits, let n = rc.availableCount, let summary = Texts.resetSummary(rc, now: now) {
            let drawn = min(n, 5)
            HStack(spacing: 3) {
                ForEach(0..<drawn, id: \.self) { _ in Image(systemName: "ticket.fill") }
                if n > drawn { Text("+\(n - drawn)").monospacedDigit() }
                if let epoch = rc.nextExpiresEpoch {
                    Text(Texts.expiryText(epoch: epoch, now: now)).lineLimit(1).padding(.leading, 2)
                }
            }
            .markStyle(place)
            .help(summary)
        }
    }
}

/// 本周额度快重置了、还剩不少，建议先用这个账号（沙漏是强调色：提示，不是警告）：卡片插画的右下角
private struct DeskUseFirstMark: View {
    let employee: Employee
    let now: Double
    let place: DeskMarkPlace

    var body: some View {
        if let f = employee.useFirst {
            HStack(spacing: 3) {
                Image(systemName: "hourglass").foregroundStyle(Color.accentColor)
                Text("建议先用")
            }
            .markStyle(place)
            .help(Texts.useFirst(f, now: now))
        }
    }
}

/// 紧凑的总览里的一行（OfficeLayout.compact）：头像（在用时右下角有绿点）、名字和套餐、现在怎么样（和卡片下面那一行同一句），卡片插画角上的
/// 那几样（在用什么、头条之外的小标记、还能重置几次、建议先用）跟在后面，那一句下面是上次模型检测的结论（DeskCheckMark），右边是几行小用量。
/// 整行是按钮（打开账号页），右键、拖动和卡片一样。
private struct DeskRow: View {
    @Environment(AppModel.self) private var model
    @Environment(Guide.self) private var guide
    let employee: Employee
    let now: Double
    /// 头像和名字那一栏多宽（nameWidth(listWidth:)：各组的行上下对齐）
    let nameWidth: CGFloat
    /// 别的账号正拖到这一行上面
    let targeted: Bool
    /// 悬停（命令行工具编不了 @State 宏：State 类型直接用）
    private let hover = State(initialValue: false)

    /// 行的左右内边距（组里的分隔线也缩进这么多）
    static let inset: CGFloat = 14
    /// 那一句前面的记号占多宽、和那一句隔多远：换到下一行的小标记、显示细节时的那一行跟那一句的字对齐
    static let mark: CGFloat = 12
    static let markGap: CGFloat = 6

    /// 头像和名字那一栏：宽窗口 220，窄了跟着收（最窄 160），把地方留给那一句（名字太长时中间省略，鼠标指着整行有整句）
    static func nameWidth(listWidth: CGFloat?) -> CGFloat {
        guard let w = listWidth else { return 220 }
        return min(220, max(160, ((w - inset * 2) * 0.3).rounded()))
    }

    var body: some View {
        let e = employee, a = employee.account
        let resets = model.usage(for: a)?.resetCredits
        let label = Texts.deskLabel(e, appLabel: model.appLabel(a.tool), now: now, resets: resets)
        let shape = RoundedRectangle(cornerRadius: Radius.inner, style: .continuous)
        Button {
            model.show(a.ref)
        } label: {
            HStack(spacing: 14) {
                HStack(spacing: 10) {
                    AccountAvatar(account: a, size: 28, dot: 9)
                    names(a)
                }
                .frame(width: nameWidth, alignment: .leading)
                status(e, resets: resets)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if let u = model.usage(for: a), u.source != .none {
                    UsageStack(usage: u)
                }
            }
            .padding(.horizontal, Self.inset)
            .padding(.vertical, 8)
            .frame(minHeight: 50)
            .contentShape(Rectangle())
            .background(shape.fill(hover.wrappedValue ? Color.primary.opacity(0.05) : .clear).padding(.horizontal, 4))
            .overlay(shape.strokeBorder(Color.accentColor, lineWidth: 2).padding(.horizontal, 4).opacity(targeted ? 1 : 0))
        }
        .buttonStyle(.plain)
        .onHover { hover.wrappedValue = $0 }
        .contextMenu { AccountMenu(account: a) }
        .draggable(a.stableID) { DeskDragPreview(account: a) }
        .help(label)
        .accessibilityLabel(label)
        .accessibilityHint("打开这个账号的页面")
    }

    /// 名字（置顶的后面一个小图钉），下面是套餐徽章；外包写它的模型
    private func names(_ a: Account) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                Text(a.displayName).font(.body.weight(.medium)).lineLimit(1).truncationMode(.middle)
                if model.isOnTop(a) { OnTopMark() }
            }
            if a.isAPI {
                Text(nonEmpty(a.api?.model) ?? "第三方 API").font(.caption).foregroundStyle(.secondary).lineLimit(1)
            } else if let p = nonEmpty(a.plan) {
                PlanBadge(plan: p, tier: a.planTier, size: .compact)
            }
        }
    }

    /// 现在怎么样（在做的事：登录、检测……时是它），后面跟着插画角上的那几样；一行放不下时那几样换到下一行，那一句最多折成两行。
    /// 下面一行是上次模型检测的结论（和那一句的字对齐）；显示细节时最下面一行是节点、端口、分组
    private func status(_ e: Employee, resets: ResetCredits?) -> some View {
        let a = e.account
        let marked = e.isWorking || !e.flags.isEmpty || e.useFirst != nil
            || (resets.map { $0.availableCount != nil && Texts.resetSummary($0, now: now) != nil } ?? false)
        return VStack(alignment: .leading, spacing: 3) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) {
                    mood(e)
                    marks(e, resets: resets)
                }
                VStack(alignment: .leading, spacing: 3) {
                    mood(e, lines: 2)
                    if marked {
                        HStack(spacing: 10) { marks(e, resets: resets) }
                            .padding(.leading, Self.mark + Self.markGap)
                    }
                }
            }
            DeskCheckMark(employee: e, now: now)
                .padding(.leading, Self.mark + Self.markGap)
            DeskRiskMark(employee: e)
                .padding(.leading, Self.mark + Self.markGap)
            DeskSafeguardMark(employee: e, now: now)
                .padding(.leading, Self.mark + Self.markGap)
            if guide.showDetails, let n = a.node {
                Text([n, a.port.map { "端口 \($0)" }, a.group].compactMap { $0 }.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.tertiary).lineLimit(1)
                    .padding(.leading, Self.mark + Self.markGap)
            }
        }
    }

    /// 那一句和前面的记号（在做的事：登录、检测……时是转圈）。记号占着固定的宽，空闲时没有记号也占着（各行的那一句从同一处开始），
    /// 和那一句的第一行对齐
    private func mood(_ e: Employee, lines: Int = 1) -> some View {
        let a = e.account
        let act = model.activity(a.ref)
        return HStack(alignment: .firstTextBaseline, spacing: Self.markGap) {
            Text(verbatim: " ").frame(width: Self.mark).overlay {
                if let act { ActivityMark(kind: act.kind, size: .mini) } else { DeskMoodMark(employee: e) }
            }
            Text(act.map { Texts.activity($0, appLabel: model.appLabel(a.tool)) } ?? deskMood(e, appLabel: model.appLabel(a.tool), now: now))
                .lineLimit(lines)
        }
        .font(.callout)
        .foregroundStyle(.secondary)
        .fixedSize(horizontal: false, vertical: true)
    }

    /// 插画角上的那几样：在用什么、头条之外的小标记、还能重置几次、建议先用（没有的不画）
    @ViewBuilder
    private func marks(_ e: Employee, resets: ResetCredits?) -> some View {
        DeskWorkMark(employee: e, now: now, place: .inline)
        DeskFlagMark(employee: e, place: .inline)
        DeskResetMark(credits: resets, now: now, place: .inline)
        DeskUseFirstMark(employee: e, now: now, place: .inline)
    }
}

/// 总览怎么排（标题右边）：卡片（带插画）、紧凑（一个账号一行）。记在 App 的设置里（AppModel.officeLayout）
private struct OfficeLayoutPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Picker("显示方式", selection: Binding(get: { model.officeLayout }, set: { model.officeLayout = $0 })) {
            Label("卡片", systemImage: "square.grid.2x2").tag(OfficeLayout.cards)
            Label("紧凑", systemImage: "list.bullet").tag(OfficeLayout.compact)
        }
        .pickerStyle(.segmented)
        .labelStyle(.iconOnly)
        .labelsHidden()
        .fixedSize()
        .help("卡片：每个账号一张卡片，图中是它当前的状态；紧凑：每个账号一行，账号多时一屏看得全")
    }
}

/// 拖动时跟着鼠标的小卡片（整张工位带动画，拖着太重）。
private struct DeskDragPreview: View {
    let account: Account

    var body: some View {
        Text(account.displayName)
            .font(.callout.weight(.medium))
            .lineLimit(1)
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background(Capsule().fill(.regularMaterial))
    }
}

/// 空着的工位（这个组还没有账号）：整张是按钮，点了添加账号。紧凑时是一行那么高。
private struct EmptyDesk: View {
    let title: String
    let action: String
    var compact = false
    let run: () -> Void

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: compact ? Radius.tile : Radius.card, style: .continuous)
        Button(action: run) {
            Group {
                if compact {
                    HStack(spacing: 10) {
                        Image(systemName: "chair.lounge").font(.system(size: 17)).foregroundStyle(.tertiary)
                        Text(title).font(.callout).foregroundStyle(.secondary)
                        Text(action).font(.callout).foregroundStyle(.tint)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, DeskRow.inset)
                    .frame(maxWidth: .infinity, minHeight: 50)
                } else {
                    VStack(spacing: 8) {
                        Image(systemName: "chair.lounge").font(.system(size: 28)).foregroundStyle(.tertiary)
                        Text(title).font(.callout).foregroundStyle(.secondary)
                        Text(action).font(.caption).foregroundStyle(.tint)
                    }
                    .frame(maxWidth: .infinity, minHeight: 190)
                }
            }
            .contentShape(shape)
            .overlay(shape.strokeBorder(style: StrokeStyle(lineWidth: 1, dash: [5, 4])).foregroundStyle(.tertiary))
        }
        .buttonStyle(.plain)
    }
}
