# 测试（tests/）

回归（`tests/regress.sh`）和 Linux 测试（`tests/linux.sh`）的通用写法。某一块的测试怎么写（假命令怎么扮演、在回归的哪一节）在 `docs/dev/` 对应那一份的「测试」；界面 App 接口的测试（10g、提问会话）在 `docs/dev/gui-contract.md`。

## 命令
- `bash tests/regress.sh` — 全流程回归，约 12 分钟（含 App 的契约测试），放到后台跑；只在 macOS 上跑（BSD sed、/bin/dash、ruby），全用假的路由器 / claude / curl / ssh / GitHub，不联网、不碰真实 `~/.cca`。开头先编辅助程序（`CCA_HELPER=路径` 时不编、整套用那一份），unit 一节（最后）收 `cargo test` 和 suite 各模块的结果，再跑 `tests/path_unhint.sh`。开关：`KEEP=1` 留下沙箱（`py.count` 记着每次 py 的子命令）；`DEBUG_OUT=1` 失败的用例附上 `$out` 的最后几行；`TIMING=文件` 每个用例记一行（耗时、行号、起了几次辅助程序、sleep 了几秒）
- `bash tests/linux.sh [--docker [镜像…]]` — Linux 上的测试，测什么见 docs/dev/linux.md「测试」。要联网；在别人的机器上跑 `--docker` 前后比一比 `docker images`，删掉拉下来的镜像；端口池固定从 7901 起，被占用时不跑。不用 python3（只有「cca 不用 python3」那一条在 PATH 里藏起它）；测试程序有 cargo 时自己编，没有时用 `CCA_TEST_BIN`、`CCA_SUITE_BIN`、`CCA_HELPER` 指的或者 `cli/target/<目标>/kit/` 下编好的。suite 不认识的模块（名字写错了，或者 suite 比脚本旧）、一个用例都没跑都算失败，不算跳过
- `cd cli && cargo test --profile kit -p cca-tests --test suite -- web_relay` — 远程会话的网页端（先 `cargo build --release`）：浏览器那一份（`server/web/core.js`，经 `tests/web_client.mjs`）要 Node 22 以上，真的页面（`tests/web_page.mjs`）还要 Chrome（`CCA_CHROME` 换路径，`CCA_WEB_SHOTS=目录` 留下截图）；没有时那几个用例自己跳过、回归照样过，但那一半这次就是没测。`cd cli && cargo run --profile kit -p cca-tests --bin cca-test -- web-demo` 在本机跑起来看。见 docs/dev/remote.md「网页端」
- `cd cli && cargo test --profile kit -p cca-tests --test suite -- ios_kit` — iOS 的协议核心（`ios/CcaRemoteKit`）：swiftc 编成 macOS 上的程序，和 `kit::spec` 对照、和真的服务器和 cca 端到端（手机那一头是 `ios/tools/ccaguest`）；没有 swiftc 时跳过。`CCA_IOS_SIM=1` 另在模拟器里开真的 App（要 Xcode，先 `bash ios/test.sh`）。见 docs/dev/ios.md
- `bash android/box.sh e2e` — Android 的协议核心（`android/kit`）：suite 的 `android_kit` 在测试机的 Docker 里跑，手机那一头是 `android/guest` 编出的 `ccaguest`（用例在 `tests/kit/phone.rs`，和 `ios_kit` 共用），另在模拟器里开真的 App（`in_the_emulator`）；这台 Mac 上的 `android_kit` 只跑静态的几个，端到端的没有 `CCA_ANDROID_GUEST` 时跳过。见 docs/dev/android.md「测试」

## 分节续跑、跳过几节
- `CKPT=目录 bash tests/regress.sh` 先全量跑一次、在每节开头存快照（沙箱 tar + 跨节的变量和函数）；之后 `CKPT=目录 FROM=10h`（从这一节跑到结尾）或 `CKPT=目录 ONLY="10h 11b4"`（只跑这几节，约 1-2 分钟）。每节包在 `if sect 节名; then … fi` 里，不带这几个变量时逐字跑全量；发版、提交前照样跑全量
- 坑：① 沙箱固定在 `$TMPDIR/cca-ckpt.sandbox`，一次只能跑一个（`$T.lock`；共用沙箱并发会互删、报 getcwd 错），快照目录约 600 MB。② bash 3.2 没有 `declare -g`：变量去掉 `declare` 前缀存成普通赋值（`_ckpt_restore` 在函数里 source，`declare --` 会变成局部、跨节的 `$VS` / `$GF` 全丢），不带名字的 `declare -p` 也没有前缀，要按名字一个个存。③ 改了定义跨节函数（`node_rn` 这类）、设跨节变量的早节之后要重建快照（再 `CKPT=目录` 全量跑一次；`FROM` / `ONLY` 不重建）。④ 11b「发布版安装」之后 `$H/.local/bin/cca` 是建快照时 mkver 出来的拷贝：改了 cca 或者辅助程序以后，`ONLY=` 跑 11b 及以后测的还是旧代码，用 `FROM=11b`（约 6 分钟）或者全量。⑤ 快照可以几个 worktree 共用（`$CKPT/repo` 记着建快照的检出，`_ckpt_restore` 把链接、路径换成当前这一份的），跨节的函数还是快照里的。快照不含后台进程
- `SKIP=unit bash tests/regress.sh`：开发时不跑别的节不靠的那几节（`sect` 对它们返回假；unit 带上时后台那一路也不起）。10g 跳不得：10h 的契约测试读它存下的 `$GF`，11b3c 用它定义的 `waitmark`、`marks`；发版、提交前的那一遍不带

## 测试程序
- `cca-test`（tests/ 是 Rust 包 `cca-tests`：支持库 `kit/`、小工具 `tool/`、测试程序 `suite.rs`，和辅助程序同一个 workspace，`cd cli && cargo build --profile kit -p cca-tests`）：回归开头编（`CCA_TEST_BIN=路径` 时不编），regress.sh 里是 `"$TESTBIN"`，沙箱里的假命令经 `"$CCA_T/cca-test"` 找它。setup.sh 写的假 claude / codex / agy 是 shell 脚本，要算的交给它的角色（`tests/tool/fake/`，一个假命令一个文件）；一直开着的那几个用 `exec -a "$CCA_T/fake_oauth"` 这样起，回归按名字 `pgrep -f` / `pkill -f`。它遇到不认识的写法退出码是 2，并在 `$CCA_TEST_TRAP`（`$T.trap`）记一行，回归最后一条用例查它是空的
- 把 cca、辅助程序当黑盒的测试是 `tests/<模块>.rs`，合成一个程序 `suite`（`tests/suite.rs` 列着模块；运行器 `kit::harness`，写法和开关见 `tests/kit/harness.rs` 开头）。单独跑：`cd cli && cargo test --profile kit -p cca-tests --test suite -- 模块名`（先 `cargo build --release`；名字写错、什么都没选中是退出码 2，所以按名字跑 tests/ 自己的单元测试时带 `--lib --bins`）。回归开头整个放到后台跑（`$SUITEBIN`，`CCA_SUITE_BIN=路径` 时不编，跑完接着 `cargo test`、`cargo fmt --all --check`），unit 一节等它、一个模块一行（`suite_ok`、`cargo_ok`）。`suite_ok` 和 linux.sh 的 `suite_run` 是一个标准：这个模块是 pass、通过数大于 0、失败数是 0（全跳过的不算过）。`tests/suite.rs` 加了模块，unit 一节也加一条 `suite_ok`（漏了有用例说）。结果在沙箱旁边的 `<沙箱>.unit/`（`results.tsv`、`logs/`；`KEEP=1` 时留着）

## 写法
- 交互流程：`CCA_TTY="$(ans 答案1 答案2 …)"`，一行一个答案。测 `read -t` 超时：答案文件只测得到读到头，超时要用一直开着、没有内容的管道当 `CCA_TTY`
- 真终端里的提问（不设 `CCA_TTY`）：`{ printf 答案; 等完成标记; } | script -q 日志 env -i … bash -c 'cca …; touch 完成标记'`，左边一直开着到命令跑完（macOS 的 script 读到 EOF 会先送一个 ^D，打乱输入），见 regress.sh 10a；方向键菜单和 readline 输入也在真 pty 里测（`script -q 日志 bash 驱动脚本`，配合定时输入）
- 别让用例干等：`run` 带着 `CCA_RETRY_WAIT=0`，假 ssh 的 `CCA_WAIT=2`；等不到才判失败的用例把等待调短（`CCA_APP_WAIT=1`），等后台任务就等它写下的结果（`wait_log`），不要等满超时。3c 查完启动器图标后 `touch "$T/fake_icons"`：以后的启动器图标用假的 osascript（badge.js）、sips、iconutil（真画一个将近 1 秒）
- 假 `ssh` 像真的一样把 stdin 读走（只读普通文件，也就是 bash 3.2 的 here-string）：循环里调 ssh 吞掉后面输入的问题测得出来。假的路由器控制接口要密钥 `test-secret`（uci 的 `dashboard_password` 也是它），不对回 401
- 不看 `HOME` 的系统命令要放假的：假 `defaults` 只在 `$T/defaults.log` 记一笔、读什么都说没有（真的经系统的设置进程读写这台 Mac 上真的 `~/Library/Preferences`，`cca gui remove`、`cca restore` 每跑一次就把真的 App 设置删一次）；cca 新用到这类命令先在 `tests/setup.sh` 放一个假的。缓存目录同理：`run` 不带 `TMPDIR`，会整个删掉缓存目录的用例带 `TMPDIR=<临时目录下单独的一个>`（docs/dev/uninstall.md）
- 假 `python3`（`$T/bin/python3`，`python` 也是它）在 `$T/python3.log` 记下谁调了它、像没装一样退出 127，最后一条用例查它是空的；只有 11b 的「换代的更新」带 `CCA_PY_REAL=1` 用真的。仓库里的文件由 `cca-test lint nopython` 查（`tests/tool/lint.rs`）
- 不经 `run`、自己拼 `env -i` 运行 cca 的地方（真终端的、另一个 HOME 的 `r3` / `r4` / `rs`）带上 `CCA_HELPER="$HELPERWRAP"`：不然用的是 `cli/target/release` 那一份，`release.sh` 跑回归时测的就不是要发布的那一份（有 lint 守着）。要运行它的（直接 `run`、写进包一层的小脚本里 `exec`）写 `${HELPERWRAP:-$HELPER_BIN}`：没设 `CCA_HELPER` 时它是空的，cca 会自己找，`exec ""` 是 127
- 测试辅助脚本只用沙箱里的路径，不靠 `$HOME`（在 `run` 外面直接调用时 `$HOME` 是真的主目录）
- 菜单行很宽：看行尾的内容用 `run COLUMNS=160 …`（`tput cols` 认 `COLUMNS`）
- 会长的东西别整份写死（不然每加一个字段、一栏、一级都要跟着改一遍）：给 App 的接口对象（只加字段）只比写出来的那几项（回归的 `jok` 里是 `has(对象, {…})`，Rust 里是 `kit::check::assert_has`）；一行几栏的输出比前几栏（`kit::check::first_cols`）；版本号、级别在单元测试里照产品的常量算，黑盒的用测试自己定的数。「就这几项、不能多」本身要测的才整份比（第三方 API 账号的 `api` 绝不带 key）
- 断言（`ok` 的第二个参数是 `eval` 的）里别写 `"$(函数 "{\"…\"}")"`：bash 3.2 会把双引号里命令替换中的转义引号拆碎（`[` 报 too many arguments，看不出为什么）。期望值先在断言外面算好放进变量（11b2c 的 `ckw`）；`"$(函数 "$变量")"` 没问题
