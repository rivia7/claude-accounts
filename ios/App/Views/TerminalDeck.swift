import CcaRemoteKit
import SwiftUI

// iPad 的分栏（横着够宽时，AppModel.wide）：「远程会话」一页左边是会话列表（和手机上同一页），右边同时显示几个终端（1、2、4 格，
// 右上角选；Mac App 是一次显示一个，手机上的屏幕放得下几个）。从别的页接入的终端也放到这里（和 Mac App 一样，终端都在「远程会话」页里）。
// 点一格就在它里面打字（四周一圈强调色的那一格）；格子不够时新开的换掉正在用的那一格，每一格右上角的菜单里能换成别的、不在这里显示

/// iPad 分栏时的「远程会话」：左边一栏是会话列表，右边是终端的格子（TerminalDeck）。左边那一栏可以收起来，终端更宽
struct SessionsSplit: View {
    @State private var columns = NavigationSplitViewVisibility.all

    var body: some View {
        NavigationSplitView(columnVisibility: $columns) {
            SessionsView()
                .demoSubtitle()
                .navigationSplitViewColumnWidth(min: 320, ideal: 400, max: 460)
        } detail: {
            TerminalDeck()
        }
        .navigationSplitViewStyle(.balanced)
    }
}

/// 右边的格子：一个整块；两个左右并排（竖着的窄长条时上下）；三个是左边一个、右边上下两个（竖着时上面两个、下面一个通栏）；四个是
/// 二乘二。没有显示着的终端时说点左边的会话接入
struct TerminalDeck: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        Group {
            if model.deck.isEmpty {
                ContentUnavailableView {
                    Label("没有显示的终端", systemImage: "rectangle.split.2x1")
                } description: {
                    Text(model.terminals.isEmpty
                         ? "点左边的会话接入，终端显示在这里；最多同时显示 \(model.deckCells) 个（右上角可以改）。"
                         : "点左边「已打开的终端」里的一个，显示在这里。")
                }
            } else {
                GeometryReader { geo in
                    let rects = DeckLayout.frames(count: model.deck.count, in: geo.size, gap: 8)
                    ZStack(alignment: .topLeading) {
                        ForEach(Array(model.deck.enumerated()), id: \.element.id) { i, t in
                            if i < rects.count {
                                TerminalPane(session: t, focused: model.terminal === t, single: model.deck.count == 1)
                                    .frame(width: rects[i].width, height: rects[i].height)
                                    .offset(x: rects[i].minX, y: rects[i].minY)
                            }
                        }
                    }
                    .animation(.snappy(duration: 0.25), value: model.deck.map(\.id))
                }
                .padding(8)
            }
        }
        .navigationTitle(model.deck.isEmpty ? "" : "终端")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Picker("最多同时显示", selection: $model.deckCells) {
                    Image(systemName: "rectangle").accessibilityLabel("一个").tag(1)
                    Image(systemName: "rectangle.split.2x1").accessibilityLabel("两个").tag(2)
                    Image(systemName: "square.grid.2x2").accessibilityLabel("四个").tag(4)
                }
                .pickerStyle(.segmented)
                .frame(width: 150)
                .accessibilityLabel("最多同时显示几个终端")
            }
        }
    }
}

/// 几格怎么摆在这块地方里（gap：格子之间留的缝）
enum DeckLayout {
    static func frames(count n: Int, in size: CGSize, gap g: CGFloat) -> [CGRect] {
        let w = max(size.width, 0), h = max(size.height, 0)
        let tall = h > w
        let hw = max((w - g) / 2, 0), hh = max((h - g) / 2, 0)
        switch n {
        case ...0:
            return []
        case 1:
            return [CGRect(x: 0, y: 0, width: w, height: h)]
        case 2:
            return tall
                ? [CGRect(x: 0, y: 0, width: w, height: hh), CGRect(x: 0, y: hh + g, width: w, height: hh)]
                : [CGRect(x: 0, y: 0, width: hw, height: h), CGRect(x: hw + g, y: 0, width: hw, height: h)]
        case 3:
            return tall
                ? [CGRect(x: 0, y: 0, width: hw, height: hh), CGRect(x: hw + g, y: 0, width: hw, height: hh),
                   CGRect(x: 0, y: hh + g, width: w, height: hh)]
                : [CGRect(x: 0, y: 0, width: hw, height: h), CGRect(x: hw + g, y: 0, width: hw, height: hh),
                   CGRect(x: hw + g, y: hh + g, width: hw, height: hh)]
        default:
            return [CGRect(x: 0, y: 0, width: hw, height: hh), CGRect(x: hw + g, y: 0, width: hw, height: hh),
                    CGRect(x: 0, y: hh + g, width: hw, height: hh), CGRect(x: hw + g, y: hh + g, width: hw, height: hh)]
        }
    }
}

/// 分栏里的一格：上面一行是哪个会话（状态点、名字，只看的有眼睛；下面一行哪台电脑、文件夹）和它的按钮（结束会话、菜单），
/// 断了、结束了说一句，下面是终端。正在用的那一格四周一圈强调色（键盘打的字进它）；点这一格就用它（只看的点上面那一行）
struct TerminalPane: View {
    @Environment(AppModel.self) private var model
    let session: TerminalSession
    let focused: Bool
    /// 只有这一格：不用标出正在用的
    var single = false
    @State private var confirmingEnd = false

    var body: some View {
        VStack(spacing: 0) {
            header
            TerminalStatusBar(session: session)
            TerminalHost(session: session, autofocus: focused, onFocus: { model.focus(session) })
                .background(Color(uiColor: TerminalSurface.background))
                .accessibilityLabel("终端：" + Texts.sessionTitle(session.session))
        }
        .background(Color(uiColor: TerminalSurface.background))
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(focused && !single ? Color.accentColor : Color.white.opacity(0.12), lineWidth: focused && !single ? 2 : 1)
        }
        .environment(\.colorScheme, .dark)
        .onChange(of: focused) { _, now in
            if now { session.showKeyboard() }
        }
        .endSessionDialog(session, isPresented: $confirmingEnd)
    }

    private var header: some View {
        HStack(spacing: 10) {
            Button { model.focus(session) } label: {
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        StatusDot(kind: session.dot)
                        Text(Texts.sessionTitle(session.session)).font(.subheadline.weight(.semibold)).lineLimit(1)
                        if session.readOnly { Image(systemName: "eye").font(.caption).accessibilityLabel("只看") }
                    }
                    Text(Texts.terminalPlace(session, demo: model.isDemo)).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        .truncationMode(.middle)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
            .accessibilityHint(focused ? "" : "在这一格里打字")
            .accessibilityAddTraits(focused ? .isSelected : [])
            if session.canEnd, session.isOpen, !session.ending {
                Button { confirmingEnd = true } label: { Image(systemName: "stop.circle") }
                    .accessibilityLabel("结束会话")
                    .accessibilityHint("关掉电脑上的这个会话")
            }
            TerminalMenu(session: session, inDeck: true)
        }
        .font(.body)
        .foregroundStyle(.white)
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background(.white.opacity(focused && !single ? 0.1 : 0.05))
    }
}
