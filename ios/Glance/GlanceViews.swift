import SwiftUI
import WidgetKit

/// 小组件的样子（照 Mac App 的菜单栏面板：每个账号一行，头像、名字、现在怎样、5 小时和本周用了多少）：小组件和 App 里截图用的那一页
/// （GlanceGallery）都画它。小的：两个账号，各两行（名字；5 小时、本周用了多少，有问题时是那句话），底下是几分钟前更新的；中的：最多
/// 四个账号，各一行；大的：最多六个账号，各两行（名字和那句话，右边两条用量）；再多的写「另有几个账号」。锁屏上的写名字和用了多少
struct GlanceView: View {
    let snapshot: GlanceSnapshot?
    /// 哪个工具的账号（claude、codex、agy）
    let tool: String
    let family: WidgetFamily
    let now: Date
    @Environment(\.dynamicTypeSize) private var size

    private var rows: [GlanceAccount] { snapshot?.accounts.filter { $0.tool == tool } ?? [] }

    /// 小组件多大是定死的：系统的字号调大以后少放几个账号（fitting），字也只跟着大到一行还写得下的那一档
    var body: some View {
        Group {
            switch family {
            case .accessoryRectangular, .accessoryInline, .accessoryCircular: fitting([3, 2]) { lockScreen($0) }
            case .systemSmall: small
            case .systemMedium: fitting([4, 3, 2]) { list(limit: $0, spacing: 7) { lineRow($0) } }
            default: fitting([6, 5, 4, 3, 2]) { list(limit: $0, spacing: 10) { tallRow($0) } }
            }
        }
        .dynamicTypeSize(...(family == .systemLarge ? DynamicTypeSize.accessibility1 : .xxxLarge))
    }

    /// 平常照 limits 的第一个放几个账号；字调大以后高度放不下时，照后面的少放
    private func fitting<Rows: View>(_ limits: [Int], @ViewBuilder rows: @escaping (Int) -> Rows) -> some View {
        ViewThatFits(in: .vertical) {
            ForEach(size > .large ? limits : [limits[0]], id: \.self) { rows($0) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    // MARK: 主屏幕上的

    /// 小的：平常两个账号和几分钟前更新的；字调大以后先不写几分钟前更新的，再只放一个账号
    private var small: some View {
        ViewThatFits(in: .vertical) {
            small(2, updated: true)
            if size > .large {
                small(2, updated: false)
                small(1, updated: true)
                small(1, updated: false)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func small(_ limit: Int, updated: Bool) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack(spacing: 6) {
                title
                Spacer(minLength: 4)
                if !rows.isEmpty { Text("\(rows.count) 个").font(.caption2).foregroundStyle(.secondary) }
            }
            if rows.isEmpty {
                empty
            } else {
                // 每一行要多高就多高：不然 VStack 平分着给，下面明明空着，能折成两行的那一句也只剩一行
                ForEach(rows.prefix(limit)) { smallRow($0).fixedSize(horizontal: false, vertical: true) }
                if updated, let s = snapshot {
                    // 靠底用 frame，不用 Spacer：Spacer 前后各空一段，ViewThatFits 量高时会多算一段，明明放得下也不写了
                    Text(GlanceText.updated(now.timeIntervalSince(s.taken))).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    /// 中的、大的：上面是工具和几分钟前更新的，下面一个账号一行（点它打开 App 里这个账号的那一页），放不下的写「另有几个账号」
    private func list<Row: View>(limit: Int, spacing: CGFloat, @ViewBuilder row: @escaping (GlanceAccount) -> Row) -> some View {
        let shown = rows.count > limit ? limit - 1 : rows.count
        return VStack(alignment: .leading, spacing: spacing) {
            HStack(spacing: 6) {
                title
                Spacer(minLength: 4)
                if let s = snapshot, !rows.isEmpty {
                    Text(GlanceText.updated(now.timeIntervalSince(s.taken))).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            if rows.isEmpty {
                empty
            } else {
                ForEach(rows.prefix(shown)) { a in
                    // Link 把里面的字染成 tint 的颜色：底色换回正文的颜色（.primary 是相对 tint 的那一层，不行）
                    Link(destination: GlanceLink.account(a)) { row(a).foregroundStyle(Color.primary) }
                        .fixedSize(horizontal: false, vertical: true)
                }
                if shown < rows.count {
                    Text("另有 \(rows.count - shown) 个账号").font(.caption2).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var title: some View {
        Text(GlanceText.toolName(tool)).font(.caption.weight(.semibold)).lineLimit(1)
    }

    private var empty: some View {
        VStack(alignment: .leading) {
            Spacer(minLength: 0)
            Text(snapshot == nil ? "打开 cca 和电脑配对后，这里显示各个账号的额度。" : "配对的电脑上没有 \(GlanceText.toolName(tool)) 的账号。")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
    }

    /// 有问题（不只是在用、空闲）：写那句话，不写用量
    private func troubled(_ st: GlanceState) -> Bool { st.mark != .none && st.mark != .busy }

    /// 小的：名字一行，下面是 5 小时、本周用了多少（有问题时是那句话）
    private func smallRow(_ a: GlanceAccount) -> some View {
        let st = a.state(at: now)
        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 5) {
                GlanceAvatar(account: a, size: 18)
                Text(a.name).font(.caption.weight(.semibold)).lineLimit(1)
                Spacer(minLength: 0)
                if let r = st.risk { riskMark(r) } else if st.useFirst { useFirstMark }
                GlanceMarkView(mark: st.mark)
            }
            if troubled(st) || a.meters.isEmpty {
                Text(st.line).font(.caption2).foregroundStyle(.secondary).lineLimit(size > .large ? 2 : 1)
            } else {
                let figures = ForEach(Array(a.meters.prefix(2).enumerated()), id: \.offset) { _, m in figure(m) }
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) { figures }
                    // 字调大以后一行写不下两条的：一条一行
                    if size > .large { VStack(alignment: .leading, spacing: 1) { figures } }
                }
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// 中的：头像、名字、记号，右边是两条短的用量（有问题时是那句话）。字调大以后名字先写全：用量放不下时不画小条，那句话放不下时写短的
    /// （brief），短的也放不下就折成两行
    private func lineRow(_ a: GlanceAccount) -> some View {
        let st = a.state(at: now)
        let says = troubled(st) || a.meters.isEmpty
        return Group {
            if size <= .large {
                line(a, st) { if says { note(st.line) } else { meters(a, bar: 24) } }
            } else if says {
                ViewThatFits(in: .horizontal) {
                    line(a, st) { note(st.line) }
                    line(a, st) { note(brief(a)) }
                    line(a, st, wraps: true) { note(brief(a)) }
                }
            } else {
                ViewThatFits(in: .horizontal) {
                    line(a, st) { meters(a, bar: 24) }
                    line(a, st) { meters(a, bar: nil) }
                }
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// 中的一行：左边总是头像、名字、记号。wraps：右边的能折成两行（名字最多占一半）
    private func line<Right: View>(_ a: GlanceAccount, _ st: GlanceState, wraps: Bool = false, @ViewBuilder right: () -> Right) -> some View {
        HStack(spacing: 6) {
            GlanceAvatar(account: a, size: 20)
            Text(a.name).font(.footnote.weight(.semibold)).lineLimit(1)
            if let r = st.risk { riskMark(r) } else if st.useFirst { useFirstMark }
            GlanceMarkView(mark: st.mark)
            if wraps {
                right().lineLimit(2).multilineTextAlignment(.trailing).frame(maxWidth: .infinity, alignment: .trailing)
            } else {
                Spacer(minLength: 6)
                right().lineLimit(1).layoutPriority(1)
            }
        }
    }

    private func note(_ s: String) -> some View {
        Text(s).font(.caption).foregroundStyle(.secondary)
    }

    /// 左右排的两条用量；bar 是 nil 时不画小条
    private func meters(_ a: GlanceAccount, bar: CGFloat?) -> some View {
        HStack(spacing: 10) {
            ForEach(Array(a.meters.prefix(2).enumerated()), id: \.offset) { _, m in meter(m, bar: bar, column: false) }
        }
    }

    /// 大的：名字、那句话两行，右边两条用量上下排
    private func tallRow(_ a: GlanceAccount) -> some View {
        let st = a.state(at: now)
        return HStack(spacing: 8) {
            GlanceAvatar(account: a, size: 26)
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 4) {
                    Text(a.name).font(.subheadline.weight(.semibold)).lineLimit(1)
                    if let r = st.risk { riskMark(r) } else if st.useFirst { useFirstMark }
                }
                HStack(spacing: 4) {
                    GlanceMarkView(mark: st.mark)
                    Text(st.risk.map { "\(st.line) · \($0)" } ?? st.line).font(.caption2).foregroundStyle(.secondary).lineLimit(size > .large ? 2 : 1)
                }
            }
            Spacer(minLength: 6)
            VStack(alignment: .trailing, spacing: 3) {
                ForEach(Array(a.meters.prefix(2).enumerated()), id: \.offset) { _, m in meter(m, bar: 34, column: true) }
            }
            .layoutPriority(size > .large ? 1 : 0)   // 字调大以后先排它：左边还有空，标签别先缩小
        }
        .accessibilityElement(children: .combine)
    }

    private var useFirstMark: some View {
        Image(systemName: "hourglass").font(.caption2).foregroundStyle(.blue).accessibilityLabel("建议先用")
    }

    private func riskMark(_ text: String) -> some View {
        Image(systemName: "exclamationmark.shield.fill").font(.caption2).foregroundStyle(.red).accessibilityLabel(text)
    }

    /// 一条用量（和总览卡片上的小条一样：过了重置时间写「已重置」，还没有数据写「—」，70% 起字也上色）。column：上下排的几条
    /// 标签右对齐成一列（模型名比「5h」「周」宽：放不下时先缩小；字调大以后给它多留一些）；一行里左右排的标签多宽占多宽
    private func meter(_ m: GlanceMeter, bar: CGFloat?, column: Bool) -> some View {
        let reset = m.isReset(at: now)
        return HStack(spacing: 4) {
            Text(m.label).font(.caption2).foregroundStyle(.secondary).lineLimit(1).minimumScaleFactor(0.7)
                .frame(maxWidth: column ? (size > .large && m.label.count > 2 ? 64 : 40) : nil, alignment: .trailing)
                .fixedSize(horizontal: !column, vertical: false)
            if let bar {
                GlanceBar(fraction: reset ? 0 : (m.percent ?? 0) / 100, color: UsageTint.color(m.percent ?? 0), dim: m.stale)
                    .frame(width: bar, height: 4)
            }
            Text(value(m, reset)).font(.caption2.weight(.semibold).monospacedDigit()).foregroundStyle(textColor(m, reset))
                .fixedSize()
                .frame(minWidth: 30, alignment: .trailing)
                .fixedSize()   // 一行挤的时候这一格也照字的宽算：不然只留 30，字伸出来压在小条上
        }
    }

    /// 只有字的一条（小的）：「5h 42%」
    private func figure(_ m: GlanceMeter) -> some View {
        let reset = m.isReset(at: now)
        return HStack(spacing: 3) {
            Text(m.label).foregroundStyle(.secondary).lineLimit(1)
            Text(value(m, reset)).fontWeight(.semibold).monospacedDigit().foregroundStyle(textColor(m, reset))
        }
        .font(.caption2)
    }

    private func value(_ m: GlanceMeter, _ reset: Bool) -> String {
        m.percent.map { reset ? "已重置" : GlanceText.percent($0) } ?? "—"
    }

    private func textColor(_ m: GlanceMeter, _ reset: Bool) -> Color {
        guard let p = m.percent, !reset, !m.stale else { return .secondary }
        return p < 70 ? .primary : UsageTint.color(p)
    }

    // MARK: 锁屏上的

    private func lockScreen(_ limit: Int) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            if rows.isEmpty {
                Text(GlanceText.toolName(tool)).font(.headline)
                Text(snapshot == nil ? "打开 cca 后显示" : "没有账号").font(.caption).foregroundStyle(.secondary)
            } else {
                ForEach(rows.prefix(limit)) { a in
                    HStack(spacing: 4) {
                        if size > .large {
                            // 字调大以后先放得下后面的，名字占剩下的（至少写得下两个字）
                            Text(a.name).lineLimit(1).frame(minWidth: 36, maxWidth: .infinity, alignment: .leading)
                            Text(brief(a)).monospacedDigit().lineLimit(1).layoutPriority(1)
                        } else {
                            // 名字最多占一半左右，后面的放不下时截断
                            Text(a.name).lineLimit(1).frame(maxWidth: 72, alignment: .leading).layoutPriority(1)
                            Spacer(minLength: 2)
                            Text(brief(a)).monospacedDigit().lineLimit(1)
                        }
                    }
                    .font(.caption)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }

    /// 锁屏上一个账号后面写的：5 小时、本周各用了多少；额度用完、有问题时是那一样
    private func brief(_ a: GlanceAccount) -> String {
        let st = a.state(at: now)
        if st.mark == .usedUp { return "额度用完" }
        if troubled(st) { return st.line }
        let parts = a.meters.prefix(2).map { value($0, $0.isReset(at: now)) }
        return parts.isEmpty ? st.line : parts.joined(separator: " · ")
    }
}

/// 头像（和 App 的 AccountAvatar 一样：那台电脑给的颜色和字；没有字时是个人的图标）
struct GlanceAvatar: View {
    let account: GlanceAccount
    let size: CGFloat

    var body: some View {
        ZStack {
            Circle().fill(account.color.flatMap { Color(hexString: $0) } ?? Color.gray.opacity(0.6))
            if account.badge.isEmpty {
                Image(systemName: "person.fill").font(.system(size: size * 0.4, weight: .semibold)).foregroundStyle(.white)
            } else {
                Text(account.badge)
                    .font(.system(size: size * 0.44, weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .padding(size * 0.1)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 那句话前面的小记号（GlanceMark）
struct GlanceMarkView: View {
    let mark: GlanceMark

    var body: some View {
        switch mark {
        case .usedUp: Image(systemName: "moon.zzz.fill").font(.caption2).foregroundStyle(.secondary)
        case .loggedOut: dot(.gray)
        case .warn: dot(.orange)
        case .bad: dot(.red)
        case .busy: dot(.green)
        case .none: EmptyView()
        }
    }

    private func dot(_ c: Color) -> some View {
        Circle().fill(c).frame(width: 6, height: 6)
    }
}

/// 用量的小条
struct GlanceBar: View {
    let fraction: Double
    let color: Color
    var dim = false

    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.primary.opacity(0.09))
                Capsule().fill(color.opacity(dim ? 0.4 : 1)).frame(width: g.size.width * min(max(fraction, 0), 1))
            }
        }
    }
}

/// 用量的颜色档（和 Mac App 的 Palette.usage 一样：固定的语义色）：70% 以下绿、70–89% 橙、90% 以上红。App 的 Palette.usage 用的就是它
enum UsageTint {
    static func color(_ percent: Double) -> Color {
        percent >= 90 ? .red : percent >= 70 ? .orange : .green
    }
}

/// App 和小组件都用的几句（App 的 Texts.toolName、Texts.percent 用的就是这里的）
enum GlanceText {
    static func toolName(_ tool: String) -> String {
        switch tool {
        case "claude": return "Claude"
        case "codex": return "ChatGPT"
        case "agy": return "Gemini"
        default: return tool
        }
    }

    static func percent(_ p: Double) -> String {
        "\(Int(p.rounded()))%"
    }

    /// 小组件底下的「几分钟前更新」：说法和 App 的 Texts.agoPhrase 一样，分得粗一点（5 分钟以内每分钟、一小时以内每 5 分钟、
    /// 再往后每小时换一次字：小组件只在时间线上的那几个时候重画，GlanceTimeline）
    static func updated(_ seconds: Double) -> String {
        let m = Int(max(seconds, 0) / 60)
        if m < 1 { return "刚刚更新" }
        if m < 5 { return "\(m) 分钟前更新" }
        if m < 60 { return "\(m / 5 * 5) 分钟前更新" }
        if m < 1440 { return "\(m / 60) 小时前更新" }
        return "\(m / 1440) 天前更新"
    }

    /// 上面那几档换字的时候（离 App 取到数据多少秒）
    static let updatedSteps: [TimeInterval] = [60, 120, 180, 240] + stride(from: 300.0, to: 3600, by: 300) + stride(from: 3600.0, through: 86400, by: 3600)
}

extension Color {
    init(hex: UInt32) {
        self = Color(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
                     blue: Double(hex & 0xFF) / 255, opacity: 1)
    }

    /// 「#RRGGBB」（账号头像的颜色，那台电脑给的）
    init?(hexString s: String) {
        guard s.utf8.count == 7, s.hasPrefix("#"), let v = UInt32(s.dropFirst(), radix: 16) else { return nil }
        self.init(hex: v)
    }
}
