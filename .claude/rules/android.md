---
paths:
  - "android/kit/**"
  - "android/guest/**"
  - "ios/CcaRemoteKit/**"
  - "ios/tools/ccaguest/**"
  - "ios/Tests/KitTests/**"
  - "tests/ios_kit.rs"
  - "tests/android_kit.rs"
  - "tests/kit/phone.rs"
  - "docs/dev/android.md"
---

# Android 的协议核心、测试用的手机的成对修改

Android App 的协议核心 `android/kit`（Kotlin）是 `ios/CcaRemoteKit`（Swift）的另一份：一个文件对一个文件、名字一样，行为照 Swift 的（移植的约定见 docs/dev/android.md「结构」）。界面那一半（`android/app`）照 iPhone App 做的成对修改另记。

- remote.md、phone-accounts.md、launch.md、notify.md、cost.md 里写着 CcaRemoteKit 的那一处，`android/kit` 的同名 Kotlin 一起改（`Status.swift` ↔ `Status.kt`……）；Swift 新加的文件这边也加一个同名的
- 测试用的手机 `ccaguest` 两份，命令、参数、输出、退出码一样：`ios/tools/ccaguest` ↔ `android/guest` 的 `Main.kt`（`statusJSON`、`costJSON`、`netJSON`、`reviewJSON`、`launcherJSON`、`pushedJSON` 的键）；Android 的另有 `kit-tests`、`push-set direct`、`listen`
- 对照测试：`ios/Tests/KitTests` ↔ `android/guest` 的 `KitTests.kt`、`KitTests2.kt`（`ccaguest kit-tests`，一项对一项：Swift 那边加了一项这边跟着加，`tests/kit/phone.rs` 的 `KIT_CHECKS` 改成新的项数）↔ `tests/kit/phone.rs` 的 `against_the_spec`（出数据、核对两份写回的）；Android 那一份封配对消息用的设备名 `PHONE_NAME` ↔ `tests/android_kit.rs` 的 `Phone.name`
- 直推（Android 才有，没有对应的 Swift 文件；服务器的级别 4）：线上的格式（`push_set` 的 `env: direct`、`push_listen`、数据端口的 `listen`、`F_LISTEN` / `F_NOTE` / `F_ACK`、信箱的 `BOX_*`、`LISTEN_PING` / `LISTEN_IDLE`）：server/README.md「推送」的「直推」↔ 服务端（`remote.rs` 的 `route`、`box_*`，`remote/ops.rs` 的 `push_set`、`push_listen`，`relay.rs` 的 `listen`、`listen_frame`、`ack_ids`）↔ `tests/kit/relay.rs` 的 `F_LISTEN`…（`tests/web_relay.rs` 的 `app_guest_gets_direct_pushes`）↔ `Listen.kt`（`ListenFrame`、`Listener`）、`Client.kt` 的 `pushDirect`、`listen` ↔ `ccaguest` 的 `push-set direct`、`listen` ↔ `tests/android_kit.rs` 的 `direct_pushes_reach_the_phone`（只有 Android 跑，不进 `kit::phone` 的共用用例）、`kit/src/test` 的 `ListenTest`
- 手机的端到端用例在 `tests/kit/phone.rs`（iPhone、Android 共用，`Phone` 说测哪一份）：`tests/ios_kit.rs`、`tests/android_kit.rs` 只是各自编出、指给它 `ccaguest`，加用例两边的 `MODULE` 都加一行、都转给它（`android_kit` 的 `shared_cases` 查）。Android 的那几个在测试机上跑（`bash android/box.sh e2e`），这台 Mac 上的回归里是跳过的：改了 `android/kit`、`android/guest`、这几个用例或者协议的格式，提交前跑它
