import CcaRemoteKit
import SwiftUI

/// 一个会话的终端：整页黑底的终端，顶上是哪个会话、在哪台电脑（哪个 Team）；断了、结束了在终端上面说一句，可以重新接入。
/// 返回时断开（会话在电脑上照常运行，AppModel.leaveTerminal）；右上角的菜单里全屏显示、换一种接法（只看 / 操作：重新接入）、断开。
/// 结束得了的会话（能操作的）另有「结束会话」（先问一句）。全屏显示（AppModel.terminalFullScreen）时导航栏、状态栏都收起来，只留终端和右上角的
/// 两个小按钮（FullScreenControls）
/// iPad 分栏时不用这一页：终端在「远程会话」右边的格子里（TerminalDeck 的 TerminalPane，用这里的 TerminalStatusBar、TerminalMenu）
struct TerminalScreen: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    let session: TerminalSession
    @State private var confirmingEnd = false

    var body: some View {
        let full = model.terminalFullScreenShown
        GeometryReader { geo in
            let ear = FullScreenControls.ear(geo.safeAreaInsets)
            VStack(spacing: 0) {
                // 全屏、旁边没有空着的那一截（没有灵动岛、刘海的 iPhone，iPad 上窄的那种）：顶上一条细的放那两个小按钮
                if full, ear == nil {
                    FullScreenControls(session: session)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 4)
                }
                TerminalStatusBar(session: session, closable: full)
                ReviewStrip(session: session)
                TerminalHost(session: session, keysPinned: model.keysPinned)
                    .background(Color(uiColor: TerminalSurface.background))
                    .accessibilityLabel("终端：" + Texts.sessionName(session.session))
                PinnedKeys(session: session)
            }
            .overlay {
                if full, let ear { FullScreenControls(session: session, ear: ear, insets: geo.safeAreaInsets) }
            }
        }
        .background(Color(uiColor: TerminalSurface.background).ignoresSafeArea(edges: full ? .all : .bottom))
        .navigationBarTitleDisplayMode(.inline)
        // 看着终端时底下那一排（几页）收起来：返回到列表再换页
        .toolbar(.hidden, for: .tabBar)
        // 全屏：导航栏、状态栏收起来，底下那一道横条过一会儿自己淡掉
        .toolbar(full ? .hidden : .automatic, for: .navigationBar)
        // 状态栏只在 iPhone 上收：iPad 上（分屏分窄了才用这一页）收起状态栏以后顶上让出的反而更高（SessionsSplit）
        .statusBarHidden(full && UIDevice.current.userInterfaceIdiom == .phone)
        .persistentSystemOverlays(full ? .hidden : .automatic)
        .animation(motion(.snappy(duration: 0.25)), value: full)
        // 整页是黑底的终端：这一页的导航栏也是深色（App 是浅色时也一样，和 Mac App 里终端固定深色外观是一个道理）
        .toolbarColorScheme(.dark, for: .navigationBar)
        .toolbarBackground(Color(uiColor: TerminalSurface.background), for: .navigationBar)
        .toolbarBackground(.visible, for: .navigationBar)
        .toolbar {
            ToolbarItem(placement: .principal) {
                VStack(spacing: 1) {
                    HStack(spacing: 6) {
                        StatusDot(kind: session.dot)
                        Text(Texts.sessionName(session.session)).font(.subheadline.weight(.semibold)).lineLimit(1)
                        if session.readOnly { Image(systemName: "eye").font(.caption).accessibilityLabel("只看") }
                    }
                    Text(Texts.terminalPlace(session, demo: model.isDemo)).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        .truncationMode(.middle)
                }
                .accessibilityElement(children: .combine)
            }
            // 收起键盘、结束会话是一组（一块玻璃），菜单自己一块；两样都没有时菜单前面也不空出一截
            let keys = !session.readOnly && session.isOpen
            let end = session.canEnd && session.isOpen && !session.ending
            if keys || end {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    if keys {
                        Button { session.hideKeyboard() } label: { Image(systemName: "keyboard.chevron.compact.down") }
                            .accessibilityLabel("收起键盘")
                    }
                    if end {
                        Button { confirmingEnd = true } label: { Image(systemName: "stop.circle") }
                            .accessibilityLabel("结束会话")
                            .accessibilityHint("关掉电脑上的这个会话")
                            // 问的那一句从这个按钮弹出来；按钮没了（断了、结束了）就不问了，下次出来时也不接着弹
                            .endSessionDialog(session, isPresented: $confirmingEnd)
                            .onDisappear { confirmingEnd = false }
                    }
                }
                ToolbarSpacer(.fixed, placement: .topBarTrailing)
            }
            ToolbarItem(placement: .topBarTrailing) {
                TerminalMenu(session: session)
            }
        }
        .ctrlCCloses(session)
    }
}

/// 终端的菜单（整页终端的右上角；iPad 分栏里每一格的右上角，inDeck）：快捷键（这个会话的工具常用的，和软键盘上面那一排的
/// 「快捷键」一样，不弹键盘也能按；只看的、没接着的没有）、一直显示按键条（AppModel.keysPinned：打着勾时按键条在终端下面，收起键盘
/// 以后也在；所有终端一起改，记着）、全屏显示 / 退出全屏（Mac App 的「全屏显示远程会话」）、换一种接法（那台电脑
/// 只让看的没有这一项）、断开（结束了、断了的是「关闭」；整页的终端断开以后回到列表，分栏里拿掉这一格）、接着时怎么连着的（局域网直连 /
/// 经服务器中转，不能点）。接着的只有显示着的这几个，没有可以换过去的别的终端
struct TerminalMenu: View {
    @Environment(AppModel.self) private var model
    let session: TerminalSession
    var inDeck = false

    var body: some View {
        Menu {
            if !session.readOnly, session.isOpen {
                Menu {
                    ForEach(Shortcuts.groups(for: session.session.info.tool), id: \.self) { g in
                        if let title = g.title {
                            Section(title) { keys(g) }
                        } else {
                            Section { keys(g) }
                        }
                    }
                } label: {
                    Label("快捷键", systemImage: "command")
                }
                Toggle(isOn: Binding(get: { model.keysPinned }, set: { model.keysPinned = $0 })) {
                    Label("一直显示按键条", systemImage: "rectangle.bottomthird.inset.filled")
                }
            }
            // 开着并行评审（宿主说了谁在评）：让它从头开始（Mac App 会话那一行、终端那一格的右键菜单里的同一项）
            if session.canRestartReview, let by = session.review?.by {
                Section {
                    Button { session.restartReview() } label: {
                        MenuLabel(Texts.reviewAnew, note: Texts.reviewAnewHint(by), systemImage: "arrow.counterclockwise")
                    }
                    .disabled(session.reviewDeciding)
                }
            }
            // 共享给 Team 里的设备、Team 外面的人（会话那一行长按菜单里的同一项）
            if model.canOpenShare(session.session, on: session.peer), !session.isClosed {
                Section {
                    Button { model.openShare(session.session, on: session.peer) } label: { Label(Texts.shareMenu, systemImage: "person.2") }
                }
            }
            Section {
                Button { model.toggleTerminalFullScreen() } label: {
                    if model.terminalFullScreenShown {
                        Label("退出全屏", systemImage: "arrow.down.right.and.arrow.up.left")
                    } else {
                        Label("全屏显示", systemImage: "arrow.up.left.and.arrow.down.right")
                    }
                }
                if !session.session.info.viewOnly, !session.isClosed {
                    Button { model.attach(session.session, on: session.peer, readOnly: !session.readOnly) } label: {
                        Label(session.readOnly ? "改成可以操作（重新接入）" : "改成只看（重新接入）", systemImage: session.readOnly ? "keyboard" : "eye")
                    }
                }
                Button { model.closeTerminal(session) } label: {
                    if session.isClosed {
                        Label("关闭", systemImage: "xmark.circle")
                    } else {
                        MenuLabel("断开", note: "会话仍在电脑上运行", systemImage: "xmark.circle")
                    }
                }
            }
            // 怎么连着的（和 cca remote attach 接上时说的那一句一样）：局域网直连的不经服务器
            if session.isOpen {
                Section {
                    Label(session.direct ? "局域网直连" : "经服务器中转", systemImage: session.direct ? "wifi" : "server.rack")
                }
            }
            DragStatsItems()
            // iPad 分栏里不止一格：和前一格、后一格对调（按住标题栏拖到另一格上也行）
            if inDeck, model.terminals.count > 1, let i = model.terminals.firstIndex(where: { $0 === session }) {
                Section {
                    Button { model.stepTerminal(session, by: -1) } label: { Label("往前挪一格", systemImage: "arrow.backward") }
                        .disabled(i == 0)
                    Button { model.stepTerminal(session, by: 1) } label: { Label("往后挪一格", systemImage: "arrow.forward") }
                        .disabled(i == model.terminals.count - 1)
                }
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel("终端选项")
        .accessibilityHint("快捷键、按键条、" + (session.canRestartReview ? Texts.reviewAnew + "、" : "")
                           + (model.canOpenShare(session.session, on: session.peer) ? "共享、" : "") + "全屏显示、改成只看或可以操作、断开、拖动统计"
                           + (inDeck && model.terminals.count > 1 ? "、换位置" : ""))
    }

    /// 一组快捷键：一项一行，下面一行小字是键（和工具自己的提示里的写法一样）
    private func keys(_ g: ShortcutGroup) -> some View {
        ForEach(g.items, id: \.self) { s in
            Button { session.sendKey(s.key) } label: {
                Text(s.title)
                Text(s.key.label)
            }
        }
    }
}

/// 终端菜单里拖动的统计（DragPace，默认关）：「显示拖动统计」打勾；开着时写着上一次拖动的几个数（DragStats，一行一项），还能固定
/// 「拖动帧率」（关着时照自动）。和 Mac App 的「显示」菜单、Android 终端的菜单一样的说法
struct DragStatsItems: View {
    private let pace = DragPace.shared

    var body: some View {
        Section {
            Toggle(isOn: Binding(get: { pace.showStats }, set: { pace.showStats = $0 })) {
                Label("显示拖动统计", systemImage: "gauge.with.dots.needle.50percent")
            }
            if pace.showStats {
                Picker(selection: Binding(get: { pace.choice }, set: { pace.choice = $0 })) {
                    ForEach(FramePacer.Choice.allCases, id: \.self) { c in
                        Text(c.title).tag(c)
                    }
                } label: {
                    Label("拖动帧率", systemImage: "clock")
                }
                .pickerStyle(.menu)
            }
        }
        if pace.showStats {
            if let s = pace.last {
                Section(s.title) {
                    ForEach(s.lines, id: \.self) { Text($0) }
                }
            } else {
                Section { Text(DragStats.noneYet) }
            }
        }
    }
}

/// 「一直显示按键条」开着时终端下面的那一条按键条（整页的终端；iPad 分栏里是正在用的那一格的，放在几格下面）：能打字、没关掉的会话
/// 才有。软键盘弹着时跟着键盘的上沿（这一页让开键盘），收起来以后留在最下面，这时多一个回车（没有键盘上的那个可按）。关着时没有这一条：
/// 那一排照旧贴在键盘上（TerminalSurface.keysPinned）。Android 一样（ui/TermInput.kt 的 keyBar）
struct PinnedKeys: View {
    @Environment(AppModel.self) private var model
    let session: TerminalSession
    /// 底色铺到哪几边的安全区外面：整页的终端铺到底、铺到两边（横着拿时刘海那一侧）；iPad 分栏里只铺到底（往两边铺会铺到左边的
    /// 会话列表下面：那一栏是半透明的，透出一条深色）
    var edges: Edge.Set = [.bottom, .horizontal]

    /// 有没有这一条（一直显示按键条开着、能打字、没关掉）：底下浮着的提示照它让开（ToastOverlay）
    static func shown(_ session: TerminalSession, pinned: Bool) -> Bool {
        pinned && !session.readOnly && !session.isClosed
    }

    var body: some View {
        if Self.shown(session, pinned: model.keysPinned) {
            KeyBarHost(session: session, enter: !session.typing)
                .frame(height: KeyBar.height)
                .background(Color(uiColor: KeyBar.backdrop).ignoresSafeArea(.container, edges: edges))
                .id(session.id)
        }
    }
}

/// 全屏的整页终端的两个小按钮：收起键盘（能打字时，和导航栏里的那个一样）、退出全屏。放在状态栏收起来以后空着的那一截里，不挡终端：
/// 有灵动岛、刘海的 iPhone 竖着时在顶上灵动岛、刘海的右边（ear 是 .top），横着时在右边那一截里竖着排（.trailing，离开圆角）；
/// 旁边没有空着的（没有刘海的 iPhone、iPad 上窄的那种）放在终端上面细的一条里（ear 是 nil，TerminalScreen 摆）
struct FullScreenControls: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    let session: TerminalSession
    var ear: Edge? = nil
    /// 这一页的安全区（TerminalScreen 量的）：下面铺满整个屏幕的那一层不顾安全区，它自己量到的是 0
    var insets = EdgeInsets()
    /// 两个按钮的玻璃在一个容器里（GlassEffectContainer），各有各的编号：「收起键盘」出来、收起时从玻璃里化开、化掉。
    /// 容器的间距是按钮间距的一半：比按钮离得近才连成一块，平时两块分开（和 Mac App 的 GlassRow 一样）
    @Namespace private var glass

    private static let size: CGFloat = 28
    private static let gap: CGFloat = 6

    /// 这一页的安全区里放得下这两个按钮的那一截：竖着的 iPhone 顶上（灵动岛、刘海那么高），横着的右边；都没有是 nil
    static func ear(_ insets: EdgeInsets) -> Edge? {
        insets.top >= 40 ? .top : insets.trailing >= 40 ? .trailing : nil
    }

    var body: some View {
        Group {
            if let ear {
                GeometryReader { geo in
                    let inset = insets
                    let n = CGFloat(typing ? 2 : 1)
                    let long = n * Self.size + (n - 1) * Self.gap
                    if ear == .top {
                        // 和状态栏右边那几个图标一样高；离右边多远照顶上那一截有多高（屏幕的圆角跟着大：刘海的 44 留 13，灵动岛的 62 留 19），
                        // 刘海旁边那一截窄（44 的那种只有 80 多宽）也放得下两个
                        GlassEffectContainer(spacing: Self.gap / 2) { HStack(spacing: Self.gap) { buttons } }
                            .position(x: geo.size.width - inset.trailing - (inset.top * 0.3).rounded() - long / 2, y: inset.top / 2)
                    } else {
                        GlassEffectContainer(spacing: Self.gap / 2) { VStack(spacing: Self.gap) { buttons } }
                            .position(x: geo.size.width - inset.trailing / 2, y: inset.top + 40 + long / 2)
                    }
                }
                .ignoresSafeArea()
            } else {
                GlassEffectContainer(spacing: Self.gap / 2) { HStack(spacing: Self.gap) { buttons } }
            }
        }
        // 接上、断了（能不能打字变了）：「收起键盘」化开、化掉，另一个跟着挪；减弱动态效果时一下子换过去
        .animation(motion(.snappy(duration: 0.25)), value: typing)
    }

    /// 能打字（不是只看的、接着）：和导航栏里一样有「收起键盘」
    private var typing: Bool { !session.readOnly && session.isOpen }

    @ViewBuilder
    private var buttons: some View {
        if typing {
            button("keyboard.chevron.compact.down", "收起键盘") { session.hideKeyboard() }
                .glassEffectTransition(.materialize)
        }
        button("arrow.down.right.and.arrow.up.left", "退出全屏") { model.setTerminalFullScreen(false) }
    }

    /// 玻璃的圆按钮，正好 size 那么大（.buttonStyle(.glass) 四周还要加一圈，摆的位置就对不上了）
    private func button(_ icon: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.white)
                .frame(width: Self.size, height: Self.size)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive(), in: .circle)
        .glassEffectID(label, in: glass)
        .environment(\.colorScheme, .dark)
        .accessibilityLabel(label)
    }
}

/// 并行评审等着定交不交的意见（宿主说的 REVIEW，n 不是 0 的：Codex、Antigravity 的会话；Mac App 的 RemoteReviewStrip）：终端上面一排，说几条、等着定交不交给谁，
/// 接着第一条（放不下的截掉）；能操作的右边「交给 ChatGPT」「不交」（定的是显示着的这几条，交的等会话的模型接着做时带去）。点了先灰着等宿主回话，回了在
/// 这一排说一句、过几秒收起（终端菜单里的「评审从头开始」回的那一句也在这里说）；只看的只有那一句、没有按钮。接着时才有（断着的时候不知道还在不在等）。
/// 不画框、不上色：和断了时那一句一个样子
struct ReviewStrip: View {
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.dynamicTypeSize) private var size
    let session: TerminalSession

    var body: some View {
        if let said = session.reviewSaid {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "text.bubble").accessibilityHidden(true)
                Text(said).font(.footnote).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .modifier(StripLook(contrast: contrast))
            .accessibilityElement(children: .combine)
        } else if let r = session.review, r.pending, session.isOpen {
            Group {
                if size.isAccessibilitySize { stacked(r) } else { waiting(r) }
            }
            .modifier(StripLook(contrast: contrast))
            .accessibilityElement(children: .contain)
        }
    }

    /// 字大到两个按钮并排就占满一行时：说明、第一条、按钮各占一行，按钮放不下再换行
    private func stacked(_ r: Review) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                icon
                Text(Texts.reviewWaiting(r.n, to: r.to))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel(said(r))
            }
            if let first = r.items.lazy.map(\.text).first(where: { !$0.isEmpty }) {
                Text(first).foregroundStyle(.white.opacity(0.6)).lineLimit(2).accessibilityHidden(true)
            }
            if session.canDecideReview { TagLine(spacing: 8) { choices(r) } }
        }
        .font(.footnote)
    }

    /// 等着定的：宽的一行放得下就一行（说明、第一条、两个按钮；第一条放不下的截掉，至少留 80 点宽），放不下的两行（第二行是第一条和按钮）
    private func waiting(_ r: Review) -> some View {
        let first = r.items.lazy.map(\.text).first { !$0.isEmpty }
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) {
                icon
                HStack(spacing: 0) {
                    Text(Texts.reviewWaiting(r.n, to: r.to))
                        .fixedSize()
                        .accessibilityLabel(said(r))
                    if let first {
                        Text("：" + first)
                            .foregroundStyle(.white.opacity(0.6))
                            .lineLimit(1)
                            .truncationMode(.tail)
                            .frame(idealWidth: 80, alignment: .leading)
                            .accessibilityHidden(true)
                    }
                }
                .font(.footnote)
                .frame(maxWidth: .infinity, alignment: .leading)
                buttons(r)
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    icon
                    Text(Texts.reviewWaiting(r.n, to: r.to))
                        .font(.footnote)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityLabel(said(r))
                }
                if first != nil || session.canDecideReview {
                    HStack(spacing: 10) {
                        if let first {
                            Text(first)
                                .font(.footnote)
                                .foregroundStyle(.white.opacity(0.6))
                                .lineLimit(1)
                                .truncationMode(.tail)
                                .accessibilityHidden(true)
                        }
                        Spacer(minLength: 8)
                        buttons(r)
                    }
                    .padding(.leading, mark + 10)
                }
            }
        }
    }

    /// 前面的图标占多宽
    private var mark: CGFloat { 16 * min(size, .accessibility1).scale(.body) }

    /// 等宿主回话时是转圈
    @ViewBuilder
    private var icon: some View {
        if session.reviewDeciding {
            ProgressView().controlSize(.small).tint(.white).frame(width: mark)
        } else {
            Image(systemName: "text.bubble").cappedSize().frame(width: mark).accessibilityHidden(true)
        }
    }

    /// 读屏念的：几条等着定交不交给谁，再念列出来的那几条
    private func said(_ r: Review) -> String {
        let items = Texts.reviewWaitingHelp(r)
        return Texts.reviewWaiting(r.n, to: r.to) + (items.isEmpty ? "" : "：" + items.replacingOccurrences(of: "\n", with: "；"))
    }

    /// 「交给 ChatGPT」「不交」：和断了时那一句的「重新接入」一个样子（手机窄，不带图标）
    @ViewBuilder
    private func buttons(_ r: Review) -> some View {
        if session.canDecideReview { HStack(spacing: 8) { choices(r) } }
    }

    private func choices(_ r: Review) -> some View {
        Group {
            Button(Texts.reviewPass(r.to)) { session.decideReview(send: true) }
                .accessibilityHint(Texts.reviewPassHelp(r.to))
            Button(Texts.reviewDecline) { session.decideReview(send: false) }
                .accessibilityHint(Texts.reviewDeclineHelp(r.to))
        }
        .buttonStyle(.glass)
        .controlSize(.small)
        .disabled(session.reviewDeciding)
        .fixedSize()
    }
}

/// ReviewStrip 那一排的样子（和 TerminalStatusBar 一样）：白字，底色比终端亮一点，开了「增强对比度」时亮一倍
private struct StripLook: ViewModifier {
    let contrast: ColorSchemeContrast

    func body(content: Content) -> some View {
        content
            .foregroundStyle(.white.opacity(0.85))
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.white.opacity(contrast == .increased ? 0.16 : 0.08))
    }
}

/// 终端上面那一句：正在接入、断了在重新连接、结束了（会话自己退出、退出码不是 0 的说退出码）；断了的可以「重新接入」。接着时没有这一行；
/// 回到前台以后的几秒里正在重新接上时也没有（TerminalSession.quietlyReconnecting：很快接上的话看不出断过）
struct TerminalStatusBar: View {
    @Environment(AppModel.self) private var model
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.dynamicTypeSize) private var size
    let session: TerminalSession
    /// 全屏的整页终端（右上角的菜单收起来了）：断了、结束了的另有「关闭」，和 Mac App 全屏时终端上面那一行一样
    var closable = false

    var body: some View {
        if let text = Texts.linkState(session.state), !session.quietlyReconnecting {
            Group {
                if size > .large {
                    // 字调大以后一行放不下时，按钮放到那一句下面
                    SideOrBelow(spacing: 10, gap: 8, below: 8) {
                        HStack(spacing: 10) { words(text) }
                    } right: {
                        if session.isClosed, canReconnect || closable { TagLine(spacing: 10) { buttons } }
                    }
                } else {
                    HStack(spacing: 10) {
                        words(text)
                        Spacer(minLength: 8)
                        buttons
                    }
                }
            }
            .foregroundStyle(.white.opacity(0.85))
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            // 开了「增强对比度」时这一条底色亮一倍，和终端分得开
            .background(.white.opacity(contrast == .increased ? 0.16 : 0.08))
            .accessibilityElement(children: .combine)
        }
    }

    @ViewBuilder
    private func words(_ text: String) -> some View {
        if session.state == .connecting || session.state == .retrying {
            ProgressView().controlSize(.small).tint(.white)
        } else {
            Image(systemName: "info.circle").cappedSize()
        }
        Text(exitText ?? text).font(.footnote).fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder
    private var buttons: some View {
        if session.isClosed, canReconnect {
            Button("重新接入") {
                let s = session.terminalSize
                session.reconnect(cols: s.cols, rows: s.rows)
            }
            .buttonStyle(.glass)
            .controlSize(.small)
        }
        if closable, session.isClosed {
            Button("关闭") { model.closeTerminal(session) }
                .buttonStyle(.glass)
                .controlSize(.small)
        }
    }

    /// 会话自己退出、退出码不是 0 的说退出码；这台手机让它结束的（退出码是被 SIGHUP 结束的 129）不说
    private var exitText: String? {
        guard case .closed("ended") = session.state, !session.ending, let c = session.exitCode, c != 0 else { return nil }
        return "会话已结束（退出码 \(c)）"
    }

    /// 能再接一次的：连接上的问题（断了、没接上），不是会话没了、配对没了、对方不再共享了
    private var canReconnect: Bool {
        guard case .closed(let why) = session.state else { return false }
        return !["ended", "gone", "unpaired", "unshared", "refused", "version", "auth"].contains(why)
    }
}

extension View {
    /// 接着键盘时的 Ctrl+C（docs/dev/remote.md「Ctrl+C 退出」）：按键送不到会话里的程序时（只看的、正在接、断着、结束了）关掉这个终端。
    /// 终端接着键盘时 TerminalSurface 自己认（打的字里的 Ctrl+C）；只看的终端不接键盘（不弹软键盘），实体键盘的键到不了它，所以这一页另放
    /// 一个看不见的按钮接这个键。送得到时不放：Ctrl+C 照常经 SwiftTerm 送给程序。iPad 分栏里只放在正在用的那一格（active）
    func ctrlCCloses(_ session: TerminalSession, active: Bool = true) -> some View {
        background {
            if active, !session.keysReach {
                Button("关闭终端") { session.onCtrlC?() }
                    .keyboardShortcut("c", modifiers: .control)
                    .opacity(0)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
    }

    /// 「结束会话」前问的那一句（电脑上的程序会被关掉；协作的领队：队员一起结束）
    func endSessionDialog(_ session: TerminalSession, isPresented: Binding<Bool>) -> some View {
        confirmationDialog("结束这个会话？", isPresented: isPresented, titleVisibility: .visible) {
            Button("结束会话", role: .destructive) { session.end() }
            Button("取消", role: .cancel) {}
        } message: {
            Text(Texts.endSessionWarning(session.session))
        }
    }
}

extension TerminalSession {
    /// 状态点：接着是绿的；正在接是淡的；断了、在重新连接是橙圈；关了是灰圈
    var dot: StatusDot.Kind {
        switch state {
        case .open: return .on
        case .connecting: return .pending
        case .retrying: return .busy
        case .closed: return .off
        }
    }
}
