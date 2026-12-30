---
paths:
  - "cli/src/cmd/remote/hook.rs"
  - "cli/src/cmd/remote/host.rs"
  - "cli/src/cmd/remote/link.rs"
  - "cli/src/cmd/remote/local.rs"
  - "cli/src/cmd/remote/vt.rs"
  - "cli/src/cmd/agy.rs"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Attachment.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Attachment.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Terminal.kt"
  - "macos/Sources/CcaApp/RemoteSessionsPage.swift"
---

# 会话的内容简介的成对修改

远程会话的内容简介（会话的标题，PROTOCOL 9.1 的 `topic`，三种工具一样）：从哪来、怎么到别的机器和手机、终端上面那一行怎么写。怎么实现、怎么测见 docs/dev/remote.md「会话的内容简介」；
Codex、agy 的通知在 `notify.md`，帧、配对别的成对修改在 `remote.md`，「会话与评审」里每个会话的内容简介（`cli/src/cmd/topic.rs`）在 `review-map.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改（`android.md`）。

- 从哪来：Claude Code 的终端标题（`vt.rs` 的 `osc_title`、`hook.rs` 的 `claude_topic`：前面的记号、默认的「Claude Code」，Claude Code 换了写法跟着换）、Codex 的 notify（`codex_topic`：`title_reply`、
  `codex.rs` 的 `thread_row` 的 `name`，Codex 换了库的写法跟着换）、agy 的状态栏命令（`agy.rs` 的 `agy_turn` 的 `Noted.topic`：`conversation_title`，没有时 `resolve_topic` 按 `conversation_id` 查
  `annotations/<会话 id>.pbtxt` 和 `conversation_summaries.db`，agy 换了写法跟着换）→ `manage.rs` 的 `topic_host`（`TOPIC_REQ`）→ `host.rs` 的 `set_topic` ↔ 假客户端的 `title` ↔
  `tests/remote_relay.rs` 的 `pair_list_attach`、`codex_notes_reach_the_other_machine`、`agy_topics_reach_the_other_machine`
- 会话的说明里的：`set_topic` → 转接进程（`local.rs` 的 `TOPIC` 0x1b，`link.rs` 的 `TOPIC_GAP`）→ `far.rs` 的 `dir_doc`；怎么清理、最长几个字（`local.rs` 的 `topic_text`、`TOPIC_MAX`）↔
  `server/web/core.js` 的 `TOPIC_MAX`、`dirOpen` ↔ CcaRemoteKit 的 `SessionInfo.topicMax`、`dirOpen`、`topicText` ↔ Mac App 的 `RemoteSession`（`plainLine`，80）↔ `tests/kit/phone.rs` 的 `dir`、
  `tests/web_relay.rs` 的 `the_same_numbers`
- 接着的马上知道：宿主 → 接入方的 `TOPIC`（同一个 0x1b；说过 HELLO 的接上时说一次、在回放前面，空的也说，`set_topic` 变了再说）↔ `link.rs` 的 `bridge`（只看的也转，打开共享链接的不转：`share.md`）↔ server/README.md
  「两头之间的通道」↔ `tests/kit/relay.rs` 的 `TOPIC`（`remote_relay.rs`、`remote_launch.rs` 里核对接入方收到哪几种帧的那几处，`agy_topics_reach_the_other_machine` 的另写的接入方）↔
  CcaRemoteKit 的 `Frame.topic`、`Attachment.onTopic` ↔ 两份 ccaguest 的 `topic`（`tests/kit/phone.rs` 的 `pair_list_attach_type`）↔ KitTests 的「TOPIC」那一项；`cca remote attach` 不写它（`attach.rs`）
- 终端上面那一行（三种工具一样，不用会话里的程序设的终端标题）：iOS 的 `TerminalSession.topic`（宿主说的为准，旧版的宿主不说时照说明里的）、`Texts.terminalPlace` ↔ Android 的 `TermUi.topic`、
  `Texts.terminalPlace`（`TerminalSessionTest`、`TextsTest`）↔ Mac 的 `AppModel.remotePlace`（`remoteSessionNow` 的 `topic`：「远程会话」页定时查的列表；Mac App 的终端里跑的是 `cca remote attach`，
  收不到这一帧）；演示模式照演示的会话说明里的（`Demo.swift`、`Demo.kt`）
