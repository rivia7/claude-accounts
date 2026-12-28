---
paths:
  - "cli/src/cmd/review.rs"
  - "cli/src/cmd/review/**"
  - "cli/src/cmd/mods.rs"
  - "cli/src/cmd/mods/**"
  - "cli/src/cmd/guard.rs"
  - "tests/review.rs"
  - "tests/tool/fake/reviewer.rs"
  - "macos/Sources/CcaKit/Protocol/Reviewer.swift"
---

# 并行评审的成对修改

启动时带 `--review` 的 Claude Code、Codex、Antigravity 会话每做完一轮（中途的在 `review-midturn.md`），请 `cca [codex|agy] reviewer` 选的另一种工具的账号在项目的副本里看一遍，意见显示在会话里，交不交给会话里的模型由用户定（Claude Code 的按输入框上面的按钮、没按的提交下一句话时问；Codex、agy 的下一句话开头写 `+评审`、远程会话里点按钮）。怎么实现、怎么测见 docs/dev/review.md；
Codex、agy 的会话怎么接上、Claude Code 当评审、远程会话里的按钮在 `review-tools.md`；启动时打开的几条路在 `review-launch.md`；评审的记录、导图、会话的内容简介、手机上的在 `review-map.md`，远程管理的帧、启动器别的在 `launch.md`。

- 选的账号、模型：config.json 的 `reviewer`、`reviewer_codex`、`reviewer_agy`（`review.rs` 的 `cfg_key`：被评的工具各一项，Claude Code 的是原来那一项）、`reviewer_knobs`（照当评审的工具记：`claude`、`codex`、`agy`）（`KNOBS_KEY`；旧版的 cca 不认，别并进前一项）↔ `cca help` 里 config.json 的那一行；
  给界面的 `doc`（没选时都是 null）、`docs`（三种各一份）↔ PROTOCOL 2.2 的 `config.reviewer`、`config.reviewers`、hello 的 `reviewers` ↔ Swift 的 `ReviewerSetting`、`ReviewerKnobs` ↔ `macos/Tests/Fixtures/state.json`、`FlowTests`、`Generic.swift` 的 `reviewerInvariants`、`reviewersInvariants`、回归 10g；
  默认的（维护者定的：`Knobs::usual`）↔ `cca help` ↔ PROTOCOL 2.2 ↔ docs/dev/review.md「用什么模型」↔ 两份 README ↔ 两份 Demo 的 `reviewerUsual`（Android 的 `AccountPagesTest`、`LaunchManageTest` 照它写）
- 命令：bash 的 `cmd_reviewer` ↔ 辅助程序 `reviewer`（`--json`、`off`、`log [--json]`、`工具[:账号]`、`--model` / `--effort` / `--fast`；stdout 一句话，退出码 3 是不认的工具、还没有账号、没选时换模型）↔ PROTOCOL 的命令表、`result.code` 的 `reviewer` ↔
  Swift 的 `CcaCommand.reviewer`、`reviewerKnob`、`ResultCode.reviewer` ↔ 回归 10f5
- 能当评审的工具：`reviewer_tool`（同一种的不行）↔ `HostReviewer.tools`（两份）↔ Mac 的 `AppModel.reviewerAccounts(for:)` ↔ `Generic.swift` 的 `reviewerTools(for:)`
- mod 挂的钩子：`plugin/hooks/register.tsx` ↔ `review.rs` 的 `AREA.hooks`（`claude plugin validate` 认出来的要一个不少：旧版 Claude Code 没有的那一个，会话就不带评审）↔ 假 claude 说的那一行（`tests/setup.sh`、`tests/review.rs` 的 `fake_claude`）；
  mod 的名字 `cca-review`：`plugin.json` ↔ register.tsx 里加的行、画它们的 `plugin: 'cca-review'`；命令 `/reviewer` ↔ docs/dev/review.md ↔ 两份 README。改了 mod 跑 `claude plugin validate`，辅助程序重编（`include_str!`）
- mod ↔ 接收进程：`op`（`hello`、`rows`、`turn`、`stopped`、`clear`、`chat`、`ask`、`set`、`give`、`pass`：`finding` 的 `id`）、`/ev`、`/next`，回话（`items` 的 `finding` / `notice` / `say`，`chat`，状态栏那一段，`set` 回的 `text`）：register.tsx ↔ `serve.rs` ↔ `cca-test review-mod`；`set`（`/reviewer --model …`；register.tsx 的 `isSetting` 认的目标 codex、agy、off ↔ `Asked::parse` 认的）↔ `review.rs` 的 `set_knobs`（和 `cmd_reviewer` 同一个 `Asked`）；`finding` / `notice` 给你看的 `text`（`serve.rs` 的 `brief`，只要每条的头一行）↔ `agent.rs` 的 `RULES` 要的头一行；
  `transcript`（`$.session.info().transcriptPath`）↔ `transcript.rs` 的 `start`（`hello` 时已经有的是以前的）、`sync`（连同 `<会话>/subagents/**/*.jsonl`），读不到时 `needRows` 回退 `pack` ↔ `record.rs` 的 `add`；
  `poll` 的 `timeoutMs` 比 `HOLD` 长；`ALL` 比 `mods/http.rs` 的 `BODY_MAX` 小得多；交给 Claude 的话用 `NOTE_HEAD` / `cca-review.*`（`record.rs`、`transcript.rs` 照它跳过评审自己的话）；
  给 Claude 的那一段：`serve.rs` 的 `give`、`for_model`（回的 `claude`，item 的 `claude`；Codex、agy 的会话的 `hook` 回的 `model` 也是它，`+评审` 的 `marked_tip` 接在后面）↔ register.tsx 的 `letter`（`give` 没回话的用 item 的，没有这一项的照旧拼）、`press` 和 `decide`（写进了对话才 `pass`）；数轮数的 `turns`、`reviewed` ↔ mod 交 `turn` 的那一处（只交主对话答完的）；`/clear`、换对话以后再 `hello`：register.tsx 的 `needHello` ↔ `serve.rs` 的 `hello`；评审说的先过 `plain`（`cleaned`）
- 给评审的材料：`agent.rs` 的 `words` 包的标签（`<record>`、`<workspace_diff>`、`<previous_findings>`）↔ `record.rs` 的 `tame` 转义的结尾标签；去过哪些地方：`transcript.rs` 的 `Touched` ↔ `diff.rs`
- 一条消息、一个对话送多少：`AGY_MESSAGE`（比真的 agy 收的 192000 字节小）、`TALK`、`TALK_UNKNOWN`（窗口的七成，比三种工具自己压缩的都早）、`AGY_LATE_SINCE`（`agy_late`）、`AGY_REPLY` ↔ 假 agy 的 `AGY_TAKES`、`AGY_HOLDS`、`agy_holds`（版本、八成）、`AGY_REPLY` ↔ docs/dev/review.md「给它看什么」；`RULES` 里的「后面还有」、`INPUT_CUT` ↔ `words` 写在最后的那句、`CUT` ↔ 假 agy 认的；
  `tame` 转义的 `<truncated N bytes>` ↔ agy 自己写的那一句；`Turn::note` 认的用量和窗口、`too_big` 认的几句 ↔ 假评审报的、说的；bash 的 `agy_env` 给评审的 agy 的 `AGY_CLI_AUTO_COMPACT_OVERRIDE` ↔ 回归 10f5
- bash 的 `review_prepare` ↔ `review-open` 的参数、打印的 `REVIEW_MOD` / `REVIEW_SOCK` / `REVIEW_NOTE`；`review-open` 起 `review-serve` 的参数 ↔ `cmd_review_serve`
- 评审的限制（`agent.rs` 起的 cca，带 `CCA_REVIEWER`）：`launch_args` ↔ `guard.rs` 的 `codex_reviewer`（↔ `agent.rs` 的 `codex_sandbox_ok`）、`agy_reviewer`（`read_url` 绝不进 `allow`）、`credential_paths` ↔ bash `run_account` 里加不上就停下的那一句 ↔ 回归 10f5、`tests/review.rs`；
  写得了的只有 `Desk` 的副本（`copy.rs`）和 `TMPDIR`，它们在哪：`mods.rs` 的 `tmp_root_dir` ↔ bash 的 `cache_leftovers` ↔ docs/dev/uninstall.md；
  `Desk::prepare` 把 `<编号>.tmp` 设成 0500 ↔ `mods.rs` 的 `existing_tmp`（认 0700、0500）、`drop_tmp`（`py/dirfd.rs`，删不掉的改回 0700）↔ `cache_leftovers` 的 `chmod -R u+rwX`；
  它的 `TMPDIR`：`launch_args` 回的 ↔ `accounts.rs` 打印的 `LAUNCH_TMPDIR` ↔ bash `run_account` 最后才设的 `TMPDIR`（`kid.rs` 不给）↔ 假评审的 `launch_tmpdir`；agy 打开网页：`agent.rs` 的 `WEB_HOSTS`、`WEB_MAX` ↔ docs/dev/review.md「限制」；Codex 新加了会碰到外面的功能：`CODEX_OFF` 和模型检测关的那一份（`fingerprint/sample.rs`）都看一下；
  agy 换了登录文件的名字、数据目录的排法：`kid.rs` 的 `agy_dir` 跟着改；`CCA_REVIEWER`、`CCA_REVIEW_SOCK` ↔ `child_env` 的 `UNSETS`（不带给工具，`review_prepare` 再加上自己的）
- 放登录凭证的地方：`guard.rs` 的 `credential_paths`、`credentials_in`、`in_credentials` ↔ `copy.rs` 的 `fit`、`Source::open` ↔ `diff.rs` 的 `measurable`、`pathspec_off`；在用户的仓库里跑的 git 都经 `diff.rs` 的 `git`（关掉会运行程序的配置），别的仓库先过 `safe_config`
- `~/.cca/review`：`CCA_DIR_PRIVATE` 的 `review/**` ↔ 回归核对那几条规则的 `P1=` ↔ docs/dev/isolation.md；`cca restore` 不打包的 `review/????????.agy`（编号是 `mods.rs` 的 `id_ok`）
