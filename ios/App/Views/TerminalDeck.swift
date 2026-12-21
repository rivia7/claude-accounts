import CcaRemoteKit
import SwiftUI
import UniformTypeIdentifiers

// iPad 的分栏（横着够宽时，AppModel.wide）：「远程会话」一页左边是会话列表（和手机上同一页），右边同时显示几个终端（1、2、4 格，
// 右上角选；Mac App 是一次显示一个，手机上的屏幕放得下几个）。从别的页接入的终端也放到这里（和 Mac App 一样，终端都在「远程会话」页里）。
// 接着的就是这几格：点一格就在它里面打字（四周一圈强调色的那一格）；格子不够时新开的换掉正在用的那一格，换下来的、菜单里断开的、
// 格子改少了放不下的断开，换到别的页时都断开（AppModel.terminals）。按住一格的标题栏拖到另一格上，两格对调位置（每一格的菜单里
// 也能往前、往后挪一格：AppModel.swapTerminals；Mac App 是在页顶那一排里拖着换位置）。
// 全屏显示（AppModel.terminalFullScreen：右上角的按钮、每一格的菜单、⌘⏎）：左边的会话列表、上面那一排页、导航栏都收起来（状态栏留着，
// SessionsSplit），几格照样摆、铺满屏幕；右上角那一格的标题栏最右边是「退出全屏」

/// iPad 分栏时的「远程会话」：左边一栏是会话列表，右边是终端的格子（TerminalDeck）。左边那一栏可以收起来，终端更宽；全屏时收起来
/// （退出全屏后照原来的）
struct SessionsSplit: View {
    @Environment(AppModel.self) private var model
    @State private var columns = NavigationSplitViewVisibility.all

    var body: some View {
        let full = model.terminalFullScreenShown
        NavigationSplitView(columnVisibility: Binding(get: { full ? .detailOnly : columns }, set: { if !full { columns = $0 } })) {
            SessionsView()
                .demoSubtitle()
                .navigationSplitViewColumnWidth(min: 320, ideal: 400, max: 460)
        } detail: {
            TerminalDeck()
        }
        .navigationSplitViewStyle(.balanced)
        // 全屏：上面那一排页（标签栏）也收起来，底下那一道横条过一会儿自己淡掉。状态栏不收：收起来以后顶上让出的反而更高
        // （模拟器里 iPadOS 27.2 量的：状态栏在时顶上 31pt，收起来是 62pt，空着一截黑的）
        .toolbar(full ? .hidden : .automatic, for: .tabBar)
        .persistentSystemOverlays(full ? .hidden : .automatic)
    }
}

/// 右边的格子：一个整块；两个左右并排（竖着的窄长条时上下）；三个是左边一个、右边上下两个（竖着时上面两个、下面一个通栏）；四个是
/// 二乘二。没有显示着的终端时说点左边的会话接入
struct TerminalDeck: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion

    var body: some View {
        @Bindable var model = model
        let full = model.terminalFullScreenShown
        Group {
            if model.terminals.isEmpty {
                ContentUnavailableView {
                    Label("没有显示的终端", systemImage: "rectangle.split.2x1")
                } description: {
                    Text("点左边的会话接入，终端显示在这里；最多同时显示 \(model.deckCells) 个（右上角可以改）。")
                }
            } else {
                VStack(spacing: 0) {
                    GeometryReader { geo in
                        let rects = DeckLayout.frames(count: model.terminals.count, in: geo.size, gap: 8)
                        let corner = DeckLayout.topTrailing(rects)
                        ZStack(alignment: .topLeading) {
                            ForEach(Array(model.terminals.enumerated()), id: \.element.id) { i, t in
                                if i < rects.count {
                                    TerminalPane(session: t, focused: model.terminal === t, single: model.terminals.count == 1,
                                                 exitFullScreen: full && i == corner)
                                        .frame(width: rects[i].width, height: rects[i].height)
                                        .offset(x: rects[i].minX, y: rects[i].minY)
                                }
                            }
                        }
                        .animation(motion(.snappy(duration: 0.25)), value: model.terminals.map(\.id))
                    }
                    .padding(8)
                    // 按键条：正在用的那一格的（「一直显示按键条」开着时；和整页的终端一样）
                    if let t = model.terminal { PinnedKeys(session: t, edges: .bottom) }
                }
            }
        }
        // 几格之间、四周是终端的黑底，全屏和平时一样（和 Mac App 一样：终端那一块不留浅色的边，全屏只是把周围的收起来）。
        // 平时不铺到导航栏底下（导航栏照常是这一页的底色），往下铺到屏幕边；全屏时连状态栏那一截也是黑的
        .background {
            if full || !model.terminals.isEmpty {
                Color(uiColor: TerminalSurface.background).ignoresSafeArea(edges: full ? .all : .bottom)
            }
        }
        .navigationTitle(model.terminals.isEmpty ? "" : "终端")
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
            ToolbarItem(placement: .topBarTrailing) {
                if !model.terminals.isEmpty {
                    Button { model.setTerminalFullScreen(true) } label: { Image(systemName: "arrow.up.left.and.arrow.down.right") }
                        .accessibilityLabel("全屏显示")
                        .accessibilityHint("会话列表、上面那一排都收起来，终端铺满屏幕")
                }
            }
        }
        // 全屏：导航栏也收起来（标签栏在 SessionsSplit）
        .toolbar(full ? .hidden : .automatic, for: .navigationBar)
        .animation(motion(.snappy(duration: 0.25)), value: full)
    }
}

/// 分栏里一格上面那一行：不止一格时按住能拖（跟着手指的是这个会话的名字），带着 `DeckDrag.tag`；开始拖时记下是哪一格（AppModel.deckDragging）
private struct DeckDraggable: ViewModifier {
    @Environment(AppModel.self) private var model
    let session: TerminalSession
    let on: Bool

    func body(content: Content) -> some View {
        if on {
            content.onDrag {
                model.deckDragging = session.id
                return NSItemProvider(object: DeckDrag.tag(session) as NSString)
            } preview: {
                Label(Texts.sessionName(session.session), systemImage: "terminal")
                    .font(.subheadline.weight(.semibold))
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Radius.inner, style: .continuous))
            }
        } else {
            content
        }
    }
}

/// 一格收别的一格拖来的：只认分栏里正拖着的别的一格（AppModel.deckDragging），这时这一格亮（targeted），松手两格对调
private struct DeckDrop: DropDelegate {
    let model: AppModel
    let target: UUID
    @Binding var targeted: Bool

    func validateDrop(info: DropInfo) -> Bool {
        guard let from = model.deckDragging, from != target else { return false }
        return info.hasItemsConforming(to: [.plainText])
    }

    func dropEntered(info: DropInfo) { targeted = true }
    func dropExited(info: DropInfo) { targeted = false }
    func dropUpdated(info: DropInfo) -> DropProposal? { DropProposal(operation: .move) }

    func performDrop(info: DropInfo) -> Bool {
        targeted = false
        guard let item = info.itemProviders(for: [.plainText]).first else { return false }
        let model = model, target = target
        _ = item.loadObject(ofClass: NSString.self) { obj, _ in
            let text = (obj as? NSString).map { String($0) }
            Task { @MainActor in model.dropDeck(text, on: target) }
        }
        return true
    }
}

/// 拖着一格换位置时带的字：`cca-deck:` 加这一格的编号。落到另一格上时照它找是哪一格（AppModel.deckTerminal），别的字不认
/// （从别的 App 拖进来的字不会对调格子）
enum DeckDrag {
    private static let prefix = "cca-deck:"

    static func tag(_ t: TerminalSession) -> String { prefix + t.id.uuidString }

    static func id(_ text: String) -> UUID? {
        guard text.hasPrefix(prefix) else { return nil }
        return UUID(uuidString: String(text.dropFirst(prefix.count)))
    }
}

/// 几格怎么摆在这块地方里（gap：格子之间留的缝）
enum DeckLayout {
    /// 右上角的那一格（顶上一排最右边的）：全屏时「退出全屏」放在它的标题栏里
    static func topTrailing(_ rects: [CGRect]) -> Int? {
        rects.indices.filter { rects[$0].minY == 0 }.max { rects[$0].maxX < rects[$1].maxX }
    }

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
/// 断了、结束了说一句，下面是终端。正在用的那一格四周一圈强调色（键盘打的字进它）；点这一格就用它（只看的点上面那一行）。
/// 不止一格时按住上面那一行能拖，拖到另一格上两格对调（那一格这时整格罩一层强调色）
struct TerminalPane: View {
    @Environment(AppModel.self) private var model
    let session: TerminalSession
    let focused: Bool
    /// 只有这一格：不用标出正在用的，也没得换位置
    var single = false
    /// 全屏时右上角的那一格：标题栏最右边是「退出全屏」（全屏前那个按钮在导航栏的同一处）
    var exitFullScreen = false
    @State private var confirmingEnd = false
    /// 别的一格正拖到这一格上面（松手就对调）
    @State private var dropTarget = false

    var body: some View {
        VStack(spacing: 0) {
            header
            TerminalStatusBar(session: session)
            ReviewStrip(session: session)
            TerminalHost(session: session, autofocus: focused, keysPinned: model.keysPinned, onFocus: { model.focus(session) })
                .background(Color(uiColor: TerminalSurface.background))
                .accessibilityLabel("终端：" + Texts.sessionName(session.session))
        }
        .background(Color(uiColor: TerminalSurface.background))
        .clipShape(RoundedRectangle(cornerRadius: Radius.medium, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: Radius.medium, style: .continuous)
                .strokeBorder(focused && !single ? Color.accentColor : Color.white.opacity(0.12), lineWidth: focused && !single ? 2 : 1)
        }
        .overlay {
            if dropTarget {
                RoundedRectangle(cornerRadius: Radius.medium, style: .continuous).fill(Color.accentColor.opacity(0.18))
                    .overlay { RoundedRectangle(cornerRadius: Radius.medium, style: .continuous).strokeBorder(Color.accentColor, lineWidth: 3) }
                    .allowsHitTesting(false)
            }
        }
        .environment(\.colorScheme, .dark)
        .onChange(of: focused) { _, now in
            if now { session.showKeyboard() }
        }
        .ctrlCCloses(session, active: focused)
        // 别的一格拖到这里松手：两格对调（拖的是自己、别的 App 拖来的字、已经关掉了的不算）
        .onDrop(of: [.plainText], delegate: DeckDrop(model: model, target: session.id, targeted: $dropTarget))
    }

    private var header: some View {
        HStack(spacing: 10) {
            Button { model.focus(session) } label: {
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        StatusDot(kind: session.dot)
                        Text(Texts.sessionName(session.session)).font(.subheadline.weight(.semibold)).lineLimit(1)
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
            .modifier(DeckDraggable(session: session, on: !single))
            if session.canEnd, session.isOpen, !session.ending {
                Button { confirmingEnd = true } label: { Image(systemName: "stop.circle") }
                    .accessibilityLabel("结束会话")
                    .accessibilityHint("关掉电脑上的这个会话")
                    // 问的那一句从这个按钮弹出来；按钮没了（断了、结束了）就不问了，下次出来时也不接着弹
                    .endSessionDialog(session, isPresented: $confirmingEnd)
                    .onDisappear { confirmingEnd = false }
            }
            TerminalMenu(session: session, inDeck: true)
            if exitFullScreen {
                Button { model.setTerminalFullScreen(false) } label: { Image(systemName: "arrow.down.right.and.arrow.up.left") }
                    .accessibilityLabel("退出全屏")
            }
        }
        .font(.body)
        .foregroundStyle(.white)
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background(.white.opacity(focused && !single ? 0.1 : 0.05))
    }
}
