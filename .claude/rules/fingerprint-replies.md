---
paths:
  - "cli/src/cmd/fingerprint/reply.rs"
  - "cli/src/cmd/fingerprint/sample.rs"
  - "cli/src/cmd/fingerprint/report.rs"
  - "cli/src/cmd/fingerprint/analysis.rs"
  - "cli/src/cmd/fingerprint/verdict.rs"
  - "tests/tool/fake/fp.rs"
---

# 模型检测里哪几份回复拿去比、补问的成对修改

没问出检测器用得上的回复的题补问，哪几份回复交给检测器（2026-12-07 的反馈：每行开头标着「RowN:」的回复检测器读不出来，三份只用上两份）。怎么实现、怎么测见 `docs/dev/fingerprint.md`「出题」的「补问」、「结论」的「哪几份回复拿去比」；模型检测别的成对修改在 `fingerprint.md`。

- 参考库里还没有的新版本（2026-12-22，文档「没打成分的」）：`verdict.rs` 的 `version_of`（三家的写法：工具记下的 `claude-opus-5-6`、`gpt-6.3-astra`、`gemini-4-carbon` 和参考库的 `claude-opus-5.6`）、`listed` ↔ `report.rs` 的 `unseen`、`model_result`（`unscorable`，说法「参考数据里还没有 …」）、`cmd_fp_unlisted`（有就打出来）↔ bash `cmd_fingerprint` 里打分以前的 `fp_data "$json" 60`（一小时查一次）↔ PROTOCOL 3.6 的 `data`、`unscorable` ↔ 回归 10f3.skip、存下的 `guifx/fingerprint_unlisted.json`
- 检测时问哪个模型：`Tool.models` 里每个系列排在最前面的（`verdict.rs` 的 `request_model`）↔ 假的参考库收着的 `fake/fp.rs` 的 `MODELS` ↔ 回归 10f3 那几节里写着的型号（假回复 `fp_map`、数了几道、核对的 `-m`）；Claude Code 给的是别名，出了新版本不用改
- 检测器要不要一份回复只有一个口径：`reply.rs` 的 `accepted`（用的是 `features.rs` 的 `parse_numbers`、`minimum_numbers`）↔ `analysis.rs` 的 `analyze_outputs` 把不够数的当成空的那一处（移植的，照 lm-detector）。采样（`sample.rs` 补不补问）、打分（`report.rs` 的 `picks_of`）都用 `reply.rs` 的，别处不自己数
- 移植的那几个文件不为放宽读法改（`fingerprint.md` 第一条：要和 lm-detector 的一致性数据逐项对）。放宽的写在 `reply::unlabeled`；检测器照原样要的回复一个字不改地交给它，用上了放宽读出来的，`report.rs` 把结论标成只供参考
- `analyze_outputs` 一次最多收三份：`reply::ROUND` ↔ `pick` 取几份 ↔ `sample.rs` 的 `asks()` 的上限。问了不止三道以后，`report.rs` 不能把答出来的全交给它
- 补问的上限：`sample.rs` 的 `EXTRA`、`more`（凑得齐三份才补；一个系列不超过 `ROUND` 道题的时间）↔ 一个账号最长要的时间（两个系列 × `ROUND` × `SESSION_MAX`）↔ `limit.rs` 的 `CLAIM_FOR`、手机的 `fingerprintAskFor`（`fingerprint.md`「给手机的」那一条）；单元测试 `questions_without_a_usable_reply_are_asked_again` 守着。哪些补问、哪些直接停：`more` 的 `good`、`stops` ↔ 文档「补问」
- `valid`（检测器用上了几份）、`asked`（问了几道，补问的也算，最多 `ROUND + EXTRA`）、`tentative`（多了一种：用上了去掉行首标号的回复）：`report.rs` 的 `model_result` ↔ PROTOCOL 3.6 ↔ Mac 的 `Fingerprint.swift` 里的注释 ↔ `status.rs` 的 `fp_of`（截到 0～99）↔ 契约测试 `genericFingerprint`（`valid` 不大于 `asked`）。四端都不显示这两个数；要显示就四端一起加。两个手机 App 只存不用：CcaRemoteKit、`android/kit` 的 `AccountFingerprint.Model` 里这两个数的注释还是 4.0.9 的说法（「几道题答出来了」），只为注释改它们要跟着发一版手机上的 App，下次改这两个文件时顺手改
- 备查的细节：`report.rs` 的 `read_samples`（每道题的 `numbers`、`minimum`、`used`、`unlabeled`）↔ 文档「存在哪」↔ 回归 10f3 的断言。检测的会话问完就删，事后只能从这里看
- 假工具的 `rows` / `rows=N`（`fake/fp.rs` 的 `plan_for`、`asked_before`：照 `fp.log` 数这个账号这个模型问过几道）↔ 回归 10f3 的补问用例 ↔ 存下的 `guifx/state_fingerprint_reask.json`（10h 的契约测试解码）；`fp.log` 那一行的格式（`FP 工具 账号 模型 …`）改了，`asked_before` 跟着改
