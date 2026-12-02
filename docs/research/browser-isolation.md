# 按账号隔离浏览器环境：参考 AdsPower 的调研

2026-12-02 调研。流程：5 个搜索方向，抓取 15 个来源，每条说法 3 票对抗核验（2 票否决即删）。

## 结论

可以参考 AdsPower 的思路做「每个账号一个开关」的浏览器隔离，但不建议照搬它的核心做法：改 Canvas、WebGL、Audio、UA 这类指纹。

- 用 JS 或扩展改的指纹，CreepJS、Castle 这类检测能稳定识别。
- 指纹改得互相对不上，本身就是机器人信号：只靠一致性规则，就能把逃过检测的比例降低约 45–48%。
- Google 登录明确不接受被自动化控制的浏览器、无头浏览器、冒充别的浏览器的 UA 和不安全的扩展；OpenAI 也把 VPN、扩展、非标准浏览器设置列为验证码变多的原因。

推荐路线：继续用原版 Chrome，每个账号一个独立的 `--user-data-dir`，人手动登录。开关只管不会造成指纹矛盾的几项：走本账号的出口、WebRTC 不走代理之外的 UDP、时区和语言跟出口一致。在内核里改指纹的方案（fingerprint-chromium、Camoufox）最多做成默认关闭的实验项。

## cca 现在已经做到的

AdsPower 里风险最小、作用最大的几项，cca 已经有了；缺的主要是时区和语言跟出口一致。

| 隔离项 | cca 现状 | 位置 |
| --- | --- | --- |
| 独立的浏览器资料目录 | 登录用的 Chrome 每个账号一份 `--user-data-dir` | `cca` 打开登录浏览器处（`--user-data-dir="$ACC_CHROME_DIR"`） |
| 走本账号的出口 | `--proxy-server` 指向账号的端口；路由器模式下本来就按设备走节点 | 同上 |
| WebRTC 不绕过代理 | `--webrtc-ip-handling-policy=disable_non_proxied_udp` | 同上 |
| 桌面 App 多开 | Claude App 每个账号一份资料目录，整个实例走账号的端口 | `cca` 桌面 App 多开（docs/dev/desktop.md） |
| 泄露检测 | DNS / WebRTC 泄露检测（`cca check`、启动前的 `preflight`） | `leak_start`、`preflight`（docs/dev/network.md） |
| 设备标识 | 每个账号的 `device.json` | 账号目录（docs/dev/isolation.md） |
| 时区、语言跟出口一致 | 没有 | — |
| Canvas、WebGL、字体等指纹 | 没有，同一台 Mac 上各账号一样 | — |

## AdsPower 怎么做：没有可核验的一手资料

关于 AdsPower 自身的说法，这次一条都没通过核验。SunBrowser / FlowerBrowser 内核改了哪些 API、profile 怎么存、每个 profile 怎么绑代理，都只有它自己的营销博客和第三方代理商的文章（[AdsPower 博客](https://www.adspower.com/blog/how-adspower-builds-browser-fingerprints)、[Facebook 指纹设置](https://www.adspower.com/tc/blog/facebook-adspower-fingerprint-setup)、[gproxy](https://gproxy.net/de/blog/adspower-podklyuchenie-i-upravlenie-proksi/)）。

下文对「内核级改指纹」的描述，来自做法相近的开源项目，不代表 AdsPower 的实际实现。

## 开源和自建方案

不买商业产品也能自建内核级的指纹修改，但能力只能凭项目自述判断，没有独立测过，维护成本只能定性看。可信度：中（3-0 通过）。

| 方案 | 怎么改 | 限制 |
| --- | --- | --- |
| [fingerprint-chromium](https://github.com/adryfish/fingerprint-chromium/releases) | 一个 `--fingerprint` 种子统一生成随机值；148 版起 `navigator.deviceMemory` 取 8、16 或 32；144 版起 GPU / WebGL 参数从真实显卡的参数组里按种子挑 | 要跟着 Chromium 大版本重编；发版节奏的说法被否决，没有可靠数据 |
| [Camoufox](https://github.com/daijro/camoufox) | 在浏览器的 C++ 层改值，页面读到的就是原生值；toString 和属性描述符看起来是原生的，worker、iframe 里也一样。传入 `proxy=` 和 `geoip=True` 时，把 WebRTC 的 ICE candidate、SDP、`getStats()` 改写成代理 IP，时区、语言、Intl、地理位置跟 IP 所在国家一致 | 只能装成 Firefox，能从 SpiderMonkey 引擎的行为认出来；同一台机器上所有身份报同一块 GPU；README 自己承认能被检测 |
| JS 注入、扩展、Playwright / CDP 的 init script | 运行时覆盖 API 的返回值 | 能被稳定检测（见下一节）；用自动化驱动登录还违反 Google 的浏览器要求 |

要注意：「时区和语言跟出口一致」在 Camoufox 里也不是自动的，要调用方显式开启。

## 改指纹能不能被认出来

能。指纹改得互相对不上，比不改更显眼；IP 所在地和时区不一致就是一条现成的机器人规则。可信度：高（3-0 通过）。

**用 JS 或扩展改的指纹，三种认法**（[Castle](https://blog.castle.io/detecting-noise-in-canvas-fingerprinting/amp/)、[CreepJS](https://github.com/h2non/creepjs)）：

1. 画一张已知颜色的 canvas 再读回像素，值对不上就说明被改过。这一条 2-1 通过：Castle 也说没有万能检测，针对性做的改写能绕过已知颜色的测试。
2. 用 Proxy 改写的原生函数，toString 照样显示 `[native code]`，但 `Object.setPrototypeOf(f, f)` 不会像原生函数那样抛出 cyclic __proto__ 错误。这一条在本机 V8 上复现过。
3. CreepJS 专门检测原型链上的「谎言」，把谎言的模式本身当成指纹，连扩展的代码也取指纹。Tor、Brave、Firefox RFP、CanvasBlocker、JShelter 都在它的测试范围里。

**不一致比少见更显眼**（[FP-Inconsistent，arXiv 2406.07647](https://arxiv.org/abs/2406.07647)）：

- 研究者在 DataDome 和 BotD 后面放了一个蜜罐站点，收集了 20 家机器人服务约 50 万次请求。改过的指纹属性常常互相矛盾，或者前后变来变去。
- 只加一致性规则（同一个指纹内部、前后几次请求之间），逃过 DataDome 的比例从 44.56% 降到 23.12%，逃过 BotD 的从 52.93% 降到 29.14%；真人识别正确率 96.84%。
- 7.1 节把「IP 推出的位置和时区不一致」列为规则之一；Tor Browser 的请求因此全部被判为机器人。
- Castle 把「被改过」（而不只是「少见」）的 canvas 值当作机器人或欺诈信号；CreepJS 优先用最难伪造的 API 取指纹。

限定条件：样本是商业刷量机器人，不是 AdsPower 这类反检测浏览器；真人样本只有 2,206 次请求；「比不改更显眼」是推论，研究没有直接测量。没有证据说明 claude.ai、OpenAI、Google 用的就是这些规则。

## 三家登录的风控和浏览器要求

Google 和 OpenAI 都对自动化、扩展和非标准浏览器环境更严；Anthropic 这次没找到可核验的资料。

| 厂商 | 已核验的说法 | 可信度 | 来源 |
| --- | --- | --- | --- |
| Google | 可能拦截：被软件自动化控制的浏览器、装了不安全或不受支持扩展的浏览器、嵌在别的应用里的浏览器。不接受无头浏览器和自动登录；连 accounts.google.com 时要在 UA 里如实表明身份，不能冒用别的浏览器的 UA，不能改写 HTTP 头。违反时会看到「This browser or app may not be secure」 | 高 | [帮助页](https://support.google.com/accounts/answer/7675428?hl=en)、[2020 年开发者博客](https://developers.googleblog.com/2020/08/guidance-for-our-effort-to-block-less-secure-browser-and-apps.html) |
| OpenAI | ChatGPT 的网页版、iOS、Android 用游戏式拼图验证码挡机器人；VPN、浏览器扩展、非标准浏览器设置会让验证码变多 | 中 | [帮助页](https://help.openai.com/en/articles/8184038) |
| Anthropic | 没有核验过的证据（是否用 Cloudflare Turnstile、对指纹浏览器的态度、服务条款怎么写） | — | — |

限定条件：

- Google 怎么执行靠它自己判断，Brave 用和 Chrome 一样的 UA 照样能登录。这些是浏览器要求，不是服务条款；Google 没有点名指纹扩展。cca 现在用原版 Chrome、人手动登录，不受影响。
- OpenAI 的页面没说验证码供应商是谁（比如 Arkose），也没说什么时候弹出；「改过指纹的浏览器属于非标准设置」是推论。

## WebRTC 与代理

即使配了代理，WebRTC 仍可能经 UDP 的 STUN 请求绕过代理，暴露真实的公网出口；cca 的本机代理模式已经用 `disable_non_proxied_udp` 挡住。可信度：中（3-0 通过，来源是一个 [Rust crate 的源码注释](https://docs.rs/stygian-browser/0.14.0/src/stygian_browser/webrtc.rs.html)，但属公认现象）。

- HTTP 代理和多数 SOCKS 代理不转发 UDP；Chrome 的默认策略会直接发 UDP 问 STUN 服务器。局域网 IP 已经被 mDNS 遮住，泄露的主要是公网出口。
- 路由器透明代理（OpenClash）或 TUN 模式下 UDP 也走节点，所以不泄露；只有用浏览器自己的代理设置（内置代理、`--proxy-server`）时需要单独处理。
- cca 已有的 WebRTC 泄露检测可以直接当开关的验收标准。

## 对 cca 的建议

每个账号一个开关，只管不会造成指纹矛盾的几项。这是由上面各节推出的设计建议，没有在真实账号上验证过。

| 项 | 建议 | 理由 |
| --- | --- | --- |
| 独立 `--user-data-dir` | 保持（已有） | 最基本的隔离，没有任何矛盾 |
| 走本账号的出口 | 保持（已有）；本机模式用 `--proxy-server` | 出口是账号身份的一部分 |
| WebRTC | 保持 `disable_non_proxied_udp`，并用现有泄露检测回读核实，失败就停下 | 泄露的是真实公网出口 |
| 时区、语言、Accept-Language 跟出口国家一致 | **新增**，由开关控制；`--lang` 加时区设置，打开后回读核实 | 「IP 和时区不一致」是现成的机器人规则；macOS 上 Chrome 认不认 `TZ` 环境变量要先实测 |
| Canvas、WebGL、Audio 加噪声 | 不做 | 能被认出，而且造成不一致 |
| 伪造 UA、Client Hints、屏幕、硬件并发 | 不做 | 和 Google 的 UA 要求冲突，容易自相矛盾 |
| JS / 扩展注入 | 不做 | CreepJS 能认出；Google 拦不安全的扩展 |
| Playwright / CDP 驱动登录 | 不做 | Google 拦被自动化控制的浏览器 |
| fingerprint-chromium / Camoufox | 最多是默认关闭的实验项，界面写明风险 | 维护成本高，和 Google 登录要求冲突 |

三端（命令行、Mac App、iPhone 远程管理）都要能看到和切换这个开关。开关的默认值（默认关，还是新账号默认开）待定。

下一步：先在本机实测 macOS 上原版 Chrome 能否按账号设时区和语言，再写设计。

## 局限、被否决的说法和待解问题

最大的空白是：三家会不会用同一台 Mac 上各 profile 一样的 Canvas / WebGL / 字体指纹把多个账号关联起来，这次没有资料能说清。

**局限**

- 报告里对 AdsPower 的描述都来自同类开源项目，不是 AdsPower 的一手资料。
- fingerprint-chromium 和 Camoufox 的能力都是项目自述，没有独立测过能不能被检测。
- Google 的浏览器要求部分来自 2020 年的博客，执行尺度靠 Google 自己判断。
- FP-Inconsistent 的数据收集于 2023 年，对象是商业刷量机器人和一个蜜罐站点，不是这三家厂商的实测。
- 「对 cca 的建议」是推断；WebRTC 策略和时区参数在 macOS 原版 Chrome 上的实际效果要先实测。

**被否决的说法（不要引用）**

| 说法 | 投票 | 来源 |
| --- | --- | --- |
| fingerprint-chromium 每 1–3 个月跟一次 Chromium 大版本，最新 150.0.7871.186 | 0-3 | [releases](https://github.com/adryfish/fingerprint-chromium/releases) |
| Camoufox 不给 canvas 加噪声，像素来自真实 GPU | 0-3 | [Camoufox](https://github.com/daijro/camoufox) |
| 所有反指纹浏览器（AntiDetect、Fraudfox、Mimic）都能被唯一识别 | 0-3 | [NSF 论文](https://par.nsf.gov//servlets/purl/10170538) |
| 一行 JS 就能发现注入，常见 webkit / moz 前缀并存、64 / 32 位矛盾 | 1-2 | [NSF 论文](https://par.nsf.gov//servlets/purl/10170538) |
| Mimic 因 ANGLE 和 Accept-Language q 值（0.8）被识别 | 0-3 | [NSF 论文](https://par.nsf.gov//servlets/purl/10170538) |

**待解问题**

- claude.ai、ChatGPT、Google 登录时实际收集哪些浏览器信号（Turnstile、Arkose、reCAPTCHA Enterprise）？会不会拿同一台 Mac 上一样的指纹关联账号？
- macOS 上原版 Chrome 能否按 profile 设时区（`TZ`、`--lang`、企业策略），不改 JS 就让 Intl 时区和 Accept-Language 跟出口一致？
- AdsPower SunBrowser 具体改了哪些 API，怎样保证 UA、Client Hints 和内核版本一致？
- Anthropic、OpenAI 的服务条款怎样看待用指纹浏览器管理多个账号，被发现会怎样处置？

## 来源

| 来源 | 类型 |
| --- | --- |
| [FP-Inconsistent（arXiv 2406.07647）](https://arxiv.org/abs/2406.07647) | 一手：论文 |
| [Castle：Detecting noise in canvas fingerprinting](https://blog.castle.io/detecting-noise-in-canvas-fingerprinting/amp/) | 一手：反欺诈厂商技术文章 |
| [CreepJS](https://github.com/h2non/creepjs) | 一手：项目 README |
| [Google 帐号帮助：浏览器不安全](https://support.google.com/accounts/answer/7675428?hl=en) | 一手：官方帮助页 |
| [Google 开发者博客 2020-08](https://developers.googleblog.com/2020/08/guidance-for-our-effort-to-block-less-secure-browser-and-apps.html) | 一手：官方博客 |
| [OpenAI 帮助：验证码](https://help.openai.com/en/articles/8184038) | 一手：官方帮助页 |
| [fingerprint-chromium releases](https://github.com/adryfish/fingerprint-chromium/releases) | 一手：项目自述 |
| [Camoufox](https://github.com/daijro/camoufox) | 一手：项目自述 |
| [NSF 论文（反指纹浏览器检测）](https://par.nsf.gov//servlets/purl/10170538) | 一手：论文（相关说法均被否决） |
| [stygian-browser webrtc.rs](https://docs.rs/stygian-browser/0.14.0/src/stygian_browser/webrtc.rs.html) | 二手：源码注释 |
| [AdsPower：How AdsPower builds browser fingerprints](https://www.adspower.com/blog/how-adspower-builds-browser-fingerprints) | 博客（未核验） |
| [AdsPower：Facebook 指纹设置](https://www.adspower.com/tc/blog/facebook-adspower-fingerprint-setup) | 博客（未核验） |
| [gproxy：AdsPower 代理设置](https://gproxy.net/de/blog/adspower-podklyuchenie-i-upravlenie-proksi/) | 博客（未核验） |
| [Anti-detect browser benchmark](https://ianlpaterson.com/blog/anti-detect-browser-benchmark-patchright-nodriver-curl-cffi/) | 博客 |
| [Scrapfly：CreepJS](https://scrapfly.io/blog/posts/browser-fingerprinting-with-creepjs) | 博客 |
