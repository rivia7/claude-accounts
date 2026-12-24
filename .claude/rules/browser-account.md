---
paths:
  - "cli/src/cmd/browser/config.rs"
  - "cli/src/cmd/browser/identity.rs"
  - "cli/src/cmd/browser/host.rs"
  - "cli/src/cmd/browser/hold.rs"
  - "cli/src/cmd/browser/kernel.rs"
  - "cli/src/cmd/browser/fingerprint_catalog.json"
  - "cli/src/cmd/clients/kernel.rs"
  - "cli/src/cmd/team/browserconf.rs"
  - "macos/Sources/CcaApp/BrowserSection.swift"
  - "macos/Sources/CcaApp/BrowsersPage.swift"
  - "ios/App/Views/BrowsersView.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Browsers.kt"
  - "tests/browser_account.rs"
---

# 每个账号自己的几样：指定机型和系统、自动更新内核

怎么定的、怎么算见 docs/dev/browser.md（「指定机型和系统」「内核的自动更新」）。云端备份、自动同步、一键备份、所有账号的那一页在 `browser-sync.md`，别的（用哪个浏览器、安装引导、配置的同步、备份）在 `browser.md`。

- 指定机型和系统：`config.rs` 的 `pick`、`Target`（改 Team 的那一份还是只改这台）、`Refused` 的原因码、改了 Team 的以后这台当场换上的 `adopt`（开着的不换：`in_use`）↔ bash 的 `browser_config_set`（`py browser-data config 账号 target|set`、`models all|编号|show`，`py team-browser-config Team pick`）↔ PROTOCOL 2.2 的 `config.pick`、4.4b、4.6 的 `browser.config_model`、`browser.config_os` ↔
  Swift 的 `BrowserConfig.pick`、`Handoff` 的 `browserConfigSet` ↔ 夹具 `flow_browser_config_set.flow` ↔ 回归 10h、`tests/browser_account.rs`
- 目录 `fingerprint_catalog.json`：`hardware_tiers` 一款一个编号（`id` 写进了 `browser.json` 和 Team 的配置：**不改、不重用**），能选的是 Geekbench 单核前 50（带 `geekbench`、没有 `replaced_by`），掉出去的写 `replaced_by`、打开时换（`settle_hardware` ↔ `Prepared::Refit` ↔ `config.rs` 的 `settled`）；`min_os` 照出厂带的系统，`memory_gb`、`storage_gb` 是真卖过的（标配在前，`device_memory_for`）；`os_versions` 只放近三年占有率高的小版本，旧的在前。cca-browser 仓库里也有一份：`merge_catalogs` 以 `catalog_version` 新的为准，那边没写的 `CCA_TIER_KEYS` 留用内置的。
  加了机型、系统：两个手机的演示（`Demo.swift` ↔ `Demo.kt`、`DemoAccounts.kt`）跟着看
- 抽配置、打开、比较时系统都要配得上机型（cca 替人挑的用装得上的最新一版：`latest_os_version`、`pick`、`browser_config_set` 的默认、两个手机的 `system(for:now:)`）：`os_version_of`、`settle_os_version` ↔ `config.rs` 的比较和打包；`os_version` 不在 `identity::fixed_part` 里（只换系统不用重新要授权，换机型要）；内存、硬盘也要是这一款卖过的：`fit_hardware`、`settle_hardware` ↔ `config.rs` 的 `pack`、`Hardware::of`、`device_memory` 照 `memory_gb` 算的默认值 ↔ `session.rs` 的 `Prepared::Refit`（`device_memory`、`storage_quota_gb` 在授权里：先要到才换）
- 同意项 `browser_config` 的范围 `账号目录名:set:机型|-:版本|-`：bash 的 `consent` ↔ `ops.rs` 算的 `CCA_GRANT` ↔ PROTOCOL 4.2
- 自动更新内核：`hold.rs` 的 `held`（`browser.json` 的 `kernel`；导出、云端、Team 的配置都不带）↔ `kernel.rs` 的 `path 账号`、`running`、`gc_unused_versions` ↔ bash 的 `cmd_browser_kernel` 的 `auto)`、`open_chrome`、`kernel_hook` ↔ `_gui state` 的 `browser.kernel`（PROTOCOL 2.2）↔
  Swift 的 `BrowserProfile.kernel`；查到就装：`clients.rs` 的 `cu_kernel_auto` ↔ 状态文档的 `kernel_auto`（PROTOCOL 8）↔ Mac App 让后台检查跑完
- 手机：账号的状态里 `browser` 的 `pick`、`ker`，外层的 `browser_macs`（`status.rs`；机型的 `from` 照系统的先后数，系统认到头一个样子不对的为止）↔ docs/dev/remote.md ↔ CcaRemoteKit、`android/kit` 的 `AccountBrowser.Pick`、`.Kernel`、`HostMacs` ↔ 两份 ccaguest ↔
  KitTests、`KitTests2.kt` ↔ `tests/kit/phone.rs`；MANAGE 的 `browser_config` 的 `set`（`m`、`os`）、`browser_kernel`（`on`）：`ops.rs` ↔ server/README.md「启动器」↔ `ManageOp.browserPick`、`browserKernel` ↔ 两份 ccaguest 的 `manage` ↔ `kit/relay.rs` 的 `MANAGE_CCA`
- 界面：iPhone 的 `BrowserPickSheet`、`BrowserPickTarget` ↔ Android 的 `BrowserPickScreen`、`model/Launch.kt` 的 `BrowserPickTarget`（`-screen browser-pick` ↔ `--es screen browser-pick`）；`Texts.browserPick*`、`browserKernel*` 一字不差（只有说怎么点的那半句不同）；演示里问的几句照 bash 的 `browser_config_set`
- 真实硬件（`host`，默认的，browser.md「真实硬件」）：`host.rs`（沙箱认 `CCA_HOST_MAC`）↔ 沙箱、回归默认 `none`；`host_fixed` 写法不改；`HostMacs.host`、`AccountBrowser.real`、`BrowserHardware.host` 一起改；给人看的只写「真实硬件」，后面不带括号：`config.rs` 的 `HOST_MODEL` ↔ Mac 的 `Texts.browserHost` ↔ 两个手机的 `Texts.browserPickHost`，芯片和系统只在选机型时、`cca browser config 账号` 里写
