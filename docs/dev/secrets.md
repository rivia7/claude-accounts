# 密钥：钥匙串、密钥文件和 API key

共享记下的 API key（keyshare）经设备统计的服务器同步，见 presence.md。

- 远程会话配对的密钥（remote.md）：两台机器配对时各存一把（32 个字节，存成 64 个十六进制字符），服务名 `cca-remote-<配对编号>`、账户名 `pair`，
  同样经 `ks_read` / `ks_write` / `ks_del`（没有钥匙串的系统是 `~/.cca/secrets/cca-remote-<配对编号>`）。只有辅助程序用（握手、给会话的说明加密），
  不交给任何客户端、不进命令行和环境变量；配对码也一样（`cca remote join` 从 stdin 交给辅助程序）。取消配对、`cca restore`（`py remote-forget`）时删掉。
  配对表 `~/.cca/remote/peers.json` 里没有密钥
- 会话共享的（remote.md「会话共享」）：给 Team 外面的链接换来的密钥和配对的一样存（同样的服务名，编号是它在服务器上的那个），收回、到期、会话结束、`cca restore` 时删掉；给 Team 里的设备的不存，每次从 Team 的盐、
  记下的随机数、两台的指纹算。共享表 `~/.cca/remote/share/shares.json` 里没有密钥。链接里有一次性的配对码（10 分钟内、一台设备用一次）：经 stdout 只给要它的人（终端、App 经内存里的管道、手机经加密的远程管理），等对方打开的进程从 stdin 拿它，
  不进命令行、日志、事件。打开别人的链接用的身份 `~/.cca/remote/share/guest_ed25519`（600，头一次打开时做）：`CCA_DIR_PRIVATE` 挡着，`cca restore` 的备份不带
- 私有仓库的 GitHub 令牌（release.md「私有版」）：服务名 `cca-update-token`、账户名 `github.com`，同样经 `ks_read` / `ks_write` / `ks_del`（没有钥匙串的系统是
  `~/.cca/secrets/cca-update-token`）。只有辅助程序用（`cli/src/cmd/edition.rs`）：`cca update private` 问到的经管道交给 `private-token set`，GitHub 认了才存；
  访问 GitHub 时写进 curl 从 stdin 读的配置（`-K -`），不进命令行和环境变量，只发给 `api.github.com`。掩码和存的时间记在 `~/.cca/update/private.json`
  （`_gui state` 照它说，不读钥匙串）。`cca update public --forget`、`cca restore` 删掉（GitHub 上的令牌要用户自己撤销）

- 密钥绝不进任何进程的命令行和环境变量：存钥匙串用 `security -i` 从 stdin 读命令、`-X` 十六进制（`-i` 里的命令失败也返回 0，必须读回来比对；只收可见 ASCII，否则 `-w` 输出十六进制）；交给 Claude Code 用 `--settings` 里的 `apiKeyHelper`（回调 `cca _api-key <账号目录名>`，只给账号表里现有的账号），地址和模型也放在这份 `--settings` 的 env 里（优先级高于共享 settings.json 和进程环境；第二个 `--settings` 会把它整个顶掉）。env 会出现在命令行上，所以像密钥的变量名（`ENV_SECRETISH`）不收
- 钥匙串里第三方 API 的 key：服务名 `cca-api-<账号目录名>`，账户名是接口的域名（换服务商就取不到旧 key）。代码里叫 secret（`secret-*` 子命令），免得和账号表的"键"混了。cca 存过的记在 config.json 的 `api_keys`，`secrets-forget` 据此清掉已经不在账号表里的（`cca edit` 之后、每次启动、`cca restore` 时全部清）
- Linux 上没有钥匙串（`keyfile_store`：不是 macOS，或者 `CCA_KEYSTORE=file`，只给测试）：key 存成 `~/.cca/secrets/<服务名>`（目录 700、文件 600，内容 `{"v":1,"host":域名,"key":…}`，域名对不上算没有，和钥匙串的账户名一个意思；`O_EXCL|O_NOFOLLOW` 建临时文件、fsync 后原子替换）。服务名、`api_keys` / `ref_keys` / `key_hints` 的记账和钥匙串一样，只在 `kc_read` / `kc_put` / `kc_del` 里分开，退出码照 `security` 的（没有 44、读不了 1）。文案用 bash 的 `${KEYSTORE}`（钥匙串 / 密钥文件）、`${KEYSTORE_AT}`、`${KEYSTORE_CRED}` 和 辅助程序的 `keystore_name()`，失败的说明按 `keyfile_store` 分开（文件的说权限和磁盘空间）。Claude Code 在 Linux 上把自己的登录凭证写在 `CLAUDE_CONFIG_DIR/.credentials.json`：`claude_logout` 删它（macOS 上删钥匙串条目）。它和 `secrets/**` 都在 `CCA_DIR_PRIVATE` 里
- 官方账号记下备查的 API key（`cca [codex|agy] key 账号`，App 的「记录 API key…」；控制台里建的 key 之类）：服务名 `cca-ref-<账号目录名>`（Codex `cca-codex-ref-`、Antigravity `cca-agy-ref-`），账户名 `reference`，config.json 记在 `ref_keys`。cca **绝不**拿它登录或启动账号（会变成按量计费）：`_api-key`、`--settings` 只给第三方 API 账号，前缀分开也免得 `cca edit` 把 API 账号改成官方账号时把 key 留下。`key_hints` 记每个 key 的掩码（`key_hint`：开头 8 个字符里最后一个 `-` 以前的前缀 + … + 最后 4 个；短于 24 个字符的不给）和存的时候的域名，`_gui state` 的 `api_key` 照它说、不读钥匙串（旧版本存的没有掩码，读到 key 时 `kc_hint` 补上）。`--show` 把 key 原样打到 stdout（App 经内存里的管道读，不能是 runsToCompletion；在 Claude Code 的会话里（有 `CLAUDECODE`、没有 `CCA_EVENTS`）不给，免得进对话记录），`--forget` 要同意（`key_forget`）。`cca rm`（`logout_account`）、`restore`（`secrets-forget all`，确认清单里说了）一起删；`cca edit` 删掉账号后 `secrets-forget` 也删，删了找不回来所以往 stderr 说一声（带掩码）；重新登录、改别名不动。`key_hints` 总记着存的时候的域名（短的 key 没有掩码，hint 是空字符串），换了服务商才认得出。App 的明文只在 `KeyReveal`（不被观察）里，复制走 `copySecret`（标成机密、60 秒后清），绝不走 `AppModel.copy`（会把文字放进提示和读屏）
- Team 给的收登录邮件的 Gmail 的应用专用密码（team.md「收登录邮件的 Gmail」，3.8.0 起）：不进钥匙串。管理员输入时只经 stdin（终端的 `ask_secret`、App 的答案管道）交给 `py team-mail … set`，登录 Gmail 核对过才存进 admin.json 的 `config.account_gmail`（默认的那个是 `config.default_gmail`，4.1.17 起），跟着配置加密、签名发给拿到这个账号的设备（`~/.cca/teams/<编号>/doc.json`，600；`teams/**` 在 `CCA_DIR_PRIVATE` 里，`cca restore` 的备份不带 `admin.json`、`doc.json`），设备上只在辅助程序里经 TLS 交给 Gmail 的 LOGIN（`Gmail` 的 Debug 里只有地址）；`team devices --json`、`mail status`、事件里都没有它。导出的配置文件里是明文（和节点的密钥一样，文件 600）
- Team 给的登录密码（team.md「登录密码」，3.8.9 起：ChatGPT、Gemini 账号的）：不进钥匙串。管理员输入时只经 stdin（终端的 `ask_secret`、App 的答案管道）交给 `py team-password … set`（不登录核对），存进 admin.json 的 `config.login_passwords`，跟着配置加密、签名发给拿到这个账号的设备（`~/.cca/teams/<编号>/doc.json`，600；`teams/**` 在 `CCA_DIR_PRIVATE` 里，`cca restore` 的备份不带 `admin.json`、`doc.json`）。设备上只在辅助程序里经 macOS 的辅助功能填进账号专属的 Chrome 的登录页（`login/fill.rs`：只填在这个工具的登录网站上、页面上是这个账号时，一次登录只填一次），不进命令行、环境变量、剪贴板；`team devices --json`、事件、给人看的话里都没有它（`CCA_FAKE_AX` 的假页面把填的字记进日志，只在测试里：HOME 换过时才认它）。导出的配置文件里是明文（文件 600）

- 在 iPhone 上登录用的（ios-login.md）：这台机器自己配的只记 SSH 私钥的路径。Team 给的私钥（4.1.19 起，team.md「iOS 登录」）不进钥匙串：管理员写的是文件的路径，辅助程序自己读，存进 admin.json 的 `config.ios_login`，跟着配置加密、签名发给拿到账号的设备
  （`doc.json`，600）；ssh 只认文件，要连时写成 `~/.cca/teams/<编号>/ios_key`（600，`teams/**` 在 `CCA_DIR_PRIVATE` 里，`cca restore` 的备份不带它），Team 换了、去掉了跟着换、删掉。命令行上只有这个路径；`team devices --json`、`_gui state`、事件、错误里只有指纹。导出的配置文件里是明文（文件 600）。控机上 Swipt 的 Device Hub 令牌、`devices.json` 里手机的令牌只在控机上读、不离开那台 Mac；登录网址、`state`、
  Team 给的登录密码经 `swipt repl run -` 的 stdin 交过去（控机在别处时经 SSH 的 stdin）。看手机画面的本机地址带一次性凭证，登录完就没了，只交给 App（事件文件）和本机的浏览器（经 `osascript` 的 stdin）

- `CCA-Chromium` 浏览器安全主密钥（browser.md）：服务名 `cca-browser-safe-storage`、账户名 `master-key-v1`（256-bit 随机十六进制，经 `security -i` stdin 存入钥匙串；无假 `security` 的沙箱测试落在沙箱内 `.cca/secrets/cca-browser-safe-storage`，绝不碰宿主机钥匙串）。由它 HMAC 派生 `OSCrypt` 口令，冷启动时在 `<账号目录>/chrome/.oscrypt-<随机>.key`（`0600`、`CCA_DIR_PRIVATE` 挡着）写一次性密钥文件，经 `open --env CCA_OS_CRYPT_PASSWORD_FILE=…` 交给内核，内核读完自己删（cca 等它读走，20 秒没读走的才由 cca 删），避免 Ad-hoc 签名内核升级弹钥匙串授权框，同时让跨 Mac 导出导入可纯离线加解密 SQLite `v11`/`v10` Cookie。卸载（`cca restore` 的 `secrets-forget all`）时清除。
- 导出账号浏览器的资料用的口令（browser.md「导出、导入」，4.0.27 起）：不存。终端里 `ask_secret` 问（导出问两遍），App 里经提问会话的密文框（`browser.export`、`browser.pass`）；
  只经 stdin 交给 `py browser-data export|peek|import`（bash 的 `printf` 内建命令），不进命令行和环境。导出的文件只给自己读写（600），里面的 Cookie 是明文、用口令封着
  （pbkdf2-sha256 600000 次、AES-256-GCM）；本机的备份（`browser-backups`，`CCA_DIR_PRIVATE` 挡着）里的 Cookie 是用这台 Mac 钥匙串主密钥加密的 SQLite `v11` 密文
## 测试
- 钥匙串：假 `security` 把条目存在 `$T/keychain/<服务名>/<账户名>`，命令行记在 `security.log`、`-i` 读到的命令记在 `security.stdin`；`touch "$T/keychain_locked"` 模拟存不进去，`touch "$T/keychain_unreadable"` 模拟读不了（`find-generic-password` 退出码 51：`key --show` 的 `keychain_unavailable`）。官方账号记下备查的 key 在 `cca-ref-<账号目录名>/reference`（Codex `cca-codex-ref-`）。假 `env` 把每次的命令行记在 `$T/env.log`（检查 key 没进命令行）。`cca edit` 用 `EDITOR="$T/edit.sh" CCA_TEST_EDIT='j.pop("x")'` 这样改表
- 密钥文件（regress.sh 10c 末尾）：`run CCA_KEYSTORE=file …` 让 macOS 上也存成 `~/.cca/secrets` 下的文件（不碰假 `security`，security.log 里不该有新行）
- 第三方 API：假 `curl` 对 `https://api*.example.com/*` 回 401（直连记 `CURL api direct`），`touch "$T/api_down"` 连不上；假 `claude` 遇到 `--settings` 记下 `SETTINGS: env=…`，并像 Claude Code 一样执行 apiKeyHelper，取到的 key 写进 `$T/claude.key`（不进日志）
