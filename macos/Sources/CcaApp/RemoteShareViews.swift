import SwiftUI

// 会话共享的界面（PROTOCOL 9.7）：「共享…」弹层、会话底下「共享给谁」的那一行。共享给谁、能做什么、到什么时候都照 cca 说的显示。

/// 「共享…」（弹层）：上面选给 Team 里的设备还是 Team 外面的人，各一块；下面是现在共享给了谁，能停。共享、停止都由 cca 做，
/// 让对方操作、给 Team 外面的链接，cca 会先问一句
struct RemoteShareSheet: View {
    @Environment(AppModel.self) private var model
    let draft: RemoteShareDraft

    var body: some View {
        let d = draft
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text(Texts.shareTitle).font(.title3.weight(.semibold))
                Text("「\(Texts.remoteName(d.session))」" + (d.session.topic.map { "：" + $0 } ?? "")).lineLimit(1).truncationMode(.tail)
                Text(Texts.shareAbout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if d.ended {
                Label("这个会话已经结束了", systemImage: "info.circle").foregroundStyle(.secondary)
            } else {
                Picker("给谁", selection: Binding(get: { d.outside }, set: { d.outside = $0 })) {
                    Text(Texts.shareInside).tag(false)
                    Text(Texts.shareOutside).tag(true)
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                if d.outside { outside(d) } else { inside(d) }
            }
            if !d.shares.isEmpty { now(d) }
            said(d)
            HStack {
                if d.busy { ProgressView().controlSize(.small) }
                Spacer()
                SheetButtons {
                    Button("关闭") { model.dismissSheet() }
                        .keyboardShortcut(.cancelAction)
                    if !d.ended {
                        if !d.outside {
                            Button("共享") { model.shareRemote(d) }
                                .keyboardShortcut(.defaultAction)
                                .buttonStyle(.glassProminent)
                                .disabled(!d.canShare)
                        } else if d.link == nil {
                            Button("生成链接…") { model.makeRemoteShareLink(d) }
                                .keyboardShortcut(.defaultAction)
                                .buttonStyle(.glassProminent)
                                .disabled(!d.canMakeLink)
                        }
                    }
                }
            }
        }
        .padding(22)
        .frame(width: 520)
    }

    // MARK: Team 里的设备

    @ViewBuilder
    private func inside(_ d: RemoteShareDraft) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(d.team.map { "「\($0)」里的设备" } ?? Texts.shareInside).font(.callout.weight(.medium))
            if let e = d.membersError {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(e).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    Button("重试") { model.loadRemoteShare(d) }.controlSize(.small).disabled(d.loading)
                }
            } else if let all = d.members {
                if all.isEmpty {
                    Text(Texts.shareNoMembers).font(.callout).foregroundStyle(.secondary)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 5) {
                            ForEach(all) { member(d, $0) }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: min(CGFloat(all.count) * 24, 168))
                }
            } else {
                ProgressView().controlSize(.small)
            }
        }
        HStack(alignment: .top, spacing: 24) {
            field("对方", note: d.control ? Texts.shareControlNote : Texts.shareViewNote) {
                Picker("对方", selection: Binding(get: { d.control }, set: { d.control = $0 })) {
                    Text(Texts.shareAccess(.view)).tag(false)
                    Text(Texts.shareAccess(.control)).tag(true)
                }
                .pickerStyle(.segmented)
            }
            lasting(RemoteShareLife.team, Binding(get: { d.life }, set: { d.life = $0 }), note: d.life == .end ? "最长 7 天" : nil)
        }
    }

    /// 一台设备：名字、多久前来过；已经共享给它的说一声（再共享一次就是换掉）
    private func member(_ d: RemoteShareDraft, _ m: RemoteShareMember) -> some View {
        Toggle(isOn: Binding(get: { d.isChosen(m) }, set: { d.choose(m, $0) })) {
            HStack(spacing: 8) {
                Text(m.name).lineLimit(1).truncationMode(.middle)
                Text(Texts.shareSeen(m.seenAge)).foregroundStyle(.secondary).lineLimit(1)
                if let s = d.current(m) { Tag(text: "已共享，" + Texts.shareAccess(s.access)) }
            }
        }
        .toggleStyle(.checkbox)
        .disabled(!d.isChosen(m) && d.chosen.count >= RemoteShareDraft.limit)
    }

    // MARK: Team 外面的人

    @ViewBuilder
    private func outside(_ d: RemoteShareDraft) -> some View {
        Text(Texts.shareOutsideAbout).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        if let link = d.link {
            // 几点作废照时间走：每半分钟看一次
            TimelineView(.periodic(from: .now, by: 30)) { context in
                VStack(spacing: 10) {
                    let s = d.linkShare
                    if s?.waiting == true { QRImage(text: link.url, size: 220) }
                    Label(Texts.shareLinkState(s, now: context.date.timeIntervalSince1970), systemImage: s == nil ? "xmark.circle" : s?.waiting == true ? "clock" : "checkmark.circle")
                        .font(.callout)
                    GlassRow(spacing: 10) {
                        if s?.waiting == true {
                            RowAction("复制链接", systemImage: "doc.on.doc") { model.copyRemoteShareLink(d) }
                        }
                        RowAction("再开一个", systemImage: "plus") { d.forgetLink() }
                            .help("再给一个人：一个链接只能一台设备打开")
                    }
                }
                .frame(maxWidth: .infinity)
            }
        } else {
            lasting(RemoteShareLife.link, Binding(get: { d.linkLife }, set: { d.linkLife = $0 }), note: "从对方打开链接时算起")
        }
    }

    // MARK: 正在共享

    private func now(_ d: RemoteShareDraft) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(Texts.shareNow).font(.callout.weight(.medium))
            TimelineView(.periodic(from: .now, by: 30)) { context in
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(d.shares) { s in
                        HStack(spacing: 10) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(Texts.shareName(s)).lineLimit(1).truncationMode(.middle)
                                Text(Texts.shareDetail(s, now: context.date.timeIntervalSince1970)).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                            }
                            Spacer(minLength: 8)
                            RowAction(Texts.shareStop, systemImage: "xmark.circle") { model.stopRemoteShare(d, s) }
                                .disabled(d.busy)
                                .help(s.waiting ? "链接马上作废" : "对方马上就看不到了")
                        }
                        .font(.callout)
                    }
                }
            }
        }
    }

    // MARK: 零件

    @ViewBuilder
    private func said(_ d: RemoteShareDraft) -> some View {
        if let e = d.error {
            Label(e, systemImage: "exclamationmark.circle.fill")
                .font(.callout).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
        } else if let t = d.done {
            Label(t, systemImage: "checkmark.circle").font(.callout).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func lasting(_ all: [RemoteShareLife], _ life: Binding<RemoteShareLife>, note: String?) -> some View {
        field("共享多久", note: note) {
            Picker("共享多久", selection: life) {
                ForEach(all, id: \.self) { Text(Texts.shareLife($0)).tag($0) }
            }
            .pickerStyle(.menu)
        }
    }

    private func field<Content: View>(_ label: String, note: String?, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(label).font(.callout.weight(.medium))
            content().labelsHidden().fixedSize()
            if let note {
                Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// 共享着的会话底下多一行：给了谁、能做什么、谁正在看；「停止共享」收回这个会话的全部共享。会话那一行底下、接着它的终端上面各一行
struct RemoteShareStrip: View {
    @Environment(AppModel.self) private var model
    let session: RemoteSession

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "person.2")
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Text(Texts.shareLine(session.shares))
                .lineLimit(1)
                .truncationMode(.tail)
                .help(session.shares.map { s in "\(Texts.shareName(s))：\(Texts.shareDetail(s, now: Date().timeIntervalSince1970))" }.joined(separator: "\n"))
            Spacer(minLength: 8)
            GlassRow(spacing: 10) {
                RowAction(Texts.shareStop, systemImage: "xmark.circle") { model.stopRemoteShares(session) }
                    .disabled(model.remoteBusy)
                    .help(session.shares.count > 1 ? "停止这个会话的全部共享：对方马上就看不到了" : "对方马上就看不到了")
            }
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
    }
}
