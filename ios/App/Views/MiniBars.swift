#if canImport(CcaRemoteKit)
import CcaRemoteKit
#endif
import SwiftUI

/// 一行里的小图（用量统计页每周用量的、折合金额页每周 / 每天的）：一排竖条，一种颜色画一次。像大图那样一根根分开（SlotChart），每根是好几层
/// 元素，几十个账号就是几百根，滚动一步、改一下窗口大小都要全过一遍。小图不能点、不跟着鼠标，读屏念的是整行，用不着分开。
/// 条的位置、样子和大图的一样（WeekBar、CostColumn）
struct MiniBars: View, Equatable {
    struct Bar: Equatable {
        /// 这一项的起止时间：它在横轴上占的那一段
        let start: Double
        let end: Double
        /// 从下往上填到哪里、底槽到哪里：占整个高的几成（没有底槽的是 0）
        let fill: Double
        var track: Double = 0
        let color: Color
    }

    let bars: [Bar]
    let domain: ClosedRange<Double>
    /// 条最粗多少（一项太窄时跟着变细）
    let barWidth: CGFloat
    /// 底下那一条横线的颜色（各行的条落在同一条线上）；不画的是 nil
    var base: Color?

    var body: some View { Drawn(chart: self) }

    private struct Drawn: View {
        let chart: MiniBars
        @Environment(\.displayScale) private var scale

        var body: some View {
            let bars = chart.bars
            let colors = bars.reduce(into: [Color]()) { list, b in
                if b.fill > 0, !list.contains(b.color) { list.append(b.color) }
            }
            ZStack {
                if let base = chart.base { Base().stroke(base, lineWidth: 1) }
                if bars.contains(where: { $0.track > 0 }) { columns(bars, track: true).fill(Surface.track) }
                ForEach(colors, id: \.self) { c in columns(bars.filter { $0.color == c }).fill(c) }
            }
        }

        private func columns(_ bars: [Bar], track: Bool = false) -> Columns {
            Columns(bars: bars, domain: chart.domain, barWidth: chart.barWidth, track: track, scale: scale)
        }
    }

    private struct Columns: Shape {
        let bars: [Bar]
        let domain: ClosedRange<Double>
        let barWidth: CGFloat
        /// 画的是底槽，不是填的那一段
        let track: Bool
        /// 一点有几个像素：条的边对齐像素，不然有一圈虚边
        let scale: CGFloat

        func path(in rect: CGRect) -> Path {
            Path { p in
                for b in bars where (track ? b.track : b.fill) > 0 {
                    guard let s = CostChart.slot(start: b.start, end: b.end, domain: domain, width: Double(rect.width)) else { continue }
                    let width = min(barWidth, max(CGFloat(s.x1 - s.x0) * 0.6, 2)), mid = rect.minX + CGFloat(s.x0 + s.x1) / 2
                    let x = snap(mid - width / 2), w = snap(mid + width / 2) - x
                    let full = snap(rect.height * CGFloat(b.track > 0 ? b.track : 1))
                    let whole = Capsule().path(in: CGRect(x: x, y: rect.maxY - full, width: w, height: full))
                    guard !track else {
                        p.addPath(whole)
                        continue
                    }
                    // 很少时圆头落在实际的高度，多出来的按整根的形状裁掉
                    let fill = snap(max(rect.height * CGFloat(b.fill), 1.5))
                    let part = Capsule().path(in: CGRect(x: x, y: rect.maxY - fill, width: w, height: max(fill, w)))
                    p.addPath(fill < w ? part.intersection(whole) : part)
                }
            }
        }

        private func snap(_ v: CGFloat) -> CGFloat { (v * scale).rounded() / scale }
    }

    private struct Base: Shape {
        func path(in rect: CGRect) -> Path {
            Path { p in
                p.move(to: CGPoint(x: rect.minX, y: rect.maxY))
                p.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
            }
        }
    }
}

extension MiniBars {
    /// 每周用量的：底槽是那一周的额度（100%），按用了多少上色，没记全的填灰色；超过 100% 的（中间重置过）整根高出底槽
    init(weeks: [UsageWeek], domain: ClosedRange<Double>, top: Double, barWidth: CGFloat) {
        let scale = max(top, 100), track = 100 / scale
        self.init(bars: weeks.map { w in
            let fill = min(w.usedPercent, scale) / scale
            return Bar(start: w.startEpoch, end: w.endEpoch, fill: fill, track: fill > track ? 0 : track,
                       color: w.partial ? Meter.dimColor : Palette.usage(percent: w.usedPercent))
        }, domain: domain, barWidth: barWidth)
    }
}
