//! 并行评审（docs/dev/review.md）：Claude Code 的会话每做完一轮，请选定的 Codex 或 Antigravity 账号在旁边看一遍；有问题的在会话里
//! 显示出来，用户提交下一句话时问一句交不交给 Claude，交的随这句话带去（不替用户开新的一轮）。
//!
//! - 选哪个账号、用什么模型（`cca reviewer`，config.json 的 `reviewer`、`reviewer_knobs`）：这个文件
//! - `review-open`（bash 的 `review_prepare`）：交互的 Claude Code 会话启动前准备好它的 mod 和接收进程（mods.rs）
//! - `review-serve`（serve.rs）：接收进程，收 mod 交来的对话（record.rs），请评审的那个进程看（agent.rs），记下谁评过谁（log.rs）
//! - 评审的那个进程是照平时那样经 cca 启动的 Codex（app-server）、Antigravity（acp）：选节点、核对出口、会话的名额都一样，带着
//!   `CCA_REVIEWER`，`launch_args` 给它加上限制（只写得了项目的副本，命令不联网，读不到登录凭证），加不上就不启动

mod agent;
mod copy;
mod diff;
mod log;
mod record;
mod serve;
mod transcript;

pub use log::{logs, map, Links};

use super::mods::Area;
use super::Cmd;
use crate::core::base::{sh, Lock, CFG};
use crate::core::ctx::{cfg_save, ctx};
use crate::core::model::{acct_id, api_host, base_order, cfg_load, name_of};
use crate::core::tool::{tools, Kind, Tool, Using};
use crate::dict;
use crate::out;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::{die, exit, fs, json, path, R};
use std::io;

pub const CMDS: &[Cmd] = &[
    Cmd::all("reviewer", cmd_reviewer),
    Cmd::all("review-open", cmd_review_open),
    Cmd::all("review-serve", serve::cmd_review_serve),
];

/// config.json 里选的账号：`工具:账号目录名`
const CFG_KEY: &str = "reviewer";
/// 另外设的模型、思考强度：`{"codex": {"model", "effort", "fast"}, "agy": {…}, "codex:账号目录名": {…}}`，只写改过的几项。第三方 API 账号
/// 各记各的（它的接口有什么模型，和官方的不是一回事）。不并进 `reviewer`：旧版的 cca 会把整串当成账号
const KNOBS_KEY: &str = "reviewer_knobs";

/// 这个会话的 mod（plugin/）：挂的钩子和 register.tsx 里的一样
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
    /// 默认的（2026-12-20 用户定的）
    fn usual(tool: &Tool, api: bool) -> Knobs {
        let (model, effort, fast) = match tool.kind {
            _ if api => ("", "", false),
            Kind::Agy => ("gemini-4-carbon", "high", false),
            _ => ("gpt-6.3-astra", "xhigh", true),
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

    /// 对话发给谁：官方账号是 OpenAI、Google，第三方 API 账号是它的接口
    fn sent_to(&self) -> &str {
        match (&self.api, self.tool.kind) {
            (Some(host), _) => host,
            (None, Kind::Agy) => "Google",
            _ => "OpenAI",
        }
    }
}

/// 选了评审的账号没有（不看它还在不在）
pub fn is_on(c: &Dict) -> bool {
    target_of(c).is_some()
}

fn target_of(c: &Dict) -> Option<(&'static Tool, String)> {
    let s = c.str(CFG_KEY)?;
    let (name, id) = s.split_once(':')?;
    let tool = reviewer_tool(name)?;
    (!id.is_empty()).then(|| (tool, id.to_string()))
}

/// 选定的；没选、写得不像样是 None
pub fn picked(c: &Dict) -> Option<Picked> {
    let (tool, id) = target_of(c)?;
    let table = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()).unwrap_or_default();
    let key = table.keys().into_iter().find(|k| acct_id(k, tool) == id).map(|k| k.to_string());
    let entry = key.as_deref().and_then(|k| table.get(k)).and_then(|v| v.as_dict());
    let own = entry.as_ref().and_then(|d| d.str("model")).map(|m| m.to_string()).unwrap_or_default();
    let api = entry.map(|d| api_host(&d));
    let knobs = knobs_of(c, tool, &id, api.is_some());
    Some(Picked { tool, id, key, api, own, knobs })
}

/// 能当评审的工具（Claude Code 是被评审的）
fn reviewer_tool(name: &str) -> Option<&'static Tool> {
    tools().iter().find(|t| t.name == name && t.kind != Kind::Claude)
}

/// 给 App 的（`_gui state` 的 config.reviewer、`cca reviewer --json`）：哪种工具、账号目录名、账号表的键、显示的名字；用的模型（`model`、
/// `effort` 是 null：照账号自己的）、默认的、能换成哪些。没选时都是 null，选的账号不在账号表里了时 key、name 是 null
pub fn doc(c: &Dict) -> Dict {
    let p = picked(c);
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

/// 能换成哪些：模型是常用的几个（别的用 `cca reviewer --model` 写），第三方 API 账号的不知道有哪些
fn choices(p: &Picked) -> Dict {
    let list = |l: &[&str]| List::from_vec(l.iter().map(|s| V::from(*s)).collect());
    let models = if p.api.is_some() { List::new() } else { list(p.tool.models) };
    dict! { "models" => models, "efforts" => list(p.tool.efforts), "fast" => p.tool.has_fast }
}

const USAGE: &str =
    "用法：cca reviewer codex[:账号] 或 cca reviewer agy[:账号]，后面可以加 --model 模型、--effort low|medium|high|xhigh|max、\
--fast on|off（写 default 是改回默认的；只换这几样时不用写账号），关掉：cca reviewer off，评过哪些会话：cca reviewer log";

/// 命令行上给的。模型这几样：None 是没提，Some(None) 是改回默认的
#[derive(Debug, Default, PartialEq)]
struct Asked {
    target: Option<String>,
    model: Option<Option<String>>,
    effort: Option<Option<String>>,
    fast: Option<Option<bool>>,
}

impl Asked {
    fn parse(args: &[String]) -> Result<Asked, String> {
        let mut a = Asked::default();
        let mut words = args.iter().map(|s| s.trim());
        while let Some(w) = words.next() {
            if !w.starts_with('-') {
                if w.is_empty() || a.target.is_some() {
                    return Err(USAGE.into());
                }
                a.target = Some(w.to_string());
                continue;
            }
            let (flag, value) = w.split_once('=').map_or((w, None), |(f, v)| (f, Some(v)));
            if !matches!(flag, "--model" | "--effort" | "--fast") {
                return Err(format!("不认识的参数：{flag}\n{USAGE}"));
            }
            let v =
                value.or_else(|| words.next()).filter(|v| !v.is_empty()).ok_or_else(|| format!("{flag} 后面要写值\n{USAGE}"))?;
            let set = (v != "default").then(|| v.to_string());
            match flag {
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
        if a.target.as_deref() == Some("off") && a != (Asked { target: a.target.clone(), ..Asked::default() }) {
            return Err(USAGE.into());
        }
        Ok(a)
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

/// `reviewer [--json]|off|log [--json]|[工具[:账号]] [--model 模型] [--effort 强度] [--fast on|off]`（bash 的 `cca reviewer`）。没有参数：
/// 现在选的、正在评审的会话、怎么改。工具[:账号]：选它（账号照 `account_named` 找：别名、邮箱、编号；不写是这种工具上次用的）。改
/// config.json，手机上那台电脑的一栏跟着变，打印改完的那一句。不认得的、写错了的打印怎么用，退出码 3
fn cmd_reviewer(args: &[String]) -> R<()> {
    match args.first().map(|s| s.trim()) {
        None => return show(),
        Some("--json") if args.len() == 1 => return show_json(),
        Some("log") => return log::cmd_log(&args[1..]),
        _ => {}
    }
    let asked = match Asked::parse(args) {
        Ok(a) => a,
        Err(why) => {
            out!("{why}");
            return exit(3);
        }
    };
    let target = match asked.target.as_deref() {
        Some("off") => None,
        Some(t) => Some(find_account(t)?),
        None => match target_of(&cfg_load()?) {
            Some(t) => Some(t),
            None => {
                out!("并行评审还没打开：先选一个账号（cca reviewer codex[:账号]），或者把模型和账号写在一起");
                return exit(3);
            }
        },
    };
    let (was, now, bad) = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let state =
            |c: &Dict| (c.str(CFG_KEY).map(|s| s.to_string()), json::dumps(&c.get(KNOBS_KEY).unwrap_or(V::None), json::LINE));
        let was = state(&c);
        let mut bad = None;
        match &target {
            Some((tool, id)) => {
                c.set(CFG_KEY, format!("{}:{id}", tool.name));
                let api = picked(&c).is_some_and(|p| p.api.is_some());
                bad = asked.save(&c, tool, &slot(tool, id, api)).err();
            }
            None => {
                c.pop(CFG_KEY);
            }
        }
        if bad.is_none() && was != state(&c) {
            cfg_save(&c)?;
        }
        (was.clone(), (c.copy(), was.0 != state(&c).0, was == state(&c)), bad)
    };
    if let Some(why) = bad {
        out!("{why}");
        return exit(3);
    }
    let (c, moved, same) = now;
    let p = picked(&c);
    if same {
        out!("本来就是：{}", p.map_or("关着".into(), |p| p.text()));
        return Ok(());
    }
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏跟着变（remote/status.rs）
    match p {
        None => out!("并行评审关掉了：开着的会话也不再评审"),
        Some(p) if moved => {
            let opened =
                if was.0.is_some() { "以后每做完一轮" } else { "以后启动的 Claude Code 会话每做完一轮" };
            out!("{opened}，请 {}评审，用 {}：每一轮的对话会发给 {}，用这个账号的额度", p.name(), p.used(), p.sent_to())
        }
        Some(p) => out!("评审改用 {}：开着的会话从下一次评审起用它", p.used()),
    }
    Ok(())
}

/// 并行评审关着时说的（`/reviewer` 问它、换模型）
const OFF: &str = "并行评审关着：先用 cca reviewer 选一个账号";
/// 接收进程里等 `sync.lock` 最多几秒：别的命令拿着它的时候，别让整个接收进程卡住
const LOCK_WAIT: f64 = 5.0;

/// 会话里的 `/reviewer --model 模型 --effort 强度 --fast on|off`（接收进程收到的 `set`，serve.rs）：和 `cca reviewer --model …` 一样
/// 改 config.json 里现在选的那个账号的，这台电脑上开着的会话从下一次评审起都用它，以后启动的也是。换账号、关掉不在这里（对话发给
/// 谁、用谁的额度，那一句在 `cca reviewer` 和 App 的设置里说）。Ok、Err 都是回给用户的一句（Err：没有改）
pub fn set_knobs(text: &str) -> Result<String, String> {
    let args: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    let now = picked(&fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default()).ok_or(OFF)?;
    // 只写了要换哪一样、--help：说现在的、能换成哪些
    if args.iter().all(|a| matches!(a.as_str(), "--model" | "--effort" | "--fast" | "-h" | "--help")) {
        return Err(knobs_hint(&now));
    }
    let why = |w: &str| format!("{}\n{}", w.lines().next().unwrap_or_default(), knobs_hint(&now));
    let asked = Asked::parse(&args).map_err(|w| why(&w))?;
    if asked.target.is_some() {
        return Err(why("这里只换模型、思考强度和快速模式：换账号、关掉用 cca reviewer 或者 App 的设置"));
    }
    let not = |e: crate::py::fail::Fail| format!("没有改成：{e}");
    let _lock = Lock::within(LOCK_WAIT).map_err(not)?.ok_or("没有改成：cca 正在改别的设置，过一会儿再试")?;
    let c = cfg_load().map_err(not)?;
    let Some((tool, id)) = target_of(&c) else { return Err(OFF.into()) };
    let knobs = |c: &Dict| json::dumps(&c.get(KNOBS_KEY).unwrap_or(V::None), json::LINE);
    let was = knobs(&c);
    let api = picked(&c).is_some_and(|p| p.api.is_some());
    asked.save(&c, tool, &slot(tool, &id, api)).map_err(|w| why(&w))?;
    let p = picked(&c).ok_or(OFF)?;
    if knobs(&c) == was {
        return Ok(format!("本来就是：{}", p.text()));
    }
    cfg_save(&c).map_err(not)?;
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏跟着变（remote/status.rs）
    Ok(format!("评审改用 {}：这台电脑上的会话从下一次评审起都用它", p.used()))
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
    out.join("\n")
}

/// `工具[:账号]` 是哪个账号：(工具, 账号目录名)。不认得的说怎么用，退出码 3
fn find_account(want: &str) -> R<(&'static Tool, String)> {
    let (name, who) = want.split_once(':').unwrap_or((want, ""));
    let Some(tool) = reviewer_tool(name) else {
        out!("{USAGE}");
        return exit(3);
    };
    let _u = Using::tool(tool);
    let (c, table, _) = ctx()?;
    if table.is_empty() {
        out!("还没有 {} 账号：先 {} add", tool.label, tool.cmd);
        return exit(3);
    }
    let by_id = table.keys().into_iter().find(|k| acct_id(k, tool) == who).map(|k| k.to_string());
    let key = match by_id {
        Some(k) => k,
        None if !who.is_empty() => super::table::account_named(&table, who)?,
        // 没写：上次用的那个，没有就照账号表头一个
        None => {
            let last = tool.state(&c, false).str("last").filter(|k| table.has(k)).map(|k| k.to_string());
            last.or_else(|| base_order(&c, &table, tool).first().map(|k| k.to_string())).unwrap_or_default()
        }
    };
    Ok((tool, acct_id(&key, tool)))
}

fn show_json() -> R<()> {
    let c = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
    let live: Vec<V> = AREA.live().into_iter().map(V::Dict).collect();
    let d = dict! { "version" => 1, "kind" => "reviewer", "reviewer" => doc(&c), "sessions" => List::from_vec(live) };
    out!("{}", json::dumps(&V::Dict(d), json::LINE));
    Ok(())
}

fn show() -> R<()> {
    let c = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
    let p = picked(&c);
    out!("并行评审：{}", p.as_ref().map_or("关着".into(), |p| p.text()));
    if let Some(p) = &p {
        out!("  Claude Code 的会话每做完一轮请它看一遍，有问题的在会话里说出来，你同意了才带给 Claude（开着以后启动的会话才有）");
        out!("  它在项目的一份副本里读代码、跑测试，动不了你的项目，命令不联网；在会话里用 /reviewer 接着问它");
        if p.api.is_none() {
            out!("  模型：{}（别的也能写）", p.tool.models.join("、"));
        }
        out!("  思考强度：{}{}", p.tool.efforts.join("、"), if p.tool.has_fast { "；快速模式：on、off" } else { "" });
    }
    let live = AREA.live();
    if !live.is_empty() {
        out!("现在开着的会话：");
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
    out!("{USAGE}");
    Ok(())
}

// --- 会话启动时 ----------------------------------------------------------------------------------------------------------

/// `review-open 程序 进程号 账号表的键 账号的名字 -- 用户参数…`：Claude Code 的会话启动前（bash 的 `review_prepare`）。打印三个变量：
/// REVIEW_MOD（`--plugin-dir` 给的目录）、REVIEW_SOCK（交给 mod 的 `CCA_REVIEW_SOCK`）、REVIEW_NOTE（开不了的原因，启动时说一句）。
/// 没选评审的账号、不是交互的会话时都是空的。接收进程看着这个 cca（进程号）和 Claude Code，都不在了就收场
fn cmd_review_open(args: &[String]) -> R<()> {
    if args.len() < 5 || args[4] != "--" {
        return die("TypeError: review-open 的参数不对");
    }
    let (claude, pid, key, name, user) = (&args[0], &args[1], &args[2], &args[3], &args[5..]);
    let (mut dir, mut sock, mut note) = (String::new(), String::new(), String::new());
    if let Some(p) = picked(&cfg_load()?).filter(|_| crate::cmd::remote::template::claude_interactive(user)) {
        let opened = if p.key.is_none() {
            Err(format!("选的 {} 账号不在账号表里了（cca reviewer 重新选一个）", p.tool.label))
        } else {
            AREA.open(claude).and_then(|o| AREA.start(&o.id, &["review-serve", &o.id, pid, key, name]).map(|()| o))
        };
        match opened {
            Ok(o) => (dir, sock) = (o.dir, o.sock),
            Err(why) => note = format!("这个会话没有并行评审：{why}"),
        }
    }
    sh(&[("REVIEW_MOD", &dir), ("REVIEW_SOCK", &sock), ("REVIEW_NOTE", &note)]);
    Ok(())
}

// --- 评审的那个进程的限制 ------------------------------------------------------------------------------------------------

/// 评审干活的地方（`<编号>.tmp/`，在 ~/.cca 外面：`~/.cca/review` 它读不到）。一个会话一份，收场时删掉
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

/// 评审的进程只这一次加在参数前面的（`py launch-args`）：只写得了副本，命令不联网，用不着的都关掉；和它的 TMPDIR（副本旁边的 t，它的
/// 命令写得了：bash 到最后才换上，起它的这一路照用原来的）。加不上是 Err（原因）：bash 不启动它
pub fn launch_args(tool: &Tool, key: &str) -> Result<(Vec<String>, String), String> {
    let id = getenv("CCA_REVIEWER").unwrap_or_default();
    let desk = Desk::existing(&id).ok_or("没有给它干活的文件夹".to_string())?;
    let args = match tool.kind {
        Kind::Codex => codex_args(key, &desk)?,
        Kind::Agy => vec![format!("--gemini_dir={}", overlay(key, &id, &desk)?)],
        Kind::Claude => return Err("Claude Code 不能当评审".into()),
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

/// Antigravity：acp 不认 --settings，权限只能写在数据目录的 settings.json 里，所以给评审另一个数据目录（`~/.cca/review/<编号>.agy`，会话
/// 结束时一起删）：登录、会话记录、日志链到账号自己的（折合金额照旧认得出是哪个账号的），设置是自己的一份（guard.rs 的 `agy_reviewer`）：
/// 命令在 agy 的沙箱里跑，不用问，只写得了副本和 TMPDIR；要出沙箱、写别处的它来问，agent.rs 一律不许。每次启动都重新放一份
fn overlay(key: &str, id: &str, desk: &Desk) -> Result<String, String> {
    let tool = crate::core::tool::agy();
    let project = AREA.meta(id).and_then(|m| m.str("cwd")).filter(|d| !d.is_empty()).ok_or("没有这个会话的评审")?;
    let from = path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "gemini"]);
    let bad = |e: io::Error| format!("放不了评审用的 Antigravity 设置：{}", crate::py::fail::os_error_text(&e));
    let root = AREA.ensure_dir().map_err(bad)?;
    let to = path::join(&root, &format!("{id}.agy"));
    if path::lexists(&to) {
        fs::rmtree(&to).map_err(bad)?;
    }
    super::mods::ensure_private(&to).map_err(bad)?;
    // 登录的几份：有的才链（unified 的、App 的只在登录过以后才有）
    let tokens: Vec<String> = ["", "antigravity-cli"]
        .iter()
        .flat_map(|d| fs::listdir_sorted(&path::join(&from, d)).unwrap_or_default().into_iter().map(|n| path::join(d, &n)))
        .filter(|p| path::basename(p).contains("oauth-token"))
        .collect();
    // 账号目录里还没有的先建好：不然它在这里建自己的一份，折合金额就看不到了
    for n in ["conversations", "log"] {
        fs::makedirs_mode(&path::join_all(&[&from, "antigravity-cli", n]), 0o700).map_err(bad)?;
    }
    let rest = ["installation_id", "conversations", "log", "cache/onboarding.json"].map(|n| path::join("antigravity-cli", n));
    for rel in tokens.iter().chain(&rest) {
        let (src, dst) = (path::join(&from, rel), path::join(&to, rel));
        fs::makedirs_mode(&path::dirname(&dst), 0o700).map_err(bad)?;
        if path::exists(&src) {
            std::os::unix::fs::symlink(&src, &dst).map_err(bad)?;
        }
    }
    let mine = fs::load_quiet(&path::join_all(&[&tool.master, "antigravity-cli", "settings.json"]));
    let mine = mine.and_then(|v| v.as_dict()).unwrap_or_default();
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
    fs::save_json(&path::join_all(&[&to, "antigravity-cli", "settings.json"]), &V::Dict(settings), Some(0o600), false)
        .map_err(|e| format!("放不了评审用的 Antigravity 设置：{e}"))?;
    Ok(to)
}

/// 评审的对话标成归档的（agy 认 annotations 里的 `<对话>.pbtxt`）：不出现在 agy 的 /resume 列表里，会话库留着（折合金额要读）
fn agy_archive(key: &str, conv: &str) {
    if !super::fingerprint::clean::uuid_like(conv) {
        return;
    }
    let tool = crate::core::tool::agy();
    let notes = path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "gemini", "antigravity-cli", "annotations"]);
    let file = path::join(&notes, &format!("{conv}.pbtxt"));
    if fs::makedirs(&notes).is_ok() && !path::lexists(&file) {
        let _ = fs::put(&file, b"archived:true\n", 0o600);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_account() {
        let c = |v: &str| dict! { "reviewer" => v };
        let of = |v: &str| target_of(&c(v)).map(|(t, id)| (t.name, id));
        assert_eq!(of("codex:a-b-c12345"), Some(("codex", "a-b-c12345".to_string())));
        assert_eq!(of("agy:x"), Some(("agy", "x".to_string())));
        for bad in ["claude:x", "codex:", "codex", "", "gemini:x"] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert!(!is_on(&Dict::new()) && !is_on(&dict! { "reviewer" => 3 }));
        assert_eq!(
            json::dumps(&V::Dict(doc(&Dict::new())), json::LINE),
            r#"{"tool": null, "id": null, "key": null, "name": null, "model": null, "effort": null, "fast": null, "default": null, "choices": null}"#
        );
        // 不在账号表里了的：还说得出用什么模型
        let d = doc(&c("agy:gone"));
        assert!(d.get("key").is_some_and(|v| v.is_none()));
        assert_eq!((d.str("model").as_deref(), d.str("effort").as_deref()), (Some("gemini-4-carbon"), Some("high")));
        assert_eq!(d.dict("choices").unwrap().get("fast").and_then(|v| v.as_bool()), Some(false));
    }

    /// 模型这几样：没设的是默认的，写坏了的不算；第三方 API 账号各记各的，没设的照它自己的
    #[test]
    fn knobs_from_the_config() {
        let codex = reviewer_tool("codex").unwrap();
        let agy = reviewer_tool("agy").unwrap();
        let c = json::loads(
            r#"{"reviewer_knobs": {"codex": {"effort": "high", "fast": false}, "agy": {"model": "gemini-4-neon", "effort": "ultra", "fast": true},
                "codex:api-1": {"model": "glm-5"}, "codex:api-2": {"model": "-x"}}}"#,
        );
        let c = c.unwrap().as_dict().unwrap();
        let text = |t, id: &str, api| knobs_of(&c, t, id, api).text("");
        assert_eq!(Knobs::usual(codex, false).text(""), "gpt-6.3-astra · xhigh · Fast");
        assert_eq!(text(codex, "a", false), "gpt-6.3-astra · high");
        assert!(!knobs_of(&c, codex, "a", false).chosen && knobs_of(&c, agy, "a", false).chosen);
        assert_eq!(text(agy, "a", false), "gemini-4-neon · high");
        assert_eq!(text(codex, "api-1", true), "glm-5");
        assert_eq!(text(codex, "api-2", true), "账号自己的模型");
        // 账号表里写着模型的说是哪个，另外设过的还是设的那个
        assert_eq!(knobs_of(&c, codex, "api-2", true).text("kimi-k2"), "kimi-k2");
        assert_eq!(knobs_of(&c, codex, "api-1", true).text("kimi-k2"), "glm-5");
    }

    #[test]
    fn flags_into_the_config() {
        let parse = |s: &str| Asked::parse(&s.split(' ').filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>());
        let codex = reviewer_tool("codex").unwrap();
        let agy = reviewer_tool("agy").unwrap();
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
}
