---
paths:
  - "cli/src/cmd/review.rs"
  - "cli/src/cmd/review/**"
  - "cli/src/cmd/mods.rs"
  - "cli/src/cmd/mods/**"
  - "tests/review.rs"
  - "tests/tool/fake/reviewer.rs"
  - "macos/Sources/CcaKit/Protocol/Reviewer.swift"
---

# 并行评审的成对修改

`cca reviewer`：Claude Code 的会话每做完一轮，请选定的 ChatGPT 或 Gemini 账号看一遍（只读），意见随下一次请求带给 Claude。怎么实现、怎么测见 docs/dev/review.md；
远程管理的帧、启动器别的成对修改在 `launch.md`。

- 选的账号：config.json 的 `reviewer`（`review.rs` 的 `CFG_KEY`、`picked`）↔ `py env` 的 `CFG_REVIEWER` ↔ bash 的 `review_prepare` ↔ `cca help` 里 config.json 的那一行；给界面的 `doc`（四项总在）↔
  PROTOCOL 2.2 的 `config.reviewer` ↔ Swift 的 `ReviewerSetting` ↔ `macos/Tests/Fixtures/state.json`、`FlowTests`、回归 10g；给手机的 `status.rs` 的 `reviewer_of`（关着、看不到的、不在了的）↔ docs/dev/remote.md ↔
  CcaRemoteKit、`android/kit` 的 `HostReviewer` ↔ 两份 ccaguest 的 `reviewerJSON` ↔ `tests/kit/phone.rs` ↔ 两份 Demo 的 `reviewerDoc`
- 命令：bash 的 `cmd_reviewer` ↔ 辅助程序 `reviewer`（`--json`、`off`、`工具[:账号]`；stdout 一句话，退出码 3 是不认的工具、还没有账号）↔ PROTOCOL 的命令表、`result.code` 的 `reviewer` ↔
  Swift 的 `CcaCommand.reviewer`、`ResultCode.reviewer` ↔ 回归 10f5；MANAGE 的 `reviewer`（`on`、`a`）：`ops.rs` 的 `Op::Reviewer` ↔ server/README.md「启动器」↔ `ManageOp.reviewer` ↔
  两份 ccaguest 的 `manage … reviewer` ↔ `kit/relay.rs` 的 `MANAGE_CCA` ↔ `tests/kit/phone.rs`、`tests/remote_launch.rs`
- 能当评审的工具：`reviewer_tool` ↔ `HostReviewer.tools`（两份）↔ Mac 的 `AppModel.reviewerAccounts`。说法：改完说的那句（`cmd_reviewer`：请谁、对话发给谁）↔ `MANAGE_CCA` 里照写的那句；
  选项、现在选的、说明：Mac 的 `Texts.reviewer*` ↔ iPhone、Android 同名的（iPhone、Android 一字不差）
- mod 挂的钩子：`plugin/hooks/register.tsx` ↔ `review.rs` 的 `AREA.hooks`（`claude plugin validate` 认出来的要一个不少）↔ 假 claude 说的那一行（`tests/setup.sh`、`tests/review.rs` 的 `fake_claude`）；
  mod 的名字 `cca-review`：`plugin.json` ↔ register.tsx 里加的行、画它们的 `plugin: 'cca-review'`。改了 mod 跑 `claude plugin validate`
- mod ↔ 接收进程：`transcript`（`$.session.info().transcriptPath`）↔ `transcript.rs` 的 `start`（`hello` 时：已经有的是以前的）、`sync`（连同 `<会话>/subagents/**/*.jsonl`），读不到时 `needRows` 回退 `pack` ↔ `record.rs` 的 `add`；
  `op`、`/ev`、`/next` 和回话（`finding` / `notice` / `say`）↔ `serve.rs` ↔ `cca-test review-mod`；`agent.rs` `words` 包的标签（`<record>`、`<workspace_diff>`、`<previous_findings>`）↔ `record.rs` `tame` 转义的结尾标签；
  `poll` 的 `timeoutMs` 比 `HOLD` 长；`ALL` 比 `mods/http.rs` 的 `BODY_MAX` 小得多；交给 Claude 的话用 `NOTE_HEAD` / `cca-review.*`（`record.rs`、`transcript.rs` 照它跳过评审自己的话）
- 一条消息送多少：`agent.rs` 的 `AGY_MESSAGE`（比真的 agy 收的 192000 字节小）↔ 假 agy 的 `AGY_TAKES` ↔ docs/dev/review.md「给它看什么」；`RULES` 里的「后面还有」、`INPUT_CUT` ↔ `words` 写在最后的那句、`CUT` ↔ 假 agy 认的；
  `tame` 转义的 `<truncated N bytes>` ↔ agy 自己写的那一句。一个对话送多少：`TALK`（比两种工具自己压缩的都小）、`AGY_REPLY` ↔ 假 agy 的 `AGY_HOLDS`、`AGY_REPLY`；`Turn::note` 认的用量和窗口（`usage_update`、`thread/tokenUsage/updated`）、`too_big` 认的几句 ↔ 假评审报的、说的；
  bash 的 `agy_env` 给评审的 agy 的 `AGY_CLI_AUTO_COMPACT_OVERRIDE` ↔ 回归 10f5
- bash 的 `review_prepare` ↔ `review-open` 的参数、打印的 `REVIEW_MOD` / `REVIEW_SOCK` / `REVIEW_NOTE`；`review-open` 起 `review-serve` 的参数 ↔ `cmd_review_serve`
- 评审的进程（`agent.rs` 起的 cca，带 `CCA_REVIEWER`）：只许读项目的限制 `launch_args` ↔ `guard.rs` 的 `codex_read_only`（连同 `mods.rs` `prepare_tmp` / `existing_tmp` 的独立 0700 `TMPDIR` ↔ `agent.rs` 的 `codex_sandbox_ok`）、`agy_read_only` ↔ `run_account` 里加不上就停下的那一句 ↔ 回归 10f5、`tests/review.rs`；
  Codex 新加了会碰到外面的功能：`CODEX_OFF` 和模型检测关的那一份（`fingerprint/sample.rs`）都看一下；agy 换了登录文件的名字、数据目录的排法：`overlay` 跟着改；
  `CCA_REVIEWER`、`CCA_REVIEW_SOCK` ↔ `child_env` 的 `UNSETS`（不带给工具，`review_prepare` 再加上自己的）
- `~/.cca/review`：`CCA_DIR_PRIVATE` 的 `review/**` ↔ 回归核对那几条规则的 `P1=` ↔ docs/dev/isolation.md；`cca restore` 不打包的 `review/????????.agy`（编号是 `mods.rs` 的 `id_ok`）
