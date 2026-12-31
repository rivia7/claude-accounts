//! `codex resume`、`codex fork` 不带编号（或者带 --last）时，让所有账号的会话都选得到：`py codex-resume`，bash 的 codex_resume 启动
//! Codex 以前问它。
//!
//! Codex 0.168 起在新会话里记下是哪个 ChatGPT 账号建的，列表和 --last 只给当前登录的账号看自己的（app-server 的
//! `currentAccountOnly`，写死在终端界面里；--all 只放开目录）。会话文件是各账号共用的，按编号都打得开，所以：
//! - 有哪些会话、Codex 自己的列表里看得到哪些，都问它的 app-server（`thread/list` 带和不带 `currentAccountOnly` 各一次），不自己猜；
//! - 看得到的照旧 `resume 编号`；别的账号的 `fork 编号`，在这个账号名下分叉一份，原来的会话不动；
//! - 接口不是同一种的（第三方 API 账号和 ChatGPT 账号之间）也只能 fork：resume 时 Codex 不让换接口，或者说没有那个接口；
//! - 没有别的账号的会话时什么都不改，用 Codex 自己的列表（能搜索、有预览）。
//!
//! 会话里的 `/resume` 也按账号筛，这里管不到；`codex exec resume --last` 有意不改。见 docs/dev/accounts.md「Codex 的跨账号续接」。

use super::codex::{codex_claims, codex_probe, Rpc};
use super::cost::Unzst;
use super::gui::ver_key;
use super::settings::CODEX_VALUES;
use crate::core::base::{sh, sh_array, HOME, RO};
use crate::core::model::{adir, is_api, name_of, table_load};
use crate::core::tool::{t, Kind, CODEX_PROVIDER};
use crate::dict;
use crate::py::fs::read_text;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::proc::env_or_empty;
use crate::py::time::time;
use crate::py::{json, path, text, uni, Fail, R};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};

/// 列表按账号筛会话的最早的版本（更早的什么都不改）
const SCOPED_SINCE: &str = "0.168.0";
/// 列最近的几个（thread/list 一页最多这么多）
const MAX: usize = 100;
/// 最多等 app-server 几秒：平时两次一共 0.2 秒
const WAIT: f64 = 10.0;
/// 会话文件的第一行最多读这么长（里面有整份系统提示，实测 8–36 KB）
const META_MAX: u64 = 1 << 20;
/// 带着它们时会话不在这台机器的这个目录里找，原样交给 Codex
const ELSEWHERE: &[&str] = &["--remote", "--remote-auth-token-env", "--cloud", "--env", "--worktree"];

/// 用户参数里的 resume / fork：没写是哪个会话（要列出来选），或者带着 --last
#[derive(Clone, Debug, Default, PartialEq)]
struct Want {
    /// 子命令是第几个参数
    at: usize,
    fork: bool,
    last: bool,
    /// --all：不管目录
    all: bool,
    /// --include-non-interactive：exec 这些的也列
    batch: bool,
    /// -C / --cd 给的目录
    dir: Option<String>,
    /// 只管列表的那几个开关是第几个参数：写了编号以后用不着，去掉
    drop: Vec<usize>,
}

/// 明写了是哪个会话的、不是 resume / fork 的、看帮助的都是 None（原样交给 Codex）。认的写法和 Codex 一样：--last 后面可以跟一句
/// 开场白，再多一个它自己会报错
fn wanted(args: &[String]) -> Option<Want> {
    let mut w: Option<Want> = None;
    let mut dir = None;
    let (mut i, mut words) = (0, 0);
    while let Some(a) = args.get(i).map(String::as_str) {
        let name = a.split('=').next().unwrap_or(a);
        if matches!(a, "--version" | "-V" | "--help" | "-h") || ELSEWHERE.contains(&name) {
            return None;
        }
        if a == "--" {
            w.as_ref()?;
            words += args.len() - i - 1;
            break;
        }
        if CODEX_VALUES.contains(&a) {
            if matches!(a, "-C" | "--cd") {
                dir = args.get(i + 1).cloned();
            }
            i += 2;
            continue;
        }
        if let Some(d) = a.strip_prefix("--cd=").or_else(|| a.strip_prefix("-C").map(|d| d.strip_prefix('=').unwrap_or(d))) {
            dir = Some(d.to_string());
        } else if a.starts_with('-') && a.len() > 1 {
            if let Some(w) = w.as_mut() {
                match a {
                    "--last" => w.last = true,
                    "--all" => w.all = true,
                    "--include-non-interactive" => w.batch = true,
                    _ => {
                        i += 1;
                        continue;
                    }
                }
                w.drop.push(i);
            }
        } else if w.is_some() {
            words += 1;
        } else if matches!(a, "resume" | "fork") {
            w = Some(Want { at: i, fork: a == "fork", ..Want::default() });
        } else {
            return None;
        }
        i += 1;
    }
    let mut w = w?;
    w.dir = dir;
    (words <= usize::from(w.last)).then_some(w)
}

/// 这个版本的 Codex 按账号筛会话。版本认不出时当它筛：多问一次，没有别的账号的会话照样什么都不改
fn scoped(version: &str) -> bool {
    ver_key(version).is_none_or(|v| Some(v) >= ver_key(SCOPED_SINCE))
}

impl Want {
    /// 子命令前面的参数、后面的参数（去掉了只管列表的开关）。会话的编号接在子命令后面，开场白还在它后面
    fn around(&self, args: &[String]) -> (Vec<String>, Vec<String>) {
        let tail = args.iter().enumerate().skip(self.at + 1).filter(|(i, _)| !self.drop.contains(i));
        (args[..self.at].to_vec(), tail.map(|(_, a)| a.clone()).collect())
    }

    /// 会话要是在哪个目录里开的：Codex 记的是真实路径，-C 的路径里有链接时记的是原来的写法，两种都算
    fn dirs(&self, here: &str) -> Vec<String> {
        let dir = path::abspath(&path::join(here, self.dir.as_deref().unwrap_or("")));
        let real = path::realpath(&dir);
        if real == dir {
            vec![dir]
        } else {
            vec![dir, real]
        }
    }
}

/// thread/list 里的一个会话
#[derive(Clone, Debug, Default, PartialEq)]
struct Thread {
    id: String,
    title: String,
    /// 上次有动静的时间
    at: f64,
    cwd: String,
    provider: String,
    /// 会话文件
    path: String,
}

impl Thread {
    fn of(d: &Dict) -> Option<Thread> {
        let get = |k: &str| d.str(k).map(|s| s.to_string()).unwrap_or_default();
        // 名字是 Codex 起的、/rename 改的；还没有时用头一句话。并成一行，控制字符去掉（头一句话是用户贴的，什么都可能有）
        let line = |k: &str| -> String {
            let s = get(k);
            let s = text::split_ws(text::head(&s, 1000)).join(" ");
            s.chars().filter(|c| !c.is_control()).collect()
        };
        let title = ["name", "preview"].into_iter().map(line).find(|s| !s.is_empty());
        Some(Thread {
            id: Some(get("id")).filter(|i| !i.is_empty())?,
            title: title.unwrap_or_else(|| "（没有内容）".into()),
            at: d.get("updatedAt").and_then(|x| x.as_num()).unwrap_or(0.0),
            cwd: get("cwd"),
            provider: get("modelProvider"),
            path: get("path"),
        })
    }
}

/// 查到的：所有账号的会话（新的在前）、Codex 自己的列表里看得到的那些的编号、还有没有更早的
#[derive(Default)]
struct Found {
    all: Vec<Thread>,
    mine: HashSet<String>,
    more: bool,
}

/// 列一页。mine：只要当前登录的账号看得到的（Codex 自己的列表就是这样列的）
fn page(r: &mut Rpc, w: &Want, dirs: &[String], mine: bool, end: f64) -> R<(Vec<Thread>, bool, V)> {
    let kinds: &[&str] = if w.batch { &["cli", "vscode", "exec", "appServer"] } else { &["cli", "vscode"] };
    let p = dict! {
        "limit" => MAX as i64, "sortKey" => "updated_at", "archived" => false, "modelProviders" => List::new(),
        "sourceKinds" => str_list(kinds),
    };
    if !w.all {
        p.set("cwd", str_list(dirs));
    }
    if mine {
        p.set("currentAccountOnly", true);
    }
    let (res, err) = r.call("thread/list", Some(V::Dict(p)), end)?;
    let res = res.as_dict().unwrap_or_default();
    let rows = res.list("data").map(|l| l.items()).unwrap_or_default();
    let rows = rows.iter().filter_map(|d| Thread::of(&d.as_dict()?)).collect();
    Ok((rows, res.truthy("nextCursor"), err))
}

/// 在账号的环境里起 codex app-server 查。查不成是 Err(原因)
fn ask(bin_: &str, w: &Want, dirs: &[String]) -> R<Result<Found, String>> {
    let end = time() + WAIT;
    let mut r = match Rpc::new(bin_) {
        Ok(r) => r,
        Err(e) if e.is_os() || e.is("OSError") => return Ok(Err(e.to_string())),
        Err(e) => return Err(e),
    };
    let mut found = Found::default();
    let mut err = r.start(end)?;
    if !err.truthy() {
        (found.all, found.more, err) = page(&mut r, w, dirs, false, end)?;
    }
    if !err.truthy() && !found.all.is_empty() {
        let mine;
        (mine, _, err) = page(&mut r, w, dirs, true, end)?;
        found.mine = mine.into_iter().map(|t| t.id).collect();
    }
    let why = err.truthy().then(|| match r.failure(&err) {
        ("timeout", _) => format!("等了 {WAIT:.0} 秒没有回答"),
        (_, msg) if msg.is_empty() => "codex app-server 没有回答".to_string(),
        (_, msg) => text::fit(&msg, 80, false),
    });
    r.close(err.truthy());
    Ok(why.map_or(Ok(found), Err))
}

/// 账号表里的账号，认会话是谁的用
#[derive(Debug, Default)]
struct Who {
    /// ChatGPT 账号：名字、登录的用户 id 和工作空间 id（和 Codex 记在会话里的是同一对）
    people: Vec<(String, String, String)>,
    /// 第三方 API 账号：名字、在它下面运行过的会话（账号目录的 sessions.jsonl，一轮做完了记一条：cost.rs 的 codex_mark）
    apis: Vec<(String, HashSet<String>)>,
}

/// 会话文件的第一行（session_meta）；读不了是 None。很久没动的会话 Codex 会压成 .jsonl.zst
fn meta(p: &str) -> Option<Dict> {
    let packed = format!("{p}.zst");
    let p = if !path::isfile(p) && path::isfile(&packed) { packed.as_str() } else { p };
    let file = BufReader::new(std::fs::File::open(p).ok()?);
    let mut line = Vec::new();
    if p.ends_with(".zst") {
        BufReader::new(Unzst::new(file)).take(META_MAX).read_until(b'\n', &mut line).ok()?;
    } else {
        file.take(META_MAX).read_until(b'\n', &mut line).ok()?;
    }
    let d = json::loads_file_bytes(&line).ok()?.as_dict()?;
    d.dict("payload").filter(|_| d.str("type").as_deref() == Some("session_meta"))
}

/// 会话文件里记的是谁建的：(用户 id, 工作空间 id)。以前的会话没记、读不了都是 None
fn creator(p: &str) -> Option<(String, String)> {
    let m = meta(p)?;
    let get = |k: &str| m.str(k).map(|s| s.to_string()).unwrap_or_default();
    let who = (get("creator_user_id"), get("creator_account_id"));
    (!who.0.is_empty() || !who.1.is_empty()).then_some(who)
}

/// 会话文件 p 在账号 key（当前工具的账号表里的）名下只能 fork：别的账号建的，或者接口不是同一种的（见开头）。没记是谁建的、这个账号
/// 还没登录（不知道它是谁）时当自己的：照会话 id 都打得开
pub(super) fn foreign(p: &str, key: &str) -> bool {
    let api = t().tab().and_then(|table| table.get(key)).is_some_and(|v| is_api(&v));
    let provider = meta(p).and_then(|m| m.str("model_provider").map(|s| s.to_string())).unwrap_or_default();
    if (provider == CODEX_PROVIDER) != api {
        return true;
    }
    let me = codex_claims(key, None);
    let get = |k: &str| me.str(k).map(|s| s.to_string()).unwrap_or_default();
    !api && creator(p).is_some_and(|who| someone_else(&who, &(get("user"), get("account"))))
}

/// 会话里记的（用户 id、工作空间 id）是不是别人：两边都有的那几样里有一样不同
fn someone_else(who: &(String, String), me: &(String, String)) -> bool {
    let differ = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && a != b;
    differ(&who.0, &me.0) || differ(&who.1, &me.1)
}

impl Who {
    fn load(table: &Dict) -> Who {
        let mut w = Who::default();
        for (key, v) in table.items() {
            if is_api(&v) {
                let log = read_text(&path::join(&adir(&key), "sessions.jsonl")).unwrap_or_default();
                let ran = log.lines().filter_map(|l| {
                    let d = json::loads(l).ok()?.as_dict()?;
                    d.str("sid").filter(|_| d.str("source").as_deref() == Some("codex")).map(|s| s.to_string())
                });
                w.apis.push((name_of(&key), ran.collect()));
            } else {
                let c = codex_claims(&key, None);
                let get = |k: &str| c.str(k).map(|s| s.to_string()).unwrap_or_default();
                w.people.push((name_of(&key), get("user"), get("account")));
            }
        }
        w
    }

    /// 一个会话是哪个账号的，给人看的说法；不知道的是空的
    fn of(&self, th: &Thread) -> String {
        if th.provider == CODEX_PROVIDER {
            // 会话里只记了是第三方 API 账号的，没记是哪一个
            return match (self.apis.iter().find(|(_, ran)| ran.contains(&th.id)), self.apis.as_slice()) {
                (Some((name, _)), _) | (None, [(name, _)]) => name.clone(),
                _ => "第三方 API 账号".into(),
            };
        }
        let Some((user, space)) = creator(&th.path) else { return String::new() };
        if let Some((name, ..)) = self.people.iter().find(|(_, u, s)| *u == user && *s == space) {
            return name.clone();
        }
        match self.people.iter().find(|(_, u, _)| !user.is_empty() && *u == user) {
            Some((name, ..)) => format!("{name}（别的工作空间）"),
            None => "不在账号表里的账号".into(),
        }
    }
}

/// 列表里的一个会话
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    th: Thread,
    who: String,
    /// 交给 Codex 的是 fork（不是 resume）
    fork: bool,
    /// Codex 自己的列表里选不到，或者选了也接不上
    foreign: bool,
}

/// api：当前账号是第三方 API 账号。它的会话记着的接口是 CODEX_PROVIDER，ChatGPT 账号没有这个接口；反过来别的会话的接口它也换不了
fn choices(w: &Want, f: &Found, api: bool, who: impl Fn(&Thread) -> String) -> Vec<Choice> {
    let foreign = |t: &Thread| !f.mine.contains(&t.id) || (t.provider == CODEX_PROVIDER) != api;
    f.all.iter().map(|t| Choice { who: who(t), fork: w.fork || foreign(t), foreign: foreign(t), th: t.clone() }).collect()
}

/// 名字后面接「的」：英文结尾的隔一个空格
fn whose(who: &str) -> String {
    match who.chars().last() {
        None => String::new(),
        Some(c) if c.is_ascii() => format!(" {who} 的"),
        Some(_) => format!("{who}的"),
    }
}

/// 选中的是别的账号的：说一句
fn said(c: &Choice, me: &str, last: bool) -> String {
    let (head, sep) = if last { ("最近的一个是", "，") } else { ("", "") };
    let what = format!("{head}{}「{}」", whose(&c.who), text::fit(&c.th.title, 40, false));
    format!("跨账号续接：{}{sep}分叉一份到 {me}，原来的不动", text::strip(&what))
}

/// 多久以前：一小时内按分钟，两天内按小时，再早按天
pub(super) fn ago(secs: f64) -> String {
    match secs.max(0.0) as i64 {
        0..=59 => "刚刚".into(),
        s @ 60..=3599 => format!("{} 分钟前", s / 60),
        s @ 3600..=172_799 => format!("{} 小时前", s / 3600),
        s => format!("{} 天前", s / 86400),
    }
}

/// 目录太长时留后面那一截（项目的名字在后面），最多 w 格
pub(super) fn path_tail(d: String, w: usize) -> String {
    if uni::width(&d) <= w {
        return d;
    }
    let mut cut: Vec<char> = d.chars().collect();
    while uni::width(&cut.iter().collect::<String>()) > w - 1 {
        cut.remove(0);
    }
    format!("…{}", cut.into_iter().collect::<String>())
}

/// 让用户选的列表的各行：前面几栏各照最宽的对齐（都是空的那一栏不要），后面接名字。整行绝不超过 cols（菜单重画时一项算一行，折了行就画乱）
pub(super) fn lines(cells: &[Vec<String>], titles: &[&str], cols: usize) -> Vec<String> {
    let columns = cells.first().map_or(0, |v| v.len());
    let widths: Vec<usize> = (0..columns).map(|i| cells.iter().map(|v| uni::width(&v[i])).max().unwrap_or(0)).collect();
    let line = |v: &Vec<String>, title: &str| {
        let mut line = String::new();
        for (cell, w) in v.iter().zip(&widths).filter(|(_, w)| **w > 0) {
            line.push_str(&text::fit(cell, *w, true));
            line.push_str("  ");
        }
        text::fit(&(line + title), cols, false)
    };
    cells.iter().zip(titles).map(|(v, title)| line(v, title)).collect()
}

/// 列表的各行：多久以前、哪个账号的、（--all）在哪个目录、名字。cols 是一行能用的宽度：窄的时候（手机上的终端）账号、目录那两栏
/// 跟着变窄
fn rows(cs: &[Choice], cols: usize, now: f64, home: &str, all: bool) -> Vec<String> {
    let tilde = |d: &str| match d.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => d.to_string(),
    };
    let (who_max, dir_max) = ((cols / 4).clamp(8, 24), cols.saturating_sub(40).clamp(8, 30));
    let cells: Vec<Vec<String>> = cs
        .iter()
        .map(|c| {
            let mut v = vec![ago(now - c.th.at), text::fit(&c.who, who_max, false)];
            if all {
                v.push(path_tail(tilde(&c.th.cwd), dir_max));
            }
            v
        })
        .collect();
    lines(&cells, &cs.iter().map(|c| c.th.title.as_str()).collect::<Vec<_>>(), cols)
}

/// `py codex-resume 账号键 [--cols 宽度] [--pick] -- 用户参数…`：给 bash `eval` 的赋值。RESUME_DO 是怎么办：
/// - keep：参数不动（RESUME_WARN：没查成的原因，要说一句）
/// - args：参数换成 USER_ARGS（RESUME_NOTE 说一句）
/// - pick：让用户选。各项的 RESUME_ROWS、RESUME_VERBS、RESUME_IDS、RESUME_NOTES；选中第 i 个时参数是 RESUME_HEAD、RESUME_VERBS[i]、
///   RESUME_IDS[i]、RESUME_TAIL。RESUME_ASK、RESUME_ABOUT 是标题和说明
///
/// --pick：有终端能问（没有时要列出来选的原样交给 Codex）。在账号的环境里跑（bash 的 pyenv）
pub fn cmd_codex_resume(args: &[String]) -> R<()> {
    let split = args.iter().position(|a| a == "--");
    let Some((split, key)) = split.zip(args.first()).filter(|(s, _)| *s > 0) else {
        return Err(Fail::Die("TypeError: cmd_codex_resume 的参数要写成 <账号> [--cols 宽度] [--pick] -- <用户参数…>".into()));
    };
    let (opts, user) = (&args[1..split], &args[split + 1..]);
    let cols = opts.iter().position(|a| a == "--cols").and_then(|i| opts.get(i + 1)?.parse().ok()).unwrap_or(80);
    let keep = |warn: &str| sh(&[("RESUME_DO", "keep"), ("RESUME_WARN", warn)]);
    let bin_ = env_or_empty("CCA_BIN");
    let Some(w) = wanted(user).filter(|w| !*RO && t().kind == Kind::Codex && (w.last || opts.iter().any(|a| a == "--pick"))) else {
        keep("");
        return Ok(());
    };
    if !scoped(&codex_probe(&bin_).str("version").unwrap_or_default()) {
        keep("");
        return Ok(());
    }
    let table = table_load(t())?;
    let (me, api) = (name_of(key), table.get(key).is_some_and(|v| is_api(&v)));
    let here = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".into());
    let found = match ask(&bin_, &w, &w.dirs(&here))? {
        Ok(found) => found,
        Err(why) => {
            let then = if w.last { "--last 只在" } else { "下面是 Codex 自带的列表，只有" };
            let then = format!("{then}{}", if w.last { format!("{}会话里找", whose(&me)) } else { whose(&me) });
            keep(&format!("没能查别的账号的会话（{why}）：{then}"));
            return Ok(());
        }
    };
    let who = Who::load(&table);
    let cs = choices(&w, &found, api, |th| who.of(th));
    let verb = |c: &Choice| if c.fork { "fork" } else { "resume" }.to_string();
    let (head, tail) = w.around(user);
    if w.last {
        let Some(c) = cs.first().filter(|c| c.foreign) else {
            keep("");
            return Ok(());
        };
        let mut out = head;
        out.extend([verb(c), c.th.id.clone()]);
        out.extend(tail);
        sh(&[("RESUME_DO", "args"), ("RESUME_NOTE", &said(c, &me, true))]);
        sh_array("USER_ARGS", &out);
        return Ok(());
    }
    if !cs.iter().any(|c| c.foreign) {
        keep("");
        return Ok(());
    }
    let ask = if w.fork { "选择要分叉的会话" } else { "选择要续接的会话" };
    let place = if w.all { "所有目录、所有账号的" } else { "这个目录下所有账号的" };
    let about = if w.fork { "选中的" } else { "别的账号的" };
    let more = if found.more { format!("。只列最近 {} 个，更早的写编号", cs.len()) } else { String::new() };
    sh(&[
        ("RESUME_DO", "pick"),
        ("RESUME_ASK", ask),
        ("RESUME_ABOUT", &format!("{place}；{about}会分叉一份到 {me}，原来的不动{more}")),
    ]);
    sh_array("RESUME_HEAD", &head);
    sh_array("RESUME_TAIL", &tail);
    sh_array("RESUME_VERBS", &cs.iter().map(verb).collect::<Vec<_>>());
    sh_array("RESUME_IDS", &cs.iter().map(|c| c.th.id.clone()).collect::<Vec<_>>());
    let notes: Vec<String> = cs.iter().map(|c| if c.foreign { said(c, &me, false) } else { String::new() }).collect();
    sh_array("RESUME_NOTES", &notes);
    sh_array("RESUME_ROWS", &rows(&cs, cols, time(), &HOME, w.all));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    fn th(id: &str, provider: &str) -> Thread {
        Thread { id: id.into(), title: id.into(), provider: provider.into(), ..Thread::default() }
    }

    /// 选中（或者 --last 找到）id 以后交给 Codex 的参数
    fn picked(args: &[&str], verb: &str, id: &str) -> Vec<String> {
        let args = s(args);
        let (mut out, tail) = wanted(&args).unwrap().around(&args);
        out.extend(s(&[verb, id]));
        out.extend(tail);
        out
    }

    #[test]
    fn only_sessions_left_open_are_asked_about() {
        let want = |a: &[&str]| wanted(&s(a));
        // 没写是哪个会话
        assert_eq!(want(&["resume"]), Some(Want::default()));
        assert_eq!(want(&["fork"]), Some(Want { fork: true, ..Want::default() }));
        let w = want(&["-m", "resume", "--search", "resume", "--all", "--include-non-interactive", "-C", "x"]).unwrap();
        assert_eq!((w.at, w.all, w.batch, w.last, w.dir.as_deref()), (3, true, true, false, Some("x")));
        // --last，后面可以有一句开场白
        assert!(want(&["resume", "--last"]).unwrap().last && want(&["fork", "--last", "接着做"]).unwrap().last);
        assert!(want(&["resume", "--last", "--", "--all 是什么"]).is_some_and(|w| w.last && !w.all));
        // -C 的几种写法，后面的算
        for (a, d) in [(&["-Ca", "resume"][..], "a"), (&["-C=a", "resume"], "a"), (&["-C", "a", "resume", "--cd=b"], "b")] {
            assert_eq!(want(a).unwrap().dir.as_deref(), Some(d), "{a:?}");
        }
        // 写了是哪个会话、别的子命令、开场白、看帮助、不在这台机器的这个目录里找的：都不管
        for a in [
            &[][..],
            &["修一下 resume"],
            &["--", "resume"],
            &["exec", "resume", "--last"],
            &["resume", "0199c0de-0000-7000-8000-000000000001"],
            &["fork", "名字", "接着做"],
            &["resume", "--last", "名字", "接着做"],
            &["resume", "--", "名字"],
            &["resume", "--help"],
            &["--version", "resume"],
            &["resume", "--remote", "ws://x"],
            &["--remote=ws://x", "resume"],
            &["resume", "--worktree"],
        ] {
            assert_eq!(want(a), None, "{a:?}");
        }
    }

    #[test]
    fn the_session_id_follows_the_subcommand() {
        assert_eq!(picked(&["resume"], "fork", "t1"), s(&["fork", "t1"]));
        assert_eq!(
            picked(&["--search", "resume", "--all", "-m", "x"], "resume", "t1"),
            s(&["--search", "resume", "t1", "-m", "x"])
        );
        assert_eq!(picked(&["resume", "--last", "接着做", "-C", "d"], "fork", "t1"), s(&["fork", "t1", "接着做", "-C", "d"]));
        // -- 后面的是开场白，像开关的也不动
        assert_eq!(picked(&["resume", "--last", "--", "--all"], "fork", "t1"), s(&["fork", "t1", "--", "--all"]));
    }

    #[test]
    fn versions_that_filter_by_account() {
        for (v, on) in [("0.167.9", false), ("0.161.0", false), ("0.168.0", true), ("0.178.0", true), ("1.0.0", true), ("", true)] {
            assert_eq!(scoped(v), on, "{v}");
        }
    }

    #[test]
    fn a_linked_directory_is_searched_both_ways() {
        let tmp = crate::py::fs::TempDir::new().unwrap();
        let real = path::realpath(&tmp.path);
        std::fs::create_dir(path::join(&real, "a")).unwrap();
        std::os::unix::fs::symlink(path::join(&real, "a"), path::join(&real, "l")).unwrap();
        let dirs = |d: Option<&str>| Want { dir: d.map(|d| d.to_string()), ..Want::default() }.dirs(&real);
        assert_eq!(dirs(None), std::slice::from_ref(&real));
        assert_eq!(dirs(Some("a/../a")), [path::join(&real, "a")]);
        assert_eq!(dirs(Some("l")), [path::join(&real, "l"), path::join(&real, "a")]);
        assert_eq!(dirs(Some(&path::join(&real, "a"))), [path::join(&real, "a")]);
    }

    #[test]
    fn who_made_a_session() {
        let tmp = crate::py::fs::TempDir::new().unwrap();
        let file = |name: &str, meta: &str| {
            let p = path::join(&tmp.path, name);
            std::fs::write(&p, format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"x\"{meta}}}}}\n{{\"type\":\"x\"}}\n"))
                .unwrap();
            p
        };
        let by = |u: &str, a: &str| format!(",\"creator_user_id\":\"{u}\",\"creator_account_id\":\"{a}\"");
        let who = Who {
            people: vec![("alice".into(), "u1".into(), "a1".into()), ("bob".into(), "u2".into(), "a2".into())],
            apis: vec![("gw".into(), HashSet::from(["k1".to_string()])), ("kimi".into(), HashSet::new())],
        };
        let of = |path: String| who.of(&Thread { path, ..th("t", "openai") });
        assert_eq!(of(file("1.jsonl", &by("u2", "a2"))), "bob");
        assert_eq!(of(file("2.jsonl", &by("u1", "a9"))), "alice（别的工作空间）");
        assert_eq!(of(file("3.jsonl", &by("u9", "a1"))), "不在账号表里的账号"); // 同一个工作空间里的另一个人
        assert_eq!(of(file("4.jsonl", "")), ""); // 以前的会话没记
        assert_eq!(of(path::join(&tmp.path, "none.jsonl")), "");
        // 很久没动的会话压成了 .jsonl.zst，库里记的还是原来的名字：一帧、一块没压过的
        let raw = std::fs::read(file("5.jsonl", &by("u2", "a2"))).unwrap();
        let mut packed = vec![0x28, 0xB5, 0x2F, 0xFD, 0x20, raw.len() as u8];
        packed.extend(&((raw.len() as u32) << 3 | 1).to_le_bytes()[..3]);
        packed.extend(&raw);
        std::fs::write(path::join(&tmp.path, "6.jsonl.zst"), packed).unwrap();
        assert_eq!(of(path::join(&tmp.path, "6.jsonl")), "bob");
        // 第三方 API 账号：照它们各自记下的运行过哪些；没记下、又不止一个时只说是这一种
        assert_eq!(who.of(&th("k1", CODEX_PROVIDER)), "gw");
        assert_eq!(who.of(&th("k2", CODEX_PROVIDER)), "第三方 API 账号");
        let one = Who { apis: vec![("kimi".into(), HashSet::new())], ..Who::default() };
        assert_eq!(one.of(&th("k2", CODEX_PROVIDER)), "kimi");
    }

    #[test]
    fn only_what_codex_cannot_resume_is_forked() {
        let all = vec![th("bob", "openai"), th("me", "openai"), th("gw", CODEX_PROVIDER), th("own", "mine")];
        let found = Found { all, mine: s(&["me", "gw", "own"]).into_iter().collect(), more: false };
        let forks = |w: &Want, api: bool| -> Vec<(String, bool)> {
            choices(w, &found, api, |_| String::new()).into_iter().filter(|c| c.fork).map(|c| (c.th.id, c.foreign)).collect()
        };
        let f = |ids: &[&str]| ids.iter().map(|i| (i.to_string(), true)).collect::<Vec<_>>();
        // ChatGPT 账号：别人建的、第三方 API 账号的；用户自己在 config.toml 里定义的接口照旧 resume
        assert_eq!(forks(&Want::default(), false), f(&["bob", "gw"]));
        // 第三方 API 账号：只有这一种的能 resume
        assert_eq!(forks(&Want::default(), true), f(&["bob", "me", "own"]));
        // codex fork：都是 fork，自己的不算跨账号
        let all = forks(&Want { fork: true, ..Want::default() }, false);
        assert_eq!(all, [("bob".into(), true), ("me".into(), false), ("gw".into(), true), ("own".into(), false)]);
    }

    #[test]
    fn threads_from_the_app_server() {
        let t = Thread::of(&dict! {
            "id" => "t1", "name" => V::None, "preview" => " 修\n一下 \x1b[31m", "updatedAt" => 1766000000, "cwd" => "/w",
            "modelProvider" => "openai", "path" => "/p",
        });
        let t = t.unwrap();
        assert_eq!((t.title.as_str(), t.at, t.cwd.as_str(), t.path.as_str()), ("修 一下 [31m", 1766000000.0, "/w", "/p"));
        assert_eq!(Thread::of(&dict! { "id" => "t1", "name" => "登录页", "preview" => "x" }).unwrap().title, "登录页");
        assert_eq!(Thread::of(&dict! { "id" => "t1", "preview" => "" }).unwrap().title, "（没有内容）");
        assert!(Thread::of(&dict! { "preview" => "x" }).is_none());
    }

    #[test]
    fn rows_line_up_and_fit() {
        let c = |title: &str, who: &str, at: f64, cwd: &str| Choice {
            th: Thread { title: title.into(), at, cwd: cwd.into(), ..Thread::default() },
            who: who.into(),
            fork: false,
            foreign: false,
        };
        let now = 1_000_000.0;
        let cs = [c("修登录页的报错", "bob", now - 200.0, "/h/me/p"), c("Add dark mode", "小号", now - 7300.0, "/w/x")];
        assert_eq!(rows(&cs, 60, now, "/h/me", false), ["3 分钟前  bob   修登录页的报错", "2 小时前  小号  Add dark mode"]);
        assert_eq!(
            rows(&cs, 60, now, "/h/me", true),
            ["3 分钟前  bob   ~/p   修登录页的报错", "2 小时前  小号  /w/x  Add dark mode"]
        );
        // 都不知道是谁的：不留空的一栏
        assert_eq!(rows(&[c("a", "", now, "/w")], 60, now, "", false), ["刚刚  a"]);
        // 一行放得下
        let long = [c(&"长".repeat(200), &"名".repeat(40), now - 86400.0 * 30.0, &format!("/h/me/{}/项目", "深".repeat(60)))];
        for (all, cols) in [(false, 90), (true, 90), (false, 33), (true, 33), (true, 13)] {
            assert!(rows(&long, cols, now, "/h/me", all).iter().all(|r| uni::width(r) <= cols), "{all} {cols}");
        }
        assert!(rows(&long, 33, now, "/h/me", false)[0].ends_with("长…")); // 手机上的终端：账号那一栏让出地方，名字还看得到
        assert!(rows(&long, 90, now, "/h/me", true)[0].contains("/项目  长"));
        for (secs, said) in [(-5.0, "刚刚"), (59.0, "刚刚"), (60.0, "1 分钟前"), (7200.0, "2 小时前"), (172_800.0, "2 天前")]
        {
            assert_eq!(ago(secs), said);
        }
    }

    /// 续接还是分叉：两边都知道的那几样里有一样不同才是别人的
    #[test]
    fn whose_session_it_is() {
        let p = |user: &str, account: &str| (user.to_string(), account.to_string());
        let me = p("user-1", "acct-1");
        assert!(!someone_else(&p("user-1", "acct-1"), &me));
        assert!(someone_else(&p("user-2", "acct-1"), &me)); // 同一个工作空间里的另一个人
        assert!(someone_else(&p("user-1", "acct-2"), &me)); // 同一个人的另一个工作空间
                                                            // 会话里没记、这个账号还没登录：比不出来，当成自己的
        for (who, me) in
            [(p("", ""), me.clone()), (me.clone(), p("", "")), (p("user-1", ""), me.clone()), (p("", "acct-1"), me.clone())]
        {
            assert!(!someone_else(&who, &me), "{who:?} {me:?}");
        }
        assert!(someone_else(&p("user-2", ""), &me) && someone_else(&p("", "acct-2"), &me));
    }

    #[test]
    fn what_it_says_about_another_account() {
        let c = |who: &str| Choice { th: th("登录页", "openai"), who: who.into(), fork: true, foreign: true };
        assert_eq!(said(&c("bob"), "alice", false), "跨账号续接：bob 的「登录页」分叉一份到 alice，原来的不动");
        assert_eq!(said(&c("小号"), "alice", true), "跨账号续接：最近的一个是小号的「登录页」，分叉一份到 alice，原来的不动");
        assert_eq!(said(&c("bob"), "alice", true), "跨账号续接：最近的一个是 bob 的「登录页」，分叉一份到 alice，原来的不动");
        assert_eq!(said(&c(""), "gw", false), "跨账号续接：「登录页」分叉一份到 gw，原来的不动");
    }
}
