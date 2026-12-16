# 账号浏览器的资料（`cca [codex|agy] browser`）

每个官方账号的专属 Chrome（网页版、登录、邮箱助手打开的链接）一直用同一份资料：有编号、能在这台 Mac 上备份和恢复、能导出到另一台 Mac 上。
2026-12-16 维护者要的（「参考 cca-browser 的方案替换当前的本地浏览器 Profile 方案，固定每个账号的浏览器配置文件并支持备份和转移」）；
做法是 Claude 定的，维护者还没看过。只在 macOS 上（Linux 没有账号专属的浏览器）；第三方 API 账号没有。

## 定下来的
- 从 cca-browser（维护者自己的多开浏览器）拿的：一个账号一份固定的资料（编号跟着资料走，改别名、换节点都不变）、资料能备份、换一台机器能带过去（导出成一个用口令加密的文件）。
- 没拿的：指纹内核和改 UA / Canvas / WebGL（cca 用的是真的 Chrome，隔离靠资料目录和出口，isolation.md）、开着远程调试端口、每次启动重新注入 Cookie
  （cca 的 Chrome 自己存 Cookie，用这台 Mac 的密钥加密，不用注入）、代理网关、TOTP、批量建、窗口排列、扩展中心、AdsPower 的接口。
- 本机的备份不加密：是资料目录的一份克隆（APFS 上 `std::fs::copy` 是克隆，几乎不占地方、一模一样）。Cookie 本来就是 Chrome 用钥匙串里这台 Mac 的密钥加密的，
  所以备份只在这台 Mac 上恢复得了；不用起 Chrome、不加新的密钥。原来的方案是用 cca 自己在钥匙串里的密钥加密，改了：保真、简单，安全性一样（备份在 `~/.cca` 里，`CCA_DIR_PRIVATE` 挡着）。
- 换一台 Mac 要导出：Chrome 的 Cookie 用这台 Mac 的密钥加密，拷资料目录过去读不出来。导出时起一个无界面的 Chrome 读出明文的 Cookie，和书签、Local Storage
  一起用口令加密成一个文件；另一台 Mac 上导入时再起无界面的 Chrome 写进去（用那台 Mac 的密钥加密）。历史、保存的密码、扩展、缓存不带。
- 恢复要同意（`browser_restore`，默认同意：现在的先自动备份，换错了能换回来）；备份不用问。导出、导入要口令，都在这台电脑上做（手机做不了，见「四端」）。

## 资料和记录
- 资料目录：`~/.cca/[codex/|agy/]accounts/<账号>/chrome`（`py private-profile 账号 browser`，Chrome 的 `--user-data-dir`）。记录：账号目录里的 `browser.json`
  （`id` 16 个十六进制字符的随机编号、`created`、`device` 在哪台设备上建的、`from` 从哪台 Mac 导入的：`device`、`made` 导出的时间、`at` 导入的时间）。
  第一次经 cca 打开这个账号的 Chrome、第一次备份或导出时建（`ensure_record`，`session.rs` 的 `browser_profile` 打开前调它）。
- 新建的资料先写进去的偏好（`fresh_prefs`，只给还没有 `Preferences` 的：已有的资料可能登录了 Chrome，改了会被登出）：`signin.allowed`、`signin.allowed_on_next_startup`
  都是 false（关掉 Chrome 自己的登录和同步；不然账号的历史、密码会同步进某个 Google 账号，几个账号经它连在一起；网页上登录照旧），不显示欢迎页。
  `allowed_on_next_startup` 也要写：Chrome 起来时拿它盖掉 `allowed`（2026-12-16 实测 Chrome 159）。
- `_gui state` 的账号的 `browser`、`can.browser`（PROTOCOL 2.2、4.4b，`browser.rs` 的 `state_view`）；手机的账号的状态里是 `browser`（只给能远程管理的手机，见「四端」）。

## 本机的备份和恢复
- 备份在账号目录的 `browser-backups/<编号>/`：`profile/`（资料目录的克隆）和 `backup.json`（时间、大小、文件数、`auto`：恢复前、导入前自动备份的是 `restore`、`import`）。
  编号是这台 Mac 的本地时间 `20261216-101500`，同一秒里再来是 `-2`、`-3`……（比这一秒里还在的都大，清掉了的不再用）；先后照 `backup.json` 的时间，不照编号的字
  （夏令时结束时本地时间往回走，`-10` 的字也排在 `-9` 前面）。
- 跳过的：名字以 cache 结尾的目录（Cache、Code Cache、GPUCache……）、`SKIP_DIRS`（崩溃报告、能再下载的组件）、顶层的 `Singleton*`（正在用的标记）、链接（从不跟着链接走）、
  不是普通文件的。每个账号留 `KEEP`（5）份，手动的、自动的一起算；刚要恢复的那一份不删。
- 恢复：`pick`（最新的、第几新的、编号）→ 拿着启动锁（fd 9）确认这个账号的 Chrome 没开着（`browser_closed`；辅助程序再看一次 `SingletonLock` 指着的进程）→
  `consent browser_restore 账号目录名:备份的编号` → 现在的先自动备份（`auto: restore`）→ 克隆那一份到临时目录，换上（`swap_in`：原来的先挪到 `.old-<进程号>`，换好了才删）。
  中途被打断（进程没了）：下一次 `tidy` 把 `.old-<进程号>` 换回去，删掉半截的 `.work-*`。
- 换上以后（恢复、导入）：各份资料标成上次是正常退出的（不弹「Chrome 未正确关闭」），再照常写账号专属的偏好（`after_swap`）。

## 导出、导入（换一台 Mac）
- 文件：`CCAB`、版本 1、4 个字节的大端头长度、JSON 的头（`pbkdf2-sha256`，600000 次，盐、nonce），后面是 AES-256-GCM（头当附加数据）封的 zlib 压过的 JSON：
  工具、邮箱、别名、导出的时间和设备、资料的记录、Cookie（CDP 的样子）、文件（书签、`Default/Local Storage/leveldb` 里除了锁和日志的，一共最多 `FILES_MAX`）。
  `pack.rs`；文件最大 `FILE_MAX`，只给自己读写（600）。口令至少 `PASS_MIN`（8）个字符，只经 stdin 交给辅助程序（bash 的 `printf` 内建命令，不进命令行和环境）；
  App 里经提问会话的密文框（`browser.export`、`browser.pass`，PROTOCOL 4.6）。口令不对试 5 次。
- 无界面的 Chrome（`cdp.rs`）：`--headless=new --remote-debugging-pipe`（经 fd 3、4 说 CDP，消息以 NUL 结尾；不开调试端口）、临时的资料目录（导出时先把 Cookie 库拷过去，
  不碰账号的资料）、代理指向没人听的 `http://127.0.0.1:9`（它不联网）、关掉同步、扩展、后台联网。不加 `--use-mock-keychain`：要的就是钥匙串里这台 Mac 的密钥
  （2026-12-16 实测 Chrome 159：有界面、无界面写的都是 `v11`，同一个密钥）。起之前 `cloexec_inherited`：bash 拿着的启动锁（fd 9）这些不传给它。
- 导出读的是 `Storage.getCookies`（过期的它不给）。导入：临时资料目录里 `Storage.setCookies`（一批里有一条它不收就整批不收：一条一条再来，数没收下的）→ 退出（退出时才写完）→
  拷一份再起一次读回来核对，少了就停（`browser_chrome`，不换）→ 新的资料目录里放 Cookie 库、书签、Local Storage，别的等 Chrome 第一次起来时自己建 → 现在的先自动备份
  （`auto: import`）→ 换上 → 记录里的编号换成导出的那一份的，`from` 记下从哪来。导入只认导出时带的那几种路径（`import_path_ok`）。
- 核对的是哪个账号：文件里的工具不是这一种（`browser_mismatch`，说该用哪条命令）、邮箱不是这个账号的（`browser_mismatch`）、没写账号时照邮箱找这台的账号（没有是 `browser_no_account`）。
- 已知的：Google 的登录绑着设备（DBSC：设备绑定的会话凭证），导入后 Gemini 这类可能要重新登录一次；分区的 Cookie（`partitionKey`）照带；
  这台的 Chrome 不收的（`Storage.setCookies` 报错的）算没收下的，说有几条，不停。导出时读不出 Cookie（钥匙串打不开）是 `browser_empty`，不导出一份空的。

## 四端、三种工具
- 命令行：`cca [codex|agy] browser [账号]`（看）、`backup [账号]`、`restore [账号] [编号]`、`export <账号> <文件> [--force]`、`import [账号] <文件>`（`cmd_browser_data`）；
  `py browser-data status|backup|pick|restore|export|peek|import`（stdout 一行一项，没做成是一行 `原因码\t原因`、退出码 1）。都要先退出这个账号的 Chrome（`browser_open`）。
- Mac App：账号页「浏览器资料」一节（`BrowserSection`：这份资料、从哪来、几份备份和各自的「恢复…」、标题上的「备份」、「导出…」「导入…」用保存 / 打开面板选文件）。PROTOCOL 4.4b。
- 手机（iPhone、Android）：经远程管理请电脑备份、恢复（`browser_backup`、`browser_restore`，launch.md「远程管理」）：账号页「浏览器资料」一节（iOS `AccountDetailView`、
  Android `AccountDetail.kt` 的 `BrowserSection`：这份资料、从哪来、几份备份和各自的「恢复…」、标题上的「备份」，还没打开过的灰着），恢复照电脑上 cca 问的那几句在手机上问
  （「恢复」，不是红的），同意了带着同意再请一次（启动器自己算 `browser_restore:账号目录名:备份的编号`）；那一份备份已经没了（`browser_none`）刷新列表。
  账号的状态里的 `browser`（`status.rs` 的 `browser_of`：最多 `BROWSER_BACKUPS`（8）份，新的在前）只给能远程管理的手机、能备份的账号。演示模式里工作室的 Mac mini
  上的账号有（两份 `DemoAccounts.browser`、`DemoTweaks.browserBackups`），回的话照 cca 的说法。
  导出、导入手机上做不了（ios.md「做不了、不做的」）：文件在电脑上，口令要在电脑上输。
- 三种工具一样：Codex、agy 的账号目录里各有自己的 `chrome`、`browser-backups`；`cca rm` 连同备份一起删（「浏览器资料（连同它的备份）」）。
- 隔离：`browser-backups` 在 `CCA_DIR_PRIVATE` 里（cca 启动的三种工具读写不了）；`cca restore` 的备份不带它（`--exclude '*/browser-backups'`，uninstall.md）。

## 测试
- `tests/browser_data.rs`（unit 一节）：备份和恢复（一模一样地换回来、留几份、同一秒里的编号）、Chrome 开着时不动、中途被打断的换回去、导出到另一台 Mac 导入、文件 / 口令 / 账号的核对、
  Chrome 不收的 Cookie、`_gui state` 只读、Codex 和 agy 的账号。假的 Chrome 是 `kit::chromefake`（`cca-test fake-chrome`：经管道说 CDP 的那几个方法，Cookie 库是 JSON、
  值用沙箱里「钥匙串」的密钥加密，换了密钥读不出；`$HOME/fake-chrome-mode` 让它不写、丢一条、崩掉）；`cca-test chrome-jar get|put` 读写它的库，`chrome-app` 装一个假的 Google Chrome.app。
  辅助程序只在 `CCA_CHROME_APP` 给了、HOME 换过时用它（`chrome_binary`），测试里绝不起真的 Chrome。
- 回归：开头装好假的 Chrome，`run` 一律带着 `CCA_CHROME_APP`；10h 的 bash 流程（看、备份、Chrome 开着时、终端里和 App 里的恢复（同意事件、别的备份的同意不算数）、
  导出（终端里问两遍口令、提问会话一页问完）、导入（口令不对重问、问要不要换）、别的账号和工具的文件、`cca help`），存 `prompts_browser_*.jsonl`、`state_browser.json` 给契约测试；
  10f2 的 agy 账号。辅助程序的单元测试在 `browser.rs`（编号、跳过的目录、`fresh_prefs`）和 `pack.rs`。
- Mac App：`macos/Tests/ContractTests/BrowserTests.swift`（命令、闸门、提问、恢复的同意重跑、导出导入的面板），`Generic.swift` 查 `browser` 的不变量，夹具 `state.json`、`events_browser_restore.jsonl`。
- 手机：`ops.rs`、`status.rs` 的单元测试；`kit/relay.rs` 的 `MANAGE_CCA`（假的 cca 回的那几句）、`tests/kit/phone.rs` 和 `tests/remote_launch.rs` 的 `a_phone_manages_the_host`
  （经两份 ccaguest、经启动器：备份、恢复先问、带着同意、Chrome 开着、没有那一份、不认的编号）；两份 KitTests（请求的样子、同意、`browser` 的解析，各 3 项）；
  Android 的 `LaunchManageTest.browserBackupAndRestore`（演示当成真的：备份、恢复先问、没打开过的、没有那一份）、`AccountPagesTest` 的提示卡片。
- 真的 Chrome 要人看：`--headless=new` 读写 Cookie、`signin.allowed_on_next_startup` 是 2026-12-16 在这台 Mac 上用 Chrome 159 实测的（临时资料目录、假网站的 Cookie）；
  真账号的导出、导入（另一台 Mac、DBSC）还没试过。
