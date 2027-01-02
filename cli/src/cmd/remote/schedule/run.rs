//! 起一次定时任务的会话（docs/dev/schedule.md「到点以后」）。后台的启动器到点了（clock.rs）、有人点了「现在跑一次」（cli.rs），都另起一个
//! `remote-schedule start 任务`：它挑账号、开单独的分支、起会话，等到工具真的开始做了就退出，之后的事归会话的宿主（host/job.rs）。
//!
//! 不用起的：上一次的还在做；做的是新提交的事（话里有 `{新提交}`）、却没有新提交；以前几次的改动攒了 [`branch::LEFT_MAX`] 次还没处理。
//! 一个账号起不来（出口检测没过、账号风控说有冲突）换下一个，会话最多起 [`TRIES`] 次。都不行、等一等可能就好的（额度不够、开着的会话太多、
//! 网络不通）隔 [`AGAIN`] 再试，没起来过的账号排到后面，最多试 [`AGAIN_FOR`] 那么久，还不行就跳过这一次、说一声；「现在跑一次」的不再试。

use super::super::launch::{spawn_session, Plan, RiskLook, Start};
use super::super::local::Note;
use super::super::pty::Size;
use super::super::spawn::{keep_env, new_sid, session_room, Job};
use super::super::template::{self, args_problems, Pick, Template};
use super::super::{dirs, hook, popup, status};
use super::branch::{self, Stand};
use super::phone::Phone;
use super::pick::{self, Auto, Cand};
use super::preset;
use super::record::{self, Run};
use super::task::{self, Retry, Task};
use super::SCHEDULED;
use crate::cmd::kid;
use crate::cmd::presence::flock;
use crate::cmd::risk::preflight::PreflightDecision;
use crate::cmd::session::limit::{self, SessionBlock};
use crate::core::tool::{Kind, Tool};
use crate::py::path;
use crate::py::proc::getenv;
use crate::py::rand::uuid4;
use crate::py::time::{monotonic, sleep, time};
use crate::py::R;
use std::os::unix::fs::OpenOptionsExt;

/// 会话开多大：没人看着，有人接进来时照他的终端改
const SIZE: Size = Size { cols: 120, rows: 40 };
/// 一次最多起几个会话（一个账号一个）：起以前就知道不行的账号（风控说有冲突）不算
const TRIES: usize = 3;
/// 没起成隔多久再试、从头一次算起最多试多久（秒）
const AGAIN: f64 = 1200.0;
const AGAIN_FOR: f64 = 3.0 * 3600.0;
/// 工具起来以后再等这么久看它开始做了没有（秒）：之后的事都归宿主
const BEGIN: f64 = 60.0;
/// 起一个会话最多等这么久（秒）：比宿主自己等工具起来的（job.rs 的 `START_MAX`）长
const START_WAIT: f64 = 420.0;
/// 两次看钟隔得比这久的是电脑睡过去了：只算这么多（同 job.rs）
const STEP_MAX: f64 = 5.0;
/// 新建会话的频率限制最多等这么久（秒）
const RATE_WAIT: f64 = 90.0;
/// 会话的环境里另带的（起的会话只留 `KEEP_ENV` 那几个）：只有测试设它们，把宿主的时限调短、关掉会话限制
const JOB_KEEP: &[&str] =
    &["CCA_JOB_START", "CCA_JOB_STUCK", "CCA_JOB_QUIET", "CCA_JOB_WORK", "CCA_JOB_ASK", "CCA_JOB_AFTER", "CCA_SESSION_LIMIT"];
/// Claude Code 认 StopFailure 的最早的版本（实测：2.1.72 没有、2.1.100 有）
const STOP_FAILURE_SINCE: &str = "2.1.100";

/// 没有人看着的规矩：任务的那句话里不用写。Claude Code 的经 `--append-system-prompt` 给（开头是命令时后面的字都成了命令的参数，上下文压缩过
/// 也还在），别的两种接在那句话后面。「没有发现」四个字宿主照它不弹通知（host/job.rs 的 `nothing`），头一行放进通知里
const RULES: &str = "这次会话是 cca 的定时任务开的，没有人看着：不要停下来问，拿不准的不做，写进最后的回复。任务里没说要推送、开 PR、合并、发布、发评论的，都不要做。\
最后的回复头一行用一句话说清楚结果（会放进通知里），再写查了什么、改了什么、还有什么要人来定；任务没说用什么语言就用中文。\
什么都没发现、也没有改动的，只回「没有发现」这四个字。以后有人接着和你说话，就照平常来。";

/// 规矩，在单独的分支里做的多几句（worktree 就在原来的仓库里面：不说清楚的话容易改到外面那一份去；被 git 忽略的跟不到分支里）
fn rules(repo: &str, branch: &str) -> String {
    if branch.is_empty() {
        return RULES.to_string();
    }
    format!(
        "{RULES}现在的文件夹是 cca 从 {repo} 单独检出来的一份，在分支 {branch} 上：改动都留在这里，不用提交（cca 会提交到这个分支），不要去动原来那一份。被 git 忽略的文件不会留下：要留的别写在那里。没装的依赖就装在这里。"
    )
}

/// 没起成：原因码、一句话（说的是哪个账号：账号表的键，没说是空的），等一等再试有没有用
#[derive(Debug, PartialEq)]
pub struct Miss {
    pub code: String,
    pub text: String,
    pub who: String,
    pub later: bool,
}

fn no(code: &str, text: impl Into<String>) -> Miss {
    Miss { code: code.into(), text: text.into(), who: String::new(), later: false }
}

fn later(code: &str, text: impl Into<String>) -> Miss {
    Miss { later: true, ..no(code, text) }
}

/// 单独的分支里做不了的怎么办（界面上的开关、命令行的选项）
const OFF: &str = "关掉「在单独的 git 分支里做」（--branch off），直接在原来的文件夹里做";

/// 在哪个文件夹里做：模板写了的是它的，没写的是任务自己的
pub fn place(t: &Task, tpl: &Template) -> String {
    if tpl.picks_dir() {
        t.dir.clone()
    } else {
        tpl.dir.clone()
    }
}

/// 这个任务现在有什么问题（一直起不了的那种：原因码、一句话）；没有是 None。只看写着的和文件夹在不在，不打开项目里的东西
pub fn problem(t: &Task, tpl: Option<&Template>) -> Option<(&'static str, String)> {
    let Some(tpl) = tpl else { return Some(("no_template", "它的会话模板没有了：换一个模板".into())) };
    if !tpl.line_ok() {
        return Some(("no_line", format!("模板「{}」的参数里已经有一句话了，没法再交给它别的话", tpl.name)));
    }
    let dir = place(t, tpl);
    if dir.is_empty() {
        return Some(("need_dir", format!("模板「{}」没写在哪个文件夹：给任务选一个", tpl.name)));
    }
    if !path::isdir(&dir) {
        return Some(("no_dir", format!("文件夹没有了：{}", crate::cmd::settings::home_tilde(&dir))));
    }
    // 手机上建的：只能在授权目录里，后来不让了的也不行
    if tpl.picks_dir() && !t.by.is_empty() && dirs::check(&dir).is_err() {
        return Some(("bad_dir", format!("{} 不在授权目录里了（cca remote dirs）", crate::cmd::settings::home_tilde(&dir))));
    }
    let tool = tpl.tool();
    let picks = template::picks(tool);
    if picks.is_empty() {
        return Some(("no_account", format!("还没有 {} 账号", tool.label)));
    }
    if !t.account.is_empty() && !picks.iter().any(|p| crate::core::model::acct_id(&p.key, tool) == t.account) {
        return Some(("no_account", "指定的账号没有了：换一个，或者改成自动挑".into()));
    }
    None
}

/// 在单独的分支里做、可是这件事要改的那个文件被 git 忽略了：改了也带不回来，说怎么办。不是这样的是 None
pub fn lost(t: &Task, tpl: &Template) -> Option<String> {
    let p = preset::named(&t.preset).filter(|_| t.branch)?;
    let files = p.files(tpl.tool());
    branch::ignored(&place(t, tpl), files)
        .then(|| format!("「{}」要改的 {} 被这个仓库的 git 忽略了，在单独的分支里改了带不回来：{OFF}", p.name, files.join("、")))
}

/// 参数里有没有说接着哪个会话、用哪个编号：说了的不另给编号（Claude Code）
fn names_session(args: &[String]) -> bool {
    const ONES: [&str; 6] = ["--session-id", "--resume", "-r", "--continue", "-c", "--from-pr"];
    args.iter()
        .take_while(|a| *a != "--")
        .any(|a| ONES.contains(&a.as_str()) || ONES.iter().any(|o| a.starts_with(&format!("{o}="))))
}

/// 规矩经 `--append-system-prompt` 给 Claude Code：模板自己写了这个选项的接在它后面（写两次只认后一个）。返回要不要接在那句话后面
/// （模板写的是文件，两个选项不能一起用；那句话开头是命令的就不给了）
fn claude_rules(args: &mut Vec<String>, own: &mut [String], line: &str, rules: &str) -> bool {
    const SAYS: &str = "--append-system-prompt";
    let end = own.iter().position(|a| a == "--").unwrap_or(own.len());
    let own = &mut own[..end];
    if let Some(i) = own.iter().position(|a| a == SAYS || a.starts_with(&format!("{SAYS}="))) {
        let at = if own[i] == SAYS { i + 1 } else { i };
        if let Some(v) = own.get_mut(at) {
            v.push_str(&format!("\n\n{rules}"));
        }
        return false;
    }
    if own.iter().any(|a| a.starts_with(&format!("{SAYS}-file"))) {
        return !line.starts_with('/');
    }
    args.extend([SAYS.into(), rules.into()]);
    false
}

/// 给工具的参数：模板的（模型这些在前面），这一次的会话编号（Claude Code）、信任这个文件夹（Codex 经 `-c`，别的两种照 `SCHEDULED`）、没有人看着的
/// 规矩，最后是要它做的那句话。另交出会话的编号（工具自己定的是空的）
fn args_of(tpl: &Template, api: bool, dir: &str, line: &str, rules: &str) -> (Vec<String>, String) {
    let (mut args, mut own) = (tpl.knob_args(api), tpl.args.clone());
    let mut session = String::new();
    let after = match tpl.tool().kind {
        Kind::Claude => {
            if !names_session(&own) {
                session = uuid4();
                args.extend(["--session-id".into(), session.clone()]);
            }
            claude_rules(&mut args, &mut own, line, rules)
        }
        Kind::Codex => {
            args.extend(["-c".into(), crate::cmd::guard::trust_arg(&path::realpath(dir))]);
            true
        }
        _ => true,
    };
    args.extend(own);
    args.extend(if after { tpl.line_args(&format!("{line}\n\n（{rules}）")) } else { tpl.line_args(line) });
    (args, session)
}

/// 刚起过好几个会话的：等一等再起（只差几秒的 `spawn_session` 自己等）
fn wait_rate(tool: &Tool, key: &str) {
    let end = monotonic() + RATE_WAIT;
    while let Err((SessionBlock::RateLimited { wait_secs, .. }, _)) = limit::precheck_block(tool, key) {
        if monotonic() + wait_secs > end {
            return;
        }
        sleep(wait_secs.max(0.0) + 0.2);
    }
}

/// 起了以后：工具开始做了、或者起来了一会儿（停在什么上面由宿主说）是 Ok；没起来的是原因。只算醒着的时间，和宿主一样。等了这么久会话还在、
/// 也没说没起来（宿主该早就说了）：还是归它，不另换一个账号再起
fn watch(run: &str, sid: &str) -> Result<(), Miss> {
    let gone = || later("gone", "会话没启动完就没了");
    let (mut last, mut waited, mut look) = (monotonic(), 0.0, 5.0);
    loop {
        sleep(0.5);
        let now = monotonic();
        waited += (now - last).clamp(0.0, STEP_MAX);
        last = now;
        let r = record::read(run).filter(|r| r.sid == sid).ok_or_else(gone)?;
        if r.began > 0.0 || matches!(r.state, "ask" | "done") || (r.up > 0.0 && r.over.is_none() && time() - r.up > BEGIN) {
            return Ok(());
        }
        if r.over.is_some() {
            // 有人结束了它：不换账号再起
            return if r.code == "ended" { Ok(()) } else { Err(later(if r.code.is_empty() { "start" } else { &r.code }, r.text)) };
        }
        if waited > look {
            look = waited + 5.0;
            if !record::hosted(sid) && record::read(run).is_some_and(|r| r.over.is_none()) {
                return Err(gone());
            }
            if waited > START_WAIT {
                return Ok(());
            }
        }
    }
}

/// `x.y.z` 的版本（`--version` 的输出里头一个这样的词）
fn version_word(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_digit()))
        .find(|w| {
            let parts: Vec<&str> = w.split('.').collect();
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(str::to_string)
}

/// 起会话用的 claude 认不认 StopFailure：照 bash 的 `find_bins` 找 claude（PATH 里的，没有时 ~/.local/bin/claude），问它的版本
fn claude_knows_stop_failure(env: &[(String, String)]) -> bool {
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let mut bins: Vec<String> = get("PATH").split(':').filter(|d| !d.is_empty()).map(|d| path::join(d, "claude")).collect();
    bins.push(path::join_all(&[&get("HOME"), ".local", "bin", "claude"]));
    let executable = |p: &str| {
        let Ok(c) = std::ffi::CString::new(p) else { return false };
        // SAFETY: c 是以 0 结尾的路径，access 只是问一下
        std::fs::metadata(p).is_ok_and(|m| m.is_file()) && unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0
    };
    let Some(bin) = bins.into_iter().find(|b| executable(b)) else { return false };
    let done = crate::py::proc::Cmd::new([bin.as_str(), "--version"])
        .env(env.to_vec())
        .stdin(crate::py::proc::In::Null)
        .capture()
        .timeout(20.0)
        .run();
    let Some(v) = done.ok().filter(|d| d.rc == 0).and_then(|d| version_word(&String::from_utf8_lossy(&d.stdout))) else {
        return false;
    };
    matches!((crate::cmd::gui::ver_key(&v), crate::cmd::gui::ver_key(STOP_FAILURE_SINCE)), (Some(a), Some(b)) if a >= b)
}

/// 起一个会话要的：怎么起、这一次的会话编号（工具自己定的是空的）、任务的名字
struct Ready {
    plan: Plan,
    session: String,
    name: String,
}

/// 用一个账号起以前看的：起都不用起的是 Err
fn ready(tpl: &Template, c: &Cand, run: &str, dir: &str) -> Result<Ready, Miss> {
    let tool = tpl.tool();
    let Some(r) = record::read(run) else { return Err(no("gone", "这一次的记录没有了")) };
    let Some(pick) = template::picks(tool).into_iter().find(|p: &Pick| p.key == c.key) else {
        return Err(later("no_account", "这个账号刚从账号表里去掉"));
    };
    let (args, session) = args_of(tpl, pick.api, dir, &r.prompt, &rules(&r.repo, &r.branch));
    let plan = Plan { pick, dir: dir.to_string(), args, past: None };
    // 账号风控：要人确认的没有人能答，当成不行
    if let Some(look) = RiskLook::of(&plan) {
        match look.decide(&[]) {
            PreflightDecision::Allow { .. } => {}
            PreflightDecision::HardBlock { code, text, .. } | PreflightDecision::Ask { code, text, .. } => {
                return Err(later(code, text))
            }
        }
    }
    if !session_room(tool.name, &c.key) {
        return Err(later("limit", "这台机器经服务器中转的会话已经到上限"));
    }
    Ok(Ready { plan, session, name: r.name })
}

/// 用一个账号起。run 是运行的编号
fn with(c: &Cand, run: &str, r: Ready) -> Result<(), Miss> {
    let Ready { plan, session, name } = r;
    let tool = plan.pick.tool;
    wait_rate(tool, &c.key);
    let (sid, files) = (new_sid(), record::files_of(run));
    kid::fresh_files(&files).map_err(|e| no("error", e))?;
    let _ = std::fs::remove_file(format!("{files}.err")); // stderr 在会话的终端里
    let wrote = record::change(run, |r| {
        (r.state, r.seq, r.up, r.began, r.over) = ("starting", 0, 0.0, 0.0, None);
        (r.code, r.text, r.who) = (String::new(), String::new(), String::new());
        (r.sid, r.session) = (sid.clone(), session);
        (r.key, r.account, r.plan, r.why) = (c.key.clone(), c.name.clone(), c.plan.clone(), c.why.clone());
        true
    });
    if !wrote {
        return Err(no("error", "写不了定时任务的记录"));
    }
    let failures = tool.kind == Kind::Claude && claude_knows_stop_failure(&keep_env());
    let mark = if failures { format!("{run}:sf") } else { run.to_string() };
    let mut extra = vec![(SCHEDULED.into(), mark), ("CCA_EVENTS".into(), format!("{files}.ev"))];
    extra.extend(JOB_KEEP.iter().filter_map(|k| Some((k.to_string(), getenv(k)?))));
    let how =
        Start { size: SIZE, review: false, args: None, grants: Vec::new(), job: Some(Job { run: run.to_string(), name }), extra };
    match spawn_session(&plan, sid.clone(), how) {
        Ok(_) => watch(run, &sid),
        // 起来过、马上又没了的（一下就做完了，或者有人结束了它）：照记录说
        Err("spawn") if record::read(run).is_some_and(|r| r.sid == sid && (r.up > 0.0 || r.over.is_some())) => watch(run, &sid),
        Err("account_busy") => Err(later("limit", "这个账号开着的会话已经到上限")),
        Err("rate") => Err(later("limit", "短时间内启动的会话太多")),
        Err(_) => Err(later("spawn", "会话没起来")),
    }
}

/// 先用哪个账号：指定的，或者自动挑的头一个（auto）；用不了的说为什么
fn first(t: &Task, tpl: &Template, auto: &mut Auto) -> Result<Cand, Miss> {
    let broken = |e: crate::py::Fail| {
        let text = e.to_string();
        e.swallowed();
        later("error", if text.is_empty() { "没能读账号的额度".into() } else { text })
    };
    if t.account.is_empty() {
        if let Some(c) = auto.next().map_err(broken)? {
            return Ok(c);
        }
        let n = pick::nobody(&auto.all().map_err(broken)?, |_| true);
        return Err(Miss { code: n.code.into(), text: n.text, who: n.who, later: n.code != "no_account" });
    }
    match pick::fixed(tpl, &t.account).map_err(broken)? {
        None => Err(no("no_account", "指定的账号没有了：换一个，或者改成自动挑")),
        Some(Cand { no: Some((code, text)), name, key, .. }) => {
            let text = format!("「{name}」{text}");
            Err(Miss { code: code.into(), text, who: key, later: !matches!(code, "login" | "dropped") })
        }
        Some(c) => Ok(c),
    }
}

/// 这一次要不要做、交给会话的话。做的是新提交的事、没有新提交的不做；「现在跑一次」的就把上一轮的再看一遍，还是没有才算
fn line_of(t: &Task, at: Option<&Stand>, manual: bool, now: f64) -> Result<String, Miss> {
    let round = now - t.when.gap();
    let last = if t.last > 0.0 { t.last } else { round };
    if !t.wants_commits() {
        return Ok(task::expand(&t.prompt, last, ""));
    }
    let Some(at) = at else { return Err(no("no_repo", task::NO_COMMITS)) };
    let mut new = branch::since(&at.repo, &at.head, &t.head, last);
    if manual && matches!(new, Some((_, 0))) {
        new = branch::since(&at.repo, &at.head, "", round);
    }
    match new {
        Some((_, 0)) => Err(no("nothing_new", "没有新提交，不用跑")),
        Some((range, _)) => Ok(task::expand(&t.prompt, last, &range)),
        None => Err(later("error", "没能读仓库的提交")),
    }
}

/// 起这一次。manual：「现在跑一次」。返回 Ok：工具开始做了
fn attempt(t: &Task, run: &str, manual: bool, now: f64) -> Result<(), Miss> {
    let tpl = t.template();
    if let Some((code, text)) = problem(t, tpl.as_ref()) {
        return Err(no(code, text));
    }
    let Some(tpl) = tpl else { return Err(no("no_template", "它的会话模板没有了")) };
    let mut dir = place(t, &tpl);
    match args_problems(tpl.tool(), &tpl.args, &dir) {
        Ok(p) if p.is_empty() => {}
        Ok(_) => return Err(no("bad_args", format!("模板「{}」的参数现在用不了（cca remote template 看）", tpl.name))),
        Err(e) => {
            e.swallowed();
            return Err(later("error", "没能检查模板的参数"));
        }
    }
    if let Some(text) = lost(t, &tpl) {
        return Err(no("ignored", text));
    }
    let at = branch::stand(&dir);
    let line = line_of(t, at.as_ref(), manual, now)?;
    let left = if t.branch && !manual { branch::left(&t.id) } else { Vec::new() };
    if let Some(r) = left.first().filter(|_| left.len() >= branch::LEFT_MAX) {
        let text = format!("前 {} 次的改动还没处理（最近的是 {}）：先合并或者不要了，再接着跑", left.len(), r.branch);
        return Err(no("pending", text));
    }
    let mut auto = Auto::new(&tpl, &t.tried);
    let mut next = Some(first(t, &tpl, &mut auto)?);
    let what = if t.preset.is_empty() { &t.id } else { &t.preset };
    let plan = || branch::plan(run, what, &dir, at.as_ref(), now).map_err(|e| no("no_repo", e));
    let spot = if t.branch { Some(plan()?) } else { None };
    if let Some(p) = &spot {
        dir.clone_from(&p.dir);
    }
    // 先记下在哪再开：开到一半断了电的，下一次收拾得到（branch.rs 的 sweep）
    let wrote = record::change(run, |r| {
        (r.tool, r.dir, r.prompt) = (tpl.tool.clone(), dir.clone(), line);
        r.base = at.map(|at| at.head).unwrap_or_default();
        if let Some(p) = &spot {
            (r.repo, r.branch, r.base, r.onto) = (p.repo.clone(), p.branch.clone(), p.base.clone(), p.onto.clone());
        }
        true
    });
    if !wrote {
        return Err(no("error", "写不了定时任务的记录"));
    }
    if let Some(p) = &spot {
        branch::make(p, run).map_err(|e| later("error", e))?;
        if let Some(why) = branch::uneven(p, run) {
            branch::undo(p, run);
            return Err(no("uneven", format!("{why}：先在仓库里把它们理好、提交，或者{OFF}")));
        }
    }
    let (mut miss, mut tried, mut starts) = (later("error", "没有能用的账号"), 0, 0);
    while let Some(c) = next.take() {
        let went = ready(&tpl, &c, run, &dir).and_then(|r| {
            starts += 1;
            with(&c, run, r)
        });
        let Err(m) = went else {
            task::change(&t.id, |t| t.tried.clear());
            return Ok(());
        };
        task::change(&t.id, |t| t.failed_with(&c.id));
        tried += 1;
        let many = if tried > 1 { format!("试了 {tried} 个账号都没启动好，最后是") } else { String::new() };
        if m.later && starts < TRIES && t.account.is_empty() {
            next = auto.next().unwrap_or_else(|e| {
                e.swallowed();
                None
            });
        }
        miss = Miss { text: format!("{many}「{}」：{}", c.name, m.text), who: c.key, ..m };
    }
    if let Some(p) = &spot {
        branch::undo(p, run);
    }
    Err(miss)
}

/// 没开始的说一声：这台 Mac 上弹，配对的手机推一条（手机看不到那个账号的，不说是哪个）
fn tell(run: &str, t: &Task, miss: &Miss) {
    let note = |text: &str| Note::new("定时任务没开始", t.name.as_str(), hook::gist(&text.replace('\n', " ")));
    if popup::on() {
        popup::show_wait(&note(&miss.text), 3.0);
    }
    let tool = t.template().map(|x| x.tool).unwrap_or_default();
    let sent = status::note_phones(run, |hub, p| note(&Phone::new(hub, p, false).said(&tool, &miss.code, &miss.text, &miss.who)));
    if let Err(e) = sent {
        e.swallowed();
    }
}

/// 要起的是哪一次
pub struct Which {
    /// 到点的那一次；None 是「现在跑一次」
    pub due: Option<f64>,
    /// 再试的：试到什么时候为止
    pub until: Option<f64>,
    /// 运行的编号（「现在跑一次」的先定好，好看着它）
    pub run: Option<String>,
}

/// `remote-schedule start`：起一次。没起成的记进记录、排上再试，不报错
pub fn start(id: &str, which: &Which) -> R<()> {
    task::ensure_dir()?;
    let Some(mut t) = task::load().into_iter().find(|t| t.id == id) else { return Ok(()) };
    let lock = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(task::start_lock(id))?;
    let now = time();
    let mut run = Run::new(&t, which.due, now);
    if let Some(x) = which.run.as_ref().filter(|x| record::id_ok(x)) {
        run.id.clone_from(x);
    }
    // 列表也会试一下这把锁（一下就放开）：多试几次，别撞上它就以为正在起
    let mine = (0..10).any(|i| {
        if i > 0 {
            sleep(0.05);
        }
        flock(&lock, libc::LOCK_EX | libc::LOCK_NB)
    });
    if mine {
        record::tidy(id);
    }
    let live = record::load(Some(id)).into_iter().find(|r| r.live() && matches!(r.state, "starting" | "working" | "ask"));
    record::add(&run);
    if !mine || live.is_some() {
        let text = match live.as_ref().map(|r| r.state) {
            Some("working") => "上一次还在做",
            Some("ask") => "上一次停下来在等你",
            _ => "上一次正在启动",
        };
        record::skip(&run.id, "busy", text, "");
        return Ok(());
    }
    branch::sweep(id);
    if let Some((at, head)) = record::last_done(id).filter(|(at, _)| *at > t.last) {
        (t.last, t.head) = (at, head.clone());
        task::change(id, |t| (t.last, t.head) = (at, head));
    }
    let Err(miss) = attempt(&t, &run.id, which.due.is_none(), now) else {
        // 手动跑的开始了：等着再试的那一次说的是同一件事，不用再跑一遍
        if which.due.is_none() {
            task::change(id, |t| t.retry = None);
        }
        return Ok(());
    };
    let (again, until) = (time() + AGAIN, which.until.unwrap_or(now + AGAIN_FOR));
    if let Some(due) = which.due.filter(|_| miss.later && again <= until) {
        let put = task::change(id, |t| {
            // 等的时候关掉了的、又到了下一次的，不再试这一次
            let ok = t.on && t.done <= due;
            if ok {
                let (code, text, who) = (miss.code.clone(), miss.text.clone(), miss.who.clone());
                t.retry = Some(Retry { due, at: again, until, code, text, who });
            }
            ok
        });
        if put == Some(true) {
            record::remove(&run.id);
            return Ok(());
        }
    }
    let again = record::skip(&run.id, &miss.code, &miss.text, &miss.who);
    // 到点了、没有要做的不说；要你来处理才好得了的（模板没了、攒着没处理的改动），接连几次只说头一次
    let known = miss.code == "nothing_new" || (again && !miss.later);
    if which.due.is_none() || !known {
        tell(&run.id, &t, &miss);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tpl(tool: &str, args: &[&str]) -> Template {
        Template {
            id: "00000001".into(),
            name: "模板".into(),
            tool: tool.into(),
            dir: "/".into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            at: 0.0,
            model: None,
            effort: None,
            fast: None,
        }
    }

    #[test]
    fn what_the_tool_gets() {
        let args_of = |t: &Template, line: &str| args_of(t, false, "/", line, RULES);
        let (args, session) = args_of(&tpl("claude", &["--permission-mode", "acceptEdits"]), "/simplify\n说清楚");
        assert_eq!(session.len(), 36);
        let says = "--append-system-prompt";
        assert_eq!(
            args,
            ["--session-id", &session, says, RULES, "--permission-mode", "acceptEdits", "--", "/simplify\n说清楚"],
            "命令后面不能接别的字"
        );
        // 模板自己说了接着哪个会话的：不另给编号
        for own in [&["--continue"][..], &["--resume=x"], &["-r", "x"], &["--session-id", "x"]] {
            let (args, session) = args_of(&tpl("claude", own), "x");
            assert!(session.is_empty() && !args[..args.len() - own.len() - 2].iter().any(|a| a == "--session-id"), "{args:?}");
        }
        // 模板自己加了系统提示词的：接在它后面，不写两次；写成文件的接在话的后面（开头是命令的不接）
        let last = |own: &[&str], line: &str| args_of(&tpl("claude", own), line).0[2..].to_vec();
        assert_eq!(last(&[says, "说英文"], "x"), [says, &format!("说英文\n\n{RULES}"), "--", "x"]);
        assert_eq!(last(&["--append-system-prompt=说英文"], "x"), [&format!("{says}=说英文\n\n{RULES}"), "--", "x"]);
        assert_eq!(
            last(&["--append-system-prompt-file", "/f"], "x"),
            ["--append-system-prompt-file", "/f", "--", &format!("x\n\n（{RULES}）")]
        );
        assert_eq!(last(&["--append-system-prompt-file", "/f"], "/x")[2..], ["--", "/x"]);
        let (args, session) = args_of(&tpl("codex", &[]), "x");
        assert_eq!(
            (args.as_slice(), session.as_str()),
            (&["-c", "projects={\"/\"={trust_level=\"trusted\"}}", "--", &format!("x\n\n（{RULES}）")].map(String::from)[..], "")
        );
        let (args, _) = args_of(&tpl("agy", &["--mode", "accept-edits"]), "a\nb");
        assert_eq!(args, ["--mode", "accept-edits", &format!("--prompt-interactive=a\nb\n\n（{RULES}）")]);
        assert!(!RULES.contains('\n') && !RULES.contains("  "), "续行的缩进没有混进去");
        assert_eq!(rules("/w", ""), RULES);
        let apart = rules("/w", "cca-schedule/x");
        assert!(apart.contains("从 /w 单独检出来的一份，在分支 cca-schedule/x 上") && !apart.contains('\n'));
    }

    #[test]
    fn versions_are_read() {
        assert_eq!(version_word("2.1.339 (Claude Code)").as_deref(), Some("2.1.339"));
        assert_eq!(version_word("claude v2.1.100\n").as_deref(), Some("2.1.100"));
        assert_eq!(version_word("nothing"), None);
    }

    #[test]
    fn what_keeps_a_task_from_running() {
        let mut t = task::tests::task(&[180]);
        let code = |t: &Task, tpl: Option<&Template>| problem(t, tpl).map_or("", |(c, _)| c);
        assert_eq!(code(&t, None), "no_template");
        assert_eq!(code(&t, Some(&tpl("claude", &["说一句"]))), "no_line");
        let mut nowhere = tpl("claude", &[]);
        nowhere.dir = String::new();
        t.dir = String::new();
        assert_eq!(code(&t, Some(&nowhere)), "need_dir");
        t.dir = "/没有这个文件夹".into();
        assert_eq!(code(&t, Some(&nowhere)), "no_dir");
        t.dir = "/".into();
        t.by = "手机".into();
        assert_eq!(code(&t, Some(&nowhere)), "bad_dir", "手机上建的只能在授权目录里");
    }
}
