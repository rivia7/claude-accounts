import CcaRemoteKit
import SwiftUI

// 总览里一个账号的插画：照账号的状态定画成什么样（人的姿势、显示器上演什么、犯不犯困）。怎么画、会动的几样怎么动见 DeskPainter.swift（和 Mac App 共用）。
// 画面参考办公室，界面上的字照实说（在用、空闲、额度用完、几点恢复、未登录、账号不符），不用比喻的词

/// 一个账号画成什么样（照 Mac App 的 Employee.pose、screen、drowsy：在用时总是在打字，有问题时问题照样记着）
struct DeskLook: Equatable {
    let pose: DeskPose
    let screen: DeskScreen
    let drowsy: Bool
    /// 额度用完了、几点恢复（显示器上写）
    let backAt: Double?

    init(_ a: AccountStatus, mood m: AccountMood) {
        var back: Double?
        if case .usedUp(let until) = m.trouble { back = until }
        if m.busy {
            pose = .typing
            // 旧版的宿主不说在用什么：当作只有命令行
            screen = a.appOpen && a.cliSessions > 0 ? .split : a.appOpen ? .chat : .terminal
            if case .usedUp = m.trouble { drowsy = true } else { drowsy = m.nearLimit }
            backAt = nil
            return
        }
        switch m.trouble {
        case .loggedOut?: (pose, screen) = (.away, .login(warn: false))
        case .expired?: (pose, screen) = (.away, .login(warn: true))
        case .wrongAccount?: (pose, screen) = (.stranger, .login(warn: true))
        case .exit?, .portClosed?: (pose, screen) = (.sweating, .noSignal(severe: true))
        case .wrongNode?: (pose, screen) = (.sweating, .noSignal(severe: false))
        case .usedUp?: (pose, screen) = (.sleeping, .asleep)
        case nil: (pose, screen) = (.relaxed, .standby)
        }
        drowsy = m.trouble == nil && m.nearLimit
        backAt = pose == .sleeping ? back : nil
    }
}

/// 一个工位
struct DeskScene: View {
    let account: AccountStatus
    let look: DeskLook
    /// 让它动起来（没开“减少动态效果”、没开低电量模式）
    let animate: Bool
    /// “几点恢复”按这个时间算
    let now: Double

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        DeskStage(painter: DeskPainter(pose: look.pose, screen: look.screen, accent: Self.accent(account), palette: OfficePalette(scheme),
                                       laptop: account.isAPI, drowsy: look.drowsy),
                  animate: animate, back: look.backAt.map { UsageText.backTime(epoch: $0, now: now) }) { AccountAvatar(account: account, size: $0, dot: false) }
    }

    /// 账号色（启动器的颜色，那台电脑给的）；没有时是中性的灰蓝
    static func accent(_ a: AccountStatus) -> Color {
        a.color.flatMap { Color(hexString: $0) } ?? Color(hex: 0x7A8699)
    }
}
