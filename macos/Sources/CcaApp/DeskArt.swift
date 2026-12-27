import SwiftUI

// 总览里一个账号的插画：照账号的状态定画成什么样（人的姿势、显示器上演什么、犯不犯困）。怎么画、会动的几样怎么动见 ios/App/Views/DeskPainter.swift（和 iPhone App 共用）

extension Employee {
    var pose: DeskPose {
        switch mood {
        case .absent, .expired: return .away
        case .wrongPerson: return .stranger
        case .unwell: return .sweating
        case .resting: return .sleeping
        case .working: return .typing
        case .idle: return .relaxed
        }
    }

    var screen: DeskScreen {
        switch mood {
        case .absent: return .login(warn: false)
        case .wrongPerson, .expired: return .login(warn: true)
        case .unwell(let a): return .noSignal(severe: a.severe)
        case .resting: return .asleep
        case .working: return app && sessions > 0 ? .split : sessions > 0 ? .terminal : .chat
        case .idle: return .standby
        }
    }
}

/// 一个工位
struct DeskScene: View {
    let employee: Employee
    /// 让它动起来（窗口看得见、没开“减少动态效果”）
    let animate: Bool
    /// “几点回来”按这个时间算
    let now: Double

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let e = employee, a = e.account
        DeskStage(painter: DeskPainter(pose: e.pose, screen: e.screen, accent: a.lineColor, palette: OfficePalette(scheme),
                                       laptop: e.department == .contractors, drowsy: e.drowsy),
                  animate: animate, back: back) { BadgeAvatar(account: a, size: $0) }
    }

    /// 睡着时显示器上写几点回来
    private var back: String? {
        if case .resting(let until?) = employee.mood { return Texts.backTime(epoch: until, now: now) }
        return nil
    }
}
