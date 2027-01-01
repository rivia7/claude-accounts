//! 手机上的定时任务（docs/dev/schedule.md「手机上」，线上的样子见 server/README.md「启动器」）：远程管理（ops.rs）里名字是 `schedule_…` 的那几样。列表、一次运行的
//! 全文由启动器的子进程读这台机器上的文件来答，不起 cca；改的照旧经 `cca schedule …`，做完了带上新的列表。
//!
//! 给的都照配对筛过：账号只说这个配对看得到的（会话经这台服务器的；名字是短的，编号按配对算）。用别的账号跑的那一次只说什么时候、做没做成，不带它写了什么、改了哪个
//! 分支，手机上也打不开、合并不了它。会话 id、提交号、账号表的键都不给；文件夹写成 `~/…`。
//!
//! 加、改、打开、现在就跑，等于让这台机器以后照手机说的开会话：另要允许它远程启动（配对表里的 `launch`）。手机上选的文件夹只能在授权目录里（cli.rs 的 `dir_of`）。

use super::super::dirs;
use super::super::far::{clean, short_name};
use super::super::ops::tidy;
use super::super::peers::lower_hex;
use super::super::status::session_tag;
use super::super::template::{self, Pick, Template};
use super::cli::{or_null, preset_docs, run_doc, task_doc, Now};
use super::pick::{self, Cand};
use super::preset;
use super::record::{self, Run};
use super::task::{self, Task};
use super::when::{parse_clock, TIMES_MAX, WEEKS_MAX};
use crate::cmd::hub::HubKind;
use crate::cmd::settings::home_tilde;
use crate::core::base::SELF_PATH;
use crate::core::model::acct_id;
use crate::core::tool::tools;
use crate::dict;
use crate::py::hash::sha256_hex;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::time::{monotonic, sleep, time};
use std::collections::HashMap;

/// 列表里给最近的多少次（改动还等着决定要不要的，再旧也给）
const RUNS: usize = 60;
/// 「现在就跑」以后等它的记录出来，最多等多久（秒）
const RUN_WAIT: f64 = 3.0;

/// 手机要加的、要改的：没带的是 None（改的时候不动，加的时候照现成的任务、默认的来）
#[derive(Debug, Default, PartialEq)]
pub struct Want {
    /// 照哪个会话模板（手机上列的，启动器的说明里 `t` 的编号）
    template: Option<String>,
    preset: Option<&'static str>,
    name: Option<String>,
    prompt: Option<String>,
    /// 在哪个文件夹（列给它的那个写法）
    dir: Option<String>,
    days: Option<Vec<i64>>,
    times: Option<Vec<String>>,
    weeks: Option<i64>,
    /// 账号的编号（按配对算的）；空的是自动挑
    account: Option<String>,
    branch: Option<bool>,
}

/// 手机请这台机器做的
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// 有哪些、最近几次怎么样；have：手机手里那一份的摘要（没变就不再给一遍）
    List { have: Option<String> },
    /// 一次运行的全部：它最后说的全文、交给它的话
    Log { run: String },
    /// 照这个模板现在会用哪个账号、别的为什么不用（太旧的额度先重新查）
    Pick { template: String },
    /// 加一个（id 是 None）、改一个
    Set { id: Option<String>, want: Box<Want> },
    /// `on`、`off`、`rm`、`run`
    Do { id: String, verb: &'static str },
    /// 把一次运行在单独的分支里改的合进仓库现在的分支
    Merge { run: String },
    /// 那些改动不要了；granted：手机上同意了 cca 问的 schedule_drop（范围是这一次运行，启动器自己算）
    Drop { run: String, granted: bool },
}

impl Want {
    /// `"t":模板,"p":现成的任务,"n":名字,"l":要说的话,"d":文件夹,"days":[1…7],"at":["03:10"…],"w":几周一轮,"a":账号|"auto","br":true|false`；样子不对是 None。
    /// 名字、话多长这些由 cca 说（手机看得到为什么）
    fn parse(d: &Dict) -> Option<Want> {
        let val = |k: &str| d.get(k).filter(|v| !v.is_none());
        let text = |k: &str, ok: &dyn Fn(&str) -> bool| match val(k) {
            None => Some(None),
            Some(v) => v.as_str().filter(|s| ok(s)).map(|s| Some(s.to_string())),
        };
        let list = |k: &str| match val(k) {
            None => Some(None),
            Some(v) => v.as_list().map(|l| Some(l.items())),
        };
        let plain = |s: &str| !s.contains('\0');
        let days = match list("days")? {
            None => None,
            Some(l) if l.is_empty() || l.len() > 7 => return None,
            Some(l) => Some(l.iter().map(|v| v.as_int().filter(|n| (1..=7).contains(n))).collect::<Option<Vec<i64>>>()?),
        };
        let times = match list("at")? {
            None => None,
            Some(l) if l.is_empty() || l.len() > TIMES_MAX => return None,
            Some(l) => {
                let one = |v: &V| v.as_str().filter(|s| parse_clock(s).is_some()).map(|s| s.to_string());
                Some(l.iter().map(one).collect::<Option<Vec<String>>>()?)
            }
        };
        let weeks = match val("w") {
            None => None,
            Some(v) => Some(v.as_int().filter(|n| (1..=i64::from(WEEKS_MAX)).contains(n))?),
        };
        let branch = match val("br") {
            None => None,
            Some(v) => Some(v.as_bool()?),
        };
        let preset = match val("p") {
            None => None,
            Some(v) => Some(preset::ALL.iter().find(|p| v.as_str() == Some(p.id))?.id),
        };
        let account = text("a", &|s| s == "auto" || lower_hex(s, 16))?.map(|a| if a == "auto" { String::new() } else { a });
        Some(Want {
            template: text("t", &|s| lower_hex(s, 8))?,
            preset,
            name: text("n", &|s| plain(s) && !s.trim().is_empty())?,
            prompt: text("l", &|s| plain(s) && !s.trim().is_empty())?,
            dir: text("d", &|s| !s.is_empty() && s.len() <= dirs::PATH_MAX && clean(s, usize::MAX) == s)?,
            days,
            times,
            weeks,
            account,
            branch,
        })
    }

    /// `cca schedule add|edit` 的选项；account：手机选的账号在这台机器上的编号（空的是自动挑）；who：手机的名字
    fn options(&self, account: Option<&str>, who: &str) -> Vec<String> {
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        let days = self.days.as_ref().map(|v| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(","));
        let all = [
            ("--preset", self.preset.map(str::to_string)),
            ("--template", self.template.clone()),
            ("--name", self.name.clone()),
            ("--prompt", self.prompt.clone()),
            ("--dir", self.dir.clone()),
            ("--days", days),
            ("--weeks", self.weeks.map(|n| n.to_string())),
            ("--at", self.times.as_ref().map(|v| v.join(","))),
            ("--account", account.map(|a| if a.is_empty() { "auto" } else { a }.to_string())),
            ("--branch", self.branch.map(on)),
            ("--by", Some(who.to_string())),
        ];
        all.into_iter().filter_map(|(k, v)| Some([k.to_string(), v?])).flatten().collect()
    }
}

impl Ask {
    /// op 是 `schedule_…` 的 MANAGE；看不懂是 None
    pub fn parse(op: &str, d: &Dict) -> Option<Ask> {
        let hex = |k: &str, n: usize| d.str(k).filter(|s| lower_hex(s, n)).map(|s| s.to_string());
        let (task, run) = (|| hex("id", 8), || hex("id", 16));
        Some(match op.strip_prefix("schedule_")? {
            "list" => match d.get("h").filter(|v| !v.is_none()) {
                None => Ask::List { have: None },
                Some(_) => Ask::List { have: Some(hex("h", 16)?) },
            },
            "log" => Ask::Log { run: run()? },
            "pick" => Ask::Pick { template: hex("t", 8)? },
            "add" => {
                let want = Want::parse(d)?;
                // 照哪个模板、做什么都要说
                if want.template.is_none() || (want.preset.is_none() && (want.prompt.is_none() || want.name.is_none())) {
                    return None;
                }
                Ask::Set { id: None, want: Box::new(want) }
            }
            "edit" => {
                let want = Want::parse(d)?;
                if want.preset.is_some() || want == Want::default() {
                    return None;
                }
                Ask::Set { id: Some(task()?), want: Box::new(want) }
            }
            "on" => Ask::Do { id: task()?, verb: "on" },
            "off" => Ask::Do { id: task()?, verb: "off" },
            "rm" => Ask::Do { id: task()?, verb: "rm" },
            "run" => Ask::Do { id: task()?, verb: "run" },
            "merge" => Ask::Merge { run: run()? },
            "drop" => {
                let granted = match d.get("g").filter(|v| !v.is_none()) {
                    None => false,
                    Some(v) if v.as_str() == Some("schedule_drop") => true,
                    Some(_) => return None,
                };
                Ask::Drop { run: run()?, granted }
            }
            _ => return None,
        })
    }

    /// 记进 launch.log 的那几个字
    pub fn what(&self) -> &'static str {
        match self {
            Ask::List { .. } => "看定时任务",
            Ask::Log { .. } => "看一次定时任务的运行",
            Ask::Pick { .. } => "看定时任务会用哪个账号",
            Ask::Set { id: None, .. } => "加定时任务",
            Ask::Set { .. } => "改定时任务",
            Ask::Do { verb: "on", .. } => "打开定时任务",
            Ask::Do { verb: "off", .. } => "关掉定时任务",
            Ask::Do { verb: "rm", .. } => "删掉定时任务",
            Ask::Do { .. } => "现在就跑定时任务",
            Ask::Merge { .. } => "合并定时任务的改动",
            Ask::Drop { .. } => "不要定时任务的改动",
        }
    }

    /// 要多等一会儿的：重新查几个账号的额度，先结束那个会话再合并、删掉（结果只在回话里）
    pub fn slow(&self) -> bool {
        matches!(self, Ask::Pick { .. } | Ask::Merge { .. } | Ask::Drop { .. })
    }

    /// 只看不改的（不占着远程管理）
    pub fn reads(&self) -> bool {
        matches!(self, Ask::List { .. } | Ask::Log { .. } | Ask::Pick { .. })
    }

    /// 以后、现在照手机说的开会话：要允许它远程启动
    pub fn launches(&self) -> bool {
        matches!(self, Ask::Set { .. } | Ask::Do { verb: "on" | "run", .. })
    }

    /// 任务、模板、这一次运行还在不在，要运行的 `cca schedule …` 和带的同意（`项:范围`）。启动器自己答的两样到不了这里
    pub fn plan(&self, phone: &Phone, who: &str) -> Result<(Vec<String>, Option<String>), &'static str> {
        let cca = |args: &[&str]| [&[&**SELF_PATH, "schedule"], args].concat().into_iter().map(str::to_string).collect::<Vec<_>>();
        let there = |id: &str| task::load().into_iter().find(|t| t.id == id).ok_or("no_task");
        let tpl = |id: &str| template::load().into_iter().find(|t| t.id == id).ok_or("no_template");
        Ok(match self {
            Ask::List { .. } | Ask::Log { .. } => return Err("bad"),
            Ask::Pick { template } => (cca(&["pick", &tpl(template)?.id, "--json"]), None),
            Ask::Set { id, want } => {
                let old = id.as_deref().map(there).transpose()?;
                let with = want.template.as_deref().or(old.as_ref().map(|t| t.template.as_str())).ok_or("bad")?;
                let tool = tpl(with)?.tool;
                let account = match want.account.as_deref() {
                    None => None,
                    Some("") => Some(String::new()),
                    Some(a) => Some(phone.named(&tool, a).ok_or("no_account")?),
                };
                let mut args = match &old {
                    Some(t) => cca(&["edit", &t.id]),
                    None => cca(&["add"]),
                };
                args.extend(want.options(account.as_deref(), who));
                (args, None)
            }
            Ask::Do { id, verb: "rm" } => (cca(&["rm", &there(id)?.id, "--by", who]), None),
            Ask::Do { id, verb } => (cca(&[verb, &there(id)?.id]), None),
            Ask::Merge { run } => (cca(&["merge", &phone.mine(run).ok_or("no_run")?.id]), None),
            Ask::Drop { run, granted } => {
                let id = phone.mine(run).ok_or("no_run")?.id;
                (cca(&["drop", &id]), granted.then(|| format!("schedule_drop:{id}")))
            }
        })
    }
}

/// 一台手机（一个配对）看得到的
pub struct Phone {
    /// 这个配对的密钥（编号按它算）
    p: Vec<u8>,
    /// 允许它远程启动：能加、能改
    launch: bool,
    /// 看得到的账号：(工具, 账号的编号 `acct_id`) → (给手机的编号, 短名字)
    seen: HashMap<(&'static str, String), (String, String)>,
}

/// 没起成的，不说是哪个账号的说法（那个账号这台手机看不到，或者话里还会说到别的账号）。没有原因码的是队员在等你
fn plain(code: &str) -> &'static str {
    match code {
        "" => "要接进一个队员的会话去答，它用的账号不在这台手机上：到那台电脑上看",
        "quota" => "账号的额度不够",
        "limit" => "账号开着的会话已经到上限",
        "login" => "账号没登录",
        "exit" => "账号的出口现在用不了",
        "dropped" => "Team 不再分配指定的账号",
        c if c.starts_with("risk_") => "账号风控没让它启动（在那台电脑上能看到为什么）",
        _ => "会话没启动好",
    }
}

/// 是哪个账号跑的都给的几项
const RUN_ALL: &[&str] = &[
    "id",
    "task",
    "name",
    "state",
    "live",
    "manual",
    "due_epoch",
    "at_epoch",
    "began_epoch",
    "over_epoch",
    "code",
    "tool",
    "result",
];
/// 看得到的账号跑的另给的
const RUN_SEEN: &[&str] = &["plan", "branch", "onto", "files", "fate", "decide", "said", "more"];

impl Phone {
    pub fn new(hub: HubKind, p: &[u8], launch: bool) -> Phone {
        Phone::of(tools().iter().flat_map(template::picks).collect(), hub, p, launch)
    }

    fn of(all: Vec<Pick>, hub: HubKind, p: &[u8], launch: bool) -> Phone {
        let mine = all.into_iter().filter(|x| x.hub == Some(hub));
        let seen = mine.map(|x| ((x.tool.name, acct_id(&x.key, x.tool)), (x.tag(p), clean(short_name(&x.name), 64)))).collect();
        Phone { p: p.to_vec(), launch, seen }
    }

    /// 看得到的这个账号；id 是 `acct_id`
    fn account(&self, tool: &str, id: &str) -> Option<&(String, String)> {
        let tool = tools().iter().find(|t| t.name == tool)?.name;
        self.seen.get(&(tool, id.to_string()))
    }

    /// 手机说的编号是哪个账号（`acct_id`）：这种工具的、看得到的里面
    fn named(&self, tool: &str, tag: &str) -> Option<String> {
        self.seen.iter().find(|((t, _), (x, _))| *t == tool && x == tag).map(|((_, id), _)| id.clone())
    }

    /// 这一次是看得到的账号跑的；还没挑到账号的也算
    fn sees(&self, r: &Run) -> bool {
        r.key.is_empty() || self.who(r).is_some()
    }

    fn who(&self, r: &Run) -> Option<&(String, String)> {
        let tool = tools().iter().find(|t| t.name == r.tool)?;
        self.account(tool.name, &acct_id(&r.key, tool))
    }

    /// 看得到的一次运行
    fn mine(&self, id: &str) -> Option<Run> {
        record::load(None).into_iter().find(|r| r.id == id && self.sees(r))
    }

    /// 没起成的、在等你的那一句。说的是它看不到的账号时换成不说是哪个的（who：账号表的键，队员的是 `工具:键`，空的是没说哪个；tool 空的是不知道
    /// 哪种工具的）。账号风控的一律换：里面说到的另一个账号（出口被它用过、和它共用出口）没有记下是哪个，这台手机不一定看得到
    pub fn said(&self, tool: &str, code: &str, text: &str, who: &str) -> String {
        let worker = who.split_once(':').filter(|(t, _)| tools().iter().any(|x| x.name == *t));
        let (tool, who) = worker.unwrap_or((tool, who));
        let mut of = tools().iter().filter(|t| tool.is_empty() || t.name == tool);
        let sees = who.is_empty() || of.any(|t| self.account(t.name, &acct_id(who, t)).is_some());
        if sees && !code.starts_with("risk_") {
            return tidy(text, 300);
        }
        plain(code).into()
    }

    /// 自动挑的现在会用哪个
    fn picked(&self, tool: &str, all: &[Cand]) -> Dict {
        let Some(c) = all.first().filter(|c| c.no.is_none()) else {
            return dict! { "none" => tidy(&pick::nobody(all, |c| self.account(tool, &c.id).is_some()).text, 200) };
        };
        match self.account(tool, &c.id) {
            Some((tag, name)) => {
                dict! { "account" => tag.as_str(), "account_name" => name.as_str(), "plan" => c.plan.as_str(), "why" => tidy(&c.why, 100) }
            }
            None => dict! { "hidden" => true },
        }
    }

    fn task(&self, t: &Task, tpls: &[Template], picks: &mut Now, now: f64) -> Dict {
        let d = task_doc(t, tpls, picks, now);
        let tpl = tpls.iter().find(|x| x.id == t.template);
        let tool = tpl.map_or("", |x| x.tool().name);
        if !t.account.is_empty() {
            let own = self.account(tool, &t.account);
            d.set("account", own.map_or(V::None, |(tag, _)| V::from(tag.as_str())));
            d.set("account_name", own.map_or(V::None, |(_, name)| V::from(name.as_str())));
            d.set("fixed", true);
        }
        d.set("dir", d.str("dir").map(|s| home_tilde(&s)));
        d.set("problem_text", d.str("problem_text").map(|s| tidy(&s, 200)));
        if let (Some(d), Some(r)) = (d.dict("retry"), &t.retry) {
            d.set("text", self.said(tool, &r.code, &r.text, &r.who));
        }
        d.set("pick", picks.of(t, tpl).map(|all| V::Dict(self.picked(tool, all))));
        slim(d)
    }

    /// whole：它说的全文、交给它的话也给
    fn run(&self, r: &Run, whole: bool) -> Dict {
        let all = run_doc(r, whole);
        let d = Dict::new();
        let put = |keys: &[&str]| keys.iter().for_each(|k| d.set(*k, all.get(k).unwrap_or(V::None)));
        put(RUN_ALL);
        if !self.sees(r) {
            d.set("hidden", true);
            return slim(d);
        }
        put(RUN_SEEN);
        if whole {
            d.set("prompt", r.prompt.as_str());
        }
        d.set("dir", or_null(&home_tilde(if r.repo.is_empty() { &r.dir } else { &r.repo })));
        // 记着的账号看得到，那一句里说的也可能是另一个（换着试的最后那个）
        d.set("text", or_null(&self.said(&r.tool, &r.code, &r.says(), &r.who)));
        let Some((tag, name)) = self.who(r) else { return slim(d) };
        d.set("account", tag.as_str());
        d.set("account_name", name.as_str());
        d.set("why", or_null(&tidy(&r.why, 100)));
        // 还开着的接进去，结束了的续接（和「会话用量」里的「续接」一样：status.rs 的 Again）
        match all.str("open").as_deref() {
            Some("attach") => d.set("sid", r.sid.as_str()),
            Some(_) => d.set("resume", vec![V::from(session_tag(&self.p, &r.tool, &r.session)), V::from(tag.as_str())]),
            None => {}
        }
        slim(d)
    }

    /// 任务、最近几次、现成的任务；`h` 是这一份的摘要
    fn doc(&self) -> Dict {
        let (now, tpls) = (time(), template::load());
        let mut picks = Now::default();
        let tasks: Vec<V> = task::load().iter().map(|t| V::Dict(self.task(t, &tpls, &mut picks, now))).collect();
        let all: Vec<Dict> = record::load(None).iter().map(|r| self.run(r, false)).collect();
        let total = all.len();
        let wanted = all.into_iter().enumerate().filter(|(i, d)| *i < RUNS || d.truthy("decide"));
        let runs: Vec<V> = wanted.map(|(_, d)| V::Dict(d)).collect();
        let more = total - runs.len();
        let d = dict! { "add" => self.launch, "tasks" => tasks, "runs" => runs, "more" => more, "presets" => preset_docs() };
        let h = sha256_hex(json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact()))[..16].to_string();
        d.set("h", h);
        d
    }

    /// 启动器自己答的两样：列表、一次运行的全部；没有这一次是 None
    pub fn answer(&self, ask: &Ask) -> Option<Dict> {
        let ok = dict! { "v" => 1, "ok" => true };
        match ask {
            Ask::List { have } => {
                let d = self.doc();
                if have.is_some() && d.str("h").as_deref() == have.as_deref() {
                    ok.set("same", true);
                } else {
                    ok.set("schedule", d);
                }
            }
            Ask::Log { run } => ok.set("run", self.run(&self.mine(run)?, true)),
            _ => return None,
        }
        Some(ok)
    }

    /// 做完了的回话里另带的：新的列表（手机照它换掉，不用再问一次）；现在就跑的是哪一次（since：起它以前的时间）；看用哪个账号的，是排好的账号
    /// （out：那条 cca 的 stdout，`cca schedule pick --json` 说的）
    pub fn done(&self, ask: &Ask, since: f64, reply: &Dict, out: &str) {
        if let Ask::Pick { .. } = ask {
            if let Some(said) = json::loads(out).ok().and_then(|v| v.as_dict()) {
                reply.set("pick", self.candidates(&said));
            }
            return;
        }
        if let Ask::Do { id, verb: "run" } = ask {
            if let Some(r) = started(id, since) {
                reply.set("text", format!("开始了：「{}」", tidy(&r.name, task::NAME_MAX)));
                reply.set("started", r.id.as_str());
            }
        }
        reply.set("schedule", self.doc());
    }

    /// 排好的账号，用不了的在后面：照刚重新查过的那一份说（PROTOCOL 9.8 的 `schedule_pick`），登录失效、出口用不了是那时候才知道的，缓存里没有。看不到的
    /// 账号不列；头一个能用的正好是它时说一声
    fn candidates(&self, said: &Dict) -> Dict {
        let tool = said.str("tool").map(|t| t.to_string()).unwrap_or_default();
        let list = said.list("accounts").map(|l| l.items()).unwrap_or_default();
        let all: Vec<Cand> = list.iter().filter_map(|x| x.as_dict()).filter_map(|d| Cand::read(&d)).collect();
        let mut rows: Vec<V> = Vec::new();
        for (i, c) in all.iter().enumerate() {
            let why = c.no.as_ref().map_or(c.why.as_str(), |(_, text)| text.as_str());
            if let Some((tag, name)) = self.account(&tool, &c.id) {
                rows.push(V::Dict(slim(dict! {
                    "account" => tag.as_str(), "account_name" => name.as_str(), "plan" => or_null(&c.plan), "usable" => c.no.is_none(),
                    "code" => c.no.as_ref().map(|(code, _)| *code), "why" => tidy(why, 100)
                })));
            } else if i == 0 && c.no.is_none() {
                rows.push(V::Dict(dict! { "usable" => true, "hidden" => true }));
            }
        }
        let none = pick::nobody(&all, |c| self.account(&tool, &c.id).is_some()).text;
        let some = all.first().is_some_and(|c| c.no.is_none());
        slim(dict! { "accounts" => rows, "none" => if some { V::None } else { V::from(tidy(&none, 200)) } })
    }
}

/// since 以后手动起的那一次；它的记录要过一会儿才有，等不到是 None
fn started(task: &str, since: f64) -> Option<Run> {
    let end = monotonic() + RUN_WAIT;
    loop {
        if let Some(r) = record::load(Some(task)).into_iter().find(|r| r.manual && r.at >= since) {
            return Some(r);
        }
        if monotonic() >= end {
            return None;
        }
        sleep(0.1);
    }
}

/// 没有的那几项不写
fn slim(d: Dict) -> Dict {
    for k in d.keys() {
        if d.get(&k).is_some_and(|v| v.is_none()) {
            d.pop(&k);
        }
    }
    d
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::cmd::hub::TeamTag;
    use crate::core::tool::{claude, codex};

    const P: [u8; 32] = [7; 32];

    fn ask(j: &str) -> Option<Ask> {
        let d = json::loads(j).unwrap().as_dict().unwrap();
        let op = d.str("op").unwrap().to_string();
        Ask::parse(&op, &d)
    }

    /// 看得到 甲、b（Claude）、丙（ChatGPT），看不到 乙（Claude，会话走别的 Team 的服务器）
    fn phone() -> Phone {
        let hub = |n: &str| HubKind::Team(TeamTag::new(&n.repeat(32)).unwrap());
        let pick = |tool, key: &str, name: &str, at: &str| Pick {
            tool,
            key: key.into(),
            name: name.into(),
            hub: Some(hub(at)),
            api: false,
        };
        let all = vec![
            pick(claude(), "甲(a@example.com)", "甲", "1"),
            pick(claude(), "b@example.com", "b@example.com", "1"),
            pick(claude(), "乙(c@example.com)", "乙", "2"),
            pick(codex(), "丙(d@example.com)", "丙", "1"),
        ];
        Phone::of(all, hub("1"), &P, true)
    }

    fn run(tool: &str, key: &str) -> Run {
        let mut r = Run::new(&task::tests::task(&[180]), Some(1000.0), 1001.0);
        (r.tool, r.key, r.account) = (tool.into(), key.into(), "那时的名字".into());
        (r.plan, r.why) = ("Max 20x".into(), "本周还剩 80%".into());
        (r.state, r.session, r.began, r.over) = ("done", "session-1".into(), 1010.0, Some(1200.0));
        (r.repo, r.branch, r.onto, r.files) = ("/w".into(), "cca-schedule/x".into(), "main".into(), 3);
        (r.base, r.commit) = ("a".repeat(40), "b".repeat(40));
        (r.dir, r.said, r.prompt) = ("/w/.cca-schedule/x".into(), "理顺了".into(), "/simplify".into());
        r
    }

    fn text(d: &Dict) -> String {
        json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact())
    }

    #[test]
    fn asks() {
        assert_eq!(ask(r#"{"op":"schedule_list"}"#), Some(Ask::List { have: None }));
        let h = "0123456789abcdef";
        assert_eq!(ask(&format!(r#"{{"op":"schedule_list","h":"{h}"}}"#)), Some(Ask::List { have: Some(h.into()) }));
        assert_eq!(ask(&format!(r#"{{"op":"schedule_log","id":"{h}"}}"#)), Some(Ask::Log { run: h.into() }));
        assert_eq!(ask(r#"{"op":"schedule_pick","t":"00000001"}"#), Some(Ask::Pick { template: "00000001".into() }));
        for verb in ["on", "off", "rm", "run"] {
            let want = Ask::Do { id: "0a1b2c3d".into(), verb };
            assert_eq!(ask(&format!(r#"{{"op":"schedule_{verb}","id":"0a1b2c3d"}}"#)), Some(want));
        }
        assert_eq!(ask(&format!(r#"{{"op":"schedule_merge","id":"{h}"}}"#)), Some(Ask::Merge { run: h.into() }));
        let drop = |granted| Some(Ask::Drop { run: h.into(), granted });
        assert_eq!(ask(&format!(r#"{{"op":"schedule_drop","id":"{h}"}}"#)), drop(false));
        assert_eq!(ask(&format!(r#"{{"op":"schedule_drop","id":"{h}","g":"schedule_drop"}}"#)), drop(true));
        for bad in [
            r#"{"op":"schedule_what"}"#,
            r#"{"op":"schedule_list","h":"abc"}"#,
            r#"{"op":"schedule_log"}"#,
            r#"{"op":"schedule_log","id":"0a1b2c3d"}"#,
            r#"{"op":"schedule_pick","t":"claude"}"#,
            r#"{"op":"schedule_rm","id":"0123456789abcdef"}"#,
            r#"{"op":"schedule_run"}"#,
            r#"{"op":"schedule_drop","id":"0123456789abcdef","g":"reset_credit"}"#,
        ] {
            assert_eq!(ask(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_to_save() {
        let set = |j: &str| match ask(j) {
            Some(Ask::Set { id, want }) => Some((id, want)),
            _ => None,
        };
        let add = |more: &str| set(&format!(r#"{{"op":"schedule_add","t":"00000001"{more}}}"#));
        let (id, want) = add(r#","p":"simplify""#).unwrap();
        assert_eq!(id, None);
        assert_eq!(want.options(None, "iPhone"), ["--preset", "simplify", "--template", "00000001", "--by", "iPhone"]);
        let all =
            r#","n":"整理","l":"/simplify\n说清楚","d":"~/w","days":[1,3],"at":["03:10","12:00"],"w":2,"a":"auto","br":false"#;
        let (_, want) = add(all).unwrap();
        assert_eq!(want.account.as_deref(), Some(""), "自动挑");
        assert_eq!(
            want.options(want.account.as_deref(), "iPhone").join(" "),
            "--template 00000001 --name 整理 --prompt /simplify\n说清楚 --dir ~/w --days 1,3 --weeks 2 --at 03:10,12:00 --account auto \
             --branch off --by iPhone"
        );
        let edit = |more: &str| set(&format!(r#"{{"op":"schedule_edit","id":"0a1b2c3d"{more}}}"#));
        let (id, want) = edit(r#","br":true,"a":"0123456789abcdef""#).unwrap();
        assert_eq!((id.as_deref(), want.account.as_deref()), (Some("0a1b2c3d"), Some("0123456789abcdef")));
        assert_eq!(want.options(Some("a@example.com"), "x"), ["--account", "a@example.com", "--branch", "on", "--by", "x"]);
        // 照哪个模板、做什么都要说；改的要说改什么，不能换成别的现成的任务
        assert!(set(r#"{"op":"schedule_add","p":"simplify"}"#).is_none() && add("").is_none() && add(r#","l":"x""#).is_none());
        assert!(edit("").is_none() && edit(r#","p":"simplify""#).is_none());
        let zero = format!(r#","l":"a{}{}b""#, '\\', "u0000");
        for bad in [
            r#","p":"没有这个""#,
            r#","n":" ""#,
            r#","l":"""#,
            &zero,
            r#","d":"~/a\nb""#,
            r#","d":"""#,
            r#","days":[]"#,
            r#","days":[0]"#,
            r#","days":[8]"#,
            r#","days":["1"]"#,
            r#","at":[]"#,
            r#","at":["25:00"]"#,
            r#","at":["1:00","2:00","3:00","4:00","5:00","6:00","7:00"]"#,
            r#","w":5"#,
            r#","a":"甲""#,
            r#","br":1"#,
        ] {
            assert_eq!(edit(bad), None, "{bad}");
        }
    }

    #[test]
    fn who_may_do_what() {
        let want = || Box::new(Want { branch: Some(true), ..Want::default() });
        let id = || "0a1b2c3d".to_string();
        for (job, launches, slow) in [
            (Ask::List { have: None }, false, false),
            (Ask::Pick { template: id() }, false, true),
            (Ask::Set { id: None, want: want() }, true, false),
            (Ask::Set { id: Some(id()), want: want() }, true, false),
            (Ask::Do { id: id(), verb: "on" }, true, false),
            (Ask::Do { id: id(), verb: "run" }, true, false),
            (Ask::Do { id: id(), verb: "off" }, false, false),
            (Ask::Do { id: id(), verb: "rm" }, false, false),
            (Ask::Merge { run: id() }, false, true),
            (Ask::Drop { run: id(), granted: false }, false, true),
        ] {
            assert_eq!((job.launches(), job.slow()), (launches, slow), "{job:?}");
        }
        let me = phone();
        let tag = |key: &str| me.account("claude", &acct_id(key, claude())).map(|(t, _)| t.clone());
        let a = tag("甲(a@example.com)").unwrap();
        assert_eq!(me.named("claude", &a), Some(acct_id("甲(a@example.com)", claude())));
        assert_eq!(me.named("codex", &a), None, "不是这种工具的");
        assert_eq!(tag("乙(c@example.com)"), None, "看不到的");
    }

    #[test]
    fn a_run_on_a_phone() {
        let me = phone();
        let mut r = run("claude", "甲(a@example.com)");
        let d = me.run(&r, false);
        assert_eq!((d.str("account_name").as_deref(), d.str("plan").as_deref()), (Some("甲"), Some("Max 20x")));
        assert_eq!((d.str("dir").as_deref(), d.str("branch").as_deref()), (Some("/w"), Some("cca-schedule/x")));
        assert!(d.truthy("decide") && d.get("sid").is_none() && d.get("prompt").is_none());
        let resume: Vec<String> = d.list("resume").unwrap().items().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(resume, [session_tag(&P, "claude", "session-1"), d.str("account").unwrap().to_string()]);
        // 会话 id、提交号、账号表的键、那时的名字都不给
        for secret in ["session-1", "example.com", "aaaaaaa", "bbbbbbb", "那时的名字", ".cca-schedule"] {
            assert!(!text(&d).contains(secret), "{secret}：{}", text(&d));
        }
        assert_eq!(me.run(&r, true).str("prompt").as_deref(), Some("/simplify"));
        // 还开着的接进去
        (r.state, r.over, r.sid) = ("working", None, "ab".repeat(16));
        let d = me.run(&r, false);
        assert_eq!(d.str("sid").as_deref(), Some(r.sid.as_str()));
        assert!(d.get("resume").is_none() && !d.truthy("decide"));
        // 换着试了几个都没起来：记着的是起过会话的那个，话里说的是最后那个，它看不到就不说是哪个
        (r.state, r.over, r.code) = ("skipped", Some(1300.0), "risk".into());
        (r.text, r.who) = ("试了 2 个账号都没启动好，最后是「乙」：有冲突".into(), "乙(c@example.com)".into());
        let d = me.run(&r, false);
        assert_eq!((d.str("account_name").as_deref(), d.str("text").as_deref()), (Some("甲"), Some("会话没启动好")));
    }

    #[test]
    fn a_run_of_an_account_it_cannot_see() {
        let me = phone();
        let mut r = run("claude", "乙(c@example.com)");
        r.text = "乙 的额度用完了".into();
        let d = me.run(&r, true);
        assert!(d.truthy("hidden") && d.str("result").is_some());
        for secret in ["乙", "example.com", "那时的名字", "理顺了", "cca-schedule", "session-1", "80%", "/simplify", "Max 20x"]
        {
            assert!(!text(&d).contains(secret), "{secret}：{}", text(&d));
        }
        // 没挑到账号的：话里说的是它看不到的账号，就不说是哪个；没说哪个账号的、看得到的照说
        let miss = |tool: &str, who: &str| {
            let mut r = Run::new(&task::tests::task(&[180]), Some(1000.0), 1001.0);
            (r.state, r.over, r.tool, r.code) = ("skipped", Some(1002.0), tool.into(), "quota".into());
            (r.text, r.who) = ("「c@example.com」等 2 个账号：本周还剩 4%".into(), who.into());
            me.run(&r, false).str("text").map(|s| s.to_string())
        };
        for tool in ["claude", "codex", ""] {
            assert_eq!(miss(tool, "乙(c@example.com)").as_deref(), Some("账号的额度不够"), "{tool}");
            assert_eq!(miss(tool, "").as_deref(), Some("「c」等 2 个账号：本周还剩 4%"), "{tool}");
        }
        assert_eq!(miss("claude", "甲(a@example.com)").as_deref(), Some("「c」等 2 个账号：本周还剩 4%"));
        assert_eq!(miss("codex", "甲(a@example.com)").as_deref(), Some("账号的额度不够"), "另一种工具的同名账号");
        assert_eq!(
            ["login", "exit", "gone"].map(|c| me.said("claude", c, "乙 怎么了", "乙(c@example.com)")),
            ["账号没登录", "账号的出口现在用不了", "会话没启动好"]
        );
        // 队员在等你：照队员用的账号看，不是领队的
        let asks = |who: &str| me.said("claude", "", "接进队员 w1 的会话去答：删掉 a.txt", who);
        assert_eq!(asks("codex:丙(d@example.com)"), "接进队员 w1 的会话去答：删掉 a.txt");
        for who in ["claude:乙(c@example.com)", "codex:甲(a@example.com)"] {
            assert!(asks(who).ends_with("到那台电脑上看") && !asks(who).contains("a.txt"), "{who}：{}", asks(who));
        }
        // 账号风控说的是看得到的账号，话里还有另一个（出口被它用过）：不照原话说
        let risk = me.said("claude", "risk_burned_exit", "「甲」：这个出口被封号的 乙 用过", "甲(a@example.com)");
        assert_eq!(risk, "账号风控没让它启动（在那台电脑上能看到为什么）");
        // 等着再试的也一样
        let why = |who: &str| {
            let (text, who) = ("「乙」本周的额度用完了".into(), who.into());
            let retry = Some(task::Retry { due: 1.0, at: 2.0, until: 3.0, code: "quota".into(), text, who });
            let d = me.task(&Task { retry, ..task::tests::task(&[180]) }, &[], &mut Now::default(), 0.0);
            d.dict("retry").unwrap().str("text").unwrap().to_string()
        };
        assert_eq!((why("乙(c@example.com)").as_str(), why("").as_str()), ("账号的额度不够", "「乙」本周的额度用完了"));
    }

    #[test]
    fn who_it_would_use() {
        let me = phone();
        let cand = |key: &str, name: &str, no: Option<(&'static str, &str)>| Cand {
            key: key.into(),
            id: acct_id(key, claude()),
            name: name.into(),
            api: false,
            plan: "Max 20x".into(),
            five: None,
            week: Some(80),
            resets: None,
            ends: None,
            asked: None,
            far: false,
            live: 0,
            no: no.map(|(c, t)| (c, t.to_string())),
            why: "本周还剩 80%".into(),
        };
        let out = Some(("quota", "本周还剩 4%"));
        let d = me.picked("claude", &[cand("b@example.com", "b@example.com", None)]);
        assert_eq!((d.str("account_name").as_deref(), d.str("why").as_deref()), (Some("b"), Some("本周还剩 80%")));
        assert_eq!(text(&me.picked("claude", &[cand("乙(c@example.com)", "乙", None)])), r#"{"hidden":true}"#);
        let (a, c) = (cand("甲(a@example.com)", "甲", out), cand("乙(c@example.com)", "乙", out));
        let none = |all: &[Cand]| me.picked("claude", all).str("none").unwrap().to_string();
        assert_eq!(none(&[c.clone(), a]), "额度都不够了（「甲」等 2 个账号：本周还剩 4%）");
        assert_eq!(none(&[c]), "额度都不够了");
    }

    /// 刚查出来的（登录失效了）只有那条 `cca schedule pick --json` 知道：照它说的答，不照缓存再排一遍
    #[test]
    fn who_it_would_use_after_asking() {
        let me = phone();
        let row = |key: &str, name: &str, code: &str, why: &str| {
            V::Dict(dict! {
                "account" => name, "key" => key, "id" => acct_id(key, claude()), "plan" => "Max 20x", "usable" => code.is_empty(),
                "code" => code, "why" => why
            })
        };
        let ask = |rows: Vec<V>| {
            let said =
                dict! { "version" => 1, "kind" => "schedule_pick", "tool" => "claude", "accounts" => rows, "none" => V::None };
            let reply = dict! { "v" => 1, "ok" => true };
            me.done(&Ask::Pick { template: "00000001".into() }, 0.0, &reply, &text(&said));
            assert!(reply.get("schedule").is_none(), "看一眼的不带列表");
            reply.dict("pick").unwrap()
        };
        let bad = || row("甲(a@example.com)", "甲", "login", "登录失效了，要重新登录");
        let (unseen, b) =
            (row("乙(c@example.com)", "乙", "", "本周还剩 80%"), row("b@example.com", "b@example.com", "", "本周还剩 60%"));
        let d = ask(vec![unseen, b, bad()]);
        let rows: Vec<Dict> = d.list("accounts").unwrap().items().iter().map(|x| x.as_dict().unwrap()).collect();
        assert_eq!(text(&rows[0]), r#"{"usable":true,"hidden":true}"#);
        assert_eq!((rows.len(), rows[1].str("account_name").as_deref(), rows[1].truthy("usable")), (3, Some("b"), true));
        assert!(rows[1].str("account").is_some_and(|t| lower_hex(&t, 16)) && rows[1].get("code").is_none());
        let cols = ["account_name", "code", "why"].map(|k| rows[2].str(k).map(|s| s.to_string()).unwrap_or_default());
        assert_eq!(cols, ["甲", "login", "登录失效了，要重新登录"]);
        assert!(!rows[2].truthy("usable") && d.get("none").is_none() && !text(&d).contains("example.com"), "{}", text(&d));
        // 一个都用不了的说为什么，看不到的账号不说是哪个
        let none = |rows: Vec<V>| ask(rows).str("none").unwrap().to_string();
        assert_eq!(none(vec![bad()]), "没有能用的账号（要登录着的官方账号）");
        assert_eq!(none(vec![row("乙(c@example.com)", "乙", "quota", "本周的额度只剩 5%")]), "额度都不够了");
        // 那条 cca 什么都没说出来：不编一份
        let reply = dict! { "v" => 1, "ok" => true };
        me.done(&Ask::Pick { template: "00000001".into() }, 0.0, &reply, "");
        assert!(reply.get("pick").is_none());
    }

    #[test]
    fn a_task_on_a_phone() {
        let me = phone();
        let tpl = Template { id: "00000001".into(), name: "模板".into(), ..template::plain(claude(), "") };
        let of = |account: &str| {
            let t = Task { account: account.into(), by: "iPhone".into(), ..task::tests::task(&[190]) };
            me.task(&t, std::slice::from_ref(&tpl), &mut Now::default(), 0.0)
        };
        let d = of(&acct_id("甲(a@example.com)", claude()));
        assert_eq!((d.str("account_name").as_deref(), d.str("when").as_deref()), (Some("甲"), Some("每天 03:10")));
        assert!(d.str("account").is_some_and(|t| lower_hex(&t, 16)));
        assert!(d.truthy("fixed") && d.get("pick").is_none() && d.get("preset").is_none());
        let d = of(&acct_id("乙(c@example.com)", claude()));
        assert!(d.truthy("fixed") && d.get("account").is_none() && d.get("account_name").is_none());
        assert!(!text(&d).contains("example.com"), "{}", text(&d));
    }

    #[test]
    fn the_same_list_is_not_sent_twice() {
        let me = phone();
        let first = me.answer(&Ask::List { have: None }).unwrap().dict("schedule").unwrap();
        let h = first.str("h").unwrap().to_string();
        assert!(lower_hex(&h, 16) && first.truthy("add"));
        assert_eq!(first.list("presets").unwrap().items().len(), preset::ALL.len());
        let again = me.answer(&Ask::List { have: Some(h) }).unwrap();
        assert!(again.truthy("same") && again.get("schedule").is_none());
        assert!(me.answer(&Ask::List { have: Some("0".repeat(16)) }).unwrap().dict("schedule").is_some());
        assert!(me.answer(&Ask::Log { run: "0".repeat(16) }).is_none(), "没有这一次");
    }
}
