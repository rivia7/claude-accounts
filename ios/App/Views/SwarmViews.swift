import CcaRemoteKit
import SwiftUI

// 多账号协作的看板、判别器的偏好表那两页（Mac App 的 SwarmBoardSheet、SwarmRouteSheet；Android 的 ui/SwarmViews.kt 照这一份）。
// 都是经远程管理向那台电脑要的（AppModel 的 loadBoard、loadRoute……）；看板只能看，偏好表能改

/// 「看板」那一页：领队派的活、队员每一轮的结果、判别器的建议、成员之间说的话，最新的在最下面（打开、有新的时滚到最下面）；
/// 另存了全文的点「全文」再向电脑要。领队的说明里看板的编号变了自己再要一次，也能下拉刷新
struct SwarmBoardSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let page: SwarmBoardPage

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                List {
                    Section {
                        if let b = page.board {
                            if b.more > 0 {
                                Text(Texts.swarmBoardMore(b.more) + "：在电脑的终端里运行 cca swarm board \(page.short) 看全部")
                                    .font(.footnote).foregroundStyle(.secondary)
                            }
                            if b.entries.isEmpty {
                                Text(Texts.swarmBoardEmpty).font(.callout).foregroundStyle(.secondary)
                            }
                            ForEach(b.entries) { e in
                                BoardRow(page: page, entry: e).id(e.n)
                            }
                        } else if page.error == nil {
                            HStack(spacing: 10) {
                                ProgressView()
                                Text("正在向电脑要看板…").foregroundStyle(.secondary)
                            }
                            .font(.callout)
                        }
                        if let err = page.error {
                            Label(err, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                        }
                    } header: {
                        Text(Texts.swarmBoardAbout).textCase(nil)
                    }
                }
                .refreshable { await model.fetchBoard(page) }
                // 要到了、有新的：滚到最新的那一条
                .onChange(of: page.board?.latest) { _, _ in
                    guard let last = page.board?.entries.last?.n else { return }
                    withAnimation { proxy.scrollTo(last, anchor: .bottom) }
                }
            }
            .navigationTitle("看板")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    VStack(spacing: 1) {
                        Text("看板").font(.headline)
                        Text("\(page.lead) · \(page.peer.name)").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .close) { dismiss() }
                        .accessibilityLabel("关闭")
                }
            }
        }
    }
}

/// 看板上的一条：谁（判别器、领队、队员的名字和程序、模型）、是什么、给谁，几点、编号，那一行；另存了全文的下面是「全文」，展开在那一行下面
private struct BoardRow: View {
    @Environment(AppModel.self) private var model
    let page: SwarmBoardPage
    let entry: BoardEntry

    var body: some View {
        let e = entry
        let full = page.opened[e.n]
        let fetching = page.fetching.contains(e.n)
        VStack(alignment: .leading, spacing: 6) {
            SideOrBelow(spacing: 6, gap: 6, below: 4) {
                Text(Texts.swarmBoardWho(e)).font(.subheadline.weight(.semibold)).oneLine()
                Tag(text: Texts.swarmBoardKind(e.kind))
                if !e.to.isEmpty {
                    Text("→ " + Texts.swarmBoardTo(e.to)).font(.subheadline).foregroundStyle(.secondary).oneLine()
                }
            } right: {
                Text("#\(e.n) · " + UsageText.clock(e.at)).font(.caption).foregroundStyle(.secondary).monospacedDigit()
            }
            Text(e.text).font(.callout).textSelection(.enabled)
            if let full {
                Text(full).font(.callout).textSelection(.enabled)
                    .padding(.leading, 10)
                    .overlay(alignment: .leading) { Rectangle().fill(.quaternary).frame(width: 2) }
            }
            if let err = page.fullErrors[e.n] {
                Label(err, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.orange)
            }
            if e.full {
                Button { model.toggleBoardEntry(page, e) } label: {
                    if fetching {
                        HStack(spacing: 6) {
                            ProgressView().controlSize(.small)
                            Text("正在向电脑要全文…")
                        }
                    } else {
                        Label(full == nil ? "全文" : "收起", systemImage: full == nil ? "text.alignleft" : "chevron.up")
                    }
                }
                .buttonStyle(.borderless)
                .font(.subheadline)
                .disabled(fetching)
                .accessibilityHint(full == nil ? "看这一条另存的全文（像队员这一轮的整段回复）" : "收起全文")
            }
        }
        .padding(.vertical, 2)
    }
}

/// 「判别器」那一页（那台电脑的「⋯」菜单里的「判别器…」）：领队派活时 cca 照这张表说一件活交给哪个工具、哪个模型合适（只是建议）。
/// 一次改一类：「改…」展开，挪先后、加减模型，「保存」请那台电脑上的 cca 改（cca swarm route --set）；改过的能「回到 cca 默认的」
struct SwarmRouteSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let page: SwarmRoutePage

    var body: some View {
        NavigationStack {
            List {
                Section {
                    if let r = page.route {
                        LabeledContent("偏好表", value: Texts.swarmRouteWhose(r))
                        if r.custom {
                            Button { model.resetRoute(page) } label: { Label("回到 cca 默认的", systemImage: "arrow.uturn.backward") }
                                .disabled(page.saving || page.editing != nil)
                        }
                    } else if page.error == nil {
                        HStack(spacing: 10) {
                            ProgressView()
                            Text("正在向电脑要偏好表…").foregroundStyle(.secondary)
                        }
                        .font(.callout)
                    }
                    if let err = page.error {
                        Label(err, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                    }
                } header: {
                    Text(Texts.swarmRouteAbout).textCase(nil)
                } footer: {
                    if page.route?.judge == true { Text(Texts.swarmRouteJudge) }
                }
                if let r = page.route {
                    ForEach(r.kinds) { k in
                        Section {
                            RouteKindRows(page: page, kind: k)
                        } header: {
                            Text(k.text).textCase(nil)
                        }
                    }
                }
            }
            .navigationTitle("判别器")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    VStack(spacing: 1) {
                        Text("判别器").font(.headline)
                        Text(page.peer.name).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .close) { dismiss() }
                        .accessibilityLabel("关闭")
                }
            }
        }
    }
}

/// 偏好表里的一类：没在改时是先后列的模型和「改…」；在改时是挑好的（编号、往前、往后、去掉），「加一个模型」（按工具分组），取消、保存
private struct RouteKindRows: View {
    @Environment(AppModel.self) private var model
    let page: SwarmRoutePage
    let kind: SwarmRouteKind
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if page.editing == kind.kind {
            ForEach(Array(page.picked.enumerated()), id: \.element.id) { i, c in
                SideOrBelow(spacing: 14, gap: 6, below: 10) {
                    HStack(spacing: 14) {
                        Text("\(i + 1).").monospacedDigit().foregroundStyle(.secondary)
                        Text(c.label).oneLine()
                    }
                } right: {
                    HStack(spacing: 14) {
                        Button { page.move(c, by: -1) } label: { Image(systemName: "chevron.up") }
                            .disabled(i == 0)
                            .accessibilityLabel("往前挪")
                        Button { page.move(c, by: 1) } label: { Image(systemName: "chevron.down") }
                            .disabled(i + 1 == page.picked.count)
                            .accessibilityLabel("往后挪")
                        Button { page.remove(c) } label: { Image(systemName: "xmark") }
                            .accessibilityLabel("去掉")
                    }
                }
                .buttonStyle(.borderless)
            }
            if page.picked.isEmpty {
                Text(Texts.swarmRouteUnranked).font(.callout).foregroundStyle(.secondary)
            }
            Menu {
                ForEach(AccountShelf.knownTools, id: \.self) { t in
                    let mine = page.addable.filter { $0.tool == t }
                    if !mine.isEmpty {
                        Section(Texts.cliProduct(t) ?? t) {
                            ForEach(mine) { c in Button(c.label) { page.add(c) } }
                        }
                    }
                }
            } label: {
                if size.isAccessibilitySize {
                    // 系统的 Label 在列表里这时绕着图标折行，菜单还照一行给它留地方，切掉半个字：自己排
                    HStack(spacing: 8) {
                        Image(systemName: "plus.circle").font(.body).cappedSize()
                        Text("加一个模型").multilineTextAlignment(.leading)
                    }
                } else {
                    Label("加一个模型", systemImage: "plus.circle")
                }
            }
            .disabled(!page.canAdd || page.saving)
            HStack {
                Button("取消") { page.cancel() }
                    .buttonStyle(.bordered)
                Spacer()
                if page.saving { ProgressView().controlSize(.small) }
                Button("保存") { model.saveRoute(page) }
                    .buttonStyle(.borderedProminent)
                    .disabled(!page.changed || page.saving)
            }
        } else {
            let models = Text(Texts.swarmRouteModels(kind.models)).foregroundStyle(kind.models.isEmpty ? .secondary : .primary)
            let edit = Button("改…") { page.edit(kind) }
                .buttonStyle(.borderless)
                .disabled(page.editing != nil || page.saving)
            // 字大到一行只有几个字时，按钮写在下面（「Antigravity」不从中间断开）
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 8) {
                    models
                    edit
                }
            } else {
                HStack(spacing: 12) {
                    models
                    Spacer(minLength: 6)
                    edit
                }
            }
        }
    }
}
