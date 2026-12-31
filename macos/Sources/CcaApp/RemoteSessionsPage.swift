import AppKit
import SwiftUI

/// 「远程会话」一页（PROTOCOL 9）：这台 Mac 上和配对过的机器上可以接入的会话、配对过的机器；接入一个会话就是在这一页里开一块终端
/// （`cca remote attach` 跑在 App 开的伪终端上，SwiftTerm 画）。有哪些会话、接不接得上、对方让做什么都是 cca 给的，这里不重算。
/// 可以同时接着几个：开着终端时页顶多出一排（`RemoteTabStrip`：会话列表、每个终端各一格），点哪个显示哪个，别的照样接着。
/// 全屏显示（`AppModel.remoteFullScreenShown`）时只留终端：页顶那一排、终端上面那一行都收起来，整块是终端的黑底，窗口的标题换成这个会话
/// （鼠标移到屏幕顶上、工具栏出来时看得到）。侧栏、工具栏、页顶的提示条在 MainWindow.swift 里收。
/// 只有 cca 有远程会话（`hello.remote`）时侧栏才列这一页。
struct RemoteSessionsPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let full = model.remoteFullScreenShown
        let shown = model.remoteTerminal
        VStack(spacing: 0) {
            if !model.remoteTerminals.isEmpty, !full { RemoteTabStrip() }
            if let t = shown {
                RemoteTerminalPane(terminal: t).id(t.id)
            } else {
                RemoteSessionList()
            }
        }
        .background { if full { Color(nsColor: TerminalSurface.background).ignoresSafeArea() } }
        .navigationTitle(full ? shown.map { Texts.remoteName(model.remoteSessionNow($0)) } ?? "远程会话" : "远程会话")
        .navigationSubtitle(full ? shown.map { model.remotePlace($0) } ?? "" : "")
    }
}

extension AppModel {
    /// 一个终端在哪：哪台机器、哪个 Team、文件夹、会话的内容简介（终端上面那一行的第二行，全屏时窗口的副标题）。内容简介三种工具一样：
    /// cca 整理过的 Claude Code 的终端标题、Codex 起的标题、Antigravity 的会话标题，照这一页定时查的列表（PROTOCOL 9.1 的 `topic`）
    func remotePlace(_ terminal: RemoteTerminal) -> String {
        let s = terminal.session
        let team = s.team.map { t in teams.first { $0.id == t }.map { "「\($0.name)」" } ?? "Team" }
        return [s.isLocal ? "这台 Mac" : nonEmpty(s.machine) ?? "另一台机器", s.shared == nil ? nil : Texts.shareGroup, team, nonEmpty(s.cwd),
                nonEmpty(remoteSessionNow(terminal).topic)]
            .compactMap { $0 }.joined(separator: " · ")
    }
}

// MARK: 切换

/// 页顶的一排：最左边是「会话列表」（钉在那里，不跟着滚），后面是开着的每个终端（按接入的先后）。点一格显示它；终端那几格右边的 × 是断开并关掉。
/// 终端那几格能横着拖着换位置（别的格子往两边让出它要落的地方，松手就挪过去：`AppModel.moveRemoteTerminal`），右键「左移」「右移」也行。
/// 终端那一格只写账号的短名字，名字一样的几个才补上分得开它们的那一项（`Texts.remoteTabs`）；内容简介、程序、机器、文件夹在鼠标停上去的说明里。
/// 终端多了一排放不下时：终端那几格横着滚，被挡住的那一头淡出去（看得出后面还有）；正显示的那一格总是滚到看得见的地方（接入新的、换一个、
/// 关掉一个以后）；最右边多出「全部 N 个」，点开列出所有开着的终端、选一个就换过去（只有鼠标滚轮、横着滚不了也够得着）。
/// 显示菜单里另有「下一个 / 上一个远程会话」（⇧⌘] / ⇧⌘[，`AppModel.cycleRemote`）。
/// 样子（Liquid Glass）：格子本身是朴素的字，只有正显示的那一格背后垫一块玻璃，换一格时这块玻璃滑过去（`selection`）；「全部 N 个」是玻璃按钮。
private struct RemoteTabStrip: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motionAllowed
    /// 正显示的那一格背后的玻璃：换一格时从原来那一格滑到新的那一格（matchedGeometryEffect）
    @Namespace private var selection
    /// 终端那几格滚到哪了：左边、右边有没有被挡住的（命令行工具编不了 @State 宏：State 类型直接用）
    private let edges = State(initialValue: TabEdges())
    /// 终端那几格各多宽（跟着名字变）：拖动时照它们一格格排出各格没让开时在哪、算落到哪一格。不记位置：量到的位置带着让开的那一截，
    /// 松手时让开的几格挪回去的和它们排到的新位置正好抵消，量的值不变、不再报，记着的就一直是拖之前的
    private let widths = State(initialValue: [RemoteTerminal.ID: CGFloat]())
    /// 正拖着的那一格、横着拖了多远；它这时会落到第几格（变了的时候别的格子带着动画让开）
    private let dragging = State<TabDrag?>(initialValue: nil)
    private let landing = State<Int?>(initialValue: nil)
    /// 按着拖的时候是 true，松手、被打断都自己回到 false（拖到一半被打断时 onEnded 不来：照它把那一格放回原处）
    private let pressing = GestureState(initialValue: false)

    var body: some View {
        HStack(spacing: Self.gap) {
            RemoteTab(selected: model.remoteTerminal == nil, selection: selection, help: "可接入的会话和已配对的机器；已打开的终端保持接入") {
                model.showRemoteList()
            } label: {
                Label("会话列表", systemImage: "list.bullet")
            }
            ScrollViewReader { proxy in
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: Self.gap) {
                        let names = tabNames
                        let held = dragging.wrappedValue?.id
                        ForEach(model.remoteTerminals) { t in
                            RemoteTab(selected: model.remoteShown == t.id, selection: selection, help: Texts.remoteTabHelp(live(t), ended: t.hasEnded),
                                      close: { model.closeRemoteTerminal(t) },
                                      closeHelp: t.hasEnded ? "关闭这个终端" : "断开并关闭这个终端；会话会继续运行") {
                                model.showRemoteTerminal(t)
                            } label: {
                                HStack(spacing: 7) {
                                    RemoteTerminalDot(status: t.status)
                                    Text(names[t.id] ?? t.session.short).truncationMode(.middle).frame(maxWidth: 230)
                                    if t.readOnly { Image(systemName: "eye").font(.caption).accessibilityLabel("只看") }
                                }
                            }
                            // 拖着的那一格垫一层不透明的底：格子没有底色（正显示的那一格是半透明的玻璃），压在别的格子上时两边的字会叠在一起
                            .background { if held == t.id { Capsule().fill(.background) } }
                            // 滚到它时两边各多留出淡出的那一截，整格都看得清（滚到头时自然到边）
                            .background { Color.clear.id(Reveal(id: t.id)).padding(.horizontal, -Self.fadeWidth) }
                            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { widths.wrappedValue[t.id] = $0 }
                            .onDisappear { widths.wrappedValue[t.id] = nil }
                            .contextMenu {
                                leftRight(t)
                                // 开着并行评审的：让它从头开始（会话那一行的右键菜单里也有）
                                if !t.hasEnded, let s = model.remote.doc?.session(t.session.id), model.remoteReviewer(s) != nil {
                                    if model.remoteTerminals.count > 1 { Divider() }
                                    RemoteReviewAnewItem(session: s)
                                }
                            }
                            .highPriorityGesture(moving(t))
                            .offset(x: shift(t.id))
                            .shadow(color: .black.opacity(held == t.id ? 0.2 : 0), radius: 4, y: 1)
                            .zIndex(held == t.id ? 1 : 0)
                        }
                    }
                    .coordinateSpace(.named(Self.space))
                }
                .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
                .background(WheelScrollsSideways())
                .onScrollGeometryChange(for: TabEdges.self) { g in
                    TabEdges(leading: g.visibleRect.minX > 0.5, trailing: g.visibleRect.maxX < g.contentSize.width - 0.5)
                } action: { _, now in
                    edges.wrappedValue = now
                }
                .mask { fade(edges.wrappedValue) }
                .onAppear { reveal(proxy) }
                .onChange(of: model.remoteShown) { reveal(proxy) }
            }
            if edges.wrappedValue.overflow { everyTerminal }
        }
        .onChange(of: pressing.wrappedValue) { _, now in
            // 拖到一半被打断（onEnded 不来）：那一格放回原处
            if !now, dragging.wrappedValue != nil { settle(nil) }
        }
        // 换一格时背后的玻璃滑过去（只动这一排：下面的终端照常整块换掉）
        .motionAnimation(.smooth(duration: 0.25), value: model.remoteShown)
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("开着的终端")
    }

    /// 正显示的那个终端滚到看得见的地方（只滚最少的一段）。等这一轮排好版再滚：刚接入的那一格这时才排上
    private func reveal(_ proxy: ScrollViewProxy) {
        guard let id = model.remoteShown else { return }
        let animated = motionAllowed
        DispatchQueue.main.async {
            withMotion(animated, .easeOut(duration: 0.2)) { proxy.scrollTo(Reveal(id: id)) }
        }
    }

    // MARK: 拖着换位置

    /// 格子之间的缝
    private static let gap: CGFloat = 6
    /// 算拖了多远用的坐标（滚动的内容自己的：滚了也不变）
    private static let space = "cca.remoteTabs"

    /// 按住一格横着拖：它跟着鼠标走，别的格子往两边让出它要落的地方，松手就挪过去。比点按多挪 4 点才算拖：点一下照旧是换到它、
    /// 点 × 照旧是关掉，拖起来以后这两个都不算（highPriorityGesture）。拖了多远在滚动的内容的坐标里量：那一格自己在跟着动，
    /// 在它自己的坐标里量会越拖越乱
    private func moving(_ t: RemoteTerminal) -> some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(Self.space))
            .updating(pressing) { _, now, _ in now = true }
            .onChanged { v in
                let d = TabDrag(id: t.id, dx: v.translation.width)
                dragging.wrappedValue = d
                let to = target(d)
                if to != landing.wrappedValue {
                    withMotion(motionAllowed, .easeOut(duration: 0.15)) { landing.wrappedValue = to }
                }
            }
            .onEnded { v in
                settle(target(TabDrag(id: t.id, dx: v.translation.width)).map { (t, $0) })
            }
    }

    /// 松手：挪到落的那一格（nil 是放回原处）。拖着的那一格从松手的地方、让开的那几格从让开的地方一起滑到新的位置（同一个动画里：
    /// 让开的那几格挪的和它们让的正好抵消，看着不动）
    private func settle(_ move: (RemoteTerminal, Int)?) {
        withMotion(motionAllowed, .easeOut(duration: 0.15)) {
            dragging.wrappedValue = nil
            landing.wrappedValue = nil
            if let move { model.moveRemoteTerminal(move.0, to: move.1) }
        }
    }

    /// 拖着的那一格这时落在第几格：它的中线越过了别的哪几格的中线（照它们没让开时的位置）
    private func target(_ d: TabDrag) -> Int? {
        let mids = middles()
        guard let mine = mids[d.id], widths.wrappedValue[d.id] != nil else { return nil }
        let mid = mine + d.dx
        return model.remoteTerminals.filter { $0.id != d.id && (mids[$0.id] ?? .infinity) < mid }.count
    }

    /// 各格没让开时的中线：从第一格的左边算起，照宽度和缝一格格排过去
    private func middles() -> [RemoteTerminal.ID: CGFloat] {
        var x: CGFloat = 0
        var mids: [RemoteTerminal.ID: CGFloat] = [:]
        for t in model.remoteTerminals {
            let w = widths.wrappedValue[t.id] ?? 0
            mids[t.id] = x + w / 2
            x += w + Self.gap
        }
        return mids
    }

    /// 一格现在往旁边挪多少：拖着的那一格跟着鼠标；它原来的位置和要落的那一格之间的几格往回让出它的宽（加上一道缝）
    private func shift(_ id: RemoteTerminal.ID) -> CGFloat {
        guard let d = dragging.wrappedValue else { return 0 }
        if id == d.id { return d.dx }
        let ids = model.remoteTerminals.map(\.id)
        guard let to = landing.wrappedValue, let from = ids.firstIndex(of: d.id), let i = ids.firstIndex(of: id),
              let width = widths.wrappedValue[d.id] else { return 0 }
        if from < to, i > from, i <= to { return -(width + Self.gap) }
        if to < from, i >= to, i < from { return width + Self.gap }
        return 0
    }

    /// 右键：左移、右移（不用拖也排得了；到头的那一项是灰的）。只有一个终端时没有
    @ViewBuilder private func leftRight(_ t: RemoteTerminal) -> some View {
        let all = model.remoteTerminals
        if all.count > 1, let i = all.firstIndex(where: { $0 === t }) {
            Button("左移") { step(t, by: -1) }.disabled(i == 0)
            Button("右移") { step(t, by: 1) }.disabled(i == all.count - 1)
        }
    }

    private func step(_ t: RemoteTerminal, by n: Int) {
        withMotion(motionAllowed, .easeOut(duration: 0.15)) { model.stepRemoteTerminal(t, by: n) }
    }

    /// 被挡住的那一头淡出去多宽
    private static let fadeWidth: CGFloat = 28
    /// 滚到一格时找的是它背后两边各宽出 fadeWidth 的那一块（ForEach 自己也拿终端的 id 认每一格：用它就是贴着边滚到）
    private struct Reveal: Hashable { let id: RemoteTerminal.ID }

    /// 被挡住的那一头淡出去
    private func fade(_ e: TabEdges) -> some View {
        HStack(spacing: 0) {
            LinearGradient(colors: [.clear, .black], startPoint: .leading, endPoint: .trailing).frame(width: e.leading ? Self.fadeWidth : 0)
            Color.black
            LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing).frame(width: e.trailing ? Self.fadeWidth : 0)
        }
    }

    /// 「全部 N 个」：和那一排一样，「会话列表」和所有开着的终端（同样的名字，后面是内容简介，只看的、断开了的也写着），正显示的那个打勾，
    /// 选一个就换过去
    private var everyTerminal: some View {
        let n = model.remoteTerminals.count
        let names = tabNames
        return Menu {
            Picker("开着的终端", selection: Binding(get: { model.remoteShown }, set: { id in
                if let t = model.remoteTerminals.first(where: { $0.id == id }) { model.showRemoteTerminal(t) } else { model.showRemoteList() }
            })) {
                Text("会话列表").tag(RemoteTerminal.ID?.none)
                ForEach(model.remoteTerminals) { t in
                    Text(Texts.remoteTabMenuItem(names[t.id] ?? t.session.short, topic: live(t).topic, readOnly: t.readOnly, ended: t.hasEnded))
                        .tag(Optional(t.id))
                }
            }
            .pickerStyle(.inline)
            .labelsHidden()
        } label: {
            HStack(spacing: 5) {
                Text("全部 \(n) 个")
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold))
            }
            .lineLimit(1)
            .padding(.horizontal, 11)
            .frame(height: 28)
            .contentShape(Capsule())
        }
        // 是个按钮（点开菜单）：和正显示的那一格一样的玻璃胶囊、一样高（系统的玻璃按钮是圆角矩形、矮一截，和那一排对不齐）
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .font(.callout)
        .glassEffect(.regular.interactive(), in: .capsule)
        .help("列出全部 \(n) 个开着的终端，选一个就换过去")
        .accessibilityLabel("全部 \(n) 个开着的终端")
    }

    /// 各个开着的终端在那一排里的名字（`Texts.remoteTabs`：别名，没起的只写账号的短名字，名字一样的几个才补上分得开它们的那一项）
    private var tabNames: [RemoteTerminal.ID: String] {
        let terminals = model.remoteTerminals
        return Dictionary(zip(terminals.map(\.id), Texts.remoteTabs(terminals.map(live))), uniquingKeysWith: { a, _ in a })
    }

    /// 这个终端接着的会话在最近一次查到的列表里的样子（别名、内容简介会变）
    private func live(_ t: RemoteTerminal) -> RemoteSession { model.remoteSessionNow(t) }
}

/// 页顶那一排里正拖着的一格：哪个终端、横着拖了多远
private struct TabDrag: Equatable {
    let id: RemoteTerminal.ID
    var dx: CGFloat
}

/// 页顶那一排里终端那几格滚到哪了：左边、右边有被挡住的就是一排放不下
private struct TabEdges: Equatable {
    var leading = false
    var trailing = false
    var overflow: Bool { leading || trailing }
}

/// 在那一排上竖着滚鼠标滚轮时横着滚它：SwiftUI 横着的 ScrollView 只认横着的滚动（触控板横着划、按住 Shift 滚；截图模式里试过，
/// 竖着的滚轮滚不动）。只换普通鼠标的滚轮（`hasPreciseScrollingDeltas` 是 false）：触控板、妙控鼠标自己就能横着划。不拦点击（`hitTest` 是 nil）
private struct WheelScrollsSideways: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { Catcher() }
    func updateNSView(_ nsView: NSView, context: Context) {}

    final class Catcher: NSView {
        private var monitor: Any?

        deinit { if let monitor { NSEvent.removeMonitor(monitor) } }

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = window == nil ? nil : NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] e in
                guard let self, e.window === self.window, self.sideways(e, at: e.locationInWindow) else { return e }
                return nil
            }
        }

        /// 普通滚轮在这一排上竖着滚的一下（point：在窗口里的位置）：换成同样多的横着滚（往下滚是往右，和按住 Shift 滚一样），
        /// 直接交给这一排的 ScrollView，原来那一下不再往下传（true）。触控板、横着滚的、不在这一排上的、一排放得下的照常（false）
        func sideways(_ e: NSEvent, at point: NSPoint) -> Bool {
            guard !e.hasPreciseScrollingDeltas, e.scrollingDeltaX == 0, e.scrollingDeltaY != 0,
                  bounds.contains(convert(point, from: nil)),
                  let hit = window?.contentView?.hitTest(point),
                  let scroller = (hit as? NSScrollView) ?? hit.enclosingScrollView,
                  let content = scroller.documentView, content.frame.width > scroller.contentSize.width,
                  let cg = e.cgEvent?.copy() else { return false }
            for (from, to) in [(CGEventField.scrollWheelEventDeltaAxis1, CGEventField.scrollWheelEventDeltaAxis2),
                               (.scrollWheelEventPointDeltaAxis1, .scrollWheelEventPointDeltaAxis2)] {
                cg.setIntegerValueField(to, value: cg.getIntegerValueField(from))
                cg.setIntegerValueField(from, value: 0)
            }
            cg.setDoubleValueField(.scrollWheelEventFixedPtDeltaAxis2, value: cg.getDoubleValueField(.scrollWheelEventFixedPtDeltaAxis1))
            cg.setDoubleValueField(.scrollWheelEventFixedPtDeltaAxis1, value: 0)
            guard let side = NSEvent(cgEvent: cg) else { return false }
            scroller.scrollWheel(with: side)
            return true
        }
    }
}

/// 那一排里的一格：正显示的那格背后垫一块玻璃、字是正文色；别的只有灰字，鼠标指着时垫一层淡底（看得出点得了）。
/// 右边可以带一个关掉的 ×（单独的按钮，不套在大的里面）。
private struct RemoteTab<Content: View>: View {
    let selected: Bool
    /// 那块玻璃在哪一组里滑（RemoteTabStrip 的 selection）：同一时候只有正显示的那一格有它
    let selection: Namespace.ID
    let help: String
    var close: (() -> Void)?
    var closeHelp = ""
    let action: () -> Void
    @ViewBuilder let label: Content
    /// 鼠标正指着（命令行工具编不了 @State 宏：State 类型直接用）
    private let hovering = State(initialValue: false)

    var body: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                label
                    .lineLimit(1)
                    .padding(.leading, 11).padding(.trailing, close == nil ? 11 : 5)
                    .frame(height: 28)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(help)
            .accessibilityAddTraits(selected ? .isSelected : [])
            if let close {
                Button(action: close) {
                    Image(systemName: "xmark").font(.system(size: 9, weight: .bold))
                        .frame(width: 20, height: 28)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(.secondary)
                .padding(.trailing, 4)
                .help(closeHelp)
                .accessibilityLabel(closeHelp)
            }
        }
        .font(.callout.weight(selected ? .semibold : .regular))
        .foregroundStyle(selected ? Color.primary : Color.secondary)
        .background {
            if selected {
                // 换一格时这块玻璃从原来那一格滑过来（动画在 RemoteTabStrip 上，只在 motionAllowed 时走）
                Color.clear
                    .glassEffect(.regular, in: .capsule)
                    .matchedGeometryEffect(id: "selected", in: selection)
            } else if hovering.wrappedValue {
                Capsule().fill(Surface.tile)
            }
        }
        .onHover { hovering.wrappedValue = $0 }
        .accessibilityElement(children: .contain)
    }
}

/// 一个终端的状态点：接着是绿的，还没起是淡的，断开、结束了是空心的。
private struct RemoteTerminalDot: View {
    let status: RemoteTerminal.Status

    var body: some View {
        Group {
            switch status {
            case .running: Circle().fill(.green)
            case .waiting: Circle().fill(.quaternary)
            default: Circle().strokeBorder(.secondary, lineWidth: 1.5)
            }
        }
        .frame(width: 8, height: 8)
        .accessibilityHidden(true)
    }
}

// MARK: 列表

private struct RemoteSessionList: View {
    @Environment(AppModel.self) private var model
    /// 要取消配对的那一台（等确认）
    private let unpairing = State<RemotePeer?>(initialValue: nil)
    /// 正在起别名的会话（弹出的框里填）、框里的字
    private let renaming = State<RemoteSession?>(initialValue: nil)
    private let aliasDraft = State(initialValue: "")

    var body: some View {
        let snap = model.remote
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center) { heading; Spacer(minLength: 20); refresh(snap) }
                    VStack(alignment: .leading, spacing: 14) { heading; refresh(snap) }
                }
                switchCard(snap.doc)
                problems(snap)
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    VStack(alignment: .leading, spacing: 22) {
                        sessions(snap, now: context.date.timeIntervalSince1970)
                        if model.swarmAvailable { SwarmSection(now: context.date.timeIntervalSince1970) }
                        peers(snap, now: context.date.timeIntervalSince1970)
                    }
                }
                if model.remoteLaunchAvailable { RemoteLaunchSection() }
            }
            .padding(.top, 24).padding(.bottom, 36).pageColumn()
        }
        .confirmationDialog(unpairing.wrappedValue.map { "取消和「\($0.name)」的配对？" } ?? "",
                            isPresented: Binding(get: { unpairing.wrappedValue != nil }, set: { if !$0 { unpairing.wrappedValue = nil } }),
                            titleVisibility: .visible) {
            Button("取消配对", role: .destructive) {
                if let p = unpairing.wrappedValue { model.unpairRemote(p) }
                unpairing.wrappedValue = nil
            }
            // 取消那一项写它留下的是什么（「不取消」和「取消配对」只差一个字，一眼分不清）
            Button("保留配对", role: .cancel) { unpairing.wrappedValue = nil }
        } message: {
            Text("双方都不能再接入对方的会话，正在接入的会断开。之后如需使用，需要重新配对。")
        }
        .alert("给会话起个别名", isPresented: Binding(get: { renaming.wrappedValue != nil }, set: { if !$0 { renaming.wrappedValue = nil } }),
               presenting: renaming.wrappedValue) { s in
            TextField("别名", text: aliasDraft.projectedValue, prompt: Text("比如「修登录超时」"))
            Button("保存") {
                model.renameRemote(s, alias: aliasDraft.wrappedValue)
                renaming.wrappedValue = nil
            }
            if s.alias != nil {
                Button("去掉别名") {
                    model.renameRemote(s, alias: "")
                    renaming.wrappedValue = nil
                }
            }
            Button("取消", role: .cancel) { renaming.wrappedValue = nil }
        } message: { s in
            Text("「\(Texts.remoteTitle(s))」\(s.isLocal ? "" : "（在「\(nonEmpty(s.machine) ?? "另一台机器")」上）")。别名记在会话里：这台 Mac、别的机器、手机上都显示这个名字，会话结束后就没了。最多 \(RemoteSession.aliasMax) 个字。")
        }
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Text("远程会话").font(.system(size: 24, weight: .semibold))
                if model.remoteBusy { ProgressView().controlSize(.small) }
            }
            Text("关闭终端后会话仍会运行；可以在这里重新接入，也可以接入另一台已配对机器上的会话。")
                .font(.callout).foregroundStyle(.secondary)
        }
    }

    private func refresh(_ snap: RemoteSnapshot) -> some View {
        HStack(spacing: 10) {
            TimelineView(.periodic(from: .now, by: 30)) { context in
                if model.remoteLoading, snap.fetchedEpoch == nil {
                    ProgressView().controlSize(.small)
                } else if let at = snap.fetchedEpoch {
                    Text(Texts.agoPhrase(context.date.timeIntervalSince1970 - at) + "查询")
                        .font(.caption).foregroundStyle(.secondary).monospacedDigit()
                }
            }
            SectionAction(model.remoteLoading ? "刷新中…" : "刷新", systemImage: "arrow.clockwise") { model.refreshRemote(manual: true) }
                .disabled(model.remoteLoading)
                .help("重新查询这台 Mac 和已配对机器上的会话（会询问 Team 的服务器）")
        }
    }

    /// 开关：之后在终端里启动的会话放不放进会话宿主里运行
    private func switchCard(_ doc: RemoteDoc?) -> some View {
        Card("这台 Mac", systemImage: "desktopcomputer") {
            Toggle(isOn: Binding(get: { doc?.enabled == true }, set: { model.setRemoteEnabled($0) })) {
                VStack(alignment: .leading, spacing: 5) {
                    Text("之后启动的会话可以重新接入")
                    Text("打开后，在终端中用 cca 启动的会话在关闭终端后仍会运行，可以在这里或已配对的机器上重新接入。已打开的会话不受影响。")
                        .font(.callout).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .neutralSwitch()
            .disabled(doc == nil || model.remoteBusy)
            if let inline = doc?.inline {
                Divider()
                settingSwitch(.inline, inline, title: "终端里启动的会话也用普通屏幕",
                              detail: "从手机、其他电脑远程启动的会话总是用普通屏幕：Claude Code、Codex、Antigravity 不进全屏，输出留在终端的滚动记录里，在手机上滑动更跟手。打开后，在终端中用 cca 启动的会话也这样。只影响之后启动的会话。")
            }
            if let lan = doc?.lan {
                Divider()
                settingSwitch(.lan, lan, title: "局域网直连",
                              detail: "同一网络里配对过的设备直接连到这台 Mac 上的会话，不经 Team 的服务器中转，仍然端到端加密；连不上时照旧经服务器。关闭后（或者这台 Mac 开着防火墙时）会话不在局域网里开端口。")
            }
            if let doc, !doc.relayAvailable {
                Divider()
                Label(nonEmpty(doc.relayMessage) ?? "这台 Mac 无法使用中转：只能接入这台 Mac 上的会话，无法与其他机器配对。", systemImage: "info.circle")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if model.isFixtureMode {
                Text("演示数据：开关、配对不会真的改，终端里是一屏示意。").font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    /// 卡片里的另外两个开关（cca 4.0.2 起才有：9.1 的 `inline` / `lan`）
    private func settingSwitch(_ setting: RemoteSetting, _ on: Bool, title: String, detail: String) -> some View {
        Toggle(isOn: Binding(get: { on }, set: { model.setRemoteSetting(setting, $0) })) {
            VStack(alignment: .leading, spacing: 5) {
                Text(title)
                Text(detail).font(.callout).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .neutralSwitch()
        .disabled(model.remoteBusy)
    }

    @ViewBuilder
    private func problems(_ snap: RemoteSnapshot) -> some View {
        if let e = snap.error {
            Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: "无法获取可接入的会话", message: e) {
                Button("重试") { model.refreshRemote(manual: true) }
                    .buttonStyle(.borderedProminent).disabled(model.remoteLoading)
            }
        }
        // 这台 Mac 用不了中转（relay_off）已经写在上面的卡片里，不再重复
        ForEach(Array((snap.doc?.errors ?? []).filter { $0.code != .relayOff }.enumerated()), id: \.offset) { _, p in
            Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: "无法获取其他机器上的会话", message: p.message)
        }
    }

    // MARK: 会话

    private struct SessionGroup: Identifiable {
        let id: String
        let title: String
        var sessions: [RemoteSession]
        /// 那台机器允许这台 Mac 远程启动：标题旁边是「新建会话…」（PROTOCOL 9.5）
        var launcher: RemotePeerLauncher? = nil
    }

    /// 这台 Mac 上的在前，别的机器按 cca 给的先后，一台一组；允许这台 Mac 远程启动的机器没有会话也有一组。别人共享给这台 Mac 的不管在哪台机器上
    /// 都在最后一组。一组里的会话能拖着排（`MovableSessionLine`），先后记在这台 Mac 上
    private func groups(_ doc: RemoteDoc) -> [SessionGroup] {
        var out: [SessionGroup] = []
        for s in doc.sessions where s.shared == nil {
            let id = s.isLocal ? "" : (s.peer ?? s.machine ?? "?")
            if let i = out.firstIndex(where: { $0.id == id }) {
                out[i].sessions.append(s)
            } else {
                let name = s.isLocal ? "这台 Mac" : nonEmpty(s.machine) ?? doc.peers.first { $0.id == s.peer }?.name ?? "另一台机器"
                out.append(SessionGroup(id: id, title: name, sessions: [s]))
            }
        }
        for l in model.remoteLaunchMachinesAvailable ? doc.peerLaunchers : [] {
            if let i = out.firstIndex(where: { $0.id == l.peer }) {
                out[i].launcher = l
            } else {
                let name = nonEmpty(l.machine) ?? doc.peers.first { $0.id == l.peer }?.name ?? "另一台机器"
                out.append(SessionGroup(id: l.peer, title: name, sessions: [], launcher: l))
            }
        }
        out = out.filter { $0.id.isEmpty } + out.filter { !$0.id.isEmpty }
        let shared = doc.sessions.filter { $0.shared != nil }
        if !shared.isEmpty { out.append(SessionGroup(id: "shared", title: Texts.shareGroup, sessions: shared)) }
        // 一台机器的会话照拖出来的先后（没拖过的照 cca 给的）
        for i in out.indices { out[i].sessions = model.orderedRemoteSessions(out[i].sessions) }
        return out
    }

    /// 右键的「重命名…」：弹出起别名的框
    private func rename(_ s: RemoteSession) {
        aliasDraft.wrappedValue = s.alias ?? ""
        renaming.wrappedValue = s
    }

    /// 「新建会话…」：照那台机器上的模板在那台机器上起一个，起好了在这里接入
    private func newSession(_ l: RemotePeerLauncher) -> some View {
        RowAction("新建会话…", systemImage: "plus.rectangle.on.rectangle") { model.newRemoteSession(on: l) }
            .disabled(!l.online || l.templates.isEmpty)
            .help(!l.online ? Texts.launcherDown(l.machine, l.state)
                  : l.templates.isEmpty ? "「\(l.machine)」上还没有可用的模板" : "用「\(l.machine)」上的模板在那台机器上新建会话，启动后在这里接入")
    }

    @ViewBuilder
    private func sessions(_ snap: RemoteSnapshot, now: Double) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("可以接入的会话") { EmptyView() }
            if let doc = snap.doc {
                let gs = groups(doc)
                if gs.isEmpty {
                    Text(doc.enabled ? "现在没有可以接入的会话。在终端里用 cca 启动一个会话（比如 cca @账号），它就会出现在这里。"
                         : "现在没有可以接入的会话。先打开上面的开关，之后在终端里启动的会话才接得上。")
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 4)
                } else {
                    ForEach(gs) { g in
                        VStack(alignment: .leading, spacing: 9) {
                            HStack(spacing: 8) {
                                Text(g.title).font(.subheadline.weight(.semibold)).foregroundStyle(.secondary)
                                Spacer(minLength: 8)
                                if let l = g.launcher { newSession(l) }
                            }
                            if g.sessions.isEmpty {
                                Text("现在没有开着的会话：「新建会话…」照那台机器上的模板起一个").font(.callout).foregroundStyle(.secondary)
                            }
                            // 同一次协作的放在一起（领队在前，队员挂在下面）；拖着排的只有不在协作里的会话和领队（领队带着队员挪）
                            let rows = RemoteRow.rows(g.sessions)
                            let movable = RemoteRow.movable(rows)
                            ForEach(rows) { row in
                                switch row {
                                case .session(let s):
                                    MovableSessionLine(session: s, group: movable, now: now) { rename(s) }
                                case .swarm(let sg):
                                    SwarmBlock(group: sg, movable: movable, now: now) { rename($0) }
                                }
                            }
                        }
                        .padding(.horizontal, 4)
                    }
                }
            } else if !model.remoteLoading, snap.error == nil {
                Text("尚未查询").font(.callout).foregroundStyle(.secondary).padding(.horizontal, 4)
            }
        }
    }

    // MARK: 配对过的机器

    @ViewBuilder
    private func peers(_ snap: RemoteSnapshot, now: Double) -> some View {
        let doc = snap.doc
        let usable = doc?.relayAvailable == true
        // 打开别人给的共享链接不用加入 Team：配对码那一项在用不了中转时也留给它
        let shares = model.remoteShareAvailable
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("已配对的机器") {
                PairAction(title: "显示配对码…", systemImage: "number.square", hubs: doc?.relayHubs ?? []) { model.pairRemote(show: true, hub: $0) }
                    .disabled(!usable)
                    .help(usable ? "让另一台机器接入这台 Mac 上的会话：这里显示配对码，在那台机器上输入。每个 Team 的账号的会话走这个 Team 自己的服务器：在哪台上配对，对方看得到的就是走那台的会话"
                          : nonEmpty(doc?.relayMessage) ?? "这台 Mac 无法使用中转")
                SectionAction(shares ? "输入配对码或共享链接…" : "输入配对码…", systemImage: "keyboard") { model.pairRemote(show: false) }
                    .disabled(!usable && !shares)
                    .help(shares ? "接入另一台机器上的会话：在那台机器上显示配对码（cca remote pair），在这里输入。别人把一个会话共享给你时给的链接也粘贴在这里"
                          : usable ? "接入另一台机器上的会话：在那台机器上显示配对码（cca remote pair），在这里输入" : nonEmpty(doc?.relayMessage) ?? "这台 Mac 无法使用中转")
                if model.remoteWebAvailable {
                    PairAction(title: "和手机配对…", systemImage: "iphone", hubs: doc?.relayHubs ?? []) { model.pairRemotePhone(hub: $0) }
                        .disabled(!usable)
                        .help(usable ? "在手机上接入这台 Mac 上的会话：这里会显示二维码，用手机上的 cca App（iPhone、Android）扫码即可配对"
                              : nonEmpty(doc?.relayMessage) ?? "这台 Mac 无法使用中转")
                }
            }
            VStack(alignment: .leading, spacing: 9) {
                if let ps = doc?.peers, !ps.isEmpty {
                    ForEach(ps) { p in
                        RemotePeerLine(peer: p, now: now) { unpairing.wrappedValue = p }
                    }
                } else if doc != nil {
                    Text("暂无已配对的机器。").font(.callout).foregroundStyle(.secondary)
                }
                Text("配对是有方向的：显示配对码的那台机器上的会话，可以被输入配对码的那台接入。两台机器经 Team 的服务器中转，内容端到端加密，服务器看不到。"
                     + (shares ? "只想给别人看一个会话时不用配对：用那个会话的「共享…」。" : ""))
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 4)
        }
    }
}

/// 会话那一行能拖：拖到同一台机器的另一个会话上，排到它的位置（往下拖排在它后面，往上拖排在它前面）；右键也能上移、下移。
/// 先后只记在这台 Mac 上（`AppModel.remoteOrder`）。右键还能「重命名…」（起别名：记在会话里，各处都照它显示）。
private struct MovableSessionLine: View {
    @Environment(AppModel.self) private var model
    let session: RemoteSession
    /// 这台机器的会话现在的先后：只在它们之间挪
    let group: [RemoteSession]
    let now: Double
    /// 右键的「重命名…」：页面弹出起别名的框
    let rename: () -> Void
    /// 别的会话正拖到这一行上面（命令行工具编不了 @State 宏：State 类型直接用）
    private let targeted = State(initialValue: false)

    var body: some View {
        let s = session
        let at = group.firstIndex { $0.id == s.id } ?? 0
        RemoteSessionLine(session: s, now: now)
            .padding(.horizontal, 6)
            .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous)
                .strokeBorder(targeted.wrappedValue ? Color.accentColor : Color.clear, lineWidth: 2))
            .padding(.horizontal, -6)
            .contentShape(Rectangle())
            .draggable(s.id) { RemoteSessionDragPreview(session: s) }
            .dropDestination(for: String.self) { ids, _ in
                ids.first.map { model.dropRemoteSession($0, onto: s, in: group) } ?? false
            } isTargeted: { targeted.wrappedValue = $0 }
            .contextMenu {
                if model.remoteRenameAvailable, s.canRename {
                    Button("重命名…") { rename() }
                }
                RemoteReviewAnewItem(session: s)
                if group.count > 1 {
                    if (model.remoteRenameAvailable && s.canRename) || model.remoteReviewer(s) != nil { Divider() }
                    Button("上移") { model.stepRemoteSession(s, by: -1, in: group) }.disabled(at == 0)
                    Button("下移") { model.stepRemoteSession(s, by: 1, in: group) }.disabled(at == group.count - 1)
                }
            }
    }
}

/// 一次多账号协作在「可以接入的会话」里的那一块（PROTOCOL 9.1）：标题那一行（「协作」、几个队员怎么样了；这台 Mac 上的协作有「结束整个协作…」），
/// 领队（能拖着排：队员跟着它挪），下面缩进的队员（各自能接入、结束，标着名字和这一轮怎么样了）。
private struct SwarmBlock: View {
    @Environment(AppModel.self) private var model
    let group: RemoteSwarmGroup
    /// 这台机器上能拖着排的会话（不在协作里的、各协作的领队）
    let movable: [RemoteSession]
    let now: Double
    let rename: (RemoteSession) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Label("协作", systemImage: "person.3").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                Text(Texts.swarmSummary(group)).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                Spacer(minLength: 8)
                if group.isLocal, model.swarmAvailable {
                    RowAction("看板", systemImage: "list.bullet.rectangle") { model.openSwarmBoard(group.id) }
                        .help("看这次协作的看板：派的活、每一轮的结果、判别器的建议和成员之间说的话")
                    RowAction("结束整个协作…", systemImage: "stop.circle") { model.stopSwarm(group.id) }
                        .disabled(model.remoteBusy)
                        .help("结束领队和全部队员：相当于关闭它们的终端（会先确认）；队员的 worktree、分支和对话都留着")
                }
            }
            .help("协作 \(group.short)：领队用开协作时圈定的账号开队员，每个队员是那个账号自己的会话")
            if let lead = group.lead {
                MovableSessionLine(session: lead, group: movable, now: now) { rename(lead) }
            } else {
                Text("领队不在列表里：它只在启动它的那个终端里").font(.caption).foregroundStyle(.secondary)
            }
            VStack(alignment: .leading, spacing: 4) {
                ForEach(group.workers) { w in
                    RemoteSessionLine(session: w, now: now)
                        .contextMenu {
                            if model.remoteRenameAvailable, w.canRename { Button("重命名…") { rename(w) } }
                            RemoteReviewAnewItem(session: w)
                        }
                }
            }
            .padding(.leading, 18)
            .overlay(alignment: .leading) {
                Rectangle().fill(.quaternary).frame(width: 1).padding(.leading, 5).padding(.vertical, 4)
            }
        }
    }
}

/// 右键菜单里的「评审从头开始」（开着并行评审的会话：`remote list --json` 的 `review.by`，三种工具的会话都有；这台 Mac 只让看的没有）：
/// 评审的那个对话不接着了，下一轮起一个新的（`cca remote review … new`）。会话那一行、终端那一格的右键菜单里各一项；鼠标指着说谁在评
struct RemoteReviewAnewItem: View {
    @Environment(AppModel.self) private var model
    let session: RemoteSession

    var body: some View {
        if let by = model.remoteReviewer(session) {
            Button(Texts.reviewAnew) { model.restartRemoteReview(session) }
                .disabled(model.remoteReviewPending.contains(session.id))
                .help(Texts.reviewAnewHint(by))
        }
    }
}

/// 拖着一个会话时跟着鼠标的那一块：它的名字
private struct RemoteSessionDragPreview: View {
    let session: RemoteSession

    var body: some View {
        Label(Texts.remoteName(session), systemImage: "terminal")
            .font(.callout.weight(.medium))
            .padding(.horizontal, 12).padding(.vertical, 8)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Radius.small, style: .continuous))
    }
}

/// 会话、配对的电脑经哪个 Team 的服务器：它的牌子和名字；这台设备已经不在那个 Team 里的只写「Team」
private struct RemoteTeamTag: View {
    @Environment(AppModel.self) private var model
    let id: String

    var body: some View {
        if let t = model.teams.first(where: { $0.id == id }) { TeamTag(team: t) } else { Tag(text: "Team", color: .secondary) }
    }
}

/// 一个会话：状态点、名字，内容简介（会话的标题，有才有），在哪个文件夹、开了多久、这次花了多少（这台 Mac 上的，记下了才有）；右边是「接入」
/// （那台机器只让看时是「只看」），接不上时说原因。结束得了的会话还有「结束…」（等于关掉它的终端；cca 先问一句）：这台 Mac 上的，
/// 别的机器上能操作、那边说结束得了的（`AppModel.canEndRemote`）。评审有意见等着定交不交的（Codex、Antigravity 的会话）底下多一行（RemoteReviewStrip）。
/// 能共享的（这台 Mac 上的）有「共享…」，正共享着的底下多一行给了谁（RemoteShareStrip）；别人共享给这台 Mac 的说是哪台机器的、到什么时候，有「不再显示」
private struct RemoteSessionLine: View {
    @Environment(AppModel.self) private var model
    let session: RemoteSession
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            line
            if let review = model.remoteReview(session) {
                // 和名字那一列对齐（状态点 8 + 间距 10）
                RemoteReviewStrip(session: session, review: review).padding(.leading, 18).padding(.bottom, 4)
            }
            if !session.shares.isEmpty { RemoteShareStrip(session: session).padding(.leading, 18).padding(.bottom, 4) }
        }
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder
    private var line: some View {
        let detail = [session.shared.map { Texts.sharedDetail(session, $0, now: now) }, nonEmpty(Texts.remoteDetail(session, now: now, usd: model.remoteUSD(session)))]
            .compactMap { $0 }.joined(separator: " · ")
        let canEnd = model.canEndRemote(session)
        // 这个会话在这里已经接着（开着它的终端、还没断开）：右边是「切换」，不再接一次
        let open = model.remoteTerminal(for: session).flatMap { $0.hasEnded ? nil : $0 }
        HStack(spacing: 10) {
            Group {
                switch session.state {
                case .ok: Circle().fill(.green)
                case .busy: Circle().strokeBorder(.orange, lineWidth: 1.5)
                default: Circle().strokeBorder(.secondary, lineWidth: 1.5)
                }
            }
            .frame(width: 8, height: 8)
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(Texts.remoteName(session)).fontWeight(.medium).lineLimit(1)
                    // 起了别名的：后面再写是哪个程序、哪个账号
                    if session.alias != nil, let title = nonEmpty(Texts.remoteTitle(session)) { Text(title).foregroundStyle(.secondary).lineLimit(1) }
                    if let team = session.team { RemoteTeamTag(id: team) }
                    if session.access == .view { Tag(text: "只看", systemImage: "eye") }
                    if let tag = session.swarm { SwarmTags(tag: tag, turn: session.turn) }
                    if open?.isRunning == true { Tag(text: "已接入", color: .green) }
                }
                if let topic = session.topic {
                    Text(topic).lineLimit(1).truncationMode(.tail)
                }
                if !detail.isEmpty {
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle).monospacedDigit()
                }
            }
            .help([session.topic, nonEmpty(detail)].compactMap { $0 }.joined(separator: "\n"))
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                // 「共享…」「结束…」放在左边：各行最右边那一列都是「接入」/「只看」，上下对得齐
                // 最左边的一个只占它自己的宽度（SectionAction 和 RowAction 一个样子）：一行有三个按钮时名字还写得下
                if model.canShareRemote(session) {
                    SectionAction(Texts.shareMenu, systemImage: "person.2") { model.openRemoteShare(session) }
                        .help("把这个会话共享给 Team 里的设备，或者给 Team 外面的人一个只能看的链接")
                }
                if session.shared != nil {
                    RowAction(Texts.shareHide, systemImage: "eye.slash") { model.hideSharedSession(session) }
                        .disabled(model.remoteBusy)
                        .help("从这台 Mac 上去掉这个会话：对方那边不再共享给你，要再看得请对方重新共享")
                }
                if canEnd {
                    RowAction("结束…", systemImage: "stop.circle") { model.endRemote(session) }
                        .disabled(model.remoteBusy)
                        .help("结束这个会话：相当于关闭它的终端，其中的程序会退出（会先确认）")
                }
                if let open {
                    // 换一种接法（只看 / 操作）是断开原来的再接一次：放在右键里，那台机器只让看的没有这一项
                    RowAction("切换", systemImage: "arrow.right.circle") { model.showRemoteTerminal(open) }
                        .help(session.access == .view ? "已接入：切换到它的终端" : "已接入：切换到它的终端（右键可改为\(open.readOnly ? "操作" : "只看")）")
                        .contextMenu {
                            Button("切换到它的终端") { model.showRemoteTerminal(open) }
                            if session.access != .view {
                                Button(open.readOnly ? "改成可以操作（重新接入）" : "改成只看（重新接入）") {
                                    model.attachRemote(session, readOnly: !open.readOnly)
                                }
                            }
                        }
                } else if let note = Texts.remoteStateNote(session) {
                    Text(note).foregroundStyle(.secondary)
                } else if session.access == .view {
                    RowAction("只看", systemImage: "eye") { model.attachRemote(session, readOnly: true) }
                        .help("在这里打开一个终端看这个会话：那台机器只让看，不能操作")
                } else {
                    RowAction("接入", systemImage: "terminal") { model.attachRemote(session, readOnly: false) }
                        .help("在这里打开一个终端，查看和操作这个会话（右键可选择只看）")
                        .contextMenu {
                            Button("接入") { model.attachRemote(session, readOnly: false) }
                            Button("只看，不操作") { model.attachRemote(session, readOnly: true) }
                        }
                }
            }
            // 窄了截左边的名字，不压右边的按钮：各行的按钮照样上下对齐
            .fixedSize(horizontal: true, vertical: false)
        }
        .font(.callout)
        .frame(minHeight: 34)
    }
}

/// 评审等着定的意见（`remote list --json` 的会话的 `review`，PROTOCOL 9.1；Codex、Antigravity 的会话，这台 Mac 能操作的才有）：一行说几条、等着定交不交给谁，
/// 后面接第一条（放不下的截掉，鼠标指着看列出来的几条），右边「交给 ChatGPT」「不交」（`cca remote review`：定的是列出来的这几条，交的等会话的模型接着做时带去）。
/// 会话那一行底下、接着它的终端上面各一行；不画框、不上色，和别的说明一样是一行字
struct RemoteReviewStrip: View {
    @Environment(AppModel.self) private var model
    let session: RemoteSession
    let review: RemoteReview

    var body: some View {
        let busy = model.remoteReviewPending.contains(session.id)
        HStack(spacing: 10) {
            Image(systemName: "text.bubble")
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Self.line(review)
                .lineLimit(1)
                .truncationMode(.tail)
                .help(Texts.reviewWaitingHelp(review))
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                RowAction(Texts.reviewPass(review.to), systemImage: "paperplane") { model.decideRemoteReview(session, send: true) }
                    .help(Texts.reviewPassHelp(review.to))
                RowAction(Texts.reviewDecline, systemImage: "xmark.circle") { model.decideRemoteReview(session, send: false) }
                    .help(Texts.reviewDeclineHelp(review.to))
            }
            .disabled(busy)
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
    }

    /// 「评审有 3 条意见等着定交不交给 ChatGPT：第一条」，第一条的字淡一些（全屏时浮着的那一排也用它）
    static func line(_ r: RemoteReview) -> Text {
        let first = Text(r.firstText.map { "：" + $0 } ?? "").foregroundStyle(.secondary)
        return Text("\(Texts.reviewWaiting(r.count, to: r.to))\(first)")
    }
}

/// 配对过的一台机器：名字、什么时候配的、它能对这台 Mac 的会话做什么（能改）、取消配对。
/// 显示配对码的那两个按钮：只用得了一台中转服务器时就是一个按钮；有好几台（在几个 Team 里）时点开选在哪台上配对——
/// 配对记在哪个 Team 的服务器上，对方经它看得到的就是那个 Team 的账号的会话。
private struct PairAction: View {
    let title: String
    let systemImage: String
    let hubs: [RemoteHub]
    let action: (RemoteHub?) -> Void

    var body: some View {
        if hubs.count > 1 {
            Menu {
                ForEach(hubs) { hub in
                    Button("在\(hub.name)上") { action(hub) }
                }
            } label: {
                Label(title, systemImage: systemImage)
            }
            .glassButton(prominent: false)
            .controlSize(.regular)
            .fixedSize()
        } else {
            SectionAction(title, systemImage: systemImage) { action(nil) }
        }
    }
}

private struct RemotePeerLine: View {
    @Environment(AppModel.self) private var model
    let peer: RemotePeer
    let now: Double
    let unpair: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            line
            if model.remoteLaunchOffered(peer) { launchRow }
            if model.remoteManageOffered(peer) { manageRow }
        }
    }

    private var line: some View {
        MachineLine(name: nonEmpty(peer.name) ?? peer.short, detail: Texts.remotePeerDetail(peer, now: now)) {
            if peer.web { Tag(text: "手机", color: .secondary) }
            if let team = peer.team { RemoteTeamTag(id: team) }
            if peer.state == .gone { Tag(text: "对方已经取消配对", color: .orange) }
        } trailing: {
            Text("它接入这台 Mac 时").font(.caption).foregroundStyle(.secondary)
            Picker("它接入这台 Mac 时", selection: Binding(get: { peer.incoming }, set: { model.setRemoteAccess(peer, $0) })) {
                ForEach([RemoteAccess.control, .view, .none], id: \.self) { a in
                    Text(Texts.remoteAccess(a)).tag(a)
                }
                if !peer.incoming.isKnown { Text(peer.incoming.rawValue).tag(peer.incoming) }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .fixedSize()
            .disabled(model.remoteBusy)
            .help("查看和操作：它可以接入这台 Mac 上的会话并操作\(peer.web && model.resumeAvailable ? "，也能续接以前的会话" : "")；只看：只能查看；禁止接入：它无法接入（这台 Mac 仍可以接入它的会话）")
            RowAction("取消配对…", systemImage: "xmark.circle", action: unpair)
                .disabled(model.remoteBusy)
                .help("取消和这台机器的配对：两边都不能再接入对方的会话")
        }
    }

    /// 能不能用「远程启动」里的模板在这台 Mac 上新建会话（手机，cca 够新时配对过的电脑也有；打开时 cca 先问一句）。它得能看和操作这台 Mac 的会话：
    /// 不然开关停用、说原因
    private var launchRow: some View {
        let blocked = model.remoteLaunchBlocked(peer)
        return HStack(spacing: 8) {
            Toggle("允许远程启动", isOn: Binding(get: { peer.launch }, set: { model.setRemoteLaunch(peer, $0) }))
                .neutralSwitch()
                .controlSize(.mini)
                .disabled(model.remoteBusy || blocked != nil)
            Text(blocked ?? (peer.launch ? "它能用「远程启动」里的模板在这台 Mac 上新建会话" : "打开后它能用「远程启动」里的模板在这台 Mac 上新建会话"))
                .font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail)
        }
        .font(.callout)
        .padding(.leading, 30)   // 和机器的名字对齐（图标 20 + 间距 10）
        .help(blocked ?? "打开以后，它能选择一个模板在这台 Mac 上新建会话，再接入它：参数都按模板，\(model.remoteDirsAvailable ? "项目（授权目录中的）和账号" : "账号")由它选择")
    }

    /// 能不能在手机上管理这台 Mac（只有手机；打开时 cca 先问一句）。它得能看和操作这台 Mac 的会话：不然开关停用、说原因
    private var manageRow: some View {
        let blocked = model.remoteManageBlocked(peer)
        return HStack(spacing: 8) {
            Toggle("允许远程管理", isOn: Binding(get: { peer.manage }, set: { model.setRemoteManage(peer, $0) }))
                .neutralSwitch()
                .controlSize(.mini)
                .disabled(model.remoteBusy || blocked != nil)
            Text(blocked ?? (peer.manage ? "它能在手机上让这台 Mac 查用量、统计折合金额、改别名和顺序、重置额度、换代理中转" : "打开后它能在手机上让这台 Mac 查用量、统计折合金额、改别名和顺序、重置额度、换代理中转"))
                .font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail)
        }
        .font(.callout)
        .padding(.leading, 30)   // 和机器的名字对齐（图标 20 + 间距 10）
        .help(blocked ?? "打开以后，它能在手机上让这台 Mac 马上查一次用量、统计折合金额、开关远程会话和状态栏里的本次金额、改账号的别名（也能改回 Team 给的）和顺序、重置 ChatGPT 账号的额度（每次重置都先在手机上问）、换 Team 的代理中转和给它测速（要重载路由器的不在手机上做）")
    }
}

// MARK: 远程启动

/// 「远程启动」（PROTOCOL 9.4）：手机用这台 Mac 上的模板新建会话。模板写好用哪个工具、带哪些参数，手机挑一个模板、一个项目（授权目录里的）、
/// 一个账号（这台 Mac 上这个工具的）起（可以带一句开场白）；哪台手机能用在「已配对的机器」里开。只有 cca 有远程启动（`hello.remote_launch`）
/// 时才有这一节，cca 有 `hello.remote_dirs` 时才有授权目录。
private struct RemoteLaunchSection: View {
    @Environment(AppModel.self) private var model
    /// 要删掉的那个模板（等确认）
    private let deleting = State<RemoteTemplate?>(initialValue: nil)

    var body: some View {
        let snap = model.remoteTemplates
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("远程启动") {
                if model.remoteTemplatesLoading, snap.doc != nil { ProgressView().controlSize(.small) }
                SectionAction("新建模板…", systemImage: "plus") { model.editRemoteTemplate() }
                    .disabled(model.remoteBusy)
                    .help("设定用哪个工具、带哪些参数启动会话：允许远程启动的已配对设备可以选择\(model.remoteDirsAvailable ? "一个模板、一个项目" : "一个模板")和这台 Mac 上的一个账号，在这台 Mac 上新建会话")
            }
            VStack(alignment: .leading, spacing: 9) {
                if let running = model.remoteLauncherRunning { launcher(running) }
                if let e = snap.error {
                    Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: "无法获取模板", message: e) {
                        Button("重试") { model.refreshRemoteTemplates() }
                            .buttonStyle(.borderedProminent).disabled(model.remoteTemplatesLoading)
                    }
                }
                if let doc = snap.doc {
                    if doc.templates.isEmpty {
                        Text("还没有模板。").font(.callout).foregroundStyle(.secondary)
                    } else {
                        ForEach(doc.templates) { t in
                            RemoteTemplateLine(template: t) { deleting.wrappedValue = t }
                        }
                    }
                } else if model.remoteTemplatesLoading {
                    ProgressView().controlSize(.small)
                }
                if model.remoteDirsAvailable, snap.doc != nil { dirs }
                Text(note)
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 4)
        }
        .confirmationDialog(deleting.wrappedValue.map { "删除模板「\($0.name)」？" } ?? "",
                            isPresented: Binding(get: { deleting.wrappedValue != nil }, set: { if !$0 { deleting.wrappedValue = nil } }),
                            titleVisibility: .visible) {
            Button("删除", role: .destructive) {
                if let t = deleting.wrappedValue { model.removeRemoteTemplate(t) }
                deleting.wrappedValue = nil
            }
            Button("取消", role: .cancel) { deleting.wrappedValue = nil }
        } message: {
            Text("配对的设备上就看不到它了；已经用它起的会话照常运行。")
        }
    }

    /// 授权目录：没写文件夹的模板，对方启动时从它们里面选一个项目。只能在这台 Mac 上加、去掉
    private var dirs: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 8) {
                Text("授权目录").font(.callout.weight(.semibold))
                Spacer(minLength: 8)
                RowAction("添加…", systemImage: "folder.badge.plus") { model.addRemoteDir() }
                    .disabled(model.remoteBusy)
                    .help("添加一个授权目录，例如存放项目的文件夹：允许远程启动的设备可以在它和它里面的文件夹中启动会话")
            }
            if model.remoteDirs.isEmpty {
                Text("还没有授权目录。对方启动会话时从授权目录中选择一个项目，请先添加一个，例如存放项目的文件夹。")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } else {
                ForEach(model.remoteDirs) { d in RemoteDirLine(dir: d) }
            }
        }
        .padding(.top, 6)
    }

    private var note: String {
        let who = model.remoteLaunchMachinesAvailable ? "一台手机或电脑" : "一台手机"
        let picks = model.remoteDirsAvailable ? "一个模板、授权目录中的一个项目" : "一个模板"
        let set = model.remoteDirsAvailable ? "参数按模板设置" : "文件夹、参数都按模板设置"
        return "在「已配对的机器」中为\(who)打开「允许远程启动」后，它就能选择\(picks)和这台 Mac 上这个工具的一个账号，在这台 Mac 上新建会话并接入：\(set)，对方无法修改，只能附带一句开场白。"
            + "模板不分 Team：通过哪个 Team 配对的设备都能看到，启动时可选的账号是会话经它那个 Team 的服务器中转的。"
    }

    /// 等配对的设备来起会话的后台进程在不在跑（有允许远程启动的手机、电脑时才说）
    private func launcher(_ running: Bool) -> some View {
        Label {
            Text(running ? "远程启动的后台进程在运行：允许远程启动的配对的设备现在就能新建会话"
                 : "远程启动的后台进程未运行，暂时无法新建会话（刚打开时需要等几秒；可在终端运行 cca remote launcher 查看状态）")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: running ? "checkmark.circle" : "exclamationmark.triangle")
                .foregroundStyle(running ? Color.green : Color.orange)
        }
        .font(.callout)
    }
}

/// 一个授权目录：路径，不在了时标出来。右边「移除」（只是不再授权，文件夹不动）
private struct RemoteDirLine: View {
    @Environment(AppModel.self) private var model
    let dir: RemoteDir

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "folder").foregroundStyle(.secondary).frame(width: 20)
                .accessibilityHidden(true)
            Text(model.displayPath(dir.path)).lineLimit(1).truncationMode(.middle).help(dir.path)
            if !dir.exists { Tag(text: "文件夹不存在", color: .orange) }
            Spacer(minLength: 8)
            RowAction("移除", systemImage: "minus.circle") { model.removeRemoteDir(dir) }
                .disabled(model.remoteBusy)
                .help("不再授权这个目录：对方不能再在它里面启动会话。文件夹本身不受影响，已经启动的会话照常运行")
        }
        .font(.callout)
        .frame(minHeight: 28)
        .accessibilityElement(children: .contain)
    }
}

/// 一个模板：名字、工具，用不了时标出原因；第二行是文件夹（启动时选的说一声）、参数。右边「修改…」「删除…」
private struct RemoteTemplateLine: View {
    @Environment(AppModel.self) private var model
    let template: RemoteTemplate
    let remove: () -> Void

    var body: some View {
        let t = template
        let detail = Texts.remoteTemplateDetail(t, dir: t.dir.isEmpty ? Texts.templateAnyDir : model.displayPath(t.dir),
                                                swarm: t.swarm.map(model.remoteTemplateSwarmText))
        HStack(spacing: 10) {
            Image(systemName: "doc.text").foregroundStyle(.secondary).frame(width: 20)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(nonEmpty(t.name) ?? t.id).fontWeight(.medium).lineLimit(1)
                    if let tool = t.tool { Tag(text: Texts.cliProduct(tool)) }
                    if let p = t.problem {
                        Tag(text: Texts.remoteTemplateProblem(p), color: .orange).help(Texts.remoteTemplateProblemHelp(p))
                    }
                }
                if !detail.isEmpty {
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                }
            }
            .help(detail)
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                RowAction("修改…", systemImage: "pencil") { model.editRemoteTemplate(t) }
                    .disabled(model.remoteBusy)
                    .help("改这个模板的名字、工具、文件夹、参数")
                RowAction("删除…", systemImage: "trash") { remove() }
                    .disabled(model.remoteBusy)
                    .help("删除这个模板：已配对的设备将不再看到它")
            }
        }
        .font(.callout)
        .frame(minHeight: 34)
        .accessibilityElement(children: .contain)
    }
}

/// 新建、修改一个模板（弹层）：名字、工具、在哪个文件夹（平常是启动时再选）、参数（账号在起会话时挑）。存的时候 cca 校验，不行的原因写在下面，接着改。
struct RemoteTemplateSheet: View {
    @Environment(AppModel.self) private var model
    let draft: RemoteTemplateDraft

    var body: some View {
        let d = draft
        let tools = model.remoteTemplateTools
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text(d.original == nil ? "新建模板" : "修改模板").font(.title3.weight(.semibold))
                Text("在「已配对的机器」中允许远程启动的设备可以选择这个模板，在这台 Mac 上新建会话：\(model.remoteDirsAvailable ? "" : "文件夹、")\(model.remoteTemplateChoices(d.tool) == nil ? "参数都" : "模型、参数这些都")按这里的设置，对方无法修改；账号由对方启动时从这台 Mac 上这个工具的账号中选择。")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            field("名字") {
                TextField("", text: Binding(get: { d.name }, set: { d.name = $0 }), prompt: Text("挑模板时看到的，比如「修 bug」"))
                    .textFieldStyle(.roundedBorder)
            }
            if tools.count > 1 {
                field("工具", note: toolNote) {
                    Picker("工具", selection: Binding(get: { d.tool }, set: { model.setRemoteTemplateTool(d, $0) })) {
                        ForEach(tools, id: \.self) { t in Text(Texts.cliProduct(t)).tag(t) }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                    .fixedSize()
                }
            } else if let note = toolNote {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            field("文件夹", note: folderNote) {
                VStack(alignment: .leading, spacing: 8) {
                    if model.remoteDirsAvailable {
                        Picker("文件夹", selection: Binding(get: { d.fixed }, set: { d.fixed = $0 })) {
                            Text(Texts.templateAnyDir).tag(false)
                            Text("固定一个文件夹").tag(true)
                        }
                        .labelsHidden()
                        .pickerStyle(.segmented)
                        .fixedSize()
                    }
                    if d.fixed {
                        HStack(spacing: 10) {
                            Text(d.dir.isEmpty ? "未选择" : model.displayPath(d.dir))
                                .foregroundStyle(d.dir.isEmpty ? Color.secondary : Color.primary)
                                .lineLimit(1).truncationMode(.middle)
                                .help(d.dir)
                            Spacer(minLength: 8)
                            Button("选择…") { model.chooseRemoteTemplateDirectory(d) }
                        }
                    } else if model.remoteDirs.isEmpty {
                        HStack(spacing: 10) {
                            Text("还没有授权目录").foregroundStyle(.secondary)
                            Spacer(minLength: 8)
                            Button("添加授权目录…") { model.addRemoteDir() }.disabled(model.remoteBusy)
                        }
                    }
                }
            }
            if let c = model.remoteTemplateChoices(d.tool) { knobs(d, c) }
            field("参数", note: "与终端中的写法相同：用空格分隔，含空格的用引号括起来，例如 --append-system-prompt '说中文'。没有可留空") {
                TextField("", text: Binding(get: { d.args }, set: { d.args = $0 }), axis: .vertical)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.body, design: .monospaced))
                    .lineLimit(1...4)
            }
            if model.remoteTemplateSwarmOffered(d.tool) { swarm(d) }
            if let e = d.error {
                Label(e, systemImage: "exclamationmark.circle.fill")
                    .font(.callout)
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            HStack {
                if d.saving { ProgressView().controlSize(.small) }
                Spacer()
                Button("取消") { model.dismissSheet() }
                    .keyboardShortcut(.cancelAction)
                Button("保存") { model.saveRemoteTemplate(d) }
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
                    .disabled(!d.canSave)
            }
        }
        .padding(22)
        .frame(width: 520)
    }

    /// 另外设的模型、思考强度、快速模式（cca 给了这个工具的 `choices` 时才有，PROTOCOL 9.4）：不设的照工具自己的（账号的设置、工具的默认）
    @ViewBuilder
    private func knobs(_ d: RemoteTemplateDraft, _ c: RemoteTemplateChoices) -> some View {
        let product = Texts.cliProduct(d.tool)
        field("模型", note: "留空就用 \(product) 自己的设置。右边列的是常用的，也可以填 \(product) 里 /model 列出的其他名字") {
            HStack(spacing: 6) {
                TextField("", text: Binding(get: { d.model }, set: { d.model = $0 }), prompt: Text("默认"))
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.body, design: .monospaced))
                Menu {
                    ForEach(c.models, id: \.self) { m in Button(m) { d.model = m } }
                    if !d.model.isEmpty {
                        Divider()
                        Button("用默认的") { d.model = "" }
                    }
                } label: {
                    Image(systemName: "chevron.down").font(.system(size: 10, weight: .bold)).frame(width: 22, height: 22)
                        .contentShape(Rectangle())
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .menuIndicator(.hidden)
                .fixedSize()
                .help("常用的模型")
                .accessibilityLabel("常用的模型")
            }
        }
        field("思考强度") {
            Picker("思考强度", selection: Binding(get: { d.effort }, set: { d.effort = $0 })) {
                Text("默认").tag(String?.none)
                ForEach(c.efforts, id: \.self) { e in Text(e).tag(Optional(e)) }
            }
            .labelsHidden()
            .pickerStyle(.segmented)
            .fixedSize()
        }
        if c.fast {
            field("快速模式", note: "开启后回复更快，用量也更多") {
                Picker("快速模式", selection: Binding(get: { d.fast }, set: { d.fast = $0 })) {
                    Text("默认").tag(Bool?.none)
                    Text("开").tag(Bool?.some(true))
                    Text("关").tag(Bool?.some(false))
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .fixedSize()
            }
        } else {
            Text("\(product) 没有快速模式").font(.caption).foregroundStyle(.secondary)
        }
    }

    /// 「协作」（要 `hello.swarm`、工具是 Claude Code 或 Codex，PROTOCOL 9.4）：起的会话当领队，队员只能用这里圈的账号（后面写着现在怎么样）、
    /// 同时最多几个。圈账号、存模板就算同意了：起的时候不再问
    @ViewBuilder
    private func swarm(_ d: RemoteTemplateDraft) -> some View {
        let now = Date().timeIntervalSince1970
        field("协作", note: d.swarm
              ? "起的会话当领队：它把任务拆开，只能用这里圈的账号开队员（每个队员是那个账号自己的会话，在各自的 git worktree 和分支里改文件，跑命令要等你接入它的会话确认）。对方挑的领队的账号这一次不当队员"
              : nil) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 12) {
                    Toggle("起的会话当领队，用几个账号一起做", isOn: Binding(get: { d.swarm }, set: { d.swarm = $0 }))
                        .toggleStyle(.checkbox)
                    Spacer(minLength: 8)
                    if d.swarm {
                        Stepper(value: Binding(get: { d.swarmMax }, set: { d.swarmMax = $0 }), in: 1...SwarmDraft.maxLimit) {
                            Text("同时最多 \(d.swarmMax) 个队员").monospacedDigit()
                        }
                        .fixedSize()
                    }
                }
                if d.swarm {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 5) {
                            ForEach(model.swarmAccounts) { a in
                                Toggle(isOn: Binding(get: { d.isAllowed(a) }, set: { d.setAllowed(a, $0) })) {
                                    HStack(spacing: 8) {
                                        Text("\(Texts.product(a.tool))：\(a.displayName)").lineLimit(1)
                                        Text(model.accountNote(a, now: now)).foregroundStyle(.secondary).lineLimit(1)
                                    }
                                }
                                .toggleStyle(.checkbox)
                                .disabled(SwarmDraft.spec(a) == nil)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(minHeight: 110, maxHeight: 160)   // 弹层挤的时候也留出四五行
                }
            }
        }
    }

    /// 文件夹下面那一句：固定的对方换不了；启动时选的，能选的是授权目录里的（cca 是旧版时只能固定，不用说）
    private var folderNote: String? {
        guard model.remoteDirsAvailable else { return nil }
        if draft.fixed { return "每次都在这个文件夹中启动，对方不能更换" }
        let dirs = model.remoteDirs.map { model.displayPath($0.path) }
        return dirs.isEmpty ? "对方启动时从授权目录中选择一个项目。请先添加一个授权目录，例如存放项目的文件夹"
            : "对方启动时从授权目录中选择一个项目。现在的授权目录：\(dirs.joined(separator: "、"))"
    }

    /// 工具下面那一句：这个工具还没有账号时，模板存得了、用不了（起会话时没有账号可挑）
    private var toolNote: String? {
        let d = draft
        return model.accounts(d.tool).isEmpty ? "还没有 \(Texts.product(d.tool)) 账号：先添加一个，这个模板才能用" : nil
    }

    private func field<Content: View>(_ label: String, note: String? = nil, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(label).font(.callout.weight(.medium))
            content()
            if let note {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 在配对过的另一台机器上新建会话（弹层，PROTOCOL 9.5）：挑那台机器上的一个模板（参数是那台机器写好的，这里改不了）、模板没写文件夹时
/// 它的授权目录里的一个项目、那台机器上这个工具的一个账号（那台机器上的 cca 是旧版时模板带着账号，不用挑），那台机器上选好了由谁评审的可以打开并行评审，能带开场白的可以写一句。起好了在这一页里开一个终端
/// 接入它；起不成的原因（cca 说的）写在下面，可以再起。
struct RemoteLaunchSheet: View {
    @Environment(AppModel.self) private var model
    let draft: RemoteLaunchDraft

    var body: some View {
        let d = draft
        let l = d.launcher
        let machine = nonEmpty(l.machine) ?? "另一台机器"
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text("在「\(machine)」上新建会话").font(.title3.weight(.semibold))
                Text(l.accounts == nil ? "选择那台机器上的一个模板：账号、文件夹、参数都按模板设置（在那台机器上修改），启动后在这里接入。"
                     : l.templates.contains(where: \.pick) ? "选择那台机器上的一个模板、一个项目和一个账号：参数按模板设置（在那台机器上修改），启动后在这里接入。"
                     : "选择那台机器上的一个模板和一个账号：文件夹、参数都按模板设置（在那台机器上修改），启动后在这里接入。")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Picker("模板", selection: Binding(get: { d.template }, set: { model.chooseRemoteTemplate(d, $0) })) {
                ForEach(l.templates) { t in
                    templateLabel(t).tag(Optional(t.id))
                }
            }
            .labelsHidden()
            .pickerStyle(.radioGroup)
            .disabled(d.starting)
            if l.more > 0 {
                Text("那台机器上还有 \(l.more) 个模板没列出来（说明里放不下）").font(.caption).foregroundStyle(.secondary)
            }
            if d.picksProject { projectPicker(d) }
            if d.chosen != nil, let list = d.choices { accountPicker(d, list) }
            if let t = d.chosen, let by = d.reviewer {
                ReviewToggle(on: Binding(get: { d.review }, set: { d.review = $0 }),
                             note: Texts.reviewLaunchNote(by, lead: t.swarm != nil))
                    .disabled(d.starting)
            }
            if let t = d.chosen {
                if t.line {
                    VStack(alignment: .leading, spacing: 5) {
                        Text("开场白").font(.callout.weight(.medium))
                        TextField("", text: Binding(get: { d.line }, set: { d.line = $0 }), prompt: Text("可以不写，比如「先跑一遍测试」"))
                            .textFieldStyle(.roundedBorder)
                            .disabled(d.starting)
                        Text("填写后，会话启动时会作为第一句话发给\(t.tool.map(Texts.cliProduct) ?? "它")。")
                            .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                } else {
                    Text("这个模板不能带开场白（参数里已经有一句话了）。").font(.caption).foregroundStyle(.secondary)
                }
            }
            if !l.online {
                Label(Texts.launcherDown(machine, l.state), systemImage: "exclamationmark.triangle")
                    .font(.callout).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
            }
            if let e = d.error {
                Label(e, systemImage: "exclamationmark.circle.fill")
                    .font(.callout)
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            HStack(spacing: 10) {
                if d.starting {
                    ProgressView().controlSize(.small)
                    Text("正在「\(machine)」上启动会话…").font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                Button(d.starting ? "关闭" : "取消") { model.dismissSheet() }
                    .keyboardShortcut(.cancelAction)
                    .help(d.starting ? "会话会继续启动：启动后在「远程会话」页接入，启动失败会弹出提示" : "")
                Button("新建会话") { model.startRemoteLaunch(d) }
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
                    .disabled(!d.canStart)
            }
        }
        .padding(22)
        .frame(width: 520)
    }

    /// 选项目：那台机器的授权目录里的文件夹，最近用过的在前，多的能找。要问那台机器（几秒钟），问不到时说原因、能再问
    private func projectPicker(_ d: RemoteLaunchDraft) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Text("项目").font(.callout.weight(.medium))
                Spacer(minLength: 8)
                if d.projectsLoading {
                    ProgressView().controlSize(.small)
                } else if d.projects != nil || d.projectsError != nil {
                    RowAction("刷新", systemImage: "arrow.clockwise") { model.loadRemoteProjects(d) }
                        .disabled(d.starting)
                        .help("重新读取那台机器上能选的项目")
                }
            }
            if let p = d.projects {
                if p.dirs.count > 8 {
                    TextField("", text: Binding(get: { d.projectFilter }, set: { d.projectFilter = $0 }), prompt: Text("按名字查找"))
                        .textFieldStyle(.roundedBorder)
                }
                projectList(d, p)
                Text(d.project.map { "在 \($0) 中启动" } ?? "请选择一个项目")
                    .font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                if let note = Texts.projectsNote(p) {
                    Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            } else if d.projectsLoading {
                Text("正在读取那台机器上的项目…").font(.callout).foregroundStyle(.secondary)
            }
            if let e = d.projectsError {
                Label(e, systemImage: "exclamationmark.triangle")
                    .font(.callout).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
    }

    private func projectList(_ d: RemoteLaunchDraft, _ p: RemoteProjectsDoc) -> some View {
        let groups = p.groups(filter: d.projectFilter)
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if groups.isEmpty {
                    Text("没有名字里带「\(d.projectFilter)」的项目").font(.callout).foregroundStyle(.secondary).padding(8)
                }
                ForEach(groups) { g in
                    Text(Texts.projectGroup(g))
                        .font(.caption.weight(.medium)).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                        .padding(.horizontal, 8).padding(.top, g.id == groups.first?.id ? 4 : 10).padding(.bottom, 2)
                    ForEach(g.dirs, id: \.self) { dir in projectRow(d, dir, in: g.root) }
                }
            }
            .padding(.vertical, 2)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(height: min(CGFloat(p.dirs.count + groups.count) * 26 + 12, 190))
        .background(.quaternary.opacity(0.35), in: .rect(cornerRadius: 8))
        .disabled(d.starting)
    }

    private func projectRow(_ d: RemoteLaunchDraft, _ dir: String, in root: String?) -> some View {
        let row = Texts.projectRow(dir, in: root)
        let on = d.project == dir
        return Button { d.project = dir } label: {
            HStack(spacing: 8) {
                Image(systemName: on ? "checkmark.circle.fill" : "folder")
                    .foregroundStyle(on ? Color.accentColor : Color.secondary).frame(width: 18)
                Text(row.name).lineLimit(1).truncationMode(.middle).layoutPriority(1)   // 放不下时先截短右边的路径
                Spacer(minLength: 8)
                if let note = row.note {
                    Text(note).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                }
            }
            .font(.callout)
            .padding(.horizontal, 8)
            .frame(height: 24)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(dir)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// 选账号：模板的那个工具在那台机器上的账号（名字是这台 Mac 上的，这台 Mac 上没有的是那台机器说的）
    private func accountPicker(_ d: RemoteLaunchDraft, _ list: [RemotePeerAccount]) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text("账号").font(.callout.weight(.medium))
            if list.isEmpty {
                Text("那台机器上没有能用这个模板启动会话的账号（这个工具的账号都不经这个 Team 的服务器）")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } else {
                Picker("账号", selection: Binding(get: { d.account }, set: { d.account = $0 })) {
                    if d.account == nil { Text("选一个账号").tag(String?.none) }
                    ForEach(list) { a in Text(Texts.remotePeerAccount(a)).tag(Optional(a.id)) }
                }
                .labelsHidden()
                .pickerStyle(.menu)
                .fixedSize()
                .disabled(d.starting)
            }
        }
    }

    /// 一个模板：名字、工具；第二行是文件夹、参数（那台机器上的 cca 是旧版时前面还有模板的账号）
    private func templateLabel(_ t: RemotePeerTemplate) -> some View {
        let detail = Texts.remotePeerTemplateDetail(t, withAccount: draft.launcher.accounts == nil)
        return VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                Text(nonEmpty(t.name) ?? t.id).fontWeight(.medium).lineLimit(1)
                if let tool = t.tool { Tag(text: Texts.cliProduct(tool)) }
            }
            if !detail.isEmpty {
                Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
        }
        .padding(.vertical, 3)
        .help(detail)
    }
}

// MARK: 终端

/// 显示一个终端时的这一页：上面一行是哪个会话、在哪台机器，右边「全屏」「断开」（断开并关掉这一个，别的照样接着）；下面整块是终端。
/// 会话自己结束、连接断了时终端留着（看得到最后的输出），上面说一句怎么了，可以重新接入或者关掉它。
/// 终端那一块铺到详情这一栏的左、右、下三边（不画圆角、不留外面那一圈：一块黑底的卡片四周再留一圈窗口的底色，看着像白边），只有上面那一行留着页边；
/// 全屏显示只是把上面那一行收起来，终端那一块的样子不变；结束了、断了的那一句换成浮在终端上面的一排玻璃（`fullScreenNotice`）。
/// 终端的视图一直在同一个位置上（前面那一块是可有可无的一项），全屏进出时不重建、不断开、键盘焦点还在它上面
private struct RemoteTerminalPane: View {
    @Environment(AppModel.self) private var model
    let terminal: RemoteTerminal

    var body: some View {
        let full = model.remoteFullScreenShown
        VStack(alignment: .leading, spacing: 0) {
            if !full {
                VStack(alignment: .leading, spacing: 12) {
                    header
                    ended
                    if let s = liveSession, let r = model.remoteReview(s) { RemoteReviewStrip(session: s, review: r) }
                    if let s = liveSession, !s.shares.isEmpty { RemoteShareStrip(session: s) }
                }
                .padding(.horizontal, 20).padding(.top, 16).padding(.bottom, 12)
            }
            TerminalHost(terminal: terminal)
                .padding(8)
                // 黑底只铺到这一栏的边上：`background(Color)` 默认铺进安全区，贴着侧栏时会铺到侧栏底下，侧栏的玻璃跟着发灰
                .background { Color(nsColor: TerminalSurface.background) }
                .accessibilityLabel("终端：" + Texts.remoteName(model.remoteSessionNow(terminal)))
                // 浮在终端上面，不挤占它：出现、消失时终端的行数不变。
                // 浮着的提示：接着的时候浮在终端这一块的顶上（不压着最下面的输入框、上面的标签和标题），和终端一样照深色画；全屏时顶上有那一排
                // （评审的意见等着定）就接在它下面，不叠在一起。断开了的照常在详情那一栏底下（ToastHost.overTerminal）
                .overlay(alignment: .top) {
                    VStack(spacing: 0) {
                        if full { fullScreenNotice }
                        if ToastHost.overTerminal(model) { ToastHost(edge: .top).environment(\.colorScheme, .dark) }
                    }
                }
        }
        // 点了「全屏」「退出全屏」的按钮以后键盘焦点放回终端，接着打字
        .onChange(of: full) { _, _ in
            DispatchQueue.main.async { (terminal.surface as? TerminalSurface)?.focus() }
        }
    }

    private var place: String { model.remotePlace(terminal) }

    /// 接着的这个会话在最近一次查到的列表里的样子（评审等着定的意见只认它的：接入时记下的那一份早就过时了）；终端断开了的不给
    private var liveSession: RemoteSession? {
        terminal.hasEnded ? nil : model.remote.doc?.session(terminal.session.id)
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 12) {
            RemoteTerminalDot(status: terminal.status)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    let s = model.remoteSessionNow(terminal)
                    Text(Texts.remoteName(s)).font(.title3.weight(.semibold)).lineLimit(1)
                    // 起了别名的：后面再写是哪个程序、哪个账号
                    if s.alias != nil, let title = nonEmpty(Texts.remoteTitle(s)) { Text(title).foregroundStyle(.secondary).lineLimit(1) }
                    if terminal.readOnly { Tag(text: "只看", systemImage: "eye") }
                }
                Text(place).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                // 「显示」菜单里开着「显示拖动统计」时：上一次触控板上下滑的几个数（DragPace）
                if DragPace.shared.showStats {
                    let drag = DragPace.shared.last?.text ?? DragStats.noneYet
                    Text(drag).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail).help(drag)
                }
            }
            Spacer(minLength: 12)
            Text(terminal.readOnly ? "选中即复制" : "选中即复制 · 右键粘贴")
                .font(.caption).foregroundStyle(.tertiary).lineLimit(1)
                .help("用鼠标选中的字马上放进剪贴板" + (terminal.readOnly ? "" : "；在终端里点右键粘贴剪贴板里的字")
                      + (terminal.canPasteImage ? "。剪贴板里是图片时 ⌘V、右键粘贴贴的是图片，也可以把图片文件拖进来" : "")
                      + "。会话里的程序要鼠标时，按住 Option 拖着选")
            GlassRow {
                if terminal.hasEnded {
                    // 还在最近一次查到的列表里、接得上，才给「重新接入」
                    if let s = model.remote.doc?.session(terminal.session.id), s.attachable {
                        SectionAction("重新接入", systemImage: "arrow.clockwise") { model.attachRemote(s, readOnly: terminal.readOnly) }
                    }
                    SectionAction("关闭", systemImage: "xmark.circle") { model.closeRemoteTerminal(terminal) }
                        .help("关闭这个终端（不保留最后的输出）。在终端里按 ⌃C 也是关闭")
                } else {
                    if let s = liveSession, model.canShareRemote(s) {
                        SectionAction(Texts.shareMenu, systemImage: "person.2") { model.openRemoteShare(s) }
                            .help("把这个会话共享给 Team 里的设备，或者给 Team 外面的人一个只能看的链接")
                    }
                    SectionAction("全屏", systemImage: "arrow.up.left.and.arrow.down.right") { model.setRemoteFullScreen(true) }
                        .help("全屏显示这个终端，侧栏和工具栏都收起来（⌘⏎）。再按 ⌘⏎ 退出全屏")
                    SectionAction("断开", systemImage: "xmark.circle") { model.closeRemoteTerminal(terminal) }
                        .help("断开并关闭这个终端；会话会继续运行，其他终端仍保持接入")
                }
            }
        }
        .frame(minHeight: 36)
    }

    /// 全屏时浮在终端上面的一排玻璃：会话结束了、连接断了、终端没打开时说一句（和平时那一行同样的说法），带「重新接入」（还在列表里、接得上时）、
    /// 「关闭」（有别的终端开着时换到旁边那个，照样全屏）、「退出全屏」。接着的时候只有评审有意见等着定时才有这一排（同 RemoteReviewStrip：一句、「交给 …」「不交」），
    /// 别的时候整块都是终端。照深色画（底下是终端的黑底）
    @ViewBuilder
    private var fullScreenNotice: some View {
        let failure: String? = { if case .failed(let m) = terminal.status { return m } else { return nil } }()
        if let s = liveSession, let r = model.remoteReview(s) {
            let busy = model.remoteReviewPending.contains(s.id)
            GlassRow {
                HStack(spacing: 8) {
                    Image(systemName: "text.bubble").foregroundStyle(.secondary)
                    RemoteReviewStrip.line(r)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                .help(Texts.reviewWaitingHelp(r))
                .padding(.horizontal, 14).padding(.vertical, 3)
                .frame(maxHeight: .infinity)
                .glassEffect(.regular, in: .capsule)
                Button(Texts.reviewPass(r.to)) { model.decideRemoteReview(s, send: true) }
                    .buttonStyle(.glass)
                    .help(Texts.reviewPassHelp(r.to))
                    .disabled(busy)
                Button(Texts.reviewDecline) { model.decideRemoteReview(s, send: false) }
                    .buttonStyle(.glass)
                    .help(Texts.reviewDeclineHelp(r.to))
                    .disabled(busy)
            }
            .fixedSize(horizontal: false, vertical: true)
            .buttonBorderShape(.capsule)
            .font(.callout)
            .controlSize(.regular)
            .padding(.horizontal, 16).padding(.top, 14)
            .environment(\.colorScheme, .dark)
            .accessibilityElement(children: .contain)
        } else if terminal.hasEnded {
            GlassRow {
                HStack(spacing: 8) {
                    Image(systemName: failure == nil ? "info.circle" : "exclamationmark.triangle")
                        .foregroundStyle(failure == nil ? Color.secondary : Color.red)
                    Text(failure.map { "无法打开终端：" + $0 } ?? endedText)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 14).padding(.vertical, 3)
                // 和后面的按钮一样高（这一排 fixedSize：最高的那个定高度，这一块撑满它）
                .frame(maxHeight: .infinity)
                .glassEffect(.regular, in: .capsule)
                if let s = model.remote.doc?.session(terminal.session.id), s.attachable {
                    Button("重新接入") { model.attachRemote(s, readOnly: terminal.readOnly) }
                        .buttonStyle(.glassProminent)
                }
                Button("关闭") { model.closeRemoteTerminal(terminal) }
                    .buttonStyle(.glass)
                    .help("关闭这个终端（不保留最后的输出）。在终端里按 ⌃C 也是关闭")
                Button("退出全屏") { model.setRemoteFullScreen(false) }
                    .buttonStyle(.glass)
                    .help("退出全屏显示（⌘⏎）")
            }
            .fixedSize(horizontal: false, vertical: true)
            // 按钮和说明一样是胶囊（系统的玻璃按钮默认是圆角矩形）
            .buttonBorderShape(.capsule)
            .font(.callout)
            .controlSize(.regular)
            .padding(.horizontal, 16).padding(.top, 14)
            .environment(\.colorScheme, .dark)
            .accessibilityElement(children: .contain)
        }
    }

    private var endedText: String {
        guard case .ended(let code) = terminal.status else { return "" }
        return Texts.remoteEnded(code: code, closedByUser: terminal.closedByUser, listed: model.remote.doc?.session(terminal.session.id) != nil)
    }

    @ViewBuilder
    private var ended: some View {
        switch terminal.status {
        case .ended(let code):
            let listed = model.remote.doc?.session(terminal.session.id) != nil
            Label(Texts.remoteEnded(code: code, closedByUser: terminal.closedByUser, listed: listed), systemImage: "info.circle")
                .font(.callout).foregroundStyle(.secondary)
        case .failed(let message):
            Banner(systemImage: "exclamationmark.triangle", tint: .red, title: "无法打开终端", message: message)
        case .waiting, .running:
            EmptyView()
        }
    }
}

/// SwiftTerm 的视图放进 SwiftUI：视图是 RemoteTerminal 自己留着的那一个（TerminalSurface），这里只是把它摆上来。
private struct TerminalHost: NSViewRepresentable {
    @Environment(AppModel.self) private var model
    let terminal: RemoteTerminal

    func makeNSView(context: Context) -> NSView {
        let hooks = model.hooks
        let s = TerminalSurface.of(terminal, openURL: { hooks.openURL($0) }, copy: { hooks.copy($0) },
                                   warn: { [weak model] in model?.showToast($0, .warning) },
                                   close: { [weak model] in model?.closeRemoteTerminal($0) })
        // 摆上来就能打字（只看的也要：滚动、选字、复制都要它是第一响应者）
        DispatchQueue.main.async { s.focus() }
        return s.nsView
    }

    func updateNSView(_ view: NSView, context: Context) {}
}

/// 侧栏里「远程会话」那一行：自己的图标（RemoteMark），接着会话时右边说一声。
struct RemoteSessionsRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 10) {
            RemoteMark(size: 23).frame(width: 30, height: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text("远程会话").font(.body.weight(.medium))
                Text("接入别处运行的会话").font(.caption).foregroundStyle(.plainSecondary).lineLimit(1)
            }
            Spacer(minLength: 4)
            let n = model.remoteAttachedCount
            if n > 0 {
                Tag(text: n == 1 ? "已接入" : "已接入 \(n) 个", color: .green)
            }
        }
        .sidebarRowPadding()
        .accessibilityElement(children: .combine)
    }
}

/// “远程会话”的图标：终端的提示符（一个尖括号、一道下划线）。和用量统计、客户端更新的图标一套画法（粗圆的线，线宽是边长的 0.15，
/// 不带底）；颜色是 Logo 的紫渐变到玫红（左上角先掺一点白），和别的几个图标分得开。
struct RemoteMark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { ctx, s in
            let w = s.width
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * w, y: y * w) }
            var g = Path()
            g.move(to: p(0.16, 0.24)); g.addLine(to: p(0.46, 0.50)); g.addLine(to: p(0.16, 0.76))    // 尖括号
            g.move(to: p(0.56, 0.78)); g.addLine(to: p(0.86, 0.78))                                  // 下划线
            let shade = Gradient(stops: [.init(color: Brand.violet.mix(with: .white, by: 0.25), location: 0),
                                         .init(color: Brand.violet, location: 0.35), .init(color: Brand.rose, location: 1)])
            ctx.stroke(g, with: .linearGradient(shade, startPoint: p(0.15, 0), endPoint: p(0.85, 1)),
                       style: StrokeStyle(lineWidth: w * 0.15, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}
