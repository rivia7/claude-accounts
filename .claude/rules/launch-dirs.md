---
paths:
  - "cli/src/cmd/remote/dirs.rs"
  - "cli/src/cmd/remote/template.rs"
  - "cli/src/cmd/remote/launch.rs"
  - "cli/src/cmd/remote/start.rs"
  - "tests/remote_launch.rs"
  - "macos/Sources/CcaKit/Protocol/Remote.swift"
  - "macos/Sources/CcaKit/Model/RemoteLaunch.swift"
  - "macos/Sources/CcaApp/RemoteSessionsPage.swift"
  - "macos/Tests/ContractTests/RemoteLaunchTests.swift"
  - "macos/Tests/Fixtures/remote_templates.json"
  - "macos/Tests/Fixtures/remote_projects.json"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Projects.swift"
  - "ios/App/Views/LaunchSheet.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Projects.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/LaunchSheet.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/LaunchTexts.kt"
---

# 授权目录、启动时选项目的成对修改

远程启动的模板平常不写文件夹，起会话那时从这台机器的授权目录里选一个项目（4.2.8 起，维护者定的）。怎么实现、怎么测见 docs/dev/launch.md「在哪个文件夹里启动」；远程启动别的在 `launch.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改（`android.md`）。

- 授权目录整台机器一份，只在这台机器上加、去掉（`cca remote dirs`、Mac App）：手机、别的电脑只能在里面选。选来的由启动器自己核对（`dirs.rs` 的 `check`：授权目录本身、里面哪一层的文件夹；隐藏的、`..`、经符号链接跑到外面的不行），别信对方说的。模板写了文件夹的，对方换不了
- 授权目录里面的只在对方问的时候读（`projects`：一个目录一个线程，最多 `LIST_WAIT`）。`_gui state`、`template list`、启动器的说明、账号的状态里只看它在不在（`stat`）：打开的话 macOS 会问要不要允许读「文稿」这些文件夹，没人答就卡住
- 线上的格式：说明的 `p`（这时 `d` 只是一句「启动时选项目」）、问的那一帧 `{"v":1,"dirs":true}` 和回的 `roots`、`dirs`、`recent`、`more`、`part`、LAUNCH 的 `d`（`a` 后面、`rv` 前面）、`need_dir` / `bad_dir` / `no_roots`：
  server/README.md「启动器」↔ `template.rs` 的 `launch_doc`、`digest`，`launch.rs` 的 `Ask::parse`、`place`，`dirs.rs` 的 `Projects::doc` ↔ `far.rs` 的 `launcher_of`、`start.rs` 的 `FarProjects`、`refused_text` ↔
  CcaRemoteKit 的 `Projects.swift`、`Launch.swift`（`LaunchTemplate.pick`、`LaunchAsk` 的 `projects`、`dirOK`）↔ 两份 ccaguest 的 `projects`、`launch … --dir`、`launcherJSON` 的 `pick` ↔ 两份 KitTests、`tests/kit/phone.rs`、`tests/remote_launch.rs`
- 上限：路径 `dirs.rs`、`start.rs` 的 `PATH_MAX` ↔ `LaunchAsk.dirMax`；`dirs.rs` 的 `LIST_WAIT` 比 `start.rs` 的 `ANSWER_WAIT`、CcaRemoteKit 的 `LaunchWait` 短；问一次也算进了一次启动器（`launch.rs` 的 `JOIN_GAP`）：手机等 `joinGap`，`start.rs` 收到 `rate` 等够了再来一次
- 命令：bash 的 `remote_dirs`、`remote_template`（没写 `--dir` 时；一个授权目录都没有时顺带问一个）、`remote_allow_launch` 问的那段话 ↔ 辅助程序的 `remote-dirs`、`remote-projects`、`remote-launch --dir` ↔ `cca help`、两份 README ↔ PROTOCOL 2.1（`remote_dirs`）、9.1（`pick`）、9.4、9.5 ↔
  Swift 的 `HelloDoc.remoteDirs`、`CcaCommand`、`RemoteTemplatesDoc.dirs`、`RemoteProjectsDoc`、`RemotePeerTemplate.pick` ↔ 夹具 `hello.json`、`remote_templates.json`、`remote_projects.json`、`remote_list.json` ↔ 回归 11b3c、10g
- 分组和说法三端一样：Mac 的 `RemoteProjectsDoc.groups` ↔ 两个手机的 `LaunchProjects.groups`；`Texts` 的 `projectGroup`、`projectRow`、`projectsNote`；手机 `projectsFooter` 说的「远程启动」「添加…」↔ Mac App 那两处的字。选的用不了了（`bad_dir`、`no_dir`）：三端都再问一遍有哪些，原因留着，等人重新选
- 截图、调试：iPhone 的 `-screen launch-project|launch-projects`、`-test-dir` ↔ Android 的 `--es screen` 同名的、`--es dir` ↔ `ios/test.sh`、`android/box.sh` 的 `shots_on`（在模拟器里真的点进去选一个）↔ docs/dev/ios.md、android.md；真的 App 对着真的启动器：`a_launch_in_the_simulator` ↔ `a_launch_in_the_emulator`（box 那一头共用 `phone::ProjectOut`）
