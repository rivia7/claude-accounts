# Android 上的 cca App（android/）

先读 `docs/dev/android.md`：阶段表和定下来的、和 iPhone 的对照、测试机上的环境和版本、结构、测试。命令在根目录 CLAUDE.md 的「命令」。

- 只在测试机的 Docker 里编、测（`bash android/box.sh …`）：这台 Mac 上不装 JDK、Android SDK、Gradle。测试机的地址、钥匙只在环境变量或主检出的 `.env`（`CCA_ANDROID_BOX`、`CCA_ANDROID_SSH_KEY`），不进仓库；测试机上只动 `/srv/cca-android` 和名字以 `cca-android` 开头的镜像、卷、容器
- 依赖只用维护者同意的（docs/dev/android.md「依赖」），版本只写在 `gradle/libs.versions.toml`，加名单以外的先问；换了版本跑 `bash android/box.sh deps`，看一眼 `verification-metadata.xml` 新加的。不用 Google Play 服务（推送、扫码都不经 Google）
- `:kit` 是协议核心的第五份实现：纯 JVM 的 Kotlin，不碰 `android.*`，和 `ios/CcaRemoteKit` 一个文件对一个文件，行为照 Swift 的；格式改了五处一起改（`.claude/rules/remote.md`），和 iPhone 的成对修改见 `.claude/rules/android.md`（协议核心、测试用的手机、权限和发布）、`android-app.md`（App 的各页、推送、小组件、新手引导）、`android-terminal.md`（终端、会话列表、平板）
- 签名的钥匙不进仓库、不落测试机的盘，编译脚本里不写签名的配置；App 不备份、换机不迁移、不走明文的 HTTP；加权限、对外开放的界面同时写进 `tests/android_kit.rs` 的表、写清楚为什么
- 和 iPhone 对齐：iPhone 有的，Android 能做的都做，样子、口径、说法照 iPhone 的（iPhone 照 Mac）；新功能、改了的行为和 iPhone 同一次做好、一起测（根目录「几端一起做」），差在哪、只是 Android 做不了的写进 docs/dev/android.md「和 iPhone 的对照」。叫法照根目录 CLAUDE.md：说账号、额度写模型名，说程序写程序名
- 动了 `android/`：提交前跑 `bash android/box.sh test`、看 `android/build/shots/` 的截图；动了 `:kit`、`:guest`、`tests/kit/phone.rs`（或者 Swift 那一份、协议的格式）、App 的配对、存储、终端、`TestDriver`，再跑 `bash android/box.sh e2e`（也在模拟器里开真的 App）（对照测试和端到端只在测试机上跑，这台 Mac 上的回归里跳过）；改了 docs/dev/android.md 的阶段表
