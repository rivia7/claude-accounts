# cca：一台 Mac 同时用多个 Claude、ChatGPT、Gemini 账号

**中文** | [English](README.en.md)

有好几个 Claude 账号（比如个人号和工作号）？cca 让它们在同一台 Mac 上各用各的：每个账号单独登录、从自己固定的网络出口上网，对话记录、记忆和设置却共用一份。换个账号接着干，不用退出重登，也不会串号。ChatGPT 账号（OpenAI 的 Codex）和 Gemini 账号（Google 的 Antigravity）也一样。

![cca App 的总览：每个账号一张卡片，在用、额度用完、未登录一眼看清（演示数据）](docs/images/overview.png)

## 它能做什么

- **各自登录**：每个账号有自己的登录，互不影响。终端里的 Claude Code、Codex、Antigravity（`agy`），Claude、ChatGPT 的桌面 App 和 Antigravity App，还有网页版（每个账号一个专属的浏览器）都支持。
- **各走各的出口**：每个账号固定从你指定的代理节点上网，出口 IP 不混用。在家走路由器，出门在外自动改走 cca 自带的代理。
- **工作资料共用**：对话记录、记忆、设置、技能、插件、MCP，所有账号共用一份。聊到一半换个账号，接着聊。
- **用量一眼看清**：每个账号 5 小时、本周的额度用了多少、什么时候重置。App 还会提醒你先用本周快重置、还剩不少的账号。同一个 Team 的设备共用查到的额度，没登录这个账号的设备上也看得到。
- **启动前先检查**：出口在哪个地区、IP 干不干净、登录的是不是这个账号；有问题会停下，或者先问你。
- **第三方 API 也能当账号**：兼容 Anthropic 接口的服务，填上地址和 key，就能和官方账号放在一起选。

## 需要准备什么

- 一台 Mac。图形界面（cca App）要 macOS 26 或更新；更老的 macOS 和 Linux 用命令行。
- 装好 Google Chrome：登录、网页版在它里面打开，每个账号一份自己的资料。没装的话，cca 会带你装独立浏览器 CCA-Chromium（Apple 芯片的 Mac）。
- 给账号上网的出口，也就是网站看到的这个账号的 IP。cca 不提供代理，要你自己准备，下面任选一种（只用直连的第三方 API 账号的话可以不要）：
  - 家里或办公室有一台装了 **OpenClash** 或 **ShellCrash** 的路由器（常说的旁路由），开着 SSH。ShellCrash 要 1.9 或更新、用 Meta（mihomo）内核，路由器上还要装 ruby（`opkg install ruby ruby-yaml`，OpenClash 自带）；
  - 一条你自己的代理：`socks5://…`、`http://…`，或者 vmess、vless、ss、trojan、hysteria2、tuic 的分享链接；
  - Team 管理员发给你的邀请链接（节点由 Team 配好）。
- `claude`、`codex`、`agy` 命令没装也没关系：cca 能用官方安装脚本帮你装（App 的账号页里点「安装 claude 命令…」这类按钮，命令行里用到时也会问）。

## 安装

打开「终端」，粘贴下面这一行，回车：

```sh
curl -fsSL https://github.com/rivia7/claude-accounts/releases/latest/download/install.sh | bash
```

- **macOS**：装好后自动打开 cca App，照着下一节配置。macOS 26 以前的版本，或者 App 没装上时，改在终端里问几个问题（见下面「在终端里配置」）。
- **Linux**：这一行装完，接着在终端里问几个问题，照提示回答就行（见下面「在终端里配置」）。
- 安装时如果问要不要把 `~/.local/bin` 加进 PATH，选是；装好后新开一个终端标签（Linux 上要重新登录），才能直接输入 `cca`。
- 已经装过的，再运行一次就是修复或重装，账号和配置都会保留。

<details>
<summary>想先自己校验签名再安装？</summary>

```sh
curl -fsSL -o /tmp/cca     https://github.com/rivia7/claude-accounts/releases/latest/download/cca
curl -fsSL -o /tmp/cca.sig https://github.com/rivia7/claude-accounts/releases/latest/download/cca.sig
echo 'cca-release ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICxClUySZa2aVx7s6HRzufgJ49ad44smTnmkzDI/Osex' > /tmp/cca.allowed
ssh-keygen -Y verify -f /tmp/cca.allowed -I cca-release -n cca-release -s /tmp/cca.sig < /tmp/cca
bash /tmp/cca install --gui    # Linux 上不用 --gui
```

发布公钥的指纹：`SHA256:/JDnxJ7oMpg5H5K8rBbhsRo6sKoL65IaVLtQGeGrIZQ`。一键安装脚本也会做同样的校验。

</details>

## 第一次配置

第一次打开 cca App，总览顶上有一张欢迎卡片。点「开始配置」；想先看看流程，点「先看看怎么配置」：

![第一次打开：点「开始配置」](docs/images/welcome.png)

配置分三步，中途关掉也行，随时能从总览接着来：

1. **有没有 Team 的邀请链接**：没有就点「否」，只用你自己的账号。
2. **这台 Mac 怎么给账号联网**：
   - **路由器**：填路由器的地址，输一次 root 密码（只用来装一把免密登录的钥匙，不会保存），再勾选允许账号用的节点。第一次要让 OpenClash / ShellCrash 重新加载一次配置，大约 20 秒，这期间局域网里新开的网络连接会断一下，cca 会先问你；
   - **没有路由器**：用 cca 自带的代理。下一步给账号选出口节点时，选最后一项「自定义代理…」，粘贴你的代理；
   - **先跳过**：以后在工具栏的「＋」里再配。没有路由器、也没加入 Team 的话，添加账号时还是要粘贴一条代理。

   <img src="docs/images/network.png" width="528" alt="第 2 步：这台 Mac 怎么给账号联网（演示数据）">

3. **添加账号**：先选加哪种账号（Claude、ChatGPT 还是 Gemini；还没装它的命令也能先加，之后在账号页里装），再填登录邮箱，起个别名（可以不填），选一个出口节点。以后再加别的账号，点工具栏的「＋」。

加好的账号还没登录：在总览点它的卡片进入账号页，点「登录…」。cca 会开一个终端窗口，并用这个账号自己的浏览器打开登录页（邮箱已经填好），照提示登录就行。登录以后，账号页里能看用量和网络出口，点「打开 Claude App」「网页版」「终端」就能用：

![账号页：额度和常用按钮（演示数据）](docs/images/account.png)

App 左下角有「新手教程」，用图文讲每一页怎么看。

**在终端里配置**（`cca install`）：能直连的机器问要不要配置路由器（地址、root 密码、允许用的节点），再添加第一个账号（先选哪种：Claude、ChatGPT 还是 Gemini；还没装它的命令就先问要不要装上）；直连不通的服务器改用 cca 自带的代理，先问有没有 Team 的邀请链接，没有就粘贴你自己的代理。在 Mac 的命令行里第一次用某个账号（`cca @别名`）时，会自动打开它专属的 Chrome 窗口让你登录。

## 日常使用

在终端里输入 `cca`，选一个账号回车，就用这个账号启动 Claude Code：

```text
选择 Claude 账号    ↑↓ 移动 · 回车确认 · 数字键直接选 · q 退出

  ❯ 工作   work@example.com   已登录     US-A   5h 13% · 周 41%   · 上次使用
    个人   me@example.com     未登录     US-B
    kimi   api.example.com    API        直连
    ＋ 添加新账号
    ＋ 添加第三方 API 账号
    退出
```

光标默认停在上次用的账号上，平时直接回车就行。常用命令：

| 想做什么 | 命令 |
| --- | --- |
| 直接用某个账号启动 | `cca @工作`（写别名、邮箱或开头几个字都行） |
| 启动时给这次会话打开并行评审 | `cca --review`、`cca @工作 --review`（先用 `cca reviewer` 选好由谁评审） |
| 添加账号 | `cca add` |
| 看各账号的用量 | `cca usage` |
| 列出所有账号 | `cca ls` |
| 打开账号的网页版 | `cca web 工作` |
| 打开账号的 Claude App | `cca app 工作` |
| 改别名 | `cca rename 工作 新别名` |
| 换节点、编辑账号表 | `cca edit` |
| 重新登录 | `cca login 工作` |
| 检查各账号的出口 | `cca check` |
| 删除账号 | `cca rm 工作` |
| 打开图形界面（没装就先装上） | `cca gui` |
| 看全部命令 | `cca help` |

**ChatGPT、Gemini 账号**的用法一样，前面加 `codex` 或 `agy`，也可以用简写 `cxa`、`aga`：

```sh
cca codex add     # 添加 ChatGPT 账号（Codex）
cxa @工作         # 用这个账号启动 codex（cxa 就是 cca codex）
cca agy add       # 添加 Gemini 账号（Google 账号）
aga @工作         # 用这个账号启动 agy（aga 就是 cca agy）
```

## 更多功能

- **第三方 API 账号**：运行 `cca add api`，填接口地址（服务商文档里的 `ANTHROPIC_BASE_URL`）、API key 和模型（可以不填），再选直连还是走节点。key 存在 macOS 钥匙串里，换 key 用 `cca key 别名`。Codex 用 `cca codex add api`（服务要兼容 OpenAI 的 Responses 接口）。
- **桌面 App 多开**：`cca app 工作` 用这个账号自己的资料和出口打开 Claude App，`cca codex app 工作` 打开 ChatGPT App，Gemini 账号的 `cca agy app 工作` 打开 Antigravity App（Google 的 agent 桌面版）。cca 还会在 `~/Applications` 里给每个账号放一个启动器（比如「Claude 工作」「Antigravity 工作」），从启动台、聚焦搜索里也能打开。你原来的 App 不受影响。Antigravity App 用的是 `cca agy login` 登录的那一份，别在 App 里再登录；App 里的代理要上网页时用 App 自带的浏览器，它另开的、没走这个账号出口的浏览器 cca 会关掉。Google 的 Gemini 桌面 App 还不能按账号打开（cca 还没办法让它每个账号用自己的登录和出口），可以用网页版（`cca agy web 工作`）。
- **每个账号自己的浏览器**（只在 Mac 上）：网页版、登录在 Google Chrome 里打开，每个账号一份自己的资料，登录状态、书签、历史各是各的，几个账号都行。
  - **独立浏览器**：想让网站看到的始终是同一台电脑（换一台 Mac 也一样），给账号换成独立浏览器 CCA-Chromium：App 账号页「浏览器」一节的「更多」里点「换成独立浏览器…」，或者运行 `cca browser setup 工作`。第一次要下载（约 150 MB，几个账号共用），登录状态会带过去；免费版不用注册，给 3 个账号用。有了新版会在后台自动更新，开着的窗口不受影响，下次打开时用新的；想让一个账号停在现在这一版，运行 `cca browser kernel auto off 工作`，或者在「更多」里关掉「自动更新内核」。
  - **套餐**：看给几个账号用独立浏览器，设备不限。Free 3 个，Pro 20 个，Max 60 个，Ultra 200 个；付费的另有云端备份（在你的 Mac 上加密好再存，Pro 每个账号留 10 份，Max、Ultra 20 份），免费版没有。付费版一次付清，到期不自动扣款：续费的天数接着往后加，升档马上生效，原来剩的天数留着；到期以后启用过的账号照常打得开，以前存到云端的照样取得回来，再启用新的按免费版算，云端不再存新的。`cca team plans` 看对照，`cca team upgrade` 升级、续费（填激活码；在线付款还没开通），App 的「共享与同步」里每个 Team 前面的牌子就是它那一档。
  - **几台 Mac 用同一份配置**：Team 给每个用独立浏览器的账号定一份配置（是什么样的电脑），加密发到拿到这个账号的每台 Mac，第一次打开就用它。已经在用自己那一份的不会悄悄换掉：App 账号页会写着和 Team 的不一样，点一下再换，以后能换回来（`cca browser config 工作` 看，`cca browser config team 工作` 换）。想自己定是哪一款 Mac、哪一版 macOS：`cca browser config set 工作` 选，或者点「更多」里的「机型和系统…」，只列真的有的组合；Team 的管理员改的，拿到这个账号的每台 Mac 下次打开时跟着换。
  - **备份和转移**：`cca browser backup 工作` 在这台 Mac 上备份一份（缓存不算，每个账号留最新的 5 份），`cca browser restore 工作` 换回最新的那一份（也可以写备份的编号，`cca browser 工作` 列出有哪几份；现在的先自动备份）；换一台 Mac 时，`cca browser export 工作 文件` 把登录状态、Local Storage 和书签导出成一个用口令加密的文件，到那台 Mac 上运行 `cca browser import 文件` 导入（ChatGPT、Gemini 账号是 `cca codex browser …`、`cca agy browser …`）。付费的套餐也可以经云端：在建 Team 的那台 Mac 上 `cca browser push 工作` 单独存一份（别的设备只同步，见下一条），在另一台拿到这个账号的 Mac 上 `cca browser pull 工作` 取回来。都要先退出这个账号的浏览器。App 账号页「浏览器」一节的「更多」里都能做，允许远程管理的手机上能备份、恢复、换配置和机型、开关自动更新内核和自动同步、立即同步。Google 的登录绑着设备，导入、同步到另一台 Mac 以后 Gemini 这类可能要再登录一次。
  - **自动同步**：有云端备份的账号默认开着。退出它的浏览器以后，登录状态、网站数据和书签自动存到云端（在你的 Mac 上加密好再存）；在另一台拿到这个账号的 Mac 上打开时，先换上新的这一份（历史、设置和扩展还是各台自己的）。一台 Mac 上还没登录过的账号，一开始就用云端的这一份，云端没有才从头登录。两台 Mac 同时用过的，以 Team 管理员的那台为准；被换掉的那一份先在它那台 Mac 上备份。拿到这个账号的每台 Mac 都能同步，想马上同步就在「更多」里点「立即同步」，或者运行 `cca browser sync now 工作`。哪个账号不想同步，运行 `cca browser sync off 工作`（`--all` 是所有账号），或者在「更多」里关掉「自动同步到云端」。
  - **所有账号一起**：App 的「共享与同步」页切换到「浏览器」，列出这台 Mac 上每个账号的浏览器是什么样的电脑（默认是这台 Mac 的真实硬件，指定了的写机型、芯片和 macOS 版本），各自改、各自开关自动同步；「全部同步」让每个账号马上和云端同步一遍，「全部备份」在这台 Mac 上备份、在云端另留一份（Team 给的账号只由建 Team 的设备备份，别的设备只同步）。命令行是 `cca browser list`、`cca browser sync now --all`、`cca browser backup --all`。允许远程管理的手机上，点「共享与同步」页那台电脑下面的「所有账号的浏览器」。
- **出门在外**：连不上路由器时，cca 自动改走自带的代理（mihomo 内核），每个账号照样走自己的节点，不改系统代理和 DNS。可以出门前先运行 `cca local setup` 配好，第一次在外面启动时 cca 也会问。在家里打开的 Claude Code、网页版和 App 走的是路由器，出门后要关掉，用 cca 重新打开。
- **用自己的代理**：买了静态 IP 这类代理，运行 `cca node use 工作` 粘贴链接，这个账号就改走它（Team 固定了节点的账号除外）。用着路由器的话，要重启一次 OpenClash / ShellCrash 才用得上（约 20 秒），cca 会先问你。
- **代理中转**：账号的节点从这里直接连不上时（比如只让固定地区连的落地节点），可以先连到一个「中转」、经它再连过去，网站看到的出口还是账号自己的节点。有哪些中转、哪些节点要经中转由 Team 的管理员定（`cca team relay 名字 add 节点`，走 Cloudflare 的节点加 `--cf`），每台设备自己选用哪个：Team 的一个节点；走 Cloudflare 的节点，还可以连优选 IP（`cca relay speedtest` 测出离这里快的几个 Cloudflare 地址，也能用 `cca relay ip` 自己填）；或者网络直连（现在的网络本来就连得到这些节点，比如开着别的 VPN）。`cca relay` 看用的是哪个，`cca relay use 节点` 换（`direct` 是直连），`cca relay test` 测延迟。加入了几个 Team、它们都要同一个节点经中转连时，一个节点只能经一个 Team 的中转：cca 会先问优先用哪个 Team 的，以后用 `cca relay prefer` 换。路由器和自带的代理各选各的；换中转不断开会话，路由器上改优选 IP、换优先用哪个 Team 的要重启一次 OpenClash / ShellCrash（cca 会先问你）。App 的「节点分流」页上也能换中转、选优先用哪个 Team 的、测速、测延迟，允许远程管理的电脑在 iPhone、Android 的「共享与同步」页上也能。要 Meta（mihomo）内核。
- **用量统计和折合金额**：App 里能看 Claude、ChatGPT、Gemini 账号最近 12 周每周用了多少额度（Gemini 的额度分几组，每组各算各的）；还能把每个账号（第三方 API 账号也算）用掉的 token 按官方 API 的价格折成美元，看哪个账号用得多（只是折算，不是实际花费）。Codex 的自动审查（`codex-auto-review`）官方没有公开价格，默认按 GPT-6 Luna 的价格估算，可以在 App 的设置、iPhone 的远程管理里或者用 `cca cost review` 换成别的模型。用 cca 启动的 Claude Code、Antigravity 在状态栏里显示这次会话折合多少钱（Claude Code 的还有上下文用了多少（token 数和占模型上限的百分比）、5 小时和每周的额度用了多少，Antigravity 的还有上下文和 5 小时、每周的额度），Codex（0.172 起）在底栏里显示这次的金额、上下文和 5 小时、每周的额度（更早的 Codex 底栏只显示上下文和额度，金额在 App 和 iPhone 上看）；你自己设过状态栏（Codex 是底栏）的工具不加，照你自己的；不要就在 App 设置的「状态栏」里关掉，或者运行 `cca cost line off`。App 和 iPhone 上正在用的账号、远程会话里的每个会话也带着这个金额。在终端里运行 `cca cost`（ChatGPT、Gemini 账号的是 `cca codex cost`、`cca agy cost`）也能看：每个账号、每个模型用了多少次请求、多少 token（输入、输出、缓存读、缓存写），折合多少钱；`--days` 按天看，`--json` 给脚本用。App（显示细节时）和 iPhone 上也写着每一周、每个模型的 token。每个会话各花了多少也能看：App 侧栏「折合金额」下面的「会话与评审」按 Claude Code、Codex、Antigravity 分组列着这台 Mac 上近 30 天的会话（在说什么、哪个账号、在哪个目录、多少钱，点一个看 token 和模型，还能「续接」：用它原来的账号在终端里接着做，那个账号没有了就选一个；默认最后使用的在前，也能按金额排；正在运行的会话在「远程会话」里接入），iPhone 上在折合金额页点「会话与评审」，看各台电脑近 14 天的，终端里是 `cca cost sessions`（`cca codex cost sessions`、`cca agy cost sessions`；`--sort usd` 按金额排）；会话只记在那台电脑上，不和别的设备同步。
- **模型检测（查「降智」）**：看账号的旗舰、次旗舰模型是否疑似降智（Claude 的 Fable、Opus，ChatGPT 的 Astra、Sol，Gemini 的 Carbon、Neon）。cca 经这个账号自己的出口，在 Claude Code、Codex、Antigravity 平时用的交互会话里给每个系列出三道题（让模型写三百来个数），照 [lm-detector](https://github.com/Ikaleio/lm-detector) 的参考库比回复像哪个模型，算出回答像要的那个系列的比例：不到阈值算疑似降智，结果里写着这个比例。阈值 Claude、ChatGPT、Gemini 各一个，默认 60%，在 App 的设置里或者用 `cca fingerprint threshold 70` 改，改了以后已有的结果也照新的说。结论是疑似降智时，cca 启动的 Claude Code、Codex、Antigravity 会话的状态栏（Codex 是底栏）最前面也会提醒一句（像「Opus 疑似降智」）。上次检测的结论和用量放在一起，在账号的总览里就能看到：App、iPhone、Android 的总览里在用量下面，终端里的 `cca ls` 和选账号的菜单里跟在用量后面（像「Fable 正常 92% · Opus 疑似降智 22%」）。在 App 账号页的「模型检测」里点「检测模型」，或者运行 `cca fingerprint 工作`（`cca codex fingerprint`、`cca agy fingerprint`）；iPhone 上也能请允许远程管理的电脑检测。一个账号要几分钟，会用掉一点额度；只认得出参考库收录了的模型。一台设备上一次只检测一个账号：几个账号排队一个一个来，中间随机隔 1～3 分钟。cca 每天 6 点、18 点以后用有空的设备给登录着的官方账号各自动检测一次，没检测成的隔一阵再试，最多再试 3 次；同一个账号 2 小时内只能手动检测一次，同一个 Team 里登录了这个账号的设备共用这个限制。Team 给的账号只在那个 Team 的管理员设备上检测，成员设备上看到的是管理员设备检测的结论；同一个 Team 里同一时间只有一台设备在检测，别的设备排队等它。一台设备检测完，Team 里有这个账号的别的设备开着 App 或者会话时，几分钟里就看得到结论。检测用的对话问完就删，不留在本地，也不算进折合金额和会话用量。
- **实际模型（Gemini 账号）**：Antigravity 的每次请求，会话记录里既有你选的模型（像 Gemini Carbon (High)），也有服务器报的、实际回答的模型名（像 `gemini-4-carbon`）。cca 逐次比对，列出近 30 天各有几次请求：一致、变体（名称比选的模型多出几段，像 `gemini-4-carbon-ultra-b`，多半是灰度、试验中的版本）、不一致（回答的是别的模型）。在 App、iPhone、Android 上 Gemini 账号页的「实际模型」里看，或者运行 `cca agy cost actual`（`--json` 给脚本用）。它和折合金额一起统计，读的是 Antigravity 存在这台电脑上的会话记录：不联网、不用额度，也不和别的设备同步（手机上看到的是配对的那台电脑的）。经 cca 启动的 `agy` 会话算在各自的账号上；Antigravity App 里的请求、不经 cca 直接运行 `agy` 的请求认不出是哪个账号的，单独列在「无法识别账号」里。这里只比对服务器报的模型名：名称一致不代表没有「降智」，那个用上面的模型检测查。Claude Code、Codex 的会话记录里每次请求只有一个模型名，没得比，所以只有 Gemini 账号有这一项。做法参考了 [TokenView](https://github.com/Fei2411/TokenView)。
- **会话限制**：cca 启动的 Claude Code、Codex、Antigravity 会话（终端里的、远程启动的、协作的队员）在官方账号上有限制，第三方 API 账号不限。Claude 的账号默认比 ChatGPT、Gemini 的严（括号里是 ChatGPT、Gemini 的）：一个账号同时最多 5 个会话（10 个）；同一个账号两次启动至少隔 5 秒（3 秒）、60 秒内最多启动 2 个（3 个）；所有 Claude 账号加起来 10 秒内最多启动 2 个（4 个）、60 秒内最多 6 个（12 个）。每台设备各算各的。超了的话 cca 说是哪一条（频率的那几条还说等多久再试，只差几秒的自动等一下再启动）。这几个数在 App 设置的「会话限制」里改，或者用 `cca session-limits`（像 `cca session-limits claude_max 3`，前面不加 `claude_` 的是 ChatGPT、Gemini 的；0 是不限，`cca session-limits default` 全部改回默认）；允许远程管理的电脑，在 iPhone、Android 上也能改。改了以后新启动的会话照新的算，开着的不受影响。
- **账号风控**：照出口 IP、使用情况、模型检测和账号之间的关联，给每个官方账号的封号风险评分（0–100），列出原因和建议。默认只检测 Claude 账号，ChatGPT、Gemini 账号在设置里打开，或者运行 `cca risk set codex on`、`cca risk set agy on`。启动前默认不检查；打开「启动前检查风险」（或者运行 `cca risk set intercept on`）以后，发现这些情况先问你：两个账号共用一个出口、另一台设备正在用同一个账号、出口刚换了国家、同一个项目刚换过账号、要继续的是别的账号的对话（Claude Code、Codex 能复制一份再继续，Antigravity 可以改开新对话）。账号被封了就标记一下（在 App、iPhone、Android 的「账号风控」里点，或者运行 `cca risk banned 工作`）：30 天内其他账号不能用它的出口，免得一起被封；标错了能撤销。看评分、改设置：App 侧栏的「账号风控」、手机总览里那台电脑名字下面的「账号风控」，或者运行 `cca risk`。IP、邮箱和项目路径只存脱敏的摘要。
- **SafeGuard 次数**：Claude 觉得内容有风险时会拦下回复，这就是触发了 SafeGuard。看每个 Claude 账号今天、本周、本月和历史各触发过几次；触发得越频繁，建议停得越久（15 分钟起，每次翻一倍，最多 24 小时），只是提醒，不会拦住你。在「账号风控」页看，或者运行 `cca risk safeguard`。
- **Claude 墓碑**：看 Claude 账号一般能用多久。一张夜景画出 48 小时、7 天、14 天、30 天的存活率：每块墓碑是一个被封的账号，刻着它用了几天，花得越多碑越大；天上的灯是还在用的。下面按套餐（Pro、Max、Ultra）、按来源（自养、外采）对比，再列出哪些账号被封了、被封前用了多久、花了多少。被封的账号看不出是什么套餐的、是自养还是外采，点一下标上就行。封号记录和标记会同步给同一个 Team 的其他设备；cca 不知道账号来自哪个 Team 的，点「属于哪个 Team」选一下。账号被封了在「账号风控」里标记一下，这里就会算上；移出或删除的账号单独列出来，不算封号；其中有被封了的，补一个标记也会算进来。在 App 和手机的「账号风控」页切换到「Claude 墓碑」看，或者运行 `cca risk cemetery`（标套餐和来源是 `cca risk mark`）。
- **远程会话**：运行 `cca remote on` 之后，在终端里启动的会话不怕终端关掉、SSH 断开，用 `cca remote attach` 接回去（离开时先按 `Ctrl-\` 再按 `d`；只看的、正在重新连接的终端按 `Ctrl+C` 就能退出，App、iPhone 和网页上会话已经结束、断开了的终端按 `Ctrl+C` 是关掉它，别的时候 `Ctrl+C` 照常送给会话里的程序）。同一个 Team 里的两台机器配对（`cca remote pair` / `cca remote join`）以后，还能在另一台上接着用：经 Team 的服务器中转，内容两头加密，服务器看不到。在 iPhone 上的 cca App、配对过的另一台机器上还能照这台机器上的模板新建会话，启动的时候选在哪个项目里、用这台机器上的哪个账号（`cca remote template add` 建模板；`cca remote dirs add ~/Projects` 授权放项目的文件夹，能选的是它和它里面的文件夹；`cca remote allow 手机或者那台机器的名字 launch on` 打开；那台机器上用 `cca remote launch`）。总在同一个文件夹里启动的，建模板时写上 `--dir 文件夹`。iPhone 上的 cca App 还能远程管理这台机器：让它马上查一次用量、统计折合金额、开关远程会话和状态栏里的本次金额，改账号的别名（也能改回 Team 给的）、先后，用掉 ChatGPT 账号重置额度的机会，检测账号的模型（`cca remote allow 手机的名字 manage on` 打开）；也能续接这台机器上以前的会话：在手机的「会话与评审」里选一个，这台机器在它原来的文件夹里打开，手机接着做（配对好就能用，不用另外打开；只让它看的手机不能）。Mac 上在 App 的「远程会话」页里操作。会话列表里每个会话的名字下面写着它的标题（Claude Code、Codex、Antigravity 给会话起的），看得出各在做什么；还能给会话起个别名（`cca remote rename`，App、iPhone 上是「重命名…」），在哪改的各处都照它叫。接着别的机器上的会话时也能贴图片：`cca remote attach` 里按 Ctrl+V 贴这台机器剪贴板里的图片，App、iPhone 上粘贴或者把图片拖进终端。模板还能另外设模型、思考强度和快速模式（`cca remote template add --model … --effort … --fast on`；Antigravity 没有快速模式），不设的照工具自己的设置。iPhone 上接着的会话能像普通终端一样用手指往回翻：远程启动的会话不进全屏，输出留在终端自己的回滚里（终端里启动的会话要 `cca remote inline on`，或者在 App 的「远程会话」页打开）；和那台机器在同一个局域网里（同一个 Wi-Fi）时，接入直接连过去、不经服务器中转，打字、翻看更跟手（默认开，`cca remote lan off` 关掉；那台 Mac 开着防火墙时照旧经服务器）。
- **会话共享**：把一个开着的会话（`cca remote on` 以后启动的）给别人看，对方看到的就是它的终端，看不到别的会话。给同一个 Team 里的设备：可以只让看，也可以让对方操作（能往里打字，等于能让它在你的电脑上改文件、跑命令，所以共享前会先问你一次）。给 Team 外面的人：给一个链接，对方只能看，打不了字；链接 10 分钟内有效、只能一台设备打开，手机用 cca App 扫码，电脑在 cca 里粘贴链接（`cca remote join`），都不用加入 Team。共享多久自己选（给 Team 里的最长 7 天，给外面的最长 1 天），随时可以停止，会话结束后也就没有了。在 App 的「远程会话」页、手机上那个会话的菜单里点「共享…」（手机要电脑允许远程管理），或者运行 `cca remote share`；别人共享给你的列在「远程会话」的「共享给你的」里。内容两头加密，服务器看不到。Team 的服务器要更新到支持共享的版本（管理员运行 `cca team deploy`）。
- **多账号协作**：几个账号一起做一件事。在仓库里运行 `cca swarm`（领队用 ChatGPT 账号时是 `cca codex swarm`；Mac 上也可以在 App 的「远程会话」页点「开协作…」），圈好这次能用的账号（Claude、ChatGPT、Gemini 的都行），Claude Code（或 Codex）照常打开，它就是领队：它拆任务，从你圈的账号里点名开几个队员（默认同时最多 4 个，`--max` 最多 8 个），cca 告诉它各账号还剩多少额度。每个队员是那个账号自己的会话（自己的登录、出口和额度），在仓库里各自的 git worktree 和分支里干活；领队等它们做完、看改动、替它们提交，再自己合并。队员改文件不用问，要跑命令时停下来等你：在 App、iPhone、Android 的「远程会话」里接进去点；哪个账号额度用完了，它的队员就停下、交给领队，cca 不会自动换号。领队退出时队员一起结束，worktree、分支和对话都留着（`cca swarm list` 看，`cca swarm clean` 清掉没用的）。「远程会话」里同一次协作的会话排在一起，标着领队、队员和各自现在怎样；iPhone、Android 上经带「协作」的模板开（电脑上 `cca remote template add … --swarm-allow 工具:账号,…`，或者在 App 的模板里勾）。Gemini 的账号能当队员，还当不了领队（Antigravity 不从启动参数加载 MCP 服务）。
- **定时任务**：到点自动开一个会话，把定好的一句话交给它做，你不用在电脑前。在 App、iPhone、Android 的「远程会话」里切到「定时任务」，点「新建任务…」，或者在终端里运行 `cca schedule add`（一步一步问）：从 17 个现成的任务里选一个（简化新代码、检查新提交、文档和代码对一遍、维护 CLAUDE.md、检查提示词、补测试、查依赖和漏洞……`cca schedule presets` 列出全部），或者自己写一句；再选会话模板、哪个项目、哪几天几点。账号可以自动挑：先用本周额度快重置的、订阅快到期的，再用剩得最多的，20 美元一档的基础套餐不用；也可以指定一个。会改文件的在单独的 git 分支里做，改完提交到那个分支，不推送、不动你正在改的文件；你看过以后再合并，或者不要了。做完了、停下来等你确认时会通知你，随时能接进那个会话接着说。到点时电脑在睡，醒来以后补最近的一次；额度都不够时隔一会儿再试。它会用掉订阅的额度；账号开了超额付费的，额度用完后接着做会另外收钱。
- **并行评审**：Claude Code 每做完一轮，请你选定的一个 ChatGPT 或 Gemini 账号把这一轮看一遍，挑改错、漏改、说做完了却没做完这类问题。做很久的一轮不用等到最后：想了十来分钟才动手的，刚动手时先看它打算怎么做；中途隔一刻钟以上，赶在测试跑完或者提交的时候再看一次（一直没有就再过一刻钟看），没问题就隔得久一点，最多三刻钟。它在项目的一份副本里干活：能读代码、跑测试、写小程序验证，改不了你的文件；它跑的命令不联网，要查资料用它自带的搜索（Codex）或者打开公开的网页（Antigravity）。先选好由谁评审：在 App 设置的「并行评审」里选账号、模型、思考强度和快速模式，或者运行 `cca reviewer codex:工作`（Gemini 账号是 `cca reviewer agy:工作`，`cca reviewer off` 是不选了；换模型像 `cca reviewer --model gpt-6.2-astra --effort high --fast off`，不选的话 ChatGPT 账号用 GPT-6.3 Astra（xhigh、快速模式），Gemini 账号用 Gemini 4 Neon（xhigh））；允许远程管理的电脑，在 iPhone、Android 上也能换；在 Claude Code 里也能换（这台电脑上的会话都跟着换）：输入 `/reviewer --account`，能选的账号和各自的额度列出来，用方向键选、回车换，`/reviewer --effort high` 这样的换模型、思考强度和快速模式。选好了不会自己打开：启动时加上 `--review`（`cca --review`、`cca @工作 --review`），这一次的会话才评审；在 App 里是账号页「终端」菜单的「带并行评审打开」，在「新建会话」（手机上也有）、「开协作」里是一个开关。评审和 Claude 同时进行，不用等；有问题的显示在会话里，在输入框上面选交不交给 Claude（按 1 交给、按 2 不交；没选的，你发下一句话时问一句），Claude 还在做的，交给的在这一轮里就看到。电脑和手机配对过的，评审有意见时手机会收到通知。Claude Code 的状态栏里写着评审用的模型、思考强度、账号和上次有没有问题；输入 `/reviewer` 打开一个窗口，接着和评审说话（不进 Claude 的对话）。哪个会话请了谁评审、每次结果怎么样，看 App 的「会话与评审」里的「评审导图」（手机上在同一页），终端里是 `cca reviewer log`。启动时没打开的会话不评审；打开了的，每一轮的对话、评审读到的代码都会发给 OpenAI 或 Google，用那个账号的额度（中途看的也用）。Codex、Antigravity 的会话也能请评审（`cca codex reviewer claude:工作`、`cca agy reviewer codex:工作`，App 设置里三种工具的会话各选一个，启动时一样加 `--review`，像 `cca codex --review`；Claude 账号当评审时在后台开一个 Claude Code 的会话，用 Opus（xhigh））：有问题的，它还在做就接着显示，停着就在你发下一句话时显示；一句话开头写 `+评审` 才交给 ChatGPT、Gemini，不写就不交；在 cca App、手机上接着这个会话时也能点终端上面的「交给 …」「不交」；一句话开头写 `+换评审` 列出能选的账号，`+换评审:2` 换成第二个。评审一直接着同一个对话评；想让它从头开始（下一轮起一个新的对话，先给它看会话到现在的记录和它以前提过的几条），在 Claude Code 里输入 `/reviewer --new`，在 Codex、Antigravity 的会话里一句话开头写 `+重开评审`，在 cca App、手机上从会话的菜单里选「评审从头开始」。Antigravity 的会话用的是 Claude 模型、评审也是 Claude 时照样评，会提醒一句。「会话与评审」里有一段「并行评审怎么用」。
- **Android 上的 cca App**：在手机的浏览器里打开 https://github.com/rivia7/claude-accounts/releases/latest/download/cca-android.apk ，下载后点开安装（要 Android 8.0 以上；头一次装时系统会问是否允许浏览器安装应用）。和电脑配对（Mac 上在 App 的「远程会话」里点「和手机配对…」，或者在终端里运行 `cca remote pair --web`）以后，这一页上写的 iPhone 能做的它都能做：看各台电脑上账号的额度、用量统计、折合金额、每个会话的用量和评审导图，接入会话的终端（能贴图片、给会话起别名），照模板新建会话，续接以前的会话，电脑允许的话还能远程管理它。「做完了」「在等你」和额度用完、恢复的通知不经 Google 的推送服务，是 App 在后台连着 Team 的服务器收的（所以通知栏里常驻一条）；桌面上能放看额度的小组件；平板上能分栏同时看几个终端，接着实体键盘时，iPad 上带 ⌘ 的快捷键在这里是 Ctrl+Alt。电脑上的 cca 更新后带来 App 的新版本时，App 里会提示，下载装上就是更新，配对和设置都留着。
- **做完了、在等你的通知**：cca 启动的 Claude Code、Codex、Antigravity 会话做完一轮、要你确认时，这台 Mac 上弹一个通知（不要的话在 `~/.cca/config.json` 里写 `"popup": false`；你自己在 Claude Code 的钩子里已经弹了的那一种，cca 不再弹）。会话放在远程会话里时，这些也推给接着它的另一台机器和手机。
- **Linux 服务器**：用同一行命令安装（x86_64 或 arm64，要 OpenSSH 8.1 以上，缺别的会告诉你怎么装），用命令行。直连不通的服务器用 cca 自带的代理。登录时 `cca login 工作` 会给出一行命令，在 Mac 上运行它打开登录页，再把验证码贴回服务器。
- **邮箱助手**（只在 Mac 上）：把各个账号的邮箱转发到同一个 Gmail，运行 `cca mail setup`（要 Gmail 的应用专用密码，只读不改）。登录时登录邮件一到，cca 就照它做：Claude 账号的，在这个账号的 Chrome 里打开里面的链接；ChatGPT、Gemini 账号的，把 OpenAI、Google 发来的验证码复制到剪贴板，在登录页上粘贴就行（`cca codex mail …`、`cca agy mail …`）。Team 的管理员也可以替它的账号定（`cca team mail`）：给整个 Team 定一个默认的（`--default`，没单独设的账号都用它），或者给账号各定一个，拿到这个账号的设备照它收，不用各自配置。几个账号共用一个 Gmail 时，只拿到其中一个账号的设备也读得到别的账号的登录邮件：设备不都信得过的，给账号单独设。
- **在 iOS 设备上远程登录**（Swipt）：账号绑定了经 [Swipt](https://github.com/swipt-automation/swipt) 托管的 iPhone 后（`cca ios bind 工作 "iPhone 1"`，或者配置控机 SSH / 外部设备解析程序 `cca ios setup`；同一个邮箱的 Claude、ChatGPT、Gemini 账号共用），运行 `cca login 工作`（或带 `--ios`，App 账号页的「iOS 登录」里也能点）就会自动唤醒并解锁对应的 iPhone，`@icloud.com` / `@me.com` / `@mac.com` 账号在 Safari 打开登录页，其余邮箱在 Chrome 打开登录页，完成授权后自动取回授权码交给本机的 `claude` / `codex` / `agy`，最后清空手机剪贴板并锁屏。登录时从头到尾看得到手机的实时画面（Mac App 里在登录自己的窗口里，主窗口照常能用；命令行下在本机的浏览器里打开；要控机上在跑 `swipt-server hub`，不想看用 `cca ios setup --screen off` 关掉）：cca 操作的时候只能看；遇到人机验证或两步验证时 cca 不碰验证码，停下来让你直接在画面里点按、输入，做完再接着走。脚本停在没见过的一页时，可以请你的一个 Gemini 账号看着手机屏幕接着做（会问用哪个；它看得到的登录页、信箱会发给 Google，`cca ios setup --helper off` 是不用）。Linux 服务器上配好控机 SSH 后也一样能直接登录。用哪台手机也可以由 Team 指定（见「Team」）。
- **客户端更新**：App 的「客户端更新」页检查 Claude、ChatGPT、Gemini 桌面 App 和 Claude Code、Codex、Antigravity（`agy`）的新版本，验过签名、你确认以后再装。

## Team

Team 是一组设备加一份配置：用哪些账号、每个账号走哪个节点。建 Team 的设备是管理员，给每台设备发一个邀请链接；设备加入以后，Team 给的账号自动加进来，出口照配置固定。想让自己的几台设备之间同步账号，也是自己建一个 Team。

- **加入**：在 App 的「共享与同步」里点「粘贴邀请链接…」，或者运行 `cca team join`。一个邀请只能加入一台设备。
- **别名**：Team 给的账号带着管理员起的别名，在这台设备上改了就照你的。想改回去，在 App 账号页的「…」里点「恢复默认别名」，或者运行 `cca rename 别名 --team`（所有账号一起：`cca team reset-aliases`）；允许了远程管理的 iPhone 上也能改回（账号页、那台电脑一组的「⋯」）。一个账号在几个 Team 里都有别名时先问用哪个 Team 的，以后跟着它改。
- **Team 不再分配的账号**：Team 加进来的会自动移出账号列表（登录信息仍保留，重新分配时无需再次登录）；这台设备原本就有的暂时留在账号列表中，由你决定删除还是保留（删除和 `cca rm` 一样，会退出登录、删掉登录凭证和浏览器资料，共享的会话和记忆不受影响）——终端在 `cca team sync`、退出 Team 之后和选账号之前问，App 在页顶的提示条里问，允许远程管理的 iPhone 在账号页里问，也可以随时运行 `cca team dropped`。Team 给的账号按 Team 的列表排在一起，默认别名按这个顺序编号，Team 增减账号时跟着重新编号。
- **额度互相同步**：Team 给的 Claude、ChatGPT、Gemini 账号，哪台设备查到了额度，就自动给别的设备。没登录这个账号的设备上，App、配对的手机、`cca ls` 和 `cca usage` 里一样看得到（App、手机和 `cca usage` 写着是在哪台设备上、多久以前查的）；这时「刷新用量」是从 Team 拿最近查到的那一份。
- **自己建一个**：
  1. 运行 `cca team new 名字`（App 里是「新建 Team…」），这台设备就是管理员；
  2. 把它的同步服务器部署到一台 Linux 云服务器上：`cca team deploy 名字 root@服务器`，再在云服务商的安全组里放行它最后列出的端口。没有服务器的话，`cca team hosted 名字` 带你部署到托管平台 Railway（这种不给远程会话做中转）；
  3. 给每台设备发邀请：`cca team invite 名字 设备名`。邀请链接就是那台设备的密钥，像密码一样私下发，别贴到群里。
- **入口**（有设备连不上服务器时）：有的设备连不上 Team 的服务器、却连得上另一台机器时，在那台机器上装一个「入口」：`cca team entry 名字 add root@那台机器`（App 里是 Team 的「入口」那一块的「添加入口…」）。入口只转发连接、看不到内容，它自己要连得上服务器；各台设备自己挑连得上的地址，同步配置和用量、接远程会话都照常，配对的手机也一样。已经连不上服务器的设备收不到新的配置，在它上面运行一次 `cca team entry 名字 use https://入口:端口`。一个 Team 最多 8 个入口；部署在托管平台上的服务器用不了。
- **登录密码**（在 Mac 上自动填）：管理员可以给 Team 的 ChatGPT、Gemini 账号设登录密码（`cca team password 名字 工具:邮箱`，App 里是 Team 的「登录密码」那一块）。拿到这个账号的 Mac 登录它时，cca 在它专属的 Chrome 里把密码填好、提交（Gemini 登录完的授权码也自己接住，不用贴）；运行 cca 的终端要在「系统设置 › 隐私与安全性 › 辅助功能」里允许。密码会到每台拿到这个账号的设备上：只把账号给信得过的设备。
- **登录用的 iPhone**（要 Swipt）：管理员可以指定 Team 的账号在哪台 iPhone 上登录（`cca team ios 名字 邮箱 设备名`），把怎么连那些 iPhone 也写进 Team（`cca team ios 名字 --from-here` 照这台机器上 `cca ios setup` 配好的，`--host` 一项项填；App 里是 Team 的「登录用的 iPhone」那一块）。拿到账号的设备不用再配，登录时就照它：连那台 Mac 用的 SSH 私钥也能放进 Team（`cca team ios 名字 --ssh-key 私钥文件`，放以前会问你），新设备不用自己备，第一次连时自动把那台 Mac 的主机密钥记进 `~/.ssh/known_hosts`。这把私钥每台拿到账号的设备都有、都能登录那台 Mac，移除设备收不回来，最好专门生成一把；不放的话各台设备用自己的 SSH 密钥。Swipt 的令牌不在 Team 的配置里。连不上的照平常在浏览器里登录。Team 写了外部设备解析程序的，把它放在那台 Mac 上最省事（`cca team ios 名字 --resolver 路径 --resolver-over-ssh on`）：各台设备登录时经 SSH 用它，不用各自装；不这样写的话它在各台设备上运行，每台都要装，同意过才用（登录时会问，也可以先 `cca ios import`）。
- 服务器上存的是密文，看不到邮箱、登录、key 和配置的内容；它只看得到设备名、公网 IP、开着几个会话这类信息。
- 全部用法：`cca team help`。

## 安全吗

- **不碰登录凭证**：登录由 Claude Code、Codex、Antigravity（`agy`）自己完成、自己保存。cca 不保存、不转发登录凭证，也不碰用来访问的 token，只读出登录的邮箱和套餐，核对登录的是不是这个账号。只有一个例外：Antigravity App 只认它自己的那个登录文件，打开它时 cca 把 `agy` 存在这个账号目录里的登录文件原样拷一份给它，放在同一个账号目录里、只有你能读，不发到别处。查用量也是让它们自己去查，不发消息、不耗额度。
- **密码和 key**：路由器密码只用一次，不保存。第三方 API 的 key 存在钥匙串里（Linux 上是只有你能读的文件），不出现在命令行参数和环境变量里。
- **启动前检查**：
  - 出口在服务商不支持的地区时直接停下（比如中国大陆；香港只有 Gemini 能用）；
  - IP 纯净度太低时先问你；DNS / WebRTC 可能泄露时提示一句；
  - 登录成了别的邮箱，或者共享的 `~/.claude/settings.json` 里写了会让账号串号的配置（比如 `ANTHROPIC_BASE_URL`、代理）时不启动，并说清楚是哪几项，`cca settings fix` 能帮你去掉；shell 里 export 的同类变量，启动时直接不带进去。
- **设备标识分开**：每个账号有自己固定的客户端设备标识，重新登录、改别名、换节点都不变。浏览器和硬件层面的特征不在它管的范围里。
- **只装签了名的版本**：安装和自动更新都会校验发布签名。

## 更新和卸载

- **自动更新**：cca 每天在后台检查一次，下次启动时换上新版本，App 也跟着更新。`cca update` 马上更新，`cca update --rollback` 退回上一版，`cca update off` 关掉自动更新。
- **测试版**：在 [Releases](https://github.com/rivia7/claude-accounts/releases) 里标为 Pre-release，不会自动装；想试的话运行 `cca update X.Y.Z-beta.N`。
- **私有版**：维护者的私有仓库发布的版本（版本号多一段编号，像 3.8.13.1）。有能读它的 GitHub 令牌时运行 `cca update private`（或者在 App 的设置里「cca 版本」一节）换过去，以后从私有仓库自动更新；`cca update public` 换回公开版。令牌存在钥匙串里（Linux 上是只有自己能读的文件），只发给 GitHub。
- **卸载**：先退出各账号的桌面 App 和专属的浏览器、退出 cca App、结束远程会话（不然它会停下、什么都不动），再运行 `cca uninstall`。它先列出要做的事，你确认以后：各账号退出登录、清掉路由器上的配置、删掉 cca 和 `~/.cca`；删之前把配置备份到 `~/cca-backup-日期.tar.gz`（不含登录凭证和浏览器资料：要留着浏览器的登录状态，先用 `cca browser export` 导出）。你原来的 `~/.claude`、`~/.codex`、`~/.gemini` 和 `claude`、`codex`、`agy` 命令都不动。

## 常见问题

**怎么接着以前的会话？换了账号呢？**
运行 `cca resume`，从列出来的里面选一个（Claude Code、Codex、Antigravity 的都有，近 30 天的）；知道会话 ID 的写上：`cca resume <会话 ID>`。cca 在它原来的文件夹里、用它原来的账号接着；想换一个账号，后面加上 `@另一个账号`；原来的账号没有了（像 Team 不再分配），会让你选一个。在 App 的「会话与评审」里点开一个会话，也有「续接」和「换个账号续接」。

也可以用各个工具自己的办法，在同一个项目目录里运行：
- Claude Code：`cca @另一个账号 --resume <会话 ID>`，会话 ID 在退出时会打印出来；
- Codex：`cca codex @另一个账号 resume`，再从列出来的会话里选。选中别的账号的，会分叉出一份接着做，原来的不动；
- Antigravity：`cca agy @另一个账号 --continue`，接着最近的那个对话。

**关掉 App 的窗口，它还在运行？**
是的。cca App 平时待在屏幕顶上的菜单栏里，用量照常更新，自带的代理也不停。要彻底退出，点菜单栏图标里的「退出」。

**提示“端口不通”（App 里是“端口无法连接”）怎么办？**
在 App 里点工具栏的「同步路由器」；命令行里运行 `cca router status` 看路由器上的端口，`cca router sync` 重新同步。

**提示出口纯净度低怎么办？**
运行 `cca edit`，给这个账号换一个节点。

**为什么第一次要重新加载 OpenClash / ShellCrash？**
要在路由器上给账号建一组端口（每个账号一个，8 个一组）。之后只要账号不超过 8 个、可选节点没变，加账号、换节点都不用再加载；真要加载时 cca 会先问你。

**OpenClash / ShellCrash 升级以后还能用吗？**
能。cca 在路由器上的文件放在 `/etc/cca`，升级、重装以后会自动补回去。

**能从 Releases 页面下载 cca App 吗？**
别用浏览器下载 `cca-app.zip`：App 没有经过苹果公证，会被系统拦下。用 `cca gui` 安装，它会校验签名。

## 开发

`cca` 是一个 bash 脚本，后面接着 Rust 写的辅助程序（源码在 `cli/`，Team 的同步服务器也在里面：`cli/src/server/`）；`macos/` 是 SwiftUI 写的 cca App，`server/` 放同步服务器的安装脚本和线上格式说明。

- 全流程回归：`bash tests/regress.sh`（只在 macOS 上跑，路由器、claude、GitHub 全是假的，不联网；默认只用三分之一的核，12 核的 Mac 上约 15 分钟，`JOBS=12` 把核全用上约 5 分钟）；小改动用 `bash tests/regress.sh --changed`，只跑这次的改动碰得到的
- Linux 上的测试：`bash tests/linux.sh`（要联网）
- 辅助程序：`cd cli && cargo build --release --locked && cargo test --locked`
- cca App：`bash macos/build.sh`、`bash macos/test.sh`（只要苹果的命令行工具，不用 Xcode）
- 开发文档：[CLAUDE.md](CLAUDE.md)、[docs/dev/](docs/dev/)、[macos/PROTOCOL.md](macos/PROTOCOL.md)、[server/README.md](server/README.md)

## 许可证

[MIT](LICENSE)
