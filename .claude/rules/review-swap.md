---
paths:
  - "cli/src/cmd/review.rs"
  - "cli/src/cmd/review/serve.rs"
  - "cli/src/cmd/review/plugin/**"
  - "tests/review.rs"
---

# 在会话里换评审的账号、模型的成对修改

Claude Code 的会话里 `/reviewer --account [账号]`（没写账号的列出来选）、`/reviewer 工具[:账号]`、`--model` 这几样，Codex、agy 的会话里一句话开头的 `+换评审[:账号]`。怎么做的见 docs/dev/review.md「在会话里换账号」；评审别的在 `review.md`、`review-tools.md`。

- 命令行 ↔ 会话里：`review.rs` 的 `cmd_reviewer` ↔ `change`，同一个 `Asked`、`Tables::find`、`put`（多一种写法两边都有）；选的、换完的都要说清楚对话发给谁、用谁的额度（两边各自的那一句，名单上面那一行）
- `/reviewer` 后面哪些算改设置、不当成问评审的话：register.tsx 的 `isSetting`（`-` 开头的，`codex`、`agy`、`off`）↔ `Asked::parse` 认的 ↔ `wants_list`（没说换成哪个的：给名单）↔ `argumentHint` ↔ `knobs_hint` ↔ docs/dev/review.md
- 名单：`serve.rs` 的 `set` 回的 `pick`（`value`，`rows` 的 `set` / `name` / `more`）↔ register.tsx 的 `Pick`、`picker`、`choose` ↔ `tests/review.rs` 的 `another_account_from_the_session`；`set` 是 `工具:账号目录名`：`Choice::pick` ↔ config.json 里的写法 ↔ `whose`
- 编号的先后（`Tables::choices`：`TOOLS`、账号表的先后）：`cca reviewer` 列的 ↔ `--account 编号`（`named`）↔ `+换评审` 列的、`+换评审:编号`（`listed`：上次列出来的那一份）
- 接收进程起的 `review-accounts`（一行「工具:账号目录名<TAB>套餐、额度」）↔ `offers`；它常驻、单线程：看登录、对账的别挪进它自己，等的时间照 `QUOTA_WAIT`（mod 的 `prompt.submit` 最多等 6 秒）
- 记号：`MARK`、`ANEW_MARK`、`SWAP_MARK`、`marks` ↔ register.tsx 的 `marksOf`（认的一样：全角的「＋」「：」，接着写几个）↔ `aside_tip`、`marked_tip` ↔ 三端的 `reviewGuideSteps` ↔ `cca help` 里 `cca reviewer` 那一条 ↔ 两份 README ↔ parity.md
- 名单头一行别以「↑↓ 翻看」开头：手机、Mac App 照它认能拖着翻的窗口（`ScreenPanel.ours`，`scroll-panels.md`）
- 没评成时在对话里说一次怎么换（`tell_swap`，`items` 的 `log` ↔ register.tsx 的 `show`；Codex、agy 的在 `shown_items`）：`is_account_trouble` 认的字 ↔ `which_failures_are_the_accounts` ↔ 假评审说的（`FAIL{…}`、会话开满了）；怎么换 `how_to_swap` 照被评的是哪种工具
