---
paths:
  - "cli/src/cmd/remote/share.rs"
  - "cli/src/cmd/remote/member.rs"
  - "cli/src/cmd/remote/far.rs"
  - "cli/src/cmd/remote/link.rs"
  - "cli/src/cmd/remote/attach.rs"
  - "cli/src/cmd/remote/pair.rs"
  - "cli/src/cmd/remote/crypto.rs"
  - "cli/src/cmd/remote/manage.rs"
  - "cli/src/server/remote.rs"
  - "cli/src/server/remote/share.rs"
  - "cli/src/server/remote/ops.rs"
  - "tests/remote_share.rs"
  - "tests/kit/spec/vectors.rs"
  - "macos/Sources/CcaKit/Protocol/RemoteShare.swift"
  - "macos/Sources/CcaKit/Model/RemoteShareDraft.swift"
  - "macos/Sources/CcaKit/Model/ShareTexts.swift"
  - "macos/Sources/CcaApp/RemoteShareViews.swift"
  - "macos/Tests/ContractTests/RemoteShareTests.swift"
  - "macos/Tests/Fixtures/remote_share.json"
---

# 会话共享的成对修改

把远程会话里的一个会话共享给 Team 里的设备（只能看或者能操作）、给 Team 外面的人一个只能看的链接。怎么实现、怎么测见 docs/dev/remote.md「会话共享」；手机那一半（远程管理的四样、三端的界面和说法）在 `share-phones.md`，
帧、配对别的成对修改在 `remote.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改（`android.md`）。

- 守着的，别改松（每一条都有用例盯着：`tests/remote_share.rs` 的 `a_link_for_an_outsider`、`a_link_opened_by_the_book`、`the_other_side_breaks_the_rules`、`two_seats_for_a_link_and_a_stuck_host`、`a_link_from_a_hostile_host`、`teammates_prove_who_they_are`，`share.rs` 的 `a_link_is_view_only_whatever_the_file_says`）：
  给外面的只能看，由宿主说了算（`Given::of` 读到链接的一律当 view，`bridge` 照它转），不靠链接、服务器、对面的程序；共享的不写进 peers.json，没有命令把它变成配对；共享的不走局域网直连、不登记推送、看不到别的会话
- 转什么：新加的接入方 → 宿主的帧、宿主 → 接入方的帧，`link.rs` 的 `bridge` 里想清楚三种人各给不给：配对的（`owner`：能操作的）、共享给 Team 里的设备（不转 `RENAME`、`REVIEW_SET`、`END`，不给 `RENAMED`、`REVIEW`、`REVIEWED`）、
  打开链接的（`outside`：另外不给 `NOTIFY`、`TOPIC`、`PASTED`）↔ server/README.md「会话共享」↔ `the_other_side_breaks_the_rules` 的 `try_everything`；宿主认是谁在看的 `WHO` 0x24 只在这台机器上（子进程 → 宿主），对面发来的不转
- 输出里的序列：给 `outside` 的加 HELLO 的标志 16 `FLAG_SCREEN`（`local.rs`，只有 `bridge` 加）→ `host.rs` 的 `on_output` 只给 `Class::replayed`（`vt.rs` 新认一种序列时归哪一类，也就定了外面的人收不收得到）↔ server/README.md ↔ 那条用例的 `unseen`；
  反过来，接入那头不信对方：`attach.rs` 的 `Sieve`、`Side.link` ↔ iOS 的 `TerminalSession.noted`、`TerminalSurface.copied` ↔ Android `Terminal.kt` 的 `noted`、`TermView.clip`（`PushTest`）
- 作不作数：`link.rs` 的 `Standing`（每个子进程每秒自己看）调 `share::standing`，管着的那个进程另看（`Link::refresh`）：表里加了会改「能不能接着」的字段，两处都看它
- 名额：宿主的 `LENT_EACH` ↔ 服务端 `limits.rs` 的 `viewers_share`（都是 2，和配对的 4 分开算）↔ `host.rs` 的 `MAX_VIEWERS`（照前几个算）↔ server/README.md
- 会话的说明：给共享的是另一份 `share::doc`（Team 的多几样，链接的只有机器、程序、别名、时间），`dir_doc` 加了字段不会自己到共享的那里：要给的话两处都写 ↔ server/README.md ↔ `what_a_share_is_told`、CcaRemoteKit 的 `SessionInfo.watched`；
  给能操作的配对的 `share`、`shared`（`far.rs`）↔ `SessionInfo.canShare` / `shared`
- 线上的：`share_members`、`share_put`、`pair_open` 的 `share`、`relay_list` 的 `shares`、remote.json 的 `shares`、上限（`limits.rs` 的 `shares_sid`、`shares_dev`、`shares_max`、`SHARE_TTL`）：server/README.md「会话共享」「数据和上限」↔
  服务端 `server/remote/share.rs`、`ops.rs`（`RELAY_OPS_UNLISTED`）↔ `share.rs`（`PER_SESSION`、`LINK_MAX`、`TEAM_MAX` 不比服务器的大）；级别 6（`server::LEVEL`）↔ docs/dev/team.md「服务器要更新」
- 怎么证明自己：Team 里的设备握手前那一段（`member.rs`：`CR 04` / `CR 05`、签的那段字、`REFUSE_SHARE` 5、密钥 `share_secret`）↔ server/README.md ↔ `tests/kit/spec.rs` 和 `spec/vectors.rs` 的 `shared_with_a_member`（固定的数，照文档独立写的）；手机不是 Team 的设备，没有这一段
- 链接 `cca-remote://share?…`（和配对的只差开头）：`pair.rs` 的 `app_link` / 解它的那一段 ↔ CcaRemoteKit 的 `PairInvite.share` ↔ Android 清单的 intent-filter ↔ docs/dev/ios.md「二维码里的链接」；密文里宿主写的 `share`、两头的 `x` 和掺了它的密钥（`crypto.rs` 的 `Lent`、`Once`、`mixed`）↔
  `Crypto.swift` 的 `ShareOffer`、`LinkKey` ↔ `spec.rs` 的 `share_msg`、`link_secret`（固定的数：`vectors.rs` 的 `a_links_secret`、`crypto.rs` 的测试、`against_the_spec`）↔ server/README.md：链接和密文说的不一样，电脑（`open_link`、`pair.rs` 的 `pair_is_share`）和手机都要拒绝；网页端没有 `x`，打不开
- 核对码（`share.rs` 的 `member_id`，写全 16 位）：`say_mine` ↔ bash `remote_share` 的 `nums` ↔ PROTOCOL 4.2 ↔ 两个手机的 `DemoShares.controlDetail`
- 命令：`remote-share-find`、`-put`、`-link`、`-list`、`-drop`（参数、stdout、退出码 64、65）、`remote-pair-join` 的 `share\t…` ↔ bash 的 `remote_share`、`cmd_remote` 的 `unshare)`、`join)` ↔ PROTOCOL 9.7、9.2 ↔ `CcaCommand` 的 `.remoteShares`、`.remoteShare`、`.remoteShareLink`、`.remoteUnshare` ↔ `remote_share::terminal`、`in_the_app`
- 同意项 `remote_share`（范围 `会话:link`、`会话:设备,…:control`）：`cca` ↔ `ops.rs` 自己算的那一份 ↔ PROTOCOL 4.2 ↔ Swift 的 `ConsentItem.remoteShare`；hello 的 `remote_share` ↔ PROTOCOL 2.1 ↔ `HelloDoc.remoteShare` ↔ `Fixtures/hello.json`
- 列表：`remote list --json` 的 `can_share`、`shares`、`shared`（`manage.rs` 的 `list_doc`、`Given::row`）↔ PROTOCOL 9.1 ↔ `Protocol/Remote.swift` ↔ `Fixtures/remote_list.json`；`remote share 会话 --json` ↔ PROTOCOL 9.7 ↔ `Protocol/RemoteShare.swift` ↔ `Fixtures/remote_share.json`
- 存的：`~/.cca/remote/share/`（`shares.json`、访客的身份 `guest_ed25519`）↔ `CCA_DIR_PRIVATE` 的 `remote/share/**`（回归的 `P1=`、isolation.md）↔ `cca restore` 的 `--exclude` 和 `forget_all` ↔ Mac App 看它变没变的 `CcaWatcher`（PROTOCOL 1）
