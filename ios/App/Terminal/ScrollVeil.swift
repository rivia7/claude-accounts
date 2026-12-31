#if canImport(CcaRemoteKit)
import CcaRemoteKit
#endif
import QuartzCore

/// 手指拖着、会话里的程序自己翻页时（Claude Code 的全屏界面收滚轮，less、man 收方向键，屏幕上自己滚的一块像 /btw、评审的窗口：
/// ScreenPanel）盖在终端会挪的那几行上的一层（docs/dev/ios.md「滚动」）：拿 SwiftTerm 画好的几帧拼成一条（ScrollTape 记着每一截是哪几行），照 ScrollFollow 算的位置挪
/// （只改一个图层的位置，每秒 120 帧也不费事）。不挪的那几行（输入框、顶上那一问）露着底下的终端。那头翻到了、停稳了就撤掉：
/// 底下 SwiftTerm 画的是同一帧，看不出换过。两个 App 共用这一份（Mac App 由 macos/build.sh 编进去，触控板上下滑时用，本地的回滚也用它：
/// docs/dev/remote.md「Mac 上用触控板滚动」），都只在 SizedTerminalView 里用：iOS 的摆在终端的图层上（跟着缩放），Mac 的摆在终端图层上
/// 一层翻转了坐标的图层里（和这里一样从上往下摆）
@MainActor
final class ScrollVeil {
    /// 盖住会挪的那几行；底色是终端的底色：还没拼上的几行（在路上没到的、拉过头的）露出来的就是它
    let layer = CALayer()
    /// 拼出来的那一条：每一截一个图层，摆在「行号 × 行高」上
    private let strip = CALayer()
    private var tape: ScrollTape
    private var pieces: [Int: CALayer] = [:]
    /// 最近一帧的整张图（下一帧到了以后从它上面裁留下的那几截）、那一帧里屏幕的第 0 行在图上多低的地方（点）
    private var last: (image: CGImage, top: CGFloat)?
    /// 一行多高（点，SwiftTerm 画的）、图上一点几个像素
    private let cell: CGFloat
    private var scale: CGFloat = 1
    /// 只盖终端的这一段（点，从左边算：停靠在一边的窗口、它旁边的那一半）；nil 是整个宽
    private let span: Range<CGFloat>?
    private(set) var region: Range<Int> = 0..<0
    /// 上一次摆在哪（show 每一帧都调：没变就不再摆）
    private var placed: (position: Double, origin: CGPoint, width: CGFloat, region: Range<Int>, scale: CGFloat)?

    init(cell: CGFloat, keep: Int, background: CGColor, span: Range<CGFloat>? = nil) {
        self.cell = cell
        self.span = span
        tape = ScrollTape(keep: keep)
        layer.backgroundColor = background
        layer.masksToBounds = true
        layer.anchorPoint = .zero
        strip.anchorPoint = .zero
        strip.bounds = .zero
        layer.addSublayer(strip)
    }

    /// 最近的一帧（SwiftTerm 画好的整个终端，一点 scale 个像素）：屏幕上的 region 这几行在挪，那头翻到了 at。top：屏幕的第 0 行在图上
    /// 多低的地方（点，对齐到像素的；多数是 0，iPhone 的普通屏幕上有回滚时差一点点）
    func land(_ image: CGImage, scale: CGFloat, region: Range<Int>, at: Int, top: CGFloat = 0) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let r = tape.land(region: region, at: at)
        for id in r.dropped {
            pieces.removeValue(forKey: id)?.removeFromSuperlayer()
        }
        if let last {
            for p in r.kept {
                // 留下的那几截拷一份：不拷的话裁出来的一小截留着上一帧的整张图
                put(p, from: last.image, scale: self.scale, top: last.top, copy: true)
            }
        }
        put(r.current, from: image, scale: scale, top: top, copy: false)
        last = (image, top)
        self.scale = scale
        self.region = region
        CATransaction.commit()
    }

    /// 拼出来的那一条能摆到哪（行，给 ScrollFollow）：在这里面时盖住的那几行没有空着的
    var bounds: (lo: Double, hi: Double)? {
        guard let c = tape.covered, !region.isEmpty else { return nil }
        return (Double(region.upperBound - c.upperBound), Double(region.lowerBound - c.lowerBound))
    }

    /// 摆在 position（行）：屏幕上的第 r 行（region 里的）露出的是第 r - position 行。origin：屏幕的第 0 行在终端视图里的哪儿
    /// （UIScrollView 滚过的距离加上 land 的 top；Mac 上是 0），width：终端多宽
    func show(_ position: Double, origin: CGPoint, width: CGFloat) {
        if let p = placed, p.position == position, p.origin == origin, p.width == width, p.region == region, p.scale == scale { return }
        placed = (position, origin, width, region, scale)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        let top = CGFloat(region.lowerBound) * cell
        let left = span.map { ($0.lowerBound * scale).rounded(.down) / scale } ?? 0
        let right = span.map { min(width, ($0.upperBound * scale).rounded(.up) / scale) } ?? width
        layer.frame = CGRect(x: origin.x + left, y: origin.y + top, width: max(0, right - left), height: CGFloat(region.count) * cell)
        // 挪的距离对齐到像素（不然字是虚的）；停在整行上时和底下 SwiftTerm 画的一个像素都不差（每一截也对齐了，见 put）
        strip.position = CGPoint(x: 0, y: (CGFloat(position) * cell * scale).rounded() / scale - top)
        CATransaction.commit()
    }

    /// 摆一截：从 image 上裁屏幕上的那几行（那一帧翻到 p.at，第 0 行在 top），放在第 p.lines.lowerBound 行
    private func put(_ p: ScrollTape.Piece, from image: CGImage, scale: CGFloat, top: CGFloat, copy: Bool) {
        let rows = (p.lines.lowerBound + p.at)..<(p.lines.upperBound + p.at)
        let y0 = max(0, ((CGFloat(rows.lowerBound) * cell + top) * scale).rounded(.down))
        let y1 = min(CGFloat(image.height), ((CGFloat(rows.upperBound) * cell + top) * scale).rounded(.up))
        let x0 = span.map { ($0.lowerBound * scale).rounded(.down) } ?? 0
        let x1 = min(CGFloat(image.width), span.map { ($0.upperBound * scale).rounded(.up) } ?? .infinity)
        guard y1 > y0, x1 > x0, var piece = image.cropping(to: CGRect(x: x0, y: y0, width: x1 - x0, height: y1 - y0)) else { return }
        if copy, let c = Self.copied(piece) { piece = c }
        let l = CALayer()
        l.contents = piece
        l.contentsScale = scale
        l.contentsGravity = .resize
        l.anchorPoint = .zero
        l.isOpaque = true
        // 那一帧上的第 y0 个像素在第 at 行翻到顶以后的位置（对齐到像素：停在 at 上时 strip 挪的 round(at·行高·scale) 和这里的
        // round(y0 - top·scale - at·行高·scale) 加起来正好是 y0 - top·scale，top 在 show 的 origin 里）
        let y = (y0 - (CGFloat(p.at) * cell + top) * scale).rounded() / scale
        l.frame = CGRect(x: 0, y: y, width: (x1 - x0) / scale, height: (y1 - y0) / scale)
        strip.addSublayer(l)
        pieces[p.id] = l
    }

    private static func copied(_ image: CGImage) -> CGImage? {
        let space = image.colorSpace ?? CGColorSpace(name: CGColorSpace.sRGB)!
        let info = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        guard let ctx = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: info)
                ?? CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                             space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info) else { return nil }
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return ctx.makeImage()
    }
}
