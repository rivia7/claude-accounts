---
name: release
description: 发布 cca 的新版本（正式版或测试版）：逐个提交说清这次发什么、定版本号、写更新说明、提交、发布前检查、在后台跑 release.sh、发布后核对、清理已经合进去的本地分支和 worktree；上一个 TestFlight 构建以后 iOS App 改过的，顺带传 TestFlight，传完经 App Store Connect 的 API 处理好（出口合规、测试内容、内部和公开测试组）。只由维护者输入 /release 触发。
argument-hint: "[版本号，比如 3.7.3 或 3.8.0-beta.1] [GitHub 上的更新说明]"
disable-model-invocation: true
---

# 发布 cca

规矩在根目录 CLAUDE.md 的「发布」；release.sh 每一步做什么、测试版的「先发后验」怎么做，在 `docs/dev/release.md`；TestFlight 在 `docs/dev/ios.md`「TestFlight」（传完以后经 API 做的那几步在它的「经 App Store Connect 的 API」）。这里是照着做的顺序。

只在维护者这台 Mac 上才有的（提交和打 tag 用的身份、推送用的凭证、签名密钥，传 TestFlight 的那台测试 Mac 怎么连、钥匙串怎么解开；它的登录密码和 App Store Connect 的 API 密钥在 `.env`，见第 3 节）不在仓库里，在维护者的发布笔记里（auto memory 的 `releasing-cca`、`test-mac-testflight`）。读不到就停下来问。

## 1. 先说定发什么

- 参数里有版本号就照它；没有的话，正式版只加补丁号（3.7.2 → 3.7.3），测试版写成 `X.Y.Z-beta.N`。
- 跑 `bash .claude/skills/release/testflight-check.sh`，照「传不传 TestFlight」那一节定这次传不传。
- 列出这次要发的每个提交、各改了什么（「这次发哪些提交」那一节），放进下一条那句确认的话里。`/release` 后面写了版本号的也先贴出这一段；里面有维护者可能没想到要带上的（别的会话的提交、和这次无关的改动）就停下来问。
- 发布会推送、在 GitHub 上建 release，撤回麻烦。先贴出上面那段提交的简介，再用一句话说出版本号、种类（正式版 / 测试版）和传不传 TestFlight（带上为什么，比如「iOS App 改了远程会话的全屏显示，这次也传 TestFlight」「iOS App 没改，不传 TestFlight」），等维护者回一句点名这个版本的话（比如「发布 3.7.3」）再往下走；`/release` 后面已经写了版本号的，就算点过名了。TestFlight 照这一句定：维护者说不传就不传。
- 「先发后验」只给测试版，而且只在维护者要求时用。
- 私有版（版本号多一段编号，像 3.8.13.1，发到私有仓库）：在私有仓库的检出里跑 `CCA_RELEASE_PRIVATE=编号 ./release.sh "更新说明"`，`VERSION`、`ReleaseNote` 都不改（docs/dev/release.md「私有版」）：第 2 节的第 2、3 步跳过，推送试的是 `git push --dry-run private HEAD:refs/heads/main`；第 4 节核对私有仓库（`gh release list -R 私有仓库`），附件只有 4 个（没有 `install.sh`、`cca-hub-install.sh`、`cca-android.apk`），本地不留这个 tag；不传 TestFlight（手机上的 App 只照公开仓库编）。

## 2. 发布前

1. 没有别的 release.sh、regress.sh 在跑：会话开始时 `tree-status.sh` 报过，再看一眼 `ps -axo pid,etime,command | grep -E '[r]elease\.sh|[r]egress\.sh'`。从现在到发布完，不改这份检出：release.sh 在回归跑完后才拷 `cca`，中途改的会进一个不含它的 tag。
2. 改 `cca` 里的 `VERSION`；上一个正式版以后 Android 的 App 改过（`git diff v<上一个正式版> HEAD -- android`，除了 guest、单元测试、调试版的、`box.sh`、`docker`、说明），`ANDROID_APP` 也改成这次要发的正式版的号（测试版写它要变成的那个正式版：3.9.7-beta.1 写 3.9.7；release.sh 查，docs/dev/android.md「新版本的提示」），同时在 `android/app/src/main/kotlin/com/cca/remote/model/WhatsNew.kt` 的 `WhatsNew.all` 最前面加一条 Android 的「更新了什么」（`version` 写同一个号，照上一个正式版以后 App 改了什么写；`tests/android_kit.rs` 查，docs/dev/android.md「新手引导」）；在 `macos/Sources/CcaKit/Model/WhatsNew.swift` 的 `WhatsNew.all` 最前面加这一版的 `ReleaseNote`（标题平实，不写「正式版」；看看新手教程 `Guide.swift` 的 `TutorialCard` 要不要跟着改）。要传 TestFlight 的，再在 `ios/App/Model/WhatsNew.swift` 的 `WhatsNew.all` 最前面加一条手机上的「更新了什么」（`n` 比上一条大 1，`date` 写上传的那一天，一般就是今天；照检查脚本列出的提交写用户看得到的，见 docs/dev/ios.md「新手引导」），跑 `bash ios/test.sh --build` 看编得过。然后跑 `bash macos/test.sh`：更新说明的用词、版本先后在这里查，用正常优先级跑。
3. 提交：功能是一个提交，发布另一个（只改 `VERSION` 和 `ReleaseNote`，传 TestFlight 时加上手机的那一条；标题照以前的写成 `cca X.Y.Z：一句话`）。工作区要干净：`git status --porcelain` 有任何输出，release.sh 都不跑。
4. 核对：这次加进来的行里没有真实的 IP、节点名、邮箱；提交和 tag 的身份对（见发布笔记）；签名密钥在、权限是 600、和 `cca` 里的 `RELEASE_KEY` 是一对；四个目标都装了（在 `cli/` 里看 `rustup target list --installed`）；`git push --dry-run origin HEAD:refs/heads/main` 能过；公开版：`bash android/box.sh release --check` 说钥匙对、测试机连得上（Android 的安装包要在测试机上编、签，docs/dev/android.md「签名和发布」；连不上就停下来问，不发）。

## 3. 跑 release.sh

- 放到后台跑 `./release.sh "更新说明"`（环境照发布笔记），约 20–25 分钟，大半是回归；最后那一行出来后可能还要停一两分钟，别杀它。
- 在哪个分支、worktree 里跑都行：推的是编附件的那个提交，推到 `main`。
- 没过：看停在哪。附件做好以前的（编译、单元测试、回归、签名）什么都没留下，照它说的那一句修，修好后从头再跑。推送、打 tag、建 Release 没成的，它已经每隔 20 秒试过 6 次，附件留着：把它说的原因弄好，再照它最后给的 `./release.sh --resume 目录` 接着发（环境照发布笔记），别从头再跑（docs/dev/release.md「最后一段」）。
- 中途要停：停掉以后用 `git ls-remote origin refs/heads/main 'refs/tags/v<版本>'`、`gh release list` 看 GitHub 上留下了什么。停在最后一段的可能已经推了 `main`、tag，或者有一个没公开的草稿：接着发就补齐；不发了的，问过维护者再删。
- 要传 TestFlight 的，release.sh 跑起来以后就去传（它不动工作区，两件事可以同时做）：
  - 测试 Mac 的登录密码（解开钥匙串用）从主检出（`git worktree list` 的第一行）根目录的 `.env` 读：`TEST_MAC_PASSWORD=密码` 那一行，等号后面到行尾都算（外面有一对引号的去掉）；`.env` 不进 git、权限 600，只读这一项，不 `source` 它，密码不进命令行、环境变量，不打印。没有这一行时问维护者（问到的不存）。
  - 照发布笔记把测试 Mac 上那一份换成发布的那个提交（`git archive`，不拿工作区）。
  - 签名、上传用 App Store Connect 的 API 密钥（`.env` 里 `ASC_KEY_ID` 那三项，见 docs/dev/ios.md「经 App Store Connect 的 API」），不靠测试 Mac 上 Xcode 登录着的账号：在这台 Mac 上跑 `cli/target/release/cca-core testflight-key --env 主检出/.env --out 临时目录/asc`（它只查这三项、不打印；不认这条子命令的，先在 `cli/` 里 `cargo build --release --locked`），`scp -rp` 到测试 Mac 的主目录下，再跑 `bash ios/testflight.sh --asc 那个目录 --upload`；传完（成没成都一样）删掉测试 Mac 上和本机的那一份。`testflight-key` 说 `.env` 里没有这三项的，照旧跑 `bash ios/testflight.sh --upload`；带 `--asc` 传不成、说的是密钥的（角色不够、没有权限）的，照旧不带 `--asc` 再传一次，把密钥那句告诉维护者。
  - 没传成（像测试 Mac 上 Xcode 的账号掉了）不挡发布，照实告诉维护者。

## 4. 发布后

- `git rev-parse v<版本>^{commit}` 和 HEAD、origin/main 是同一个；`gh release list` 里正式版是 Latest，测试版是 Pre-release。
- 下载 7 个附件核对：`install.sh` 和仓库里的一字节不差，`cca-android.apk` 和 `android/build/release/cca-android.apk`（release.sh 验过签名、在模拟器里开过的那一份）一字节不差；`cca.sig` 在 `cca-release` 命名空间里验得过，`cca-app.zip.sig` 在 `cca-app` 里验得过、在 `cca-release` 里验不过；下载的 `cca` 在一个空的 HOME 里运行 `cca _gui hello`，报出新的版本号。
- 传了 TestFlight 的：
  - `upload.log` 最后是传成了、没有警告；在 `docs/dev/ios.md` 的阶段表里记下第几个构建，照实改「TestFlight」里「最近传的构建」那一行（构建号、从哪个提交编的），提交（`docs/dev/ios.md：第 N 个 TestFlight 构建（构建号，「更新了什么」第 n 条）`）、推送；再跑一次检查脚本，结论应该是「没有」（发布的提交在传了以后又改了会编进 App 的文件，就再传一次）。
  - 有 API 密钥的，传完以后 App Store Connect 上的那几步经 API 做：放到后台跑 `cli/target/release/cca-core testflight-finish --env 主检出/.env --build 构建号 --notes ios/App/Model/WhatsNew.swift`。它等构建处理完（最多一小时），把「测试内容」写成手机上最新的那条「更新了什么」，答出口合规，加进内部测试组，再交外部测试的审核、加进外部测试组（用公开链接的测试者在里面），审核最多等 3 分钟。退出码 0：stdout 的两行（「可以装了：…」、外部测试组那一行）照实告诉维护者，外部还在审的，说审过了用公开链接的人才装得到、过一会儿再跑一次同一条命令看；2：还没处理完，再跑一次同一条命令接着等；1：停下来了（像外部测试的审核没过、网页上的「测试信息」没填、要在网页上答一次出口合规），照它说的告诉维护者。
  - 没有密钥的：告诉维护者 App Store Connect 处理完以后，在网页上答出口合规、把构建加进外部测试组，再从 TestFlight 装。
- 没传 TestFlight 的（这次不用传、没传成），在报告里说一句为什么。
- 正式版发了以后，这一版之前的测试版，问过维护者再删（`gh release delete <tag> --yes --cleanup-tag`、`git tag -d <tag>`）。
- 改过 `server/` 的：Team 的服务器要在维护者 `cca update` 之后重新部署，先问。
- 改动要发版才会到已经安装的机器上，维护者自己的 Mac 也一样：请维护者自己运行 `! cca update`。

## 5. 清理本地分支和 worktree

第 4 节都核对完（传了 TestFlight 的，`docs/dev/ios.md` 那个提交也推送了，`testflight-finish` 也跑完了：它用的是这份检出里编的 `cca-core`）以后，清掉已经合进去的。只动本地：不删远端的分支，不碰 tag（测试版照第 4 节问过再删），不动 stash（几个 worktree 共用一个）。

1. `git fetch origin`，对照 `origin/main`（私有版对照私有仓库的 main：`private/main`）。
2. 主检出（`git worktree list` 的第一行）的 main 落后时快进：没有未提交的改动（`git -C 主检出 status --porcelain --untracked-files=no` 是空的）才 `git -C 主检出 merge --ff-only origin/main`；有别人的改动就不动，在报告里说一句。
3. 别的 worktree 一个一个看，三条都满足才删：
   - HEAD 已经在 `origin/main` 里（`git -C 那个 worktree merge-base --is-ancestor HEAD origin/main`）；
   - 工作区干净，连没跟踪的文件也没有（`git -C 那个 worktree status --porcelain` 是空的；被忽略的编译产物会跟着删）；
   - 没有别的会话在用（这次会话自己不算）：没有 Claude Code、Codex、agy 的进程的工作目录在里面（`lsof -d cwd`，同 `.claude/hooks/tree-status.sh`），没有回归、发布在里面跑，最近 30 分钟写过的 Claude Code 会话记录（`~/.claude/projects/` 下这个项目的 `*.jsonl`，最后几行的 `cwd`）也不落在里面（进程的工作目录常常是主检出，shell 实际在哪要看会话记录）。拿不准的留着，在报告里问。

   删的时候先 `git worktree remove 路径`（不加 `--force`：有改动它不删），再 `git branch -d 分支`（没合进去的它不删）。自己正在里面的（比如这次发布用的 worktree）最后删，删以前先把工作目录换到主检出。都删完跑一次 `git worktree prune`。
4. 没有 worktree 的本地分支：`git branch --merged origin/main` 里除了 main 的都 `git branch -d`。没合进去的不删（`-D` 只在维护者点名时用），在报告里列出来：比 `origin/main` 多几个提交、最后一个提交是什么。
5. 报告：删了哪些 worktree、哪些分支；留下的各是为什么（没合进去、有没提交的改动、有会话在用）；主检出现在在哪个提交。

## 这次发哪些提交

- 范围：上一个发布到 HEAD。上一个发布照 GitHub 上最新的那个 release（`gh release list --limit 1 --json tagName --jq '.[0].tagName'`，测试版、正式版都算；私有版用 `-R 私有仓库`）；本地没有那个 tag 就 `git fetch origin tag v上一个版本 --no-tags`。提交列表是 `git log --reverse --format='%h %s' v上一个版本..HEAD`；还没提交、要一起发的改动另算一项，标「待提交」。
- 一个提交写一两句：改了什么，谁看得到（命令行、Mac App、iPhone、Team 的服务器），只动了测试、文档、发布流程的照实说。照提交说明和 `git show --stat 提交` 写，说不清的看 diff，别照标题猜。别的会话的提交、合进来的也列上，说明是一起发出去的。
- 写更新说明（Mac 的 `ReleaseNote`、手机的「更新了什么」）时照这一段挑用户看得到的。

## 传不传 TestFlight

`testflight-check.sh` 从 `docs/dev/ios.md`「TestFlight」里「最近传的构建」那一行读出上一个构建是从哪个提交编的，列出那以后改过、会编进 iOS App 的提交和文件（`ios/` 下除了测试、脚本、文档的，加上 Xcode 工程从 `ios/` 外面拿的：Logo 的字形、SwiftTerm 的核心、换掉图形协议的脚本），最后一行是结论：

- 「没有」：不传。
- 「有」：传。看一眼列出的提交：全是只改注释、只给测试和截图用的（像演示模式截图用的 `-screen`），可以不传，在第 1 节那句话里说清楚；手机要读的格式（账号状态的明文、帧、配对）跟着这一版 cca 改了的，一定要传，旧的构建读不了。
- 「判断不了」（那一行没了、读不出提交、提交不在现在的历史里）：当作要传，传完把那一行照实写好。
