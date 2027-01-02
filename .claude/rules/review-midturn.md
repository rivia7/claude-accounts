---
paths:
  - "cli/src/cmd/review/watch.rs"
  - "cli/src/cmd/review/signs.rs"
  - "cli/src/cmd/review/serve.rs"
  - "cli/src/cmd/review/agent.rs"
  - "cli/src/cmd/review/transcript.rs"
  - "cli/src/cmd/review/plugin/hooks/register.tsx"
  - "cli/src/cmd/remote/host.rs"
  - "tests/review.rs"
---

# 一轮做到一半时的评审的成对修改

2026-12-28 加的：一轮还没做完就先评（刚动手时看它打算怎么做，中途隔一阵再看），评审有意见时给手机推一条。什么时候评、怎么评、怎么测见 docs/dev/review.md「一轮做到一半时」；别的在 `review.md`、`review-tools.md`、`review-record.md`。

- 什么时候评：`watch.rs` 开头的几个常量（`GAP`、`GROW`、`GAP_MAX`、`LATE`、`PLAN`……）↔ docs/dev/review.md「一轮做到一半时」↔ 两份 README 说的隔多久 ↔ 三端 `reviewGuideSteps` 的第 3 句；测试里快多少倍的 `CCA_REVIEW_PACE` ↔ `tests/review.rs` 的 `PACE`
- 从记录里认出来的（`transcript.rs` 的 `Batch::used`、`signs.rs`）：改文件、跑命令的工具和参数的名字，结果里说「放到后台去了」的几种写法（`still_running`），用户打断的那一行（`remote/reply.rs` 的 `INTERRUPTED`，Codex 的 `turn_aborted`；没有人看着的会话也照它认），计划模式的 `ExitPlanMode` ↔ 三种工具真的记录。换了大版本变了也不报错，只是评得晚：拿几份真的记录数一数
- 说还早：`agent.rs` 的 `MAY_WAIT` 里写的 `TOO_EARLY` ↔ `EARLY`、`findings` ↔ `tests/review.rs` 里叫假评审说的
- 最后一句说这一次评什么：`agent.rs` 的 `NOW`、`NOW_MID`、`NOW_PLAN`、`NOW_REST`，「照规矩写……」那半句四处一样；`RULES`「你会收到」说了照这一句评
- 一直等着的 `/next`：`serve.rs` 的 `doc` 里的 `watch`（`follows`）↔ register.tsx 的 `Next.watch`、`listen`、`poll`；没做完就停下的 `op: stopped` ↔ register.tsx 的 `turn.complete` 里 `reason` 不是 `answer` 的那一支 ↔ docs/dev/review.md「mod 和接收进程」
- 说的地方那以后又改过：`agent.rs` 的 `moved`（认意见里的 `文件:行`）↔ `RULES`「怎么写」要它写的样子 ↔ `serve.rs` 的 `head_of`（给你看的）、`for_model`（给会话的模型的）
- 通知：接收进程的说明里的 `note`（`serve.rs` 的 `notice_of`）↔ `review.rs` 的 `note_of` ↔ `host.rs` 的 `review_note`、`hook.rs` 的 `place` ↔ `tests/remote_host.rs` 的 `review_buttons` ↔ docs/dev/push.md「评审有意见的通知」
- 定了交的什么时候带去，几处说的是同一句「它还在做就接着带去，停着就随下一句话带去」：`attach.rs` 的 `cmd_remote_review` ↔ PROTOCOL 9.2 ↔ 三端的 `reviewPassHelp`、两个手机的 `reviewDecided` ↔ `serve.rs` 的 `button` 记进窗口的 ↔ Mac 的 `RemoteTests`、Android 的 `TerminalSessionTest`、`tests/remote_host.rs`
