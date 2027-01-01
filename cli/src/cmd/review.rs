//! 并行评审（docs/dev/review.md）：cca 启动的 Claude Code、Codex、Antigravity 会话每做完一轮（做很久的一轮，中途也看），请选定的另一种工具的
//! 账号在旁边看一遍；有问题的在会话里显示出来，交不交给会话的模型由用户定（Claude Code 的在输入框上面按、提交下一句话时问；Codex、agy 的
//! 下一句话开头写 `+评审`，远程会话里点按钮），交的进它正在做的这一轮，停着的随用户的下一句话带去（不替用户开新的一轮）。
//!
//! - 选哪个账号、用什么模型（`cca [codex|agy] reviewer`，会话里的 `/reviewer --account`、`+换评审`；config.json 的 `reviewer`、
//!   `reviewer_codex`、`reviewer_agy`、`reviewer_knobs`）：这个文件
//! - 选了账号不等于开着：启动时带了 `--review` 的会话才评审（bash 的 `cca_args`、`REVIEW_ON`）。`review-ready` 看选好由谁评审了没有
//! - `review-open`（bash 的 `review_prepare`）：交互的会话启动前准备好接收进程（mods.rs），Claude Code 的再带上 mod
//! - `review-serve`（serve.rs）：接收进程，收会话的记录（Claude Code 的 mod 交来的、Codex 和 agy 的钩子说了在哪的，transcript.rs、record.rs），
//!   一轮做完了、做到一半到了时候（watch.rs，照 signs.rs 认出来的）请评审的那个进程看（agent.rs），记下谁评过谁（log.rs）
//! - `review-hook`（hook.rs）：Codex、agy 的会话的钩子（Codex 经 `-c hooks=`，agy 是全局的插件）
//! - 评审的那个进程是照平时那样经 cca 启动的 Codex（app-server）、Antigravity（acp）、Claude Code（后台的交互会话，claude.rs）：选节点、核对
//!   出口、会话的名额都一样，带着 `CCA_REVIEWER`，`launch_args` 给它加上限制（只写得了项目的副本，命令不联网，读不到登录凭证），加不上就不启动

mod agent;
mod claude;
mod copy;
mod diff;
pub mod hook;
mod log;
mod record;
mod serve;
mod signs;
mod transcript;
mod watch;

pub use agent::{agy_pick, agy_split};
pub use log::{account_keys, last, logs, map, sessions, Links, Logged};

use super::kid;
use super::mods::Area;
use super::swarm::quota;
use super::usage::sync::Synced;
use super::Cmd;
use crate::core::base::{sh, Lock, CFG};
use crate::core::ctx::{cfg_save, ctx};
use crate::core::model::{acct_id, api_host, base_order, cfg_load, ident, name_of, parse_key};
use crate::core::tool::{t, tools, Kind, Tool};
use crate::dict;
use crate::out;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::{die, exit, fs, json, path, R};
use std::io;

pub const CMDS: &[Cmd] = &[
    Cmd::all("reviewer", cmd_reviewer),
    Cmd::all("review-accounts", cmd_review_accounts),
    Cmd::all("review-ready", cmd_review_ready),
    Cmd::all("review-open", cmd_review_open),
    Cmd::all("review-serve", serve::cmd_review_serve),
    Cmd::all("review-hook", hook::cmd_review_hook),
    Cmd::all("review-forget", hook::cmd_review_forget),
];

/// config.json 里选的账号：`工具:账号目录名`，被评的工具各一项（Claude Code 的是原来那一项：旧版的 cca 只认它，也只评 Claude Code）
pub fn cfg_key(reviewed: &Tool) -> &'static str {
    match reviewed.kind {
        Kind::Claude => "reviewer",
        Kind::Codex => "reviewer_codex",
        Kind::Agy => "reviewer_agy",
    }
}

/// 另外设的模型、思考强度：`{"codex": {"model", "effort", "fast"}, "agy": {…}, "claude": {…}, "codex:账号目录名": {…}}`，只写改过的几项。
/// 按评审的账号记，它评哪种工具的会话都一样。第三方 API 账号各记各的（它的接口有什么模型，和官方的不是一回事）。不并进 `reviewer`：旧版的
/// cca 会把整串当成账号
const KNOBS_KEY: &str = "reviewer_knobs";

/// 这个会话的 mod（plugin/）。hooks 是评审要用的那几样（窗口里翻着看、选账号的 ui.key、ui.scroll、ui.close 不算在里面）
const AREA: Area = Area {
    name: "review",
    files: &[
        (".claude-plugin/plugin.json", include_str!("review/plugin/.claude-plugin/plugin.json")),
        ("hooks/hooks.json", include_str!("review/plugin/hooks/hooks.json")),
        ("hooks/register.tsx", include_str!("review/plugin/hooks/register.tsx")),
    ],
    hooks: &["session.start", "command.run", "prompt.submit", "session.compact", "turn.complete", "session.end", "ui.render"],
};

// --- 用什么模型 ----------------------------------------------------------------------------------------------------------

/// 评审用的模型、思考强度、快速模式
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Knobs {
    /// 空的：照账号自己的配置（第三方 API 账号没另外设的）
    pub model: String,
    pub effort: String,
    pub fast: bool,
    /// 模型是用户指定的：这个账号用不了时说出来，不悄悄换成别的
    pub chosen: bool,
}

/// 给人看的：`gpt-6.3-astra · xhigh · Fast`
pub fn knobs_line(model: &str, effort: &str, fast: bool) -> String {
    let parts = [model, effort, if fast { "Fast" } else { "" }];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
}

impl Knobs {
    /// 默认的，都是用户定的（ChatGPT 的 2026-12-20，Gemini、Claude 的 2026-12-22）
    fn usual(tool: &Tool, api: bool) -> Knobs {
        let (model, effort, fast) = match tool.kind {
            _ if api => ("", "", false),
            Kind::Agy => ("gemini-4-neon", "xhigh", false),
            Kind::Claude => ("opus", "xhigh", false),
            Kind::Codex => ("gpt-6.3-astra", "xhigh", true),
        };
        Knobs { model: model.into(), effort: effort.into(), fast, chosen: false }
    }

    /// own：没另外设时账号自己用的模型（`Picked::own`）
    fn text(&self, own: &str) -> String {
        let model = [&self.model, own, "账号自己的模型"].into_iter().find(|m| !m.is_empty()).unwrap_or_default();
        knobs_line(model, &self.effort, self.fast)
    }

    fn doc(&self) -> Dict {
        let opt = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
        dict! { "model" => opt(&self.model), "effort" => opt(&self.effort), "fast" => self.fast }
    }
}

/// 这个账号的模型设置记在 `reviewer_knobs` 的哪一项
fn slot(tool: &Tool, id: &str, api: bool) -> String {
    if api {
        format!("{}:{id}", tool.name)
    } else {
        tool.name.to_string()
    }
}

pub fn model_ok(m: &str) -> bool {
    crate::cmd::remote::template::model_ok(m) && !m.contains(char::is_whitespace)
}

fn knobs_of(c: &Dict, tool: &Tool, id: &str, api: bool) -> Knobs {
    let mut k = Knobs::usual(tool, api);
    let Some(d) = c.dict(KNOBS_KEY).and_then(|d| d.dict(&slot(tool, id, api))) else { return k };
    if let Some(m) = d.str("model").filter(|m| model_ok(m)) {
        (k.model, k.chosen) = (m.to_string(), true);
    }
    if let Some(e) = d.str("effort").filter(|e| tool.efforts.contains(&&**e)) {
        k.effort = e.to_string();
    }
    if let Some(f) = d.get("fast").and_then(|v| v.as_bool()).filter(|_| tool.has_fast) {
        k.fast = f;
    }
    k
}

// --- 选哪个账号 ----------------------------------------------------------------------------------------------------------

/// 选定的评审
#[derive(Clone)]
pub struct Picked {
    pub tool: &'static Tool,
    /// 账号目录名
    pub id: String,
    /// 账号表里的键；不在账号表里了是 None
    pub key: Option<String>,
    /// 第三方 API 账号的接口在哪（域名）；官方账号是 None
    pub api: Option<String>,
    /// 第三方 API 账号在账号表里写的模型；没写的、官方账号是空的
    pub own: String,
    pub knobs: Knobs,
}

impl Picked {
    /// `ChatGPT（账号）`
    fn name(&self) -> String {
        match &self.key {
            Some(key) => format!("{}（{}）", self.tool.label, name_of(key)),
            None => format!("{} 的那个账号不在账号表里了：重新选一个，或者关掉", self.tool.label),
        }
    }

    fn text(&self) -> String {
        match self.key {
            Some(_) => format!("{}，用 {}", self.name(), self.used()),
            None => self.name(),
        }
    }

    /// 用什么模型评审：`gpt-6.3-astra · xhigh · Fast`
    fn used(&self) -> String {
        self.knobs.text(&self.own)
    }

    /// 对话发给谁：官方账号是 Anthropic、OpenAI、Google，第三方 API 账号是它的接口
    fn sent_to(&self) -> &str {
        match (&self.api, self.tool.kind) {
            (Some(host), _) => host,
            (None, Kind::Agy) => "Google",
            (None, Kind::Claude) => "Anthropic",
            (None, Kind::Codex) => "OpenAI",
        }
    }
}

fn target_of(c: &Dict, reviewed: &Tool) -> Option<(&'static Tool, String)> {
    let s = c.str(cfg_key(reviewed))?;
    let (name, id) = s.split_once(':')?;
    let tool = reviewer_tool(name, reviewed)?;
    (!id.is_empty()).then(|| (tool, id.to_string()))
}

/// 这种工具的会话选定的评审；没选、写得不像样是 None
pub fn picked(c: &Dict, reviewed: &Tool) -> Option<Picked> {
    let (tool, id) = target_of(c, reviewed)?;
    let table = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()).unwrap_or_default();
    let key = table.items().into_iter().find(|(k, v)| id_in(tool, k, v) == id).map(|(k, _)| k.to_string());
    let entry = key.as_deref().and_then(|k| table.get(k)).and_then(|v| v.as_dict());
    let own = entry.as_ref().and_then(|d| d.str("model")).map(|m| m.to_string()).unwrap_or_default();
    let api = entry.map(|d| api_host(&d));
    let knobs = knobs_of(c, tool, &id, api.is_some());
    Some(Picked { tool, id, key, api, own, knobs })
}

/// 账号目录名，照这一项自己写的认：`acct_id` 认第三方 API 账号靠程序开始时读的（`load_ids`），接收进程一直开着，以后加的它不认得
fn id_in(tool: &Tool, key: &str, v: &V) -> String {
    let id = v.as_dict().and_then(|d| d.str("id")).filter(|id| !id.is_empty() && parse_key(key).1.is_empty());
    id.map_or_else(|| acct_id(key, tool), |id| ident(&id))
}

/// 能当这种工具的会话的评审的：另外两种（要的是另一家的模型来看，同一种工具自己评自己不行）
fn reviewer_tool(name: &str, reviewed: &Tool) -> Option<&'static Tool> {
    tools().iter().find(|t| t.name == name && t.kind != reviewed.kind)
}

/// 能选来评审的一个账号
#[derive(Clone)]
pub struct Choice {
    pub tool: &'static Tool,
    /// 账号目录名、账号表里的键
    pub id: String,
    pub key: String,
    /// 第三方 API 账号的接口在哪（域名）；官方账号是 None
    pub api: Option<String>,
}

impl Choice {
    /// 照这样写就是选它，config.json 里也这样写：`codex:账号目录名`
    pub fn pick(&self) -> String {
        format!("{}:{}", self.tool.name, self.id)
    }

    /// `ChatGPT · 工作`
    pub fn name(&self) -> String {
        format!("{} · {}", self.tool.label, name_of(&self.key))
    }

    /// 套餐、额度（`quota::brief`，只读缓存）；第三方 API 账号是它的接口在哪（选了它，对话就发到那里）
    fn more(&self, synced: &Synced) -> String {
        match &self.api {
            Some(host) => format!("第三方 API · {host}"),
            None => quota::row(self.tool, &self.key, synced).map(|r| quota::brief(&r)).unwrap_or_default(),
        }
    }
}

/// 找账号时看的账号表（能当评审的那两种工具的）
struct Tables(Vec<(&'static Tool, Dict)>);

/// 没找到要的账号，说给用户的一句。usage：是没写对、还没有账号（命令行的退出码 3），不是没有这个账号
struct Miss {
    said: String,
    usage: bool,
}

impl Tables {
    fn of(reviewed: &Tool, table: impl Fn(&Tool) -> Option<Dict>) -> Tables {
        Tables(tools().iter().filter(|t| t.kind != reviewed.kind).map(|t| (t, table(t).unwrap_or_default())).collect())
    }

    /// 命令行：先对账（Team 新给的账号也在里面）
    fn synced(reviewed: &Tool) -> R<Tables> {
        ctx()?;
        Ok(Tables::of(reviewed, |t| t.tab()))
    }

    /// 接收进程：照文件里现在的，和 `picked` 一样
    fn on_disk(reviewed: &Tool) -> Tables {
        Tables::of(reviewed, |t| fs::load_quiet(&t.table).and_then(|v| v.as_dict()))
    }

    /// 能选的，照 `TOOLS`、账号表的先后
    fn choices(&self) -> Vec<Choice> {
        let of = |(tool, table): &(&'static Tool, Dict)| -> Vec<Choice> {
            let one = |(k, v): (std::rc::Rc<str>, V)| Choice {
                tool,
                id: id_in(tool, &k, &v),
                key: k.to_string(),
                api: v.as_dict().map(|d| api_host(&d)),
            };
            table.items().into_iter().map(one).collect()
        };
        self.0.iter().flat_map(of).collect()
    }

    /// 要换到的账号：`工具:账号`（账号目录名，或者照 `account_named`：编号、别名、邮箱、唯一的开头；不写是这种工具上次用的）、
    /// `--account 账号`（不说是哪种工具的，两种里找）
    fn find(&self, asked: &Asked, c: &Dict, reviewed: &Tool) -> Result<(&'static Tool, String), Miss> {
        let target = asked.target.as_deref().unwrap_or_default();
        if let Some(who) = &asked.account {
            return self.named(who).map(|c| (c.tool, c.id)).map_err(|said| Miss { said, usage: false });
        }
        let (name, who) = target.split_once(':').unwrap_or((target, ""));
        let Some((tool, table)) = self.0.iter().find(|(t, _)| t.name == name) else {
            return Err(Miss { said: usage(reviewed), usage: true });
        };
        if table.is_empty() {
            return Err(Miss { said: format!("还没有 {} 账号：先 {} add", tool.label, tool.cmd), usage: true });
        }
        let by_id = table.items().into_iter().find(|(k, v)| id_in(tool, k, v) == who).map(|(k, _)| k.to_string());
        let key = match by_id {
            Some(k) => k,
            None if !who.is_empty() => {
                super::table::account_named(table, who).map_err(|e| Miss { said: e.to_string(), usage: false })?
            }
            // 没写：上次用的那个，没有就照账号表头一个
            None => {
                let last = tool.state(c, false).str("last").filter(|k| table.has(k)).map(|k| k.to_string());
                last.or_else(|| base_order(c, table, tool).first().map(|k| k.to_string())).unwrap_or_default()
            }
        };
        Ok((tool, id_in(tool, &key, &table.at(&key))))
    }

    /// 只写了账号的：账号目录名、别名、邮箱一样的；名单（`choices`）里第几个；唯一的开头。对得上几个的（同一个邮箱两种工具都有）说一声怎么写
    fn named(&self, who: &str) -> Result<Choice, String> {
        let all = self.choices();
        let q = who.to_lowercase();
        let hits = |same: fn(&str, &str) -> bool| -> Vec<&Choice> {
            let names = |c: &Choice| {
                let (alias, mail) = parse_key(&c.key);
                [c.id.clone(), c.key.clone(), alias, mail].map(|x| x.to_lowercase())
            };
            all.iter().filter(|c| names(c).iter().any(|x| !x.is_empty() && same(x, &q))).collect()
        };
        let nth = who.parse::<usize>().ok().and_then(|n| all.get(n.checked_sub(1)?));
        for hits in [hits(|x, q| x == q), nth.into_iter().collect(), hits(|x, q| x.starts_with(q))] {
            match hits[..] {
                [] => {}
                [one] => return Ok(one.clone()),
                _ => {
                    let names: Vec<String> = hits.iter().map(|c| c.name()).collect();
                    let like = format!("{}:{who}", hits[0].tool.name);
                    return Err(format!(
                        "「{who}」对得上几个账号：{}。写全一点，或者写上是哪种工具的，像 {like}",
                        names.join("、")
                    ));
                }
            }
        }
        Err(format!("没有匹配的账号: {who}"))
    }
}

/// 接收进程列给用户选的账号（serve.rs 的 `offers`）
pub fn choices_now(reviewed: &Tool) -> Vec<Choice> {
    Tables::on_disk(reviewed).choices()
}

/// `review-accounts`（`CCA_TOOL` 是被评的那种工具）：能选来评审的账号各是什么套餐、用了多少额度，一个一行「工具:账号目录名<TAB>套餐、额度」。
/// 接收进程列名单时起它（serve.rs 的 `offers`）：看登录、对账是另一个进程的事，不耽误它自己
fn cmd_review_accounts(args: &[String]) -> R<()> {
    crate::cmd::arity("cmd_review_accounts", args, 0, 0)?;
    let all = Tables::synced(t())?.choices();
    let synced = Synced::load();
    for c in &all {
        out!("{}\t{}", c.pick(), c.more(&synced));
    }
    Ok(())
}

/// 给 App 的（`_gui state` 的 config.reviewer、config.reviewers、`cca reviewer --json`）：哪种工具、账号目录名、账号表的键、显示的名字；
/// 用的模型（`model`、`effort` 是 null：照账号自己的）、默认的、能换成哪些。没选时都是 null，选的账号不在账号表里了时 key、name 是 null
pub fn doc(c: &Dict, reviewed: &Tool) -> Dict {
    let p = picked(c, reviewed);
    let p = p.as_ref();
    let name = p.and_then(|p| p.key.as_deref()).map(name_of);
    let d = dict! {
        "tool" => p.map(|p| p.tool.name), "id" => p.map(|p| p.id.as_str()), "key" => p.and_then(|p| p.key.as_deref()), "name" => name
    };
    let knobs = p.map(|p| p.knobs.doc());
    for k in ["model", "effort", "fast"] {
        d.set(k, knobs.as_ref().and_then(|d| d.get(k)).unwrap_or(V::None));
    }
    d.set("default", p.map_or(V::None, |p| V::Dict(Knobs::usual(p.tool, p.api.is_some()).doc())));
    d.set("choices", p.map_or(V::None, |p| V::Dict(choices(p))));
    d
}

/// 三种工具的会话各请谁（`_gui state` 的 config.reviewers）：`{"claude": doc, "codex": doc, "agy": doc}`，照 `TOOLS` 的先后
pub fn docs(c: &Dict) -> Dict {
    let d = Dict::new();
    for reviewed in tools() {
        d.set(reviewed.name, doc(c, reviewed));
    }
    d
}

/// 能换成哪些：模型是常用的几个（别的用 `cca reviewer --model` 写），第三方 API 账号的不知道有哪些
fn choices(p: &Picked) -> Dict {
    let list = |l: &[&str]| List::from_vec(l.iter().map(|s| V::from(*s)).collect());
    let models = if p.api.is_some() { List::new() } else { list(p.tool.models) };
    dict! { "models" => models, "efforts" => list(p.tool.efforts), "fast" => p.tool.has_fast }
}

/// 这种工具的会话改评审的命令：`cca reviewer`、`cca codex reviewer`、`cca agy reviewer`
fn command(reviewed: &Tool) -> String {
    format!("{} reviewer", reviewed.cmd)
}

/// 启动时怎么打开：`cca --review`、`cca codex --review`、`cca agy --review`
fn opener(reviewed: &Tool) -> String {
    format!("{} --review", reviewed.cmd)
}

/// 能选的另外两种：`cca reviewer codex[:账号] 或 cca reviewer agy[:账号]`
fn picks(reviewed: &Tool) -> String {
    let cmd = command(reviewed);
    let all: Vec<String> = tools().iter().filter(|t| t.kind != reviewed.kind).map(|t| format!("{cmd} {}[:账号]", t.name)).collect();
    all.join(" 或 ")
}

fn usage(reviewed: &Tool) -> String {
    let cmd = command(reviewed);
    format!(
        "用法：{}，不说是哪种工具的：{cmd} --account 账号；后面可以加 --model 模型、--effort low|medium|high|xhigh|max、--fast on|off\
（写 default 是改回默认的；只换这几样时不用写账号），不选了：{cmd} off，评过哪些会话：{cmd} log。选好以后，启动时加 --review 的会话才评审：{}",
        picks(reviewed),
        opener(reviewed)
    )
}

/// 命令行上给的。模型这几样：None 是没提，Some(None) 是改回默认的
#[derive(Debug, Default, PartialEq)]
struct Asked {
    /// `工具[:账号]`、`off`
    target: Option<String>,
    /// `--account 账号`：不说是哪种工具的
    account: Option<String>,
    model: Option<Option<String>>,
    effort: Option<Option<String>>,
    fast: Option<Option<bool>>,
}

impl Asked {
    fn parse(args: &[String], reviewed: &Tool) -> Result<Asked, String> {
        let usage = usage(reviewed);
        let mut a = Asked::default();
        let mut words = args.iter().map(|s| s.trim());
        while let Some(w) = words.next() {
            if !w.starts_with('-') {
                if w.is_empty() || a.target.is_some() {
                    return Err(usage.clone());
                }
                a.target = Some(w.to_string());
                continue;
            }
            let (flag, value) = w.split_once('=').map_or((w, None), |(f, v)| (f, Some(v)));
            if !matches!(flag, "--account" | "--model" | "--effort" | "--fast") {
                return Err(format!("不认识的参数：{flag}\n{usage}"));
            }
            let v =
                value.or_else(|| words.next()).filter(|v| !v.is_empty()).ok_or_else(|| format!("{flag} 后面要写值\n{usage}"))?;
            let set = (v != "default").then(|| v.to_string());
            match flag {
                // 后面接的是另一个参数（写成 --account=-x 的照名字找）
                "--account" if value.is_none() && v.starts_with('-') => return Err(format!("{flag} 后面要写账号\n{usage}")),
                "--account" => a.account = Some(v.to_string()),
                "--model" if set.as_deref().is_some_and(|m| !model_ok(m)) => return Err(format!("模型的名字不对：{v}")),
                "--model" => a.model = Some(set),
                "--effort" => a.effort = Some(set),
                _ => {
                    a.fast = Some(match v {
                        "default" => None,
                        "on" | "off" => Some(v == "on"),
                        _ => return Err("--fast 后面写 on、off 或者 default".into()),
                    })
                }
            }
        }
        let off = a.target.as_deref() == Some("off") && a != (Asked { target: a.target.clone(), ..Asked::default() });
        if off || (a.target.is_some() && a.account.is_some()) {
            return Err(usage);
        }
        Ok(a)
    }

    /// 写了要换到哪个账号
    fn moves(&self) -> bool {
        self.target.is_some() || self.account.is_some()
    }

    /// 照这个工具核对、写进 `reviewer_knobs` 的那一项
    fn save(&self, c: &Dict, tool: &Tool, slot: &str) -> Result<(), String> {
        let (mut model, mut effort) = (self.model.clone(), self.effort.clone());
        // agy 的模型编号连着强度（`agy models` 里写的那样）：拆开
        if let (Kind::Agy, Some(Some(m))) = (tool.kind, &model) {
            let (name, tail) = agent::agy_split(m);
            if !tail.is_empty() {
                model = Some(Some(name));
                effort = effort.or(Some(Some(tail)));
            }
        }
        if let Some(Some(e)) = effort.as_ref().filter(|e| e.as_ref().is_some_and(|e| !tool.efforts.contains(&e.as_str()))) {
            return Err(format!("没有这个思考强度：{e}（有 {}）", tool.efforts.join("、")));
        }
        if self.fast == Some(Some(true)) && !tool.has_fast {
            return Err(format!("{} 没有快速模式", tool.product));
        }
        let all = c.dict(KNOBS_KEY).map(|d| d.copy()).unwrap_or_default();
        let mine = all.dict(slot).map(|d| d.copy()).unwrap_or_default();
        let put = |k: &str, v: Option<Option<V>>| match v {
            None => {}
            Some(Some(v)) => mine.set(k, v),
            Some(None) => {
                mine.pop(k);
            }
        };
        put("model", model.map(|m| m.map(V::from)));
        put("effort", effort.map(|e| e.map(V::from)));
        put("fast", self.fast.map(|f| f.map(V::from)));
        if mine.is_empty() {
            all.pop(slot);
        } else {
            all.set(slot, mine);
        }
        if all.is_empty() {
            c.pop(KNOBS_KEY);
        } else {
            c.set(KNOBS_KEY, all);
        }
        Ok(())
    }
}

/// 改完了：原来选了没有、换没换账号、是不是本来就这样
struct Changed {
    had: bool,
    moved: bool,
    same: bool,
}

/// 照要的改 c（还没存）：换到 target（None 是不选了）、它的模型这几样。Err：模型这几样写得不对，c 不能存
fn put(c: &Dict, target: Option<&(&'static Tool, String)>, asked: &Asked, reviewed: &Tool) -> Result<Changed, String> {
    let key = cfg_key(reviewed);
    let state = || (c.str(key).map(|s| s.to_string()), json::dumps(&c.get(KNOBS_KEY).unwrap_or(V::None), json::LINE));
    let was = state();
    match target {
        Some((tool, id)) => {
            c.set(key, format!("{}:{id}", tool.name));
            let api = picked(c, reviewed).is_some_and(|p| p.api.is_some());
            asked.save(c, tool, &slot(tool, id, api))?;
        }
        None => {
            c.pop(key);
        }
    }
    let now = state();
    Ok(Changed { had: was.0.is_some(), moved: was.0 != now.0, same: was == now })
}

/// `reviewer [--json]|off|log [--json]|[工具[:账号] | --account 账号] [--model 模型] [--effort 强度] [--fast on|off]`（bash 的 `cca reviewer`）。
/// 没有参数：现在选的、能选的账号、正在评审的会话、怎么改。工具[:账号]：选它（账号照 `account_named` 找：别名、邮箱、编号；不写是这种
/// 工具上次用的）；--account：两种工具里找（`Tables::named`）。改 config.json，手机上那台电脑的一栏跟着变，打印改完的那一句。不认得的、
/// 写错了的打印怎么用，退出码 3
fn cmd_reviewer(args: &[String]) -> R<()> {
    let reviewed = t();
    match args.first().map(|s| s.trim()) {
        None => return show(reviewed),
        Some("--json") if args.len() == 1 => return show_json(reviewed),
        Some("log") => return log::cmd_log(&args[1..]),
        _ => {}
    }
    let asked = match Asked::parse(args, reviewed) {
        Ok(a) => a,
        Err(why) => {
            out!("{why}");
            return exit(3);
        }
    };
    let target = if asked.target.as_deref() == Some("off") {
        None
    } else if asked.moves() {
        match Tables::synced(reviewed)?.find(&asked, &cfg_load()?, reviewed) {
            Ok(t) => Some(t),
            Err(Miss { said, usage: true }) => {
                out!("{said}");
                return exit(3);
            }
            Err(Miss { said, .. }) => return die(said),
        }
    } else {
        match target_of(&cfg_load()?, reviewed) {
            Some(t) => Some(t),
            None => {
                out!("还没选 {} 的会话由谁评审：先选一个账号（{}），或者把模型和账号写在一起", reviewed.product, picks(reviewed));
                return exit(3);
            }
        }
    };
    let (c, done) = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let done = put(&c, target.as_ref(), &asked, reviewed);
        if done.as_ref().is_ok_and(|d| !d.same) {
            cfg_save(&c)?;
        }
        (c, done)
    };
    let done = match done {
        Ok(d) => d,
        Err(why) => {
            out!("{why}");
            return exit(3);
        }
    };
    let p = picked(&c, reviewed);
    if done.same {
        out!("本来就是：{}", p.map_or("没选".into(), |p| p.text()));
        return Ok(());
    }
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏跟着变（remote/status.rs）
    match p {
        None => out!("{} 的会话不请评审了：正在评审的会话也停下", reviewed.product),
        // 选了不等于开着：启动时带 `--review` 的会话才评审。已经带着它开着的会话，每做完一轮重新看一次设置，换了账号的从下一次起换人
        Some(p) if done.moved => out!(
            "{} 的会话由 {}评审，用 {}。启动时打开了的会话才评审（终端里是 {}）：每一轮的对话会发给 {}，用这个账号的额度{}",
            reviewed.product,
            p.name(),
            p.used(),
            opener(reviewed),
            p.sent_to(),
            if done.had { "。正在评审的会话从下一次起换成它" } else { "" }
        ),
        Some(p) => out!("评审改用 {}：正在评审的会话从下一次起用它", p.used()),
    }
    Ok(())
}

/// Codex、agy 的会话里交评审的意见：下一句话开头写它（远程会话里点按钮）；Claude Code 的会话里写了也照交，不再问
pub const MARK: &str = "+评审";

/// 让评审从头开始的记号：Codex、agy 的会话里一句话开头写它（Claude Code 的会话是 `/reviewer --new`，`ANEW_FLAG`）。它的那个对话不接着了，
/// 下一轮起一个新的（serve.rs 的 `anew`）
pub const ANEW_MARK: &str = "+重开评审";

/// `/reviewer --new`：Claude Code 的会话里让评审从头开始
pub const ANEW_FLAG: &str = "--new";

/// 换一个账号来评审的记号：后面接着 `:账号`（全角的「：」也认）就换成它，没写的列出能选的，写法见 `marks`（Claude Code 的会话是
/// `/reviewer --account`，`ACCOUNT_FLAG`）
pub const SWAP_MARK: &str = "+换评审";

/// `/reviewer --account`：Claude Code 的会话里换一个账号来评审，后面没写账号的给一份名单选
pub const ACCOUNT_FLAG: &str = "--account";

/// 一句话开头写的记号
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// `+评审`：等着的意见交给会话的模型
    pub give: bool,
    /// `+重开评审`
    pub anew: bool,
    /// `+换评审[:账号]`：没写账号的是空的
    pub swap: Option<String>,
}

impl Marks {
    /// 接着的另一句写的也算上（换评审照后写的）
    pub fn and(self, o: Marks) -> Marks {
        Marks { give: self.give || o.give, anew: self.anew || o.anew, swap: o.swap.or(self.swap) }
    }
}

/// 一句话开头（前面的空白不算）的记号，可以接着写几个，和去掉它们以后的话。中文输入法打出来的全角「＋」「：」也认（register.tsx 的 `marksOf`
/// 一样认）；`+换评审:` 后面的账号到空白为止
pub fn marks(said: &str) -> (Marks, &str) {
    let (mut m, mut rest) = (Marks::default(), said.trim());
    while let Some(s) = rest.strip_prefix(['+', '＋']) {
        rest = if let Some(s) = s.strip_prefix("重开评审") {
            m.anew = true;
            s
        } else if let Some(s) = s.strip_prefix("换评审") {
            let who = s.strip_prefix([':', '：']).map(str::trim_start).unwrap_or_default();
            let end = who.find(char::is_whitespace).unwrap_or(who.len());
            m.swap = Some(who[..end].to_string());
            if who.is_empty() {
                s.trim_start_matches([':', '：'])
            } else {
                &who[end..]
            }
        } else if let Some(s) = s.strip_prefix("评审") {
            m.give = true;
            s
        } else {
            break;
        }
        .trim_start();
    }
    (m, rest)
}

/// 去掉开头的记号：记录里不留它们，是给 cca 的
pub fn unmarked(said: &str) -> &str {
    marks(said).1
}

/// 没选由谁评审时说的（`/reviewer` 问它、换模型：会话开着的时候设置里去掉了）
const OFF: &str = "还没选由谁评审：/reviewer --account 选一个账号";
/// 接收进程里等 `sync.lock` 最多几秒：别的命令拿着它的时候，别让整个接收进程卡住
const LOCK_WAIT: f64 = 5.0;

/// `/reviewer` 后面写的是要一份名单选账号：`--account` 没写账号的（两种工具的都列），只写了工具的（只列它的）。别的（照写的改）是 None
pub fn wants_list(text: &str, reviewed: &Tool) -> Option<Option<&'static Tool>> {
    let text = text.trim();
    if text == ACCOUNT_FLAG {
        return Some(None);
    }
    reviewer_tool(text.strip_suffix(':').unwrap_or(text), reviewed).map(Some)
}

/// 会话里换评审的账号、模型这几样：`/reviewer [工具[:账号] | --account 账号] [--model 模型] [--effort 强度] [--fast on|off]`（接收进程收到的 `set`，
/// serve.rs）、一句话开头写的 `+换评审:账号`。和 `cca reviewer …` 一样改 config.json：这台电脑上开着的会话从下一次评审起都照新的，以后启动的
/// 也是。Ok：回给用户的一句（换了账号的说清楚对话以后发给谁、用谁的额度），和换没换账号；Err：没有改，为什么。关掉不在这里
pub fn change(text: &str, reviewed: &Tool) -> Result<(String, bool), String> {
    let args: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    let now = picked(&fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default(), reviewed);
    // 只写了要换哪一样、--help：说现在的、能换成哪些
    if args.iter().all(|a| matches!(a.as_str(), "--model" | "--effort" | "--fast" | "-h" | "--help")) {
        return Err(now.as_ref().map_or_else(|| OFF.into(), knobs_hint));
    }
    let why = |w: &str| {
        let hint = now.as_ref().map(knobs_hint).unwrap_or_else(|| OFF.into());
        format!("{}\n{hint}", w.lines().next().unwrap_or_default())
    };
    let asked = Asked::parse(&args, reviewed).map_err(|w| why(&w))?;
    if asked.target.as_deref() == Some("off") {
        return Err(why(&format!("在会话里不关：用 {} off，或者在 App 的设置里关掉", command(reviewed))));
    }
    let not = |e: crate::py::fail::Fail| format!("没有改成：{e}");
    let target = match asked.moves() {
        true => {
            let c = cfg_load().map_err(not)?;
            Some(Tables::on_disk(reviewed).find(&asked, &c, reviewed).map_err(|m| m.said)?)
        }
        false => None,
    };
    let _lock = Lock::within(LOCK_WAIT).map_err(not)?.ok_or("没有改成：cca 正在改别的设置，过一会儿再试")?;
    let c = cfg_load().map_err(not)?;
    let target = target.or_else(|| target_of(&c, reviewed)).ok_or(OFF)?;
    let done = put(&c, Some(&target), &asked, reviewed).map_err(|w| why(&w))?;
    let p = picked(&c, reviewed).ok_or(OFF)?;
    if done.same {
        return Ok((format!("本来就是：{}", p.text()), false));
    }
    cfg_save(&c).map_err(not)?;
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏跟着变（remote/status.rs）
    let said = if done.moved {
        format!(
            "评审换成 {}，用 {}：从下一次评审起，每一轮的对话会发给 {}，用这个账号的额度。这台电脑上开着评审的 {} 会话都换成它，以后启动的也是",
            p.name(),
            p.used(),
            p.sent_to(),
            reviewed.product
        )
    } else {
        format!("评审改用 {}：这台电脑上的会话从下一次评审起都用它", p.used())
    };
    Ok((said, done.moved))
}

/// `/reviewer --model` 这样没写值的、写错了的：现在用的、能换成哪些、怎么写
fn knobs_hint(p: &Picked) -> String {
    let mut out = vec![format!("现在：{}", p.text())];
    if p.api.is_none() {
        out.push(format!("模型（常用的）：{}", p.tool.models.join("、")));
    }
    out.push(format!("思考强度：{}", p.tool.efforts.join("、")));
    let fast = if p.tool.has_fast { " --fast on|off" } else { "" };
    let usual = Knobs::usual(p.tool, p.api.is_some()).text(&p.own);
    out.push(format!("换：/reviewer --model 模型 --effort 强度{fast}，写 default 改回默认的（{usual}）"));
    out.push(format!("换一个账号来评审：/reviewer {ACCOUNT_FLAG}（列出来选），或者 /reviewer {ACCOUNT_FLAG} 账号"));
    out.push(format!("评审从头开始（它的对话不接着了，下一轮起一个新的）：/reviewer {ANEW_FLAG}"));
    out.join("\n")
}

/// 接收进程的说明里记着评的是哪种工具的会话（旧版的没有这一项：都是 Claude Code 的）
pub(crate) fn reviewed_of(m: &Dict) -> &'static Tool {
    let name = m.str("tool").unwrap_or_default();
    tools().iter().find(|t| t.name == &*name).unwrap_or(crate::core::tool::claude())
}

/// 正开着的这种工具的会话（接收进程的说明）
fn live_of(reviewed: &Tool) -> Vec<Dict> {
    AREA.live().into_iter().filter(|m| reviewed_of(m).kind == reviewed.kind).collect()
}

/// Codex 的底栏、agy 的状态栏里评审的那一段：这个 cca（进程号 launcher）起的会话的接收进程的说明里写着的（serve.rs 的 `save_meta`：
/// `bar`、`last`、`offered`），像「评审 gpt-6.3-astra xhigh Fast · 账号 · 上次有问题 · 开头写 +评审 交给 Gemini」。这个会话没开评审、没选由谁评审、
/// 选的账号不在了是 None；第二项：要留意（上次有问题、没评成，有等着交的意见）
pub fn session_line(reviewed: &Tool, launcher: i64) -> Option<(String, bool)> {
    let at = |m: &Dict| m.get("launcher").and_then(|v| v.as_int()) == Some(launcher);
    let m = AREA.live().into_iter().find(|m| at(m) && reviewed_of(m).kind == reviewed.kind)?;
    line_of(&m, reviewed)
}

fn line_of(m: &Dict, reviewed: &Tool) -> Option<(String, bool)> {
    let bar = m.str("bar").filter(|b| !b.is_empty())?;
    let last = m.str("last").unwrap_or_default();
    let count = |k: &str| m.get(k).and_then(|v| v.as_int()).unwrap_or(0);
    let (offered, deliver) = (count("offered"), count("deliver"));
    let mut parts = vec![bar.to_string()];
    if !last.is_empty() {
        parts.push(last.to_string());
    }
    if offered > 0 {
        parts.push(format!("开头写 {MARK} 交给 {}", reviewed.label));
    } else if deliver > 0 {
        parts.push(format!("意见等它接着做时交给 {}", reviewed.label));
    }
    let warn = offered > 0 || matches!(&*last, "上次有问题" | "上次没评成");
    Some((parts.join(" · "), warn))
}

/// 会话的宿主找这个会话的评审的接收进程（远程会话里的按钮：remote/host.rs）：启动它的 cca 是 launchers 之一（终端里起的会话是宿主的
/// 父进程，远程启动的是宿主起的那一个），评的是这种工具。交出接收进程的 socket 和说明文件
pub fn session_of(launchers: &[i64], reviewed: &Tool) -> Option<(String, String)> {
    let m = AREA.live().into_iter().find(|m| {
        m.get("launcher").and_then(|v| v.as_int()).is_some_and(|l| launchers.contains(&l)) && reviewed_of(m).kind == reviewed.kind
    })?;
    let id = m.str("id")?;
    Some((AREA.sock_path(&id), AREA.meta_path(&id)))
}

/// 接收进程的说明里等着定的那几条（serve.rs 的 `save_meta` 写的 `review`）
pub fn waiting_of(meta: &Dict) -> Option<crate::cmd::remote::local::Review> {
    meta.dict("review").and_then(|r| crate::cmd::remote::local::Review::from_dict(&r))
}

/// 接收进程的说明里新评出来的意见（serve.rs 的 `finish` 写的 `note`）：第几次评的、通知的标题和正文。会话的宿主照它给手机推一条
/// （remote/host.rs 的 `review_note`）
pub fn note_of(meta: &Dict) -> Option<(i64, String, String)> {
    let n = meta.dict("note")?;
    let get = |k: &str| n.str(k).map(|s| s.to_string()).unwrap_or_default();
    Some((n.get("no").and_then(|v| v.as_int())?, get("title"), get("body")))
}

fn show_json(reviewed: &Tool) -> R<()> {
    let c = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
    let live: Vec<V> = live_of(reviewed).into_iter().map(V::Dict).collect();
    let d = dict! {
        "version" => 1, "kind" => "reviewer", "for" => reviewed.name, "reviewer" => doc(&c, reviewed), "sessions" => List::from_vec(live)
    };
    out!("{}", json::dumps(&V::Dict(d), json::LINE));
    Ok(())
}

fn show(reviewed: &Tool) -> R<()> {
    let c = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
    let p = picked(&c, reviewed);
    out!("{} 的会话由谁评审：{}", reviewed.product, p.as_ref().map_or("还没选".into(), |p| p.text()));
    if let Some(p) = &p {
        let label = reviewed.label;
        out!("  启动时加 --review 的会话才评审：{}", opener(reviewed));
        out!("  每做完一轮请它看一遍，做很久的一轮中途也看；有问题的在会话里说出来，你同意了才带给 {label}");
        let ask = match reviewed.kind {
            Kind::Claude => "在会话里用 /reviewer 接着问它".to_string(),
            _ => format!("在会话里下一句话开头写 {MARK} 才交给 {label}，远程会话里点「交给 {label}」"),
        };
        out!("  它在项目的一份副本里读代码、跑测试，动不了你的项目，命令不联网；{ask}");
        if p.api.is_none() {
            out!("  模型：{}（别的也能写）", p.tool.models.join("、"));
        }
        out!("  思考强度：{}{}", p.tool.efforts.join("、"), if p.tool.has_fast { "；快速模式：on、off" } else { "" });
    }
    let all = Tables::synced(reviewed)?.choices();
    if !all.is_empty() {
        out!("能选的账号（{} --account 编号 就换成它，写名字也行）：", command(reviewed));
        let synced = Synced::load();
        for (i, a) in all.iter().enumerate() {
            let more = a.more(&synced);
            let sep = if more.is_empty() { "" } else { " · " };
            let is_now = p.as_ref().is_some_and(|p| p.tool.kind == a.tool.kind && p.id == a.id);
            out!("  {}. {}{sep}{more}{}", i + 1, a.name(), if is_now { "（现在的）" } else { "" });
        }
    }
    let live = live_of(reviewed);
    if !live.is_empty() {
        out!("正在评审的会话：");
        for m in &live {
            let n = |k: &str| m.get(k).and_then(|v| v.as_int()).unwrap_or(0);
            let said = match m.str("state").as_deref() {
                Some("busy") => "，正在评审".to_string(),
                Some("failed") => format!("，上一次没成：{}", m.str("why").unwrap_or_default()),
                _ => String::new(),
            };
            let (name, cwd) = (m.str("name").unwrap_or_default(), m.str("cwd").unwrap_or_default());
            out!("  {name}  {cwd}  评了 {} 次，提了 {} 次意见{said}", n("rounds"), n("found"));
        }
    }
    out!("{}", usage(reviewed));
    Ok(())
}

// --- 会话启动时 ----------------------------------------------------------------------------------------------------------

/// 选好由谁评审了没有。没选、选的账号不在账号表里了是 Err：说怎么选
fn ready(c: &Dict, reviewed: &Tool) -> Result<Picked, String> {
    let how = format!("{}，再用 --review 启动", picks(reviewed));
    match picked(c, reviewed) {
        None => Err(format!("还没选 {} 的会话由谁评审：先运行 {how}", reviewed.product)),
        Some(p) if p.key.is_none() => Err(format!("选来评审的 {} 账号不在账号表里了：重新选一个（{how}）", p.tool.label)),
        Some(p) => Ok(p),
    }
}

/// 这种工具的会话由哪种工具的账号评审：选好了（账号还在账号表里）才有。允许远程启动的手机、电脑照它看起会话时能不能打开评审（启动器的
/// 说明，remote/template.rs），起的时候再看一次（remote/launch.rs）
pub fn reviewer_for(c: &Dict, reviewed: &Tool) -> Option<&'static Tool> {
    ready(c, reviewed).ok().map(|p| p.tool)
}

/// `review-ready`：启动时带了 `--review`（bash 的 `review_ready`，`CCA_TOOL` 是哪种工具）：选好由谁评审了没有。没有的打印怎么选，退出码 3
fn cmd_review_ready(args: &[String]) -> R<()> {
    crate::cmd::arity("cmd_review_ready", args, 0, 0)?;
    if let Err(why) = ready(&cfg_load()?, t()) {
        out!("{why}");
        return exit(3);
    }
    Ok(())
}

/// `review-open 程序 进程号 账号表的键 账号的名字 -- 用户参数…`：带了 `--review` 的会话启动前（bash 的 `review_prepare`，`CCA_TOOL` 是哪种
/// 工具）。打印三个变量：REVIEW_MOD（Claude Code 的 `--plugin-dir` 给的目录，别的工具是空的）、REVIEW_SOCK（交给会话的 `CCA_REVIEW_SOCK`：
/// mod、钩子照它找接收进程）、REVIEW_NOTE（开不了的原因，启动时说一句：不是交互的会话、`review_ready` 看过以后账号又没了、这一版 Claude Code
/// 不认 mod……）。接收进程看着这个 cca（进程号）和会话，都不在了就收场
fn cmd_review_open(args: &[String]) -> R<()> {
    if args.len() < 5 || args[4] != "--" {
        return die("TypeError: review-open 的参数不对");
    }
    let (bin, pid, key, name, user) = (&args[0], &args[1], &args[2], &args[3], &args[5..]);
    let reviewed = t();
    let (mut dir, mut sock, mut note) = (String::new(), String::new(), String::new());
    let interactive = match reviewed.kind {
        Kind::Claude => crate::cmd::remote::template::claude_interactive(user),
        Kind::Codex => crate::cmd::codex::codex_interactive(user),
        Kind::Agy => crate::cmd::agy::agy_interactive(user),
    };
    let opened = if interactive {
        ready(&cfg_load()?, reviewed).and_then(|_| {
            // Claude Code 带 mod；Codex 的钩子在 `py launch-args` 里已经加上了，agy 的是全局的插件（hook.rs）：只要接收进程
            let o = match reviewed.kind {
                Kind::Claude => AREA.open(bin)?,
                Kind::Codex => AREA.open_bare()?,
                Kind::Agy => hook::agy_plugin().and_then(|()| AREA.open_bare())?,
            };
            AREA.start(&o.id, &["review-serve", &o.id, pid, key, name, reviewed.name]).map(|()| o)
        })
    } else {
        Err("它不是交互的会话（-p、子命令这些做完就退出）".to_string())
    };
    match opened {
        Ok(o) => (dir, sock) = (o.dir, o.sock),
        Err(why) => note = format!("这个会话没有并行评审：{why}"),
    }
    sh(&[("REVIEW_MOD", &dir), ("REVIEW_SOCK", &sock), ("REVIEW_NOTE", &note)]);
    Ok(())
}

// --- 评审的那个进程的限制 ------------------------------------------------------------------------------------------------

/// 评审干活的地方（`<编号>.tmp/`，在 ~/.cca 外面：`~/.cca/review` 它读不到）。一个会话一份，收场时删掉
#[derive(Clone)]
pub struct Desk {
    /// 项目的副本（copy.rs），也是 Codex 的工作目录
    pub work: String,
    /// 它的 TMPDIR
    pub tmp: String,
}

impl Desk {
    fn at(base: &str) -> Desk {
        Desk { work: path::join(base, "work"), tmp: path::join(base, "t") }
    }

    /// 副本的 `.git`：总有一个（不是 git 的项目是空的），它写不了——Codex 自己在副本里运行 git，不在沙箱里，不能让它放一份能运行程序的
    /// 配置进去
    fn git(&self) -> String {
        path::join(&self.work, ".git")
    }

    /// 新准备一份空的。放它们的文件夹改成 0500：评审写得了 work 和 t，要是能把 work 挪进 t、改了 .git 再挪回来，Codex 在副本里运行
    /// git 时就会照它的配置运行程序（沙箱只看路径，挪不挪得动归这一层的权限管）
    fn prepare(id: &str) -> io::Result<Desk> {
        let base = AREA.prepare_tmp(id)?;
        let d = Desk::at(&base);
        for p in [&d.work, &d.tmp, &d.git()] {
            fs::makedirs_mode(p, 0o700)?;
        }
        fs::chmod(&base, 0o500)?;
        Ok(d)
    }

    /// 准备好了的
    fn existing(id: &str) -> Option<Desk> {
        let d = Desk::at(&AREA.existing_tmp(id)?);
        let ok = |p: &str| path::isdir(p) && !path::islink(p);
        (ok(&d.work) && ok(&d.tmp) && ok(&d.git())).then_some(d)
    }
}

/// 这一次启动的是评审的进程（agent.rs 设的 `CCA_REVIEWER`）
pub fn is_reviewer() -> bool {
    getenv("CCA_REVIEWER").is_some_and(|v| !v.is_empty())
}

/// 当评审的 Claude Code 在副本里干活，没人答「信任这个文件夹吗」：预先记上信任的（link/shared.rs 的 `trusted_dirs`）是副本自己。不能记上面
/// 哪一层：副本里总有 `.git`，这时 Claude Code 只认它自己那一条（4.1.6、4.1.7 记的是上两层，每次都停在那一句上）。会话结束、副本删掉
/// 以后这一条跟着去掉（`drop_gone`，接收进程收场时同步一次：serve.rs 的 `forget_desk`）
pub fn reviewer_trust_dir() -> Option<String> {
    if !is_reviewer() || t().kind != Kind::Claude {
        return None;
    }
    Desk::existing(&getenv("CCA_REVIEWER")?).map(|d| d.work)
}

/// 放各个会话的副本的那一层，照 .claude.json 里记的写法（解开链接以后的）
pub fn desks_dir() -> String {
    path::realpath(&AREA.tmp_root_dir())
}

/// 评审的进程只这一次加在参数前面的（`py launch-args`）：只写得了副本，命令不联网，用不着的都关掉；和它的 TMPDIR（副本旁边的 t，它的
/// 命令写得了：bash 到最后才换上，起它的这一路照用原来的）。加不上是 Err（原因）：bash 不启动它
pub fn launch_args(tool: &Tool, key: &str) -> Result<(Vec<String>, String), String> {
    let id = getenv("CCA_REVIEWER").unwrap_or_default();
    let desk = Desk::existing(&id).ok_or("没有给它干活的文件夹".to_string())?;
    let args = match tool.kind {
        Kind::Codex => codex_args(key, &desk)?,
        Kind::Agy => vec![format!("--gemini_dir={}", overlay(key, &id, &desk)?)],
        Kind::Claude => claude::launch_args(key, &desk)?,
    };
    Ok((args, desk.tmp))
}

/// Codex 关掉的功能（这一版认的才加）：评审只要读文件、跑命令、查网页
const CODEX_OFF: &[&str] = &[
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "computer_use",
    "browser_use",
    "in_app_browser",
    "image_generation",
    "goals",
    "tool_suggest",
];

/// Codex：沙箱里只写得了副本和它的 TMPDIR、命令不联网（guard.rs），关掉不归沙箱管的（MCP 服务、插件、钩子），不照文件夹自己的 .codex
/// 配置，也不读副本里的 AGENTS.md（项目里的话不是给评审的规矩，还可能是链到别处的），不留进输入历史、不弹通知。
///
/// 网页只查 OpenAI 存好的（`cached`），不现去打开：它读得到项目，现打开的网址里写得下东西。第三方 API 账号的接口不一定有这个工具，关掉
fn codex_args(key: &str, desk: &Desk) -> Result<Vec<String>, String> {
    use super::accounts::toml_str;
    let mut out = super::guard::codex_reviewer(key, &[&desk.work, &desk.tmp], &[&desk.git()])?;
    let known = super::fingerprint::sample::codex_features(&getenv("CCA_BIN").unwrap_or_default(), &desk.work);
    for f in CODEX_OFF.iter().filter(|f| known.iter().any(|k| k == *f)) {
        out.extend(["--disable".to_string(), f.to_string()]);
    }
    let table = fs::load_quiet(&crate::core::tool::codex().table).and_then(|v| v.as_dict()).unwrap_or_default();
    let api = table.get(key).is_some_and(|v| crate::core::model::is_api(&v));
    let mut config: Vec<String> = [
        "notify=[]",
        if api { "web_search=\"disabled\"" } else { "web_search=\"cached\"" },
        "history.persistence=\"none\"",
        "check_for_update_on_startup=false",
        "agents.enabled=false",
        "project_doc_max_bytes=0",
    ]
    .map(String::from)
    .to_vec();
    config.push(super::guard::untrusted_arg(&desk.work));
    let off: Vec<String> =
        super::guard::codex_mcp_servers(key)?.iter().map(|n| format!("{}={{enabled=false}}", toml_str(n))).collect();
    if !off.is_empty() {
        config.push(format!("mcp_servers={{{}}}", off.join(", ")));
    }
    for c in config {
        out.extend(["-c".to_string(), c]);
    }
    Ok(out)
}

/// Antigravity：另一个数据目录（kid.rs 的 `agy_dir`），里面的设置是评审自己的一份（guard.rs 的 `agy_reviewer`）：命令在 agy 的沙箱里跑，不用
/// 问，只写得了副本和 TMPDIR；要出沙箱、写别处的它来问，agent.rs 一律不许
fn overlay(key: &str, id: &str, desk: &Desk) -> Result<String, String> {
    let project = AREA.meta(id).and_then(|m| m.str("cwd")).filter(|d| !d.is_empty()).ok_or("没有这个会话的评审")?;
    let mine = kid::agy_settings();
    // 会话的文件夹本来就写不了（没放行的它来问，agent.rs 不许，那一轮也就停了）：明说不许，它当场知道，接着做别的
    let project = path::realpath(&project);
    let around = desk.work.starts_with(&format!("{}/", project.trim_end_matches('/'))) || project.contains(['(', ')']);
    let git = desk.git();
    let keep: Vec<&str> = if around { vec![&git] } else { vec![&git, &project] };
    let settings = dict! {
        "permissions" => super::guard::agy_reviewer(mine.get("permissions"), &[&desk.work, &desk.tmp], &keep)?,
        "enableTerminalSandbox" => true,
        "toolPermission" => "proceed-in-sandbox",
        "trustedWorkspaces" => List::new(),
    };
    // 模型开好对话再换（agent.rs）；默认的那个它没有时照用户平时用的
    if let Some(m) = mine.get("model").filter(|m| m.truthy()) {
        settings.set("model", m);
    }
    let bad = |e| format!("放不了评审用的 Antigravity 设置：{}", crate::py::fail::os_error_text(&e));
    kid::agy_dir(&AREA, key, id, &settings).map_err(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tool::{agy, claude, codex};

    /// 记号要在这句话的开头：前面的空白不算，全角的「＋」「：」也认，可以接着写几个；写在当中的、拆开写的不算。记录里去掉它们
    #[test]
    fn the_mark_starts_the_prompt() {
        let of = |s: &'static str| {
            let (m, rest) = marks(s);
            assert_eq!(unmarked(s), rest, "{s:?}");
            (m.give, m.anew, m.swap, rest)
        };
        for (s, rest) in [("+评审 看看", "看看"), ("  +评审", ""), ("\n＋评审 修一下", "修一下"), ("＋评审", "")]
        {
            assert_eq!(of(s), (true, false, None, rest), "{s:?}");
        }
        for s in ["评审", "看看 +评审", "+ 评审", "", "+评", "重开评审", "再 +重开评审", "+重开", "+换", "换评审:乙", "+1"]
        {
            assert_eq!(of(s), (false, false, None, s), "{s:?}");
        }
        for (s, rest) in [("+重开评审", ""), ("  ＋重开评审 接着改", "接着改"), ("＋重开评审\n改一下", "改一下")]
        {
            assert_eq!(of(s), (false, true, None, rest), "{s:?}");
        }
        for (s, who, rest) in [
            ("+换评审", "", ""),
            ("＋换评审 先别改", "", "先别改"),
            ("+换评审:2", "2", ""),
            ("+换评审：工作 接着改", "工作", "接着改"),
            ("+换评审: b@example.com\n改一下", "b@example.com", "改一下"),
            ("+换评审： ", "", ""),
            ("+换评审:-x", "-x", ""),
            ("+换评审成 Gemini", "", "成 Gemini"),
        ] {
            assert_eq!(of(s), (false, false, Some(who.into()), rest), "{s:?}");
        }
        assert_eq!(of("+重开评审 +评审 再改"), (true, true, None, "再改"));
        assert_eq!(of("+评审 ＋换评审:乙+评审"), (true, false, Some("乙+评审".into()), ""));
        assert_eq!(of("+换评审:乙 +评审 +重开评审"), (true, true, Some("乙".into()), ""));
        let two = marks("+换评审:甲").0.and(marks("+评审 +换评审:乙").0);
        assert_eq!((two.give, two.swap.as_deref()), (true, Some("乙")), "几句都写了：照后写的");
    }

    /// 会话里 `/reviewer` 后面写的：只写了工具、`--account` 没写账号的要一份名单
    #[test]
    fn which_ask_for_the_list() {
        let of = |s: &str| wants_list(s, claude()).map(|t| t.map(|t| t.name));
        assert_eq!(
            [of("--account"), of(" --account "), of("codex"), of("agy:")],
            [Some(None), Some(None), Some(Some("codex")), Some(Some("agy"))]
        );
        for s in ["--account 乙", "codex:乙", "codex --model x", "claude", "off", "--model", ""] {
            assert_eq!(of(s), None, "{s:?}");
        }
    }

    /// 只写了账号的在两种工具里找：编号目录名、别名、邮箱一样的，名单里第几个，唯一的开头；对得上几个的说清楚
    #[test]
    fn finds_an_account_by_name() {
        let table = |rows: &[(&str, V)]| {
            let d = Dict::new();
            rows.iter().for_each(|(k, v)| d.set(*k, v.clone()));
            d
        };
        let api = V::Dict(dict! { "id" => "gw", "base_url" => "https://gw.example.com/v1" });
        let codex_table =
            table(&[("工作(a@example.com)", V::from("US-A")), ("备用(b@example.com)", V::from("US-A")), ("网关", api)]);
        let agy_table = table(&[("工具(a@example.com)", V::from("US-A")), ("(2c@example.com)", V::from("US-A"))]);
        let t = Tables(vec![(codex(), codex_table), (agy(), agy_table)]);
        let of = |who: &str| t.named(who).map(|c| c.name()).unwrap_or_else(|e| e);
        for (who, want) in [
            ("工作", "ChatGPT · 工作"),
            ("b@example.com", "ChatGPT · 备用"),
            ("B@Example", "ChatGPT · 备用"),
            ("工具(a@example.com)", "Gemini · 工具"),
            ("网", "ChatGPT · 网关"),
            ("2", "ChatGPT · 备用"),
            ("5", "Gemini · 2c@example.com"),
            ("2c", "Gemini · 2c@example.com"),
            ("没有", "没有匹配的账号: 没有"),
            ("0", "没有匹配的账号: 0"),
            ("a@example.com", "「a@example.com」对得上几个账号：ChatGPT · 工作、Gemini · 工具。写全一点，或者写上是哪种工具的，像 codex:a@example.com"),
            ("工", "「工」对得上几个账号：ChatGPT · 工作、Gemini · 工具。写全一点，或者写上是哪种工具的，像 codex:工"),
        ] {
            assert_eq!(of(who), want, "{who}");
        }
        // 第三方 API 账号照账号表里它自己的编号认：程序开始以后才加的也认得
        let all = t.choices();
        assert_eq!((all[2].id.as_str(), all[2].api.as_deref()), (ident("gw").as_str(), Some("gw.example.com")));
        assert_eq!(of(&all[2].id), "ChatGPT · 网关");
        assert_eq!(all[0].pick(), format!("codex:{}", ident("a@example.com")));
        // 写着工具的
        let find = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            t.find(&Asked::parse(&args, claude()).unwrap(), &Dict::new(), claude())
                .map(|(t, id)| format!("{}:{id}", t.name))
                .map_err(|m| (m.said, m.usage))
        };
        assert_eq!(find(&["codex:备用"]), Ok(format!("codex:{}", ident("b@example.com"))));
        assert_eq!(find(&["agy:1"]), Ok(format!("agy:{}", ident("a@example.com"))));
        assert_eq!(find(&["agy"]), Ok(format!("agy:{}", ident("a@example.com"))));
        assert_eq!(find(&["--account", "备用", "--effort", "high"]), Ok(format!("codex:{}", ident("b@example.com"))));
        assert_eq!(find(&[&all[2].pick()]), Ok(all[2].pick()));
        assert_eq!(find(&["codex:没有"]), Err(("没有匹配的账号: 没有".into(), false)));
        assert_eq!(find(&["--account=-x"]), Err(("没有匹配的账号: -x".into(), false)), "+换评审:-x");
        assert_eq!(find(&["claude:甲"]), Err((usage(claude()), true)));
    }

    #[test]
    fn which_account() {
        let c = |v: &str| dict! { "reviewer" => v };
        let of = |v: &str| target_of(&c(v), claude()).map(|(t, id)| (t.name, id));
        assert_eq!(of("codex:a-b-c12345"), Some(("codex", "a-b-c12345".to_string())));
        assert_eq!(of("agy:x"), Some(("agy", "x".to_string())));
        for bad in ["claude:x", "codex:", "codex", "", "gemini:x"] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert!(target_of(&Dict::new(), claude()).is_none() && target_of(&dict! { "reviewer" => 3 }, claude()).is_none());
        // Codex、agy 的会话各是一项；同一种工具自己评自己不行
        let both = dict! { "reviewer" => "codex:x", "reviewer_codex" => "claude:c1", "reviewer_agy" => "agy:g1" };
        assert_eq!(target_of(&both, codex()).map(|(t, id)| (t.name, id)), Some(("claude", "c1".to_string())));
        assert!(target_of(&both, agy()).is_none());
        // 启动时带了 `--review` 能不能开：没选的、选的账号不在账号表里了的都说怎么选
        let why = |c: &Dict, t: &Tool| ready(c, t).err().unwrap_or_default();
        assert_eq!(
            why(&Dict::new(), codex()),
            "还没选 Codex 的会话由谁评审：先运行 cca codex reviewer claude[:账号] 或 cca codex reviewer agy[:账号]，再用 --review 启动"
        );
        assert!(why(&c("agy:gone"), claude())
            .starts_with("选来评审的 Gemini 账号不在账号表里了：重新选一个（cca reviewer codex[:账号] 或 "));
        assert!(reviewer_for(&Dict::new(), codex()).is_none() && reviewer_for(&c("agy:gone"), claude()).is_none());
        let off = r#"{"tool": null, "id": null, "key": null, "name": null, "model": null, "effort": null, "fast": null, "default": null, "choices": null}"#;
        assert_eq!(json::dumps(&V::Dict(doc(&Dict::new(), claude())), json::LINE), off);
        let all = docs(&both);
        assert_eq!(all.keys().into_iter().map(|k| k.to_string()).collect::<Vec<_>>(), ["claude", "codex", "agy"]);
        assert_eq!(all.dict("codex").and_then(|d| d.str("tool")).as_deref(), Some("claude"));
        assert_eq!(json::dumps(&all.get("agy").unwrap(), json::LINE), off);
        // 不在账号表里了的：还说得出用什么模型
        let d = doc(&c("agy:gone"), claude());
        assert!(d.get("key").is_some_and(|v| v.is_none()));
        assert_eq!((d.str("model").as_deref(), d.str("effort").as_deref()), (Some("gemini-4-neon"), Some("xhigh")));
        assert_eq!(d.dict("choices").unwrap().get("fast").and_then(|v| v.as_bool()), Some(false));
        // Claude 当评审：默认的 opus · xhigh，有快速模式
        let d = doc(&dict! { "reviewer_agy" => "claude:gone" }, agy());
        assert_eq!((d.str("model").as_deref(), d.str("effort").as_deref()), (Some("opus"), Some("xhigh")));
        assert_eq!(d.dict("choices").unwrap().get("fast").and_then(|v| v.as_bool()), Some(claude().has_fast));
        // 三种工具的会话各记在哪一项
        assert_eq!([claude(), codex(), agy()].map(cfg_key), ["reviewer", "reviewer_codex", "reviewer_agy"]);
    }

    /// 模型这几样：没设的是默认的，写坏了的不算；第三方 API 账号各记各的，没设的照它自己的
    #[test]
    fn knobs_from_the_config() {
        let codex = reviewer_tool("codex", claude()).unwrap();
        let agy = reviewer_tool("agy", claude()).unwrap();
        assert!(reviewer_tool("claude", claude()).is_none() && reviewer_tool("claude", agy).is_some());
        let c = json::loads(
            r#"{"reviewer_knobs": {"codex": {"effort": "high", "fast": false}, "agy": {"model": "gemini-4-carbon", "effort": "ultra", "fast": true},
                "codex:api-1": {"model": "glm-5"}, "codex:api-2": {"model": "-x"}}}"#,
        );
        let c = c.unwrap().as_dict().unwrap();
        let text = |t, id: &str, api| knobs_of(&c, t, id, api).text("");
        assert_eq!(Knobs::usual(codex, false).text(""), "gpt-6.3-astra · xhigh · Fast");
        assert_eq!(text(codex, "a", false), "gpt-6.3-astra · high");
        assert!(!knobs_of(&c, codex, "a", false).chosen && knobs_of(&c, agy, "a", false).chosen);
        assert_eq!(Knobs::usual(agy, false).text(""), "gemini-4-neon · xhigh");
        assert_eq!(text(agy, "a", false), "gemini-4-carbon · xhigh");
        assert_eq!(text(codex, "api-1", true), "glm-5");
        assert_eq!(text(codex, "api-2", true), "账号自己的模型");
        // 账号表里写着模型的说是哪个，另外设过的还是设的那个
        assert_eq!(knobs_of(&c, codex, "api-2", true).text("kimi-k2"), "kimi-k2");
        assert_eq!(knobs_of(&c, codex, "api-1", true).text("kimi-k2"), "glm-5");
        // Claude 当评审：照评审的账号记，它评哪种工具的会话都一样
        assert_eq!(knobs_of(&c, claude(), "a", false).text(""), "opus · xhigh");
    }

    #[test]
    fn flags_into_the_config() {
        let parse = |s: &str| Asked::parse(&s.split(' ').filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>(), claude());
        let codex = reviewer_tool("codex", claude()).unwrap();
        let agy = reviewer_tool("agy", claude()).unwrap();
        let c = Dict::new();
        let knobs = |c: &Dict| json::dumps(&c.get(KNOBS_KEY).unwrap_or(V::None), json::LINE);
        parse("codex --model gpt-6.2-sol --effort=high --fast off").unwrap().save(&c, codex, "codex").unwrap();
        assert_eq!(knobs(&c), r#"{"codex": {"model": "gpt-6.2-sol", "effort": "high", "fast": false}}"#);
        // agy 的模型编号里连着强度的拆开；另外写了强度的照写的
        parse("--model gemini-4-neon-xhigh").unwrap().save(&c, agy, "agy").unwrap();
        parse("agy:x --model gemini-4-neon-xhigh --effort low").unwrap().save(&c, agy, "agy:x").unwrap();
        assert!(knobs(&c).contains(
            r#""agy": {"model": "gemini-4-neon", "effort": "xhigh"}, "agy:x": {"model": "gemini-4-neon", "effort": "low"}"#
        ));
        for s in ["agy", "agy:x"] {
            parse("--model default --effort default").unwrap().save(&c, agy, s).unwrap();
        }
        parse("--model default --effort default --fast default").unwrap().save(&c, codex, "codex").unwrap();
        assert!(!c.has(KNOBS_KEY), "都是默认的：不留");
        assert!(parse("--effort ultra").unwrap().save(&c, codex, "codex").unwrap_err().contains("low、medium"));
        assert!(parse("--fast on").unwrap().save(&c, agy, "agy").unwrap_err().contains("没有快速模式"));
        for bad in ["codex agy", "--model", "--model=", "--model a\u{200b}b", "--fast yes", "--speed 1", "off --fast on"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// Codex 的底栏、agy 的状态栏里评审的那一段（接收进程的说明里写着的）：有等着定的说开头写 +评审，按钮定了交的说等它接着做时带去
    #[test]
    fn the_status_line_part() {
        let m = |j: &str| json::loads(j).unwrap().as_dict().unwrap();
        let codex = crate::core::tool::codex();
        assert_eq!(line_of(&m(r#"{"bar":""}"#), codex), None, "没开评审");
        assert!(!line_of(&m(r#"{"bar":"评审 opus high · a","last":"上次没问题"}"#), codex).unwrap().1);
        let (text, warn) = line_of(&m(r#"{"bar":"评审 opus high · a","last":"上次有问题","offered":1}"#), codex).unwrap();
        assert_eq!((text.as_str(), warn), ("评审 opus high · a · 上次有问题 · 开头写 +评审 交给 ChatGPT", true));
        let (text, warn) = line_of(&m(r#"{"bar":"评审 opus high · a","offered":0,"deliver":1}"#), codex).unwrap();
        assert_eq!((text.as_str(), warn), ("评审 opus high · a · 意见等它接着做时交给 ChatGPT", false));
    }
}
