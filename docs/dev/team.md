# Team

目标：把「维护者共享的账号」（维护者的映射：3.6.0 起去掉了，见「3.6.0 去掉的旧通道」）和「自己的同步服务器」（`cca hub`：3.5.3 起去掉了，见「自己的同步服务器 → Team」）合成一个概念；3.6.0 起 Team 是唯一的通道。一个 Team 是一组设备加一份配置（哪些账号、各走哪个节点、节点的定义），
配置由管理员的设备维护、存在这个 Team 的同步服务器上；管理员给每台设备发邀请、定它能用哪些账号。一台设备可以在几个 Team 里。分阶段做，这一份跟着写：

| 阶段 | 内容 | 状态 |
|---|---|---|
| M1 | 线上格式和服务端：服务器的 `--mode team`、管理员和设备的 op、邀请链接、每台设备的配置（加密、签名），照文档独立实现一遍来测 | 做完了 |
| M2 | 辅助程序和命令：Team 在本机的状态（`~/.cca/teams/<编号>/`）、`cca team` 的建立、邀请、加入、同步配置、看设备、移除、退出；管理员这边的账号、节点、每台设备的授权 | 做完了；服务器要自己起（安装脚本是 M6） |
| M3 | Team 成为唯一的概念：一个地方回答「这个账号属于哪个 Team」，代替 `HubKind`、`route` 和映射的读取；对账、收起账号、三条同步管线都按 Team；当时的维护者映射当作旧式的 Team 接进来 | 做完了：账号表照 Team 的配置改，设备统计、记下的 API key、折合金额经各个 Team 的服务器同步（见「账号表照配置改」「同步经 Team 的服务器」）。维护者的映射当时照旧并着用，3.6.0 删掉（M7） |
| M4 | 迁移：导入现有的映射和参考节点；用着维护者映射的机器自己迁过来；自己的同步服务器升级成 Team | 做完了（见「迁移」）。迁映射用的那几样（导入映射文件、`./policy.sh team` 给各台机器发邀请、机器拉到映射后自己加入）3.6.0 跟着映射删掉了；留着的是 `cca team import Team --mine`（自己的账号建成一个 Team：自己的同步服务器去掉以后就是这么做） |
| M5 | 界面：`_gui state` 的 `teams`、账号的 `team`；侧栏、总览、菜单栏面板按 Team 筛选；管理员的管理页 | 做完了（见「界面」），App 里也能新建 Team、部署它的服务器（M6） |
| M6 | 部署：安装脚本在一台服务器上装几个 Team（各是一个服务）、托管平台 | 做完了（见「部署」）：`cca team deploy`、安装脚本（`--team-root`；3.5.3 起只装 Team 的，同时给这个 Team 的远程会话做中转；手机的网页端和证书助手是 team-only 这个分支里加的：3.5.3-beta.5 起一台服务器上几个 Team 共用一个证书助手 `cca-team-acme`）、`cca team hosted`（终端里）；App 里「新建 Team…」「部署到我的服务器…」 |
| M7 | 删掉旧通道：自己的同步服务器；维护者的映射（GitHub 上的映射仓库、手工登记 deploy key、`policy.sh`）和维护者的服务器 | 自己的同步服务器（`cca hub`、`HubKind::Own`、`--mode own`、`own.` 开头的状态文件、安装脚本里口令那一半、App 的卡片、配置向导问它的那一步）3.5.3 起删掉了（升级时 `hub_leftovers` 清掉留下的文件，以前装的 `/opt/cca-hub` 安装脚本只让卸载）。维护者的映射和维护者的服务器 3.6.0 删掉了（做完了、还没发布；删了什么、留了什么见「3.6.0 去掉的旧通道」）：3.5.3-beta.8 起维护者的日常（节点用 `cca team node` 改，加外部账号的 skill）已经在 Team 里，映射仓库不再加东西；没迁过去的机器升级以后说一声，向 Team 的管理员要邀请。发布以后还要做的，每一样都先问维护者：停掉维护者那台服务器上设备统计和中转的两个端口、把映射仓库归档、删掉仓库上各台机器的 deploy key |

定下来的（用户 2026-11-21、22 定的，照它做，别重新讨论）：

- 照「干净架构」做：Team 是一等概念，旧的两套（`HubKind` 的 maintainer / own、`policy_*`、`own.` 开头的文件）只留作迁移用的垫片，写明什么时候删（own 那一套 3.5.3 起、maintainer 和映射 3.6.0 起删掉了；`policy_*` 这些名字留着，管的是 Team 给的账号）。
- 授权是**每台设备一个邀请链接**：管理员生成时勾好这台设备能用哪些账号（以后能改），对方粘贴就行，没有「申请—批准」的来回。
- 一台服务器可以放几个 Team，**每个 Team 一个服务**（容器）：服务端进程还是只管一个 Team。
- 弃用公钥授权：不再手工加 deploy key、不再从 GitHub 拉映射；维护者的 `policy.json` + `custom.yaml` + `./policy.sh` 换成管理员设备上的 `cca team` 和 App 的管理页，
  当时的映射和参考节点导入一次（3.6.0 起映射整个去掉了）。锁定请求不要了。
- 界面上按 Team 筛选的是侧栏、总览、菜单栏图标点开的面板；筛选只管显示，`~/Applications` 里有哪些启动器不跟着变。
- 不经 Team 共享第三方 API 账号（等于把 key 发给别人）。

## 3.6.0 去掉的旧通道（M7）

3.6.0 删掉了维护者的映射和维护者的服务器（做完了、还没发布），Team 是唯一的通道。自己的同步服务器 3.5.3 起就没有了（还留着的只有升级时
清掉旧文件的 `hub_leftovers`，和安装脚本认得 `/opt/cca-hub`、只让卸载它）。3.6.0 删掉的：

- 映射：`~/.cca/policy/`（policy.json、nodes.json、deploy key、`known_hosts`、`checked`、`log`、`lock/`）和它的拉取、验签（bash 的 `policy_*`：
  `policy_setup`、`policy_prepare`、`policy_fetch`、`policy_pull`、`policy_hook`、`policy_wait`……）；共享的开关（`cca policy on|off|setup`，
  config.json 的 `policy`、`policy_was`、`policy_declined`）、`cca policy pull`（App 开着时一小时拉一次的那条）、锁定请求（`cca policy request`）；
  配置向导、服务器上安装时等维护者的那一支（`onboard_policy_quick`、`builtin_shared`）。辅助程序里读 policy.json 的那一半（`policy_doc`、
  `legacy_raw`、`legacy_fill`、`policy_problems`；`mapping` 只剩各个 Team 给的）和只给它用的子命令（`policy-repo`、`policy-set`、`policy-off`、
  `policy-rows`、`policy-check`、`fill-check`、`policy-request`、`policy-lock`……：记在 `cmd/mod.rs` 的 `REMOVED` 里）。
- 迁移用的：照映射里的邀请自己加入（`cmd/team.rs` 的 `adopt`、`teams/adopt.json`）、管理员给仓库上的 deploy key 发邀请（`team-handoff`、
  `./policy.sh team`）、导入映射文件（`cca team import Team policy.json [nodes.json]`：只剩 `--mine`）。
- 维护者那一头：`policy.sh`（发布、`key`、`lock`、`team`、`presence deploy / sync`）和它部署的 `server/compose.yaml`、`compose.web.yaml`、
  `compose.acme.yaml`。
- 维护者的服务器：`HubKind::Maintainer`（`HubKind` 只剩 Team 的）、`presence_server`、`is_maintainer`、服务端的 `--mode maintainer`
  （`/v1/machines`、`--release-key`）；远程会话的 `--maintainer`、`--hub maintainer`；只有它说得出的几句（`RELAY_OLD`、`NO_WEB`、
  `KEYSHARE_OLD`、`COST_OLD`）和折合金额的 `old_server`。
- 界面：「共享与同步」页的「维护者共享的账号」开关、侧栏的「等维护者」、拉取映射、请求锁定节点的菜单项。

留着的、改了的：

- **不升 `GUI_API`**（还是 1）：升了的话已经发布的 App 更新以前用不了；去掉 `config.policy` 的话它们连「共享与同步」页（连同 Team 的卡片）都不显示
  （它们照 `config.policy.state` 放这一页）。所以 `_gui state` 照旧给 `config.policy`，3.6.0 起是常量
  `{"configured": false, "repo": null, "next_check_epoch": null, "state": "off", "accounts": 0, "parked": 0}`，`can.policy_lock` 总是 false，
  `config.hubs[].kind`、账号的 `hub` 只会是 `team`（或者没有），折合金额不会是 `old_server`；PROTOCOL 里写成「3.6.0 起」的常量。新的 App 不读
  这几项，照 `hello.team` 放「共享与同步」页。
- `cca policy …` 只说一句（3.6.0 起去掉了：向 Team 的管理员要邀请链接、`cca team join`；自己的几台设备之间同步：`cca team new`），退出码 1；
  后台的 `cca _policy-fetch` 什么都不做（换上新版以前起的后台进程可能还会起它）；以前 `policy.sh` 调的 `_policy-check`、`_fill-check`、
  `_policy-lock`、`_team-handoff` 说去掉了。一键安装时带着 `CCA_POLICY_REPO` 只提醒一句（不再起作用，装好以后 `cca team join`）。
- **升级以后清掉留下的**（`policy_leftovers`，和 `hub_leftovers` 一个样子）：第一条走 `main` 默认那一支的命令（`_` 开头的、`install`、`gui`、`clients`、`cost`、
  `remote`、`team`、`update`、`restore` 这些不经过它；在 `update_after` 之后、`team_hook` 之前）看到 `~/.cca/policy/` 还在时，先 `py policy-retire` 去掉 config.json 的
  `policy`、`policy_was`、`policy_declined`（config.json 只读、读不了、写不进去时什么都不删，下一条命令再来；别的命令拿着 sync.lock 时等它放开），再删 `~/.cca/policy/`、经维护者的服务器
  同步的状态（没有 `team.<编号>.` 前缀的 `presence/status.json`、`presence/keys.json`、`presence/keys.lock`、`presence/keys-sync.lock`、
  `cost/sync.json`、`cost/remote.json`）和 `teams/adopt.json`、`teams/adopt.lock`；Team 的状态文件不碰。共享开着、又不在任何 Team 里的设备
  在终端里说一次怎么加入（`policy-retire` 的 stdout 不是空的）。映射加进来的账号留在账号表里，出口不再被固定；迁到了 Team 的设备照 Team 的配置用。
  `cca restore` 的备份照旧不带 `policy/nodes.json*`、`policy/tmp.*`：还原可能就是升级以后的第一条命令，那时它们还在。
- 以前关掉共享时收起来的账号（`parked` 里没有 `team` 的项）没有谁再放回来，留着不管；`cca restore` 照旧 `py unpark` 放回账号表、退出登录。
- 远程会话：`home_hub` 是第一个 Team 的服务器，不在 Team 里的设备上没有——配对（`cca remote pair`、`join`）说先加入或者新建一个 Team，这台设备
  自己的账号、第三方 API 账号的会话没有中转；配对表里没有 `hub` 的行（经维护者的服务器配的）读的时候丢掉（remote.md「每个 Team 各用各的中转服务器」）。
- 这台设备自己的账号（不是 Team 给的）记下的 API key、折合金额哪台服务器都不同步（以前退到维护者的服务器）。
- 服务端只剩 `--mode team`（托管平台的预设照旧是它）。Team 的服务器下次 `cca team deploy` 时换上新的程序；维护者那台照旧跑着原来的程序，另外停
  （见上面的阶段表）。
- 名字留着的：`core/policy.rs`、`policy_merge`、`policy_sources` 这些，事件的代码（`policy_added`、`policy_alias`、`policy_pinned`、
  `nodes_filled`），子命令 `policy-node`、`policy-have`、`policy-forget`、`unpark`、`nodes-import`：管的是 Team 给的账号（见「账号表照配置改」），
  话里不再说维护者。`cca team invite --key`（只认这把公钥）和 `expect` / `mismatch` 也留着：当初是给 deploy key 发邀请用的，本身是 Team 的功能。
- 路由器端的话（`router_sh` / `router_rb` 里的「维护者参考配置里的节点」「cca 写进去的维护者参考节点」这几句）故意没改：改了它们的字，同步摘要就变了，
  已安装的机器升级以后都要重新部署路由器端。

## 信任

- **Team 的根密钥**（ed25519）在管理员的设备上。服务器只配置根公钥（公开的），所以服务器上没有要保密的东西：被攻破了、放在托管平台上，
  都读不了、改不了配置。Team 的编号是根公钥的 SHA-256 的前 32 个十六进制字符；它只是个名字（目录名、认证里的一项），认一个 Team 比的是整把根公钥。
- **建 Team 的设备 = 拿着根密钥的设备**：它的请求拿根密钥签名。3.6.15 起它能给别的设备管理员身份（见下面「几位管理员」）：
  根密钥签一份管理员名单放到服务器上，名单里的设备拿它自己的密钥签管理员的请求、签配置；根密钥不出建 Team 的那台，收回某一位只要换一份名单。
- **每台设备一把配置的密钥**：邀请链接里那串随机数 `k` 派生出加入用的令牌、设备的编号和这台设备那份配置的密钥。只有管理员和这台设备知道 `k`，
  所以别的设备、服务器都读不了这一份。辅助程序没有非对称加密（依赖是白名单），这样不用加依赖。
- **配置防伪造、防调包**：密文带认证（Team、设备、序号都在里面），外面再有根密钥的签名；设备照邀请链接里钉住的根公钥验。两层各管一头：
  签名挡的是拿到了链接（有 `k`）的人伪造配置，认证挡的是挪到别的设备、别的序号上。
- **设备的公钥要过认证码才记**：设备加入时拿 `k` 给自己的公钥算一个认证码（`proof`），服务器原样存着、回给管理员；管理员照自己算的 `k` 核对，
  对得上才把这把公钥记成这台设备的，记下以后服务器再报别的公钥不照它的。服务器不知道 `k`，换不了公钥——不然它把公钥换成自己的，等管理员哪天
  搬到一台干净的服务器、照记下的公钥登记，那台干净的服务器上就多了一台它的设备。
- **管理员不把服务器的话当真**：名单、「存上了」「序号不够大」都没有签名，只当线索用。它说的序号要像话（不比记着的小、没到上限）才接着往上加；
  它那边某台设备的配置比发布过的旧就重新发布；回话里没提到的设备不当成不在了。
- **盐在配置里，不在邀请链接里**：账号摘要、API key 和折合金额的密钥都由它派生，整个 Team 一份。链接漏了、没用上的，带不出它。

做不到的，文档和界面里要照实说：

- 邀请链接就是那台设备的解密密钥，要当密码传；只能用一次，默认几天过期。**用之前**被别人拿到：别人冒充这台设备加入、取走给它存的配置
  （节点的凭证在里面），真的那台再用时服务器说用过了——管理员据此移除那个编号、换节点的凭证。这是「粘贴就加入、没有批准的来回」的代价
  （公钥的认证码挡不住它：拿到链接的人也有 `k`）。**用之后**被别人拿到：加入不了，但弄得到服务器上这台设备的密文的话解得开。
- 序号只增不减只挡得住「服务器拿旧的一份来换一台一直在用的设备手里的」。刚加入的、重装过的设备手里没有序号，服务器给哪一份它都只能认；
  服务器扣着新的不给，设备也看不出来，只能提示「多久没更新了」（明文里有管理员发布的时间）。管理员看名单时看得到各台设备手里是第几版（`have`）。
- 成员之间：盐是整个 Team 一份，所以知道邮箱的成员算得出别的账号的摘要（看得到它在哪些设备上在用、能往它的 API key 那一格里传东西——别的设备
  不认伪造的，只是白占一次同步）；API key 的内容要登录过那个账号才解得开，没给它这个账号的设备解不开。折合金额（3.6.6 起）整个 Team 一把
  密钥、只由盐派生：Team 给了账号的设备不用登录也看得到各台设备的用量，知道邮箱的成员也解得开别的账号的（只是用量的数字），服务器解不开。
  各账号的额度（usage.md「额度同步」）也是这样：Team 给了账号的设备不用登录就看得到用了多少、什么时候重置、套餐、是哪台设备查的。
- 服务器能让设备停在旧的配置上：扣着不给、对管理员谎称存上了、把设备从名单里藏起来（管理员会当它退出了、不再记它：3.6.6 起退出了的不留记录，
  它再出现在名单里也不给它发布，要重新邀请）。
  它也能让设备以为自己被移除了、或者以为服务器的记录没了（那个编号 `gen` 没有签名）：后果是说法不对，被说成移除了的设备拿新的邀请能直接换上。
- 移除一台设备收不回它已经看到的节点凭证，只能换节点的凭证。
- 根密钥丢了这个 Team 就得重建：建的时候提示导出备份。
- 管理员的设备不在线时，新的授权都等着；已经加入的设备照常用。
- 请求的签名里没有「发给哪台服务器」：同一个 Team 搬到新服务器时，旧服务器收到过的请求 5 分钟内能拿去新服务器重放一次。搬的时候等 5 分钟再用新的。

## 几位管理员（3.6.15 起）

建 Team 的设备（`role` 是 admin，拿着根密钥：下面叫它“建 Team 的设备”）用 `cca team admin Team add 设备` 给一台**加入了、公钥核对过**的设备管理员身份，
`remove` 收回；App 里是管理页设备那一行的「设为管理员…」「收回管理员…」。两样都先问同意（`team_admin_add` / `team_admin_remove`，范围是设备编号，默认否）。
用户选的是“各管理员独立密钥”（不是把根密钥拷给别人：那样收不回来）。

- **服务器认谁**：根密钥签的管理员名单（`{"v":1,"team","epoch","admins":[{"pub","name"}]}` 的紧凑 JSON，签的是 `"cca-team-admins-v1\0"` 加名单，
  命名空间 cca-team），`team_admins` 只认根密钥签名、纪元要比存着的大。管理员的 op（登记、邀请、存配置、名单、移除、共用的设置）认根密钥和名单里的密钥；
  名单里的就是那台设备在 Team 里的密钥（`id_ed25519`），不另生成。
- **配置谁签**：别的管理员拿它自己的密钥签，配置外面带着 `by`（它的公钥）。设备照 `team_get` 一起给的名单（照根公钥验过、纪元不比记着的小：
  `teams/<编号>/admins.json`）认 `by`；根密钥签的配置里有 `admins_epoch`（名单到第几版了），设备记下最大的（`floor`）：之后别的管理员签的配置，
  照的名单比它旧就不认——服务器拿旧的名单配一份被收回了的管理员签的配置，见过新的一版的设备不上当。从没见过新名单的设备（收回以后一次都没同步过）挡不住。
- **管理员的设置共用**：admin.json 除了 `deploy`（部署记下的 SSH 登录，只有建 Team 的设备部署、删除）、`akey`、`arev`、`asha` 以外，封好存到服务器上
  （`team_astate_put`：密钥由管理员的密钥 `akey`（32 个随机字节）派生，认证带着 Team 和版本号；服务器只存密文和版本号）。每条管理员的命令开头取回来
  （`shared_pull`：比记着的新就换上），`admin_save` 内容变了就存回去，照着改的那一版要还是服务器上的那一版，不然是别的管理员刚改过：fail `busy`，
  这一次的改动不算（下次开头取回服务器上的），重新运行。
- **管理员的密钥怎么交过去**：建 Team 的设备给管理员的那一份配置里带 `"admin": {"key": akey}`（只有那台的配置有：只有它和管理员们解得开）。设备**只认根密钥签的**
  这一项（`coadmin_follow`）：有就记下（`admin_key`，team.json 记 `"coadmin": true`），根密钥签的新一版里没有了就删掉管理员的密钥和取回来的 admin.json。
  别的管理员签的配置也带着同一把（不然配置的内容变来变去），设备不照它改身份。
- **别的管理员能做的**：邀请、移除设备（建 Team 的那台、管理员的设备除外：先收回）、改授权、改名字、账号、节点、别名、导入导出、发布。只有建 Team 的设备能做的
  （fail `owner`）：授予 / 收回管理员身份、部署 / 卸载服务器（`deploy`、`undeploy`、`hosted`）、换服务器（`attach`）、删除 Team。别的管理员 `cca team leave`
  是成员退出（退出以后名单里还有它的密钥：建 Team 的设备要收回）。别的管理员每条管理命令开头先同步一次自己的配置（身份收回了、密钥换了在这里知道）。
- **收回**：名单换成新的一版（没有它），`akey` 换一把（新存的设置它解不开），各台的配置重新发布（`admins_epoch` 变了，给它的那一份没有 `admin`）。
  **它已经看过的收不回来**：主密钥（算得出每台设备的 `k`：之后它从服务器上弄到的配置密文都解得开）、节点的密码、各台的配置。要紧的话换节点的密码，必要时移除各台、
  重新发邀请（新的 `k`）。这一点同意的说明里照实说。
- **旧版本**：3.6.14 及以前的 cca 只认根密钥签的配置：别的管理员发布给它的那一份它不用（照旧用手里的），要先更新。旧的服务器不认这几个 op（404 `not_found`
  → `old`：先更新服务器）。`/v1/health` 的 `ops` 不列新的 op、`team_get` / `team_members` 没有名单时不带 `admins`：和以前逐字节一样。
- 换服务器（`attach`）时名单、共用的设置照记着的放到新的那一台上（`admins_post`，版本号照新的那一台的）。

## 服务端（M1）

`cca-core team-server --team-root 根公钥`（`CCA_TEAM_ROOT`；代码在 `cli/src/server/`，`--mode team` 照旧认得）。op、邀请链接、设备的配置的格式在 server/README.md「Team 的同步服务器」，
这里只写为什么这样：

- 管理员的 op（`team_enroll`、`team_invite`、`team_put`、`team_members`、`team_revoke`）拿根密钥签，`key` 是根公钥的指纹；设备的 op
  （`team_join`、`team_get`、`team_leave`，还有原来的上报、查看、API key、折合金额、中转）拿设备自己的密钥签。根密钥不是设备，别的 op 不认它。
- `team_enroll` 直接登记公钥：管理员自己的那台设备（不用给自己发邀请）；服务器的记录没了以后把各台设备登记回去（`team_members`
  回过公钥，管理员留着）；改设备的名字（同一把公钥再登记一次，`cca team rename`）。
- `team_join` 先看有没有这个邀请（便宜），有才验签；没有这个邀请和签名不对回一样的 403。签名对了才说过期了还是用过了：拿着真的邀请的人
  才问得出来，而「这个链接已经在另一台设备上用过了」是最常见的要说清楚的情况。
- 配置按设备的编号存、不按密钥：管理员在设备加入以前就能存好，设备一加入马上就能同步下来。存在状态文件旁边的 `team-docs.json`（心跳不用跟着重写它）。
- `team_put` 的序号一样、认证码也一样的算存过了（管理员没收到回复再发一次）；一样的序号、不一样的内容不存。
- 没有入伙口令、盐的校验值、换口令那一套（以前的自己的同步服务器有）：邀请是一台设备一个，盐在设备的配置里。服务器的记录没了（`gen` 变了）以后，
  设备自己加不回来（邀请只能用一次），由管理员照留着的公钥登记回去、再存一次配置（M2；同一个序号再存一次服务器照收，设备手里就是这一份）。
- 根密钥不是设备：拿它登记、加入都不收（不然「别的 op 不认它」就不成立了）。
- 配置跟着编号走：移除设备、撤回邀请时删掉；邀请过期 30 天被清掉时，预先给它存的也删掉（`docs_prune`，启动时也清一遍：移除时先写状态文件、
  再写 `team-docs.json`，中间停了会留下没人认的）。过期、用掉的邀请在发邀请、存配置、看名单时顺带清（`invite_prune`）。
- `team_get` 记下设备说的 `have`（只在内存里），`team_members` 回给管理员：管理页据此说哪台设备还没用上新的配置。
- 状态文件手改坏了的：样子不对的邀请、设备在启动时去掉（`team_setup`），不让以后每个请求都出错。
- 管理员的请求（根密钥签的）另有一个限额：每秒 2 个、攒得下 120 个（设备的是每 2 秒一个、攒得下 150 个——3.7.10 以前 30 个——，用掉了慢慢涨：管理员的一条命令要问两三次，
  连着发几个邀请、改几次授权就不够用了）。`team_enroll`、`team_put` 照样一次带一批（最多 64 台），不要一台一个请求。
- 3.6.0 起服务端只有这一种模式（`--mode team`；维护者的 `--mode maintainer` 去掉了，`--mode own` 3.5.3 起就没有了）。状态文件是别的模式留下的
  （3.6.0 以前维护者的服务器的、3.5.3 以前自己的同步服务器的）或者根公钥换了，就从头开始（`Store.team_setup`：设备、记录、密文都不要了）。
- `team_put` 的请求上限放宽到 1 MB，别的 op 照旧 64 KB。

安装脚本、托管平台的预设（`CCA_HUB_HOSTED=1`）见「部署」。

## 设备拿到的配置

明文就是给这台设备的账号 → 节点加上节点的定义，样子照以前维护者映射的 `policy.json`、`nodes.json`（对账、补节点的规则沿用了下来），再加上盐和服务器在哪：

```
{"v": 1, "at": 管理员发布的时间, "name": Team 的名字, "salt": 盐,
 "server": {"u": 地址, "p": [证书公钥的指纹…], "alt": [入口的地址…]（有入口时才有，下面「入口」）},
 "accounts": {"claude": {邮箱: 节点}, "codex": {…}, "agy": {…}},
 "aliases": {邮箱: 别名（3.5.3-beta.5 起每个账号都有：没起过的是默认编的「Team 的名字-N」，3.7.10 及以前是 team-N）},
 "tool_aliases": {"claude": {邮箱: 别名}, "codex": {…}, "agy": {…}}（3.5.3-beta.6 起）,
 "alias_lock": true（3.5.3-beta.7 起，管理员锁定了别名；没锁定时没有这一项）, "install_node": 节点,
 "mail_forwarders": [域名…]（3.7.11 起：Team 给的账号信任的转发中转；设了、这台设备又拿到了有邮箱助手的账号（3.8.1 起三种工具的都算，以前只有 Claude 的）才有这一项）,
 "account_forwarders": {邮箱: [域名…]}（3.8.0 起：单独给哪几个账号（按邮箱）另外信任的转发中转；只带这台设备拿到了、又单独设了的账号）,
 "account_gmail": {邮箱: {"user": Gmail 地址, "password": 应用专用密码}}（3.8.0 起：这台设备拿到的哪几个 Claude 账号用哪个 Gmail 收登录邮件；只带这台设备拿到了、又设了的账号）,
 "login_passwords": {工具: {邮箱: 登录密码}}（3.8.9 起：这台设备拿到的哪几个 ChatGPT、Gemini 账号的登录密码，登录时在账号专属的 Chrome 里自动填；只带这台设备拿到了、又设了的账号）,
 "ios_login": {"devices": {邮箱: Swipt 里的设备名}, "ssh": 手机接着的那台 Mac, "config_home": 它上面的 Swipt 配置目录, "private_key": 登录那台 Mac 的 SSH 私钥本身, "known_hosts": 那台 Mac 的主机密钥（`ssh-ed25519 AAAA…`）, "ssh_key": 各台设备上的私钥路径（以前的写法，和 "private_key" 只有一样）, "resolver": 各台设备上的设备解析程序, "resolver_over_ssh": true（"resolver" 是那台 Mac 上的，各台设备经 SSH 用它；不是的不写）, "hub_port", "hub_token_file": 那台 Mac 上的 Device Hub, "auto": false}（4.1.11 起：在哪台 iPhone 上登录、怎么连，"ssh_key" 起的几项 4.1.13 起，"private_key"、"known_hosts" 4.1.19 起，"resolver_over_ssh" 4.2.2 起；"devices" 只带这台设备拿到了、又指定了的账号，别的几项没写时没有。一样都没写、没给这台设备账号时整项没有；4.1.12 及以前给这台设备的账号一个都没指定手机时也没有）,
 "relay": {"nodes": [{"name": 节点, "kind": "proxy" | "cf"}…], "via": [节点…]}（新加的：代理中转，relay.md；这台设备的账号用着要经中转的节点时才有）,
 "browser_service": {…}, "browser_profiles": {工具: [邮箱…]}, "browser_keys": {…}, "browser_configs": {工具: {邮箱: {"rev", "at", "by", "fp"}}}（4.1.0 起：激活过浏览器服务才有，下面「浏览器服务」；"browser_service" 里的 "lead": [设备的编号…]（4.1.1 起）是管理员的设备、"owner": 设备的编号（4.1.2 起）是建 Team 的那台：两台设备同时用了一个账号的浏览器时以它的为准（没有 "owner" 的旧配置、旧版的 cca 照 "lead"），在云端单独留一份也只有它做，browser.md「自动同步」；后两样只带这台设备拿到的账号的。账号多得一份装不下时后三样压在一起带，是 "browser_packed"，收到后先拆开再查、再存：browser.md「配置的同步」）,
 "nodes": {"group": 组名, "proxies": [节点定义…]} | null}
```

只有给了这台设备的账号、这些账号要的节点（连同它们经 `dialer-proxy` 连着的、安装客户端用的那个）。Team 的编号、设备的编号、序号不在明文里：
它们在认证和签名里。管理员发布前、设备用之前都照 `doc_problems`（`cli/src/cmd/team/doc.rs`）查一遍：邮箱小写、节点的定义照 `fill_problems`，
不认得的项不管（以后加的旧版本照样用）。`name`、`server` 变了设备跟着改 team.json：管理员改名字（`cca team name`）、搬服务器、换证书都不用
重新发邀请。别名按工具记在 `tool_aliases` 里（3.5.3-beta.6 起：各工具各编各的号，同一个邮箱在 Claude、Codex 里是两个账号、可以叫得
不一样），设备有它时照它；`aliases` 是照它算的按邮箱的那一份（每个邮箱用它最前面那个工具里的），给 3.5.3-beta.5 及以前的 cca。
`alias_lock` 是 true 或者 false（`doc_problems` 查；管理员只在锁定时写 true），旧版本的 cca 不认得它：照没锁定的用。
`install_node` 是直连拿不到安装脚本时经内置代理装客户端用的节点（管理员用 `cca team node Team install 节点` 指定，没指定是空的）。
`mail_forwarders` 见「转发中转」：`doc_problems` 只查样子（最多 64 项、每项不超过 253 字节的字符串：`FWD_MAX`、`FWD_LEN`，管理员写的、导入的超了当场不收），是不是域名、是不是公共邮箱设备上用的时候再查，
不合格的那一项不算；以前的版本不认它（一个都不信）。`account_forwarders` 一样：键是邮箱，值照 `mail_forwarders` 查样子；不是这份配置里的
Claude 账号的那一项设备上不算；3.8.0 以前的版本不认它（单独给的不信，只照 `mail_forwarders`）。
`account_gmail` 见「收登录邮件的 Gmail」：`doc_problems` 只查样子（键是小写的邮箱，值是 `user`、`password` 两个字符串，各不超过 `GMAIL_LEN` 字节），地址、密码
合不合格设备上读的时候再查（`Gmail::of`：不合格的那一项当作没给，照这台设备自己配的），不是这份配置里的 Claude 账号的不算；以前的版本不认它（照它自己配的）。
`login_passwords` 见「登录密码」：`doc_problems` 只查样子（{工具: {小写的邮箱: 不超过 `PW_MAX` 字节的字符串}}，不认得的工具也一样），内容设备上读的
时候一项项过（`doc_login_passwords`：登录不用密码的工具的、这份配置里没有的账号的、不合格的跳过）；以前的版本不认它（登录时照旧自己输）。
`ios_login` 见「iOS 登录」：`doc_problems` 只查样子（对象，`devices` 是 {小写的邮箱: 不超过 `IOS_LEN` 字节的字符串}，怎么连的几项是这样的字符串，`hub_port` 是整数），设备名、地址、路径合不合格设备上读的时候一项项过
（`doc_ios`：不合格的那一项当作没写）；以前的版本不认它（照自己配的），4.1.11、4.1.12 只认 `devices`、`ssh`、`config_home`。
`relay` 见 relay.md「谁定什么」：只带这台设备用得着的（`device_relay`：`via` 只留它的账号用着的节点，中转的节点的定义算进它要的节点里）；`doc_problems` 只查是不是对象，
里面的设备上读的时候一项项过（`doc_relay`：不认得的跳过）；以前的版本不认它（直接连 `via` 里的节点）。一台设备在几个 Team 里、几份 `via` 里有同一个节点时，
每台设备自己选优先用哪个 Team 的中转（`cca relay prefer`）。

## 账号表照配置改（M3 的第一步）

对账、补节点、固定节点都经 `core/policy.rs` 的那几个读取函数（名字是维护者的映射那时起的：映射原来是它们唯一的来源，3.6.0 起去掉了）。它们给的是
各个 Team 给这台设备的配置**合起来的**（照加入的先后，同一个账号先出现的算数）；对账（`reconcile`）、`policy_merge`、`fill_plan`、路由器端的
`--fill-source` 沿用映射那时的规则：

- `core/team.rs` 的 `grants()`：各个 Team 手里验过的那一份配置（一个进程只读一次）。还没同步下来的不算；被管理员移除了的（`sync.json` 是 `removed`）
  也不算——手里那一份不再算数。`lost`、`error` 的照旧用手里的。
- `core/policy.rs`：`mapping(tool)` 是合起来的 [(邮箱, 节点, 哪个 Team 定的)]，`policy_raw` / `policy_map`（节点；配置里写的是路由器上改名以前的旧名字时
  照记下的改名换算：`node_alias`，见 router.md）、`policy_sources`（谁定的：Team 的编号）、`policy_fill`（节点的定义：同名的先出现的算数，策略组照
  第一份有节点的）、`policy_install_node`（安装客户端用的节点：第一个写了的）都从它来。
- 对账时说的话照是谁定的说（`by_whom`：「按「Team 的名字」的配置…」）。事件的代码是映射那时的（`policy_added`、`policy_alias`、`policy_pinned`、
  `nodes_filled`），没改。
- **合并进账号表**（每条命令读账号表都经过 `reconcile`：添加、`cca edit`、启动、同步前都管得到）：配置里有、这台设备上还没有的官方账号加进来
  （`policy_merge`，事件 `policy_added`；别名见下面）。不加的，`policy_missing` 给原因：这台设备上删掉过的（工具状态里的 `policy_skip`：`cmd_rm`、
  `cca edit` 记下——`cca edit` 经 `py policy-have` / `policy-forget`，要在 `py validate` 之前记，不然 ctx 又加回来了——`cmd_add` 清掉）、节点不在可选
  节点里的（加进来整张表就校验不过）。三种工具一样：这台设备还没用过的工具（还没有它的账号表）也马上加进来，账号表随即建出来（`CCA_RO` 下照常
  只在内存里对账、不写）；3.7.12 及以前要等第一次 `cca codex` / `cca agy` 才加（`policy_in_use`，免得白占端口）。
  已经在表里的，节点和配置的不一样就改回配置的、写回账号表（事件 `policy_pinned`：「! … 的出口按「Team 的名字」的配置固定为 …
  （账号表里写的是 …，已改回）」）；`cca add` 加一个配置里有的邮箱时不问节点（`py policy-node`）。这台设备自己的账号（配置里没有的）不动。
  配置要的节点还不在可选节点里、定义在 Team 的配置里的，先加进可选节点（`policy_nodes_fill`，事件 `nodes_filled`，见 fill.md）。反过来，没有路由器、
  走内置代理的设备上，Team 不再带着定义、也没有谁要的节点（用它的账号删了、换了节点）对完账从可选节点里去掉（3.8.8 起，`nodes_prune`，事件
  `nodes_pruned`，见 local-proxy.md「没有定义的节点」）：收起来的账号、Team 给这台设备的账号要的照样留着。有路由器的设备上看路由器：路由器上也没有了的，
  同步路由器时去掉（`nodes_gone`，见 router.md「路由器上删掉了的节点」）。
- **别名**（3.5.3-beta.5 起）：`alias_candidates(工具)` 是合起来的这个工具的 [(邮箱, [(别名, 哪个 Team 给的、这台设备是不是它的管理员、锁定了没有)…])]
  （照加入的先后；Team 的配置里有 `tool_aliases` 时照它里面这个工具的，没有时照 `aliases`；不合规的别名不算）。一个邮箱在几个 Team 里都有别名时用哪个照
  `alias_pick`：先加入的那个，这台设备上「恢复默认别名」选过的（下面）优先，先加入的那个锁定了别名时总是它。管理员那边每个账号都有别名（见下面
  「管理员的设备」的 `default_aliases`：没起过的各工具各自编成「Team 的名字-1」「Team 的名字-2」……，3.7.10 及以前是 `team-1`、`team-2`……）。
  成员设备上，一个工具的账号表里 Team 管的别名每次对账一起分（`team_names`，`reconcile` 在 `policy_merge`、`team_park` 之后；分法是 `solve_names`，3.8.7 起。
  以前是补、跟两步，各有各的撞名处理：`policy_alias_fill`、`team_alias_follow`）。只看现在的样子：同样的账号表、同样的配置分出同样的别名，和先前
  对到哪一步、哪个账号先来的无关；拿分好的再分一遍不变。每个账号是三种之一（`NameRole`）：
  - **照 Team 给的**（`Team`）：刚加进来的（`policy_merge` 只写邮箱加进来，和别的一起分）、只写邮箱又在配置里的、照 Team 给的用着的（`team_alias` 里
    记着、没自己改过：Team 改了别名就跟着改）、锁定了别名的（自己改过的、去掉了别名的也换回来）、没有记录可就是 Team 给的（或者撞了以后的那个）、
    没有记录的以前默认的 `team-N`（Team 给的是默认编的，见下面）、管理员这台设备上没有记录的、它自己的 Team 照位置编的「Team 的名字-N」（3.9.6 起，
    `team_numbered`：3.9.5 及以前管理员这台不记它自己的 Team 给的，号又是照计数编的；号对不上的也换成 Team 现在给的。成员设备上 Team 起的都记着，
    自己起的这个样子的不动）。
  - **不动**（`Fixed`）：这台设备上自己起的、第三方 API 账号、键里没有邮箱的。占着自己的别名。3.9.5 及以前管理员这台设备上它自己的 Team 给的也不动，
    3.9.6 起和成员设备一样照 Team 给的（下面）。
  - **Team 起的、现在没有 Team 给它别名了**（`Stale`，`name_stale`：`team_alias` 里记着、没自己改过，或者管理员这台设备上没有记录、别名是它自己的 Team
    照位置编的「Team 的名字-N」的样子（3.9.6 起），可哪个 Team 都没给这个邮箱别名——Team 不再给这台设备了，这台设备本来就有的账号先留着、问删除还是
    保留，见下面 `team_dropped`）：没人要就留着；哪个 Team 把这个别名给了别的账号就让出来、改回只写邮箱（登录、资料和端口都不变；事件
    `policy_alias`，说「… 的别名原本由 Team 设置，现在没有 Team 再为它设置别名：已按「Team 的名字」的配置让给 …，这个账号改为只显示邮箱」）。有 Team 的配置一时读不出来
    （`unreadable_grants`）时说不准它还给不给，这一次都当不动的（`stale_settled`）。
  分法：照 Team 给的按先后挑——先加入的 Team 给的先挑（`team_rank`，`grants` 的顺序），一样的照账号表里的先后；Team 给的被不动的、先挑的用着（或者加上
  邮箱太长）就换成「Team 的名字-别名」（`alias_fallback`：以前默认的 `team-N` 取 N，别的别名（现在默认编的「Team 的名字-N」也是）接在 Team 的名字后面；
  Team 的名字里别名不能有的字符去掉，太长了截短到 24 格宽），还不行就照旧（只写邮箱的还是只写邮箱；照旧的占着现在的别名，排在前面的也拿不走）。
  先当要换的都换成想要的，一轮轮去掉换不了的（换成「Team 的名字-别名」，或者照旧），没有再要去掉的就分好了（每一轮至少去掉一个，几轮就停）；账号表
  最后一起改：挨个挪一位、两个对调、在前面插进一个都一次分好，不会先用上「Team 的名字-别名」再换回来。用着「Team 的名字-别名」的，Team 给的空出来了
  （用着的改了名、删掉了、先加入的 Team 不再要它了）下一次对账就换回去；Team 改了名字，还撞着的跟着换成新名字的。两个 Team 给了同一个别名（各给各的
  账号）时先加入的那个 Team 给的用它，后加入的叫「Team 的名字-别名」，和哪个账号先来、现在谁用着无关。
  3.8.6 及以前的分法留下的这几种样子，3.8.7 起下一次对账就换好：在前面插进一个账号时新加的那个一直叫「Team 的名字-Team 的名字-N」（加的那一刻 Team
  给它的还被要挪走的账号占着，用了撞了以后的那个，记下以后不再换）；Team 起的、Team 不再给了的账号一直占着它的别名，Team 把它给了别的账号也一样
  （那个账号叫「Team 的名字-别名」）；两个 Team 给了同一个别名时谁先用上归谁。
  记录：哪个别名是 Team 给的记在工具状态的 `team_alias`（{账号目录名: {"a": 账号表里用着的别名, "t": 那时 Team 给的, "tid": 「恢复默认别名」选的 Team 的编号
  （3.8.6 起，没选过没有）}}）：分到 Team 给的或者「Team 的名字-别名」时记下（3.9.5 及以前管理员这台设备上它自己的 Team 给的不记）；照旧的不动；账号表里的
  不是 `a` 了是这台设备上改过（`cca rename`），记着的去掉、不再跟；让出去了、最后只写邮箱、账号不在账号表里也没收起来的，记着的去掉。
  没有记录的 `team-N`：3.5.3-beta.5 各工具一起编号（Codex、Antigravity 的号接在 Claude 的后面），3.5.3-beta.6 照各工具重新编了，旧版本补上的别名没有记录；
  3.7.10 以后默认编的换成了「Team 的名字-N」（见下面「默认的别名」），有记录的照记录换。3.7.10 及以前的成员设备只认 `team-N` 换成 `team-N`：有记录的
  照样跟着换，没有记录的留着 `team-N`，更新以后再换。
  `reconcile` 说的：刚加进来的只说一句「添加了」（`policy_added`，用分好以后的键；用的是「Team 的名字-别名」时接着说为什么：「（「…」已经是 … 的别名）」），
  别的改了别名的是 `policy_alias`（补上的说「已按 …，为 … 设置别名 …」，跟着改的说「已按「Team 的名字」的配置，将 … 的别名改为 …」，换成「Team 的名字-别名」的
  同样接着说为什么；让出来的见上面）。**管理员这台设备也照它自己的 Team 给的别名补、跟**（3.9.6 起，和成员设备一样；锁定别名不锁它：`AliasFrom.locked`
  看 `Grant.admin`，还能自己改）。3.9.5 及以前不补、不跟（管理员这台的别名不动，刚加进来的照它起）：管理员那边默认编的号用过的不再用、各台设备上看着
  号和先后对不上，管理员这台又留着自己的，两边越走越远。
- **恢复默认别名**（3.8.6 起；辅助程序的 `alias-reset`，`cli/src/cmd/aliases.rs`）：把账号的别名改回 Team 给的，记下用的是哪个 Team 的（`team_alias` 那一项的
  `tid`，别名本来就是它给的也记）：以后照它补、跟，几个 Team 都给了别名时不再照加入的先后。这台设备上自己改了别名（`cca rename 账号 新别名`）记着的那一项
  去掉，又照加入的先后；选的那个 Team 不再给它别名了也照加入的先后（`tid` 去掉）。先加入的那个锁定了别名时只能是它（`alias_choices` 只给它，选别的退出码 4，
  跟的时候记录换成没有 `tid` 的）；后加入的那个锁定了只在选了它时算数（`alias_locks`：选了它以后 `cca rename` 改不了，换回别的 Team 给的照样行）。
  - 一个账号：`cca [codex|agy] rename 账号 --team [Team]`（bash 的 `rename_team`）。`py alias-reset choices 键` 第一行是账号的说法，下面一行一个 Team（编号、名字、
    别名、`now` 现在照的 / `same` 账号表里就是它 / `locked`）；没写 Team、又有几个时问（`ask_choice`，`alias.team`，默认是现在照的那个），写了的照编号、名字、
    编号的开头认（`team SEL`，就是 `find_team`）。`apply 键 编号` 拿着锁（`Lock`）改、换键（`rekey`），stdout 是新的键和 Team 的名字。和账号表里别的账号一起分
    （`solve_names`，不退一步）：别的账号都不动，只有别名是 Team 起的、现在没有 Team 给它别名的（`Stale`）用着它时让出来、改回只写邮箱（3.8.7 起，`policy_alias`
    说一声）。退出码 3 是别名被别的账号用着（先给那个账号换个别名）、加上邮箱太长，4 是锁定，5 是没给它、没这个 Team（bash 报成 `alias_invalid`、`alias_locked`、
    `alias_no_team`）。
    换了键就重排启动器（`launchers_sync`），`result` 的 `alias_reset` 带新的键。
  - 所有账号：`cca team reset-aliases [Team]`（`team_reset_aliases`）。`teams` 的第一行是在几个 Team 里都有别名的账号有几个（三种工具的）和前三个，下面是
    各个 Team 给了其中几个；没写 Team、有这样的账号时问优先哪个（`alias.team_all`）。`plan 编号|-` 列出要改的（`>`）、让出别名的（`-`，3.8.7 起：别名是
    Team 起的、现在没有 Team 给它别名了，要改成的就是它：改回只写邮箱）、这次不改的（`!`：新的别名被不改的账号占着、两个账号要改成同一个（先加入的 Team
    给的先挑）、加上邮箱太长）和本来就是的个数；有要改的才问（`alias.reset_all`，`detail` 是这几张单子），`all` 照同一套算法改（`solve_names`，不退一步；每个工具
    存一次账号表、换键），本来就是的也记下 `tid`；没写 Team（`-`）时每个账号照自己选过的。改了就重排两种工具的启动器（`launchers_all`）。这次不改的是 `fail` 的
    `alias_invalid`（在 `result` 前面），一个都没改成也是它；没有 Team 给了别名的账号是 `alias_no_team`。`plan`、`all` 第一行（三个个数）后面另有一列：这张单子的编号
    （优先的 Team、`--hub` 的、各行的 SHA-256 前 16 位）。`--hub 编号`（3.8.6 起，手机上的远程管理用：launch.md「远程管理」）只算会话经这个 Team 的服务器中转的账号
    （`session_hub`，和手机看得到的一样），`teams`、`plan`、`all` 的最后一个参数是它。不能交互时（启动器运行它）不问 `alias.reset_all`，改成
    `consent alias_reset 单子的编号`（默认同意）：手机上同意了带着编号再来，单子变了范围对不上、再要同意。
- **Team 加进来的账号记着是它加的**（工具状态里的 `team_added`：{账号目录名: Team 的编号}，`policy_merge` 照 Team 的配置加的才记）。配置里没有它了
  ——管理员不再给这台设备、退出了那个 Team、被移除了——就收起来（`team_park`：记进 `parked`、从账号表去掉，登录目录和钥匙串不动；事件
  `team_parked`，说的是「已从账号列表中移除（登录信息仍保留，重新分配时无需再次登录）」：给用户看的字一律叫「移出账号列表」），再给回来时照原来的键加回去，
  不用重新登录。正开着命令行会话的先不收（`team_busy`：「但它还有命令行会话在运行，会话结束后再从账号列表中移除」），下一条命令再看。那个 Team 的目录还在、
  配置却读不出来时说不准还给不给（`grant_settled`）：不收。
- **这台设备本来就有的账号**（加入 Team 以前就在账号表里的、自己加的）Team 只管节点、别名，不记成它加的，记在工具状态的 `team_given`（{账号目录名:
  {"team": 编号, "name": Team 的名字}}，3.9.6 起，`team_drop`，`reconcile` 在 `team_names` 之前）。不再给了（同样要 `grant_settled`）不自动收起来：账号
  还在、节点不再被固定，记进 `team_dropped`（同样的两项），说一声（事件 `team_dropped`：「! 「Team 的名字」不再为这台设备分配 … 账号 …。它原本就在这台设备上，
  暂时留在账号列表中；运行 cca team dropped 可以选择删除或保留」），等用户定删除还是保留（3.9.17 及以前是收起来还是留着）：终端里 `cca team sync`、
  `cca team leave` 以后、选账号以前问（bash 的 `team_dropped_ask`：一个账号是删除 / 保留 / 以后再说，几个是全部删除 / 全部保留 / 逐个选择 / 以后再说，
  直接回车是以后再说；选了删除的再照 `cca rm` 确认一次，默认不删；没有要问的不说话；App 的提问会话里、不能交互时不问），
  App 在页顶的提示条里问（`_gui state` 账号的 `team_dropped`，PROTOCOL 2.2），手机经远程管理请电脑做（`team_rm` / `team_keep`；3.9.17 及以前的电脑
  不给 `dropped.del`，手机照旧给「移出账号列表」，发 `team_park`；launch.md「远程管理」）。`cca team dropped delete|keep all|工具:邮箱…` 照着做：
  - 删除（`delete`，3.9.18 起，bash 的 `team_dropped_delete`）和 `cca rm` 一样：先 `py team-dropped pick`（不改东西）核对写的是还没定的（一行一个：工具、键、
    账号目录名、工具的叫法、账号的说法；写了两遍的只算一个），每个账号 `acct_rm_check`（桌面 App 还开着的停下，`app_running`；ChatGPT 账号建过 git 工作树的
    提醒一句），要同意 `dropped_delete`（范围是这几个账号目录名，照 pick 的先后用 `+` 连起来——手机经远程管理删一个时启动器照这个样子替它带上；终端里
    照 `cca rm` 问、默认不删，问以前列出要删的、删掉什么；App 照 consent 事件弹窗），再一个个 `acct_remove`（和 `cmd_rm` 共用：会话里新产生的共享内容并回
    共享主目录、退出登录、删钥匙串里 cca 存的 key、删账号目录、从账号表去掉；各在一个子 shell 里），最后 `team_settle`（对账时 `team_drop` 把删掉的那几个的
    记录去掉；路由器、启动器跟上）。删了的以后 Team 再分配时要重新登录。
  - 保留（`keep`，`py team-dropped`，拿着锁改）：那一项记上 `kept`，以后不再问，账号就是这台设备自己的了。
  - `park`（3.9.17 及以前的 App、手机请的，终端里、新版的 App 不再给这一项）：改记成 Team 加的（挪进 `team_added`），再对一遍时 `team_park` 照 Team
    加进来的那样收（开着命令行会话的等结束；再给回来时照原来的键加回来），bash 接着 `team_settle`。
  Team 又给回来了从 `team_dropped` 去掉、照旧记进 `team_given`；账号不在账号表里了两边的记录都去掉。不写参数是 `list`（一行一个：
  工具、键、Team 的编号、工具的叫法、账号的说法、Team 的名字）或者在终端里问。3.9.5 及以前没有 `team_given`：升级以后对账时，映射里没有了、认得出别名
  是哪个 Team 起的才当是那个 Team 不再给的（`given_before`；有 Team 的配置一时读不出来——`unreadable_grants`——时不这样认）：`team_alias` 里记着、
  没自己改过的（成员设备上 Team 起的别名都记着），照记着的选了的 Team、或者记着的（用着的）是哪个 Team 照位置编的「Team 的名字-N」认；没有记录的只认
  管理员这台设备上它自己的 Team 照位置编的。认不出的（Team 给的是自己起的名字、记着的 Team 已经退出了、别名早就让出去改回只写邮箱了）当这台设备自己的，
  不问，不要了自己删（`cca rm`）。
- **照 Team 的列表排先后**（`team_sort`，3.9.6 起，`reconcile` 在说完别名的改动以后）：一个工具的账号表里 Team 给的账号（映射里有它的，`team_order`：
  先加入的 Team 在前，各个 Team 里照管理员那边列表的先后——默认的别名照它编号）排成一块，放在原来第一个 Team 给的账号的位置，这台设备自己的账号位置
  不动；事件 `team_sorted`。排过的先后记在工具状态的 `team_order`（[账号目录名…]，账号表里有的那几个）：它没变（Team 加、去掉、挪动了这台设备的账号
  才变）就不再排，用户自己调的先后（`cca reorder`、App 里拖、手机上排）留着。排之前记下 `order_base`（和 `cca reorder` 一样：端口池、路由器的摘要、
  启动器和头像的颜色照原来的先后，`base_order`）。终端的选账号菜单、App、手机都照账号表的先后，跟着变。
- **收起来的账号**（工具状态里的 `parked`：{账号目录名: {"key": 原来账号表里的键, "node": 节点, "team": 哪个 Team 加的}}）：不在账号表里，登录目录、
  钥匙串原样留着；再给回来时 `policy_merge` 照原来的键加回来（`parked_key`；别名和这台设备上别的账号撞了就只写邮箱），同一个账号目录，不用重新登录；
  `reconcile` 看到它又在账号表里（给回来了，或者用户自己加回来了）就从 `parked` 里去掉。记下备查的 API key（`cca secrets forget` 清多余的 key 时）、
  邮箱助手的设置（`mail_forget_orphans`）都按收起来的账号留着；`cca restore` 退出登录以前先 `py unpark` 放回账号表，好让它们也退出登录。
  3.6.0 以前关掉维护者的共享时收起来的（没有 `team`）没有谁再放回来，`unpark` 照样放。
- 账号走哪一类同步服务器（`cmd/hub.rs` 的 `route`）看是谁定的：Team 给的是 `HubKind::Team(编号)`，别的（这台设备自己的官方账号、第三方 API 账号）
  哪台都不去（见下一节）。
- 配置什么时候同步：`cca team join`、`cca team sync`；启动时 `team_hook`（在 Team 里、距上次超过一个小时就在后台 `cca _team-sync`：`team_bg_sync`，
  手里的那一份变了——各个 Team 的状态、序号和同步前不一样——就马上 `team_settle`；以前只换本机存的那一份，路由器和内置代理的分流要等下次启动账号才跟上。
  后台的那一个不带提问会话、授权、只读的环境变量：要重载 OpenClash 的不问、不重载，等下次启动时问）。
  换了版本以后的第一条命令不等这一个小时（`update_after` 删掉 `teams/checked`，见 release.md）：一更新就和 Team 对一次，拿到最新的那一版，管理员看到的「手里那一份」也跟着新。
  往云端存、从云端取账号的浏览器时发现手里的配置旧了，也当场同步（browser.md「自动同步」，4.1.12 起）：只换本机存的那一份，在 `teams/<编号>/unsettled` 留个记号，后台的那一趟两分钟后就来，看到记号配置没再变也 `team_settle`（做的时候删掉它）。
  只换了本机存的那一份、还没对账的（后台那一个还没做完）账号表在下一条读它的命令里照新的改；`cca team join / sync / leave`、管理员的 `import / map / alias / publish / attach` 之后马上做完（`team_settle`：
  没配置过路由器的把配置带的节点导入可选节点，`py team-apply` 对一遍，同步路由器，改启动器；刚给的账号还没用过的，在后台把浏览器的资料从云端取下来，browser.md「自动同步」）。
- 管理员自己这台设备默认拿全部账号（`grants` 是 `all`）：Team 里的账号都会加进它的账号表。不要的话 `cca team grant Team 自己这台 none`
  （或者只留几个）。

## 同步经 Team 的服务器（M3 的第二步）

设备统计、记下备查的 API key、折合金额三条管线是「这台设备用得了的每台服务器一条线」（`cmd/hub.rs` 的 `hubs()`）：各个 Team 的服务器
（`HubKind::Team(编号)`，照加入的先后；config.json 写着 `"presence": false` 时一台都没有）。3.6.0 以前排在最前面的维护者的那一台去掉了，三条管线没改：

- 一个 Team 的服务器在这台设备上用得了（`cmd/team.rs` 的 `hub_cfgs`）：接上了服务器、这台设备在 Team 里的密钥在、手里有验过的配置（盐在配置里）、
  没被管理员移除，而且没关掉设备统计（`"presence": false`）。请求拿这台设备在这个 Team 里的密钥签名，盐是这个 Team 的那一份：别的 Team、
  别的服务器上的账号摘要和密文都对不上。
- 账号走哪台：`route` 照 `policy_sources`——某个 Team 给的走那个 Team 的；别的（这台设备自己的官方账号 `own_account`、第三方 API 账号、
  没有邮箱的）哪台都不去：设备统计、记下的 API key、折合金额只在这台设备上（3.6.0 以前退到维护者的服务器，现在不退），`cca devices` 说要和
  自己的别的设备一起统计就建一个 Team、把它加进去（`unrouted_reason`）。
- 状态文件各是各的：`presence/` 和 `cost/` 里 `team.<编号>.` 开头（`HubKind::file`）。退出、被管理员移除（同步配置时知道的）以后把它们删掉
  （`drop_synced`）：不再读它们，而 `cost/` 里那一份是解开了的别的设备的折合金额，不该留在这台设备上。
  删的时候别的进程正好在同步（拿着 `team.<编号>.keys.lock` 之类的锁）时，它收尾写回的几个文件会留下来：服务器已经用不了了，没有害处，
  也不值得为它多做一遍清理。被说谎的服务器骗成「移除了」时丢的只有这些同步的状态和缓存，重新邀请、再同步一次就有了（key 本身在钥匙串里）。
  `cca restore` 的备份也不带 `cost/team.*.remote.json`（卸载时各个 Team 先退出、已经删了；排除清单是第二道：那个 Team 的目录不在了、
  退出时删不到的也不进备份。回归里放一份假的核对）。
- 上报进程每个 Team 一路（配置里的 `rev` 是 team.json 的修改时间：重新加入、配置里换了服务器以后算新的一路）。它一直开着，而各个 Team 的配置
  在一个进程里只读一次（`grants()` 记着）：所以每一圈先 `forget_grants()` 重读，并且盯着 `teams/` 和里面每个 Team 的目录——加入了、退出了、
  同步到了新的配置、被移除了，马上醒来换各路（不只盯已经有一路的：刚加入、配置还没同步下来的也盯着）。`teams/` 是上报进程开着的时候才第一次
  建出来的（这台设备第一次加入）时要到下一圈才开始盯，最多晚一次心跳。
- **没有账号经它时一次都不报**（`Lane::quiet`）：加入了一个 Team、它给的账号却没在用（没登录，或者这个账号是另一个 Team 先给的）时，不必每分钟
  告诉它的服务器这台设备开着。这一路从「报过什么都没开」起步；有会话了照常报、心跳，都关了报一次 `end: none`，然后又不出声。算下一次什么时候
  醒时不算这几路（它们的 `due` 没人动，算进去就成了每秒醒一次）。
- 服务器不认这台设备时（被移除了、服务器的记录没了）不自己重新加入——等管理员；那一路隔 10 分钟再试，
  下一次 `cca team sync`（启动时每小时一次）以后知道是被移除了，这一路就停了。
- 没成的原因前面带着是哪个 Team（`hub_why`：「「名字」的同步服务器：…」）；`cca devices` 里账号不经服务器时的原因照 `hub_missing_why`。
  「服务器太旧」那两句（`COST_OLD`、`KEYSHARE_OLD`，让维护者更新服务器）只对维护者的服务器说过，3.6.0 跟着它去掉了。
- 一个 Team 的密钥文件读不了只是它用不了（`hub_cfgs` 跳过它），别的服务器照常。没有 Team（或者都还没同步到配置）的机器上 `hubs()` 只多两次
  落空的系统调用（`teams/index.json`、`teams/`），不多读 config.json。
- 给界面和脚本的输出里是哪个 Team 写在旁边（可能同时在几个 Team 里，`kind` / `hub` 都是 `team`）：`_gui state` 的 `config.hubs` 里 Team 的项带
  `team`（编号）、`team_name`；账号多一项 `team`——是哪个 Team 给的，不看它的服务器用不用得了，不是 Team 给的（第三方 API 账号也是）没有这一项（没有 Team 的机器
  输出和原来逐字节一样）；`devices --json` 的账号和 `hubs[]`、`cost sync --json` 的 `sync.hubs[]` 里 Team 的也带 `team`。3.6.0 起 `kind` / `hub`
  只会是 `team`（App 那一头见「界面」）。

## 迁移（M4）

### 维护者的映射 → Team（3.6.0 删掉了）

3.5.3 到 3.5.5 这几版里，维护者把映射里的账号 → 节点、别名、安装客户端用的节点、参考节点导进一个 Team（导入映射文件），再给映射仓库上每台机器的
deploy key 各发一个邀请、写进映射（`./policy.sh team`）；机器拉到映射以后拿给自己的那个邀请自己加入，设备密钥就是原来的 deploy key
（`teams/<编号>/id_ed25519`）。这一套连同映射 3.6.0 都删掉了（见「3.6.0 去掉的旧通道」）：已经加入的设备照常用，那把密钥照旧是它在这个 Team 里的
设备密钥（仓库上的 deploy key 删掉也不碍事）；没迁过去的机器升级以后（共享开着、不在任何 Team 里）在终端里说一次怎么加入——向 Team 的管理员
要一个邀请链接，`cca team join`（新生成设备密钥）。留下来的只有邀请指定公钥（`cca team invite --key`，见「管理员这一头」）。

### 自己的同步服务器 → Team

3.5.3 去掉了自己的同步服务器（`cca hub`、服务端的 `--mode own`）：自己的几台设备之间同步改成建一个 Team。设备少、都是自己的，照步骤手动换，
不自动：

1. 一台设备上 `cca team new 名字`，部署服务器（`cca team deploy`，见「部署」）、接上。新建时就选上自己的账号（3.5.5 起，见「管理员这一头」），
   就不用下一步。
2. `cca team import Team --mine`：把这台设备上自己的官方账号（不是别的 Team 给的、不是第三方 API 的）连同现在走的节点、
   别名加进 Team 的配置。节点的定义不带（各台设备自己有：同一个路由器，或者各自的内置代理）。
3. 给别的设备各发一个邀请（`cca team invite`），在那台上 `cca team join`。

换过去以后这些账号的节点由 Team 的配置固定（管理员的设备上 `cca team map` 改），不再是各台设备自己选。折合金额、记下的 API key 各台设备
自己有一份，经 Team 的服务器重新传上去，不丢。不建 Team 的话，自己的官方账号只在这台设备上统计（`cca devices` 说怎么办，见「同步经 Team 的服务器」）。

以前留下的：

- 设备上的 `~/.cca/hub/`（加入信息、这台设备在它上面的密钥）、`hub-hosted.json`（部署到托管平台时还没用上的口令和盐）、`hub-removed.json`、
  `presence/own.*`、`cost/own.*`：升级以后第一条走 `main` 默认那一支的命令（启动账号、`cca add` 这些；`_gui`、`team`、`remote`、`cost`、`update`、
  `restore` 不经过它）看到 `~/.cca/hub/` 或者 `hub-hosted.json` 还在就删掉（bash 的 `hub_leftovers`）；服务器上这台设备的记录不管。没清掉以前它们
  还在，所以 `CCA_DIR_PRIVATE` 照旧挡着 `hub/hub.json`、`hub/id_ed25519`、`hub-hosted.json`，`cca restore` 的备份照旧不带 `hub/hub.json`、
  `hub-hosted.json`、`cost/own.remote.json`（`id_ed25519` 本来就不带）。
- 服务器上以前装的 `/opt/cca-hub`（服务名 `cca-hub`）：安装脚本只让卸载（`cca team deploy --script | ssh root@服务器 sh -s -- --uninstall --dir /opt/cca-hub`）。
  不带 `--uninstall` 指着它、带着 `--team-root` 往那个目录里装都停下（`team_here`、`other_kind`；更早的安装脚本没在 `.cca-hub` 里记服务名，
  `.env` 里有 `CCA_HUB_ADMIT_HASH` 的也认成它）。托管平台上的那一台在平台上删掉。
- 服务端不再认 `--mode own`；拿它的状态文件起 Team 的服务器是从头开始（见「服务端」）。

## 部署（M6）

服务器上只有 Team 的根公钥（公开的），所以装哪都行；麻烦只在「装」本身。三条路：

- **`cca team deploy Team [用户@]主机 […]`**（`cmd/team/admin.rs` 的 `cmd_team_deploy`）：经 SSH 装到自己的 Linux 服务器上，装好了接上
  （`attach`，和 `cca team attach` 是同一段）。装的那一半在 `cmd/hub/deploy.rs`（`opts`、`run_installer`、`ssh_check`、`team_install`，见下面
  「经 SSH 装」）。各台设备该连的地址：`--host`；没写时，装好的那台用的证书就是现在接着的那张（指纹对得上：还是那台服务器，只是更新）就照
  原来的地址，不然照安装脚本定下的（结果行的 `host`：服务器上记着的、`ssh -G` 的 hostname、它看得到的公网 IP），它也没有时说认不出地址
  （`host`：加 `--host`）。地址只由安装脚本定一次，网页端的证书和各台设备连的才是同一个。再运行是更新；写别的服务器就是搬过去（`attach` 记 `moved_from`，原来那台上收尾）。没有 `--reset`：
  设备、邀请都在管理员手里，服务器没有要换的口令。**装的那一段不拿着这个 Team 的锁**（经 SSH 要几分钟，拿着的话这台设备上同步配置、别的管理
  命令都卡着等）：先读出根公钥、现在接着哪台就放锁，装好了再取锁、重新读一遍，接上。装好了接不上（`unreachable`：多半是云服务商的安全组没放行）
  时说放行哪个端口、放行以后再运行一次（服务器上是更新）。
- **在服务器上自己运行安装脚本**（`cca team deploy --script`、发布页上的 `cca-hub-install.sh`）：
  `sudo sh 脚本 --team-root 'ssh-ed25519 AAAA…' [--host …] [--port …] [--relay-port … | --no-relay] [--web-port … | --no-web] [--push … --push-pin … | --no-push] [--docker | --systemd] [--dir …]`，
  最后打出管理员接上它的那一行（`cca team attach Team https://地址:端口 sha256//指纹`，地址和指纹都是公开的）。`--relay-port`、`--no-relay`
  只有这样运行时写得了：`cca team deploy` 不传它们。推送网关（`--push`、`--push-pin`、`--no-push`，两种运行都写得了）见 docs/dev/push.md「Team 的服务器」。
- **托管平台**（`cca team hosted Team [railway] [--dir 目录]`，只在终端里；只有 Railway）：见下面「托管平台」。

**一台服务器上几个 Team**（用户定的：每个 Team 一个服务，服务端进程还是只管一个）：安装脚本（`server/hub-install.sh` 的 `team_setup`）里
服务名、系统用户、容器名都是 `cca-team-<Team 编号的前 8 位>`（编号是根公钥的 SHA-256，脚本里拿 openssl 算，和辅助程序的 `team_id` 一样），
目录默认 `/opt/<服务名>`，端口没写时照上次的、第一次从 18445 起找一个空着的。所以各个 Team 在同一台机器上互不相干：各有各的 unit / compose
项目、证书、数据、`.env`。

- `.env` 里是 `CCA_TEAM_ROOT=`根公钥 `ssh-ed25519` 后面那一段（没有空格：systemd 的 EnvironmentFile、compose 的 `.env`、脚本自己的
  `env_get` 都好读）；服务端两种写法都认。
- 再运行：带 `--team-root`，或者只写 `--dir 那个目录`（`team_here` 照目录里的 `.env` 认出是哪个 Team：更新、卸载）。目录里装着另一个
  Team 的、以前的自己的同步服务器的不碰（`other_kind` → `taken`）——**卸载也查**：写错了 `--team-root`、`--dir` 的话，停的是这个 Team 的
  服务，删的却是那个目录里别人的数据。`.cca-hub` 里记着服务名（`# svc=…`）：`.env` 不见了、坏了时卸载照它停服务、删系统用户；
  不带根公钥再装不行（说带上 `--team-root` 再运行）。
- 一个 Team 在一台服务器上只装一个：systemd 的 unit 里记着别的目录时停下（`other_dir`：照旧用那个目录，或者先卸载它）。
- Docker 方式下 compose 的项目名照服务名（`-p`，`DCP`）：不写的话是目录名，两个 Team 装在同名的目录里（`/a/hub`、`/b/hub`）时
  `up --remove-orphans` 会把对方的容器当成孤儿删掉。
- 自动挑端口（`port_taken`）除了看有没有程序在听，还跳过这台服务器上别的同步服务器（默认目录 `/opt/cca-team-*`、`/opt/cca-hub` 的 `.env`）
  记着用的：没有 `ss`、`netstat` 的服务器上只看得到这个。
- 换端口可以：管理员重新接上（`cca team attach 新地址`），各台设备照配置里的新地址换过来。

### 安装脚本

- 模板 `server/hub-install.sh`（POSIX sh：dash、busybox ash、bash 都要能跑；`$变量` 后面紧跟中文要写 `${变量}`，服务器上的 sh 可能是 bash，
  回归的 lint 也查它）里标着 `# @CCA-HUB-EMBED@` 的那一行，辅助程序的 `installer()`（`cmd/hub/deploy.rs`）换成版本（`CCA_HUB_VERSION`）、
  `team_install` 给的那几项（直接在服务器上运行的那一份是空的）和服务端程序：`CCA_HUB_CORES='X86_64 AARCH64'`（带着哪几种机器的）、每种机器
  一行 `CCA_HUB_CORE_SHA256_<机器名>='…'`（原样的程序的 SHA-256）和一个函数 `hub_core_<机器名>`（里面是 here-document，结束行
  `CCA_HUB_CORE_<机器名>_EOF`：gzip 过的 `cca-core` 的 base64，一行 64 个字符——base64 里没有 `_`，哪一行都不会和结束行一样）。只有模板是
  `include_str!` 编进辅助程序的（改了要重新编），服务端程序不编进去（见下一条）。`cca team deploy --script`（`py hub-installer`）打出的、
  release.sh 放到发布页上的 `cca-hub-install.sh` 是同一份（两种机器的都带，约 10 MB、十几万行；dash、bash 读它、解出程序各要零点几秒、二三十 MB 内存）。模板本身不能运行（没有 `CCA_HUB_CORES`：停下，说用
  `cca team deploy --script` 生成）；卸载时经 SSH 给的那一份不带服务端程序（`team_uninstall`：用不着，少传约 10 MB）。
- 服务端程序就是辅助程序自己：`cca-core team-server`（同步服务器，网页端的文件编在它里面）、`cca-core team-acme`（证书助手），代码在
  `cli/src/server/`；musl 静态链接的 Linux x86_64、aarch64 两份，服务器上不用 Python、不拉镜像、不联网下载（3.6.x 以前是 Python 的
  `cca-presence.py`、`cca-acme.py`，Docker 方式要拉 python 镜像：国内的服务器常常拉不到）。要传过去的那两份从哪来（`cmd/hub/payload.rs`
  的 `linux_cores`）：发布的 cca 文件最后本来就接着四种机器的辅助程序（`cca-core pack`），Linux 的那两段原样拿来、核对 `HELPER_SUMS`
  （这一份 cca 正在运行时被更新换掉了就从 `update/cca.prev` 里拿；两个都对不上版本时说重新运行一次），环境变量指定的一律不认：一个
  环境变量不能让发布的 cca 把别的程序装到服务器上去。仓库里的 cca（开发、测试）用 `CCA_HUB_CORE_X86_64`、`CCA_HUB_CORE_AARCH64` 指的
  （写了哪个就只带哪个），都没写时用交叉编译出来的 `cli/target/<目标>/release/cca-core`（没编过时说怎么编：先 `. ./musl-env.sh`）。
  找不到、坏了的原因码是 `install`。两份都带上、到了服务器上照 `uname -m` 挑（`core_arch`：x86_64 / amd64、aarch64 / arm64），不为了问
  机器种类多登录一次。
- 服务器上怎么换上（都在起服务之前）：`core_pick` 在动手之前查——别的机器（32 位的、riscv……）`die deps`，这一份脚本没带这种机器的
  `die install`；`core_put`（`prepare` 里）把 `hub_core_<机器名> | openssl base64 -d | gzip -dc` 解到 `app/.cca-core.new`，核对 SHA-256
  （`openssl dgst`），试运行一次（`cca-core sh-re-escape ok` 要打出 `ok`：`--dir` 所在的盘挂成了 noexec、程序在这台机器上运行不了时在这里
  停下，说换个目录），再 `mv` 换掉 `app/cca-core`——正在运行的旧进程开着的还是原来那个文件；直接往上写的话内核不让改正在运行的程序。
  哪一步不成都是 `die install`：写到一半的删掉，装着的那一份、`.env`、正在运行的服务都不动。服务器上除了 openssl 还要 gzip（没有时
  `die deps`，说这个发行版怎么装）。
- `--dir`：`/` 下面的一个目录，只认字母、数字和 `._/-`，没有空的、`.`、`..` 这样的一节，末尾的 `/` 去掉，不能在 `/usr`、`/etc`、`/home`、
  `/root`、`/run`、`/tmp` 这些下面（`DIR_HIDDEN`：systemd 方式的 unit 带着 `ProtectSystem=full`、`ProtectHome`、`PrivateTmp`、`PrivateDevices`，
  服务看不到、写不了那里，`/etc` 下面的还能起来、要写状态时才出错；`/run` 重启就清掉）；安装脚本的 `dir_check` 和辅助程序的 `dir_of` 一样查；也不能是几个 Team 共用的证书助手的目录（`/opt/cca-team-acme`，脚本里的 `AD`、`deploy.rs` 的 `ACME_DIR`：它里面也有 `.env`，不拦的话会被当成以前装的 Team，卸载时连证书机构那里的账户一起删掉）。
  要是还没有、空的，或者以前装过的（有 `.cca-hub` 或者 `.env`，`dir_ours`）：别人的目录不碰，里面的 `data`、`certs` 会被 chown，卸载时会删。
- 装好的样子：`.cca-hub`（记着这个目录是安装脚本装的、服务名）；`app/`（755：服务端程序 `cca-core` 755，`name` 644——Team 的名字，下面
  「Team 的名字」）；`certs/`（700：`key.pem` 600、`cert.pem` 644，自签
  P-256、10 年，没有才生成：macOS 的 curl 只给 RSA 和 P-256/P-384 做公钥钉住；私钥不出这台服务器）；`data/`（700，服务端的状态文件）；`.env`
  （600：`CCA_HUB_MODE`、`CCA_HUB_PORT`、`CCA_TEAM_ROOT`、`CCA_HUB_RELAY`、`CCA_HUB_WEB`，有的话 `CCA_HUB_HOST`、`CCA_HUB_WEB_URL`、
  `CCA_HUB_VERSION`；以前 Docker 方式记的 `CCA_HUB_IMAGE` 不再写）。选的都记在 `.env` 里，再运行照旧。文件都先写到旁边再 `mv`（`put`：正在运行的服务读不到半截）。
  网页端的证书不在这里：这台服务器上几个 Team 共用的证书助手放给它（下面「共用的证书助手」）。
- Docker 的另有 `compose.yaml`（`docker compose -p <服务名> -f compose.yaml`：目录里别的 compose 文件、override 不认；容器 `<服务名>`，镜像是本机建的空镜像 `cca-team-runtime:1`（下面「运行方式」），`./app` 只读挂进去、运行 `/app/cca-core team-server`；用户
  10001，只读的根、tmpfs 的 /tmp，去掉所有 capability、`no-new-privileges`，内存 256M、进程数 64（网页端开着时 512：每条 WebSocket 一个线程），
  日志 3×1M；`certs/`、`data/` chown 给 10001）。容器里 HTTPS 听 18445、中转的数据端口 18446、网页端 18447，对外是 `.env` 里的
  端口。它是一份模板：`@SVC@` 换成服务名、`@AD@` 换成共用的证书助手的目录、`@PIDS@` 换成进程数，`@RELAY@…@@`、`@WEB@…@@`（里面套着
  `@NAME@…@@`：记着 Team 的名字时给 `--web-name-file /app/name`）那几处开着时留下、没开时整个去掉（不占端口）。网页端开着时只读挂着共用的
  证书助手放给它的那一份（`/opt/cca-team-acme/webcert/<服务名>:/webcert:ro,z`）。
- systemd 的是 `/etc/systemd/system/<服务名>.service`（系统用户 `<服务名>`、`EnvironmentFile` 是 `.env`、`NoNewPrivileges`、`PrivateTmp`、
  `PrivateDevices`、`ProtectSystem=full`、`ProtectHome`、没有 capability、`Restart=on-failure`、内存 256M、`TasksMax` 照上面的进程数），网页端开着时
  `--web-cert`、`--web-key` 指着共用的证书助手放给它的那一份。运行的是 `<目录>/app/cca-core team-server`。两种方式下都
  监听 0.0.0.0；起来以后等它在 127.0.0.1 上用这张证书回话（`wait_served`：`openssl s_client`，最多 30 秒），起不来时打出最近的日志。
- 运行方式：`--docker`、`--systemd`；不写时上次是 systemd、还能用就照旧，再是 Docker（有 compose 插件、`docker info` 通；只有老的
  `docker-compose` 1.x 的不算：它认不得 `compose.yaml`，重建容器时还会出错），再是 systemd（`/run/systemd/system` 在、有 systemctl）。
  Docker 方式不拉镜像：容器用本机建的一个空镜像 `cca-team-runtime:1`（`RIMG`；`rimg`：本机还没有时 `docker import` 一个空的 tar——
  10240 个 0 字节，不联网、不靠哪个镜像仓库），静态链接的 `cca-core` 从 `app/` 挂进去就能运行；这台服务器上的几个 Team、证书助手用同一个。
  建不了（`docker import` 没成）、`docker compose up` 没成（打出它说的最后 20 行）时，没指定 `--docker` 的改用 systemd，指定了的停下
  （`image`、`start`）。两种方式之间换的时候停掉原来的那个，数据、证书照旧（共用的证书助手照它自己的运行方式：还能用就不换）。
- 中转（远程会话的，见 remote.md「每个 Team 各用各的中转服务器」）：数据端口没写时照上次的、第一次从 HTTPS 那个端口的下一个起找空着的
  （`pick_relay`），被别的程序占着时停下。
- 网页端（手机的浏览器里接入，见 remote.md「网页端」）：端口照样从数据端口的下一个起找（`pick_web`）。这一次开不开再看几样：中转开着、
  认得出地址（`pick_host`：`--host`，没写时照上次记下的 `.env` 的 `CCA_HUB_HOST`，再是 `cca team deploy` 放进的 ssh 的主机名 `CCA_HUB_HOST_HINT`、机器上看得到的公网 IP）、不是内网地址、80 端口给得了证书助手（被别的程序占着、又不是共用的证书助手——或者这个
  Team 以前它自己的——时不行）。开不了时照样装好、说为什么（结果行 `web_off`：`web_port` 端口被占、`host` 认不出地址、`lan` 内网地址、`port80`、
  `acme_old`：占着 80 的是另一个 Team 用以前的安装脚本装的、它自己的证书助手，说是哪个、先用这一版更新那个 Team），选的端口记着、
  再运行时再看；写了 `--web-port` 的，它的端口或者 80 被别的程序占着时停下。
- 网页端的证书：共用的证书助手（`cca-core team-acme`，`cli/src/server/acme/`）向 Let's Encrypt 要（IP 地址的是短期证书），放进 `/opt/cca-team-acme/webcert/<服务名>/`，
  到期前自己续。服务端不等证书就
  起来（`CertCtx`：头一张来之前网页端那个端口一握手就断，隔一秒看一次文件；有了以后换了自己重新读）。安装脚本起好服务以后等证书（`wait_cert`：
  最多 `CCA_HUB_CERT_WAIT` 秒，默认 120；第一次要时证书机构来验证，多半十几秒），拿到了再等服务端在网页端的端口上用上（最多 10 秒）：结果行
  `web_cert ok`，没等到是 `wait`（多半是 80 端口没放行：证书助手过一会儿自己再试）。证书助手起不来时说一声、不等。
- 共用的证书助手（80 端口只有一个：一台服务器上几个 Team 都开网页端时只能有一个程序听它）：服务名 `cca-team-acme`（systemd 的服务名和
  系统用户、Docker 的容器名和 compose 的项目名；不叫 `cca-acme`：3.6.0 以前维护者的设备统计服务器的证书助手容器叫这个，那台服务器上可能还在），装在固定的
  `/opt/cca-team-acme`（每个 Team 的安装脚本都要找得到它，不跟 `--dir`）。里面：`.env`（600：`CCA_HUB_MODE`、
  `CCA_HUB_VERSION`）、`app/cca-core`（从这个 Team 的 `app/` 拷过来的同一份；Docker 的还有 `app/ca.pem`，见下一条）、`teams/<服务名>`（root 的、644：这个 Team 登记的地址，就是它的 `CCA_HUB_HOST`）、`store/<种类>-<值>/`
  （700：一个地址一张，`privkey.pem` 600、`fullchain.pem` 644；几个 Team 同一个地址时只要一张——同样的证书 7 天最多发 5 张）、`webcert/`（711）
  下面每个 Team 一份 `webcert/<服务名>/`（证书助手的用户、这个 Team 的组，2750：放进去的文件跟着它的组，私钥 640——只有这个 Team 读得了自己的
  私钥，不用另建一个共用的组；Docker 的 Team 的组是 10001）、`acme/`（700，证书机构那里的账户的私钥）。证书助手照 `teams/` 里登记的去要
  （`cca-core team-acme --teams --store --out`，见 remote.md「证书从哪来」），过几秒看一次登记的变了没有。
- 第一个开网页端的 Team 装上它（运行方式照这个 Team 的；装着的照旧，还能用的话：`acme_mode`），后面的 Team 只是登记；网页端开着的每次装都换上
  这一版的程序、重新起它（`acme_start`，在这个 Team 的服务起来以后）。证书助手连 Let's Encrypt 时要验它的证书：`acme_start` 先找这台服务器的
  CA 证书（`ca_bundle`：`/etc/ssl/certs/ca-certificates.crt` 等几个发行版各自的位置，证书助手自己找的那几个都在里面），找不到时说装
  `ca-certificates`、这一次不起它（这个 Team 的服务已经在运行：照样算装好了，装上以后再运行一次）；Docker 的容器是空的，那一份拷成
  `app/ca.pem`、命令里带 `--ca /app/ca.pem`（每次重新拷；不直接挂 `/etc` 下的文件：SELinux 的机器上挂载要改系统文件的标签），systemd 的
  它自己照那几个位置找。这个 Team 不再用网页端（`--no-web`、这一次开不了）时去掉它的登记和那一份
  （`acme_leave`）；没有 Team 用了就停掉它、删掉 unit / 容器（证书、账户留着，再开时接着用，不再要一张）；卸载最后一个用它的 Team 时连同目录、
  系统用户一起删掉（说一声）。Docker 的：compose 项目 `cca-team-acme`，用户 10001，`80:18080`，挂 `./app`、`./teams`（只读）、`./store`、`./webcert`、
  `./acme`，内存 128M、进程数 32。systemd 的：`cca-team-acme.service`（系统用户 `cca-team-acme`，直接听 80：只给 `CAP_NET_BIND_SERVICE`）。
  证书助手和 Team 的运行方式可以不一样（目录的组照 Team 的）。
- 从 3.5.3-beta.4 以前的装法迁过来（每个 Team 自己一个证书助手 `<服务名>-acme`，占着 80 端口，证书在 Team 目录的 `webcert/`、账户在 `acme/`）：
  更新这个 Team 时停掉、删掉它自己的（Docker 的是同一个 compose 项目里的孤儿：`--remove-orphans`；systemd 的 `drop_unit`），服务起来以后
  `webcert/` 里的证书搬进 `webcert/<服务名>/`、`acme/account.key`（共用的还没有时）搬进 `acme/`，Team 目录里的 `webcert/`、`acme/`、
  `app/cca-acme.py` 删掉；证书助手看到 `store/` 里还没有、Team 的那一份里有还用得了的就接着用（不再要一张）。
- 从 3.6.x 以前的装法换过来（服务端是 Python 的：`app/cca-presence.py`、`app/web/`，证书助手是 `app/cca-acme.py`，unit、compose.yaml 里运行的
  是 `python3`，Docker 的 `.env` 记着拉到的 python 镜像 `CCA_HUB_IMAGE`）：用这一版再运行就是平常的更新——`certs/`、`data/`、端口都不碰，
  指纹不变，管理员和各台设备不用重新接；unit / compose.yaml 重写成运行 `cca-core`，`.env` 不再写 `CCA_HUB_IMAGE`；新的服务在回话了
  （`wait_served` 过了）才删掉 `app/` 里以前的那几个文件——没换成时它们还在：`rollback` 把 unit / compose.yaml、`.env` 换回 Python 的、照原来的方式
  重新起来（以前的安装脚本再运行一次也回得去）。共用的证书助手在
  `acme_start` 里一样换（证书、账户接着用，不再要一张）。以前拉下来的 python 镜像不删（不是这一份脚本建的）。反过来也行：3.6.x 的 cca
  再部署（退回旧版本，或者另一台还没更新的管理员设备）时，它的安装脚本照旧拉 python 镜像（systemd 方式要服务器上有 python3，没有时它自己的
  `pick_mode` 在动手之前停下）、把 unit / compose.yaml 写回 Python 的，`app/cca-core`、空镜像留着不碍事；再用这一版运行又换回来。两头
  轮着来，数据、指纹都不变，设备照旧连得上（2026-11-25 在假服务器上两种方式都走过：这一版 → 3.6.9 的脚本 → 这一版；3.6.9 的脚本卸载时
  不认识那个空镜像，留在服务器上）。所以这几样不能动：目录和服务的名字、`.env` 里的那几项、`certs/`、`data/` 的样子。
- Team 的名字：`--name`（`cca team deploy` 放进 Team 的名字，单引号写成 `'\''`：`shq`）写进 `app/name`（644），没写时留着上次的；网页端开着时
  服务端带 `--web-name-file`（服务端的 `web_name`：第一行，1～64 个字符、没有控制字符，不对时照旧叫 cca），网页的标题（`cca 远程会话（名字）`）、
  手机主屏幕上的名字（`apple-mobile-web-app-title`、manifest 的 `name` / `short_name`：`cca 名字`）带上它（`web_named`，转义过）。安装脚本查：
  没有换行，`${#NAME}` 最多 256（dash 数的是字节）。
- 没装完时换回原来的（`rollback`）。动手之前（`save_prev`，在 `prepare` 前面）原来的 `.env`、unit、compose.yaml 各拷一份放在目录里
  （`.env.prev`、`.unit.prev`、`.compose.prev`；原来没有的不留，都拷好了才算数），服务端程序在 `core_put` 换上之前留一个硬链接
  （`app/.cca-core.prev`；文件系统不支持时挪开）。`die`（先说为什么，再换回；这中间不理会 HUP、INT、TERM、PIPE）或者被打断（`trap` 了这几个，
  SSH 断了以后往 stdout 写是 SIGPIPE）时照它们换回去：拷到旁边再换上（unit 照 `/etc/systemd/system` 的 SELinux 标签），原来没有的删掉——第一次装的
  不留 `.env`、unit、compose.yaml，原来没有的服务端程序留着（不碍事）。已经动了服务（`STARTED`：`prepare` 之后，停原来的、起这一次的）的话先停掉
  这一次起的（换了运行方式时它占着端口：`compose down`、`systemctl disable --now`），`daemon-reload`，原来装过的照原来的方式（`OLD`）重新起来
  （`relaunch`：`certs/`、`data/` 和网页端那一份证书的组照原来的方式 chown 回去；Docker 的 `compose up`，systemd 的 `reset-failed`、`enable`、`restart`），说一声
  起没起来。所以更新、换运行方式、从 Python 的换过来没成时，原来的服务照旧在运行，管理员和各台设备不用做什么；下一次照原来的判断是新装还是更新。
  rollback 里的 `systemctl` 最多等 120 秒（`tmo` 到时候发 KILL：这时 TERM 是忽略着的，子进程也忽略）。服务用这一次的起来了（`wait_served`
  过了）才删掉那几份（`drop_prev`）、不再换回：起来以后再换回的话，跑着的服务和 `.env` 对不上。所以打结果时 SSH 断了（管理员那头是 `ssh`）
  服务器上已经是这一次的，管理员这台照旧接着原来的，再部署是更新、接上新的。
- 直接在服务器上运行：打出接上它的那一行要有地址（第一次装、换了端口），没有时有终端就问、没有就停下要 `--host`（`die host`）；最后说网页端
  怎么样了（`web_say`）、要放行哪些端口。只是更新（端口、证书都没换）时不再打那一行；证书是新生成的（原来的不见了）时说管理员要照新的
  那一行重新接上。
- 卸载：`--uninstall --dir 目录`（删除 Team 时 `cca team leave` 经 SSH 运行它，见「删除 Team」；手动的话
  `cca team deploy --script | ssh root@服务器 sh -s -- --uninstall --dir /opt/<服务名>`）：只认装过的目录（有 `.cca-hub` 或者 `.env`，没有是 `none`），
  带着 `--team-root`（`CCA_HUB_TEAM_ROOT`）时目录里装的是别的 Team 的停下（`taken`），停掉、删掉程序、证书、数据、`.env`、unit（连同以前它自己的证书助手的）
  和系统用户，去掉它在共用的证书助手那里的登记和那一份（最后一个用它的 Team：连同证书助手一起删掉）；Docker 方式的那个空镜像试着删一下
  （还有容器用着它——别的 Team、证书助手——时 Docker 不让删，最后一个卸载的才真的删掉）；手动卸载的说管理员要换一台接上
  （`cca team attach`），或者各台设备退出（`cca team leave`）。
- 防火墙：脚本不动。systemd 的端口经 ufw、firewalld：开着又没放行时说放行的那一行（`fw_hint`；Docker 发布的端口不经它们）；云服务商的安全组
  最后总要说一句（HTTPS 的端口、中转的数据端口，网页端开着时还有它的端口和 80）。

### 经 SSH 装（`cca team deploy`）

- 安装脚本从 ssh 的 stdin 给过去，前面放进 `CCA_HUB_MANAGED=1`、`CCA_HUB_TEAM_ROOT='根公钥后面那一段'`，命令里没写 `--host` 时
  `CCA_HUB_HOST_HINT='ssh -G 的 hostname'`（服务器上没记着地址——第一次装、搬过去——才用它：更新时不拿 ssh 的主机名盖掉记着的，ssh 走的
  可能是内网地址、别名），和 `set -- --dir … [--name '名字'] [--port …] [--no-web | --web-port …] [--push '…' --push-pin '…' | --no-push] [--host '…'] [--docker|--systemd]`（`--host` 只是命令里写的：
  网页端的证书要在装之前定下地址，地址由安装脚本定）。ssh 带 `-T`（不要伪终端：脚本从 stdin 过去，ssh 配置里写了 `RequestTTY` 也不要）和 `ServerAliveInterval=30`
  （网慢时传约 10 MB 的安装脚本、等服务起来，都可能一阵没有输出）。在服务器上运行的是 `sh -c '…'`（登录 shell 不一定是 sh）：root 直接 `sh -s`，别的用户能免密码 sudo 就
  `sudo -n sh -s`，要密码时什么都不运行、说用 root 登录（`root`）。
- 脚本的进度写 stderr（ssh 转过来，直接给用户看），结果一行一项写 stdout（`report_managed`：
  `CCA-HUB mode|port|host|relay|web|web_cert|web_off|pin|state|ok`，`host` 是这次定下的地址，认不出时不说；没成是 `CCA-HUB fail 原因码 说明`），
  `report` 读，`fail_code` 换成辅助程序的原因码（`root`、`deps`、`image`、`port`、`taken`（那个目录里装着别的）、`usage`、`start`、`host`，
  认不出的当作 `install`），bash 里是 `team_` 加上它（`team_fail`）。
- ssh 15 秒连不上算没连上（`ConnectTimeout=15`）；没有终端（App 里、`PROMPT_GUI`，或者没有 /dev/tty）时带 `--batch`（`BatchMode=yes`），ssh 退出码
  255、又没有结果是 `ssh`。整个最多等半个小时。参数不对辅助程序先查（`opts`：`usage`），不连服务器；bash 自己查的（不认得的选项、多写了服务器）
  也是 `team_usage`。
- 成了：stdout 是 `sh` 的 键=值（`mode`、`state`、`port`、`relay`、`dir`、`lan` 地址只在内网、`host`、`device`、`members`、`stored`、`note`、`svc`、
  `web`、`web_cert`、`web_off`），bash `eval` 它，说部署了还是更新了、要放行哪些端口、网页端怎么样了，地址是内网的 `fail_warn team_lan`，接着
  `team_settle`，`result` 的 `team_deployed`。
- 装好以后记下装到了哪（`admin.json` 的 `deploy`：目标、SSH 端口、目录、`-i` 的私钥，见「删除 Team」）。再部署时写的（App、终端里问到的）就是
  记下的那台：没写的 `-p`、`-i`、`--dir` 照记下的（`team_deploy` 读 `team-leave plan` 后面那几栏，只认记下的、照默认猜的不算；私钥文件不在了
  plan 不给），这一次又记下它们；写了别的服务器（搬过去）的只照写的。3.6.5 以前 App 里的「更新服务器」不认记下的私钥（照 ssh 的配置登录，
  还把记下的私钥清掉），`--dir` 装在别处的更新会在默认目录装成新的一份。

### App 里

问服务器、查登录、问密码、给出加公钥那一行的几段（`hub_deploy_ask`、`hub_deploy_where`、`hub_pubkey_ask`、`hub_deploy_run`）的名字、题号
（`hub.deploy`、`hub.password`、`hub.pubkey`）、原因码 `hub_ssh`、交给终端的 `hub_deploy` 是原来部署自己的同步服务器时起的，照旧（PROTOCOL 4.1、
4.6）；是哪个 Team 由 `DEPLOY_PY` / `DEPLOY_WORDS` / `DEPLOY_WHAT` / `DEPLOY_FAIL` / `DEPLOY_AT` / `DEPLOY_MSG` 说（`team_deploy` 设好），所以表单的
标题和说明说的是这个 Team。

- `hub_deploy_ask`（`PROMPT_GUI`，不写服务器）：先问一页（`hub.deploy`：地址、SSH 用户（可以空着：照 ssh 的配置，3.6.5 起）、端口；部署时
  记下的那台预填它——记下的没写用户的用户一栏是空的，没写端口的是 22；没记下、接着服务器的预填它的地址和 root、22；`message` 说是更新、填别的服务器就是搬过去，
  记下了私钥的还说照哪把登录），再 `py team-deploy 编号 目标 --ssh-port 端口 [--identity 私钥] --batch --check` 查登录得上不（`ssh_check`：
  只运行 `true`，什么都不装；填的就是记下的那台时带着记下的私钥：`F_ident`）。不成时 stdout 是 `ssh_trouble` 按 ssh 最后说的话分的原因码：
  - `ssh`（连不上：地址、端口不对，主机名解析不了……，`SSH 连不上 目标：ssh 说的最后一行`）带着原因重问这一页；
  - `ssh_auth`（密钥登录不了、服务器认密码或者 keyboard-interactive；还有 `Too many authentication failures`：ssh-agent 里的密钥太多，服务器只让
    试几次（`MaxAuthTries`），没轮到密码就断了，`LogLevel=ERROR` 时这是 ssh 说的最后一句）接着问密码（`hub.password`）；
  - `ssh_keyonly`（服务器不让用密码、只认密钥）接着 `hub_pubkey_ask`：一页 `hub.pubkey` 给出在服务器上运行的那一行（`hub_key_file`：`~/.ssh` 里
    ssh 默认会试的 id_ed25519、id_ecdsa、id_rsa 第一把有公钥文件的；`echo 公钥 >> ~/.ssh/authorized_keys`，用户在云服务商网页上的远程登录里
    运行），选「加好了，再试」再查（还不认带着原因重问，这回认密码了回去问密码）；还没有密钥的先问要不要生成一把（`ssh-keygen -t ed25519 -N ''`，
    `~/.ssh/id_ed25519` 已经有了、只缺公钥文件的不覆盖，说怎么补）；私钥有密码（App 里没法输）、要用别的私钥的选「在终端里部署」：
    `gui_terminal hub_deploy`，`argv` 是 `team deploy <编号的前 8 位> 用户@地址 -p 端口`，App 照 `terminal` 事件交给终端；
    照记下的私钥（`F_ident`）登录不了的不给这一页（ssh 只试那一把，加这台 Mac 的公钥没用；有密码的私钥 App 里也没法输）：`hub_ssh` 停下，
    原因里说不认哪把私钥、在终端里怎么做（同删除时）；
  - `ssh_hostkey`（主机密钥和 known_hosts 里的不一样：说 `ssh-keygen -R`）是 `hub_ssh`，停下。
- 问到的密码经 `askpass_run`（和配置路由器的 `router_ssh_password` 共用：700 的临时目录里的 FIFO，写的一方是 bash 内建的 printf，askpass 读一次
  就删掉，ssh 再问读不到东西也不会卡住）交给 `--askpass --check`：用了密码还 `Permission denied`（服务器认密码）是 `ssh_denied`（密码不对，重问，
  最多三次：错得太多，服务器上的 fail2ban 这类会封这个地址；服务器两种都认时 ssh 一次连接错两回：keyboard-interactive 用了密码，`password`
  拿到的是空的。很多系统默认不让 root 用密码登录（`PermitRootLogin prohibit-password`），却照样问密码、照样说 `Permission denied`：这边分不出来，
  用户是 root 时原因里提醒换成能免密码 sudo 的用户）；用密码那一次才看出来的 `ssh_keyonly`（多半是密钥太多，说在 `~/.ssh/config` 里写
  `IdentitiesOnly`）、别的 `ssh…` 是 `hub_ssh`，停下。对了以后部署那一次也经它（`hub_deploy_run`：部署只有一次要登录的连接，`ssh -G` 不登录）。
- App 里（`--check`、`--askpass`）没人能答要不要认这台主机：第一次连的认下（`StrictHostKeyChecking=accept-new`，和终端里答 yes 一样，变了照样拦；
  要 OpenSSH 7.6，Mac 上的都够新），命令行里没有终端（只有 `--batch`）的照旧不认没见过的主机（ssh 自己说 Host key verification failed），
  `LogLevel=ERROR` 不让「Warning: Permanently added」混进 ssh 最后说的那一行；`--askpass` 带 `PubkeyAuthentication=no`、
  `PreferredAuthentications=keyboard-interactive,password`、`NumberOfPasswordPrompts=1`，不带 `BatchMode`（它连 SSH_ASKPASS 也不问）。
- 终端里不问这些：服务器写在命令行上，ssh 自己问密码、问要不要认这台主机（有终端时不带 `--batch`）；终端里没写服务器（App 失败页的「改在
  终端里完成」交过来的就是不带服务器的 `cca team deploy 编号`）时 `hub_deploy_where` 先问地址、SSH 用户、端口（预填同 `hub_deploy_ask`：
  记下的那台，没记下的接着的地址、root、22；记下的没写用户的，用户这一问留空是照 ssh 的配置），没有终端的照旧说用法。
- `cca team new` 在 App 里不写名字时问（`team.new`，校验 `teamname`），接着一页多选问放进哪些账号（`team.accounts`，见「管理员这一头」），
  成了是 `team_created`；部署成了 `team_deployed`，地址是内网的另有 `team_lan`。
- 页面：Team 卡片下面「新建 Team…」（`Handoff.teamNew`），还没接上服务器的 Team 那一行有「部署到我的服务器…」，接着的在「更多」里
  「更新服务器、搬到别的服务器…」（`Handoff.teamDeploy`）。托管平台在 App 里还没有页面（卡片下面那句话说在终端里运行 `cca team hosted`）。
  截图场景 `flow-team-deploy`、`flow-team-password`（夹具 `flow_team_deploy.flow`）。

### 服务器要更新（3.7.1 起）

新版 cca 要靠服务器新加的东西时（1 是 3.7.0：认 iPhone 上的 cca App；2 是 3.7.5：手机上看账号的额度、额度用完和恢复的通知，见
docs/dev/remote.md「手机上的账号」；3 是 3.7.10：一台设备同时 101 个可以接入的会话——以前 8 个——，票据、连接数、限流跟着放宽，见 remote.md「一台设备 100 个会话」，
cca 的启动器照记下的级别决定最多起几个会话，见 launch.md「启动器」），旧服务器要重新部署一次。4 是直推（Android 上的 cca App 自己连着服务器收通知，
push.md「直推」）：只给手机用、cca 自己不靠它，所以 `SERVER_NEED` 还是 3（旧服务器不提示更新）；App 照 `push_set` 回的 `direct` 知道这台服务器推不推得了。
5 是入口（下面「入口」），6 是会话共享（remote.md「会话共享」）：用到它们的人才要，`SERVER_NEED` 也没动；用的时候服务器不认（404，或者 `pair_open` 回的里面没有 `share`），cca 当场说先让管理员更新服务器（`cca team deploy`）。服务端有一个级别（`server::LEVEL`，
`GET /v1/version` 回 `{"v":1,"level":N}`，不用签名，3.7.1 起有；没有这个地址、回 404 的看 `GET /v1/health`：中转那一项里有 `guests`
的是 3.7.0，算 1，没有的算 0——手动关掉了手机（`--no-guests`）的 3.7.0 也算 0，更新一次就好了），cca 这一版要的是 `team::SERVER_NEED`、少了什么是
`SERVER_WHY`（服务端加了 cca 要靠的东西时两边一起加一、改这句话）。同步配置成功时（`sync_locked`）顺便问一次，记进 `sync.json` 的 `level`
（没问到照记着的；测试用的记录 curl（`tests/kit/fleet.rs` 的 `CURL`）把这两个 GET 也记下，请求体是空的，`sent` 不算它们），`team ls --json` / `config.teams[]` 给 `server_level`、`server_update`（PROTOCOL 4.14）。App 在 Team 下面多一行橙色的提示：
建 Team 的设备带「更新服务器…」（同「更多」里的那一项），别的设备说请管理员更新；终端里 `cca team ls` 也说一句。部署完 cca 会同步一次，提示就没了。

测试里写死的只有 cca 要的级别和原因的字（`tests/team.rs` 的 `server_level`、regress「服务器要更新」那一条，夹具 `macos/Tests/Fixtures/state.json`：和
`SERVER_NEED`、`SERVER_WHY` 一起改）。服务器自己的级别哪儿都不写死，`LEVEL` 单独加一（像直推那一次）测试不用动：服务端的单元测试照 `LEVEL` 算，
黑盒的只看记下的就是服务器说的（`server_level` 另让假的回答说 7）、比 3.7.0 的 1 高，Mac 的契约测试只看要的比服务器的高。

### 删除 Team（卸载它的同步服务器，3.6.3 起）

管理员的 `cca team leave` 就是删除这个 Team：以前只删这台设备上的（根密钥没了），服务器上的服务一直留着、没人管。现在先经 SSH 卸掉它，卸好了
再删这台设备上的。

- 去哪卸（辅助程序 `admin.rs` 的 `undeploy_plan`，`team-leave plan` 那一行后面的四栏：目标、SSH 端口、目录、记下的；部署时写了私钥的再加一栏私钥）：
  `cca team deploy` 装好以后在 `admin.json` 记下 `deploy`（`target`、`ssh_port`：没写是空的、照 ssh 的配置，`dir`，`identity`（3.6.4 起）：`-i` 的绝对路径——`~/`
  换成主目录、相对的接上当时的目录，没写是空的；没接上也记：服务器上装着），照它；每次部署都照这一次的重记（再部署到记下的那台、没写 `-i` 的照记下的那把，见「经 SSH 装」；写了别的服务器又没写 `-i` 的就没有）。
  私钥文件不在了不给那一栏（照 ssh 的配置登录）。从接着的一台换到别的地址（`cca team attach` 接上了别的）就不算了（新的那台不知道是怎么装的）。没记下的（以前的版本部署的、手动装的）照部署的默认猜：`root@`服务器的地址、22、
  `/opt/cca-team-<编号的前 8 位>`（最后一栏是 0，同意的说明里说是猜的、不对怎么写清楚）；猜错了没关系：安装脚本带着根公钥核对目录里装的是不是
  这个 Team 的（`taken`），没装是 `none`，都什么不动、算没卸成。证书照证书机构验的（没钉指纹：托管平台、自己配的反向代理）不是安装脚本直接装的，
  不猜：说要自己到那里删掉。没接上、没部署过的只有本机的。
- 命令行：`cca team leave Team [[用户@]主机] [-p 端口] [-i 私钥] [--dir 目录] [--keep-server]`：写了服务器的照写的；写的就是记下（猜）的那台时
  （App 交给终端的 `cca team leave 编号 目标 -p 端口` 也是），没写的 `-p`、`-i` 照记下的；写了别的服务器的 `-p`、`-i` 只照写的。`--dir` 也能单独改；
  `--keep-server` 不卸（不能再写服务器这些）。成员写了这些是 `team_usage`（成员退出不碰服务器）。同意（`team_delete`）的说明里说经 SSH 登录
  哪台（端口、私钥）、删掉哪个目录、根密钥没了，别的设备从此同步不到配置（手里的照旧能用，各自 `cca team leave`）。
- 卸（bash `team_undeploy`，辅助程序 `team-undeploy`：`deploy.rs` 的 `team_uninstall`）：和部署同一个安装脚本、同一套 SSH（`run_remote`），前面放进
  `CCA_HUB_MANAGED=1`、`CCA_HUB_TEAM_ROOT` 和 `set -- --uninstall --dir 目录`；成了 stdout 是目录，`team-leave apply 编号 --server-gone`（服务器刚卸掉了，
  不再请它移除这台设备），`result` 的 `team_left` 说卸掉了哪台上的哪个目录。原因码照部署的（`ssh…`、`root`、`taken`；`none` 是 `install`），
  说给人听的话照 `Job::Undeploy`（「再卸载」「在终端里运行 cca team leave」「在 cca App 里删掉这个 Team」）。
- 卸不成时：有人能答（终端、App 的提问会话）问要不要仍然删掉、服务器上的服务留着（`team.keep_server`，默认否，说服务器上怎么自己卸载）；没人能答
  （脚本、App 以前的那种先同意再重跑）不删，`fail` 的 `team_…`，原因里说确定只删这台设备上的就加 `--keep-server`。
- App 里（「删掉这个 Team…」，`Handoff.teamDelete`）是提问会话：同意当场问（`consent.team_delete`），登录照部署的那几段（`hub_login`：服务器已经定了，
  不问地址，部署时写了私钥的照它查（`F_ident`：App 里没法写 `-i`）；`hub_login_more`：问密码 `hub.password`、只认密钥时 `hub.pubkey`，「在终端里卸载」
  交给终端的是 `cca team leave <编号的前 8 位> 目标 [-p 端口]`）。照记下的私钥登录不了、服务器只认密钥时不问 `hub.pubkey`（ssh 只试写的那把：
  这台 Mac 默认的那把加到服务器上也没用；有密码的私钥 App 里也没法输），算登录不上，原因里说不认哪把私钥（`ssh_trouble` 写了 `-i` 时的说法）。
  这几段说给人听的「部署」「卸载」照 `DEPLOY_VERB`；`DEPLOY_SOFT` 时登录不上不停下（`hub_ask_fail` 把原因码、原因放进 `DEPLOY_CODE`、`DEPLOY_WHY`，
  返回 2），接着问 `team.keep_server`。成员退出照旧是先同意再重跑的无交互命令。演示夹具 `flow_team_leave.flow`。
- 卸载 cca（`cca restore`）不卸各个 Team 的服务器：确认清单里说要一起卸掉的先 `cca team leave`。

### 托管平台

- `cca team hosted Team [railway] [--dir 目录]`（`py team-hosted`，`cmd/hub/hosted.rs` 的 `team_files`）：没有服务器时部署到 Railway
  （2026-11 调研过的；Cloudflare 那种要另写一份服务端，不做）。托管平台只有它这一家，平台可以不写；只在终端里（App 不调这条命令）。
  以前还有国内的 Sealos，去掉了：它的表单只能把服务端程序当成文本的配置文件挂进容器，服务端换成编译好的程序（cca-core）以后挂不进去，
  要用它就得先把容器镜像推到镜像仓库里。现在写 `sealos` 是 `team_usage`（说换 Railway 或者自己的服务器 `cca team deploy`），
  以前不写平台时问的那一题（`hub.platform`）也不问了（PROTOCOL 4.6 里那一行留着：删掉要升 `GUI_API`）。
- 服务端是同一个程序，平台做 HTTPS：`--behind-proxy`（只说 HTTP；限流按 `X-Forwarded-For` 的最后一项，同一个 IP 的连接数不限）；平台上
  只给得了环境变量和一条命令，所以 `CCA_HUB_HOSTED=1` 等于 `--mode team --behind-proxy --listen 0.0.0.0:8080 --state /data/state.json`（端口固定
  8080：Railway 的 `PORT` 不用，`railway domain --port 8080`），`/data` 不在时不启动；根公钥是 `CCA_TEAM_ROOT`（`ssh-ed25519` 后面那一段）。
  生成的设置里没有中转、网页端：托管平台上的 Team 服务器不给远程会话做中转。
- 生成部署文件（目录默认 `~/<服务名>-railway`；目录里只能有这几个文件和点开头的，不然 `dir`；这几个文件再运行时照样覆盖——更新要的——
  `fs::put` 跟着符号链接写，目录里有人放了同名的链接时写到它指的地方）：服务端程序 `cca-core`（755：Linux x86_64 的那一份，`payload.rs` 给的，先写到旁边再换上；
  这一份 cca 没带它是 `install`）、`README.md`（第一次部署、更新的步骤）、
  `Dockerfile`（`FROM scratch`、`COPY cca-core /cca-core`、`ENV CCA_HUB_HOSTED=1 CCA_TEAM_ROOT=…`、`CMD ["/cca-core", "team-server"]`：镜像里
  只有这一个静态链接的程序；以前的版本生成的 `cca-presence.py` 还在目录里时容许，写好以后删掉；不用 railway.json：它的 config-as-code 已经不推荐了，
  挂载存储也没写进文档）。文件里只有根公钥（公开的）。stdout 是 `sh` 的 键=值（`dir`、`steps`、`tid`、`name`、`svc`）。`steps` 是要做的几步，
  一行一条命令（`cd 目录`、`railway login`、`init --name <服务名>`、`add --service <服务名>`、`volume add --mount-path /data`、`up --detach`、
  `domain --port 8080`；没有 `#` 注释：交互的 zsh 默认不认它）。
- 部署好了：`cca team attach Team https://平台给的地址`（平台给的地址只到主机名：没写端口时 `cmd_team_attach` 补上 443（`with_https_port`），
  再照 `url_ok` 查；不写指纹：照系统的证书机构验平台的证书，curl 不带 `-k`、`--pinnedpubkey`；验不过接不上）。
  这个 Team 已经接着一台没有指纹的服务器时再运行是更新（步骤只剩换上新版的程序：`railway up --detach`），数据在 `/data` 里照旧，
  设备不用重新加入。

还没做的：托管平台的那一页（App 里）；Railway 上没真的部署过 Team 的服务器（步骤照它现在的文档写，生成的 README 里说以平台现在
的界面为准；`FROM scratch` 的镜像里 `COPY` 进去的程序留不留着可执行位也没在它上面看过）；换成 cca-core 的这一版安装脚本还没在真的 Linux
服务器上运行过——`docker import` 建的空镜像、空容器里的 DNS（Docker 挂进去的 `/etc/resolv.conf`）、SELinux、老的发行版、`sudo` 下传约 10 MB 的
脚本、从 Python 那一版就地换过来，都只在假服务器上走过；Python 服务端的那一版在一台真的 Linux 云服务器上用 Docker 装过、更新过多次（2026-11-22 起，`cca team deploy` 经 SSH：同一台上两个 Team，
网页端、共用的证书助手、从各自的证书助手搬到共用的都在它上面做过），systemd 那一种只在假服务器（`tests/kit/hubbox.rs`）上跑过（证书助手换成假的；
`tests/linux.sh` 会在各个发行版的容器里跑同一份测试）。`cca team deploy` 传不了 `--relay-port`、`--no-relay`（要换中转的端口、不开中转的，在服务器上直接运行安装脚本）。

## 入口（服务器的别的地址）

要解决的（用户 2026-12-29 提的）：机器 1 连不上服务器 A、连得上机器 B，机器 2 反过来，A 和 B 之间是通的——两台照样要同步配置和用量、互相接远程会话。
做法是「一台服务器 + 几个入口」，不是几台服务器互相同步：Team 的状态（设备、邀请、配置、密文、配对、会话）还是只有服务器那一份，入口是另一台机器上
只转连接的小程序（`cca-core team-entry`），连不上服务器、连得上它的设备经它走。这样序号、只能用一次的邀请、配对这些都不用在两台服务器之间对账，
证书和各台设备钉着的指纹也不变（入口只转字节：发给接口的请求在它上面还是 TLS 的密文，远程会话本来就是端到端加密的）。线上的格式（入口对服务器说的
那一行、`team_entries`）在 server/README.md「入口」。

做不了、不做的：

- 照证书机构验证书的服务器（托管平台、反向代理后面的：没有指纹）没有入口——入口不换证书，地址又和证书对不上；没开中转的服务器也没有（入口转到的是数据端口）
- 手机的网页端不经入口（浏览器要的证书是给服务器自己的地址签的）；手机上的 App 经入口（下面「手机」）
- 一个 Team 最多 8 个（`route::ALT_MAX` ↔ 服务端的 `MAX_TEAM_ENTRIES` ↔ 两个手机协议核心的 `Routes.altMax`）；入口后面再接入口最多 3 层
- 服务器本身停了，入口什么都转不了：它不存东西，不是备份

### 服务端

`cli/src/server/entry.rs`（那一行怎么写、怎么验，入口的密钥，`team-entry` 的参数、`--check`）、`entry/pipe.rs`（转连接的循环：一个线程 `poll` 着所有连接，
连服务器在另起的线程里做；隔 60 秒问服务器一声）。服务器这一头在 `relay.rs` 的 `entry_line` / `entry_check` / `hand_api`：数据端口上先认入口的那一行，
连接从此算在入口报的设备的地址上（同一个 IP 的连接数、限流照它），后面是 TLS 的握手就交给处理请求的那一头（`front.rs`），不然照旧是数据端口的开场白。
名单由根密钥换（`team_entries`，`TEAM_ROOT_OPS`）；中转那一份记着各个入口最近一次连上来的时间。那一行里用过的随机数记在 `entry::Spent`：照那一行的时间分格子、
认不了的整格扔掉，一共最多 `MAX_ENTRY_NONCES` 个，满了回 `busy`——入口谁都连得上、不限快慢，一条连接一个随机数，所以记一个不扫全部、总数有上限
（有人对着入口猛连时挤掉的只是经入口来的连接，中转的线程和直接连进来的不受拖累）。服务端的级别升到 5（`server::LEVEL`），cca 平常不靠它：
`SERVER_NEED` 还是 3（升上去所有 Team 都会提示「服务器要更新」），只有 `cca team entry` 的管理员那几样要——服务器不认 `team_entries`（404）时说先更新服务器。

### 设备走哪个地址

`cli/src/cmd/team/route.rs`（规矩和记性）。一台服务器的地址是它自己的那一个（team.json 的 `url`）加上入口（`alt`，`https://主机:端口`）：

- 先后：服务器自己的排最前，然后是上次通的，然后是别的；试过连不上的歇一阵（30 分钟起、每次加倍、最多一天），歇着的排到最后——只是排到最后，
  一个都不通时照样全试一遍。歇够了先试一次服务器自己的：能直连就不绕路
- 记在 `teams/<编号>/route.json`（600）：`{"v": 1, "api": 记录, "relay": 记录}`，接口（HTTPS 的请求）和数据端口（远程会话）各记各的（防火墙可能只拦其中一个）；
  记录是 `{"url": 上次通的, "at": 什么时候换成它的, "down": {地址: {"n": 连着几次没通, "at": 最近一次}}}`。只在变了的时候写；`CCA_RO` 下只看不写；
  没有入口的 Team 不读也不写这个文件（和以前一次都不差）
- 接口（`presence.rs` 的 `hub_curl`，同步配置、设备统计、折合金额、记下的 key、远程会话的请求都经它）：只有请求确实没发出去的（TLS 的握手都没完成：
  连不上、超时、证书不是钉住的那张）才换下一个地址；发出去了、没等到回话的不换地址重发（说不准服务器收没收到：邀请只能用一次，签过名的请求再发一遍是重放）。
  每个地址连接最多等 5 秒，几个地址合起来不比原来的时限长
- 数据端口（`remote/relay.rs` 的 `dial`）：服务器自己的地址上是票据里说的端口，入口只有一个端口。连不上的、入口说它转不到服务器的（`CCA-ENTRY/1 ERR …`）
  换下一个（每个最多等 6 秒，合起来 12 秒；每次重新出开场白的随机数），中转回了话（不让进、宿主不在）就是结果
- 现在经哪个：`route::via`（接口那一条路上次通的是入口时给出它），给 `cca team entry`、`_gui state` 的 `config.teams[].via`、放给手机的 Team 状态用

设备怎么知道入口：管理员发布的配置里的 `server.alt`（上面「设备拿到的配置」的 `server` 里多这一项；`doc_problems` 照 `route::alt_ok` 查，同步时整份换进
team.json 的 `alt`，没有了就去掉）；邀请链接的 `a`（一开始就连不上服务器的设备经入口加入；这时还没有 route.json，不记）；已经连不上服务器、同步不到新配置的
设备用 `cca team entry Team use https://入口:端口` 手动加上（谁都能用：先经它问一次服务器，证书照钉着的核对，通了才记下、马上同步一次）。

### 命令（`cca team entry`）

bash 的 `team_entry*` ↔ 辅助程序的 `team-entries`（`cli/src/cmd/team/admin/entry.rs`，各样的输出、原因码写在各自的函数上）。`ls`、`use` 谁都能用；
`add`、`attach`、`rm` 只有建 Team 的设备能（名单要根密钥换）：

- `cca team entry Team [ls [--json]]`：服务器有哪些地址、这台设备现在走哪一个。建 Team 的设备另问得到各个入口在不在转连接（3 分钟没连上服务器的说多久了）、
  经 SSH 装在哪台；`--json` 是给 App 的那一份（PROTOCOL 4.14「入口」）
- `add [用户@]主机 [-p] [-i] [--port] [--host] [--to 主机:端口] [--docker|--systemd] [--dir]`：经 SSH 在另一台 Linux 机器上装（安装脚本的入口模式，
  `deploy.rs` 的 `entry_install`：服务名 `cca-entry-<编号的前 8 位>`，装在 `/opt/<服务名>`，密钥在那台机器上生成、不离开它；那台机器先 `--check` 问一声
  连不连得上服务器的数据端口），装好了登记、发布。`--to` 是让它把连接转到哪里（两台之间走内网时写内网的；不写是服务器的地址和数据端口）。再运行是更新
- `attach https://入口:端口 公钥`：登记一个自己装好的（在那台机器上运行安装脚本的 `--entry-to`，装好了它说地址和公钥）；这把公钥已经登记着的是改它的地址
- `rm 入口 [--keep]`：先问同意（`team_entry_rm`，范围 `<编号>:<主机:端口>`：只连得上它的设备从此同步不到），去掉登记、发布，再经 SSH 卸掉那台机器上的
  （这台设备装的照记着的；`--keep` 不卸）。没卸成：登记已经去掉了，那台机器上还装着的列出来时单说（「没登记」），再运行一次就只卸载
- 登记的先后：先在服务器上换名单，再存 admin.json、发布各台的配置。倒过来的话没登记上时各台设备已经拿到服务器不认的地址。管理员自己的设备不等同步，
  名单换了就改自己的 team.json

admin.json 里：`entries`（`[{"u", "key", "id", "name"}…]`，照加的先后，几位管理员共用：别的管理员发布配置时也带得上 `server.alt`）、`entry_deploy`
（`{编号: {"target", "ssh_port", "dir", "identity", "host", "to", "auto"}}`，只在这台设备上：经 SSH 装到了哪台、怎么登录的；去掉入口、删除 Team 时照它卸载）。
换了一台服务器（`cca team attach` 到别的地址）：名单登记到新的那一台上（`after_move`），这台设备装的、没写 `--to` 的入口还指着原来那台——列出来时说
「还指着原来的服务器」（`team_entries_stale`），再运行一次 `add` 就转到新的。删除 Team 时这台设备装的入口先一起卸掉，卸不成不拦着。

### App 和手机

- Mac App（PROTOCOL 4.14「入口」）：Team 的卡片上一行「入口 N 个 · 这台 Mac 现在经 … 连接服务器 / 直接连接服务器」（`Texts.teamEntries`）；建 Team 的设备展开
  「设备和账号」有「入口」一块（`TeamEntriesBlock`：每个入口一行，「添加入口…」「更新…」「去掉…」、留在那台机器上的「卸载…」），别的设备「更多」里有
  「手动添加入口地址…」。都是提问会话（`hub.deploy` 这一页和部署服务器共用、`team.entry_use`、`consent.team_entry_rm`）
- 手机（iPhone、Android 一样；协议核心的 `Route.swift` / `Route.kt` 和 `route.rs` 是同一套规矩、同一组对照数据）：入口的地址从两处来——配对链接的 `a=`
  （docs/dev/ios.md「二维码里的链接」，连不上服务器的手机经入口配对）和配对的电脑放上来的 Team 状态（`status.rs` 的 `team_of`：`entries`、`via`，
  docs/dev/remote.md「手机上的账号」；手机照它整份换）。记在钥匙串里那台服务器名下（`net <地址>`：`{"v": 1, "alt": […], "api": 记录, "relay": 记录}`）。
  请求（`Requester.post`）和会话的连接（`Link`，Android 直推的 `Listener`）照和电脑一样的规矩换地址。界面：「共享与同步」里每台电脑在 Team 里的那几行
  多一行入口（说法照 Mac 的，只是「这台电脑」），「设置」里配对的电脑下面在经入口连着时说「这台手机现在经入口 … 连接服务器」
- 手机上不能加、去掉入口，也不能手动添加地址（Team 的操作都在电脑上，docs/dev/ios.md「做不了、不做的」）；记着的地址一个都连不上时重新配对一次（新的二维码里带着现在的入口）
- 放给手机的 Team 状态里带着入口的地址，是「状态里不放服务器地址」的例外：那一块本来就有服务器自己的 `host`，入口是同一台服务器的别的地址，手机要靠它才连得上

## 界面（M5）

接口（PROTOCOL 2.1 的 `hello.team`，2.2 的 `config.teams`、账号的 `team`，4.14）：

- `hello.team` 是 1：App 才显示 Team 的那一块、才筛选、才调 `cca team`（旧版 cca 的 state 里就算有也不认）。
- `_gui state` 的 `config.teams`：这台设备在的 Team（照加入的先后，每项和 `cca team ls --json` 的一样：`team_rows`）。**一个都不在时没有
  这个字段**，账号的 `team` 也只有 Team 给的官方账号才有：没有 Team 的机器输出和原来逐字节一样。
- `cca team devices <Team> --json` 多了 `name`、`accounts`（工具 → 邮箱 → 节点）、`aliases`、`nodes`：管理页一次要到的就是这一份。3.5.3-beta.6 起
  还有 `tool_aliases`（工具 → 邮箱 → 别名，照 `alias_plan` 算：还没发布过的旧 Team 也是按工具编好的样子），App 有它时照它（`TeamDevicesDoc.accountList`）；
  3.5.3-beta.7 起还有 `alias_lock`（App 有它才放「锁定别名」的开关），3.7.11 起还有 `mail_forwarders`（App 有它才放「信任的转发中转」那一块），
  3.8.0 起还有 `account_forwarders`（{邮箱: [域名…]}，没有单独设的是 {}；App 有它才放「单独给一个账号…」）、`account_gmail`（{邮箱: Gmail 地址}，不带应用专用密码，
  没设的是 {}；App 有它才放「收登录邮件的 Gmail」那一块），4.1.17 起还有 `default_gmail`（{user: 默认的地址或者 null, off: [说了不用的邮箱…]}；App 有它才放默认的那一行），3.8.9 起还有 `login_passwords`（{工具: [邮箱…]}，不带密码；登录用密码的工具都列上，没设的是 []；
  App 有它才放「登录密码」那一块），4.1.11 起还有 `ios_login`（`ios_view`：{"devices": {邮箱: 设备名}, "ssh", "config_home"}，4.1.13 起另有 "ssh_key"、"resolver"、"hub_port"、"hub_token_file"、"auto"，4.1.19 起另有 "key_fingerprint"、"host_fingerprint"（私钥、主机密钥只给指纹），没写的是 null，4.2.2 起另有 "resolver_over_ssh"（true / false）；App 有它才放「登录用的 iPhone」那一块）。
- `_gui state` 的账号的 `alias_locked`（3.5.3-beta.7 起）：别名被 Team 锁定了，App 里账号页的名字不能点、侧栏菜单的「改别名…」灰着。几个 Team 都给了
  别名时看的是这台设备照的那个。3.8.6 起还有 `team_aliases`（`gui.rs` 的 `team_aliases_view`：「恢复默认别名」能改回的那几个 Team 给的，
  [{team, name, alias}]，照 `alias_choices`）。
- 邀请链接是那台设备的密钥：`cca team invite` 的 stdout 只经内存里的管道读（`CcaCommand.teamInvite` 不是跑完为止的那种），放进剪贴板
  （`copySecret`：标成机密、60 秒后清掉），不进被观察的状态、提示和读屏。

App 里（`macos/Sources/CcaKit/Protocol/Team.swift`、`AppModel` 的「Team」一节、`CcaApp/TeamsCard.swift`）：

- **按 Team 筛选**（`TeamFilter`：全部 / 某个 Team / 不在 Team 里的）：侧栏（工具切换下面一行）、总览（标题右边）、菜单栏面板（工具切换
  下面）各放一个 `TeamFilterMenu`，改的是同一个选择（`AppModel.teamFilter`，记在 App 的设置里）。只在加入了 Team 时放出来。**只管显示**：
  `shownGroups` / `shownAccounts` 和 `office(now:)` 筛，`arrangedAccounts`（写回账号表的顺序、默认选中哪个）照全部的；启动器、账号表都不变。
  选的那个 Team 已经不在了（退出了）当作全部（`activeTeamFilter`）。筛选着的时候没有账号的组不摆「还没有账号、去添加」的空位。
- **「共享与同步」页的 Team 卡片**（`TeamsCard`）：一个 Team 一张：状态（照 `config.teams[].state`，cca 给了原因的照说）、给了这台设备几个账号，「更多」里退出 / 删掉
  （cca 先问同意：`team_leave` / `team_delete`）；最后一张「加入或新建 Team」，「粘贴邀请链接…」是提问会话（`Handoff.teamJoin` → `cca team join`，`team.join`）；
  页标题右边的「同步配置」是 `cca team sync`。有 Team 要处理（被移除、记录没了、没同步成）时侧栏这一行挂「Team 要处理」。
- **恢复默认别名**（3.8.6 起）：账号的 `team_aliases` 不是空的才有（`aliasResettable`）：右键菜单（「改别名…」下面，`AliasResetItem`）、账号页「…」、
  改别名输入框右边；只有一个 Team 时带着它的编号直接改（`CcaCommand.renameTeam`：和改别名一样转圈、提示 cca 的那句话、选中着的跟到新的键），几个时是
  提问会话（`Handoff.aliasTeam`，cca 问用哪个；做完了照 `result` 的键跟过去：`finishFlow` 的 `aliasResetFlow`）。「共享与同步」页标题右边的「恢复默认别名…」
  （有账号带着 `team_aliases` 时才有：`aliasResetAvailable`）是提问会话 `Handoff.teamResetAliases`。
- **管理员的 Team 展开「设备和账号」**（展开时问一次 `team devices --json`，低优先级；改过东西以后再问一次）：设备（这台在前；状态、给了它
  几个账号、它手里的配置是不是最新的——不说第几版，序号只是用来比新旧的；名字只显示管理员起的 `label`；有 `problem` 的挂「要处理」、下面一行说原因）、
  每台设备的「账号」菜单（全部 / 逐个勾：`cca team grant`；全部都给
  的设备去掉一个 = `none` 加上剩下的）、「改名…」（这一行下面开一个输入框，`AppModel.teamRename`；名字没变不发命令，没改成时输入框留着：
  `cca team rename`）、移除 / 撤回邀请（`cca team revoke`，先问同意）、发邀请（起名字、勾账号，链接进剪贴板）、各个账号走
  哪个节点（`cca team map`；能选哪些是 `TeamDevicesDoc.nodeChoices`：现在的节点这个 Team 带着定义时只列它带的，免得选到别的设备上没有、或者 Team 已经去掉的；没带定义、靠各台设备自己的节点的，再加上这台设备上有的）、各个账号的「改别名…」（账号那一行下面开输入框，`AppModel.teamAlias`，
  按 `工具:邮箱` 改：`cca team alias`，只改这个工具里的；别名没变不发命令）、账号那一块标题右边的「锁定别名」开关（`cca team alias Team --lock`
  / `--unlock`）、账号下面的「信任的转发中转」（`TeamForwardersBlock`：有 `mail_forwarders`，这个 Team 有邮箱助手管得着的账号（`teamMailAccounts`：有 `hello.mail_code` 时是三种工具的，按邮箱去重；没有时只有 Claude 的）或者已经设了名单时才放；
  「修改…」在下面开输入框（`AppModel.teamForwarders`，先填着现在的名单），空格、逗号、顿号隔开的几个域名各是一个参数：`cca team forwarder`，
  比现在宽了 cca 先问同意（`team_forwarders`），名单没变不发命令；「不再信任」是 `off`。有 `account_forwarders` 时标题右边另有「单独给一个账号…」：
  输入框上面先选这个 Team 的哪个 Claude 账号（`TeamForwardersDraft.picking`；换了账号，输入框换成它现在单独的那一份：`pickTeamForwarderAccount`），
  是 `cca team forwarder Team 邮箱 域名…`；单独设了的账号各一行（`Texts.teamAccountForwarders`，「修改…」「不再信任」：`… 邮箱 off`））。
  再下面是「收登录邮件的 Gmail」（`TeamGmailBlock`：有 `account_gmail`，这个 Team 有 Claude 账号或者已经设了时才放）：设了的账号各一行（`Texts.teamAccountGmail`），
  「修改…」和标题右边的「给一个账号设…」（菜单里是还没设的账号，同样照 `teamMailAccounts`）都是提问会话（`Handoff.teamMail` → `cca team mail Team 邮箱`，`team.mail` 一页问地址和
  应用专用密码；做完了是 `team_mail`，展开着的 Team 再问一次：`finishFlow`），「不再给」是 `… 邮箱 off`（`CcaCommand.teamMailOff`）。有 `default_gmail` 时最上面一行是
  默认的那个（`Texts.teamDefaultGmail`，几个账号用它；「设默认的…」「修改…」「不要默认的」），设了默认的以后「不再给」换成「改用默认的」（`teamMailDefault`），说了不用的账号也列一行
  （「单独设…」「改用默认的」），菜单里多一个「不用默认的」（子菜单，同「不再给」）；最下面那段小字写明共用一个 Gmail 的后果。
  账号都去掉了、设过的还在时这一块也放（`hasTeamGmail`）：看得到、去得掉。
  再下面是「登录密码」（`TeamPasswordBlock`：有 `login_passwords`、这个 Team 有登录用密码的那几种账号时才放）：设了的账号各一行（`Texts.teamAccountPassword`，
  「修改…」「不再给」），标题右边「给一个账号设…」（菜单里是还没设的账号）；设、改是提问会话（`Handoff.teamPassword` → `cca team password Team 工具:邮箱`，
  `team.password` 一页两个 `secret`；做完了是 `team_password`，展开着的 Team 再问一次：`finishFlow`），「不再给」是 `… 工具:邮箱 off`（`CcaCommand.teamPasswordOff`）；
  下面一段小字说密码到了哪些设备上、只填在哪里、那台 Mac 要允许辅助功能。
  再下面是「登录用的 iPhone」（`TeamIOSBlock`：有 `ios_login`、这个 Team 有账号时才放）：第一行是怎么连这些手机（`Texts.teamIOSHost`，「修改…」，没写的是「填写…」；这台 Mac 上自己配过、Team 里还没写或者写的不一样时
  另有「照这台 Mac 上的写」：`--from-here`），指定了的账号各一行（`Texts.teamAccountIOS`，「修改…」「不再指定」），标题右边是「默认走 iPhone」的开关（`--auto`）和「给一个账号指定…」（菜单里是还没指定的账号，同一个邮箱只列一次）；
  写了设备解析程序的，下面那段小字说它在哪运行、各台设备要不要自己装（`Texts.teamIOSProgram`）。
  指定、自己填怎么连是提问会话（`Handoff.teamIOS` → `cca team ios Team 邮箱`、`Handoff.teamIOSHost` → `… --host`；做完了是 `team_ios`，展开着的 Team 再问一次），别的几样是一条命令（`CcaCommand.teamIOS`）。
  `ios_login` 里没有 `auto` 的 cca（4.1.11、4.1.12）没有「照这台 Mac 上的写」和那个开关。
  加账号、导入还在终端里（`cca team map`、`import --mine`）。
- 改账号表的几条命令（`sync`、`leave`、`grant`、`map`、`alias`，连同锁定别名、`forwarder`、`mail … off`）跑完为止、和同步路由器排一个闸门（`router-sync`）；`invite`、`revoke`、`rename` 排 `team`。
- `HubKind` 认得 `team` 了；`config.hubs`、`devices --json` 的 `hubs[]` 里 Team 的服务器照 `team`（编号）分，账号问的是哪一台照
  `(hub, team)` 认（`DevicesDoc.hub(for:)`）。
- 截图场景：`teams`（卡片，展开着管理员的 Team）、`team-filter`（总览筛出一个 Team）、`account-mail-team`（Team 给的账号的「邮箱」一节：Team 给的 Gmail、照 Team 的名单信任的中转，这台 Mac 以前配的、登记的不算数的那两行）；屏幕睡着时系统不给截屏，`Snapshot.capture` 退一步
  让窗口自己画进位图（没有玻璃效果，侧栏画不出来；版面和文字看得到）。
- **手机上**（iOS 的 cca App 的「共享与同步」页，只看；3.7.9 起）：配对过的每台电脑把它在这个配对所在的 Team 里的状态（`config.teams` 里那一项的名字、角色、
  状态和原因、分给它几个账号、设备名、服务器的地址、要不要更新）封给配对的手机（remote.md「手机上的账号」的 `team`；一个配对只给它那台服务器的 Team），手机照 Team 分组、
  照 Mac 的说法写（和 Mac 一样不说配置第几版）；加入、新建、管理都还在电脑上。

## 本机的状态和命令（M2）

`~/.cca/teams/`（目录 700，密钥、配置、状态文件 600，`ssh-keygen` 生成的 `.pub` 是 644；整个在 `CCA_DIR_PRIVATE` 里；布局在 `cli/src/core/team.rs` 开头）：`index.json` 是加入的先后，每个 Team 一个目录
（名字是编号）：`team.json`（名字、服务器、根公钥、角色、这台设备的编号和它在服务器上的名字、`gen`）、`id_ed25519`（这台设备在这个 Team 里的密钥）、
`secret`（邀请里那串随机数）、`doc.json`（验过、解开的配置和它的序号）、`sync.json`（最近一次同步配置的结果，变了才写）、`route.json`（服务器有入口时：这台设备现在走哪个地址，「入口」）、`lock`；管理员的另有
`root_ed25519`（根密钥）和 `admin.json`。index.json 里没有、目录在的也算（排在后面：建到一半、加入到一半被打断留下的，`teams()`）。
**一个 Team 一把锁**（`team_lock`：`flock` 那个 `lock` 文件）：同步配置、管理员的每条命令整条拿着——读 admin.json、联网、写回这一段别的命令插不进来，
不然两个邀请会用同一个序数、算出同一把密钥。锁着的时候会联网，所以不用全局的 `Lock`（index.json 才用它）；同一个进程里不能拿两次（已经拿着的调 `sync_locked`）。分层：`core/team.rs` 只读文件（以后对账用它，不碰密钥、不联网），格式和密码学在 `cmd/team/doc.rs`，
设备这一头的子命令在 `cmd/team.rs`，管理员的在 `cmd/team/admin.rs`；bash 的 `cmd_team` 只管问和说。

设备这一头：

- `cca team join [--stdin] [--name 名字]`（`py team-join`）：邀请链接经 `ask_secret`（`team.join`）或者 stdin 给，不进命令行。没写 `--name` 时这台设备
  报给服务器的名字用管理员发邀请时给它起的（邀请里的 `d`，3.5.3-beta.7 起；旧版本发的邀请里没有、或者不合规时用主机名）。生成这台设备的密钥，
  拿邀请里的令牌加入，带上公钥的认证码；服务器回的设备编号要和自己照 `k` 算的一样。成了写 team.json、`secret`、记进 index.json，马上同步一次配置。
  没成什么都不留——连不上时请求可能已经到了服务器（那样邀请就用掉了）：原因里说再试一次、说用过了就让管理员移除重发。已经在这个 Team 里的不换
  （免得一条旧链接把正用着的换掉），只有被移除了的（`sync.json` 是 `removed`）拿新的邀请直接换上；team.json 坏了、管理员的密钥还在的也不当成没有。
- `cca team sync [Team]`（`py team-sync`，`sync_one`）：`team_get` 带着手里的序号。回来的那一份先核对设备编号，再验根密钥的签名（`ssh-keygen` 用不了
  和验不过分开说，都不用它）、认证解密、查内容；序号比手里的小的不要，一样的什么都不动，大的才换上：**先**照它改 team.json（名字、服务器在哪）、
  **再**写 doc.json（中间断了下次接着做完）。服务器回的这台设备的名字（`me_name`：管理员改过名字）和 team.json 的 `device` 不一样时也跟着改
  （没有签名，只是给人看的）。结果记进 sync.json：`ok`；`removed`（403 `unknown_device`，`gen` 和记着的一样）；`lost`（`gen` 不一样：
  服务器的记录没了，等管理员登记回去，这台设备什么都不用做）；`error`（连不上、签名不对、内容不对……原因在 `error`，手里的那一份照旧用着）。
- `cca team leave [Team]`（`py team-leave plan | apply`）：先问（成员 `consent team_leave`，管理员 `team_delete`，范围是 Team 的编号）。请服务器移除
  这台设备（连不上也接着退），本机的目录删掉。管理员退出就是删除这个 Team：先卸掉它的同步服务器（见「删除 Team」），根密钥没了。
- `cca team [ls] [--json]`（`py team-list`）：只看本机记着的。状态另有 `local`（管理员还没接上服务器）、`pending`（还没同步过）。终端里一个 Team 一张卡片（`py team-list show`，画法见 browser.md「套餐」的「身份牌」）；
  `py team-list` 不带参数是一行一个、制表符分开的几栏（bash 自己数、比用），`marks 宽度` 是选账号的菜单标题下面那一行。

管理员这一头（`admin.json` 的样子在 `cmd/team/admin.rs` 开头）：

- `cca team new 名字 [--device 名字] [--accounts all|none|工具:邮箱,…]`：生成根密钥、主密钥（32 个随机字节）和盐，这台设备是第 0 台设备。先在
  `teams/.new.<进程号>` 里建好再改名（编号要有了根公钥才知道；以前建到一半留下的过一个小时清掉）。说下一步：服务器用这把根公钥运行，再 attach。
- **新建时放进这台设备上的账号**（3.5.5 起）：能放的是 `team_picks` 列的（`py team-candidates`：一行一个，工具、工具的名字、邮箱、别名、已经在哪个
  Team 里、节点，没有的栏是 `-`）——账号表里有邮箱、有节点的官方账号，自己加的（`own_account`），或者这台设备当管理员的别的 Team 给的（账号和
  节点的定义本来就归这台设备的人管）；这台设备只是成员的 Team 给的不能（是别人的，不能转手给别的设备），第三方 API 账号也不能
  （Team 的配置里只有官方账号）。没写 `--accounts` 时 bash 问（`team_new_pick`）：App 里一页多选（`team.accounts`：选项的值是编号，自己加的
  预先选好——写在 `value` 里、`default` 是空的，因为 `gui_ask` 拿默认值顶替空的答案，都不勾就成了全选），终端里列出来按编号选（`a` 全部、`0` 一个
  都不放，直接回车是自己加的那几个），选的拼成 `--accounts 工具:邮箱,…` 交给 `py team-new`；没有终端的不问、一个都不放（说怎么放）。
  `put_accounts`（`import --mine` 也用它）：节点照这台设备的账号表；别名照这台设备上起过的带进去，默认样子的不带（以前的 `team-N`、这个 Team 或者给
  这个账号的那个 Team 照名字编的「名字-N」：是 Team 编的号，这里照 `default_aliases` 另编）；别的 Team 给的账号，那个 Team 带着它的节点的定义时连同经 `dialer-proxy` 连着的一起带过来（`needed_nodes`：
  别的设备照这一份连，不一定有这个节点；同名的已经有了的不换，策略组照第一个带过来的），自己加的账号的节点不带（各台设备自己有）。都在生成密钥
  之前算好：写的账号不能放、带过来的节点的定义不合格（`fill_problems`）时是 `accounts`，什么都没建。stdout 第三行是放进了几个。一个账号同时在
  两个 Team 里时，这台设备上照先加入（建）的那个用（`mapping` 照 index.json 的先后），别的设备照它们自己在的 Team；以后各改各的。
- **每台设备那串随机数不存**：`k = HMAC(主密钥, "cca-team-k-v1\0" 序数)` 的前 16 个字节，要用时重算（`device_secret`）。所以管理员这边要备份的只有
  根密钥和主密钥；序数发一个邀请用掉一个（没发成也不回收）。导出、交给第二个管理员的命令还没做。
- `cca team attach Team 地址 [指纹…]`：先 `team_enroll` 这台设备（服务器认不认这把根密钥、是不是 Team 的服务器，这一下就知道；认了才把地址写进
  team.json），再对一遍、发布。**换一台服务器**也是它：先在 admin.json 记下 `moved_from`（原来那台的地址、还没用掉的邀请），新的那台上把加入过的设备
  都登记回去、配置都发布一版（里面是新的地址），最后到原来那台上收尾（`finish_move`）——没用掉的邀请撤回（它们写的是原来那台的地址：不撤的话拿着的人
  会加入一台没人管的服务器；这边记成 `expired`，要重新发），同一个序号的配置也存一份上去：还连着原来那台的设备下次同步配置时拿到它、照 `server`
  换过去，到新的那台上发现手里的就是它存的那一版。中途没做完的（`moved_from` 还在）下次 `attach`、`publish` 接着收尾；原来那台连不上时说一声
  （`fail_warn team_forward`：那些设备找不到新的服务器，要重新邀请）。
- `cca team invite Team 名字 [--accounts all|工具:邮箱,…] [--ttl 秒] [--key '公钥']`：取下一个序数算出 `k`，`team_invite` 登记令牌的哈希，记进 admin.json，
  马上把它的配置存上去（设备一加入就能同步下来）。邀请链接只打到 stdout 一行；在 Claude Code 的会话里不给。默认 7 天过期。链接里带着这个名字（`d`，
  3.5.3-beta.7 起）：设备加入时用它。还在这个 Team 里的别的设备已经叫这个名字（`label` 或者服务器上的 `name`）的不行（`name`，和 `rename` 一样：
  `name_taken`）。`--key` 指定要拿哪把公钥加入（admin.json 里那台设备的 `expect`）：对账时服务器报的公钥不是它，就记成 `mismatch`——这段时间一个
  账号都不给它（`build_doc` 看这个记号，授权本身不动），告诉管理员移除它（提示里带设备编号：同名的不止一项），它已经取走的那一份收不回来；服务器
  没报公钥不算，后来报的对上了记号就去掉（服务器一时说错，不该把一台好好的设备的账号永久拿掉）。
- **和服务器对一遍**（`reconcile`，`devices`、`grant`、`import`、`map`、`publish`、`attach` 都先做）：`team_members` 的名单和 admin.json 比——
  - 加入了的设备 `invited` → `joined`，`name` 照服务器的（样子不对的不要）。公钥第一次见到时过了认证码才记下（没过的照样给它发布配置，名单里的
    `problem` 说一声：服务器的记录没了以后它登记不回去）；记下以后服务器报的不一样就不照它的（`problem`）。管理员自己这台的公钥是本机的。
  - 邀请不在了、设备也没加入的记成 `expired`（管理员分不出是过期了，还是加入以后没等到对这一遍又退出了）。
  - `gen` 没变、服务器上却没有了的是自己退出了：不登记回去，从 admin.json 删掉（3.6.6 起；以前记成 `left`、移除了的记成 `revoked`，这样的
    对一遍时删掉，只有 `left` 的又出现在服务器上时恢复成 `joined`）。发布时服务器不认得的 `joined`（对过以后才退出的）也删掉，`invited` 的记成 `expired`。
  - `gen` 变了（服务器的记录没了、换了一台）才照**记下的**公钥把 `joined` 的都登记回去、配置都重新发布。
  - 服务器上某台设备存着的那一版比发布过的旧（它的记录回滚了、丢了）：重新发布。
  - **设备只有一个名字**（`align_names`，3.5.3-beta.7 起）：管理员起的 `label`。加入了的设备在服务器上的名字（`name`：旧版本发的邀请里没有名字，
    它报的是主机名；或者加入时写了 `--name`）不一样时，照 `label` 再 `team_enroll` 一次（和 `cca team rename` 一样：同一把公钥），它下次同步配置时
    跟着改（`me_name`）。`label` 不合规、这个 Team 里还在的别的设备用着（它们的 `label`，或者不跟着改的那些的 `name`）时反过来，`label` 记成
    服务器上的；服务器给改成了别的（服务器上有这边没记着的设备叫这个名字时加 `-2`）也照服务器的记。要让出名字的先登记（服务器照先后查重名）。
    公钥对不上的、管理员自己这台不碰；没登记成的原因进 `problem`，下次对账再试。名字一样了就不再发请求。
- **发布**（`publish`）：给每台 `invited` / `joined` 的设备照授权拼出明文，内容的摘要（发布时间不算）和上次发布的一样就不动；变了的序号加一、
  封好签好，一个请求最多 32 台、密文加起来不超过 600 KB（`put_docs`，换服务器的收尾也用它）。服务器说序号不比它存着的大（管理员的状态是从备份
  恢复的）：它说的数不比记着的小、没到上限才信，接着它的往上加再存一次（只追一次）；它明说不认得的编号：加入过的删掉（和服务器对过以后才退出的），
  别的记成 `expired`；回话里没提到的不动、说一声。
- `cca team grant Team 设备 all | none | +工具:邮箱 | -工具:邮箱 …`、`cca team map Team 工具 邮箱 节点|-`、`cca team import Team --mine`
  （见「自己的同步服务器 → Team」；3.6.0 以前还能导入维护者映射仓库里的 policy.json、nodes.json，跟着映射删掉了）、`cca team publish Team`：改完都发布。
  节点的定义一个个加、复制、去掉、实测见「Team 的节点」（`cca team node`）。
- **默认的别名**（`default_aliases` 照 `alias_plan` 改，3.5.3-beta.5 起；3.5.3-beta.6 起按工具记）：配置的 `tool_aliases`（{工具: {邮箱: 别名}}）里
  没有别名的账号（不合规的、在这个工具里和前面的账号撞了的、写成「Team 的名字-数字」样子的也算）编成「Team 的名字-1」「Team 的名字-2」……
  （`team_default_alias`：名字照 `alias_fallback` 去掉别名不能有的字符、太长了截短，一个能用的字都没有时还是 `team-N`）——各工具各编各的，3.9.6 起
  照账号在这个工具的列表里排第几编号（`alias_plan`：起了别名的占着它那一位，那一号不用；去掉、插进账号，后面的跟着重新编号，号和位置总对得上）；
  同一个工具里不重复。3.7.10 及以前编的是 `team-N`：照现在的名字换成「Team 的名字-N」，号不变（换成的那个这个工具里
  已经有别的账号叫着，就留着 `team-N`）。哪个是默认编的不另记：照名字重新拼一遍一模一样的就是（`team_default_n`，以前的 `team-N` 也算；
  管理员自己起了一个一模一样的也当成默认编的），所以换过一次以后再算还是一样，配置不会白白重新发布；以前的 Team 下次发布（发邀请、改配置、
  `cca team publish`）时换过来，各台设备照 `team_names` 跟着换。3.9.5 及以前 admin.json 的 `alias_n`（{工具: 编到第几}）记着各工具编到第几，用过的号
  不再用（去掉的账号的号不给新加的：号和先后对不上，去掉一个账号以后各台设备上的号就有空着的）；3.9.6 起不用了，下次改配置时去掉（`default_aliases`），
  已经编了的号照位置重编、各台设备跟着换。不在 Team 里了的账号的别名去掉。按邮箱的 `aliases` 照它算（每个邮箱用它最前面那个工具里的：旧版本的设备、管理员这台换回旧版本
  时用）。没有 `tool_aliases` 的 Team 照 `aliases` 给它在的每个工具；3.5.3-beta.5 的 `alias_n` 是一个数（那时各工具一起编：Claude 有 2 个账号时
  Codex 的从 team-3 编起），那时编的 `team-N` 都去掉、照各工具重新编。`import`、`map`、
  `alias` 时和每次发布前都过一遍（以前建的 Team 下次发布时换过来，各台设备的配置因此都发布新的一版）。`import --mine` 带进这台
  设备上起过的别名（各工具的账号表各是各的）：Team 里原来是默认编的、这个工具里也没有别的账号叫它时换成它；没起过的（还有默认样子的：
  见上面的 `put_accounts`）编成「Team 的名字-N」。
- `cca team alias Team 账号 新别名`（`py team-alias`）：账号写 `工具:邮箱` 只改这个工具里的，只写邮箱改它在的每个工具里的；别名不合规、
  同一个工具里别的账号已经叫它是 `alias`（别的工具里的可以），写成「Team 的名字-数字」样子的只能是它的位置编出来的那个（3.9.6 起：别的号会和照位置编的撞，
  也是 `alias`，原因里说它在这个工具里排第几、默认就叫什么），Team 的配置里没有这个账号是 `no_account`。改完发布（stdout：原来的别名——几个工具里
  不一样时用「、」连起来——、存上了几台），各台设备下次同步配置时照上面的规矩跟着改；管理员这台设备也跟着改（3.9.6 起，以前不动）。
- `cca team alias Team --lock | --unlock`（`py team-alias-lock Team on|off`，3.5.3-beta.7 起）：admin.json 的 `config.alias_lock`，再对一遍、发布
  （配置里带 `alias_lock: true`；解开时去掉这一项，没锁定过的 Team 的配置和以前一样）。stdout：Team 的名字、存上了几台。锁定了，成员设备上
  （`AliasFrom.locked`：配置里有它、这台设备不是这个 Team 的管理员）：`team_names` 里都照 Team 给的分（`NameRole::Team`），账号表的别名
  不是 Team 给的（或者撞了以后的「Team 的名字-别名」）就换，有没有记录、自己改没改过都换，去掉了别名的也补上；`cca rename` 不让改（`alias_locks`：退出码 4，bash 报成
  `alias_locked`），`cca edit` 手改的下一条命令换回来；`_gui state` 的账号带 `alias_locked`。一个账号在几个 Team 里都有别名时只有这台设备照的那个 Team 的锁定算数
  （`alias_pick`：先加入的那个锁定了总是它，后加入的只在「恢复默认别名」选了它时）。管理员自己这台不锁（3.9.6 起照 Team 给的跟着改，还能自己改）；管理员照样能改别名，
  各台设备跟着换。解开以后又能自己改，现在用着的不变。
- `cca team name Team 新名字`（`py team-name`，3.5.3-beta.6 起）：改 team.json 的 `name`，再发布（配置里的 `name` 变了，各台设备都发布新的
  一版，取到时跟着改 team.json：`follow`，3.5.3-beta.1 起的设备都会）。名字照 `team new` 的规矩（1～64 个字符、不能有控制字符），这台设备上别的
  Team 已经叫这个的不行（`name`：按名字选 Team 就分不清了）。已经发出去的邀请里带着的还是原来的名字，拿它加入的设备第一次同步到配置时换成新的；
  照原来的名字默认编的别名换成新名字的（`rename_defaults`：「旧名字-N」换成「新名字-N」，号不变，换成的那个被这个工具里别的账号占着就留着原来的；
  以前的 `team-N` 接着由 `default_aliases` 换：原来占着第几号的账号改名以后还是它占着），改好的 admin.json 在发布之前存下（发布没成也是新的），
  各台设备上照 Team 给的用着的跟着换；成员设备上撞了以后用的「旧名字-别名」还撞着的跟着换成「新名字-别名」（3.8.7 起；以前不换：Team 给的没变）。手机网页端的标题是部署时写进服务器的，下次 `cca team deploy` 才换。先和服务器对一遍
  （`reconcile`）：连不上、对不上（`server`）时名字还没改，照原来的命令再来一次就行；发布没成（`publish`）时名字已经改了，照原来的名字再来一次
  找不到这个 Team，所以原因里说照新名字 `cca team publish`。stdout：原来的名字、新的名字、存上了几台。
- `cca team revoke Team 设备`（`py team-revoke plan | apply`）：先问（`consent team_revoke`，范围是设备的编号）。管理员移除不了自己这台。
  服务器删掉它的配置、它传过的折合金额（`drop_machine` → `forget_gone`；记下的 API key 的密文是账号的，留着、去掉是谁传的），admin.json 里也删掉它
  （3.6.6 起；以前记成 `revoked`，下次对一遍时删掉）：`team devices`、App 里不再列它。
- `cca team rename Team 设备 新名字`（`py team-rename`）：admin.json 里它的 `label` 换成新名字；`joined` 的先对一遍（自己退出了的对的时候就删了：`no_device`），
  再照它的编号把**同一把公钥**再 `team_enroll` 一次、带着新名字——服务器上加入的时间、认证码（`proof`）照旧（3.5.3-beta.5 起的服务器；以前的
  服务器丢掉认证码，管理员这边已经记下了公钥，不碍事），远程会话的配对按公钥的指纹认，也照旧；名字被别的设备用了时服务器在后面加 `-2`
  （`label`、`name` 都记服务器给的：一台设备只有一个名字）。公钥用记下的（管理员自己这台是本机的）；没记下的用服务器报的（它本来就存着这一把，再登记一次不多给谁什么）；记下的
  和服务器报的不一样时不登记。那台设备下次同步配置时跟着改 team.json 的 `device`（`follow`）。还没加入的只改 `label`（发出去的邀请里还是原来的名字：
  它照那个名字加入，对一遍时 `align_names` 改成新的），已经不在的只改 `label`；管理员自己这台还没
  接上服务器时改的是接上时用的名字（team.json 的 `device`）。还在这个 Team 里的别的设备已经叫这个名字（`label` 或者 `name`）的不行（`name`），
  不然以后按名字就分不清。不发布：配置里没有设备的名字。**远程会话里已经配好的对不跟着改名**：配对表（各自的 `remote/peers.json`）记的是配对那一刻服务器的设备清单里
  对方的名字（没有时是它自己报的主机名，docs/dev/remote.md），只是给人看的、认设备靠指纹；改名以后再配对一次才换成新名字。
- `cca team devices Team [--json]`：对一遍以后列出来（`seq` 发布到第几版、`have` 它手里第几版、`problem` 对这一遍时发现的要告诉管理员的；
  `--json` 另有 `alias_lock`、`mail_forwarders`（3.7.11 起）、`account_forwarders`、`account_gmail`（3.8.0 起；Gmail 只有地址）、`default_gmail`（4.1.17 起）、`login_passwords`（3.8.9 起；只有邮箱）、`ios_login`（4.1.11 起），给 bash 的那一份第一行是 1 / 0）。序号只用来比新旧：给人看的地方（`cca team`、`team sync`、`team devices`、App）
  只说「配置已同步」「配置是最新的」「还没同步到最新的配置」，不说第几版。
- 给 bash 的一行一项、制表符分开的输出里，没有的栏写 `-`（`team-list`、`team-devices`）：bash 按制表符读，空的栏会被并掉、后面的往前挪。
  `team-leave plan` 是例外（空的栏照样空着：没接上的地址、没写的 SSH 端口）：bash 先把制表符换成 \037 再按它读（`IFS=$'\037'`，不是空白，不并）。

卸载（`cca restore`）：确认清单里一个 Team 一行（成员：退出；管理员：根密钥跟着删掉，它的同步服务器不卸：要一起卸掉的先 `cca team leave`），真做时各个 `team-leave apply`（`restore_teams`）。备份不带
`teams/*/` 下的 `secret`、`root_ed25519`、`admin.json`、`doc.json`、`ios_key`、写到一半的 `*.tmp` 和建到一半的 `teams/.new.*`（各台的 `id_ed25519` 本来就不带）。

还没做的、要知道的：

- `_gui state` 里没有 Team 的列表、账号是哪个 Team 给的（M5；只有 `hub` 是 `team` 和 `config.hubs` 里的项）。
- 根密钥和主密钥的导出、第二个管理员（现在换一台管理员的设备只能手工拷 `~/.cca/teams/<编号>/`）。
- `cca help` 里还没列 `cca team`（还用不上：账号表不照配置改）；失败的原因码在 Swift 的 `FailCode` 里还没登记（App 的页面是 M5）。
- 设备加入以后、管理员对一遍之前服务器的记录就没了：那台设备的公钥没记下，登记不回去，要重新邀请。
- Linux 上：`tests/linux.sh` 测设备那一边（`cca install` 里贴邀请链接加入、照配置加账号、导入安装用的节点）；一台没有路由器的真的 Linux 服务器
  也加入过真的 Team、照它的配置用着账号（2026-11-23，那时经维护者映射里的邀请）。管理员那一边（`cca team new`、`node`、`invite`……）只在 macOS 上跑过（代码里没有只在 macOS 上有的东西；
  `ssh-keygen -Y` 要 OpenSSH 8.0 起）。

## Team 的节点（`cca team node`，3.5.3-beta.8 起）

以前维护者改映射仓库的 `nodes.json`（或 `custom.yaml`）、签名推送（映射 3.6.0 起去掉了）；节点的定义在管理员这台的 admin.json 里（`config.nodes`，
`{"group", "proxies"}`，和以前的 `nodes.json` 一个样子），管理员用这几条命令改。辅助程序在 `cmd/team/admin/nodes.rs`，bash 是 `team_node`：

- `cca team node Team [ls [--json]]`（`py team-node-ls`）：不联网、不显示密钥（只有名字、类型、服务器、端口、`dialer-proxy`、走它的账号、
  是不是安装客户端用的）。`--json`（`kind: team_nodes`）另带这个 Team 全部的账号 → 节点（`accounts`：走的节点不在定义里的也算）。
- `add [链接]`：写法和 `cca node add` 一样（链接或者粘贴一段 Clash 节点配置，`node_read_block`）：`py node-check` 解析、起不冲突的名字
  （避开这个 Team 已有的和这台设备知道的），`node_validate` 拿内核 `-t` 校验，`py team-node-add`（stdin 是节点的 JSON）。
- `copy 模板 新名字 [--port 端口]`（`py team-node-copy`）：整份复制一个节点（`deepcopy`，`reality-opts` 这些也是新的一份），只换名字、
  端口。一台服务器上按端口分开的几个入站（各有各的出口）就这样一个个加，节点的密钥不出这台设备（加外部账号时也不经手）。
- `rm 节点`（`py team-node-rm`）：还有账号走它、别的节点经它连出去、它是 `install_node` 时不去掉（`node_used`，原因里说是谁）；去掉最后
  一个时 `config.nodes` 回到 null。
- `install 节点|-`（`py team-node-install`，3.6.1 起）：指定各台设备直连拿不到安装脚本时经内置代理装客户端用的节点（`config.install_node`，
  见 clients.md「辅助安装」；`-` 是不再指定，写回空的）。只能是这个 Team 的节点（`no_node`）。每台设备的配置都带着 `install_node` 和它的定义
  （`needed_nodes`），所以指定、换、不再指定都给每台发布新的一版；没变时不发布。stdout 是原来的（没有是空行）和存上了几台。以前只有从维护者的
  映射导入（`cca team import Team policy.json`，3.6.0 去掉了）时写它。
- 改了都先过一遍成员设备查配置的那一套（`fill_problems`），不合格的不存（`node`），再和 `map` 一样对一遍、发布。给各台设备的配置只带它的
  账号用得着的节点（`needed_nodes`）：加、复制、去掉没人用的节点，哪台设备的配置都不变（`各台设备的配置没有变`），有账号走它了（`cca team map`）
  才发出去。还没有节点的 Team 第一次加时策略组是 `OpenAi`。
- `test [节点…] [--tool 工具] [--json]`（`team_node_test`）：实测出口。另起一个临时内核（`core_bin`；不碰在跑的内置代理和路由器），
  `py team-node-testconfig` 把配置写进 `mktemp -d` 的目录（700，文件 600、`O_EXCL`，EXIT trap 停内核、删目录；corenet 的
  `test_proxy_config`：127.0.0.1 上每个节点一个入站 `cca-test-N` 直通它，带上 `dialer-proxy` 连着的，`MATCH,REJECT`，不开控制接口、
  TUN、DNS；别的程序开着 TUN 时和内置代理一样绑定物理网卡，`core_bind_apply`）。经每个入站同时取账号要用的服务（`--tool` 的，没写时看这个 Team 里走这些节点的
  账号是哪些工具的，都没有按 Claude：claude.ai / chatgpt.com）和 www.cloudflare.com（服务器自己的出口）的 `/cdn-cgi/trace`，各试两次；
  哪个都没取到的直连它的服务器端口（`port_open`），分清没开入站和入站参数不对。结果交给 `py team-node-verdict`（`judge`）：不通、经它出得去
  而要用的服务不通、出口在用这个服务的工具不能用的地区（各工具自己的名单 `Tool.restricted`，network.md：claude.ai 看到的照 Claude 的、chatgpt.com 照 OpenAI 的；服务器自己的出口在只测它时、或者走这个节点的账号里有 Antigravity 的时候照 Antigravity 的——testconfig 每个节点一行的最后一列是走它的账号是哪几种工具的，bash 照样交给 verdict）、和别的测着的节点在服务那边是同一个 IP、别的节点在那边有自己的出口而它看到的是服务器
  自己的 IP。退出码：0 都好；1 有节点不通；2 全都不通（多半是这台机器的网络）；3 都通了、有要提醒的。不写节点是全部。`--json`
  （`kind: team_node_test`：`hosts`、每个节点的 `state`、`exits`、`tcp`、`notes`）给脚本用。
- 只在命令行里（App 不调）；失败的原因码 `team_no_node`、`team_node`、`team_node_used`、`team_name`、`team_usage`（PROTOCOL 4.14）。
- 代理中转（`cca team relay Team [ls [--json] | add 节点 [--cf|--proxy] | rm 节点 | first 节点 | via all|节点…]`，新加的；bash 的 `team_relay`、辅助程序的 `team-relay`，
  `cmd/team/admin/relay.rs`）：哪些节点当中转、哪些节点要经中转连，存在 `config.relay`，见 relay.md。是中转的节点 `rm` 不了（`node_used`），要经中转的节点去掉了顺手从 `via` 里拿掉
- 加外部账号的做法：`copy` 出新节点 → `test`（同一组里有账号在用的节点当对照）→ 好了 `cca team map`，不好 `rm` 撤回。3.5.3-beta.8 起由维护者本机的
  skill（`cca-external-account`，不进 git）照这个做，2026-11-26 删掉了，现在是手动。

## 导出、导入、修改配置（`cca team export|import|edit`，3.6.14 起）

管理员把一个 Team 的配置整份写成 JSON 文件、照这样一个文件整份换掉（备份、搬到另一个 Team、一次改很多项）。辅助程序在 `cmd/team/admin/config.rs`
（`py team-config`），bash 是 `team_export`、`team_import`、`team_edit`、`team_config_apply`：

- 文件：`{"kind": "cca-team-config", "version": 1 … 10, "team": 名字, "accounts": {工具: {邮箱: {"node", "alias", "mail_forwarders", "verify_inbox", "password", "ios_device"}}}, "ios_login": {"ssh", "config_home"}（4.1.11 起，没写不写；4.1.13 起另有 "ssh_key"、"resolver"、"hub_port"、"hub_token_file"、"auto"；4.1.19 起 "ssh_key" 写私钥本身，另有 "known_hosts"；4.2.2 起另有 "resolver_over_ssh"）, "default_verify_inbox": 默认的收件邮箱（没设不写）, "inbox_app_passwords": {收件邮箱: 应用专用密码}（没设不写）, "alias_lock", "install_node", "mail_forwarders"（3.7.11 起，没设不写）, "nodes": {"group", "proxies"} | null}`。
  最外层的 `mail_forwarders` 是给每个账号的，账号里的（3.8.0 起，没设不写）是单独给它的。收登录、验证邮件的 Gmail（见「收登录邮件的 Gmail」）3.8.2 起分两处写：
  最外层的 `inbox_app_passwords` 是收件邮箱 → 它的应用专用密码（明文；一个邮箱只写一次：几个账号共用一个 Gmail 时密码不重复），账号里的 `verify_inbox` 是它用哪个
  （不一定是它注册用的邮箱）；不写时它自己的邮箱在 `inbox_app_passwords` 里就用它自己的（注册邮箱就是收件邮箱的什么都不用写），写 `false` 是不用（导出时只在
  「它自己的邮箱是别的账号的收件邮箱、它自己却不用」时写）。最外层的 `default_verify_inbox` 是默认的那个，它的密码也写在 `inbox_app_passwords` 里：没写的账号先看自己的邮箱在不在
  那里面，不在的用默认的；`false` 是连默认的也不用。导出时不写就认得出来的不写（自己的邮箱在里面、却跟着默认的，把默认的那个写出来）。有登录密码（ChatGPT、Gemini 账号那一行的 `password`，3.8.9 起，见「登录密码」）时 `version` 是 3，有代理中转（最外层的 `relay`，新加的，和 `config.relay` 一个样子，relay.md）时是 4，指定了登录用的 iPhone（账号里的 `ios_device`、最外层的 `ios_login`，4.1.11 起，见「iOS 登录」）时是 5，`ios_login` 里用到了 `ssh`、`config_home` 以外的几项（4.1.13 起）时是 6，有收件邮箱（`inbox_app_passwords`）时是 8，`ios_login` 里带着 SSH 私钥本身、主机密钥（4.1.19 起）时是 9，写着设备解析程序在手机接着的那台 Mac 上（`resolver_over_ssh`，4.2.2 起）时是 10，都没有时导出的还是 1（写用得着的最低的那一版：没用新写法的，旧版本的 cca 照样能导入）。
  最外层的这两项 version 8（4.1.18）才叫现在的名字：以前是 `verify_inbox`（4.1.17，version 7）、`verify_inboxes`（3.8.2 起，version 2），只差一个词尾、一个是地址一个是密码，维护者 2026-12-24 说容易混。
  以前的文件照样能导入，导出时不写了；名字和 `version` 对不上的（新的名字、旧的 version，或者反过来）不导，说改成什么。
  3.8.0、3.8.1 导出的 version 1 写在账号里（`gmail`、`gmail_password` 两个一起写），照样认。单独给账号的这几项按邮箱记：同一个邮箱的几种账号共用一份，
  导出时写在这个邮箱最前面的那一行（工具照 claude、codex、agy 的先后），导入时写在哪一行都行，写了几处要写得一样。
  `team` 只给人看（导入时不管：名字用 `cca team name` 改）；设备、每台设备能用哪些账号不在里面（它们是这个 Team 自己的），导入时照旧。
  导出时各工具都列出来（没有账号的是 `{}`），每个账号带着现在的别名（`alias_plan`），照位置编的不写（这个工具里第 N 个账号叫「Team 的名字-N」的，
  `export_accounts`：原样导回去还是它）。账号的值也可以只写节点。账号照文件里的先后，没写别名的照它在这个工具里排第几编成「Team 的名字-N」
  （`candidate` 只放写了的别名，再由 `default_aliases` 照位置编：插进、去掉、挪动了账号，后面没写别名的跟着重新编号，原来的别名不留；写成「Team 的名字-数字」
  样子的照位置重编，不会和照位置编的撞）。3.9.6 起 `map` 加的、去掉的同样照位置编（3.9.5 及以前 `alias_n` 照换上以后用着的号重新算，之后 `map` 加的接着
  最大的号往下编）。3.8.4 及以前不是这样：账号照原来的先后、新加的接在后面，没写别名的原来就在的留着原来的、新加的照 `default_aliases`
  接着编（用过的号不再用），插在中间的新账号拿到的是最后一个号。只是先后变了、别名都写了的不算改动（各台设备的配置不会白白重新发布）。
- 节点的定义带着密钥：导出的文件 600（`save_json(…, 600, follow_symlinks=false)`：放在那里的链接换成普通文件，不写到它指的地方），文件已经有了
  不覆盖（`--force` 才覆盖：App 的保存面板问过）；bash 说一句和密码一样保管。
- 查得严：`kind` 不对、`version` 比认得的新（说先更新 cca）、不认得的项（顶层、账号、`nodes` 里；version 1 的文件里写了 `verify_inboxes`、`verify_inbox`，
  version 2 的账号里写了 `gmail`、`gmail_password` 也算，说该怎么写）、不是邮箱、同一个工具里一个邮箱写两次（大小写、首尾空格规整以后）、没写节点、
  节点写 `-`、别名不合规（`alias_ok`）或者同一个工具里重名（3.9.5 及以前还有没写别名的照位置编的别名是同一个工具里别的账号写了的：`default_clashes`；
  3.9.6 起写成「Team 的名字-数字」样子的照位置重编，撞不上）、单独给账号的那几项同一个邮箱几处写得不一样、`verify_inbox`、`default_verify_inbox` 不在 `inbox_app_passwords` 里、
  `inbox_app_passwords` 里有没有账号用、也不是默认的（多半是漏写了 `verify_inbox`）、一个收件邮箱写了两个应用专用密码（version 1 里几个账号用同一个 Gmail 时）、
  `install_node` 不是这份配置里定义的节点、节点的定义过不了 `fill_problems`、`relay` 写得不对（version 不到 4、中转不是这份配置里定义的节点或者写了两次、`kind` 不是 proxy / cf，`relay_in_file`）、
  `ios_device`、`ios_login` 写得不对（version 不到 5、用了新的几项而不到 6、私钥本身和主机密钥不到 9、`resolver_over_ssh` 不到 10 或者没和 `ssh`、`resolver` 一起写、设备名是带着令牌的网址、`ios_login` 里写了 `devices` 或者不认得的，`ios_host_in_file`），都不导（原因码 `file`，一处处说，最多 8 处）：免得改动悄悄丢了。
- `check`：照文件换会改什么（不改）：加、去掉、换节点、改别名的账号，节点的定义加 / 改 / 去掉，策略组、锁定别名、安装客户端用的节点、信任的转发中转（给每个账号的一行，单独给账号的一个账号一行）、收登录邮件的 Gmail（换了默认的一行，说现在几个账号用它，跟着它变的不再一个个说；换了用哪个的一个账号一行；只换了应用专用密码的一个收件邮箱一行，带着用它的账号）；一种一行，多了说
  「等 N 个」。`! ` 开头的是提醒、不算改动：新加或者换了节点的账号走的节点这份配置里没有定义、这台设备（config.json 的 `nodes`）上也没有
  （这台设备没有可选节点时不说：说不准）；新定义的节点和这台设备上已有的节点同名（有同名节点的设备照它自己的那个走，`policy_fill` 同名的不换）；
  `--base`（`cca team edit` 打开时 `export` 给的配置摘要）对不上：这中间配置在别处改过，照这份换掉那些改动就没了。stdout 开头几行是 Team 的编号、
  名字、改了几项、去掉几个账号、文件的 SHA-256、新加和改了的节点定义有几个、信任的转发中转变宽时换完以后整份的摘要（`FwdSet::token`，见「转发中转」；
  没变宽是 `-`）、问同意时说的（`FwdSet::widen_phrase`，没变宽是 `-`），后面才是一行一项的说法。
- 新加、改了的节点定义不是 0 个时，bash 先拿内核校验（`team_config_validate`：`py team-config testconfig` 把文件里全部的节点定义拼成一份最小配置，
  `dialer-proxy` 连着的一起，`mktemp -d` 里 `core_bin -t`，和 `cca team node add` 一样：内核认不出的节点发出去，各台设备的路由器、内置代理整份配置都
  载不进去），过不了是 `team_file`、不问。
- 一样的不问、不换（`team_imported`）。不一样的：终端里先列出来（提醒用 `warn`），`consent team_config <编号>:<文件的 SHA-256 前 16 位>`（`detail` 是同样的几项，一项一句，提醒放在最后的「注意：」后面——事件里的换行会变成空格，
  不能一行一项；要去掉账号时默认答「不」；范围带着文件的摘要：App 里同意以后、重跑之前文件又改过，范围对不上，照新的内容再问），同意以后 `apply … --sha <check 时的 SHA-256>`：问过同意的不是这一份了（中间又改过）不换。换掉 `config`（3.9.5 及以前的 `alias_n` 一起去掉）、存盘，接上了服务器的
  发布（和 `map` 一样只给配置变了的设备发新的一版），再 `team_settle`。信任的转发中转比现在宽时，同意了这一份以后另外问一次
  `team_forwarders`（见「转发中转」），`apply` 带上 `--fwd <换完以后整份的摘要>`、在锁里核对：没带、对不上是 `consent`。
- `cca team edit Team`：`export --edit` 写到 Team 的目录里的 `edit.json`（`teams/**` 在 `CCA_DIR_PRIVATE` 里，`cca restore` 的备份不带它），
  `${EDITOR:-vi}` 打开（和 `cca edit` 一样），内容没变说「没有改动」；查不过说哪里不对、问要不要重新编辑；过了照上面的换。换在子 shell 里做：中途
  `die` 了照样删掉那一份。提问会话里不编辑：`terminal` 事件（`team_edit`），App 交给终端。
- App（要 `hello.team_config`）：管理员的「更多」里「导出配置…」（`NSSavePanel`，`cca team export … --force`）、「导入配置…」（`NSOpenPanel`，
  `cca team import` 照 4.3 问同意、重跑）、「在终端里修改配置…」（`Handoff.teamEdit`）。
- 以前的 `cca team import Team policy.json`（维护者的映射，3.6.0 去掉了，那时说用法）现在照这个流程查：不是导出的配置，说清楚、不导。`--mine` 照旧。

## 转发中转（`cca team forwarder`，3.7.11 起）

Team 给的账号（3.8.1 起三种工具的，3.8.0 只有 Claude 的）信任哪些转发中转（mail.md「信任转发中转」：隐私别名、转发服务去掉发件的公司——Anthropic、OpenAI、Google——的 DKIM、用自己的域名重签的那种）由 Team 的配置定，
Team 说了算：这些账号在各台设备上照配置认，这台设备上登记的（`mail.accounts[acct_id].forwarder`）不算数、也登记不了。配置里是两份：给每个账号的
`mail_forwarders`，3.8.0 起还有单独给哪几个账号的 `account_forwarders`（{邮箱: [域名…]}：按邮箱记，同一个邮箱的几种账号共用一份）；一个账号信任的是给每个账号的加上单独给它的
（`FwdSet::for_account`，`cmd/mail.rs`），两份里都没有它的就一个中转都不信。不是 Team 给的账号照旧各台设备自己登记。

- 管理员：`cca team forwarder Team [账号] [域名… | off]`（`py team-forwarder Team [--account 邮箱] [check|set 域名… [--ok 摘要]]`，`admin.rs` 的
  `cmd_team_forwarder`；几位管理员都能改）。没写账号改的是给每个账号的；写了（bash 认带 @ 的那一个参数）改的是单独给这个账号的（`mail_account`：
  小写，`工具:` 开头也行，哪种工具的账号都行：按邮箱记；这个 Team 的配置里没有这个账号是 `no_account`，3.8.0 只认 Claude 的、别的工具的是 `usage`）。不写域名是看现在的（stdout：编号、名字、
  给每个账号的名单，再一个账号一行「邮箱、Tab、名单」：单独设了的那几个；带 `--account` 时只有它那一行，名单可以是空的）；`check` 规整、查过以后给编号、
  名字、原来的、新的（逗号连起来；带 `--account` 时都是单独给它的那一份）、变没变宽（1 / 0）、改完以后整份的摘要（`FwdSet::token`，见下面）、问同意时
  说的（`FwdSet::widen_phrase`，没变宽是 `-`）、哪个账号（`-` 是给每个账号的）；`set` 把整份存进 admin.json 的 `config.mail_forwarders`、
  `config.account_forwarders`（`put_forwarders`：空的去掉这一项）、接上了服务器的发布（stdout：名字、存上了几台）。每一项照 `team_fwd_check`（`cmd/mail.rs`）查：去掉首尾空白、小写以后要是域名（`MAIL_DOMAIN_RE`：
  不带 @、协议、端口；不超过 253 个字符、每一段不超过 63 个：`FWD_LEN`）；和公共邮箱的域名（`MAIL_PUBLIC`：gmail.com、outlook.com、qq.com……）一样、是它的子域名或者盖住它的都不行（`mail_fwd_ok`
  两个方向都查）；不能是公共的后缀（两段、头一段是 co、com、net、org、gov、edu、ac、ne、or、go、第二段两个字母：co.uk 这类；不是完整的公共后缀表，
  拦的是常见的写错）。不合格是 `domain`（bash 报 `team_domain`），`off` 不能和域名一起写。`fwd_norm`：去重、排序、被别的盖住的子域名去掉
  （有 relay.example.com 就不要 a.relay.example.com）。规整以后最多 64 项（`FWD_MAX`，导入的文件也照它）：超了是 `domain`——不然存进 admin.json
  以后，给拿到这些账号的设备发布时 `doc_problems` 都不收，这些设备什么改动都收不到。
- 变宽要同意（`FwdSet::widens`：两份各比各的，`fwd_widens`：新名单里有原来的哪一项都盖不住的。给每个账号的比原来给每个账号的，每个账号单独的比它原来
  单独的——单独给的哪怕已经在给每个账号的里面也算宽：以后给每个账号的去掉了，单独给的那一份照样管用）。同意的范围是改完以后整份的摘要（`FwdSet::token`：
  给每个账号的域名一行一个，接着单独给账号的「邮箱 域名」一行一个，都排好了、最后不带换行，SHA-256 的前 16 位；没有单独给账号的时候和 3.7.11 的一样）。
  bash 的 `team_forwarder_consent`，`consent team_forwarders <编号>:<摘要>`，默认「不」，问「确定让「名字」给的账号……？（不安全，见说明）」，
  中间是 `widen_phrase`（宽了的那几份：「信任转发中转 a、b」「邮箱 信任转发中转 c」，用「；」连起来）；终端里先把不安全说清楚（`TEAM_FWD_WHY`）；`set … --ok <摘要>` 在锁里再比一次（`admin_of` 拿着锁、取过共享的那一份）：还是变宽、摘要对不上是 `consent`
  （`team_consent`）。窄了、去掉不问。改完 bash 马上 `py team-sync "$tid"`（建 Team 的这台也拿到这些账号的话照新的名单，不用等一小时），再 `team_settle`。
- 配置：`build_doc` 只在名单不是空的、这台设备拿到了有邮箱助手的账号（`has_mail`：3.8.1 起三种工具的都算）时写 `mail_forwarders`，`account_forwarders` 只带这台设备拿到了的、单独设了的账号：
  别的设备的配置不变，不白白发布新的一版。设备上 `doc_forwarders`、`doc_acct_forwarders`（`cmd/mail.rs`）照同一个 `team_fwd_check` 再查一遍、
  `fwd_norm`，不合格的那一项不算，单独给的只认这份配置里有的账号（`doc_has_account`：哪种工具的都行；管理员那边查过，这里防的是旧的、手写的配置）。`cca team map Team 工具 邮箱 -`
  把账号从 Team 里去掉时，单独给它的一起去掉（同一个邮箱别的工具里还有账号时留着；不然以后再加回来，悄悄带着以前的）；3.8.0 以前的 cca 当管理员去掉账号时不清它，管理员的命令
  读配置时（`admin_of` 的 `drop_stale_forwarders`）先去掉这种留下的，改了配置存盘时一起写回。
- 设备上照它：核对的入口是 `mail_forwarders(c, key)`（`cmd/mail.rs`）——账号是 Team 给的（`team_fwd_of`：这个工具的 `policy_sources` 照邮箱认，
  几个 Team 都给了的照最先加入的那个）就是那个 Team 给它的（`team_fwd`：给每个账号的加上单独给它的），不然是本机登记的那一个（0 个或 1 个）；`mail_judge`、`mail_verdict`、`whose`
  拿到的都是列表，哪一个对上就走 `mail_judge_fwd`（`via` 是 `"forwarder"`）。建 Team 的设备自己也拿到这些账号时一样照它（`grant` 了才算）。
  `cca [codex|agy] mail trust-forwarder 账号 域名`：辅助程序先 `--check`，Team 给的账号退出码 3、stdout 是「编号\t名字\t名单」，bash 报 `mail_team`、说是哪个 Team、
  谁能改（`cca team forwarder 编号的前 8 位 邮箱 域名…`：只给这个账号）；`off` 照样能清掉这台设备以前登记的（不算数的那一项）。`cca mail status` 的
  「信任中转」几行说是 Team 定的、这台设备登记的哪个不算数，有单独给这个账号的另起一行。
  有 Team 的配置文件在、却读不出来时（`unreadable_grants`，`core/team.rs`：文件坏了，说不准这个账号是不是它给的、它信不信），这台设备
  登记的也先不算、一个都不信（`mail status` 那一行说是哪个 Team 的配置读不出来）；还没同步到过配置的 Team 不算（它还没给过账号）。Team 不再给
  这个账号以后（管理员不再给、退出了、被移除了：Team 加进来的收起来，这台设备原来就有的留在账号表里），以前登记的照旧算数。
- 说一声：`team_forwarders_say`（`core/policy.rs`，`reconcile` 里，只在 macOS 上）：给了这台设备这个工具的账号、这台设备又不是建它的那台的 Team（`ctx.rs` 对有邮箱助手的每种工具各跑一遍，照这种工具说「它给的 ChatGPT 账号……标注来自 OpenAI」），
  名单和这种工具的状态里的 `team_forwarders_said`（{编号: 名单}，只记非空的；各工具各记各的）不一样时在 stderr 上说一句（第一次拿到、换了、不再信任），记下来；
  单独给账号的另记在 `team_own_forwarders_said`（{编号: {邮箱: 名单}}），一个账号一句（只说照这个 Team 算数的账号：几个 Team 都给了的，先加入的那个说）。
  stderr 接的是 /dev/null 时不说也不记（`stderr_is_null`：后台的 `_team-sync`、`sync-state quiet`——不然后台同步到的新名单刚记下就没人看得到了），
  App 起的命令（`CCA_GUI`：stderr 交给 App，只在出错时给人看；App 开着时它定时跑的命令总在终端的前头）也一样，
  留给下一条在前台对一遍账号表的命令；只读（`_gui state`）也不说，`notices` 里没有它（那是「下次运行时会做的改动」）。记过的 Team 这一轮没看到时，
  说得准退出了、被移除了（`grant_settled`）才删记录。
- 界面：`_gui state` 的 `mail.team_forwarders`（`mail_view`：`{team, team_name, domains, local}`，`domains` 是合起来的；这时 `forwarder` 是 null），`team devices --json` 的
  `mail_forwarders`、`account_forwarders`（PROTOCOL 2.2、4.11、4.14）。App：管理员的「设备和账号」里「信任的转发中转」（见「界面」）；账号页「邮箱」一节有
  `team_forwarders` 时没有「信任转发中转」的开关，照它说是哪个 Team 定的、信任哪些（`Texts.mailTeamForwarders`；一个都不信的只在配置了邮箱时说），
  这台设备以前登记、不算数的那一个另起一行，「清掉」是 `[codex|agy] mail trust-forwarder KEY off`。
- 旧版本：以前的 cca 不认得 `mail_forwarders`：Team 给的账号照它自己登记的（没登记就不信）；以前的 cca 当管理员发布配置时会丢掉这一项（它的
  `config` 里没有）：各台设备上就一个都不信了——都是往不信的那边错。更新到这一版以后，Team 给的账号以前在设备上登记的中转不算数了：WhatsNew 要说。
  3.8.0 以前的 cca 不认得 `account_forwarders`：单独给的那几个账号在那里只照给每个账号的，它当管理员发布配置时也不带——同样往不信的那边错，
  几位管理员要一起更新。
- 导出的文件里是 `mail_forwarders`（没设不写）、账号那一行的 `mail_forwarders`（单独给它的，没设不写；按邮箱记，写在这个邮箱最前面的那种工具的那一行；3.8.0 以前的 cca 导入时说不认得、不导），
  导入时同样规整、查（`mail_forwarders：…`、`Claude 的 邮箱：mail_forwarders：…` 说哪一项不对；哪种工具的那一行都收，同一个邮箱写了两处说在哪一行写过了；3.8.0 别的工具的账号写了不收），`check` 一个账号一行说单独给的
  怎么变；变宽时的同意见「导出、导入、修改配置」。

## 收登录邮件的 Gmail（`cca team mail`，3.8.0 起）

管理员给这个 Team 的账号（3.8.1 起三种工具的，3.8.0 只有 Claude 的；按邮箱记，同一个邮箱的几种账号共用）定一个收登录邮件的 Gmail（mail.md 的邮箱助手：登录邮件一到，cca 在这个账号专属的 Chrome 里打开里面的链接，ChatGPT、Gemini 的是把验证码复制到剪贴板），连同这个
Gmail 的应用专用密码放进配置（admin.json 的 `config.account_gmail`：{邮箱: {"user": 地址, "password": 应用专用密码}}），跟着配置加密发给拿到这个账号的
设备：那里照它连 Gmail，那台设备给这个账号配的 Gmail（默认的、单独给它的）都不算数。省得每台设备各配邮箱助手、各建应用专用密码；代价是密码到了每台
拿到这个账号的设备上（那台设备的用户读得到它，它能读这个 Gmail 里所有的邮件）：每个账号最好用一个只收它的登录邮件的 Gmail；移除设备收不回它已经拿到的
配置，要去 Google 那边撤销这个密码、建一个新的再设。

默认的那个（`cca team mail Team --default`，4.1.17 起；admin.json 的 `config.default_gmail`：{"user", "password", "off"?: [邮箱…]}）：没单独设的账号都用它，以后加进这个 Team 的
也是；单独设了的照单独的，`off` 里的连默认的也不用。规矩都在 `TeamMail`（`cmd/mail.rs`）：`given` 是这个账号用哪个，单独设成默认的那个地址就是跟着默认的（默认的换了一起换），
没有默认的时没有 `off` 这回事。**设备拿到的配置里没有「默认的」**：`build_doc` 替这台设备拿到的、跟着默认的账号填进 `account_gmail`，所以设备不用更新，旧版本也照它；换了默认的，
只有拿到跟着它的账号的设备发新的一版。代价比单独设的大：这些账号的登录邮件都在一个邮箱里，只拿到其中一个账号的设备也读得到别的账号的、能照着登录它们。所以提问的那一页、App 那一块、
README 都写明：设备不都信得过的，给账号单独设一个。

- 命令：`cca team mail Team` 列出设了的（只有地址；默认的在最前面，说了不用的也列）；`cca team mail Team 账号 [Gmail 地址]`（账号写邮箱或者 `工具:邮箱`，要是这个 Team 里的账号，哪种工具的都行：
  没有是 `team_no_account`；3.8.0 只认 Claude 的，别的工具的是 `team_usage`）问地址（写了就不问；终端里 `team.mail_address`，预填现在的）和应用专用密码（`team.mail_password`；
  App 里 `team.mail` 一页问完），密码经 stdin 交给 `py team-mail Team 邮箱 set 地址`（`cmd_team_mail`，`team/admin.rs`）：先查样子（地址照
  `MAIL_ADDR_RE`，密码去掉空白以后照 `gmail_pw_ok`：8 个以上看得见的字符、最多 `GMAIL_PW_MAX`；不对的不联网），再照这台设备连 Gmail 的方式（`cca mail setup`
  配的默认那一项的代理，没配是照系统代理）登录一次（`mail_try`，`mail/cmds.rs`，和 `cca mail setup` 共用），过了才存进 admin.json、发布（`settle`）。
  用同一个 Gmail 收信的别的账号一起换成这个密码（3.8.2 起：一个收件邮箱只记一个，导出的文件里也只写一个；以前的版本可能各存了一个），`py team-mail` 的 stdout
  第三行是一起换了的有几个（`off` 是 0），bash 不是 0 时说一句。原因码
  `mail_address`（地址不对：重问地址）、`mail_auth`（密码的样子不对、Gmail 不认：重问密码）、`mail_connect`（连不上：`fail` 的 `mail_connect`，不重问）。
  `off` 是不再给（有默认的时连默认的也不给）；`cca team mail Team 账号 --default` 是改用默认的（还没有默认的是 `mail_default`）；`--default [Gmail 地址]` 问、核对、存的和一个
  账号的一样，`--default off` 是不再有默认的。`py team-mail` 的 stdout：不写账号是编号、名字，再是默认的一行 `--default\t地址\t几个账号用它`（有的话）、一个账号一行 `邮箱\t地址|off`；写了账号
  是编号、名字、`邮箱\t现在用的地址`，有默认的时第四行是 `own|default|off`；`… --default` 第三行是 `--default\t地址`；`set` 是名字、几台设备的配置发布了、第三行（账号：一起换了密码的
  另外几个；默认的：几个账号用它），账号设成了默认的那个地址时第四行是 `default`，默认的后面一行一个不跟着它的 `邮箱\t地址|off`；`账号 --default` 第三行是默认的地址，`--default off` 第三行
  是原来几个账号用着它。设了、去掉以后这台设备马上同步一次（`py team-sync`）再 `team_settle`；结果都是 `team_mail`。不问同意：它不放宽 cca 认哪些邮件
  （转发中转那种才问）。登录核对时拿着这个 Team 的锁（`admin_of`）。
- 配置：`build_doc` 只带这台设备拿到了的、设了的或者跟着默认的账号的（`TeamMail::given`；设备上读的是 `doc_acct_gmail`：只要这份配置里有的账号的，哪种工具的都行，地址、密码不合格的跳过），别的设备的配置不变。
  `cca team map Team 工具 邮箱 -` 去掉账号时一起去掉（同一个邮箱别的工具里还有账号时留着）；3.8.0 以前的 cca 当管理员去掉账号时不清它，管理员的命令读配置时（`admin_of` 的 `drop_stale`）
  先去掉这种留下的（`off` 里的也是）。`team devices --json` 的 `account_gmail`（单独设的）、`default_gmail` 只有地址，密码不出辅助程序。
- 设备上照它：连 Gmail 的设置一律经 `mail_use(c, key)`（`cmd/mail.rs`；`mail_cfg` 只看 config.json）：账号是 Team 给的（`team_gmail_of`：这个工具的
  `policy_sources` 照邮箱认，几个 Team 都给了的照最先加入的那个）、那个 Team 又给了它 Gmail 时，地址换成 Team 给的、`source` 是 `account`、多一项 `team`
  （编号）；登录时自动打开、连接方式（代理）还照这台设备的（这个账号单独的 → 默认的 → 自动打开、照系统代理）。密码经 `mail_secret`：有 `team` 的到那个
  Team 的配置里取（没有了说先 `cca team sync`），别的照旧从钥匙串读。`cca [codex|agy] mail open`、登录时盯邮箱、`_gui mail-list` 都照它。`cca [codex|agy] mail setup --account 账号`：
  辅助程序 `mail-team 账号` 退出码 3、stdout 是「编号\t名字\tGmail」，bash 报 `mail_team`、说是哪个 Team 给的、谁能改（`cca team mail 编号的前 8 位 邮箱`）；
  `cca mail forget --account` 照样能清掉这台设备以前单独配的（不算数的那一个）。`cca mail status` 那一行说是 Team 给的，这台设备单独配的另起一行说不算数。
- 界面：`_gui state` 的 `mail.team_gmail`（`mail_view`：`{team, team_name, user, local}`，`local` 是这台设备单独配过、不算数的地址；这时 `user` 就是
  Team 给的、`source` 是 `account`），`team devices --json` 的 `account_gmail`（PROTOCOL 2.2、4.11、4.14）。App：管理员的「设备和账号」里「收登录邮件的
  Gmail」（见「界面」）；账号页「邮箱」一节有 `team_gmail` 时照它说（`Texts.mailTeamGmail`，标签「Team 给的」），菜单里没有给这个账号单独配置邮箱的那一项，
  这台设备以前单独配的另起一行（`Texts.mailTeamGmailStale`），「清掉」是 `mail forget --account`。
- 导出的文件（有它时是 version 8）：应用专用密码在最外层的 `inbox_app_passwords`（{收件邮箱: 密码}，明文，文件本来就是 600；一个收件邮箱只写一次），账号那一行的
  `verify_inbox` 是它用哪个（和转发中转一样写在这个邮箱最前面的那一行；用它自己的邮箱收的不写，它自己的邮箱给别的账号收信、它自己不用的写 `false`；没设不写，
  一个都没设时整份还是 version 1）。admin.json 里一个账号一份（{"user", "password"}），以前的版本可能给共用一个 Gmail 的几个账号各存了一个密码：导出时照账号的先后
  取第一个，导回去就都是它（`check` 会说）。导入时（`parse`）version 2 照上面的规则认，version 1（3.8.0、3.8.1 导出的）认账号里的 `gmail`、`gmail_password`
  （两个一起写；只写一个、写错了说哪一项不对；同一个邮箱几行写得一样的算一份，不一样的说和哪一行不一样；几个账号用同一个 Gmail、密码写得不一样的不导）；
  这里不登录 Gmail 核对：`check` 换了用哪个的一个账号一行、只换了应用专用密码的一个收件邮箱一行（带着用它的账号），另有一行 `! ` 提醒写错了要到各台设备
  登录时才看得出来（`cca team mail` 改的会先核对）。不为它另问同意。设备的配置（`account_gmail`）和 admin.json 的样子没变：3.8.0、3.8.1 的设备、管理员照样读；
  它们导入不了 version 2 的文件（说先更新 cca）。默认的那个在文件里是最外层的 `default_verify_inbox`（这两项以前的名字见「导出、导入、修改配置」）。
- 旧版本：以前的 cca 不认得 `account_gmail`：那里照它自己配的；以前的 cca 当管理员发布配置时会丢掉这一项（它的 `config` 里没有），几位管理员要一起更新。默认的那个
  一样：4.1.16 及以前的 cca 当管理员发布时不会替跟着默认的账号填，拿到它们的设备就没有这个 Gmail 了，等更新过的管理员再发布才回来。

## 登录密码（`cca team password`，3.8.9 起）

管理员给这个 Team 里的 ChatGPT（Codex）、Gemini（Antigravity）账号设登录密码（admin.json 的 `config.login_passwords`：{工具: {邮箱: 密码}}，按工具记：同一个邮箱的
ChatGPT 账号和 Gemini 账号是两家的账号，密码各是各的），跟着配置加密发给拿到这个账号的设备：那里登录它时，cca 在它专属的 Chrome 里把密码填进
登录页、提交（`cli/src/cmd/login/fill.rs`），各台设备上的人不用知道密码、自己输。Claude 的登录不用密码（登录邮件里的链接），不给 Claude 账号设
（`Tool::pw_host` 是空的）。代价和「收登录邮件的 Gmail」一样：密码到了每台拿到这个账号的设备上（那台设备的用户读得到它）；移除设备收不回它已经拿到的
配置，要去 OpenAI、Google 那边改密码、再设一次。

- 命令：`cca team password Team` 列出设了的（只有邮箱）；`cca team password Team 账号`（账号写 `工具:邮箱`，或者邮箱：这个 Team 里只有一种用密码登录的账号
  是它时）问两遍密码（终端里 `team.password_new`、`team.password_again`，输入不显示；App 里 `team.password` 一页两个 `secret`，两遍不一样带着原因重问），
  经 stdin 交给 `py team-password Team 工具:邮箱 set`（`cmd_team_password`，`team/admin/password.rs`：去掉末尾的一个换行；`pw_ok`：不是空的、不超过
  `PW_MAX`（256）字节、没有控制字符），存进 admin.json、发布（`settle`）。这里不登录核对：核对就得替那台设备登录一次（对方的风控、验证码）。`off` 是不再给。
  原因码 `no_account`（Team 里没有这个账号）、`unsupported`（Claude 账号）、`ambiguous`（同一个邮箱的 ChatGPT、Gemini 账号都有：写 `工具:邮箱`）、
  `bad_password`（bash 重问）、`usage`、`not_admin`，bash 照 `team_fail` 报成 `team_…`（PROTOCOL 4.14）。设了、去掉以后这台设备马上同步一次（`py team-sync`）
  再 `team_settle`；结果都是 `team_password`。不问同意：它不放宽 cca 认哪些网站、邮件。`py team-password` 的 stdout：列出时是编号、名字，再一个账号一行
  「工具\t邮箱\t工具的名字」；只写账号时是编号、名字和一行「工具\t邮箱\t设了没有（1 | 0）\t工具的名字\t登录网站」（问之前说清楚；`off` 时没设的不发布）；
  `set`、`off` 是名字、工具、邮箱、存上了几台的配置（`team_stored`）。
- 配置：`build_doc` 只带这台设备拿到了的那几个账号的（`pw_dict(doc_login_passwords(config), …)`：去掉了的账号的、登录不用密码的工具的、不合格的跳过），
  和节点的密钥一样只在这台设备的那一份里、经它的密钥加密；一个都没有时配置里没有这一项，和以前一样。`cca team map Team 工具 邮箱 -` 去掉账号时一起去掉
  （`doc_login_passwords` 只认配置里还有的账号）；管理员的命令读配置时（`admin_of` 的 `drop_stale`）先去掉留下的。`team devices --json` 的 `login_passwords`
  只有邮箱（{工具: [邮箱…]}，登录用密码的工具都列上，没设的是 []：App 照它知道有这一块、能给哪几种账号设），密码不出辅助程序。
- 设备上：`team_password(工具, 邮箱)`（`password.rs`）照 `policy_sources` 找给这个账号的 Team（几个 Team 都给了的照最先加入的那个），到它的配置里取。
  登录时起一个 `Filler`（`fill.rs`）：`cca codex login` 在 `login-flow` 里（`codex.rs`），`cca agy login` 在等授权码的时候（`login/agy.rs`），服务器上登录时
  Mac 这头的 `cca codex login-page` 在 `login-catch` 里、`cca agy login-page` 是 `py login-fill`。它经 macOS 的辅助功能看账号专属的那个 Chrome（照
  `open_chrome` 记下的 `browser-runtime.json`：进程号、启动时间对得上），每 0.3 秒看一眼当前标签页的地址和有焦点的输入框（`AXEnhancedUserInterface`
  让 Chrome 把网页交给辅助功能；主窗口（`AXMainWindow`，没有时是有焦点的那个：Chrome 自己的小窗拿走焦点时那个窗口没有地址）的 `AXDocument`，
  焦点的 `AXRole`、`AXDOMIdentifier`、`AXNumberOfCharacters`，往上找到的 `AXWebArea` 的 `AXURL`；Google 的邮箱框另读 `AXValue`）：
  - 只在这个工具的登录网站（`Tool::pw_host`：`auth.openai.com`、`accounts.google.com`，https）的页面上，框也要在这个网站的页面里（别的网站嵌进来的不填）；
  - Google 先问邮箱时（框的 id 是 `identifierId`）：空的替它填这个账号的邮箱、回车；Google 已经照登录网址里的 `login_hint` 填好了这个邮箱（agy 的登录
    就是这样：`login_hint_url` 补上的，实测）只回车（`Act::Next`）；填着别的邮箱时不动；
  - 焦点在空的密码框里、页面上写着这个账号的邮箱（不分大小写）时填密码（设 `AXValue`）、回车（`AXFrontmost` 以后 `CGEventPostToPid`）；页面上不是这个
    账号的不填，说一声。设好以后 Chrome 过一会儿才报新的字数（实测：刚设完读还是 0，0.1 秒后才对）：再看几眼（`typed`，最多 3 秒）、框里真有字了才
    回车，一直没有就说没填进去、请自己输（邮箱一样）；
  - 一次登录只填一次：填过以后又回到空的密码框（对方不认）说一声、改成自己输，不反复试；
  - agy：登录完跳到 `AGY_REDIRECT`（`antigravity.google/oauth-callback`）那一页时，地址里的授权码（state 对得上这次登录的）也接住，交给 agy，不用贴
    （`wait_answer` 每 0.2 秒看一眼终端，两边谁先到用谁）；Mac 上的 `login-page` 接住以后放进剪贴板、打到 stdout（`py login-fill` 退出码 0 / 3：复制好了 /
    没复制成；2 是没有 Team 给的密码、没允许辅助功能、不是 agy 的登录网址：bash 照旧让用户把页面上的授权码抄回服务器），回到服务器的终端粘贴；
  - 要点「继续」「允许」、要验证码的照常自己来（邮箱助手照旧盯着验证码）；盯到拿到授权码、登录结束为止，最多 30 分钟。
  不用 Chrome 的调试接口（CDP）：要带 `--remote-debugging-*` 起 Chrome，页面知道自己被自动控制（`navigator.webdriver`），Google 不让这样登录；固定端口的
  调试接口本机谁都连得上。辅助功能要运行 cca 的终端在「系统设置 › 隐私与安全性 › 辅助功能」里被允许（`AXIsProcessTrusted`）：没允许时说一声、弹出系统的
  询问（`AXIsProcessTrustedWithOptions`），这次照旧自己输。App 里点「登录」用的是系统自带的「终端」：要允许的是它。ApplicationServices、CoreGraphics
  用到时才 `dlopen`。Linux 上没有（AX 那一半只在 macOS 上编）：服务器上登录时自动填发生在 Mac 那一头。
- 测试里（`home_swapped()`：HOME 换过时）`CCA_FAKE_AX` 指一份假的页面（`FakeScreen`：`{"trusted", "chrome", "pages": [{"url"（`{state}` 换成这次登录的）,
  "field": {"secure", "id", "chars", "value", "lag", "page"}, "texts", "auto"}]}`；`value` 是框里原来的字（Google 照 login_hint 填好的邮箱，`chars` 默认是它的
  长度），`lag` 是填了以后还有几眼看到的是原来的样子（像真的 Chrome）；提交以后翻到下一页，`auto` 是看几眼以后自己翻：像用户点了「继续」），做了什么
  一行一句记在旁边的 `.log` 里（`TYPE 字`、`SUBMIT`、`FINISH`）。假的 Codex app-server 在 `$CCA_T/fill_wait` 在时等那份 `.log` 里有 `SUBMIT` 才当登录完
  （`fill_wait`，`tests/tool/fake/mod.rs`）。
- 导出的文件（有登录密码时是 version 3）：ChatGPT、Gemini 账号那一行的 `password`（明文，文件本来就是 600），按工具记（同一个邮箱的两种账号各写
  各的）；Claude 账号写了、version 1 / 2 的文件里写了说哪里不对，导入时照 `pw_ok` 查（说错处时不带密码）；`check` 一个账号一行（设上 / 去掉 / 换了，
  不说密码），另有一行 `! ` 提醒这里不核对。没有登录密码的 Team 导出的还是 1 或者 2；3.8.8 及以前的 cca 导入不了 version 3（说先更新 cca）。
- 旧版本：以前的 cca 不认得 `login_passwords`：那里登录时照旧自己输；以前的 cca 当管理员发布配置时会丢掉这一项，几位管理员要一起更新。
- 真的登录页上试过的（2026-11-30，一个 Gemini 账号，Mac 上的 Chrome 159，运行 cca 的终端是 Termius）：Google 的邮箱页已经照 `login_hint` 填好了
  邮箱（`identifierId`，`AXValue` 读得到）；密码页上焦点在密码框（`AXSecureTextField`）里，页面上写着邮箱；设 `AXValue` 以后 Chrome 照用户输入一样处理，
  字数过一会儿才更新；`AXFrontmost` 以后 `CGEventPostToPid` 的回车提交了，Google 接受了 Team 给的密码，接着是 Antigravity 的授权页
  （`signin/oauth/v3/firstparty/nativeapp`，要自己点「继续」）。同时 Chrome 自己弹出「以…的身份继续」（第一次在这个 Chrome 里登录 Google 以后，
  `chrome://signin-dice-web-intercept`），它拿走焦点（所以地址看主窗口）。3.8.9 在真的辅助功能上有三处不对，之后的版本修好：读不到的属性（拿回来是空指针）
  让辅助程序当场停下（`Cf::own` 写成了 `then_some(Cf(r))`：先造出 `Cf(空)` 再丢掉，drop 里 `CFRelease(NULL)`，Trace/BPT trap；`fill::ax` 的单元测试
  `values_that_are_not_there` 经真的辅助功能读这个进程自己），已经填好的邮箱一直等它变空，填完马上看字数是 0 就当没填进去。还没试过的：OpenAI 的页面、
  agy 登录完跳到的那一页上接授权码（parity.md「还没补的」）。

## iOS 登录（`cca team ios`，4.1.11 起）

管理员说这个 Team 里的哪个账号在哪台 iPhone 上登录、那些 iPhone 怎么连；拿到账号的设备什么都不用配，登录它时就在那台手机上走（ios-login.md）。以前要在每台
Mac 上各自 `cca ios setup`、`cca ios bind`。admin.json 的 `config.ios_login`：`{"devices": {邮箱: Swipt 里的设备名}}`，按邮箱记：同一个邮箱的三种账号共用一台，和
`cca ios bind` 一样；另有怎么连的几项，就是 `cca ios setup` 的那六项（4.1.13 起；4.1.11、4.1.12 只有 `ssh`、`config_home`）加 `"auto": false`（没写 `--ios` 时不走手机，没写是走）。辅助程序在
`team/admin/ios.rs`，六项的读写、检查在 `login/ios_host.rs`（`Host`：`cca ios setup`、绑定、Team、导出的文件共用），设备上怎么用 Team 的在 `login/ios_import.rs`；bash 是 `team_ios`、`ios_import_cmd`。

- `resolver` 是**各台设备上**的路径（`resolver_over_ssh` 是 true 时是控机上的，见下面），`config_home`、`hub_token_file` 是控机上的：Team 里的都要写全（`~/…` 或者 `/…`，`team_problem`；`--from-here` 把家目录里的写成 `~/…`，各台设备照自己的家目录）。
  Swipt 的令牌不在里面，留在控机上：Device Hub 的令牌管得着每一台手机。设备名写成带着令牌的网址不收（`device_problem`）。
- **SSH 私钥本身**在配置里（4.1.19 起，`Creds`，`login/ios_ssh.rs`；以前只写它在各台设备上的路径，新设备上没有就连不了）：管理员写这台机器上的私钥文件，存进去的是内容，拿到账号的设备直接用（ios-login.md「经 SSH 连控机」）。
  - 拿到它的设备都能登录控机，不只是操控手机；移除一台设备收不回来。所以换上一把新的要管理员同意（同意项 `team_ios_key`，范围是 `编号:指纹`；辅助程序看 `ok=指纹` 对不对得上，没同意时退出码 3、什么都不存），`cca team revoke` 问的时候也说一句（`plan` 的第五栏是那台 Mac），导出时提醒文件里有它。
    最好专门生成一把，公钥放进控机的 `~/.ssh/authorized_keys`；要收回：在那里去掉公钥，换一把。跟着 `ssh` 走：拿到这个 Team 的账号的每一台都有（和怎么连的别的几项一样），不按有没有指定手机分。
  - **控机的主机密钥**（`known_hosts`）照管理员这台机器的 known_hosts 一起放进去（`known_key`，经 `ssh-keygen -F`；`repin`：写了地址、换了私钥、`--from-here` 时找，换了一台又没找到的去掉），设备连它时只认这一把，第一次连以前也记进自己的 known_hosts（那里没记过它的才记）。管理员没连过那台 Mac 的没有这一项，说一声；各台设备第一次连上时各自记下。
  - 配置里另用一个键 `private_key`，不写在 `ssh_key` 里：4.1.13～4.1.18 见到超过 2048 字节的 `ssh_key` 会整份配置都不收，不认得的键跳过。给界面的、说的话里只有指纹。
- **设备解析程序放在哪**，管理员定（`resolver_over_ssh`，4.2.2 起）：放在控机上只要一份，成员的机器上什么都不用装、不用同意，各台设备经 SSH 用它（ios-login.md「程序在那台 Mac 上」）；不写就是各台设备上各自一份（下一条）。
  要写着 `ssh` 和 `resolver` 才收（`over_ssh_problem`），去掉 `resolver` 时跟着去掉，`--from-here` 总是不写（这台机器上配的程序就在这台机器上）。单独一个键、不写进 `resolver` 里：不认得它的旧版本照旧当成各台设备上的，要那里的人同意才运行。
- 在各台设备上的，它是在成员的机器上运行的程序，路径由管理员定，所以 Team 说了不算：每台设备上的人同意过**这个路径**才运行（`cca ios import`，或者登录、测试时当场问：同意项 `ios_import`），记在那台设备的
  `config.json` 的 `ios.teams`：`{Team 的编号: {"resolver": 路径}}`。换了路径、换了 Team 都再问一次；拿 shell、解释器当它（`/bin/sh`、`env`……）不收。没同意、那台设备上没有它时，不能当 Team 没写它：它是来给手机对好代理和定位的，
  不经它就登录出口会不对，所以照平常的方式登录（ios-login.md「用 Team 的设置」）。不再运行：`cca ios forget --team Team`；退出 Team 时也去掉（`left_team`）。
- 命令：`cca team ios Team` 列出来；`cca team ios Team 账号 [设备名 | off]`（账号写邮箱或者 `工具:邮箱`；不写设备名就问 `team.ios_device`）；怎么连：`--from-here` 整份照这台机器上配的（`cca ios setup` 的，连同 `auto`；没配过的不收），
  `--host` 一页问完（`team.ios_host`，和 `cca ios setup` 同一个表单，`ios_host_ask`；私钥那一格预填现在这把的指纹，没动就不送过去；地址、设备解析程序都写了的接着问它在哪台机器上：`team.ios_resolver`，`team_ios_where`），`--ssh`、`--ssh-key`（这台机器上的私钥文件）、`--swipt-config`、`--resolver`、`--resolver-over-ssh on|off`、`--hub-port`、`--hub-token-file`、`--auto on|off` 只改写了的那几项（空的是去掉）。
  `py team-ios` 的参数、stdout、原因码（`ios_device`、`ios_host`……）见它的说明。除了换上新的私钥，管理员这边不问同意：不放宽 cca 认哪些网站、邮件，手机也是管理员自己的。结果都是 `team_ios`。
- 配置：`build_doc` 的设备名只带这台设备拿到了、又指定了的账号的；怎么连的几项，拿到了账号的设备都带（没指定手机的账号由设备解析程序找）。一样都没写时没有这一项（不用它的 Team 的配置和以前逐字节一样）；
  `cca team map … -` 去掉账号时设备名一起去掉（`doc_ios` 只认配置里还有的账号）。
- 设备上：`team_phone(工具, 邮箱)` 照 `policy_sources` 找给这个账号的 Team。先后、怎么连、照名字找手机见 ios-login.md「用哪台手机」「用 Team 的设置」：这台机器上自己绑定的、`cca ios setup` 配过的照自己的。
  连不上那台 Mac 的（Linux 上的成员、在外面）照平常的方式登录，说一声为什么；不想用的 `cca ios auto off --account 账号`。
- 每台设备要自己备的：Team 写了设备解析程序、没说它在控机上的，把它放在那个路径（它要用的东西也是：cca 只把地址、私钥文件告诉它）；Team 没给私钥的，连得上那台 Mac 的 SSH 密钥（写了路径的放在那里；不写就用系统默认的，或者写进 `~/.ssh/config`）。指纹不用自己收：cca 第一次连上时记下。
- 导出的文件：账号那一行的 `ios_device`（按邮箱记，和 `mail_forwarders` 一样写一处），最外层的 `ios_login`（怎么连的几项）；只用到 `ssh`、`config_home` 的是 version 5，用到别的几项的是 6，带着私钥本身、`known_hosts` 的是 9，带着 `resolver_over_ssh` 的是 10（旧版本的 cca 导不进去，不会悄悄丢着几项导）。
  文件里私钥就写在 `ssh_key`（`-----BEGIN OPENSSH PRIVATE KEY-----` 那一整段，直接换着行贴进引号里、贴成一行都认；`/…`、`~/…` 开头的照旧是各台设备上的路径），`known_hosts` 写 `ssh-ed25519 AAAA…`（known_hosts 里那一整行、`.pub` 的内容也认），要和 `ssh` 一起写。
  `check` 一个账号一行，怎么连变了另有一行（私钥、主机密钥是指纹）；指定了手机、没写接在哪的带一行 `! ` 提醒，写了、换了设备解析程序、换了它在哪台机器上的也带一行（各台设备上同意过才用，或者要在控机上放好），换上新的私钥、没写主机密钥的也各带一行。没用它的 Team 导出的还是以前的 version。
- 旧版本：4.2.1 和以前的不认得 `resolver_over_ssh`，照旧当成各台设备上的程序，那里没有的照平常的方式登录：成员先更新再用。4.1.18 和以前的不认配置里的私钥、主机密钥：照那台设备自己的钥匙连（以前写着路径的，换成私钥本身以后，还没更新的设备上那条路径也没有了：先都更新再换）。更早的 cca 不认得 `ios_login`（那里照自己配的），4.1.11、4.1.12 只认设备名、`ssh`、`config_home`：没指定手机、靠设备解析程序找的账号在那里照平常的方式登录，指定了手机的不经设备解析程序直接连
  （代理、定位照手机现在的样子）。以前的 cca 当管理员发布配置时会丢掉不认得的几项，几位管理员要一起更新。
- 没经设备解析程序时，手机的代理、定位照它现在的样子，也不知道别的任务是不是正用着这台手机：要对好出口的，写上设备解析程序（Team 里写，或者在登录的那台 Mac 上配 `cca ios setup --resolver`）。

## 测试

- `tests/presence.rs` 里 Team 的服务器那几条（`flow`、`records_lost`、`cli`、`behind_proxy`；回归的 unit 一节收整个模块的结果）：真的服务器进程、真的 `ssh-keygen` 签名，客户端是照文档独立实现的
  `tests/kit/spec.rs`；签请求的辅助函数是 `tests/kit/fleet.rs` 的 `SignedCalls`。
  - `flow`：`/v1/health`；管理员的 op 只认根密钥（设备的密钥、冒用根公钥指纹的别的密钥、改过的请求）；根密钥登记、加入不了；登记、
    邀请（令牌和那串随机数不落在服务器上）、加入（没有这个邀请 / 签名不对一样的 403，用过了、同一个编号再发前一个作废、直接登记了邀请作废）；
    配置（只取得到自己的、签名照根公钥验、认证带着设备和序号、补齐到 1024、序号往回走的不存、设备手里的比存着的新也照给、还没加入的先存着）；
    名单（`seq`、`have`）；API key、折合金额照旧；请求的大小（`team_put` 1 MB，别的 64 KB）；
    移除、退出（配置、上报的记录和传过的折合金额跟着删）；换了密钥的设备重新登记；重启接着用、换了根公钥从头开始。
  - `records_lost`：状态文件丢了（根公钥照旧）以后 `gen` 变了，用过的邀请加不回来，管理员照留着的公钥登记回去、同一个序号再存一次配置。
  - 服务端自己的单元测试（`cli/src/server/store/tests.rs`，时间自己给、不用真的等）：过期、清理（邀请清掉时给它存的配置跟着删、只剩配置的编号也移除得掉）、邀请 / 配置 / 设备数的上限、
    手改坏了的状态文件、别的模式留下的状态文件。
  - `cli`：启动参数（根公钥从 `--team-root` 或者 `CCA_TEAM_ROOT` 来、只写后面那一段也认；托管的预设 `CCA_HUB_HOSTED=1` 下给了根公钥就是 Team 的服务器，
    没有 `/data` 不启动）。`behind_proxy`：只说 HTTP、不用证书，按 `X-Forwarded-For` 的最后一项限流，同一个 IP 的连接数不限。
  - 形状不对的请求（`parse_enroll`、`parse_team_docs`）在服务端自己的单元测试里（`cli/src/server/wire.rs` 的 `checks_match_python`、`limits_at_the_boundaries`）；`admin()` 遇到 429 等一会儿再试。
- `cargo test team`（`cmd/team/doc.rs`、`core/team.rs`）：编号、邀请链接、从 `k` 派生的令牌 / 设备编号 / 密钥、签的那一段字节、解独立实现的那一份
  封的密文（`cli/tests/vectors/team_doc_ct.json`：固定 nonce 封的，固定的数据；`tests/kit/spec/vectors.rs` 的 `the_helpers_team_doc_vector` 拿 `kit::spec` 再封一遍核对），都和独立实现的那一份逐字节对得上；配置明文的检查。
- `tests/team.rs`（回归的 unit 一节）：辅助程序对着真的 `--mode team` 服务器，各台设备各一个临时 HOME（`tests/kit/fleet.rs` 的 `Device`）。
  - `admin_local`：建 Team 只在本机、文件的权限、`k` 不落盘（照主密钥算得出来）、没接上服务器时导入和 `map` 只改本机、接不上的各种原因。
  - `lifecycle`：接上、导入、邀请（那串随机数和令牌不在管理员这台的任何文件、请求、curl 的命令行里，也不在服务器上）、加入（没成什么都不留、
    用过的邀请、已经在里面）、成员用不了管理员的命令、**独立实现的那一份拿邀请加入并解开辅助程序封的配置**、名单、改授权 / `map` 以后设备同步到新的一版、
    没变的不重新发布、移除（设备知道被移除了、拿新的邀请再加入；管理员那边不再记它、`team-devices` 不列）、退出（管理员那边不再记它，
    3.6.5 及以前留下的 `revoked` / `left` 对一遍时删掉；管理员的 plan 带着去哪卸载）。`rename` 里改自己退出了的设备是 `no_device`。
  - `delete_plan`：删除 Team 时去哪卸载（没部署过的没有；记下的照它，装好了没接上、再手动接上的也是；记下的私钥文件在才给那一栏；换到别的地址照部署的默认猜，空栏照样占一栏）、
    `team-undeploy` 只收 SSH 的几项和 `--dir`、`apply --server-gone` 不再告诉服务器。`ca_mode` 里照证书机构验的不猜。
  - `spec_admin`：**管理员由独立实现的那一份扮演**：它封的、签的辅助程序解得开；不是根密钥签的、别的设备的那一份、内容不对的、比手里旧的都不要；
    配置里说服务器搬了跟着换，新的那台上没有这台设备是 `lost`。
  - `records_lost_and_move`：服务器的状态文件丢了以后管理员登记回去、重新发布（没用掉的邀请跟着没了）；换一台服务器，设备从原来那台上知道新的地址，
    没用掉的邀请在原来那台上撤回了；原来那台连不上时说一声。
  - `co_admins`（3.6.15 起）：授予（成员、建 Team 的那台自己、不是管理员的不行；名单是根密钥签的、照文档的样子；共用的设置照文档解得开、服务器上没有主密钥和管理员的密钥的明文；
    只有管理员那一份带着密钥）、别的管理员同步以后拿到身份、服务器照名单认它（换名单只认根密钥；纪元不比存着的大、不是根密钥签的、照着改的不是存着的那一版都不收）、
    它看名单 / 设备的角色 / 改授权（它签的配置带着 `by`，成员照名单验过）、只有建 Team 的设备能做的是 `owner`、管理员的设备先收回才能移除、建 Team 的设备看得到它改的；
    不在名单里的密钥签的不认；收回（换了一把管理员的密钥，旧的解不开新存的；它同步以后不是管理员了、服务器不认它；成员记下 `floor`）；服务器换回旧的名单配一份被收回的管理员签的配置，成员不认。
  - `server_lies`：服务器把一台设备的公钥换了（停下来改它的状态文件）——记下的不照它改、名单里说一声；它那边的配置没了——重新发布；它乱说序号
    （假 curl 照 `~/reply/team_put` 回话：比记着的小、大得离谱、不是数）——不信、记着的序号不动；说得过去的只追一次；回话里没提到的设备不当成不在了。
  - 别的：没带认证码加入的设备（独立实现的那一头不带 `proof`）公钥不记、`problem` 说一声；index.json 没了也列得出来；team.json 坏了、管理员的密钥还在时
    拿这个 Team 的邀请来加入不删东西。
- regress 11b3d：`cca team` 的命令行一层。这台 Mac 先当管理员（成员由 `tm_spec`——照文档独立实现的那一头——扮演）：`new` 说下一步、还没接上时发不了邀请、
  `attach` 指纹对不上、`import`、`invite`（Claude Code 里不给；链接只一行打到 stdout，那串随机数不在 curl / env 的命令行里、不落盘）、`devices`、`grant`、
  `map`、`publish`、`node`（列出、粘贴链接加、复制、有账号在用的去不掉、`test` 撞了 IP 是 3 / 不通是 1 / 全都不通是 2、去掉；那一头的序号不动；
  `install` 没有的节点不行、指定和不再指定各发布一版，`tm_spec doc` 验签、解开看那一头的 `install_node` 和带的节点）、
  `revoke` 的同意事件和同意之后、管理员 `leave` 的同意事件（`team_delete`）；再当成员（管理员由 `tm_spec` 扮演）：链接少一截、加入
  （`team_joined`）、两个 Team 照先后列出、成员用不了 `team node`、`sync` 同步到新的一版并跟着改名、
  被移除以后 `sync` 说出来、`leave` 的同意事件和同意之后；换了版本以后的第一条命令（`update_after`：版本没换、全新安装的不提前；
  在 Team 里的马上同步到管理员刚发布的一版）。这一节结束时停掉两台服务器、删掉 `~/.cca/teams`。
  `team node test` 的假内核：假 mihomo 看到入站 `cca-test-1` 就把状态放在 `$T/core_test`（`cca-test core-load` 另记 `listeners/<端口>`：入站名和节点），
  假 nc 认它的端口；假 curl 经它时照 `$T/trace/<节点>/<网站>` 回话（默认服务那边 `203.0.113.<100+序号>`、www.cloudflare.com
  `198.51.100.250`），`$T/trace_down/<节点>` 时连不上；直连节点服务器的端口看 `$T/tcp_open`（「主机 端口」一行一个）。
- 节点（`tests/team.rs` 的 `nodes`）：列出来不带密码、`accounts`；加（重名、不是对象、过不了 `fill_problems` 的不要）、复制（整份、
  模板不变）、去掉（账号、`dialer-proxy`、`install_node` 用着的不行）；没人用的节点不改成员设备的配置，`map` 到它以后才发出去（连同安装用的节点）；
  `install`（没有的节点、空的、成员设备不行；换了每台设备的配置带着新的、原来的不再带，没变不发布，`-` 不再指定）；
  `testconfig` 的入站、带上的节点、权限、要测的网站、不写节点是全部；`verdict` 的几种结果和 `--json`；没接上服务器的 Team 只改本机。
  `cargo test nodes`：`judge` 的各种情况。
- 导出、导入、修改配置（`tests/team.rs` 的 `config_file`）：导出的文件 600、各工具都列出来、账号带着别名（换上以后再导出：照位置编的不写），已经有了不覆盖、成员不能导出；原样的没有改动；
  改过的那份 `check` 说的几行（加、去掉、换节点、改别名、锁定）、不改，`--sha` 对不上不换，换了以后 admin.json、发布了两台、成员同步到的那一版；
  写错了的几种都是 `file`、说哪一处（3.9.5 及以前还有照位置编的别名和写了的撞了：3.9.6 起写了默认编的样子的照位置重编，撞不上）；`--edit` 的那一份在 Team 的目录里（600），`--base` 对不上时提醒；`testconfig` 带着全部的节点定义。
  `cargo test config`（`config.rs` 的单元测试）：规整（邮箱、节点的空格）、查出的每一种问题、`candidate` 的先后和别名（照文件的先后、没写的照位置编、写了的照它、`alias_n` 去掉）、`aliases_by_position`（导出时照位置编的不写、
  原样导回去没有改动、插进一个后面的跟着挪、写了默认编的样子的照位置算、不撞）、
  `changes` 的每一种说法和提醒、和自己比没有改动。regress 11b3d：导出（600、提醒、事件）、不覆盖 / `--force`、一样的不问、App 里的同意事件
  （`detail` 逐行）和带着 `CCA_GRANT` 重跑、终端里先列出来、去掉账号时直接回车是不换、内核认不出的节点（`$T/core/reject_text`）不问不换、
  `cca team edit`（假的编辑器：先写坏再改好、没改、提问会话里交给终端），测完换回导出的那一份（下面的用例照原来的别名号）。
- 转发中转（3.7.11 起）：`tests/team.rs` 的 `mail_forwarders`（不合格的写法、规整、变宽要同意、同意的不是这一份不改、发给拿到账号的设备（3.8.1 起只拿到 Codex 账号的也算）、
  设备上说一次（App 起的、只读的不说也不记）、登记不了（退出码 3）、窄了不问、一样的不发布、建 Team 的那台照它但不说、导出导入、去掉以后说「不再信任」、
  超了上限是 `domain`、配置文件读不出来时本机登记的也不算（`mail-status`））、`account_forwarders`（3.8.0 起：写错的账号是 `no_account` / `usage`、
  看的几行、`check` 的八行和摘要、要同意、只发给拿到这个账号的设备、设备上合起来认、说一声、导出导入、`mail-status` 那一行、`team map … -` 一起去掉、旧版本留下的不算也不带回来）、
  `config_file`（`check` 多了两行）；
  `cargo test`：`team_forwarder_lists`（`cmd/mail.rs`：查、规整、太长、变宽、配置里读，`FwdSet` 的合起来、各比各的、问的那句、摘要）、`doc_shape`（样子，连同
  `account_forwarders`）、`mail_forwarders_in_the_file`（`config.rs`，最多 64 个）、`account_forwarders_in_the_file`、
  `judge.rs` 里几个中转中哪一个对上；regress 3b3（`tm_fake` 写一个给了 alice 的 Team：没写名单时登记过的也不算数、`_gui state` 的 `team_forwarders`、
  登记不了是 `mail_team`、写了名单照它认、`mail status`、只说一次、`off` 清掉以前登记的、去掉以后说「不再信任」，单独给 alice 的：照它认、`domains`
  是合起来的、说一声、去掉）、11b3d（`cca team forwarder`：没设、公共邮箱是 `team_domain`、同意事件的范围和默认、带着同意存上、只发布给 dan-air、
  一样的不改、导入时先 `team_config` 再 `team_forwarders`、`off`；单独给 alice 的：同意事件的范围和问的、存上、看的、没有这个账号是 `team_no_account`、`off`）。
- 收登录邮件的 Gmail（3.8.0 起）：`tests/team.rs` 的 `account_gmail`（假 Gmail `kit::mailfake`，经它的假代理：管理员这台的 `mail.proxy`；写错的账号是
  `no_account` / `usage`、样子不对的不联网、Gmail 不认是 `mail_auth`、日志里没有密码、存上只发给拿到这个账号的设备、一样的不发布、`team devices --json` 只有地址、
  设备上照它（`mail-team` 退出码 3、`mail-status` 那一行，只在 macOS 上）、`off`、导出导入（`inbox_app_passwords` 一个收件邮箱写一次、账号里的 `verify_inbox`，
  用自己的邮箱收的不写；不核对、`check` 的那几行、去掉空格；原样导回去没有改动）、`team map … -` 一起去掉、旧版本留下的不算也不带回来、
  共用一个 Gmail 的别的账号一起换成新的密码（stdout 第三行））；`cargo test`：`team_gmail_entries`（`cmd/mail.rs`：读配置、跳过不合格的、Debug 里没有密码）、`doc_shape`（连同
  `account_gmail`）、`account_gmail_in_the_file`（`config.rs`：version 1 的写法，几行写得一样的算一份、一个收件邮箱两个密码不导）、
  `inboxes_in_the_file`、`inbox_names_of_another_version`（以前的名字照样认、写混了的说改成什么；导出的样子、一个收件邮箱一个密码、导回去、用自己的邮箱收、`false`、写错的每一种）；regress 3b3（`tm_fake` 写一个给了 alice Gmail 的 Team：这台设备单独配的不算数、`_gui mail-list`
  连的是 Team 给的、`_gui state` 的 `team_gmail`、`mail status`、`mail setup --account` 是 `mail_team`、`mail forget --account` 清掉本机的、去掉以后改回本机的）、
  11b3d（`cca team mail`：没设、终端里 Gmail 不认重问密码、存上只发给 dan-air、密码不进命令行和环境变量、列出、`off`、App 里的 `team.mail` 一页（带着原因重问）、
  没有这个账号是 `team_no_account`；默认的：没有时改用默认的是 `team_mail_default`、终端里和 App 里设、说清楚共用的后果、谁跟着它、`off`、改用默认的、`--default off`）；默认的那个另有
  `tests/team.rs` 的 `default_gmail`（谁拿到、只给变了的设备发、加账号、换密码、`off`、改用默认的、导出导入，以前的名字也认）、`cargo test` 的 `team_mail_with_a_default`（`cmd/mail.rs`）、
  `a_default_inbox_in_the_file`、`every_way_to_set_inboxes_goes_there_and_back`（`config.rs`：各种组合导出再导回来都一样，变了几项和 `check` 说的对得上）；App 的契约测试（`TeamTests`、`MailTests`：解码、命令、「不再给」、提问会话做完了再问一次）。
- 登录密码（3.8.9 起）：`tests/team.rs` 的 `login_passwords`（同一个邮箱的两种账号、没设时列出空的、`unsupported` / `no_account` / `ambiguous` / `usage` /
  `not_admin`、只写账号时那一行、不合格的密码、存上只发给拿到这个账号的设备、一样的不发布、`py login-fill` 照假的页面填好提交、接住授权码放进剪贴板、
  页面上不是这个账号不填、没允许辅助功能、别的工具的登录网址、`off`、导出导入（version 3、`check` 的两行）、`team map … -` 一起去掉、旧版本留下的不算也
  不带回来）；`cargo test`：`password.rs`（`pw_ok`、`pw_names`、`put_passwords`）、`doc_shape`（连同 `login_passwords`）、`login_passwords_in_the_file`
  （`config.rs`）、`fill.rs`（`decides_only_on_the_right_page`、`catches_the_agy_code`、`fills_once_and_catches_the_code`：假的页面；`values_that_are_not_there`：真的辅助功能）；regress 10f（`cca codex login`：
  假的辅助功能填好提交、假 app-server 等 `SUBMIT`（`$T/fill_wait`）、没允许辅助功能照常登录）、10f2（`cca agy login`：邮箱页已经照 login_hint 填好只回车、填好密码（过两眼才看得到字数），接住授权码不用贴（fd 3
  是一直开着、没有内容的管道：`hold_tty`）；`cca agy login-page`：接住、放进剪贴板；没允许辅助功能照旧抄）、11b3d（`cca team password`：没设、终端里两遍
  不一样重问、存上只发给 dan-air、密码不进命令行和环境变量、App 里的 `team.password` 一页（带着原因重问）、Claude 账号是 `team_unsupported`、没有这个账号是
  `team_no_account`、列出、`off`；设着时的 `team devices --json` 进 `$T/guifx4`）；App 的契约测试（`TeamTests`：解码、命令、「不再给」、提问会话做完了再问一次；
  `Generic`：`login_passwords` 只有邮箱）。
- iOS 登录（4.1.11 起）：`tests/team.rs` 的 `phones`（列出、指定、`off`、`host` 的几项、每种原因码、只发给拿到账号的设备、同一个邮箱的几种账号共用、导出导入（version 5、`check` 的几行）、
  `team map … -` 一起去掉、设备上的 `ios-ready`：照 Team 说的那台 Mac 找到手机、写错了名字、连不上、`auto off`）、`phone_settings`（`here`、设备解析程序同意以前不运行、`ios-import` 的几行和范围、换了路径再问、自己配的盖过它、不见了、`auto`）、`phone_program_there`（设备解析程序在控机上的：假的 ssh 真的跑那段 perl，那里没有它、告诉它什么、收尾、对不上手机、自己配了控机或者程序的、改回来、version 10）；
  `cargo test`：`team/admin/ios.rs`、`login/ios_host.rs`、`login/ios_import.rs`、`config.rs`（version 5、6 的写法、写错的每一种）、`doc_shape`；
  regress 11b3d（`cca team ios`：终端里和 App 里的提问、原因码、真实的 `team devices --json` 进 `$T/guifx4`）、10f2.ios 的 6)、6a)（什么都没配的设备照 Team 说的登录、`_gui state` 的 `source`、自己绑定了的盖住它、连不上时写没写 `--ios` 的两种；`cca ios import`、登录和测试时当场问要不要运行 Team 的设备解析程序，它在控机上的不问、经 SSH 用它，ios-login.md「测试」）；
  App 的契约测试（`TeamTests`：解码、命令、「不再指定」、提问会话做完了再问一次）。
- 账号表照配置改（`tests/team.rs` 的 `accounts_follow`）：加入以后 alice 的节点照 Team 的（说「按「测试组」的配置固定」）、补上别名，本来就有的
  账号只改节点、不记成 Team 加的（记进 `team_given`）；管理员多给一个账号加进来（记进 `team_added`），不再给了收起来（`parked`），再给回来照原来的键；
  不再给本来就有的那个，账号留着、说一声（只说一次，记进 `team_dropped`），Team 给的排在一起（它挪到后面）；被移除以后 Team 加的收起来、本来就有的
  一样说一声。`dropped_accounts`：说一声、`team-dropped` 列出来（照账号表的先后）、`pick`（照先后、写了两遍的只算一个、什么都不改）、`_gui state` 的
  `team_dropped`、写法不对（`usage`）和不是还没定的（`no_account`）什么都不改、保留（`kept`，不再问）、`park`（开着命令行会话的 `busy`，会话结束以后
  下一条命令收；再给回来照原来的键加回来）、
  3.9.5 及以前的状态（成员设备上 `team_alias` 记着的问，自己起的、恰好像「测试组-N」的不问；管理员这台上它自己的 Team 照位置编的问）。
  删除走 bash，在 regress 10g「Team 不再给这台设备本来就有的账号」那一段：不能交互时 `team dropped delete all` 只记一条 consent（`dropped_delete`，
  范围是三个账号目录名用 `+` 连起来，默认不删）、什么都不删；同意的范围对不上（只同意了一个）照样不删；带着同意删一个（账号目录、账号表、记录都没了）；
  终端里逐个选择：删除再确认一次（答 y 才删）、保留的记上 `kept`。
  `team_order`：Team 给的照 Team 的先后排成一块、放在原来第一个 Team 给的账号的位置、自己的不动，`team_order`、`order_base` 记下来，排过了不再排，
  自己调的先后（`reorder`）留着，Team 调了先后（照文件换掉配置）再排一次、默认的别名跟着换号、说一声，端口不变。
  regress 11b3d：管理员自己这台 `grant … none`（导入的账号不进这台 Mac 的账号表），成员加入以后 alice 的节点由 Team 定、说一声；这一节结束时
  账号表和配置照开头的还原。`cmd/hub.rs` 的单元测试 `route_table`：账号走哪一类服务器看是谁定的。
- 别名（`tests/team.rs` 的 `aliases`、`alias_per_tool`、`alias_migrate`）：各工具各自照账号在这个工具里排第几编「Team 的名字-N」（起了别名的占着它那一位）、
  同一个邮箱在两个工具里各有各的号（成员设备上各工具的账号表各用各的）、加的接在后面、去掉一个后面的往前挪、`alias_n` 不再记（以前的去掉）、
  3.5.3-beta.5 的 Team 发布时照各工具重新编、成员设备上没有记录的旧编号跟着换、几个账号对调别名一次换好、`team-name` 改名字（默认编的跟着换成新名字的，
  成员设备跟着换）；两个 Team 默认编的不撞（各带各的名字），Team 给的别名和成员设备上的撞了时叫「Team 的名字-别名」；3.7.10 及以前的 `team-N`、照计数编的
  「测试组-N」（管理员写的也算）管理页上已经是照位置编好的样子、发布时存下来、再发布不变、成员设备上没有记录的 `team-N` 跟着换，`team-alias` 写默认编的
  样子只收它照位置编的那个号（`team-7`、`team-1`、`测试组-7` 都说「排第 1 个，默认就叫「测试组-1」」）；`team-alias` 的原因码（不合规、重名、没有这个账号、
  不是管理员）；改了以后成员设备上照 Team 给的用着的（连同撞了以后换成的）跟着改、自己改过的不跟；管理员这台设备也一样（3.9.6 起）：只有邮箱的补上、
  照计数编的「测试组-N」换成照位置编的、自己起的不动；以前的 Team 发布时补上编号。
  `alias_shift`：照文件在前面插进一个账号，成员设备上新加的直接用 Team 给的别名、只说一句添加了，原来的挨个挪一位；被这台设备自己的账号占着的用
  「Team 的名字-别名」（说为什么：「（「…」已经是 … 的别名）」），那个账号删掉以后换回 Team 给的（锁定了别名也一样）。
  `alias_stale`：Team 起的别名、Team 不再给这个账号了（这台设备本来就有的）：没人要就留着，不说；Team 把它给了新加的账号，让出来、改回只写邮箱，新加的
  直接用它（不是「测试组-测试组-2」）；给了自己起了别名的账号（不跟）时不动，恢复默认别名时让出来（`plan`、`all` 里单独一行 `-`；一个账号的 `apply` 也一样）。
  `alias_priority`：两个 Team 给了同一个别名（各给各的账号）：先加入的那个 Team 给的用它，和哪个账号先来、现在谁用着无关，后加入的叫「Team 的名字-别名」、
  说为什么；先加入的不再要它了，换回去。
  单元测试 `core/policy.rs` 的 `names_by_rule`（插进一个、对调、自己起的占着、换回去、两个 Team 给了同一个、让出来、照旧的占着、太长、API 账号占着）、
  `names_hold_up`（随机几千张表，退一步和不退一步各分一次：别名不重、不动的照旧、只让给要它的、用不上的是被不动的、照旧的或者先挑的用着、再分一遍不变）。
  单元测试：`core/policy.rs` 的 `team_default_names`（带前导 0 的 `team-007`、`team-0` 不算以前默认编的）、`admin.rs` 的 `rename_keeps_flat_aliases`
  （3.5.3-beta.5 及以前只有按邮箱的 `aliases` 的 Team 先改名：不补出空的 `tool_aliases`，管理员起的别名留着）。
  `core/policy.rs` 的单元测试 `alias_fallback_names`、`team_default_names`：「Team 的名字-N」怎么拼、截短、拼不出来的时候，反过来怎么认；
  `cmd/team/admin/config.rs` 的 `default_aliases_by_position`：默认编的样子（以前的 `team-N` 也是）照位置编、起过的占着自己的位置、再算不变、改名字。
- 恢复默认别名（`tests/team.rs` 的 `alias_reset`）：一台设备先后加入两个 Team（后一个是另一个管理员建的），`choices` 的样子、选了后加入的那个以后只跟它、
  自己改了不再跟、再改回来；后加入的锁定了只在选了它时算数、先加入的锁定了只能是它（选别的退出码 4，记着的 `tid` 去掉）；没给、给的别名和别的账号撞了、
  没这个 Team，Team 写名字、编号的开头；`teams`、`plan`、`all`（撞了的这次不改、本来就是的也记下 `tid`）；管理员这台选了自己的 Team 以后跟着它改、
  自己改了不跟；`_gui state` 的 `team_aliases`。`core/policy.rs` 的单元测试 `alias_picks`（用哪个、算不算选过的）。regress 10g（`tm_fake` 带上编号写两个
  Team）：App 里选 Team 的一页（选项、默认、说明）、终端里的编号列表、启动器跟着改名、Codex 的、没有这个 Team、没给别名、多写了参数；`team reset-aliases`
  的两页、答否、终端里、本来就是的不问、撞了的这次不改（`fail` 在 `result` 前面）、别名是 Team 起的、现在没有 Team 给它别名的账号让出来（单子里的
  「让出别名的」、做完说让了几个）、不能交互时的 `consent alias_reset`（范围不对再要、对了才改）、
  `--hub`（别的 Team 的服务器是 `alias_no_team`、不是编号的是用法错）、`_gui state` 的 `team_aliases`。`alias_reset` 另查单子的编号（同样的单子同一个，换了优先的、
  `--hub` 就变）和 `--hub` 只算这台服务器的。手机上的见 launch.md「远程管理」的「测试」。App 的契约测试（`TeamTests` 的
  `aliasResetTests`）：解码、命令、按钮的字、一个 Team 时直接改并跟到新的键、几个时提问会话做完了跟过去、全部一起改、失败页、旧版 cca 不给。
- 同步经 Team 的服务器（`tests/team.rs` 的 `pipelines`）：Team 给的账号记下 API key、同步折合金额、看设备，请求都是这台设备在 Team 里的
  密钥签的、账号摘要是照 Team 的盐算的；服务器上存的密文照文档（`kit::spec`）拿 Team 的盐解得开；别的服务器的状态文件没有；被移除以后
  不再发请求，留下的状态文件删掉了。
- 上报进程（`agent`，起真的 `presence-agent`）：没有会话开着时一次都不报、自己退出；开着时拿 Team 的密钥报；进程开着时加入第二个 Team
  （另一台服务器）接着就有一路，各报各的账号；被第一个 Team 的管理员移除以后那一路停了（再开会话也不报），另一路照旧。假 ps 的进程表里
  一行都没有时上报进程当成没问到（真的 ps 不会这样）：这条测试先放一个不相干的进程。
- 回归 11b3d：`_gui state` 里 Team 给的账号 `hub` 是 `team`、`team` 是编号，`config.hubs` 里有那个 Team，别的账号没有 `team`。
- 导入、新建时放进账号（`tests/team.rs`）：`import_mine`：只加自己的官方账号。`new_with_accounts`：新建时能放的（自己加的、这台设备当管理员的
  Team 里的；成员的 Team、第三方 API 账号的不能）、写错了什么都不建、照账号表的先后放、别名带进去（默认样子的另编）、节点的定义连同 dialer 带过来、
  发布出去、`all`。
- 3.6.0 去掉映射以后（回归）：`cca policy …` 只说一句、退出码不是 0，`cca _policy-fetch` 什么都不做；升级上来的沙箱里留着 `~/.cca/policy/`、
  没有前缀的同步状态、`teams/adopt.*`、config.json 的三个开关时，第一条命令清掉它们（Team 的状态文件不动），只有共享开着、又不在 Team 里时
  说那一句；`_gui state` 的 `config.policy` 是那个常量、`can.policy_lock` 是 false；一键安装带着 `CCA_POLICY_REPO` 只提醒。
- 界面（`macos/Tests/ContractTests/TeamTests.swift`，手写的夹具 `hello.json`、`state.json`、`team_devices.json`）：解码（旧版 cca 没有
  这些字段、不认识的角色 / 状态）、筛选（三处用的列表、记进设置、Team 不在了当全部、旧版 cca 不筛）、展开时才问设备、邀请只经
  `copySecret`、改授权和节点发的命令。通用检查（`Generic.swift`）：`config.teams` 和账号的 `team` 对得上、Team 的服务器照编号算、
  `team_devices` / `team_list` 两种文档。回归 11b3d 把真实的 hello、带 Team 的 state、`team ls --json`、`team devices --json` 存进
  `$T/guifx4` 交给 `macos/test.sh` 解码。
- 部署（`tests/hub_deploy.rs`：每个用例生成一份安装脚本，在 `tests/kit/hubbox.rs` 的假服务器上运行；回归的 unit 一节收它的结果，`tests/linux.sh` 在各个发行版的
  容器里也跑——那个发行版的 sh、openssl、gzip；安装脚本带着的服务端程序在那里就是那台机器的辅助程序，真的 Linux 程序经安装脚本解出来、
  运行只有那里测得到）。用例给安装脚本带的服务端程序是这台机器的辅助程序（`cores()`：`CCA_HUB_CORE_X86_64`、`CCA_HUB_CORE_AARCH64` 都指着它；
  假服务器的 `uname -m` 是这台机器的，挑到哪一份都是它）。假服务器 `Box`：临时目录当根（安装脚本的 `CCA_HUB_ROOT`，只给测试用），`bin/` 里 `id`、
  `useradd`、`userdel`、`chown`、`ip`、`journalctl`、`sudo` 是假的（`ufw`、`ss` 要的用例另放：`Box::fake`），`systemctl`、`docker` 是 `cca-test` 的角色
  `box-systemctl`、`box-docker`（照 unit 的 `ExecStart`、compose.yaml 里各个服务的 `command`、端口和挂载起真的服务端，监听 127.0.0.1；只认安装脚本放上去的
  `app/cca-core`：`team-server` 原样起，别的程序——`python3`……——一律算错；`team-acme` 换成 `cca-test acme-stub`：共用的
  那种照 `--teams` 里登记的地址一个地址一张自签的证书，存在 `--store`、放进各个 Team 的那一份，`store` 里没有、Team 的那一份里有就接着用；以前
  每个 Team 自己的那种照 `--id` 往 `--out` 里写一张；写过的记在 `acme.issued`；假的 `id -g` 说 `useradd` 时记下的组）。假的 docker：`pull` 一律不成、记在 `docker.log`（用例最后查没拉过镜像：`clean`），`import - 名字` 要
  正好是 10240 个 0 字节、记进 `images`，`image inspect`、`image rm` 照它（还有 compose 项目起着时删不掉那个空镜像，和真的一样），`compose up`
  要每个服务的 `image:` 就是 `cca-team-runtime:1`（`RUNTIME`）而且建过，证书助手的 `--ca` 要指着挂进去的 `/app` 里一个在的文件。`bin/python3`
  是假的（记一笔、退出码 127：`clean` 查没人叫过它），`etc/ssl/certs/ca-certificates.crt` 放着一份 CA 证书。`Box::stand_in` 起一个顶替的进程
  （以前的版本的服务正在运行的样子）。`sh` 是 `/bin/dash`（没有时 `/bin/sh`）；每个服务各有各的进程号文件（`server.<服务名>.pid`，以前的 `cca-hub`
  是 `server.pid`）；目录下的几个文件让它出各种状况（`uid`、`sudo_ok`、`ip`、`listening`、`import_fail`、`docker_down`、`no_compose`、`compose_fail`、
  `start_fail`、`start_hang`、`acme_fail`、`ssh_denied`……，见它开头；内容是 `once` 的只管一次：`Box::flag_once`，换回原来的那一次照常），等证书最多 4 秒（`CCA_HUB_CERT_WAIT`），`any_ip` 时内网地址也开网页端
  （`CCA_HUB_ANY_IP`）；`enter` 是假 ssh 的服务器那一头。
  - 在服务器上直接运行安装脚本的十八条：`script_itself`（`sh -n`、带着版本、两种机器的服务端程序解出来和给的一字节不差、校验值写着，没有
    `python3`、`docker pull`；模板不能运行；参数、root 的检查）、
    `systemd`（装好、打出接上它的那一行，内网地址不开网页端、说一声；目录、权限、unit；再运行是更新；换端口再打一次那一行；`--uninstall`）、
    `installer_test_web`（共用的证书助手 `cca-team-acme`：自己的系统用户、只给绑 80 的权限、目录和权限，照登记的地址要来证书、放进这个 Team 的那一份，
    服务端用它、标题带上 `--name`；再运行照旧；`--no-web` 去掉登记、没别的 Team 用了停掉它（证书留着）；80 被占着不开，写了 `--web-port`
    就停下；没要到证书时说放行 80；卸载最后一个 Team 连同证书助手删掉）、`web_two_teams`（两个 Team 共用一个证书助手、同一个地址只要一张、
    各是各的组和标题；卸载一个另一个照旧）、`web_old_helper`（另一个 Team 以前它自己的证书助手占着 80：`acme_old`、写了 `--web-port` 停下；
    更新那个 Team：停掉它自己的，证书、账户搬给共用的、接着用那张，之后另一个也开得了）、`web_skipped`（几种开不了网页端的情况照样装好；不开中转就没有网页端）、`docker`（本机建的空镜像只建一次、compose.yaml 里写的是它、
    用户 10001、项目名是服务名、共用的证书助手是另一个 compose 项目，这个 Team 只读挂它的那一份；改用 systemd 时这个 Team 的容器停掉、证书助手照旧是
    Docker 的；`docker import` 没成改用 systemd，`--docker` 时停下 `image`）、
    `compose`（只有老的 docker-compose、`compose up` 起不来时改用 systemd，`--docker` 时停下、第一次装的 `.env` 不留；Docker 的卸载）、
    `dir`（别人的目录装、卸载都不碰，末尾的 `/` 去掉，同一个 Team 一台只装一个）、`failed_update_rolls_back`（起不来、被打断时 `.env`、
    unit、服务端程序都换回原来的，不留备份，原来的服务又起来了、管理员照样连得上；再运行照旧是更新）、`switch_rolls_back`（systemd → Docker 的
    `compose up`、Docker → systemd 的服务起不来：这一次起的停掉、删掉，原来的 unit / compose.yaml、`.env` 换回去，`certs/`、`data/` chown 回原来的
    用户，原来的服务照原来的方式又起来了）、`needs`（缺东西时停下什么都不动，没有 python3 的服务器照样装成 systemd 的；看得到的公网 IP 照用）、`old_own_server`（`/opt/cca-hub` 只能卸载、不往里装）、
    `teams`（两个 Team 各一个服务、从 18445 起找端口、只写目录再运行是更新、中转的端口能换能关、另一个 Team 的目录不碰、卸载一个另一个照旧）、
    `from_python`（两种方式各一遍：把这一版装好的摆成 3.6.x 的样子——`make_python_era`：`app/` 里是 Python 的程序和 `web/`，unit、compose.yaml
    运行 `python3`，`.env` 记着 python 镜像，本机没有空镜像——再用这一版运行：指纹、端口、数据、网页端的证书、证书机构那里的账户都不变，
    以前的文件删掉、不再记镜像，服务和证书助手都换了进程，管理员和成员照旧同步得了；`rollback-systemd`、`rollback-docker`：换过来没成时 `.env`、
    unit / compose.yaml 换回 Python 的、以前的文件都在，照原来的方式又起了一次——假服务器上起不了 Python 的，说没起来、看哪里的日志——再运行照样换过来）、`core_checks`（别的机器 `deps`、这一份脚本没带这种
    机器的 `install`，都在动手之前；那一段坏了、解出来的程序运行不了是 `install`：装着的程序、`.env`、正在运行的服务都不动，写到一半的不留，
    第一次装的不留 `.env`）、`no_ca_bundle`（服务器上没有 CA 证书：说装 `ca-certificates`、证书助手不起，Team 的服务照样装好；装上再运行就开上）、
    `runtime_image`（两个 Docker 的 Team 用同一个空镜像；卸载一个删不掉、留着，卸载最后一个一起删掉；systemd 方式的卸载不受它影响）。
  - `cca team deploy` 那一半的十条（`team-deploy`：管理员是 `kit::fleet` 的 `Device`，假 ssh 把命令交给假服务器上的 sh，`-G` 说在 127.0.0.1）：`deploy`（经 SSH 装好
    （Docker）、接上，发邀请、别的设备加入、同步到配置；再部署是更新；内网地址不开网页端；托管平台的部署文件：`FROM scratch` 的 Dockerfile 和能运行的 `cca-core`）、`deploy_test_web`（`web_cert ok`、标题和
    manifest 带上 Team 的名字、`--no-web`、`wait`）、`args`（参数不对是 `usage`、不连服务器）、`unreachable_then_again`（接不上时说放行哪个端口，放行后再部署是更新；服务器自己的
    防火墙也说）、`not_root`（免密码的 sudo 能装，要密码时什么都不运行）、`dropped_after_start`（服务起来以后 SSH 断了：服务器上不换回，
    管理员照旧接着原来的，再部署是更新）、`login_check_and_password`（假 ssh `SSH_PW` 只认密码、经 `SSH_ASKPASS` 取，`SSH_SAYS` 照
    `$HUB_SSH_SAYS` 说一句就退出：`ssh_auth`、`ssh_denied`（不带 `BatchMode`）、`--check` 什么都不装、`ssh_keyonly`、密钥太多是 `ssh_auth`，`--batch`
    不带 `accept-new`，`--askpass` 只问一次密码、密码不在命令行和服务器上；只认公钥、主机密钥变了、解析不了、什么都没说各是哪个原因码）、
    `ssh_and_cert`（ssh 连不上、登录不了；服务器上的证书没了重新生成时照新的重新接上）、`undeploy`（删除 Team 时卸载：记下了装到哪、`-i` 记成绝对路径（相对的、`~/` 的）；
    目录里装的是别的 Team 的 `taken`、没装的 `install`，都不动；`--check` 什么都不动；卸好了 stdout 是目录、同一台上别的 Team 照旧）、`recorded_host`（服务器上直接装好、记着地址的 Team，这台设备经内网地址的 ssh 再部署：
    各台设备连的还是服务器上记着的那个地址）。
- 入口（上面「入口」）：服务端的单元测试 `cli/src/server/entry/tests.rs`（那一行、密钥文件、参数、两头对接、上限、`--check`）、`relay/tests.rs` 的三个 `…entry…`、
  `front/tests.rs` 的 `requests_arrive_through_an_entry`、`handler/tests.rs` 的 `team_entries`；辅助程序的 `cmd/team/route.rs`（先后、歇多久、文件：那一组数两个手机的协议核心也照着测）、
  `admin/entry.rs`、`presence.rs` 的 `sent_of`；`tests/hub_deploy.rs` 的 `entry_systemd`、`entry_docker`、`entry_refused`、`entry_deploy`、`entry_moves`（安装脚本的入口模式、
  `team-entries`、换服务器以后）；`tests/remote_relay.rs` 的 `a_computer_behind_an_entry`（电脑连不上服务器、连得上入口：配对、列会话、接入都经它，route.json）、
  `the_entry_line_by_the_spec`（`tests/kit/spec.rs` 照 server/README.md 独立写的那一行对着真的服务器，真的入口说的照它验）；`tests/kit/phone.rs` 的
  `a_phone_behind_an_entry`（`ios_kit`、`android_kit` 共用）；回归 11b3d「入口」那一段（bash 的那一层、给 App 的夹具）；Mac 的契约测试 `TeamTests.swift`
- 服务端的托管预设、`--behind-proxy` 在 `tests/presence.rs` 的 `cli`、`behind_proxy`；不写指纹的服务器（托管平台上的）
  照证书机构验在 `tests/team.rs` 的 `ca_mode`。
- 回归 11b3d 的部署（`hubbox`：`cca-test hub-box` 建的假服务器（`tests/kit/hubbox.rs`），假 ssh 认得 `hubbox`、`*@hubbox`，交给它的 `enter`；`$T/hubbox/ssh_denied` 时
  登录不了，`$T/hubbox/password` 在时不认密钥、只认这个密码；`nohub` 是解析不了的主机名）：`--script`（这一节开头把装着的 cca 换成还接着 Linux 那两份辅助程序的——`MKVER_LINUX=1 mkver`，要传到服务器上的就是它们——最后一次
  部署以后换回去；带着版本、两种机器的服务端程序解出来就是接着的那两份、
  `dash -n` 过得去、没有 `CCA_HUB_MANAGED`、没有以前 Python 的东西）；App 里新建（`team.new` → `team.accounts` → `team_created`：选项和 `team-candidates` 的一样多、自己加的预先选好；都不勾是空的 Team，勾了的连同节点
  放进去），终端里按编号选（没有的编号重问），没有终端时不问，`--accounts` 写了这台设备上没有的是 `team_accounts`、什么都不建；没写服务器、`--reset` 是 `team_usage`，端口写错了也是、
  不连服务器；登录不了 `team_ssh`；`cca team deploy` 装好（systemd，`team_lan` 在 `team_deployed` 前面，内网地址不开网页端，`.env` 里只有公开的
  根公钥，`app/cca-core` 就是接着的那一份，没人叫过 python3）；App 里再部署（预填部署时记下的 hubbox、root、22，说数据不变，先查登录 `SSH root@hubbox :: true`；`nohub` 带着 ssh 的原因重问，密钥不行问密码、
  经 askpass 部署，`prompts_hub_deploy.jsonl` 交给契约测试；错了三次 `hub_ssh`；只认密钥时生成密钥、给出加公钥那一行、「在终端里部署」的
  `terminal` 事件）；终端里不写服务器时问（三问都照记下的预填，都留空）；`cca team hosted`（不写平台就是 Railway：`FROM scratch` 的 Dockerfile 里是根公钥，旁边是能运行的 `cca-core`）、写 `sealos` 是 `team_usage`、什么都不生成；删除 Team（`cca team leave`）：没记下部署到哪的同意说明里说照默认猜的
  `root@127.0.0.1`，SSH 连不上时命令行里不删、说加 `--keep-server`，App 里卸不成问 `team.keep_server`（答否不删；手写的部署记录指着连不上的
  `root@127.0.0.1`、答是照样删，`team_left` 说哪台上的没卸掉、怎么自己卸载）；记下了私钥的：同意的说明里说是哪把，它登录不了、服务器只认密钥时
  不问 `hub.pubkey`、直接问 `team.keep_server`（原因里说不认哪把私钥），照记下的经密码卸掉时查登录带着 `-i`（`ssh.env`）（`prompts_team_delete.jsonl` 交给契约测试）；记下了私钥以后再部署：App 里那一页预填记下的那台、
  说照哪把私钥登录，查登录、部署的 ssh 都带着它，终端里写了记下的那台、没写 `-p`、`-i` 照记下的端口、私钥，部署记录里接着记着，
  `--keep-server` 不碰服务器。假 ssh 碰到 127.0.0.1、localhost 一律连不上（不让猜的目标落到路由器的假命令上）。

## 浏览器服务：套餐、名额、各账号的配置和云备份（`cca team activate`、`browser-profile`、`browser-config`、`plans`）

- Team 配置（`admin.json` 的 `config` → 每设备 `doc.json`）统一承载 `CCA-Chromium` Cloudflare R2 预签名拉取与浏览器 Cookie/硬件指纹备份鉴权：`browser_service`（`endpoint`、`pins`、`grant`、`roster`、`later`、每设备 `seat`，4.1.1 起另有管理员的设备的名单 `lead`、4.1.2 起另有建 Team 的设备 `owner`：发布前照现在的写好；以前的 cca 建的 Team 升级以后由管理员的设备在后台补发一次（`py team-activate lead`，打开设备页时也看 `lead_due`），管理员换过了的跟着那一次发布；没发到每台设备的不算发过：`publish` 把 admin.json 里的放回原来的，下一趟再发）、`browser_profiles`（启用独立浏览器的 `{工具: [邮箱…]}`，与纯终端 CLI 账号解耦）、`browser_configs`（给这些账号定的 CCA-Chromium 配置，`{工具: {邮箱: {rev, at, by, fp}}}`，只发给拿到这个账号的设备：browser.md「配置的同步」）及按设备 `grants` 最小权限过滤下发的 `browser_keys`（由 `admin.master` + `epoch` 派生）。未接 `team-server` 的单机本地 Team（`url == ""`）同样直接可用。
- 哪一档、给多少由授权网关（`cca-core commercial-server`，线上大家共用的一台，不是这个 Team 的同步服务器）的账本定：免费版不用注册（每个 Team 3 个独立浏览器，没有云端备份，一台设备上最多 2 个免费的 Team，移出的名额 72 小时后才空出来），付费的（另有云端备份）在线付款（`cca team upgrade`，browser.md「在线付款」）或者用激活码（`--code`）：Pro、Max、Ultra，续费往后加、升档当场换上、剩的天数留着，
  维护者自己用 `--owner [--plan 档位] [--owner-key 私钥]` 直签。只数浏览器，**设备不限**。后台同步 Team 时（`cca _team-sync`）付费的顺带和网关对一遍（`refresh_plan`：续费、换档、退款都记在它那头）；对出来变了的由管理员的设备发布，成员的跟着配置拿到。各档给多少、徽标怎么画、安装引导、配置怎么同步、网关的规矩和部署见 `docs/dev/browser.md`。
- 命令：`cca team activate [Team]`（没激活的当场开免费版，到期了的问买哪一种，别的说是哪一档、用到哪天）、`cca team upgrade [Team]`（升级、续费）、`cca team plans [--json]`（各档对照）、`cca team browser-profile Team [list | add | rm | swap | sync | rotate-key]`（名额给哪些账号；`swap` 一次换，要么都成要么都不动）、
  `cca team browser-config Team [list | set | new]`（给账号定的是什么样的电脑）。改名额、改配置都要管理员的设备，改完发布。
- 给 App 的：`config.teams[].browser_plan`（PROTOCOL 4.14：档位、名额、到期、之后接着用什么 `later`、给哪些账号启用了、它们的配置、还能启用哪几个 `idle_profiles`：只给管理员）和 `config.browser_plans`（各档对照）；手机账号的状态里 `team.plan`（remote.md）。
