import CoreImage
import SwiftUI

/// 在 App 里问完的流程（提问会话，PROTOCOL 4.6）：cca 问一页，这里显示一页。问题、默认值、错误都是 cca 给的。
/// 在 iOS 设备上登录的不在这里：它有自己的窗口（PhoneLoginWindow）。
struct FlowSheet: View {
    @Environment(AppModel.self) private var model
    let flow: FlowModel

    var body: some View {
        FlowContent(flow: flow) { model.closeFlow(flow) }
            .frame(width: 436)
            .padding(22)
            .interactiveDismissDisabled(true)
    }
}

/// 流程现在的这一页：等着 cca、它问的、做完了要提醒的、没做成的。主窗口的弹层和在 iOS 设备上登录的窗口共用。
struct FlowContent: View {
    let flow: FlowModel
    /// 看过了（提醒页、失败页的「好」）
    let done: () -> Void

    var body: some View {
        switch flow.phase {
        case .working:
            if flow.handoff.onPhone { PhoneWorking(flow: flow) } else { FlowWorking(flow: flow) }
        case .asking(let e):
            if let c = e.confirmField {
                FlowConfirm(flow: flow, ask: e, field: c).id(e.seq)
            } else {
                FlowPage(flow: flow, ask: e).id(e.seq)
            }
        case .warned(let message, let warnings):
            FlowWarned(message: message, warnings: warnings, done: done)
        case .failed(let f):
            FailureContent(title: "未能完成：\(flow.handoff.title)", failure: f, terminal: flow.handoff.afterFailure,
                           terminalTitle: flow.handoff.onPhone ? "改在这台 Mac 上登录" : "改在终端里完成", done: done)
        }
    }
}

private struct FlowHeader: View {
    let title: String
    let message: String

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.title3.weight(.semibold))
            if !message.isEmpty {
                Text(message).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// 一页表单：一个或几个字段，“继续”交给 cca 校验，不合格的原因写在对应的输入框下面。
private struct FlowPage: View {
    let flow: FlowModel
    let ask: AskEvent
    @FocusState private var focus: String?

    /// 相邻的同一组放在一起（组名空着的不显示小标题）。
    private var sections: [(name: String, fields: [PromptField])] {
        var out: [(name: String, fields: [PromptField])] = []
        for f in ask.fields {
            if out.last?.name == f.section { out[out.count - 1].fields.append(f) } else { out.append((f.section, [f])) }
        }
        return out
    }

    private var fields: some View {
        VStack(alignment: .leading, spacing: 20) {
            ForEach(Array(sections.enumerated()), id: \.offset) { _, s in
                VStack(alignment: .leading, spacing: 12) {
                    if !s.name.isEmpty {
                        Text(s.name).font(.subheadline.weight(.semibold)).foregroundStyle(.secondary)
                    }
                    ForEach(s.fields) { f in
                        FlowField(flow: flow, field: f, focus: $focus)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            FlowHeader(title: nonEmpty(ask.title) ?? flow.handoff.title, message: ask.message)
            if ask.fields.count > 6 {   // 字段多的表单（账号表）自己滚动，弹层不会撑得比屏幕还高
                ScrollView { fields.padding(.trailing, 14) }
                    .frame(height: 440)
            } else {
                fields
            }
            HStack {
                if ask.displayOnly {   // 没有要回答的：cca 在等别处的事（另一台机器输入配对码），等到了自己换页、收场
                    ProgressView().controlSize(.small)
                }
                Spacer()
                SheetButtons {
                    // 在 iOS 设备上登录的是停掉整个登录（已经等了几分钟）：不给 Esc，在画面里敲键盘时容易碰到
                    Button(flow.handoff.onPhone ? "停止" : "取消") { flow.cancel() }
                        .keyboardShortcut(flow.handoff.onPhone ? nil : .cancelAction)
                    if !ask.displayOnly {
                        Button(nonEmpty(ask.submit) ?? "继续") { flow.submit() }
                            .keyboardShortcut(.defaultAction)
                            .buttonStyle(.glassProminent)
                            .disabled(!flow.canSubmit)
                    }
                }
            }
        }
        .onAppear {
            guard flow.picture == nil else { return }   // 旁边有手机的画面、要在那里操作：不把键盘抢到输入框里
            let typed: (PromptField) -> Bool = { $0.kind == .text || $0.kind == .secret }
            let first = ask.fields.first { !$0.error.isEmpty && typed($0) } ?? ask.fields.first.flatMap { typed($0) ? $0 : nil }
            DispatchQueue.main.async { focus = first?.id }
        }
        .onChange(of: flow.handsOn) { _, on in   // 问的时候画面还没开好：开好了把键盘让出来（输入框里已经在写的不动）
            if on, let id = focus, (flow.draft[id] ?? "").isEmpty { focus = nil }
        }
    }
}

private struct FlowField: View {
    let flow: FlowModel
    let field: PromptField
    var focus: FocusState<String?>.Binding

    var body: some View {
        let f = field
        VStack(alignment: .leading, spacing: 5) {
            if f.kind == .choice, f.style == "menu" {   // 一行：名字在左，弹出菜单在右
                HStack(spacing: 10) {
                    Text(f.label).lineLimit(1).truncationMode(.middle).help(f.label)
                    Spacer(minLength: 8)
                    FlowMenu(options: f.options, skip: f.optional ? nonEmpty(f.skip) ?? "不选" : nil,
                             selected: flow.draft[f.id] ?? "") { flow.draft[f.id] = $0 }
                }
            } else {
                if !f.label.isEmpty {
                    Text(f.label).font(.callout.weight(.medium))
                }
                control(f)
            }
            if !f.error.isEmpty {
                Label(f.error, systemImage: "exclamationmark.circle.fill")
                    .font(.caption)
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            } else if !f.hint.isEmpty {
                Text(f.hint).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder
    private func control(_ f: PromptField) -> some View {
        switch f.kind {
        case .secret:
            SecureField("", text: Binding(get: { flow.secret(f.id) }, set: { flow.setSecret(f.id, $0) }))
                .textFieldStyle(.roundedBorder)
                .focused(focus, equals: f.id)
                .onSubmit { flow.submit() }
        case .choice:
            FlowChoice(options: f.options, skip: f.optional ? nonEmpty(f.skip) ?? "先不选" : nil,
                       selected: flow.draft[f.id] ?? "") { flow.draft[f.id] = $0 }
        case .multi:
            FlowMulti(options: f.options, selected: flow.selected(f.id)) { flow.toggle(f.id, $0) }
        case .code:
            FlowCode(text: f.value)
        case .qr:
            FlowQR(text: f.value)
        default:
            TextField("", text: Binding(get: { flow.draft[f.id] ?? "" }, set: { flow.draft[f.id] = $0 }))
                .textFieldStyle(.roundedBorder)
                .focused(focus, equals: f.id)
                .onSubmit { flow.submit() }
        }
    }
}

/// 选择题的一行：名字，后面淡淡地写注记（已被谁使用）。
private struct FlowOptionRow: View {
    let symbol: String
    let label: String
    let note: String
    let isOn: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: symbol)
                    .foregroundStyle(isOn ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                Text(label)
                if !note.isEmpty {
                    Text(note).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, 3)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

private struct FlowChoice: View {
    let options: [PromptOption]
    /// 可以不选时，“不选”那一项的说法（答案是空的）。
    let skip: String?
    let selected: String
    let pick: (String) -> Void

    var body: some View {
        FlowOptionList(count: options.count, start: selected) {
            ForEach(options) { o in
                FlowOptionRow(symbol: selected == o.value ? "largecircle.fill.circle" : "circle", label: o.label, note: o.note,
                              isOn: selected == o.value) { pick(o.value) }
            }
            if let skip {
                FlowOptionRow(symbol: selected.isEmpty ? "largecircle.fill.circle" : "circle", label: skip, note: "",
                              isOn: selected.isEmpty) { pick("") }
            }
        }
    }
}

/// 一行里的弹出菜单（字段多的表单）。只有一个选项、没得选的（Team 的配置固定了）只显示它。
private struct FlowMenu: View {
    let options: [PromptOption]
    /// 可以不选时，“不选”那一项的说法（答案是空的）。
    let skip: String?
    let selected: String
    let pick: (String) -> Void

    var body: some View {
        if options.count == 1, skip == nil, selected == options[0].value {
            Text(options[0].label).foregroundStyle(.secondary)
        } else {
            Menu(current) {
                if let skip { item(skip, value: "") }
                ForEach(options) { o in item(o.note.isEmpty ? o.label : "\(o.label)   \(o.note)", value: o.value) }
            }
            .fixedSize()
        }
    }

    /// 收起时只显示选中的名字（注记留在展开的菜单里），账号名不会被挤掉。
    private var current: String {
        options.first { $0.value == selected }?.label ?? (selected.isEmpty ? skip ?? "选择…" : selected)
    }

    private func item(_ text: String, value: String) -> some View {
        Button {
            pick(value)
        } label: {
            if selected == value { Label(text, systemImage: "checkmark") } else { Text(text) }
        }
    }
}

/// 只显示的一个链接（和手机配对那一页）：画成二维码，手机上的 cca App（iPhone、Android）扫了就配对；下面写着链接，复制了在手机上粘贴也行
/// （同一个 Apple 账号的设备之间复制粘贴是通的）。
/// 二维码是系统自带的生成器画的（CoreImage），App 不联网、不经别人的服务。
private struct FlowQR: View {
    @Environment(AppModel.self) private var model
    let text: String

    var body: some View {
        VStack(spacing: 8) {
            QRImage(text: text)
            HStack(spacing: 8) {
                Text(text)
                    .font(.system(.caption, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .textSelection(.enabled)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Button("复制") { model.copy(text) }
                    .controlSize(.small)
            }
        }
        .frame(maxWidth: .infinity, alignment: .center)
    }
}

/// 一个链接画成的二维码，给手机上的 cca App 扫（和手机配对、会话的共享链接）。太长、画不出来的什么都不显示：下面写着的链接照样复制得了
struct QRImage: View {
    var size: CGFloat = 200
    /// 画好的二维码：建这个视图时算一次（等着人扫的时候那一页会重画很多遍，不每次都重新生成）
    private let code: CGImage?

    init(text: String, size: CGFloat = 200) {
        self.size = size
        code = Self.render(text)
    }

    /// 生成器出的是一个点一个像素的图：先按整数倍放大成位图（取最近的点，不插值——不然边是糊的），再交给界面；
    /// 容错选中等：屏幕上扫，不用为污损留余量。带着几个入口（Team 的入口）的链接长一些
    private static func render(_ text: String) -> CGImage? {
        guard !text.isEmpty, text.utf8.count <= 1024, let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        guard let out = filter.outputImage else { return nil }
        let big = out.samplingNearest().transformed(by: CGAffineTransform(scaleX: 12, y: 12))
        return CIContext(options: [.useSoftwareRenderer: true]).createCGImage(big, from: big.extent)
    }

    var body: some View {
        if let code {
            Image(decorative: code, scale: 1)
                .interpolation(.none)
                .resizable()
                .frame(width: size, height: size)
                .padding(10)
                .background(RoundedRectangle(cornerRadius: Radius.inner, style: .continuous).fill(.white))   // 深色外观下也是白底黑点：相机认得出
                .accessibilityLabel("给手机上的 cca App 扫的二维码")
        }
    }
}

/// 只显示、不用回答的一段配置（等宽字体，可以复制）。
private struct FlowCode: View {
    @Environment(AppModel.self) private var model
    let text: String

    /// 短的一行（配对码）：照着念、照着敲的，放大、居中；长的（一段配置、一行命令）是拿去粘贴的，小字、能滚动
    private var isShort: Bool { text.count <= 40 && !text.contains("\n") }

    var body: some View {
        VStack(alignment: .trailing, spacing: 6) {
            if isShort {
                Text(text)
                    .font(.system(size: 24, weight: .semibold, design: .monospaced))
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .center)
                    .padding(.vertical, 18)
                    .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(.quaternary.opacity(0.6)))
            } else {
                ScrollView {
                    Text(text)
                        .font(.system(.caption, design: .monospaced))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(8)
                }
                .frame(height: 130)
                .background(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(.quaternary.opacity(0.6)))
            }
            Button("复制") { model.copy(text) }
                .controlSize(.small)
        }
    }
}

private struct FlowMulti: View {
    let options: [PromptOption]
    let selected: Set<String>
    let toggle: (String) -> Void

    var body: some View {
        FlowOptionList(count: options.count) {
            ForEach(options) { o in
                FlowOptionRow(symbol: selected.contains(o.value) ? "checkmark.square.fill" : "square", label: o.label, note: o.note,
                              isOn: selected.contains(o.value)) { toggle(o.value) }
            }
        }
    }
}

/// 选项太多时列表自己滚动，弹层不会撑得比屏幕还高。
private struct FlowOptionList<Content: View>: View {
    let count: Int
    /// 一打开就滚到哪一项：现在选着的那个（节点、系统的版本这些很多项的，它常常在看不见的地方）
    var start: String? = nil
    @ViewBuilder let content: Content

    var body: some View {
        if count > 8 {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 2) { content }
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 240)
                .onAppear {
                    guard let start, !start.isEmpty else { return }
                    DispatchQueue.main.async { proxy.scrollTo(start, anchor: .center) }
                }
            }
        } else {
            VStack(alignment: .leading, spacing: 2) { content }
        }
    }
}

/// “是 / 否”的一页。默认“否”的（删除之类）回车不会同意。
private struct FlowConfirm: View {
    let flow: FlowModel
    let ask: AskEvent
    let field: PromptField

    var body: some View {
        let yesDefault = field.defaultValue.lowercased().hasPrefix("y")
        let warn = field.severity == .warn
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top, spacing: 12) {
                if warn {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.system(size: 26))
                        .foregroundStyle(.orange)
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text(nonEmpty(ask.title) ?? flow.handoff.title).font(.title3.weight(.semibold))
                    Text(field.label).fixedSize(horizontal: false, vertical: true)
                    if !ask.message.isEmpty {
                        Text(ask.message).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    if !field.detail.isEmpty {
                        Text(field.detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            HStack {
                Spacer()
                SheetButtons {
                    if yesDefault {
                        Button("否") { flow.confirm(false) }
                            .keyboardShortcut(.cancelAction)
                        Button("是") { flow.confirm(true) }
                            .keyboardShortcut(.defaultAction)
                            .buttonStyle(.glassProminent)
                    } else {
                        Button("是") { flow.confirm(true) }
                        Button("否") { flow.confirm(false) }
                            .keyboardShortcut(.defaultAction)
                            .buttonStyle(.glassProminent)
                    }
                }
            }
        }
        .onExitCommand { flow.confirm(false) }
    }
}

/// 等 cca：显示它最新的一行输出；等太久时可以停掉。
private struct FlowWorking: View {
    let flow: FlowModel

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            FlowHeader(title: flow.handoff.title, message: "")
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                ProgressView().controlSize(.small)
                Text(flow.stopping ? "正在停止…" : nonEmpty(flow.output) ?? "正在处理…")
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            TimelineView(.periodic(from: .now, by: 5)) { ctx in
                if !flow.stopping, ctx.date.timeIntervalSince(flow.workingSince) > 30 {
                    HStack {
                        Text("这一步比平时久。").font(.callout).foregroundStyle(.secondary)
                        Spacer()
                        Button("停止") { flow.stop() }
                            .buttonStyle(.glass)
                    }
                }
            }
        }
    }
}

/// 在 iOS 设备上登录、cca 在操作的时候（账号的名字在窗口的标题上）：做到哪了。本来就要几分钟，看着画面觉得不对随时能停。
private struct PhoneWorking: View {
    let flow: FlowModel

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            FlowHeader(title: flow.stopping ? "正在停止" : "正在登录",
                       message: flow.stopping ? "先给手机锁屏，好了这个窗口会自己关掉。"
                           : "要几分钟，可以先去做别的。关掉这个窗口登录也会接着做，要你操作时它会再出来。")
            if !flow.stopping {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    ProgressView().controlSize(.small)
                    Text(nonEmpty(flow.output) ?? "正在处理…")
                        .foregroundStyle(.secondary)
                        .lineLimit(6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                HStack {
                    Spacer()
                    Button("停止") { flow.stop() }
                        .buttonStyle(.glass)
                }
            } else {
                ProgressView().controlSize(.small)
            }
        }
    }
}

/// 做完了，但有要提醒的。
private struct FlowWarned: View {
    let message: String
    let warnings: [String]
    let done: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: "checkmark.circle.fill")
                    .font(.system(size: 26))
                    .foregroundStyle(.green)
                Text(message).font(.title3.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
            }
            ForEach(warnings, id: \.self) { w in
                Label(w, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            HStack {
                Spacer()
                Button("好", action: done)
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.glassProminent)
            }
        }
    }
}
