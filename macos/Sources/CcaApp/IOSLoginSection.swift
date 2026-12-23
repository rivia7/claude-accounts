import SwiftUI

/// 账号页的「iOS 登录」一节（PROTOCOL 4.15）：通过 Swipt 在绑定或解析出的远程 iPhone 上打开登录页（Apple 邮箱默认 Safari，
/// 其余邮箱默认 Chrome），完成授权后自动回传授权码并锁屏。同一个邮箱的 Claude、ChatGPT、Gemini 账号共用同一份配置。
struct IOSLoginSection: View {
    @Environment(AppModel.self) private var model
    let account: Account
    private let confirmRemoveDefault = State(initialValue: false)

    var body: some View {
        let ios = account.iosLogin
        let defaults = model.state?.config?.iosLogin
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
                configMenu(ios: ios, defaults: defaults, busy: busy)
            }
            statusRow(ios: ios, busy: busy)
        }
        .confirmationDialog("移除全局 iOS 连接设置？", isPresented: Binding(get: { confirmRemoveDefault.wrappedValue },
                                                                    set: { confirmRemoveDefault.wrappedValue = $0 }), titleVisibility: .visible) {
            Button("移除全局设置", role: .destructive) { model.iosForget(account.ref, scope: .default) }
            Button("取消", role: .cancel) {}
        } message: {
            Text("控机 SSH、配置目录和外部设备解析程序会被清除（单独绑定过设备名的账号保留）。")
        }
    }

    @ViewBuilder
    private func configMenu(ios: IOSLoginConfig?, defaults: IOSLoginDefaults?, busy: Bool) -> some View {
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
            }
            if ios?.isAccountSpecific == true {
                Divider()
                Button(ios?.team.map { "移除绑定，改回 Team 指定的 \($0.device)" } ?? "移除这个账号的设备绑定", role: .destructive) {
                    model.iosForget(account.ref, scope: .account)
                }
            }
            if defaults?.configured == true, (defaults?.ssh != nil || defaults?.configHome != nil || defaults?.resolver != nil) {
                Divider()
                Button("移除全局 Swipt 连接设置…", role: .destructive) {
                    confirmRemoveDefault.wrappedValue = true
                }
            }
        } label: {
            Label(ios?.ready == true ? "配置" : "绑定设备…", systemImage: "gearshape")
        }
        .glassMenu()
        .disabled(busy)
        .help("配置通过 Swipt 远程操控 iPhone 完成 OAuth 登录（三种工具共用）")
    }

    @ViewBuilder
    private func statusRow(ios: IOSLoginConfig?, busy: Bool) -> some View {
        let ready = ios?.ready == true
        InfoRow(Text(statusText(ios)), systemImage: ready ? "iphone" : "iphone.slash") {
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

    private func statusText(_ ios: IOSLoginConfig?) -> String {
        guard let ios, ios.ready else {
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
