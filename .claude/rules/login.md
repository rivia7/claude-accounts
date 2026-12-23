---
paths:
  - "cli/src/cmd/login/fill.rs"
  - "cli/src/cmd/login/ios.rs"
  - "cli/src/cmd/login/ios_script.js"
  - "cli/src/cmd/login/agy.rs"
  - "cli/src/cmd/login/catch.rs"
  - "cli/src/cmd/team/admin/password.rs"
  - "macos/Sources/CcaApp/IOSLoginSection.swift"
  - "tests/tool/fake/codex_server.rs"
---

# 登录时自动填密码与远程 iOS 登录的成对修改

跟 Team 给的登录密码（`cca team password`、`cli/src/cmd/login/fill.rs`）以及经 Swipt 操控远程 iOS 设备完成登录（`cli/src/cmd/login/ios.rs`、`ios_script.js`）有关。怎么实现、怎么测见 `docs/dev/team.md`「登录密码」与 `macos/PROTOCOL.md` 4.15；Team 的命令、`team devices --json` 通用的那几条在 `team.md`。

- `py login-fill` 的退出码（0 拿到了授权码、复制好了；3 拿到了、没复制成；2 自动填不了：没有 Team 给的密码、没允许辅助功能、不是 agy 的登录网址，照旧让用户抄；1 没等到、取消了）↔ bash `cmd_login_page` 的 `case`；`py team-password` 的 stdout（列出、只写账号、`set` / `off` 三种）、原因码（`bad_password` 带着原因重问）↔ bash `team_password` ↔ PROTOCOL 4.14、4.6 的题号（`team.password`、`team.password_new`、`team.password_again`）↔ Swift 的 `Handoff.teamPassword`、`CcaCommand.teamPasswordOff`、`ResultCode.teamPassword`、`FailCode`
- iOS 远程设备登录（Swipt）：`py ios-run` 的退出码（0 拿到回调网址或授权码；`RC_NEED_HUMAN` = 20 手机停在人机验证 / 两步验证 / 密码页保持亮屏；1 失败）↔ bash `ios_collect_code` 的 `q=ios.verify` 循环；`ios_script.js` 输出的 `CCA_IOS_RESULT` JSON ↔ `ios.rs` 的 `run_swipt_repl` ↔ 测试里假的 `swipt`；`_gui hello` 的 `ios_login`、`_gui state` 的 `config.ios_login`、`can.ios_login`、`account.ios_login` ↔ PROTOCOL 2.1、2.2、4.6、4.15 ↔ Swift 的 `HelloDoc.iosLogin`、`IOSLoginDefaults`、`IOSLoginConfig`、`Can.iosLogin`、`IOSLoginSection`、`ResultCode.ios*`
- 只填在哪：`Tool::pw_host`（`cli/src/core/tool.rs`，空的是登录不用密码）↔ bash 说的「只填在 ${host} 的登录页上」（辅助程序给的）↔ App 的说明（`TeamPasswordBlock` 写着「OpenAI、Google 的登录页」）↔ PROTOCOL 4.14「登录密码」；agy 登录完跳到的那一页：`fill.rs` 的 `callback` 与 `ios.rs` 照 `AGY_REDIRECT`（`cli/src/cmd/login.rs`），和贴回的整个网址认的是同一个
- 配置里 `login_passwords` 的样子：`doc_problems`（`team/doc.rs`，上限 `PW_MAX`）↔ `doc_login_passwords`、`pw_ok`（`password.rs`）↔ 导出导入（`config.rs`：version 3 账号那一行的 `password`）↔ docs/dev/team.md「设备拿到的配置」「导出、导入、修改配置」
- 假的页面（`FakeScreen`：`CCA_FAKE_AX` 指的 JSON，做了什么记在旁边的 `.log` 里：`TYPE 字`、`SUBMIT`、`FINISH`）↔ 假 app-server 的 `fill_wait`（`tests/tool/fake/mod.rs`：`$CCA_T/fill_wait` 是那份 `.log`，等 `SUBMIT`）↔ `fill.rs` 的单元测试、`tests/team.rs` 的 `login_passwords`、regress 10f / 10f2 写死的日志
- 经 SSH 让控机跑 swipt 的那条命令：`ios.rs` 的 `remote_swipt_command`（外面只有一个 `sh -c '…'`，登录 shell 是哪种都行；配置目录先 `export` 再运行，不写 `exec 变量=值 命令`；脚本整份读齐了再给 swipt，不落盘、不进命令行，`ios_script.js` 不能大过一个管道）↔ 假 `ssh` 的 `swiptmac`（tests/setup.sh：和 sshd 一样把命令交给登录 shell）↔ `ios.rs` 的单元测试、regress 10f2.ios
- 外部设备解析程序最多等多久：`ios.rs` 的 `RESOLVER_WAIT`（到点直接杀掉它，手机就停在没锁屏的样子）↔ App 的「测试 iOS 设备连接」跑完为止（`CcaCommand.iosTest` 的 `runsToCompletion`，别再给它设上限；等的时候写「可能要几分钟」：`ActivityKind.iosPrepare`）↔ PROTOCOL 1、4.15「等多久」；在 iOS 设备上登录时按「停止」，`ProcessTransport.startSession` 照参数里的 `--ios` 等 cca 收完尾才强杀（4.6）
- 在 iOS 设备上重新登录，先找到手机、再退出原来的登录（没找到时账号还登录着）：`cmd_login` 的 `LOGIN_KEPT` ↔ `ensure_login` ↔ `login_drop_kept`（`ios_remote_login`、`ios_agy_login` 里解析完就调）↔ `agy_login` 删 unified 的那一行 ↔ regress 10f2.ios 的 2c)
