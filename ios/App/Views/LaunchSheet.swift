import CcaRemoteKit
import SwiftUI

/// 新建会话（远程启动，docs/dev/ios.md「新建会话（远程启动）」）：那台电脑上写好的模板（工具、参数）挑一个，模板没写文件夹的再选在哪个项目里起
/// （那台电脑的授权目录里的：选了这样的模板就去问，ProjectPage 里选），然后挑用哪个账号起
/// （3.7.10 起的 cca 不把账号写在模板里，说明里列着能挑的账号；旧版的 cca 的模板自己定了账号，不用挑），那台电脑上选好了由谁评审的能打开
/// 「并行评审」（4.1.28 起，只对这次起的会话生效、不记；没选好的、旧版的 cca 没有这个开关），能带开场白的可以写一句，点「启动」：那台电脑
/// 起一个新的会话，起来了这一页关掉、打开它的终端。等回话的是 AppModel（startLaunch）：这一页关了也照样等，起来了照样打开终端，没起成弹出来说
/// （和 Mac App 一样）。模板在那台电脑上加、改（cca remote template），这里只能挑。
/// 账号页里点的（preferred：那个账号的编号）只列用得了这个账号的模板，先选上这个账号；只有一个模板时先选上它
struct LaunchSheet: View {
    @Environment(AppModel.self) private var model
    let target: LaunchTarget
    /// 选着的模板的编号（列表刷新以后摘要可能变了：启动时照编号拿现在的那一份）
    @State private var picked: String?
    /// 选着的项目（能选的里的一个；换了模板也留着）
    @State private var project: String?
    /// 这一页开着时已经问过那台电脑能选哪些项目了
    @State private var asked = false
    /// 推进去的「选择项目」那一页
    @State private var path: [ChooseProject] = []
    /// 选着的账号的编号（说明里能挑的账号的 i：按配对算的，和「账号」页里同一个账号的编号一样）
    @State private var chosen: String?
    /// 打开并行评审（reviewer 不是 nil 时才有这个开关）
    @State private var review = false
    @State private var line = ""

    private var peer: Peer { target.peer }
    private var preferred: String? { target.account }
    private var launcher: HostLauncher? { model.launcher(peer) }
    /// 账号页里点的那个账号（那台电脑放上来的账号里有它时）
    private var preferredAccount: AccountStatus? {
        preferred.flatMap { id in model.status(peer)?.accounts.first { $0.id == id } }
    }
    private var templates: [LaunchTemplate] {
        if let a = preferredAccount { return model.launchTemplates(on: peer, for: a) }
        return launcher?.info.templates ?? []
    }
    private var template: LaunchTemplate? { templates.first { $0.id == picked } }
    /// 选着的模板没写文件夹：要选一个项目
    private var picksProject: Bool { template?.pick == true }
    /// 那台电脑说能选的（还没问到是 nil）
    private var projects: LaunchProjects? { model.projects[peer.pid] }
    /// 那台电脑的 cca 让起的时候挑账号（说明里有 accounts，3.7.10 起）
    private var picksAccounts: Bool { launcher?.info.accounts != nil }
    /// 选着的模板能挑的账号（它那个工具的）；nil：还没选模板，或者那台电脑的 cca 是旧版的（用模板自己定的账号）
    private var choices: [LaunchAccount]? { template.flatMap { launcher?.info.accounts(for: $0) } }
    private var account: LaunchAccount? { choices?.first { $0.id == chosen } }
    /// 选着的模板起的会话能打开并行评审时，由哪种工具的账号评审
    private var reviewer: String? { template.flatMap { launcher?.info.reviewer(for: $0) } }
    /// 正在等那台电脑回话（这一页关了也照样等）
    private var working: Bool { model.launching.contains(peer.pid) }
    private var failure: String? { model.launchFailure[peer.pid] }

    var body: some View {
        NavigationStack(path: $path) {
            List {
                if launcher.map({ !$0.usable }) == true {
                    Section {
                        Label("电脑暂时收不到启动请求（可能已休眠、断网，或远程启动的后台进程没有运行），现在无法启动。", systemImage: "moon.zzz")
                            .font(.callout).foregroundStyle(.secondary)
                    }
                }
                Section {
                    if launcher == nil {
                        Text("电脑不允许这台手机远程启动会话。").font(.callout).foregroundStyle(.secondary)
                    } else if templates.isEmpty {
                        Text(preferredAccount != nil && !(launcher?.info.templates.isEmpty ?? true)
                             ? "电脑上没有能用这个账号的模板。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中点「新建模板…」（或在终端运行 cca remote template add）。"
                             : "电脑上还没有能用的模板。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中点「新建模板…」（或在终端运行 cca remote template add），模板就会显示在这里。")
                            .font(.callout).foregroundStyle(.secondary)
                    } else {
                        ForEach(templates) { t in
                            TemplateRow(template: t, account: picksAccounts ? nil : templateAccount(t), withAccount: !picksAccounts,
                                        picked: t.id == picked) {
                                pick(t.id)
                            }
                            .disabled(working)
                        }
                    }
                } header: {
                    VStack(alignment: .leading, spacing: 6) {
                        MachineHeader(peer: peer).textCase(nil)
                        if launcher != nil {
                            Text(about)
                                .font(.footnote).foregroundStyle(.secondary).textCase(nil)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                } footer: {
                    if let more = launcher?.info.more, more > 0 {
                        Text("电脑上还有 \(more) 个模板没列出来（说明里放不下）")
                    }
                }
                if picksProject { projectSection }
                if let t = template, let list = choices {
                    Section {
                        if list.isEmpty {
                            Text(Texts.launchNoAccount(t.tool)).font(.callout).foregroundStyle(.secondary)
                        } else {
                            let now = Date().timeIntervalSince1970
                            ForEach(list) { a in
                                PickRow(account: a, status: status(of: a), picked: a.id == chosen, now: now) {
                                    chosen = a.id
                                    model.clearLaunchFailure(peer)
                                }
                                .disabled(working)
                            }
                        }
                    } header: {
                        Text("用哪个账号")
                    }
                }
                if let t = template, let by = reviewer {
                    Section {
                        Toggle(Texts.reviewLaunch, isOn: $review).toggleStyle(.roomy).disabled(working)
                    } footer: {
                        Text(Texts.reviewLaunchNote(by, lead: t.swarm != nil))
                    }
                }
                if let t = template {
                    if t.line {
                        Section {
                            TextField("会话启动后发送的第一句话", text: $line, axis: .vertical)
                                .lineLimit(1...5)
                                .disabled(working)
                        } header: {
                            Text("开场白（选填）")
                        } footer: {
                            Text(lineNote(t))
                        }
                    } else {
                        Section {
                        } footer: {
                            Text("这个模板不能带开场白（参数里已经有一句话了）。")
                        }
                    }
                }
                if let failure {
                    Section {
                        Label(failure, systemImage: "exclamationmark.triangle")
                            .font(.callout).foregroundStyle(.orange)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .navigationTitle("新建会话")
            .navigationBarTitleDisplayMode(.inline)
            .demoSubtitle()
            .toolbar {
                // 系统的按钮：等着回话时是关闭（关了照样等），不然是取消；读屏照旧念「关闭」「取消」
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: working ? .close : .cancel) { close() }
                        .accessibilityLabel(working ? "关闭" : "取消")
                        .accessibilityHint(working ? "会话会继续启动：启动后打开它的终端，启动失败会弹出提示" : "")
                }
            }
            .safeAreaBar(edge: .bottom) { bar }
            .navigationDestination(for: ChooseProject.self) { _ in
                ProjectPage(peer: peer, picked: project) {
                    project = $0
                    model.clearLaunchFailure(peer)
                }
            }
        }
        .onAppear {
            // 只有一个模板时替人选上（和 Mac App 一样：好几个时不替人挑）
            if picked == nil, let id = target.template ?? (templates.count == 1 ? templates[0].id : nil) { pick(id) }
            if target.choosing { path = [ChooseProject()] }
        }
        // 选了要选项目的模板：问那台电脑能选哪些（上次问到的先看着；一直开着这一页时只自己问一次，再要新的点「重新读取」、下拉）
        .onChange(of: picksProject, initial: true) { _, on in
            guard on, !asked else { return }
            asked = true
            model.loadProjects(peer)
        }
        .onChange(of: projects) { _, _ in settle() }
        .onChange(of: templates.map(\.id)) { _, ids in
            // 刷新以后选着的那个没了：不替人选别的
            if let p = picked, !ids.contains(p) { picked = nil }
            settle()
        }
        .onChange(of: launcher?.info.accounts?.map(\.id) ?? []) { _, _ in settle() }
        .onChange(of: review) { _, _ in model.clearLaunchFailure(peer) }
    }

    /// 顶上那一句：要选什么、别的在哪里改
    private var about: String {
        if templates.contains(where: \.pick) {
            return "选择电脑上的一个模板、一个项目和一个账号：其他设置按模板（在电脑上修改），启动后会打开它的终端。"
        }
        return picksAccounts ? "选择电脑上的一个模板和一个账号：文件夹、参数都按模板设置（在电脑上修改），启动后会打开它的终端。"
            : "选择电脑上的一个模板：账号、文件夹、参数都按模板设置（在电脑上修改），启动后会打开它的终端。"
    }

    /// 在哪个项目里启动：点了去「选择项目」那一页选；还没问到时说在读，没问到的说原因
    private var projectSection: some View {
        Section {
            if projects != nil {
                NavigationLink(value: ChooseProject()) {
                    if let d = project {
                        ProjectLabel(dir: d, root: nil)
                    } else {
                        Text("选择一个项目")
                    }
                }
                .disabled(working)
            } else if model.projectsAsking.contains(peer.pid) {
                HStack(spacing: 12) {
                    ProgressView()
                    Text("正在读取电脑上的项目…").font(.callout).foregroundStyle(.secondary)
                }
            }
            if let why = model.projectsFailure[peer.pid] {
                Label(why, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                Button("重新读取") { model.loadProjects(peer) }.disabled(working)
            }
        } header: {
            Text("在哪个项目里启动")
        }
    }

    private var bar: some View {
        VStack(spacing: 8) {
            Button {
                start()
            } label: {
                HStack(spacing: 8) {
                    if working { ProgressView() }
                    Text(working ? "正在启动…" : "启动")
                }
                .frame(maxWidth: .infinity)
            }
            .glassButton(prominent: true)
            .controlSize(.large)
            .disabled(!ready)
            Text(barNote)
                .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)
        }
        .cappedSize()
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
        .pageColumn()
    }

    private var barNote: String {
        if working { return "正在「\(peer.name)」上启动会话（最多等 20 秒）。关闭这一页也会继续，启动后会打开它的终端" }
        if picksProject, project == nil { return "选择在哪个项目里启动" }
        if let a = account { return "用「\(Texts.nonEmpty(a.name) ?? "账号")」在「\(peer.name)」上启动新会话，启动后会打开它的终端" }
        if choices?.isEmpty == false { return "选择用哪个账号启动" }
        if template == nil, !templates.isEmpty { return "选择一个模板" }
        return "在「\(peer.name)」上启动新会话，启动后会打开它的终端"
    }

    /// 能启动：选了模板（要选项目、挑账号的也选了）、启动器在线、开场白（写了的话）发得出去、没在等
    private var ready: Bool {
        guard !working, let t = template, launcher?.usable == true, !t.pick || project != nil else { return false }
        if choices != nil, account == nil { return false }
        guard t.line, let said = Self.opening(line) else { return true }
        return LaunchAsk.lineOK(said)
    }

    private func lineNote(_ t: LaunchTemplate) -> String {
        let n = Self.opening(line)?.unicodeScalars.count ?? 0
        if n > LaunchAsk.lineMax { return "太长了：\(n) 个字（最多 \(LaunchAsk.lineMax) 个）" }
        return "会话启动后作为第一句话发给 \(Texts.cliProduct(t.tool) ?? "它")。最多 \(LaunchAsk.lineMax) 个字，换行会替换为空格"
    }

    /// 选一个模板（挑的账号跟着看还能不能用，见 settle）
    private func pick(_ id: String?) {
        picked = id
        model.clearLaunchFailure(peer)
        settle()
    }

    /// 挑的账号不在现在能挑的里面了（换了别的工具的模板、刷新以后没了）：不选了。还没挑的：账号页里点的那个账号能挑就选上它，
    /// 能挑的只有一个时替人选上。项目也一样
    private func settle() {
        if let all = projects?.dirs {
            if let d = project, !all.contains(d) { project = nil }
            if project == nil, all.count == 1 { project = all[0] }
        }
        let list = choices ?? []
        if let c = chosen, !list.contains(where: { $0.id == c }) { chosen = nil }
        if chosen == nil, let p = preferredAccount, let a = list.first(where: { Self.same($0, p) }) { chosen = a.id }
        if chosen == nil, list.count == 1 { chosen = list[0].id }
    }

    private func start() {
        guard ready, let t = template else { return }
        model.startLaunch(t, on: peer, as: account, dir: t.pick ? project : nil, line: t.line ? Self.opening(line) : nil,
                          review: review && reviewer != nil)
    }

    /// 关掉这一页：还在等回话的照样等（AppModel.startLaunch），起来了打开它的终端
    private func close() {
        model.launchFor = nil
    }

    /// 旧版的 cca：那台电脑放上来的账号里，模板定的那个（头像用）
    private func templateAccount(_ t: LaunchTemplate) -> AccountStatus? {
        guard !t.aid.isEmpty else { return nil }
        return model.status(peer)?.accounts.first { $0.aid == t.aid }
    }

    /// 那台电脑放上来的账号里，能挑的这一个（头像、现在怎么样）：编号是同一个（都按这个配对算），对不上的再照账号摘要找
    private func status(of a: LaunchAccount) -> AccountStatus? {
        let all = model.status(peer)?.accounts ?? []
        return all.first { $0.id == a.id } ?? (a.aid.isEmpty ? nil : all.first { $0.aid == a.aid })
    }

    /// 能挑的账号是不是「账号」页里的这一个（同上）
    static func same(_ a: LaunchAccount, _ s: AccountStatus) -> Bool {
        a.id == s.id || (!a.aid.isEmpty && a.aid == s.aid)
    }

    /// 开场白：换行、制表符这些控制字符换成空格，去掉两头的空白；什么都没写是不带
    static func opening(_ s: String) -> String? {
        var u = String.UnicodeScalarView()
        for c in s.unicodeScalars {
            u.append(c.properties.generalCategory == .control ? " " : c)
        }
        let t = String(u).trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty ? nil : t
    }
}

/// 一个模板：账号的头像（模板自己定了账号、那台电脑放上来的账号里有它时）、名字、哪个工具（模板自己定了账号的还写上哪个账号）、
/// 文件夹、参数、另外设的模型、思考强度、快速模式；点一下选它
private struct TemplateRow: View {
    let template: LaunchTemplate
    let account: AccountStatus?
    /// 模板自己定了账号（旧版的 cca）：第二行写上账号
    let withAccount: Bool
    let picked: Bool
    let pick: () -> Void
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        // 字大到一行只有几个字时，勾放到头像下面，字用上整行
        let below = size.isAccessibilitySize
        Button(action: pick) {
            HStack(alignment: .top, spacing: 12) {
                VStack(spacing: 8) {
                    mark
                    if below { PickMark(picked: picked) }
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(Texts.nonEmpty(template.name) ?? Texts.templateTool(template, withAccount: withAccount))
                        .font(.body.weight(.medium)).foregroundStyle(.primary).oneLine()
                    Text(Texts.templateTool(template, withAccount: withAccount)).font(.caption).foregroundStyle(.secondary).oneLine()
                    if let d = Texts.nonEmpty(template.dir) {
                        Text(d).font(.caption).foregroundStyle(.secondary).oneLine().truncationMode(.middle)
                    }
                    if let x = Texts.nonEmpty(template.args) {
                        Text(x).font(.caption2.monospaced()).foregroundStyle(.secondary).twoLines()
                    }
                    if let k = Texts.nonEmpty(Texts.templateKnobs(template)) {
                        Text(k).font(.caption).foregroundStyle(.secondary).oneLine()
                    }
                    // 带着「协作」的：起的会话当领队，队员用那台电脑上圈的账号（这里挑不了，领队自己点名）
                    if let s = template.swarm {
                        Label(Texts.templateSwarm(s), systemImage: "person.3").font(.caption).foregroundStyle(.secondary).lines(3, big: 8)
                    }
                }
                Spacer(minLength: below ? 0 : 6)
                if !below { PickMark(picked: picked) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }

    @ViewBuilder
    private var mark: some View {
        if let account {
            AccountAvatar(account: account, size: 30)
        } else {
            Glyph(systemName: "terminal")
        }
    }
}

/// 「新建会话」里推进去的「选择项目」那一页
private struct ChooseProject: Hashable {}

/// 选项目：那台电脑的授权目录里的文件夹，最近用过的在前，下面照授权目录分开，能按名字找。点一个就选上、退回去；下拉重新读取。
/// 授权哪些目录在那台电脑上定（cca remote dirs、Mac 上的 cca App），这里只能选
private struct ProjectPage: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let peer: Peer
    let picked: String?
    let pick: (String) -> Void
    @State private var filter = ""
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let all = model.projects[peer.pid]
        let groups = all?.groups(filter: filter) ?? []
        List {
            if let why = model.projectsFailure[peer.pid] {
                Section {
                    Label(why, systemImage: "exclamationmark.triangle").font(.callout).foregroundStyle(.orange)
                }
            }
            ForEach(groups) { g in
                Section {
                    ForEach(g.dirs, id: \.self) { d in row(d, in: g.root) }
                } header: {
                    Text(Texts.projectGroup(g)).textCase(nil).twoLines().truncationMode(.middle)
                }
            }
            Section {
            } footer: {
                Text(Texts.projectsFooter(all))
            }
        }
        .listStyle(.insetGrouped)
        .overlay {
            if groups.isEmpty, all != nil { ContentUnavailableView.search(text: filter) }
        }
        .searchable(text: $filter, prompt: "按名字查找")
        .refreshable { await model.fetchProjects(peer) }
        .navigationTitle("选择项目")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func row(_ dir: String, in root: String?) -> some View {
        // 同模板那一行：字大到一行只有几个字时，勾放到图标下面
        let below = size.isAccessibilitySize
        return Button {
            pick(dir)
            dismiss()
        } label: {
            HStack(spacing: 12) {
                ProjectLabel(dir: dir, root: root, picked: below && dir == picked)
                Spacer(minLength: below ? 0 : 6)
                if !below { PickMark(picked: dir == picked) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(dir == picked ? .isSelected : [])
    }
}

/// 一个项目：名字，下面是在哪（在授权目录 root 那一组里的只写它下面的那一截：Texts.projectRow）
private struct ProjectLabel: View {
    let dir: String
    let root: String?
    /// 勾画在图标下面（字大到一行只有几个字时，选着的那一行）
    var picked = false
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let x = Texts.projectRow(dir, in: root)
        HStack(alignment: size.isAccessibilitySize ? .top : .center, spacing: 12) {
            VStack(spacing: 8) {
                Image(systemName: "folder").font(.body).foregroundStyle(.secondary).cappedSize().accessibilityHidden(true)
                if picked { PickMark(picked: true) }
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(x.name).foregroundStyle(.primary)
                if let n = x.note { Text(n).font(.caption).foregroundStyle(.secondary) }
            }
            .twoLines()
            .truncationMode(.middle)
            .multilineTextAlignment(.leading)
        }
    }
}

/// 能挑的一个账号：头像、名字（那台电脑上的叫法）和套餐、现在怎么样（那台电脑放上来的账号里有它时：额度用完了、建议先用……）；
/// 点一下选它
private struct PickRow: View {
    let account: LaunchAccount
    let status: AccountStatus?
    let picked: Bool
    let now: Double
    let pick: () -> Void
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        // 同模板那一行
        let below = size.isAccessibilitySize
        Button(action: pick) {
            HStack(alignment: below ? .top : .center, spacing: 12) {
                VStack(spacing: 8) {
                    if let status {
                        AccountAvatar(account: status, size: 30)
                    } else {
                        Glyph(systemName: "person.fill")
                    }
                    if below { PickMark(picked: picked) }
                }
                VStack(alignment: .leading, spacing: 3) {
                    TagLine {
                        Text(Texts.nonEmpty(account.name) ?? "账号").font(.body.weight(.medium)).foregroundStyle(.primary).oneLine()
                        if let s = status, !s.plan.isEmpty { PlanBadge(plan: s.plan, tier: s.tier) }
                    }
                    if let s = status {
                        MoodLine(mood: AccountMood(s, now: now), prefix: s.isAPI ? "第三方 API" : nil, now: now)
                    }
                }
                Spacer(minLength: below ? 0 : 6)
                if !below { PickMark(picked: picked) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }
}

/// 没有头像时的灰圆（模板、不在「账号」页里的账号）
private struct Glyph: View {
    let systemName: String

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: 30, height: 30)
            .background(Circle().fill(Color(uiColor: .systemGray).opacity(0.6)))
            .accessibilityHidden(true)
    }
}
