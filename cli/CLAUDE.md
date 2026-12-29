# 辅助程序（cli/）

先读 `docs/dev/rust.md`：cca 怎么找到它、怎么编和测、要守的规矩、依赖、量过的数。

- 启动的路上不加东西（每次 `py` 都是一个新进程，一条命令起十几二十次）：系统框架用到时才 `dlopen`（写成 `#[link]` 的话每条子命令都要先载入它），正则用 `re!`（用到才编译），只有一条子命令用的东西别在 `main` 里做
- 这台 Mac 上直接跑 cargo 带上 `-j "$(bash ../tests/jobs.sh)"`（或者先 `export CARGO_BUILD_JOBS=…`）：macOS 本机上的编译、测试不把核占满，回归和 App 的脚本自己照它（docs/dev/rust.md「在这台 Mac 上」）
- 起外部命令照旧按名字起（回归把它们换成 PATH 上的假命令、核对参数）
- 常量 ↔ tests/ 里写死的同一个值：`UDP_HELPER`（`cli/src/cmd/corenet/udp.rs`）↔ `tests/local_udp.rs`，`LEAK_FAIL_TTL`（`cli/src/cmd/leak.rs`）↔ `tests/isolation_leaks.rs`
- 各块的成对修改在 `.claude/rules/`（Team、远程会话、远程启动、手机上的账号、通知、折合金额、登录密码，读到对应的文件时自动加载；清单在根目录 CLAUDE.md「要一起改的」最后）
