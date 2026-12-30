---
paths:
  - "cli/src/cmd/remote/attach.rs"
  - "cli/src/cmd/remote/keys.rs"
  - "cli/src/cmd/remote/host.rs"
  - "cli/src/cmd/remote/local.rs"
  - "cli/src/cmd/remote/far.rs"
  - "cli/src/cmd/remote/link.rs"
  - "cli/src/cmd/remote/manage.rs"
  - "server/web/**"
  - "macos/Sources/CcaKit/Model/RemoteTerminal.swift"
  - "macos/Sources/CcaKit/Protocol/Remote.swift"
  - "macos/Sources/CcaApp/TerminalSurface.swift"
  - "macos/Sources/CcaApp/RemoteSessionsPage.swift"
  - "ios/CcaRemoteKit/**"
  - "ios/App/**"
  - "ios/tools/ccaguest/**"
  - "android/kit/**"
  - "android/guest/**"
  - "tests/remote_relay.rs"
  - "tests/ios_kit.rs"
  - "tests/web_relay.rs"
---

# 会话的别名、贴图片的成对修改

远程会话里给会话起别名（`cca remote rename`、App 和手机上的「重命名…」）、往会话里贴图片（3.9.5 起）。怎么实现、怎么测见 docs/dev/remote.md「会话的别名」「贴图片」；
帧、配对、网页端别的成对修改在 `remote.md`。

- 帧（五份实现里有四份用到：辅助程序、`tests/kit/relay.rs`、CcaRemoteKit、`android/kit`；网页端不发）：`local.rs` 的 `RENAME` 0x0c、`IMAGE` 0x0d、`PASTED` 0x1c（`PASTE_OK`…`PASTE_SAVE`）、
  `RENAMED` 0x1d、`IMAGE_MAX`、`IMAGE_CHUNK`、`image_frames` ↔ server/README.md「两头之间的通道」↔ `link.rs` 的 `bridge`（只替能操作的转 RENAME——HELLO 以前也转——和 IMAGE，回 PASTED、RENAMED；会话共享给的改不了名：`share.md`）↔
  `tests/kit/relay.rs` ↔ CcaRemoteKit `Channel.swift` 的 `Frame`（`imageMax`、`imageChunk`）、`Attachment.pasteImage`、`ImagePaste.reply`、`RenameResult`（`android/kit` 同名的）↔ `ios/Tests/KitTests`、`KitTests.kt` ↔ `tests/kit/phone.rs`；
  宿主 → 转接进程的 `ALIAS` 0x1e、`ALIAS_GAP` 只在这台机器上
- 会话的说明里的 `alias`、`rename`、`image`（`far.rs` 的 `dir_doc` 写、读）↔ server/README.md「会话的说明」↔ `core.js` 的 `dirOpen`（只读 `alias`）↔ CcaRemoteKit、`android/kit` 的 `SessionInfo`
  （`alias`、`canRename`、`canImage`）↔ `tests/kit/phone.rs`、`tests/web_relay.rs` 的 `dir`；`remote list --json` 的 `alias`、`can_rename`、`can_image`（`manage.rs`）↔ PROTOCOL 9.1 ↔
  Swift 的 `RemoteSession` ↔ `macos/Tests/Fixtures/remote_list.json`；清理、最多 40 个字：`local.rs` 的 `alias_text`、`ALIAS_MAX` ↔ `core.js` 的 `ALIAS_MAX` ↔ `SessionInfo.aliasMax` ↔
  Mac 的 `RemoteSession.aliasMax` ↔ iOS `Demo.swift`、Android `Demo.kt` 改名时的清理
- 程序收不收图片：`local.rs` 的 `takes_images` ↔ PROTOCOL 9.1、9.3 ↔ docs/dev/parity.md；认格式：`image_kind` ↔ Mac 的 `RemoteTerminal.imageKind`、`imageMax` ↔ `ImagePaste.format`
- Mac App 交给接入端的那一句 `ESC _ cca;image=路径 ESC \`：`keys.rs` 的 `APP_SAYS`、`attach.rs` 的 `app_image`（目录名 `cca-paste`、文件名的字、读了就删）↔ `RemoteTerminal.pasteImage` ↔ PROTOCOL 9.3；
  `cca remote attach` 里 Ctrl+V、拖进来的路径（`keys.rs` 的 `grab`、`pasted_image`）↔ docs/dev/remote.md
- 没贴上的说法：`attach.rs` 的 `paste_failed` ↔ iOS、Android 的 `Texts.pasteFailure`；存图片的目录 `remote/paste`（`save_paste`、`drop_pastes`）↔ `cca restore` 备份的 `--exclude`
- 改名的命令：bash `cmd_remote` 的 `rename)` ↔ 辅助程序 `remote-rename`（参数、stdout、退出码 64～67）↔ PROTOCOL 9.2 ↔ `CcaCommand.remoteRename` ↔ 回归 3e；
  hello 的 `remote_rename`、`remote_image`：`gui_hello` ↔ PROTOCOL 2.1 ↔ `HelloDoc` ↔ `macos/Tests/Fixtures/hello.json`；手机上的 `RemoteClient.rename` ↔ 两份 ccaguest 的 `rename`、`attach --image`
- 叫法（起了别名的写别名，后面再写程序和账号）：Mac 的 `Texts.remoteName` ↔ iOS、Android 的 `Texts.sessionName` ↔ `far.rs` 的 `alias_head`（`remote list`）↔ `server/web/app.js`
