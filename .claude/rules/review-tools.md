---
paths:
  - "cli/src/cmd/review/hook.rs"
  - "cli/src/cmd/review/transcript.rs"
  - "cli/src/cmd/review/claude.rs"
  - "cli/src/cmd/review/reviewer/**"
  - "cli/src/cmd/remote/host.rs"
  - "tests/kit/reviewfake.rs"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Review.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Review.kt"
  - "macos/Sources/CcaKit/Model/ReviewTexts.swift"
  - "ios/App/ReviewTexts.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ReviewTexts.kt"
---

# 三种工具互相评审的成对修改

2026-12-21 起 Codex、Antigravity 的会话也有并行评审，Claude Code 也能当评审（维护者定的五条在 docs/dev/review.md 开头）。选账号、mod ↔ 接收进程、评审的限制这些三种共用的在 `review.md`，记录、导图在 `review-map.md`；这里是这次加的几样。

- Codex 的会话：`hook.rs` 的 `codex_hooks`（`UserPromptSubmit`、`PostToolUse`、`Stop`；经 `swarm/inject.rs` 的 `codex_hooks_arg` 和协作的并成一个 `-c hooks=`）↔ 命令 `review-hook 工具 事件`（开着的会话的参数里写着它：改名的话旧名字也要一直认）↔ `serve.rs` 的 `hook`、`GATE` ↔ `tests/review.rs` 的 `codex_sessions_by_their_hooks`；Codex 改了钩子的字段（`transcript_path`、`prompt`、`model`）或者回的 `systemMessage`、`additionalContext` 的用处：先照 docs/dev/review.md 写的在离线的实验里试
- Antigravity 的会话：全局的插件 `~/.gemini/config/plugins/cca-review`（`hook.rs` 的 `agy_plugin`，`review-open` 写，内容没变不重写）↔ 卸载：bash `cmd_uninstall` 清单里那一句、`py review-forget`（连同 agy 在 `config.json` 里记下的那一项；用户自己的插件、别的设置不动）↔ 回归 12 ↔ `tests/review.rs` 的 `agy_sessions_by_their_plugin`；钩子回的 `systemMessage` 给模型、`errorMessage` 给人看
- 用户说没说话、换没换对话（agy 自己接着干时，钩子说的和用户又说了一句一样）：`transcript.rs` 的 `typed`（agy 记录里的 `USER_INPUT`、`PLANNER_RESPONSE`、`created_at`）、`moved_to`（agy 的 `presence/<对话>.lock`，Codex 的 rollout 头一行：`codex_aside`）↔ `serve.rs` 的 `hook`、`invoked`、`Word` ↔ `hook.rs` 的 `ask_of`（`rootConversationId`、`AGY_OUTER`）↔ `tests/review.rs` 的 `Conv`、`agy_going_on_by_itself`、`what_agy_users_say_again_counts`、`conversations_beside_the_agy_session`、`codex_threads_beside_the_session`；agy、Codex 换了版本，先照 docs/dev/review.md「agy 的会话，从头到尾」看这几样还在不在
- 交不交：记号 `+评审`（`review.rs` 的 `MARK`、`marked`，全角的「＋」也认）↔ register.tsx 的 `MARKS` ↔ `serve.rs` 的 `marked_tip`；Codex、agy 的会话列出全部意见（`brief(…, all)`：它们没有 `/reviewer`）；说法：三端的 `reviewGuideTitle`、`reviewGuideSteps`（一字不差，docs/dev/review.md 里也是这几句）、`reviewGuideWhere`（各端说各自在哪选）↔ `cca help` 里 `cca reviewer` 那一条
- 远程会话里的按钮：`REVIEW_SET` 0x10（接入方 → 宿主，只放行能操作的，HELLO 以前也放）、`REVIEW` 0x22（给所有接入方，只看的也给，会话共享给的不给：`share.md`）、`REVIEWED` 0x23（OK、STALE、OFF）：server/README.md「两头之间的通道」↔ `local.rs` 的帧和 `REVIEW_ITEMS`、`REVIEW_TEXT_MAX` ↔ `link.rs` 的 `bridge` ↔ `host.rs` 的 `review_tick`（三种工具的会话：说明里的 `by`）、`review_set`（接收进程 `/ev` 的 `op: button`）↔ `far.rs` `dir_doc` 的 `review`（只给能操作的）↔ CcaRemoteKit 的 `Frame`、`Attachment.decideReview`、`ReviewDecision`、`Review.swift` 的 `itemsMax`、`textMax`、`toMax` ↔ `android/kit` 同名的 ↔ 两份 ccaguest 的 `attach --review`、`list` 的 `review` ↔ `tests/kit/phone.rs` 的 `a_phone_decides_review_findings`、`tests/remote_host.rs` 的 `review_buttons`（假的接收进程是 `tests/kit/reviewfake.rs`）；Mac App：`cca remote review`（PROTOCOL 9.2）↔ `CcaCommand.remoteReview` ↔ `AppModel.decideRemoteReview`；
  终端上面那一排（`reviewWaiting`、`reviewPass`、`reviewDecline` 三端一样，定了以后手机上说的 `reviewDecided` 两个手机一样）：Mac `RemoteSessionsPage.swift` 的 `RemoteReviewStrip` ↔ iOS `Views/TerminalScreen.swift`、Android `ui/TerminalScreen.kt` 的 `ReviewStrip`（平板分栏的每一格也有；Android 的是自己写的 `Layout`，别换成 `SubcomposeLayout`、`BoxWithConstraints`：分栏要量 intrinsics）↔ 两边 `TerminalSession` 的 `review`、`reviewDeciding`、`canDecideReview`、`decideReview`（一次一个）↔ `-screen terminal-review` ↔ `--es screen terminal-review`
- Claude Code 当评审：`claude.rs`（没人看的伪终端里经 cca 起；`Pin` 只认自己起的那一个）↔ 评审自己的 mod `review/reviewer/`（`cca-reviewer`：`/job`、`/doing`、`/done`；`/done` 的 `window` ↔ `agent.rs` 的 `claude_note`、`CLAUDE_WINDOW`）↔ bash `child_env` 只给它的 `CCA_REVIEW_JOB` ↔ `claude::launch_args`（`--tools`、`--permission-mode=dontAsk`、`--setting-sources=`、`--strict-mcp-config`、沙箱的 `--settings`）、`agent.rs` 的 `CLAUDE_MESSAGE`、`CLAUDE_WINDOW` ↔ docs/dev/review.md「Claude Code 当评审」；`--fast-mode` 不在 `claude --help` 里，换版本先试；
  `--settings` 里的 `Bash`、`failIfUnavailable`（`sandbox_works`）、`before.sh`（`before_each`：`$TMPDIR`、不在沙箱里的不跑）、`autoCompactWindow`（`COMPACT_AT` ↔ `agent.rs` 的 `TALK`）↔ `tests/review.rs` 的 `claude_gets_its_own_settings`；`RESUME_WORDS` ↔ 假的 Claude Code 的 `review_resume_asks`；它的 mod 挂的钩子：`claude.rs` 的 `REVIEWER.hooks` ↔ `tests/review.rs` 的 `fake_claude` 的 `.rmod` 那一行
- 给副本记的信任：`review.rs` 的 `reviewer_trust_dir`（只能是副本自己：里面有 `.git`，Claude Code 不认上一层的）、`desks_dir` ↔ `link/shared.rs` 的 `trusted_dirs`、`drop_desks` ↔ 收场时去掉它的 `serve.rs` 的 `forget_desk`、`agent.rs` 的 `claudes` ↔ 假的 Claude Code（`tests/tool/fake/reviewer.rs` 的 `trusted`：照真的量出来的规矩）↔ `claude_reviews_in_a_copy_it_trusts` ↔ docs/dev/review.md、isolation.md
- 评审从头开始（2026-12-22）：记号 `+重开评审`（`review.rs` 的 `ANEW_MARK`、`anew_marked`、`unmarked`）↔ register.tsx 的 `ANEWS` ↔ `serve.rs` 的 `anew`、`anew_tip`、`set` 认的 `ANEW_FLAG`（`/reviewer --new`）↔ `agent.rs` 的 `Ask::Anew`；
  说明和帧里的 `by`（`save_meta` 选了评审就写）、REVIEW_SET 的 `anew`：`local.rs` 的 `Review`、`ReviewSet` ↔ server/README.md ↔ CcaRemoteKit 的 `Review.by`、`pending`、`ReviewDecision.anew`、`Attachment.restartReview`（`android/kit` 同名的）↔ 两份 ccaguest 的 `attach --review new` ↔
  `review_buttons`、`a_phone_decides_review_findings`；Mac 的 `RemoteReview.by`、`CcaCommand.remoteReviewNew`、`AppModel.restartRemoteReview`、`RemoteReviewAnewItem` ↔ 两边 `TerminalSession` 的 `canRestartReview`、`restartReview`、终端菜单那一项；
  说法 `reviewAnew`、`reviewAnewHint`、`reviewRestarted` 三端一字不差（和 `attach.rs` 说的同一句）
- 同一家的模型互评：`serve.rs` 的 `same_vendor`、`vendor`（照样评，头一次说一句）↔ docs/dev/review.md
