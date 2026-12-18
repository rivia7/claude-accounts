---
paths:
  - "cli/src/cmd/agyapp.rs"
  - "docs/dev/desktop.md"
---

# Antigravity App 的成对修改

Gemini 账号按账号打开 Antigravity App（`cca agy app`，4.0.22 起）：账号自己的 HOME（app-home）、拷给它的登录文件、shell 配置文件的套层、后台的看守。
怎么实现、怎么测见 docs/dev/desktop.md「Antigravity App」；打开桌面 App 共用的那一套（`cmd_app`、启动锁、lsof 核实、启动记录、程序坞）也在那一份。

- 认不认这一版：`agyapp.rs` 的 `LS_REL`、`LS_NEEDS`（后台服务的程序文件里要有的两段字）、`LS_UNIFIED`（再有它才认 unified 的登录）↔ `tests/setup.sh` 假的 `Antigravity.app` 的 `language_server` ↔ 回归 10f2「不认」那两条（换掉它）；
  记下的结果 `APP_PROBE`（`~/.cca/agy/app-probe.json`）改了样子换个文件名（旧版 cca 还读原来那一份；只加一项不用换：没有那一项就再查一遍）；退出码 3、5（还不认 unified 的）↔ bash `agy_app_prepare` 的 `app_profile_unsupported`，4（没登录）↔ 「还没登录」
- 登录文件：`APP_TOKEN`（`jetski-standalone-oauth-token`）和 agy 自己的 `AGY_TOKEN`，各自 unified 的那一份和记号（`tool.rs` 的 `agy_token`，docs/dev/accounts.md「agy 的两种登录」）↔ `accounts.rs` 的 `CCA_DIR_PRIVATE`（`guard.rs` 的测试、回归的 `P1`）↔ `cca restore` 备份的 `--exclude` ↔ bash `agy_logout` 删的、`agy_login` 先去掉的 ↔ 假 agy 的 `token_path` ↔ 回归里「没出现在 cca 写的文件里」那一条的 `--exclude`；
  app-home 本身、Antigravity App 的资料目录 `desktop` 也在 `CCA_DIR_PRIVATE` 里（`.gemini` 链到账号的数据目录）
- 出口：bash `app_open` 给的四个代理变量、`NO_PROXY`、`--proxy-server`、`--proxy-bypass-list`（`CCA_PROXY_BYPASS`）↔ `wrapper` 设回的那几个、去掉的 `ALL_PROXY` ↔ `ls_problem`、`browser_problem` 核对的 ↔ `agy_app_started` 交给看守的参数（`agy-app-watch start` 的参数个数）
- 继承变量：bash 的 `AGY_INHERITED_RE`、`INHERITED_KEEP`（和 `cca agy` 同一份）↔ `agy_app_prepare`、`agy_app_started` 传给 `agy-app-home`、`agy-app-watch` 的最后两个参数（参数个数两边一起改）↔ `wrapper` 的 `unset_inherited` ↔ `swaps`（只查名单里会顶替登录的那几个：App 自己给后台服务设 `AGY_*`、`ANTIGRAVITY_*`，照整份名单查会每次都关掉 App）↔ 单元测试的 `bash_re`（照 cca 里 `名字='…'` 那一行读）
- IDE 的向导：`IDE_MARK`（数据目录里空的 `antigravity-ide`）↔ App 的 `shouldShowIdeInstallWizard`（2.39.0：资料目录里没记过、`antigravity-ide` 不在、`antigravity` 在才弹，后台服务等它）↔ 回归 10f2 那一条；App 换了条件跟着改
- App 读环境的那一句：`ENV_MARK`（Antigravity 的 loginShellEnv.js）、`WRAPPED` ↔ zsh、bash 读配置文件的先后（`shells_end_with_the_accounts_exit` 用真的 shell 测）；App 换了读环境的做法时这两样跟着改
- 认进程：`is_app`（`Contents/MacOS/Antigravity`）↔ `tool.rs` agy 的 `app_proc`（设备统计、`_gui state` 的 `app.running`）↔ bash 的 `agy_app_pid`（`app_pid Antigravity`）；`ours` 认的 `--user-data-dir=` ↔ `app_open` 的 `--args`
- 叫法、下载页、bundle id：`tool.rs` 的 `app_label`「Antigravity App」↔ Mac `AppModel.appLabel`、iPhone `CostTexts.appLabel`、Android `AccountTexts.appLabel` 没有 cca 给的名字时的那一份；
  `agy_app_missing` ↔ Mac 的 `Remedy.antigravityDownload`；`agy_app_path` 认的 `com.google.antigravity` ↔ Mac `CcaApp.desktopApps` ↔ PROTOCOL 1
- 4.0.23 的 Gemini 的 App 窗口去掉以后留下的兼容（desktop.md「Gemini 的 App 窗口（4.0.23 加、4.0.24 去掉）」）：`launchers.rs` 的 `GEMINI_GONE`（4.0.23 的启动器标记）↔ bash `update_after` 认的 `Gemini *.app`（4.0.23 的启动器名字的前缀）↔ 回归 10f2、11b 那几条；
  `cmd_gemini`（改开网页版）↔ dispatch 的 `gemini)`；`can.gemini` 总是 false（`gui.rs`）↔ PROTOCOL 2.2 ↔ `Generic.swift` ↔ 10f2 那一条
- 共享：`AGY_SHARED`、`AGY_PRECREATE` 里 `antigravity/` 下的几项 ↔ docs/dev/isolation.md；App 新加了在 `~/.gemini/antigravity` 下的会话、记忆目录时看要不要加（未知的默认各账号自己的）
