---
paths:
  - "cli/src/cmd/login/ios_agent.rs"
  - "cli/src/cmd/login/ios_flow.js"
  - "cli/src/cmd/login/ios_step.js"
  - "cli/src/cmd/kid.rs"
  - "cli/src/cmd/mcp.rs"
  - "tests/ios_helper.rs"
  - "tests/tool/fake/ios.rs"
  - "macos/Sources/CcaApp/IOSLoginSection.swift"
---

# 手机上的登录请 Gemini 接着做的成对修改

`cca login --ios` 的脚本没走完时，请用户选的一个 Gemini 账号（Gemini Helium，经 cca 启动 Antigravity）看着手机屏幕接着做。怎么实现、怎么测见 docs/dev/ios-login.md「脚本没走完时」；登录本身的在 `login.md`。

- 什么时候请：脚本结果里的 `stuck`（`ios_flow.js`、`ios_script.js`；`hopeless` 的不算）↔ `ios.rs` 的 `RC_HELPER`（21）、会话文件的 `helped`、`left`、`spent` ↔ bash `ios_collect_code`；`py ios-helpers` 的几行（`ask` / `once` / 编号；为什么停下；谁请不了；一行一个账号）↔ `ios_helper_pick`；`py ios-assist` 的参数（`-` 是不请）、和 `ios-run` 一样的退出码（它的额度用完了、还有别的可以请的又是 21） ↔ `q=ios.helper` 的选项（账号编号、`skip`、`off`）↔ PROTOCOL 4.6、4.15 ↔ 假的 `swipt` 的 `$T/swipt_stuck`、`swipt_steps`
- 选好的：config.json 的 `ios.helper`（没有是每次问、`"off"`、`acct_id`）↔ `py ios-setup helper=` ↔ `cca ios setup --helper`、`cca ios` 的那一行 ↔ `config.ios_login.helper`（`choice_view`）↔ PROTOCOL 2.2 ↔ Swift 的 `IOSHelper`、`CcaCommand.iosHelper`、`AppModel.iosHelpers`、`Texts.iosHelper*` ↔ 夹具 `state.json`、`Generic.swift`、`AgyTests`
- 限制：`CCA_IOS_HELPER` ↔ `accounts.rs` 的 `launch-args`（`ios_agent::launch_args`，加不上是 `LAUNCH_NOTE`）、记不记「上次用的」↔ bash `run_account` 加不上就停下的那一句、`agy_env` 的 `AGY_CLI_AUTO_COMPACT_OVERRIDE`、`review_prepare` 不管它、`child_env` 的 `UNSETS` ↔ 回归 10f2.gem。`read_url` 绝不进 `allow`；agy 换了登录文件的名字、数据目录的排法：`kid.rs` 的 `agy_dir` 跟着改（评审也用它）
- 工具：`tools_doc` 的名字、参数 ↔ `Phone::plan` ↔ `ios_step.js` 的 `act` ↔ `RULES`、`task` 里写的 ↔ 假 agy（`tests/tool/fake/ios.rs` 的 `acp`）、`tests/ios_script.mjs` 的 `steps`；一步的结果（`said`、`app`、`host`、`items`、`size`、`image`、`code`、`stuck`）↔ `Phone::seen`、`Run::tool`
- 截图：`ios_step.js` 的 `PIECE_MOST` 小于 agy 肯交给模型的 10240 字节（大的只剩一行文件名）↔ 假 agy 的同一个数 ↔ `tests/ios_kit.rs` 核对的大小 ↔ `tools_doc` 说的坐标
- 不给它看的：`mask`、`code`（`ios_step.js`）、`Login::hide` ↔ `tests/ios_helper.rs`、10f2.gem 核对的 ↔ 问的时候、App 菜单里说的「什么会发给 Google」（`ios_helper_pick`、`Texts.iosHelperNote`、两份 README）
- 共用的：`kid.rs`（起、读、结束另起的那个工具：评审也用）、`mcp.rs`（MCP 的几句：协作也用）。改了跑 suite 的 `ios_helper`、`review`、`swarm`；环境的白名单 `keep_env` 不带回归的 `CCA_T`，回归里起它要经 `$T/gemself`
- `~/.cca/ios`：`CCA_DIR_PRIVATE` 的 `ios/**` ↔ 回归的 `P1=` ↔ docs/dev/isolation.md；`cca restore` 不打包的 `ios/????????.agy`；路径太长时 socket 在临时目录的 `cca-ios-<摘要>/` ↔ docs/dev/uninstall.md
