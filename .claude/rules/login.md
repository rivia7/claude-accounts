---
paths:
  - "cli/src/cmd/login/fill.rs"
  - "cli/src/cmd/login/ios*"
  - "cli/src/cmd/login/agy.rs"
  - "cli/src/cmd/login/catch.rs"
  - "cli/src/cmd/team/admin/ios.rs"
  - "cli/src/cmd/team/admin/password.rs"
  - "macos/Sources/CcaApp/IOSLoginSection.swift"
  - "macos/Sources/CcaApp/IOSRemoteView.swift"
  - "macos/Sources/CcaApp/IOSVideoPipeline.swift"
  - "macos/Sources/CcaKit/Model/IOSRemoteCodec.swift"
  - "tests/tool/fake/codex_server.rs"
---

# 登录时自动填密码与远程 iOS 登录的成对修改

跟 Team 给的登录密码（`cca team password`、`cli/src/cmd/login/fill.rs`）以及经 Swipt 操控远程 iOS 设备完成登录（`cli/src/cmd/login/ios*`）有关；脚本没走完时请 Gemini 接着做的在 `login-helper.md`。怎么实现、怎么测见 `docs/dev/team.md`「登录密码」、`docs/dev/ios-login.md`（接口是 PROTOCOL 4.15）；Team 的命令、`team devices --json` 通用的那几条在 `team.md`。

- `py login-fill` 的退出码（0 拿到了授权码、复制好了；3 拿到了、没复制成；2 自动填不了：没有 Team 给的密码、没允许辅助功能、不是 agy 的登录网址，照旧让用户抄；1 没等到、取消了）↔ bash `cmd_login_page` 的 `case`；`py team-password` 的 stdout（列出、只写账号、`set` / `off` 三种）、原因码（`bad_password` 带着原因重问）↔ bash `team_password` ↔ PROTOCOL 4.14、4.6 的题号（`team.password`、`team.password_new`、`team.password_again`）↔ Swift 的 `Handoff.teamPassword`、`CcaCommand.teamPasswordOff`、`ResultCode.teamPassword`、`FailCode`
- iOS 远程设备登录（Swipt）：`py ios-run` 的参数（会话文件、`start` / `collect` / `lock`、开着画面时的 `keep`）和退出码（0 拿到回调网址或授权码；`RC_NEED_HUMAN` = 20 手机停在人机验证 / 两步验证 / 密码页保持亮屏，stdout 是为什么停下、最晚几点做完（只有 Codex 有）；`RC_HELPER` = 21 脚本没走完；1 失败）↔ bash `ios_collect_code` 的循环、`q=ios.verify`；`py ios-ready` 的 0 / 1 / 3 ↔ bash `login_use_ios`；脚本（`ios_script.js`、`ios_flow.js`、`ios_step.js`，`swipt_script` 照阶段拼）输出的 `CCA_IOS_RESULT` JSON ↔ `ios.rs` 的 `run_swipt_repl` ↔ 测试里假的 `swipt`；`_gui hello` 的 `ios_login`、`_gui state` 的 `config.ios_login`（六项、`teams` 的 `state`）、`can.ios_login`、`account.ios_login`（`source` 的几种、`team`、`prepares`、`held`）↔ PROTOCOL 2.1、2.2、4.6、4.15 ↔ Swift 的 `HelloDoc.iosLogin`、`IOSLoginDefaults`、`IOSHost`、`IOSTeamHost`、`IOSLoginConfig`、`Can.iosLogin`、`IOSLoginSection`、`ResultCode.ios*`；脚本里整行的注释、空行、每行开头的缩进不发给 swipt（`swipt_script`；所以别写跨行的反引号字符串）↔ `tests/ios_script.mjs` 也这样去掉了再跑
- 登录时手机的实时画面：`py ios-remote` 的参数（会话文件、环境文件、`app` / `open` / `link`，等人验证时才开的前面加 `ask-`，账号键）和写进环境文件的 `rweb` ↔ bash `ios_screen_start`、`ios_collect_code`；会话文件旁边的 `.hands`（`HANDS`：在时人能操作，里面有字是那一问说了画面还在连，桥要接着说开没开好）↔ `ios_collect_code` 放上、拿掉 ↔ 桥告诉人的（`Teller`：`screen` 事件的 `hands`、终端里补的那一行；网页问的 `/state/<凭证>`）↔ App 的 `Flow.handsOn`；`screen` 事件（`tell_screen`）↔ PROTOCOL 4.1 ↔ Swift 的 `ScreenEvent`、`FlowSheet`、`IOSRemoteView`、`IOSRemoteCodec`；先结束画面、断开了再锁屏（`ios_screen_stop` 等的是那个进程本身，别改成经 `py` 起）；`swipt-remote.1` 的消息 ↔ `ios_viewer.html` ↔ 测试里假的 Hub（`ios_hub.rb`）
- 只填在哪：`Tool::pw_host`（`cli/src/core/tool.rs`，空的是登录不用密码）↔ 在 iPhone 上登录时的 `PAGES`（`ios_script.js`）↔ bash 说的「只填在 ${host} 的登录页上」（辅助程序给的）↔ App 的说明（`TeamPasswordBlock` 写着「OpenAI、Google 的登录页」）↔ PROTOCOL 4.14「登录密码」；agy 登录完跳到的那一页：`fill.rs` 的 `callback` 与 `ios.rs` 照 `AGY_REDIRECT`（`cli/src/cmd/login.rs`），和贴回的整个网址认的是同一个
- 配置里 `login_passwords` 的样子：`doc_problems`（`team/doc.rs`，上限 `PW_MAX`）↔ `doc_login_passwords`、`pw_ok`（`password.rs`）↔ 导出导入（`config.rs`：version 3 账号那一行的 `password`）↔ docs/dev/team.md「设备拿到的配置」「导出、导入、修改配置」
- 假的页面（`FakeScreen`：`CCA_FAKE_AX` 指的 JSON，做了什么记在旁边的 `.log` 里：`TYPE 字`、`SUBMIT`、`FINISH`）↔ 假 app-server 的 `fill_wait`（`tests/tool/fake/mod.rs`：`$CCA_T/fill_wait` 是那份 `.log`，等 `SUBMIT`）↔ `fill.rs` 的单元测试、`tests/team.rs` 的 `login_passwords`、regress 10f / 10f2 写死的日志
- Team 指定的手机、怎么连（`cca team ios`，docs/dev/team.md「iOS 登录」）：`py team-ios` 的参数、stdout（开头十行，再一个账号一行）、原因码 ↔ bash `team_ios` ↔ `tests/team.rs` 的 `IOS_HEAD` ↔ PROTOCOL 4.14、4.6（`team.ios_device`、`team.ios_host`）↔ Swift 的 `Handoff.teamIOS*`、`CcaCommand.teamIOS`、`TeamIOSBlock`；`config.ios_login` 的样子：`doc_problems` ↔ `doc_ios` ↔ 导出导入（`config.rs` 的 version 5，`ssh`、`config_home` 以外的几项是 6）↔ team.md「设备拿到的配置」；设备名的规矩 `device_problem` 绑定、设置、Team 共用
- 怎么连的六项（`ios_host.rs` 的 `KEYS`、`Host`）：config.json 的 `ios` ↔ Team 的 `ios_login` ↔ `py ios-setup show` 的几行 ↔ bash 的 `ios_host_ask`（`cca ios setup`、`cca team ios --host` 共用的表单，字段就叫这几个名字）、`ios_setup_cmd`、`team_ios_key` ↔ PROTOCOL 4.6 ↔ Swift 的 `IOSHost`；这台机器上的规矩 `own_problem`、Team 里的 `team_problem` ↔ bash 的校验 `ios_path` / `ios_key`、`ios_dir`、`ios_program`、`ios_token_file`
- 这台机器照 Team 的来（`cca ios import`）：`py ios-import` 的输出（一个 Team 八行）、`held`、`apply` ↔ bash `ios_import_each`、`ios_agree`；同意项 `ios_import`（`编号:摘要`）、原因码 `ios_no_team`、`ios_program` ↔ PROTOCOL 4.2、4.14、4.15 ↔ Swift 的 `ConsentItem.iosImport`、`FailCode`、`CcaCommand.iosImport`、`AppModel.iosImport`；会运行 Team 的设备解析程序的命令（登录、`ios test`、`login-page --ios`）都先 `ios_agree`
- 经 SSH 让控机跑 swipt 的那条命令：`ios.rs` 的 `remote_swipt_command`（外面只有一个 `sh -c '…'`，登录 shell 是哪种都行；配置目录先 `export` 再运行，不写 `exec 变量=值 命令`；脚本整份读齐了再给 swipt，不落盘、不进命令行，拼好的不能大过一个管道）↔ 假 `ssh` 的 `swiptmac`（tests/setup.sh：和 sshd 一样把命令交给登录 shell）↔ `ios.rs` 的单元测试、regress 10f2.ios
- 外部设备解析程序最多等多久：`ios.rs` 的 `RESOLVER_WAIT`（到点直接杀掉它，手机就停在没锁屏的样子）↔ App 的「测试 iOS 设备连接」跑完为止（`CcaCommand.iosTest` 的 `runsToCompletion`，别再给它设上限；等的时候写「可能要几分钟」：`ActivityKind.iosPrepare`）↔ PROTOCOL 1、4.15「等多久」；在 iOS 设备上登录时按「停止」，`ProcessTransport.startSession` 照参数里的 `--ios` 等 cca 收完尾才强杀（4.6）
- 在 iOS 设备上重新登录，先找到手机、再退出原来的登录（没找到时账号还登录着）：`cmd_login` 的 `LOGIN_KEPT` ↔ `ensure_login` ↔ `login_drop_kept`（`ios_remote_login`、`ios_agy_login` 里解析完就调）↔ `agy_login` 删 unified 的那一行 ↔ regress 10f2.ios 的 2c)
