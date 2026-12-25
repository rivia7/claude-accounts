# 账号的浏览器与资料（`cca [codex|agy] browser`、`CCA-Chromium`）

每个官方账号有自己的一个浏览器（网页版、登录、邮箱助手打开的链接）：资料目录独立，登录状态、网站数据各自分开，走账号自己的出口。启用了独立浏览器的账号用 **`CCA-Chromium`**（对齐 `cca-browser` 的反检测内核，
按账号固定一份硬件指纹，各台 Mac 一样，机型和系统能自己指定），别的用这台 Mac 上的 Google Chrome。两种都有本机备份与恢复、跨 Mac 离线导出与导入；内核在后台自动更新（一个账号能停在一版上）、几个版本并存、一键回滚。只在 macOS 上（Linux 没有账号自己的浏览器）；第三方 API 账号没有。

## 用哪个浏览器（`setup.rs` 的 `browser_of`、`Env::opens`）
维护者 2026-12-19 定的：卖的是独立浏览器的名额，没有名额的账号和 4.0.35 及以前一样用 Google Chrome，**个数不限**（4.1.0-beta.1–beta.5 里 Apple 芯片的 Mac 只认 CCA-Chromium，没有名额的打不开）。

| 账号 | 用什么 | 没装时 |
|---|---|---|
| 启用了独立浏览器：占着它的 Team 的名额，这台 Mac 拿到了它的配置 | CCA-Chromium | 安装引导（Intel 的 Mac 没有这个内核，用 Google Chrome） |
| 没启用：不在 Team 里、Team 没激活、没给它启用、移出了名额 | 这台 Mac 上的 Google Chrome | 说清楚（`no_chrome`），或者安装引导换成独立浏览器 |
| 启用过，名单还没和网关对上、这台还没拿到它的配置 | 先不打开 | 说差哪一步（`roster`、`sync`）：先拿 Chrome 打开的话，网站看到的就是两台电脑 |

- 绝不退回系统默认的浏览器：它用不了账号的资料和出口。
- **换过去、换回来，登录状态都在**（`browser/switch.rs`）：资料目录是同一个，可两种浏览器加密 Cookie 的钥匙不一样，谁也读不懂对方存的，所以打开以前由 cca 搬一遍。换成独立浏览器时请无界面的 Chrome 读一份拷贝，离线写进新的库；
  换回 Google Chrome（名额给了别的账号、退出了那个 Team）时用 cca 的主密钥离线读出来，交给无界面的 Chrome 重新写（`bake`，往 Chrome 里导入是同一段）。新的库在临时目录里做好、重新读一遍核对过，备份完现在的（`auto: migrate`），最后一步改名换上：
  断在哪里都还有完整的一份，再打开一次接着搬（搬好了、没来得及记下的认得出来，不重搬）。
  - **没搬成就先不打开**：两种浏览器一打开就把读不懂的 Cookie 从库里全删掉（2026-12-20 拿真的 CCA-Chromium 159 和 Google Chrome 159 试的，46 条变 0 条），打开了就没得搬了。第一次没成的说清楚为什么（`browser_chrome`），在 `cca-kernel-state.json` 里记一笔（`not_carried`）；
    再打开一次重新搬，还不成才照样打开，说要重新登录一次、原来的在哪份备份里——恢复那一份再打开，又会接着搬。没换浏览器、是 cca 在钥匙串里的密钥换过了的（钥匙串重建过、资料是从别的 Mac 拷来的）也走这一段。
  - **CCA-Chromium 用它自己的密钥存了的也接得回来**（`ask_own`）：它没拿到 cca 给的密钥时不会说，改用钥匙串里自己的一把（`Chromium Safe Storage`），cca 就读不出来、存不上云端（4.1.13 及以前打开时把密钥文件删得太早，常常这样；2026-12-24 拿真的内核试的，10 次丢 10 次）。
    请它自己读得出来，所以打开以前先请它读一份拷贝，换成 cca 的密钥再打开，说一句「登录状态接回来了」；它也读不出来的才当 cca 的密钥换过了。请的是上次打开这份资料的那一版：钥匙串认的是那个程序，换一版的 macOS 要先问人，那一版不在了才用现在的。
    自己点的导出、「存到云端」「立即同步」当场也这样读（`collect_from`）；后台自动存的不起浏览器，说清楚退出、再打开一次就好（`browser_empty`）。
  - 没有到期日的 Cookie 不算数：它们虽然也写在库里，浏览器重开一次就丢掉。导出的文件里还带着的，导入时给 30 天（`SESSION_KEEP`）。
- 上次是哪个浏览器打开的记在资料目录的 `cca-kernel-state.json`（`kernel_id`）：导出照它决定怎么读 Cookie。
- 指纹一直留在 `browser.json` 里：移出名额以后再启用，还是原来那台「电脑」。拿 Google Chrome 打开过的不算用过这份配置（`config::used`）。

## 内核自己验授权（`browser/license.rs`）
安装包谁拿到都能装，绕过 cca 也能拿它开任意份配置。所以 CCA-Chromium 打开以前自己验一份授权：**只开得了授权网关签过的配置**（维护者 2026-12-19 定的）。
- 授权是网关对「哪个 Team、哪个账号、什么样的电脑」签的一小份：`{"v": 1, "tid", "pid", "cfg", "iat", "sig"}`，签的原文是 `cca-identity-license-v1\0<tid>\0<pid>\0<cfg>\0<iat>`，裸的 Ed25519。`cfg` 是配置原文的 SHA-256。
- 配置原文（`fixed_text`）是一段 JSON 文字：最前面一段盐，后面是 `identity::fixed_part` 那些网站看得到、每次打开都一样的（种子、芯片、核数、屏幕、显卡……）。每次都可能变的（出口 IP、时区、语言、系统和 Chrome 的小版本、标题栏的字）不在里面。
  盐从 Team 的随机数算：种子只有 31 位，没有它的话网关能从摘要猜回来；Team 的每台设备算出来一样，同一份配置只算一份。
- 冷启动写的 `cca-identity.json` 里 `fixed` 是这段原文、`license` 是授权；平铺着的那些照旧写，给不验的旧内核读。验的内核只认原文里的，平铺的只认会变的那几样。
- 第一次打开、换了配置以后向网关要一次（`POST /v1/browser/license`，要联网，不拿着锁等），存进 `browser.json` 的 `license`，以后打开不用联网。**里面没有到期日**：启用过的，套餐到期以后照常打得开。没要到的不打开，说清楚（`browser_license`；不在名单里、换得太多的是 `browser_quota`）。
  离线激活的（`--bundle`）没有记着网关，要不到：请 Team 的管理员联网运行一次 `cca team activate 那个Team --free`，网关照手里的凭证接着算，付费的档位、启用着的账号都不变。
- 要第几版授权写在内核的 Info.plist 的 `CCALicense` 里；没有这一项的是以前的，不验。cca 写得出的是 `license::LEVEL`：内核要得更高时不打开，说先更新 cca；要安装包时也带上它，桶里的清单写着更高的（`"license": N`）回 426 `old_client`，以前的 cca 装不到自己打不开的内核。
- 挡不住的：以前发出去的不验的内核，改程序文件的人。签过的配置拷到别的机器上也打得开：还是同一个账号的同一台「电脑」，多不出来。
- **内核怎么验**（cca-browser 仓库的补丁 000，`cca_license.{h,cc}`）：只认 `--cca-identity-file` 一个入口，用到身份以前先验；授权验得过才用 `fixed` 里的，平铺的只取会变的那几样。不行的不打开：退出码 78，stderr 一行 `cca-license: 原因`，再弹一条系统的提示。没给身份文件的就是一个普通的 Chromium。
  渲染进程收到的是同一份原文，自己再验一遍（换一个渲染进程的办法绕不过去）。内核里钉着两把公钥：网关的和维护者的。单项指定指纹的那些开关（`--fingerprint…`）都去掉了。
- 内核那一半的原文、签名的写法**定了就不改**：`license.rs`、`tests/kit/spec.rs`、内核的 `tests/verify_license.cc` 用同一组数核对；改了的话每个账号都要重新要一次。
- 维护者自己用的两种（私钥从 stdin 给，`~/.ssh/cca_owner_ed25519`）：`cca-core commercial-issue kernel-dev --name 名字` 签一份**开发者许可**，只在这台 Mac 上有用（里面是硬件编号的摘要），什么配置都开得了：不经过 cca 的 cca-browser 和内核的冒烟测试靠它，放在 `~/.cca-browser/kernel-license.json`；`cca-core commercial-issue license --tid … --pid … --fixed-file …` 不经网关签一份普通的授权，试新内核用。

## 定下来的
- **Cloudflare R2 统一预签名分发（`browser/kernel.rs`）**：去掉 GitHub Releases 内核分发方案，统一经已激活 Team 的商业授权网关（`POST /v1/kernel/resolve`）获取 **Cloudflare R2 5 分钟有效 AWS4-HMAC-SHA256 预签名 HTTPS 直链**拉取 `.dmg`（及可选热更新 `fingerprint_catalog.json`），校验 SHA-256、Ad-hoc 代码签名与处理器架构，装入 `~/.cca/kernels/cca-chromium/versions/<ver>/CCA Chromium.app`，通过 `current.json`（及兼容的 `version.json`）原子切换并保留 `previous_version` 供 `cca browser kernel rollback` 一键回滚（运行中的旧窗口不中断）。启用了独立浏览器的账号在 Apple Silicon（`arm64`）的 Mac 上没装它时走「安装引导」（打开网页版这些顺带走到的先问 `q=browser.kernel_install`）；Intel（`x86_64`）的用 `/Applications/Google Chrome.app`。
- **按账号固定的 Apple Silicon 硬件指纹身份与干净 Web API 隔离（`browser/identity.rs`）**：每个账号在 `browser.json` 里一次定下 `fingerprint`（`fp_v: 3`、`seed`；网站看到的硬件默认是这台 Mac 的真实硬件（`hardware_mode: host`，下面「真实硬件」），指定了机型的是 M1~M6 硬件档位 `chip` / `webgl_renderer` / CPU 核数 / 内存 / Retina 屏幕尺寸，默认启用 `anti_tamper_mode: true` 并关闭破坏标准 Web API 确定性行为的 `canvas_noise` / `audio_noise` / `client_rects_noise` / `fonts_noise`；旧版的记录（`v1` 带默认噪声、`v2` 抽的机型）打开时自动就地升级成第 3 版（真实硬件）并保留 `seed`，备份恢复和跨 Mac `.ccab` 导出导入都跟着这份资料走）。每次冷启动在资料目录写出 `0600` 的 `cca-identity.json`（`--cca-identity-file=<profile>/cca-identity.json`），自动对齐该账号出口节点的公网 IP（`webrtc_public_ip`）、确定性经纬度偏移以及原生标题栏账号标识 `window_label`；仅在开启「时区跟出口」且拿到有效出口时区时才一并对齐时区（`TZ`）与出口国家语言（`--lang` / `--accept-lang` 及 `cca-identity.json` 的 `languages`），关闭「时区跟出口」时不强制改写浏览器语言（和出口对不上时打开以前先问：isolation.md「打开前比对」）。内核跨版本升级时自动清理编译好的着色器/V8 字节码缓存，并按 `follow_kernel` 对齐跨大版本的 `brand_version`。
- **钥匙串托管主密钥与纯离线 SQLite Cookie 重加密（`browser/cookies.rs`）**：钥匙串存一把 256-bit 浏览器安全主密钥（服务名 `cca-browser-safe-storage`，账户名 `master-key-v1`，`security -i` stdin 写入；还没有时拿着全局的 `Lock` 再看一眼才建，`os_crypt_password`：后台放云端的资料、另一个账号正在打开，两边同时各建一把，先存的登录状态就解不开了），派生 `OSCrypt` 口令并在冷启动前于 `<账号目录>/chrome/.oscrypt-<随机>.key`（`0600`、`CCA_DIR_PRIVATE` 保护，备份时自动跳过）写一次性密钥文件，路径经 `--cca-password-file=...` 和 `open --env CCA_OS_CRYPT_PASSWORD_FILE=...` 告诉内核（彻底消除 Ad-hoc 签名内核每周热升级的钥匙串授权弹窗）。**文件由内核读完自己删，cca 等它读走了才交付网址，绝不抢在前面删**（`chrome_key_taken`）：看得到它在用资料目录的时候，它常常还没读到这个文件；等了 20 秒还没读走的，cca 删掉它、不往下打开。`CCA-Chromium` 下跨 Mac 导出、导入全部通过延迟 `dlopen("/usr/lib/libsqlite3.dylib")` **纯离线解密与重加密 SQLite `Default/Cookies`（`v11` `pepper` / `v10` `saltysalt` + `SHA256(host_key)` 前缀）**，零 CDP 进程。
- **读不到密钥就不打开**：解不开的 Cookie，Chromium 一读到就从库里删掉，所以浏览器不能换一把密钥接着开，也不能不带密钥接着开。给了 `--cca-password-file` 却读不到（文件不在、是空的），159.0.8154.113-cca.1 起的内核就退出：退出码 66，弹一条系统提示，登录一个字节不动；更早的只认环境变量，读不到就改用钥匙串里它自己的一把，登录全丢。`chrome_open_url` 起 CCA-Chromium 的每一次都带着它（2026-12-24 拿真内核试的）：
  - 新起的：指这一次的密钥文件。浏览器卡住了、cca 等不到把文件删了的，它缓过来就退出。
  - 只是交网址的：开着的那个不用密钥，指一个不存在的文件（`.oscrypt-none.key`）。它刚好在这时候退出了（⌘Q 以后马上又从 cca 打开；试验里两边差 0.1 到 0.25 秒时会碰上），接管资料目录的就是新起的这个；以前它不带密钥、不带身份就接着开。
  - 浏览器自己重启（`chrome://restart`，`chrome://flags`、设置里的「重新启动」）：内核把密钥写进新的一次性文件，用这个参数交给新的那个（cca-browser 的补丁 012）。更早的内核重启一次登录就没了。
- **离线写的每一行要和浏览器自己写的一样**：没有分区的 Cookie，`has_cross_site_ancestor` 是 1（`NO_PARTITION`；有分区的照它自己的）。4.1.0–4.1.16 写成了 0，浏览器不认得是同一条：网站改了这条 Cookie 就另加一行新的（1），旧的（0）还留着；下一次打开时删掉的是新的那一行，再往后送给网站的一直是旧值，网站删掉的 Cookie 也会回来（2026-12-24 拿真的 Chrome 159 和 cca.4 内核试的）。
  存到云端的那一份里同一条也有两份，别的设备换上时核对数目对不上（「写进去 63 条，只读回 60 条」），整份都换不上。4.1.17 起：每次用 CCA-Chromium 打开以前把写错的行改对，有两行的留后写的（`rekey_cookies_db_with_pw`）；读出来、写进去以前同一条只留后写的（`newest`），以前存到云端的、导出的文件照样换得上。值已经变回旧的、存的也是旧的找不回来：那个账号要再登录一次。
- 没加密的、用以前那把固定口令 `"peanuts"` 加密的 Cookie：用 `CCA-Chromium` 打开以前就地换成现在的主密钥（`rekey_cookies_db_with_pw`）。Google Chrome 存的怎么搬见上面「用哪个浏览器」。
- 本机的备份不另套口令：是资料目录的一份克隆（APFS 上 `std::fs::copy` 是克隆）；恢复要同意（`browser_restore`，默认同意：现在的先自动备份），导出、导入要口令（手机上只做备份和恢复，不做导出导入）。

## 资料和记录
- 资料目录：`~/.cca/[codex/|agy/]accounts/<账号>/chrome`（`py private-profile 账号 browser`，`--user-data-dir`）。记录：账号目录里的 `browser.json`
  （`id` 16 位十六进制随机编号、`created`、`device`、`from` 导入来源，以及按账号固定的 `fingerprint` 硬件指纹字典）。
  第一次经 cca 打开这个账号的浏览器、第一次备份或导出时建（`ensure_record`；旧记录缺 `fingerprint` 时自动补齐，旧版策略的就地升级）。
- 新建的资料先写进去的偏好（`fresh_prefs`，只给还没有 `Preferences` 的）：`signin.allowed`、`signin.allowed_on_next_startup` 都是 false（关掉浏览器自己的账号同步），关掉内置密码保存与翻译提示、不显示欢迎页。
- `_gui state` 的账号的 `browser`（含只读的 `chip` 芯片档位，如 `"Apple M4"`）、`can.browser`（PROTOCOL 2.2、4.4b，`browser.rs` 的 `state_view`）；手机的账号状态里同样带可选的 `chip`。

## 本机的备份和恢复
- 备份在账号目录的 `browser-backups/<编号>/`：`profile/`（资料目录的克隆）和 `backup.json`（时间、大小、文件数、`auto`：自动备份的是在做什么以前——`restore`、`import`、`pull`（从云端取回）、`migrate`（换浏览器））。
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
- 用 `CCA-Chromium` 的账号走**纯离线 SQLite `v11`/`v10` 加解密**（`browser/cookies.rs`）：导出时用这台 Mac 钥匙串的 `cca-browser-safe-storage` 主密钥离线解出明文 Cookie；导入时在临时目录用目标 Mac 的主密钥离线重加密写进 SQLite `Default/Cookies`（`v11`）并离线读回核对（`SameSite=None` 且非 `Secure` 等不合规 Cookie 记入未收下条数、不中断整批；零 CDP 冷启动下会话 Cookie 持久化 30 天保活），随后连同书签、Local Storage、IndexedDB、Session Storage 与固定 `fingerprint` 原子换上（现有资料先留 `auto: import` 备份）。
- 用 Google Chrome 打开的账号（没启用独立浏览器的、Intel 的 Mac，或者导出还没搬过来的外部 Chrome Cookie）走 `cdp.rs` 的无界面 `--headless=new --remote-debugging-pipe` 临时目录管道（不开调试端口，代理黑洞 `http://127.0.0.1:9`，`cloexec_inherited` 不传启动锁 fd 9）。
- 核对的是哪个账号：文件里的工具不是这一种（`browser_mismatch`）、邮箱不是这个账号的（`browser_mismatch`）、没写账号时照邮箱找这台的账号（没有是 `browser_no_account`）。一条 Cookie 都没有的（还没登录过）、读不出来的（解它的密钥不在这台的钥匙串里了）都报 `browser_empty`，各说各的原因，不导出一份空的。

## 自动同步（`browser/sync.rs`、`browser/cloud.rs`）
维护者 2026-12-20 要的：用完浏览器自动存到云端，两台设备同时用了的以管理员的设备为准；2026-12-21 改成以建 Team 的设备为准（给了管理员身份的设备也和成员一样），在云端单独留一份也只由它做（下面「备份和同步分开」）。有云端备份的账号（`browser.cloud` 是 `save`）默认开着，每个账号在这台 Mac 上各自关得掉：`cca [codex|agy] browser sync on|off [账号 | --all]`
（`browser.json` 的 `sync: {"auto": false}`，只管这台）。关了的只是不再自动存、自动换，自己点的「存到云端」「从云端恢复…」照旧。下面的做法是 Claude 定的，维护者还没看过。

- **用完了存**：打开时在后台起一个 `_browser-sync` 等浏览器退出（`browser_sync_watch`；同一个实例只留一个在等，不占启动锁），退出了就存；一直没退出的每小时存一次（窗口关了、程序还开着的也是用完了）：开着就算一直在用、用到现在（开着时写的不一定马上落到文件上，看的是摘要），中间存过几次都还是那一次打开（`kept`），别的设备那时候用过的照样算同时。开着时存过、那以后再没动过就崩溃了、死机了的（退出以后那一趟没有要存的，或者根本没有那一趟），从备份恢复了、导入了的，那一次打开就完了：下次打开是新的一次，不跟别的设备这中间用的那一段算成同时（看的是这一次打开以前资料最后动过的时间，`last_change`：准备打开时 cca 自己要写偏好）。存过以后又动过、还没存上就死机了的，下次打开还接着那一次算。
  没存上的隔 30 秒、2 分钟、10 分钟再试；还没赶上的（没有网、关机了）由 `_team-sync` 每小时补（`py browser-sync due`）。太大、没有名额、没有密钥这些再试也一样的过一天再试，又用过了的、Team 的配置换过了的（`last.team` 记着那时候是第几版：名额、套餐、密钥都在里面）重新算。内容没变的不重存：跟着同步的那几样算一个摘要（`sum_of`，不解密、不碰钥匙串）。
  给了名额、还没用独立浏览器打开过的，登录状态还是 Google Chrome 存的，要起一个无界面的它才读得出来：后台不悄悄做，说一句打开一次就好（`no_chrome`）；自己点的「全部备份」「全部同步」（4.1.1 是「全部备份并同步」）才请它读。Intel 的 Mac 上没有独立浏览器，用的就是 Google Chrome：后台照常请它读。
- **打开以前换**（`before_open`）：云端有别的设备存的新一份就先换上（问云端最多 6 秒、下载最多 40 秒；没问到的 5 分钟里不再问）。**怎么都不挡着打开**（这台 Mac 上还没登录过的停一次，见下一条），但是没问到、没取下来、打不开的每次都说一句为什么、用的还是这台 Mac 上的（`Step::kept`；4.1.12 起，以前没问到的不说，看着像是已经换上了），给 App 的 `web` 的结果里也带着这一句。
  打不开的那一份（更新的 cca 存的、没有它的密钥）不每次打开都下载一遍（`bad`），等别的设备存了新的、Team 的配置换过了、cca 更新过了再取。刚退出、还在存就又打开的不问：云端没有比它新的。
- **这台 Mac 上还没登录过的，一开始就用云端的**（维护者 2026-12-24 要的，云端没有备份才从头登录；4.1.17 起。什么时候取、停一次这些是 Claude 定的，维护者还没看过）。没登录过（`never_in`）：资料目录里什么都没有，或者没有登录着的 Cookie、上次和云端同步的那一份里也没有。`cca codex login` 在 `auth.openai.com` 上就登录完了，浏览器里没有 chatgpt.com 的登录 Cookie：Codex 登录着、浏览器里又有那个网站的 Cookie 的算登录过（`codex_in`），不拿云端的换掉。
  - **后台先取下来**：`py browser-sync missing` 列出还没用过的，`cca _browser-sync fetch`（`browser_fetch_all`）一个个取。Team 刚给了账号时起一次（`team_settle` → `browser_fetch_bg`），每小时的 `_team-sync` 最后也做一趟（cca 刚更新过的第一条命令就做，不等一小时：team.md「配置什么时候同步」）。先问云端有没有：没有的什么都不留下，不建目录、不建记录。什么都不说：没取成的打开时还要再取，那时候说。换上的那一下才拿启动锁，有人正在打开它就让给那一边：取下来的那一份留在 `browser-backups/.cloud`（`leave`：第一行是云端的编号，后面是收到的密文，600），正在打开的那一边等它取完、拿到同步锁以后读走（`left`，读了就删），还是云端最新的就不用再下载一遍。放不进去的那一份（`tried`）一天里不再下载，cca 更新过了再试。
    不取的：关了自动同步的；Intel 的 Mac 上的（要请 Google Chrome 写，后台不起它，打开的时候再取）。套餐到期了的（`load`）照样取得下来。
  - **打开、登录以前还没有的当场取**，等得久一点：等后台取完 20 秒、问云端 15 秒、下载 50 秒，加起来要短于 App 里打开网页版的 120 秒。启动锁正被别的命令、后台放资料的那一下拿着的，等它最多 10 秒（`chrome_launch_lock`；以前马上说「正在启动」、不打开）。这台自己以前存的也要（资料目录没了的）。登录是 `browser_before_login`（`open 账号 login`），在退出现在的登录、起登录命令以前（`login_browser`）：命令起来了才说就晚了。
  - **没取到的第一次先不打开**（`stop`，`fail` 是 `browser_cloud`；记在 `held`，每个账号一天最多停一次）：打开就是没登录的，再登录一遍就和云端的那一份各是各的。再来一次还是不行就照样打开、说清楚是没登录的，一分钟里不再等（`wait`）。登录页（`py login-check`）、登录邮件里的链接（`_mail-open`）等不得，不停（`BROWSER_ANYWAY` → `open 账号 anyway`）：照样说一句为什么没用上云端的，不算停过一次（过一分钟再自己打开它、还没取到的，照样停）。
- **只换登录状态、站点存储和书签**（`Fit::Over`）：历史、设置、扩展、是什么样的电脑、资料的编号都还是这台的。自己点的「从云端恢复…」（`Fit::Whole`）照旧整份换上。
- **谁的为准**（`ours`）：每台设备记着上次同步到哪一份（`browser.json` 的 `cloud`：`tid`、`rev`、那时候的摘要 `sum`、有没有登录状态 `login`）。云端有这台没见过的、这台又用过的才要比：两台用的时间重叠（同时在用）的以建 Team 的设备为准，一先一后的以后用的为准——
  不分先后都听它的话，它上星期没赶上存的一份会盖掉别的设备今天的登录。用的是哪一段（上次同步以后第一次打开到最后动过）写在存上去的那一份里（`used: {from, to}`）；没见过的每一份都赢过才留这台的（一台设备只看它最新的那一份：后存的是接着前面的）。
  存的那一刻照云端的为准：网关看到最新的已经换了一份就不收（409 `moved`），重新比过再存。哪一台是建 Team 的设备：管理员的 cca 写在配置的 `browser_service.owner`（4.1.2 起，team.md「设备拿到的配置」）；4.1.1 的管理员的设备的名单 `lead`（建 Team 的那台和给了管理员身份的）照旧一起发，还没更新的 cca 照它算，所以各台都更新以前给了管理员身份的设备也还算数。以前的 cca 建的 Team 没有它们：管理员的设备升级以后，后台那一趟（`_team-sync` 里的 `py team-activate lead`，`owner` 不对也补）补发一次，在那以前各台只知道自己是不是；没发到每台设备的（服务器没收、没说存上了没有、只发给了一台）不算发过，下一趟再发。
- **不会因为它掉登录**（`keeps`）：一边登录着、一边没登录的，登录着的为准，不管哪台是建 Team 的、哪台后用的（取下那一份才知道，用到才取）；两边一样才照上面那条。在这个浏览器里退出了登录的不自动存（`logged_out`）；新的一台打开时没连上网关、没登录就用了一会儿的也不存（`behind`，下次打开换上）。
  这台的没留下时先在本机备份一份（`auto: pull`）。认的是三个网站各自的会话 Cookie（`login_cookie`）：网站改了名字就当作不知道，照常同步。
- **手里的 Team 配置旧了自己同步**（4.1.12 起，`cloud.rs` 的 `Vault::catch_up`）：启用了哪些账号（名单）、各个账号云端的密钥都在 Team 发给每台设备的配置里，设备一个小时才同步一次；别的管理员刚启用、移出了一个账号，换了密钥，这台手里的就是旧的。
  以前网关说名单旧了（402 `stale_roster`），cca 当成没有名额，过一天才再试：给了管理员身份的设备刚用完的那个账号一直没存上去，在云端找不到。现在网关这样说、取下来的一份用手里的密钥打不开、这台设备的凭证还没发下来时，当场和这个 Team 同步一次，换上新的再来（一次里只同步一回；没更新的网关也靠它自己好）。
  换上了新的一版就在 Team 的目录里留一个空文件 `unsettled`：账号表、路由器还没照它改，后台的那一趟接着做（team.md）。同步了还说旧的（新的名单还没发布到 Team 的服务器上）、没同步成的算没网，隔一会儿再试。
  建 Team 的设备平常照自己的 `admin.json`；同步到的比自己上次发布的还新（别的管理员改过、发布了）就照同步到的（`load_team_browser_view`），不然它也一直拿着旧的名单。
- **浏览器开着的时候存**：拷的前后那几个文件一个都没动过才算数（`snapshot`），动过的重拷。云端有别的设备存的新一份时先不动（`newer`），等它退出了再比。
- **云端的份数**：自动存的同一台设备一天（UTC）只留最后一份（`auto`），别的份数留给以前的和自己点的。没更新的网关不认 `auto`、`expect`：照存，每次多一份，所以浏览器开着的时候先不存。
- **没存上的说在哪**（`note`：存上了、后来又用过的不再说）：`cca browser [账号]` 的「自动同步」一行、`cca browser list`、App 和手机的账号页上次备份那一行下面。
- **备份和同步分开**（维护者 2026-12-21 要的）：在云端单独留一份（自己点的「存到云端」、一键备份存的那一份，不是 `auto` 的）只有建 Team 的设备做，别的设备（给了管理员身份的也是）只同步：`cca browser push` 回 `team_owner`，App 上没有「存到云端」，一键备份只做这台管的账号（`py browser-sync owned`：不是 Team 给的，或者给它的 Team 是这台建的；`_gui state` 的 `browser.owner`、手机的 `owner`）。在本机备份、从云端恢复、导出导入各台照旧。
  每台都有「全部同步」和各个账号「更多」里的「立即同步」（`cca browser sync now [账号 | --all]`，`browser_sync_now`；「立即同步」4.1.12 起）：开着自动同步的现在就同步一遍——先换上别的设备存的新一份（和打开以前一样），再把这台的存上去（自动存的那一份，`How::Now`：等前一趟存完的时间长一些，开着的也存）；浏览器开着的只存不换，在这台 Mac 上关了自动同步的不动。一个不行的接着做别的，最后一起说（`browser_sync_part`）。
  只同步一个的说它做成了什么：存上去了、换上了哪台设备的、云端已经是最新的、这台 Mac 上还没用过它（`unused`；以前也说成「已经是最新的」）、关了自动同步。云端新的一份没问到、没换上的算没同步成，哪怕这台没有要存的。
  「更多」里的「备份」写明在哪（Mac「在这台 Mac 上备份」，手机「在电脑上备份」）：它不传到云端，以前只写「备份」，在给了管理员身份的设备上点了它，到别的设备上就找不到。
- 同一个账号的同步一次只做一个（账号目录的 `browser-sync.lock`）；自己点的等它最多一分钟，等不到是 `browser_busy`。`CCA_SYNC_PAUSE` 是测试里用的：没存上的隔几秒再试。
- 挡不住的：有的登录绑着设备（Google 的），换上了也可能要重新登录；两台 Mac 来回用、每次都要重新登录的，给这个账号关掉自动同步，各台登各台的。用 Google Chrome 的账号没有云端，也就没有自动同步；免费版没有云端备份，一样。

## 一键备份、所有账号的浏览器
维护者 2026-12-20 要的：一个地方看到这台 Mac 上每个账号的浏览器是什么样的电脑、各自改，一次都备份好。

- `cca browser backup --all [工具:账号…]`（bash 的 `browser_backup_all`；写了账号的只做这几个：手机请的只有它看得到的）：三种工具里这台管的、用过浏览器的账号一个个来（4.1.2 起：Team 给的、这台不是建 Team 的设备的不做，它们只同步，上面「备份和同步分开」）——云端有别的设备存的新一份、该换的先换上，在本机备份一份，再在云端单独留一份（有云端备份、没关自动同步的）。
  开着的不在本机备份（开着时磁盘上的不完整），云端照样存；一个不行的接着做别的，最后一起说清楚是哪几个（`browser_backup_part`）。关了自动同步的只在本机备份：它在这台 Mac 上是单独的一份，要存自己点「存到云端」。用过的全是别人建的 Team 给的账号时说一句它们由建 Team 的设备备份。
- `cca browser sync now --all [工具:账号…]`：「全部同步」，上面「备份和同步分开」。还没在这台 Mac 上用过的单独数（4.1.12 起；以前算在同步好了的里面，看着像是存上去了）。
- `cca browser list`：每个账号一行是什么样的电脑、一行自动同步和上次备份。
- Mac App「共享与同步」页的「浏览器」（`BrowsersContent`，要 `hello.browser_sync`；4.1.22 及以前是侧栏里单独的一页，维护者 2026-12-25 要的并进来）；手机上一台电脑一页「所有账号的浏览器」（iPhone `BrowsersView`、Android `Browsers.kt`，从「共享与同步」页那台电脑下面的那一行 `MachineBrowsers`、账号页的「更多」进，要电脑放上来 `browser_all`）。都一样：上面是「全部备份」（这台管的账号，一个都没有时不放）、「全部同步」（存得了云端的账号，都关着自动同步时灰着；4.1.2 起，`hello.browser_sync_now`、手机的 `browser_now`：以前的 cca 是一个「全部备份并同步」，一个都存不了云端时是「全部备份」）和自动同步的总开关，
  下面按工具列出每个账号：是什么样的电脑（网站现在看到的；Team 换了新的一版、还没换上的，小字先说一句下次打开时换上，和账号页的那一句一样）、上次备份，行上直接改机型和系统、开关自动同步，别的在它的「更多」里（和账号页的是同一份菜单）。用 Google Chrome 的也列着，照实写没有固定的电脑。

## 套餐（`cli/src/cmd/team/plans.rs`）
**按独立浏览器的个数卖，设备都不限**（维护者 2026-12-19 定的：以前还按设备数卖，多一样要比的、却没有多给什么）。功能只差一样：**云端备份付费的才有**（2026-12-20 定的：以前免费版也留 2 份），自动同步靠它，也跟着它。
别的（CCA-Chromium、按账号固定的配置和它的同步、指定机型和系统、本机的备份、导出导入）各档都有。
一张表 `PLANS`，cca（显示、激活、升级的提示）和授权网关（激活码没写数时给多少）同用：

| `plan` / 叫法 | 记号（`tier`） | 独立浏览器 | 云端每个账号留几份、一份多大 | 别的 |
|---|---|---|---|---|
| `free` Free | ○ 灰（`entry`） | 3 | 没有（都写 0） | 不用注册、不到期；移出的名额 72 小时后才空出来；一台设备上最多 2 个免费的 Team |
| `pro` Pro | ● 蓝（`standard`） | 20 | 10 份，10 MiB | 随时换账号 |
| `max` Max | ◆ 紫（`advanced`） | 60 | 20 份，20 MiB | 随时换账号 |
| `ultra` Ultra | ✦ 渐变（`premium`） | 200 | 20 份，20 MiB | 随时换账号 |

- 一个 Team 手里有多少照授权网关的账本（下面「授权网关」），记的是买的那一刻给的数：改这张表不影响已经买了的。`business`（`listed` 是假）是 4.1.0-beta.3 及以前的叫法：照旧认，不再列。
  维护者直签（`--owner`）是同一档的浏览器十倍，云端两倍（`owner_quota`）。手里的名额可以比表里的多（直签的、以前签的），所以「再往上」「升到 …」只说名额比现在多的那一档，没有就不提（`next_of`）。
- 设备不限，但凭证和接口里还留着以前的字段：`PlanGrant.max_seats`（签名的原文里有它，去掉的话以前的 cca 验不过）、`config.browser_plans` 的 `seats`、`browser_plan.max_seats` 都写 `SEATS`（10000），没人看。`MemberSeat` 只证明这台设备是这个 Team 的，不计数。
- 客户端只看 `plan` 的样子（`plan_ok`：小写字母开头、最长 16 个字），不认得的照它自己的名字写、不画记号。4.1.0-beta.3 及以前只认 free、pro、business，**不认得的当没激活**：
  Team 换成 Max、Ultra 以前，先把它的设备都更新。网关签发时只认表里的；激活码文件里写了不认得的档位的码当作没有。
- **身份牌**（维护者 2026-12-19 要的：界面和终端都强调身份的区别；以前只有卡片上一颗小徽标）：一个 Team 是哪一档，画成一块**实心的牌子**，账号自己的套餐（`plan_tier`）还是灰胶囊里一颗小徽记
  （`PlanBadge`），两种画法一眼分得开。颜色和记号同一套：Free 灰色空心的圈，Pro 蓝、Max 紫，Ultra 是 Logo 的整条渐变；到期了的照免费版画、字还是那一档的（`liveTier`、`Mark.late`），没激活的 Mac 上是虚线框、手机上是人像。
  **账号、会话、电脑旁边的标签只放牌子和 Team 的名字，不写档位的字**：那里写「Max」会当成账号自己的套餐；鼠标指着、读屏念到卡片上的档位时说全（「浏览器服务：Max 套餐」，`Texts.browserPlanName`、`teamTagHelp`）。
  - 终端（都在 `plans.rs`，bash 只拿现成的串）：`plate`（牌子：白字、这一档颜色的底，Ultra 的底一格一个颜色）、`card`（卡片：牌子、Team 的名字、这台设备是它的什么人，左边一条这一档颜色的竖线）、`marks_line`
    （一行几块牌子，放不下的说还有几个）、`badge`（一行字里的小徽标：`BS_BADGE`、`TA_MARK`、`team-browser-profile list` 的那一栏）。用在 `cca team`（`py team-list show`）、`cca team activate [Team] --status`、
    选账号的菜单标题下面（`py team-list marks 宽度`：都没激活时没有）、启动时的横幅（`py set-last` 的第二行：这个账号是哪个 Team 给的）、对照表的表头。不是终端、设了 `NO_COLOR` 时只有记号和字（竖线是空格，字一样），
    16 色的终端用四种底色。`cca ls`、状态栏不放：每一行都一样的东西，一直占着地方。
  - App：`TierSeal`（牌子）、`TeamIdentity`（牌子、名字、「Ultra · 你创建的」：「共享与同步」里 Team 那张卡片的标题）。**颜色只在牌子上**（像账号的头像）：名字、档位的字、那一排的底都是中性的，和别的卡片一个样子
    （起初给那一排铺了这一档的颜色、描了边、给字上了色，维护者 2026-12-20 说太突兀，三个 App 一起去掉了）；`TeamTag`（小牌子加名字）在账号页、远程会话的会话和电脑旁边（手机上是各页电脑的标题行）；
    按 Team 筛着时筛选前面是它的牌子（Mac 的侧栏和菜单栏面板、手机的总览）；Mac 侧栏「共享与同步」那一行放最多三块小的。颜色都在 `TierStyle.paint`。
  - 「你创建的」「你是管理员」「你是成员」：终端的 `role_say` 和三个 App 的 `Texts.teamStanding` 一字不差。手机上账号、配对只带着 Team 的名字：照放上来这个 Team 的那几台电脑说的画（`teamTier`），几个同名的说的不一样就不画。
- 在哪看：`cca team plans`（对照表，标着这台设备的 Team 是哪一档；`--json` 和 `_gui state` 的 `config.browser_plans` 是同一份）、`cca team activate [Team]`（激活过的说是哪一档、几个名额、用到哪天、之后接着用什么）、
  `cca team browser-profile Team`、`cca browser setup`、`cca browser kernel`；Mac App「共享与同步」里 Team 的卡片（「⋯」里有「浏览器服务各档对照」）；手机「共享与同步」页（账号的状态里 `team.plan`）。
- 激活：`cca team activate [Team]`，没激活过的当场开成免费版，什么都不问；到期了的先和网关对一遍，还是到期就接着走「升级、续费」；`--code` 直接输激活码。升级、续费：`cca team upgrade [Team]`（下面「在线付款」）。只有管理员的设备能做；这台一个 Team 都没有时先建一个只在本机的「个人组」。
  激活时默认启用哪些账号（`default_profiles_for_team`）：启用过的照旧；安装引导点了名的（`--want`）只加点名的和这台 Mac 上已经在用独立浏览器的，**别的不顺带换**（换了就是换一个浏览器，要本人开口）；
  没点名的（`cca team activate`、App 里激活），第一次激活、或者原来满着这次换到更大的一档时，把剩下的空位补满（这台 Mac 上已经在用独立浏览器的先，然后照工具、邮箱的先后）；自己移出过账号的不再自动加。
- **天数**（`ledger::standing`，客户端照网关回的 `kind`、`later` 说一句：`redeemed_line`）：在线付的和激活码换来的一样算，同一档的接着往后加；更大的马上换上，原来剩的天数留着，大的用完接着用；更小的排在后面。同一个码在同一个 Team 再输一次什么都不变（凭证丢了、换了管理员的电脑时用）。
- **到期以后**：启用过的账号照常打得开（先启用的前 3 个归免费版，别的到续上为止打得开），再启用新的按免费版算，云端存不了新的、以前存的照样取得回来；续上马上恢复，不用重新启用。安装引导和 `cca team activate` 会直接问买哪一种。
- **自己核对**（`refresh_plan`，`cca _team-sync` 在后台顺带做）：付费的每 7 天（到期了的每天，刚到期的马上）问一次网关现在是哪一档，上次问过的时间记在 `teams/<编号>/plan.checked`。别的电脑上续过的、后面还排着别的档位的自动换上；
  **没到期就变成免费版的是退了款**，换成免费版；自然到期的不换，留着到期的凭证好说清楚是哪一档到期了。问不到（没网、网关在维护）什么都不变。

## 配置的同步（`browser/config.rs`、`team/browserconf.rs`）
一份配置就是一台「电脑」的样子：机型、芯片、核数、屏幕、macOS 版本、噪声的种子……网站看到的设备由它定。每台设备各抽各的话，同一个账号在两台 Mac 上打开像是两台电脑；
所以按（Team、工具、账号）各定一份，拿到这个账号的每台 Mac 都用它。

- **Team 里**：`config.browser_configs = {工具: {邮箱: {"rev", "at", "by", "fp"}}}`。`fp` 只写和默认值不一样的（`pack`，一份约 200 字节），带着定下来的 macOS 版本（照种子现算的话，各台的指纹目录更新有早有晚，
  会不一样），不带 Chrome 的小版本（跟着各台装的内核走）。省掉的项照 `FIELDS` 的默认值补（`fp_v` 第 2 版策略的，定了就不改）；旧版策略（没有 `fp_v`、带默认噪声）的先规整再打包、比较
  （`identity.rs` 的 `upgrade_policy`，和打开时就地升级是同一条）：升级以前、以后算同一份，旧的噪声也不会发给别的设备。第 3 版（4.1.6）在 `FIELDS` 最后加了 `hardware_mode`（默认 `tier`：以前的都是一款机型；`host` 是每台 Mac 用自己的真实硬件），
  第 2 版以前的升级成 `host`（下面「真实硬件」）；4.1.5 及以前的 cca 不认 `hardware_mode`，照留着的那一款机型打开。以后换策略：改 `FINGERPRINT_POLICY_VERSION`、`upgrade_policy`。管理员的 cca 发布前给在名额里、还没有的各定一份（`ensure`）：这台 Mac 已经在用的就发它的（管理员自己的不变，别的跟着它），没用过的新抽一份；
  存进 `admin.json` 以后不再变。以前激活的 Team：管理员的 App 看 Team 那一节时补发一次（`missing`）。
- **发下去**：随每台设备的 `doc.json`（拿它的密钥加密，网关、同步服务器都看不到），只带这台拿到的、在名额里的账号的（`inject`）。一台设备的配置有上限（`DOC_PLAIN_MAX`，94 KB，照同步服务器收的 128 KB 算的）：
  原样装得下的照原样带；装不下时（约 150 个账号的浏览器都在一台设备上）把 `browser_profiles`、`browser_keys`、`browser_configs` 压在一起带（`browser_packed`，`fit`），设备收到后先拆开再存（`unpack`），别处读的都是原来的样子。
  Ultra 的 200 个全给一台设备时用掉上限的三分之二（31 个字的邮箱、20 个节点量的）；压了还装不下的（约 330 个以上）从后往前少带几份配置，那几个账号在这台上用它自己的。4.1.0-beta.4 及以前的不认识压在一起的那一份：
  这么多账号的设备上要先更新 cca 才用得了浏览器服务，别的照旧。移出名额的留着（再启用还是原来那一份），从 Team 去掉账号时一起去掉（`prune`）。4.1.0-beta.3 及以前的 cca 不认识 `browser_configs`，照旧各用各的。
- **设备上**：`browser.json` 的 `fingerprint` 是正在用的，`cfg` 记它从哪来（`src` 是 `team`：哪个 Team、第几版、摘要；`own`：明说过用这台自己的），`own` 是换成 Team 的以前这台自己用的那一份（能换回来）。
  和 Team 的对得怎样（`state_of`，各端只照它说）：

| `state` | 什么时候 | 怎么办 |
|---|---|---|
| `first` | 还没打开过 | 第一次打开时用 Team 的 |
| `synced` | 就是 Team 的这一版 | — |
| `pending` | 跟着 Team 的，它换了新的一版 | 下次打开时换上，说一句（管理员在这台 Mac 上换的、浏览器没开着的当场就换上了，到不了这一步：下面「管理员改」） |
| `differs` | 已经在用自己的那一份 | **不悄悄换**（网站会当成换了电脑，可能要重新验证登录）：照实说，给「改用 Team 的…」 |
| `none` | Team 没给它定 | 用自己的 |

- 换上、换回：`cca [codex|agy] browser config team|own [账号]`，要同意（`browser_config`，范围 `账号目录名:team|own`；本来就会换上的 `first`、`pending` 不问），下次打开时生效，Cookie、书签不动；没有能换的是
  `browser_config_none`。不带 `team`、`own` 是看。导入、从云端恢复以后指纹换成了来源的，重新对一遍（`after_import`）。
- 管理员改：`cca team browser-config Team [list | set 账号 | new 账号 [机型 [系统]]]`：`set` 换成这台 Mac 正在用的，`new` 重新生成一份（不写机型时问 `team.browser_model`）；和原来一样的不涨版本。App 在 Team 卡片的「浏览器服务」里。给一个账号挑机型和系统从账号页走（下一节）。
  `new`、`pick`（下一节）以后，这台跟着这个 Team、浏览器又没开着的当场换上（`config.rs` 的 `adopt`）：界面上马上就是新的那一台电脑，打开时不用再说；开着的（`in_use`：开着的窗口用的还是原来那一份）、别的设备照旧下次打开时换上（`pending`）。
  维护者 2026-12-21 要的：以前这台也要等下次打开，所有账号的「浏览器」里那一行一直写着原来那一台，看着像没换成。

## 真实硬件（过验证，`browser/host.rs`、`identity.rs` 的 `HOST`、`host_fixed`）
维护者 2026-12-22 要的：默认的方案换成 cca-browser 那边的「过验证」（verify）：网站看到的是这台 Mac 自己的芯片、核数、内存、硬盘、系统，不加噪声，和这台 Mac 上的 Chrome 一样，
最少被要求做人机验证。已经在用的账号也换（维护者选的「已有的也换」，手动指定过机型的也换）：下次打开时换上，网站会当成换了一台电脑，可能要重新验证登录。
代价：同一台 Mac 上各账号的硬件一样；一个账号在几台 Mac 上用，每台报自己的、各要一份授权（网关一个名额 30 天里最多给 5 份新配置）。

- **读什么**（`host.rs`：一个进程只读一次，不起外部命令）：芯片 `machdep.cpu.brand_string`、核数 `hw.logicalcpu`（Chrome 报的 `hardwareConcurrency`）、内存 `hw.memsize`、
  系统所在那块盘 `statfs("/")`（GB，1000³ 字节：512 GB 的约 494，给人看的照卖的那一档 `disk_sold`）、`kern.osproductversion`（补齐三段）。读不出、读到的不像话（`sane`）的当没有：
  照配置里留着的那一款机型打开，不给选「真实硬件」（`browser_config_bad`「读不出这台电脑的硬件…」），`models all` 没有 `host` 那一行。
- **授权管的那一段**（`host_fixed`，**键的先后、写法定了就不改**）：种子、`platform`、`brand`、真的核数、内存那一档（`device_memory_for`）、硬盘（`storage_quota_gb`）、四样噪声都关、
  `webgl_spoof: false`（报真的显卡）、`anti_tamper_mode`；不写屏幕、显卡的名字：内核照这台的（不认得的键内核不看，所以内核不用改）。每台 Mac 写出来的不一样，各要一份授权；网关只看到摘要。
- **配置里**：`fingerprint.hardware_mode` 是 `host` 的用真实硬件，目录里那一款的几项留着（读不出硬件时、旧版 cca 照它）。第 2 版以前的打开、比较、打包时换成 `host`（`upgrade_policy`）；
  浏览器开过的先要到授权再换（`session.rs` 的 `Prepared::Refit`），说一句「这个账号的浏览器改用这台 Mac 的真实硬件，原来是 …」。Team 的配置一样：新定的默认是 `host`
  （`team browser-config new` 不写机型、`team.browser_model` 的默认），拿到的每台 Mac 用自己的；`any` 是随机抽一款（以前的默认）。
- **给人看的**（维护者 2026-12-24 要的，4.1.16 起）：只写「真实硬件」，不写这台 Mac 的芯片、核数、系统、内存：就是眼前这台，写了没有用，还像是固定成了一款机型。
  4.1.16 单独一行的写「真实硬件（过验证）」，维护者当天又要的去掉后面的括号（4.1.17 起）：好在哪（最少被要求做人机验证）只在选机型时的说明里写成一句话，别再加回名字后面。
  辅助程序是 `HOST_MODEL`（`Hardware::line`）；Mac 的账号页、「共享与同步」页的「浏览器」是 `Texts.browserHost`（悬停也不写），手机是 `Texts.browserPickHost`
  （`browser.real` 是 true 的都写它，不看 `hw`：旧版 cca 放上来的带着芯片和系统、「过验证」）。标题下面那句（三端的 `Texts.browserComputerNote`）说「网站看到的就是这台 Mac」和 Team 定的一致不一致。
  写芯片和系统的只有两处：选机型的地方（`config.rs` 的 `host_line`，手机的 `browser_macs.host`：要拿它和别的机型比），`cca browser config 账号`（`details`，排查用）。
  Team 定的（`browser_configs` 带 `"host": true`、没有 `chip` / `os`，`team activate --status`）写「真实硬件（每台 Mac 用自己的）」。给 App 的照旧是全的：`_gui state` 的 `config.now` 有 `host`、`chip`、`os`……，`pick.model` 是 `host`（`pick.os` 是这台的系统）。
- **选**：`browser config models` 的第一行是 `host\t那一行\t`；`browser config set --model host` 不带 `--macos`（系统就是每台自己的，写了不收），同意的范围 `账号目录名:set:host:-`；
  问的时候第一项「真实硬件」，`message` 先说默认用它，选了它不问系统；手机的 MANAGE `browser_config` 是 `m: "host"`、不带 `os`。
- **测试**：沙箱里（`dock::home_swapped`）不读这台电脑的，照 `CCA_HOST_MAC`：`芯片|核数|内存|硬盘|系统`（`Apple M4|10|16|494|26.7.4`）是假的一台，`none` 是读不出来。
  `tests/kit/sandbox.rs` 的 `NO_HOST_MAC`、`fleet.rs`、回归的 `run`、`sl_pty` 默认 `none`（各处原来的期望不变），要的用例自己给：`browser_account.rs` 的 `each_mac_uses_its_own_hardware`、回归 10h；
  单元测试里是 `host::tests::with_host`（测试机是 Linux，这台 Mac 读到的又各不一样）。

## 指定机型和系统（`browser/config.rs` 的 `pick`、`Target`，`identity.rs` 的 `os_versions_for`）
维护者 2026-12-20 要的：每个账号能自己定是哪一款 Mac、哪一版 macOS（4.1.6 起默认是上一节的真实硬件，选一款机型是另指定的）。`cca [codex|agy] browser config set [账号] [--model 机型的编号] [--macos 版本]`，能选的在 `browser config models`；三个 App 在账号页「更多」的「机型和系统…」。

- **只让选真的有的组合**：机型是指纹目录的那些（`hardware_tiers`，一款一个编号：芯片、核数、内存、显卡、屏幕一起换，不拆开选），系统是目录的 `os_versions` 里这一款装得上的（`min_os`：出厂的系统比它还旧的装不上，像 M6 没有 macOS 15）。
  目录能热更新，所以 App、手机都不写死：手机的照电脑放上来的那一份（账号的状态的 `browser_macs`：50 款的 JSON 约 6 KB，账号的状态是压过再封的，压过的不到 1 KB）。热更新来的目录没写 `min_os` 的留着内置的那个；内置的也没有的按芯片是第几代推（M3 及以前的都装得上，M4 是 15，M5 是 26，往后一年一代，认不出的当作都装得上）；一版都装不上的（目录比机型旧）给最新的那一版。
- **机型只留 Geekbench 的 Mac 单核排行前 50**（维护者 2026-12-21 定的；`browser.geekbench.com/mac-benchmarks` 那一页维护者存下来的那一份，单核那张表的前 50 行，按排名排）：能选的是写着 `geekbench`（那一页上这一款的编号）、没有 `replaced_by` 的（`identity.rs` 的 `selectable`），
  `model` 照 Geekbench 写的机型名（`MacBook Pro (14-inch, 2024)`），`gpu_cores` 是显卡的核数（给人看的一行带着它：同一款芯片 CPU 一样、GPU 不同的是两款）。屏幕、出厂系统、内存、硬盘照苹果的技术规格；苹果没写默认分辨率的 MacBook Neo（A18 Pro）是估的 1440×900。
  掉出前 50 的不删（编号写进了 `browser.json` 和 Team 的配置），写上 `replaced_by`：前 50 里最接近的一款（同一类的 Mac、最近的芯片：M1～M3 的 13 英寸 Air → 8 核 GPU 的 M4 Air 13，M3 Air 15 → M4 Air 15，M2、M3 Pro 的 14 英寸 → 12 核的 M4 Pro，M2、M3 Max 的 16 英寸 → 16 核的 M3 Max；
  写错了的也这样改：10 核的 Mac mini M6 → 12 核的 `apple-m6-mini-12c`）。用着它们的打开时换成接替的那一款（`settle_hardware` 顺着 `replaced_by` 走，最多 8 步）：网站看到的变了，要另一份授权，照上面「内存、硬盘」那样先要到再换（`Prepared::Refit`），
  浏览器开过的说一句「这个账号的浏览器换成了 …：原来的 … 不在能选的机型里了」；系统不动（不在能选的里了也留着），新的那一款装不上的照它装得上的最早一版报。指定（`pick`）、给 App 和手机看的（`state_view`、`Hardware::of`）、比较、要授权的都照换了以后的；
  `--model` 写不给选了的编号说「不在能选的机型里了」，不当成不认得。
- **系统只留近三年里占有率高的小版本**（维护者 2026-12-21 定的）：占有率只有按大版本的（TelemetryDeck 的 macOS 版本统计，`X.Y` 连同它的补丁），补丁级的只有 Steam 的硬件调查（只列 Mac 上最多的 8 个）。取 TelemetryDeck 最近一周占比 2% 以上的几条线，
  每条线取 Steam 列着的小版本，Steam 没细分的取最近的几个补丁（Steam 列着的几条线里多数人在最新的补丁上），再加上刚发布的当前版本（目录里最新的那一版就是新定的默认）。只给一个机型才有的（MacBook Neo 专用的 26.3.2）不放。
  拿掉的版本已经定下的照旧（`os_version_of` 只看这一款装不装得上），只是不能再选；更新这一份时照同样的规矩重挑（数字不抄进仓库：TelemetryDeck 不许转载）。
- **内核带的目录和内置的合在一起**（`identity.rs` 的 `merge_catalogs`）：`catalog_version` 新的那一份为准——`os_versions` 整份换成它的（不取并集：不然拿掉的版本又被旧的目录加回来），同一个编号的机型也照它，它没写的 `CCA_TIER_KEYS`（`min_os`、`memory_gb`、`storage_gb`、`geekbench`、`replaced_by`、`model`、`gpu_cores`）留用内置的；
  旧的那一份里同编号的不理，只在一边有的机型都要。cca-browser 仓库那一份要跟着换（不然内核带的旧目录里没有前 50 的那些、没有 `replaced_by`：内置的新，照内置的）。
- **cca 替人挑的都用最新的**（维护者 2026-12-21 定的，真的 Mac 多半跟着更新）：新抽的、只指定机型的用这一款装得上的最新一版（`latest_os_version`），写定以后不跟着目录变（目录里加了新版本，新定的才用它）；换机型时现在的系统装不上、问的时候的默认也是最新的那一版。4.1.1 及以前照种子在装得上的里面挑，已经定下的不动。
- **装不上的照装得上的报**：4.1.0-beta.5 及以前照种子在全部版本里挑，会抽出「M6 的 Mac 装着 macOS 15」这种不存在的电脑。已经这样定下的，打开、比较时换成它装得上的最早一版（`os_version_of`；不写回，最早的那一版不随目录加新版本变：各台设备算出来一样，Team 的那一份不用重新发）。
- **内存、硬盘也是这一款真卖过的**（`identity.rs` 的 `fit_hardware`、`settle_hardware`）：目录里每款写着卖过的 `memory_gb`、`storage_gb`（GB，标配在最前、常见的在前，只有从低配的那一款改芯片才订得到的放在最后，像 12 核 M3 Pro 配 512 GB；抽的时候越靠前越常见，
  第 i 种是后一种的两倍），网页读到的内存（`navigator.deviceMemory`，`device_memory`）照内存算：最近的 2 的幂、一样近取小的、最多 32（Chrome 147 起桌面上的上限，以前封顶 8；这台 16 GB 的 Mac 上
  Chrome 159 报 16），18 GB、24 GB 报 16，36 GB 以上报 32。4.1.1 及以前抽的不看机型（硬盘在 256 GB～2 TB 里随便挑，内存一律报 8），会有「M4 Max、8 GB 内存、256 GB 硬盘」这种不存在的 Mac：
  打开以前换成这一款卖过的（内存在网页读到的一样的几种里按种子挑，没有一样的在全部里挑；硬盘换成往上最近的一档，比哪档都大的用最大的），只看种子和这份配置，各台设备算出来一样，
  Team 的那一份不用重新发；打包、比较、给人看的都照换了以后的。网页读到的内存、存储的上限在授权管的那段原文里：手里只有原来那份授权的先去要换了以后的（`session.rs` 的 `Prepared::Refit`），
  要到了才换，没要到的（连不上、30 天的份数满了）照原来的打开、下次再要；本来就要去要授权的直接要换了以后的。`memory_gb` 在 `FIELDS` 的最后（以前的没有，是 0）；写了它的，`device_memory`
  的默认值照它算、打包时省掉：4.1.1 及以前的 cca 拿到新的配置照旧当 8，不会因为超出它的范围（4～8）整份不认。
- **换了什么**：只动机型那几项和系统的版本，种子这些不动；内存、硬盘新的那一款也卖的不动，不卖的换成它卖的（`apply_tier`）。只换机型时系统不变，这一款装不上的换成它装得上的最新一版。只换系统不用重新要授权（授权不管它），换机型要：一个账号 30 天里份数有限，
  满了就不换（`browser_quota`），原来的照常打得开，所以先要到授权再定下（`license_first`）。
- **改的是哪一份**（`Target`，各端只照它说，PROTOCOL 2.2 的 `config.pick.team`）：

| 这个账号 | 改哪里 | 谁跟着换 |
|---|---|---|
| 用的就是 Team 定的（`first`、`synced`、`pending`），这台设备管得了这个 Team | Team 的那一份（`py team-browser-config Team pick`，版本加一，发布） | 这台 Mac 的浏览器没开着的当场换上（`adopt`），开着的、拿到这个账号的别的 Mac 下次打开时 |
| 同上，但这台是成员 | 只改这台 Mac（`src: own`），以后不跟着 Team 换 | 只有这台；换回去是 `config team` |
| 用着自己的那一份（`differs`、`none`） | 只改这台 Mac | 只有这台 |

- 问的时候（终端、App 的提问会话：先机型、再系统）自己选的就是同意；带着参数来的（手机的远程管理、脚本）先要同意（`browser_config`，范围 `账号目录名:set:机型:版本`，没写的是 `-`），`detail` 说清楚从什么换成什么、哪几台跟着换。
  没启用独立浏览器的没有这一项：Google Chrome 报的就是这台 Mac 本来的样子。
- 手机：`browser_config` 带 `b: "set"`、`m`、`os`（server/README.md「启动器」）。

## 安装引导（`browser/setup.rs`）
换成独立浏览器的两步。还差哪一步、下一步做什么、那句话都由 `setup::of` 算：终端里的 `cca browser setup`、打开浏览器以前的检查、App 的账号页、手机上看到的是同一份，界面不重算。
现在打不开的账号，它在 `browser.setup` 里；用着 Google Chrome 的打得开，`browser.setup` 是都好了，换过去还差什么在 `browser.offer` 里（App 账号页「更多」的「换成独立浏览器…」），不催。

1. `kernel` 下载、装上 CCA-Chromium：约 150 MB，一台 Mac 装一次，几个账号共用。从激活了的 Team 的通道下载，免费版就行；这台 Mac 上还没有激活过的 Team 时（`ENROLL`）先开一个免费版——用这台能管的 Team，
   没有就建一个只在本机的「个人组」（bash 的 `team_personal`）——不用邮箱、不用注册，什么都不问，顺带给这个账号启用。只是别人的 Team 的成员也能这样下载，不用等管理员激活。
2. `slot` 给这个账号启用：占它的 Team 一个名额。它的 Team 还没激活过、它不在任何 Team 里的（`enroll`）先开免费版再启用（bash 的 `browser_enroll`），也不问什么：不在 Team 里的放进只在这台 Mac 上的那个 Team（`put`），
   没有就建「个人组」。接着服务器的 Team 不替人放：会分给别的设备。

- 以前还有第一步「激活浏览器服务」（选免费版还是激活码、填邮箱、收验证码）：维护者 2026-12-19 说太复杂，邮箱那一步也挡不住想多开的人，去掉了。4.1.0-beta.4 的 `service` 这一步、`activate` / `renew` 只剩 App 还认得。
- 下一步是什么（`Action`）：`install`、`enable`（有空位）、`enroll`（先开免费版，再启用）、`upgrade`（满了、到期了）、`roster`（和网关再对一遍名单）、`sync`（同步一次 Team）、`ask`（这台是成员：要请管理员做）。
- 入口：自己运行 `cca [codex|agy] browser setup [账号]`（不逐步问）；打开网页版、登录、邮件里的链接要用浏览器、这个账号又没有能用的时 `ensure_browser` 顺带走到（`auto`：下载、占名额以前各问一句 `browser.kernel_install`、`browser.setup_slot`）。
  问不了的（App 直接运行的命令）说清楚差哪一步，发 `terminal` 事件 `browser_setup`，App 开提问会话接着做；App 里账号页的按钮、没准备好时的「网页版」也是它（`web` 弄好以后接着打开，不顺带登录：登录在终端里做）。
- bash 的 `browser_setup` 每做完一步重算一遍接着走，做过了还停在原来那一步就说清楚停下，不转圈。先不装、取消的说以后怎么接着做。
- 名额满了：付费的当场换下一个不用的（`browser.setup_full` 的 `swap`），或者升级（`upgrade`：`team_buy`，下面「在线付款」）；免费版当场换不了（网关把移出的名额留 72 小时），先移出一个、过后再来。移出、换下的账号在终端里照常能用，资料留着。
  套餐到期了的先和网关对一遍，还是到期就直接问买哪一种。
- 手机上只说差哪一步、去电脑上做（用着 Google Chrome 的照实写，不提换）：安装、启用、升级和续费不放到远程管理里（装的是这台电脑上的程序；付款见 ios.md「做不了、不做的」，都是在电脑前做一次的事）。

## 账号页的「浏览器」一节
维护者 2026-12-19：以前那一节（编号、建的时候、每份备份一行、一大段说明、五六个按钮）太复杂，要简化。现在三个 App 一样：平时只有两行——网站看到的是什么样的电脑（机型、芯片、macOS 的版本；下面一句说和 Team 定的一样不一样；用 Google Chrome 的就写「Google Chrome」）、上次备份（有云端备份的下面一句说自动同步开着没有、上次为什么没存上）；
操作都在标题右边的「更多」里（Mac 上能换成独立浏览器的在最上面；在这台 Mac 上备份、恢复到哪一份、立即同步和自动同步的开关、存到云端和从云端恢复、换一台 Mac 的导出导入、机型和系统、换回自己原来的配置、自动更新内核的开关、所有账号的浏览器）；只在要用户做点什么时多一个按钮（安装引导的下一步、「改用 Team 的…」）。
说明放在真要做那一样时的确认框里（cca 问的那几句），编号、芯片这些细节在鼠标停住时的提示里。**以后加东西先放进「更多」，不加行、不加按钮。**

## 四端、三种工具与内核更新
- 命令行：`cca [codex|agy] browser [账号]`（看，含硬件指纹档位）、`setup [账号]`、`config [team|own] [账号]`、`config set [账号] …`、`config models`、`backup [账号]`、`restore [账号] [编号]`、`export <账号> <文件> [--force]`、`import [账号] <文件>`、
  `push`、`pull`、`cloud`、`sync [on|off] [账号 | --all]`、`list`、`backup --all`；以及内核管理 `cca [codex|agy] browser kernel [status|install|update|rollback|auto]`（`py browser-kernel`）。同时接入 `cca clients`（`id = "cca-chromium"`）：未安装时报 `missing` 不打扰，安装后支持在 Mac App「客户端更新」页统一经 Cloudflare R2 预签名直链检查、暂存与零停机自动热升级。
- Mac App：账号页「浏览器」一节（上面）、「共享与同步」页的「浏览器」（「一键备份、所有账号的浏览器」）、Team 卡片的「浏览器服务」；`CcaWatcher` 监听 `kernels/cca-chromium/current.json` 刷新状态；「客户端更新」页支持 `CCA-Chromium` 热升级。
- 手机（iPhone、Android）：账号页同样的一节，另有一台电脑一页「所有账号的浏览器」，经远程管理请电脑备份（一个、一起）、恢复、换配置、指定机型和系统、开关自动更新内核和自动同步、现在就同步（`browser_backup`、`browser_backup_all`、`browser_restore`、`browser_config`、`browser_kernel`、`browser_sync`、`browser_sync_now`）；安装、启用、升级和续费，导出、导入，自己存、取云端的某一份在电脑上做。
- 三种工具一样：Claude、Codex、agy 的账号目录各有自己的 `chrome`、`browser-backups`、`browser.json`；`cca restore` 备份跳过 `*/browser-backups` 和 `kernels`，卸载时一并清除钥匙串的 `cca-browser-safe-storage` 主密钥。

## 内核的自动更新（`browser/hold.rs`、`clients/kernel.rs`，bash 的 `kernel_hook`）
维护者 2026-12-20 要的：新内核自己查、自己装，每个账号能关。浏览器跟不上安全修复的话比别的更危险，所以默认开着。

- **什么时候查**：装着 CCA-Chromium 的 Mac 每 6 小时一次。App 开着时它的后台 `clients check` 顺带查；没有 App 的，启动时 `kernel_hook` 在后台起 `_kernel-update`（`client-updates check kernel`，只查它一种；`kernels/cca-chromium/checked` 只管 6 小时起一次）。两边共用 `manager.lock` 和客户端更新记着的查过的时间，离上次不到 6 小时的不再查。
  「客户端更新」的自动检查关掉了（`cca clients mode off`）的不查，`cca browser kernel status` 照实说。开发模式、Linux 没有这一段。
- **查到就装**（`cu_kernel_auto`）：这台 Mac 上启用了独立浏览器的账号有一个跟着更新就下载、核对、装好，不看「允许自动更新」——那个开关管的是要退出程序才能换的桌面客户端。都关了的只说有新版，等人点；还没有账号启用的照「允许自动更新」。
  **开着的窗口不动**：照旧用原来那一版（`browser-kernel running`：重新切到前面、退出时找的是那一版的程序），账号下次打开时用新的。下载断了下次接着下（`download_in_background`）。
- **退回过的不再自动装**：`browser kernel rollback` 以后，自动更新不装刚退掉的那一版和比它旧的，等更新的一版；自己运行 `update` 的照装。
- **一个账号停在一版上**：`cca [codex|agy] browser kernel auto off [账号]`，App 和手机上是「更多」里的「自动更新内核」。记在这台 Mac 上这个账号的 `browser.json`（`kernel: {"auto": false, "version", "at"}`，跟着更新的没有这一项），停的是它上次打开时用的那一版。
  清理旧版本时给它留着（`versions_at`，三种工具都算）；那一版不在了（有人删了目录）的用现在的，从此停在它上。重新打开自动更新，下次打开就用最新的。
  只管这台 Mac：导出的文件、云端的备份、Team 的配置都不带——别的 Mac 上装着的不是同几版。停着的以后没有新的安全修复：终端里说一句，App 那一行写着停在哪一版、已经有哪一版。

## 测试
- `tests/browser_sync.rs`（unit 一节）：自动同步，真的授权网关、真的 Team 服务器、管理员和成员两台「Mac」：这台用过的那台打开就是它；同时用了的以管理员的为准、一先一后的以后用的为准；两台同一刻存都不丢；退出了登录的、没连上网关就用了的都不盖掉登录着的；开着的也存；网关怎么坏都不挡着打开、没问到的说一声；自己点的、关掉了的；浏览器用它自己的密钥存了的（`a_browser_that_used_its_own_key`）。
  还没登录过的一开始就用云端的（`a_new_mac_starts_from_the_cloud`、`nothing_is_fetched_that_should_not_be`、`a_new_mac_stops_once_when_the_cloud_is_out_of_reach`；命令那一半在回归 10h.web）；离线写的 Cookie 网站改了的留得住，以前写坏的库、存到云端的那一份都收拾得好（`a_changed_cookie_stays_changed`：`chromefake::write_doubled_jar` 照以前的样子写坏一个库）。
  Team 的配置旧了的：别的管理员改了名单，设备手里换下来的那一份照样存得上、旧得太久的不认（`an_old_list_does_not_stop_it`）；网关不认时自己同步一次再来，同步不了的隔一会儿再试（`it_catches_up_with_the_team_by_itself`，网关带着 `--roster-grace 0`：和没更新的网关一样）；建 Team 的那台照别的管理员发布的（`the_creators_mac_follows_another_admin`）；换了密钥的、凭证还没发下来的（`a_new_key_is_picked_up_by_itself`、`a_new_device_waits_for_its_credentials`）。
  谁的为准另有随机试的单元测试（`sync.rs` 的 `every_order_of_use_settles_on_one_copy`：三台设备按各种先后打开、存、断网，最后都停在同一份上）。网关的 `auto`、`expect` 在 `server/commercial.rs` 的单元测试里。
- `tests/browser_data.rs`（unit 一节）：`the_browser_follows_the_slot` 走一遍用哪个浏览器（都没装、用 Google Chrome、启用以后换成 CCA-Chromium、名额拿走再换回来，Cookie 跟着搬、先备份）；`a_switch_that_fails_keeps_the_logins` 是没搬成的（Chrome 起不来、写不进去、没装、cca 的密钥没了、搬好了没记下：先不打开、什么都没动，好了接着搬，一直不成才照样打开，换回备份又能搬）；`logins_under_the_browsers_own_key_come_back` 是 CCA-Chromium 用它自己的密钥存了的（自己点的导出照样导得出，再打开就换回来，名额拿走了照样搬走）；别的默认装假的 `CCA Chromium.app`（`kit::chromefake::install_cca_chromium`），从黑盒另一头独立实现钥匙串主密钥与 SQLite `v11`（`pepper` + AES-128-CBC + `SHA256(host_key)`）读写交叉核验：备份和恢复、打开时拒绝、中途打断恢复、跨 Mac 纯离线导出导入（验证零 CDP 进程启动、CHIPS 分区 Cookie、IndexedDB + Session Storage + 书签 + Local Storage + 固定 `fingerprint` 迁移）、不合规 Cookie 计数、旧 `Google Chrome` 资料首次启动自动留 `migrate` 备份并迁入 SQLite `v11`、内核跨大版本升级清理编译缓存与 `follow_kernel` 对齐、用 Google Chrome 的账号走无界面 Chrome 管道与写盘失败保护、`_gui state` 只读、Codex 与 agy 独立资料。
- 假的 Google Chrome（`kit::chromefake`）照真的来：和 CCA-Chromium 一样的 SQLite 库、自己的钥匙，读不懂的、没有到期日的起来时就没有了。以前它留着没有到期日的，把「换一次浏览器登录全丢」盖住了：**动换浏览器、导入导出这几段，拿真的两种浏览器也试一遍**
  （真的 Chrome 经临时目录里套一层的 App 带上 `--use-mock-keychain` 跑，不碰钥匙串和自己的资料）。假的 CCA-Chromium 请它读的时候也是这个程序，用的是另一把「它自己的密钥」（`chromefake::chromium_key`），离线读写用不着起它。
  suite 的用例拿真的跑：`CCA_TEST_BIN` 指一段脚本，`fake-chrome` 交给真的浏览器（CCA-Chromium 的口令经 `CCA_OS_CRYPT_PASSWORD` 给），别的子命令交给 `cca-test`。
- `tests/isolation_runtime.rs`：核验 `CCA-Chromium` 运行记录必须带指向该账号资料目录 `cca-identity.json` 的 `--cca-identity-file`。
- `cmd::browser::*` 与 `cmd::clients::tests::cca_chromium_check_stage_hot_upgrade_and_auto_install`（`cargo test`）：`SplitMix64` 指纹采样、语言时区坐标派生、跨大版本对齐、NIST FIPS-197 AES-128 向量、SQLite `v11`/`v10`/`peanuts` 重加密与离线提取注入、内核版本排序与 Cloudflare R2 SigV4 预签名 URL 规则、`cca clients` 热升级与 `auto-install`。
- `tests/browser_plans.rs`（unit 一节）：真的授权网关（`commercial-server`）和真的 Team 服务器，辅助程序当黑盒跑：每一档激活以后各处说的是同一档、同样的数；续费往后加、升档当场换上、剩的天数留着、低一档的排在后面、同一个码再输不变；到期以后启用过的照常打得开；退款收回去（成员的设备也跟着）；
  免费版什么都不填、按网络限量；以前的账本接着用；反向代理回 421 时自己再送（`Mac::misdirect`，假的 curl；别的状态码用 `Mac::in_front`）、激活码不多算；安装引导的两步；配置发到另一台设备（第一次打开就用它、新的一版下次换上、已经在用自己的不悄悄换、换上再换回）；名额满了当场换人；内核自己验的授权（`the_kernel_opens_only_what_the_gateway_signed`、`a_licence_is_for_the_teams_own_devices_and_accounts`：假的内核用 `kit::chromefake::want_license` 写上要第几版，按 `kit::spec` 验 cca 写出来的那一份；没有网的时候、换了配置、到期以后、别人来要的、时间不准的；离线激活的是 `an_offline_team_gets_its_licences_once_online`）。要过很多天的用例停下网关改账本里的时间再起来（`Gateway::travel`），不动系统的钟。
- `tests/browser_account.rs`（unit 一节）：每个账号自己的几样，真的网关、辅助程序当黑盒跑：免费版存不上云端（cca 自己先拦，绕过它网关也拦），付费的存得上，到期以后存不了、取得回来；指定机型和系统改的是哪一份、没有的组合不收、管理员这台的浏览器没开着的当场换上（开着的、第二台设备下次打开换上）、成员只改自己那台；每台 Mac 用自己的真实硬件（`each_mac_uses_its_own_hardware`：
  两台假的 Mac 各报自己的、旧的配置就地换过来、换成一款再换回来、读不出时不给选，命令行里只有 `browser config 账号` 写这台的芯片和系统）；
  一个账号停在一版上（别的账号换新的、清理时留着它、那一版没了怎么办、重新跟着）；开着的窗口一直用启动时的那一版；浏览器用自己的密钥存了的请哪一版来读（`the_kernel_that_stored_it_reads_it`）。自动更新自己怎么查、怎么装在 `clients/tests.rs`（`cca_chromium_check_stage_hot_upgrade_and_auto_install` 的后几步，`cargo test`）。
- `tests/browser_pay.rs`（unit 一节）：在线付款，收款那头是假的 Stripe（`kit::stripefake`：照它的官方文档独立写的，每个请求逐项核对，不合规矩的记在 `complaints()`，用例最后查它是空的）：付好了当场换上、天数接着算；没人等着的由 `refresh` 和网关的后台补上；退款、拒付收回去，打赢了的又算回来；账本丢了照 Stripe 重建；别的 Team 拿着编号认领不了、乱编的编号不拿去问 Stripe；没登记过的 Team 开付款页有限额；没等到结果时不说成没付、以后付好了照样换上；网络断在半路只开一页；没开通时什么都不卖、密钥的种类不对不起来；网关自己的网页没有脚本、Cookie。
  `ledger.rs`、`pay.rs`、`plans.rs`、`config.rs`、`setup.rs`、`browserconf.rs` 另有单元测试。**绝不联线上的网关**：`Sandbox` 默认把 `CCA_COMMERCIAL_ENDPOINT` 指到一个没人听的端口，要用的用例自己指到本机的（连同 `CCA_COMMERCIAL_PINS`）；回归的假 curl 见到线上的地址就记一笔、不连。
- 回归 10h / 11b3d（`tests/regress.sh`）：安装引导的几条路（终端里问、App 的提问会话、问不了时说差哪一步；免费版一句都不问、名额满了升级（没开通在线付款的网关：直接问激活码）、退款以后后台同步换回免费版），`cca team upgrade` 的几条（App 里、终端里、关掉付款那一页以后在后台换上，收款那头是 `cca-test stripe-fake 目录`，付不付看 `目录/pay_after`），验证 `CCA-Chromium` 冷启动写出 `0600` `cca-identity.json`、一次性 `.oscrypt-*.key` 等浏览器读走了才交付网址（假的 `open` 过一会儿才读、读完自己删，记在 `oscrypt.log`；有 `oscrypt_stuck` 时一直不读：不往下打开）、纯离线导出导入（零 `fake-chrome.log`、主密钥不进命令行）、首次打开未装内核时交互询问 `browser.kernel_install` 一键安装，以及经 `commercial-server` + `--owner` 激活 Team 后的 `cca browser kernel install|update|rollback|status`；
  指定机型和系统（App 里问着选、带着参数来的先要同意、改 Team 给它定的那一份；真实硬件：带着 `--model host` 的先要同意、问的时候是第一项、不问系统，写了系统、读不出硬件的不收）；内核的自动更新（`_kernel-update`：那一版的安装包是真的 DMG（`mk_cr_rel … real`），后台查到就装好，关了自动更新的账号停在原来那一版）；免费版没有云端备份。启动时几小时查一次（`kernel_hook`）在 11b。

## 授权网关（`cca-core commercial-server`：`server/commercial.rs`、`server/commercial/ledger.rs`）
线上一台，大家共用，不是各个 Team 自己的同步服务器。它管五样：一个 Team 现在是哪一档、启用了哪些账号（匿名的编号）、给启用了的账号的浏览器配置签授权、给安装包的下载地址、转存云端备份的密文。不知道谁是谁：没有邮箱、没有账号名、没有密钥。

- **账本**（`--data-dir` 的 `commercial-state.json`，600）：每个 Team 买过什么（激活码、哪一档、那时候给多少、什么时候、多少秒）和名册。「现在按哪一档算」不存，每次照时间推出来（`standing`：从第一次买的那一刻往后走，每一刻用手里最大的那一档，别的放着不动），
  续费、升档、到期、退款都不用改账本。**各个接口每次都回查**，递上来的凭证只用来认是哪个 Team、是不是这里签的（过期的也认），改了凭证、留着退款以前的凭证都没用。
  账本里一次都没买过、手里却有没到期的付费凭证的（换了服务器、账本丢了、离线签的 `--bundle`）：照凭证算，下一次兑换、直签时补记进账本（`adopt`），剩的天数不丢。
  以前的账本（`"v": 1`，4.1.0-beta.4 及以前）第一次读的时候换成现在的格式，原样留一份 `commercial-state.json.v1`；读不懂的不当成空的，网关不起来（当成空的话下一次存就把它盖掉了）。
- **免费版**（`POST /v1/team/activate`）：用 Team 的密钥签名登记，没有邮箱、没有注册。一个人开几个免费的 Team 管不住，也不硬管（以前的邮箱验证码换个地址就过了，却拦着每个正常用的人）：一个网络（IPv4 一个地址、IPv6 一个 /64）一天最多开 `--free-per-ip` 个新的
  （默认 50，0 是不限；登记过的、带着这里签过的凭证的不算；没登记过的 Team 直接来买，开付款页时登记，也算在里面），客户端另外不让一台设备上有超过 2 个免费的 Team。同一条请求也是「现在是哪一档」的查询，客户端的 `refresh_plan` 用它。
- **激活码**（`POST /v1/billing/redeem`，名单在 `--codes-file`，每次现读，加码、退款不用重启）：`{码: {"plan": "pro", "ttl"?: 秒, "max_profiles"?, "vault_versions"?, "vault_max_bytes"?, "revoked"?: true}}`。没写 `ttl` 是 365 天，没写的数照那一档的。一个码只给一个 Team 用。由维护者手工发；在线付的不用它（下面「在线付款」）。
  **退款**：给那个码加上 `"revoked": true`，**别把它删掉**（账本里记着它换来的天数，删了名单里的那一行照旧算数）；在用它的设备最多 7 天换回免费版，网关这边当场就按免费版算。
- **维护者直签**（`cca team activate [Team] --owner [--plan pro|max|ultra] [--owner-key 私钥]`，不写 `--plan` 是 pro）：`/v1/billing/owner-challenge` 给一个 60 秒有效、查一次就销毁的随机数，维护者在自己的电脑上签名（命名空间 `cca-commercial-owner-v1`，原文 `owner_grant_payload_without_ns`），
  `/v1/billing/owner-grant` 两层签名都对才签发，10 年。公钥由 `--owner-pubkey`（一行公钥或者文件）给，**没给就没有这个入口**：源码里不带默认的。客户端默认用 `~/.ssh/cca_owner_ed25519`，和发布签名的那一把（`~/.ssh/cca_release_ed25519`）分开：哪一把漏了都只换一把。
- **名册**（`POST /v1/team/roster`）：启用了哪些账号，每个是 `pid = HMAC-SHA256(Team 的随机数, 工具 + 邮箱)` 的前 16 字节，网关认不出是哪个账号。个数照现在这一档（到期了照免费版的 3 个），只往外移的不看个数；免费版移出的名额过 `--swap-cooldown` 秒（默认 72 小时）才空出来。
  每改一次版本（`rev`）加一，随 Team 的配置发到各台设备。云端备份存得上谁的照账本里最新的那一份，不照设备手里的（4.1.12 起；以前设备手里的旧一版就回 402 `stale_roster`，要等它下次和 Team 同步）。换下来的那一版，设备手里还有的再认 `--roster-grace` 秒（默认 7 天，从换下来的那时候算；0 是换了就不认，和以前一样），再旧的照旧是 `stale_roster`：
  移出 Team 的设备拿不到新的名单，它的凭证（`MemberSeat`）又没有到期的日子，全靠这个把它挡在云端外面——名单下一次改了再过 7 天才挡住，以前是一改就挡住。要它马上打不开以后存的，给那几个账号换云端的密钥（`cca team browser-profile <Team> rotate-key <账号>`）。
  账本记着最近 200 次是什么时候换的（`replaced`），以前的账本里没有：从换上这一版网关以后头一次改名单算起。和客户端谁先更新都行。
- **浏览器的授权**（`POST /v1/browser/license`，上面「内核自己验授权」）：Team 的设备（`MemberSeat` + 设备自己的签名）带着 `pid`、配置的摘要来要；账号在账本的名册里就签（套餐到期、换小以后也是），不在回 402 `profile_limit`。
  签过的记在名册的 `configs`（只有摘要），随时再给；新的 30 天里有个数，多了回 402 `config_limit`：一个账号 10 份（`CONFIGS_PER_ACCOUNT`），整个 Team 一个名额 5 份（`CONFIGS_PER_SLOT`；启用着的账号比现在的名额多时照启用着的算：到期以后名额是免费版的 3 个，大的 Team 也要每个账号都拿得到第一份）。授权不过期，不数的话占一个名额就能要来无数份。请求里不带名册：大套餐的一个请求放不下。
- **安装包**（`POST /v1/kernel/resolve`）：Team 的设备（`MemberSeat` + 设备自己的签名）来要时，读桶里的 `latest/release-manifest.json`（兼容 `kernels/release.json`，内存里放 60 秒：发新内核只要往桶里传文件），给一个 5 分钟有效的直链；客户端下载后核对 SHA-256 和 `codesign`。到期了的也给（装的是同一个，开不开得了看名额）。
- **云端备份**（`/v1/vault/<tid>/<pid>/{put,get,versions}`）：端到端加密的 `CCAB`，密钥 `K_acct` 从 Team 的主密钥派生，只随 `doc.json` 发给拿到这个账号的设备（`browser_keys`），网关解不开。**免费版、到期了的存不了**（`vault_auth` 照账本算，回 402 `no_cloud`；cca 自己先看一眼，不用白打一次包：`cloud.rs` 的 `need_plan`，`browser_no_cloud`）。
  存的时候看名额、大小和份数（换小了也不删到比原来少，下一次存再慢慢减），**取回、列版本不看是哪一档、到没到期**：东西是用户自己的。各端照 `_gui state` 的 `browser.cloud`（`save` | `load` | null）给「存到云端」「从云端恢复…」；以前给免费版存过的，2026-12-20 以后也只能取回。
  自动同步用的两样（4.1.1 起，签名的请求里带着）：`"auto": true` 的同一台设备一天（UTC）只留最后一份；`"expect": 编号` 说它看到的最新一份是哪个（空的是还没有），已经不是了就不存，回 409 `moved`。同一个账号的目录一次只改一个（`vault_turn`）。`versions` 另给每份的 `auto`。
- **对象存储**：Cloudflare R2，纯 Rust 的 `rustls` + SigV4，不用 SDK。安装包在 `--r2-bucket`，云端备份在 `--vault-bucket`：**两个桶要分开**，后一个不开公开访问（没写、写成同一个时启动会说一句）；安装包的桶开着公开地址的话，直链的期限和名额就都没有意义。
- **两级凭证**：`PlanGrant`（`cca-commercial-grant-v1`）、`ProfileRoster`（`cca-commercial-roster-v1`）由网关的 `--signing-key` 签，`MemberSeat`（`cca-team-seat-v1`）由 Team 的根密钥或者管理员的签；签名的原文在各自的 `signing_bytes` / `payload_without_ns`，都能离线验。
  浏览器的授权（`cca-identity-license-v1`）也是网关的 `--signing-key` 签的。内核里钉着它的公钥：**换了这把钥匙，新的公钥要先进内核、再换网关**。
- **接口的回答**：`{"v": 1, …}` 或者 `{"error": 原因码, "message": 给人看的}`；原因码换成 cca 的在客户端的 `gateway_fault`（认得的自己说，带着数、日期的和不认得的照网关说的）。前面的反向代理没收下、请求还没到网关的（421）客户端自己再送，最多四次（`past_misdirected`）。签过名的请求只在 5 分钟里有效：那台电脑的时间差得更多的先回 403 `clock`，说清楚快了、慢了多少（不然看到的是「签名不对」）。`/v1/auth/start`、`/v1/auth/verify`（以前的邮箱验证码）回 410，说明里让人更新 cca。
- **来的是谁**（`--behind-proxy` 时，`caller.rs`）：按网络的限额（一天几个免费的 Team、付款页、问付款的结果、每秒几个请求）照它算。头谁都能写，只信反向代理自己加的那一项（`X-Forwarded-For` 最右边的）：是 Cloudflare 的地址才认它写的 `CF-Connecting-IP`，不是的就照那个地址算。
  所以绕过 CDN 直接连源站的人写什么头都换不了身份，不用靠防火墙只放行 CDN（同一台上常常还有别的服务）。Cloudflare 的网段写在程序里，它加了新的要跟着加；没加上时从那里来的人合用一份限额，不会连不上。
- **在线付款**（`/v1/billing/offers|checkout|order`，给了 `--stripe-key-file` 才有）、**网页**（`/`、`/terms`……，给了 `--site-file` 才有）：下面两节。

部署（每次都要维护者同意，docs/dev/team.md 那台服务器是另一回事）：
1. **先网关，再发客户端，要验授权的内核最后发**（网关不认 `/v1/browser/license`，或者用户的 cca 写不出授权，新内核都打不开；清单里记得写 `"license": 1`）。新的 cca 遇到没更新的网关开不了免费版（`/v1/team/activate` 是 404，会说「授权网关还没有更新」），激活码照常能用；以前的 cca 遇到新的网关开不了免费版（410，让它更新），别的照旧。
2. 换程序以前备份 `--data-dir`（账本）和 `--codes-file`。退回旧的程序时把 `commercial-state.json.v1` 换回来（换成新格式以后买的会丢）。
3. 启动命令：去掉 `--otp-log`（还认，没用了）；加 `--owner-pubkey`（没有就是关掉直签）、`--vault-bucket`（先把原来那个桶里 `vault/` 下面的都拷过去再换，不然以前的备份看不到；线上 2026-12-19 换成了单独的桶，那时还没有人存过备份）。
4. 起来以后看 `/v1/health`（换的那几秒是 5xx；没加第 5 条那个标签的，反向代理重新认到它以前是 404），再拿一个测试用的 Team 走一遍：开免费版（存云端应该是 402 `no_cloud`）、输一个测试的码、查、退款。
5. 网关的容器加上标签 `traefik.docker.allownonrunning=true`（Traefik 3.7 有）：容器停着、正在换的时候路由也留着。不加的话路由跟着容器一起没了：Traefik（`snicheck`）记着每条连接握手时用的是哪一套 TLS 选项，和路由要的不一样就回 421；网关重起的那几秒里，CDN 连上来的用的是默认的，路由写了别的（像 `modern@file`），回来以后就对不上，要等这些连接空闲 3 分钟断开才好。
   2026-12-19 线上碰到过：重起以后的几分钟里一成多的请求是 421，不停地去问反而让那几条连接一直断不了；加了标签以后重起两次，一次 421 都没有。路由不写 `tls.options` 也能避开，但是默认的那一套最低是 TLS 1.2，比 `modern` 松。客户端自己会再送（`past_misdirected`），4.1.0-beta.4 及以前的碰到就是失败。
6. 开通在线付款：先在自己的电脑上拿测试用的密钥起一个网关（`--stripe-test`）走一遍，再给线上的加 `--stripe-key-file`（600，正式的受限密钥）、`--site-file`、`--public-url`（付完回到它的 `/paid`）。容器里要有根证书（连 `api.stripe.com`），没有的话用 `--stripe-ca-cert` 给。
   反向代理别把带 IP 的访问日志写进文件：隐私政策里写着 IP 只放在内存里。它还要把连过来的地址加进 `X-Forwarded-For`（Traefik、Caddy 默认就加；上面「来的是谁」照它认）。
   在 Stripe 的后台只开通当场到账的付款方式（银行卡、支付宝、微信支付）：要过几天才到账的，天数从开付款页那天算起，到账时已经少了几天。

## 在线付款（网关 `server/commercial/pay.rs`，cca `cmd/team/commercial/pay.rs`，bash `team_upgrade` / `team_buy` / `team_pay`）
`cca team upgrade [Team] [--currency usd|cny] [--code]`，Mac App 里是 Team 卡片「更多」的「升级、续费…」；名额满了、到期了的也走到这里。维护者 2026-12-19 定的：香港的公司用 Stripe 收（Creem 点名不收指纹浏览器，Lemon Squeezy 停了），只卖一次性的。

- **价钱只写在网关里**（`OFFERS`：每一档 30 天、一年，美元、人民币各一个价）。cca 每次现问 `offers`，网页上的也照它填：改价钱只用重新部署网关。没开通的是空的（没更新的网关是 404，当成一样），那时 `cca team upgrade` 直接问激活码。
  两种钱都标，是因为香港的账号收美元时用不了微信支付。系统的地区是中国大陆的先按人民币标（`pay_currency`），清单里随时能换。
- **一次付清，到期不自动扣款**：香港的账号上支付宝、微信只能一次性付；也就没有「退订」这回事。正在用付费的只列续这一档的和更大的；更小的现在买了也用不上，不列。
- **走一遍**：`checkout`（Team 管理员的签名）→ 网关开一个付款页，一小时内有效，`metadata` 里记着 Team 的编号、哪一档、几天 → cca 用系统默认的浏览器打开（不是账号的浏览器），记进 Team 目录的 `order.json` → 每 3 秒（两分钟以后每 10 秒，十分钟以后每 30 秒）问一次 `order`，网关拿编号去问 Stripe → 付好了记进账本，回新的凭证，和兑换激活码一样换上。
  卡号、付款的是谁只在 Stripe 那一页上，cca 和网关都看不到。
- **关掉了、退出了也不丢**：`order.json` 里有等着的（最多 8 笔，付款页过期 14 天以后忘掉），`team_hook` 两分钟就在后台看一次（平时一小时），付好了当场换上；再运行 `cca team upgrade` 也先看它，付好了的不再问买什么，免得买两次。
- **没等到结果不说成没付**（不然会有人再付一次）：只有网关说「过期了」才说没有扣钱。连不上、网关忙、页上办完了钱还没到的，付款页过期两分钟以后不等了，说「没等到付款的结果，付过了的话别再付一次」（`pay_pending`），`order.json` 里留着，以后在后台接着问。
  404 也只有原因码是 `no_order` 的才算没有这一笔、忘掉它：网关正在换的时候，前面的代理回的也是 404。
- **不用 Stripe 的回调**（webhook）：少一个谁都能发的接口、少一把密钥、少一样要在它网页上配的。代替它的是后台那一趟（`pay_rounds`）：有人开过付款页以后的两个小时里，每 10 分钟列一遍最近两天付过的；每天一次、刚起来时列 400 天的。没人等着的补上，全额退了的、拒付的作废（只退一部分的照旧算数，拒付打赢了的又算回来），账本丢了照它重建。
- **谁都能现造一把 Team 的密钥，所以问 Stripe 的次数要管住**（它限着读的次数：30 天里平均每笔 500 次，最少每月一万次，用光了谁付的钱都看不到）：
  - 给 cca 的编号是付款页的编号后面接一截记号（`order_of`：网关的私钥对 Team、编号签的名的摘要），拿来问时先核对，不是这里给这个 Team 开的当场回 404 `no_order`，不去问。账本里已经记着的照账本答，也不问。
  - 单独去问的一共有个数（`Reads`）：攒得下 1000 次，10 分钟回一次，卖出一笔多给 200 次。用完了回 429 `busy`：cca 接着等，后台那一趟最多晚 10 分钟记上。加上后台那一趟，最坏的一个月也不到一万次。
  - 付款页：一个 Team 一下子最多 10 个、以后每 2 分钟一个；一个网络 20 个、每分钟一个。问结果：一个网络一下子最多 200 次、以后每分钟一次（一个人从开页等到过期，cca 一共问不到 200 次）。没登记过的 Team 算进 `--free-per-ip`。
- **退款**：在 Stripe 的后台点退款就行，不用动网关：一天以内账本里作废（刚有人开过付款页的话 10 分钟；想马上作废就重起网关，它一起来先从头对一遍），设备最多 7 天换回去。
- **密钥**（`--stripe-key-file`，只经文件，不进命令行、环境变量、日志）：用受限密钥（`rk_live_…`），只要 Checkout Sessions 写，PaymentIntents、Charges、Disputes 读。测试用的要写 `--stripe-test`，没写时不收：测试卡谁都能用。
- 原因码：网关的 `pay_off`、`bad_offer`、`no_order`、`pay_down` ↔ 客户端的 `gateway_fault`；`pay_closed`、`pay_refunded`、`pay_pending`、`pay_missing` 是客户端自己的（PROTOCOL 4.14）。
- **还没在真的 Stripe 上试过**：照 2026-12-19 的官方文档写的。开户以后先用测试模式走一遍，文档里没写明的：香港的账号银行卡收不收人民币、人民币最低收多少、列付款页时的先后。

## 网页（`server/commercial/site.rs`、`server/site/`）
网关自己给几页：`/`（套餐和价钱）、`/terms`、`/privacy`、`/refund`，各有 `/en` 开头的英文版；`/paid`、`/unpaid` 是付完回来的。收款平台审核要看卖什么、多少钱、谁在卖、怎么退。

- 公司的名字、地址、邮箱不进仓库：`--site-file` 的 JSON（`name`、`name_en`、`address`、`address_en`、`email`）。没给它就没有那几页，`/paid`、`/unpaid` 照有（开通了在线付款时）。
- 没有脚本、Cookie、统计、外面的字体，头里写死都不许（`default-src 'none'`）。浏览器的个数照 `PLANS` 画、价钱照 `OFFERS` 填，改了表不用改网页。
- 改了条款、隐私、退款的意思就改那一页开头的日期，中英文一起改。页上答应了的要做得到：7 天内全额退、2 个工作日内处理、写信来的 30 天内删掉那个 Team 的记录和云端备份、IP 不写进文件、停服提前 30 天说。
- 首页写着的入口（`cca team upgrade`、「更多」里的「升级、续费…」）↔ bash、`TeamsCard.swift`。
