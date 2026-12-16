import Foundation

/// 账号专属浏览器（Chrome）的资料（`account.browser`，PROTOCOL 2.2、4.4b；cca 4.0.27 起，只给 `can.browser` 为真的账号）：这份资料的编号、
/// 从哪台 Mac 导入的、这台 Mac 上的备份。cca 只读账号目录给的，App 不读资料目录。
struct BrowserProfile: Decodable, Sendable, Equatable {
    /// 这份资料的编号（16 个十六进制字符）：第一次经 cca 打开这个账号的浏览器时定下，改别名、恢复备份都不变，导入别的 Mac 的那一份时换成那一份的。
    /// 还没打开过是 nil
    var id: String?
    /// 定下的时间（Unix 秒）
    var createdEpoch: Double?
    /// 在哪台设备上定下的（主机名）
    var device: String?
    /// 从别的 Mac 导入的那一份：导出的设备、什么时候导出、什么时候导入的；没导入过是 nil
    var from: BrowserOrigin?
    /// 资料目录里有没有东西（打开过、导入过）：没有时「备份」灰着
    var used: Bool
    /// 每个账号留几份备份（多了 cca 删最旧的）
    var keep: Int
    /// 这台 Mac 上的备份，最新的在前（只在这台 Mac 上恢复得了）
    var backups: [BrowserBackup]

    enum CodingKeys: String, CodingKey {
        case id, device, from, used, keep, backups
        case createdEpoch = "created_epoch"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.string(.id).flatMap { $0.isEmpty ? nil : $0 }
        createdEpoch = c.double(.createdEpoch)
        device = c.string(.device).flatMap { $0.isEmpty ? nil : $0 }
        from = c.lossy(BrowserOrigin.self, .from)
        used = c.bool(.used) ?? false
        keep = c.int(.keep) ?? 5
        backups = (c.lossyArray(BrowserBackup.self, .backups) ?? []).sorted { $0.atEpoch > $1.atEpoch }
    }

    /// 最新的那一份备份（没有是 nil）
    var latest: BrowserBackup? { backups.first }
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
    /// 为什么备份的：nil 是手动备份；`restore`、`import` 是恢复、导入以前自动备份的那一份当时的资料（别的值当作自动备份）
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
