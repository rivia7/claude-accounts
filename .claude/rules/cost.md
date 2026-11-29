---
paths:
  - "cli/src/cmd/cost.rs"
  - "cli/src/cmd/cost/**"
  - "tests/cost_view.rs"
  - "tests/tool/fake/agy.rs"
  - "macos/Sources/CcaKit/Protocol/Cost.swift"
---

# 折合金额的成对修改

从根目录 CLAUDE.md「要一起改的」分出来的，只跟折合金额有关：Antigravity 的会话库、Claude App 的会话记下账号。读到上面 `paths` 里的文件时自动加载；只改 `cca` 里 bash 那一侧（`cmd_cost`、`cost_hook`、`_session-start` 分支、`run_account` 的 `py agy-session-end`）时自己先来读。怎么实现、怎么测见 `docs/dev/cost.md`。

- Antigravity 的折合金额：agy 会话库里 protobuf 的字段号、日志里认会话 id 的那几句（`cli/src/cmd/cost/agy.rs`）↔ 假 agy 的 `reply`（`tests/tool/fake/agy.rs`）；bash `run_account` 的 `py agy-session-end` ↔ 辅助程序的同名子命令；改了读的规则、Gemini 的价格表要改 `COST_BUILD`
- Claude App 的会话记下账号（`cca cost hook`）：写进用户共享的 `~/.claude/settings.json` 的命令（`cost.rs` 的 `desktop_hook_command`、`DESKTOP_HOOK_MARK`）↔ bash 的 `_session-start` 分支（`--desktop` 原样交给 `py session-start`）↔ `cmd_session_start` 的 `--desktop`：已经加上的 hook 留在各台设备的设置里，改了这几处也要一直认原来的命令（`off`、卸载照 `DESKTOP_HOOK_MARK` 认出它）；同意项 `cost_hook`、结果 `cost_hook`、`unattributed.app_hook`：`cca` ↔ PROTOCOL（2.2、3.5、4.1、4.2）↔ Swift 的 `ConsentItem`、`ResultCode`、`CostAppHook` ↔ `macos/Tests/Fixtures/state.json`
