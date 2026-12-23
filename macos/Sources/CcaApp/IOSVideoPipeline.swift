import AVFoundation
import CoreMedia

/// 把 `swipt-remote.1` 的 HEVC RTP 包在独立队列重组为 `CMSampleBuffer`，即时送入 `AVSampleBufferVideoRenderer` 硬件解码显示。
/// 解不了的时候自己从一帧完整的画面重来。单独一个文件、不用 AppKit：契约测试拿真的解码器跑它（macos/test.sh）。
nonisolated final class IOSVideoPipeline: @unchecked Sendable {
    enum Event: Sendable {
        case firstFrame
        case turns(Int)
        case needKeyframe
    }

    private let queue = DispatchQueue(label: "local.cca.app.ios-video", qos: .userInteractive)
    private let renderer: AVSampleBufferVideoRenderer
    private let events: @Sendable (Event) -> Void
    private var depacketizer = IOSHEVCDepacketizer()
    private var format: CMVideoFormatDescription?
    private var parameterSets: [Data] = []
    private var waitingForKeyframe = true
    /// 什么时候起能再要一帧完整的；已经排着、到时候再要
    private var nextRequest = DispatchTime(uptimeNanoseconds: 1)
    private var requestLater = false
    private var turns = -1
    private var frames: Int64 = 0
    private var stopped = false
    private var watching: [any NSObjectProtocol] = []

    init(renderer: AVSampleBufferVideoRenderer, events: @escaping @Sendable (Event) -> Void) {
        self.renderer = renderer
        self.events = events
        // 有一帧解不了（数据坏了、系统的解码进程重启了），status 照样是正常的（macOS 27 上试过），只有这条通知
        watching = [
            NotificationCenter.default.addObserver(forName: AVSampleBufferVideoRenderer.didFailToDecodeNotification, object: renderer, queue: nil) { [weak self] _ in
                self?.restart(undecoded: true)
            },
            NotificationCenter.default.addObserver(forName: AVSampleBufferVideoRenderer.requiresFlushToResumeDecodingDidChangeNotification, object: renderer, queue: nil) { [weak self] _ in
                self?.restart(undecoded: false)
            },
        ]
    }

    deinit {
        watching.forEach { NotificationCenter.default.removeObserver($0) }
    }

    func feed(_ data: Data) {
        queue.async { self.process(data) }
    }

    func stop() {
        queue.async {
            self.stopped = true
            self.renderer.flush()
        }
    }

    private func process(_ data: Data) {
        guard !stopped else { return }
        var units: [IOSAccessUnit] = []
        depacketizer.extractRecords(data, into: &units)
        for unit in units {
            decode(unit)
        }
    }

    private func decode(_ unit: IOSAccessUnit) {
        guard !unit.damaged else {
            waitingForKeyframe = true
            requestKeyframe()
            return
        }
        let sets = unit.nals.filter { (32...34).contains(IOSAccessUnit.type(of: $0)) }
        if !sets.isEmpty, sets != parameterSets, let made = Self.makeFormat(sets) {
            format = made
            parameterSets = sets
        }
        if stuck {
            renderer.flush()
            waitingForKeyframe = true
        }
        guard let format, !waitingForKeyframe || unit.isKeyframe else {
            requestKeyframe()
            return
        }
        guard let sample = Self.makeSample(unit, format: format, frame: frames) else { return }
        frames += 1
        renderer.enqueue(sample)
        if waitingForKeyframe {
            waitingForKeyframe = false
            if frames == 1 {
                events(.firstFrame)
            }
        }
        if unit.turns != turns {
            turns = unit.turns
            events(.turns(turns))
        }
    }

    /// 不冲掉就不再接着解
    private var stuck: Bool { renderer.status == .failed || renderer.requiresFlushToResumeDecoding }

    /// 有一帧解不了：接着的那些照着它变，也都解不了，要从一帧完整的画面重来。屏幕不动时没有下一帧，所以在这里就要，不等它
    private func restart(undecoded: Bool) {
        queue.async {
            let stuck = self.stuck
            guard !self.stopped, undecoded || stuck else { return }
            if stuck { self.renderer.flush() }
            self.waitingForKeyframe = true
            self.requestKeyframe()
        }
    }

    /// 要一帧完整的画面，一秒最多一次；这一秒里又要的到时候再要：屏幕不动时手机不会自己再发，丢掉这一次画面就一直停在那里
    private func requestKeyframe() {
        guard !requestLater else { return }
        let now = DispatchTime.now()
        guard now >= nextRequest else {
            requestLater = true
            queue.asyncAfter(deadline: nextRequest) {
                self.requestLater = false
                if !self.stopped, self.waitingForKeyframe { self.requestKeyframe() }
            }
            return
        }
        nextRequest = now + 1
        events(.needKeyframe)
    }

    private static func makeFormat(_ sets: [Data]) -> CMVideoFormatDescription? {
        let ordered = (32...34).compactMap { type in sets.first { IOSAccessUnit.type(of: $0) == type } }
        guard ordered.count == 3 else { return nil }
        let bytes = ordered.map { [UInt8]($0) }
        var description: CMVideoFormatDescription?
        let status = bytes[0].withUnsafeBufferPointer { (vps: UnsafeBufferPointer<UInt8>) -> OSStatus in
            bytes[1].withUnsafeBufferPointer { (sps: UnsafeBufferPointer<UInt8>) -> OSStatus in
                bytes[2].withUnsafeBufferPointer { (pps: UnsafeBufferPointer<UInt8>) -> OSStatus in
                    guard let p0 = vps.baseAddress, let p1 = sps.baseAddress, let p2 = pps.baseAddress else { return -1 }
                    return CMVideoFormatDescriptionCreateFromHEVCParameterSets(
                        allocator: kCFAllocatorDefault,
                        parameterSetCount: 3,
                        parameterSetPointers: [p0, p1, p2],
                        parameterSetSizes: [vps.count, sps.count, pps.count],
                        nalUnitHeaderLength: 4,
                        extensions: nil,
                        formatDescriptionOut: &description
                    )
                }
            }
        }
        return status == noErr ? description : nil
    }

    private static func makeSample(_ unit: IOSAccessUnit, format: CMVideoFormatDescription, frame: Int64) -> CMSampleBuffer? {
        var payload = Data()
        for nal in unit.nals where !(32...34).contains(IOSAccessUnit.type(of: nal)) {
            var length = UInt32(nal.count).bigEndian
            withUnsafeBytes(of: &length) { payload.append(contentsOf: $0) }
            payload.append(nal)
        }
        guard !payload.isEmpty else { return nil }
        var block: CMBlockBuffer?
        guard CMBlockBufferCreateWithMemoryBlock(
            allocator: kCFAllocatorDefault,
            memoryBlock: nil,
            blockLength: payload.count,
            blockAllocator: kCFAllocatorDefault,
            customBlockSource: nil,
            offsetToData: 0,
            dataLength: payload.count,
            flags: kCMBlockBufferAssureMemoryNowFlag,
            blockBufferOut: &block
        ) == kCMBlockBufferNoErr, let block else { return nil }
        let copied = payload.withUnsafeBytes { raw -> OSStatus in
            guard let base = raw.baseAddress else { return -1 }
            return CMBlockBufferReplaceDataBytes(with: base, blockBuffer: block, offsetIntoDestination: 0, dataLength: payload.count)
        }
        guard copied == kCMBlockBufferNoErr else { return nil }
        var timing = CMSampleTimingInfo(
            duration: .invalid,
            presentationTimeStamp: CMTime(value: frame, timescale: 60),
            decodeTimeStamp: .invalid
        )
        var size = payload.count
        var sample: CMSampleBuffer?
        guard CMSampleBufferCreateReady(
            allocator: kCFAllocatorDefault,
            dataBuffer: block,
            formatDescription: format,
            sampleCount: 1,
            sampleTimingEntryCount: 1,
            sampleTimingArray: &timing,
            sampleSizeEntryCount: 1,
            sampleSizeArray: &size,
            sampleBufferOut: &sample
        ) == noErr, let sample else { return nil }
        if let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: true), CFArrayGetCount(attachments) > 0 {
            let attachment = unsafeBitCast(CFArrayGetValueAtIndex(attachments, 0), to: CFMutableDictionary.self)
            let yes = Unmanaged.passUnretained(kCFBooleanTrue).toOpaque()
            CFDictionarySetValue(attachment, Unmanaged.passUnretained(kCMSampleAttachmentKey_DisplayImmediately).toOpaque(), yes)
            if !unit.isKeyframe {
                CFDictionarySetValue(attachment, Unmanaged.passUnretained(kCMSampleAttachmentKey_NotSync).toOpaque(), yes)
            }
        }
        return sample
    }
}
