# 辅助程序（cca-core，`cli/` 下的 Rust 程序）

`cca` 的 bash 负责编排（问问题、起 claude / codex / agy、和路由器说话），配置和账号表、共享链接、出口检测的解析、查用量、折合金额、设备统计……这些“算”的部分在辅助程序里：bash 里的 `py 子命令 参数…` 就是运行它。它原来是内嵌在 `cca` 里的 Python（`PY_SRC`，1.36 万行、149 个子命令），照原样移植成了 Rust：子命令、参数、标准输出、标准错误、退出码、写出来的文件都没变，所以 bash 那边一行调用都不用改。函数名也和原来的 Python 一样（`cmd_env`、`router_merge`、`cost_scan`……），别的文档里说“辅助程序的 `xxx`”，就在 `cli/src` 里按名字找：`grep -rn 'fn xxx' cli/src`。

换成原生程序图的是省：一次 `py` 调用从 45～78 毫秒（看用的是哪个 python3）、26～29 MB 内存降到约 3.5 毫秒、4 MB（一条 cca 命令要调十几二十次）；`cca` 启动时不再找 python3、不再把 60 万字的源码压缩打包；常驻的上报进程 31 MB → 5.7 MB。数字和量法在文末「量过的」。

## 文件在哪

| | |
|---|---|
| `cli/src/main.rs` | 入口：按第一个参数找子命令（`cmd::find`），没人接的错误说一句、退出码 1 |
| `cli/src/py/` | Python 兼容层：值（`obj::{V, Dict, List}`）、JSON、正则、文字、路径、文件、子进程、时间、摘要、属性列表、TOML、TLS、zlib、gzip……行为照 CPython（有当初从 CPython 3.14 取的对照数据：`cli/tests/vectors/*.json`，已经固定） |
| `cli/src/core/` | 地基：目录和常量（`base`）、三种工具（`tool`：原来的 `Tool` / `CodexTool` / `AgyTool`，`t()` 是当前工具）、账号表（`model`）、Team 的配置并进账号表（`policy`：名字是维护者的映射那时起的）、对账（`ctx`）、同步摘要（`sync`） |
| `cli/src/cmd/<模块>.rs` | 子命令，一个模块一份，每份末尾有自己的 `CMDS` 表（子命令名 → 函数、哪几种工具能用） |
| `cli/Cargo.toml`、`Cargo.lock` | 依赖是白名单（见下面「依赖」）；版本锁在 `Cargo.lock`，一律 `--locked` |
| `cli/.cargo/config.toml` | 从 macOS 交叉编译 Linux（musl 静态链接，用 Rust 自带的 rust-lld）；`cargo test` 起的进程里 `CCA_HOME` 指到不存在的目录 |
| `cli/src/cmd/pack.rs` | `cca-core pack`：把四种机器的辅助程序接到 `cca` 后面（发布、回归的 `mkver`、`tests/linux.sh` 用；原来是 `cli/pack.py`） |
| `cli/src/cmd/testflight.rs` | `cca-core testflight-key`、`testflight-status`、`testflight-finish`：iOS App 传 TestFlight 用的 App Store Connect 的 API（维护者发布时用，和 pack 一样 main 一开头就分出去；ios.md「TestFlight」）。令牌的签名和推送网关共用 `cli/src/server/jwt.rs` |
| `cli/PORTING.md` | Python → Rust 的对照表和容易错的地方（`cli/src/py/` 的语义拿不准时查它） |
| `cli/FINDINGS.md` | 移植时在原实现里发现的问题（照原样留着的）和有意不一样的地方 |
| `cli/PORTED_FROM` | 最后一个还内嵌着 Python 的提交：回归里「换代的更新」拿那个提交的 `cca` 当旧版本；要看原来的 Python 也从它取（`git show $(cat cli/PORTED_FROM):cca`） |

## cca 怎么找到它

`cca` 开头的 `helper_find`（在定义 `py` 之前）定出 `HELPER`：

- **发布的 cca**：`release.sh` 用 `cca-core pack`（这台机器的那一份辅助程序自己）把四种机器的那一份（gzip 再 base64，各自包在一个 `: <<'CCA-HELPER-END'` 里）接在文件最后、`exit` 的后面——bash 读到 `exit` 就不往下读，`bash -n` 也照样通过；`HELPER_SUMS="目标=SHA-256 …"` 记着各自的校验值（对原样的程序算的：gzip 是 `py/gzip.rs` 用 miniz_oxide 压的，字节和原来 Python 的 zlib 压的不一样，`gunzip` 照样解得开；同样的输入出同样的字节）。Linux 的那两段还有一个用处：Team 的同步服务器（`cca-core team-server`、`team-acme`）要传到 Linux 服务器上的程序就是它们，`cmd/hub/payload.rs` 从这个文件里原样取出来（`cca team deploy` 的安装脚本、`cca team hosted` 的部署文件；见 team.md「安装脚本」），所以这几段的格式变了它也要跟着改。第一次运行时把这台机器的那一份解到缓存目录的 `cca-helper/<SHA-256>`（`helper_unpack`：`sed` 切出来、`base64` 解码、`gunzip`，校验值对了、试着运行过才 `mv` 换上；目录 700、只认自己的、不是链接；顺手删掉 30 天前解出来的旧版本和没解完的临时文件）。以后每次只看一眼“文件在不在、是不是我的、不是空的”，**不为它起任何进程**。解好的那一份中途没了（macOS 会清临时目录里几天没碰过的文件，而一个会话可以开很多天）：`py` 每次调用前看一眼在不在（内建的判断），不在就再解一次；这一份 `cca` 已经被新版本换掉的（更新之前起的会话），从更新留下的上一个版本 `~/.cca/update/cca.prev` 里解。macOS 上解的时候用系统自带的 `/usr/bin/base64`、`/usr/bin/shasum`（PATH 里排在前面的可能是 Homebrew 的 GNU base64，不认 `-D`）缓存目录：macOS 是这个用户自己的临时目录（`/var/folders/…/T/`，`TMPDIR` 不是它时问 `getconf DARWIN_USER_TEMP_DIR`），Linux 是 `${XDG_CACHE_HOME:-~/.cache}`（不放 `XDG_RUNTIME_DIR`：那是内存盘，退出登录就清空）。缓存没了（系统清理、重启）下次运行自己再解，约 0.1 秒；`cca uninstall`（`cca restore`）最后把缓存目录里的 `cca-helper` 整个删掉（见 uninstall.md）
- **仓库里的 cca**（`HELPER_SUMS` 空着）：用 `cli/target/release/cca-core`，没有就说先 `cd cli && cargo build --release`。改了 Rust 要重新编才生效（`tests/regress.sh` 开头会编）
- `CCA_HELPER=路径`：只对仓库里的 `cca` 管用（指定用哪一份：回归的 TIMING、`release.sh` 跑回归时用）。发布的 `cca` 不认它：一个环境变量不能让它去运行别的程序
- 目标按 bash 的 `HOSTTYPE`、`OSTYPE` 定（不起 `uname`；`HOSTTYPE` 认不出来时才问 `uname -m`：32 位的 bash 跑在 64 位系统上）：`aarch64` / `x86_64` × `apple-darwin` / `unknown-linux-musl`。别的机器说没有这种机器用的辅助程序（`install.sh` 下载之前也查）
- 解的时候要 `sed`、`base64`、`gunzip`、`shasum`（Linux 上 `sha256sum`）：`base64` 是这次新加的依赖（`need_deps`、`install.sh` 一起查，`pkg_hint` 认 `coreutils`）；python3 不再需要

## 命令

```
cd cli
cargo build --release --locked        # cca（仓库里的）用的就是这一份
cargo test --locked                   # 单元测试（回归的 unit 一节也跑）
cargo fmt                             # 照 rustfmt.toml 排版（回归里有 cargo fmt --check；生成的数据表标着 #[rustfmt::skip]，不参与）
cargo clippy --workspace --all-targets -- -D warnings   # 连 tests/ 的 cca-tests（不带 --workspace 只查辅助程序：测试代码的警告会积下来）
bash ../tests/box.sh cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-musl -- -D warnings
                                      # Linux 那一半的代码（连测试）也要干净：在测试机上查（下面「测试机」），半分钟
. ./musl-env.sh                       # 在这台 Mac 上交叉编译 Linux 的两个目标之前（ring 里有 C 代码：指定编译器和归档工具；在 Linux 上什么都不做）
cargo clippy --workspace --all-targets --target x86_64-unknown-linux-musl -- -D warnings   # 测试机用不了时在这里查 Linux 那一半
cargo build --release --locked --target x86_64-unknown-linux-musl   # 交叉编译；四个目标先 rustup target add
```

## 每次都要守的

- **bash 和辅助程序之间的约定不能悄悄变。** 子命令的参数、stdout 的格式、退出码是 bash（和界面 App 的接口）依赖的：改一边要同时改另一边，照 `macos/PROTOCOL.md` 的规矩（只能加字段）。stdout 只输出数据，提示走 stderr；`CCA_RO=1` 时不写文件、不往 stderr 说（`core::base::RO`、`notice`）
- **每次 `py` 都是一个新进程**，一条命令起十几二十次：启动要一直很轻（现在 2200 万条指令、2.5 MB，空的 Rust 程序是 1500 万条）。别在启动的路上加东西：系统框架不要写成 `#[link]`（`dock.rs` 的 CoreFoundation 是用到时才 `dlopen` 的——写成 `#[link]` 时每条子命令都多 1200 万条指令、3.6 MB）；正则用 `re!(…)`（用到才编译）；只有一条子命令用的表、文件别在 `main` 里读
- **外部命令照旧按名字起**（`curl`、`ssh`、`security`、`ps`、`ssh-keygen`、`scutil`、`osascript`……，参数顺序别动）：回归把它们换成 PATH 上的假命令并核对收到的参数。探针、控制接口的 curl 第一个参数是 `-q`，路由写明（`leak_curl_argv` 有测试）
- **起子进程别让标准库 fork**：一律经 `py::proc::Cmd`（自己用 `std::process::Command` 的，起之前调 `proc::cloexec_inherited()`），不要 `pre_exec`。子进程里要做事时标准库只能 fork，而 macOS 上多线程的进程 fork 的那一刻别的线程正在做 libSystem 只做一次的初始化（`getaddrinfo` 第一次用到 libnotify）的话，子进程在 fork 自己的收尾里就被杀掉（SIGKILL，`~/Library/Logs/DiagnosticReports/cca-core-*.ips` 里是 `crashed on child side of fork pre-exec`）：泄露检测的 STUN 线程查地址时别的线程起 curl，偶尔就少一个请求（3.6.2 以前回归的 3d 常挂在这上面）。所以 bash 交过来的 3、9 号在父进程里标成 exec 时关掉（`cloexec_inherited`），给了新环境的命令照新环境的 PATH 先找好路径（`resolve`），标准库就用 posix_spawn；只有 stderr 并进 stdout、新会话（托管内核的 `keep.rs`、远程会话起转接进程的 `remote/host.rs` 也是）、伪终端（`remote/pty.rs`）这几种还要 fork
- **子进程的时限**（`Cmd::timeout`）不算电脑睡着的那一段（`py::time::awake`），到了直接 SIGKILL。停在半路会留下锁文件的（git 的 `index.lock`）加 `.gently(秒)`：先 SIGTERM，等它自己收场
- **密钥不进命令行和环境变量**：经 stdin 交给 `security -i`、经 600 的文件。日志、出错的说明里也不带
- **不碰真的 `~/.cca`**：单元测试自己建临时目录、把路径当参数传（`cargo test` 起的进程 `CCA_HOME` 指到不存在的目录）；钥匙串在测试里只走 `secrets::testing::set_security` 装的假的
- **值的语义照 Python**（字典记着键的先后、`True == 1`、`x or 默认值`、按字符不按字节、两种取整……）：`cli/PORTING.md` 的对照表和「容易错的地方」。输出要逐字节稳定的地方（JSON、摘要的输入、给路由器的账号表）尤其要照它
- **在用着的连接上设时限，EINVAL 不算错**：macOS 上对面关了（Unix 套接字）、重置了（TCP）以后，setsockopt（`set_read_timeout` 这些）一律回 EINVAL；这时直接读写不会卡住，读的先交出缓冲里剩下的、再是 EOF，写的是 EPIPE。每次读写前设时限的，EINVAL 照常往下读写（`mail/route.rs` 的 `set_timeouts`、`server/gateway/h2.rs` 的 `arm`），不然报的是 Invalid argument，对面回完就关的那一份也读不到（推送网关的 `broken_peers` 以前看先后偶尔不过就是它）。只认系统给的 EINVAL（`raw_os_error`），时长是 0 这种 Rust 自己拦下的照旧是错。Linux 上这一步照样成
- **文件锁放手时明说解锁**（`flock(…, LOCK_UN)`），不只关掉描述符：flock 的锁跟着打开的文件走，别的线程这时起子进程，fork 出来、还没 exec 的那一个手里有同一份描述符，只关的话锁要等它 exec 了才放开，这一阵同一个进程不等着再拿（`LOCK_NB`）就是「正忙」。`clients.rs` 的 `ClientUpdateLock`、`cost.rs` 的 `CostLock` 都是这样改过来的（`cost` 的 `lock_waits_then_gives_up` 在测试机上二十遍里有两遍就这样没过；它现在留着同一份描述符放一次，必现）。等着拿的（不带 `LOCK_NB`）只是多等一会儿
- **信号**：处理函数只置一个标记，会阻塞的地方（`signal::sleep`、等子进程、kqueue）醒来以后 `signal::check()?`；常驻的进程（上报、托管内核、盯邮箱）靠它收场
- **依赖是白名单**（下面）。`unsafe` 只在和系统打交道的地方（`libc`、`dlopen`），每一处写 `// SAFETY:`

## 依赖

只用这几个常见的纯 Rust 库，加新的之前先问维护者：`libc`、`regex`（关掉了用不着的特性）、`sha1`、`sha2`、`miniz_oxide`（zlib、gzip：折合金额和别的设备交换的那一份是压缩的，发布的 `cca` 后面接着的辅助程序是 gzip 压过的）、`unicode-normalization`、`ruzstd`（zstd，只解压，关掉默认特性、不带别的库：Codex 把 7 天前的会话记录压成 `.jsonl.zst`，折合金额要读，cost.md；2026-11-29 维护者同意加的）；`rustls` + `ring`（TLS 和签名，四种机器的构建都带：Team 的同步服务器、证书助手跑在 Linux 上，要 TLS、验设备的签名、给证书机构的请求签名；邮箱助手连 Gmail 的 IMAP 只在 macOS 上有，证书照系统的 `/etc/ssl/cert.pem` 验。ring 里有 C 和汇编：从 macOS 交叉编译 Linux 的两个目标前先 source `cli/musl-env.sh`）。HTTP 一律经 `curl`（和原来一样），不带 HTTP 库。JSON、属性列表、TOML、YAML 的一小部分、base64、URL、IP 地址都是 `cli/src/py/` 里自己照 CPython 写的（有对照数据）。

发布的四份辅助程序（2026-11-25，Team 的同步服务器和证书助手编进去以后）：`aarch64-apple-darwin` 6.4 MB、`x86_64-apple-darwin` 7.6 MB、`x86_64-unknown-linux-musl` 8.5 MB、`aarch64-unknown-linux-musl` 6.8 MB（`opt-level = 2`、整体 LTO、`panic = "abort"`、去掉符号；四份都带 TLS）；接上以后发布的 `cca` 约 20 MB（内嵌 Python 的时候 0.9 MB），Team 的同步服务器的安装脚本约 10 MB（带着 Linux 的那两份），大小由 `release.sh` 打出来。服务端编进去之前是 4.7、5.6、5.3、4.1 MB，`cca` 约 13 MB。试过的减小体积的办法（没采用，要先整套验证）：依赖库按体积优化（`[profile.release.package.<库>] opt-level = "s"`）再去掉 `regex` 的 `perf` 特性，一份少 11%（4680 → 4179 KB），一次调用的用时没有变化；连自己的代码也按体积优化是少 24%。`release.sh` 编的时候带 `--remap-path-prefix`，程序里不留编译机器的路径。

## 测试

- `cargo test`：兼容层对着 CPython 的对照数据（`tests/vectors/`）、各模块的内部函数（从外面运行辅助程序查不到的都在这里）
- 单元测试里当前工具（`t()`）是一个线程一个（`core/tool.rs` 的 `current`；发布的程序里整个进程一个）：`cargo test` 把各个用例放在同一个进程的不同线程里同时跑，共用一个的话，一个用例 `Using::tool` 换了工具，别的用例那一会儿读到的也是它；两个用例的 `Using` 交错着放开，换回去的还是别人换上的那个。2026-12-29 以前就是共用的：`cost::agy` 的 `clobbered_logs_lose_ids_but_never_invent_one` 在测试机上十遍里有三遍这样没过（写下又读回当前工具的那一会儿别的用例换了一下）。`tool.rs` 的 `tests_running_side_by_side_keep_their_own_tool` 守着（几个线程一直在换，这个线程读到的只是自己换的）。所以用例另起的线程读到的是没选过的（claude），不是起它的那个线程换上的：线程里要用当前工具的，在线程里自己 `Using::tool`（那时在 macOS、Linux 上各查过一遍，现有的单元测试里没有哪个另起的线程读它）。`Using` 不能送到别的线程（在哪个线程换的就在哪个线程换回来）
- `tests/*.rs`（测试程序 `suite` 的各个模块，回归的 unit 一节收它们的结果）：把辅助程序当黑盒跑（`kit::harness` 的 `helper` 给出它在哪：`CCA_HELPER`，没有就是 `cli/target/release/cca-core`）。临时 HOME、PATH 上放假命令；单独跑之前先 `cargo build --release`，再 `cargo test --profile kit -p cca-tests --test suite -- 模块名`（见 tests/CLAUDE.md）
- `tests/regress.sh`：整条 `cca` 命令的行为。开头先编辅助程序；10g 里测“怎么找到辅助程序”（没编出来、`CCA_HELPER`、第一次解出来、不再解、清旧的、文件不完整、校验值不对、缓存目录是链接、没有这种机器的、缺 `base64`、两个同时第一次运行）；`mkver` 做的假发布版像真的一样接着辅助程序
- 移植时用过的对拍（原来的 Python 和 cca-core 在同一份沙箱上各跑一遍、逐字节比）和从原来的 Python 生成对照数据的脚本已经删了：以后的开发直接照 Rust 来，行为用 `cargo test`、`tests/*.rs`、回归测。`cli/tests/vectors/` 里从原来的 Python 取的那几份（`src_*.json`、`usage.json`、`corenet.json`、`clients.json`、`mail.json`）成了固定的数据，有意改了行为就直接改它们或者改测试；只照 CPython 标准库生成的表（`cli/src/py/uni_tables.rs`、`xml_tables.rs`、`zip_cp437.rs`、`cmd/mail/html5.rs`、`cmd/clients/casefold_table.rs`）和对照数据（`cli/tests/vectors/` 里其余的几份）也固定了：生成它们的脚本（`cli/tools/gen_*.py`）跟着仓库里别的 Python 一起删了，要看去 git 历史里翻。兼容层的行为以这些数据为准，不再跟着 CPython 的新版本走
- Linux：`tests/linux.sh` 用 musl 的那一份（`--docker` 时在宿主机上先交叉编译；见 `docs/dev/linux.md`）

## 测试机

能在测试机上做的编译、测试默认都放过去，这台 Mac 只做非它不可的（维护者 2026-12-21 定的：迭代快是第一位）：回归里 suite 的那一半、clippy 的 Linux 那一半。经 `tests/box.sh`；测试机和 Android 的是同一台（android.md）。

- 配置：环境变量或者主检出根目录 `.env` 里的 `CCA_BOX=用户@地址`（没写用 `CCA_ANDROID_BOX`）、`CCA_BOX_SSH_KEY`（没写用 `CCA_ANDROID_SSH_KEY`，再没有照 ssh 自己的配置）。`.env` 只取这几行的值，不当脚本执行；仓库里不写真的地址
- 那头只动这几样：Docker 的镜像 `cca-regress:<摘要>`（`tests/box/Dockerfile`：Rust 照 `cli/rust-toolchain.toml`，加上 cca 在 Linux 上要的命令和用例要的 ruby、tzdata、tzdata-legacy（旧的时区名）、lsof、en_US.UTF-8；两份改了哪个都重建，旧的删掉），目录 `/srv/cca-regress/<检出路径的摘要>/`（源码 `src`、结果 `out`），卷 `cca-regress-target-<摘要>`（编出来的，接着用）、`cca-regress-cargo`（下载的依赖，各份检出共用）。`bash tests/box.sh status` 看、`clean` 全删
- 一次一个 ssh：`git ls-files -co --exclude-standard` 列的打成 tar 送过去（改动时间照原样，cargo 照它认哪些没变），同一份检出同时只跑一个（`flock`，最多等一刻钟）。容器里是普通用户（uid 1000：用例查权限）、最多 48 个核、64 GB，`/tmp` 是内存盘。`--profile kit` 不带调试信息（`CARGO_PROFILE_KIT_DEBUG=0`：带着时 Linux 的辅助程序 87 MB，hub_deploy 打进安装脚本以后超过 64 MiB，解不开）
- 回归（`tests/tool/regress/mod.rs`）：suite 里 `--list --needs` 不带一栏的用例交给它，照 `regress.times` 排成几份（一份一行：名字、模块、用例），那头 `xargs -P 32`（`CCA_BOX_JOBS`）同时跑，一份的结果、记录照这台 Mac 上的样子拿回来，unit 一节照旧一个模块一行。它不占这台 Mac 的位置；它跑的时候同名的几份在这台 Mac 上候着：测试机没跑成（连不上、ssh 断了、那头出错）就改在这里跑（多等一会儿，不算没过）；Linux 上编不出来算一条没过（Linux 那一半的代码有问题），那几份也改在这里跑
- 不交给它：`CCA_REGRESS_BOX=off`（`0`、`no`、`false` 一样）、指了 `CCA_HELPER`（release.sh：要测的是要发布的那一份辅助程序，测试机上编的不是它）、`--record`（记的是这台 Mac 上另编的那一份）、开头的 `box.sh check` 连不上（5 秒）或者那头没有 docker、rsync、flock
- 只在 macOS 上对的用例写 `.needs(&[Need::MacOs])`：假的 `ps`（`kit::fleet`：Linux 上辅助程序读 /proc，不问 ps）、钥匙串、账号浏览器（`_gui state` 的 browser 只在 macOS 上有）、邮箱助手。新写的用例默认会到 Linux 上跑。`cli/src` 里的单元测试在 Linux 上也全过（`box.sh cargo test --locked --target x86_64-unknown-linux-musl -p cca-core --bins`，2026-12-21 起）：Linux 上编得过、只是只在 macOS 上成立的写 `#[cfg_attr(not(target_os = "macos"), ignore = "为什么")]`（桌面 App 的更新这些；用的辅助函数照旧编，不会变成没用到的代码），用到只在 macOS 上有的函数、编不过的才写 `#[cfg(target_os = "macos")]`；跟系统的设置、C 库有关的照这台机器的来比，别写死 Mac 上的：套接字的缓冲区（测试机默认 128 MiB，等写满的先设小）、errno 的说法（musl 和 macOS、glibc 不一样）、链接的权限（Linux 上总是 777）、时区库里的旧名字
- 时限：容器里的（suite、cargo 两样）最多跑 `CCA_BOX_TIMEOUT` 秒（默认 600，0 是不限；比等锁的一刻钟短，卡住的那一次停了，排着的还等得到），到了容器里的 `timeout` 给那一组进程先 TERM、30 秒后 KILL，退出码 124（KILL 的是 137），box.sh 说一句。这台 Mac 这一头没了（ssh 断了、box.sh 被停了，回归到了自己的时限也这样停它），那头看着 sshd 的会话的那个进程 5 秒内停掉容器（`guarded`）：以前这样留下的容器没人收结果，还一直占着这份检出的锁（2026-12-21 一个在 Linux 上永远等不到的用例占了两个钟头）。Rust 的测试本身没有时限，只说一句跑了 60 秒以上；等的东西给个上限，坏了是一个用例没过，不是整个 cargo test 卡住
- `bash tests/box.sh cargo 参数…`：在容器里的 `cli/` 下运行 cargo，输出照原样、退出码是 cargo 的。Linux 那一半的 clippy 就这样查（`CC_x86_64_unknown_linux_musl`、`AR_…` 指到容器里的 gcc、ar：只查代码、不链接）；`cargo test --locked` 看单元测试在 Linux 上过不过也行
- 量过的（2026-12-21，测试机 64 核）：头一次建镜像几分钟、从头编 64 秒；改一点以后整套 suite 的那一半 60～130 秒（最长的那一份定），挑几个模块约 10 秒；clippy 的 Linux 那一半从头 36 秒、改一点以后几秒

## 在这台 Mac 上：限制资源占用

macOS 本机上的测试、编译不把核占满（维护者 2026-12-30 定的：这台 Mac 上同时开着好几个会话，人也在用；以前回归默认把核全用上，几个会话一起跑时 12 核的机器负载到过 15）。能放到测试机的照旧放过去（上一节），非这台 Mac 不可的照下面几条：

- 同时跑几样只问 `tests/jobs.sh`：`JOBS=N` 给了就是它；没给时 macOS 上是核数的三分之一（至少 2，12 核的是 4），别的系统是核数。`tests/regress.sh`（`cca-test regress` 排队的 `JOBS`，开头和各样里 cargo 的 `CARGO_BUILD_JOBS`）、`macos/test.sh`（`swiftc -j`）、`ios/test.sh`（`xcodebuild -jobs`）都问它，在这台 Mac 上交叉编译 Linux 那一份的两处（`android/box.sh e2e`、`tests/linux.sh`，都是 `CARGO_BUILD_JOBS`）也是；`macos/build.sh` 同时最多编两个架构，本来就不超过。新写的在 macOS 上跑的测试、编译脚本也问它，别自己取核数（回归第 11 节查）
- release.sh 跑的回归和 `macos/test.sh` 也照它（赶时间的那一次 `JOBS=12 ./release.sh`）；它自己编四个目标的那一条 cargo、`ios/testflight.sh` 的归档是发布要的编译，没限
- 直接跑 cargo 的自己带上（cargo 的配置分不了系统，写进 `.cargo/config.toml` 的话测试机也照它）：`cargo build -j "$(bash ../tests/jobs.sh)" …`，或者在这个 shell 里先 `export CARGO_BUILD_JOBS=$(bash ../tests/jobs.sh)`；单元测试同时跑几个是 `-- --test-threads N`，suite 同时跑几个模块是 `--jobs N`（默认 4）
- 量过的（2026-12-30，12 核的那台，别的程序同时占着三四个核）：默认 4 路的全量回归 537～571 秒（suite 里不要 macOS 的 65 份在测试机上），整棵进程树的 CPU 时间加起来 1330 秒，平均占 2.5 个核；照各样记着的秒数排，12 路是 190 秒上下。全在这台 Mac 上跑的（release.sh 那样）照记着的秒数排是 4 路 15 分钟、12 路 5 分钟：发布一次多 10 分钟左右（没实测）。`--record` 4 路 1110 秒。`macos/test.sh` 编好以后跑一遍 66 秒，`macos/build.sh --debug` 353 秒（只占一个核），`ios/test.sh --build` 180 秒
- 重的（发布版的编译、回归、`macos/test.sh`、`ios/test.sh`）一次只跑一样；别的会话正在跑时（会话开始时 `tree-status.sh` 说的，或者看 `ps`、`uptime`）能等就等
- 不靠调低优先级来限：`nice` 在 macOS 上不改调度优先级（`ps` 里 PRI 还是 31）；`taskpolicy -c utility`（PRI 20）、`-b`（PRI 4，只用能效核）改得了，可是测试在那样的优先级下不准（`macos/test.sh` 有两个用例总是不过，看时间的用例会超时），所以测试只限同时跑几样、优先级照常。只是编译的那一步可以放在 `taskpolicy -c utility` 下面
- 模拟器开着要占几 GB 内存：用到才开，用完就关（`ios/test.sh` 自己关）

## 量过的

同一台 Mac（Apple 芯片），各自热身以后取平均；原来的 Python 照 `cca` 的办法起（编译缓存在、用真正的 python3）。整条 `cca` 命令的那几行是在回归的沙箱里量的（装好了、有账号、路由器同步过；claude、curl、ssh 这些都是假的，两边一样，所以剩下的时间里有一截是假命令自己的）：CPU 连子进程一起算。换完以后一条命令的时间大头在 bash 自己身上（解析 6800 行、`locale charmap`、`getconf`、几十个小的外部命令），那是下一步的事。

| | 原来（Python） | 现在（Rust） |
|---|---|---|
| 一次 `py` 调用（`py email '别名(邮箱)'`，最小的一条） | Homebrew 的 python 3.14：45 毫秒（CPU 42 毫秒），29 MB，4.8 亿条指令；命令行工具带的 3.9：78 毫秒（CPU 74 毫秒），26 MB，8.8 亿条 | 3.5 毫秒（CPU 2.4 毫秒），4.0 MB（实占 2.2 MB），2600 万条；不认识的子命令（只有启动）2200 万条、2.4 MB |
| `cca version`（量的是 cca 自己的启动） | 179 毫秒 | 37 毫秒 |
| `cca ls` | 537 毫秒（CPU 524） | 102 毫秒（CPU 87） |
| `cca _gui hello` / `cca _gui state` | 230 / 302 毫秒 | 85 / 87 毫秒 |
| `cca _gui live` | 714 毫秒（CPU 667） | 389 毫秒（CPU 339） |
| `cca usage --json` | 1229 毫秒（CPU 1166） | 462 毫秒（CPU 411） |
| 启动一个账号（`cca @alice`：到 claude 起来，再到它退出后收尾） | 3.25 秒（CPU 2.10 秒） | 1.69 秒（CPU 0.52 秒） |
| 上报进程（`cca _presence-agent`，常驻） | 31.0 MB（实占 21 MB），到第一次上报 CPU 140 毫秒 | 5.7 MB（实占 3.5 MB），65 毫秒 |
| 折合金额第一次全读（10 万条回复、416 MB 会话记录） | CPU 1.46 秒，52 MB | CPU 0.69 秒，11 MB |
| 折合金额之后没有新增时 | 0.15 秒，60 MB | 0.03 秒，13 MB |

折合金额的去重表（`scan.json` 的 `seen`，35 天里每条回复一项）在内存里是 16 个字节一项的紧凑表（`cost.rs` 的 `Seen`），直接从文件读、直接写回去，写出来的文件和原来逐字节一样。
