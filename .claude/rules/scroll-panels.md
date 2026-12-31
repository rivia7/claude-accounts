---
paths:
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Scroll.swift"
  - "ios/Tests/KitTests/main.swift"
  - "ios/App/Terminal/TerminalSurface.swift"
  - "ios/App/Terminal/ScrollVeil.swift"
  - "ios/App/TestDriver.swift"
  - "macos/Sources/CcaApp/TerminalSurface.swift"
  - "macos/Sources/CcaApp/ScrollCheck.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Scroll.kt"
  - "android/guest/src/main/kotlin/com/cca/remote/guest/KitTests3.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/TermRoll.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/TermView.kt"
  - "android/app/src/main/assets/term/term.js"
  - "android/app/src/debug/kotlin/com/cca/remote/TestDriver.kt"
  - "android/app/src/test/kotlin/com/cca/remote/PanelRollTest.kt"
  - "cli/src/cmd/review/plugin/**"
  - "tests/tool/fake_client.rs"
  - "tests/ios_kit.rs"
  - "tests/android_kit.rs"
  - "tests/android_term.mjs"
---

# 屏幕上自己滚的一块（/btw、评审的窗口……）的成对修改

手指（Mac 上是指针）在 /btw 的面板、`/reviewer` 的窗口、Codex 翻着看的几屏上时，三个 App 拖的是它，不是终端的回滚。哪几种、怎么认、发什么、为什么这样见 docs/dev/ios.md「滚动」的「屏幕上自己滚的一块」；滚动别的成对修改在 `scroll.md`。

- 认的规矩、发的键只在协议核心：`Scroll.swift` 的 `ScreenPanel` ↔ `Scroll.kt` 的（`Means` 的四种、`find`、`bytes`、`stride`、`burst`、`cap`、`inside`），对照项 `ios/Tests/KitTests` 最后那一段 ↔ `KitTests3.kt`（一项对一项，`KIT_CHECKS` 跟着改）。
  屏幕是照真的程序画的认的（Claude Code 2.1.358、Codex 0.180.0、agy 1.6.6）：它们换了提示的写法、边框、一下翻几行，就认不出来、照旧拖回滚；升级以后照 KitTests 里那几屏重新录一遍再改。
  宁可认不出来也不认错：键会落到输入框里
- 评审的窗口开头「↑↓ 翻看」：`register.tsx` 的 `pane` ↔ `ScreenPanel.ours` ↔ `Scroll.kt` 的 `OURS` ↔ 假客户端的 `scroll N pane`（`tests/android_kit.rs` 的 `same_panel` 查一样）。改了它，旧的 App 就拖不动新的窗口：手机上的 App 不和 cca 一起更新，别随便换
- 一下翻几行写在键的修饰里（⇧ 1、⌥ 2、⌃ 4；F7、F8 再加 7，最多 14）：`ScreenPanel.bytes`、`stride` ↔ `register.tsx` 的 `ui.key`（记下多翻几行）和 `ui.scroll`（照着多翻）↔ 假客户端的 `Look::key` ↔ KitTests 的 `bytes` 那几项。只能加新的键，原来的不能改意思（同上）。
  Claude Code 一次读到几下键时一下都不交给 mod：`strides` 一次只有一下在路上（`WheelPacer` 的 `single`）。不能用带修饰的 PageUp / PageDown（问授权时会挪选中的那一项），不能给 Codex 发带修饰的（换推理强度）
- mod 里的 `ui.key`、`ui.scroll`、`ui.close` 不进 `review.rs` 的 `AREA.hooks`（那是要向用户说清楚的几样），假 claude 说的那几行（`tests/setup.sh`、`tests/review.rs`）也不加；比 2.1.333 新的事件名不能用（mod 要的最低就是这一版；它不认识的事件 `plugin validate` 不过，整个评审就开不了）
- App 那一头：`WheelPacer(means:panel:screen:rtt:leading:step:)` 照它定一次几下、最多几行没见到（不再各写各的 `burst` / `rush`）；`known` 连着是哪一块（`ScreenPanel.same`）、一下几行（`step`）一起记；发的都经 `push`（滚轮报在 `inside` 里，别的是 `bytes`）；
  不见了 0.2 秒、换了地方、打了字就到此为止（`ScreenWatch.gone`、`typed`），手指还按着的只接着认那一块、不改去翻回滚（Mac 的 `startRoll` ↔ `TermRoll.decide` 的 `onPanel`）：两份 `SizedTerminalView` ↔ `TermRoll.kt`。盖着的那一层只盖它那几列（`ScrollVeil` 的 `span` ↔ `ScrollVeil.kt`、`term.js` 的 `g{…"c":…}`）
- 只有 Mac 有的：鼠标的滚轮也替它发（`notch`、`payOwed`）。只有 Android 有的：屏幕在页面里，头一帧才定拖的是什么（`TermRoll.decide`）：`term.js` 的 `r 第几次 2`、`i`、`R…`（带不带字、停靠着的窗口的竖线）↔ `TermView.kt` 开头的说明 ↔ `PanelRollTest` 的假页面 ↔ `tests/android_term.mjs`
- 端到端（两种窗口各拖 12 行带惯性）：假客户端的 `scroll 80 btw`（一下 3 行）、`scroll 80 pane lag=80`（一下 1 行）↔ 两份 `TestDriver` 的 `swipe`（`not-btw`、`not-pane`，截图 `swipe-btw`、`swipe-pane`）↔ `tests/ios_kit.rs`、`tests/android_kit.rs` 的 `swipes` ↔ Mac 的 `ScrollCheck`（btw、pane）
