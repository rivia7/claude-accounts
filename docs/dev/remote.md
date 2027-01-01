# 远程会话

目标：一台机器上经 cca 启动的会话（Claude Code / Codex / Antigravity 的界面），能在另一台机器上的界面 App 里实时看和操作。分四个阶段做，这一份跟着写：

| 阶段 | 内容 | 状态 |
|---|---|---|
| M1 | 会话宿主：开关、客户端跑在 pty 里、启动它的终端没了会话照样运行、在同一台机器上接回去 | 做完了 |
| M2 | 中转：两台机器配对、端到端加密、经服务器转发，跨机器的列表和接入（命令行） | 做完了（那时经维护者的服务器转发；3.6.0 起只经各个 Team 的服务器，见 M6）；服务器要部署成带中转的才用得了，要放行数据端口 |
| M3 | 界面 App：内嵌终端（SwiftTerm）、「远程会话」一页、在 App 里配对 | 做完了（演示数据和假的会话上验证过；真的 Claude Code 界面、真的两台机器还没试） |
| M4 | 打磨、发布 | 3.5.2-beta.2 起发成测试版；设备统计认宿主里的会话；Linux 上实跑过（x86_64，宿主机模式）。之后加的：连接断了自己重新接上、`cca remote end`（结束一个会话）。真的界面和真的两台机器还没试 |
| M5 | 网页端：手机不装 cca，在浏览器里（iPhone 上添加到主屏幕）接入会话 | 做完了，随 3.5.3 发布（2026-11-23）。本机测过：真的服务器、真的 cca 会话，页面在无界面的 Chrome 里（iPhone 的屏幕大小、触摸）走了一遍；2026-11-22 维护者的 iPhone 在真的 Team 服务器上（Let's Encrypt 签的 IP 地址的证书）经它配上了，真机上别的没记下试过的结果（下面「网页端」的「还没做的」）；服务器要带着网页端部署（要一张浏览器信得过的证书）才用得了。3.7.0 起和手机配对的二维码给 iOS 上的 cca App（M7），不再打开网页端；网页端留给以前配好的手机，App 上了 App Store 就去掉 |
| M6 | 每个 Team 的会话走这个 Team 自己的服务器中转；网页端的证书用 Let's Encrypt 给 IP 地址签的短期证书 | 中转这一半做完了（辅助程序、命令行、App、Team 服务器的安装脚本），3.5.3-beta.2 发布了。证书助手写好了、对着照规范核对的假证书机构测过，2026-11-22 在维护者的服务器上对着真的 Let's Encrypt（先测试环境、再正式的）
签到了一张 IP 地址的短期证书（那时用的 `./policy.sh presence deploy --web-acme` 3.6.0 跟着维护者的服务器删掉了）；Team 的安装脚本带上了网页端和证书助手（3.5.3-beta.3 发布，那时每个 Team 自己一个 `<服务名>-acme`，一台服务器上只有一个 Team 开得了网页端；3.5.3-beta.5 起几个 Team 共用一个 `cca-team-acme`，team.md「部署」） |
| M7 | iOS 上的 cca App：扫 Mac 上的二维码配对、像 cca 的设备一样连服务器（钉住证书、TCP 进数据端口）；做好以后去掉网页端（M5）和它的证书（M6 的证书那一半） | 在做，见 ios.md 的阶段表。3.7.0 起服务器认手机不再要网页端、`cca remote pair --web` 的二维码改成给 App 的链接（带配对码）；协议核心（`ios/CcaRemoteKit`）和真的服务器、真的 cca 对着测过，App 在模拟器里端到端测过。还没上 App Store。3.7.5（2026-11-26 发布，两个 Team 的服务器部署成了 3.7.5）：手机上的「账号」页、额度用完 / 恢复的通知（下面「手机上的账号」）。3.7.9（2026-11-27 发布）：照 Mac App 的侧栏补上「总览」「用量统计」「折合金额」「共享与同步」 |
| M8 | 远程启动：手机照这台机器上的模板新建会话（模板、后台的启动器、无头的会话宿主），见 launch.md | 做完了，随 3.7.6 发布（2026-11-27），iPhone 上的 App 在第六个 TestFlight 构建里：协议核心、App 和真的 cca、真的服务器端到端测过；真机、真的 LaunchAgent 还没试。2026-11-27 起配对过的电脑也能远程启动（`cca remote launch`、Mac 上的 App 的「新建会话…」），随 3.7.7 发布。模板不带账号、起会话时挑账号（launch.md「起的时候挑账号」），一台设备最多 100 个会话（服务器要级别 3，下面「一台设备 100 个会话」）：做完了，随 3.7.10 发布。模板归属 Team、手机上结束远程启动的会话（下面「结束一个会话」）：随 3.7.12 发布；2026-12-02 起模板不再分 Team（launch.md「模板不分 Team」） |
| M9 | 会话共享：把一个会话给 Team 里的别的设备看、操作，经一次性链接给 Team 外面的人看（只能看） | 做完了，随 4.2.5 发布（2026-12-31；下面「会话共享」）。命令行、辅助程序、服务端、Mac App、iPhone App 在本机端到端测过，Android 在测试机上测过（`android/box.sh` 的 `test`、`e2e`）。真的两个人、真机、真的服务器都没试过；服务器要级别 6 |

定下来的（M2 以后照它做，别重新讨论）：经服务器中转、不走 SSH；只有打开了开关的会话能接入，只接入已经开着的会话、不能远程新建（例外：配对的手机、电脑照这台机器上的模板新建，M8，见 launch.md）；两台机器要先配对（一次性配对码），默认单向：显示配对码的那台是被接入的（例外：只共享一个会话不用配对，M9）；端到端加密只用辅助程序已有的库（HMAC-SHA256），服务器只转发密文；数据另走一个只传密文的端口（Team 的服务器上默认是 HTTPS 那个端口的下一个空着的），凭现有的签名 HTTPS 换一次性的票据接入；App 里的终端用 SwiftTerm（`v1.20.0`，源码放进仓库，单独编成一个模块）。

## 会话宿主（M1）

- 开关：config.json 的 `remote`（`cca remote on` 写成 `true`，`off` 删掉这一项；`py remote-set`）。`py env` 多给一行 `CFG_REMOTE`（开着是 `1`，否则空的），不为它多起一次辅助程序。环境变量 `CCA_REMOTE=1` 只这一次用、`CCA_REMOTE=0` 只这一次不用（比 config.json 优先）。不做成命令行参数：账号后面的参数原样交给客户端，Claude Code 自己有 `--remote`。`cca remote` 在 `main` 的最外层分派（和 `cost`、`clients` 一样不经过自动更新、Team 的同步；和工具无关，没有 `cca codex remote`），所以 `cca remote` 不会被当成给 claude 的参数
- `run_account` 里只多一步 `remote_prepare`：开关开着、标准输入输出都是终端、不是界面 App 起的（`CCA_GUI`）、不是并行评审的进程（`CCA_REVIEWER`：Claude Code 当评审时在看不见的伪终端里，不是你的会话）、找得到辅助程序，才把 `HOSTCMD` 设成 `辅助程序 remote-host 工具 账号的键 账号的名字 --`，加在客户端前面：`env 屏蔽的 设的 HOSTCMD… 客户端 参数… 3<&-`。别的一个字不变：cca 仍然是父进程、等它退出、拿退出码，后面的 `session_close`、`py link`、`py sync`、核对邮箱照旧。条件不满足时 `HOSTCMD` 是空的，走的就是原来那一行（开关没开时启动的命令逐字节和以前一样）
- 宿主（`cli/src/cmd/remote/host.rs`，`remote-host`）：开一对 pty（`pty.rs`：`posix_openpt` 那一套，musl 没有 `forkpty`），从的那头照用户终端现在的 termios 和大小设好，在上面起客户端（自己一个会话、pty 是它的控制终端、标准输入输出错误都是它；环境、参数、当前目录原样，信号的处理方式都是默认的）。宿主**不给客户端加、减任何环境变量**（它要的工具、账号都从参数拿），自己也什么都不往终端上说。用户的终端另开一份（`reopen_tty`：标准输入那一份是和 shell 共用的，在它上面设不阻塞会连 shell 的也改掉）切到原始模式，按键原样写进 pty，pty 的输出原样写回终端。客户端退出后把它最后的输出读完（pty 关了，或者 0.2 秒没有新的——它起的后台进程可能还开着 pty——最多等 2 秒），还原终端，退出码就是客户端的（被信号杀掉是 128 + 信号）
- 宿主起不来（不在终端里、开不了 pty、建不了会话目录、终端另开不了）时照原样直接 `exec` 客户端：开关开着也不能让会话启动不了。客户端找不到时退出码 127（和 `env` 一样）
- 启动它的终端没了（关了窗口、SSH 断了：收到 SIGHUP，或者读写终端出错）：宿主不退出，会话照样运行。bash 那边 `trap ':' INT TERM HUP` 本来就让 cca 接着等，所以收尾照常（这时往终端写的提示写不出去，无妨）。发给宿主的 SIGTERM / SIGINT / SIGQUIT 转给 pty 上的前台进程组
- 接回去：`cca remote attach [-r] [编号前几位]`（`attach.rs`，`remote-attach`；bash 直接 `exec` 辅助程序，中间不留 bash）是一个普通的终端程序，经会话目录里的 socket 接上宿主。只有一个会话时不用写编号；`-r` 只看不操作。断开（会话接着运行）：先按 Ctrl-\，再按 d 或者 .；连按两次 Ctrl-\ 给会话本身发一个；先按 Ctrl-\ 再按 f（或者 F）是会话照这个终端排（全屏用，见下面「几个终端接着同一个会话」；再按一次照旧）；这个终端被关掉、进程收到 SIGTERM / SIGHUP 也是断开（界面 App 的「断开」以后就用它）；按键送不到会话里的程序时（只看的、重新接上的那一阵）按 Ctrl+C 也是断开（下面「Ctrl+C 退出」）。退出码：会话结束了是客户端的退出码，自己断开是 0，64 用法不对或者前缀对上了好几个，65 没有这个会话，66 经服务器接入别的机器上的会话没成（M2），68 宿主没了（没说会话结束连接就断了，或者这边太慢被它断开），69 不在终端里，70 按键送不到程序时按了 Ctrl+C（会话接着运行）
- 会话目录 `~/.cca/remote/`（700，要是自己的、不是链接）：每个会话一个 `<编号前 12 位>.sock`（600）和一份 `.json`（600：`{v, sid, pid, tool, key, name, cwd, since}`，没有密钥，有动静时碰一下修改时间、最多 5 秒一次，以后设备统计算闲置用）。连上来的再核对一遍是不是同一个用户（`SO_PEERCRED` / `getpeereid`）。`~/.cca` 很深、socket 的地址（macOS 最长 104 个字节）放不下整个路径时，先进到目录里用相对路径（`in_dir`：只在还没起客户端、没有别的线程时；先试一下回不回得来，当前目录读得了却进不去时就不去——客户端要在原来的目录里启动）。宿主正常退出时两个文件都删掉；被强行结束留下的由下一次 `cca remote list` / `attach` 清掉（`CCA_RO=1` 时不清）。这里没有凭证，没进 `CCA_DIR_PRIVATE`（挡 Read / Edit 也挡不住连 socket：同一个用户的进程本来就能往彼此的终端里写）；配对的密钥在钥匙串 / `secrets/` 里（`secrets/**` 本来就在 `CCA_DIR_PRIVATE` 里、不进 `cca restore` 的备份），这个目录里的配对表 `peers.json` 没有密钥
- socket 上的帧：`类型(1) 长度(4，大端) 内容`，最长 1 MB（`local.rs`）。接入方 → 宿主：`HELLO`（版本、标志、列数、行数；标志 1 是只看，2 是不算进窗口大小——别的机器上只让看的接入方带着，转接那头加的；4 是能缩放（iOS 上的 cca App，见下一条）；8 是回放要分段（`FLAG_SIZED`，iOS 上的 cca App，见下面「普通屏幕」）；宿主只认头一个 HELLO，之后再说一遍改不了“只看”）、`INPUT`、`RESIZE`（`列(2) 行(2)`，后面可以多一个字节：1 是照这一处排，`FILL`，见下一条）、`DETACH`、`STATUS_REQ`、`END`（结束这个会话：这台机器上的 socket 上说得了；别的机器上的，能操作的配对说过 `HELLO` 以后说的转接那头才转，见下面「结束一个会话」）；宿主 → 接入方：`WELCOME`、`OUTPUT`、`EXIT`（退出码）、`STATUS`（JSON：说明里的那些加上现在的大小、有几处接入、启动它的终端还在不在）、`SIZE`（0x17，会话现在的大小 `列(2) 行(2)`：只给说过能缩放的）、`PAST`（0x1f，回放的一段 `列(2) 行(2) 输出`：只给说过回放要分段的，代替回放的那一个 `OUTPUT`）。不认识的帧不理。中转把同样这几种放进加密的记录里
- 几个终端接着同一个会话：都能看、都能操作（`-r` 的按键不送过去；最多 8 个）。pty 的大小取**算进去的各处都画得下的**（列、行各取最小）：启动它的终端（没了就不算它）和普通的接入方（`cca remote attach`、界面 App 的终端——它在伪终端里跑的也是 attach、网页端）总算进去；HELLO 带标志 4（能缩放：iOS 上的 cca App，会话比它的屏幕大时缩小了画、双指放大拖着看）的只有**它最后打了字**时才算（`Host::lead`：谁最后打字照谁，像 tmux 的 `window-size latest`；2026-11-26 用户定的），它**一接上就算它打了字**（2026-11-27 用户定的：「iOS 接入会话的时候一定会切换到手机缩放，后续逻辑不变」；只看的——HELLO 的标志 1，别的机器上只让看的标志 2——不算：它打不了字，照它排就让别处平白变窄）。打字是除了终端自己说的以外的输入（`vt::typing`）：鼠标的上报（SGR、urxvt、X10）、焦点进出不算——手机上拖着滚动、Mac 上挪鼠标不抢；终端对程序的查询的回答、窗口改了大小这类上报也不算（`csi_report`、`str_report`，4.0.7 起）——Codex 每次改大小都问光标在哪（`CSI 6n`，0.174.0 看到的），Antigravity 问键盘协议（`CSI ? u`，1.5.25 看到的，接着的终端认这个协议才回答：Mac App 的终端、kitty、Ghostty 这些），问的是主的那个终端（下一条）：回答算打字的话手机一接上、会话照它排了，电脑上的终端一回答又排回电脑的大小，手机上缩得很小（Claude Code 改了大小不问，没这个毛病）。分不出来的照旧算打字：`CSI 1 ; 2～16 R` 是带着修饰键的 F3、也可能是光标在第 1 行，没结束的 `ESC ]`、`ESC P`、`ESC _` 是 Alt 加那个键、也可能是一条回答的前一半。所以手机上一打开会话就照手机排、Mac 上的跟着变窄，回到 Mac 上打一个键就变回来（手机缩小了画），手机上再打字又照手机排；手机上只是看着、拖着滚动时不抢回来。3.7.4～3.7.6 开的会话（宿主是那时的）接上时不算打字：手机打了字才照它排。有人接入、断开、改了窗口大小、换了人打字就重算；大小变了告诉能缩放的各处（`SIZE`，接上时也说一次，在回放前面），App 照这个大小排终端。只按最小的算：不模拟屏幕，窗口大的那边客户端只用到左上角那一块。全屏显示时例外（2026-12-02 修 Mac App 全屏只占左上角那一块）：RESIZE 带着 `FILL`（Mac App 全屏显示着的那个终端、iPhone / iPad 全屏时、`cca remote attach` 里先按 Ctrl-\ 再按 f）的那一处是最后打字的那一处时，**只照它排**（`fit`：它一说要就算它打了字，像能缩放的接入时那样），全屏铺得满；比它小的终端（多半是启动它的那个）这一阵画乱了，那边打一个键（又取都画得下的，客户端重画）、这边退出全屏、App 换到后面去都恢复。只看的、不算进窗口大小的说了不算；照它排着的那一处走了照旧。旧的宿主只看前 4 个字节：3.9.2 及以前开的会话全屏照旧只占左上角，重新开一次会话才有。旧的宿主（3.7.3 及以前开的会话）不认标志 4：手机照旧算进去，App 收不到 `SIZE` 就照自己的窗口排
- 谁收到什么（`vt.rs` 的 `Scanner`、`Class`、`Route`）：**主的那个接入方**（最近有输入的；一开始是启动它的终端；只有只看的接着时没有）收到的和直接运行时逐字节一样。**别的接入方和回放只收认得出来、完整、确定不是查询的序列**：
  - 查询（问终端的能力、光标位置、颜色、kitty 的标志、图片协议……，`Class::Query`）只给主的：不然每个终端都答一遍，回答当成按键进了客户端
  - 写剪贴板（OSC 52，`Class::Clip`）只给主的：复制到正在操作的那个人的剪贴板。接入的那一头自己也写进本机的剪贴板（3.6.16 起），不靠终端认不认 OSC 52（系统自带的“终端”不认，以前在它里面 `cca remote attach` 时 Claude Code 的「复制」到不了控制端）：`cca remote attach` 接别的机器上的会话时（`attach.rs` 的 `Clip`）解出 base64、经 pbcopy 放进去（只在 macOS 上；Linux 上靠终端自己），网页端（`server/web/app.js`）用 `navigator.clipboard.writeText`，另外选中即复制。两处都只在刚往会话里送过按键、鼠标（`CLIP_AFTER_INPUT`，5 秒）以后算数：不然那台机器上的输出能在背后把控制端的剪贴板换掉；读剪贴板（`?`）不给。那台机器自己的剪贴板 Claude Code 照样会写（它不在 SSH 里时另外跑本机的 pbcopy），cca 管不着
  - 残缺的、被打断的（ESC 重新开始、CAN / SUB）、太长的（CSI 超过 256 个字节、OSC 超过 4096 个字节而又不是 OSC 52）、认不出的（没有数的 OSC、UTF-8 写法的 C1 控制字符）是 `Class::Junk`，也只给主的。客户端的输出里可能有别人能左右的内容（文件、网页、模型说的话）：不这样的话，去掉中间一条查询以后，前后两截残缺的字节会在别的终端上拼成一条原来没有的序列（`ESC ESC [ c ] 52;… BEL` 去掉 `ESC [ c` 就成了写剪贴板）
  - 状态机照 VT500 的：ESC 在哪都重新开始；序列中间的控制字符终端照常执行、序列接着（认的时候当它们不在）；字符串（OSC、DCS、APC……）遇到 ESC 就结束，`ESC \` 自己是一条。一条字符串自己没带结束符（`Seg::open`）、结束它的那条序列又不发给某个接入方时，`Route` 给它补一个 `ESC \`，不然它后面的字都被当成这条字符串的内容
  - 太长的字符串（图片）不等它完：先交开头、后面一截截交（`Part::Head` / `More`）。开头没收到的（半路接进来的、半路才成了主的），后面那几截也不收
  - 认不出的新查询会漏给所有终端：客户端加了新的查询序列时补进 `csi_class` / `osc_class` / `str_class`。OSC 里单独一个 `?` 的字段一律当查询（Claude Code 启动时发的 `OSC 7501;?` 就不在任何表里），只有内容是给人看的那几种（标题 0 / 1 / 2、通知 9 / 777）除外
- 后接入的看到什么：先是终端现在的模式（`Modes::restore`：光标键、自动换行、光标显隐、备用屏幕、鼠标上报、焦点、括号粘贴……只记 `DEC_TRACKED` 里的，一条乱写的序列占不满这张表，会清屏、换成 VT52 的那几个也不重放；还有 modifyOtherKeys、小键盘模式、光标的样子），再是回放（`Ring`：最近 256 KB，只在内存里；只有普通字节（响铃去掉）、完整的 CSI / ESC 序列和超链接，通知、标题、图片、窗口操作这些不重放；按整段进、整块丢，不会从半条序列或者半个字开始），再是 kitty 键盘协议的标志（`restore_keys`：它是一层层压进去的，回放里又有当时压、弹的那几条，所以放在回放后面，先全弹掉再照现在的压），最后让客户端重画一遍（大小变了它自己会重画；没变就把 pty 的行数减一、80 毫秒后改回来）。回放里的历史是照当时的窗口大小画的，接入的终端大小不一样时可能错位，重画以后界面是对的。说过回放要分段的（HELLO 的标志 8：iOS 上的 App）收的是一段一段的 `PAST`：`Ring` 的每一块记着写它的时候 pty 多大（大小变了另起一块，`segments`；`Host::replay_past`），模式在头一段的最前面、kitty 键盘协议的标志在最后一段，最后一段总是会话现在的大小；App 照每一段的大小排好终端再画，不错位（下面「普通屏幕」）
- 断开时接入端把会话在这个终端上打开的模式关掉（`Modes::undo`：最后才离开备用屏幕），终端回到原样
- 断开的按键（`keys.rs`）：会话里的程序会让终端换一种办法报按键，Ctrl-\ 不再是一个字节。认：0x1c，kitty 键盘协议的 `CSI 92 ; 5 u`（开了“报松开”时松开的那条不打断；大写锁定、数字锁定加在修饰上的 64、128 不算），modifyOtherKeys 的 `CSI 27 ; 5 ; 92 ~`；后面的 d 也认 `CSI 100 u`。按过前缀以后来了半条序列就等它到齐。括号粘贴的两个标记之间原样送过去，里面碰巧有这两个键不算。界面 App 写进终端的 `ESC _ cca;… ESC \`（APC，`APP_SAYS`）整条拿掉：`fill=1` / `fill=0` 设 `Keys::fill`（Ctrl-\ f 也换它），别的说法也不送（以后加的旧版不认，也不该变成按键）
- Ctrl+C 退出（2026-12-04 维护者要的「为远程会话增加快捷键 control + c 可以退出终端」，选的是「只在按键送不到程序时」）：按键送不到会话里的程序时，
  四处按 Ctrl+C 都是退出这个终端（会话在那边接着运行）；送得到的时候 Ctrl+C 照常送给程序——Claude Code 靠它清空输入、连按两次退出，Codex 靠它中断，
  任何时候都拿来退出的话这几样就按不出来了。
  - 命令行（`keys.rs` 的 `ctrl_c_quits`、`quit`；`attach.rs` 的 `End::Quit`、`EXIT_QUIT`）：`-r` 只看的、那边只让看的（`attached` 照 `read_only` 设）、重新接上的那一阵
    （`run` 在说「连接断了」以后打开，接上以后 `attached` 照接法重设）。认 0x03、kitty 键盘协议的 `CSI 99 ; 5 u`（报松开时的按下、锁定键加的 64、128 都算）、
    modifyOtherKeys 的 `CSI 27 ; 5 ; 99 ~`；松开的那条、Ctrl+Shift+C（有的终端里是复制）、粘贴进来的 0x03 不算；按过 Ctrl-\ 以后也是退出。
    收场和断开一样（告诉宿主 `DETACH`、还原终端、「已断开，会话还在运行」），只是退出码 70：界面 App 照它关掉终端。重连时那一句是「不等了：按 Ctrl+C」，
    那边只让看的两句后面写着「（按 Ctrl+C 退出）」
  - Mac App（`SizedTerminalView.watchKeys` 先看一眼 → `TerminalSurface.ctrlC`，`RemoteTerminal.ctrlCCloses`）：还没起、结束了、没起来、只看的终端按 ⌃C 是关掉它
    （`closeRemoteTerminal`，和那一格的 × 一样；只看的不靠接入端认，旧版 cca 起的接入端也是）；能操作、在运行的照常交给 SwiftTerm 写给接入端，记下按过
    （`pressedCtrlC`）：接入端在重连的那一阵认它退出（70），App 看到 70、一分钟内在这个终端里按过 ⌃C 就关掉终端（`quitByCtrlC`：重连时问服务器、连、握手是阻塞着做的，
    最晚半分钟才看到按键）。会话里的程序自己用 70 退出的不关（没按过），照「已断开，会话仍在运行」说。「关闭」按钮的说明里写着 ⌃C
  - iPhone / iPad（`TerminalSession.keysReach`、`onCtrlC`；CcaRemoteKit 的 `KeyEncoder.isCtrlC`，认的和 `keys.rs` 一样）：只看的、正在接、断着、结束了按 Ctrl+C 是关掉
    （`closeTerminal`：iPhone 上回到列表，iPad 分栏里拿掉那一格）。终端接着键盘时（按键条上粘的 Ctrl 加 c、实体键盘）在 `TerminalSurface.typed` 里认；
    只看的终端不接键盘，实体键盘的 ⌃C 到不了它，这一页另放一个看不见的按钮接（`ctrlCCloses`：`.keyboardShortcut("c", modifiers: .control)`；送得到时不放，
    不然它抢在 SwiftTerm 前面；iPad 分栏里只放在正在用的那一格）
  - 网页端（`app.js` 的 `ctrlC`、`ctrlKey`）：只能看、正在接、断着、结束了按 Ctrl+C 是回到列表（和「回到列表」「断开」一样）。按键条上的 ^C、粘的 Ctrl 加 c 走 `ctrlC`；
    键盘上的 Ctrl+C 在整页上接（结束了、断着时终端没有焦点），选着字的时候不算（电脑上的浏览器里 Ctrl+C 是复制）、输入框里的不算。网页的文件编在服务端程序里：
    Team 的服务器更新了才到手机上
- 慢的不拖住别人：一个接入方还没写出去的超过 2 MB 就断开它（它再接入时重新回放）；启动它的终端太慢时，有别的接入方就照读客户端的输出，它待写的攒到 2 MB 丢掉、等它写得动了从头回放（`LOCAL_DROP`，要比一次回放大得多），只有它一个时和直接运行一样让客户端等着（`LOCAL_HIGH`）。客户端退出以后把 pty 里剩下的都读出来、写给终端（只要还写得动就写完），再告诉别的接入方
- 结束一个会话：`cca remote end [编号前几位]`（`manage.rs` 的 `remote-end`；这台机器上只有一个会话时不用写编号，退出码 64～67 照 `attach`、`rename` 的）。
  等于关掉它的终端：辅助程序在 socket 上说一个 `END`，宿主给 pty 上的前台进程组和客户端自己发 SIGHUP（再发一个 SIGCONT：停着的收不到），
  `END_GRACE`（5 秒）以后还没退出就 SIGKILL，之后和客户端自己退出一样收场（接着的各处收到 `EXIT`，退出码是 128 + 信号）。命令等宿主
  收场才返回：那条连接被关上以后再看一眼 socket 确实没人听了（宿主不收的连接——接着的已经满了——也是一连上就被关，不能当成
  结束了）；宿主没有回应（被挂起了）时等十秒说没结束成。没保存的会丢，所以 bash 那一层先问：
  `consent remote_end 会话的完整编号`（默认不同意；先 `remote-end --show` 找出是哪一个，问的时候说的是列表里那一行），界面 App 走同意事件
  （PROTOCOL 4.2、9.2，要 `hello.remote_end`）。别的机器上的那一头：能操作的配对结束得了（远程启动的会话 2026-11-27 起，维护者说的「iOS端按照模版新建的远程会话，
  无法在iOS上结束」；终端里起的 2026-12-09 起，维护者说的「Android 和iOS 端不支持非远程会话托管后直接关闭结束会话」：能操作的本来就能在里面让程序退出）——
  会话的说明里给它多一项 `"end": true`，转接进程（`link.rs` 的 `bridge`）只替能操作的、说过 `HELLO` 的转 `END`；宿主那头只看的说了也不算。手机上的 App 照 `end`
  在终端页、会话列表上给「结束会话」（先问一句，ios.md「App」）。电脑上 `cca remote end 编号` 在这台机器上对不上时再看配对过的机器上的（`attach.rs` 的 `end_far`：
  要说明里的 `end`，接上以后先说一个不算进窗口大小的 `HELLO` 再说 `END`，等到 `EXIT` 才返回；`--show` 那一行写着在哪台机器上），`remote list --json` 的 `can_end`
  照它给（Mac App 在这几行给「结束…」）。4.0.17 及以前的宿主只给远程启动的会话写 `end`、只转它们的 `END`：那边是旧版时终端里起的会话照旧只能在那台机器上
  结束（`end_far` 说 67），或者接进去让里面的程序自己退出
- 多账号协作（2026-12-09，docs/dev/swarm.md）：领队的宿主带 `--swarm 编号:lead`（只是标上）；队员是无头的宿主带 `--swarm 编号:worker:名字`
  （`host.rs` 的 `Worker`）：不按没人接入结束，跟着领队走（每 `LEAD_CHECK` 秒看一眼领队的 cca 还在不在，`CCA_SWARM_CHECK`），程序退出就收场；
  记着这一轮怎么样了（`turn`：`SAY` → working，退出 → ended，别的照程序自己报的和通知带的 `kind` 定：`host/ear.rs`，swarm.md「怎么做的」；会话记录认出额度用完时带 `limit`）。
  只在这台机器上的帧：`SAY`（领队往队员里打一句：只在它闲着——不是 working、ask、ended——时打，不收 `/`、`!` 开头的，开着括号粘贴时整句包成一次粘贴、过一会儿再回车，回 `SAID`）、`PEEK`（屏幕最近的输出）、
  宿主 → 转接进程的 `TURN`（马上重封说明：`ALIAS_GAP`）；`bridge` 不转 `SAY`、`PEEK`。会话的说明、`remote list --json` 多 `swarm`、`turn`
  （server/README.md「会话的说明」、PROTOCOL 9.1）；结束领队就是结束整个协作，`cca remote end` 问的那一行说（`manage.rs` 的 `swarm_tail`）。
  2026-12-10 起（swarm.md「共享看板和判别器」）：领队的说明另带看板最新的编号 `swarm.board`（转接进程每 `BOARD_LOOK` 秒看一眼，变了隔 `ALIAS_GAP` 再说一遍），
  队员的宿主这一轮停下时在另一个线程里往看板上贴结果（`board_tick`、`RESULT_LOOK`），Codex 的队员起来时停在「Hooks need review」上就替它按 3（`review_scan`、
  `REVIEW_LOOK`）；手机经远程管理的 MANAGE `swarm_board`、`swarm_route` 看看板、看和改判别器的偏好表（启动器自己答）
- 宿主被强行结束、崩了：pty 关掉，客户端收到 SIGHUP，会话也就没了（要让会话比宿主活得久得另有一个常驻进程，没做）。万一 panic，main 的钩子先把终端从原始模式还原（`pty::restore_on_panic`；辅助程序是 `panic = "abort"`，`Drop` 不跑）
- 列表、接入时怎么算一个会话还在（`local::sessions_in`）：socket 连得上、回了状态就是在；连上了却没回（宿主被挂起了、机器正忙）照说明文件列出来、标成没有回应，**它的文件不动**；只有确实没人在听（连接被拒、文件没了）才算不在了、清掉它留下的文件。`cca restore` 在还有会话时先停下（删掉 `~/.cca` 以后它们照样在跑，却再也接不上）
- `cca codex remote …`、`cxa remote …` 不是这个命令：照旧当成给 codex 的参数（只有第一个参数是 `remote` 才是）
- 终端的内容可能有密钥和源码：只在内存里转，不写文件、不进日志、不进任何进程的命令行和环境变量
- 通知推到接着的别的机器（`cca remote notify [--title 标题] [--subtitle 副标题] 正文`，`manage.rs` 的 `remote-notify`）：给会话里的钩子用
  （cca 自己带的钩子走的也是这一条路，见下一条；用户自己的钩子也可以调它：维护者本机的 `~/.claude/hooks/cca-notify-*.sh` 在 `osascript` 之后调它）。宿主不给客户端加环境变量，
  所以它照进程往上找（`parent_of`：macOS 的 `proc_pidinfo`，Linux 的 `/proc/进程号/stat`），哪一个是某个会话说明里的宿主进程号，就在那个会话的
  socket 上说一个 `NOTIFY_REQ`（0x08，JSON `{title, subtitle, body}`；三条通知的路径——Claude Code 的钩子、Codex 的 notify、agy 的 `agy-turn-wait`——另带 `kind`（done、ask、failed）和 `ref`（会话在它自己的记录里的编号），只给多账号协作的队员的宿主记这一轮：`host.rs` 的 `note_kind`，不出这台机器）；不在哪个宿主里（远程会话没开、不是 cca 启动的，或者在会话里另起的一次没放进宿主的 cca 下面：下面「推到哪」的 `host_in`）退出码 65、什么都不说，
  什么字都没有 64。宿主（`local::Note::parse`：去掉控制字符和看不见的排版字符，标题 64 个字、正文 240 个字；`NoteBudget`：一下子 5 条、之后每 3 秒一条；一模一样的一条 10 秒以内只推一次，`NOTE_SAME`）
  把它变成 `NOTIFY`（0x16）发给说过 HELLO 的各个接入方，启动它的终端不给（这台机器上的钩子自己会弹）。报自己状态的 Codex 的「做完了」
  等一会儿再定、可能咽下：咽下时回说的那一处一个 `NOTIFIED`（0x1a，没有内容：钩子也别弹，见下面「一轮做完了还停在等你决定上」），别的
  什么都不回，说完就关。转接进程只把 `NOTIFY` 往别的机器转（`NOTIFY_REQ` 不转：别的机器推不了通知到这台的会话里；`NOTIFIED` 也就只回
  这台机器上说的）。接入端只认经中转接上的（`Wire::Far`；这台机器上接着的不弹，免得一条通知
  弹两次），再清理、限流一遍，攒着等终端上不在一条序列、一个字的半中间（`Scanner::idle`、`mid_char`）时写成终端的通知序列（`note_seq`：
  `TERM_PROGRAM` 是 iTerm2 时 OSC 9，别的 OSC 777 的 notify；标题里的分号换成全角的）。并行评审有意见时宿主自己推一条同样的（不经 `NOTIFY_REQ`，这台机器上不弹：push.md「评审有意见的通知」）。界面 App 的终端认 OSC 777 / OSC 9，弹成 macOS 通知（PROTOCOL 9.3，
  `RemoteNotifier`）。iOS 的 App 直接认 `NOTIFY`（CcaRemoteKit 的 `Note`、`NoteBudget`，和这里一样清理、限流），在前台时也弹（docs/dev/ios.md「App」的
  `Notifier`）；App 被挂起（锁屏、切到别的 App）、没开着时经推送到（APNs，docs/dev/push.md：宿主封给手机，Team 的服务器转给维护者的服务器上的推送网关）。网页端（手机）还不弹：页面不认这个帧，照旧
- 会话的内容简介（2026-12-02 维护者要的「在可以接入的会话中展示每个会话的内容简介」）：就是会话的标题。`remote list` 一行的最后（`“…”`）、
  PROTOCOL 9.1 的 `sessions[].topic`、会话的说明里的 `topic`（server/README.md「会话的说明」）；Mac App、iPhone、网页端的会话列表里写在名字下面。
  宿主只记在内存里（`Status.topic`，不进会话的说明文件；转接进程起来时从宿主的状态里拿），`local::topic_text` 整理成一行（几个空白并成一个空格、
  去掉控制字符和看不见的排版字符）、最多 80 个字（`TOPIC_MAX`）。三种工具各有各的来处：
  - Claude Code：它写在终端标题里（OSC 0 / 2，`✳ 标题`；干活时前面的记号转着换，还没起标题时是「Claude Code」）。宿主只在 Claude Code 的会话的输出里认
    （`vt.rs` 的 `osc_title`；`hook.rs` 的 `claude_topic` 去掉前面那个记号——不超过 3 个字、没有字母数字——「Claude Code」当没有：`/clear` 以后就没了）
  - Codex：notify（`codex_hook`）一轮做完了时说：生成标题那一次的回复里的 `title`（`title_reply`）；会话库里主会话的 `name`（0.167 起 Codex
    给每个会话起的标题，`/rename` 改的也是它；`codex.rs` 的 `thread_row` 和 `source` 一起查，旧版的库没有这一列时只有 `source`）；派出去的子代理、
    Codex 内部另起的会话不算（`side_turn`）；没装 sqlite3 时只有生成标题的那一个。Codex 的会话不看终端标题（它不在标题里写主题）
  - Antigravity：状态栏的命令（`cmd_agy_statusline`）看到会话的标题变了时说（`agy_turn` 的 `Noted.topic`：先看状态栏 JSON 的 `conversation_title`；agy 1.5.24 新开会话时状态栏 JSON 不更新标题，按 `conversation_id` 查 `annotations/<会话 id>.pbtxt` 里后台生成的 `title` 和 `conversation_summaries.db` 的 `title` / `preview`）
  后两种是会话里的程序经 `manage.rs` 的 `topic_host` 在宿主的 socket 上说 `TOPIC_REQ`（0x0b，内容是 UTF-8 的标题；不在哪个宿主里什么都不做、
  什么都不说）。宿主变了才记，并把 `TOPIC`（0x1b，同样的内容）写进转接进程的标准输入（`set_topic`；转接进程卡住、写不下时丢掉这一次）；
  转接进程在现在这条控制连接上把会话的说明再 ANNOUNCE 一次（服务器整份换掉），两次至少隔 `TOPIC_GAP`（10 秒：别的机器上最多晚十来秒），
  整个 ANNOUNCE 超过 `ANNOUNCE_MAX`（30 KB，帧的上限 32 KB）时这一次不带它。转接进程不转接入方发来的 `TOPIC_REQ`（`bridge`）：别的机器改不了
  - 接着的各处马上知道（2026-12-08 维护者要的「修复远程会话中 Antigravity 账号详情里没有标题总结的问题……三分对齐」）：宿主也把 `TOPIC`（同一个 0x1b）
    发给说过 HELLO 的接入方——接上时说一次（欢迎帧后面、回放前面，空的也说：不再用说明里可能旧了的那一份），`set_topic` 变了再说；转接进程照转
    （`bridge`，只看的也转：说明里本来就有）。iPhone、Android 的终端上面那一行照它写（`TerminalSession.topic` / `TermUi.topic`：宿主说的为准，旧版的宿主
    不说时照说明里的，看着终端时不再查列表）；Mac App 照「远程会话」页定时查的列表（`AppModel.remotePlace`：Mac App 的终端里跑的是 `cca remote attach`，
    收不到这一帧，`attach.rs` 不理它）。原来三个 App 写的是会话里的程序设的终端标题：只有 Claude Code 往那里写它的标题（还带着前面的记号），
    Codex、Antigravity 的会话那一行一直是空的；现在三种工具都是 cca 整理过的这一份
- 会话的别名（2026-12-03 维护者要的「会话列表窗口中，支持……重命名会话别名」，3.9.5）：人给会话起的名字，在哪改都是同一个，各处照它叫这个会话。
  `cca remote rename 编号 别名`（bash `cmd_remote` 的 `rename)`、辅助程序 `attach.rs` 的 `remote-rename`；别名写 `""` 是去掉）；Mac App 会话那一行右键的「重命名…」；
  iPhone 上会话列表里长按的「重命名…」（`AppModel.rename` → CcaRemoteKit 的 `RemoteClient.rename`）。网页端只显示、不改。
  - 记在宿主那里、只在内存里（`Status.alias`，和内容简介一样：不进会话的说明文件，转接进程起来时从宿主的状态里拿），会话结束就没了。`local::alias_text` 清理成一行
    （几个空白并成一个空格、去掉控制字符和看不见的排版字符）、最多 40 个字（`ALIAS_MAX`）；清理完是空的就是去掉
  - 怎么说：`RENAME`（0x0c，内容是 UTF-8 的别名）。这台机器上的经宿主的 socket（不用先 HELLO）；别的机器上的经服务器接进会话的通道说（不用先 HELLO、不算接入：
    说完等回话就断开），转接进程只替能操作的配对转（`bridge`），只看的说了不算。宿主回 `RENAMED`（0x1d，现在的别名），变了的话把 `ALIAS`（0x1e）写进转接进程的
    标准输入（`set_alias`），转接进程照内容简介那样重新 ANNOUNCE，两次至少隔 `ALIAS_GAP`（1 秒：人改的，改完要马上看到）
  - 会话的说明里多 `alias`、`rename`（宿主收 RENAME，只给能操作的配对，`far.rs` 的 `dir_doc`），旧版的宿主没有：接入方不给改名。退出码照 `remote-attach` 的：64 用法不对、
    前缀对上了好几个，65 没有这个会话，66 经服务器没接上，67 改不了（只让看、那边的 cca 旧），1 说了以后没回话；stdout 是宿主回的别名
  - 显示：`remote list` 一行的开头（`「别名」  `，`far::alias_head`）、PROTOCOL 9.1 的 `sessions[].alias`、`can_rename`；Mac App 的列表、开着的终端那一排、终端上面那一行叫它
    （后面再写程序和账号，`Texts.remoteName`）；iPhone 的会话列表、终端页的标题（`Texts.sessionName`）；网页端（`core.js` 的 `dirOpen`）。通知里会话叫什么也照它
    （Mac 的 `RemoteNotifier`、iPhone 的 `Notifier`）
- 贴图片（2026-12-03 维护者问的「不是从模版启动的会话，是否无法远程复制粘贴图片」，3.9.5）：和模板无关。Claude Code、Codex、Antigravity 贴图片是读**运行它的那台机器**的剪贴板
  （Ctrl+V），或者认粘贴进来的一个图片文件的路径；接着别的机器上的会话时这台机器的剪贴板、文件它读不到。现在图片经会话的通道送过去：
  - `IMAGE`（0x0d）：一张图拆成几帧，每帧 `总长(4) 偏移(4) 数据`（大端，数据最多 256 KiB `IMAGE_CHUNK`，总长最多 10 MiB `IMAGE_MAX`；`local::image_frames`）。
    HELLO 以后、能操作的才收，转接进程只替能操作的配对转。到齐了宿主照开头的几个字节认格式（`image_kind`：PNG、JPEG、GIF、WebP），存成
    `~/.cca/remote/paste/<会话编号的前 12 位>-<序号>.<格式>`（目录 700、文件 600、新建的，`save_paste`），把路径（要引的照 shell 加单引号）当成一次粘贴敲给里面的程序：
    程序开着括号粘贴（DEC 2004）时带上两头的标记——三种工具都当是贴了一张图（`takes_images`；没开括号粘贴时 Claude Code 只当是字）。会话结束时删掉它的
    （`drop_pastes`），宿主被强行结束留下的过了 7 天（`PASTE_KEEP`）下一次有人贴图片时删；`cca restore` 的备份不打包 `remote/paste`
  - 宿主回 `PASTED`（0x1c，一个字节）：0 贴上了，1 太大，2 不是认得的图片，3 里面的程序不收图片，4 存不下（偏移对不上、半截又从 0 开始也是）。贴上了不说（程序自己显示），
    没贴上的：`cca remote attach` 在终端上弹一条通知（OSC 777，`paste_failed`），Mac App 照它弹，iPhone 在终端页底下说（`Texts.pasteFailure`）。会话的说明里多 `image`
    （宿主收、程序收，只给能操作的配对），PROTOCOL 9.1 的 `can_image`
  - 从哪贴：
    - 终端里的 `cca remote attach`（接着别的机器上的会话、能操作时，`keys.rs` 的 `grab`）：Ctrl+V 先不送，接入端看这台机器的剪贴板（`attach.rs` 的 `clipboard_image`：macOS 用 osascript
      把 «class PNGf» 写进一个新建的临时文件，Linux 用 Wayland 的 wl-paste、X 的 xclip 要 image/png）：有图片就贴图片，没有就照原样把 Ctrl+V 送过去；
      括号粘贴进来的是这台机器上一个图片文件的路径（把图片拖进终端时终端贴的就是它，`pasted_image`：一个路径、后缀是 png / jpg / jpeg / gif / webp、文件在、不太大）时贴文件的内容。
      这台机器上的会话用不着（里面的程序自己读得到），照常送
    - Mac App（PROTOCOL 9.3「贴图片」，`hello.remote_image`）：⌘V、右键粘贴时剪贴板里只有图片、拖进来一个图片文件：图片写进临时目录的 `cca-paste/`（目录 700、文件 600），往伪终端里写
      `ESC _ cca;image=路径 ESC \`（`RemoteTerminal.pasteImage`）；接入端认下（`keys.rs` 的 `APP_SAYS`、`attach.rs` 的 `app_image`：只认那个目录里自己的普通文件、不比 `IMAGE_MAX` 大，读了就删）
      再发 `IMAGE`。这台 Mac 上的会话也走这条路
    - iPhone（`TerminalSurface` 的 `paste`、`ImageDrop`）：「粘贴」、⌘V 时剪贴板里只有图片，拖进终端的一张图片（iPad 上常用）；PNG、JPEG、GIF、WebP 原样，HEIC 这类转成 PNG，
      CcaRemoteKit 的 `Attachment.pasteImage` 拆成帧发
    - 网页端不贴（页面不发 `IMAGE`）
- cca 自己带的钩子（`hook.rs`，辅助程序的 `remote-hook`；bash 的 `_remote-hook` 原样交给它、什么都不打印、总是成功）：远程会话开着时
  （`manage.rs` 的 `hooks_on`：`CCA_REMOTE` 有值时照它，没有时看 config.json 的 `remote`）或者这台 Mac 上弹通知时（`popup::on`：macOS 上
  config.json 的 `popup` 不是 false），cca 启动 Claude Code 时经 `--settings` 带上
  `Stop`、`PermissionRequest`、`Notification` 三个钩子（matcher 是 `MATCHER`：`permission_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input|worker_permission_prompt`；
  `idle_prompt` 不要，Stop 已经说了），命令都是 `<cca> _remote-hook`、超时 10 秒（`accounts.rs` 的 `claude_hooks` 把它们和记下会话的 SessionStart
  并成一份，官方、第三方 API 账号都带；Claude Code 只认最后一个 `--settings`，见 isolation.md）。启动时不看在不在终端里（界面 App 里启动的、
  `CCA_REMOTE=1` 但不在终端里的也带上）：钩子里照进程往上找宿主（`host_of_me`，和 `cca remote notify` 同一个；套在会话里另起的一次 cca 不算外面那个宿主的，见下面「推到哪」），找到了推给接着它的各处；stdin 是终端时不读。
  总是退出码 0、什么都不打印：Stop 的钩子退出码 2 会拦着 Claude Code 不让它停，有的钩子的 stdout 会进 Claude 的上下文。照维护者本机原来的那两个
  个人钩子（`cca-notify-done.sh`、`cca-notify-ask.sh`）写的，字一模一样：
  - Stop：还有后台任务（`background_tasks`；Claude Code 自己的 `dream`、`auto_mode_scan` 不算：做完不叫醒会话）、到点会醒来的（`session_crons`）时不推
    （做完了会叫醒会话，那一轮结束时还有一次 Stop）；标题「Claude Code 做完了」，正文是 `last_assistant_message` 第一行不空的（`line`：去掉
    `*`、反引号、`#`、`>`、`|`，开头的空白和横线、结尾的空白；`clip`：超过 110 个字截掉、加「…」），没有时「这一轮做完了」
  - PermissionRequest：实测（2.1.331）提问、确认一出来马上就有它，6 秒后还没人答 Claude Code 才发 Notification 的 `permission_prompt`（只有一句
    "Claude needs your permission"）。所以这时不推，把要说的那一句记进 `~/.cca/remote/ask/<会话 id>`（目录 700、文件 600、原子写；记的时候顺手删掉
    一天以前的）：AskUserQuestion 是「Claude Code 在问你」+ 第一个问题（几个时加「（一共 N 个问题）」），ExitPlanMode 是「Claude Code 等你批准计划」+
    计划的第一行，别的都是「Claude Code 要你确认」+「运行：说明或者命令」「写文件：文件名」「改文件：文件名」「访问：网址」「搜索：…」「用 服务器 的 工具」（MCP）「用 工具名」
  - Notification：`permission_prompt` 时拿 120 秒以内记下的那一句；没有（或者是别的几种）时「Claude Code 在等你」+ Claude Code 的原话（空的、
    "Claude needs your permission…" 换成「要你确认一个操作」）。记下的那一句用没用都删掉：马上答了的那次留下的不拿来配别的通知
  - 副标题：`CCA_ACCOUNT`（bash 给会话设的「别名(邮箱)」）括号前那一段 · 项目文件夹的名字（`CLAUDE_PROJECT_DIR`，没有时是钩子输入里的 `cwd`）
  - 这台 Mac 上弹（和 Codex、agy 的同一个 `popup.rs`，见下面「推到哪」）：只给交互的会话（`CLAUDE_CODE_ENTRYPOINT` 是 `cli`；打印模式是 `sdk-cli`，
    继承来的 `cli` 在打印模式里 Claude Code 自己改成 `sdk-cli`（照 2.1.332 的代码），没有这个变量的不弹；cca 查用量带 `--safe-mode`，不跑钩子），在不在宿主里都弹，等 osascript 弹完（最多 3 秒，`POP_WAIT`）再退出。用户自己的钩子已经会弹的那一种不弹
    （`user_pops`，不然一件事弹两次）：看 Claude Code 读的用户的 `$CLAUDE_CONFIG_DIR/settings.json`（cca 启动的会话里链到共享的 ~/.claude/settings.json）、
    项目的 `.claude/settings.json`、`.claude/settings.local.json` 里 command 那种钩子——做完了看 `Stop` 和认 `idle_prompt` 的 `Notification`，在等你看
    `PermissionRequest` 和认 `MATCHER` 里那几种的 `Notification`（matcher 照 Claude Code：空的、`*` 都认，只有字母、数字、`_`、`|` 的按 `|` 逐个比，
    别的当正则）。命令里、或者命令提到的脚本里有 `osascript`、`notif`（notify、notification、terminal-notifier、notify-send）、`alerter` 的算会弹；脚本是
    命令里像路径的那几段（照 sh 去掉引号，`~`、`$HOME`、`$CLAUDE_PROJECT_DIR`、`$CLAUDE_CONFIG_DIR` 换成真的；只读普通文件的前 256 KB，有 NUL 的程序文件
    不看：/bin/bash 里就有 notify 这个词）。维护者的 `cca-notify-*.sh` 名字里就有：它们在的时候 cca 不弹，删掉以后 cca 弹。系统级的 managed-settings.json、
    插件带的钩子不看：那样弹了两次的，把 `popup` 设成 false。不在宿主里、用户自己的钩子会弹在等你时，PermissionRequest 不记那一句
  - Claude Code 自己往终端里写的提醒（它的通知设置，iTerm2、Ghostty 这些认得的终端会弹）和 cca 弹的会不会一起来：Termius 里核对过（3.8.0-beta.4，拿掉用户自己会弹的钩子以后新开的会话：只弹 cca 的一条）；iTerm2、Ghostty 里还没核对
  - 个人钩子还在调 `cca remote notify` 的话，同一件事会来两条一模一样的：宿主 10 秒以内只推一次（`NOTE_SAME`）。装了带这些钩子的版本以后，个人钩子里调它的那一行可以去掉
- Codex、Antigravity 的通知（「做完了 / 在等你」，和上面 Claude Code 的是同一种 `NOTIFY`，字照那几种写；和它一样在这台 Mac 上也弹一个）：
  - Codex：交互的会话（`codex.rs` 的 `codex_interactive`：用户参数里头一个不是选项的不是 `CODEX_BATCH` 里的子命令，前面没有 --version、--help；
    resume、fork、agents 算，带值的选项照 `CODEX_VALUES` 跳过它的值）启动时在用户参数前面加 `-c notify=["<cca>", "_remote-hook", "--codex"]`
    （`codex_launch_args`，经 bash 的 `py launch-args 键 [--hosted] -- 用户参数` 进 `LAUNCH_ARGS`；用户自己的 -c 排在后面，同名的照用户的）：一轮做完了
    Codex 起它，JSON（`{"type": "agent-turn-complete", "cwd", "last-assistant-message", …}`）加在最后，`hook.rs` 的 `codex_hook` 推
    「Codex 做完了」+ 最后一条回复的第一行（`line`、`clip`，同 Claude Code；没有时「这一轮做完了」）；状态栏里的本次金额开着时
     `"--codex"` 后面再跟 `"--run", 账号目录名, cca 的进程号`，推完再照会话记录算本次（docs/dev/cost.md「状态栏里的本次金额」）。账号的 config.toml（一般链到共享的那一份）里
    有用户自己的 notify（字符串数组）时经 `--then <它的 JSON 数组>` 接着起它（同一份 JSON 加在最后，不等它）；有但不是字符串数组、config.toml
    读不了时什么都不加（不顶掉它）。放进会话宿主时（`--hosted`：bash 的 `HOSTCMD` 不空）再加 `tui.notifications=["approval-requested",
    "plan-mode-prompt", "async-question"]`、`tui.notification_method="osc9"`、`tui.notification_condition="always"`（`CODEX_NOTIFY_TUI`）：
    Codex 在等你的这三种往终端里写 OSC 9（不管终端在不在前台），宿主（`host.rs` 的 `osc_note`，只认 `meta.tool` 是 codex 的会话里整条的
    通知序列）认出来（`vt.rs` 的 `osc_note_text`：OSC 9 的字、OSC 777 notify 的正文；`9;数字` 开头的是进度条这些，不算）、换成中文
    （`codex_osc_note`，照 0.172.0 的写法：`Approval requested: 命令` →「Codex 要你确认」+「运行：命令」，`Codex wants to edit 文件` /
    `N files` →「改文件：名字」/「改 N 个文件」，`Approval requested by 服务器` →「用 服务器」，`Plan mode prompt: Implement this plan?` →「Codex 等你批准计划」，
    `Plan mode prompt: 小标题`（计划模式里的提问）、`Question: 问题`（异步的提问）→「Codex 在问你」，认不出的「Codex 在等你」+ 原话；`Agent turn complete` 不推：notify 推过了），推出去（`emit_note`：和
    `NOTIFY_REQ` 同一套清理、限流、去重；Codex 报自己的状态时先压着，停下来等你一会儿了才推：下一条）。原来的序列不给接入方（它们收到推出去的那一条，不然弹两次）；这台 Mac 上弹着（`popup` 开着）时也不给启动它的
    终端（弹了的、不推的、刚推过一模一样的、一下子太多的都不给：不然它认得这种序列的话自己再弹一次），不弹（关着、osascript 起不来）时照给（压着的到点了才给）。不放进宿主时不加 tui.*：用户自己的终端提醒照旧——这时 Codex 在等你的 cca 看不到，只有终端自己的提醒。
    这台 Mac 上不弹（config.json 的 `popup` 是 false，或者不是 macOS）、又不放进宿主时什么都不加；打印（exec）、子命令、--version 不加。
    这个版本的 codex 不认这几个 -c 时不加（不认的值 codex 直接报错退出）：`codex_probe` 带着它们问 `features list`（`CODEX_NOTIFY_PROBE`、
    `CODEX_NOTIFY_TUI`），报错退出就不带它们再问一次，`probe.json` 记 `notify`（和开关反过来：问不出来是 false，加不加通知不能让会话起不来；
    以前的缓存没有这一项，重新探测一次）
  - Codex 另起的会话做完了不推（`hook.rs` 的 `side_turn`，2026-12-01）：Codex 自己另起的会话做完了也起同一个 notify（`thread-id` 是那个
    会话的）。`thread-id` 在会话库里（`state_N.sqlite` 的 `threads`，有几个版本时看最新的；库在 `CODEX_SQLITE_HOME`——cca 启动的都指向
    ~/.codex，bash 的 `codex_env`——没有时 ~/.codex；`codex.rs` 的 `thread_row`（同一次也查 `name`：上面「会话的内容简介」）：`sqlite3 -batch -bail -readonly`，等锁最多 1 秒，编号经
    stdin 给）的 `source` 是 `{"subagent": …}` 的：派出去的子代理（`thread_spawn`：派它的会话接着干，做完了会说）、它自己内部的（`other`：
    guardian 审批；`memory_consolidation`、`compact`）不推，`/review` 的（`review`）、认不出的照推。库里没有这一行的只认生成标题的那一个
    （每个新会话交第一句时另起、不进库，回复是只有 `title`（字符串）的 JSON：`title_reply`），别的照推；库读不了（没装 sqlite3、太旧的不认
    `-readonly`、被占着）时也只认这一种：不能因为读不了库就什么都不推
  - Codex 在等你的先压着，停下来等你一会儿了才推（`host/codex_wait.rs`，2026-12-01）：notification_condition 是 always，Codex 要你确认、问你的时候
    别的活照样在干，原来认出来就推：人就在终端前、马上答了的也推，一会儿一条。Codex（0.172.0 起）往终端里报自己的状态，OSC 7501
    （`ESC ] 7501 ; state=working|blocked|idle|done|error : app=codex [: kind=permission|question|auth] ST`，变了才写，退出、把终端交给别的程序时
    `state=clear`；它的 `terminal_program_status.rs`、`desired_program_status`：有确认框、计划模式里的提问没答时是 blocked；计划的选择框、
    异步的提问不算：这一轮做完了还没人答，报的也是 done。真的 0.172.0 上看过，见下面「实测过的真 Codex」）。
    宿主记下来（`vt.rs` 的 `osc_state`，这条序列原样给各处），报过的话认出来的通知先压着，等什么看是哪一种（`hook.rs` 的 `Until`）：
    - 要你确认的：Codex 报 blocked 满 `CODEX_NOTE_WAIT`（6 秒，同 agy 的 `AGY_ASK_WAIT`；测试用 `CCA_CODEX_NOTE_WAIT` 调短）才推，这之前报回
      working（答了）、不干活了就不推。Codex 先写通知、同一帧才报 blocked：通知来的时候还是 working，压着等
    - 批准计划、问你的、认不出的：不在干活（idle、done、blocked）满 6 秒才推，这之前又干上活了不推。异步的提问它一边问一边接着干，这一轮
      做完了才开始算。这几种答了 Codex 不一定接着干活（计划选了不实施、异步的提问答了），答没答看不出来
    - 有人打字（启动它的终端、接入方的 `INPUT`：`vt::typing`，鼠标上报、焦点进出、终端对查询的回答不算）：人就在跟前。要你确认的从这时起重新算（答了它会
      接着干活：看得出来）；别的几种压着的不推了（打了字就是看到了）。这一段等也重新算
    - 一段等（状态没变、没人打字）只推一条：推过以后再来的不推。压着的时候又来一条：换成新来的，还从头一条算起（一条接一条来时不至于一直推不出去）
    - 一轮做完了还停在等你决定上（notify 推来「做完了」时还压着批准计划、问你的：`absorbs_done`）：「做完了」宿主咽下，回 `NOTIFIED`，钩子也
      不弹（`deliver`：`notify_host` 是 Ok(true)）；到点只推压着的那一条，一件事一条（以前先「做完了」、6 秒后再来一条）。notify 和这一轮的
      最后一帧（报 done，批准计划的那一句也在这一帧里）谁先到说不准，真的 0.172.0 上两种先后都有（差几到二十毫秒）：宿主收到「做完了」先留着
      连接（`done_reqs`），咽得下就马上回；最多等 `DONE_SETTLE`（0.5 秒，比 `notify_host` 等回话的 1 秒短），还不是的照推、什么都不回（钩子
      自己弹）。所以报状态的 Codex 的「做完了」晚半秒。换版本时：旧版的宿主什么都不回，新版的钩子照弹；旧版的钩子不看回的什么，照弹
    - 到点了照上面推、弹（`codex_tick`，主循环到点就醒）；不弹时原来的序列这时才插给启动它的终端，等会话的输出不在一条序列、一个字的半中间
      （`Scanner::idle`、`attach.rs` 的 `mid_char`）。客户端退出了压着的不要了。没报过状态的（旧版本；老的 VTE 终端里 Codex 不报）照旧当场推
  - Antigravity：状态栏的命令（accounts.md「agy 的套餐」）带着会话标记：`cca _agy-statusline 账号目录名 会话标记 [--pid 进程号 [--quiet]] [--then 命令]`（`--pid` 见 cost.md「状态栏里的本次金额」；会话标记一次启动一个，
    16 个十六进制字）。agy 状态一变就起它（最多 300 毫秒一次），`agy.rs` 的 `agy_turn` 拿这一次的 JSON 和这个会话上一次的比（`turn_step`），
    该推的先排上，等一会儿再推：
    - `agent_state` 是 working、tool_use、reviewing 时算干活。干过活以后停下（回到 idle、到了 error），后台没事、也不在等你确认时排上
      「Antigravity 做完了」/「Antigravity 出错了」（正文是会话的标题：`conversation_title` 或按 `conversation_id` 从 `annotations/<会话 id>.pbtxt`、`conversation_summaries.db` 读到的：状态栏的 JSON 里没有最后一条回复；没有标题时「这一轮做完了」
      「这一轮没做完」）；`tool_confirmation_pending` 变成 true 排上「Antigravity 在等你」+「要你确认一个操作」；问你问题（ask_question 工具，
      问题和选项弹在终端里）时排上「Antigravity 在问你」+ 第一个问题（`question_body`，和 Claude Code 的 AskUserQuestion 同一种写法，不止一个时
      「（一共 N 个问题）」）。会话头一次（还没有上一次）只记下
    - 问你问题看会话库（`agy.rs` 的 `asking`）：agy 问你的时候 `agent_state` 是 tool_use，状态栏的 JSON 里没有别的说法（`tool_confirmation_pending`
      不变、没有别的字段），等你答的时候也不再画状态栏（下面「实测过的真 agy」）。所以状态栏是 tool_use 的那一次读这个会话的库（`cost/agy.rs` 的
      `waiting_question`，同折合金额的只读办法，最多等 2 秒）：最后 4 步（`ASK_STEPS`）里有 status 是 9（WAITING）、metadata 的 4（这次工具调用：
      {1 调用编号, 2 工具名, 3 参数的 JSON}）的工具名是 ask_question 的，就是在问你，参数里的 `questions` 写成正文，记进 `agy-turns` 的 `q`。
      等着的是别的工具（确认框）不算（那是 `tool_confirmation_pending` 的事），再往前撂下没答的（agy 退出了）不算。agy 画这一次状态栏以前那一步
      已经写进库了（实测 3 次都是）。答了以后 agy 又干活，状态栏画 working，排着的「在问你」撤掉。没装 sqlite3（Linux 上可能）、读不了库时还在
      tool_use 就照上一次记下的（不因为读不了撤掉排着的）。不在 tool_use 的不读库（状态栏最多 300 毫秒画一次）
    - 后台有事时停下不算做完（`agy_bg`：`task_count` 大于 0——在跑的后台任务；`subagents` 里有 status 是 running 的；`pending_input_count`
      大于 0——排着的消息）：不排，干的活记着，都完了再停下时才排。agy 等后台的命令、子代理的时候会停下，它们完了接着干
    - 排上以后等一会儿（`AGY_DONE_WAIT` 30 秒、`AGY_ASK_WAIT` 6 秒），还是排着的那一条才推：这中间又干活了、后台有事了、要你确认了，排着的
      做完了 / 出错了撤掉（干的活留着：再停下时再排）；确认框没了，排着的在等你撤掉。每排上、撤掉一次编号（`mark`）加一。等的是状态栏的命令起的
      另一个进程（`spawn_waiter` → 辅助程序的 `agy-turn-wait 账号目录名 会话标记 编号 done|failed|ask [会话宿主的编号 | 进程号.启动时间]`：自己
      一个会话、标准输入输出都接 /dev/null、不等它，状态栏的命令照样马上返回，agy 5 秒杀掉状态栏的命令时也轮不到它）。它醒来时读这个会话记下的
      状态（`still_due`），编号、种类都对得上才推（标题、文件夹用最新记下的）。起不来、`CCA_AGY_NOTE_WAIT`（测试用：两种都等这么多秒）是 0 时当场推
    - 到点时会话已经结束了的不推（`to_deliver`）。凭什么认这次会话，状态栏的命令先找好交给等着的进程（`waiter_session`：它已经不在会话下面了）。
      放在会话宿主里的交宿主的编号（`host_of_me`）：宿主已经不在了时都不推，这台 Mac 上也不弹（`hook.rs` 的 `deliver_to`）。不在宿主里的
      （套在会话里另起、自己没放进宿主的那一次也算不在：下面「推到哪」）交登记了
      这次会话的 cca（`session.rs` 的 `cli_run_among`：往上各层父进程里头一个在这个账号目录里有登记 `cli-<进程号>.json` 的，写成
      `进程号.启动时间`；登记见 usage.md「命令行会话登记」）：登记没了（agy 一退出 bash 的 `session_close` 就删）、换成了别的一次的，或者登记还在、
      进程没了（cca 被 `kill -9`）就不弹（`cli_run_over`；问不到进程时看不出来，照弹）。两样都没有的（不是经 cca 启动的、当时登记不了的，换版本
      以前起的等着推的进程）照旧只看排着的
    - 为什么会话结束了不推：2026-12-07 这台 Mac 上有个放在宿主里的 agy 会话分几步做一件事，每一步让脚本一个接一个地另起 agy 会话（开场白里
      给任务，`CCA_REMOTE=0`，做完就让它退出）。另起的每个会话停下以后 1～9 秒就退出了，30 秒后照样各推一条「Antigravity 做完了」，一天近
      30 条：它的状态栏命令往上找到的是外面那个会话的宿主（宿主还在），推给了接着外面那个会话的手机，这台 Mac 上也弹，看着像外面那个会话
      每做完一步推一次。两处一起改了：套着另起的那一次不算外面那个宿主的（下面「推到哪」的 `host_in`），不在宿主里的会话到点时照登记看
      结束了没有。同一个会话里分步做的本来就没多推：拿会话库里每一步的时间、`agy-turns` 的编号、系统日志里 osascript 起的时间对着看，
      等后台的命令（55 次）、定时器（8 次）、子代理（2 次，等了 220 秒、35.5 秒）时停下都没弹（`agy_bg` 认的那几项状态栏是给的；没有录下
      状态栏的 JSON）。Claude Code、Codex 的「做完了」是会话还开着时当场推的，没有「退出以后才推」这一种
    - 为什么要等：2026-11-27 这台 Mac 上一天推出去的 65 条「Antigravity 做完了」有 49 条推在一轮的中途（对着 agy 的日志看，之后没有新的消息
      也接着干了）：推了以后 1～176 秒又干活，其中 38 条不到 30 秒；同一次执行里状态栏也会说 idle（推了以后几秒 agy 又调了工具和模型）。停得更久的
      多半在等后台的事（上一条）。等一会儿再推随 3.7.12 发布
    - 上一次记在账号目录的 `agy-turns/<会话标记>`：一行 JSON（`state`、`ask`、`worked`（排上以后干过活没有）、`due`（排着的：done、failed、
      ask 或 null）、`mark`、`topic`（会话的标题，最多 400 个字）、`cwd`；有 `conversation_id` 时还记 `conv`、`stamp`，盘上摘要没变就不重读；在问你时还记 `q`（问题的正文）），目录 700、文件 600、原子写；新的会话头一次记的时候删掉一天以前的。
      3.7.11 及以前写的一行「状态 在不在等确认 推了以后干过活没有」接着认（换版本以前启动、还开着的会话）。没有会话标记的旧写法（更早启动、
      还开着的会话）照样认，只记套餐
  - 推到哪：`hook.rs` 的 `deliver`——在会话宿主里时（`host_of_me`）推给接着它的各处（`NOTIFY_REQ`），这台 Mac 上弹一个（`popup.rs`：
    `osascript -` 从 stdin 读脚本、字经参数（不拼进脚本：会话里的程序写的字也注入不了），`display notification`，做完了是 Glass、别的是 Ping；
    通知中心里归在「脚本编辑器」名下，第一次可能要在系统设置里允许它）。宿主自己认出来的（Codex 的 OSC 9）宿主弹（`popups`：主循环里收尸，
    10 秒还没完的结束掉，`POPUP_MAX`）。宿主不为 `NOTIFY_REQ` 弹：Claude Code 的钩子（`cmd_remote_hook`）、Codex、agy 的 `deliver` 自己弹过了；宿主回了 `NOTIFIED` 的
    （上面「一轮做完了还停在等你决定上」）`deliver`、`deliver_to` 不弹。
    套着另起的会话不算外面那个宿主的（三种工具一样）：会话里的脚本、工具再起一次 cca（不在终端里，或者 `CCA_REMOTE=0`：自己没放进宿主），
    它的工具起的钩子、状态栏命令往上也找得到外面那个会话的宿主。`host_of_me`（`host_in`）只认宿主直接起的那个进程下面的（宿主起的工具；
    远程启动的会话是无头的宿主起的 cca）：再往下的各层里有登记了命令行会话的 cca 时（`session.rs` 的 `cli_run_live_among`：三种工具的账号目录里
    找 `cli-<进程号>.json`，启动时间和进程的对得上才算；宿主下面平常只有工具自己，不用找），这个进程在另起的那一次里，当不在宿主里——
    通知不推给接着外面那个会话的各处（这台 Mac 上照弹），内容简介、本次金额的 `hs` 也不记到外面那个会话头上。
    config.json 的 `popup` 设成 false 时都不弹（每次现读，`popup::on`）；不是 macOS 时不弹。副标题和 Claude Code 的一样（`subtitle`：
    `CCA_ACCOUNT` 括号前那一段 · 文件夹的名字；Codex 是 notify 的 `cwd`、宿主的工作目录，agy 是状态栏 JSON 的 `cwd`）
  - 实测过的真 Codex（2026-12-01，0.172.0，登录了的账号，装好的 cca 照常启动、包装脚本把它放进新编的宿主，`script -r` 录下 Codex 原样写的、
    expect 照真终端回查询并按状态操作，五轮，第五轮是改好以后的）：
    - OSC 7501 的先后：起来 idle → working（自己干两三秒）→ idle；交一句 → working；要你确认时 OSC 9 和 `blocked:kind=permission` 同一帧，
      确认了 → working；计划模式里的提问 `Plan mode prompt: 小标题` 和 `blocked:kind=question` 同一帧；异步的提问 `Question: 问题` 在 working 时来，
      这一轮做完了没人答报的是 done，一直没有 blocked；计划的选择框 `Plan mode prompt: Implement this plan?` 和 done 同一帧；在输入框里打字、
      按 Esc 关掉选择框时 done → idle；退出时先问一次 DA1，再 `state=clear`
    - 查终端只在起来（`CSI ? u`、`CSI c`、`CSI 6n`、`OSC 10` / `11 ; ?`）和退出（DA1）时，干活中间没有（0.174.0 起窗口改了大小也问一次 `CSI 6n`）；
      终端的回答不算打字（`vt::typing`，4.0.7 起；以前算，那时也碰不到压着的通知）
    - 宿主推的时间：停下来等你、做完了以后 6.01～6.02 秒；确认得快（1 秒）的不推；中途按了方向键的从最后一次按键算起；异步的提问没人答时
      做完了 6 秒推，干活中间按过键的不推；计划的选择框按 Esc 关掉的不推
    - 维护者的 config.toml 是 `approvals_reviewer = "auto_review"`：要提升权限的命令交给 guardian 子代理判（`state_5.sqlite` 里 `source` 是
      `{"subagent":{"other":"guardian"}}` 的会话），不写 OSC 9、不报 blocked；guardian 那几轮不起 notify。要人确认的那条路得 `-c approvals_reviewer="user"`
    - 生成标题的那一个：每个新会话交第一句时 Codex 另起一个会话（不进 `state_5.sqlite`），它做完了也起 notify（`last-assistant-message` 是
      `{"title":"…"}`，`thread-id` 不是主会话的；比主会话那一轮先到、晚两三秒到的都见过）：以前推出一条「Codex 做完了 | {"title":…}」，现在
      认出来不推（上面的 `side_turn`）
    - notify 和这一轮最后一帧的先后：notify 被调起比那一帧早一两毫秒、晚三到二十毫秒的都有（两次录的各一种）。这一轮做完时有计划的选择框、
      没答的异步提问的，以前先「做完了」、6 秒后再来一条
    - 第五轮（notify 也交给新编的辅助程序）：普通一轮的「做完了」比 notify 晚 0.6 秒弹（`DONE_SETTLE`）；生成标题的不推；异步的提问没人答，
      done 以后 6.02 秒只推「在问你」；计划的选择框 6.02 秒只推「等你批准计划」
  - 没核对过的（要登录了的真会话，每次另问）：子代理（`spawn_agent`）要你确认时 Codex 报不报 blocked、它做完了起不起 notify（起的话照会话库的 `source` 不推：维护者的库里有 44 行
    真的子代理 `{"subagent":{"thread_spawn":{"parent_thread_id",…,"agent_path","agent_nickname",…}}}`，2026-12-01 对过写法；notify 带的是不是
    子代理自己的 `thread-id` 没实测）；agy 真的状态先后（一轮中途会说 idle 是拿日志和
    推出去的时间对出来的，没有录下真的状态栏 JSON；等后台的命令、定时器、子代理时停下不推是 2026-12-07 拿会话库和弹出来的时间对过的，见上面
    「为什么会话结束了不推」）、后台的事完了 agy 没接着干时
    状态栏还起不起（不起的话那一轮的「做完了」就不推了）
  - 实测过的真 agy（2026-12-13，1.5.30，离线：临时的数据目录里造一份登录（agy-offline-lab）、`AGY_LLM_GATEWAY_URL` 指到本机的假网关，模型回
    一次 ask_question 的调用；状态栏的命令把每次的 JSON 和那一刻会话库里最后两步记下来）：状态栏依次是 idle → tool_use（问题弹出来，JSON 里没有
    `tool_confirmation_pending`）→ 20 秒等你答的时候一次都没画 → 答了 working → idle。会话库里那一步是 step_type 132（GENERIC：CLI 的工具都是它，
    ask_question 不是 138 那个 ASK_QUESTION）、status 9 WAITING（metadata 里还记着 1 PENDING → 2 RUNNING → 9 的先后），答了变成 3 DONE、后面接一步
    回复（15）；枚举的名字和号是从 agy 带的 protobuf 描述里对出来的。设了 `AGY_CLI_OSC7501=on` 时 agy 往终端里报 OSC 7501（`state=working|blocked|
    idle|done : app=antigravity [: kind=question] [: msg=base64]`：问你时 `blocked:kind=question`、msg 是问题，做完了 `done`、msg 是最后一条回复；
    头一回起来的设置页也报 `blocked:kind=question`、msg 是 Finish setup）。平常的会话不用它：只有放进宿主的会话看得到，状态栏的命令放不放进宿主都在；没有人看着的（定时任务的、协作的队员）才开着它（schedule.md「会话里」）

### 和直接运行不一样的地方

- Ctrl-Z：客户端在自己的会话里，pty 上的进程组没有管作业的 shell，SIGTSTP 会被内核丢掉（给自己发的也一样）。实测 vim 9.1：按了 Ctrl-Z 它离开备用屏幕、发 SIGTSTP、没停下来，马上又进备用屏幕重画一遍，等于没按。客户端用 SIGSTOP 把自己停下时宿主跟着做（还原终端、连同 cca 一起停下，`fg` 回来再让它接着跑；启动的终端不在了就马上让它接着跑）。真的 claude / codex 按 Ctrl-Z 是哪一种还没核对（要登录了的会话）
- 实测过的真客户端（2026-11-20，Claude Code 2.1.328，临时 HOME、没登录、不联网，只到它报连不上就退出的那一屏）：直接运行和在宿主里运行输出的字节数一样；它启动时发的查询是 `CSI c`、`CSI ? u`、`CSI > 0 q`、`OSC 11 ; ?`、`OSC 7501 ; ?`，都认成了查询。交互界面（后接入、重画、多个终端）是用 vim 验证的：后接入的终端先收到模式、再是回放，vim 跟着窗口大小重画，断开时终端回到原样
- 关了终端会话能不能活下来看终端和系统：宿主不理 SIGHUP，但有的终端关窗口时会再发 SIGKILL，Linux 上 logind 的 `KillUserProcesses=yes` 会在退出登录时杀掉整个会话的进程。都还没实测（M4）
- 设备统计（`presence.rs` 的 `presence_scan`）算命令行会话闲置了多久，原来只看 cca 那个进程所在终端的读写时间。会话在宿主里时
  启动它的终端可能已经没了（那样会一直算在用），别的机器上的输入也不经过那个终端：宿主收到输入、客户端有输出时碰一下会话说明的
  修改时间（最多 5 秒一次），设备统计认出登记的 cca 进程有个子进程是宿主（`local::activity`：宿主的进程号 → 说明的修改时间），
  取终端和它里面晚的那个

## 普通屏幕（4.0.2）

2026-12-06 维护者定的：手机上拖着看 Claude Code、Codex 一顿一顿，Antigravity 不卡——它不进全屏（备用屏幕），输出留在终端自己的回滚里，手指拖的是
SwiftTerm 本地的回滚；Claude Code、Codex 在全屏里，往回翻由程序自己做，每一下都要隔着网络等它重画（ios.md「滚动」）。所以让它们也不进全屏：
- 哪些会话：远程启动的总是（`CCA_REMOTE_HOSTED`，launch.md「起的会话」）；终端里启动的照开关 `cca remote inline on|off`（config.json 的 `remote_inline`，默认关，
  关着时不写这一项；`cca remote` 开着时说一句）。Mac App「远程会话」页的开关、手机的远程管理（MANAGE 的 `inline`）也是它（PROTOCOL 9.1、9.2：`remote list --json` 的 `inline`）。
  只管之后启动的会话；判断都在辅助程序的 `remote::inline_screen()`，bash 经 `py env` 的 `ACC_INLINE` 给 `py launch-args` 带 `--inline`
- 三种工具各自的做法：
  - Claude Code：cca 自己的 `--settings` 里加 `"tui": "default"`（共享的设置里写着 `"tui": "fullscreen"` 也盖得过；Claude Code 只认最后一个 `--settings`，所以并进 cca 的那一份：`accounts.rs` 的 `run_args`）
  - Codex：`--no-alt-screen`（`codex.rs` 的 `codex_launch_args`；新版才有：`codex_probe` 照 `codex --help` 里有没有它记成 `probe.json` 的 `inline`，没有的照旧全屏；用户自己带了的不重复加）
  - Antigravity：本来就不进全屏（`altScreenMode` 默认是 `default`）；用户共享的设置里写了 `"always"` 时 cca 的 `--settings` 里改回 `"default"`（`agy.rs` 的 `agy_launch_args`；
    值写错了 agy 报错停下，只用它认的 `default`、`always`、`never`）
- 手机上（iPhone、Android 的 App）：终端留 5000 行回滚（Mac App 10000 行；SwiftTerm 默认 500，Android 的 xterm.js 原来照它也是 500），拖着看的就是它（`SizedTerminalView.scrollTarget` 是 `native`：程序没开鼠标上报、不在备用屏幕）。
  程序自己滚的几块（Claude Code、Antigravity 的 /btw，评审的窗口，Codex 翻着看的记录、/diff）不在回滚里，只收键：手指（Mac 上是指针）在它们上面时 App 照屏幕上的字认出来，替手指发它认的键
  （2026-12-31，三个 App 都有：ios.md「滚动」的「屏幕上自己滚的一块」）。`cca remote attach` 那头是电脑的终端，键盘按得到 ↑ ↓；网页端的按键条上也有，拖不了。
  接入时的回放按写的时候会话多大一段一段给（上面「后接入的看到什么」：HELLO 的标志 8、`PAST`）：App 的 `SizedTerminalView.past` 只改 SwiftTerm 终端的行列再画（不用 SwiftTerm 的
  `resize(cols:rows:)`：它接着软复位，回放里设好的模式会丢），最后一段是会话现在的大小，SwiftTerm 照现在的宽度重新折行：会话照电脑的宽度写的历史在手机上不错位。
  Android 照着做：`TermView` 先跟页面说 `P 列 行`，`term.js` 只改 xterm.js 的行列再画（排进 xterm.js 的写队列：它的 write 过一会儿才解析；android.md「终端」）。
  还没接上终端时到的照先后攒着（`TerminalSession` 的 `pending`，带着各段的大小）。`cca remote attach`、Mac App（它的终端里跑的也是 attach）、网页端不说这个标志，照旧收一整段
- 测试：回归 3e（开关的命令、`--json`、Claude Code 的 `--settings`）、Codex 的 `--no-alt-screen`（假 codex 的 `codex_alt`：帮助里有它）、agy 的 `altScreenMode`；`remote::vt` 的
  `ring_keeps_the_size_each_part_was_written_at`；`tests/remote_relay.rs` 的 `a_phone_takes_the_size_when_it_attaches`（分段的四段、没说要分段的照旧一整段）；KitTests 的 `Frame.pastPart`
- 没验证的：真机上拖着看；真的 Claude Code 在普通屏幕里改了窗口大小怎么重画（会不会整个重印一遍）、Codex `--no-alt-screen` 时窗口变了已经插进回滚的历史怎样

## 局域网直连（4.0.2）

2026-12-06 维护者定的：默认开，三端都有开关（`cca remote lan on|off`，config.json 的 `remote_lan`；Mac App「远程会话」页、手机的远程管理 MANAGE 的 `lan`），关着时一个端口都不开。
手机、别的电脑和会话的那台机器在同一个局域网里时不经 Team 的服务器中转，直接连到会话的转接进程：少走一趟公网，打字、拖着看更跟手（上面「普通屏幕」）。
辅助程序在 `remote/lan.rs`（宿主这头的 `Lan`、接入这头的 `dial`）和 `link.rs`（`Link::direct`），手机上在 CcaRemoteKit 的 `Lan.swift`、`RemoteClient.link`（Android 的 `android/kit` 是同名的 `Lan.kt`、`Client.kt`）。
- 宿主这头：每个会话的转接进程在这台机器物理网卡的私有 IPv4 地址上各开一个端口（系统给的，最多 4 个；虚拟网卡 `virtual_iface`、容器和虚拟机的网桥、苹果设备之间的
  直连网卡 `NOT_LAN` 不开），写进会话的说明的 `lan`（封给各个配对的，只看的也给；服务器看不到），10 秒看一次开关和地址（换了 Wi-Fi、插上网线），变了隔 1 秒再报一次说明；
  开关关了十几秒内关掉端口、说明里不再写。这台 Mac 开着防火墙（`socketfilterfw --getglobalstate`，认不出的说法算开着）时不开：cca-core 是 ad-hoc 签名的，一开端口防火墙就
  弹窗问要不要允许传入的连接，每次更新以后还要再问；只在要开新端口时问，开着的 5 分钟后再问。Linux 上不看防火墙（挡住了的话接入那头连不上，照旧经服务器）
- 连上来的先说握手的第一段（hello，52 个字节，和经中转时一样，没有开场白那一行）：转接进程不分子进程，非阻塞地读完（最多等 3 秒，同时最多留 8 条），是允许接入的配对、
  版本对、子进程的名额也够才分出子进程接着握手（`relay::handshake_host_from`），之后和经中转接入的一样（`bridge`）。
  别的（不是 hello、不认识的配对、太慢）什么都不回就关：不回「不认这个配对」那 4 个字节——局域网里谁都连得上来，不告诉它这台机器认不认这个配对
- 名额（`link.rs` 的 `room`）：直接连上来的另算，10 秒里最多分出 4 个（`DIRECT_PER_10S`），同时转接着的（连同还在握手的，会话共享给的不算）到了 `MAX_KIDS` 个也不分；分出不到 `YOUNG_FOR` 秒
  （握手最多 `relay::HOST_WAIT` 5 秒，一个字节一个字节慢慢说的也到点不等，再留几秒收走它）的不算进经服务器接入的 `MAX_KIDS`。同一个局域网里有人拿着偷看到的配对编号
  （hello 是明文）一直连，只挤得掉直接连的（照旧经服务器），挤不掉经服务器的接入
- 接入这头：`cca remote attach`（Mac App 的终端里跑的也是它）、`cca remote rename`、iPhone、Android 的 App。说明里的地址有和自己的哪块网卡（虚拟网卡不算；iPhone 上只认 `en`、`bridge`、
  `lo`，Android 上只认 `wlan`、`eth`、`ap`、`swlan`、`rndis`、`lo`）在同一个网段里的，先直接连：辅助程序连 0.8 秒、握手 1.5 秒，手机一处地址合起来 2.5 秒；没成就照旧经服务器，这个进程（手机上是这台电脑）一分钟里不再先试。
  握手和经中转的一模一样，宿主照样先证明它有配对的密钥：同一个网段里的别的机器（别处的同一个网段、冒充的）证明不了，接入方什么都不再发给它。`cca remote attach` 直接连上时说
  「在同一个局域网里：直接连上了，不经服务器中转」；手机终端的菜单里写着「局域网直连」或者「经服务器中转」。手机列会话时记下说明里的地址（`RemoteClient` 的 `lans`），
  没问到服务器时留着上一次的：服务器连不上、电脑就在这个局域网里时照样接得上。接入还没列到的会话（刚远程启动的、上次列会话以后才起的）时先只列那一台电脑、
  拿到地址再接（`RemoteClient.learn`；列到了没有它说 `no_session`，和服务器说的一样，刚远程启动的照旧隔 1.5 秒再问），和 `cca remote launch` 等列到了才接一样
  （4.0.2 的 App 没有这一步，接刚远程启动的会话总是经服务器）。iPhone 上第一次直接连时系统问要不要让 App 访问本地网络（`NSLocalNetworkUsageDescription`），
  没答应的话直接连马上失败，照旧经服务器。Android 17 起（targetSdk 37）要「附近的设备」那一组里的 `ACCESS_LOCAL_NETWORK`，没同意的连接等满了才放弃：
  App 没同意时不先试、直接经服务器，有能直接连的会话时问一次（`LocalNetwork`，android.md「终端」）
- 不直接连的：网页端（浏览器开不了 TCP 连接）、进启动器的那条连接（远程启动、远程管理：启动器的说明里没有地址；起好的会话照常直接连）。服务器不知道直接连着的接入方：`relay_list` 的 `viewers`（「另有 N 处接入」）不算它们
- 测试：`CCA_REMOTE_LAN`（逗号隔开的 IPv4 地址，空的是一个都不开）换掉照网卡找的地址。`tests/kit/fleet.rs` 给每台设备设成空的：不然转接进程在这台机器真的局域网地址上开端口，
  同一台机器上的接入方都直接连过去，经服务器的那条路就测不到了；测它的用例换成 `127.0.0.1`。`lan.rs` 的单元测试（哪些地址开端口、同一个网段、防火墙的说法、直接连和握手、
  先读 hello）；`tests/remote_relay.rs` 的 `lan_direct`（照文档说话的那一头和 `cca remote attach` 直接连、不问服务器要票据，不是 hello 的、不认识的配对什么都不回，
  拿着配对编号握手说不完的最多分出 4 个、5 秒就不等了、这时经服务器照样接得上，关了开关经服务器，开着防火墙时不开）；`tests/kit/phone.rs` 的 `lan_direct_from_the_phone`（iPhone、Android 共用：ccaguest 直接连，关了开关经服务器）、
  `a_phone_launches_a_session`（刚远程启动、还没列到的会话直接连上：起的会话带着 `CCA_REMOTE_LAN`，`launch.rs` 的 `KEEP_ENV`）；KitTests 的 `Lan`、说明里的 `lan`
- 没验证的：真的两台机器、真的 iPhone、Android 手机在同一个 Wi-Fi 里（本地网络的权限、拖着看是不是更跟手）；真的 macOS 防火墙开着、关着时；Linux 上开着防火墙时

## 中转和配对（M2）

两台机器之间不直连：都连同一台服务器（一个 Team 的同步服务器，设备统计的那一台，`cca-core team-server`；走哪台见下面「每个 Team 各用各的中转服务器」），
它把两头的连接对接起来。线上的格式、
服务器的接口和限额写在 `server/README.md`「远程会话的中转」（那一节是规范，`tests/kit/spec.rs` 照它独立实现了一遍）；这里写 cca 这一头怎么做、为什么。

- 要防的是服务器自己和路上的人：它们看不到终端的内容、敲不进按键、冒充不了配对过的机器。靠两台机器配对时各存的一把密钥 P，
  服务器见不到它。只用 HMAC-SHA256（辅助程序已有的 `sha2`；Linux 那一份没有 TLS，也不加新的依赖）：通道的加密、认证、握手都是它，
  没有前向保密（P 泄露以后，之前录下的流量解得开；取消配对再配一次就换一把）。配对码 80 位，派生密钥时过 PBKDF2 65536 轮
- 用得了中转的前提：这台机器在一个 Team 里、用得了它的服务器（`relay.rs` 的 `servers`：接上了服务器、这台设备在 Team 里的密钥在、手里有验过的配置、
  没被移除；取的是 `hub_cfgs`，和设备统计同一份配置，但不看 config.json 的 `"presence": false`——那是关上报，配对是用户自己要的）。一个都用不了时
  配对说先加入或者新建一个 Team（3.6.0 以前退到维护者的那一台）。请求（配对、列表、票据）走设备统计已有的那条路：这台设备在 Team 里的密钥签名、
  curl 钉住证书公钥、直连（`presence_post`）。服务器没开中转、是旧版时那几个接口回 404，说是哪个 Team 的服务器、要管理员重新部署把中转打开（`old()`）
- 数据不走 HTTPS、不经 curl：普通的 TCP 连数据端口（票据里给的端口），连上先说一行可见的 ASCII 开场白（凭一次性的票据，
  服务器也回一行证明它认得票据），之后全是两头之间的密文。直连，不经账号的出口（辅助程序自己连，不看代理的环境变量）
- 配对（`pair.rs`、`crypto.rs`）：一台 `cca remote pair`（先 `consent remote_pair`：输入配对码的那台之后能看和操作这台机器的会话），显示
  `XXXX-XXXX-XXXX-XXXX`，等另一台 `cca remote join` 输入（bash 用 `ask` 读，经 stdin 交给辅助程序，不进命令行）。两边各往服务器放一份
  用配对码封起来的密文（指纹、随机数、机器名），取到对方的就算出同一把 P，各报一次它的编号，服务器看两边报的一样才记下这一对。
  两边都核对“密文里写的指纹”和“服务器验过签名的指纹”是同一个。配对码、P 都不发给服务器
- 配对表 `~/.cca/remote/peers.json`（600，没有密钥）：`{v: 1, peers: {pid: {fp, name, incoming, shown, at}}}`。`name` 是 Team 的服务器上那台设备的名字
  （`cca devices` 里看到的也是它；服务器上没有才用对方自己说的机器名），只是给人看的，认设备靠指纹。P 存钥匙串（服务名 `cca-remote-<pid>`、
  账户名 `pair`，64 个十六进制字符；没有钥匙串的系统是 `~/.cca/secrets/` 下的文件），经 `ks_write`：不进命令行和环境变量。
  `cca restore` 先 `py remote-forget`（全部取消、告诉服务器、密钥删掉）
- 方向（`incoming`）：对方能对**这台机器**的会话做什么。显示配对码的那台是 `control`（看和操作），输入的那台是 `none`（对方接不进来）；
  `cca remote allow 名字 control|view|none` 改。同两台机器反过来再配一次换成新的 P，以前让的照旧（于是两边都能接入对方）。
  这条规矩由**宿主那头**把关，不靠接入方自觉：只让看的，转接时在 HELLO 上加“只看”和“不算进窗口大小”，按键、改窗口大小的一个都不转
  （它的窗口多小也不该让会话跟着变；比会话小的话它那边画不全）；不让接入的不把会话告诉它（服务器也就不给它票据）。
  显示配对码的那台不再确认“是谁输入的”：配好以后说对方的名字，不对就马上 `unpair`（配对码 10 分钟、只能用一次，只有这台服务器上登记了的
  设备输入才算；App 里也是这样，配好以后提示里说对方的名字）。`cca remote peers --check` 问一下服务器，对方已经取消了的标出来；`cca remote unpair 名字` 取消
- 宿主那头的转接（`link.rs`，`remote-link <会话编号>`）：会话宿主自己**不碰网络**。有配对表时它让一个转接进程跑着（`host.rs` 的 `link_tick`：
  自己一个会话，关终端、^Z 都轮不到它；退出了过 5 秒到 1 分钟再起；它说“这台机器用不了中转”（退出码 3）就不再起）。转接进程卡住、崩了，
  会话和这台机器上的接入都不受影响。它的标准输入是宿主留着不写的一根管道：宿主不在了读到头，告诉服务器会话结束了（BYE）就退出
  - 一条控制连接：把会话的说明（工具、账号的短名字、文件夹、开始的时间、对方能做什么、账号摘要、对方结束不结束得了它——`end`：能操作的配对；会话的内容简介 `topic`：变了在这条连接上再说一遍，见上面「会话的内容简介」；没有邮箱）封给每个允许接入的配对。账号的名字以接入的这一头为准（3.6.16 起）：账号摘要（`aid`）和设备统计的一样，用这个配对的 Team 的盐算（`far::team_salt`、`presence_aid`），接入方用同一个盐把自己账号表里各个工具的账号算一遍，对得上的显示自己的别名（`far::rename`），对不上（这台机器没有这个账号、旧版 cca 没给摘要）的照那台机器说的；`remote list --json` 另给 `host_name`（那台机器说的）。摘要只在密文里，服务器看不到；同一个 Team 里的设备本来就算得出别的设备的账号摘要（设备统计），不知道邮箱的算不出邮箱。隔 20 秒说一声，
    断了按退避重连。每 3 秒看一眼配对表变了没有：变了就换一条控制连接（新票据上是新的那几个配对），不该再接着的转接结束掉
  - 服务器说有接入方来了（带一个令牌）：`fork` 一个子进程（不 exec：密钥已经在内存里，不用再传），拿令牌另连一条上去和接入方对接、握手
    （核对它有 P），然后像这台机器上的接入方一样连宿主的 socket，两头对转。一个接入方一个进程：握手是阻塞着做的，慢的、捣乱的拖不住别人。
    两个方向的帧都一个个看过再转：接入方发来的只转头一个 HELLO、INPUT、RESIZE、DETACH，和能操作的配对说过 HELLO 以后说的 `END`（只让看的不转 INPUT、RESIZE、`END`）；
    宿主发来的只转 OUTPUT、EXIT、NOTIFY、SIZE、PAST（还有 PASTED、RENAMED）——它的欢迎帧、状态里有账号的邮箱、完整的路径、进程号，不给（问状态的也不替它问）
  - 转接进程自己被强行结束时，子进程看到父进程换了就走（不然没人管着它们，配对表变了也照转）；宿主过一会儿再起一个。它停着的时候（正在和服务器换票据，会停上几十秒）
    子进程也不等它：每秒自己看一次配对表、共享的表（`Standing`），取消了、改成只看了、到期了就断开，一两秒的事。
    服务器一个劲地说“有人来了”也不跟着转：同时最多 4 个子进程，10 秒里最多分出 8 个（`room`；局域网里直接连上来的另算，见「局域网直连」，会话共享给的每个另算 2 个，见「会话共享」）。握手时等对面的每一段都有总的时限
    （`relay::read_exact_or` 的 end：宿主 5 秒，接入方经中转 10 秒），一个字节一个字节慢慢说的也到点不等
  - 辅助程序是单线程的，所以 `fork` 以后接着用自己这一份内存是安全的；子进程最后 `_exit`，不跑父进程的收尾
- 接入端（`attach.rs`）：这台机器上有对得上的会话就接它（不联网，和 M1 一样）；没有才问服务器配对过的机器上有哪些（`far.rs`），
  换票据、连数据端口、握手，之后和本机接入是同一个循环，只是路不一样（`Wire`：socket 或者加密的通道）。对面证明不了它有 P 就什么都不发。
  那边只让看时先说一句、按键不送。退出码多一个 66：经服务器接入没成（连不上、那台机器不在线、对不上密钥）
- `cca remote list` 先列这台机器上的，再列配对过的机器上的、共享给这台机器的（要问服务器：配对记在的那几台、加入的各个 Team 的、打开过的共享链接的；一个都没有就不问。没问到的原因写到 stderr，不影响前一半；
  只为了看有没有共享的才问的那几台没问到不说、最多等 4 秒）；
  `--local` / `--far` 只要一半。`cca restore` 查有没有开着的会话用 `--local`（不联网）。这台机器上的会话记下了本次的（cost.md「状态栏里的本次金额」）那一行最后带「本次 $x」（`--json` 里是 `usd`）
- 对方写的、服务器转交的文字（机器名、文件夹、账号名）显示之前去掉控制字符、限制长度（`far::clean`）
- 服务器的数据端口是一条线程管所有连接：哪一条连接上出了没料到的错只断开它自己（`Relay.oops`），控制连接上只发不收的、
  帧不对的断开；一大块小帧不逐帧挪缓冲区（`Decoder` 也是：那样是平方级的，一个接入方能拖住转接它的进程）
- 两头每 20 秒说一声（空的记录，`Tunnel::tick`），60 秒没听到对面就算断了。3.8.0 和以前的辅助程序一声都没说出去过：`Tunnel::send` 拿空的切片
  `chunks` 一条记录都封不出来（2026-11-29 改了：空的另封一条，`relay.rs` 的单元测试 `handshake_and_tunnel_over_tcp` 查它）。会话闲着时接入方一直
  听不到宿主：手机、网页回到前台时 25 秒没听到对面就当成断了重新接（维护者说的「切出去再回来会话总是断开」主要是它），一直开着看的闲了一分多钟也断开重接；
  照代码看，Mac 上的 `cca remote attach` 闲着不敲键也一样（两头的 `tick` 都没说出去，没单独试过）。新的 iOS App 接旧版 cca 的会话时还是这样
  （回来时悄悄重新接，docs/dev/ios.md「切到后台再回来」）；手机、网页那一头本来就说出去了（它们的心跳不经 `Tunnel`）
- 连接断了（网络断了、这台机器睡了一觉、服务器重启、那边的转接进程没了）接入端自己重新接上（`attach.rs` 的 `reconnect`；只有别的机器上的
  会话，这台机器上的宿主没了就是没了）。做法：
  - 断的那一条先两个方向都关掉（`Tunnel::close`：服务器和那头马上知道，不然那边还替一条死连接占着一处接入）。终端上先写一个 CAN
    （断的时候可能正写到一条序列的半中间）、把会话打开的模式关掉（`modes.undo()`：鼠标上报还开着的话，等的这一阵动一下鼠标就是一串乱码），
    再说一句“连接断了，正在重新接上…”。会话那边还没写到终端上的先扔掉（接上以后有回放），不然关模式的那几个字节排在它后面、
    终端慢的时候写不出去。终端在原始模式里，这些话自己带回车（`say_raw`：排在还没写完的后面，不经 `err!`）
  - 隔 1、2、4、8、15、15…秒试一次（`RETRY_GAP`），一共 `RETRY_FOR`（5 分钟；`CCA_REMOTE_RETRY=秒数` 能改，0 是不试、和以前一样马上退出 68）。
    每次先问一遍服务器这个会话还在不在（`far::fetch`，只问这一个配对）：那台机器没连着服务器、服务器没答就等下一次，不去换票据；
    在、连着才换票据、连数据端口、握手（`dial_far`，和头一次接入是同一段）。服务器给每台设备限了流（每 2 秒 1 次），一次试最多两个请求
  - 服务器答了、却说没有这个会话：多半是真的结束了（这台机器睡了一觉，那边早做完了），等 `MISSING_FOR`（45 秒）就不等了、说清楚。
    留这一阵是因为服务器重启、宿主那头的转接断了一下以后，会话要等那头连上来才又有（它头几次是隔 4、10、20 秒试）。分不出“结束了”
    和“那台机器掉线一分钟以上”（服务器一分钟后就不再留着它的会话）：后一种等不到，过后再 `cca remote attach`
  - 这台机器上的配对没了、服务器上的配对没了（对方取消了）：马上停，不等
  - 接上以后发 HELLO，那边照新接入的来：补模式、回放最近的输出、让客户端重画。这边认序列、记模式的状态也从头来。终端上以前的内容
    不清掉（和手动再 `attach` 一次看到的一样：一行行输出的会话里，回放的那一段会再出现一遍；全屏的界面重画以后是对的）
  - 那边这期间改成只让看了（`allow … view` 就是先把正接着的断开）：接上以后说一句，之后按键不送。用户自己要的只看（`-r`）一直算数
  - 等的这一阵：敲的键读掉不要（攒着等接上了再送会变成一串迟到的按键；每次都读到没有为止，粘贴的一大段也一样），只认断开的键；
    SIGTERM、终端被关掉照样是断开。问服务器、连、握手是阻塞着做的（合起来最多半分钟）：这一步做到一半时按的键、收到的信号，
    最迟等它做完才看到（刚接上那一下也先看一眼，按的是断开的键就不接了）。这几步出了错也不往外抛，当成这一次没问到
  - 接上不到 10 秒又断连着 5 次（`FLAPS`）就不再试；没接上的退出码都是 68，原因写在终端上（“没重新接上：…”）
- `allow … view`、`allow … none`、取消配对以后正接着的那一处是被断开的，所以也走上面这一段：改成只看的自己接回来（只看），不让了的
  试 45 秒（那边不再告诉服务器有这个会话）以后说没接上
- 部署：Team 的安装脚本默认连中转一起开（数据端口没写时照上次的、第一次从 HTTPS 那个端口的下一个起找空着的；直接在服务器上运行安装脚本时
  `--relay-port` 换、`--no-relay` 不开，记在服务器的 `.env`；team.md「安装脚本」）。云服务商的安全组里要另外放行这个端口（`cca team deploy` 说放行哪几个）

还没做的：`tests/linux.sh --docker` 的各发行版容器里不跑远程会话的测试（它们用的 `ps -p`、`pgrep -f` 在 busybox 上不一样，没试过；
辅助程序是静态链接的同一份，宿主、接入端不靠发行版里的命令，宿主机模式跑过）；重连时分不出“会话结束了”和“那台机器掉线很久”
（要服务器记下会话是怎么没的才行）；真的两台机器、真的网络上断一次还没试过。

## 界面 App（M3）

接口在 `macos/PROTOCOL.md` 第 9 节（`hello.remote`、`cca remote list --json`、配对的提问会话、界面里的终端），这里写 App 那一头怎么做的和为什么。

- cca 这一头给 App 加的：`cca remote list [--local] --json`（`manage.rs` 的 `list_doc`：没问到服务器不算失败，原因放进 `errors`；这台机器上的会话记下了本次时带 `usd`）；
  `remote end <会话的 id>` 结束一个会话（这台机器上的、别的机器上 `can_end` 的；先发 `consent.remote_end`，同意后重跑才结束，做完是 `remote_updated`；`hello.remote_end`
  告诉 App 有这一条）；`remote pair` 能在提问会话里走（`remote_pair_run`：辅助程序 `remote-pair-show` 在后台跑，它的 stdout 先是 `code 配对码`、配好以后是 `peer 名字`，
  接到只有自己能读的临时文件里；bash 把配对码发成一页只显示的字段（题号 `remote.pair`），然后一圈圈地 `gui_answer_wait … 2` 只为了 App
  取消时马上知道——读到头就 `gui_abort`，`EXIT` 的 trap 把辅助程序停掉，辅助程序收到信号告诉服务器这个配对码作废（`pair_close`），
  另一头这时输入马上知道、不用干等一分钟）；`remote join` 的提问有题号 `remote.code`；`on|off|allow|unpair` 做完发结果事件
  （`remote_updated`），配好是 `remote_paired`；`allow`、`unpair` 认配对的编号（App 一律用它，名字可能重）
- 界面里的终端就是 `cca remote attach` 跑在 App 开的伪终端上（`PtyProcess.swift`），所以远程和本机的会话、只看和操作、断开的按键、
  各种接不上的说法都和命令行是同一份代码。两处和普通终端不一样，都是实测出来的：
  - `posix_spawn` 起的进程（自己一个会话、标准输入是伪终端从的那头）在 macOS 上**没有控制终端**，窗口大小变了收不到 SIGWINCH。
    接入端开头自己认一次（`pty.rs` 的 `adopt_tty`：自己是会话的头、还没有控制终端、标准输入是终端时 `TIOCSCTTY`）。App 没法替它做：
    `posix_spawn` 没有这个动作，改用 `fork` 在多线程的 App 里不安全
  - macOS 上伪终端主的那头要等从的那头被打开过一次才能设窗口大小（之前 `TIOCSWINSZ` 是 ENOTTY）：App 先自己开一下从的那头、设好大小，
    起好进程再关（留着的话进程退出时主的那头读不到头）
- 读伪终端的线程把每一块同步交给主线程（`DispatchQueue.main.sync`）再读下一块：终端画不过来时进程自然被压住，不在内存里越攒越多。
  视图还没接上来时最多攒 4 MB，多的丢最早的
- 终端的大小由视图定：`SizedTerminalView` 每次排版完报一次现在的列数行数（SwiftTerm 自己的 `sizeChanged` 在头一次排出来正好是默认的
  80×25 时不调），`TerminalSurface` 等它停一下（头一次 50 毫秒，之后 120 毫秒）再告诉 `RemoteTerminal`：头一次是起进程（带着这个大小），
  之后是 `TIOCSWINSZ`。拖窗口时不会一路给那台机器发几十次改大小
- 终端的视图不跟着 SwiftUI 的排版重画（2026-12-08，维护者说更新以后不够丝滑）：SwiftUI 每排一次版（窗口里别处变了也排）都把同样的大小再设一遍，SwiftTerm 的
  `setFrameSize` 收到就整屏重画（4K 屏上一次 7–11 毫秒），`SizedTerminalView.setFrameSize` 大小没变就不往下传。SwiftTerm 的光标是一个子视图，程序藏起、显示光标时
  拿掉、加回（Claude Code、Codex 每画一帧都先藏后显示），照默认它的位置换成自动布局的约束：SwiftUI 放终端的那一层（`_NSConstraintBasedLayoutHostingView`）
  看到约束变了就重新量终端、整个窗口重新排版，一秒几十次，再连上面的整屏重画。`SizedTerminalView.didAddSubview` 让光标（类名 `CaretView`）不进自动布局，
  位置本来就是 SwiftTerm 设的（改窗口大小前后核对过一样；iOS 的同一处也这样）。照 Claude Code 的输出量过（连同侧栏光晕改用 Core Animation）：12 秒里 App 用的 CPU
  从 13.7 秒降到 5 秒，主线程每帧提交的中位数从 7.3 毫秒降到 3.2 毫秒。查有没有又犯：Instruments 的 SwiftUI 模板里
  `InvalidatableLeafLayoutComputer<PlatformViewRepresentableAdaptor<TerminalHost>>`、`RootGeometry` 跟着终端的输出一秒几十次
- 同步输出（DEC 2026：`CSI ?2026h` 开始、`CSI ?2026l` 结束；Codex、Antigravity 每画一帧都这样包着；Claude Code 只在它认得的终端里这样做，cca 起的交互会话
  带着 `CLAUDE_CODE_FORCE_SYNC_OUTPUT=1`（`run_account`，2026-12-09 起；用户自己设了的、设成 0 的照用户的）也每一帧都包着）：SwiftTerm 每一帧结束时把整屏标成
  要重画（`Terminal.endSynchronizedOutput` 的 `refresh`），4K 屏上一次 7–16 毫秒、一秒几十次。两个 App 的 `TerminalSurface.received` 经 `SyncFrames`
  （`ios/App/Terminal/SyncFrames.swift`，Mac App 由 build.sh 编进去，`macos/test.sh` 测）把一帧攒齐了一次交给 SwiftTerm、两个标记拿掉：它照平常只重画
  变了的行，写到一半的一帧也画不出来；开始了一直没结束的过 1 秒照原样交（和 SwiftTerm 一样），iOS 回放换段时先交。问支不支持（`CSI ?2026$p`）照旧是
  SwiftTerm 答。xterm.js（5.5）不认 2026，本来就只画变了的行，可一帧分几次到了也就分几次画：Android 的 App 经 `ui/SyncFrames.kt`（这一份的 Kotlin，
  2026-12-09）攒齐一帧、一条消息交给页面（android.md「终端」）；网页端照旧收到多少画多少
- 终端什么时候画：SwiftTerm 收到输出后攒 16.7 毫秒再画一次（`queuePendingDisplay`），150 毫秒内按过键时收到就画（`interactiveInputDisplayWindowNs`）。
  2026-12-09 量过（调试版的副本、窗口看得见，照 Claude Code、Codex 的样子输出，各 15 秒两轮；从输出到了 App 到画好交给系统）：按键的回显中位数 6–9 毫秒、
  p99 11–39 毫秒（4.0.16 是 14–23 毫秒、p99 26–33 毫秒），程序自己的输出 23–25 毫秒（4.0.16 是 15–17 毫秒：上面排版的毛病让每一帧当场整屏重画，
  画得早，主线程也忙得多）。屏幕上看到还要加系统合成、刷新（160 Hz 时一两帧）和网络
- 画终端的视图跟着 `RemoteTerminal` 活着（它的 `surface` 留着 `TerminalSurface`），不跟着 SwiftUI 的页面：换到别的页再回来画面还在、
  还接着。主窗口**关了**才断开（被挡住、最小化不算：`WindowObserver` 的 `onClose`），退出 App 也断开——没人看着的终端
  不该一直占着一处接入（会话的窗口大小还得照顾它）
- 可以同时接着几个会话（`AppModel.remoteTerminals`，按接入的先后；`remoteShown` 是正显示的那个，nil 是会话列表）：各是各的
  `cca remote attach` 进程、各有自己的 `TerminalSurface`。开着终端时页顶多出一排（`RemoteTabStrip`：「会话列表」和每个终端各一格，
  × 是断开并关掉；终端那一格只写账号的短名字——`Texts.remoteTabs`：几个开着的终端名字一样时只给这几个依次补上分得开它们的那一项（程序、
  文件夹的最后一段、机器，还分不开的补编号的前 8 位），2026-12-02 维护者要的「缩短会话的名称」，原来是程序 · 账号 · 文件夹；内容简介、程序和账号、
  机器、文件夹在鼠标停上去的说明里，`remoteTabHelp`），点哪个显示哪个，别的照样接着、照样收输出；显示菜单里「下一个 / 上一个远程会话」（⇧⌘] / ⇧⌘[，`cycleRemote`，
  连同会话列表那一格转着换；SwiftTerm 的视图不接带 ⌘ 的键，所以焦点在终端里时菜单照样收得到）。规矩都在 `attachRemote`：
  - 终端那几格能横着拖着换位置（2026-12-03 维护者要的「页顶那一排终端」拖拽重排序，3.9.6）：按住一格拖，它跟着鼠标走，别的格子往两边让出它要落的地方，
    它的中线越过哪几格的中线就落到它们那一边，松手挪过去（`AppModel.moveRemoteTerminal`）；右键「左移」「右移」也行（`stepRemoteTerminal`，到头的那一项是灰的）。
    「全部 N 个」、⇧⌘] / ⇧⌘[ 都照这个先后；先后不记（终端本来就不留到下次打开 App）。手势是 SwiftUI 的 `DragGesture`（`highPriorityGesture`，多挪 4 点才算拖：
    点一下照旧是换过去、点 × 照旧是关掉，拖起来以后这两个都不算），不是系统的拖放：拖不出窗口、不往剪贴板里放东西、拖到终端上不会敲进会话；拖了多远在滚动的
    内容的坐标里量（那一格自己在跟着动，在它自己的坐标里量会越拖越乱）。坑：量各格只量宽度（`widths`），落点照宽度和缝一格格排出来算——
    `.offset` 算进量到的位置里，松手时让开的几格挪回去的和它们排到的新位置正好抵消，量的值不变、`onGeometryChange` 不再报，记着的位置就一直是拖之前的
    （第一版这样做，第二次拖就落错了格）。拖着的那一格垫一层不透明的底（格子没有底色、正显示的那一格是半透明的玻璃，压在别的格子上时字会叠在一起）。
  - 样子（Liquid Glass，2026-12-08 维护者要的「Mac 终端标签条改成玻璃」）：格子本身只有字（正显示的是正文色、加粗，别的是灰字；鼠标指着时垫一层淡底，
    看得出点得了），正显示的那一格背后垫一块玻璃，换一格时这块玻璃从原来那一格滑过去（`matchedGeometryEffect`，动画只在 `motionAllowed` 时走）；
    「全部 N 个」是和正显示的那一格一样高的玻璃胶囊（系统的玻璃按钮是圆角矩形、矮一截）。那块玻璃不放进 `GlassEffectContainer`：终端那几格在横着滚的 ScrollView 里，容器画的玻璃不一定照它裁，滚出去的会露在外面。
    浮着的提示（`ToastHost`）在终端接着时浮在终端那一块的顶上、照深色画（不压着上面这一排和最下面程序的输入框；`ToastHost.overTerminal`），断开了的照常在详情那一栏底下。
    命令行没有这一排：`cca remote attach` 一个终端接一个会话，标签页是终端程序自己的；iPhone 上一次只显示一个终端，iPad 分栏里那几格能对调（ios.md「App」）
  - 一个会话在这里只开一个终端：已经接着、要的又是同一种接法（操作 / 只看）就换过去，不再接一次（再接一次只是在那边多占一处）；
    它的终端已经断开、结束了，或者换一种接法：原地换成新的，原来的断开
  - 最多 `remoteTerminalLimit`（100）个（3.7.10 起；以前 8 个，下面「一台设备 100 个会话」）：每个是一个进程、在会话那边占一处接入；接着别的机器的那些断线时各自重试，
    都要问服务器，而服务器给每台设备限了流（每 2 秒 1 次）。开满了说一声、不接
  - 关掉正显示的那个：换到它旁边的一个，一个不剩才回到列表。主窗口关了、退出 App：都断开
  - 没在显示的终端不在窗口里，它报给会话的大小停在上次显示时的（和换到别的页一样）：这期间改了窗口大小，要等换回它才重报。
    写剪贴板（OSC 52）本来就只认正看着的那一块，没在显示的不会动剪贴板
- 那一排放不下时（终端多了、窗口窄）：「会话列表」钉在最左边，终端那几格横着滚，被挡住的那一头淡出去（`TabEdges`，照
  `onScrollGeometryChange`）；正显示的那一格总是滚到看得见的地方（接入、换、关掉一个以后：`reveal`，两边各多留出淡出的那一截，不然它有半格在淡出里）；
  最右边多出「全部 N 个」：一个菜单，列出「会话列表」和所有开着的终端（和那一排一样的名字，后面是内容简介，只看的、断开了的也写着），打勾的是正显示的，选一个就换过去。
  普通鼠标竖着的滚轮在那一排上也横着滚它（`WheelScrollsSideways`：SwiftUI 横着的 ScrollView 只认横着的滚动——触控板横着划、按住 Shift 滚——
  竖着的滚轮原本滚不动，截图模式里试过；触控板、妙控鼠标的不换）。坑：`ScrollViewReader.scrollTo` 拿 ForEach 元素的 id 也认得出，滚到的是那一格
  本身（贴着边）：要留边距得给它背后两边宽出来的那一块另起一种 id（`Reveal`）
- 终端那一块（`RemoteTerminalPane`）铺到详情这一栏的左、右、下三边，不画圆角、不留四周的空白，只有上面那一行（哪个会话、「全屏」「断开」）留着页边
  （2026-12-16 维护者要的：原来是一块圆角的黑底卡片、四周再留一圈窗口的底色，浅色外观下看着是白边）；全屏显示只是把周围的收起来，终端那一块的样子不变。
  黑底用 `background { Color }`，不用 `background(Color)`：后者默认铺进安全区，贴着侧栏时铺到侧栏底下，侧栏的玻璃跟着发灰（截图里看出来的）。
  iPad、Android 平板的分栏同一次改成平时也是黑底（ios.md「App」、android.md「平板、键盘快捷键」）
- 全屏显示一个终端（`AppModel.remoteFullScreen`；终端上面那一行的「全屏」、显示菜单里「全屏显示远程会话」⌘⏎；再按 ⌘⏎、工具栏的「退出全屏」退出）：
  侧栏和收起它的按钮、页顶那一排、页顶的提示条、终端上面那一行都收起来，终端铺满屏幕，会话名、在哪台机器（哪个 Team、文件夹）
  写在窗口的标题里；主窗口进系统的全屏，工具栏要把鼠标移到屏幕顶上才出来（`windowToolbarFullScreenVisibility(.onHover)`），进去时提示一句
  「按 ⌘⏎ 退出全屏」。只在「远程会话」一页、显示着终端时能全屏（`canRemoteFullScreen`，菜单那一项别的时候是灰的）：⇧⌘] / ⇧⌘[ 只在终端之间换
  （不转到会话列表）；关掉正显示的那个，换到的旁边那个照样全屏；一个不剩、回到会话列表、换到别的页、主窗口关了都退出（再回来不自己进去）。
  全屏时断了、结束了：终端上面浮着一排深色的玻璃说一句，「重新接入」「关闭」「退出全屏」（浮在终端上、不挤占它，终端的行数不变）
  - 系统的全屏由 `MainWindow.swift` 的 `FullScreenWindow`（`FullScreenView`）跟着 `remoteFullScreenShown` 进出：窗口本来就在系统的全屏里的
    不动，退出全屏显示时也不出来（只出自己进的）；用户自己用绿灯、⌃⌘F 出了系统的全屏，算退出全屏显示。进出要动画，动画中途不再动
    （will / did 的通知；系统没有「没进去」的通知，3 秒还没 did 就当结束了），一次全屏显示只试着进一次（进不去照样是收起侧栏的样子，不反复试）
  - 会话照全屏的终端排（2026-12-02）：只按最小的算的话，全屏比启动会话的终端大时会话只占左上角那一块。全屏显示着的那个终端（能操作的，App 在前台时）
    叫会话照它排（`AppModel.syncRemoteFill` → `RemoteTerminal.fill`）：往伪终端里写 `ESC _ cca;fill=1 ESC \`，退出全屏、换到别的终端、App 换到后面去了
    （`resignedActive`）、关掉时写 `fill=0`；`cca remote attach` 认下、不送给会话（`keys.rs` 的 `APP_SAYS`：`ESC _ cca;` 开头的整条都拿掉，到了 `ESC _ c`
    才等后面的，64 个字节还没有结尾的不是它），告诉宿主（RESIZE 的 `FILL`，上面「几个终端接着同一个会话」）。接入端开了原始模式才写
    （`PtyProcess.inputIsRaw`：主的那头读 `ICANON`、`ECHO`；之前是 bash、还在连，写进去的会回显在终端上），没开的等它有输出时再看；只给起终端时
    `hello.remote_fill` 是 1 的写（`RemoteTerminal.fills`：旧的接入端会把这一句当成按键送给会话，Esc 打断 Claude Code 正在做的事）
  - 命令行：`cca remote attach` 跑在用户自己的终端里，全屏用终端自己的；要会话照这个终端排就先按 Ctrl-\ 再按 f（再按一次照旧）
- 内容来自别的机器，不让它动这台 Mac。SwiftTerm 是个功能很全的终端，默认开着的好几样在这里都是口子（审查时一条条对着它的源码查的）：
  - **Kitty 图形协议**（`KittyGraphics.swift`，APC `G`）：`t=f` 让终端按给的路径打开本机文件（读到 400 MB）、`t=t` 删路径里带
    `tty-graphics-protocol` 的临时文件、`t=s` 去掉共享内存，成不成还回给对方（`…;OK` / `EINVAL`）——对方能探这台 Mac 上有哪些文件。
    上游没有开关，APC 的分派写死在解析器里。做法：源码原样留着，`macos/build.sh` 编的时候用换过两行的一份 `EscapeSequenceParser.swift`
    （分派 Kitty 图形的那一行、建 sixel 处理器的那一行），两行都得正好各有一处、换上了才编，对不上就停；编好以后 `tools/swiftterm-check`
    拿编出来的那一份喂几条（直接给数据的、读本机文件的、删临时文件的、从 OSC / CSI 中间的 `0x9f` 进来的、分几块到的），有回话就不让
    编过。**不要改成在喂给它之前过滤字节**：它的解析器在任何非初始状态下见到 `0x9f` 都当 APC 的开头（OSC 里、CSI 里都行），
    自己写的过滤器很难和它判得一样
  - sixel（DCS `q`）、iTerm2 的内联图片和传文件（OSC 1337）：也是解码别人给的图。sixel 同上在编译时去掉，OSC 1337 用它公开的
    `registerOscHandler` 换成空的；`enableSixelReported` 关掉（问是什么终端时不说支持）
  - 链接：SwiftTerm 默认的做法会把看着像本机路径的也拿去 `NSWorkspace.open`，这里整个换掉，只开 http / https
  - OSC 52 写剪贴板：Claude Code 的「复制」靠它，但只在用户正看着这块终端时照办（主窗口在最前面、键盘焦点在终端上）——终端换到别的页
    以后还接着、还在收输出，不设这一条的话那边的任何输出都能在背后把剪贴板换成一条等着被粘贴的命令。几处接着时宿主只给主的那一处；
    读剪贴板不给
  - 用户自己的复制、粘贴照终端的习惯来（`SizedTerminalView`，不改 SwiftTerm 的源码）：用鼠标选中的字（拖、双击选词、三击选行、Shift 点击扩展）
    松开时马上放进剪贴板（选中即复制，经 App 的 `Platform.copy`，不弹提示：提示里会显示别人那边的内容）；右键直接粘贴（PuTTY、Xshell 的习惯，
    和 ⌘V 一样经 SwiftTerm 的 `paste`，程序开着括号粘贴模式时带上标记），只看的、没在运行的终端不粘（`RemoteTerminal.canPaste`）、
    也不弹菜单。SwiftTerm 的 `allowMouseReporting` 开着时每来一次输出都清掉选区（Claude Code 一直在重画，字选不住、⌘C 也灰着），所以只在
    会话里的程序开着鼠标模式时开它（每次喂完输出看一眼 `mouseMode`，`followMouseMode`）；程序要鼠标时按住 Option（iTerm2 的习惯）或 Shift
    拖才是在这台 Mac 上选字，选的那一下不报给它，松开后还给它。SwiftTerm 不把右键报给程序，右键粘贴和它不冲突。
    剪贴板里只有图片（截图、拷的图片、在访达里拷的一个图片文件）时 ⌘V、右键粘贴贴的是图片，拖进来的一个图片文件也是（`TerminalSurface` 的
    `clipboardImage`、`performDragOperation` → `RemoteTerminal.pasteImage`，3.9.5 起、`hello.remote_image` 是 1 的、会话 `can_image` 的：上面「贴图片」）；
    别的照旧贴字、敲路径
  - 实体键盘的 ⇧⏎（`SizedTerminalView.watchKeys`，2026-11-29）：会话里的程序没开 kitty 键盘协议时 SwiftTerm 照传统的写法发 CR（Claude Code、
    Codex、Antigravity 都当成发出去），换成 LF（和 Ctrl+J 一样，三个工具默认都认作换行）；开了的照协议报 Shift+回车（三个工具都认作换行），不换；
    带别的修饰键的、输入法正在拼字时照 SwiftTerm 的。和手机上的一样（ios.md「按键」）。SwiftTerm 的 `keyDown` 是 public 不是 open，子类换不了：
    App 装一个本地的事件监视（整个 App 一个，第一个终端建好时装上），只管键盘焦点在终端上的那一下
  - 实体键盘的 ⌃C（同一个事件监视，2026-12-04）：按键送不到程序时关掉终端，送得到时记下按过再照常交给 SwiftTerm（上面「Ctrl+C 退出」）
  - 标题（OSC 0 / 2）不显示（终端上面那一行写的是会话的内容简介：上面「会话的内容简介」，三种工具一样）；不响铃；窗口操作、通知不理；
    “报告标题”这类会把对方给的字当成按键送回去的查询 SwiftTerm 本来就不答
  - 终端里的内容只在 SwiftTerm 的缓冲区里，不写文件、不进日志
- 对方（配对过的机器）写的说明也不全信（`far.rs`）：文字过 `clean`（控制字符、改文字方向的、零宽的、换行换段的、标签字符）；
  启动时间不是个像样的数就当没有（`sane_time`：无穷大、NaN 写进给 App 的 JSON 是 `Infinity` / `NaN`，Swift 整份都解不开，一台配对过的
  机器就能让这一页一直打不开）；接入数限在 0 到 99。反过来，这台机器给对方的说明里账号只有短名字：没起别名的账号名字就是邮箱，
  只给 @ 前面那一截（`short_name`）
- SwiftTerm（`macos/Vendor/SwiftTerm/`，MIT，`v1.20.0`，只拿了 macOS 用得到的文件，逐字节是上游的，`SHA256SUMS` 守着）单独编成一个模块
  （它有自己的 `Color`、`Terminal`，不能和 App 混在一个模块里），`build.sh` 按架构各编一次（去掉图形协议的入口、编好自检，见上）、
  源码没变就用上次的；App 里只有
  `TerminalSurface.swift` 一个文件 `import SwiftTerm`。终端的底色始终是黑的（`TerminalSurface.background`，外面那一圈留白用同一个颜色），
  不跟 App 的浅色、深色：视图固定成深色外观，滚动条、光标跟着它。
  许可证随 App 放在 `Contents/Resources/Licenses/SwiftTerm.txt`。更新的办法在它旁边的 README.md
- 提问会话多了一种页面：字段都是只显示的 `code` 时没有要回答的（`AskEvent.displayOnly`），App 只给「取消」；点「继续」会交一份空答案，
  cca 对不上字段当成出错。短的一行（配对码）放大居中，长的（配置、命令）照旧小字能滚动
- 「远程会话」一页看得见时每 15 秒查一次列表（`Scheduler.updateRemotePolling`），不比这更勤：服务器给每台设备限了流（每 2 秒 1 次、
  攒 150 次，3.7.10 以前的服务器 30 次），查光了配对、取消配对会被拒
- 一台机器的会话能拖着排先后（下面「一台设备 100 个会话」）
- 演示数据（`CCA_GUI_FIXTURES`）：`remote_list.json`、`flow_remote_pair.flow`、`flow_remote_join.flow`，终端里放 `remote_terminal.txt` 那一屏
  （`DemoTerminal`）。截图场景 `remote`、`remote-terminal`（接入一个）、`remote-terminal-view`（再接入一个只看的：两个都接着）、
  `remote-tabs-list`（两个接着时回到会话列表）、`remote-tabs-many`（再开十来个、一排放不下：照演示数据编出来的会话，正显示的是最后接入的那个）、`remote-tabs-many-first`（换到第一个：玻璃在左头）、`remote-terminal-full`（全屏显示一个：截图时窗口不进系统的全屏，`FullScreenWindow.native`，
  工具栏照常在）、`remote-terminal-full-ended`（全屏时断开了）。几个场景接着前一个的状态，要从 `remote` 一起截；`toast` 那一节的 `toast-terminal` 是接着时浮在终端上的提示

没做的、知道的不足：
- 真的 Claude Code / Codex / Antigravity 界面在 SwiftTerm 里画得对不对还没看过（演示数据是一屏普通的输出；鼠标、同步输出、kitty 键盘协议、宽字符、
  输入法这些要拿真的界面试）。字体、配色先用了系统等宽字体、黑底和系统终端的 16 色，没有设置项
- 会话是在别的终端里启动的，里面的程序是照那个终端的底色选的颜色。这里始终是黑底，对得上多数终端；会话是在浅色的终端里启动的时候，
  接进来有的字不好认（换任何一个深色的终端接入都一样）
- 没有“新建远程会话”（定下来的：只接入已经开着的）。同时接着几个会话时只在页顶那一排里换，不能并排看两个
- 同时接着几个的那一排、菜单里的快捷键只在截图和模型的测试里看过，没有真的点过、按过；真的同时接几台机器上的会话也没试过；那一排放不下时的「全部 N 个」没真的点开过，
  普通鼠标的滚轮横着滚那一排只在截图模式里把造出来的一下滚动直接交给它试过（`Catcher.sideways`），没用真的鼠标滚过
- 「结束…」在这台 Mac 上的会话、别的机器上 `can_end` 而且接得上的会话那几行（`RemoteSessionLine`、`AppModel.canEndRemote`，要 `hello.remote_end`）：问的那一句、说明都是 cca 的同意事件给的，
  App 不自己拼。连接断了以后的重连全在接入端里（终端上那几句话就是它说的），App 没有“正在重连”的状态，也不自己再起一个
- 显示配对码的那一页不显示还剩多久过期

### Mac 上用触控板滚动

2026-12-05：远程会话的终端里用触控板、妙控鼠标上下滑，画面跟着手指走（照屏幕的刷新率），松手后照系统给的惯性滑，到头了拉过头再弹回，停在整行上。
和 iPhone 上手指拖动是同一套（ios.md「滚动」：为什么、Claude Code 实测的那些数）。原来是 SwiftTerm 的 `scrollWheel`：程序自己翻页的手指每过一行发一格，
Claude Code 把连着来的几格加速、过一个来回才跳过去；本地的回滚一行一行地跳。都在 `TerminalSurface.swift` 的 `SizedTerminalView`「触控板上下滑」：

- 接在哪：SwiftTerm 的 `scrollWheel` 是 public 不是 open，子类换不了，装一个本地的事件监听拦在它前面（`watchScroll`：进了窗口装上、离开拿掉）。
  和 AppKit 一样，一次手势的事件都归开始时手指在的那个视图：手指刚放上、开始拖（mayBegin、began）和鼠标的滚轮照落在哪个视图上（`hitTest`），
  在终端上开始的那一次接着收（手指挪出了终端也收，含惯性），在别处开始的划进来不抢。交给 `trackpadScroll`；鼠标的滚轮（没有手势的阶段）照旧交给 SwiftTerm，
  指针在屏幕上自己滚的一块上时除外（下面）
- 分三种，照 SwiftTerm 的 `scrollWheel` 分（`scrollTarget`）：会话开着鼠标上报时发滚轮（Claude Code 的全屏界面、Codex），备用屏幕没开鼠标上报时发方向键
  （less、man），别的是 SwiftTerm 自己的回滚（Claude Code 不开全屏时、Antigravity；只看的、没在运行的也是：发不了键）。按着 Shift、程序没要 Shift 的鼠标时
  不报给程序，和 SwiftTerm 一样
- 指针在屏幕上自己滚的一块上（普通屏幕上的 /btw、评审的窗口……：`ScreenPanel`，ios.md「滚动」）：和 iPhone 一样，滑的是它，不是回滚；终端翻上去了、选着字的时候照旧翻回滚。鼠标的滚轮在它们上面也替它发
  （`notch`）：翻几行和 SwiftTerm 翻回滚的一样多；评审的窗口一次只收一下，转得快的攒着（`owed`），隔 50 毫秒发一下、一下最多翻一窗（`payOwed`），发完为止。会话照别处排着时，头一下让它改成照这边排：照新的大小画好以前认不出那一块，
  手指还在拖的、接着转的滚轮（1 秒以内）都不改去翻回滚（`onPanel`、`notched`）
- 程序自己翻页的两种和 iOS 一样（ios.md「滚动」：照来回多要、还有几下在路上时先走过去、手指按着时画面不往回退、松手以后怎么退回来）：
  发的节奏、认画面、盖着的那一层用 CcaRemoteKit 的 `Scroll.swift` 和 iOS App 的 `ScrollVeil.swift`（`macos/build.sh`
  把这两个文件编进 App），几格滚轮攒着一次写出去（`sendWheel`）。SwiftTerm 画好的帧：终端视图换成自己的图层（`makeBackingLayer` → `TapLayer`，只在滑动时
  接上）。自己给的图层 AppKit 不管重画（默认 `.never`，改回平常的 `.duringViewResize`）、不管画多细（`contentsScale` 跟着窗口所在的屏幕），格式和 SwiftTerm
  在 Big Sur 以后设的一样是 8 位的（`RGBA8Uint`：只重画变了的那一块，`makeImage` 交出来的还是整帧；不设的话每次都整个重画）。盖着的那一层放在一层
  翻转了坐标的图层里（`isGeometryFlipped`）：Mac 的视图从下往上，`ScrollVeil` 照「第几行 × 行高」从上往下摆，不用改
- 本地的回滚：iOS 上 SwiftTerm 的视图本身是 UIScrollView，滑起来本来就跟手；Mac 上它只会一行一行地翻，就让它翻到要的那几行画一帧拼进盖着的那一层（Android 的 xterm.js 同一个做法：android.md「终端」的「拖动」）
  （CcaKit 的 `LocalFill`：缺哪一边、往手指走的方向多翻半屏，一帧最多画两次），停下时 `scrollTo` 停的那一行、同一次提交里撤掉盖着的。行号从开始那一刻
  屏幕最上面那一行在缓冲区里是第几行算（`totalLinesTrimmed + yDisp`：缓冲区满了挤掉最早的一行时 SwiftTerm 把 `yDisp` 减一，加起来不变），来了新的输出
  也对得上；拉过头照真的头尾（缓冲区一共几行 SwiftTerm 没开放，照 `bufferLine(atRow:)` 二分找到头）
- 手指和惯性（CcaKit 的 `TrackpadSwipe`）：惯性是系统给的（momentum 的那几下），不像 iOS 自己算。按住不动再抬起的，ended 以后等 0.08 秒没等到惯性算停下
  （之后才来的惯性照样接着滑）；惯性滑着时手指又放上去（mayBegin）画面停住，没拖就抬起是 cancelled；惯性隔 0.25 秒没报下一下也算停了
- 到此为止：停稳了、程序不翻了或者换了一种、终端改了大小、点了终端、视图离开了窗口、鼠标的滚轮、这边打了字（`TerminalSurface.typed` → `sentOut`；
  这一次滑动自己发的滚轮、方向键和 SwiftTerm 替程序回答的查询、报的鼠标不算：`pushing`、`engineSending`）
- 帧率（2026-12-09）：和 iPhone 同一套（ios.md「滚动」的「帧率跟着主线程」，`DragPace.swift` 由 `macos/build.sh` 编进来）：盖着的那一层照屏幕最高的走
  （`CADisplayLink` 默认的），主线程跟不上时降到稳定的 60；外接的屏每秒不到 116 帧的不降。大窗口里画一帧加拼一帧常要 5 毫秒以上、总算不上干净，降了以后靠
  「连着 24 次一帧没漏也试一次」试回去；几个窗口同时滑（一个还在惯性里）时各数各的。菜单栏「显示」里的「显示拖动统计」（默认关）开着时，「远程会话」页顶终端的名字下面写着上一次滑动的统计，
  菜单里多一项「拖动帧率」；本地的回滚没有来回，统计里不写

没试过的：真的触控板、妙控鼠标没滑过（端到端是合成的事件、直接交给 `trackpadScroll`，本地的事件监听那一段没走到）；真的 Claude Code、Codex 里没滑过；高刷屏上没看过。

## 每个 Team 各用各的中转服务器（M6）

用户定的：**每个 Team 的会话走这个 Team 自己的服务器中转**（2026-11-22）。Team 的同步服务器本来就是这个 Team 的管理员自己部署的，
会话的密文不该绕到别人的服务器上；手机上也就成了每个 Team 的服务器各给一页（各自的地址、各自配对）。

- 中转服务器不止一台（`relay.rs` 的 `servers` / `server_of`）：各个 Team 的同步服务器（照加入的先后；3.6.0 以前最后还有维护者的那一台）。
  Team 的服务器是 `--mode team` 加 `--relay-listen` 起的，线上的格式一个字没变（设备是拿邀请加入的那把密钥认的；设备被移除、退出时
  服务器把它的配对一起清掉）
- **会话走哪台照它的账号**（`session_hub`）：账号是哪个 Team 给的（`policy_sources` → `route`），就走那个 Team 的服务器；别的（这台设备自己的、
  第三方 API 的、账号表里没有的）走这台机器的「家」（`home_hub`：加入的第一个 Team 的服务器，照加入的先后、这台机器用得了的）。一个 Team 都
  用不了时没有家（`None`）：这些会话没有中转，转接进程说这台机器用不了中转（退出码 3，宿主不再起它）。宿主那头的转接进程起来时定下来，只连那一台。
  **没有退路**：Team 的服务器没开中转、连不上时，这个 Team 的会话别的机器就是看不到——悄悄改走别的服务器等于把用户要的隔离丢了
- **配对记在某一台服务器上**（配对表的 `hub`：Team 的编号。3.6.0 以前记在维护者那一台上的不写这一项：读配对表时丢掉这几行）：经它只看得到走
  这台服务器的会话。同两台设备可以在几台服务器上各配各的（各是配对表里的一项、各有一把密钥；换掉的只是同一台服务器上的那一个）。
  `cca remote pair [--web] [--team 名字]`（`--maintainer`、辅助程序的 `--hub maintainer` 3.6.0 起是用法不对）：没说在哪台上时在家里那一台上配（`pair.rs` 的 `need_server`；
  没有家时说先加入或者新建一个 Team）。bash 在问同意之前先看一眼（`remote_need_hub`：`py remote-hubs --need`，一台都用不了时就停下，原因和配对时辅助程序说的一样：不在哪个 Team 里、Team 还没接上服务器、配置还没同步下来……）。用得了好几台时
  问之前说清楚记在哪台上、对方经它看得到的是哪些会话、要在别的上面配怎么写（`remote_hub_label`：`py remote-hubs` 标着 `home` 的那一台；
  配对码是在一台服务器上开的，配错了对方看到的就不是他要的那些会话）。`cca remote join` 不用说：用得了的几台挨个试，开过这个配对码的那一台才认它
  （别的马上回“没有这个配对”）
- 列表、接入、看对方取消了没有、取消配对：配对记在哪台就问哪台（`far::fetch_all`）。哪一台没问到，只是它上面的那几个配对这次
  不知道（`remote list --json` 里那几个的 `state` 是 `unknown`，`errors` 里一条），别的照常
- 给界面的：`relay.hubs`（用得了哪几台）、`peers[].team`、`sessions[].team`（会话属于哪个 Team：这台机器上的照 `session_hub`，别的机器上的照它的配对记在哪台；
  `cca remote list` 的每一行最后也带上「Team 的名字」）；App 在有好几台时把「显示配对码…」「和手机配对…」变成点开选在哪台上
- Team 的服务器怎么带上中转：安装脚本（`server/hub-install.sh`）默认开着，数据端口没写时是 HTTPS 那个端口的下一个空着的（直接在服务器上
  运行时 `--relay-port` 指定、`--no-relay` 不开；`cca team deploy` 不带这两个，记在 `.env` 的 `CCA_HUB_RELAY` 里，再运行照旧）；
  `cca team deploy` 装完说要放行哪几个端口（开了网页端的还有它的端口和 80）。
  已经装好的 Team 服务器重新 `cca team deploy` 一次就有了。托管平台上的（Railway）只给一个 HTTP 端口，数据端口过不去：不做中转
- 升级以后要知道的：3.6.0 以前记在维护者那一台上的配对读的时候就丢掉了，要在 Team 的服务器上再配一次
  （`cca remote pair --team 名字`）
- 证书（给网页端）：证书助手 `cca-core team-acme`（`cli/src/server/acme/`；3.6.x 以前是 Python 写的 `server/cca-acme.py`），见下面「网页端」里“证书从哪来”

## 会话共享（M9）

用户要的（2026-12-30）：「修改远程会话, 支持 Team 内成员之间进行会话共享, 如果要共享给 Team 外部, 只允许只读模式控制好安全权限」。配对是整台机器对整台机器的，给别人看一个会话太宽了；共享只给**一个会话**。
线上的格式、两头怎么证明自己在 `server/README.md`「会话共享」（那一节是规范），给界面 App 的接口在 PROTOCOL 9.7，这里写怎么做的和为什么。下面这些是做的时候定的，没有另外问过维护者。

- **两种。** 给 Team 里的设备（`Kind::Team`）：从会话走的那台服务器的名单里挑，不用配对码、对方不用答应，「只能看」（默认）或者「能操作」，到会话结束（默认，服务器最多记 7 天）或者 `30m`、`8h`、`1d` 这样的一段时间。
  给 Team 外面的人（`Kind::Link`）：一个一次性的链接 `cca-remote://share?…`（Mac App、手机上也是二维码），10 分钟内、一台设备打开一次，**只能看**，从打开时算起 1 小时（默认）、最长 1 天。手机不是 Team 里的设备，所以手机上看也是经链接
- **共享不是配对。** 记在 `~/.cca/remote/share/shares.json`（600；目录 700，`CCA_DIR_PRIVATE` 挡着：会话里的模型改不了谁能操作），不进 `peers.json`：`cca remote allow`、远程启动、远程管理、推送、账号的状态、局域网直连都看不到它，没有哪条命令能把一个共享变成配对。
  `given` 是共享出去的，`taken` 是这台机器打开的链接；两样都没有了就删掉文件。链接的密钥和配对的一样在钥匙串里；给 Team 设备的不存密钥（每次从盐、随机数、两台的指纹算）。Team 里的设备共享给这台机器的不记在这边，每次问服务器
- **给 Team 外面的只能看，写死在三处**：表里读出来一律当只看的（`Given::of`：写了 `control` 也不算）；`remote-share-link` 没有这个参数，手机的 `share_link` 也没有；转接进程照种类挡（下面）。改了表里的 `access` 再接进来照样只看（`tests/remote_share.rs` 有这一条）
- **宿主这头把关**（`link.rs` 的 `bridge`，和配对的同一处）：`owner`（配对过、能操作的）才转 `END`、`RENAME`、`REVIEW_SET`；共享给的一概不转——能操作的也只有打字、改窗口大小、贴图片。给 Team 外面的只给终端的画面（`OUTPUT`、`EXIT`、`SIZE`、`PAST`），通知、内容简介都不给；
  输出里也只有画面——转接那头替它在 HELLO 上加 `FLAG_SCREEN`，宿主照回放的那一种（`Class::replayed`）给：程序设的终端标题（Claude Code 把会话的标题写在那里，就是内容简介）、终端自己的通知（OSC 9、777）、剪贴板、查询都不给。
  说明也少（`share::doc`）：给 Team 设备的没有文件夹、局域网的地址；给 Team 外面的连账号的名字、内容简介都没有，只有哪种工具、用户自己起过的别名。没有配对过别的机器时，会话有了共享宿主才起转接进程（`share::any_for`）
- **Team 里的设备要拿设备密钥证明**（`member.rs`）：密钥是从 Team 的盐算出来的，盐全 Team 都有，光算得出密钥的不认——握手前两头各用自己的设备密钥签一次名，另外掺进只用这一次的 X25519 密钥。别的成员、只有服务器的人都接不进来。
  谁是谁（名字、公钥）是 Team 的服务器说的，和 Team 别的地方一样信它的名单：管着服务器、又知道盐的人（Team 的管理员就是）能把自己的密钥写成别的设备的名字。所以让人操作以前的那一问里写着对方的核对码，
  对方在自己的电脑上 `cca remote share` 看得到自己的（`share::say_mine`）：要紧的时候两边对一下。它就是这里的设备编号（公钥的 SHA-256 的前 16 个十六进制字符，`member_id`；和 `cca team devices` 里的那个编号不是一回事），
  要写全：只写前 8 位的话，凑一把前 8 位一样的密钥用不了多久。名字看着一样的几台（服务器不让重名，可是它不管看不见的字符，太长的这边也截短了）后面带上编号的前 8 位（`share::members_of`）：App、手机、问同意的那一句里都只有名字，要分得清给的是哪一台
- **什么时候没有**：收回（`cca remote unshare`）、到期、会话结束、哪一头的设备被移除、对方自己不要了。转接着它的子进程每秒自己看一次表和期限（`Standing` 调 `share::standing`），服务器也每秒看一次期限：正接着的一两秒内断开，服务器没反应、管着的转接进程停着也一样。宿主被强行结束、来不及收的，下一次列会话时收拾（`share::tidy`）。
  先问服务器、记下了才写表：表没写成就把服务器上的去掉；收回是先改表（这边不认了）、再告诉服务器，没告诉成的说一声，到期自己没有
- **接入那头**：`far::fetch` 带 `"shares":true` 问各个 Team 的服务器，打开了的链接去它自己那台服务器问（`share::taken_servers`）；它们和配对过的机器上的会话排在一起，`Far::loan` 说是谁共享的、到什么时候，`Far::way` 说怎么到那里。`attach` 照旧，改名、结束、定评审的意见都说「这个会话是「X」共享给这台机器的，……（要在那台机器上做）」。
  断了照样重新接：Team 里的换成能操作、改了时间是另一个共享（编号、密钥都换了），照会话找到新的那一个接着用；收回了、到期了马上停，不等
- **接入那头也不靠对方守规矩**：链接可能是陌生人发来的，后面那台机器想写什么就写什么。别的机器上只能看的会话，写来的先过一遍 `attach.rs` 的 `Sieve` 再写到终端：剪贴板、查询一律不要；经链接来的（`Side.link`）只要画面，
  `NOTIFY` 也不弹，说明里写成能操作、能改名、能结束的都不算（`far.rs`）。手机上一样：不进剪贴板、不弹通知（iOS `AppModel.noted`、`TerminalSurface.copied`，Android `Terminal.kt` 的 `noted`、`TermView.clip`）。挡不住的是画面上的字：它能显示任何内容，照着它说的去做是看的人自己的事
- **打开链接用的身份**是单独的一把密钥（`share/guest_ed25519`，头一次打开时做），不是这台机器在 Team 里的那一把：对方的服务器认不出你是哪个 Team 的哪台设备。没加入 Team 的机器也打得开。Mac App 在没加入 Team 的机器上也列得出来（`relay.available` 是 false 时照样看 `sessions`）
- 链接里有配对码：不进命令行、日志。等对方打开的是另起的一个进程（`remote-share-wait`，配对码从 stdin 给它；关了终端、退了 App 都照等），打开了就换好密钥、写进表里。看着表：收回了、会话没了、过了 10 分钟就作废。
  链接用过以后原文还留在聊天记录里，所以密钥不光从配对码算：两头各出一把只用这一次的 X25519 密钥，公钥放在各自的密文里（`crypto.rs` 的 `Lent`、`Once`），日后拿到链接、又有服务器经手过的东西的人也算不出来。
  宿主那把的私钥只在等着的那个进程的内存里，所以放密文也由它放（放好了回一行 `ok`，`PUT_WAIT` 内没回算没成）
- 一个会话最多共享给 8 个（没人打开的链接也算），一台机器最多共享出去 32 个。同一个共享同时最多 2 处接着，服务器（`viewers_share`）、宿主（`LENT_EACH`）各数各的，和配对的那 4 处互不相干：拿着链接的人开多少个窗口，都挤不掉主人自己的手机、电脑。再多的说「这个会话接入的已经够多了」
- 服务器太旧（级别不到 6）：`share_members`、`share_put` 回 404，`pair_open` 回的里面没有 `"share":true`——后一种一定要看，不然对方配成的是整台机器的配对。都说「还不能共享会话……管理员更新一下：cca team deploy」。
  会话是旧版的 cca 起的（宿主的状态里没有 `share`）：说重新开一个会话。Team 的管理员不想让人经服务器给外面看，部署时用已有的 `--no-guests`（手机也一起不认了）
- 隐私：共享给 Team 里的设备时说明里有账号的短名字和摘要，和配对的一样短；会话的画面里有什么，对方就看得到什么（`consent` 的说明里写着：文件的内容、命令的输出、密钥都算）

### 命令

- `cca remote share`：看现在共享出去的，和这台设备在各个 Team 里的核对码；`cca remote share 会话`：这个会话能共享给哪几台（写着编号的前 8 位，挑的时候用）、现在共享给了谁；`cca remote share 会话 设备… [--control] [--for 多久]`；`cca remote share 会话 --link [--for 多久]`（`--json` 只印一行 JSON，PROTOCOL 9.7）；
  `cca remote unshare 编号`：共享的编号停一个，会话的编号停它的全部，别人共享给这台机器的是不再要。`cca remote join` 照旧输入配对码，也认共享的链接（按开头分）
- 同意（bash 的 `remote_share`，同意项 `remote_share`）：给 Team 里的设备只能看的不问；能操作的问（范围是会话和这几台，说明里写着各台的核对码），给链接的问（范围是会话）；终端里 `consent` 只印问的那一句，哪个会话、给了会怎样自己先说一遍。先 `remote-share-find` 找出是哪个会话、哪几台、多久，问完再 `remote-share-put` / `remote-share-link`
- 对同一台再共享一次是换掉原来的（改只能看还是能操作、改时间都这样）；几台里有一台没成就整条算没成（退出码 1），说哪台没成、哪几台好了

### 界面

- Mac App（「远程会话」页）：这台 Mac 上的会话那一行多「共享…」，点开一张弹层（`RemoteShareSheet`）：上半张是现在共享给了谁、各自停止，下面选 Team 里的设备或者 Team 外面的链接；做完、没成都写在弹层里，不关。共享着的会话下面有一行说给了谁（`RemoteShareStrip`），那里能一起停止。
  别人共享给这台 Mac 的单独一组「共享给你的」，放最后。「输入配对码或共享链接…」是原来那个按钮改的名字。弹层的规矩在 `RemoteShareDraft`（CcaKit，契约测试测它），链接只在内存里，用 `copySecret` 复制（60 秒后清掉）；对方打开了链接靠看着 `shares.json` 马上换样子
- iPhone、Android：会话的菜单里「共享…」（说明里 `share` 是 true 的会话），经远程管理（`share_list`、`share`、`share_link`、`unshare`，launch.md「远程管理」）请那台电脑做；要同意的照电脑上问的那几句在手机上问。链接只在内存里，只给复制和画二维码。
  打开别人的链接：扫码、粘贴的直接打开，从相机、别的 App 点进来的先问一句。共享给这台手机的单独一组「共享给你的」，到点自己去掉，不登记推送。没配对过电脑、只有别人共享来的会话的手机只有「远程会话」这一页（ios.md「App」）

没做的：不许共享到 Team 外面的 Team 级开关（只有 `--no-guests`）；一次共享给整个 Team；对方把共享给它的会话再转给别人；网页端（计划去掉，没在它上面加：拿共享链接里的码在网页上配不成，它不会出那把只用一次的密钥）；有人共享给我时的通知；在别的电脑上替一台电脑共享（要在会话所在的那台上，或者用和它配对过的手机）。

没试过的：真的两个人、两台机器；真的服务器上（部署着的还是级别 5）；真机上扫码、点链接打开 App；真的界面 App 里点一遍（截图和契约测试看过；iPhone、Android 的 App 在模拟器里打开链接、接进去看过）。

## 网页端（手机，M5）

手机上装不了 cca，所以给它一页网页：Team 的服务器（就是做中转的那一台）把 `server/web/` 里的页面发给浏览器，页面自己配对、
自己接入，里面是 xterm.js 的终端。iPhone 上「添加到主屏幕」以后像一个 App（PWA）。线上的格式在 `server/README.md`「网页端」，
页面目录里每个文件是什么、别人的代码从哪来在 `server/web/README.md`。

- 浏览器逼出来的三件事：
  - 开不了普通的 TCP 连接：服务器多一个 `GET /v1/relay/ws?t=票据的编号`，把 WebSocket 里的字节原样交给中转（`ws_pump`：socketpair 的一头
    交给中转的线程，`Relay.adopt`），之后和数据端口上接进来的连接一样对待——同样的开场白、票据、限额。服务器照旧一个字节都不看。
    网址里先带上票据的编号（`ws_claim`）：这个端口是对着整个互联网开的，没有凭证的人拿不到票据，就占不了 WebSocket 的名额
    （一条 WebSocket 占着一个线程；数据端口上没有这一层，那边一条连接不占线程）。往中转写的那一头的发送缓冲区最多 512 KB
    （`RELAY_SNDBUF`，系统默认的比它小就不动）：内核的缓冲区调得很大的服务器上（测试机是 128 MiB），中转不读时浏览器发来的
    全堆进内核，一直看不出卡住
  - 只认证书机构签的证书（页面要 HTTPS 才用得了 WebCrypto，WebSocket 也得是 wss）：cca 的设备用的那个端口是自签的证书加公钥钉住，
    浏览器不认，所以**另开一个端口**（`--web-listen`、`--web-cert`、`--web-key`）用浏览器信得过的那一张，原来的端口一个字不变。
    证书会到期、会续上：文件变了服务器自己重新读（`CertCtx`，最多一分钟看一次）。放在托管平台、反向代理后面（`--behind-proxy`）时
    HTTPS 本来就是平台做的，`--web-url` 直接开在同一个端口上
  - 不是这个 Team 登记了的设备：手机是**访客**。电脑开一次“给网页端的配对”（`pair_open` 带 `web`，`cca remote pair --web`），
    服务器才让一把不认识的密钥来放密文（公钥在请求里；知道 `rid` 就是知道配对码，不知道的到不了验签那一步）；两边报出同一个配对编号
    （都算出了同一把密钥：它确实知道配对码）才把它的公钥记下来（`remote.json` 的 `guests`）。访客只能发接入用的那几个请求
    （`GUEST_OPS`），开不了配对、当不了宿主、碰不到设备统计和同步；一个配对都不剩时删掉；领它进来的设备被撤销了，它跟着没有；
    网页端关掉以后它的请求一律不认（记录留着）。拿着配对码来的签名不对、没有这次配对，回的和不认识的设备一样，分不出是哪种。
    不用 Team、不用管理员点头：手机和自己的电脑配对，和两台机器配对是一回事
- 配对出来的密钥、握手、加密的记录、帧都和两台机器之间**完全一样**（`server/web/core.js` 是第三份实现，和辅助程序、
  `tests/kit/spec.rs` 互相握得上手）：宿主那头的转接进程不知道对面是浏览器，对方能做什么照旧由宿主把关
- 页面（`server/web/`，没有构建这一步）：
  - `core.js`：协议和加密。HMAC-SHA256 自己算（记录的密钥流要一块块地出，WebCrypto 每次调用都是异步的，太慢）；PBKDF2、
    Ed25519（请求照 SSHSIG 签名，和 `ssh-keygen -Y sign` 出的一样）、SHA-512 用 WebCrypto。设备的私钥、配对的密钥存成**不可导出**的
    （IndexedDB）：页面只能拿它们算，取不出原样的字节。要 iOS 17 以上（更早的 Safari 没有 Ed25519）
  - 断了自己接上（`Attachment`）：间隔、试多久、“没有这个会话”等多久都照辅助程序的（1、2、4、8、15 秒，一共 5 分钟，45 秒；
    刚接上就断的，间隔从连着断了几次起步）。手机把页面切到后台几秒钟连接就没了，所以这是常态：回到前台马上再试，开着却 25 秒
    没听到对面的也当成断了（`nudge`：不等 60 秒的那次检查）。请求有 25 秒的期限（手机的网络半死不活时不一直挂着）。
    接上以后那边重放模式和最近的输出，页面先把终端清回刚打开的样子（往终端里写 CAN 和 RIS：和后面的输出排着队，不会抢在前面）。
    断着的时候敲的键不送、也不攒着；输入框里的字留着，接上了再发
  - 配对放了密文以后没成（没等到、对不上、存不下）：告诉服务器作废（`pair_close`；已经记下了的是 `pair_drop`），电脑那一头马上知道
  - `app.js`、`app.css`：会话的列表（一台电脑是主干、会话从上面分出去：和 Logo 一个意思）、配对、设置、终端。终端那一屏永远纯黑。
    手机键盘上没有的键在按键条上（Esc、Tab、⇧Tab、Ctrl 是粘的、方向键按住连发、⏎、^C、^D；^C 在按键送不到程序时是回到列表，上面「Ctrl+C 退出」）；这一排比屏幕宽，手指在键上划是滚动它，
    抬起来才算按（`press`：按下时就发的话，划一下就敲出一个键，而且按下时拦掉默认动作会让这一排划不动）。
    「输入」打开一个输入框——中文、听写、长一点的话在那里打，发送时整段送过去（终端开着括号粘贴时带着标记）再回车；
    输入法选字时的回车不算发送（Safari 里那一下 `isComposing` 已经是 false，要看 `keyCode` 是不是 229）。键盘出来时整屏跟着 `visualViewport` 变矮，
    按键条贴在键盘上面，终端重新算行数
  - 终端是 xterm.js 5.5.0（原样取自 npm，校验和在 `server/web/README.md`）。只载入了它和自适应大小的插件：没有图片、
    剪贴板（OSC 52）、网页链接的插件，会话的输出让终端做不了这些事。别人写的字（电脑的名字、会话的说明）一律当文字放进页面。
    `app.css` 让终端不挤全角标点（`text-spacing-trim`：Chrome 默认挤，xterm.js 量字宽时量歪，一行里中文标点后面的字往右错开；`server/web/README.md`，2026-12-03 修的）
  - 没有 service worker：这一页离线也没用，缓存着旧的代码反而麻烦。文件每次都问一下变了没有（`no-cache` + ETag）
  - 内容安全策略：脚本、样式、图片、请求、WebSocket 只认同一个源，不许 `eval`、不许被别的页面嵌进去
- **这一页靠什么保密，哪里比 cca 弱**（配对前的说明、页面的「设置」里都写着）：终端的内容照样只在手机和电脑之间加密，服务器只转密文。
  但页面本身是服务器给的：管着这台服务器的人（或者攻破它的人）能换掉页面的代码，之后配对的密钥、敲的键它都拿得到——
  cca 自己是签了名才装得上的，这一页没有这一层。所以网页端只该开在自己管的服务器上，这句话也是同意那一步里说的
- iPhone 上要知道的：
  - 主屏幕上的那一份和 Safari 里的是两套数据：要**先添加到主屏幕，再在主屏幕的那一份里配对**（页面在 Safari 里打开时提醒）。
    所以配对码不放进网址：扫了二维码在 Safari 里配好，主屏幕上的那一份还是没配对的
  - 清掉网站数据、删掉主屏幕上的图标：密钥没了，要重新配对（电脑那边 `cca remote unpair` 把旧的删掉）
  - 手机接着的时候会话跟着手机的窗口变窄（大小取各处都画得下的）；只让看的不算
- 电脑这一头：`cca remote pair --web`（bash 的 `remote_pair_run web`、辅助程序的 `remote-pair-show --web`）。同意的范围是 `web`
  （和两台机器配对分开问，说明里多了上面那段）。3.7.0 起这条命令是给 iOS 上的 cca App 的：`pair_open` 带 `guest`（不再要网页端），
  辅助程序在 `code 配对码` 后面紧跟一行 `link cca-remote://pair?…`（服务器的地址、证书公钥的指纹、配对码、Team 的名字，格式见 ios.md）：
  终端里打印出来（复制了在 iPhone 上粘贴），App 里是一页（题号 `remote.pair_web`：链接画成二维码，`kind` 是 `qr`）。服务器不认手机
  （3.7.0 以前的、`--no-guests`）时辅助程序把那次配对作废、说清楚（`no_guest()`：是哪个 Team 的服务器、要管理员更新）。网页端那一页
  还能输入旧版 cca 给的配对码（`pair_open` 带 `web`），只是新的二维码不再打开它。配对表里这一项记着 `web`（只是给人看的：
  `cca remote peers` 里标「手机」，App 里一个「手机」的标签），它能做什么照旧是 `incoming`
- 部署：Team 的安装脚本（`cca team deploy`；默认开着网页端，`--no-web` 不开）开上带证书的那个端口、装好一台服务器上几个 Team 共用的
  证书助手 `cca-team-acme`（team.md「部署」「安装脚本」）；页面的文件编在服务端程序（`cca-core team-server`）里，不用另外装。3.6.0 以前维护者的服务器经 `./policy.sh presence deploy --web-url …` 部署
  （`compose.web.yaml`、`compose.acme.yaml`），跟着 policy.sh 删掉了
- 证书从哪来：用户定了用 **Let's Encrypt 给 IP 地址签的证书**（2026-11-22；不用域名）。证书助手（`cca-core team-acme`，辅助程序里的 ACME 客户端：`cli/src/server/acme/`；
  3.6.x 以前是 Python 写的 `server/cca-acme.py`）是为它写的：
  - 照 Let's Encrypt 现在的规矩（2026-11 查的）：给 IP 签的只有约 6 天（160 小时）的短期证书这一种，下单时写 `"profile": "shortlived"`；
    验证只能用 http-01（证书机构从公网连这台机器的 **80 端口**取一个文件）或者 tls-alpn-01，不能用 DNS；证书里不许有 Common Name
    （地址只写在 subjectAltName 里）
  - 应答验证有两种办法：助手自己一直听着一个端口（`--listen`，部署时把 80 端口指到它，别的路径一律 404）；80 端口上已经有别的网站
    服务时用 `--webroot 目录`，验证的文件只在验证的那一会儿
    写在 `目录/.well-known/acme-challenge/` 里（644，验完就删），由那个服务把这一段路径指过来——nginx 是
    `location ^~ /.well-known/acme-challenge/ { root 目录; default_type text/plain; }`（`^~` 让它排在按正则匹配的 location 前面）。
    令牌当文件名用之前照 `TOKEN_RE` 查过（只有 base64url 的字符，`\Z` 结尾：`$` 会放过结尾的换行）
  - 服务端不用等证书：`--web-cert` 的文件启动时还没有、读不了也照样起来（设备统计、中转照常），网页端那个端口一握手就断，
    隔 1 秒（有了以后隔 60 秒）看一次文件，有了就用上，日志里说一句（`CertCtx`）。所以证书助手和服务端可以一起装上、谁先起来都行
  - 证书过了一半有效期（80 小时）就续——10 天以内的
    证书 Let's Encrypt 建议的是一半；没成的隔 1 分钟、10 分钟、1 小时、6 小时再试（同一个地址一小时最多验证失败 5 次、同样的证书
    7 天最多发 5 张，不能试得更勤）。账户的私钥、证书的私钥续的时候都不换；文件换了服务端自己重新读
  - 国内没备案的服务器：按域名拦的 80、443 对“直接用 IP 访问”一般不拦，所以 http-01 走得通；tls-alpn-01 要的服务器名是
    `x.x.x.x.in-addr.arpa`，像域名，没用它。**这一条没实测过**
  - 也能给域名要（`--id 域名`）；有域名、想用 90 天证书的照旧可以自己放证书（`--web-cert`、`--web-key`）
  - 两种用法：一张证书（`--id 地址 --out 证书目录`：自己在一台服务器上跑它时用；3.6.0 以前 `./policy.sh presence deploy --web-acme` 也用它），或者给一台服务器上的几个 Team 一起要
    （`--teams 登记的目录 --store 存证书的目录 --out 放给各个 Team 的目录`：Team 的安装脚本装的 `cca-team-acme`，team.md「共用的证书助手」）。
    几个 Team 的那种：`teams/` 里一个 Team 一个文件（文件名是服务名，`TEAM_RE`；内容是它的地址，IP 或者域名），同一个地址只要一张、存在
    `store/<种类>-<值>/`（冒号换成 `_`），放进 `out/<服务名>/`（私钥 640、证书 644：目录是安装脚本建的、带着这个 Team 的组；不在时不放、
    日志里说一句）；`store/` 里还没有、Team 的那一份里已经有还用得了的（以前它自己的证书助手要的）就接着用，不再要一张；每 5 秒
    （`LOOK`）看一次登记的变了没有，有了新的马上去要；登记的地址不对的跳过（日志里说一次）；各个地址各自隔开重试（`RETRY`）；
    `--once` 时登记的地址都有了才算成
  - 接进了 Team 的安装脚本（`cca-team-acme`，team.md「部署」）。别处要用得自己
    在服务器上把它跑起来（`cca-core team-acme --id 公网IP --out 证书目录 --account 账户目录 --listen 0.0.0.0:80`，或者 `--webroot 目录`；
    Linux 的 `cca-core` 从 Team 的服务器的 `app/` 里拿，或者照 team.md「安装脚本」说的交叉编译）
- 在真的环境里做过的：
  - 真的 iPhone：2026-11-22 维护者的 iPhone 添加到主屏幕、在主屏幕的那一份里配上了（真的 Team 服务器、Let's Encrypt 签的 IP 地址的证书；
    配对的请求要用页面不可导出的 Ed25519 密钥签名）
  - 维护者的服务器（2026-11-22，那时的 `./policy.sh presence deploy --web-acme`，Let's Encrypt 签的 IP 地址的证书）：页面经带证书的
    那个端口给出来；同一天网页端搬到了维护者的 Team 的服务器上（下一条），那一台在 3.6.0 去掉维护者的服务器以后停了
  - Team 的安装脚本带上了网页端（页面的文件、带证书的端口、证书助手，team.md「部署」）：3.5.3-beta.3 的（每个 Team 自己一个证书助手）在一台
    真的服务器上给维护者的 Team 装过（2026-11-22）；3.5.3-beta.5 的共用证书助手、从以前的搬过来也在那台真的服务器上做过（同一天，两个 Team
    共用一个证书助手，接着用原来那张证书）。那都是 Python 服务端的时候；换成 cca-core 的这一版（服务端、证书助手都是它，Docker 方式的
    容器是空的、CA 证书是拷进去的）现在也装在那台服务器上（两个 Team，2026-11-26 是 3.7.4）。
    托管平台上的（Railway）不做中转，也没有网页端
  - 证书助手对着真的证书机构：2026-11-22 签过（Let's Encrypt 的测试环境、正式环境各一张，那时是 Python 写的）；cca-core 的这一份在 Team 的
    服务器上真的续过一次（2026-11-26，到了一半有效期换上新的一张）。平时的测试对着 `tests/kit/acmefake.rs`（照规范逐项核对的假证书机构）
- 还没做的：
  - 真的 iPhone 上别的没记下试过的结果：键盘弹出时的版面、手指滚动回看、输入法、切到后台再回来、存进 IndexedDB 的密钥过后还认不认。
    这些只在 Chrome 的引擎里走过
  - 终端里长按选字（xterm.js 在触摸屏上不支持）：菜单里有「复制屏幕上的字」；没有通知（会话等着你回答时手机不会响：`NOTIFY` 帧页面不认，iPhone 上的网页要推送服务才能在后台响）
  - 终端里不画二维码（`cca remote pair --web` 只打印地址，App 里才有二维码）

## 手机上的账号（3.7.5）

iPhone 上的 cca App 除了接入会话，还照 Mac App 的侧栏有「总览」「用量统计」「折合金额」「共享与同步」几页（ios.md「App」）。总览：配对过的每台电脑上的账号现在怎样
（在用 / 额度已用完 · 几点恢复 / 未登录 / 账号不符 / 登录失效 / 端口无法连接 / 节点选错了 / 出口有问题 / 建议先用，和 Mac App 一个口径）、在用什么（桌面 App、命令行里几个会话）、套餐、5 小时 / 本周 / 按模型的额度、
Codex 还能重置几次、Antigravity 的几组额度，一个账号一张带插画的卡片；点进去是这个账号的每周用量、折合金额和它的会话（点一下接入）。页上照 Mac App
侧栏那样按工具分开、能按套餐筛（套餐照 cca 给的原名，ios.md「App」的 `AccountsView`）。用量统计、折合金额把各台电脑上的官方账号放在一起比；
共享与同步说每台电脑在这个配对所在的 Team 里怎样（配置同步了没有、是不是管理员、分给它几个账号）。
额度用完了、到了重置的时候推一条通知（push.md「额度的通知」）。只看，不在手机上操作（登录、切换、重置额度都还在电脑上做）；只给手机
（`peer.web`），cca 的设备之间不给。用户要的（2026-11-26）：像 Mac App 那样补全 iOS App，加上额度用完、到了新周期重置的通知；2026-11-27：总览、
用量统计、折合金额、远程会话、共享与同步都放到 iOS 上，设计语言和 Mac 一致（折合金额、Team、在用什么是这时加进明文的：线上的格式、上限没变，
Team 的服务器不用更新；随 3.7.9 发布）。2026-11-28 又加了出口检测的结果、为什么用不了、第三方 API 的模型、是哪个 Team 给的、套餐过时，
和那台电脑的 cca 版本、「远程会话」的开关、这台手机能不能操作、Mac App 页顶的那几条提示（ios.md「和 Mac App 的对照」；同样只是明文里加的，
Team 的服务器不用更新）。同一天（3.8.0-beta.2）又加了端口池的实况（端口连不上、节点选错了）、内置代理停了、App 后台刷新用量要同意 / 没查成、
电脑上的 cca 有新版本（下面「电脑那头另查的」），会话列表、启动器的「无响应」（server/README.md 里 `relay_list` 给的 `busy`：要 Team 的服务器
更新到 3.8.0 才有，旧的照旧只给 `online`，手机上照旧说「离线」）。再往后补齐了折合金额（按设备、按模型、请求数、
缓存命中率、无法识别账号：明文从这时起用 zlib 压过，不然放不下；下面「太大」前面那一条）。线上的格式
（密文、`status_put`、`relay_list` 的 `have` / `status`）在 server/README.md「账号的状态」，App 那一头在 ios.md「App」。Team 的服务器要 3.7.5
（级别 2，team.md「服务器要更新」）：旧的不认 `status_put`，手机上那台电脑一栏说要管理员更新服务器。

**谁放、什么时候放。** 辅助程序的 `remote-status`（`cli/src/cmd/remote/status.rs`；bash 的 `_remote-status`，在后台跑，`CCA_RO=1`：和
`_gui state` 一样只在内存里对账、不说话）。`status_kick` 起它：查完用量（`usage-render` 的最后：`cca usage`、App 定时查的都经过这里）、配好一个手机、
改了手机能不能接入（`remote-allow`）、状态栏里的本次金额变了（`meter/claude.rs` 的 `due_kick`：最多每分钟一次，被挡住的那一次带 `--after 秒` 排到那时）以后；没有手机的配对时什么都不起。同时只有一个在跑（`status.lock`），跑着的时候又有人叫（`status.again`）
它跑完再来一轮。每个手机的配对各放一份：
- 内容取自 `_gui state` 的那一份快照（`gui_snapshot(false)`：不读路由器端的代码、不算同步摘要），三个工具的账号照账号表的先后。装没装（`can_why` 的
  `app_missing`、`tool_missing`）照 bash 找到的命令、App、Chrome：`_remote-status` 和 `_gui state` 一样先 `gui_env` 把它们放进 `CCA_GUI_*`——3.8.0 和以前的版本少了这一步，
  手机上说那台电脑没装 Claude App、没装命令（回归在配好手机以后把放上来的那一份解开查 `why`：`cca-test spec dstatus`）
- 和会话一样分 Team：一个配对只看得到走它那台服务器的账号（`relay::session_hub`）
- 不让这台手机接入的（`allow … none`）：放一份空的（`"off": true`）盖掉原来的、到点再推的也拿掉，之后不再放
- 变了才放（明文去掉 `at` 的摘要，加上到点再推的那几条的编号和时间），没变的最多隔半小时（`EVERY`）放一次：服务器只在内存里存、重启就没了，
  手机照放上来的时间说是多久以前的
- 服务器太旧（`status_put` 回 404 `not_found`：3.7.5 以前的、没开中转的）：6 小时（`OLD_AGAIN`）以后再试
- 记着的在 `~/.cca/remote/status.json`（600）：`{"v":1,"pids":{配对编号:{"sum","put","old","noted"}}}`，`noted` 是推过的“用完了”
  （`{账号编号/窗口: 这一轮的时间}`）；没有邮箱、名字。配对表里没有了的配对下一轮忘掉

**明文**（v1，紧凑的 JSON；手机不认的项不管，样子不对的账号丢掉）：`{"v":1,"machine","cca"?,"update"?,"remote"?,"allow"?,"manage"?,"resume"?,"cost_line"?,"cost_review"?,"fp_threshold"?,"session_limits"?,"reviewer"?,"reviewers"?,"review_launch"?,"resume_launch"?,"schedule"?,"browser_macs"?,"browser_all"?,"browser_now"?,"browser_now_one"?,"problems"?,"accounts":[…],"more"?,"weeks"?,"cost"?,"team"?,"relay"?,"reviews"?,"off"?,"at"}`
- `machine`：和会话的说明里的一样（短主机名，`peers::machine_name`）；`at`：放的时间；`off`：不让接入了（`accounts` 是空的）
- 这台电脑的几样（`host_of`；少放账号时照样带着）：`cca`（cca 的版本）、`update`（有新版本：下面「电脑那头另查的」）、`android`（Android 上的 App 最近一次改动的那一版：cca 的 `ANDROID_APP`，只给不比这台的 cca 新的正式公开版，`android_of`；Android 的 App 比它旧时提示有新版本，docs/dev/android.md「新版本的提示」；iPhone 不看它）、`remote`（「远程会话」的开关：之后启动的会话放不放进
  会话宿主）、`allow`（这台手机在这台电脑上：`control` 能操作、`view` 只看）、`manage`（`true`：这台电脑让这台手机远程管理，launch.md「远程管理」；没让时不写）、`resume`（4.2.6 起，`true`：这台手机能续接这台电脑上以前的会话，launch.md「在手机上续接会话」：4.2.8 起能操作的都能，4.2.6、4.2.7 要在电脑上另外打开；不能时不写）、`cost_line`（「状态栏里显示本次金额」的开关，PROTOCOL 2.2 的
  `config.cost_line`：远程管理的「⋯」里开关它，docs/dev/cost.md「状态栏里的本次金额」；旧版的 cca 不给）、`cost_review`（Codex 的自动审查按哪个模型的价格折算，PROTOCOL 2.2 的
  `config.cost_review` 原样：`{model, as, default, choices}`；远程管理的「⋯」里换它，docs/dev/cost.md「自动审查的等效模型」；旧版的 cca 不给）、`fp_threshold`（3.9.20 起，模型检测的阈值，PROTOCOL 2.2 的 `config.fingerprint_threshold`：
  `{default, choices, tools}`；给所有手机：账号页「模型检测」照它说阈值，能远程管理的在「⋯」里改它，fingerprint.md「阈值」；旧版的 cca 不给）、`session_limits`（4.0.22 起，官方账号的会话限制，PROTOCOL 2.2 的
  `config.session_limits` 原样：每一项 `{value, default, max, choices, window?}`，Claude 的几项名字前面带 `claude_`；能远程管理的在「⋯」里改它，usage.md「命令行会话登记」；旧版的 cca 不给）、`reviewer`（新加的，并行评审请哪个账号，review.md：`{on: false}`，
  或者 `{on: true, tool}` 加上 `id`（这个配对看得到的账号：「一个账号」里的编号）、`hidden: true`（别的 Team 的、看不到的账号：只说有）、`gone: true`（不在账号表里了），看得到的账号另有 `model`、`effort`、`fast`、`default`、`choices`（PROTOCOL 2.2 的同名几项原样；4.1.0 及以前的 cca 没有这几项：手机只给换账号）；能远程管理的在「⋯」里换它；旧版的 cca 不给）、`reviewers`（新加的，三种工具的会话各请谁：`{"claude": …, "codex": …, "agy": …}`，每一份的样子和 `reviewer` 一样（`reviewer` 还是 Claude Code 的会话的那一份，给旧版的手机）；能远程管理的在「⋯」里分开换，MANAGE 的 `reviewer` 带 `t`；旧版的 cca 不给：手机只换得了 Claude Code 的）、`review_launch`（4.1.28 起，`1`：选好的只管由谁评审，启动时打开了的会话才评审，review.md「起会话时打开并行评审」；旧版的 cca 不给：选了以后新启动的会话都评审，手机照那样说）、`resume_launch`（新加的，`1`：这台电脑的 cca 能让手机续接会话；没让这台手机的（没有 `resume`），手机说在电脑上怎么打开；旧版的 cca 不给，手机什么都不说）、`schedule`（4.2.9 起，`1`：这台电脑的 cca 有定时任务，能管理它的手机在「远程会话」里给「定时任务」，schedule.md「手机上」；旧版的 cca 不给）、`browser_macs`（4.1.0 起，账号的浏览器指定得了的机型和系统，browser.md「指定机型和系统」：
  `{models: [{id, name, from}], systems: [旧的在前], host?}`，`from` 是这一款最早装得上 `systems` 里的第几个，`host`（4.1.6 起）是那台电脑的真实硬件那一行（`Apple M4 Pro · 14 核 · macOS 26.7.4`，读不出时没有，browser.md「真实硬件」）：有它的第一项是「真实硬件」，MANAGE 的 `m` 是 `host`、不带 `os`；只给能远程管理、又有账号带着 `browser.pick` 的手机：账号页的「机型和系统…」照它列；旧版的 cca 不给）、`browser_all`（4.1.1 起，只在是 `true` 时有：能一键备份、一起开关自动同步，browser.md「一键备份」；只给能远程管理、又有账号带着 `browser` 的手机：「所有账号的浏览器」那一页照它给）、`browser_now`（4.1.2 起，和 `browser_all` 一起有：备份、同步分开，那一页给「全部备份」「全部同步」两个按钮，MANAGE 的 `browser_sync_now`；没有的是一个「全部备份并同步」）、`browser_now_one`（4.1.12 起，和 `browser_now` 一起有：能只同步一个账号，账号的「更多」里给「立即同步」，`browser_sync_now` 带着 `a`；没有它的电脑不看 `a`、会把看得到的账号都同步一遍，手机不给）、`problems`（Mac App 页顶的那几条提示，`[{code, tool?, items?}]`，先后照 Mac 的 `TopBanners`：
  各工具的 `errors`（像 `table_invalid`）、`settings_problems`（`code` 是 `settings_problems`，`items` 是共享设置里的项：来源和配置键，不带值，最多 6 项）、`_gui state` 的
  `errors`，再是电脑那头另查的 `usage_consent`、`usage_failed`（带 `tool`）、`core_down`，私有版收不到更新的 `update_token`（3.8.13 起：私有版上 `config.private_token` 说 GitHub 不认存着的令牌、还没有令牌，release.md「私有版」）；同一个原因、同一个工具的只给一次，最多 8 条）。只给原因码，不给说明：说明里有
  路径、账号表的键、端口号
- 一个账号：`{"id","aid"?,"tool","name","kind","login","plan","tier","busy","app"?,"cli"?,"since"?,"usd"?,"usd_n"?,"ss"?,"color"?,"badge"?,"net","why"?,"model"?,"team"?,"port"?,"usage","usage_sync"?,"weeks","cost"?,"team_aliases"?,"tz"?,"dropped"?,"fp"?,"fp_can"?,"fp_why"?,"fpb"?}`
  - `id`：这个配对里的账号编号，`usage_tag(P, "acct\0" 工具 "\0" 账号目录名)`（`usage_tag(P, x)` 是 `hex(HMAC(P, "cca-remote/v1/usage\0" x))` 的前 16 个字符）：
    换别名不变，别的配对、服务器认不出是哪个账号。`aid`：会话的说明里的同一个账号摘要（这个 Team 的盐、账号表的键，`far::aid_of`），手机照它把会话
    放到账号下面；第三方 API 账号（4.0.25 起）的是 `presence_aid(第一个 Team 的盐, 工具, "api." 账号目录名)`（`api_aids`：和它的折合金额经 Team 同步时的一样，
    会话的说明里没有；关了设备统计时不带），它们也只经第一个 Team 配对（`relay::session_hub`）
  - `name`：别名（没起别名的是邮箱 @ 前面那一截，`far::short_name`）；不给邮箱、账号表的键
  - `kind`、`login`、`plan`、`tier`（`plan_tier`）照 `_gui state`；`busy`：这台电脑上在用（App 或者命令行）；`color`、`badge`：启动器图标的颜色和字
  - `usage`（没有是 null）：用量条目（PROTOCOL 3.1）里手机要的：`source`、`fetched_epoch`、`stale`、`error_code`（只给原因码：说明里有端口号这些）、
    `five_hour`、`seven_day`（`{utilization, resets_epoch, reset}`）、`model_scoped`、`use_first`、`reset_credits`（Codex）、`quota_groups`（Antigravity），
    同一个 Team 里别的设备查到、同步到那台电脑的另有 `by`（哪台设备查的，最多 48 个字；usage.md「额度同步」）：账号页写「3 分钟前在 mini 上查询」，那台电脑上没登录的账号也有
  - `usage_sync`（只在是 true 时有，`row_of`）：那台电脑上没登录它，别的设备查到的会同步过来。还没有额度时手机说「Team 里别的设备查询后会显示在这里」，「刷新用量」是请那台电脑从 Team 拿一次
  - `weeks`（没有是 null）：每周用量（PROTOCOL 2.2 的 `usage_weeks`）：`{since_epoch, weeks:[{start_epoch, end_epoch, used_percent, resets, current, partial}], summary}`
  - `weeks_groups`（Antigravity 按组记的每周用量，PROTOCOL 2.2 的 `usage_weeks_groups`；没有时不带，`groups_of`）：最多 4 组，每组 `{id, name}` 加上 `weeks` 那几项；手机的账号页每组一节、用量统计页每组一行
  - `app`、`cli`、`since`（只在在用时有，`row_of`）：桌面 App 开着（true）、命令行里经 cca 启动的会话有几个、最早那个从什么时候开始（总览的卡片、账号页那一句）
  - `usd`、`usd_n`（`row_of`，只在命令行里在用、状态栏记下了时有）：这几个会话这次合计花了多少（美分；PROTOCOL 2.2 的 `cli.usd`：Claude Code、agy 的状态栏和 Codex 的 notify 记下的，
    docs/dev/cost.md「状态栏里的本次金额」）；不是每个会话都记下了时 `usd_n` 是记下了的几个（`cli.usd_sessions`）。手机照 Mac 的 `Texts.working` 接在那一句后面：
    「终端里 2 个会话，已 12 分钟，本次 $3.42」「…，其中 1 个本次 $1.25」
  - `ss`（`row_of`，有放进会话宿主的会话记下了时）：那几个会话各花了多少（`{会话编号: 分}`，`cli.hosted` 来的，最多 20 个；少放每周用量时一起拿掉）：手机的会话列表照会话编号接在那一行后面（CcaRemoteKit 的 `sessionCents`）
  - `team_aliases`（3.8.6 起；只给能远程管理的手机，别的手机看不到这个账号在别的 Team 里叫什么；没有 Team 给它别名时不带）：「恢复默认别名」能改回的那几个
    （PROTOCOL 2.2 账号的 `team_aliases`，照加入 Team 的先后），每项 `{id, name, alias, same?, locked?}`：`id` 是按配对算的 Team 的编号 `team_tag`
    （`usage_tag(P, "team\0" Team 的编号)`：手机只拿来发回去，launch.md「远程管理」），`name` 是 Team 的名字、`alias` 是它给的别名，`same`：账号表里就是它，`locked`：它锁定了别名
  - `tz`（3.9.3 起；只给能远程管理的手机，只在这个账号能开关时区跟出口时带：PROTOCOL 2.2 的 `can.exit_tz`）：时区跟出口开没开（账号的 `exit_tz`），
    手机上开关它发远程管理的 `exit_tz`（launch.md「远程管理」）
  - `tz_diff`（4.1.0 起；和 `tz` 一起给，只在对不上时带：PROTOCOL 2.2 账号的 `exit_match` 是 `mismatch`）：`{t, muted?}`：`t` 是那句话（浏览器、App 的时区或者语言哪里和出口对不上，打开以前会不会问，isolation.md「打开前比对」），
    `muted`（只在是 true 时有）是在那台电脑上选过以后不再问。手机写在「时区跟出口」的开关下面（CcaRemoteKit 的 `AccountExitDiff`），开关拨了还没回话时不写
  - `browser`（4.0.27 起，`browser_of`；只给能远程管理的手机，只在这个账号能备份浏览器的资料时带：PROTOCOL 2.2 的 `can.browser`，macOS 上的官方账号）：
    账号浏览器的资料（PROTOCOL 2.2 账号的 `browser`，browser.md），`{id?, made?, dev?, from?, used?, keep, backups: […], cloud?, chip?, need?, chrome?, hw?, real?, cfg?, rev?, hwt?, own?, pick?, ker?, sync?}`：`id` 是资料的编号（16 个小写十六进制字符），`made`、`dev`
    是建的时间和在哪台设备上建的（最多 64 个字），`from`（`{dev?, made?, at?}`）是从哪台 Mac 导入的、那边导出的时间、导入的时间，`used`（只在是 true 时有）是资料目录里有东西
    （手机照它灰掉「在电脑上备份」），`keep` 是每个账号留几份；`backups` 最新的在前（最多 `BROWSER_BACKUPS`，8 个），每份 `{id, at, size, auto?}`：`id` 是备份的编号（`20261216-101500`，
    同一秒里再来是 `-2`……），`at` 是时间、`size` 是字节数，`auto` 是自动备份的原因（`restore`、`import`、`pull`、`migrate`）；`cloud` 是上次存到 Team 云端的时间、`chip` 是固定的芯片。
    新加的（4.1.0）：`need`（还差哪一步才打得开：`kernel`、`slot`，都好了不写；4.1.0-beta.4 的电脑还有 `service`；browser.md「安装引导」）、`chrome`（只在是 true 时有：没启用独立浏览器，用的是那台电脑上的 Google Chrome，`hw` 是「Google Chrome」，没有 `cfg` 那几项；browser.md「用哪个浏览器」）、
    `hw`（网站看到的是什么样的电脑：「机型 · 芯片 · macOS 的版本」，4.1.0 的电脑不写版本；`cfg` 是 `first` 时就是 Team 定的那一份）、`real`（4.1.6 起，只在是 true 时有：用的是那台电脑自己的真实硬件，`hw` 是「真实硬件」；4.1.16 的电脑写着「过验证」，4.1.15 及以前的带着芯片和系统，手机都只写「真实硬件」；browser.md「真实硬件」）、
    `cfg`（和 Team 定的对得怎样：`synced`、`first`、`pending`、`differs`，Team 没定不写；browser.md「配置的同步」）、`rev`（Team 定到第几版）、`hwt`（Team 定的是什么样的，`first` 时不写；定了用真实硬件的是「每台电脑用自己的真实硬件」）、`own`（只在是 true 时有：
    电脑自己原来的还留着，能换回来）、`pick`（`{m?, os?, team?}`：能给它指定机型和系统，现在是哪一款（用真实硬件的是 `host`）、哪一版；`team` 只在是 true 时有：改的是 Team 给它定的那一份；能选什么在外层的 `browser_macs`；browser.md「指定机型和系统」）、
    `ker`（`{v, auto, new?}`：下次打开用哪一版 CCA-Chromium、跟不跟着自动更新，`new` 是停在旧版的、电脑上已经有的更新的那一版；browser.md「内核的自动更新」）、
    `sync`（4.1.1 起，`{on, why?}`：在这台电脑上和云端自动同步没有，存得了云端的才有；`why` 是上次为什么没存上，去掉了邮箱、地址；browser.md「自动同步」）、`owner`（4.1.2 起，只在是 false 时有：别人建的 Team 给的，那台电脑只和云端同步，「全部备份」不算它；browser.md「备份和同步分开」）。`pick`、`ker`、`sync` 用 Google Chrome 的没有。
    手机的账号页照它画「浏览器」一节、「所有账号的浏览器」那一页，发远程管理的 `browser_backup`、`browser_restore`、`browser_config`、`browser_kernel`、`browser_sync`、`browser_backup_all`、`browser_sync_now`（launch.md「远程管理」）。没有邮箱、路径，不在少放的先后里（一个账号几百字节）
  - `dropped`（3.9.6 起；给能远程管理的手机，新加的能续接会话的手机也有，那时只有 `id`：续接时不列这样的账号）：Team 不再给、这台电脑本来就有、还没定删除还是保留（PROTOCOL 2.2 账号的 `team_dropped`），`{id, del?, name?}`：`id` 是
    按配对算的 Team 的编号（`team_tag`），`name` 是 Team 的名字（读不出来时没有），`del`（3.9.18 起，总是 true）说这台电脑上的 cca 能删除。手机的账号页照它问
    「删除…」「保留」，发远程管理的 `team_rm` / `team_keep`；没有 `del` 的（3.9.17 及以前的电脑）问「移出账号列表」「保留」，发 `team_park` / `team_keep`。
    问不问看能不能远程管理这台电脑，不看有没有这一项
  - `fp`（新加的，`fp_of`；检测过才有，给所有手机）：上次模型检测的结论（PROTOCOL 2.2 账号的 `fingerprint`，fingerprint.md），`{at, by?, auto?, next?, data?, models: […]}`：
    `at` 是检测的时间，`by` 是在哪台设备上检测的（最多 48 个字），`auto`（只在是 true 时有）是自动检测的，`next` 是主动检测最早什么时候能再做（cca 给的 `next_epoch`，
    取整；手机照它灰掉「检测模型」，不自己算间隔），`data` 是参考库的日期（`YYYY-MM-DD`）；每个系列一项（最多 4 个，`FP_MODELS`）`{series, label, verdict, valid, asked, like?, confidence?, share?, threshold?, top?, tentative?, note?}`：`verdict` 是 cca 的结论码
    （小写字母和下划线，手机不认识的当没检测成），`valid` / `asked` 截到 0～99，`confidence` 是 0～1（两位小数），`share`（3.9.20 起）是回答像要的模型的比例（0～1，两位小数），
    `threshold`（3.9.20 起）是下结论用的阈值（1～99：结论已经照电脑现在的阈值判断过，PROTOCOL 2.2；不在范围里的不给），两样都有时手机把比例写在结论后面，没有的（旧版 cca、
    没有比例的旧结论）只写结论，`top` 是结论说的那一组里最像的模型的名字，`note` 照远程管理回的话
    那样去掉邮箱、地址、端口号（`tidy`，最多 120 个字）。没有邮箱、账号表的键，不在少放的先后里（一个账号一两百字节）
  - `fp_can`（新加的；只给能远程管理的手机，只在这个账号能检测时带：PROTOCOL 2.2 的 `can.fingerprint`，装了这个工具）：手机照它给「检测模型」，发远程管理的 `fingerprint`
    （launch.md「远程管理」）
  - `fp_why`（4.0.25 起；给所有手机，只在这个账号不能检测、原因要告诉手机时带）：现在只有 `admin`，Team 给的账号、那台电脑是那个 Team 的成员
    （PROTOCOL 2.2 的 `can_why.fingerprint` 是 `team_admin`，fingerprint.md「谁来检测」）：手机照样显示「模型检测」一节，不给「检测模型」，说只在管理员设备上检测
  - `fpb`（新加的；正在检测这个账号时才有，给所有手机）：PROTOCOL 2.2 账号的 `fingerprint_busy`，`{by, since?, here?, queued?}`：`by` 是哪台设备（最多 48 个字），`since` 是开始的时间
    （取整），`here`（只在是 true 时有）是就在这台电脑上，`queued`（只在是 true 时有，3.9.20 起）是在这台电脑上排着队等着检测（一次只检测一个账号，fingerprint.md「排队」；
    `since` 是开始排队的时间），`wait_by`（4.0.25 起，只在排着队时有，最多 48 个字）是排到了这台电脑、在等同一个 Team 里正在检测的哪台设备（fingerprint.md「一次只有一台设备」）。手机照它说「正在检测」「排队等待检测」、灰掉「检测模型」。请电脑检测、电脑先回了 `pending` 以后，手机自己记着请了（最多 30 分钟，
    `AppModel.fingerprintAskFor`；排着队的时候 `fpb` 一直在，等得再久也照它说）；请了 5 分钟以后电脑封的状态里既没有 `fpb` 也没有新的结论，就当这次没检测（`fingerprintStartIn`）
  - `cost`（还没有记录、折合金额关着时没有，`cost_of`）：账号的折合金额（PROTOCOL 2.2 的 `cost`），金额都是美分的整数：
    `{"since","weeks":[…],"week_end","week_hours":[…],"days":[…],"day_end","day_date"?,"sum":[按周, 按天],"average":[…],"average_n":[…],"cache_hit":[…],"hit_tokens",
    "sync"?,"missing"?,"missing_names"?,"tk"?,"req"?,"unpriced"?,"unpriced_models"?,"unpriced_n"?,"models"?,"devices"?}`。
    按周的（最多 13 项，最后一项是这一周）、按天的（30 项，最后一项是今天）只给金额，起止由手机照 `week_end` / `day_end` 和 `week_hours`（各项几个小时，
    换了切法的那一项不是 168）首尾相接往前推，按天的日期照 `day_date`（cca 给的那台电脑上今天的日期）往前数；哪几项开始时还没有记录由手机照 `since` 算
    （晚于这一项开始，和 cca 的 `partial` 一样）；合计照 cca 算好的给（各项四舍五入到分再加会差一两分）。`hit_tokens`：按周、按天两段各 `[读缓存的, 输入的]` token
    （输入的是没走缓存的、读缓存的、写缓存的加起来：cca 算缓存命中率的分母），手机把几个账号的先加起来再算命中率，和 cca 一个算法（不把比率平均）。
    `sync`：同步没成时 cca 给的状态（只给状态，不给说明：说明里有服务器地址）；`missing`：还有几台设备没算进来，`missing_names` 是前 3 台的名字。
    `tk`（2026-12-01 起）：每一项的 token，按周的、按天的两列，一项是 `[输入, 输出, 缓存读, 缓存写]`（PROTOCOL 2.2 的 `tokens`，输入是没走缓存的那一部分；
    cca 没给是 null），和金额一一对应（手机照它们从后往前对齐）：账号页写这一周 / 今天（点了柱子时是那一项）的 token，和 Mac App 显示细节时那一行一样。
    太长时去掉它和按模型那一行的最后一样（`CostFit::NoTokens`，在设备那几行的 token 之后；外面什么都不写：手机只是不写 token 那几行），再去掉下面几样（外面的 `cost` 写 `"brief": true`）：
    - `req`：每一项的请求数（按周的、按天的两列）；`unpriced`：其中没有公开价格的模型的（有才带）；`unpriced_models`：没有公开价格的模型（最多 6 个），
      `unpriced_n`：它们近 12 周的请求数
    - `models`：前 12 个（`COST_MODELS`；其余的手机照合计减去列出的算「其他」），`[模型名或 null（没按模型记下的那一部分）, 近 12 周, 近 30 天,
      暂按哪个同系列模型的价格（cca 的价格表里还没有它时才有）或 null, [请求数], [其中没有公开价格的], [缓存命中率], [[读缓存的, 输入的] token],
      [[输入, 输出, 缓存读, 缓存写] token]]`，后五样都是按周、按天两个；后两样 cca 给了 token 才有（3.9.1 及以前的 cca 只给整个账号的那几行），最后一样（2026-12-01 起）只在带着 `tk` 时有，
      手机写在那一行下面（3.8.0-beta.4 及以前只有前 4 样、前 3 个）
    - `devices`：用过它的设备（cca 给的 `used`；以前只在两台以上、或者有很久没同步上来的时才有），最多 8 台，
      `[名字, 这台是 1, 近 12 周, 近 30 天, 很久没同步上来是 1, 上次同步的时间或 null, {"k": 设备的编号, …}]`。编号是 `dev_tag`：cca 给的设备 id（那台设备的
      公钥的指纹）的摘要，`sha256("cca-remote/v1/device\0" id)` 的前 16 个十六进制字符，几台电脑、几个 Team 放上来的同一台设备一样，手机照它把同一台设备的
      放到一起（设备菜单、看一台设备）。用过它的有两台以上时那个对象里还有这台设备自己的 `weeks`、`days`、`sum`、`average`、`average_n`、`cache_hit`
      （和账号的那几项一个样子；平均按整个账号的那几周、那几天算）和它的 `models`（同上；2026-12-02 起 cca 给了设备的 token，后两样也有，放不下时最先去掉的就是它们：
      `CostFit::NoDeviceTokens`，去掉以后和以前一样）；只有一台时那一台就是整个账号，只给编号。
      每一项的请求数、没有公开价格的、每一项的 token 只有整个账号的（cca 给设备的那一份不带）
  - `net`（`net_of`）：出口检测（PROTOCOL 2.2 的 `health`）里手机要的，从没测过是 `{}`：`{result, why?, region?, trust?, trust_label?, dns?, webrtc?, stale?, applies?, at?, source?}`（`why` 是没成的原因，一句话、不带地址，旧版的宿主不给）
    （`region` 是受限的地区，`dns`、`webrtc` 是泄露检测的结论；`stale` 只在过期时写 true、`applies` 只在不适用时写 false、`source` 只在启动时测的写 `launch`）；
    不给出口 IP、运营商、说明。手机照它和 Mac App 的 `Diagnosis` 一个口径说「有问题」、不建议先用（ios.md「App」的 `AccountMood`）
  - `why`（`why_of`，都用得了时没有）：为什么用不了（PROTOCOL 2.2 的 `can_why`）里的 `app`（`app_missing` 是没装桌面 App）、`cli`（`tool_missing` 是没装终端里的命令）
  - `model`：第三方 API 账号的模型（不给接口的地址）；`team`：给它的 Team 的名字（Team 给的才有；这台电脑已经不在那个 Team 里的不写）；
    `usage` 里另有 `outdated_login_plan`（套餐过时：Claude Code 登录时记下的套餐，PROTOCOL 3.1）
  - `port`（端口池的实况里有问题时才有，下面「电脑那头另查的」）：`closed` 端口连不上（Mac App 的「端口无法连接」）、`drift` 路由器给它选错了节点（「节点选错了」）
- `cost`：这台电脑的折合金额那几样（PROTOCOL 2.2 的 `cost_total`，`cost_meta`）：`{"prices_date","updated","scanning"?,"unattributed"?,"me"?,"orphan"?,"removed"?,"brief"?,"sessions"?}`
  （`unattributed`：这台电脑近 30 天认不出是哪个账号的，美分，只算它自己的，几台电脑的加起来不重复；`me`：这台电脑在设备列表里的编号（`dev_tag`）；
  `orphan`（`orphan_of`）：这台电脑自己认不出是哪个账号的用量，和账号的 `cost` 一样的前几样（`since`、按日历周切的 `weeks` 这些、`sum`、`average`、
  `cache_hit`；3.9.8 起还有 `hit_tokens`（这台电脑的读缓存、输入的 token：手机把它算进合计的命中率）和 `models`（这台电脑的按模型，前 12 个，同账号那一行的
  token 照少放的那一级）；没有请求数、每一项的 token）加上它在设备列表里的名字 `name`：手机的「无法识别账号」那一组一台电脑一行。经 Team 同步来的别的设备的不放：
  那是几个 Team 的混在一起的，这个配对的手机不该看到别的 Team 的设备。`brief`：各账号的 `cost` 没带上面那几样，`orphan`、`removed` 也不带按模型的
  （3.9.7 及以前这时不带 `orphan`）；
  `removed`（3.9.8 起，`removed_doc`）：这台电脑上不在账号表里的账号（PROTOCOL 2.2 的 `cost_total.removed`）的用量，`[{"tool", "n", "aid"?, "cost"?, "others"?}]`。
  这个配对有 Team 的盐、一个工具认得出邮箱的不超过 6 个（`COST_REMOVED`）时一个账号一项：`aid` 是账号摘要（`presence_aid`，和账号那一行的
  `aid` 同一种；不放邮箱；第三方 API 账号照 `removed_each` 的 `who` 算，4.0.25 起）：经 Team 同步过的账号用那个 Team 的盐（3.9.13 起，`removed_cost` 照 `each[].hub` 认，`cost_meta_with` 的 `salt_of`：经哪个配对
  放上来都一样，和列着它的电脑经那个 Team 给的那一行对得上），别的用这个配对的 Team 的盐，`n` 是 1（3.9.8～3.9.12 还有记不出邮箱的那几个身份并成的一项：
  没有 `aid`，`n` 是几个）；不然一个工具一项（没有 `aid`，`n` 是这台电脑用过的几个账号，
  只有这台电脑的）。`cost` 是 `orphan` 那几样（只有这台电脑自己的那一份，没有 `name`），一样照少放的那一级；这台电脑没用过、只有别的设备用过的账号没有 `cost`
  （3.9.10 及以前的手机不认没有 `cost` 的项，也不认 `others`：它们照旧只加各台电脑自己的那一份，不会多算）。3.9.11 起以前经 Team 同步过的账号（cost.md
  「不在账号表里的账号」）另带别的设备的 `others`：`[{"k": 设备的编号（dev_tag，和账号的 devices 里同一台的一样）, "name", "stale": true（很久没同步了才有）,
  "cost": 那台设备的那一份（同 `cost`）}]`，最多 8 台（`COST_DEVICES`），`brief` 时不放（账号那几行没带按设备的，手机去不了重）。按账号分开的几份
  （`mine`、`each[].cost`、`each[].others`）电脑那头经 `gui_snapshot_for_phone`（`CostView::removed_each`）算，照整组的起点算平均（3.9.14 起：各份的平均每周、平均每天加起来是电脑上那一行的，cost.md「不在账号表里的账号」），`_gui state` 里没有）；
  折合金额关着（`cost_total` 是 null）时没有这一项，手机的折合金额页不列这台电脑的账号。
  `sessions`（2026-12-01 起，`sessions_of` → `sessions_doc`；cost.md「每个会话的用量」）：这台电脑的会话用量，取自 PROTOCOL 2.2 的 `cost_sessions`（最后一条回复新的在前）里
  近 14 天的，每种工具最多 20 个（`SESS_PHONE`；以前的 cca 是一共 20 个），一项是数组 `[工具, 账号编号, 目录, 开始, 最后, 美分, 请求数, [输入, 输出, 缓存读, 缓存写], 记号, 其中补上的美分, 没算钱的请求数,
  [[模型名, 美分, 请求数, 没算钱的请求数, 按谁的价格估算|null]…], 内容简介|null, 评审|null, 续接]`（最后三样是新加的，后面是 null 的不写）：账号编号同账号的 `id`（用过几个账号的是头一个这个配对看得到的；没用过账号表里的账号的——认不出的、
  不经 cca 直接登录的——是 null，同 `orphan` 是那台电脑自己的；只用过别的 Team、别的工具的账号的不给），目录的主目录写成 `~`（清理过，最多 256 个字；Antigravity 的会话
  没有目录），记号（`sess_mark`，Mac App 的 `allUnpriced`、`estimated`）2 是请求都用的没有公开价格的模型、1 是有按同系列估算的新模型、0 是都照标价算的，
  模型（`sess_models`）是金额最多的前 3 个，没写模型名的是 `""`，内容简介（`topic`，最多 60 个字：`TOPIC_PHONE`）是 cost.md「每个会话的用量」的，评审（review.md「记录和评审导图」）是 `[评了几次, 几次有问题, 最后一次的结果]`（`o` 没问题、`f` 有问题、`s` 只有待核实的、`x` 没评成）：评审过的 Claude Code 会话；或者一个字符串：评审自己的对话，写被评审的会话的内容简介（说不出、是别的 Team 的会话时是 `""`）。续接（`Again`）是 `[会话的编号, 用哪个账号]`，只给允许了续接会话的配对（`resume`）、续接得了的会话：编号是按配对算的（`session_tag`，16 个小写十六进制，手机续接时说的是它：LAUNCH 的 `s`），账号是编号，
  只有编号一项时要先选一个（原来的账号没有了，或者这个配对看不到）。不放会话的 id、用过的各个账号是多少。太长时第一个去掉（下面），
  写 `"sessions": false`：手机说那台电脑上的账号较多、会话的用量没有上传，不说成没有会话；旧的手机 App 不认这一样
  `sessions_by_usd`（2026-12-03 起，`sessions_by_usd_of` → `sessions_doc`；「会话用量」的「按金额」）：同样的一项，取自 PROTOCOL 2.2 的 `cost_sessions_by_usd` 和
  `cost_sessions` 并在一起、去掉重的（`工具:id`），近 14 天的里金额多的在前（一样多时最后使用的在前），每种工具最多 20 个，同样只给这个配对看得到的：
  按时间挑的那 20 个里没有的贵的会话在这里（手机按金额看时才排得对）。两份都是空的时都不写；太长时比 `sessions` 先去掉（写 `"sessions_by_usd": false`，
  `sessions` 还带着：手机按金额只排得了最后使用的那几个，照它说一声）；`sessions` 是 `false` 时不写这一项。以前的 cca 没有它，旧的手机 App 不认它
- `reviews`（新加的，`reviews_of`；review.md「记录和评审导图」）：并行评审评过的会话，取自 PROTOCOL 2.2 的 `reviews`，最后评审的在前；没评审过的不写，折合金额关着也有。近 14 天的最多 10 个会话（`REVIEWS_PHONE`）、
  各自最后的 3 个评审（`REVIEWS_PHONE_TALKS`）、各自最后 8 次（`REVIEWS_PHONE_ROUNDS`）：`[会话的账号的编号|null, 名字|null, 内容简介|null, 目录|null, 最后一次评审的时间, [[工具, 账号编号|null, 名字|null, 模型, 思考强度, 快速模式（1 / 0）, 评了几次, 几次有问题, [[时间, 结果, 确凿几条, 待核实几条]…]]…], 会话的工具?, 续接?]`（目录、结果的写法同上面的会话；第 7 项是新加的：Codex、Antigravity 的会话写 `codex`、`agy`，Claude Code 的不写；第 8 项也是新加的，同上面会话的「续接」，这时 Claude Code 的第 7 项写 null）。
  账号是这个配对看得到的只写编号，不在账号表里了的只写那时的名字，别的 Team 的评审两样都是 null；会话用的是别的 Team 的账号时整个会话不给。不带会话的 id。太长时在两份会话用量后面去掉（下面），写 `"reviews": false`：手机说那台电脑上的没有上传
- `team`：这个配对所在的 Team（PROTOCOL 4.14 的 `config.teams` 里编号是这台服务器的那一项，`team_of`）：
  `{"name","role","state","seq","accounts","device","host","coadmin"?,"error"?,"joined"?,"update"?,"plan"?,"entries"?,"via"?}`（`error` 最多 160 个字，`update` 是服务器要更新的原因）。
  `entries`、`via`（新加的，team.md「入口」）：这台服务器的入口（`主机:端口`，最多 8 个、各 80 个字；用不了入口的 Team 不写）、那台电脑现在经哪一个连服务器。手机照它整份换自己记着的入口——「不放服务器地址」的例外：`host` 本来就在这里，入口是同一台服务器的别的地址，手机靠它才连得上。
  `plan`（4.1.0 起，激活过浏览器服务才有；browser.md「套餐」）：`{"id","label","tier","used","max","exp"?,"expired"?,"then"?}`：哪一档（叫法、徽标照 `label`、`tier`）、几个账号用着独立浏览器、最多几个、什么时候到期（免费版不到期，没有 `exp`）；
  `expired` 只在是 true 时有；`then`（新加的）是这一档用完以后接着用的那一档的叫法，没有就不写。手机「共享与同步」页在 Team 的名字旁边画徽标、下面一行说名额（几台电脑都在这个 Team 里时照管理员的那台的）
- `relay`（新加的，`relay_of`；这个配对所在的 Team 定了代理中转才有，给所有手机，少放账号时照样带着）：PROTOCOL 2.2 的 `config.relay` 里这个 Team 的，relay.md，用得着的每一边一项：
  `[{"w","use","relays":[{"id","name","cf"?,"ips"?,"at"?,"test"?}],"nodes":[名字],"count","away"?,"away_count"?,"away_by"?,"wait"?}]`。`w` 是哪一边：`router` 路由器上的、`local` 内置代理的；`relays` 照 Team 定的先后，`id`
  是中转的代号（`relay::id_of`：Team 的编号和名字的摘要的前 6 位，远程管理的 `relay`、`relay_speed`、`relay_ip` 用它说是哪个：名字里什么字都可能有），走 Cloudflare 的有 `cf` 和 `ips`（几个优选 IP；地址不给），
  定过的另有 `at`（什么时候），测速挑的另有 `test`；`use` 是用着的那个的代号或者 `direct`（网络直连）；`nodes` 是经它连的节点的前 3 个（`RELAY_NODES`），一共 `count` 个；
  节点在几个 Team 里都要经中转连、现在经别的 Team 的中转连的（不在 `nodes` 里）另有 `away`（前 3 个的名字）、`away_count`，`away_by` 是那个 Team 的名字：经几个 Team 的、经共用路由器的别的设备的 Team 的不写，
  没让这台手机远程管理的也不写（`relay_plain`：和 `team_aliases` 一样，它看不到这台电脑还在哪些 Team 里）；
  `wait`（只在是 true 时有）：改过的还没同步到路由器上（`core/relay.rs` 的 `pending`），手机说要在电脑上同步
- `cemetery`（新加的，`cemetery_for`、`host_cemetery_of`；risk.md「Claude 墓碑」，没有 Claude 账号时不写）：PROTOCOL 2.2 的 `cemetery`，手机「账号风控」页的「Claude 墓碑」照它画。
  各项统计是那台电脑所有账号的（和 Mac 上那一页一样）：`{"total","active_n","banned_n","retired_n","unknown_n","early_n","early_pct","s48h","s7d","s14d","s30d","median","shortest","longest","cents","avg_cents","reqs","curve":[[秒,百分之几],…],"buckets":[{"id","label","banned","active"}],"plans":[…],"sources":[…],…}`（存活率是百分数，时长是秒，金额是美分；说不准的、折合金额关着的是 null）；
  `curve` 是存活率的曲线（PROTOCOL 2.2 的同名），最多 32 级（`CEMETERY_CURVE`：再多的去掉掉得最少的，最后一级总留着）；`plans`、`sources` 是按套餐、按来源分的几组（`by_plan`、`by_source`），一组 `{"id","label"}` 加上从 `total` 到 `curve` 同样的那几项，说不准的、空的曲线不写（0% 要写）。没有 `plans` 的是旧版 cca：手机没有「分组对比」，也不能标记；
  三个列表 `active`、`tombs`、`retired` 各最多 24 个（`CEMETERY_MAX`），只给这个配对看得到的（不在账号表里的账号照给过它的 Team 分；认不出是哪个账号的封号记录都给）：`{"id","name","plan","plan_tier","plan_group","plan_marked"?,"source"?,"node","born"?,"early"?,"cents"?,"reqs"?}`（`plan_group` 是它在 `plans` 的哪一组；`plan_marked` 是人标的套餐，只在是 true 时有；`source` 只有 `own`、`bought`，没标的不写），后两个列表另有 `status`、`reason`、`life`?、`end`?、`protected`?、`tomb_id`?（在这台电脑上撤得掉的才有）、`team`?（新加的：cca 看不出来自哪个 Team、能由人选的才有；`"this"` 是选了这个配对的 Team，`"unknown"` 是还没选。这台电脑没有和这个配对的 Team 的设备同步时不给）。
  `id` 是账号的编号（后两个列表里的是另算的 16 位编号，`tomb_tag`，已封号、还在账号表里的也是；`retired` 里的拿它发 `risk_ban` 补标记，三个列表里的都能拿它发 `risk_mark` 标套餐、来源，有 `team` 的还能选是不是这个配对的 Team 给的），没有别名的账号写 @ 前面的（和账号页一样），不放邮箱、账号表的键。在用的不给用了多久，手机照 `born` 算：不然内容一直在变，每次都要重新放。太长时和折合金额一起去掉
- 触发 SafeGuard 的次数（新加的；risk.md「SafeGuard」，取自 PROTOCOL 2.2 的 `safeguard`；太长时也一直带着，很短）：
  - 触发过的 Claude 账号那一行的 `sg`（`guard_of`）：`{"d","w","m","t","next","last"?,"k":[[类别的编号, 说法, 几次]…]?,"until"?,"mins"?}`：今天、本周、本月、一共各几次，再触发一次建议停几分钟，最近一次，按类别的（最多 6 类），
    正建议停着时停到什么时候、停几分钟。没触发过的不写
  - 那台电脑的 `safeguard`（`host_of`）：`{"on","warn","since"?,"ends":[今天, 这一周, 这个月到什么时候],"none"?}`：数着没有（折合金额开没开）、提不提醒、从什么时候起的会话记录都看过、认不出是哪个账号的一共几次。
    过了 `ends` 的手机当成 0 次（电脑睡着时放着的还是昨天的）。没有这一项的是旧版 cca：手机的「账号风控」页没有「SafeGuard」
  - `risk_settings` 多一项 `safeguard`（`{"value","default"}`）：提醒的开关，允许远程管理的手机用 `risk_set` 改
- 实际模型（新加的；cost.md「实际模型」，取自 PROTOCOL 2.2 的 `actual_models`；只有 Gemini 账号有）：
  - 有请求记录的 Gemini 账号那一行的 `act`（`act_of`）：`{"n","d","days","rows":[[结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]…],"more"?}`：近 `days` 天一共几次请求、
    其中几次与选的模型不一致，一行一种（结论 `same`、`variant`、`other`，来源 `cli`、`app`；一致的那几行不分选的是哪个写法、哪一档，选的模型是空的；照电脑上的先后：
    不一致的在前；最多 8 行，`ACT_ROWS`），`more` 是没给的有几种。没有请求记录的不写
  - 那台电脑的 `act`（`host_of`）：同样的一份，是无法识别账号的（Antigravity App 里的请求、直接运行 agy 的请求）；手机在那台电脑的每个 Gemini 账号的页里都列出来。
    账号和电脑都没有 `act` 的是旧版 cca 或者近 30 天没有记录：手机没有「实际模型」一节
  - 太长时两处的 `act` 和每周用量一起去掉（`doc_for` 的 `fit.weeks`）
- 压缩（3.8.0-beta.5 起，`crypto.rs` 的 `status_plain`）：明文是紧凑的 JSON 用 zlib 压过（级别 9），再用空格补齐到 256 的整数倍；手机解开以后看第一个字节，
  `{` 是以前的 cca 放的、没压过的 JSON，别的照 zlib 解（CcaRemoteKit 的 `statusPlain`：核对 zlib 的头，解出来最多 4 MiB，再长的不要）。加上按设备、按模型的
  这些以后 JSON 本身放不进 `STATUS_BLOB`（实测 13 个账号：JSON 42,902 字节，压过 8,289 字节，密文 11,264 个字符，上限的 27%），服务器的上限没改、Team 的服务器
  不用更新。旧的手机 App（TestFlight 20261128.71735 及以前）解不开压过的，当作那台电脑还没放上来：cca 的这个版本要和新的 TestFlight 构建一起发。
  加上 `tk` 和按模型的 token 以后（2026-12-01 拿维护者的 `_gui state` 量的：16 个账号，12 个有折合金额，按模型的共 40 行；没算这台电脑的提示、Team
  那几样，账号也没按服务器分开）：明文 53,033 → 64,141 字节，密文 13,312 → 18,092 个字符（上限的 44%），全带放得下；旧的手机 App 不认这两样，照旧显示别的。
  会话用量改成每种工具各 20 个以后（2026-12-01，照维护者近 14 天的会话估的：Claude 103、Codex 63、Antigravity 259 个；以前一共 20 个）：这一样压过约 0.9 → 2.7 KB，
  密文多约 2,300 个字符（上限的 6%）
  设备那几行加上按模型的 token 以后（2026-12-02 拿维护者的 `_gui state` 量的：16 个账号，12 个有折合金额，两台以上设备的账号里设备那几行按模型的共 66 行；
  没算这台电脑的提示、Team 那几样，账号也没按服务器分开）：带会话用量、全带的密文 22,872 → 24,920 个字符（上限的 61%），全带放得下
  加上按金额挑的会话以后（2026-12-03 拿维护者的 `_gui state` 量的：16 个账号，两份会话各 60 个——三种工具各 20 个；同样没算提示、Team，没按服务器分开）：
  密文 26,968 → 30,040 个字符（上限的 66% → 73%），全带放得下；两份会话都不带是 23,552
- 太大（密文超过 `STATUS_BLOB`）：一级一级少放（`seal_doc` → `seal_within`，测试用小一点的上限）：先不带设备那几行按模型的 token（`CostFit::NoDeviceTokens`，2026-12-02 起：去掉以后和以前的 cca 放的一样长，
  以前放得下的照旧放得下），再不带按金额挑的会话（`cost` 里写 `"sessions_by_usd": false`，2026-12-03 起；`SessFit::Recent`，设备那几行的 token 放得下就再带上），
  再不带会话用量（`cost` 里写 `"sessions": false`，同上再试一次带设备的 token），再不带评审导图（`"reviews": false`），再不带折合金额里每一项、每个模型的 token（`tk`、按模型那一行的
  最后一样），再不带按模型、按设备、请求数、没有公开价格的（`orphan`、`removed` 只留合计那几样；3.9.7 及以前连 `orphan` 也不带；
  外面的 `cost` 写 `"brief": true`），再不带每周用量（各账号的 `weeks` 是 null、不带 `weeks_groups`、`ss`、`act`，外面写 `"weeks": false`：手机照它说那台电脑上的
  账号太多、每周用量没放上来，不说成还没有记录），再不带折合金额（各账号没有 `cost`，外面的 `cost` 是 `false`，手机同样照实说），还放不下再少放账号（`more`
  是少放了几个；压过的长短不和账号的个数成正比，二分着找放得下的最多几个）

**电脑那头另查的**（3.8.0-beta.2）：Mac App 开着时页顶、总览上才有的那几样，手机照 Mac App 开着时的样子说（App 关着时这几样 Mac 上也看不到：
内置代理没人托管、没人在后台查用量）。都在 `status.rs` 的 `publish` 里并进去，`watched`（macOS 上是界面 App 开着：照进程认；Linux 上没有
界面 App，总是算）不成立时一样都不给：
- 端口池的实况、内置代理（`live_refresh`）：放完一轮以后，有手机的配对、`watched` 时另跑一次 `cca _gui live`（PROTOCOL 2.3，最多等 45 秒 `LIVE_WAIT`：在家要经 SSH 问
  路由器）；上次查到有问题时隔 2 分钟（`LIVE_RECHECK`），不然隔 10 分钟（`LIVE_EVERY`）。结果记在 `status.json` 的 `live`（`{"at","ports":{编号: "closed" | "drift"},"core_down"}`，
  编号是 sha256(工具 "\0" 账号表的键) 的前 16 个字符：文件里不写邮箱；没查成的只有 `at`），和记着的不一样时马上再放一轮（`status.again`）；过了半小时（`LIVE_STALE`）的不给。
  `slots` 里 `closed`、`drift` 的账号带 `port`；`core_down`：走本机内核（`route` 是 local）、配好了却没在跑。`CCA_STATUS_LIVE=off` 不查（回归：它会在后台经 SSH 问路由器）
- App 后台刷新用量要同意 / 没查成（`remote-usage-poll`）：App 带着事件文件起的 `cca usage` 结束时（bash `cmd_usage` 的 EXIT trap）照退出码和事件记下（`poll_end`，
  和 Mac App 的 `finishUsage` 一个口径：成了两样都清掉；被信号停掉、取消的、要到终端里做的不动；要同意、没查成只在后台定时刷新时记——App 带着自己的进程号
  `CCA_USAGE_POLL`，PROTOCOL 3.1——手动刷新的没查成弹框说过了，只清掉「没查成」）。记在 `~/.cca/remote/usage-poll.json`（600，`{"v":1,"tools":{工具:{"consent"|"failed": App 的进程号}}}`，
  `usage-poll.lock` 锁着），记下它的 App 退出了就不算（Mac App 记在内存里，一样）；变了马上再放一轮
- 有新版本（`update_of`）：`cca update --check`（App 一天查一次的就是它，PROTOCOL 5.1）每次查完把结果记在 `~/.cca/update/check.json`（600；`CCA_RO` 下不记；查到的变了马上
  再放一轮），7 天内（`UPDATE_FRESH`）查的、比现在的新、和现在是同一种（公开版、私有版，release.md「私有版」：换了以后 App 还没再查时记下的是另一种的）才给；开发模式（cca 旁边有 `.git`）不给，和 App 一样
- 对不上的：Mac App 上点了「以后再说」的新版本提示手机上照样有（记在 App 的设置里，cca 不知道）

**额度用完了。** 规则（`status.rs` 的 `exhausted`；和 Mac App 的 `Diagnosis.quotaPressure` 里用完了的那些、CcaRemoteKit 的 `AccountStatus.exhausted` 是同一条）：
登录着、有用量（`source` 不是 none）、不是登录失效（`error_code` 不是 auth）；5 小时、本周两个窗口（Antigravity 是各组里这个窗口用得最少的那个：
一组用完了别的组的模型照样能用），四舍五入以后到了 100%、还没到重置时间（数据旧不旧不看：没到重置时间不会降下来）；按模型的窗口不算。
- 新用完的（同一个账号的同一个窗口这一轮没推过；两次查到的重置时间差不到一小时算同一轮，`SAME_ROUND`：Codex 的重置时间照“还有几秒”算，
  每次差一两秒）马上 `push_note`；推过的过了重置时间一天（`FORGET`）才忘掉。手机没要额度的通知、服务器没开推送（`sent` 是 false）也记上：
  之后打开了，也不补推以前用完的
- 重置时间在 8 天以内的放进 `later`（先到点的在前，最多 8 条），恢复的那一条服务器到点推
- 编号都是 `usage_tag` 算的：用完的 `"used\0" 账号编号 "\0" 窗口 "\0" 这一轮`，恢复的 `"back\0" …`，`later` 的 `slot` 是 `"slot\0" 账号编号 "\0" 窗口`
- 通知的明文、字：push.md「额度的通知」

**手机那一头**（CcaRemoteKit）：`RemoteClient.list` 查会话时带着 `have`（手里每个配对那一份的 `n`），回 `same` 的照用手里那一份、换上新的 `age`；
`PeerListing.status`（`Status.swift` 的 `HostStatus`，折合金额、Team 在 `Cost.swift`：解开、核对样子）、`statusServed`（回的里面有没有 `status`：没有是旧的服务器）。没问到服务器时
照手里那一份（界面上写着是多久以前的）。几台电脑上的同一个账号照 `aid`（同一个 Team 的盐算的，几台电脑给的一样）只列一次，没有 `aid` 的照列（第三方 API 账号 4.0.25 起也带：
第一个 Team 一样、名字一样的算同一个，它的折合金额两台电脑上的都有两台的；以前的 cca、关了设备统计的不带，照列）：
总览和小组件留 `Pages.overview` 挑的那一份（那台电脑两小时内放上来过的、在那台电脑上用着的、登录着的、有用量的、能请那台电脑检测模型的（`fp_can`：Team 给的账号只在管理员设备上检测），都一样时留配对在前的电脑的，不照谁放得晚：
卡片不随各台电脑上传换来换去），列在它那台电脑下面，别的电脑下面说另有几个（2026-12-13 起，以前的手机各列各的）；用量统计、折合金额留有数据的、放得晚的那一份（`Pages.distinct`；用量统计先留登录着的：没登录的那份只有同步来的，记的周数少）。折合金额页、账号页的设备菜单是各台电脑放上来的各个账号的 `devices`
照编号并起来的（`Pages.costDevices`：名字后面写是哪台配对的电脑，照 `me` 认；只在很久没同步上来的那几份里出现的写「很久没同步」），看一台设备时每个账号用
它那台设备的那一份（只有一台用过它时用整个账号的），没用过的账号不列；几个账号合起来的缓存命中率照 `hit_tokens` 加起来算，cca 给设备的那一份没有 token，
所以看一台设备时只有一个账号有数时才写。「无法识别账号」一台电脑一行（各台电脑的 `orphan`），列在最下面、不算进合计；以前的 cca 没有 `orphan`，照旧说各台
电脑的 `unattributed` 加起来是多少（没算进合计）。「不在列表里的账号」一台电脑一个工具一行（各台电脑的 `removed`：它自己的 `cost`，3.9.11 起还有 `others` 里别的设备的；去好了重的各份
（`Pages.removedShares`）照 `AccountCost.combined` 加起来），列在那个工具那一组最后，看一台设备时只有那台设备上的（它自己放的、别的电脑放的它的那一份）；
`others` 里的设备也进设备菜单（金额算进它那一台）。合计 = 列着的账号 + 「不在列表里的账号」（`CostTotalTile`；分工具时「不在列表里的账号」
算进它那个工具）；2026-12-04 以前的手机还加上「无法识别账号」（合计里另有一行），之后和 Mac、cca 3.9.13 一样不加（维护者定的：只算 cca 管过的账号）。
一台电脑经几个 Team 配对时放上来几份（一个配对一份，账号按 Team 分开放、各份里不重复），这台电脑自己的那几样——`orphan`、`removed`、以前的 cca 的
`unattributed`、账号编号是 null 的会话——每一份里都一样，手机一台电脑只认一份（`HostCost.perMachine`，`Pages.perMachine`：照 `me` 认是不是同一台、
照配对的先后取头一份有它的；以前的 cca 没给 `me` 的认不出，照加）。以前的手机把它们加了几遍：同一台 Mac 经两个 Team 配对时「无法识别账号」「不在列表里的账号」
各算两遍，合计比 Mac 多（2026-12-04 维护者报的）。去重（`Pages.listedElsewhere`）：`removed` 的一项带 `aid`、任何一台电脑放上来的同一个工具、同一个 `aid` 的账号那一行
（去重以前的）用过它的设备里有放它的那台电脑（`me`）时不加：删掉以前同步上去过，那一行里已经有它在那台电脑上的用量。没有 `aid`、那一行没带按设备的（账号太多、少放了）
时认不出，照加，可能重复；删掉以后那台电脑还在用（不经 cca 登录）、又没再同步上去的那部分，别的电脑列着的那一行里还是删掉以前的那一份（标着很久没同步），手机上少算。
`others` 的一份（别的设备 `k` 的）：别的电脑列着这个账号、那一行的设备里有 `k` 或者那一行没带按设备的时不加（经 Team 同步来的，列着它的那一行里都有）；同一个账号在
同一台设备上的只算一次（先认那台设备自己放的 `cost`，再认先配对的电脑放的 `others`：几台电脑都删掉了它时各放一份）；`k` 是配对着的电脑、它把这个工具不在列表里的账号
并成了一项（没有 `aid`）时不加（认不出，当作在那一项里了）。按天的合计柱子照最晚结束的那一份的日子把各个账号的加到一起（几台电脑的时区不一样也对得上，`CostChart.sumDays`）。出口检测、那台电脑报的问题这些在手机上怎么说见 ios.md「App」（`AccountMood`、`Advice`、`NetSection`）。

## 一台设备 100 个会话（3.7.10）

2026-11-27 维护者要的（「远程会话列表支持拖拽重排序, 并支持同时至多100个会话的展示」）：一台设备同时最多 100 个可以接入的会话，
两个 App 的会话列表都能拖着排先后。

- 服务器（级别 3，team.md「服务器要更新」）：一台设备同时 101 个可以接入的会话（`Limits` 的 `sessions_dev`：100 个远程会话加上启动器；以前 8 个）、
  手里 128 张没用掉的票据（`tickets_dev`，以前 16 张：100 个会话一起重连，各要一张）；限流攒得下的放宽了：按 IP 240 个（`IP_RATE`，以前 120）、
  按设备 150 个（`FP_RATE`，以前 30），每秒涨的不变（2 个、0.5 个）；数据端口同时 1024 个连接（`RELAY_CONN`，以前 256）、同一个 IP 400 个
  （`RELAY_CONN_IP`，以前 32）；起来时把打开文件数的软上限提到硬上限（最多 65536，`cli.rs` 的 `raise_nofile`：有的容器给的软上限只有 1024）。
  旧服务器上超出的会话登记不上（429 `sessions`）：照旧在这台机器上运行、在这台机器上接得上，宿主那头隔一阵再试
- 宿主那头的转接（`link.rs`）：断了重连前等的时间乘上 0.5～1.5 之间的一个随机数（`jitter`）：服务器重启、网络断了一下以后，一台机器上的很多会话错开着连回去，
  不一起撞上限流、再一起退避
- 启动器：这台机器走这台服务器的会话到 `sessions_max` 个就不起（`busy`）：同步配置时记下的服务器级别到 3 是 100 个，不到、没问到过是 7 个（launch.md「启动器」）
- Mac App：同时接着的终端最多 `remoteTerminalLimit`（100）个（上面「界面 App」）。一台机器的会话能拖着排（`RemoteSessionsPage` 的 `MovableSessionLine`：
  拖到同一台机器的另一个会话上，往下拖排在它后面、往上拖排在它前面；右键「上移」「下移」）。先后记在 App 的设置里（`remote.order`：会话编号的 JSON 数组，
  `RemoteOrder`）：记着的照记着的先后，没记着的（新起的）照 cca 给的先后接在后面；刚排过的那一组写在最前面，最多记 400 个，多了从最后去掉
  （早就结束了的会话）。不进 `~/.cca`，演示模式不写
- iPhone：会话列表右上角「排序」（ios.md「App」），同一个排法（CcaRemoteKit 的 `SessionOrder`，记在 UserDefaults 的 `sessionOrder`）
- 测试：`cli/src/server` 的单元测试（默认的上限、限流的桶；会话、票据的上限照改小的 `Limits` 测）、`link.rs` 的 `waits_are_spread_out`；`tests/team.rs`、
  回归里「服务器要更新」那一条（级别 3、原因的字）；`tests/remote_launch.rs` 的 `what_changed_on_the_host`（级别 2 时第 8 个会话是 `busy`、级别 3 照起）；
  `macos/Tests/ContractTests/RemoteOrderTests.swift`（排法、拖、上移下移、写进设置、演示模式不写）；`ios/Tests/KitTests` 的 `SessionOrder`；
  页顶那一排里拖着换位置：`RemoteTests.swift` 的「切换」那一段（`moveRemoteTerminal`：挪过去、显示的照旧、落回原处和拖出头不动、⇧⌘] 照新的先后；
  `stepRemoteTerminal` 左移右移、到头不动）。拖的手势本身在截图模式的临时副本里用合成的鼠标事件走过一遍（`window.sendEvent` 按下、十几次拖、松开；
  2026-12-03）：拖过第三格的中线落到它后面、只拖一小段不动、从最后拖到最前、点一下是换过去、从 × 上开始拖是挪不是关、点 × 是关，拖到一半的截图里
  别的格子让开了
- 没验证的：真的服务器上一台设备真开 100 个会话、服务器重启以后它们一起重连（宿主那头错开了；接着它们的终端各自照 `RETRY_GAP` 重试、一次两个请求，
  按设备的限流可能要多等几轮）；Mac App 里拖的手势只在契约测试里走过（调的是同一个 `dropRemoteSession`），没人拖过；iPhone 的「排序」在模拟器的截图里看过，真机上没拖过；
  页顶那一排的拖动只用合成的鼠标事件走过（上面），没人用真的鼠标、触控板拖过；iPad 分栏里拖标题栏对调两格只编译过，模拟器、真机上都没拖过

## 测试

远程启动的（`tests/remote_launch.rs`：手机和电脑，`remote_host.rs` 的 `headless_sessions`、`ios_kit.rs` 的启动那两处、回归 11b3c）见 launch.md「测试」。

- `tests/team_relay.rs`（回归的 unit 一节）：每个 Team 各用各的中转。两个 Team 各有一台真的服务器（都开着中转）、两台都在这两个 Team 里的设备、
  box 上几个会话（两个 Team 各给的账号的、这台设备自己的账号的）：`remote-hubs` 标着家是先加入的那个 Team 的那一台；没说在哪台上配对时在家里
  那一台上配，经它看得到走它的会话（自己的账号走家），在另一台上再配一次才看得到另一个 Team 给的（同两台设备各记各的、各有一把密钥）；
  接入一个 Team 的会话时另一台的转发器上一个字节都不经过；输入配对码的那一头自己找得到是哪台；取消配对告诉的是记着它的那一台。
  `terminal`：bash 这一层的 `--team`，没说在哪台上时问之前说记在哪台上、要在别的上面配怎么写。`pairing_on_a_team_server_without_relay`：Team 的服务器没开中转时说清楚要谁做什么
- 会话共享：`tests/remote_share.rs`（回归的 unit 一节）：`with_a_teammate`（没配对过也接得进这一个会话；只看的打不了字、改不了大小，换成能操作的才打得了字，照样改不了名、结束不了；停止共享马上断开，会话结束都没了；没共享给的那台看不到，配对表一直是空的）、
  `a_link_for_an_outsider`（没加入 Team 的机器打开链接：只有这一个会话、只能看、说明里没有账号和文件夹；打开过的、收回了的、写坏了的都不行；把里面的码当配对码输也不行：不配，链接跟着作废）、`a_link_opened_by_the_book`（照文档另写的一头打开链接，两边算出同一把密钥；只从配对码算出来的那一把接不进来；没带 `x` 的不配）、
  `the_other_side_breaks_the_rules`（照文档另写的对方硬发 `INPUT`、`END`、`RENAME`、`IMAGE`…一概不转；表里把链接的改成能操作也没用；会话里的程序写的标题、通知、剪贴板、查询，链接那头一样都收不到，Team 里的只有标题和通知）、
  `two_seats_for_a_link_and_a_stuck_host`（一个链接接着 2 处、再来的不行，Team 里的照样接得进来；管着的转接进程停住时改了表，那两处自己断开）、`a_link_from_a_hostile_host`（反过来：链接后面是一台不守规矩的机器，写来的剪贴板、标题、通知、打印、查询都到不了这个终端，说明里写成能操作的也只看，敲的键不给它）、
  `teammates_prove_who_they_are`（知道盐和随机数、没有那台设备的密钥的接不进来）、`time_runs_out`（两头各自到点就断）、`servers_that_cannot`（旧服务器、旧宿主说清楚要做什么，不留下配对）、`terminal`、`in_the_app`（bash 这一层：同意、用法、事件）、`from_a_phone`（远程管理的四样）；
  手机那一头在 `tests/kit/phone.rs` 的 `a_phone_opens_a_shared_session`、`a_phone_shares_a_session`，真的 App 打开链接的是 `ios_kit` 的 `a_shared_session_in_the_simulator`（iPhone）、`android_kit` 的 `a_shared_session_in_the_emulator`；服务端的 `cli/src/server/remote/tests.rs`；`cargo test` 的 `remote::member`（固定的数、只有那台设备接得进来）、`remote::crypto` 的共享链接的密钥（和 `kit::spec` 的 `a_links_secret`、两份 KitTests 同一组固定的数）、`remote::link` 的名额、`remote::pair` 的 `share_links_round_trip`、`remote::ops` 的 `share_asks`、`share_answers`；
  Mac App 的 `RemoteShareTests.swift`（文档的解码、弹层的规矩、说法），iPhone 的 `KitTests`、Android 的 `ShareTest`
- `tests/acme.rs` + `tests/kit/acmefake.rs`（回归的 unit 一节）：证书助手对着假的证书机构——它不是随便回几句的桩，照 ACME 的规范核对
  每个请求（拿 openssl 验 JWS 的签名、nonce 只能用一次、开账户用 jwk 之后用 kid、单子上的地址和证书种类、http-01 真的来取文件、
  证书请求里的地址和单子上的一样而且没有 Common Name）。看：给 IP 要的是 shortlived、nonce 不对自己再发、文件和权限、没到时候不重复要、
  续的时候账户和证书私钥不换、验证没过 / 连不上 / 没有那一种证书时说清楚而且不留下半截的证书；`--webroot`（80 端口上另有一个
  网站服务——测试里是 `kit::httpd` 照目录给文件的那一个——验证的文件由它给出去，验完目录是空的，那个网站原来的文件不动）
- `tests/web_relay.rs`（回归的 unit 一节；单独跑之前先 `cargo build --release`）：网页端。服务器这一头（扮演手机的是
  测试里照文档写的 `Guest`、`WsSock`）：`guest_pairing_and_what_a_guest_may_do`（访客拿配对码配对、带错公钥 / 错签名 / 不知道配对码的
  进不来、访客能发和不能发的请求、重启以后还在、取消最后一个配对就删掉）、`the_sponsor_is_revoked`（领它进来的设备撤销了跟着没有）；
  `attach_over_websocket`、`many_websockets`（WebSocket 进中转：大块的、切成碎帧的、几帧并发的一个字节不丢，没加掩码的、文本的帧断开，
  不是自己那一页发起的不让进，同一个地址有上限）；`page_files`（页面的文件：内容安全策略、压缩、304、目录里别的东西不给）；
  `the_web_side_is_switched_off`（关掉网页端以后记下的访客一律不认、记录留着）、`off`（没开网页端的服务器和以前一样）。
  `the_certificate_arrives_later`：网页端的证书启动时还没有，服务照样起来、给设备的那个端口照常，网页端那个端口握不了手；证书文件出现以后
  不重启就用上。`terminal`、`in_the_app`：`cca remote pair --web` 在终端里、在 App 的提问会话里；`no_web`：服务器没开网页端时说清楚、
  不留下配对码。`the_real_page`、`the_team_name`：真的那一页服务器发得出来（正好那 12 个文件）、xterm.js 和说明里记的校验和一样、
  页面不引别处的东西、没有内联脚本，`--web-name-file` 的名字进标题和 manifest；`--web-url` 的各种写法怎么规整、名字不合格时照旧叫 cca
  在服务端自己的单元测试里（`cli/src/server/web.rs` 的 `the_web_url_is_written_the_way_browsers_say_it`、`the_team_name`）。
  **有 Node 22 以上才跑的**（没有就跳过，回归不要求装）：`the_same_numbers`、`handshake_and_records`、`signature`（`core.js` 和 `kit::spec`
  算出同样的数、互相握得上手、签的请求 `ssh-keygen` 认）、`pair_list_attach_type`、`a_pairing_that_fails_is_closed_on_the_server`、
  `view_only_unpair_and_no_session`（`tests/web_client.mjs`：`core.js` 在 Node 里对着真的服务器和真的 cca 会话配对、列会话、接入、敲键、
  两万行输出一行不丢、连接掐断以后自己接上、只让看、取消配对；它签的每个请求真的服务器都在验）。**还要有 Chrome 才跑的**：
  `the_page_in_a_browser`（`tests/web_page.mjs`：真的页面在无界面的 Chrome 里，iPhone 的屏幕大小和触摸，从输入配对码走到会话结束，
  控制台里不许有报错——内容安全策略拦下的也算）
- `cd cli && cargo run --profile kit -p cca-tests --bin cca-test -- web-demo [--port 端口] [-- 会话里跑的命令…]`（`tests/tool/web_demo.rs`；
  先 `cargo build --release`）：在本机把网页端跑起来自己看（真的服务器开在 `http://localhost`、一台临时的
  “电脑”、一个会话、一个配对码），在这台 Mac 的浏览器里打开。手机上试不了这个（手机要 HTTPS 和信得过的证书）
- 手机上的账号：`tests/web_relay.rs` 的 `app_guest_sees_accounts`（box 上真的辅助程序 `remote-status` 放，照文档写的访客 `relay_list` 带 `have` 取、
  拿配对的密钥解开：名字是别名、没有邮箱，账号摘要和会话的说明里的一样；没变的回 `same`、也不再放；额度用完了马上推、恢复的那一条服务器到点推、
  同一轮不再推；服务器、推送服务、box 记着的都没有明文；不让接入了盖掉）、`tests/ios_kit.rs` 的 `accounts_reach_the_phone`（同一条路，手机那一头是
  CcaRemoteKit：列会话时带回账号（另有出口检测、是哪个 Team 给的、box 的开关、这台手机能不能操作、box 报的问题）、通知解开、字照手机的时区写，登记推送时不带 usage 就不推）；`cargo test` 的 `remote::status`（算不算用完、
  Antigravity 看用得最少的那组、给手机的内容（`health_why_and_team_for_the_phone`：出口检测只给结论、`can_why` 只给 app 和 cli、报的问题只给原因码，少放账号时照样带着；
  `usage_asked_elsewhere`：别的设备查到的额度带着 `by`，那台电脑上没登录的带 `usage_sync`；
  `team_and_host`：`orphan` 带 `hit_tokens`、按模型的，`brief` 时照样带着、没有按模型的；`removed_for_the_phone`：一个账号一项的 `aid` 和手机算的一样、没有邮箱，没有盐、
  认得出的太多、没有 `each` 时一个工具一项；`removed_others_for_the_phone`：`cost` 只放这台电脑的、只有别的设备用过的没有 `cost`、`others` 的编号照 `dev_tag`、
  Brief 时不放、并成一项时只有这台的；`removed_aid_by_team`：经 Team 同步过的账号的 `aid` 用那个 Team 的盐，几个配对给的一样，没经 Team 的、认不出的 Team 用这个配对的盐；`api_rows_carry_the_aid`：第三方 API 账号那一行照第一个 Team 的盐算 `aid`、不看配对的盐，`removed` 照 `who` 算，关了设备统计不带；`actual_models_for_the_phone`：Gemini 账号那一行和那台电脑的 `act`，最多 `ACT_ROWS` 行、多的只说还有几种，没有记录的、旧版的不写，太长时和每周用量一起去掉）、一轮一轮和到点再推的、通知的字）和服务端的 `account_status`、`usage_notes`（`cli/src/server/remote/tests.rs`）；
  手机那一头读 `removed`、几份加在一起（`AccountCost.combined`）在 `ios/Tests/KitTests` 和 `tests/ios_kit.rs` 的 `against_the_spec`（`sdoc` 里那几项：不像的 `aid` 当没有、
  没有工具的不要；`others` 坏的、编号重复的不要，没有 `aid` 的不认 `others`，`cost`、`others` 都没有的不要；一台电脑只认一份的 `HostCost.perMachine`：
  同一个 `me` 只取头一份有它的、没给 `me` 的一份算一台、没有折合金额的不要；实际模型的 `act`：Gemini 账号的那一份、整机里无法识别账号的那一份，结论码不像样的、没有实际模型的、重复的行不要，认不出的结论照不一致说、认不出的来源原样留着，没写来源的算命令行，一行都认不出的当没有）。手机上的去重（`Pages.removedShares`）没有单元测试，
  照演示数据（工作室的 Mac mini 上删掉的那个账号带着 office-imac 的那一份）截图看
- 通知：`pair_list_attach` 里会话中的程序（`cca-test fake-client` 的 `run`）运行 `remote-notify`，别的机器上接着的那一端收到 OSC 777，启动它的终端上没有；
  会话外面调是 65、没有字是 64。`cargo test` 的 `remote::attach::note_tests`：序列的写法、别人写的字怎么清理、不拆开一个字、限流。App 里弹出来、点通知回到终端
  没有自动的测试（要通知的权限和真人点）
- cca 自己带的钩子：`tests/remote_relay.rs` 的 `cca_hooks_reach_the_other_machine`（会话里的程序照 Claude Code 的样子把钩子的输入写进 stdin 调
  `remote-hook`：`cca-test fake-client` 的 `runin`；laptop 上接着的那一端收到做完了、要你确认、在等你，后台任务还在跑的不推，照个人钩子的写法调的
  `remote-notify` 那一条不重复；带着 `CLAUDE_CODE_ENTRYPOINT=cli` 时这台 Mac 上的假 osascript 也记下弹了（不是 macOS 时一个都不弹），会话外面调的不推、照弹；
  服务器看不到通知里的字）；`cargo test` 的 `remote::hook`：文字的规则、`matchers`、`users_own_popups`（认用户自己会弹的钩子）；回归 3e：开关开着、
  `CCA_REMOTE=1` 时启动参数里多了这三个钩子（`cca-test fx notifyless` 认出、去掉以后和没开时一样），`CCA_REMOTE=0` 时没有（这几条拿 popup 关着的那一次做底；
  popup 开着时远程会话没开也带，`fx hookless` 也先去掉它们）；这一节最后照 Claude Code 给钩子的输入直接调 `cca _remote-hook`：做完了、要你确认、在等你各弹一次
  （字、副标题、声音），后台任务还在跑的、打印模式、popup 是 false 的不弹，用户自己的钩子（共享的 settings.json、项目的 settings.local.json）已经会弹的那一种不弹
- 会话的内容简介：`tests/remote_relay.rs` 的 `pair_list_attach`（假客户端的 `title` 写 OSC 0：这台机器上马上列出来、laptop 上等到它、服务器看不到；
  换回「Claude Code」就没有了）、`codex_notes_reach_the_other_machine`（生成标题那一次的、会话库里主会话的 `name`，旧版的库没有这一列也查得到
  `source`，子代理的不算；Codex 的会话不看终端标题）、`agy_topics_reach_the_other_machine`（宿主里调 cca 的状态栏命令：标题变了才说，这一次没给标题的不算变了，Antigravity 的会话不看终端标题，服务器看不到）、`the_other_implementation_and_what_the_host_enforces`（接入方发的 `TOPIC_REQ` 不转；接上时收到空的 `TOPIC`、只一次，标题变了马上收到，只看的也收到）、
  `agy_topics_reach_the_other_machine` 里另写的接入方（Antigravity 的标题变了、改名、`/new` 清掉都马上收到，没变的不再说）；
  `tests/ios_kit.rs` 的 `pair_list_attach_type`（手机接着时接上就说没有、标题变了马上说，`ccaguest` 的 `topic`；手机列出来有）和对照数据（`dir` 的 `topic`：换行、几个空白并成一个，看不见的字符去掉，80 个字），
  `tests/web_relay.rs` 的 `the_same_numbers`（网页端的 `dirOpen` 同样整理）；Mac App 的契约测试（解码、页顶那一排的名字和说明）
- 会话的别名、贴图片：`tests/remote_relay.rs` 的 `renames_and_images_from_the_other_machine`（laptop 经服务器改名、不用 HELLO，stdout 是清理过的；box 上去掉；没有这个会话 65；
  照文档另写的接入方看到说明里的 `rename`、`image`，贴图片拆成几帧、宿主存好把路径敲给程序，开着括号粘贴时带标记；不是图片、太大、偏移不对的不贴、说原因；
  只让看的说明里没有这两项、硬发了也不转；会话结束删掉贴来的图片）；`tests/ios_kit.rs` 的 `against_the_spec`（`dir` 的 `alias`：清理、40 个字，只让看的写了 `rename`、`image` 也不算）、
  `a_phone_renames_and_pastes`（ccaguest 改名、去掉，box 马上照它、手机等再报一次说明；贴图片；不是图片的这一头不送；只让看的）；`tests/web_relay.rs` 的 `the_same_numbers`（`alias`）；
  回归 3e（`cca remote rename`：列表、`--json`、清理、`result` 事件、去掉、65；hello 的 `remote_rename`、`remote_image`）；单元：`local.rs` 的 `images_by_their_first_bytes`、`images_in_frames`，
  `keys.rs` 的 `images_from_the_app`、`dropped_image_files`，`far.rs` 的 `dir_doc` 那几条；Mac App 的契约测试（`RemoteTests.swift`：命令、解码、贴图片写的文件和那一句、名字）；
  iOS：`ios/Tests/KitTests`（`RenameResult`、`ImagePaste`、帧的常量）。没有自动测的：Ctrl+V 读剪贴板（osascript、wl-paste、xclip）、真的三种工具收到贴进来的路径当成图片、
  Mac App 和 iPhone 上真的点「粘贴」、拖图片进终端
- Codex、Antigravity 的通知：`tests/remote_relay.rs` 的 `codex_notes_reach_the_other_machine`（宿主当它是 codex 的会话：`cca-test fake-client`
  的 `osc` 写 OSC 9，laptop 上收到推出去的那一条、收不到原来的序列；这台 Mac 上的假 osascript（`kit::fleet` 的 `OSASCRIPT`：suite 里的设备都有，
  不弹真的）记下弹了，弹着时不给启动它的终端；`remote-hook --codex` 推「Codex 做完了」，生成标题的那一个（没有 `thread-id`、回复只有 title）、会话库里是派出去的子代理的（有 sqlite3 时在这台
  设备的 `~/.codex/state_5.sqlite` 里建一张 `threads`）不推；`Agent turn complete` 不推；popup 是 false 时、不是 macOS 时（linux.sh 的宿主机：不弹）序列照给
  启动它的终端；服务器看不到通知里的字；假客户端没报过状态：像旧版本，当场推）、`codex_waits_are_told_when_codex_stops`（假客户端的 `state` 照
  Codex 0.172.0 写 OSC 7501，几个一次写出去，`note` 把通知和状态同一帧写出去；`CCA_CODEX_NOTE_WAIT=2`：马上确认的（blocked 又 working，同一次写的）、
  问了以后有人打过字的（每一句命令都是在启动它的终端里打的字）不推，没人理的 blocked 满 2 秒推、弹，批准计划、异步的提问和 done 同一帧来的满 2 秒推，
  一轮做完了还停在等你决定上时 notify 推来的「做完了」不推也不弹、只推压着的那一条（两种先后：`note done … ;; run 钩子` 那一帧先到，
  `osc Question: … ;; spawn 钩子 ;; sleep 0.2 ;; state done` notify 先到；假客户端一行里 `;;` 隔开的几句照先后做，中间不算打字），没压着什么的
  「做完了」照推、照弹，
  popup 是 false 时到点了序列才插给启动它的终端；7501 照给启动它的终端）；
  `cargo test` 的 `remote::hook`（`codex_turns`、`codex_side_turns`、`codex_waits`、`agy_notes`）、`remote::host::codex_wait`（压着的规矩：几种场景，
  随机的时间线和一格格算的模型对照，做完了咽不咽）、`remote::vt` 的 `notification_text`、`program_state`、`agy` 的 `turns`、`ended_sessions_are_not_told`、`codex` 的 `interactive_codex`；回归 10f（假 codex：`$T/codex_notify` 一轮做完了起 notify、
  `$T/codex_osc` 往终端里写 OSC 9、`$T/codex_nocfg` 不认那几个 -c；交互的才加、用户自己的 notify 经 --then 接着起、popup 是 false、放进宿主时的
  tui.* 和宿主弹了就不给启动它的终端（`cx_pty`：真终端里、`CCA_REMOTE=1`）、探测不认时不加）和 10f2（假 agy：`$T/agy_states` 一行画一次
  状态栏（「状态 [ask] [task] [sub] [queued]」）、`$T/agy_title` 是会话的标题；`CCA_AGY_NOTE_WAIT=0` 当场推：在等你、做完了各弹一次，`agy-turns` 的
  一行 JSON、权限和清理，popup 是 false 时不弹；`CCA_AGY_NOTE_WAIT=1` 等一秒，会话开着（`$T/hold_after`：假 agy 画完状态栏不退出）：又干活了、
  后台有事、确认框很快没了都不推，一轮只弹最后停下的那一次，等到时候还在等你确认的推「在等你」，等着推的进程都退出了；假 agy 画完就退出的
  （到点时会话已经结束了）排是排上了，做完了、在等你都不弹；`turn_step`、旧的一行、`still_due`、到点时推不推（`ended_sessions_are_not_told`）在
  `cli/src/cmd/agy.rs` 的单元测试里，照登记看会话结束了没有在 `session.rs` 的 `a_cli_run_is_over_without_its_mark_or_its_process`）。沙箱里的
  `osascript` 是假的（`tests/setup.sh`：记进 `$T/osascript.log`）。套着另起的会话：`tests/remote_relay.rs` 的
  `nested_runs_are_not_the_outer_session`（真的宿主里，假客户端的 `run` 起一个 sh 脚本当另起的那次 cca：登记自己、起状态栏的命令、删掉登记；
  它的「做完了」不到接着外面那个会话的机器、外面那个会话的内容简介不变，做完就退出了的这台 Mac 上也不弹、还开着的弹，里面调
  `remote-notify` 是 65；外面那个会话自己的前后两次都照推照弹，第二次时宿主直接起的那个进程自己也登记了：远程启动的会话那样）、`remote::manage` 的 `nested_runs_are_not_in_the_outer_host`（`host_in`：放进宿主的、隔着一层 sh 的、远程启动的、
  套在这两种里另起的、另起的那一次自己放进了宿主的）、`session.rs` 的 `a_live_cli_run_is_found_under_any_tool`
- `tests/remote_relay.rs`（回归的 unit 一节；单独跑之前先 `cargo build --release`）：真的 Team 的服务器进程（开着中转）、每台设备一个临时 HOME 和
  登记在这个 Team 里的密钥（`team_enroll`）、会话在真的伪终端上。前五条（`pairing` 到 `pairings_survive_a_restart`）两头都照文档自己说话（配对的各种先后和拒绝、票据只能用一次、认证码不对的不算用掉、
  对接后大块的一个字节不丢、宿主说完就关时最后几个字节也到、宿主不来接时接入方等到 `nohost`、取消配对 / 撤销设备后正接着的被断开、
  重启后配对还在；嵌套几万层的 JSON、不是 JSON、只发 PING 不收 PONG 都只断开那一条，中转照常；控制连接断了会话留着、重连以后说明还在）；
  各种上限（同时开着的配对、配对的机器数、没用掉的票据、会话数、接入数，用过的时间一天记一次、180 天没用过的配对删掉）在服务端自己的
  单元测试里（`cargo test`，`cli/src/server/remote/tests.rs`：不经网络，时间由用例给）；`pair_list_attach` 起的六条两台设备都是真的辅助程序（配对 → 列表 → 接入 → 两边打字 → 断开 → 再接入 → 会话结束的退出码；
  设备和数据端口之间隔着一个记下所有字节的转发器：终端里的字、按键、账号名、文件夹、密钥一个都没有明文，发给服务器的请求里没有配对码和 P；
  `allow view / none / control` 当场生效；取消配对；这台机器上的会话不问服务器、服务器停了照常）；另一头换成 `kit::spec`（照文档独立实现的）
  再走一遍，并且不守规矩：只让看时照发按键、报很小的窗口、改窗口大小，改一个字节、拿错的密钥握手，宿主那头都不认；到接入方的只有输出和
  “会话结束了”（没有宿主的欢迎帧、状态：里面的邮箱、路径、进程号一个都不出现）；转接进程被 `kill -9`：正接着的断开、它的子进程自己走、
  宿主再起一个以后接入端自己接回来（断着的时候那边的输出在回放里，断着的时候敲的键没有送过去）；服务器重启（用回原来的端口）以后
  两头各自连回来、接入端自己接上，等的时候先关掉会话打开的模式、断开的键照样管用，断着的时候会话结束了就试一阵说没接上（68）；
  改成只看以后自己接回来并且说一句、不让了以后试一阵说没接上（这两处用 `CCA_REMOTE_RETRY` 把等的时间调短）；手机全屏（RESIZE 的 `FILL`）照它的整个窗口排、只看的说了不算（`a_phone_takes_the_size_when_it_attaches`）；程序改了大小就问终端（假客户端的 `asks`）时，主的那个终端的回答不算打字、会话照旧照手机排，回答的是这边的终端、是别的机器上的接入方都一样（`terminal_answers_are_not_typing`）；别的机器上结束一个会话
  （`ends_from_the_other_machine`：终端里起的会话说明里有 `end`、列表里 `can_end`，`remote-end --show` 那一行写着在哪台机器上，结束了才回来、里面的程序是被 SIGHUP 结束的，只让看的 67、没有的 65；没说 HELLO 就发的、只看的硬发的 `END` 都不转、会话照常：`the_other_implementation_and_what_the_host_enforces`，远程启动的会话见 `tests/remote_launch.rs`）。等某个状态时一圈圈问服务器的地方两次之间隔一秒（`far()`）：
  服务器给每台设备的请求限了流，问光了之后那台设备的请求会被拒（取消配对那一句就说不到）
  转发器（`kit::relay` 的 `Sniffer`）是测试进程里的线程；夹具都在 `tests/kit/relay.rs`，网页端的测试也用它
- `cargo test`：`remote::crypto`（和照文档独立实现的那一份算出来的向量逐字节一样——向量是固定的数据，没有重新生成的命令，改了格式连同 `tests/kit/spec.rs` 和它的对照数据一起换；记录的往返、改一个字节 / 重放 /
  跳号都断开；握手要同一把密钥、同一个会话、同一对机器）、`remote::relay`（真的 TCP 上握手和通道）、`remote::peers`、`remote::far`、`py::hash` 的 PBKDF2
- 界面 App 用的那一半：`tests/remote_relay.rs` 的 `pairing_errors`、`terminal`、`in_the_app`（真的 `cca`：终端里配对；`in_the_app` 用 `kit::gui_session` 扮演 App——
  同意当场问、答否不出配对码、配对码那一页上取消以后辅助程序停下而且那个配对码马上作废、两头各在自己的提问会话里配好、
  `allow` / `unpair` 的结果事件）、`pair_list_attach`、`local_sessions_never_touch_the_network` 里 `remote list --json` 的内容（别的机器上的会话、只让看、不在线、对方取消了配对、
  没问到服务器的原因）。regress.sh：3e 会话开着时的 `cca remote list --json` 和 `hello.remote`；10h 的 `contract-tests --terminal-smoke`
  （App 真正的伪终端代码 `ProcessTransport.startTerminal` 对真的 `cca remote attach`：会话是直接起在宿主里的小脚本，接上先看到之前的输出，
  App 敲的字会话收到，断开后接入端退出码 0、会话还在）。这几份真实输出交给 `macos/test.sh` 解码
- `macos/test.sh`（`RemoteTests.swift`）：命令的样子、列表的解码和容错（缺的字段往保守的方向取）、只显示的页面不能提交、旧版 cca 没有这一页、
  没有 `hello.remote_end` 的 cca 不给「结束」（别的机器上的会话也不给）
  （运行中换成旧版：回总览、开着的终端断开）；「远程会话」页什么时候查、查不成时留着上次的；接入（量好大小才起进程、视图接上来之前的
  输出先攒着、按键和改大小、换页不断开、主窗口关了 / 退出 App 都断开、只让看的带 `-r`、列表只在进程真的退出时查一次；同时接着几个：再接入别的原来的留着、
  已经接着的换过去不再接、结束了的和换接法的原地换新、切换和转着换、关掉一个换到旁边的、开满了不接）；
  标题的过滤；`PtyProcess` 在真的伪终端上（标准输入输出错误都是终端、给的窗口大小、改大小、退出码、断开是 SIGTERM 再 SIGKILL、
  三兆输出一个字节不丢）
- `bash macos/build.sh`：重编 SwiftTerm 时跑 `macos/tools/swiftterm-check`（图形协议的各种入口都没有回话、临时文件没被删、之后终端照常）。
  界面上只在用户看着终端时才写剪贴板、链接只开 http / https、选中即复制、右键粘贴、程序要鼠标时 Option 拖着选、⇧⏎ 换行、按 ⌃C 关掉终端这几条没有自动的测试（要窗口、焦点和
  鼠标；契约测试只查 `RemoteTerminal.canPaste`，⌃C 只查 `ctrlCCloses`、`quitByCtrlC` 和退出码 70 时关不关；⇧⏎ 2026-11-29 在仓库外把 `SizedTerminalView` 和编好的 SwiftTerm 编在一起核对过：传统的写法、kitty、
  小键盘的 Enter、别的修饰键、拼字、焦点不在终端上，经 `NSApp.sendEvent` 和事件队列都对；接着键盘在真的 App 里按的没试），改 `TerminalSurface` 时自己试
- 触控板上下滑（上面「Mac 上用触控板滚动」）：`macos/test.sh` 的 `TrackpadTests.swift` 测 `TrackpadSwipe`（几个阶段、什么时候算停下、晚来的惯性、按住、惯性不报了）
  和 `LocalFill`（缺哪一边、多翻半屏、到头）。端到端在调试版里（`ScrollCheck.swift`，命令在 `macos/README.md`「测试」）：本机的伪终端上起假的客户端，接上真的
  `RemoteTerminal`、`TerminalSurface`，照触控板的样子合成事件（每秒 120 个：放上去、拖、抬起、系统的惯性）交给 `trackpadScroll`：没有回滚时拉过头弹回 0；
  `scroll 200` 拖 12 行带惯性，翻的行数和那头一样、头一次不超过 3 格、一次最多 8 格、隔开 50 毫秒、用的是 SwiftTerm 画好的帧；`scroll 200 lag=80`（每一屏晚 80 毫秒
  才写出去，像隔着网络）拖 24 行带惯性，盖着的那一层一直跟着手指（手指带着走的几帧里没跟上的不到 5%）、停在惯性停下的那一行（`rest`），那头也翻到那儿；
  这两次手指带着走时画面都不往回退（`back` 不到 0.25 行）；
  `scroll +9 keys` 甩到顶停在 9、甩回最下面；`flood` 以后本地的回滚拖 30 行带惯性，最上面那一行正好往回翻了那么多，再甩回最下面、拉过头；
  `scroll 80 btw`、`scroll 80 pane lag=80`（像普通屏幕上的 /btw、评审的窗口）各拖 12 行带惯性，翻的是那一块、不是上面那两万行的回滚，停在哪、那头翻到哪和上面几项一样查，
  再在它上面转鼠标的滚轮三格、每格 3 行，那头正好再翻 9 行；别处的鼠标滚轮照旧交给
  SwiftTerm。结果在 `scroll.txt`（拖过的那几项后面带着 `Roll.metrics` 的统计），截图 `wheel-1`、`native-1` 是松手的那一刻，`-2` 是停稳以后。2026-12-05 全过（滚轮
  25 行 21 帧、一次最多 3 格、最短隔 0.050 秒；隔 80 毫秒的 34 行，跟着走的 360 帧里没跟上的 0 帧，改以前同一步 375 帧里 110 帧；本地的回滚 40 行让 SwiftTerm 画了 3 次）
- `tests/kit/term.rs` 的 `Term::start_app`（`tests/remote_host.rs` 用它）：照 App 的办法起接入端（`posix_spawn`、自己一个会话、标准输入是伪终端从的那头、没有控制终端），
  改窗口大小以后会话那头跟着变——`adopt_tty` 没了这一条就挂
- 看界面：`bash macos/build.sh --debug` 以后用截图模式的 `remote`、`remote-terminal`、`remote-terminal-view`、`remote-tabs-list`、`remote-tabs-many`、
  `remote-terminal-full`、`remote-terminal-full-ended` 场景和 `flow`（配对的三页）。全屏显示的规矩（能不能进、换终端、关掉、换页、主窗口关了）
  在契约测试里（`RemoteTests`）。真的终端交互（打字、鼠标、滚动）和全屏显示时窗口进出系统的全屏（`FullScreenWindow`：工具栏悬停才出来、
  绿灯退出）截图模式测不了，要人在调试版里试

- `cargo test`：`remote::vt`（查询和不是查询的各种序列；交出来的字节一个不多一个不少（各种分块）；去掉查询以后前后不会拼出新的序列、太长的绕不过去——这两组是审查时给出的攻击输入，别删；半路接进来的不收长序列的后半截；模式只记认识的、补和还原、kitty 的层数；什么进回放、回放整块丢）、`remote::keys`（断开的按键：一个字节的、kitty 的按下 / 松开 / 锁定键、modifyOtherKeys、分两次到的、粘贴的内容不算；Ctrl+C 退出只在 `ctrl_c_quits` 时、那几种写法都认、松开的 / Ctrl+Shift+C / Alt+C / 粘贴的不算）、`remote::pty`（真的 pty：客户端有控制终端和给的大小、原始模式还原、另开的终端不改共用的那一份）、`remote::local`（帧、说明、socket 的权限和状态；没回应的宿主照列、文件不删，没人听的才清）
- `tests/remote_host.rs`（回归的 unit 一节；单独跑：先 `cargo build --release`，再 `cd cli && cargo test --profile kit -p cca-tests --test suite -- remote_host`）：在真的伪终端上（`tests/kit/term.rs`）把辅助程序当黑盒跑。客户端是 `cca-test fake-client`（`tests/tool/fake_client.rs`，一行一条命令）。测：客户端的参数、环境（一个不多一个不少）、退出码原样，窗口大小跟着变；被信号杀掉、发给宿主的信号转过去；不在终端里时直接运行；终端很慢、客户端写了两兆多就退出时一行不丢；客户端关了终端还在跑时等它真的退出、不空转；关掉终端后会话还在、列表里看得到、接回去先看到回放、断开、按编号前缀再接入、会话结束时接入端的退出码；两个终端共用（大小取都画得下的、查询只给最近有输入的、只看的不能操作）；只看的终端按 Ctrl+C（0x03、kitty 的写法）退出码 70、会话接着运行，能操作的照常送给程序（`ctrl_c_quits_where_keys_do_not_reach`；重连那一阵的在 `remote_relay.rs` 服务器停了那一段，只看的换过去以后的也在那里）；全屏时照这一处排（`fullscreen_takes_the_whole_size`：App 写的那一句不送给会话、Ctrl-\ f、别处打了字照旧、这边再打字又照它、窗口变了跟着、只看的不算、走了照旧）；那组攻击输入端到端走一遍（主的逐字节一样，另一个终端和回放里没有拼出来的写剪贴板）、写剪贴板只给主的；后接入的补上模式、断开时还原；各种接不上的退出码、被强行结束的宿主留下的文件被清掉、被挂起（SIGSTOP）的宿主不被清掉；`remote-end`（没有会话 65、两个会话要说哪个 64、`--show` 只找不动、结束以后接着的各处拿到 129、不理 SIGHUP 的五秒后被强行结束 137、命令等到真的结束才回来）；每个用例跑两遍（子用例 `RemoteHost`、`DeepHome`）：平常的 `~/.cca`，和很深的 `CCA_HOME`（socket 用相对路径）。客户端的 pty 是行模式：它写的 `\r\n` 出来是 `\r\r\n`
- regress.sh 3e：`rs_pty` 在真的终端里（`script`）运行 `cca @alice --version`。开关没开、不在终端里、`CCA_REMOTE=0` 时没有会话目录（直接运行）；在宿主里时假 claude 记下的 `ARGS`、`ENV` 两行和直接运行时逐字一样；`$T/hold` 让会话开着时 `cca remote list` / `cca remote` 列得出来；`cca remote on|off`、不认识的子命令、`cca help`；`cca remote end`（终端里先说是哪个会话再问、答否不结束；界面 App 那样运行时发同意事件、别的会话的同意不算、带着同意重跑才结束，假 claude 是被 SIGHUP 结束的）和 `hello.remote_end`。第 12 节：直接起一个辅助程序的 `remote-host`（客户端是 `sleep`）开着时 `cca restore` 先停下（别在更早的节里跑 `cca restore`：它会挨个工具查账号）
- Linux：`tests/linux.sh`（宿主机模式）跑测试程序 `suite` 的 `remote_host`、`remote_relay` 两个模块（辅助程序、`cca-test`、`suite` 都是 musl 的那一份）；
  移成 Rust 以后这两个模块还没在 Linux 上实跑过。原来 Python 的那两份发 3.5.2-beta.2 时在 x86_64 的 Ubuntu 上实跑过：两份都过（照 App 的办法起接入端那一条在 Linux 上本来就有控制终端，`adopt_tty` 什么都不做）。
  那次查出一条用例只在 macOS 上成立：「只发 PING 不收 PONG 的控制连接被断开」原来只发 7.5 MB，Linux 回环上内核的缓冲区
  全收得下，服务器那头一点没攒、不会断——服务器的上限管的是它自己攒的那一份，用例要一直发到内核的缓冲区满了为止
