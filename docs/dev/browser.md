# 账号专属浏览器与资料（`cca [codex|agy] browser`、`CCA-Chromium`）

每个官方账号的专属浏览器（网页版、登录、邮箱助手打开的链接）默认采用对齐 `cca-browser` 的 **`CCA-Chromium` 反检测内核**，按账号固定硬件指纹身份与独立资料目录，支持本机备份与恢复、跨 Mac 纯离线导出与导入，以及多版本零停机热升级与一键回滚。只在 macOS 上（Linux 没有账号专属的浏览器）；第三方 API 账号没有。

## 定下来的
- **默认内核、Cloudflare R2 统一预签名分发与架构回退（`browser/kernel.rs`）**：去掉 GitHub Releases 内核分发方案，统一经已激活 Team 的商业授权网关（`POST /v1/kernel/resolve`）获取 **Cloudflare R2 5 分钟有效 AWS4-HMAC-SHA256 预签名 HTTPS 直链**拉取 `.dmg`（及可选热更新 `fingerprint_catalog.json`），校验 SHA-256、Ad-hoc 代码签名与处理器架构，装入 `~/.cca/kernels/cca-chromium/versions/<ver>/CCA Chromium.app`，通过 `current.json`（及兼容的 `version.json`）原子切换并保留 `previous_version` 供 `cca browser kernel rollback` 一键回滚（运行中的旧窗口不中断）。Apple Silicon（`arm64`）未安装时交互提示（`q=browser.kernel_install`）一键下载安装，绝不退回系统默认浏览器或本机 Chrome；Intel（`x86_64`）Mac 未安装 `CCA-Chromium` 时回退 `/Applications/Google Chrome.app`。
- **按账号固定的 Apple Silicon 硬件指纹身份与干净 Web API 隔离（`browser/identity.rs`）**：每个账号在 `browser.json` 里一次定下 `fingerprint`（`fp_v: 2`、`seed` + M1~M6 硬件档位 `chip` / `webgl_renderer` / CPU 核数 / 内存 / Retina 屏幕尺寸，默认启用 `anti_tamper_mode: true` 并关闭破坏标准 Web API 确定性行为的 `canvas_noise` / `audio_noise` / `client_rects_noise` / `fonts_noise`；旧 `v1` 默认噪声记录自动就地升级并保留 `seed` 与 `chip`，备份恢复和跨 Mac `.ccab` 导出导入都跟着这份资料走）。每次冷启动在资料目录写出 `0600` 的 `cca-identity.json`（`--cca-identity-file=<profile>/cca-identity.json`），自动对齐该账号出口节点的公网 IP（`webrtc_public_ip`）、确定性经纬度偏移以及原生标题栏账号标识 `window_label`；仅在开启「时区跟出口」且拿到有效出口时区时才一并对齐时区（`TZ`）与出口国家语言（`--lang` / `--accept-lang` 及 `cca-identity.json` 的 `languages`），关闭「时区跟出口」时不强制改写浏览器语言。内核跨版本升级时自动清理编译好的着色器/V8 字节码缓存，并按 `follow_kernel` 对齐跨大版本的 `brand_version`。
- **钥匙串托管主密钥与纯离线 SQLite Cookie 重加密（`browser/cookies.rs`）**：钥匙串存一把 256-bit 浏览器安全主密钥（服务名 `cca-browser-safe-storage`，账户名 `master-key-v1`，`security -i` stdin 写入），派生 `OSCrypt` 口令并在冷启动前于 `<账号目录>/chrome/.oscrypt-<随机>.key`（`0600`、`CCA_DIR_PRIVATE` 保护，备份时自动跳过）写一次性密钥文件，经 `open --env CCA_OS_CRYPT_PASSWORD_FILE=...` 注入并在冷启动后立即删除（彻底消除 Ad-hoc 签名内核每周热升级的钥匙串授权弹窗）。`CCA-Chromium` 下跨 Mac 导出、导入全部通过延迟 `dlopen("/usr/lib/libsqlite3.dylib")` **纯离线解密与重加密 SQLite `Default/Cookies`（`v11` `pepper` / `v10` `saltysalt` + `SHA256(host_key)` 前缀）**，零 CDP 进程。
- **旧版 Google Chrome 资料首次切换无损迁移（`migrate_legacy_chrome_cookies`）**：旧资料首次在 `CCA-Chromium` 下启动时，先原地把明文 / `"peanuts"` Cookie 升为当前主密钥 `v11`；若检测到由外部 Google Chrome 钥匙串加密的 Cookie 且本机装有 `Google Chrome.app`，自动先留一份 `auto: "migrate"` 备份，再经临时无界面 Chrome 管道读出明文并离线重加密写回 `Default/Cookies`。
- 本机的备份不另套口令：是资料目录的一份克隆（APFS 上 `std::fs::copy` 是克隆）；恢复要同意（`browser_restore`，默认同意：现在的先自动备份），导出、导入要口令（手机上只做备份和恢复，不做导出导入）。

## 资料和记录
- 资料目录：`~/.cca/[codex/|agy/]accounts/<账号>/chrome`（`py private-profile 账号 browser`，`--user-data-dir`）。记录：账号目录里的 `browser.json`
  （`id` 16 位十六进制随机编号、`created`、`device`、`from` 导入来源，以及按账号固定的 `fingerprint` 硬件指纹字典）。
  第一次经 cca 打开这个账号的浏览器、第一次备份或导出时建（`ensure_record`；旧记录缺 `fingerprint` 时自动补齐）。
- 新建的资料先写进去的偏好（`fresh_prefs`，只给还没有 `Preferences` 的）：`signin.allowed`、`signin.allowed_on_next_startup` 都是 false（关掉浏览器自己的账号同步），关掉内置密码保存与翻译提示、不显示欢迎页。
- `_gui state` 的账号的 `browser`（含只读的 `chip` 芯片档位，如 `"Apple M4"`）、`can.browser`（PROTOCOL 2.2、4.4b，`browser.rs` 的 `state_view`）；手机的账号状态里同样带可选的 `chip`。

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
  工具、邮箱、别名、导出的时间和设备、资料的记录（含固定的 `fingerprint`）、Cookie（含 CHIPS `partitionKey`）、站点存储文件（书签 `Default/Bookmarks`、`Default/Local Storage/leveldb/*`、`Default/Session Storage/*`、`Default/IndexedDB/<站点>/*`，跳过 `LOCK` 与 `LOG`，一共最多 `FILES_MAX`）。
  `pack.rs`；文件最大 `FILE_MAX`，只给自己读写（600）。口令至少 `PASS_MIN`（8）个字符，只经 stdin 交给辅助程序；App 里经提问会话的密文框（`browser.export`、`browser.pass`，PROTOCOL 4.6）。
- 默认 `CCA-Chromium` 走**纯离线 SQLite `v11`/`v10` 加解密**（`browser/cookies.rs`）：导出时用这台 Mac 钥匙串的 `cca-browser-safe-storage` 主密钥离线解出明文 Cookie；导入时在临时目录用目标 Mac 的主密钥离线重加密写进 SQLite `Default/Cookies`（`v11`）并离线读回核对（`SameSite=None` 且非 `Secure` 等不合规 Cookie 记入未收下条数、不中断整批；零 CDP 冷启动下会话 Cookie 持久化 30 天保活），随后连同书签、Local Storage、IndexedDB、Session Storage 与固定 `fingerprint` 原子换上（现有资料先留 `auto: import` 备份）。
- Intel（`x86_64`）Mac 未装 `CCA-Chromium` 回退 `Google Chrome.app`（或导出尚未迁移的外部 Chrome Cookie）时，仍走 `cdp.rs` 的无界面 `--headless=new --remote-debugging-pipe` 临时目录管道（不开调试端口，代理黑洞 `http://127.0.0.1:9`，`cloexec_inherited` 不传启动锁 fd 9）。
- 核对的是哪个账号：文件里的工具不是这一种（`browser_mismatch`）、邮箱不是这个账号的（`browser_mismatch`）、没写账号时照邮箱找这台的账号（没有是 `browser_no_account`）。读不出 Cookie（钥匙串打不开或密钥不匹配）报 `browser_empty`，不导出一份空的。

## 四端、三种工具与内核更新
- 命令行：`cca [codex|agy] browser [账号]`（看，含硬件指纹档位）、`backup [账号]`、`restore [账号] [编号]`、`export <账号> <文件> [--force]`、`import [账号] <文件>`；
  以及内核管理 `cca [codex|agy] browser kernel [status|install|update|rollback]`（`py browser-kernel`）。同时接入 `cca clients`（`id = "cca-chromium"`）：未安装时报 `missing` 不打扰，安装后支持在 Mac App「客户端更新」页统一经 Cloudflare R2 预签名直链检查、暂存与零停机自动热升级。
- Mac App：账号页「浏览器资料」一节显示资料编号、固定的 Apple Silicon 档位、导入来源和备份（含 `auto: "migrate"`「迁移前自动备份」）；`CcaWatcher` 监听 `kernels/cca-chromium/current.json` 刷新状态；「客户端更新」页支持 `CCA-Chromium` 热升级。
- 手机（iPhone、Android）：经远程管理请电脑备份、恢复（`browser_backup`、`browser_restore`），账号详情显示固定芯片档位与「迁移前自动备份」；导出、导入仍在电脑上完成。
- 三种工具一样：Claude、Codex、agy 的账号目录各有自己的 `chrome`、`browser-backups`、`browser.json`；`cca restore` 备份跳过 `*/browser-backups` 和 `kernels`，卸载时一并清除钥匙串的 `cca-browser-safe-storage` 主密钥。

## 测试
- `tests/browser_data.rs`（unit 一节）：默认装假的 `CCA Chromium.app`（`kit::chromefake::install_cca_chromium`），从黑盒另一头独立实现钥匙串主密钥与 SQLite `v11`（`pepper` + AES-128-CBC + `SHA256(host_key)`）读写交叉核验：备份和恢复、打开时拒绝、中途打断恢复、跨 Mac 纯离线导出导入（验证零 CDP 进程启动、CHIPS 分区 Cookie、IndexedDB + Session Storage + 书签 + Local Storage + 固定 `fingerprint` 迁移）、不合规 Cookie 计数、旧 `Google Chrome` 资料首次启动自动留 `migrate` 备份并迁入 SQLite `v11`、内核跨大版本升级清理编译缓存与 `follow_kernel` 对齐、Intel `x86_64` 回退无界面 Chrome 管道与写盘失败保护、`_gui state` 只读、Codex 与 agy 独立资料。
- `tests/isolation_runtime.rs`：核验 `CCA-Chromium` 运行记录必须带指向该账号资料目录 `cca-identity.json` 的 `--cca-identity-file`。
- `cmd::browser::*` 与 `cmd::clients::tests::cca_chromium_check_stage_hot_upgrade_and_auto_install`（`cargo test`）：`SplitMix64` 指纹采样、语言时区坐标派生、跨大版本对齐、NIST FIPS-197 AES-128 向量、SQLite `v11`/`v10`/`peanuts` 重加密与离线提取注入、内核版本排序与 Cloudflare R2 SigV4 预签名 URL 规则、`cca clients` 热升级与 `auto-install`。
- 回归 10h / 11b3d（`tests/regress.sh`）：验证 `CCA-Chromium` 冷启动写出 `0600` `cca-identity.json`、一次性 `.oscrypt-*.key` 即用即删、纯离线导出导入（零 `fake-chrome.log`、主密钥不进命令行）、首次打开未装内核时交互询问 `browser.kernel_install` 一键安装，以及经 `commercial-server` + `--owner` 激活 Team 后的 `cca browser kernel install|update|rollback|status`。

## Team 商业化配额鉴权、Cloudflare R2 统一存储分发与维护者防破解直签

- **全功能免费版 + 规模配额（PLG）**：开源免费版与商业订阅版功能 100% 相同；免费版由官方商业网关（`cca-core commercial-server`）按认证身份哈希 `owner_id`（`email:<SHA256>`）限签 **至多 2 个免费 Team**（加入他人已付费的商业 Team 不计入），按匿名槽位名册 `Roster` 限签每个免费 Team **至多 3 个独立浏览器 Profile**（按物理隔离的 `(tool, email)` 实例计数，纯终端 CLI 账号不占槽位；免费版槽位解绑默认带 72 小时冷却期防脚本高频轮换）。单机用户无需部署 `team-server`：本地未挂载 Team（`url == ""`）可直接激活使用。
- **两级凭证与最小权限密钥下发（`cli/src/cmd/team/commercial.rs`）**：
  - `Grant`（`cca-commercial-grant-v1`）与 `Roster`（`cca-commercial-roster-v1`：只含匿名 `pid = HMAC-SHA256(team_salt, "cca-browser-pid-v1\0" || tool || "\0" || email)[..16]`）由官方网关 `COMMERCIAL_KEY` 签发；`Seat`（`cca-team-seat-v1`）由 Team 根密钥或共管密钥为成员设备 `id_ed25519` 签发。
  - 每账号 256-bit 备份密钥 `K_acct = HMAC-SHA256(admin.master, "cca-team-browser-key-v1\0" || epoch || "\0" || tool || "\0" || email)` 仅在 `build_doc` 时下发给获授该账号且位于 `browser_profiles` 中的设备（`doc.json` 的 `browser_keys`）；未获授该账号的同事和商业网关均拿不到 `K_acct`。
- **统一 Cloudflare R2 对象存储（纯 Rust `rustls` + AWS4-HMAC-SHA256，零外部 SDK）**：
  - **内核分发（`kernel.rs`、`clients/kernel.rs`、`server/commercial.rs`）**：`commercial-server` 直接从 R2 读取 `kernels/release.json`（带 60s 内存缓存，发新内核只需往 R2 上传 DMG 与 `kernels/release.json`，无需重启网关），`POST /v1/kernel/resolve` 验过 `Grant + Seat + 设备实时签名` 后签发 5 分钟有效 R2 SigV4 预签名直链，客户端直连 R2 下载并强制校验 SHA-256 与 `codesign`。
  - **零知识云端 Vault（`pack.rs`、`browser.rs`、`server/commercial.rs`）**：`cca browser push` / `pull` / `cloud` 经 `/v1/vault/<tid>/<pid>/{put,get,versions}` 上传的 `CCAB` 端到端密文与 `index.json` 由 `commercial-server` 直接经 SigV4 `PUT` / `GET` / `DELETE` 存入 Cloudflare R2 桶 `vault/<tid>/<pid>/*`，按套餐 `vault_versions` 自动清理旧快照。
- **维护者自用防破解 `Pro` 直签通道（`cca team activate [Team] --owner [--owner-key ~/.ssh/cca_release_ed25519]`）**：
  - **双密钥非对称隔离**：网关签名私钥 `--signing-key` 仅存于 `commercial-server`；维护者个人私钥仅存于维护者本机（默认 `~/.ssh/cca_release_ed25519`、`0600`），网关与开源代码只含维护者 Ed25519 **公钥**（`DEFAULT_OWNER_PUBKEY`，服务端可由 `--owner-pubkey <pubkey|file|none>` 覆盖或关闭）。
  - **60 秒一次性挑战即毁协议**：`POST /v1/billing/owner-challenge`（Team 根/管理员签名）签发绑定 `(tid, root)` 的 256-bit 随机 `challenge`；维护者本机用私钥在独立命名空间 `cca-commercial-owner-v1` 下对 `"owner-grant\0<cid>\0<challenge>\0<tid>\0<root>\0pro"` 离线签名，再经 `POST /v1/billing/owner-grant` 提交；网关**首次查找即原子移除 `cid`**（不可重放、不可二次猜测），验过双层签名后由网关 `--signing-key` 签发正式 `Pro` `Grant` + `Roster`。
  - **防破解闭环**：读遍开源代码拿不到任何私钥或后门绕过；重编译开源客户端篡改 `DEFAULT_COMMERCIAL_PUBKEY` 既通不过 `commercial-server` 验签（拿不到 R2 内核预签名链接与 R2 云同步），也通不过闭源 `CCA-Chromium.app` C++ 内核写死的 `ED25519_verify`。
- **私有 `cca-chromium` C++ 内核纯离线 0ms 验签契约**：冷启动写出的 `<chrome>/cca-identity.json` 含 `license: {v: 1, tid, pid, grant, roster}`；内核读取该文件时直接用 Chromium 内置 BoringSSL `<openssl/curve25519.h>` 离线验签（0 网络请求、断网可用）：
  ```cpp
  // BoringSSL 零外部依赖离线验签参考（嵌入 cca-chromium identity loader）：
  // 1) Grant 签名原文: "cca-commercial-grant-v1\01\0" + tid + "\0" + root + "\0" + plan + "\0"
  //    + max_profiles + "\0" + max_seats + "\0" + vault_versions + "\0" + vault_max_bytes + "\0" + iat + "\0" + exp
  // 2) Roster 签名原文: "cca-commercial-roster-v1\01\0" + tid + "\0" + rev + "\0" + Join(pids, ",") + "\0" + iat
  bool VerifyTeamLicenseOffline(const base::Value::Dict& lic, const uint8_t commercial_pub32[32]) {
    // ED25519_verify(msg.data(), msg.size(), sig64.data(), commercial_pub32) == 1
    // 并核对 grant.tid == roster.tid == lic.tid、roster.pids.size() <= effective_max_profiles、且 lic.pid 在 roster.pids 内。
  }
  ```
