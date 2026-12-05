---
paths:
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Scroll.swift"
  - "ios/App/Terminal/ScrollVeil.swift"
  - "ios/App/Terminal/TerminalSurface.swift"
  - "ios/App/TestDriver.swift"
  - "macos/Sources/CcaApp/TerminalSurface.swift"
  - "macos/Sources/CcaApp/ScrollCheck.swift"
  - "macos/Sources/CcaKit/Model/TrackpadScroll.swift"
  - "macos/Tests/ContractTests/TrackpadTests.swift"
  - "tests/tool/fake_client.rs"
---

# 终端里滚动跟着手指走的成对修改

iPhone 上手指拖动（docs/dev/ios.md「滚动」）和 Mac 上触控板上下滑（docs/dev/remote.md「Mac 上用触控板滚动」）是同一套；远程会话别的成对修改在 `remote.md`。

- 两个 App 共用的两份：CcaRemoteKit 的 `Scroll.swift`（`WheelPacer`、`ScreenWatch`、`ScrollTape`、`ScrollFollow`）、`ios/App/Terminal/ScrollVeil.swift`。Mac App 由
  `macos/build.sh` 编进去（`SOURCES` 后面那几行；和 App 是同一个模块，`ScrollVeil` 的 `import CcaRemoteKit` 包在 `#if canImport` 里）。改了两边一起编、一起测：
  `ios/Tests/KitTests`、`bash ios/test.sh --build`、`bash macos/build.sh --debug` 和调试版的 `ScrollCheck`
- 两份 `SizedTerminalView`（iOS 的「拖动」↔ Mac 的「触控板上下滑」）：三种照 SwiftTerm 的 `scrollWheel` 分（`scrollTarget`）、`holdSpeed`、`holdAfter`、`settleMax`、
  `WheelPacer` 的 `burst` / `rush`（滚轮 3 / 8，方向键 6 / 12）、`rush` 照挪的那一块定、`sendWheel` 攒着一次写出去、`TapLayer`、认出过的那一块（`known`）、
  到此为止的条件：一边改了另一边跟着看
- 只有 Mac 有的：系统给的惯性（`TrackpadSwipe` 的 `liftWait`、`glideWait`）、本地的回滚也盖（`LocalFill`、`lineCount`）、本地的事件监听（`watchScroll`：
  SwiftTerm 的 `scrollWheel` 不是 open）；只有 iOS 有的：自己算的惯性（本地的回滚是 UIScrollView 自己的）
- 假的客户端的 `scroll N [keys]`、`flood`（`tests/tool/fake_client.rs` 开头的说明）↔ `tests/ios_kit.rs` 的 `-test-swipe` 那一段、iOS `TestDriver` 的 `swipe` ↔
  Mac 的 `ScrollCheck`（认第 0 行的「scroll ready」、`<scrolled N>`、`line N of the flood`）
