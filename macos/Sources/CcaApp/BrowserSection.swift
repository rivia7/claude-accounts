import SwiftUI

/// 账号页「浏览器资料」一节（`can.browser`：macOS 上的官方账号，PROTOCOL 2.2、4.4b）：这个账号专属的 Chrome 一直用的那一份资料——编号、
/// 在哪台设备上建的、从哪台 Mac 导入的，这台 Mac 上的几份备份（最新的在前，每份右边「恢复…」），最后一行是换一台 Mac 用的「导出…」「导入…」。
/// 标题上是「备份」。备份、恢复是无交互命令（恢复要同意：cca 发 consent，App 弹窗问）；导出、导入先用保存 / 打开面板选文件，再是提问会话
/// （口令在 App 里问）。都要先退出这个账号的 Chrome：开着时 cca 说（`browser_open`），App 照它的话提示。
struct BrowserSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let a = account
        let b = a.browser
        let working = model.browserWorking[a.ref]
        let busy = working != nil || model.activity(a.ref) != nil || model.flow != nil
        let now = Date().timeIntervalSince1970
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(Texts.browserTitle) {
                if let working {
                    HStack(spacing: 6) {
                        ProgressView().controlSize(.small)
                        Text(working).font(.callout).foregroundStyle(.secondary)
                    }
                }
                SectionAction("备份", systemImage: "externaldrive.badge.plus") { model.browserBackup(a.ref) }
                    .disabled(busy || b?.used != true)
                    .help(b?.used == true ? Texts.browserBackupHelp : Texts.browserNotUsedHelp)
            }
            InfoRow(Text("这份资料"), systemImage: "person.crop.square", value: {
                Text(Texts.browserProfile(b, now: now)).foregroundStyle(b?.id == nil ? .secondary : .primary)
            }) { EmptyView() }
            if let from = b?.from {
                InfoRow(Text("从哪来"), systemImage: "arrow.down.doc", value: { Text(Texts.browserOrigin(from, now: now)) }) { EmptyView() }
            }
            if let backups = b?.backups, !backups.isEmpty {
                ForEach(backups) { bk in
                    InfoRow(Text(Texts.browserBackupWhen(bk, now: now)), systemImage: bk.auto == nil ? "externaldrive" : "clock.arrow.circlepath",
                            value: { Text(Texts.browserBackupNote(bk)).foregroundStyle(.secondary) }) {
                        RowAction("恢复…", systemImage: "arrow.uturn.backward") { model.browserRestore(a.ref, backup: bk.id) }
                            .disabled(busy)
                            .help(Texts.browserRestoreHelp)
                    }
                }
            } else {
                InfoRow(Text("备份"), systemImage: "externaldrive", value: {
                    Text("还没有，每个账号最多留 \(b?.keep ?? 5) 份").foregroundStyle(.secondary)
                }) { EmptyView() }
            }
            InfoRow(Text("换一台 Mac"), systemImage: "macbook.and.iphone", value: { EmptyView() }) {
                RowAction("导出…", systemImage: "square.and.arrow.up") { model.browserExport(a) }
                    .disabled(busy || b?.used != true)
                    .help(b?.used == true ? Texts.browserExportHelp : Texts.browserNotUsedHelp)
                RowAction("导入…", systemImage: "square.and.arrow.down") { model.browserImport(a) }
                    .disabled(busy)
                    .help(Texts.browserImportHelp)
            }
            if b?.teamProfile == true {
                InfoRow(Text("Team 云端同步"), systemImage: "icloud.and.arrow.up", value: {
                    Text(Texts.browserCloudStatus(b, now: now)).foregroundStyle(.secondary)
                }) {
                    RowAction("上传", systemImage: "icloud.and.arrow.up") { model.browserPush(a.ref) }
                        .disabled(busy || b?.used != true)
                        .help(b?.used == true ? Texts.browserPushHelp : Texts.browserNotUsedHelp)
                    RowAction("恢复…", systemImage: "icloud.and.arrow.down") { model.browserPull(a.ref) }
                        .disabled(busy)
                        .help(Texts.browserPullHelp)
                }
            }
            Text(Texts.browserNote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
