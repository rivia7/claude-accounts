import SwiftUI

/// 不动的一小块画：画一次存成图摆在那儿。每处放一个 Canvas 的话，iPhone 上每个各占一块显存，回到这一页时还要全部重画一遍。
/// 画的不能跟着浅色、深色变（要变的把颜色带进来）。Mac App 和 iPhone App 共用这一份
struct Stamp: View {
    /// 画的是什么：一样的就是同一张。nil 是只有这一处用，放在比得出变没变的视图里（`equatable()`），不然更新一次就重画一次
    private let name: String?
    private let size: CGSize
    private let draw: (inout GraphicsContext, CGSize) -> Void
    @Environment(\.displayScale) private var scale

    private static var made: [String: CGImage] = [:]

    init(_ name: String? = nil, width: CGFloat, height: CGFloat, draw: @escaping (inout GraphicsContext, CGSize) -> Void) {
        self.name = name
        size = CGSize(width: width, height: height)
        self.draw = draw
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            if let image { Image(decorative: image, scale: scale) }
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .accessibilityHidden(true)
    }

    private var image: CGImage? {
        guard let name else { return fresh() }
        let id = "\(name) \(size) \(scale)"
        if let done = Self.made[id] { return done }
        let image = fresh()
        Self.made[id] = image
        return image
    }

    private func fresh() -> CGImage? {
        let r = ImageRenderer(content: Canvas { [draw] c, s in draw(&c, s) }.frame(width: size.width, height: size.height))
        r.scale = scale
        return r.cgImage
    }
}
