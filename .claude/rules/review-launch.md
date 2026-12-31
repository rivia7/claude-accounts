---
paths:
  - "cli/src/cmd/review.rs"
  - "cli/src/cmd/review/hook.rs"
  - "cli/src/cmd/remote/template.rs"
  - "cli/src/cmd/remote/launch.rs"
  - "cli/src/cmd/remote/start.rs"
  - "cli/src/cmd/remote/far.rs"
  - "macos/Sources/CcaKit/Model/RemoteLaunch.swift"
  - "macos/Sources/CcaKit/Model/ReviewTexts.swift"
  - "macos/Sources/CcaKit/Process/TerminalHandoff.swift"
  - "macos/Sources/CcaApp/Review.swift"
  - "macos/Sources/CcaApp/SwarmViews.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Launch.swift"
  - "ios/App/ReviewTexts.swift"
  - "ios/App/Views/LaunchSheet.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Launch.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ReviewTexts.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/LaunchSheet.kt"
---

# 起会话时打开并行评审的成对修改

2026-12-28 起（维护者定的）`cca [codex|agy] reviewer` 只选由谁评审，启动时带了 `--review` 的会话才评审，只管这一次：docs/dev/review.md「起会话时打开并行评审」。不要全局生效：别给它加「以后都开」的设置，几处开关每次都是关着的、不记上一次的。

- 命令行：bash 的 `cca_args`、`main`、`dispatch`、`cmd_swarm` 认 `--review`（头一个 `--` 后面的不看）→ `REVIEW_ON`（不从环境里认）→ `review_ready`（`py review-ready`：退出码 3、打印怎么选）、`py launch-args --review`（Codex 的钩子：`codex_launch_args`）、`review_prepare`（`py review-open`）↔ `cca help`、`SWARM_USAGE` ↔ PROTOCOL 的命令表、6、9.6 ↔ 两份 README ↔ 回归 10f5、`tests/review.rs`；三种工具哪一种自己有了叫 `--review` 的参数：docs/dev/review.md 写着的那一条跟着改
- 还没选、账号没了怎么说：`review.rs` 的 `ready` ↔ `start.rs` 的 `review_ok` ↔ LAUNCHED 的 `no_reviewer`（`launch.rs` ↔ server/README.md ↔ `start.rs` 的 `refused_text` ↔ 两个手机的 `Texts.launchFailure` 和要刷新列表的那几个 code）
- 远程启动的线上格式：说明的 `rv`（`template.rs` 的 `LaunchDoc.reviews`，`review.rs` 的 `reviewer_for`；config.json 变了要重算：`stamp`）、LAUNCH 的 `rv`（`launch.rs` 的 `Ask::parse`；在 `d` 后面、`g` 前面）↔ server/README.md「启动器」↔ `far.rs` 的 `launcher_of`、`FarLauncher::reviewer` ↔ `start.rs` 的 `--review` ↔ CcaRemoteKit `Launch.swift` 的 `LauncherInfo.reviews`、`reviewer(for:)`、`LaunchAsk`（`android/kit` 同名的，`reviewerFor`）↔ 两份 ccaguest 的 `launcherJSON`、`launch … --review` ↔ `kit/phone.rs`、两份 KitTests ↔ `tests/remote_launch.rs` 的 `a_session_opens_with_review`
- 模板里不收 `--review`：`template.rs` 的 `add` ↔ PROTOCOL 9.4
- Mac App：`peer_launchers[].reviews`（`manage.rs` 的 `launcher_entry` ↔ PROTOCOL 9.1 ↔ `RemotePeerLauncher.reviews` ↔ `Fixtures/remote_list.json`）、`CcaCommand.remoteStart` 的 `review`、`Handoff.session` / `swarm` 的 `review`；能不能打开都看 `AppModel.sessionReviewer`（「带并行评审打开」、侧栏右键、「开协作」）、`RemoteLaunchDraft.reviewer`（「新建会话」）
- 这一版的 cca 是不是照会话打开：hello 的 `review_launch`（PROTOCOL 2.1 ↔ `HelloDoc.reviewLaunch` ↔ `Fixtures/hello.json` ↔ 回归 10g）、账号的状态的 `review_launch`（`status.rs` 的 `host_of` ↔ docs/dev/remote.md ↔ `HostStatus.reviewPerSession` ↔ ccaguest 的 `statusJSON`）；没有的是旧版，三端 `ReviewTexts` 里带 `perSession` 的照旧的说法说
- 说法：`reviewLaunch`、`reviewerWhen`、`reviewerAllOff` 三端一样，开关下面那一句 `reviewLaunchNote`（Mac 说得出是哪个账号，手机、别的机器只说是哪种工具的）；cca 选好了说的那句（`review.rs` 的 `opener`）↔ 两份 Demo 照着说的
