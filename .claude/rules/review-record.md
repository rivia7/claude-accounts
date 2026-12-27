---
paths:
  - "cli/src/cmd/review/transcript.rs"
  - "cli/src/cmd/review/record.rs"
  - "cli/src/cmd/review/diff.rs"
  - "cli/src/cmd/review/agent.rs"
  - "cli/src/cmd/kid.rs"
  - "tests/tool/fake/reviewer.rs"
  - "tests/review.rs"
---

# 评审看到了什么、没人看着时怎么办的成对修改

2026-12-28 加的：会话的记录从哪几种行里读、放不下时怎么缩短、评审自己压缩了对话怎么办，在后台启动时不问人。为什么这样、量过的数见 docs/dev/review.md「给它看什么」「评审的那个进程」「测试」；别的在 `review.md`、`review-tools.md`。

- 三种工具的记录里有哪几种行（`transcript.rs`）：Claude Code 的 `attachment`（`queued_command`、`poll_events`）、`origin.kind`、`isVirtual`，Codex 一列 `input_text` 的结果，agy 的 `RUNNING`、`SYSTEM_MESSAGE`；工具和参数的名字（`is_side_effect_tool`、`Batch::used`、`Row::used` 的 `rank`）↔ docs/dev/review.md「给它看什么」。哪种工具换了大版本都可能变，变了不报错、只是评审少看到一截：先拿几份真的记录数一数空的结果、对不上的名字
- 一轮放不下时：`record.rs` 的 `Row`（新加一种要想好只剩一行时写什么、算哪种 `What`）、`LEVELS` ↔ `Part::turn` 写给评审的那两句 ↔ `Cut::said` 说给用户的 ↔ `serve.rs` 接在结果后面的几处 ↔ `tests/review.rs` 的 `is_whole`、`PACKED` 和「较早的 N 段缩短了」
- 评审自己压缩了对话：Codex 说的（`agent.rs` 的 `Turn::note`：`contextCompaction`、`thread/compacted`），Claude Code、agy 会话记录里的那一行（`transcript.rs` 的 `compacted_since`；记录在哪是 `Agent::own_log` ↔ `kid.rs` 的 `agy_dir`）↔ 假评审的 `review_packs`（`packs`：各写在真的写的地方）↔ `a_conversation_that_packs_itself`、`claude_packs_its_conversation`
- 工作区变更放不下时：`diff.rs` 的 `Bundle`（各段的标题用 `PART_HEAD` 开头，不然被数成一份内容）；窗口小的再由 `agent.rs` 的 `words` 切一次
- 没人看着的进程（`CCA_REVIEWER`、`CCA_IOS_HELPER`）不问人：bash 开头的 `TTY_OK`、`preflight` 的纯净度、`risk_preflight` ↔ `risk/preflight.rs` 的 `is_headless_helper`、`cmd_risk_record`（不记轨迹）；`remote_prepare` 不把评审放进会话宿主；`session/limit.rs` 的 `REVIEWER_WAIT` ↔ `agent.rs` 的 `START_WAIT` ↔ 回归 10f5.start。
  启动的路上新加一处要问的，也要想好它没人答时怎么办：能放行一次的说一声照样启动（前面空两格：`kid.rs` 把 stderr 里最后一句不空格的当成没起来的原因），不能的马上停下、说清楚
