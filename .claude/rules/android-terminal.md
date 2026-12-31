---
paths:
  - "android/app/src/main/kotlin/com/cca/remote/ui/Term*.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ScrollVeil.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/LocalFill.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/SyncFrames.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/KeyBar.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Motion.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Root.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Sessions.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Terminal.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/AppModel.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/KeyCommand.kt"
  - "android/app/src/main/kotlin/com/cca/remote/MainActivity.kt"
  - "android/app/src/main/assets/term/**"
  - "ios/App/Terminal/**"
  - "ios/App/Views/Terminal*.swift"
  - "ios/App/Views/SessionsView.swift"
  - "ios/App/Model/AppModel.swift"
  - "ios/App/CcaApp.swift"
  - "docs/dev/android.md"
---

# Android App 的终端、会话列表、平板的成对修改

`android/app` 的终端、会话列表、平板的分栏照 iPhone / iPad（`ios/App`）做（docs/dev/android.md「终端」「平板、键盘快捷键」）：改了 iPhone 的这几样 Android 跟着改，反过来也一样。
别的几页、推送、小组件、新手引导在 `android-app.md`；协议核心在 `android.md`；会话的别名、贴图片的帧在 `rename-paste.md`；会话共享在 `share-phones.md`。

- 终端（docs/dev/android.md「终端」）：`assets/term/` 的 `xterm.js`、`xterm.css` 和 `res/raw/xterm.txt` ↔ `server/web` 的同一份（一个字节不差，`same_xterm` 查；换版本一起换，
  `server/web/README.md` 的表）；`index.html` 的 `text-spacing-trim` ↔ `server/web/app.css` 同一句；`term.js` 的消息 ↔ `ui/TermView.kt` 的 `heard` / `tell`，页面目录里的文件 ↔ `TermView` 的 `FILES`；同步输出 `ui/SyncFrames.kt` ↔ `ios/App/Terminal/SyncFrames.swift`（`SyncFramesTest` ↔ Mac 的 `SyncFramesTests`）；
  `term.js` 记的 kitty 键盘协议的标志、DECSET 1007、OSC 52 ↔ SwiftTerm 的做法；`model/Terminal.kt` 的 `TerminalSession` ↔ iOS `Model/AppModel.swift` 的 `TerminalSession`（`RESUME_GRACE_MS` ↔ `resumeGrace`）、
  `AppModel.kt` 的 `DETACH_SETTLE_MS` ↔ `detachSettle`；`ui/KeyBar.kt` ↔ `Terminal/KeyBar.swift`（键、先后、连发的间隔，没接着键盘时多的回车）；`ui/TermGeometry.kt` ↔ `Terminal/TerminalSurface.swift` 的 `TerminalBox`；
  `ui/TermInput.kt`（kit 没有的功能键、PageUp / PageDown 翻回滚）↔ SwiftTerm 的 `KittyKeyboardEncoder`、`pageUp`；拖动（`ui/TermRoll.kt`、`ui/ScrollVeil.kt`、`ui/LocalFill.kt`、`term.js` 盖着的那一层和 `r` / `f` / `g` / `y` / `u` / `z` / `j` / `e` / `i` / `R` / `X` 几种消息）↔ iOS 的「拖动」、Mac 本地的回滚：成对修改在 `scroll.md`；`ui/TerminalScreen.kt` ↔ `Views/TerminalScreen.swift`（菜单、读屏的提示、断了时那一句、结束会话前问的、全屏的两个小按钮）；终端菜单的几个字（「终端选项」「快捷键」「一直显示按键条」、快捷键那一层的「切换模式」）、返回键先回最上面那一层 ↔ `box.sh` 的 `menu_check`（照字找）；`model/Demo.kt` 的 `DemoLink` ↔ `Demo.swift` 的 `DemoLink`（演示的输出、回显）
- 切到后台再回来（docs/dev/android.md「终端」）：`AppModel` 的 `viewedTerminalMark`、`restore`、`bring`、`asked`（用户点的先算）两边同名，`@SceneStorage`、头一次 `.active` ↔ `MainActivity` 的
  `onSaveInstanceState`、`onResume`；`-test-restore`、`-test-open` ↔ `--ez restore`、`--ez opened`（两边的 `back_from_the_background`）
- 平板、键盘快捷键（docs/dev/android.md 那一节）：`Views/TerminalDeck.swift` ↔ `ui/TerminalDeck.kt`（`SessionsSplit`、`DeckLayout` 的摆法、每一格的标题栏、选几格）；`Model/AppModel.swift` 的 `wide`、`terminals`、`deckCells`（键 `deckCells`）、
  `present` / `show` / `focus` / `cycleTerminals` / `fitDeck` / `detach`、`syncFill` ↔ `model/AppModel.kt` 同名的（`fitDeck` 是 `setDeckCells`）；`CcaApp.swift` 的 `.commands`（键、名字、什么时候灰着）↔ `model/KeyCommand.kt`、
  `MainActivity` 的 `dispatchKeyEvent` / `onProvideKeyboardShortcuts`；`RootView` 的 `wide` ↔ `Design.kt` 的 `isWide`；`TestDriver` 的 `--es screen deck|deck-full|deck-keys` ↔ iPhone 的 `-screen deck|deck-full|deck-keys`，`--ez watch`、`key 名字` ↔ `box.sh` 的 `keys_check`
- 过渡动画（docs/dev/android.md「终端」「平板、键盘快捷键」）：`Views/TerminalScreen.swift`、`Views/TerminalDeck.swift` 的 `.animation(.snappy(duration: 0.25), value: …)`（时长、哪些变化带动画）
  ↔ `ui/Motion.kt` 的 `snappy`、`SlideAway`、`glide`、`appear`（`TerminalScreen.kt`、`TerminalDeck.kt` 的 `PaneColumn`、`Root.kt` 的 `TabRail` 用）；终端只照最后的大小排一次 ↔ `box.sh` 的 `motion_check`（TestDriver `--ez sizes true` 的 `view`、`glide`、`glide end`、`glide stuck`，照 `key FullScreen` 分段）
- 两格对调（iPad 3.9.6）：iPad 拖标题栏的 `DeckDrop`、`dropTarget` ↔ `ui/TerminalDeck.kt` 的 `DeckDrag`、`DeckLayout.at`；每一格菜单里的「往前挪一格」「往后挪一格」；
  `AppModel` 的 `swapTerminals`、`stepTerminal` 两边同名（只换位置：不重新接，正在用的还是那一格）
- 会话的别名、贴图片、Ctrl+C（3.9.5、3.9.9）：`SessionsView` 的「重命名…」和它的对话框 ↔ `ui/Sessions.kt` 的 `SessionRenameDialog`（字一样）；`TerminalSurface` 的 `clipboardImage`
  （只有图片时贴图片：PNG、JPEG、GIF、WebP 原样，别的转 PNG）、拖进来的图片 ↔ `ui/TermView.kt` 的 `paste`、`imageBytes`、`dispatchDragEvent`，`ui/TermInput.kt` 的 `ClipImage`；
  键送不到程序时 Ctrl+C 关掉终端：`TerminalSurface.typed`（按键条、「快捷键」菜单的也经它）、`ctrlCCloses` ↔ `TermView` 的 `typedKeys`、`key`（`TermInput.ctrlC`）；
  `TerminalSession` 的 `canPasteImage`、`pasteImage`、`keysReach`、`onCtrlC`，`AppModel` 的 `rename`、`renamingSessions`、`pasted` 两边同名
- 一直显示按键条（docs/dev/ios.md「按键」、docs/dev/android.md「终端」的 `ui/KeyBar.kt`）：`AppModel` 的 `keysPinned`（设置里的键 `keysPinned`，默认开着）两边同名；什么时候有、带不带回车：
  `Views/TerminalScreen.swift` 的 `PinnedKeys`（`TerminalSession.typing`、`TerminalSurface.keysPinned` / `pinnedBar`）↔ `ui/TermInput.kt` 的 `keyBar`（`TermInputTest`）；终端菜单里打勾的「一直显示按键条」
  （`TerminalMenu`，字和读屏的提示一样）；平板分栏里在几格下面（`TerminalDeck` 两边同名）；`-screen terminal-keys|deck-keys` ↔ `--es screen terminal-keys|deck-keys`（`ios/test.sh`、`box.sh` 各截一张）；
  `-test-keys` 最后点的按键条上的回车 ↔ `TestDriver.kt` 的 `keys` ↔ `tests/ios_kit.rs`、`tests/android_kit.rs` 等的那一行回显；教程里说按键条的那一句 `Guide.swift` ↔ `Guide.kt`
- App 自己接键盘（打开、平板分栏里换一格、盖着的那一页拿掉以后；docs/dev/android.md「终端」）：只有手机整个屏幕时弹，平板、展开的折叠屏、分屏、小窗里没接实体键盘、键盘没在别的终端上时不弹：
  `TermView.takeKeyboard`、`TermInput.popsKeyboard`（`isTablet`、`isInMultiWindowMode`、`Configuration.hardKeys`）↔ iOS `TerminalSurface.autoFocus`（iPad、`GCKeyboard`、`SizedTerminalView.holder`）
- 并行评审的那一排：两边的 `ReviewStrip`（分栏的每一格也有）↔ Mac 的 `RemoteReviewStrip`，`TerminalSession.decideReview` 等两边同名，详细的在 `review-tools.md`
