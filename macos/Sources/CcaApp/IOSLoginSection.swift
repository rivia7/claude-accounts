import SwiftUI

/// 账号页的「iOS 登录」一节（PROTOCOL 4.15）：通过 Swipt 在绑定、Team 指定或解析出的远程 iPhone 上打开登录页（Apple 邮箱默认 Safari，
/// 其余邮箱默认 Chrome），完成授权后自动回传授权码并锁屏。同一个邮箱的 Claude、ChatGPT、Gemini 账号共用同一份配置。Team 写好了怎么连手机的，
/// 登录它给的账号时直接照它的；还要人做点什么的（同意运行它的设备解析程序、改掉这台 Mac 上自己配的）另有一行说清楚。
struct IOSLoginSection: View {
    @Environment(AppModel.self) private var model
    let account: Account
    private let confirmRemoveDefault = State(initialValue: false)

    var body: some View {
        let ios = account.iosLogin
        let defaults = model.state?.config?.iosLogin
        let team = model.iosTeamHost(account)
        let busy = model.activity(account.ref) != nil
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("iOS 登录") {
                if ios?.ready == true {
                    SectionAction("在 iOS 上登录…", systemImage: "iphone.and.arrow.forward") {
                        model.reloginOnIOS(account)
                    }
                    .disabled(busy)
                    .help("通过 Swipt 在对应的 iPhone 上打开登录页并自动回传授权码")
                }
                configMenu(ios: ios, defaults: defaults, team: team, busy: busy)
            }
            statusRow(ios: ios, team: team)
            if let team { teamRow(team, bound: ios?.isAccountSpecific == true, busy: busy) }
        }
        .confirmationDialog("移除全局 iOS 连接设置？", isPresented: Binding(get: { confirmRemoveDefault.wrappedValue },
                                                                    set: { confirmRemoveDefault.wrappedValue = $0 }), titleVisibility: .visible) {
            Button("移除全局设置", role: .destructive) { model.iosForget(account.ref, scope: .default) }
            Button("取消", role: .cancel) {}
        } message: {
            Text("控机 SSH、配置目录和外部设备解析程序会被清除（单独绑定过设备名的账号保留）。"
                 + (defaults?.teams?.isEmpty == false ? "Team 给的账号之后照 Team 写好的连。" : ""))
        }
    }

    @ViewBuilder
    private func configMenu(ios: IOSLoginConfig?, defaults: IOSLoginDefaults?, team: IOSTeamHost?, busy: Bool) -> some View {
        Menu {
            Button(ios?.isAccountSpecific == true ? "更换这个账号绑定的 iOS 设备…"
                   : ios?.isTeamPhone == true ? "在这台 Mac 上改用别的 iOS 设备…" : "给这个账号绑定 iOS 设备…") {
                model.iosBind(account)
            }
            Button("配置全局 Swipt 连接与解析器…") {
                model.iosSetup(tool: account.tool)
            }
            if ios?.ready == true {
                Divider()
                Button("测试 iOS 设备连接") {
                    model.iosTest(account.ref)
                }
                Button(ios?.auto == true ? "关闭登录时默认走 iOS 设备" : "开启登录时默认走 iOS 设备") {
                    model.iosAuto(account.ref, on: !(ios?.auto == true))
                }
                if let screen = defaults?.screen {
                    Button(screen ? "登录时不显示手机画面（所有账号）" : "登录时显示手机的实时画面（所有账号）") {
                        model.iosScreen(account.ref, on: !screen)
                    }
                }
                if let helper = defaults?.helper { helperMenu(helper) }
            }
            if ios?.isAccountSpecific == true {
                Divider()
                Button(ios?.team.map { "移除绑定，改回 Team 指定的 \($0.device)" } ?? "移除这个账号的设备绑定", role: .destructive) {
                    model.iosForget(account.ref, scope: .account)
                }
            }
            if defaults?.host.isEmpty == false {
                Divider()
                Button("移除全局 Swipt 连接设置…", role: .destructive) {
                    confirmRemoveDefault.wrappedValue = true
                }
            }
            // 同意过的：自己配的就是同一个程序时不靠这份同意，它在手机接着的那台 Mac 上的不用同意
            if let team, team.state == .used, team.host.resolver != nil, !team.host.resolverOverSSH, defaults?.host.resolver == nil {
                Divider()
                Button("不再运行「\(team.name)」的设备解析程序", role: .destructive) {
                    model.iosForget(account.ref, scope: .team(team.id))
                }
            }
        } label: {
            Label((ios?.source ?? "none") == "none" ? "绑定设备…" : "配置", systemImage: "gearshape")
        }
        .glassMenu()
        .disabled(busy)
        .help("配置通过 Swipt 远程操控 iPhone 完成 OAuth 登录（三种工具共用）")
    }

    /// 登录的脚本没走完时请谁看着屏幕接着做。没有登录着的 Gemini 账号、也没选过时没有可选的，不给；选着的那个退出登录了照样列着（到时候 cca 会问）
    @ViewBuilder
    private func helperMenu(_ now: IOSHelper) -> some View {
        let accounts = model.iosHelpers
        if !accounts.isEmpty || now != .ask {
            Menu(Texts.iosHelperMenu) {
                // 它的标题是菜单里那几项上面的一行说明
                Picker(Texts.iosHelperNote, selection: Binding(get: { now }, set: { model.setIOSHelper(account.ref, $0) })) {
                    Text(Texts.iosHelper(.ask)).tag(IOSHelper.ask)
                    ForEach(accounts) { a in
                        Text(Texts.iosHelper(.account(a.key), name: a.displayName)).tag(IOSHelper.account(a.key))
                    }
                    if case .account(let key) = now, !accounts.contains(where: { $0.key == key }) {
                        Text(Texts.iosHelper(now, name: model.account(AccountRef(tool: .agy, key: key))?.displayName) + "（现在没登录）").tag(now)
                    }
                    Text(Texts.iosHelper(.off)).tag(IOSHelper.off)
                }
                .pickerStyle(.inline)
            }
        }
    }

    /// Team 写的怎么连手机，还要人做点什么才照它来。单独绑定了设备的账号不经它的设备解析程序，只说自己配的盖住了它
    @ViewBuilder
    private func teamRow(_ team: IOSTeamHost, bound: Bool, busy: Bool) -> some View {
        if let say = Texts.iosTeamHost(team), !bound || team.state == .own {
            InfoRow(Text(say), systemImage: team.state == .own ? "person.2" : "hand.raised", tint: team.state == .own ? nil : .orange) {
                switch team.state {
                case .ask:
                    RowAction("同意运行…", systemImage: "checkmark.shield") { model.iosImport(account.ref, team) }
                        .help("先看清楚是哪个程序；「\(team.name)」的管理员换了路径会再问一次")
                case .missing:
                    RowAction("填它的路径…", systemImage: "pencil") { model.iosSetup(tool: account.tool) }
                        .help("这台 Mac 上的设备解析程序放在别的地方时填")
                case .own:
                    RowAction("改用 Team 的…", systemImage: "square.and.arrow.down") { model.iosImport(account.ref, team) }
                        .help("去掉这台 Mac 上自己配的，照「\(team.name)」写好的连（各个账号单独绑定的设备不变）")
                case .used:
                    EmptyView()
                }
            }
            .disabled(busy)
        }
    }

    @ViewBuilder
    private func statusRow(ios: IOSLoginConfig?, team: IOSTeamHost?) -> some View {
        let ready = ios?.ready == true
        InfoRow(Text(Self.statusText(ios, team)), systemImage: ready ? "iphone" : "iphone.slash") {
            if let ios, ios.ready {
                Tag(text: ios.browserLabel)
                Tag(text: ios.isAccountSpecific ? "单独绑定" : ios.isTeamPhone ? "Team 指定" : "自动解析")
                if !ios.auto {
                    Tag(text: "仅手动")
                }
            }
        } actions: {
            EmptyView()
        }
    }

    private static func statusText(_ ios: IOSLoginConfig?, _ team: IOSTeamHost?) -> String {
        guard let ios, ios.source != "none" else {
            if let team { return "「\(team.name)」写好了怎么连手机，还没给这个账号指定是哪台：请管理员指定，或者自己绑定一台" }
            return "未配置：绑定 Swipt 管理的 iPhone 后，登录时可在手机 Safari（@icloud.com）或 Chrome（其他邮箱）完成授权并自动回传授权码"
        }
        let target: String
        if ios.isAccountSpecific, let dev = nonEmpty(ios.device) {
            target = "使用 iOS 设备 \(dev) 上的 \(ios.browserLabel) 完成登录" + (ios.team.map { "（Team「\($0.name)」指定的是 \($0.device)）" } ?? "")
        } else if let t = ios.team, ios.isTeamPhone {
            target = "使用 Team「\(t.name)」指定的 iOS 设备 \(t.device) 上的 \(ios.browserLabel) 完成登录"
        } else {
            target = "登录时由外部解析程序匹配对应的 iOS 设备（默认用 \(ios.browserLabel)）"
        }
        let via = nonEmpty(ios.ssh).map { "，经控机 \($0)" } ?? ""
        let mode = ios.auto ? "；点「登录…」时默认使用" : "；仅在选「在 iOS 上登录…」或命令行加 --ios 时使用"
        return target + via + mode
    }
}
