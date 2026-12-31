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
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Scroll.kt"
  - "android/guest/src/main/kotlin/com/cca/remote/guest/KitTests3.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/TermRoll.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ScrollVeil.kt"
  - "android/app/src/debug/kotlin/com/cca/remote/TestDriver.kt"
  - "android/app/src/test/kotlin/com/cca/remote/TermRollTest.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/LocalFill.kt"
  - "android/app/src/test/kotlin/com/cca/remote/LocalFillTest.kt"
  - "android/app/src/test/kotlin/com/cca/remote/LocalRollTest.kt"
  - "ios/App/Terminal/DragPace.swift"
  - "android/app/src/main/kotlin/com/cca/remote/model/DragPace.kt"
---

# 终端里滚动跟着手指走的成对修改

iPhone 上手指拖动（docs/dev/ios.md「滚动」）和 Mac 上触控板上下滑（docs/dev/remote.md「Mac 上用触控板滚动」）是同一套，Android 上手指拖动（docs/dev/android.md「终端」的「拖动」）照 iPhone 的；远程会话别的成对修改在 `remote.md`。

- 两个 App 共用的两份：CcaRemoteKit 的 `Scroll.swift`（`WheelPacer`、`ScreenWatch`、`ScrollTape`、`ScrollFollow`）、`ios/App/Terminal/ScrollVeil.swift`。Mac App 由
  `macos/build.sh` 编进去（`SOURCES` 后面那几行；和 App 是同一个模块，`ScrollVeil` 的 `import CcaRemoteKit` 包在 `#if canImport` 里）。改了两边一起编、一起测：
  `ios/Tests/KitTests`、`bash ios/test.sh --build`、`bash macos/build.sh --debug` 和调试版的 `ScrollCheck`
- 两份 `SizedTerminalView`（iOS 的「拖动」↔ Mac 的「触控板上下滑」）：三种照 SwiftTerm 的 `scrollWheel` 分（`scrollTarget`）、`holdSpeed`、`holdAfter`、
  `settleMax` / `settleCap`、`reach`（`WheelPacer.reach(rows:)`；一次发几下的 `burst` / `rush` 照发的是什么定，在 `WheelPacer(means:…)` 里）和 `ScrollVeil` 的 `keep`
  （`ScrollTape.keep(rows:)`：多要的比留的少，手指那儿的几行才不会被扔掉）、`rush` 照挪的那一块定、`sendWheel` 攒着一次写出去、`TapLayer`、认出过的那一块
  （`known`）、头一次认出来盖上时那头翻过了手指就把手指和 `seen` 挪过去（`pacer.ahead(of:)`，松手以后不挪）、tick 里程序自己翻页的那一路每一帧 `follow.expect(pacer.expected(now:))`（Mac 本地的回滚不调）、到此为止的条件（`pacer.arrived(now:)`，
  松手以后照 `pacer.answeredAt` 等）：一边改了另一边跟着看；KitTests 的 `drag`（隔着网络拖的模拟）照 App 每一帧的先后、头一次盖上和 `holdSpeed`、`holdAfter`、
  `settleMax`、`settleCap` 抄的，这几样改了它跟着改；调试版的统计 `Roll.metrics`（两边一样的那一截）↔ `ScrollCheck`、`tests/ios_kit.rs` 读的那几项
- Android：协议核心的 `Scroll.kt` 是 `Scroll.swift` 的另一份（行为照 Swift 的，`android.md`），对照项 `android/guest` 的 `KitTests3.kt` ↔ `ios/Tests/KitTests` 最后那一段
  （一项对一项，两边都加了再改 `tests/kit/phone.rs` 的 `KIT_CHECKS`；`drag` 的模拟照 Swift 的一样算，`Lcg` 同样的种子出同样的数）：改了 `Scroll.swift` 这边跟着改。
  App 那一半 `ui/TermRoll.kt` ↔ iOS 的「拖动」（`touchesBegan` / `letGo`、`panned`、`startRoll`、`settle`、`tick`、`absorb`（头一次盖上时挪手指和 `seen`）、`cover`、`endRoll`、`push`：常量、每一帧的先后、
  `Roll.metrics` 一样，`TermRollTest` 照它走），`ui/ScrollVeil.kt` 和 `term.js` 盖着的那一层 ↔ `ScrollVeil.swift`（拷 xterm.js 画好的行，不是位图）；TestDriver 的 `swipe`、
  `fingerDown` ↔ iOS 的 `swipe`、`testDrag`，`tests/android_kit.rs` 的 `swipes` ↔ `tests/ios_kit.rs` 的那一段（同几次拖动、同几项断言）
- 拖动的帧率（`FramePacer`，每一次拖动一份的 `FramePacer.Drag`）和统计（`DragStats`，ios.md「滚动」的「帧率跟着主线程」）：`Scroll.swift` ↔ `Scroll.kt`（常量、`frame` / `end` / `stride` 的规矩、说法一字不差），
  KitTests ↔ `KitTests3.kt` 的那一段（`drag` 的 `hz`：每秒 60 帧那一遍）；App 那一头 `ios/App/Terminal/DragPace.swift`（Mac App 由 `macos/build.sh` 编进去）↔
  `model/DragPace.kt`（选的在 `AppModel` 的 `dragStats`、`dragRate`，键和 iOS 的 `UserDefaults` 同名；统计关着时照自动）；`Drag` 在各自的 `Roll` 里，告诉它的那几处：两份 `SizedTerminalView` 的
  `startRoll`、`tick`、`drew`、`absorb`、`endRoll` ↔ `TermRoll` 的 `start`、`tick`、`drew`、`absorb`、`end`；降下来的做法各是各的（iOS、Mac 换 `preferredFrameRateRange`：`DragPace.apply`，Android 隔几帧
  走一帧：`TermRoll.vsync` 照 `FramePacer.stride`，一帧多长照 Choreographer 实际叫的间隔，`TermRollTest` 测，两格同时拖的是 `twoTerminalsCountApart`）；「显示拖动统计」「拖动帧率」和统计的几行：iOS `TerminalScreen.swift` 的 `DragStatsItems` ↔ Android `TerminalScreen.kt` 的
  `TerminalMenu` ↔ Mac `CcaApp.swift` 的「显示」菜单、`RemoteSessionsPage` 页顶那一行
- 只有 Mac 有的：系统给的惯性（`TrackpadSwipe` 的 `liftWait`、`glideWait`）、本地的事件监听（`watchScroll`：SwiftTerm 的 `scrollWheel` 不是 open）；iOS、Android 是自己算的惯性
- 本地的回滚也盖的是 Mac 和 Android（iOS 是 UIScrollView 自己的）：Android 的 `ui/LocalFill.kt` ↔ Mac 的 `LocalFill`（一样算，多一个 `ahead`：页面过几帧才交来），
  `LocalFillTest` 前一半 ↔ `TrackpadTests` 的那几项；`TermRoll` 的 `local`、`fill`、`end` ↔ Mac `tick` 里 native 的那一路、`endRoll`（拉过头照 `localBounds`、停在整行上）；
  `term.js` 的记号和 `j`、`e`、`X` ↔ Mac 的 `localAt`、`localBounds`、`scrollTo`（`LocalRollTest` 的假页面照 `term.js`）；TestDriver `swipe` 最后两次、
  `tests/android_kit.rs` 的那几项 ↔ Mac `ScrollCheck` 的 native、native-back（同样的拖法、同几项断言；native-empty 在 `LocalRollTest` 的 `nothingToScrollBack`）
- 屏幕上自己滚的一块（/btw、评审的窗口：`ScreenPanel`）、假客户端的 `scroll N btw|pane`：成对修改在 `scroll-panels.md`
- 假的客户端的 `scroll N [keys] [lag=毫秒]`、`flood`（`tests/tool/fake_client.rs` 开头的说明）↔ `tests/ios_kit.rs` 的 `-test-swipe` 那一段、iOS `TestDriver` 的
  `swipe`（几次拖动的先后：滚轮、隔着网络的滚轮、方向键）↔ Mac 的 `ScrollCheck`（认第 0 行的「scroll ready …」、`<scrolled N>`、`line N of the flood`）
