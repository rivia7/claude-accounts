# cca: several Claude, ChatGPT and Gemini accounts on one Mac

[中文](README.md) | **English**

Got more than one Claude account (say, a personal one and a work one)? cca keeps them apart on the same Mac: each account signs in on its own and always goes online through its own fixed network exit, while your chat history, memory and settings stay shared. Switch accounts and keep working: no signing out and back in, no accounts getting mixed up. ChatGPT accounts (OpenAI's Codex) and Gemini accounts (Google's Antigravity) work the same way.

> **Note:** cca's command line and app are in **Simplified Chinese** only for now. Button names below are quoted in Chinese, with the English meaning in parentheses.

![The cca app's overview: one card per account, showing which are in use, out of quota or signed out (demo data)](docs/images/overview.png)

## What it does

- **Separate sign-ins**: every account has its own login, and they don't affect each other. Works with Claude Code, Codex and Antigravity (`agy`) in the terminal, the Claude and ChatGPT desktop apps and the Antigravity App, and the web (each account gets its own browser).
- **Separate network exits**: each account always goes online through the proxy node you choose, so exit IPs never mix. At home it goes through your router; away from home cca switches to its built-in proxy.
- **Shared work**: chat history, memory, settings, skills, plugins and MCP servers are shared by all accounts. Switch accounts in the middle of a task and carry on.
- **Usage at a glance**: how much of each account's 5-hour and weekly quota is used, and when it resets. The app also nudges you to use accounts whose weekly quota resets soon with plenty left.
- **Checks before launch**: where the exit is, how clean the IP is, whether the right account is signed in. If something is wrong, cca stops or asks you first.
- **Third-party APIs as accounts**: any service compatible with the Anthropic API, with its URL and key, can sit next to your official accounts.

## What you need

- A Mac. The app (cca App) needs macOS 26 or later; older macOS versions and Linux use the command line.
- Google Chrome: sign-ins and the web version open in it, with a separate profile for each account. Without it, cca walks you through installing its dedicated browser, CCA-Chromium (Macs with Apple silicon).
- A network exit for your accounts, i.e. the IP address websites see for that account. cca doesn't provide proxies; bring your own, any one of these (not needed if you only use third-party API accounts over a direct connection):
  - a router at home or in the office running **OpenClash** or **ShellCrash** (a "side router"), with SSH enabled. ShellCrash needs version 1.9 or later with the Meta (mihomo) core, plus ruby on the router (`opkg install ruby ruby-yaml`; OpenClash ships with it);
  - a proxy of your own: `socks5://…`, `http://…`, or a vmess, vless, ss, trojan, hysteria2 or tuic share link;
  - an invite link from a Team admin (the Team provides the nodes).
- No `claude`, `codex` or `agy` command yet? No problem: cca can install them with the official installers (in the app, click a button such as 「安装 claude 命令…」 (Install the claude command…) on the account page; on the command line, cca offers when one is needed).

## Install

Open Terminal, paste this line and press Return:

```sh
curl -fsSL https://github.com/rivia7/claude-accounts/releases/latest/download/install.sh | bash
```

- **macOS**: when it finishes, the cca App opens. Set it up as described in the next section. On macOS versions before 26, or if the app couldn't be installed, cca asks its questions in the terminal instead (see "Setting up in the terminal" below).
- **Linux**: right after installing, the same command asks a few questions in the terminal; just answer them (see "Setting up in the terminal" below).
- If the installer asks whether to add `~/.local/bin` to your PATH, say yes; then open a new terminal tab (on Linux, log in again) before typing `cca`.
- Already installed? Running the line again repairs or reinstalls cca; your accounts and settings are kept.

<details>
<summary>Want to verify the signature yourself first?</summary>

```sh
curl -fsSL -o /tmp/cca     https://github.com/rivia7/claude-accounts/releases/latest/download/cca
curl -fsSL -o /tmp/cca.sig https://github.com/rivia7/claude-accounts/releases/latest/download/cca.sig
echo 'cca-release ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICxClUySZa2aVx7s6HRzufgJ49ad44smTnmkzDI/Osex' > /tmp/cca.allowed
ssh-keygen -Y verify -f /tmp/cca.allowed -I cca-release -n cca-release -s /tmp/cca.sig < /tmp/cca
bash /tmp/cca install --gui    # on Linux, leave out --gui
```

Release key fingerprint: `SHA256:/JDnxJ7oMpg5H5K8rBbhsRo6sKoL65IaVLtQGeGrIZQ`. The one-line installer runs the same check.

</details>

## First-time setup

The first time you open the cca App, a welcome card sits at the top of the overview. Click 「开始配置」 (Start setup), or 「先看看怎么配置」 (See how it works) if you'd like a walkthrough first:

![First launch: click 「开始配置」 (Start setup)](docs/images/welcome.png)

Setup takes three steps. You can stop at any point and continue later from the overview:

1. **Do you have a Team invite link?** If not, choose 「否」 (No) and use just your own accounts.
2. **How should this Mac get your accounts online?**
   - **「路由器」 (Router)**: enter the router's address and its root password once (used only to install a login key, never saved), then tick the nodes your accounts may use. The first time, OpenClash / ShellCrash has to reload its configuration, which takes about 20 seconds and briefly drops new connections on your local network; cca asks before doing it;
   - **「没有路由器」 (No router)**: use cca's built-in proxy. In the next step, when you pick the account's exit node, choose the last item, 「自定义代理…」 (Custom proxy…), and paste your proxy;
   - **「先跳过」 (Skip for now)**: set it up later from the 「＋」 button in the toolbar. Without a router or a Team, you'll still need to paste a proxy when you add an account.

   <img src="docs/images/network.png" width="528" alt="Step 2: how this Mac gets your accounts online (demo data)">

3. **Add an account**: pick which kind (Claude, ChatGPT or Gemini; you can add one before its command is installed and install it from the account page later), then enter its email, an optional alias, and pick an exit node. To add more accounts later, use the 「＋」 button in the toolbar.

A newly added account isn't signed in yet: click its card in the overview to open the account page, then click 「登录…」 (Sign in…). cca opens a terminal window and the sign-in page in that account's own browser, with the email already filled in; follow the prompts. Once signed in, the account page shows usage and the network exit, and buttons such as 「打开 Claude App」 (Open Claude App), 「网页版」 (Web) and 「终端」 (Terminal) get you going:

![Account page: quota and the everyday buttons (demo data)](docs/images/account.png)

At the bottom left of the app, 「新手教程」 (Tutorial) walks you through each page with pictures.

**Setting up in the terminal** (`cca install`): on a machine with a working direct connection, it asks whether to set up a router (address, root password, which nodes to allow) and then adds your first account (pick which kind first: Claude, ChatGPT or Gemini; if its command isn't installed yet, it offers to install it); on a server without one, it uses cca's built-in proxy instead, first asking for a Team invite link and, if you have none, for a proxy of your own. On a Mac's command line, the first time you use an account (`cca @alias`), cca opens that account's own Chrome window so you can sign in.

## Everyday use

Type `cca` in a terminal, pick an account and press Return; Claude Code starts with that account:

```text
选择 Claude 账号    ↑↓ 移动 · 回车确认 · 数字键直接选 · q 退出

  ❯ 工作   work@example.com   已登录     US-A   5h 13% · 周 41%   · 上次使用
    个人   me@example.com     未登录     US-B
    kimi   api.example.com    API        直连
    ＋ 添加新账号
    ＋ 添加第三方 API 账号
    退出
```

<sub>In the menu: 选择 Claude 账号 = choose a Claude account; ↑↓ 移动 · 回车确认 · 数字键直接选 · q 退出 = ↑↓ move · Return select · number keys jump · q quit; 已登录 / 未登录 = signed in / not signed in; 周 = week; 直连 = direct; 上次使用 = last used; ＋ 添加新账号 = add an account; ＋ 添加第三方 API 账号 = add a third-party API account; 退出 = quit.</sub>

The cursor starts on the account you used last, so most of the time you just press Return. Common commands (`work` is an account's alias here):

| To… | Run |
| --- | --- |
| Start with a particular account | `cca @work` (its alias, email, or the first few letters) |
| Add an account | `cca add` |
| See every account's usage | `cca usage` |
| List all accounts | `cca ls` |
| Open the account's web version | `cca web work` |
| Open the account's Claude App | `cca app work` |
| Rename an account | `cca rename work new-alias` |
| Switch nodes, edit the account list | `cca edit` |
| Sign in again | `cca login work` |
| Check every account's exit | `cca check` |
| Remove an account | `cca rm work` |
| Open the app (installs it if needed) | `cca gui` |
| See all commands | `cca help` |

**ChatGPT and Gemini accounts** work the same way: put `codex` or `agy` in front, or use the shortcuts `cxa` and `aga`:

```sh
cca codex add     # add a ChatGPT account (Codex)
cxa @work         # start codex with that account (cxa = cca codex)
cca agy add       # add a Gemini account (a Google account)
aga @work         # start agy with that account (aga = cca agy)
```

## More features

- **Third-party API accounts**: run `cca add api` and enter the API URL (the `ANTHROPIC_BASE_URL` from your provider's docs), the API key and, optionally, a model; then choose a direct connection or a node. Keys are stored in the macOS Keychain; change one with `cca key <alias>`. For Codex, use `cca codex add api` (the service must support OpenAI's Responses API).
- **One desktop app per account**: `cca app work` opens the Claude App with that account's own profile and exit, `cca codex app work` does the same for the ChatGPT App, and `cca agy app work` opens the Antigravity App (Google's agent desktop app) for a Gemini account. cca also puts a launcher for each account in `~/Applications` (for example "Claude work" or "Antigravity work"), so Launchpad and Spotlight find them too. Your usual app is not affected. The Antigravity App uses the sign-in from `cca agy login`, so don't sign in again inside the app; when its agent needs a web page, use the app's own browser: cca closes any other browser it opens that doesn't go through the account's exit. Google's Gemini desktop app can't be opened per account yet (cca has no way yet to give it its own sign-in and exit per account), so use the web version (`cca agy web work`).
- **A browser per account** (Mac only): the web apps and sign-ins open in Google Chrome with a separate profile for each account, so sign-ins, bookmarks and history stay apart, for as many accounts as you like.
  - **Dedicated browser**: to have websites always see the same computer, even when you move to another Mac, switch an account to the dedicated browser, CCA-Chromium: on the app's account page, pick 「换成独立浏览器…」 (Switch to the dedicated browser…) under 「更多」 (More) in the 「浏览器」 (Browser) section, or run `cca browser setup work`. The first time it downloads the browser (about 150 MB, shared by all accounts), and your sign-ins come along; the free plan needs no sign-up and covers 3 accounts. New versions install themselves in the background: open windows are left alone, and an account uses the new one the next time you open it. To keep an account on the version it has now, run `cca browser kernel auto off work`, or turn off 「自动更新内核」 (Update the browser automatically) under 「更多」 (More).
  - **Plans**: pick one by how many accounts use the dedicated browser; devices are unlimited. Free covers 3, Pro 20, Max 60 and Ultra 200. The paid plans also have cloud backup (encrypted on your Mac before it is saved; Pro keeps 10 backups per account, Max and Ultra 20), and the free plan doesn't. Paid plans are paid once and never renew by themselves: renewing adds the days to the end, upgrading takes effect at once and keeps the days you had left; after a plan runs out, accounts already turned on still open and you can still restore what you saved to the cloud, but turning on new ones follows the free plan and nothing new is saved to the cloud. `cca team plans` compares them, `cca team upgrade` upgrades or renews (enter an activation code; online payment isn't available yet), and in the app the badge in front of each Team in 「共享与同步」 (Sharing and sync) shows its plan.
  - **The same configuration on every Mac**: the Team sets one configuration for each account with a dedicated browser (what kind of computer it is) and sends it, encrypted, to every Mac that has the account; it is used from the first launch. A browser that already uses its own is never switched silently: the app's account page says it differs from the Team's, one click switches it, and you can switch back later (`cca browser config work` shows it, `cca browser config team work` switches). To choose the Mac model and the macOS version yourself, run `cca browser config set work`, or click 「机型和系统…」 (Model and macOS…) under 「更多」 (More); only combinations that really exist are listed, and when a Team's admin changes them, every Mac that has the account switches the next time it opens the browser.
  - **Back up and move**: `cca browser backup work` keeps a copy on this Mac (caches left out; the newest 5 per account are kept), and `cca browser restore work` switches back to the newest one (or name a backup: `cca browser work` lists them; the current profile is backed up first). To move to another Mac, `cca browser export work <file>` exports the sign-ins, Local Storage and bookmarks into a passphrase-encrypted file, and `cca browser import <file>` on the other Mac brings them in (`cca codex browser …` and `cca agy browser …` for ChatGPT and Gemini accounts). The paid plans can also go through the cloud: `cca browser push work` saves it, and `cca browser pull work` brings it back on another Mac that has the account. Quit the account's browser first. The app's account page does all of this under 「更多」 (More) in its 「浏览器」 (Browser) section, and phones allowed to manage the Mac can back up, restore, switch the configuration or the model, and turn automatic updates and automatic sync on or off. Google ties sign-ins to the device, so Gemini and the like may ask you to sign in once more after an import or a sync to another Mac.
  - **Automatic sync**: on by default for accounts with cloud backup. After you quit an account's browser, its sign-ins, site data and bookmarks are encrypted on your Mac and saved to the cloud; another Mac that has the account switches to the newer copy before it opens the browser (history, settings and extensions stay with each Mac). If two Macs used it at the same time, the Team admin's Mac wins, and the copy that gives way is backed up on its own Mac first. To leave an account out, run `cca browser sync off work` (`--all` for every account), or turn off 「自动同步到云端」 (Sync to the cloud automatically) under 「更多」 (More).
  - **All accounts in one place**: the app's 「浏览器」 (Browser) page lists what kind of computer each account's browser on this Mac shows websites (model, chip, macOS version), where you can change each one and turn its sync on or off; 「全部同步」 (Sync all) syncs every account with the cloud right away, and 「全部备份」 (Back up all) backs them up on this Mac and keeps a separate copy in the cloud (accounts a Team gives are backed up only by the device that created the Team; other devices just sync). In a terminal, that's `cca browser list`, `cca browser sync now --all` and `cca browser backup --all`. On a phone allowed to manage the Mac, that computer's 「⋯」 menu in the overview opens the same page.
- **Away from home**: when the router can't be reached, cca switches to its built-in proxy (a mihomo core) and every account keeps its own node; your system proxy and DNS are left alone. Run `cca local setup` before you leave, or let cca ask the first time you start an account while out. Claude Code sessions, web pages and apps opened at home go through the router: close them when you leave and reopen them with cca.
- **Your own proxy**: bought a static IP or a similar proxy? Run `cca node use work` and paste its link; that account now goes online through it (except accounts whose node a Team has fixed). If you use a router, OpenClash / ShellCrash needs one restart (about 20 seconds) before the proxy works there; cca asks first.
- **Proxy relays**: when an account's node can't be reached directly from here (for example a landing node that only accepts connections from some regions), cca can connect to a relay first and reach the node through it; websites still see the account's own node as the exit. A Team's admin decides which nodes are relays and which nodes go through them (`cca team relay name add node`, with `--cf` for a node behind Cloudflare), and each device picks the one it uses: one of the Team's nodes; a node behind Cloudflare, optionally through preferred IPs (`cca relay speedtest` finds the Cloudflare addresses that are fastest from here, or enter your own with `cca relay ip`); or a direct connection (when your network already reaches these nodes, for example through another VPN). `cca relay` shows which one is in use, `cca relay use node` switches (`direct` for a direct connection), and `cca relay test` measures delays. If you are in several Teams that all send the same node through a relay, that node can only go through one Team's relay: cca asks which Team to prefer, and `cca relay prefer` changes it later. The router and the built-in proxy each keep their own choice; switching relays doesn't drop sessions, while changing preferred IPs or the preferred Team on the router restarts OpenClash / ShellCrash once (cca asks you first). You can also switch relays, choose the preferred Team, run the speed test and measure delays on the app's 「节点分流」 (Node routing) page, and on an iPhone or Android phone, on the 「共享与同步」 (Sharing & sync) page, for a computer that allows remote management. Needs the Meta (mihomo) core.
- **Usage history and cost estimate**: the app shows how much quota your Claude, ChatGPT and Gemini accounts used in each of the last 12 weeks (Gemini's quota comes in several groups, each tracked on its own), and converts the tokens each account used (third-party API accounts included) into US dollars at official API prices, so you can see which accounts work hardest (an estimate, not what you actually pay). Codex's automatic approval reviews (`codex-auto-review`) have no published price, so they are estimated at GPT-6 Luna's price by default; pick another model in the app's settings, in the iPhone's remote management menu, or with `cca cost review`. Claude Code and Antigravity sessions started by cca also show the session's cost estimate so far in the status line (Claude Code adds how much of the context window is in use, in tokens and as a percentage of the model's limit, and how much of the 5-hour and weekly limits is used, and Antigravity adds the context window and the 5-hour and weekly limits), and Codex (0.172 and later) shows this session's cost, context usage and the 5-hour and weekly limits in its footer (older Codex versions only get context and limits there, with the cost in the app and on the iPhone); tools where you set up your own status line (the footer, for Codex) are left as you set them; to hide all this, turn it off under Status line in the app's settings or run `cca cost line off`. The app and the iPhone show that amount for accounts in use and for each remote session. You can also run `cca cost` in a terminal (`cca codex cost` and `cca agy cost` for ChatGPT and Gemini accounts) to see each account's and each model's requests, tokens (input, output, cache read, cache write) and cost estimate; `--days` shows it by day and `--json` prints it for scripts. The app (with details shown) and the iPhone also show the tokens for each week and each model. You can also see what each session cost: 「会话与评审」 (Sessions and reviews), right below Cost in the app's sidebar, lists this Mac's sessions from the last 30 days grouped by Claude Code, Codex and Antigravity (what it is about, which account, which folder, how much; click one for its tokens and models; most recent first by default, or sorted by cost; it is only a usage record, to join a running session use Remote Sessions), on the iPhone tap 「会话与评审」 (Sessions and reviews) on the cost page to see each computer's sessions from the last 14 days, and in a terminal run `cca cost sessions` (`cca codex cost sessions`, `cca agy cost sessions`; `--sort usd` sorts by cost); sessions stay on the computer they ran on and are not synced to your other devices.
- **Model check (suspected downgrades)**: checks whether an account's flagship and second-tier models look downgraded (Fable and Opus for Claude, Astra and Sol for ChatGPT, Carbon and Neon for Gemini). Through the account's own exit, cca gives each series three prompts (write about three hundred numbers) in the same interactive Claude Code, Codex or Antigravity sessions you use, and compares the replies with [lm-detector](https://github.com/Ikaleio/lm-detector)'s reference library to work out how much they look like the series you asked for: below the threshold counts as a suspected downgrade, and the result shows that percentage. Claude, ChatGPT and Gemini each have their own threshold, 60% by default; change it in the app's settings or with `cca fingerprint threshold 70`, and existing results follow the new threshold too. When a series looks downgraded, the status line of Claude Code, Codex and Antigravity sessions started by cca (the footer, for Codex) also starts with a reminder such as 「Opus 疑似降智」 (Opus suspected downgrade). The last result sits next to the usage in the account overview: below the usage bars in the overview of the Mac, iPhone and Android apps, and after the usage in `cca ls` and the account menu in the terminal (for example 「Fable 正常 92% · Opus 疑似降智 22%」: Fable normal 92%, Opus suspected downgrade 22%). Click 「检测模型」 (Check models) under 「模型检测」 (Model check) on the account page, or run `cca fingerprint work` (`cca codex fingerprint`, `cca agy fingerprint`); the iPhone can also ask a computer that allows remote management to run it. Each account takes a few minutes and uses a little quota; only models in the reference library can be recognized. A device checks one account at a time: several accounts wait in line, with a random 1–3 minute gap between them. cca also checks each signed-in official account automatically twice a day, after 6:00 and 18:00, on whichever device is free; the same account can be checked by hand at most once every 2 hours, and the devices in a Team that are signed in to the account share that limit. Accounts a Team gives are checked only on that Team's admin devices, and member devices show the admins' results; within a Team only one device checks at a time, and the others wait their turn. The check conversations are deleted as soon as each prompt is answered, so they don't stay on the computer or count toward the cost estimate or per-session usage.
- **Session limits**: Claude Code, Codex and Antigravity sessions that cca starts on official accounts (in a terminal, remotely, or as teamwork workers) are limited; third-party API accounts are not: at most 10 sessions at once per account; per account, at least 3 seconds between starts and at most 3 starts in 60 seconds; across all official accounts, at most 4 starts in 10 seconds and 12 in 60 seconds. When a start hits one of these, cca says which one (for the start-rate limits also how long to wait; if it's only a few seconds, it waits and then starts). Change these numbers under 「会话限制」 (Session limits) in the app's settings or with `cca session-limits` (for example `cca session-limits max 5`; 0 means no limit, and `cca session-limits default` restores all the defaults); on an iPhone or an Android phone you can change them for a computer that allows remote management. New limits apply to sessions started afterwards; sessions already running are not affected.
- **Remote sessions**: after `cca remote on`, sessions you start in a terminal keep running when the terminal closes or SSH drops; `cca remote attach` brings you back (to step away, press `Ctrl-\` then `d`; a view-only terminal, or one that is reconnecting, also leaves with `Ctrl+C`, and in the app, on the iPhone and on the web page `Ctrl+C` closes a terminal whose session has ended or dropped; otherwise `Ctrl+C` goes to the program in the session as usual). Pair two machines in the same Team (`cca remote pair` / `cca remote join`) to carry on with a session from the other machine. The Team's server relays it, encrypted end to end, so the server can't read it. From the cca app on an iPhone, or from another paired machine, you can also start a new session from a template on this machine, picking which of this machine's accounts it uses (`cca remote template add` creates one, `cca remote allow <phone or machine> launch on` turns it on; on the other machine, run `cca remote launch`). The cca app on an iPhone can also manage this machine: have it check usage right away, tally the cost estimate, turn remote sessions and the status-line amount on or off, rename accounts (or restore their Team aliases) and reorder them, use a ChatGPT account's quota reset, and check accounts' models (`cca remote allow <phone> manage on` turns it on). On a Mac, use the app's 「远程会话」 (Remote sessions) page. In the session list, each session shows its title under its name (the one Claude Code, Codex or Antigravity gives the conversation), so you can tell what each one is doing; you can also give a session an alias (`cca remote rename`, or 「重命名…」 (Rename…) in the app and on the iPhone), and every list then calls it by that name, wherever you changed it. Images can be pasted into a session on another machine too: in `cca remote attach`, Ctrl+V pastes the image on this machine's clipboard; in the app and on the iPhone, paste or drag an image into the terminal. A template can also set the model, the reasoning effort and fast mode (`cca remote template add --model … --effort … --fast on`; Antigravity has no fast mode); anything left unset follows the tool's own settings. On the iPhone you can scroll back through a session with your finger like in an ordinary terminal: sessions started remotely don't switch to the full-screen (alternate) screen, so their output stays in the terminal's own scrollback (for sessions started in a terminal, run `cca remote inline on`, or turn it on in the app's 「远程会话」 (Remote sessions) page); and when you're on the same local network as the machine (the same Wi-Fi), attaching connects to it directly instead of through the server, so typing and scrolling feel quicker (on by default; `cca remote lan off` turns it off; a Mac with its firewall on still goes through the server).
- **Multi-account teamwork**: several accounts work on one job together. Run `cca swarm` in a repository (`cca codex swarm` to lead with a ChatGPT account; on a Mac you can also click 「开协作…」 (Start teamwork…) on the app's 「远程会话」 (Remote sessions) page) and pick the accounts this run may use (Claude, ChatGPT and Gemini accounts all work). Claude Code (or Codex) opens as usual and becomes the lead: it splits the job and starts workers by name from the accounts you picked (at most 4 at a time by default, up to 8 with `--max`), and cca tells it how much quota each account has left. Each worker is that account's own session (its own sign-in, exit and quota), working in its own git worktree and branch in the repository; the lead waits for them, reviews their changes, commits for them and then merges them itself. Workers edit files without asking but stop and wait for you before running commands: join them from 「远程会话」 (Remote sessions) in the app, on the iPhone or on Android to confirm. When an account's quota runs out, its worker stops and hands back to the lead; cca never switches accounts on its own. When the lead exits, the workers end too, and their worktrees, branches and conversations stay (`cca swarm list` shows them, `cca swarm clean` removes what's no longer needed). In 「远程会话」 (Remote sessions), a run's sessions are grouped together, marked lead or worker with what each one is doing; on the iPhone and Android, start a run from a template with 「协作」 (teamwork) set (`cca remote template add … --swarm-allow tool:account,…` on the computer, or tick it in the app's template). Gemini accounts can be workers but can't lead yet (Antigravity doesn't load MCP servers from its launch arguments).
- **Parallel review**: after every turn Claude Code finishes, one ChatGPT or Gemini account that you pick reads through that turn and looks for mistakes, missed changes and work reported as done that isn't. It works in a copy of your project: it can read the code, run tests and write small programs to check something, but it can't change your files; the commands it runs have no network access, and to look something up it uses its own search (Codex) or opens public web pages (Antigravity). Pick the account, the model, the reasoning effort and fast mode under 「并行评审」 (Parallel review) in the app's settings, or run `cca reviewer codex:work` (`cca reviewer agy:work` for a Gemini account, `cca reviewer off` to turn it off; to change the model, for example `cca reviewer --model gpt-6.2-astra --effort high --fast off`; unless you choose, a ChatGPT account uses GPT-6.3 Astra (xhigh, fast mode) and a Gemini account uses Gemini 4 Carbon (high)); on an iPhone or an Android phone you can change it for a computer that allows remote management, and inside Claude Code you can type `/reviewer --effort high` and the like (it changes the setting for every session on that computer). The review runs alongside Claude, so there is nothing to wait for; what it finds is shown in the session, and you choose above the input box whether to pass it to Claude (press 1 to pass it, 2 not to; if you choose neither, you are asked when you send your next message). Claude Code's status line shows the reviewer's model, reasoning effort and account, and whether the last turn had problems; type `/reviewer` to open a window and keep talking with the reviewer (none of it enters Claude's conversation). To see which session was reviewed by whom and how each review turned out, open 「评审导图」 (Review map) on the app's 「会话与评审」 (Sessions and reviews) page (the phones have the same page), or run `cca reviewer log` in a terminal. Off by default: once it's on, each turn's conversation and the code the reviewer reads are sent to OpenAI or Google and use that account's quota. Only Claude Code sessions started after you pick an account have it. Codex and Antigravity sessions can be reviewed too (`cca codex reviewer claude:work`, `cca agy reviewer codex:work`; in the app's settings you pick one for each of the three kinds of session; a Claude account reviews in a Claude Code session it opens in the background, with Opus (high)): what it finds is shown when you send your next message, and it is passed to ChatGPT or Gemini only if you start that message with `+评审`; while you follow such a session in the cca app or on a phone, you can also tap 「交给 …」 (Pass to …) or 「不交」 (Don't pass) above the terminal. The reviewer keeps one conversation going from turn to turn; to make it start over (a new conversation from the next turn, shown the session so far and the last few things it raised), type `/reviewer --new` in Claude Code, start a message with `+重开评审` in a Codex or Antigravity session, or choose 「评审从头开始」 (Start the review over) from the session's menu in the cca app or on a phone. If an Antigravity session uses a Claude model and the reviewer is Claude too, it still reviews and says once that both come from the same company. The 「会话与评审」 page has a short 「并行评审怎么用」 (How parallel review works).
- **The cca app on Android**: open https://github.com/rivia7/claude-accounts/releases/latest/download/cca-android.apk in the phone's browser, then tap the download to install it (Android 8.0 or later; the first time, Android asks whether to let the browser install apps). After pairing it with a computer (on a Mac, click 「和手机配对…」 (Pair with phone) on the app's 「远程会话」 (Remote sessions) page, or run `cca remote pair --web` in a terminal), it does everything this page says the iPhone does: quota, usage history, cost estimates, per-session usage and the review map for each computer's accounts, joining sessions' terminals (pasting images, renaming sessions), starting sessions from templates, and managing the computers that allow it. Done / waiting notifications and quota used up / back notifications don't go through Google's push service: the app receives them itself by staying connected to the Team's server in the background (which is why a notification for it stays in the notification shade). You can put a quota widget on the home screen and, on a tablet, see several terminals side by side; with a hardware keyboard, the iPad's ⌘ shortcuts are Ctrl+Alt here. When an updated cca on your computer brings a new version of the app, the app tells you; installing the new download updates it and keeps your pairings and settings.
- **Done / waiting notifications**: when a Claude Code, Codex or Antigravity session started by cca finishes a turn or needs your confirmation, this Mac shows a notification (set `"popup": false` in `~/.cca/config.json` to turn it off; if your own Claude Code hooks already show one, cca skips that kind). In a remote session these also go to the other machine and the phone attached to it.
- **Linux servers**: install with the same line (x86_64 or arm64, OpenSSH 8.1 or later; if anything else is missing it tells you how to install it) and use the command line. Servers without a working direct connection use cca's built-in proxy. To sign in, `cca login work` prints a command to run on your Mac, which opens the sign-in page there; then paste the code back on the server.
- **Mail helper** (Mac only): forward your accounts' mailboxes to one Gmail address and run `cca mail setup` (it needs a Gmail app password and only reads mail). When a sign-in email arrives, cca acts on it: for a Claude account it opens the sign-in link in that account's Chrome; for a ChatGPT or Gemini account it copies the verification code from OpenAI or Google to the clipboard, so you just paste it on the sign-in page (`cca codex mail …`, `cca agy mail …`). A Team admin can also set a Gmail for each of the Team's accounts (`cca team mail`); devices that get the account use it without setting up their own.
- **Client updates**: the app's 「客户端更新」 (Client updates) page checks the Claude, ChatGPT and Gemini desktop apps, Claude Code, Codex and Antigravity (`agy`) for new versions, verifies their signatures and installs them once you confirm.

## Team

A Team is a group of devices plus one shared setup: which accounts to use, and which node each account goes through. The device that creates the Team is its admin and sends each device an invite link; once a device joins, the Team's accounts appear on it with their exits fixed. To keep your own devices in sync, create a Team of your own.

- **Join**: in the app, open 「共享与同步」 (Sharing & sync) and click 「粘贴邀请链接…」 (Paste invite link…), or run `cca team join`. Each invite works for one device only.
- **Aliases**: the Team's accounts come with the aliases the admin gave them; rename one on this device and your name stays. To go back, choose 「恢复默认别名」 (Restore default alias) in the account page's 「…」 menu, or run `cca rename <alias> --team` (every account at once: `cca team reset-aliases`); an iPhone allowed to manage this machine can do it too (on the account page, or from the machine's 「⋯」 menu). When an account has aliases from several Teams, cca asks which Team's to use and follows that Team from then on.
- **Accounts the Team no longer assigns**: accounts the Team added are removed from the account list automatically (the sign-in stays, so nothing to redo if they come back); accounts that were already on this device stay in the list until you decide whether to delete or keep them (deleting works like `cca rm`: it signs out and removes the credentials and browser data, while shared sessions and memory stay): the terminal asks after `cca team sync`, after leaving a Team and before you pick an account, the app asks in a banner at the top, and an iPhone allowed to manage this machine asks on the account page; or run `cca team dropped` any time. The Team's accounts are listed together in the Team's order, default aliases are numbered in that order, and the numbers follow when the Team adds or removes accounts.
- **Create one**:
  1. run `cca team new <name>` (in the app: 「新建 Team…」 (New Team…)); this device becomes the admin;
  2. deploy the Team's sync server to a Linux cloud server with `cca team deploy <name> root@<server>`, then open the ports it lists at the end in your cloud provider's firewall. No server? `cca team hosted <name>` walks you through deploying to Railway, a hosting platform (servers there don't relay remote sessions);
  3. invite each device: `cca team invite <name> <device>`. The link is that device's key: share it privately, like a password, and never in a group chat.
- **Sign-in passwords** (filled in on Macs): an admin can set a sign-in password for the Team's ChatGPT and Gemini accounts (`cca team password <name> <tool>:<email>`; in the app, the Team's 「登录密码」 (Sign-in password) section). When a Mac that gets the account signs in to it, cca fills in the password in that account's own Chrome and submits it (for Gemini it also picks up the authorization code afterwards, so there's nothing to paste); allow the terminal that runs cca under System Settings › Privacy & Security › Accessibility. Every device that gets the account receives the password, so only give the account to devices you trust.
- The server stores ciphertext and can't see emails, sign-ins, keys or the setup itself. It only sees things like device names, public IP addresses and how many sessions are open.
- For everything else: `cca team help`.

## Is it safe?

- **Your credentials stay with the official tools**: Claude Code, Codex and Antigravity (`agy`) sign in and store their credentials themselves. cca never stores or forwards your credentials and never touches the access tokens; it only reads which email and plan are signed in, to make sure it's the right account. The one exception: the Antigravity App only reads its own sign-in file, so when cca opens it, cca copies the sign-in file that `agy` keeps in that account's folder, unchanged, into the file the app reads; the copy stays in the same account folder, readable only by you, and is sent nowhere. Usage is checked by those tools too, without sending a message or using any quota.
- **Passwords and keys**: the router password is used once and never saved. Third-party API keys are stored in the Keychain (on Linux, in files only you can read) and never appear in command-line arguments or environment variables.
- **Checks before launch**:
  - stops if the exit is in a region the provider doesn't serve (for example mainland China; in Hong Kong only Gemini is available);
  - asks first if the IP's reputation is poor, and warns about possible DNS / WebRTC leaks;
  - won't launch if a different email is signed in, or if the shared `~/.claude/settings.json` contains settings that would mix accounts up (such as `ANTHROPIC_BASE_URL` or a proxy); it names them, and `cca settings fix` removes them. The same kind of variables exported in your shell are simply not passed on.
- **Separate device IDs**: each account keeps its own client device identifiers, unchanged when you sign in again, rename the account or switch nodes. Browser and hardware fingerprints are beyond what this covers.
- **Signed releases only**: both installing and auto-updating verify the release signature.

## Updating and uninstalling

- **Auto-update**: cca checks once a day in the background and switches to the new version the next time it starts; the app follows. `cca update` updates right away, `cca update --rollback` goes back to the previous version, and `cca update off` turns auto-update off.
- **Betas**: marked Pre-release on [Releases](https://github.com/rivia7/claude-accounts/releases) and never installed automatically. To try one, run `cca update X.Y.Z-beta.N`.
- **Private builds**: releases from the maintainer's private repository (one more version part, like 3.8.13.1). With a GitHub token that can read it, run `cca update private` (or use the "cca version" section of the app's settings) to switch; updates then come from the private repository. `cca update public` switches back. The token is kept in the Keychain (on Linux, a file only you can read) and is sent only to GitHub.
- **Uninstall**: first quit each account's desktop apps and browser and the cca App, and end any remote sessions (otherwise it stops without touching anything); then run `cca uninstall`. It lists what it will do; once you confirm, it signs every account out, removes its setup from the router and deletes cca and `~/.cca`, after backing up your configuration to `~/cca-backup-<date>.tar.gz` (credentials and browser profiles excluded: to keep a browser's sign-ins, export it first with `cca browser export`). Your own `~/.claude`, `~/.codex` and `~/.gemini`, and the `claude`, `codex` and `agy` commands, are left alone.

## FAQ

**I switched accounts. How do I continue the conversation?**
In the same project folder, run:
- Claude Code: `cca @other-account --resume <session ID>`; it prints the session ID when you quit;
- Codex: `cca codex @other-account resume`, then pick the session from the list. One that belongs to another account is forked, and the original is left as it was;
- Antigravity: `cca agy @other-account --continue`, which picks up the latest conversation.

**I closed the app's window. Is it still running?**
Yes. The cca App normally lives in the menu bar at the top of the screen, so usage keeps updating and the built-in proxy keeps running. To quit for good, click 「退出」 (Quit) in the menu bar icon's panel.

**It says a port is unreachable (“端口不通”; in the app, “端口无法连接”).**
In the app, click 「同步路由器」 (Sync router) in the toolbar. On the command line, run `cca router status` to see the ports on the router and `cca router sync` to sync them again.

**It says the exit IP's reputation is low.**
Run `cca edit` and give that account another node.

**Why does OpenClash / ShellCrash need a reload the first time?**
cca has to create a set of ports on the router, one per account, in blocks of 8. After that, as long as you stay within 8 accounts and the allowed nodes don't change, adding accounts or switching nodes needs no reload; if one is ever needed, cca asks first.

**Will it still work after OpenClash / ShellCrash updates?**
Yes. cca keeps its files on the router in `/etc/cca` and puts its hooks back after an update or reinstall.

**Can I download the cca App from the Releases page?**
Don't download `cca-app.zip` with a browser: the app isn't notarized by Apple, so macOS will block it. Install it with `cca gui`, which verifies its signature.

## Development

`cca` is a bash script followed by a helper program written in Rust (source in `cli/`, which also contains the Team sync server, in `cli/src/server/`); `macos/` holds the SwiftUI cca App, and `server/` the sync server's install script and wire-format docs. The developer docs are in Chinese.

- Full regression run: `bash tests/regress.sh` (macOS only; fake router, claude and GitHub, no network, about 4 minutes); for small changes, `bash tests/regress.sh --changed` runs only what the change can reach
- Tests on Linux: `bash tests/linux.sh` (needs network)
- Helper program: `cd cli && cargo build --release --locked && cargo test --locked`
- cca App: `bash macos/build.sh`, `bash macos/test.sh` (Apple's command line tools are enough; no Xcode needed)
- Developer docs: [CLAUDE.md](CLAUDE.md), [docs/dev/](docs/dev/), [macos/PROTOCOL.md](macos/PROTOCOL.md), [server/README.md](server/README.md)

## License

[MIT](LICENSE)
