import Foundation

/// 账号专属的浏览器（`account.browser`，PROTOCOL 2.2、4.4b；cca 4.0.27 起，只给 `can.browser` 为真的账号）：打得开了没有、网站看到的是什么样的电脑、
/// 这份资料的编号、从哪台 Mac 导入的、这台 Mac 上的备份。cca 只读账号目录和 Team 的配置给的，App 不读资料目录。
struct BrowserProfile: Decodable, Sendable, Equatable {
    /// 现在拿哪个浏览器打开它；还打不开、旧版 cca 没有这一项是 nil
    var kind: BrowserKind?
    /// 这份资料的编号（16 个十六进制字符）：第一次经 cca 打开这个账号的浏览器时定下，改别名、恢复备份都不变，导入别的 Mac 的那一份时换成那一份的。
    /// 还没打开过是 nil
    var id: String?
    /// 按账号固定的 Apple Silicon 硬件档位摘要（如 `"Apple M4"`），恢复备份与跨 Mac 导出导入都跟着这份资料走；旧记录还没有时是 nil
    var chip: String?
    /// 定下的时间（Unix 秒）
    var createdEpoch: Double?
    /// 在哪台设备上定下的（主机名）
    var device: String?
    /// 从别的 Mac 导入的那一份：导出的设备、什么时候导出、什么时候导入的；没导入过是 nil
    var from: BrowserOrigin?
    /// 这台 Mac 上次存到云端、从云端恢复的时间（Unix 秒）；没有过是 nil
    var cloudSyncedEpoch: Double?
    /// 启用了独立浏览器（占 Team 的一个名额）：和 Team 里别的 Mac 之间导出、导入也不用设口令
    var teamProfile: Bool
    /// Team 的云端备份现在用得了哪些（`browser push` / `pull`）：付费的套餐才有；没有的是 nil
    var cloud: BrowserCloud?
    /// 用哪一版 CCA-Chromium、跟不跟着自动更新；用 Google Chrome 的、还打不开的、旧版 cca 没有这一项：nil
    var kernel: BrowserKernel?
    /// 用完自动和 Team 的云端同步（cca 4.1.1 起）：云端存得上的（`cloud` 是 `save`）才有；别的、旧版 cca 没有这一项：nil
    var sync: BrowserSync?
    /// 这台 Mac 给它备份（「全部备份」、「存到云端」，cca 4.1.2 起）：不是 Team 给的、给它的 Team 是这台建的；Team 给的、这台不是建 Team 的设备的是 false
    /// （只同步）。旧版 cca 没有这一项：nil，当作是（`backsUp`）
    var owner: Bool?
    /// 打得开了没有、还差哪一步（安装引导）；旧版 cca 没有这一项：nil（照 `can_why.web` 提示）
    var setup: BrowserSetup?
    /// 用着这台 Mac 上的 Google Chrome、能换成独立浏览器：差哪一步、怎么换（同 `setup` 的样子）；别的是 nil
    var offer: BrowserSetup?
    /// 网站看到的是什么样的电脑、和 Team 给这个账号定的一样不一样；用 Google Chrome 的、旧版 cca 没有这一项：nil
    var config: BrowserConfig?
    /// 资料目录里有没有东西（打开过、导入过）：没有时「备份」灰着
    var used: Bool
    /// 每个账号留几份备份（多了 cca 删最旧的）
    var keep: Int
    /// 这台 Mac 上的备份，最新的在前（只在这台 Mac 上恢复得了）
    var backups: [BrowserBackup]

    enum CodingKeys: String, CodingKey {
        case id, chip, device, from, used, keep, backups, setup, config, kind, offer, cloud, kernel, sync, owner
        case createdEpoch = "created_epoch"
        case cloudSyncedEpoch = "cloud_synced_epoch"
        case teamProfile = "team_profile"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.string(.id).flatMap { $0.isEmpty ? nil : $0 }
        chip = c.string(.chip).flatMap { $0.isEmpty ? nil : $0 }
        createdEpoch = c.double(.createdEpoch)
        device = c.string(.device).flatMap { $0.isEmpty ? nil : $0 }
        from = c.lossy(BrowserOrigin.self, .from)
        cloudSyncedEpoch = c.double(.cloudSyncedEpoch)
        teamProfile = c.bool(.teamProfile) ?? false
        // 4.1.0 的几个测试版没有这一项：启用了的都能存
        cloud = c.contains(.cloud) ? c.string(.cloud).flatMap(BrowserCloud.init) : teamProfile ? .save : nil
        kernel = c.lossy(BrowserKernel.self, .kernel)
        sync = c.lossy(BrowserSync.self, .sync)
        owner = c.bool(.owner)
        kind = c.lossy(BrowserKind.self, .kind)
        setup = c.lossy(BrowserSetup.self, .setup)
        offer = c.lossy(BrowserSetup.self, .offer)
        config = c.lossy(BrowserConfig.self, .config)
        used = c.bool(.used) ?? false
        keep = c.int(.keep) ?? 5
        backups = (c.lossyArray(BrowserBackup.self, .backups) ?? []).sorted { $0.atEpoch > $1.atEpoch }
    }

    /// 最新的那一份备份（没有是 nil）
    var latest: BrowserBackup? { backups.first }
    /// 没启用独立浏览器，用的是这台 Mac 上的 Google Chrome：没有固定的机型、配置
    var usesChrome: Bool { kind == .systemChrome }
    /// 能在这台 Mac 上换成独立浏览器（「更多」里的「换成独立浏览器…」）
    var canSwitch: Bool { offer?.canContinue == true }
    /// 这台 Mac 给它备份：「全部备份」算上它、「更多」里有「存到云端」
    var backsUp: Bool { owner != false }
}

/// Team 的云端备份用得了哪些（`browser.cloud`）
enum BrowserCloud: String, Sendable {
    /// 存得上、取得回来
    case save
    /// 套餐到期了、换成了免费版：只能取回以前存的
    case load
}

/// 用哪一版 CCA-Chromium（`browser.kernel`，cca 4.1.0 起；docs/dev/browser.md「内核的自动更新」）
struct BrowserKernel: Decodable, Sendable, Equatable {
    /// 下次打开用的版本
    var version: String
    /// 跟着自动更新；关了的一直用它停着的那一版（`cca [codex|agy] browser kernel auto off KEY`）
    var auto: Bool
    /// 停在旧版的：这台 Mac 上更新的是哪一版；别的是 nil
    var newer: String?

    enum CodingKeys: String, CodingKey { case version, auto, newer }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = c.string(.version) ?? ""
        auto = c.bool(.auto) ?? true
        newer = c.string(.newer).flatMap { $0.isEmpty ? nil : $0 }
    }
}

/// 账号的浏览器和 Team 的云端自动同步（`browser.sync`，cca 4.1.1 起；docs/dev/browser.md「自动同步」）：退出浏览器后存上去，打开前换上别的设备存的新一份
struct BrowserSync: Decodable, Sendable, Equatable {
    /// 在这台 Mac 上开着（默认）。关了的只在用户自己按「存到云端」「从云端恢复…」时才动（`cca [codex|agy] browser sync on|off KEY`）
    var auto: Bool
    /// 用过、还没存上去
    var pending: Bool
    /// 上一次为什么没存；存上了、关着的、还没存过的是 nil
    var note: BrowserSyncNote?

    enum CodingKeys: String, CodingKey { case auto, pending, note }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        auto = c.bool(.auto) ?? true
        pending = c.bool(.pending) ?? false
        note = c.lossy(BrowserSyncNote.self, .note)
    }
}

/// 自动同步上一次为什么没存（`browser.sync.note`）
struct BrowserSyncNote: Decodable, Sendable, Equatable {
    /// `newer`（浏览器开着时云端有了新的一份）、`behind`（别的设备存的为准）、`logged_out`（这里退出了登录）、4.1 的 `browser_*`（没网、太大这些）
    var code: String
    /// 给人看的一句话（cca 写好的，原样显示）
    var why: String
    var atEpoch: Double?

    enum CodingKeys: String, CodingKey {
        case code, why
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let why = c.string(.why), !why.isEmpty else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "note without why"))
        }
        self.why = why
        code = c.string(.code) ?? ""
        atEpoch = c.double(.atEpoch)
    }
}

/// 专属的浏览器打得开了没有、还差哪一步（`browser.setup`，换成独立浏览器的是 `browser.offer`；PROTOCOL 2.2、4.4b；docs/dev/browser.md「安装引导」）。没好时账号页说 `why`、给一个按钮，
/// 按了跑 `cca [codex|agy] browser setup KEY`：后面几步它自己接着做
struct BrowserSetup: Decodable, Sendable, Equatable {
    /// 都好了：`web`、登录时能打开它
    var ready: Bool
    /// 现在在哪一步
    var step: BrowserStep
    /// 下一步做什么；都好了是 nil
    var action: BrowserAction?
    /// 说的是哪个 Team（还没有是 nil）、它的名字、这台设备管得了它
    var team: String?
    var teamName: String?
    var admin: Bool
    /// 给人看的一句话：为什么、能怎么办（cca 写好的，原样显示）
    var why: String?
    /// 两步各做好了没有，照先后
    var steps: [BrowserStepState]

    enum CodingKeys: String, CodingKey {
        case ready, step, action, team, admin, why, steps
        case teamName = "team_name"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ready = c.bool(.ready) ?? false
        step = c.lossy(BrowserStep.self, .step) ?? .ready
        action = c.string(.action).flatMap { $0.isEmpty ? nil : BrowserAction(rawValue: $0) }
        team = c.string(.team).flatMap { $0.isEmpty ? nil : $0 }
        teamName = c.string(.teamName).flatMap { $0.isEmpty ? nil : $0 }
        admin = c.bool(.admin) ?? false
        why = c.string(.why).flatMap { $0.isEmpty ? nil : $0 }
        steps = c.lossyArray(BrowserStepState.self, .steps) ?? []
    }

    /// 还差几步
    var left: Int { steps.filter { !$0.done }.count }
    /// 在这台 Mac 上能接着做（成员的设备要请管理员的那些不能，App 不给按钮）
    var canContinue: Bool { !ready && action != nil && action != .ask }
}

/// 安装引导的一步（`browser.setup.steps[]`）
struct BrowserStepState: Decodable, Sendable, Equatable {
    var id: BrowserStep
    var done: Bool

    enum CodingKeys: String, CodingKey { case id, done }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.lossy(BrowserStep.self, .id) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "step without id"))
        }
        self.id = id
        done = c.bool(.done) ?? false
    }
}

/// 网站看到的是什么样的电脑、和 Team 给这个账号定的一样不一样（`browser.config`，PROTOCOL 2.2；docs/dev/browser.md「配置的同步」）
struct BrowserConfig: Decodable, Sendable, Equatable {
    var state: BrowserConfigState
    /// 哪个 Team 定的（名字）、第几版、什么时候、在哪台设备上定的；没给它定是 nil
    var team: String?
    var rev: Int?
    var atEpoch: Double?
    var by: String?
    /// 现在这一份是什么样的电脑；还没打开过是 nil
    var now: BrowserHardware?
    /// Team 定的那一份；和现在的一样、没有时是 nil
    var theirs: BrowserHardware?
    /// 这台 Mac 自己原来的那一份还留着，能换回去
    var ownKept: Bool
    /// 能给它指定机型和系统（`browser config set`）：现在是哪一个；不能的、旧版 cca 没有这一项：nil
    var pick: BrowserPick?

    enum CodingKeys: String, CodingKey {
        case state, team, rev, by, now, theirs, pick
        case atEpoch = "at_epoch"
        case ownKept = "own_kept"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = c.lossy(BrowserConfigState.self, .state).flatMap { $0.isKnown ? $0 : nil } ?? .none
        team = c.string(.team).flatMap { $0.isEmpty ? nil : $0 }
        rev = c.int(.rev)
        atEpoch = c.double(.atEpoch)
        by = c.string(.by).flatMap { $0.isEmpty ? nil : $0 }
        now = c.lossy(BrowserHardware.self, .now)
        theirs = c.lossy(BrowserHardware.self, .theirs)
        ownKept = c.bool(.ownKept) ?? false
        pick = c.lossy(BrowserPick.self, .pick)
    }
}

/// 给账号指定机型和系统时改的是哪一份（`browser.config.pick`）。能选的由 cca 在提问会话里列
struct BrowserPick: Decodable, Sendable, Equatable {
    /// 现在的机型（cca 的编号）、macOS 的版本；还没定下来、认不出的是 nil
    var model: String?
    var os: String?
    /// 改的是 Team 给它定的那一份：拿到这个账号的每台 Mac 下次打开时都换上（这台设备管得了那个 Team）；否则只改这台 Mac 的
    var team: Bool

    enum CodingKeys: String, CodingKey { case model, os, team }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        model = c.string(.model).flatMap { $0.isEmpty ? nil : $0 }
        os = c.string(.os).flatMap { $0.isEmpty ? nil : $0 }
        team = c.bool(.team) ?? false
    }
}

/// 一台电脑的样子（`browser.config.now` / `theirs`）：机型、芯片、几核（CPU、GPU）、内存、屏幕、系统版本、硬盘；认不出的是 nil
struct BrowserHardware: Decodable, Sendable, Equatable {
    var model: String?
    var chip: String?
    var cores: Int?
    /// GPU 的核数（同一款分 GPU 的核数时分得清；网站看不到）：旧版 cca 不给
    var gpuCores: Int?
    var memoryGB: Int?
    var screen: String?
    var os: String?
    var storageGB: Int?
    /// 用的是这台 Mac 的真实硬件（过验证；机型写的是「真实硬件」，没有屏幕、GPU 的核数）：旧版 cca 不给，是 false
    var host: Bool

    enum CodingKeys: String, CodingKey {
        case model, chip, cores, screen, os, host
        case gpuCores = "gpu_cores"
        case memoryGB = "memory_gb"
        case storageGB = "storage_gb"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        model = c.string(.model).flatMap { $0.isEmpty ? nil : $0 }
        chip = c.string(.chip).flatMap { $0.isEmpty ? nil : $0 }
        cores = c.int(.cores)
        gpuCores = c.int(.gpuCores)
        memoryGB = c.int(.memoryGB)
        screen = c.string(.screen).flatMap { $0.isEmpty ? nil : $0 }
        os = c.string(.os).flatMap { $0.isEmpty ? nil : $0 }
        storageGB = c.int(.storageGB)
        host = c.bool(.host) ?? false
    }
}

/// 这份资料是从别的 Mac 导入的（`browser.from`）
struct BrowserOrigin: Decodable, Sendable, Equatable {
    /// 导出它的设备（主机名）
    var device: String?
    /// 什么时候导出的、什么时候导入的（Unix 秒）
    var madeEpoch: Double?
    var atEpoch: Double?

    enum CodingKeys: String, CodingKey {
        case device
        case madeEpoch = "made_epoch"
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        device = c.string(.device).flatMap { $0.isEmpty ? nil : $0 }
        madeEpoch = c.double(.madeEpoch)
        atEpoch = c.double(.atEpoch)
    }
}

/// 这台 Mac 上的一份备份（`browser.backups[]`）
struct BrowserBackup: Decodable, Sendable, Equatable, Identifiable {
    /// 备份的编号（`YYYYmmdd-HHMMSS`，同一秒的第二份加 `-2`）：恢复时交给 cca
    var id: String
    var atEpoch: Double
    /// 大小（字节）、文件数（缓存不算）
    var size: Int64
    var files: Int
    /// 为什么备份的：nil 是手动备份；`restore`、`import`、`pull`、`migrate` 是恢复、导入、从云端恢复、换浏览器内核以前自动备份的（别的值当作自动备份）
    var auto: String?

    enum CodingKeys: String, CodingKey {
        case id, size, files, auto
        case atEpoch = "at_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let id = c.string(.id), !id.isEmpty, let at = c.double(.atEpoch) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "backup without id or time"))
        }
        self.id = id
        atEpoch = at
        size = Int64(c.double(.size) ?? 0)
        files = c.int(.files) ?? 0
        auto = c.string(.auto).flatMap { $0.isEmpty ? nil : $0 }
    }
}
