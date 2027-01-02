---
paths:
  - "cli/src/cmd/usage.rs"
  - "cli/src/cmd/usage/**"
  - "cli/src/cmd/keyshare.rs"
  - "cli/src/cmd/presence.rs"
  - "cli/src/cmd/remote/status.rs"
  - "macos/Sources/CcaApp/UsageCard.swift"
  - "macos/Sources/CcaKit/Protocol/Usage.swift"
  - "macos/Sources/CcaKit/Model/Scheduler.swift"
  - "macos/Tests/ContractTests/UsageSyncTests.swift"
  - "ios/App/Views/UsageViews.swift"
  - "ios/App/Model/Pages.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Status.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Status.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/UsageViews.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Pages.kt"
  - "tests/presence.rs"
---

# 额度在 Team 的设备之间同步的成对修改

Team 给的官方账号，哪台设备查到了额度就自动给别的设备，没登录、没装工具的设备上一样看得到（三种工具一样）。怎么实现、怎么测见 docs/dev/usage.md「额度同步」；手机上账号的别的部分见 `phone-accounts.md`。

- **线上的格式**：`usage/sync.rs` 的 `LABEL`、`PAD`、`MAX`、`who_tag`、`seal` / `open`、明文的字段（`Item::doc` ↔ `Rec::of_wire`）↔ server/README.md「额度」↔ `tests/kit/spec.rs` 的 `usage_seal` / `usage_open`、`tests/presence.rs` 的 `UsageRecord`（照文档独立封、解）；服务器的 `MAX_KEY_BLOB`、`max_keys` 要放得下。明文里是 usage.json 的 `utilization` 原样：改了它的样子，以前的 cca 放的、收的都还要认得（换写法就升 `v`，旧的不认、不盖）
- **op `keys`**：`keyshare.rs` 的 `Kept`、`keys_get`、`keys_put`（照 `COST_BATCH` 分几次）三处共用：备查的 key、模型检测的记录（`fingerprint/limit.rs`）、额度
- **存的文件**：`presence/team.<编号>.usage.json` ↔ PROTOCOL 1 ↔ Mac 的 `CcaWatcher`（`teamFile`）↔ `cca restore` 的 `--exclude` ↔ 退出 Team 时的 `drop_synced`（照前缀删）；`presence/usage-sync.json`、两把锁不给 App 看
- **谁来起**：`records_kick`（和模型检测的结果、账号风控的记录一起）、`link/mod.rs` 的会话结束、`push_kick`（`usage-render`、`reset-plan`、`reset-done`）↔ bash 的 `_usage-sync`（两处：不往事件文件里写的名单、分派）↔ 文档「什么时候对」的表；`GAP` 要比 App 问 `cca devices` 的间隔短；`CCA_USAGE_SYNC` 只给测试用
- **`cca usage`**：`usage-sync away` 的退出码（0：一个都查不了，stdout 一行一个原因，和 `序号.skip` 一样；1：照常查）、`pull` ↔ bash 的 `cmd_usage`、`usage_away`；原因码 `noclient` ↔ PROTOCOL 3.1 ↔ Swift 的 `UsageErrorCode` ↔ 三个 App 的 `Texts.usageError`
- **取哪一份**：`usage_latest`（登录着的取新的、`who` 要一样；没登录的只看同步来的）是唯一的口径：列表、用量表、`_gui state`、`usage/quota.rs`（选评审的账号、定时任务挑账号）、`login/ios_agent.rs` 都经它，几个账号共用一份 `Synced`；新加显示额度的地方也走它，别直接读 usage.json
- **给 App 的**：`usage` 的 `by`、hello 的 `usage_sync` ↔ PROTOCOL 2.1、2.2、3.1 ↔ Swift 的 `UsageEntry.by`、`HelloDoc.usageSync` ↔ 夹具 `hello.json`、`state.json` 的 carol（没登录、有额度）、`usage_claude.json`、回归 10g.team 存的 `state_usage_synced.json` / `usage_synced.json`（`Generic.swift`、`UsageSyncTests` 查）；`AppModel` 的 `usageFromTeam`（「刷新用量」点不点得了）照 `can.devices`、`can_why.usage` 说
- **给手机的**：`status.rs` 的 `usage_of`（`by`）、`row_of`（`usage_sync`）↔ remote.md「手机上的账号」↔ CcaRemoteKit / `android/kit` 的 `AccountUsage.by`、`isFresh`、`isOld`、`AccountStatus.usageSynced` ↔ 两份 `ccaguest` 的 `statusJSON`、两份 `Demo`（`by` 是 lab-studio 的那个 Gemini 账号）↔ 两份 KitTests ↔ `tests/kit/phone.rs` 的 carol
- **字**：「3 分钟前在 mini 上查询」：`usage.rs` 的 `cache_note` ↔ Mac `Texts.usageFreshness` ↔ 两份手机的 `Texts.freshness`；「Team 里别的设备查询后会显示在这里」：Mac、两份手机的 `usageWillSync`；10 分钟内算刚查到（绿点）：三个 App 的 `isFresh`
- **没登录的账号**：不给 `use_first`、不推额度的通知、没有「重置额度…」、头条照旧是未登录；四端一样（Mac `UsageCard`、`needsAttention`；手机 `UsageViews` / `UsageViews.kt`；用量统计先留登录着的那一份：两份 `Pages.statsRows`）
