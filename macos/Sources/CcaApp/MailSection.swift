import SwiftUI

/// 账号页的「邮箱」一节（邮箱助手，PROTOCOL 4.11）：登录时发来的登录邮件一到转发的 Gmail，cca 就照它做——Claude 的（Anthropic 发的
/// 登录链接）在这个账号专属的浏览器里打开，ChatGPT、Antigravity 的（OpenAI、Google 发的验证码）复制到剪贴板。这一节让你配置收登录邮件的
/// Gmail（默认三种工具的账号共用，也能给这个账号单独配一个），并按需看最近的登录邮件、打开某一封 / 复制它的验证码。登录链接、验证码是
/// 一次性凭证，始终不交给 App：列表只有元数据和“样子”，打开、复制由 cca 自己完成。
/// 只有 cca 够新（`hello.mail`）、这个账号 `can.mail`（Claude）或 `can.mail_code`（ChatGPT、Antigravity，cca 3.8.1 起）时才显示。
struct MailSection: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motion
    let account: Account
    /// 展开后才按需拉登录邮件（不随开页自动拉，免得翻账号变慢）
    private let expanded = State(initialValue: false)
    /// 移除默认邮箱的确认（影响所有账号）
    private let confirmRemoveDefault = State(initialValue: false)
    /// 展开那些标题不像登录邮件的（默认折叠，免得正经的登录邮件被淹没）
    private let showNonLogin = State(initialValue: false)

    var body: some View {
        let mail = account.mail
        let snap = model.mailLists[account.ref]
        let loading = model.mailLoading.contains(account.ref)
        let configured = mail?.configured == true
        // 拉过一次（有缓存）或手动展开后才显示列表；没缓存的新账号页先折叠（不自动拉，翻账号不卡）
        let showList = configured && (expanded.wrappedValue || snap?.doc != nil || loading)
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader("邮箱") {
                if showList {
                    TimelineView(.periodic(from: .now, by: 30)) { context in
                        freshness(snap, loading: loading, now: context.date.timeIntervalSince1970)
                    }
                    SectionAction(loading ? "查询中…" : "刷新", systemImage: "arrow.clockwise") { model.refreshMail(account.ref) }
                        .disabled(loading)
                        .help("再查一次这个 Gmail 里最近的登录邮件")
                }
                configMenu(mail)
            }
            statusRow(mail)
            teamGmailStaleRow(mail)
            forwarderRow(mail)
            if showList {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    listContent(snap, loading: loading, now: context.date.timeIntervalSince1970)
                }
            } else if configured {
                Button {
                    expanded.wrappedValue = true
                    if model.mailLists[account.ref]?.doc == nil { model.refreshMail(account.ref) }
                } label: {
                    Label("查看最近的登录邮件", systemImage: "tray.and.arrow.down")
                        .labelStyle(FixedIconLabelStyle(iconWidth: RowMetrics.actionIconWidth, spacing: 6))
                }
                .buttonStyle(.glass)
                .controlSize(.regular)
                .help("连一次这个 Gmail，列出最近 24 小时的登录相关邮件（只读，不标已读）")
                .padding(.horizontal, 4)
            }
        }
        .confirmationDialog("移除默认邮箱？", isPresented: Binding(get: { confirmRemoveDefault.wrappedValue },
                                                           set: { confirmRemoveDefault.wrappedValue = $0 }), titleVisibility: .visible) {
            Button("移除默认邮箱", role: .destructive) { model.mailForget(account.ref, scope: .default) }
            Button("取消", role: .cancel) {}
        } message: {
            Text("所有用默认 Gmail 收登录邮件的账号都会受影响（单独配置过的账号不受影响）。")
        }
    }

    // MARK: 配置菜单

    @ViewBuilder
    private func configMenu(_ mail: MailConfig?) -> some View {
        let busy = model.activity(account.ref) != nil
        Menu {
            Button("配置默认邮箱（三种工具的账号共用）…") { model.mailSetup(nil, tool: account.tool) }
            if let tg = mail?.teamGmail {
                // Team 给的 Gmail：这台 Mac 上改不了（cca 不问，fail 的 mail_team）；以前单独配的、现在不算数的在状态行下面那一行清
                Text("这个账号的 Gmail 照 Team「\(nonEmpty(tg.teamName) ?? String(tg.team.prefix(8)))」的配置")
            } else {
                Button(mail?.isAccountSpecific == true ? "更换这个账号单独用的邮箱…" : "给这个账号单独配置邮箱…") { model.mailSetup(account.ref) }
                if mail?.isAccountSpecific == true {
                    Divider()
                    Button("改回默认邮箱", role: .destructive) { model.mailForget(account.ref, scope: .account) }
                } else if mail?.configured == true {
                    Divider()
                    Button("移除默认邮箱（所有账号）…", role: .destructive) { confirmRemoveDefault.wrappedValue = true }
                }
            }
            if let tf = mail?.teamForwarders {
                // Team 给的账号：信任哪些转发中转照 Team 的配置（下面那一行说是哪些），这里没有开关
                Divider()
                Text("转发中转照 Team「\(nonEmpty(tf.teamName) ?? String(tf.team.prefix(8)))」的配置")
            } else if mail?.configured == true {
                Divider()
                if mail?.trustsForwarder == true {
                    Button("更换信任的转发中转…") { model.mailTrustForwarder(account.ref) }
                    // 只是关掉一个设置（不删东西），不标成红色的破坏性操作；「改回默认邮箱」会删掉钥匙串里的密码，是红色的
                    Button("关闭信任转发中转") { model.mailTrustForwarderOff(account.ref) }
                } else {
                    Button("信任一个转发中转（不安全）…") { model.mailTrustForwarder(account.ref) }
                }
            }
        } label: {
            Label(mail?.configured == true ? "配置" : "配置邮箱…", systemImage: "gearshape")
        }
        .menuStyle(.button)
        .buttonStyle(.glass)
        .controlSize(.regular)
        .fixedSize()
        .disabled(busy)
        .help("配置收登录邮件的 Gmail（应用专用密码只存进这台 Mac 的钥匙串）")
    }

    // MARK: 状态行

    @ViewBuilder
    private func statusRow(_ mail: MailConfig?) -> some View {
        let icon = mail?.configured == true ? "envelope" : "envelope.badge"
        InfoRow(Text(statusText(mail)), systemImage: icon) {
            if mail?.teamGmail != nil {
                Tag(text: "Team 给的")
            } else if mail?.configured == true, mail?.isAccountSpecific == true {
                Tag(text: "单独配置")
            } else if mail?.configured == true {
                Tag(text: "默认")
            }
        } actions: {
            EmptyView()
        }
    }

    private func statusText(_ mail: MailConfig?) -> String {
        let code = account.can.mailCode   // ChatGPT、Antigravity：交出去的是验证码（复制到剪贴板）
        guard let mail, mail.configured, let user = nonEmpty(mail.user) else {
            return code ? "未配置：把这个账号的邮箱转发到一个 Gmail，登录时 \(Texts.mailVendor(account.tool)) 发来的验证码一到，cca 就把它复制到剪贴板"
                : "未配置：把这个账号的邮箱转发到一个 Gmail，登录时 cca 会在它专属的浏览器里打开登录邮件中的链接"
        }
        if let tg = mail.teamGmail { return Texts.mailTeamGmail(tg, auto: mail.auto, code: code) }
        let where_ = mail.isAccountSpecific ? "这个账号单独用 \(user) 收登录邮件" : "登录邮件走默认 Gmail \(user)"
        return where_ + Texts.mailAuto(mail.auto, code: code)
    }

    /// Team 给了 Gmail 的账号：这台 Mac 以前给它单独配过、现在不算数的那一个另起一行，可以清掉（`mail forget --account`）
    @ViewBuilder
    private func teamGmailStaleRow(_ mail: MailConfig?) -> some View {
        if let stale = mail?.teamGmail.flatMap(Texts.mailTeamGmailStale) {
            InfoRow(Text(stale), systemImage: "info.circle") {
                Button("清掉") { model.mailForget(account.ref, scope: .account) }
                    .buttonStyle(.glass)
                    .controlSize(.regular)
                    .disabled(model.activity(account.ref) != nil)
                    .help("删掉这台 Mac 以前给这个账号单独配的 Gmail（照 Team 给的以后它不再起作用）")
            }
        }
    }

    // MARK: 信任转发中转（不安全）

    /// 开了「信任转发中转」时的警示行：这个开关让 cca 放弃验发件方（Anthropic、OpenAI、Google）的签名、改信这个域名，所以一直显眼地提示，并给个「关掉」。
    /// Team 给的账号（cca 3.7.11 起有 `team_forwarders`）照 Team 的配置：见 `teamForwarderRows`
    @ViewBuilder
    private func forwarderRow(_ mail: MailConfig?) -> some View {
        if let tf = mail?.teamForwarders {
            teamForwarderRows(tf, configured: mail?.configured == true)
        } else if let fwd = nonEmpty(mail?.forwarder) {
            let busy = model.activity(account.ref) != nil
            InfoRow(Text("信任来自 \(fwd) 的转发（不安全）：这个中转重签了邮件，cca 没法再验 \(Texts.mailVendor(account.tool)) 的签名，只能信这个域名。只在你清楚它可信时才开着"),
                    systemImage: "exclamationmark.shield", tint: .orange) {
                Button("关闭") { model.mailTrustForwarderOff(account.ref) }
                    .buttonStyle(.glass)
                    .controlSize(.regular)
                    .disabled(busy)
                    .help("不再信任这个中转：发件人是它的登录邮件会重新被拦下")
            }
        }
    }

    /// Team 给的账号：信任哪些转发中转由 Team 的管理员定，这台 Mac 上改不了（没有开关、没有「关闭」）。信任着的一直显眼地说；
    /// 一个都不信的只在配置了邮箱时说一句。这台 Mac 以前登记过、现在不算数的另起一行，可以清掉（`mail trust-forwarder KEY off`）
    @ViewBuilder
    private func teamForwarderRows(_ tf: TeamForwarders, configured: Bool) -> some View {
        if !tf.domains.isEmpty {
            InfoRow(Text(Texts.mailTeamForwarders(tf, vendor: Texts.mailVendor(account.tool))), systemImage: "exclamationmark.shield", tint: .orange) { EmptyView() }
        } else if configured {
            InfoRow(Text(Texts.mailTeamForwarders(tf, vendor: Texts.mailVendor(account.tool))), systemImage: "checkmark.shield") { EmptyView() }
        }
        if let stale = Texts.mailTeamForwarderStale(tf) {
            InfoRow(Text(stale), systemImage: "info.circle") {
                Button("清掉") { model.mailTrustForwarderOff(account.ref) }
                    .buttonStyle(.glass)
                    .controlSize(.regular)
                    .disabled(model.activity(account.ref) != nil)
                    .help("删掉这台 Mac 以前给这个账号登记的转发中转（照 Team 的配置以后它不再起作用）")
            }
        }
    }

    // MARK: 登录邮件列表

    @ViewBuilder
    private func freshness(_ s: MailListSnapshot?, loading: Bool, now: Double) -> some View {
        if loading, s?.doc == nil {
            ProgressView().controlSize(.small)
        } else if let at = s?.fetchedEpoch {
            Text(Texts.agoPhrase(now - at) + "查询")
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
        }
    }

    @ViewBuilder
    private func listContent(_ s: MailListSnapshot?, loading: Bool, now: Double) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            // 硬错误（连不上 cca）
            if let e = s?.error {
                Banner(systemImage: "exclamationmark.triangle", tint: .orange, title: "无法查询登录邮件", message: e) { EmptyView() }
            }
            // 软错误（没配置、没密码、连不上 Gmail）
            if let err = s?.doc?.error {
                Banner(systemImage: "envelope.badge", tint: .orange, title: "无法查询这个 Gmail", message: err.text) {
                    if err.code == "no_password" || err.code == "not_configured" {
                        Button("配置…") { model.mailSetup(account.ref) }.buttonStyle(.borderedProminent).controlSize(.small)
                    }
                }
            } else if let doc = s?.doc {
                if doc.rows.isEmpty {
                    if loading {
                        ProgressView().controlSize(.small).padding(.vertical, 4)
                    } else {
                        Label("最近 24 小时里没有登录相关的邮件。在登录页上用邮箱登录，收到后点「刷新」", systemImage: "tray")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                } else {
                    // 标题不像登录邮件的（verdict.why == "subject"）默认折叠，免得把正经的登录邮件淹没
                    let loginRows = doc.rows.filter { !$0.isNonLogin }
                    let nonLoginRows = doc.rows.filter { $0.isNonLogin }
                    ForEach(loginRows) { row in
                        MailRowView(account: account, row: row, now: now)
                    }
                    if loginRows.isEmpty, !nonLoginRows.isEmpty {
                        Label("最近 24 小时的邮件都不像登录邮件", systemImage: "tray")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if !nonLoginRows.isEmpty {
                        nonLoginDisclosure(nonLoginRows, now: now)
                    }
                    if doc.truncated {
                        Text("只显示最近的 50 封").font(.caption).foregroundStyle(.secondary)
                    }
                }
            } else if loading {
                ProgressView().controlSize(.small).padding(.vertical, 4)
            }
            Text(account.can.mailCode ? "经 IMAP 只读：不改、不删、不标已读。验证码是一次性凭证，只放进这台 Mac 的剪贴板，这里只说它有几位"
                 : "经 IMAP 只读：不改、不删、不标已读。登录链接是一次性凭证，只交给这个账号的浏览器，这里只显示它的“样子”")
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 4)
    }

    /// 折叠起来的「非登录邮件」：一个展开/收起的按钮，展开后把它们列在下面。
    @ViewBuilder
    private func nonLoginDisclosure(_ rows: [MailRow], now: Double) -> some View {
        Button {
            withMotion(motion) { showNonLogin.wrappedValue.toggle() }
        } label: {
            Label(showNonLogin.wrappedValue ? "收起非登录邮件" : "显示 \(rows.count) 封非登录邮件",
                  systemImage: showNonLogin.wrappedValue ? "chevron.down" : "line.3.horizontal.decrease")
                .labelStyle(FixedIconLabelStyle(iconWidth: RowMetrics.actionIconWidth, spacing: 6))
                .font(.callout)
        }
        .buttonStyle(.plain)
        .foregroundStyle(.secondary)
        .padding(.top, 2)
        .help("标题不像登录邮件的（cca 按标题先筛掉的），默认折叠")
        if showNonLogin.wrappedValue {
            ForEach(rows) { row in
                MailRowView(account: account, row: row, now: now)
            }
        }
    }
}

/// 一封登录相关的邮件：时间、标题、核对结论；通过核对的给一个「在浏览器打开」（ChatGPT、Antigravity 的验证码是「复制验证码」）。
struct MailRowView: View {
    @Environment(AppModel.self) private var model
    let account: Account
    let row: MailRow
    let now: Double

    var body: some View {
        let busy = model.activity(account.ref) != nil
        let hasBrowser = model.toolState(account.tool)?.chrome ?? true
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 10) {
                verdictDot
                Text(row.subjectText)
                    .fontWeight(.medium)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if let folder = nonEmpty(row.folder) { Tag(text: folder) }
                if row.viaForwarder { Tag(text: "经可信中转（不安全）", color: .orange, systemImage: "exclamationmark.shield") }
                Spacer(minLength: 8)
                if let got = row.gotEpoch {
                    Text(Date(timeIntervalSince1970: got), format: .dateTime.month().day().hour().minute())
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                }
                if row.openable, let h = row.msg {
                    if row.givesCode {
                        // 验证码（ChatGPT、Antigravity）：cca 放进剪贴板，用不着浏览器
                        RowAction("复制验证码", systemImage: "doc.on.clipboard") { model.openMailMessage(account.ref, h) }
                            .disabled(busy)
                            .help("cca 重新取这封、再核对一遍，把里面的验证码复制到剪贴板（不在这里显示），在登录页上粘贴就行")
                    } else {
                        // 浏览器还没准备好也点得了：cca 说要先弄好，App 接着走安装引导（terminal 事件 browser_setup）
                        RowAction.web("在浏览器打开") { model.openMailMessage(account.ref, h) }
                            .disabled(busy)
                            .help(hasBrowser ? "cca 重新取这封、再核对一遍，在这个账号专属的浏览器里打开里面的登录链接"
                                  : "这个账号专属的浏览器还没装好：先一步步装上，再点一次就能打开")
                    }
                }
            }
            Text(detail)
                .font(.caption)
                .foregroundStyle(row.verdict.ok ? AnyShapeStyle(.secondary) : AnyShapeStyle(Color.orange))
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var verdictDot: some View {
        Circle()
            .fill(row.verdict.ok ? Color.green : Color.secondary.opacity(0.4))
            .frame(width: 8, height: 8)
            .accessibilityHidden(true)
    }

    /// 核对结论那一行：通过时说发件人和链接的样子；没通过说原因。
    private var detail: String {
        if row.verdict.ok {
            var parts: [String] = []
            if let from = row.from.first, !from.isEmpty { parts.append("发件人 " + from) }
            if let shape = nonEmpty(row.linkShape) { parts.append(shape) }
            if parts.isEmpty { parts.append("通过核对") }
            return "✓ " + parts.joined(separator: " · ")
        }
        return "✗ " + (nonEmpty(row.verdict.whyText) ?? "未通过核对")
    }
}
