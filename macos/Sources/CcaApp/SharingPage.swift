import SwiftUI

/// 共享与同步：Team（PROTOCOL 4.14，`TeamsCard`）给这台设备的账号。只在 cca 有 Team（`hello.team`）时才有这一页；状态、账号数都照
/// cca 给的（`config.teams`），不在界面里重算；加入、新建、部署是提问会话，退出由 cca 先问同意。
struct SharingPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                if model.teams.isEmpty {
                    heading
                } else {
                    // 说明可以折行：标题那一栏至少留 420，窗口再窄操作就排到下面一行
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .center, spacing: 20) {
                            heading.frame(minWidth: 420, idealWidth: 420, maxWidth: .infinity, alignment: .leading)
                            actions
                        }
                        VStack(alignment: .leading, spacing: 14) { heading; actions }
                    }
                }
                if model.teamAvailable { TeamsCard() }
            }
            .padding(.top, 24).padding(.bottom, 36).pageColumn()
        }
        .navigationTitle("共享与同步")
    }

    /// 管所有 Team 的操作：和别的页一样在页标题右边（管一个 Team 的在它那张卡片上）
    private var actions: some View {
        GlassRow {
            SectionAction("同步配置", systemImage: "arrow.clockwise") { model.syncTeams() }
                .help("各个 Team 马上同步一次配置（平时每小时自动同步）：有新的就马上照它改账号表")
            if model.aliasResetAvailable {
                SectionAction("恢复默认别名…", systemImage: "arrow.uturn.backward") { model.resetAllAliases() }
                    .help("把 Team 给了别名的账号（Claude、ChatGPT、Gemini 的）都改回 Team 给的别名，以后跟着 Team 改：先列出要改的，问过再改；有账号在几个 Team 里都有别名时先问优先用哪个")
            }
        }
        .disabled(model.flow != nil || model.teamBusy)
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("共享与同步").font(.system(size: 24, weight: .semibold))
                if model.teamBusy { ProgressView().controlSize(.small) }
            }
            Text("Team 给这台 Mac 的账号：管理员定好每个账号走哪个节点、给哪些设备；设备统计、折合金额经这个 Team 的服务器在几台设备之间同步。")
                .font(.callout).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

struct SharingRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 10) {
            SharingMark(size: 23).frame(width: 30, height: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text("共享与同步").font(.body.weight(.medium))
                Text(Texts.sharingSubtitle(teams: model.teams.map(\.name))).font(.caption).foregroundStyle(.plainSecondary).lineLimit(1)
            }
            Spacer(minLength: 4)
            if model.teams.contains(where: { $0.state.failing }) {
                Tag(text: "Team 要处理", color: .orange)
            } else {
                HStack(spacing: 4) { ForEach(model.teams.prefix(3)) { TierSeal(tier: $0.liveTier, size: 17) } }
            }
        }
        .sidebarRowPadding()
        .accessibilityElement(children: .combine)
    }
}

/// “共享与同步”的图标：扣在一起的两个环。和用量统计、客户端更新的图标一套画法（粗圆的线，线宽是边长的 0.15，不带底）；
/// 颜色是 Logo 的青绿渐变到紫（左上角先掺一点白），和别的几个图标分得开。
struct SharingMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            var g = Path()
            g.addEllipse(in: CGRect(x: 0.10 * w, y: 0.27 * w, width: 0.46 * w, height: 0.46 * w))
            g.addEllipse(in: CGRect(x: 0.44 * w, y: 0.27 * w, width: 0.46 * w, height: 0.46 * w))
            let shade = Gradient(stops: [.init(color: Brand.teal.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.teal, location: 0.35), .init(color: Brand.violet, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: CGPoint(x: 0.15 * w, y: 0), endPoint: CGPoint(x: 0.85 * w, y: w)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}
