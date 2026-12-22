---
name: new-model
description: 让 cca 支持新出的模型：对照三家官方现在的价格和模型表，把价格表、名单、快速模式、模型检测、供应商开关里过时的改掉，离线试一遍真的 Claude Code，再跑测试。Claude、ChatGPT、Gemini 出了新模型或新版本、官方改了价、下线了旧型号、Claude Code / Codex / Antigravity 能选的模型变了，都用它。维护者说「更新新模型支持」「出了 Opus 5.7」「GPT-6.4 能用吗」「价格表是不是过时了」「折合金额前面怎么有个 ≈」「新模型被说成疑似降智」「检测说参考数据里还没有」时也用它，不用等点名。只是问一个模型多少钱、给某个会话或模板换模型的不用。
argument-hint: "[新模型，比如 claude-opus-5-7、gpt-6.4-sol；不写就先看哪里过时了]"
---

# 支持新模型

大多数新版本，cca 不改也能用：Claude Code 给的是别名，价格表里没有的按同系列估算（金额前面写「≈」），模型检测只认系列。所以这件事主要是核对，真要改的常常只有价格表。

麻烦的是每次总有一两处例外，而且都不报错。2026-12-22 的 Opus 5.6：`opus` 一指过去，模板和评审里开着的快速模式就成了标准速度；检测的参考库还没收录它，四个好好的账号被说成「和要的不一样」。所以照下面的顺序一处处看，别补完价格就停。

参数里写了型号的，先在官方的页上找到它，抄下准确的名字；找不到的不加，告诉维护者。没写的，照第 1 节的「→」往下做。

## 1. 先看哪里过时了

```bash
bash .claude/skills/new-model/check.sh
```

十几秒，只看不改。它比这几样：三张价格表和官方的价格页（逐行）、Codex 和 Antigravity 的名单、默认用的那几个、检测要的模型参考库收了没有、库里有没有检测认不出系列的、Claude Code 有没有没拦的供应商开关。「→」开头的是要看的；一个都没有时退出码是 0。

- 说「读不出来」、一下子少了一大片的，是官方的页换了样子：先改好脚本再往下做，别跳过。
- Codex 那一项照的是这台 Mac 上的 Codex 上次打开时拿到的模型表，后面写着版本号。版本旧了，请维护者更新 Codex、打开一次再比。
- 它看不出来的：快速模式有没有真的用上（第 4 节的脚本看），套餐含不含新模型、官方说明里的限制（第 2 节的页自己读）。

## 2. 查官方的

| 查什么 | 地址 |
|---|---|
| Claude 的标价（快速模式、长上下文也在这页） | `https://platform.claude.com/docs/en/about-claude/pricing.md` |
| Claude 有哪些型号、准确的名字 | `https://platform.claude.com/docs/en/about-claude/models/overview.md` |
| Claude Code 的别名、套餐、思考强度、快速模式、更新记录 | `https://code.claude.com/docs/en/model-config.md`，同一处的 `fast-mode.md`、`changelog.md`、`env-vars.md` |
| Fable 在各种 Claude 套餐里怎么算 | `https://support.claude.com/en/articles/15424964-claude-fable-models-on-your-plan.md` |
| OpenAI 的标价 | `https://developers.openai.com/api/docs/pricing.md` |
| 哪种 ChatGPT 套餐在 Codex 里有哪个模型 | `https://learn.chatgpt.com/docs/pricing.md`、`https://learn.chatgpt.com/docs/models.md` |
| Gemini 的标价 | `https://aistudio.google.com/docs/pricing.md` |
| Antigravity 有哪些模型、哪种套餐有、什么时候上的 | `https://antigravity.google/docs/models.md`、`https://antigravity.google/docs/plans.md`、`https://antigravity.google/docs/changelog`（只有网页） |

- 地址末尾加 `.md` 拿到的是原文，`curl -q -fsSL` 一两秒就下来。WebFetch 慢，给的又是转述，数字别照它抄。
- 只收官方页上写着的价。没写的先不收：Claude、OpenAI 的有同系列的估算兜着，Gemini 的记成没有标价，都比写错强。写错了，各台设备要从头重算两遍。新闻、别的模型的价不算依据。
- 两页说的不一样：价照价格页，哪种套餐有照套餐的页，报告里写出来。套餐的页还没写到新版本：先照同系列的上一版，注明哪天看的、没核实。
- 三家都要看，不只看出了新模型的那一家：`COST_PRICES_DATE` 是给用户看的核对日期，说的是整张表。

## 3. 要改的

### 标价

Claude、OpenAI 的在 `cli/src/cmd/cost.rs`，Gemini 的在 `cli/src/cmd/cost/agy.rs`。怎么算见 `docs/dev/cost.md`。

1. 加一行。几个数的先后写在每张表上面的注释里。同一个系列新的排在前面：测试拿每个系列的头一行当最新的；系列之间谁前谁后不影响算钱。官方另外标了快速模式、长上下文、Ultrafast 的，`CLAUDE_FAST`、`CLAUDE_LONG`、`OPENAI_ULTRA` 里也加（标了价不等于哪里都能用：Opus 5.6 的快速模式只在 Google Cloud 上有，见下面「快速模式」）。
2. 已经有的型号改了价：旧的数不动，新价和生效的时间写进 `OPENAI_FROM` / `GEMINI_FROM`；页上预告的以后的价也现在就写，到时候自己换上。直接把旧的数换掉的话，重算时以前的用量也会按新价算。时间是 Unix 秒，官方没写时区的按太平洋时间零点：`TZ=America/Los_Angeles date -j -f '%Y-%m-%d %T' '2026-12-20 00:00:00' +%s`。Claude 还没有这张表（没改过价），用得着时照 `OPENAI_FROM` 加，`cost_claude` 也要收下请求的时间。
3. 新价已经生效的，测试里按「现在」算的金额也变了：拿旧的金额搜一遍，几次加在一起的也要搜。Gemini 4 Neon 的在 `cli/src/cmd/meter/agy.rs` 和回归的 10f2 那几节（`rg -n '4\.50|9\.006|13\.509|18\.012' cli/src tests`）。
4. 官方不列了的型号：那一行留着，以前的请求还照它算；名字记进 `check.sh` 的 `GONE`。
5. `COST_PRICES_DATE` 写今天（`tests/cost_view.rs` 里有同一个常量）。`COST_BUILD` 写成「今天/1」（今天已经换过的往上加），它上面的注释补一句改了什么：各台设备看到它变了才从头重算，以前按估算记的用量才会换成真的价。
6. 跑 `(cd cli && cargo test --locked -p cca-core price_tables_pinned_to_build)`，没过时打出来的新摘要填回这个测试里。
7. OpenAI 的新行排在最前面时，`cca cost review` 列出来的头两个也变了，测试里写着它们（`rg -n '可以(选|换成)：gpt-' tests`）。

### 名单（`cli/src/core/tool.rs` 的 `Tool.models`）

模板、协作、评审挑模型时的建议。三个 App 显示的也是电脑给的这一份，App 不用改。

- **Claude Code** 是别名，出了新版本不用改。
- **Codex** 照 `~/.codex/models_cache.json` 里 `visibility` 是 `list` 的，先后也照它。那个文件里还有账号的信息，只取 `slug`，别整份打出来。
- **Antigravity** 照官方文档的模型表。文档里写的是「Gemini Neon」，`--model` 要的是 `gemini-4-neon`：准确的名字照标价那一页，或者文档里 `--model` 的例子。新版本放在同系列旧的前面；现在只有 Enterprise 有的（Argon）留着。它和 Claude 不同步：Opus 5.6 出来那天，它还是 5.5。`agy models` 要用登录着的真账号，先问维护者。

### 快速模式（`tool.rs` 的 `FAST_PIN`）

Claude 的新版本不一定有快速模式，别名却已经指着它了。开着快速模式的模板、评审会照标准速度跑，只在屏幕底下有一行小字。照第 4 节试一遍：

- 新版本没有快速模式：`FAST_PIN` 里留着（没有就加上）这个别名换成的、还有快速模式的那一代。
- 新版本有了：去掉那一行，`tests/remote_launch.rs` 的 `a_fast_template_names_an_opus_that_has_it` 跟着改。
- 这台 Mac 上的 Claude Code 还不认识新版本：照官方的 `fast-mode.md` 定。别拿完整的名字去试，不认识的型号加上 `--fast-mode on` 一律显示 `fast`，说明不了什么。

### 模型检测（`cli/src/cmd/fingerprint/`，见 `docs/dev/fingerprint.md`）

- 参考库（lm-detector）还没收录的新版本，检测会说「参考数据里还没有 …」、不下结论，收录以后自己会下到新的：不用改代码。
- 每个系列在名单里排在最前面的，就是检测要的（Astra、Sol、Carbon、Neon）。它换了的话，写着旧型号的一起换：`verdict.rs` 的单元测试 `requests_follow_the_model_tables`，假参考库 `tests/tool/fake/fp.rs` 的 `MODELS` 和它自己的测试，`tests/regress.sh` 里 10f3 那几节（假回复 `fp_map`、数了几道、核对的 `-m`），文档「做法」里写着现在要哪个的那一句、「套餐和模型」的表头。
- 哪种套餐有哪个模型：`plans.rs` 的 `PLANS` 和文档「套餐和模型」的表、来源一起改。没变的也记下是哪天对过的。

### 供应商开关

Claude Code 新版本多了 `CLAUDE_CODE_USE_…`：换服务商用的，补进 `cca` 的 `INHERITED_RE` 和 `cli/src/core/base.rs` 的 `CRED_ENV`（两份要一样，再看看 `SETTINGS_KINDS` 要不要补）。漏了的话，用户 shell 里留着的这个变量会让官方账号的登录 token 发到别的地址去。和服务商无关的，加进 `check.sh` 里排除的那几个。

### 默认用哪个

评审默认的（`cli/src/cmd/review.rs` 的 `Knobs::usual`）、协作先推荐的（`cli/src/cmd/swarm/route.rs` 的 `DEFAULT`）是维护者定的。有了更新的型号也别自己换，写进报告里问。换了的，`cca` 的帮助、`README.md`、`README.en.md`、`docs/dev/review.md`、`docs/dev/swarm.md`、`tests/review.rs` 跟着改。

### 出了新系列（不只是新版本）

还有几处是按系列的名字认的，不加就当成不认识的：

- `cost.rs` 的 `CLAUDE_FAMILIES` / `OPENAI_FAMILIES`：以后的新版本才能按同系列估算。
- `fingerprint/verdict.rs` 的 `family`（文档里也写着这一排）：系列的高低，决定说「疑似降智」还是「和要的不一样」；官方没说高低的当作更低。查哪两个系列（`targets`）是维护者定的。
- Claude 的：名单里的别名，`settings.rs` 的 `CLAUDE_MODEL_NAME`，`review/serve.rs` 的 `vendor`。
- 换了查哪两个系列时，三个 App 里各有一句写死的（`rg -n '"Fable、Opus"' macos ios android`），`cca` 的帮助里也有。

### 文档

改到哪一块就写哪一份：`docs/dev/cost.md`（第一条里核对价格的那几句、「新模型」的实例）、`docs/dev/fingerprint.md`、`docs/dev/launch.md`「模型、思考强度、快速模式」、`docs/dev/review.md`。写上日期、在哪个版本上试的：这些结论会过期，下一次要知道从哪里查起。

### 不用改的

- 只是个名字的地方：测试、夹具里编的数据，代码和 PROTOCOL 里举的例子。`claude-sonnet-5-4` 这类是故意写的不会再出的版本号，用来扮「还没收录的新版本」。
- 手机 App 的演示数据（iOS、Android 的 `Demo*`）：改了就要多发一次手机 App，Android 上每个用户还会收到一次更新提示。
- 第三方 API 账号：别名指的是它自己的模型。

## 4. 离线试真的 Claude Code

Claude 的新版本都试一遍，把 opus 换成这次的系列：

```bash
L=.claude/skills/new-model/claude-lab.sh
bash $L --model opus                                 # 别名指到新版本没有
bash $L --model opus --fast-mode on                  # fast 还是 standard
bash $L --model claude-opus-5-5 --fast-mode on       # FAST_PIN 换成的那个还有没有快速模式
bash $L --saved '{"model":"opus","fastMode":true}'   # 用户平常就开着快速模式时，它自己怎么选
```

它在临时的 HOME 里起这台 Mac 上真的 Claude Code，接口是本机上假的，打出每个请求要的模型、速度、思考强度。不联网、不登录、不碰真的 `~/.claude`；一次二十来秒，几个可以一起跑。

2026-12-22（2.1.354）的结果，拿来对照：依次是 `claude-opus-5-6 standard`、`claude-opus-5-6 standard`、`claude-opus-5-5 fast`、`claude-opus-5-5 fast`。

- 别名还指着旧版本：这台 Mac 上的 Claude Code 太旧，用 `--bin` 指一个新的，或者请维护者先更新。
- 没等到请求时它会打出屏幕，多半是新版本多了一个要答的框：在脚本写 `.claude.json` 的那一行里记成答过了。
- 它只说得出 Claude Code 要了什么。服务器给不给、订阅里有没有，照官方文档；文档没写的，在报告里说没核实。要用真账号试的先问维护者。

## 5. 验证

```bash
(cd cli && cargo build --release --locked)   # 先编：下一条跑的是编好的这一份
(cd cli && cargo test --locked --profile kit -p cca-tests --test suite -- cost_view remote_launch)
(cd cli && cargo fmt --all --check && cargo clippy --locked --workspace --all-targets -- -D warnings && cargo test --locked)
(cd cli && cargo test --locked --profile kit -p cca-tests --lib --bins)   # 动过 tests/tool、tests/kit 的
bash -n cca
R=$(mktemp); DEBUG_OUT=1 bash tests/regress.sh --changed >"$R" 2>&1; grep '^FAIL' "$R"; tail -n 1 "$R"; echo "全文在 $R"   # 三四分钟，跑着的时候别改仓库里的文件
bash .claude/skills/new-model/check.sh       # 还有「→」的，报告里说为什么留着
```

回归没过的，原因在全文里那一条的下面。和这次的改动不相干的，单独重跑那一节或那个模块：远程会话、网页端那几样机器忙的时候偶尔会超时。

动过 `CLAUDE.md`、`.claude/rules` 的再跑 `bash tests/claude_md_size.sh`；动过 PROTOCOL、Swift 的再跑 `bash macos/test.sh`。

## 6. 报告

- 哪些新模型能用了，官方的价是多少，三家各核对出什么（没变的也说一声）。
- 这次的例外：哪里会悄悄出错，怎么处理的。
- 没动的和为什么：哪个工具还没有这个新模型，哪些默认的等维护者定。
- 没核实的：没在真账号上试过的、文档没写的。
- 改动要发版才会到已经装了的机器上，在那以前它们照旧按估算算钱。提交、推送、发布维护者没说就不做。

以前的例子：`a0ca7490`（GPT-6.3 的标价，另一个型号的促销价到期）、`9a69eae7`（Codex 的名单和检测）、`2377d2ce`（按同系列估算）。
