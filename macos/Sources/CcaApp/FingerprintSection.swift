import SwiftUI

/// 模型检测（查「降智」，PROTOCOL 3.6）：旗舰、次旗舰两个系列各一行（结论的小标签、像什么、几道题有效），下面是什么时候检测的、
/// 用的参考数据；标题上的「检测模型」请 cca 检测这个账号（几分钟，不挡这个账号别的操作）。没检测过时说一句检测什么、要多久。
/// 结论由 cca 判断，这里只照着说、上色（Texts.fingerprintVerdict、Palette.fingerprint）。
struct FingerprintSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let a = account
        let running = model.fingerprinting[a.ref]
        VStack(alignment: .leading, spacing: 14) {
            SectionHeader("模型检测") {
                GlassRow {
                    SectionAction(running == nil ? "检测模型" : "检测中…", systemImage: "brain.head.profile") { model.checkModels(a.ref) }
                        .disabled(!a.can.fingerprint || running != nil || model.phase != .ready)
                        .help(Texts.fingerprintAbout(a.tool))
                }
            }
            if let since = running {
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
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    Text(Texts.fingerprintFooter(r, now: context.date.timeIntervalSince1970))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else if running == nil {
                Text("尚未检测。" + Texts.fingerprintAbout(a.tool))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// 一个系列：名字、结论的小标签、后面的说明（像什么、最像哪个模型、几道题有效、cca 的说明）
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
