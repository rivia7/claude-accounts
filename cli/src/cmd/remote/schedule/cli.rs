//! `remote-schedule …`：`cca schedule`、App、手机（远程管理经 `cca schedule`）用的（docs/dev/schedule.md「命令」）。给人看的字写在 stdout，不对的说清楚
//! 退出码 1；`--json` 是给界面的（PROTOCOL 9.8）。改了任务以后 bash 再对一遍后台的启动器（`remote_launcher_sync`）。

use super::super::local::Status;
use super::super::manage::{ancestors, cmd_remote_end};
use super::super::template::{self, Template};
use super::super::{dirs, launch, local};
use super::branch::{self, repo_of};
use super::clock;
use super::pick::{self, Cand};
use super::preset::{self, Preset};
use super::record::{self, Run};
use super::run::{self, lost, place, problem, Which};
use super::task::{self, tidy_name, tidy_prompt, Task};
use super::when::{moment, parse_times, parse_weeks, parse_which, When, TIMES_MAX};
use super::{halfway, within, INSIDE};
use crate::cmd::settings::home_tilde;
use crate::cmd::table::account_named;
use crate::core::ctx::ctx;
use crate::core::model::acct_id;
use crate::core::tool::{tools, Using};
use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::getenv;
use crate::py::rand::token_hex;
use crate::py::text::fit;
use crate::py::time::{monotonic, sleep, time};
use crate::py::uni::width;
use crate::py::{die, exit, R};
use std::io::Read;

const USAGE: &str = "用法：remote-schedule list [--json] | add 选项… | edit 任务 选项… | on 任务 | off 任务 | rm 任务 | run 任务 [--wait|--json] | log [任务|运行] [--json] | open 运行 | merge 运行 | drop [--show] 运行 | presets [--json] | pick 模板|--tool 工具 [--account 账号] [--json]\n选项：--name 名字 --template 模板 | --tool claude|codex|agy --dir 文件夹 --preset 现成的任务 --prompt 要说的话 --at 时间 --days 星期几 --weeks 几周一次 --account 账号|auto --branch on|off";
/// 列表里最后那条回复最多给多少字（全的在 `log 运行` 里）
const SAID_SHORT: usize = 400;
/// `run --wait` 最多看这么久（秒）
const WATCH: f64 = 900.0;
/// 起了以后最多等这么久，等它把这一次记下来（秒）
const NOTED: f64 = 3.0;

pub fn cmd_remote_schedule(args: &[String]) -> R<()> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if matches!(words.first(), Some(&("add" | "edit" | "on" | "off" | "rm" | "run" | "merge" | "drop"))) && inside() {
        return die("定时任务的会话里不能加、改、删、再起定时任务，也不能替你合并改动：在你自己的终端或者 cca App 里来");
    }
    match words.as_slice() {
        ["list"] => list(),
        ["list", "--json"] => say_json(&doc()),
        ["add", rest @ ..] => add(rest),
        ["edit", who, rest @ ..] => edit(who, rest),
        ["on", who] => switch(who, true),
        ["off", who] => switch(who, false),
        ["rm", who] => rm(who, false),
        ["rm", who, "--by", _] => rm(who, true),
        ["run", who] => run_now(who, "").map(drop),
        ["run", who, how @ ("--wait" | "--json")] => run_now(who, how).map(drop),
        ["log"] => log(None),
        ["log", who] => log(Some(who)),
        ["log", who, "--json"] => {
            let d = dict! { "version" => 1, "kind" => "schedule_log" };
            d.update(&run_doc(&run_named(who)?, true));
            say_json(&d)
        }
        ["open", who] => open(who),
        ["merge", who] => merge(who),
        ["drop", "--show", who] => {
            let r = undecided(who)?;
            crate::out!("{}\t{}", r.id, change_text(&r));
            Ok(())
        }
        ["drop", who] => discard(who),
        ["presets"] => presets(),
        ["presets", "--json"] => say_json(&dict! { "version" => 1, "kind" => "schedule_presets", "presets" => preset_docs() }),
        ["pick", rest @ ..] if !rest.is_empty() => picks(rest),
        ["rows", rest @ ..] => rows(rest),
        ["start", id, rest @ ..] => start(id, rest),
        ["back", dir] => back(dir),
        _ => die(USAGE),
    }
}

/// 在定时任务的会话里：没有人看着，读的又可能是别人写的东西（issue、网页），不让它自己再安排以后的事：任务、任务照着启动的模板（template.rs）
/// 都不能改。里面另起的 cca、它开的协作的队员也算。看两样：会话里的程序都带着的环境变量（`INSIDE`：放到后台、脱开了那个会话的也还带着），
/// 和上一层层是不是这样的会话（工具没把环境变量传下来的）。拦的是模型顺手就这么做，不是安全边界：同一个用户做得了的，存心绕的拦不住
pub fn inside() -> bool {
    if getenv(INSIDE).is_some() {
        return true;
    }
    let (up, all) = (ancestors(), local::sessions(false));
    let mine: Vec<&Status> = all.iter().filter(|s| up.contains(&s.meta.pid)).collect();
    !mine.is_empty() && of_a_run(&mine, &all, &record::load(None))
}

/// mine 里有没有定时任务开的会话；协作的队员看它的领队
fn of_a_run(mine: &[&Status], all: &[Status], runs: &[Run]) -> bool {
    mine.iter().any(|s| {
        let lead = s.meta.swarm.as_ref().filter(|t| t.worker).and_then(|t| {
            all.iter().find(|x| x.meta.swarm.as_ref().is_some_and(|y| y.id == t.id && !y.worker))
            // 队员的编号和领队的一样
        });
        let sid = &lead.unwrap_or(s).meta.sid;
        runs.iter().any(|r| r.live() && r.sid == *sid)
    })
}

fn say_json(d: &Dict) -> R<()> {
    crate::out!("{}", json::dumps(&V::Dict(d.clone()), json::LINE));
    Ok(())
}

pub(super) fn or_null(s: &str) -> V {
    if s.is_empty() {
        V::None
    } else {
        V::from(s)
    }
}

/// 名字、编号，或者只有一个对得上的开头。空的什么都对不上
fn found<'a, T>(all: &'a [T], who: &str, id: impl Fn(&T) -> &str, name: impl Fn(&T) -> &str) -> Result<&'a T, usize> {
    let all = if who.is_empty() { &[] } else { all };
    if let Some(x) = all.iter().find(|x| id(x) == who || name(x) == who) {
        return Ok(x);
    }
    let some: Vec<&T> = all.iter().filter(|x| id(x).starts_with(who) || name(x).starts_with(who)).collect();
    match some.as_slice() {
        [x] => Ok(x),
        v => Err(v.len()),
    }
}

fn task_named(who: &str) -> R<Task> {
    match found(&task::load(), who, |t| &t.id, |t| &t.name) {
        Ok(t) => Ok(t.clone()),
        Err(0) => die(format!("没有叫「{who}」的定时任务（cca schedule 看有哪些）")),
        Err(_) => die(format!("有好几个定时任务对得上「{who}」：写全名字，或者用编号")),
    }
}

fn template_named(who: &str) -> R<Template> {
    let all = template::load();
    if who.is_empty() {
        return match all.as_slice() {
            [t] => Ok(t.clone()),
            [] => die("还没有会话模板：加上 --tool claude（或者 codex、agy），照它自己的设置启动；要换模型、参数的先建一个（cca remote template add 名字 工具）"),
            _ => die("要说用哪个会话模板：--template 名字（cca remote template 看有哪些）"),
        };
    }
    match found(&all, who, |t| &t.id, |t| &t.name) {
        Ok(t) => Ok(t.clone()),
        Err(0) => die(format!("没有叫「{who}」的会话模板（cca remote template 看有哪些）")),
        Err(_) => die(format!("有好几个会话模板对得上「{who}」：写全名字，或者用编号")),
    }
}

/// 运行：编号（或者它的开头）；写任务的名字是它最近的一次
fn run_named(who: &str) -> R<Run> {
    let all = record::load(None);
    if let Ok(r) = found(&all, who, |r| &r.id, |_| "") {
        return Ok(r.clone());
    }
    let tasks = task::load();
    let of = found(&tasks, who, |t| &t.id, |t| &t.name).ok().map(|t| t.id.clone());
    match all.iter().find(|r| Some(&r.task) == of.as_ref()) {
        Some(r) => Ok(r.clone()),
        None if of.is_some() => die("这个任务还没跑过"),
        None => die(format!("没有这一次运行：{who}（cca schedule log 看有哪些）")),
    }
}

// ---------------------------------------------------------------------------
// 列出来
// ---------------------------------------------------------------------------

/// 指定的账号现在叫什么（没有这个账号了、自动挑的是 None）
fn account_name(t: &Task, tpl: Option<&Template>) -> Option<String> {
    let tool = tpl.filter(|_| !t.account.is_empty())?.tool();
    template::picks(tool).into_iter().find(|p| acct_id(&p.key, tool) == t.account).map(|p| p.name)
}

/// 这一轮停下了（会话可能还开着，等你接着说）
fn stopped(r: &Run) -> bool {
    matches!(r.state, "done" | "failed")
}

pub(super) fn run_doc(r: &Run, whole: bool) -> Dict {
    let short: String = r.said.chars().take(SAID_SHORT).collect();
    let more = !whole && short.len() < r.said.len();
    let open = match () {
        () if r.live() && !r.sid.is_empty() => V::from("attach"),
        () if !r.live() && !r.session.is_empty() && r.began > 0.0 => V::from("resume"),
        () => V::None,
    };
    let time = |t: f64| if t > 0.0 { V::Float(t) } else { V::None };
    let decide = r.waits() && (!r.live() || stopped(r));
    dict! {
        "id" => r.id.as_str(), "task" => r.task.as_str(), "name" => r.name.as_str(), "state" => r.state, "live" => r.live(),
        "manual" => r.manual, "due_epoch" => time(r.due), "at_epoch" => r.at, "began_epoch" => time(r.began), "over_epoch" => r.over,
        "code" => or_null(&r.code), "text" => or_null(&r.says()), "prompt" => r.prompt.as_str(), "tool" => or_null(&r.tool),
        "account_key" => or_null(&r.key), "account" => or_null(&r.account), "plan" => or_null(&r.plan), "why" => or_null(&r.why),
        "sid" => or_null(&r.sid), "session" => or_null(&r.session), "dir" => or_null(&r.dir), "repo" => or_null(&r.repo),
        "branch" => or_null(&r.branch), "onto" => or_null(&r.onto), "base" => or_null(&r.base), "commit" => or_null(&r.commit),
        "files" => r.files, "fate" => or_null(&r.fate), "decide" => decide, "result" => outcome(r),
        "said" => if whole { r.said.as_str() } else { short.as_str() }, "more" => more, "open" => open
    }
}

/// 自动挑的任务现在会用哪个账号：只看缓存里的额度，不重新查（真的到点时旧的会重新查）。一种工具、一个模型只算一次
#[derive(Default)]
pub(super) struct Now(Vec<((&'static str, String), Option<Vec<Cand>>)>);

impl Now {
    /// 排好的账号（[`pick::all`]）；指定了账号的、模板没有了的、没算出来的是 None
    pub(super) fn of(&mut self, t: &Task, tpl: Option<&Template>) -> Option<&[Cand]> {
        let tpl = tpl.filter(|_| t.account.is_empty())?;
        let k = (tpl.tool().name, tpl.model.clone().unwrap_or_default());
        let at = self.0.iter().position(|(x, _)| *x == k).unwrap_or_else(|| {
            let all = pick::all(tpl.tool(), &k.1).map_err(|e| e.swallowed()).ok();
            self.0.push((k, all));
            self.0.len() - 1
        });
        self.0[at].1.as_deref()
    }
}

fn pick_doc(all: &[Cand]) -> Dict {
    match all.first().filter(|c| c.no.is_none()) {
        Some(c) => dict! { "account" => c.name.as_str(), "plan" => c.plan.as_str(), "why" => c.why.as_str(), "none" => V::None },
        None => dict! { "account" => V::None, "plan" => V::None, "why" => V::None, "none" => pick::nobody(all, |_| true).text },
    }
}

pub(super) fn task_doc(t: &Task, tpls: &[Template], picks: &mut Now, now: f64) -> Dict {
    let tpl = tpls.iter().find(|x| x.id == t.template);
    let bad = problem(t, tpl);
    let when = t.when.to_dict();
    let retry = t.retry.as_ref().map(|r| {
        dict! { "due_epoch" => r.due, "at_epoch" => r.at, "code" => r.code.as_str(), "text" => r.text.as_str() }
    });
    dict! {
        "id" => t.id.as_str(), "name" => t.name.as_str(), "preset" => or_null(&t.preset), "prompt" => t.prompt.as_str(),
        "template" => t.template.as_str(), "template_name" => tpl.map_or(V::None, |x| V::from(x.name.as_str())),
        "tool" => tpl.map_or(V::None, |x| V::from(x.tool.as_str())), "dir" => tpl.map_or(V::None, |x| or_null(&place(t, x))),
        "days" => when.get("days").unwrap_or(V::None), "times" => when.get("times").unwrap_or(V::None),
        "weeks" => i64::from(t.when.weeks), "when" => t.when.text(),
        "account" => or_null(&t.account), "account_name" => account_name(t, tpl),
        "pick" => picks.of(t, tpl).map_or(V::None, |all| V::Dict(pick_doc(all))), "branch" => t.branch, "on" => t.on,
        "by" => or_null(&t.by), "next_epoch" => if t.on { V::Float(t.when.next(now)) } else { V::None },
        "retry" => retry.map_or(V::None, V::Dict), "problem" => bad.as_ref().map_or(V::None, |(c, _)| V::from(*c)),
        "problem_text" => bad.map_or(V::None, |(_, s)| V::from(s))
    }
}

pub(super) fn preset_docs() -> Vec<V> {
    preset::ALL.iter().map(|p| V::Dict(p.doc())).collect()
}

/// `list --json`：任务、每个任务最近几次、现成的任务。只读自己的文件，不打开项目里的东西，不查额度
fn doc() -> Dict {
    let (now, tpls) = (time(), template::load());
    let mut picks = Now::default();
    let tasks: Vec<V> = task::load().iter().map(|t| V::Dict(task_doc(t, &tpls, &mut picks, now))).collect();
    let runs: Vec<V> = record::load(None).iter().map(|r| V::Dict(run_doc(r, false))).collect();
    dict! {
        "version" => 1, "kind" => "schedule", "tasks" => tasks, "runs" => runs, "presets" => preset_docs(),
        "running" => launch::running()
    }
}

/// 做得怎么样，几个字：`做完了，改了 3 个文件（还没合并）`、`没开始`
fn outcome(r: &Run) -> String {
    let mut s = record::state_text(r).to_string();
    if stopped(r) && r.files > 0 {
        let fate = match r.fate.as_str() {
            _ if r.branch.is_empty() => "",
            "" => "（还没合并）",
            "merged" => "（合并了）",
            "dropped" => "（没要）",
            _ => "（分支没有了）",
        };
        s += &format!("，改了 {} 个文件{fate}", r.files);
    }
    s
}

/// 一次运行一句话，带上为什么：`没开始：额度都不够了`
fn result_text(r: &Run) -> String {
    let mut s = outcome(r);
    let why = r.says();
    if !why.is_empty() {
        s += &format!("：{}", why.replace('\n', " "));
    }
    s
}

fn list() -> R<()> {
    let (now, tpls, all) = (time(), template::load(), task::load());
    if all.is_empty() {
        crate::out!("还没有定时任务。加一个：cca schedule add（现成的有 {} 个：cca schedule presets）", preset::ALL.len());
        return Ok(());
    }
    let runs = record::load(None);
    for t in &all {
        let tpl = tpls.iter().find(|x| x.id == t.template);
        let who = match account_name(t, tpl) {
            Some(n) => format!("用「{n}」"),
            None => "自动挑账号".to_string(),
        };
        let with = tpl.map_or_else(|| "模板没有了".to_string(), |x| format!("模板「{}」（{}）", x.name, x.tool().product));
        crate::out!("{}  {}  {}{}  {with}，{who}", t.id, t.name, t.when.text(), if t.on { "" } else { "（关着）" });
        if let Some((_, text)) = problem(t, tpl) {
            crate::out!("          跑不了：{text}");
        } else if let Some(r) = t.retry.as_ref().filter(|_| t.on) {
            crate::out!("          {}", task::retry_text(r, now));
        } else if t.on {
            crate::out!("          下一次：{}", moment(t.when.next(now), now));
        }
        if let Some(r) = runs.iter().find(|r| r.task == t.id) {
            crate::out!("          上一次：{} {}（cca schedule log {}）", moment(r.at, now), result_text(r), &r.id[..6]);
        }
    }
    if all.iter().any(|t| t.on) && !launch::running() {
        crate::out!("后台进程没在运行，到点不会开始：cca remote launcher 看状态");
    }
    Ok(())
}

fn presets() -> R<()> {
    for p in preset::ALL {
        let kind = if p.edits { "会改文件" } else { "只报告" };
        let when = p.when().map(|w| w.text()).unwrap_or_default();
        crate::out!("{}  {}：{}（{kind}；{when}）", p.id, p.name, p.about);
        let only: Vec<&str> = tools().iter().filter(|t| p.prompt(t).is_none()).map(|t| t.product).collect();
        if !only.is_empty() {
            crate::out!("          {} 做不了", only.join("、"));
        }
        if !p.needs().is_empty() {
            crate::out!("          {}", p.needs());
        }
    }
    Ok(())
}

fn log(who: Option<&str>) -> R<()> {
    let now = time();
    let all = record::load(None);
    // 写的是一次运行：全的
    if let Some(r) = who.and_then(|w| found(&all, w, |r| &r.id, |_| "").ok()) {
        return whole(r, now);
    }
    let of = match who {
        Some(w) => Some(task_named(w)?.id),
        None => None,
    };
    let mine: Vec<&Run> = all.iter().filter(|r| of.as_ref().is_none_or(|t| r.task == *t)).collect();
    if mine.is_empty() {
        crate::out!("还没跑过");
        return Ok(());
    }
    for r in mine {
        let who = if r.account.is_empty() { String::new() } else { format!("  {}", r.account) };
        crate::out!("{}  {}  {}{who}  {}", &r.id[..6], moment(r.at, now), r.name, result_text(r));
    }
    crate::out!("看一次的全部：cca schedule log 编号；接着和它说：cca schedule open 编号");
    Ok(())
}

fn whole(r: &Run, now: f64) -> R<()> {
    let end = r.over.map(|t| format!("，{} 结束", moment(t, now))).unwrap_or_default();
    crate::out!("{}：{} 开始{end}，{}", r.name, moment(r.at, now), result_text(r));
    if !r.account.is_empty() {
        let plan = if r.plan.is_empty() { String::new() } else { format!("（{}）", r.plan) };
        crate::out!("账号：{}{plan}，{}", r.account, r.why);
    }
    if !r.branch.is_empty() {
        let at = home_tilde(&r.repo);
        crate::out!("分支：{}（在 {at} 里）", r.branch);
        if r.changed() && r.fate.is_empty() {
            crate::out!("看改动：git -C {at} diff {}...{}", branch::from(r), r.branch);
            crate::out!("要的话：cca schedule merge {}；不要：cca schedule drop {}", &r.id[..6], &r.id[..6]);
        }
    } else if !r.dir.is_empty() {
        crate::out!("文件夹：{}", home_tilde(&r.dir));
    }
    crate::out!("说的话：{}", r.prompt);
    if !r.said.is_empty() {
        crate::out!("\n{}", r.said);
    }
    Ok(())
}

/// `pick 模板|--tool 工具 [--account 账号] [--json]`：现在会用哪个账号、为什么，别的为什么不用。会重新查太旧的额度
fn picks(rest: &[&str]) -> R<()> {
    let (who, rest) = match rest {
        [w, more @ ..] if !w.starts_with("--") => (Some(*w), more),
        _ => (None, rest),
    };
    let o = opts(rest)?;
    let tpl = template_of(&Opts { template: who.or(o.template), ..o })?;
    let all: Vec<Cand> = match o.account.filter(|a| *a != "auto" && !a.is_empty()) {
        Some(a) => pick::fixed(&tpl, &account_id(&tpl, a)?)?.into_iter().collect(),
        None => pick::auto(&tpl)?,
    };
    if o.json {
        let rows: Vec<V> = all.iter().map(|c| V::Dict(c.doc())).collect();
        let first = all.iter().find(|c| c.no.is_none());
        let none = if first.is_some() { V::None } else { V::from(pick::nobody(&all, |_| true).text) };
        return say_json(&dict! {
            "version" => 1, "kind" => "schedule_pick", "tool" => tpl.tool().name, "accounts" => rows, "none" => none
        });
    }
    if !all.iter().any(|c| c.no.is_none()) {
        crate::out!("现在没有能用的：{}", pick::nobody(&all, |_| true).text);
    }
    for (i, c) in all.iter().enumerate() {
        let plan = if c.plan.is_empty() { String::new() } else { format!("（{}）", c.plan) };
        match &c.no {
            None if i == 0 => crate::out!("现在会用：{}{plan}，{}", c.name, c.why),
            None => crate::out!("然后是：  {}{plan}，{}", c.name, c.why),
            Some((_, text)) => crate::out!("不用：    {}{plan}，{text}", c.name),
        }
    }
    Ok(())
}

/// `rows …`：`cca schedule add` 在终端里一步一步问的时候用的。presets 宽度、templates [现成的任务]：一行一个 choose_opt 的选项（值<TAB>名字<TAB>注记）；
/// dir 模板：模板写好了的文件夹（没写是空的）；fits 文件夹 现成的任务 自己写的话：在这个文件夹里做不了的说为什么；
/// when 现成的任务：哪几天<TAB>几点；check 几点 哪几天：看不懂的说为什么
fn rows(what: &[&str]) -> R<()> {
    match what {
        ["presets", cols] => {
            let cols: usize = cols.parse().unwrap_or(80);
            for p in preset::ALL {
                let about = format!("{}{}", p.about, if p.edits { "，会改文件" } else { "" });
                crate::out!("{}\t{}\t{}", p.id, p.name, fit(&about, cols.saturating_sub(width(p.name) + 2).max(20), false));
            }
        }
        ["templates", rest @ ..] => {
            let ready = rest.first().and_then(|p| preset::named(p));
            let does = |t: &Template, p: &Preset| {
                let Some(said) = p.prompt(t.tool()) else { return false };
                t.picks_dir() || !task::wants_commits(said) || repo_of(&t.dir).is_some()
            };
            let can = |t: &&Template| t.line_ok() && ready.is_none_or(|p| does(t, p));
            for t in template::load().iter().filter(can) {
                let at = if t.picks_dir() { String::new() } else { format!("，在 {} 里", home_tilde(&t.dir)) };
                crate::out!("{}\t{}\t{}{at}", t.id, t.name, t.tool().product);
            }
        }
        ["dir", who] => crate::out!("{}", template_named(who)?.dir),
        ["fits", dir, ready, said] => {
            let said = preset::named(ready).and_then(|p| p.prompt(&tools()[0])).unwrap_or(said);
            if task::wants_commits(said) && repo_of(dir).is_none() {
                return die(task::NO_COMMITS);
            }
        }
        ["when", who] => {
            let when = preset::named(who).and_then(Preset::when).or_else(|| When::new(0b001_1111, vec![180]));
            let Some(w) = when else { return die(USAGE) };
            let times: Vec<String> = w.times.iter().map(|t| format!("{:02}:{:02}", t / 60, t % 60)).collect();
            crate::out!("{}\t{}", w.days_text(), times.join(","));
        }
        ["check", at, days] => {
            when_of(&Opts { at: Some(at), days: Some(days), ..Opts::default() }, None, time())?;
        }
        _ => return die(USAGE),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 改
// ---------------------------------------------------------------------------

/// `add`、`edit` 的选项（没写的是 None）
#[derive(Default)]
struct Opts<'a> {
    name: Option<&'a str>,
    template: Option<&'a str>,
    tool: Option<&'a str>,
    dir: Option<&'a str>,
    preset: Option<&'a str>,
    prompt: Option<&'a str>,
    at: Option<&'a str>,
    days: Option<&'a str>,
    weeks: Option<&'a str>,
    account: Option<&'a str>,
    branch: Option<&'a str>,
    by: Option<&'a str>,
    json: bool,
}

fn opts<'a>(mut rest: &[&'a str]) -> R<Opts<'a>> {
    let mut o = Opts::default();
    while let [flag, more @ ..] = rest {
        if *flag == "--json" {
            (o.json, rest) = (true, more);
            continue;
        }
        let slot = match *flag {
            "--name" => &mut o.name,
            "--template" => &mut o.template,
            "--tool" => &mut o.tool,
            "--dir" => &mut o.dir,
            "--preset" => &mut o.preset,
            "--prompt" => &mut o.prompt,
            "--at" => &mut o.at,
            "--days" => &mut o.days,
            "--weeks" => &mut o.weeks,
            "--account" => &mut o.account,
            "--branch" => &mut o.branch,
            "--by" => &mut o.by,
            _ => return die(format!("不认识的选项：{flag}\n{USAGE}")),
        };
        let [v, more @ ..] = more else { return die(format!("{flag} 后面要写内容")) };
        if slot.replace(v).is_some() {
            return die(format!("{flag} 写了两次"));
        }
        rest = more;
    }
    Ok(o)
}

/// 话太长、有好几行的从标准输入读（`--prompt -`）
fn prompt_of(said: &str) -> R<String> {
    let mut text = said.to_string();
    if said == "-" {
        text.clear();
        std::io::stdin().take(64 * 1024).read_to_string(&mut text)?;
    }
    tidy_prompt(&text).or_else(die)
}

/// 什么时候跑：没说的照 was（原来的、现成任务建议的）。隔几周一轮的从 now 以后最早的那一次算起
fn when_of(o: &Opts, was: Option<&When>, now: f64) -> R<When> {
    let times = match o.at {
        Some(s) => match parse_times(s) {
            Some(v) => v,
            None => return die(format!("看不懂这个时间：{s}（写成 03:00，几个用逗号隔开）")),
        },
        None => match was {
            Some(w) => w.times.clone(),
            None => return die("要说几点开始：--at 03:00"),
        },
    };
    let (days, said) = match o.days {
        Some(s) => match parse_which(s) {
            Some((d, n)) => (d, n.or(Some(1))),
            None => return die(format!("看不懂是哪几天：{s}（每天、工作日、周末、一三五，或者 每两周的周日）")),
        },
        None => (was.map_or(0b111_1111, |w| w.days), None),
    };
    let weeks = match o.weeks {
        Some(s) => match parse_weeks(s) {
            Some(n) => n,
            None => return die(format!("看不懂是几周一次：{s}（1 到 4）")),
        },
        None => said.or(was.map(|w| w.weeks)).unwrap_or(1),
    };
    let Some(w) = When::new(days, times) else { return die(format!("一天最多 {TIMES_MAX} 个时间")) };
    match w.every(weeks, now) {
        Some(w) => Ok(w),
        None => die("最多隔四周一次"),
    }
}

/// 指定的账号的编号；`auto`、空的是自动挑（空的）
fn account_id(tpl: &Template, who: &str) -> R<String> {
    if who.is_empty() || who == "auto" || who == "自动" {
        return Ok(String::new());
    }
    let tool = tpl.tool();
    let _u = Using::tool(tool);
    let (_, table, _) = ctx()?;
    if let Some(k) = table.keys().into_iter().find(|k| acct_id(k, tool) == who) {
        return Ok(acct_id(&k, tool));
    }
    Ok(acct_id(&account_named(&table, who)?, tool))
}

/// 给任务定在哪个文件夹里做：模板写了的不用（空的），没写的要给，手机上建的只能在授权目录里
fn dir_of(tpl: &Template, said: Option<&str>, by: &str) -> R<String> {
    if !tpl.picks_dir() {
        return match said.filter(|d| !d.is_empty()) {
            Some(_) => die(format!("模板「{}」写好了在 {} 里做，不能另外选文件夹", tpl.name, home_tilde(&tpl.dir))),
            None => Ok(String::new()),
        };
    }
    let Some(said) = said.filter(|d| !d.is_empty()) else {
        return die(format!("模板「{}」没写在哪个文件夹：加上 --dir 文件夹", tpl.name));
    };
    if !by.is_empty() {
        return dirs::check(said).or_else(|e| {
            die(if e == "no_dir" {
                "没有这个文件夹了"
            } else {
                "只能选授权目录里的文件夹（cca remote dirs）"
            })
        });
    }
    let dir = path::abspath(&path::join(&std::env::current_dir()?.to_string_lossy(), &path::expanduser(said)));
    if !path::isdir(&dir) {
        return die(format!("没有这个文件夹：{dir}"));
    }
    Ok(dir)
}

/// 在不在单独的分支里做：说了的照说的（不是 git 仓库的不行），没说的是 git 仓库就在单独的分支里
fn branch_of(said: Option<&str>, dir: &str, want: bool) -> R<bool> {
    let repo = || repo_of(dir).is_some();
    match said {
        Some("on") if !repo() => die(format!("{} 不在 git 仓库里（或者还没有提交过）：没法在单独的分支里做", home_tilde(dir))),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(_) => die("--branch 后面是 on 或者 off"),
        None => Ok(want && repo()),
    }
}

/// 在这个文件夹里做得了：话里写了 `{新提交}` 的要在 git 仓库里，在单独的分支里做的改了要带得回来
fn fits(t: &Task, tpl: &Template) -> R<()> {
    if t.wants_commits() && repo_of(&place(t, tpl)).is_none() {
        return die(task::NO_COMMITS);
    }
    lost(t, tpl).map_or(Ok(()), die)
}

/// 还放得下一个，名字也没有重的（还没起名字的不看名字）
fn room(all: &[Task], name: &str) -> R<()> {
    if all.len() >= task::MAX {
        return die(format!("定时任务最多 {} 个：先删掉用不着的（cca schedule rm 名字）", task::MAX));
    }
    unique(all, name, "")
}

/// 名字没有重的
fn unique(all: &[Task], name: &str, id: &str) -> R<()> {
    if all.iter().any(|t| t.name == name && t.id != id) {
        return die(format!("已经有叫「{name}」的定时任务了"));
    }
    Ok(())
}

/// 没起名字的用现成任务的名字；别的任务已经叫这个了（同一件事给另一个项目也加一个）：后面写上文件夹，还重就再编号
fn free_name(all: &[Task], base: &str, dir: &str) -> String {
    let taken = |n: &str| all.iter().any(|t| t.name == n);
    let place = path::basename(dir);
    let tail = (1..).map(|n| if n == 1 { place.to_string() } else { format!("{place} {n}") });
    let mut names = std::iter::once(base.to_string()).chain(tail.map(|t| {
        let room = task::NAME_MAX.saturating_sub(base.chars().count() + 1);
        let cut: String = t.chars().skip(t.chars().count().saturating_sub(room)).collect();
        format!("{base} {cut}")
    }));
    names.find(|n| !taken(n)).unwrap_or_default()
}

/// 照哪个模板：说了的那个；只说了用哪个工具的（`--tool`）照它自己的设置（[`template::plain`]：还没有这样一个的，加任务时顺手建，编号是空的）
fn template_of(o: &Opts) -> R<Template> {
    match (o.template, o.tool) {
        (Some(_), Some(_)) => die("--template 和 --tool 只写一个"),
        (None, Some(name)) => match tools().iter().find(|t| t.name == name) {
            Some(t) => Ok(template::plain(t, &format!("定时任务 {}", t.product))),
            None => die("--tool 后面是 claude、codex 或者 agy"),
        },
        (who, None) => template_named(who.unwrap_or_default()),
    }
}

/// 加好、改好以后说的。made：模板是刚建的
fn say_saved(t: &Task, tpl: &Template, made: bool, as_json: bool, word: &str) -> R<()> {
    if as_json {
        return say_json(&dict! { "version" => 1, "kind" => "schedule_saved", "id" => t.id.as_str(), "name" => t.name.as_str() });
    }
    let now = time();
    crate::out!("{word}：「{}」，{}", t.name, t.when.text());
    let apart = if t.branch { "（在单独的分支里做，不动你正在改的）" } else { "" };
    crate::out!("  文件夹：{}{apart}", home_tilde(&place(t, tpl)));
    let new = if made { "（刚建的，照它自己的设置；换模型、参数：cca remote template）" } else { "" };
    crate::out!("  会话：照模板「{}」启动 {}{new}", tpl.name, tpl.tool().product);
    match account_name(t, Some(tpl)) {
        Some(n) => crate::out!("  账号：{n}"),
        None => crate::out!("  账号：自动挑，先用快作废的、剩得多的额度，基础套餐不用"),
    }
    if t.on {
        crate::out!("  下一次：{}（那时电脑在睡，醒来以后补上）", moment(t.when.next(now), now));
        crate::out!("  没有人看着：不再问信不信任这个文件夹；要你确认的操作会停下来等你，并通知你");
    }
    Ok(())
}

/// 手机的名字（`--by`，远程管理带的）
fn by_of(o: &Opts) -> String {
    super::super::far::clean(o.by.unwrap_or_default().trim(), 40)
}

fn add(rest: &[&str]) -> R<()> {
    let o = opts(rest)?;
    let tpl = template_of(&o)?;
    let ready: Option<&Preset> = match o.preset.filter(|p| !p.is_empty()) {
        Some(p) => match preset::named(p) {
            Some(x) => Some(x),
            None => return die(format!("没有叫「{p}」的现成任务（cca schedule presets 看有哪些）")),
        },
        None => None,
    };
    if !tpl.line_ok() {
        return die(format!("模板「{}」的参数里已经有一句话了，没法再交给它别的话：换一个模板", tpl.name));
    }
    let prompt = match (o.prompt, ready) {
        (Some(s), _) => prompt_of(s)?,
        (None, Some(p)) => match p.prompt(tpl.tool()) {
            Some(s) => s.to_string(),
            None => return die(format!("「{}」只有 Claude Code 能做：换一个 Claude Code 的模板", p.name)),
        },
        (None, None) => return die("要说做什么：--preset 现成的任务，或者 --prompt 要说的话"),
    };
    let name = match (o.name, ready) {
        (None, Some(_)) => String::new(), // 存的时候挑一个没人用的
        (n, _) => tidy_name(n.unwrap_or_default()).or_else(die)?,
    };
    let suggested = ready.and_then(Preset::when);
    let by = by_of(&o);
    let dir = dir_of(&tpl, o.dir, &by)?;
    let mut t = Task {
        id: String::new(),
        name,
        preset: ready.map(|p| p.id.to_string()).unwrap_or_default(),
        prompt,
        template: tpl.id.clone(),
        dir,
        when: when_of(&o, suggested.as_ref(), time())?,
        account: account_id(&tpl, o.account.unwrap_or_default())?,
        branch: false,
        on: true,
        by,
        at: time(),
        done: 0.0,
        retry: None,
        tried: Vec::new(),
        last: 0.0,
        head: String::new(),
    };
    t.branch = branch_of(o.branch, &place(&t, &tpl), true)?;
    fits(&t, &tpl)?;
    // 都对了才建模板：不然没加成的任务留下一个用不着的
    room(&task::load(), &t.name)?;
    let made = tpl.id.is_empty();
    let tpl = if made { template::keep(tpl)? } else { tpl };
    t.template = tpl.id.clone();
    t.restart(time());
    let t = task::locked(|all| {
        match ready.filter(|_| t.name.is_empty()) {
            Some(p) => t.name = free_name(all, p.name, &place(&t, &tpl)),
            None => unique(all, &t.name, "")?,
        }
        room(all, &t.name)?;
        t.id = task::new_id(all);
        all.push(t.clone());
        Ok(t)
    })?;
    say_saved(&t, &tpl, made, o.json, "加好了")
}

fn edit(who: &str, rest: &[&str]) -> R<()> {
    let o = opts(rest)?;
    if o.preset.is_some() || o.tool.is_some() {
        return die("改任务时不能换现成的任务（用 --prompt 改要说的话）、不写 --tool（用 --template 换模板）：要别的就另外加一个");
    }
    let old = task_named(who)?;
    let Some(tpl) = (match o.template {
        Some(t) => Some(template_named(t)?),
        None => old.template(),
    }) else {
        return die("它的会话模板没有了：用 --template 换一个");
    };
    if !tpl.line_ok() {
        return die(format!("模板「{}」的参数里已经有一句话了，没法再交给它别的话：换一个模板", tpl.name));
    }
    let mut t = old.clone();
    t.template = tpl.id.clone();
    if let Some(n) = o.name {
        t.name = tidy_name(n).or_else(die)?;
    }
    if let Some(p) = o.prompt {
        t.prompt = prompt_of(p)?;
    }
    // 在哪做、做什么是手机上定的，就只能在授权目录里做；在这台电脑上换了文件夹、模板的，是你自己定的了。只改几点、哪个账号这些不算
    let (by, moved) = (by_of(&o), o.dir.is_some() || o.template.is_some());
    let far = !by.is_empty() && (moved || o.prompt.is_some());
    if far && !moved && tpl.picks_dir() && dirs::check(&old.dir).is_err_and(|e| e == "bad_dir") {
        return die("它的文件夹不在授权目录里，在手机上改不了要做的事：在电脑上改，或者先授权那个文件夹（cca remote dirs）");
    }
    if moved || far {
        t.by = by;
        // 换了模板：新的写好了文件夹的，任务自己的那个不要了
        let said = o.dir.or(Some(old.dir.as_str()).filter(|d| tpl.picks_dir() && !d.is_empty()));
        t.dir = dir_of(&tpl, said, &t.by)?;
    }
    if o.at.is_some() || o.days.is_some() || o.weeks.is_some() {
        t.when = when_of(&o, Some(&old.when), time())?;
        // 只改了几点的：轮到的还是原来那几周
        if (t.when.days, t.when.weeks) == (old.when.days, old.when.weeks) {
            t.when.turn = old.when.turn;
        }
    }
    // 换了工具：原来指定的账号不是这种工具的了
    let other = old.template().is_some_and(|x| x.tool != tpl.tool);
    if let Some(a) = o.account.or(other.then_some("")) {
        t.account = account_id(&tpl, a)?;
    }
    if o.branch.is_some() || t.dir != old.dir || t.template != old.template {
        // 原来的文件夹不是 git 仓库才没在单独的分支里做的：换到仓库里就照平常的来
        let could = old.template().is_some_and(|x| repo_of(&place(&old, &x)).is_some());
        t.branch = branch_of(o.branch, &place(&t, &tpl), old.branch || !could)?;
    }
    fits(&t, &tpl)?;
    let t = task::locked(|all| {
        unique(all, &t.name, &t.id)?;
        let Some(x) = all.iter_mut().find(|x| x.id == t.id) else { return die("这个任务刚被删掉了") };
        // 到点、再试、上一次做完的照正在用的那一份；改了时间的从现在重新算
        (t.done, t.retry, t.tried, t.on, t.at) = (x.done, x.retry.clone(), x.tried.clone(), x.on, time());
        (t.last, t.head) = (x.last, x.head.clone());
        if t.when != x.when {
            t.restart(time());
        }
        *x = t.clone();
        Ok(t)
    })?;
    say_saved(&t, &tpl, false, o.json, "改好了")
}

fn switch(who: &str, on: bool) -> R<()> {
    let id = task_named(who)?.id;
    let now = time();
    let t = task::change(&id, |t| {
        if on && !t.on {
            t.restart(now); // 关着的时候该跑的不补
        }
        if !on {
            t.retry = None;
        }
        t.on = on;
        t.clone()
    });
    let Some(t) = t else { return die("这个任务刚被删掉了") };
    if !on {
        crate::out!("关掉了：「{}」不再自动开始", t.name);
        return Ok(());
    }
    crate::out!("打开了：「{}」，下一次 {}", t.name, moment(t.when.next(now), now));
    if let Some((_, text)) = problem(&t, t.template().as_ref()) {
        crate::out!("现在还跑不了：{text}");
    }
    Ok(())
}

/// far：从手机上来的。留下的里面有它看不到的账号跑的：只说几个，不说是哪个分支、在哪
fn rm(who: &str, far: bool) -> R<()> {
    let t = task_named(who)?;
    let live: Vec<Run> = record::load(Some(&t.id)).into_iter().filter(Run::live).collect();
    if !live.iter().all(stopped) {
        return die(format!("「{}」正在跑：等它做完，或者先结束那个会话，再删", t.name));
    }
    // 停下了、还开着等你接着说的：有人正看着的不动，没人的结束它，它的文件夹好收掉
    let all = local::sessions(false);
    if live.iter().any(|r| all.iter().any(|s| s.meta.sid == r.sid && s.viewers > 0)) {
        return die(format!("「{}」上一次的会话还有人开着：先退出它，再删", t.name));
    }
    for r in live {
        closed(r)?;
    }
    branch::sweep(&t.id);
    let left = branch::left(&t.id);
    let stays = branch::folders(&t.id);
    task::locked(|all| {
        all.retain(|x| x.id != t.id);
        Ok(())
    })?;
    record::drop_task(&t.id);
    crate::out!("删掉了：「{}」", t.name);
    if far {
        if !left.is_empty() {
            crate::out!("它改好、还没合并的分支还在那台电脑上：{} 个", left.len());
        }
        if !stays.is_empty() {
            crate::out!("有 {} 个文件夹没有删（里面有没提交的改动，或者还开着程序）", stays.len());
        }
        return Ok(());
    }
    if let Some(r) = left.first() {
        let more = if left.len() > 1 { format!(" 等 {} 个", left.len()) } else { String::new() };
        crate::out!("它改好、还没合并的分支还在：{}{more}（在 {} 里，用 git merge 合并）", r.branch, home_tilde(&r.repo));
    }
    for at in stays {
        crate::out!("这个文件夹没有删（里面有没提交的改动，或者还开着程序）：{}", home_tilde(&at));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 跑
// ---------------------------------------------------------------------------

/// `run 任务 [--wait|--json]`：现在跑一次，另起一个进程去起。交出运行的编号；--wait：看着它开始做了（或者没起成）才回来
fn run_now(who: &str, how: &str) -> R<String> {
    let t = task_named(who)?;
    if let Some((_, text)) = problem(&t, t.template().as_ref()) {
        return die(format!("「{}」跑不了：{text}", t.name));
    }
    let run = token_hex(8);
    let Some(mut child) = clock::spawn(&[t.id.as_str(), "--run", &run]) else { return die("没起来：再试一次") };
    // 等它把这一次记下来了再说编号：照编号马上去看的找得到
    let end = monotonic() + NOTED;
    while !record::kept(&run) && monotonic() < end {
        if child.try_wait().is_ok_and(|x| x.is_some()) && !record::kept(&run) {
            return die("没起来：再试一次");
        }
        sleep(0.02);
    }
    match how {
        "--json" => say_json(&dict! { "version" => 1, "kind" => "schedule_run", "run" => run.as_str(), "task" => t.id.as_str() })?,
        "--wait" => watch(&t, &run)?,
        _ => crate::out!("开始了：「{}」。看它到哪一步了：cca schedule log {}", t.name, &run[..6]),
    }
    Ok(run)
}

fn watch(t: &Task, run: &str) -> R<()> {
    let end = monotonic() + WATCH;
    let (mut said, mut seen) = (String::new(), false);
    crate::err!("「{}」：在挑账号…", t.name);
    while monotonic() < end {
        sleep(0.5);
        let Some(r) = record::read(run) else {
            if seen {
                return die("这一次的记录没有了");
            }
            continue;
        };
        seen = true;
        if !r.account.is_empty() && r.over.is_none() && r.account != said {
            said.clone_from(&r.account);
            crate::err!("用「{}」启动（{}）…", r.account, r.why);
        }
        if r.over.is_some() && r.began == 0.0 && r.state != "starting" {
            return die(format!("{}：{}", record::state_text(&r), r.text));
        }
        if r.began > 0.0 || r.state == "ask" {
            crate::out!("{}。看着它做：cca schedule open {}；做完了会通知你", record::state_text(&r), &run[..6]);
            return Ok(());
        }
    }
    die(format!("还没开始：过一会儿用 cca schedule log {} 看", &run[..6]))
}

/// `open 运行`：打开那一次的会话用的两行（bash 照它接进去、续接）：`attach 会话编号`，或者 `resume 工具 对话编号`
fn open(who: &str) -> R<()> {
    let r = run_named(who)?;
    if r.live() && !r.sid.is_empty() && record::hosted(&r.sid) {
        crate::out!("attach {}", r.sid);
        return Ok(());
    }
    if r.session.is_empty() || r.began == 0.0 {
        return die(format!("这一次没有能打开的会话：{}", result_text(&r)));
    }
    crate::out!("resume {} {}", r.tool, r.session);
    Ok(())
}

/// 一次运行留下的、还等你处理的改动（还没收好的先收）；没有的说为什么
fn undecided(who: &str) -> R<Run> {
    let r = run_named(who)?;
    if r.live() && !stopped(&r) {
        return die(format!("「{}」这一次还没做完", r.name));
    }
    let r = branch::gather(&r).or_else(die)?;
    if !r.changed() {
        return die(format!("「{}」这一次没有留下改动", r.name));
    }
    match branch::settle(&r).as_str() {
        "" => Ok(r),
        "merged" => die("这一次的改动已经合并了"),
        "dropped" => die("这一次的改动已经不要了"),
        _ => die(format!("分支 {} 没有了", r.branch)),
    }
}

/// 收 worktree 以前：停下了、还开着等你接着说的会话结束掉（之后还能续接），没收好的再收一次。返回最后写下的记录
fn closed(r: Run) -> R<Run> {
    if !r.live() || !record::hosted(&r.sid) {
        return Ok(r);
    }
    cmd_remote_end(std::slice::from_ref(&r.sid))?;
    branch::gather(&record::read(&r.id).unwrap_or(r)).or_else(die)
}

/// 问要不要丢掉时说的：`「简化新代码」昨天 03:10 那一次改的 3 个文件（分支 cca-schedule/…）`
fn change_text(r: &Run) -> String {
    format!("「{}」{} 那一次改的 {} 个文件（分支 {}）", r.name, moment(r.at, time()), r.files, r.branch)
}

/// 要处理哪一次的改动，和它那个仓库的锁（拿到处理完为止）：拿到了再看它还要不要处理，两边一起点的，后一个看到的就是已经处理好了的。上一次合并断在
/// 半路上的先退回去
fn chosen(who: &str) -> R<(Run, Option<std::fs::File>)> {
    let repo = run_named(who)?.repo;
    let lock = branch::alone(&repo).or_else(die)?;
    halfway::mend(&repo).or_else(die)?;
    Ok((closed(undecided(who)?)?, lock))
}

/// `merge 运行`：把它的改动合进仓库现在的分支（只在这台电脑上，不推送）
fn merge(who: &str) -> R<()> {
    let (r, _lock) = chosen(who)?;
    let into = branch::merge(&r).or_else(die)?;
    record::decide(&r, "merged");
    // 它换到了别的分支上又提交了的（branch.rs 的 `save`）：合进去的只有这一次自己的分支
    let rest = if r.loose.is_empty() { String::new() } else { format!("。没带上的：{}", r.loose) };
    crate::out!("合并进 {into} 了：{}。只在这台电脑上，没有推送{rest}", change_text(&r));
    Ok(())
}

/// `drop 运行`：它的改动不要了，分支和 worktree 都删掉
fn discard(who: &str) -> R<()> {
    let (r, _lock) = chosen(who)?;
    branch::discard(&r).or_else(die)?;
    record::decide(&r, "dropped");
    crate::out!("删掉了：{}", change_text(&r));
    Ok(())
}

/// `back 文件夹`：在一次运行的文件夹里开的会话结束了（bash 的 `run_account`，多半是续接的）：它又改了的收进那一次的分支，说一句。那一次自己的会话
/// 还开着的归它的宿主，里面还有别人的等他结束时再收
fn back(dir: &str) -> R<()> {
    let id = super::run_in(dir);
    let Some(r) = record::load(None).into_iter().find(|r| Some(&*r.id) == id) else { return Ok(()) };
    if within::another(&branch::worktree(&r.repo, &r.id), &ancestors()).is_some() {
        return Ok(());
    }
    let now = branch::again(&r);
    if !now.loose.is_empty() {
        crate::out!("{}", now.loose);
    } else if now.waits() && now.commit != r.commit {
        crate::out!("收进了分支 {}，要的话合并：cca schedule merge {}", now.branch, &now.id[..6]);
    }
    Ok(())
}

/// `start 编号 [--due 到点的时间] [--until 试到什么时候] [--run 运行的编号]`：后台起的
fn start(id: &str, rest: &[&str]) -> R<()> {
    let (mut which, mut rest) = (Which { due: None, until: None, run: None }, rest);
    let num = |v: &str| v.parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.0);
    while let [flag, v, more @ ..] = rest {
        match *flag {
            "--due" => which.due = num(v),
            "--until" => which.until = num(v),
            "--run" => which.run = Some(v.to_string()),
            _ => return die(USAGE),
        }
        rest = more;
    }
    if !rest.is_empty() {
        return exit(2);
    }
    run::start(id, &which)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn options() {
        let o = opts(&["--name", "x", "--json", "--at", "3:00"]).unwrap();
        assert_eq!((o.name, o.at, o.json, o.days), (Some("x"), Some("3:00"), true, None));
        for bad in [&["--name"][..], &["--name", "a", "--name", "b"], &["--what", "x"], &["x"]] {
            let e = opts(bad).err().unwrap();
            e.swallowed();
        }
    }

    #[test]
    fn times() {
        let was = When::new(1, vec![180]).unwrap().every(2, 0.0).unwrap();
        let f = |at: Option<&str>, days: Option<&str>, weeks: Option<&str>, was: Option<&When>| {
            let o = Opts { at, days, weeks, ..Opts::default() };
            when_of(&o, was, 0.0).map(|w| w.text()).map_err(|e| e.swallowed())
        };
        assert_eq!(f(Some("4:00"), None, None, Some(&was)), Ok("每两周的周一 04:00".into()));
        assert_eq!(f(None, Some("每天"), None, Some(&was)), Ok("每天 03:00".into()), "说了哪几天、没说几周一次：每周");
        assert_eq!(f(None, Some("每四周的周日"), None, Some(&was)), Ok("每四周的周日 03:00".into()));
        assert_eq!(f(None, None, Some("1"), Some(&was)), Ok("每周一 03:00".into()));
        assert_eq!(f(Some("4:00"), None, None, None), Ok("每天 04:00".into()));
        assert!([(None, None, None), (Some("4"), None, None), (Some("4:00"), Some("哪天"), None), (Some("4:00"), None, Some("9"))]
            .into_iter()
            .all(|(at, days, weeks)| f(at, days, weeks, None).is_err()));
    }

    #[test]
    fn names_that_are_free() {
        let mut all: Vec<Task> = Vec::new();
        let mut add = |dir: &str| {
            let n = free_name(&all, "简化新代码", dir);
            all.push(Task { name: n.clone(), ..task::tests::task(&[180]) });
            n
        };
        assert_eq!(add("/w/一"), "简化新代码");
        assert_eq!((add("/w/一"), add("/w/二")), ("简化新代码 一".into(), "简化新代码 二".into()));
        assert_eq!((add("/w/一"), add("/w/一")), ("简化新代码 一 2".into(), "简化新代码 一 3".into()));
        let long = "长".repeat(60);
        let (a, b) = (add(&long), add(&long));
        assert_eq!((a.chars().count(), b.chars().count()), (task::NAME_MAX, task::NAME_MAX));
        assert!(a != b && b.ends_with(" 2"), "{a} {b}");
    }

    #[test]
    fn sessions_of_a_run() {
        let st = |n: u8, swarm: &str| {
            let swarm = swarm.split_once(' ').map_or(String::new(), |(id, role)| {
                format!(r#","swarm":{{"id":"{}","role":"{role}","name":"w1"}}"#, id.repeat(16))
            });
            let sid = format!("{n:x}").repeat(32);
            Status::from_json(&format!(
                r#"{{"v":1,"sid":"{sid}","pid":{n},"tool":"claude","key":"k","name":"n","cwd":"/","since":1,"cols":9,"rows":9,"viewers":0,"local":false{swarm}}}"#
            ))
            .unwrap()
        };
        // 1 是定时任务开的领队，2 是它的队员；3 自己开的领队，4 是它的队员；5 平常的
        let all = [st(1, "a lead"), st(2, "a worker"), st(3, "b lead"), st(4, "b worker"), st(5, "")];
        let mut run = Run::new(&task::tests::task(&[180]), None, 1.0);
        (run.state, run.sid) = ("working", "1".repeat(32));
        let runs = |r: &Run| (0..5).filter(|i| of_a_run(&[&all[*i]], &all, std::slice::from_ref(r))).collect::<Vec<_>>();
        assert_eq!(runs(&run), [0, 1]);
        assert!(of_a_run(&[&all[4], &all[0]], &all, std::slice::from_ref(&run)), "里面另起的一次 cca：外面那个算");
        run.sid = "5".repeat(32);
        assert_eq!(runs(&run), [4]);
        run.over = Some(2.0);
        assert!(runs(&run).is_empty(), "结束了的");
    }

    #[test]
    fn who_is_meant() {
        let all = [("0a1b", "整理"), ("0a2c", "整理代码"), ("ff00", "别的")];
        let f = |who: &str| found(&all, who, |x| x.0, |x| x.1).map(|x| x.0);
        assert_eq!(f("整理"), Ok("0a1b"), "写全了名字的就是它");
        assert_eq!(f("整"), Err(2));
        assert_eq!(f("0a2"), Ok("0a2c"));
        assert_eq!((f(""), f("没有")), (Err(0), Err(0)));
        // 运行没有名字：空的不能当成「名字对上了」
        assert_eq!(found(&all, "", |x| x.0, |_| "").err(), Some(0));
    }
}
