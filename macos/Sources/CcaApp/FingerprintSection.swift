import SwiftUI

/// 模型检测（查「降智」，PROTOCOL 3.6）：旗舰、次旗舰两个系列各一行（结论的小标签、回答像哪个模型），下面是什么时候在哪台设备上检测的、
/// 几点以后可以再检测；标题上的「检测模型」请 cca 检测这个账号（几分钟，不挡这个账号别的操作）。正在检测（这里点的，或者 cca 说的
/// `fingerprint_busy`：终端里的、自动检测的、别的设备上的）、2 小时内检测过（`next_epoch`）时按钮是灰的。没检测过时说一句检测什么。
/// 结论和间隔都由 cca 定，这里只照着说、上色（Texts.fingerprintVerdict、Palette.fingerprint）。
struct FingerprintSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let a = account
        let running = model.fingerprinting[a.ref]
        VStack(alignment: .leading, spacing: 14) {
            SectionHeader("模型检测") {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    let wait = Texts.fingerprintWait(a.fingerprint, busy: a.fingerprintBusy, now: context.date.timeIntervalSince1970)
                    GlassRow {
                        SectionAction(running == nil && a.fingerprintBusy == nil ? "检测模型" : "检测中…", systemImage: "brain.head.profile") {
                            model.checkModels(a.ref)
                        }
                        .disabled(!a.can.fingerprint || running != nil || wait != nil || model.phase != .ready)
                        .help(wait ?? Texts.fingerprintAbout(a.tool, auto: !a.isAPI))
                    }
                }
            }
            if let since = running {
                TimelineView(.periodic(from: .now, by: 15)) { context in
                    Label(Texts.fingerprintRunning(since: since, now: context.date), systemImage: "hourglass")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            } else if let busy = a.fingerprintBusy {
                TimelineView(.periodic(from: .now, by: 15)) { context in
                    Label(Texts.fingerprintBusy(busy, now: context.date), systemImage: "hourglass")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            }
            if let r = a.fingerprint, !r.models.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(r.models) { m in FingerprintRow(entry: m) }
                }
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    Text(Texts.fingerprintFooter(r, now: context.date.timeIntervalSince1970))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else if running == nil, a.fingerprintBusy == nil {
                Text("还没检测过。" + Texts.fingerprintAbout(a.tool, auto: !a.isAPI))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// 一个系列：名字、结论的小标签、后面的说明（回答像哪个模型、cca 的说明）
private struct FingerprintRow: View {
    let entry: FingerprintModel

    var body: some View {
        let m = entry
        let v = m.shownVerdict
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(m.label)
                .font(.callout.weight(.medium))
                .frame(minWidth: 56, alignment: .leading)
            Tag(text: Texts.fingerprintVerdict(v), color: Palette.fingerprint(v, tentative: m.tentative))
                .font(.callout)
            Text(Texts.fingerprintDetail(m))
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}
