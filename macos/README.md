# cca.app（macOS 原生界面）

cca 的图形界面：总览（所有账号一眼看全：哪个在用、哪个额度已用完、哪个未登录）、Claude / ChatGPT（Codex）/ Gemini（Antigravity）账号、用量、节点分流，
打开每个账号自己的桌面 App、网页版或终端，检测出口，同步路由器。
它只是 cca 的前端：**只经 [PROTOCOL.md](PROTOCOL.md) 和 cca 打交道**（运行 `cca _gui hello|state|live`、`cca [codex|agy] usage|check … --json`、
`cca [codex] app KEY`、`cca [codex|agy] web KEY`、`cca codex reset KEY --json`、`cca router sync`、`cca update --check --json`、`cca update 版本号`、
`cca gui update --relaunch PID`），不读 `~/.cca` 里的文件、不解析中文输出、不在 Swift 里重算 cca 的规则。
添加账号、换 API key、删除账号、编辑账号表、配置路由器、配置本机 Clash 在 App 里问完（PROTOCOL 4.6 的提问会话）；登录还交给“终端”里的 cca（PROTOCOL 6 的终端交接）。

## 编译

只要 Command Line Tools（`xcode-select --install`），不要 Xcode：

```bash
bash macos/build.sh                      # universal（arm64 + x86_64），输出 macos/build/cca.app
bash macos/build.sh --arch native        # 只编本机架构（快）
bash macos/build.sh --debug              # -Onone -g，本机架构，带截图模式（见“看界面”）
bash macos/build.sh --version 2.9.0 --out /tmp/x/cca.app
```

- 版本号默认取 `../cca` 里的 `VERSION="…"`：App 的 `CFBundleShortVersionString` 必须和 cca 的版本一样，App 发现 `hello.cca_version` 不同就提示“更新并重新打开”。
- 步骤：`swiftc` 编 CcaKit + CcaApp（universal 时两个架构同时编，再 `lipo`）→ 画图标（`tools/make-icon/main.swift` + `Sources/CcaApp/LogoGlyph.swift`，
  `build/icon/AppIcon.icns` 有缓存，两个文件改了才重画）→ 写 Info.plist（bundle id `local.cca.app`，只有 zh-Hans 本地化，系统菜单也是中文）→ ad-hoc 签名（curl 下载的不带隔离标记，Gatekeeper 不拦；浏览器下载的会被拦）→ `codesign --verify --strict`
  → 运行 `cca.app/Contents/MacOS/cca --self-check`（解码一份编进去的样例，输出 `ok <版本>`；装了 Rosetta 时 x86_64 也自检）。
- stdout 只输出 .app 的路径，进度写 stderr。冷编译 universal 约 30 秒。

## 测试

```bash
bash macos/test.sh               # 手写的 Tests/Fixtures：通用不变量 + 针对这些数据的断言 + 各部件的单元测试（约 20 秒）
bash macos/test.sh 目录           # 真实的 cca 输出（tests/regress.sh 10g 生成）：只解码 + 通用不变量，缺的文件跳过
```

- `Tests/ContractTests/` 是不用测试框架的小程序（`main.swift` 是入口，其它文件按节分：Harness、Generic、FixtureAssertions、Doubles、
  ProtocolTests、UnitTests、ModelTests、OfficeTests、FeatureTests、TerminalTests、PollingTests、ClientUpdateTests、FlowTests、AccountListTests、DevicesTests、APIKeyTests、WeeklyUsageTests、UsageSyncTests、CostTests、TrackpadTests）：`check(名字, 条件)` 打印 PASS / FAIL，有失败就非 0 退出。只和 CcaKit 一起编（本机架构）。
- `test.sh` 还检查 CcaKit 没有 `import SwiftUI / AppKit`。临时文件都在 `macos/build/tmp`。
- 触控板上下滑的端到端只在调试版里（`ScrollCheck.swift`：终端自己的回滚、收滚轮的、收方向键的、普通屏幕上像 /btw 和评审窗口那样自己滚的一块，docs/dev/remote.md「Mac 上用触控板滚动」）：先 `cd cli && cargo build --profile kit -p cca-tests`（假的客户端），再
  `CCA_GUI_FIXTURES="$PWD/macos/Tests/Fixtures" CCA_GUI_SCROLL_CHECK=/tmp/scroll CCA_GUI_SCROLL_CLIENT="$PWD/cli/target/kit/cca-test" macos/build/cca.app/Contents/MacOS/cca`，
  约 30 秒，结果在 `scroll.txt`（`ok` / `FAIL` 一项一行，都过了退出码 0），截图要屏幕醒着。和截图模式一样只读演示数据，自己的窗口放在别的窗口后面
- 通用不变量（两种模式都跑）：每个文件都能解码、`version`/`kind` 对、槽位的端口 = 7900 + 槽位、空槽位是 REJECT、每个工具的账号键不重复、
  第三方 API 账号的 `api` 对象不带 key、`usage` 只给登录着的官方账号、`usage_weeks` 自洽（按时间排好、还没过完的最多一周且是最后一项、统计的是过完的那几周）、折合金额 `cost` 自洽（周期按时间排好、首尾相接、最多 13 项、`current` 只有最后一项，`days` 正好 30 天，每台设备的 `weeks_usd` / `days_usd` 和周期一一对应，数字不是负的，同步状态和扫描状态的值认识或者能降级显示）、`summary` 和槽位一致、事件逐行解析、consent 的 grant 是 `item:scope`……；
  再把每个文件改一改（加不认识的字段、整数和浮点数互换、不认识的枚举值、类型不对的字段）确认照样解码、不丢元素。
  另有防漂移检查：真实输出里每个枚举字段的值都必须在 App 已知的列表里（`Codes.swift` 的 `allKnown`）；cca 加了新值就先在这里报出来。
- 完整模式另外测：重跑流程（同意 → 带授权重跑 → 成功、不同意、同一个授权再次被要求、最多重跑 3 轮、终端交接、失败取最后一条 fail、
  不弹框时返回 needsConsent、usage 退出码 1 也收 JSON、Codex 没启用时不运行）、闸门、shellQuote（经 `/bin/sh` 还原）、子进程（自己的会话、
  打不开 /dev/tty、超时杀进程组、SIGTERM 后 SIGKILL、取消、2 MB 上限、宽松 UTF-8、后台进程不拖住；输出接文件的取消、超时都不杀）、
  假 cca 脚本走一遍 ProcessTransport（含 web 中途取消照样跑完）、「更新并重新打开」的两步、
  事件文件边写边读、环境变量、找 cca、FSEvents 过滤和合并、终端交接文件、AppModel 的各个流程。

## 演示模式（不运行 cca）

```bash
CCA_GUI_FIXTURES="$PWD/macos/Tests/Fixtures" macos/build/cca.app/Contents/MacOS/cca
```

App 从这个目录取固定的输出（`FixtureTransport`），绝不运行 cca、不开终端、不更新；选中的账号也只记在内存里。
夹具里的时间（`generated_at`、`checked_at`、`*_epoch`）平移到打开的这一刻（以 state.json 的 `generated_at` 为准），几点重置、几点回来永远像刚生成的一样；
契约测试读原样的文件。可以换文件看别的情况：

| 变量 | 默认 | 例子 |
|---|---|---|
| `CCA_GUI_FIXTURE_HELLO` | hello.json | hello_nocodex_notinstalled.json（安装引导） |
| `CCA_GUI_FIXTURE_STATE` | state.json | state_nocodex.json（账号表校验不过的横幅） |
| `CCA_GUI_FIXTURE_LIVE` | live_router.json（看本机时 live_local.json） | live_unreachable.json |
| `CCA_GUI_FIXTURE_APP` / `_WEB` | events_open.jsonl | events_fail.jsonl（失败说明）、events_terminal.jsonl（终端交接）、events_consent.jsonl（低纯度要同意）、events_exit_mismatch.jsonl（和出口对不上：同意的办法不止一种） |
| `CCA_GUI_FIXTURE_SYNC` | events_sync.jsonl（先要同意重载，同意后成功） | |

提问会话（添加账号、换 key、删除账号、账号浏览器的安装引导……）回放 `flow_<参数用 _ 连起来>.flow`（`FixtureTransport.startSession`）：每行一个 `ask`、`step`、`result`、`fail` 事件。

开发模式下 `cca gui` 用 `open --env CCA_GUI_CCA=<仓库里的 cca>` 打开 `macos/build/cca.app`，App 优先用这个 cca。

## 看界面（截图）

```bash
bash macos/build.sh --debug --out "$PWD/macos/build/debug/cca.app"
CCA_GUI_FIXTURES="$PWD/macos/Tests/Fixtures" CCA_GUI_SNAPSHOT=/tmp/shots macos/build/debug/cca.app/Contents/MacOS/cca
```

只有调试版（`-D DEBUG`，`Snapshot.swift`）有：演示模式下依次切到几个场景（claude、claude-loggedout、claude-api、routing、routing-relay（同一页下面的「代理中转」：窗口高一些，测过延迟、正在填优选 IP；窗口高不过屏幕，另截一张滚到底的 routing-relay-more；带着下面 agy 的两个变量截的是两个 Team 共用着节点的）、codex、agy（要带 `CCA_GUI_FIXTURE_HELLO=hello_agy.json CCA_GUI_FIXTURE_STATE=state_agy.json`；Gemini 的账号页有好几屏，一屏一屏地截：agy-more、agy-more2…，「模型检测」「实际模型」在里面）、empty、office、office-compact（紧凑的总览；截完改回卡片）、client-updates、stats（用量统计页）、cost / cost-wide / cost-day / cost-me / cost-device / cost-orphan-device（折合金额页：所有设备按周、宽窗口 1680×1000、按日、本机、另一台设备按日、只有认不出账号的用量的那台设备）、cost-sessions（「会话与评审」页的「用量」：按工具分组，展开第二个会话）、cost-sessions-usd（同一页按金额排；截完改回按时间）、review-map / review-map-guide（同一页的「评审导图」，顶上的「并行评审怎么用」收着、展开着；截完改回「用量」、没点过）、account-cost / account-cost-day / account-cost-me / account-cost-device / account-cost-empty / account-cost-codex（账号页的「折合金额」：按周、按日、本机、很久没同步上来的另一台设备、还没有记录、ChatGPT 账号）、account-browser / account-browser-chrome / account-browser-differs（账号页的「浏览器」一节：启用了独立浏览器、没启用（用着 Google Chrome）、和 Team 的配置不一样；各另截一张滚到底的 …-more）、browsers（共享与同步页的「浏览器」：所有账号的）、risk / safeguard / cemetery / cemetery-ultra / cemetery-source（账号风控页的「风险检测」「SafeGuard」「Claude 墓碑」，后面两个是只看 Ultra 的、夜景上指着一块碑，和按来源对比的；墓碑的几个往下一屏一屏另截 …-more、…-more2）、remote / remote-terminal / remote-terminal-view / remote-tabs-list / remote-tabs-many / remote-tabs-many-first / remote-terminal-full / remote-terminal-full-ended / remote-review / remote-review-full / remote-shared / remote-off（远程会话页：列表（评审有意见等着定的 Codex 会话底下那一排、正共享着的会话底下那一行也在里面；别人共享给这台 Mac 的在最下面，看滚到底的 remote-more）、接入一个、再接入一个只看的、两个接着时回到列表、开着十几个一排放不下、换到第一个、全屏显示一个（窗口不进系统的全屏）、全屏时断开了、接入评审有意见等着定的那个（终端上面的「交给 ChatGPT」「不交」）、再全屏（浮着的那一排）、接入正共享着的那个（终端上面那一行））、schedule（远程会话页的「定时任务」；往下一屏一屏另截 schedule-more、schedule-more2…）、schedule-sheets（它的三个弹层：schedule-new、schedule-edit、schedule-run）、sharing（共享与同步页的「Team」）、teams（同一页，管理员的 Team 展开着；下半页的登录密码、登录用的 iPhone 看滚到底的 teams-more）、account-ios（账号页的「iOS 登录」，看滚到底的 account-ios-more）、pinned（有置顶账号的总览和侧栏），
再加上提问会话每一页的 flow-*（`flow` 是全部，也能只写一个，像安装引导、输激活码的 `flow-browser-setup,flow-team-activate`；在 iOS 设备上登录的 flow-ios* 截它自己的窗口，`flow-ios-main` 是登录着时的账号页、总览、菜单栏面板 flow-ios-account / flow-ios-office / flow-ios-menubar）、菜单栏面板 menubar、设置窗口 settings（外观、终端、折合金额那一节的开关和「Codex 自动审查的等效模型」、模型检测的阈值、会话限制、并行评审……；比窗口高、要滚着看的那一截另截一张滚到底的 settings-more；中间的「并行评审」「会话限制」「账号风控」三节各另截一张 settings-review、settings-limits、settings-risk，也能单独截；第一张和评审导图顶上「评审设置…」弹出来的一样）、显示细节时的 details（账号页、分流页、折合金额）、直接改别名的 rename、在配对过的另一台机器上新建会话的弹层 remote-launch、改远程启动的模板的弹层 remote-template、共享会话的弹层 remote-share（另有选了「Team 外面的人」的 remote-share-outside、开好了链接的 remote-share-link）、卡片教程每一步的 tutorial、每个版本“更新了什么”的 whatsnew、
检查更新找到新版本时顶上的提示条 update、系统「增强对比度」外观下的 contrast（claude、routing、office、remote-tabs-many，`名字-contrast-light|dark`）、浮着的提示 toast（账号页上的两种 toast、toast-warning，远程终端接着时浮在终端上的 toast-terminal）、插画画廊 gallery：每种状态 × 几种档位，不依赖演示数据，调插画用；office 是总览页），每个截浅色、深色两张 PNG 后退出。截图时窗口不在前台，插画是静止的那一帧。`CCA_GUI_SNAPSHOT_SCENES=claude,routing` 只截这几个，
`CCA_GUI_SNAPSHOT_SIZE=1080x1240` 换窗口大小（看整页、看最小的 860 宽、`1900x1080` 看全屏时的两栏）。只截自己的窗口（`SCShareableContent.currentProcess`），
不要“屏幕录制”权限；窗口放在别的窗口后面、不抢焦点，所以截出来是窗口不在前台时的样子（主按钮是灰的）。菜单栏面板是近似的
（真正的面板要点图标才弹出来）。换 `CCA_GUI_FIXTURE_*` 可以截别的情况（比如安装引导）。弹层（flow-*、remote-launch、remote-template、tutorial、whatsnew）截的是弹层
四周各多 24 点的那一块（连着后面变暗的主窗口），和主窗口一样是屏幕原样的分辨率。`CCA_GUI_SNAPSHOT_TIPS=0` 把页面上的提示卡片都关掉（像点过“知道了”）。

截图用的是你装的那个 App 的设置（侧栏宽度、外观……），截完还会写回去：先 `cp -R` 一份调试版，把 `Info.plist` 的 `CFBundleIdentifier` 改成别的，`codesign --force --deep -s -` 重签，用那一份截。

README 的图（`docs/images/`）：侧栏停在 260 点宽（一排放得下三张卡片），照上面改过标识的那一份带上 `-"NSSplitView Subview Frames main, SidebarNavigationSplitView" '("0, 0, 260, 760, NO, NO", "261, 0, 839, 760, NO, NO")'`；带上 `CCA_GUI_SNAPSHOT_TIPS=0`；夹具拷一份，`hello.json` 的 `cca_version` 改成和 App 一样（不然顶上有
“cca 已经更新到 …”的提示条）；窗口 `1100x760`，截好用 `sips --resampleWidth 1600` 缩小。`welcome.png` 用一份没配置过的 state
（`config.onboarded` 是 false，没有账号、路由器和 Team），`CCA_GUI_SNAPSHOT_SIZE=1100x420`（窗口停在最矮）；`network.png` 是原样的
`flow-onboard-net-light.png`，夹具里第 2 步的 `message` 换成没加入 Team 时 cca 说的那句。

## 界面的规矩

- 母题是 App 图标里的“分流线”：一个出口分出几条彩色曲线。每个账号有自己的颜色（启动器角标的颜色），这条线贯穿侧栏的头像、
  账号页的线路（这台 Mac → 端口 → 节点 → 出口）和分流图（账号 → 路由器 / 本机 Clash 的端口 → 节点）。
- Logo 和品牌色参考 Google 2025 年后的图标语言（一个主色、颜色互相渐变过去、粗圆扁平，不加金属高光和阴影），用 cca 自己的形和颜色：
  一根粗圆的线分成三支，主干蓝色，三支分开以后才分别流向玫红、青绿、琥珀。字形和颜色只写在 `Sources/CcaApp/LogoGlyph.swift` 一处：
  App 图标（白底上的这个字形，`tools/make-icon/main.swift`，build.sh 把 LogoGlyph.swift 一起编进去）、App 里不带底的 `BrandMark`、
  `Brand` 的颜色都取它；“总览”的图标是同一套颜色的 2×2 圆角方块 `OverviewMark`；“客户端更新”的图标 `UpdatesMark` 是一支箭头落进敞口的盒子，
  同样粗圆的线（边长的 0.15），蓝渐变到青绿（整条 Logo 渐变只给最高档）；“用量统计”的 `StatsMark` 是三根高低不同的柱子，蓝渐变到紫；
  “折合金额”的 `CostMark` 是美元符号（一笔 S，上下露出一小截竖线），琥珀渐变到玫红（Logo 末端的暖色）；“远程会话”的 `RemoteMark` 是终端的
  提示符（一个尖括号、一道下划线），紫渐变到玫红；“共享与同步”的 `SharingMark` 是扣在一起的两个环，青绿渐变到紫。
- 以信息简洁易懂为主，不为装饰上色、画框（例外只有「Claude 墓碑」那张夜景，维护者 2026-12-26 要的，画的也都是数据：docs/dev/risk.md「那张夜景」）。颜色只表达三件事：哪个账号（账号色），什么状态（系统的绿 / 橙 / 红，正常时尽量不出现，
  比如“已登录”不显示；提示、建议用系统的强调色），套餐的档位。账号的套餐要低调（`PlanBadge.swift`）：徽章和 `Tag` 一样是中性的胶囊、secondary 的字，颜色只在前面的小徽记上，
  一档比一档足——entry 灰色圆圈、standard 蓝色圆点、advanced 紫色菱形、premium（Ultra、Pro 500）Logo 渐变（`Brand.spectrum`：蓝 → 紫 → 玫红 → 琥珀）的四角星。
  **Team 的身份相反，要一眼认得出**（维护者 2026-12-19 要的）：浏览器服务是哪一档画成一块实心的牌子（`TierSeal`：白的记号、这一档颜色的底；免费版是空心的，没激活的是虚线框），「共享与同步」里是 Team 那张卡片的标题（`TeamIdentity`），
  账号页、远程会话旁边的 Team 标签、筛选前面是小的牌子（`TeamTag`、`TeamFilterIcon`，不写档位的字：写了会当成账号自己的套餐）。**颜色只在牌子上**（像账号的头像）：它旁边的字、那一排的底都是中性的，和别的卡片一个样子
  （起初给整排铺了一层渐变、描了一圈彩边，维护者 2026-12-20 说太突兀，去掉了）。全的规矩在 docs/dev/browser.md「套餐」的「身份牌」。
  这条渐变只给最高档的三样东西：这颗星、Ultra 的 Team 的身份牌，和**侧栏**里它头像的光晕（一道细的渐变环，环外很淡的一层柔光，环和头像之间留一道透明的缝；
  这个账号在用时慢慢流动，6 秒一圈：画好的一张图交给 Core Animation 转（`SpinningImage`），App 每一帧什么都不做）。光晕只在侧栏：账号页、总览、菜单栏、分流图的头像都不带；
  侧栏的一格只到头像的边，画到格子外面的会被裁掉，所以每一行左边都留出光晕的宽度（`sidebarRowPadding`，`BadgeAvatar.haloRoom`）。
  账号的卡片不按档位描边上色，插画也不画档位。画法都在 `TierStyle`。套餐分档由 cca 给（`plan_tier`），App 不按套餐名猜。档位没有中文的叫法：徽章上只写套餐的原名（Pro、Max、Plus……），读屏念「Ultra 套餐」（`Texts.planName`）。
  总览插画里的家具一律中性灰，不带含义。不设全局强调色（按钮、选中跟着用户的系统设置）。开关例外：开着时是中性的灰（`neutralSwitch()`、`Surface.switchOn`，
  App 里的开关都用它；一页里别的控件都是中性的，只有开关一块蓝太跳，维护者 2026-11-29 说的）。勾选框照系统的。
- 持续的动画（侧栏的光晕流动、总览的插画、「Claude 墓碑」的夜景）只在 `motionAllowed` 时走：主窗口、菜单栏面板的根上 `.motionScope(\.mainVisible / \.panelVisible)`
  按窗口看不看得见、开没开“减少动态效果”设一次（`Visibility.swift`），下面的视图只读它；没设的地方（截图、教程的示意图）不动。
  都交给 Core Animation，在系统的渲染进程里走，App 每一帧什么都不做：光晕是画好一张图转（`SpinningImage`）；插画、夜景里会动的各先画成一张小图，怎么挪、转、明暗写成 `StageArt`，
  交给 `LayerStage`（和 iPhone App 共用一份）。不用 `TimelineView` 一帧一帧地改 SwiftUI：每改一次整个窗口都重新排版一遍（4.0.16 以前侧栏的光晕一秒 24 次，远程会话的终端在刷新时就掉帧；
  4.1.25 及以前总览停着不动也占三分之一个核，夜景占大半个）。
  一次性的动画（展开细节、换一页、提示出现、终端标签条里那块玻璃滑过去）也一样：`withMotion(motion) { … }`、`.motionAnimation(value:)`，不直接写 `withAnimation`。
- 滚动、改窗口大小要跟手（2026-12-27，维护者说「有点卡」时一样一样量出来的；iPhone App 也照这几条，用到的几份在 `ios/App/Views/`，两个 App 共用）。滚一步、窗口宽一点都要从头来一遍的，东西一多就掉帧：
  `GeometryReader` 里面的（只放一个比得出变没变的视图，把宽度给它，宽度没变就到此为止）；自己写的 `Layout`（照 `PlainLayout` 写：不说里面没有对齐线的话，外面的 VStack 每问一次就把里面的全摆一遍）；
  几十上百个小视图拼的图（一行里的小柱状图用 `MiniBars`，几笔画完；`SlotChart` 只给一页一张的大图）；每张卡片上各挂一个的 `.dropDestination`（一组只挂一处 `.onDrop`，照 `GridCells` 找在哪一张上）。
  `LazyVGrid`、`LazyVStack` 是滚到哪儿才建哪儿的，一张卡片几毫秒到十几毫秒，正滚着时一顿一顿的：一页几十张、几十行的用 `EvenGrid` 外面包 `Staged`（头几个先建，剩下的接着几帧里补上）。
  不动的小图案（套餐的徽记、列表里的碑和灯）用 `Stamp`：画一次，各处用同一张。
- 用量一律画成用量条（`Meter`）：灰色的底槽是额度，两头圆，数据旧了、不全时填灰色（不靠透明度）；按用量的档上色（绿 / 橙 / 红），
  过去的（每周用量）也一样：同一个百分比在哪儿都是同一个颜色。用量条不填账号色：账号色里也有红、绿、橙，51% 的一周填成红色就像快用完了
  （账号靠头像和名字认）。图表也照这一套，不另起一套图表的样子：每周用量是一排竖着的用量条，不画坐标轴、网格线和每根上的数字
  （数字在旁边的一行字和读屏里），悬停和卡片、列表行一样垫一层浅底（`primary` 6%）。
- Liquid Glass 只给控件层：侧栏、工具栏（系统画）、按钮（`.glass` / `.glassProminent`）、浮着的东西。挨着的几个玻璃按钮放进一排（`GlassRow`，
  同一个 `GlassEffectContainer`）：`SectionHeader`、`InfoRow`、`MachineLine` 右边的操作自己套好了，弹层底下的一排用 `SheetButtons`（没写样子的按钮是 `.glass`），
  别处挨着的自己套。浮着的：提示（`ToastHost`，详情那一栏的底部居中；显示着远程会话里还接着的终端时浮在终端那一块的顶上、照深色画，不压着上面的标签条和最下面程序的输入框；鼠标指着时不收起）、全屏显示远程会话时断开了的那一排（浮在终端上，不挤占它）、
  远程会话的标签条里正显示的那一格背后的玻璃（换一格时滑过去，没选中的格子只有字）。
  内容层（额度砖、线路、分流图、提示条 `Banner`、提示卡片）是实的，玻璃上不叠玻璃：菜单栏面板本身是系统的玻璃，里面的按钮用 `.bordered` / `.borderedProminent`。
  页顶的提示条放在 `safeAreaBar` 里（下面的内容从它底下滚过），所以它们的底是实的：`tintedPanel`（先铺页面的底色再染一层淡色、描一道边）。
- 自己画的淡底、细线（`Surface` 的 `tile`、`track`、`hairline`）和提示条的边照系统的「增强对比度」加深（`colorSchemeContrast`），玻璃和系统控件由系统处理，
  「降低透明度」也交给系统，不自己另画一套。圆角只用 `Radius` 的几档（8 小块、10 里层、12 提示条和终端、14 紧凑的卡片、16 欢迎那一块、18 卡片），别写数字；新手教程里照着界面画的示意小图照它画的东西（注明了）。
- 玻璃上的文字：深色外观下系统给文字用的混色（vibrancy）让灰字的对比度只有约 3:1，小字发虚。菜单栏面板的根上用 `plainTextOnDarkGlass()` 清掉 `backgroundMaterial`
  （约 6:1，和内容区一样；浅色外观下这层混色反而让字更深，不动）。侧栏的列表不认它，侧栏和账号行里的灰字用 `.plainSecondary`（深色外观、窗口在前台时是不混色的 55% 白，约 5.6:1，别的情况照系统的），
  新加灰字时也用它；里面不要再套一层 `.secondary`（基色是具体颜色时会叠加变暗）。
- 操作放在它作用的内容旁边：打开 App / 网页版 / 终端在账号页头，刷新用量在“用量”标题上，「重置额度…」在“还能重置额度 N 次”那一行（ChatGPT 账号），
  检测出口在“网络出口”标题上，「刷新」设备在“设备”标题上，添加账号在侧栏账号列表和总览各组的标题上；不用浮在内容上的操作条。
- 按钮只有几种样子（`Glass.swift`）：一节标题上的操作是 `SectionAction`，一行信息（`InfoRow`）右边的操作是 `RowAction`——两种一个样子：玻璃、
  图标加文字、常规大小，右边和标题上的按钮对齐（信息行不缩进）；行里的按钮标签有最小宽度，同一节里上下一样宽、左边也对齐，按钮里的图标和文字靠左（图标占固定的宽度：上下几个按钮的图标排成一列，文字从同一处开始）。打开网页的
  （在账号自己的浏览器里）用 `RowAction.web`，图标是 ↗；「显示细节」是 `DetailsToggle`，和标题上别的按钮一样。图标不占高度（`ButtonLabelStyle`：SF Symbols 高矮不一，带角标的会把按钮撑高），一排按钮一样高。
  点了弹出菜单的（「更多」「账号」「配置」）是 `Menu { … }.glassMenu()`：和旁边的按钮一个样子，右边多一个小箭头（系统的 `Menu` 在工具栏以外不认 `.glass`，画出来是平的灰块）；
  账号页头「终端」那种左边是主操作、右边是菜单的还用系统的，选一个值的（节点、设备、筛选）是系统的选择框。提示条里的按钮小一号：
  解决问题的那个 `.borderedProminent`，其余 `.bordered`；一页里醒目的按钮只有一个：分流页标题上的「同步路由器」是普通的（待同步、节点选错时提示条里有醒目的那个）。
  账号页头的主操作大一号（`.controlSize(.large)`）。菜单栏面板里的按钮小一号、不用玻璃：账号行里的「打开」是 `.bordered`（重复出现的列表按钮），
  待同步时的「同步路由器」是 `.borderedProminent`。
- 账号页的设备（`DevicesSection.swift`，只有 cca 说 `can.devices` 的账号有，PROTOCOL 3.4）：在两栏下面占一整行，这台 Mac 排第一；状态点只表达状态
  （在用实心绿点、闲置绿圈、离线灰圈、没在用浅灰点），文字照实说（在用、开着，闲置 N 分钟、离线、没在用 · 上次使用）；离线的原因（可能休眠、断网）
  放在悬停说明里，怎么判断在用、闲置放在「显示细节」里。账号页看得见时一分钟查一次，看不见、换到别的页就停。
- 侧栏（`Sidebar.swift`）：最上面是几种工具共用的几页——总览、用量统计、折合金额和它下面的「会话与评审」（cca 有它时；里面两半：每个会话的用量、并行评审的导图；以前的会话能续接，正在运行的在远程会话里接入，两页分开叫）、节点分流、远程会话（cca 有它时）、
  共享与同步（两样：Team、浏览器）、账号风控（三样：风险检测、SafeGuard、Claude 墓碑；这两页 cca 有其中一样就有）、客户端更新，切工具时不变。
  分几样的三页（会话与评审、共享与同步、账号风控）是同一个页头 `SwitchedPageHeader`：标题右边是这一样的操作，切换在说明下面单独一行，换过去还在原处；
  看哪一样记在设置里（`AppModel` 的 `sessionsView`、`sharingView`、`riskView`），只有一样时没有切换。维护者 2026-12-25 要的：侧栏的页多了，浏览器、Claude 墓碑不再各占一行；
  下面是工具切换（Claude / ChatGPT / Gemini，启用了两种以上才有，`ToolPickerRow`，选不中的一行）和这个工具的账号。切换只管它下面列哪个工具的账号，
  所以放在账号列表正上方，不放在侧栏顶上（放在顶上像是连上面那几页也跟着换）。几段一样宽、在列表行里不往窄里压，所以挑放得下的样子：
  标准大小，放不下换小一号，还放不下（三种工具、侧栏拖到最窄）换成下拉菜单（`ViewThatFits`）；两种工具时总是标准大小。一页只放一种图：额度用量（有底槽、填满就是用完）和折合金额
  （美元没有上限、画纵轴）分成「用量统计」「折合金额」两页，不在一页里切换。
- 账号的排序和置顶（`AccountArrangement`）：侧栏上下拖、总览里拖到别的卡片上，右键或账号页的「…」置顶。顺序以账号表为准：调整之后 App 写回账号表（`cca reorder`，PROTOCOL 4.7），终端里的菜单和编号也是这个顺序，在终端里改了顺序 App 也跟着变；
  写回之前界面先按拖出来的顺序显示，不等 cca。置顶记在 App 的设置里，账号按 `Account.stableID`（工具 + 账号目录名）认，改别名不丢。分组和总览一样：Claude、ChatGPT、Gemini、第三方 API（第三方 API 是 Claude、Codex 两个工具共用一组，侧栏只显示当前工具的，拖动时只换这几个之间的先后）。置顶的只在置顶的里面挪，拖过界的停在边上。写回的顺序是官方账号在前、第三方 API 在后，各组里置顶的在前（`writeOrder` → `cca [codex|agy] reorder`）；写好、读回 state 之前界面先用 `arrangement.order`。`Account.pinned` 是另一回事（Team 的配置锁定了节点）。
- 重新登录（`AppModel.relogin`，`cca [codex] login 账号`，在终端里）：右键或账号页的「…」随时可以；登录还好好的账号先弹窗（它会先退出现在的登录），登录失效的直接去终端。登录失效是查用量时才知道的（`error_code` 是 `auth`，`Diagnosis.loginExpired`）：Claude Code 不说原因（`nolimits`），用量那一行旁边放个「重新登录…」。
- 账号页的用量（`UsageCard.swift`）：每个额度一大块（5 小时、本周，还有按模型的每周额度，例如 Claude 的 Fable。Fable 用的是本周总额度的一部分，
  不是另外一份：下面一句（`Texts.modelShare`）写“Fable 最多占本周额度的 50%，已占 6%”，它那份用完了时写“Fable 的份额用完了，别的模型还能用本周
  剩下的 49%”；名字写在句子里，只写“最多用本周额度的 50%”会被看成整个账号最多只能用一半。份额由 cca 认出来给，过了重置时间不说），`QuotaGrid` 排：放得下就一行，放不下两块一行，单出来的最后一块占满一行，同一行的一样高。旧的分模型额度、
  credits、额外用量是下面的小行；再下面是一行一行的信息（`InfoRow`）：ChatGPT 账号还能重置几次、最早的一次什么时候过期（「重置额度…」，cca 先问，
  PROTOCOL 4.5），查用量出的错，Claude Code 记的套餐过时了（「重新登录…」），只能在网页上看的重置次数（「在 claude.ai 查看」）和订阅附带的
  每月 API 额度（「在控制台查看」），API key（掩码、一只眼睛、「复制」，`APIKeySection.swift`）。
  标题右边是什么时候查的；Team 里别的设备查到、同步过来的（docs/dev/usage.md「额度同步」，`UsageEntry.by`）写「3 分钟前在 mini 上查询」。没登录的 Team 账号一样有额度、
  每周用量，总览卡片的头条照旧是未登录；「刷新用量」是从 Team 拿一次（`AppModel.usageFromTeam`），没有「重置额度…」。侧栏、菜单栏面板里没登录的只写登录状态、不写套餐
  （徽章不截断，和小条一起会把「未登录」挤没）。
  侧栏、菜单栏面板、总览卡片里账号名字右边是同样几块的小条（`UsageStack`）：5 小时、本周，分模型的每周额度（Fable）各一行，
  标签靠右、条和百分比上下对齐，鼠标指着 Fable 那行说的是同一句；模型名的标签宽 26（刚好放下 Fable，再宽总览卡片最窄时状态那句要折行），
  放不下先缩小再截断。有 Fable 的卡片多一行，比没登录的高一截：同一排的卡片撑成一样高（`frame(maxHeight: .infinity)`），多出来的空在下面。
- 周结算提醒（cca 给的 `use_first`，PROTOCOL 3.1）：本周额度快重置了、还剩不少，没有挡路的问题时（`Diagnosis.useFirst` 排在最前），账号页那句话说
  「本周额度还剩 59%，明天 19:55 重置，建议先用这个账号。」，总览卡片右下角、侧栏和菜单栏面板的名字后面一个沙漏（`UseFirstMark`）。沙漏用强调色：
  是提示不是警告（绿是在用，橙、红是问题）；不算进“要处理”。
- Antigravity 的额度是几组（`quota_groups`，没有 5 小时、本周这些窗口）：账号页 `QuotaGroupsView`，小条 `QuotaStack`（各组里同一个窗口用得最多的那个）；算不算用完看用得最少的那个（`UsageEntry.pressureWindows`，`Diagnosis`、菜单栏图标的标记都用它）。
- 每周用量（cca 给的 `usage_weeks`，PROTOCOL 2.2；Antigravity 是 `usage_weeks_groups`，每组额度一节「每周用量 · 组名」）：账号页「用量」下面的「每周用量」（`WeeklyUsage.swift`）是最近 12 周的一排竖条：和额度砖里的用量条（`Meter`）同一种条，只是竖着——灰色的底槽是这一周的额度，从下往上填到用了多少，填满就是用完，和额度砖一样按用了多少上色（绿 / 橙 / 红）；结束前一天没查到的填灰色（实际可能更多；和数据旧了的用量条一样，不靠透明度），中间重置过、超过 100% 的整根高出底槽（哪一段是重置前的 cca 不给，所以不在 100% 处断开）。用得很少时不像横着的条那样至少画一个圆点（竖着的条短，会显得比实际多），填的那段按底槽的形状裁。每根条在它那一周的正中间，日期写在正下方；不画坐标轴、网格线和每根上的数字：鼠标指着一周时那一列垫一层浅底（和卡片、列表行的悬停一样）、下面那一行换成这一周的细节，平时是统计（记下的几周平均用到多少、几周用完、几周没用到一半），读屏每根条都念。侧栏「总览」下面的「用量统计」（`UsageStatsPage.swift`）把官方账号排在一起比：Claude、ChatGPT、Gemini 各一组，和总览一样的顺序，每个账号一行（Antigravity 每组额度一行，名字下面写组名、不写套餐：`StatsLine`；头像和名字、小图（`MiniBars`：同样的竖条，和额度砖里的条一样细）、平均每周、本周），所有行同一个时间范围、同一个纵轴高度（有超过 100% 的就一起抬高），上下对得齐、高低能比；点一行进账号页。第三方 API 账号没有订阅的额度，不在里面。数字和哪一周填灰色都是 cca 给的；以前的用量官方不给，从 cca 开始记的那一周起一周一周长出来。
- 折合金额（cca 给的 `cost`、`cost_total`，PROTOCOL 2.2、3.5）：按官方 API 的价格把用掉的 token 折成美元，**不是实际花费**：每个图下面一直有一行小字说按谁的价格（Claude 账号 Anthropic、ChatGPT 账号 OpenAI）、价格表是哪天的、订阅不按这个收费。账号页「每周用量」下面的「折合金额」（`CostSection.swift`）和侧栏的「折合金额」页（`CostStats.swift`）是同一种柱子（`CostBarChart`）：和每周用量的图共用排法（`SlotChart.swift`：一项占它那段时间、柱子在正中间、日期在正下方、悬停垫浅底），柱子的形状也一样（两头圆，很少时按形状裁，不至少画一个圆点），但不填颜色：钱多少没有好坏，柱子一律中性的 `primary` 62%，不用账号色、也不用用量的绿 / 橙 / 红；开始时还没有记录的那一项（`partial`）填灰色（`Meter.dimColor`，和没记全的那一周一样）。美元没有上限、也没有“填满”，所以没有底槽，大图画纵轴：右边三个刻度（0、一半、最高，最高取整齐的数、最高的柱子最多到九成）和很淡的横线（`primary` 8%），账号页上面的「每周用量」在右边留出同样宽的一栏（`AxisColumn`，按同样的刻度撑开），两张图的绘图区一样宽、同一周的条上下对齐；折合金额页每一行的小图（也是 `MiniBars`）只画底下一条线，所有行同一个时间范围、同一个纵轴（才能比高低），小图放不下 120 点时（窗口窄）不画、表头不写日期。两页的标题右边都有同样的两个切换、同样的顺序：设备菜单（`CostScopePicker`：所有设备（各台设备加起来的整个账号）、本机，分隔线下面是 cca 列的别的设备（`cost_total.devices`：在哪个账号里用过的，按 30 天的金额从多到少；很久没同步上来的（还有 3.6.5 及以前的 cca 给的撤销了的）名字后面标出来，`Texts.costMenuName`；账号页的只列用过这个账号的，`CostChart.menuDevices`：几个 Team 的设备都在 `cost_total.devices` 里，3.6.6 及以前每个账号下面都全列，只在别的 Team 里的设备也出现在这个账号下））和「周 | 日」（`CostGranularityPicker`），两页共用一个设置（`AppModel.costScope`、`costGranularity`，记在 App 的设置里：`all`、`me`、`d:设备 id`；选的那台这次 cca 没列出来时看所有设备、设置不改，`AppModel.costScopeShown`；账号页选的那台没用过这个账号时这一页看所有设备，`costScopeShown(for:)`），从折合金额页点进账号页看到的和那一行一样；折合金额页的标题一行放不下时（窗口窄）这两个和「刷新」挪到标题下面一行、右对齐。折合金额页按日时每一行的小图是最近 30 天、右边三栏换成平均每天、今天、30 天合计，顶上的合计按日时多一张 30 天的柱状图（各账号的周期不一样，按周没有加起来的柱子，只有三个数）；看所有设备时有两台以上设备的账号下面缩进、灰字列出各台设备（点一台进账号页），看本机时不列；看另一台设备时顶上的合计是 `cost_total.devices` 里那一台的，只列它用过的账号（`used`），一行是那台设备在这个账号里的那一份，认不出账号的用量那一句说的是那一台的（3.6.8 以前的 cca 只有这台设备的，不说）。按周的周期和每周用量的一样（额度窗口，没有的时段按周一零点切），按日是最近 30 天。数字（每一项、平均、合计、本机的那一份、哪一项是灰色、同步的状态）都照 cca 给的，App 只排版、不重算；看所有设备时同步出错、有设备没算进来（没同步过金额）、很久没同步上来的设备用橙色一行说（折合金额页在名字后面一个橙色三角），只算了这台设备（不是哪个 Team 给的、用不了那个 Team 的服务器、关掉了设备统计）、还没同步过、没登录这个账号（3.6.5 及以前的 cca）用灰字说；看本机时这些都不说（这台设备自己的数字不经同步），看另一台设备时只说它很久没同步上来。按模型（3.6.8 起，cca 给的 `models`）：合计那一块和账号页的图下面列「按模型 · 近 12 周 / 近 30 天」（`CostModelList`）：模型名、一根细条（金额占这几行加起来的多少，颜色和柱子一样）、金额、请求数（只有照 Claude Code 写的合计补上的用量的模型没有请求，空着；cost.md「补缺口」）、输入和输出的 token（cca 给的 `tokens`，「输入 120K」「输出 802K」两栏；窗口窄、一行放不下时写在下面一行「输入 120K · 输出 802K」（`ViewThatFits`）；cca 没给的（3.9.1 及以前的设备、合计的）空着，一行都没有时不留这两栏）、缓存命中率（3.7.6 起 cca 给的 `cache_hit`，「命中 97.3%」；一行都没有时不留这一栏）；都没有公开价格的模型金额写「没有公开价格」，没按模型记下的那一部分（以前统计的、旧版 cca 的设备传来的）叫「未按模型记录的」、排在最后，悬停说为什么；cca 的价格表里还没有、按同系列的标价估算的新模型（3.6.14 起 cca 给的 `priced_as`）金额前面加「≈」，悬停、读屏说按哪个模型的价格估算，列表下面一行灰字说检测到了哪个新模型（`Texts.costEstimated`；这一段里没有用量的不说）；按日时只列 30 天里有用量的、按 30 天的金额重排（`CostChart.modelRows`）；看本机、另一台设备时是那一台的；cca 没给时（旧版）不显示这一块。缓存命中率（3.7.6 起 cca 给的 `weeks_cache_hit`、`days_cache_hit`：输入的 token 里读缓存的占多少，cca 把 token 加起来算好，App 千分之一往下取写成「97.3%」，`Texts.costCacheHit`）在三处：账号页的图和折合金额页按日的 30 天柱状图下面那一行的最后（「缓存命中 97.3%」）、按模型的那一栏、折合金额页顶上的合计多一栏「近 12 周缓存命中」/「近 30 天缓存命中」（按工具分开的那几行没有的写「—」）；cca 没给（旧版、这一段没有输入）时不写、不留那一栏。认不出是哪个账号的用量（3.6.8 起 cca 给的 `unattributed.cost`：各台设备经 Team 传上来的）在折合金额页最下面单列一组「无法识别账号」（`CostOrphanGroup`）：所有设备一行（问号图标、「未计入合计」；3.9.8～3.9.12 的 cca 算进了合计，写「已计入合计」），看所有设备、有两台以上设备有这种用量时下面缩进列出各台；看本机、另一台设备时那一台有才列这一组，一行就是它；同样的小图和三栏、和账号同一个纵轴；不能点开（不是哪个账号的）；合计下面说它不计入合计（cca 给的 `counted` 是 false；3.9.8～3.9.12 的 cca 说也计入了合计）、单独列在最下面，还有设备没传（`unattributed.unsynced`，多半是 cca 太旧）时再说一句；算进了合计（3.9.8～3.9.12）、合计分工具列时，合计里最后多一行「无法识别账号」（`CostChart.orphanCounted`：它不分工具，几行加起来才是合计）。只有这种用量、哪个账号都没用过的设备也在设备菜单里（数字都是 0；3.9.8～3.9.12 的 cca 给的是它这种用量），看它时一个账号都不列、只有这一组。不在账号列表里、cca 管过的账号（删掉的、Team 不再分配而移出的；3.9.8 起 cca 给的 `cost_total.removed`，3.9.11 起含以前经 Team 同步过的在别的设备上的；3.9.8～3.9.12 还含不经 cca 登录的）在它那个工具那一组最后一行「不在列表里的账号」（`CostRemovedRow`：人形图标，名字下面是邮箱，鼠标指着说是什么、也计入合计；`CostChart.removed`：看所有设备、本机时列，看另一台设备时不列），那一组没有列着的账号时也列这一组（`AppModel.costGroups`）；合计里已经含它。旧版 cca 只有这台设备近 30 天的金额，照旧说一句。cca 给的诊断（`diag`、`unattributed` 的 `why`、`claude_code_old`、`app_hook`）不显示：用户定的，Claude App 里的会话、Claude Code 太旧都不是漏统计的原因（3.7.4 及以前说原因、提醒更新 Claude Code、给「记下账号…」）；`cca cost hook` 在 App 里没有入口，只在终端里用；3.7.4 及以前的 cca 只为诊断列出来的设备（`used` 是 false）不列（`CostChart.listedDevices`）。每一项的 token、按模型的缓存读和缓存写（那一行下面一行小字）、没有公开价格的模型、从什么时候开始有记录放在「显示细节」里。
- API key（PROTOCOL 4.10）：平时只显示 cca 给的掩码；点眼睛才向 cca 要一次明文（`KeyReveal`，不被观察、不进读屏，30 秒后、再点一下、换账号、
  离开页面时收起来）；「复制」写进剪贴板时标成机密，60 秒后还是它就清掉（`SecretClipboard`），提示里不写 key。官方账号的 key 只是备查。
- 总览（`OfficePage.swift`，首页，侧栏最上面）：每个账号一张卡片，按 Claude 账号、ChatGPT 账号、Gemini 账号（启用了才有）、第三方 API 账号分开排，按用户排的顺序（没排过的照账号表）、
  不随状态挪。画面设计上参考办公室（每张卡片画一个工位：桌子、显示器、椅子、坐着的人），**界面上的文字照实说**（账号、在用、空闲、额度用完、
  几点恢复、未登录、账号不符、有问题），不写“办公室、员工、工位、在忙、休息、回来”这类比喻的词；代码里的类型名（`Office`、`Employee`）照设计参考起的，
  不出现在界面上。状态（`Employee` 的 mood：未登录 = 椅子空着、账号不符 = 坐着灰色的人、有问题 = 端口无法连接 / 节点选错 / 出口有问题、额度用完 = 趴在桌上、在用、空闲）
  从 `Diagnosis` 派生，和账号页那句话共用一份优先级（顺序只写在 `Diagnosis.all`）；“在忙”= 桌面 App 开着或者有经 cca 启动的命令行会话（`cli`）。
  插画是 Canvas 画的（`ios/App/Views/DeskPainter.swift`，和 iPhone App 共用，没有图片资源；哪个账号画成什么样在 `DeskArt.swift`）：显示器上演在干什么，
  会动的部分只在窗口看得见、没开“减少动态效果”时走（没人、坐着陌生人的没有会动的）。额度快用完（≥90%，或者用完了、还开着 App / 命令行）时在用、空闲的人犯困（`Employee.drowsy`）：
  姿势不变，头一点一点（打字的手跟着停），头顶一个快没电的电池在闪（橙色）；不画汗（汗是线路有问题）。ChatGPT 账号有重置机会时，插画左下角一张小票一次（最多画 5 张，再多写 +N），旁边是最早什么时候过期，只用中性灰。点卡片进账号页，右键和侧栏一样。
  标题右边「卡片 | 紧凑」换样子（`OfficeLayout`，记在 App 的设置里的 `office.layout`，默认卡片）：紧凑时每组是一块底色上的几行（`DeskRow`），一个账号一行——头像（在用时右下角绿点）、名字和套餐（第三方 API 写模型）、现在怎样那一句（前面的记号占着固定的宽，空闲时没有记号也占着，各行的那一句对齐）、插画角上的那几样（在用什么、小标记、小票、建议先用：不带底的灰字跟在那一句后面，放不下时换到下一行），右边是 `UsageStack`；名字那一栏宽 220，窗口窄时跟着收（最窄 160）。分组、先后、点、右键、拖动、显示细节时的节点那一行都和卡片一样；不画插画，没有动画。提示卡片两种样子各一句。
  上次模型检测的结论和用量放在一起（`DeskCheckMark`，取 `Employee.checked`）：卡片上在用量的小条下面，紧凑的一行里在状态那一句下面（和那一句左边对齐）。一个系列一句「Fable 正常 92%」，前面 6 点的圆点是结论的颜色（`Palette.fingerprint`），字是灰的；几个系列排成一行，放不下时一个系列一行。只放比出了结论的系列（正常、疑似降智、和要的不一样：`FingerprintResult.concluded`），没比出来的在账号页说；登录有问题（未登录、账号不符、登录失效）时不放；没检测过的账号没有这一行。鼠标指着是每个系列的说明和什么时候在哪台设备上检测的（`Texts.fingerprintGlanceHelp`），整张卡片的提示、读屏念的那一句最后是「模型检测：…」（`Texts.deskLabel`）。侧栏、菜单栏面板不放。四端的口径见 docs/dev/fingerprint.md「界面」的「总览」。
  账号页的页头（头像、名字、标签、按钮、那句话）直接放在页面上，不套卡片、不上底色。
- 总览上的“在用”和问题（`Employee`，CcaKit，从 `Diagnosis.all` 派生）：“在用”是 `app.running || cli.running`（头像右下角的绿点也是）；3.6.16 起别的设备上在用（`AppModel.elsewhere`：定时 `cca devices --json`，不写账号，PROTOCOL 3.4）的头条也是在用、写出是哪台（`Employee.elsewhere`：卡片上「在用（Mac-mini）」，提示里「在「Mac-mini」上在用」；绿点、左上角的小图标只算这台 Mac 的）。在用时卡片的头条总是在用，有问题（没登录、登错号、登录失效、线路或出口、额度用完）时问题跟在后面（`Employee.trouble`：“在用 · 端口无法连接”，小圆点是问题的颜色），点名算在用、要处理的照样算进“要处理”（`OfficeCensus.workingTroubled`）；以前问题排在在用前面，桌面 App 开着、命令行没登录的账号在总览里是“未登录”。小票那一句（`Texts.resetSummary`）也进提示和读屏。演示模式平移夹具里的时间用 `FixtureTransport` 的 `rebaseTo`，测试读原样的文件。
- 版心（`Glass.swift` 的 `pageColumn()`）：详情页的内容最宽 1400pt、两边各留 28pt，再宽就居中；顶上的提示条、总览、账号页、分流页都用它，左右边对齐。
  窗口宽的时候（全屏）账号页的用量和网络出口左右并排（`SectionColumns`：每栏能有 500pt 才并排，窄了照旧上下排）；线路每站最宽 300pt，再宽就整条居中。
- 一套系统字体（SF Pro / 苹方），数字一律等宽数字；额度的百分比大号，“%”缩小。
- 照顾新手（`Guide.swift`）：第一次连上 cca 时弹出卡片教程（九张，每张一幅示意图加几条带图标的要点：一台 Mac 好几个账号、总览、左边的账号列表、
  打开账号、看额度、看网络出口、节点分流、改别名和外观、菜单栏更新和帮助；下面的小圆点能直接点到任意一张，最后一张能“从头再看”；
  侧栏左下角的“新手教程”、工具栏的问号、“帮助”菜单随时再看）；升级后第一次打开时一张张给你看这几个版本“更新了什么”（和教程一样的卡片，
  一个版本一张，跳过了几个版本就都给；第一次装只看教程；“帮助”菜单的「更新说明」能再看）。内容写在 CcaKit 的 `Model/WhatsNew.swift`
  （`ReleaseNote`，最新的在前），**每个版本都要写**：release.sh 发布前查这里有没有这个版本的一条，没有就不发布（顺便看看教程要不要跟着改）；页面顶上的提示卡片讲一句这一页怎么看，点“知道了”就不再出现（“帮助”菜单可以重新显示）；
  账号页名字下面一句话说现在能不能用、下一步点哪个按钮（只按 cca 给的状态说，最要紧的排前面，顺序在 `Diagnosis`）；端口、纯净度明细这些技术细节默认收起，
  “显示细节”打开（记住选择）。看过教程、关掉的提示、显示细节都记在 App 的设置里（`guide.*`），演示模式只记在内存里。
- 改别名：直接点账号页上的名字（或者侧栏账号的右键菜单），名字就地变成输入框（`AccountDetail.swift` 的 `AliasTitle` / `InlineAliasEditor`），
  回车保存、Esc 取消 → `cca [codex] rename KEY 新别名`（PROTOCOL 4.4）。别名的规则只由 cca 判断，它说不行时原因写在输入框下面；
  成功后选中 cca 打在 stdout 上的新键；换到别的账号时自动放弃。Team 给了别名的账号（`team_aliases`，cca 3.8.6 起）另有「恢复默认别名」：输入框右边、
  右键菜单、账号页「…」；只有一个 Team 时直接 `cca [codex|agy] rename KEY --team 编号`，几个时是提问会话（cca 问用哪个 Team 的），
  做完了同样选中新键。「共享与同步」页标题右边的「恢复默认别名…」是 `cca team reset-aliases`（提问会话，见 docs/dev/team.md）。
- 检查更新：窗口或菜单栏面板看得见时一天最多自动查一次（`cca update --check --json`，PROTOCOL 5.1；关掉了自动更新、开发模式不自动查），
  “cca”菜单的「检查更新…」、侧栏左下角的版本号随时查。跟着现在装的版本：测试版上也提示更新的测试版；私有版只提示私有版（「cca 有新的私有版 X」），公开版不提示私有版。有新版本时顶上一条提示（版本号、
  更新说明的前两行，「更新说明」打开发布页）：「更新并重新打开」先把 cca 换成它、再换上同版本的 App；「以后再说」这个版本不再提示。
- 外观（`Appearance.swift`）：跟随系统 / 浅色 / 深色，侧栏右下角的按钮、“显示”菜单、设置窗口（⌘,）里都能换，用 `NSApp.appearance` 套到所有窗口，
  记在 App 的设置里（`appearance`）。设置窗口里放内容的那一块最高 720 点（`SettingsView.maxHeight`；屏幕矮的再让一些：比最矮的那块屏幕能用的高度少 100），几节都有时内容比它高（一千多点），多出来的在窗口里滚着看——不限的话窗口照整个内容开，下半截到了屏幕外面。设置窗口里还有新手引导的几个开关和「cca 版本」一节（cca 给 `edition_switch`、不是开发模式时有：现在是公开版还是私有版、私有版的令牌的掩码；「换成私有版…」「重新输入令牌…」走提问会话，「换回公开版…」确认后运行 `cca update public [--forget]`，换了以后照「更新并重新打开」换上同版本的 App；令牌有问题时窗口顶上一条「私有版收不到更新」。docs/dev/release.md「私有版」）。

## 结构

```
Sources/CcaKit/        只用 Foundation / Observation / CoreServices（可测试）
  Protocol/            PROTOCOL 的模型：hello / state / live / usage / check / health / 重置额度（Reset）/ 检查更新（Update）/ 设备（Devices）/ 折合金额（Cost）/
                       远程会话（Remote）/ 会话共享（RemoteShare）/ 定时任务（Schedule）/ 事件；
                       容错解码（Decoding.swift）；样例（Sample.swift）
  Process/             CcaProcess（posix_spawn）、CcaLocator、CcaEnvironment、Transport（进程 / 演示数据）、CcaClient（重跑流程、闸门）、
                       TerminalHandoff（.command 文件、shellQuote）、PtyProcess（界面里的终端：伪终端上的 cca remote attach）
  Model/               AppModel（整个 App 的状态）、Scheduler（看得见才跑的定时器）、CcaWatcher（FSEvents）、CoreHost（内置代理的内核）、
                       Texts（文字、颜色档、补救、标记）、Diagnosis（一个账号的问题，按要紧程度排好）、Employee（总览里一个账号的状态、点名）、
                       WhatsNew（每个版本更新了什么、版本号的先后）、APIKey（API key 的明文只在这里：KeyReveal、机密剪贴板）、
                       RemoteShareDraft / ShareTexts（「共享…」弹层里挑了什么、做到哪；会话共享的字）、
                       ScheduleDraft / ScheduleTexts（新建、修改定时任务的弹层里填了什么、换成 cca schedule 的哪几个选项；定时任务的字）、
                       CostView / CostTexts（折合金额的图怎么排：纵轴的刻度、横轴的范围、写哪些日期；金额、token 数和提示的文字）、
                       RemoteTerminal（界面里开着的一个终端：什么时候起进程、字节进出、断开）、TrackpadScroll（触控板上下滑：一次滑动的几个阶段、
                       本地的回滚翻到哪一行画一帧）
Sources/CcaApp/        SwiftUI + AppKit：入口和生命周期（CcaApp）、主窗口和提示条（MainWindow）、侧栏（Sidebar）、总览（OfficePage；插画 DeskArt：哪个账号画成什么样）、
                       套餐徽章、Team 的身份牌（PlanBadge）、账号页（AccountDetail：页头；
                       UsageCard：用量；WeeklyUsage：每周用量的图（一排竖着的用量条）；CostSection：折合金额的一节和柱状图（CostBarChart）；SlotChart：按时间排的柱状图的骨架（每周用量、折合金额共用）和纵轴那一栏（AxisColumn）；APIKeySection：API key 那一行和第三方 API 账号的一节；RouteSection：线路与出口检测；DevicesSection：连着哪些设备）、用量统计（UsageStatsPage）、折合金额（CostStats）、分流页和分流图（RoutingPage；下面的代理中转是 RelaySection，docs/dev/relay.md）、菜单栏（MenuBarContent）、对话框和弹层（Prompter）、提问会话的一页页（FlowSheet）、在 iOS 设备上登录的窗口（PhoneLoginWindow；手机的画面是 IOSRemoteView）、
                       可见性（Visibility）、颜色和小部件（Format）、玻璃和内容层的组件、版心和两栏（Glass）、新手引导（Guide）、外观和设置窗口（Appearance）、调试版的截图模式（Snapshot）和触控板上下滑的端到端（ScrollCheck）、
                       远程会话（RemoteSessionsPage：列表、已配对的机器、接入会话时的终端；SchedulePage：同一页的「定时任务」和它的两个弹层；RemoteShareViews：会话共享的弹层和那一行；TerminalSurface：SwiftTerm 的视图，App 里只有它 import SwiftTerm；
                       触控板上下滑用和 iOS App 共用的 ios/CcaRemoteKit 的 Scroll.swift、ios/App/Terminal/ScrollVeil.swift、拖动的帧率和统计
                       ios/App/Terminal/DragPace.swift，同步输出攒齐一帧再交的 ios/App/Terminal/SyncFrames.swift 也是共用的，build.sh 编进来）、
                       账号风控（RiskPage、SafeguardPage、CemeteryPage）。ios/App/Views/ 里还有几份也和 iOS App 共用：「Claude 墓碑」的夜景（CemeteryScene、CemeteryArt、CemeteryCard）、
                       总览的插画怎么画（DeskPainter）、一直在动的画交给系统走（LayerStage）、几种排法（Layouts）、画一次各处用的小图案（Stamp）、一行里的小柱状图（MiniBars）
Vendor/SwiftTerm/      终端的显示（MIT，上游的源码原样放着，单独编成一个模块；来历和更新的办法见里面的 README.md）
Tests/ContractTests/   契约测试
Tests/Fixtures/        手写的样例（假数据：US-A…US-D、HK-A、192.0.2.10、203.0.113.x、example.com）
tools/make-icon/       画图标（字形取 Sources/CcaApp/LogoGlyph.swift）
```

要点：

- **进程**：每次调用一个新进程，stdin 接 /dev/null，`POSIX_SPAWN_SETSID` 自己一个会话（cca 打不开 /dev/tty，一律非交互），信号恢复默认，
  只继承 0/1/2；stdout / stderr 分开读，各 2 MB 上限；超时或取消时 SIGTERM 整个进程组，3 秒后 SIGKILL；主进程退出后最多再等 1 秒读管道。
  环境：去掉 `CCA_TTY`、`CCA_YES`、`CCA_GRANT`、`CCA_EVENTS`、`CCA_RO`、`CCA_PROMPT`（还有 `CCA_SKIP_CHECK`），PATH 后面补 `~/.local/bin:/opt/homebrew/bin:/usr/local/bin`，
  设 `CCA_GUI=1`、`NO_COLOR=1`。
- **重跑流程**（PROTOCOL 4.3）在 `CcaClient.execute`：事件文件边运行边读（显示“同步路由器…”之类的进度），要同意时用 NSAlert 问（只用事件里的
  title / question / detail / severity / default），同意了带上 `CCA_GRANT` 重跑。后台自动刷新用量不弹框：记下来显示一条横幅，点了再手动刷新。
- **闸门**：同一个账号（工具 + 键）的 app / web / 改别名排队，key --show / --forget 也是（查设备由 AppModel 保证同一个账号一次一个）；每个工具的 usage 一次一个；同一个账号的重置额度一次一个；router sync 全局一个；
  更新 cca（`update 版本号`）和 gui update 全局一个（一个接着一个）。`cca codex …` 只在 `hello.tools.codex.enabled` 为真时运行。
- **刷新**：用量自动刷新不管看不看得见（`Scheduler` 每分钟看一眼，`UsagePolling` 只挑到期的账号，到期了才起进程）：在用的账号看得见时 5 分钟一次、看不见时 10 分钟，没在用的看得见时 8 分钟、看不见时 1 小时，低电量模式慢一倍；用户 15 分钟没碰电脑、系统过热时不查（`SystemConditions`），查失败也按间隔重试。Team 里别的设备刚查过的（`by`），这台 Mac 的下一次跟着往后推，最多推 30 分钟（`UsagePolling.updated`；自己上次没查到的不推）；没登录的不定时查，等同步过来。登录失效的账号慢下来（看得见时 15 分钟、看不见时 1 小时），点了“重新登录”之后的 15 分钟里每分钟查一次，登录一完成就看得到。网络出口也定时检测（同一个定时器，`ExitPolling`，`cca [codex] check 这几个账号`，比查用量慢得多：在用的账号看得见时半小时、看不见时 1 小时，没在用的 2 小时、4 小时，低电量模式慢一倍；一次最多 6 个，最久没测的先测；没登录的账号不测；正在查用量时等下一分钟；不弹框、不占用账号的按钮）。自动刷新和后台检查客户端更新都以 utility 优先级运行（子进程继承），定时器带容差。折合金额（`cca cost sync --json`，PROTOCOL 3.5，`CostPolling`）跟着同一个定时器：`hello.cost` 有、`cost_total` 不是 null 时，看得见金额（折合金额页、有「折合金额」的账号页）5 分钟一次、看不见 30 分钟一次，还没统计过（`scan.state` 是 `never`）马上一次；用户走开了、过热时不跑，没统计成按间隔重试、原因写在那一节下面；「刷新」带 `--now`、不降优先级。分流页开着时 live 每 60 秒。总览不定时查 live
  （端口连不上、选错节点的账号看它）：切到总览、主窗口变得看得见时，上次的超过 2 分钟才查一次；分流页、总览开着时操作完（同步路由器等）也查。变得看得见时，有账号的用量过期或超过
  5 分钟就刷新。FSEvents 只当信号（accounts.json、codex.json、config.json、*/usage.json、*/health.json、命令行会话的登记 accounts/*/cli-<数字>.json、
  折合金额的 cost/local.json、各个 Team 的 cost/team.<编号>.remote.json、cost/team.<编号>.sync.json、设备统计的 presence/team.<编号>.status.json、别的设备查到的额度 presence/team.<编号>.usage.json → state；会话这次花了多少 accounts/*/live/cli-<数字>.json → state，但最少隔 20 秒（`liveInterval`），最后一次变了以后照样读一次；bin/cca → hello；
  chrome/、desktop/ 下面的不算；500 毫秒合并；看不见时只记下）。Claude App / ChatGPT App 启动、退出时读一次 state；Gemini App 退出时不读 state；这几个 App 退出时，有客户端更新在等的跑一次后台的 `clients check`（还在等的过半分钟再跑一次），点了安装、因为还开着没装成的重新读一次 `clients status`；App 被激活时跑 hello 和 state。点了“登录”、等着登录好的那段时间（`UsagePolling.reloginWatch`）只查登录好了能查用量的账号（`usageAfterLogin`：`features.usage`，`can_why.usage` 没有或者是 `not_logged_in`）；查不了的（3.6.10 及以前的 cca 给的 Antigravity：`features.usage` 是 false，不跑 `cca agy usage`）按同样的间隔只重读 state。Antigravity 查一次十几秒（`Item.slow`），间隔长一倍多（cca 也是 30 分钟才算它过时）；查失败靠 `usageAttempted` 按间隔重试。客户端更新不空转：睡到 cca 给的 `next_check_epoch`（间隔是 cca 的 `CU_CHECK_INTERVAL`，App 不重算）。降优先级用 `CcaCommand.isBackground`（`posix_spawnattr_set_qos_class_np` utility，实测子进程、孙进程都继承；`nice` 不改调度优先级，没用）。
- **app、web、router sync、重置额度、测试 iOS 设备连接一旦开始就跑完**（PROTOCOL 1）：它们的 stdout / stderr 接到 `~/Library/Caches/local.cca.app/runs/` 里的文件，
  不接管道（App 退出或崩溃时管道没人读，cca 往 stderr 写字会被 SIGPIPE 杀掉：App 可能没打开、路由器同步了却没记下、重置额度用掉了一次却没记下、手机停在没锁屏的样子）；
  不限时、不取消，App 退出时也不杀，跑完再读文件（“详情”用 stderr 的最后几行），进度和结果照样看事件文件。退出时只取消 usage / check / live /
  检查更新 / 更新 cca / gui update。
  App 中途退出留下的输出文件、事件文件，一天后清掉。
- **更新并重新打开**（PROTOCOL 5、5.1）：检查更新找到新版本时先 `cca update 版本号` 把 cca 换成它（失败就显示原因，什么都没换）；
  然后（cca 已经比 App 新时从这一步开始）运行 `cca gui update` 等它下载好（失败就显示原因，App 照常开着）；成功后脱离 App 运行
  `cca gui update --relaunch <pid>`（输出接到 runs 目录里的文件），然后退出。
- **内置代理**（PROTOCOL 7）：state 里本机客户端是 `builtin` 时，`CoreHost` 运行 `cca _core run`（cca 生成配置后 exec mihomo，这个进程就是内核），
  输出追加进 `~/Library/Caches/local.cca.app/core.log`；退出了按 1、2、4…最多 60 秒退避重启（顶上一条提示，可以“现在重启”），不再需要、App 退出时停掉
  （退出前等它退出）。退出码 75 是内核由别的程序（开着的另一份 cca App）托管着：状态是 `elsewhere`，不提示，隔 60 秒再看，那份 App 退出了马上接着运行。cca 要内核又没开 App 时用 `open -g … --args --core` 在后台打开它（`CcaApp.launchedForCore`：什么情况下都不自己弹主窗口）。`core/config.yaml` 变了是
  CcaWatcher 的 `.core` 信号：看不见时也马上读 state。演示模式不跑内核。内核用 `Transport.startCore` 起（不限时，输出不放 runs 目录：那里一天前的会被清掉），停的时候 SIGTERM 进程组；测试替身和演示数据走协议扩展里的默认实现（不支持）。
- **后台运行**：平时只有菜单栏图标（`LSUIElement`、`.accessory`，`.defaultLaunchBehavior(.suppressed)`，不恢复上次的窗口）。`cca gui`、更新后重新打开带 `--window`（`CcaApp.opensWindowAtLaunch`，演示模式也是）启动时开主窗口；第一次打开、cca 没准备好时连上之后也开。`WindowOpener.showMain` 换成 `.regular`（有 Dock 图标），刚换时激活不一定马上生效，稍等再激活一次、把窗口放到最前面；最后一个窗口（主窗口、设置、在 iOS 设备上登录的）关掉时换回 `.accessory`，焦点还给之前的 App。Dock 里的“退出”、⌘Q 只回到后台（`applicationShouldTerminate` 返回 `.terminateCancel`、`WindowOpener.toBackground`），真的退出走 `AppExit.quit`（菜单栏面板和应用菜单的「退出」、更新后重新打开）；注销、重启、关机（`NSWorkspace.willPowerOffNotification`、退出事件里的 `kAEQuitReason`）和没有 Dock 图标时收到的退出请求也真的退出。真的退出时有账号正在 iOS 设备上登录，先问一句（`PhoneLoginWindow.confirmQuit`；注销、重启、关机不问）。窗口挂着弹层时 AppKit 自己不让退出（不调 `applicationShouldTerminate`）。“打开主窗口”的回调在菜单栏图标里就登记（启动时就有，主窗口、面板这时都还没建）。`showMain`（点“打开主窗口”、面板上的操作要到主窗口里做）先收起菜单栏面板：先走 SwiftUI 的 `dismiss`，还开着时像再点一下菜单栏图标（`performClick`：只关窗口的话 SwiftUI 还以为面板开着，下次点图标要点两下），最后才 `close()`；面板开没开脚本验证不了（注入的点击到不了 SwiftUI 的状态栏按钮，看得到按钮的 state 变、面板不出来），要真人点。
- **只开一份**（PROTOCOL 5）：cca 装的是 `~/Applications/cca.app`，自己放在别处的也打得开，两份会一起开着。规矩在 `AppCopies`（只判断，有单元测试），动手的是 `CopyWatch`。
  启动时在 `Main.main` 里、NSApplication 起来以前就让（`handOver`：不闪菜单栏图标；看到那一份真的开着了才退出，打不开时自己照常用）；cca 装的那一份开着时看着别处的：
  `NSWorkspace.runningApplications` 的 KVO（App 是 `LSUIElement`，启动、退出系统不发 `didLaunchApplication` 那两个通知），新开的过 1.5 秒还在才提示（新版的自己会让）。窗口顶上的提示条
  「退出那一份」请它退出：开着主窗口的头一次只回到后台，所以隔 1.5 秒再请，请了两次窗口还开着就是有没处理完的对话框，不强行结束；看到它的进程没了就接着运行内核（系统报它退出要晚 1.5 秒上下，不等）；「移到废纸篓」不成时在访达里选中它；「保留」记在 App 的设置里（`copies.kept`）。
  开发、演示、截图用的（`CCA_GUI_CCA`、`CCA_GUI_FIXTURES`、`macos/build`、换了 bundle id 的）不管。
- **安装命令**（PROTOCOL 2.1 的 `hello.install_cli`）：账号的终端打不开是因为没装 claude / codex / agy 命令（`can_why.cli` 是 `tool_missing`）时，账号页头“未安装 X 命令”那句旁边有「安装 X 命令…」
  （`AppModel.installCLIHandoff`；提示那一行的按钮，小一号的 `.bordered`），`fail` 的 `tool_missing` 也补救成它：在系统终端里运行 `cca [codex|agy] install-cli`
  （官方安装脚本，直连不通时 cca 在终端里问要不要经内置代理装）。回到 App 时照常重新读 hello 和 state。旧版 cca 没有这个字段时不给。
- **查看 API 额度**：账号页“用量”一节底部“订阅附带的每月 API 额度”那一行的「在控制台查看」（右键菜单里的「在控制台查看 API 额度」；`can.billing`，第三方 API 账号、没装 Chrome 时没有）运行 `cca [codex] billing`，用账号自己的浏览器实例和出口打开控制台的账单页。订阅附带的每月 API 额度和余额只在那里显示，官方没有查询接口，所以 App 不显示数字。
- **查看重置次数**：Claude 账号页“用量”一节底部“重置次数和到期日”那一行的「在 claude.ai 查看」（右键菜单里的「在 claude.ai 查看重置次数」；`can.limit_resets`）运行 `cca limit-resets`，用账号自己的浏览器实例和出口打开 claude.ai 的用量页。这两个按钮打开前 cca 把账号邮箱放进剪贴板，要登录时粘贴（这些登录页不认网址里的邮箱参数）。Claude 的重置次数和到期日 cca 查不到（docs/dev/usage.md 里记着原因），所以总览上没有小票；ChatGPT 账号的次数和到期日直接显示。
- **提问会话**（PROTOCOL 4.6）：添加账号、换 key、删除账号、编辑账号表、配置路由器、配置本机 Clash 这些流程在 App 里问完：`ProcessSession` 开一个 cca 进程，fd 3 是答案管道（`CCA_PROMPT=1`），`FlowModel` 把 `ask` 事件变成页面，`FlowSheet` 显示。cca 不支持（`hello.prompt`）时走下面的终端交接。在 iOS 设备上登录的要几分钟，有自己的窗口（`PhoneLoginWindow`，页面同样是 `FlowContent`），主窗口照常用：docs/dev/ios-login.md「App 的登录窗口」。
- **客户端更新**（`ClientUpdatesPage`，PROTOCOL 8）：桌面 App 和终端里的 Claude Code、Codex、Antigravity 一页管，每行一张卡片，图标中性灰、固定宽度（桌面 App 是窗口，
  `kind=cli` 是终端），能装的才有「安装更新…」、要重新检查的才有「重新检查」。版本、能不能更新、为什么都是 cca 给的。侧栏这一行有新版本时右边写「N 个可更新」。
- **远程会话**（`RemoteSessionsPage`，PROTOCOL 9；cca 有 `hello.remote` 时侧栏才有这一页）：上面是开关（之后启动的会话可以重新接入）；
  「可以接入的会话」按机器分组（这台 Mac 在前），一行一个：状态点、哪个工具哪个账号，下面是内容简介（会话的标题，有才有），再是文件夹、开了多久，右边「接入」（右键可以只看；那台机器
  只让看时是「只看」），接不上的说原因；同一台机器的会话能拖着排先后（右键「上移」「下移」也行；记在 App 的设置里，新起的接在后面）；结束得了的会话（这台 Mac 上的，别的机器上 `can_end`、接得上的）那几行另有「结束…」（等于关掉它的终端；cca 先发同意事件，照它给的话问一句；
  要 `hello.remote_end`）；「已配对的机器」每行能改它对这台 Mac 的会话能做什么（查看和操作 / 只看 / 禁止接入）、取消配对（先问一句），
  标题上「显示配对码…」「输入配对码…」（cca 有 `hello.remote_share` 时叫「输入配对码或共享链接…」，没加入 Team 也能用）是提问会话。接入以后整页换成一块终端（`cca remote attach` 跑在 App 开的伪终端上，SwiftTerm 画；底色始终是黑的，不跟浅色、深色；铺到这一栏的左、右、下三边，不画圆角、不留白边，全屏时也是这个样子），
  上面一行说是哪个会话（下面一小行是哪台机器、哪个 Team、文件夹和内容简介，三种工具一样）、右边「全屏」「断开」（断开并关掉这一个）；「全屏」（显示菜单里「全屏显示远程会话」，⌘⏎）收起侧栏、页顶那一排和提示条，
  主窗口进系统的全屏、终端铺满（会话照全屏的终端排：PROTOCOL 9.3「全屏」），会话名写在窗口标题里，再按 ⌘⏎、工具栏的「退出全屏」退出（docs/dev/remote.md「界面 App」）。可以同时接着几个会话（最多 100 个）：开着终端时页顶多出一排，「会话列表」和每个终端
  各一格（终端那一格只写账号的短名字，名字一样的几个才补上分得开它们的那一项；内容简介、程序、文件夹在鼠标停上去的说明里），点哪个显示哪个（显示菜单里「下一个 / 上一个远程会话」，⇧⌘] / ⇧⌘[），别的照样接着；放不下时终端那几格横着滚（被挡住的一头淡出去，正显示的那一格总在
  看得见的地方，普通鼠标的滚轮也能滚），最右边「全部 N 个」列出所有开着的终端、选一个换过去；终端那几格能横着拖着换位置（别的格子让开，松手落下；
  右键「左移」「右移」也行；docs/dev/remote.md「界面 App」）；列表里已经接着的会话那一行是「已接入」「切换」，
  侧栏那一行说接着几个。换到别的页还接着，主窗口关了、退出 App 都断开。连接断了时接入端自己重新接上
  （终端里说一句，App 不用管）。会话自己结束、没重新接上时终端留着，
  上面说一句怎么了，可以「重新接入」「关闭」。看得见时 15 秒查一次列表。做法和坑在 docs/dev/remote.md「界面 App」。
  cca 有 `hello.remote_launch` 时还有「远程启动」（PROTOCOL 9.4）：最下面一节列出这台 Mac 上的模板（名字、工具、文件夹、参数，用不了的标出原因；账号不在模板里：对方起会话时从这台 Mac 上这个工具的账号里挑），
  「新建模板…」「修改…」是一个弹层（`RemoteTemplateSheet`：名字、工具、文件夹（「启动时选项目」，或者固定一个）、一行参数，原样交给 cca 拆：`--args-line`），「删除…」先问一句；
  cca 有 `hello.remote_dirs` 时模板下面是「授权目录」：对方启动时从它们里面选项目，「添加…」弹文件夹面板，「移除」只是不再授权、不动文件夹；
  「已配对的机器」里手机那一行多一个「允许远程启动」开关（cca 有 `hello.remote_launch_machines` 时电脑那一行也有；只让看、不让接入的停用、说原因；
  打开时 cca 先发同意事件），有允许的设备时那一节说一句启动器在不在跑。模板不定时查：这一页打开时、「刷新」、改过以后，列表里说的个数对不上时再查。
  反过来，配对过的另一台机器允许这台 Mac 远程启动时（cca 有 `hello.remote_launch_machines`，PROTOCOL 9.5），「可以接入的会话」里那台机器自成一组
  （没有会话也有），标题旁边「新建会话…」：弹层（`RemoteLaunchSheet`）里挑那台机器上的模板、在哪个项目里启动（模板没写文件夹的：现问那台机器，最近用过的在前，多的能按名字找）、用那台机器上的哪个账号（那台机器的 cca 3.7.10 起才挑）、要不要打开并行评审（`ReviewToggle`：那台机器上选好了由谁评审才有）、写一句开场白，起好了马上在这一页接入；没成的原因写在弹层里。
  cca 有 `hello.remote_share` 时还有「会话共享」（PROTOCOL 9.7，docs/dev/remote.md「会话共享」）：`can_share` 是 true 的会话那一行、接着它的终端上面有「共享…」，弹层（`RemoteShareSheet`，挑了什么、做到哪在 `RemoteShareDraft` 里）上面选
  「Team 里的设备」（勾几台、只能看还是能操作、多久）还是「Team 外面的人」（只选多久，「生成链接…」得到二维码和链接：总是只能看、只能一台设备打开），下面是正在共享给谁，各自能停。让对方操作、开链接时 cca 先发同意事件；做完了、没成都写在弹层里，弹层不关。
  正共享着的会话底下多一行（`RemoteShareStrip`：给了谁、能做什么、谁正在看，「停止共享」停掉这个会话的全部）。别人共享给这台 Mac 的不按机器分，都在最后一组「共享给你的」，那一行说是哪台机器的、到什么时候，有「不再显示」。链接只在内存里，复制的 60 秒后清掉。
  cca 有 `hello.schedule` 时标题下面能换到「定时任务」（`SchedulePage.swift`，PROTOCOL 9.8，docs/dev/schedule.md；选的记在设置里：`remote.view`）：「任务」（开关、什么时候、下一次，自动挑的现在会用哪个账号、为什么）、
  「最近的运行」（在做、在等你、做完了、没做成；开着的「接入」，结束了的「续接」；改动还没定的「合并」「不要了…」，要删时 cca 先发同意事件）、「推荐的任务」（cca 带着的，照值不值得排的先后，「添加…」照它填好）。
  新建、修改是一个弹层（`ScheduleTaskSheet`：填的东西在 `ScheduleDraft`，存的时候只交改了的几项；「看看会用哪个」列出现在自动挑的话用哪个账号、别的为什么不用），一次运行的详情是另一个（`ScheduleRunSheet`：时间、账号、分支、它说的全文）。
  什么时候跑、用哪个账号、做得怎么样都是 cca 说的，App 不算。看得见时和会话列表一起查（15 秒一次），改过以后、任务和运行的记录变了（`CcaWatcher` 的 `.schedule`）马上再查。
- **共享与同步**（`SharingPage`）的「Team」（`TeamsCard`，PROTOCOL 4.14；hello 有 App 认识的 `team` 时才有，`AppModel.teamAvailable`）：
  这台设备在的 Team 一个一张卡片（`TeamBlock`，和客户端更新页一个客户端一张一样：标题是身份牌和名字，右边是管它的操作；下面是状态、给了这台设备几个账号、浏览器服务），最后一张「加入或新建 Team」
  （「粘贴邀请链接…」「新建 Team…」）；管所有 Team 的「同步配置」「恢复默认别名…」在页标题右边（窗口窄时排到下面一行）。管理员的 Team 还没接上服务器时「部署到我的服务器…」，
  接上了展开「设备和账号」（设备、「复制邀请链接」——经剪贴板的机密标记、60 秒后清掉——、每台设备能用哪些账号、各个账号走哪个节点、移除设备），
  「更多」里「更新服务器、搬到别的服务器…」，管理员的「导出配置…」「导入配置…」（保存 / 打开面板；导入前 cca 列出会改什么、先问同意）「在终端里修改配置…」
  （cca 够新时才有：`hello.team_config`，`AppModel.teamConfigAvailable`），和退出 / 删掉这个 Team。加入、新建、部署、删掉（管理员）是提问会话（新建问名字和这台设备上哪些账号放进去，部署问服务器地址、SSH 用户和端口，密钥登录不了时问密码；
  删掉先问同意，再经 SSH 卸掉它的同步服务器，登录不了时问密码，卸不掉时问要不要照样删），成员退出、移除设备由 cca 先问同意；没有服务器的在终端里 `cca team hosted`。Team 有要处理的时侧栏这一行挂「Team 要处理」。
  3.6.0 以前这里还有维护者共享的账号的开关（`cca policy on|off`，看 `config.policy`）：3.6.0 去掉了，`config.policy` 总是关着的那一份，App 不读
  （PROTOCOL 4.12）。做法在 docs/dev/team.md。
- **共享与同步**的「浏览器」（`BrowsersPage.swift` 的 `BrowsersContent`，PROTOCOL 4.4b；hello 有 `browser_sync`、有账号能用专属浏览器（`can.browser`）时才有，`AppModel.browsersAvailable`；账号页「更多」里的「所有账号的浏览器」也到这里）：这台 Mac 上每个账号的浏览器是什么样的电脑、上次备份、自动同步，按工具分组、一个账号一行。行上改机型和系统、开关自动同步，
  别的在「更多」里（和账号页「浏览器」一节的是同一个 `BrowserMenu`：「在这台 Mac 上备份」只存在本机，和云端来回的是「立即同步」，在云端单独留一份的「存到云端」只有建 Team 的设备有）；页头「全部备份」（这台管的账号：`browser.owner` 不是 false 的）、「全部同步」（4.1.2 起，`hello.browser_sync_now`；以前的 cca 是一个「全部备份并同步」），「自动同步到云端」那张卡片一起开、一起关。怎么同步、谁的为准、备份和同步怎么分开见 docs/dev/browser.md「自动同步」。
- **账号风控**（`RiskPage`，docs/dev/risk.md）：「风险检测」（hello 有 `risk`、state 有 `risk` 时，`AppModel.riskAvailable`；账号页「账号风控」一节的「查看全部账号」到这里），
  「SafeGuard」（`SafeguardPage.swift` 的 `SafeguardContent`；hello、state 有 `safeguard` 时，`AppModel.safeguardAvailable`；账号页「SafeGuard」一节的「查看全部账号」到这里）：每个 Claude 账号今天、本周、本月、历史各触发过几次，
  正建议停一停的排在最前，提醒的开关（`AppModel.setSafeguardWarn`），触发以后怎么办；该弹的通知由 `SafeguardNotifier` 弹（弹过哪一次记在设置里：`SafeguardAlerts`，CcaKit），以及
  「Claude 墓碑」（`CemeteryPage.swift` 的 `CemeteryContent`；hello 有 `cemetery`、state 有 `cemetery` 时，`AppModel.cemeteryAvailable`）：最上面一张夜景（`CemeteryCard`），下面按套餐、按来源对比（`AppModel.cemeteryAxis`，点一组只看它：`cemeteryGroupID`），再是三个列表；
  每一行的「套餐」「来源」两个小胶囊点开就能标（`AppModel.markCemetery`，要 state 的 `cemetery` 有 `by_plan`）。
- **按 Team 筛选**（`TeamFilterMenu`，PROTOCOL 4.14）：加入了 Team 时侧栏、总览、菜单栏面板各有一个筛选（全部 / 某个 Team / 不在 Team 里的），
  改的是同一个选择（`AppModel.teamFilter`）；只管显示，账号表、启动器、排序都不跟着变。
- **API key**（PROTOCOL 4.10）：官方账号在“用量”一节、第三方 API 账号在自己的「API key」一节；「…」和右键菜单里有记录 / 更换、复制、删除记下的 API key。
- **终端交接**：在 `~/Library/Caches/local.cca.app/handoff/` 写 `.command`（bash，补 PATH，逐个加单引号运行 cca，结束等按任意键；系统自带的“终端”进程结束后默认留着窗口，按键后脚本用 AppleScript 关掉这个窗口；
  文件一开始就挪走再删掉，中途关窗口也不留下），App 发起的命令（登录、添加账号、配置路由器……）用系统自带的“终端”打开，账号的会话用用户选的终端打开（`TerminalApp.known`：系统自带的、iTerm2、Ghostty、Warp、WezTerm、kitty、Alacritty、Tabby、Rio、Hyper、cmux，
  在设置和账号页「终端」的下拉里选，没装的灰着不能选）。Termius、Wave 没有从外面运行命令的办法，是半自动：打开它、把命令放进剪贴板，用户粘贴运行。第三方终端 30 秒（`terminalGrace`）还没运行就收回脚本、问要不要改用系统自带的。放了一小时还没运行的会清掉。
  细节：`Handoff.systemTerminal` 默认是 true（cca 太旧、在 App 里问不了时的添加账号、配置路由器也走系统自带的）；没选过终端时用第一个装了的全自动第三方终端，都没有就是系统自带的。全自动的都运行同一份 `.command`：Terminal、iTerm2、Warp、WezTerm、Hyper、cmux 把文件交给它们（iTerm2 第一次会问要不要运行），Ghostty、kitty、Alacritty、Tabby、Rio 开新进程带参数（Ghostty、kitty 打开文件每次都要确认，Alacritty 不能打开文件，Tabby 每次运行前自己弹窗确认）。半自动（`Launch.paste`）是读过 Termius 10.4.0 的代码定的：外部链接只管登录、SSH、共享终端，新建本地终端只在它自己的菜单里；不用模拟按键（要辅助功能权限，App 是临时签名，焦点不对时命令可能敲进连着服务器的 SSH 会话）。
  关窗口：脚本按键之前趁自己还在跑认出窗口 id（结束的窗口还报着旧的 tty，新窗口会重用这个号），按键后等 shell 退出再关这一个（Terminal 发给自己的 Apple Event 不用授权，实测；窗口里有别的标签页时不关），“终端”没有别的窗口了就退出它；cca 够新（hello 的 `dock`）时再 `cca _dock-tidy <终端.app> <终端的进程号>`，去掉程序坞里它留下的图标。等着关窗口的是后台进程（setsid，经管道等脚本结束：按键、点关闭、^C 都算），最后把活交给 cca 的后台小 App 就退出：从这个窗口里起的进程都算“终端”的下属，还活着时重启的程序坞会把“终端”又加回去（docs/dev/desktop.md）。脚本开头 `mv` 自己，App 的 `reclaim` rename 同一个文件，只有一边成功：收回了的不会再跑一遍。
- **账号的终端会话**（`Handoff.session`）：账号页的「终端」（右键菜单也有）在选的文件夹里运行 `cca [codex] @账号`，结束后留在用户的登录 shell 里。
  这种工具的会话选好了由谁评审（`AppModel.sessionReviewer`）时，菜单里多一项「带并行评审打开」（下面也是那几个文件夹）：命令后面加 `--review`，只管这一次；侧栏账号的右键菜单也有。
  最近的文件夹记在 App 的设置里（最多 8 个，所有账号共用，第一次先选一个）。能不能开看 cca 给的 `can.cli`（要有 claude、codex 或 agy 命令）。

## 这套工具链的坑（Command Line Tools，Swift 6.4，SDK 27）

- **`@State` 编不过**：SDK 27 里它是宏，宏插件 SwiftUIMacros 只随 Xcode 提供。界面状态一律放在 `@Observable` 的 AppModel 里，视图里用
  `@Environment(AppModel.self)`，要绑定时在 `body` 里 `@Bindable var model = model`。只属于一个视图、随它一起没的状态（卡片的悬停、API key 那一行的
  `KeyReveal`）可以直接用 `State` 类型：`private let x = State(initialValue: …)`，读写 `x.wrappedValue`。同样别用 `@Entry`、`@Previewable`、`#Preview`、`@Animatable`。
  `@Observable`、`@ObservationIgnored`、`@Namespace`、`@Environment`、`@NSApplicationDelegateAdaptor` 能用。
- 没有 xcodebuild / actool / xcstrings：不用 asset catalog，图标用 `sips` + `iconutil` 生成 icns（`iconutil -o` 的文件名必须以 .icns 结尾）。
- 部署目标 macOS 26.0；只有 macOS 27 才有的放在 `if #available(macOS 27, *)` 里（`.pickerStyle(.tabs)`）。
- 编译用 `swiftc -parse-as-library -swift-version 5 -module-name cca`；默认参数里不能调用 `@MainActor` 的初始化方法（在非隔离的上下文里求值）。
- JSON：每个模型都写 `CodingKeys`（下划线的原名），不用 `.convertFromSnakeCase`（它连字典的键都改）；字段一律可缺可 null，类型不对当作没有；
  枚举是 `struct X: RawRepresentable`（不认识的值照样收）；数字整数、浮点都收。
- 图标的轮廓必须是系统的圆角方形（824 × 824，四周留 100，连续圆角 185.4），外面一个像素都不能画，否则 macOS 26 会把整个图标缩小、关进灰框。
  看效果要导出 `NSWorkspace.shared.icon(forFile:)`（系统实际显示的样子）。
- bash 3.2：非 ASCII 字符前的变量写 `${VAR}`（不然变量名会吞掉多字节字符的首字节）。
- 看界面用调试版的截图模式（上面“看界面”）：`ImageRenderer`、`cacheDisplay` 画不出玻璃和 AppKit 控件；`screencapture` 要“屏幕录制”权限，
  App 截自己的窗口（ScreenCaptureKit 的 `SCShareableContent.currentProcess`）不用。
