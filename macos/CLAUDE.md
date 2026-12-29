# 界面 App（macos/）

App 只经 `macos/PROTOCOL.md` 写的接口和 cca 打交道：不读 `~/.cca` 里的文件、不解析中文、不在 Swift 里重算 cca 的规则。cca 那边的接口规矩在 `docs/dev/gui-contract.md`，改接口前先读。App 怎么搭的（进程、闸门、定时器、后台运行、终端交接、内核……）、界面的规矩、工具链的坑在 `macos/README.md`「结构」「界面的规矩」「这套工具链的坑」；各功能在 App 里的那一部分在 `docs/dev/` 对应的那一份（用量和套餐档位 usage.md、内置代理 local-proxy.md、配置向导和表单 onboarding.md、Team team.md、检查更新和 `cca gui` release.md）。这边加了、改了页面、字段、提示、通知、操作，iPhone、Android 同一次做好、一起测（根目录 CLAUDE.md「几端一起做」、`ios/CLAUDE.md`「和 Mac App 对齐」）。

## 命令
- `bash macos/build.sh [--version V] [--arch universal|arm64|native] [--debug] [--out 路径.app]` — 编 App（默认 `macos/build/cca.app`，版本号取 `cca` 的 VERSION）；`bash macos/test.sh [夹具目录]` — 契约测试（解码 cca 的真实输出；源码、架构、编译器都没变时用上次编好的）。只要苹果的命令行工具，不用 Xcode
- 看界面改得怎么样：`bash macos/build.sh --debug` 编出的调试版有截图模式（`CCA_GUI_FIXTURES=macos/Tests/Fixtures CCA_GUI_SNAPSHOT=目录`，各场景浅色、深色各一张 PNG 后退出；终端没有屏幕录制权限，`screencapture` 用不了）。菜单栏面板开没开脚本验证不了，要真人点

## 写法和坑
- 只有命令行工具：`@State` 是宏、插件只随 Xcode 提供，编不过，状态一律放 `@Observable` 对象（`@Environment`、`@Bindable`、`@Namespace` 可以用）；`@Entry`、`#Preview`、`@Previewable` 也不能用。部署目标 macOS 26，27 的 API 放在 `if #available(macOS 27, *)` 里。没有 actool：图标由 `macos/tools/make-icon` 画，Logo 的字形和颜色只写在 `Sources/CcaApp/LogoGlyph.swift`
- 界面的规矩（README「界面的规矩」）：以信息简洁易懂为主，不为装饰上色、画框（例外只有「Claude 墓碑」的夜景）；颜色只表达账号、状态和套餐档位；玻璃只给控件层；操作放在它作用的内容旁边，按钮只有几种样子（标题上的 `SectionAction` 和信息行的 `RowAction` 一个样子、弹菜单的 `.glassMenu()`、打开网页的 ↗、提示条里解决问题的 `.borderedProminent`）；各页共用一个版心
- 总览的界面文字不用“办公室、员工、工位、在忙、休息、回来”这类比喻的词，照实说（账号、在用、额度用完、几点恢复、未登录、账号不符）；`Office` / `Employee` 只是类型名
- 一处口径：账号的问题和先后只写在 `Diagnosis`（`Diagnosis.all`；账号页那句话 `Advice`、总览的 `Employee` 都取它）；新手引导、“下一步”只按 cca 给的状态说话（`Guide.swift`）；动画只看环境里的 `motionAllowed`（主窗口、菜单栏面板的根上 `motionScope` 各设一次），别在各处自己算
- 后台的活（定时查用量、出口检测、检查客户端更新）用 `CcaCommand.isBackground`（QoS utility，子孙进程都继承；`nice` 不改调度优先级，没用）。查一次用量要经账号的出口起工具的进程，不便宜：只查到期的账号（`UsagePolling`）；客户端更新睡到 cca 给的 `next_check_epoch`（间隔是 cca 的，App 不重算）
- 终端：App 发起的命令一律用系统自带的“终端”，用户选的终端只管账号页的「终端」；半自动的终端（Termius、Wave）只打开它、把命令放进剪贴板，不模拟按键（要辅助功能权限，焦点不对时命令会敲进连着服务器的 SSH 会话）
- 退出分两种（`AppExit`）：Dock 里的“退出”、⌘Q 只回到后台（内置代理的内核、定时检查都不停）；菜单栏面板和应用菜单的「退出」、更新后重新打开、注销关机、没有 Dock 图标时收到的退出请求才真的退出（有账号正在 iOS 设备上登录时先问，注销关机不问）；客户端更新等着「App管理」的权限时，别的进程发来的（系统设置的「退出并重新打开」）也照办，不然权限不生效
