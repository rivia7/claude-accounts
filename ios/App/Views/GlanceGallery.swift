#if DEBUG
import SwiftUI
import WidgetKit

/// 截图用（`-screen widgets`、`-screen widgets-more`，ios/test.sh）：照小组件的尺寸画几个小组件。画的是小组件里的同一个 GlanceView，
/// 数据是演示模式的账号照写给小组件的那一套算的（GlanceSnapshot，「3 分钟前更新」）。真的主屏幕上的小组件在模拟器里截不了（加小组件
/// 要手动），尺寸取 6.1 英寸 iPhone 的（小 158、中 338×158、大 338×354、锁屏 160×72），比 6.3 英寸的小一点：放得下就都放得下
struct GlanceGallery: View {
    let page: Int
    @Environment(AppModel.self) private var model

    var body: some View {
        let now = Date()
        let s = GlanceSnapshot(model.hostedAccounts(), taken: now.addingTimeInterval(-180))
        ZStack {
            Color(.systemBackground).ignoresSafeArea()
            LinearGradient(colors: [Brand.blue.opacity(0.55), Brand.violet.opacity(0.45), Brand.teal.opacity(0.4)],
                           startPoint: .topLeading, endPoint: .bottomTrailing)
                .ignoresSafeArea()
            VStack(spacing: 18) {
                if page == 0 {
                    HStack(alignment: .top, spacing: 22) {
                        tile(s, "claude", .systemSmall, now)
                        lock(s, "claude", now)
                    }
                    tile(s, "claude", .systemMedium, now)
                    tile(s, "claude", .systemLarge, now)
                } else {
                    tile(s, "codex", .systemMedium, now)
                    tile(s, "agy", .systemMedium, now)
                    HStack(alignment: .top, spacing: 22) {
                        // 还没有 App 写的那一份（没配对过）
                        tile(nil, "claude", .systemSmall, now)
                        tile(s, "codex", .systemSmall, now)
                    }
                    HStack(spacing: 22) {
                        lock(s, "codex", now)
                        lock(nil, "claude", now)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.top, 24)
        }
    }

    // 照系统给小组件画的样子（圆角照系统的，不是 Radius 那几档）
    private func tile(_ s: GlanceSnapshot?, _ tool: String, _ f: WidgetFamily, _ now: Date) -> some View {
        let size: CGSize = f == .systemSmall ? CGSize(width: 158, height: 158) : f == .systemMedium ? CGSize(width: 338, height: 158)
            : CGSize(width: 338, height: 354)
        return GlanceView(snapshot: s, tool: tool, family: f, now: now)
            .padding(16)
            .frame(width: size.width, height: size.height)
            .background(Color(.systemBackground), in: RoundedRectangle(cornerRadius: 22, style: .continuous))
    }

    /// 锁屏上的（系统把它画成白的一层，没有底色）
    private func lock(_ s: GlanceSnapshot?, _ tool: String, _ now: Date) -> some View {
        GlanceView(snapshot: s, tool: tool, family: .accessoryRectangular, now: now)
            .frame(width: 160, height: 72)
            .foregroundStyle(.white)
            .environment(\.colorScheme, .dark)
            .padding(6)
            .background(.black.opacity(0.25), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}
#endif
