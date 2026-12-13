import SwiftUI

/// 模型检测（查「降智」，PROTOCOL 3.6）：旗舰、次旗舰两个系列各一行（结论和回答像要的模型的比例、像哪个模型），下面是百分比是什么、
/// 什么时候在哪台设备上检测的、几点以后可以再检测；标题上的「检测模型」请 cca 检测这个账号（几分钟，不挡这个账号别的操作；这台电脑上
/// 一次只检测一个账号，前面有在检测的就排队）。正在检测、排着队（这里点的，或者 cca 说的 `fingerprint_busy`：终端里的、自动检测的、
/// 别的设备上的）、2 小时内检测过（`next_epoch`）时按钮是灰的。没检测过时说一句检测什么。
/// 结论和间隔都由 cca 定，这里只照着说、上色（Texts.fingerprintVerdict、Palette.fingerprint）。Team 给的账号、这台电脑是那个 Team 的成员时
/// （`can_why.fingerprint` 是 team_admin）只在管理员设备上检测：按钮灰着，说是哪个 Team 给的，结论是经 Team 同步过来的
struct FingerprintSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let a = account
        let running = model.fingerprinting[a.ref]
        let busy = a.fingerprintBusy
        let adminOnly = a.canWhy["fingerprint"] == .teamAdmin ? Texts.fingerprintAdmin(team: teamName(a)) : nil
        VStack(alignment: .leading, spacing: 14) {
            SectionHeader("模型检测") {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    let wait = Texts.fingerprintWait(a.fingerprint, busy: busy, now: context.date.timeIntervalSince1970)
                    SectionAction(running == nil && busy == nil ? "检测模型" : busy?.queued == true ? "排队中…" : "检测中…",
                                  systemImage: "brain.head.profile") {
                        model.checkModels(a.ref)
                    }
                    .disabled(!a.can.fingerprint || running != nil || wait != nil || model.phase != .ready)
                    .help(wait ?? adminOnly ?? Texts.fingerprintAbout(a.tool, auto: !a.isAPI, threshold: model.fingerprintThreshold?.percent(a.tool)))
                }
            }
            // 这台电脑上的以 cca 说的为准（排着队、什么时候真的开始的）；cca 还没说的（刚点）照这里点的时间
            if let b = busy, b.here || running == nil {
                TimelineView(.periodic(from: .now, by: 15)) { context in
                    Label(Texts.fingerprintBusy(b, now: context.date), systemImage: b.queued ? "clock" : "hourglass")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            } else if let since = running {
                TimelineView(.periodic(from: .now, by: 15)) { context in
                    Label(Texts.fingerprintRunning(since: since, now: context.date), systemImage: "hourglass")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            }
            if let r = a.fingerprint, !r.models.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(r.models) { m in FingerprintRow(entry: m) }
                }
                if let scale = Texts.fingerprintScale(r) {
                    Text(scale)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    Text(Texts.fingerprintFooter(r, now: context.date.timeIntervalSince1970))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let adminOnly {
                    Text(adminOnly)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else if running == nil, busy == nil {
                Text("还没检测过。" + (adminOnly ?? Texts.fingerprintAbout(a.tool, auto: !a.isAPI, threshold: model.fingerprintThreshold?.percent(a.tool))))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// 账号是哪个 Team 给的（Team 的名字；state 里没有这个 Team、没有名字的是 nil）
    private func teamName(_ a: Account) -> String? {
        a.team.flatMap { t in model.teams.first { $0.id == t }?.name }.flatMap { $0.isEmpty ? nil : $0 }
    }
}

/// 一个系列：名字、结论的小标签（带着回答像要的模型的比例）、后面的说明（阈值、回答像哪个模型、cca 的说明）
private struct FingerprintRow: View {
    let entry: FingerprintModel

    var body: some View {
        let m = entry
        let v = m.shownVerdict
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(m.label)
                .font(.callout.weight(.medium))
                .frame(minWidth: 56, alignment: .leading)
            Tag(text: Texts.fingerprintLabel(m), color: Palette.fingerprint(v))
                .font(.callout)
            Text(Texts.fingerprintDetail(m))
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}
