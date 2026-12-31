import CcaRemoteKit
import CoreImage
import SwiftUI
import UniformTypeIdentifiers

// 会话共享的界面（docs/dev/remote.md「会话共享」；Mac App 的 RemoteShareSheet；Android 的 ui/ShareViews.kt 照这一份）：「共享会话」那一页，
// 会话列表里别人共享来的一行。共享、停止都是经远程管理请那台电脑做的（AppModel 的 share、makeShareLink、stopShare），共享给谁、能做什么照电脑说的显示

/// 「共享会话」那一页：上面选给 Team 里的设备还是 Team 外面的人，各一块；下面是现在共享给了谁，能停。让对方操作、给 Team 外面的链接，
/// 电脑上的 cca 要先问，就在这一页上问。开着时隔一会儿再问一次（有人打开了链接、开始看了）
struct ShareSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var size
    @Bindable var page: SharePage

    var body: some View {
        NavigationStack {
            TimelineView(.periodic(from: .now, by: 30)) { context in
                let now = context.date.timeIntervalSince1970
                List {
                    Section {
                        if page.ended {
                            Label(Texts.shareEnded, systemImage: "info.circle").font(.callout).foregroundStyle(.secondary)
                        } else {
                            Picker("给谁", selection: $page.outside) {
                                Text(Texts.shareInside).tag(false)
                                Text(Texts.shareOutside).tag(true)
                            }
                            .pickerStyle(.segmented)
                            .labelsHidden()
                            .listRowBackground(Color.clear)
                            .listRowInsets(EdgeInsets())
                        }
                    } header: {
                        about(Texts.shareAbout)
                    }
                    if !page.ended {
                        if page.outside { outside(now) } else { inside }
                    }
                    if !page.shares.isEmpty { sharing(now) }
                }
                .listStyle(.insetGrouped)
                .refreshable { await model.fetchShare(page) }
            }
            .navigationTitle(Texts.shareTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    VStack(spacing: 1) {
                        Text(Texts.shareTitle).font(.headline)
                        Text("\(Texts.sessionName(page.session)) · \(page.peer.name)").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .close) { dismiss() }
                        .accessibilityLabel("关闭")
                }
            }
            .safeAreaBar(edge: .bottom) {
                if acts || page.error != nil || page.done != nil { bar }
            }
        }
        .task {
            while !Task.isCancelled {
                // 链接还没人打开时勤一点：打开了马上看得到是谁
                try? await Task.sleep(for: .seconds(page.linkShare?.waiting == true ? 8 : 30))
                if Task.isCancelled { return }
                await model.fetchShare(page)
            }
        }
        // 电脑上的 cca 要先问的：问在这一页上（底下那一层的弹不到它上面来）
        .alert(page.ask?.title ?? "", isPresented: Binding(get: { page.ask != nil }, set: { if !$0 { page.ask = nil } }), presenting: page.ask) { ask in
            Button(ask.confirm) { model.answerShare(page, ask, yes: true) }
            Button("取消", role: .cancel) { model.answerShare(page, ask, yes: false) }
        } message: { ask in
            Text([ask.question, ask.detail].filter { !$0.isEmpty }.joined(separator: "\n"))
        }
    }

    // MARK: Team 里的设备

    @ViewBuilder
    private var inside: some View {
        Section {
            if let e = page.membersError {
                Label(e, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                Button("重试") { model.loadShare(page) }.disabled(page.loading)
            } else if let all = page.members {
                if all.isEmpty {
                    Text(Texts.shareNoMembers).font(.callout).foregroundStyle(.secondary)
                }
                ForEach(all) { m in
                    MemberRow(member: m, current: page.current(m), picked: page.isChosen(m)) { page.choose(m, !page.isChosen(m)) }
                        .disabled(!page.isChosen(m) && page.picked.count >= ManageOp.shareMax)
                }
            } else {
                HStack { ProgressView(); Text("正在查询…").foregroundStyle(.secondary) }.font(.callout)
            }
        } header: {
            Text(page.team.map { "「\($0)」里的设备" } ?? Texts.shareInside)
        } footer: {
            if page.more > 0 { Text(Texts.shareMore(page.more)) }
        }
        if page.membersError == nil, page.members?.isEmpty != true {
            Section {
                LabeledContent("对方") {
                    Picker("对方", selection: $page.control) {
                        Text(Texts.shareAccess(control: false)).tag(false)
                        Text(Texts.shareAccess(control: true)).tag(true)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                }
                lasting(ShareLife.team, $page.life, note: page.life == .end ? "最长 7 天" : nil)
            } footer: {
                Text(page.control ? Texts.shareControlNote : Texts.shareViewNote)
            }
        }
    }

    // MARK: Team 外面的人

    private func outside(_ now: Double) -> some View {
        Section {
            if let link = page.link {
                let s = page.linkShare
                VStack(spacing: 14) {
                    if s?.waiting == true { ShareCode(text: link.url) }
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Image(systemName: s == nil ? "xmark.circle" : s?.waiting == true ? "clock" : "checkmark.circle").accessibilityHidden(true)
                        Text(Texts.shareLinkState(s, now: now)).fixedSize(horizontal: false, vertical: true).monospacedDigit()
                    }
                    .font(.callout)
                    TagLine(spacing: 10) {
                        if s?.waiting == true {
                            action("复制链接", systemImage: "doc.on.doc") { copy(link) }
                        }
                        action("再开一个", systemImage: "plus") { page.forgetLink() }
                            .accessibilityHint("再给一个人：一个链接只能一台设备打开")
                    }
                    .glassButton(prominent: false)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            } else {
                lasting(ShareLife.link, $page.linkLife, note: "从对方打开链接时算起")
            }
        } header: {
            about(Texts.shareOutsideAbout)
        }
    }

    /// 复制链接：不同步到别的设备的剪贴板（通用剪贴板），链接作废时从剪贴板里拿掉
    private func copy(_ link: SharedLink) {
        var options: [UIPasteboard.OptionsKey: Any] = [.localOnly: true]
        if let until = link.until { options[.expirationDate] = Date(timeIntervalSince1970: until) }
        UIPasteboard.general.setItems([[UTType.utf8PlainText.identifier: link.url]], options: options)
        page.error = nil
        page.done = Texts.shareCopied
    }

    // MARK: 正在共享

    private func sharing(_ now: Double) -> some View {
        Section {
            ForEach(page.shares) { s in
                let who = VStack(alignment: .leading, spacing: 3) {
                    Text(Texts.shareName(s)).font(.body.weight(.medium)).oneLine().truncationMode(.middle)
                    Text(Texts.shareDetail(s, now: now)).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                }
                .accessibilityElement(children: .combine)
                let stop = Button(Texts.shareStop) { model.stopShare(page, s) }
                    .buttonStyle(.borderless)
                    .disabled(page.busy)
                    .accessibilityHint(s.waiting ? "链接马上作废" : "对方马上就看不到了")
                // 字大到一行只有几个字时，按钮写在下面
                if size.isAccessibilitySize {
                    VStack(alignment: .leading, spacing: 8) {
                        who
                        stop
                    }
                } else {
                    HStack(spacing: 12) {
                        who
                        Spacer(minLength: 6)
                        stop
                    }
                }
            }
        } header: {
            Text(Texts.shareNow)
        }
    }

    // MARK: 零件

    /// 一块上面的说明（不用系统给每组标题的大字）
    private func about(_ text: String) -> some View {
        Text(text).font(.footnote).textCase(nil).fixedSize(horizontal: false, vertical: true)
    }

    /// 二维码下面的按钮（不用 Label：列表的行里它的图标占一整列，和字隔得很开）
    private func action(_ title: String, systemImage: String, run: @escaping () -> Void) -> some View {
        Button(action: run) {
            HStack(spacing: 6) {
                Image(systemName: systemImage).imageScale(.small).accessibilityHidden(true)
                Text(title)
            }
        }
    }

    /// 底下的主按钮有没有：会话结束了、链接已经开好了（要再给一个人点「再开一个」）就没有
    private var acts: Bool { !page.ended && (!page.outside || page.link == nil) }

    /// 底下：上一次做成了什么、没做成的原因，下面是主按钮
    private var bar: some View {
        VStack(spacing: 10) {
            if let e = page.error {
                said(e, systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
            } else if let t = page.done {
                said(t, systemImage: "checkmark.circle").foregroundStyle(.secondary)
            }
            if acts {
                Button {
                    if page.outside { model.makeShareLink(page) } else { model.share(page) }
                } label: {
                    HStack(spacing: 8) {
                        if page.busy { ProgressView() }
                        Text(page.outside ? "生成链接…" : "共享")
                    }
                    .frame(maxWidth: .infinity)
                }
                .glassButton(prominent: true)
                .controlSize(.large)
                .disabled(page.outside ? !page.canMakeLink : !page.canShare)
            }
        }
        .cappedSize()
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
        .pageColumn()
    }

    private func said(_ text: String, systemImage: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Image(systemName: systemImage).accessibilityHidden(true)
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.footnote)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func lasting(_ all: [ShareLife], _ life: Binding<ShareLife>, note: String?) -> some View {
        let choices = ForEach(all, id: \.self) { Text(Texts.shareLife($0)).tag($0) }
        if size.isAccessibilitySize {
            // 系统的那一行照一行字留高，「到会话结束」折成两行时上下各切掉一截：自己排
            VStack(alignment: .leading, spacing: 6) {
                Text("共享多久")
                if let note { Text(note).font(.subheadline).foregroundStyle(.secondary) }
                Menu {
                    Picker("共享多久", selection: life) { choices }
                } label: {
                    HStack(spacing: 8) {
                        Text(Texts.shareLife(life.wrappedValue)).multilineTextAlignment(.leading)
                        Image(systemName: "chevron.up.chevron.down").font(.body).imageScale(.small).cappedSize()
                    }
                }
                .accessibilityLabel("共享多久，" + Texts.shareLife(life.wrappedValue))
            }
        } else {
            Picker(selection: life) { choices } label: {
                Text("共享多久")
                if let note { Text(note) }
            }
            .pickerStyle(.menu)
        }
    }
}

private extension ShareAsk {
    /// 同意的那个按钮
    var confirm: String {
        if case .shareLink = op { return "生成链接" }
        return "共享"
    }
}

/// Team 里的一台设备：名字、多久前来过；已经共享给它的说一声（再共享一次就是换掉）；点一下挑它
private struct MemberRow: View {
    let member: ShareMember
    let current: SessionShare?
    let picked: Bool
    let pick: () -> Void

    var body: some View {
        Button(action: pick) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    // 名字太长时省略中间的：几台名字一样时，编号写在最后面
                    Text(member.name).font(.body.weight(.medium)).foregroundStyle(.primary).oneLine().truncationMode(.middle)
                    // 已共享的写在第二行：放在名字后面，长一点的名字就看不全了
                    Text(Texts.shareSeen(member.seenAge) + (current.map { " · 已共享，" + Texts.shareAccess(control: $0.control) } ?? ""))
                        .font(.caption).foregroundStyle(.secondary).oneLine()
                }
                Spacer(minLength: 6)
                PickMark(picked: picked)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }
}

/// 给对方扫的二维码（共享的链接）：白底黑点（深色外观下也是，相机认得出），按整数倍放大、不插值。链接变了才重画
private struct ShareCode: View {
    let text: String
    @State private var code: CGImage?

    var body: some View {
        ZStack {
            if let code { Image(decorative: code, scale: 1).interpolation(.none).resizable() }
        }
        .frame(width: 220, height: 220)
        .padding(16)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(.white))
        .accessibilityElement()
        .accessibilityLabel("给对方的手机扫的二维码")
        .onChange(of: text, initial: true) { _, t in code = Self.render(t) }
    }

    /// 容错选中等：屏幕上扫，不用为污损留余量（和 Mac App 的 QRImage 一样）
    private static func render(_ text: String) -> CGImage? {
        guard !text.isEmpty, text.utf8.count <= 1024, let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        guard let out = filter.outputImage else { return nil }
        let big = out.samplingNearest().transformed(by: CGAffineTransform(scaleX: 12, y: 12))
        return CIContext(options: [.useSoftwareRenderer: true]).createCGImage(big, from: big.extent)
    }
}

/// 别人共享给这台手机的一个会话（「共享给你的」里的一行）：状态点、名字、是哪台机器上的、共享到什么时候；点一下看它（只能看），
/// 已经开着它的终端的换过去。不想看了左滑、长按「不再显示」：共享也就没有了，对方那边看得到
struct SharedRow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.editMode) private var editMode
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    /// 最近一次查到的（nil 是还没查到）
    let listing: PeerListing?
    let now: Double

    var body: some View {
        let session = listing?.sessions.first { $0.sid == peer.share?.sid }
        let open = peer.share.flatMap { model.openTerminal(for: $0.sid, on: peer.pid) }.flatMap { $0.isClosed ? nil : $0 }
        let attachable = session?.attachable == true
        // 接不进去的说一声；字大到一行只有几个字时写到下面（同 SessionRow）
        let state = attachable || listing == nil || listing?.failure != nil ? nil : session?.busy == true ? "无响应" : "离线"
        let below = size.isAccessibilitySize
        Button {
            guard let session, editMode?.wrappedValue.isEditing != true else { return }
            model.attach(session, on: peer, readOnly: true)
        } label: {
            HStack(spacing: below ? 6 : 12) {
                StatusDot(kind: session.map { $0.attachable ? .on : $0.busy ? .busy : .off } ?? .pending)
                VStack(alignment: .leading, spacing: 3) {
                    TagLine {
                        Text(session.map(Texts.sessionName) ?? Texts.sharedSession).font(.body.weight(.medium)).foregroundStyle(.primary).oneLine()
                        if let aside = session.flatMap(Texts.sessionAside) {
                            Text(aside).font(.subheadline).foregroundStyle(.secondary).oneLine()
                        }
                        Tag(text: "只看", systemImage: "eye")
                        if open != nil { Tag(text: "已接入", color: .green) }
                    }
                    Text(Texts.sharedDetail(peer, now: now)).font(.caption).foregroundStyle(.secondary).oneLine(4).monospacedDigit()
                    if let f = listing?.failure {
                        Text(Texts.listFailure(f.code)).font(.caption).foregroundStyle(.orange)
                    }
                    if below, let state { Text(state).font(.caption).foregroundStyle(.secondary) }
                }
                Spacer(minLength: below ? 0 : 6)
                if attachable {
                    Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary).cappedSize()
                } else if listing == nil {
                    ProgressView().controlSize(.small)
                } else if !below, let state {
                    Text(state).font(.caption).foregroundStyle(.secondary)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!attachable)
        .contextMenu {
            Button { model.hideShared(peer) } label: { Label(Texts.shareHide, systemImage: "eye.slash") }
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            Button { model.hideShared(peer) } label: { Label(Texts.shareHide, systemImage: "eye.slash") }
                .tint(.orange)
        }
        .accessibilityHint(hint(session, open: open != nil))
    }

    private func hint(_ s: RemoteSession?, open: Bool) -> String {
        guard s?.attachable == true else { return s?.busy == true ? "对方的电脑没有回应（可能已休眠）" : s == nil ? "" : "对方的电脑离线" }
        return open ? "已接入：切换到它的终端" : "打开终端查看这个会话"
    }
}
