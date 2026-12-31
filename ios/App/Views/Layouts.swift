import SwiftUI

// 几种排法，Mac App 和 iPhone App 共用。

/// 自定义的排法都照它写：里面没有对齐线（文字的基线、左右边）报给外面。不说的话，外面的 VStack、HStack 每问一次，系统就把里面的全摆一遍去找，
/// 几十张卡片的一格改一点就要几十毫秒
protocol PlainLayout: Layout {}

extension PlainLayout {
    func explicitAlignment(of guide: HorizontalAlignment, in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) -> CGFloat? { nil }
    func explicitAlignment(of guide: VerticalAlignment, in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) -> CGFloat? { nil }
}

/// 一页很多张卡片、很多行，一打开先建前 `first` 个，剩下的接着几帧里补上（`content` 拿到的是现在一共能建几个）：一个要几毫秒到十几毫秒，几十个一次建完会卡一下；
/// 用 LazyVStack、LazyVGrid 的话是滚到哪儿卡到哪儿。`key` 换了（换了一种样子、换了筛选）从头来
struct Staged<Key: Hashable, Content: View>: View {
    let total: Int
    let first: Int
    let key: Key
    let spacing: CGFloat
    let content: (Int) -> Content
    private let built = State<(key: Key, count: Int)?>(initialValue: nil)

    init(total: Int, first: Int = 8, key: Key = 0, spacing: CGFloat, @ViewBuilder content: @escaping (Int) -> Content) {
        self.total = total
        self.first = first
        self.key = key
        self.spacing = spacing
        self.content = content
    }

    private struct Work: Hashable { let total: Int, key: Key }

    private var count: Int { built.wrappedValue.flatMap { $0.key == key ? $0.count : nil } ?? first }

    var body: some View {
        VStack(alignment: .leading, spacing: spacing) { content(count) }
            .task(id: Work(total: total, key: key)) {
                while count < total {
                    try? await Task.sleep(nanoseconds: 16_000_000)
                    if Task.isCancelled { return }
                    built.wrappedValue = (key, count + 3)
                }
            }
    }
}

/// 几个小胶囊、几小段字挨着排，放不下的换到下一行，一行里矮的对着中间；一个就比整行宽的（名字很长的 Team）压到一行宽，里面的字自己省略
struct ChipFlow: PlainLayout {
    let spacing: CGFloat
    /// 上下两行隔多远（不给就和左右一样）
    var lines: CGFloat?

    private func place(_ width: CGFloat, _ subviews: Subviews) -> (at: [CGRect], size: CGSize) {
        var at: [CGRect] = [], x: CGFloat = 0, y: CGFloat = 0, tall: CGFloat = 0, wide: CGFloat = 0, first = 0
        func endLine() {
            for i in first..<at.count { at[i].origin.y = y + (tall - at[i].height) / 2 }
            first = at.count
        }
        for s in subviews {
            var size = s.sizeThatFits(.unspecified)
            if size.width > width { size = s.sizeThatFits(ProposedViewSize(width: width, height: nil)) }
            // 正好放得下的，别因为小数的零头换行
            if x > 0, x + size.width > width + 0.5 {
                endLine()
                (x, y, tall) = (0, y + tall + (lines ?? spacing), 0)
            }
            at.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            (tall, wide) = (max(tall, size.height), max(wide, x + size.width))
            x += size.width + spacing
        }
        endLine()
        return (at, CGSize(width: wide, height: y + tall))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { place(proposal.width ?? .infinity, subviews).size }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (s, r) in zip(subviews, place(b.width, subviews).at) { s.place(at: CGPoint(x: b.minX + r.minX, y: b.minY + r.minY), proposal: ProposedViewSize(r.size)) }
    }
}

/// 一样宽的几格：放得下几格就排几格（最多 `most` 格），一格 `minWidth`…`maxWidth` 宽，每行一样高（矮的撑到这一行最高的）
struct EvenGrid: PlainLayout {
    let minWidth: CGFloat
    var maxWidth = CGFloat.infinity
    let spacing: CGFloat
    var most = Int.max
    /// 每行都要排得满：三张在只放得下两张的地方一行一张，不空出一格
    var full = false
    /// 各格排在哪儿记进这里
    var cells: GridCells?

    private func place(_ width: CGFloat, _ subviews: Subviews) -> [CGRect] {
        let n = subviews.count, fit = min(most, max(1, Int((width + spacing) / (minWidth + spacing))))
        let columns = full ? (1...min(fit, max(n, 1))).last { n % $0 == 0 } ?? 1 : fit
        let cell = min(maxWidth, (width - spacing * CGFloat(columns - 1)) / CGFloat(columns))
        var at: [CGRect] = [], y: CGFloat = 0
        for row in stride(from: 0, to: n, by: columns) {
            let shown = row..<min(row + columns, n)
            let tall = shown.map { subviews[$0].sizeThatFits(ProposedViewSize(width: cell, height: nil)).height }.max() ?? 0
            for i in shown { at.append(CGRect(x: CGFloat(i - row) * (cell + spacing), y: y, width: cell, height: tall)) }
            y += tall + spacing
        }
        return at
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: minWidth, height: 0)).width
        return CGSize(width: width, height: place(width, subviews).last?.maxY ?? 0)
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let at = place(b.width, subviews)
        cells?.at = at
        for (s, r) in zip(subviews, at) { s.place(at: CGPoint(x: b.minX + r.minX, y: b.minY + r.minY), proposal: ProposedViewSize(r.size)) }
    }
}

/// 一个 `EvenGrid` 的各格在哪儿（从它的左上角算）：拖着东西时照它找鼠标在哪一格上
final class GridCells {
    fileprivate(set) var at: [CGRect] = []

    func cell(at p: CGPoint) -> Int? { at.firstIndex { $0.contains(p) } }
}
