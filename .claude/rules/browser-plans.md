---
paths:
  - "cli/src/cmd/team/plans.rs"
  - "cli/src/cmd/team/commercial.rs"
  - "cli/src/cmd/team/commercial/**"
  - "cli/src/server/commercial.rs"
  - "cli/src/server/commercial/**"
  - "server/site/**"
  - "macos/Sources/CcaApp/PlanBadge.swift"
  - "macos/Sources/CcaApp/TeamsCard.swift"
  - "macos/Sources/CcaKit/Protocol/Team.swift"
  - "tests/browser_plans.rs"
  - "tests/browser_pay.rs"
  - "tests/browser_account.rs"
  - "tests/kit/stripefake.rs"
  - "tests/tool/stripe_fake.rs"
---

# 独立浏览器的套餐、授权网关、在线付款、网页的成对修改

怎么定的、怎么算、怎么测、怎么部署见 docs/dev/browser.md（「套餐」「授权网关」「在线付款」「网页」）。自动测试绝不连线上的网关、真的 Stripe。别的（用哪个浏览器、安装引导、配置、备份、内核自己验的授权）在 `browser.md`。

- 套餐的表：`plans.rs` 的 `PLANS`（`commercial.rs` 的 `FREE_*`；免费版没有云端备份：份数写 0）↔ docs/dev/browser.md「套餐」的表 ↔ 两份 README ↔ 夹具 `state.json` 的 `browser_plans`。改了表，网关要重新部署
- Team 的身份牌：`plans.rs` 的 `plate`、`card`、`marks_line`（四档的记号 ○ ● ◆ ✦、颜色）↔ 三个 App 的 `TierSeal`、`TeamIdentity`、`TeamTag` ↔ 网页的 `site.rs`、`style.css`；`role_say` ↔ `Texts.teamStanding`
- `config.teams[].browser_plan` ↔ PROTOCOL 4.14 ↔ Swift 的 `Protocol/Team.swift`、`TeamsCard`；`later` ↔ `BrowserPlanLater` ↔ 手机的 `plan.then`；手机：`status.rs` 的 `team_of` 的 `plan` ↔ `HostTeam.plan`（`HostBrowserPlan`）↔ 两份 ccaguest 的 `statusJSON`、`Texts.teamBrowser`
- 授权网关：`server/commercial.rs`（接口、原因码）、`ledger.rs`（账本、天数怎么算、`Redeemed`）↔ `cmd/team/commercial.rs` 的 `gateway_fault`、`redeemed_line`、`later_of`、`refresh_plan` ↔ bash `team_activated`（`py team-activate`、`team-pay wait` 的 9 行，`settle` 也是这个样子）、`team_bg_sync` ↔ `tests/browser_plans.rs`
- 在线付款：`server/commercial/pay.rs` 的 `OFFERS`（每一档、每个天数、两种钱各一个价；客户端、网页都现取，别处不写价钱）、三个接口 ↔ `cmd/team/commercial/pay.rs`（`team-pay offers|start|wait`、`order.json`）↔ bash 的 `team_upgrade`、`team_buy`、`team_pay`、`team_hook` ↔ `tests/browser_pay.rs`、`kit::stripefake`、`cca-test stripe-fake`（照 Stripe 的文档独立写的：多用它一个接口、一个参数，先在假的里照文档核对）↔ 回归 10h
- App 里的「升级、续费…」：题号 `team.upgrade`、`team.pay`、`team.activate_code`，`browser.setup_full` 的 `upgrade`，原因码 `team_pay_*`、`team_bad_offer`，`hello.team_upgrade` ↔ PROTOCOL 2.1、4.6、4.14 ↔ Swift 的 `TeamAPI.upgrade`、`Handoff.teamUpgrade`、`AppModel.upgradeTeam`、`TeamsCard` 的菜单 ↔ `macos/Tests/Fixtures/flow_team_upgrade.flow` ↔ 网页首页「怎么买」写着的那两个入口
- 手机上不写价钱、不放付款的链接、不提去哪买（docs/dev/ios.md「做不了、不做的」：应用商店的规矩）
- 网页：`server/site/` 的中文和英文（`*.zh.html` ↔ `*.en.html`）一起改，`site.rs` 的 `LEAVES`；条款、隐私、退款里答应了的 ↔ 程序和部署真的做得到的（docs/dev/browser.md「网页」列着），意思变了改那一页的日期
