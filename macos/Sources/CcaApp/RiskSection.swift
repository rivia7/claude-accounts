import SwiftUI

/// 账号详情页的「账号风控」一节（仅官方账号、有 `account.risk` 时展示）：风险评分（0–100）、疑似封号时的确认和误报、
/// 每条原因和建议、关联度最高的几个账号，手动标记和撤销封号。
struct RiskSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        if let rk = account.risk {
            VStack(alignment: .leading, spacing: 14) {
                SectionHeader(Texts.riskTitle) {
                    HStack(spacing: 8) {
                        Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
                        if model.riskAvailable {
                            Button("查看全部账号") { model.selection = .risk }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                        }
                        if rk.banned {
                            Button("撤销封号标记") {
                                model.unbanRiskTarget(tool: account.tool, target: account.key, label: account.displayName)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .disabled(model.riskBusy)
                        } else {
                            Button("标记为已封号…") {
                                model.markAccountBanned(account.ref)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .disabled(model.riskBusy)
                            .help("账号确实被封了再标记：30 天内其他账号不能用它的出口，在它最近的项目里换账号会先提醒，避免一起被封")
                        }
                    }
                }

                if let sus = rk.suspect, !rk.banned {
                    Banner(systemImage: "exclamationmark.shield.fill", tint: .red,
                           title: "这个账号可能被封了",
                           message: "\(sus.detail)。确认被封就标记一下：30 天内其他账号不能用它的出口，避免一起被封。") {
                        Button("误报") {
                            model.unbanRiskTarget(tool: account.tool, target: account.key, label: account.displayName)
                        }
                        .buttonStyle(.bordered)
                        .disabled(model.riskBusy)
                        Button("确认被封…") {
                            model.markAccountBanned(account.ref)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(.red)
                        .disabled(model.riskBusy)
                    }
                }

                if rk.factors.isEmpty {
                    Text("没有发现风险：出口、使用频率、和其他账号的关联都正常。")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(rk.factors) { f in
                            HStack(alignment: .firstTextBaseline, spacing: 10) {
                                Tag(text: "+\(f.points) 分", color: f.hard || f.points >= 25 ? .red : .orange)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(f.title)
                                        .font(.callout.weight(.medium))
                                        .fixedSize(horizontal: false, vertical: true)
                                    if !f.advice.isEmpty {
                                        Text(f.advice)
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }
                        }
                    }
                }

                if !rk.linked.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("关联的账号（最高 \(rk.maxLinkPct)%）")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.secondary)
                        ForEach(rk.linked) { peer in
                            HStack(spacing: 8) {
                                Circle()
                                    .fill(peer.high ? Color.red : peer.pct >= 40 ? Color.orange : Color.secondary)
                                    .frame(width: 6, height: 6)
                                Button(peer.name) {
                                    model.show(AccountRef(tool: account.tool, key: peer.key))
                                }
                                .buttonStyle(.link)
                                .font(.callout)
                                Text("关联度 \(peer.pct)%")
                                    .font(.caption.weight(.medium))
                                    .foregroundStyle(peer.high ? .red : .secondary)
                                if !peer.summary.isEmpty {
                                    Text("· \(peer.summary)")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                }
                            }
                        }
                    }
                    .padding(.top, 2)
                }
            }
        }
    }
}
