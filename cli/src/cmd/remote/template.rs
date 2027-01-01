//! 远程启动用的模板（docs/dev/launch.md）：主人在这台机器上写好「哪个工具、带哪些参数」；允许远程启动的手机、电脑（配对表的 `launch`）挑一个
//! 模板、一个项目、一个账号起会话，再加一句开场白（launch.rs）：参数改不了，账号只能挑这个工具的账号表里会话走那台服务器的，项目只能在主人
//! 授权的目录里挑（dirs.rs）。模板也可以写死一个文件夹：起的时候就不挑了，也改不了。
//!
//! - 存在 `~/.cca/remote/templates.json`（600，改之前拿 `Lock`）：`{"v":1,"templates":[{"id","name","tool","dir","args","at"}]}`，
//!   `dir` 空的是起的时候挑（4.2.8 起；以前的都写着文件夹）。另外设了模型、思考强度、快速模式的还有 `model`、`effort`、`fast`（3.9.5 起，没设的不写：照工具自己的；[`Template::knob_args`]）。
//!   3.7.9 及以前的模板还带着账号（`account`）、3.7.12～3.9.0 的还带着归属的 Team（`team`）：读的时候不理，存的时候不再写。
//!   带着协作的还有 `swarm`：`{"allow":["工具:账号的编号"…],"max":N}`（[`TplSwarm`]：起的会话当多账号协作的领队）
//! - 模板不分 Team（2026-12-02 维护者定的）：不管在哪个 Team 的服务器上配对的设备都看得到、起得了它；能挑的账号照旧只有会话走那台服务器的
//!   （给手机的说明按服务器各算各的：`LaunchDoc::build`），一个能挑的都没有的模板不放进那台服务器的说明
//! - 摘要（`digest`）：工具、文件夹（起的时候挑的是空的）、参数（和另外设的模型、思考强度、快速模式）算出来的，放在给手机的说明里；手机起会话时
//!   带回来，和现在的对不上（模板改过了）就不起：手机上看到的参数就是要运行的
//! - 起会话时挑的账号（`Pick`）：给手机的说明里列出模板用到的工具的账号（会话走这台服务器的），各带一个按配对算的编号（和手机上
//!   「账号」页里同一个账号的编号一样：status.rs 的 `account_tag`），手机起会话时说用哪个（LAUNCH 的 `a`）
//! - `remote-template list [--json | --team 编号]`、`add`、`rm`：bash 的 `cca remote template`（PROTOCOL 9.4）

use super::far::{aid_of, clean, short_name, team_salt};
use super::status::account_tag;
use super::{dirs, launch, local, peers, relay};
use crate::cmd::agy::{agy_interactive, agy_line_ok, AGY_LINE_FLAG};
use crate::cmd::codex::codex_interactive;
use crate::cmd::hub::{HubKind, TeamTag};
use crate::cmd::settings::{home_tilde, launch_settings_problems_in, CLAUDE_VALUES, CODEX_VALUES};
use crate::core::base::{Lock, CFG};
use crate::core::model::{acct_id, is_api, name_of};
use crate::core::team::{index_path, team_path, teams, tid_ok};
use crate::core::tool::{fast_model, tools, Tool, Using};
use crate::dict;
use crate::py::fs;
use crate::py::hash::sha256_hex;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::rand::token_hex;
use crate::py::text::{sh_quote, sh_split};
use crate::py::time::time;
use crate::py::{die, R};
use std::collections::HashMap;
use std::rc::Rc;

/// 最多存这么多个（给手机的说明里也最多放这么多）
pub const MAX: usize = 16;
/// 给手机的说明里一个工具最多列几个能挑的账号（照账号表的先后）
const PICKS_MAX: usize = 16;
/// 给旧版的 App、cca 看的账号的名字（它们不认 `accounts`，照模板的 `a` 显示）：能挑的账号不止一个时
const ANY_ACCOUNT: &str = "启动时选账号";
/// 没写文件夹的模板，写文件夹的那个地方说什么（旧版的 App、cca 也照它显示：它们起不了这样的模板，那边说要更新）
pub(super) const ANY_DIR: &str = "启动时选项目";
const NAME_MAX: usize = 40;
/// 参数最多几个、合起来最多多少字节
const ARGS_MAX: usize = 64;
const ARGS_BYTES: usize = 4096;
/// 给手机的说明（明文）最多这么大：服务器收的密文最长 4096 个字符（base64），正好是 3072 个字节
pub const DOC_MAX: usize = 3072;
/// 模型的名字最长几个字（工具认的名字：Claude Code 的别名、完整的名字，Codex、agy 的模型名；agy 的还有带空格、括号的）
const MODEL_MAX: usize = 64;
const USAGE: &str = "用法：remote-template list [--json | --team 编号] | add 名字 工具 文件夹（空的：启动时选） [--replace 编号] [--model 模型] [--effort 思考强度] [--fast on|off] [--swarm-allow 工具:账号,… [--swarm-max N]] (-- 参数… | --args-line 一行参数) | rm 名字或编号";

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    /// 8 个小写十六进制字符
    pub id: String,
    pub name: String,
    pub tool: String,
    /// 绝对路径；空的是起的时候从授权目录里挑（dirs.rs）
    pub dir: String,
    pub args: Vec<String>,
    pub at: f64,
    /// 另外设的模型（[`model_ok`] 的）；None：不设，照工具自己的（账号的设置、工具的默认）
    pub model: Option<String>,
    /// 另外设的思考强度：这个工具的 `efforts` 里的一档
    pub effort: Option<String>,
    /// 快速模式开、关（只有 `has_fast` 的工具有）；None：照工具自己的（Codex 有的模型默认就是快的）
    pub fast: Option<bool>,
    /// 起的会话当多账号协作的领队（[`TplSwarm`]）；None：普通的会话
    pub swarm: Option<TplSwarm>,
}

/// 带着协作的模板（docs/dev/swarm.md「从模板开」）：起的会话当领队（只有 Claude Code、Codex 当得了：Antigravity 不从启动参数加载 MCP 服务），
/// 队员只能用 allow 里的账号（`工具:账号的编号`，`acct_id`：改别名不变；照这个排好、不重复），同时最多 max 个。账号是主人存模板时圈的：
/// 起的时候就算同意过（`cca swarm` 不再问，launch.rs 的 `spawn_session`）；手机挑的领队的账号在 allow 里的，这一次不给队员用
#[derive(Clone, Debug, PartialEq)]
pub struct TplSwarm {
    pub allow: Vec<String>,
    pub max: usize,
}

impl TplSwarm {
    /// 最多圈几个账号
    pub const ALLOW_MAX: usize = 32;

    /// 圈定的一个账号的写法：`工具:编号`（工具是 claude、codex、agy，编号是 `acct_id` 的样子：小写字母、数字、-）
    pub fn spec_ok(s: &str) -> bool {
        s.split_once(':').is_some_and(|(t, id)| {
            tool_named(t).is_some()
                && (1..=40).contains(&id.len())
                && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
    }

    /// 存着的样子（`{"allow":[…],"max":N}`）；不对的是 None
    fn of(v: &V) -> Option<TplSwarm> {
        let d = v.as_dict()?;
        let allow: Vec<String> = d
            .get("allow")?
            .as_list()?
            .items()
            .iter()
            .map(|v| v.as_str().filter(|s| TplSwarm::spec_ok(s)).map(str::to_string))
            .collect::<Option<_>>()?;
        let max = usize::try_from(d.get("max")?.as_int()?).ok()?;
        let mut sorted = allow.clone();
        sorted.sort();
        sorted.dedup();
        let ok = !allow.is_empty()
            && allow.len() <= TplSwarm::ALLOW_MAX
            && sorted == allow
            && (1..=crate::cmd::swarm::MAX_LIMIT).contains(&max);
        ok.then_some(TplSwarm { allow, max })
    }

    fn to_v(&self) -> V {
        let allow: Vec<V> = self.allow.iter().map(|a| V::from(a.as_str())).collect();
        V::Dict(dict! { "allow" => allow, "max" => self.max as i64 })
    }

    /// 圈定的账号现在在账号表里的那几个：(工具, 账号表的键)，照 allow 的先后（删掉了的不算）
    pub fn accounts(&self) -> Vec<(&'static Tool, String)> {
        let mut keys: HashMap<&'static str, Vec<String>> = HashMap::new();
        let mut out = Vec::new();
        for spec in &self.allow {
            let Some((tool, id)) = spec.split_once(':').and_then(|(t, id)| Some((tool_named(t)?, id))) else { continue };
            let mine = keys.entry(tool.name).or_insert_with(|| table_keys(tool));
            if let Some(k) = mine.iter().find(|k| acct_id(k, tool) == id) {
                out.push((tool, k.clone()));
            }
        }
        out
    }

    /// 给人看的样子（[`swarm_text`]）
    pub fn text(&self) -> String {
        let names: Vec<String> = self.accounts().iter().map(|(t, k)| format!("{} {}", t.label, short_name(&name_of(k)))).collect();
        swarm_text(&names, self.max)
    }
}

/// 模板的协作给人看的样子（who：`Claude 工作` 这样的，照圈的先后）：`协作：队员用 Claude 工作、ChatGPT frank（最多 4 个）`。
/// 这台机器上的模板、别的机器上的模板（start.rs 列的）都用它
pub fn swarm_text(who: &[String], max: usize) -> String {
    let who = if who.is_empty() { "圈的账号都不在了".to_string() } else { format!("队员用 {}", who.join("、")) };
    format!("协作：{who}（最多 {max} 个）")
}

/// 模型的名字能不能用：有、不长于 MODEL_MAX 个字，前后没有空白、不以 - 开头（不然会当成选项），没有控制字符、看不见的字符（`clean` 去掉的那些）
pub fn model_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= MODEL_MAX && s.trim() == s && !s.starts_with('-') && clean(s, usize::MAX) == s
}

fn file() -> String {
    path::join(&local::dir(), "templates.json")
}

/// 说明里用到的文件现在的样子：模板文件、授权目录，和能挑的账号用到的——各个工具的账号表、各个 Team 的配置（账号归谁、走哪台服务器），config.json
/// （选了由谁评审）。启动器隔几秒看一眼：变了就重算一遍说明（和原来的不一样才重发给手机）
pub fn stamp() -> Vec<peers::Stamp> {
    let mut out = vec![peers::stamp_of(&file()), dirs::stamp(), peers::stamp_of(&index_path()), peers::stamp_of(&CFG)];
    out.extend(tools().iter().map(|t| peers::stamp_of(&t.table)));
    for t in teams() {
        out.push(peers::stamp_of(&team_path(&t.id, "doc.json")));
        out.push(peers::stamp_of(&team_path(&t.id, "sync.json")));
    }
    out
}

/// 存着的一项；样子不对的不算（另外设的模型、思考强度、快速模式写坏了的也是：照它起的会话和手机上看到的会不一样）
fn row_of(d: &Dict) -> Option<Template> {
    let args: Option<Vec<String>> = d.get("args")?.as_list()?.items().iter().map(|v| v.as_str().map(str::to_string)).collect();
    // 没有这一项、是 null 的是不设；有的话要是对的
    let opt = |k: &str| match d.get(k) {
        None | Some(V::None) => Some(None),
        Some(v) => Some(Some(v)),
    };
    let tool = tool_named(&d.str("tool")?)?;
    let model = match opt("model")? {
        None => None,
        Some(v) => Some(v.as_str().filter(|m| model_ok(m))?.to_string()),
    };
    let effort = match opt("effort")? {
        None => None,
        Some(v) => Some(v.as_str().filter(|e| tool.efforts.contains(&&**e))?.to_string()),
    };
    let fast = match opt("fast")? {
        None => None,
        Some(v) => Some(v.as_bool().filter(|_| tool.has_fast)?),
    };
    // 协作：只有 Claude Code、Codex 的模板能带（领队）；写坏了的整个不算
    let swarm = match opt("swarm")? {
        None => None,
        Some(v) => Some(TplSwarm::of(&v).filter(|_| tool.name != "agy")?),
    };
    let t = Template {
        id: d.str("id")?.to_string(),
        name: d.str("name")?.to_string(),
        tool: tool.name.to_string(),
        dir: d.str("dir")?.to_string(),
        args: args?,
        at: d.get("at").and_then(|v| v.as_num()).unwrap_or(0.0),
        model,
        effort,
        fast,
        swarm,
    };
    let ok = peers::lower_hex(&t.id, 8) && !t.name.is_empty() && (t.dir.is_empty() || t.dir.starts_with('/'));
    ok.then_some(t)
}

/// 存着的模板（样子不对的那一项不算；同一个编号的只认头一个）
pub fn load() -> Vec<Template> {
    let Some(list) = fs::load_quiet(&file()).and_then(|j| j.as_dict()).and_then(|j| j.get("templates")).and_then(|v| v.as_list())
    else {
        return Vec::new();
    };
    let mut out: Vec<Template> = Vec::new();
    for v in list.items() {
        if let Some(t) = v.as_dict().and_then(|d| row_of(&d)) {
            if out.len() < MAX && !out.iter().any(|o| o.id == t.id) {
                out.push(t);
            }
        }
    }
    out
}

fn save(all: &[Template]) -> R<()> {
    local::ensure_dir()?;
    let list = List::new();
    for t in all {
        let row = dict! {
            "id" => t.id.as_str(), "name" => t.name.as_str(), "tool" => t.tool.as_str(), "dir" => t.dir.as_str(),
            "args" => t.args_v(), "at" => t.at
        };
        for (k, v) in t.knobs().items() {
            row.set(k, v);
        }
        list.push(row);
    }
    fs::save_json(&file(), &V::Dict(dict! { "v" => 1, "templates" => list }), Some(0o600), true)?;
    Ok(())
}

pub(super) fn tool_named(name: &str) -> Option<&'static Tool> {
    tools().iter().find(|t| t.name == name)
}

/// 没说照哪个模板、只说了用哪个工具的（`cca schedule add --tool`）：照这个工具自己的设置启动、文件夹由任务说。已经有这样一个（名字是 name，或者
/// 后面编了号的）就用它，没有就是一个还没存的（编号是空的；[`keep`] 存）
pub(super) fn plain(tool: &'static Tool, name: &str) -> Template {
    let own = |t: &Template| t.tool == tool.name && t.name.starts_with(name) && t.picks_dir() && t.line_ok() && t.swarm.is_none();
    load().into_iter().find(own).unwrap_or_else(|| Template {
        id: String::new(),
        name: name.to_string(),
        tool: tool.name.to_string(),
        dir: String::new(),
        args: Vec::new(),
        at: time(),
        model: None,
        effort: None,
        fast: None,
        swarm: None,
    })
}

/// 存一个 [`plain`] 给的新模板：给它编号；名字别的模板占着的在后面编个号
pub(super) fn keep(mut t: Template) -> R<Template> {
    let _lock = Lock::acquire()?;
    let mut all = load();
    full(&all)?;
    let base = t.name.clone();
    let mut n = 1;
    while all.iter().any(|o| o.name == t.name) {
        n += 1;
        t.name = format!("{base} {n}");
    }
    t.id = fresh_id(&all);
    all.push(t.clone());
    save(&all)?;
    Ok(t)
}

/// 还放不放得下一个
fn full(all: &[Template]) -> R<()> {
    if all.len() >= MAX {
        return die(format!("模板最多 {MAX} 个：先删掉用不着的（cca remote template rm 名字）"));
    }
    Ok(())
}

fn fresh_id(all: &[Template]) -> String {
    loop {
        let id = token_hex(4);
        if !all.iter().any(|t| t.id == id) {
            return id;
        }
    }
}

impl Template {
    pub fn tool(&self) -> &'static Tool {
        tool_named(&self.tool).expect("读的时候核对过")
    }

    /// 在哪个文件夹启动是起的时候挑的（模板没写）
    pub fn picks_dir(&self) -> bool {
        self.dir.is_empty()
    }

    /// 起得了会话的地方有没有：写了文件夹的看它在不在，没写的看有没有授权目录
    fn has_place(&self) -> bool {
        if self.picks_dir() {
            !dirs::roots().is_empty()
        } else {
            path::isdir(&self.dir)
        }
    }

    /// 文件夹给人看的样子
    fn dir_text(&self) -> String {
        if self.picks_dir() {
            ANY_DIR.into()
        } else {
            home_tilde(&self.dir)
        }
    }

    /// 参数（JSON 的数组）
    fn args_v(&self) -> V {
        V::from(self.args.iter().map(|a| V::from(a.as_str())).collect::<Vec<V>>())
    }

    /// 摘要：`SHA256(紧凑的 JSON [工具, 文件夹, [参数…]])` 的前 16 个十六进制字符（server/README.md「启动器」）；另外设了模型、
    /// 思考强度、快速模式、带着协作的再接一项 `{"model","effort","fast","swarm"}`（只有设了的那几个，照这个先后：没设的模板摘要和 3.9.4
    /// 以前一样）。领队的账号不在里面：起会话时另外挑（LAUNCH 的 `a`）
    pub fn digest(&self) -> String {
        let doc = crate::list![self.tool.as_str(), self.dir.as_str(), self.args_v()];
        let knobs = self.knobs();
        if !knobs.is_empty() {
            doc.push(V::Dict(knobs));
        }
        sha256_hex(json::dumps(&V::List(doc), json::Fmt::new().utf8().compact()))[..16].to_string()
    }

    /// 另外设了的模型、思考强度、快速模式和协作（`{"model","effort","fast","swarm"}`，只有设了的，照这个先后）：存的、算摘要的都是它
    fn knobs(&self) -> Dict {
        let d = Dict::new();
        if let Some(m) = &self.model {
            d.set("model", m.as_str());
        }
        if let Some(e) = &self.effort {
            d.set("effort", e.as_str());
        }
        if let Some(f) = self.fast {
            d.set("fast", f);
        }
        if let Some(s) = &self.swarm {
            d.set("swarm", s.to_v());
        }
        d
    }

    /// 另外设的模型、思考强度、快速模式照这个工具的写法变成参数，起会话时放在模板的参数前面（docs/dev/launch.md「模型、思考强度、
    /// 快速模式」）：Claude Code 是 `--model 模型`、`--effort 档`、`--fast-mode on|off`（2.1.335）；Codex 是 `-m 模型`、
    /// `-c model_reasoning_effort="档"`、`-c service_tier="priority"|"default"`（0.173：快速模式就是 priority 这一档，关是明说用
    /// 默认的那一档）；Antigravity 是 `--model 模型`、`--effort 档`（1.5.22，没有快速模式）。Claude Code 开着快速模式时别名换成有
    /// 快速模式的那一代（tool.rs 的 [`fast_model`]）；api：用的是第三方 API 账号，它的别名指的是它自己的模型，不换
    pub fn knob_args(&self, api: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let codex = self.tool == "codex";
        if let Some(m) = &self.model {
            let m = if self.tool == "claude" && self.fast == Some(true) && !api { fast_model(m) } else { m.clone() };
            out.extend([if codex { "-m" } else { "--model" }.into(), m]);
        }
        if let Some(e) = &self.effort {
            out.extend(match codex {
                true => ["-c".into(), format!("model_reasoning_effort=\"{e}\"")],
                false => ["--effort".into(), e.clone()],
            });
        }
        if let Some(f) = self.fast {
            out.extend(match codex {
                true => ["-c".into(), format!("service_tier=\"{}\"", if f { "priority" } else { "default" })],
                false => ["--fast-mode".into(), (if f { "on" } else { "off" }).into()],
            });
        }
        out
    }

    /// 另外设了的给人看的样子：`模型 opus · 思考强度 high · 快速模式 开`；都没设是空的
    pub fn knobs_text(&self) -> String {
        knobs_text(self.model.as_deref(), self.effort.as_deref(), self.fast)
    }

    /// 能不能带开场白（怎么接见 [`Template::line_args`]）。参数里已经有一句话的（[`has_words`]）不给：再接一句的话，Claude Code
    /// 只拿头一句、手机给的那句不理（2.1.332：多出来的参数它不拦也不用），Codex 起不来（0.172.0：unexpected argument）；agy 的参数里
    /// 本来就不能有话，已经有 -i 的不给（agy.rs 的 `agy_line_ok`）
    pub fn line_ok(&self) -> bool {
        match self.tool.as_str() {
            "claude" => !has_words(&self.args, CLAUDE_VALUES),
            "codex" => !has_words(&self.args, CODEX_VALUES),
            "agy" => agy_line_ok(&self.args),
            _ => false,
        }
    }

    /// 开场白接在参数后面的那几项（[`Template::line_ok`] 的才接）：Claude Code、Codex 是 `-- 开场白`（工具当它是头一句话）；agy 不认
    /// 参数里的话（1.5.18：unexpected argument），是一项 `--prompt-interactive=开场白`
    pub fn line_args(&self, line: &str) -> Vec<String> {
        match self.tool.as_str() {
            "agy" => vec![format!("{AGY_LINE_FLAG}={line}")],
            _ => vec!["--".into(), line.to_string()],
        }
    }

    /// 现在用得了用不了（picks：这个工具的账号，[`picks`]）：`no_account`（这个工具一个账号都没有）、`no_dir`（文件夹没了）、`no_roots`（没写文件夹，
    /// 又没有授权目录）、`bad_args`（参数有问题，或者不是交互的会话）、
    /// `no_relay`（这个工具没有会话经中转的账号：这台机器不在哪个 Team 里，或者账号都归一个这台机器用不了它的服务器的 Team）、
    /// `no_swarm`（带着协作，圈给队员的账号都不在账号表里了）；用得了是 None。3.7.12～3.9.0 还有 `no_team`（模板归属的 Team 这台机器退出了）
    pub fn problem(&self, picks: &[Pick]) -> R<Option<&'static str>> {
        if picks.is_empty() {
            return Ok(Some("no_account"));
        }
        if self.swarm.as_ref().is_some_and(|s| s.accounts().is_empty()) {
            return Ok(Some("no_swarm"));
        }
        if !self.has_place() {
            return Ok(Some(if self.picks_dir() { "no_roots" } else { "no_dir" }));
        }
        if !args_problems(self.tool(), &self.args, &self.dir)?.is_empty() {
            return Ok(Some("bad_args"));
        }
        if !picks.iter().any(|p| p.hub.is_some()) {
            return Ok(Some("no_relay"));
        }
        Ok(None)
    }

    /// 参数拼成一行：照 shell 的写法，要引的才用单引号引起来、空格隔开（`sh_split` 拆回去是原样；App 拿它给人改，PROTOCOL 9.4 的 `args_line`）
    pub fn args_line(&self) -> String {
        self.args.iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ")
    }

    /// 参数给人看的样子（`args_line`，去掉控制字符；最多 max 个字符，多了截断加 …）
    pub fn args_text(&self, max: usize) -> String {
        let full = clean(&self.args_line(), usize::MAX);
        if full.chars().count() <= max {
            return full;
        }
        let mut s: String = full.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

/// 起会话时能挑的一个账号（这个工具的账号表里的）
#[derive(Clone)]
pub struct Pick {
    pub tool: &'static Tool,
    /// 账号表的键
    pub key: String,
    /// 给人看的名字：别名，没起别名的是邮箱
    pub name: String,
    /// 它的会话走哪台服务器中转（relay.rs 的 `session_hub`；没有中转是 None，远程起不了）
    pub hub: Option<HubKind>,
    /// 第三方 API 账号（[`Template::knob_args`] 不换它的别名）
    pub api: bool,
}

impl Pick {
    /// 按配对算的编号（16 个十六进制字符；p 是这个配对的密钥）：同一个账号在这个配对里一直是它（换别名不变），和手机上「账号」页里的
    /// 那个账号的编号一样（status.rs）；别的配对、服务器看不出是哪个账号
    pub fn tag(&self, p: &[u8]) -> String {
        account_tag(p, self.tool.name, &acct_id(&self.key, self.tool))
    }
}

/// 这个工具的账号表里的账号，照账号表的先后，各自的会话走哪台服务器现查
pub fn picks(tool: &'static Tool) -> Vec<Pick> {
    let Some(table) = table_of(tool) else { return Vec::new() };
    let pick = |(key, v): (Rc<str>, V)| {
        let key = key.to_string();
        Pick { tool, name: name_of(&key), hub: relay::session_hub(tool.name, &key), api: is_api(&v), key }
    };
    table.items().into_iter().map(pick).collect()
}

/// 这个工具的账号表（没有、读不了是 None）
fn table_of(tool: &'static Tool) -> Option<Dict> {
    fs::load_quiet(&tool.table).and_then(|v| v.as_dict())
}

/// 这个工具的账号表的键，照账号表的先后（没有账号表是空的）
fn table_keys(tool: &'static Tool) -> Vec<String> {
    let Some(table) = table_of(tool) else { return Vec::new() };
    table.keys().into_iter().map(|k| k.to_string()).collect()
}

/// Claude Code 的子命令（`claude mcp …` 这些不是会话）
const CLAUDE_SUBCOMMANDS: &[&str] = &["config", "mcp", "plugin", "migrate-installer", "setup-token", "doctor", "update", "install"];

/// 参数里有没有一句话：有不是选项、也不是选项的值的参数（values 是这个工具带一个值的选项：跳过它的值），或者 `--`（后面的都是话）
fn has_words(args: &[String], values: &[&str]) -> bool {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        match a.as_str() {
            f if values.contains(&f) => i += 2,
            f if f.starts_with('-') && f.len() > 1 && f != "--" => i += 1,
            _ => return true,
        }
    }
    false
}

/// 这次是不是 Claude Code 交互的会话：没有 -p / --print、--version、--help，头一个不是选项的参数不是子命令（`--` 后面的都是开场白）
pub(crate) fn claude_interactive(args: &[String]) -> bool {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        match a.as_str() {
            "--" => return true,
            "-p" | "--print" | "-v" | "--version" | "-h" | "--help" => return false,
            f if CLAUDE_VALUES.contains(&f) => i += 2,
            f if f.starts_with('-') && f.len() > 1 => i += 1,
            p => return !CLAUDE_SUBCOMMANDS.contains(&p),
        }
    }
    true
}

/// 模板的参数有什么问题：不是交互的会话（打印模式、`codex exec` 这些跑完就退出，远程起它没有意义）是 `not_interactive`；别的照启动前的
/// 检查（settings.rs 的 launch_settings_problems，在要启动的那个文件夹里看）——只算参数带来的：共享的设置本来就有的问题（不带参数也有的）
/// 不算在模板头上，起会话时 cca 照常在终端里说。dir 是空的：还不知道在哪个文件夹启动，参数里写的文件在不在不算（可能是相对那个文件夹的），
/// 起的时候照挑的那个再查一遍
pub fn args_problems(tool: &'static Tool, args: &[String], dir: &str) -> R<Vec<String>> {
    let interactive = match tool.name {
        "codex" => codex_interactive(args),
        "agy" => agy_interactive(args),
        _ => claude_interactive(args),
    };
    if !interactive {
        return Ok(vec!["not_interactive".into()]);
    }
    let _using = Using::tool(tool);
    let (dir, anywhere) = if dir.is_empty() { ("/", true) } else { (dir, false) };
    let mut with = launch_settings_problems_in(args, dir)?;
    with.retain(|p| !(anywhere && p.ends_with(":unreadable_config")));
    if with.is_empty() {
        return Ok(with);
    }
    let without = launch_settings_problems_in(&[], dir)?;
    Ok(with.into_iter().filter(|p| !without.contains(p)).collect())
}

/// 给手机的说明（server/README.md「启动器」）：现在用得了的模板（不分 Team：文件夹还在——没写的看有没有授权目录——、这个工具有会话走这台服务器的
/// 账号），最多 MAX 个；
/// 明文放不下 DOC_MAX 的不放、记在 `more` 里。起会话时能挑的账号（`accounts`）：模板用到的工具的、会话走 hub 的，一个工具最多
/// PICKS_MAX 个，各带按配对算的编号——封给每台手机之前各算各的（`for_peer`）。参数有没有问题这里不看（共享的设置变了它也跟着变）：
/// 起的时候再查
pub struct LaunchDoc {
    machine: String,
    rows: Vec<V>,
    more: usize,
    /// 能挑的账号，各带账号摘要（这个 Team 的盐算的；没有邮箱、还没有盐的没有）
    picks: Vec<(Pick, Option<String>)>,
    /// 选好了由谁评审的工具，和评审的是哪种工具（review.rs 的 `reviewer_for`）：起它们的会话时能打开并行评审
    reviews: Vec<(&'static str, &'static str)>,
}

impl LaunchDoc {
    pub fn build(hub: HubKind) -> LaunchDoc {
        let salt = team_salt(hub);
        let aid = |p: &Pick| salt.as_deref().and_then(|s| aid_of(s, p.tool.name, &p.key));
        let cfg = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
        let reviews = tools().iter().filter_map(|t| Some((t.name, crate::cmd::review::reviewer_for(&cfg, t)?.name))).collect();
        let mut doc = LaunchDoc { machine: peers::machine_name(), rows: Vec::new(), more: 0, picks: Vec::new(), reviews };
        // 各个工具会话走 hub 的账号（一个工具只查一次）
        let mut here: HashMap<&'static str, Vec<Pick>> = HashMap::new();
        for t in load() {
            if !t.has_place() {
                continue;
            }
            let tool = t.tool();
            let mine = here
                .entry(tool.name)
                .or_insert_with(|| picks(tool).into_iter().filter(|p| p.hub == Some(hub)).take(PICKS_MAX).collect())
                .clone();
            if mine.is_empty() {
                continue;
            }
            // 带着协作的：起的会话当领队，`m` 是最多几个队员、`a` 是队员能用的账号（`k` 工具、`n` 名字，照圈的先后）。
            // 旧版的 App、cca 不认这一项：照样起得了（起的就是协作的领队），只是看不出来。圈的账号都不在了的不放（起不了）
            let swarm = match &t.swarm {
                None => None,
                Some(sw) => {
                    let who: Vec<V> = sw
                        .accounts()
                        .iter()
                        .map(|(tool, key)| V::Dict(dict! { "k" => tool.name, "n" => clean(short_name(&name_of(key)), 64) }))
                        .collect();
                    if who.is_empty() {
                        continue;
                    }
                    Some(dict! { "m" => sw.max as i64, "a" => who })
                }
            };
            let before = doc.picks.len();
            if !doc.picks.iter().any(|(p, _)| p.tool.name == tool.name) {
                doc.picks.extend(mine.iter().map(|p| (p.clone(), aid(p))));
            }
            let row = dict! {
                "i" => t.id.as_str(), "h" => t.digest(), "n" => clean(&t.name, NAME_MAX), "k" => t.tool.as_str(),
                "d" => clean(&t.dir_text(), 200), "x" => t.args_text(300), "l" => t.line_ok()
            };
            // 在哪个文件夹启动要挑（4.2.8 起）：手机先问这台机器有哪些项目（dirs.rs），起的时候说挑的那个
            if t.picks_dir() {
                row.set("p", true);
            }
            // 另外设了的模型、思考强度、快速模式（3.9.5 起；没设的不放，旧版的 App、cca 不认这几项：照样起得了，只是看不到）
            if let Some(m) = &t.model {
                row.set("mo", m.as_str());
            }
            if let Some(e) = &t.effort {
                row.set("ef", e.as_str());
            }
            if let Some(f) = t.fast {
                row.set("fa", f);
            }
            if let Some(sw) = swarm {
                row.set("sw", sw);
            }
            // 给旧版的 App、cca 看的账号（它们不认 accounts，起会话时也不说用哪个：能挑的只有一个时启动器就用它）
            match mine.as_slice() {
                [only] => {
                    row.set("a", clean(short_name(&only.name), 64));
                    if let Some(a) = aid(only) {
                        row.set("aid", a);
                    }
                }
                _ => row.set("a", ANY_ACCOUNT),
            }
            doc.rows.push(V::Dict(row));
            // more 最多两位数：按两位数算，放进去以后也不会超
            let more = std::mem::replace(&mut doc.more, 99);
            let fits = doc.text().len() <= DOC_MAX;
            doc.more = more;
            if !fits {
                doc.rows.pop();
                doc.picks.truncate(before);
                doc.more += 1;
            }
        }
        doc
    }

    /// 封给一台手机的那一份（p：和它配对的密钥）：`{"v":1,"machine","t":[模板…],"more","accounts":[{"i","k","n","aid"}…],"rv":{工具:工具…}}`。
    /// `rv`：模板用到的工具里起会话时能打开并行评审的，各由哪种工具评审（一个都没选好是空的；旧版的 cca 没有这一项）。
    /// launch：它能不能远程启动（不能的话不放模板、账号，带上 `"launch":false`：只让远程管理、续接会话的手机）；manage：能远程管理的带上
    /// `"m":true`；resume：能续接会话的带上 `"rs":true`
    pub fn for_peer(&self, p: &[u8], launch: bool, manage: bool, resume: bool) -> Dict {
        let accounts: Vec<V> = if launch {
            self.picks
                .iter()
                .map(|(a, aid)| {
                    let d = dict! { "i" => a.tag(p), "k" => a.tool.name, "n" => clean(short_name(&a.name), 64) };
                    if let Some(aid) = aid {
                        d.set("aid", aid.as_str());
                    }
                    V::Dict(d)
                })
                .collect()
        } else {
            Vec::new()
        };
        let (rows, more) = if launch { (self.rows.clone(), self.more) } else { (Vec::new(), 0) };
        let d = dict! { "v" => 1, "machine" => self.machine.as_str(), "t" => rows, "more" => more, "accounts" => accounts };
        if launch {
            let rv = Dict::new();
            for (tool, by) in self.reviews.iter().filter(|(t, _)| self.picks.iter().any(|(p, _)| p.tool.name == *t)) {
                rv.set(*tool, *by);
            }
            d.set("rv", rv);
        } else {
            d.set("launch", false);
        }
        if manage {
            d.set("m", true);
        }
        if resume {
            d.set("rs", true);
        }
        d
    }

    /// 和配对无关的样子（变了才重发、量多长）：账号的编号用一把全是 0 的密钥算，账号变了它也跟着变，长度和真的一样（按最长的那一种：
    /// 几样都能）
    pub fn text(&self) -> String {
        json::dumps(&V::Dict(self.for_peer(&[0u8; 32], true, true, true)), json::Fmt::new().utf8().compact())
    }
}

/// 另外设的模型、思考强度、快速模式给人看的样子：`模型 opus · 思考强度 high · 快速模式 开`；都没设是空的。这台机器上的模板、
/// 别的机器上的模板（start.rs 列的）都用它
pub fn knobs_text(model: Option<&str>, effort: Option<&str>, fast: Option<bool>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = model {
        parts.push(format!("模型 {m}"));
    }
    if let Some(e) = effort {
        parts.push(format!("思考强度 {e}"));
    }
    if let Some(f) = fast {
        parts.push(format!("快速模式 {}", if f { "开" } else { "关" }));
    }
    parts.join(" · ")
}

fn problem_text(code: &str) -> &'static str {
    match code {
        "no_account" => "这个工具还没有账号",
        "no_dir" => "文件夹不在了",
        "no_roots" => "启动时要选项目，可是还没有授权目录（加一个：cca remote dirs add 文件夹）",
        "bad_args" => "参数用不了",
        "no_relay" => "这个工具的账号的会话都不经中转（先加入一个 Team）",
        "no_swarm" => "圈给队员的账号都不在账号表里了（改一下模板的「协作」）",
        _ => "用不了",
    }
}

/// `remote-template list [--json | --team 编号] | add … | rm …`
pub fn cmd_remote_template(args: &[String]) -> R<()> {
    match args.first().map(String::as_str) {
        Some("add" | "rm") if super::schedule::cli::inside() => {
            die("定时任务的会话里不能加、改、删会话模板（定时任务照它们启动）：在你自己的终端或者 cca App 里来")
        }
        Some("list") => list(&args[1..]),
        Some("add") => add(&args[1..]),
        Some("rm") => rm(&args[1..]),
        _ => die(USAGE),
    }
}

/// 列出来：一行一个（`编号  名字  工具  文件夹  参数`，用不了的后面说原因）；`--team 编号`：只列在这个 Team 的服务器上配对的设备
/// 用得了的（有地方启动、这个工具有会话走这台服务器的账号：和给它的说明里的一样；bash 打开远程启动之前说它能用几个）；--json 是给界面 App 的（PROTOCOL 9.4）
fn list(args: &[String]) -> R<()> {
    let (as_json, only) = match args {
        [] => (false, None),
        [a] if a == "--json" => (true, None),
        [a, t] if a == "--team" && tid_ok(t) => match TeamTag::new(t) {
            Some(tag) => (false, Some(HubKind::Team(tag))),
            None => return die(USAGE),
        },
        _ => return die(USAGE),
    };
    // 各个工具的账号（一个工具只查一次）
    let mut seen: HashMap<&'static str, Vec<Pick>> = HashMap::new();
    let mut picks_of = |t: &Template| seen.entry(t.tool().name).or_insert_with(|| picks(t.tool())).clone();
    let all: Vec<Template> =
        load().into_iter().filter(|t| only.is_none_or(|h| t.has_place() && picks_of(t).iter().any(|p| p.hub == Some(h)))).collect();
    let mut problem = |t: &Template| t.problem(&picks_of(t));
    if as_json {
        let rows = List::new();
        for t in &all {
            let problem = problem(t)?;
            // account、account_key、account_name：3.7.9 及以前模板带着账号，旧版的 App 读它们；现在总是空的。team、team_name：
            // 3.7.12～3.9.0 模板归属一个 Team；现在不分 Team，总是 null（App 当它哪个 Team 配对的设备都看得到）
            // model、effort、fast：另外设的（3.9.5 起），没设是 null；swarm：带着协作的（`{"allow":[…],"max":N}`），没有是 null。
            // dir 是空的：启动时从授权目录里挑（4.2.8 起）
            rows.push(dict! {
                "id" => t.id.as_str(), "name" => t.name.as_str(), "tool" => t.tool.as_str(), "account" => "",
                "account_key" => V::None, "account_name" => V::None, "dir" => t.dir.as_str(),
                "args" => t.args_v(), "args_line" => t.args_line(), "line" => t.line_ok(), "digest" => t.digest(),
                "team" => V::None, "team_name" => V::None,
                "problem" => problem.map_or(V::None, V::from),
                "model" => t.model.as_deref().map_or(V::None, V::from), "effort" => t.effort.as_deref().map_or(V::None, V::from),
                "fast" => t.fast.map_or(V::None, V::from), "swarm" => t.swarm.as_ref().map_or(V::None, TplSwarm::to_v)
            });
        }
        // teams：3.7.12～3.9.0 是模板能归属的 Team；现在总是 null（App 当模板没有归属：弹层里不选 Team、存的时候不带 --team）。
        // choices：各个工具能另外设的（3.9.5 起；App 照它摆模型、思考强度、快速模式的选项）；dirs：授权目录（4.2.8 起，dirs.rs）
        let doc = dict! {
            "version" => 1, "kind" => "remote_templates", "templates" => rows, "teams" => V::None, "launcher" => launch::summary(),
            "choices" => choices(), "dirs" => dirs::rows()
        };
        crate::out!("{}", json::dumps(&V::Dict(doc), json::LINE));
        return Ok(());
    }
    for t in &all {
        let note = problem(t)?.map(|p| format!("  （{}）", problem_text(p))).unwrap_or_default();
        let args = if t.args.is_empty() { String::new() } else { format!("  {}", t.args_text(200)) };
        let knobs = t.knobs_text();
        let mut knobs = if knobs.is_empty() { knobs } else { format!("  {knobs}") };
        if let Some(sw) = &t.swarm {
            knobs.push_str("  ");
            knobs.push_str(&sw.text());
        }
        crate::out!("{}  {}  {}  {}{}{}{}", t.id, clean(&t.name, NAME_MAX), t.tool().product, t.dir_text(), args, knobs, note);
    }
    Ok(())
}

/// 各个工具能另外设的（`list --json` 的 `choices`）：`{"claude":{"models":[常用的模型…],"efforts":[档…],"fast":true},…}`，照 `TOOLS` 的先后
fn choices() -> Dict {
    let d = Dict::new();
    for t in tools() {
        let models: Vec<V> = t.models.iter().map(|m| V::from(*m)).collect();
        let efforts: Vec<V> = t.efforts.iter().map(|e| V::from(*e)).collect();
        d.set(t.name, dict! { "models" => models, "efforts" => efforts, "fast" => t.has_fast });
    }
    d
}

/// `add 名字 工具 文件夹 [--replace 编号] [--model 模型] [--effort 思考强度] [--fast on|off] [--swarm-allow 工具:账号,… [--swarm-max N]]
/// (-- 参数… | --args-line 一行参数)`：
/// 文件夹相对当前目录、可以带 ~，要已经在；空的是启动时从授权目录里挑（dirs.rs）。--replace：改那一个（编号、位置不变；整个换掉：没给的模型这些就是不设）。--model、--effort、
/// --fast：另外设的模型、思考强度、快速模式（值是空的等于没给；[`Template::knob_args`]）。--swarm-allow：起的会话当多账号协作的领队，队员能用
/// 这几个账号（`工具:账号`，和 `cca swarm --allow` 的写法一样；存成账号的编号），--swarm-max：最多几个队员（1～8，默认 4；[`TplSwarm`]）；
/// 值是空的等于没给。3.7.12～3.9.0 的 App 还会给 `--team Team`（模板归属的 Team）：认得、不理。参数是一项一项的（`--` 后面），或者照 shell 的写法写成的一行（`--args-line`：App 给的，这里拆，不展开 ~、$ 这些）。
/// 领队的账号不存在模板里：起会话时挑。stdout：`编号<TAB>名字`
fn add(args: &[String]) -> R<()> {
    // 照位置认（名字、文件夹、参数那一行本身是 `--` 也不会认错）；--replace、--team、--model 这些在参数前面，先后都行，每个只认一次
    let [name, tool, dir, rest @ ..] = args else { return die(USAGE) };
    let (mut replace, mut team, mut rest) = (None, false, rest);
    let (mut model, mut effort, mut fast): (Option<&str>, Option<&str>, Option<&str>) = (None, None, None);
    let (mut swarm_allow, mut swarm_max): (Option<&str>, Option<&str>) = (None, None);
    loop {
        match rest {
            [flag, v, more @ ..] if flag == "--replace" && replace.is_none() => (replace, rest) = (Some(v.as_str()), more),
            [flag, v, more @ ..] if flag == "--team" && !team => (team, rest) = (!v.is_empty(), more),
            [flag, v, more @ ..] if flag == "--model" && model.is_none() => (model, rest) = (Some(v.as_str()), more),
            [flag, v, more @ ..] if flag == "--effort" && effort.is_none() => (effort, rest) = (Some(v.as_str()), more),
            [flag, v, more @ ..] if flag == "--fast" && fast.is_none() => (fast, rest) = (Some(v.as_str()), more),
            [flag, v, more @ ..] if flag == "--swarm-allow" && swarm_allow.is_none() => {
                (swarm_allow, rest) = (Some(v.as_str()), more)
            }
            [flag, v, more @ ..] if flag == "--swarm-max" && swarm_max.is_none() => (swarm_max, rest) = (Some(v.as_str()), more),
            _ => break,
        }
    }
    let argv = match rest {
        [sep, argv @ ..] if sep == "--" => argv.to_vec(),
        [flag, line] if flag == "--args-line" => split_line(line)?,
        _ => return die(USAGE),
    };
    let argv = argv.as_slice();
    let name = clean(name.trim(), usize::MAX);
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return die(format!("模板的名字要有，最长 {NAME_MAX} 个字"));
    }
    let Some(tool) = tool_named(tool) else { return die("工具只能是 claude、codex、agy") };
    let dir = if dir.is_empty() {
        String::new()
    } else {
        path::abspath(&path::join(&std::env::current_dir()?.to_string_lossy(), &path::expanduser(dir)))
    };
    if !dir.is_empty() && !path::isdir(&dir) {
        return die(format!("没有这个文件夹：{dir}"));
    }
    if argv.len() > ARGS_MAX || argv.iter().map(String::len).sum::<usize>() > ARGS_BYTES {
        return die(format!("参数太多了（最多 {ARGS_MAX} 个、合起来 {ARGS_BYTES} 个字节）"));
    }
    // `--review` 是 cca 的参数（工具不认）：评审不评审每次起会话时定，不写进模板
    if argv.iter().take_while(|a| *a != "--").any(|a| a == "--review") {
        return die(
            "模板里不写 --review：并行评审每次起会话时再决定开不开（cca remote launch 后面加 --review，App 里打开「并行评审」）",
        );
    }
    let bad = args_problems(tool, argv, &dir)?;
    if !bad.is_empty() {
        let why = if bad.iter().any(|b| b == "not_interactive") {
            "模板只能起交互的会话（打印模式、子命令跑完就退出）".to_string()
        } else {
            format!("这些参数启动前的检查过不了：{}（cca settings 看说明）", bad.join("、"))
        };
        return die(why);
    }
    let (model, effort, fast) = knobs_of(tool, argv, model, effort, fast)?;
    let swarm = swarm_of(tool, swarm_allow, swarm_max)?;
    let _lock = Lock::acquire()?;
    let mut all = load();
    let at = match replace {
        Some(id) => match all.iter().position(|t| t.id == id) {
            Some(i) => Some(i),
            None => return die(format!("没有编号是 {id} 的模板")),
        },
        None => None,
    };
    if all.iter().enumerate().any(|(i, t)| Some(i) != at && t.name == name) {
        return die(format!("已经有叫「{name}」的模板了"));
    }
    if at.is_none() {
        full(&all)?;
    }
    let id = match at {
        Some(i) => all[i].id.clone(),
        None => fresh_id(&all),
    };
    let t = Template { id, name, tool: tool.name.to_string(), dir, args: argv.to_vec(), at: time(), model, effort, fast, swarm };
    let said = format!("{}\t{}", t.id, t.name);
    match at {
        Some(i) => all[i] = t,
        None => all.push(t),
    }
    save(&all)?;
    crate::out!("{said}");
    Ok(())
}

/// `add` 给的 --swarm-allow、--swarm-max 核对过的样子（值是空的等于没给）：领队要是 Claude Code、Codex；圈的账号照 `cca swarm --allow`
/// 的规矩找（swarm.rs 的 `template_specs`：找不到的说清楚），存成账号的编号
fn swarm_of(tool: &'static Tool, allow: Option<&str>, max: Option<&str>) -> R<Option<TplSwarm>> {
    let given = |v: Option<&str>| v.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let (allow, max) = (given(allow), given(max));
    let Some(allow) = allow else {
        return match max {
            Some(_) => die("--swarm-max 要和 --swarm-allow 一起给"),
            None => Ok(None),
        };
    };
    if tool.name == "agy" {
        return die("Antigravity 当不了协作的领队（它不从启动参数加载 MCP 服务）：模板用 Claude Code 或 Codex");
    }
    let max = match max.map(|m| m.parse::<usize>()) {
        None => crate::cmd::swarm::MAX_DEFAULT,
        Some(Ok(m)) if (1..=crate::cmd::swarm::MAX_LIMIT).contains(&m) => m,
        Some(_) => return die(format!("队员最多几个要在 1 到 {} 之间", crate::cmd::swarm::MAX_LIMIT)),
    };
    let allow = crate::cmd::swarm::template_specs(&[allow])?;
    if allow.len() > TplSwarm::ALLOW_MAX {
        return die(format!("最多圈 {} 个账号", TplSwarm::ALLOW_MAX));
    }
    Ok(Some(TplSwarm { allow, max }))
}

/// `--args-line` 的那一行拆成参数（`sh_split`：POSIX shell 的规则，不展开 ~、$、通配符）；拆不开说哪里不对
fn split_line(line: &str) -> R<Vec<String>> {
    sh_split(line).or_else(|e| {
        die(if e.contains("escaped") {
            "参数最后多了一个 \\：拆不开"
        } else {
            "参数里的引号没有配对：拆不开"
        })
    })
}

/// `add` 给的 --model、--effort、--fast 核对过的样子（值是空的等于没给）：不对的、和参数里已经写了的重复的，说清楚、不存
#[allow(clippy::type_complexity)]
fn knobs_of(
    tool: &'static Tool,
    argv: &[String],
    model: Option<&str>,
    effort: Option<&str>,
    fast: Option<&str>,
) -> R<(Option<String>, Option<String>, Option<bool>)> {
    fn given(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    let model = match given(model) {
        Some(m) if !model_ok(m) => {
            return die(format!(
                "模型的名字不对：最长 {MODEL_MAX} 个字，不以 - 开头，不带控制字符（照 {} 里 /model 列的名字写）",
                tool.product
            ))
        }
        m => m.map(str::to_string),
    };
    let effort = match given(effort) {
        Some(e) if !tool.efforts.contains(&e) => return die(format!("思考强度只能是 {}", tool.efforts.join("、"))),
        e => e.map(str::to_string),
    };
    let fast = match given(fast) {
        None => None,
        Some(_) if !tool.has_fast => return die(format!("{} 没有快速模式", tool.product)),
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(_) => return die("快速模式只能是 on、off"),
    };
    let set = args_knobs(tool.name, argv);
    for (i, (mine, what)) in
        [(model.is_some(), "模型"), (effort.is_some(), "思考强度"), (fast.is_some(), "快速模式")].into_iter().enumerate()
    {
        if mine && set[i] {
            return die(format!("参数里已经设了{what}：在参数里改，或者从参数里去掉再在这里设"));
        }
    }
    Ok((model, effort, fast))
}

/// 模板的参数里已经设了的（模型、思考强度、快速模式各是不是）：再另外设就重复了（Codex 不让同一个选项写两次，Claude Code、agy 照
/// 后写的那个：看着是一个、用的是另一个）。Claude Code 是 --model、--effort、--fast-mode；agy 是 --model、--effort（一个 - 也行）；
/// Codex 是 -m / --model 和 -c / --config 的 model、model_reasoning_effort、service_tier。`--` 后面的是话，不看
fn args_knobs(tool: &str, args: &[String]) -> [bool; 3] {
    let mut got = [false; 3];
    let is = |a: &str, names: &[&str]| names.iter().any(|n| a.strip_prefix(n).is_some_and(|r| r.is_empty() || r.starts_with('=')));
    let mut i = 0;
    while let Some(a) = args.get(i).map(String::as_str) {
        i += 1;
        if a == "--" {
            break;
        }
        if tool != "codex" {
            got[0] |= is(a, &["--model", "-model"]);
            got[1] |= is(a, &["--effort", "-effort"]);
            got[2] |= is(a, &["--fast-mode", "-fast-mode"]);
            continue;
        }
        // -m 模型、-m模型、--model 模型、--model=模型
        got[0] |= is(a, &["--model"]) || (a.starts_with("-m") && !a.starts_with("--"));
        // -c 键=值、-c键=值、--config 键=值、--config=键=值
        let kv = match a {
            "-c" | "--config" => {
                i += 1;
                args.get(i - 1).map(String::as_str)
            }
            _ => a.strip_prefix("--config=").or_else(|| a.strip_prefix("-c").filter(|r| !r.is_empty() && !a.starts_with("--"))),
        };
        match kv.and_then(|kv| kv.split('=').next()).map(str::trim) {
            Some("model") => got[0] = true,
            Some("model_reasoning_effort") => got[1] = true,
            Some("service_tier") => got[2] = true,
            _ => {}
        }
    }
    got
}

/// `rm 名字或编号`：stdout 是删掉的那个的名字
fn rm(args: &[String]) -> R<()> {
    let [who] = args else { return die(USAGE) };
    let _lock = Lock::acquire()?;
    let mut all = load();
    let hits: Vec<usize> = (0..all.len()).filter(|i| all[*i].name == *who || all[*i].id == *who).collect();
    let i = match hits.as_slice() {
        [i] => *i,
        [] => return die(format!("没有叫「{who}」的模板（cca remote template 看有哪些）")),
        _ => return die(format!("有好几个模板叫「{who}」：用编号（cca remote template 里第一列）")),
    };
    let t = all.remove(i);
    crate::out!("{}", t.name);
    save(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tpl(tool: &str, args: &[&str]) -> Template {
        Template {
            id: "0123abcd".into(),
            name: "修 bug".into(),
            tool: tool.into(),
            dir: "/srv/项目".into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            at: 1.0,
            model: None,
            effort: None,
            fast: None,
            swarm: None,
        }
    }

    #[test]
    fn args_line_round_trips() {
        let samples: [&[&str]; 3] = [
            &[],
            &["--model", "opus", "--append-system-prompt", "说中文，改完跑一遍测试"],
            &["a b", "it's", "\"q\"", "$HOME", "~", "", "back\\slash", "tab\tx", "new\nline", "*", "--", "-", "a=b,c:d@e%f+g"],
        ];
        for args in samples {
            let t = tpl("claude", args);
            assert_eq!(split_line(&t.args_line()).ok(), Some(t.args.clone()), "{}", t.args_line());
        }
        // 要引的才引（单引号）；App 拿它给人改，终端、手机上看到的也是这样（args_text）
        let t = tpl("claude", &["--model", "opus", "a b", "it's", ""]);
        assert_eq!(t.args_line(), r#"--model opus 'a b' 'it'"'"'s' ''"#);
        assert_eq!(t.args_text(300), t.args_line());
    }

    #[test]
    fn split_lines() {
        assert_eq!(
            split_line("  --model   opus\t--verbose\n-c ").ok(),
            Some(vec!["--model".into(), "opus".into(), "--verbose".into(), "-c".into()])
        );
        assert_eq!(split_line(" \t\n ").ok(), Some(Vec::<String>::new()));
        assert_eq!(
            split_line(r#"--name='a b'c "" '' "x \"y\"" ~ $HOME *.md"#).ok(),
            Some(["--name=a bc", "", "", "x \"y\"", "~", "$HOME", "*.md"].map(String::from).to_vec())
        );
        for bad in ["--x 'abc", "--x \"abc", "abc\\"] {
            assert!(split_line(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn digest_covers_what_runs() {
        let t = tpl("claude", &["--model", "opus"]);
        // 照 server/README.md「启动器」：SHA256('["claude","/srv/项目",["--model","opus"]]')（账号不在里面：起的时候挑）
        assert_eq!(t.digest(), sha256_hex(r#"["claude","/srv/项目",["--model","opus"]]"#)[..16]);
        let mut u = t.clone();
        u.name = "别的名字".into();
        u.at = 9.0;
        assert_eq!(u.digest(), t.digest(), "名字、时间不算");
        let changes: [fn(&mut Template); 3] = [|t| t.args.push("-c".into()), |t| t.dir.push('x'), |t| t.tool = "codex".into()];
        for change in changes {
            let mut u = t.clone();
            change(&mut u);
            assert_ne!(u.digest(), t.digest());
        }
    }

    #[test]
    fn knobs_go_into_the_digest_and_the_args() {
        let plain = tpl("claude", &["--verbose"]);
        // 没设的和 3.9.4 以前算出来的一样（手机上的说明、起会话时带回来的摘要都不变）
        assert_eq!(plain.digest(), sha256_hex(r#"["claude","/srv/项目",["--verbose"]]"#)[..16]);
        let mut t = plain.clone();
        (t.model, t.effort, t.fast) = (Some("opus".into()), Some("high".into()), Some(true));
        assert_eq!(
            t.digest(),
            sha256_hex(r#"["claude","/srv/项目",["--verbose"],{"model":"opus","effort":"high","fast":true}]"#)[..16]
        );
        let mut only = plain.clone();
        only.fast = Some(false);
        assert_eq!(only.digest(), sha256_hex(r#"["claude","/srv/项目",["--verbose"],{"fast":false}]"#)[..16], "只放设了的");
        // 快速模式开着：别名换成有快速模式的那一代（存的、摘要、给人看的还是写的那个）；关着、没设、第三方 API 账号的不换
        assert_eq!(t.knob_args(false), ["--model", &fast_model("opus"), "--effort", "high", "--fast-mode", "on"]);
        assert_eq!(t.knob_args(true), ["--model", "opus", "--effort", "high", "--fast-mode", "on"]);
        for fast in [Some(false), None] {
            let slow = Template { fast, ..t.clone() };
            assert_eq!(slow.knob_args(false)[..2], ["--model", "opus"]);
        }
        assert_eq!(only.knob_args(false), ["--fast-mode", "off"]);
        assert!(plain.knob_args(false).is_empty() && plain.knobs_text().is_empty());
        assert_eq!(t.knobs_text(), "模型 opus · 思考强度 high · 快速模式 开");
        let mut c = tpl("codex", &[]);
        (c.model, c.effort, c.fast) = (Some("gpt-6.2-sol".into()), Some("xhigh".into()), Some(true));
        assert_eq!(
            c.knob_args(false),
            ["-m", "gpt-6.2-sol", "-c", r#"model_reasoning_effort="xhigh""#, "-c", r#"service_tier="priority""#]
        );
        c.fast = Some(false);
        assert_eq!(c.knob_args(false)[4..], ["-c", r#"service_tier="default""#]);
        let mut a = tpl("agy", &[]);
        (a.model, a.effort) = (Some("gemini-4-neon".into()), Some("low".into()));
        assert_eq!(a.knob_args(false), ["--model", "gemini-4-neon", "--effort", "low"]);
        // 存了再读是原样；写坏了的那一项整个不认（照它起的和手机上看到的会不一样）
        let saved = |t: &Template| {
            let d = dict! { "id" => t.id.as_str(), "name" => t.name.as_str(), "tool" => t.tool.as_str(), "dir" => t.dir.as_str(),
            "args" => t.args_v(), "at" => t.at };
            for (k, v) in t.knobs().items() {
                d.set(k, v);
            }
            d
        };
        for x in [&plain, &t, &only, &c, &a] {
            assert_eq!(row_of(&saved(x)).as_ref(), Some(x));
        }
        for (k, bad) in [
            ("model", V::from("-x")),
            ("model", V::from("")),
            ("model", V::from("a\u{202e}b")),
            ("model", V::from(1)),
            ("effort", V::from("ultra")),
            ("fast", V::from("on")),
        ] {
            let d = saved(&plain);
            d.set(k, bad);
            assert!(row_of(&d).is_none(), "{k}");
        }
        let d = saved(&a);
        d.set("fast", true);
        assert!(row_of(&d).is_none(), "agy 没有快速模式");
        let d = saved(&plain);
        d.set("model", V::None);
        assert_eq!(row_of(&d), Some(plain.clone()), "null 是没设");
    }

    #[test]
    fn knobs_in_add() {
        let (claude, codex, agy) = (tool_named("claude").unwrap(), tool_named("codex").unwrap(), tool_named("agy").unwrap());
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            knobs_of(claude, &[], Some(" opus[1m] "), Some("max"), Some("off")).ok(),
            Some((Some("opus[1m]".into()), Some("max".into()), Some(false)))
        );
        assert_eq!(knobs_of(codex, &[], Some(""), Some(""), Some("")).ok(), Some((None, None, None)), "空的是没给");
        assert_eq!(
            knobs_of(agy, &[], Some("Orchestrator (Carbon)"), None, None).ok(),
            Some((Some("Orchestrator (Carbon)".into()), None, None))
        );
        for (tool, m, e, f) in [
            (claude, Some("-p"), None, None),
            (claude, Some(&*"x".repeat(MODEL_MAX + 1)), None, None),
            (claude, None, Some("ultra"), None),
            (claude, None, None, Some("yes")),
            (agy, None, None, Some("on")),
        ] {
            assert!(knobs_of(tool, &[], m, e, f).is_err(), "{m:?} {e:?} {f:?}");
        }
        // 参数里已经设了的不能再设（各看各的）；没另外设的照旧随便写
        assert!(knobs_of(claude, &v(&["--model=sonnet"]), Some("opus"), None, None).is_err());
        assert!(knobs_of(claude, &v(&["--model", "sonnet"]), None, Some("high"), Some("on")).is_ok());
        assert!(knobs_of(codex, &v(&["-c", "service_tier=\"priority\""]), None, None, Some("on")).is_err());
        assert_eq!(args_knobs("claude", &v(&["--effort", "low", "--fast-mode=on"])), [false, true, true]);
        assert_eq!(args_knobs("claude", &v(&["--", "--model"])), [false; 3], "-- 后面的是话");
        assert_eq!(args_knobs("claude", &v(&["--models", "--effortless"])), [false; 3]);
        assert_eq!(args_knobs("agy", &v(&["-model=x", "-effort", "low"])), [true, true, false]);
        assert_eq!(args_knobs("codex", &v(&["-mgpt-6-sol"])), [true, false, false]);
        assert_eq!(args_knobs("codex", &v(&["--model=x"])), [true, false, false]);
        assert_eq!(args_knobs("codex", &v(&["--config", " model_reasoning_effort = 'low'"])), [false, true, false]);
        assert_eq!(args_knobs("codex", &v(&["-cservice_tier=fast", "--config=model=x"])), [true, false, true]);
        assert_eq!(args_knobs("codex", &v(&["-c", "model_provider=x", "--search"])), [false; 3]);
        assert_eq!(args_knobs("codex", &v(&["-c"])), [false; 3]);
    }

    #[test]
    fn swarm_templates() {
        let plain = tpl("claude", &["--verbose"]);
        let mut t = plain.clone();
        t.swarm =
            Some(TplSwarm { allow: vec!["agy:dana-example-com-4d5e6f".into(), "codex:bob-example-com-1a2b3c".into()], max: 3 });
        // 摘要：接在另外设的那一项里（没有协作的摘要不变：上面 knobs_go_into_the_digest_and_the_args）
        assert_eq!(
            t.digest(),
            sha256_hex(
                r#"["claude","/srv/项目",["--verbose"],{"swarm":{"allow":["agy:dana-example-com-4d5e6f","codex:bob-example-com-1a2b3c"],"max":3}}]"#
            )[..16]
        );
        let mut more = t.clone();
        more.swarm.as_mut().unwrap().max = 4;
        assert_ne!(more.digest(), t.digest(), "上限算进摘要");
        let mut fewer = t.clone();
        fewer.swarm.as_mut().unwrap().allow.pop();
        assert_ne!(fewer.digest(), t.digest(), "圈的账号算进摘要");
        assert!(t.knob_args(false).is_empty(), "协作不是工具的参数：起的时候另外拼（launch.rs 的 spawn_session）");
        // 存了再读是原样；写坏了的整个模板不认
        let saved = |t: &Template| {
            let d = dict! { "id" => t.id.as_str(), "name" => t.name.as_str(), "tool" => t.tool.as_str(), "dir" => t.dir.as_str(),
            "args" => t.args_v(), "at" => t.at };
            for (k, v) in t.knobs().items() {
                d.set(k, v);
            }
            d
        };
        assert_eq!(row_of(&saved(&t)).as_ref(), Some(&t));
        let sw = |allow: crate::py::obj::List, max: V| V::Dict(dict! { "allow" => allow, "max" => max });
        let long: Vec<V> = (0..=TplSwarm::ALLOW_MAX).map(|i| V::from(format!("claude:a{i:02}"))).collect();
        for bad in [
            sw(crate::list![], 3.into()),
            sw(crate::list!["codex:bob"], 0.into()),
            sw(crate::list!["codex:bob"], ((crate::cmd::swarm::MAX_LIMIT + 1) as i64).into()),
            sw(crate::list!["codex:bob"], "3".into()),
            sw(crate::list!["vim:bob"], 3.into()),
            sw(crate::list!["codex:Bob"], 3.into()),
            sw(crate::list!["codex:"], 3.into()),
            sw(crate::list!["bob"], 3.into()),
            sw(crate::list!["codex:bob", "agy:dana"], 3.into()),
            sw(crate::list!["codex:bob", "codex:bob"], 3.into()),
            sw(crate::list![1], 3.into()),
            sw(crate::py::obj::List::from_vec(long), 3.into()),
            V::from("codex:bob"),
        ] {
            let d = saved(&plain);
            d.set("swarm", bad.clone());
            assert!(row_of(&d).is_none(), "{bad:?}");
        }
        // 领队只能是 Claude Code、Codex（agy 不从启动参数加载 MCP 服务）
        let mut a = tpl("agy", &[]);
        a.swarm = t.swarm.clone();
        assert!(row_of(&saved(&a)).is_none());
        let mut c = tpl("codex", &[]);
        c.swarm = t.swarm.clone();
        assert_eq!(row_of(&saved(&c)).as_ref(), Some(&c));
        let d = saved(&plain);
        d.set("swarm", V::None);
        assert_eq!(row_of(&d), Some(plain.clone()), "null 是没有");
        // 写法
        for ok in ["claude:a", "codex:bob-example-com-1a2b3c", "agy:x-1"] {
            assert!(TplSwarm::spec_ok(ok), "{ok}");
        }
        for no in [
            "claude",
            "claude:",
            ":a",
            "Claude:a",
            "claude:A",
            "claude:a b",
            "claude:a:b",
            "claude:a_b",
            &format!("claude:{}", "a".repeat(41)),
        ] {
            assert!(!TplSwarm::spec_ok(no), "{no}");
        }
        // 说法
        assert_eq!(
            swarm_text(&["Claude 工作".into(), "ChatGPT frank".into()], 4),
            "协作：队员用 Claude 工作、ChatGPT frank（最多 4 个）"
        );
        assert_eq!(swarm_text(&[], 2), "协作：圈的账号都不在了（最多 2 个）");
    }

    #[test]
    fn swarm_in_add() {
        let (claude, agy) = (tool_named("claude").unwrap(), tool_named("agy").unwrap());
        assert_eq!(swarm_of(claude, None, None).ok(), Some(None));
        assert_eq!(swarm_of(claude, Some(" "), Some("")).ok(), Some(None), "空的是没给");
        assert!(swarm_of(claude, None, Some("3")).is_err(), "只给上限");
        assert!(swarm_of(agy, Some("codex:bob"), None).is_err(), "agy 当不了领队");
        for bad in ["0", "9", "x", "-1"] {
            assert!(swarm_of(claude, Some("codex:bob"), Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn opening_lines() {
        assert!(tpl("claude", &[]).line_ok());
        assert!(tpl("codex", &["--model", "x"]).line_ok());
        assert!(tpl("agy", &[]).line_ok() && tpl("agy", &["--model", "x", "-c", "--mode=plan", "-r", "abc"]).line_ok());
        for no in
            [&["-i", "x"][..], &["--prompt-interactive=x"], &["-prompt-interactive", "x"], &["--", "x"], &["说中文"], &["-p", "x"]]
        {
            assert!(!tpl("agy", no).line_ok(), "agy 参数里已经有话、不是交互的会话：{no:?}");
        }
        assert!(!tpl("agy", &["--model", "x", "y"]).line_ok(), "选项的值后面还有一句话");
        assert_eq!(tpl("agy", &["--model", "x"]).line_args("-看看 README"), ["--prompt-interactive=-看看 README"]);
        assert_eq!(tpl("codex", &[]).line_args("看看"), ["--", "看看"]);
        assert_eq!(tpl("claude", &[]).line_args("-p"), ["--", "-p"]);
        assert!(!tpl("claude", &["--", "x"]).line_ok(), "已经带着 --");
        assert!(!tpl("claude", &["--model", "opus", "说中文"]).line_ok(), "参数里已经有一句话");
        assert!(tpl("claude", &["--append-system-prompt", "说中文", "--model=opus", "-c"]).line_ok(), "选项的值不是话");
        assert!(!tpl("codex", &["-c", "a=1", "修一下"]).line_ok());
        assert!(tpl("codex", &["-c", "a=1", "--search"]).line_ok());
        assert!(!tpl("codex", &["resume"]).line_ok(), "子命令：再接一句就成了它的参数");
    }

    #[test]
    fn only_interactive_sessions() {
        let s = |a: &[&str]| claude_interactive(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert!(s(&[]) && s(&["--model", "mcp"]) && s(&["--", "-p"]) && s(&["--resume"]));
        for no in [&["-p", "hi"][..], &["--print"], &["mcp", "list"], &["--version"], &["-h"]] {
            assert!(!s(no), "{no:?}");
        }
    }

    #[test]
    fn a_folder_picked_when_it_starts() {
        let base = |dir: V| {
            dict! { "id" => "0123abcd", "name" => "x", "tool" => "claude", "dir" => dir, "args" => crate::list![], "at" => 2.0 }
        };
        let t = row_of(&base("".into())).unwrap();
        assert!(t.picks_dir() && t.dir_text() == ANY_DIR);
        assert_eq!(t.digest(), sha256_hex(r#"["claude","",[]]"#)[..16]);
        for bad in [base(V::None), base(1.into()), base("rel".into())] {
            assert!(row_of(&bad).is_none());
        }
        // 没有授权目录（测试的目录里没有 dirs.json）：起不了，说的是这个
        let claude = tool_named("claude").unwrap();
        let hub = HubKind::Team(TeamTag::new(&"aa".repeat(16)).unwrap());
        let pick = Pick { tool: claude, key: "a@example.com".into(), name: "a".into(), hub: Some(hub), api: false };
        assert_eq!(t.problem(&[pick]).unwrap(), Some("no_roots"));
        assert!(problem_text("no_roots").contains("cca remote dirs add"));
        // 参数里写的文件可能是相对那个文件夹的：存的时候不查，挑好了文件夹再查
        let args = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let own = args(&["--settings", "ci/没有.json"]);
        assert!(args_problems(claude, &own, "").unwrap().is_empty());
        assert_eq!(args_problems(claude, &own, "/tmp").unwrap(), ["--settings:unreadable_config"]);
        assert_eq!(args_problems(claude, &args(&["-p", "x"]), "").unwrap(), ["not_interactive"]);
    }

    #[test]
    fn rows_and_text() {
        let base = || {
            dict! {
                "id" => "0123abcd", "name" => "x", "tool" => "codex", "dir" => "/tmp", "args" => crate::list!["a b", "c"], "at" => 2.0
            }
        };
        let t = row_of(&base()).unwrap();
        assert_eq!(t.args_text(100), "'a b' c");
        assert_eq!(t.args_text(4), "'a …");
        // 3.7.9 及以前存的带着账号：照样认，账号不理（存的时候也不再写）
        let old = base();
        old.set("account", "a@example.com");
        assert_eq!(row_of(&old), Some(t.clone()));
        for (k, bad) in
            [("id", V::from("0123ABCD")), ("tool", "vim".into()), ("dir", "rel".into()), ("args", crate::list![1].into())]
        {
            let e = base();
            e.set(k, bad);
            assert!(row_of(&e).is_none(), "{k}");
        }
    }

    #[test]
    fn not_per_team() {
        let a = "aa".repeat(16);
        let hub = HubKind::Team(TeamTag::new(&a).unwrap());
        let base = || {
            dict! { "id" => "0123abcd", "name" => "x", "tool" => "claude", "dir" => "/tmp", "args" => crate::list!["-c"], "at" => 2.0 }
        };
        let plain = row_of(&base()).unwrap();
        // 3.7.12～3.9.0 存的带着归属的 Team（写坏了的也一样）：照样认，Team 不理（存的时候也不再写）
        for team in [V::from(a.as_str()), V::from("AA"), V::None, crate::list![1].into()] {
            let d = base();
            d.set("team", team);
            assert_eq!(row_of(&d), Some(plain.clone()));
        }
        // 用得了用不了只看账号：有会话经中转的账号（哪个 Team 的服务器都行）就行；不再有 no_team
        let claude = tool_named("claude").unwrap();
        let pick = |hub| Pick { tool: claude, key: "a@example.com".into(), name: "a".into(), hub, api: false };
        assert_eq!(plain.problem(&[]).unwrap(), Some("no_account"));
        assert_eq!(plain.problem(&[pick(None)]).unwrap(), Some("no_relay"));
        assert_eq!(plain.problem(&[pick(None), pick(Some(hub))]).unwrap(), None);
    }

    #[test]
    fn accounts_in_the_launcher_doc() {
        let claude = tool_named("claude").unwrap();
        let pick = |key: &str, name: &str| Pick { tool: claude, key: key.into(), name: name.into(), hub: None, api: false };
        let doc = LaunchDoc {
            machine: "box".into(),
            rows: Vec::new(),
            more: 0,
            picks: vec![
                (pick("工作(alice@example.com)", "工作"), Some("ab".repeat(16))),
                (pick("bob@example.com", "bob@example.com"), None),
            ],
            reviews: vec![("claude", "codex"), ("agy", "claude")],
        };
        let (p1, p2) = ([1u8; 32], [2u8; 32]);
        let mine = doc.for_peer(&p1, true, false, false);
        let accts: Vec<Dict> = mine.list("accounts").unwrap().items().iter().map(|v| v.as_dict().unwrap()).collect();
        // 编号和手机上「账号」页里的同一个账号一样（status.rs：按配对、工具、账号目录名算），别的配对算出来的不一样
        let want = account_tag(&p1, "claude", &acct_id("工作(alice@example.com)", claude));
        assert_eq!(accts[0].str("i").as_deref(), Some(want.as_str()));
        assert!(peers::lower_hex(&want, 16));
        assert_ne!(
            doc.for_peer(&p2, true, false, false).list("accounts").unwrap().items()[0].as_dict().unwrap().str("i"),
            accts[0].str("i")
        );
        assert_eq!(pick("主力(alice@example.com)", "主力").tag(&p1), want, "按邮箱认：改别名不算");
        // 名字只给短的（没起别名的给邮箱 @ 前面那一截），摘要有才给
        assert_eq!((accts[0].str("n").as_deref(), accts[0].str("k").as_deref()), (Some("工作"), Some("claude")));
        assert_eq!(accts[0].str("aid").map(|s| s.len()), Some(32));
        assert_eq!((accts[1].str("n").as_deref(), accts[1].get("aid").is_none()), (Some("bob"), true));
        let text = doc.text();
        assert!(!text.contains("example.com") && text.contains(r#""more":0"#), "{text}");
        // 起会话时能打开并行评审的：只说有账号能挑的那几种工具，由哪种工具评审
        assert_eq!(json::dumps(&mine.get("rv").unwrap(), json::LINE), r#"{"claude": "codex"}"#);
        // 能远程启动的那一份和原来一样（不带 launch、m）；只让远程管理的不带模板、账号
        assert!(mine.get("launch").is_none() && mine.get("m").is_none());
        let both = doc.for_peer(&p1, true, true, true);
        assert_eq!((both.get("m").and_then(|v| v.as_bool()), both.list("accounts").unwrap().len()), (Some(true), 2));
        let only = doc.for_peer(&p1, false, true, false);
        assert_eq!(
            json::dumps(&V::Dict(only), json::Fmt::new().utf8().compact()),
            r#"{"v":1,"machine":"box","t":[],"more":0,"accounts":[],"launch":false,"m":true}"#
        );
        // 只让续接会话的
        assert_eq!(
            json::dumps(&V::Dict(doc.for_peer(&p1, false, false, true)), json::Fmt::new().utf8().compact()),
            r#"{"v":1,"machine":"box","t":[],"more":0,"accounts":[],"launch":false,"rs":true}"#
        );
        assert!(text.len() >= json::dumps(&V::Dict(both), json::Fmt::new().utf8().compact()).len(), "量长短按最长的那一种");
    }
}
