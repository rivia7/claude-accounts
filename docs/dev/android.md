# Android App（`android/`）

iPhone App（ios.md）在 Android 上的那一份：和它一样是服务器上的访客（server/README.md「手机（访客）」），接入电脑上开着的远程会话、看配对的电脑放上来的账号。
维护者 2026-12-03 定的：做到和 iPhone App 一样，一个阶段一个阶段做，各自测好、各自提交；做齐以后加进根目录 CLAUDE.md「几端一起做」，以后的新功能四端一起做。

## 阶段

| 阶段 | 内容 | 状态 |
|---|---|---|
| A0 | 测试机上的编译环境（Docker）、`android/box.sh`、Gradle 的三个模块（`:kit` 先有 `Bytes.kt`，App 只有一页）、这台 Mac 上的静态检查 `tests/android_kit.rs`、这份文档 | 做完了（2026-12-03）：测试机上编过、单元测试过了、两台模拟器里截图看过 |
| A1 | 协议核心 `:kit`（和 CcaRemoteKit 一个文件对一个文件）、测试用的手机 `:guest`（`ccaguest`）；对着 `kit::spec` 核对，和真的服务器、真的 cca 端到端（在测试机上）；手机的端到端用例从 `tests/ios_kit.rs` 挪进 `kit::phone`，iPhone、Android 共用 | 做完了（2026-12-03）：`ccaguest kit-tests` 和 `ios/Tests/KitTests` 一项对一项，对着 `kit::spec` 都通过 297 项（`KIT_CHECKS`）；`bash android/box.sh e2e` 14 个都过（和 iPhone 共用的 8 个、静态的 6 个）；iPhone 那边照旧 8 个都过 |
| A2 | 服务器直接把通知交给 Android（不经 Google）：`push_set` 的 `env: direct`、取票的 `push_listen`、数据端口的 `listen`、每台手机一个信箱；服务器的级别 3 → 4（`SERVER_NEED` 还是 3）。Team 的服务器重新部署另外问 | 做完了（2026-12-03）：服务器那一半（单元测试、`tests/web_relay.rs` 的 `app_guest_gets_direct_pushes`）；`:kit` 的 `Listen.kt`（JUnit 的 `ListenTest`）、`ccaguest` 的 `push-set direct`、`listen`，`bash android/box.sh e2e` 15 个都过（多了 `direct_pushes_reach_the_phone`）。Team 的服务器还没升到级别 4 |
| A3 | App 的骨架：存储（Android 的密钥库）、扫码配对、会话列表 | 做完了（2026-12-03）：密钥库在 API 37、API 26 的模拟器里自检过；`bash android/box.sh test` 单元测试 32 个（`:kit` 12、App 20）、截图 17 张，演示的会话在两台模拟器里拖过（`drag_check`）；`bash android/box.sh e2e` 16 个都过（多了 `in_the_emulator`：模拟器里真的 App 经链接打开、配对、列会话、重开、取消配对）。和 iPhone 不一样的、往后放的见「App」 |
| A4 | 终端：WebView 里的 xterm.js 只管画，输入、按键条、缩放是原生的。第一个能用的版本 | |
| A5 | 签名、发布（GitHub Release 上的 `cca-android.apk`）、有新版本时提示 | |
| A6 | 账号的几页：总览、用量统计、折合金额、共享与同步 | |
| A7 | 远程启动、远程管理 | |
| A8 | 推送的客户端：前台服务一直连着每台配对的 Team 服务器 | |
| A9 | 平板的排法、键盘快捷键 | |
| A10 | 小组件 | |
| A11 | 新手引导、演示模式、「更新了什么」 | |
| A12 | 切到后台再回来这些；和 iPhone 逐项对照，然后加进「几端一起做」 | |

定下来的（维护者 2026-12-03，别重新讨论）：
- 范围：做到和 iPhone App 一样（不只是远程会话），分阶段
- 推送：不用 Google 的 FCM，也不接各家手机厂商的推送。App 在前台服务里一直连着配对的 Team 服务器，服务器把封好的通知直接交给它（国内的手机大多没有 Google 服务，推送网关也在国内）。要改服务器、升服务器的级别；重新部署每次先问
- 分发：签好名的 `cca-android.apk` 放在 cca 的 GitHub Release 上（名字固定，配对页、README 给同一个链接）；签名的钥匙只在维护者的 Mac 上，不进仓库，另外备份（丢了的话用户要卸载重装）
- 维护者有 Android 手机；装到真机上每次先问
- 编译环境在测试机的 Docker 里（维护者提的），这台 Mac 上什么都不装

Claude 提的、维护者没反对的：Kotlin + Jetpack Compose；minSdk 26（Android 8.0）；包名 `com.cca.remote`（和 iPhone 的一样）；界面只有中文；
终端用网页端那一份 xterm.js 5.5.0，在关得很严的 WebView 里只管画；协议核心是第五份独立实现（纯 Kotlin，不碰 `android.*`）。

## 依赖

维护者同意的名单（2026-12-03）。都写在 `android/gradle/libs.versions.toml`，只写已经用到的；名单以外的先问：
- AndroidX：core、activity-compose、lifecycle、navigation-compose、Compose（BOM）、webkit、glance（小组件，带着 WorkManager）、CameraX（扫码的取景）
- BouncyCastle（`bcprov-jdk18on`，MIT）：Ed25519、X25519（Android 13 以前系统里没有）
- ZXing core（Apache-2.0）：认二维码（不用 Google 的 ML Kit）
- kotlinx-coroutines（Apache-2.0）
- JUnit 4：只在测试机上跑的单元测试

CameraX 的 `camera-view`（取景框 `PreviewView`）带进来 appcompat 1.1.0（连着 fragment 那几个）、`camera-video` 和它要的 media3、guava，`camera-camera2` 带着 dagger：都是 CameraX 自己的依赖。
CameraX 的 Compose 取景（`camera-compose`）一样要整个 guava（JRE 的那一份），自己画取景框又要自己处理各种机器的旋转、裁切，所以用 `camera-view`；发布版经 R8 去掉用不到的。

Gradle 的依赖校验开着：`android/gradle/verification-metadata.xml` 记着用到的每个文件的 SHA-256，对不上就不编。换了版本跑 `bash android/box.sh deps` 重新生成，看一眼 git diff 里新加的是不是该加的；
`tests/android_kit.rs` 的 `verified` 查 `libs.versions.toml` 里的都在里面。只从 Google（只问它自己的那几个组）和 Maven Central 拿。

## 环境

这台 Mac 上不装 JDK、Android SDK、Gradle（也不用 Gradle 的 wrapper）：都在一台 Linux 测试机的 Docker 里，`android/box.sh` 从 Mac 上经 ssh 指挥它。
测试机要能用 docker、有 KVM（`/dev/kvm`：模拟器要），连得上 Google、Maven Central、Docker Hub。

测试机的地址、钥匙不进仓库（仓库是公开的）：`CCA_ANDROID_BOX=root@192.0.2.10`（连哪台）、`CCA_ANDROID_SSH_KEY=~/.ssh/某把钥匙`（可以不设，照 ssh 自己的配置）。
放在环境变量里，或者主检出根目录的 `.env`（`.gitignore` 里有它）：box.sh 只认这两行、只取值，不当脚本执行。

命令（`bash android/box.sh 命令`，用法也写在脚本开头）：
- `test`：build，再 shots
- `build [任务…]`：把 `android/` 和 `cca`（App 的版本号取它的 `VERSION`）打包送过去、编；默认 `:kit:test :app:testDebugUnitTest :guest:installDist :app:assembleDebug`（`TASKS`，`deps` 也照它），说单元测试过了几个。没编过时打出 Kotlin 的报错和日志的最后几十行
- `shots [api37|api26…]`：开模拟器、装上调试版，先让 App 把密钥库自己试一遍（不过就停），再截图，拿回 `android/build/shots/`（下面「测试」）。状态栏是演示模式（9:41、信号电量满），动画关掉，相机的权限先给了
- `e2e`：端到端（下面「测试」）：这台 Mac 上交叉编好辅助程序、测试程序，连同源码送过去，那头编 guest、调试版的 APK，开 api37 的模拟器，在和它共用网络的临时容器里跑 suite 的 `android_kit`，结果、日志、截图拿回 `android/build/e2e/`
- `gradle 参数…`：跑一次 gradle（看依赖树、单跑一个任务）
- `deps`：重新生成依赖的校验和，拿回仓库
- `image`：照 Dockerfile 建镜像（名字是 Dockerfile 的 SHA-256 前 12 位：改了它就是新镜像，以前的删掉）。头一次十分钟上下，日志在测试机的 `logs/`
- `status`、`clean`：测试机上属于这里的东西、全删掉

测试机上只动这几样（不装宿主的包、不改 crontab、不 `docker image prune`），一次只跑一个 box.sh（`flock`）：

| 东西 | 是什么 |
|---|---|
| `/srv/cca-android/` | `box.sh`（每次送过去的那一份）、`in/`（这次送来的源码）、`src/`（编的地方：照 `in/` 同步，编出来的留着下次用）、`out/`（拿回 Mac 的）、`logs/` |
| 镜像 `cca-android:<摘要>` | `android/docker/Dockerfile`：JDK 21、Android SDK、模拟器和两个系统镜像、Gradle，8 GB 多 |
| 卷 `cca-android-gradle` | Gradle 的缓存（下载的依赖、编译的缓存） |
| 卷 `cca-android-avd` | 模拟器的设备 api37、api26；调试版签名的钥匙（`ANDROID_USER_HOME`：每次编都用这一把，`adb install -r` 才装得上） |
| 容器 `cca-android-emu` | 截图、端到端时开的模拟器，用完就关 |

编的时候每次一个临时容器（`--rm`，最多 32 个核、32 GB），不留 Gradle 的守护进程，热的时候编一次二十几秒。

### 版本

| 什么 | 版本 | 在哪 |
|---|---|---|
| JDK | Temurin 21（Ubuntu 24.04），按摘要钉住 | Dockerfile 的 `FROM` |
| Android 命令行工具 | 22.0（`commandlinetools-linux-15859902`） | Dockerfile，SHA-256 |
| Gradle | 9.9.3 | Dockerfile，SHA-256 |
| SDK | platform 37.2、build-tools 36.0.0 | Dockerfile |
| 模拟器、platform-tools、系统镜像 | 建镜像时最新的（sdkmanager 不让挑版本，装了什么记在镜像里的 `/opt/android-sdk/installed.txt`）；系统镜像 Android 17（API 37）、Android 8.0（API 26），AOSP 的、不带 Google 服务 | Dockerfile |
| Android 的 Gradle 插件、Kotlin | 9.5.3、2.5.0 | `gradle/libs.versions.toml` |
| Compose BOM、activity | 2026.12.00、1.13.0 | 同上 |
| navigation-compose、lifecycle、kotlinx-coroutines | 2.10.2、2.11.0、1.9.0（lifecycle、协程写的是别的依赖本来就要的那一版） | 同上 |
| CameraX、ZXing core | 1.7.0、3.5.4 | 同上 |
| BouncyCastle、JUnit | 1.87、4.13.2 | 同上 |

换版本：改 Dockerfile 或 `libs.versions.toml`，跑 `bash android/box.sh deps`（依赖）和 `bash android/box.sh test`，改这张表。

### 坑（2026-12-03 搭环境时碰到的）
- 命令行工具 23.0 起 `sdkmanager` 换成了「Android CLI」：运行时从 Google 下载它自己的程序（不钉版本），默认把用到的命令报给 Google。所以钉在 22.0（还是 Java 写的那一个）；模拟器带 `-no-metrics -crash-report-mode never`
- Compose BOM 2026.12.00 要 compileSdk 37.1 以上：`compileSdk { version = release(37) { minorApiLevel = 2 } }`。Android 的 Gradle 插件 9.5 默认用 build-tools 36.0.0，缺了会在临时容器里自己下（下了也留不下）：`gradle.properties` 里 `android.builder.sdkDownload=false`，要的都装在镜像里
- 模拟器只照 `ANDROID_AVD_HOME`、`ANDROID_EMULATOR_HOME` 找设备（不看 `ANDROID_USER_HOME`）。硬删开着模拟器的容器会在设备目录里留下 `*.lock`，下次一开就退出：开之前删锁、`-read-only`（每次都是刚装好的样子），关的时候 `adb emu kill`
- 冷启动：API 37 二十几秒，API 26 十秒上下
- API 26 的 AOSP 镜像带的 WebView 是 58；xterm.js 5.5.0 用了 `?.`、`??`，要 Chromium 80 以上：终端只在 API 37 上测，App 运行时查 WebView 的版本（太旧时只是终端用不了，别的照用；真的手机上 WebView 随应用商店更新）
- targetSdk 35 起系统强制内容画到状态栏、导航栏底下（edge-to-edge）：每一页自己让开（`safeDrawingPadding`）

## 结构

```
android/
  box.sh                     测试机上编、测（上面「环境」）
  docker/Dockerfile          编译环境
  settings.gradle.kts        三个模块；从哪些仓库拿
  gradle/libs.versions.toml  依赖的版本；verification-metadata.xml：它们的 SHA-256
  kit/                       协议核心：纯 JVM 的 Kotlin，不碰 android.*
  guest/                     测试用的手机那一头 ccaguest
  app/                       界面（Jetpack Compose）
```

- `:kit` 是配对、握手、记录、帧的第五份实现（辅助程序、`tests/kit/spec.rs`、`server/web/core.js`、`ios/CcaRemoteKit`）：格式改了五处一起改（`.claude/rules/remote.md`）。
  一个 Swift 文件对一个 Kotlin 文件、名字一样（`Bytes.swift` ↔ `Bytes.kt`），行为照 Swift 的（像 `unb64` 不收没补齐的，Java 自己的解码收）；和 iPhone 的成对修改见 `.claude/rules/android.md`。
  Swift 的对照测试（`ios/Tests/KitTests`）一项对一项搬成 `ccaguest kit-tests`（`guest/` 的 `KitTests.kt`、`KitTests2.kt`），`kit::phone` 的 `against_the_spec` 拿 `kit::spec` 出的数据跑它；
  `:kit` 自己的 JUnit（`kit/src/test`）只测 Kotlin 这边才有的（像 Base64、十六进制的严格解码，`Listen.kt` 对着假的服务器）
- Android 才有、没有对应的 Swift 文件的：`Listen.kt`（直推：连着 Team 的服务器收通知，push.md「直推」；iPhone 的通知经推送服务）
- 移植的约定（Swift 改了照着改）：
  - Swift 的 public、internal 都是 public（guest 在另一个模块）；`init?(json:)` → 伴生对象的 `fromJson`，别的可失败的 init → `of(…)`；带原始值的 enum → `enum class X(val raw: String)` 加 `of(raw)`；
    带关联值的 → sealed class；只当命名空间的 enum → object；返回元组的 → 字段同名的小 data class（`AccountStatus.SlotReset`）
  - JSON 的值（`Json.kt`）：对象 `Map<String, Any?>`、数组 `List<Any?>`，整数是 `Long`、别的数是 `Double`，JSON 的 null 和没有一样是 null；Swift 的 `as? Int` 是 `jsonInt`（只认整数）。
    cca 给的数（美分、次数、token、百分比）用 `Long`，窗口大小、端口、个数的上限用 `Int`
  - 字数按 Unicode 码位（`scalarCount`、`prefixScalars`）；空白照 Unicode 的 White_Space（`isWhite`、`trimNL`）：Java 的 `isWhitespace`、`trim()` 和 Swift 的不一样（U+001C–001F、U+0085、不换行空格）；
    数字、十六进制只认 ASCII 的（`hexValue`，`Cost.kt` 里照 Swift 的 `Int(String)` 写的那个）：Java 的 `Character.digit`、Kotlin 的 `toIntOrNull` 还认全角的、别的文字里的数字
  - 线程：联网都是阻塞的，调用方放到 `kitIO` 上；`SerialQueue` 对 Swift 的串行队列，`mainExecutor` 是 Swift 的主线程（App 换成界面的线程，guest 是自己的一条），
    `monotonicClock` 是单调时钟（App 换成 `SystemClock.elapsedRealtime`）；时间、日历用 `java.time`（Swift 的 `calendar` 参数换成 `zone: ZoneId`）；
    Swift 的任务取消（`await` 抛 CancellationError）在这里是线程的中断：`Client.kt` 的 `pair` 每次联网回来看一眼（`stopIfInterrupted`），App 用 `runInterruptible` 跑它（`AppModelTest`、`:kit` 的 `PairCancelTest`）；
    收尾的 `pair_close` / `pair_drop` 发之前先清掉中断（Android 的 HTTP 看见中断就不收发了）
  - 平台的存储（钥匙串那几样）不搬：`RemoteStore` 由 App 实现（A3），guest 存在目录里（文件名和 `ios/tools/ccaguest` 的一样）
- `:guest` 是 `ccaguest`：命令、参数、输出、退出码和 `ios/tools/ccaguest` 一样（另有 `kit-tests`，直推的 `push-set direct`、`listen`），`tests/android_kit.rs` 的端到端用例（经 `kit::phone`，和 iPhone 共用）拿它当手机。
  JVM 上的命令行程序（`installDist` 出的启动脚本）：每条命令起一个 JVM（半秒上下），stdout、stderr 一律按 UTF-8 写；命令行参数 JVM 照 locale 解，所以跑的时候要 UTF-8 的 `LANG`
- 包名、App 的编号都是 `com.cca.remote`；桌面上的名字是 cca（和 iPhone 的一样）

### App
`:app`（`app/src/main/kotlin/com/cca/remote/`）照 iPhone App（`ios/App`）的分法，样子、口径、说法照它（成对修改见 `.claude/rules/android.md`）：
- `model/`：`AppModel.kt`（整个 App 一份，放在 `CcaApp` 里，进程活着就在：状态是一个 `StateFlow<AppState>`，界面只读它、只调它的方法；配对的几步、15 秒查一次、会话的先后都在这里）、
  `Backend.kt`（真的经 `:kit` 的 `RemoteClient`，演示的不联网）、`Demo.kt`（演示的数据，和 iPhone 的 `Demo.swift` 一样）、`Store.kt` 和 `Keystore.kt`（下面「存的东西、权限」）
- `ui/`：一页一个文件（`Welcome.kt` ↔ `RootView.swift` 的 `WelcomeView`、`Sessions.kt`、`Pair.kt`、`Settings.kt`）；`Root.kt`（Navigation Compose：会话列表 → 设置 → 开源许可，配对是盖在上面的一层，跟着 `AppState.pairing` 走）；
  `Texts.kt`（界面上的字，照 `Texts.swift`）；`Design.kt`（颜色、字号、几样小部件：照 iPhone 的样子，不用 Material 默认的）；`Glyphs.kt`（自己画的十几个图标，不带 Material Icons 那个大包）；
  `Scanner.kt`（CameraX 取景）、`Qr.kt`（ZXing 认，正的、反色的都认）
- `src/debug` 的 `TestDriver.kt`（iPhone 的 `TestDriver.swift`）：只在调试版里，`am start` 带的参数（`--es pair 链接`、`--ez demo true`、`--es screen 哪一页`……，说明在文件开头）让 App 自己走一遍、不点界面，
  说的话打到 logcat（标签 `cca-test`，先说 `run 记号`：读的只认那一句往后的，不靠 `logcat -c`，它时不时清不掉）；`src/release` 的那一份什么都不做

和 iPhone 不一样的、往后放的：
- 会话点进去还没有终端（A4），点了说一句「终端还没有做好」；首页只有会话列表（账号那几页 A6）；设置里还没有通知（A8）、帮助（A11）、远程管理的说明（A7）
- 排序：iPhone 是列表的编辑模式，Android 拖每一行右边的把手；两边都是不点「排序」也能长按一行拖。读屏：Android 用这一行的「上移」「下移」，
  「排序」按钮说双击以后做什么（「调整会话的先后」「结束排序」；iPhone 的提示是「拖动会话右边的把手调整先后」）。拖的时候列表刷新了不打断，
  放手时对上现在的列表（没了的去掉、新来的照它现在的位置插回去：`AppModel.kt` 的 `settled`）；拉下来刷新、开关、对话框是 Material 的样子
- 手机的名称默认「我的 Android 手机」（平板「我的 Android 平板」），不用系统里的设备名（常带着人名）；失败多了两句：密钥库用不了（`keystore`）、存不下（`store`）

### 版本号
`versionName` 就是 `cca` 的 `VERSION`（App 的编译脚本读仓库根 `cca` 里的那一行）。`versionCode` 照它算：主 × 10⁸ + 次 × 10⁶ + 修订 × 10⁴ + 测试版的号（正式版是 999）× 10 + 私有版的编号，
先后和 `ver_gt` 一样（测试版排在同一版的正式版前面，私有版 X.Y.Z.1 排在 X.Y.Z 后面）。次、修订号到 99，测试版的号到 998，私有版的编号到 9：超出了编译就报错（到时候换算法，只能往大里换：Android 不让 versionCode 往回走）。

### 存的东西、权限
- 不备份、换机不迁移：`allowBackup="false"`；Android 12 起这一句只关了云备份，换机时设备之间的迁移另由 `data_extraction_rules.xml` 一个不留。配对的密钥在 Android 的密钥库里，本来也带不到别的机器上
- 不走明文的 HTTP（`usesCleartextTraffic="false"`）
- 配对表（`peers.json`）、封好的密钥（`secrets.json`：这台手机在每台服务器上的身份、每个配对的密钥，各自 AES-256-GCM 封过，附带的数据是这一项的键，对调、改过的开不了）在 App 的 `noBackupFilesDir/remote/`，
  写的时候先写临时文件、落盘再换名。封的钥匙在 Android 的密钥库里（`cca.remote.store`）：取不出来，不要求屏幕解着锁（以后的前台服务锁屏时也要用），卸载时系统一起删。开不了的当没有：身份重新生成、那台电脑说缺少配对的密钥
- 设置（深浅色、手机的名称、会话的先后）在 SharedPreferences 的 `cca` 里
- 要的权限、对外开放的界面写在 `tests/android_kit.rs` 的 `PERMISSIONS`、`EXPORTED`，说清楚为什么（装的时候、系统设置里用户看得到）：联网；相机（扫码，只在配对那一页、要扫的时候才问，拒绝两次以后系统不再弹，App 让去系统设置里开；没有相机、不给都能「粘贴」）。
  对外开放的只有 `MainActivity`，也接配对链接（`cca-remote://pair?…`，`singleTask`）：先问一句再配（和 iPhone 一样），转屏、换深色重建时不再处理同一个链接

### 图标
自适应图标（Android 8.0 起都是）：底是白、往下一点点灰（`ic_launcher_background.xml`，和 `macos/tools/make-icon` 画的一样）；前景是照 `server/web/logo.svg` 原样抄的字形，缩到 0.42 放在中间
（看得见的那块里字形的宽占一半多，和 iPhone、网页端的图标一样）；Android 13 起的主题图标用同一个字形的单色那一份。`tests/android_kit.rs` 的 `same_logo` 查它们和 logo.svg 一样。

## 测试
- 这台 Mac，回归每次都跑：`cd cli && cargo test --profile kit -p cca-tests --test suite -- android_kit`。只读文件，不用 Java、不连测试机：版本钉死、依赖的校验和、没有钥匙和真实的地址、App 的清单、图标，
  `kit::phone` 里共用的用例 `tests/ios_kit.rs`、`tests/android_kit.rs` 都登记了（`shared_cases`）
- 测试机：`bash android/box.sh test`，编、单元测试（JUnit：`:kit` 的，其中 `PairCancelTest` 对着本机的假服务器（HTTPS，证书是 keytool 现做的）在等电脑回话时中断配对：不存配对、发 `pair_close`；
  App 的 `StoreTest` 换一把普通的 AES 钥匙测封、开、对调、改过、换了钥匙，`TextsTest` 界面上的字，`QrTest` 照相机交来的样子拼一帧认二维码，
  `AppModelTest` 取消配对时那条线程被中断、拖完的先后（对上刷新过的列表、记进设置、演示的不记）），
  再开 api37、api26 两台模拟器：先让 App 把真的密钥库试一遍（TestDriver 的 `--es selftest store`：封了能开、换了实例还能开、对调的开不了、重开以后身份不变，不过就停），再截演示的数据的每一页
  （欢迎页、会话列表、排序、配对的几步、设置、开源许可；api37 另有深色的三张、系统画的启动器图标，api26 四张），
  最后拖几下演示的会话（`drag_check`：uiautomator 找到那几行，`input swipe` 拖排序时的把手、连着三次；api37 再不点「排序」长按一行拖，
  `input motionevent` 要 Android 11 起；每次拖完 App 说出先后（TestDriver 的 `--ez order true`），不对就停）。回归不跑它（要测试机）：动了 `android/`，提交前跑一遍、看截图
- 端到端：`bash android/box.sh e2e`（几分钟）。这台 Mac 上照测试机的芯片交叉编好辅助程序、`cca-test`、`suite`（musl，和 `tests/linux.sh` 一样的编法），连同源码送过去；
  那头编 `ccaguest`（`:guest:installDist`），在临时容器里跑 `suite --module android_kit`：`kit::phone` 里和 iPhone 共用的 8 个（对照 `kit::spec`，两份通过的项数都要正好是 `KIT_CHECKS`；配对、列会话、接入、敲键、只看、
  结束会话、远程启动、远程管理、推送、账号的状态），Android 才有的直推 `direct_pushes_reach_the_phone`（写在 `tests/android_kit.rs` 里，用 `kit::phone` 的 `Guest`）；
  真的 cca（送去的辅助程序）、真的服务器（`kit::relay`），手机那一头是 `ccaguest`（`CCA_ANDROID_GUEST` 指给它；没有时这 9 个跳过，所以这台 Mac 上的回归里它们是跳过的）。
  再加模拟器里真的 App：`in_the_emulator`（`CCA_ANDROID_APK` 指着调试版，没有时跳过）。suite 的容器和模拟器的容器共用网络（`--network container:`），`adb` 连得上它；App 经 `adb reverse` 连 suite 在 127.0.0.1 上起的服务器。
  每次先卸载再装；配对链接像别的 App 那样打开（系统照清单交给 App，停在「先问一句」，问的是链接里写的那台电脑），再经 TestDriver 配对、
  列会话（电脑上记着的是 App 的默认名字；box 把会话的说明封给新配的手机要一会儿，重开 App 查到为止，最多 30 秒），关掉重开配对还在，密钥库自检，取消配对后服务器上没了；
  列着真会话的那一页截一张（和 shots 一样先关掉动画、状态栏用演示模式）。结果、日志、截图拿回 `android/build/e2e/`（`results.tsv`、`logs/`、`out.log`、`shots/`）。动了 `android/kit`、`android/guest`、`tests/kit/phone.rs`、协议的格式，或者 App 的配对、存储、TestDriver，提交前跑

## 签名和发布（A5，还没做）
打算这样：APK 在测试机上编成不签名的；签名在测试机上一个不联网（`--network none`）、用完就删（`--rm`）的临时容器里做，钥匙经 ssh 的标准输入送进容器的内存盘（不落测试机的盘），
`apksigner` 签好，再开一个容器核对签名，证书的摘要写在这里。钥匙在维护者 Mac 的 `~/.ssh` 里（权限 600），另有离线的备份。
放不放进 `release.sh`、Google 的开发者验证（2027 年起在各国推行：没验证过的开发者的 App 在带 Google 服务的手机上装不了）到时候问维护者。
