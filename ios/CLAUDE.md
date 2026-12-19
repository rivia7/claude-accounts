# iOS 上的 cca App（ios/）

先读 `docs/dev/ios.md`：阶段表和定下来的、和 Mac App 的对照、二维码里的链接（`cca-remote://pair?…`）、协议核心 `ios/CcaRemoteKit`、`ios/test.sh` 和 `tests/ios_kit.rs`、TestFlight。命令在根目录 CLAUDE.md 的「命令」。

配对、握手、记录、帧的格式是五份实现（辅助程序、`tests/kit/spec.rs`、网页端的 `core.js`、这里的 CcaRemoteKit、Android 的 `android/kit`），SwiftTerm 和 `macos/Vendor/SwiftTerm/` 是同一个版本：改的时候一起改，清单在 `.claude/rules/remote.md`。CcaRemoteKit、`tools/ccaguest`、`Tests/KitTests` 改了，Android 那一份跟着改（`.claude/rules/android.md`）。

传 TestFlight 之前：有用户看得到的改动就在 `ios/App/Model/WhatsNew.swift` 最前面加一条「更新了什么」（`n` 比上一条大 1，`date` 写上传那天；docs/dev/ios.md「新手引导」）。传完照实改 docs/dev/ios.md「TestFlight」里「最近传的构建」那一行（`/release` 照它判断要不要再传）。

## 和 Mac App 对齐
- iOS App 是 Mac App 在手机上的那一份：Mac App 有的页面、信息、提示、通知，手机上能做的都要做，样子、口径、说法照 Mac 的，Mac 改了 iOS 跟着改；手机上先有、Mac 也该有的（像结束在别的机器上远程启动的会话）同一次给 Mac 做上；iPhone 上加的、改的，Android 同一次照着做（`android/CLAUDE.md`）。差在哪、还没补的（只剩以前留下的，排好了先后）、做不了的见 docs/dev/ios.md「和 Mac App 的对照」：补上一项、发现新的差别就改它
- 补的先后：先修「两份对不上的」，再补〔界面〕（数据已经在手机上），再补〔数据〕（要电脑多放），最后是〔操作〕（要在手机上做的）
- 手机上没有 cca，数据只有两条路：配对的电脑封好放上来的账号状态（`status.rs` 的明文，remote.md「手机上的账号」）和会话的说明、帧。缺的在明文里加字段：只能加，旧手机不认的照没有；排进 `STATUS_BLOB` 的上限和少放的先后；不放邮箱、账号表的键、API key、服务器地址、带端口号的说明；成对修改见 `.claude/rules/phone-accounts.md`
- 手机上的操作只有接入（操作 / 只看；能操作的还能贴图片）、给会话起别名、远程启动、结束远程启动的会话、远程管理（电脑允许时：刷新用量、统计折合金额、开关远程会话和状态栏里的本次金额、换自动审查的等效模型、改别名、恢复默认别名、时区跟出口、调整顺序、重置额度、检测模型、改模型检测的阈值、改会话限制、换并行评审的账号、备份和恢复浏览器资料、换浏览器的配置、换代理中转，docs/dev/ios.md「远程管理」）。新的操作都在电脑那头执行：新的帧或请求只给能操作的配对（`bridge` 放行，只看的不放），电脑上照 cca 的同意（`consent`）问，不在手机上绕开 cca 的规矩（每次都要同意的，像重置额度、一起恢复默认别名：电脑上打开时说清楚每次在手机上问，手机照 cca 问的那几句问、点了同意才带上）。新功能在电脑上有操作的，照这几条同一次加进远程管理，不用另外问；超出这几条的（不经电脑上的 cca 执行的、给只看的配对的）先问维护者
- 口径只有一份：额度用完、在用、问题的先后照 cca 和 Mac 的 `Diagnosis`，电脑能算好放上来的（像 `exhausted`）不在手机上重算；拷贝的两份（`DeskArt`、`CostChart`、`Texts` 里的说法）对不上时以 Mac 为准，Mac 那份错了两边一起改
- 只有手机才有的（推送、两声提示音、捏合缩放、键盘上那一排键、演示模式）不算差距。改了界面对着 Mac 的同一页看：`ios/test.sh` 的演示模式截图 ↔ `macos/build.sh --debug` 的截图模式
