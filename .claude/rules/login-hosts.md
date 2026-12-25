---
paths:
  - "cli/src/cmd/login/ios_host.rs"
  - "cli/src/cmd/login/ios_import.rs"
  - "cli/src/cmd/login/ios_ssh.rs"
  - "cli/src/cmd/login/ios_find.rs"
  - "cli/src/cmd/login/ios.rs"
  - "cli/src/cmd/team/admin/ios.rs"
  - "cli/src/cmd/team/admin/config.rs"
  - "macos/Sources/CcaApp/IOSLoginSection.swift"
---

# 怎么连登录用的 iPhone 的成对修改

手机接在哪台 Mac 上、用什么登录它、那里的 Swipt 在哪：这台机器上配的（`cca ios setup`）和 Team 写的（`cca team ios`）。怎么实现、怎么测见 docs/dev/ios-login.md「用哪台手机」「用 Team 的设置」「经 SSH 连控机」、docs/dev/team.md「iOS 登录」；登录本身的在 `login.md`。

- Team 指定的手机、怎么连（`cca team ios`，docs/dev/team.md「iOS 登录」）：`py team-ios` 的参数、stdout（开头十行，再一个账号一行；`host` / `here` 的四行，退出码 3 是要先同意的指纹、那台 Mac）、原因码 ↔ bash `team_ios` ↔ `tests/team.rs` 的 `IOS_HEAD` ↔ PROTOCOL 4.14、4.6（`team.ios_device`、`team.ios_host`）↔ Swift 的 `Handoff.teamIOS*`、`CcaCommand.teamIOS`、`TeamIOSBlock`；`config.ios_login` 的样子：`doc_problems` ↔ `doc_ios` ↔ 导出导入（`config.rs` 的 version 5，`ssh`、`config_home` 以外的几项是 6，私钥本身、`known_hosts` 是 9）↔ team.md「设备拿到的配置」；设备名的规矩 `device_problem` 绑定、设置、Team 共用
- Team 给的 SSH 私钥、控机的主机密钥（`ios_ssh.rs` 的 `Creds`）：配置里的键 `private_key`、`known_hosts`（不能写进 `ssh_key`：旧版本整份不收）↔ `doc_problems` 的上限 `KEY_LEN` ↔ 文件里的 `ssh_key`、`known_hosts`（`config.rs`）；同意项 `team_ios_key`（`编号:指纹`）↔ PROTOCOL 4.2 ↔ `ConsentItem.teamIOSKey`；给 App 的 `key_fingerprint`、`host_fingerprint` ↔ `IOSHost`；写成的文件 `ios_key`（`KEY_FILE`）↔ `cca restore` 的 `--exclude`（`ios_host` 不是密钥，不用）；`Link::argv` 的参数 ↔ regress 10f2.ios、`tests/team.rs` 的 `phone_settings`
- 怎么连的六项（`ios_host.rs` 的 `KEYS`、`Host`）：config.json 的 `ios` ↔ Team 的 `ios_login` ↔ `py ios-setup show` 的几行 ↔ bash 的 `ios_host_ask`（`cca ios setup`、`cca team ios --host` 共用的表单，字段就叫这几个名字）、`ios_setup_cmd`、`team_ios_key` ↔ PROTOCOL 4.6 ↔ Swift 的 `IOSHost`；这台机器上的规矩 `own_problem`、Team 里的 `team_problem` ↔ bash 的校验 `ios_path` / `ios_key`、`ios_dir`、`ios_program`、`ios_token_file`
- 这台机器照 Team 的来（`cca ios import`）：`py ios-import` 的输出（一个 Team 八行）、`held`、`apply` ↔ bash `ios_import_each`、`ios_agree`；同意项 `ios_import`（`编号:摘要`）、原因码 `ios_no_team`、`ios_program` ↔ PROTOCOL 4.2、4.14、4.15 ↔ Swift 的 `ConsentItem.iosImport`、`FailCode`、`CcaCommand.iosImport`、`AppModel.iosImport`；会运行 Team 的设备解析程序的命令（登录、`ios test`、`login-page --ios`）都先 `ios_agree`
