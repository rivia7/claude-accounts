import SwiftUI

/// 账号详情页的「风控评估」一节（仅官方账号、有 `account.risk` 时展示）：
/// 展示单账号 0–100 风险评分、疑似封禁确认/消除提示条、命中风险因子与整改建议、最高关联同工具账号，以及手动标记/解除封号防连坐入口。
struct RiskSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        if let rk = account.risk {
            VStack(alignment: .leading, spacing: 14) {
                SectionHeader("风控评估") {
                    HStack(spacing: 8) {
                        Tag(text: Texts.riskBadgeText(rk), color: Palette.risk(rk))
                        if model.riskAvailable {
                            Button("全部关联图谱") { model.selection = .risk }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                        }
                        if rk.banned {
                            Button("解除封号墓碑") {
                                model.unbanRiskTarget(tool: account.tool, target: account.key, label: account.displayName)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .disabled(model.riskBusy)
                        } else {
                            Button("标记封号…") {
                                model.markAccountBanned(account.ref)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .disabled(model.riskBusy)
                            .help("确认该账号已被官方封禁时，立下 30 天脱敏封号墓碑：强拦同工具账号复用其烧毁出口、隔离近期活跃仓库，并向关联存活号发出防连坐提醒")
                        }
                    }
                }

                if let sus = rk.suspect, !rk.banned {
                    Banner(systemImage: "exclamationmark.shield.fill", tint: .red,
                           title: "检测到疑似封禁报错（\(sus.code)）",
                           message: "\(sus.detail)。若核实账号已被封禁，请立即开启 30 天防连坐保护，阻止其他账号误踩同一烧毁出口或仓库导致连环封禁。") {
                        Button("误报，消除标记") {
                            model.unbanRiskTarget(tool: account.tool, target: account.key, label: account.displayName)
                        }
                        .buttonStyle(.bordered)
                        .disabled(model.riskBusy)
                        Button("确认被封（开启防连坐）") {
                            model.markAccountBanned(account.ref)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(.red)
                        .disabled(model.riskBusy)
                    }
                }

                if rk.factors.isEmpty {
                    Text("当前未发现显著风险因子（出口环境、会话并发频率与跨账号隔离状态正常）。")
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
                        Text("同工具关联账号（最高关联 \(rk.maxLinkPct)%）")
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
