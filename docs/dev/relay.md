# 代理中转（`cca relay`、`cca team relay`）

账号的节点从这台设备（或者路由器）直接连不上时，先连到一个「中转」，经它再连到账号的节点；网站看到的出口还是账号自己的节点，三种工具一样。中转有三种：

1. Team 的一个普通节点（`proxy`）：比如一个连得上的落地节点
2. Team 的一个走 Cloudflare 的节点（`cf`）：VLESS / Trojan 经 WebSocket + TLS 走 Cloudflare 的那种，可以连优选 IP（Cloudflare 的边缘地址里离这里快的几个），自带测速
3. 网络直连（`direct`）：现在的网络本来就连得到账号的节点（比如开着别的 VPN），不经中转

现状：新加的，四端都做了（命令行、Mac App 的分流页、iPhone 和 Android 的「共享与同步」页）。没在真的路由器、真的 Cloudflare 节点上试过：下面「测试」里的都是假的内核和网络。

## 谁定什么

- **Team 的管理员定有哪些中转、哪些节点要经中转连**（`cca team relay`，只在命令行里；team.md）：存在 Team 的配置的 `relay`：
  `{"nodes": [{"name", "kind": "proxy" | "cf"}], "via": [节点…]}`。第一个中转是设备没选过时用的；没有 `via` 是这个 Team 的节点里除了中转、自己写了 `dialer-proxy` 的
  都要经中转。最多 16 个中转（`RELAY_MAX`）。发布给每台设备的配置只带它用得着的（`device_relay`：这台设备的账号用着要经中转的节点时才有，中转的节点也算进它要的节点里）。
  导出的配置文件最外层也有 `relay`，写了的 `version` 是 4（PROTOCOL 4.14）
- **每台设备自己选用哪个中转、Cloudflare 的中转连哪些优选 IP**（`cca relay`，App 的分流页，手机经远程管理）：存在 config.json 的
  `relay`：`{Team 的编号: {"local" | "router": {"use": 节点名 | "DIRECT", "at": 秒, "ips": {节点: {"list": [IP…], "at", "by": "test" | "hand"}}, "prefer": 秒}}}`。
  内置代理（`local`）和路由器（`router`）各记各的：两边从不同的网络连出去（路由器在家里，内置代理跟着这台 Mac 走）。路由器上的那一份几台设备共用（下面「路由器」）
- **同一个节点在几个 Team 里都要经中转连时，优先用哪个 Team 的中转，也是每台设备自己选**（`cca relay prefer`）：一个节点只有一个 `dialer-proxy`，只能经一个 Team 的。
  几个 Team 共用一批落地节点、各有各的中转时就是这样。`prefer` 是什么时候选的：后选的在前；没选过的照组名排（`rank`；不照加入的先后：几台设备共用一个路由器，各台算出来的要一样）。
  只在一个 Team 里的节点照各自的。账号在用的节点里有这样的、谁都没选过时（`Land::open`），要用到中转之前先问一次（bash 的 `relay_ask`，`relay.prefer`，问法照
  `cca team reset-aliases` 的「优先用哪个 Team 给的别名」）：启动账号时、`cca router sync`、`cca local setup`、`cca relay use`，一条命令只问一次；选了就记下，内置代理、路由器的另一边还没选过的也照它。
  不能交互的（App 里打开桌面 App、网页版，后台）、多账号协作的队员（没人看着它的终端，问了就一直等着）不问：照默认的先后，不当成选过，`cca relay`、App 上说得出「还没选」。
  手机、别的电脑上远程启动的会话在它自己的终端里问，接进来就看得到、答得了

`cca team relay Team [ls [--json] | add 节点 [--cf|--proxy] | rm 节点 | first 节点 | via all|节点…]`：
- `add`：Team 的一个节点当中转；不写 `--cf` / `--proxy` 时照节点的样子猜（`looks_cf`：走 HTTP 的传输加 TLS、说得出域名，或者服务器就是 Cloudflare 的地址）。
  自己写了 `dialer-proxy` 的、叫 `DIRECT` 的（大小写都算）当不了中转（`team_relay`）；要经中转连的节点是走 UDP 的协议（hysteria、tuic、WireGuard……：`UDP_TYPES`）时提醒一句：
  经中转时中转也得转发 UDP
- `rm`、`first`（换成默认的那个）、`via`（`all` 是全部）；中转还在用时 `cca team node rm` 删不了它（`team_node_used`）。改了就发布，这台设备自己的也马上照着改

`cca relay [ls] [--json] | use 节点|direct | prefer [Team] | test [--json] | speedtest [节点] | ip 节点 [IP…|off]`（`--local`、`--router`：哪一边的，不写照账号现在走的那条路；
`--team`：哪个 Team 的；不写时几个 Team 都有的中转一起改）。给 App 的输出、事件、同意见 PROTOCOL 2.2 的 `config.relay`、2.5：
- `use`：换中转。只切内核里的策略组（下面），不重载、不断开会话，切完 GET 回读核实；路由器上还没配进去时先同步路由器（可能要重载：先问）。换的那个 Team 的节点经的是别的
  Team 的中转时（上面的 `prefer`）照样记下，照实说哪几个节点不起作用（`View::use_say`）
- `prefer`：换成优先用这个 Team 的中转，不写就问。节点换了经哪个组连，内核的配置要重新加载：内置代理不用问，路由器要重载一次（先问；不同意的已经记下，`pending`）
- `speedtest`：给走 Cloudflare 的中转测速，换成最快的 5 个优选 IP（下面「优选 IP 和测速」）
- `ip`：自己填优选 IP（最多 10 个：`IPS_MAX`，先用前面的，不通换下一个）；`off` 是不用，连中转自己的域名；不写 IP 是看现在的
- `test`：经每个中转、每个优选 IP 连一次海外（`https://www.gstatic.com/generate_204`：海外的、不在 Cloudflare 上），再经现在的中转连一次账号的节点；不改东西
- 优选 IP 变了要重新加载内核的配置：内置代理不用问（`PUT /configs?force=true`，开着的会话不断）；路由器要重载一次 Clash，先问（同意项 `router_reload` / `router_restart`），
  不同意的已经记下，路由器下次同步时再问（`pending`）。`speedtest` 带着同意重跑时 10 分钟内测过的不再测一遍

## 内核里的样子

模型在 `cli/src/core/relay.rs`，内置代理的配置在 `cli/src/cmd/corenet/relay.rs`，路由器的在 `cca` 的 `router_rb`（两边照同一套规矩，各自的测试对着同样的例子）：
- 每个 Team 一个策略组 `CCA-RELAY-<t>`（`t` 是 Team 编号的摘要的前 6 位；select：选的排第一，后面是别的中转和直连）。每个中转一个组 `CCA-RELAY-<t>-<n>`
  （`n` 是中转的代号 `relay::id_of`：Team 的编号和节点名的摘要的前 6 位；手机说是哪个中转也用它）：普通的是只有它的 select，有优选 IP 的是 fallback：
  连各个优选 IP 的副本 `CCA-RELAY-<t>-<n>-<IP>`，最后是节点自己（`url` 同上，`interval` 180、`timeout` 5000、`lazy`）
- 副本（`at_ip`，两边一样）：`server` 换成 IP；原来靠 `server` 的域名认 TLS、WebSocket 的 `Host` 的，把域名写明（`servername` / `sni`、`ws-opts.headers.Host`），
  不然内核拿 IP 当域名，Cloudflare 不认
- 要经中转的节点只在生成的、运行的配置里加上 `dialer-proxy: CCA-RELAY-<t>`：用户自己的配置文件不动；自己写了 `dialer-proxy` 的、本身是中转的（哪个 Team 的都算）不动，不会绕成圈。
  几个 Team 都要的只写优先的那个的组（`lands`）；一个节点都没分到的 Team 没有策略组
- 网络直连：路由器上是内置的 `DIRECT`；内置代理是另加的 `CCA-DIRECT`（`type: direct`）。别的程序开着 TUN 时内置代理的出站都绑定物理网卡（`core_bind`），
  「直连」却要照这台机器现在的网络走（开着的多半就是连得到海外的 VPN），所以它绑定那块虚拟网卡（`VIRTUAL_IFACE_RE`、`bind.rs`）
- 结构的摘要（`Relayed.sum`）变了才重新加载：换中转不算。没有 Team 定中转时什么都不加，配置和以前逐字节一样
- 切不过去、中转连不上不挡账号：账号的端口照样开着（出口还是账号的节点，变的只是中间经谁），`cca relay` 说哪里不对
- 本机 UDP 走节点（`cca local udp`，root 的内核，local-proxy.md）：改一次配置就要输一次管理员密码，所以它的中转是 fallback：照 Team 定的先后、第一个通的，最后是直连，
  不用优选 IP、不跟着选的（`How::Auto`），几个 Team 都要的照加入的先后

## 路由器

- 账号表（路由器上的 `accounts.yaml`）多一项 `relay`（没有中转时不写：`router_accounts` 的输出和以前逐字节一样）：
  `[{"group", "nodes": [{"name", "id", "ips": [], "ips_at"}], "via": [], "use": 代号 | "DIRECT", "at", "prefer": 秒（选过才有）, "for": {设备的标识: [节点…]}}]`。
  `router_rb` 认节点先按名字，对不上再照参考节点的规矩按 `nkey`（fill.md：同一个节点、叫法不同的也认得）。同步的摘要只照这台自己的算（`router_relay`，没有 `for`）
- select 文件的最后几行是中转的组（`router_lines`，在槽位后面：路由器端按行号把槽位和端口对上）；`select_all`、`select_relay` 切它们，切不过去不挡别的，
  内核里还没有这个组（404）是要重载；`status` 多一行「代理中转 → 名字」（App 的 `GUI_SLOT_RE` 只认「槽位」那几行）
- 几台设备共用一份（`merge_router`）：同一个组取 `at` 新的那个选择，每个中转取 `ips_at` 新的那份优选 IP，`prefer` 取新的，比本机新的写回本机的 config.json（`adopt`）
- 哪些节点经哪个组：`for` 记着每台设备的 Team 各要哪些节点经它连，各台只改自己的（退出了 Team、卸载了的跟着没有）；`via` 每次都照全部设备的 `for` 重新分（`settle`：后选的优先，
  没选过的照组名，本身是中转的不分）。所以和谁先同步没关系，谁再同步都不变（变一次就要重载一次）；账号和别人全都一样、没有自己的槽位的设备也算得上。没分到节点的 Team 照样写着
  （`via` 是空的，没有策略组）：分到的那个走了就轮到它。4.0.34 写的没有 `for`：照那些设备的槽位用着的节点算。卸载一台时（`evict_router`）去掉它要的、重新分
- 别的设备要的里和这台有关的记在 config.json 的 `relay.others`（`[{"group", "via", "nodes", "prefer"}]`，每次同步更新）：`cca relay`、App、手机照它说这台的节点在路由器上实际经谁的
  （`lands`）；这台不在里面的 Team 不知道叫什么，说「别的设备的 Team」（`outside`，`shared[].team` 是 null）
- 测速在路由器上跑：经 `CF_AS_CORE`（用 ruby 换成内核进程的组再跑 `sh -s`：OpenClash、ShellCrash 放行内核自己的连接，不然测速的连接会被透明代理转走）

## 优选 IP 和测速

`cf_speed_sh`（POSIX sh，只用 curl；这台机器上和路由器上跑同一份；参考的是 CloudflareST 的做法，不下载它）。前面接着 `py relay-speed plan` 给的赋值：中转的域名、端口、
TLS、绑定的网卡、从 Cloudflare 的地址段里随机挑的 200 个地址（`cf_sample`）。域名只写在 curl 的配置里（`-K -`），不上命令行：
1. 先连 `192.0.2.1`（写文档用的地址，真的网络里连不上）：连上了就是这个网络把连接转到了别处（透明代理、TUN、路由器的 SNI 嗅探），测出来的不算数，`relay_speed` 说为什么、优选 IP 不变
2. 200 个地址的 TCP 握手（一次 40 个），最快的 20 个
3. 经它们连中转的域名的 `/cdn-cgi/trace`（`connect-to`），响应头里有 `CF-RAY` 的才算（结尾是机房）；最快的 6 个
4. 逐个下载 `speed.cloudflare.com/__down`（每个最多 15 MB、4 秒）；留 5 个（`KEEP`，`best`）：测过下载的照速度从快到慢，别的照延迟补上（当备用）。一次最多用 90 MB 流量，约半分钟

没成的原因（`relay_speed_why`）：被转到别处、一个都连不上、证书不对（`ca`）、不是 Cloudflare 答的（`notcf`：中转的域名不在 Cloudflare 上）。

## 四端

- 命令行：上面的两条命令
- Mac App：分流页的「代理中转」一节（`RelaySection.swift`，PROTOCOL 2.5）：列正在看的那一边，每个 Team 一行选单，「测延迟」，走 Cloudflare 的中转各一行优选 IP
  （「测速」「自己填…」「不用优选 IP」）；路由器那一份改过、还没写进去时（`pending`）多一行「有修改还没写到路由器上」和「同步路由器」。几个 Team 共用着节点时最上面一行选优先用哪个
  Team 的中转（`RelayPreferRow`：还没选过时图标是橙色的、写着现在用谁的；App 里打开桌面 App、网页版不另外问，在终端里打开的照样问），没轮到的 Team 只说它的节点现在经谁的
- iPhone、Android：「共享与同步」页这个 Team 里的每台电脑下面（`RelaySection`，ios.md、android.md「远程管理」）：路由器、内置代理各一块，用哪个中转（能管理的是选单）、
  「测延迟」、优选 IP 几个、什么时候定的（「测速」「自己填…」「不用优选 IP」）、测出来的延迟、`wait`（有修改还没写到路由器上，要在电脑上同步）。共用的节点现在经别的 Team 的中转连时
  （`away`）说是哪几个、经谁的，能管理的给「优先用这个 Team 的中转」。
  数据是电脑放上来的账号的状态里的 `relay`（remote.md「手机上的账号」：中转的代号，没有地址）；操作经远程管理（`relay`、`relay_prefer`、`relay_speed`、`relay_ip`、`relay_test`，
  server/README.md「启动器」，launch.md「远程管理」）在电脑上运行 `cca relay`。路由器要重载的不在手机上做：电脑上照样记下、回做完了，手机说要在电脑上同步
  （`RELAY_LATER`）。没让这台手机远程管理的电脑只看得到用的是哪个

## 测试

- 辅助程序：`cargo test relay`（`core/relay.rs`：代号、IP、`pending`、副本，几台设备共用路由器的合并——`devices_sharing_a_router_agree`：随机的设备、账号、Team、选的、同步的先后，
  600 轮，都同步过一遍以后谁再同步都不变、每个节点经该经的、各台看到的和路由器上的一样、卸载一台和它没来过一样；`cmd/relay.rs`：认中转的名字、测速的计划、优先用谁的和各种说法；
  `corenet/relay.rs`：内核的配置；`remote/status.rs` 的 `relay_for_the_phone`、`remote/ops.rs` 的 `relay_asks`）
- 手机：`tests/kit/phone.rs` 的 `against_the_spec`（账号的状态里的 `relay`）、`a_phone_manages_the_host`（五样操作照真的启动器、假的 cca 回的）、`tests/remote_launch.rs` 的
  `a_phone_manages_the_host`；`ios/Tests/KitTests`、Android 的 `KitTests`、`KitTests2`；Android 的 `LaunchManageTest`（`relayTexts`、`relayChangesAndTests`：演示的电脑）
- 回归 11b4r（接在内置代理那一节后面）：`tm_fake` 写一个定了两个中转（HK-B 普通节点、SG-CF 走 Cloudflare）、US-A 经中转连的 Team，结束时退出、配置和路由器还原。
  路由器上：同步时只写进运行配置（中转组、`dialer-proxy`；OpenClash 的配置文件里没有）；`use` 只切策略组、回读核实、不重载；`test` 问控制接口（假的延迟写在
  `router/delay/组名`，`-` 是不通）；`speedtest` 在路由器上跑（假 curl `cfcurl` 在 `$T/cf.log` 记每一步，`$T/cf/` 下的 `rewritten`、`none`、`notcf`、`noca`、`old`
  扮各种情况），不同意重载时只记下（`pending`），同意以后组换成 fallback、副本的地址是 IP、SNI 和 ws 的 Host 是域名；`ip` 自己填、填错、`off`。内置代理（假内核的延迟在
  `core/delay`）：`use --local` 不重新加载，`speedtest --local` 在这台机器上测、直接重新加载，`test --local` 连优选 IP 的副本也测。接着再加一个 Team（备用组，编号挑得让它的组名排在前面），
  也要 US-A 经自己的中转连：没选过时用谁的、不能交互时不问；启动账号时先问、选了再同步、内置代理也照它、再启动不问；`prefer` 不同意重载只记下、同意以后换过去（没分到节点的 Team 没有策略组）；
  换没轮到的 Team 的中转照实说；提问会话、App 的事件；往路由器的账号表里写一台别的设备要的（账号和这台一样、没有槽位，它的 Team 这台不在里面）：同步时留着、照后选的分、`cca relay` 说得出，
  选回来以后再同步不重载。真的 `relay --json`、`relay test --json`（两边）和带 `config.relay` 的 `_gui state`（一个 Team、两个 Team、有别的设备的 Team）存进 `$T/guifx5`，这一节最后交给 `macos/test.sh` 解码
- Mac App：`macos/Tests/ContractTests/RelayTests.swift`（`state.json` 的 `config.relay`、`relay_router.json`、`relay_local.json`、命令、点了以后；两个 Team 共用节点的是 `state_agy.json`）；截图场景 `routing-relay`
  （窗口高不过屏幕，代理中转那一节看滚到底的 `routing-relay-more`；两个 Team 的带 `CCA_GUI_FIXTURE_HELLO=hello_agy.json CCA_GUI_FIXTURE_STATE=state_agy.json`）
- 没测的：真的路由器（OpenClash、ShellCrash）、真的 Cloudflare 节点和优选 IP、真机上点

## 做不了、要知道的

- 要 mihomo（Clash Meta）内核：`dialer-proxy` 是它的；路由器上的 OpenClash、ShellCrash 要用 Meta 内核
- 路由器上用户自己的策略组写了 `include-all` 的，会看到中转的组和副本（它们和别的节点一样在 `proxies` 里）
- 同一个网关上只是用户名不同的两个节点，名字对不上时按 `nkey` 会被当成一个
- 经 Cloudflare 的 Workers 搭的中转连不了 Cloudflare 上的地址（测延迟、中转通不通用的是 gstatic，不是 Cloudflare 的地址）；经 Cloudflare 转发代理的流量要守它的服务条款，由 Team 的管理员自己判断
- 几台设备共用一个路由器、有的 Team 只有别的设备在里面：它的中转（节点的定义）是那台设备同步时写进配置文件的，订阅更新把配置文件换掉以后要等那台再同步；这之前它的节点先直接连
- 落地节点用走 TCP 的协议（VLESS、Trojan、Shadowsocks……）；走 UDP 的要中转也能转发 UDP，走 Cloudflare 的中转转不了
- 家里的路由器开着透明代理时，这台 Mac 的内置代理那一边测不了优选 IP（第 1 步就停下）：路由器那一边的在路由器上测
